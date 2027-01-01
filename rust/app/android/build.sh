#!/usr/bin/env bash
# A trial package of the app in Rust, signed with a throwaway key: rust/app/android/build.sh x86_64|arm64-v8a
set -euo pipefail
cd "$(dirname "$0")/../../.."
abi=$1 out=target/android
tools=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
platform=$(ls -d "$ANDROID_HOME"/platforms/android-* | sort -V | tail -1)
rm -rf "$out" && mkdir -p "$out/lib"
# Names stay in it, so that a trace says something.
CARGO_PROFILE_RELEASE_STRIP=false CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 cargo ndk -t "$abi" -P 26 -o "$out/lib" build --release -p reminote-app --lib
"$tools/aapt2" link -o "$out/raw.apk" --manifest rust/app/android/AndroidManifest.xml -I "$platform/android.jar"
(cd "$out" && zip -qr raw.apk lib)
"$tools/zipalign" -f -p 4 "$out/raw.apk" "$out/reminote.apk"
[ -f "$out/../trial.jks" ] || keytool -genkeypair -keystore "$out/../trial.jks" -storepass trial-key -alias trial -keyalg RSA -dname CN=Trial -validity 365
"$tools/apksigner" sign --ks "$out/../trial.jks" --ks-pass pass:trial-key "$out/reminote.apk"
ls -l "$out"/*.apk
