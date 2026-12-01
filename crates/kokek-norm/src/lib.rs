//! `kokek-norm`: zero-dependency Turkish text normalization, deasciification, and spelling model.
//!
//! Reads compact, versioned, checksummed, zero-copy `KKN1` normalization artifacts (`norm.kkn1`)
//! using 100% safe Rust (`#![forbid(unsafe_code)]`) with zero external runtime dependencies.
//!
//! All primary public types and methods use canonical English names ([`Normalizer`],
//! [`NormalizationModel`], [`DeasciifyOptions`], [`NormalizeOptions`], [`SpanOp`], [`SpanEdit`],
//! [`NormalizedSentence`], [`SpellSuggestion`]). Zero-overhead Turkish compatibility aliases live
//! in [`tr`].
#![forbid(unsafe_code)]

use std::fmt;
use std::sync::Arc;

use kokek_core::Analyzer;

pub mod char_harmony;
pub mod circumflex;
pub mod deasciify;
pub mod kkn1;
pub mod lm;
pub mod protect;
pub mod span_norm;
pub mod spell;
pub mod tr;

pub use circumflex::CircumflexPolicy;
pub use deasciify::DeasciifyOptions;
pub use kkn1::{
    CHAR_SCHEMA_HASH, CasingRole, DEASC_SCHEMA_HASH, KKN1_HEADER_LEN, KKN1_MAGIC, KKN1_VERSION,
    Kkn1Header, NORM_SCHEMA_HASH, NormalizationModel, SkeletonIter,
};
pub use lm::NormLm;
pub use span_norm::{NormalizeOptions, NormalizedSentence, SpanEdit, SpanOp};
pub use spell::SpellSuggestion;

#[derive(Clone)]
enum ModelRef {
    #[cfg(feature = "embedded-model")]
    Static(&'static NormalizationModel),
    Owned(Arc<NormalizationModel>),
}

impl ModelRef {
    #[inline]
    fn as_ref(&self) -> &NormalizationModel {
        match self {
            #[cfg(feature = "embedded-model")]
            Self::Static(m) => m,
            Self::Owned(m) => m.as_ref(),
        }
    }
}

/// High-level facade for Turkish contextual deasciification, Semi-Markov sentence normalization,
/// and LM + context-ranked spellchecking.
///
/// Cheaply `Clone + Send + Sync`; `Normalizer::new` (when `embedded-model` is enabled) attaches
/// the compile-time embedded `norm.kkn1` artifact in `O(1)` without copying model bytes, while
/// [`Normalizer::with_model`] accepts any custom or dynamically loaded [`NormalizationModel`].
#[derive(Clone)]
pub struct Normalizer<'a> {
    analyzer: &'a Analyzer,
    model: ModelRef,
}

impl fmt::Debug for Normalizer<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Normalizer")
            .field("model", self.model())
            .finish()
    }
}

impl<'a> Normalizer<'a> {
    /// Creates a [`Normalizer`] backed by the compile-time embedded `norm.kkn1` artifact in `O(1)`.
    #[cfg(feature = "embedded-model")]
    #[inline]
    pub fn new(analyzer: &'a Analyzer) -> Self {
        Self {
            analyzer,
            model: ModelRef::Static(NormalizationModel::embedded()),
        }
    }

    /// Creates a [`Normalizer`] backed by a caller-supplied [`NormalizationModel`].
    #[inline]
    pub fn with_model(analyzer: &'a Analyzer, model: Arc<NormalizationModel>) -> Self {
        Self {
            analyzer,
            model: ModelRef::Owned(model),
        }
    }

    /// Returns a reference to the active [`NormalizationModel`].
    #[inline]
    pub fn model(&self) -> &NormalizationModel {
        self.model.as_ref()
    }

    // 1. Dedicated Contextual Deasciifier

    /// Restores missing Turkish diacritics in `text` using default [`DeasciifyOptions`].
    #[inline]
    pub fn deasciify(&self, text: &str) -> String {
        self.deasciify_with(text, DeasciifyOptions::default())
    }

    /// Restores missing Turkish diacritics in `text` using explicit [`DeasciifyOptions`].
    #[inline]
    pub fn deasciify_with(&self, text: &str, opts: DeasciifyOptions) -> String {
        deasciify::deasciify_text(self.analyzer, self.model(), text, &opts)
    }

    // 2. Full Semi-Markov Span Sentence Normalizer

    /// Normalizes Turkish `text` using default [`NormalizeOptions`].
    #[inline]
    pub fn normalize(&self, text: &str) -> String {
        self.normalize_with(text, NormalizeOptions::default())
    }

    /// Normalizes Turkish `text` using explicit [`NormalizeOptions`].
    #[inline]
    pub fn normalize_with(&self, text: &str, opts: NormalizeOptions) -> String {
        span_norm::normalize_text(self.analyzer, self.model(), text, &opts)
    }

    /// Normalizes Turkish `text` and returns both the rewritten text and exact byte-offset
    /// non-identity [`SpanEdit`]s.
    #[inline]
    pub fn normalize_detailed(&self, text: &str, opts: NormalizeOptions) -> NormalizedSentence {
        span_norm::normalize_detailed(self.analyzer, self.model(), text, &opts)
    }

    // 3. LM + Context-Ranked Spellchecker

    /// Returns `true` if `word` is an orthographically valid Turkish word, proper noun, brand, or
    /// foreign-keep token.
    #[inline]
    pub fn check_spelling(&self, word: &str) -> bool {
        spell::check_spelling(self.analyzer, self.model(), word)
    }

    /// Returns up to `max_results` LM-ranked spelling suggestions for an isolated `word`.
    #[inline]
    pub fn suggest(&self, word: &str, max_results: usize) -> Vec<SpellSuggestion> {
        spell::suggest(self.analyzer, self.model(), word, max_results)
    }

    /// Returns up to `max_results` LM + context-ranked spelling suggestions for `words[index]`.
    #[inline]
    pub fn suggest_in_context(
        &self,
        words: &[&str],
        index: usize,
        max_results: usize,
    ) -> Vec<SpellSuggestion> {
        spell::suggest_in_context(self.analyzer, self.model(), words, index, max_results)
    }
}

const _: fn() = || {
    fn assert_clone_send_sync<T: Clone + Send + Sync>() {}
    assert_clone_send_sync::<Normalizer<'_>>();
};
