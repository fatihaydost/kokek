//! Turkish morphological tokenizer for Tantivy 0.27 powered by [`kokek`] (pure `MIT OR Apache-2.0`).
//!
//! Provides disambiguated root/stem indexing, two-stage high-recall indexing, and ASCII/diacritic-
//! tolerant query parsing:
//!
//! 1. **Disambiguated single-root mode (default — [`KokekTokenizer::disambiguated`], [`register`]):**
//!    Segments text in a single pass via [`kokek::sentence_spans`] and selects one context-aware
//!    deep dictionary root per word using [`Analyzer::disambiguate`]. Works out of the box with
//!    `QueryParser::for_index`, phrase queries, and positionless (`IndexRecordOption::Basic`) schemas.
//! 2. **ASCII / diacritic-tolerant query mode ([`KokekTokenizer::flexible`], [`query_parser_flexible`]):**
//!    Maps keyboard-folded Turkish queries (`"isiktan"`, `"gonlumuzden"`, `"ogrencilerin"`,
//!    `"sirketine"`, `"kitabini"`, `"okuyamadim"`) to their true Turkish roots under full
//!    phonological harmony; works against both single-stage and two-stage indexes.
//! 3. **Two-stage high-recall mode ([`KokekTokenizer::all_roots`] at index time +
//!    [`query_parser`] / [`query_parser_flexible`] at query time):**
//!    Emits all candidate roots at the same token position during indexing and disambiguates
//!    queries to a single root via [`QUERY_TOKENIZER_NAME`] or [`FLEXIBLE_QUERY_TOKENIZER_NAME`].
//! 4. **Derivation-preserving stem modes ([`register_stem`], [`register_stem_two_stage`],
//!    [`query_parser_stem`], [`query_parser_stem_flexible`]):**
//!    Preserves derivational stems (`"gözlüğüm"` → `"gözlük"`, `"bakanlıktan"` → `"bakanlık"`)
//!    while stripping inflectional suffixes.
//!
//! Zero-overhead Turkish compatibility aliases live in [`tr`].
//!
//! ```
//! use tantivy::Index;
//! use tantivy::query::QueryParser;
//! use tantivy::schema::{IndexRecordOption, Schema, TextFieldIndexing, TextOptions};
//!
//! let mut sb = Schema::builder();
//! let text_opts = TextOptions::default().set_indexing_options(
//!     TextFieldIndexing::default()
//!         .set_tokenizer(kokek_tantivy::TOKENIZER_NAME)
//!         .set_index_option(IndexRecordOption::WithFreqsAndPositions),
//! );
//! let body = sb.add_text_field("body", text_opts);
//! let index = Index::create_in_ram(sb.build());
//! kokek_tantivy::register(&index);
//! let parser = QueryParser::for_index(&index, vec![body]);
//! assert!(parser.parse_query("doğa").is_ok());
//! ```
#![forbid(unsafe_code)]

use std::sync::{Arc, OnceLock};

use kokek::{
    AnalysisMode, Analyzer, SpanKind, fallback_root, fallback_roots, sentence_spans, tokenize,
};
use tantivy::Index;
use tantivy::query::QueryParser;
use tantivy::schema::{Field, FieldType};
use tantivy::tokenizer::{TextAnalyzer, Token, TokenStream, Tokenizer, TokenizerManager};

/// Default tokenizer name passed to `.set_tokenizer(kokek_tantivy::TOKENIZER_NAME)`.
pub const TOKENIZER_NAME: &str = "kokek";

/// Single-term disambiguating query tokenizer name used in two-stage indexing mode.
pub const QUERY_TOKENIZER_NAME: &str = "kokek_sorgu";

/// ASCII / diacritic-tolerant single-term query tokenizer name.
pub const FLEXIBLE_QUERY_TOKENIZER_NAME: &str = "kokek_esnek_sorgu";

static SHARED_ANALYZER: OnceLock<Analyzer> = OnceLock::new();

fn shared_analyzer() -> Analyzer {
    SHARED_ANALYZER.get_or_init(Analyzer::new).clone()
}

/// Term-emission strategy for [`KokekTokenizer`].
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TokenizerMode {
    /// Context-disambiguated single deep dictionary root (`AnalysisMode::Strict`).
    #[default]
    Disambiguated,
    /// ASCII / diacritic-tolerant context-disambiguated single root (`AnalysisMode::Flexible`).
    Flexible,
    /// All candidate deep dictionary roots emitted at the same position.
    AllRoots,
    /// Derivation-preserving context-disambiguated single stem (`AnalysisMode::Strict`).
    Stem,
    /// ASCII / diacritic-tolerant derivation-preserving single stem (`AnalysisMode::Flexible`).
    FlexibleStem,
    /// All candidate derivation-preserving stems emitted at the same position.
    AllStems,
}

/// Turkish morphological Tantivy [`Tokenizer`] backed by a zero-copy, O(1)-cloneable [`Analyzer`].
#[derive(Clone)]
pub struct KokekTokenizer {
    analyzer: Analyzer,
    mode: TokenizerMode,
    tokens: Vec<Token>,
}

impl Default for KokekTokenizer {
    fn default() -> Self {
        Self::disambiguated()
    }
}

/// Registers single-stage disambiguated tokenizers under [`TOKENIZER_NAME`] and
/// [`QUERY_TOKENIZER_NAME`], plus the ASCII-tolerant query tokenizer under
/// [`FLEXIBLE_QUERY_TOKENIZER_NAME`].
pub fn register(index: &Index) {
    register_with(index, shared_analyzer());
}

/// Registers single-stage disambiguated tokenizers backed by a custom [`Analyzer`] (e.g. built
/// with [`kokek::AnalyzerBuilder::add_dictionary`]).
pub fn register_with(index: &Index, analyzer: Analyzer) {
    let strict = TextAnalyzer::from(KokekTokenizer::with_analyzer(
        analyzer.clone(),
        TokenizerMode::Disambiguated,
    ));
    let flexible = TextAnalyzer::from(KokekTokenizer::with_analyzer(
        analyzer,
        TokenizerMode::Flexible,
    ));
    index.tokenizers().register(TOKENIZER_NAME, strict.clone());
    index.tokenizers().register(QUERY_TOKENIZER_NAME, strict);
    index
        .tokenizers()
        .register(FLEXIBLE_QUERY_TOKENIZER_NAME, flexible);
}

/// Registers two-stage (high-recall) root tokenizers: [`TokenizerMode::AllRoots`] under
/// [`TOKENIZER_NAME`], [`TokenizerMode::Disambiguated`] under [`QUERY_TOKENIZER_NAME`], and
/// [`TokenizerMode::Flexible`] under [`FLEXIBLE_QUERY_TOKENIZER_NAME`].
///
/// Pair with [`query_parser`] or [`query_parser_flexible`] on the query path.
pub fn register_two_stage(index: &Index) {
    register_two_stage_with(index, shared_analyzer());
}

/// Registers two-stage (high-recall) root tokenizers backed by a custom [`Analyzer`].
pub fn register_two_stage_with(index: &Index, analyzer: Analyzer) {
    index.tokenizers().register(
        TOKENIZER_NAME,
        TextAnalyzer::from(KokekTokenizer::with_analyzer(
            analyzer.clone(),
            TokenizerMode::AllRoots,
        )),
    );
    index.tokenizers().register(
        QUERY_TOKENIZER_NAME,
        TextAnalyzer::from(KokekTokenizer::with_analyzer(
            analyzer.clone(),
            TokenizerMode::Disambiguated,
        )),
    );
    index.tokenizers().register(
        FLEXIBLE_QUERY_TOKENIZER_NAME,
        TextAnalyzer::from(KokekTokenizer::with_analyzer(
            analyzer,
            TokenizerMode::Flexible,
        )),
    );
}

