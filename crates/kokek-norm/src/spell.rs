//! Language-model and context-ranked Turkish spellchecker (`check_spelling`, `suggest`,
//! `suggest_in_context`) over `kokek-core` morphology and `KKN1` sections `S0`, `S1`, `S3`, `S5`.
//!
//! Combines `Analyzer::suggest`, `S5` consonant-skeleton vowel-drop recovery, and single-word
//! contextual diacritic restoration, enforces always-on `Vulgar` suppression (ADR-0006), and
//! re-ranks candidates by calibrated edit distance, `S0` unigram frequency, `S1` left/right
//! bigram lift, and morphological simplicity.

use std::cmp::Ordering;

use kokek_core::phonology::{ascii_katla, kucult};
use kokek_core::{AnalysisMode, Analyzer, Pos, SuggestBudget};

use crate::char_harmony::has_ascii_ambiguous_letter;
use crate::deasciify::{DeasciifyOptions, generate_deasc_candidates_inner};
use crate::kkn1::NormalizationModel;
use crate::span_norm::{
    apply_case_like, consonant_skeleton_inner, is_pure_vowel_drop, starts_uppercase,
};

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
    (0.90 * inserted + 0.25 * diac_diffs).clamp(0.85, 2.25)
}

#[inline]
fn normalize_ctx_word(w: &str) -> Option<String> {
    if w.is_empty() || !w.chars().any(char::is_alphabetic) {
        return None;
    }
    Some(kucult(w))
}

const ASCII_SKEL_CONSONANTS: [char; 21] = [
    'b', 'c', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'm', 'n', 'p', 'q', 'r', 's', 't', 'v', 'w', 'x',
    'y', 'z',
];

#[inline]
fn is_tr_diacritic_pair(a: char, b: char) -> bool {
    matches!(
        (a, b),
        ('c', 'ç')
            | ('ç', 'c')
            | ('g', 'ğ')
            | ('ğ', 'g')
            | ('i', 'ı')
            | ('ı', 'i')
            | ('o', 'ö')
            | ('ö', 'o')
            | ('s', 'ş')
            | ('ş', 's')
            | ('u', 'ü')
            | ('ü', 'u')
    )
}

#[inline]
fn is_tr_voicing_pair(a: char, b: char) -> bool {
    matches!(
        (a, b),
        ('p', 'b')
            | ('b', 'p')
            | ('t', 'd')
            | ('d', 't')
            | ('k', 'g')
            | ('g', 'k')
            | ('k', 'ğ')
            | ('ğ', 'k')
            | ('ç', 'c')
            | ('c', 'ç')
    )
}

#[inline]
fn is_tr_q_neighbor(a: char, b: char) -> bool {
    let nbs: &[char] = match a {
        'q' => &['w', 'a'],
        'w' => &['q', 'e', 'a', 's'],
        'e' => &['w', 'r', 's', 'd'],
        'r' => &['e', 't', 'd', 'f'],
        't' => &['r', 'y', 'f', 'g'],
        'y' => &['t', 'u', 'g', 'h'],
        'u' => &['y', 'ı', 'h', 'j'],
        'ı' => &['u', 'o', 'j', 'k'],
        'o' => &['ı', 'p', 'k', 'l'],
        'p' => &['o', 'ğ', 'l', 'ş'],
        'ğ' => &['p', 'ü', 'ş', 'i'],
        'ü' => &['ğ', 'i'],
        'a' => &['q', 'w', 's', 'z'],
        's' => &['w', 'e', 'a', 'd', 'z', 'x'],
        'd' => &['e', 'r', 's', 'f', 'x', 'c'],
        'f' => &['r', 't', 'd', 'g', 'c', 'v'],
        'g' => &['t', 'y', 'f', 'h', 'v', 'b'],
        'h' => &['y', 'u', 'g', 'j', 'b', 'n'],
        'j' => &['u', 'ı', 'h', 'k', 'n', 'm'],
        'k' => &['ı', 'o', 'j', 'l', 'm', 'ö'],
        'l' => &['o', 'p', 'k', 'ş', 'ö', 'ç'],
        'ş' => &['p', 'ğ', 'l', 'i', 'ç'],
        'i' => &['ğ', 'ü', 'ş'],
        'z' => &['a', 's', 'x'],
        'x' => &['s', 'd', 'z', 'c'],
        'c' => &['d', 'f', 'x', 'v'],
        'v' => &['f', 'g', 'c', 'b'],
        'b' => &['g', 'h', 'v', 'n'],
        'n' => &['h', 'j', 'b', 'm'],
        'm' => &['j', 'k', 'n', 'ö'],
        'ö' => &['k', 'l', 'm', 'ç'],
        'ç' => &['l', 'ş', 'ö'],
        _ => &[],
    };
    nbs.contains(&b)
}

