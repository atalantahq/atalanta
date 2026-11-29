// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! A page spoken to over WebDriver BiDi (Firefox): the same in-page
//! library as Chrome's (`injected.js`), run with `script.callFunction` in a
//! sandbox realm of the page, so the page can't see or patch it; input
//! through `input.performActions`. Arguments and replies cross as one JSON
//! string each way, never as script text.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_tungstenite::tungstenite::Message;
use atalanta_common::{AtalantaError, Result};
use futures::StreamExt;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use crate::cdp::{FrameReplies, CDP_TIMEOUT, LIBRARY};
use crate::protocol::BrowserProtocol;

const SANDBOX: &str = "atalanta";

const DISPATCH: &str = "function(op,args){var v=globalThis.__atalanta;\
if(!v)return JSON.stringify({velMissing:true});\
return Promise.resolve(v[op].apply(null,JSON.parse(args))).then(function(r){\
return JSON.stringify(r===undefined?null:r);});}";

type Reply = std::result::Result<Value, String>;

/// One BiDi connection: commands by id, the replies matched back.
pub struct Bidi {
    out: mpsc::UnboundedSender<Message>,
    pending: Mutex<HashMap<u64, oneshot::Sender<Reply>>>,
    next_id: AtomicU64,
    alive: Arc<AtomicBool>,
    events: Mutex<Option<mpsc::UnboundedSender<Value>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn err(detail: impl std::fmt::Display) -> AtalantaError {
    AtalantaError::Internal(anyhow::anyhow!("firefox: {detail}"))
}

pub(crate) fn lost(detail: impl std::fmt::Display) -> AtalantaError {
    AtalantaError::BrowserConnectionLost {
        detail: detail.to_string(),
    }
}

impl Bidi {
    pub async fn connect(ws_url: &str) -> Result<Arc<Bidi>> {
        let (ws, _) =
            tokio::time::timeout(CDP_TIMEOUT, async_tungstenite::tokio::connect_async(ws_url))
                .await
                .map_err(|_| err("no answer from the WebDriver BiDi endpoint"))?
                .map_err(err)?;
        let (mut sink, mut stream) = ws.split();
        let (out, mut outgoing) = mpsc::unbounded_channel::<Message>();
        let bidi = Arc::new(Bidi {
            out,
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            alive: Arc::new(AtomicBool::new(true)),
            events: Mutex::new(None),
        });
        tokio::spawn(async move {
            while let Some(m) = outgoing.recv().await {
                if sink.send(m).await.is_err() {
                    break;
                }
            }
            let _ = sink.close(None).await;
        });
        let weak = Arc::downgrade(&bidi);
        tokio::spawn(async move {
            while let Some(Ok(msg)) = stream.next().await {
                let Some(bidi) = weak.upgrade() else { break };
                let Ok(text) = msg.to_text() else { continue };
                if let Ok(v) = serde_json::from_str::<Value>(text) {
                    bidi.on_message(v);
                }
            }
            if let Some(bidi) = weak.upgrade() {
                bidi.alive.store(false, Ordering::SeqCst);
                for (_, tx) in lock(&bidi.pending).drain() {
                    let _ = tx.send(Err("the connection closed".into()));
                }
            }
        });
        Ok(bidi)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// The events the session subscribes to, from here on.
    pub fn events(&self) -> mpsc::UnboundedReceiver<Value> {
        let (tx, rx) = mpsc::unbounded_channel();
        *lock(&self.events) = Some(tx);
        rx
    }

    fn on_message(&self, v: Value) {
        if v["type"] == "event" {
            if let Some(tx) = lock(&self.events).as_ref() {
                let _ = tx.send(v);
            }
            return;
        }
        let Some(id) = v["id"].as_u64() else { return };
        let Some(tx) = lock(&self.pending).remove(&id) else {
            return;
        };
        let reply = if v["type"] == "error" {
            Err(format!(
                "{}: {}",
                v["error"].as_str().unwrap_or("error"),
                v["message"].as_str().unwrap_or_default()
            ))
        } else {
            Ok(v["result"].clone())
        };
        let _ = tx.send(reply);
    }

    pub async fn send(&self, method: &str, params: Value) -> Result<Value> {
        self.send_for(CDP_TIMEOUT, method, params).await
    }

    pub async fn send_for(&self, limit: Duration, method: &str, params: Value) -> Result<Value> {
        if !self.is_alive() {
            return Err(lost("the Firefox connection is closed"));
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let msg = json!({ "id": id, "method": method, "params": params });
        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(id, tx);
        if self.out.send(Message::text(msg.to_string())).is_err() {
            lock(&self.pending).remove(&id);
            return Err(lost("the Firefox connection is closed"));
        }
        match tokio::time::timeout(limit, rx).await {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err(e))) if !self.is_alive() => Err(lost(e)),
            Ok(Ok(Err(e))) => Err(err(format!("{method}: {e}"))),
            Ok(Err(_)) => Err(lost("the Firefox connection closed")),
            Err(_) => {
                lock(&self.pending).remove(&id);
                Err(err(format!("{method}: no answer within {limit:?}")))
            }
        }
    }
}

/// One top-level browsing context (tab).
pub struct BidiPage {
    pub(crate) bidi: Arc<Bidi>,
    pub(crate) context: String,
}

fn string(s: &str) -> Value {
    json!({ "type": "string", "value": s })
}

/// The document went away under the call (a navigation): worth a retry.
fn stale(e: &AtalantaError) -> bool {
    let m = e.to_string();
    [
        "no such frame",
        "destroyed",
        "DeadObject",
        "dead object",
        "AbortError",
    ]
    .iter()
    .any(|s| m.contains(s))
}

/// The WebDriver key value for a key name, or the character itself.
fn key_value(key: &str) -> String {
    let code = match key {
        "Enter" => '\u{E007}',
        "Backspace" => '\u{E003}',
        "Tab" => '\u{E004}',
        "Escape" => '\u{E00C}',
        "Delete" => '\u{E017}',
        "Home" => '\u{E011}',
        "End" => '\u{E010}',
        "PageUp" => '\u{E00E}',
        "PageDown" => '\u{E00F}',
        "ArrowLeft" => '\u{E012}',
        "ArrowUp" => '\u{E013}',
        "ArrowRight" => '\u{E014}',
        "ArrowDown" => '\u{E015}',
        "Shift" => '\u{E008}',
        "Control" => '\u{E009}',
        "Alt" => '\u{E00A}',
        "Meta" => '\u{E03D}',
        "Space" => ' ',
        other => return other.to_string(),
    };
    code.to_string()
}

fn modifier() -> &'static str {
    if cfg!(target_os = "macos") {
        "Meta"
    } else {
        "Control"
    }
}

