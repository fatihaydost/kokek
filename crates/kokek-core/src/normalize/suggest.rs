//! Zero-extra-byte, zero-dependency, WASM-compatible Turkish spelling suggester
//! (`Analyzer::suggest`).
//!
//! Operates directly over the existing zero-copy `KKL1` lexicon (`CompiledLexicon` +
//! `OverlayLexicon`) and static CSR morphotactic automaton (`automaton::table`) with:
//!
//! 1. **Fast Path (Layer 0):** Valid Tier-2 words return `[Suggestion { word, distance: 0.0 }]`.
//! 2. **Layer A (Diacritic Restoration):** Full diacritic repair via `analyze_ascii` +
//!    `analiz_yuzeyi` (`0.25` per diacritic change).
//! 3. **Layer B (Weighted Damerau-Levenshtein + Morphotactic Verification, max cost `2.0`):**
//!    - **B1:** Fast 1-edit neighborhood probe (deletions, transpositions, Turkish Q-keyboard
//!      substitutions, and position-0 edits).
//!    - **B2:** LCP-pruned virtual-trie scan with exponential gallop subtree skipping over
//!      `KKL1`'s lexicographically sorted stem table `G` (plus `OverlayLexicon`), paired with
//!      continuous-DP fuzzy DFS over the static CSR morphotactic automaton.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;

use crate::analyze::Analyzer;
use crate::analyze::search::AZAMI_KELIME_BAYT;
use crate::automaton::{
    Analysis, Durum, baslangic_ref,
    guards::{GuardId, History, eval_guard},
    table::{PAT_EMPTY, state_active_edges, state_edges, state_meta},
};
use crate::lexicon::{CompiledLexicon, ExtRootFlags, FiilGovde, FxHasher, LexiconView, StemHitRef};
use crate::normalize::analiz_yuzeyi;
use crate::phonology::{
    Baglam, NextCharConstraint, PrefilterMask, ascii_katla, ascii_katlanabilir_mi, eslestir,
    kesme_mi, kucult, realize_pattern, sapkasiz, sayi_okunusu, turkce_buyut_harf, unlu_mu,
};
use crate::types::Pos;

/// A single spelling suggestion returned by [`Analyzer::suggest`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Suggestion {
    /// Suggested Turkish word preserving the input's casing and apostrophe style.
    pub word: String,
    /// Weighted Damerau-Levenshtein edit distance from the input (`0.0` for valid words).
    pub distance: f32,
}

/// Search budget and early-exit controls for [`Analyzer::suggest_with_budget`] and
/// [`Analyzer::suggest_bounded`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SuggestBudget {
    /// Maximum weighted Damerau-Levenshtein edit distance (clamped to `0.25..=2.0`).
    pub max_cost: f32,
    /// Maximum fuzzy CSR automaton DFS nodes visited per search stage.
    pub max_dfs_nodes: u32,
    /// When `true` and no pure diacritic restoration (`<= 0.75`) exists, completes Stage 1
    /// `near_letters` scanning and runs bounded Stage 2a (`W[0]` up to `max_cost`, capped at
    /// `relaxed_stage2_nodes`) even if a `<= 1.00` verified candidate already exists.
    pub relax_early_exit: bool,
    /// Maximum fuzzy CSR automaton DFS nodes for the relaxed Stage 2a expansion.
    pub relaxed_stage2_nodes: u32,
}

impl Default for SuggestBudget {
    fn default() -> Self {
        Self {
            max_cost: (MAX_COST as f32) / COST_SCALE_F32,
            max_dfs_nodes: MAX_TOTAL_DFS_NODES,
            relax_early_exit: false,
            relaxed_stage2_nodes: 1_500,
        }
    }
}

#[inline]
fn max_cost_u16(max_cost: f32) -> u16 {
    if !max_cost.is_finite() || max_cost <= 0.0 {
        return COST_DIACRITIC;
    }
    let scaled = (max_cost * COST_SCALE_F32).round();
    if scaled >= MAX_COST as f32 {
        MAX_COST
    } else if scaled <= COST_DIACRITIC as f32 {
        COST_DIACRITIC
    } else {
        scaled as u16
    }
}

// Integer-scaled edit weights (1 unit = 0.05; exact arithmetic, zero float drift).
const COST_SCALE_F32: f32 = 20.0;
const COST_DIACRITIC: u16 = 5; // 0.25
const COST_VOICING: u16 = 10; // 0.50 (Turkish p↔b, t↔d, k↔g, k↔ğ alternations)
const COST_Q_NEIGHBOR: u16 = 12; // 0.60
const COST_TRANS: u16 = 16; // 0.80
const COST_EDIT: u16 = 20; // 1.00
const MAX_COST: u16 = 40; // 2.00
const INF: u16 = 0x3FFF;

/// Hard character bound on input words to guarantee `< 2 ms` DoS resistance.
const MAX_SUGGEST_CHARS: usize = 64;
/// Maximum candidate length (`MAX_SUGGEST_CHARS + 2` for 2 insertions).
const MAX_CAND_CHARS: usize = MAX_SUGGEST_CHARS + 2;
/// DP column width (`MAX_SUGGEST_CHARS + 1`).
const DP_COLS: usize = MAX_SUGGEST_CHARS + 1;

/// Maximum consecutive empty-pattern (zero-surface) transitions in fuzzy automaton DFS.
const MAX_ZERO_STEPS: u8 = 8;
/// Maximum non-empty suffix morphemes explored per fuzzy automaton path.
const MAX_SUFFIX_DEPTH: u8 = 10;
/// Maximum fuzzy DFS nodes visited per normal (4+ char) stem.
const MAX_NODES_PER_STEM: u32 = 220;
/// Maximum fuzzy DFS nodes visited per short (`<= 3` char) stem on a `>= 6` char input.
const MAX_NODES_SHORT_STEM: u32 = 50;
/// Maximum fuzzy DFS nodes visited across a whole `suggest()` call.
const MAX_TOTAL_DFS_NODES: u32 = 4_000;

/// Full lowercase Turkish alphabet (29 letters) for bucket enumeration and position-0 probes.
const TR_ALPHABET: [char; 29] = [
    'a', 'b', 'c', 'ç', 'd', 'e', 'f', 'g', 'ğ', 'h', 'ı', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'ö',
    'p', 'r', 's', 'ş', 't', 'u', 'ü', 'v', 'y', 'z',
];

/// Maps a lowercase Turkish/ASCII letter to a compact index `0..32` for Q-keyboard bitmask lookup.
#[inline]
const fn key_index(c: char) -> Option<usize> {
    match c {
        'a' => Some(0),
        'b' => Some(1),
        'c' => Some(2),
        'ç' => Some(3),
        'd' => Some(4),
        'e' => Some(5),
        'f' => Some(6),
        'g' => Some(7),
        'ğ' => Some(8),
        'h' => Some(9),
        'ı' => Some(10),
        'i' => Some(11),
        'j' => Some(12),
        'k' => Some(13),
        'l' => Some(14),
        'm' => Some(15),
        'n' => Some(16),
        'o' => Some(17),
        'ö' => Some(18),
        'p' => Some(19),
        'q' => Some(20),
        'r' => Some(21),
        's' => Some(22),
        'ş' => Some(23),
        't' => Some(24),
        'u' => Some(25),
        'ü' => Some(26),
        'v' => Some(27),
        'w' => Some(28),
        'x' => Some(29),
        'y' => Some(30),
        'z' => Some(31),
        _ => None,
    }
}

/// Reverse map from `0..32` back to lowercase Turkish/ASCII character.
const INDEX_TO_KEY: [char; 32] = [
    'a', 'b', 'c', 'ç', 'd', 'e', 'f', 'g', 'ğ', 'h', 'ı', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'ö',
    'p', 'q', 'r', 's', 'ş', 't', 'u', 'ü', 'v', 'w', 'x', 'y', 'z',
];

/// Compile-time symmetric adjacency bitmask for the standard Turkish Q keyboard:
/// - Row 0: `q w e r t y u ı o p ğ ü`
/// - Row 1: `a s d f g h j k l ş i`
/// - Row 2: `z x c v b n m ö ç`
const Q_NEIGHBOR_MASKS: [u32; 32] = {
    const ROW0: &[char] = &['q', 'w', 'e', 'r', 't', 'y', 'u', 'ı', 'o', 'p', 'ğ', 'ü'];
    const ROW1: &[char] = &['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'ş', 'i'];
    const ROW2: &[char] = &['z', 'x', 'c', 'v', 'b', 'n', 'm', 'ö', 'ç'];

    const fn link(masks: &mut [u32; 32], a: char, b: char) {
        if let (Some(ia), Some(ib)) = (key_index(a), key_index(b))
            && ia != ib
        {
            masks[ia] |= 1u32 << ib;
            masks[ib] |= 1u32 << ia;
        }
    }

    const fn link_row(masks: &mut [u32; 32], row: &[char]) {
        let mut i = 0;
        while i + 1 < row.len() {
            link(masks, row[i], row[i + 1]);
            i += 1;
        }
    }

    const fn link_between(masks: &mut [u32; 32], upper: &[char], lower: &[char]) {
        let mut c = 0;
        while c < lower.len() {
            if c < upper.len() {
                link(masks, lower[c], upper[c]);
            }
            if c + 1 < upper.len() {
                link(masks, lower[c], upper[c + 1]);
            }
            c += 1;
        }
    }

    let mut masks = [0u32; 32];
    link_row(&mut masks, ROW0);
    link_row(&mut masks, ROW1);
    link_row(&mut masks, ROW2);
    link_between(&mut masks, ROW0, ROW1);
    link_between(&mut masks, ROW1, ROW2);
    masks
};

/// Returns `true` iff `a` and `b` are Turkish/circumflex diacritic counterparts (cost `0.25`).
#[inline]
pub(crate) fn is_diacritic_pair(a: char, b: char) -> bool {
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
            | ('a', 'â')
            | ('â', 'a')
            | ('i', 'î')
            | ('î', 'i')
            | ('ı', 'î')
            | ('î', 'ı')
            | ('u', 'û')
            | ('û', 'u')
            | ('ü', 'û')
            | ('û', 'ü')
    )
}

/// Returns the Turkish diacritic twin of `c` if it has one (`c↔ç, g↔ğ, i↔ı, o↔ö, s↔ş, u↔ü`).
#[inline]
fn diacritic_twin(c: char) -> Option<char> {
    match c {
        'c' => Some('ç'),
        'ç' => Some('c'),
        'g' => Some('ğ'),
        'ğ' => Some('g'),
        'i' => Some('ı'),
        'ı' => Some('i'),
        'o' => Some('ö'),
        'ö' => Some('o'),
        's' => Some('ş'),
        'ş' => Some('s'),
        'u' => Some('ü'),
        'ü' => Some('u'),
        _ => None,
    }
}

/// Returns `true` iff `a` and `b` are adjacent keys on the standard Turkish Q keyboard (cost `0.60`).
#[inline]
pub(crate) fn is_q_neighbor(a: char, b: char) -> bool {
    match (key_index(a), key_index(b)) {
        (Some(ia), Some(ib)) => (Q_NEIGHBOR_MASKS[ia] & (1u32 << ib)) != 0,
        _ => false,
    }
}

/// Iterates all Turkish Q-keyboard neighbor characters of `c`.
#[inline]
fn for_each_q_neighbor(c: char, mut f: impl FnMut(char)) {
    let Some(idx) = key_index(c) else {
        return;
    };
    let mut mask = Q_NEIGHBOR_MASKS[idx];
    while mask != 0 {
        let bit = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        f(INDEX_TO_KEY[bit]);
    }
}

/// Returns `true` iff `a` and `b` are Turkish obstruent voicing/devoicing counterparts
/// (`p↔b`, `t↔d`, `k↔g`, `k↔ğ`; `c↔ç` is already handled at diacritic cost `0.25`).
#[inline]
const fn is_voicing_pair(a: char, b: char) -> bool {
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
    )
}

/// Iterates Turkish voicing/devoicing counterpart characters of `c`.
#[inline]
fn for_each_voicing_partner(c: char, mut f: impl FnMut(char)) {
    match c {
        'p' => f('b'),
        'b' => f('p'),
        't' => f('d'),
        'd' => f('t'),
        'k' => {
            f('g');
            f('ğ');
        }
        'g' | 'ğ' => f('k'),
        _ => {}
    }
}

/// Substitution cost in twentieth-units (`0` exact, `5` diacritic, `10` Turkish voicing,
/// `12` Q-keyboard, `20` other).
#[inline]
fn char_sub_cost(a: char, b: char) -> u16 {
    if a == b {
        0
    } else if is_diacritic_pair(a, b) {
        COST_DIACRITIC
    } else if is_voicing_pair(a, b) {
        COST_VOICING
    } else if is_q_neighbor(a, b) {
        COST_Q_NEIGHBOR
    } else {
        COST_EDIT
    }
}

/// Computes the exact cost for a pure diacritic-only restoration (same character length, every
/// differing character is a diacritic pair). Because Turkish vowel harmony propagates a single
/// root diacritic omission across all suffix vowels (`gozlugum` -> `gözlüğüm`,
/// `gorustugumuzde` -> `görüştüğümüzde`), 1–2 diacritics cost `0.25` / `0.50` linearly, and
/// `>= 3` diacritics grow sub-linearly capped at `0.75` (`15`) so pure ASCII-folded Turkish
/// words always outrank consonant-mutating edits and are never dropped past `2.0`.
#[inline]
fn pure_diacritic_cost(w: &[char], c: &[char]) -> Option<u16> {
    if w.len() != c.len() {
        return None;
    }
    let mut diffs = 0u16;
    for (&wc, &cc) in w.iter().zip(c.iter()) {
        if wc == cc {
            continue;
        }
        if is_diacritic_pair(wc, cc) {
            diffs = diffs.saturating_add(1);
        } else {
            return None;
        }
    }
    let cost = match diffs {
        0 => 0,
        1 => COST_DIACRITIC,         // 0.25
        2 => COST_DIACRITIC * 2,     // 0.50
        k => (10 + (k - 2)).min(15), // 0.55 ..= 0.75
    };
    Some(cost)
}

