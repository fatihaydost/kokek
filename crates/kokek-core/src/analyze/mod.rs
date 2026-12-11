//! Morphological analyzer orchestration ([`Analyzer`], [`AnalyzerBuilder`], [`AnalysisMode`],
//! [`CacheConfig`], [`Token`]), zero-copy `KKL1` + `OverlayLexicon` lookup, stemming, and fallbacks.

pub mod builder;
pub mod cache;
pub mod compound;
pub mod fallback;
pub mod flexible;
pub(crate) mod policy;
pub(crate) mod search;
pub mod stem;

pub use crate::automaton::{Analysis, Morpheme};
pub use builder::AnalyzerBuilder;
pub use cache::CacheConfig;
pub use fallback::{fallback_root, fallback_roots};
#[cfg(feature = "train-hooks")]
pub use flexible::FlexibleGuards;
pub use flexible::FlexiblePolicy;

#[cfg(feature = "ud")]
use std::borrow::Cow;
use std::sync::Arc;

#[cfg(feature = "rayon")]
use rayon::prelude::*;

use crate::automaton::MorphemeId;
#[cfg(feature = "ud")]
use crate::disambig::UposModelSource;
use crate::disambig::{Cumle, ModelSource, secim_modeli};
use crate::error::Result;
use crate::generate::{SuffixSpec, attach_suffix, generate_forms};
use crate::lexicon::{ExtRootFlags, LexiconSource, LexiconView, OverlayLexicon};
use crate::normalize::Suggestion;
use crate::tokenize::sentence_spans;
#[cfg(feature = "ud")]
use crate::types::UposTag;
use crate::types::{Pos, SpanKind};
#[cfg(feature = "ud")]
use crate::ud::Reading;
use crate::ud::lemma_adaylari;

use cache::{CacheHandle, CacheKey};
use policy::{AsciiPolicy, ExactPolicy};
use search::{AZAMI_KELIME_BAYT, analyze_uncached};

/// Analysis orthographic strictness policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AnalysisMode {
    /// Exact Turkish orthography; Zemberek 0.20.1 segmentation-level parity (ADR-0006).
    #[default]
    Strict,
    /// Tolerates ASCII/diacritic-folded input under full Turkish phonological harmony.
    Flexible,
    /// Opt-in colloquial/social-media normalizer layered above `Flexible` (elongations, spoken
    /// verb contractions, curated colloquialisms, and fused multi-word expressions).
    Informal,
}

impl AnalysisMode {
    #[inline]
    pub(crate) const fn cache_tag(self) -> u8 {
        match self {
            Self::Strict => 0,
            Self::Flexible => 1,
            Self::Informal => 2,
        }
    }
}

/// Canonical casing and orthographic metadata for a lexicon proper-noun headword.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProperHeadwordInfo {
    /// Canonical TitleCase surface (`"Ümraniye"`, `"İsmail"`, `"Icardi"`).
    pub canonical: String,
    /// Whether the lexicon marks this proper noun with [`ExtRootFlags::NO_QUOTE`].
    pub no_quote: bool,
    /// `true` for Tier-2 verified dictionary / overlay entries; `false` for Tier-1
    /// `proper-from-corpus.dict` entries.
    pub verified: bool,
}

/// Disambiguated token in a sentence or document, returned by [`Analyzer::analyze_text`].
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

/// Zero-copy, O(1)-cloneable, thread-safe (`Clone + Send + Sync`) Turkish morphological analyzer.
#[derive(Clone)]
pub struct Analyzer {
    pub(crate) lexicon: LexiconSource,
    pub(crate) overlay: Option<Arc<OverlayLexicon>>,
    pub(crate) analysis_model: ModelSource,
    #[cfg(feature = "ud")]
    pub(crate) lemma_model: ModelSource,
    #[cfg(feature = "ud")]
    pub(crate) upos_model: UposModelSource,
    mode: AnalysisMode,
    pub(crate) cache: CacheHandle,
}