fn keys(chord: &[&str]) -> Vec<Value> {
    let mut acts: Vec<Value> = chord
        .iter()
        .map(|k| json!({ "type": "keyDown", "value": key_value(k) }))
        .collect();
    acts.extend(
        chord
            .iter()
            .rev()
            .map(|k| json!({ "type": "keyUp", "value": key_value(k) })),
    );
    acts
}

fn at(x: f64, y: f64) -> Value {
    json!({ "type": "pointerMove", "x": x.round() as i64, "y": y.round() as i64, "origin": "viewport" })
}

const DOWN: &str = r#"{"type":"pointerDown","button":0}"#;
const UP: &str = r#"{"type":"pointerUp","button":0}"#;

fn down() -> Value {
    serde_json::from_str(DOWN).unwrap_or_default()
}
fn up() -> Value {
    serde_json::from_str(UP).unwrap_or_default()
}

impl BidiPage {
    async fn call_in_sandbox(
        &self,
        limit: Duration,
        function: &str,
        args: Vec<Value>,
    ) -> Result<Value> {
        let r = self
            .bidi
            .send_for(
                limit,
                "script.callFunction",
                json!({
                    "functionDeclaration": function,
                    "awaitPromise": true,
                    "target": { "context": self.context, "sandbox": SANDBOX },
                    "arguments": args,
                    "resultOwnership": "none",
                }),
            )
            .await?;
        if r["type"] == "exception" {
            return Err(err(format!(
                "script error: {}",
                r["exceptionDetails"]["text"].as_str().unwrap_or("unknown")
            )));
        }
        Ok(r["result"].clone())
    }

