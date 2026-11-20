//! Monotonic 1,320-bucket Turkish 2-character prefix index and zero-allocation ASCII-folded
//! comparison helpers for `KKL1` tables `G` and `A`.

use std::cmp::Ordering;

/// Number of second-character rank classes (`0` = 1-char string, `1..=40` = monotonic Unicode).
const R2: usize = 41;

/// Total monotonic 2-char prefix buckets: `32` exact Turkish singleton letters × `41` + `8` gaps.
pub const NUM_PREFIX2_BUCKETS: usize = 1_320;

/// Monotonic rank for the 2nd character of a string (`1..=40`; `0` means no 2nd character).
#[inline]
fn rank2(c: char) -> usize {
    let o = c as u32;
    if o < b'a' as u32 {
        1
    } else if o <= b'z' as u32 {
        (o - b'a' as u32) as usize + 2 // 2..=27
    } else if o < 0x00E7 {
        28
    } else if o == 0x00E7 {
        29 // 'ç'
    } else if o < 0x00F6 {
        30
    } else if o == 0x00F6 {
        31 // 'ö'
    } else if o < 0x00FC {
        32
    } else if o == 0x00FC {
        33 // 'ü'
    } else if o < 0x011F {
        34
    } else if o == 0x011F {
        35 // 'ğ'
    } else if o < 0x0131 {
        36
    } else if o == 0x0131 {
        37 // 'ı'
    } else if o < 0x015F {
        38
    } else if o == 0x015F {
        39 // 'ş'
    } else {
        40
    }
}

/// Deterministic, strictly order-preserving bucket index in `0..1320` for any non-empty UTF-8
/// string. For all non-empty `x <= y` in UTF-8 byte order, `prefix2_bucket(x) <= prefix2_bucket(y)`.
#[inline]
pub fn prefix2_bucket(s: &str) -> usize {
    let mut chars = s.chars();
    let Some(c0) = chars.next() else {
        return 0;
    };
    let r2 = chars.next().map_or(0, rank2);
    let o = c0 as u32;
    if o < b'a' as u32 {
        0
    } else if o <= b'z' as u32 {
        1 + (o - b'a' as u32) as usize * R2 + r2
    } else if o < 0x00E7 {
        1_067
    } else if o == 0x00E7 {
        1_068 + r2
    } else if o < 0x00F6 {
        1_109
    } else if o == 0x00F6 {
        1_110 + r2
    } else if o < 0x00FC {
        1_151
    } else if o == 0x00FC {
        1_152 + r2
    } else if o < 0x011F {
        1_193
    } else if o == 0x011F {
        1_194 + r2
    } else if o < 0x0131 {
        1_235
    } else if o == 0x0131 {
        1_236 + r2
    } else if o < 0x015F {
        1_277
    } else if o == 0x015F {
        1_278 + r2
    } else {
        1_319
    }
}

/// Folds a single lowercase Turkish or circumflex letter to its ASCII equivalent.
#[inline]
pub fn ascii_char(c: char) -> char {
    match c {
        'ç' => 'c',
        'ğ' => 'g',
        'ı' | 'î' => 'i',
        'ö' => 'o',
        'ş' => 's',
        'ü' | 'û' => 'u',
        'â' => 'a',
        c => c,
    }
}

/// Zero-allocation lexicographic comparison of `ascii_fold(tr_str)` against `ascii_query`.
#[inline]
pub fn cmp_ascii_folded(tr_str: &str, ascii_query: &str) -> Ordering {
    let mut tr_it = tr_str.chars().map(ascii_char);
    let mut q_it = ascii_query.chars();
    loop {
        match (tr_it.next(), q_it.next()) {
            (Some(a), Some(b)) => match a.cmp(&b) {
                Ordering::Equal => {}
                ord => return ord,
            },
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
        }
    }
}

/// Returns `true` iff `ascii_fold(tr_str)` starts with `ascii_prefix` (zero allocations).
#[inline]
pub fn starts_with_ascii_folded(tr_str: &str, ascii_prefix: &str) -> bool {
    let mut tr_it = tr_str.chars().map(ascii_char);
    for qc in ascii_prefix.chars() {
        if tr_it.next() != Some(qc) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix2_bucket_is_strictly_monotonic() {
        let mut samples = vec![
            ".", "/", "0", "9", "a", "ab", "aç", "ağ", "aı", "aö", "aş", "aü", "az", "b", "z",
            "zz", "{", "ç", "ça", "çö", "çü", "é", "ö", "öğ", "ü", "üç", "ğ", "ı", "ış", "ş", "şi",
            "ž",
        ];
        samples.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        let mut prev = 0usize;
        for s in samples {
            let b = prefix2_bucket(s);
            assert!(b < NUM_PREFIX2_BUCKETS, "out of range for {s:?}: {b}");
            assert!(b >= prev, "non-monotonic for {s:?}: {b} < {prev}");
            prev = b;
        }
    }

    #[test]
    fn ascii_folded_comparisons_match_materialized() {
        for (tr, q) in [
            ("gönl", "gonl"),
            ("ışık", "isik"),
            ("çorum", "corum"),
            ("şirket", "sirket"),
            ("ağaç", "agac"),
            ("ağaç", "agb"),
            ("gönl", "gon"),
        ] {
            let folded: String = tr.chars().map(ascii_char).collect();
            assert_eq!(cmp_ascii_folded(tr, q), folded.as_str().cmp(q));
            assert_eq!(starts_with_ascii_folded(tr, q), folded.starts_with(q));
        }
    }
}
