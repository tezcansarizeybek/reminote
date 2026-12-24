#!/usr/bin/env sh
# Builds the API as one static binary for the server (x86_64 Linux) and prints its path.
# On x86_64 Linux it needs Rust and musl-tools; anywhere else it runs in Docker.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
T=x86_64-unknown-linux-musl
if [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ]; then
  rustup target add $T >&2
  cargo build --release --locked --target $T -p reminote-api >&2
  echo "$ROOT/target/$T/release/reminote-api"
else
  docker run --rm --platform linux/amd64 -v "$ROOT:/src" -v reminote-cargo:/usr/local/cargo/registry \
    -e CARGO_TARGET_DIR=/src/target/linux -w /src rust:1-bookworm sh -c \
    "apt-get update -qq && apt-get install -yqq musl-tools >/dev/null && rustup target add $T && cargo build --release --locked --target $T -p reminote-api" >&2
  echo "$ROOT/target/linux/$T/release/reminote-api"
fi
