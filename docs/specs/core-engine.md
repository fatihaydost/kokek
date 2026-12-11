# `kokek` v0.3 Core Engine & Public API Specification

**Status:** Completed v0.3 Architecture Spec (`v0.3`; pre-refactor v0.1 baseline) — **evolved in v0.4/v0.5** by `KKL2`, Zemberek `0.20.1` parity, `kokek-core::format`, and `UposModel` v2 ([ADR-0005](../adr/0005-kkl2-sparse-attrs-and-multipron.md), [ADR-0006](../adr/0006-zemberek-0201-parity.md)) plus `kokek-ud-data` license isolation, `kokek-norm`, and `KKN1` ([ADR-0007](../adr/0007-kkn1-shared-norm-format-and-dual-decoders.md)).  
**Scope:** Historical v0.3 specification for `crates/kokek-core`, `crates/kokek-train`, `tantivy/`, `python/`, `wasm/`, `crates/kokek-cli`, and root `kokek` compatibility façade. For current `0.5.0` topology and binary formats see [`docs/ARCHITECTURE.md`](../ARCHITECTURE.md) and [`docs/specs/binary-formats.md`](./binary-formats.md).  
**Related Docs:** [`docs/GLOSSARY.md`](../GLOSSARY.md), [`docs/ARCHITECTURE.md`](../ARCHITECTURE.md), [`docs/tarihce/BASELINE.md`](../tarihce/BASELINE.md), [`docs/specs/binary-formats.md`](./binary-formats.md), [`docs/adr/0001..0007`](../adr/).

---

## Non-Negotiable Invariants

1. **Zero default runtime crate dependencies in `kokek-core`:** `Cargo.toml` has `[dependencies]` empty by default; only optional `serde` and `rayon` crates exist behind opt-in features. No `thiserror`, no `regex`, no `hashbrown`, no `wasm-bindgen`.
2. **Clean license boundary:** `kokek-core` ships with `default = []` (`MIT OR Apache-2.0` source + Apache-2.0 Zemberek `lexicon.kkl1` + MIT TrMor2018 `secim.kkm1`). Opt-in feature `ud` adds CC BY-SA 4.0 `lemma.kkm1` and `upos.kkm1` (trained strictly on UD BOUN/Kenet/Penn; UD IMST CC BY-NC-SA is excluded from training). Rule-based `Analysis::to_ud_feats()` has zero model weights and is always compiled under `MIT OR Apache-2.0`.
3. **100.00% Zemberek 0.17.1 candidate parity in `AnalysisMode::Strict`:** Every refactor slice must pass `olc_kume` with **0 extra, 0 missing** across all 4 primary golden suites (**1,293,700 words / 1,776,947 TP**: `kume.tsv` 163,112 + `fiil_kume.tsv` 757,193 + `isim_tur_kume.tsv` 207,004 + `fiil_tur_kume.tsv` 166,391), with zero regression vs. [`docs/tarihce/BASELINE.md`](../tarihce/BASELINE.md) on the 3 secondary reference suites (`trmor_kume.tsv`: 77,390 / 77,409 [16 extra, 8 missing]; `kapali_kume.tsv`: 88,508 / 88,515 [0 extra, 7 missing]; `sayi_kume.tsv`: 23,295 / 23,315 [5 extra, 16 missing]).
4. **English primary API with clean Turkish compatibility aliases:** All primary types, methods, enum variants, Python `.pyi` literals, and WASM JSON fields are English; Turkish aliases live in `kokek_core::tr` (Rust), thin delegating wrappers (Python/WASM/Tantivy), and the root `kokek` façade crate.
5. **Zero `unsafe` and zero `.unwrap()`/`.expect()` in `kokek-core` production code:** `#![forbid(unsafe_code)]` on `kokek-core`, `kokek-tantivy`, and `kokek-python`; `unsafe` in `kokek-wasm` is isolated to one audited, `miri`-tested `abi.rs` module.

---

## 1. Deep-Module Public Interface (`kokek-core`)

`kokek-core` exposes a single deep entrypoint (`Analyzer`, constructed via `Analyzer::new()` or `AnalyzerBuilder`) backed by immutable, zero-copy `&'static` binary assets (`CompiledLexicon` + `QuantizedModel`). Callers interact with clean domain value types and never see internal automaton states, FxHash keys, or `.dict` parsing.

### 1.1 Feature Flags

```toml
# crates/kokek-core/Cargo.toml
[features]
default = []          # Pure MIT OR Apache-2.0 + Apache-2.0 lexicon + MIT secim.kkm1
ud = []               # Embeds CC BY-SA 4.0 lemma.kkm1 & upos.kkm1; enables UposTag prediction & UD lemma selection
serde = ["dep:serde"] # Serialize / Deserialize derives on public value types
rayon = ["dep:rayon"] # Parallel batch methods (analyze_batch_par, analyze_text_batch_par)
train-hooks = []      # Internal feature-template iteration for crates/kokek-train only (not semver-stable)
```

> **Façade crate (`kokek`):** Root `Cargo.toml` re-exports `kokek-core` and preserves crates.io compatibility (`cargo add kokek`). For v0.3, `kokek` adopts `default = []` (matching `kokek-core`'s permissive license default) with `features = ["ud"]` explicitly documented in migration notes.

### 1.2 Error Type (`error::KokekError`)

Zero external crates (`std::fmt::Display` + `std::error::Error` hand-implemented):

```rust
use crate::lexicon::Pos;

#[non_exhaustive]
#[derive(Debug)]
pub enum KokekError {
    InvalidMagic { expected: [u8; 4], found: [u8; 4] },
    UnsupportedVersion { format: &'static str, found: u16, supported: u16 },
    CorruptChecksum { format: &'static str, expected: u32, actual: u32 },
    TruncatedData { format: &'static str, expected_min: usize, actual: usize },
    InvalidLayout { format: &'static str, detail: &'static str },
    SchemaMismatch { model: &'static str, expected: u64, found: u64 },
    ModelKindMismatch { expected: u8, found: u8 },
    InvalidDictionaryLine { line: usize, detail: String },
    UnknownRoot { root: String, pos: Pos },
    InvalidMorphemeSequence { state: &'static str, morpheme: String },
    InputTooLong { bytes: usize, max_bytes: usize },
    Io(std::io::Error),
}

impl From<std::io::Error> for KokekError {
    fn from(err: std::io::Error) -> Self { Self::Io(err) }
}
```

### 1.3 Core Value Types & Enums

```rust
/// Analysis tolerance and normalization level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AnalysisMode {
    /// Exact Turkish orthography; 100.00% Zemberek 0.17.1 candidate parity.
    #[default]
    Strict,
    /// Tolerates ASCII/diacritic-folded input with word-level confidence-gated restoration.
    Flexible,
    /// Opt-in colloquial/social-media normalizer (elongations, verb contractions, fused forms)
    /// layered ahead of `Flexible`; never affects `Strict` parity.
    Informal,
}

/// Word-analysis cache policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheConfig {
    /// No caching (deterministic memory footprint, ideal for benchmarks or tiny WASM heaps).
    Disabled,
    /// Direct-mapped thread-local cache with power-of-two capacity (default: 8192 native, 4096 wasm32).
    ThreadLocal(usize),
    /// Shared bounded cache owned by the `Analyzer` (striped/locked, power-of-two capacity).
    Bounded(usize),
}

impl Default for CacheConfig {
    fn default() -> Self {
        #[cfg(target_arch = "wasm32")]
        { Self::ThreadLocal(4096) }
        #[cfg(not(target_arch = "wasm32"))]
        { Self::ThreadLocal(8192) }
    }
}

/// Lexical part-of-speech (14 variants, 1:1 with legacy `sozluk::Tur`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Pos {
    Noun,
    ProperNoun,
    Abbreviation,
    Pronoun(PronounKind),
    Verb,
    Adjective,
    Numeral,
    Adverb,
    Postposition,
    Question,
    Conjunction,
    Interjection,
    Determiner,
    Duplicator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PronounKind {
    Personal,
    Demonstrative,
    Quantifier,
    Question,
    Reflexive,
    Other,
}

impl Pos {
    /// Canonical English tag (`"Noun"`, `"ProperNoun"`, `"Verb"`, `"Adjective"`, ...).
    pub const fn as_str(self) -> &'static str { /* ... */ }
    /// Legacy Turkish tag (`"Isim"`, `"Ozel"`, `"Kisa"`, `"Zamir"`, ...) for `tr` compat.
    pub const fn as_tr_str(self) -> &'static str { /* ... */ }
}

/// Tokenizer span classification (replaces leaked `"kelime"`/`"sayi"`/`"noktalama"`/`"adres"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SpanKind {
    Word,
    Number,
    Punctuation,
    Address,
}

impl SpanKind {
    /// Canonical English string: `"word"`, `"number"`, `"punctuation"`, `"address"`.
    pub const fn as_str(self) -> &'static str { /* ... */ }
    /// Legacy Turkish string: `"kelime"`, `"sayi"`, `"noktalama"`, `"adres"`.
    pub const fn as_tr_str(self) -> &'static str { /* ... */ }
}

/// Zero-copy token slice with UTF-8 byte offsets into source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span<'a> {
    pub text: &'a str,
    pub start: usize,
    pub end: usize,
    pub kind: SpanKind,
}

/// Strongly typed 1-byte morpheme identifier covering all 75 automaton morphemes,
/// `Zero`, and 5 auxiliary tags (`Ord`, `Dist`, `FitFor`, `Reflex`, `Recip`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MorphemeId {
    Zero = 0,
    // Inflectional nominal (A3sg, A3pl, Pnon, P1sg..P3pl, Nom, Dat, Acc, Loc, Abl, Gen, Ins, Equ)
    // Inflectional verbal & copula (Pres, Past, Narr, Fut, Prog1, Prog2, Aor, Opt, Desr, Neces, Cond, Cop, Neg, A1sg..A2pl)
    // Derivational (Inf1..Inf3, ActOf, NotState, PastPart, FutPart, NarrPart, PresPart, AorPart, FeelLike,
    //               When, While, SinceDoingSo, ByDoingSo, Adamantly, AfterDoingSo, AsLongAs,
    //               WithoutHavingDoneSo, WithoutBeingAbleToHaveDoneSo, EverSince, Repeat, Almost,
    //               Hastily, Stay, Start, Rel, Dim, Ness, Agt, With, Without, JustLike, Related,
    //               Become, Acquire, Ly, AsIf, Caus, Pass, Able, Unable)
    // Auxiliary (Ord, Dist, FitFor, Reflex, Recip)
}

