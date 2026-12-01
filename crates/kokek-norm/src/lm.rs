//! Zero-allocation language-model facade (`NormLm`) over `KKN1` sections `S0`, `S1`, and `S3`.

use crate::kkn1::{CasingRole, NormalizationModel};

/// Lightweight borrowed language-model view over a [`NormalizationModel`].
#[derive(Clone, Copy, Debug)]
pub struct NormLm<'a> {
    model: &'a NormalizationModel,
}

impl<'a> NormLm<'a> {
    /// Creates a new [`NormLm`] view backed by `model`.
    #[inline]
    pub const fn new(model: &'a NormalizationModel) -> Self {
        Self { model }
    }

    /// Returns the underlying [`NormalizationModel`].
    #[inline]
    pub const fn model(&self) -> &'a NormalizationModel {
        self.model
    }

    /// Returns `(logp, CasingRole)` for `lower_word` if present in `S0`.
    #[inline]
    pub fn unigram(&self, lower_word: &str) -> Option<(f32, CasingRole)> {
        self.model.unigram(lower_word)
    }

    /// Returns the unigram log-probability of `lower_word`, backing off to
    /// [`crate::kkn1::Kkn1Header::uni_logp_min`] for out-of-vocabulary tokens.
    #[inline]
    pub fn unigram_logp(&self, lower_word: &str) -> f32 {
        match self.model.unigram(lower_word) {
            Some((lp, _)) => lp,
            None => self.model.header().uni_logp_min,
        }
    }

    /// Returns the [`CasingRole`] metadata for `lower_word`, if known in `S0`.
    #[inline]
    pub fn casing_role(&self, lower_word: &str) -> Option<CasingRole> {
        self.model.unigram(lower_word).map(|(_, role)| role)
    }

    /// Returns `true` if `lower_word` appears in the `S0` unigram table.
    #[inline]
    pub fn is_known_word(&self, lower_word: &str) -> bool {
        self.model.unigram(lower_word).is_some()
    }

    /// Returns `true` if `lower_word` is marked with [`CasingRole::FLAG_STOPWORD`] in `S0`.
    #[inline]
    pub fn is_stopword(&self, lower_word: &str) -> bool {
        self.casing_role(lower_word)
            .is_some_and(CasingRole::is_stopword)
    }

    /// Returns `true` if `lower_ascii` is listed in `S3` foreign-keep or tagged
    /// [`CasingRole::FLAG_FOREIGN_KEEP`] in `S0`.
    #[inline]
    pub fn is_foreign_keep(&self, lower_ascii: &str) -> bool {
        self.model.is_foreign_keep(lower_ascii)
            || self
                .casing_role(lower_ascii)
                .is_some_and(CasingRole::is_foreign_keep)
    }

    /// Returns the canonical mixed-case brand/acronym form for `lower` from `S3`.
    #[inline]
    pub fn canonical_brand(&self, lower: &str) -> Option<&'a str> {
        self.model.canonical_brand(lower)
    }

    /// Returns the Kneser-Ney bigram lift for `(prev_lower, curr_lower)` from `S1`
    /// (or [`crate::kkn1::Kkn1Header::bi_missing_penalty`] on miss).
    #[inline]
    pub fn bigram_lift(&self, prev_lower: &str, curr_lower: &str) -> f32 {
        self.model.bigram_lift(prev_lower, curr_lower)
    }

    /// Returns the combined smoothed bigram score `unigram_logp(curr) + bigram_lift(prev, curr)`.
    #[inline]
    pub fn bigram_score(&self, prev_lower: &str, curr_lower: &str) -> f32 {
        self.unigram_logp(curr_lower) + self.bigram_lift(prev_lower, curr_lower)
    }

    /// Computes the total unigram + adjacent bigram-lift score for a lowercase token sequence.
    ///
    /// Returns `0.0` for an empty sequence.
    #[inline]
    pub fn sequence_score(&self, lower_words: &[&str]) -> f32 {
        let Some((&first, rest)) = lower_words.split_first() else {
            return 0.0;
        };
        let mut total = self.unigram_logp(first);
        let mut prev = first;
        for &curr in rest {
            total += self.bigram_score(prev, curr);
            prev = curr;
        }
        total
    }
}
