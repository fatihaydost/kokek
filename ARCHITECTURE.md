# kokek Architecture (v0.3)

This document defines the target v0.3 system architecture for `kokek`. All domain terms follow [GLOSSARY.md](GLOSSARY.md). For byte-exact binary layouts, core module interfaces, pre-refactor measurements, and key trade-offs, see:

- **Pre-refactor engineering baseline:** [docs/BASELINE.md](docs/BASELINE.md)
- **Zero-copy binary formats (`KKL1` / `KKM1`):** [docs/specs/binary-formats.md](docs/specs/binary-formats.md)
- **Core engine, bidirectional morphotactics & execution slices:** [docs/specs/core-engine.md](docs/specs/core-engine.md)
- **Architecture Decision Records:** [ADR-0001](docs/adr/0001-workspace-and-zero-dep-core.md) · [ADR-0002](docs/adr/0002-versioned-zero-copy-binary-formats.md) · [ADR-0003](docs/adr/0003-bidirectional-automaton-and-strict-parity.md) · [ADR-0004](docs/adr/0004-english-primary-api-and-compat.md)

---

## 1. Design Principles

`kokek` v0.3 is structured around **deep modules** placed at clean **seams**:

- **Depth over fragmentation:** Callers interact with a small, stable interface (`Analyzer`, `AnalyzerBuilder`, `Analysis`, `Token`, `Span`, `KokekError`) that hides morphophonemics, FST-equivalent graph traversal, zero-copy binary lookup, contextual Viterbi decoding, and caching behind one cohesive seam.
- **Locality for maintainers:** Phonology, morphotactics, and exact/ASCII matching each live in one place. Fixing a suffix rule or harmony edge case simultaneously updates exact analysis, ASCII-flexible analysis, and surface generation.
- **Thin adapters at target seams:** Tantivy, Python, WebAssembly, CLI, and SQLite adapters perform marshaling and ecosystem integration only—zero linguistic logic or duplicated training/parsing code lives in adapters.
- **Zero-dependency, zero-`unsafe` core:** `kokek-core` depends solely on Rust `std` by default (optional `ud`, `serde`, `rayon` features, plus an internal `train-hooks` feature for `crates/kokek-train`), enables `#![forbid(unsafe_code)]`, and forbids panicking `.unwrap()` calls on runtime paths.

---

## 2. Target Cargo Workspace Topology

```text
kokek/ (root workspace + thin `kokek` compatibility façade crate)
├── crates/
│   ├── kokek-core       # Zero-dep runtime engine (MIT OR Apache-2.0; optional `ud`, `serde`, `rayon`)
│   ├── kokek-compiler   # Offline `.dict` + abbreviations -> `lexicon.kkl1` compiler
│   ├── kokek-train      # Offline training, ablation & corpus eval -> `*.kkm1` (never linked into runtime/WASM)
│   ├── kokek-tantivy    # Thin Tantivy Tokenizer & QueryParser adapter (MIT OR Apache-2.0, no `ud`)
│   ├── kokek-python     # Thin PyO3 `abi3-py310` extension + `kokek.compat` shims
│   ├── kokek-wasm       # Thin `wasm32-unknown-unknown` C ABI adapter (`MIT OR Apache-2.0`, no `ud`)
│   ├── kokek-cli        # Thin CLI tool (analyze, stem, generate, inspect)
│   └── kokek-sqlite     # Future: thin SQLite FTS5 tokenizer extension (MIT OR Apache-2.0, no `ud`)
├── data/                # Precompiled `lexicon.kkl1`, `secim.kkm1`, `lemma.kkm1`, `upos.kkm1` + checksums
└── docs/                # `BASELINE.md`, `specs/`, `adr/`
```

