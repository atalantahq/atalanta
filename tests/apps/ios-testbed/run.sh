#!/usr/bin/env bash
# SPDX-FileCopyrightText: the Atalanta authors
# SPDX-License-Identifier: AGPL-3.0-only

# Builds the testbed, installs it on a booted simulator ($UDID, else one
# named "iPhone 17", else the first booted) and runs its suites.
set -euo pipefail
cd "$(dirname "$0")/../../.."

(cd tests/apps/ios-testbed && ./build.sh >/dev/null)
APP=tests/apps/ios-testbed/build/Build/Products/Debug-iphonesimulator/AtalantaTestbed.app
ATALANTA="${ATALANTA:-target/debug/atalanta}"

UDID="${UDID:-$(xcrun simctl list devices booted -j | python3 -c '
import json, sys
devs = [d for ds in json.load(sys.stdin)["devices"].values() for d in ds if d["state"] == "Booted"]
devs.sort(key=lambda d: d["name"] != "iPhone 17")
print(devs[0]["udid"] if devs else "")
')}"
[ -n "$UDID" ] || { echo "FAIL: no booted simulator" >&2; exit 1; }
xcrun simctl install "$UDID" "$APP"

OUT="$(mktemp -d)"
trap 'rm -rf "$OUT"' EXIT
fail=0
for suite in testbed permissions; do
    if "$ATALANTA" run "tests/apps/ios-testbed/$suite.yaml" -d "$UDID" --artifacts-dir "$OUT/$suite"; then
        echo "PASS $suite"
    else
        echo "FAIL $suite"; fail=1
    fi
done

# The crash suite must fail, and say the app crashed.
if "$ATALANTA" run tests/apps/ios-testbed/crash.yaml -d "$UDID" --artifacts-dir "$OUT/crash" >"$OUT/crash.log" 2>&1; then
    echo "FAIL crash: the run passed"; fail=1
elif grep -q "crashed" "$OUT/crash.log"; then
    echo "PASS crash (detected)"
else
    echo "FAIL crash: no crash reported"; cat "$OUT/crash.log"; fail=1
fi
exit $fail
