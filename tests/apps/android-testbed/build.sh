#!/usr/bin/env bash
# SPDX-FileCopyrightText: the Atalanta authors
# SPDX-License-Identifier: AGPL-3.0-only

# Build the Atalanta Testbed test app (tests/apps/android-testbed) into an APK,
# the same way as probes/android/atalanta-tree-server/build.sh: no Gradle.
set -euo pipefail
cd "$(dirname "$0")"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
# Pinned, same as the tree server: TREE_PLATFORM / TREE_BUILD_TOOLS, overridable
# with PLATFORM / BUILD_TOOLS.
# shellcheck disable=SC1091  # toolchain.env, next to the tree-server script
. ../../../probes/android/atalanta-tree-server/toolchain.env
PLATFORM="${PLATFORM:-$TREE_PLATFORM}"
BUILD_TOOLS="${BUILD_TOOLS:-$TREE_BUILD_TOOLS}"
# TARGET_SDK=36 builds the variant that gets Android 16's target-36 behaviour
# (forced edge-to-edge, no KEYCODE_BACK dispatch) next to the default APK.
TARGET_SDK="${TARGET_SDK:-34}"
if [ "$TARGET_SDK" = 34 ]; then APK=atalanta-testbed.apk; else APK="atalanta-testbed-target$TARGET_SDK.apk"; fi
ANDROID_JAR="$SDK/platforms/$PLATFORM/android.jar"
AAPT2="$SDK/build-tools/$BUILD_TOOLS/aapt2"
D8="$SDK/build-tools/$BUILD_TOOLS/d8"
ZIPALIGN="$SDK/build-tools/$BUILD_TOOLS/zipalign"
APKSIGNER="$SDK/build-tools/$BUILD_TOOLS/apksigner"
for f in "$AAPT2" "$D8" "$ZIPALIGN" "$APKSIGNER" "$ANDROID_JAR"; do
    [ -e "$f" ] || { echo "missing $f: sdkmanager \"platforms;$PLATFORM\" \"build-tools;$BUILD_TOOLS\"" >&2; exit 1; }
done

W=build/work
rm -rf "$W"
mkdir -p "$W/classes" "$W/rjava" "$W/res"

# Compile resources into flat files, then link (generating R.java so the Java
# sources can reference R.id.*).
"$AAPT2" compile -o "$W/res" res/values/ids.xml
"$AAPT2" link -o "$W/base.apk" --manifest AndroidManifest.xml -I "$ANDROID_JAR" -A assets \
    --min-sdk-version 24 --target-sdk-version "$TARGET_SDK" --java "$W/rjava" "$W"/res/*.flat

javac --release 11 -cp "$ANDROID_JAR:$W/rjava" -d "$W/classes" \
    src/dev/atalanta/testbed/HomeActivity.java \
    src/dev/atalanta/testbed/FormActivity.java \
    src/dev/atalanta/testbed/ListActivity.java \
    src/dev/atalanta/testbed/DetailActivity.java \
    src/dev/atalanta/testbed/DialogActivity.java \
    src/dev/atalanta/testbed/SpinnerActivity.java \
    src/dev/atalanta/testbed/PermissionsActivity.java \
    src/dev/atalanta/testbed/NetworkActivity.java \
    src/dev/atalanta/testbed/CrashActivity.java \
    src/dev/atalanta/testbed/WebViewActivity.java \
    src/dev/atalanta/testbed/LocationActivity.java \
    src/dev/atalanta/testbed/TestbedApp.java

"$D8" --release --min-api 24 --lib "$ANDROID_JAR" --output "$W" "$W"/classes/dev/atalanta/testbed/*.class

( cd "$W" && zip -q -j base.apk classes.dex )

"$ZIPALIGN" -f 4 "$W/base.apk" "$W/aligned.apk"

# One key for every build, so `adb install -r` works over an earlier one.
KEYSTORE="${TESTBED_KEYSTORE:-$HOME/.atalanta/testbed-debug.keystore}"
if [ ! -e "$KEYSTORE" ]; then
    mkdir -p "$(dirname "$KEYSTORE")"
    keytool -genkeypair \
        -alias testbed \
        -storepass android \
        -keypass android \
        -keyalg RSA \
        -keysize 2048 \
        -validity 10000 \
        -dname "CN=Atalanta Testbed" \
        -keystore "$KEYSTORE"
fi

"$APKSIGNER" sign \
    --ks "$KEYSTORE" \
    --ks-pass pass:android \
    --key-pass pass:android \
    --out "build/$APK" \
    "$W/aligned.apk"

echo "built $(wc -c < "build/$APK") bytes -> tests/apps/android-testbed/build/$APK"
