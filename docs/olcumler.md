# kokek ölçümleri (v0.5.0 ve tarihsel v0.3)

> **English:** [benchmarks.md](benchmarks.md) · **Mimari:** [ARCHITECTURE.md](ARCHITECTURE.md) · **Sözlükçe:** [GLOSSARY.md](GLOSSARY.md)

Bu belge `kokek 0.5.0` doğrulama sonuçlarını ve henüz `v0.5.0` üzerinde yeniden koşulmamış tarihsel `v0.3` ölçümlerini ayrı bölümlerde toplar.

## 1. Zemberek 0.20.1 bölütleme uyumu (`v0.5.0`)

Referans, **Zemberek `0.20.1` JAR** ve `master` commit `4ff17019` sözlüğüdür ([ADR-0006](adr/0006-zemberek-0201-parity.md)). Tablo `v0.5.0` üzerinde 2026-12-06'da yeniden üretilmiştir (`olc_kume`; altın kümeleri `tools/altin-veri.sh` üretir):

| Küme | Kelime | Birebir kelime | Doğru çift | Fazla | Eksik |
|---|---:|---:|---:|---:|---:|
| `kapali_kume` | 88.520 | 88.520 | 11.296 | 0 | 0 |
| `kume` (`TrMorphTester`) | 163.112 | 163.017 | 267.267 | 279* | 0 |
| `isim_tur_kume` | 212.183 | 212.183 | 237.330 | 0 | 0 |
| `fiil_tur_kume` | 167.504 | 167.491 | 258.328 | 23* | 0 |
| `fiil_kume` | 717.396 | 717.396 | 1.000.667 | 0 | 0 |
| **Sayı dışı 5 küme toplamı** | **1.348.715** | **1.348.607** | **1.774.888** | **302*** | **0** |
| `sayi_kume` | 23.488 | 23.414 | 5.829 | 34 | 41 |