impl MorphemeId {
    /// Canonical Zemberek morpheme ID string (`"A3pl"`, `"P1pl"`, `"Abl"`, `""` for `Zero`).
    pub const fn as_str(self) -> &'static str { /* ... */ }
    pub fn parse(s: &str) -> Option<Self> { /* ... */ }
    pub const fn is_derivational(self) -> bool { /* ... */ }
}

/// A single surface-realized morpheme in an analysis chain.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Morpheme {
    pub id: MorphemeId,
    pub surface: String,
}

/// Single morphological parse of a Turkish word.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Analysis {
    /// Deep dictionary root without circumflex (`"kağıt"`, `"göz"`, `"kitap"`).
    pub root: String,
    /// Original dictionary headword preserving circumflex (`"kâğıt"`).
    pub dictionary_form: String,
    /// Root lexical part-of-speech.
    pub pos: Pos,
    /// Surface-realized morpheme chain.
    pub morphemes: Vec<Morpheme>,
    /// Optional stem-base override populated ONLY for custom `OverlayLexicon` roots with
    /// compound/vowel-stem alternations; excluded from `PartialEq`/`Eq` and `serde`.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub(crate) stem_override: Option<Box<str>>,
}

impl Analysis {
    /// Root + morpheme segmentation (`"kitap+lar+ımız+dan"`).
    pub fn segmentation(&self) -> String { /* ... */ }
    /// Derivation-preserving stem (`"gözlüğüm"` -> `"gözlük"`, `"kitaplarımızdan"` -> `"kitap"`).
    /// Reads precompiled stem-base entries from zero-copy `CompiledLexicon::embedded()` (O(1),
    /// zero `.dict` re-parsing) or `stem_override` for `OverlayLexicon` roots.
    pub fn stem(&self) -> String { /* ... */ }
    /// Part-of-speech after applying all derivational morphemes (`"önem+li"` -> `Pos::Adjective`).
    pub fn derived_pos(&self) -> Pos { /* ... */ }
    /// Deterministic UD v2 morphological feature bundle (always available, zero CC BY-SA weights).
    pub fn to_ud_feats(&self) -> UdFeats { /* ... */ }
}

/// Universal Dependencies v2 part-of-speech tag (17 variants).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum UposTag {
    Adj, Adp, Adv, Aux, Cconj, Det, Intj, Noun, Num, Part, Pron, Propn, Punct, Sconj, Sym, Verb, X,
}

/// Structured UD v2 morphological features (formats canonically as `Case=Abl|Number=Plur|...` or `_`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct UdFeats {
    pub abbr: Option<bool>,
    pub aspect: Option<&'static str>,       // Perf, Prog, Hab, Prosp, Imp
    pub case: Option<&'static str>,         // Nom, Acc, Dat, Loc, Abl, Gen, Ins, Equ
    pub evident: Option<&'static str>,      // Fh, Nfh
    pub mood: Option<&'static str>,         // Ind, Imp, Opt, Des, Nec, Cnd, Pot, Gen
    pub num_type: Option<&'static str>,     // Card, Ord, Dist
    pub number: Option<&'static str>,       // Sing, Plur
    pub number_psor: Option<&'static str>,  // Sing, Plur
    pub person: Option<&'static str>,       // 1, 2, 3
    pub person_psor: Option<&'static str>,  // 1, 2, 3
    pub polarity: Option<&'static str>,     // Pos, Neg
    pub pron_type: Option<&'static str>,    // Prs, Dem, Int, Ind, Rcp, Neg
    pub reflex: Option<bool>,
    pub tense: Option<&'static str>,        // Pres, Past, Fut, Pqp
    pub verb_form: Option<&'static str>,    // Fin, Vnoun, Part, Conv
    pub voice: Option<&'static str>,        // Pass, Cau, Rfl, Rcp, CauPass
}

/// Disambiguated token in a sentence/document.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Token {
    pub text: String,
    pub start: usize,
    pub end: usize,
    pub kind: SpanKind,
    pub analysis: Option<Analysis>,
    #[cfg(feature = "ud")]
    pub lemma: Option<String>,
    #[cfg(feature = "ud")]
    pub upos: UposTag,
}
```

### 1.4 `Analyzer`, `AnalyzerBuilder`, and `Clone + Send + Sync`

`Analyzer` eliminates all owned mutable `HashMap` copies of the base dictionary. Embedded `KKL1` and `KKM1` blobs live in `.rodata` as `&'static` views; user-defined custom dictionary entries live in a small copy-on-write `Arc<OverlayLexicon>`.

```rust
#[derive(Clone)]
pub(crate) enum LexiconSource {
    Static(&'static CompiledLexicon<'static>),
    Owned(Arc<CompiledLexiconOwned>),
}

#[derive(Clone)]
pub(crate) enum ModelSource {
    Static(&'static QuantizedModel<'static>),
    Owned(Arc<QuantizedModelOwned>),
}

#[derive(Clone)]
pub struct Analyzer {
    lexicon: LexiconSource,
    /// Monotonic identity for `lexicon` (`1` for embedded static `KKL1`, freshly allocated via
    /// `NEXT_LEXICON_VERSION: AtomicU64` starting at `2` when `with_lexicon_bytes` loads custom bytes).
    base_lexicon_id: u64,
    /// Runtime custom entries (`OverlayLexicon` owns its own monotonic `version: u64` from the same
    /// `NEXT_LEXICON_VERSION` counter; `None` when empty).
    overlay: Option<Arc<OverlayLexicon>>,
    analysis_model: ModelSource,
    #[cfg(feature = "ud")]
    lemma_model: ModelSource,
    #[cfg(feature = "ud")]
    upos_model: UposModelSource,
    mode: AnalysisMode,
    cache: CacheHandle,
}

// Compile-time thread-safety contract:
const _: fn() = || {
    fn assert_clone_send_sync<T: Clone + Send + Sync>() {}
    assert_clone_send_sync::<Analyzer>();
    assert_clone_send_sync::<AnalyzerBuilder>();
};
```

**Why `Clone` is O(1) and `Send + Sync` is zero-lock on reads:**
- Base lexicon (`lexicon.kkl1`) and models (`secim.kkm1`, optional `lemma.kkm1`/`upos.kkm1`) are strictly read-only immutable references (`&'static` or `Arc`). Cloning `Analyzer` increments at most 1–4 atomic refcounts and copies zero lexicon entries.
- `CacheConfig::ThreadLocal(cap)` uses a `thread_local!` direct-mapped table keyed by `(lexicon_version, mode as u8, word_bytes)`, where `lexicon_version = self.overlay.as_ref().map_or(self.base_lexicon_id, |o| o.version)`. This prevents cache collisions both across `AnalysisMode`s and when `AnalyzerBuilder::with_lexicon_bytes(...)` loads a custom `KKL1` base with `overlay = None` (zero cross-thread lock contention); `CacheConfig::Bounded(cap)` uses an `Arc<RwLock<BoundedCache>>` owned by the `Analyzer` instance; `CacheConfig::Disabled` stores a zero-sized marker.
- `add_dictionary(&mut self, lines: &str) -> Result<usize, KokekError>` mutates via `Arc::make_mut` on the tiny `OverlayLexicon` (typically tens of entries) and bumps `OverlayLexicon::version` from `NEXT_LEXICON_VERSION` so stale cache entries invalidate automatically.
- `reset_dictionary(&mut self)` simply sets `self.overlay = None;` (reverting `lexicon_version` to `self.base_lexicon_id`) — **O(1) (< 1 µs)**, fixing WASM's current `sozluk_sifirla()` which re-parses all 6 `.dict` files.
- `with_mode(&self, mode: AnalysisMode) -> Analyzer` is an O(1) cheap clone switching only the `mode` field.

```rust
pub struct AnalyzerBuilder { /* ... */ }

impl AnalyzerBuilder {
    pub fn new() -> Self { /* embedded KKL1 + secim.kkm1 (+ ud models if feat enabled) */ }
    pub fn mode(mut self, mode: AnalysisMode) -> Self;
    pub fn cache(mut self, config: CacheConfig) -> Self;
    pub fn with_lexicon_bytes(mut self, bytes: Vec<u8>) -> Self;
    pub fn with_analysis_model_bytes(mut self, bytes: Vec<u8>) -> Self;
    #[cfg(feature = "ud")]
    pub fn with_lemma_model_bytes(mut self, bytes: Vec<u8>) -> Self;
    #[cfg(feature = "ud")]
    pub fn with_upos_model_bytes(mut self, bytes: Vec<u8>) -> Self;
    pub fn add_dictionary(mut self, dict_lines: impl AsRef<str>) -> Result<Self, KokekError>;
    pub fn build(self) -> Result<Analyzer, KokekError>;
}

impl Analyzer {
    pub fn new() -> Self;                          // infallible using compile-time validated embedded assets
    pub fn builder() -> AnalyzerBuilder;
    pub fn mode(&self) -> AnalysisMode;
    pub fn with_mode(&self, mode: AnalysisMode) -> Self;
    pub fn root_count(&self) -> usize;
    pub fn add_dictionary(&mut self, lines: &str) -> Result<usize, KokekError>;
    pub fn reset_dictionary(&mut self);

    // Morphological analysis & disambiguation
    pub fn analyze(&self, word: &str) -> Vec<Analysis>;
    pub fn analyze_with_mode(&self, word: &str, mode: AnalysisMode) -> Vec<Analysis>;
    pub fn disambiguate(&self, words: &[&str]) -> Vec<Option<Analysis>>;
    pub fn disambiguate_detailed(&self, words: &[&str]) -> Vec<(Option<usize>, Vec<Analysis>)>;
    pub fn analyze_text(&self, text: &str) -> Vec<Vec<Token>>;

    // Search & IR helpers
    pub fn root(&self, word: &str) -> String;
    pub fn stem(&self, word: &str) -> String;
    pub fn search_roots(&self, text: &str) -> Vec<String>;
    pub fn search_stems(&self, text: &str) -> Vec<String>;

    // Bidirectional generation & suffixing (§3)
    pub fn generate(&self, root: &str, pos: Pos, morphemes: &[MorphemeId]) -> Result<Vec<String>, KokekError>;
    pub fn attach(&self, word: &str, suffix: SuffixSpec<'_>) -> Result<String, KokekError>;

    // Linguistic & noisy-text helpers (§3 & §4)
    pub fn split_compound(&self, word: &str) -> Option<Vec<String>>;
    pub fn restore_diacritics(&self, text: &str) -> String;
    pub fn suggest(&self, word: &str, max_results: usize) -> Vec<Suggestion>;

    // UD feature-gated helpers
    #[cfg(feature = "ud")]
    pub fn lemma_candidates(&self, word: &str) -> Vec<Analysis>;
    #[cfg(feature = "ud")]
    pub fn disambiguate_upos(&self, words: &[&str]) -> Vec<UposTag>;
}
```

