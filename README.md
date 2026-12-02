# kokek

> **English:** Zero-dependency Turkish morphological analyzer, text normalizer, deasciifier, contextual spellchecker, and disambiguator
> for Rust, CLI, Tantivy, Python, and WebAssembly — **[README.en.md](README.en.md)** · **Canlı Vitrin / Live Demo:** **[fatihaydost.github.io/kokek](https://fatihaydost.github.io/kokek/)**

Sıfır çalışma zamanı bağımlılıklı, sıfır kopyalı (`KKL1`/`KKM1`/`KKN1`) Türkçe morfolojik çözümleyici, çift yönlü üretici (`generate`/`attach`), tek geçişli bölütleyici, kesin Viterbi tabanlı bağlamsal belirsizlik giderici ve `v0.5` metin normalleştirme / deasciifier / bağlamsal yazım denetimi motoru (Rust, CLI, Tantivy, Python, WASM). Kelimeyi hem en derin sözlük köküne hem de son yapım ekini koruyan gövdesine ayırır:

```text
kitaplarımızdan → kitap+lar+ımız+dan   (kök: kitap · gövde: kitap · A3pl, P1pl, Abl)
kulaklığım      → kulak+lığ+ım         (kök: kulak · gövde: kulaklık · P1sg)
Kitapları       → kitap+lar+ı          (cümlede: "Kitapları okuyamadım." → A3pl, Acc)
```

Hedef: Zemberek 0.17.1 morfotaktiğiyle %100 uyumlu aday üretimi, sızıntısız belge bölmesinde ölçülmüş kesin Viterbi bağlamsal seçimi, tarayıcıda (WASM) sunucusuz çalışma ve Türkçe tam metin arama / RAG hatları için hem **derin kök (`root` / `kok`)** hem **yapım-koruyan gövde (`stem` / `govde`)** desteği.

**Mimari ve belgeler:** [ARCHITECTURE.md](ARCHITECTURE.md) · [GLOSSARY.md](GLOSSARY.md) · [docs/V03_BENCHMARKS.md](docs/V03_BENCHMARKS.md) · [docs/specs/](docs/specs/) · [docs/LRE_V03_NOTES.md](docs/LRE_V03_NOTES.md)

## Özellikler ve v0.3 Mimarisi

Zemberek 0.17.1'in isim, sıfat, zamir, fiil ve kapalı sınıf morfotaktiğinin sıfır bağımlılıklı, `#![forbid(unsafe_code)]` korumalı aktarımı:

- **Sıfır kopyalı ikili motor (`KKL1` + `KKM1`, `Clone + Send + Sync`):** `kokek-core` çalışma zamanında sıfır dış kasa bağımlılığı taşır ve üretim yolunda `.unwrap()` / `.expect()` kullanmaz. Önceden derlenmiş `crates/kokek-core/data/lexicon.kkl1` ve `i16` nicelemeli `crates/kokek-{core,ud-data}/data/*.kkm1` tabloları (eski `f32` `.bin` ağırlıklarına karşı `0,0000` puan sapmayla) sayesinde v0.3 taban ölçümünde soğuk `Analyzer::new()` **`0,60–0,63 ms` / `3,48–3,61 MB` VmHWM** (`~174–181×` hızlanma, `~18×` düşük bellek), soğuk türemiş `stem("okuyucular")` **`0,8 µs` / `4,69 MB`**, tam soğuk UD zinciri (`--features ud`) **`1,13–1,33 ms` / `8,72–8,82 MB`** değerlerine iner; ayrıntılar [docs/V03_BENCHMARKS.md](docs/V03_BENCHMARKS.md) belgesindedir.
- **İsim, sıfat, zamir ve fiil morfotaktiği (statik CSR otomat):** çoğul, iyelik, hâl, `-ki`, zamirler (`PronounMask(u64)`), bileşik isim, örtük çoğul, `su`/`akarsu`, çatı, olumsuzluk, yeterlik/tezlik/sürerlik, zaman, kip, kişi ve ek-fiil (`okuyamadım`, `okutturdu`, `evdeydim`, `kitaplarımızdandır`, `değilim`).
- **Yapım-koruyan gövde (`Analysis::stem`) ve türemiş sözcük türü (`Analysis::derived_pos`):** `stem()` yapım eklerini koruyup yalnız çekim eklerini soyar (`kulaklığım → kulaklık`, `gözlükçüler → gözlükçü`, `okuyucular → okuyucu`, `önemlidir → önemli`), `root` en derin sözlük köküne (`kulak`, `gözlük`, `oku`, `önem`) iner, `derived_pos()` tüm yapım zincirini izleyerek türemiş son türü (`önem+li`: `Noun → Adjective`) hesaplar.
- **Çift yönlü üretim (`generate`) ve akıllı ek bağlayıcı (`attach`):** Aynı CSR otomatı ve ses uyumu motoruyla kökten biçim üretir (`generate("kitap", Pos::Noun, &[A3pl, P1pl, Abl])` → `"kitaplarımızdan"`, `generate("git", Pos::Verb, &[Prog1, A1sg])` → `"gidiyorum"`). `attach()` ise rakamlara (`1923'te`, `5.'si`), kısaltmalara (`TBMM'ye`, `T.C.'nin`), özel adlara (`Tokat'a`, `İkbal'e`), cins isimlere (`saatte`, `kalbi`, `anasınıfında`) ve sözlük dışı terimlere (`finteği`) TDK kesme kurallarıyla (`ApostrophePolicy`) ek bağlar.
- **Dil yardımcıları ve ağırlıksız UD v2 `UdFeats`:** Sıfır kopyalı heceleme (`syllabify`, `syllabify_strict`), iki katmanlı bileşik kelime ayırma (`split_compound`: `"zeytinyağından"` → `["zeytin", "yağ"]`), tam metin diyakritik onarımı (`restore_diacritics`) ve model ağırlığı gerektirmeyen deterministik UD v2 morfolojik özellik yansıtması (`Analysis::to_ud_feats()` → `Case=Abl|Number=Plur|...`, saf `MIT OR Apache-2.0`).
- **Kesme işareti, kısaltma ve rakamlı sözcükler:** `Ankara'ya`, `ABD'ye`, `T.C.'nin`, `Co.'nun`, `1923'te`, `5.`, `5.'si`, `3,5'i`, `%50'si`, şapka kuralı (#111, `hâlâ` ≠ `hal+a`).
- **Klavye / ASCII hoşgörüsü (`AnalysisMode::Flexible`):** Türkçe harflerin ASCII karşılıklarıyla yazıldığı girdileri (`"yeni urun fiyatlari"` → `["yeni", "ürün", "fiyat"]`, `"kitabini"` → `kitap+ı+nı`, `"gözluk"` → `gözlük`, `"isiktan"` → `ışık+tan`, `"kulakligim"` → kök `kulak` / gövde `kulaklık`, `"gonlumuzden"` → `gönül+ümüz+den`) $2^k$ dallanma yapmadan ses uyumu doğrulamasıyla çözümler (`TrMor2018 <DOC>` `%100 ASCII`'de **`%93,16`**, `TrMorphTester k ≥ 7` zorlu kelimelerde **`%98,24`** @ `33,4 µs`).
- **Çalışma zamanı katmanlı sözlük (`OverlayLexicon`) ve yapılandırılabilir önbellek:** `add_dictionary` / `AnalyzerBuilder` Zemberek `.dict` satırlarını (`"Trendyol [P:Prop]"`, `"Togg [P:Prop]"`, `"fintek"`, `"logla [P:Verb]"`) işlem bütünlüğüyle (`Result<usize, KokekError>`) çalışma zamanında ekler; `reset_dictionary()` katmanı `O(1)` sürede sıfırlar. `CacheConfig` (`Disabled`, `ThreadLocal`, `Bounded`) bellek bütçesini denetler.
- **Tek geçişli bölütleme (`tokenize`, `sentences`, `sentence_spans`):** kısaltma çakışmaları (`Dr.`, `Prof.`, `bul.`), URL, e-posta, etiket ve sayı biçimlerini koruyarak metni tek geçişte bayt konumlu cümle ve parçalara ayırır (soğuk `sentences()` **`8,1 µs`**).
- **Kesin Viterbi bağlamsal seçimi ve isteğe bağlı `ud` özelliği:** Varsayılan derleme (`default = []`) saf **`MIT OR Apache-2.0`** lisanslıdır (`lexicon.kkl1` + `secim.kkm1` + `to_ud_feats`); CC BY-SA 4.0 lisanslı `lemma.kkm1` ve `upos.kkm1` ağırlıkları yalnız `features = ["ud"]` açıldığında derlenir (`disambiguate_lemma`, `disambiguate_upos`, `disambiguate_full`). İsteğe bağlı `serde` ve `rayon` özellikleri de sunulur.
- **İngilizce birincil API + Türkçe uyumluluk:** Rust çekirdeğinde (`kokek::*`) ve `kokek-tantivy`'de birincil API İngilizcedir; sıfır ek yükle Türkçe takma adlar `kokek::tr` ve `kokek_tantivy::tr` modüllerinde yer alır.
- **Bağlamalar ve canlı vitrin:**
  - **Tantivy (`tantivy/`):** İngilizce birincil API (`register`, `register_stem`, `register_two_stage`, `query_parser_flexible`, `TokenizerMode`) ve `kokek_tantivy::tr` Türkçe takma adlarıyla derin kök ve yapım-koruyan gövde indeksleme/sorgulama (`MIT OR Apache-2.0`).
  - **Python (`python/`):** PyO3 (`abi3`, Python ≥ 3.10), GIL bırakan toplu API, PEP 561 `.pyi` tip bildirimleri, v0.3 yöntemleri (`generate`, `attach`, `syllabify`, `split_compound`, `restore_diacritics`, `ud_feats`), Türkçe takma adlar ve tek satırlık **`kokek.compat`** geçiş bağdaştırıcıları (`zeyrek` ve `TurkishStemmer`).
  - **WASM ve Tarayıcı (`wasm/`, `demo/`):** `wasm-bindgen` kullanmayan yalın C ABI + sıfır bağımlılıklı ES/TS modülü (`wasm/kokek.js`, `wasm/kokek.d.ts`, `MIT OR Apache-2.0`; v0.5 tam ikili **`3.930.098` B / `gzip -9`: `2.288.426` B**, slim **`2.293.670` B / `gzip -9`: `1.158.555` B**; tarihsel v0.3 S7 tabanı `3.604.793` B / `2.133.984` B gz9, Node.js soğuk `load()` **`9,62 ms`**, ilk `analyzeText()` **`2,45 ms`**, `resetDictionary()` **`0,032 ms`**), [canlı laboratuvar vitrini](https://fatihaydost.github.io/kokek/) (`demo/index.html`).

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

`0.5.0` sürümünde varsayılan kurulum (`default = []`) saf **`MIT OR Apache-2.0`** lisanslıdır (`lexicon.kkl1`, `secim.kkm1` ve kural tabanlı `to_ud_feats`). İsteğe bağlı `norm` özelliği `kokek-norm` normalleştiriciyi (`MIT OR Apache-2.0`), `ud` özelliği ise ayrı **`kokek-ud-data`** (`CC BY-SA 4.0`) kasasındaki UD lemma/UPOS modellerini ekler:

```toml
[dependencies]
# Saf MIT OR Apache-2.0 (varsayılan: sıfır dış bağımlılık, CC BY-SA ağırlığı yok):
kokek = "0.5"

# Metin normalleştirme, deasciifier ve bağlamsal yazım denetimi (saf MIT OR Apache-2.0):
# kokek = { version = "0.5", features = ["norm"] }

# İsteğe bağlı: UD lemma + UPOS modelleri (kokek-ud-data, CC BY-SA 4.0), serde veya rayon:
# kokek = { version = "0.5", features = ["ud"] }
```

```rust
use kokek::{AnalysisMode, Analyzer, MorphemeId::*, Pos, SuffixSpec, syllabify};

let mut analyzer = Analyzer::new();
analyzer.add_dictionary("Togg [P:Prop]\nfintek\nlogla [P:Verb]")?;

for a in analyzer.analyze("kulaklığım") {
    println!(
        "{} | kök={} gövde={} ({:?} -> {:?}) | {}",
        a.segmentation(),
        a.root,
        a.stem(),
        a.pos,
        a.derived_pos(),
        a.to_ud_feats(),
    );
}
assert_eq!(analyzer.root("kulaklığım"), "kulak");
assert_eq!(analyzer.stem("kulaklığım"), "kulaklık");

// Kesin Viterbi + ASCII / İngilizce klavye hoşgörüsü:
let flex = analyzer.with_mode(AnalysisMode::Flexible);
let esnek = flex.disambiguate(&["Gozlukculer", "kulakligimi", "isikta", "onardi", "."]);
assert_eq!(esnek[0].as_ref().unwrap().root, "gözlük");
assert_eq!(esnek[0].as_ref().unwrap().stem(), "gözlükçü");
assert_eq!(flex.root("kitabini"), "kitap");
assert_eq!(flex.search_roots("yeni urun fiyatlari"), ["yeni", "ürün", "fiyat"]);

// Çift yönlü üretim (`generate`), akıllı ek bağlama (`attach`) ve dil yardımcıları:
assert_eq!(analyzer.generate("kitap", Pos::Noun, &[A3pl, P1pl, Abl])?, ["kitaplarımızdan"]);
assert_eq!(analyzer.attach("1923", &SuffixSpec::parse("da")?), "1923'te");
assert_eq!(analyzer.attach("TBMM", &SuffixSpec::parse("a")?), "TBMM'ye");
assert_eq!(syllabify("kitaplarımızdan"), ["ki", "tap", "la", "rı", "mız", "dan"]);
assert_eq!(analyzer.split_compound("zeytinyağından"), Some(vec!["zeytin".into(), "yağ".into()]));
assert_eq!(
    analyzer.restore_diacritics("Ogrencilerimiz sirketin e-postasina kisa yanit yazdi."),
    "Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı."
);
```

Eski Türkçe adlandırmayla devam etmek isteyen Rust projeleri sıfır ek yükle `kokek::tr` modülünü kullanabilir:

```rust
use kokek::tr::{AnalizTrExt, Cozumleyici, CozumleyiciTrExt};

let c = Cozumleyici::new();
assert_eq!(c.kok("kulaklığım"), "kulak");
assert_eq!(c.govde("kulaklığım"), "kulaklık");
```

## v0.5: Metin Normalleştirme, Deasciifier ve Yazım Denetimi (`kokek-norm`)

`kokek-norm` (`crates/kokek-norm/`, `#![forbid(unsafe_code)]`, sıfır dış çalışma zamanı bağımlılığı, saf `MIT OR Apache-2.0`), tek bir sıfır kopyalı `KKN1` modeli (`norm.kkn1`: `8,17 MB` ham / `6,87 MB` `gzip -9`) üzerinde bağlamsal deasciifier, yarı-Markov aralık örgülü cümle normalleştirici ve dil modeli destekli bağlamsal yazım denetimi sunar. `Normalizer::new(&analyzer)` gömülü modeli kopyalamadan **`0,031 ms`** içinde bağlar (`Analyzer::new()` dâhil `0,628 ms`, yerel doruk RSS **`21,16 MiB`**).

### Rust (`kokek-norm` veya `kokek --features norm`)

```rust
use kokek::Analyzer;
use kokek::norm::{
    CircumflexPolicy, DeasciifyOptions, NormalizeOptions, Normalizer, SpanOp,
};

let analyzer = Analyzer::new();
let norm = Normalizer::new(&analyzer);

// 1. Bağlamsal deasciifier ve şapka politikası (Preserve / Restore / Strip):
assert_eq!(norm.deasciify("iyi aksamlar"), "iyi akşamlar");
let restore = DeasciifyOptions {
    circumflex: CircumflexPolicy::Restore,
    ..DeasciifyOptions::default()
};
assert_eq!(norm.deasciify_with("hikaye ruzgar", restore), "hikâye rüzgâr");

// 2. Tam cümle normalleştirme ve bayt konumlu düzenleme listesi:
assert_eq!(norm.normalize("tabiki evde kaldım"), "tabii ki evde kaldım");
let detailed = norm.normalize_detailed("tabiki evde kaldım", NormalizeOptions::default());
assert_eq!(detailed.edits.len(), 1);
assert_eq!(detailed.edits[0].op, SpanOp::Split);

// 3. Tek kelime ve bağlamsal yazım denetimi:
assert!(norm.check_spelling("kitap"));
assert!(!norm.check_spelling("ktiap"));
assert_eq!(norm.suggest("ktiap", 3)[0].word, "kitap");
let ctx = norm.suggest_in_context(&["iyi", "aksamlar"], 1, 5);
assert_eq!(ctx[0].word, "akşamlar");

// Türkçe takma adlar için: `use kokek::norm::tr::{Normallestirici, NormallestiriciTrExt};`
```

Gömülü ağırlık olmadan derlemek (`wasm32-unknown-unknown` veya dış model yükleme için) isterseniz `kokek-norm = { version = "0.5", default-features = false }` kullanıp `NormalizationModel::from_file` veya `NormalizationModel::from_vec` ile `Normalizer::with_model` çağırabilirsiniz. *(Kanallar arası `SpanOp` biçimi: Rust `serde`, `kokek-cli` JSON ve `kokek-wasm` JSON çıktıları **PascalCase** — örn. `"Split"`, `"InformalVerb"`, `"ProperCasing"` — üretir; Python `SpanEdit.op` kanonik **`snake_case`** — örn. `"split"`, `"informal_verb"`, `"proper_casing"` — döndürür ve `SpanEdit(...)` kurucusunda her iki biçimi de kabul eder.)*

### Komut Satırı (`kokek-cli`)

`kokek-cli` (`crates/kokek-cli/`, sıfır dış bağımlılık, `#![forbid(unsafe_code)]`, varsayılan `norm` özelliğiyle) morfoloji komutlarına ek olarak `deasciify`, `normalize`, `spell` ve `KKN1` destekli `inspect` alt komutlarını getirir:

```bash
kokek deasciify "iyi aksamlar"
kokek deasciify --circumflex restore "hikaye ruzgar"
kokek normalize -f json "tabiki evde kaldım"
kokek spell --context "iyi aksamlar"
kokek inspect crates/kokek-norm/data/norm.kkn1
```

Yalnız morfoloji isteyen kurulumlar `--no-default-features` ile `kokek-norm` olmadan derlenebilir.

### Doğrulanmış Run 3 (`c3860fe5`) Ölçümleri ve Zemberek `0.20.1` Kıyası

Tüm ölçümler sızıntısız kilitli değerlendirme protokolünde (`Intel Core i5-11400H`, tek çekirdek `taskset -c 5`; `kokek-norm` hız/başlangıç/RSS için 5 bağımsız soğuk süreç medyanı; `typos_4000` yazım denetiminde `CacheConfig::Disabled`) mühürlü Run 3 `norm.kkn1` (`SHA-256: c3860fe5...`) ve canlı `Zemberek 0.20.1` üzerinde alınmıştır. *(`Zemberek 0.20.1` hız ve başlangıç süreleri tek koşuluk `taskset -c 5` JIT-ısınmış `tools/zemberek-norm-olcum.sh` ölçümünden, `664 MiB` RSS ise `2026-11-29` taban ölçümünden gelir.)*

| Ölçüt | `kokek-norm` (Run 3) | `Zemberek 0.20.1` | Not |
|---|---:|---:|---|
| Yazım denetimi `typos_4000` (bağlamlı, Top-1 / Top-5 CI) | **`%89,22` / `%95,45`** | `%55,75` / `%62,18` | `+33,47` puan Top-1 (yalıtılmış: `%88,30` / `%95,50`) |
| Yazım denetimi medyan gecikme (`p50`, önbelleksiz) | `476,5 µs` | **`181,7 µs`** | yalıtılmış: `482,1 µs` |
| Normalleştirici hızı (taze `Analyzer`, `#Turki$hTweets`) | **`18,5 bin` tok/sn** | `2,5 bin` tok/sn | **`7,4×`** (`18.522` `[17,9 bin–18,8 bin]`) |
| Deasciifier hızı (`#Turki$hTweets`) | **`82,8 bin` tok/sn** | `15,5 bin` tok/sn | **`5,4×`** (`82.784` `[80,5 bin–86,1 bin]`) |
| Soğuk başlangıç (`Normalizer::new` / `Analyzer` dâhil) | **`0,031 ms`** (`0,628 ms`) | `4.017 ms` | sıfır kopyalı `KKN1` eki |
| Yerel doruk bellek (Peak RSS) | **`21,16 MiB`** | `664 MiB` | **`31×`** daha düşük bellek |
| Model boyutu (`norm.kkn1` ham / `gzip -9`) | **`8,17 MB` / `6,87 MB`** | JVM + 17,4 MB norm JAR (27,7 MB tüm JAR / 24,9 MB ham LM) | tek paylaşılan sıfır kopyalı ikili |
| WASM slim boyutu / yüklü `norm.kkn1` WASM belleği | **`2.293.670 B`** / **`12,44 MiB`** | — | slim `< 2,3 MB` dokunulmadı; WASM `< 40 MiB` |
| `TrMor2018 <DOC> b%10==9` temiz resmî metin koruma | **`%99,52`** (`40.447/40.644`) | — | `53,3 bin` tok/sn |
| `#Turki$hTweets` Deasc `Clean-IV` / `Foreign-keep` (CI) | **`%99,49`** CS / **`%95,75`** CI | `%99,28` CS / `%89,96` CI | ikisinde de önde |
| `#Turki$hTweets` Norm `Clean-IV` (CS) / `Foreign-keep` (CS / CI) | **`%99,36`** / **`%74,19` / `%88,17`** | `%99,29` / `%57,59` / `%87,93` | CS ve CI'da önde |
| `#Turki$hTweets` Norm Saf Deascii (CS / CI) | `%93,64` / `%93,68` | **`%95,92` / `%96,61`** | tekil Deasciifier'dan `+2,20` puan önde |
| `#Turki$hTweets` Deasc Saf Deascii (CS / CI) | `%91,39` / `%91,48` | **`%96,72` / `%96,86`** | sosyal medya farkı (aşağıda) |
| `#Turki$hTweets` Norm `1 - WER` (CS / CI) | `%87,33` / `%88,85` | **`%91,24` / `%93,09`** | sosyal medya farkı (aşağıda) |
| `#Turki$hTweets` Norm `Sent Exact` (CS / CI) | `%42,40` / `%47,15` | **`%57,55` / `%65,50`** | sosyal medya farkı (aşağıda) |

**Sosyal medya açığı ve bilinen `v0.5.0` sınırları (dürüst raporlama):**

- `kokek-norm`, sıfır veri sızıntısı ilkesiyle yalnız temiz çağdaş Türkçe web metninden (`moganai/turkishfineweb2-cleaned` / `FineWeb-2 tur_Latn`, ODC-By 1.0) ve `TrMor2018` eğitim diliminden eğitildi; `#Turki$hTweets` değerlendirme kümesi eğitime ve ayarlamaya hiç girmedi. Bu nedenle `#Turki$hTweets` üzerindeki tekil Deasciifier Saf Deascii (`%91,39` CS / `%91,48` CI; tam `Normalizer` aynı dilimde `%93,64` CS / `%93,68` CI'a çıkar), Normalizer `1 - WER` (`%87,33` / `%88,85` vs Zemberek `%91,24` / `%93,09`) ve `Sent Exact` (`%42,40` / `%47,15` vs Zemberek `%57,55` / `%65,50`) değerleri, Twitter'a özgü günlük konuşma sözlükleriyle gelen Zemberek `0.20.1`'in gerisindedir. Fark ağırlıklı olarak konuşma/Twitter etiketlerinde toplanır: `accent` (`%57,35` vs `%85,12`), `int` (`%46,86` vs `%79,17`), `unint` (`%31,17` vs `%57,31`), `proper` CS (`%38,78` vs `%59,75`) ve `joint` (`%0,00`).
- Bilinen `v0.5.0` sınırı: `S3` marka/kısaltma tablosunda yer almayan küçük harfli kısaltmalar `Normalizer`'da aşırı düzeltilebilir (atomik `abbr` **`%56,83` CI**, saf `OOV-well_formed-abbr` **`%68,1` CI**; örn. `tşk → TSK`, `fbi → FB'i`, `yrd → yerde`). Bu dar kapsamlı sınır `v0.5.1` için kayda alındı.

### `0.5.0` Paket ve Lisans Özeti

| Paket | Sürüm | Lisans | Çalışma Zamanı Bağımlılıkları / Not |
|---|---:|---|---|
| `kokek-core` | `0.5.0` | `MIT OR Apache-2.0` | `0` dış bağımlılık, `#![forbid(unsafe_code)]`, `lexicon.kkl1` + `secim.kkm1` |
| `kokek-ud-data` | `0.5.0` | `CC-BY-SA-4.0` | `0` bağımlılık, `#![forbid(unsafe_code)]`, isteğe bağlı (`ud` özelliği) `lemma.kkm1` + `upos.kkm1` |
| `kokek-norm` | `0.5.0` | `MIT OR Apache-2.0` | `0` dış bağımlılık (yalnız `kokek-core`), `#![forbid(unsafe_code)]`, `norm.kkn1` (`ODC-By 1.0` Produced Work) |
| `kokek` | `0.5.0` | `MIT OR Apache-2.0` | Kök cephe kasası (`default = []`; isteğe bağlı `norm`, `ud`, `slim`, `serde`, `rayon`) |
| `kokek-cli` | `0.5.0` | `MIT OR Apache-2.0` | `0` dış bağımlılık (`kokek-core` + varsayılan `kokek-norm`), `#![forbid(unsafe_code)]` |
| `kokek-tantivy` | `0.5.0` | `MIT OR Apache-2.0` | `kokek` + `tantivy 0.27`, `#![forbid(unsafe_code)]` |
| `kokek-wasm` (npm) | `0.5.0` | `MIT OR Apache-2.0` | `0` JS bağımlılığı; slim `2.293.670 B` (`< 2,3 MB`); tembel yüklü `norm.kkn1` (`12,44 MiB` WASM belleği) |
| `kokek` (Python) | `0.5.0` | `(MIT OR Apache-2.0) AND CC-BY-SA-4.0` | PyO3 `abi3` (Python ≥ 3.10), `ud` + `kokek-norm` dâhil, PEP 561 `.pyi` |

## Ölçüm

```bash
./tools/veri-indir.sh                                           # veri/{trmor,ud} + ~/.cache/kokek-deney/{zemberek-0.18.0,ir,tc} (SHA-256)
./tools/altin-veri.sh                                           # veri/isim.tsv, veri/kume.tsv (java, uv gerekir)
cargo run --release -p kokek-train --bin olc --features ud -- veri/isim.tsv
cargo run --release -p kokek-train --bin olc_kume -- veri/kume.tsv
cargo run --release -p kokek-train --bin olc_kume -- veri/fiil_kume.tsv
cargo run --release -p kokek-train --bin olc_kume -- veri/isim_tur_kume.tsv
cargo run --release -p kokek-train --bin olc_kume -- veri/fiil_tur_kume.tsv
```

v0.3 öncesi/sonrası mühendislik ölçümleri (soğuk başlangıç, RSS, WASM boyutu, niceleme sadakati ve `examples/hiz` akışı) için [docs/V03_BENCHMARKS.md](docs/V03_BENCHMARKS.md), tam akademik deney paketi için [makale/deneyler/README.md](makale/deneyler/README.md) ve [kiyas/README.md](kiyas/README.md) belgelerine bakın.

## Lisans

- **Kod:** `MIT` veya `Apache-2.0` ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
- **Sözlük ve kısaltmalar (`crates/kokek-core/data/lexicon.kkl1`, `data/zemberek/*`):** Zemberek-NLP'den, `Apache-2.0` ([NOTICE](NOTICE)).
- **Derin kök ve kesin Viterbi seçim modeli (`crates/kokek-core/data/secim.kkm1`, `1,45 MB`):** TrMor2018 belge bazlı eğitim kümesinden, `MIT` ([NOTICE](NOTICE)).
- **Normalleştirme, deasciifier ve imla modeli (`crates/kokek-norm/data/norm.kkn1`, `8,17 MB` ham / `6,87 MB` `gzip -9`):** `FineWeb-2` (`moganai/turkishfineweb2-cleaned`, `ODC-By 1.0`) ve `TrMor2018` (`MIT`) eğitim diliminden üretilmiş istatistiksel ağırlıklar; ODC-By 1.0 §4.3 kapsamında Üretilmiş Eser (Produced Work) olarak `MIT OR Apache-2.0` lisanslıdır ([NOTICE](NOTICE)).
- **Kural tabanlı UD v2 özellikleri (`Analysis::to_ud_feats()`):** Öğrenilmiş ağırlık içermez; varsayılan `MIT OR Apache-2.0` derlemesine dahildir.
- **İsteğe bağlı UD ağırlık kasası (`kokek-ud-data`, `features = ["ud"]`: `lemma.kkm1` ve `upos.kkm1`):** `UD_Turkish-BOUN`, `UD_Turkish-Kenet` ve `UD_Turkish-Penn` ağaç bankalarından eğitilmiştir; ayrı `kokek-ud-data` kasasında **`CC-BY-SA-4.0`** koşullarıyla dağıtılır ([NOTICE](NOTICE)). `UD_Turkish-IMST` (`CC BY-NC-SA 3.0`) hiçbir eğitim betiğine girmez. Varsayılan (`default = []`) `kokek`, `kokek-core`, `kokek-norm`, `kokek-cli`, `kokek-tantivy` ve `kokek-wasm` derlemeleri %100 `MIT OR Apache-2.0` kalır; Python tekerleği `ud` ve `kokek-norm` desteğini birlikte içerir.
- Ölçüm ve kıyas verileri (`TrMorphTester`, `TrMor2018`, `UD 2.18`, `#Turki$hTweets`, `typos_4000`, IR/TC kümeleri) depoya girmez; `tools/veri-indir.sh` ve `tools/altin-veri.sh` ile sabit sürümlerden indirilip doğrulanır.

## Tantivy (`kokek-tantivy`)

`kokek-tantivy` (`tantivy/`, `#![forbid(unsafe_code)]`, saf `MIT OR Apache-2.0`), Tantivy 0.27 için hem **derin kök** hem **yapım-koruyan gövde** ailesinde İngilizce birincil API ve `kokek_tantivy::tr` Türkçe takma adları sunar:

1. **Seçimli tek kök (`register`, varsayılan) ve yapım-koruyan tek gövde (`register_stem`):** metni tek geçişli `sentence_spans` ile böler ve kesin Viterbi ile bağlama göre belirsizliği giderilmiş **tek** kök (`kulaklığım → kulak`) ya da yapım-koruyan gövde (`kulaklığım → kulaklık`, `okuyucular → okuyucu`) yazar; sözlük dışı kesmesiz çekimli kelimelerde (`"Dockerdan"` → `docker`, `"podcastleri"` → `podcast`) yalın teknik terimleri (`"claude"`, `"vscode"`, `"sqlite"`) bozmadan `fallback_root` ile yüksek kesinlikli yedek kök üretir; `QueryParser::for_index` ve öbek sorgularıyla doğrudan çalışır.
2. **İki aşamalı tüm kökler / gövdeler (`register_two_stage` / `register_stem_two_stage`):** indekse kelimenin olası tüm köklerini veya yapım-koruyan gövdelerini aynı pozisyonda yazar, sorguda `query_parser` / `query_parser_stem` ile tek terim arar (%100 duyarlılık).
3. **Klavye / ASCII esnek sorgu (`query_parser_flexible` / `query_parser_stem_flexible`):** İngilizce klavyeyle yazılmış tek ve çok kelimeli sorguları (`"yeni urun fiyatlari"`, `"isiktan"`, `"kulakligim"`, `"gonlumuzden"`, `"gözluk"`, `"kitabini"`, `"bakanligin"`) ses uyumu doğrulaması ve Türkçe yüzey bağlam onarımıyla gerçek Türkçe kök veya gövdelerine indirger; `*_with` çeşitlemeleri özel sözlüklü `Analyzer` destekler.

```rust
// Derin kök kipi (yapım-koruyan gövde için `register_stem(&index)` + `query_parser_stem_flexible`):
kokek_tantivy::register(&index); // şemada .set_tokenizer(kokek_tantivy::TOKENIZER_NAME)
let parser = kokek_tantivy::query_parser_flexible(&index, vec![metin_alani]);
// Türkçe takma adlar için: `use kokek_tantivy::tr::*;` (`kaydet`, `sorgu_ayristirici_esnek`, ...)
```

Tantivy'nin hazır Türkçe Snowball kök kesicisiyle kıyas (`Intel Core i5-11400H`):

- **Sorgu duyarlılık/kesinlik doğrulaması** (`cargo run --release -p kokek-tantivy --example kiyas`):
  - **Standart Türkçe sorgular (`25` sorgu):** Snowball **17/25** (%68,0 duyarlılık, %94,4 kesinlik; fiil çekimleri `okumak` ↛ `okuyamadı` ve büyük `Irmak` → `irmak` kaçırılır) · `kokek (seçimli)` **24/25 (%96,0 duyarlılık, %100,0 kesinlik)** · `kokek (iki aşamalı)` **25/25 (%100,0 duyarlılık, %92,6 kesinlik)**.
  - **Türkçe klavyesiz ASCII sorgular (`isiktan`, `gonlumuzden`, `ogrencilerin`, `sirketine`, `kitabini`, `okuyamadim`, `agactan`, `dogadan`, `bakanligin`):** Snowball **5/14 (%35,7)** · `kokek (seçimli + esnek)` **14/14 (%100,0 duyarlılık, %100,0 kesinlik)** · `kokek (iki aşamalı + esnek)` **14/14 (%100,0 duyarlılık, %100,0 kesinlik)**.
- **`163.078` kelimelik sözlük kıyası ve Tantivy indeksleme hızı** (`cargo run --release -p kokek-tantivy --example kume_kiyas -- veri/kume.tsv`; `TrMorphTester` `163.078` kelime, `136.531` tek köklü kelime, belge başına `16` kelime, tek yazıcı iş parçacığı, `taskset -c 5` üzerinde `5` bağımsız koşu medyanı `[min–maks]`): Aynı Zemberek kökündeki kelime çiftlerinin yalnız **%3,0**'ını Snowball aynı terime indirir; aynı terime indirdiği çiftlerin %0,7'si farklı kökten (%99,3 kesinlik, **`477.091`** `[469.005–492.776]` kel/sn). Yani Snowball'ın Türkçe sorunu yanlış birleştirme değil, eşleşmelerin ~%97'sini kaçırmaktır. `kokek` tek köklü çiftlerde **%100,0 / %100,0**; tüm kümede altın kök kapsama ve indeksleme akışı `seçimli` **%85,4** (**`43.249`** `[40.295–43.722]` kel/sn), `iki aşamalı` **%100,0** (**`48.947`** `[46.401–49.265]` kel/sn).
- **Gerçek haber derlemi indeksleme hızı (`TTC-4900 × 2`: `9.800` haber, `2.633.242` boşluk-ayrımlı kelime, tek yazıcı iş parçacığı, `taskset -c 5` üzerinde `5` bağımsız süreç medyanı `[min–maks]`):** `kokek (iki aşamalı)` **`243.902`** `[243.354–246.847]` kel/sn (`908` belge/sn; `Snowball`'dan `4,77×` daha yavaş) ve `kokek (seçimli)` **`160.837`** `[159.561–161.674]` kel/sn (`599` belge/sn; `7,24×` daha yavaş) hızla tam morfolojik indeksleme yapar (`Snowball`: **`1.164.121`** `[1.145.386–1.183.267]` kel/sn, `4.332` belge/sn).

## Bağlamsal Seçim ve İçsel Rakip Kıyası

`python3 kiyas/olc.py` (önce `cd kiyas && cargo build --release`; Python araçları `uv` ile kurulur). Tüm hız, bellek ve doğruluk ölçümleri **11. Nesil Intel Core i5-11400H** (**Tiger Lake-H / Willow Cove**, tek çekirdek `taskset -c 5`, hız protokolünde 5 bağımsız süreç ve yükleme süresi hariç $\ge 2{,}0$ sn/koşu ile **`medyan [min–maks]`**) ve GPU tabanlı sinirsel kıyaslamalarda **NVIDIA GeForce RTX 3050 Laptop GPU** üzerinde alınmıştır (`makale/deneyler/sonuclar/tum_makale_sayilari.json`, `hiz_protokolu.json`).
TrMor2018 (ai-ku, MIT; Oflazer çözümlemeleri): 34.673 cümle, 379.525 harf tokenı (`460.669` toplam token), 77.409 tekil kelime.

- **Birincil belge bölmesi (`<DOC>` sırası `% 10 == 9`, `32.784` kelime, `2.905` cümle — belge içi bağlam sızıntısı yok):**
  Gömülü `secim.bin` kesin Viterbi seçilen kök doğruluğu **`%95,87`**, LCS uyumlu tam morfolojik okuma **`%93,64`** (birebir sıkı etiket zinciri **`%90,64`**; `cumle_acgozlu`: `%95,85` kök).
- **Cümle bölmesi ve yeniden eğitimli sızıntı denetimi (`sent mod 10 = 9`, `3.467` cümle, `37.720` kelime):**
  Her bölmede model baştan eğitildiğinde deterministik cümle bölmesi **`%96,51`** kök (`%94,36` uyumlu tam / `%91,52` sıkı tam), deterministik `<DOC>` bölmesi ise **`%95,85`** kök (`%93,62` uyumlu / `%90,62` sıkı) verir (`+0,65` puan kök kayması; 5 tohumlu rastgele 80/10/10 cümle bölmesi `%96,59 ± %0,12` vs belge-gruplu `%96,32 ± %0,48`, fark `0,27` puan tohum yayılımı içinde). Alan-dışı kontroller aynı iki test kümesi arasında yalnız `-0,10` ile `+0,35` puan oynar; tüm içsel değerlendirmeler sıkı `<DOC>` ayrımında raporlanır.

Tek çekirdek (`taskset -c 5`, `Intel Core i5-11400H`) üzerinde `TrMor2018` rakip karşılaştırması (doğruluk: `<DOC>` ve cümle bölmesi; hız/yükleme: tüm `TrMor2018` `34.673` cümle / `460.669` token akışında 5 bağımsız süreç medyanı `[min–maks]`; bellek: doğruluk değerlendirme koşusunun (`32.784` tokenlık `<DOC>` testi) tepe RSS'i, makaledeki Tablo 5 ile aynı kaynak):

| Araç | Kapsam | Aday tavanı | Seçilen kök (`<DOC>` sızıntısız) | Seçilen kök (cümle bölmesi) | Cümlede token/sn *(medyan `[min–maks]`)* | Hızlanma (`kokek`) | Yükleme | Bellek (RSS) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **kokek (kesin Viterbi, alan-içi `secim.bin`)** | %98,88 | %97,09 | **%95,87** (%93,64 uyumlu tam / %90,64 sıkı) | **%96,51** *(yeniden eğitilmiş)* | **166.970** `[164.760–167.455]` | referans | 109 ms | 66 MB |
| **kokek (`cumle_acgozlu`)** | %98,88 | %97,09 | %95,85 | — | **178.485** `[170.051–181.009]` | `0,94×` *(açgözlü `1,07×` hızlı)* | 110 ms | 66 MB |
| **kokek (`lemma`)** | %98,88 | %97,09 | — | — | 135.931 `[134.777–137.472]` | `1,23×` | 111 ms | 66 MB |
| **kokek (`UD zero-shot`, alan-dışı ağırlık)** | %98,88 | %97,09 | **%93,01** | %92,91 | 155.895 `[130.798–159.456]` | `1,07×` | 114 ms | 66 MB |
| akana-core 0.11 (Rust) | %98,88 | %96,92 | %92,93 | %92,89 | 81.118 `[76.498–83.168]` | **`2,06×`** | 65 ms | 54 MB |
| Zemberek 0.17.1 (Java, önb.siz / önb.li) | %98,89 | %97,09 | %93,61 | %93,96 | 24.260 `[22.424–24.942]` / 31.733 `[31.385–31.929]` | **`6,88×` / `5,26×`** | 1.291 / 1.227 ms | 247 / 278 MB |
| Zemberek 0.18.0 (Java, Viterbi, önb.siz / önb.li) | %98,90 | %97,11 | %92,65 | %92,92 | 59.121 `[55.906–62.625]` / 72.845 `[71.003–83.728]` | **`2,82×` / `2,29×`** | 1.241 / 1.336 ms | 259 / 338 MB |
| Zemberek 0.18.0 `ignoreDiacritics` *(temiz / %100 ASCII)* | %98,73 / %98,66 | %96,68 / %95,85 | %90,95 / %89,53 | — | — | — | — | — |

- **Seçim modeli (`data/secim.bin`, ~1,99 MB, MIT) ve alan-dışı `UD zero-shot` kontrolü:** `secim.bin` TrMor2018'in belge bazlı eğitim bölümünden (`<DOC>` `% 10 < 8`; `handtagged` derlemi kesin kilitle dışarıda) yapısal Viterbi ortalama algılayıcısıyla tam morfolojik okuma hedefiyle eğitilmiştir (`"Kitapları okuyamadım."` → `kitap+lar+ı` `A3pl+Acc`). `akana-core` ve Zemberek kendi modelleriyle geldiği için TrMor'da alan avantajı `kokek`'tedir (`%95,87`, $p < 10^{-37}$). Aynı çözümleyici ve sözlükle, ancak TrMor yerine yalnız UD ağaç bankalarından eğitilmiş ağırlıklarla çalıştırılan **`kokek (UD zero-shot)` `%93,01`** doğruluğa ulaşır — yani alan avantajı kaldırıldığında dahi `akana-core 0.11` (`%92,93`, belge-kümeli TOST $\delta = 1{,}0$ puan marjında eşdeğer, $p_{\mathrm{Holm}} = 8{,}4 \times 10^{-6}$; $\delta = 0{,}5$ puan $p_{\mathrm{Holm}} = 0{,}060$) ve `Zemberek 0.18.0` (`%92,65`, Holm $p < 10^{-4}$) ile aynı düzeyde ya da önündedir (`Zemberek 0.17.1`: `%93,61`).
- **5-tekrarlı hız ve JVM JIT ısınma protokolü (`taskset -c 5`, `TrMor2018` `460.669` token, $\ge 2{,}0$ sn/koşu):** Kısa tek geçişli testlerde (`40.644` token, $< 1$ sn) JVM C2 JIT derleyicisi tam ısınmadığından Java hızları yapay biçimde düşük görünür; en az 2 saniyelik 5 bağımsız süreç protokolünde `Zemberek 0.18.0` ısındıktan sonra doğal derlemde önbelleksiz **`59.121`** `[55.906–62.625]` tok/sn ve dinamik önbellekli **`72.845`** `[71.003–83.728]` tok/sn hıza ulaşır. Bu adil zeminde `kokek` (**`166.970`** `[164.760–167.455]` tok/sn, `109 ms` yükleme, değerlendirme koşusunda `66 MB` doruk RSS; `cumle_acgozlu`: **`178.485`** tok/sn) önbelleksiz `Zemberek 0.18.0`'dan **`2,82×`**, sıcak-önbellekli `Zemberek 0.18.0`'dan **`2,29×`** (değerlendirme koşusunda `3,92×`–`5,12×` daha düşük doruk RSS; `<DOC> test × 12` `487.728` tokenlık öz-tekrarlı döngüde `171.917` vs `76.542` / `138.049` tok/sn → `2,25×` / `1,25×`), `Zemberek 0.17.1`'den **`6,88×` / `5,26×`** ve `akana-core 0.11`'den (`81.118` tok/sn) **`2,06×`** daha hızlı çalışır.

### Esnek ASCII / Klavye Hoşgörüsü Kıyaslaması (`TrMor2018 <DOC>` ve `TrMorphTester k ≥ 7`)

- **Temiz vs. `%100 ASCII` (`TrMor2018 <DOC>`, `32.784` token):** `kokek (+esnek)` temiz metinde **`%95,77`** (yalnız **`%0,16`** temiz kök bozma) korurken `%100 ASCII` gürültüde **`%93,16`** (diyakritikli kelimelerde `%90,36`, $k \ge 7$ kelimelerde **`%85,19`**) doğruluğa ulaşır ve `"yeni urun fiyatlari"` → `["yeni", "ürün", "fiyat"]`, `"kitabini"` → `kitap`, `"gözluk"` → `gözlük` gibi kısa ve eş sesli ASCII biçimlerini de doğru çözer. Karşıt tabanlar:
  - `Zemberek 0.18.0 + GPA Deasciifier`: temiz `%91,68` (`%1,02` kök bozma) → `%100 ASCII` `%91,64` ($k \ge 7$: `%77,78`).
  - `akana-core 0.11 + Deasciifier`: temiz `%92,76` → `%100 ASCII` `%91,20` ($k \ge 7$: `%57,04`).
  - `Zemberek 0.18.0 ignoreDiacritics`: temiz `%90,95` (temiz diyakritikli `15.230` kelimenin `462`'sini / **`%3,033`'ünü** bozar: örn. `üç → uç`, `iş → is`) → `%100 ASCII` `%89,53` ($k \ge 7$: `%77,78`).
  - Esneklik olmadan standart çözümleme (`%100 ASCII`): `kokek` `%51,63`, `Zemberek 0.18.0` `%50,37`.
- **Zorlu $k \ge 7$ belirsizlik dilimi (`TrMorphTester 163k`, $k \ge 7$ olan `39.325` kelime; ort. $k = 7,99$):** `kokek (+esnek)` **`%100,0` aday kapsamı ve `%98,24` ASCII kök kurtarma** başarımını kelime başına **`33,4 µs`** (`kok_esnek`: `33,41 µs`, `cozumle_ascii`: `21,31 µs`) maliyetle verirken, 64 adayla sınırlandırılmış `akana 0.11 + Deasciifier` doğruluğu **`%51,42`**'ye ($k \ge 10$'da `%13,36`'ya) düşer ve **`475,8 µs`** (`475,81 µs`) sürer (`Zemberek 0.18.0 ignoreDiacritics`: `37,10 / 45,01 µs`, fakat temiz metinde `%3,033` bozma).

### UD 2.18 Tam Test Kümeleri ve Sinirsel Sistemlerle (`Stanza`, `Trankit`) Kıyas

`data/lemma.bin` (~1,66 MB, CC BY-SA 4.0) ve `data/upos.bin` (~1,49 MB, CC BY-SA 4.0) **yalnız `BOUN`, `Kenet` ve `Penn`** eğitim/geliştirme bölümlerinde eğitilmiştir (`IMST` ve `handtagged` kesin `assert!` kilidiyle dışarıda tutulur; **`UD_Turkish-IMST` tamamen alan-dışıdır**). Tam `UD 2.18` test kümelerinde (`4.646` cümle, `40.738` lemma, `49.637` UPOS tokenı; 1-CPU hızları `i5-11400H` `taskset -c 5` üzerinde 5 bağımsız süreç medyanı `[min–maks]`, GPU hızları `RTX 3050`):

| Sistem | Ortam / Küme | Lemma (4-küme mikro) | IMST Lemma *(kokek için alan-dışı)* | UPOS (4-küme mikro) | IMST UPOS | Hız (tok/sn) | Hızlanma (`kokek`) | Bellek (RSS) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| **kokek (`cumle_tam`, temiz)** | 1-CPU (`i5-11400H`) | **%93,90** *(makro %94,08)* | **%95,12** | %91,36 *(makro %91,33)* | %90,09 | **75.500** `[68.342–77.004]` | referans | **81,7 MB** |
| **kokek (`cumle_tam +esnek`, temiz)** | 1-CPU (`i5-11400H`) | %93,70 | %95,00 | %91,27 | %90,00 | 68.738 `[68.207–69.414]` | referans | 81,9 MB |
| **kokek (`cumle_tam +esnek`, %100 ASCII)** | 1-CPU (`i5-11400H`) | **%91,34** | **%92,58** | **%90,90** | %89,60 | **47.552** *(tek koşu)* | `117,0×` vs Stanza CPU | **79,5 MB** |
| `Stanza 1.15.0` *(eşleşen paket: `boun`/`kenet`/`penn`/`imst`, alan-içi)* | 4-CPU (`taskset 0–3`) | %93,02 *(makro %93,16)* | %93,28 | **%93,01** *(makro %93,16)* | %93,15 | 130,1 *(4-çekirdek)* | — *(4-çekirdek)* | 1.992,5 MB |
| `Stanza 1.15.0` (`imst` modeli) | 1-CPU (`i5-11400H`) | %89,54 | %93,28 | %87,91 | %93,15 | 406,5 `[404,8–414,2]` | **`185,7×`** *(esnek: `169,1×`)* | 2.311,6 MB |
| `Stanza 1.15.0` (`imst` modeli, temiz / ASCII) | RTX 3050 GPU | %89,54 / %58,57 | %93,28 / %60,60 | %87,91 / %85,05 | %93,15 / %89,09 | 4.018,3 / 3.335,1 | **`18,8×`** *(esnek: `17,1×`, ASCII: `14,3×`)* | 1.720,7 MB |
| `Trankit 1.1` (`turkish` IMST, XLM-R, temiz / ASCII) | RTX 3050 GPU | %80,25 / %49,22 | %90,87 / %52,96 | %86,27 / %82,97 | **%94,35** / %88,10 | 4.275,1 / 4.005,7 | **`17,7×`** *(esnek: `16,1×`, ASCII: `11,9×`)* | 2.545,9 MB |
| `Trankit 1.1` (`turkish` IMST, yalnız IMST) | 1-CPU (`i5-11400H`) | — | %90,87 *(BOUN/Kenet/Penn yok)* | — | **%94,36** | 142,0 `[140,9–144,1]` | **`531,7×`** *(esnek: `484,1×`)* | 2.646,1 MB |

- **Eşleşen alan-içi `Stanza 1.15.0` (`boun`/`kenet`/`penn`/`imst`) ve dürüst UPOS bulgusu:** Varsayılan tek paketli `Stanza 1.15.0` (`imst`) kurulumu diğer üç ağaç bankasında alan-dışı kaldığından, her ağaç bankasının kendi UD 2.18 eğitim bölümüyle eğitilmiş eşleşen `Stanza 1.15.0` paketleri de ayrıca ölçülmüştür. **Lemma** görevinde `kokek` (`%93,90`), eşleşen alan-içi `Stanza` paketlerinin (`%93,02`: `BOUN` `%93,80`, `IMST` `%93,28`, `Kenet` `%92,24`, `Penn` `%93,31`) **`+0,88` puan** önündedir (token eşli kesin McNemar, $p_{\mathrm{Holm}} = 7{,}5 \times 10^{-13}$; `BOUN`'da `+0,11` puan, $p_{\mathrm{Holm}} = 0{,}69$). **UPOS** etiketlemede ise eşleşen alan-içi nöral `Stanza 1.15.0` paketleri (**`%93,01`**) `kokek`'in (`%91,36`) **`+1,65` puan önündedir** ($p_{\mathrm{Holm}} = 1{,}9 \times 10^{-49}$; `BOUN`'da `%93,09` vs `%89,80` ile `+3,30` puan, `IMST`'te `%93,15` vs `%90,09` ile `+3,06` puan; `Penn` `%94,19` vs `%93,57`, $p_{\mathrm{Holm}} = 0{,}0044$ ve `Kenet` `%92,22` vs `%91,86`, $p_{\mathrm{Holm}} = 0{,}030$ farkları da anlamlıdır). UD 2.18 kural-tabanlı kök seçimi hız protokolünde (`UD test × 6`, UD lemma/MWT UPOS üretmeden) `akana-core 0.11` `89.841` `[87.184–91.105]`, `Zemberek 0.18.0` `67.062` (önbellekli `95.701`) ve `Zemberek 0.17.1` `28.817` (önbellekli `32.989`) tok/sn hız verir.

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

### 2. Hibrit Erişim / RAG (`multilingual-e5-small` ve `BAAI/bge-m3` + BM25 RRF, $k = 60$, 3 Veri Seti / 3.132 Sorgu)

Yoğun gömme (`intfloat/multilingual-e5-small` `384d` ve güçlü çok dilli `BAAI/bge-m3` `1024d`) ile seyrek BM25 hatlarının karşılıklı sıra birleştirme (`RRF`, $k = 60$) sonuçları (`3.132` sorgu):

| Hibrit Hat (`multilingual-e5-small`) | 3-Küme Makro nDCG@10 (temiz / %100 ASCII) | 3.132-Sorgu Mikro nDCG@10 (temiz / %100 ASCII) | 3.132-Sorgu Mikro Recall@100 (temiz / %100 ASCII) |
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

`%100 ASCII` sorgularda tek başına `multilingual-e5-small` `55,74 / 73,48`'den `47,19` makro / `64,10` mikro `nDCG@10`'a (`%85,66` `Recall@100`) düşer; standart `Ham Yüzey`, `Zemberek 0.18 Kök` veya `Snowball` ile RRF birleşimi mikro `nDCG@10`'u `67,95–69,60` bandında bırakır. Diyakritik katlayan herhangi bir seyrek BM25 bileşeni bu kaybın büyük bölümünü geri kazanır: `RRF + kokek Gövde +esnek` **`56,90` makro / `74,89` mikro `nDCG@10`** (`+9,71` makro / `+10,79` mikro, $p_{\mathrm{Holm}} = 8{,}0 \times 10^{-4}$; `%91,16` `Recall@100`) üretirken yalın `RRF + Ham Yüzey + ASCII-Katlama` da `55,95 / 74,42` (`%90,57` `Recall@100`) düzeyine ulaşır ve `e5-small` altında `kokek (+esnek)` ile aralarındaki `nDCG@10` farkı istatistiksel olarak anlamlı değildir (`+0,47` mikro, $p_{\mathrm{Holm}} = 0,44$; `Prefix-5 + ASCII-Katlama`: `57,64 / 75,35`, `+0,46` mikro fark anlamsız, $p_{\mathrm{Holm}} = 0,23$).

Güçlü çok dilli yoğun taban **`BAAI/bge-m3`** ile aynı `RRF` ($k = 60$, `3.132` sorgu) deneyi:

| Hibrit Hat (`BAAI/bge-m3`) | 3-Küme Makro nDCG@10 (temiz / %100 ASCII) | 3.132-Sorgu Mikro nDCG@10 (temiz / %100 ASCII) | 3.132-Sorgu Mikro Recall@100 (temiz / %100 ASCII) |
|---|---:|---:|---:|
| Yalnız Yoğun (`BAAI/bge-m3`) | 57,19 / 52,11 | 75,61 / 71,10 | 90,17 / 88,26 |
| RRF (`bge-m3` + `Prefix-5 + ASCII-Katlama`) | **61,64** / **59,92** | 79,95 / **78,58** | 91,69 / **91,39** |
| RRF (`bge-m3` + `akana + Deasciifier`) | 61,23 / 59,30 | **80,07** / 78,11 | 91,68 / 91,33 |
| RRF (`bge-m3` + `kokek Gövde +esnek`) | 61,12 / 59,30 | 79,80 / 77,98 | 91,56 / 91,26 |
| RRF (`bge-m3` + `Zemberek 0.18 ignoreDiac sym`) | 60,76 / 59,31 | 79,75 / 77,98 | 91,61 / 91,30 |
| RRF (`bge-m3` + `kokek Kök +esnek`) | 61,04 / 59,16 | 79,79 / 77,81 | **91,73** / 91,18 |
| RRF (`bge-m3` + `Ham Yüzey + ASCII-Katlama`) | 59,06 / 57,72 | 77,95 / 76,77 | 91,37 / 90,98 |
| RRF (`bge-m3` + `Snowball 3.1`) | 60,86 / 54,54 | 79,81 / 72,20 | 91,48 / 90,15 |
| RRF (`bge-m3` + `Zemberek 0.18 Kök`) | 60,78 / 53,25 | 79,84 / 71,30 | 91,61 / 90,24 |
| RRF (`bge-m3` + `Ham Yüzey`) | 58,80 / 52,79 | 77,87 / 70,37 | 91,41 / 90,14 |

- **`BAAI/bge-m3` özeti:** Güçlü yoğun model kullanıldığında bile morfolojik RRF birleşimi tek başına `bge-m3` tabanına göre temiz sorgularda **`+3,93` makro / `+4,20` mikro**, `%100 ASCII` sorgularda **`+7,19` makro / `+6,89` mikro** `nDCG@10` kazanımı üretir ($p_{\mathrm{Holm}} = 8{,}0 \times 10^{-4}$). Daha önemlisi, `bge-m3` altında **`RRF + kokek Gövde +esnek`** ek kesmesiz **`RRF + Ham Yüzey + ASCII-Katlama`** tabanını hem temiz (`+2,06` makro / `+1,85` mikro, $p_{\mathrm{Holm}} = 8{,}0 \times 10^{-4}$) hem `%100 ASCII` (`+1,59` makro / `+1,21` mikro, $p_{\mathrm{Holm}} = 0,0016 / 0,0012$) sorgularda istatistiksel olarak anlamlı biçimde geçer (`akana + Deasciifier` ve simetrik `Zemberek 0.18 ignoreDiac` ile eşdeğer; `Prefix-5 + ASCII-Katlama` `%100 ASCII` mikroda `+0,59` puan ile hâlâ hafifçe öndedir, $p_{\mathrm{Holm}} = 0,036$, makro fark `0,62` puan anlamsızdır, $p_{\mathrm{Holm}} = 0,33$).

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
from kokek import Analyzer, Normalizer, fallback_root

a = Analyzer(dictionary="Trendyol [P:Prop]\nTogg [P:Prop]\nfintek")

# v0.5 metin normalleştirme, deasciifier ve bağlamsal yazım denetimi (`Analyzer` sözlüğünü paylaşır):
n = Normalizer(analyzer=a)
assert n.deasciify("iyi aksamlar") == "iyi akşamlar"
assert n.normalize("tabiki evde kaldım") == "tabii ki evde kaldım"
res = n.normalize_detailed("tabiki evde kaldım")
assert res.edits[0].op == "split"
assert not n.check_spelling("ktiap")
assert n.suggest_in_context(["iyi", "aksamlar"], 1, max_results=3)[0].word == "akşamlar"

# Derin kök (`root`), yapım-koruyan gövde (`stem`) ve ASCII hoşgörüsü:
assert a.root("kulakligim", flexible=True) == "kulak"
assert a.stem("kulakligim", flexible=True) == "kulaklık"
assert a.search_stems("Gözlükçüler kulaklığımı onardı.") == ["gözlükçü", "kulaklık", "onar"]
assert fallback_root("Dockerdan") == "docker"

# v0.3 çift yönlü üretim, ek bağlama, heceleme, bileşik ayırma ve diyakritik onarımı:
assert a.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"]) == ["kitaplarımızdan"]
assert a.attach("1923", "da") == "1923'te"
assert a.syllabify("kitaplarımızdan") == ["ki", "tap", "la", "rı", "mız", "dan"]
assert a.split_compound("zeytinyağından") == ["zeytin", "yağ"]
assert a.restore_diacritics("Ogrencilerimiz kitabini okudu.") == "Öğrencilerimiz kitabını okudu."

# GIL bırakan toplu BM25/RAG dizinleme (terim sıklığını ve sırasını korur):
docs = ["Parlak ışıktan gözlerimiz kamaştı.", "Yeni gözlükçü kulaklığımı onardı."]
stem_batches = a.search_stems_batch(docs)

# Mevcut zeyrek veya TurkishStemmer projelerinden tek satırda geçiş (`kokek.compat`):
from kokek.compat import zeyrek
from kokek.compat.turkish_stemmer import TurkishStemmer

z = zeyrek.MorphAnalyzer()
parses = z.analyze("Kitaplarımızdan okuduk.")
stemmer = TurkishStemmer()
assert stemmer.stem("kitaplarımızdan") == "kitap"
```

API, arama/RAG örnekleri (`bm25s`, `rank-bm25`, `SQLite FTS5`) ve eksiksiz **İngilizce ↔ Türkçe takma ad tablosu** (`Analyzer` ↔ `Cozumleyici`, `analyze_text` ↔ `metin`, `root` ↔ `kok`, `stem` ↔ `govde`, `search_roots_batch` ↔ `arama_kokleri_toplu`, `search_stems_batch` ↔ `arama_govdeleri_toplu`) için bkz. [python/README.md](python/README.md). Tekerlek PEP 561 tip bildirimlerini (`__init__.pyi`, `py.typed`), `O(1)` ek bellekli karakter konumlarını (`text[tok.start:tok.end] == tok.text`), saf İngilizce `SpanKind`/`Pos` değerlerini (eski Türkçe okuyucular `tur`/`son_tur` korunarak) ve CC BY-SA 4.0 lisanslı `lemma.kkm1`/`upos.kkm1` ağırlıklarını ([NOTICE](NOTICE)) içerir.
Tek çekirdek PyO3 sarmalayıcı tek koşu referansı (`TrMor2018 <DOC>`, `i5-11400H` `taskset -c 5`; 5-süreç tam derlem Rust protokolü yukarıda `166.970 [164.760–167.455]` tok/sn): `search_roots_batch` **`195.744` token/sn**, `search_stems_batch` **`196.077` token/sn**, `search_roots` **`159.461` token/sn**, tam UD+UPOS `analyze_text` **`94.497` token/sn**, tek kelime `analyze` **`79.350` kelime/sn** (toplu `82.873` kel/sn; v0.1'deki `106,8 ms` yükleme süresi v0.3 sıfır kopyalı `KKL1`/`KKM1` ile milisaniye altına iner, bkz. [docs/V03_BENCHMARKS.md](docs/V03_BENCHMARKS.md)).

## Tarayıcı ve Node.js (WASM)

Canlı tarayıcı laboratuvarı: **[https://fatihaydost.github.io/kokek/](https://fatihaydost.github.io/kokek/)** (yerelde çalıştırmak için):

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
console.log(a.searchStems("Gözlükçüler kulaklığımı onardı.")); // -> ["gözlükçü", "kulaklık", "onar"]
console.log(a.root("kulakligim", { flexible: true }));       // -> "kulak"
console.log(a.stem("kulakligim", { flexible: true }));       // -> "kulaklık"
console.log(a.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"])); // -> ["kitaplarımızdan"]
console.log(a.attach("1923", "da"));                         // -> "1923'te"
console.log(a.restoreDiacritics("Ogrencilerimiz kitabini okudu.")); // -> "Öğrencilerimiz kitabını okudu."
a.resetDictionary();                                         // O(1) katman sıfırlama (~0,032 ms)

// v0.5 tembel yüklü normalleştirici (`./norm.kkn1` yalnız çağrıldığında indirilir; slim'de kapalı):
await a.loadNormalizer();
console.log(a.deasciify("iyi aksamlar"));                    // -> "iyi akşamlar"
console.log(a.normalize("tabiki evde kaldım"));              // -> "tabii ki evde kaldım"
console.log(a.normalizeDetailed("tabiki evde kaldım").edits);
console.log(a.checkSpelling("ktiap"));                       // -> false
console.log(a.suggestInContext(["iyi", "aksamlar"], 1, 3));  // -> [{ word: "akşamlar", ... }]
a.unloadNormalizer();
```

`kokek-wasm` (`wasm/`, birincil İngilizce API + %100 uyumlu Türkçe takma adlar ve `MiniSearch` / `Orama` / `FlexSearch` kancaları için bkz. [wasm/README.md](wasm/README.md)), `default-features = false` ile derlenerek UD modellerini dışarıda bırakır ve `wasm-bindgen` kullanmadan düz C ABI ile sıfır bağımlılıklı ES modül sarmalayıcısı (`wasm/kokek.js`, `wasm/kokek.d.ts`, `wasm/package.json`, %100 `MIT OR Apache-2.0`) sunar. `v0.5`'te tam WASM ikilisi `norm.kkn1` ağırlıklarını gömmeden tembel yükleme (`loadNormalizer`) desteği ekler (`norm.kkn1` yüklüyken WASM doğrusal belleği **`12,44 MiB`**, `< 40 MiB` sınırının altında); `wasm/kokek_wasm_slim.wasm` ise **`2.293.670` bayt** (`< 2,3 MB`) olarak değişmeden kalır. Canlı vitrindeki **"Normalleştirme"** sekmesi (`demo/index.html`) ilk açılışta `norm.kkn1` indirmez, yalnız sekme seçildiğinde `./norm.kkn1` dosyasını yükleyip Tam Normalleştirme, Deasciifier ve Bağlamsal Yazım kiplerini tarayıcıda çalıştırır.

## UPOS

Tam UD 2.18 test bölümlerinde (`49.637` MWT yüzey tokenı) `crates/kokek-ud-data/data/upos.kkm1` (eğitim ara dosyası `data/upos.bin` ile `0,0000` puan sapmalı `i16` nicelemeli ağırlık, CC BY-SA 4.0) ile hem eşleşen alan-içi `Stanza 1.15.0` paketlerinin (`boun`/`imst`/`kenet`/`penn`) hem de tek paketli `Stanza 1.15.0` (`imst`) kurulumunun karşılaştırması (tam CPU/GPU hız ve Lemma tablosu yukarıdadır):

| Ölçüt (`49.637` MWT yüzey tokenı) | BOUN | IMST *(kokek için eğitimde yok)* | Kenet | Penn | Ağırlıklı toplam |
|---|---:|---:|---:|---:|---:|
| `Stanza 1.15.0` *(eşleşen paket: `boun`/`imst`/`kenet`/`penn`, alan-içi)* | **%93,09** | **%93,15** | **%92,22** | **%94,19** | **%93,01** |
| **kokek (`upos.kkm1`)** | %89,80 | %90,09 | %91,86 | %93,57 | %91,36 |
| `Stanza 1.15.0` *(`imst` tek paket)* | %86,77 | **%93,15** | %86,62 | %86,49 | %87,91 |

Ortak ilk 300 cümlelik yardımcı örneklemde doğal UD etiketi üreten `kokek` ile yaklaşık tür eşlemeli morfolojik çözümleyicilerin (`deney1_morfoloji.json`, `12.296` token) kıyası (`Stanza 1.15.0` ve `Trankit 1.1` tam `49.637` tokenlık CPU/GPU kıyası yukarıdaki UD 2.18 tablosundadır):

| Araç | BOUN | IMST *(eğitimde yok)* | Kenet | Penn | Token/sn *(300 cümle tek koşu)* |
|---|---:|---:|---:|---:|---:|
| **kokek** | **%89,78** | **%90,91** | **%91,58** | **%91,96** | `51.596–57.785` *(tam UD 5-koşu: `75.500`)* |
| `akana-core 0.11` *(yaklaşık tür eşlemesi)* | %78,65 | %81,10 | %83,00 | %78,54 | `72.514–79.915` |
| `Zemberek 0.17.1` *(yaklaşık tür eşlemesi)* | %79,02 | %80,25 | %82,46 | %76,43 | `8.561–8.858` |
| `Zemberek 0.18.0` *(yaklaşık tür eşlemesi)* | %77,80 | %80,10 | %81,54 | %77,06 | `17.262–22.546` |

- **Eğitim kapsamı ve eşleşen nöral üstünlük:** `kokek` BOUN, Kenet ve Penn'in eğitim/geliştirme bölümlerini gördü; `IMST` ve `handtagged` veriyi görmedi (`IMST` satırı tamamen bağımsızdır: MWT tam testte **%90,09**). Her ağaç bankasının kendi UD 2.18 eğitim kümesiyle eğitilmiş eşleşen `Stanza 1.15.0` paketleri toplam UPOS'ta `kokek`'in **`+1,65` puan önündedir** (**`%93,01`** vs `%91,36`, $p_{\mathrm{Holm}} = 1{,}9 \times 10^{-49}$; `BOUN` `+3,30`, `IMST` `+3,06`, `Penn` `+0,63`, `Kenet` `+0,35` puan; dördü de Holm sonrası anlamlı); tek `imst` paketiyle çalıştırıldığında ise `Stanza` diğer üç ağaçta alan-dışı kalır (`%87,91`). `Trankit 1.1` de `IMST` ile eğitilmiştir (`IMST` UPOS **%94,35** / **%94,36**, 4-küme mikro `%86,27`).
- `Zemberek` ve `akana-core` doğal UD etiketi üretmez; satırları kendi türlerinden yaklaşık eşlemedir (`SCONJ`, `SYM` ve çoğu `AUX` hiç üretilmez).
- `cumle_tam` içinde `Analiz::son_tur()` türemiş sözcük türü ve sözlük kök doğrulaması kullanıldığından seçilen okuma UPOS etiketiyle hizalanır (`"Önemli bir karar aldı."` → `önem+li`, `tur = Isim`, `son_tur = Sifat`, `govde = önemli`, `lemma = önemli`, `upos = ADJ`; `"Oda temizleşti."` → `temiz+leş+ti`, `tur = Sifat`, `son_tur = Fiil`, `govde = temizleş`, `lemma = temizleş`, `upos = VERB`).
