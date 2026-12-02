//! Dedicated contextual Turkish deasciifier combining `kokek-core` morphological analysis with
//! `KKN1` sections `S0..S4` in a Beam-8 2nd-order Viterbi sentence decoder.
//!
//! Enforces:
//! - O(1) fast-path invariance for tokens lacking ASCII-ambiguous Turkish letters,
//! - foreign-keep & mixed-case brand/acronym preservation (`S3` + `CasingRole::FLAG_FOREIGN_KEEP`),
//! - always-on `Vulgar` suppression (ADR-0006) without hallucinating exact vulgar inputs,
//! - configurable [`CircumflexPolicy`] projection,
//! - clean-IV protection for already-valid Turkish words, and
//! - optional `S2` char-harmony OOV recovery when `!opts.known_words_only`.

use std::borrow::Cow;
use std::cmp::Ordering;

use kokek_core::phonology::ascii_katla;
use kokek_core::{Analysis, AnalysisMode, Analyzer, Pos};

use crate::char_harmony::{decode_oov_harmony, has_ascii_ambiguous_letter, score_word_harmony};
use crate::circumflex::{
    CircumflexPolicy, apply_circumflex_policy, has_circumflex, may_trigger_contrastive_circumflex,
    strip_circumflex,
};
pub use crate::kkn1::DEASC_SCHEMA_HASH;
use crate::kkn1::{FLAG_BOOTSTRAP, NormalizationModel, fnv1a_64};
use crate::protect::{TokenClass, scan_protected_tokens, splice_tokens};
use crate::span_norm::lm_lower_token;

/// Number of dense `f32` perceptron features scored by the `S4` deasciifier decoder.
///
/// Feature index layout (shared identically by inference and `train-hooks` training):
/// - `0`: Normalized `S0` unigram log-probability `(logp - min) / (max - min)` in `[0.0, 1.0]` (`0.0` on miss)
/// - `1`: `S0` unigram presence indicator (`1.0` if present, else `0.0`)
/// - `2`: `S1` left bigram lift `bigram_lift(prev1_or_bos, cand_lower)`
/// - `3`: `S1` skip-bigram lift `bigram_lift(prev2, cand_lower)` (`0.0` when `prev2` is empty)
/// - `4`: `S1` right lookahead bigram lift `bigram_lift(cand_lower, next1)` (`0.0` when `next1` is empty)
/// - `5`: Candidate equals input surface (`is_identity`)
/// - `6`: Input already contains explicit Turkish diacritics (`çğıöşüÇĞİÖŞÜ`) and candidate
///   preserves them verbatim (modulo circumflexes)
/// - `7`: Identity & strict valid non-vulgar Turkish word (common POS, or uppercase proper noun)
/// - `8`: Identity & strict valid & sentence already contains Turkish diacritics
/// - `9`: Character diacritic edit distance from input surface (`edit_count as f32`)
/// - `10`: Candidate backed by non-vulgar morphological analysis (`is_morph_valid`)
/// - `11`: Candidate valid under strict Turkish orthography (`is_strict_valid`)
/// - `12`: Candidate has at least one common (non-ProperNoun / non-Abbreviation) morphological parse
/// - `13`: Proper-noun match weighted by capitalization & lexicon verification (`0.0`, `0.5`, or `1.0`)
/// - `14`: Inverse morpheme-count simplicity `1.0 / (1.0 + min_morphemes)` for morph candidates
/// - `15`: `ln(1.0 + analysis_count)` for morph candidates
/// - `16`: Relative `S2` char-harmony margin over identity (`s2_cand - s2_identity`) for OOV candidates
/// - `17`: Candidate originated solely from `S2` OOV char-harmony fallback (`is_oov_harmony`)
/// - `18`: Circumflex difference indicator relative to input surface (`has_circumflex_diff`)
/// - `19`: `S0` [`crate::kkn1::CasingRole`] compatibility bucket normalized to `[0.0, 1.0]`
/// - `20`: Normalized `S0` root/stem/verb-infinitive unigram prior in `[0.0, 1.0]` (`0.0` on miss)
/// - `21`: OOV-surface `S0` root/stem/verb-infinitive fallback prior (`root_uni_norm` when `uni_present == 0.0`)
/// - `22`: `kokek-core` `secim.kkm1` morphological preference indicator when `>= 2` morph surfaces compete
pub const DEASC_DENSE_DIM: usize = 23;

/// Calibrated fallback dense weights used when `model` carries [`FLAG_BOOTSTRAP`] or lacks a
/// trained `DEASC_DENSE_DIM`-length `S4` dense vector.
const DEFAULT_DEASC_DENSE: [f32; DEASC_DENSE_DIM] = [
    3.5,   // 0: normalized S0 unigram logp
    1.2,   // 1: S0 unigram present
    1.0,   // 2: S1 left bigram lift
    0.25,  // 3: S1 skip-bigram lift (prev2)
    0.25,  // 4: S1 right bigram lookahead (next1)
    0.15,  // 5: is_identity
    2.5,   // 6: identity with explicit Turkish diacritics in input
    0.75,  // 7: clean-IV strict identity guard
    0.45,  // 8: sentence-has-diacritics clean identity guard
    -0.12, // 9: diacritic edit count
    2.4,   // 10: non-vulgar morphological validity
    0.6,   // 11: strict orthographic validity
    0.7,   // 12: common (non-proper) POS support
    1.1,   // 13: capitalized/verified proper-noun support
    0.35,  // 14: inverse min_morphemes simplicity
    0.18,  // 15: ln(1 + analysis_count)
    1.0,   // 16: relative S2 char-harmony gain over identity
    -0.35, // 17: OOV char-harmony change threshold
    -0.25, // 18: circumflex change prior
    0.35,  // 19: CasingRole compatibility
    0.65,  // 20: normalized S0 root/verb-infinitive unigram prior
    1.35,  // 21: OOV-surface S0 root/verb-infinitive fallback prior
    1.80,  // 22: kokek-core secim.kkm1 morphological preference
];

const BEAM_WIDTH: usize = 8;
const MAX_CANDS_PER_TOKEN: usize = 16;
const OOV_TOP_K: usize = 3;

/// Configuration options controlling contextual Turkish deasciification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DeasciifyOptions {
    /// Policy controlling circumflex (`â`, `î`, `û`) preservation, restoration, or stripping.
    pub circumflex: CircumflexPolicy,
    /// Preserve foreign/loan words (`S3` foreign-keep, `CasingRole::FLAG_FOREIGN_KEEP`),
    /// mixed-case brands (`S3`), and ASCII acronyms verbatim (`default: true`).
    pub preserve_foreign: bool,
    /// Restrict restoration strictly to lexicon-backed words, disabling `S2` char-harmony OOV
    /// recovery (`default: false`).
    pub known_words_only: bool,
}

impl Default for DeasciifyOptions {
    #[inline]
    fn default() -> Self {
        Self {
            circumflex: CircumflexPolicy::Preserve,
            preserve_foreign: true,
            known_words_only: false,
        }
    }
}

