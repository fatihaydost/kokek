#!/usr/bin/env bash
# Tam-eşlik ve slim WASM ikililerini derler; demo/ (statik vitrin) ve wasm/ (npm paketi) dizinlerini hazırlar.
set -euo pipefail
cd "$(dirname "$0")/.."

HEDEF_DIZIN="${CARGO_TARGET_DIR:-target}"
WASM_DOSYASI="$HEDEF_DIZIN/wasm32-unknown-unknown/wasm-release/kokek_wasm.wasm"
NORM_MODEL_KAYNAK="crates/kokek-norm/data/norm.kkn1"
SLIM_MAX_BAYT=2300000

# wasm-ld'nin özel 'name' bölümünü soy, relocation LEB128 dolgularını sıkıştır ve
# tüm bağımlılık grafiğinde opt-level=z + fat LTO uygulayarak en küçük WASM ikilisini üret.
STRIP_FLAGS="${RUSTFLAGS:+${RUSTFLAGS} }-C link-arg=--strip-all -C link-arg=--compress-relocations -C panic=abort -C opt-level=z -C codegen-units=1 -C lto=fat"

# 1. Tam-eşlik WASM (6 sözlük + tam secim.kkm1 + tembel yüklü norm-engine, 0 B gömülü ağırlık)
RUSTFLAGS="$STRIP_FLAGS" cargo build -p kokek-wasm --features norm-engine --profile wasm-release --target wasm32-unknown-unknown
cp "$WASM_DOSYASI" demo/kokek_wasm.wasm
cp "$WASM_DOSYASI" wasm/kokek_wasm.wasm

# 2. Slim WASM (5 doğrulanmış sözlük + |w| >= 1.45 budamalı secim_slim.kkm1; norm-engine hariç)
RUSTFLAGS="$STRIP_FLAGS" cargo build -p kokek-wasm --features slim --profile wasm-release --target wasm32-unknown-unknown
cp "$WASM_DOSYASI" wasm/kokek_wasm_slim.wasm

# 3. Tembel yüklü KKN1 normalleştirme modeli (wasm/ npm paketi + demo/ canlı vitrin)
if [ ! -s "$NORM_MODEL_KAYNAK" ]; then
  echo "HATA: $NORM_MODEL_KAYNAK bulunamadı veya boş!" >&2
  exit 1
fi
cp "$NORM_MODEL_KAYNAK" wasm/norm.kkn1
cp "$NORM_MODEL_KAYNAK" demo/norm.kkn1

cp wasm/kokek.js demo/kokek.js
cp LICENSE-MIT LICENSE-APACHE NOTICE wasm/

FULL_BAYT=$(stat -c %s wasm/kokek_wasm.wasm)
FULL_GZ=$(gzip -9c wasm/kokek_wasm.wasm | wc -c)
SLIM_BAYT=$(stat -c %s wasm/kokek_wasm_slim.wasm)
SLIM_GZ=$(gzip -9c wasm/kokek_wasm_slim.wasm | wc -c)
NORM_BAYT=$(stat -c %s wasm/norm.kkn1)
NORM_GZ=$(gzip -9c wasm/norm.kkn1 | wc -c)

printf 'kokek_wasm.wasm      (demo/ ve wasm/): %s bayt (gzip -9: %s bayt)\n' "$FULL_BAYT" "$FULL_GZ"
printf 'kokek_wasm_slim.wasm (wasm/)         : %s bayt (gzip -9: %s bayt)\n' "$SLIM_BAYT" "$SLIM_GZ"
printf 'norm.kkn1            (demo/ ve wasm/): %s bayt (gzip -9: %s bayt)\n' "$NORM_BAYT" "$NORM_GZ"

if [ "$SLIM_BAYT" -ge "$SLIM_MAX_BAYT" ]; then
  echo "HATA: kokek_wasm_slim.wasm ($SLIM_BAYT B) >= $SLIM_MAX_BAYT B limitini aştı!" >&2
  exit 1
fi
