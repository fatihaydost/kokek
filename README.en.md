# kokek

> **Türkçe:** Bu belgenin Türkçe aslı için bkz. **[Türkçe README](README.md)** · **Live Browser Laboratory:** **[fatihaydost.github.io/kokek](https://fatihaydost.github.io/kokek/)**

**kokek** is a zero-dependency Turkish morphological analyzer, single-pass tokenizer, and contextual disambiguator written from scratch in Rust, with native bindings for **Tantivy**, **Python (PyO3 `abi3`)**, and **WebAssembly (browser & Node.js)**. It decomposes inflected and derived Turkish words into dictionary roots and morpheme chains, resolves sentence-level ambiguity, tolerates English-keyboard (ASCII) queries, and delivers high-recall, high-precision stemming for Turkish full-text search and RAG pipelines:

```text
kitaplarımızdan → kitap+lar+ımız+dan   (A3pl, P1pl, Abl)
Kitapları       → kitap+lar+ı          (in sentence: "Kitapları okuyamadım." → A3pl, Acc)
```

---

## Why Morphological Search Matters in Turkish

Turkish is heavily agglutinative and morphophonemic. Standard suffix-stripping stemmers struggle on real Turkish search workloads not because they over-stem, but because surface mutations and complex verb morphology cause massive **under-stemming**:

- **Consonant lenition (*ünsüz yumuşaması*):** Voiceless stops soften before vowel-initial suffixes (`kitap` + `-ı` → **`kitabı`**, `bakanlık` + `-ın` → **`bakanlığın`**, `ağaç` + `-tan` vs `ağacın`). Without morphophonemic root recovery, a query for `kitap` misses `kitabı`.
- **Vowel syncope (*ünlü düşmesi*):** High vowels in two-syllable stems drop under inflection (`gönül` → **`gönlümüzden`**, `ağız` → **`ağzı`**).
- **Complex verbal inflection & negation:** Negation, inability, causative, passive, tense, and person stack onto verb roots (**`okuyamadım`** → `oku+yama+dı+m` → root **`oku`**; **`okutturdu`** → `oku`).
- **Contextual morphological ambiguity:** Surface forms routinely admit multiple roots or analyses. In `"Kitapları okuyamadım."` (*I couldn't read the books*), `Kitapları` is plural accusative (`kitap+lar+ı`, `A3pl+Acc`) rather than 3rd-person possessive; homographs like **`yüz`** (*face* / *100* / *swim* / *flay*) or **`doğadan`** (`doğa`, *nature*) vs **`doğdu`** (`doğ`, *rise/be born*) require sentence context (`Cozumleyici::cumle`) to pick the right root.
- **English-keyboard / ASCII queries (`esnek`):** Users frequently type Turkish search queries without diacritics (**`"isiktan"`** → `ışık`, **`"gonlumuzden"`** → `gönül`, **`"yeni gozluk"`** → `yeni gözlük`). `kokek` resolves ASCII-folded tokens via an indexed `ascii_govdeler` stem table, full Turkish vowel/consonant harmony verification, and surface context restoration—without $2^k$ character branching.
- **Unapostrophized foreign & technical terms (OOV):** Real-world developer and product text attaches Turkish case suffixes directly to foreign names (**`"Dockerdan"`** → `docker`, **`"podcastleri"`** → `podcast`). `kokek::yedek_arama_koku` strips high-precision Turkish nominal suffix chains while leaving bare technical identifiers (**`"claude"`**, **`"vscode"`**, **`"sqlite"`**, **`"kotlin"`**) intact, and `sozluk_ekle` registers custom domain roots (`"Togg [P:Prop]"`, `"fintek"`, `"logla [P:Verb]"`) at runtime.

> **Measured note on Turkish Snowball:** Across `163,078` inflected words in `TrMorphTester` (`136,517` unambiguous single-root words), Tantivy's Turkish Snowball stemmer keeps `"bal"` (*honey*) and `"balık"` (*fish*) separate (`99.3%` pair precision / `0.7%` false merges), **yet reduces only `3.0%` of same-root word pairs to a common term—missing `97.0%` of valid morphological matches**.

---

## Key Highlights & Zero-Dependency WASM Live Demo

- **Zemberek 0.17.1 morphotactic parity:** Exact candidate-set match (`0` extra, `0` missing) across all `163,112` words (`269,957` segmentations) in `TrMorphTester`, plus `1.13M+` generated nominal and verbal forms, at ~137k CPU instructions/word (`perf stat -e instructions:u`, vs `akana-core 0.10` at ~151k).
- **Dual root conventions:** Deep dictionary roots (`Cozumleyici::cumle`, Oflazer/Zemberek style) optimized for search recall, alongside optional Universal Dependencies lexicalized lemmas (`cumle_lemma`), UPOS tags (`cumle_upos`), joint disambiguation (`cumle_tam`), and derived part-of-speech tracking (`Analiz::son_tur`, e.g., `önem+li`: `Isim → Sifat`).
- **Single-pass segmentation:** `bolutleme::cumle_parcalari`, `parcalar`, and `cumleler` preserve Turkish/TDK abbreviations (`Dr.`, `Prof.`, `T.C.'nin`, `5.'si`), lowercase homograph abbreviations (`bul.`, `öl.`, `kim.`), URLs, emails, and byte/character spans in a single pass.
- **Clean `MIT OR Apache-2.0` search builds:** Disabling the default `ud` feature (`default-features = false`) strips out `CC BY-SA 4.0` UD weights (`lemma.bin`, `upos.bin`), keeping `kokek` core, `kokek-tantivy`, and `kokek-wasm` 100% `MIT OR Apache-2.0`.
- **Zero-dependency WASM & Live Search Laboratory (`demo/`):** Compiled directly to `wasm32-unknown-unknown` over a plain C ABI without `wasm-bindgen` (`demo/kokek_wasm.wasm`: **2,324,515 bytes / ~2.22 MB**, **gzip 1,263,618 bytes / ~1.21 MB**). Try the hosted interactive laboratory at **[https://fatihaydost.github.io/kokek/](https://fatihaydost.github.io/kokek/)** (comparing exact match, Turkish Snowball, and `kokek` side by side on live queries), or run it locally:

```bash
./tools/wasm.sh && python3 -m http.server -d demo 8080
# Open http://localhost:8080 in any modern browser
```

---

## Quickstart

> **API Naming Note:** All crate, Python, and JS/TS identifiers retain their canonical Turkish names (`Cozumleyici`, `cumle`, `esnek`, `kaydet`, `yukle`, etc.). Inline comments below map each call to English.

### 1. Rust (`kokek`)

For search indexing or applications requiring pure `MIT OR Apache-2.0` licensing (without `CC BY-SA 4.0` UD lemma/UPOS weights), disable default features:

```toml
[dependencies]
# Pure MIT OR Apache-2.0 build (dictionary + morphotactics + deep-root disambiguator):
kokek = { version = "0.1", default-features = false }

# Default build (adds `cumle_lemma`, `cumle_upos`, `cumle_tam` with CC BY-SA 4.0 UD models):
# kokek = "0.1"
```

```rust
let mut c = kokek::Cozumleyici::new(); // Load analyzer + embedded dictionary

// Add custom runtime dictionary entries (Zemberek .dict format):
c.sozluk_ekle("Togg [P:Prop]\nfintek\nlogla [P:Verb]");

// Inspect all morphological candidates and derived POS (`Isim` -> `Sifat`):
for a in c.cozumle("önemli") {
    println!("{} ({:?} -> {:?})", a.bolutleme(), a.tur, a.son_tur());
}

// Contextual disambiguation with English-keyboard / ASCII tolerance (`cumle_esnek`):
let esnek = c.cumle_esnek(&["Ogrencilerimiz", "kitabini", "isikta", "okudu", "."]);
assert_eq!(esnek[1].as_ref().unwrap().kok, "kitap"); // "kitabini" -> root "kitap"

// High-precision OOV suffix stripping for unapostrophized technical terms:
assert_eq!(kokek::yedek_arama_koku("Dockerdan"), "docker");
assert_eq!(kokek::yedek_arama_koku("claude"), "claude"); // bare ASCII identifiers stay untouched
```

### 2. Tantivy (`kokek-tantivy`)

`kokek-tantivy` (`MIT OR Apache-2.0`, built with `default-features = false`) provides three indexing and query modes for Tantivy `0.27`:

1. **Disambiguated single root (`kaydet`, default):** Emits one contextually disambiguated root per token (plus `yedek_arama_koku` for OOV words like `"Dockerdan" → docker`); works directly with phrase queries (`"devlet bakanlığı"`) and `QueryParser::for_index`.
2. **Two-stage all-roots (`kaydet_iki_asamali` + `sorgu_ayristirici`):** Indexes all valid morphological and OOV root candidates at the same token position and queries with a single root for maximum recall (`100%`).
3. **ASCII-tolerant query parser (`sorgu_ayristirici_esnek`):** Matches both standard Turkish queries and ASCII-typed queries (`"isiktan"`, `"yeni gozluk"`, `"bakanligin"`) against either single-root or two-stage indexes.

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

    // Register single-root contextual analyzer (or `kaydet_iki_asamali(&index)` for all-roots):
    kokek_tantivy::kaydet(&index);

    let mut writer = index.writer(50_000_000)?;
    writer.add_document(doc!(
        baslik => "Circular",
        metin => "Parlak ışıktan sonra devlet bakanlığı yeni açıklama yaptı."
    ))?;
    writer.commit()?;

    // Parse queries with English-keyboard / ASCII tolerance (`esnek`):
    let parser = kokek_tantivy::sorgu_ayristirici_esnek(&index, vec![metin]);
    let reader = index.reader()?;
    let searcher = reader.searcher();

    let query = parser.parse_query("isiktan bakanligin")?; // Matches "ışıktan" & "bakanlığı"
    let hits = searcher.search(&query, &TopDocs::with_limit(5).order_by_score())?;
    assert_eq!(hits.len(), 1);
    Ok(())
}
```

**Measured Tantivy Retrieval (`cargo run --release -p kokek-tantivy --example kiyas`):**

- **Standard Turkish queries (`25` queries):** `kokek` single-root **`24/25`** (`96.0%` recall, `100.0%` precision) · `kokek` two-stage **`25/25`** (`100.0%` recall, `92.6%` precision) vs Tantivy Turkish `Snowball` **`17/25`** (`68.0%` recall, `94.4%` precision; misses verbal inflections like `okumak ↛ okuyamadı` and uppercase `Irmak → irmak`).
- **ASCII / English-keyboard queries (`14` queries):** `kokek` (`esnek`) **`14/14` (`100.0%` recall, `100.0%` precision)** vs Tantivy Turkish `Snowball` **`5/14` (`35.7%`)**.
- **`TrMorphTester` lexicon benchmark (`examples/kume_kiyas`, `163,078` words):** `kokek` reaches **`100.0% / 100.0%`** pair recall/precision on `136,517` single-root words and **`85.4%`** (`secimli`, ~50k words/s) / **`100.0%`** (`iki aşamalı`, ~57k words/s) gold root coverage across all words, vs `Snowball` **`3.0%`** same-root pair recall (`99.3%` precision).

### 3. Python (`kokek`)

Built with PyO3 (`abi3`, Python ≥ 3.10) and embedded PEP 561 `.pyi` stubs (`mypy --strict` clean). All calls release the GIL (`Cozumleyici` is thread-safe), `metin_toplu` / `arama_kokleri_toplu` process entire corpora in a single GIL-release pass, and `arama_kokleri` / `kok` bypass UD/UPOS tagging for high-throughput BM25, RAG, and `SQLite FTS5` indexing while preserving term frequency (`TF`):

```bash
maturin build --release --manifest-path python/Cargo.toml -o target/wheels
```

```python
import sqlite3
import kokek

# Initialize with optional custom dictionary entries:
c = kokek.Cozumleyici(sozluk="Trendyol [P:Prop]\nTogg [P:Prop]\nfintek")

# 1. Full sentence segmentation, contextual root, UD lemma, UPOS & O(1) char spans:
text = "Kitapları okuyamadım. Ankara'ya 1923'te gittik."
for sent in c.metin(text):
    for k in sent:
        assert text[k.bas:k.son] == k.metin  # Exact Python character offsets
        print(k.metin, k.kok, k.lemma, k.upos, k.analiz.bolutleme if k.analiz else None)

# 2. GIL-free batch processing for multi-document NLP & BM25 corpora:
nlp_docs = c.metin_toplu(["Doğadan ilham aldı.", "Cumhuriyet 1923'te kuruldu."])
bm25_tokens = c.arama_kokleri_toplu(
    ["Dockerdan konteyner indirdik, kitabı okuduk.", "Yeni gözlük aldı."]
)  # Fast contextual roots + OOV fallback, preserving order & TF (e.g. for bm25s / rank-bm25)

# 3. Single-term search root (`kok`), OOV helper, & SQLite FTS5 with ASCII query tolerance:
assert c.kok("kitaplarımızdan") == "kitap"
assert c.kok("isiktan", esnek=True) == "ışık"
assert kokek.yedek_arama_koku("Dockerdan") == "docker"

db = sqlite3.connect(":memory:")
db.execute("CREATE VIRTUAL TABLE docs USING fts5(ozgun, kokler, tokenize='unicode61')")
doc = "Parlak ışıktan yeni gözlük aldı."
db.execute("INSERT INTO docs VALUES (?, ?)", (doc, " ".join(c.arama_kokleri(doc))))
query = " ".join(c.arama_kokleri("isiktan yeni gozluk", esnek=True))  # -> "ışık yeni gözlük"
hits = db.execute("SELECT ozgun FROM docs WHERE kokler MATCH ? ORDER BY bm25(docs)", (query,)).fetchall()
assert len(hits) == 1
```

See [python/README.md](python/README.md) for full `bm25s`, `rank-bm25`, and `SQLite FTS5` recipes.

### 4. WebAssembly / JS & TS (`kokek-wasm`)

Zero `wasm-bindgen` and zero runtime dependencies (`MIT OR Apache-2.0`). Runs in modern browsers and Node.js (≥ 18) with bundled TypeScript declarations (`kokek.d.ts`) and compiled binary (`kokek_wasm.wasm`):

```js
import { yukle } from "kokek-wasm"; // or "./wasm/kokek.js" in static browser setups

// Load WASM + dictionary (auto-resolves bundled kokek_wasm.wasm in Node.js / bundlers):
const c = await yukle(undefined, {
  sozluk: "Docker [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]",
});

// Full contextual disambiguation with ASCII keyboard tolerance (`esnek: true`):
const analysis = c.metin("Ogrencilerimiz kitabini isikta okudu.", { esnek: true });

// Deduplicated roots (`kokler`), TF-preserving BM25 stream (`aramaTerimleri`), & raw UTF-8 `kok`:
console.log(c.kokler("Kitap aldı, kitabı okudu."));          // -> ["kitap", "al", "oku"]
console.log(c.aramaTerimleri("Kitap aldı, kitabı okudu."));  // -> ["kitap", "al", "kitap", "oku"]
console.log(c.kok("isiktan", { esnek: true }));              // -> "ışık" (`...` -> null)

// One-liner hooks for MiniSearch (contextual BM25 indexing + ASCII-tolerant queries):
const miniSearch = new MiniSearch({
  fields: ["baslik", "icerik"],
  tokenize: (text) => c.aramaTerimleri(text),                               // Preserves TF & context
  searchOptions: { tokenize: (q) => c.aramaTerimleri(q, { esnek: true }) }, // ASCII query support
  // Or single-term raw UTF-8 stemmer hook: processTerm: (term) => c.kok(term)
});

// One-liner custom tokenizer hook for Orama (`@orama/orama`):
const oramaDb = await create({
  schema: { baslik: "string", icerik: "string" },
  components: {
    tokenizer: {
      language: "turkish",
      normalizationCache: new Map(),
      tokenize: (text) => c.aramaTerimleri(text, { esnek: true }),
    },
  },
});
```

See [wasm/README.md](wasm/README.md) for complete `MiniSearch`, `Orama`, and `FlexSearch` integration snippets, and **[https://fatihaydost.github.io/kokek/](https://fatihaydost.github.io/kokek/)** for the live in-browser WASM showcase.

---

## Benchmarks & Evaluation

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
| Numeric tokens (number × suffix, `tools/sayi_aday.py`; corpus tokens) | 23,315 | 5,700 | 5 | 15 |

- Parity also holds at `100%` on larger generated sweeps (`2.17M` verbs, `620k` nouns, `482k` verb derivations), except for Zemberek's own generator/analyzer asymmetry on `âdemelma…` (`184` forms generated by Zemberek's generator that its own analyzer rejects).
- Remaining corpus diffs are single-letter apostrophe forms (`O'nu`, `Z'ye`, not split by Zemberek's tokenizer), OOV circumflex proper nouns (`Mevlânâ'nın`), and `#111` (`hâlâ ≠ hal+a`, our sole intentional divergence from Zemberek 0.17.1).
- *Note:* This table measures compatibility with Zemberek 0.17.1's candidate lattice, not independent linguistic accuracy.

### 2. Contextual Morphological Disambiguation (`TrMor2018`)

Evaluated on `TrMor2018` (`ai-ku`, MIT; Oflazer gold analyses: `34,673` sentences, `379,525` alphabetic tokens, `77,409` unique words; `python3 kiyas/olc.py`):

- **Primary document split (`<DOC>` index `% 10 == 9`, `32,784` tokens — zero intra-document context leakage):**
  Selected root accuracy: **`95.81%`** · Full morphological reading (root + POS + entire morpheme sequence): **`93.55%`**.
- **Sentence split (`BOLME=cumle`, sentence index `% 10 == 9`, `37,720` tokens):**
  Selected root accuracy: **`96.81%`** · Full morphological reading: **`94.40%`**.

Competitor comparison on the `37,720`-token sentence test split (single-core `taskset` throughput and RSS measured on 2026-11-08; `kokek` accuracy reflects current `data/secim.bin`):

| Tool | Coverage | Gold Root in Candidates | Selected Root Correct (Sentence Split) | Words/sec | Tokens/sec (in Sentence) | Load Time | Memory (RSS) |
|---|---:|---:|---:|---:|---:|---:|---:|
| **kokek** | 98.89% | 97.09% | **96.81%** (`<DOC>` split: **95.81%**) | **87,271** | **~60k–105k** | 94 ms | 58 MB |
| `Zemberek 0.17.1` (Java) | 98.89% | 97.09% | 93.96% | 47,345 | 21,267 | 1,313 ms | 251 MB |
| `akana-core 0.10` (Rust) | 98.88% | 96.92% | 92.89% | 59,775 | 76,503 | 69 ms | 54 MB |
| `zeyrek` (Python, sample) | 98.45% | 97.07% | 86.72% | 663 | 981 | 1,812 ms | 149 MB |
| `zemberek-python` (sample) | 99.79% | 99.48% | n/a | 1,291 | 256 | 5,264 ms | 198 MB |

> **Training-Scope Transparency (`data/secim.bin`, ~800 KB, MIT):** `kokek`'s averaged perceptron disambiguator is trained on the document-level `TrMor2018` `<DOC>` training split (`% 10 < 8`, with the `handtagged` subset strictly excluded via lock). `Zemberek 0.17.1` and `akana-core 0.10` ship their own external models and were not trained on `TrMor2018`; **`kokek` therefore holds an in-domain advantage on `TrMor2018`**. Candidate-lattice oracle ceiling on the test split is `97.01%` (remaining gap is primarily Oflazer vs. Zemberek root convention differences such as `uygulama`/`yönetici` vs. `uygula`/`yönet`).

### 3. Universal Dependencies Lemma (`UD_Turkish`)

Full UD test splits (`40,738` tokens, `LEMMA` column; `python3 kiyas/olc.py ud veri/ud/<name>-test.conllu`):

| Selected Lemma Accuracy | BOUN | IMST *(unseen / out-of-domain)* | Kenet | Penn | Weighted Total / 4-Set Macro Avg |
|---|---:|---:|---:|---:|---:|
| **kokek (`lemma`, `data/lemma.bin`)** | **93.91%** | **95.12%** | **93.15%** | **94.13%** | **93.90%** / **94.08%** |
| `kokek` (deep root, `TrMor` model) | 92.13% | 93.58% | 89.40% | 88.28% | — |
| `akana-core 0.10` | 91.22% | 93.58% | 90.34% | 91.68% | — |
| `Zemberek 0.17.1` | 91.92% | 93.10% | 89.84% | 88.05% | — |

Cross-ecosystem benchmark on the shared first 300 test sentences per dataset (`HEPSI_ORNEK=1 python3 kiyas/olc.py ...`; UD evaluates lexicalized `LEMMA`, TrMor evaluates Oflazer deep root; measured 2026-11-08):

| Tool | BOUN | IMST | Kenet | Penn | UD Total (`10,101` tok) | TrMor (`2,334` tok) |
|---|---:|---:|---:|---:|---:|---:|
| **kokek (`lemma`, 11-08)** | **94.40%** | **94.97%** | **92.41%** | **92.41%** | **93.57%** | 91.35% |
| `kokek` (deep root, 11-08) | 91.73% | 92.72% | 88.68% | 88.38% | 90.42% | 96.40% |
| `VNLP 0.2.4` (`evaluate=True`) | 91.82% | 92.45% | 89.55% | 91.40% | 91.27% | **97.43%** |
| `akana-core 0.10` | 90.78% | 93.14% | 89.77% | 90.39% | 90.94% | 93.14% |
| `Zemberek 0.17.1` | 91.43% | 92.77% | 89.44% | 87.88% | 90.43% | 94.56% |
| `zemberek-python` | 91.40% | 92.72% | 89.44% | 87.88% | 90.41% | 94.52% |
| `Stanza 1.15` (IMST model) | 90.81% | 92.77% | 87.07% | 85.41% | 89.08% | 88.39% |
| `zeyrek` | 83.65% | 87.41% | 83.72% | 80.97% | 83.90% | 87.15% |
| `Trankit 1.1` (IMST model) | 79.22% | 90.85% | 75.94% | 76.40% | 80.26% | 77.55% |
| `spaCy tr_core_news_md` | 81.82% | 77.30% | 77.33% | 80.24% | 79.32% | 78.45% |
| `lemmaturk 0.1` | 77.56% | 80.23% | 79.36% | 70.91% | 77.17% | 75.32% |
| `trnlp 0.2.3` | 74.98% | 77.53% | 78.53% | 71.13% | 75.63% | 76.09% |

> **Training-Scope Transparency (`data/lemma.bin`, ~1.66 MB, CC BY-SA 4.0):** Trained exclusively on `UD_Turkish-BOUN`, `UD_Turkish-Kenet`, and `UD_Turkish-Penn` train/dev splits (`handtagged` and `IMST` are blocked by `assert!` at training time). `kokek` has an in-domain advantage on `BOUN`/`Kenet`/`Penn`, whereas **`UD_Turkish-IMST` (`95.12%` full test) is a strictly unseen out-of-domain benchmark**. Conversely, `Stanza 1.15` and `Trankit 1.1` are trained on `IMST`, and `VNLP 0.2.4` was trained on `TrMor` (with potential split overlap on the `TrMor` column). Approximate neural/Python sentence throughput: `VNLP` ~8 tok/s, `Stanza` ~30 tok/s, `Trankit` ~130 tok/s, `spaCy` ~225 tok/s.

### 4. Universal Dependencies UPOS Tagging (`UD_Turkish`)

Full UD test splits (`50,114` CoNLL-U tokens / `49,637` MWT surface tokens) with `data/upos.bin` (~2.25 MB, `CC BY-SA 4.0`):

| Metric | BOUN | IMST *(unseen / out-of-domain)* | Kenet | Penn | Weighted Total |
|---|---:|---:|---:|---:|---:|
| **kokek (CoNLL-U tokens)** | **89.48%** | **88.66%** | **92.02%** | **93.40%** | **91.00%** |
| **kokek (MWT surface tokens)** | **89.73%** | **89.65%** | **92.02%** | **93.40%** | **91.28%** |

Shared 300-sentence comparison (`python3 kiyas/upos_olc.py`, `12,296` tokens including punctuation, single-core):

| Tool | BOUN | IMST | Kenet | Penn | Total (`12,296` tok) | Tokens/sec |
|---|---:|---:|---:|---:|---:|---:|
| **kokek** | **89.56%** | 90.42% | **91.71%** | **92.55%** | **~91.0%** | **~50k–68k** |
| `Stanza 1.15` | 87.09% | 92.51% | 85.47% | 85.73% | 87.56% | ~50–80 |
| `Trankit 1.1` | 85.06% | **94.67%** | 82.97% | 83.06% | 86.18% | ~50–70 |
| `VNLP 0.2.4` | 85.17% | 90.94% | 84.43% | 82.88% | 85.74% | ~5 |
| `spaCy tr_core_news_md` | 85.94% | 90.09% | 83.57% | 82.21% | 85.42% | ~230–310 |
| `akana-core 0.10` *(mapped POS)* | 78.65% | 81.10% | 83.00% | 78.54% | 80.28% | ~55k–70k |
| `Zemberek 0.17.1` *(mapped POS)* | 79.02% | 80.25% | 82.46% | 76.43% | 79.60% | ~5k–7k |

> **Training-Scope Transparency (`data/upos.bin`, ~2.25 MB, CC BY-SA 4.0):** `kokek` was trained exclusively on `BOUN`, `Kenet`, and `Penn` train/dev splits; **`UD_Turkish-IMST` (`88.66%` CoNLL-U / `89.65%` MWT) is completely out-of-domain**. `Stanza` and `Trankit` use `IMST`-trained models (`Trankit` runs joint `posdep` dependency parsing), `spaCy` is `BOUN`-trained, and `VNLP` was trained across all four treebanks. `Zemberek` and `akana` do not emit native UD tags; their rows reflect approximate inventory mapping (`SCONJ`, `SYM`, and most `AUX` tags are never emitted).

### 5. Token & Sentence Segmentation (`UD_Turkish`)

Token boundary / sentence boundary F1 across full UD test splits (`python3 kiyas/bolut_olc.py`):

| F1 (Token / Sentence) | BOUN | IMST | Kenet | Penn |
|---|---:|---:|---:|---:|
| **kokek** | **98.99% / 92.82%** | **99.41% / 98.55%** | **100.00% / 97.28%** | **98.16% / 90.46%** |
| `Zemberek 0.17.1` | 98.94% / 90.82% | 99.32% / 97.04% | 100.00% / 97.10% | 97.95% / 90.42% |
| `akana-core 0.10` | 98.38% / 89.51% | 97.07% / 96.01% | 100.00% / 97.10% | 97.14% / 88.23% |

*Transparency note:* Abbreviation lists derive from Zemberek's TDK abbreviations; hyphenated and institutional edge cases in the UD test splits were inspected while refining boundary rules, giving `kokek` a slight rule-tuning advantage in this table.

---

## Licensing

| Component | License | Included in `--no-default-features`, `kokek-tantivy`, & `kokek-wasm`? | Included in default `kokek` (`ud`) & Python wheel? |
|---|---|---|---|
| Source code (`src/`, `tantivy/`, `wasm/`, `python/`) | `MIT OR Apache-2.0` ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)) | Yes | Yes |
| Lexicon & abbreviations (`data/zemberek/*`, from Zemberek-NLP) | `Apache-2.0` ([NOTICE](NOTICE)) | Yes | Yes |
| Deep-root disambiguation model (`data/secim.bin`, ~800 KB, from `TrMor2018`) | `MIT` ([NOTICE](NOTICE)) | Yes | Yes |
| UD lemma & UPOS models (`data/lemma.bin` ~1.66 MB, `data/upos.bin` ~2.25 MB, from `UD_Turkish-BOUN/Kenet/Penn`) | **`CC BY-SA 4.0`** ([NOTICE](NOTICE)) | **No** *(100% `MIT OR Apache-2.0`)* | **Yes** |

- Benchmark evaluation corpora (`TrMorphTester`, `CC BY-SA 4.0`) are not stored in the repository and are fetched on demand via `tools/altin-veri.sh`.
- Full attribution and upstream license notices are documented in [NOTICE](NOTICE).