mod candidate_model {
    /// Candidate surface realization with morphological and `S2` metadata used during scoring.
    #[derive(Clone, Debug, PartialEq)]
    pub struct DeascCandidate {
        /// Realized Turkish surface form preserving input casing/punctuation.
        pub surface: String,
        /// Turkish-lowercased surface used for `S0`/`S1`/`S4` lookups.
        pub lower: String,
        /// Deep dictionary root of the simplest supporting morphological analysis (empty if none).
        pub root: String,
        /// Encoded primary POS byte of the simplest supporting analysis (`0` if none).
        pub pos_tag: u8,
        /// `true` when `surface` is byte-identical to the input token.
        pub is_identity: bool,
        /// `true` when supported by at least one non-vulgar morphological parse.
        pub is_morph_valid: bool,
        /// `true` when valid under strict Turkish orthography (excluding vulgar-only parses).
        pub is_strict_valid: bool,
        /// `true` when supported by at least one non-ProperNoun / non-Abbreviation parse.
        pub has_common_pos: bool,
        /// `true` when supported by a `ProperNoun` parse.
        pub has_proper_pos: bool,
        /// `true` when `ProperNoun` root is Tier-2 verified in `kokek-core`.
        pub verified_proper: bool,
        /// `true` when generated solely by `S2` char-harmony OOV fallback.
        pub is_oov_harmony: bool,
        /// `true` when circumflex placement differs from the input surface.
        pub has_circumflex_diff: bool,
        /// Number of character differences from the input surface.
        pub edit_count: u8,
        /// Minimum morpheme count among supporting analyses (`0` when uninflected).
        pub min_morphemes: u8,
        /// Total supporting non-vulgar morphological analyses producing this surface.
        pub analysis_count: u16,
        /// Relative `S2` char-harmony score margin over identity (`0.0` for non-OOV candidates).
        pub char_harmony_score: f32,
        /// Normalized `S0` unigram prior of the best supporting morphological root/stem/infinitive
        /// in `[0.0, 1.0]` (`0.0` on miss or OOV).
        pub root_uni_norm: f32,
        /// `true` when `>= 2` morph surfaces compete and `kokek-core`'s `secim.kkm1` disambiguator
        /// selected this candidate's surface.
        pub is_secim_preferred: bool,
        /// `true` when no morphological candidate for this token has an `S0` surface unigram entry,
        /// activating `oov_surface_root_uni_norm` fairly across competing OOV inflections without
        /// ever penalizing an `S0`-attested surface relative to an unattested ASCII decoy.
        pub all_morph_oov: bool,
    }
}

#[cfg(feature = "train-hooks")]
pub use candidate_model::DeascCandidate;
#[cfg(not(feature = "train-hooks"))]
use candidate_model::DeascCandidate;

#[inline]
const fn pos_to_tag(pos: Pos) -> u8 {
    match pos {
        Pos::Noun => 1,
        Pos::ProperNoun => 2,
        Pos::Abbreviation => 3,
        Pos::Pronoun(_) => 4,
        Pos::Verb => 5,
        Pos::Adjective => 6,
        Pos::Numeral => 7,
        Pos::Adverb => 8,
        Pos::Postposition => 9,
        Pos::Question => 10,
        Pos::Conjunction => 11,
        Pos::Interjection => 12,
        Pos::Determiner => 13,
        Pos::Duplicator => 14,
    }
}

#[inline]
const fn is_explicit_turkish_diacritic(c: char) -> bool {
    matches!(
        c,
        'ç' | 'Ç' | 'ğ' | 'Ğ' | 'ı' | 'İ' | 'ö' | 'Ö' | 'ş' | 'Ş' | 'ü' | 'Ü'
    )
}

#[inline]
pub(crate) fn has_explicit_turkish_diacritic(s: &str) -> bool {
    s.chars().any(is_explicit_turkish_diacritic)
}

#[inline]
fn has_any_turkish_letter(s: &str) -> bool {
    s.chars()
        .any(|c| is_explicit_turkish_diacritic(c) || matches!(c, 'â' | 'Â' | 'î' | 'Î' | 'û' | 'Û'))
}

#[inline]
fn starts_uppercase(s: &str) -> bool {
    s.chars().next().is_some_and(|c| {
        c.is_ascii_uppercase() || matches!(c, 'Ç' | 'Ğ' | 'İ' | 'Ö' | 'Ş' | 'Ü' | 'Â' | 'Î' | 'Û')
    })
}

#[inline]
fn is_all_lowercase(s: &str) -> bool {
    let mut saw_alpha = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            saw_alpha = true;
            if c.is_uppercase() {
                return false;
            }
        }
    }
    saw_alpha
}

#[inline]
fn is_all_uppercase(s: &str) -> bool {
    let mut saw_alpha = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            saw_alpha = true;
            if c.is_lowercase() {
                return false;
            }
        }
    }
    saw_alpha
}

#[inline]
fn is_mixed_case_word(s: &str) -> bool {
    let mut has_upper = false;
    let mut has_lower = false;
    let mut upper_after_first = false;
    for (idx, c) in s.chars().enumerate() {
        if c.is_uppercase() {
            has_upper = true;
            if idx > 0 {
                upper_after_first = true;
            }
        } else if c.is_lowercase() {
            has_lower = true;
        }
    }
    has_upper && has_lower && upper_after_first
}

#[inline]
fn is_title_case(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_uppercase() {
        return false;
    }
    let mut saw_lower = false;
    for c in chars {
        if c.is_alphabetic() {
            if c.is_uppercase() {
                return false;
            }
            saw_lower = true;
        }
    }
    saw_lower
}

#[inline]
fn count_char_edits(a: &str, b: &str) -> u8 {
    let mut ia = a.chars();
    let mut ib = b.chars();
    let mut edits = 0usize;
    loop {
        match (ia.next(), ib.next()) {
            (Some(ca), Some(cb)) => {
                if ca != cb {
                    edits += 1;
                }
            }
            (Some(_), None) | (None, Some(_)) => edits += 1,
            (None, None) => break,
        }
    }
    edits.min(u8::MAX as usize) as u8
}

#[inline]
fn fold_circumflex_char(c: char) -> char {
    match c {
        'â' => 'a',
        'Â' => 'A',
        'î' => 'i',
        'Î' => 'İ',
        'û' => 'u',
        'Û' => 'U',
        other => other,
    }
}

#[inline]
fn is_acronym_form(s: &str) -> bool {
    is_all_uppercase(s)
        || split_apostrophe_parts(s)
            .is_some_and(|(stem, _)| stem.chars().count() >= 2 && is_all_uppercase(stem))
}

#[inline]
pub(crate) fn preserves_explicit_tr_diacritics(surface: &str, cand_surface: &str) -> bool {
    let mut isrc = surface.chars();
    let mut icnd = cand_surface.chars();
    loop {
        match (isrc.next(), icnd.next()) {
            (Some(sc), Some(cc)) => {
                if (is_explicit_turkish_diacritic(sc)
                    || matches!(sc, 'â' | 'Â' | 'î' | 'Î' | 'û' | 'Û'))
                    && fold_circumflex_char(cc) != fold_circumflex_char(sc)
                {
                    return false;
                }
            }
            (None, None) => return true,
            _ => return false,
        }
    }
}

#[inline]
fn circumflex_differs(a: &str, b: &str) -> bool {
    if !has_circumflex(a) && !has_circumflex(b) {
        return false;
    }
    let mut ia = a.chars();
    let mut ib = b.chars();
    loop {
        match (ia.next(), ib.next()) {
            (Some(ca), Some(cb)) => {
                let ca_circ = matches!(ca, 'â' | 'î' | 'û' | 'Â' | 'Î' | 'Û');
                let cb_circ = matches!(cb, 'â' | 'î' | 'û' | 'Â' | 'Î' | 'Û');
                if ca_circ != cb_circ {
                    return true;
                }
            }
            (Some(_), None) | (None, Some(_)) => return true,
            (None, None) => return false,
        }
    }
}

