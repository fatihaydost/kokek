#!/usr/bin/env bash
# Phase 2 (kokek-norm) FineWeb-2 Türkçe eğitim/geliştirme/test derlemi indiricisi.
#
# Kaynak: moganai/turkishfineweb2-cleaned (ODC-By 1.0, HuggingFace Parquet parçaları)
# Hedef:  yalnızca $OUT_DIR (varsayılan: ~/.cache/kokek-deney/fineweb2-tr) — repo içine ASLA yazmaz.
#
# Bölme kuralı (belge düzeyinde deterministik SHA-256 hash % 100):
#   - bucket 0..97 (%98) -> train.txt
#   - bucket 98    (%1)  -> dev_fw2.txt  (en çok 50.000 cümle)
#   - bucket 99    (%1)  -> test_fw2.txt (en çok 50.000 cümle)
# Aynı belgeden çıkan cümleler train/dev/test arasında asla bölünmez.
#
# Seçenekler:
#   SHARDS=2 ./tools/norm-veri-indir.sh              # 1..=3 parça (varsayılan: 2, ~750 MB)
#   ./tools/norm-veri-indir.sh --dry-run             # sızıntı kalkanı, Python/pyarrow ve URL erişim denetimi
#   ./tools/norm-veri-indir.sh --verify-only         # mevcut çıktıların SHA256SUMS ve sızıntı doğrulaması
#   ./tools/norm-veri-indir.sh --check-path <yol>    # tek bir yol/dosya üzerinde sızıntı kalkanını sınar
#   OUT_DIR=/tmp/fw2-test SHARDS=1 ./tools/norm-veri-indir.sh
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
OUT_DIR="${OUT_DIR:-$HOME/.cache/kokek-deney/fineweb2-tr}"
SHARDS="${SHARDS:-2}"
DEV_CAP="${DEV_CAP:-50000}"
TEST_CAP="${TEST_CAP:-50000}"

# Kilitli değerlendirme kümeleri için sert anti-sızıntı sabitleri
readonly FORBIDDEN_TWEETS_SHA256="0219f29df6606b3069a85a67866dd7c786b03ab995dfa826dcaa38949ecda515"
readonly HF_BASE_URL="https://huggingface.co/datasets/moganai/turkishfineweb2-cleaned/resolve/main/data"

# HuggingFace API'den doğrulanan LFS SHA-256 özetleri (train-0000{0,1,2}-of-00203.parquet)
readonly SHARD_FILES=(
  "train-00000-of-00203.parquet"
  "train-00001-of-00203.parquet"
  "train-00002-of-00203.parquet"
)
readonly SHARD_SHA256S=(
  "da6cb55d6fea69dcde4eebde8bc36725da3c08bc1395b193fa8004d1603805c1"
  "8270cc6f56219908b28f6ac432646b6e4c75ebf9987af3fd9a2c534b3c455ffe"
  "c798f35cc5bf8b9bc814f98746b6af9dcf4acf2633b7ea9f75d8fdae4a22f6d2"
)

DRY_RUN=0
VERIFY_ONLY=0
CHECK_PATH=""

usage() {
  cat <<'EOF'
Kullanım: [SHARDS=1..3] [OUT_DIR=~/.cache/kokek-deney/fineweb2-tr] ./tools/norm-veri-indir.sh [seçenek]

Seçenekler:
  --dry-run           İndirme yapmadan sızıntı kalkanını, pyarrow ortamını ve HF URL erişimini doğrular
  --verify-only       Mevcut $OUT_DIR içindeki SHA256SUMS ve sızıntı kalkanını doğrular
  --check-path <yol>  Belirtilen yol/dosya üzerinde sızıntı kalkanını çalıştırıp çıkar
  -h, --help          Bu yardımı gösterir
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --dry-run)
      DRY_RUN=1
      ;;
    --verify-only)
      VERIFY_ONLY=1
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
      usage >&2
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
    echo "SIZINTI/DEPO KALKANI: FineWeb-2 çıktıları depo içine yazılamaz: $resolved_dir (repo: $resolved_repo)" >&2
    exit 3
  fi
}

