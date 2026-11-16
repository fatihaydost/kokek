#!/usr/bin/env bash
# Üç gömülü modeli (data/secim.bin, data/lemma.bin, data/upos.bin) bugünkü kodla, dondurulmuş tek tarifle eğitir.
# Tarif (hakem kararı karar-kapi1-model.md §3; değiştirilmez, test sonucuna bakılarak tur/eşik/tohum/sıra denenmez):
#   1) secim.bin : examples/egit.rs, TrMor2018 belge bölmesi (<DOC %10: <8 eğitim, 8 geliştirme, 9 test),
#                  8 tur, karıştırma tohumu 7, eşik 0,8, gümüş onarım yalnız eğitimde (egit.rs varsayılanları).
#   2) lemma.bin : examples/egit.rs ud kipi, ALAN=1 ESIK=2, 10 tur; eğitim = BOUN, Kenet, Penn (ağaç bankası
#                  alfabetik, her birinde train sonra dev); geliştirme = üçünün dev bölümü. IMST eğitime girmez.
#   3) upos.bin  : examples/egit_upos.rs, ALAN=1 ESIK=3, 8 tur; aynı eğitim/geliştirme dosyaları.
#                  UPOS eğitimi seçim modelinin çıktısını öznitelik olarak kullandığından yeni secim.bin
#                  data/ altına konup yeniden derlendikten sonra eğitilir.
# Sıra secim → lemma → upos. Çıktı doğrudan data/ altına yazılır; betik sonunda data/MODELLER.sha256 varsa
# `sha256sum -c` ile denetlenir (yoksa uyarı verir; ilk kayıt için MODELLER_SHA_YAZ=1).
# Gereksinim: veri/trmor/trmor2018.train ve veri/ud/{BOUN,Kenet,Penn}-{train,dev}.conllu (tools/veri-indir.sh).
# Kullanım (depo kökünden): ./tools/modelleri-egit.sh
set -euo pipefail
cd "$(dirname "$0")/.."

# Tarifi bozabilecek ortam değişkenlerini temizle
unset ESIK BOLME VITERBI ALAN UD HATA CIKTI
U=veri/ud
EGITIM="$U/BOUN-train.conllu,$U/BOUN-dev.conllu,$U/Kenet-train.conllu,$U/Kenet-dev.conllu,$U/Penn-train.conllu,$U/Penn-dev.conllu"
GELISTIRME="$U/BOUN-dev.conllu,$U/Kenet-dev.conllu,$U/Penn-dev.conllu"
for f in veri/trmor/trmor2018.train ${EGITIM//,/ }; do
    [ -f "$f" ] || { echo "eksik veri: $f (önce ./tools/veri-indir.sh)" >&2; exit 1; }
done

echo "== 1/3 secim.bin (TrMor2018, 8 tur, tohum 7, eşik 0,8)" >&2
CIKTI=data/secim.bin cargo run --release --example egit -- veri/trmor/trmor2018.train

echo "== 2/3 lemma.bin (UD BOUN/Kenet/Penn train+dev, ALAN=1 ESIK=2, 10 tur)" >&2
ALAN=1 ESIK=2 CIKTI=data/lemma.bin cargo run --release --example egit -- ud "$EGITIM" "$GELISTIRME" 10

echo "== 3/3 upos.bin (yeni secim.bin derlenmiş hâlde, ALAN=1 ESIK=3, 8 tur)" >&2
ALAN=1 ESIK=3 CIKTI=data/upos.bin cargo run --release --example egit_upos -- "$EGITIM" "$GELISTIRME" 8

if [ "${MODELLER_SHA_YAZ:-0}" = 1 ]; then
    sha256sum data/secim.bin data/lemma.bin data/upos.bin > data/MODELLER.sha256
    echo "data/MODELLER.sha256 yazıldı" >&2
fi
if [ -f data/MODELLER.sha256 ]; then
    sha256sum -c data/MODELLER.sha256
else
    echo "uyarı: data/MODELLER.sha256 yok; denetim atlandı" >&2
    sha256sum data/secim.bin data/lemma.bin data/upos.bin
fi