    /// `function` run in the sandbox; its string result parsed as JSON.
    pub(crate) async fn eval_json(&self, function: &str, args: &[&str]) -> Result<Value> {
        let args = args.iter().map(|a| string(a)).collect();
        let v = self.call_in_sandbox(CDP_TIMEOUT, function, args).await?;
        match v["value"].as_str() {
            Some(s) => serde_json::from_str(s).map_err(err),
            None => Ok(Value::Null),
        }
    }

    pub(crate) async fn perform(&self, actions: Value) -> Result<()> {
        self.bidi
            .send(
                "input.performActions",
                json!({ "context": self.context, "actions": actions }),
            )
            .await?;
        Ok(())
    }

    async fn pointer(&self, acts: Vec<Value>) -> Result<()> {
        self.pointer_of("mouse", acts).await
    }

    async fn pointer_of(&self, kind: &str, acts: Vec<Value>) -> Result<()> {
        self.perform(json!([{
            "type": "pointer",
            "id": kind,
            "parameters": { "pointerType": kind },
            "actions": acts,
        }]))
        .await
    }

    async fn key_actions(&self, acts: Vec<Value>) -> Result<()> {
        self.perform(json!([{ "type": "key", "id": "keyboard", "actions": acts }]))
            .await
    }

    /// `location.href` and `document.readyState`.
    pub(crate) async fn location(&self) -> Option<(String, String)> {
        let v = self
            .eval_json(
                "function(){return JSON.stringify([location.href,document.readyState]);}",
                &[],
            )
            .await
            .ok()?;
        Some((v[0].as_str()?.to_string(), v[1].as_str()?.to_string()))
    }
}

