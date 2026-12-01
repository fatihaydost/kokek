//! Language-model and context-ranked Turkish spellchecker (`check_spelling`, `suggest`,
//! `suggest_in_context`) over `kokek-core` morphology and `KKN1` sections `S0`, `S1`, `S3`, `S5`.
//!
//! Combines `Analyzer::suggest`, `S5` consonant-skeleton vowel-drop recovery, and single-word
//! contextual diacritic restoration, enforces always-on `Vulgar` suppression (ADR-0006), and
//! re-ranks candidates by calibrated edit distance, `S0` unigram frequency, `S1` left/right
//! bigram lift, and morphological simplicity.

use std::cmp::Ordering;

use kokek_core::phonology::{ascii_katla, kucult};
use kokek_core::{AnalysisMode, Analyzer, Pos};

use crate::char_harmony::has_ascii_ambiguous_letter;
use crate::deasciify::{DeasciifyOptions, generate_deasc_candidates_inner};
use crate::kkn1::NormalizationModel;
use crate::span_norm::{apply_case_like, consonant_skeleton_inner, starts_uppercase};

/// Single ranked spelling suggestion returned by [`crate::Normalizer::suggest`] and
/// [`crate::Normalizer::suggest_in_context`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpellSuggestion {
    /// Suggested Turkish surface form preserving the input's casing style.
    pub word: String,
    /// Weighted Damerau-Levenshtein / diacritic edit distance from the queried word (`0.0` for exact matches).
    pub distance: f32,
    /// Combined language-model, context, and edit-distance ranking score (higher is better).
    pub score: f32,
}

#[inline]
fn split_apostrophe(s: &str) -> Option<(&str, &str)> {
    let idx = s.find(['\'', '’'])?;
    if idx == 0 {
        return None;
    }
    let ch_len = s[idx..].chars().next()?.len_utf8();
    let stem = &s[..idx];
    let tail = &s[idx + ch_len..];
    if tail.is_empty() {
        None
    } else {
        Some((stem, tail))
    }
}

#[inline]
fn is_model_foreign_or_brand(model: &NormalizationModel, lower_ascii: &str) -> bool {
    model.is_foreign_keep(lower_ascii)
        || model
            .unigram(lower_ascii)
            .is_some_and(|(_, role)| role.is_foreign_keep())
        || model.canonical_brand(lower_ascii).is_some()
}

/// Checks whether `word` is an orthographically valid Turkish word, verified apostrophe-inflected
/// proper noun, recognized foreign-keep/brand token, or numeric token.
pub fn check_spelling(analyzer: &Analyzer, model: &NormalizationModel, word: &str) -> bool {
    let trimmed = word.trim();
    if trimmed.is_empty() || trimmed != word {
        return false;
    }

    // Pure numeric tokens (`2026`, `12:30`, `3,14`, `1.000`).
    if word
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ':' | '-' | '%'))
        && word.chars().any(|c| c.is_ascii_digit())
    {
        return true;
    }

    if !word.chars().any(char::is_alphabetic) {
        return false;
    }

    let strict = analyzer.analyze_with_mode(word, AnalysisMode::Strict);
    let upper = starts_uppercase(word);
    if strict.iter().any(|a| {
        if a.pos != Pos::ProperNoun {
            true
        } else {
            upper
                || analyzer
                    .proper_headword(&a.root)
                    .is_some_and(|h| h.verified)
        }
    }) {
        return true;
    }

    let lower_ascii = ascii_katla(word);
    if is_model_foreign_or_brand(model, &lower_ascii) {
        return true;
    }

    if let Some((stem, tail)) = split_apostrophe(word) {
        let stem_ascii = ascii_katla(stem);
        if is_model_foreign_or_brand(model, &stem_ascii)
            && tail.chars().all(char::is_alphabetic)
            && !tail.is_empty()
        {
            return true;
        }
    }

    false
}

struct RawCandidate {
    word: String,
    lower: String,
    distance: f32,
    from_skeleton: bool,
}

