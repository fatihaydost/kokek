#!/usr/bin/env bash
# Phase 2 (kokek-norm) çevrimdışı eğitim, deterministik KKN1 derleme ve bütünlük doğrulama betiği.
#
# Sabit tarifle FineWeb-2 Türkçe derleminden (`~/.cache/kokek-deney/fineweb2-tr/train.txt`)
# ve temiz TrMor2018 eğitim diliminden (`b % 10 < 8`; kilitli `b % 10 == 9` ASLA okunmaz)
# S0..S7 bölümlerini eğitir, nicemlenmemiş ara dosyayı depo dışında
# (`~/.cache/kokek-deney/norm-train/norm_model.raw`) saklar, `crates/kokek-norm/data/norm.kkn1`
# ikilisini deterministik olarak derler, boyut bütçesini (≤ 11.500.000 B ham, ≤ 7.500.000 B gzip -9)
# ve SHA-256 bütünlüğünü doğrular.
#
# Kullanım (depo kökünden):
#   ./tools/norm-egit.sh                           # Tam eğitim + derleme + 2-koşum bit-özdeşlik + doğrulama
#   ./tools/norm-egit.sh --compile-only            # Mevcut norm_model.raw üzerinden yalnız derleme + doğrulama
#   ./tools/norm-egit.sh --verify-only             # Hiçbir dosya yazmadan NORM.sha256, boyut ve verify-norm
#   ./tools/norm-egit.sh --check-train-determinism # Sıfırdan 2 bağımsız eğitim koşumunun bit-özdeşliğini doğrula
#   ./tools/norm-egit.sh --check-path <p>          # Anti-sızıntı kalkanını tek bir yol/dosyada sına
#
# Ortam değişkenleri:
#   FINEWEB_DIR  (varsayılan: ~/.cache/kokek-deney/fineweb2-tr)
#   WORK_DIR     (varsayılan: ~/.cache/kokek-deney/norm-train)
#   TRMOR_PATH   (varsayılan: veri/trmor/trmor2018.train)
#   NORM_SHA_YAZ (varsayılan: 0; 1 verilirse crates/kokek-norm/data/NORM.sha256 güncellenir)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT"

FINEWEB_DIR="${FINEWEB_DIR:-$HOME/.cache/kokek-deney/fineweb2-tr}"
WORK_DIR="${WORK_DIR:-$HOME/.cache/kokek-deney/norm-train}"
TRMOR_PATH="${TRMOR_PATH:-veri/trmor/trmor2018.train}"
NORM_OUT="crates/kokek-norm/data/norm.kkn1"
NORM_MANIFEST="crates/kokek-norm/data/NORM.sha256"

readonly MAX_RAW_BYTES=11500000
readonly MAX_GZIP_BYTES=7500000
readonly FORBIDDEN_TWEETS_SHA256="0219f29df6606b3069a85a67866dd7c786b03ab995dfa826dcaa38949ecda515"

MODE="full"
CHECK_PATH=""

usage() {
  cat >&2 <<'EOF'
Kullanım: ./tools/norm-egit.sh [--compile-only | --verify-only | --check-train-determinism | --check-path <yol> | -h | --help]
  (bayraksız)               : Sabit tarifle FineWeb-2 eğitimi + KKN1 derleme + determinizm + doğrulama
  --compile-only            : $WORK_DIR/norm_model.raw üzerinden deterministik KKN1 derleme + doğrulama
  --verify-only             : Salt-okuma doğrulama (NORM.sha256, ham/gzip boyut bütçesi, verify-norm)
  --check-train-determinism : Sıfırdan 20.000 satır üzerinde 2 taze uçtan uca eğitim koşup bit-özdeşlik doğrular
  --check-path <yol>        : Anti-sızıntı kalkanını tek bir yol/dosya üzerinde sınar
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --compile-only)
      if [ "$MODE" != "full" ]; then
        echo "HATA: --compile-only, --verify-only ve --check-train-determinism birlikte kullanılamaz." >&2
        exit 2
      fi
      MODE="compile"
      ;;
    --verify-only)
      if [ "$MODE" != "full" ]; then
        echo "HATA: --compile-only, --verify-only ve --check-train-determinism birlikte kullanılamaz." >&2
        exit 2
      fi
      MODE="verify"
      ;;
    --check-train-determinism)
      if [ "$MODE" != "full" ]; then
        echo "HATA: --compile-only, --verify-only ve --check-train-determinism birlikte kullanılamaz." >&2
        exit 2
      fi
      MODE="determinism"
      ;;
    --check-path)
      shift
      if [ "$#" -eq 0 ]; then
        echo "HATA: --check-path bir yol argümanı gerektirir." >&2
        exit 2
      fi
      CHECK_PATH="$1"
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "HATA: bilinmeyen seçenek: $1" >&2
      usage
      exit 2
      ;;
  esac
  shift
done

resolve_path() {
  local raw="$1"
  if command -v realpath >/dev/null 2>&1; then
    realpath -m "$raw"
  else
    python3 -c 'import os, sys; print(os.path.realpath(sys.argv[1]))' "$raw"
  fi
}

