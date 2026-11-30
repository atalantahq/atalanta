// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! Firefox over WebDriver BiDi (`web.browser: firefox`). One browser, the
//! device `web`. Finding, the actionability gate, typing and assertions are
//! the Chrome driver's own logic over [`crate::bidi::BidiPage`]; what isn't
//! here yet (request mocks and the network wait, cross-origin frames,
//! device profiles, `--parallel`, video) is refused by the CLI's config
//! check rather than skipped.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use atalanta_common::{
    AtalantaError, DeviceInfo, DeviceState, DeviceType, Direction, Element, Key, Platform, Result,
    Selector,
};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Mutex;
use tracing::debug;

use crate::bidi::{err, lost, Bidi, BidiPage};
use crate::cdp::CDP_TIMEOUT;
use crate::dom::json_to_element;
use crate::driver::{
    dialog_answer, not_actionable, same_document, Pointer, WebDriver, NAV_TIMEOUT, WHEEL_SETTLE_MS,
    WHEEL_STEP,
};
use crate::protocol::BrowserProtocol;
use crate::selector::selector_json;

const DEVICE: &str = "web";
const START_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct FirefoxConfig {
    pub start_url: Option<String>,
    pub width: u32,
    pub height: u32,
    /// The `firefox` binary; found in the usual places when absent.
    pub firefox_path: Option<String>,
    pub headless: bool,
    pub extra_args: Vec<String>,
}

impl Default for FirefoxConfig {
    fn default() -> Self {
        Self {
            start_url: None,
            width: 1280,
            height: 800,
            firefox_path: None,
            headless: true,
            extra_args: Vec::new(),
        }
    }
}

/// The Firefox process and its throwaway profile.
struct Process {
    child: tokio::process::Child,
    profile: PathBuf,
    _registered: Option<atalanta_common::process::PidGuard>,
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
        let dir = self.profile.clone();
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::thread::Builder::new()
            .name("atalanta-ff-profile-rm".into())
            .spawn(move || {
                for _ in 0..20 {
                    std::thread::sleep(Duration::from_millis(50));
                    let _ = std::fs::remove_dir_all(&dir);
                }
            });
    }
}

struct Session {
    page: Arc<BidiPage>,
    _process: Process,
}

pub struct FirefoxDriver {
    config: FirefoxConfig,
    session: Mutex<Option<Session>>,
}

/// Where Firefox usually is, when `firefoxPath` isn't given.
pub fn find_firefox() -> Option<PathBuf> {
    if let Ok(p) = atalanta_common::env::var("ATALANTA_FIREFOX_PATH") {
        return Some(PathBuf::from(p));
    }
    let mut candidates: Vec<PathBuf> = vec![
        "/Applications/Firefox.app/Contents/MacOS/firefox".into(),
        "/Applications/Firefox Nightly.app/Contents/MacOS/firefox".into(),
    ];
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join("firefox"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

const PREFS: &str = r#"user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("browser.aboutwelcome.enabled", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);
user_pref("app.update.disabledForTesting", true);
user_pref("browser.tabs.warnOnClose", false);
user_pref("general.smoothScroll", false);
"#;

fn new_profile() -> std::io::Result<PathBuf> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    // macOS clocks tick in microseconds: two browsers started together got the
    // same name, so a counter keeps them apart.
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "atalanta-firefox-{}-{nanos:08x}-{n}",
        std::process::id()
    ));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&dir)?;
    std::fs::write(dir.join("user.js"), PREFS)?;
    Ok(dir)
}

/// The BiDi endpoint from Firefox's start-up line
/// `WebDriver BiDi listening on ws://127.0.0.1:PORT`.
fn bidi_endpoint(line: &str) -> Option<String> {
    let at = line.find("WebDriver BiDi listening on ")?;
    let url = line[at + "WebDriver BiDi listening on ".len()..].trim();
    url.starts_with("ws://").then(|| url.to_string())
}

impl FirefoxDriver {
    pub fn new(config: FirefoxConfig) -> Self {
        Self {
            config,
            session: Mutex::new(None),
        }
    }