### 1.5 Clean Turkish Compatibility Aliases (`pub mod tr`)

The root namespace `kokek_core::*` stays 100% English. Legacy Turkish consumers import `kokek_core::tr::*` (and the root `kokek` façade re-exports `pub mod tr;` plus deprecated root-level aliases during v0.3.x):

```rust
// crates/kokek-core/src/tr.rs
pub type Cozumleyici = crate::Analyzer;
pub type Analiz = crate::Analysis;
pub type Ek = crate::Morpheme;
pub type Tur = crate::Pos;
pub type ZamirTur = crate::PronounKind;
pub type Parca<'a> = crate::Span<'a>;
pub type ParcaTuru = crate::SpanKind;
pub type Kelime = crate::Token;
#[cfg(feature = "ud")]
pub type Okuma = crate::ud::Reading;

// Extension trait `CozumleyiciTrExt` (implemented for `Analyzer`) provides forwarding methods:
// `cozumle`, `cozumle_ascii`, `cumle`, `cumle_esnek`, `cumle_detay`, `cumle_govde`,
// `cumle_govde_esnek`, `kok`, `kok_esnek`, `govde`, `govde_esnek`, `arama_kokleri`,
// `arama_govdeleri`, `sozluk_ekle`, `kok_sayisi`, and (`#[cfg(feature = "ud")]`)
// `cumle_tam`, `cumle_tam_esnek`, `cumle_lemma`, `cumle_upos`.
```

Zero runtime overhead, zero method-name pollution on English rustdoc, and seamless opt-in migration via `use kokek::tr::*;`.

---

## 2. Unifying Duplicated Code & Splitting God Files

### 2.1 Audit of Current Monoliths

Measured at the v0.1 baseline:

| Current File | Lines (Prod) | Prod `.unwrap()` | Problems |
|---|---|---|---|
| `src/lib.rs` | 2,596 (2,346) | 1 (`L1801`) | Mixes OOV fallback tables, `govde_taban_haritasi` (duplicate `.dict` load), cache, `Cozumleyici`, flexible/ASCII two-pass logic, apostrophe/number parsing, twin `coz`/`coz_ascii` & `ara`/`ara_ascii` engines, UD alignment, and lemma candidates. |
| `src/secim.rs` | 2,214 (2,061) | 2 (`L2054-2055`) | Mixes duplicate 5-dict parser (`sozluk_kok_turleri`), runtime feature extraction, ablation levels (`ozellikler_ablasyon`), offline `Egitici` trainer, Viterbi + greedy decoders, UPOS greedy decoder, and unversioned `(u64, f32)` serializer. |
| `src/morfotaktik.rs` | 1,793 (1,793) | 0 | 129 `Durum` variants, 541L `fiil_gecisleri` (`L587–L1127`), 625L `gecisler` (`L1169–L1793`); 504 `g.push` + 7 `g.extend`; imperative one-way DFS only; linear `bir(&[...])` string scans over 34 pronoun roots. |
| `src/sozluk.rs` | 730 (668) | 0 | Runtime parsing of 6 `.dict` files (~11 `bool` fields in `Oznitelik`), allocates `HashMap<String, Vec<Govde>>` + `ascii_govdeler` on every `Cozumleyici::new()`. |
| `src/ses.rs` | 489 (462) | 0 | Duplicates `OnEleme`/`eslestir` and `OnElemeAscii`/`eslestir_ascii`. |
| `src/bolutleme.rs` | 442 (297) | 0 | Re-parses `master-dictionary.dict` + `noktali-kisaltmalar.txt` into `OnceLock<KisaltmaTablosu>`. |

### 2.2 Target 11-Module Decomposition (`crates/kokek-core/src/`)

| Target Module | Source Lines Migrated | Responsibility |
|---|---|---|
| `error.rs` | *(new)* | `KokekError` (`#[non_exhaustive]`, `Display`, `Error`, `From<io::Error>`). |
| `phonology.rs` | `ses.rs` L1–489 + `sozluk.rs` L176–217, L382–422 + `lib.rs` L244–286, L1816–1836 | Vowel/consonant harmony, `PhonContext` (`Baglam`), pattern realization (`realize`), unified prefilter/matcher primitives, `syllabify`/`syllabify_strict`, `abbreviation_pronunciation`, `number_reading`, Turkish casing/folding (`lowercase_tr`, `uppercase_char_tr`, `strip_circumflex`, `fold_ascii`, `flexible_matches`), `strip_interletter_hyphens`. |
| `lexicon/` | `sozluk.rs` L1–730 + `lib.rs` L322–357 (`govde_taban_haritasi`) + `secim.rs` L48–172 (`sozluk_kok_turleri`) | `compiled.rs` (zero-copy `KKL1` reader), `overlay.rs` (`OverlayLexicon`), `dict_parser.rs` (single shared `.dict` parser used by `OverlayLexicon` & `kokek-compiler`), `types.rs` (`Pos`, `PronounKind`, `RootAttr` bitpacked `u16`, `VerbStemKind`, `LexiconView`). Eliminates all 4 `.dict` parses! |
| `automaton/` | `morfotaktik.rs` L1–1793 + `lib.rs` L2082–2192 (`gecis_ilerlet`) | `state.rs` (129-variant `#[repr(u8)] State` + `MorphemeId`), `table.rs` (`const STATES` + `const TRANSITIONS` CSR slice), `guards.rs` (`GuardId` evaluator + `PronounMask(u64)` + `History` step updater). |
| `analyze/` | `lib.rs` L18–242, L485–1815, L2194–2345 | `mod.rs` (`Analyzer`), `builder.rs` (`AnalyzerBuilder`), `policy.rs` (`MatchPolicy`, `ExactPolicy`, `AsciiPolicy`, `InlineStr24`), `search.rs` (monomorphized DFS + apostrophe + numeral dispatch), `flexible.rs` (J2 word-level confidence-gated flexible pipeline + two-pass Viterbi), `cache.rs` (`CacheConfig`, `CacheHandle`), `fallback.rs` (`fallback_root`, `fallback_roots`). |
| `generate/` | *(new)* | `mod.rs`, `inflect.rs` (`generate`), `attach.rs` (`attach`, `SuffixSpec`, `ApostrophePolicy`). |
| `disambig/` | `secim.rs` L174–1437, L1467–2060 (runtime only) | `model.rs` (zero-copy `KKM1` `QuantizedModel` + `UposModel`), `context.rs` (`SentenceContext`, `CandidateContext`), `features.rs` (analysis & lemma feature templates + `SCHEMA_HASH`), `viterbi.rs` (unified exact Viterbi & greedy decoders). |
| `normalize/` | `lib.rs` L1245–1368 (`adaylardan_yuzey`, `analiz_yuzeyi`) + *(new)* | `diacritics.rs` (`restore_diacritics` + candidate surface reconstruction), `compound.rs` (`split_compound`), `informal.rs` (`AnalysisMode::Informal` normalizer), `suggest.rs` (pure-Rust WASM-safe spellcheck). |
| `tokenize.rs` | `bolutleme.rs` L1–442 | `tokenize`, `sentences`, `sentence_spans`, `ByteCharCursor` (shared utility eliminating copy-paste between `python/src/lib.rs:301` and `wasm/src/lib.rs:324`); reads abbreviations/collisions directly from `CompiledLexicon`. |
| `ud/` | `lib.rs` L456–483, L722–839, L1838–2071 + `secim.rs` L1210–1437 | `feats.rs` (`UdFeats` + `Analysis::to_ud_feats()`, always compiled, 0 external deps/weights); `upos.rs` (`UposTag`, `UposModel`, `Reading`, Viterbi UPOS, `#[cfg(feature = "ud")]`); `lemma.rs` (`lemma_candidates`, `upos_align`, `#[cfg(feature = "ud")]`). |
| `tr.rs` | *(new)* | Zero-cost Turkish compatibility aliases (`Cozumleyici`, `Analiz`, `Ek`, `Tur`, `Parca`, `ParcaTuru`) & `CozumleyiciTrExt`. |

### 2.3 Zero-Cost Unification via `MatchPolicy`

Currently `src/lib.rs` maintains two near-identical ~270-line pipelines: `cozumle_sozluk` / `coz` / `ara` (`L1414–L1704`, `L2195–L2269`) and `cozumle_sozluk_ascii` / `coz_ascii` / `ara_ascii` (`L1485–L1814`, `L2272–L2345`), plus duplicated prefilters/matchers in `src/ses.rs` (`OnEleme` / `eslestir` vs `OnElemeAscii` / `eslestir_ascii`).

We unify both into a single generic DFS `search::<P: MatchPolicy<'w>>` and single apostrophe/stem driver `analyze_lexicon::<P>`:

```rust
/// Stack-allocated UTF-8 buffer (max suffix surface is <= 18 bytes; 24 bytes has headroom).
/// Guarantees valid UTF-8 by construction without `unsafe` or `.unwrap()`.
#[derive(Clone, Copy)]
pub(crate) struct InlineStr24 {
    buf: [u8; 24],
    len: u8,
}

impl InlineStr24 {
    pub const EMPTY: Self = Self { buf: [0; 24], len: 0 };

    #[inline]
    pub fn push(&mut self, c: char) -> bool {
        let need = c.len_utf8();
        let cur = self.len as usize;
        if cur + need > self.buf.len() {
            return false;
        }
        c.encode_utf8(&mut self.buf[cur..]);
        self.len = (cur + need) as u8;
        true
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        // Every byte was written by `char::encode_utf8`; fallback avoids `.unwrap()` and `unsafe`.
        std::str::from_utf8(&self.buf[..self.len as usize]).unwrap_or("")
    }
}

pub(crate) trait MatchPolicy<'w>: Copy {
    type Surface: Copy;
    type Prefilter: Copy;

    const ALLOW_ASCII_OOV_FALLBACK: bool;

    fn normalize_input(word: &str) -> String;
    fn circumflex_blocked(raw: &str, prefix_chars: usize) -> bool;
    fn for_each_stem<'a>(
        lex: &LexiconView<'a>,
        prefix: &str,
        temp: Option<&'a TempRoot>,
        f: &mut dyn FnMut(StemHit<'a>),
    );
    fn prefilter(ctx: PhonContext, rem: &'w str) -> Self::Prefilter;
    fn prefilter_allows(pf: Self::Prefilter, pattern: &str) -> bool;
    fn match_pattern(
        pattern: &str,
        ctx: PhonContext,
        rem: &'w str,
    ) -> Option<(usize, PhonContext, Self::Surface)>;
    fn materialize(surface: Self::Surface) -> String;
}

#[derive(Clone, Copy)]
pub(crate) struct ExactPolicy; // Surface = &'w str (zero copy), Prefilter = ExactPrefilter
#[derive(Clone, Copy)]
pub(crate) struct AsciiPolicy; // Surface = InlineStr24, Prefilter = AsciiPrefilter
```

