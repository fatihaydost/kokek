# kokek Architecture (v0.5 Platform)

This document defines the modular system architecture for `kokek` across the completed **v0.3** (`v0.3-arch`), **Phase 1 / v0.4**, and **Phase 2 / v0.5** (`v0.5-norm`, `0.5.0`) milestones. All domain terms follow [GLOSSARY.md](GLOSSARY.md). For byte-exact binary layouts, core module interfaces, phase designs, and key trade-offs, see:

- **Pre-refactor engineering baseline (v0.3, historical):** [tarihce/BASELINE.md](tarihce/BASELINE.md)
- **Zero-copy binary formats (`KKL2` / `KKM1` / `KKN1`):** [specs/binary-formats.md](specs/binary-formats.md)
- **Core engine baseline spec (v0.3, evolved by ADR-0005..0007):** [specs/core-engine.md](specs/core-engine.md)
- **Normalization crate (`kokek-norm`, Phase 2):** [crates/kokek-norm/README.md](../crates/kokek-norm/README.md)
- **Architecture Decision Records:** [ADR-0001](adr/0001-workspace-and-zero-dep-core.md) · [ADR-0002](adr/0002-versioned-zero-copy-binary-formats.md) · [ADR-0003](adr/0003-bidirectional-automaton-and-strict-parity.md) · [ADR-0004](adr/0004-english-primary-api-and-compat.md) · [ADR-0005](adr/0005-kkl2-sparse-attrs-and-multipron.md) · [ADR-0006](adr/0006-zemberek-0201-parity.md) · [ADR-0007](adr/0007-kkn1-shared-norm-format-and-dual-decoders.md)

---

## 1. Design Principles

`kokek` (`0.5.0`) is structured around **deep modules** placed at clean **seams**:

- **Depth over fragmentation:** Callers interact with small, stable interfaces (`Analyzer`, `AnalyzerBuilder`, `Analysis`, `Token`, `Span`, `ConlluSentence`, `KokekError` in `kokek-core`; `Normalizer`, `NormalizedSentence`, `SpanEdit`, `SpellSuggestion`, `NormalizationModel` in `kokek-norm`) that hide morphophonemics, FST-equivalent graph traversal, zero-copy binary lookup, contextual Viterbi / Semi-Markov decoding, and caching behind cohesive seams.
- **Locality for maintainers:** Phonology, morphotactics, exact/ASCII matching, and output formatting each live in one place. Fixing a suffix rule or harmony edge case simultaneously updates exact analysis, ASCII-flexible analysis, surface generation, and normalization candidates.
- **Thin adapters at target seams:** Tantivy, Python, WebAssembly, and CLI adapters perform marshaling and ecosystem integration only—zero linguistic logic or duplicated training/parsing code lives in adapters.
- **Zero-dependency, zero-`unsafe` core & normalization:** `kokek-core`, `kokek-ud-data`, `kokek-norm`, and `kokek-cli` have **0 external default runtime dependencies**, enable `#![forbid(unsafe_code)]`, and forbid panicking `.unwrap()`/`.expect()` calls on runtime paths (`kokek-wasm` isolates all `unsafe` inside `wasm/src/abi.rs`, verified with Miri `-Zmiri-strict-provenance`).

---

## 2. Cargo Workspace Topology (`0.5.0`)