guard_no_leakage_path() {
  local candidate="$1"
  local resolved
  resolved="$(resolve_path "$candidate")"
  local lower_raw lower_res
  lower_raw="$(printf '%s' "$candidate" | LC_ALL=C tr '[:upper:]' '[:lower:]' | sed 's/İ/i/g; s/ı/i/g')"
  lower_res="$(printf '%s' "$resolved" | LC_ALL=C tr '[:upper:]' '[:lower:]' | sed 's/İ/i/g; s/ı/i/g')"

  local pat
  for pat in turkishtweets imst handtagged; do
    if [[ "$lower_raw" == *"$pat"* || "$lower_res" == *"$pat"* ]]; then
      echo "SIZINTI KALKANI: yasaklı değerlendirme yolu tespit edildi ('$pat'): $candidate" >&2
      exit 3
    fi
  done

  if [ -f "$resolved" ]; then
    local actual_sha
    actual_sha="$(sha256sum "$resolved" | awk '{print $1}')"
    if [ "$actual_sha" = "$FORBIDDEN_TWEETS_SHA256" ]; then
      echo "SIZINTI KALKANI: dosya #Turki\$hTweets data.txt SHA-256 özetiyle eşleşiyor: $resolved" >&2
      exit 3
    fi
  fi
}

guard_outside_repo() {
  local dir_path="$1"
  local resolved_dir resolved_repo
  resolved_dir="$(resolve_path "$dir_path")"
  resolved_repo="$(resolve_path "$REPO_ROOT")"
  if [ "$resolved_dir" = "$resolved_repo" ] || [[ "$resolved_dir" == "$resolved_repo/"* ]]; then
    echo "DEPO KALKANI: derlem/ara çıktılar depo içine yazılamaz: $resolved_dir (repo: $resolved_repo)" >&2
    exit 3
  fi
}

if [ -n "$CHECK_PATH" ]; then
  guard_no_leakage_path "$CHECK_PATH"
  echo "SIZINTI KALKANI TAMAM: $CHECK_PATH"
  exit 0
fi

verify_size_and_kkn1() {
  local bin_path="$1"
  [ -f "$bin_path" ] || { echo "HATA: eksik norm.kkn1 ikilisi: $bin_path" >&2; exit 1; }

  local raw_bytes gz_bytes
  raw_bytes="$(stat -c '%s' "$bin_path")"
  gz_bytes="$(gzip -9c "$bin_path" | wc -c)"
  echo "== Boyut bütçesi: raw=${raw_bytes} B (<= ${MAX_RAW_BYTES}), gzip-9=${gz_bytes} B (<= ${MAX_GZIP_BYTES})" >&2
  if [ "$raw_bytes" -gt "$MAX_RAW_BYTES" ]; then
    echo "HATA: $bin_path ham boyutu ($raw_bytes B) sınırı aşıyor ($MAX_RAW_BYTES B)!" >&2
    exit 1
  fi
  if [ "$gz_bytes" -gt "$MAX_GZIP_BYTES" ]; then
    echo "HATA: $bin_path gzip -9 boyutu ($gz_bytes B) sınırı aşıyor ($MAX_GZIP_BYTES B)!" >&2
    exit 1
  fi

  echo "== KKN1 ikili doğrulama (kokek-compiler verify-norm)" >&2
  cargo run --release -p kokek-compiler -- verify-norm --input "$bin_path"
}

if [ "$MODE" = "verify" ]; then
  echo "== Salt-okuma doğrulama (--verify-only; hiçbir dosya yazılmaz)" >&2
  [ -f "$NORM_MANIFEST" ] || { echo "HATA: eksik sağlama dosyası: $NORM_MANIFEST" >&2; exit 1; }
  sha256sum -c "$NORM_MANIFEST"
  verify_size_and_kkn1 "$NORM_OUT"
  echo "DOĞRULAMA TAMAM: $NORM_OUT + $NORM_MANIFEST geçti."
  exit 0
fi

guard_no_leakage_path "$FINEWEB_DIR"
guard_no_leakage_path "$WORK_DIR"
guard_outside_repo "$FINEWEB_DIR"
guard_outside_repo "$WORK_DIR"
if [ -n "$TRMOR_PATH" ]; then
  guard_no_leakage_path "$TRMOR_PATH"
fi

cargo build --release -p kokek-train --features train-offline --bin egit_norm
cargo build --release -p kokek-compiler

