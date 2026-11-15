# kokek

> **Türkçe:** Bu belgenin Türkçe aslı için bkz. **[Türkçe README](README.md)** · **Live Browser Laboratory:** **[fatihaydost.github.io/kokek](https://fatihaydost.github.io/kokek/)**

**kokek** is a zero-dependency Turkish morphological analyzer, single-pass tokenizer, derivation-preserving stemmer, and exact-Viterbi contextual disambiguator written from scratch in Rust, with native bindings for **Tantivy**, **Python (PyO3 `abi3`)**, and **WebAssembly (browser & Node.js)**. It decomposes inflected and derived Turkish words into both deep dictionary roots and derivation-preserving stems, resolves sentence-level ambiguity, tolerates English-keyboard (ASCII) queries, and powers high-recall, high-precision Turkish full-text search and RAG pipelines:

```text
kitaplarımızdan → kitap+lar+ımız+dan   (root: kitap · stem: kitap · A3pl, P1pl, Abl)
kulaklığım      → kulak+lığ+ım         (root: kulak · stem: kulaklık · P1sg)
Kitapları       → kitap+lar+ı          (in sentence: "Kitapları okuyamadım." → A3pl, Acc)
```

---

## Why Morphological Search Matters in Turkish

Turkish is heavily agglutinative and morphophonemic. Standard suffix-stripping stemmers struggle on real Turkish search workloads not because they over-stem, but because surface mutations and complex verb morphology cause massive **under-stemming**:

- **Consonant lenition (*ünsüz yumuşaması*):** Voiceless stops soften before vowel-initial suffixes (`kitap` + `-ı` → **`kitabı`**, `kulaklık` + `-ım` → **`kulaklığım`**, `ağaç` + `-tan` vs `ağacın`). Without morphophonemic recovery, a query for `kitap` misses `kitabı`.
- **Vowel syncope (*ünlü düşmesi*):** High vowels in two-syllable stems drop under inflection (`gönül` → **`gönlümüzden`**, `ağız` → **`ağzı`**).
- **Complex verbal inflection & negation:** Negation, inability, causative, passive, tense, and person stack onto verb roots (**`okuyamadım`** → `oku+yama+dı+m` → root **`oku`**; **`okutturdu`** → `oku`).
- **Deep roots (`root` / `kok`) vs. derivation-preserving stems (`stem` / `govde`):** Deep root extraction maximizes recall (`okuyucular → oku`), whereas derivation-preserving stemming strips inflectional suffixes while keeping derivational meaning intact (**`kulaklığım`** → stem **`kulaklık`** *headphones* vs. root **`kulak`** *ear*; **`gözlükçüler`** → stem **`gözlükçü`** *opticians* vs. root **`gözlük`** *glasses*; **`okuyucular`** → stem **`okuyucu`** *readers* vs. root **`oku`** *read*). `kokek` provides both natively across Rust, Tantivy, Python, and WebAssembly.
- **Exact Viterbi contextual disambiguation:** Surface forms routinely admit multiple roots or analyses. In `"Kitapları okuyamadım."` (*I couldn't read the books*), `Kitapları` is plural accusative (`kitap+lar+ı`, `A3pl+Acc`) rather than 3rd-person possessive; homographs like **`yüz`** (*face* / *100* / *swim* / *flay*) or **`doğadan`** (`doğa`, *nature*) vs **`doğdu`** (`doğ`, *rise/be born*) are jointly disambiguated across the sentence via exact Viterbi decoding (`Cozumleyici::cumle`).
- **English-keyboard / ASCII queries (`flexible` / `esnek`):** Users frequently type Turkish search queries without diacritics (**`"yeni urun fiyatlari"`** → `["yeni", "ürün", "fiyat"]`, **`"kitabini"`** → `kitap+ı+nı`, **`"gözluk"`** → `gözlük`, **`"isiktan"`** → `ışık`, **`"kulakligim"`** → root `kulak` / stem `kulaklık`, **`"gonlumuzden"`** → `gönül`). `kokek` resolves ASCII-folded tokens via an indexed `ascii_govdeler` stem table, full Turkish vowel/consonant harmony verification, and surface context restoration—without $2^k$ character branching (`93.16%` on `TrMor2018 <DOC>` `100% ASCII`, and `98.24%` @ `33.4 µs` on `TrMorphTester` hard `k ≥ 7` words).
- **Unapostrophized foreign & technical terms (OOV):** Real-world developer and product text attaches Turkish case suffixes directly to foreign names (**`"Dockerdan"`** → `docker`, **`"podcastleri"`** → `podcast`). `fallback_root` (`yedek_arama_koku`) strips high-precision Turkish nominal suffix chains while leaving bare technical identifiers (**`"claude"`**, **`"vscode"`**, **`"sqlite"`**, **`"kotlin"`**) intact, and `add_dictionary` (`sozluk_ekle`) registers custom domain roots (`"Togg [P:Prop]"`, `"fintek"`, `"logla [P:Verb]"`) at runtime.

> **Measured note on Turkish Snowball:** Across `163,078` inflected words in `TrMorphTester` (`136,531` unambiguous single-root words), Tantivy's Turkish Snowball stemmer maintains `99.3%` pair precision (only `0.7%` false merges), **yet reduces only `3.0%` of same-root word pairs to a common term—missing `97.0%` of valid morphological matches**.

---

## Key Highlights & Zero-Dependency WASM Live Demo

- **Zemberek 0.17.1 morphotactic parity:** Exact candidate-set match (`0` extra, `0` missing) across all `163,112` words (`269,957` segmentations) in `TrMorphTester`, plus `1.13M+` generated nominal and verbal forms, at **`139,606.2` (`~139.6k`) CPU instructions/word** (`perf stat -e instructions:u` on `Intel Core i5-11400H` Tiger Lake-H / Willow Cove, `IPC = 1.79`, vs `akana-core 0.11` at `153,058.2` instructions/word, `IPC = 1.49`).
- **Three indexing granularities:** Deep dictionary roots (`kok` / `root`: **`78.87` 3-dataset / `3,132`-query clean micro nDCG@10**; Two-Stage **`78.86`**), derivation-preserving stems (`govde` / `stem`: **`78.89` micro nDCG@10**, **`88.01` on `TQuAD-2`**), and optional Universal Dependencies lexicalized lemmas (`cumle_lemma`), UPOS tags (`cumle_upos`), joint disambiguation (`cumle_tam`), and derived part-of-speech tracking (`Analiz::son_tur`, e.g., `önem+li`: `Isim → Sifat`).
- **Single-pass segmentation:** `bolutleme::cumle_parcalari`, `parcalar`, and `cumleler` preserve Turkish/TDK abbreviations (`Dr.`, `Prof.`, `T.C.'nin`, `5.'si`), lowercase homograph abbreviations (`bul.`, `öl.`, `kim.`), URLs, emails, and byte/character spans in a single pass.
- **Clean `MIT OR Apache-2.0` search builds:** Disabling the default `ud` feature (`default-features = false`) strips out `CC BY-SA 4.0` UD weights (`lemma.bin`, `upos.bin`), keeping `kokek` core, `kokek-tantivy`, and `kokek-wasm` 100% `MIT OR Apache-2.0`.
- **Zero-dependency WASM & Live Search Laboratory (`demo/`):** Compiled directly to `wasm32-unknown-unknown` over a plain C ABI without `wasm-bindgen` (`demo/kokek_wasm.wasm`: **3,659,177 bytes / ~3.49 MB**, **`gzip -9`: 2,492,186 bytes / ~2.38 MB**). Try the hosted interactive laboratory at **[https://fatihaydost.github.io/kokek/](https://fatihaydost.github.io/kokek/)** (comparing exact match, Turkish Snowball, and `kokek` in both deep-root and derivation-preserving stem modes), or run it locally:

```bash
./tools/wasm.sh && python3 -m http.server -d demo 8080
# Open http://localhost:8080 in any modern browser
```

---

## Quickstart

> **Bilingual API Note:** Python (`kokek`) and WebAssembly/JS/TS (`kokek-wasm`) provide an **idiomatic English primary API** (`Analyzer`, `load`, `analyze_text` / `analyzeText`, `root`, `stem`, `search_roots_batch` / `searchRoots`, `search_stems_batch` / `searchStems`) while retaining 100% backward-compatible Turkish aliases (`Cozumleyici`, `yukle`, `aramaTerimleri`, etc.). Rust crates (`kokek`, `kokek-tantivy`) use canonical Turkish identifiers documented inline below.

### 1. Rust (`kokek`)

For search indexing or applications requiring pure `MIT OR Apache-2.0` licensing (without `CC BY-SA 4.0` UD lemma/UPOS weights), disable default features:

```toml
[dependencies]
# Pure MIT OR Apache-2.0 build (dictionary + morphotactics + exact-Viterbi disambiguator):
kokek = { version = "0.1", default-features = false }

# Default build (adds `cumle_lemma`, `cumle_upos`, `cumle_tam` with CC BY-SA 4.0 UD models):
# kokek = "0.1"
```

```rust
let mut c = kokek::Cozumleyici::new(); // Load analyzer + embedded dictionary

// Add custom runtime dictionary entries (Zemberek .dict format):
c.sozluk_ekle("Togg [P:Prop]\nfintek\nlogla [P:Verb]");

// Inspect candidates, deep root (`kok`), derivation-preserving stem (`govde`), & derived POS:
for a in c.cozumle("kulaklığım") {
    println!(
        "{} | root={} stem={} ({:?} -> {:?})",
        a.bolutleme(),
        a.kok,
        a.govde(),
        a.tur,
        a.son_tur()
    );
}
assert_eq!(c.kok("kulaklığım"), "kulak");
assert_eq!(c.govde("kulaklığım"), "kulaklık");

// Exact Viterbi disambiguation with English-keyboard / ASCII tolerance (`cumle_esnek`):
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

// High-precision OOV suffix stripping for unapostrophized technical terms:
assert_eq!(kokek::yedek_arama_koku("Dockerdan"), "docker");
assert_eq!(kokek::yedek_arama_koku("claude"), "claude"); // bare ASCII identifiers stay untouched
```

### 2. Tantivy (`kokek-tantivy`)

`kokek-tantivy` (`MIT OR Apache-2.0`, built with `default-features = false`) provides both **deep-root** and **derivation-preserving stem** indexing and query modes for Tantivy `0.27`:

1. **Disambiguated single root (`kaydet`) & derivation-preserving stem (`kaydet_govde`):** Emits one exact-Viterbi disambiguated root (`kulaklığım → kulak`) or derivation-preserving stem (`kulaklığım → kulaklık`, `okuyucular → okuyucu`) per token, plus `yedek_arama_koku` for OOV words (`"Dockerdan" → docker`); works directly with phrase queries and `QueryParser::for_index`.
2. **Two-stage all-roots / all-stems (`kaydet_iki_asamali` / `kaydet_govde_iki_asamali`):** Indexes all valid morphological and OOV root/stem candidates at the same token position and queries with a single term (`sorgu_ayristirici` / `sorgu_ayristirici_govde`) for maximum recall (`100%`).
3. **ASCII-tolerant query parsers (`sorgu_ayristirici_esnek` / `sorgu_ayristirici_govde_esnek`):** Match both standard Turkish queries and ASCII-typed queries (`"yeni urun fiyatlari"`, `"isiktan"`, `"kulakligim"`, `"gözluk"`, `"kitabini"`, `"bakanligin"`) against single-term or two-stage indexes.

```rust
use tantivy::collector::TopDocs;
use tantivy::schema::{IndexRecordOption, Schema, STORED, TextFieldIndexing, TextOptions};
use tantivy::{doc, Index};

fn main() -> tantivy::Result<()> {
    let mut sb = Schema::builder();
    let opts = TextOptions::default().set_stored().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(kokek_tantivy::AD) // Register "kokek" tokenizer on the field
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let metin = sb.add_text_field("metin", opts);
    let baslik = sb.add_text_field("baslik", STORED);
    let index = Index::create_in_ram(sb.build());

    // Register derivation-preserving stem analyzer (or `kaydet(&index)` for deep roots):
    kokek_tantivy::kaydet_govde(&index);

    let mut writer = index.writer(50_000_000)?;
    writer.add_document(doc!(
        baslik => "Service Note",
        metin => "Parlak ışıktan sonra gözlükçüler kablosuz kulaklığımı onardı."
    ))?;
    writer.commit()?;

    // Parse queries with English-keyboard / ASCII tolerance (`esnek`):
    let parser = kokek_tantivy::sorgu_ayristirici_govde_esnek(&index, vec![metin]);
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

### 3. Python (`kokek`)

Built with PyO3 (`abi3`, Python ≥ 3.10) and embedded PEP 561 `.pyi` stubs (`mypy --strict` clean). All calls release the GIL (`Analyzer` is thread-safe), `analyze_text_batch` / `search_roots_batch` / `search_stems_batch` process entire corpora in a single GIL-release pass (`195,744` root tokens/s / `196,077` stem tokens/s on `TrMor2018 <DOC>`, `i5-11400H` single-core; `analyze_text`: `94,497` tok/s; single-word `analyze`: `79,350` words/s, `106.8 ms` load vs `akana 0.11.0`: `57,015` words/s, `85,363` tok/s, `60.4 ms`), and `search_roots` / `search_stems` / `root` / `stem` bypass UD/UPOS tagging for high-throughput BM25, RAG, and `SQLite FTS5` indexing while preserving term frequency (`TF`):

```bash
maturin build --release --manifest-path python/Cargo.toml -o target/wheels
```

```python
import sqlite3
from kokek import Analyzer, fallback_root

# Initialize with optional custom dictionary entries:
a = Analyzer(dictionary="Trendyol [P:Prop]\nTogg [P:Prop]\nfintek")

# 1. Full sentence segmentation, contextual root, stem, UD lemma, UPOS & O(1) char spans:
text = "Gözlükçüler kulaklığımı onardı. Ankara'ya 1923'te gittik."
for sent in a.analyze_text(text):
    for tok in sent:
        assert text[tok.start:tok.end] == tok.text  # Exact Python character offsets
        print(tok.text, tok.root, tok.stem, tok.lemma, tok.upos)

# 2. Deep root (`root`) vs. derivation-preserving stem (`stem`) + GIL-free batch BM25 streams:
assert a.root("kulakligim", flexible=True) == "kulak"
assert a.stem("kulakligim", flexible=True) == "kulaklık"
assert fallback_root("Dockerdan") == "docker"

docs = ["Dockerdan konteyner indirdik, kitabı okuduk.", "Okuyucular yeni kulaklığımı beğendi."]
bm25_roots = a.search_roots_batch(docs)  # ~195.7k tok/s
bm25_stems = a.search_stems_batch(docs)  # ~196.1k tok/s (preserves "okuyucu", "kulaklık")

# 3. SQLite FTS5 with derivation-preserving stems + ASCII query tolerance:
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

Zero `wasm-bindgen` and zero runtime dependencies (`MIT OR Apache-2.0`). Runs in modern browsers and Node.js (≥ 18) with bundled TypeScript declarations (`kokek.d.ts`) and compiled binary (`kokek_wasm.wasm`: **3,659,177 bytes / ~3.49 MB**, **`gzip -9`: 2,492,186 bytes / ~2.38 MB**):

```js
import { load } from "kokek-wasm"; // or "./wasm/kokek.js" in static browser setups (alias: `yukle`)

// Load WASM + dictionary (auto-resolves bundled kokek_wasm.wasm in Node.js / bundlers):
const a = await load(undefined, {
  dictionary: "Docker [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]",
});

// Full contextual disambiguation with ASCII keyboard tolerance (`flexible: true`):
const analysis = a.analyzeText("Ogrencilerimiz kitabini isikta okudu.", { flexible: true });
console.log(a.searchRoots("yeni urun fiyatlari", { flexible: true })); // -> ["yeni", "ürün", "fiyat"]

// Deep roots vs. derivation-preserving stems (TF-preserving streams & raw UTF-8 single terms):
console.log(a.roots("Kitap aldı, kitabı okudu."));              // -> ["kitap", "al", "oku"]
console.log(a.searchRoots("Kitap aldı, kitabı okudu."));        // -> ["kitap", "al", "kitap", "oku"]
console.log(a.searchStems("Gözlükçüler kulaklığımı onardı."));  // -> ["gözlükçü", "kulaklık", "onar"]
console.log(a.root("kulakligim", { flexible: true }));          // -> "kulak"
console.log(a.stem("kulakligim", { flexible: true }));          // -> "kulaklık"

// One-liner hooks for MiniSearch (contextual stem BM25 indexing + ASCII-tolerant queries):
const miniSearch = new MiniSearch({
  fields: ["title", "body"],
  tokenize: (text) => a.searchStems(text),                                  // Preserves TF & derivations
  searchOptions: { tokenize: (q) => a.searchStems(q, { flexible: true }) }, // ASCII query support
  // Or single-term raw UTF-8 hook: processTerm: (term) => a.stem(term)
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

All latency, memory, and throughput measurements were collected on an **11th Gen Intel Core i5-11400H** (**Tiger Lake-H / Willow Cove**, single-core pinned via `taskset -c 5`), with GPU neural baselines evaluated on an **NVIDIA GeForce RTX 3050 Laptop GPU**.

### 1. Zemberek 0.17.1 Candidate-Set Parity (`tools/altin-veri.sh`)

Per-word candidate-set equivalence measured directly against `Zemberek 0.17.1` (`cargo run --release --example olc_kume`):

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
  Embedded `secim.bin` exact Viterbi selected root accuracy: **`95.87%`** · LCS-aligned full morphological reading: **`93.63%`** (strict exact tag chain: **`90.63%`**; `cumle_acgozlu` greedy: `95.85%` root).
- **Sentence split & retrained leakage audit (`sent mod 10 = 9`, `3,467` sentences, `37,720` tokens):**
  Retraining the disambiguator on each split yields **`96.51%`** root (`94.36%` compatible full / `91.52%` strict full) on the deterministic sentence split vs **`95.85%`** root (`93.62%` compatible / `90.62%` strict) on the deterministic `<DOC>` split (`+0.65` pp root shift; across 5 random 80/10/10 seeds: `96.59 ± 0.12%` random sentence vs `96.32 ± 0.48%` `<DOC>`-grouped, `0.27` pp gap within seed spread). Out-of-domain controls shift by only `-0.10` to `+0.35` pp between the two test sets; all intrinsic evaluations enforce strict `<DOC>` separation.

Single-core (`taskset -c 5`, `Intel Core i5-11400H`) `TrMor2018` comparison (`deney1_morfoloji` full run):

| Tool | Coverage | Oracle Ceiling | Selected Root (`<DOC>` Leak-Free) | Selected Root (Sentence Split) | Words/sec (`<DOC>`) | Tokens/sec (in Sentence) | Load Time | Memory (RSS) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **kokek (Exact Viterbi, in-domain `secim.bin`)** | 98.88% | 97.09% | **95.87%** (93.63% aligned / 90.63% strict) | **96.51%** *(retrained)* | **101,988** | **180,640** | 88 ms | 66 MB |
| **kokek (`cumle_acgozlu`)** | 98.88% | 97.09% | 95.85% | — | 100,141 | **188,167** | 110 ms | 66 MB |
| **kokek (`UD zero-shot`, out-of-domain weights)** | 98.88% | 97.09% | **93.01%** | 92.91% | **104,325** | 170,773 | 88 ms | 66 MB |
| `Zemberek 0.17.1` (Java, uncached / cached) | 98.89% | 97.09% | 93.61% | 93.96% | 61,387 / 42,185 | 27,934 / 26,845 | 996 / 1,181 ms | 247 / 278 MB |
| `akana-core 0.11` (Rust) | 98.88% | 96.92% | 92.93% | 92.89% | 72,890 | 101,104 | 54 ms | 54 MB |
| `Zemberek 0.18.0` (Java, Viterbi, uncached / cached) | 98.90% | 97.11% | 92.65% | 92.92% | 74,147 / 49,845 | 26,341 / 25,562 | 1,073 / 1,174 ms | 259 / 338 MB |
| `Zemberek 0.18.0 ignoreDiacritics` *(clean / 100% ASCII)* | 98.73% / 98.66% | 96.68% / 95.85% | 90.95% / 89.53% | — | 50,298 / 31,908 *(cached)* | 18,325 / 19,512 *(cached)* | 1,269 / 1,237 ms | 323 / 355 MB |

> **Training-Scope Transparency & Out-of-Domain `UD zero-shot` Control (`data/secim.bin`, ~1.99 MB, MIT):** `kokek`'s structured Viterbi averaged perceptron disambiguator is trained on the document-level `TrMor2018` `<DOC>` training split (`% 10 < 8`, with `handtagged` strictly excluded via lock). `Zemberek 0.17.1`, `Zemberek 0.18.0`, and `akana-core 0.11` ship their own external models and were not trained on `TrMor2018`; **`kokek` therefore holds an in-domain advantage on `TrMor2018`** (`95.87%`, $p < 10^{-37}$). When we run the **exact same `kokek` analyzer and lexicon with out-of-domain UD weights (`kokek UD zero-shot`)**, `<DOC>` root accuracy is **`93.01%`**—equivalent within $\delta = 0.5$ pp to `akana-core 0.11` (`92.93%`) and outperforming `Zemberek 0.18.0` (`92.65%`, Holm $p < 10^{-4}$). In single-core `taskset -c 5` `<DOC>` throughput, `kokek` runs at **`180,640` sent tok/s (`101,988` word/s, `88 ms` load, `66 MB` peak RSS)**—**`6.86×` faster** than uncached `Zemberek 0.18.0` (**`26,341` tok/s, `259 MB` RSS**) and **`7.07×` faster** than warm-cache `Zemberek 0.18.0` (**`25,562` tok/s, `338 MB` RSS**, `3.92×` lower peak RSS; `Zemberek 0.18.0 ignoreDiacritics`: warm-cache `19,512` tok/s / `355 MB`, uncached `18,325` tok/s / `323 MB`).

### 3. Flexible ASCII / English-Keyboard Tolerance (`TrMor2018 <DOC>` & `TrMorphTester k ≥ 7`)

- **Clean vs. `100% ASCII` (`TrMor2018 <DOC>`, `32,784` tokens):** `kokek (+flexible)` preserves **`95.77%`** accuracy on clean Turkish (only **`0.16%`** clean root corruption) and recovers **`93.16%`** on `100% ASCII` (`90.36%` on diacritic-bearing tokens; **`85.19%`** on `k ≥ 7`), accurately handling short and homograph ASCII forms (`"yeni urun fiyatlari"` → `["yeni", "ürün", "fiyat"]`, `"kitabini"` → `kitap`, `"gözluk"` → `gözlük`). Baselines on the same split:
  - `Zemberek 0.18.0 + GPA Deasciifier`: `91.68%` clean (`1.02%` corruption) → `91.64%` ASCII-100 (`77.78%` on `k ≥ 7`).
  - `akana-core 0.11 + Deasciifier`: `92.76%` clean → `91.20%` ASCII-100 (`57.04%` on `k ≥ 7`).
  - `Zemberek 0.18.0 ignoreDiacritics`: `90.95%` clean (corrupts `462` / **`3.033%`** of clean diacritic-bearing tokens, e.g., `üç → uç`, `iş → is`) → `89.53%` ASCII-100 (`77.78%` on `k ≥ 7`).
  - Non-tolerant (`100% ASCII`): standard `kokek` `51.63%`, standard `Zemberek 0.18.0` `50.37%`.
- **Hard `k ≥ 7` ambiguity slice (`TrMorphTester 163k`, `39,325` words with ≥7 ASCII-ambiguous letters, mean `k = 7.99`):** `kokek (+flexible)` maintains **`100.0%` candidate coverage and `98.24%` ASCII root recovery** at **`33.4 µs`/word** (`kok_esnek`: `33.41 µs`, `cozumle_ascii`: `21.31 µs`), whereas `akana-core 0.11 + Deasciifier` (capped at 64 combinations) drops to **`51.42%`** (`13.36%` at `k ≥ 10`) at **`475.8 µs`/word** (`475.81 µs`); `Zemberek 0.18.0 ignoreDiacritics` runs in `37.10 / 45.01 µs` while corrupting `3.033%` of clean diacritic tokens.

### 4. Universal Dependencies 2.18 Full Test (`40,738` Lemma / `49,637` UPOS) & Neural Baselines (`Stanza`, `Trankit`)

`data/lemma.bin` (~1.66 MB, `CC BY-SA 4.0`) and `data/upos.bin` (~1.49 MB, `CC BY-SA 4.0`) were trained **exclusively on `BOUN`, `Kenet`, and `Penn`** train/dev splits (`IMST` and `handtagged` are locked out by `assert!` at training time; **`UD_Turkish-IMST` is completely unseen / out-of-domain**). Conversely, `Stanza 1.15.0` (`tr/imst`, pretokenized) and `Trankit 1.1` (`turkish` `xlm-roberta-base`) are trained on `IMST` (`i5-11400H` `taskset -c 5` & `RTX 3050` GPU):

| System | Hardware / Regime | Lemma (4-Set Micro) | IMST Lemma *(unseen by kokek)* | UPOS (4-Set Micro) | IMST UPOS | Throughput (tok/s) | Speedup (`kokek`) | Memory (RSS) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| **kokek (`cumle_tam`, clean)** | 1-CPU (`i5-11400H`) | **93.90%** *(macro 94.08%)* | **95.12%** | **91.36%** *(macro 91.33%)* | 90.09% | **92,589** | baseline | **81.7 MB** |
| **kokek (`cumle_tam +flexible`, clean)** | 1-CPU (`i5-11400H`) | 93.70% | 95.00% | 91.27% | 90.00% | 84,103 | baseline | 81.9 MB |
| **kokek (`cumle_tam +flexible`, 100% ASCII)** | 1-CPU (`i5-11400H`) | **91.34%** | **92.58%** | **90.90%** | 89.60% | **47,552** | `110.1x` vs Stanza CPU | **79.5 MB** |
| `Stanza 1.15.0` (`imst` model) | 1-CPU (`i5-11400H`) | 89.54% | 93.28% | 87.91% | 93.15% | 432.0 | **`214.3x`** *(flex: `194.7x`)* | 2,321.8 MB |
| `Stanza 1.15.0` (`imst` model, clean / ASCII) | RTX 3050 GPU | 89.54% / 58.57% | 93.28% / 60.60% | 87.91% / 85.05% | 93.15% / 89.09% | 4,018.3 / 3,335.1 | **`23.0x`** *(flex: `20.9x`)* | 1,720.7 MB |
| `Trankit 1.1` (`turkish` IMST, XLM-R, clean / ASCII) | RTX 3050 GPU | 80.25% / 49.22% | 90.87% / 52.96% | 86.27% / 82.97% | **94.35%** / 88.10% | 4,275.1 / 4,005.7 | **`21.7x`** *(flex: `19.7x`)* | 2,545.9 MB |
| `Trankit 1.1` (`turkish` IMST, IMST-only) | 1-CPU (`i5-11400H`) | — | 90.87% *(IMST only)* | — | **94.36%** | 150.0 | **`656.5x`** *(IMST: 98,471 / 150)* | 2,626.2 MB |

- **Rule/lexicon-based UD 2.18 full Lemma comparison (`40,738` tokens; BOUN / IMST / Kenet / Penn):**
  - **kokek (`lemma`, `data/lemma.bin`):** `93.91%` / **`95.12%`** / `93.15%` / `94.13%` (micro **`93.90%`** / macro **`94.08%`**)
  - `akana-core 0.11`: `91.22%` / `93.58%` / `90.34%` / `91.68%` (`91.44%` / `91.71%`)
  - `Zemberek 0.18.0`: `91.48%` / `93.77%` / `90.48%` / `88.61%` (`90.98%` / `91.09%`)
  - `kokek` (deep root, `TrMor` model): `92.14%` / `93.65%` / `89.54%` / `88.41%` (`90.73%` / `90.94%`)
  - `Zemberek 0.17.1`: `91.92%` / `93.10%` / `89.84%` / `88.05%` (`90.61%` / `90.73%`)
  (`IMST` is strictly out-of-domain for `kokek`, $p < 0.001$ vs all competitors; deep-root differs mainly on UD lexicalized conventions like `tarafından`/`içinde` vs `taraf`/`iç`. `Snowball` stems rather than lemmatizing.)

### 5. Universal Dependencies UPOS Tagging (`UD_Turkish` 2.18)

Full UD 2.18 test splits (`49,637` MWT surface tokens) with `data/upos.bin` (~1.49 MB, `CC BY-SA 4.0`; see Section 4 above for the full-corpus CPU/GPU comparison against `Stanza 1.15.0` at `87.91%` and `Trankit 1.1` at `86.27%`):

| Metric | BOUN | IMST *(unseen / out-of-domain)* | Kenet | Penn | Weighted Total |
|---|---:|---:|---:|---:|---:|
| **kokek (MWT surface tokens, `49,637` tok)** | **89.80%** | **90.09%** | **91.86%** | **93.57%** | **91.36%** |

Supplementary 300-sentence morphological analyzer comparison (`deney1_morfoloji.json`, `12,296` tokens including punctuation):

| Tool | BOUN | IMST *(unseen)* | Kenet | Penn | Tokens/sec |
|---|---:|---:|---:|---:|---:|
| **kokek** | **89.78%** | **90.91%** | **91.58%** | **91.96%** | `51,596–57,785` |
| `akana-core 0.11` *(mapped POS)* | 78.65% | 81.10% | 83.00% | 78.54% | `72,514–79,915` |
| `Zemberek 0.17.1` *(mapped POS)* | 79.02% | 80.25% | 82.46% | 76.43% | `8,561–8,858` |
| `Zemberek 0.18.0` *(mapped POS)* | 77.80% | 80.10% | 81.54% | 77.06% | `17,262–22,546` |

> **Training-Scope Transparency (`data/upos.bin`, ~1.49 MB, CC BY-SA 4.0):** `kokek` was trained exclusively on `BOUN`, `Kenet`, and `Penn` train/dev splits; **`UD_Turkish-IMST` (`90.09%` full MWT test) is completely out-of-domain**. `Stanza 1.15.0` and `Trankit 1.1` use `IMST`-trained models (`Trankit` runs joint `posdep` dependency parsing). `Zemberek` and `akana-core` do not emit native UD tags; their rows reflect approximate inventory mapping (`SCONJ`, `SYM`, and most `AUX` tags are never emitted).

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

### 8. Hybrid Retrieval / RAG (`multilingual-e5-small` + BM25 RRF, $k = 60$, 3 Datasets / 3,132 Queries)

Combining `intfloat/multilingual-e5-small` dense embeddings with sparse BM25 via Reciprocal Rank Fusion (`RRF`, $k = 60$, `3,132` queries):

| Hybrid Pipeline | 3-Set Macro nDCG@10 (Clean / 100% ASCII) | 3,132-Q Micro nDCG@10 (Clean / 100% ASCII) | 3,132-Q Micro Recall@100 (Clean / 100% ASCII) |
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

Under `100% ASCII` queries, standalone `multilingual-e5-small` drops from `55.74 / 73.48` to `47.19` macro / `64.10` micro `nDCG@10` (`85.66%` `Recall@100`), and pairing it with non-tolerant `Surface`, `Zemberek 0.18 Root`, or `Snowball` BM25 leaves micro `nDCG@10` at `67.95–69.60`. Any diacritic-folding sparse baseline recovers most of this loss: `RRF + kokek Stem +flexible` reaches **`56.90` macro / `74.89` micro `nDCG@10`** (`+9.71` macro / `+10.79` micro over dense-only, $p_{\mathrm{Holm}} = 8.0 \times 10^{-4}$; `91.16%` `Recall@100`), while `RRF + Surface + ASCII-Fold` already reaches `55.95 / 74.42` (`90.57%` `Recall@100`) and is not significantly different from `kokek (+flexible)` in `nDCG@10` (`+0.47` micro, $p_{\mathrm{Holm}} = 0.44$). `RRF + Prefix-5 + ASCII-Fold` is numerically highest (`57.64 / 75.35`; its `+0.46` micro lead over `Stem +flexible` is non-significant, $p_{\mathrm{Holm}} = 0.23$). In hybrid retrieval, `kokek`'s contribution is therefore parity with folding and deasciifier pipelines without external runtime dependencies, alongside readable, co-root-consistent index terms.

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

## Licensing

| Component | License | Included in `--no-default-features`, `kokek-tantivy`, & `kokek-wasm`? | Included in default `kokek` (`ud`) & Python wheel? |
|---|---|---|---|
| Source code (`src/`, `tantivy/`, `wasm/`, `python/`) | `MIT OR Apache-2.0` ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)) | Yes | Yes |
| Lexicon & abbreviations (`data/zemberek/*`, from Zemberek-NLP) | `Apache-2.0` ([NOTICE](NOTICE)) | Yes | Yes |
| Exact-Viterbi disambiguation model (`data/secim.bin`, ~1.99 MB, from `TrMor2018`) | `MIT` ([NOTICE](NOTICE)) | Yes | Yes |
| UD lemma & UPOS models (`data/lemma.bin` ~1.66 MB, `data/upos.bin` ~1.49 MB, from `UD_Turkish-BOUN/Kenet/Penn`) | **`CC BY-SA 4.0`** ([NOTICE](NOTICE)) | **No** *(100% `MIT OR Apache-2.0`)* | **Yes** |

- Benchmark and evaluation corpora (`TrMorphTester`, `TrMor2018`, `UD 2.18`, IR/TC datasets, and competitor JARs) are not stored in the repository and are fetched and SHA-256-verified on demand via `tools/veri-indir.sh` and `tools/altin-veri.sh` (see [makale/deneyler/README.md](makale/deneyler/README.md) and [kiyas/README.md](kiyas/README.md)).
- Full attribution and upstream license notices are documented in [NOTICE](NOTICE).