// Compile-time thread-safety contract (`docs/ARCHITECTURE.md` §6, `docs/specs/core-engine.md` §1.4).
const _: fn() = || {
    fn assert_clone_send_sync<T: Clone + Send + Sync>() {}
    assert_clone_send_sync::<Analyzer>();
    assert_clone_send_sync::<AnalyzerBuilder>();
};

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    /// Constructs an analyzer backed by the immutable zero-copy embedded `KKL1` lexicon and
    /// `KKM1` models (`< 0.01 ms` release init, 0 B lexicon/model heap allocation).
    pub fn new() -> Self {
        Analyzer {
            lexicon: LexiconSource::embedded(),
            overlay: None,
            analysis_model: ModelSource::Static(secim_modeli()),
            #[cfg(feature = "ud")]
            lemma_model: ModelSource::Static(crate::ud::lemma::lemma_modeli()),
            #[cfg(feature = "ud")]
            upos_model: UposModelSource::Static(crate::ud::upos::upos_modeli()),
            mode: AnalysisMode::Strict,
            cache: CacheHandle::from_config(CacheConfig::default()),
        }
    }

    /// Returns a fluent [`AnalyzerBuilder`] for custom mode, cache, lexicon bytes, or overlay entries.
    pub fn builder() -> AnalyzerBuilder {
        AnalyzerBuilder::new()
    }

    /// Returns the analyzer's active [`AnalysisMode`].
    #[inline]
    pub fn mode(&self) -> AnalysisMode {
        self.mode
    }

    /// O(1) cheap clone returning an analyzer configured with `mode` sharing the same lexicon/overlay.
    #[inline]
    pub fn with_mode(&self, mode: AnalysisMode) -> Self {
        let mut cloned = self.clone();
        cloned.mode = mode;
        cloned
    }

    /// Returns the active [`CacheConfig`].
    #[inline]
    pub fn cache_config(&self) -> CacheConfig {
        self.cache.config()
    }

    /// Returns the total number of roots across the base `KKL1` lexicon and any loaded overlay.
    #[inline]
    pub fn root_count(&self) -> usize {
        self.lexicon_view().root_count()
    }

    #[inline]
    pub(crate) fn lexicon_view(&self) -> LexiconView<'_> {
        LexiconView::new(self.lexicon.as_compiled(), self.overlay.as_deref())
    }

    #[inline]
    pub(crate) fn cache_key(&self, mode: AnalysisMode) -> CacheKey {
        CacheKey {
            base_lexicon_id: self.lexicon.base_id(),
            overlay_version: self.overlay.as_ref().map_or(0, |ov| ov.version),
            mode_tag: mode.cache_tag(),
        }
    }

    /// Lenient dictionary loader backing legacy `CozumleyiciTrExt::sozluk_ekle`.
    pub(crate) fn add_dictionary_lenient(&mut self, lines: &str) -> usize {
        let base = self.lexicon.as_compiled();
        if let Some(ov_arc) = self.overlay.as_mut() {
            let ov = Arc::make_mut(ov_arc);
            ov.add_dictionary_lenient(base, lines)
        } else {
            let mut ov = OverlayLexicon::new();
            let added = ov.add_dictionary_lenient(base, lines);
            if added > 0 {
                self.overlay = Some(Arc::new(ov));
            }
            added
        }
    }

    /// Strictly parses and layers Zemberek `.dict` lines onto this analyzer's [`OverlayLexicon`]
    /// (transactional: malformed lines return `Err(KokekError::InvalidDictionaryLine)` with zero
    /// partial mutation). Returns the number of newly added roots.
    pub fn add_dictionary(&mut self, lines: &str) -> Result<usize> {
        let base = self.lexicon.as_compiled();
        if let Some(ov_arc) = self.overlay.as_mut() {
            let ov = Arc::make_mut(ov_arc);
            ov.add_dictionary(base, lines)
        } else {
            let mut ov = OverlayLexicon::new();
            let added = ov.add_dictionary(base, lines)?;
            if added > 0 {
                self.overlay = Some(Arc::new(ov));
            }
            Ok(added)
        }
    }

    /// O(1) clears all runtime-added [`OverlayLexicon`] entries and restores the base lexicon.
    #[inline]
    pub fn reset_dictionary(&mut self) {
        self.overlay = None;
    }

    /// Exact orthographic analysis returning shared `Arc<Vec<Analysis>>` (avoids deep-cloning on hits).
    #[inline]
    pub(crate) fn analyze_strict_shared(&self, word: &str) -> Arc<Vec<Analysis>> {
        if word.len() > AZAMI_KELIME_BAYT {
            return Arc::new(Vec::new());
        }
        let lex = self.lexicon_view();
        let key = self.cache_key(AnalysisMode::Strict);
        self.cache
            .lookup_or_compute_arc(key, word, || analyze_uncached::<ExactPolicy>(lex, word))
    }

    #[cfg(feature = "ud")]
    #[inline]
    pub(crate) fn analyze_strict_shared_with_hit(&self, word: &str) -> (Arc<Vec<Analysis>>, bool) {
        if word.len() > AZAMI_KELIME_BAYT {
            return (Arc::new(Vec::new()), false);
        }
        let lex = self.lexicon_view();
        let key = self.cache_key(AnalysisMode::Strict);
        self.cache.lookup_or_compute_arc_with_hit(key, word, || {
            analyze_uncached::<ExactPolicy>(lex, word)
        })
    }

    /// Exact orthographic analysis ignoring `self.mode`.
    pub(crate) fn analyze_strict(&self, word: &str) -> Vec<Analysis> {
        if word.len() > AZAMI_KELIME_BAYT {
            return Vec::new();
        }
        let lex = self.lexicon_view();
        let key = self.cache_key(AnalysisMode::Strict);
        self.cache
            .lookup_or_compute(key, word, || analyze_uncached::<ExactPolicy>(lex, word))
    }

    /// Diacritic-tolerant ASCII-folded analysis returning shared `Arc<Vec<Analysis>>`
    /// (avoids deep-cloning cached candidate lists during flexible mixed-noise checks).
    #[inline]
    pub(crate) fn analyze_ascii_shared(&self, word: &str) -> Arc<Vec<Analysis>> {
        if word.len() > AZAMI_KELIME_BAYT {
            return Arc::new(Vec::new());
        }
        let lex = self.lexicon_view();
        let key = self.cache_key(AnalysisMode::Flexible);
        self.cache
            .lookup_or_compute_arc(key, word, || analyze_uncached::<AsciiPolicy>(lex, word))
    }

    /// Diacritic-tolerant ASCII-folded analysis ignoring `self.mode`.
    pub(crate) fn analyze_ascii(&self, word: &str) -> Vec<Analysis> {
        if word.len() > AZAMI_KELIME_BAYT {
            return Vec::new();
        }
        let lex = self.lexicon_view();
        let key = self.cache_key(AnalysisMode::Flexible);
        self.cache
            .lookup_or_compute(key, word, || analyze_uncached::<AsciiPolicy>(lex, word))
    }

    /// Returns all valid morphological parses of `word` under this analyzer's configured [`AnalysisMode`].
    pub fn analyze(&self, word: &str) -> Vec<Analysis> {
        self.analyze_with_mode(word, self.mode)
    }

    /// Returns all valid morphological parses of `word` under an explicit [`AnalysisMode`].
    pub fn analyze_with_mode(&self, word: &str, mode: AnalysisMode) -> Vec<Analysis> {
        match mode {
            AnalysisMode::Strict => self.analyze_strict(word),
            AnalysisMode::Flexible => {
                let lex = self.lexicon_view();
                self.analyze_ascii(word)
                    .into_iter()
                    .filter(|a| {
                        !self.is_vulgar_analysis(a)
                            || crate::normalize::analiz_yuzeyi(lex, word, a) == word
                    })
                    .collect()
            }
            AnalysisMode::Informal => self.analyze_informal(word),
        }
    }

    /// Exact Viterbi sentence disambiguation in strict mode.
    pub(crate) fn disambiguate_strict(&self, words: &[&str]) -> Vec<Option<Analysis>> {
        let adaylar: Vec<Arc<Vec<Analysis>>> = words
            .iter()
            .map(|w| self.analyze_strict_shared(w))
            .collect();
        let dilimler: Vec<&[Analysis]> = adaylar.iter().map(|a| a.as_slice()).collect();
        let c = Cumle::new(words);
        let secilen = self
            .analysis_model
            .as_model()
            .sec_viterbi_slice(&c, &dilimler);
        adaylar
            .iter()
            .zip(secilen)
            .map(|(a, s)| s.map(|idx| a[idx].clone()))
            .collect()
    }

    /// Single-pass surface-restoring flexible Viterbi sentence disambiguation.
    pub(crate) fn disambiguate_flexible(&self, words: &[&str]) -> Vec<Option<Analysis>> {
        let (adaylar, _, _, secilen) = self.esnek_cumle_coz(words);
        adaylar
            .into_iter()
            .zip(secilen)
            .map(|(mut a, s)| s.map(|s| a.swap_remove(s)))
            .collect()
    }

    /// Disambiguates a pre-tokenized sentence using exact Viterbi decoding under `self.mode()`.
    pub fn disambiguate(&self, words: &[&str]) -> Vec<Option<Analysis>> {
        match self.mode {
            AnalysisMode::Strict => self.disambiguate_strict(words),
            AnalysisMode::Flexible => self.disambiguate_flexible(words),
            AnalysisMode::Informal => self.disambiguate_informal(words),
        }
    }

    /// Disambiguates a pre-tokenized sentence using left-to-right greedy decoding (strict mode;
    /// primarily for ablation and speed/accuracy comparison against Viterbi).
    pub fn disambiguate_greedy(&self, words: &[&str]) -> Vec<Option<Analysis>> {
        let adaylar: Vec<Arc<Vec<Analysis>>> = words
            .iter()
            .map(|w| self.analyze_strict_shared(w))
            .collect();
        let dilimler: Vec<&[Analysis]> = adaylar.iter().map(|a| a.as_slice()).collect();
        let c = Cumle::new(words);
        let secilen = self
            .analysis_model
            .as_model()
            .sec_acgozlu_slice(&c, &dilimler);
        adaylar
            .iter()
            .zip(secilen)
            .map(|(a, s)| s.map(|idx| a[idx].clone()))
            .collect()
    }

    /// Returns `(selected_index, all_candidates)` per token for explicit strict/flexible mode.
    pub(crate) fn disambiguate_detailed_with_flex(
        &self,
        words: &[&str],
        flexible: bool,
    ) -> Vec<(Option<usize>, Vec<Analysis>)> {
        if flexible {
            let (adaylar, _, _, secilen) = self.esnek_cumle_coz(words);
            secilen.into_iter().zip(adaylar).collect()
        } else {
            let adaylar: Vec<Vec<Analysis>> =
                words.iter().map(|w| self.analyze_strict(w)).collect();
            let c = Cumle::new(words);
            let secilen = self.analysis_model.as_model().sec(&c, &adaylar);
            secilen.into_iter().zip(adaylar).collect()
        }
    }

    /// Disambiguates a sentence and returns `(selected_index, all_candidates)` for every token in
    /// a single pass under `self.mode()`.
    pub fn disambiguate_detailed(&self, words: &[&str]) -> Vec<(Option<usize>, Vec<Analysis>)> {
        match self.mode {
            AnalysisMode::Strict => self.disambiguate_detailed_with_flex(words, false),
            AnalysisMode::Flexible => self.disambiguate_detailed_with_flex(words, true),
            AnalysisMode::Informal => self.disambiguate_detailed_informal(words),
        }
    }

    /// Segments `text` into sentences and tokens, disambiguating each sentence under `self.mode()`.
    ///
    /// When the `ud` feature is enabled, each [`Token`] is also populated with its UD `lemma` and
    /// `upos` tag.
    pub fn analyze_text(&self, text: &str) -> Vec<Vec<Token>> {
        if self.mode == AnalysisMode::Informal {
            return self.analyze_text_informal(text);
        }
        let mut sentences_out = Vec::new();
        for (_sentence, spans) in sentence_spans(text) {
            let surfaces: Vec<&str> = spans.iter().map(|s| s.text).collect();
            #[cfg(feature = "ud")]
            let tokens = {
                let readings = self.disambiguate_full(&surfaces);
                spans
                    .into_iter()
                    .zip(readings)
                    .map(|(span, reading)| Token {
                        text: span.text.to_string(),
                        start: span.start,
                        end: span.end,
                        kind: span.kind,
                        analysis: reading.analysis,
                        lemma: reading.lemma.map(|l| l.root),
                        upos: reading.upos,
                    })
                    .collect()
            };
            #[cfg(not(feature = "ud"))]
            let tokens = {
                let analyses = self.disambiguate(&surfaces);
                spans
                    .into_iter()
                    .zip(analyses)
                    .map(|(span, analysis)| Token {
                        text: span.text.to_string(),
                        start: span.start,
                        end: span.end,
                        kind: span.kind,
                        analysis,
                    })
                    .collect()
            };
            sentences_out.push(tokens);
        }
        sentences_out
    }

    /// Returns the most likely deep dictionary root of `word` under `self.mode()`, falling back to
    /// [`fallback_root`] when unanalyzable.
    pub fn root(&self, word: &str) -> String {
        if self.mode == AnalysisMode::Strict {
            let adaylar = self.analyze_strict_shared(word);
            return match adaylar.len() {
                0 => fallback_root(word),
                1 => adaylar[0].root.clone(),
                _ => {
                    let tek = [word];
                    let c = Cumle::new(&tek);
                    let secilen = self
                        .analysis_model
                        .as_model()
                        .sec_viterbi_slice(&c, &[adaylar.as_slice()]);
                    secilen
                        .first()
                        .copied()
                        .flatten()
                        .map_or_else(|| fallback_root(word), |idx| adaylar[idx].root.clone())
                }
            };
        }
        self.disambiguate(&[word])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| fallback_root(word), |a| a.root)
    }

    /// Returns the most likely derivation-preserving stem of `word` under `self.mode()`, falling
    /// back to [`fallback_root`] when unanalyzable.
    pub fn stem(&self, word: &str) -> String {
        if self.mode == AnalysisMode::Strict {
            let adaylar = self.analyze_strict_shared(word);
            return match adaylar.len() {
                0 => fallback_root(word),
                1 => adaylar[0].stem(),
                _ => {
                    let tek = [word];
                    let c = Cumle::new(&tek);
                    let secilen = self
                        .analysis_model
                        .as_model()
                        .sec_viterbi_slice(&c, &[adaylar.as_slice()]);
                    secilen
                        .first()
                        .copied()
                        .flatten()
                        .map_or_else(|| fallback_root(word), |idx| adaylar[idx].stem())
                }
            };
        }
        self.disambiguate(&[word])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| fallback_root(word), |a| a.stem())
    }

    pub(crate) fn search_terms_with_flex(
        &self,
        text: &str,
        flexible: bool,
        transform: impl Fn(Analysis) -> String,
    ) -> Vec<String> {
        let mut terms = Vec::new();
        for (_sentence, spans) in sentence_spans(text) {
            let surfaces: Vec<&str> = spans.iter().map(|p| p.text).collect();
            let chosen = if flexible {
                self.disambiguate_flexible(&surfaces)
            } else {
                self.disambiguate_strict(&surfaces)
            };
            for (span, item) in spans.into_iter().zip(chosen) {
                if !matches!(span.kind, SpanKind::Word | SpanKind::Number) {
                    continue;
                }
                match item {
                    Some(a) => terms.push(transform(a)),
                    None => terms.push(fallback_root(span.text)),
                }
            }
        }
        terms
    }

    /// Returns contextual search roots for all word and number tokens in `text` under `self.mode()`.
    pub fn search_roots(&self, text: &str) -> Vec<String> {
        match self.mode {
            AnalysisMode::Strict => self.search_terms_with_flex(text, false, |a| a.root),
            AnalysisMode::Flexible => self.search_terms_with_flex(text, true, |a| a.root),
            AnalysisMode::Informal => self.search_terms_informal(text, |a| a.root),
        }
    }

    /// Returns contextual derivation-preserving search stems for all word and number tokens in
    /// `text` under `self.mode()`.
    pub fn search_stems(&self, text: &str) -> Vec<String> {
        match self.mode {
            AnalysisMode::Strict => self.search_terms_with_flex(text, false, |a| a.stem()),
            AnalysisMode::Flexible => self.search_terms_with_flex(text, true, |a| a.stem()),
            AnalysisMode::Informal => self.search_terms_informal(text, |a| a.stem()),
        }
    }

    /// Generates all grammatically valid surface realizations of `(root, pos)` inflected or
    /// derived with `morphemes`, verified by the exact same CSR automaton and phonology rules
    /// used by [`Self::analyze`].
    pub fn generate(&self, root: &str, pos: Pos, morphemes: &[MorphemeId]) -> Result<Vec<String>> {
        generate_forms(self.lexicon_view(), root, pos, morphemes)
    }

    /// Smart Turkish dynamic suffixer for numerals (`1923'te`, `5.'si`), abbreviations
    /// (`TBMM'ye`, `ABD'de`, `BJK'ya`, `T.C.'nin`), proper nouns (`Tokat'a`, `İkbal'e`,
    /// `Kemal'de`), common words (`saatte`, `kalbi`, `anasınıfında`, `suyun`), and OOV words
    /// (`finteği`), respecting [`crate::generate::ApostrophePolicy`].
    pub fn attach(&self, word: &str, spec: &SuffixSpec<'_>) -> String {
        attach_suffix(self.lexicon_view(), word, spec)
    }

    /// Returns up to `max_results` spelling suggestions for `word` using zero extra binary bytes
    /// over `KKL1` and the static CSR morphotactic automaton (diacritic restoration + weighted
    /// Damerau-Levenshtein with Turkish Q-keyboard proximity, max edit cost `2.0`).
    pub fn suggest(&self, word: &str, max_results: usize) -> Vec<Suggestion> {
        crate::normalize::suggest::suggest(self, word, max_results)
    }

    /// Returns up to `max_results` spelling suggestions for `word` with explicit edit-distance
    /// (`max_cost`, clamped to `0.25..=2.0`) and fuzzy automaton DFS node (`max_dfs_nodes`)
    /// bounds. Designed for latency-critical pipelines (e.g. `kokek-norm` sentence normalization)
    /// while leaving [`Self::suggest`] unchanged.
    pub fn suggest_bounded(
        &self,
        word: &str,
        max_results: usize,
        max_cost: f32,
        max_dfs_nodes: u32,
    ) -> Vec<Suggestion> {
        let budget = crate::normalize::SuggestBudget {
            max_cost,
            max_dfs_nodes,
            ..crate::normalize::SuggestBudget::default()
        };
        crate::normalize::suggest::suggest_with_budget(self, word, max_results, budget)
    }

    /// Returns up to `max_results` spelling suggestions for `word` using custom
    /// [`crate::SuggestBudget`] search bounds and early-exit controls.
    pub fn suggest_with_budget(
        &self,
        word: &str,
        max_results: usize,
        budget: crate::normalize::SuggestBudget,
    ) -> Vec<Suggestion> {
        crate::normalize::suggest::suggest_with_budget(self, word, max_results, budget)
    }

    /// Renders the Turkish diacritic- and case-restored surface form corresponding to
    /// `(surface, analysis)` using the active lexicon (`"gozluk"` → `"gözlük"`,
    /// `"Istanbul'dan"` → `"İstanbul'dan"`, `"kitabini"` → `"kitabını"`).
    pub fn render_analysis_surface(&self, surface: &str, analysis: &Analysis) -> String {
        crate::normalize::analiz_yuzeyi(self.lexicon_view(), surface, analysis)
    }

    /// Looks up canonical TitleCase spelling and orthographic flags for a lowercase proper-noun
    /// stem or root (`"ümraniye"` → `"Ümraniye"`, `"icardi"` → `"Icardi"`, `"arap"` →
    /// `no_quote == true`).
    ///
    /// Returns `None` when no `Pos::ProperNoun` lexicon entry matches `lower_stem`.
    pub fn proper_headword(&self, lower_stem: &str) -> Option<ProperHeadwordInfo> {
        if lower_stem.is_empty() {
            return None;
        }
        let lex = self.lexicon_view();
        let folded_key = crate::phonology::sapkasiz(lower_stem);
        let mut best: Option<(bool, bool, &str, ExtRootFlags)> = None;
        fn consider<'a>(
            best: &mut Option<(bool, bool, &'a str, ExtRootFlags)>,
            lower_stem: &str,
            kok: crate::lexicon::KokRef<'a>,
        ) {
            if kok.tur != Pos::ProperNoun {
                return;
            }
            let rank = (kok.ham == lower_stem, kok.verified);
            let replace = match *best {
                None => true,
                Some((best_exact, best_verified, _, _)) => rank > (best_exact, best_verified),
            };
            if replace {
                *best = Some((rank.0, rank.1, kok.ham, kok.ext_flags));
            }
        }

        lex.for_each_canonical_root(&folded_key, |kok, _| consider(&mut best, lower_stem, kok));
        if best.is_none() {
            lex.for_each_stem(&folded_key, |hit| {
                if hit.unlu_ister.is_none() && hit.kok.ext_flags.contains(ExtRootFlags::LOCALE_EN) {
                    consider(&mut best, lower_stem, hit.kok);
                }
            });
        }

        let (_, verified, ham, ext_flags) = best?;
        let mut chars = ham.chars();
        let first = chars.next()?;
        let mut canonical = String::with_capacity(ham.len() + 2);
        if ext_flags.contains(ExtRootFlags::LOCALE_EN) {
            canonical.push(first.to_ascii_uppercase());
        } else {
            let upper = match first {
                'â' => 'Â',
                'î' => 'Î',
                'û' => 'Û',
                c => crate::phonology::turkce_buyut_harf(c),
            };
            canonical.push(upper);
        }
        canonical.push_str(chars.as_str());

        Some(ProperHeadwordInfo {
            canonical,
            no_quote: ext_flags.contains(ExtRootFlags::NO_QUOTE),
            verified,
        })
    }

    /// Generates rule-based UD lemma candidates for `word` (every parse root, every derivational
    /// prefix with `ğ -> k` restoration, `mi` for question particles, and the normalized word).
    pub fn lemma_candidates(&self, word: &str) -> Vec<Analysis> {
        lemma_adaylari(word, &self.analyze_strict_shared(word))
    }

    /// Selects the most likely UD-style lexicalized lemma per token in a sentence (`data/lemma.kkm1`,
    /// CC BY-SA 4.0) using the POS-preserving candidate pool ([`Self::lemma_candidates_preserving_pos`]).
    /// The chosen candidate's `root` field holds the UD lemma.
    #[cfg(feature = "ud")]
    pub fn disambiguate_lemma(&self, words: &[&str]) -> Vec<Option<Analysis>> {
        let adaylar: Vec<Vec<Analysis>> = words
            .iter()
            .map(|w| self.lemma_candidates_preserving_pos(w))
            .collect();
        crate::ud::lemma::cumle_lemma(
            words,
            adaylar,
            self.lexicon_view(),
            self.lemma_model.as_model(),
        )
    }

    /// Generates POS-preserving UD lemma candidates for `word`, deduplicating by
    /// `(root, pos, morphemes)` instead of `(root, morphemes)` so lexical POS homonyms
    /// (e.g., `bir[Det]` vs `bir[Adj]`, `yaz[Verb]+dı` vs `yaz[Noun]+dı`) remain distinct.
    ///
    /// Used by default in [`Self::disambiguate_lemma`] and [`Self::disambiguate_full`];
    /// [`Self::lemma_candidates`] keeps `(root, morphemes)` deduplication for UPOS context parity.
    #[cfg(feature = "ud")]
    pub fn lemma_candidates_preserving_pos(&self, word: &str) -> Vec<Analysis> {
        crate::ud::lemma_adaylari_pos_koru(word, &self.analyze_strict_shared(word))
    }

    /// Backward-compatible alias for [`Self::disambiguate_lemma`], which uses
    /// [`Self::lemma_candidates_preserving_pos`] by default.
    #[cfg(feature = "ud")]
    pub fn disambiguate_lemma_preserving_pos(&self, words: &[&str]) -> Vec<Option<Analysis>> {
        self.disambiguate_lemma(words)
    }

    /// Backward-compatible alias for [`Self::disambiguate_full`], which selects `lemma` readings
    /// from [`Self::lemma_candidates_preserving_pos`] by default while preserving the UPOS context.
    #[cfg(feature = "ud")]
    pub fn disambiguate_full_preserving_pos(&self, words: &[&str]) -> Vec<Reading> {
        self.disambiguate_full(words)
    }

    #[cfg(feature = "ud")]
    pub(crate) fn disambiguate_full_strict(&self, words: &[&str]) -> Vec<Reading> {
        if let Some(tl_cap) = self.cache.thread_local_cap() {
            let key = self.cache_key(AnalysisMode::Strict);
            return crate::ud::upos::cumle_tam_sec_pos_koru_cached(
                words,
                key.base_lexicon_id,
                key.overlay_version,
                tl_cap,
                self.lexicon_view(),
                self.analysis_model.as_model(),
                self.lemma_model.as_model(),
                self.upos_model.as_model(),
                |w| self.analyze_strict_shared_with_hit(w),
            );
        }
        let adaylar: Vec<Vec<Analysis>> = words.iter().map(|w| self.analyze_strict(w)).collect();
        crate::ud::upos::cumle_tam_sec_pos_koru(
            words,
            adaylar,
            self.lexicon_view(),
            self.analysis_model.as_model(),
            self.lemma_model.as_model(),
            self.upos_model.as_model(),
        )
    }

    #[cfg(feature = "ud")]
    pub(crate) fn disambiguate_full_flexible(&self, words: &[&str]) -> Vec<Reading> {
        let lex = self.lexicon_view();
        let (adaylar, yuzeyler, ascii_onarildi, ks) = self.esnek_cumle_coz(words);
        let uyumlu_adaylar: Vec<Vec<Analysis>> = (0..words.len())
            .map(|i| {
                if !ascii_onarildi[i] {
                    adaylar[i].clone()
                } else {
                    let hedef = yuzeyler[i].as_ref();
                    adaylar[i]
                        .iter()
                        .filter(|a| crate::normalize::analiz_yuzeyi(lex, words[i], a) == hedef)
                        .cloned()
                        .collect()
                }
            })
            .collect();
        let dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
        crate::ud::upos::cumle_tam_esnek_sec_pos_koru(
            &dilimler,
            &adaylar,
            &ks,
            uyumlu_adaylar,
            lex,
            self.lemma_model.as_model(),
            self.upos_model.as_model(),
        )
    }

    /// Jointly predicts UPOS-aligned morphological analysis, UD lemma, and [`UposTag`] for every
    /// token in `words` under `self.mode()` (`data/lemma.kkm1` + `data/upos.kkm1`, CC BY-SA 4.0).
    #[cfg(feature = "ud")]
    pub fn disambiguate_full(&self, words: &[&str]) -> Vec<Reading> {
        match self.mode {
            AnalysisMode::Strict => self.disambiguate_full_strict(words),
            AnalysisMode::Flexible => self.disambiguate_full_flexible(words),
            AnalysisMode::Informal => self.disambiguate_full_informal(words),
        }
    }

    /// Predicts Universal Dependencies [`UposTag`] tags for every token in `words` under `self.mode()`.
    #[cfg(feature = "ud")]
    pub fn disambiguate_upos(&self, words: &[&str]) -> Vec<UposTag> {
        self.disambiguate_full(words)
            .into_iter()
            .map(|r| r.upos)
            .collect()
    }

    /// Analyzes a batch of words in parallel across Rayon's thread pool under `self.mode()`.
    #[cfg(feature = "rayon")]
    pub fn analyze_batch_par(&self, words: &[&str]) -> Vec<Vec<Analysis>> {
        words.par_iter().map(|w| self.analyze(w)).collect()
    }

    /// Tokenizes and disambiguates a batch of documents in parallel across Rayon's thread pool
    /// under `self.mode()`.
    #[cfg(feature = "rayon")]
    pub fn analyze_text_batch_par(&self, texts: &[&str]) -> Vec<Vec<Vec<Token>>> {
        texts.par_iter().map(|t| self.analyze_text(t)).collect()
    }
}