if [ "$MODE" = "determinism" ]; then
  TRAIN_FILE="$FINEWEB_DIR/train.txt"
  [ -f "$TRAIN_FILE" ] || {
    echo "HATA: eksik FineWeb-2 eğitim derlemi: $TRAIN_FILE (önce ./tools/norm-veri-indir.sh)" >&2
    exit 1
  }
  guard_no_leakage_path "$TRAIN_FILE"

  DET_BASE="$(mktemp -d "${TMPDIR:-/tmp}/kokek-norm-det.XXXXXX")"
  trap 'rm -rf "$DET_BASE"' EXIT
  guard_outside_repo "$DET_BASE"

  DET_RUN1="$DET_BASE/run1"
  DET_RUN2="$DET_BASE/run2"
  mkdir -p "$DET_RUN1" "$DET_RUN2"

  echo "== Uçtan uca 2-koşum eğitim determinizmi (--max-train-lines 20000, iki taze work-dir)" >&2
  DET_COMMON=(
    --train "$TRAIN_FILE"
    --max-train-lines 20000
    --s2-words 20000
    --s2-epochs 3
    --s4-sents 5000
    --s4-epochs 2
    --s7-sents 3000
    --s7-epochs 2
  )
  target/release/egit_norm "${DET_COMMON[@]}" \
    --work-dir "$DET_RUN1/work" \
    --output "$DET_RUN1/norm.kkn1"
  target/release/egit_norm "${DET_COMMON[@]}" \
    --work-dir "$DET_RUN2/work" \
    --output "$DET_RUN2/norm.kkn1"

  sha1="$(sha256sum "$DET_RUN1/norm.kkn1" | awk '{print $1}')"
  sha2="$(sha256sum "$DET_RUN2/norm.kkn1" | awk '{print $1}')"
  if [ "$sha1" != "$sha2" ]; then
    echo "HATA: uçtan uca eğitim determinizmi bozuldu! run1=$sha1 run2=$sha2" >&2
    exit 1
  fi
  target/release/kokek-compiler verify-norm --input "$DET_RUN1/norm.kkn1"
  echo "END-TO-END TRAIN DETERMINISM OK: $sha1" >&2
  exit 0
fi

TMP_CHECK="$(mktemp)"
trap 'rm -f "$TMP_CHECK"' EXIT

EXTRA_ARGS=()
if [ -f "$FINEWEB_DIR/dev_fw2.txt" ]; then
  guard_no_leakage_path "$FINEWEB_DIR/dev_fw2.txt"
  EXTRA_ARGS+=(--dev "$FINEWEB_DIR/dev_fw2.txt")
fi
if [ -f "$TRMOR_PATH" ]; then
  EXTRA_ARGS+=(--trmor "$TRMOR_PATH")
fi
if [ "${NORM_SHA_YAZ:-0}" = "1" ]; then
  EXTRA_ARGS+=(--write-manifest --manifest "$NORM_MANIFEST")
fi

if [ "$MODE" = "compile" ]; then
  [ -f "$WORK_DIR/norm_model.raw" ] || {
    echo "HATA: ara model dosyası bulunamadı: $WORK_DIR/norm_model.raw (önce tam eğitim çalıştırın)" >&2
    exit 1
  }
  echo "== Deterministik derleme (--compile-only): $WORK_DIR/norm_model.raw -> $NORM_OUT" >&2
  target/release/egit_norm --compile-only \
    --work-dir "$WORK_DIR" \
    --output "$NORM_OUT" \
    "${EXTRA_ARGS[@]}"

  echo "== 2-koşum bit-özdeşlik doğrulaması" >&2
  target/release/egit_norm --compile-only \
    --work-dir "$WORK_DIR" \
    --output "$TMP_CHECK"
  sha1="$(sha256sum "$NORM_OUT" | awk '{print $1}')"
  sha2="$(sha256sum "$TMP_CHECK" | awk '{print $1}')"
  if [ "$sha1" != "$sha2" ]; then
    echo "HATA: determinizm bozuldu! run1=$sha1 run2=$sha2" >&2
    exit 1
  fi
  echo "BIT-IDENTICAL OK: $sha1" >&2
else
  TRAIN_FILE="$FINEWEB_DIR/train.txt"
  [ -f "$TRAIN_FILE" ] || {
    echo "HATA: eksik FineWeb-2 eğitim derlemi: $TRAIN_FILE (önce ./tools/norm-veri-indir.sh)" >&2
    exit 1
  }
  guard_no_leakage_path "$TRAIN_FILE"

  echo "== Tam FineWeb-2 eğitimi (S0..S7 -> $WORK_DIR/norm_model.raw -> $NORM_OUT)" >&2
  target/release/egit_norm \
    --train "$TRAIN_FILE" \
    --work-dir "$WORK_DIR" \
    --output "$NORM_OUT" \
    "${EXTRA_ARGS[@]}"

  echo "== 2-koşum bit-özdeşlik doğrulaması (--compile-only)" >&2
  target/release/egit_norm --compile-only \
    --work-dir "$WORK_DIR" \
    --output "$TMP_CHECK"
  sha1="$(sha256sum "$NORM_OUT" | awk '{print $1}')"
  sha2="$(sha256sum "$TMP_CHECK" | awk '{print $1}')"
  if [ "$sha1" != "$sha2" ]; then
    echo "HATA: determinizm bozuldu! run1=$sha1 run2=$sha2" >&2
    exit 1
  fi
  echo "BIT-IDENTICAL OK: $sha1" >&2
fi

if [ -f "$NORM_MANIFEST" ]; then
  echo "== SHA-256 bütünlük denetimi ($NORM_MANIFEST)" >&2
  sha256sum -c "$NORM_MANIFEST"
fi
verify_size_and_kkn1 "$NORM_OUT"
echo "TAMAM: $NORM_OUT derlendi ve doğrulandı."