/// Registers single-stage derivation-preserving stem tokenizers (`"gözlüğüm"` → `"gözlük"`) under
/// [`TOKENIZER_NAME`] and [`QUERY_TOKENIZER_NAME`], plus [`TokenizerMode::FlexibleStem`] under
/// [`FLEXIBLE_QUERY_TOKENIZER_NAME`].
pub fn register_stem(index: &Index) {
    register_stem_with(index, shared_analyzer());
}

/// Registers single-stage derivation-preserving stem tokenizers backed by a custom [`Analyzer`].
pub fn register_stem_with(index: &Index, analyzer: Analyzer) {
    let stem = TextAnalyzer::from(KokekTokenizer::with_analyzer(
        analyzer.clone(),
        TokenizerMode::Stem,
    ));
    let flexible = TextAnalyzer::from(KokekTokenizer::with_analyzer(
        analyzer,
        TokenizerMode::FlexibleStem,
    ));
    index.tokenizers().register(TOKENIZER_NAME, stem.clone());
    index.tokenizers().register(QUERY_TOKENIZER_NAME, stem);
    index
        .tokenizers()
        .register(FLEXIBLE_QUERY_TOKENIZER_NAME, flexible);
}

/// Registers two-stage (high-recall) derivation-preserving stem tokenizers:
/// [`TokenizerMode::AllStems`] under [`TOKENIZER_NAME`], [`TokenizerMode::Stem`] under
/// [`QUERY_TOKENIZER_NAME`], and [`TokenizerMode::FlexibleStem`] under
/// [`FLEXIBLE_QUERY_TOKENIZER_NAME`].
pub fn register_stem_two_stage(index: &Index) {
    register_stem_two_stage_with(index, shared_analyzer());
}

/// Registers two-stage derivation-preserving stem tokenizers backed by a custom [`Analyzer`].
pub fn register_stem_two_stage_with(index: &Index, analyzer: Analyzer) {
    index.tokenizers().register(
        TOKENIZER_NAME,
        TextAnalyzer::from(KokekTokenizer::with_analyzer(
            analyzer.clone(),
            TokenizerMode::AllStems,
        )),
    );
    index.tokenizers().register(
        QUERY_TOKENIZER_NAME,
        TextAnalyzer::from(KokekTokenizer::with_analyzer(
            analyzer.clone(),
            TokenizerMode::Stem,
        )),
    );
    index.tokenizers().register(
        FLEXIBLE_QUERY_TOKENIZER_NAME,
        TextAnalyzer::from(KokekTokenizer::with_analyzer(
            analyzer,
            TokenizerMode::FlexibleStem,
        )),
    );
}

fn copy_other_schema_tokenizers(index: &Index) -> TokenizerManager {
    let manager = TokenizerManager::default();
    for (_, entry) in index.schema().fields() {
        let name = match entry.field_type() {
            FieldType::Str(s) => s.get_indexing_options().map(|i| i.tokenizer()),
            FieldType::JsonObject(s) => s.get_text_indexing_options().map(|i| i.tokenizer()),
            _ => None,
        };
        if let Some(name) = name
            && name != TOKENIZER_NAME
            && name != QUERY_TOKENIZER_NAME
            && name != FLEXIBLE_QUERY_TOKENIZER_NAME
            && let Some(t) = index.tokenizers().get(name)
        {
            manager.register(name, t);
        }
    }
    manager
}

/// Returns an independent [`TokenizerManager`] preserving all non-`kokek` field tokenizers while
/// binding [`TOKENIZER_NAME`] and [`QUERY_TOKENIZER_NAME`] to the single-root disambiguating
/// query tokenizer.
pub fn query_manager(index: &Index) -> TokenizerManager {
    let manager = copy_other_schema_tokenizers(index);
    let strict = index
        .tokenizers()
        .get(QUERY_TOKENIZER_NAME)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::disambiguated()));
    let flexible = index
        .tokenizers()
        .get(FLEXIBLE_QUERY_TOKENIZER_NAME)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::flexible()));
    manager.register(TOKENIZER_NAME, strict.clone());
    manager.register(QUERY_TOKENIZER_NAME, strict);
    manager.register(FLEXIBLE_QUERY_TOKENIZER_NAME, flexible);
    manager
}

/// Returns an independent [`TokenizerManager`] preserving all non-`kokek` field tokenizers while
/// binding [`TOKENIZER_NAME`] to the ASCII / diacritic-tolerant ([`TokenizerMode::Flexible`])
/// query tokenizer.
pub fn query_manager_flexible(index: &Index) -> TokenizerManager {
    let manager = copy_other_schema_tokenizers(index);
    let strict = index
        .tokenizers()
        .get(QUERY_TOKENIZER_NAME)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::disambiguated()));
    let flexible = index
        .tokenizers()
        .get(FLEXIBLE_QUERY_TOKENIZER_NAME)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::flexible()));
    manager.register(TOKENIZER_NAME, flexible.clone());
    manager.register(QUERY_TOKENIZER_NAME, strict);
    manager.register(FLEXIBLE_QUERY_TOKENIZER_NAME, flexible);
    manager
}

/// Builds a [`QueryParser`] emitting a single disambiguated root per query term (works with both
/// single-stage [`register`] and two-stage [`register_two_stage`] indexes).
pub fn query_parser(index: &Index, default_fields: Vec<Field>) -> QueryParser {
    QueryParser::new(index.schema(), default_fields, query_manager(index))
}

/// Builds an ASCII / diacritic-tolerant [`QueryParser`] matching folded queries (`"isiktan"`,
/// `"kitabini"`, `"ogrencilerin"`) against both single-stage and two-stage indexes.
pub fn query_parser_flexible(index: &Index, default_fields: Vec<Field>) -> QueryParser {
    QueryParser::new(
        index.schema(),
        default_fields,
        query_manager_flexible(index),
    )
}

/// Returns an independent [`TokenizerManager`] binding [`TOKENIZER_NAME`] and
/// [`QUERY_TOKENIZER_NAME`] to the derivation-preserving [`TokenizerMode::Stem`] query tokenizer.
pub fn query_manager_stem(index: &Index) -> TokenizerManager {
    let manager = copy_other_schema_tokenizers(index);
    let stem = index
        .tokenizers()
        .get(QUERY_TOKENIZER_NAME)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::stem()));
    let flexible = index
        .tokenizers()
        .get(FLEXIBLE_QUERY_TOKENIZER_NAME)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::flexible_stem()));
    manager.register(TOKENIZER_NAME, stem.clone());
    manager.register(QUERY_TOKENIZER_NAME, stem);
    manager.register(FLEXIBLE_QUERY_TOKENIZER_NAME, flexible);
    manager
}

/// Returns an independent [`TokenizerManager`] binding [`TOKENIZER_NAME`] to the ASCII-tolerant
/// derivation-preserving [`TokenizerMode::FlexibleStem`] query tokenizer.
pub fn query_manager_stem_flexible(index: &Index) -> TokenizerManager {
    let manager = copy_other_schema_tokenizers(index);
    let stem = index
        .tokenizers()
        .get(QUERY_TOKENIZER_NAME)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::stem()));
    let flexible = index
        .tokenizers()
        .get(FLEXIBLE_QUERY_TOKENIZER_NAME)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::flexible_stem()));
    manager.register(TOKENIZER_NAME, flexible.clone());
    manager.register(QUERY_TOKENIZER_NAME, stem);
    manager.register(FLEXIBLE_QUERY_TOKENIZER_NAME, flexible);
    manager
}

/// Builds a [`QueryParser`] for derivation-preserving stem indexes ([`register_stem`] /
/// [`register_stem_two_stage`]).
pub fn query_parser_stem(index: &Index, default_fields: Vec<Field>) -> QueryParser {
    QueryParser::new(index.schema(), default_fields, query_manager_stem(index))
}

/// Builds an ASCII-tolerant [`QueryParser`] for derivation-preserving stem indexes (`"gozlugum"`,
/// `"bakanligin"`).
pub fn query_parser_stem_flexible(index: &Index, default_fields: Vec<Field>) -> QueryParser {
    QueryParser::new(
        index.schema(),
        default_fields,
        query_manager_stem_flexible(index),
    )
}

