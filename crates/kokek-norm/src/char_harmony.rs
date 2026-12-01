//! Character-level Turkish vowel/consonant harmony Viterbi decoder (`S2`) for OOV diacritic
//! recovery.
//!
//! Operates over the 8-state Turkish harmony state space (`CHAR_HARMONY_STATES = 8`,
//! `CHAR_TRANSITION_COUNT = 64`) and sparse `i16`-quantized emission weights stored in `KKN1`
//! section `S2`. Feature extraction is shared verbatim between inference and `train-hooks`
//! training (`extract_char_features`) to guarantee zero train/serve skew.

use std::cmp::Ordering;

pub use crate::kkn1::CHAR_SCHEMA_HASH;
use crate::kkn1::{CHAR_HARMONY_STATES, NormalizationModel, fnv1a_64};

/// Maximum character length decoded by [`decode_oov_harmony`] before falling back to identity.
const MAX_OOV_WORD_CHARS: usize = 64;

/// Returns `true` if `c` is an ASCII-ambiguous Turkish letter (`c, g, i, o, s, u`, any case).
#[inline]
pub(crate) const fn is_ascii_ambiguous_char(c: char) -> bool {
    matches!(
        c,
        'c' | 'g' | 'i' | 'o' | 's' | 'u' | 'C' | 'G' | 'I' | 'O' | 'S' | 'U'
    )
}

/// Returns `true` if `word` contains at least one ASCII-ambiguous Turkish letter
/// (`c, g, i, o, s, u`, any case).
#[inline]
pub(crate) fn has_ascii_ambiguous_letter(word: &str) -> bool {
    word.bytes().any(|b| {
        matches!(
            b,
            b'c' | b'g' | b'i' | b'o' | b's' | b'u' | b'C' | b'G' | b'I' | b'O' | b'S' | b'U'
        )
    })
}

/// Lowercases a single character for `S2` feature extraction, folding ambiguous uppercase ASCII
/// `'I'` to canonical `'i'` while preserving explicit Turkish characters (`ç, ğ, ı, ö, ş, ü`).
#[inline]
const fn feature_lower_char_inner(c: char) -> char {
    match c {
        'a'..='z' | 'ç' | 'ğ' | 'ı' | 'ö' | 'ş' | 'ü' | 'â' | 'î' | 'û' => c,
        'I' | 'İ' => 'i',
        'A'..='Z' => (c as u8 + 32) as char,
        'Ç' => 'ç',
        'Ğ' => 'ğ',
        'Ö' => 'ö',
        'Ş' => 'ş',
        'Ü' => 'ü',
        'Â' => 'â',
        'Î' => 'î',
        'Û' => 'û',
        other => other,
    }
}

/// Training hook (`train-hooks`): folds a single input character for `S2` feature extraction,
/// mapping ambiguous uppercase ASCII `'I'` (and `'İ'`) to canonical `'i'` while preserving
/// explicit Turkish letters (`ç, ğ, ı, ö, ş, ü, â, î, û`).
///
/// Shares the exact same preprocessing rule as [`decode_oov_harmony`], avoiding train/serve skew
/// against `kokek_core::phonology::kucult` (which maps `'I' -> 'ı'`).
#[cfg(feature = "train-hooks")]
#[inline]
pub const fn feature_lower_char(c: char) -> char {
    feature_lower_char_inner(c)
}

/// Returns the Turkish 4-way vowel-harmony class (`0..4`) if `lower_ch` is a vowel, or `None` for
/// consonants/symbols:
/// - `0`: Back + Unrounded (`a`, `ı`, `â`)
/// - `1`: Back + Rounded (`o`, `u`, `û`)
/// - `2`: Front + Unrounded (`e`, `i`, `î`)
/// - `3`: Front + Rounded (`ö`, `ü`)
#[inline]
const fn vowel_harmony_class(lower_ch: char) -> Option<usize> {
    match lower_ch {
        'a' | 'ı' | 'â' => Some(0),
        'o' | 'u' | 'û' => Some(1),
        'e' | 'i' | 'î' => Some(2),
        'ö' | 'ü' => Some(3),
        _ => None,
    }
}