#[cfg(test)]
mod testler {
    use super::fallback::YEDEK_ARAMA_EKLERI;
    use super::*;
    use crate::error::KokekError;
    use crate::normalize::adaylardan_yuzey;
    use crate::tr::{AnalizTrExt, CozumleyiciTrExt};
    use crate::types::{Pos, UposTag};
    use crate::ud::upos_uyumlu_sec;

    #[test]
    fn upos_hizalama_son_tur_ve_secim_koruma() {
        let c = Analyzer::new();

        // "Eskimiş ayakkabıyı attı." cümlesinde kök modeli Narr seçse bile UPOS == ADJ iken
        // sıfat-fiil (NarrPart, derived_pos == Adjective) okumasına geçilmeli.
        let secilen = c
            .disambiguate(&["Eskimiş", "ayakkabıyı", "attı", "."])
            .into_iter()
            .next()
            .flatten()
            .unwrap();
        let adaylar = c.analyze("Eskimiş");
        let sifat_okuma = upos_uyumlu_sec(secilen.clone(), adaylar.clone(), UposTag::Adj);
        assert_eq!(sifat_okuma.derived_pos(), Pos::Adjective);
        assert!(
            sifat_okuma
                .morphemes
                .iter()
                .any(|e| e.id == MorphemeId::NarrPart)
        );

        let fiil_okuma = upos_uyumlu_sec(sifat_okuma, adaylar, UposTag::Verb);
        assert_eq!(fiil_okuma.derived_pos(), Pos::Verb);
        assert!(
            fiil_okuma
                .morphemes
                .iter()
                .any(|e| e.id == MorphemeId::Narr)
        );

        // Seçilen aday zaten UPOS ile uyumluysa iç ek ayrımı (P3sg vs P2sg) korunmalı.
        let kitap_adaylari = c.analyze("kitabını");
        let p3 = kitap_adaylari
            .iter()
            .find(|a| a.root == "kitap" && a.morphemes.iter().any(|e| e.id == MorphemeId::P3sg))
            .unwrap()
            .clone();
        let korunan = upos_uyumlu_sec(p3.clone(), kitap_adaylari, UposTag::Noun);
        assert_eq!(korunan, p3);
    }

