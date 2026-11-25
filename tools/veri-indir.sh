#!/usr/bin/env bash
# İçsel ve dışsal değerlendirme verileri ile rakip JAR/tablo girdilerini sabit sürüm/commit URL'lerinden indirir ve SHA-256 ile doğrular:
# 1) İçsel (`VERI_DIZINI`, varsayılan: `veri/`):
#    - TrMor2018 (ai-ku/TrMor2018 @ 481721b4, MIT) -> veri/trmor/trmor2018.train
#    - UD 2.18 (UniversalDependencies @ r2.18) -> veri/ud/{BOUN,IMST,Kenet,Penn}-{train,dev,test}.conllu
#      (BOUN/Kenet/Penn: CC BY-SA 4.0; IMST: CC BY-NC-SA 3.0 — yalnız bağımsız test ölçütü olarak kullanılır)
# 2) Dışsal IR/TC ve rakip önbelleği (`DENEY_DIZINI`, varsayılan: `~/.cache/kokek-deney`):
#    - Zemberek 0.18.0 ve çalışma zamanı bağımlılığı olan 9 JAR -> zemberek-0.18.0/*.jar
#    - GPA Deasciifier karar tablosu (zemberek-python==0.2.3 PyPI tekerleğinden) -> turkish_pattern_table.pickle
#    - IR (3 bağımsız küme / 3.132 sorgu; TQuAD-1 ⊂ TQuAD-2 olduğundan hariç):
#        erdometo/tquad2 @ 5a818f90 -> ir/tquad2/{train,dev}.json
#        trmteb/scifact-tr @ e86dcd70 -> ir/scifact-tr/{corpus,queries,qrels_test}.parquet
#        trmteb/nfcorpus-tr @ c7e02f81 -> ir/nfcorpus-tr/{corpus,queries,qrels_test}.parquet
#    - TC (haber konusu sınıflandırma):
#        savasy/ttc4900 @ 236e17b0 -> tc/ttc4900/train.parquet
#        trmteb/news-cat @ a4b98d6f -> tc/news-cat/{train,test}.parquet
#
# Veri depoya girmez (.gitignore); var olan dosyaların üzerine yazmaz (`[ -f "$hedef" ]`).
# Seçenekler:
#   YALNIZ_ICSEL=1 ./tools/veri-indir.sh   # yalnız `veri/`
#   YALNIZ_DIS=1   ./tools/veri-indir.sh   # yalnız `DENEY_DIZINI`
#   UD_OOD=1       ./tools/veri-indir.sh   # ayrıca eğitime girmeyen 5 UD 2.18 OOD test kümesi
#                                          # (PUD, GB, Tourism, Atis, FrameNet — yalnız test, README, LICENSE)
#   VERI_DIZINI=/tmp/kokek-v DENEY_DIZINI=/tmp/kokek-d ./tools/veri-indir.sh
set -euo pipefail
cd "$(dirname "$0")/.."

VERI="${VERI_DIZINI:-veri}"
DENEY="${DENEY_DIZINI:-$HOME/.cache/kokek-deney}"

indir() {
  local hedef="$1" url="$2"
  if [ ! -f "$hedef" ]; then
    local gecici="${hedef}.indir.$$"
    curl -sfL --retry 3 -o "$gecici" "$url"
    mv "$gecici" "$hedef"
  fi
}

