//! Zero-overhead Turkish compatibility aliases and extension traits (`use kokek_norm::tr::*;`).
//!
//! Keeps `kokek_norm`'s root namespace and primary API 100% English while allowing Turkish
//! consumers to write idiomatic Turkish type and method names with zero runtime overhead.

/// Turkish type alias for [`crate::Normalizer`].
pub type Normallestirici<'a> = crate::Normalizer<'a>;
/// Turkish type alias for [`crate::NormalizationModel`].
pub type NormallestirmeModeli = crate::NormalizationModel;
/// Turkish type alias for [`crate::CircumflexPolicy`].
pub type SapkaPolitikasi = crate::CircumflexPolicy;
/// Turkish type alias for [`crate::DeasciifyOptions`].
pub type TurkcelestirmeAyarlari = crate::DeasciifyOptions;
/// Turkish type alias for [`crate::NormalizeOptions`].
pub type NormallestirmeAyarlari = crate::NormalizeOptions;
/// Turkish type alias for [`crate::SpanOp`].
pub type AralikIslemi = crate::SpanOp;
/// Turkish type alias for [`crate::SpanEdit`].
pub type AralikDuzenlemesi = crate::SpanEdit;
/// Turkish type alias for [`crate::NormalizedSentence`].
pub type NormallestirilmisCumle = crate::NormalizedSentence;
/// Turkish type alias for [`crate::SpellSuggestion`].
pub type YazimOnerisi = crate::SpellSuggestion;

/// Ergonomic Turkish method aliases on [`crate::Normalizer`].
pub trait NormallestiriciTrExt {
    /// Alias for [`crate::Normalizer::deasciify`].
    fn turkcelestir(&self, metin: &str) -> String;
    /// Alias for [`crate::Normalizer::deasciify_with`].
    fn turkcelestir_ayarli(&self, metin: &str, ayarlar: TurkcelestirmeAyarlari) -> String;
    /// Alias for [`crate::Normalizer::normalize`].
    fn normallestir(&self, metin: &str) -> String;
    /// Alias for [`crate::Normalizer::normalize_with`].
    fn normallestir_ayarli(&self, metin: &str, ayarlar: NormallestirmeAyarlari) -> String;
    /// Alias for [`crate::Normalizer::normalize_detailed`].
    fn normallestir_detayli(
        &self,
        metin: &str,
        ayarlar: NormallestirmeAyarlari,
    ) -> NormallestirilmisCumle;
    /// Alias for [`crate::Normalizer::check_spelling`].
    fn yazim_dogru_mu(&self, kelime: &str) -> bool;
    /// Alias for [`crate::Normalizer::suggest`].
    fn oner(&self, kelime: &str, azami: usize) -> Vec<YazimOnerisi>;
    /// Alias for [`crate::Normalizer::suggest_in_context`].
    fn baglamda_oner(&self, kelimeler: &[&str], konum: usize, azami: usize) -> Vec<YazimOnerisi>;
}

impl NormallestiriciTrExt for crate::Normalizer<'_> {
    #[inline]
    fn turkcelestir(&self, metin: &str) -> String {
        self.deasciify(metin)
    }

    #[inline]
    fn turkcelestir_ayarli(&self, metin: &str, ayarlar: TurkcelestirmeAyarlari) -> String {
        self.deasciify_with(metin, ayarlar)
    }

    #[inline]
    fn normallestir(&self, metin: &str) -> String {
        self.normalize(metin)
    }

    #[inline]
    fn normallestir_ayarli(&self, metin: &str, ayarlar: NormallestirmeAyarlari) -> String {
        self.normalize_with(metin, ayarlar)
    }

    #[inline]
    fn normallestir_detayli(
        &self,
        metin: &str,
        ayarlar: NormallestirmeAyarlari,
    ) -> NormallestirilmisCumle {
        self.normalize_detailed(metin, ayarlar)
    }

    #[inline]
    fn yazim_dogru_mu(&self, kelime: &str) -> bool {
        self.check_spelling(kelime)
    }

    #[inline]
    fn oner(&self, kelime: &str, azami: usize) -> Vec<YazimOnerisi> {
        self.suggest(kelime, azami)
    }

    #[inline]
    fn baglamda_oner(&self, kelimeler: &[&str], konum: usize, azami: usize) -> Vec<YazimOnerisi> {
        self.suggest_in_context(kelimeler, konum, azami)
    }
}