    #[test]
    fn yedek_ek_siralama_ve_yuzey_onarimi() {
        assert!(
            YEDEK_ARAMA_EKLERI
                .windows(2)
                .all(|w| w[0].chars().count() >= w[1].chars().count()),
            "YEDEK_ARAMA_EKLERI en uzundan en kısaya sıralı olmalı"
        );

        let c = Analyzer::new();
        for (girdi, beklenen) in [
            ("gozluk", "gözlük"),
            ("aldi", "aldı"),
            ("kitabini", "kitabını"),
            ("Onlarin", "Onların"),
            ("cunku", "çünkü"),
            ("agaci", "ağacı"),
            ("agactan", "ağaçtan"),
            ("e-postasina", "e-postasına"),
        ] {
            let (_, yuzey, onarildi) = c.esnek_adaylar_detay(girdi);
            assert!(onarildi, "{girdi} ASCII onarımından geçmeli");
            assert_eq!(yuzey.as_ref(), beklenen, "{girdi} yüzey onarımı hatalı");
        }
        for korunan in ["gözlük", "aldı", "onun"] {
            let (_, yuzey, onarildi) = c.esnek_adaylar_detay(korunan);
            assert!(!onarildi, "{korunan} normal adaylarını korumalı");
            assert_eq!(yuzey.as_ref(), korunan);
        }
        assert_eq!(
            adaylardan_yuzey(
                c.lexicon_view(),
                "Turkiye'den",
                &c.cozumle_ascii("Turkiye'den")
            )
            .as_ref(),
            "Türkiye'den"
        );
    }

