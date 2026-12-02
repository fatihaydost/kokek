# kokek

> **Türkçe:** Bu belgenin Türkçe aslı için bkz. **[Türkçe README](README.md)** · **Live Browser Laboratory:** **[fatihaydost.github.io/kokek](https://fatihaydost.github.io/kokek/)**

**kokek** is a zero-dependency, zero-copy (`KKL1`/`KKM1`/`KKN1`) Turkish morphological analyzer, text normalizer, contextual deasciifier, spellchecker, bidirectional generator (`generate`/`attach`), single-pass tokenizer, derivation-preserving stemmer, and exact-Viterbi contextual disambiguator written from scratch in Rust (`#![forbid(unsafe_code)]`, `Clone + Send + Sync`), with a zero-dependency **CLI** (`kokek-cli`) and native bindings for **Tantivy**, **Python (PyO3 `abi3` + `kokek.compat`)**, and **WebAssembly (browser & Node.js)**. It decomposes inflected and derived Turkish words into both deep dictionary roots and derivation-preserving stems, resolves sentence-level ambiguity, normalizes noisy text, restores missing diacritics, and powers high-recall, high-precision Turkish full-text search and RAG pipelines:

```text
kitaplarımızdan → kitap+lar+ımız+dan   (root: kitap · stem: kitap · A3pl, P1pl, Abl)
kulaklığım      → kulak+lığ+ım         (root: kulak · stem: kulaklık · P1sg)
Kitapları       → kitap+lar+ı          (in sentence: "Kitapları okuyamadım." → A3pl, Acc)
```

**Architecture & v0.3 Docs:** [ARCHITECTURE.md](ARCHITECTURE.md) · [GLOSSARY.md](GLOSSARY.md) · [docs/V03_BENCHMARKS.md](docs/V03_BENCHMARKS.md) · [docs/specs/](docs/specs/) · [docs/LRE_V03_NOTES.md](docs/LRE_V03_NOTES.md)

---

## Why Morphological Search Matters in Turkish

Turkish is heavily agglutinative and morphophonemic. Standard suffix-stripping stemmers struggle on real Turkish search workloads not because they over-stem, but because surface mutations and complex verb morphology cause massive **under-stemming**:

- **Consonant lenition (*ünsüz yumuşaması*):** Voiceless stops soften before vowel-initial suffixes (`kitap` + `-ı` → **`kitabı`**, `kulaklık` + `-ım` → **`kulaklığım`**, `ağaç` + `-tan` vs `ağacın`). Without morphophonemic recovery, a query for `kitap` misses `kitabı`.
- **Vowel syncope (*ünlü düşmesi*):** High vowels in two-syllable stems drop under inflection (`gönül` → **`gönlümüzden`**, `ağız` → **`ağzı`**).
- **Complex verbal inflection & negation:** Negation, inability, causative, passive, tense, and person stack onto verb roots (**`okuyamadım`** → `oku+yama+dı+m` → root **`oku`**; **`okutturdu`** → `oku`).
- **Deep roots (`root` / `kok`) vs. derivation-preserving stems (`stem` / `govde`):** Deep root extraction maximizes recall (`okuyucular → oku`), whereas derivation-preserving stemming strips inflectional suffixes while keeping derivational meaning intact (**`kulaklığım`** → stem **`kulaklık`** *headphones* vs. root **`kulak`** *ear*; **`gözlükçüler`** → stem **`gözlükçü`** *opticians* vs. root **`gözlük`** *glasses*; **`okuyucular`** → stem **`okuyucu`** *readers* vs. root **`oku`** *read*). `kokek` provides both natively across Rust, Tantivy, Python, and WebAssembly.
- **Exact Viterbi contextual disambiguation:** Surface forms routinely admit multiple roots or analyses. In `"Kitapları okuyamadım."` (*I couldn't read the books*), `Kitapları` is plural accusative (`kitap+lar+ı`, `A3pl+Acc`) rather than 3rd-person possessive; homographs like **`yüz`** (*face* / *100* / *swim* / *flay*) or **`doğadan`** (`doğa`, *nature*) vs **`doğdu`** (`doğ`, *rise/be born*) are jointly disambiguated across the sentence via exact Viterbi decoding (`Analyzer::disambiguate`).
- **English-keyboard / ASCII queries (`flexible` / `esnek`):** Users frequently type Turkish search queries without diacritics (**`"yeni urun fiyatlari"`** → `["yeni", "ürün", "fiyat"]`, **`"kitabini"`** → `kitap+ı+nı`, **`"gözluk"`** → `gözlük`, **`"isiktan"`** → `ışık`, **`"kulakligim"`** → root `kulak` / stem `kulaklık`, **`"gonlumuzden"`** → `gönül`). `kokek` resolves ASCII-folded tokens via an indexed `ascii_govdeler` stem table, full Turkish vowel/consonant harmony verification, and surface context restoration—without $2^k$ character branching (`93.16%` on `TrMor2018 <DOC>` `100% ASCII`, and `98.24%` @ `33.4 µs` on `TrMorphTester` hard `k ≥ 7` words).
- **Unapostrophized foreign & technical terms (OOV):** Real-world developer and product text attaches Turkish case suffixes directly to foreign names (**`"Dockerdan"`** → `docker`, **`"podcastleri"`** → `podcast`). `fallback_root` (`yedek_arama_koku`) strips high-precision Turkish nominal suffix chains while leaving bare technical identifiers (**`"claude"`**, **`"vscode"`**, **`"sqlite"`**, **`"kotlin"`**) intact, and `add_dictionary` (`sozluk_ekle`) registers custom domain roots (`"Togg [P:Prop]"`, `"fintek"`, `"logla [P:Verb]"`) at runtime.

> **Measured note on Turkish Snowball:** Across `163,078` inflected words in `TrMorphTester` (`136,531` unambiguous single-root words), Tantivy's Turkish Snowball stemmer maintains `99.3%` pair precision (only `0.7%` false merges), **yet reduces only `3.0%` of same-root word pairs to a common term—missing `97.0%` of valid morphological matches**.

---

## Key Highlights & v0.3 Zero-Copy Architecture

- **Zero-copy `KKL1` + `KKM1` binary engine (`0` runtime deps, `#![forbid(unsafe_code)]`, `0` prod `.unwrap()`):** Precompiled `crates/kokek-core/data/lexicon.kkl1` and `i16`-quantized `crates/kokek-{core,ud-data}/data/*.kkm1` models (`0.0000 pp` prediction delta vs legacy `f32` `.bin`) drop cold `Analyzer::new()` (v0.3 baseline) to **`0.597–0.628 ms` / `3.48–3.61 MB` `VmHWM`** (`~174–181×` faster, `~18×` lower RSS), cold `tokenize::sentences()` to **`8.1 µs`** (`584×` faster), cold derived `stem("okuyucular")` to **`0.8 µs` / `4.69 MB`** (`~200,000×` faster), and full cold UD init (`--features ud`) to **`1.13–1.33 ms` / `8.72–8.82 MB`**, while lifting `examples/hiz` throughput to **`75,632 tok/s`** at **`14.2 MB` RSS** (`5.1×` lower RSS). Full before/after measurements: [docs/V03_BENCHMARKS.md](docs/V03_BENCHMARKS.md).
- **Zemberek 0.17.1 morphotactic parity on a static CSR automaton:** Exact candidate-set match (`1,293,700 / 1,293,700`, `100.00%`, `1,776,947` TP, `0` extra, `0` missing) across `TrMorphTester` (`163,112` words) and `1.13M+` generated nominal and verbal forms, using a read-only `.rodata` CSR transition table + `PronounMask(u64)`.
- **Bidirectional `generate()`, smart `attach()`, and linguistic primitives:** The same CSR automaton and phonology engine synthesize surface forms (`generate("kitap", Pos::Noun, &[A3pl, P1pl, Abl])` → `"kitaplarımızdan"`), attach TDK-compliant suffixes to numerals, abbreviations, proper nouns, common words, and OOV terms (`attach("1923", &SuffixSpec::parse("da")?)` → `"1923'te"`, `"TBMM'ye"`, `"saatte"`), split syllables (`syllabify`, `syllabify_strict`), decompose compounds (`split_compound`), restore diacritics (`restore_diacritics`), and emit weight-free UD v2 morphological features (`Analysis::to_ud_feats()` → `UdFeats`, pure `MIT OR Apache-2.0`).
- **Three indexing granularities:** Deep dictionary roots (`root`: **`78.87`** 3-dataset / `3,132`-query clean micro nDCG@10; Two-Stage **`78.86`**), derivation-preserving stems (`stem`: **`78.89`** micro nDCG@10, **`88.01`** on `TQuAD-2`), and opt-in Universal Dependencies lexicalized lemmas (`disambiguate_lemma`), UPOS tags (`disambiguate_upos`), joint disambiguation (`disambiguate_full`), and derived part-of-speech tracking (`Analysis::derived_pos`, e.g., `önem+li`: `Noun → Adjective`).
- **Pure `MIT OR Apache-2.0` default (`default = []`):** `kokek` and `kokek-core` ship pure permissive by default (`lexicon.kkl1` + `secim.kkm1` + rule-based `UdFeats`, zero `CC BY-SA 4.0` weights). Opt-in `features = ["ud"]` adds `CC BY-SA 4.0` `lemma.kkm1` & `upos.kkm1`; optional `serde` and `rayon` features are also available.
- **Zero-dependency WASM & Live Search Laboratory (`demo/`):** Compiled directly to `wasm32-unknown-unknown` over a plain C ABI without `wasm-bindgen` (`v0.5` full binary: **`3,930,098 B` raw / `2,288,426 B` `gzip -9`**, slim: **`2,293,670 B` raw / `1,158,555 B` `gzip -9`**; historical `v0.3` S7 baseline: `3,604,793 B` raw / `2,133,984 B` `gzip -9`, Node.js cold `load()` **`9.62 ms`**, first `analyzeText()` **`2.45 ms`**, O(1) `resetDictionary()` **`0.032 ms`**). Try the hosted interactive laboratory at **[https://fatihaydost.github.io/kokek/](https://fatihaydost.github.io/kokek/)**, or run it locally:

```bash
./tools/wasm.sh && python3 -m http.server -d demo 8080
# Open http://localhost:8080 in any modern browser
```

---

## Quickstart

> **Bilingual API & Compatibility Note:** All crates and bindings (`kokek`, `kokek-core`, `kokek-tantivy`, Python `kokek`, WebAssembly `kokek-wasm`) now share a unified **English primary API** (`Analyzer`, `Analysis`, `MorphemeId`, `Pos`, `SpanKind`, `UdFeats`, `generate`, `attach`, `syllabify`, `split_compound`, `restore_diacritics`), while zero-overhead Turkish compatibility aliases live in `kokek::tr`, `kokek_tantivy::tr`, and legacy Python/JS getters. Python also ships 1-line drop-in migration shims under `kokek.compat` (`zeyrek` and `TurkishStemmer`).

### 1. Rust (`kokek` & `kokek-norm`)

In `0.5.0`, `default = []` is pure `MIT OR Apache-2.0` (zero external runtime crates, zero `CC BY-SA 4.0` weights). Enable `norm` for `kokek-norm` text normalization (`MIT OR Apache-2.0`), or opt into `ud` only when you need `CC BY-SA 4.0` UD lemma/UPOS models from `kokek-ud-data` (`serde` and `rayon` are also optional):

```toml
[dependencies]
# Pure MIT OR Apache-2.0 default (lexicon.kkl1 + secim.kkm1 + rule-based UdFeats):
kokek = "0.5"

# Text normalization, contextual deasciification, and spellchecking (pure MIT OR Apache-2.0):
# kokek = { version = "0.5", features = ["norm"] }

# Optional features: `ud` (kokek-ud-data, CC BY-SA 4.0 lemma.kkm1 + upos.kkm1), `serde`, `rayon`
# kokek = { version = "0.5", features = ["ud"] }
```

```rust
use kokek::{
    AnalysisMode, Analyzer, CacheConfig, MorphemeId::*, Pos, SuffixSpec, fallback_root, syllabify,
};

// Zero-copy, O(1)-cloneable, thread-safe (`Clone + Send + Sync`) analyzer (< 0.7 ms cold load):
let mut analyzer = Analyzer::builder()
    .cache(CacheConfig::default())
    .add_dictionary("Togg [P:Prop]\nfintek\nlogla [P:Verb]")?
    .build()?;

// Inspect candidates, deep root, derivation-preserving stem, derived POS & weight-free UD FEATS:
for a in analyzer.analyze("kulaklığım") {
    println!(
        "{} | root={} stem={} ({:?} -> {:?}) | {}",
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

// Exact Viterbi disambiguation with English-keyboard / ASCII tolerance (`AnalysisMode::Flexible`):
let flex = analyzer.with_mode(AnalysisMode::Flexible);
let sent = flex.disambiguate(&["Gozlukculer", "kulakligimi", "isikta", "onardi", "."]);
assert_eq!(sent[0].as_ref().unwrap().root, "gözlük");
assert_eq!(sent[0].as_ref().unwrap().stem(), "gözlükçü");
assert_eq!(flex.root("kitabini"), "kitap");
assert_eq!(flex.search_roots("yeni urun fiyatlari"), ["yeni", "ürün", "fiyat"]);

// Bidirectional generation (`generate`), smart suffixing (`attach`), and linguistic helpers:
assert_eq!(analyzer.generate("kitap", Pos::Noun, &[A3pl, P1pl, Abl])?, ["kitaplarımızdan"]);
assert_eq!(analyzer.attach("1923", &SuffixSpec::parse("da")?), "1923'te");
assert_eq!(analyzer.attach("TBMM", &SuffixSpec::parse("a")?), "TBMM'ye");
assert_eq!(syllabify("kitaplarımızdan"), ["ki", "tap", "la", "rı", "mız", "dan"]);
assert_eq!(analyzer.split_compound("zeytinyağından"), Some(vec!["zeytin".into(), "yağ".into()]));
assert_eq!(
    analyzer.restore_diacritics("Ogrencilerimiz sirketin e-postasina kisa yanit yazdi."),
    "Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı."
);

// High-precision OOV suffix stripping for unapostrophized technical terms:
assert_eq!(fallback_root("Dockerdan"), "docker");
assert_eq!(fallback_root("claude"), "claude"); // bare ASCII identifiers stay untouched

// Zero-overhead Turkish compatibility module: `use kokek::tr::{Cozumleyici, CozumleyiciTrExt};`
analyzer.reset_dictionary(); // O(1) overlay reset
```

### 1b. Text Normalization, Deasciification & Spellchecking (`kokek-norm`, v0.5)

`kokek-norm` (`crates/kokek-norm/`, `#![forbid(unsafe_code)]`, zero external runtime deps, pure `MIT OR Apache-2.0`) pairs `kokek-core` with a single zero-copy `KKN1` artifact (`norm.kkn1`: `8.17 MB` raw / `6.87 MB` `gzip -9`). `Normalizer::new(&analyzer)` attaches the embedded model in **`0.031 ms`** (`0.628 ms` including `Analyzer::new()`, native Peak RSS **`21.16 MiB`**).

```rust
use kokek::Analyzer;
use kokek::norm::{
    CircumflexPolicy, DeasciifyOptions, NormalizeOptions, Normalizer, SpanOp,
};

let analyzer = Analyzer::new();
let norm = Normalizer::new(&analyzer);

// 1. Contextual deasciifier with configurable circumflex policy (Preserve / Restore / Strip):
assert_eq!(norm.deasciify("iyi aksamlar"), "iyi akşamlar");
let restore = DeasciifyOptions {
    circumflex: CircumflexPolicy::Restore,
    ..DeasciifyOptions::default()
};
assert_eq!(norm.deasciify_with("hikaye ruzgar", restore), "hikâye rüzgâr");

// 2. Full Semi-Markov span-lattice normalization with UTF-8 byte-offset edits:
assert_eq!(norm.normalize("tabiki evde kaldım"), "tabii ki evde kaldım");
let detailed = norm.normalize_detailed("tabiki evde kaldım", NormalizeOptions::default());
assert_eq!(detailed.edits.len(), 1);
assert_eq!(detailed.edits[0].op, SpanOp::Split);

// 3. Isolated and context-ranked spellchecking:
assert!(norm.check_spelling("kitap"));
assert!(!norm.check_spelling("ktiap"));
assert_eq!(norm.suggest("ktiap", 3)[0].word, "kitap");
let ctx = norm.suggest_in_context(&["iyi", "aksamlar"], 1, 5);
assert_eq!(ctx[0].word, "akşamlar");

// Turkish aliases: `use kokek::norm::tr::{Normallestirici, NormallestiriciTrExt};`
```

To build without embedded weights (for `wasm32-unknown-unknown` or external model loading), use `kokek-norm = { version = "0.5", default-features = false }` and load `norm.kkn1` via `NormalizationModel::from_file` or `NormalizationModel::from_vec` with `Normalizer::with_model`. *(Cross-channel `SpanOp` casing: Rust `serde`, `kokek-cli` JSON, and `kokek-wasm` JSON emit **PascalCase** — e.g. `"Split"`, `"InformalVerb"`, `"ProperCasing"` — whereas Python `SpanEdit.op` emits canonical **`snake_case`** — e.g. `"split"`, `"informal_verb"`, `"proper_casing"` — while accepting both in `SpanEdit(...)`.)*

### 1c. Command-Line Interface (`kokek-cli`)

`kokek-cli` (`crates/kokek-cli/`, zero external runtime deps, `#![forbid(unsafe_code)]`, `MIT OR Apache-2.0`, `default = ["norm"]`) exposes morphology subcommands alongside `deasciify`, `normalize`, `spell`, and `KKN1`-aware `inspect`:

```bash
kokek deasciify "iyi aksamlar"
kokek deasciify --circumflex restore "hikaye ruzgar"
kokek normalize -f json "tabiki evde kaldım"
kokek spell --context "iyi aksamlar"
kokek inspect crates/kokek-norm/data/norm.kkn1
```

Build with `--no-default-features` for a morphology-only CLI without `kokek-norm`.

### 2. Tantivy (`kokek-tantivy`)

`kokek-tantivy` (`#![forbid(unsafe_code)]`, pure `MIT OR Apache-2.0`) provides **deep-root** and **derivation-preserving stem** indexing and query modes for Tantivy `0.27` with an English primary API (`TokenizerMode`, `register`, `register_stem`, `register_two_stage`, `query_parser_flexible`, `query_parser_stem_flexible`) and zero-overhead Turkish aliases in `kokek_tantivy::tr`:

1. **Disambiguated single root (`register`) & derivation-preserving stem (`register_stem`):** Emits one exact-Viterbi disambiguated root (`kulaklığım → kulak`) or derivation-preserving stem (`kulaklığım → kulaklık`, `okuyucular → okuyucu`) per token, plus `fallback_root` for OOV words (`"Dockerdan" → docker`); works directly with phrase queries and `QueryParser::for_index`.
2. **Two-stage all-roots / all-stems (`register_two_stage` / `register_stem_two_stage`):** Indexes all valid morphological and OOV root/stem candidates at the same token position and queries with a single term (`query_parser` / `query_parser_stem`) for maximum recall (`100%`).
3. **ASCII-tolerant query parsers (`query_parser_flexible` / `query_parser_stem_flexible`):** Match both standard Turkish queries and ASCII-typed queries (`"yeni urun fiyatlari"`, `"isiktan"`, `"kulakligim"`, `"gözluk"`, `"kitabini"`, `"bakanligin"`) against single-term or two-stage indexes; `*_with` variants accept a custom `Analyzer`.

```rust
use tantivy::collector::TopDocs;
use tantivy::schema::{IndexRecordOption, Schema, STORED, TextFieldIndexing, TextOptions};
use tantivy::{doc, Index};

fn main() -> tantivy::Result<()> {
    let mut sb = Schema::builder();
    let opts = TextOptions::default().set_stored().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(kokek_tantivy::TOKENIZER_NAME) // Register "kokek" tokenizer on the field
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let body = sb.add_text_field("body", opts);
    let title = sb.add_text_field("title", STORED);
    let index = Index::create_in_ram(sb.build());

    // Register derivation-preserving stem analyzer (or `register(&index)` for deep roots):
    kokek_tantivy::register_stem(&index);

    let mut writer = index.writer(50_000_000)?;
    writer.add_document(doc!(
        title => "Service Note",
        body => "Parlak ışıktan sonra gözlükçüler kablosuz kulaklığımı onardı."
    ))?;
    writer.commit()?;

    // Parse queries with English-keyboard / ASCII tolerance (`flexible`):
    let parser = kokek_tantivy::query_parser_stem_flexible(&index, vec![body]);
    let reader = index.reader()?;
    let searcher = reader.searcher();

    let query = parser.parse_query("isiktan kulakligim")?; // Matches "ışıktan" & "kulaklığımı"
    let hits = searcher.search(&query, &TopDocs::with_limit(5).order_by_score())?;
    assert_eq!(hits.len(), 1);
    Ok(())
}
```

**Measured Tantivy Retrieval & `163k` Lexicon Throughput (`Intel Core i5-11400H`):**

- **Standard Turkish query accuracy (`examples/kiyas`, `25` queries):** `kokek` single-root **`24/25`** (`96.0%` recall, `100.0%` precision) · `kokek` two-stage **`25/25`** (`100.0%` recall, `92.6%` precision) vs Tantivy Turkish `Snowball` **`17/25`** (`68.0%` recall, `94.4%` precision; misses verbal inflections like `okumak ↛ okuyamadı` and uppercase `Irmak → irmak`).
- **ASCII / English-keyboard query accuracy (`examples/kiyas`, `14` queries):** `kokek` (`esnek`) **`14/14` (`100.0%` recall, `100.0%` precision)** vs Tantivy Turkish `Snowball` **`5/14` (`35.7%`)**.
- **`TrMorphTester` lexicon benchmark & indexing throughput (`cargo run --release -p kokek-tantivy --example kume_kiyas -- veri/kume.tsv`, `163,078` words, `16` words/doc, single writer thread, `taskset -c 5` 5-run median `[min–max]`):** `kokek` reaches **`100.0% / 100.0%`** pair recall/precision on `136,531` single-root words and **`85.4%`** (`secimli`, **`43,249`** `[40,295–43,722]` words/s) / **`100.0%`** (`iki aşamalı`, **`48,947`** `[46,401–49,265]` words/s) gold root coverage across all words, vs `Snowball` **`3.0%`** same-root pair recall (`99.3%` precision, **`477,091`** `[469,005–492,776]` words/s).
- **Real news corpus indexing throughput (`TTC-4900 × 2`: `9,800` articles, `2,633,242` whitespace words, single writer thread, `taskset -c 5` 5-process median `[min–max]`):** `kokek` (`iki aşamalı`) indexes at **`243,902`** `[243,354–246,847]` words/s (`908` docs/s; `4.77×` slower than `Snowball`) and `kokek` (`seçimli`) at **`160,837`** `[159,561–161,674]` words/s (`599` docs/s; `7.24×` slower), vs `Snowball` at **`1,164,121`** `[1,145,386–1,183,267]` words/s (`4,332` docs/s).

### 3. Python (`kokek` & `kokek.compat`)

Built with PyO3 (`abi3`, Python ≥ 3.10, `#![forbid(unsafe_code)]`, 0 prod `.unwrap()`) and embedded PEP 561 `.pyi` stubs (`mypy --strict` clean) returning pure English `SpanKind`/`Pos` literals alongside backward-compatible Turkish getters (`tur`/`son_tur`). All calls release the GIL (`Analyzer` is thread-safe), `analyze_text_batch` / `search_roots_batch` / `search_stems_batch` process entire corpora in a single GIL-release pass, and **`kokek.compat`** ships 1-line drop-in adapters for `zeyrek` and `TurkishStemmer`:

```bash
maturin build --release --manifest-path python/Cargo.toml -o target/wheels
```

```python
import sqlite3
from kokek import Analyzer, Normalizer, fallback_root

# Initialize with optional custom dictionary entries:
a = Analyzer(dictionary="Trendyol [P:Prop]\nTogg [P:Prop]\nfintek")

# 0. v0.5 text normalization, deasciification & contextual spelling (shares `Analyzer` lexicon):
n = Normalizer(analyzer=a)
assert n.deasciify("iyi aksamlar") == "iyi akşamlar"
assert n.normalize("tabiki evde kaldım") == "tabii ki evde kaldım"
res = n.normalize_detailed("tabiki evde kaldım")
assert res.edits[0].op == "split"
assert not n.check_spelling("ktiap")
assert n.suggest_in_context(["iyi", "aksamlar"], 1, max_results=3)[0].word == "akşamlar"

# 1. Full sentence segmentation, contextual root, stem, UD lemma, UPOS, UD FEATS & O(1) char spans:
text = "Gözlükçüler kulaklığımı onardı. Ankara'ya 1923'te gittik."
for sent in a.analyze_text(text):
    for tok in sent:
        assert text[tok.start:tok.end] == tok.text  # Exact Python character offsets
        print(tok.text, tok.root, tok.stem, tok.lemma, tok.upos)

# 2. v0.3 bidirectional generation, smart suffixing, syllabification, compounds & restoration:
assert a.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"]) == ["kitaplarımızdan"]
assert a.attach("1923", "da") == "1923'te"
assert a.syllabify("kitaplarımızdan") == ["ki", "tap", "la", "rı", "mız", "dan"]
assert a.split_compound("zeytinyağından") == ["zeytin", "yağ"]
assert a.restore_diacritics("Ogrencilerimiz kitabini okudu.") == "Öğrencilerimiz kitabını okudu."

# 3. Deep root (`root`) vs. derivation-preserving stem (`stem`) + GIL-free batch BM25 streams:
assert a.root("kulakligim", flexible=True) == "kulak"
assert a.stem("kulakligim", flexible=True) == "kulaklık"
assert fallback_root("Dockerdan") == "docker"

docs = ["Dockerdan konteyner indirdik, kitabı okuduk.", "Okuyucular yeni kulaklığımı beğendi."]
bm25_roots = a.search_roots_batch(docs)  # ~195.7k tok/s (TrMor2018 <DOC> single-core PyO3 ref)
bm25_stems = a.search_stems_batch(docs)  # ~196.1k tok/s (preserves "okuyucu", "kulaklık")

# 4. 1-line drop-in migration shims for existing `zeyrek` and `TurkishStemmer` codebases:
from kokek.compat import zeyrek
from kokek.compat.turkish_stemmer import TurkishStemmer

z = zeyrek.MorphAnalyzer()
parses = z.analyze("Kitaplarımızdan okuduk.")
stemmer = TurkishStemmer()
assert stemmer.stem("kitaplarımızdan") == "kitap"

# 5. SQLite FTS5 with derivation-preserving stems + ASCII query tolerance:
db = sqlite3.connect(":memory:")
db.execute("CREATE VIRTUAL TABLE docs USING fts5(raw_text, stems, tokenize='unicode61')")
doc = "Parlak ışıktan sonra gözlükçüler kulaklığımı onardı."
db.execute("INSERT INTO docs VALUES (?, ?)", (doc, " ".join(a.search_stems(doc))))
query = " ".join(a.search_stems("isiktan kulakligim", flexible=True))  # -> "ışık kulaklık"
hits = db.execute("SELECT raw_text FROM docs WHERE stems MATCH ? ORDER BY bm25(docs)", (query,)).fetchall()
assert len(hits) == 1
```

See [python/README.md](python/README.md) for `bm25s` / `rank-bm25` / `SQLite FTS5` recipes and the complete English ↔ Turkish alias reference.

### 4. WebAssembly / JS & TS (`kokek-wasm`)

Zero `wasm-bindgen` and zero JS runtime dependencies (`MIT OR Apache-2.0`). Runs in modern browsers and Node.js (≥ 18) with bundled TypeScript declarations (`kokek.d.ts`). In `v0.5`, the full WASM binary adds lazy-loaded `norm.kkn1` support (`0 B` embedded weights; **`12.44 MiB`** WASM linear memory with `norm.kkn1` loaded, well under the `40 MiB` budget), while `wasm/kokek_wasm_slim.wasm` remains untouched at **`2,293,670 B`** (`< 2.3 MB`). In the live demo ([fatihaydost.github.io/kokek](https://fatihaydost.github.io/kokek/)), the **"Normalleştirme"** tab fetches `./norm.kkn1` only on first activation (zero bytes fetched on initial page load) and runs Full Normalization, Deasciifier, and Contextual Spelling directly in the browser:

```js
import { load } from "kokek-wasm"; // or "./wasm/kokek.js" in static browser setups (alias: `yukle`)

// Load WASM + zero-copy KKL1/KKM1 assets (auto-resolves bundled kokek_wasm.wasm):
const a = await load(undefined, {
  dictionary: "Docker [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]",
});

// v0.5 lazy-loaded KKN1 normalizer (fetches `./norm.kkn1` on demand; unavailable on `slim`):
await a.loadNormalizer();
console.log(a.deasciify("iyi aksamlar"));                     // -> "iyi akşamlar"
console.log(a.normalize("tabiki evde kaldım"));               // -> "tabii ki evde kaldım"
console.log(a.normalizeDetailed("tabiki evde kaldım").edits);
console.log(a.checkSpelling("ktiap"));                        // -> false
console.log(a.suggestInContext(["iyi", "aksamlar"], 1, 3));   // -> [{ word: "akşamlar", ... }]
a.unloadNormalizer();

// Full contextual disambiguation with ASCII keyboard tolerance (`flexible: true`):
const analysis = a.analyzeText("Ogrencilerimiz kitabini isikta okudu.", { flexible: true });
console.log(a.searchRoots("yeni urun fiyatlari", { flexible: true })); // -> ["yeni", "ürün", "fiyat"]

// Deep roots vs. derivation-preserving stems & v0.3 generation/helpers:
console.log(a.searchStems("Gözlükçüler kulaklığımı onardı."));        // -> ["gözlükçü", "kulaklık", "onar"]
console.log(a.root("kulakligim", { flexible: true }));                // -> "kulak"
console.log(a.stem("kulakligim", { flexible: true }));                // -> "kulaklık"
console.log(a.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"]));    // -> ["kitaplarımızdan"]
console.log(a.attach("1923", "da"));                                  // -> "1923'te"
console.log(a.restoreDiacritics("Ogrencilerimiz kitabini okudu."));   // -> "Öğrencilerimiz kitabını okudu."
a.resetDictionary();                                                  // O(1) overlay drop (~0.032 ms)

// One-liner hooks for MiniSearch (contextual stem BM25 indexing + ASCII-tolerant queries):
const miniSearch = new MiniSearch({
  fields: ["title", "body"],
  tokenize: (text) => a.searchStems(text),                                  // Preserves TF & derivations
  searchOptions: { tokenize: (q) => a.searchStems(q, { flexible: true }) }, // ASCII query support
});

// One-liner custom tokenizer hook for Orama (`@orama/orama`):
const oramaDb = await create({
  schema: { title: "string", body: "string" },
  components: {
    tokenizer: {
      language: "turkish",
      normalizationCache: new Map(),
      tokenize: (text) => a.searchStems(text, { flexible: true }),
    },
  },
});
```

See [wasm/README.md](wasm/README.md) for complete `MiniSearch`, `Orama`, and `FlexSearch` integration snippets plus English ↔ Turkish aliases, and **[https://fatihaydost.github.io/kokek/](https://fatihaydost.github.io/kokek/)** for the live in-browser WASM showcase.

---

## Benchmarks & Evaluation

All latency, memory, and throughput measurements were collected on an **11th Gen Intel Core i5-11400H** (**Tiger Lake-H / Willow Cove**, single-core pinned via `taskset -c 5`), with GPU neural baselines evaluated on an **NVIDIA GeForce RTX 3050 Laptop GPU**. For v0.3 before/after startup, RSS, quantization fidelity (`0.0000 pp` delta), and WASM footprint measurements against the frozen `430af6a` baseline, see [docs/V03_BENCHMARKS.md](docs/V03_BENCHMARKS.md).

### 0. v0.5 Normalization, Deasciification & Spellchecking (Sealed Run 3 `c3860fe5` vs Live Zemberek `0.20.1`)

Measured under a zero-leakage locked evaluation protocol (`Intel Core i5-11400H`, `taskset -c 5`, 5 independent cold-process medians for `kokek-norm` speed/startup/RSS, `CacheConfig::Disabled` on `typos_4000`) comparing sealed Run 3 `norm.kkn1` (`SHA-256: c3860fe5...`) side-by-side against live `Zemberek 0.20.1`. *(`Zemberek 0.20.1` throughput and init times come from a single `taskset -c 5` JIT-warmed run via `tools/zemberek-norm-olcum.sh`, and `664 MiB` RSS comes from the `2026-11-29` baseline.)*

| Metric | `kokek-norm` (Run 3) | `Zemberek 0.20.1` | Notes |
|---|---:|---:|---|
| Spellchecker `typos_4000` (ctx, Top-1 / Top-5 CI) | **`89.22%` / `95.45%`** | `55.75%` / `62.18%` | `+33.47 pp` Top-1 lead (isolated: `88.30%` / `95.50%`) |
| Spellchecker median latency (`p50`, uncached) | `476.5 µs` | **`181.7 µs`** | isolated: `482.1 µs` |
| Normalizer throughput (fresh `Analyzer`, `#Turki$hTweets`) | **`18.5k tok/s`** | `2.5k tok/s` | **`7.4×`** (`18,522` `[17.9k–18.8k]`) |
| Deasciifier throughput (`#Turki$hTweets`) | **`82.8k tok/s`** | `15.5k tok/s` | **`5.4×`** (`82,784` `[80.5k–86.1k]`) |
| Cold startup (`Normalizer::new` / w/ `Analyzer`) | **`0.031 ms`** (`0.628 ms`) | `4,017 ms` | zero-copy `KKN1` attach |
| Native Peak RSS | **`21.16 MiB`** | `664 MiB` | **`31×`** lower memory |
| Model size (`norm.kkn1` raw / `gzip -9`) | **`8.17 MB` / `6.87 MB`** | JVM + 17.4 MB norm JAR (27.7 MB all JARs / 24.9 MB raw LMs) | single shared zero-copy artifact |
| WASM slim size / WASM linear memory w/ `norm.kkn1` | **`2,293,670 B`** / **`12.44 MiB`** | — | slim `< 2.3 MB` untouched; WASM `< 40 MiB` |
| `TrMor2018 <DOC> b%10==9` formal preservation | **`99.52%`** (`40,447/40,644`) | — | `53.3k tok/s` |
| `#Turki$hTweets` Deasc `Clean-IV` / `Foreign-keep` (CI) | **`99.49%`** CS / **`95.75%`** CI | `99.28%` CS / `89.96%` CI | ahead on both |
| `#Turki$hTweets` Norm `Clean-IV` (CS) / `Foreign-keep` (CS / CI) | **`99.36%`** / **`74.19%` / `88.17%`** | `99.29%` / `57.59%` / `87.93%` | ahead on both CS & CI |
| `#Turki$hTweets` Norm Pure Deascii (CS / CI) | `93.64%` / `93.68%` | **`95.92%` / `96.61%`** | `+2.20 pp` above standalone Deasciifier |
| `#Turki$hTweets` Deasc Pure Deascii (CS / CI) | `91.39%` / `91.48%` | **`96.72%` / `96.86%`** | social-media gap (see below) |
| `#Turki$hTweets` Norm `1 - WER` (CS / CI) | `87.33%` / `88.85%` | **`91.24%` / `93.09%`** | social-media gap (see below) |
| `#Turki$hTweets` Norm `Sent Exact` (CS / CI) | `42.40%` / `47.15%` | **`57.55%` / `65.50%`** | social-media gap (see below) |

**Social-media gap attribution & known `v0.5.0` caveats:**

- `kokek-norm` is trained strictly zero-leakage from clean modern web prose (`moganai/turkishfineweb2-cleaned` / `FineWeb-2 tur_Latn`, ODC-By 1.0) and the `TrMor2018` training split, with zero `#Turki$hTweets` exposure during training or tuning. On `#Turki$hTweets`, standalone Deasciifier Pure Deascii (`91.39% CS / 91.48% CI`, while full `Normalizer` reaches `93.64% CS / 93.68% CI`), Normalizer `1 - WER` (`87.33% CS / 88.85% CI` vs Zemberek `91.24% / 93.09%`), and `Sent Exact` (`42.40% CS / 47.15% CI` vs Zemberek `57.55% / 65.50%`) trail Zemberek `0.20.1`'s Twitter-tuned colloquial lexicons. The gap is concentrated in informal social tags: `accent` (`57.35%` vs `85.12%`), `int` (`46.86%` vs `79.17%`), `unint` (`31.17%` vs `57.31%`), `proper` CS (`38.78%` vs `59.75%`), and `joint` (`0.00%`).
- Known `v0.5.0` limitation: lowercase abbreviations absent from `S3` can be over-corrected by `Normalizer` (atomic `abbr` **`56.83% CI`**, pure `OOV-well_formed-abbr` **`68.1% CI`**; e.g., `tşk → TSK`, `fbi → FB'i`, `yrd → yerde`). This narrow edge case is tracked for `v0.5.1`.

### 1. Zemberek 0.17.1 Candidate-Set Parity (`tools/altin-veri.sh`)

Per-word candidate-set equivalence measured directly against `Zemberek 0.17.1` (`cargo run --release -p kokek-train --bin olc_kume`):

| Dataset | Words | Segmentations | Extra | Missing |
|---|---:|---:|---:|---:|
| `TrMorphTester` (HF) | 163,112 | 269,957 | 0 | 0 |
| Verb inflection (Zemberek generator, 100 roots) | 757,193 | 1,020,261 | 0 | 0 |
| Noun/adjective derivation (generator, 1,000 roots) | 207,004 | 231,154 | 0 | 0 |
| Verb derivation (generator, 200 roots) | 166,391 | 255,575 | 0 | 0 |
| Closed classes (roots × suffix patterns, `tools/kapali_aday.py`) | 88,515 | 11,350 | 0 | 7 (`#111` circumflex) |
| `TrMor2018` unique corpus words (real text) | 77,409 | 110,467 | 16 | 8 |
| Numeric tokens (number × suffix, `tools/sayi_aday.py`; corpus tokens) | 23,315 | 5,700 | 5 | 16 |

- Parity also holds at `100%` on larger generated sweeps (`2.17M` verbs, `620k` nouns, `482k` verb derivations), except for Zemberek's own generator/analyzer asymmetry on `âdemelma…` (`184` forms generated by Zemberek's generator that its own analyzer rejects).
- Hardware efficiency (`perf stat -e instructions:u` on `Intel Core i5-11400H` Tiger Lake-H / Willow Cove, single-core `taskset -c 5`, net of dictionary load): across `163,112` `TrMorphTester` words, **`139,606.2` (`~139.6k`) instructions/word** (`78,089.4` cycles/word, **`IPC = 1.79`**, `57,252` words/s), vs `akana-core 0.11` at **`153,058.2` instructions/word** (`102,664.9` cycles/word, **`IPC = 1.49`**, `43,485` words/s). Across `TrMor2018 <DOC>` sentences (`2,905` sentences, `40,644` total tokens): `kokek` runs at **`36,609.1` instructions/token** (`IPC = 1.43`, `176,704` tok/s) vs `akana-core 0.11` at `61,519.4` instructions/token (`IPC = 1.35`, `97,230` tok/s).
- Remaining corpus diffs are single-letter apostrophe forms (`O'nu`, `Z'ye`, not split by Zemberek's tokenizer), OOV circumflex proper nouns (`Mevlânâ'nın`), and `#111` (`hâlâ ≠ hal+a`, our sole intentional divergence from Zemberek 0.17.1).

### 2. Contextual Morphological Disambiguation (`TrMor2018`)

Evaluated on `TrMor2018` (`ai-ku`, MIT; Oflazer gold analyses: `34,673` sentences, `379,525` alphabetic tokens, `77,409` unique words; `python3 kiyas/olc.py`):

- **Primary document split (`<DOC>` index `% 10 == 9`, `32,784` tokens, `2,905` sentences — zero intra-document context leakage):**
  Embedded `secim.bin` exact Viterbi selected root accuracy: **`95.87%`** · LCS-aligned full morphological reading: **`93.64%`** (strict exact tag chain: **`90.64%`**; `cumle_acgozlu` greedy: `95.85%` root).
- **Sentence split & retrained leakage audit (`sent mod 10 = 9`, `3,467` sentences, `37,720` tokens):**
  Retraining the disambiguator on each split yields **`96.51%`** root (`94.36%` compatible full / `91.52%` strict full) on the deterministic sentence split vs **`95.85%`** root (`93.62%` compatible / `90.62%` strict) on the deterministic `<DOC>` split (`+0.65` pp root shift; across 5 random 80/10/10 seeds: `96.59 ± 0.12%` random sentence vs `96.32 ± 0.48%` `<DOC>`-grouped, `0.27` pp gap within seed spread). Out-of-domain controls shift by only `-0.10` to `+0.35` pp between the two test sets; all intrinsic evaluations enforce strict `<DOC>` separation.

Single-core (`taskset -c 5`, `Intel Core i5-11400H`) `TrMor2018` comparison (accuracy on `<DOC>` and sentence splits; throughput and load time reported as 5-independent-process **`median [min–max]`** with $\ge 2.0$ s processing time per run across all `34,673` `TrMor2018` sentences / `460,669` tokens, net of model load, `makale/deneyler/sonuclar/hiz_protokolu.json`; peak RSS from the accuracy-evaluation run on the `32,784`-token `<DOC>` test, the same source as Table 6 of the paper):

| Tool | Coverage | Oracle Ceiling | Selected Root (`<DOC>` Leak-Free) | Selected Root (Sentence Split) | Tokens/sec *(5-run median `[min–max]`)* | Speedup (`kokek`) | Load Time | Memory (RSS) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **kokek (Exact Viterbi, in-domain `secim.bin`)** | 98.88% | 97.09% | **95.87%** (93.64% aligned / 90.64% strict) | **96.51%** *(retrained)* | **166,970** `[164,760–167,455]` | baseline | 109 ms | 66 MB |
| **kokek (`cumle_acgozlu`)** | 98.88% | 97.09% | 95.85% | — | **178,485** `[170,051–181,009]` | `0.94×` *(greedy `1.07×` faster)* | 110 ms | 66 MB |
| **kokek (`lemma`)** | 98.88% | 97.09% | — | — | 135,931 `[134,777–137,472]` | `1.23×` | 111 ms | 66 MB |
| **kokek (`UD zero-shot`, out-of-domain weights)** | 98.88% | 97.09% | **93.01%** | 92.91% | 155,895 `[130,798–159,456]` | `1.07×` | 114 ms | 66 MB |
| `akana-core 0.11` (Rust) | 98.88% | 96.92% | 92.93% | 92.89% | 81,118 `[76,498–83,168]` | **`2.06×`** | 65 ms | 54 MB |
| `Zemberek 0.17.1` (Java, uncached / cached) | 98.89% | 97.09% | 93.61% | 93.96% | 24,260 `[22,424–24,942]` / 31,733 `[31,385–31,929]` | **`6.88×` / `5.26×`** | 1,291 / 1,227 ms | 247 / 278 MB |
| `Zemberek 0.18.0` (Java, Viterbi, uncached / cached) | 98.90% | 97.11% | 92.65% | 92.92% | 59,121 `[55,906–62,625]` / 72,845 `[71,003–83,728]` | **`2.82×` / `2.29×`** | 1,241 / 1,336 ms | 259 / 338 MB |
| `Zemberek 0.18.0 ignoreDiacritics` *(clean / 100% ASCII)* | 98.73% / 98.66% | 96.68% / 95.85% | 90.95% / 89.53% | — | — | — | — | — |

> **Training-Scope Transparency, `UD zero-shot` Control & 5-Run JVM JIT Protocol (`data/secim.bin`, ~1.99 MB, MIT):** `kokek`'s structured Viterbi averaged perceptron disambiguator is trained on the document-level `TrMor2018` `<DOC>` training split (`% 10 < 8`, with `handtagged` strictly excluded via lock). `Zemberek 0.17.1`, `Zemberek 0.18.0`, and `akana-core 0.11` ship their own external models and were not trained on `TrMor2018`; **`kokek` therefore holds an in-domain advantage on `TrMor2018`** (`95.87%`, $p < 10^{-37}$). When we run the **exact same `kokek` analyzer and lexicon with out-of-domain UD weights (`kokek UD zero-shot`)**, `<DOC>` root accuracy is **`93.01%`**—equivalent within $\delta = 1.0$ pp under document-clustered TOST ($p_{\mathrm{Holm}} = 8.4 \times 10^{-6}$; $\delta = 0.5$ pp $p_{\mathrm{Holm}} = 0.060$) to `akana-core 0.11` (`92.93%`) and outperforming `Zemberek 0.18.0` (`92.65%`, Holm $p < 10^{-4}$; `Zemberek 0.17.1`: `93.61%`). Under the 5-process $\ge 2.0$ s `taskset -c 5` throughput protocol (`460,669` tokens), once JVM C2 JIT compilation warms up, `kokek` (**`166,970` `[164,760–167,455]` tok/s, `109 ms` load, `66 MB` peak RSS in the evaluation run**; greedy **`178,485`** tok/s) runs **`2.82×` faster** than uncached `Zemberek 0.18.0` (**`59,121` tok/s**) and **`2.29×` faster** than warm-cache `Zemberek 0.18.0` (**`72,845` tok/s**, `3.92×–5.12×` lower peak RSS in the evaluation run; on the synthetic 12× self-repeated `<DOC> test × 12` loop of `487,728` tokens: `171,917` vs `76,542` / `138,049` tok/s → `2.25×` / `1.25×`), **`6.88×` / `5.26×` faster** than `Zemberek 0.17.1`, and **`2.06×` faster** than `akana-core 0.11` (`81,118` tok/s).

### 3. Flexible ASCII / English-Keyboard Tolerance (`TrMor2018 <DOC>` & `TrMorphTester k ≥ 7`)

- **Clean vs. `100% ASCII` (`TrMor2018 <DOC>`, `32,784` tokens):** `kokek (+flexible)` preserves **`95.77%`** accuracy on clean Turkish (only **`0.16%`** clean root corruption) and recovers **`93.16%`** on `100% ASCII` (`90.36%` on diacritic-bearing tokens; **`85.19%`** on `k ≥ 7`), accurately handling short and homograph ASCII forms (`"yeni urun fiyatlari"` → `["yeni", "ürün", "fiyat"]`, `"kitabini"` → `kitap`, `"gözluk"` → `gözlük`). Baselines on the same split:
  - `Zemberek 0.18.0 + GPA Deasciifier`: `91.68%` clean (`1.02%` corruption) → `91.64%` ASCII-100 (`77.78%` on `k ≥ 7`).
  - `akana-core 0.11 + Deasciifier`: `92.76%` clean → `91.20%` ASCII-100 (`57.04%` on `k ≥ 7`).
  - `Zemberek 0.18.0 ignoreDiacritics`: `90.95%` clean (corrupts `462` / **`3.033%`** of clean diacritic-bearing tokens, e.g., `üç → uç`, `iş → is`) → `89.53%` ASCII-100 (`77.78%` on `k ≥ 7`).
  - Non-tolerant (`100% ASCII`): standard `kokek` `51.63%`, standard `Zemberek 0.18.0` `50.37%`.
- **Hard `k ≥ 7` ambiguity slice (`TrMorphTester 163k`, `39,325` words with ≥7 ASCII-ambiguous letters, mean `k = 7.99`):** `kokek (+flexible)` maintains **`100.0%` candidate coverage and `98.24%` ASCII root recovery** at **`33.4 µs`/word** (`kok_esnek`: `33.41 µs`, `cozumle_ascii`: `21.31 µs`), whereas `akana-core 0.11 + Deasciifier` (capped at 64 combinations) drops to **`51.42%`** (`13.36%` at `k ≥ 10`) at **`475.8 µs`/word** (`475.81 µs`); `Zemberek 0.18.0 ignoreDiacritics` runs in `37.10 / 45.01 µs` while corrupting `3.033%` of clean diacritic tokens.

### 4. Universal Dependencies 2.18 Full Test (`40,738` Lemma / `49,637` UPOS) & Neural Baselines (`Stanza`, `Trankit`)

`data/lemma.bin` (~1.66 MB, `CC BY-SA 4.0`) and `data/upos.bin` (~1.49 MB, `CC BY-SA 4.0`) were trained **exclusively on `BOUN`, `Kenet`, and `Penn`** train/dev splits (`IMST` and `handtagged` are locked out by `assert!` at training time; **`UD_Turkish-IMST` is completely unseen / out-of-domain**). We evaluate against both the default single-package `Stanza 1.15.0` (`imst`) / `Trankit 1.1` (`turkish` IMST) setups and **treebank-matched in-domain `Stanza 1.15.0` packages** (`boun`/`kenet`/`penn`/`imst`, each trained on the matching UD 2.18 split; 1-CPU throughputs are 5-process `taskset -c 5` medians `[min–max]`):

| System | Hardware / Regime | Lemma (4-Set Micro) | IMST Lemma *(unseen by kokek)* | UPOS (4-Set Micro) | IMST UPOS | Throughput (tok/s) | Speedup (`kokek`) | Memory (RSS) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| **kokek (`cumle_tam`, clean)** | 1-CPU (`i5-11400H`) | **93.90%** *(macro 94.08%)* | **95.12%** | 91.36% *(macro 91.33%)* | 90.09% | **75,500** `[68,342–77,004]` | baseline | **81.7 MB** |
| **kokek (`cumle_tam +flexible`, clean)** | 1-CPU (`i5-11400H`) | 93.70% | 95.00% | 91.27% | 90.00% | 68,738 `[68,207–69,414]` | baseline | 81.9 MB |
| **kokek (`cumle_tam +flexible`, 100% ASCII)** | 1-CPU (`i5-11400H`) | **91.34%** | **92.58%** | **90.90%** | 89.60% | **47,552** *(single run)* | `117.0x` vs Stanza CPU | **79.5 MB** |
| `Stanza 1.15.0` *(matched packages: `boun`/`kenet`/`penn`/`imst`, in-domain)* | 4-CPU (`taskset 0–3`) | 93.02% *(macro 93.16%)* | 93.28% | **93.01%** *(macro 93.16%)* | 93.15% | 130.1 *(4-core)* | — *(4-core)* | 1,992.5 MB |
| `Stanza 1.15.0` (`imst` single package) | 1-CPU (`i5-11400H`) | 89.54% | 93.28% | 87.91% | 93.15% | 406.5 `[404.8–414.2]` | **`185.7x`** *(flex: `169.1x`)* | 2,311.6 MB |
| `Stanza 1.15.0` (`imst` model, clean / ASCII) | RTX 3050 GPU | 89.54% / 58.57% | 93.28% / 60.60% | 87.91% / 85.05% | 93.15% / 89.09% | 4,018.3 / 3,335.1 | **`18.8x`** *(flex: `17.1x`, ASCII: `14.3x`)* | 1,720.7 MB |
| `Trankit 1.1` (`turkish` IMST, XLM-R, clean / ASCII) | RTX 3050 GPU | 80.25% / 49.22% | 90.87% / 52.96% | 86.27% / 82.97% | **94.35%** / 88.10% | 4,275.1 / 4,005.7 | **`17.7x`** *(flex: `16.1x`, ASCII: `11.9x`)* | 2,545.9 MB |
| `Trankit 1.1` (`turkish` IMST, IMST-only) | 1-CPU (`i5-11400H`) | — | 90.87% *(IMST only)* | — | **94.36%** | 142.0 `[140.9–144.1]` | **`531.7x`** *(flex: `484.1x`)* | 2,646.1 MB |

- **Treebank-matched `Stanza 1.15.0` (`boun`/`kenet`/`penn`/`imst`) & adverse UPOS finding:** Against in-domain treebank-matched `Stanza 1.15.0` packages, `kokek` still leads on **Lemma** by **`+0.88` pp** (`93.90%` vs `93.02%`, token-paired exact McNemar, $p_{\mathrm{Holm}} = 7.5 \times 10^{-13}$; `BOUN` `+0.11` pp, $p_{\mathrm{Holm}} = 0.69$; `BOUN/IMST/Kenet/Penn`: `kokek` `93.91% / 95.12% / 93.15% / 94.13%` vs matched `Stanza` `93.80% / 93.28% / 92.24% / 93.31%`). On **UPOS**, however, treebank-matched neural `Stanza 1.15.0` **outperforms `kokek` by `+1.65` pp** (**`93.01%`** vs `91.36%`, $p_{\mathrm{Holm}} = 1.9 \times 10^{-49}$; `BOUN` `93.09%` vs `89.80%` [`+3.30` pp] and `IMST` `93.15%` vs `90.09%` [`+3.06` pp]; `Penn` `94.19%` vs `93.57%`, $p_{\mathrm{Holm}} = 0.0044$, and `Kenet` `92.22%` vs `91.86%`, $p_{\mathrm{Holm}} = 0.030$, are also significant). Under the UD 2.18 rule-based root-disambiguation speed protocol (`UD test × 6`, without emitting UD lemmas or MWT UPOS), `akana-core 0.11` runs at `89,841` `[87,184–91,105]`, `Zemberek 0.18.0` at `67,062` (cached `95,701`), and `Zemberek 0.17.1` at `28,817` (cached `32,989`) tok/s.
- **Rule/lexicon-based UD 2.18 full Lemma comparison (`40,738` tokens; BOUN / IMST / Kenet / Penn):**
  - **kokek (`lemma`, `data/lemma.bin`):** `93.91%` / **`95.12%`** / `93.15%` / `94.13%` (micro **`93.90%`** / macro **`94.08%`**)
  - `akana-core 0.11`: `91.22%` / `93.58%` / `90.34%` / `91.68%` (`91.44%` / `91.71%`)
  - `Zemberek 0.18.0`: `91.48%` / `93.77%` / `90.48%` / `88.61%` (`90.98%` / `91.09%`)
  - `kokek` (deep root, `TrMor` model): `92.14%` / `93.65%` / `89.54%` / `88.41%` (`90.73%` / `90.94%`)
  - `Zemberek 0.17.1`: `91.92%` / `93.10%` / `89.84%` / `88.05%` (`90.61%` / `90.73%`)
  (`IMST` is strictly out-of-domain for `kokek`, $p < 0.001$ vs all competitors; deep-root differs mainly on UD lexicalized conventions like `tarafından`/`içinde` vs `taraf`/`iç`. `Snowball` stems rather than lemmatizing.)

### 5. Universal Dependencies UPOS Tagging (`UD_Turkish` 2.18)

Full UD 2.18 test splits (`49,637` MWT surface tokens) comparing `kokek` (`crates/kokek-ud-data/data/upos.kkm1`, `0.0000`-pp quantization drift vs. intermediate `data/upos.bin`, `CC BY-SA 4.0`) against both treebank-matched in-domain `Stanza 1.15.0` packages (`boun`/`imst`/`kenet`/`penn`) and single-package `Stanza 1.15.0` (`imst`; see Section 4 above for full CPU/GPU throughput and `Trankit 1.1` at `86.27%`):

| Metric (`49,637` MWT surface tokens) | BOUN | IMST *(unseen by kokek)* | Kenet | Penn | Weighted Total |
|---|---:|---:|---:|---:|---:|
| `Stanza 1.15.0` *(matched packages: `boun`/`imst`/`kenet`/`penn`, in-domain)* | **93.09%** | **93.15%** | **92.22%** | **94.19%** | **93.01%** |
| **kokek (`upos.kkm1`)** | 89.80% | 90.09% | 91.86% | 93.57% | 91.36% |
| `Stanza 1.15.0` *(`imst` single package)* | 86.77% | **93.15%** | 86.62% | 86.49% | 87.91% |

Supplementary 300-sentence morphological analyzer comparison (`deney1_morfoloji.json`, `12,296` tokens including punctuation):

| Tool | BOUN | IMST *(unseen)* | Kenet | Penn | Tokens/sec *(300-sent single run)* |
|---|---:|---:|---:|---:|---:|
| **kokek** | **89.78%** | **90.91%** | **91.58%** | **91.96%** | `51,596–57,785` *(full UD 5-run: `75,500`)* |
| `akana-core 0.11` *(mapped POS)* | 78.65% | 81.10% | 83.00% | 78.54% | `72,514–79,915` |
| `Zemberek 0.17.1` *(mapped POS)* | 79.02% | 80.25% | 82.46% | 76.43% | `8,561–8,858` |
| `Zemberek 0.18.0` *(mapped POS)* | 77.80% | 80.10% | 81.54% | 77.06% | `17,262–22,546` |

> **Training-Scope Transparency & Matched Neural Lead (`data/upos.bin`, ~1.49 MB, CC BY-SA 4.0):** `kokek` was trained exclusively on `BOUN`, `Kenet`, and `Penn` train/dev splits; **`UD_Turkish-IMST` (`90.09%` full MWT test) is completely out-of-domain**. When each treebank is evaluated with its own in-domain `Stanza 1.15.0` package, neural `Stanza` leads `kokek` by **`+1.65` pp** overall (**`93.01%`** vs `91.36%`, $p_{\mathrm{Holm}} = 1.9 \times 10^{-49}$; `+3.30` pp on `BOUN`, `+3.06` pp on `IMST`, `+0.63` pp on `Penn`, `+0.35` pp on `Kenet`; all four significant after Holm), whereas running the default `imst`-only package drops `Stanza` out-of-domain on the other three treebanks (`87.91%`). `Trankit 1.1` also uses `IMST`-trained weights (**`94.35%`** / **`94.36%`** on `IMST`, `86.27%` 4-set micro). `Zemberek` and `akana-core` do not emit native UD tags; their rows reflect approximate inventory mapping (`SCONJ`, `SYM`, and most `AUX` tags are never emitted).

### 6. Token & Sentence Segmentation (`UD_Turkish` 2.18)

Token boundary / sentence boundary F1 across full UD 2.18 test splits (`python3 kiyas/bolut_olc.py`):

| F1 (Token / Sentence) | BOUN | IMST | Kenet | Penn |
|---|---:|---:|---:|---:|
| **kokek** | **98.96% / 92.96%** | **99.41% / 98.55%** | **100.00% / 97.28%** | **98.21% / 90.61%** |
| `Zemberek 0.18.0` | 98.94% / 90.98% | 99.32% / 96.82% | 100.00% / 97.10% | 97.89% / 90.60% |
| `Zemberek 0.17.1` | 98.94% / 90.82% | 99.32% / 97.04% | 100.00% / 97.10% | 97.95% / 90.42% |
| `akana-core 0.11` | 98.38% / 89.51% | 97.07% / 96.01% | 100.00% / 97.10% | 97.14% / 88.23% |

*Transparency note:* Abbreviation lists derive from Zemberek's TDK abbreviations; hyphenated and institutional edge cases in the UD test splits were inspected while refining boundary rules, giving `kokek` a slight rule-tuning advantage in this table.

### 7. Extrinsic BM25 Information Retrieval (3 Datasets / 3,132 Queries: `TQuAD-2`, `SciFact-TR`, `NFCorpus-TR`)

End-to-end BM25 (`nDCG@10`) across three independent Turkish benchmarks (`11,321` documents, `3,132` queries: `TQuAD-2` `2,509` q / `2,505` docs, `SciFact-TR` `300` q / `5,183` docs, `NFCorpus-TR` `323` q / `3,633` biomedical docs; the smaller `trmteb/tquad` v1 set is excluded because all `888` of its distinct questions also appear in `TQuAD-2`, avoiding double-counted queries) under clean Turkish and `100% ASCII` queries:

| Method | TQuAD-2 (Clean / ASCII) | SciFact-TR (Clean / ASCII) | NFCorpus-TR (Clean / ASCII) | 3-Set Macro (Clean / ASCII) | 3,132-Q Micro (Clean / ASCII) |
|---|---:|---:|---:|---:|---:|
| `Prefix-5 + ASCII-Fold` | 87.12 / **87.12** | **62.21** / **62.21** | 25.96 / 25.96 | **58.43** / **58.43** | 78.42 / **78.42** |
| `Prefix-5 (F5)` | 87.28 / 75.21 | 62.04 / 55.45 | 25.81 / 21.91 | 58.38 / 50.86 | 78.52 / 67.82 |
| **kokek Deep Root + ASCII-Fold** | 87.85 / 78.95 | 60.66 / 56.10 | 25.88 / 22.90 | 58.13 / 52.65 | 78.85 / 70.98 |
| **kokek Deep Root** *(standard)* | 87.91 / 68.73 | 60.46 / 50.48 | 25.74 / 19.77 | 58.04 / 46.33 | 78.87 / 61.93 |
| **kokek Deep Root** *(`+flexible`)* | 87.47 / 85.82 | 60.58 / 59.33 | 25.26 / 24.89 | 57.77 / 56.68 | 78.48 / 77.00 |
| **kokek Two-Stage All-Roots** *(standard)* | 87.93 / 68.80 | 60.26 / 50.65 | 25.68 / 19.69 | 57.96 / 46.38 | 78.86 / 62.00 |
| **kokek Two-Stage** *(`+flexible`)* | 87.47 / 85.92 | 60.42 / 59.17 | 25.21 / 24.84 | 57.70 / 56.64 | 78.46 / 77.06 |
| **kokek Stem** *(standard)* | **88.01** / 68.74 | 59.80 / 50.07 | 25.81 / 19.45 | 57.87 / 46.09 | **78.89** / 61.87 |
| **kokek Stem** *(`+flexible`)* | 87.59 / 86.00 | 60.09 / 58.44 | 25.34 / 24.98 | 57.67 / 56.47 | 78.53 / 77.07 |
| **kokek UD Lemma** *(std clean / `+flex` ASCII)* | 87.76 / 85.63 | 59.99 / 58.09 | 25.31 / 24.53 | 57.69 / 56.08 | 78.66 / 76.69 |
| `Zemberek 0.18.0` (Root) | 87.66 / 68.52 | 60.05 / 49.48 | **26.27** / 19.89 | 57.99 / 45.96 | 78.68 / 61.68 |
| `Zemberek 0.18.0` `ignoreDiac sym` | 87.17 / 85.80 | 60.55 / 59.87 | 26.21 / **26.13** | 57.98 / 57.27 | 78.33 / 77.16 |
| `akana 0.11.0` *(std clean / `+Deasciifier` ASCII)* | 87.43 / 86.06 | 60.44 / 59.26 | 25.23 / 24.32 | 57.70 / 56.55 | 78.43 / 77.13 |
| `BPE Subword (16k)` | 86.49 / 64.11 | 61.61 / 46.91 | 23.36 / 17.52 | 57.15 / 42.85 | 77.60 / 57.66 |
| `TurkishStemmer 1.3` | 86.50 / 66.90 | 58.39 / 48.66 | 25.20 / 19.24 | 56.70 / 44.93 | 77.49 / 60.24 |
| `Snowball Stemmer 3.1` | 86.26 / 69.54 | 58.84 / 49.92 | 24.36 / 19.19 | 56.49 / 46.22 | 77.25 / 62.47 |
| `Surface + ASCII-Fold` | 81.22 / 81.22 | 53.52 / 53.52 | 21.78 / 21.78 | 52.17 / 52.17 | 72.44 / 72.44 |
| `Surface` (unnormalized) | 81.29 / 63.93 | 53.00 / 44.22 | 21.47 / 17.74 | 51.92 / 41.96 | 72.41 / 57.28 |

- **Balanced summary (no overclaim):** On clean queries (`3,132` queries), the top systems are statistically indistinguishable ($p_{\mathrm{Holm}} \ge 0.83$): **`Prefix-5 + ASCII-Fold`** (`58.43`) and `Prefix-5` (`58.38`) lead unweighted 3-dataset macro `nDCG@10`—helped by foreign/biomedical loanwords in `SciFact-TR` (`62.21`) and `NFCorpus-TR` (`25.96`)—whereas **`kokek Stem`** (**`78.89`**, `88.01` on `TQuAD-2`), `kokek Deep Root` (`78.87`), and `kokek Two-Stage` (`78.86`) numerically lead `3,132`-query micro `nDCG@10` and significantly outperform `BPE 16k` (`77.60`), `TurkishStemmer` (`77.49`), `Snowball` (`77.25`), and `Surface` (`72.41`). Under `100% ASCII` queries, bag-of-words BM25 tolerates false conflation, so `Prefix-5 + ASCII-Fold` (`58.43` macro / `78.42` micro) leads significantly (`+1.36` micro over `kokek Stem +flexible`, $p_{\mathrm{Holm}} = 0.0022$, at the cost of `43.03%` co-root clustering collapse), while `kokek (+flexible)` recovers **`56.47–56.68` macro / `77.00–77.07` micro `nDCG@10`** (`89.68%–89.76%` micro `Recall@100`)—matching `akana + Deasciifier` (`56.55 / 77.13`) and symmetric `Zemberek 0.18 ignoreDiac` (`57.27 / 77.16`) while emitting linguistically valid dictionary roots/stems.

### 8. Hybrid Retrieval / RAG (`multilingual-e5-small` & `BAAI/bge-m3` + BM25 RRF, $k = 60$, 3 Datasets / 3,132 Queries)

Combining dense embeddings (`intfloat/multilingual-e5-small` `384d` and stronger multilingual `BAAI/bge-m3` `1024d`) with sparse BM25 via Reciprocal Rank Fusion (`RRF`, $k = 60$, `3,132` queries):

| Hybrid Pipeline (`multilingual-e5-small`) | 3-Set Macro nDCG@10 (Clean / 100% ASCII) | 3,132-Q Micro nDCG@10 (Clean / 100% ASCII) | 3,132-Q Micro Recall@100 (Clean / 100% ASCII) |
|---|---:|---:|---:|
| Dense only (`multilingual-e5-small`) | 55.74 / 47.19 | 73.48 / 64.10 | 88.93 / 85.66 |
| RRF (`e5-small` + `Prefix-5 + ASCII-Fold`) | **61.63** / **57.64** | **79.29** / **75.35** | **91.57** / **91.24** |
| RRF (`e5-small` + `kokek Stem +flexible`) | 60.68 / 56.90 | 78.98 / 74.89 | 91.44 / 91.16 |
| RRF (`e5-small` + `akana + Deasciifier`) | 60.61 / 56.90 | 78.96 / 74.87 | 91.49 / 91.15 |
| RRF (`e5-small` + `Zemberek 0.18 ignoreDiac sym`) | 60.52 / 56.86 | 78.83 / 74.74 | 91.43 / 91.12 |
| RRF (`e5-small` + `kokek Root +flexible`) | 60.43 / 56.75 | 78.80 / 74.66 | 91.45 / 91.16 |
| RRF (`e5-small` + `Surface + ASCII-Fold`) | 59.51 / 55.95 | 77.69 / 74.42 | 91.08 / 90.57 |
| RRF (`e5-small` + `Snowball 3.1`) | 60.81 / 52.54 | 79.01 / 69.60 | 91.31 / 89.65 |
| RRF (`e5-small` + `Zemberek 0.18 Root`) | 60.44 / 51.23 | 78.91 / 68.61 | 91.43 / 89.54 |
| RRF (`e5-small` + `Surface`) | 59.36 / 51.05 | 77.65 / 67.95 | 91.05 / 89.28 |

Under `100% ASCII` queries, standalone `multilingual-e5-small` drops from `55.74 / 73.48` to `47.19` macro / `64.10` micro `nDCG@10` (`85.66%` `Recall@100`), and pairing it with non-tolerant `Surface`, `Zemberek 0.18 Root`, or `Snowball` BM25 leaves micro `nDCG@10` at `67.95–69.60`. Any diacritic-folding sparse baseline recovers most of this loss: `RRF + kokek Stem +flexible` reaches **`56.90` macro / `74.89` micro `nDCG@10`** (`+9.71` macro / `+10.79` micro over dense-only, $p_{\mathrm{Holm}} = 8.0 \times 10^{-4}$; `91.16%` `Recall@100`), while `RRF + Surface + ASCII-Fold` reaches `55.95 / 74.42` (`90.57%` `Recall@100`) and is not significantly different from `kokek (+flexible)` under `e5-small` (`+0.47` micro, $p_{\mathrm{Holm}} = 0.44$; `Prefix-5 + ASCII-Fold`: `57.64 / 75.35`, `+0.46` micro gap non-significant, $p_{\mathrm{Holm}} = 0.23$).

Same `RRF` ($k = 60$, `3,132` queries) evaluation with the stronger **`BAAI/bge-m3`** dense retriever:

| Hybrid Pipeline (`BAAI/bge-m3`) | 3-Set Macro nDCG@10 (Clean / 100% ASCII) | 3,132-Q Micro nDCG@10 (Clean / 100% ASCII) | 3,132-Q Micro Recall@100 (Clean / 100% ASCII) |
|---|---:|---:|---:|
| Dense only (`BAAI/bge-m3`) | 57.19 / 52.11 | 75.61 / 71.10 | 90.17 / 88.26 |
| RRF (`bge-m3` + `Prefix-5 + ASCII-Fold`) | **61.64** / **59.92** | 79.95 / **78.58** | 91.69 / **91.39** |
| RRF (`bge-m3` + `akana + Deasciifier`) | 61.23 / 59.30 | **80.07** / 78.11 | 91.68 / 91.33 |
| RRF (`bge-m3` + `kokek Stem +flexible`) | 61.12 / 59.30 | 79.80 / 77.98 | 91.56 / 91.26 |
| RRF (`bge-m3` + `Zemberek 0.18 ignoreDiac sym`) | 60.76 / 59.31 | 79.75 / 77.98 | 91.61 / 91.30 |
| RRF (`bge-m3` + `kokek Root +flexible`) | 61.04 / 59.16 | 79.79 / 77.81 | **91.73** / 91.18 |
| RRF (`bge-m3` + `Surface + ASCII-Fold`) | 59.06 / 57.72 | 77.95 / 76.77 | 91.37 / 90.98 |
| RRF (`bge-m3` + `Snowball 3.1`) | 60.86 / 54.54 | 79.81 / 72.20 | 91.48 / 90.15 |
| RRF (`bge-m3` + `Zemberek 0.18 Root`) | 60.78 / 53.25 | 79.84 / 71.30 | 91.61 / 90.24 |
| RRF (`bge-m3` + `Surface`) | 58.80 / 52.79 | 77.87 / 70.37 | 91.41 / 90.14 |

- **`BAAI/bge-m3` summary:** Even over a much stronger multilingual dense retriever, morphological RRF fusion adds **`+3.93` macro / `+4.20` micro** on clean queries and **`+7.19` macro / `+6.89` micro** `nDCG@10` on `100% ASCII` queries over dense-only `bge-m3` ($p_{\mathrm{Holm}} = 8.0 \times 10^{-4}$). Crucially, under `bge-m3`, **`RRF + kokek Stem +flexible`** significantly outperforms suffix-unaware **`RRF + Surface + ASCII-Fold`** on both clean (`+2.06` macro / `+1.85` micro, $p_{\mathrm{Holm}} = 8.0 \times 10^{-4}$) and `100% ASCII` (`+1.59` macro / `+1.21` micro, $p_{\mathrm{Holm}} = 0.0016 / 0.0012$) queries while matching `akana + Deasciifier` and symmetric `Zemberek 0.18 ignoreDiac` (`Prefix-5 + ASCII-Fold` remains slightly ahead on `100% ASCII` micro by `+0.59` pts, $p_{\mathrm{Holm}} = 0.036$, with a non-significant `0.62` pt macro difference, $p_{\mathrm{Holm}} = 0.33$).

### 9. Extrinsic Text Classification & Heaps' Law (`TTC-4900` 5-Seed × 5-Fold CV & `TR-NewsCat`)

Vocabulary compression (Heaps' law $V = K \cdot N^\beta$), **5-seed × 5-fold stratified CV** `Macro-F1` ($n = 25$ runs; `4-Model Avg` over `MNB`, `LR`, `LinearSVM`, `χ²+MLP`, plus `LinearSVM`, clean-train → `100% ASCII`-test) on `TTC-4900` (`4,900` articles, 7 classes, `1.33M` tokens) and `TR-NewsCat` (`750/250`, 5 classes):

| Method | Vocab $V$ (Reduction) | Test OOV | Heaps $\beta$ | `TTC-4900` 5×5 CV 4-Model (Clean → ASCII) | `TTC-4900` 5×5 CV `LinearSVM` (Clean → ASCII) | `TR-NewsCat` 4-Model (Clean → ASCII) |
|---|---:|---:|---:|---:|---:|---:|
| **kokek Deep Root** *(std / `+flexible`)* | 30,790 (-71.41%) | 1.78% | 0.5357 | 91.32% / `91.29% → 91.07%` | **92.05%** / `92.03% → 91.85%` | 94.61% → 94.01% |
| **kokek Stem** *(std / `+flexible`)* | 34,676 (-67.80%) | 1.95% | 0.5465 | 91.29% / `91.27% → 91.05%` | 91.94% / `91.95% → 91.69%` | 95.11% → 94.71% |
| **kokek UD Lemma** *(std / `+flexible`)* | 35,451 (-67.09%) | 1.98% | 0.5481 | 91.25% / `91.22% → 91.09%` | 91.96% / `91.99% → 91.78%` | 94.81% / 94.71% → 94.81% |
| `Prefix-5 + ASCII-Fold` | **27,055 (-74.88%)** | **1.25%** | **0.4826** | 91.20% → **91.20%** | 91.88% → **91.88%** | — |
| `Prefix-5 (F5)` | 28,696 (-73.36%) | 1.37% | 0.4907 | 91.25% → 89.80% | 91.89% → 90.60% | — |
| `akana 0.11.0` *(std / `+Deasciifier`)* | 31,372 (-70.87%) | 1.81% | 0.5336 | 91.27% / `91.24% → 90.99%` | **92.05%** / `91.99% → 91.80%` | 95.11% → 95.11% |
| `Zemberek 0.18.0` (Root / `+Deasciifier`) | 34,751 (-67.74%) | 2.03% | 0.5535 | 91.03% / `91.02% → 90.97%` | 91.79% / `91.76% → 91.72%` | 94.91% / 94.80% → 94.90% |
| `Zemberek 0.18.0` `ignoreDiac sym` | 32,945 (-69.41%)* | 1.90%* | 0.5429* | 91.05% → 90.59% | 91.84% → 91.40% | — |
| `Zemberek 0.18.0` (Stem / `+Deasciifier`) | 52,279 (-51.46%) | 2.76% | 0.5891 | 91.00% / `90.96% → 90.92%` | 91.68% / `91.69% → 91.65%` | **95.21%** → **95.21%** |
| `Zemberek 0.17.1` (Root) | 34,804 (-67.69%) | 2.02% | 0.5554 | 91.06% → 88.52% | 91.80% → 89.30% | 94.20% → 92.09% |
| `TurkishStemmer 1.3` | 48,946 (-54.56%) | 2.44% | 0.5694 | 91.24% → 89.30% | 91.88% → 90.08% | 94.71% → 92.92% |
| `Snowball Stemmer 3.1` | 50,886 (-52.75%) | 2.53% | 0.5768 | **91.37%** → 89.63% | 91.90% → 90.36% | 94.81% → 93.21% |
| `BPE Subword (16k)` | 14,867 (-86.20%) | 0.01% | 0.2802 | 91.06% → 85.07% | 91.73% → 85.41% | 94.91% → 89.01% |
| `Surface` (`+ASCII-Fold`) | 107,705 (105,304) | 5.22% | 0.6670 | 91.06% → 89.13% (91.06%) | 91.77% → 89.80% (91.76%) | 94.12% → 91.40% |

\* `Zemberek 0.18.0 ignoreDiacritics` vocabulary/Heaps stats correspond to `ek_tabanlar` `zemberek_018_ignore_diac_kok` ($V = 32,945$, $\beta = 0.5429$). Among morphological analyzers on `TTC-4900` 5×5 CV, `kokek Deep Root` achieves the smallest vocabulary (`30,790`, `-71.41%`, `1.78%` test OOV) and shares #1 on `LinearSVM` (`92.05%`, `92.03% → 91.85%` with `+flexible`), losing only `0.13–0.22` pts under `100% ASCII` while `BPE` drops `5.99` pts.

---

## Packages & Licensing (`0.5.0`)

`kokek` `0.5.0` keeps permissive (`MIT OR Apache-2.0`) packages strictly separated from the share-alike (`CC-BY-SA-4.0`) UD model crate (`kokek-ud-data`):

| Package | Version | License | Runtime Dependencies / Notes |
|---|---:|---|---|
| `kokek-core` | `0.5.0` | `MIT OR Apache-2.0` | `0` external deps, `#![forbid(unsafe_code)]`, `lexicon.kkl1` + `secim.kkm1` + rule-based `UdFeats` |
| `kokek-ud-data` | `0.5.0` | `CC-BY-SA-4.0` | `0` deps, `#![forbid(unsafe_code)]`, opt-in (`ud` feature) `lemma.kkm1` + `upos.kkm1` |
| `kokek-norm` | `0.5.0` | `MIT OR Apache-2.0` | `0` external deps (only `kokek-core`), `#![forbid(unsafe_code)]`, `norm.kkn1` (`ODC-By 1.0` Produced Work) |
| `kokek` | `0.5.0` | `MIT OR Apache-2.0` | Root facade crate (`default = []`; optional `norm`, `ud`, `slim`, `serde`, `rayon`) |
| `kokek-cli` | `0.5.0` | `MIT OR Apache-2.0` | `0` external deps (`kokek-core` + default `kokek-norm`), `#![forbid(unsafe_code)]` |
| `kokek-tantivy` | `0.5.0` | `MIT OR Apache-2.0` | `kokek` + `tantivy 0.27`, `#![forbid(unsafe_code)]` |
| `kokek-wasm` (npm) | `0.5.0` | `MIT OR Apache-2.0` | `0` JS deps; slim `2,293,670 B` (`< 2.3 MB`); lazy `norm.kkn1` (`12.44 MiB` WASM linear memory) |
| `kokek` (Python) | `0.5.0` | `(MIT OR Apache-2.0) AND CC-BY-SA-4.0` | PyO3 `abi3` (Python ≥ 3.10), bundles `ud` + `kokek-norm`, PEP 561 `.pyi` |

- **Source code (`crates/`, `src/`, `tantivy/`, `wasm/`, `python/`):** `MIT OR Apache-2.0` ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
- **Lexicon & abbreviations (`crates/kokek-core/data/lexicon.kkl1`, `data/zemberek/*`):** Zemberek-NLP, `Apache-2.0` ([NOTICE](NOTICE)).
- **Disambiguation model (`crates/kokek-core/data/secim.kkm1`):** trained on `TrMor2018`, `MIT` ([NOTICE](NOTICE)).
- **Normalization model (`crates/kokek-norm/data/norm.kkn1`, `8.17 MB` raw / `6.87 MB` `gzip -9`):** statistical weights trained on `FineWeb-2` (`moganai/turkishfineweb2-cleaned`, `ODC-By 1.0`) and `TrMor2018` (`MIT`); distributed as a Produced Work under ODC-By 1.0 §4.3 with license `MIT OR Apache-2.0` ([NOTICE](NOTICE)).
- **Opt-in UD models (`kokek-ud-data`, `features = ["ud"]`: `lemma.kkm1`, `upos.kkm1`):** trained on `UD_Turkish-BOUN`, `UD_Turkish-Kenet`, and `UD_Turkish-Penn` (`CC-BY-SA-4.0`, [NOTICE](NOTICE)). `UD_Turkish-IMST` (`CC BY-NC-SA 3.0`) is strictly excluded from all training pipelines and binaries. Default `kokek`, `kokek-core`, `kokek-norm`, `kokek-cli`, `kokek-tantivy`, and `kokek-wasm` builds contain zero `CC-BY-SA-4.0` data files.
- Benchmark and evaluation corpora (`TrMorphTester`, `TrMor2018`, `UD 2.18`, `#Turki$hTweets`, `typos_4000`, IR/TC datasets, and competitor JARs) are not stored in the repository and are fetched and SHA-256-verified on demand via `tools/veri-indir.sh` and `tools/altin-veri.sh` (see [makale/deneyler/README.md](makale/deneyler/README.md) and [kiyas/README.md](kiyas/README.md)).
- Full architectural specifications, benchmarks, and attribution notices live in [ARCHITECTURE.md](ARCHITECTURE.md), [GLOSSARY.md](GLOSSARY.md), [docs/V03_BENCHMARKS.md](docs/V03_BENCHMARKS.md), [docs/specs/](docs/specs/), and [NOTICE](NOTICE).
