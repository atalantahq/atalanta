# Atalanta Testbed app (Android)

A tiny Android test app (`package: dev.atalanta.testbed`) driven by Atalanta
smoke/feature suites instead of the OS Settings app. Built without Gradle using
`aapt2`, `javac`, `d8`, `zipalign` and `apksigner` from the Android SDK.

## Screens

- **Home** — list of buttons, one per screen.
- **Form** — name + password fields, an "I agree" checkbox, a Submit button that
  writes a greeting.
- **List** — 100 rows; tapping a row opens its detail.
- **Dialog** — shows an app-owned `AlertDialog`.
- **Spinner** — fruit picker (Apple/Banana/Cherry/Date) echoing the choice.
- **Permissions** — requests `ACCESS_FINE_LOCATION`, reports granted/denied.
- **Location** — shows the device's current GPS fix (`lat=… lon=…`), set by
  `setLocation` via `adb emu geo fix`. Driven by `device-state.yaml`.
- **Network** — fetches the `fetchURL` launch-intent extra, shows HTTP status +
  body.
- **Crash** — throws a `RuntimeException` (used by `crash.yaml`, expected to
  fail reporting a crash).
- **WebView** — a `WebView` showing `assets/webview.html`: a heading, a name
  field, a Greet button that writes a greeting, and a link to a receipt page.
  `webview.yaml` drives it through the accessibility nodes Chromium exposes.

## Build

```
./build.sh                 # -> build/atalanta-testbed.apk (target SDK 34)
TARGET_SDK=36 ./build.sh   # -> build/atalanta-testbed-target36.apk
```

Builds are signed with `~/.atalanta/testbed-debug.keystore`, created on the first build, so
`adb install -r` works over an earlier build.

The target-36 variant gets Android 16's behaviour for apps that target it:
edge to edge with no opt-out, and back delivered as a back callback instead
of `KEYCODE_BACK`. `TestbedApp` pads every screen by its window insets, as
such an app must; without that the action bar covers the top of each screen.
`run.sh` honours `TARGET_SDK` too.

`PLATFORM` and `BUILD_TOOLS` are overridable; defaults come from
`probes/android/atalanta-tree-server/toolchain.env`.

## Install / run

```
adb install -r build/atalanta-testbed.apk
adb shell am start -n dev.atalanta.testbed/.HomeActivity
```

The `run.sh` script installs the app, waits for the device, and runs the
Atalanta suites (`testbed.yaml`, `crash.yaml`, `permissions.yaml`,
`webview.yaml`) against it.
On a tablet (smallest width 600dp or more) Home shows the form next to the
screen list; `tablet.yaml` fills it in there.
