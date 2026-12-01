//! `kokek-core`: zero-dependency Turkish morphological analyzer, generator, and disambiguator.
//!
//! `kitaplarımızdan` → `kitap+lar+ımız+dan`. Lexicon and morphotactic rules are adapted from
//! Zemberek-NLP (Apache-2.0); see `NOTICE`.
//!
//! All root-level types and methods use canonical English names (`Analyzer`, `Analysis`,
//! `Morpheme`, `MorphemeId`, `Pos`, `Span`, `SpanKind`, `Token`, `UdFeats`, `UposTag`).
//! Zero-overhead Turkish compatibility aliases live in [`tr`].
#![forbid(unsafe_code)]

pub mod analyze;
pub mod automaton;
pub mod disambig;
pub mod error;
pub mod format;
pub mod generate;
pub mod lexicon;
pub mod normalize;
pub mod phonology;
pub mod tokenize;
pub mod tr;
pub mod types;
pub mod ud;

// Core English primary re-exports.
#[cfg(feature = "train-hooks")]
pub use analyze::FlexibleGuards;
pub use analyze::{
    AnalysisMode, Analyzer, AnalyzerBuilder, CacheConfig, FlexiblePolicy, ProperHeadwordInfo,
    Token, fallback_root, fallback_roots,
};
pub use automaton::{Analysis, Morpheme, MorphemeId};
pub use disambig::{QuantizedModel, QuantizedUposModel};
pub use error::{KokekError, Result};
pub use format::{
    ConlluEmptyNode, ConlluFeats, ConlluMwtSpan, ConlluSentence, ConlluToken, MwtSplitMode,
    OflazerDialect, OutputFormat,
};
pub use generate::{ApostrophePolicy, SuffixSpec};
pub use lexicon::{CompiledLexicon, OverlayLexicon};
pub use normalize::{InformalRewrite, InformalRewriteKind, SuggestBudget, Suggestion};
pub use phonology::{syllabify, syllabify_strict};
pub use tokenize::{ByteCharCursor, sentence_spans, sentences, tokenize};
pub use types::{Pos, PronounKind, Span, SpanKind, UposTag};
#[cfg(feature = "ud")]
pub use ud::Reading;
pub use ud::{UdFeats, pos_compatible};