| Crate | Role | Runtime Deps | Default License |
|---|---|---|---|
| `kokek` (root) | Thin crates.io façade re-exporting `kokek-core` + `tr` aliases (`default = []` in v0.3) | `kokek-core` | `MIT OR Apache-2.0` |
| `kokek-core` | Deep morphological analysis, generation, disambiguation & tokenization engine (`#![forbid(unsafe_code)]`) | **0 external** (`std` only; optional `ud`, `serde`, `rayon`, internal `train-hooks`) | `MIT OR Apache-2.0` (`+ CC-BY-SA-4.0` if `ud` enabled) |
| `kokek-compiler` | Offline compiler: Zemberek `.dict` + `noktali-kisaltmalar.txt` → `lexicon.kkl1` | Offline tool only | `MIT OR Apache-2.0` |
| `kokek-train` | Offline perceptron trainer (`Egitici`), feature ablation, golden/corpus evaluation → `*.kkm1` | Offline tool only | `MIT OR Apache-2.0` |
| `kokek-tantivy` | Tantivy `Tokenizer` + `QueryParser` adapter | `kokek-core` (`no-default`), `tantivy` | `MIT OR Apache-2.0` |
| `kokek-python` | PyO3 `abi3` native wheel + pure-Python `kokek.compat` (`zeyrek` / `TurkishStemmer`) | `kokek-core` (`ud`), `pyo3` | `(MIT OR Apache-2.0) AND CC-BY-SA-4.0` |
| `kokek-wasm` | Dependency-free C ABI + ES module (`kokek.js` / `kokek.d.ts`) for browser & Node.js | `kokek-core` (`no-default`) | `MIT OR Apache-2.0` |
| `kokek-cli` | Command-line interface for batch stemming, analysis, generation, and artifact inspection | `kokek-core` | `MIT OR Apache-2.0` |
| `kokek-sqlite` _(future)_ | SQLite FTS5 Turkish morphological tokenizer extension | `kokek-core` (`no-default`) | `MIT OR Apache-2.0` |

Separating `kokek-compiler` and `kokek-train` out of `kokek-core` guarantees that `.dict` parsing heuristics, `Egitici`, and ablation feature flags (`ozellikler_ablasyon`) never ship in native runtime or WebAssembly artifacts.

---

## 3. Core Module Seams (`crates/kokek-core`)

`src/lib.rs` (2,596 LOC) and `src/secim.rs` (2,214 LOC) are decomposed into cohesive modules with strictly acyclic internal dependencies:

```text
                      ┌───────────────┐
                      │    analyze    │  (Analyzer, AnalyzerBuilder, Analysis, MatchPolicy)
                      └───┬───┬───┬───┘
         ┌────────────────┤   │   ├───────────────────┐
         ▼                ▼   │   ▼                   ▼
   ┌──────────┐    ┌──────────┴──┐│  ┌───────────┐  ┌──────────┐
   │ generate │    │  normalize  ││  │ disambig  │  │    ud    │
   └────┬─────┘    └──────┬──────┘│  └─────┬─────┘  └────┬─────┘
        │                 │       │        │             │
        ▼                 ▼       ▼        │             │
   ┌───────────┐   ┌──────────────┐        │             │
   │ automaton │──▶│   lexicon    │◀───────┴─────────────┤
   └─────┬─────┘   └──────┬───────┘                      │
         │                │        ┌──────────┐          │
         ▼                ▼        │ tokenize │──────────┘ (uses CompiledLexicon abbrevs)
   ┌───────────┐          │        └────┬─────┘
   │ phonology │◀─────────┴─────────────┘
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
| `lexicon` | `CompiledLexicon` (`KKL1` zero-copy reader), `OverlayLexicon`, `Pos`, `PronounKind`, `VerbStemKind`, `RootAttr` | Zero-copy byte-slice lookup over shared `&'static` lexicon + O(1)-cloneable user overlay; unified root/stem/POS-mask/stem-base/abbreviation queries |
| `automaton` | Static morphotactic state & transition tables, shared condition evaluator | Data-driven representation of Turkish nominal, pronominal, verbal, copula, and derivational transitions (100% Zemberek 0.17.1 `Strict` parity) |
| `analyze` | `Analyzer`, `AnalyzerBuilder`, `Analysis`, `Morpheme`, `AnalysisMode`, `CacheConfig`, `fallback_root()`, `fallback_roots()`, `Analysis::to_ud_feats()` | Unified `MatchPolicy` (`ExactPolicy` / `AsciiPolicy`) graph search, apostrophe/number/hyphen handling, derivation-preserving `stem()`, configurable caching |
| `generate` | `generate(root, pos, morphemes)`, `attach(word, suffix_spec)` | Bidirectional traversal of `automaton` + `phonology` handling voicing, syncope, inverse harmony (`saat`→`saatte`), apostrophes, abbreviations, and numerals |
| `disambig` | `QuantizedModel` (`KKM1` zero-copy reader), `SentenceContext`, exact Viterbi & greedy decoders | Runtime-only feature extraction, exact Viterbi sequence decoding with bottleneck resets, candidate-surface scoring for `Flexible` mode |
| `normalize` | `restore_diacritics()`, `split_compound()`, `Informal` normalizer, pure-Rust `suggest()` seam | Confidence-gated asymmetric tolerance (`Flexible`), opt-in colloquial/social-media rules (`Informal`), WASM-safe edit-distance spelling suggestions |
| `tokenize` | `Span<'a>`, `SpanKind` (`Word`, `Number`, `Punctuation`, `Address`), `tokenize()`, `sentences()`, `sentence_spans()` | Single-pass zero-copy UTF-8 span slicing with Turkish abbreviation, lowercase homograph collision (`bul.`, `öl.`), ordinal, URL, and handle recognition |
| `ud` | `UdFeats` / `Analysis::to_ud_feats()` (always compiled, `MIT OR Apache-2.0`); under `#[cfg(feature = "ud")]`: `UposModel`, `UposTag`, `Reading`, UD `lemma` & `upos` resolution | Rule-based `ud::feats` projection (0 weights) + feature-gated zero-copy `lemma.kkm1` and `upos.kkm1` inference (`ud::lemma`, `ud::upos`) |
| `tr` | Backward-compatible Turkish type & method aliases (`Cozumleyici`, `Analiz`, `Ek`, `Tur`, `Parca`, `ParcaTuru`, `Okuma`) | Thin zero-cost re-exports and delegating shims—zero duplicated logic |

