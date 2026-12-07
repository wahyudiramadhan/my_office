#!/usr/bin/env bash
# Downloads PDFium binaries (bblanchon/pdfium-binaries) into vendor/pdfium/<platform>/.
# 7543 = pdfium-render 0.8.x default API level (feature pdfium_latest = pdfium_7543).
set -euo pipefail
PDFIUM_VERSION="7543"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BASE="https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/${PDFIUM_VERSION}"

fetch() { # <platform> <archive-name> <path of library inside archive>
  local dest="$ROOT/vendor/pdfium/$1" lib; lib="$(basename "$3")"
  if [ -f "$dest/$lib" ]; then echo "skip $1 (exists)"; return; fi
  local tmp; tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' RETURN
  curl -fsSL "$BASE/$2.tgz" -o "$tmp/a.tgz"
  tar -xzf "$tmp/a.tgz" -C "$tmp" "$3"
  mkdir -p "$dest"; mv "$tmp/$3" "$dest/$lib"
  echo "ok $1"
}

fetch mac-arm64 pdfium-mac-arm64 lib/libpdfium.dylib
fetch mac-x64   pdfium-mac-x64   lib/libpdfium.dylib
fetch win-x64   pdfium-win-x64   bin/pdfium.dll

# Web build: paulocoutinhox/pdfium-lib (MIT) — bblanchon's wasm heap cannot grow (pdfium-render README).
# 7623 is the closest release at or above API level 7543.
WASM_DEST="$ROOT/vendor/pdfium/wasm"
if [ -f "$WASM_DEST/pdfium.wasm" ]; then echo "skip wasm (exists)"; else
  tmp="$(mktemp -d)"
  curl -fsSL "https://github.com/paulocoutinhox/pdfium-lib/releases/download/7623/wasm.tgz" -o "$tmp/a.tgz"
  tar -xzf "$tmp/a.tgz" -C "$tmp" release/node/pdfium.js release/node/pdfium.wasm
  mkdir -p "$WASM_DEST"; mv "$tmp"/release/node/pdfium.{js,wasm} "$WASM_DEST/"; rm -rf "$tmp"
  echo "ok wasm"
fi