- **Kapsam:** Ölçüm **bölütleme kümesi düzeyindedir** (kelime başına `kök+yüzey+...` kümeleri karşılaştırılır). Tam çözümleme düzeyinde (sözcük türü, morfem etiketi, sıfır yüzeyli ekler ve ikincil POS) birebir eşitlik iddia edilmez.
- **302 fazla çift (`*`):** 107 sözcükteki (299 tekil çift) fazlanın tamamı Zemberek `RuleBasedAnalyzer` içindeki `currentPaths.size() > 30` BFS budama sınırından kaynaklanır. Bu sınır Zemberek'te kaldırıldığında tamamı Zemberek'in kendi çıktısında görünür.
- **Sayı kümesi (`sayi_kume`):** 34 fazla çiftin 22'si eğik kesme (`’`), 6'sı alfasayısal özel ad (`A46'dan`), 5'i `ss:dd` saat, 1'i `1.Ligi'ne`; 41 eksik çiftin 25'i `ss.00'` saat ve 16'sı `1-2` aralık biçimleridir.
- **Sürüm kararlılığı:** Altı altın küme Zemberek `0.20.1`, `0.21.0` ve `master` (`8f85a4c8`) sürümlerinde bayt bayt aynıdır.

## 2. Metin normalleştirme, deasciifier ve yazım denetimi (`kokek-norm`, Run 3 `c3860fe5`)

Ölçümler kilitli sızıntısız değerlendirme protokolünde (`Intel Core i5-11400H`, tek çekirdek `taskset -c 5`; hız, başlangıç ve RSS için 5 bağımsız soğuk süreç medyanı; `typos_4000` yazım denetiminde `CacheConfig::Disabled`) mühürlü Run 3 `norm.kkn1` (`SHA-256: c3860fe5...`) üzerinde alındı. Zemberek tarafı `v0.5` oturumunda tek ve kısa ısınmalı bir koşuda ölçüldüğü için hız oranı verilmez.

| Ölçüt | `kokek-norm` (Run 3) | `Zemberek 0.20.1` | Not |
|---|---:|---:|---|
| Yazım denetimi `typos_4000` (bağlamlı, Top-1 / Top-5 CI) | `%89,22` / `%95,45` | `%55,75` / `%62,17` | Yalıtılmış: `%88,30` / `%95,50`; kategori dökümü aşağıda |
| Yazım denetimi medyan gecikme (`p50`, önbelleksiz) | `476,5 µs` | `181,7 µs` | Yalıtılmış: `482,1 µs` |
| Normalleştirici akışı (`#Turki$hTweets`, taze `Analyzer`) | `18.522` `[17,9 bin–18,8 bin]` tok/sn | — | 5 bağımsız soğuk süreç medyanı |
| Deasciifier akışı (`#Turki$hTweets`) | `82.784` `[80,5 bin–86,1 bin]` tok/sn | — | 5 bağımsız soğuk süreç medyanı |
| Soğuk başlangıç (`Normalizer::new` / `Analyzer` dâhil) | `0,031 ms` (`0,628 ms`) | — | Sıfır kopyalı `KKN1` eki |
| Yerel doruk bellek (Peak RSS) | `21,16 MiB` | — | 5 soğuk süreç medyanı |
| Model boyutu (`norm.kkn1` ham / `gzip -9`) | `8,17 MB` / `6,87 MB` | — | Tek paylaşılan ikili |
| WASM slim boyutu / yüklü `norm.kkn1` WASM belleği | `2.293.670 B` / `12,44 MiB` | — | Slim `< 2,3 MB`; WASM bellek `< 40 MiB` |
| `TrMor2018 <DOC> b%10==9` temiz metin koruma | `%99,52` (`40.447/40.644`) | — | `53,3 bin` tok/sn; bağımsız doğrulamada (2026-12-06) kokek `%99,53` CS, Zemberek `0.20.1` `%96,03` / `0.21.0` `%95,78` CS |
| `#Turki$hTweets` Deasc `Clean-IV` / `Foreign-keep` (CI) | `%99,49` CS / `%95,75` CI | `%99,28` CS / `%89,96` CI | — |
| `#Turki$hTweets` Norm `Clean-IV` (CS) / `Foreign-keep` (CS / CI) | `%99,36` / `%74,19` / `%88,17` | `%99,29` / `%57,59` / `%87,93` | — |
| `#Turki$hTweets` Norm Saf Deascii (CS / CI) | `%93,64` / `%93,68` | `%95,92` / `%96,61` | Tekil Deasciifier'dan `+2,20` puan yüksek |
| `#Turki$hTweets` Deasc Saf Deascii (CS / CI) | `%91,39` / `%91,48` | `%96,72` / `%96,86` | Sosyal medya kümesi (aşağıda) |
| `#Turki$hTweets` Norm `1 - WER` (CS / CI) | `%87,33` / `%88,85` | `%91,24` / `%93,09` | Sosyal medya kümesi (aşağıda) |
| `#Turki$hTweets` Norm `Sent Exact` (CS / CI) | `%42,40` / `%47,15` | `%57,55` / `%65,50` | Sosyal medya kümesi (aşağıda) |

### Yazım denetimi kategori dökümü (`typos_4000.tsv`, 2026-12-06, Top-1 / Top-5 CI)

| Sistem | `diacritic` | `edit1` | `qkey` | `edit2` | Genel (Top-1 / Top-5) |
|---|---:|---:|---:|---:|---:|
| `kokek-norm` bağlamlı | `%99,2` | `%88,9` | `%96,6` | `%72,2` | `%89,22` / `%95,45` |
| `kokek-norm` tekil | `%99,1` | `%87,7` | `%96,3` | `%70,1` | `%88,30` / `%95,50` |
| `Zemberek 0.20.1` bağlamlı (`TurkishSpellChecker`) | `%51,4` | `%85,5` | `%86,1` | `%0,0` | `%55,75` / `%62,17` |
| `Zemberek 0.21.0` bağlamlı (`TurkishSpellChecker`) | `%51,6` | `%85,8` | `%86,4` | `%0,0` | `%55,95` / `%62,17` |
| `Zemberek master` (`8f85a4c8`) bağlamlı | `%51,6` | `%85,7` | `%86,5` | `%0,0` | `%55,95` / `%62,17` |
| `Zemberek master` `CompactStemEndingSpellChecker` (LM yok) | `%86,5` | `%61,4` | `%68,9` | `%0,3` | `%54,27` / `%69,85` |

