# Drivers

Every platform implements `PlatformDriver` (`crates/atalanta-common/src/traits.rs`), and the executor talks only to that trait. Its methods fall into these groups:

- **Lifecycle:** `prepare`, `cleanup`, `health_check`, `restart_session`.
- **Devices:** `list_devices`, `boot_device`, `shutdown_device`.
- **Apps:** install (by hash), launch (optionally clearing state), stop, reset, save and restore state, liveness and crash reports.
- **Tree:** find elements, the hierarchy (with a cache the executor invalidates after actions), visibility and text.
- **Input:** tap, double tap, long press, text, swipe and scroll, keys, `tapXY`, `inputRaw`.
- **Screen:** screenshots, screen size, system bars, status-bar freeze.
- **Sync:** settle on the device, the in-app probe port, network-busy.
- **Web-only:** navigation, back, refresh, mocks. These are errors on other drivers.

Every driver is wrapped in `ResilientDriver` (`resilience.rs`). It adds retries for transient errors and a circuit breaker per device.

## Choosing a driver

Atalanta picks the platform from the first of these that is set:

1. `--platform`
2. `config.platform`
3. The shape of `--device` (`Platform::of_device_id`):
   - a simulator UUID or an iPhone UDID means iOS;
   - `web` means the web;
   - anything else (`emulator-5554`, a USB serial, `host:port/serial`) means Android.
4. iOS, when none of these gives one.

Two more settings pick the implementation. `driver: device|headless` (`--driver`) chooses a real or emulated target. `framework: native|react_native|flutter` (`--framework`) names the app's framework and is otherwise detected from the app build. The combinations are:

| driver | framework | Implementation |
|---|---|---|
| device | any | `IosDriver`, `AndroidDriver`, or `WebDriver` (Chrome) |
| headless | native | `atalanta-headless` (layout renderer) |
| headless | flutter | `atalanta-flutter-bridge` |
| headless | react_native | config error (`RN_NO_HEADLESS`, exit 2) |
| headless | any, on web | usage error |

React Native and Flutter on a device use the ordinary native driver. `framework` there changes only validation warnings.

## Android (`crates/atalanta-android`)

Supported: emulators and, in code, USB and remote devices. Only an emulator has been run. Needs `adb` on PATH (or `ATALANTA_ADB_PATH`).

- **Transport:**
  - `adb` from PATH, or `ATALANTA_ADB_PATH`.
  - `ATALANTA_ADB_MODE=tcp` speaks the adb wire protocol directly. Installs and forwards still use the binary.
  - `ATALANTA_ADB_SERVERS=host:port,…` adds remote adb servers. Their devices are named `host:port/serial`.
- **Tree server:**
  - Atalanta's own on-device server is a small dex jar embedded in the binary (`assets/atalanta-tree.jar`; source in `probes/android/atalanta-tree-server`).
  - It is pushed to `/data/local/tmp`, run with `app_process`, and reached through `adb forward`.
  - It keeps one UiAutomation connection and returns `uiautomator dump`-format XML in milliseconds.
  - It also injects input, takes screenshots, lists windows and counts accessibility events.
  - Fallback: `uiautomator dump` and `adb shell input`/`screencap`, with backoff. `android.treeServer: 0` forces the fallback.
  - The server holds the device's only UiAutomation slot. Another automation tool on the same device conflicts with it.
  - **Authentication (protocol 18).** Every connection starts with a mutual HMAC handshake. The host sends `HELLO <nonce>`. The server answers `PROOF`, an HMAC keyed with the token. Only then does the host send `AUTH` with its own HMAC, so the token itself never crosses the socket.
  - **Token.** It is new each time the server starts. It is left in `/data/local/tmp/atalanta-tree.token`, readable by shell (or root) only, and the host reads it through adb.
  - **Old or impostor servers.** The host refuses servers older than 18: it asks them to `QUIT` and waits for them to go. A server that can't prove the token is reported as an app squatting on `@atalanta_tree`.
  - **Stray clients.** The first line that isn't a command closes the connection. An example is the HTTP request line from a browser's blind POST to the forwarded port. See [SECURITY.md](SECURITY.md).
  - **Window handling (protocol 19).** The server names the active window, so the tap guard treats another app's window in front as a cover, and popups are read only from the active app's windows. *(Unverified on a device.)*
  - **Video server.** The same jar carries `com.atalanta.tree.VideoServer`, started as its own `app_process`, like scrcpy's server. Protocol 12 added `ENCODERS`, which lists the device's H.264 encoders. *(Unverified on a device.)*
    - A virtual display (Android 14+; SurfaceControl before) mirrors the screen into a MediaCodec H.264 encoder: 720p long edge, 2 Mbit/s, 30 fps at most, a key frame a second.
    - The stream uses scrcpy's 12-byte packet header, over its own `adb forward`.
    - It starts with a mutual HMAC handshake over a per-start token that the server leaves in `/data/local/tmp/<socket>.token` ([SECURITY.md](SECURITY.md)).
    - The host keeps the last `artifacts.videoSeconds` in memory and muxes a failed test's clip to MP4 itself (`mp4.rs`). `AndroidDriver::video_stream` exposes the live stream (`video.rs`).
    - If the encoder can't be used, `adb shell screenrecord` records each test instead. See [CLI.md](CLI.md#failure-evidence).
