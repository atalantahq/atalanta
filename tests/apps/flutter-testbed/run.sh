#!/usr/bin/env bash
# SPDX-FileCopyrightText: the Atalanta authors
# SPDX-License-Identifier: AGPL-3.0-only
#
# Builds the Flutter testbed app, installs it on a booted iOS simulator and
# runs the Atalanta suite against it. Prints PASS / FAIL and exits with the
# suite's exit code.
set -euo pipefail

cd "$(dirname "$0")"

# 1. Build the app for the simulator.
flutter build ios --simulator --debug

# 2. Pick the booted simulator named "iPhone 17 Pro", else the first booted one.
udid="$(xcrun simctl list devices booted -j \
  | python3 -c '
import json, sys
data = json.load(sys.stdin)
for runtime, devs in data["devices"].items():
    for d in devs:
        if d["state"] == "Booted" and d["name"] == "iPhone 17 Pro":
            print(d["udid"]); sys.exit(0)
for runtime, devs in data["devices"].items():
    for d in devs:
        if d["state"] == "Booted":
            print(d["udid"]); sys.exit(0)
sys.exit(1)
')"

# 3. Install the built app.
xcrun simctl install "$udid" build/ios/iphonesimulator/Runner.app

# 4. Run the Atalanta suite from the repo root.
ROOT="$(cd ../../.. && pwd)"
ATALANTA="${ATALANTA:-$ROOT/target/debug/atalanta}"
ARTIFACTS_DIR="$(mktemp -d)"

set +e
"$ATALANTA" run "$ROOT/tests/apps/flutter-testbed/testbed.yaml" -d "$udid" --artifacts-dir "$ARTIFACTS_DIR"
code=$?
set -e

if [ "$code" -eq 0 ]; then
  echo "PASS"
else
  echo "FAIL (exit $code)"
fi
rm -rf "$ARTIFACTS_DIR"
exit "$code"