#[inline]
fn split_apostrophe_parts(surface: &str) -> Option<(&str, &str)> {
    let idx = surface.find(['\'', '’'])?;
    if idx == 0 {
        return None;
    }
    let sep_len = surface[idx..].chars().next()?.len_utf8();
    let stem = &surface[..idx];
    let tail = &surface[idx + sep_len..];
    Some((stem, tail))
}

#[inline]
fn is_model_foreign_or_brand(model: &NormalizationModel, lower_key: &str, ascii_key: &str) -> bool {
    model.is_foreign_keep(ascii_key)
        || model
            .unigram(ascii_key)
            .is_some_and(|(_, role)| role.is_foreign_keep())
        || model.canonical_brand(lower_key).is_some()
        || (ascii_key != lower_key && model.canonical_brand(ascii_key).is_some())
}

fn is_foreign_or_acronym_protected(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    surface: &str,
) -> bool {
    let lower_tok = lm_lower_token(surface);
    let lower_ascii = ascii_katla(surface);
    if is_model_foreign_or_brand(model, &lower_tok, &lower_ascii) {
        return true;
    }
    let mut acronym_stem = surface;
    let mut apos_tail: Option<&str> = None;
    if let Some((stem, tail)) = split_apostrophe_parts(surface) {
        let stem_lo = lm_lower_token(stem);
        let stem_ascii = ascii_katla(stem);
        let tail_has_ambig = has_ascii_ambiguous_letter(tail);
        if model.is_foreign_keep(&stem_ascii)
            || model
                .unigram(&stem_ascii)
                .is_some_and(|(_, role)| role.is_foreign_keep())
        {
            return !tail_has_ambig;
        }
        let stem_is_brand = model.canonical_brand(&stem_lo).is_some()
            || (stem_ascii != stem_lo && model.canonical_brand(&stem_ascii).is_some());
        if stem_is_brand {
            // Protect canonical brand/acronym stems when the suffix has no ambiguous letters,
            // is consonant-only ALL-CAPS (`GS'li`, `FB'li`, `BM'ye`), or already parses cleanly as
            // a `Strict` abbreviation (`ABD'li`, `AB'nin`, `MİT'in`, `YÖK'ün`). Allow ASCII-folded
            // suffixes on vowel-bearing acronyms (`AFAD'in` -> `AFAD'ın`) to deasciify.
            let stem_consonant_only = stem.len() >= 2
                && stem.bytes().all(|b| b.is_ascii_uppercase())
                && !stem
                    .bytes()
                    .any(|b| matches!(b, b'A' | b'E' | b'I' | b'O' | b'U'));
            if !tail_has_ambig
                || stem_consonant_only
                || analyzer
                    .analyze_with_mode(surface, AnalysisMode::Strict)
                    .iter()
                    .any(|a| !analyzer.is_vulgar_analysis(a) && a.pos == Pos::Abbreviation)
            {
                return true;
            }
        }
        acronym_stem = stem;
        apos_tail = Some(tail);
    }

    // All-caps acronym guard (bare or apostrophized stem, length >= 2): protect consonant-only
    // acronyms (`HTTP`, `SQL`, `TBMM`, `BM'ye`, `GS'li`, `FB'li`) and lexicon-recognized
    // abbreviations (`NATO`, `ABD'li`, `AB'nin`, `MİT'in`, `YÖK'ün`), while still allowing normal
    // uppercase Turkish words (`AKSAM`, `TURKIYE`, `ISTANBUL`, `ISTANBUL'da`) and ASCII-folded
    // suffixes on vowel-bearing acronyms (`ANAP'in` -> `ANAP'ın`).
    let has_lower_apos_tail = apos_tail.is_some_and(|t| !t.is_empty() && is_all_lowercase(t));
    let tail_has_ambig = apos_tail.is_some_and(has_ascii_ambiguous_letter);
    let stem_is_ascii_upper =
        acronym_stem.len() >= 2 && acronym_stem.bytes().all(|b| b.is_ascii_uppercase());
    let stem_is_tr_upper =
        !stem_is_ascii_upper && acronym_stem.chars().count() >= 2 && is_all_uppercase(acronym_stem);
    if stem_is_ascii_upper || (stem_is_tr_upper && has_lower_apos_tail) {
        if stem_is_ascii_upper {
            let has_ascii_vowel = acronym_stem
                .bytes()
                .any(|b| matches!(b, b'A' | b'E' | b'I' | b'O' | b'U'));
            if !has_ascii_vowel {
                return true;
            }
        }
        let strict = analyzer.analyze_with_mode(acronym_stem, AnalysisMode::Strict);
        let is_abbrev = strict
            .iter()
            .any(|a| !analyzer.is_vulgar_analysis(a) && a.pos == Pos::Abbreviation);
        let has_common = strict.iter().any(|a| {
            !analyzer.is_vulgar_analysis(a) && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
        });
        if is_abbrev && (!has_common || has_lower_apos_tail) {
            if !tail_has_ambig {
                return true;
            }
            // For apostrophized vowel-bearing acronyms with ambiguous suffix letters (`ABD'li` vs
            // `ANAP'in`), freeze only when the whole surface ALREADY parses as `Strict`
            // `Pos::Abbreviation` (`ABD'li`, `AB'nin`, `NATO'nun`, `MİT'in`, `YÖK'ün`).
            if analyzer
                .analyze_with_mode(surface, AnalysisMode::Strict)
                .iter()
                .any(|a| !analyzer.is_vulgar_analysis(a) && a.pos == Pos::Abbreviation)
            {
                return true;
            }
        }
    }

    false
}

#[inline]
fn verb_infinitive_uni(model: &NormalizationModel, root: &str) -> Option<f32> {
    let mut last_vowel = None;
    for ch in root.chars().rev() {
        if matches!(
            ch,
            'a' | 'ı' | 'o' | 'u' | 'e' | 'i' | 'ö' | 'ü' | 'â' | 'î' | 'û'
        ) {
            last_vowel = Some(ch);
            break;
        }
    }
    let suffix = match last_vowel {
        Some('a' | 'ı' | 'o' | 'u' | 'â' | 'û') => "mak",
        Some(_) => "mek",
        None => return None,
    };
    let mut inf = String::with_capacity(root.len() + 3);
    inf.push_str(root);
    inf.push_str(suffix);
    model.unigram(&inf).map(|(lp, _)| lp)
}

#[inline]
fn norm_uni_lp(model: &NormalizationModel, lp: f32) -> f32 {
    let hdr = model.header();
    let uni_span = (hdr.uni_logp_max - hdr.uni_logp_min).max(1.0);
    ((lp - hdr.uni_logp_min) / uni_span).clamp(0.0, 1.0)
}

#[inline]
fn lookup_root_uni_norm(model: &NormalizationModel, root: &str, pos_tag: u8) -> f32 {
    if root.is_empty() {
        return 0.0;
    }
    let lp = if pos_tag == pos_to_tag(Pos::Verb) {
        verb_infinitive_uni(model, root).or_else(|| model.unigram(root).map(|(lp, _)| lp))
    } else {
        model.unigram(root).map(|(lp, _)| lp)
    };
    lp.map_or(0.0, |v| norm_uni_lp(model, v))
}