impl KokekTokenizer {
    /// Constructs a tokenizer backed by an explicit [`Analyzer`] and [`TokenizerMode`].
    pub fn with_analyzer(analyzer: Analyzer, mode: TokenizerMode) -> Self {
        Self {
            analyzer,
            mode,
            tokens: Vec::new(),
        }
    }

    /// Default tokenizer producing one context-disambiguated deep dictionary root per word.
    pub fn disambiguated() -> Self {
        Self::with_analyzer(shared_analyzer(), TokenizerMode::Disambiguated)
    }

    /// ASCII / diacritic-tolerant query tokenizer producing one disambiguated root per word.
    pub fn flexible() -> Self {
        Self::with_analyzer(shared_analyzer(), TokenizerMode::Flexible)
    }

    /// High-recall indexing tokenizer emitting all candidate roots at the same position.
    pub fn all_roots() -> Self {
        Self::with_analyzer(shared_analyzer(), TokenizerMode::AllRoots)
    }

    /// Tokenizer producing one context-disambiguated derivation-preserving stem per word.
    pub fn stem() -> Self {
        Self::with_analyzer(shared_analyzer(), TokenizerMode::Stem)
    }

    /// ASCII / diacritic-tolerant tokenizer producing one derivation-preserving stem per word.
    pub fn flexible_stem() -> Self {
        Self::with_analyzer(shared_analyzer(), TokenizerMode::FlexibleStem)
    }

    /// High-recall indexing tokenizer emitting all candidate derivation-preserving stems at the
    /// same position.
    pub fn all_stems() -> Self {
        Self::with_analyzer(shared_analyzer(), TokenizerMode::AllStems)
    }

    /// Returns the active [`TokenizerMode`].
    #[inline]
    pub fn mode(&self) -> TokenizerMode {
        self.mode
    }

    /// Returns a reference to the underlying [`Analyzer`].
    #[inline]
    pub fn analyzer(&self) -> &Analyzer {
        &self.analyzer
    }

    /// Returns all unique candidate roots for `word`, falling back to [`fallback_roots`] when
    /// unanalyzable.
    pub fn terms(&self, word: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for a in self.analyzer.analyze_with_mode(word, AnalysisMode::Strict) {
            if !out.contains(&a.root) {
                out.push(a.root);
            }
        }
        if out.is_empty() {
            return fallback_roots(word);
        }
        out
    }

    /// Returns all unique derivation-preserving stems for `word`, falling back to
    /// [`fallback_roots`] when unanalyzable.
    pub fn stems(&self, word: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for a in self.analyzer.analyze_with_mode(word, AnalysisMode::Strict) {
            let s = a.stem();
            if !out.contains(&s) {
                out.push(s);
            }
        }
        if out.is_empty() {
            return fallback_roots(word);
        }
        out
    }

    /// Returns the selected strict deep dictionary root for a single word, or [`fallback_root`].
    pub fn selected_term(&self, word: &str) -> String {
        self.analyzer.with_mode(AnalysisMode::Strict).root(word)
    }

    /// Returns the selected ASCII-tolerant deep dictionary root for a single word, or
    /// [`fallback_root`].
    pub fn flexible_term(&self, word: &str) -> String {
        self.analyzer.with_mode(AnalysisMode::Flexible).root(word)
    }

    /// Returns the selected strict derivation-preserving stem for a single word, or
    /// [`fallback_root`].
    pub fn selected_stem(&self, word: &str) -> String {
        self.analyzer.with_mode(AnalysisMode::Strict).stem(word)
    }

    /// Returns the selected ASCII-tolerant derivation-preserving stem for a single word, or
    /// [`fallback_root`].
    pub fn flexible_selected_stem(&self, word: &str) -> String {
        self.analyzer.with_mode(AnalysisMode::Flexible).stem(word)
    }
}

#[inline]
fn is_searchable(kind: SpanKind) -> bool {
    matches!(kind, SpanKind::Word | SpanKind::Number)
}

impl Tokenizer for KokekTokenizer {
    type TokenStream<'a> = KokekTokenStream<'a>;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> KokekTokenStream<'a> {
        self.tokens.clear();
        match self.mode {
            TokenizerMode::Disambiguated
            | TokenizerMode::Flexible
            | TokenizerMode::Stem
            | TokenizerMode::FlexibleStem => {
                let analysis_mode = match self.mode {
                    TokenizerMode::Flexible | TokenizerMode::FlexibleStem => AnalysisMode::Flexible,
                    _ => AnalysisMode::Strict,
                };
                let stem_mode =
                    matches!(self.mode, TokenizerMode::Stem | TokenizerMode::FlexibleStem);
                let analyzer = self.analyzer.with_mode(analysis_mode);
                let stream = sentence_spans(text).into_iter().flat_map(|(_, spans)| {
                    let surfaces: Vec<&str> = spans.iter().map(|s| s.text).collect();
                    let chosen = analyzer.disambiguate(&surfaces);
                    spans
                        .into_iter()
                        .zip(chosen)
                        .filter(|(s, _)| is_searchable(s.kind))
                        .map(move |(span, analysis)| {
                            (
                                span.start,
                                span.end,
                                analysis.map_or_else(
                                    || fallback_root(span.text),
                                    |a| if stem_mode { a.stem() } else { a.root },
                                ),
                            )
                        })
                });
                for (position, (start, end, term)) in stream.enumerate() {
                    self.tokens.push(Token {
                        offset_from: start,
                        offset_to: end,
                        position,
                        text: term,
                        position_length: 1,
                    });
                }
            }
            TokenizerMode::AllRoots | TokenizerMode::AllStems => {
                let stem_mode = self.mode == TokenizerMode::AllStems;
                for (position, span) in tokenize(text)
                    .into_iter()
                    .filter(|s| is_searchable(s.kind))
                    .enumerate()
                {
                    let terms = if stem_mode {
                        self.stems(span.text)
                    } else {
                        self.terms(span.text)
                    };
                    for term in terms {
                        self.tokens.push(Token {
                            offset_from: span.start,
                            offset_to: span.end,
                            position,
                            text: term,
                            position_length: 1,
                        });
                    }
                }
            }
        }
        KokekTokenStream {
            tokens: &mut self.tokens,
            index: None,
        }
    }
}

/// Zero-copy [`TokenStream`] iterator returned by [`KokekTokenizer::token_stream`].
pub struct KokekTokenStream<'a> {
    tokens: &'a mut Vec<Token>,
    index: Option<usize>,
}

impl TokenStream for KokekTokenStream<'_> {
    fn advance(&mut self) -> bool {
        let next = self.index.map_or(0, |i| i + 1);
        self.index = Some(next);
        next < self.tokens.len()
    }

    fn token(&self) -> &Token {
        &self.tokens[self.index.unwrap_or(0)]
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.tokens[self.index.unwrap_or(0)]
    }
}

/// Zero-overhead Turkish compatibility aliases for v0.1–v0.2 callers (`kokek_tantivy::tr::*`).
pub mod tr {
    use std::sync::Arc;

    use kokek::Analyzer;
    use tantivy::Index;
    use tantivy::query::QueryParser;
    use tantivy::schema::Field;
    use tantivy::tokenizer::TokenizerManager;

    pub use crate::{
        FLEXIBLE_QUERY_TOKENIZER_NAME as ESNEK_SORGU_AD, KokekTokenStream as KokekAkis,
        KokekTokenizer, QUERY_TOKENIZER_NAME as SORGU_AD, TOKENIZER_NAME as AD, TokenizerMode,
        query_manager as sorgu_yoneticisi, query_manager_flexible as sorgu_yoneticisi_esnek,
        query_manager_stem as sorgu_yoneticisi_govde,
        query_manager_stem_flexible as sorgu_yoneticisi_govde_esnek,
        query_parser as sorgu_ayristirici, query_parser_flexible as sorgu_ayristirici_esnek,
        query_parser_stem as sorgu_ayristirici_govde,
        query_parser_stem_flexible as sorgu_ayristirici_govde_esnek, register as kaydet,
        register_stem as kaydet_govde, register_stem_two_stage as kaydet_govde_iki_asamali,
        register_two_stage as kaydet_iki_asamali,
    };

