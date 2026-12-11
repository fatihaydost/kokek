#!/usr/bin/env bash
# Ölçüm verisini üretir: TrMorphTester (HF, CC BY-SA 4.0) + Zemberek 0.20.1 ile altın kümeler.
# Veri depoya girmez (lisans); çıktı dizini: veri/altin-0.20.1/ (ALTIN_OUT_DIR ile değişebilir):
# isim.tsv, kume.tsv, fiil_kume.tsv, isim_tur_kume.tsv, fiil_tur_kume.tsv, kapali_kume.tsv, sayi_kume.tsv.
# Gerekenler: java (21+), python3, uv/curl (önbellek yoksa).
set -euo pipefail
cd "$(dirname "$0")/.."
OUT="${ALTIN_OUT_DIR:-veri/altin-0.20.1}"
mkdir -p veri "$OUT"
Z_CACHE="${ZEMBEREK_CACHE_DIR:-$HOME/.cache/kokek-deney/zemberek-0.20.1}"
if [ -f "$Z_CACHE/zemberek-morphology-0.20.1.jar" ]; then
  CP="$Z_CACHE/*"
else
  Z_LIB="veri/lib-0.20.1"
  mkdir -p "$Z_LIB"
  Z=https://raw.githubusercontent.com/ahmetaa/maven-repo/master/zemberek-nlp
  M=https://repo1.maven.org/maven2
  for a in zemberek-core zemberek-tokenization zemberek-lm zemberek-morphology; do
    [ -f "$Z_LIB/$a-0.20.1.jar" ] || curl -sfL -o "$Z_LIB/$a-0.20.1.jar" "$Z/$a/0.20.1/$a-0.20.1.jar"
  done
  for p in com/google/guava/guava/33.7.2-jre/guava-33.7.2-jre.jar \
           com/google/guava/failureaccess/1.0.2/failureaccess-1.0.2.jar \
           com/google/protobuf/protobuf-java/4.36.2/protobuf-java-4.36.2.jar \
           com/github/ben-manes/caffeine/caffeine/3.2.4/caffeine-3.2.4.jar \
           org/antlr/antlr4-runtime/4.7.2/antlr4-runtime-4.7.2.jar; do
    [ -f "$Z_LIB/$(basename "$p")" ] || curl -sfL -o "$Z_LIB/$(basename "$p")" "$M/$p"
  done
  CP="$Z_LIB/*"
fi
if [ ! -f veri/cekimli.tsv ]; then
  [ -f veri/cekimli.parquet ] || curl -sfL -o veri/cekimli.parquet \
    "https://huggingface.co/datasets/turkish-nlp-suite/turkish-morph-analysis/resolve/refs%2Fconvert%2Fparquet/cekimli/validation/0000.parquet"
  uv run --no-project --with pyarrow python -I -c "
import pyarrow.parquet as pq
t = pq.read_table('veri/cekimli.parquet').to_pylist()
open('veri/cekimli.tsv', 'w').write(''.join(f\"{r['word']}\t{r['lemma']}\t{r['suffixes']}\n\" for r in t))"
fi
java -cp "$CP" tools/Subset.java veri/cekimli.tsv "$OUT/isim.tsv" | head -1
# Küme ölçümü: TrMorphTester'ın bütün kelimeleri için Zemberek 0.20.1 kapsam içi çözümlemeleri.
[ -f veri/kelimeler.txt ] || cut -f1 veri/cekimli.tsv > veri/kelimeler.txt
java -Xmx4g -cp "$CP" tools/Altin.java veri/kelimeler.txt "$OUT/kume.tsv"
# Fiil çekimi: Zemberek üreticisiyle 100 fiil kökünden geçerli biçimler (~700 bin kelime), sonra altın.
java -cp "$CP" tools/Uret.java 100 7 "$OUT/fiil_kelimeler.txt"
java -Xmx4g -cp "$CP" tools/Altin.java "$OUT/fiil_kelimeler.txt" "$OUT/fiil_kume.tsv"
# Türetme: isim/sıfat (1000 kök) ve fiil (200 kök) türetme zincirleri, Zemberek üreticisiyle.
java -cp "$CP" tools/UretIsim.java 1000 7 "$OUT/isim_tur_kelimeler.txt"
java -Xmx4g -cp "$CP" tools/Altin.java "$OUT/isim_tur_kelimeler.txt" "$OUT/isim_tur_kume.tsv"
java -cp "$CP" tools/Uret.java 200 11 "$OUT/fiil_tur_kelimeler.txt" tur
java -Xmx4g -cp "$CP" tools/Altin.java "$OUT/fiil_tur_kelimeler.txt" "$OUT/fiil_tur_kume.tsv"
# Kapalı sınıflar: sayı, zarf, edat, soru eki, bağlaç… kökleri ve ek kalıpları (adayların çoğu geçersiz).
python3 tools/kapali_aday.py > "$OUT/kapali_kelimeler.txt"
java -Xmx4g -cp "$CP" tools/Altin.java "$OUT/kapali_kelimeler.txt" "$OUT/kapali_kume.tsv"
# Rakamlı sözcükler (UD ve TrMor indirildiyse onların rakamlı tokenları da eklenir).
python3 tools/sayi_aday.py > "$OUT/sayi_kelimeler.txt"
java -Xmx4g -cp "$CP" tools/Altin.java "$OUT/sayi_kelimeler.txt" "$OUT/sayi_kume.tsv"