/// Transposition cost for adjacent characters `(w_prev, w_cur)` vs `(c_prev, c_cur)`.
/// Exact swap costs `0.80` (`16`); swap combined with diacritic change adds `0.25` per diacritic.
#[inline]
fn transposition_cost(w_prev: char, w_cur: char, c_prev: char, c_cur: char) -> u16 {
    if w_prev == w_cur {
        return INF;
    }
    if w_prev == c_cur && w_cur == c_prev {
        return COST_TRANS;
    }
    let d1 = if w_prev == c_cur {
        0
    } else if is_diacritic_pair(w_prev, c_cur) {
        COST_DIACRITIC
    } else {
        return INF;
    };
    let d2 = if w_cur == c_prev {
        0
    } else if is_diacritic_pair(w_cur, c_prev) {
        COST_DIACRITIC
    } else {
        return INF;
    };
    COST_TRANS + d1 + d2
}

/// Exact banded weighted Damerau-Levenshtein cost (in twentieth-units, `INF` if `> max_cost`)
/// between lowercase character slices `w` and `c` (`w.len() <= MAX_SUGGEST_CHARS`).
pub(crate) fn weighted_dl_banded(w: &[char], c: &[char], max_cost: u16) -> u16 {
    let n = w.len();
    let m = c.len();
    if n > MAX_SUGGEST_CHARS || m > MAX_CAND_CHARS {
        return INF;
    }
    let len_diff = n.abs_diff(m) as u16;
    if len_diff.saturating_mul(COST_EDIT) > max_cost {
        return INF;
    }
    if n == 0 {
        return (m as u16).saturating_mul(COST_EDIT);
    }
    if m == 0 {
        return (n as u16).saturating_mul(COST_EDIT);
    }

    let mut row_prev2 = [INF; DP_COLS];
    let mut row_prev1 = [INF; DP_COLS];
    let mut row_cur = [INF; DP_COLS];

    for (j, slot) in row_prev1.iter_mut().enumerate().take(n + 1) {
        let v = (j as u16).saturating_mul(COST_EDIT);
        *slot = if v <= max_cost + COST_EDIT { v } else { INF };
    }
    let mut prev_min: u16 = 0;

    for r in 1..=m {
        let cur_c = c[r - 1];
        let prev_c = if r >= 2 { c[r - 2] } else { '\0' };

        let j_lo = r.saturating_sub(3).max(1);
        let j_hi = (r + 3).min(n);

        if j_lo > 1 {
            row_cur[j_lo - 1] = INF;
        }
        if j_hi < n {
            row_cur[j_hi + 1] = INF;
        }
        row_cur[0] = row_prev1[0].saturating_add(COST_EDIT).min(INF);
        let mut cur_min = row_cur[0];

        for j in j_lo..=j_hi {
            let del = row_cur[j - 1].saturating_add(COST_EDIT);
            let ins = row_prev1[j].saturating_add(COST_EDIT);
            let sub = row_prev1[j - 1].saturating_add(char_sub_cost(w[j - 1], cur_c));
            let mut best = del.min(ins).min(sub);
            if r >= 2 && j >= 2 {
                let tc = transposition_cost(w[j - 2], w[j - 1], prev_c, cur_c);
                if tc < INF {
                    best = best.min(row_prev2[j - 2].saturating_add(tc));
                }
            }
            let val = best.min(INF);
            row_cur[j] = val;
            if val < cur_min {
                cur_min = val;
            }
        }

        if cur_min > max_cost && prev_min.saturating_add(COST_TRANS) > max_cost {
            return INF;
        }

        prev_min = cur_min;
        row_prev2 = row_prev1;
        row_prev1 = row_cur;
    }

    let final_cost = row_prev1[n];
    if final_cost <= max_cost {
        final_cost
    } else {
        INF
    }
}

/// Reusable incremental DP workspace for both virtual-trie stem scanning and fuzzy automaton DFS.
struct DpWorkspace {
    dp: Vec<[u16; DP_COLS]>,
    chars: [char; MAX_CAND_CHARS + 1],
    min_row: [u16; MAX_CAND_CHARS + 1],
}

impl DpWorkspace {
    fn new(target_len: usize) -> Self {
        let rows = (target_len + 3).min(MAX_CAND_CHARS + 1);
        let mut dp = vec![[INF; DP_COLS]; rows];
        for (j, slot) in dp[0]
            .iter_mut()
            .enumerate()
            .take(target_len.min(MAX_SUGGEST_CHARS) + 1)
        {
            let v = (j as u16).saturating_mul(COST_EDIT);
            *slot = if v <= MAX_COST + COST_EDIT { v } else { INF };
        }
        let mut min_row = [INF; MAX_CAND_CHARS + 1];
        min_row[0] = 0;
        Self {
            dp,
            chars: ['\0'; MAX_CAND_CHARS + 1],
            min_row,
        }
    }

    /// Computes DP row `r` (`1..=MAX_CAND_CHARS`) for character `cur_c` against `w`.
    /// Returns `min_j dp[r][j]`.
    #[inline]
    fn advance_row(&mut self, r: usize, cur_c: char, w: &[char]) -> u16 {
        let n = w.len();
        self.chars[r] = cur_c;
        let prev_c = self.chars[r - 1];

        let j_lo = r.saturating_sub(3).max(1);
        let j_hi = (r + 3).min(n);

        let (prev_slice, cur_slice) = self.dp.split_at_mut(r);
        let row_cur = &mut cur_slice[0];
        let row_prev1 = &prev_slice[r - 1];

        if j_lo > 1 {
            row_cur[j_lo - 1] = INF;
        }
        if j_hi < n {
            row_cur[j_hi + 1] = INF;
        }
        row_cur[0] = row_prev1[0].saturating_add(COST_EDIT).min(INF);
        let mut cur_min = row_cur[0];

        if r >= 2 {
            let row_prev2 = &prev_slice[r - 2];
            for j in j_lo..=j_hi {
                let del = row_cur[j - 1].saturating_add(COST_EDIT);
                let ins = row_prev1[j].saturating_add(COST_EDIT);
                let sub = row_prev1[j - 1].saturating_add(char_sub_cost(w[j - 1], cur_c));
                let mut best = del.min(ins).min(sub);
                if j >= 2 {
                    let tc = transposition_cost(w[j - 2], w[j - 1], prev_c, cur_c);
                    if tc < INF {
                        best = best.min(row_prev2[j - 2].saturating_add(tc));
                    }
                }
                let val = best.min(INF);
                row_cur[j] = val;
                if val < cur_min {
                    cur_min = val;
                }
            }
        } else {
            for j in j_lo..=j_hi {
                let del = row_cur[j - 1].saturating_add(COST_EDIT);
                let ins = row_prev1[j].saturating_add(COST_EDIT);
                let sub = row_prev1[j - 1].saturating_add(char_sub_cost(w[j - 1], cur_c));
                let val = del.min(ins).min(sub).min(INF);
                row_cur[j] = val;
                if val < cur_min {
                    cur_min = val;
                }
            }
        }

        self.min_row[r] = cur_min;
        cur_min
    }

    #[inline]
    fn is_dead(&self, r: usize, budget: u16) -> bool {
        let cur_min = self.min_row[r];
        if cur_min <= budget {
            return false;
        }
        if r >= 1 && self.min_row[r - 1].saturating_add(COST_TRANS) <= budget {
            return false;
        }
        true
    }
}

/// Detected casing pattern of an input word (or apostrophe segment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Casing {
    Lower,
    Title,
    Upper,
}

fn detect_casing(s: &str) -> Casing {
    let mut alpha = 0usize;
    let mut upper = 0usize;
    let mut first_upper = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            if alpha == 0 {
                first_upper = c.is_uppercase();
            }
            alpha += 1;
            if c.is_uppercase() {
                upper += 1;
            }
        }
    }
    if alpha >= 2 && upper == alpha {
        Casing::Upper
    } else if first_upper {
        Casing::Title
    } else {
        Casing::Lower
    }
}

/// Applies Turkish-aware `casing` (`i -> İ`, `ı -> I`) to a lowercase string.
fn apply_casing(lower: &str, casing: Casing) -> String {
    match casing {
        Casing::Lower => lower.to_string(),
        Casing::Upper => lower.chars().map(turkce_buyut_harf).collect(),
        Casing::Title => {
            let mut out = String::with_capacity(lower.len() + 2);
            let mut done = false;
            for c in lower.chars() {
                if !done && c.is_alphabetic() {
                    out.push(turkce_buyut_harf(c));
                    done = true;
                } else {
                    out.push(c);
                }
            }
            out
        }
    }
}

/// Applies the input word's casing pattern (separating head and tail around an apostrophe if
/// present) to a lowercase candidate surface.
fn format_like_input(input: &str, cand_lower: &str) -> String {
    if let Some((in_head, in_apos, in_tail)) = split_first_apostrophe(input)
        && let Some((c_head, _, c_tail)) = split_first_apostrophe(cand_lower)
    {
        let mut out = apply_casing(c_head, detect_casing(in_head));
        out.push(in_apos);
        out.push_str(&apply_casing(c_tail, detect_casing(in_tail)));
        return out;
    }
    apply_casing(cand_lower, detect_casing(input))
}

#[inline]
fn split_first_apostrophe(s: &str) -> Option<(&str, char, &str)> {
    let (byte_idx, c) = s.char_indices().find(|&(_, ch)| kesme_mi(ch))?;
    Some((&s[..byte_idx], c, &s[byte_idx + c.len_utf8()..]))
}

/// Checks if a character can plausibly appear in a Turkish word (letters, digits, apostrophe,
/// hyphen, dot).
#[inline]
fn is_plausible_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            'ç' | 'Ç'
                | 'ğ'
                | 'Ğ'
                | 'ı'
                | 'İ'
                | 'ö'
                | 'Ö'
                | 'ş'
                | 'Ş'
                | 'ü'
                | 'Ü'
                | 'â'
                | 'Â'
                | 'î'
                | 'Î'
                | 'û'
                | 'Û'
                | '\''
                | '’'
                | '-'
                | '.'
        )
}

/// Ranking metadata stored per unique formatted candidate word.
#[derive(Clone, Copy, Debug)]
struct CandidateMeta {
    cost: u16,
    rank_tier: u8,
    morpheme_count: usize,
}

impl CandidateMeta {
    #[inline]
    fn is_better_than(self, other: Self) -> bool {
        (self.cost, Reverse(self.rank_tier), self.morpheme_count)
            < (other.cost, Reverse(other.rank_tier), other.morpheme_count)
    }
}

/// Input context controlling effective tier ranking and case preservation.
#[derive(Clone, Copy)]
struct InputProfile {
    lowercase_no_apos: bool,
    has_apos: bool,
}

impl InputProfile {
    #[inline]
    fn rank_tier(self, raw_tier: u8, pos: Pos) -> u8 {
        if raw_tier < 2 {
            return raw_tier;
        }
        let is_prop_or_abbr = matches!(pos, Pos::ProperNoun | Pos::Abbreviation);
        if self.lowercase_no_apos {
            if is_prop_or_abbr { 2 } else { 3 }
        } else if self.has_apos {
            if is_prop_or_abbr { 3 } else { 2 }
        } else {
            2
        }
    }
}

/// Accumulates deduplicated spelling candidates and dynamically tightens the branch-and-bound
/// cost ceiling once `max_results` verified candidates are found.
struct CandidateCollector {
    max_results: usize,
    budget: u16,
    entries: HashMap<String, CandidateMeta, BuildHasherDefault<FxHasher>>,
    /// Best verified (`rank_tier >= 2`) cost seen so far.
    best_verified_cost: u16,
    /// Number of verified candidates with `cost <= COST_EDIT`.
    strong_count: usize,
}

impl CandidateCollector {
    fn new(max_results: usize) -> Self {
        Self::with_budget(max_results, MAX_COST)
    }

    fn with_budget(max_results: usize, initial_budget: u16) -> Self {
        Self {
            max_results,
            budget: initial_budget.min(MAX_COST),
            entries: HashMap::default(),
            best_verified_cost: INF,
            strong_count: 0,
        }
    }

    fn insert(&mut self, word: String, cost: u16, rank_tier: u8, morpheme_count: usize) {
        if cost > self.budget {
            return;
        }
        let meta = CandidateMeta {
            cost,
            rank_tier,
            morpheme_count,
        };
        let mut updated = false;
        match self.entries.get_mut(&word) {
            Some(existing) => {
                if meta.is_better_than(*existing) {
                    let was_strong = existing.cost <= COST_EDIT && existing.rank_tier >= 2;
                    *existing = meta;
                    if !was_strong && cost <= COST_EDIT && rank_tier >= 2 {
                        self.strong_count += 1;
                    }
                    updated = true;
                }
            }
            None => {
                if cost <= COST_EDIT && rank_tier >= 2 {
                    self.strong_count += 1;
                }
                self.entries.insert(word, meta);
                updated = true;
            }
        }
        if updated && rank_tier >= 2 && cost < self.best_verified_cost {
            self.best_verified_cost = cost;
        }
        if updated && self.entries.len() >= self.max_results {
            self.tighten_budget();
        }
    }

    /// Shrinks `self.budget` to the `max_results`-th smallest candidate cost once enough
    /// candidates exist, pruning strictly worse branches while keeping all ties intact.
    fn tighten_budget(&mut self) {
        if self.entries.len() < self.max_results {
            return;
        }
        // Fast path: collect costs and pick the (max_results - 1)-th smallest.
        let mut costs: Vec<u16> = self.entries.values().map(|m| m.cost).collect();
        let kth_idx = self.max_results - 1;
        costs.select_nth_unstable(kth_idx);
        let kth_cost = costs[kth_idx];
        if kth_cost < self.budget {
            self.budget = kth_cost;
        }
    }

    fn into_sorted(self) -> Vec<Suggestion> {
        let mut list: Vec<(String, CandidateMeta)> = self.entries.into_iter().collect();
        list.sort_by(|(wa, ma), (wb, mb)| {
            ma.cost
                .cmp(&mb.cost)
                .then_with(|| mb.rank_tier.cmp(&ma.rank_tier))
                .then_with(|| ma.morpheme_count.cmp(&mb.morpheme_count))
                .then_with(|| wa.cmp(wb))
        });
        list.truncate(self.max_results);
        list.into_iter()
            .map(|(word, meta)| Suggestion {
                word,
                distance: (meta.cost as f32) / COST_SCALE_F32,
            })
            .collect()
    }
}