/// Exact Turkish weighted Damerau-Levenshtein distance matching `kokek-core::suggest` costs
/// (`0.25` diacritic, `0.50` voicing, `0.60` Q-neighbor, `0.80` transposition, `1.00` edit).
/// Returns `(int_dl, weighted_cost)` using integer-scaled units (1 unit = 0.05), stack-allocated
/// with zero heap allocations for words up to 64 characters.
fn weighted_tr_distance(src_lower_chars: &[char], tgt_lower: &str) -> (usize, f32) {
    const MAX_LEN: usize = 64;
    let m = src_lower_chars.len();
    let mut bc = ['\0'; MAX_LEN];
    let mut n = 0usize;
    for ch in tgt_lower.chars() {
        if n >= MAX_LEN {
            return (99, 99.0);
        }
        bc[n] = ch;
        n += 1;
    }
    if m > MAX_LEN || m.abs_diff(n) > 2 {
        let diff = m.abs_diff(n);
        return (diff, diff as f32);
    }
    const INF: u16 = 1000;
    let mut prev2 = [INF; MAX_LEN + 1];
    let mut prev1 = [INF; MAX_LEN + 1];
    let mut curr = [INF; MAX_LEN + 1];
    let mut dl_p2 = [99u8; MAX_LEN + 1];
    let mut dl_p1 = [99u8; MAX_LEN + 1];
    let mut dl_c = [99u8; MAX_LEN + 1];
    for j in 0..=n {
        prev1[j] = (j as u16) * 20;
        dl_p1[j] = j as u8;
    }

    for i in 1..=m {
        curr[0] = (i as u16) * 20;
        dl_c[0] = i as u8;
        let ca = src_lower_chars[i - 1];
        for j in 1..=n {
            let cb = bc[j - 1];
            let (sub_w, sub_u) = if ca == cb {
                (0u16, 0u8)
            } else if is_tr_diacritic_pair(ca, cb) {
                (5, 1)
            } else if is_tr_voicing_pair(ca, cb) {
                (10, 1)
            } else if is_tr_q_neighbor(ca, cb) {
                (12, 1)
            } else {
                (20, 1)
            };
            let mut best_w = (prev1[j] + 20)
                .min(curr[j - 1] + 20)
                .min(prev1[j - 1] + sub_w);
            let mut best_u = dl_p1[j]
                .saturating_add(1)
                .min(dl_c[j - 1].saturating_add(1))
                .min(dl_p1[j - 1].saturating_add(sub_u));
            if i > 1 && j > 1 && ca == bc[j - 2] && src_lower_chars[i - 2] == cb {
                best_w = best_w.min(prev2[j - 2] + 16);
                best_u = best_u.min(dl_p2[j - 2].saturating_add(1));
            }
            curr[j] = best_w;
            dl_c[j] = best_u;
        }
        std::mem::swap(&mut prev2, &mut prev1);
        std::mem::swap(&mut prev1, &mut curr);
        std::mem::swap(&mut dl_p2, &mut dl_p1);
        std::mem::swap(&mut dl_p1, &mut dl_c);
    }
    (usize::from(dl_p1[n]), f32::from(prev1[n]) / 20.0)
}