```text
kokek/ (root workspace + thin `kokek` compatibility façade crate; v0.5.0)
├── crates/
│   ├── kokek-core       # Zero-dep morphology/format engine + `data/lexicon*.kkl1`, `secim*.kkm1` (MIT OR Apache-2.0)
│   ├── kokek-ud-data    # Isolated CC-BY-SA-4.0 UD weights (`data/lemma.kkm1`, `upos.kkm1`; opt-in `ud` feature)
│   ├── kokek-norm       # Zero-dep deasciifier, Semi-Markov normalizer, LM spellchecker + `data/norm.kkn1` (MIT OR Apache-2.0; ODC-By 1.0 Produced Work)
│   ├── kokek-compiler   # Offline `.dict`/model compiler & verifier (`KKL2`, `KKM1`, `KKN1`)
│   ├── kokek-train      # Offline training, ablation & eval (8 binaries, e.g. `egit`, `egit_upos`, `egit_norm`, `norm_olc`, `olc_kume`)
│   └── kokek-cli        # Zero-dep CLI (`analyze`, `stem`, `generate`, `deasciify`, `normalize`, `spell`, `inspect`)
├── tantivy/             # `kokek-tantivy`: Tantivy Tokenizer & QueryParser adapter (MIT OR Apache-2.0, no `ud`)
├── python/              # `kokek` PyO3 `abi3-py310` wheel (`Analyzer` + `Normalizer` + `kokek.compat`, standalone manifest)
├── wasm/                # `kokek-wasm`: C ABI + zero-dep ES module (`kokek.js`/`kokek.d.ts`, slim `< 2.3 MB` + opt-in lazy `norm-engine`)
├── demo/                # Static browser workbench (`index.html`, `tezgah.js`) with lazy-loaded `./norm.kkn1` tab
└── docs/                # `README.md`, `ARCHITECTURE.md`, `GLOSSARY.md`, `olcumler.md`, `benchmarks.md`, `specs/`, `adr/0001..0007`, `tarihce/`
```

| Crate / Package | Role | Runtime Deps | Default License |
|---|---|---|---|
| `kokek` (root) | Thin crates.io façade re-exporting `kokek-core` + `tr` aliases (`default = []`; optional `ud`, `norm`, `serde`, `rayon`) | `kokek-core` (optional `kokek-ud-data`, `kokek-norm`) | `MIT OR Apache-2.0` |
| `kokek-core` | Deep morphological analysis, generation, disambiguation, tokenization & 6-format module (`#![forbid(unsafe_code)]`) | **0 external** (`std` only; optional `ud` → `kokek-ud-data`, `serde`, `rayon`, internal `train-hooks`) | `MIT OR Apache-2.0` (`+ CC-BY-SA-4.0` if `ud` enabled) |
| `kokek-ud-data` | Zero-copy `lemma.kkm1` & `upos.kkm1` weight bundle (`#![forbid(unsafe_code)]`) | **0 external** | `CC-BY-SA-4.0` |
| `kokek-norm` | Contextual deasciifier, Semi-Markov `SpanNormalizer` & LM+context `SpellChecker` over zero-copy `KKN1` (`#![forbid(unsafe_code)]`) | `kokek-core` only (**0 external**; optional `serde`, `embedded-model` [default], `train-hooks`) | `MIT OR Apache-2.0` (`NOTICE`: `ODC-By 1.0` Produced Work) |
| `kokek-compiler` | Offline compiler & verifier: `.dict` → `KKL2`, models → `KKM1`, `KKNR` → `KKN1` | Offline tool only | `MIT OR Apache-2.0` |
| `kokek-train` | Offline trainers & evaluators (8 binaries, incl. `egit`, `egit_upos`, `egit_norm`, `norm_olc`, `olc_kume`) | Offline tool only | `MIT OR Apache-2.0` |
| `kokek-tantivy` | Tantivy `Tokenizer` + `QueryParser` adapter | `kokek` (`default-features = false`), `tantivy` | `MIT OR Apache-2.0` |
| `python/` (`kokek`) | PyO3 `abi3-py310` native wheel (`Analyzer` + `Normalizer`) + `kokek.compat` | `kokek-core` (`ud`), `kokek-norm`, `pyo3` | `(MIT OR Apache-2.0) AND CC-BY-SA-4.0` |
| `wasm/` (`kokek-wasm`) | Dependency-free C ABI + ES module (`kokek.js`/`kokek.d.ts`); slim `2,293,670 B` (`no norm-engine`), full opt-in lazy `loadNormalizer()` (`12.44 MiB` linear mem) | `kokek-core` (`no-default`), optional `kokek-norm` (`no-default`) | `MIT OR Apache-2.0` |
| `kokek-cli` | Command-line tool (`default = ["norm"]`, optional `ud`, `--no-default-features` morphology-only) | `kokek-core`, optional `kokek-norm` (**0 external**) | `MIT OR Apache-2.0` |
| Future Phases 3–5 | `kokek-dep` (Phase 3), `kokek-ner`/`pii` (Phase 4), `kokek-gec`/`embed` (Phase 5), `kokek-sqlite` | Opt-in crates on `kokek-core` | `MIT OR Apache-2.0` (per-crate weights separated) |