**Why this wins:**
- **Zero runtime overhead:** Rust monomorphizes `search::<ExactPolicy>` and `search::<AsciiPolicy>` into two specialized loops identical in codegen to the hand-duplicated functions.
- **Halves maintenance surface:** Bug fixes in apostrophe handling, circumflex guard `#111`, stem voicing lookahead, or history transitions happen in **one** place.
- **Eliminates `src/lib.rs:1801`'s only production `.unwrap()`:** `InlineStr24::as_str()` removes raw `[u8; 24]` + `from_utf8(...).unwrap()`.

### 2.4 Extracting Offline Training (`crates/kokek-train`)

Currently `src/secim.rs` embeds `Egitici` (`L1441–L1465`), `ozellikler_ablasyon` (`L878–L988`), and `Model::bayt` (`L2038–L2047`) inside the runtime library, shipping dead training types to every downstream binary and WASM bundle.

- **Move to `crates/kokek-train`:** `Egitici` (averaged structured perceptron trainer), `ozellikler_ablasyon`, `examples/egit.rs` (1,365L), `examples/egit_upos.rs` (202L), `examples/olc_kume.rs`, `examples/olc.rs`, `examples/prob.rs`, `KKM1` quantizer/serializer, J1 noise-augmentation pipeline, and J7 feature-ablation suite.
- **Boundary:** `kokek-core` exports `disambig::features::SCHEMA_HASH` (and `train-hooks`-gated feature emission callbacks) so `kokek-train` computes bit-identical feature hashes and embeds the matching `schema_hash` into every `.kkm1` header. Zero training structs or `HashMap<u64, f32>` builders compile in `kokek-core` or `kokek-wasm`.

---

## 3. Data-Driven Bidirectional Morphotactics (`analyze` + `generate` + `attach`)

### 3.1 Refactoring `src/morfotaktik.rs` into Static CSR Tables

Currently `src/morfotaktik.rs` (1,793 lines) defines 129 `Durum` variants, 504 `g.push(...)` calls + 7 `g.extend(...)` calls across `fiil_gecisleri` (541L, `L587–L1127`) and `gecisler` (625L, `L1169–L1793`), and performs linear string searches (`bir(&[...])`) across 34 distinct pronoun root names at every transition step.

We replace imperative `Vec<Gecis>` filling with a read-only static Compressed Sparse Row (CSR) automaton in `.rodata`:

```rust
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum State {
    #[default]
    Root = 0, // 129 variants (0..=128), 1:1 with legacy `Durum`
    // ...
}

pub(crate) const STATE_COUNT: usize = 129;

/// Per-state metadata (4 bytes; 129 * 4 = 516 bytes total).
#[derive(Clone, Copy)]
pub(crate) struct StateMeta {
    pub start: u16,          // Index into `TRANSITIONS`
    pub len: u8,             // Number of outgoing edges
    pub flags: u8,           // bit 0: TERMINAL, bit 1: NOMINAL_COPULA_SRC, bit 2: PRONOUN_COPULA_SRC, bit 3: VERB_TENSE
}

/// Compact static transition edge (8 bytes on both 32-bit wasm32 and 64-bit native).
#[derive(Clone, Copy)]
pub(crate) struct Edge {
    pub morpheme: MorphemeId, // u8 (0 = Zero transition)
    pub next: State,          // u8
    pub pattern_id: u16,      // Index into `PATTERNS: &[&str]` (~110 unique templates)
    pub guard: GuardId,       // u16 index into compact predicate enum/table
    pub flags: u8,            // bit 0: DERIVATION, bit 1: ANALYZE_REQUIRES_TAIL, bit 2: SHARED_SUBTABLE
}
```

**Three structural optimizations that make the table both faster and bidirectional:**
1. **Bitmask pronoun guards (`PronounMask: u64`):** The 34 pronoun roots referenced in `morfotaktik.rs` (`bazı`, `ben`, `beriki`, `birbiri`, `biri`, `birkaçı`, `birçoğu`, `biz`, `bu`, `cümlesi`, `falan`, `falanca`, `hep`, `hepsi`, `herbiri`, `herkes`, `hiçbiri`, `kendi`, `kim`, `kimi`, `kimse`, `ne`, `nere`, `o`, `o.d`, `sen`, `siz`, `topu`, `tümü`, `umum`, `çoğu`, `öbürkü`, `öbürü`, `şu`) are mapped **once at root entry** (only when `pos` is `Pos::Pronoun(_)`, `<0.1%` of roots) via `automaton::guards::pronoun_bit(pos, root_str) -> u8` (`0..33`, or `255` for non-pronouns) and carried on the stack in `SearchContext`. This adds **0 bytes to `KKL1`** (matching `docs/specs/binary-formats.md`'s compact SoA root arrays) while turning every `bir(&[...])` slice scan inside DFS into a single `u64` bit test: `PRONOUN_MASKS[mask_id] & (1u64 << pronoun_bit) != 0`. (Note: 34 > 32, so `u64` is required.)
2. **Elimination of `havuz: Vec<Vec<Gecis>>`:** DFS iterates `&TRANSITIONS[meta.start..meta.start + meta.len]` directly with zero heap allocations and zero vector clearing per node. Shared sub-tables (`isim_turetmeleri`, `HALLER_REL`, verb person blocks `kisiler`) are referenced once or expanded into ~620 static `Edge` entries (~5.0 KB total in `.rodata`, resident in L1 cache).
3. **Separating analysis-only pruning from grammatical guards:** Flags like `h.kuyruk` (`HAS_TAIL` — preventing pointless zero-derivations when input is empty during `analyze`) live in `Edge::flags` (`ANALYZE_REQUIRES_TAIL`) rather than inside grammatical `GuardId`. In `generate`, `ANALYZE_REQUIRES_TAIL` simply checks `!remaining_morphemes.is_empty()`!

**100.00% Zemberek 0.17.1 Parity Protocol:**
During Slice S5, a differential test runs legacy `gecisler()` against `table::edges(state, root, history)` over all 129 states and all 1,293,700 primary golden words (0 extra, 0 missing) plus non-regression verification on `kapali_kume.tsv` (88,508 / 88,515), `sayi_kume.tsv` (23,295 / 23,315), and `trmor_kume.tsv` (77,390 / 77,409) before deleting the legacy match arms. Zero extra, zero missing on the 4 primary suites is a hard merge gate.

### 3.2 `generate(root, pos, morphemes)` — Forward Inflection & Derivation

```rust
impl Analyzer {
    /// Generates all grammatically valid surface realizations of `(root, pos)` inflected/derived
    /// with `morphemes`, verified by the same automaton and phonology rules as `analyze()`.
    pub fn generate(
        &self,
        root: &str,
        pos: Pos,
        morphemes: &[MorphemeId],
    ) -> Result<Vec<String>, KokekError>
}
```

**Algorithm:**
1. Normalize `root` (`strip_circumflex(&lowercase_tr(root))`) and look up canonical `root_id`s matching `(root, pos)` via `G.get_stem_id(root)` in `CompiledLexicon` (`KKL1`) + `OverlayLexicon`. If none exist, return `Err(KokekError::UnknownRoot { root: root.into(), pos })`.
2. Reconstruct all surface stems for each matching `root_id` directly from `KKL1`'s existing tables (**zero reverse `root -> stems` table needed in `KKL1`**): the canonical stem (`root`), the vowel-requiring stem from `extra_vstem` (when `FLAG_HAS_VOWEL_STEM` is set), the compound stem from `extra_comp` (when `FLAG_HAS_COMPOUND_ROOT` is set), plus the deterministic special stems (`Iyor` progressive vowel drop from `PROGRESSIVE_VOWEL_DROP`, `LastVowelDrop` verb `DusmeDegisik`, `de`/`di`, `ye`/`yi`, the 6 irregular pronoun stems `ben`/`ban`..`birçoğu`/`birçok`, and the 7 `son_unlu_duser` nouns `içeri`/`içer`..`ora`/`or`), each paired with its `requires_vowel: Option<bool>` constraint and initial `State`.
3. Run bounded DFS over `STATES` / `TRANSITIONS` tracking `(state, history, phon_ctx, remaining_morphemes, pending_constraint, output_buf)`:
   - `pending_constraint: Option<NextCharConstraint>` enforces both root `requires_vowel` (`Some(true)` / `Some(false)`) and suffix-final `~` (forbids following vowel, e.g. `+yAcA~k` before `-tı` or end-of-word) / `!` (requires following vowel, e.g. `+yAcA!ğ` before `-ım`) **immediately when the next non-empty morpheme realizes its first char**, and verifies `pending_constraint != Some(RequiresVowel)` at terminal states!
   - Non-zero edge: taken iff `remaining_morphemes.first() == Some(&edge.morpheme)` and `eval_guard(edge.guard, root, history)`.
   - Zero edge (`edge.morpheme == MorphemeId::Zero`): taken iff `eval_guard` passes and consecutive zero-steps `< MAX_ZERO_STEPS (4)` (preventing cycles) and `(!edge.requires_tail() || !remaining_morphemes.is_empty())`.
   - When `remaining_morphemes.is_empty() && STATES[state].is_terminal() && pending_constraint != Some(RequiresVowel)`, push realized surface to `results` (deduplicated preserving deterministic order).
4. If `results.is_empty()`, return `Err(KokekError::InvalidMorphemeSequence { state, morpheme })` identifying the furthest reached state and blocking morpheme.

**Round-trip guarantee:** Every `surface` returned by `generate(root, pos, morphemes)` satisfies `self.analyze(&surface)` containing an `Analysis` with `(root, pos, morphemes)` (enforced continuously by `proptest` and a golden round-trip suite).

**Examples:**
- `generate("kitap", Pos::Noun, &[A3pl, P1pl, Abl])` → `Ok(["kitaplarımızdan"])`
- `generate("kitap", Pos::Noun, &[Acc])` → `Ok(["kitabı"])`
- `generate("git", Pos::Verb, &[Prog1, A1sg])` → `Ok(["gidiyorum"])`
- `generate("saat", Pos::Noun, &[A3pl])` → `Ok(["saatler"])`
- `generate("burun", Pos::Noun, &[P1sg])` → `Ok(["burnum"])`
- `generate("hak", Pos::Noun, &[P3sg])` → `Ok(["hakkı"])`
- `generate("oku", Pos::Verb, &[Fut, A1sg])` → `Ok(["okuyacağım"])`
- `generate("oku", Pos::Verb, &[Fut, Past])` → `Ok(["okuyacaktı"])`

### 3.3 `attach(word, suffix_spec)` — Smart Turkish Dynamic Suffixer

Designed for Turkish UI templates, notifications, SQL/search generation, and NLG (`"{city}'{Loc}"`, `"{count}'{Gen}"`, `"{noun}+{Acc}"`):

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ApostrophePolicy {
    /// TDK rules: insert `'` after ProperNoun, Abbreviation (non-dotted or uppercase dotted like `A.B.D.`),
    /// and Numbers (`1923'te`, `5.'si`); omit for common nouns/adjectives (`saatte`, `kalbi`).
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Clone, Debug)]
pub struct SuffixSpec<'a> {
    pub morphemes: &'a [MorphemeId],
    pub apostrophe: ApostrophePolicy,
    /// Optional explicit POS hint (e.g. `Some(Pos::ProperNoun)` to disambiguate `"Van"` or `"Bolu"`).
    pub pos_hint: Option<Pos>,
}
```

Convenience constructors: `SuffixSpec::from_morphemes(&[Loc])`, `SuffixSpec::parse("da")` / `SuffixSpec::parse("ın")` / `SuffixSpec::parse("ler+imiz+den")` (accepting canonical morpheme IDs or idiomatic Turkish archiphoneme shorthands `"da"|"de"` → `Loc`, `"dan"|"den"` → `Abl`, `"a"|"e"` → `Dat`, `"ı"|"i"` → `Acc`, `"ın"|"in"` → `Gen`, `"la"|"le"` → `Ins`, `"lar"|"ler"` → `A3pl`).

**Resolution Pipeline:**
1. **Numeral detection (`phonology::number_reading`):** Matches `"1923"`, `"5."`, `"3,5"`, `"%50"`, `"10:30"`. Computes spoken reading (`"1923" → "üç"`, `"4" → "dört"`, `"5." → "beşinci"`), derives `PhonContext` from the reading (applying consonant voicing for `dört` only in the phonetic context if needed while keeping digits unmodified), inserts `'` under `Auto`, and realizes suffixes through the `Numeral` automaton path (`"1923" + Loc → "1923'te"`, `"1923" + Gen → "1923'ün"`, `"5." + P3sg → "5.'si"`, `"4" + Acc → "4'ü"`).
2. **Abbreviation detection:** Matches lexicon `Pos::Abbreviation` or uppercase/dotted acronyms (`"TBMM"`, `"ABD"`, `"T.C."`, `"Tübitak"`, `"Dr."`, `"BJK"`). Derives `PhonContext` from `RootRecord::pronunciation` or `phonology::abbreviation_pronunciation` (`"TBMM" → "tebememe"`, `"ABD" → "abede"`, `"BJK" → "bejeka"`), never mutates stem spelling, preserves casing (`ALL-CAPS` propagates uppercase to suffix: `"TBMM" + Dat → "TBMM'YE"` or configurable lowercase suffix option — default TDK standard keeps suffix lowercase: `"TBMM'ye"`, `"ABD'de"`, `"BJK'ya"`, `"T.C.'nin"`), inserts `'`.
3. **Proper noun detection:** Triggered by `pos_hint == Some(Pos::ProperNoun)`, lexicon `Pos::ProperNoun` match on capitalized input, or capitalized OOV token (`"İstanbul"`, `"Ahmet"`, `"Tokat"`, `"İkbal"`, `"Docker"`). Suppresses written stem voicing/drop (`"Tokat" + Dat → "Tokat'a"`, `"Zonguldak" + Dat → "Zonguldak'a"`, `"Ahmet" + Dat → "Ahmet'e"`), honors lexicon `InverseHarmony` (`"İkbal" + Dat → "İkbal'e"`, `"Kemal" + Loc → "Kemal'de"`), inserts `'`.
4. **Common lexicon word:** Full `generate` mechanics including `InverseHarmony` (`"saat" + Loc → "saatte"`, `"kalp" + Acc → "kalbi"`, `"hayal" + Dat → "hayale"`), `Voicing` (`"kitap" + Acc → "kitabı"`, `"renk" + P3sg → "rengi"`), `LastVowelDrop` (`"burun" + Acc → "burnu"`), `Doubling` (`"hak" + Acc → "hakkı"`), `CompoundP3sg` (`"anasınıfı" + Loc → "anasınıfında"`), `su`/`akarsu` (`"su" + Gen → "suyun"`), preserving initial capitalization (`"Saat" + Loc → "Saatte"`, `"Kalp" + Acc → "Kalbi"`).
5. **OOV lowercase fallback:** Builds a temporary `RootRecord` using Zemberek's attribute inference (`Voicing` for polysyllabic stops, `InverseHarmony = false`) so `"fintek" + Acc → "finteği"` works seamlessly even before `add_dictionary`.