#[inline]
fn analysis_root_uni_norm(
    model: &NormalizationModel,
    analysis: &Analysis,
    work_surface: &str,
    verified_proper: bool,
) -> f32 {
    if analysis.pos == Pos::ProperNoun && !verified_proper && !starts_uppercase(work_surface) {
        return 0.0;
    }
    if analysis.pos == Pos::Abbreviation && !is_acronym_form(work_surface) {
        return 0.0;
    }
    let mut best_lp: Option<f32> = if analysis.pos == Pos::Verb {
        verb_infinitive_uni(model, &analysis.root)
            .or_else(|| model.unigram(&analysis.root).map(|(lp, _)| lp))
    } else {
        model.unigram(&analysis.root).map(|(lp, _)| lp)
    };
    if !analysis.morphemes.is_empty() {
        let stem = analysis.stem();
        if !stem.is_empty() && stem != analysis.root {
            let stem_lp = if analysis.pos == Pos::Verb {
                verb_infinitive_uni(model, &stem)
            } else {
                model.unigram(&stem).map(|(lp, _)| lp)
            };
            if let Some(slp) = stem_lp {
                best_lp = Some(best_lp.map_or(slp, |b| b.max(slp)));
            }
        }
    }
    best_lp.map_or(0.0, |v| norm_uni_lp(model, v))
}

#[inline]
fn identity_candidate(surface: &str) -> DeascCandidate {
    DeascCandidate {
        surface: surface.to_owned(),
        lower: lm_lower_token(surface),
        root: String::new(),
        pos_tag: 0,
        is_identity: true,
        is_morph_valid: false,
        is_strict_valid: false,
        has_common_pos: false,
        has_proper_pos: false,
        verified_proper: false,
        is_oov_harmony: false,
        has_circumflex_diff: false,
        edit_count: 0,
        min_morphemes: u8::MAX,
        analysis_count: 0,
        char_harmony_score: 0.0,
        root_uni_norm: 0.0,
        is_secim_preferred: false,
        all_morph_oov: false,
    }
}