Separating `kokek-compiler`, `kokek-train`, `kokek-ud-data`, and `kokek-norm` out of `kokek-core` guarantees that offline parsers/trainers, `CC-BY-SA-4.0` weights, and `8.17 MB` normalization models never pollute minimal native or slim WebAssembly builds.

---

## 3. Core Module Seams (`crates/kokek-core`)

The original v0.1 monolith (`src/lib.rs` 2,596 LOC, `src/secim.rs` 2,214 LOC) was decomposed into 13 modules in `crates/kokek-core/src` (~41.9k LOC in v0.5, leaving a thin root facade `src/lib.rs`). Note that the current internal module graph is **not strictly acyclic**: mutual dependencies exist between `analyze ↔ normalize` and `disambig ↔ ud`, plus `analyze → ud → format → analyze` (tracked for refactoring before Phase 3):

```text
                      ┌───────────────┐
                      │    analyze    │◀──────────┐
                      └───┬───┬───┬───┘           │
         ┌────────────────┤   │   ├───────┐       │
         ▼                ▼   │   ▼       ▼       │
   ┌──────────┐    ┌──────────┴──┐│ ┌──────────┐ ┌┴───────┐
   │ generate │    │  normalize  ││ │ disambig │ │ format │
   └────┬─────┘    └──────┬──────┘│ └────┬─────┘ └▲───────┘
        │         (calls analyze) │      ▲▼       │
        │                 │       │  ┌───┴────┐   │
        ▼                 ▼       ▼  │   ud   │───┘
   ┌───────────┐   ┌──────────────┐  └───┬────┘
   │ automaton │──▶│   lexicon    │◀─────┤
   └─────┬─────┘   └──────┬───────┘      │
         │                │ ┌──────────┐ │
         ▼                ▼ │ tokenize │─┘
   ┌───────────┐          │ └────┬─────┘
   │ phonology │◀─────────┴──────┘
   └─────┬─────┘
         ▼
   ┌───────────┐          ┌───────────────────────────┐
   │   error   │          │ tr (thin Turkish aliases) │
   └───────────┘          └───────────────────────────┘
```