/// Returns `true` iff `(a.root, a.pos)` resolves to an `ExtRootFlags::VULGAR` lexicon entry.
#[inline]
fn is_vulgar_analysis(lex: LexiconView<'_>, a: &Analysis) -> bool {
    let mut vulgar = false;
    lex.for_each_canonical_root(&a.root, |kok, _| {
        if kok.tur == a.pos && kok.ext_flags.contains(ExtRootFlags::VULGAR) {
            vulgar = true;
        }
    });
    vulgar
}

/// Evaluates an analysis slice under minimum tier requirement (`min_raw_tier`: `2` for verified,
/// `1` for corpus-proper fallback) and returns the best `(rank_tier, morpheme_count)`.
#[inline]
fn best_analysis_meta(
    lex: LexiconView<'_>,
    analyses: &[Analysis],
    profile: InputProfile,
    min_raw_tier: u8,
) -> Option<(u8, usize)> {
    let mut best: Option<(u8, usize)> = None;
    for a in analyses {
        if profile.lowercase_no_apos && a.pos == Pos::Abbreviation {
            continue;
        }
        if is_vulgar_analysis(lex, a) {
            continue;
        }
        let raw_tier = lex.root_tier(&a.root, a.pos);
        if raw_tier < min_raw_tier {
            continue;
        }
        let rt = profile.rank_tier(raw_tier, a.pos);
        let mc = a.morphemes.len();
        let replace = match best {
            None => true,
            Some((bt, bmc)) => (Reverse(rt), mc) < (Reverse(bt), bmc),
        };
        if replace {
            best = Some((rt, mc));
        }
    }
    best
}

/// Finds the contiguous `[lo, hi)` `stem_id` range in `CompiledLexicon` `G` of all stems whose
/// UTF-8 bytes start with `prefix`. Uses only public `stem_count()` / `stem_str()` (`~32` ops).
fn kkl1_prefix_range(base: &CompiledLexicon, prefix: &str) -> (usize, usize) {
    let total = base.stem_count();
    if total == 0 || prefix.is_empty() {
        return (0, 0);
    }
    let pb = prefix.as_bytes();
    let mut lo = 0usize;
    let mut hi = total;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let less = base.stem_str(mid as u32).is_some_and(|s| s.as_bytes() < pb);
        if less {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let start = lo;
    let mut r_lo = start;
    let mut r_hi = total;
    while r_lo < r_hi {
        let mid = r_lo + (r_hi - r_lo) / 2;
        let matches = base
            .stem_str(mid as u32)
            .is_some_and(|s| s.as_bytes().starts_with(pb));
        if matches {
            r_lo = mid + 1;
        } else {
            r_hi = mid;
        }
    }
    (start, r_lo)
}

/// Advances `sid` past all contiguous stems in `[sid, hi)` whose UTF-8 bytes start with
/// `dead_prefix` using exponential galloping + binary search. Guaranteed strictly `> sid`.
fn gallop_skip_prefix(
    base: &CompiledLexicon,
    mut sid: usize,
    hi: usize,
    dead_prefix: &[u8],
) -> usize {
    let mut step = 1usize;
    let mut cur = sid + 1;
    while cur < hi {
        let matches = base
            .stem_str(cur as u32)
            .is_some_and(|s| s.as_bytes().starts_with(dead_prefix));
        if matches {
            sid = cur;
            step = step.saturating_mul(2);
            cur = sid.saturating_add(step);
        } else {
            break;
        }
    }
    let mut l = sid + 1;
    let mut r = cur.min(hi);
    while l < r {
        let m = l + (r - l) / 2;
        let matches = base
            .stem_str(m as u32)
            .is_some_and(|s| s.as_bytes().starts_with(dead_prefix));
        if matches {
            l = m + 1;
        } else {
            r = m;
        }
    }
    l
}

/// Matched stem ready for fuzzy CSR automaton expansion.
struct StemMatch<'a> {
    hit: StemHitRef<'a>,
    prefix_min_cost: u16,
    stem_chars_len: usize,
}

/// Builds phonological context for a stem hit (identical to `analyze::search` & `generate::inflect`).
#[inline]
fn stem_phon_context(hit: StemHitRef<'_>) -> Option<Baglam> {
    use FiilGovde as F;
    let kaynak = if hit.degisik_zamir
        || hit.bilesik_govde
        || matches!(hit.fiil, F::Iyor | F::DeYe | F::DiYi | F::Imek)
            && hit.yuzey.chars().any(unlu_mu)
    {
        hit.yuzey
    } else {
        hit.kok.okunus.unwrap_or(hit.kok.kok)
    };
    let mut b = Baglam::kokten(kaynak, hit.kok.oz.ters_uyum)?;
    if (hit.unlu_ister == Some(true) || hit.kok.okunus.is_none()) && hit.yuzey != kaynak {
        b.son = hit.yuzey.chars().last().unwrap_or(b.son);
    }
    Some(b)
}

#[inline]
fn stem_constraint(unlu_ister: Option<bool>) -> Option<NextCharConstraint> {
    match unlu_ister {
        Some(true) => Some(NextCharConstraint::RequiresVowel),
        Some(false) => Some(NextCharConstraint::ForbidsVowel),
        None => None,
    }
}

/// Shared mutable state for fuzzy CSR automaton DFS.
struct FuzzyDfsCtx<'a> {
    input_raw: &'a str,
    target_lower: &'a str,
    target_chars: &'a [char],
    target_byte_offsets: [usize; DP_COLS],
    profile: InputProfile,
    dp: &'a mut DpWorkspace,
    collector: &'a mut CandidateCollector,
    word_buf: String,
    stem_nodes: u32,
    stem_node_limit: u32,
    total_nodes: u32,
    total_node_limit: u32,
}

fn build_byte_offsets(s: &str) -> [usize; DP_COLS] {
    let mut offsets = [s.len(); DP_COLS];
    for (i, (byte_idx, _)) in s.char_indices().enumerate() {
        if i < DP_COLS {
            offsets[i] = byte_idx;
        }
    }
    offsets
}

/// Zero-edit exact suffix completion using the O(1) CSR bitmask prefilter (`PrefilterMask::exact`)
/// once the fuzzy edit budget is exhausted (`remaining_budget < COST_DIACRITIC`).
#[allow(clippy::too_many_arguments)]
fn exact_suffix_dfs(
    ctx: &mut FuzzyDfsCtx<'_>,
    d: Durum,
    kok: crate::lexicon::KokRef<'_>,
    rank_tier: u8,
    b: Baglam,
    h: History,
    kalan: &str,
    cost: u16,
    pending: Option<NextCharConstraint>,
    zero_steps: u8,
    morpheme_count: u8,
    need_surface: bool,
) {
    if cost > ctx.collector.budget {
        return;
    }
    if kalan.is_empty() {
        if !need_surface
            && state_meta(d).is_terminal()
            && pending != Some(NextCharConstraint::RequiresVowel)
        {
            let formatted = format_like_input(ctx.input_raw, &ctx.word_buf);
            ctx.collector
                .insert(formatted, cost, rank_tier, morpheme_count as usize);
        }
    } else if let Some(req) = pending {
        let first_vowel = kalan.chars().next().is_some_and(unlu_mu);
        let ok = match req {
            NextCharConstraint::RequiresVowel => first_vowel,
            NextCharConstraint::ForbidsVowel => !first_vowel,
        };
        if !ok {
            return;
        }
    }

    if morpheme_count >= MAX_SUFFIX_DEPTH {
        return;
    }

    let eleme = PrefilterMask::exact(b, kalan);
    let mut active = state_active_edges(d, eleme.after_vowel_idx, eleme.allowed);
    if active == 0 {
        return;
    }
    let edges = state_edges(d);
    let kalan_len = kalan.len();

    while active != 0 {
        let idx = active.trailing_zeros() as usize;
        active &= active - 1;
        let edge = edges[idx];
        if kalan_len < edge.min_bytes(eleme.after_vowel_idx) {
            continue;
        }
        if edge.guard != GuardId::Always && !eval_guard(edge.guard, kok, h) {
            continue;
        }
        let is_deriv = edge.is_derivation();
        if edge.pattern_id == PAT_EMPTY {
            if zero_steps < MAX_ZERO_STEPS {
                let next_h = h.step(d, edge.next, edge.morpheme, edge.is_caus_t(), is_deriv);
                exact_suffix_dfs(
                    ctx,
                    edge.next,
                    kok,
                    rank_tier,
                    b,
                    next_h,
                    kalan,
                    cost,
                    pending,
                    zero_steps + 1,
                    morpheme_count,
                    need_surface || edge.requires_tail(),
                );
            }
            continue;
        }

        let Some((bayt, b2)) = eslestir(edge.pattern(), b, kalan) else {
            continue;
        };
        let next_h_base = h.step(d, edge.next, edge.morpheme, edge.is_caus_t(), is_deriv);
        if bayt == 0 {
            if zero_steps < MAX_ZERO_STEPS {
                exact_suffix_dfs(
                    ctx,
                    edge.next,
                    kok,
                    rank_tier,
                    b2,
                    next_h_base,
                    kalan,
                    cost,
                    pending,
                    zero_steps + 1,
                    morpheme_count,
                    need_surface,
                );
            }
            continue;
        }

        let Some(matched) = kalan.get(..bayt) else {
            continue;
        };
        let Some(rest) = kalan.get(bayt..) else {
            continue;
        };
        let saved_len = ctx.word_buf.len();
        ctx.word_buf.push_str(matched);
        let next_h = next_h_base.commit_surface(edge.morpheme, is_deriv, unlu_mu(b2.son));
        exact_suffix_dfs(
            ctx,
            edge.next,
            kok,
            rank_tier,
            b2,
            next_h,
            rest,
            cost,
            None,
            0,
            morpheme_count + 1,
            false,
        );
        ctx.word_buf.truncate(saved_len);
    }
}

#[allow(clippy::too_many_arguments)]
fn fuzzy_dfs(
    ctx: &mut FuzzyDfsCtx<'_>,
    d: Durum,
    kok: crate::lexicon::KokRef<'_>,
    rank_tier: u8,
    b: Baglam,
    h: History,
    depth: usize,
    pending: Option<NextCharConstraint>,
    zero_steps: u8,
    morpheme_count: u8,
    need_surface: bool,
) {
    let target_len = ctx.target_chars.len();
    let budget = ctx.collector.budget;

    if !need_surface
        && state_meta(d).is_terminal()
        && pending != Some(NextCharConstraint::RequiresVowel)
    {
        let final_cost = ctx.dp.dp[depth][target_len];
        if final_cost <= budget {
            let formatted = format_like_input(ctx.input_raw, &ctx.word_buf);
            ctx.collector
                .insert(formatted, final_cost, rank_tier, morpheme_count as usize);
        }
    }

    if morpheme_count >= MAX_SUFFIX_DEPTH || depth >= target_len + 2 {
        return;
    }

    // Fast path: when remaining edit budget is < COST_DIACRITIC (0 edits left) and no
    // cross-boundary transposition can dip into budget, switch to O(1)-bitmask exact suffix DFS!
    let no_diacritic_left = ctx.dp.min_row[depth].saturating_add(COST_DIACRITIC) > budget;
    let no_cross_trans =
        depth == 0 || ctx.dp.min_row[depth - 1].saturating_add(COST_TRANS) > budget;
    if no_diacritic_left && no_cross_trans {
        let j_lo = depth.saturating_sub(3);
        let j_hi = (depth + 3).min(target_len);
        for j in j_lo..=j_hi {
            let c_j = ctx.dp.dp[depth][j];
            if c_j <= ctx.collector.budget {
                let start_byte = ctx.target_byte_offsets[j];
                if let Some(kalan) = ctx.target_lower.get(start_byte..) {
                    exact_suffix_dfs(
                        ctx,
                        d,
                        kok,
                        rank_tier,
                        b,
                        h,
                        kalan,
                        c_j,
                        pending,
                        zero_steps,
                        morpheme_count,
                        need_surface,
                    );
                }
            }
        }
        return;
    }

    if ctx.stem_nodes >= ctx.stem_node_limit || ctx.total_nodes >= ctx.total_node_limit {
        return;
    }
    ctx.stem_nodes += 1;
    ctx.total_nodes += 1;

    let max_cand_len = (target_len + 2).min(MAX_CAND_CHARS);
    for &edge in state_edges(d) {
        if ctx.stem_nodes >= ctx.stem_node_limit || ctx.total_nodes >= ctx.total_node_limit {
            return;
        }
        if edge.guard != GuardId::Always && !eval_guard(edge.guard, kok, h) {
            continue;
        }
        let is_deriv = edge.is_derivation();
        if edge.pattern_id == PAT_EMPTY {
            if zero_steps < MAX_ZERO_STEPS {
                let next_h = h.step(d, edge.next, edge.morpheme, edge.is_caus_t(), is_deriv);
                fuzzy_dfs(
                    ctx,
                    edge.next,
                    kok,
                    rank_tier,
                    b,
                    next_h,
                    depth,
                    pending,
                    zero_steps + 1,
                    morpheme_count,
                    need_surface || edge.requires_tail(),
                );
            }
            continue;
        }

        let Some((surf_inline, b2, edge_constraint)) = realize_pattern(edge.pattern(), b) else {
            continue;
        };
        let surf = surf_inline.as_str();
        let next_h_base = h.step(d, edge.next, edge.morpheme, edge.is_caus_t(), is_deriv);

        if surf.is_empty() {
            if zero_steps < MAX_ZERO_STEPS {
                fuzzy_dfs(
                    ctx,
                    edge.next,
                    kok,
                    rank_tier,
                    b2,
                    next_h_base,
                    depth,
                    pending,
                    zero_steps + 1,
                    morpheme_count,
                    need_surface,
                );
            }
            continue;
        }

        if let Some(req) = pending {
            let first_vowel = surf.chars().next().is_some_and(unlu_mu);
            let ok = match req {
                NextCharConstraint::RequiresVowel => first_vowel,
                NextCharConstraint::ForbidsVowel => !first_vowel,
            };
            if !ok {
                continue;
            }
        }

        let mut new_depth = depth;
        let mut alive = true;
        let cur_budget = ctx.collector.budget;
        for ch in surf.chars() {
            new_depth += 1;
            if new_depth > max_cand_len {
                alive = false;
                break;
            }
            ctx.dp.advance_row(new_depth, ch, ctx.target_chars);
            if ctx.dp.is_dead(new_depth, cur_budget) {
                alive = false;
                break;
            }
        }
        if !alive {
            continue;
        }

        let saved_len = ctx.word_buf.len();
        ctx.word_buf.push_str(surf);
        let next_h = next_h_base.commit_surface(edge.morpheme, is_deriv, unlu_mu(b2.son));
        fuzzy_dfs(
            ctx,
            edge.next,
            kok,
            rank_tier,
            b2,
            next_h,
            new_depth,
            edge_constraint,
            0,
            morpheme_count + 1,
            false,
        );
        ctx.word_buf.truncate(saved_len);
    }
}

