#!/usr/bin/env bash
# Puts the models the worker reads into <folder>/models: a browser may not fetch them from their publishers.
set -euo pipefail
to="${1:?models.sh <folder of the site>}/models"
mkdir -p "$to"
cd "$to"
get() { # address, sha256, file
  [ -f "$3" ] && echo "$2  $3" | sha256sum -c --quiet 2>/dev/null && return
  curl -fsSL -o "$3" "$1"
  echo "$2  $3" | sha256sum -c --quiet
}
ocr=https://github.com/GreatV/oar-ocr/releases/download/v0.3.0
get $ocr/pp-ocrv5_mobile_det.onnx 1eb7b4f7ab657ebd1c66d5f79bca7497f29768a2e3c15e52daecbba1a8e4a039 pp-ocrv5_mobile_det.onnx
get $ocr/latin_pp-ocrv5_mobile_rec.onnx e3a6bfeea1c8a01d6fccfd480a0bd363fd907f8c65931e228bb2736f5c3e142f latin_pp-ocrv5_mobile_rec.onnx
if [ ! -f base-tokens.txt ]; then
  name=sherpa-onnx-whisper-base
  get https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/$name.tar.bz2 911b2083efd7c0dca2ac3b358b75222660dc09fb716d64fbfc417ba6c99ff3de $name.tar.bz2
  tar xjf $name.tar.bz2 --strip-components 1 $name/base-encoder.int8.onnx $name/base-decoder.int8.onnx $name/base-tokens.txt
  rm $name.tar.bz2
fi