    /// Turkish compatibility mirror of [`TokenizerMode`].
    #[repr(u8)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub enum Kip {
        #[default]
        Secimli,
        Esnek,
        TumKokler,
        Govde,
        EsnekGovde,
        TumGovdeler,
    }

    impl From<Kip> for TokenizerMode {
        #[inline]
        fn from(kip: Kip) -> Self {
            match kip {
                Kip::Secimli => Self::Disambiguated,
                Kip::Esnek => Self::Flexible,
                Kip::TumKokler => Self::AllRoots,
                Kip::Govde => Self::Stem,
                Kip::EsnekGovde => Self::FlexibleStem,
                Kip::TumGovdeler => Self::AllStems,
            }
        }
    }

    impl From<TokenizerMode> for Kip {
        #[inline]
        fn from(mode: TokenizerMode) -> Self {
            match mode {
                TokenizerMode::Disambiguated => Self::Secimli,
                TokenizerMode::Flexible => Self::Esnek,
                TokenizerMode::AllRoots => Self::TumKokler,
                TokenizerMode::Stem => Self::Govde,
                TokenizerMode::FlexibleStem => Self::EsnekGovde,
                TokenizerMode::AllStems => Self::TumGovdeler,
            }
        }
    }

    /// Registers single-stage disambiguated tokenizers with a shared `Arc<Analyzer>`.
    pub fn kaydet_ile(index: &Index, cozumleyici: Arc<Analyzer>) {
        crate::register_with(index, (*cozumleyici).clone());
    }

    /// Registers two-stage root tokenizers with a shared `Arc<Analyzer>`.
    pub fn kaydet_iki_asamali_ile(index: &Index, cozumleyici: Arc<Analyzer>) {
        crate::register_two_stage_with(index, (*cozumleyici).clone());
    }

    /// Registers single-stage stem tokenizers with a shared `Arc<Analyzer>`.
    pub fn kaydet_govde_ile(index: &Index, cozumleyici: Arc<Analyzer>) {
        crate::register_stem_with(index, (*cozumleyici).clone());
    }

    /// Registers two-stage stem tokenizers with a shared `Arc<Analyzer>`.
    pub fn kaydet_govde_iki_asamali_ile(index: &Index, cozumleyici: Arc<Analyzer>) {
        crate::register_stem_two_stage_with(index, (*cozumleyici).clone());
    }

    /// Turkish method compatibility extension trait for [`KokekTokenizer`].
    pub trait KokekTokenizerTrExt: Sized {
        fn cozumleyici_ile(cozumleyici: Arc<Analyzer>, kip: Kip) -> Self;
        fn secimli() -> Self;
        fn esnek() -> Self;
        fn tum_kokler() -> Self;
        fn govde() -> Self;
        fn esnek_govde() -> Self;
        fn tum_govdeler() -> Self;
        fn kip(&self) -> Kip;
        fn terimler(&self, kelime: &str) -> Vec<String>;
        fn govdeler(&self, kelime: &str) -> Vec<String>;
        fn secilen_terim(&self, kelime: &str) -> String;
        fn esnek_terim(&self, kelime: &str) -> String;
        fn secilen_govde(&self, kelime: &str) -> String;
        fn esnek_secilen_govde(&self, kelime: &str) -> String;
    }

    impl KokekTokenizerTrExt for KokekTokenizer {
        fn cozumleyici_ile(cozumleyici: Arc<Analyzer>, kip: Kip) -> Self {
            Self::with_analyzer((*cozumleyici).clone(), kip.into())
        }

        fn secimli() -> Self {
            Self::disambiguated()
        }

        fn esnek() -> Self {
            Self::flexible()
        }

        fn tum_kokler() -> Self {
            Self::all_roots()
        }

        fn govde() -> Self {
            Self::stem()
        }

        fn esnek_govde() -> Self {
            Self::flexible_stem()
        }

        fn tum_govdeler() -> Self {
            Self::all_stems()
        }

        fn kip(&self) -> Kip {
            self.mode().into()
        }

        fn terimler(&self, kelime: &str) -> Vec<String> {
            self.terms(kelime)
        }

        fn govdeler(&self, kelime: &str) -> Vec<String> {
            self.stems(kelime)
        }

        fn secilen_terim(&self, kelime: &str) -> String {
            self.selected_term(kelime)
        }

        fn esnek_terim(&self, kelime: &str) -> String {
            self.flexible_term(kelime)
        }

        fn secilen_govde(&self, kelime: &str) -> String {
            self.selected_stem(kelime)
        }

        fn esnek_secilen_govde(&self, kelime: &str) -> String {
            self.flexible_selected_stem(kelime)
        }
    }

    #[allow(dead_code)]
    fn _assert_tr_signatures(index: &Index, fields: Vec<Field>) -> (TokenizerManager, QueryParser) {
        (sorgu_yoneticisi(index), sorgu_ayristirici(index, fields))
    }
}

// Deprecated root-level Turkish compatibility aliases (hidden from primary English rustdoc;
// import from `kokek_tantivy::tr::*` or migrate to the English primary API).

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::TOKENIZER_NAME` or `kokek_tantivy::tr::AD`"
)]
pub const AD: &str = TOKENIZER_NAME;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::QUERY_TOKENIZER_NAME` or `kokek_tantivy::tr::SORGU_AD`"
)]
pub const SORGU_AD: &str = QUERY_TOKENIZER_NAME;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::FLEXIBLE_QUERY_TOKENIZER_NAME` or `kokek_tantivy::tr::ESNEK_SORGU_AD`"
)]
pub const ESNEK_SORGU_AD: &str = FLEXIBLE_QUERY_TOKENIZER_NAME;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::TokenizerMode` or `kokek_tantivy::tr::Kip`"
)]
pub type Kip = tr::Kip;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::KokekTokenStream` or `kokek_tantivy::tr::KokekAkis`"
)]
pub type KokekAkis<'a> = KokekTokenStream<'a>;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::register` or `kokek_tantivy::tr::kaydet`"
)]
pub use tr::kaydet;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::register_with` or `kokek_tantivy::tr::kaydet_ile`"
)]
pub use tr::kaydet_ile;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::register_two_stage` or `kokek_tantivy::tr::kaydet_iki_asamali`"
)]
pub use tr::kaydet_iki_asamali;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::register_two_stage_with` or `kokek_tantivy::tr::kaydet_iki_asamali_ile`"
)]
pub use tr::kaydet_iki_asamali_ile;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::register_stem` or `kokek_tantivy::tr::kaydet_govde`"
)]
pub use tr::kaydet_govde;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::register_stem_with` or `kokek_tantivy::tr::kaydet_govde_ile`"
)]
pub use tr::kaydet_govde_ile;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::register_stem_two_stage` or `kokek_tantivy::tr::kaydet_govde_iki_asamali`"
)]
pub use tr::kaydet_govde_iki_asamali;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::register_stem_two_stage_with` or `kokek_tantivy::tr::kaydet_govde_iki_asamali_ile`"
)]
pub use tr::kaydet_govde_iki_asamali_ile;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::query_manager` or `kokek_tantivy::tr::sorgu_yoneticisi`"
)]
pub use tr::sorgu_yoneticisi;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::query_manager_flexible` or `kokek_tantivy::tr::sorgu_yoneticisi_esnek`"
)]
pub use tr::sorgu_yoneticisi_esnek;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::query_manager_stem` or `kokek_tantivy::tr::sorgu_yoneticisi_govde`"
)]
pub use tr::sorgu_yoneticisi_govde;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::query_manager_stem_flexible` or `kokek_tantivy::tr::sorgu_yoneticisi_govde_esnek`"
)]
pub use tr::sorgu_yoneticisi_govde_esnek;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::query_parser` or `kokek_tantivy::tr::sorgu_ayristirici`"
)]
pub use tr::sorgu_ayristirici;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::query_parser_flexible` or `kokek_tantivy::tr::sorgu_ayristirici_esnek`"
)]
pub use tr::sorgu_ayristirici_esnek;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::query_parser_stem` or `kokek_tantivy::tr::sorgu_ayristirici_govde`"
)]
pub use tr::sorgu_ayristirici_govde;