    #[test]
    fn yapim_koruyan_govde_ornekleri() {
        let c = Analyzer::new();
        for (kelime, beklenen_govde) in [
            ("gözlükler", "gözlük"),
            ("gözlüğüm", "gözlük"),
            ("bakanlıktan", "bakanlık"),
            ("bakanlığın", "bakanlık"),
            ("kulaklığım", "kulaklık"),
            ("vatandaşlarımız", "vatandaş"),
            ("okuyucular", "okuyucu"),
            ("önemlidir", "önemli"),
            ("temizleşti", "temizleş"),
            ("kurumsallaştırdık", "kurumsallaştır"),
            ("kitaplarımızdan", "kitap"),
            ("okuyamadım", "oku"),
            ("evdekiler", "ev"),
            ("Türkiye'deki", "türkiye"),
            ("dünkü", "dünkü"),
            ("kitapçığım", "kitapçık"),
            ("başörtüsüz", "başörtüsüz"),
            ("affedici", "affedici"),
            ("ayırıcı", "ayırıcı"),
        ] {
            assert_eq!(c.stem(kelime), beklenen_govde, "{kelime} gövde hatası");
        }
        let flex = c.with_mode(AnalysisMode::Flexible);
        assert_eq!(flex.stem("gozlugum"), "gözlük");
        assert_eq!(flex.stem("bakanligin"), "bakanlık");
        assert_eq!(flex.stem("kulakligim"), "kulaklık");
        assert_eq!(
            c.search_stems("Yeni gözlükler ve kulaklığım önemlidir."),
            ["yeni", "gözlük", "ve", "kulaklık", "önemli"]
        );
    }

    #[test]
    fn denetci_kenar_durumlari_ve_onbellek() {
        let mut c = Analyzer::new();

        // Hata 1: Kesme + ASCII sözlük kökleri
        for (girdi, beklenen_kok) in [
            ("Turkiye'den", "türkiye"),
            ("turkiye'den", "türkiye"),
            ("Istanbul'dan", "istanbul"),
            ("Izmir'den", "izmir"),
            ("Inonu'nun", "inönü"),
            ("Irak'tan", "ırak"),
            ("Isparta'dan", "ısparta"),
            ("Uskudar'dan", "üsküdar"),
            ("Corum'dan", "çorum"),
            ("Mus'tan", "muş"),
            ("Ataturk'un", "atatürk"),
            ("I.T.U.'den", "itü"),
        ] {
            assert_eq!(c.kok_esnek(girdi), beklenen_kok, "{girdi} esnek kök hatası");
        }
        #[cfg(not(feature = "slim"))]
        assert_eq!(
            c.kok_esnek("Ozyigit'ten"),
            "özyiğit",
            "Ozyigit'ten esnek kök hatası"
        );

        // Hata 2: Gerçek OOV kesmeli ASCII özel isimler
        assert_eq!(c.kok_esnek("Karabayindir'dan"), "karabayindir");
        assert_eq!(c.kok_esnek("karabayindir'dan"), "karabayindir");
        assert_eq!(c.root("Mordasov'dakiler"), "mordasov");

        // Hata 3: Sayılar ve sıra sayılarında ASCII ek çözümleme
        for (girdi, beklenen_kok) in [
            ("2023'un", "2023"),
            ("100'un", "100"),
            ("3'u", "3"),
            ("6.'si", "6."),
            ("4.'su", "4."),
            ("2.'ligi", "2."),
            ("%40'i", "%40"),
            ("1940'larin", "1940"),
            ("6'ncisi", "6"),
        ] {
            assert!(
                !c.cozumle_ascii(girdi).is_empty(),
                "{girdi} cozumle_ascii boş dönmemeli"
            );
            assert_eq!(c.kok_esnek(girdi), beklenen_kok, "{girdi} sayı kökü hatası");
        }
        assert_eq!(c.govde_esnek("2.'ligi"), "2.lik");

        // Hata 4: Nispet `-i` sıfatı gölgelemesi (`ahlakin`, `insanin`)
        assert_eq!(
            c.cumle_esnek(&["Toplum", "ahlakin", "temelidir", "."])[1]
                .as_ref()
                .map(|a| a.root.as_str()),
            Some("ahlak")
        );
        assert_eq!(
            c.cumle_esnek(&["Her", "insanin", "hakki", "var", "."])[1]
                .as_ref()
                .map(|a| a.root.as_str()),
            Some("insan")
        );

        // Hata 6: Yedek arama kökleri ve çalışma zamanı sözlük + önbellek sürümü
        for (girdi, beklenen) in [
            ("podcastlerimize", "podcast"),
            ("videolarımıza", "video"),
            ("tweetlerinize", "tweet"),
            ("sistemimizle", "sistem"),
            ("platformdakilere", "platform"),
            ("Angular", "angular"),
            ("Angular'da", "angular"),
        ] {
            assert_eq!(fallback_root(girdi), beklenen, "{girdi} yedek kök hatası");
        }

        assert!(c.analyze("blokteklerden").is_empty());
        assert_eq!(c.sozluk_ekle("bloktek\nKur’an-ı [P:Prop]"), 2);
        assert_eq!(c.root("blokteklerden"), "bloktek");
        assert_eq!(c.stem("bloktekçilikten"), "bloktekçilik");
    }

    #[test]
    fn kisa_kelime_ascii_es_sesli_ve_iki_gecisli_secim() {
        let c = Analyzer::new();

        // Aday havuzu: sıfır Türkçe harfli girdilerde kısa ASCII kelimeler artık Türkçe karşılıklarını içerir.
        let detay_is = c.cumle_detay(&["is", "sagligi", "ve", "guvenligi"], true);
        assert!(
            detay_is[0].1.iter().any(|a| a.root == "iş"),
            "\"is\" adaylarında \"iş\" bulunmalı"
        );
        let detay_yasayan = c.cumle_detay(&["yasayan"], true);
        assert!(
            detay_yasayan[0].1.iter().any(|a| a.root == "yaşa"),
            "\"yasayan\" adaylarında \"yaşa\" bulunmalı"
        );
        let detay_unlu = c.cumle_detay(&["unlu"], true);
        assert!(
            detay_unlu[0]
                .1
                .iter()
                .any(|a| a.root == "ün" && a.stem() == "ünlü"),
            "\"unlu\" adaylarında \"ünlü\" bulunmalı"
        );
        let detay_oldu = c.cumle_detay(&["Dedem", "gecen", "yil", "oldu", "."], true);
        assert!(
            detay_oldu[3].1.iter().any(|a| a.root == "öl"),
            "\"oldu\" adaylarında \"öl\" bulunmalı"
        );

        // Bağlamsal ve morfolojik seçim:
        let urun: Vec<String> = c
            .cumle_esnek(&["yeni", "urun", "fiyatlari"])
            .into_iter()
            .map(|o| o.unwrap().root)
            .collect();
        assert_eq!(urun, ["yeni", "ürün", "fiyat"]);

        assert_eq!(c.kok_esnek("kitabini"), "kitap");
        assert_eq!(c.kok_esnek("gözluk"), "gözlük");

        // Durum 1 (cümlede açık Türkçe harf var): asimetrik koruma temiz Türkçe cümleyi bozmaz.
        let ali_oldu = c.cumle_esnek(&["Ali", "dün", "oldu", "."]);
        assert_eq!(ali_oldu[2].as_ref().unwrap().root, "ol");

        // Çift geçişli yüzey güncellemesi: tam analiz (lemma + UPOS) disambigüe edilen yüzeyi görür.
        #[cfg(feature = "ud")]
        {
            let tam_urun = c.cumle_tam_esnek(&["yeni", "urun", "fiyatlari"]);
            assert_eq!(tam_urun[1].analysis.as_ref().unwrap().root, "ürün");
            assert_eq!(tam_urun[1].lemma.as_ref().unwrap().root, "ürün");
            assert_eq!(tam_urun[1].upos, UposTag::Noun);

            let tam_is = c.cumle_tam_esnek(&["is", "sagligi", "ve", "guvenligi"]);
            assert_eq!(tam_is[1].analysis.as_ref().unwrap().root, "sağlık");
            assert_eq!(tam_is[1].lemma.as_ref().unwrap().root, "sağlık");
            assert_eq!(tam_is[3].analysis.as_ref().unwrap().root, "güvenlik");
            assert_eq!(tam_is[3].lemma.as_ref().unwrap().root, "güvenlik");

            // İki geçişli bağlam: Onlarin -> Onların (P3sg), Senin -> Senin (P2sg)
            let tam_onlar = c.cumle_tam_esnek(&["Onlarin", "yeni", "urun", "fiyatlari"]);
            assert_eq!(tam_onlar[2].analysis.as_ref().unwrap().root, "ürün");
            assert_eq!(tam_onlar[2].upos, UposTag::Noun);
        }
    }