/// Core candidate generator shared identically by inference and `train-hooks` training.
pub(crate) fn generate_deasc_candidates_inner(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    surface: &str,
    opts: &DeasciifyOptions,
) -> Vec<DeascCandidate> {
    if surface.is_empty() || !surface.chars().any(char::is_alphabetic) {
        return vec![identity_candidate(surface)];
    }

    let has_ambig = has_ascii_ambiguous_letter(surface);
    let has_circ = has_circumflex(surface);

    // No single-character Turkish word carries a diacritic (`ç/ğ/ı/ö/ş/ü`); standalone 1-char
    // letters (`i`, `o`, `a`, `b`, `c`, Ottoman izafet `Defter - i Aşk`, detached `' i`) must
    // stay verbatim rather than flipping `i -> ı` or `o -> ö`.
    if !has_circ && surface.chars().count() == 1 {
        return vec![identity_candidate(surface)];
    }

    // O(1) fast-path invariance when no ASCII-ambiguous Turkish letter is present.
    match opts.circumflex {
        CircumflexPolicy::Strip => {
            if !has_ambig {
                if !has_circ {
                    return vec![identity_candidate(surface)];
                }
                let stripped = strip_circumflex(surface);
                let mut cand = identity_candidate(&stripped);
                cand.is_identity = stripped == surface;
                cand.has_circumflex_diff = !cand.is_identity;
                cand.edit_count = count_char_edits(surface, &stripped);
                return vec![cand];
            }
        }
        CircumflexPolicy::Preserve => {
            if !has_ambig && (has_circ || !may_trigger_contrastive_circumflex(surface)) {
                return vec![identity_candidate(surface)];
            }
        }
        CircumflexPolicy::Restore => {
            if !has_ambig
                && !surface.bytes().any(|b| matches!(b, b'a' | b'A'))
                && !surface.contains('İ')
            {
                return vec![identity_candidate(surface)];
            }
        }
    }

    // Under `Strip`, remove circumflexes from the working surface up front so neither baseline
    // identity nor `S2` OOV fallback can ever retain a circumflex.
    let working: Cow<'_, str> = if opts.circumflex == CircumflexPolicy::Strip && has_circ {
        Cow::Owned(strip_circumflex(surface))
    } else {
        Cow::Borrowed(surface)
    };
    let work_surface = working.as_ref();

    // Foreign-keep, mixed-case brand, and ASCII acronym guard.
    if opts.preserve_foreign && is_foreign_or_acronym_protected(analyzer, model, work_surface) {
        return vec![identity_candidate(work_surface)];
    }

    let mut cands: Vec<DeascCandidate> = Vec::with_capacity(8);
    cands.push(identity_candidate(work_surface));

    // Preserve 1-char apostrophe stems (`O'nu`, `O'na`, `O'nun`, `A'dan`) verbatim so `"O'nu"`
    // never flips to `"Ö'nü"`, and preserve ALL-CAPS abbreviation stems (`ANAP'in` -> `ANAP'ın`).
    let orig_apos_stem_lock: Option<&str> =
        split_apostrophe_parts(work_surface).and_then(|(st, tail)| {
            let lock = st.chars().count() == 1
                || (st.chars().count() >= 2
                    && is_all_uppercase(st)
                    && !tail.is_empty()
                    && is_all_lowercase(tail)
                    && analyzer
                        .analyze_with_mode(st, AnalysisMode::Strict)
                        .iter()
                        .any(|a| !analyzer.is_vulgar_analysis(a) && a.pos == Pos::Abbreviation));
            lock.then_some(st)
        });
    let work_is_acronym = is_acronym_form(work_surface);

    let analyses = analyzer.analyze_with_mode(work_surface, AnalysisMode::Flexible);
    let mut has_exact_vulgar = false;
    let mut has_any_clean_morph = false;

    for analysis in &analyses {
        let rendered = analyzer.render_analysis_surface(work_surface, analysis);
        if analyzer.is_vulgar_analysis(analysis) {
            if rendered == work_surface {
                has_exact_vulgar = true;
            }
            continue;
        }

        let final_surface = apply_circumflex_policy(
            surface,
            &rendered,
            &analysis.dictionary_form,
            opts.circumflex,
        );
        if let Some(locked_stem) = orig_apos_stem_lock
            && split_apostrophe_parts(&final_surface).is_none_or(|(cs, _)| cs != locked_stem)
        {
            continue;
        }
        let morph_len = analysis.morphemes.len().min(u8::MAX as usize) as u8;
        let is_common = !matches!(analysis.pos, Pos::ProperNoun | Pos::Abbreviation);
        let is_proper = analysis.pos == Pos::ProperNoun;
        let pos_tag = pos_to_tag(analysis.pos);
        let work_starts_upper = starts_uppercase(work_surface);

        if let Some(existing) = cands.iter_mut().find(|c| c.surface == final_surface) {
            existing.is_morph_valid = true;
            existing.has_common_pos |= is_common;
            existing.has_proper_pos |= is_proper;
            if is_proper && !existing.verified_proper {
                existing.verified_proper = analyzer
                    .proper_headword(&analysis.root)
                    .is_some_and(|info| info.verified);
            }
            let rn =
                analysis_root_uni_norm(model, analysis, work_surface, existing.verified_proper);
            if rn > existing.root_uni_norm {
                existing.root_uni_norm = rn;
            }
            let attested_upper_proper = is_proper
                && work_starts_upper
                && (existing.verified_proper
                    || model.unigram(&existing.lower).is_some()
                    || existing.root_uni_norm > 0.0);
            let is_verified_strict = is_common
                || existing.verified_proper
                || attested_upper_proper
                || (analysis.pos == Pos::Abbreviation && work_is_acronym);
            existing.is_strict_valid |= is_verified_strict;
            if is_verified_strict {
                has_any_clean_morph = true;
            }
            existing.analysis_count = existing.analysis_count.saturating_add(1);
            if morph_len < existing.min_morphemes {
                existing.min_morphemes = morph_len;
                existing.root.clone_from(&analysis.root);
                existing.pos_tag = pos_tag;
            }
        } else {
            let verified_proper = is_proper
                && analyzer
                    .proper_headword(&analysis.root)
                    .is_some_and(|info| info.verified);
            let rn = analysis_root_uni_norm(model, analysis, work_surface, verified_proper);
            let cand_lower = lm_lower_token(&final_surface);
            let attested_upper_proper = is_proper
                && work_starts_upper
                && (verified_proper || model.unigram(&cand_lower).is_some() || rn > 0.0);
            let is_verified_strict = is_common
                || verified_proper
                || attested_upper_proper
                || (analysis.pos == Pos::Abbreviation && work_is_acronym);
            if is_verified_strict {
                has_any_clean_morph = true;
            }
            let restore_circ_exact = opts.circumflex == CircumflexPolicy::Restore
                && has_circumflex(&final_surface)
                && strip_circumflex(&final_surface) == work_surface;
            let is_exact_surface = final_surface == work_surface || restore_circ_exact;
            cands.push(DeascCandidate {
                lower: cand_lower,
                root: analysis.root.clone(),
                pos_tag,
                is_identity: is_exact_surface,
                is_morph_valid: true,
                is_strict_valid: is_verified_strict,
                has_common_pos: is_common,
                has_proper_pos: is_proper,
                verified_proper,
                is_oov_harmony: false,
                has_circumflex_diff: !restore_circ_exact
                    && circumflex_differs(work_surface, &final_surface),
                edit_count: if restore_circ_exact {
                    0
                } else {
                    count_char_edits(work_surface, &final_surface)
                },
                min_morphemes: morph_len,
                analysis_count: 1,
                char_harmony_score: 0.0,
                root_uni_norm: rn,
                is_secim_preferred: false,
                all_morph_oov: false,
                surface: final_surface,
            });
        }
    }

    // Check whether ANY morphological candidate surface is attested in `S0`. When NO morph surface
    // hits `S0` (`all_morph_oov`), activate token-level root-unigram fallback (`f[21]`) fairly
    // across all morph candidates AND query `kokek-core`'s built-in `secim.kkm1` disambiguator to
    // break rare-Strict decoys (`bol+un+sun` vs `böl+ün+sün`, `sultani+miz+in` vs `sultan+ımız+ın`,
    // `es+ler+i+nde` vs `eş+ler+i+nde`) without ever penalizing an `S0`-attested Turkish surface
    // (`elçisine`, `yaşarsak`, `eşinde`, `köylüsünü`, `Kiramı`) against an unattested ASCII decoy.
    let morph_valid_count = cands.iter().filter(|c| c.is_morph_valid).count();
    let any_morph_in_s0 = cands
        .iter()
        .any(|c| c.is_morph_valid && model.unigram(&c.lower).is_some());
    if !any_morph_in_s0 {
        for c in &mut cands {
            if c.is_morph_valid {
                c.all_morph_oov = true;
            }
        }
    }
    if morph_valid_count >= 2 && !any_morph_in_s0 {
        let flex_az = analyzer.with_mode(AnalysisMode::Flexible);
        if let Some(Some(winner)) = flex_az.disambiguate(&[work_surface]).into_iter().next()
            && !analyzer.is_vulgar_analysis(&winner)
        {
            let rendered_win = analyzer.render_analysis_surface(work_surface, &winner);
            let win_surface = apply_circumflex_policy(
                surface,
                &rendered_win,
                &winner.dictionary_form,
                opts.circumflex,
            );
            if let Some(c) = cands
                .iter_mut()
                .find(|c| c.is_morph_valid && c.surface == win_surface)
            {
                c.is_secim_preferred = true;
            }
        }
    }

    // OOV `S2` char-harmony fallback: ONLY when lexicon produced 0 verified/common non-vulgar
    // candidates, `!opts.known_words_only`, input is NOT an exact vulgar word without a clean twin,
    // does NOT already carry explicit circumflexes (`Sahâbîler`), is NOT mixed-case (`eYunan`),
    // is NOT a locked apostrophe stem, and is NOT an `S0`-attested short/capitalized loanword
    // (`bi`, `Allahu`).
    let work_lo = lm_lower_token(work_surface);
    let s0_protected_oov_s2 = (work_surface.chars().count() <= 2 || starts_uppercase(work_surface))
        && model.unigram(&work_lo).is_some();
    if !has_any_clean_morph
        && !has_exact_vulgar
        && !opts.known_words_only
        && has_ambig
        && !has_circumflex(work_surface)
        && !is_mixed_case_word(work_surface)
        && !s0_protected_oov_s2
        && orig_apos_stem_lock.is_none()
    {
        let id_s2_score = score_word_harmony(model, work_surface, work_surface);
        let norm_div = (work_surface.chars().count().max(1) as f32).sqrt();
        for (oov_surf, oov_score) in decode_oov_harmony(model, work_surface, OOV_TOP_K) {
            if oov_surf == work_surface {
                continue;
            }
            let rel_margin = ((oov_score - id_s2_score) / norm_div).clamp(-4.0, 4.0);
            if let Some(existing) = cands.iter_mut().find(|c| c.surface == oov_surf) {
                // Attach positive S2 harmony evidence onto unverified Tier-1 candidates without
                // slapping the `is_oov_harmony` OOV penalty onto an already morph-valid candidate.
                if !existing.is_strict_valid && !existing.is_identity {
                    existing.char_harmony_score = rel_margin;
                }
                continue;
            }
            // Always-on vulgar guard: never let S2 synthesize a Vulgar-flagged Turkish word.
            let strict_check = analyzer.analyze_with_mode(&oov_surf, AnalysisMode::Strict);
            if strict_check.iter().any(|a| analyzer.is_vulgar_analysis(a)) {
                continue;
            }
            cands.push(DeascCandidate {
                lower: lm_lower_token(&oov_surf),
                root: String::new(),
                pos_tag: 0,
                is_identity: false,
                is_morph_valid: false,
                is_strict_valid: false,
                has_common_pos: false,
                has_proper_pos: false,
                verified_proper: false,
                is_oov_harmony: true,
                has_circumflex_diff: circumflex_differs(work_surface, &oov_surf),
                edit_count: count_char_edits(work_surface, &oov_surf),
                min_morphemes: u8::MAX,
                analysis_count: 0,
                char_harmony_score: rel_margin,
                root_uni_norm: 0.0,
                is_secim_preferred: false,
                all_morph_oov: false,
                surface: oov_surf,
            });
        }
    }

    // Bound candidate set deterministically while always keeping Identity at index 0.
    if cands.len() > MAX_CANDS_PER_TOKEN {
        let id = cands.remove(0);
        cands.sort_by(|a, b| {
            b.is_secim_preferred
                .cmp(&a.is_secim_preferred)
                .then_with(|| b.has_common_pos.cmp(&a.has_common_pos))
                .then_with(|| {
                    let la = model.lm().unigram_logp(&a.lower);
                    let lb = model.lm().unigram_logp(&b.lower);
                    lb.total_cmp(&la)
                })
                .then_with(|| b.root_uni_norm.total_cmp(&a.root_uni_norm))
                .then_with(|| a.min_morphemes.cmp(&b.min_morphemes))
                .then_with(|| a.surface.cmp(&b.surface))
        });
        cands.truncate(MAX_CANDS_PER_TOKEN - 1);
        cands.insert(0, id);
    }

    cands
}