if [ -n "$CHECK_PATH" ]; then
  guard_no_leakage_path "$CHECK_PATH"
  guard_outside_repo "$CHECK_PATH"
  echo "SIZINTI KALKANI TAMAM: $CHECK_PATH"
  exit 0
fi

# SHARDS doğrulaması
if ! [[ "$SHARDS" =~ ^[1-3]$ ]]; then
  echo "HATA: SHARDS 1 ile 3 arasında bir tam sayı olmalıdır (verilen: '$SHARDS')." >&2
  exit 2
fi

guard_no_leakage_path "$OUT_DIR"
guard_outside_repo "$OUT_DIR"

find_pyarrow_python() {
  local allow_create="$1"
  local candidates=()
  if [ -n "${KOKEK_PYTHON:-}" ]; then
    candidates+=("$KOKEK_PYTHON")
  fi
  candidates+=(
    "$HOME/.cache/kokek-deney/venv/bin/python"
    "$(command -v python3 || true)"
    "/tmp/kokek-py-venv/bin/python"
  )

  local py
  for py in "${candidates[@]}"; do
    if [ -n "$py" ] && [ -x "$py" ]; then
      if "$py" -c "import pyarrow, pyarrow.parquet" >/dev/null 2>&1; then
        printf '%s\n' "$py"
        return 0
      fi
    fi
  done

  if [ "$allow_create" != "1" ]; then
    return 1
  fi

  echo "Bilgi: pyarrow yüklü Python bulunamadı; /tmp/kokek-py-venv oluşturuluyor..." >&2
  if command -v uv >/dev/null 2>&1; then
    uv venv /tmp/kokek-py-venv >/dev/null
    uv pip install --python /tmp/kokek-py-venv/bin/python pyarrow >/dev/null
  else
    python3 -m venv /tmp/kokek-py-venv >/dev/null
    /tmp/kokek-py-venv/bin/python -m pip install --quiet pyarrow >/dev/null
  fi
  printf '%s\n' "/tmp/kokek-py-venv/bin/python"
}