#[doc(hidden)]
#[deprecated(
    since = "0.3.0",
    note = "use `kokek_tantivy::query_parser_stem_flexible` or `kokek_tantivy::tr::sorgu_ayristirici_govde_esnek`"
)]
pub use tr::sorgu_ayristirici_govde_esnek;

// Deprecated inherent Turkish methods on `KokekTokenizer` (hidden from primary English rustdoc).
impl KokekTokenizer {
    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::with_analyzer` or `tr::KokekTokenizerTrExt::cozumleyici_ile`"
    )]
    pub fn cozumleyici_ile(cozumleyici: Arc<Analyzer>, kip: tr::Kip) -> Self {
        Self::with_analyzer((*cozumleyici).clone(), kip.into())
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::disambiguated` or `tr::KokekTokenizerTrExt::secimli`"
    )]
    pub fn secimli() -> Self {
        Self::disambiguated()
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::flexible` or `tr::KokekTokenizerTrExt::esnek`"
    )]
    pub fn esnek() -> Self {
        Self::flexible()
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::all_roots` or `tr::KokekTokenizerTrExt::tum_kokler`"
    )]
    pub fn tum_kokler() -> Self {
        Self::all_roots()
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::stem` or `tr::KokekTokenizerTrExt::govde`"
    )]
    pub fn govde() -> Self {
        Self::stem()
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::flexible_stem` or `tr::KokekTokenizerTrExt::esnek_govde`"
    )]
    pub fn esnek_govde() -> Self {
        Self::flexible_stem()
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::all_stems` or `tr::KokekTokenizerTrExt::tum_govdeler`"
    )]
    pub fn tum_govdeler() -> Self {
        Self::all_stems()
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::mode` or `tr::KokekTokenizerTrExt::kip`"
    )]
    pub fn kip(&self) -> tr::Kip {
        self.mode.into()
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::terms` or `tr::KokekTokenizerTrExt::terimler`"
    )]
    pub fn terimler(&self, kelime: &str) -> Vec<String> {
        self.terms(kelime)
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::stems` or `tr::KokekTokenizerTrExt::govdeler`"
    )]
    pub fn govdeler(&self, kelime: &str) -> Vec<String> {
        self.stems(kelime)
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::selected_term` or `tr::KokekTokenizerTrExt::secilen_terim`"
    )]
    pub fn secilen_terim(&self, kelime: &str) -> String {
        self.selected_term(kelime)
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::flexible_term` or `tr::KokekTokenizerTrExt::esnek_terim`"
    )]
    pub fn esnek_terim(&self, kelime: &str) -> String {
        self.flexible_term(kelime)
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::selected_stem` or `tr::KokekTokenizerTrExt::secilen_govde`"
    )]
    pub fn secilen_govde(&self, kelime: &str) -> String {
        self.selected_stem(kelime)
    }

    #[doc(hidden)]
    #[deprecated(
        since = "0.3.0",
        note = "use `KokekTokenizer::flexible_selected_stem` or `tr::KokekTokenizerTrExt::esnek_secilen_govde`"
    )]
    pub fn esnek_secilen_govde(&self, kelime: &str) -> String {
        self.flexible_selected_stem(kelime)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use tantivy::collector::DocSetCollector;
    use tantivy::schema::{
        IndexRecordOption, STORED, Schema, TextFieldIndexing, TextOptions, Value,
    };
    use tantivy::{TantivyDocument, doc};

    use super::*;

    fn stream_tokens(mut tok: KokekTokenizer, text: &str) -> Vec<Token> {
        let mut s = tok.token_stream(text);
        let mut out = Vec::new();
        while s.advance() {
            out.push(s.token().clone());
        }
        out
    }

    fn doc_ids(index: &Index, parser: &QueryParser, query: &str) -> tantivy::Result<Vec<u64>> {
        let reader = index.reader()?;
        let searcher = reader.searcher();
        let id_field = index.schema().get_field("no")?;
        let q = parser.parse_query(query).expect("query should parse");
        let mut hits: Vec<u64> = searcher
            .search(&q, &DocSetCollector)?
            .into_iter()
            .map(|addr| {
                let d: TantivyDocument = searcher.doc(addr).expect("doc should load");
                d.get_first(id_field)
                    .and_then(|v| v.as_u64())
                    .expect("no field")
            })
            .collect();
        hits.sort_unstable();
        Ok(hits)
    }

    fn sample_index(
        docs: &[&str],
        mode: TokenizerMode,
        record_option: IndexRecordOption,
    ) -> tantivy::Result<(Index, Field)> {
        let mut sb = Schema::builder();
        let opts = TextOptions::default().set_stored().set_indexing_options(
            TextFieldIndexing::default()
                .set_tokenizer(TOKENIZER_NAME)
                .set_index_option(record_option),
        );
        let text_field = sb.add_text_field("metin", opts);
        let no_field = sb.add_u64_field("no", STORED);
        let index = Index::create_in_ram(sb.build());
        match mode {
            TokenizerMode::Disambiguated | TokenizerMode::Flexible => register(&index),
            TokenizerMode::AllRoots => register_two_stage(&index),
            TokenizerMode::Stem | TokenizerMode::FlexibleStem => register_stem(&index),
            TokenizerMode::AllStems => register_stem_two_stage(&index),
        }
        let mut writer = index.writer_with_num_threads(1, 15_000_000)?;
        for (i, d) in docs.iter().enumerate() {
            writer.add_document(doc!(text_field => *d, no_field => i as u64))?;
        }
        writer.commit()?;
        Ok((index, text_field))
    }

    #[test]
    fn all_roots_same_position() {
        let v: Vec<(String, usize)> = stream_tokens(
            KokekTokenizer::all_roots(),
            "Kitaplarımızdan, Ankara'ya; balıkçı bal.",
        )
        .into_iter()
        .map(|t| (t.text, t.position))
        .collect();
        assert!(v.contains(&("kitap".into(), 0)), "{v:?}");
        assert!(v.contains(&("ankara".into(), 1)), "{v:?}");
        assert!(v.iter().any(|(t, p)| t == "balık" && *p == 2), "{v:?}");
        assert!(v.contains(&("bal".into(), 3)), "{v:?}");
        assert!(!v.iter().any(|(t, p)| t == "bal" && *p == 2), "{v:?}");
    }

    #[test]
    fn tokenization_and_byte_offsets() {
        let text =
            "  \"Doğadan\" ilham aldı! 1923'te, 3,5 kg ve 5. madde; e-posta ile Ankara'ya...  ";
        let expected = [
            "Doğadan",
            "ilham",
            "aldı",
            "1923'te",
            "3,5",
            "kg",
            "ve",
            "5.",
            "madde",
            "e-posta",
            "ile",
            "Ankara'ya",
        ];

        for tok in [KokekTokenizer::disambiguated(), KokekTokenizer::flexible()] {
            let tokens = stream_tokens(tok, text);
            let surfaces: Vec<&str> = tokens
                .iter()
                .map(|t| &text[t.offset_from..t.offset_to])
                .collect();
            assert_eq!(surfaces, expected);
            for (expected_pos, t) in tokens.iter().enumerate() {
                assert_eq!(t.position, expected_pos);
            }
        }

        let all = stream_tokens(KokekTokenizer::all_roots(), text);
        for tok in &all {
            assert_eq!(
                &text[tok.offset_from..tok.offset_to],
                expected[tok.position]
            );
        }
        assert_eq!(all.last().map(|t| t.position), Some(expected.len() - 1));
    }

    #[test]
    fn unknown_word_fallback() {
        let t = KokekTokenizer::default();
        assert_eq!(t.mode(), TokenizerMode::Disambiguated);
        assert_eq!(t.terms("Qwrtz'xyz"), ["qwrtz"]);
        assert_eq!(t.selected_term("Qwrtz'xyz"), "qwrtz");
    }

    #[test]
    fn disambiguated_mode_search_and_phrases() -> tantivy::Result<()> {
        let docs = [
            "Doğadan ilham aldı.",
            "Sabah güneş erkenden doğdu.",
            "Başkan konuştu.",
            "Bakanlık açıklama yaptı.",
            "Camdan dışarı baktı.",
            "Cumhuriyet 1923'te kuruldu.",
            "Kitapları okuyamadım.",
            "Devlet bakanlığı yeni genelge yayımladı.",
            "Bakanlığı devlet denetledi.",
            "Yeni e-postalar kutuya düştü.",
            "Yarışmanın 5.'si ödül aldı.",
        ];
        let (index, field) = sample_index(
            &docs,
            TokenizerMode::Disambiguated,
            IndexRecordOption::WithFreqsAndPositions,
        )?;
        let parser = QueryParser::for_index(&index, vec![field]);

        assert_eq!(doc_ids(&index, &parser, "doğa")?, vec![0]);
        assert_eq!(doc_ids(&index, &parser, "Doğadan")?, vec![0]);
        assert_eq!(doc_ids(&index, &parser, "başkanlık")?, vec![2]);
        assert_eq!(doc_ids(&index, &parser, "bakanlığın")?, vec![3, 7, 8]);
        assert_eq!(doc_ids(&index, &parser, "bakmak")?, vec![4]);
        assert_eq!(doc_ids(&index, &parser, "1923")?, vec![5]);
        assert_eq!(doc_ids(&index, &parser, "kitap")?, vec![6]);
        assert_eq!(doc_ids(&index, &parser, "kitabını")?, vec![6]);
        assert_eq!(doc_ids(&index, &parser, "okumak")?, vec![6]);
        assert_eq!(doc_ids(&index, &parser, "\"devlet bakanlığı\"")?, vec![7]);
        assert_eq!(doc_ids(&index, &parser, "e-posta")?, vec![9]);
        assert_eq!(doc_ids(&index, &parser, "\"5. ödül\"")?, vec![10]);
        Ok(())
    }

    #[test]
    fn two_stage_high_recall_mode() -> tantivy::Result<()> {
        let docs = [
            "Doğadan ilham aldı.",
            "Sabah güneş erkenden doğdu.",
            "Başkan konuştu.",
            "Bakanlık açıklama yaptı.",
            "Bakan kürsüde konuştu.",
            "Camdan dışarı baktı.",
            "Cumhuriyet 1923'te kuruldu.",
            "Kitapları okuyamadım.",
            "Devlet bakanlığı yeni genelge yayımladı.",
        ];
        let (index, field) = sample_index(
            &docs,
            TokenizerMode::AllRoots,
            IndexRecordOption::WithFreqsAndPositions,
        )?;
        let parser = query_parser(&index, vec![field]);

        assert_eq!(doc_ids(&index, &parser, "doğa")?, vec![0]);
        assert_eq!(doc_ids(&index, &parser, "başkanlık")?, vec![2]);
        assert_eq!(doc_ids(&index, &parser, "bakanlığın")?, vec![3, 8]);
        assert_eq!(doc_ids(&index, &parser, "bakan")?, vec![3, 4, 8]);
        assert_eq!(doc_ids(&index, &parser, "1923")?, vec![6]);
        assert_eq!(doc_ids(&index, &parser, "kitap")?, vec![7]);
        assert_eq!(doc_ids(&index, &parser, "\"devlet bakanlığı\"")?, vec![8]);
        Ok(())
    }

    #[test]
    fn flexible_ascii_query_matches_single_and_two_stage_indexes() -> tantivy::Result<()> {
        let docs = [
            "Parlak ışıktan gözlerimiz kamaştı.",
            "Gönlümüzden geçen dilek gerçek oldu.",
            "Okuldaki öğrenciler sınava girdi.",
            "Yeni şirketine dün başladı.",
            "Çocuk kitabını okuyamadı.",
            "Bakanlık dün yeni açıklama yaptı.",
        ];

        for mode in [TokenizerMode::Disambiguated, TokenizerMode::AllRoots] {
            let (index, field) =
                sample_index(&docs, mode, IndexRecordOption::WithFreqsAndPositions)?;
            let parser = query_parser_flexible(&index, vec![field]);

            assert_eq!(doc_ids(&index, &parser, "isiktan")?, vec![0]);
            assert_eq!(doc_ids(&index, &parser, "gonlumuzden")?, vec![1]);
            assert_eq!(doc_ids(&index, &parser, "ogrencilerin")?, vec![2]);
            assert_eq!(doc_ids(&index, &parser, "sirketine")?, vec![3]);
            assert_eq!(doc_ids(&index, &parser, "kitabini")?, vec![4]);
            assert_eq!(doc_ids(&index, &parser, "okuyamadim")?, vec![4]);
            assert_eq!(
                doc_ids(&index, &parser, "\"kitabini okuyamadim\"")?,
                vec![4]
            );
            assert_eq!(doc_ids(&index, &parser, "bakanligin")?, vec![5]);
            if mode == TokenizerMode::AllRoots {
                assert_eq!(doc_ids(&index, &parser, "bakan")?, vec![5]);
            }
        }
        Ok(())
    }

    #[test]
    fn custom_dictionary_and_analyzer_search() -> tantivy::Result<()> {
        let mut custom = Analyzer::new();
        let added = custom
            .add_dictionary("Trendyol [P:Prop]\nTogg [P:Prop]\nHepsipay [P:Prop]\nfintek\n")
            .expect("valid dictionary lines");
        assert_eq!(added, 3);

        let docs = [
            "Trendyol'dan sipariş verdi.",
            "Togg'un bataryası yerli üretildi.",
            "Toggun menzili uzadı.",
            "Hepsipaydan iade geldi.",
            "Finteğin büyümesi hızlandı.",
        ];

        let t = KokekTokenizer::with_analyzer(custom.clone(), TokenizerMode::Disambiguated);
        assert_eq!(t.analyzer().root_count(), custom.root_count());
        assert_eq!(t.selected_term("Trendyol'dan"), "trendyol");
        assert_eq!(t.selected_term("Togg'un"), "togg");
        assert_eq!(t.selected_term("Toggun"), "togg");
        assert_eq!(t.selected_term("Hepsipaydan"), "hepsipay");
        assert_eq!(t.selected_term("Finteğin"), "fintek");
        assert_eq!(t.flexible_term("fintegin"), "fintek");
        let stream = stream_tokens(
            KokekTokenizer::with_analyzer(custom.clone(), TokenizerMode::Disambiguated),
            "Trendyol'dan ve Togg'un",
        );
        assert_eq!(stream[0].text, "trendyol");
        assert_eq!(stream[2].text, "togg");

        for two_stage in [false, true] {
            let mut sb = Schema::builder();
            let opts = TextOptions::default().set_stored().set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer(TOKENIZER_NAME)
                    .set_index_option(IndexRecordOption::WithFreqsAndPositions),
            );
            let text_field = sb.add_text_field("metin", opts);
            let no_field = sb.add_u64_field("no", STORED);
            let index = Index::create_in_ram(sb.build());
            if two_stage {
                register_two_stage_with(&index, custom.clone());
            } else {
                register_with(&index, custom.clone());
            }
            let mut writer = index.writer_with_num_threads(1, 15_000_000)?;
            for (i, d) in docs.iter().enumerate() {
                writer.add_document(doc!(text_field => *d, no_field => i as u64))?;
            }
            writer.commit()?;

            let parser = query_parser_flexible(&index, vec![text_field]);
            assert_eq!(doc_ids(&index, &parser, "trendyol")?, vec![0]);
            assert_eq!(doc_ids(&index, &parser, "togg")?, vec![1, 2]);
            assert_eq!(doc_ids(&index, &parser, "hepsipay")?, vec![3]);
            assert_eq!(doc_ids(&index, &parser, "fintek")?, vec![4]);
            assert_eq!(doc_ids(&index, &parser, "fintegin")?, vec![4]);
        }
        Ok(())
    }

    #[test]
    fn basic_schema_without_positions_never_crashes() -> tantivy::Result<()> {
        let docs = [
            "Doğadan ilham aldı.",
            "Başkan konuştu.",
            "Bakanlık açıklama yaptı.",
            "Gözlerimiz yoruldu.",
        ];

        for mode in [
            TokenizerMode::Disambiguated,
            TokenizerMode::Flexible,
            TokenizerMode::AllRoots,
            TokenizerMode::Stem,
            TokenizerMode::FlexibleStem,
            TokenizerMode::AllStems,
        ] {
            let (index, field) = sample_index(&docs, mode, IndexRecordOption::Basic)?;
            let parser = match mode {
                TokenizerMode::Disambiguated | TokenizerMode::Stem => {
                    QueryParser::for_index(&index, vec![field])
                }
                TokenizerMode::Flexible => query_parser_flexible(&index, vec![field]),
                TokenizerMode::AllRoots => query_parser(&index, vec![field]),
                TokenizerMode::FlexibleStem | TokenizerMode::AllStems => {
                    query_parser_stem_flexible(&index, vec![field])
                }
            };
            assert_eq!(doc_ids(&index, &parser, "doğa")?, vec![0]);
            if matches!(
                mode,
                TokenizerMode::Disambiguated | TokenizerMode::Flexible | TokenizerMode::AllRoots
            ) {
                assert_eq!(doc_ids(&index, &parser, "başkanlık")?, vec![1]);
            } else {
                assert_eq!(doc_ids(&index, &parser, "başkanlık")?, Vec::<u64>::new());
                assert_eq!(doc_ids(&index, &parser, "başkanlarda")?, vec![1]);
            }
            assert_eq!(doc_ids(&index, &parser, "bakanlık")?, vec![2]);
            assert_eq!(doc_ids(&index, &parser, "gözler")?, vec![3]);
            if matches!(
                mode,
                TokenizerMode::Flexible | TokenizerMode::FlexibleStem | TokenizerMode::AllStems
            ) {
                assert_eq!(doc_ids(&index, &parser, "dogadan")?, vec![0]);
                assert_eq!(doc_ids(&index, &parser, "gozlerimiz")?, vec![3]);
            }
        }
        Ok(())
    }

    #[test]
    fn query_manager_preserves_custom_field_tokenizers() -> tantivy::Result<()> {
        use tantivy::tokenizer::{LowerCaser, SimpleTokenizer};

        let mut sb = Schema::builder();
        let tr_opts = TextOptions::default().set_indexing_options(
            TextFieldIndexing::default()
                .set_tokenizer(TOKENIZER_NAME)
                .set_index_option(IndexRecordOption::WithFreqsAndPositions),
        );
        let custom_opts = TextOptions::default().set_indexing_options(
            TextFieldIndexing::default()
                .set_tokenizer("custom_simple")
                .set_index_option(IndexRecordOption::WithFreqsAndPositions),
        );
        let tr = sb.add_text_field("tr", tr_opts);
        let custom = sb.add_text_field("custom", custom_opts);
        let no = sb.add_u64_field("no", STORED);
        let index = Index::create_in_ram(sb.build());
        index.tokenizers().register(
            "custom_simple",
            TextAnalyzer::builder(SimpleTokenizer::default())
                .filter(LowerCaser)
                .build(),
        );
        register_two_stage(&index);

        let mut writer = index.writer_with_num_threads(1, 15_000_000)?;
        writer.add_document(doc!(tr => "Doğadan ilham aldı.", custom => "Merkez-1", no => 1u64))?;
        writer.commit()?;

        let parser = query_parser(&index, vec![tr, custom]);
        assert_eq!(doc_ids(&index, &parser, "doğa")?, vec![1]);
        assert_eq!(doc_ids(&index, &parser, "custom:merkez")?, vec![1]);
        Ok(())
    }

    #[test]
    fn oov_fallback_roots_and_clean_tech_terms() -> tantivy::Result<()> {
        let strict = KokekTokenizer::disambiguated();
        let flex = KokekTokenizer::flexible();
        let all = KokekTokenizer::all_roots();

        for (input, expected) in [
            ("Dockerdan", "docker"),
            ("podcastleri", "podcast"),
            ("finteklerin", "fintek"),
        ] {
            assert_eq!(strict.selected_term(input), expected, "{input}");
            assert_eq!(flex.flexible_term(input), expected, "{input}");
        }

        for bare in ["claude", "vscode", "sqlite", "kotlin"] {
            assert_eq!(strict.selected_term(bare), bare, "{bare}");
            assert_eq!(flex.flexible_term(bare), bare, "{bare}");
            assert_eq!(all.terms(bare)[0], bare, "{bare}");
        }

        // 2026 KKL2 includes TOGG as an abbreviation (`TOGG [Pr:tog; P:Abbrv]`).
        assert_eq!(all.terms("Toggun"), vec!["togg".to_string()]);

        let groq_terms = all.terms("Groqun");
        assert!(groq_terms.contains(&"groqun".to_string()), "{groq_terms:?}");
        assert!(groq_terms.contains(&"groq".to_string()), "{groq_terms:?}");

        let kotlin_terms = all.terms("Kotlinde");
        assert!(
            kotlin_terms.contains(&"kotlinde".to_string()),
            "{kotlin_terms:?}"
        );
        assert!(
            kotlin_terms.contains(&"kotlin".to_string()),
            "{kotlin_terms:?}"
        );

        let stream = stream_tokens(KokekTokenizer::all_roots(), "Groqun Kotlinde");
        assert!(stream.iter().any(|t| t.text == "groq" && t.position == 0));
        assert!(stream.iter().any(|t| t.text == "groqun" && t.position == 0));
        assert!(stream.iter().any(|t| t.text == "kotlin" && t.position == 1));
        assert!(
            stream
                .iter()
                .any(|t| t.text == "kotlinde" && t.position == 1)
        );

        let docs = [
            "Dockerdan konteyner imajı indirdik.",
            "Sabah yürüyüşünde podcastleri dinledik.",
            "Yerli finteklerin büyümesi hızlandı.",
            "Toggun menzili uzadı.",
            "Kotlinde mikroservis yazdık.",
            "Claude, vscode ve sqlite kuruldu.",
        ];

        let (strict_idx, strict_field) = sample_index(
            &docs,
            TokenizerMode::Disambiguated,
            IndexRecordOption::WithFreqsAndPositions,
        )?;
        let strict_flex = query_parser_flexible(&strict_idx, vec![strict_field]);
        assert_eq!(doc_ids(&strict_idx, &strict_flex, "docker")?, vec![0]);
        assert_eq!(doc_ids(&strict_idx, &strict_flex, "podcast")?, vec![1]);
        assert_eq!(doc_ids(&strict_idx, &strict_flex, "fintek")?, vec![2]);
        assert_eq!(doc_ids(&strict_idx, &strict_flex, "claude")?, vec![5]);
        assert_eq!(doc_ids(&strict_idx, &strict_flex, "vscode")?, vec![5]);
        assert_eq!(doc_ids(&strict_idx, &strict_flex, "sqlite")?, vec![5]);

        let (all_idx, all_field) = sample_index(
            &docs,
            TokenizerMode::AllRoots,
            IndexRecordOption::WithFreqsAndPositions,
        )?;
        let all_flex = query_parser_flexible(&all_idx, vec![all_field]);
        assert_eq!(doc_ids(&all_idx, &all_flex, "docker")?, vec![0]);
        assert_eq!(doc_ids(&all_idx, &all_flex, "podcast")?, vec![1]);
        assert_eq!(doc_ids(&all_idx, &all_flex, "fintek")?, vec![2]);
        assert_eq!(doc_ids(&all_idx, &all_flex, "togg")?, vec![3]);
        assert_eq!(doc_ids(&all_idx, &all_flex, "kotlin")?, vec![4]);
        assert_eq!(doc_ids(&all_idx, &all_flex, "claude")?, vec![5]);
        assert_eq!(doc_ids(&all_idx, &all_flex, "vscode")?, vec![5]);
        assert_eq!(doc_ids(&all_idx, &all_flex, "sqlite")?, vec![5]);
        Ok(())
    }

    #[test]
    fn multi_word_ascii_flexible_query_surface_context() -> tantivy::Result<()> {
        let docs = [
            "Yeni gözlük aldı.",
            "Parlak ışıktan gözlerimiz kamaştı.",
            "Okuldaki öğrenciler sınava girdi.",
        ];

        for mode in [TokenizerMode::Disambiguated, TokenizerMode::AllRoots] {
            let (index, field) =
                sample_index(&docs, mode, IndexRecordOption::WithFreqsAndPositions)?;
            let mut parser = query_parser_flexible(&index, vec![field]);
            assert_eq!(doc_ids(&index, &parser, "yeni gozluk")?, vec![0]);
            assert_eq!(doc_ids(&index, &parser, "\"yeni gozluk\"")?, vec![0]);

            parser.set_conjunction_by_default();
            assert_eq!(doc_ids(&index, &parser, "yeni gozluk")?, vec![0]);
        }
        Ok(())
    }

    #[test]
    fn derivation_preserving_stem_search_and_flexible_queries() -> tantivy::Result<()> {
        let docs = [
            "Gözlüğümü ve kulaklığımı masaya bıraktım.",
            "Parlak ışıktan gözlerimiz kamaştı.",
            "Bakanlıktan yeni açıklama yapıldı.",
            "Pencereden dışarı bakan çocuk gülümsedi.",
            "Türkiye'den okuyucularımıza teşekkürler.",
        ];

        for mode in [TokenizerMode::Stem, TokenizerMode::AllStems] {
            let (index, field) =
                sample_index(&docs, mode, IndexRecordOption::WithFreqsAndPositions)?;
            let parser = query_parser_stem(&index, vec![field]);
            let flex = query_parser_stem_flexible(&index, vec![field]);

            assert_eq!(doc_ids(&index, &parser, "gözlükler")?, vec![0]);
            assert_eq!(doc_ids(&index, &parser, "göz")?, vec![1]);
            assert_eq!(doc_ids(&index, &parser, "bakanlığın")?, vec![2]);
            assert_eq!(doc_ids(&index, &parser, "okuyucular")?, vec![4]);

            assert_eq!(doc_ids(&index, &flex, "gozlugum")?, vec![0]);
            assert_eq!(doc_ids(&index, &flex, "kulakligim")?, vec![0]);
            assert_eq!(doc_ids(&index, &flex, "bakanligin")?, vec![2]);
            assert_eq!(doc_ids(&index, &flex, "Turkiyeden")?, vec![4]);
            assert_eq!(doc_ids(&index, &flex, "turkiyeden")?, vec![4]);

            let (q, _) = flex.parse_query_lenient("Turkiye'den");
            let reader = index.reader()?;
            let searcher = reader.searcher();
            assert_eq!(searcher.search(&q, &DocSetCollector)?.len(), 1);
        }

        let tokens: Vec<String> = stream_tokens(
            KokekTokenizer::flexible_stem(),
            "Turkiye'den bakanligin gozlugum",
        )
        .into_iter()
        .map(|t| t.text)
        .collect();
        assert_eq!(tokens, vec!["türkiye", "bakanlık", "gözlük"]);

        let stem_tok = KokekTokenizer::stem();
        assert_eq!(stem_tok.selected_stem("gözlüğüm"), "gözlük");
        assert_eq!(stem_tok.flexible_selected_stem("gozlugum"), "gözlük");
        assert!(stem_tok.stems("gözlüğüm").contains(&"gözlük".to_string()));
        Ok(())
    }

    #[test]
    fn turkish_tr_module_and_deprecated_root_aliases_work() -> tantivy::Result<()> {
        use crate::tr::{self, Kip, KokekTokenizerTrExt};

        assert_eq!(tr::AD, TOKENIZER_NAME);
        assert_eq!(tr::SORGU_AD, QUERY_TOKENIZER_NAME);
        assert_eq!(tr::ESNEK_SORGU_AD, FLEXIBLE_QUERY_TOKENIZER_NAME);

        // Round-trip `Kip <-> TokenizerMode` across all 6 variants.
        for kip in [
            Kip::Secimli,
            Kip::Esnek,
            Kip::TumKokler,
            Kip::Govde,
            Kip::EsnekGovde,
            Kip::TumGovdeler,
        ] {
            let mode: TokenizerMode = kip.into();
            assert_eq!(Kip::from(mode), kip);
        }

        let shared = Arc::new(
            Analyzer::builder()
                .add_dictionary("fintek\n")
                .unwrap()
                .build()
                .unwrap(),
        );
        let tok =
            <KokekTokenizer as KokekTokenizerTrExt>::cozumleyici_ile(shared.clone(), Kip::Govde);
        assert_eq!(KokekTokenizerTrExt::kip(&tok), Kip::Govde);
        assert_eq!(
            KokekTokenizerTrExt::secilen_govde(&tok, "fintekçilikten"),
            "fintekçilik"
        );
        assert_eq!(
            KokekTokenizerTrExt::esnek_secilen_govde(&tok, "gozlugum"),
            "gözlük"
        );

        // Stem registration + query parser via `tr` module
        let mut sb = Schema::builder();
        let opts = TextOptions::default().set_indexing_options(
            TextFieldIndexing::default()
                .set_tokenizer(tr::AD)
                .set_index_option(IndexRecordOption::WithFreqsAndPositions),
        );
        let text_field = sb.add_text_field("metin", opts);
        let no_field = sb.add_u64_field("no", STORED);
        let index = Index::create_in_ram(sb.build());
        tr::kaydet_govde_iki_asamali_ile(&index, shared.clone());
        let mut writer = index.writer_with_num_threads(1, 15_000_000)?;
        writer.add_document(
            doc!(text_field => "Gözlüğümü fintekçilikten aldım.", no_field => 7u64),
        )?;
        writer.commit()?;

        let parser = tr::sorgu_ayristirici_govde_esnek(&index, vec![text_field]);
        assert_eq!(doc_ids(&index, &parser, "gozlugum")?, vec![7]);
        assert_eq!(doc_ids(&index, &parser, "fintekcilikten")?, vec![7]);

        // Legacy root deprecated aliases still compile and delegate identically.
        #[allow(deprecated)]
        {
            assert_eq!(AD, TOKENIZER_NAME);
            assert_eq!(SORGU_AD, QUERY_TOKENIZER_NAME);
            assert_eq!(ESNEK_SORGU_AD, FLEXIBLE_QUERY_TOKENIZER_NAME);
            let legacy_tok = KokekTokenizer::cozumleyici_ile(shared, Kip::Secimli);
            assert_eq!(legacy_tok.kip(), Kip::Secimli);
            assert_eq!(legacy_tok.secilen_terim("finteklerden"), "fintek");
            assert_eq!(legacy_tok.esnek_terim("fintegin"), "fintek");
            assert!(
                legacy_tok
                    .terimler("finteklerden")
                    .contains(&"fintek".to_string())
            );
            assert!(
                legacy_tok
                    .govdeler("fintekçilikten")
                    .contains(&"fintekçilik".to_string())
            );
            let _ = KokekTokenizer::secimli();
            let _ = KokekTokenizer::esnek();
            let _ = KokekTokenizer::tum_kokler();
            let _ = KokekTokenizer::govde();
            let _ = KokekTokenizer::esnek_govde();
            let _ = KokekTokenizer::tum_govdeler();
        }
        Ok(())
    }
}
