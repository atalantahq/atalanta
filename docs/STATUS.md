# Verification status

The latest release is Atalanta 0.2.1. What has been run, where, and what has not. Last updated 2026-11-26.

Each feature has one of four states:

- **Hardware**: run on a real phone or tablet.
- **Verified**: run on an Android emulator, an iOS simulator or real headless Chrome.
- **Host tests**: tested on the development machine against fakes or mock servers, never on a device.
- **Not run**: no run of any kind yet.

## Summary

| Target | State |
|---|---|
| Android emulators (API 33, 34 and 36, arm64) | Verified for most features on API 33 and 34. On API 36 (Android 16, a tablet image): the test-app suites, the Settings smoke, the tree server and `freezeStatusBar`, 2026-11-26. Android 17 (API 37) is in the CI matrix only and has not run. |
| iOS simulators (iOS 26, Xcode 26) | Verified through WebDriverAgent and AtalantaRunner. Some recent changes are host tests only. |
| Web | Verified with headless Chrome on macOS, and on Linux in CI. Firefox (`web.browser: firefox`, WebDriver BiDi) is new and run locally only; Safari is not supported. |
| Android hardware | One tablet (Android 14): the Settings app and the trust gates. |
| iPhone hardware | One iPhone 12 (iOS 26.5, wired): Settings, the test apps and the trust gates, with WebDriverAgent and AtalantaRunner. The Wi-Fi runner has not been run on a phone. |
| API tests | Verified against local HTTP servers and a public server over TLS (macOS), and in CI on Linux over TLS to a server with a private CA and to a public one; expired and wrong-host certificates are refused. |
| CI and releases | The GitHub Action runs on GitHub in `dogfood-action.yml` (headless Chrome, every pull request and nightly). The device workflows (`device-smoke.yml`, `flutter-bridge.yml`, `probes.yml`) have never run there. Release binaries, Homebrew, crates.io and npm are published (0.2.1). |
| Device clouds | Not run. |

`atalanta run` and `validate` print an experimental warning for each feature a suite uses that hasn't run on a device yet.

## By feature

### Writing and running tests

