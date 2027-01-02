#!/usr/bin/env sh
# Publishes from this computer, the same way the GitHub workflows do:
#   sh deploy/publish.sh web     build the site and install it
#   sh deploy/publish.sh api     test the API and install it
#   sh deploy/publish.sh office  put the full Office editor together and install it (a new office/VERSION only)
#   sh deploy/publish.sh models  fetch what reads photos and speech in a browser and install it (rust/app/web/models.sh)
#   sh deploy/publish.sh apps    upload local release builds for in-app updates (see below)
#   sh deploy/publish.sh files D upload a prepared folder of installers
#
# DEPLOY_HOST is an ssh host (an alias from ~/.ssh/config works); the account there needs
# `sudo /usr/local/sbin/reminote-install` (deploy/setup.sh puts it there).
set -eu
HOST=${DEPLOY_HOST:-reminote}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

upload() { # kind archive
  name="reminote-$1-$(date +%s).tgz"
  scp -q "$2" "$HOST:/tmp/$name"
  ssh "$HOST" "sudo /usr/local/sbin/reminote-install $1 /tmp/$name"
}

case "${1:-}" in
  web)
    cd "$ROOT/web"
    [ -d node_modules ] || npm ci --no-audit --no-fund
    npm run build
    tar -C dist -czf "$TMP/web.tgz" .
    upload web "$TMP/web.tgz"
    ;;
  api)
    cd "$ROOT"
    cargo build --locked -p reminote-api --example contract
    node --test rust/api/http/*.test.mts
    binary=$(sh deploy/build-api.sh)
    tar -C "$(dirname "$binary")" -czf "$TMP/api.tgz" reminote-api
    upload api "$TMP/api.tgz"
    ;;
  office)
    cd "$ROOT"
    version=$(cat office/VERSION)
    [ -f "office/dist/$version/host.html" ] || node office/pack.mjs
    # Most of it is compressed already.
    tar -C office/dist -cf - "$version" | gzip -1 > "$TMP/office.tgz"
    upload office "$TMP/office.tgz"
    ;;
  models)
    bash "$ROOT/rust/app/web/models.sh" "$TMP"
    tar -C "$TMP/models" -czf "$TMP/models.tgz" .
    upload models "$TMP/models.tgz"
    ;;
  apps)
    # Android: web/android/app/build/outputs/apk/release/app-release.apk (npm run android:release)
    # Windows: target/release/bundle/nsis/Reminote_<version>_x64-setup.exe (tauri build)
    version=$(node -p "require('$ROOT/web/package.json').version")
    mkdir "$TMP/files"
    apk="$ROOT/web/android/app/build/outputs/apk/release/app-release.apk"
    exe="$ROOT/target/release/bundle/nsis/Reminote_${version}_x64-setup.exe"
    if [ -f "$apk" ]; then
      cp "$apk" "$TMP/files/reminote-$version.apk"
      printf '{"version":"%s","url":"/downloads/reminote-%s.apk"}\n' "$version" "$version" > "$TMP/files/android.json"
    else
      echo "No Android build of $version; leaving it as it is" >&2
    fi
    if [ -f "$exe" ]; then
      cp "$exe" "$TMP/files/Reminote-Setup-$version.exe"
      printf '{"version":"%s","url":"/downloads/Reminote-Setup-%s.exe"}\n' "$version" "$version" > "$TMP/files/windows.json"
    else
      echo "No Windows build of $version; leaving it as it is" >&2
    fi
    [ -n "$(ls "$TMP/files")" ] || { echo "Nothing built for $version" >&2; exit 1; }
    tar -C "$TMP/files" -czf "$TMP/apps.tgz" .
    upload downloads "$TMP/apps.tgz"
    ;;
  files)
    # A folder of installers and their .json files, as the release workflow prepares it.
    [ -d "${2:-}" ] || { echo "usage: sh deploy/publish.sh files <folder>" >&2; exit 2; }
    tar -C "$2" -czf "$TMP/apps.tgz" .
    upload downloads "$TMP/apps.tgz"
    ;;
  *)
    echo "usage: sh deploy/publish.sh web|api|office|models|apps|files <folder>" >&2
    exit 2
    ;;
esac
echo "done: $1 -> $HOST"
