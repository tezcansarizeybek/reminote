#!/usr/bin/env bash
# Etiket ile Cargo.toml sürümü aynı olmalı.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ "v$version" != "$1" ]; then
  echo "Etiket $1, Cargo.toml sürümü $version" >&2
  exit 1
fi