### 3.4 Exposing High-Value Linguistic Primitives

1. **`phonology::syllabify(word: &str) -> Vec<&str>` & `syllabify_strict(word: &str) -> Option<Vec<&str>>`:**
   - Upgrades existing `sozluk::hecelenir` (`L183–L217`, currently returning `bool`) into a zero-copy right-to-left Turkish syllable splitter returning `&str` slices (`"kitaplarımızdan"` → `["ki", "tap", "la", "rı", "mız", "dan"]`, `"elektrik"` → `["e", "lek", "trik"]`, `"türk"` → `["türk"]`).
   - `syllabify_strict` preserves Zemberek `TurkishSyllableExtractor.STRICT` semantics (rejecting coda clusters like `"kart"` or onset clusters like `"tren"`/`"url"`) so `abbreviation_pronunciation` retains 100.00% Zemberek parity.
2. **`Analyzer::split_compound(&self, word: &str) -> Option<Vec<String>>`:**
   - **Tier 1 (Deterministic `KKL1` `extra_comp` table):** Uses the **935** Zemberek `Roots:` compound entries (`337` in `master-dictionary.dict` + `594` in `non-tdk.dict` + `4` in `proper.dict`), stored in `KKL1` section `extra_comp` as joined `bilesik_kok` (`baştacı → baştaç`, `zeytinyağı → zeytinyağ`, `anasınıfı → anasınıf`, `atkuyruğu → atkuyruk`, requiring zero extra `KKL1` v1 sections). Resolves the root first so inflected inputs work (`"zeytinyağından"` → `zeytinyağı` → `extra_comp` `"zeytinyağ"`), then splits `bilesik_kok` deterministically at the verified `(left, right)` lexicon boundary (`["zeytin", "yağ"]`, `["baş", "taç"]`, `["ana", "sınıf"]`, `["at", "kuyruk"]`).
   - **Tier 2 (Lexicon-backed productive fallback):** If `word` has no `extra_comp` entry, checks valid 2-part splits `(left, right)` where `left` (≥ 3 chars) is a verified (`root_id < verified_root_count`) `Noun`/`Adjective` in `CompiledLexicon` and `right` analyzes as a `Noun` (with or without `P3sg` / inflection), returning the highest-scoring split (`"ayakkabı"` → `["ayak", "kap"]`, `"bilgisayar"` → `["bilgi", "sayar"]`). Returns `None` for non-compounds.
3. **`Analyzer::restore_diacritics(&self, text: &str) -> String`:**
   - Promotes the existing two-pass Viterbi surface restoration (`src/lib.rs` `esnek_cumle_coz` + `analiz_yuzeyi`) to a first-class public method.
   - Tokenizes `text` into `Span<'_>` slices, runs `Flexible` (or `Informal` if configured) disambiguation per sentence, reconstructs each restored token preserving exact original casing (`turkce_buyut_harf`), apostrophes, hyphens, and dotted abbreviations, and splices back into original whitespace/punctuation verbatim (`"Ogrencilerimiz sirketin e-postasina kisa yanit yazdi."` → `"Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı."`).
4. **`Analysis::to_ud_feats(&self) -> UdFeats`:**
   - Deterministic, zero-dependency, pure `MIT OR Apache-2.0` mapping from `(self.pos, &self.morphemes)` to Universal Dependencies v2 `FEATS` (`Case`, `Number`, `Person`, `Number[psor]`, `Person[psor]`, `Tense`, `Aspect`, `Mood`, `Polarity`, `Voice`, `VerbForm`, `Evident`, `PronType`, `NumType`, `Abbr`, `Reflex`).
   - Follows UD Turkish conventions: tracks inflectional groups across derivational boundaries so `UdFeats` reflects the **final** derived inflectional group (`"kitaplarımızdan"` → `Case=Abl|Number=Plur|Number[psor]=Plur|Person=3|Person[psor]=1`; `"okuyamadım"` → `Aspect=Perf|Mood=Pot|Number=Sing|Person=1|Polarity=Neg|Tense=Past|VerbForm=Fin`).

---

## 4. Noisy / Real-World Turkish Upgrade Path (v0.3+)

All noisy-text improvements are architected as clean, opt-in or calibrated seams that **never regress `AnalysisMode::Strict` Zemberek parity** or clean TrMor2018 accuracy.

### 4.1 J7 — Pruning Harmful Ablation Features (`disambig/features.rs`)

Empirical ablation on TrMor2018 `<DOC>` test (32,784 alphabetic tokens, archived in the separate paper experiment repository):

| Level | Feature Group | Pruned Features | Root Acc | Compat Full | Strict Full |
|---|---|---:|---:|---:|---:|
| (a) L1 | Unigram morph+lexical (greedy) | 48,123 | 96.01% | 93.48% | 90.45% |
| (b) L2 | + Neighbor surface bigrams (greedy) | 103,462 | 95.87% | 93.76% | 90.75% |
| **(c) L3** | **+ First-order Viterbi transitions** | **149,997** | **95.85%** | **93.78%** | **90.78%** |
| (d) L4 | + Clause-final predicate & lookahead (`h(54,58,59,68,69)`) | 163,546 | 95.86% | 93.70% | 90.69% |
| (e) L5 | + Pronoun & possessive agreement (`h(63..67,94)`) | 164,452 | 95.85% | 93.62% | 90.62% |