| Module | Interface & Responsibility | Hidden Implementation Depth |
|---|---|---|
| `error` | `KokekError` (`#[non_exhaustive]`, `std::error::Error + Display`), `Result<T>` | Zero-dependency typed error reporting for format validation, dictionary overlays, generation, and limits |
| `phonology` | Harmony context, consonant mutation, archiphoneme realization, `syllabify()`, `number_reading()`, Turkish case/ASCII folding | Exact & ASCII pre-filtering, archiphoneme template engine (`A`/`I`/`D`/`C`/`+`/`~`/`!`), strict Turkish syllabification |
| `lexicon` | `CompiledLexicon` (`KKL2` zero-copy reader), `OverlayLexicon`, `Pos`, `PronounKind`, `VerbStemKind`, `RootAttr` | Zero-copy byte-slice lookup over shared `&'static` lexicon + O(1)-cloneable user overlay; unified root/stem/POS-mask/stem-base/abbreviation queries |
| `automaton` | Static morphotactic state & transition tables, shared condition evaluator | Data-driven representation of Turkish nominal, pronominal, verbal, copula, and derivational transitions (Zemberek `0.20.1` segmentation-level `Strict` parity, ADR-0006) |
| `analyze` | `Analyzer`, `AnalyzerBuilder`, `Analysis`, `Morpheme`, `AnalysisMode`, `CacheConfig`, `fallback_root()`, `fallback_roots()`, `restore_diacritics()`, `split_compound()`, `Analysis::to_ud_feats()` | Internal `pub(crate)` `MatchPolicy` (`ExactPolicy` / `AsciiPolicy`) graph search, apostrophe/number/hyphen handling, derivation-preserving `stem()`, configurable caching |
| `generate` | `generate(root, pos, morphemes)`, `attach(word, suffix_spec)` | Bidirectional traversal of `automaton` + `phonology` handling voicing, syncope, inverse harmony (`saat`→`saatte`), apostrophes, abbreviations, and numerals |
| `disambig` | `QuantizedModel` (`KKM1` zero-copy reader), `UposModel`, `Cumle`, exact Viterbi & greedy decoders | Runtime-only feature extraction, exact Viterbi sequence decoding with bottleneck resets, candidate-surface scoring for `Flexible` mode |
| `normalize` | `Informal` normalizer (`informal.rs`), pure-Rust `suggest()` seam (`suggest.rs`) | Opt-in colloquial/social-media rewrite rules (`Informal`) and WASM-safe weighted edit-distance spelling suggestions |
| `format` | `OutputFormat` (`ZemberekDefault`, `Oflazer` 4 dialects, `Conllu`, `Apertium`, `UniMorph`, `Leipzig`), `ConlluSentence`, `ConlluToken`, `ConlluMwtSpan`, `MwtSplitMode` | Lossless CoNLL-U parse/render round-trip, Oflazer/IG decomposition, rule-based formatting with zero learned weights |
| `tokenize` | `Span<'a>`, `SpanKind` (`Word`, `Number`, `Punctuation`, `Address`), `tokenize()`, `sentences()`, `sentence_spans()` | Single-pass zero-copy UTF-8 span slicing with Turkish abbreviation, lowercase homograph collision (`bul.`, `öl.`), ordinal, URL, and handle recognition |
| `ud` | `UdFeats` / `Analysis::to_ud_feats()` (always compiled, `MIT OR Apache-2.0`); under `#[cfg(feature = "ud")]`: `UposTag`, `Reading`, UD `lemma` & `upos` inference | Rule-based `ud::feats` projection (0 weights) + feature-gated zero-copy `lemma.kkm1` and `upos.kkm1` inference (`ud::lemma`, `ud::upos`; `UposModel` itself lives in `disambig`) |
| `tr` | Backward-compatible Turkish type & method aliases (`Cozumleyici`, `Analiz`, `Ek`, `Tur`, `Parca`, `ParcaTuru`, `Okuma`) | Thin zero-cost re-exports and delegating shims—zero duplicated logic |

---

## 4. Eliminating 4× Runtime `.dict` Re-Parsing

In v0.1, the embedded Zemberek text dictionaries (816,345 B across 6 `.dict` files, 66,770 deduplicated roots) are parsed **four separate times** at runtime into independent heap-allocated `HashMap`s—costing **108.4 ms** on `Cozumleyici::new()`, **160.5 ms** on the first `Analiz::govde()` call, and spiking peak RSS (`VmHWM`) to **64.9–124.2 MB** (see [tarihce/BASELINE.md](tarihce/BASELINE.md)):

| # | v0.1 Parse Site | Files Re-Parsed at Runtime | Heap Allocation Trigger |
|---|---|---|---|
| 1 | `src/sozluk.rs::Sozluk::yukle` | All 6 `.dict` files | Every `Cozumleyici::new()` and every WASM `sozluk_sifirla()` |
| 2 | `src/secim.rs::sozluk_kok_turleri` | 5 verified `.dict` files | First UD lemma/UPOS sentence (`OnceLock<HizliMap<u64, u32>>`) |
| 3 | `src/bolutleme.rs::kisaltma_tablosu` | `noktali-kisaltmalar.txt` + `master-dictionary.dict` | First tokenization (`OnceLock<KisaltmaTablosu>`) |
| 4 | `src/lib.rs::govde_taban_haritasi` | Calls `Sozluk::yukle()` again (all 6 `.dict` files) | First `Analiz::govde()` call (`OnceLock<HizliMap<(String, Tur), GovdeTabanBilgi>>`) |

### v0.3 Unified Lexicon Architecture

`kokek-compiler` compiles all 6 Zemberek `.dict` files and `noktali-kisaltmalar.txt` **once offline** into a single immutable binary image (`data/lexicon.kkl1`: 1,799,760 B raw / 647,005 B `gzip -9`) embedded via `include_bytes!`:

