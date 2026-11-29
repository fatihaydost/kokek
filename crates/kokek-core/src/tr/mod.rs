//! Zero-overhead Turkish compatibility aliases and extension traits (`use kokek_core::tr::*;`).
//!
//! Keeps `kokek_core`'s root namespace and rustdoc 100% English while allowing existing Turkish
//! consumers to keep idiomatic Turkish type, module, and method names with zero runtime cost.

pub use crate::analyze::fallback::{
    fallback_root as yedek_arama_koku, fallback_roots as yedek_arama_kokleri,
};
pub use crate::automaton as morfotaktik;
pub use crate::disambig as secim;
pub use crate::format as bicim;
pub use crate::lexicon as sozluk;
pub use crate::lexicon::{FiilGovde, Govde, Kok, Oznitelik, Sozluk};
pub use crate::phonology as ses;
pub use crate::tokenize as bolutleme;
pub use crate::tokenize::{cumle_parcalari, cumleler, parcalar};
pub use crate::ud::tur_uyumlu;

/// Turkish type alias for [`crate::Analyzer`].
pub type Cozumleyici = crate::Analyzer;
/// Turkish type alias for [`crate::Analysis`].
pub type Analiz = crate::Analysis;
/// Turkish type alias for [`crate::Morpheme`].
pub type Ek = crate::Morpheme;
/// Turkish type alias for [`crate::MorphemeId`].
pub type EkId = crate::MorphemeId;
/// Turkish type alias for [`crate::Pos`].
pub type Tur = crate::Pos;
/// Turkish type alias for [`crate::PronounKind`].
pub type ZamirTur = crate::PronounKind;
/// Turkish type alias for [`crate::Span`].
pub type Parca<'a> = crate::Span<'a>;
/// Turkish type alias for [`crate::SpanKind`].
pub type ParcaTuru = crate::SpanKind;
/// Turkish type alias for [`crate::Token`].
pub type Kelime = crate::Token;
/// Turkish type alias for [`crate::Reading`].
#[cfg(feature = "ud")]
pub type Okuma = crate::ud::Reading;
/// Turkish type alias for [`crate::OutputFormat`].
pub type CiktiBicimi = crate::OutputFormat;
/// Turkish type alias for [`crate::OflazerDialect`].
pub type OflazerLehcesi = crate::OflazerDialect;
/// Turkish type alias for [`crate::MwtSplitMode`].
pub type MwtBolmeKipi = crate::MwtSplitMode;
/// Turkish type alias for [`crate::ConlluSentence`].
pub type ConlluCumle = crate::ConlluSentence;
/// Turkish type alias for [`crate::ConlluToken`].
pub type ConlluBirim = crate::ConlluToken;
/// Turkish type alias for [`crate::ConlluMwtSpan`].
pub type ConlluMwtAralik = crate::ConlluMwtSpan;
/// Turkish type alias for [`crate::ConlluFeats`].
pub type ConlluOznitelikler = crate::ConlluFeats;

/// Turkish method aliases on [`crate::Analysis`].
pub trait AnalizTrExt {
    /// Alias for [`crate::Analysis::segmentation`].
    fn bolutleme(&self) -> String;
    /// Alias for [`crate::Analysis::stem`].
    fn govde(&self) -> String;
    /// Alias for [`crate::Analysis::derived_pos`].
    fn son_tur(&self) -> Tur;
}

impl AnalizTrExt for crate::Analysis {
    #[inline]
    fn bolutleme(&self) -> String {
        self.segmentation()
    }

    #[inline]
    fn govde(&self) -> String {
        self.stem()
    }

    #[inline]
    fn son_tur(&self) -> Tur {
        self.derived_pos()
    }
}

