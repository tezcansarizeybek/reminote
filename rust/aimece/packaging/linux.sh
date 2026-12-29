#!/usr/bin/env bash
# Derlenmiş uygulamadan .deb ve .tar.gz üretir: packaging/linux.sh 0.1.0
set -euo pipefail
version=${1:?sürüm gerekli}
cd "$(dirname "$0")/.."
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT

install -Dm755 target/release/aimece "$root/usr/bin/aimece"
install -Dm644 packaging/aimece.desktop "$root/usr/share/applications/aimece.desktop"
install -Dm644 assets/icon.png "$root/usr/share/icons/hicolor/256x256/apps/aimece.png"

mkdir -p dist
tar -C "$root" -czf "dist/aimece-$version-linux-x64.tar.gz" usr

mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<EOF
Package: aimece
Version: $version
Architecture: amd64
Maintainer: tezcansarizeybek <tezcansarizeybek@users.noreply.github.com>
Depends: libc6, libssl3 | libssl3t64, libgl1, libx11-6, libxcursor1, libxi6, libxkbcommon-x11-0
Conflicts: dusunme-ofisi
Replaces: dusunme-ofisi
Section: devel
Priority: optional
Description: AImece
 Birden fazla kodlama aracını tek pencerede kullanan masaüstü uygulaması.
EOF
dpkg-deb --root-owner-group --build "$root" "dist/aimece-$version-linux-x64.deb"