- **Logs:** per test, `logcat -v threadtime -T <device time>` (`logcat.rs`): the whole log and the app's pids plus the crash buffer; the app's crashes, native crashes and ANRs go into the failure message.
- **Compose:** `id:` also matches a Compose `testTag`, read through accessibility extra data. Turn it off with `android.composeTestTag: 0`. *(Unverified on devices.)*
- **Input:**
  - Text goes in as `ACTION_SET_TEXT` or as key events (`android.text`).
  - Inputs check focus before typing (`android.focusCheck`).
  - `android.scroll: semantic` uses the list's own scroll action.
- **Launch arguments** (`launchApp: arguments:`, see [DSL.md](DSL.md#launch-arguments)): intent extras on `am start` (`--es` text, `--ez` true/false, `--ei` or `--el` whole numbers, `--ef` decimals). A launch whose launcher activity can't be resolved would fall back to `monkey`, which can't carry extras, so it is a configuration error instead.
- **Animations:** turned off on the first launch and restored afterwards, even if Atalanta is killed. `android.keepAnimations: 1` leaves them on.
- **Status bar:** `screenshots.freezeStatusBar` uses SystemUI demo mode. *(Unverified on devices.)*
- **saveState:** `run-as … tar`, so it needs a debuggable build. Otherwise it uses an emulator snapshot.
- **Builds:**
  - `.apk`, or a directory of split APKs (`install-multiple`).
  - `.aab` and `.apks` are refused, with bundletool instructions.
  - Installs are skipped when the device already has the same build (a hash marker on the device).
- **Emulators:** `atalanta devices up --android N` starts N read-only instances of one AVD.

## iOS (`crates/atalanta-ios`)

Supported: simulators and real iPhones and iPads ([STATUS.md](STATUS.md) says which have been run). Needs macOS, Xcode (`xcrun`, `xcodebuild`) and git for the WDA clone.

- **Simulators:** `xcrun simctl`. `atalanta devices up --ios N` clones a golden simulator.
- **Automation:** WebDriverAgent over HTTP.
  - On first use Atalanta clones WDA at a pinned tag, builds it once per Xcode under `~/.atalanta/wda`, and runs one per simulator.
  - **Pinned commits:** v16.14.1 (where the simulator platform ships `lib_TestingInterop.dylib`) and v16.12.10 (otherwise). A clone of a pinned tag must be at the commit Atalanta pins: a fresh clone at another commit stops the bootstrap, a cached clone at another commit is cloned again, and a cached build is reused only when it records the pinned commit (`atalanta-wda-ref` next to the build). `ATALANTA_WDA_REF` picks another tag, unchecked.
  - **Listening address.** On a simulator, WDA's HTTP server and its MJPEG stream (the console's iOS mirror) bind `127.0.0.1`. Upstream WDA ignores this for the stream, so Atalanta patches its clone before building.
    - A WDA you start yourself, or one kept from an older Atalanta, still serves the stream on every interface.
    - On a cabled iPhone both bind the phone's loopback, which the USB forward reaches. `ATALANTA_IOS_DEVICE_LOOPBACK=0` binds every interface instead, with a warning.
  - `ATALANTA_WDA_URL` uses a WDA you run yourself. `ATALANTA_KEEP_WDA=1` leaves it running between runs; the launching run records which build it ran, so a later run that reattaches knows its ref.
  - **One runner per simulator and port.** A kept runner is reused only by a run that wants the same runner kind and build; any other run stops it and launches its own.
    - Another process on the port is named in a device error (exit 3), never killed.
    - A runner that fails to start 3 times in 2 minutes isn't retried again; the step fails naming the last error.
    - A run takes the device's lease first, so it never touches a runner another Atalanta process holds.
  - **Session settings**, sent after each session starts: `snapshotMaxDepth` (`ios.snapshotMaxDepth`, default 60) and `accessibilityDeadline` (`ios.accessibilityDeadlineMs`). Past the deadline WDA aborts the request with an error. The 5000 ms default goes only to a device whose WDA Atalanta built from v16.14.1 or later; an older or externally started WDA gets no deadline unless the setting is set.
  - The v16.14.1 tag for newer Xcode 26.x releases is *unverified*. The older tag was checked on Xcode 26.0.1.
- **AtalantaRunner** (`ios.runner: atalanta` / `ATALANTA_IOS_RUNNER=atalanta`):
  - Atalanta's own XCUITest runner (`probes/ios/AtalantaRunner`). It serves the subset of WDA's HTTP API Atalanta uses and builds much faster than WDA.
  - Built with `xcodebuild` and run on iOS 26 simulators (Xcode 26.0.1, 2026-10-25): a cold build took 25 s against WDA's 47 s. *Unverified on real iPhones.*
  - Every request needs the bearer token Atalanta makes per launch (`ios.runnerToken` replaces it), a loopback `Host` with the runner's port, and no `Origin` or cross-site `Sec-Fetch-Site` ([SECURITY.md](SECURITY.md)). The runner doesn't start without a token, so one you launch yourself for `ATALANTA_WDA_URL` needs `ATALANTA_RUNNER_TOKEN`, and Atalanta needs the same value in `ios.runnerToken`.
- **Real iPhones and iPads** *(unverified on devices)*:
  - `xcrun devicectl` installs, launches and copies crash logs.
  - The runner's port is forwarded over an in-process usbmuxd connection (what `iproxy` does).
  - A runner that can't start says why and stops at once (exit 3): UI Automation not enabled (Settings → Developer → Enable UI Automation, phone unlocked), Developer Mode off, an untrusted signing certificate, or a locked device. A runner that logged "Running tests..." but isn't serving 20 s later gets a warning naming UI Automation.
  - Signing needs `ATALANTA_IOS_TEAM_ID`. `atalanta signing` uses an App Store Connect API key instead of an Apple ID.
  - A Wi-Fi-only device needs `ios.allowWifiRunner` and AtalantaRunner (whose token is always on).
  - A phone paired over Wi-Fi in Xcode that usbmuxd doesn't list (no cable, Finder's Wi-Fi sync off) is reached through its CoreDevice tunnel: `devicectl device info details` brings the tunnel up and gives the phone's address in it (a unique local IPv6 address, new for each tunnel), and the runner's port is forwarded there. It counts as Wi-Fi, so the rule above applies. *(Run on an iPhone 12, iOS 26.5, up to the runner's launch; a full suite is unverified.)*
  - These are simulator-only: `saveState`/`restoreState`, `clearState` (a device warns; use `reset: { strategy: reinstall }`), and the status-bar freeze.
- **Taps:** a tap guard avoids taps on the keyboard and status bar (`ATALANTA_IOS_TAP_GUARD`, `ios.tapGuardStatusBar`).
  - A target in a list that a bottom bar covers (a toolbar or tab bar, such as iOS 26 Settings' floating search bar) gets its list dragged up once, slowly from the middle of the list, and the tap runs again. Outside a scrolling list it is refused as before.
  - A target behind a sheet, popover, in-app alert or the `PopoverDismissRegion` dimming view is refused. While such a layer is up, the step's lookup tree is read once more with WebDriverAgent's `visible` (the plain read leaves it out: it costs ~10x), so what XCTest reports hidden behind the sheet no longer matches `assertVisible` or a bare selector. The settle's polls never pay for it; `ATALANTA_IOS_SHEET_VISIBILITY=off` turns it off; AtalantaRunner is not asked (its `visible` is frame-only). *(Unverified on a simulator.)*
  - A switch that spans its row (a SwiftUI `Toggle` with its label) is tapped at its trailing end, where the knob is. When its value hasn't changed 0.6 s later (the row is mirrored, RTL), its leading end is tapped once. *(Unverified on a simulator.)*
- **Launch arguments** (`launchApp: arguments:`): passed as `-name value` to `simctl launch`, `devicectl` and WebDriverAgent, booleans as `YES`/`NO`, so the app reads them with `UserDefaults` as Xcode scheme arguments.
- **Typing:** `ios.text: auto|paste|keys`. A secret (a registered `--secret` or secret-named value) or a secure field is always typed as keys, never put on the simulator's pasteboard, which macOS shares with the Mac.
- **WebDriverAgent ref:** a ref other than Atalanta's pinned tags (`ios.wdaRef` / `ATALANTA_WDA_REF`, which a suite's `config.settings` can set) builds with a warning: its commit is not checked.
- **`ios.verifyTap`** (opt-in; AtalantaRunner only) *(run on an iOS 26 simulator; unverified on real iPhones)*:
  - Before each tap the runner asks XCTest's private hit test (`_XCT_requestElementAtPoint:reply:`, every selector checked with `respondsToSelector:`) what is at the point, and finds that element in the app's snapshot by its accessibility element. It sends the element's type, identifier, label, frame, snapshot path and chain from the root.
  - The host finds that element in its tree: the target or something inside it passes; anything else is drawn over the target, and the tap fails naming it. Views with user interaction off are skipped, but a plain dimming overlay still counts, because it still swallows the touch.
  - A point owned by SpringBoard (status bar, system alert) or another process fails, except inside a web view, whose page WebKit's WebContent process draws. When the deepest node decides and it is the bare root of another, empty window (SwiftUI keeps one after the content window on iOS 26), it is looked through. WebDriverAgent has no hit test: the frame rule alone applies, with one warning.
  - Each verified tap costs one app snapshot.
- **Crash watcher** *(unverified on hardware)*: on a real iPhone, the app's state is polled every second after launch, on its own short-timeout connection, reading the session without waiting for the device's request lock (a slow `/source` read does not delay it); a crash makes later steps fail at once (see "Sticky crash" in [ARCHITECTURE.md](ARCHITECTURE.md)). `restoreState` and `launchApp` still run.
- **System alerts:** handled unless `ios.systemAlerts: 0`.
- **Failure evidence** (simulators): `simctl io recordVideo --codec h264` per test, stopped with SIGINT (which finalizes the file) and kept on failure; `simctl spawn log stream --style compact --level info` for the app's process. Real devices have neither yet.

## Web (`crates/atalanta-web`)

Supported: Chrome or Chromium on macOS, headless by default. Needs Chrome or Chromium installed. Linux is untested.

- **Browser:** Chrome or Chromium over the DevTools protocol (`chromiumoxide`), or Firefox over WebDriver BiDi with `web.browser: firefox`.
  - Settings: `web.chromePath`, `headless` (default true), `width`/`height` (default 1280×800).
  - **Firefox** (new, `firefox.rs` and `bidi.rs`): the same in-page library in a BiDi sandbox, and the same finding, actionability, typing and assertion code as Chrome, through the `BrowserProtocol` seam. Input goes through `input.performActions`, and screenshots through `browsingContext.captureScreenshot`. Firefox is found in `/Applications` or on `PATH`, or set with `web.firefoxPath` or `ATALANTA_FIREFOX_PATH`. Not supported yet, and refused at start-up: `web.mocks`, `web.block`, `web.device` and `--parallel`. `mockRequest` fails, there is no network wait, cross-origin frames aren't searched, file inputs can't be set, and there's no video or console capture. Run locally on Firefox 161 (macOS), not yet in CI.
  - Safari is out of scope before 1.0.
- **Tree:** an injected script in an isolated world returns the DOM as `Element`s, with computed ARIA roles and accessible names.
- **Input:** `Input.dispatch*Event`. With a touch profile, taps and swipes are touch events.
  - Typing: printable ASCII goes in as real key events (`keydown`/`keypress`/`keyup`, so key listeners and search-as-you-type fire); other characters (a newline included, so it never presses Enter) and text longer than 256 characters go in with `Input.insertText`. `ATALANTA_WEB_TYPING=insert` inserts everything, the old behaviour.
  - Popups and new tabs a click opens are followed; when one closes, its opener is driven again.
  - The hit-target check at click time blocks touch events too (`touchstart`/`touchmove`/`touchend`), so an overlay's touch handlers don't run on a touch profile.
- **Forms:**
  - `inputText` on a `<select>` (or its label) chooses the option whose value or label is the text. A `tap` on an `<option>` of a closed drop-down chooses it the same way.
  - `inputText` on an `<input type=file>` (or its label) gives it the files at the paths in the text, one per line, relative to the working directory (`DOM.setFileInputFiles`). A missing file is a config error; inputs inside cross-origin frames are not supported.
- **Dialogs:** `alert()` and `beforeunload` are accepted. `confirm()` and `prompt()` are dismissed unless `web.dialogs: accept` (setting `ATALANTA_WEB_DIALOGS`); an accepted prompt returns `web.promptText`. Dialogs in cross-origin frames are answered the same way.
- **Downloads:** refused by default, with a warning naming the file. `web.downloads: <folder>` (setting `ATALANTA_WEB_DOWNLOADS`) saves them there.
- **TLS:** Chrome refuses invalid certificates (chromiumoxide's default ignored them). For a self-signed dev server set `web.insecureCerts: 1` (`ATALANTA_WEB_INSECURE_CERTS=1`).
- **`index:`** counts only rendered matches with part of their box in the viewport, in reading order (rows top to bottom, each left to right), for `css:`, `id:`, `className:` and every other selector: the same count `explore` used when it wrote the test.
- **Mobile web:** `web.device` takes any Playwright device descriptor name. It sets the viewport, DPR, user agent, mobile layout and touch. This is Chromium's responsive mode, not Safari.
- **Parallel:** `--parallel N` creates `web-0…web-N-1`.
  - The default `web.parallelMode: contexts` uses browser contexts in one Chrome.
  - `processes` starts one Chrome per worker.
- **Network:**
  - The settle waits for network idle (`web.networkIdle`, `web.networkIgnore`).
  - `web.mocks`, `web.block` and `mockRequest` use the Fetch domain.
  - Service workers are bypassed while mocks are active.
- **Failure evidence:** the CDP screencast (`Page.startScreencast` JPEG frames, the last `videoSeconds`) written as `screencast.json` + frames, and console calls, page errors, `Log` entries and failed or 4xx/5xx requests (`console.log`).
- **Cross-origin iframes:** reached over their own DevTools sessions (`web.frames`). Relations such as `below:` and mocks don't reach inside them.
- **Verification:** tested against real headless Chrome on macOS only. Linux is untested.

## Headless (`crates/atalanta-headless`, `crates/atalanta-flutter-bridge`)

Headless drivers run without a device. Native headless is an approximate renderer for smoke checks. Flutter headless runs your app's own widget tests, and you start the Dart side.

- **Native headless:**
  - A CPU renderer (Taffy layout, tiny-skia paint) for Android layout XML (also read out of an APK) and iOS `.xib`/`.storyboard`. It needs no emulator.
  - It is an approximate smoke renderer:
    - taps do nothing;
    - `inputText` appends;
    - images, shadows, transforms and custom fonts are not drawn (each gives one warning).
  - Config: `headless.width/height/density/fontScale/appPath/initialLayout`.
- **Flutter headless:**
  - A JSON-lines TCP connection to a Dart process running `flutter test` with the `atalanta_flutter_helper` package (`crates/atalanta-flutter-bridge/dart`). You start the Dart side yourself.
  - It reads the semantics tree and needs Flutter 3.19 or newer.
  - Tested with `flutter test` on the host only.

## In-app sync probes

Use a probe when polling the screen is not enough to tell that the app is idle. Probes are optional libraries for debug builds, and they tell Atalanta when the app is idle. See [ARCHITECTURE.md#sync](ARCHITECTURE.md#sync).

- **iOS** `probes/ios/AtalantaSyncProbe` (SwiftPM):
  - Call `AtalantaSyncProbe.start()`. It tracks run loop work, animations, URL requests, timers and `performSelector:afterDelay:` work.
  - React Native: with `framework: react_native` it also waits for JS timers (`RCTTiming`), Fabric mounts and RN loading. *Checked against fake ObjC classes only, not a real RN app.*
  - It uses port 19400 (`ATALANTA_SYNC_PORT`). Real devices reach it over usbmux.
  - *Run in a real app on an iOS 26 simulator (`tests/apps/ios-testbed`); not yet on a real iPhone.*
- **Android** `probes/android/atalanta-sync-probe`:
  - Call `AtalantaSyncProbe.start(this)`. It tracks the main looper, animations and delayed main-looper messages due within the horizon (1.5 s or `sync.maxTimerMs`; `ignoreTimerCallbacks` excludes the app's own pollers).
  - Network: add `AtalantaOkHttpInterceptor` to the app's OkHttp client, or report requests yourself.
  - React Native: with `framework: react_native` it also waits for JS timers, RN network calls, native animations and Fabric mounts. *Host-checked with fakes only.*
  - It uses port 19401 through `adb forward`.
  - Both probes speak protocol 4 (`framework` in `config` and the reply, plus `unknown`).
  - *Built and run in a real app on an API 34 emulator (`tests/apps/flutter-testbed`, `android-probe-check.sh`); not yet on a real device.*