---

## 4. Eliminating 4× Runtime `.dict` Re-Parsing

In v0.1 (`430af6a`), the embedded Zemberek text dictionaries (816,345 B across 6 `.dict` files, 66,770 deduplicated roots) are parsed **four separate times** at runtime into independent heap-allocated `HashMap`s—costing **108.4 ms** on `Cozumleyici::new()`, **160.5 ms** on the first `Analiz::govde()` call, and spiking peak RSS (`VmHWM`) to **64.9–124.2 MB** (see [docs/BASELINE.md](docs/BASELINE.md)):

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

## 5. Versioned Zero-Copy Binary Formats (`KKL1` & `KKM1`)

Both runtime artifacts are self-describing, little-endian, checksum-verified, and decoded in **100% safe Rust** (`from_le_bytes` / slice indexing—no `unsafe` transmutation or alignment UB, no external crates):

- **`KKL1` (`data/lexicon.kkl1`, Apache-2.0 — 1,799,760 B raw / 647,005 B gz9, 0 B heap):** 192 B 8-byte-aligned header (`magic = b"KKL1"`, `version: u16 = 1`, `flags: u16` [bit 0 = `FLAG_INCLUDES_CORPUS_PROPER`], `lexicon_hash: u64`, `crc32: u32`, 11 `u32` counts, 16 `(offset: u32, len: u32)` section descriptors) + lexicographically sorted UTF-8 string pool (`516,295 B`) + 1,320-bucket Turkish 2-char prefix index + 2-level superblock stem/ASCII tables + Struct-of-Arrays roots packing all 11 `Oznitelik` flags + `zaman` + 4 sparse-presence bits into `root_flags: [u16]` + 4 sparse extra tables (`extra_ham`, `extra_pron`, `extra_comp`, `extra_vstem`) + sorted 193-entry `abbreviations` table.
- **`KKM1` (`data/secim.kkm1`, `data/lemma.kkm1`, `data/upos.kkm1` — 0 B heap, `< 0.01 ms` static load):** 32 B 8-byte-aligned header (`magic = b"KKM1"`, `version: u16 = 1`, `model_kind: u8` [`1 = Analysis`, `2 = Lemma`, `3 = Upos`], `quant_type: u8` [`0 = F32`, `1 = I16Linear`], `schema_hash: u64`, `scale: f32`, `entry_count: u32`, `table_capacity: u32 = 65_536`, `crc32: u32`, plus an 8 B UPOS sub-header `posting_count: u32, num_tags: u8, reserved: [u8; 3]`) + **2-Level Radix-16 Prefix-Elided Sorted Buckets** (`135 KB` L2-resident index, `~15–25 ns` lossless 64-bit lookup) with linear `i16` quantization (`secim.kkm1`: 1,450,824 B raw / 1,356,065 B gz9, max err `4.54e-4`; `lemma.kkm1`: 1,074,296 B raw / 977,370 B gz9, max err `5.56e-4`; `upos.kkm1`: 1,022,104 B raw / 791,985 B gz9, max err `8.83e-4`; zero weights collapsed to zero).