/// Returns `true` for Turkish voiceless obstruents (*Fıstıkçı Şahap*: `f, s, t, k, ç, ş, h, p`).
#[inline]
const fn is_voiceless_obstruent(lower_ch: char) -> bool {
    matches!(lower_ch, 'f' | 's' | 't' | 'k' | 'ç' | 'ş' | 'h' | 'p')
}

/// Computes the next `S2` char-harmony Viterbi state (`0..8`) given `prev_state` and the
/// Turkish-lowercased character `lower_ch`.
///
/// State bit layout (`state = harmony_class | (voiceless_bit << 2)`):
/// - Bits `0..2` (`harmony_class`): `0` Back+Unrounded (`a, ı, â`), `1` Back+Rounded (`o, u, û`),
///   `2` Front+Unrounded (`e, i, î`), `3` Front+Rounded (`ö, ü`). Consonants inherit
///   `prev_state & 0b11`.
/// - Bit `2` (`+4`): `1` when `lower_ch` is a Turkish voiceless obstruent (`f, s, t, k, ç, ş, h, p`),
///   `0` for vowels and voiced consonants/symbols.
#[inline]
pub(crate) const fn char_harmony_state_inner(prev_state: usize, lower_ch: char) -> usize {
    let harmony = match vowel_harmony_class(lower_ch) {
        Some(cls) => cls,
        None => prev_state & 0b11,
    };
    let voiceless = if is_voiceless_obstruent(lower_ch) {
        4
    } else {
        0
    };
    harmony | voiceless
}

/// Training hook (`train-hooks`): computes the next `S2` char-harmony Viterbi state (`0..8`)
/// matching [`decode_oov_harmony`]'s exact state transition layout.
#[cfg(feature = "train-hooks")]
#[inline]
pub const fn char_harmony_state(prev_state: usize, lower_ch: char) -> usize {
    char_harmony_state_inner(prev_state, lower_ch)
}

/// Returns `(surface_char, lower_cand_char)` expansion options for `orig` preserving original case.
#[inline]
fn char_options(orig: char, lower_fallback: char) -> (usize, [(char, char); 2]) {
    match orig {
        'c' => (2, [('c', 'c'), ('ç', 'ç')]),
        'C' => (2, [('C', 'c'), ('Ç', 'ç')]),
        'g' => (2, [('g', 'g'), ('ğ', 'ğ')]),
        'G' => (2, [('G', 'g'), ('Ğ', 'ğ')]),
        'i' => (2, [('i', 'i'), ('ı', 'ı')]),
        'I' => (2, [('I', 'ı'), ('İ', 'i')]),
        'o' => (2, [('o', 'o'), ('ö', 'ö')]),
        'O' => (2, [('O', 'o'), ('Ö', 'ö')]),
        's' => (2, [('s', 's'), ('ş', 'ş')]),
        'S' => (2, [('S', 's'), ('Ş', 'ş')]),
        'u' => (2, [('u', 'u'), ('ü', 'ü')]),
        'U' => (2, [('U', 'u'), ('Ü', 'ü')]),
        other => (1, [(other, lower_fallback), (other, lower_fallback)]),
    }
}

/// Zero-allocation stack buffer for building domain-prefixed `fnv1a_64` feature keys.
struct HashBuf {
    buf: [u8; 48],
    len: usize,
}

impl HashBuf {
    #[inline]
    fn new(prefix: &[u8]) -> Self {
        let mut buf = [0u8; 48];
        let n = prefix.len().min(48);
        buf[..n].copy_from_slice(&prefix[..n]);
        Self { buf, len: n }
    }

    #[inline]
    fn push_byte(&mut self, b: u8) {
        if self.len < self.buf.len() {
            self.buf[self.len] = b;
            self.len += 1;
        }
    }

