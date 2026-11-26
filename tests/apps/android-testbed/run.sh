#!/usr/bin/env bash
# SPDX-FileCopyrightText: the Atalanta authors
# SPDX-License-Identifier: AGPL-3.0-only

# Install the android-testbed APK onto a running emulator/device and run the
# Atalanta suites against it. Prints PASS/FAIL per suite.
set -euo pipefail
# Resolve repo root before cd'ing into the app dir.
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
cd "$SCRIPT_DIR"

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
ADB="${ATALANTA_ADB_PATH:-$SDK/platform-tools/adb}"
# Default to the workspace-built atalanta binary, then a cargo install location.
ATALANTA="${ATALANTA:-$REPO_ROOT/target/debug/atalanta}"

for f in "$ADB" "$ATALANTA"; do
    [ -x "$f" ] || { echo "missing executable $f" >&2; exit 1; }
done

# Pick a device: $ANDROID_SERIAL, else the first adb device in state "device".
if [ -n "${ANDROID_SERIAL:-}" ]; then
    DEVICE="$ANDROID_SERIAL"
else
    DEVICES=$("$ADB" devices | awk '$2 == "device" {print $1}')
    DEVICE_COUNT=$(printf '%s\n' "$DEVICES" | grep -c .)
    if [ "$DEVICE_COUNT" -eq 0 ]; then
        echo "no device/emulator in state 'device' (run 'adb devices')" >&2
        exit 1
    fi
    if [ "$DEVICE_COUNT" -gt 1 ]; then
        echo "multiple devices; set ANDROID_SERIAL" >&2
        printf '%s\n' "$DEVICES" >&2
        exit 1
    fi
    DEVICE="$DEVICES"
fi

"$ADB" -s "$DEVICE" wait-for-device
for i in $(seq 1 180); do
    state=$("$ADB" -s "$DEVICE" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')
    if [ "$state" = "1" ]; then break; fi
    sleep 1
done
[ "$state" = "1" ] || { echo "device did not finish booting" >&2; exit 1; }

echo "device: $($ADB -s "$DEVICE" shell getprop ro.product.model | tr -d '\r')"

./build.sh
if [ "${TARGET_SDK:-34}" = 34 ]; then APK=build/atalanta-testbed.apk; else APK="build/atalanta-testbed-target$TARGET_SDK.apk"; fi
"$ADB" -s "$DEVICE" uninstall dev.atalanta.testbed >/dev/null 2>&1 || true
"$ADB" -s "$DEVICE" install -r "$APK"

fail=0
for suite in testbed.yaml crash.yaml permissions.yaml webview.yaml; do
    echo "=== $suite ==="
    if "$ATALANTA" run "$suite" --device "$DEVICE"; then
        echo "PASS $suite"
    else
        rc=$?
        echo "FAIL $suite (exit $rc)"
        # crash.yaml is expected to FAIL reporting a crash: count as PASS when
        # it exits non-zero and names a crash.
        if [ "$suite" = "crash.yaml" ] && [ "$rc" -ne 0 ]; then
            if grep -qi "crashed" ./atalanta-results/failures.md 2>/dev/null; then
                echo "crash.yaml failed as expected (app crashed) -> PASS"
                continue
            fi
        fi
        fail=1
    fi
done

if [ "$fail" -eq 0 ]; then
    echo "PASS all suites"
else
    echo "FAIL one or more suites"
fi
exit "$fail"