/// Scans a `[lo, hi)` slice of `CompiledLexicon` `G` using LCP-pruned incremental DP with
/// exponential gallop-skipping of dead prefix subtrees, pushing surviving stems into `out`.
#[allow(clippy::too_many_arguments)]
fn scan_kkl1_range<'a>(
    base: &'a CompiledLexicon,
    lo: usize,
    hi: usize,
    target_chars: &[char],
    budget: u16,
    min_raw_tier: u8,
    skip_lowercase_abbr: bool,
    dp: &mut DpWorkspace,
    out: &mut Vec<StemMatch<'a>>,
) {
    let target_len = target_chars.len();
    let max_stem_chars = (target_len + 2).min(MAX_CAND_CHARS);
    let verified_limit = base.verified_root_count() as u32;

    let mut prev_chars = ['\0'; MAX_CAND_CHARS + 1];
    let mut prev_len: usize = 0;

    let mut sid = lo;
    while sid < hi {
        let Some(surf) = base.stem_str(sid as u32) else {
            sid += 1;
            continue;
        };

        // Compute longest common prefix with previous stem in characters.
        let mut lcp = 0usize;
        let mut cur_iter = surf.char_indices().peekable();
        while lcp < prev_len {
            if let Some(&(_, c)) = cur_iter.peek()
                && c == prev_chars[lcp]
            {
                lcp += 1;
                let _ = cur_iter.next();
            } else {
                break;
            }
        }

        let mut r = lcp;
        let mut dead_byte_end: Option<usize> = None;
        for (byte_idx, c) in cur_iter {
            r += 1;
            if r > max_stem_chars {
                dead_byte_end = Some(byte_idx + c.len_utf8());
                break;
            }
            prev_chars[r - 1] = c;
            dp.advance_row(r, c, target_chars);
            if dp.is_dead(r, budget) {
                dead_byte_end = Some(byte_idx + c.len_utf8());
                break;
            }
        }

        if let Some(byte_end) = dead_byte_end {
            // Retain valid computed rows (< r) so the next stem after gallop can reuse LCP.
            prev_len = r.saturating_sub(1);
            sid = gallop_skip_prefix(base, sid, hi, &surf.as_bytes()[..byte_end]);
            continue;
        }

        prev_len = r;
        let stem_min_cost = dp.min_row[r];

        // Skip 1-2 char stems that already burned >= 1 edit matching a long (>= 6 char) word:
        // they cannot plausibly be the lexical root and would otherwise flood `stems` under 2-edit budgets.
        if r < 3 && target_len >= 6 && stem_min_cost >= COST_EDIT {
            sid += 1;
            continue;
        }

        // Stem survived DP! Collect matching records from KKL1.
        for rec in base.stem_records(sid as u32) {
            let rid = rec.root_id();
            let is_verified = rid < verified_limit;
            if min_raw_tier >= 2 && !is_verified {
                continue;
            }
            if min_raw_tier == 1 && is_verified {
                continue;
            }
            if skip_lowercase_abbr && base.root_pos(rid) == Some(Pos::Abbreviation) {
                continue;
            }
            if let Some(kok) = base.root_ref(rid) {
                out.push(StemMatch {
                    hit: StemHitRef {
                        yuzey: surf,
                        unlu_ister: rec.vowel_req(),
                        degisik_zamir: rec.modified_pronoun(),
                        bilesik_govde: rec.compound_stem(),
                        fiil: rec.verb_stem_kind(),
                        kok,
                    },
                    prefix_min_cost: stem_min_cost,
                    stem_chars_len: r,
                });
            }
        }

        sid += 1;
    }
}

/// Scans all stems in `OverlayLexicon` (if present) for matches within `budget`.
fn scan_overlay_stems<'a>(
    lex: LexiconView<'a>,
    target_chars: &[char],
    budget: u16,
    dp: &mut DpWorkspace,
    out: &mut Vec<StemMatch<'a>>,
) {
    let Some(ov) = lex.overlay else {
        return;
    };
    let max_stem_chars = (target_chars.len() + 2).min(MAX_CAND_CHARS);
    let mut ov_hits: Vec<(&'a str, StemHitRef<'a>)> = Vec::new();
    ov.for_each_all_stems(|surf, hit| ov_hits.push((surf, hit)));
    // Deterministic ordering so even node-budget exhaustion is 100% reproducible.
    ov_hits.sort_by(|(sa, ha), (sb, hb)| {
        sa.cmp(sb)
            .then_with(|| ha.kok.kok.cmp(hb.kok.kok))
            .then_with(|| ha.kok.tur.as_str().cmp(hb.kok.tur.as_str()))
    });

    for (surf, hit) in ov_hits {
        let mut r = 0usize;
        let mut alive = true;
        for c in surf.chars() {
            r += 1;
            if r > max_stem_chars {
                alive = false;
                break;
            }
            dp.advance_row(r, c, target_chars);
            if dp.is_dead(r, budget) {
                alive = false;
                break;
            }
        }
        if alive && r > 0 {
            out.push(StemMatch {
                hit,
                prefix_min_cost: dp.min_row[r],
                stem_chars_len: r,
            });
        }
    }
}

/// Expands a collected list of candidate stems through the continuous-DP fuzzy CSR automaton.
/// Returns the number of fuzzy DFS nodes visited.
#[allow(clippy::too_many_arguments)]
fn expand_stems(
    input_raw: &str,
    target_lower: &str,
    target_chars: &[char],
    profile: InputProfile,
    min_raw_tier: u8,
    total_node_limit: u32,
    stems: &mut [StemMatch<'_>],
    dp: &mut DpWorkspace,
    collector: &mut CandidateCollector,
) -> u32 {
    // Prioritize real lexical roots (3+ chars ahead of 1-2 char stems, balancing stem edit cost
    // against unexplained tail length) so long roots are always expanded before short prefixes
    // can exhaust the fuzzy DFS budget.
    let target_len = target_chars.len();
    stems.sort_by(|a, b| {
        let a_tiny = a.stem_chars_len < 3 && target_len >= 5;
        let b_tiny = b.stem_chars_len < 3 && target_len >= 5;
        let a_score = a
            .prefix_min_cost
            .saturating_add((target_len.saturating_sub(a.stem_chars_len) as u16).saturating_mul(3));
        let b_score = b
            .prefix_min_cost
            .saturating_add((target_len.saturating_sub(b.stem_chars_len) as u16).saturating_mul(3));
        a_tiny
            .cmp(&b_tiny)
            .then_with(|| a_score.cmp(&b_score))
            .then_with(|| a.prefix_min_cost.cmp(&b.prefix_min_cost))
            .then_with(|| b.stem_chars_len.cmp(&a.stem_chars_len))
            .then_with(|| a.hit.yuzey.cmp(b.hit.yuzey))
    });

    let target_byte_offsets = build_byte_offsets(target_lower);
    let mut ctx = FuzzyDfsCtx {
        input_raw,
        target_lower,
        target_chars,
        target_byte_offsets,
        profile,
        dp,
        collector,
        word_buf: String::with_capacity(MAX_CAND_CHARS * 2),
        stem_nodes: 0,
        stem_node_limit: MAX_NODES_PER_STEM,
        total_nodes: 0,
        total_node_limit,
    };

    for sm in stems.iter() {
        let cur_budget = ctx.collector.budget;
        if sm.prefix_min_cost > cur_budget.saturating_add(COST_EDIT) {
            continue;
        }
        // Once the fuzzy node budget is exhausted, still allow zero-edit exact-suffix stems
        // (they cost ~0.2 us and do not increment `total_nodes`).
        let exact_only_stem = sm.prefix_min_cost.saturating_add(COST_DIACRITIC) > cur_budget;
        if ctx.total_nodes >= ctx.total_node_limit && !exact_only_stem {
            continue;
        }
        let hit = sm.hit;
        if hit.kok.ext_flags.contains(ExtRootFlags::VULGAR) {
            continue;
        }
        let raw_tier = if hit.kok.verified { 2 } else { 1 };
        if raw_tier < min_raw_tier {
            continue;
        }
        if profile.lowercase_no_apos && hit.kok.tur == Pos::Abbreviation {
            continue;
        }
        let Some(b) = stem_phon_context(hit) else {
            continue;
        };

        // Recompute exact DP rows for this stem surface.
        let mut r = 0usize;
        let mut alive = true;
        for c in hit.yuzey.chars() {
            r += 1;
            ctx.dp.advance_row(r, c, ctx.target_chars);
            if ctx.dp.is_dead(r, cur_budget) {
                alive = false;
                break;
            }
        }
        if !alive {
            continue;
        }

        let rank_tier = ctx.profile.rank_tier(raw_tier, hit.kok.tur);
        let d0 = baslangic_ref(hit.kok, hit.degisik_zamir, hit.bilesik_govde, hit.fiil);
        let h0 = History::for_root(hit.kok, hit.bilesik_govde, unlu_mu(b.son));
        let pending = stem_constraint(hit.unlu_ister);

        ctx.word_buf.clear();
        ctx.word_buf.push_str(hit.yuzey);
        ctx.stem_nodes = 0;
        ctx.stem_node_limit = if sm.stem_chars_len <= 3 && target_len >= 6 {
            MAX_NODES_SHORT_STEM
        } else {
            MAX_NODES_PER_STEM
        };

        fuzzy_dfs(
            &mut ctx, d0, hit.kok, rank_tier, b, h0, r, pending, 0, 0, false,
        );
    }
    ctx.total_nodes
}

/// Probes a candidate lowercase/raw surface with `analyze_strict` and records it if valid at
/// `>= min_raw_tier`.
#[allow(clippy::too_many_arguments)]
fn probe_strict_variant(
    analyzer: &Analyzer,
    lex: LexiconView<'_>,
    input_raw: &str,
    target_chars: &[char],
    variant_lower: &str,
    profile: InputProfile,
    min_raw_tier: u8,
    collector: &mut CandidateCollector,
) {
    let analyses = analyzer.analyze_strict(variant_lower);
    let Some((rank_tier, mc)) = best_analysis_meta(lex, &analyses, profile, min_raw_tier) else {
        return;
    };
    let cand_chars: Vec<char> = variant_lower.chars().collect();
    let cost = weighted_dl_banded(target_chars, &cand_chars, collector.budget);
    if cost <= collector.budget {
        let formatted = format_like_input(input_raw, variant_lower);
        collector.insert(formatted, cost, rank_tier, mc);
    }
}

/// Probes an ASCII-folded variant with `analyze_ascii`, reconstructs all valid Turkish surfaces
/// via `analiz_yuzeyi`, and records each valid candidate within `collector.budget`.
#[allow(clippy::too_many_arguments)]
fn probe_ascii_variant(
    analyzer: &Analyzer,
    lex: LexiconView<'_>,
    input_raw: &str,
    target_chars: &[char],
    variant_ascii: &str,
    profile: InputProfile,
    min_raw_tier: u8,
    collector: &mut CandidateCollector,
) {
    let analyses = analyzer.analyze_ascii(variant_ascii);
    if analyses.is_empty() {
        return;
    }
    for a in &analyses {
        if is_vulgar_analysis(lex, a) {
            continue;
        }
        let raw_tier = lex.root_tier(&a.root, a.pos);
        if raw_tier < min_raw_tier {
            continue;
        }
        let restored_lower = analiz_yuzeyi(lex, variant_ascii, a);
        let cand_chars: Vec<char> = restored_lower.chars().collect();
        let cost = pure_diacritic_cost(target_chars, &cand_chars)
            .unwrap_or_else(|| weighted_dl_banded(target_chars, &cand_chars, collector.budget));
        if cost <= collector.budget {
            let formatted = format_like_input(input_raw, &restored_lower);
            let rank_tier = profile.rank_tier(raw_tier, a.pos);
            collector.insert(formatted, cost, rank_tier, a.morphemes.len());
        }
    }
}

/// Layer B1: Fast targeted 1-edit neighborhood probe (deletions, adjacent transpositions,
/// Turkish voicing & Q-keyboard substitutions, and position-0 prepend/substitutions).
#[allow(clippy::too_many_arguments)]
fn run_layer_b1_probe(
    analyzer: &Analyzer,
    lex: LexiconView<'_>,
    input_raw: &str,
    target_chars: &[char],
    profile: InputProfile,
    min_raw_tier: u8,
    has_pure_diacritic: bool,
    collector: &mut CandidateCollector,
) {
    let n = target_chars.len();
    let mut buf = String::with_capacity(n * 2 + 4);

    // 1. Deletions (`n` variants, cost 1.00) — catches extra chars anywhere in root or suffix.
    if n >= 2 && COST_EDIT <= collector.budget {
        for skip in 0..n {
            buf.clear();
            for (i, &c) in target_chars.iter().enumerate() {
                if i != skip {
                    buf.push(c);
                }
            }
            probe_strict_variant(
                analyzer,
                lex,
                input_raw,
                target_chars,
                &buf,
                profile,
                min_raw_tier,
                collector,
            );
        }
    }

    // 2. Adjacent transpositions (`n - 1` variants, cost 0.80).
    if n >= 2 && COST_TRANS <= collector.budget {
        for i in 0..n - 1 {
            if target_chars[i] == target_chars[i + 1] {
                continue;
            }
            buf.clear();
            for (j, &c) in target_chars.iter().enumerate() {
                if j == i {
                    buf.push(target_chars[i + 1]);
                } else if j == i + 1 {
                    buf.push(target_chars[i]);
                } else {
                    buf.push(c);
                }
            }
            probe_strict_variant(
                analyzer,
                lex,
                input_raw,
                target_chars,
                &buf,
                profile,
                min_raw_tier,
                collector,
            );
        }
    }

    // 3. Turkish voicing (`0.50`) + Q-keyboard neighbor (`0.60`) substitutions.
    if COST_VOICING <= collector.budget {
        for i in 0..n {
            let orig = target_chars[i];
            for_each_voicing_partner(orig, |rep| {
                buf.clear();
                for (j, &c) in target_chars.iter().enumerate() {
                    buf.push(if j == i { rep } else { c });
                }
                probe_strict_variant(
                    analyzer,
                    lex,
                    input_raw,
                    target_chars,
                    &buf,
                    profile,
                    min_raw_tier,
                    collector,
                );
            });
            if COST_Q_NEIGHBOR <= collector.budget {
                for_each_q_neighbor(orig, |rep| {
                    buf.clear();
                    for (j, &c) in target_chars.iter().enumerate() {
                        buf.push(if j == i { rep } else { c });
                    }
                    probe_strict_variant(
                        analyzer,
                        lex,
                        input_raw,
                        target_chars,
                        &buf,
                        profile,
                        min_raw_tier,
                        collector,
                    );
                });
            }
        }
    }

    // 4. Position-0 arbitrary substitution + prepend via fast `analyze_strict` (~22 us total)
    //    unless Layer A already found a pure diacritic match (`0.25..=0.75`).
    if COST_EDIT <= collector.budget && !has_pure_diacritic {
        let first_char = target_chars[0];
        let rest_slice = &target_chars[1..];

        // Position-0 substitutions (28 Turkish letters via fast `analyze_strict`).
        for &rep in &TR_ALPHABET {
            if rep == first_char {
                continue;
            }
            buf.clear();
            buf.push(rep);
            for &c in rest_slice {
                buf.push(c);
            }
            probe_strict_variant(
                analyzer,
                lex,
                input_raw,
                target_chars,
                &buf,
                profile,
                min_raw_tier,
                collector,
            );
        }

        // Position-0 prepends (29 Turkish letters via fast `analyze_strict`).
        if n < MAX_CAND_CHARS {
            for &rep in &TR_ALPHABET {
                buf.clear();
                buf.push(rep);
                for &c in target_chars {
                    buf.push(c);
                }
                probe_strict_variant(
                    analyzer,
                    lex,
                    input_raw,
                    target_chars,
                    &buf,
                    profile,
                    min_raw_tier,
                    collector,
                );
            }
        }
    }
}

/// Scans the 1-char bucket for `ch` in `base` if it has not yet been marked in `scanned`.
#[allow(clippy::too_many_arguments)]
fn scan_letter_bucket<'a>(
    base: &'a CompiledLexicon,
    ch: char,
    scanned: &mut [bool; 32],
    target_chars: &[char],
    budget: u16,
    min_raw_tier: u8,
    skip_lowercase_abbr: bool,
    dp: &mut DpWorkspace,
    stems: &mut Vec<StemMatch<'a>>,
) {
    if let Some(idx) = key_index(ch) {
        if scanned[idx] {
            return;
        }
        scanned[idx] = true;
    }
    let mut pbuf = [0u8; 4];
    let pstr = ch.encode_utf8(&mut pbuf);
    let (lo, hi) = kkl1_prefix_range(base, pstr);
    if lo < hi {
        scan_kkl1_range(
            base,
            lo,
            hi,
            target_chars,
            budget,
            min_raw_tier,
            skip_lowercase_abbr,
            dp,
            stems,
        );
    }
}