/// Probes `S5` consonant skeletons at 0-edit and (when `allow_edit1_skel`) 1-edit skeleton
/// distance (~7 us) to recover both pure vowel-drop typos (`karşmda` → `karşımda`) and `edit2`
/// typos with 1 consonant edit + vowel edit (`berabte` → `berabere`, `efzik` → `efelik`),
/// validating each hit by exact Turkish weighted Damerau-Levenshtein distance (`dl <= 2 && w <= 2.05`).
fn probe_s5_skeleton_neighbors(
    model: &NormalizationModel,
    word: &str,
    src_chars: &[char],
    allow_edit1_skel: bool,
    pool: &mut Vec<RawCandidate>,
) {
    let skel = consonant_skeleton_inner(word);
    let sc: Vec<char> = skel.chars().collect();
    if sc.len() < 2 {
        return;
    }

    let check_skel = |sk: &str, exact_skel: bool, pool: &mut Vec<RawCandidate>| {
        for target_lo in model.consonant_skeleton_candidates(sk) {
            if target_lo.contains(char::is_whitespace) {
                continue;
            }
            let cased = apply_case_like(word, target_lo);
            if exact_skel && is_pure_vowel_drop(word, &cased) {
                let dist = skeleton_edit_distance(word, &cased);
                push_candidate(pool, cased, dist, true);
            } else {
                let (dl, wdist) = weighted_tr_distance(src_chars, target_lo);
                if (1..=2).contains(&dl) && wdist <= 2.05 {
                    push_candidate(pool, cased, wdist, false);
                }
            }
        }
    };

    // 0-edit skeleton match
    check_skel(&skel, true, pool);

    if !allow_edit1_skel || !(3..=10).contains(&sc.len()) {
        return;
    }

    let mut buf = String::with_capacity(sc.len() + 2);
    // 1. Skeleton deletions (skip if resulting skeleton < 3 chars)
    if sc.len() >= 4 {
        for i in 0..sc.len() {
            buf.clear();
            for (k, &c) in sc.iter().enumerate() {
                if k != i {
                    buf.push(c);
                }
            }
            check_skel(&buf, false, pool);
        }
    }
    // 2. Skeleton adjacent transpositions
    for i in 0..sc.len() - 1 {
        if sc[i] == sc[i + 1] {
            continue;
        }
        buf.clear();
        for (k, &c) in sc.iter().enumerate() {
            if k == i {
                buf.push(sc[i + 1]);
            } else if k == i + 1 {
                buf.push(sc[i]);
            } else {
                buf.push(c);
            }
        }
        check_skel(&buf, false, pool);
    }
    // 3. Skeleton consonant substitutions (and pos-0 vowel/consonant)
    for i in 0..sc.len() {
        let orig = sc[i];
        let alpha: &[char] = if i == 0 {
            &[
                'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p',
                'r', 's', 't', 'u', 'v', 'y', 'z',
            ]
        } else {
            &ASCII_SKEL_CONSONANTS
        };
        for &rep in alpha {
            if rep == orig {
                continue;
            }
            buf.clear();
            for (k, &c) in sc.iter().enumerate() {
                buf.push(if k == i { rep } else { c });
            }
            check_skel(&buf, false, pool);
        }
    }
    // 4. Skeleton consonant insertions
    for i in 0..=sc.len() {
        for &ins in &ASCII_SKEL_CONSONANTS {
            buf.clear();
            for &c in &sc[..i] {
                buf.push(c);
            }
            buf.push(ins);
            for &c in &sc[i..] {
                buf.push(c);
            }
            check_skel(&buf, false, pool);
        }
    }
}