Manşet farkın (`+33,3` puan) yaklaşık `30` puanı Zemberek `TurkishSpellChecker`'ın hedeflemediği `diacritic` ve `edit2` kategorilerinden gelir (`edit1`'de fark `+3,2`, `qkey`'de `+10,1` puandır; Zemberek diyakritikleri normalleştirme/deasciifier hattında çözer ve `CompactStemEndingSpellChecker` diyakritikte `%86,5` alır). Ayrıca `typos_4000` kümesi sentetiktir ve `kokek`'in maliyet modeliyle aynı Q-klavye komşuluk tablosunu kullanır.

### Sosyal medya açığı ve bilinen `v0.5.0` sınırları

- `kokek-norm` yalnız temiz çağdaş Türkçe metinlerden (`moganai/turkishfineweb2-cleaned` / `FineWeb-2`, `ODC-By 1.0` ve `TrMor2018` eğitim dilimi) sentetik gürültüyle eğitildi; `#Turki$hTweets` eğitime ve ayarlamaya hiç girmedi. Zemberek'in v2 normalleştiricisi ise kaynağı açıklanmayan ~75 bin (`0.20.1`) / ~85 bin (`0.21.0`) gerçek gürültülü→temiz paralel cümleyle (`97.884` / `108.981` girdilik yeniden yazım tablosu) eğitilmiştir. `#Turki$hTweets` farkı özellikle günlük konuşma etiketlerinde toplanır: `accent` (`%57,35` vs `%85,12`), `int` (`%46,86` vs `%79,17`), `unint` (`%31,17` vs `%57,31`), `proper` CS (`%38,78` vs `%59,75`) ve `joint` (`%0,00`).
- `S3` tablosunda bulunmayan küçük harfli kısaltmalar `Normalizer`'da aşırı düzeltilebilir (atomik `abbr` `%56,83` CI, saf `OOV-well_formed-abbr` `%68,1` CI; örn. `tşk → TSK`, `fbi → FB'i`, `yrd → yerde`). Bu sınır `v0.5.1` iş listesinde kayıtlıdır.

## 3. UD 2.18 UPOS ve lemma (`v0.5.0`, 2026-12-06)

Tam UD 2.18 test bölümlerinde (`49.637` MWT yüzey UPOS tokenı, `40.738` harf lemma tokenı; `tek_atis_olc ud`) güncel `v0.5.0` ağırlıkları (`crates/kokek-ud-data/data/{lemma,upos}.kkm1`; yalnız `BOUN`, `Kenet` ve `Penn` eğitim/geliştirme bölmeleriyle eğitildi, `UD_Turkish-IMST` alan-dışıdır) ile ağaç bankası eşleşmeli alan-içi `Stanza 1.15.0` paketlerinin kıyası:

| Ölçüt / Sistem | BOUN | IMST *(kokek için alan-dışı)* | Kenet | Penn | 4-küme mikro |
|---|---:|---:|---:|---:|---:|
| **UPOS:** `kokek 0.5.0` (`upos.kkm1`) | `%89,66` | `%89,72` | `%92,33` | `%93,91` | `%91,49` |
| **UPOS:** `Stanza 1.15.0` *(eşleşen paket, alan-içi)* | `%93,09` | `%93,15` | `%92,22` | `%94,19` | `%93,01` |
| **Lemma:** `kokek 0.5.0` (`lemma.kkm1`) | `%93,98` | `%95,18` | `%93,07` | `%94,12` | `%93,90` |
| **Lemma:** `Stanza 1.15.0` *(eşleşen paket, alan-içi)* | `%93,80` | `%93,28` | `%92,24` | `%93,31` | `%93,02` |

Tablo yüzey token düzeyinde ölçülür (`kiyas/upos_olc.py`). Resmî CoNLL 2018 sözdizimsel sözcük protokolünde (ham metinden uçtan uca `BOUN` test, 2026-12-06) `kokek 0.5.0` Words `%96,15`, UPOS `%86,91` (hizalı `%90,39`), UFeats `%84,21` (hizalı `%87,58`) ve Lemmas `%88,73` (hizalı `%92,29`) verir. Aynı protokolde yerleşik UD üreticisine sahip `Zemberek 0.21.0` Words `%96,38`, UPOS `%87,57` (hizalı `%90,86`; altın sözcüklerle `%90,20`), UFeats `%83,09` ve Lemmas `%88,64`, `Stanza 1.15.0` (`boun_nocharlm`) ise Words `%96,25`, UPOS `%89,97` (hizalı `%93,47`), UFeats `%82,75` ve Lemmas `%90,39` verir.

## 4. Tantivy doğrulama örneği (`v0.5.0`)

`cargo run --release -p kokek-tantivy --example kiyas` (`v0.5.0` üzerinde doğrulandı):

- Standart Türkçe (`25` sorgu): Snowball `17/25` (`%68,0` duyarlılık, `%94,4` kesinlik), `kokek` seçimli `24/25` (`%96,0` / `%100,0`), `kokek` iki aşamalı `25/25` (`%100,0` / `%92,6`).
- ASCII sorgular (`14` sorgu): Snowball `5/14` (`%35,7`), `kokek` esnek `14/14` (`%100,0` / `%100,0`).

## 5. Paketler, ikili boyutlar ve lisans dağılımı (`v0.5.0`)

| Paket | Sürüm | Lisans | Çalışma zamanı bağımlılıkları / Not |
|---|---:|---|---|
| `kokek-core` | `0.5.0` | `MIT OR Apache-2.0` | `0` dış bağımlılık, `#![forbid(unsafe_code)]`, `lexicon.kkl1` (`KKL2`) + `secim.kkm1` |
| `kokek-ud-data` | `0.5.0` | `CC-BY-SA-4.0` | `0` bağımlılık, `#![forbid(unsafe_code)]`, isteğe bağlı (`ud`) `lemma.kkm1` + `upos.kkm1` |
| `kokek-norm` | `0.5.0` | `MIT OR Apache-2.0` | Yalnız `kokek-core` (`0` dış bağımlılık), `#![forbid(unsafe_code)]`, `norm.kkn1` (`ODC-By 1.0` Produced Work) |
| `kokek` | `0.5.0` | `MIT OR Apache-2.0` | Kök cephe kasası (`default = []`; isteğe bağlı `norm`, `ud`, `slim`, `serde`, `rayon`) |
| `kokek-cli` | `0.5.0` | `MIT OR Apache-2.0` | `0` dış bağımlılık (`kokek-core` + varsayılan `kokek-norm`), `#![forbid(unsafe_code)]` |
| `kokek-tantivy` | `0.5.0` | `MIT OR Apache-2.0` | `kokek` + `tantivy 0.27`, `#![forbid(unsafe_code)]` |
| `kokek-wasm` | `0.5.0` | `MIT OR Apache-2.0` | `0` JS bağımlılığı; tam `3.930.098 B` (`2.288.426 B` gz9), slim `2.293.670 B` (`1.158.555 B` gz9); tembel yüklü `norm.kkn1` (`12,44 MiB` bellek) |
| `kokek` (Python) | `0.5.0` | `(MIT OR Apache-2.0) AND CC-BY-SA-4.0` | PyO3 `abi3` (Python ≥ 3.10), `ud` + `kokek-norm` dâhil, PEP 561 `.pyi` |