Adding L4 + L5 increases feature count by **+14,455 weights (+9.6%)**, requires a whole-sentence `AdayBaglami` pre-pass + pronoun tracking, and **degrades** Compatible Full and Strict Full by **-0.16 pp**.

**Architectural Seam:**
- Define `pub enum FeatureSchema { V2Full, V3Pruned }` in `disambig/features.rs`.
- `V3Pruned` starts from Level 3 (`h(1..21, 51..53, 55..57, 90..93)`) and selectively admits only dev-verified high-precision templates (e.g., direct possessive agreement `h(63, 64)` validated via paired McNemar on TrMor2018 dev, dropping noisy `h(54, 58, 59, 68, 69, 94)` and removing the `AdayBaglami` pass when unused).
- Each `FeatureSchema` computes a deterministic 64-bit `SCHEMA_HASH` embedded into `KKM1::schema_hash`. Loading an incompatible model returns `Err(KokekError::SchemaMismatch { .. })` instead of silently scoring with wrong feature indices.

### 4.2 J2 — Word-Level Confidence-Gated Asymmetric Tolerance (`analyze/flexible.rs`)

**Root Cause of the 50% Half-Stripped Candidate Drop:**  
In `src/lib.rs:1169`, `esnek_cumle_coz` uses a brittle **sentence-level binary gate**:
```rust
let turkce_harfli = cumle_turkce_harfli(kelimeler); // true if ANY char in sentence has ç/ğ/ı/İ/ö/ş/ü
```
On 50% partially diacriticized sentences (real-world Turkish where half the words have diacritics and half are ASCII-typed), `turkce_harfli` is almost always `true`. That triggers `esnek_adaylar_detay`, which **suppresses `cozumle_ascii`** whenever `cozumle(word)` finds *any* Tier-2 exact parse — even a rare homograph (`is` [soot] blocking `iş` [work], `oldu` blocking `öldü`, `urun` blocking `ürün`, `unlu` blocking `ünlü`, `acik` blocking `açık`, `yasayan` blocking `yaşayan`). In the archived ASCII sensitivity run (separate paper experiment repository), UD zero-shot (`kokek_zs_esnek`) drops from `92.90%` clean to `90.72%` at 50% noise (**-2.18 pp**, nearly as bad as 100% ASCII at `90.27%` / **-2.63 pp**).

**Concrete v0.3 Seam (`FlexiblePolicy`):**
Replace the binary sentence switch with a continuous **word-level confidence-gated asymmetric policy**:
1. Compute **sentence diacritic density** $\rho = \frac{\text{tokens with explicit } \text{ç/ğ/ı/İ/ö/ş/ü}}{\max(1, \text{tokens with ASCII-foldable chars})}$.
2. For each token $w_i$ that is purely ASCII (`w_i.is_ascii()`) and foldable (`ascii_katlanabilir_mi(w_i)`):
   - Always expand `ascii` if `exact` is empty or `max_tier(exact) < 2` (current behavior).
   - If $\rho == 0.0$ (100% ASCII sentence): union `exact ∪ ascii` with clean-surface bias $\Delta(0) = \Delta_0$ (`0.75`).
   - If $0.0 < \rho < \rho_{\text{clean}}$ (mixed-noise regime, default $\rho_{\text{clean}} = 0.85$, tuned on dev): compute the best exact-candidate unigram score $s_{\text{exact}}^*$ vs the best ASCII-restored candidate unigram score $s_{\text{ascii}}^*$ (evaluated only when `ascii_govdeler` hits a Tier-2 non-OOV Turkish root!). Admit the ASCII candidates into the Viterbi lattice **whenever** $s_{\text{ascii}}^* - s_{\text{exact}}^* > \tau(\rho)$ (or for a small static table of high-confusion ASCII homograph stems in `analyze/flexible.rs`, requiring 0 bits in `KKL1::root_flags`), applying a density-scaled clean prior $\Delta(\rho) = \Delta_0 + \alpha \cdot \rho$ to exact parses.
   - If $\rho \ge \rho_{\text{clean}}$ (clean Turkish sentence): keep strict asymmetric protection (zero regression on clean Turkish!).
3. Run the same two-pass surface-repaired Viterbi decode.

### 4.3 J1 — Noise-Augmented Selector Training (`crates/kokek-train`)

Currently `secim.bin` is trained solely on clean TrMor2018 text, so `h(9..18)` lexical/surface features suffer distribution shift under partial or full ASCII noise.
- **Training seam in `kokek-train`:** Add `--noise-mix 0.70,0.15,0.15` (e.g., 70% clean, 15% 50%-word-stripped, 15% 100%-ASCII deterministically seeded copies of training folds only; dev/test strictly untouched!).
- During training on noisy copies, candidate pools are generated with `Flexible` mode and gold-alignment matches against restored `(root, pos, morphemes)`.
- Acceptance criterion: paired McNemar on clean TrMor2018 dev shows $\Delta_{\text{clean}} \ge -0.05\text{ pp}$ while 50%-noise and 100%-ASCII accuracy improve significantly.

### 4.4 Opt-In Informal Normalizer (`normalize/informal.rs`, `AnalysisMode::Informal`)

Strictly gated behind `AnalysisMode::Informal` so `Strict` Zemberek parity is **structurally impossible to break**:
1. **Elongation collapser:** Collapses runs of $\ge 3$ identical letters (`çooook` → `["çok", "çook"]`, `güzeeeel` → `["güzel"]`, `hayıııır` → `["hayır"]`) and retains candidates validated by `CompiledLexicon` + automaton.
2. **Spoken Turkish verb contraction expander:** Deterministic suffix-rewrite rules generating candidate standard forms before morphological analysis:
   - Future `-AcAk` contraction: `-(y)AcAm`/`-(y)AcAn`/`-(y)AcAz`/`-(y)IcAm`/`-(y)IcAz`/`-cAm`/`-cAz` (`yapcam` → `yapacağım`, `gidicem` → `gideceğim`, `gelcez` → `geleceğiz`, `alcan` → `alacaksın`).
   - Progressive `-Iyor` `-r`-drop: `-Iyom`/`-Iyon`/`-Iyoz`/`-Iyo`/`-Iyosun`/`-Iyosunuz` (`geliyom` → `geliyorum`, `yapıyon` → `yapıyorsun`, `biliyo` → `biliyor`, `gidiyoz` → `gidiyoruz`).
   - Negated contractions: `yapmıcam` → `yapmayacağım`, `bilmiyom` → `bilmiyorum`, `gelmiyo` → `gelmiyor`.
3. **Static colloquial/fused lexicon (~120 curated entries, zero external deps):** Single-token rewrites (`deil`/`diil` → `değil`, `bi` → `bir`, `tmm` → `tamam`, `slm` → `selam`, `mrb` → `merhaba`, `nbr` → `ne haber`) and multi-word split hints (`herşey` → `her şey`, `bişey` → `bir şey`, `hiçbişey` → `hiçbir şey`, `saol` → `sağ ol`, `noluyo` → `ne oluyor`, `napıyosun` → `ne yapıyorsun`).
4. **Candidate-union scoring:** Rewritten candidates enter the `Flexible` candidate pool with a small informal penalty so valid formal words (`"bi"` in technical text vs `"bir"`) are never blindly corrupted when exact context prefers the formal form.

### 4.5 Pure-Rust WASM-Safe Spellcheck (`normalize/suggest.rs`)

```rust
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Suggestion {
    pub word: String,
    pub distance: f32,
}

impl Analyzer {
    pub fn suggest(&self, word: &str, max_results: usize) -> Vec<Suggestion>;
}
```

**Design (zero external deps, zero extra embedded tables, WASM-safe):**
1. **Fast path:** If `self.analyze(word)` is non-empty, return early (or return `[word]` with `distance: 0.0`).
2. **Tier A — Diacritic-only candidates (cost `0.25` per restored diacritic):** Run `analyze_with_mode(word, AnalysisMode::Flexible)` + `analiz_yuzeyi` to collect exact diacritic-restored forms (`"gozlugum"` → `"gözlüğüm"`, distance `0.75`).
3. **Tier B — Weighted Damerau-Levenshtein over `CompiledLexicon` stems + morphological suffix verification (max edit cost `2.0`):**
   - Generate 1-edit neighborhood variants of `word` (deletions, adjacent transpositions, Turkish Q-keyboard neighbor substitutions at cost `0.6`, diacritic swaps at cost `0.25`, standard edits at cost `1.0`) and probe `analyze_with_mode(..., Strict)` directly — since `analyze` runs in `< 5 µs` on `KKL1`, checking all valid 1-edit prefixes/stems or pruning via prefix-length buckets over `CompiledLexicon`'s sorted stem table takes `< 1 ms` per misspelled word in WASM with **zero extra binary bytes**!
   - For edit distance 2 on roots, scan candidate buckets directly via `KKL1`'s 1,320-bucket `g_prefix2` / `a_prefix2` sorted stem index (filtering `|len(stem) - len(prefix)| <= 2`) with early-exit banded Damerau-Levenshtein, then re-attach valid tail suffixes via `automaton` — zero extra binary tables needed.
   - Rank by `(weighted_distance, lexicon_tier DESC, morpheme_count ASC)` and deduplicate top `max_results`.

### 4.6 Viterbi UPOS (`ud/upos.rs`, `#[cfg(feature = "ud")]`)

Currently `src/secim.rs:1419` (`UposModel::sec`) decodes greedily left-to-right even though `upos_ozellikleri` uses `t1` (`h(123, 125..128, 134, 145, 157)`) and `(t1, t2)` (`h(124, 149)`).
- **Decompose `upos_ozellikleri`** into:
  - **Emission features** (`h(100..122, 129..133, 135..144, 146..148, 150..156, 158..163)`): independent of `(t1, t2)` → compute `emit[i][0..17]` once per token!
  - **1st-order transition features** (`h(123, 125..128, 134, 145, 157)`): depend only on `t1` → exact 17-state Viterbi (`17 × 17 = 289` ops/token) or beam-pruned 2nd-order Viterbi (`beam = 8` over `(t2, t1)` pairs when `h(124, 149)` are active).