1. **`&'static CompiledLexicon` (immutable baseline):** Exposes zero-copy queries for all four consumers—surface stems (`G[stem] -> &[StemRecord]`), ASCII-folded stems (`A[ascii] -> &[StemId]`), verified root POS bitmasks (`sozluk_kok_turleri`, derived directly from `G[root]` + `verified_root_count`), derivation stem-base overrides (`govde_taban_haritasi`, derived from `G[root]` + sparse tables), compounds/pronunciations, and tokenizer abbreviations/collision sets—directly from the embedded byte slice with **0 B heap allocation and `< 0.01 ms` static load** (`~1.4 ms` with CRC-32 validation).
2. **`Arc<OverlayLexicon>` (lightweight per-analyzer extension):** Holds only user-added runtime entries from `add_dictionary()` (e.g., `"Togg [P:Prop]"`, `"fintek"`). Lookups check the small overlay (empty by default, costing a single branch) alongside `&'static CompiledLexicon`.
3. **O(1) clone and reset:** Cloning an `Analyzer` increments an `Arc` refcount. Resetting custom entries (including WASM `reset_dictionary` / `sozluk_sifirla`) swaps in an empty overlay in O(1) instead of reparsing 816 KB of `.dict` text.

---

## 5. Versioned Zero-Copy Binary Formats (`KKL2`, `KKM1` & `KKN1`)

All runtime artifacts are self-describing, little-endian, IEEE CRC-32 checksum-verified, and decoded in **100% safe Rust** (`from_le_bytes` / slice indexing—no `unsafe` transmutation or alignment UB, no external crates):

- **`KKL2` (`crates/kokek-core/data/lexicon.kkl1`, Apache-2.0 — `1,828,200 B` raw, `67,465` roots, `0 B` heap):** Evolved from v0.3 `KKL1` via [ADR-0005](adr/0005-kkl2-sparse-attrs-and-multipron.md) (`version = 2`, 208 B header, sparse `extra_attrs` for `Vulgar`/`LocaleEn`/`NoQuote`/`FamilyMember`/`NoSuffix`, and multi-pronunciation `extra_pron` for Zemberek `0.20.1`/master parity via [ADR-0006](adr/0006-zemberek-0201-parity.md)). Slim variant `lexicon_slim.kkl1` (`1,209,400 B`) serves `kokek_wasm_slim.wasm`.
- **`KKM1` (`crates/kokek-core/data/secim.kkm1`, `crates/kokek-ud-data/data/{lemma,upos}.kkm1` — `0 B` heap, `< 0.01 ms` static load):** 32 B 8-byte-aligned header + **2-Level Radix-16 Prefix-Elided Sorted Buckets** with linear `i16` quantization (`secim.kkm1`: `1,464,208 B`; `lemma.kkm1`: `620,768 B`; `upos.kkm1` v2: `1,944,264 B`).
- **`KKN1` (`crates/kokek-norm/data/norm.kkn1`, MIT OR Apache-2.0 / `ODC-By 1.0` Produced Work — `8,172,936 B` raw / `6,869,288 B` `gzip -9`, `0.031 ms` cold attach):** Single zero-copy statistical bundle ([ADR-0007](adr/0007-kkn1-shared-norm-format-and-dual-decoders.md)) with 8 sections (`S0` unigram, `S1` bigram, `S2` char harmony, `S3` foreign/brand/acronym/emoticon guards, `S4` deasciifier weights `v2`, `S5` consonant-skeleton index, `S6` split/merge tables, `S7` span-normalizer weights `v2`) backed by `Arc<Vec<u8>>` zero-double-copy loading in `NormalizationModel::from_vec` (`12.44 MiB` linear memory in WASM).

Deterministic `schema_hash` verification ensures that feature-extractor changes never silently mis-score against stale model weights; mismatches fail fast with `Err(KokekError::SchemaMismatch)`. See [specs/binary-formats.md](specs/binary-formats.md) for exact byte offsets, lookup layouts, and quantization proofs, and [ADR-0002](adr/0002-versioned-zero-copy-binary-formats.md) / [ADR-0005](adr/0005-kkl2-sparse-attrs-and-multipron.md) / [ADR-0007](adr/0007-kkn1-shared-norm-format-and-dual-decoders.md) for trade-offs.

---

## 6. Concurrency, Configuration & Error Model

### Thread Safety (`Clone + Send + Sync`)