/// Turkish method aliases on [`crate::Analyzer`].
pub trait CozumleyiciTrExt {
    /// Strict exact-orthography analysis (`AnalysisMode::Strict`).
    fn cozumle(&self, kelime: &str) -> Vec<Analiz>;
    /// Diacritic-tolerant ASCII-folded analysis (`AnalysisMode::Flexible`).
    fn cozumle_ascii(&self, kelime: &str) -> Vec<Analiz>;
    /// Exact Viterbi sentence disambiguation in strict mode.
    fn cumle(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>>;
    /// Left-to-right greedy sentence disambiguation in strict mode.
    fn cumle_acgozlu(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>>;
    /// Two-pass surface-restoring flexible Viterbi sentence disambiguation.
    fn cumle_esnek(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>>;
    /// Returns `(selected_index, all_candidates)` per token in strict or flexible mode.
    fn cumle_detay(&self, kelimeler: &[&str], esnek: bool) -> Vec<(Option<usize>, Vec<Analiz>)>;
    /// Derivation-preserving stems per token in strict mode.
    fn cumle_govde(&self, kelimeler: &[&str]) -> Vec<Option<String>>;
    /// Derivation-preserving stems per token in flexible mode.
    fn cumle_govde_esnek(&self, kelimeler: &[&str]) -> Vec<Option<String>>;
    /// Deepest dictionary root of a single word in strict mode (falling back to `yedek_arama_koku`).
    fn kok(&self, kelime: &str) -> String;
    /// Deepest dictionary root of a single word in flexible mode (falling back to `yedek_arama_koku`).
    fn kok_esnek(&self, kelime: &str) -> String;
    /// Derivation-preserving stem of a single word in strict mode (falling back to `yedek_arama_koku`).
    fn govde(&self, kelime: &str) -> String;
    /// Derivation-preserving stem of a single word in flexible mode (falling back to `yedek_arama_koku`).
    fn govde_esnek(&self, kelime: &str) -> String;
    /// Contextual search roots for all word and number tokens in `metin`.
    fn arama_kokleri(&self, metin: &str, esnek: bool) -> Vec<String>;
    /// Contextual derivation-preserving search stems for all word and number tokens in `metin`.
    fn arama_govdeleri(&self, metin: &str, esnek: bool) -> Vec<String>;
    /// Alias for [`crate::Analyzer::lemma_candidates`].
    fn lemma_adaylari(&self, kelime: &str) -> Vec<Analiz>;
    /// Lenient runtime dictionary insertion (ignores malformed lines; see [`crate::Analyzer::add_dictionary`] for strict errors).
    fn sozluk_ekle(&mut self, satirlar: &str) -> usize;
    /// Alias for [`crate::Analyzer::reset_dictionary`].
    fn sozluk_sifirla(&mut self);
    /// Alias for [`crate::Analyzer::root_count`].
    fn kok_sayisi(&self) -> usize;

    /// Alias for [`crate::Analyzer::disambiguate_lemma`].
    #[cfg(feature = "ud")]
    fn cumle_lemma(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>>;
    /// Strict full sentence reading (aligned analysis + UD lemma + UPOS).
    #[cfg(feature = "ud")]
    fn cumle_tam(&self, kelimeler: &[&str]) -> Vec<Okuma>;
    /// Flexible surface-restoring full sentence reading (aligned analysis + UD lemma + UPOS).
    #[cfg(feature = "ud")]
    fn cumle_tam_esnek(&self, kelimeler: &[&str]) -> Vec<Okuma>;
    /// Strict UPOS tag strings (`"NOUN"`, `"VERB"`, ...) for every token in `kelimeler`.
    #[cfg(feature = "ud")]
    fn cumle_upos(&self, kelimeler: &[&str]) -> Vec<&'static str>;
}

impl CozumleyiciTrExt for crate::Analyzer {
    #[inline]
    fn cozumle(&self, kelime: &str) -> Vec<Analiz> {
        self.analyze_strict(kelime)
    }

    #[inline]
    fn cozumle_ascii(&self, kelime: &str) -> Vec<Analiz> {
        self.analyze_ascii(kelime)
    }

    #[inline]
    fn cumle(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        self.disambiguate_strict(kelimeler)
    }

    #[inline]
    fn cumle_acgozlu(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        self.disambiguate_greedy(kelimeler)
    }

    #[inline]
    fn cumle_esnek(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        self.disambiguate_flexible(kelimeler)
    }

    #[inline]
    fn cumle_detay(&self, kelimeler: &[&str], esnek: bool) -> Vec<(Option<usize>, Vec<Analiz>)> {
        self.disambiguate_detailed_with_flex(kelimeler, esnek)
    }

    #[inline]
    fn cumle_govde(&self, kelimeler: &[&str]) -> Vec<Option<String>> {
        self.disambiguate_strict(kelimeler)
            .into_iter()
            .map(|o| o.map(|a| a.stem()))
            .collect()
    }

    #[inline]
    fn cumle_govde_esnek(&self, kelimeler: &[&str]) -> Vec<Option<String>> {
        self.disambiguate_flexible(kelimeler)
            .into_iter()
            .map(|o| o.map(|a| a.stem()))
            .collect()
    }

    #[inline]
    fn kok(&self, kelime: &str) -> String {
        self.disambiguate_strict(&[kelime])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| yedek_arama_koku(kelime), |a| a.root)
    }

    #[inline]
    fn kok_esnek(&self, kelime: &str) -> String {
        self.disambiguate_flexible(&[kelime])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| yedek_arama_koku(kelime), |a| a.root)
    }

    #[inline]
    fn govde(&self, kelime: &str) -> String {
        self.disambiguate_strict(&[kelime])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| yedek_arama_koku(kelime), |a| a.stem())
    }

    #[inline]
    fn govde_esnek(&self, kelime: &str) -> String {
        self.disambiguate_flexible(&[kelime])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| yedek_arama_koku(kelime), |a| a.stem())
    }

    #[inline]
    fn arama_kokleri(&self, metin: &str, esnek: bool) -> Vec<String> {
        self.search_terms_with_flex(metin, esnek, |a| a.root)
    }

    #[inline]
    fn arama_govdeleri(&self, metin: &str, esnek: bool) -> Vec<String> {
        self.search_terms_with_flex(metin, esnek, |a| a.stem())
    }

    #[inline]
    fn lemma_adaylari(&self, kelime: &str) -> Vec<Analiz> {
        self.lemma_candidates(kelime)
    }

    #[inline]
    fn sozluk_ekle(&mut self, satirlar: &str) -> usize {
        self.add_dictionary_lenient(satirlar)
    }

    #[inline]
    fn sozluk_sifirla(&mut self) {
        self.reset_dictionary();
    }

    #[inline]
    fn kok_sayisi(&self) -> usize {
        self.root_count()
    }

    #[cfg(feature = "ud")]
    #[inline]
    fn cumle_lemma(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        self.disambiguate_lemma(kelimeler)
    }

    #[cfg(feature = "ud")]
    #[inline]
    fn cumle_tam(&self, kelimeler: &[&str]) -> Vec<Okuma> {
        self.disambiguate_full_strict(kelimeler)
    }

    #[cfg(feature = "ud")]
    #[inline]
    fn cumle_tam_esnek(&self, kelimeler: &[&str]) -> Vec<Okuma> {
        self.disambiguate_full_flexible(kelimeler)
    }

    #[cfg(feature = "ud")]
    #[inline]
    fn cumle_upos(&self, kelimeler: &[&str]) -> Vec<&'static str> {
        self.disambiguate_full_strict(kelimeler)
            .into_iter()
            .map(|o| o.upos.as_str())
            .collect()
    }
}