    #[inline]
    fn push_char(&mut self, c: char) {
        let mut tmp = [0u8; 4];
        let bytes = c.encode_utf8(&mut tmp).as_bytes();
        if self.len + bytes.len() <= self.buf.len() {
            self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
            self.len += bytes.len();
        }
    }

    #[inline]
    fn finish(&self) -> u64 {
        fnv1a_64(&self.buf[..self.len])
    }
}

#[inline]
fn char_at(chars: &[char], idx: isize) -> char {
    if idx < 0 {
        '^'
    } else if (idx as usize) >= chars.len() {
        '$'
    } else {
        chars[idx as usize]
    }
}

#[inline]
fn vowel_class_byte(v: char) -> u8 {
    match vowel_harmony_class(v) {
        Some(0) => b'0',
        Some(1) => b'1',
        Some(2) => b'2',
        Some(3) => b'3',
        _ => b'_',
    }
}

#[inline]
fn cand_class_byte(cand: char) -> u8 {
    match cand {
        'a' | 'ı' | 'â' => b'0',
        'o' | 'u' | 'û' => b'1',
        'e' | 'i' | 'î' => b'2',
        'ö' | 'ü' => b'3',
        'ç' | 'ş' => b'4',
        'c' | 'g' | 'ğ' | 's' => b'5',
        _ => b'6',
    }
}

#[inline]
fn dist_bucket_byte(dist: usize) -> u8 {
    match dist {
        0 => b'0',
        1 => b'1',
        2 => b'2',
        3 => b'3',
        _ => b'4',
    }
}