if [ "${YALNIZ_DIS:-0}" != "1" ]; then
  mkdir -p "$VERI/trmor" "$VERI/ud"

  TRMOR_COMMIT="481721b4aed8af6ea895d42f97bba46d559ec1dd"
  UD_ETIKET="r2.18"

  indir "$VERI/trmor/trmor2018.train" \
    "https://raw.githubusercontent.com/ai-ku/TrMor2018/${TRMOR_COMMIT}/TrMor2018/trmor2018.train"

  for kv in "BOUN:tr_boun" "IMST:tr_imst" "Kenet:tr_kenet" "Penn:tr_penn"; do
    ad="${kv%%:*}"
    onek="${kv#*:}"
    for bol in train dev test; do
      indir "$VERI/ud/${ad}-${bol}.conllu" \
        "https://raw.githubusercontent.com/UniversalDependencies/UD_Turkish-${ad}/${UD_ETIKET}/${onek}-ud-${bol}.conllu"
    done
  done

  (
    cd "$VERI"
    sha256sum -c - <<'EOF'
32de4e54c2dec5ec40915bf96be85822560c074c00da1e3e008c863a64158ceb  trmor/trmor2018.train
ae54aef82e69cb7ccc54703a07e2ebcde66c2e4453a5debfac1eb78dfed60e9f  ud/BOUN-train.conllu
b3531bb26337b3ef258796e6948d2c3469e71704613b9373cd87f341409e2d8d  ud/BOUN-dev.conllu
c7f234f6a7c1b7025f8cab9025239286836e971b653fb1dd3f266a84ac74dbeb  ud/BOUN-test.conllu
d7d65fb10bd0f6ed6ecb0258938d6d126a2b93b409582759d2b52195dd5b7313  ud/IMST-train.conllu
f58d60666d3a9a7fea843b36444da5d6a7849b1172a851b2223479682c53d0d4  ud/IMST-dev.conllu
299d3af2adb8722b5dd09cd17a20302af3670d36f2e57ed26170bf21526fd3d4  ud/IMST-test.conllu
81fc5495903b30c46de19a92158ce7cc4b3aa305d06e26b0055503b9b280e834  ud/Kenet-train.conllu
4c62af7127578f6801f5d01b01038efeeaf7a98400949886df150a603626036f  ud/Kenet-dev.conllu
74eeefb83d2914b749aa85096ad038db1bd371dc75586d58afc2f78e441b6e74  ud/Kenet-test.conllu
10b9a46c0115b110e6f638ee06e91e5a893b9cf842e949d637186de64f3c4fda  ud/Penn-train.conllu
37bed806ceffe9e49ec16697330658ea849c0695ae8c36aaa9810fd7de63067c  ud/Penn-dev.conllu
85845ebc49211199b815b5a20d46ddfa99c5bfddd42e881074b1a28ef1d43026  ud/Penn-test.conllu
EOF
  )

  # İsteğe bağlı: eğitime girmeyen 5 Türkçe UD 2.18 OOD değerlendirme kümesi (yalnız test + README + LICENSE)
  if [ "${UD_OOD:-0}" = "1" ]; then
    for kv in "PUD:tr_pud" "GB:tr_gb" "Tourism:tr_tourism" "Atis:tr_atis" "FrameNet:tr_framenet"; do
      ad="${kv%%:*}"
      onek="${kv#*:}"
      taban="https://raw.githubusercontent.com/UniversalDependencies/UD_Turkish-${ad}/${UD_ETIKET}"
      indir "$VERI/ud/${ad}-test.conllu" "${taban}/${onek}-ud-test.conllu"
      indir "$VERI/ud/${ad}-README.md"   "${taban}/README.md"
      indir "$VERI/ud/${ad}-LICENSE.txt" "${taban}/LICENSE.txt"
    done

    (
      cd "$VERI"
      sha256sum -c - <<'EOF'
7c1b6fe01662a7617758fbecdda6af6fc3914ace46b1809d6514af0a1c1df88c  ud/PUD-test.conllu
eb8cbfbf881fe9e073f4749406cb23ba83fab7adaea2230350311c2b09c8b6c5  ud/PUD-README.md
b278eb53fe50b8bb7fa0d90fb8536c35fdcaa80f9d63812cb51db539555d2a89  ud/PUD-LICENSE.txt
c1c422c19238b49185a818968354d5dffdf94b2148639b818f3fca598d051dd5  ud/GB-test.conllu
2482dfb8e968c0b8105be03b65794c0a1fa34e4b7680c4003a83dc7563bb7293  ud/GB-README.md
899b1804a12ebc090b96339614eede1b64b686721b650a71430b55b5235f7f79  ud/GB-LICENSE.txt
7735c10f1a9b0f58b6f2aa9fcc8880277594ec5ce5c2aef1605687e58ae16ba4  ud/Tourism-test.conllu
a1f8a94147241764bcd7604961b79c4e7f8dff65b295ffae77a70eaee061cb0d  ud/Tourism-README.md
899b1804a12ebc090b96339614eede1b64b686721b650a71430b55b5235f7f79  ud/Tourism-LICENSE.txt
011de5ad556c78368712eb5aeaa67449a319e708b682a69001ca4bba17452ac5  ud/Atis-test.conllu
4a81d9b8be951f2c19ebc7aac2b7b4a8f1747b68b975ca2419d2048d6667c901  ud/Atis-README.md
899b1804a12ebc090b96339614eede1b64b686721b650a71430b55b5235f7f79  ud/Atis-LICENSE.txt
0a6efc7910e3e931099e30a7a14be94dba21866b4403e9cb80e329ea20e50ec1  ud/FrameNet-test.conllu
c296532b841b95cdfad0f03b12e579cc8d5ed93ff96eb3336675c0ce2e8835fb  ud/FrameNet-README.md
899b1804a12ebc090b96339614eede1b64b686721b650a71430b55b5235f7f79  ud/FrameNet-LICENSE.txt
EOF
    )
  fi