`Analyzer` is `Clone + Send + Sync` by construction:

- Immutable baseline data (`&'static CompiledLexicon`, `&'static QuantizedModel`, optional `UposModel`) lives in static read-only memory.
- Runtime custom entries live in `Option<Arc<OverlayLexicon>>` (copy-on-write on `&mut self` `add_dictionary()`, lock-free shared reads across threads in Rust and Tantivy).
- In `kokek-core` and `kokek-tantivy`, `CacheConfig::Disabled` and `CacheConfig::ThreadLocal` read paths require **no cross-thread locks** (`CacheConfig::Bounded` uses an internal `RwLock` across shared clones).

### Configurable Caching (`CacheConfig`)

v0.1 hardcoded a global `thread_local!` 8,192-slot cache (`4,096` on `wasm32`) that could neither be disabled for deterministic memory bounds nor shared across worker pools. v0.3 exposes explicit cache control on `AnalyzerBuilder`:

- `CacheConfig::Disabled` — zero per-word cache memory (ideal for memory-constrained WASM or streaming unique tokens).
- `CacheConfig::ThreadLocal(usize)` — fast per-thread direct-mapped cache keyed by `(lexicon_version, mode, word_bytes)`, where `lexicon_version` distinguishes `OverlayLexicon::version` as well as custom `with_lexicon_bytes` base lexicons (`base_lexicon_id`), and `mode` prevents cross-`AnalysisMode` collisions.
- `CacheConfig::Bounded(usize)` — analyzer-owned bounded cache guarded by an internal `RwLock`, providing a predictable memory cap.

### `AnalyzerBuilder`

```rust
let analyzer = Analyzer::builder()
    .mode(AnalysisMode::Flexible)
    .cache(CacheConfig::ThreadLocal(4096))
    .add_dictionary("Togg [P:Prop]\nfintek\n")?
    .build()?;
```

`AnalyzerBuilder` also accepts custom `KKL1` / `KKM1` byte slices (`with_lexicon_bytes`, `with_analysis_model_bytes`, and under `ud`, `with_lemma_model_bytes` / `with_upos_model_bytes`) for runtime model injection and testing without filesystem coupling.

### Typed Error Handling (`KokekError`)

`kokek-core` forbids `.unwrap()` and `.expect()` on runtime library and binary paths (enforced in CI on `--lib --bins` by `-D clippy::unwrap_used -D clippy::expect_used`). Fallible operations return `Result<T, KokekError>`, where `KokekError` (`#[non_exhaustive]`, `std::error::Error + Display`) defines:

- Format validation: `InvalidMagic`, `UnsupportedVersion`, `CorruptChecksum`, `TruncatedData`, `InvalidLayout`, `SchemaMismatch`, `ModelKindMismatch`
- Runtime & generation: `InvalidDictionaryLine`, `UnknownRoot`, `InvalidMorphemeSequence`, `InputTooLong`
- Native I/O: `Io(std::io::Error)`

---

## 7. Thin Target Adapters & Isolated WASM C ABI

- **`kokek-tantivy`:** Wraps `Analyzer` (which is cheaply `Clone + Send + Sync` via its internal `Arc` overlay) behind Tantivy's `Tokenizer` and `QueryParser` seams (`register`, `TokenizerMode`, English query parser helpers + thin Turkish aliases; `#![forbid(unsafe_code)]`). Depends on the root `kokek` facade with `default-features = false` (`MIT OR Apache-2.0`).
- **`kokek-python`:** PyO3 `abi3-py310` module (`#![forbid(unsafe_code)]`) releasing the GIL (`py.detach`) on every analysis call. Because Python's `#[pyclass]` exposes mutable `add_dictionary()` / `reset_dictionary()` methods, it guards its inner `Analyzer` with safe `RwLock` helpers mapping poison errors to `PyRuntimeError` (holding the read lock across analysis calls, with zero v0.1 prod `.unwrap()` calls). Replaces duplicated English/Turkish method bodies with thin delegations, exposes English `SpanKind` (`"word" | "number" | "punctuation" | "address"`) and `Pos` names, and adds a pure-Python `kokek.compat` module offering 1-line drop-in shims for `zeyrek` and `TurkishStemmer`.
- **`kokek-wasm`:** Compiles directly to `wasm32-unknown-unknown` without `wasm-bindgen`, exposing a minimal C ABI + zero-dependency ES module (`kokek.js` / `kokek.d.ts`). All `unsafe` pointer/slice conversions and buffer allocations are isolated inside a single small audited `abi.rs` submodule (`miri`-testable on host targets). All v0.1 `.unwrap()` calls (10 prod / 30 total) and `Mutex` poison panics are removed; `reset_dictionary` swaps the `OverlayLexicon` in O(1).
- **`kokek-cli` & future `kokek-sqlite`:** Thin consumers over `kokek-core`'s public seam, adding no morphological logic of their own.