/// Training hook (`train-hooks`): generates the exact [`DeascCandidate`] pool scored by
/// [`deasciify_sentence`].
#[cfg(feature = "train-hooks")]
pub fn generate_deasc_candidates(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    surface: &str,
    opts: &DeasciifyOptions,
) -> Vec<DeascCandidate> {
    generate_deasc_candidates_inner(analyzer, model, surface, opts)
}

/// Core dense feature extractor (`DEASC_DENSE_DIM = 20`) shared verbatim by inference and training.
pub(crate) fn compute_dense_features(
    model: &NormalizationModel,
    surface: &str,
    prev2_lower: &str,
    prev1_lower: &str,
    next1_lower: &str,
    cand: &DeascCandidate,
    sent_has_diacritics: bool,
) -> [f32; DEASC_DENSE_DIM] {
    let hdr = model.header();
    let uni_span = (hdr.uni_logp_max - hdr.uni_logp_min).max(1.0);
    let uni_lookup = model.unigram(&cand.lower);
    let (uni_norm, uni_present, casing_match) = match uni_lookup {
        Some((lp, role)) => {
            let norm = ((lp - hdr.uni_logp_min) / uni_span).clamp(0.0, 1.0);
            let bucket = if is_all_lowercase(surface) {
                role.lower_bucket()
            } else if is_title_case(surface) {
                role.title_bucket()
            } else if is_all_uppercase(surface) {
                role.upper_bucket()
            } else {
                0
            };
            (norm, 1.0f32, f32::from(bucket) / 15.0)
        }
        None => (0.0f32, 0.0f32, 0.0f32),
    };

    let prev1_key = if prev1_lower.is_empty() {
        "<s>"
    } else {
        prev1_lower
    };
    let bi_prev1 = model.bigram_lift(prev1_key, &cand.lower);
    let bi_prev2 = if prev2_lower.is_empty() {
        0.0
    } else {
        model.bigram_lift(prev2_lower, &cand.lower)
    };
    let bi_next1 = if next1_lower.is_empty() {
        0.0
    } else {
        model.bigram_lift(&cand.lower, next1_lower)
    };

    let input_has_tr = has_any_turkish_letter(surface);
    let preserves_tr_diacritics = input_has_tr
        && cand.is_strict_valid
        && preserves_explicit_tr_diacritics(surface, &cand.surface);
    let input_upper = starts_uppercase(surface);
    let clean_iv_exact = cand.is_identity
        && cand.is_strict_valid
        && (cand.has_common_pos
            || (cand.has_proper_pos && cand.verified_proper && input_upper)
            || is_acronym_form(surface));
    let proper_match = if cand.has_proper_pos && input_upper {
        if cand.verified_proper {
            1.0
        } else if !cand.has_common_pos {
            0.5
        } else {
            0.0
        }
    } else {
        0.0
    };
    let min_morph_feat = if cand.is_morph_valid {
        1.0 / (1.0 + f32::from(cand.min_morphemes))
    } else {
        0.0
    };
    let morph_cnt_feat = if cand.is_morph_valid {
        (1.0 + f32::from(cand.analysis_count)).ln()
    } else {
        0.0
    };
    let root_uni_norm = if cand.is_morph_valid {
        cand.root_uni_norm
            .max(lookup_root_uni_norm(model, &cand.root, cand.pos_tag))
    } else {
        0.0
    };
    let oov_surface_root_uni_norm = if cand.all_morph_oov {
        root_uni_norm
    } else {
        0.0
    };

    [
        uni_norm,
        uni_present,
        bi_prev1,
        bi_prev2,
        bi_next1,
        if cand.is_identity { 1.0 } else { 0.0 },
        if preserves_tr_diacritics { 1.0 } else { 0.0 },
        if clean_iv_exact { 1.0 } else { 0.0 },
        if clean_iv_exact && sent_has_diacritics {
            1.0
        } else {
            0.0
        },
        f32::from(cand.edit_count),
        if cand.is_morph_valid { 1.0 } else { 0.0 },
        if cand.is_strict_valid { 1.0 } else { 0.0 },
        if cand.has_common_pos { 1.0 } else { 0.0 },
        proper_match,
        min_morph_feat,
        morph_cnt_feat,
        cand.char_harmony_score,
        if cand.is_oov_harmony { 1.0 } else { 0.0 },
        if cand.has_circumflex_diff { 1.0 } else { 0.0 },
        casing_match,
        root_uni_norm,
        oov_surface_root_uni_norm,
        if cand.is_secim_preferred { 1.0 } else { 0.0 },
    ]
}

/// Training hook (`train-hooks`): extracts the exact `DEASC_DENSE_DIM`-element dense feature
/// vector used by the `S4` deasciifier perceptron.
///
/// # Context Contract (Zero Train/Serve Skew)
/// - `prev2_lower` and `prev1_lower` are the **decoded** candidates' `.lower` forms (`""` at BOS).
/// - `next1_lower` **must** be the **raw (un-deasciified) input lookahead**
///   `kokek_core::phonology::kucult(raw_tokens[i + 1])` (or `""` at EOS), **not** the gold or
///   deasciified next token, matching [`deasciify_sentence`]'s exact inference lookahead on
///   dense feature `4` (`bi_next1`).
#[cfg(feature = "train-hooks")]
pub fn extract_deasc_dense_features(
    model: &NormalizationModel,
    surface: &str,
    prev2_lower: &str,
    prev1_lower: &str,
    next1_lower: &str,
    cand: &DeascCandidate,
    sent_has_diacritics: bool,
) -> [f32; DEASC_DENSE_DIM] {
    compute_dense_features(
        model,
        surface,
        prev2_lower,
        prev1_lower,
        next1_lower,
        cand,
        sent_has_diacritics,
    )
}

/// Zero-allocation stack hasher for `S4` sparse contextual perceptron features.
struct SparseKeyBuf {
    buf: [u8; 160],
    len: usize,
}

impl SparseKeyBuf {
    #[inline]
    fn new(tag: &[u8]) -> Self {
        let mut buf = [0u8; 160];
        let n = tag.len().min(160);
        buf[..n].copy_from_slice(&tag[..n]);
        Self { buf, len: n }
    }

    #[inline]
    fn push_field(&mut self, s: &str) {
        if self.len < self.buf.len() {
            self.buf[self.len] = 0x1F;
            self.len += 1;
        }
        let rem = self.buf.len().saturating_sub(self.len);
        let bytes = s.as_bytes();
        let take = bytes.len().min(rem);
        self.buf[self.len..self.len + take].copy_from_slice(&bytes[..take]);
        self.len += take;
    }

    #[inline]
    fn push_u8(&mut self, b: u8) {
        if self.len + 2 <= self.buf.len() {
            self.buf[self.len] = 0x1F;
            self.buf[self.len + 1] = b;
            self.len += 2;
        }
    }

    #[inline]
    fn finish(&self) -> u64 {
        fnv1a_64(&self.buf[..self.len])
    }
}

#[inline]
fn suffix_tail_2(s: &str) -> &str {
    let mut it = s.char_indices().rev();
    let _ = it.next();
    match it.next() {
        Some((idx, _)) => &s[idx..],
        None => s,
    }
}