#[inline]
fn pure_diacritic_edit_count_fast(
    src_ascii: &str,
    src_lower: &str,
    cand_lower: &str,
) -> Option<usize> {
    if ascii_katla(cand_lower) != src_ascii {
        return None;
    }
    if src_lower == cand_lower {
        return Some(0);
    }
    let diffs = src_lower
        .chars()
        .zip(cand_lower.chars())
        .filter(|(a, b)| a != b)
        .count();
    Some(diffs)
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

/// Maps Turkish weighted Damerau-Levenshtein distance, exact integer edit count (`int_dl`),
/// and signed character length difference (`len_diff = cand_len - src_len`) into a calibrated
/// Bayesian noisy-channel log-likelihood penalty:
/// - exact matches receive `+2.80`,
/// - pure diacritic restorations stay tightly clustered (`+0.50`),
/// - single edits (`int_dl == 1`) separate high-likelihood channels (transposition `1/(L-1)`,
///   Q-keyboard neighbors, deletions from intended word `len_diff > 0` with `1/L` likelihood)
///   from low-likelihood channels (insertions `len_diff < 0` and general substitutions `1/(29*L)`),
/// - two-edit candidates (`int_dl >= 2`, including multi-sub edits like `0.25 + 0.60 = 0.85` whose
///   weighted cost is `<= 1.00`) receive a clean edit-2 step with length-asymmetry adjustment.
#[inline]
fn calibrated_distance_penalty(
    src_ascii: &str,
    src_lower: &str,
    cand: &RawCandidate,
    int_dl: usize,
    len_diff: isize,
) -> f32 {
    if cand.distance == 0.0 {
        return 2.80;
    }
    if let Some(k) = pure_diacritic_edit_count_fast(src_ascii, src_lower, &cand.lower) {
        if k == 0 {
            return 2.80;
        }
        return 0.50;
    }
    let d = cand.distance;
    if int_dl == 1 {
        if d <= 0.52 {
            // Turkish voicing pair (`p/b`, `t/d`, `k/g`, `k/ğ`).
            -3.10
        } else if d <= 0.65 {
            // Turkish Q-keyboard neighbor substitution.
            -2.10
        } else if d <= 0.85 {
            // Adjacent transposition (`1 / (L - 1)` channel likelihood).
            -1.75
        } else if len_diff > 0 {
            // 1-char deletion from intended word (candidate is longer: `1 / L` likelihood).
            -2.35
        } else if len_diff < 0 {
            // 1-char insertion into intended word (candidate is shorter: `1 / (29 * L)`).
            -4.05
        } else {
            // General non-Q single-character substitution (`1 / (29 * L)`).
            -4.15
        }
    } else {
        let base = -6.35 - 3.15 * (d - 1.0).max(0.0);
        if len_diff > 0 {
            base + 1.90
        } else if len_diff < 0 {
            base - 0.95 * ((-len_diff) as f32)
        } else {
            base
        }
    }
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

    let pool_cap = max_results.saturating_mul(6).clamp(24, 36);
    let mut pool: Vec<RawCandidate> = Vec::with_capacity(pool_cap + 8);

    // 1. Morphological weighted Damerau-Levenshtein + Q-keyboard candidates from `kokek-core`.
    for s in analyzer.suggest(word, pool_cap) {
        push_candidate(&mut pool, s.word, s.distance, false);
    }

    let hdr = model.header();
    let uni_span = (hdr.uni_logp_max - hdr.uni_logp_min).max(1.0);
    let src_lower = kucult(word);
    let src_ascii = ascii_katla(&src_lower);
    let has_exact_match = pool.iter().any(|c| c.distance == 0.0);
    let has_pure_diacritic = !has_exact_match
        && pool.iter().any(|c| {
            pure_diacritic_edit_count_fast(&src_ascii, &src_lower, &c.lower).is_some_and(|k| k > 0)
        });

    let mut le1_count = 0usize;
    let mut best_le1_uni = 0.0f32;
    if !has_exact_match && !has_pure_diacritic {
        for c in &pool {
            if c.distance <= 1.001 {
                le1_count += 1;
                if let Some((lp, _)) = model.unigram(&c.lower) {
                    let u = ((lp - hdr.uni_logp_min) / uni_span).clamp(0.0, 1.0);
                    if u > best_le1_uni {
                        best_le1_uni = u;
                    }
                }
            }
        }
        // 1b. Relaxed early-exit rescue ONLY when every `<= 1.00` hit returned by standard
        //     `suggest()` is OOV or ultra-rare (`uni_norm < 0.08`) in `S0`: completes
        //     `near_letters` + bounded Stage 2a (`1,400` DFS nodes) to recover `edit2` gold
        //     clipped by OOV decoys while leaving ~93% of `qkey`/`edit1` queries untouched.
        if le1_count > 0 && best_le1_uni < 0.08 {
            let budget = SuggestBudget {
                max_cost: 2.0,
                max_dfs_nodes: 2_000,
                relax_early_exit: true,
                relaxed_stage2_nodes: 1_400,
            };
            for s in analyzer.suggest_with_budget(word, pool_cap, budget) {
                push_candidate(&mut pool, s.word, s.distance, false);
            }
        }
    }

    let src_chars: Vec<char> = src_lower.chars().collect();
    let src_first = src_chars.first().copied();
    let src_last = src_chars.last().copied();

    // 2. Fast zero-extra-byte `S5` consonant-skeleton probe:
    //    - Skipped completely on exact matches and pure-diacritic queries (all vowels intact!).
    //    - 0-edit skeleton probe (`< 1 us`) runs for pure vowel drops (`karşmda` → `karşımda`).
    //    - 1-edit skeleton probe runs ONLY on `edit2` / OOV-decoy queries (`le1_count == 0 || best_le1_uni < 0.08`),
    //      avoiding ~20 redundant uncached `Strict` analyses per `qkey`/`edit1` query!
    if !has_exact_match && !has_pure_diacritic && src_chars.len() >= 3 {
        let allow_edit1_skel = le1_count == 0 || best_le1_uni < 0.08;
        probe_s5_skeleton_neighbors(model, word, &src_chars, allow_edit1_skel, &mut pool);
    }

    // 3. Single-word contextual diacritic restoration candidates for real-word ASCII homographs
    //    in context (`"iyi aksamlar"` -> `"akşamlar"`) or extreme multi-diacritic OOV words
    //    (`>= 8` ASCII-ambiguous letters exceeding Layer A's 2.00 cost cap, or empty pool).
    let has_context = left_ctx.is_some() || right_ctx.is_some();
    let extreme_multi_diac = !has_exact_match
        && !has_pure_diacritic
        && (pool.is_empty()
            || word
                .chars()
                .filter(|c| {
                    matches!(
                        c,
                        'c' | 'C' | 'g' | 'G' | 'i' | 'I' | 'o' | 'O' | 's' | 'S' | 'u' | 'U'
                    )
                })
                .count()
                >= 8);
    if ((has_context && has_exact_match) || extreme_multi_diac) && has_ascii_ambiguous_letter(word)
    {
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

    let input_upper = starts_uppercase(word);

    let mut ranked: Vec<SpellSuggestion> = Vec::with_capacity(pool.len());
    for cand in pool {
        let uni_hit = model
            .unigram(&cand.lower)
            .or_else(|| split_apostrophe(&cand.lower).and_then(|(stem, _)| model.unigram(stem)));
        let (uni_norm, uni_present) = match uni_hit {
            Some((lp, _)) => (((lp - hdr.uni_logp_min) / uni_span).clamp(0.0, 1.0), 1.0f32),
            None => (0.0f32, 0.0f32),
        };

        // Single-pass `Strict` analysis per candidate: verifies `S5` candidates, enforces
        // always-on `Vulgar` suppression (ADR-0006), and computes root-unigram fallback + morph bonus.
        let strict = analyzer.analyze_with_mode(&cand.word, AnalysisMode::Strict);
        if cand.from_skeleton && strict.is_empty() && uni_present == 0.0 {
            continue;
        }

        let mut has_vulgar = false;
        let mut has_common_pos = false;
        let mut has_abbrev = false;
        let mut has_verified_proper = false;
        let mut min_morphemes = u8::MAX;
        let mut best_root_uni = 0.0f32;
        for a in &strict {
            if analyzer.is_vulgar_analysis(a) {
                has_vulgar = true;
                continue;
            }
            if !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation) {
                has_common_pos = true;
            } else if a.pos == Pos::Abbreviation {
                has_abbrev = true;
            } else if a.pos == Pos::ProperNoun && !has_verified_proper {
                has_verified_proper = analyzer
                    .proper_headword(&a.root)
                    .is_some_and(|h| h.verified);
            }
            min_morphemes = min_morphemes.min(a.morphemes.len().min(u8::MAX as usize) as u8);
            // For verbs, prefer the infinitive form (`elemek`, `eleştirmek`, `vermek`) over the
            // bare stem (`ele` collides with `el+e`, `as` with noun `as`, `yaz` with "summer").
            let root_lp = if a.pos == Pos::Verb {
                verb_infinitive_uni(model, &a.root)
                    .or_else(|| model.unigram(&a.root).map(|(lp, _)| lp))
            } else {
                model.unigram(&a.root).map(|(lp, _)| lp)
            };
            if let Some(lp) = root_lp {
                let rn = ((lp - hdr.uni_logp_min) / uni_span).clamp(0.0, 1.0);
                if rn > best_root_uni {
                    best_root_uni = rn;
                }
            }
        }

        if cand.word != word && has_vulgar && !has_common_pos {
            continue;
        }

        // Unverified Tier-1 proper nouns (`proper-from-corpus.dict`) are penalized when unattested
        // in S0 (`Psliyeler`), while S0-attested capitalized proper nouns (`Oyak`) and valid
        // abbreviations (`TBMM`, `TDK`, `NATO`) are preserved without penalty.
        let morph_bonus = if has_common_pos {
            0.68 + 0.15 / (1.0 + f32::from(min_morphemes))
        } else if has_abbrev {
            if input_upper { 0.25 } else { -0.25 }
        } else if !strict.is_empty() && !has_verified_proper {
            if input_upper && uni_present > 0.0 {
                0.15
            } else {
                -2.60
            }
        } else if !strict.is_empty() && !input_upper {
            -0.85
        } else if !strict.is_empty() {
            0.20
        } else {
            -1.10
        };

        let (int_dl, _) = if cand.distance == 0.0 {
            (0, 0.0)
        } else {
            weighted_tr_distance(&src_chars, &cand.lower)
        };
        let mut cand_chars_len = 0usize;
        let mut cand_first = None;
        let mut cand_last = None;
        for ch in cand.lower.chars() {
            if cand_first.is_none() {
                cand_first = Some(ch);
            }
            cand_last = Some(ch);
            cand_chars_len += 1;
        }
        let len_diff = cand_chars_len as isize - src_chars.len() as isize;
        let boundary_bonus = if src_first.is_some() && src_first == cand_first {
            0.35
        } else {
            0.0
        } + if src_last.is_some() && src_last == cand_last {
            0.15
        } else {
            0.0
        };

        let dist_pen = calibrated_distance_penalty(&src_ascii, &src_lower, &cand, int_dl, len_diff);

        // Positive-only context collocation boost: never penalize rare inflected words for
        // missing a pruned S1 bigram entry!
        let left_lift = match left_ctx {
            Some(prev) => model.bigram_lift(prev, &cand.lower).clamp(0.0, 3.50),
            None => 0.0,
        };
        let right_lift = match right_ctx {
            Some(next) => model.bigram_lift(&cand.lower, next).clamp(0.0, 3.50),
            None => 0.0,
        };

        let skel_bonus = if cand.from_skeleton { 0.20 } else { 0.0 };
        let root_w = if uni_present == 0.0 { 0.85 } else { 1.10 };
        let lm_prior = 2.90 * uni_norm
            + 1.10 * uni_norm * uni_norm
            + 3.45 * uni_present
            + root_w * best_root_uni;

        let score = dist_pen
            + lm_prior
            + 1.12 * (left_lift + right_lift)
            + morph_bonus
            + boundary_bonus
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