fi

if [ "${YALNIZ_ICSEL:-0}" != "1" ]; then
  Z018="$DENEY/zemberek-0.18.0"
  mkdir -p "$Z018" "$DENEY/ir/tquad2" "$DENEY/ir/scifact-tr" "$DENEY/ir/nfcorpus-tr" \
           "$DENEY/tc/ttc4900" "$DENEY/tc/news-cat"

  # 1) Zemberek 0.18.0 ve bağımlılık JAR'ları
  Z_DEPO="https://raw.githubusercontent.com/ahmetaa/maven-repo/master/zemberek-nlp"
  MAVEN="https://repo1.maven.org/maven2"
  for a in zemberek-core zemberek-tokenization zemberek-lm zemberek-morphology; do
    indir "$Z018/${a}-0.18.0.jar" "${Z_DEPO}/${a}/0.18.0/${a}-0.18.0.jar"
  done
  for p in org/antlr/antlr4-runtime/4.7.2/antlr4-runtime-4.7.2.jar \
           com/github/ben-manes/caffeine/caffeine/3.2.4/caffeine-3.2.4.jar \
           com/google/guava/failureaccess/1.0.2/failureaccess-1.0.2.jar \
           com/google/guava/guava/33.7.1-jre/guava-33.7.1-jre.jar \
           com/google/protobuf/protobuf-java/4.36.2/protobuf-java-4.36.2.jar; do
    indir "$Z018/$(basename "$p")" "${MAVEN}/${p}"
  done

  # 2) GPA Deasciifier karar tablosu (zemberek-python==0.2.3 PyPI tekerleğinden)
  GPA_HEDEF="$DENEY/turkish_pattern_table.pickle"
  if [ ! -f "$GPA_HEDEF" ]; then
    WHL_GECICI="${GPA_HEDEF}.whl.$$"
    WHL_URL="https://files.pythonhosted.org/packages/39/9a/e7bc329bbe0625681d95891db72492d9825dfa095154c9677664474e0a31/zemberek_python-0.2.3-py3-none-any.whl"
    curl -sfL --retry 3 -o "$WHL_GECICI" "$WHL_URL"
    python3 - "$WHL_GECICI" "$GPA_HEDEF" <<'PY'
import pathlib, shutil, sys, zipfile
whl, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
tmp = out.with_suffix(".tmp")
with zipfile.ZipFile(whl) as zf:
    match = [n for n in zf.namelist() if n.endswith("turkish_pattern_table.pickle")][0]
    with zf.open(match) as src, open(tmp, "wb") as dst:
        shutil.copyfileobj(src, dst)