fn push_candidate(pool: &mut Vec<RawCandidate>, word: String, distance: f32, from_skeleton: bool) {
    if let Some(existing) = pool.iter_mut().find(|c| c.word == word) {
        if distance < existing.distance {
            existing.distance = distance;
        }
        existing.from_skeleton |= from_skeleton;
        return;
    }
    let lower = kucult(&word);
    pool.push(RawCandidate {
        word,
        lower,
        distance,
        from_skeleton,
    });
}

#[inline]
fn skeleton_edit_distance(source: &str, target: &str) -> f32 {
    let sc: Vec<char> = kucult(source).chars().collect();
    let tc: Vec<char> = kucult(target).chars().collect();
    let inserted = tc.len().saturating_sub(sc.len()) as f32;
    let diac_diffs = sc.iter().filter(|&&c| !tc.contains(&c)).count() as f32;
    (0.45 * inserted + 0.25 * diac_diffs).clamp(0.40, 2.25)
}

#[inline]
fn normalize_ctx_word(w: &str) -> Option<String> {
    if w.is_empty() || !w.chars().any(char::is_alphabetic) {
        return None;
    }
    Some(kucult(w))
}

fn suggest_core(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    word: &str,
    left_ctx: Option<&str>,
    right_ctx: Option<&str>,
    max_results: usize,
) -> Vec<SpellSuggestion> {
    if max_results == 0 || word.trim().is_empty() {
        return Vec::new();
    }

    let pool_cap = max_results.saturating_mul(4).clamp(16, 48);
    let mut pool: Vec<RawCandidate> = Vec::with_capacity(pool_cap + 8);

    // 1. Morphological weighted Damerau-Levenshtein + Q-keyboard candidates from `kokek-core`.
    for s in analyzer.suggest(word, pool_cap) {
        push_candidate(&mut pool, s.word, s.distance, false);
    }

    let has_exact_match = pool.iter().any(|c| c.distance == 0.0);

    // 2. `S5` consonant-skeleton candidates for vowel-dropped typos (`karşmda` → `karşımda`).
    //    Lexicon/unigram verification is deferred to the single-pass scoring loop below to avoid
    //    redundant uncached `Strict` analyses.
    if !has_exact_match && word.chars().count() >= 3 {
        let skel = consonant_skeleton_inner(word);
        if skel.len() >= 2 {
            for target_lo in model.consonant_skeleton_candidates(&skel) {
                if target_lo.contains(char::is_whitespace) {
                    continue;
                }
                let cased = apply_case_like(word, target_lo);
                let dist = skeleton_edit_distance(word, &cased);
                push_candidate(&mut pool, cased, dist, true);
            }
        }
    }

    // 3. Single-word contextual diacritic restoration candidates not yet in the pool.
    //    Runs for all OOV words and also in contextual mode (`left_ctx`/`right_ctx` present) to
    //    catch real-word ASCII homograph errors (e.g., `"iyi aksamlar"` -> `"akşamlar"`).
    //    Uses `known_words_only: true` so `S2` OOV char-harmony Viterbi never runs only to be
    //    discarded on non-diacritic typos.
    let has_context = left_ctx.is_some() || right_ctx.is_some();
    if (!has_exact_match || has_context) && has_ascii_ambiguous_letter(word) {
        let deasc_opts = DeasciifyOptions {
            known_words_only: true,
            ..DeasciifyOptions::default()
        };
        for cand in generate_deasc_candidates_inner(analyzer, model, word, &deasc_opts) {
            if cand.is_identity || !cand.is_morph_valid {
                continue;
            }
            let dist = (0.25 * f32::from(cand.edit_count)).max(0.25);
            push_candidate(&mut pool, cand.surface, dist, false);
        }
    }

    let hdr = model.header();
    let uni_span = (hdr.uni_logp_max - hdr.uni_logp_min).max(1.0);
    let input_upper = starts_uppercase(word);

    let mut ranked: Vec<SpellSuggestion> = Vec::with_capacity(pool.len());
    for cand in pool {
        let uni_hit = model
            .unigram(&cand.lower)
            .or_else(|| split_apostrophe(&cand.lower).and_then(|(stem, _)| model.unigram(stem)));

        // Single-pass `Strict` analysis per candidate: verifies `S5` candidates, enforces
        // always-on `Vulgar` suppression (ADR-0006), and computes morphological bonus in one call.
        let strict = analyzer.analyze_with_mode(&cand.word, AnalysisMode::Strict);
        if cand.from_skeleton && strict.is_empty() && uni_hit.is_none() {
            continue;
        }

        let mut has_vulgar = false;
        let mut has_common_pos = false;
        let mut has_verified_proper = false;
        let mut min_morphemes = u8::MAX;
        for a in &strict {
            if analyzer.is_vulgar_analysis(a) {
                has_vulgar = true;
                continue;
            }
            if !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation) {
                has_common_pos = true;
            } else if a.pos == Pos::ProperNoun && !has_verified_proper {
                has_verified_proper = analyzer
                    .proper_headword(&a.root)
                    .is_some_and(|h| h.verified);
            }
            min_morphemes = min_morphemes.min(a.morphemes.len().min(u8::MAX as usize) as u8);
        }

        if cand.word != word && has_vulgar && !has_common_pos {
            continue;
        }

        let morph_bonus = if has_common_pos {
            0.45 + 0.25 / (1.0 + f32::from(min_morphemes))
        } else if !strict.is_empty() && !has_verified_proper && !input_upper {
            -0.85
        } else if !strict.is_empty() {
            0.15
        } else {
            -0.50
        };

        let (uni_norm, uni_present) = match uni_hit {
            Some((lp, _)) => (((lp - hdr.uni_logp_min) / uni_span).clamp(0.0, 1.0), 1.0f32),
            None => (0.0f32, 0.0f32),
        };

        let left_lift = match left_ctx {
            Some(prev) => model.bigram_lift(prev, &cand.lower),
            None => 0.0,
        };
        let right_lift = match right_ctx {
            Some(next) => model.bigram_lift(&cand.lower, next),
            None => 0.0,
        };

        let exact_bonus = if cand.distance == 0.0 { 4.0 } else { 0.0 };
        let skel_bonus = if cand.from_skeleton { 0.35 } else { 0.0 };

        let score = -2.60 * cand.distance
            + 3.50 * uni_norm
            + 0.75 * uni_present
            + 0.95 * left_lift
            + 0.95 * right_lift
            + morph_bonus
            + exact_bonus
            + skel_bonus;

        ranked.push(SpellSuggestion {
            word: cand.word,
            distance: cand.distance,
            score,
        });
    }

    ranked.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.distance.total_cmp(&b.distance))
            .then_with(|| cmp_str_deterministic(&a.word, &b.word))
    });
    ranked.truncate(max_results);
    ranked
}

#[inline]
fn cmp_str_deterministic(a: &str, b: &str) -> Ordering {
    a.cmp(b)
}

/// Returns up to `max_results` LM-ranked spelling suggestions for an isolated `word`.
pub fn suggest(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    word: &str,
    max_results: usize,
) -> Vec<SpellSuggestion> {
    suggest_core(analyzer, model, word, None, None, max_results)
}

/// Returns up to `max_results` LM + context-ranked spelling suggestions for `words[index]`,
/// incorporating left and right `S1` bigram lifts from adjacent lexical tokens in `words`.
pub fn suggest_in_context(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    words: &[&str],
    index: usize,
    max_results: usize,
) -> Vec<SpellSuggestion> {
    let Some(&word) = words.get(index) else {
        return Vec::new();
    };
    let left_ctx = if index > 0 {
        words[..index]
            .iter()
            .rev()
            .find_map(|w| normalize_ctx_word(w))
    } else {
        None
    };
    let right_ctx = words
        .get(index + 1..)
        .and_then(|tail| tail.iter().find_map(|w| normalize_ctx_word(w)));
    suggest_core(
        analyzer,
        model,
        word,
        left_ctx.as_deref(),
        right_ctx.as_deref(),
        max_results,
    )
}