İkili dosya boyutları:
- `crates/kokek-core/data/lexicon.kkl1`: `1.828.200 B` (`1,83 MB`, `67.465` kök); `lexicon_slim.kkl1`: `1.209.400 B` (`1,21 MB`).
- `crates/kokek-core/data/secim.kkm1`: `1.464.208 B` (`1,46 MB`); `secim_slim.kkm1`: `627.856 B`; ara eğitim dosyası `data/secim.bin`: `1.993.500 B` (`1,99 MB`).
- `crates/kokek-norm/data/norm.kkn1`: `8.172.936 B` (`8,17 MB` ham, `6.869.288 B` / `6,87 MB` `gzip -9`).
- `crates/kokek-ud-data/data/lemma.kkm1`: `620.768 B` (`0,62 MB`; `data/lemma.bin` `728.340 B` / `0,73 MB`); `upos.kkm1`: `1.944.264 B` (`1,94 MB`; `data/upos.bin` `3.716.148 B` / `3,72 MB`).

## 6. Tarihsel ölçümler (`v0.3`, Kasım 2026)

Aşağıdaki çekirdek doğruluk, hız, bellek ve dışsal erişim/sınıflandırma tabloları `v0.4` model yeniden eğitiminden (2026-11-29) önce `v0.3` kodu üzerinde üretildi ve `v0.5.0` üzerinde henüz yeniden ölçülmedi. Sayılar ayrı makale deney deposundaki sonuç dosyalarından ve [tarihce/V03_BENCHMARKS.md](tarihce/V03_BENCHMARKS.md) belgesinden alınmıştır.