/// Runs Layer B2 (virtual-trie stem scan + fuzzy CSR automaton) with progressive iterative
/// deepening:
/// - **Stage 1 (`budget <= 1.00`):** Scans `W[0]` (+ diacritic twin) first; expands to `W[1]` and
///   voicing/Q-neighbor letters only if no tight (`<= 0.75`) verified hit was already found.
/// - **Stage 1.5 (`budget <= 1.25`):** When Stage 1 found a `0.80..=1.00` hit with fewer than
///   `max_results` entries, runs a tight `1.25` cap on `W[0]` (recovers double-Q-neighbor and
///   diacritic+1-edit candidates like `kitso -> kitap` in `< 50 us` without full 2-edit cost).
/// - **Stage 2 (`budget <= 2.00`):** Runs ONLY when no `<= 1.00` verified hit exists: scans
///   `W[0]/W[1]` first, then voicing/Q-neighbors, then wide `TR_ALPHABET` only if needed.
#[allow(clippy::too_many_arguments)]
fn run_layer_b2_plain(
    lex: LexiconView<'_>,
    input_raw: &str,
    target_lower: &str,
    target_chars: &[char],
    profile: InputProfile,
    min_raw_tier: u8,
    has_pure_diacritic: bool,
    budget_cfg: SuggestBudget,
    max_cost_cap: u16,
    collector: &mut CandidateCollector,
) {
    let base = lex.base;
    let skip_abbr = profile.lowercase_no_apos;
    let mut dp = DpWorkspace::new(target_chars.len());
    let mut stems: Vec<StemMatch<'_>> = Vec::with_capacity(64);

    let c0 = target_chars[0];
    let mut core_letters = ['\0'; 4];
    let mut core_len = 0usize;
    let push_unique = |arr: &mut [char], len: &mut usize, ch: char| {
        if *len < arr.len() && !arr[..*len].contains(&ch) {
            arr[*len] = ch;
            *len += 1;
        }
    };
    push_unique(&mut core_letters, &mut core_len, c0);
    if let Some(twin) = diacritic_twin(c0) {
        push_unique(&mut core_letters, &mut core_len, twin);
    }

    let mut near_letters = ['\0'; 12];
    let mut near_len = 0usize;
    if target_chars.len() >= 2 {
        let c1 = target_chars[1];
        if !core_letters[..core_len].contains(&c1) {
            push_unique(&mut near_letters, &mut near_len, c1);
        }
        if let Some(twin) = diacritic_twin(c1)
            && !core_letters[..core_len].contains(&twin)
        {
            push_unique(&mut near_letters, &mut near_len, twin);
        }
    }
    for_each_voicing_partner(c0, |ch| {
        if !core_letters[..core_len].contains(&ch) {
            push_unique(&mut near_letters, &mut near_len, ch);
        }
    });
    for_each_q_neighbor(c0, |ch| {
        if !core_letters[..core_len].contains(&ch) {
            push_unique(&mut near_letters, &mut near_len, ch);
        }
    });

    // --- Stage 1: tight 1-edit budget (<= 0.80 when Layer A already found a pure diacritic
    //     match; otherwise full <= 1.00, or the caller's full <= 1.25 cap in single-pass bounded
    //     mode so bounded callers never rescan KKL1 buckets twice) ---
    let saved_budget = collector.budget;
    let bounded_single_pass = max_cost_cap <= 25 && !budget_cfg.relax_early_exit;
    let stage1_cap = if has_pure_diacritic {
        saved_budget.min(COST_TRANS)
    } else if bounded_single_pass {
        saved_budget
    } else {
        saved_budget.min(COST_EDIT)
    };
    collector.budget = stage1_cap;

    let mut scanned = [false; 32];
    for &ch in &core_letters[..core_len] {
        scan_letter_bucket(
            base,
            ch,
            &mut scanned,
            target_chars,
            stage1_cap,
            min_raw_tier,
            skip_abbr,
            &mut dp,
            &mut stems,
        );
    }
    if min_raw_tier == 2 {
        scan_overlay_stems(lex, target_chars, stage1_cap, &mut dp, &mut stems);
    }
    // Only scan secondary starting letters in Stage 1 if we don't already have a tight (<= 0.75)
    // verified match, OR when relaxed early-exit is requested without a pure diacritic match.
    // In single-pass bounded mode (`<= 1.25`), Layer B1 already checked all pos-0 edits across
    // all 29 letters, so scanning only `core_letters` avoids ~8 extra KKL1 bucket scans per OOV.
    let relax_active = budget_cfg.relax_early_exit && !has_pure_diacritic;
    if !bounded_single_pass && (collector.best_verified_cost >= COST_TRANS || relax_active) {
        for &ch in &near_letters[..near_len] {
            scan_letter_bucket(
                base,
                ch,
                &mut scanned,
                target_chars,
                stage1_cap,
                min_raw_tier,
                skip_abbr,
                &mut dp,
                &mut stems,
            );
        }
    }
    expand_stems(
        input_raw,
        target_lower,
        target_chars,
        profile,
        min_raw_tier,
        budget_cfg.max_dfs_nodes,
        &mut stems,
        &mut dp,
        collector,
    );

    if bounded_single_pass {
        return;
    }

    if collector.entries.len() < collector.max_results {
        collector.budget = saved_budget;
    }

    if relax_active {
        if collector.budget <= COST_EDIT {
            return;
        }
        // When Stage 1 already found a <= 1.00 hit under relaxed mode, run bounded Stage 2a on
        // `core_letters` + overlay (`relaxed_stage2_nodes`) so a single rare/OOV decoy never clips
        // edit-2 recall while keeping p50 latency low.
        if collector.best_verified_cost <= COST_EDIT {
            stems.clear();
            scanned = [false; 32];
            let stage2_budget = collector.budget;
            for &ch in &core_letters[..core_len] {
                scan_letter_bucket(
                    base,
                    ch,
                    &mut scanned,
                    target_chars,
                    stage2_budget,
                    min_raw_tier,
                    skip_abbr,
                    &mut dp,
                    &mut stems,
                );
            }
            if min_raw_tier == 2 {
                scan_overlay_stems(lex, target_chars, stage2_budget, &mut dp, &mut stems);
            }
            expand_stems(
                input_raw,
                target_lower,
                target_chars,
                profile,
                min_raw_tier,
                budget_cfg.relaxed_stage2_nodes,
                &mut stems,
                &mut dp,
                collector,
            );
            return;
        }
    } else {
        // Fast exit: already have a strong (<= 0.75) verified hit, or full `max_results` at <= 1.00.
        if collector.best_verified_cost < COST_TRANS
            || (collector.best_verified_cost <= COST_EDIT
                && collector.entries.len() >= collector.max_results)
            || collector.budget <= COST_EDIT
        {
            return;
        }

        // --- Stage 1.5: if we already have a verified `0.80..=1.00` hit (Categories 2/3) but fewer
        //     than `max_results` entries, run a fast `<= 1.25` fill on `W[0]` only (catches double
        //     Q-keyboard like `kitso -> kitap` at 1.20 without triggering expensive 2.00 search). ---
        if collector.best_verified_cost <= COST_EDIT {
            let fill_cap = collector.budget.min(25);
            collector.budget = fill_cap;
            stems.clear();
            scanned = [false; 32];
            for &ch in &core_letters[..core_len] {
                scan_letter_bucket(
                    base,
                    ch,
                    &mut scanned,
                    target_chars,
                    fill_cap,
                    min_raw_tier,
                    skip_abbr,
                    &mut dp,
                    &mut stems,
                );
            }
            expand_stems(
                input_raw,
                target_lower,
                target_chars,
                profile,
                min_raw_tier,
                budget_cfg.max_dfs_nodes,
                &mut stems,
                &mut dp,
                collector,
            );
            return;
        }
    }

    // --- Stage 2a: full 2-edit search (up to `max_cost_cap`) on core letters W[0] + twin(W[0]) ---
    stems.clear();
    scanned = [false; 32];
    let stage2_budget = collector.budget;
    for &ch in &core_letters[..core_len] {
        scan_letter_bucket(
            base,
            ch,
            &mut scanned,
            target_chars,
            stage2_budget,
            min_raw_tier,
            skip_abbr,
            &mut dp,
            &mut stems,
        );
    }
    if min_raw_tier == 2 {
        scan_overlay_stems(lex, target_chars, stage2_budget, &mut dp, &mut stems);
    }
    expand_stems(
        input_raw,
        target_lower,
        target_chars,
        profile,
        min_raw_tier,
        budget_cfg.max_dfs_nodes,
        &mut stems,
        &mut dp,
        collector,
    );

    // --- Stage 2b: near starting letters (W[1], voicing, Q-neighbors) if still needed ---
    if collector.best_verified_cost > COST_EDIT && collector.budget > COST_EDIT {
        stems.clear();
        let near_budget = collector.budget;
        for &ch in &near_letters[..near_len] {
            scan_letter_bucket(
                base,
                ch,
                &mut scanned,
                target_chars,
                near_budget,
                min_raw_tier,
                skip_abbr,
                &mut dp,
                &mut stems,
            );
        }
        if !stems.is_empty() {
            expand_stems(
                input_raw,
                target_lower,
                target_chars,
                profile,
                min_raw_tier,
                budget_cfg.max_dfs_nodes,
                &mut stems,
                &mut dp,
                collector,
            );
        }
    }

    // --- Stage 2c: wide 29-letter fallback ONLY if still no strong/moderate verified match
    //     and caller requested full > 1.25 budget (B1 already checks pos-0 edits <= 1.00). ---
    if max_cost_cap > 25
        && collector.best_verified_cost > 30
        && collector.entries.len() < collector.max_results
        && collector.budget > COST_EDIT
    {
        stems.clear();
        let wide_budget = collector.budget;
        for &ch in &TR_ALPHABET {
            scan_letter_bucket(
                base,
                ch,
                &mut scanned,
                target_chars,
                wide_budget,
                min_raw_tier,
                skip_abbr,
                &mut dp,
                &mut stems,
            );
        }
        if !stems.is_empty() {
            expand_stems(
                input_raw,
                target_lower,
                target_chars,
                profile,
                min_raw_tier,
                budget_cfg.max_dfs_nodes,
                &mut stems,
                &mut dp,
                collector,
            );
        }
    }
}

