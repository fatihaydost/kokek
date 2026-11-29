#!/usr/bin/env bash
# Üç gömülü modeli (data/secim.bin, data/lemma.bin, data/upos.bin) ve v0.3 sıfır-kopyalı
# ikililerini (data/lexicon.kkl1, data/{secim,lemma,upos}.kkm1, data/BINARY.sha256)
# bugünkü kodla, dondurulmuş tek tarifle eğitir, derler ve doğrular.
#
# Tarif (hakem kararı karar-kapi1-model.md §3 + S8-J7 + S8-J1; değiştirilmez, test sonucuna bakılarak tur/eşik/tohum/sıra denenmez):
#   0) lexicon.kkl1: data/zemberek/ üzerinden kokek-compiler kkl1 (egit/egit_upos güncel sözlüğü gömsün).
#   1) secim.bin   : kokek-train --features train --bin egit, TrMor2018 belge bölmesi (<DOC %10: <8 eğitim,
#                    8 geliştirme, 9 test), 8 tur, karıştırma tohumu 7, eşik 0,8, gümüş onarım yalnız eğitimde,
#                    V3Pruned şeması + J1 gürültü-artırımlı eğitim (--noise-mix 0.80,0.10,0.10 --noise-delta 2.0
#                    --noise-seed 20260801 --noise-mode rotate; yalnız <DOC> eğitim katmanında).
#                    `handtagged` alt kümesi kesinlikle yasaktır.
#   1b) secim.kkm1 : data/secim.bin → data/secim.kkm1 (kokek-compiler kkm1 --kind analysis).
#                    UPOS eğitimi (`egit_upos`) `Analyzer::new().disambiguate()` üzerinden gömülü
#                    `data/secim.kkm1` dosyasını (`include_bytes!`) okuduğundan, adım 3 öncesinde
#                    yeni `secim.kkm1` mutlaka derlenmelidir.
#   2) lemma.bin   : kokek-train --features train --bin egit ud kipi, ALAN=1 ESIK=2, 4 tur, M1b-B1
#                    POS-korumalı Şema A (--ud-pos-preserve --ud-feats sema_a) + gürültü-artırımlı
#                    (--noise-mix 0.80,0.10,0.10 --noise-delta 2.0 --noise-seed 20260801 --noise-mode rotate);
#                    eğitim = BOUN, Kenet, Penn (ağaç bankası alfabetik, her birinde train sonra dev);
#                    geliştirme = üçünün dev bölümü. UD_Turkish-IMST kesinlikle yasaktır.
#   2b) lemma.kkm1 : data/lemma.bin → data/lemma.kkm1 (kokek-compiler kkm1 --kind lemma).
#                    UPOS v2 eğitimi (`egit_upos`) `Analyzer::new().disambiguate_lemma()` üzerinden
#                    gömülü `data/lemma.kkm1` dosyasını (`include_bytes!`) okuduğundan, adım 3
#                    öncesinde yeni `lemma.kkm1` mutlaka derlenmelidir.
#   3) upos.bin    : kokek-train --features train --bin egit_upos, UposModel v2 kompakt (ortak Pool-3
#                    c_shared + chosen_lemma, 53 durağan + 40 bağlam), MOD=viterbi2 BEAM=8 ALAN=1
#                    MIRA=1 MIRA_C=0.0005 MARJ=1.0 ORT_BAS=2 BUDAMA_K=65000 ESIK=0.007, 11 tur;
#                    aynı eğitim/geliştirme dosyaları (yeni secim.kkm1 ve lemma.kkm1 gömülü derlenmiş hâlde).
#   4) KKL1/KKM1   : kokek-compiler build-all --data-dir data --output-dir data --verify-accuracy
#                    ile lexicon.kkl1, secim.kkm1, lemma.kkm1, upos.kkm1 üretilir; depoda kayıtlı
#                    data/BINARY.sha256 yalnız MODELLER_SHA_YAZ=1 verildiğinde yenilenir.
#   5) Denetim     : kayıtlı data/BINARY.sha256 ve data/MODELLER.sha256 (varsa; ilk kayıt veya
#                    kasıtlı yenileme için MODELLER_SHA_YAZ=1) ile kokek-compiler verify koşulur.
#
# Gereksinim (tam eğitim): veri/trmor/trmor2018.train ve veri/ud/{BOUN,Kenet,Penn}-{train,dev}.conllu (tools/veri-indir.sh).
# Kullanım (depo kökünden):
#   ./tools/modelleri-egit.sh                # Tam eğitim + KKL1/KKM1 derleme + doğrulama
#   ./tools/modelleri-egit.sh --compile-only # Mevcut .bin ve data/zemberek/ üzerinden yalnız derleme + doğrulama
#   ./tools/modelleri-egit.sh --verify-only  # Hiçbir dosya yazmadan SHA-256 ve kokek-compiler verify denetimi
set -euo pipefail
cd "$(dirname "$0")/.."