- **Zero-copy `UposModel`:** Reads directly from `upos.kkm1` (`model_kind = 3`, sparse `(feature_hash -> [(tag_id, i16_weight)])` flat arrays defined in `docs/specs/binary-formats.md`), eliminating `HizliMap<u64, Vec<(u8, f32)>>` heap allocations.
- **Training seam in `kokek-train`:** Upgrade `egit_upos` from greedy updates to structured Viterbi perceptron updates with deterministic `KKM1` export.

---

## 5. WASM & Python Binding Hardening + CI Quality Gates

### 5.1 WASM Binding Hardening (`crates/kokek-wasm`)

**Baseline Audit (`wasm/src/lib.rs`, 784 lines):**
- **30 `.unwrap()` calls total:** 10 in production (`L31, L39, L53, L95, L110, L130, L155, L177, L314, L407` — all `Mutex::lock().unwrap()`) + 20 in tests.
- **71 `unsafe` tokens (61 in production):** 29 `#[unsafe(no_mangle)]`, 20 `pub unsafe extern "C"`, 12 `unsafe { ... }` blocks scattered across the entire file.
- **Soundness bug in `girdi_dilimi` (`L22–L28`):** Checks `if len == 0` but never checks `ptr.is_null()` when `len > 0` — passing `(0, 5)` from JS/host triggers immediate UB (`slice::from_raw_parts(null, 5)`).
- **Performance bug in `sozluk_sifirla` (`L109–L113`):** Reconstructs `*c = Cozumleyici::new()`, re-parsing all 6 `.dict` files from scratch.

**Hardened 3-Module Architecture (`crates/kokek-wasm/src/`, `#![deny(unsafe_code)]` at crate root `lib.rs` with `#[allow(unsafe_code)] mod abi;`):**
1. **`abi.rs` (the ONLY file in the workspace allowed to contain `unsafe` — pointer primitives + thin 1-line Rust 2024 `#[unsafe(no_mangle)]` C ABI shims, `miri`-tested):**
   - Owns `alloc_bytes(len: usize) -> *mut u8`, `free_bytes(ptr: *mut u8, len: usize)`, `read_input<'a>(ptr: *const u8, len: usize) -> Result<&'a [u8], WasmAbiError>` (explicitly checks `len == 0` → `Ok(&[])`, `ptr.is_null()` → `Err(NullPointer)`, `len > MAX_INPUT_BYTES` → `Err(InputTooLong)`), and `write_output(bytes: Vec<u8>) -> *const u8`.
   - Zero `Mutex::lock().unwrap()`: uses `lock_unpoisoned(&mutex)` (`mutex.lock().unwrap_or_else(|e| e.into_inner())`), eliminating all poison panics.
   - Tracks `LAST_ERROR_CODE: AtomicU32` and `LAST_ERROR_MSG` exposed via `kokek_last_error_code() -> u32` and `kokek_last_error_ptr() / kokek_last_error_len()`.
   - Houses the thin 1-line `#[unsafe(no_mangle)] pub extern "C"` shims delegating immediately to safe `service::*`: English primary C ABI symbols (`kokek_init`, `kokek_alloc`, `kokek_free`, `kokek_analyze`, `kokek_analyze_text`, `kokek_root`, `kokek_stem`, `kokek_generate`, `kokek_attach`, `kokek_restore_diacritics`, `kokek_suggest`, `kokek_add_dictionary`, `kokek_reset_dictionary`, `kokek_result_len`, `kokek_last_error_code`) plus backward-compatible Turkish aliases (`kokek_hazirla`, `kokek_ayir`, `kokek_birak`, `kokek_cozumle`, `kokek_metin`, `kokek_kok`, `kokek_govde`, etc.). Because `wasm/Cargo.toml` uses Rust `edition = "2024"` where `#[unsafe(no_mangle)]` is itself `unsafe`, co-locating these 1-line shims in `abi.rs` keeps `service.rs`, `json.rs`, and `lib.rs` 100% `unsafe`-free under `#![deny(unsafe_code)]`.
2. **`service.rs` (zero `unsafe` under crate-root `#![deny(unsafe_code)]`):**
   - Pure safe Rust wrapping `kokek_core::Analyzer` (zero `.unwrap()`).
   - `reset_dictionary()` calls `analyzer.reset_dictionary()` (O(1) overlay drop, `< 1 µs`).
   - Exposes `analyze`, `analyze_text`, `root`, `stem`, `generate`, `attach`, `restore_diacritics`, `syllabify`, `suggest`, `add_dictionary`, `reset_dictionary`.
3. **`json.rs` (zero `unsafe` under crate-root `#![deny(unsafe_code)]`):**
   - Zero-dep JSON writer emitting clean English keys (`"segmentation"`, `"root"`, `"stem"`, `"dictionaryForm"`, `"pos"`, `"derivedPos"`, `"morphemes"`, `"kind": "word"|"number"|"punctuation"|"address"`, `"sentences"`, `"tokens"`, `"selection"`, `"candidates"`, `"fallbackRoot"`, `"fallbackRoots"`, `"udFeats"`).
   - Uses `kokek_core::tokenize::ByteCharCursor` (deleting the duplicate `BaytKarakterImleci` in `wasm/src/lib.rs:324`).
   - JS wrapper (`kokek.js`) keeps 100% backward-compatible Turkish property getters (`bolutleme`, `kok`, `govde`, `tur`, `son_tur`, `ekler`, `cumleler`, `parcalar`, `secim`, `adaylar`) pointing to the English primary fields (flipping the current direction where Turkish was primary and English was slapped on via `Object.defineProperties`!).

### 5.2 Python Binding Hardening (`crates/kokek-python`) & `kokek.compat`

**Baseline Audit (`python/src/lib.rs` 865L, `python/python/kokek/__init__.pyi` 319L):**
- **26 `.unwrap()` calls — all 26 in production code** (`self.0.read().unwrap()` / `self.0.write().unwrap()` in every `#[pymethods]` method).
- **Massive shallow duplication:** Every method (`analyze`, `analyze_ascii`, `analyze_batch`, `analyze_text`, `analyze_text_batch`, `root`, `stem`, `search_roots`, `search_roots_batch`, `search_stems`, `search_stems_batch`, `add_dictionary`, `root_count`) has a full copy-pasted Turkish twin (`cozumle`, `cozumle_ascii`, `cozumle_toplu`, `metin`, `metin_toplu`, `kok`, `govde`, `arama_kokleri`, ...) duplicating identical `py.detach` + lock boilerplate (~350 redundant lines).
- **Leaked Turkish strings in English API (`__init__.pyi`):**
  - Line 6: `SpanKind: TypeAlias = Literal["kelime", "sayi", "noktalama", "adres"]`
  - Line 42: `Analysis.pos` returns `"Isim"`, `"Fiil"`, `"Sifat"`, `"Ozel"`, `"Kisa"`, `"Bel"`, `"Ik"`.
- **Duplicate `BaytKarakterImleci`** (`L301–L328`, identical to `wasm/src/lib.rs:324`).

**Hardening Plan:**
1. **Zero `.unwrap()` & clean `PyErr` conversion (`#![forbid(unsafe_code)]`):**
   - Private lock helpers `Analyzer::read_inner(&self) -> PyResult<RwLockReadGuard<'_, kokek_core::Analyzer>>` and `write_inner(&self)` mapping poison errors to `PyRuntimeError`.
   - `fn to_py_err(err: KokekError) -> PyErr` mapping `UnknownRoot`, `InvalidMorphemeSequence`, `InvalidDictionaryLine`, `InputTooLong` → `PyValueError`; binary/checksum/schema/IO errors → `PyRuntimeError` / `PyIOError`.
2. **Eliminate method duplication:**
   - Implement each operation once in Rust on `Analyzer` (English primary signature, accepting `mode: Literal["strict", "flexible", "informal"] = "strict"` as well as backward-compatible `flexible: bool = False`).
   - Route Turkish method aliases (`cozumle`, `metin`, `kok`, `govde`, `arama_kokleri`, etc.) via one declarative `macro_rules! py_tr_alias!` or thin Python-layer forwarding in `kokek/__init__.py` — cutting `python/src/lib.rs` by ~40% while keeping every existing test in `python/tests/test_kokek.py` green.
3. **Fix leaked Turkish strings cleanly without breaking Turkish callers:**
   - English getters return **pure English** literals:
     - `Span.kind` / `Token.kind`: `SpanKind = Literal["word", "number", "punctuation", "address"]`
     - `Analysis.pos` / `Analysis.derived_pos`: `PosTag = Literal["Noun", "ProperNoun", "Abbreviation", "Pronoun", "Verb", "Adjective", "Numeral", "Adverb", "Postposition", "Question", "Conjunction", "Interjection", "Determiner", "Duplicator"]`
   - Legacy Turkish getters (`Span.tur`, `Token.tur`, `Analysis.tur`, `Analysis.son_tur`) continue returning `TrSpanKind = Literal["kelime", "sayi", "noktalama", "adres"]` and legacy `"Isim"`/`"Sifat"`/`"Ozel"` strings during v0.3.x (documented as deprecated compatibility aliases).
   - Expose v0.3 capabilities in Rust + `__init__.pyi`: `mode`, `generate(root, pos, morphemes)`, `attach(word, suffix, *, apostrophe="auto", pos=None)`, `syllabify(word)`, `split_compound(word)`, `restore_diacritics(text)`, `suggest(word, max_results=5)`, `Analysis.ud_feats: dict[str, str]`, `Analysis.ud_feats_str: str`.
4. **1-Line Drop-In Compatibility Adapters (`python/python/kokek/compat/`):**
   - `kokek/compat/zeyrek.py`:
     ```python
     # Drop-in replacement for `import zeyrek; analyzer = zeyrek.MorphAnalyzer()`
     # Users change only one line: `from kokek.compat import zeyrek`
     class Parse(NamedTuple):
         word: str
         lemma: str
         pos: str
         morphemes: list[str]
         formatted: str

     class MorphAnalyzer:
         def __init__(self, *, mode: str = "strict") -> None: ...
         def analyze(self, text: str) -> list[list[Parse]]: ...
         def lemmatize(self, text: str) -> list[tuple[str, list[str]]]: ...
     ```
   - `kokek/compat/turkish_stemmer.py`:
     ```python
     # Drop-in replacement for `from TurkishStemmer import TurkishStemmer`
     # and `snowballstemmer.stemmer("turkish")`
     class TurkishStemmer:
         def __init__(self, *, mode: str = "strict", preserve_derivations: bool = False) -> None: ...
         def stem(self, word: str) -> str: ...
         def stemWord(self, word: str) -> str: ...
         def stemWords(self, words: Sequence[str]) -> list[str]: ...
     ```
   - Pure Python wrappers over `kokek.Analyzer`, typed for `mypy --strict`, zero extra dependencies.