tmp.replace(out)
PY
    rm -f "$WHL_GECICI"
  fi

  # 3) IR veri kümeleri (3 küme / 3.132 sorgu — sabit Hugging Face commit'leri)
  HF="https://huggingface.co/datasets"
  TQ2="5a818f901ed01e887f8e78263afc77804232febe"
  indir "$DENEY/ir/tquad2/train.json" "${HF}/erdometo/tquad2/resolve/${TQ2}/train.json"
  indir "$DENEY/ir/tquad2/dev.json"   "${HF}/erdometo/tquad2/resolve/${TQ2}/dev.json"

  SF="e86dcd706c591848eed192fe6376a9ad4675854d"
  indir "$DENEY/ir/scifact-tr/corpus.parquet"     "${HF}/trmteb/scifact-tr/resolve/${SF}/corpus/corpus-00000-of-00001.parquet"
  indir "$DENEY/ir/scifact-tr/queries.parquet"    "${HF}/trmteb/scifact-tr/resolve/${SF}/queries/queries-00000-of-00001.parquet"
  indir "$DENEY/ir/scifact-tr/qrels_test.parquet" "${HF}/trmteb/scifact-tr/resolve/${SF}/data/test-00000-of-00001.parquet"

  NF="c7e02f8114f4ca4ef9c2d47df193415928ef992e"
  indir "$DENEY/ir/nfcorpus-tr/corpus.parquet"     "${HF}/trmteb/nfcorpus-tr/resolve/${NF}/corpus/corpus-00000-of-00001.parquet"
  indir "$DENEY/ir/nfcorpus-tr/queries.parquet"    "${HF}/trmteb/nfcorpus-tr/resolve/${NF}/queries/queries-00000-of-00001.parquet"
  indir "$DENEY/ir/nfcorpus-tr/qrels_test.parquet" "${HF}/trmteb/nfcorpus-tr/resolve/${NF}/data/test-00000-of-00001.parquet"

  # 4) Metin sınıflandırma veri kümeleri (TTC-4900 ve TR-NewsCat)
  TTC="236e17b0c497ceb5437c175cb1ffaae201bfb287"
  indir "$DENEY/tc/ttc4900/train.parquet" "${HF}/savasy/ttc4900/resolve/${TTC}/ttc4900/train-00000-of-00001.parquet"

  NC="a4b98d6fbfe33318d197d87f2c9154339dedd497"
  indir "$DENEY/tc/news-cat/train.parquet" "${HF}/trmteb/news-cat/resolve/${NC}/data/train-00000-of-00001.parquet"
  indir "$DENEY/tc/news-cat/test.parquet"  "${HF}/trmteb/news-cat/resolve/${NC}/data/test-00000-of-00001.parquet"

  (
    cd "$DENEY"
    sha256sum -c - <<'EOF'
4c518b87d4bdff8b44cd8cbc1af816e944b62a3fe5b80b781501cf1f4759bbc4  zemberek-0.18.0/antlr4-runtime-4.7.2.jar
9d9d2cfd681fd9272ded3d27c9930db12f89f732345975aa113ebc223bbf1224  zemberek-0.18.0/caffeine-3.2.4.jar
8a8f81cf9b359e3f6dfa691a1e776985c061ef2f223c9b2c80753e1b458e8064  zemberek-0.18.0/failureaccess-1.0.2.jar
796d8e28ac64e83a47c4c5935a8fecc4682650a04bbdead738ef0f5a3a0e6c46  zemberek-0.18.0/guava-33.7.1-jre.jar
0773e72eaf375e1285df330575bfec5bda5da674d544d0e142a17f89c8f754da  zemberek-0.18.0/protobuf-java-4.36.2.jar
f8673d91d79e56b843a4726d71093e86af02c255f0dd018fd60aad57f42433ed  zemberek-0.18.0/zemberek-core-0.18.0.jar
70fd4edb71254a9b8b1edfafc552c7d11065b43de77ab2cd605ac9782c403de5  zemberek-0.18.0/zemberek-lm-0.18.0.jar
d5cfa046e3a3c1be79b3ab3a7cf5b0575bbf031198083b35aea1bc1073e63634  zemberek-0.18.0/zemberek-morphology-0.18.0.jar
1c4d07680f0b70a4439bc6ddf9ad2a8c5622bd38de333de11b0838d4feb84ba4  zemberek-0.18.0/zemberek-tokenization-0.18.0.jar
96f8bbdeb8a83e4e52a207b76e61dd6cd988c4f94594d2849673a66aa73a4858  turkish_pattern_table.pickle
f15dd14517c659d38aa6af5eaa3701dddcab5fc323a251f053f8a3cba82d3bab  ir/tquad2/dev.json
a675a67502f8e5225b4e4eafee61f0b1b01aa7169ef6e60dd75ea63b8dc6054d  ir/tquad2/train.json
c5dcfef41b04c48d08a14dc894b6f037a77b8bcb8e8f7820c53692b908711714  ir/scifact-tr/corpus.parquet
5bb1b6db1d9eba06f81b722290701231efab0adceb142858ed84cb9010382deb  ir/scifact-tr/qrels_test.parquet
548841a43a36bd09763bf8f20a0e6a53aeb7654008f28becca3c3b92e0c0fa5f  ir/scifact-tr/queries.parquet
29181712961b85f6b85d338aa267bfef93ae541210087fc58014159e53d01555  ir/nfcorpus-tr/corpus.parquet
b31f80fca2ae9e594b487794fb07ce09b5a59a6265bc7693ea2e778d8176ef2d  ir/nfcorpus-tr/qrels_test.parquet
ed300d83e32a70fb782e1c0e5fcd29bf2dd73d708407ab001aa504deecd52379  ir/nfcorpus-tr/queries.parquet
a58925b89509467ff8b0b12a75c02d72db2405bda1a5195721a671db95330ded  tc/ttc4900/train.parquet
c30270b9136a0221a817013fa02d48ee084b3435f19167d8d04555c0756439fb  tc/news-cat/test.parquet
cdcbad1fb3d7847e9da8a4562bb0c51a6019eb64eec9a856d85de9946de53df7  tc/news-cat/train.parquet
EOF
  )
fi
