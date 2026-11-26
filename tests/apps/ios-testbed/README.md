# Atalanta Testbed (iOS)

A tiny SwiftUI test app that the iOS smoke and feature-verification suites drive instead of the OS Settings app. One screen per feature: form, list, sheet, picker, permissions, network, webview, crash.

Prerequisites: Xcode, `xcodegen` and a booted simulator.

## Build

```
./build.sh
```

It prints the path to `AtalantaTestbed.app`.

## Install and run on a booted simulator

```
xcrun simctl install booted build/Build/Products/Debug-iphonesimulator/AtalantaTestbed.app
atalanta run tests/apps/ios-testbed/testbed.yaml
```

For the network test, launch with `-fetchURL`:

```
atalanta run tests/apps/ios-testbed/testbed.yaml -d <udid> --launch-arguments fetchURL=https://example.com
```

The crash and permissions suites live in `crash.yaml` and `permissions.yaml`.