| Feature | State | Not yet verified |
|---|---|---|
| Parser, validator, schema, selectors, settle, healing, visual comparison | Host tests | Covered on devices indirectly by the smoke and test-app suites |
| Healed selectors written as a patch (`healed.patch`) | Host tests, including `git apply` | A healed run on a device |
| `launchApp` arguments reaching the app | Hardware (iPhone 12), Verified (Android emulator; iOS simulator with both runners, AtalantaRunner since 2026-11-28) | — |
| Parallel runs, sharding, retries on another device | Verified; on two Android emulators (2026-11-28) one or both killed mid-run are retired and the work moves or fails at once (exit 3), SIGTERM, `--test-timeout`, `--timeout` and an adb server restart mid-run | Large device pools |
| `http` steps and API-only suites | Verified (local servers and TLS, macOS and Linux) | — |
| Proxies and custom certificates | Verified for `http` steps (mitmproxy 12.3.1 and a custom CA, macOS, `scripts/tls-api-smoke.sh`) | AI providers through a proxy; Linux |
| Memory check (`config.performance`) | Verified (API 34 emulator: peak PSS and Java heap recorded per test) | A real device; Android only |
| `exec` step, `drag`, login with keychain and TOTP secrets | Verified (headless Chrome) | Android and iOS |
| Maestro converter | Host tests | Device-only commands (permissions, media, keychain, airplane mode) |
| `when:` on steps and `runFlow`; `repeat:` with `times`, `while`, a 100-round cap and a time budget | Verified (headless Chrome, `data:` pages) | Android and iOS |
| `atalanta run` and `validate` on a Maestro flow file (`--format`, auto-detected), conditional `runFlow` and `repeat` converted | Verified (headless Chrome, `tests/fixtures/maestro_compat/conditional_web.yaml`) | Android and iOS |
| Steps inside `repeat:` reported one row each with their source line (JSON, JUnit, trace, HTML report, `failures.md`); the platform check looks inside `repeat:`; a Maestro workspace's `config.yaml` is skipped in a folder run | Verified (headless Chrome) | Android and iOS |
| CTRF report (`--report ctrf`) | Host tests | A report read by a CTRF consumer |
| Accessibility findings with WCAG criteria, SARIF report (`--report sarif`) | Host tests | GitHub code scanning reading the file |
| `setLocation` | iOS simulator (iOS 26, the testbed's Device screen read it back), Android emulator (API 34 and 36, the testbed's Location screen read it back) and headless Chrome | Real devices are not supported |
| `setAppearance` | iOS simulator, Android emulator (API 36, read back with `cmd uimode`) and headless Chrome | A real Android device; a real iPhone is not supported |
| `setLocale` | iOS simulator (the app relaunches in the locale), Android emulator (API 36, read back with `get-app-locales`) and headless Chrome | A real Android device |
| `setOrientation` | iOS simulator with both runners, Android emulator (API 36 tablet, whose natural orientation is landscape) and headless Chrome | An Android phone emulator or device |
| `setClipboard`, `assertClipboard` | iOS simulator (set, read back, and text the app copied) and headless Chrome on localhost (the page needs https or localhost) | Android is not supported (adb can't reach the clipboard) |
| `sendPush` | iOS simulator (the testbed shows the pushed notification) | A real iPhone, Android and web are not supported |
| `setNetwork` | Android emulator (API 36, Wi-Fi and data off and back on; API 34, the testbed's fetch fails offline and works again online) and headless Chrome | A real Android device, Firefox; iOS is not supported |
| `pushFile`, `pullFile` | iOS simulator (testbed) and Android emulator (API 34 and 36, a debuggable build, binary contents) | A real Android device; a real iPhone and web are not supported |
| `validate`, `doctor`, `init` | Verified | — |
| `init` with no device or no app in front: a menu offering the web example | Host tests (scripted input and a fake adb); the web command itself run on headless Chrome | The menu in a real terminal |
| `doctor` hints for the iOS Team ID and for Command Line Tools without Xcode | Host tests with fake tools | A real iPhone |

### Android

| Feature | State | Not yet verified |
|---|---|---|
| Tree server (UI reads, input, screenshots) | Verified up to protocol 19 (API 34 and API 36 emulators, 2026-11-26; on API 36 one device-backed test, `dumps_from_a_real_device`, failed 2 of 5 runs); Hardware up to 17 (tablet, Settings) | Protocols 18 and 19 on a real device |
| Video and logs for failures | Verified, with the video server's handshake (API 34 emulator) | The handshake on a real device |
| System dialogs and permission prompts | Verified; Android grants by button id in any language | Localized prompts on a device |
| `hideKeyboard`, scrolling with the keyboard up | Verified | Hiding the keyboard before a covered tap; taps forced with `force: true`. iOS has no `hideKeyboard` |
| `scrollUntilVisible` turns back once when a scroll moves nothing | Verified (API 34 emulator, test-app list test: 5 of 30 runs failed before, 0 of 30 after) | iOS and web |
| Status bar freeze (`freezeStatusBar`) | Verified (API 34 emulator: frozen at 12:00 and compared, demo mode left after the run; API 36 emulator with an edge-to-edge app, masked and frozen) | API 33 and older; a real Android device |
| Apps that target Android 16 (SDK 36): `pressKey: back`, edge-to-edge | Verified (API 36 emulator, `tests/apps/android-testbed` built with `TARGET_SDK=36`). A tap on a target under the app's own action bar is refused with the cause | A real device; Android 17 |
| Tablet layouts | Two-pane test app verified (API 34 at tablet size, API 36 tablet image). One Settings smoke suite (`tests/smoke/android-settings.yaml`, `when:` on the two-pane view) passes on an API 34 phone, API 34 at tablet size and the API 36 tablet image | A real tablet on Android 16 |
| Advanced Protection Mode on | Verified (API 36 emulator: installs, the tree server and the suites behave the same) | A real device; Android 17 |
| Content inside an Android WebView (find by text and HTML id, tap, `inputText`, assertions, links, back) | Verified (API 34 emulator, WebView 113, `tests/apps/android-testbed/webview.yaml`); the tree server waits once for a WebView's page on the first read | A real device. Back inside a WebView on target SDK 36 checked on the API 36 tablet emulator |
| In-app sync probe | Verified (built for the first time and run in a Flutter app on an API 34 emulator) | A real device; React Native |

### iOS

| Feature | State | Not yet verified |
|---|---|---|
| WebDriverAgent driver | Verified; Hardware (iPhone 12) | — |
| A WebView page that never finishes loading | Verified (iOS 26 simulator, `tests/apps/ios-testbed`, both runners) | A real iPhone |
| App container lookups cached per install | Verified (iOS 26 simulator, 40 suite runs) | — |
| AtalantaRunner (Atalanta's own runner) | Verified (iOS 26 simulator, 2026-11-26: Settings smoke and all of `tests/apps/ios-testbed`, picker wheels included; 2026-11-29: permission prompts answered from a reset permission, iPhone 17 and 16e); built, signed and launched on an iPhone 12 over Wi-Fi; Hardware (iPhone 12, iOS 26.5, wired, 2026-11-29: Settings smoke, `tests/apps/ios-testbed` and the echo app 3/3, the location prompt answered) | — |
| Real iPhones over USB | Hardware (iPhone 12) | — |
| Real iPhones over Wi-Fi (`ios.allowWifiRunner`) | Hardware up to the runner's launch (iPhone 12, iOS 26.5, CoreDevice tunnel) | A full suite |
| Typed text read back on real iPhones (the Xcode 27 text-entry regression) | Host tests against a fake WebDriverAgent that drops characters | A real iPhone on Xcode 27 |
| `doctor` checks per real iPhone (Developer Mode, USB or Wi-Fi-only pairing) | Host tests with a fake `devicectl` | A real iPhone |
| Crash detection on real iPhones | Host tests | Any phone |
| Tap checks (`ios.verifyTap`) | Verified | A real iPhone |
| Content under sheets, popovers and alerts | Hardware (iPhone 12, SwiftUI page sheet) | Popovers and in-app alerts |
| iOS picker wheels (`inputText` on a wheel) | Verified (iOS 26 simulator, `tests/apps/ios-testbed`) | A real iPhone |
| `pressKey: back on iOS` | Verified on a simulator (`tests/apps/ios-testbed` list test) | A real iPhone |
| Permission prompts in other languages | Verified (de-DE iOS 26 simulator: location); labels for every language from the runtime's own strings (`scripts/ios-dialog-labels.py`) | A real iPhone |
| In-app sync probe (`sync.mode: native`) | Verified (iOS 26 simulator, linked into `tests/apps/ios-testbed`; fixed a stall on iOS 26 glass controls) | A real iPhone |
| WebDriverAgent screen stream bound to loopback | Verified: listens on 127.0.0.1 only (iOS 26 simulator) | — |

### Web

| Feature | State | Not yet verified |
|---|---|---|
| Chrome driver: roles, frames, mocks, device profiles, parallel contexts | Verified (macOS and Linux) | — |
| Popups and new tabs, iframe banners, per-key typing | Verified (macOS) | Linux |
| Firefox (`web.browser: firefox`) | Run locally on headless Firefox 161 (macOS): `tests/firefox.rs` (find, tap, type, clear, select, settle, confirm dialogs, scroll, screenshot, link, back, goto) and the web smoke and example suites through the CLI. No mocks, block, network wait, cross-origin frames, file inputs, device profiles, `--parallel` or video yet (the unsupported config is refused, and so are the device-state steps and `mockRequest`, at `validate`) | 2026-11-26 |
| A click on a cross-origin frame that has not painted yet: retried, and `inputText` fails instead of losing the text | Host tests and headless Chrome (macOS), including under load | A real payment page |
| Chrome profiles left by a killed run are removed at the next start | Unit test (dead owner removed, live owner and recent dirs kept) | A real Chrome killed with SIGKILL |
| Safari | Out of scope before 1.0 | — |

### Agents and AI

| Feature | State | Not yet verified |
|---|---|---|
| `atalanta explore` with a real model | Verified (trust-benchmark pilot, AndroidWorld runs) | iOS observation geometry; the second-pass repair options |
| Prompt injection from on-screen text | Host tests with a scripted model that obeys the screen (`crates/atalanta-explore/tests/injection.rs`) | A real model; a secret can be steered into a non-password field ([SECURITY.md](SECURITY.md), A-4) |
| Secure fields blacked out in screenshots sent to a model (`verify:`, `explore`, MCP `screenshot`) | Host tests | A device or simulator screenshot |
| Spend per written test, repair included (`explore` summary and `--json`) | Host tests | A run with a real model |
| Trust gates (`atalanta gate`, `verify-change`) | Hardware (iPhone 12, Android tablet) | — |
| Agent commands (`snapshot`, `tap`, `type`, `export`) | Verified; Hardware (tablet) | — |
| MCP server | Verified (Android emulator) | iOS over MCP |
| MCP tasks extension (2026-07-28) for `run`, `run_task` and `verify_change` | Host tests: polling, and `subscriptions/listen` pushing `notifications/tasks` | A real client that uses the extension |
| `atalanta mcp install` | Host tests | The client apps reading the written config |
| AI providers (Anthropic, OpenAI-compatible, Azure, Bedrock, Vertex) | Host tests against mock servers; the pilot used Anthropic | The other providers against their real APIs |
| Default models | Provisional | `atalanta nl-eval --recommend` with real keys |

### Failure evidence and the console

| Feature | State | Not yet verified |
|---|---|---|
| Video, logs and `trace.html` (Android, iOS simulator, web) | Verified | iOS hardware |
| `--pause-on-failure` | Verified | — |
| Console live mirror | Verified (Android, iOS simulator, web) | iOS hardware |
| Console input, run and explore panels, diagnostics | Verified (Android) | iOS |
| Console HTTP API | Verified | — |
| Screenshot review page (`/review`) | Host tests | A browser run |

### Frameworks

| Feature | State | Not yet verified |
|---|---|---|
| React Native (`framework: react_native`) | Verified without the probe (`tests/apps/rn-testbed`, Expo, iOS 26 simulator: typing, a 50-row list, a modal); the probe's React Native hooks are host tests | A device; the probe in a React Native app |
| Flutter bridge (`framework: flutter`) | Host tests | A real Flutter app |
| A Flutter app through the native driver (Semantics tree, no bridge) | Verified (iOS 26 simulator, `tests/apps/flutter-testbed`: typing, a 50-row list, a dialog) | Android; a real device |

### CI and distribution

| Feature | State | Not yet verified |
|---|---|---|
| Opt-in CI workflows (device smoke, Flutter bridge, probes) | Syntax checked | Never run on GitHub |
| API tests over TLS on Linux (`api-tls.yml`) | Verified on GitHub Actions (private-CA server behind Caddy, and a public server; every pull request and nightly) | The mitmproxy run (added to the workflow, not run on GitHub yet) |
| GitHub Action (`action.yml`) | Verified on GitHub Actions (`dogfood-action.yml`: sharded headless-Chrome suite, then check mode; every pull request and nightly) | Android and iOS jobs |
| Compile-only CI jobs for the Android sync probe and AtalantaRunner | Syntax checked | Never run on GitHub |
| Trusted publishing to crates.io and npm in `release.yml` | Syntax checked; tokens stay as the fallback | A release; the publishers are not registered yet |
| `scripts/soak.sh` (run a suite n times, count flaky runs) | Verified (headless Chrome, the web example 30 times: 30 passed, 0 flaky, 2026-11-26) | A device run |
| Release binaries, install script, Homebrew | Released (0.2.0, 0.2.1) | |
| npm and crates.io packages | Published (crates.io 0.2.0 and 0.2.1, npm 0.2.1) | The npm install on each platform |

## Real hardware

- **iPhone 12** (iOS 26.5, wired), November 2026: the Settings smoke suite, a page-sheet check, the trust gates, and `launchApp` arguments with a test app. Four problems found in the first run were fixed the same day.
- **Android tablet** (Android 14, 1200x1920), November 2026: the agent commands and the trust gates in Settings. The Settings smoke suite is written for phones and stops at a step that the tablet's two-pane layout makes meaningless.

## Performance

Measured on one Apple Silicon Mac with an Android 14 emulator and iOS 26 simulators. Numbers will vary with the machine.

| What | Result |
|---|---|
| Android UI tree read (tree server) | 2.7 ms median, 5.8 ms p90; `uiautomator dump` takes about 2 s |
| Android Settings smoke suite (6 steps) | 2–4 s per test |
| Head to head with Maestro 2.3.0 (8-step Settings flow, whole CLI run, API 34 emulator, 12 rounds) | Atalanta 2.6 s median, Maestro 30.7 s median ([BENCHMARKS.md](BENCHMARKS.md)) |
| iOS Settings smoke suite (5 steps) | About 7–8 s with the runner kept running (`ATALANTA_KEEP_WDA=1`), either runner; 11 s (AtalantaRunner) and 15 s (WebDriverAgent) when it has to start. Release build, iOS 26 simulator, 2026-11-26 |
| Settle after a tap on iOS (Settings, iOS 26 simulator, WebDriverAgent) | General keeps changing for about 0.9 s after the tap returns: the push, the large title, a scroll indicator, then iOS 26 Settings adding and removing a search field and toolbar. About settles on Atalanta's 700 ms hold, about 0.15 s after the screen goes quiet. Nothing Atalanta counts as change by mistake. 2026-11-27 |
| Cold runner build (Xcode 26) | AtalantaRunner 25 s; WebDriverAgent 47 s |
| `atalanta --version`, `validate` | under 20 ms |
| Peak memory, Android smoke run | about 15 MB |
| Failure evidence overhead (video and logs on) | about 15% per step on an Android emulator |

More measurements and how to reproduce them: [BENCHMARKS.md](BENCHMARKS.md).

## Reporting a result

If you run Atalanta on a device or setup that this page lists as not run, a short issue with what you ran and what happened helps more than anything else at this stage.
