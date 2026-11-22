#!/usr/bin/env bash
# WASM ikilisini derler; demo/ (statik vitrin) ve wasm/ (npm paketi) dizinlerini hazırlar.
set -euo pipefail
cd "$(dirname "$0")/.."

HEDEF_DIZIN="${CARGO_TARGET_DIR:-target}"
WASM_DOSYASI="$HEDEF_DIZIN/wasm32-unknown-unknown/wasm-release/kokek_wasm.wasm"

cargo build -p kokek-wasm --profile wasm-release --target wasm32-unknown-unknown
cp "$WASM_DOSYASI" demo/kokek_wasm.wasm
cp "$WASM_DOSYASI" wasm/kokek_wasm.wasm
cp wasm/kokek.js demo/kokek.js
cp LICENSE-MIT LICENSE-APACHE NOTICE wasm/

printf 'kokek_wasm.wasm (demo/ ve wasm/): %s bayt (gzip %s)\n' \
  "$(stat -c %s demo/kokek_wasm.wasm)" \
  "$(gzip -9c demo/kokek_wasm.wasm | wc -c)"
