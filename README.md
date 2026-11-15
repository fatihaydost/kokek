# kokek

> **English:** Zero-dependency Turkish morphological analyzer, tokenizer, and contextual disambiguator
> for Rust, Tantivy, Python, and WebAssembly — **[README.en.md](README.en.md)** · **Canlı Vitrin / Live Demo:** **[fatihaydost.github.io/kokek](https://fatihaydost.github.io/kokek/)**

Sıfır bağımlılıklı Türkçe morfolojik çözümleyici, tek geçişli bölütleyici ve kesin Viterbi tabanlı bağlamsal belirsizlik giderici (Rust, Tantivy, Python, WASM). Kelimeyi hem en derin sözlük köküne hem de son yapım ekini koruyan gövdesine ayırır:

```text
kitaplarımızdan → kitap+lar+ımız+dan   (kök: kitap · gövde: kitap · A3pl, P1pl, Abl)
kulaklığım      → kulak+lığ+ım         (kök: kulak · gövde: kulaklık · P1sg)
Kitapları       → kitap+lar+ı          (cümlede: "Kitapları okuyamadım." → A3pl, Acc)
```

Hedef: Zemberek 0.17.1 morfotaktiğiyle uyumlu aday üretimi, sızıntısız belge bölmesinde ölçülmüş kesin Viterbi bağlamsal seçimi, tarayıcıda (WASM) sunucusuz çalışma ve Türkçe tam metin arama / RAG hatları için hem **derin kök (`kok` / `root`)** hem **yapım-koruyan gövde (`govde` / `stem`)** desteği.

## Özellikler ve Durum

Zemberek 0.17.1'in isim, sıfat, zamir, fiil ve kapalı sınıf morfotaktiğinin sıfır bağımlılıklı aktarımı:

- **İsim, sıfat ve zamir çekimi:** çoğul, iyelik, hâl, `-ki`, zamirler, bileşik isim, örtük çoğul, `su`/`akarsu`.
- **Yapım ekleri, yapım-koruyan gövde (`Analiz::govde`) ve türemiş sözcük türü (`Analiz::son_tur`):** isimden/sıfattan/fiilden türetme (`evcik`, `güzellik`, `kulaklık`, `gözlükçü`, `önemli`, `temizleşti`, `okuyucu`, `okunabilirlik`); `Analiz::govde()` ve `Cozumleyici::{govde, govde_esnek, cumle_govde, cumle_govde_esnek, arama_govdeleri}` yapım eklerini koruyup yalnız çekim eklerini soyarken (`kulaklığım → kulaklık`, `gözlükçüler → gözlükçü`, `okuyucular → okuyucu`, `önemlidir → önemli`), `kok` en derin sözlük köküne (`kulak`, `gözlük`, `oku`, `önem`) iner; `son_tur()` tüm yapım zincirini izleyerek türemiş son türü (`önem+li`: `Isim → Sifat`) hesaplar.
- **Fiil çekimi ve ek-fiil:** çatı, olumsuzluk, yeterlik/tezlik/sürerlik, zaman, kip, kişi (`okuyamadım`, `okutturdu`, `yaparlardı`, `diyor`, `evdeydim`, `kitaplarımızdandır`, `değilim`).
- **Kesme işareti, kısaltma ve rakamlı sözcükler:** `Ankara'ya`, `ABD'ye`, `T.C.'nin`, `Co.'nun`, `1923'te`, `5.`, `5.'si`, `3,5'i`, `%50'si`, şapka kuralı (#111, `hâlâ` ≠ `hal+a`).
- **Klavye / ASCII hoşgörüsü (`cozumle_ascii`, `cumle_esnek`, `govde_esnek`):** Türkçe harflerin ASCII karşılıklarıyla yazıldığı girdileri (`"yeni urun fiyatlari"` → `["yeni", "ürün", "fiyat"]`, `"kitabini"` → `kitap+ı+nı`, `"gözluk"` → `gözlük`, `"isiktan"` → `ışık+tan`, `"kulakligim"` → kök `kulak` / gövde `kulaklık`, `"gonlumuzden"` → `gönül+ümüz+den`) $2^k$ dallanma yapmadan `ascii_govdeler` tablosu ve gerçek ses uyumu doğrulamasıyla çözümler (`TrMor2018 <DOC>` `%100 ASCII`'de **`%93,16`**, `TrMorphTester k ≥ 7` zorlu kelimelerde **`%98,24`** @ `33,4 µs`).
- **Çalışma zamanı özel sözlük (`sozluk_ekle`):** Zemberek `.dict` biçimindeki kullanıcı satırlarını (`"Trendyol [P:Prop]"`, `"Togg [P:Prop]"`, `"fintek"`, `"logla [P:Verb]"`) yumuşama, ünlü düşmesi ve ASCII gövde tablolarıyla birlikte çalışma zamanında sözlüğe ekler.
- **Tek geçişli bölütleme (`bolutleme::cumle_parcalari`, `parcalar`, `cumleler`):** kısaltma çakışmaları (`Dr.`, `Prof.`, `bul.`), URL, e-posta, etiket ve sayı biçimlerini koruyarak metni tek geçişte bayt konumlu cümle ve parçalara ayırır.
- **Kesin Viterbi bağlamsal seçimi ve UD etiketleme:** `Cozumleyici::cumle` ve `cumle_esnek` cümle boyunca önceki/sonraki okumalar arası geçişleri kesin Viterbi dinamik programlamasıyla çözerek tam morfolojik okumayı (kök + tür + ek zinciri) seçer (soldan sağa açgözlü alternatif için `cumle_acgozlu`); `ud` özelliği açıkken `cumle_lemma`, `cumle_upos` ve `cumle_tam` UD tarzı lemmayı, evrensel sözcük türünü ve UPOS uyumlu okumayı birlikte verir.
- **İsteğe bağlı `ud` Cargo özelliği (`--no-default-features`):** varsayılan `ud` özelliği kapatıldığında CC BY-SA 4.0 lisanslı `lemma.bin` ve `upos.bin` ikiliye dahil edilmez; çekirdek, `kokek-tantivy` ve `kokek-wasm` %100 `MIT OR Apache-2.0` kalır.
- **Bağlamalar ve canlı vitrin:**
  - **Tantivy (`tantivy/`):** hem derin kök (`kaydet`, `kaydet_iki_asamali`, `sorgu_ayristirici_esnek`) hem yapım-koruyan gövde (`kaydet_govde`, `kaydet_govde_iki_asamali`, `sorgu_ayristirici_govde_esnek`) indeksleme ve sorgu kipleri.
  - **Python (`python/`):** PyO3 (`abi3`, Python ≥ 3.10), birincil İngilizce API (`from kokek import Analyzer`, `analyze_text`, `root`, `stem`, `search_roots_batch`, `search_stems_batch`) ve %100 uyumlu Türkçe takma adlar (`Cozumleyici`, `metin`, `kok`, `govde`, `arama_kokleri_toplu`, `arama_govdeleri_toplu`), PEP 561 `.pyi` tip bildirimleri, GIL bırakan toplu API.
  - **WASM ve Tarayıcı (`wasm/`, `demo/`):** bağımlılıksız C ABI + sıfır bağımlılıklı ES/TS modülü (`wasm/kokek.js`, `wasm/kokek.d.ts`; birincil İngilizce API `load`, `analyzeText`, `root`, `stem`, `searchRoots`, `searchStems` ve %100 uyumlu Türkçe takma adlar `yukle`, `aramaTerimleri`, `aramaGovdeleri`; `demo/kokek_wasm.wasm`: **3.659.177 bayt / ~3,49 MB**, **`gzip -9`: 2.492.186 bayt / ~2,38 MB**), [canlı laboratuvar vitrini](https://fatihaydost.github.io/kokek/) (`demo/index.html`).

Ölçüm (kelime başına çözümleme kümesi, Zemberek 0.17.1'e karşı; `tools/altin-veri.sh`):

| Küme | Kelime | Bölütleme | Fazla | Eksik |
|---|---:|---:|---:|---:|
| TrMorphTester (HF) | 163.112 | 269.957 | 0 | 0 |
| Fiil çekimi (Zemberek üreticisi, 100 kök) | 757.193 | 1.020.261 | 0 | 0 |
| İsim/sıfat türetme (üretici, 1000 kök) | 207.004 | 231.154 | 0 | 0 |
| Fiilden türetme (üretici, 200 kök) | 166.391 | 255.575 | 0 | 0 |
| Kapalı sınıflar (sözlük kökü + ek kalıpları, `tools/kapali_aday.py`) | 88.515 | 11.350 | 0 | 7 (#111 şapka) |
| TrMor2018'in tekil kelimeleri (gerçek metin) | 77.409 | 110.467 | 16 | 8 |
| Rakamlı sözcükler (sayı × ek, `tools/sayi_aday.py`; derlem tokenları) | 23.315 | 5.700 | 5 | 16 |

Gerçek metin kümesinde kalan farklar: tek harf + kesme (`O'nu`, `Z'ye`; Zemberek'in bölütleyicisi bunları çözmüyor), sözlükte olmayan şapkalı özel ad (`Mevlânâ'nın`), #111.

Daha büyük üretim kümelerinde (2,17M fiil, 620k isim, 482k fiil türetme) de %100; tek istisna Zemberek'in kendi üretici/çözümleyici tutarsızlığı (`âdemelma…`, 184 bölütleme: üretici üretiyor, çözümleyici çözemiyor). Hız (`Intel Core i5-11400H`, Tiger Lake-H / Willow Cove, tek çekirdek `taskset -c 5`, sözlük yükleme hariç): TrMorphTester'ın `163.112` kelimesinde kelime başına **`139.606,2` (`~139,6 bin`)** işlemci komutu (`78.089,4` çevrim, **`IPC = 1,79`**, `57.252` kel/sn); `akana-core 0.11`'in `TurkishMorphology::analyze`'ı aynı kümede **`153.058,2` (`~153,1 bin`)** komut (`102.664,9` çevrim, **`IPC = 1,49`**, `43.485` kel/sn). `TrMor2018 <DOC>` cümle akışında (`2.905` cümle / `40.644` toplam token): `kokek` **`36.609,1` komut/token** (`IPC = 1,43`, `176.704` token/sn) vs `akana-core 0.11` `61.519,4` komut/token (`IPC = 1,35`, `97.230` token/sn).

Bu ölçüm Zemberek uyumluluğudur, bağımsız doğruluk değildir. Zemberek'ten bilerek ayrıldığımız tek yer #111 (şapka); 0.17.1'in verdiği çözümlemeler korunur (#123 `arap+a+lar`, `dimeli`). Kaynak `master` ile 0.17.1 ayrıştığında 0.17.1 izlenir (`beğen+ir+liğ+im`).

## Kullanım (Rust)

```rust
let mut c = kokek::Cozumleyici::new();
c.sozluk_ekle("Togg [P:Prop]\nfintek\nlogla [P:Verb]");

for a in c.cozumle("kulaklığım") {
    println!(
        "{} | kök={} gövde={} ({:?} -> {:?})",
        a.bolutleme(),
        a.kok,
        a.govde(),
        a.tur,
        a.son_tur()
    );
}
assert_eq!(c.kok("kulaklığım"), "kulak");
assert_eq!(c.govde("kulaklığım"), "kulaklık");

// Kesin Viterbi + ASCII / İngilizce klavye hoşgörüsü:
let esnek = c.cumle_esnek(&["Gozlukculer", "kulakligimi", "isikta", "onardi", "."]);
assert_eq!(esnek[0].as_ref().unwrap().kok, "gözlük");
assert_eq!(esnek[0].as_ref().unwrap().govde(), "gözlükçü");
assert_eq!(esnek[1].as_ref().unwrap().kok, "kulak");
assert_eq!(esnek[1].as_ref().unwrap().govde(), "kulaklık");
assert_eq!(c.kok_esnek("kitabini"), "kitap");
assert_eq!(c.kok_esnek("gözluk"), "gözlük");
assert_eq!(
    c.cumle_esnek(&["yeni", "urun", "fiyatlari"]).iter().map(|o| o.as_ref().unwrap().kok.as_str()).collect::<Vec<_>>(),
    ["yeni", "ürün", "fiyat"]
);
```

UD modelleri olmadan saf `MIT OR Apache-2.0` bağımlılığı olarak eklemek için:

```toml
[dependencies]
kokek = { version = "0.1", default-features = false }
```

## Ölçüm

```bash
./tools/veri-indir.sh                                 # veri/{trmor,ud} + ~/.cache/kokek-deney/{zemberek-0.18.0,ir,tc} (SHA-256)
./tools/altin-veri.sh                                 # veri/isim.tsv, veri/kume.tsv (java, uv gerekir)
cargo run --release --example olc -- veri/isim.tsv
cargo run --release --example olc_kume -- veri/kume.tsv
cargo run --release --example olc_kume -- veri/fiil_kume.tsv
cargo run --release --example olc_kume -- veri/isim_tur_kume.tsv
cargo run --release --example olc_kume -- veri/fiil_tur_kume.tsv
```

Tam akademik deney paketi (içsel/dışsal betikler, kilitli `requirements.txt` ve şekil üreteci) için bkz. [makale/deneyler/README.md](makale/deneyler/README.md) ve [kiyas/README.md](kiyas/README.md).

## Lisans

- **Kod:** `MIT` veya `Apache-2.0`.
- **Sözlük ve kısaltmalar (`data/zemberek/*`):** Zemberek-NLP'den, `Apache-2.0` (`NOTICE`).
- **Derin kök ve kesin Viterbi seçim modeli (`data/secim.bin`, ~1,99 MB):** TrMor2018 belge bazlı eğitim kümesinden, `MIT` (`NOTICE`).
- **UD modelleri (`data/lemma.bin` ~1,66 MB, `data/upos.bin` ~1,49 MB):** `UD_Turkish-BOUN`, `UD_Turkish-Kenet` ve `UD_Turkish-Penn` ağaç bankalarından eğitilmiştir; **CC BY-SA 4.0** koşullarıyla dağıtılır (`NOTICE`). `default-features = false` ile derlenen `kokek`, `kokek-tantivy` ve `kokek-wasm` ikilileri yalnız `secim.bin` modelini gömer; Python tekerleği UD modellerini de içerir.
- Ölçüm ve kıyas verileri (`TrMorphTester`, `TrMor2018`, `UD 2.18`, IR/TC kümeleri) depoya girmez; `tools/veri-indir.sh` ve `tools/altin-veri.sh` ile sabit sürümlerden indirilip doğrulanır.

## Tantivy (`kokek-tantivy`)

`kokek-tantivy` (`tantivy/`, `default-features = false` ile %100 `MIT OR Apache-2.0`), Tantivy 0.27 için hem **derin kök** hem **yapım-koruyan gövde** ailesinde indeksleme ve sorgu kipleri sunar:

1. **Seçimli tek kök (`kaydet`, varsayılan) ve yapım-koruyan tek gövde (`kaydet_govde`):** metni tek geçişli `cumle_parcalari` ile böler ve kesin Viterbi ile bağlama göre belirsizliği giderilmiş **tek** kök (`kulaklığım → kulak`) ya da yapım-koruyan gövde (`kulaklığım → kulaklık`, `okuyucular → okuyucu`) yazar; sözlük dışı kesmesiz çekimli kelimelerde (`"Dockerdan"` → `docker`, `"podcastleri"` → `podcast`) yalın teknik terimleri (`"claude"`, `"vscode"`, `"sqlite"`) bozmadan `yedek_arama_koku` ile yüksek kesinlikli yedek kök üretir; `QueryParser::for_index` ve öbek sorgularıyla doğrudan çalışır.
2. **İki aşamalı tüm kökler / gövdeler (`kaydet_iki_asamali` / `kaydet_govde_iki_asamali`):** indekse kelimenin olası tüm köklerini veya yapım-koruyan gövdelerini aynı pozisyonda yazar, sorguda `sorgu_ayristirici` / `sorgu_ayristirici_govde` ile tek terim arar (%100 duyarlılık).
3. **Klavye / ASCII esnek sorgu (`sorgu_ayristirici_esnek` / `sorgu_ayristirici_govde_esnek`):** İngilizce klavyeyle yazılmış tek ve çok kelimeli sorguları (`"yeni urun fiyatlari"`, `"isiktan"`, `"kulakligim"`, `"gonlumuzden"`, `"gözluk"`, `"kitabini"`, `"bakanligin"`) ses uyumu doğrulaması ve Türkçe yüzey bağlam onarımıyla gerçek Türkçe kök veya gövdelerine indirger; `*_ile` çeşitlemeleri özel sözlük (`sozluk_ekle`) destekler.

```rust
// Derin kök kipi (veya yapım-koruyan gövde için `kaydet_govde(&index)` + `sorgu_ayristirici_govde_esnek`):
kokek_tantivy::kaydet(&index); // şemada .set_tokenizer(kokek_tantivy::AD)
let ayristirici = kokek_tantivy::sorgu_ayristirici_esnek(&index, vec![metin_alani]);
```

Tantivy'nin hazır Türkçe Snowball kök kesicisiyle kıyas (`Intel Core i5-11400H`):

- **Sorgu duyarlılık/kesinlik doğrulaması** (`cargo run --release -p kokek-tantivy --example kiyas`):
  - **Standart Türkçe sorgular (`25` sorgu):** Snowball **17/25** (%68,0 duyarlılık, %94,4 kesinlik; fiil çekimleri `okumak` ↛ `okuyamadı` ve büyük `Irmak` → `irmak` kaçırılır) · `kokek (seçimli)` **24/25 (%96,0 duyarlılık, %100,0 kesinlik)** · `kokek (iki aşamalı)` **25/25 (%100,0 duyarlılık, %92,6 kesinlik)**.
  - **Türkçe klavyesiz ASCII sorgular (`isiktan`, `gonlumuzden`, `ogrencilerin`, `sirketine`, `kitabini`, `okuyamadim`, `agactan`, `dogadan`, `bakanligin`):** Snowball **5/14 (%35,7)** · `kokek (seçimli + esnek)` **14/14 (%100,0 duyarlılık, %100,0 kesinlik)** · `kokek (iki aşamalı + esnek)` **14/14 (%100,0 duyarlılık, %100,0 kesinlik)**.
- **`163.078` kelimelik sözlük kıyası ve Tantivy indeksleme hızı** (`cargo run --release -p kokek-tantivy --example kume_kiyas -- veri/kume.tsv`; `TrMorphTester` `163.078` kelime, `136.531` tek köklü kelime, belge başına `16` kelime, tek yazıcı iş parçacığı, `taskset -c 5` üzerinde `5` bağımsız koşu medyanı `[min–maks]`): Aynı Zemberek kökündeki kelime çiftlerinin yalnız **%3,0**'ını Snowball aynı terime indirir; aynı terime indirdiği çiftlerin %0,7'si farklı kökten (%99,3 kesinlik, **`477.091`** `[469.005–492.776]` kel/sn). Yani Snowball'ın Türkçe sorunu yanlış birleştirme değil, eşleşmelerin ~%97'sini kaçırmaktır. `kokek` tek köklü çiftlerde **%100,0 / %100,0**; tüm kümede altın kök kapsama ve indeksleme akışı `seçimli` **%85,4** (**`43.249`** `[40.295–43.722]` kel/sn), `iki aşamalı` **%100,0** (**`48.947`** `[46.401–49.265]` kel/sn).

## Bağlamsal Seçim ve İçsel Rakip Kıyası

`python3 kiyas/olc.py` (önce `cd kiyas && cargo build --release`; Python araçları `uv` ile kurulur). Tüm hız, bellek ve doğruluk ölçümleri **11. Nesil Intel Core i5-11400H** (**Tiger Lake-H / Willow Cove**, tek çekirdek `taskset -c 5`) ve GPU tabanlı sinirsel kıyaslamalarda **NVIDIA GeForce RTX 3050 Laptop GPU** üzerinde alınmıştır.
TrMor2018 (ai-ku, MIT; Oflazer çözümlemeleri): 34.673 cümle, 379.525 harf tokenı, 77.409 tekil kelime.

- **Birincil belge bölmesi (`<DOC>` sırası `% 10 == 9`, `32.784` kelime, `2.905` cümle — belge içi bağlam sızıntısı yok):**
  Gömülü `secim.bin` kesin Viterbi seçilen kök doğruluğu **`%95,87`**, LCS uyumlu tam morfolojik okuma **`%93,63`** (birebir sıkı etiket zinciri **`%90,63`**; `cumle_acgozlu`: `%95,85` kök).
- **Cümle bölmesi ve yeniden eğitimli sızıntı denetimi (`sent mod 10 = 9`, `3.467` cümle, `37.720` kelime):**
  Her bölmede model baştan eğitildiğinde deterministik cümle bölmesi **`%96,51`** kök (`%94,36` uyumlu tam / `%91,52` sıkı tam), deterministik `<DOC>` bölmesi ise **`%95,85`** kök (`%93,62` uyumlu / `%90,62` sıkı) verir (`+0,65` puan kök kayması; 5 tohumlu rastgele 80/10/10 cümle bölmesi `%96,59 ± %0,12` vs belge-gruplu `%96,32 ± %0,48`, fark `0,27` puan tohum yayılımı içinde). Alan-dışı kontroller aynı iki test kümesi arasında yalnız `-0,10` ile `+0,35` puan oynar; tüm içsel değerlendirmeler sıkı `<DOC>` ayrımında raporlanır.

Tek çekirdek (`taskset -c 5`, `Intel Core i5-11400H`) üzerinde `TrMor2018` rakip karşılaştırması (`deney1_morfoloji` tam koşu):

| Araç | Kapsam | Aday tavanı | Seçilen kök (`<DOC>` sızıntısız) | Seçilen kök (cümle bölmesi) | Kelime/sn (`<DOC>`) | Cümlede token/sn | Yükleme | Bellek (RSS) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **kokek (kesin Viterbi, alan-içi `secim.bin`)** | %98,88 | %97,09 | **%95,87** (%93,63 uyumlu tam / %90,63 sıkı) | **%96,51** *(yeniden eğitilmiş)* | **101.988** | **180.640** | 88 ms | 66 MB |
| **kokek (`cumle_acgozlu`)** | %98,88 | %97,09 | %95,85 | — | 100.141 | **188.167** | 110 ms | 66 MB |
| **kokek (`UD zero-shot`, alan-dışı ağırlık)** | %98,88 | %97,09 | **%93,01** | %92,91 | **104.325** | 170.773 | 88 ms | 66 MB |
| Zemberek 0.17.1 (Java, önb.siz / önb.li) | %98,89 | %97,09 | %93,61 | %93,96 | 61.387 / 42.185 | 27.934 / 26.845 | 996 / 1.181 ms | 247 / 278 MB |
| akana-core 0.11 (Rust) | %98,88 | %96,92 | %92,93 | %92,89 | 72.890 | 101.104 | 54 ms | 54 MB |
| Zemberek 0.18.0 (Java, Viterbi, önb.siz / önb.li) | %98,90 | %97,11 | %92,65 | %92,92 | 74.147 / 49.845 | 26.341 / 25.562 | 1.073 / 1.174 ms | 259 / 338 MB |
| Zemberek 0.18.0 `ignoreDiacritics` *(temiz / %100 ASCII)* | %98,73 / %98,66 | %96,68 / %95,85 | %90,95 / %89,53 | — | 50.298 / 31.908 *(önb.)* | 18.325 / 19.512 *(önb.)* | 1.269 / 1.237 ms | 323 / 355 MB |

- **Seçim modeli (`data/secim.bin`, ~1,99 MB, MIT) ve alan-dışı `UD zero-shot` kontrolü:** `secim.bin` TrMor2018'in belge bazlı eğitim bölümünden (`<DOC>` `% 10 < 8`; `handtagged` derlemi kesin kilitle dışarıda) yapısal Viterbi ortalama algılayıcısıyla tam morfolojik okuma hedefiyle eğitilmiştir (`"Kitapları okuyamadım."` → `kitap+lar+ı` `A3pl+Acc`). `akana-core` ve Zemberek kendi modelleriyle geldiği için TrMor'da alan avantajı `kokek`'tedir (`%95,87`, $p < 10^{-37}$). Aynı çözümleyici ve sözlükle, ancak TrMor yerine yalnız UD ağaç bankalarından eğitilmiş ağırlıklarla çalıştırılan **`kokek (UD zero-shot)` `%93,01`** doğruluğa ulaşır — yani alan avantajı kaldırıldığında dahi `akana-core 0.11` (`%92,93`) ve `Zemberek 0.18.0` (`%92,65`, Holm $p < 10^{-4}$) ile aynı düzeyde ya da önündedir.
- **JVM sıcak-önbellek (`warm-cache`) ve önbelleksiz hız/bellek kıyası (`taskset -c 5`, `TrMor2018 <DOC>`):** `kokek` cümle içi akışta **`180.640` token/sn (`101.988` kel/sn, `88 ms` yükleme, `66 MB` doruk RSS)** ile önbelleksiz `Zemberek 0.18.0`'dan (**`26.341` token/sn, `259 MB` RSS**) **`6,86×`** ve sıcak-önbellekli `Zemberek 0.18.0`'dan (**`25.562` token/sn, `338 MB` RSS**) **`7,07×` daha hızlı** çalışır (`3,92×` daha düşük doruk RSS; `Zemberek 0.18.0 ignoreDiacritics`: sıcak-önbellekli `19.512` token/sn / `355 MB`, önbelleksiz `18.325` token/sn / `323 MB`).

### Esnek ASCII / Klavye Hoşgörüsü Kıyaslaması (`TrMor2018 <DOC>` ve `TrMorphTester k ≥ 7`)

- **Temiz vs. `%100 ASCII` (`TrMor2018 <DOC>`, `32.784` token):** `kokek (+esnek)` temiz metinde **`%95,77`** (yalnız **`%0,16`** temiz kök bozma) korurken `%100 ASCII` gürültüde **`%93,16`** (diyakritikli kelimelerde `%90,36`, $k \ge 7$ kelimelerde **`%85,19`**) doğruluğa ulaşır ve `"yeni urun fiyatlari"` → `["yeni", "ürün", "fiyat"]`, `"kitabini"` → `kitap`, `"gözluk"` → `gözlük` gibi kısa ve eş sesli ASCII biçimlerini de doğru çözer. Karşıt tabanlar:
  - `Zemberek 0.18.0 + GPA Deasciifier`: temiz `%91,68` (`%1,02` kök bozma) → `%100 ASCII` `%91,64` ($k \ge 7$: `%77,78`).
  - `akana-core 0.11 + Deasciifier`: temiz `%92,76` → `%100 ASCII` `%91,20` ($k \ge 7$: `%57,04`).
  - `Zemberek 0.18.0 ignoreDiacritics`: temiz `%90,95` (temiz diyakritikli `15.230` kelimenin `462`'sini / **`%3,033`'ünü** bozar: örn. `üç → uç`, `iş → is`) → `%100 ASCII` `%89,53` ($k \ge 7$: `%77,78`).
  - Esneklik olmadan standart çözümleme (`%100 ASCII`): `kokek` `%51,63`, `Zemberek 0.18.0` `%50,37`.
- **Zorlu $k \ge 7$ belirsizlik dilimi (`TrMorphTester 163k`, $k \ge 7$ olan `39.325` kelime; ort. $k = 7,99$):** `kokek (+esnek)` **`%100,0` aday kapsamı ve `%98,24` ASCII kök kurtarma** başarımını kelime başına **`33,4 µs`** (`kok_esnek`: `33,41 µs`, `cozumle_ascii`: `21,31 µs`) maliyetle verirken, 64 adayla sınırlandırılmış `akana 0.11 + Deasciifier` doğruluğu **`%51,42`**'ye ($k \ge 10$'da `%13,36`'ya) düşer ve **`475,8 µs`** (`475,81 µs`) sürer (`Zemberek 0.18.0 ignoreDiacritics`: `37,10 / 45,01 µs`, fakat temiz metinde `%3,033` bozma).

### UD 2.18 Tam Test Kümeleri ve Sinirsel Sistemlerle (`Stanza`, `Trankit`) Kıyas

`data/lemma.bin` (~1,66 MB, CC BY-SA 4.0) ve `data/upos.bin` (~1,49 MB, CC BY-SA 4.0) **yalnız `BOUN`, `Kenet` ve `Penn`** eğitim/geliştirme bölümlerinde eğitilmiştir (`IMST` ve `handtagged` kesin `assert!` kilidiyle dışarıda tutulur; **`UD_Turkish-IMST` tamamen alan-dışıdır**). Tam `UD 2.18` test kümelerinde (`4.646` cümle, `40.738` lemma, `49.637` UPOS tokenı; `i5-11400H` `taskset -c 5` ve `RTX 3050` GPU):

| Sistem | Ortam / Küme | Lemma (4-küme mikro) | IMST Lemma *(kokek için alan-dışı)* | UPOS (4-küme mikro) | IMST UPOS | Hız (tok/sn) | Hızlanma (`kokek`) | Bellek (RSS) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| **kokek (`cumle_tam`, temiz)** | 1-CPU (`i5-11400H`) | **%93,90** *(makro %94,08)* | **%95,12** | **%91,36** *(makro %91,33)* | %90,09 | **92.589** | referans | **81,7 MB** |
| **kokek (`cumle_tam +esnek`, temiz)** | 1-CPU (`i5-11400H`) | %93,70 | %95,00 | %91,27 | %90,00 | 84.103 | referans | 81,9 MB |
| **kokek (`cumle_tam +esnek`, %100 ASCII)** | 1-CPU (`i5-11400H`) | **%91,34** | **%92,58** | **%90,90** | %89,60 | **47.552** | `110,1×` vs Stanza CPU | **79,5 MB** |
| `Stanza 1.15.0` (`imst` modeli) | 1-CPU (`i5-11400H`) | %89,54 | %93,28 | %87,91 | %93,15 | 432,0 | **`214,3×`** *(esnek: `194,7×`)* | 2.321,8 MB |
| `Stanza 1.15.0` (`imst` modeli, temiz / ASCII) | RTX 3050 GPU | %89,54 / %58,57 | %93,28 / %60,60 | %87,91 / %85,05 | %93,15 / %89,09 | 4.018,3 / 3.335,1 | **`23,0×`** *(esnek: `20,9×`)* | 1.720,7 MB |
| `Trankit 1.1` (`turkish` IMST, XLM-R, temiz / ASCII) | RTX 3050 GPU | %80,25 / %49,22 | %90,87 / %52,96 | %86,27 / %82,97 | **%94,35** / %88,10 | 4.275,1 / 4.005,7 | **`21,7×`** *(esnek: `19,7×`)* | 2.545,9 MB |
| `Trankit 1.1` (`turkish` IMST, yalnız IMST) | 1-CPU (`i5-11400H`) | — | %90,87 *(BOUN/Kenet/Penn yok)* | — | **%94,36** | 150,0 | **`656,5×`** *(IMST: 98.471 / 150)* | 2.626,2 MB |

- **Kural ve kütüphane tabanlı rakiplerle `UD 2.18` tam Lemma kıyası (`40.738` token; BOUN / IMST / Kenet / Penn):**
  - **kokek (`lemma`, `data/lemma.bin`):** `%93,91` / **`%95,12`** / `%93,15` / `%94,13` (mikro **`%93,90`** / makro **`%94,08`**)
  - `akana-core 0.11`: `%91,22` / `%93,58` / `%90,34` / `%91,68` (`%91,44` / `%91,71`)
  - `Zemberek 0.18.0`: `%91,48` / `%93,77` / `%90,48` / `%88,61` (`%90,98` / `%91,09`)
  - `kokek (derin kök, TrMor modeli)`: `%92,14` / `%93,65` / `%89,54` / `%88,41` (`%90,73` / `%90,94`)
  - `Zemberek 0.17.1`: `%91,92` / `%93,10` / `%89,84` / `%88,05` (`%90,61` / `%90,73`)
  (Fark `tarafından`/`içinde` vs `taraf`/`iç` lemma uzlaşımından doğar; bağımsız `IMST` kümesinde `kokek lemma` %95,12 vs `Zemberek 0.18.0` %93,77 ve `akana-core 0.11` %93,58, $p < 0,001$.)
- Tavan: TrMor testinde doğru kök adaylar arasında %97,09; kalan fark çoğunlukla Oflazer ve Zemberek kök adlandırma uzlaşımıdır (Oflazer `uygulama`, `yönetici`; Zemberek `uygula`, `yönet`).
- Snowball kök kesicidir, lemma üretmez (aramadaki kıyas için bkz. Dışsal Değerlendirme ve Tantivy).

## Bölütleme

`python3 kiyas/bolut_olc.py veri/ud/<ad>-test.conllu` (önce `cargo build --release --example bolut`):
UD 2.18 tam test bölümlerinde kelime sınırı ve cümle sonu F1.

| F1 (Kelime / Cümle) | BOUN | IMST | Kenet | Penn |
|---|---:|---:|---:|---:|
| **kokek** | **%98,96 / %92,96** | **%99,41 / %98,55** | **%100,00 / %97,28** | **%98,21 / %90,61** |
| Zemberek 0.18.0 | %98,94 / %90,98 | %99,32 / %96,82 | %100,00 / %97,10 | %97,89 / %90,60 |
| Zemberek 0.17.1 | %98,94 / %90,82 | %99,32 / %97,04 | %100,00 / %97,10 | %97,95 / %90,42 |
| akana-core 0.11 | %98,38 / %89,51 | %97,07 / %96,01 | %100,00 / %97,10 | %97,14 / %88,23 |

Kısaltma listesi Zemberek'in TDK kısaltmalarından alınmıştır; küçük harfle gerçek Türkçe kelime ya da emir fiiliyle çakışan kısaltmalar (`bul.`, `öl.`, `kim.`) cümle sonunda yanlış birleştirme yapmaz, noktalı kısaltma + kesme + ek biçimleri (`Co.'nun`, `Prof.'un`, `T.C.'nin`, `5.'si`) tek parça olarak korunur. Kurallar yazılırken UD test bölümlerindeki tireli ve kurumsal örneklere bakıldığı için `kokek` bu tabloda küçük bir kural avantajına sahiptir.

## Dışsal Değerlendirme: BM25 Bilgi Erişimi, Hibrit Erişim (RAG) ve Metin Sınıflandırma

### 1. BM25 Bilgi Erişimi (3 Veri Seti / 3.132 Sorgu: `TQuAD-2`, `SciFact-TR`, `NFCorpus-TR`)

Üç bağımsız Türkçe veri setinde (`11.321` belge, toplam `3.132` sorgu: `TQuAD-2` `2.509` sorgu / `2.505` belge, `SciFact-TR` `300` sorgu / `5.183` belge, `NFCorpus-TR` `323` sorgu / `3.633` tıbbi-bilimsel belge; küçük `trmteb/tquad` kümesi `888` tekil sorusunun tamamı `TQuAD-2`'de yer aldığından çift sayımı önlemek için çıkarılmıştır) `nDCG@10` sonuçları — hem temiz Türkçe sorgularda hem İngilizce klavyeyle (`%100 ASCII`) yazılmış sorgularda:

| Yöntem | TQuAD-2 (temiz / ASCII) | SciFact-TR (temiz / ASCII) | NFCorpus-TR (temiz / ASCII) | 3-Küme Makro (temiz / ASCII) | 3.132-Sorgu Mikro (temiz / ASCII) |
|---|---:|---:|---:|---:|---:|
| `Prefix-5 + ASCII-Katlama` | 87,12 / **87,12** | **62,21** / **62,21** | 25,96 / 25,96 | **58,43** / **58,43** | 78,42 / **78,42** |
| `Prefix-5 (F5)` | 87,28 / 75,21 | 62,04 / 55,45 | 25,81 / 21,91 | 58,38 / 50,86 | 78,52 / 67,82 |
| **kokek Derin Kök + ASCII-Katlama** | 87,85 / 78,95 | 60,66 / 56,10 | 25,88 / 22,90 | 58,13 / 52,65 | 78,85 / 70,98 |
| **kokek Derin Kök** *(standart)* | 87,91 / 68,73 | 60,46 / 50,48 | 25,74 / 19,77 | 58,04 / 46,33 | 78,87 / 61,93 |
| **kokek Derin Kök** *(`+esnek`)* | 87,47 / 85,82 | 60,58 / 59,33 | 25,26 / 24,89 | 57,77 / 56,68 | 78,48 / 77,00 |
| **kokek İki Aşamalı Tüm Kökler** *(standart)* | 87,93 / 68,80 | 60,26 / 50,65 | 25,68 / 19,69 | 57,96 / 46,38 | 78,86 / 62,00 |
| **kokek İki Aşamalı** *(`+esnek`)* | 87,47 / 85,92 | 60,42 / 59,17 | 25,21 / 24,84 | 57,70 / 56,64 | 78,46 / 77,06 |
| **kokek Yapım-Koruyan Gövde** *(standart)* | **88,01** / 68,74 | 59,80 / 50,07 | 25,81 / 19,45 | 57,87 / 46,09 | **78,89** / 61,87 |
| **kokek Yapım-Koruyan Gövde** *(`+esnek`)* | 87,59 / 86,00 | 60,09 / 58,44 | 25,34 / 24,98 | 57,67 / 56,47 | 78,53 / 77,07 |
| **kokek UD Lemma** *(std temiz / `+esnek` ASCII)* | 87,76 / 85,63 | 59,99 / 58,09 | 25,31 / 24,53 | 57,69 / 56,08 | 78,66 / 76,69 |
| `Zemberek 0.18.0` (Kök) | 87,66 / 68,52 | 60,05 / 49,48 | **26,27** / 19,89 | 57,99 / 45,96 | 78,68 / 61,68 |
| `Zemberek 0.18.0` `ignoreDiac sym` | 87,17 / 85,80 | 60,55 / 59,87 | 26,21 / **26,13** | 57,98 / 57,27 | 78,33 / 77,16 |
| `akana 0.11.0` *(std temiz / `+Deasciifier` ASCII)* | 87,43 / 86,06 | 60,44 / 59,26 | 25,23 / 24,32 | 57,70 / 56,55 | 78,43 / 77,13 |
| `BPE Alt-kelime (16k)` | 86,49 / 64,11 | 61,61 / 46,91 | 23,36 / 17,52 | 57,15 / 42,85 | 77,60 / 57,66 |
| `TurkishStemmer 1.3` | 86,50 / 66,90 | 58,39 / 48,66 | 25,20 / 19,24 | 56,70 / 44,93 | 77,49 / 60,24 |
| `Snowball Stemmer 3.1` | 86,26 / 69,54 | 58,84 / 49,92 | 24,36 / 19,19 | 56,49 / 46,22 | 77,25 / 62,47 |
| Ham Yüzey + ASCII-Katlama (`Surface + Fold`) | 81,22 / 81,22 | 53,52 / 53,52 | 21,78 / 21,78 | 52,17 / 52,17 | 72,44 / 72,44 |
| Ham Yüzey (`Surface`, ek kesmesiz) | 81,29 / 63,93 | 53,00 / 44,22 | 21,47 / 17,74 | 51,92 / 41,96 | 72,41 / 57,28 |

- **Temiz ve `%100 ASCII` özeti (abartısız tablo):** Temiz sorgularda (`3.132` sorgu) üst sıradaki sistemler istatistiksel olarak birbirinden ayrışmaz ($p_{\mathrm{Holm}} \ge 0,83$): ağırlıksız 3-küme makro ortalamada **`Prefix-5 + ASCII-Katlama`** (`58,43`) ve `Prefix-5` (`58,38`) yabancı/tıbbi ödünç terim ağırlıklı `SciFact-TR` (`62,21`) ve `NFCorpus-TR` (`25,96`) sayesinde önde yer alırken, **`3.132` sorguluk mikro ortalamada** `kokek Yapım-Koruyan Gövde` (**`78,89`**, `TQuAD-2`'de `88,01`), `kokek Derin Kök` (`78,87`) ve `kokek İki Aşamalı` (`78,86`) sayısal olarak ilk sıradadır ve `BPE 16k` (`77,60`), `TurkishStemmer` (`77,49`), `Snowball` (`77,25`) ve `Ham Yüzey`'i (`72,41`) anlamlı biçimde geçer. `%100 ASCII` bozulmada kelime-torbası BM25 yanlış kök birleştirmeyi cezalandırmadığı için `Prefix-5 + ASCII-Katlama` (`58,43` makro / `78,42` mikro; `%43,03` eş-kök kümeleme çöküşü pahasına) anlamlı biçimde öndedir (`+1,36` mikro, $p_{\mathrm{Holm}} = 0,0022$); `kokek (+esnek)` ise gerçek sözlük kökü/gövdesi koruyarak **`56,47–56,68` makro / `77,00–77,07` mikro `nDCG@10`** (`%89,68–89,76` mikro `Recall@100`) kurtarır ve `akana + Deasciifier` (`56,55 / 77,13`) ile simetrik `Zemberek 0.18 ignoreDiac` (`57,27 / 77,16`) ile başa baş performans verir.

### 2. Hibrit Erişim / RAG (`multilingual-e5-small` + BM25 RRF, $k = 60$, 3 Veri Seti / 3.132 Sorgu)

Yoğun gömme (`intfloat/multilingual-e5-small`) ile seyrek BM25 hatlarının karşılıklı sıra birleştirme (`RRF`, $k = 60$) sonuçları (`3.132` sorgu):

| Hibrit Hat | 3-Küme Makro nDCG@10 (temiz / %100 ASCII) | 3.132-Sorgu Mikro nDCG@10 (temiz / %100 ASCII) | 3.132-Sorgu Mikro Recall@100 (temiz / %100 ASCII) |
|---|---:|---:|---:|
| Yalnız Yoğun (`multilingual-e5-small`) | 55,74 / 47,19 | 73,48 / 64,10 | 88,93 / 85,66 |
| RRF (`e5-small` + `Prefix-5 + ASCII-Katlama`) | **61,63** / **57,64** | **79,29** / **75,35** | **91,57** / **91,24** |
| RRF (`e5-small` + `kokek Gövde +esnek`) | 60,68 / 56,90 | 78,98 / 74,89 | 91,44 / 91,16 |
| RRF (`e5-small` + `akana + Deasciifier`) | 60,61 / 56,90 | 78,96 / 74,87 | 91,49 / 91,15 |
| RRF (`e5-small` + `Zemberek 0.18 ignoreDiac sym`) | 60,52 / 56,86 | 78,83 / 74,74 | 91,43 / 91,12 |
| RRF (`e5-small` + `kokek Kök +esnek`) | 60,43 / 56,75 | 78,80 / 74,66 | 91,45 / 91,16 |
| RRF (`e5-small` + `Ham Yüzey + ASCII-Katlama`) | 59,51 / 55,95 | 77,69 / 74,42 | 91,08 / 90,57 |
| RRF (`e5-small` + `Snowball 3.1`) | 60,81 / 52,54 | 79,01 / 69,60 | 91,31 / 89,65 |
| RRF (`e5-small` + `Zemberek 0.18 Kök`) | 60,44 / 51,23 | 78,91 / 68,61 | 91,43 / 89,54 |
| RRF (`e5-small` + `Ham Yüzey`) | 59,36 / 51,05 | 77,65 / 67,95 | 91,05 / 89,28 |

`%100 ASCII` sorgularda tek başına `multilingual-e5-small` `55,74 / 73,48`'den `47,19` makro / `64,10` mikro `nDCG@10`'a (`%85,66` `Recall@100`) düşer; standart `Ham Yüzey`, `Zemberek 0.18 Kök` veya `Snowball` ile RRF birleşimi mikro `nDCG@10`'u `67,95–69,60` bandında bırakır. Diyakritik katlayan herhangi bir seyrek BM25 bileşeni bu kaybın büyük bölümünü geri kazanır: `RRF + kokek Gövde +esnek` **`56,90` makro / `74,89` mikro `nDCG@10`** (`+9,71` makro / `+10,79` mikro, $p_{\mathrm{Holm}} = 8{,}0 \times 10^{-4}$; `%91,16` `Recall@100`) üretirken yalın `RRF + Ham Yüzey + ASCII-Katlama` da `55,95 / 74,42` (`%90,57` `Recall@100`) düzeyine ulaşır ve `nDCG@10`'da `kokek (+esnek)` ile aralarındaki fark istatistiksel olarak anlamlı değildir (`+0,47` mikro, $p_{\mathrm{Holm}} = 0,44$). Sayısal olarak en yüksek skor `RRF + Prefix-5 + ASCII-Katlama` hattındadır (`57,64 / 75,35`; `Gövde +esnek`'e karşı `+0,46` mikro fark anlamsızdır, $p_{\mathrm{Holm}} = 0,23$). Dolayısıyla hibrit erişimde `kokek`'in katkısı tek başına `nDCG@10` üstünlüğü değil, dış deasciifier gerektirmeden katlama/deasciifier hatlarıyla eşdeğer erişim kalitesi ve okunabilir, eş-kök tutarlı indeks terimleridir.

### 3. Metin Sınıflandırma ve Heaps Yasası (`TTC-4900` 5-Tohum × 5-Katlı CV ve `TR-NewsCat`)

`TTC-4900` (`4.900` Türkçe haber, 7 sınıf, `1,33M` token) üzerinde sözlük sıkıştırma (Heaps yasası $V = K \cdot N^\beta$), **5 tohum × 5-katlı çapraz doğrulama** ($n = 25$ koşu; temiz eğitimden temiz ve `%100 ASCII` gürültülü teste `4-model ortalaması` [MNB, LR, LinearSVM, χ²+MLP] ve `LinearSVM`) ile `TR-NewsCat` (`750/250`, 5 sınıf):

| Yöntem | $V$ (küçülme) | Test OOV | Heaps $\beta$ | `TTC-4900` 5×5 CV 4-Model (temiz → %100 ASCII) | `TTC-4900` 5×5 CV `LinearSVM` (temiz → %100 ASCII) | `TR-NewsCat` 4-Model (temiz → ASCII) |
|---|---:|---:|---:|---:|---:|---:|
| **kokek Derin Kök** *(std / `+esnek`)* | 30.790 (-%71,41) | %1,78 | 0,5357 | %91,32 / `%91,29 → %91,07` | **%92,05** / `%92,03 → %91,85` | %94,61 → %94,01 |
| **kokek Yapım-Koruyan Gövde** *(std / `+esnek`)* | 34.676 (-%67,80) | %1,95 | 0,5465 | %91,29 / `%91,27 → %91,05` | %91,94 / `%91,95 → %91,69` | %95,11 → %94,71 |
| **kokek UD Lemma** *(std / `+esnek`)* | 35.451 (-%67,09) | %1,98 | 0,5481 | %91,25 / `%91,22 → %91,09` | %91,96 / `%91,99 → %91,78` | %94,81 / %94,71 → %94,81 |
| `Prefix-5 + ASCII-Katlama` | **27.055 (-%74,88)** | **%1,25** | **0,4826** | %91,20 → **%91,20** | %91,88 → **%91,88** | — |
| `Prefix-5 (F5)` | 28.696 (-%73,36) | %1,37 | 0,4907 | %91,25 → %89,80 | %91,89 → %90,60 | — |
| `akana 0.11.0` *(std / `+Deasciifier`)* | 31.372 (-%70,87) | %1,81 | 0,5336 | %91,27 / `%91,24 → %90,99` | **%92,05** / `%91,99 → %91,80` | %95,11 → %95,11 |
| `Zemberek 0.18.0` (Kök / `+Deasciifier`) | 34.751 (-%67,74) | %2,03 | 0,5535 | %91,03 / `%91,02 → %90,97` | %91,79 / `%91,76 → %91,72` | %94,91 / `%94,80 → %94,90` |
| `Zemberek 0.18.0` `ignoreDiac sym` | 32.945 (-%69,41)* | %1,90* | 0,5429* | %91,05 → %90,59 | %91,84 → %91,40 | — |
| `Zemberek 0.18.0` (Gövde / `+Deasciifier`) | 52.279 (-%51,46) | %2,76 | 0,5891 | %91,00 / `%90,96 → %90,92` | %91,68 / `%91,69 → %91,65` | **%95,21** → **%95,21** |
| `Zemberek 0.17.1` (Kök) | 34.804 (-%67,69) | %2,02 | 0,5554 | %91,06 → %88,52 | %91,80 → %89,30 | %94,20 → %92,09 |
| `TurkishStemmer 1.3` | 48.946 (-%54,56) | %2,44 | 0,5694 | %91,24 → %89,30 | %91,88 → %90,08 | %94,71 → %92,92 |
| `Snowball Stemmer 3.1` | 50.886 (-%52,75) | %2,53 | 0,5768 | **%91,37** → %89,63 | %91,90 → %90,36 | %94,81 → %93,21 |
| `BPE Alt-kelime (16k)` | 14.867 (-%86,20) | %0,01 | 0,2802 | %91,06 → %85,07 | %91,73 → %85,41 | %94,91 → %89,01 |
| Ham Yüzey (`+ASCII-Katlama`) | 107.705 (105.304) | %5,22 | 0,6670 | %91,06 → %89,13 (%91,06) | %91,77 → %89,80 (%91,76) | %94,12 → %91,40 |

\* `Zemberek 0.18.0 ignoreDiacritics` taban satırı sözlük/Heaps istatistikleri `ek_tabanlar` `zemberek_018_ignore_diac_kok` ($V = 32.945$, $\beta = 0,5429$) içindir; `TTC-4900` 5×5 CV'de morfolojik araçlar içinde en küçük sözlüğü (`30.790`, `-%71,41`) ve `LinearSVM` birinciliğini (`%92,05`, `+esnek` ile `%92,03 → %91,85`) `kokek Derin Kök` ve `akana` paylaşır (`%100 ASCII`'de `BPE` `-5,99` puan kaybederken `kokek +esnek` yalnız `0,13–0,22` puan düşer).

## Python

```bash
maturin build --release --manifest-path python/Cargo.toml -o target/wheels
```

```python
from kokek import Analyzer, fallback_root

a = Analyzer(dictionary="Trendyol [P:Prop]\nTogg [P:Prop]\nfintek")

# Derin kök (`root`) ve yapım-koruyan gövde (`stem`) ayrımı + ASCII hoşgörüsü:
assert a.root("kulakligim", flexible=True) == "kulak"
assert a.stem("kulakligim", flexible=True) == "kulaklık"
assert a.search_stems("Gözlükçüler kulaklığımı onardı.") == ["gözlükçü", "kulaklık", "onar"]
assert fallback_root("Dockerdan") == "docker"

# GIL bırakan toplu BM25/RAG dizinleme (terim sıklığını ve sırasını korur):
docs = ["Parlak ışıktan gözlerimiz kamaştı.", "Yeni gözlükçü kulaklığımı onardı."]
stem_batches = a.search_stems_batch(docs)
```

API, arama/RAG örnekleri (`bm25s`, `rank-bm25`, `SQLite FTS5`) ve eksiksiz **İngilizce ↔ Türkçe takma ad tablosu** (`Analyzer` ↔ `Cozumleyici`, `analyze_text` ↔ `metin`, `root` ↔ `kok`, `stem` ↔ `govde`, `search_roots_batch` ↔ `arama_kokleri_toplu`, `search_stems_batch` ↔ `arama_govdeleri_toplu`) için bkz. [python/README.md](python/README.md). Tekerlek PEP 561 tip bildirimlerini (`__init__.pyi`, `py.typed`), `O(1)` ek bellekli karakter konumlarını (`text[tok.start:tok.end] == tok.text`) ve CC BY-SA 4.0 lisanslı `lemma.bin`/`upos.bin` ağırlıklarını (`NOTICE`) içerir.
Tek çekirdek Python hızı (`TrMor2018 <DOC>`, `i5-11400H` `taskset -c 5`): `search_roots_batch` **`195.744` token/sn**, `search_stems_batch` **`196.077` token/sn**, `search_roots` **`159.461` token/sn**, tam UD+UPOS `analyze_text` **`94.497` token/sn**, tek kelime `analyze` **`79.350` kelime/sn** (toplu `82.873` kel/sn, `106,8 ms` yükleme; `akana 0.11.0`: `57.015` kel/sn, `85.363` cümle token/sn, `60,4 ms`).

## Tarayıcı ve Node.js (WASM)

Canlı tarayıcı laboratuvarı: **[https://fatihaydost.github.io/kokek/](https://fatihaydost.github.io/kokek/)** (veya yerelde çalıştırmak için):

```bash
./tools/wasm.sh
python3 -m http.server -d demo 8080
```

```js
import { load } from "./wasm/kokek.js"; // Türkçe takma ad: `yukle`

const a = await load(undefined, {
  dictionary: "Trendyol [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]",
});
console.log(a.analyzeText("Ogrencilerimiz kitabini isikta okudu.", { flexible: true }));
console.log(a.searchRoots("yeni urun fiyatlari", { flexible: true })); // -> ["yeni", "ürün", "fiyat"]
console.log(a.searchRoots("Kitap aldı, kitabı okudu."));     // -> ["kitap", "al", "kitap", "oku"]
console.log(a.searchStems("Gözlükçüler kulaklığımı onardı.")); // -> ["gözlükçü", "kulaklık", "onar"]
console.log(a.root("kulakligim", { flexible: true }));       // -> "kulak"
console.log(a.stem("kulakligim", { flexible: true }));       // -> "kulaklık"
```

`kokek-wasm` (`wasm/`, birincil İngilizce API + %100 uyumlu Türkçe takma adlar ve `MiniSearch` / `Orama` / `FlexSearch` kancaları için bkz. [wasm/README.md](wasm/README.md)), `default-features = false` ile derlenerek UD modellerini dışarıda bırakır ve `wasm-bindgen` kullanmadan düz C ABI ile sıfır bağımlılıklı ES modül sarmalayıcısı (`wasm/kokek.js`, `wasm/kokek.d.ts`, `wasm/package.json` — %100 `MIT OR Apache-2.0`; `demo/kokek_wasm.wasm`: **3.659.177 bayt / ~3,49 MB**, **`gzip -9`: 2.492.186 bayt / ~2,38 MB**) sunar: `ayir(n)` ile ayrılan UTF-8 belleği `kokek_metin` / `kokek_metin_esnek` (tek geçişli cümle/parça bölütleme, kesin Viterbi `secim`, her adayda `kok` + `govde` + `son_tur`), `kokek_cozumle` / `kokek_cozumle_ascii`, `kokek_kok` / `kokek_kok_esnek` ve `kokek_govde` / `kokek_govde_esnek` (JSON ayrıştırmasız ham UTF-8 tek-terim kök/gövde) ya da `kokek_sozluk_ekle` / `kokek_sozluk_sifirla` ile işler, çıktının uzunluğunu `sonuc_uzunluk()` ile verir ve girdi belleğini `birak(ptr, len)` ile serbest bırakır.

## UPOS

Tam UD 2.18 test bölümlerinde (`49.637` MWT yüzey tokenı) güncel `data/upos.bin` (~1,49 MB, CC BY-SA 4.0) doğruluğu (sinirsel `Stanza 1.15.0` `%87,91` ve `Trankit 1.1` `%86,27` ile tam küme CPU/GPU kıyası için bkz. yukarıdaki **UD 2.18 Tam Test Kümeleri** tablosu):

| Ölçüt | BOUN | IMST (eğitimde yok) | Kenet | Penn | Ağırlıklı toplam |
|---|---:|---:|---:|---:|---:|
| **kokek (MWT yüzey tokenları, 49.637 token)** | **%89,80** | **%90,09** | **%91,86** | **%93,57** | **%91,36** |

Ortak ilk 300 cümlelik yardımcı örneklemde doğal UD etiketi üreten `kokek` ile yaklaşık tür eşlemeli morfolojik çözümleyicilerin (`deney1_morfoloji.json`, `12.296` token) kıyası (`Stanza 1.15.0` ve `Trankit 1.1` tam `49.637` tokenlık CPU/GPU kıyası yukarıdaki Tablo 4'tedir):

| Araç | BOUN | IMST *(eğitimde yok)* | Kenet | Penn | Token/sn |
|---|---:|---:|---:|---:|---:|
| **kokek** | **%89,78** | **%90,91** | **%91,58** | **%91,96** | `51.596–57.785` |
| `akana-core 0.11` *(yaklaşık tür eşlemesi)* | %78,65 | %81,10 | %83,00 | %78,54 | `72.514–79.915` |
| `Zemberek 0.17.1` *(yaklaşık tür eşlemesi)* | %79,02 | %80,25 | %82,46 | %76,43 | `8.561–8.858` |
| `Zemberek 0.18.0` *(yaklaşık tür eşlemesi)* | %77,80 | %80,10 | %81,54 | %77,06 | `17.262–22.546` |

- **Eğitim kapsamı belirleyicidir:** `kokek` BOUN, Kenet ve Penn'in eğitim/geliştirme bölümlerini gördü; `IMST` ve `handtagged` veriyi görmedi (`IMST` satırı tamamen bağımsızdır: MWT tam testte **%90,09**). `Stanza 1.15.0` ve `Trankit 1.1` `IMST` ile eğitilmiştir (`Trankit` `posdep` bağımlılık ayrıştırmayı da çalıştırır).
- `Zemberek` ve `akana-core` doğal UD etiketi üretmez; satırları kendi türlerinden yaklaşık eşlemedir (`SCONJ`, `SYM` ve çoğu `AUX` hiç üretilmez).
- `cumle_tam` içinde `Analiz::son_tur()` türemiş sözcük türü ve sözlük kök doğrulaması kullanıldığından seçilen okuma UPOS etiketiyle hizalanır (`"Önemli bir karar aldı."` → `önem+li`, `tur = Isim`, `son_tur = Sifat`, `govde = önemli`, `lemma = önemli`, `upos = ADJ`; `"Oda temizleşti."` → `temiz+leş+ti`, `tur = Sifat`, `son_tur = Fiil`, `govde = temizleş`, `lemma = temizleş`, `upos = VERB`).