/// Core zero-allocation `S2` feature emitter shared identically by inference and training.
///
/// Emits `±3` window unigrams/bigrams/trigrams, nearest left/right vowel + distance bucket and
/// harmony class, word boundary marker, trailing 2/3-char suffix context, and candidate/adjacent
/// voicing class features, all hashed via `fnv1a_64` with explicit `"CH:"` domain prefixes.
pub(crate) fn for_each_char_feature(
    chars: &[char],
    pos: usize,
    cand: char,
    mut emit: impl FnMut(u64),
) {
    let n = chars.len();
    if pos >= n {
        return;
    }
    let ipos = pos as isize;
    let orig = chars[pos];
    let l1 = char_at(chars, ipos - 1);
    let l2 = char_at(chars, ipos - 2);
    let l3 = char_at(chars, ipos - 3);
    let r1 = char_at(chars, ipos + 1);
    let r2 = char_at(chars, ipos + 2);
    let r3 = char_at(chars, ipos + 3);

    #[inline]
    fn hash1(tag: &[u8], cand: char, a: char) -> u64 {
        let mut hb = HashBuf::new(tag);
        hb.push_char(cand);
        hb.push_byte(b'|');
        hb.push_char(a);
        hb.finish()
    }
    #[inline]
    fn hash2(tag: &[u8], cand: char, a: char, b: char) -> u64 {
        let mut hb = HashBuf::new(tag);
        hb.push_char(cand);
        hb.push_byte(b'|');
        hb.push_char(a);
        hb.push_char(b);
        hb.finish()
    }
    #[inline]
    fn hash3(tag: &[u8], cand: char, a: char, b: char, c: char) -> u64 {
        let mut hb = HashBuf::new(tag);
        hb.push_char(cand);
        hb.push_byte(b'|');
        hb.push_char(a);
        hb.push_char(b);
        hb.push_char(c);
        hb.finish()
    }

    // Baseline orig -> cand bias.
    emit(hash1(b"CH:b0|", cand, orig));

    // ±3 window unigrams.
    emit(hash1(b"CH:l1|", cand, l1));
    emit(hash1(b"CH:l2|", cand, l2));
    emit(hash1(b"CH:l3|", cand, l3));
    emit(hash1(b"CH:r1|", cand, r1));
    emit(hash1(b"CH:r2|", cand, r2));
    emit(hash1(b"CH:r3|", cand, r3));

    // ±3 window bigrams.
    emit(hash2(b"CH:ll|", cand, l2, l1));
    emit(hash2(b"CH:lr|", cand, l1, r1));
    emit(hash2(b"CH:rr|", cand, r1, r2));
    emit(hash2(b"CH:l32|", cand, l3, l2));
    emit(hash2(b"CH:r23|", cand, r2, r3));

    // ±3 window trigrams.
    emit(hash3(b"CH:tL|", cand, l3, l2, l1));
    emit(hash3(b"CH:tM1|", cand, l2, l1, r1));
    emit(hash3(b"CH:tM2|", cand, l1, r1, r2));
    emit(hash3(b"CH:tR|", cand, r1, r2, r3));

    // Nearest left vowel + distance bucket.
    let mut lv = '^';
    let mut lv_dist = 0usize;
    let mut k = pos;
    while k > 0 {
        k -= 1;
        if vowel_harmony_class(chars[k]).is_some() {
            lv = chars[k];
            lv_dist = pos - k;
            break;
        }
    }

    // Nearest right vowel + distance bucket.
    let mut rv = '$';
    let mut rv_dist = 0usize;
    for (idx, &ch) in chars.iter().enumerate().skip(pos + 1) {
        if vowel_harmony_class(ch).is_some() {
            rv = ch;
            rv_dist = idx - pos;
            break;
        }
    }

    let mut hb = HashBuf::new(b"CH:vL|");
    hb.push_char(cand);
    hb.push_byte(b'|');
    hb.push_char(lv);
    hb.push_byte(b'|');
    hb.push_byte(dist_bucket_byte(lv_dist));
    emit(hb.finish());

    let mut hb = HashBuf::new(b"CH:vLc|");
    hb.push_char(cand);
    hb.push_byte(b'|');
    hb.push_byte(vowel_class_byte(lv));
    emit(hb.finish());

    let mut hb = HashBuf::new(b"CH:vR|");
    hb.push_char(cand);
    hb.push_byte(b'|');
    hb.push_char(rv);
    hb.push_byte(b'|');
    hb.push_byte(dist_bucket_byte(rv_dist));
    emit(hb.finish());

    let mut hb = HashBuf::new(b"CH:vRc|");
    hb.push_char(cand);
    hb.push_byte(b'|');
    hb.push_byte(vowel_class_byte(rv));
    emit(hb.finish());

    let mut hb = HashBuf::new(b"CH:vB|");
    hb.push_char(cand);
    hb.push_byte(b'|');
    hb.push_char(lv);
    hb.push_byte(b'|');
    hb.push_char(rv);
    emit(hb.finish());

    // Word boundary position marker.
    let boundary = if pos == 0 {
        b'0'
    } else if pos == 1 {
        b'1'
    } else if pos + 1 == n {
        b'3'
    } else if pos + 2 == n {
        b'2'
    } else {
        b'4'
    };
    let mut hb = HashBuf::new(b"CH:wb|");
    hb.push_char(cand);
    hb.push_byte(b'|');
    hb.push_byte(boundary);
    emit(hb.finish());

    // Trailing 2- and 3-char word suffix markers.
    if n >= 2 {
        emit(hash2(b"CH:sf2|", cand, chars[n - 2], chars[n - 1]));
    }
    if n >= 3 {
        emit(hash3(
            b"CH:sf3|",
            cand,
            chars[n - 3],
            chars[n - 2],
            chars[n - 1],
        ));
    }

    // Candidate phonological class + adjacent voiceless obstruent markers.
    let prev_vl = if is_voiceless_obstruent(l1) {
        b'1'
    } else {
        b'0'
    };
    let next_vl = if is_voiceless_obstruent(r1) {
        b'1'
    } else {
        b'0'
    };
    let mut hb = HashBuf::new(b"CH:cc|");
    hb.push_char(cand);
    hb.push_byte(b'|');
    hb.push_byte(cand_class_byte(cand));
    hb.push_byte(prev_vl);
    hb.push_byte(next_vl);
    emit(hb.finish());
}