### TrMor2018 bağlamsal seçim, hız ve bellek (v0.3)

Tek çekirdek (`Intel Core i5-11400H`, `taskset -c 5`). Doğruluk `<DOC> b%10==9` (`32.784` kelime, `2.905` cümle), hız ve yükleme tüm `TrMor2018` derleminde (`34.673` cümle, `460.669` token; 5 bağımsız soğuk süreç medyanı `[min–maks]`, ≥ `2,0` sn/koşu). Hız oranları yalnız 5 koşuluk aralıklar ayrık olduğunda verilmiştir.

| Araç | Kapsam | Seçilen kök (`<DOC>`) | Token/sn *(5-koşu medyan `[min–maks]`)* | Hız oranı | Yükleme | RSS (hız / doğruluk) |
|---|---:|---:|---:|---:|---:|---:|
| `kokek` (Viterbi, alan-içi `secim`) | `%98,88` | `%95,83` (`%93,79` uyumlu / `%90,81` sıkı) | `346.628` `[321.921–362.446]` | referans | `1,0 ms` | `17,5 MB` / `16 MB` |
| `kokek` (açgözlü) | `%98,88` | `%95,84` | `368.535` `[338.727–390.729]` | — | `1,0 ms` | `17,5 MB` / `16 MB` |
| `kokek` (UD zero-shot, alan-dışı) | `%98,88` | `%92,99` | `268.612` `[246.347–271.942]` | — | `3,0 ms` | `17,8 MB` / `16 MB` |
| `akana-core 0.12` (Rust) | `%98,88` | `%92,93` | `97.208` `[95.614–98.287]` | `3,57×` | `57,0 ms` | `55,2 MB` / `54 MB` |
| `Zemberek 0.17.1` (Java, önb.siz / önb.li) | `%98,89` | `%93,61` | `30.206` `[29.736–31.112]` / `34.754` `[33.547–34.810]` | `11,48×` / `9,97×` | `983 / 1.141 ms` | `290,5 / 312,5 MB` |
| `Zemberek 0.18.0` (Java, önb.siz / önb.li) | `%98,90` | `%92,65` | `63.071` `[60.935–70.905]` / `78.212` `[76.333–96.274]` | `5,50×` / `4,43×` | `1.121 / 1.165 ms` | `452,2 / 520,7 MB` |

- `kokek` `TrMor2018 <DOC> b%10<8` ile eğitildiğinden alan avantajı taşır; aynı sözlükle yalnız UD ağırlıklarını kullanan `kokek (UD zero-shot)` `%92,99` doğruluğa ulaşır.
- Donanım sayaçları (`perf stat -e instructions:u`, `taskset -c 5`, yükleme hariç): `TrMorphTester` `163.112` kelimede `kokek` `56.323` komut/kelime (`IPC = 1,76`), `akana-core 0.12` `153.038` komut/kelime (`IPC = 1,48`); `TrMor2018 <DOC>` cümle akışında `kokek` `18.145` komut/token (`IPC = 1,38`).
- Soğuk başlangıç ([tarihce/V03_BENCHMARKS.md](tarihce/V03_BENCHMARKS.md)): `Analyzer::new()` (`default = []`) `0,622 ms` `[0,594–0,655]` (`3,48–3,61 MB` yalıtılmış `VmHWM`), tam UD zinciri `1,13–1,33 ms` (`8,72–8,82 MB`), `examples/hiz` (`--features ud`, `40.866` token) `94.103` `[82.410–96.531]` tok/sn (`14,05 MiB` RSS).

### Esnek ASCII hoşgörüsü (v0.3)

`TrMor2018 <DOC>` (`32.784` token) ve `TrMorphTester k ≥ 7` (`39.325` kelime):