verify_existing_dir() {
  local dir="$1"
  guard_no_leakage_path "$dir"
  guard_outside_repo "$dir"

  if [ ! -f "$dir/SHA256SUMS" ]; then
    echo "HATA: $dir/SHA256SUMS bulunamadı." >&2
    return 1
  fi

  local f
  for f in "$dir"/*; do
    [ -e "$f" ] || continue
    guard_no_leakage_path "$f"
  done

  if grep -qi "$FORBIDDEN_TWEETS_SHA256" "$dir/SHA256SUMS"; then
    echo "SIZINTI KALKANI: SHA256SUMS içinde yasaklı #Turki\$hTweets özeti bulundu!" >&2
    exit 3
  fi

  (cd "$dir" && sha256sum -c SHA256SUMS)
}

if [ "$VERIFY_ONLY" = "1" ]; then
  verify_existing_dir "$OUT_DIR"
  echo "DOĞRULAMA TAMAM: $OUT_DIR (SHA256SUMS + sızıntı kalkanı geçti)"
  exit 0
fi

if [ "$DRY_RUN" = "1" ]; then
  echo "=== FineWeb-2 İndirici DRY-RUN ==="
  echo "  OUT_DIR : $OUT_DIR"
  echo "  SHARDS  : $SHARDS (1..=3)"
  echo "  KALKAN  : anti-sızıntı ve depo-dışı yol doğrulaması GEÇTİ"

  if PY_BIN="$(find_pyarrow_python 0)"; then
    PYARROW_VER="$("$PY_BIN" -c "import pyarrow; print(pyarrow.__version__)")"
    echo "  PYTHON  : $PY_BIN (pyarrow $PYARROW_VER)"
  else
    echo "  PYTHON  : pyarrow henüz yüklü değil (gerçek çalıştırmada /tmp/kokek-py-venv oluşturulacak)"
  fi

  for ((i = 0; i < SHARDS; i++)); do
    fname="${SHARD_FILES[$i]}"
    expected_sha="${SHARD_SHA256S[$i]}"
    url="${HF_BASE_URL}/${fname}"
    http_code="$(curl -sL -o /dev/null -I -w '%{http_code}' --max-time 20 "$url" || echo "000")"
    if [ "$http_code" != "200" ]; then
      echo "HATA: URL erişilemedi (HTTP $http_code): $url" >&2
      exit 1
    fi
    echo "  URL[$i]  : HTTP $http_code OK -> $fname (sha256=${expected_sha:0:12}...)"
  done

  echo "DRY-RUN TAMAM: tüm kalkanlar ve HuggingFace parça bağlantıları doğrulandı."
  exit 0
fi

mkdir -p "$OUT_DIR"

# İdempotentlik: aynı SHARDS için tüm çıktılar mevcut ve SHA256SUMS temizse atla
META_FILE="$OUT_DIR/shards.meta"
if [ -f "$META_FILE" ] && [ -f "$OUT_DIR/SHA256SUMS" ] \
   && [ -f "$OUT_DIR/train.txt" ] && [ -f "$OUT_DIR/dev_fw2.txt" ] && [ -f "$OUT_DIR/test_fw2.txt" ]; then
  EXPECTED_META="shards=${SHARDS} dev_cap=${DEV_CAP} test_cap=${TEST_CAP}"
  if [ "$(cat "$META_FILE")" = "$EXPECTED_META" ] && verify_existing_dir "$OUT_DIR" >/dev/null 2>&1; then
    echo "Mevcut FineWeb-2 çıktıları güncel ve SHA-256 doğrulandı ($OUT_DIR); işlem atlandı."
    exit 0
  fi
fi

PY_BIN="$(find_pyarrow_python 1)"
echo "Python ortamı: $PY_BIN"

PARQUET_PATHS=()
for ((i = 0; i < SHARDS; i++)); do
  fname="${SHARD_FILES[$i]}"
  expected_sha="${SHARD_SHA256S[$i]}"
  target="${OUT_DIR}/${fname}"
  url="${HF_BASE_URL}/${fname}"

  guard_no_leakage_path "$target"

  if [ -f "$target" ]; then
    actual_sha="$(sha256sum "$target" | awk '{print $1}')"
    if [ "$actual_sha" != "$expected_sha" ]; then
      echo "Uyarı: bozuk/eksik parça yeniden indiriliyor: $fname" >&2
      rm -f "$target"
    fi
  fi

  if [ ! -f "$target" ]; then
    echo "İndiriliyor [$((i + 1))/${SHARDS}]: $fname ..."
    tmp_file="${target}.indir.$$"
    curl -fL --retry 3 --retry-delay 2 --progress-bar -o "$tmp_file" "$url"
    actual_sha="$(sha256sum "$tmp_file" | awk '{print $1}')"
    if [ "$actual_sha" != "$expected_sha" ]; then
      rm -f "$tmp_file"
      echo "HATA: $fname SHA-256 uyuşmuyor! beklenen=$expected_sha gerçek=$actual_sha" >&2
      exit 1
    fi
    mv "$tmp_file" "$target"
  else
    echo "Önbellekte doğrulandı [$((i + 1))/${SHARDS}]: $fname"
  fi
  PARQUET_PATHS+=("$target")
done

TMP_TRAIN="${OUT_DIR}/train.txt.tmp.$$"
TMP_DEV="${OUT_DIR}/dev_fw2.txt.tmp.$$"
TMP_TEST="${OUT_DIR}/test_fw2.txt.tmp.$$"
trap 'rm -f "$TMP_TRAIN" "$TMP_DEV" "$TMP_TEST"' EXIT

"$PY_BIN" - "$TMP_TRAIN" "$TMP_DEV" "$TMP_TEST" "$DEV_CAP" "$TEST_CAP" "${PARQUET_PATHS[@]}" <<'PYEOF'
import hashlib
import re
import sys
import pyarrow.parquet as pq

train_path, dev_path, test_path = sys.argv[1], sys.argv[2], sys.argv[3]
dev_cap = int(sys.argv[4])
test_cap = int(sys.argv[5])
parquet_files = sys.argv[6:]

ABBR_RE = re.compile(
    r"(?:^|\s)(?:Dr|Prof|Doç|Yrd|Av|St|No|Tel|Fax|vb|vs|bkz|yy|Mah|Cad|Sok|Apt|Ltd|Şti|Inc|Mr|Mrs|Ms|km|cm|mm|kg|dk|sn|gr|tl|[A-ZÇĞİÖŞÜ])\.$"
)
SENT_SPLIT_RE = re.compile(r"(?<=[.!?…])\s+")
WS_RE = re.compile(r"\s+")
ALPHA_TOKEN_RE = re.compile(r"[A-Za-zÇĞİÖŞÜçğıöşüÂÎÛâîû]{2,}")

def split_sentences(text: str):
    out = []
    for para in text.splitlines():
        para = WS_RE.sub(" ", para).strip()
        if len(para) < 15:
            continue
        parts = SENT_SPLIT_RE.split(para)
        buf = ""
        for p in parts:
            p = p.strip()
            if not p:
                continue
            if buf:
                if ABBR_RE.search(buf):
                    buf = buf + " " + p
                    continue
                if len(buf) >= 15 and len(ALPHA_TOKEN_RE.findall(buf)) >= 3:
                    out.append(buf)
                buf = p
            else:
                buf = p
        if buf and len(buf) >= 15 and len(ALPHA_TOKEN_RE.findall(buf)) >= 3:
            out.append(buf)
    return out

n_docs = 0
n_train = 0
n_dev = 0
n_test = 0

with (
    open(train_path, "w", encoding="utf-8", newline="\n") as f_tr,
    open(dev_path, "w", encoding="utf-8", newline="\n") as f_dv,
    open(test_path, "w", encoding="utf-8", newline="\n") as f_te,
):
    for pq_path in parquet_files:
        pf = pq.ParquetFile(pq_path)
        cols = ["text"]
        if "id" in pf.schema_arrow.names:
            cols.append("id")
        for batch in pf.iter_batches(batch_size=4096, columns=cols):
            texts = batch.column("text").to_pylist()
            ids = batch.column("id").to_pylist() if "id" in cols else [None] * len(texts)
            for doc_id, text in zip(ids, texts):
                if not text:
                    continue
                n_docs += 1
                key = str(doc_id) if doc_id else text
                digest = hashlib.sha256(key.encode("utf-8", errors="ignore")).digest()
                bucket = int.from_bytes(digest[:8], "big") % 100
                if bucket == 98 and n_dev >= dev_cap:
                    continue
                if bucket == 99 and n_test >= test_cap:
                    continue
                sents = split_sentences(text)
                if not sents:
                    continue
                if bucket < 98:
                    for s in sents:
                        f_tr.write(s)
                        f_tr.write("\n")
                    n_train += len(sents)
                elif bucket == 98:
                    rem = dev_cap - n_dev
                    take = sents[:rem]
                    for s in take:
                        f_dv.write(s)
                        f_dv.write("\n")
                    n_dev += len(take)
                else:
                    rem = test_cap - n_test
                    take = sents[:rem]
                    for s in take:
                        f_te.write(s)
                        f_te.write("\n")
                    n_test += len(take)

print(
    f"FineWeb-2 çıkarımı tamamlandı: docs={n_docs}, train={n_train}, dev_fw2={n_dev}, test_fw2={n_test}"
)
PYEOF

mv "$TMP_TRAIN" "${OUT_DIR}/train.txt"
mv "$TMP_DEV" "${OUT_DIR}/dev_fw2.txt"
mv "$TMP_TEST" "${OUT_DIR}/test_fw2.txt"
trap - EXIT

printf 'shards=%s dev_cap=%s test_cap=%s\n' "$SHARDS" "$DEV_CAP" "$TEST_CAP" > "$META_FILE"

(
  cd "$OUT_DIR"
  files_to_hash=()
  for ((i = 0; i < SHARDS; i++)); do
    files_to_hash+=("${SHARD_FILES[$i]}")
  done
  files_to_hash+=("train.txt" "dev_fw2.txt" "test_fw2.txt")
  sha256sum "${files_to_hash[@]}" > SHA256SUMS.tmp.$$
  mv SHA256SUMS.tmp.$$ SHA256SUMS
)

verify_existing_dir "$OUT_DIR"
echo "TAMAM: FineWeb-2 derlemi $OUT_DIR dizininde hazır ve doğrulandı."
