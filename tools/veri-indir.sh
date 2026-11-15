#!/usr/bin/env bash
# İçsel değerlendirme ve eğitim verisini sabit sürüm/etiket URL'lerinden indirir ve SHA-256 ile doğrular:
# - TrMor2018 (ai-ku/TrMor2018 @ 481721b4, MIT) -> veri/trmor/trmor2018.train
# - UD 2.18 (UniversalDependencies @ r2.18) -> veri/ud/{BOUN,IMST,Kenet,Penn}-{train,dev,test}.conllu
#   (BOUN/Kenet/Penn: CC BY-SA 4.0; IMST: CC BY-NC-SA 3.0 — yalnız bağımsız test ölçütü olarak kullanılır)
# Veri depoya girmez (.gitignore); var olan dosyaların üzerine yazmaz.
# Geçici dizinde sınamak için: VERI_DIZINI=/tmp/kokek-veri-deneme ./tools/veri-indir.sh
set -euo pipefail
cd "$(dirname "$0")/.."

VERI="${VERI_DIZINI:-veri}"
mkdir -p "$VERI/trmor" "$VERI/ud"

TRMOR_COMMIT="481721b4aed8af6ea895d42f97bba46d559ec1dd"
UD_ETIKET="r2.18"

indir() {
  local hedef="$1" url="$2"
  [ -f "$hedef" ] || curl -sfL -o "$hedef" "$url"
}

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