/// Training hook (`train-hooks`): extracts all `S2` char-harmony sparse feature hashes for placing
/// Turkish-lowercased candidate `cand` at `pos` inside the lowercased input character slice
/// `chars`, appending hashes to `out`.
///
/// Shares the exact same internal emitter as [`decode_oov_harmony`], guaranteeing zero train/serve
/// skew.
#[cfg(feature = "train-hooks")]
pub fn extract_char_features(chars: &[char], pos: usize, cand: char, out: &mut Vec<u64>) {
    for_each_char_feature(chars, pos, cand, |h| out.push(h));
}

/// Returns the index of the first vowel in `lower_chars` (or `lower_chars.len()` if vowelless).
///
/// Because every ASCII-ambiguous pair preserves vowel/consonant identity (`i↔ı`, `o↔ö`, `u↔ü`
/// vs `c↔ç`, `g↔ğ`, `s↔ş`), `first_vowel_pos` is invariant across all decoding paths; skipping
/// `char_transition` at or before `first_vowel_pos` prevents false Back-harmony bias on
/// consonant-initial words whose first syllable carries a front vowel (`göz`, `söz`, `gün`).
#[inline]
fn first_vowel_position_inner(lower_chars: &[char]) -> usize {
    lower_chars
        .iter()
        .position(|&c| vowel_harmony_class(c).is_some())
        .unwrap_or(lower_chars.len())
}

/// Training hook (`train-hooks`): returns the index of the first vowel in `lower_chars` (or
/// `lower_chars.len()` if vowelless), matching the exact `pos > first_vowel` transition boundary
/// used by [`decode_oov_harmony`].
#[cfg(feature = "train-hooks")]
#[inline]
pub fn first_vowel_position(lower_chars: &[char]) -> usize {
    first_vowel_position_inner(lower_chars)
}

/// Scores a specific character-aligned `candidate_word` against `ascii_word` under `model`'s `S2`
/// char-harmony weights and transition matrix (used to compute relative OOV margins vs identity).
pub(crate) fn score_word_harmony(
    model: &NormalizationModel,
    ascii_word: &str,
    candidate_word: &str,
) -> f32 {
    let orig_chars: Vec<char> = ascii_word.chars().collect();
    let cand_chars: Vec<char> = candidate_word.chars().collect();
    if orig_chars.is_empty() || orig_chars.len() != cand_chars.len() {
        return 0.0;
    }
    let lower_in: Vec<char> = orig_chars
        .iter()
        .copied()
        .map(feature_lower_char_inner)
        .collect();
    let first_vowel = first_vowel_position_inner(&lower_in);
    let mut total = 0.0f32;
    let mut prev_state = 0usize;

    for (pos, (&orig, &cand_surf)) in orig_chars.iter().zip(cand_chars.iter()).enumerate() {
        let cand_lower = match cand_surf {
            'I' => 'ı',
            'İ' => 'i',
            other => feature_lower_char_inner(other),
        };
        let next_state = char_harmony_state_inner(prev_state, cand_lower);
        if pos > first_vowel {
            total += model.char_transition(prev_state, next_state);
        }
        if is_ascii_ambiguous_char(orig) {
            for_each_char_feature(&lower_in, pos, cand_lower, |h| {
                total += model.char_weight(h);
            });
        }
        prev_state = next_state;
    }

    total
}

#[derive(Clone)]
struct CharBeam {
    score: f32,
    edits: u16,
    text: String,
}

#[inline]
fn cmp_beam(a: &CharBeam, b: &CharBeam) -> Ordering {
    b.score
        .total_cmp(&a.score)
        .then_with(|| a.edits.cmp(&b.edits))
        .then_with(|| a.text.cmp(&b.text))
}

