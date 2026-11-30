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
ANDROID_JAR="$SDK/platforms/$PLATFORM/android.jar"
AAPT2="$SDK/build-tools/$BUILD_TOOLS/aapt2"
D8="$SDK/build-tools/$BUILD_TOOLS/d8"
ZIPALIGN="$SDK/build-tools/$BUILD_TOOLS/zipalign"
APKSIGNER="$SDK/build-tools/$BUILD_TOOLS/apksigner"
for f in "$AAPT2" "$D8" "$ZIPALIGN" "$APKSIGNER" "$ANDROID_JAR"; do
    [ -e "$f" ] || { echo "missing $f: sdkmanager \"platforms;$PLATFORM\" \"build-tools;$BUILD_TOOLS\"" >&2; exit 1; }
done

rm -rf build
mkdir -p build/classes build/rjava build/res

# Compile resources into flat files, then link (generating R.java so the Java
# sources can reference R.id.*).
"$AAPT2" compile -o build/res res/values/ids.xml
"$AAPT2" link -o build/base.apk --manifest AndroidManifest.xml -I "$ANDROID_JAR" \
    --min-sdk-version 24 --target-sdk-version 34 --java build/rjava build/res/*.flat

javac --release 11 -cp "$ANDROID_JAR:build/rjava" -d build/classes \
    src/dev/atalanta/testbed/HomeActivity.java \
    src/dev/atalanta/testbed/FormActivity.java \
    src/dev/atalanta/testbed/ListActivity.java \
    src/dev/atalanta/testbed/DetailActivity.java \
    src/dev/atalanta/testbed/DialogActivity.java \
    src/dev/atalanta/testbed/SpinnerActivity.java \
    src/dev/atalanta/testbed/PermissionsActivity.java \
    src/dev/atalanta/testbed/NetworkActivity.java \
    src/dev/atalanta/testbed/CrashActivity.java

"$D8" --release --min-api 24 --lib "$ANDROID_JAR" --output build/ build/classes/dev/atalanta/testbed/*.class

( cd build && zip -q -j base.apk classes.dex )

"$ZIPALIGN" -f 4 build/base.apk build/aligned.apk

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
    --out build/atalanta-testbed.apk \
    build/aligned.apk

echo "built $(wc -c < build/atalanta-testbed.apk) bytes -> tests/apps/android-testbed/build/atalanta-testbed.apk"