KAYITLI_BINARY_SHA=""
temizle_binary_sha() {
    if [ -n "${KAYITLI_BINARY_SHA:-}" ] && [ -f "$KAYITLI_BINARY_SHA" ]; then
        cp "$KAYITLI_BINARY_SHA" data/BINARY.sha256
        rm -f "$KAYITLI_BINARY_SHA"
        KAYITLI_BINARY_SHA=""
    fi
}
trap temizle_binary_sha EXIT

kullanim() {
    cat >&2 <<'EOF'
Kullanım: ./tools/modelleri-egit.sh [--compile-only | --verify-only | -h | --help]
  (bayraksız)     : Sabit tarifle secim/lemma/upos eğitimi + KKL1/KKM1 derleme + doğrulama
  --compile-only  : Mevcut data/*.bin ve data/zemberek/ ile yalnız kokek-compiler build-all + denetim
  --verify-only   : Hiçbir dosya yazmadan data/BINARY.sha256, data/MODELLER.sha256 ve kokek-compiler verify
EOF
}

KIP="full"
while [ $# -gt 0 ]; do
    case "$1" in
        --compile-only)
            if [ "$KIP" != "full" ]; then
                echo "hata: --compile-only ve --verify-only birlikte kullanılamaz" >&2
                kullanim
                exit 1
            fi
            KIP="compile"
            ;;
        --verify-only)
            if [ "$KIP" != "full" ]; then
                echo "hata: --compile-only ve --verify-only birlikte kullanılamaz" >&2
                kullanim
                exit 1
            fi
            KIP="verify"
            ;;
        -h|--help)
            kullanim
            exit 0
            ;;
        *)
            echo "hata: bilinmeyen bayrak: $1" >&2
            kullanim
            exit 1
            ;;
    esac
    shift
done

ikilileri_dogrula() {
    echo "== İkili doğrulama (kokek-compiler verify)" >&2
    cargo run --release -p kokek-compiler -- verify --kkl1 data/lexicon.kkl1
    cargo run --release -p kokek-compiler -- verify --kkm1 data/secim.kkm1 --kind analysis --verify-accuracy data/secim.bin
    cargo run --release -p kokek-compiler -- verify --kkm1 data/lemma.kkm1 --kind lemma --verify-accuracy data/lemma.bin
    cargo run --release -p kokek-compiler -- verify --kkm1 data/upos.kkm1 --kind upos --verify-accuracy data/upos.bin
}

derle_ve_dogrula() {
    for f in data/secim.bin data/lemma.bin data/upos.bin; do
        [ -f "$f" ] || { echo "eksik model: $f" >&2; exit 1; }
    done
    [ -d data/zemberek ] || { echo "eksik sözlük dizini: data/zemberek" >&2; exit 1; }

    local sha_yaz="${MODELLER_SHA_YAZ:-0}"
    local binary_sha_vardi=0
    if [ -f data/BINARY.sha256 ]; then
        binary_sha_vardi=1
        if [ "$sha_yaz" != 1 ]; then
            # build-all data/BINARY.sha256 üzerine yazdığından kayıtlı özeti önceden koru.
            KAYITLI_BINARY_SHA=$(mktemp)
            cp data/BINARY.sha256 "$KAYITLI_BINARY_SHA"
        fi
    fi

    echo "== KKL1 + KKM1 derleme ve nicemleme doğrulaması (kokek-compiler build-all)" >&2
    cargo run --release -p kokek-compiler -- build-all --data-dir data --output-dir data --verify-accuracy

    if [ "$sha_yaz" = 1 ]; then
        echo "data/BINARY.sha256 yazıldı" >&2
    elif [ "$binary_sha_vardi" = 1 ]; then
        cp "$KAYITLI_BINARY_SHA" data/BINARY.sha256
        rm -f "$KAYITLI_BINARY_SHA"
        KAYITLI_BINARY_SHA=""
    else
        rm -f data/BINARY.sha256
    fi

    local sha_hata=0
    if [ -f data/BINARY.sha256 ]; then
        echo "== SHA-256 bütünlük denetimi (data/BINARY.sha256)" >&2
        if ! sha256sum -c data/BINARY.sha256; then
            sha_hata=1
        fi
    else
        echo "uyarı: data/BINARY.sha256 yok; denetim atlandı (yazmak için MODELLER_SHA_YAZ=1)" >&2
        sha256sum data/lexicon.kkl1 data/secim.kkm1 data/lemma.kkm1 data/upos.kkm1
    fi

    if [ -f data/MODELLER.sha256 ]; then
        echo "== SHA-256 bütünlük denetimi (data/MODELLER.sha256)" >&2
        if ! sha256sum -c data/MODELLER.sha256; then
            sha_hata=1
        fi
    else
        echo "uyarı: data/MODELLER.sha256 yok; denetim atlandı" >&2
        sha256sum data/secim.bin data/lemma.bin data/upos.bin
    fi

    if [ "$sha_hata" != 0 ]; then
        exit 1
    fi

    ikilileri_dogrula
}

if [ "$KIP" = "verify" ]; then
    echo "== Salt-okuma doğrulama (--verify-only; hiçbir dosya yazılmaz)" >&2
    for f in data/BINARY.sha256 data/MODELLER.sha256; do
        [ -f "$f" ] || { echo "eksik sağlama dosyası: $f" >&2; exit 1; }
    done
    sha256sum -c data/BINARY.sha256
    sha256sum -c data/MODELLER.sha256
    ikilileri_dogrula
    exit 0
fi

if [ "$KIP" = "compile" ]; then
    derle_ve_dogrula
    exit 0
fi

# Tarifi bozabilecek ortam değişkenlerini temizle
unset ESIK BOLME VITERBI ALAN UD HATA CIKTI MOD BEAM EARLY MARJ MIRA MIRA_C ORT_BAS BUDAMA_K INCE_TUR CRF CRF_ETA CRF_DECAY CRF_L2 CRF_ALAN_L2 ORNEK ESIK_TARA SEMA DEV_SADECE J7_DEV_ABLASYON J7_OUT_DIR GURULTU GURULTU_DELTA GURULTU_TOHUM GURULTU_MOD KARISTIRMA_TOHUM

U=veri/ud
EGITIM="$U/BOUN-train.conllu,$U/BOUN-dev.conllu,$U/Kenet-train.conllu,$U/Kenet-dev.conllu,$U/Penn-train.conllu,$U/Penn-dev.conllu"
GELISTIRME="$U/BOUN-dev.conllu,$U/Kenet-dev.conllu,$U/Penn-dev.conllu"

# Veri sızıntısı yasağı: UD_Turkish-IMST ve TrMor2018 handtagged kesinlikle eğitime giremez.
for f in veri/trmor/trmor2018.train ${EGITIM//,/ } ${GELISTIRME//,/ }; do
    case "${f,,}" in
        *imst*|*handtagged*)
            echo "hata: yasaklı veri kümesi eğitime veya geliştirmeye giremez: $f" >&2
            exit 1
            ;;
    esac
    [ -f "$f" ] || { echo "eksik veri: $f (önce ./tools/veri-indir.sh)" >&2; exit 1; }
done
[ -d data/zemberek ] || { echo "eksik sözlük dizini: data/zemberek" >&2; exit 1; }

echo "== 0/4 lexicon.kkl1 (güncel data/zemberek/ sözlüğü)" >&2
cargo run --release -p kokek-compiler -- kkl1 --input data/zemberek --output data/lexicon.kkl1

echo "== 1/4 secim.bin (TrMor2018, V3Pruned + J1 0.80,0.10,0.10 rotate delta=2.0, 8 tur, tohum 7, eşik 0,8)" >&2
CIKTI=data/secim.bin cargo run --release -p kokek-train --features train --bin egit -- veri/trmor/trmor2018.train --noise-mix 0.80,0.10,0.10 --noise-delta 2.0 --noise-seed 20260801 --noise-mode rotate

echo "== 1b/4 secim.kkm1 ara derlemesi (egit_upos yeni gömülü secim.kkm1 ile çalışsın)" >&2
cargo run --release -p kokek-compiler -- kkm1 --kind analysis --input data/secim.bin --output data/secim.kkm1

echo "== 2/4 lemma.bin (UD BOUN/Kenet/Penn train+dev, ALAN=1 ESIK=2, 4 tur, M1b-B1 POS-korumalı Şema A + 80/10/10 rotate; IMST hariç)" >&2
ALAN=1 ESIK=2 CIKTI=data/lemma.bin cargo run --release -p kokek-train --features train --bin egit -- \
  ud "$EGITIM" "$GELISTIRME" 4 \
  --ud-pos-preserve --ud-feats sema_a \
  --noise-mix 0.80,0.10,0.10 --noise-delta 2.0 --noise-seed 20260801 --noise-mode rotate

echo "== 2b/4 lemma.kkm1 ara derlemesi (egit_upos yeni gömülü lemma.kkm1 ile çalışsın)" >&2
cargo run --release -p kokek-compiler -- kkm1 --kind lemma --input data/lemma.bin --output data/lemma.kkm1

echo "== 3/4 upos.bin (yeni secim.kkm1 ve lemma.kkm1 gömülü derlenmiş hâlde, UposModel v2 kompakt 53+40, MIRA C=0.0005 + K=65000 ESIK=0.007; IMST hariç)" >&2
MOD=viterbi2 BEAM=8 ALAN=1 EARLY=0 MIRA=1 MIRA_C=0.0005 MARJ=1.0 ORT_BAS=2 BUDAMA_K=65000 INCE_TUR=0 ESIK=0.007 CIKTI=data/upos.bin cargo run --release -p kokek-train --features train --bin egit_upos -- "$EGITIM" "$GELISTIRME" 11

if [ "${MODELLER_SHA_YAZ:-0}" = 1 ]; then
    sha256sum data/secim.bin data/lemma.bin data/upos.bin > data/MODELLER.sha256
    echo "data/MODELLER.sha256 yazıldı" >&2
fi

echo "== 4/4 KKL1/KKM1 tam derleme, nicemleme ve bütünlük doğrulaması" >&2
derle_ve_dogrula
