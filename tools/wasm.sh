#!/usr/bin/env bash
# WASM'ı derler ve demo/ altına koyar: tools/wasm.sh, ardından demo/ dizinini statik sun.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -p kokek-wasm --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/kokek_wasm.wasm demo/
printf 'demo/kokek_wasm.wasm: %s bayt (gzip %s)\n' "$(stat -c %s demo/kokek_wasm.wasm)" "$(gzip -9c demo/kokek_wasm.wasm | wc -c)"