    async fn start(&self) -> Result<Session> {
        let binary = match &self.config.firefox_path {
            Some(p) => PathBuf::from(p),
            None => find_firefox().ok_or_else(|| {
                AtalantaError::Config(
                    "Firefox not found: install it, or set web.firefoxPath \
                     (or ATALANTA_FIREFOX_PATH)"
                        .into(),
                )
            })?,
        };
        let profile = new_profile().map_err(err)?;
        let mut cmd = tokio::process::Command::new(&binary);
        cmd.arg("--remote-debugging-port=0")
            .arg("--no-remote")
            .arg("--new-instance")
            .arg("--profile")
            .arg(&profile);
        if self.config.headless {
            cmd.arg("--headless");
        }
        cmd.args(&self.config.extra_args)
            .arg("about:blank")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|e| {
            AtalantaError::Config(format!("could not start {}: {e}", binary.display()))
        })?;
        let registered = child
            .id()
            .map(|pid| atalanta_common::process::register_pid(pid, Some(profile.clone())));
        let stderr = child.stderr.take().ok_or_else(|| err("no stderr"))?;
        let process = Process {
            child,
            profile,
            _registered: registered,
        };
        let mut lines = BufReader::new(stderr).lines();
        let ws = tokio::time::timeout(START_TIMEOUT, async {
            while let Ok(Some(line)) = lines.next_line().await {
                debug!("firefox: {line}");
                if let Some(url) = bidi_endpoint(&line) {
                    return Some(url);
                }
            }
            None
        })
        .await
        .ok()
        .flatten()
        .ok_or_else(|| {
            err(format!(
                "{} never opened its BiDi endpoint",
                binary.display()
            ))
        })?;
        // Keep reading, or Firefox blocks on a full pipe.
        tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                debug!("firefox: {line}");
            }
        });

        let bidi = Bidi::connect(&format!("{ws}/session")).await?;
        let (confirm, _) = dialog_answer("confirm");
        let choice = |accept: bool| if accept { "accept" } else { "dismiss" };
        // Firefox answers only once its first window is up, which takes
        // over 10s on a cold CI runner.
        bidi.send_for(
            START_TIMEOUT,
            "session.new",
            json!({ "capabilities": { "alwaysMatch": {
                "unhandledPromptBehavior": {
                    "alert": "accept",
                    "beforeUnload": "accept",
                    "confirm": choice(confirm),
                    "prompt": "ignore",
                },
            }}}),
        )
        .await?;
        let tree = bidi
            .send("browsingContext.getTree", json!({ "maxDepth": 0 }))
            .await?;
        let context = tree["contexts"][0]["context"]
            .as_str()
            .ok_or_else(|| err("no browsing context"))?
            .to_string();
        bidi.send(
            "browsingContext.setViewport",
            json!({ "context": context, "viewport": {
                "width": self.config.width, "height": self.config.height } }),
        )
        .await?;
        let page = Arc::new(BidiPage { bidi, context });
        spawn_prompt_handler(&page).await;
        Ok(Session {
            page,
            _process: process,
        })
    }

    async fn page(&self) -> Result<Arc<BidiPage>> {
        let mut session = self.session.lock().await;
        if let Some(s) = session.as_ref() {
            if s.page.is_alive() {
                return Ok(s.page.clone());
            }
        }
        *session = None;
        let s = self.start().await?;
        let page = s.page.clone();
        *session = Some(s);
        Ok(page)
    }

    async fn href(page: &BidiPage) -> Option<String> {
        page.location().await.map(|(href, _)| href)
    }

    async fn wait_until(page: &BidiPage, limit: Duration, done: impl Fn(&str, &str) -> bool) {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline && page.is_alive() {
            if let Some((href, ready)) = page.location().await {
                if done(&href, &ready) {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn load(page: &BidiPage, url: &str) -> Result<()> {
        let sent = page
            .bidi
            .send_for(
                NAV_TIMEOUT,
                "browsingContext.navigate",
                json!({ "context": page.context, "url": url, "wait": "complete" }),
            )
            .await;
        match sent {
            Ok(_) => Ok(()),
            Err(e @ AtalantaError::BrowserConnectionLost { .. }) => Err(e),
            Err(e) if e.to_string().contains("no answer within") => {
                Self::wait_until(page, CDP_TIMEOUT, |_, ready| ready != "loading").await;
                match page.location().await {
                    Some((_, ready)) if ready != "loading" => Ok(()),
                    _ => Err(err(format!(
                        "{url} did not finish loading within {NAV_TIMEOUT:?}"
                    ))),
                }
            }
            Err(e) => Err(err(format!("could not load {url}: {e}"))),
        }
    }

    async fn script(page: &BidiPage, body: &str) -> Result<()> {
        page.eval_json(&format!("function(){{{body};return 'null';}}"), &[])
            .await
            .map(drop)
    }
}

/// A `prompt` is answered as [`dialog_answer`] says, with its text; the
/// session's own prompt rules answer the rest.
async fn spawn_prompt_handler(page: &Arc<BidiPage>) {
    let mut events = page.bidi.events();
    if let Err(e) = page
        .bidi
        .send(
            "session.subscribe",
            json!({ "events": ["browsingContext.userPromptOpened"] }),
        )
        .await
    {
        debug!("firefox: prompt events unavailable: {e}");
        return;
    }
    let bidi = Arc::downgrade(&page.bidi);
    tokio::spawn(async move {
        while let Some(ev) = events.recv().await {
            let p = &ev["params"];
            if ev["method"] != "browsingContext.userPromptOpened" || p["type"] != "prompt" {
                continue;
            }
            let Some(bidi) = bidi.upgrade() else { break };
            let (accept, text) = dialog_answer("prompt");
            let mut params = json!({ "context": p["context"], "accept": accept });
            if let Some(t) = text {
                params["userText"] = t.into();
            }
            if let Err(e) = bidi.send("browsingContext.handleUserPrompt", params).await {
                debug!("firefox: answering a prompt failed: {e}");
            }
        }
    });
}

#[async_trait::async_trait]
impl atalanta_common::PlatformDriver for FirefoxDriver {
    async fn prepare(&self, _device_id: &str) -> Result<()> {
        let page = self.page().await?;
        if let Some(url) = &self.config.start_url {
            Self::load(&page, url).await?;
        }
        Ok(())
    }

    async fn cleanup(&self) {
        if let Some(s) = self.session.lock().await.take() {
            let _ = tokio::time::timeout(
                Duration::from_secs(2),
                s.page.bidi.send("browser.close", json!({})),
            )
            .await;
        }
    }

    async fn health_check(&self) -> atalanta_common::HealthStatus {
        let page = self.session.lock().await.as_ref().map(|s| s.page.clone());
        match page {
            Some(p) if p.location().await.is_some() => atalanta_common::HealthStatus::Healthy,
            _ => atalanta_common::HealthStatus::Unhealthy,
        }
    }

    async fn restart_session(&self) -> Result<()> {
        *self.session.lock().await = None;
        self.page().await.map(drop)
    }

    async fn list_devices(&self) -> Result<Vec<DeviceInfo>> {
        Ok(vec![DeviceInfo {
            id: DEVICE.into(),
            name: "Firefox Browser".into(),
            platform: Platform::Web,
            state: DeviceState::Booted,
            os_version: None,
            device_type: DeviceType::Unknown,
        }])
    }

    async fn boot_device(&self, _device_id: &str) -> Result<()> {
        Ok(())
    }

    async fn shutdown_device(&self, _device_id: &str) -> Result<()> {
        self.cleanup().await;
        Ok(())
    }

    async fn install_app(&self, _device_id: &str, _app_path: &str) -> Result<()> {
        Ok(())
    }

    async fn launch_app(&self, _device_id: &str, app_id: &str, clear_state: bool) -> Result<()> {
        let page = self.page().await?;
        if clear_state {
            page.bidi.send("storage.deleteCookies", json!({})).await?;
            let _ = Self::script(
                &page,
                "try{localStorage.clear();sessionStorage.clear();}catch(e){}",
            )
            .await;
        }
        let current = Self::href(&page).await.unwrap_or_default();
        if same_document(&current, app_id) {
            Self::load(&page, "about:blank").await?;
        }
        Self::load(&page, app_id).await?;
        if clear_state {
            let _ = Self::script(
                &page,
                "try{localStorage.clear();sessionStorage.clear();}catch(e){}",
            )
            .await;
        }
        Ok(())
    }

    async fn stop_app(&self, _device_id: &str, _app_id: &str) -> Result<()> {
        let page = self.page().await?;
        Self::load(&page, "about:blank").await
    }

    async fn current_url(&self, _device_id: &str) -> Option<String> {
        let page = self.page().await.ok()?;
        Self::href(&page).await
    }

    async fn navigate(&self, _device_id: &str, url: &str) -> Result<()> {
        let page = self.page().await?;
        let current = Self::href(&page).await.unwrap_or_default();
        let resolved = page.call("resolveUrl", vec![url.into()]).await?;
        let Some(url) = resolved.as_str().map(str::to_string) else {
            return Err(AtalantaError::Config(format!(
                "goto {url:?}: not a URL, and there is no page ({current}) to resolve it against"
            )));
        };
        if same_document(&current, &url) {
            Self::script(
                &page,
                &format!("location.href = {}", serde_json::Value::from(url.as_str())),
            )
            .await?;
            Self::wait_until(&page, NAV_TIMEOUT, |href, _| href == url).await;
            return Ok(());
        }
        Self::load(&page, &url).await
    }

    async fn go_back(&self, device_id: &str) -> Result<()> {
        let page = self.page().await?;
        let before = Self::href(&page).await.unwrap_or_default();
        let back = page
            .bidi
            .send(
                "browsingContext.traverseHistory",
                json!({ "context": page.context, "delta": -1 }),
            )
            .await;
        if let Err(e) = back {
            if e.to_string().contains("no such history entry") {
                return Err(AtalantaError::CommandFailed {
                    device_id: device_id.into(),
                    command: "goBack".into(),
                    detail: "there is no earlier page in this tab's history".into(),
                });
            }
            return Err(e);
        }
        Self::wait_until(&page, NAV_TIMEOUT, |href, ready| {
            href != before && ready != "loading"
        })
        .await;
        if !page.is_alive() {
            return Err(lost("the browser connection closed during back"));
        }
        Ok(())
    }

    async fn refresh_page(&self, _device_id: &str) -> Result<()> {
        let page = self.page().await?;
        page.bidi
            .send_for(
                NAV_TIMEOUT,
                "browsingContext.reload",
                json!({ "context": page.context, "wait": "complete" }),
            )
            .await
            .map(drop)
    }

    async fn find_element(&self, _device_id: &str, selector: &Selector) -> Result<Element> {
        let page = self.page().await?;
        WebDriver::resolve_element(&*page, selector)
            .await
            .map(|(e, _)| e)
    }

    async fn find_elements(&self, _device_id: &str, selector: &Selector) -> Result<Vec<Element>> {
        let page = self.page().await?;
        match selector_json(selector) {
            Some(query) => WebDriver::capture_all(&*page, query, selector).await,
            None => WebDriver::resolve_on_tree(&*page, selector).await,
        }
    }

    async fn get_hierarchy(&self, _device_id: &str) -> Result<Element> {
        let page = self.page().await?;
        WebDriver::fetch_hierarchy(&*page).await
    }

    async fn settle_on_device(
        &self,
        _device_id: &str,
        reaction_ms: u64,
        quiet_ms: u64,
        cap_ms: u64,
    ) -> Option<atalanta_common::DeviceSettle> {
        let page = self.page().await.ok()?;
        let limit = Duration::from_millis(cap_ms) + CDP_TIMEOUT;
        let args = vec![reaction_ms.into(), quiet_ms.into(), cap_ms.into()];
        match page.call_for(limit, "settle", args).await {
            Ok(v) => Some(atalanta_common::DeviceSettle {
                settled: v["settled"].as_bool().unwrap_or(false),
                reacted: v["reacted"].as_bool().unwrap_or(false),
                elapsed_ms: v["elapsed"].as_u64().unwrap_or(0),
            }),
            Err(e) => {
                debug!("firefox: settle probe failed: {e}");
                None
            }
        }
    }

    async fn add_mock(&self, _device_id: &str, _rule: atalanta_common::MockRule) -> Result<()> {
        Err(AtalantaError::Unsupported(
            "mockRequest is not supported on Firefox yet (web.browser: chromium)".into(),
        ))
    }

    async fn tap(&self, _device_id: &str, element: &Element) -> Result<()> {
        let page = self.page().await?;
        if element.element_type == "option" {
            let v = page
                .call_el("tapOption", &element.platform_id, vec![])
                .await?;
            if let Some(why) = v["disabled"].as_str() {
                return Err(not_actionable(element, why));
            }
            if v["ok"] == true {
                return Ok(());
            }
        }
        WebDriver::pointer_action(&*page, element, Pointer::Click)
            .await
            .map(drop)
    }

    async fn double_tap(&self, _device_id: &str, element: &Element) -> Result<()> {
        let page = self.page().await?;
        WebDriver::pointer_action(&*page, element, Pointer::Double)
            .await
            .map(drop)
    }

    async fn long_press(&self, _device_id: &str, element: &Element, ms: u64) -> Result<()> {
        let page = self.page().await?;
        WebDriver::pointer_action(&*page, element, Pointer::Long(ms))
            .await
            .map(drop)
    }

    async fn tap_xy(&self, _device_id: &str, x: i32, y: i32) -> Result<()> {
        let page = self.page().await?;
        page.click(f64::from(x), f64::from(y)).await
    }

    async fn input_text(&self, device_id: &str, element: &Element, text: &str) -> Result<()> {
        let page = self.page().await?;
        WebDriver::type_into(&*page, device_id, element, text).await
    }

    async fn clear_text(&self, device_id: &str, element: &Element) -> Result<()> {
        self.tap(device_id, element).await?;
        let page = self.page().await?;
        page.select_all_and_delete().await
    }

    async fn input_raw(&self, _device_id: &str, text: &str) -> Result<()> {
        let page = self.page().await?;
        page.type_text(text).await
    }

    async fn swipe(&self, device_id: &str, direction: Direction) -> Result<()> {
        self.scroll(device_id, direction).await
    }

    async fn swipe_coords(&self, device_id: &str, from: (i32, i32), to: (i32, i32)) -> Result<()> {
        let page = self.page().await?;
        let vertical = (to.1 - from.1).abs() >= (to.0 - from.0).abs();
        let scrolls = page
            .call(
                "scrollsAlong",
                vec![from.0.into(), from.1.into(), vertical.into()],
            )
            .await?
            .as_bool()
            .unwrap_or(false);
        if scrolls {
            self.scroll_coords(device_id, from, to).await
        } else {
            page.drag(from, to).await
        }
    }

    async fn drag(
        &self,
        _device_id: &str,
        from: (i32, i32),
        to: (i32, i32),
        hold_ms: u64,
        move_ms: u64,
    ) -> Result<()> {
        let page = self.page().await?;
        page.drag_held(from, to, hold_ms, move_ms).await?;
        tokio::time::sleep(Duration::from_millis(WHEEL_SETTLE_MS)).await;
        Ok(())
    }

    async fn scroll(&self, _device_id: &str, finger: Direction) -> Result<()> {
        let (dx, dy) = match finger {
            Direction::Up => (0.0, WHEEL_STEP),
            Direction::Down => (0.0, -WHEEL_STEP),
            Direction::Left => (WHEEL_STEP, 0.0),
            Direction::Right => (-WHEEL_STEP, 0.0),
        };
        let (w, h) = (f64::from(self.config.width), f64::from(self.config.height));
        let page = self.page().await?;
        page.wheel(w / 2.0, h / 2.0, dx, dy).await?;
        tokio::time::sleep(Duration::from_millis(WHEEL_SETTLE_MS)).await;
        Ok(())
    }

    async fn scroll_coords(
        &self,
        _device_id: &str,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Result<()> {
        let page = self.page().await?;
        page.wheel(
            f64::from(from.0),
            f64::from(from.1),
            f64::from(from.0 - to.0),
            f64::from(from.1 - to.1),
        )
        .await?;
        tokio::time::sleep(Duration::from_millis(WHEEL_SETTLE_MS)).await;
        Ok(())
    }

    async fn press_key(&self, device_id: &str, key: Key) -> Result<()> {
        let name = match key {
            Key::Back => return self.go_back(device_id).await,
            Key::Enter => "Enter",
            Key::Home => "Home",
            Key::Backspace => "Backspace",
            Key::Tab => "Tab",
            Key::Escape => "Escape",
            Key::Delete => "Delete",
            Key::ArrowUp => "ArrowUp",
            Key::ArrowDown => "ArrowDown",
            Key::ArrowLeft => "ArrowLeft",
            Key::ArrowRight => "ArrowRight",
            _ => {
                return Err(AtalantaError::Config(format!(
                    "pressKey: {} is not supported on the web",
                    key.name()
                )))
            }
        };
        let page = self.page().await?;
        page.press_key(name).await
    }

    async fn screenshot(&self, _device_id: &str) -> Result<Vec<u8>> {
        let page = self.page().await?;
        page.screenshot_png().await
    }

    async fn screenshot_for_compare(&self, _device_id: &str) -> Result<Vec<u8>> {
        let page = self.page().await?;
        let frozen = page.call("freeze", vec![]).await.is_ok();
        let png = page.screenshot_png().await;
        if frozen {
            let _ = page.call("unfreeze", vec![]).await;
        }
        png
    }

    async fn reveal(&self, _device_id: &str, element: &Element) -> Result<Element> {
        let page = self.page().await?;
        let v = page.call_el("reveal", &element.platform_id, vec![]).await?;
        Ok(json_to_element(&v).unwrap_or_else(|| element.clone()))
    }

    async fn screen_size(&self, _device_id: &str) -> Result<(i32, i32)> {
        Ok((self.config.width as i32, self.config.height as i32))
    }

    async fn get_element_text(&self, _device_id: &str, element: &Element) -> Result<String> {
        let page = self.page().await?;
        match WebDriver::live_state(&*page, element).await? {
            Some(v) => Ok(v["text"].as_str().unwrap_or_default().to_string()),
            None => Ok(element.text.clone().unwrap_or_default()),
        }
    }

    async fn element_text_matches(
        &self,
        _device_id: &str,
        element: &Element,
        expected: &str,
    ) -> Result<(bool, String)> {
        let page = self.page().await?;
        let v = page
            .call_el("textIs", &element.platform_id, vec![expected.into()])
            .await?;
        if v["gone"].as_bool() == Some(true) {
            let captured = element.text.clone().unwrap_or_default();
            let want = v["norm"].as_str().unwrap_or(expected);
            return Ok((captured == expected || captured == want, captured));
        }
        Ok((
            v["match"].as_bool().unwrap_or(false),
            v["text"].as_str().unwrap_or_default().to_string(),
        ))
    }

    async fn is_element_visible(&self, _device_id: &str, element: &Element) -> Result<bool> {
        let page = self.page().await?;
        let opts = json!({
            "page": atalanta_common::env::var("ATALANTA_WEB_VISIBILITY")
                .is_ok_and(|v| v.trim().eq_ignore_ascii_case("page")),
            "minArea": atalanta_common::selector_match::min_visible_area(),
        });
        let v = page
            .call_el("state", &element.platform_id, vec![opts])
            .await?;
        Ok(!v.is_null() && v["visible"].as_bool().unwrap_or(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bidi_endpoint_is_read_from_the_startup_line() {
        assert_eq!(
            bidi_endpoint("WebDriver BiDi listening on ws://127.0.0.1:52811").as_deref(),
            Some("ws://127.0.0.1:52811")
        );
        assert_eq!(bidi_endpoint("Read port: 52811"), None);
    }
}
