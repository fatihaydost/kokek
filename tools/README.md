# Araçlar (`tools/`)

Model eğitimi, ikili derleme ve doğrulama, WASM paketleme ve veri indirme betikleri. Bütün betikler depo kökünden çalıştırılır.

## Derleme ve doğrulama (CI tarafından kullanılır)

| Dosya | Ne yapar | Örnek kullanım |
|---|---|---|
| `modelleri-egit.sh` | `secim`, `lemma`, `upos` modellerini eğitir; `KKL2`/`KKM1` derler ve SHA-256 + nicemleme doğrulaması yapar | `./tools/modelleri-egit.sh --verify-only` (CI), `--compile-only`, bayraksız tam eğitim |
| `norm-egit.sh` | `kokek-norm` (`norm.kkn1`) modelini eğitir, boyut bütçesini ve SHA-256 bütünlüğünü doğrular | `./tools/norm-egit.sh --verify-only` (CI), `--compile-only`, `--check-train-determinism` |
| `wasm.sh` | Tam ve slim (`< 2,3 MB`) WASM ikililerini derler; `wasm/` ve `demo/` dizinlerini doldurur | `./tools/wasm.sh` (CI ve GitHub Pages) |

## Veri indirme ve kıyas betikleri

İndirilen veri kümeleri lisans ve boyut nedeniyle depoya girmez (`veri/` ve `~/.cache/kokek-deney/` altında tutulur).

| Dosya | Ne yapar | Gereksinimler |
|---|---|---|
| `veri-indir.sh` | `TrMor2018`, `UD 2.18` (`BOUN`, `IMST`, `Kenet`, `Penn`), Zemberek `0.18.0` JAR'ları ve IR/TC kıyas kümelerini SHA-256 doğrulamasıyla indirir (`YALNIZ_ICSEL=1`, `YALNIZ_DIS=1`, `UD_OOD=1`) | `curl`, `python3`, `sha256sum` |
| `norm-veri-indir.sh` | `kokek-norm` eğitimi için `FineWeb-2` Türkçe Parquet parçalarını `~/.cache/kokek-deney/fineweb2-tr/` altına indirir (`--dry-run`, `--verify-only`) | `curl`, `python3` + `pyarrow` (`uv` veya venv) |
| `altin-veri.sh` | `TrMorphTester` + Zemberek `0.20.1` ile altı altın bölütleme kümesini `veri/altin-0.20.1/` altına üretir (`ALTIN_OUT_DIR` ile değişebilir) | `java` (21+), `python3`, `curl`, `uv` |
| `zemberek-norm-olcum.sh` | `norm_olc` ve canlı Zemberek `0.20.1` JAR'larıyla `typos_4000` ve `#Turki$hTweets` çapraz doğrulamasını koşar | `java`, `javac`, `cargo`, `python3`, Zemberek `0.20.1` JAR, `veri/trmor/`, yerel `#Turki$hTweets` |

## `altin-veri.sh` yardımcı dosyaları

Bu altı dosya doğrudan `tools/altin-veri.sh` tarafından çağrılır:

| Dosya | Rol |
|---|---|
| `Altin.java` | Verilen kelime listesi için Zemberek `0.20.1` kapsam içi bölütleme kümelerini (`kelime\tböl ;; böl`) üretir |
| `Subset.java` | `TrMorphTester` içinden türetmesiz isim çekimi satırlarını `isim.tsv` olarak ayıklar |
| `Uret.java` | Zemberek `WordGenerator` ile fiil çekimi ve fiilden türetme aday kelimelerini üretir |
| `UretIsim.java` | Zemberek `WordGenerator` ile isim/sıfat türetme aday kelimelerini üretir |
| `kapali_aday.py` | `data/zemberek/*.dict` kapalı sınıf kökleri için ek adayları üretir |
| `sayi_aday.py` | Rakamlı sözcük + ek adaylarını ve derlemlerdeki rakamlı tokenları toplar |