    #[test]
    fn match_policy_subset_circumflex_and_panic_freedom() {
        let c = Analyzer::new();

        // ExactPolicy ⊆ AsciiPolicy for standard Turkish inputs (without circumflex suffix guard).
        for w in [
            "kitaplarımızdan",
            "gözlüğüm",
            "okuyamadım",
            "Ankara'ya",
            "1923'te",
            "e-postalarımızdan",
            "saatler",
            "burun",
            "burnum",
        ] {
            let exact = c.cozumle(w);
            let ascii = c.cozumle_ascii(w);
            assert!(!exact.is_empty(), "{w} exact boş olmamalı");
            for a in &exact {
                assert!(
                    ascii.contains(a),
                    "ExactPolicy sonucu AsciiPolicy kümesinde olmalı: {w} -> {a:?}"
                );
            }
        }

        // #111: şapkalı harf ekte reddedilir, kökte kabul edilir.
        assert!(!c.analyze("hâlâ").iter().any(|a| a.bolutleme() == "hal+a"));
        assert!(
            c.analyze("kâğıdı")
                .iter()
                .any(|a| a.segmentation() == "kağıt+ı")
        );

        // Keyfi / bozuk UTF-8 girdilerinde sıfır panik.
        let uzun = "ğ".repeat(200); // 400 bytes > AZAMI_KELIME_BAYT
        for girdi in [
            "",
            "'",
            "''",
            "a'",
            "'a",
            "’",
            "-",
            "---",
            "a--b",
            ".",
            "...",
            ".'",
            "A.'",
            "1923'",
            "🚀✨🔥",
            "a🚀'da",
            uzun.as_str(),
        ] {
            let _ = c.cozumle(girdi);
            let _ = c.cozumle_ascii(girdi);
            let _ = c.kok(girdi);
            let _ = c.kok_esnek(girdi);
            let _ = c.govde(girdi);
            let _ = c.govde_esnek(girdi);
            let _ = c.cumle(&[girdi]);
            let _ = c.cumle_esnek(&[girdi]);
        }
    }