---

## 8. License & Feature Boundary

`kokek` enforces a strict compile-time separation between permissive (`MIT OR Apache-2.0`) and share-alike (`CC BY-SA 4.0`) artifacts:

| Artifact / Feature | Included Data & Weights | Upstream Training / Source Data | Effective License |
|---|---|---|---|
| `kokek-core` (`default = []`) | Rust engine + `lexicon.kkl1` (`KKL2`) + `secim.kkm1` + `format` (`Conllu`, `OflazerStrict`, `Apertium`, `UniMorph`, `Leipzig`, `UdFeats`) | Zemberek `.dict` `4ff17019` (Apache-2.0) + TrMor2018 (MIT) | **`MIT OR Apache-2.0`** |
| `kokek-norm` (`default = ["embedded-model"]`) | Rust normalizer/deasciifier/spellchecker + `norm.kkn1` (`KKN1`) | `FineWeb-2` Turkish (`ODC-By 1.0`, Produced Work notice in `NOTICE`) + TrMor2018 (MIT) | **`MIT OR Apache-2.0`** (`ODC-By 1.0` attribution) |
| `kokek-ud-data` (`features = ["ud"]`) | `lemma.kkm1` + `upos.kkm1` (`UposTag`, UD `lemma`, full `Token` reading) | UD_Turkish-BOUN, UD_Turkish-Kenet, UD_Turkish-Penn (CC BY-SA 4.0) | **`CC-BY-SA-4.0`** (combined: `(MIT OR Apache-2.0) AND CC-BY-SA-4.0`) |
| `kokek-tantivy`, `kokek-wasm`, `kokek-cli` (default) | Depend on `kokek-core` (`no-default`) + optional `kokek-norm` | Permissive artifacts only (`0` `CC-BY-SA` files in `.crate` / WASM tarballs) | **`MIT OR Apache-2.0`** |
| **Strictly Excluded** | **Never included in any build or training script** | **UD_Turkish-IMST (`CC BY-NC-SA 4.0`), `#Turki$hTweets`, TrMor2018 `handtagged`** | Excluded (test-only / non-commercial restriction) |

`UdFeats` and `kokek_core::format` (`OflazerStrict`, `Conllu`, `Apertium`, `UniMorph`, `Leipzig`) are pure rule-based projections with zero learned weights, so they remain available in pure `MIT OR Apache-2.0` builds without enabling `ud`.

---

## 9. Related Specifications & Verification

- [GLOSSARY.md](GLOSSARY.md) — Canonical domain vocabulary, cross-channel `SpanOp` casing contract, and rejected synonyms
- [tarihce/BASELINE.md](tarihce/BASELINE.md) — Historical v0.1 baseline before the v0.3 refactor
- [specs/binary-formats.md](specs/binary-formats.md) — Byte-exact `KKL2`, `KKM1`, and `KKN1` (`v2` schema hashes) layouts and proofs
- [specs/core-engine.md](specs/core-engine.md) — Historical v0.3 core engine specification (evolved by [ADR-0005](adr/0005-kkl2-sparse-attrs-and-multipron.md)–[ADR-0007](adr/0007-kkn1-shared-norm-format-and-dual-decoders.md))
- [crates/kokek-norm/README.md](../crates/kokek-norm/README.md) — Phase 2 normalization crate (`Deasciifier`, `SpanNormalizer`, `SpellChecker`, `KKN1`)
- [adr/](adr/) — Hard-to-reverse architectural decisions (`0001`–`0007`)