/// Core zero-allocation `S4` sparse contextual feature emitter shared identically by inference
/// and `train-hooks` training.
pub(crate) fn for_each_sparse_feature(
    surface_lower: &str,
    prev2_lower: &str,
    prev1_lower: &str,
    next1_lower: &str,
    cand: &DeascCandidate,
    mut emit: impl FnMut(u64),
) {
    let p1 = if prev1_lower.is_empty() {
        "<s>"
    } else {
        prev1_lower
    };
    let n1 = if next1_lower.is_empty() {
        "</s>"
    } else {
        next1_lower
    };

    // 1. Direct surface -> candidate lexical bias.
    let mut k = SparseKeyBuf::new(b"DS:sc");
    k.push_field(surface_lower);
    k.push_field(&cand.lower);
    emit(k.finish());

    // 2. Left word + candidate.
    let mut k = SparseKeyBuf::new(b"DS:p1c");
    k.push_field(p1);
    k.push_field(&cand.lower);
    emit(k.finish());

    // 3. Candidate + right word.
    let mut k = SparseKeyBuf::new(b"DS:cn1");
    k.push_field(&cand.lower);
    k.push_field(n1);
    emit(k.finish());

    // 4. Contextual trigram window (prev1, cand, next1).
    let mut k = SparseKeyBuf::new(b"DS:p1cn1");
    k.push_field(p1);
    k.push_field(&cand.lower);
    k.push_field(n1);
    emit(k.finish());

    // 5. Skip-1 left context (prev2, cand).
    if !prev2_lower.is_empty() {
        let mut k = SparseKeyBuf::new(b"DS:p2c");
        k.push_field(prev2_lower);
        k.push_field(&cand.lower);
        emit(k.finish());
    }

    // 6-7. Root-level left/right contextual generalizations.
    if !cand.root.is_empty() {
        let mut k = SparseKeyBuf::new(b"DS:p1r");
        k.push_field(p1);
        k.push_field(&cand.root);
        emit(k.finish());

        let mut k = SparseKeyBuf::new(b"DS:rn1");
        k.push_field(&cand.root);
        k.push_field(n1);
        emit(k.finish());
    }

    // 8. Surface + identity indicator.
    let mut k = SparseKeyBuf::new(b"DS:sc_id");
    k.push_field(surface_lower);
    k.push_u8(u8::from(cand.is_identity));
    emit(k.finish());

    // 9. Coarse 2-char suffix agreement with prev1.
    let mut k = SparseKeyBuf::new(b"DS:sf2");
    k.push_field(suffix_tail_2(&cand.lower));
    k.push_field(suffix_tail_2(p1));
    emit(k.finish());

    // 10-11. Primary POS tag with immediate left/right words.
    if cand.pos_tag != 0 {
        let mut k = SparseKeyBuf::new(b"DS:pos_p1");
        k.push_field(p1);
        k.push_u8(cand.pos_tag);
        emit(k.finish());

        let mut k = SparseKeyBuf::new(b"DS:pos_n1");
        k.push_u8(cand.pos_tag);
        k.push_field(n1);
        emit(k.finish());
    }
}

/// Training hook (`train-hooks`): extracts all `S4` sparse contextual feature hashes for scoring
/// `cand` at `(prev2_lower, prev1_lower, surface, next1_lower)`, appending hashes to `out`.
///
/// Shares the exact same internal emitter as [`deasciify_sentence`], guaranteeing zero train/serve
/// skew.
///
/// # Context Contract (Zero Train/Serve Skew)
/// - `prev2_lower` and `prev1_lower` are the **decoded** candidates' `.lower` forms (`""` at BOS).
/// - `next1_lower` **must** be the **raw (un-deasciified) input lookahead**
///   `kokek_core::phonology::kucult(raw_tokens[i + 1])` (or `""` at EOS), **not** the gold or
///   deasciified next token, matching [`deasciify_sentence`]'s exact inference lookahead on
///   `DS:cn1`, `DS:p1cn1`, `DS:rn1`, and `DS:pos_n1`.
#[cfg(feature = "train-hooks")]
pub fn extract_deasc_sparse_features(
    surface: &str,
    prev2_lower: &str,
    prev1_lower: &str,
    next1_lower: &str,
    cand: &DeascCandidate,
    out: &mut Vec<u64>,
) {
    let surface_lower = lm_lower_token(surface);
    for_each_sparse_feature(
        &surface_lower,
        prev2_lower,
        prev1_lower,
        next1_lower,
        cand,
        |h| out.push(h),
    );
}

#[inline]
fn active_dense_weights(model: &NormalizationModel) -> &[f32] {
    let is_bootstrap = (model.header().flags & FLAG_BOOTSTRAP) != 0;
    let model_dense = model.deasc_dense();
    if !is_bootstrap && model_dense.len() == DEASC_DENSE_DIM {
        model_dense
    } else {
        &DEFAULT_DEASC_DENSE
    }
}

#[derive(Clone, Copy)]
struct StepContext<'a> {
    surface: &'a str,
    surface_lower: &'a str,
    prev2_lower: &'a str,
    prev1_lower: &'a str,
    next1_lower: &'a str,
    sent_has_diacritics: bool,
}

#[inline]
fn score_step(
    model: &NormalizationModel,
    dense_weights: &[f32],
    use_sparse: bool,
    ctx: StepContext<'_>,
    cand: &DeascCandidate,
) -> f32 {
    let dense = compute_dense_features(
        model,
        ctx.surface,
        ctx.prev2_lower,
        ctx.prev1_lower,
        ctx.next1_lower,
        cand,
        ctx.sent_has_diacritics,
    );
    let mut score = 0.0f32;
    for (w, f) in dense_weights.iter().zip(dense.iter()) {
        score += w * f;
    }
    if use_sparse {
        for_each_sparse_feature(
            ctx.surface_lower,
            ctx.prev2_lower,
            ctx.prev1_lower,
            ctx.next1_lower,
            cand,
            |h| {
                score += model.deasc_sparse(h);
            },
        );
    }
    score
}

/// Scores a single [`DeascCandidate`] with the active `S4` model (`deasc_dense` + `deasc_sparse`)
/// so `span_norm.rs` can consume `S4`'s trained deasciification margin with zero code duplication.
#[inline]
#[allow(clippy::too_many_arguments)]
pub(crate) fn score_deasc_candidate(
    model: &NormalizationModel,
    surface: &str,
    surface_lower: &str,
    prev2_lower: &str,
    prev1_lower: &str,
    next1_lower: &str,
    sent_has_diacritics: bool,
    cand: &DeascCandidate,
) -> f32 {
    let dense_weights = active_dense_weights(model);
    let use_sparse = (model.header().flags & FLAG_BOOTSTRAP) == 0
        && model.deasc_dense().len() == DEASC_DENSE_DIM
        && model.header().deasc_sparse_count > 0;
    let ctx = StepContext {
        surface,
        surface_lower,
        prev2_lower,
        prev1_lower,
        next1_lower,
        sent_has_diacritics,
    };
    score_step(model, dense_weights, use_sparse, ctx, cand)
}

#[derive(Clone, Copy)]
struct BeamHyp {
    score: f32,
    prev2_cand: u16,
    prev1_cand: u16,
    backptr: u16,
}

#[inline]
fn cmp_viterbi_beam(a: &BeamHyp, b: &BeamHyp) -> Ordering {
    b.score
        .total_cmp(&a.score)
        .then_with(|| a.prev1_cand.cmp(&b.prev1_cand))
        .then_with(|| a.prev2_cand.cmp(&b.prev2_cand))
}