    #[test]
    fn clone_send_sync_and_o1_reset_dictionary() {
        fn assert_send_sync<T: Clone + Send + Sync + 'static>() {}
        assert_send_sync::<Analyzer>();
        assert_send_sync::<AnalyzerBuilder>();

        let base = Analyzer::new();
        let base_roots = base.root_count();
        #[cfg(feature = "slim")]
        assert_eq!(base_roots, 40_815);
        #[cfg(not(feature = "slim"))]
        assert_eq!(base_roots, 67_465);

        // Clone + copy-on-write mutation does not affect original instance.
        let mut cloned = base.clone();
        assert_eq!(
            cloned.add_dictionary("bloktek\nTogg [P:Prop]\n").unwrap(),
            2
        );
        assert_eq!(cloned.root_count(), base_roots + 2);
        assert_eq!(base.root_count(), base_roots);
        assert!(!cloned.analyze("blokteklerden").is_empty());
        assert!(base.analyze("blokteklerden").is_empty());

        // O(1) reset_dictionary clears overlay and immediately invalidates cache.
        cloned.reset_dictionary();
        assert_eq!(cloned.root_count(), base_roots);
        assert!(cloned.analyze("blokteklerden").is_empty());

        // Concurrent lock-free reads across threads.
        let shared = Arc::new(
            Analyzer::builder()
                .cache(CacheConfig::Bounded(64))
                .add_dictionary("bloktek\n")
                .unwrap()
                .build()
                .unwrap(),
        );
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let a = Arc::clone(&shared);
                std::thread::spawn(move || {
                    for _ in 0..32 {
                        assert_eq!(a.root("kitaplarımızdan"), "kitap");
                        assert_eq!(a.root("blokteklerden"), "bloktek");
                        assert_eq!(a.stem("gözlüğüm"), "gözlük");
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
    }

    #[test]
    fn analyzer_builder_modes_caches_and_overlay_stem_override() {
        // Strict malformed dictionary line fails fast in builder.
        let err = Analyzer::builder().add_dictionary("bad [P:NotAPos]");
        assert!(matches!(
            err,
            Err(KokekError::InvalidDictionaryLine { line: 1, .. })
        ));

        let expected = Analyzer::new().analyze("kitaplarımızdan");
        for cfg in [
            CacheConfig::Disabled,
            CacheConfig::ThreadLocal(0),
            CacheConfig::ThreadLocal(64),
            CacheConfig::Bounded(0),
            CacheConfig::Bounded(64),
        ] {
            let a = Analyzer::builder()
                .mode(AnalysisMode::Flexible)
                .cache(cfg)
                .build()
                .unwrap();
            assert_eq!(a.mode(), AnalysisMode::Flexible);
            assert_eq!(
                a.with_mode(AnalysisMode::Strict).mode(),
                AnalysisMode::Strict
            );
            // Warm + repeated lookup must match exactly across every CacheConfig.
            assert_eq!(a.cozumle("kitaplarımızdan"), expected);
            assert_eq!(a.cozumle("kitaplarımızdan"), expected);
            // Cross-mode cache isolation on same word ("isik": strict empty, flexible finds "ışık").
            assert!(a.cozumle("isik").is_empty());
            assert!(a.analyze("isik").iter().any(|x| x.root == "ışık"));
            assert!(a.cozumle("isik").is_empty());
            assert!(
                a.analyze_with_mode("isik", AnalysisMode::Flexible)
                    .iter()
                    .any(|x| x.root == "ışık")
            );
        }

        // Overlay voicing root carries stem_override so Analysis::stem() works even detached.
        let a = Analyzer::builder()
            .add_dictionary("çörçilok [P:Noun; A:Voicing]\n")
            .unwrap()
            .build()
            .unwrap();
        let parses = a.analyze("çörçiloğumsular");
        let hit = parses
            .iter()
            .find(|p| {
                p.root == "çörçilok" && p.morphemes.iter().any(|e| e.id == MorphemeId::JustLike)
            })
            .expect("voicing overlay root should analyze with -ImsI");
        assert_eq!(hit.stem(), "çörçiloğumsu");
    }

    #[test]
    fn custom_lexicon_bytes_validation_and_cache_isolation() {
        let embedded_bytes: &'static [u8] = include_bytes!("../../data/lexicon.kkl1");

        // Rejects corrupt magic / checksum cleanly.
        assert!(matches!(
            Analyzer::builder()
                .with_lexicon_bytes(b"NOPE".to_vec())
                .build(),
            Err(KokekError::TruncatedData { format: "KKL1", .. })
        ));
        let mut bad_crc = embedded_bytes.to_vec();
        bad_crc[500] ^= 0x55;
        assert!(matches!(
            Analyzer::builder().with_lexicon_bytes(bad_crc).build(),
            Err(KokekError::CorruptChecksum { format: "KKL1", .. })
        ));

        // Valid custom bytes allocate a distinct base_lexicon_id >= 2 and never collide in ThreadLocal cache.
        let default_a = Analyzer::builder()
            .cache(CacheConfig::ThreadLocal(64))
            .build()
            .unwrap();
        let mut custom_a = Analyzer::builder()
            .cache(CacheConfig::ThreadLocal(64))
            .with_lexicon_bytes(embedded_bytes.to_vec())
            .build()
            .unwrap();
        assert_ne!(default_a.lexicon.base_id(), custom_a.lexicon.base_id());
        assert_eq!(custom_a.add_dictionary("zorbak\n").unwrap(), 1);

        // Interleave same-thread ThreadLocal lookups on default vs custom+overlay analyzers.
        assert!(default_a.analyze("zorbaklar").is_empty());
        assert!(!custom_a.analyze("zorbaklar").is_empty());
        assert!(default_a.analyze("zorbaklar").is_empty());
        assert!(!custom_a.analyze("zorbaklar").is_empty());

        custom_a.reset_dictionary();
        assert!(custom_a.analyze("zorbaklar").is_empty());
    }

    fn recompute_kkm1_crc32(buf: &mut [u8]) {
        use crate::lexicon::binutil::crc32_update;
        let crc = crc32_update(crc32_update(0, &buf[0..28]), &buf[32..]);
        buf[28..32].copy_from_slice(&crc.to_le_bytes());
    }

    #[test]
    fn custom_kkm1_analysis_model_validation_and_builder() {
        #[cfg(not(feature = "slim"))]
        let secim_bytes: &'static [u8] = include_bytes!("../../data/secim.kkm1");
        #[cfg(feature = "slim")]
        let secim_bytes: &'static [u8] = include_bytes!("../../data/secim_slim.kkm1");

        // Embedded model initializes cleanly via fallible loader.
        let embedded = crate::disambig::try_embedded_secim().unwrap();
        #[cfg(feature = "slim")]
        assert_eq!(embedded.header().entry_count, 61_581);
        #[cfg(not(feature = "slim"))]
        assert_eq!(embedded.header().entry_count, 166_125);

        // TruncatedData
        assert!(matches!(
            Analyzer::builder().with_analysis_model_bytes(b"KKM1".to_vec()),
            Err(KokekError::TruncatedData { format: "KKM1", .. })
        ));

        // InvalidMagic
        let mut bad_magic = secim_bytes.to_vec();
        bad_magic[0..4].copy_from_slice(b"NOPE");
        assert!(matches!(
            Analyzer::builder().with_analysis_model_bytes(bad_magic),
            Err(KokekError::InvalidMagic {
                expected: [b'K', b'K', b'M', b'1'],
                found: [b'N', b'O', b'P', b'E']
            })
        ));

        // UnsupportedVersion
        let mut bad_ver = secim_bytes.to_vec();
        bad_ver[4..6].copy_from_slice(&2u16.to_le_bytes());
        assert!(matches!(
            Analyzer::builder().with_analysis_model_bytes(bad_ver),
            Err(KokekError::UnsupportedVersion {
                format: "KKM1",
                found: 2,
                supported: 1
            })
        ));

        // CorruptChecksum
        let mut bad_crc = secim_bytes.to_vec();
        bad_crc[1024] ^= 0xA5;
        assert!(matches!(
            Analyzer::builder().with_analysis_model_bytes(bad_crc),
            Err(KokekError::CorruptChecksum { format: "KKM1", .. })
        ));

        // SchemaMismatch (with valid recomputed CRC-32), including legacy V2Full schema hash.
        let mut bad_schema = secim_bytes.to_vec();
        bad_schema[8] ^= 0x01;
        recompute_kkm1_crc32(&mut bad_schema);
        assert!(matches!(
            Analyzer::builder().with_analysis_model_bytes(bad_schema),
            Err(KokekError::SchemaMismatch { model: "secim", .. })
        ));
        let mut v2_schema = secim_bytes.to_vec();
        v2_schema[8..16].copy_from_slice(&crate::disambig::ANALYSIS_SCHEMA_HASH_V2.to_le_bytes());
        recompute_kkm1_crc32(&mut v2_schema);
        assert!(matches!(
            Analyzer::builder().with_analysis_model_bytes(v2_schema),
            Err(KokekError::SchemaMismatch {
                model: "secim",
                expected,
                found,
            }) if expected == crate::disambig::ANALYSIS_SCHEMA_HASH
                && found == crate::disambig::ANALYSIS_SCHEMA_HASH_V2
        ));

        // ModelKindMismatch (kind=Lemma=2 with valid recomputed CRC-32)
        let mut bad_kind = secim_bytes.to_vec();
        bad_kind[6] = 2;
        recompute_kkm1_crc32(&mut bad_kind);
        assert!(matches!(
            Analyzer::builder().with_analysis_model_bytes(bad_kind),
            Err(KokekError::ModelKindMismatch {
                expected: 1,
                found: 2
            })
        ));

        // InvalidLayout (scale = 0.0 with valid recomputed CRC-32)
        let mut bad_scale = secim_bytes.to_vec();
        bad_scale[16..20].copy_from_slice(&0.0f32.to_le_bytes());
        recompute_kkm1_crc32(&mut bad_scale);
        assert!(matches!(
            Analyzer::builder().with_analysis_model_bytes(bad_scale),
            Err(KokekError::InvalidLayout { format: "KKM1", .. })
        ));

        // Happy path: both borrowed &'static [u8] and owned Vec<u8> match default analyzer exactly.
        let default_a = Analyzer::new();
        let borrowed_a = Analyzer::builder()
            .with_analysis_model_bytes(secim_bytes)
            .unwrap()
            .build()
            .unwrap();
        let owned_a = Analyzer::builder()
            .with_analysis_model_bytes(secim_bytes.to_vec())
            .unwrap()
            .build()
            .unwrap();

        let sentence = &["Sen", "Ali'nin", "kitabını", "aldın", "."];
        let expected = default_a.disambiguate(sentence);
        assert_eq!(borrowed_a.disambiguate(sentence), expected);
        assert_eq!(owned_a.disambiguate(sentence), expected);
        assert_eq!(
            owned_a.cumle_esnek(&["yeni", "urun", "fiyatlari"]),
            default_a.cumle_esnek(&["yeni", "urun", "fiyatlari"])
        );
    }

    #[cfg(feature = "ud")]
    #[test]
    fn custom_kkm1_ud_models_validation_and_builder() {
        #[cfg(not(feature = "slim"))]
        let secim_bytes: &'static [u8] = include_bytes!("../../data/secim.kkm1");
        #[cfg(feature = "slim")]
        let secim_bytes: &'static [u8] = include_bytes!("../../data/secim_slim.kkm1");
        let lemma_bytes: &'static [u8] = kokek_ud_data::LEMMA_KKM1;
        let upos_bytes: &'static [u8] = kokek_ud_data::UPOS_KKM1;

        // Embedded UD models validate cleanly via fallible loaders.
        assert_eq!(
            crate::ud::lemma::try_embedded_lemma()
                .unwrap()
                .header()
                .entry_count,
            60_695
        );
        assert_eq!(
            crate::ud::upos::try_embedded_upos()
                .unwrap()
                .header()
                .entry_count,
            110_000
        );

        // Swapped model kinds rejected with typed ModelKindMismatch.
        assert!(matches!(
            Analyzer::builder().with_lemma_model_bytes(secim_bytes),
            Err(KokekError::ModelKindMismatch {
                expected: 2,
                found: 1
            })
        ));
        assert!(matches!(
            Analyzer::builder().with_upos_model_bytes(lemma_bytes),
            Err(KokekError::ModelKindMismatch {
                expected: 3,
                found: 2
            })
        ));
        assert!(matches!(
            Analyzer::builder().with_analysis_model_bytes(upos_bytes),
            Err(KokekError::ModelKindMismatch {
                expected: 1,
                found: 3
            })
        ));

        // Corrupt checksum & schema mismatch on lemma and UPOS models.
        let mut bad_lemma_crc = lemma_bytes.to_vec();
        bad_lemma_crc[2048] ^= 0x3C;
        assert!(matches!(
            Analyzer::builder().with_lemma_model_bytes(bad_lemma_crc),
            Err(KokekError::CorruptChecksum { format: "KKM1", .. })
        ));

        let mut bad_lemma_schema = lemma_bytes.to_vec();
        bad_lemma_schema[8] ^= 0x04;
        recompute_kkm1_crc32(&mut bad_lemma_schema);
        assert!(matches!(
            Analyzer::builder().with_lemma_model_bytes(bad_lemma_schema),
            Err(KokekError::SchemaMismatch { model: "lemma", .. })
        ));

        let mut bad_upos_crc = upos_bytes.to_vec();
        bad_upos_crc[2048] ^= 0x7E;
        assert!(matches!(
            Analyzer::builder().with_upos_model_bytes(bad_upos_crc),
            Err(KokekError::CorruptChecksum { format: "KKM1", .. })
        ));

        let mut bad_upos_schema = upos_bytes.to_vec();
        bad_upos_schema[8] ^= 0x08;
        recompute_kkm1_crc32(&mut bad_upos_schema);
        assert!(matches!(
            Analyzer::builder().with_upos_model_bytes(bad_upos_schema),
            Err(KokekError::SchemaMismatch { model: "upos", .. })
        ));

        // Happy path: full custom analysis + lemma + upos analyzer matches default identically.
        let default_a = Analyzer::new();
        let custom_a = Analyzer::builder()
            .with_analysis_model_bytes(secim_bytes.to_vec())
            .unwrap()
            .with_lemma_model_bytes(lemma_bytes.to_vec())
            .unwrap()
            .with_upos_model_bytes(upos_bytes.to_vec())
            .unwrap()
            .build()
            .unwrap();

        let sentence = &[
            "Mahkeme",
            "tarafından",
            "kapıları",
            "kapatmak",
            "kararlaştırıldı",
            ".",
        ];
        assert_eq!(
            custom_a.disambiguate_lemma(sentence),
            default_a.disambiguate_lemma(sentence)
        );
        assert_eq!(
            custom_a.disambiguate_full(sentence),
            default_a.disambiguate_full(sentence)
        );
        assert_eq!(
            custom_a.cumle_tam_esnek(&["yeni", "urun", "fiyatlari"]),
            default_a.cumle_tam_esnek(&["yeni", "urun", "fiyatlari"])
        );
    }

    #[cfg(feature = "ud")]
    #[test]
    fn lemma_candidates_preserving_pos_keeps_homonyms_without_changing_default() {
        let a = Analyzer::new();

        // Varsayılan lemma_candidates tekilleştirmesi (root, morphemes) korunur;
        // opt-in lemma_candidates_preserving_pos ise farklı POS eşadlarını ayırır.
        let bir_def = a.lemma_candidates("bir");
        let bir_pos = a.lemma_candidates_preserving_pos("bir");
        assert!(
            bir_pos.len() > bir_def.len(),
            "bir için POS-korumalı havuz birden fazla tür tutmalı: def={} pos={}",
            bir_def.len(),
            bir_pos.len()
        );
        assert!(
            bir_pos
                .iter()
                .any(|x| x.root == "bir" && x.pos == Pos::Determiner)
                && bir_pos
                    .iter()
                    .any(|x| x.root == "bir" && x.pos == Pos::Numeral),
            "bir için Determiner ve Numeral adayları korunmalı"
        );

        let yazdi_pos = a.lemma_candidates_preserving_pos("yazdı");
        assert!(
            yazdi_pos
                .iter()
                .any(|x| x.root == "yaz" && x.pos == Pos::Verb)
                && yazdi_pos
                    .iter()
                    .any(|x| x.root == "yaz" && x.pos == Pos::Noun),
            "yazdı için Verb ve Noun eşadları korunmalı"
        );

        // Strict analizlerin tamamı ve varsayılan lemma adaylarının tamamı POS-korumalı havuzun alt kümesidir.
        for w in [
            "bir",
            "o",
            "yazdı",
            "evini",
            "gerçekleşir",
            "hazırlanan",
            "ikinci",
        ] {
            let strict = a.analyze(w);
            let def = a.lemma_candidates(w);
            let pos = a.lemma_candidates_preserving_pos(w);
            for s in &strict {
                assert!(
                    pos.iter()
                        .any(|p| p.root == s.root && p.pos == s.pos && p.morphemes == s.morphemes),
                    "{w}: Strict aday POS-korumalı havuzda eksik: {s:?}"
                );
            }
            for d in &def {
                assert!(
                    pos.iter()
                        .any(|p| p.root == d.root && p.pos == d.pos && p.morphemes == d.morphemes),
                    "{w}: Varsayılan lemma adayı POS-korumalı havuzda eksik: {d:?}"
                );
            }
        }

        // Varsayılan çıkarım yolları (disambiguate_lemma / disambiguate_full) POS-korumalı
        // eşleriyle birebir aynıdır; UPOS bağlamı Havuz 2'de korunur.
        let sent = &["Bu", "bir", "kitap", "."];
        let full_def = a.disambiguate_full(sent);
        let full_pos = a.disambiguate_full_preserving_pos(sent);
        assert_eq!(full_def, full_pos);
        assert_eq!(
            a.disambiguate_lemma(sent),
            a.disambiguate_lemma_preserving_pos(sent)
        );
        assert_eq!(a.disambiguate_lemma(sent).len(), sent.len());
    }

    #[test]
    fn english_primary_api_and_tr_compat_parity() {
        let strict = Analyzer::new();
        let flex = strict.with_mode(AnalysisMode::Flexible);

        // Pos & SpanKind canonical English vs legacy Turkish strings.
        assert_eq!(Pos::Noun.as_str(), "Noun");
        assert_eq!(Pos::Noun.as_tr_str(), "Isim");
        assert_eq!(Pos::ProperNoun.as_str(), "ProperNoun");
        assert_eq!(Pos::ProperNoun.as_tr_str(), "Ozel");
        assert_eq!(Pos::Abbreviation.as_str(), "Abbreviation");
        assert_eq!(Pos::Abbreviation.as_tr_str(), "Kisa");
        assert_eq!(SpanKind::Word.as_str(), "word");
        assert_eq!(SpanKind::Word.as_tr_str(), "kelime");
        assert_eq!(SpanKind::Number.as_str(), "number");
        assert_eq!(SpanKind::Number.as_tr_str(), "sayi");
        assert_eq!(SpanKind::Punctuation.as_str(), "punctuation");
        assert_eq!(SpanKind::Punctuation.as_tr_str(), "noktalama");
        assert_eq!(SpanKind::Address.as_str(), "address");
        assert_eq!(SpanKind::Address.as_tr_str(), "adres");

        // UposTag roundtrip.
        for idx in 0..17 {
            let tag = UposTag::from_index(idx).unwrap();
            assert_eq!(UposTag::parse(tag.as_str()), Some(tag));
            assert_eq!(tag.as_str(), crate::disambig::UPOS[idx]);
        }
        assert_eq!(UposTag::from_index(17), None);

        // analyze_text end-to-end (Strict & Flexible).
        let docs = strict.analyze_text("Ali kitabını aldı. Gözlüğüm burada!");
        assert_eq!(docs.len(), 2);
        assert_eq!(docs[0][1].text, "kitabını");
        assert_eq!(docs[0][1].kind, SpanKind::Word);
        assert_eq!(docs[0][1].analysis.as_ref().unwrap().root, "kitap");
        assert_eq!(docs[1][0].analysis.as_ref().unwrap().stem(), "gözlük");
        #[cfg(feature = "ud")]
        {
            assert_eq!(docs[0][1].upos, UposTag::Noun);
            assert_eq!(docs[0][1].lemma.as_deref(), Some("kitap"));
        }

        // Mode-aware search_roots / search_stems vs tr compat.
        assert_eq!(
            flex.search_roots("Yeni gozluk aldi."),
            strict.arama_kokleri("Yeni gozluk aldi.", true)
        );
        assert_eq!(
            flex.search_stems("Yeni gozlugum geldi."),
            strict.arama_govdeleri("Yeni gozlugum geldi.", true)
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_json_roundtrip_all_public_value_types() {
        let a = Analyzer::new();
        let analyses = a.analyze("kitaplarımızdan");
        let first = analyses
            .iter()
            .find(|x| x.root == "kitap" && x.pos == Pos::Noun)
            .unwrap();
        let json = serde_json::to_string(first).unwrap();
        let back: Analysis = serde_json::from_str(&json).unwrap();
        assert_eq!(&back, first);

        // UdFeats custom zero-leak Deserialize roundtrip (both non-empty and empty).
        let feats = first.to_ud_feats();
        let feats_json = serde_json::to_string(&feats).unwrap();
        let feats_back: crate::UdFeats = serde_json::from_str(&feats_json).unwrap();
        assert_eq!(feats_back, feats);

        let empty_feats = crate::UdFeats::default();
        let empty_back: crate::UdFeats =
            serde_json::from_str(&serde_json::to_string(&empty_feats).unwrap()).unwrap();
        assert_eq!(empty_back, empty_feats);

        // Reject invalid UdFeats value cleanly.
        assert!(serde_json::from_str::<crate::UdFeats>(r#"{"case":"Bogus"}"#).is_err());

        // SpanKind & UposTag canonical lowercase / UPPERCASE JSON strings.
        assert_eq!(serde_json::to_string(&SpanKind::Word).unwrap(), "\"word\"");
        assert_eq!(
            serde_json::from_str::<SpanKind>("\"address\"").unwrap(),
            SpanKind::Address
        );
        assert_eq!(serde_json::to_string(&UposTag::Noun).unwrap(), "\"NOUN\"");
        assert_eq!(
            serde_json::from_str::<UposTag>("\"VERB\"").unwrap(),
            UposTag::Verb
        );

        // Token, AnalysisMode, CacheConfig, ApostrophePolicy.
        let tokens = a.analyze_text("Ali kitabını aldı.");
        let tok_json = serde_json::to_string(&tokens).unwrap();
        let tok_back: Vec<Vec<Token>> = serde_json::from_str(&tok_json).unwrap();
        assert_eq!(tok_back, tokens);

        let mode_back: AnalysisMode =
            serde_json::from_str(&serde_json::to_string(&AnalysisMode::Flexible).unwrap()).unwrap();
        assert_eq!(mode_back, AnalysisMode::Flexible);

        let cache_back: CacheConfig =
            serde_json::from_str(&serde_json::to_string(&CacheConfig::Bounded(128)).unwrap())
                .unwrap();
        assert_eq!(cache_back, CacheConfig::Bounded(128));

        let apos_back: crate::ApostrophePolicy =
            serde_json::from_str(&serde_json::to_string(&crate::ApostrophePolicy::Always).unwrap())
                .unwrap();
        assert_eq!(apos_back, crate::ApostrophePolicy::Always);
    }

    #[cfg(feature = "rayon")]
    #[test]
    fn rayon_parallel_batches_match_sequential_exactly() {
        let a = Analyzer::new();
        let words = [
            "kitaplarımızdan",
            "okuyamadım",
            "Ankara'ya",
            "1923'te",
            "gözlüğüm",
            "evdekiler",
        ];
        let seq: Vec<Vec<Analysis>> = words.iter().map(|w| a.analyze(w)).collect();
        let par = a.analyze_batch_par(&words);
        assert_eq!(par, seq);

        let docs = [
            "Ali kitabını aldı.",
            "Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı.",
            "1923'te Cumhuriyet ilan edildi.",
        ];
        let seq_docs: Vec<Vec<Vec<Token>>> = docs.iter().map(|d| a.analyze_text(d)).collect();
        let par_docs = a.analyze_text_batch_par(&docs);
        assert_eq!(par_docs, seq_docs);
    }
}