### 5.3 CI Quality Gates (`.github/workflows/ci.yml`)

| Gate | Command / Check | Failure Policy |
|---|---|---|
| **Formatting** | `cargo fmt --all -- --check` | Hard fail on PR |
| **Strict Clippy** | `cargo clippy --workspace --all-targets -- -D warnings -D clippy::unwrap_used -D clippy::expect_used` (with `#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]`) | Hard fail on PR (0 warnings, 0 prod unwrap/expect) |
| **Feature & Dependency Matrix** | `cargo test --workspace`; `cargo test -p kokek-core --no-default-features`; `cargo test -p kokek-core --all-features`; `cargo check -p kokek-core --no-default-features --target wasm32-unknown-unknown`; verify `cargo tree -p kokek-core --no-default-features --depth 1` has **0 external runtime crates** | Hard fail on PR |
| **Property Tests (`proptest`, dev-dep only)** | Arbitrary UTF-8 panic-freedom across `analyze`, `analyze_text`, `tokenize`, `syllabify`, `attach`, `restore_diacritics`, `suggest`; bidirectional round-trip (`generate` → `analyze`); `ExactPolicy ⊆ AsciiPolicy` subset check | Hard fail on PR |
| **Miri Soundness** | `cargo +nightly miri test -p kokek-wasm --lib abi::tests` (tests `alloc_bytes`, `read_input` incl. null/OOB/non-UTF-8, `write_output`, `free_bytes`) | Hard fail on PR |
| **Zemberek 0.17.1 Parity** | Fast curated parity test on every PR (`tests/ornekler.rs` + 10k deterministic stratified sample); full **1,293,700-word** 4-suite `olc_kume` (0 extra, 0 missing) on `main`/nightly/release | Hard fail on any 1-word diff |
| **Python + Types + Compat** | `maturin develop --release`, `pytest python/tests` (incl. `test_compat.py`), `mypy --strict python/python/kokek`, `mypy python/tests` | Hard fail on PR |
| **WASM Build + Node Tests** | `./tools/wasm.sh` + `cd wasm && npm test` + TypeScript `tsc --noEmit wasm/kokek.d.ts` | Hard fail on PR |
| **Performance & Footprint Budgets (`criterion` + size check)** | Cold load (`Analyzer::new()`) `< 5 ms` (baseline: `108.4 ms`, full init `~305 ms`); peak RSS `< 18 MB` (baseline: `64.9 MB` / `124.2 MB` `VmHWM`); WASM full-parity `kokek_wasm.wasm` gzip-9 `< 2.15 MB` (`~3.53 MB` raw vs baseline `3.55 MB` raw / `2.38 MB` gz9) and **WASM-slim profile** (`FLAG_INCLUDES_CORPUS_PROPER = 0` + J7/pruned `secim.kkm1`, see `binary-formats.md` §5.2) **`< 2.2 MB` raw** (`~1.25 MB` gz9); `criterion` regression threshold `< 5%` on `analyze` / `analyze_text` | Hard fail on size budget; alert/gate on perf |

---

## 6. Strangler-Fig Execution Plan (Slices S1 → S8)

Each slice is small, independently reviewable, free of circular dependencies, and keeps **all** existing tests (`cargo test --workspace`, `--no-default-features`, Python `pytest` + `mypy`, WASM `npm test`, and 1,293,700-word Zemberek 0.17.1 parity) 100% green before moving to the next slice.

```
S1 (Workspace + Error + Train split)
 └─▶ S2 (God-file split + MatchPolicy unification)
      └─▶ S3 (KKL1 zero-copy lexicon + OverlayLexicon + Clone/Send/Sync)
           └─▶ S4 (KKM1 quantized models + schema_hash + license default)
                ├─▶ S5 (CSR automaton + generate + attach + helpers + proptest)
                │    └─▶ S6 (English primary API + pub mod tr + Tantivy v0.3)
                │         └─▶ S7 (WASM abi/miri + Python hardening + kokek.compat)
                │              └─▶ S8 (J7 + J2 + J1 + Informal + suggest + Viterbi UPOS + CLI)
```

| Slice | Scope & Concrete Deliverables | Dependencies | Exit Verification Gate |
|---|---|---|---|
| **S1** | **Workspace Layout, `KokekError`, & Training Extraction:** Create `crates/kokek-core`, `crates/kokek-compiler` (skeleton), `crates/kokek-train` (move `Egitici`, `ozellikler_ablasyon`, `examples/egit.rs`, `egit_upos.rs`, `olc*.rs`), root `kokek` façade re-exporting `kokek-core`. Add `error::KokekError` and CI `fmt`/`clippy` gates. | None | Workspace compiles; `kokek-core` has 0 runtime deps; all tests & 1,293,700-word parity pass with zero behavior change. |
| **S2** | **God-File Decomposition & `MatchPolicy` Unification:** Split `src/lib.rs` (2,596L) & `src/secim.rs` (2,214L) into 9 runtime submodules (`phonology`, `lexicon`, `automaton`, `analyze`, `disambig`, `normalize`, `tokenize`, `ud`, `tr`) alongside `error` (landed in S1), leaving `generate` for S5 to complete the 11-module layout. Unify `coz`/`coz_ascii`, `ara`/`ara_ascii`, `cozumle_sozluk`/`cozumle_sozluk_ascii`, and `OnEleme`/`eslestir` via monomorphized `MatchPolicy` + `InlineStr24` (removes `lib.rs:1801` `.unwrap()`). | S1 | Zero `src/lib.rs` prod `.unwrap()`; criterion confirms 0% throughput regression; all tests + 1,293,700-word parity 100% green. |
| **S3** | **`KKL1` Zero-Copy Lexicon & `OverlayLexicon`:** Implement `kokek-compiler` (`lexicon.kkl1`) and `kokek-core::lexicon` zero-copy reader (per `docs/specs/binary-formats.md`). Eliminate all 4 runtime `.dict` parses (`sozluk.rs`, `secim.rs::sozluk_kok_turleri`, `bolutleme.rs`, `lib.rs::govde_taban_haritasi`). Make `Analyzer: Clone + Send + Sync`, add `AnalyzerBuilder` and `CacheConfig`. | S2 | Startup `< 5 ms`; `#![forbid(unsafe_code)]` on `kokek-core`; O(1) `reset_dictionary`; all tests + 1,293,700-word parity 100% green. |
| **S4** | **`KKM1` Quantized Models & License Default:** Implement `QuantizedModel` + zero-copy `UposModel` (`secim.kkm1`, `lemma.kkm1`, `upos.kkm1`) with CRC32 + `schema_hash` verification. Remove `secim.rs:2054-2055` `.unwrap()`s. Set `kokek-core` `default = []` (pure `MIT OR Apache-2.0`), `ud` opt-in (`CC BY-SA 4.0`). | S3 | 0 prod `.unwrap()` in `kokek-core`; peak RSS `< 18 MB` (`~6–9 MB` default, `~9–12 MB` `ud`); full-parity WASM gzip-9 drops to `~2.11 MB` (`~-11.3%` vs `2.38 MB` baseline); TrMor2018 & UD accuracy delta within `i16` quantization tolerance (`< 0.02 pp`). |
| **S5** | **Data-Driven CSR Automaton + Bidirectional `generate` / `attach` + Helpers:** Convert `morfotaktik.rs` into static `STATES`/`TRANSITIONS` + `PronounMask(u64)` + `GuardId`. Implement `generate()`, `attach()`, `syllabify()`, `split_compound()`, `restore_diacritics()`, `Analysis::to_ud_feats()`. Add `proptest` panic-freedom + round-trip CI gate. | S3 | 100.00% 1,293,700-word Zemberek parity (0 extra, 0 missing); 100% `generate` → `analyze` round-trip pass across golden + proptest suites. |
| **S6** | **English Primary Core API, `pub mod tr`, & Tantivy v0.3:** Promote `Analyzer`, `AnalyzerBuilder`, `Analysis`, `Morpheme`, `MorphemeId`, `Pos`, `Span`, `SpanKind`, `Token`, `UdFeats`, `UposTag`, `AnalysisMode`, `CacheConfig` as root API; move Turkish aliases into `kokek_core::tr`. Update `crates/kokek-tantivy` to English primary API (`TokenizerMode`, `register`, `query_parser`) with Turkish aliases. | S4, S5 | `cargo doc --no-deps` shows pure English primary surface; all Tantivy & `tr` compat tests green. |
| **S7** | **WASM & Python Binding Hardening + `kokek.compat`:** Refactor `crates/kokek-wasm` into `abi.rs` (only file with `unsafe` — pointer primitives + Rust 2024 `#[unsafe(no_mangle)]` shims, `miri`-tested) + `service.rs` + `json.rs` (0 `unsafe`, 0 `.unwrap()`, null-ptr safe, O(1) reset). Refactor `crates/kokek-python` (0 `.unwrap()`, deduplicated wrappers, fix leaked `"kelime"`/`"Isim"` strings on English properties, expose v0.3 methods) and ship `kokek.compat` (`zeyrek` & `TurkishStemmer`). | S6 | `cargo +nightly miri test -p kokek-wasm` green; `clippy -D clippy::unwrap_used` green workspace-wide; `pytest`, `mypy --strict`, `npm test`, `tsc` green. |
| **S8** | **Noisy/Real-World Turkish Suite, WASM-Slim Profile & CLI:** Land J7 pruned feature schema (dev-verified), J2 word-level confidence-gated asymmetric tolerance (verified on 0%/25%/50%/100% ASCII suites), J1 noise-augmented training recipe in `kokek-train`, opt-in `AnalysisMode::Informal` normalizer, pure-Rust WASM-safe `suggest()`, Viterbi UPOS decoder, WASM-slim build profile (`FLAG_INCLUDES_CORPUS_PROPER = 0` + J7/pruned `secim.kkm1`), and `crates/kokek-cli`. | S7 | `AnalysisMode::Strict` retains 100.00% 1,293,700-word parity; 50%-noise drop reduced without clean TrMor2018 regression; WASM-slim `< 2.2 MB` raw (`~1.25 MB` gz9). |