- `TrMor2018 <DOC>` temiz → `%100 ASCII`: `kokek (+esnek)` `%95,75` (`%0,14` temiz kök bozma) → `%94,64` (diyakritikli kelimelerde `%93,04`, `k ≥ 7`'de `%86,67`). Karşıt tabanlar: `Zemberek 0.18.0 + GPA Deasciifier` `%91,68 → %91,64`, `akana-core 0.12 + Deasciifier` `%92,76 → %91,20`; esneklik olmadan `kokek` `%51,65`, `Zemberek 0.18.0` `%50,37`.
- `TrMorphTester k ≥ 7`: `kokek` `%100,0` aday kapsamı (`kok_esnek` `19,98 µs`, `cozumle_ascii` `3,60 µs`), `akana-core 0.12 + Deasciifier` `%51,42` (`k ≥ 10`'da `%13,36`) @ `488,59 µs`, `Zemberek 0.18.0 ignoreDiacritics` `%100,0` kapsam @ `39,67 / 45,24 µs`.

### UD 2.18 hız, sinirsel kıyas ve bölütleme F1 (v0.3)

- **Tek çekirdek hız (`UD test × 8`, 5 süreç medyanı `[min–maks]`):** `kokek cumle_tam` `87.329` `[80.132–90.995]` tok/sn, `kokek cumle_tam +esnek` `68.560` `[66.932–69.289]`, `akana-core 0.12` (kök seçimi) `95.410` `[93.655–99.823]`, `Zemberek 0.18.0` `82.062` / önbellekli `129.728`, `Zemberek 0.17.1` `31.503` / `35.959`, `Stanza 1.15.0` (`imst`, 1 CPU) `388,5` `[377,3–402,5]` (`224,8×`, `2.070,5 MB` RSS), `Trankit 1.1` (1 CPU, yalnız IMST) `133,5` `[132,0–134,8]` (`654,2×`, `2.635,6 MB` RSS). `RTX 3050` GPU tek koşu: `Stanza 1.15.0` `3.413,3` tok/sn (temiz, `1.693,9 MB`), `Trankit 1.1` `3.809,6` tok/sn (`2.527,4 MB`; hız oranı tek koşu nedeniyle verilmez).
- **Kural tabanlı UD 2.18 lemma (`40.738` token, BOUN / IMST / Kenet / Penn, 4-küme mikro):** `kokek` (v0.3 lemma) `93,88 / 95,03 / 93,07 / 93,96` (`%93,82`), `akana-core 0.12` `91,22 / 93,58 / 90,34 / 91,68` (`%91,44`), `Zemberek 0.18.0` `91,48 / 93,77 / 90,48 / 88,61` (`%90,98`), `Zemberek 0.17.1` `91,92 / 93,10 / 89,84 / 88,05` (`%90,61`). *(Güncel `v0.5.0` UD lemma/UPOS tablosu Bölüm 3'tedir; v0.3'teki `Zemberek 0.17.1/0.18.0` yaklaşık POS eşlemesi, `Zemberek 0.21.0`'ın yerleşik UD çıktısından öncedir.)*
- **Bölütleme F1 (Kelime / Cümle):**

| Araç | BOUN | IMST | Kenet | Penn |
|---|---:|---:|---:|---:|
| `kokek` | `%98,96 / %92,96` | `%99,41 / %98,55` | `%100,00 / %97,28` | `%98,21 / %90,61` |
| `Zemberek 0.18.0` | `%98,94 / %90,98` | `%99,32 / %96,82` | `%100,00 / %97,10` | `%97,89 / %90,60` |
| `Zemberek 0.17.1` | `%98,94 / %90,82` | `%99,32 / %97,04` | `%100,00 / %97,10` | `%97,95 / %90,42` |
| `akana-core 0.12` | `%98,38 / %89,51` | `%97,07 / %96,01` | `%100,00 / %97,10` | `%97,14 / %88,23` |

### Tantivy indeksleme, BM25 erişim, hibrit RAG ve sınıflandırma (v0.3)

- **Tantivy `163k` sözlük kıyası (`TrMorphTester` `163.078` kelime, 5 koşu medyanı `[min–maks]`):** Türkçe Snowball aynı kökteki kelime çiftlerinin yalnız `%3,0`'ını birleştirir (`%99,3` kesinlik, `%97,0` kaçırma; `462.587` `[421.446–517.005]` kel/sn). `kokek` tek köklü çiftlerde `%100,0 / %100,0`; tüm kümede altın kök kapsama seçimli `%85,4` (`88.365` `[86.422–99.738]` kel/sn), iki aşamalı `%100,0` (`117.965` `[104.380–121.399]` kel/sn).
- **Tantivy haber derlemi indeksleme (`TTC-4900 × 2`, `9.800` haber, `2.633.242` kelime, 5 süreç medyanı `[min–maks]`):** `kokek` iki aşamalı `526.396` `[514.436–552.889]` kel/sn (`1.959` belge/sn), seçimli `309.950` `[305.988–316.808]` kel/sn (`1.154` belge/sn), `Snowball` `1.219.828` `[1.182.257–1.223.228]` kel/sn (`4.539` belge/sn).
- **BM25 bilgi erişimi (3 küme / `3.132` sorgu: `TQuAD-2`, `SciFact-TR`, `NFCorpus-TR`, `nDCG@10`):** Temiz sorgularda 3-küme makro ortalamada `Prefix-5 + ASCII-Katlama` (`58,43`) ve `Prefix-5` (`58,38`) önde, `3.132` sorguluk mikro ortalamada `kokek Gövde` (`78,89`, `TQuAD-2` `88,01`) ve `kokek Kök` (`78,87`) sayısal olarak ilk sıradadır (üst grup farkları anlamsız, $p_{\mathrm{Holm}} \ge 0,83$; `Snowball`: `56,49` makro / `77,25` mikro; `Ham Yüzey`: `51,92 / 72,41`). `%100 ASCII` sorgularda `Prefix-5 + ASCII-Katlama` (`58,43 / 78,42`) önde, `kokek (+esnek)` gerçek sözlük kökü/gövdesi koruyarak `56,47–56,68` makro / `77,00–77,07` mikro verir (`akana` tabanı bu sonuç dosyasında `akana 0.11.0` olarak kayıtlıdır: `56,55 / 77,13`).
- **Hibrit RAG (`RRF`, $k = 60$, `3.132` sorgu):** `multilingual-e5-small` yalnız yoğun `55,74 / 47,19` makro (`73,48 / 64,10` mikro) iken `RRF + kokek Gövde +esnek` `60,68 / 56,90` makro (`78,98 / 74,89` mikro) üretir (`Prefix-5 + ASCII-Katlama`: `61,63 / 57,64` makro, `79,29 / 75,35` mikro). `BAAI/bge-m3` yalnız yoğun `57,19 / 52,11` makro (`75,61 / 71,10` mikro) iken `RRF + kokek Gövde +esnek` `61,12 / 59,30` makro (`79,80 / 77,98` mikro) ile `RRF + Ham Yüzey + ASCII-Katlama`'yı (`59,06 / 57,72` makro, `77,95 / 76,77` mikro) temiz ve `%100 ASCII` sorgularda anlamlı biçimde geçer.
- **Metin sınıflandırma (`TTC-4900` 5×5 CV):** `kokek Derin Kök` sözlüğü `107.705`'ten `30.790`'a (`-%71,41`, Heaps $\beta = 0,5357$) indirir; `LinearSVM` temiz `%92,05`, `+esnek` ile `%92,03 → %91,85` (`%100 ASCII`) verir (`BPE 16k` `%91,73 → %85,41`; `Snowball` `%91,90 → %90,36`; bu deneydeki `akana` satırı `akana 0.11.0` olarak kayıtlıdır: `%92,05`, `+Deasciifier` `%91,99 → %91,80`).

## 7. Doğrulama ve yeniden üretim

Değerlendirme veri kümeleri depoda tutulmaz. İkili bütünlük doğrulaması ve altın küme üretimi için:

```bash
./tools/modelleri-egit.sh --verify-only   # KKL2 ve KKM1 SHA-256 doğrulaması
./tools/norm-egit.sh --verify-only        # KKN1 SHA-256 doğrulaması
./tools/veri-indir.sh                     # veri/{trmor,ud} + kıyas kümeleri
./tools/altin-veri.sh                     # Zemberek 0.20.1 altın kümeleri -> veri/altin-0.20.1/
cargo run --release -p kokek-train --bin olc_kume -- veri/altin-0.20.1/kume.tsv
```

Rakip kıyas betikleri için [kiyas/README.md](../kiyas/README.md), tarihsel `v0.3` öncesi/sonrası mühendislik raporu için [tarihce/V03_BENCHMARKS.md](tarihce/V03_BENCHMARKS.md) belgesine bakın.