/// Decodes up to `top_k` Turkish diacritic candidates for an out-of-vocabulary word using `model`'s
/// `S2` 8-state char-harmony Beam-Viterbi decoder, preserving original character casing.
///
/// Words with no ASCII-ambiguous Turkish letters (`c, g, i, o, s, u`, any case) bypass Viterbi in
/// `O(1)` and return `vec![(ascii_word.to_owned(), 0.0)]`.
pub fn decode_oov_harmony(
    model: &NormalizationModel,
    ascii_word: &str,
    top_k: usize,
) -> Vec<(String, f32)> {
    if top_k == 0 || ascii_word.is_empty() {
        return Vec::new();
    }
    if !has_ascii_ambiguous_letter(ascii_word) {
        return vec![(ascii_word.to_owned(), 0.0)];
    }

    let orig_chars: Vec<char> = ascii_word.chars().collect();
    if orig_chars.len() > MAX_OOV_WORD_CHARS {
        return vec![(ascii_word.to_owned(), 0.0)];
    }
    let lower_in: Vec<char> = orig_chars
        .iter()
        .copied()
        .map(feature_lower_char_inner)
        .collect();
    let first_vowel = first_vowel_position_inner(&lower_in);
    let per_state_beam = top_k.clamp(4, 12);

    let mut cur_states: [Vec<CharBeam>; CHAR_HARMONY_STATES] = std::array::from_fn(|_| Vec::new());
    let mut next_states: [Vec<CharBeam>; CHAR_HARMONY_STATES] = std::array::from_fn(|_| Vec::new());

    // Position 0: initialize directly without prior transition.
    let (opt_count0, opts0) = char_options(orig_chars[0], lower_in[0]);
    let ambig0 = opt_count0 > 1;
    for &(surf_ch, lower_cand) in &opts0[..opt_count0] {
        let mut emit_score = 0.0f32;
        if ambig0 {
            for_each_char_feature(&lower_in, 0, lower_cand, |h| {
                emit_score += model.char_weight(h);
            });
        }
        let state = char_harmony_state_inner(0, lower_cand);
        let mut text = String::with_capacity(ascii_word.len() + 8);
        text.push(surf_ch);
        cur_states[state].push(CharBeam {
            score: emit_score,
            edits: u16::from(surf_ch != orig_chars[0]),
            text,
        });
    }

    for pos in 1..orig_chars.len() {
        for slot in &mut next_states {
            slot.clear();
        }
        let orig_ch = orig_chars[pos];
        let (opt_count, opts) = char_options(orig_ch, lower_in[pos]);
        let ambig = opt_count > 1;

        let mut emit_scores = [0.0f32; 2];
        if ambig {
            for (idx, &(_, lower_cand)) in opts[..opt_count].iter().enumerate() {
                let mut s = 0.0f32;
                for_each_char_feature(&lower_in, pos, lower_cand, |h| {
                    s += model.char_weight(h);
                });
                emit_scores[idx] = s;
            }
        }

        for (prev_state, hyps) in cur_states.iter().enumerate() {
            if hyps.is_empty() {
                continue;
            }
            for (opt_idx, &(surf_ch, lower_cand)) in opts[..opt_count].iter().enumerate() {
                let next_state = char_harmony_state_inner(prev_state, lower_cand);
                let trans = if pos > first_vowel {
                    model.char_transition(prev_state, next_state)
                } else {
                    0.0
                };
                let delta = trans + emit_scores[opt_idx];
                let edit_inc = u16::from(surf_ch != orig_ch);

                for hyp in hyps {
                    let mut text = String::with_capacity(hyp.text.len() + surf_ch.len_utf8());
                    text.push_str(&hyp.text);
                    text.push(surf_ch);
                    next_states[next_state].push(CharBeam {
                        score: hyp.score + delta,
                        edits: hyp.edits + edit_inc,
                        text,
                    });
                }
            }
        }

        for slot in &mut next_states {
            if slot.len() > per_state_beam {
                slot.sort_by(cmp_beam);
                slot.truncate(per_state_beam);
            }
        }
        std::mem::swap(&mut cur_states, &mut next_states);
    }

    let mut all: Vec<CharBeam> = cur_states.into_iter().flatten().collect();
    all.sort_by(cmp_beam);

    let mut out = Vec::with_capacity(top_k);
    for beam in all {
        if out.iter().any(|(existing, _)| *existing == beam.text) {
            continue;
        }
        out.push((beam.text, beam.score));
        if out.len() >= top_k {
            break;
        }
    }
    out
}
