#!/usr/bin/env bash
# Ölçüm verisini üretir: TrMorphTester (HF, CC BY-SA 4.0) + Zemberek 0.17.1 ile isim alt kümesi.
# Veri depoya girmez (lisans); çıktı: veri/isim.tsv, veri/kume.tsv, veri/fiil_kume.tsv, veri/isim_tur_kume.tsv, veri/fiil_tur_kume.tsv, veri/kapali_kume.tsv. Gerekenler: java (21+), uv, curl.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p veri/lib
Z=https://raw.githubusercontent.com/ahmetaa/maven-repo/master/zemberek-nlp
M=https://repo1.maven.org/maven2
for a in zemberek-core zemberek-tokenization zemberek-lm zemberek-morphology; do
  [ -f veri/lib/$a-0.17.1.jar ] || curl -sfL -o veri/lib/$a-0.17.1.jar $Z/$a/0.17.1/$a-0.17.1.jar
done
for p in com/google/guava/guava/25.1-jre/guava-25.1-jre.jar \
         com/google/protobuf/protobuf-java/3.9.0/protobuf-java-3.9.0.jar \
         com/github/ben-manes/caffeine/caffeine/2.6.2/caffeine-2.6.2.jar \
         org/antlr/antlr4-runtime/4.7/antlr4-runtime-4.7.jar; do
  [ -f veri/lib/$(basename $p) ] || curl -sfL -o veri/lib/$(basename $p) $M/$p
done
[ -f veri/cekimli.parquet ] || curl -sfL -o veri/cekimli.parquet \
  "https://huggingface.co/datasets/turkish-nlp-suite/turkish-morph-analysis/resolve/refs%2Fconvert%2Fparquet/cekimli/validation/0000.parquet"
uv run --no-project --with pyarrow python -I -c "
import pyarrow.parquet as pq
t = pq.read_table('veri/cekimli.parquet').to_pylist()
open('veri/cekimli.tsv', 'w').write(''.join(f\"{r['word']}\t{r['lemma']}\t{r['suffixes']}\n\" for r in t))"
java -cp "veri/lib/*" tools/Subset.java veri/cekimli.tsv veri/isim.tsv | head -1
# Küme ölçümü: TrMorphTester'ın bütün kelimeleri için Zemberek'in kapsam içi çözümlemeleri.
cut -f1 veri/cekimli.tsv > veri/kelimeler.txt
java -cp "veri/lib/*" tools/Altin.java veri/kelimeler.txt veri/kume.tsv
# Fiil çekimi: Zemberek üreticisiyle 100 fiil kökünden geçerli biçimler (~700 bin kelime), sonra altın.
java -cp "veri/lib/*" tools/Uret.java 100 7 veri/fiil_kelimeler.txt
java -Xmx4g -cp "veri/lib/*" tools/Altin.java veri/fiil_kelimeler.txt veri/fiil_kume.tsv
# Türetme: isim/sıfat (1000 kök) ve fiil (200 kök) türetme zincirleri, Zemberek üreticisiyle.
java -cp "veri/lib/*" tools/UretIsim.java 1000 7 veri/isim_tur_kelimeler.txt
java -Xmx4g -cp "veri/lib/*" tools/Altin.java veri/isim_tur_kelimeler.txt veri/isim_tur_kume.tsv
java -cp "veri/lib/*" tools/Uret.java 200 11 veri/fiil_tur_kelimeler.txt tur
java -Xmx4g -cp "veri/lib/*" tools/Altin.java veri/fiil_tur_kelimeler.txt veri/fiil_tur_kume.tsv
# Kapalı sınıflar: sayı, zarf, edat, soru eki, bağlaç… kökleri ve ek kalıpları (adayların çoğu geçersiz).
python3 tools/kapali_aday.py > veri/kapali_kelimeler.txt
java -Xmx4g -cp "veri/lib/*" tools/Altin.java veri/kapali_kelimeler.txt veri/kapali_kume.tsv
# Rakamlı sözcükler (UD ve TrMor indirildiyse onların rakamlı tokenları da eklenir).
python3 tools/sayi_aday.py > veri/sayi_kelimeler.txt
java -Xmx4g -cp "veri/lib/*" tools/Altin.java veri/sayi_kelimeler.txt veri/sayi_kume.tsv
