#!/usr/bin/env bash
# SPDX-FileCopyrightText: the Atalanta authors
# SPDX-License-Identifier: AGPL-3.0-only
#
# Builds the Flutter testbed app (debug APK), installs it on the running
# Android emulator, then runs the Atalanta suite against it. Requires an
# Android emulator already booted (adb devices shows it).
#
# Requires: flutter, adb, and target/debug/atalanta already built.
set -euo pipefail

cd "$(dirname "$0")"

ROOT="$(cd ../../.. && pwd)"
ATALANTA="${ATALANTA:-$ROOT/target/debug/atalanta}"
APK="build/app/outputs/flutter-apk/app-debug.apk"
SERIAL="${ANDROID_SERIAL:-emulator-5554}"

# 1. Build the debug APK.
flutter build apk --debug

# 2. Install it on the running emulator.
adb -s "$SERIAL" install -r "$APK"

# 3. Run the Atalanta suite from the repo root.
ARTIFACTS_DIR="$(mktemp -d)"
set +e
OUTPUT="$(RUST_LOG=atalanta_core=debug "$ATALANTA" run "$ROOT/tests/apps/flutter-testbed/testbed.yaml" -p android -d "$SERIAL" --artifacts-dir "$ARTIFACTS_DIR" 2>&1)"
code=$?
set -e

echo "$OUTPUT"
if [ "$code" -eq 0 ] && grep -q "native sync probe identified" <<<"$OUTPUT"; then
  echo "PASS"
  rm -rf "$ARTIFACTS_DIR"
  exit 0
else
  echo "FAIL (exit $code)"
  rm -rf "$ARTIFACTS_DIR"
  exit 1
fi
