#!/usr/bin/env bash
# A trial package of the app in Rust, signed with a throwaway key: REMINOTE_SITE=https://... rust/app/android/build.sh
set -euo pipefail
cd "$(dirname "$0")/../../.."
site=${REMINOTE_SITE:?the address of the site} out=target/android
tools=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
jar=$(ls -d "$ANDROID_HOME"/platforms/android-* | sort -V | tail -1)/android.jar
rm -rf "$out" && mkdir -p "$out/assets" "$out/classes" "$out/res/mipmap"
rust/app/web/build.sh "$out/assets/site"
echo "$site" > "$out/assets/site.txt"
cp web/public/icon.png "$out/res/mipmap/icon.png"
case $site in https:*) cleartext=false ;; *) cleartext=true ;; esac
sed "s/\"CLEARTEXT\"/\"$cleartext\"/" rust/app/android/AndroidManifest.xml > "$out/AndroidManifest.xml"
"$tools/aapt2" compile --dir "$out/res" -o "$out/res.zip"
"$tools/aapt2" link -o "$out/raw.apk" --manifest "$out/AndroidManifest.xml" -I "$jar" -A "$out/assets" "$out/res.zip"
javac -nowarn --release 11 -cp "$jar" -d "$out/classes" $(find rust/app/android/src -name '*.java')
"$tools/d8" --release --min-api 26 --lib "$jar" --output "$out" $(find "$out/classes" -name '*.class')
(cd "$out" && zip -q raw.apk classes.dex)
"$tools/zipalign" -f -p 4 "$out/raw.apk" "$out/reminote.apk"
[ -f "$out/../trial.jks" ] || keytool -genkeypair -keystore "$out/../trial.jks" -storepass trial-key -alias trial -keyalg RSA -dname CN=Trial -validity 365
"$tools/apksigner" sign --ks "$out/../trial.jks" --ks-pass pass:trial-key "$out/reminote.apk"
ls -l "$out"/*.apk