#[async_trait::async_trait]
impl BrowserProtocol for BidiPage {
    fn protocol(&self) -> &'static str {
        "bidi"
    }

    fn is_alive(&self) -> bool {
        self.bidi.is_alive()
    }

    fn touch(&self) -> bool {
        false
    }

    async fn call_for(&self, limit: Duration, op: &str, args: Vec<Value>) -> Result<Value> {
        let args_json = Value::Array(args).to_string();
        let mut last = None;
        for attempt in 0..4u64 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(25 * attempt)).await;
            }
            let reply = self
                .call_in_sandbox(limit, DISPATCH, vec![string(op), string(&args_json)])
                .await;
            let v = match reply {
                Ok(v) => v,
                Err(e) if stale(&e) => {
                    last = Some(e);
                    continue;
                }
                Err(e) => return Err(e),
            };
            let parsed: Value = match v["value"].as_str() {
                Some(s) => serde_json::from_str(s).map_err(err)?,
                None => Value::Null,
            };
            if parsed.get("velMissing").is_none() {
                return Ok(parsed);
            }
            let install = format!("function(){{{LIBRARY}\nreturn true;}}");
            match self.call_in_sandbox(CDP_TIMEOUT, &install, vec![]).await {
                Err(e) if stale(&e) => last = Some(e),
                Err(e) => return Err(e),
                Ok(_) => {}
            }
        }
        Err(last.unwrap_or_else(|| err("the page's script realm never became ready")))
    }

    async fn call_el(&self, op: &str, id: &str, rest: Vec<Value>) -> Result<Value> {
        let mut args = vec![Value::from(id)];
        args.extend(rest);
        self.call_for(CDP_TIMEOUT, op, args).await
    }

    async fn call_near(
        &self,
        _id: &str,
        limit: Duration,
        op: &str,
        args: Vec<Value>,
    ) -> Result<Value> {
        self.call_for(limit, op, args).await
    }

    /// Cross-origin frames aren't searched over BiDi yet.
    async fn call_frames(&self, _op: &str, _args: Vec<Value>) -> FrameReplies {
        FrameReplies {
            found: Vec::new(),
            skipped: Vec::new(),
        }
    }

    async fn click(&self, x: f64, y: f64) -> Result<()> {
        self.pointer(vec![at(x, y), down(), up()]).await
    }

    async fn double_click(&self, x: f64, y: f64) -> Result<()> {
        self.pointer(vec![at(x, y), down(), up(), down(), up()])
            .await
    }

    async fn long_press(&self, x: f64, y: f64, ms: u64) -> Result<()> {
        self.pointer(vec![
            at(x, y),
            down(),
            json!({ "type": "pause", "duration": ms }),
            up(),
        ])
        .await
    }

    async fn drag(&self, from: (i32, i32), to: (i32, i32)) -> Result<()> {
        self.drag_held(from, to, 0, 300).await
    }

    async fn drag_held(
        &self,
        from: (i32, i32),
        to: (i32, i32),
        hold_ms: u64,
        move_ms: u64,
    ) -> Result<()> {
        let mut move_to = at(f64::from(to.0), f64::from(to.1));
        move_to["duration"] = move_ms.into();
        self.pointer(vec![
            at(f64::from(from.0), f64::from(from.1)),
            down(),
            json!({ "type": "pause", "duration": hold_ms }),
            move_to,
            json!({ "type": "pause", "duration": 100 }),
            up(),
        ])
        .await
    }

    async fn touch_drag(&self, from: (f64, f64), to: (f64, f64)) -> Result<()> {
        let mut move_to = at(to.0, to.1);
        move_to["duration"] = 300.into();
        self.pointer_of("touch", vec![at(from.0, from.1), down(), move_to, up()])
            .await
    }

    async fn wheel(&self, x: f64, y: f64, dx: f64, dy: f64) -> Result<()> {
        self.perform(json!([{
            "type": "wheel",
            "id": "wheel",
            "actions": [{
                "type": "scroll",
                "x": x.round() as i64,
                "y": y.round() as i64,
                "deltaX": dx.round() as i64,
                "deltaY": dy.round() as i64,
                "origin": "viewport",
            }],
        }]))
        .await
    }

    async fn press_key(&self, key: &str) -> Result<()> {
        self.key_actions(keys(&[key])).await
    }

    async fn insert_text(&self, text: &str) -> Result<()> {
        self.type_text(text).await
    }

    async fn type_text(&self, text: &str) -> Result<()> {
        let mut acts = Vec::new();
        for c in text.chars() {
            let c = c.to_string();
            acts.push(json!({ "type": "keyDown", "value": c }));
            acts.push(json!({ "type": "keyUp", "value": c }));
        }
        if acts.is_empty() {
            return Ok(());
        }
        self.key_actions(acts).await
    }

    async fn select_all_and_delete(&self) -> Result<()> {
        let mut acts = keys(&[modifier(), "a"]);
        acts.extend(keys(&["Backspace"]));
        self.key_actions(acts).await
    }

    async fn move_caret_to_end(&self) -> Result<()> {
        if cfg!(target_os = "macos") {
            self.key_actions(keys(&["Meta", "ArrowRight"])).await
        } else {
            self.key_actions(keys(&["End"])).await
        }
    }

    async fn screenshot_png(&self) -> Result<Vec<u8>> {
        use base64::Engine;
        let r = self
            .bidi
            .send(
                "browsingContext.captureScreenshot",
                json!({ "context": self.context, "origin": "viewport" }),
            )
            .await?;
        let data = r["data"]
            .as_str()
            .ok_or_else(|| err("captureScreenshot gave no data"))?;
        base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_keys_map_to_webdriver_codes_and_chords_release_in_reverse() {
        assert_eq!(key_value("Enter"), "\u{E007}");
        assert_eq!(key_value("a"), "a");
        let acts = keys(&["Meta", "a"]);
        let order: Vec<_> = acts
            .iter()
            .map(|a| (a["type"].as_str().unwrap(), a["value"].as_str().unwrap()))
            .collect();
        assert_eq!(
            order,
            [
                ("keyDown", "\u{E03D}"),
                ("keyDown", "a"),
                ("keyUp", "a"),
                ("keyUp", "\u{E03D}")
            ]
        );
    }

    #[test]
    fn a_replaced_document_is_retried() {
        assert!(stale(&err("script.callFunction: no such frame: gone")));
        assert!(!stale(&err("script error: TypeError")));
    }
}