/// Deasciifies a pre-tokenized sentence using a Beam-8 2nd-order Viterbi decoder combining
/// `kokek-core` morphology with `KKN1` sections `S0..S4`.
pub fn deasciify_sentence(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    tokens: &[&str],
    opts: &DeasciifyOptions,
) -> Vec<String> {
    let n = tokens.len();
    if n == 0 {
        return Vec::new();
    }

    let sent_has_diacritics = tokens.iter().any(|t| has_any_turkish_letter(t));
    let lower_inputs: Vec<String> = tokens.iter().map(|t| lm_lower_token(t)).collect();
    let all_cands: Vec<Vec<DeascCandidate>> = tokens
        .iter()
        .map(|t| generate_deasc_candidates_inner(analyzer, model, t, opts))
        .collect();

    // Fast-path when every token has only 1 candidate.
    if all_cands.iter().all(|c| c.len() == 1) {
        return all_cands
            .into_iter()
            .filter_map(|mut c| c.pop().map(|cand| cand.surface))
            .collect();
    }

    let dense_weights = active_dense_weights(model);
    let use_sparse = (model.header().flags & FLAG_BOOTSTRAP) == 0;

    let mut lattice: Vec<Vec<BeamHyp>> = Vec::with_capacity(n);

    // Step 0: initialize from BOS.
    let next0 = lower_inputs.get(1).map_or("", String::as_str);
    let ctx0 = StepContext {
        surface: tokens[0],
        surface_lower: &lower_inputs[0],
        prev2_lower: "",
        prev1_lower: "",
        next1_lower: next0,
        sent_has_diacritics,
    };
    let mut beam0: Vec<BeamHyp> = all_cands[0]
        .iter()
        .enumerate()
        .map(|(c_idx, cand)| {
            let s = score_step(model, dense_weights, use_sparse, ctx0, cand);
            BeamHyp {
                score: s,
                prev2_cand: u16::MAX,
                prev1_cand: c_idx as u16,
                backptr: 0,
            }
        })
        .collect();
    beam0.sort_by(cmp_viterbi_beam);
    beam0.truncate(BEAM_WIDTH);
    lattice.push(beam0);

    // Steps 1..n: 2nd-order beam transitions over (prev2, prev1, cand).
    for i in 1..n {
        let next_lower = lower_inputs.get(i + 1).map_or("", String::as_str);
        let prev_beam = &lattice[i - 1];
        let mut next_beam: Vec<BeamHyp> =
            Vec::with_capacity(prev_beam.len().saturating_mul(all_cands[i].len()));

        for (b_idx, hyp) in prev_beam.iter().enumerate() {
            let prev2_lower = if i >= 2 && hyp.prev2_cand != u16::MAX {
                all_cands[i - 2]
                    .get(hyp.prev2_cand as usize)
                    .map_or("", |c| c.lower.as_str())
            } else {
                ""
            };
            let prev1_lower = all_cands[i - 1]
                .get(hyp.prev1_cand as usize)
                .map_or("", |c| c.lower.as_str());
            let ctx = StepContext {
                surface: tokens[i],
                surface_lower: &lower_inputs[i],
                prev2_lower,
                prev1_lower,
                next1_lower: next_lower,
                sent_has_diacritics,
            };

            for (c_idx, cand) in all_cands[i].iter().enumerate() {
                let step_score = score_step(model, dense_weights, use_sparse, ctx, cand);
                let total = hyp.score + step_score;
                let state_prev2 = hyp.prev1_cand;
                let state_prev1 = c_idx as u16;

                // Exact 2nd-order Viterbi recombination for identical (prev1, cand) states.
                if let Some(existing) = next_beam
                    .iter_mut()
                    .find(|e| e.prev2_cand == state_prev2 && e.prev1_cand == state_prev1)
                {
                    if total > existing.score {
                        existing.score = total;
                        existing.backptr = b_idx as u16;
                    }
                } else {
                    next_beam.push(BeamHyp {
                        score: total,
                        prev2_cand: state_prev2,
                        prev1_cand: state_prev1,
                        backptr: b_idx as u16,
                    });
                }
            }
        }

        next_beam.sort_by(cmp_viterbi_beam);
        next_beam.truncate(BEAM_WIDTH);
        lattice.push(next_beam);
    }

    // Backtrack from top beam hypothesis at step n - 1.
    let mut chosen_idx = vec![0usize; n];
    let mut cur_beam_pos = 0usize;
    for i in (0..n).rev() {
        if let Some(hyp) = lattice[i].get(cur_beam_pos) {
            chosen_idx[i] = hyp.prev1_cand as usize;
            cur_beam_pos = hyp.backptr as usize;
        }
    }

    chosen_idx
        .into_iter()
        .enumerate()
        .map(|(i, c_idx)| {
            all_cands[i]
                .get(c_idx)
                .map_or_else(|| tokens[i].to_owned(), |c| c.surface.clone())
        })
        .collect()
}

#[inline]
fn is_sentence_boundary_punct(text: &str) -> bool {
    text.starts_with('.') || matches!(text, "!" | "?" | "…")
}

/// Deasciifies raw Turkish `text` while preserving all inter-token whitespace (`"  "`, `"\n"`,
/// `"\t"`) and protected spans (URLs, e-mails, `#hashtags`, `@mentions`, emoticons, numbers,
/// punctuation, symbols) byte-for-byte.
pub fn deasciify_text(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    text: &str,
    opts: &DeasciifyOptions,
) -> String {
    if text.is_empty() {
        return String::new();
    }

    let protected = scan_protected_tokens(text);
    if protected.is_empty() {
        return text.to_owned();
    }

    let mut owned_replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut seg_indices: Vec<usize> = Vec::new();
    let mut seg_words: Vec<&str> = Vec::new();
    let mut prev_end: Option<usize> = None;

    let flush_segment =
        |seg_indices: &mut Vec<usize>,
         seg_words: &mut Vec<&str>,
         owned_replacements: &mut Vec<(usize, usize, String)>| {
            if seg_words.is_empty() {
                return;
            }
            let decoded = deasciify_sentence(analyzer, model, seg_words, opts);
            for (&tok_idx, out_word) in seg_indices.iter().zip(decoded) {
                let tok = protected[tok_idx];
                if out_word != tok.text {
                    owned_replacements.push((tok.start, tok.end, out_word));
                }
            }
            seg_indices.clear();
            seg_words.clear();
        };

    for (idx, tok) in protected.iter().enumerate() {
        if let Some(pe) = prev_end
            && let Some(gap) = text.get(pe..tok.start)
            && gap.contains('\n')
        {
            flush_segment(&mut seg_indices, &mut seg_words, &mut owned_replacements);
        }

        match tok.class {
            TokenClass::Word => {
                seg_indices.push(idx);
                seg_words.push(tok.text);
            }
            TokenClass::Protected => {
                if is_sentence_boundary_punct(tok.text) {
                    flush_segment(&mut seg_indices, &mut seg_words, &mut owned_replacements);
                }
            }
        }
        prev_end = Some(tok.end);
    }
    flush_segment(&mut seg_indices, &mut seg_words, &mut owned_replacements);

    if owned_replacements.is_empty() {
        return text.to_owned();
    }

    let slices: Vec<(usize, usize, &str)> = owned_replacements
        .iter()
        .map(|(s, e, rep)| (*s, *e, rep.as_str()))
        .collect();
    splice_tokens(text, &protected, &slices)
}