Deterministic `schema_hash` verification ensures that feature-extractor changes never silently mis-score against stale model weights; mismatches fail fast with `Err(KokekError::SchemaMismatch)`. See [docs/specs/binary-formats.md](docs/specs/binary-formats.md) for exact byte offsets, lookup layouts, and quantization proofs, and [ADR-0002](docs/adr/0002-versioned-zero-copy-binary-formats.md) for trade-offs.

---

## 6. Concurrency, Configuration & Error Model

### Thread Safety (`Clone + Send + Sync`)

`Analyzer` is `Clone + Send + Sync` by construction:

- Immutable baseline data (`&'static CompiledLexicon`, `&'static QuantizedModel`, optional `UposModel`) lives in static read-only memory.
- Runtime custom entries live in `Option<Arc<OverlayLexicon>>` (copy-on-write on `&mut self` `add_dictionary()`, lock-free shared reads across threads in Rust and Tantivy).
- In `kokek-core` and `kokek-tantivy`, read-only analysis paths require **no cross-thread locks** (unlike v0.1's `Mutex`/`RwLock` `.unwrap()` wrappers in bindings).

### Configurable Caching (`CacheConfig`)

v0.1 hardcoded a global `thread_local!` 8,192-slot cache (`4,096` on `wasm32`) that could neither be disabled for deterministic memory bounds nor shared across worker pools. v0.3 exposes explicit cache control on `AnalyzerBuilder`:

- `CacheConfig::Disabled` — zero per-word cache memory (ideal for memory-constrained WASM or streaming unique tokens).
- `CacheConfig::ThreadLocal(usize)` — fast per-thread direct-mapped cache keyed by `(lexicon_version, mode, word_bytes)`, where `lexicon_version` distinguishes `OverlayLexicon::version` as well as custom `with_lexicon_bytes` base lexicons (`base_lexicon_id`), and `mode` prevents cross-`AnalysisMode` collisions.
- `CacheConfig::Bounded(usize)` — analyzer-owned bounded cache with predictable memory cap.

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

`kokek-core` forbids `.unwrap()`, `.expect()`, and `panic!()` on runtime paths (enforced in CI by `-D clippy::unwrap_used`). Fallible operations return `Result<T, KokekError>`, where `KokekError` (`#[non_exhaustive]`, `std::error::Error + Display`) defines:

- Format validation: `InvalidMagic`, `UnsupportedVersion`, `CorruptChecksum`, `TruncatedData`, `InvalidLayout`, `SchemaMismatch`, `ModelKindMismatch`
- Runtime & generation: `InvalidDictionaryLine`, `UnknownRoot`, `InvalidMorphemeSequence`, `InputTooLong`
- Native I/O: `Io(std::io::Error)`

---

## 7. Thin Target Adapters & Isolated WASM C ABI

- **`kokek-tantivy`:** Wraps `Arc<Analyzer>` behind Tantivy's `Tokenizer` and `QueryParser` seams (`register`, `TokenizerMode`, English query parser helpers + thin Turkish aliases; `#![forbid(unsafe_code)]`). Compiles `kokek-core` with `default-features = false` (`MIT OR Apache-2.0`).
- **`kokek-python`:** PyO3 `abi3-py310` module (`#![forbid(unsafe_code)]`) releasing the GIL (`py.detach`) on every analysis call. Because Python's `#[pyclass]` exposes mutable `add_dictionary()` / `reset_dictionary()` methods, it guards its inner `Analyzer` with safe `RwLock` helpers mapping poison errors to `PyRuntimeError` (removing all 26 v0.1 prod `.unwrap()` calls; O(1) `Analyzer::clone()` outside the lock avoids holding locks across long batch runs). Replaces duplicated English/Turkish method bodies with thin delegations, exposes English `SpanKind` (`"word" | "number" | "punctuation" | "address"`) and `Pos` names, and adds a pure-Python `kokek.compat` module offering 1-line drop-in shims for `zeyrek` and `TurkishStemmer`.
- **`kokek-wasm`:** Compiles directly to `wasm32-unknown-unknown` without `wasm-bindgen`, exposing a minimal C ABI + zero-dependency ES module (`kokek.js` / `kokek.d.ts`). All `unsafe` pointer/slice conversions and buffer allocations are isolated inside a single small audited `abi.rs` submodule (`miri`-testable on host targets). All v0.1 `.unwrap()` calls (10 prod / 30 total) and `Mutex` poison panics are removed; `reset_dictionary` swaps the `OverlayLexicon` in O(1).
- **`kokek-cli` & future `kokek-sqlite`:** Thin consumers over `kokek-core`'s public seam, adding no morphological logic of their own.

---

## 8. License & Feature Boundary

`kokek` enforces a strict compile-time separation between permissive (`MIT OR Apache-2.0`) and share-alike (`CC BY-SA 4.0`) artifacts:

| Artifact / Feature | Included Data & Weights | Upstream Training / Source Data | Effective License |
|---|---|---|---|
| `kokek-core` (`default = []`) | Rust engine + `lexicon.kkl1` + `secim.kkm1` + rule-based `UdFeats` (`to_ud_feats`) | Zemberek `.dict` (Apache-2.0) + TrMor2018 (MIT) | **`MIT OR Apache-2.0`** |
| `kokek-core` (`features = ["ud"]`) | Adds `lemma.kkm1` + `upos.kkm1` (`UposTag`, UD `lemma`, full `Token` reading) | UD_Turkish-BOUN, UD_Turkish-Kenet, UD_Turkish-Penn (CC BY-SA 4.0) | **`(MIT OR Apache-2.0) AND CC-BY-SA-4.0`** |
| `kokek-tantivy`, `kokek-wasm`, `kokek-cli`, `kokek-sqlite` | Depend on `kokek-core` with `default-features = false` | Permissive artifacts only | **`MIT OR Apache-2.0`** |
| **Strictly Excluded** | **Never included in any build or training script** | **UD_Turkish-IMST (`CC BY-NC-SA 4.0`)** | Excluded (non-commercial restriction) |

`UdFeats` projection (`Analysis::to_ud_feats()`) is pure rule-based mapping over `Pos` and `Morpheme` tags with zero learned weights, so it remains available in pure `MIT OR Apache-2.0` builds without enabling `ud`.

---

## 9. Related Specifications & Verification

- [GLOSSARY.md](GLOSSARY.md) — Canonical domain vocabulary and rejected synonyms
- [docs/BASELINE.md](docs/BASELINE.md) — Measured commit `430af6a` baseline (test counts, 1,293,700-word Zemberek parity, LOC, `.unwrap()`/`unsafe` audit, binary sizes, startup latency, peak RSS, and v0.3 targets)
- [docs/specs/binary-formats.md](docs/specs/binary-formats.md) — Byte-exact `KKL1` & `KKM1` headers, lookup structures, `i16` quantization proofs, `UposModel` layout, and `OverlayLexicon` design
- [docs/specs/core-engine.md](docs/specs/core-engine.md) — Rust public types, `MatchPolicy` unification, bidirectional morphotactic table, `generate`/`attach`, noisy-Turkish roadmap (J1/J2/J7/Informal/`suggest`/Viterbi UPOS), WASM/Python hardening, CI gates, and strangler-fig slices S1→S8
- [docs/adr/](docs/adr/) — Hard-to-reverse architectural decisions (`0001`–`0004`)
