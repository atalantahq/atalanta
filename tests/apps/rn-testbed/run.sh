#!/usr/bin/env bash
# SPDX-FileCopyrightText: the Atalanta authors
# SPDX-License-Identifier: AGPL-3.0-only

set -euo pipefail

cd "$(dirname "$0")"

APP_DIR="$(pwd)"
REPO_ROOT="$(cd ../../.. && pwd)"
ATALANTA="${ATALANTA:-$REPO_ROOT/target/debug/atalanta}"

[ -d node_modules ] || npm ci

# Build the app (Expo prebuild creates the ios/ workspace).
if [ ! -d ios ]; then
  npx expo prebuild --platform ios --no-install
fi

# Install CocoaPods dependencies.
(cd ios && pod install)

# Patch an Xcode 26 / Swift 6 strict-concurrency error in the expo-modules-jsi
# pod source (gitignored, not our code): `withEncodedValue` takes an
# `@JavaScriptActor encode` parameter but isn't itself isolated, so calling
# `encode(...)` is rejected, and so are its `setProperty(_:encodingWith:)`
# callers. Marking it and those callers `@JavaScriptActor` matches the parameter and is
# safe: the runtime can't be deallocated during the call (see source comment).
# This is only for the simulator build.
POD_FILE="$(find node_modules/expo-modules-jsi -name JavaScriptObject.swift | head -1)"
if [ -n "${POD_FILE:-}" ] && [ -f "$POD_FILE" ]; then
  python3 - "$POD_FILE" <<'EOF'
import sys
p = sys.argv[1]
s = open(p).read()
old1 = """  public func setProperty(
    _ propName: borrowing JavaScriptPropNameID,
    encodingWith encode: @JavaScriptActor (borrowing JavaScriptValue.Slot, borrowing JavaScriptRuntime) throws -> Void
  ) rethrows {"""
new1 = """  @JavaScriptActor
  public func setProperty(
    _ propName: borrowing JavaScriptPropNameID,
    encodingWith encode: @JavaScriptActor (borrowing JavaScriptValue.Slot, borrowing JavaScriptRuntime) throws -> Void
  ) rethrows {"""
old2 = """  public func setProperty(
    _ name: String,
    encodingWith encode: @JavaScriptActor (borrowing JavaScriptValue.Slot, borrowing JavaScriptRuntime) throws -> Void
  ) rethrows {"""
new2 = """  @JavaScriptActor
  public func setProperty(
    _ name: String,
    encodingWith encode: @JavaScriptActor (borrowing JavaScriptValue.Slot, borrowing JavaScriptRuntime) throws -> Void
  ) rethrows {"""
old3 = """private func withEncodedValue("""
new3 = """@JavaScriptActor
private func withEncodedValue("""
count = 0
for old, new in ((old1, new1), (old2, new2), (old3, new3)):
    if new not in s:
        if old not in s:
            raise SystemExit("pattern not found: %r" % old)
        s = s.replace(old, new, 1)
        count += 1
if count:
    open(p, "w").write(s)
    print("patched %d functions in %s" % (count, p))
else:
    print("already patched %s" % p)
EOF
fi

# Build a Release simulator .app (no Metro server needed).
# Swift 5 language mode keeps actor-isolation as warnings, not errors, which
# avoids Xcode 26 / Swift 6 strict-concurrency failures in gitignored pod code
# (expo-modules-jsi).
xcodebuild -workspace ios/rntestbed.xcworkspace -scheme rntestbed \
  -sdk iphonesimulator -configuration Release -derivedDataPath build \
  CODE_SIGNING_ALLOWED=NO SWIFT_STRICT_CONCURRENCY=off SWIFT_LANGUAGE_VERSION=5 -quiet build
APP_PATH="$(find build/Build/Products/Release-iphonesimulator -maxdepth 1 -name '*.app' | head -n 1)"
if [ -z "$APP_PATH" ]; then
  echo "No .app found in build output" >&2
  exit 1
fi

# Pick the booted simulator named "iPhone 17 Pro", else the first booted one.
DEVICE_JSON="$(xcrun simctl list devices booted -j)"
UDID="$(echo "$DEVICE_JSON" | python3 -c '
import json, sys
data = json.load(sys.stdin)
for runtime, devs in data["devices"].items():
    for d in devs:
        if d["name"] == "iPhone 17 Pro" and d["state"] == "Booted":
            print(d["udid"])
            sys.exit(0)
for runtime, devs in data["devices"].items():
    for d in devs:
        if d["state"] == "Booted":
            print(d["udid"])
            sys.exit(0)
sys.exit(1)
')"

if [ -z "$UDID" ]; then
  echo "No booted simulator found" >&2
  exit 1
fi

xcrun simctl install "$UDID" "$APP_PATH"

ARTIFACTS_DIR="$(mktemp -d -t rn-testbed-artifacts)"

set +e
"$ATALANTA" run "$APP_DIR/testbed.yaml" -d "$UDID" --artifacts-dir "$ARTIFACTS_DIR"
CODE=$?
set -e

rm -rf "$ARTIFACTS_DIR"
exit "$CODE"