/// Apostrophe-aware fuzzy suffix expansion (`head'tail`): matches `head` to lexicon stems (or
/// spoken numeral reading) and expands `tail` via the CSR automaton.
#[allow(clippy::too_many_arguments)]
fn run_layer_b2_apostrophe(
    analyzer: &Analyzer,
    lex: LexiconView<'_>,
    input_raw: &str,
    head_raw: &str,
    apos_char: char,
    tail_raw: &str,
    profile: InputProfile,
    min_raw_tier: u8,
    max_cost_cap: u16,
    max_dfs_nodes: u32,
    collector: &mut CandidateCollector,
) {
    let head_lower = sapkasiz(&kucult(head_raw));
    let tail_lower = sapkasiz(&kucult(tail_raw));
    let head_clean: String =
        if head_lower.contains('.') && head_lower.chars().any(char::is_alphabetic) {
            head_lower.chars().filter(|&c| c != '.').collect()
        } else {
            head_lower.clone()
        };
    let head_chars: Vec<char> = head_clean.chars().collect();
    let tail_chars: Vec<char> = tail_lower.chars().collect();
    if head_chars.is_empty()
        || head_chars.len() > MAX_SUGGEST_CHARS
        || tail_chars.len() > MAX_SUGGEST_CHARS
    {
        return;
    }

    let head_casing = detect_casing(head_raw);
    let tail_casing = detect_casing(tail_raw);

    // Subcase 1: Numeral with apostrophe (`1923'ta` -> `1923'te`).
    if head_raw.bytes().any(|b| b.is_ascii_digit()) {
        if let Some(okunus) = sayi_okunusu(&head_lower) {
            let mut tail_dp = DpWorkspace::new(tail_chars.len());
            let mut num_hits: Vec<StemHitRef<'_>> = Vec::new();
            lex.for_each_stem(&okunus, |h| {
                if h.kok.tur == Pos::Numeral {
                    num_hits.push(h);
                }
            });
            if okunus == "dört" {
                lex.for_each_stem("dörd", |h| {
                    if h.kok.tur == Pos::Numeral {
                        num_hits.push(h);
                    }
                });
            }
            for hit in num_hits {
                let Some(b) = stem_phon_context(hit) else {
                    continue;
                };
                let d0 = baslangic_ref(hit.kok, hit.degisik_zamir, hit.bilesik_govde, hit.fiil);
                let h0 = History::for_root(hit.kok, hit.bilesik_govde, unlu_mu(b.son));
                let pending = stem_constraint(hit.unlu_ister);
                let mut suf_collector = CandidateCollector::new(collector.max_results.max(8));
                suf_collector.budget = collector.budget;
                let tail_byte_offsets = build_byte_offsets(&tail_lower);
                let mut ctx = FuzzyDfsCtx {
                    input_raw: tail_raw,
                    target_lower: &tail_lower,
                    target_chars: &tail_chars,
                    target_byte_offsets: tail_byte_offsets,
                    profile,
                    dp: &mut tail_dp,
                    collector: &mut suf_collector,
                    word_buf: String::with_capacity(24),
                    stem_nodes: 0,
                    stem_node_limit: MAX_NODES_PER_STEM,
                    total_nodes: 0,
                    total_node_limit: max_dfs_nodes,
                };
                fuzzy_dfs(
                    &mut ctx,
                    d0,
                    hit.kok,
                    profile.rank_tier(2, Pos::Numeral),
                    b,
                    h0,
                    0,
                    pending,
                    0,
                    0,
                    false,
                );
                for (suf, meta) in suf_collector.entries {
                    if suf.is_empty() && !tail_chars.is_empty() {
                        continue;
                    }
                    let full = format!("{head_raw}{apos_char}{suf}");
                    let parsed = analyzer.analyze_strict(&full);
                    if let Some((rt, mc)) = best_analysis_meta(lex, &parsed, profile, min_raw_tier)
                    {
                        collector.insert(full, meta.cost, rt, mc);
                    }
                }
            }
        }
        return;
    }

    // Subcase 2: Lexicon headword + apostrophe + suffix (`Ankra'dan`, `Istanbul'dn`, `Togg'n`).
    let base = lex.base;
    let mut head_dp = DpWorkspace::new(head_chars.len());
    let mut head_stems: Vec<StemMatch<'_>> = Vec::with_capacity(64);
    let mut scanned = [false; 32];
    let budget = collector.budget;

    let c0 = head_chars[0];
    scan_letter_bucket(
        base,
        c0,
        &mut scanned,
        &head_chars,
        budget,
        min_raw_tier,
        false,
        &mut head_dp,
        &mut head_stems,
    );
    if let Some(twin) = diacritic_twin(c0) {
        scan_letter_bucket(
            base,
            twin,
            &mut scanned,
            &head_chars,
            budget,
            min_raw_tier,
            false,
            &mut head_dp,
            &mut head_stems,
        );
    }
    if head_chars.len() >= 2 {
        let c1 = head_chars[1];
        scan_letter_bucket(
            base,
            c1,
            &mut scanned,
            &head_chars,
            budget,
            min_raw_tier,
            false,
            &mut head_dp,
            &mut head_stems,
        );
        if let Some(twin) = diacritic_twin(c1) {
            scan_letter_bucket(
                base,
                twin,
                &mut scanned,
                &head_chars,
                budget,
                min_raw_tier,
                false,
                &mut head_dp,
                &mut head_stems,
            );
        }
    }
    let mut q_buf = ['\0'; 10];
    let mut q_n = 0usize;
    for_each_voicing_partner(c0, |v| {
        if q_n < q_buf.len() {
            q_buf[q_n] = v;
            q_n += 1;
        }
    });
    for_each_q_neighbor(c0, |q| {
        if q_n < q_buf.len() {
            q_buf[q_n] = q;
            q_n += 1;
        }
    });
    for &q in &q_buf[..q_n] {
        scan_letter_bucket(
            base,
            q,
            &mut scanned,
            &head_chars,
            budget,
            min_raw_tier,
            false,
            &mut head_dp,
            &mut head_stems,
        );
    }
    if min_raw_tier == 2 {
        scan_overlay_stems(lex, &head_chars, budget, &mut head_dp, &mut head_stems);
    }

    // Filter to stems whose FULL length matches `head_chars` within `collector.budget`
    // and whose POS accepts apostrophe attachment (`Noun | ProperNoun | Abbreviation`).
    let mut matched_heads: Vec<(u16, StemHitRef<'_>)> = Vec::new();
    for sm in &head_stems {
        if !matches!(
            sm.hit.kok.tur,
            Pos::Noun | Pos::ProperNoun | Pos::Abbreviation
        ) {
            continue;
        }
        let s_chars: Vec<char> = sm.hit.yuzey.chars().collect();
        let d_head = weighted_dl_banded(&head_chars, &s_chars, budget);
        if d_head <= budget {
            matched_heads.push((d_head, sm.hit));
        }
    }

    // If no priority head matched tightly, scan remaining letters in G for pos-0 edits.
    if max_cost_cap > 25 && matched_heads.iter().all(|(d, _)| *d > COST_EDIT) {
        head_stems.clear();
        for &ch in &TR_ALPHABET {
            scan_letter_bucket(
                base,
                ch,
                &mut scanned,
                &head_chars,
                budget,
                min_raw_tier,
                false,
                &mut head_dp,
                &mut head_stems,
            );
        }
        for sm in &head_stems {
            if !matches!(
                sm.hit.kok.tur,
                Pos::Noun | Pos::ProperNoun | Pos::Abbreviation
            ) {
                continue;
            }
            let s_chars: Vec<char> = sm.hit.yuzey.chars().collect();
            let d_head = weighted_dl_banded(&head_chars, &s_chars, budget);
            if d_head <= budget {
                matched_heads.push((d_head, sm.hit));
            }
        }
    }

    matched_heads.sort_by(|(da, ha), (db, hb)| {
        da.cmp(db)
            .then_with(|| ha.yuzey.cmp(hb.yuzey))
            .then_with(|| ha.kok.tur.as_str().cmp(hb.kok.tur.as_str()))
    });

    let mut tail_dp = DpWorkspace::new(tail_chars.len());
    let tail_byte_offsets = build_byte_offsets(&tail_lower);
    let mut total_nodes = 0u32;

    for (d_head, hit) in matched_heads {
        if total_nodes >= max_dfs_nodes || d_head > collector.budget {
            break;
        }
        let rem_budget = collector.budget - d_head;
        let Some(b) = stem_phon_context(hit) else {
            continue;
        };
        let d0 = baslangic_ref(hit.kok, hit.degisik_zamir, hit.bilesik_govde, hit.fiil);
        let h0 = History::for_root(hit.kok, hit.bilesik_govde, unlu_mu(b.son));
        let pending = stem_constraint(hit.unlu_ister);
        let raw_tier = if hit.kok.verified { 2 } else { 1 };
        let rt = profile.rank_tier(raw_tier, hit.kok.tur);

        let mut suf_collector = CandidateCollector::new(collector.max_results.max(8));
        suf_collector.budget = rem_budget;

        let mut ctx = FuzzyDfsCtx {
            input_raw: tail_raw,
            target_lower: &tail_lower,
            target_chars: &tail_chars,
            target_byte_offsets: tail_byte_offsets,
            profile,
            dp: &mut tail_dp,
            collector: &mut suf_collector,
            word_buf: String::with_capacity(24),
            stem_nodes: 0,
            stem_node_limit: MAX_NODES_PER_STEM,
            total_nodes,
            total_node_limit: max_dfs_nodes,
        };
        fuzzy_dfs(&mut ctx, d0, hit.kok, rt, b, h0, 0, pending, 0, 0, false);
        total_nodes = ctx.total_nodes;

        let head_fmt = apply_casing(hit.yuzey, head_casing);
        for (suf_fmt, meta) in suf_collector.entries {
            let total_cost = d_head.saturating_add(meta.cost);
            if total_cost > collector.budget || suf_fmt.is_empty() {
                continue;
            }
            let tail_out = apply_casing(&kucult(&suf_fmt), tail_casing);
            let full = format!("{head_fmt}{apos_char}{tail_out}");
            let parsed = analyzer.analyze_strict(&full);
            if let Some((verified_rt, mc)) = best_analysis_meta(lex, &parsed, profile, min_raw_tier)
            {
                collector.insert(full, total_cost, verified_rt, mc);
            }
        }
    }

    // Also probe apostrophe-stripped plain Layer B1 so missing/extra chars in `head` with P3sg
    // (`Bankas'nın` -> `Bankası'nın`) are recovered cleanly.
    let target_chars: Vec<char> = sapkasiz(&kucult(input_raw)).chars().collect();
    if target_chars.len() <= MAX_SUGGEST_CHARS {
        run_layer_b1_probe(
            analyzer,
            lex,
            input_raw,
            &target_chars,
            profile,
            min_raw_tier,
            false,
            collector,
        );
    }
}

/// Core entrypoint backing [`Analyzer::suggest`].
pub(crate) fn suggest(analyzer: &Analyzer, word: &str, max_results: usize) -> Vec<Suggestion> {
    suggest_with_budget(analyzer, word, max_results, SuggestBudget::default())
}

/// Core entrypoint backing [`Analyzer::suggest_with_budget`] and [`Analyzer::suggest_bounded`].
pub(crate) fn suggest_with_budget(
    analyzer: &Analyzer,
    word: &str,
    max_results: usize,
    budget: SuggestBudget,
) -> Vec<Suggestion> {
    if max_results == 0 || word.is_empty() || !word.chars().any(char::is_alphabetic) {
        return Vec::new();
    }

    let lex = analyzer.lexicon_view();

    // Layer 0 — Fast Path: valid verified (Tier-2) Turkish word (rejects OOV tier-0 fallbacks
    // and noisy corpus-proper tier-1 entries such as `Istanbul` / `Kitab`).
    // If all strict Tier-2 parses are `VULGAR` (`sik`) AND clean verified ASCII twins exist
    // (`sık`, `şık`), defer to Layer A so clean twins are suggested instead of profanity.
    let strict = analyzer.analyze_strict(word);
    let has_clean_verified_strict = strict
        .iter()
        .any(|a| lex.root_tier(&a.root, a.pos) == 2 && !is_vulgar_analysis(lex, a));
    let has_verified_strict =
        has_clean_verified_strict || strict.iter().any(|a| lex.root_tier(&a.root, a.pos) == 2);
    if has_verified_strict {
        let vulgar_only_with_clean_twin = !has_clean_verified_strict
            && word.is_ascii()
            && ascii_katlanabilir_mi(word)
            && analyzer
                .analyze_ascii(&ascii_katla(word))
                .iter()
                .any(|a| lex.root_tier(&a.root, a.pos) == 2 && !is_vulgar_analysis(lex, a));
        if !vulgar_only_with_clean_twin {
            return vec![Suggestion {
                word: word.to_string(),
                distance: 0.0,
            }];
        }
    }

    // DoS / malformed input guards.
    if word.len() > AZAMI_KELIME_BAYT {
        return Vec::new();
    }
    let word_lower = kucult(word);
    let target_chars: Vec<char> = word_lower.chars().collect();
    if target_chars.is_empty() || target_chars.len() > MAX_SUGGEST_CHARS {
        return Vec::new();
    }
    if word.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Vec::new();
    }
    let bad_chars = word.chars().filter(|&c| !is_plausible_word_char(c)).count();
    if bad_chars > 2 {
        return Vec::new();
    }

    let apos_split = split_first_apostrophe(word);
    let has_apos = apos_split.is_some();
    let first_lower = word.chars().next().is_some_and(char::is_lowercase);
    let profile = InputProfile {
        lowercase_no_apos: first_lower && !has_apos,
        has_apos,
    };

    let max_cost_cap = max_cost_u16(budget.max_cost);
    let mut collector = CandidateCollector::with_budget(max_results, max_cost_cap);

    // Layer A — Diacritic restoration (0.25 per restored/swapped diacritic).
    let word_ascii = ascii_katla(word);
    probe_ascii_variant(
        analyzer,
        lex,
        word,
        &target_chars,
        &word_ascii,
        profile,
        2,
        &mut collector,
    );
    let has_pure_diacritic = collector.best_verified_cost <= 15;

    // Fast mathematical exit when `max_results == 1` and Layer A already found a verified
    // diacritic-only match strictly cheaper than any non-diacritic edit (< 0.50).
    if max_results == 1 && collector.best_verified_cost < COST_VOICING {
        return collector.into_sorted();
    }

    // Layer B — Weighted Damerau-Levenshtein + Morphotactic verification (Tier-2 verified).
    if let Some((head_raw, apos_char, tail_raw)) = apos_split {
        if !head_raw.is_empty() && !tail_raw.is_empty() {
            run_layer_b2_apostrophe(
                analyzer,
                lex,
                word,
                head_raw,
                apos_char,
                tail_raw,
                profile,
                2,
                max_cost_cap,
                budget.max_dfs_nodes,
                &mut collector,
            );
        } else {
            run_layer_b1_probe(
                analyzer,
                lex,
                word,
                &target_chars,
                profile,
                2,
                has_pure_diacritic,
                &mut collector,
            );
        }
    } else {
        run_layer_b1_probe(
            analyzer,
            lex,
            word,
            &target_chars,
            profile,
            2,
            has_pure_diacritic,
            &mut collector,
        );
        run_layer_b2_plain(
            lex,
            word,
            &word_lower,
            &target_chars,
            profile,
            2,
            has_pure_diacritic,
            budget,
            max_cost_cap,
            &mut collector,
        );
    }

    // Tier-1 (`proper-from-corpus.dict`) fallback ONLY when verified Tier-2 search found zero
    // suggestions AND the input starts uppercase (e.g. `Microsoft`, `Googla` -> `Google`).
    if collector.entries.is_empty() && !first_lower {
        if strict
            .iter()
            .any(|a| lex.root_tier(&a.root, a.pos) == 1 && !is_vulgar_analysis(lex, a))
        {
            return vec![Suggestion {
                word: word.to_string(),
                distance: 0.0,
            }];
        }
        probe_ascii_variant(
            analyzer,
            lex,
            word,
            &target_chars,
            &word_ascii,
            profile,
            1,
            &mut collector,
        );
        if let Some((head_raw, apos_char, tail_raw)) = apos_split {
            if !head_raw.is_empty() && !tail_raw.is_empty() {
                run_layer_b2_apostrophe(
                    analyzer,
                    lex,
                    word,
                    head_raw,
                    apos_char,
                    tail_raw,
                    profile,
                    1,
                    max_cost_cap,
                    budget.max_dfs_nodes,
                    &mut collector,
                );
            }
        } else {
            run_layer_b1_probe(
                analyzer,
                lex,
                word,
                &target_chars,
                profile,
                1,
                false,
                &mut collector,
            );
            run_layer_b2_plain(
                lex,
                word,
                &word_lower,
                &target_chars,
                profile,
                1,
                false,
                budget,
                max_cost_cap,
                &mut collector,
            );
        }
    }

    collector.into_sorted()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::Analyzer;

    /// Reference O(m * n) unbanded weighted Damerau-Levenshtein for verifying `weighted_dl_banded`.
    fn naive_weighted_dl(w: &[char], c: &[char]) -> u16 {
        let n = w.len();
        let m = c.len();
        let mut dp = vec![vec![INF; n + 1]; m + 1];
        for (j, cell) in dp[0].iter_mut().enumerate() {
            *cell = (j as u16).saturating_mul(COST_EDIT).min(INF);
        }
        for (r, row) in dp.iter_mut().enumerate() {
            row[0] = (r as u16).saturating_mul(COST_EDIT).min(INF);
        }
        for r in 1..=m {
            for j in 1..=n {
                let del = dp[r][j - 1].saturating_add(COST_EDIT);
                let ins = dp[r - 1][j].saturating_add(COST_EDIT);
                let sub = dp[r - 1][j - 1].saturating_add(char_sub_cost(w[j - 1], c[r - 1]));
                let mut best = del.min(ins).min(sub);
                if r >= 2 && j >= 2 {
                    let tc = transposition_cost(w[j - 2], w[j - 1], c[r - 2], c[r - 1]);
                    if tc < INF {
                        best = best.min(dp[r - 2][j - 2].saturating_add(tc));
                    }
                }
                dp[r][j] = best.min(INF);
            }
        }
        dp[m][n]
    }

    #[test]
    fn q_keyboard_table_is_symmetric_and_irreflexive() {
        for &a in &INDEX_TO_KEY {
            assert!(!is_q_neighbor(a, a), "{a} cannot neighbor itself");
            for &b in &INDEX_TO_KEY {
                assert_eq!(
                    is_q_neighbor(a, b),
                    is_q_neighbor(b, a),
                    "asymmetry for ({a}, {b})"
                );
            }
        }
        assert!(is_q_neighbor('q', 'w'));
        assert!(is_q_neighbor('q', 'a'));
        assert!(is_q_neighbor('e', 'r'));
        assert!(is_q_neighbor('e', 'd'));
        assert!(is_q_neighbor('e', 's'));
        assert!(is_q_neighbor('t', 'y'));
        assert!(is_q_neighbor('t', 'g'));
        assert!(is_q_neighbor('t', 'f'));
        assert!(is_q_neighbor('i', 'ş'));
        assert!(is_q_neighbor('i', 'ğ'));
        assert!(is_q_neighbor('i', 'ü'));
        assert!(is_q_neighbor('o', 'p'));
        assert!(is_q_neighbor('a', 's'));
        assert!(!is_q_neighbor('q', 'z'));
        assert!(!is_q_neighbor('a', 'p'));
    }

    #[test]
    fn banded_dl_matches_naive_exactly_within_max_cost() {
        let pairs = [
            ("kitap", "kitap"),
            ("ktiap", "kitap"),
            ("kıtab", "kitap"),
            ("kitso", "kitap"),
            ("gozlugum", "gözlüğüm"),
            ("kitaplarimizdan", "kitaplarımızdan"),
            ("kitaplarımzdan", "kitaplarımızdan"),
            ("geliyroum", "geliyorum"),
            ("geluyprum", "geliyorum"),
            ("turkıyr", "türkiye"),
            ("ögretmn", "öğretmen"),
            ("cumhuryet", "cumhuriyet"),
            ("ıstanbul'dn", "istanbul'dan"),
            ("a", "ab"),
            ("ab", "ba"),
            ("abc", "xyz"),
        ];
        for (a, b) in pairs {
            let wa: Vec<char> = a.chars().collect();
            let cb: Vec<char> = b.chars().collect();
            let exact = naive_weighted_dl(&wa, &cb);
            let banded = weighted_dl_banded(&wa, &cb, MAX_COST);
            if exact <= MAX_COST {
                assert_eq!(banded, exact, "mismatch on ({a}, {b})");
            } else {
                assert_eq!(banded, INF, "should exceed MAX_COST on ({a}, {b})");
            }
        }
    }

    #[test]
    fn fast_path_valid_words_return_distance_zero() {
        let a = Analyzer::new();
        for w in [
            "kitap",
            "kitaplarımızdan",
            "gözlüğüm",
            "okuyamadım",
            "İstanbul'dan",
            "Ankara'dan",
            "Türkiye'de",
            "1923'te",
            "TBMM'ye",
        ] {
            let res = a.suggest(w, 5);
            assert_eq!(
                res,
                vec![Suggestion {
                    word: w.to_string(),
                    distance: 0.0,
                }],
                "fast path failed for {w:?}"
            );
        }
    }

    #[test]
    fn diacritic_restoration_suggestions() {
        let a = Analyzer::new();

        let g = a.suggest("gozlugum", 5);
        assert_eq!(g[0].word, "gözlüğüm", "got {g:?}");
        assert!(g[0].distance <= 0.75, "got {g:?}");

        let long_ascii = a.suggest("gorustugumuzde", 5);
        assert_eq!(long_ascii[0].word, "görüştüğümüzde", "got {long_ascii:?}");
        assert!(long_ascii[0].distance <= 0.75, "got {long_ascii:?}");

        let k = a.suggest("kitaplarimizdan", 5);
        assert_eq!(k[0].word, "kitaplarımızdan");
        assert!((k[0].distance - 0.5).abs() < 1e-5, "got {k:?}");

        let ist = a.suggest("Istanbul'dan", 5);
        assert_eq!(ist[0].word, "İstanbul'dan", "got {ist:?}");
        assert!((ist[0].distance - 0.25).abs() < 1e-5, "got {ist:?}");

        let ok = a.suggest("okuyamadim", 5);
        assert_eq!(ok[0].word, "okuyamadım", "got {ok:?}");
        assert!((ok[0].distance - 0.25).abs() < 1e-5, "got {ok:?}");

        let gz = a.suggest("gözlügüm", 5);
        assert_eq!(gz[0].word, "gözlüğüm", "got {gz:?}");
        assert!((gz[0].distance - 0.25).abs() < 1e-5, "got {gz:?}");

        // Wrong diacritic repair (`ı` -> `i`)
        let wrong_dia = a.suggest("kıtap", 5);
        assert_eq!(wrong_dia[0].word, "kitap", "got {wrong_dia:?}");
        assert!((wrong_dia[0].distance - 0.25).abs() < 1e-5);

        // Voicing / devoicing spelling mistakes (`p↔b`, `t↔d`)
        assert_eq!(a.suggest("kitapı", 5)[0].word, "kitabı");
        assert_eq!(a.suggest("yapdı", 5)[0].word, "yaptı");
    }

    #[test]
    fn one_edit_and_keyboard_and_two_edit_suggestions() {
        let a = Analyzer::new();

        // Transposition
        assert_eq!(a.suggest("ktiap", 5)[0].word, "kitap");
        assert_eq!(a.suggest("geliyroum", 5)[0].word, "geliyorum");

        // Deletion (missing char): `kitaplarımzdan` ties at 1.00 between `kitaplarımdan` (del z)
        // and `kitaplarımızdan` (ins ı); both must appear in top-2 with distance 1.0.
        let kmz = a.suggest("kitaplarımzdan", 5);
        assert!(
            kmz.iter()
                .take(2)
                .any(|s| s.word == "kitaplarımızdan" && (s.distance - 1.0).abs() < 1e-5),
            "expected 'kitaplarımızdan' in top-2 of {kmz:?}"
        );
        assert_eq!(a.suggest("bilgisayr", 5)[0].word, "bilgisayar");
        assert_eq!(a.suggest("bilgisayrlar", 5)[0].word, "bilgisayarlar");
        assert_eq!(a.suggest("bilgisyar", 5)[0].word, "bilgisayar");
        assert_eq!(a.suggest("cumhuryet", 5)[0].word, "cumhuriyet");

        // Insertion (extra char)
        assert_eq!(a.suggest("kitapp", 5)[0].word, "kitap");
        assert_eq!(a.suggest("geliyoorum", 5)[0].word, "geliyorum");

        // Turkish Q-keyboard neighbor substitution (1-edit & 2-edit)
        assert_eq!(a.suggest("türkiyr", 5)[0].word, "türkiye");
        let kitso = a.suggest("kitso", 5);
        assert!(
            kitso.iter().any(|s| s.word == "kitap"),
            "expected 'kitap' in {kitso:?}"
        );
        let gel = a.suggest("geluyprum", 5);
        assert_eq!(gel[0].word, "geliyorum", "got {gel:?}");

        // 2-edit (diacritic + edit / root errors): `kıtab` has 1-edit Q-neighbor `kıtan` (0.60)
        // and voicing+diacritic `kitap` (0.75) right behind it in top-2.
        let kitab = a.suggest("kıtab", 5);
        assert!(
            kitab
                .iter()
                .take(2)
                .any(|s| s.word == "kitap" && (s.distance - 0.75).abs() < 1e-5),
            "expected 'kitap' (0.75) in top-2 of {kitab:?}"
        );
        assert_eq!(a.suggest("ögretmn", 5)[0].word, "öğretmen");
    }

    #[test]
    fn casing_apostrophe_and_overlay_dictionary_suggestions() {
        let mut a = Analyzer::new();

        // Capitalization & apostrophe preservation
        assert_eq!(a.suggest("Kitablar", 5)[0].word, "Kitaplar");
        assert_eq!(a.suggest("TURKIYR", 5)[0].word, "TÜRKİYE");

        // `Ankra'dan` ties at distance 1.0 between `Anka'dan` (del `r`) and `Ankara'dan` (ins `a`).
        let ank = a.suggest("Ankra'dan", 5);
        assert!(
            ank.iter()
                .take(2)
                .any(|s| s.word == "Ankara'dan" && (s.distance - 1.0).abs() < 1e-5),
            "expected 'Ankara'dan' in top-2 of {ank:?}"
        );

        let istdn = a.suggest("Istanbul'dn", 5);
        assert!(
            istdn.iter().any(|s| s.word == "İstanbul'dan"),
            "expected 'İstanbul'dan' in {istdn:?}"
        );

        // Numeral apostrophe harmony typo
        let num = a.suggest("1923'ta", 5);
        assert_eq!(num[0].word, "1923'te", "got {num:?}");

        // Custom OverlayLexicon (`add_dictionary`)
        a.add_dictionary("Togg [P:Prop]\nfintek\n").unwrap();
        assert_eq!(a.suggest("Togg", 5)[0].distance, 0.0);
        let togg = a.suggest("Toggg", 5);
        assert_eq!(togg[0].word, "Togg", "got {togg:?}");

        let fintek = a.suggest("fintke", 5);
        assert_eq!(fintek[0].word, "fintek", "got {fintek:?}");

        let fintek_inf = a.suggest("finteklrden", 5);
        assert_eq!(fintek_inf[0].word, "finteklerden", "got {fintek_inf:?}");

        // Tier-1 corpus-proper fallback when no verified Tier-2 suggestion exists
        #[cfg(not(feature = "slim"))]
        {
            assert_eq!(a.suggest("Microsoft", 5)[0].word, "Microsoft");
            assert_eq!(a.suggest("Microsoft", 5)[0].distance, 0.0);
            let ms = a.suggest("Microsft", 5);
            assert_eq!(ms[0].word, "Microsoft", "got {ms:?}");
        }
    }

    #[test]
    fn edge_cases_and_invariants() {
        let a = Analyzer::new();

        assert!(a.suggest("kitap", 0).is_empty());
        assert!(a.suggest("ktiap", 0).is_empty());
        assert!(a.suggest("", 5).is_empty());
        assert!(a.suggest("   ", 5).is_empty());
        assert!(a.suggest("...", 5).is_empty());
        assert!(a.suggest("1923", 5).is_empty());
        assert!(a.suggest("🚀✨🔥", 5).is_empty());
        assert!(a.suggest(&"a".repeat(80), 5).is_empty());
        assert!(a.suggest(&"ğ".repeat(150), 5).is_empty());
        assert!(a.suggest("a b", 5).is_empty());

        // Determinism and uniqueness check
        let r1 = a.suggest("ktiap", 5);
        let r2 = a.suggest("ktiap", 5);
        assert_eq!(r1, r2);
        assert!(r1.len() <= 5);
        for w in r1.windows(2) {
            assert!(w[0].distance <= w[1].distance);
            assert_ne!(w[0].word, w[1].word);
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn suggestion_serde_roundtrip() {
        let s = Suggestion {
            word: "gözlüğüm".to_string(),
            distance: 0.75,
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: Suggestion = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
    }

    /// Reproducible 4-category synthetic Turkish spellcheck benchmark on `TrMor2018 <DOC>` test
    /// split (`b % 10 == 9`, `N = 1,000` words per category, `CacheConfig::Disabled`).
    ///
    /// Run with:
    /// `TRMOR_PATH=/path/to/trmor2018.train cargo test --release -p kokek-core benchmark_trmor2018_four_categories -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn benchmark_trmor2018_four_categories() {
        use crate::CacheConfig;
        use std::time::Instant;

        struct Rng64(u64);
        impl Rng64 {
            fn new(seed: u64) -> Self {
                Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
            }
            fn next_u64(&mut self) -> u64 {
                let mut z = self.0;
                self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                z ^ (z >> 31)
            }
            fn range(&mut self, bound: usize) -> usize {
                (self.next_u64() as usize) % bound
            }
        }

        let path = std::env::var("TRMOR_PATH").unwrap_or_else(|_| {
            if std::path::Path::new("veri/trmor/trmor2018.train").exists() {
                "veri/trmor/trmor2018.train".to_string()
            } else {
                "<repo>/veri/trmor/trmor2018.train".to_string()
            }
        });
        assert!(
            !path.to_ascii_lowercase().contains("handtagged"),
            "handtagged forbidden"
        );
        let text = std::fs::read_to_string(&path).expect("cannot read trmor2018.train");

        let analyzer = Analyzer::builder()
            .cache(CacheConfig::Disabled)
            .build()
            .expect("build analyzer");
        let lex = analyzer.lexicon_view();

        let is_tier2 = |w: &str| {
            analyzer
                .analyze_strict(w)
                .iter()
                .any(|a| lex.root_tier(&a.root, a.pos) == 2)
        };

        let mut test_words: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut doc_count = 0usize;
        let mut active_doc = 0usize;
        for line in text.lines() {
            if line.starts_with("<CORPUS") || line.starts_with("<DOC") {
                assert!(!line.to_ascii_lowercase().contains("handtagged"));
                if line.starts_with("<DOC") {
                    active_doc = doc_count;
                    doc_count += 1;
                }
                continue;
            }
            if line.starts_with('<') || line.trim().is_empty() || active_doc % 10 != 9 {
                continue;
            }
            let Some(surface) = line.split('\t').next() else {
                continue;
            };
            if surface.chars().count() < 4 || surface.chars().count() > 24 {
                continue;
            }
            let all_alpha_or_apos = surface.chars().all(|c| c.is_alphabetic() || kesme_mi(c));
            if !all_alpha_or_apos {
                continue;
            }
            if !is_tier2(surface) {
                continue;
            }
            if seen.insert(surface.to_string()) {
                test_words.push(surface.to_string());
            }
        }

        // Deterministic Fisher-Yates shuffle on unique test-split words.
        let mut rng = Rng64::new(20_261_124);
        for i in (1..test_words.len()).rev() {
            let j = rng.range(i + 1);
            test_words.swap(i, j);
        }

        let fold_keep_case = |w: &str| -> String {
            w.chars()
                .map(|c| match c {
                    'ç' => 'c',
                    'Ç' => 'C',
                    'ğ' => 'g',
                    'Ğ' => 'G',
                    'ı' | 'î' => 'i',
                    'İ' | 'Î' => 'I',
                    'ö' => 'o',
                    'Ö' => 'O',
                    'ş' => 's',
                    'Ş' => 'S',
                    'ü' | 'û' => 'u',
                    'Ü' | 'Û' => 'U',
                    'â' => 'a',
                    'Â' => 'A',
                    other => other,
                })
                .collect()
        };

        let apply_one_edit = |chars: &[char], rng: &mut Rng64| -> Option<Vec<char>> {
            let mut v = chars.to_vec();
            let alpha_idxs: Vec<usize> = v
                .iter()
                .enumerate()
                .filter_map(|(i, c)| c.is_alphabetic().then_some(i))
                .collect();
            if alpha_idxs.len() < 3 {
                return None;
            }
            match rng.range(4) {
                0 => {
                    // Deletion
                    let pos = alpha_idxs[rng.range(alpha_idxs.len())];
                    v.remove(pos);
                }
                1 => {
                    // Insertion
                    let pos = alpha_idxs[rng.range(alpha_idxs.len())];
                    let ch = TR_ALPHABET[rng.range(TR_ALPHABET.len())];
                    v.insert(pos, ch);
                }
                2 => {
                    // Adjacent transposition
                    let candidates: Vec<usize> = (0..v.len().saturating_sub(1))
                        .filter(|&i| {
                            v[i].is_alphabetic()
                                && v[i + 1].is_alphabetic()
                                && kucult(&v[i].to_string()) != kucult(&v[i + 1].to_string())
                        })
                        .collect();
                    if candidates.is_empty() {
                        return None;
                    }
                    let pos = candidates[rng.range(candidates.len())];
                    v.swap(pos, pos + 1);
                }
                _ => {
                    // Arbitrary substitution
                    let pos = alpha_idxs[rng.range(alpha_idxs.len())];
                    let orig_lo = kucult(&v[pos].to_string()).chars().next().unwrap_or('a');
                    let mut rep = TR_ALPHABET[rng.range(TR_ALPHABET.len())];
                    if rep == orig_lo {
                        rep =
                            TR_ALPHABET[(rng.range(TR_ALPHABET.len() - 1) + 1) % TR_ALPHABET.len()];
                    }
                    v[pos] = if v[pos].is_uppercase() {
                        turkce_buyut_harf(rep)
                    } else {
                        rep
                    };
                }
            }
            Some(v)
        };

        let apply_q_sub = |chars: &[char], rng: &mut Rng64| -> Option<Vec<char>> {
            let mut v = chars.to_vec();
            let idxs: Vec<usize> = v
                .iter()
                .enumerate()
                .filter_map(|(i, &c)| {
                    let lo = kucult(&c.to_string()).chars().next()?;
                    (c.is_alphabetic() && key_index(lo).is_some()).then_some(i)
                })
                .collect();
            if idxs.is_empty() {
                return None;
            }
            let pos = idxs[rng.range(idxs.len())];
            let lo = kucult(&v[pos].to_string()).chars().next()?;
            let mut neigh = Vec::new();
            for_each_q_neighbor(lo, |q| {
                if !matches!(q, 'q' | 'w' | 'x') {
                    neigh.push(q);
                }
            });
            if neigh.is_empty() {
                return None;
            }
            let rep = neigh[rng.range(neigh.len())];
            v[pos] = if v[pos].is_uppercase() {
                turkce_buyut_harf(rep)
            } else {
                rep
            };
            Some(v)
        };

        const TARGET_N: usize = 1000;
        let mut cat1: Vec<(String, String)> = Vec::new(); // 100% ASCII diacritic drop
        let mut cat2: Vec<(String, String)> = Vec::new(); // 1-edit
        let mut cat3: Vec<(String, String)> = Vec::new(); // Turkish Q-keyboard neighbor
        let mut cat4: Vec<(String, String)> = Vec::new(); // 2-edit (root + inflection)

        for w in &test_words {
            if cat1.len() < TARGET_N {
                let folded = fold_keep_case(w);
                if folded != *w && !is_tier2(&folded) {
                    cat1.push((folded, w.clone()));
                }
            }
            if cat2.len() < TARGET_N {
                let chars: Vec<char> = w.chars().collect();
                for _ in 0..8 {
                    if let Some(mutated) = apply_one_edit(&chars, &mut rng) {
                        let s: String = mutated.into_iter().collect();
                        if s != *w && !is_tier2(&s) {
                            cat2.push((s, w.clone()));
                            break;
                        }
                    }
                }
            }
            if cat3.len() < TARGET_N {
                let chars: Vec<char> = w.chars().collect();
                for _ in 0..8 {
                    if let Some(mutated) = apply_q_sub(&chars, &mut rng) {
                        let s: String = mutated.into_iter().collect();
                        if s != *w && !is_tier2(&s) {
                            cat3.push((s, w.clone()));
                            break;
                        }
                    }
                }
            }
            if cat4.len() < TARGET_N && w.chars().count() >= 6 && !w.chars().any(kesme_mi) {
                // Ensure the word is inflected (root + suffix) when possible.
                let analyses = analyzer.analyze_strict(w);
                if analyses
                    .iter()
                    .any(|a| !a.morphemes.is_empty() && a.root.chars().count() >= 3)
                {
                    let chars: Vec<char> = w.chars().collect();
                    let root_len = analyses
                        .iter()
                        .filter(|a| !a.morphemes.is_empty() && a.root.chars().count() >= 3)
                        .map(|a| a.root.chars().count())
                        .max()
                        .unwrap_or(chars.len() / 2)
                        .min(chars.len() - 2);
                    for _ in 0..10 {
                        // 1 edit in root half + 1 edit in suffix half.
                        let (left, right) = chars.split_at(root_len);
                        let Some(l_mut) = apply_one_edit(left, &mut rng) else {
                            continue;
                        };
                        let Some(r_mut) = (if right.len() >= 3 {
                            apply_one_edit(right, &mut rng)
                        } else {
                            apply_q_sub(right, &mut rng)
                        }) else {
                            continue;
                        };
                        let mut combined = l_mut;
                        combined.extend(r_mut);
                        let s: String = combined.into_iter().collect();
                        if s != *w && !is_tier2(&s) {
                            cat4.push((s, w.clone()));
                            break;
                        }
                    }
                }
            }
            if cat1.len() >= TARGET_N
                && cat2.len() >= TARGET_N
                && cat3.len() >= TARGET_N
                && cat4.len() >= TARGET_N
            {
                break;
            }
        }

        println!(
            "TrMor2018 <DOC> test (b%10==9) pool: {} unique Tier-2 words",
            test_words.len()
        );
        let mut all_latencies_us: Vec<f64> = Vec::new();
        for (name, pairs) in [
            ("1. Diyakritik dusmesi (100% ASCII)", &cat1),
            ("2. 1-duzenleme (sil/ekle/trans/ikame)", &cat2),
            ("3. Turkce Q-klavye komsu ikame", &cat3),
            ("4. 2-duzenleme (kok + cekim)", &cat4),
        ] {
            let mut top1 = 0usize;
            let mut top5 = 0usize;
            let mut lats: Vec<f64> = Vec::with_capacity(pairs.len());
            for (typo, gold) in pairs {
                let t0 = Instant::now();
                let res = analyzer.suggest(typo, 5);
                let us = t0.elapsed().as_secs_f64() * 1e6;
                lats.push(us);
                all_latencies_us.push(us);
                let gold_lo = kucult(gold);
                if res.first().is_some_and(|s| kucult(&s.word) == gold_lo) {
                    top1 += 1;
                }
                if res.iter().any(|s| kucult(&s.word) == gold_lo) {
                    top5 += 1;
                }
            }
            lats.sort_by(|a, b| a.total_cmp(b));
            let n = pairs.len().max(1);
            let p50 = lats[lats.len() / 2];
            let p95 = lats[(lats.len() * 95) / 100];
            let mean = lats.iter().sum::<f64>() / n as f64;
            println!(
                "{:<40} N={:<4} Top-1={:5.2}% ({}/{}) Top-5={:5.2}% ({}/{}) p50={:7.1}us p95={:7.1}us mean={:7.1}us",
                name,
                pairs.len(),
                100.0 * top1 as f64 / n as f64,
                top1,
                n,
                100.0 * top5 as f64 / n as f64,
                top5,
                n,
                p50,
                p95,
                mean
            );
        }
        all_latencies_us.sort_by(|a, b| a.total_cmp(b));
        let p50 = all_latencies_us[all_latencies_us.len() / 2];
        let p95 = all_latencies_us[(all_latencies_us.len() * 95) / 100];
        let mean = all_latencies_us.iter().sum::<f64>() / all_latencies_us.len().max(1) as f64;
        println!(
            "OVERALL ({} queries): p50={:.1}us ({:.3}ms), p95={:.1}us ({:.3}ms), mean={:.1}us ({:.3}ms)",
            all_latencies_us.len(),
            p50,
            p50 / 1000.0,
            p95,
            p95 / 1000.0,
            mean,
            mean / 1000.0
        );
    }

    #[test]
    fn suggest_with_default_budget_matches_suggest() {
        let analyzer = Analyzer::new();
        for w in [
            "kitaplarimizdan",
            "kitso",
            "gidiyorm",
            "Ankra'dan",
            "geliyrum",
            "qwertyuiop",
        ] {
            let a = analyzer.suggest(w, 8);
            let b = analyzer.suggest_with_budget(w, 8, SuggestBudget::default());
            assert_eq!(a, b, "default SuggestBudget diverged on {w}");
        }
    }

    #[test]
    fn suggest_bounded_respects_max_cost_and_node_limit() {
        let analyzer = Analyzer::new();
        // `kitso` -> `kitap` has distance 1.20 (2 Q-neighbor edits: s->a 0.60, o->p 0.60)
        // or 1-edit words <= 1.25; strict <= 1.25 bound must exclude any candidate > 1.25.
        for w in ["kitso", "geliyrum", "gidiyorm", "zxcvbnm", "kitplrmz"] {
            let bounded = analyzer.suggest_bounded(w, 8, 1.25, 400);
            for s in &bounded {
                assert!(
                    s.distance <= 1.2501,
                    "suggest_bounded exceeded max_cost=1.25 on {w}: {:?}",
                    s
                );
            }
        }
        // Tight node limit 0 still finds exact / Layer A / B1 candidates without panicking.
        let fast = analyzer.suggest_bounded("kitaplarimizdan", 5, 1.25, 0);
        assert!(
            fast.iter().any(|s| s.word == "kitaplarımızdan"),
            "expected diacritic hit under 0 DFS nodes, got {:?}",
            fast
        );
    }

    #[test]
    fn suggest_with_relaxed_early_exit_expands_past_single_le1_hit() {
        let analyzer = Analyzer::new();
        // `bırk` -> `bırak` is distance 1.00 (1 insertion), `bıraktı` / 2-edit forms > 1.00.
        // Verify relaxed early exit never loses standard <= 1.00 hits and runs cleanly within
        // `relaxed_stage2_nodes` returning >= as many candidates when pool < max_results.
        let std_res = analyzer.suggest("kitso", 12);
        let relaxed = analyzer.suggest_with_budget(
            "kitso",
            12,
            SuggestBudget {
                max_cost: 2.0,
                max_dfs_nodes: 2_000,
                relax_early_exit: true,
                relaxed_stage2_nodes: 1_500,
            },
        );
        assert!(!relaxed.is_empty());
        assert!(
            relaxed.len() >= std_res.len(),
            "relaxed early exit should not return fewer candidates ({} vs {})",
            relaxed.len(),
            std_res.len()
        );
    }
}
