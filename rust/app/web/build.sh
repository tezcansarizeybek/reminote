#!/usr/bin/env bash
# The app for a browser, all but the models (models.sh): rust/app/web/build.sh <folder>
# Needs wasm-bindgen-cli in the version of Cargo.lock.
set -euo pipefail
to=$(mkdir -p "${1:?build.sh <folder>}" && cd "$1" && pwd)
cd "$(dirname "$0")/../../.."
one() { # package
  cargo build --locked --release -p "$1" --lib --target wasm32-unknown-unknown
  wasm-bindgen --target web --no-typescript --out-dir "$to" "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/${1//-/_}.wasm"
}
RUSTFLAGS="-C target-feature=+simd128" one reminote-worker
one reminote-app
cp rust/app/web/index.html rust/app/web/worker.js web/public/icon.png "$to"
