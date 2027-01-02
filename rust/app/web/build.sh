#!/usr/bin/env bash
# The app for a browser, all but the models (models.sh): rust/app/web/build.sh <folder>
# Needs Node, and wasm-bindgen-cli in the version of Cargo.lock.
set -euo pipefail
to=$(mkdir -p "${1:?build.sh <folder>}" && cd "$1" && pwd)
cd "$(dirname "$0")/../../.."
one() { # package
  cargo build --locked --release -p "$1" --lib --target wasm32-unknown-unknown
  wasm-bindgen --target web --no-typescript --out-dir "$to" "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/${1//-/_}.wasm"
}
RUSTFLAGS="-C target-feature=+simd128" one reminote-worker
one reminote-app
# The editors of notes and files are the web client's own.
[ -d web/node_modules ] || npm --prefix web ci --no-audit --no-fund
(cd web && npx vite build --config ../rust/app/web/rich.config.mjs --outDir "$to")
(cd web && npx vite build --config ../rust/app/web/code.config.mjs --outDir "$to")
# What finds the products in a photo of the fridge; its model comes from who publishes it.
(cd web && npx vite build --config ../rust/app/web/fridge.config.mjs --outDir "$to")
cp rust/app/web/index.html rust/app/web/worker.js web/public/icon.png "$to"
