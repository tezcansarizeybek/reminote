#!/usr/bin/env bash
# İki işlemci türünü de içeren AImece.app ve .dmg üretir: packaging/mac.sh 0.1.0
# Apple sertifikası ortamda varsa imzalar ve Apple'a onaylatır, yoksa geçici imza kullanır.
set -euo pipefail
version=${1:?sürüm gerekli}
cd "$(dirname "$0")/.."
work=$(mktemp -d)
keychain="$work/imza.keychain-db"
trap 'security delete-keychain "$keychain" 2>/dev/null || true; rm -rf "$work"' EXIT

app="$work/dmg/AImece.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" dist
lipo -create -output "$app/Contents/MacOS/aimece" \
  target/aarch64-apple-darwin/release/aimece \
  target/x86_64-apple-darwin/release/aimece
sed "s/@SURUM@/$version/g" packaging/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

icons="$work/icon.iconset"
mkdir "$icons"
for size in 16 32 128 256; do
  sips -z $size $size assets/icon.png --out "$icons/icon_${size}x${size}.png" >/dev/null
done
cp "$icons/icon_32x32.png" "$icons/icon_16x16@2x.png"
cp "$icons/icon_256x256.png" "$icons/icon_128x128@2x.png"
iconutil -c icns "$icons" -o "$app/Contents/Resources/icon.icns"

if [ -n "${MACOS_CERT:-}" ]; then
  password=$(uuidgen)
  echo "$MACOS_CERT" | base64 --decode > "$work/cert.p12"
  security create-keychain -p "$password" "$keychain"
  security set-keychain-settings -lut 3600 "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security import "$work/cert.p12" -k "$keychain" -P "${MACOS_CERT_PASSWORD:?}" -T /usr/bin/codesign
  rm "$work/cert.p12"
  security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null
  security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')
  identity=$(security find-identity -v -p codesigning "$keychain" | awk '/Developer ID Application/ {print $2; exit}')
  [ -n "$identity" ] || { echo "Sertifika 'Developer ID Application' türünde değil" >&2; exit 1; }
  sign=(codesign --force --timestamp --options runtime --sign "$identity")
else
  echo "::warning::Apple sertifikası yok, paket geçici imzayla hazırlanıyor"
  sign=(codesign --force --sign -)
fi
"${sign[@]}" "$app"
codesign --verify --strict --verbose=2 "$app"

ln -s /Applications "$work/dmg/Applications"
dmg="dist/aimece-$version-macos.dmg"
hdiutil create -quiet -volname AImece -srcfolder "$work/dmg" -format UDZO -ov "$dmg"

if [ -n "${MACOS_CERT:-}" ]; then
  "${sign[@]}" "$dmg"
  printf '%s' "${APPLE_API_KEY:?}" > "$work/key.p8"
  xcrun notarytool submit "$dmg" --wait --timeout 30m --key "$work/key.p8" \
    --key-id "${APPLE_API_KEY_ID:?}" --issuer "${APPLE_API_ISSUER:?}" | tee "$work/sonuc.txt"
  grep -q "status: Accepted" "$work/sonuc.txt"
  xcrun stapler staple "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
fi
