//! `KKN1` versioned zero-copy normalization model encoder and full validating verifier.
//!
//! Implements `docs/specs/binary-formats.md` §5 and §6 byte-for-byte for `norm.kkn1`
//! (`S0..S7`) with zero external runtime dependencies and `#![forbid(unsafe_code)]`.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use crate::CompilerError;
use crate::hash::{crc32_update, fnv1a_64};
use crate::io_util::{pad_to_align, read_f32_le, read_u16_le, read_u32_le, read_u64_le};

pub const KKN1_MAGIC: [u8; 4] = *b"KKN1";
pub const KKN1_VERSION: u16 = 1;
pub const KKN1_HEADER_LEN: usize = 256;
pub const KKN1_SECTION_SLOTS: usize = 12;
pub const KKN1_ACTIVE_SECTIONS: usize = 8;

/// Header flag bit 0: set when the artifact was built from deterministic bootstrap fixtures.
pub const FLAG_BOOTSTRAP: u16 = 0x0001;
pub const FLAG_KNOWN_MASK: u16 = FLAG_BOOTSTRAP;

pub const SEC_UNIGRAM: usize = 0;
pub const SEC_BIGRAM: usize = 1;
pub const SEC_CHAR_HARMONY: usize = 2;
pub const SEC_FOREIGN_BRAND: usize = 3;
pub const SEC_DEASC_PERCEPTRON: usize = 4;
pub const SEC_CONSONANT_SKELETON: usize = 5;
pub const SEC_SPLIT_MERGE: usize = 6;
pub const SEC_NORM_PERCEPTRON: usize = 7;

/// Maximum target words stored per consonant skeleton in S5.
pub const MAX_SKELETON_TARGETS: usize = 4;

/// Number of states in the S2 char-harmony transition matrix (`8 × 8 = 64`).
pub const CHAR_HARMONY_STATES: usize = 8;
pub const CHAR_TRANSITION_COUNT: usize = CHAR_HARMONY_STATES * CHAR_HARMONY_STATES;

/// Canonical initial v1 schema hash for S2 char-harmony features.
pub const CHAR_SCHEMA_HASH: u64 =
    fnv1a_64(b"kokek:kkn1:char-harmony:v1|states=8|trans=64|hash=fnv1a64|quant=i16");
/// Canonical v2 schema hash for S4 deasciifier perceptron features (`DEASC_DENSE_DIM = 23`).
pub const DEASC_SCHEMA_HASH: u64 = fnv1a_64(
    b"kokek:kkn1:deasc-perceptron:v2|dim=23|root_uni=1|secim=1|hash=fnv1a64|quant=i16+f32dense",
);
/// Canonical v2 schema hash for S7 span-lattice normalizer features (`NORM_DENSE_DIM = 28`).
pub const NORM_SCHEMA_HASH: u64 =
    fnv1a_64(b"kokek:kkn1:norm-lattice:v2|dim=28|s4_sync=1|hash=fnv1a64|quant=i16+f32dense");

// `CasingRole` flag bits (matching `kokek_norm::kkn1::CasingRole`).
pub const CASING_FLAG_FOREIGN_KEEP: u16 = 1 << 12;
pub const CASING_FLAG_APOSTROPHE_PROPER: u16 = 1 << 13;
pub const CASING_FLAG_STOPWORD: u16 = 1 << 14;
pub const CASING_FLAG_ASCII_CLEAN: u16 = 1 << 15;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Deterministic bijective 64-bit avalanche mixer (MurmurHash3 `fmix64`).
#[inline]
pub const fn mix64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    x
}

#[inline]
const fn fnv1a_update(mut h: u64, bytes: &[u8]) -> u64 {
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(FNV_PRIME);
        i += 1;
    }
    h
}

/// Canonical 64-bit hash for S0 unigram keys.
#[inline]
pub const fn hash_unigram(lower_word: &str) -> u64 {
    let h = fnv1a_update(FNV_OFFSET, b"KNU1\0");
    mix64(fnv1a_update(h, lower_word.as_bytes()))
}

/// Canonical 64-bit hash for S1 bigram keys `(prev_lower, curr_lower)`.
#[inline]
pub const fn hash_bigram(prev_lower: &str, curr_lower: &str) -> u64 {
    let h = fnv1a_update(FNV_OFFSET, b"KNB1\0");
    let h = fnv1a_update(h, prev_lower.as_bytes());
    let h = fnv1a_update(h, b"\0");
    mix64(fnv1a_update(h, curr_lower.as_bytes()))
}

/// Canonical 64-bit hash for S5 consonant-skeleton keys.
#[inline]
pub const fn hash_skeleton(skeleton_ascii: &str) -> u64 {
    let h = fnv1a_update(FNV_OFFSET, b"KNS1\0");
    mix64(fnv1a_update(h, skeleton_ascii.as_bytes()))
}

/// Parsed 256-byte `KKN1` header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kkn1Header {
    pub version: u16,
    pub flags: u16,
    pub crc32: u32,
    pub total_bytes: u32,
    pub char_schema_hash: u64,
    pub deasc_schema_hash: u64,
    pub norm_schema_hash: u64,
    pub uni_logp_min: f32,
    pub uni_logp_max: f32,
    pub bi_scale: f32,
    pub bi_missing_penalty: f32,
    pub char_scale: f32,
    pub deasc_scale: f32,
    pub norm_scale: f32,
    pub unigram_count: u32,
    pub bigram_count: u32,
    pub char_weight_count: u32,
    pub foreign_keep_count: u32,
    pub brand_count: u32,
    pub deasc_dense_count: u32,
    pub deasc_sparse_count: u32,
    pub skeleton_count: u32,
    pub skeleton_target_count: u32,
    pub split_count: u32,
    pub merge_count: u32,
    pub norm_dense_count: u32,
    pub norm_sparse_count: u32,
    pub section_count: u32,
    pub sections: [(u32, u32); KKN1_SECTION_SLOTS],
}

/// Single unigram record for `KKN1` Section S0.
#[derive(Clone, Debug, PartialEq)]
pub struct UnigramInput {
    pub word: String,
    pub logp: f32,
    pub casing_role: u16,
}

/// Single bigram lift record for `KKN1` Section S1.
#[derive(Clone, Debug, PartialEq)]
pub struct BigramInput {
    pub prev: String,
    pub curr: String,
    pub lift: f32,
}

/// Complete deterministic build specification for a `KKN1` normalization artifact.
#[derive(Clone, Debug, PartialEq)]
pub struct Kkn1BuildInput {
    pub flags: u16,
    pub char_schema_hash: u64,
    pub deasc_schema_hash: u64,
    pub norm_schema_hash: u64,
    pub uni_logp_min: f32,
    pub uni_logp_max: f32,
    pub bi_missing_penalty: f32,
    pub unigrams: Vec<UnigramInput>,
    pub bigrams: Vec<BigramInput>,
    pub char_transitions: [f32; CHAR_TRANSITION_COUNT],
    pub char_weights: Vec<(u64, f32)>,
    pub foreign_keep: Vec<String>,
    pub brands: Vec<(String, String)>,
    pub deasc_dense: Vec<f32>,
    pub deasc_sparse: Vec<(u64, f32)>,
    pub consonant_skeletons: Vec<(String, Vec<String>)>,
    pub splits: Vec<(String, String)>,
    pub merges: Vec<(String, String, String)>,
    pub norm_dense: Vec<f32>,
    pub norm_sparse: Vec<(u64, f32)>,
}

impl Default for Kkn1BuildInput {
    fn default() -> Self {
        Self {
            flags: 0,
            char_schema_hash: CHAR_SCHEMA_HASH,
            deasc_schema_hash: DEASC_SCHEMA_HASH,
            norm_schema_hash: NORM_SCHEMA_HASH,
            uni_logp_min: -12.0,
            uni_logp_max: 0.0,
            bi_missing_penalty: -1.5,
            unigrams: Vec::new(),
            bigrams: Vec::new(),
            char_transitions: [0.0; CHAR_TRANSITION_COUNT],
            char_weights: Vec::new(),
            foreign_keep: Vec::new(),
            brands: Vec::new(),
            deasc_dense: Vec::new(),
            deasc_sparse: Vec::new(),
            consonant_skeletons: Vec::new(),
            splits: Vec::new(),
            merges: Vec::new(),
            norm_dense: Vec::new(),
            norm_sparse: Vec::new(),
        }
    }
}

#[inline]
fn quantize_i16(w: f32, scale: f32) -> i16 {
    let q = (f64::from(w) / f64::from(scale)).round();
    q.clamp(-32767.0, 32767.0) as i16
}

fn compute_i16_scale(weights: impl Iterator<Item = f32>) -> Result<f32, CompilerError> {
    let mut max_abs = 0.0f32;
    for w in weights {
        if !w.is_finite() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "non-finite weight in quantized section",
            });
        }
        let a = w.abs();
        if a > max_abs {
            max_abs = a;
        }
    }
    let scale = if max_abs == 0.0 {
        1.0f32
    } else {
        (f64::from(max_abs) / 32767.0) as f32
    };
    if !scale.is_finite() || scale <= 0.0 {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "computed quantization scale is non-finite or non-positive",
        });
    }
    Ok(scale)
}

#[inline]
fn initial_radix_bits(n: usize) -> u8 {
    if n == 0 {
        0
    } else if n <= 128 {
        6
    } else if n <= 512 {
        8
    } else if n <= 2_048 {
        10
    } else if n <= 8_192 {
        12
    } else if n <= 32_768 {
        14
    } else {
        16
    }
}

#[inline]
fn next_radix_bits(bits: u8) -> Option<u8> {
    if bits >= 16 {
        None
    } else if bits < 6 {
        Some(6)
    } else {
        Some((bits + 2).min(16))
    }
}

#[inline]
fn radix_bucket(h: u64, radix_bits: u8) -> usize {
    if radix_bits == 0 {
        0
    } else {
        (h >> (64 - u32::from(radix_bits))) as usize
    }
}

/// Encodes a 2-level Radix-`B` prefix-elided sorted bucket table into `out` (multiple of 8 bytes).
///
/// Each entry packs `tag_hi | payload` into a single little-endian `u64`, where
/// `tag_hi = (h << radix_bits) & !payload_mask`.
fn encode_radix_table(
    items: &[(u64, u32)],
    payload_mask: u64,
    out: &mut Vec<u8>,
) -> Result<(), CompilerError> {
    let entry_count = u32::try_from(items.len()).map_err(|_| CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "radix table entry_count exceeds u32::MAX",
    })?;
    let tag_mask = !payload_mask;
    let mut radix_bits = initial_radix_bits(items.len());

    loop {
        let sb_shift: u8 = if radix_bits >= 6 { 6 } else { radix_bits };
        let num_buckets = 1usize << radix_bits;
        let sb_span = 1usize << sb_shift;
        let num_sb = num_buckets >> sb_shift;

        let mut buckets: Vec<Vec<(u64, u32)>> = vec![Vec::new(); num_buckets];
        for &(h, payload) in items {
            if u64::from(payload) > payload_mask {
                return Err(CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "radix payload exceeds payload bit mask",
                });
            }
            let b = radix_bucket(h, radix_bits);
            let tag_hi = (h << radix_bits) & tag_mask;
            buckets[b].push((tag_hi, payload));
        }

        let mut collision = false;
        let mut bucket_offsets = Vec::with_capacity(num_buckets + 1);
        bucket_offsets.push(0u32);
        let mut flat_entries = Vec::with_capacity(items.len());

        for bucket in &mut buckets {
            bucket.sort_unstable_by_key(|&(tag_hi, _)| tag_hi);
            for win in bucket.windows(2) {
                if win[0].0 == win[1].0 {
                    collision = true;
                    break;
                }
            }
            if collision {
                break;
            }
            for &(tag_hi, payload) in bucket.iter() {
                flat_entries.push(tag_hi | u64::from(payload));
            }
            let off =
                u32::try_from(flat_entries.len()).map_err(|_| CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "radix bucket offset exceeds u32::MAX",
                })?;
            bucket_offsets.push(off);
        }

        let mut rel_overflow = false;
        if !collision {
            'sb_check: for sb in 0..num_sb {
                let base = bucket_offsets[sb * sb_span];
                for j in 0..sb_span {
                    let delta = bucket_offsets[sb * sb_span + j] - base;
                    if u16::try_from(delta).is_err() {
                        rel_overflow = true;
                        break 'sb_check;
                    }
                }
            }
        }

        if collision || rel_overflow {
            if let Some(next_bits) = next_radix_bits(radix_bits) {
                radix_bits = next_bits;
                continue;
            }
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: if collision {
                    "radix key tag collision at maximum radix_bits=16"
                } else {
                    "radix superblock rel_offset overflow at radix_bits=16"
                },
            });
        }

        // Write 16-byte sub-header.
        let start_len = out.len();
        out.extend_from_slice(&entry_count.to_le_bytes());
        out.push(radix_bits);
        out.push(sb_shift);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u64.to_le_bytes());

        // Write superblocks: [u32; num_sb + 1] + pad to 8B.
        for sb in 0..num_sb {
            out.extend_from_slice(&bucket_offsets[sb * sb_span].to_le_bytes());
        }
        out.extend_from_slice(&bucket_offsets[num_buckets].to_le_bytes());
        pad_to_align(out, 8);

        // Write rel_offsets: [u16; num_buckets] + pad to 8B.
        for sb in 0..num_sb {
            let base = bucket_offsets[sb * sb_span];
            for j in 0..sb_span {
                let delta = (bucket_offsets[sb * sb_span + j] - base) as u16;
                out.extend_from_slice(&delta.to_le_bytes());
            }
        }
        pad_to_align(out, 8);

        // Write entries: [u64; N].
        for &e in &flat_entries {
            out.extend_from_slice(&e.to_le_bytes());
        }
        debug_assert!((out.len() - start_len).is_multiple_of(8));
        return Ok(());
    }
}

fn encode_s0(input: &Kkn1BuildInput) -> Result<Vec<u8>, CompilerError> {
    let mut sorted: Vec<&UnigramInput> = input.unigrams.iter().collect();
    sorted.sort_unstable_by(|a, b| a.word.cmp(&b.word));
    for win in sorted.windows(2) {
        if win[0].word == win[1].word {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "duplicate word in S0 unigrams",
            });
        }
    }
    let min_lp = input.uni_logp_min;
    let max_lp = input.uni_logp_max;
    let span = f64::from(max_lp) - f64::from(min_lp);

    let mut items = Vec::with_capacity(sorted.len());
    for u in sorted {
        if !u.logp.is_finite() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "non-finite logp in S0 unigrams",
            });
        }
        let logp_u8: u8 = if span <= 0.0 {
            0
        } else {
            (((f64::from(u.logp) - f64::from(min_lp)) / span) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        let payload = (u32::from(logp_u8) << 16) | u32::from(u.casing_role);
        items.push((hash_unigram(&u.word), payload));
    }

    let mut out = Vec::new();
    encode_radix_table(&items, 0x00FF_FFFF, &mut out)?;
    Ok(out)
}

fn encode_s1(input: &Kkn1BuildInput) -> Result<(Vec<u8>, f32), CompilerError> {
    let mut sorted: Vec<&BigramInput> = input.bigrams.iter().collect();
    sorted.sort_unstable_by(|a, b| a.prev.cmp(&b.prev).then_with(|| a.curr.cmp(&b.curr)));
    for win in sorted.windows(2) {
        if win[0].prev == win[1].prev && win[0].curr == win[1].curr {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "duplicate (prev, curr) pair in S1 bigrams",
            });
        }
    }
    let bi_scale = compute_i16_scale(sorted.iter().map(|b| b.lift))?;
    let mut items = Vec::with_capacity(sorted.len());
    for b in sorted {
        let q = quantize_i16(b.lift, bi_scale);
        items.push((hash_bigram(&b.prev, &b.curr), u32::from(q as u16)));
    }
    let mut out = Vec::new();
    encode_radix_table(&items, 0xFFFF, &mut out)?;
    Ok((out, bi_scale))
}

fn encode_sparse_weights(
    weights: &[(u64, f32)],
    dup_detail: &'static str,
) -> Result<(Vec<u8>, f32), CompilerError> {
    let mut sorted: Vec<(u64, f32)> = weights.to_vec();
    sorted.sort_unstable_by_key(|&(k, _)| k);
    for win in sorted.windows(2) {
        if win[0].0 == win[1].0 {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: dup_detail,
            });
        }
    }
    let scale = compute_i16_scale(sorted.iter().map(|&(_, w)| w))?;
    let mut items = Vec::with_capacity(sorted.len());
    for (k, w) in sorted {
        let q = quantize_i16(w, scale);
        items.push((mix64(k), u32::from(q as u16)));
    }
    let mut out = Vec::new();
    encode_radix_table(&items, 0xFFFF, &mut out)?;
    Ok((out, scale))
}

fn encode_s2(input: &Kkn1BuildInput) -> Result<(Vec<u8>, f32), CompilerError> {
    for &t in &input.char_transitions {
        if !t.is_finite() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "non-finite transition in S2 char_transitions",
            });
        }
    }
    let (radix_bytes, char_scale) = encode_sparse_weights(
        &input.char_weights,
        "duplicate feat_hash in S2 char_weights",
    )?;
    let mut out = Vec::with_capacity(CHAR_TRANSITION_COUNT * 4 + radix_bytes.len());
    for &t in &input.char_transitions {
        out.extend_from_slice(&t.to_le_bytes());
    }
    out.extend_from_slice(&radix_bytes);
    pad_to_align(&mut out, 8);
    Ok((out, char_scale))
}

fn encode_s3(input: &Kkn1BuildInput) -> Result<Vec<u8>, CompilerError> {
    let mut foreign: Vec<&str> = input.foreign_keep.iter().map(String::as_str).collect();
    foreign.sort_unstable();
    for &w in &foreign {
        if w.is_empty() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "empty string in S3 foreign_keep",
            });
        }
    }
    for win in foreign.windows(2) {
        if win[0] == win[1] {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "duplicate word in S3 foreign_keep",
            });
        }
    }

    let mut brands: Vec<(&str, &str)> = input
        .brands
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    brands.sort_unstable_by(|a, b| a.0.cmp(b.0));
    for &(k, v) in &brands {
        if k.is_empty() || v.is_empty() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "empty key or value in S3 brands",
            });
        }
    }
    for win in brands.windows(2) {
        if win[0].0 == win[1].0 {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "duplicate key in S3 brands",
            });
        }
    }

    let foreign_count = u32::try_from(foreign.len()).map_err(|_| CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "S3 foreign_count exceeds u32::MAX",
    })?;
    let brand_count = u32::try_from(brands.len()).map_err(|_| CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "S3 brand_count exceeds u32::MAX",
    })?;

    let mut foreign_pool = Vec::new();
    let mut foreign_offs = Vec::with_capacity(foreign.len() + 1);
    foreign_offs.push(0u32);
    for w in foreign {
        foreign_pool.extend_from_slice(w.as_bytes());
        let off = u32::try_from(foreign_pool.len()).map_err(|_| CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S3 foreign_pool exceeds u32::MAX",
        })?;
        foreign_offs.push(off);
    }

    let mut brand_key_pool = Vec::new();
    let mut brand_key_offs = Vec::with_capacity(brands.len() + 1);
    brand_key_offs.push(0u32);
    let mut brand_val_pool = Vec::new();
    let mut brand_val_offs = Vec::with_capacity(brands.len() + 1);
    brand_val_offs.push(0u32);
    for (k, v) in brands {
        brand_key_pool.extend_from_slice(k.as_bytes());
        let koff =
            u32::try_from(brand_key_pool.len()).map_err(|_| CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S3 brand_key_pool exceeds u32::MAX",
            })?;
        brand_key_offs.push(koff);

        brand_val_pool.extend_from_slice(v.as_bytes());
        let voff =
            u32::try_from(brand_val_pool.len()).map_err(|_| CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S3 brand_val_pool exceeds u32::MAX",
            })?;
        brand_val_offs.push(voff);
    }

    let mut out = Vec::new();
    // 24-byte sub-header.
    out.extend_from_slice(&foreign_count.to_le_bytes());
    out.extend_from_slice(&brand_count.to_le_bytes());
    out.extend_from_slice(&(foreign_pool.len() as u32).to_le_bytes());
    out.extend_from_slice(&(brand_key_pool.len() as u32).to_le_bytes());
    out.extend_from_slice(&(brand_val_pool.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    for &o in &foreign_offs {
        out.extend_from_slice(&o.to_le_bytes());
    }
    for &o in &brand_key_offs {
        out.extend_from_slice(&o.to_le_bytes());
    }
    for &o in &brand_val_offs {
        out.extend_from_slice(&o.to_le_bytes());
    }
    out.extend_from_slice(&foreign_pool);
    out.extend_from_slice(&brand_key_pool);
    out.extend_from_slice(&brand_val_pool);
    pad_to_align(&mut out, 8);
    Ok(out)
}

fn encode_dense_plus_sparse(
    dense: &[f32],
    sparse: &[(u64, f32)],
    dense_detail: &'static str,
    dup_detail: &'static str,
) -> Result<(Vec<u8>, f32), CompilerError> {
    let dense_count = u32::try_from(dense.len()).map_err(|_| CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "dense_count exceeds u32::MAX",
    })?;
    for &w in dense {
        if !w.is_finite() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: dense_detail,
            });
        }
    }
    let (radix_bytes, scale) = encode_sparse_weights(sparse, dup_detail)?;
    let mut out = Vec::with_capacity(8 + dense.len() * 4 + 4 + radix_bytes.len());
    out.extend_from_slice(&dense_count.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for &w in dense {
        out.extend_from_slice(&w.to_le_bytes());
    }
    pad_to_align(&mut out, 8);
    out.extend_from_slice(&radix_bytes);
    pad_to_align(&mut out, 8);
    Ok((out, scale))
}

fn encode_s5(input: &Kkn1BuildInput) -> Result<(Vec<u8>, u32), CompilerError> {
    let mut seen_skel = BTreeSet::new();
    let mut keyed: Vec<(u64, &str, &[String])> =
        Vec::with_capacity(input.consonant_skeletons.len());
    for (skel, targets) in &input.consonant_skeletons {
        if skel.is_empty() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "empty skeleton key in S5",
            });
        }
        if !seen_skel.insert(skel.as_str()) {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "duplicate skeleton key in S5",
            });
        }
        if targets.is_empty() || targets.len() > MAX_SKELETON_TARGETS {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S5 skeleton must have 1..=4 targets",
            });
        }
        for t in targets {
            if t.is_empty() {
                return Err(CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "empty target word in S5",
                });
            }
        }
        keyed.push((hash_skeleton(skel), skel.as_str(), targets.as_slice()));
    }

    keyed.sort_unstable_by_key(|&(h, _, _)| h);
    for win in keyed.windows(2) {
        if win[0].0 == win[1].0 {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "64-bit hash collision in S5 consonant skeletons",
            });
        }
    }

    let skeleton_count = u32::try_from(keyed.len()).map_err(|_| CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "S5 skeleton_count exceeds u32::MAX",
    })?;
    let mut target_starts = Vec::with_capacity(keyed.len() + 1);
    target_starts.push(0u32);
    let mut target_str_offs = Vec::new();
    target_str_offs.push(0u32);
    let mut pool = Vec::new();
    let mut total_targets = 0usize;

    for &(_, _, targets) in &keyed {
        for t in targets {
            pool.extend_from_slice(t.as_bytes());
            let off = u32::try_from(pool.len()).map_err(|_| CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S5 string pool exceeds u32::MAX",
            })?;
            target_str_offs.push(off);
            total_targets += 1;
        }
        let ts = u32::try_from(total_targets).map_err(|_| CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S5 target_count exceeds u32::MAX",
        })?;
        target_starts.push(ts);
    }

    let target_count = total_targets as u32;
    let pool_len = pool.len() as u32;

    let mut out = Vec::new();
    // 16-byte sub-header.
    out.extend_from_slice(&skeleton_count.to_le_bytes());
    out.extend_from_slice(&target_count.to_le_bytes());
    out.extend_from_slice(&pool_len.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    for &(h, _, _) in &keyed {
        out.extend_from_slice(&h.to_le_bytes());
    }
    for &ts in &target_starts {
        out.extend_from_slice(&ts.to_le_bytes());
    }
    for &so in &target_str_offs {
        out.extend_from_slice(&so.to_le_bytes());
    }
    out.extend_from_slice(&pool);
    pad_to_align(&mut out, 8);
    Ok((out, target_count))
}

fn encode_s6(input: &Kkn1BuildInput) -> Result<Vec<u8>, CompilerError> {
    let mut splits: Vec<(&str, &str)> = input
        .splits
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    splits.sort_unstable_by(|a, b| a.0.cmp(b.0));
    for &(k, v) in &splits {
        if k.is_empty() || v.is_empty() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "empty key or value in S6 splits",
            });
        }
    }
    for win in splits.windows(2) {
        if win[0].0 == win[1].0 {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "duplicate key in S6 splits",
            });
        }
    }

    let mut merges: Vec<(Vec<u8>, &str)> = Vec::with_capacity(input.merges.len());
    for (left, right, merged) in &input.merges {
        if left.is_empty() || right.is_empty() || merged.is_empty() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "empty left/right/merged string in S6 merges",
            });
        }
        if left.as_bytes().contains(&0) || right.as_bytes().contains(&0) {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "NUL byte disallowed in S6 merge key",
            });
        }
        let mut key = Vec::with_capacity(left.len() + 1 + right.len());
        key.extend_from_slice(left.as_bytes());
        key.push(0);
        key.extend_from_slice(right.as_bytes());
        merges.push((key, merged.as_str()));
    }
    merges.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    for win in merges.windows(2) {
        if win[0].0 == win[1].0 {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "duplicate (left, right) key in S6 merges",
            });
        }
    }

    let split_count = u32::try_from(splits.len()).map_err(|_| CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "S6 split_count exceeds u32::MAX",
    })?;
    let merge_count = u32::try_from(merges.len()).map_err(|_| CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "S6 merge_count exceeds u32::MAX",
    })?;

    let mut split_key_pool = Vec::new();
    let mut split_key_offs = Vec::with_capacity(splits.len() + 1);
    split_key_offs.push(0u32);
    let mut split_val_pool = Vec::new();
    let mut split_val_offs = Vec::with_capacity(splits.len() + 1);
    split_val_offs.push(0u32);
    for (k, v) in splits {
        split_key_pool.extend_from_slice(k.as_bytes());
        let koff =
            u32::try_from(split_key_pool.len()).map_err(|_| CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S6 split_key_pool exceeds u32::MAX",
            })?;
        split_key_offs.push(koff);

        split_val_pool.extend_from_slice(v.as_bytes());
        let voff =
            u32::try_from(split_val_pool.len()).map_err(|_| CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S6 split_val_pool exceeds u32::MAX",
            })?;
        split_val_offs.push(voff);
    }

    let mut merge_key_pool = Vec::new();
    let mut merge_key_offs = Vec::with_capacity(merges.len() + 1);
    merge_key_offs.push(0u32);
    let mut merge_val_pool = Vec::new();
    let mut merge_val_offs = Vec::with_capacity(merges.len() + 1);
    merge_val_offs.push(0u32);
    for (k, v) in merges {
        merge_key_pool.extend_from_slice(&k);
        let koff =
            u32::try_from(merge_key_pool.len()).map_err(|_| CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S6 merge_key_pool exceeds u32::MAX",
            })?;
        merge_key_offs.push(koff);

        merge_val_pool.extend_from_slice(v.as_bytes());
        let voff =
            u32::try_from(merge_val_pool.len()).map_err(|_| CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S6 merge_val_pool exceeds u32::MAX",
            })?;
        merge_val_offs.push(voff);
    }

    let mut out = Vec::new();
    // 32-byte sub-header.
    out.extend_from_slice(&split_count.to_le_bytes());
    out.extend_from_slice(&merge_count.to_le_bytes());
    out.extend_from_slice(&(split_key_pool.len() as u32).to_le_bytes());
    out.extend_from_slice(&(split_val_pool.len() as u32).to_le_bytes());
    out.extend_from_slice(&(merge_key_pool.len() as u32).to_le_bytes());
    out.extend_from_slice(&(merge_val_pool.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());

    for &o in &split_key_offs {
        out.extend_from_slice(&o.to_le_bytes());
    }
    for &o in &split_val_offs {
        out.extend_from_slice(&o.to_le_bytes());
    }
    for &o in &merge_key_offs {
        out.extend_from_slice(&o.to_le_bytes());
    }
    for &o in &merge_val_offs {
        out.extend_from_slice(&o.to_le_bytes());
    }
    out.extend_from_slice(&split_key_pool);
    out.extend_from_slice(&split_val_pool);
    out.extend_from_slice(&merge_key_pool);
    out.extend_from_slice(&merge_val_pool);
    pad_to_align(&mut out, 8);
    Ok(out)
}

/// Builds a deterministic, 8-byte aligned, IEEE CRC-32 checksummed `KKN1` binary image.
pub fn build_kkn1_bytes(input: &Kkn1BuildInput) -> Result<Vec<u8>, CompilerError> {
    if (input.flags & !FLAG_KNOWN_MASK) != 0 {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "unknown KKN1 header flags",
        });
    }
    if !input.uni_logp_min.is_finite()
        || !input.uni_logp_max.is_finite()
        || input.uni_logp_max < input.uni_logp_min
        || !(input.uni_logp_max - input.uni_logp_min).is_finite()
    {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid unigram logp range (must be finite and max >= min)",
        });
    }
    if !input.bi_missing_penalty.is_finite() {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "bi_missing_penalty must be finite",
        });
    }

    let s0 = encode_s0(input)?;
    let (s1, bi_scale) = encode_s1(input)?;
    let (s2, char_scale) = encode_s2(input)?;
    let s3 = encode_s3(input)?;
    let (s4, deasc_scale) = encode_dense_plus_sparse(
        &input.deasc_dense,
        &input.deasc_sparse,
        "non-finite weight in S4 deasc_dense",
        "duplicate feat_hash in S4 deasc_sparse",
    )?;
    let (s5, skeleton_target_count) = encode_s5(input)?;
    let s6 = encode_s6(input)?;
    let (s7, norm_scale) = encode_dense_plus_sparse(
        &input.norm_dense,
        &input.norm_sparse,
        "non-finite weight in S7 norm_dense",
        "duplicate feat_hash in S7 norm_sparse",
    )?;

    let section_blobs = [&s0, &s1, &s2, &s3, &s4, &s5, &s6, &s7];
    let total_payload: usize = section_blobs.iter().map(|b| b.len()).sum();
    let mut buf = Vec::with_capacity(KKN1_HEADER_LEN + total_payload);
    buf.resize(KKN1_HEADER_LEN, 0);

    let mut sections = [(0u32, 0u32); KKN1_SECTION_SLOTS];
    for (idx, blob) in section_blobs.iter().enumerate() {
        pad_to_align(&mut buf, 8);
        let off = u32::try_from(buf.len()).map_err(|_| CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "section offset exceeds u32::MAX",
        })?;
        let len = u32::try_from(blob.len()).map_err(|_| CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "section length exceeds u32::MAX",
        })?;
        sections[idx] = (off, len);
        buf.extend_from_slice(blob);
    }
    pad_to_align(&mut buf, 8);

    let total_bytes = u32::try_from(buf.len()).map_err(|_| CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "total KKN1 length exceeds u32::MAX",
    })?;

    buf[0..4].copy_from_slice(&KKN1_MAGIC);
    buf[4..6].copy_from_slice(&KKN1_VERSION.to_le_bytes());
    buf[6..8].copy_from_slice(&input.flags.to_le_bytes());
    // bytes 8..12 reserved for CRC-32 written at end
    buf[12..16].copy_from_slice(&total_bytes.to_le_bytes());
    buf[16..24].copy_from_slice(&input.char_schema_hash.to_le_bytes());
    buf[24..32].copy_from_slice(&input.deasc_schema_hash.to_le_bytes());
    buf[32..40].copy_from_slice(&input.norm_schema_hash.to_le_bytes());
    buf[40..44].copy_from_slice(&input.uni_logp_min.to_le_bytes());
    buf[44..48].copy_from_slice(&input.uni_logp_max.to_le_bytes());
    buf[48..52].copy_from_slice(&bi_scale.to_le_bytes());
    buf[52..56].copy_from_slice(&input.bi_missing_penalty.to_le_bytes());
    buf[56..60].copy_from_slice(&char_scale.to_le_bytes());
    buf[60..64].copy_from_slice(&deasc_scale.to_le_bytes());
    buf[64..68].copy_from_slice(&norm_scale.to_le_bytes());
    buf[68..72].copy_from_slice(&(input.unigrams.len() as u32).to_le_bytes());
    buf[72..76].copy_from_slice(&(input.bigrams.len() as u32).to_le_bytes());
    buf[76..80].copy_from_slice(&(input.char_weights.len() as u32).to_le_bytes());
    buf[80..84].copy_from_slice(&(input.foreign_keep.len() as u32).to_le_bytes());
    buf[84..88].copy_from_slice(&(input.brands.len() as u32).to_le_bytes());
    buf[88..92].copy_from_slice(&(input.deasc_dense.len() as u32).to_le_bytes());
    buf[92..96].copy_from_slice(&(input.deasc_sparse.len() as u32).to_le_bytes());
    buf[96..100].copy_from_slice(&(input.consonant_skeletons.len() as u32).to_le_bytes());
    buf[100..104].copy_from_slice(&skeleton_target_count.to_le_bytes());
    buf[104..108].copy_from_slice(&(input.splits.len() as u32).to_le_bytes());
    buf[108..112].copy_from_slice(&(input.merges.len() as u32).to_le_bytes());
    buf[112..116].copy_from_slice(&(input.norm_dense.len() as u32).to_le_bytes());
    buf[116..120].copy_from_slice(&(input.norm_sparse.len() as u32).to_le_bytes());
    buf[120..124].copy_from_slice(&(KKN1_ACTIVE_SECTIONS as u32).to_le_bytes());
    // bytes 124..160 are zeroed reserved bytes
    for (i, &(off, len)) in sections.iter().enumerate() {
        let base = 160 + i * 8;
        buf[base..base + 4].copy_from_slice(&off.to_le_bytes());
        buf[base + 4..base + 8].copy_from_slice(&len.to_le_bytes());
    }

    let crc = crc32_update(crc32_update(0, &buf[0..8]), &buf[12..]);
    buf[8..12].copy_from_slice(&crc.to_le_bytes());

    Ok(buf)
}

fn validate_radix_section(
    sec: &[u8],
    expected_entries: u32,
    tag_mask: u64,
) -> Result<(), CompilerError> {
    if sec.len() < 16 {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "radix table shorter than 16-byte subheader",
        });
    }
    let entry_count = read_u32_le(sec, 0).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read radix entry_count",
    })?;
    if entry_count != expected_entries {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "radix entry_count disagrees with header",
        });
    }
    let radix_bits = sec[4];
    let sb_shift = sec[5];
    let expected_sb_shift = if radix_bits >= 6 { 6 } else { radix_bits };
    if radix_bits > 16 || sb_shift != expected_sb_shift {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid radix_bits or sb_shift",
        });
    }
    if sec[6..16].iter().any(|&b| b != 0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "non-zero reserved bytes in radix subheader",
        });
    }

    let num_buckets = 1usize << radix_bits;
    let sb_span = 1usize << sb_shift;
    let num_sb = num_buckets >> sb_shift;

    let sb_off = 16usize;
    let sb_bytes = (num_sb + 1)
        .checked_mul(4)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "superblocks size overflow",
        })?;
    let sb_end = sb_off
        .checked_add(sb_bytes)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "superblocks end overflow",
        })?;
    let rel_off = sb_end
        .checked_next_multiple_of(8)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "rel_off alignment overflow",
        })?;
    let rel_bytes = num_buckets
        .checked_mul(2)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "rel_offsets size overflow",
        })?;
    let rel_end = rel_off
        .checked_add(rel_bytes)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "rel_offsets end overflow",
        })?;
    let entries_off = rel_end
        .checked_next_multiple_of(8)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "entries_off alignment overflow",
        })?;
    let entries_bytes =
        (entry_count as usize)
            .checked_mul(8)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "entries size overflow",
            })?;
    let total_expected =
        entries_off
            .checked_add(entries_bytes)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "radix table length overflow",
            })?;

    if sec.len() != total_expected {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "radix table byte length mismatch",
        });
    }
    if sec[sb_end..rel_off].iter().any(|&b| b != 0)
        || sec[rel_end..entries_off].iter().any(|&b| b != 0)
    {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "non-zero padding in radix table",
        });
    }
    if read_u32_le(sec, sb_off) != Some(0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "radix superblocks[0] != 0",
        });
    }
    if read_u32_le(sec, sb_off + num_sb * 4) != Some(entry_count) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "radix final superblock != entry_count",
        });
    }

    let mut prev = 0u32;
    for sb in 0..num_sb {
        let base = read_u32_le(sec, sb_off + sb * 4).ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "superblock read out of bounds",
        })?;
        if base < prev {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "non-monotonic radix superblocks",
            });
        }
        let b0 = sb * sb_span;
        if read_u16_le(sec, rel_off + b0 * 2) != Some(0) {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "rel_offsets[sb * sb_span] != 0",
            });
        }
        for j in 0..sb_span {
            let b = b0 + j;
            let rel = read_u16_le(sec, rel_off + b * 2).ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "rel_offset read out of bounds",
            })?;
            let start = base
                .checked_add(u32::from(rel))
                .ok_or(CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "bucket offset overflow",
                })?;
            if start < prev || start > entry_count {
                return Err(CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "non-monotonic radix bucket offsets",
                });
            }
            let end = if j + 1 < sb_span {
                let next_rel = read_u16_le(sec, rel_off + (b + 1) * 2).ok_or(
                    CompilerError::InvalidLayout {
                        format: "KKN1",
                        detail: "next rel_offset read out of bounds",
                    },
                )?;
                base.checked_add(u32::from(next_rel))
                    .ok_or(CompilerError::InvalidLayout {
                        format: "KKN1",
                        detail: "next bucket offset overflow",
                    })?
            } else {
                read_u32_le(sec, sb_off + (sb + 1) * 4).ok_or(CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "next superblock read out of bounds",
                })?
            };
            if end < start || end > entry_count {
                return Err(CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "invalid radix bucket end",
                });
            }
            // Verify strictly ascending tags within each bucket.
            let mut prev_tag: Option<u64> = None;
            for idx in (start as usize)..(end as usize) {
                let entry = read_u64_le(sec, entries_off + idx * 8).ok_or(
                    CompilerError::InvalidLayout {
                        format: "KKN1",
                        detail: "entry read out of bounds",
                    },
                )?;
                let tag = entry & tag_mask;
                if let Some(pt) = prev_tag
                    && tag <= pt
                {
                    return Err(CompilerError::InvalidLayout {
                        format: "KKN1",
                        detail: "radix bucket entries not strictly ascending",
                    });
                }
                prev_tag = Some(tag);
            }
            prev = start;
        }
    }
    Ok(())
}

fn validate_string_offsets(
    sec: &[u8],
    offs_base: usize,
    count: usize,
    pool: &str,
    require_strictly_sorted: bool,
    require_single_nul: bool,
) -> Result<(), CompilerError> {
    if read_u32_le(sec, offs_base) != Some(0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "string offset table[0] != 0",
        });
    }
    let pool_len = pool.len();
    let mut prev_off = 0usize;
    let mut prev_str: Option<&str> = None;
    for i in 0..count {
        let next_off =
            read_u32_le(sec, offs_base + (i + 1) * 4).ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "string offset read out of bounds",
            })? as usize;
        if next_off < prev_off || next_off > pool_len {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "non-monotonic or out-of-bounds string offset",
            });
        }
        if !pool.is_char_boundary(prev_off) || !pool.is_char_boundary(next_off) {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "string offset not on UTF-8 char boundary",
            });
        }
        let s = &pool[prev_off..next_off];
        if s.is_empty() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "empty entry in string pool",
            });
        }
        if require_single_nul
            && (s.as_bytes().iter().filter(|&&b| b == 0).count() != 1
                || s.starts_with('\0')
                || s.ends_with('\0'))
        {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "merge key must contain exactly one interior NUL separator",
            });
        }
        if require_strictly_sorted {
            if let Some(ps) = prev_str
                && s.as_bytes().cmp(ps.as_bytes()) != Ordering::Greater
            {
                return Err(CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "string table entries not strictly ascending",
                });
            }
            prev_str = Some(s);
        }
        prev_off = next_off;
    }
    if prev_off != pool_len {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "final string offset != pool length",
        });
    }
    Ok(())
}

fn validate_dense_plus_sparse(
    sec: &[u8],
    expected_dense: u32,
    expected_sparse: u32,
) -> Result<(), CompilerError> {
    if sec.len() < 8 {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "perceptron section shorter than 8-byte subheader",
        });
    }
    let dense_count = read_u32_le(sec, 0).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read dense_count",
    })?;
    if dense_count != expected_dense || read_u32_le(sec, 4) != Some(0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "perceptron subheader mismatch or non-zero reserved",
        });
    }
    let dense_bytes =
        (dense_count as usize)
            .checked_mul(4)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "dense_bytes overflow",
            })?;
    let dense_end = 8usize
        .checked_add(dense_bytes)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "dense_end overflow",
        })?;
    let radix_off = dense_end
        .checked_next_multiple_of(8)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "radix_off alignment overflow",
        })?;
    if sec.len() < radix_off {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "perceptron section truncated before radix table",
        });
    }
    for i in 0..(dense_count as usize) {
        let w = read_f32_le(sec, 8 + i * 4).ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "dense f32 read out of bounds",
        })?;
        if !w.is_finite() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "non-finite dense perceptron weight",
            });
        }
    }
    if sec[dense_end..radix_off].iter().any(|&b| b != 0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "non-zero padding after dense weights",
        });
    }
    validate_radix_section(&sec[radix_off..], expected_sparse, !0xFFFF)
}

/// Fully validates a `KKN1` binary image (header, schema hashes, IEEE CRC-32, alignment,
/// section bounds, and all internal tables of S0..S7).
pub fn verify_kkn1_bytes(bytes: &[u8]) -> Result<Kkn1Header, CompilerError> {
    if bytes.len() < 8 {
        return Err(CompilerError::TruncatedData {
            format: "KKN1",
            expected_min: KKN1_HEADER_LEN,
            actual: bytes.len(),
        });
    }
    let found_magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
    if found_magic != KKN1_MAGIC {
        return Err(CompilerError::InvalidMagic {
            expected: KKN1_MAGIC,
            found: found_magic,
        });
    }
    let version = read_u16_le(bytes, 4).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read version",
    })?;
    if version != KKN1_VERSION {
        return Err(CompilerError::UnsupportedVersion {
            format: "KKN1",
            found: version,
            supported: KKN1_VERSION,
        });
    }
    if bytes.len() < KKN1_HEADER_LEN {
        return Err(CompilerError::TruncatedData {
            format: "KKN1",
            expected_min: KKN1_HEADER_LEN,
            actual: bytes.len(),
        });
    }

    let flags = read_u16_le(bytes, 6).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read flags",
    })?;
    let crc32_expected = read_u32_le(bytes, 8).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read crc32",
    })?;
    let total_bytes = read_u32_le(bytes, 12).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read total_bytes",
    })?;
    if (total_bytes as usize) > bytes.len() {
        return Err(CompilerError::TruncatedData {
            format: "KKN1",
            expected_min: total_bytes as usize,
            actual: bytes.len(),
        });
    }
    if (total_bytes as usize) < KKN1_HEADER_LEN
        || !(total_bytes as usize).is_multiple_of(8)
        || (total_bytes as usize) != bytes.len()
    {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid total_bytes or trailing bytes",
        });
    }

    let char_schema_hash = read_u64_le(bytes, 16).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read char_schema_hash",
    })?;
    if char_schema_hash != CHAR_SCHEMA_HASH {
        return Err(CompilerError::SchemaMismatch {
            model: "kkn1-char",
            expected: CHAR_SCHEMA_HASH,
            found: char_schema_hash,
        });
    }
    let deasc_schema_hash = read_u64_le(bytes, 24).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read deasc_schema_hash",
    })?;
    if deasc_schema_hash != DEASC_SCHEMA_HASH {
        return Err(CompilerError::SchemaMismatch {
            model: "kkn1-deasc",
            expected: DEASC_SCHEMA_HASH,
            found: deasc_schema_hash,
        });
    }
    let norm_schema_hash = read_u64_le(bytes, 32).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read norm_schema_hash",
    })?;
    if norm_schema_hash != NORM_SCHEMA_HASH {
        return Err(CompilerError::SchemaMismatch {
            model: "kkn1-norm",
            expected: NORM_SCHEMA_HASH,
            found: norm_schema_hash,
        });
    }

    if (flags & !FLAG_KNOWN_MASK) != 0 {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "unknown header flags",
        });
    }
    let uni_logp_min = read_f32_le(bytes, 40).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read uni_logp_min",
    })?;
    let uni_logp_max = read_f32_le(bytes, 44).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read uni_logp_max",
    })?;
    if !uni_logp_min.is_finite()
        || !uni_logp_max.is_finite()
        || uni_logp_max < uni_logp_min
        || !(uni_logp_max - uni_logp_min).is_finite()
    {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid unigram logp range",
        });
    }
    let bi_scale = read_f32_le(bytes, 48).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read bi_scale",
    })?;
    let bi_missing_penalty = read_f32_le(bytes, 52).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read bi_missing_penalty",
    })?;
    let char_scale = read_f32_le(bytes, 56).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read char_scale",
    })?;
    let deasc_scale = read_f32_le(bytes, 60).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read deasc_scale",
    })?;
    let norm_scale = read_f32_le(bytes, 64).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read norm_scale",
    })?;
    if !bi_scale.is_finite()
        || bi_scale <= 0.0
        || !bi_missing_penalty.is_finite()
        || !char_scale.is_finite()
        || char_scale <= 0.0
        || !deasc_scale.is_finite()
        || deasc_scale <= 0.0
        || !norm_scale.is_finite()
        || norm_scale <= 0.0
    {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid scale or penalty in header",
        });
    }

    let unigram_count = read_u32_le(bytes, 68).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read unigram_count",
    })?;
    let bigram_count = read_u32_le(bytes, 72).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read bigram_count",
    })?;
    let char_weight_count = read_u32_le(bytes, 76).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read char_weight_count",
    })?;
    let foreign_keep_count = read_u32_le(bytes, 80).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read foreign_keep_count",
    })?;
    let brand_count = read_u32_le(bytes, 84).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read brand_count",
    })?;
    let deasc_dense_count = read_u32_le(bytes, 88).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read deasc_dense_count",
    })?;
    let deasc_sparse_count = read_u32_le(bytes, 92).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read deasc_sparse_count",
    })?;
    let skeleton_count = read_u32_le(bytes, 96).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read skeleton_count",
    })?;
    let skeleton_target_count = read_u32_le(bytes, 100).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read skeleton_target_count",
    })?;
    let split_count = read_u32_le(bytes, 104).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read split_count",
    })?;
    let merge_count = read_u32_le(bytes, 108).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read merge_count",
    })?;
    let norm_dense_count = read_u32_le(bytes, 112).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read norm_dense_count",
    })?;
    let norm_sparse_count = read_u32_le(bytes, 116).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read norm_sparse_count",
    })?;
    let section_count = read_u32_le(bytes, 120).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read section_count",
    })?;
    if section_count != KKN1_ACTIVE_SECTIONS as u32 {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "unsupported section_count (expected 8)",
        });
    }
    if bytes[124..160].iter().any(|&b| b != 0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "non-zero reserved bytes in header",
        });
    }

    let mut sections = [(0u32, 0u32); KKN1_SECTION_SLOTS];
    let mut prev_end = KKN1_HEADER_LEN;
    for (i, slot) in sections.iter_mut().enumerate() {
        let base = 160 + i * 8;
        let off = read_u32_le(bytes, base).ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read section offset",
        })?;
        let len = read_u32_le(bytes, base + 4).ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read section length",
        })?;
        *slot = (off, len);
        if i < KKN1_ACTIVE_SECTIONS {
            let off_u = off as usize;
            let len_u = len as usize;
            if off_u < KKN1_HEADER_LEN
                || !off_u.is_multiple_of(8)
                || !len_u.is_multiple_of(8)
                || off_u < prev_end
            {
                return Err(CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "misaligned, out-of-order, or overlapping section descriptor",
                });
            }
            let end = off_u
                .checked_add(len_u)
                .ok_or(CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "section end overflow",
                })?;
            if end > bytes.len() {
                return Err(CompilerError::InvalidLayout {
                    format: "KKN1",
                    detail: "section descriptor exceeds total_bytes",
                });
            }
            prev_end = end;
        } else if off != 0 || len != 0 {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "unused section slot must be (0, 0)",
            });
        }
    }

    let crc32_actual = crc32_update(crc32_update(0, &bytes[0..8]), &bytes[12..]);
    if crc32_actual != crc32_expected {
        return Err(CompilerError::CorruptChecksum {
            format: "KKN1",
            expected: crc32_expected,
            actual: crc32_actual,
        });
    }

    let slice_of = |idx: usize| -> &[u8] {
        let (off, len) = sections[idx];
        &bytes[off as usize..(off as usize + len as usize)]
    };

    // Validate S0 (Unigram + CasingRole).
    validate_radix_section(slice_of(SEC_UNIGRAM), unigram_count, !0x00FF_FFFF)?;

    // Validate S1 (Bigram Lift).
    validate_radix_section(slice_of(SEC_BIGRAM), bigram_count, !0xFFFF)?;

    // Validate S2 (Char-Harmony Viterbi).
    let s2 = slice_of(SEC_CHAR_HARMONY);
    if s2.len() < CHAR_TRANSITION_COUNT * 4 {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S2 shorter than 64-float transition matrix",
        });
    }
    for i in 0..CHAR_TRANSITION_COUNT {
        let v = read_f32_le(s2, i * 4).ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S2 transition read failed",
        })?;
        if !v.is_finite() {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "non-finite S2 char transition",
            });
        }
    }
    validate_radix_section(&s2[CHAR_TRANSITION_COUNT * 4..], char_weight_count, !0xFFFF)?;

    // Validate S3 (Foreign-Keep + Brand Map).
    let s3 = slice_of(SEC_FOREIGN_BRAND);
    if s3.len() < 24 {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S3 shorter than 24-byte subheader",
        });
    }
    let s3_fc = read_u32_le(s3, 0).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S3 foreign_count",
    })?;
    let s3_bc = read_u32_le(s3, 4).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S3 brand_count",
    })?;
    let s3_fplen = read_u32_le(s3, 8).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S3 foreign_pool_len",
    })? as usize;
    let s3_bklen = read_u32_le(s3, 12).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S3 brand_key_pool_len",
    })? as usize;
    let s3_bvlen = read_u32_le(s3, 16).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S3 brand_val_pool_len",
    })? as usize;
    if s3_fc != foreign_keep_count || s3_bc != brand_count || read_u32_le(s3, 20) != Some(0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S3 subheader disagrees with header or has non-zero reserved",
        });
    }
    let fc = s3_fc as usize;
    let bc = s3_bc as usize;
    let f_offs_base = 24usize;
    let bk_offs_base = f_offs_base
        .checked_add(fc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
            CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S3 foreign_offs overflow",
            },
        )?)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S3 bk_offs_base overflow",
        })?;
    let bv_offs_base = bk_offs_base
        .checked_add(bc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
            CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S3 brand_key_offs overflow",
            },
        )?)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S3 bv_offs_base overflow",
        })?;
    let f_pool_base = bv_offs_base
        .checked_add(bc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
            CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S3 brand_val_offs overflow",
            },
        )?)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S3 f_pool_base overflow",
        })?;
    let bk_pool_base = f_pool_base
        .checked_add(s3_fplen)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S3 bk_pool_base overflow",
        })?;
    let bv_pool_base = bk_pool_base
        .checked_add(s3_bklen)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S3 bv_pool_base overflow",
        })?;
    let s3_unpadded_end =
        bv_pool_base
            .checked_add(s3_bvlen)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S3 end overflow",
            })?;
    let s3_padded_end =
        s3_unpadded_end
            .checked_next_multiple_of(8)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S3 padded end overflow",
            })?;
    if s3.len() != s3_padded_end || s3[s3_unpadded_end..s3_padded_end].iter().any(|&b| b != 0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S3 length mismatch or non-zero padding",
        });
    }
    let f_pool = std::str::from_utf8(&s3[f_pool_base..bk_pool_base]).map_err(|_| {
        CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid UTF-8 in S3 foreign_pool",
        }
    })?;
    let bk_pool = std::str::from_utf8(&s3[bk_pool_base..bv_pool_base]).map_err(|_| {
        CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid UTF-8 in S3 brand_key_pool",
        }
    })?;
    let bv_pool = std::str::from_utf8(&s3[bv_pool_base..s3_unpadded_end]).map_err(|_| {
        CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid UTF-8 in S3 brand_val_pool",
        }
    })?;
    validate_string_offsets(s3, f_offs_base, fc, f_pool, true, false)?;
    validate_string_offsets(s3, bk_offs_base, bc, bk_pool, true, false)?;
    validate_string_offsets(s3, bv_offs_base, bc, bv_pool, false, false)?;

    // Validate S4 (Deasciifier Perceptron).
    validate_dense_plus_sparse(
        slice_of(SEC_DEASC_PERCEPTRON),
        deasc_dense_count,
        deasc_sparse_count,
    )?;

    // Validate S5 (Consonant-Skeleton Index).
    let s5 = slice_of(SEC_CONSONANT_SKELETON);
    if s5.len() < 16 {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S5 shorter than 16-byte subheader",
        });
    }
    let s5_k = read_u32_le(s5, 0).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S5 skeleton_count",
    })?;
    let s5_t = read_u32_le(s5, 4).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S5 target_count",
    })?;
    let s5_plen = read_u32_le(s5, 8).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S5 pool_len",
    })? as usize;
    if s5_k != skeleton_count || s5_t != skeleton_target_count || read_u32_le(s5, 12) != Some(0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S5 subheader disagrees with header or non-zero reserved",
        });
    }
    let k = s5_k as usize;
    let t = s5_t as usize;
    let keys_base = 16usize;
    let tstarts_base = keys_base
        .checked_add(k.checked_mul(8).ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S5 keys overflow",
        })?)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S5 tstarts_base overflow",
        })?;
    let toffs_base = tstarts_base
        .checked_add(k.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
            CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S5 tstarts overflow",
            },
        )?)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S5 toffs_base overflow",
        })?;
    let s5_pool_base = toffs_base
        .checked_add(t.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
            CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S5 toffs overflow",
            },
        )?)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S5 pool_base overflow",
        })?;
    let s5_unpadded_end =
        s5_pool_base
            .checked_add(s5_plen)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S5 end overflow",
            })?;
    let s5_padded_end =
        s5_unpadded_end
            .checked_next_multiple_of(8)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S5 padded end overflow",
            })?;
    if s5.len() != s5_padded_end || s5[s5_unpadded_end..s5_padded_end].iter().any(|&b| b != 0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S5 length mismatch or non-zero padding",
        });
    }
    let mut prev_key: Option<u64> = None;
    for i in 0..k {
        let key = read_u64_le(s5, keys_base + i * 8).ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S5 key read failed",
        })?;
        if let Some(pk) = prev_key
            && key <= pk
        {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S5 keys not strictly ascending",
            });
        }
        prev_key = Some(key);
    }
    if read_u32_le(s5, tstarts_base) != Some(0)
        || read_u32_le(s5, tstarts_base + k * 4) != Some(s5_t)
    {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S5 target_starts endpoints mismatch",
        });
    }
    let mut prev_ts = 0u32;
    for i in 0..k {
        let next_ts =
            read_u32_le(s5, tstarts_base + (i + 1) * 4).ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S5 target_starts read failed",
            })?;
        let count_i = next_ts
            .checked_sub(prev_ts)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S5 target_starts not monotonic",
            })?;
        if count_i == 0 || (count_i as usize) > MAX_SKELETON_TARGETS || next_ts > s5_t {
            return Err(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S5 skeleton target count outside 1..=4",
            });
        }
        prev_ts = next_ts;
    }
    let s5_pool = std::str::from_utf8(&s5[s5_pool_base..s5_unpadded_end]).map_err(|_| {
        CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid UTF-8 in S5 string pool",
        }
    })?;
    validate_string_offsets(s5, toffs_base, t, s5_pool, false, false)?;

    // Validate S6 (Split & Merge maps).
    let s6 = slice_of(SEC_SPLIT_MERGE);
    if s6.len() < 32 {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S6 shorter than 32-byte subheader",
        });
    }
    let s6_sc = read_u32_le(s6, 0).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S6 split_count",
    })?;
    let s6_mc = read_u32_le(s6, 4).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S6 merge_count",
    })?;
    let s6_sklen = read_u32_le(s6, 8).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S6 split_key_pool_len",
    })? as usize;
    let s6_svlen = read_u32_le(s6, 12).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S6 split_val_pool_len",
    })? as usize;
    let s6_mklen = read_u32_le(s6, 16).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S6 merge_key_pool_len",
    })? as usize;
    let s6_mvlen = read_u32_le(s6, 20).ok_or(CompilerError::InvalidLayout {
        format: "KKN1",
        detail: "cannot read S6 merge_val_pool_len",
    })? as usize;
    if s6_sc != split_count || s6_mc != merge_count || read_u64_le(s6, 24) != Some(0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S6 subheader disagrees with header or non-zero reserved",
        });
    }
    let sc = s6_sc as usize;
    let mc = s6_mc as usize;
    let sk_offs_base = 32usize;
    let sv_offs_base = sk_offs_base
        .checked_add(sc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
            CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S6 sk_offs overflow",
            },
        )?)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S6 sv_offs_base overflow",
        })?;
    let mk_offs_base = sv_offs_base
        .checked_add(sc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
            CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S6 sv_offs overflow",
            },
        )?)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S6 mk_offs_base overflow",
        })?;
    let mv_offs_base = mk_offs_base
        .checked_add(mc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
            CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S6 mk_offs overflow",
            },
        )?)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S6 mv_offs_base overflow",
        })?;
    let sk_pool_base = mv_offs_base
        .checked_add(mc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
            CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S6 mv_offs overflow",
            },
        )?)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S6 sk_pool_base overflow",
        })?;
    let sv_pool_base = sk_pool_base
        .checked_add(s6_sklen)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S6 sv_pool_base overflow",
        })?;
    let mk_pool_base = sv_pool_base
        .checked_add(s6_svlen)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S6 mk_pool_base overflow",
        })?;
    let mv_pool_base = mk_pool_base
        .checked_add(s6_mklen)
        .ok_or(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S6 mv_pool_base overflow",
        })?;
    let s6_unpadded_end =
        mv_pool_base
            .checked_add(s6_mvlen)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S6 end overflow",
            })?;
    let s6_padded_end =
        s6_unpadded_end
            .checked_next_multiple_of(8)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKN1",
                detail: "S6 padded end overflow",
            })?;
    if s6.len() != s6_padded_end || s6[s6_unpadded_end..s6_padded_end].iter().any(|&b| b != 0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "S6 length mismatch or non-zero padding",
        });
    }
    let sk_pool = std::str::from_utf8(&s6[sk_pool_base..sv_pool_base]).map_err(|_| {
        CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid UTF-8 in S6 split_key_pool",
        }
    })?;
    let sv_pool = std::str::from_utf8(&s6[sv_pool_base..mk_pool_base]).map_err(|_| {
        CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid UTF-8 in S6 split_val_pool",
        }
    })?;
    let mk_pool = std::str::from_utf8(&s6[mk_pool_base..mv_pool_base]).map_err(|_| {
        CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid UTF-8 in S6 merge_key_pool",
        }
    })?;
    let mv_pool = std::str::from_utf8(&s6[mv_pool_base..s6_unpadded_end]).map_err(|_| {
        CompilerError::InvalidLayout {
            format: "KKN1",
            detail: "invalid UTF-8 in S6 merge_val_pool",
        }
    })?;
    validate_string_offsets(s6, sk_offs_base, sc, sk_pool, true, false)?;
    validate_string_offsets(s6, sv_offs_base, sc, sv_pool, false, false)?;
    validate_string_offsets(s6, mk_offs_base, mc, mk_pool, true, true)?;
    validate_string_offsets(s6, mv_offs_base, mc, mv_pool, false, false)?;

    // Validate S7 (Span-Lattice Normalizer Perceptron).
    validate_dense_plus_sparse(
        slice_of(SEC_NORM_PERCEPTRON),
        norm_dense_count,
        norm_sparse_count,
    )?;

    Ok(Kkn1Header {
        version,
        flags,
        crc32: crc32_expected,
        total_bytes,
        char_schema_hash,
        deasc_schema_hash,
        norm_schema_hash,
        uni_logp_min,
        uni_logp_max,
        bi_scale,
        bi_missing_penalty,
        char_scale,
        deasc_scale,
        norm_scale,
        unigram_count,
        bigram_count,
        char_weight_count,
        foreign_keep_count,
        brand_count,
        deasc_dense_count,
        deasc_sparse_count,
        skeleton_count,
        skeleton_target_count,
        split_count,
        merge_count,
        norm_dense_count,
        norm_sparse_count,
        section_count,
        sections,
    })
}

const fn pack_role(lower: u8, title: u8, upper: u8, flags: u16) -> u16 {
    (lower as u16 & 0x0F)
        | (((title as u16) & 0x0F) << 4)
        | (((upper as u16) & 0x0F) << 8)
        | (flags & 0xF000)
}

/// Builds a compact, deterministic bootstrap [`Kkn1BuildInput`] (~15-25 KB encoded)
/// covering all 8 `KKN1` sections (`S0..S7`). Replaced by trained weights in Task 6.
pub fn bootstrap_kkn1_input() -> Kkn1BuildInput {
    let stopwords: &[(&str, f32)] = &[
        ("ve", -1.45),
        ("bir", -1.55),
        ("bu", -1.80),
        ("da", -1.90),
        ("de", -1.92),
        ("için", -2.10),
        ("ile", -2.15),
        ("ki", -2.25),
        ("ama", -2.40),
        ("çok", -2.35),
        ("daha", -2.45),
        ("gibi", -2.50),
        ("olarak", -2.55),
        ("kadar", -2.60),
        ("sonra", -2.65),
        ("önce", -2.70),
        ("en", -2.30),
        ("ne", -2.20),
        ("her", -2.42),
        ("ya", -2.62),
        ("veya", -2.75),
        ("hem", -2.85),
        ("değil", -2.68),
        ("olan", -2.52),
        ("var", -2.48),
        ("yok", -2.78),
        ("ben", -2.58),
        ("sen", -2.82),
        ("o", -2.05),
        ("biz", -2.72),
        ("siz", -2.90),
        ("onlar", -2.95),
        ("şu", -2.88),
        ("ise", -2.80),
        ("ancak", -2.92),
        ("fakat", -3.05),
        ("çünkü", -2.98),
        ("eğer", -3.10),
        ("hiç", -3.02),
        ("bile", -3.08),
    ];

    let common_words: &[(&str, f32)] = &[
        ("tabii", -3.85),
        ("şey", -2.95),
        ("zaman", -3.10),
        ("gün", -3.05),
        ("yıl", -3.15),
        ("insan", -3.20),
        ("dünya", -3.35),
        ("hayat", -3.40),
        ("iş", -3.25),
        ("ev", -3.30),
        ("yol", -3.45),
        ("su", -3.50),
        ("el", -3.42),
        ("göz", -3.55),
        ("söz", -3.60),
        ("yer", -3.18),
        ("durum", -3.38),
        ("konu", -3.44),
        ("bilgi", -3.48),
        ("sistem", -3.52),
        ("karar", -3.58),
        ("sorun", -3.62),
        ("sonuç", -3.65),
        ("örnek", -3.70),
        ("çalışma", -3.54),
        ("gelişme", -3.75),
        ("kullanım", -3.78),
        ("güzel", -3.22),
        ("büyük", -3.12),
        ("küçük", -3.46),
        ("yeni", -3.08),
        ("eski", -3.56),
        ("iyi", -3.02),
        ("kötü", -3.66),
        ("doğru", -3.32),
        ("yanlış", -3.72),
        ("önemli", -3.28),
        ("farklı", -3.36),
        ("özel", -3.49),
        ("genel", -3.53),
        ("hızlı", -3.82),
        ("kolay", -3.80),
        ("zor", -3.74),
        ("tamam", -3.68),
        ("selam", -4.15),
        ("merhaba", -4.25),
        ("teşekkür", -4.10),
        ("lütfen", -4.20),
        ("şimdi", -3.26),
        ("bugün", -3.34),
        ("yarın", -3.64),
        ("dün", -3.76),
        ("burada", -3.42),
        ("orada", -3.59),
        ("nasıl", -3.31),
        ("neden", -3.37),
        ("niçin", -4.05),
        ("hangi", -3.47),
        ("kim", -3.41),
        ("nerede", -3.84),
        ("herkes", -3.51),
        ("kimse", -3.69),
        ("birkaç", -3.61),
        ("birçok", -3.43),
        ("hiçbir", -3.57),
        ("herhangi", -3.79),
        ("biraz", -3.67),
        ("birtakım", -4.35),
        ("yardımsever", -5.20),
        ("bilgisayar", -4.12),
        ("başbakan", -4.08),
        ("milletvekili", -4.30),
        ("ayakkabı", -4.40),
        ("öngörü", -4.65),
        ("karşımda", -5.10),
        ("karışımda", -6.20),
        ("gözlük", -4.85),
        ("kitap", -3.63),
        ("kalem", -4.32),
        ("masa", -4.18),
        ("kapı", -3.95),
        ("pencere", -4.45),
        ("okul", -3.71),
        ("öğrenci", -3.73),
        ("öğretmen", -3.92),
        ("üniversite", -3.86),
        ("dil", -3.77),
        ("türkçe", -3.88),
        ("kelime", -4.02),
        ("cümle", -4.14),
        ("metin", -4.16),
        ("yazı", -3.96),
        ("haber", -3.66),
        ("mesaj", -4.06),
        ("arkadaş", -3.83),
        ("kardeş", -3.98),
        ("kardeşim", -4.42),
        ("görüşürüz", -4.90),
        ("inşallah", -4.55),
        ("geldi", -3.24),
        ("gitti", -3.29),
        ("oldu", -2.96),
        ("yaptı", -3.33),
        ("dedi", -3.13),
        ("verdi", -3.39),
        ("aldı", -3.27),
        ("geliyor", -3.72),
        ("gidiyor", -3.81),
        ("yapıyor", -3.75),
        ("oluyor", -3.60),
        ("gelirim", -4.75),
        ("gidiyorum", -4.60),
        ("istiyorum", -4.11),
        ("biliyorum", -4.04),
        ("düşünüyorum", -4.28),
        ("anladım", -4.36),
        ("gördüm", -4.22),
        ("okudum", -4.48),
        ("yazdım", -4.52),
        ("başladı", -3.68),
        ("bitti", -4.01),
        ("kaldı", -3.55),
        ("geçti", -3.58),
        ("çıktı", -3.49),
        ("girdi", -3.74),
        ("devam", -3.50),
        ("hava", -3.89),
        ("yağmur", -4.38),
        ("güneş", -4.19),
        ("deniz", -3.94),
        ("dağ", -4.26),
        ("şehir", -3.87),
        ("ülke", -3.40),
        ("devlet", -3.45),
        ("hükümet", -3.78),
        ("ekonomi", -3.85),
        ("piyasa", -3.91),
        ("şirket", -3.76),
        ("proje", -3.80),
        ("ürün", -3.84),
        ("hizmet", -3.82),
        ("güvenlik", -3.93),
        ("yazılım", -4.24),
        ("donanım", -4.62),
        ("veri", -3.90),
        ("model", -3.97),
        ("hız", -4.13),
        ("doğruluk", -4.58),
        ("başarı", -3.99),
        ("destek", -3.86),
        ("çözüm", -3.92),
        ("plan", -3.95),
        ("hedef", -3.94),
        ("süre", -3.67),
        ("dakika", -3.91),
        ("saat", -3.52),
        ("hafta", -3.61),
        ("ay", -3.44),
        ("gece", -3.79),
        ("sabah", -3.88),
        ("akşam", -3.93),
        ("akşamüstü", -5.45),
        ("yardım", -3.87),
        ("sever", -4.72),
        ("salam", -5.80),
        ("islam", -4.21),
        ("beğen", -4.88),
    ];

    let proper_words: &[(&str, f32)] = &[
        ("türkiye", -3.10),
        ("istanbul", -3.25),
        ("ankara", -3.45),
        ("izmir", -3.75),
        ("bursa", -4.10),
        ("antalya", -4.15),
        ("adana", -4.25),
        ("konya", -4.20),
        ("trabzon", -4.35),
        ("eskişehir", -4.40),
        ("gaziantep", -4.42),
        ("kayseri", -4.45),
        ("samsun", -4.48),
        ("mersin", -4.50),
        ("diyarbakır", -4.46),
        ("avrupa", -3.65),
        ("asya", -4.18),
        ("amerika", -3.80),
        ("almanya", -3.90),
        ("fransa", -4.05),
        ("ingiltere", -4.02),
        ("japonya", -4.28),
        ("atatürk", -3.70),
        ("mehmet", -3.95),
        ("ahmet", -3.92),
        ("mustafa", -3.88),
        ("ali", -3.85),
        ("ayşe", -4.12),
        ("fatma", -4.18),
        ("zeynep", -4.22),
        ("emre", -4.30),
        ("fatih", -4.14),
        ("cumhuriyeti", -3.98),
        ("boğaziçi", -4.60),
        ("odtü", -4.55),
        ("itü", -4.58),
    ];

    let foreign_keep_list: &[&str] = &[
        "ai",
        "android",
        "api",
        "apple",
        "aws",
        "azure",
        "backend",
        "benchmark",
        "bluetooth",
        "browser",
        "cache",
        "chatgpt",
        "chrome",
        "cli",
        "cloud",
        "code",
        "commit",
        "compiler",
        "cpu",
        "css",
        "data",
        "database",
        "debug",
        "deploy",
        "devops",
        "docker",
        "email",
        "endpoint",
        "firefox",
        "framework",
        "frontend",
        "gemini",
        "git",
        "github",
        "gitlab",
        "golang",
        "google",
        "gpu",
        "graphql",
        "hardware",
        "html",
        "http",
        "https",
        "instagram",
        "internet",
        "ios",
        "iphone",
        "java",
        "javascript",
        "json",
        "kernel",
        "kubernetes",
        "laptop",
        "linkedin",
        "linux",
        "llm",
        "macos",
        "markdown",
        "meta",
        "microsoft",
        "mobile",
        "netflix",
        "nodejs",
        "npm",
        "offline",
        "online",
        "openai",
        "opensource",
        "pipeline",
        "podcast",
        "postgres",
        "python",
        "query",
        "react",
        "redis",
        "release",
        "repo",
        "router",
        "runtime",
        "rust",
        "safari",
        "sdk",
        "server",
        "slack",
        "software",
        "spotify",
        "sql",
        "startup",
        "streaming",
        "swift",
        "telegram",
        "tensorflow",
        "terminal",
        "token",
        "twitter",
        "typescript",
        "ubuntu",
        "update",
        "url",
        "wasm",
        "web",
        "whatsapp",
        "wifi",
        "windows",
        "xml",
        "yaml",
        "youtube",
    ];

    let brands_list: &[(&str, &str)] = &[
        ("ab", "AB"),
        ("abd", "ABD"),
        ("ai", "AI"),
        ("api", "API"),
        ("aws", "AWS"),
        ("bm", "BM"),
        ("chatgpt", "ChatGPT"),
        ("cpu", "CPU"),
        ("css", "CSS"),
        ("github", "GitHub"),
        ("gitlab", "GitLab"),
        ("gpu", "GPU"),
        ("graphql", "GraphQL"),
        ("html", "HTML"),
        ("http", "HTTP"),
        ("https", "HTTPS"),
        ("ios", "iOS"),
        ("ipad", "iPad"),
        ("iphone", "iPhone"),
        ("itü", "İTÜ"),
        ("javascript", "JavaScript"),
        ("json", "JSON"),
        ("kdv", "KDV"),
        ("linkedin", "LinkedIn"),
        ("llm", "LLM"),
        ("macos", "macOS"),
        ("nato", "NATO"),
        ("nodejs", "Node.js"),
        ("odtü", "ODTÜ"),
        ("openai", "OpenAI"),
        ("ösym", "ÖSYM"),
        ("pytorch", "PyTorch"),
        ("sdk", "SDK"),
        ("sgk", "SGK"),
        ("sql", "SQL"),
        ("tbmm", "TBMM"),
        ("tc", "TC"),
        ("tdk", "TDK"),
        ("tensorflow", "TensorFlow"),
        ("thy", "THY"),
        ("trt", "TRT"),
        ("tübitak", "TÜBİTAK"),
        ("tüik", "TÜİK"),
        ("typescript", "TypeScript"),
        ("unesco", "UNESCO"),
        ("url", "URL"),
        ("wasm", "WASM"),
        ("whatsapp", "WhatsApp"),
        ("wifi", "Wi-Fi"),
        ("youtube", "YouTube"),
    ];

    let mut unigrams = Vec::new();
    let mut seen_uni = BTreeSet::new();
    for &(w, lp) in stopwords {
        let ascii_flag = if w.is_ascii() {
            CASING_FLAG_ASCII_CLEAN
        } else {
            0
        };
        seen_uni.insert(w);
        unigrams.push(UnigramInput {
            word: w.into(),
            logp: lp,
            casing_role: pack_role(14, 1, 0, CASING_FLAG_STOPWORD | ascii_flag),
        });
    }
    for &(w, lp) in common_words {
        if seen_uni.insert(w) {
            let ascii_flag = if w.is_ascii() {
                CASING_FLAG_ASCII_CLEAN
            } else {
                0
            };
            unigrams.push(UnigramInput {
                word: w.into(),
                logp: lp,
                casing_role: pack_role(13, 2, 0, ascii_flag),
            });
        }
    }
    for &(w, lp) in proper_words {
        if seen_uni.insert(w) {
            let ascii_flag = if w.is_ascii() {
                CASING_FLAG_ASCII_CLEAN
            } else {
                0
            };
            unigrams.push(UnigramInput {
                word: w.into(),
                logp: lp,
                casing_role: pack_role(1, 13, 1, CASING_FLAG_APOSTROPHE_PROPER | ascii_flag),
            });
        }
    }
    for (idx, &w) in foreign_keep_list.iter().enumerate() {
        if seen_uni.insert(w) {
            let lp = -5.5 - ((idx % 20) as f32) * 0.12;
            unigrams.push(UnigramInput {
                word: w.into(),
                logp: lp,
                casing_role: pack_role(6, 7, 2, CASING_FLAG_FOREIGN_KEEP | CASING_FLAG_ASCII_CLEAN),
            });
        }
    }

    let bigram_pairs: &[(&str, &str, f32)] = &[
        ("tabii", "ki", 3.20),
        ("bir", "şey", 2.45),
        ("her", "şey", 2.60),
        ("hiç", "bir", 2.15),
        ("ne", "zaman", 2.40),
        ("ne", "kadar", 2.55),
        ("ya", "da", 3.10),
        ("hem", "de", 2.35),
        ("şu", "an", 2.85),
        ("bir", "de", 2.05),
        ("çok", "güzel", 2.25),
        ("çok", "iyi", 2.30),
        ("çok", "önemli", 2.18),
        ("çok", "fazla", 2.12),
        ("daha", "çok", 2.22),
        ("daha", "iyi", 2.15),
        ("daha", "sonra", 2.48),
        ("daha", "önce", 2.42),
        ("en", "iyi", 2.38),
        ("en", "büyük", 2.28),
        ("en", "önemli", 2.32),
        ("bu", "gün", 1.85),
        ("bu", "yıl", 2.10),
        ("bu", "zaman", 1.45),
        ("bu", "konu", 1.95),
        ("bu", "durum", 2.02),
        ("bu", "nedenle", 2.65),
        ("bu", "yüzden", 2.58),
        ("bu", "kadar", 2.20),
        ("bunun", "için", 2.35),
        ("onun", "için", 2.15),
        ("senin", "için", 2.10),
        ("benim", "için", 2.18),
        ("türkiye", "cumhuriyeti", 3.40),
        ("istanbul", "boğaziçi", 2.15),
        ("ankara", "hava", 1.25),
        ("güzel", "bir", 1.92),
        ("büyük", "bir", 2.08),
        ("yeni", "bir", 2.14),
        ("önemli", "bir", 2.26),
        ("farklı", "bir", 2.04),
        ("iyi", "bir", 1.98),
        ("zor", "bir", 1.88),
        ("kolay", "bir", 1.72),
        ("hızlı", "bir", 1.84),
        ("özel", "bir", 1.96),
        ("bir", "gün", 1.94),
        ("bir", "zaman", 1.65),
        ("bir", "süre", 2.36),
        ("bir", "yıl", 1.90),
        ("bir", "hafta", 2.05),
        ("bir", "saat", 2.12),
        ("bir", "dakika", 2.44),
        ("her", "gün", 2.46),
        ("her", "zaman", 2.74),
        ("her", "yıl", 2.34),
        ("her", "yer", 2.16),
        ("her", "konu", 1.78),
        ("son", "zaman", 1.62),
        ("ilk", "gün", 1.82),
        ("aynı", "zaman", 1.74),
        ("tam", "olarak", 2.68),
        ("genel", "olarak", 2.54),
        ("özel", "olarak", 2.38),
        ("doğru", "bir", 1.76),
        ("yanlış", "bir", 1.80),
        ("yardım", "etmek", 2.24),
        ("devam", "ediyor", 2.72),
        ("teşekkür", "ederim", 3.30),
        ("iyi", "günler", 3.15),
        ("iyi", "akşamlar", 3.12),
        ("iyi", "geceler", 3.08),
        ("günaydın", "arkadaşlar", 2.20),
        ("merhaba", "dünya", 2.50),
        ("selam", "arkadaşlar", 2.10),
        ("değil", "mi", 3.05),
        ("var", "mı", 2.95),
        ("yok", "mu", 2.88),
        ("olur", "mu", 2.82),
        ("oldu", "mu", 2.70),
        ("geldi", "mi", 2.62),
        ("gitti", "mi", 2.56),
        ("öyle", "mi", 2.90),
        ("gerçekten", "mi", 2.86),
        ("tabii", "olan", -0.45),
        ("ki", "tabii", -0.80),
        ("bir", "bir", -0.60),
        ("ve", "ve", -1.10),
        ("ama", "ama", -0.95),
        ("çok", "çok", 0.35),
        ("güzel", "güzel", 0.55),
        ("yavaş", "yavaş", 2.40),
        ("hızlı", "hızlı", 1.85),
        ("uzun", "uzun", 1.95),
        ("kısa", "süre", 2.52),
        ("uzun", "süre", 2.48),
        ("erken", "sabah", 1.20),
        ("geç", "saat", 1.68),
        ("yeni", "sistem", 1.75),
        ("veri", "tabanı", 2.92),
        ("yazılım", "geliştirme", 2.78),
        ("dil", "modeli", 2.84),
        ("metin", "normalizasyonu", 2.96),
        ("açık", "kaynak", 2.88),
        ("yapay", "zeka", 3.35),
        ("makine", "öğrenmesi", 3.22),
        ("derin", "öğrenme", 3.18),
        ("doğal", "dil", 2.94),
        ("türkçe", "metin", 2.42),
        ("türkçe", "dil", 2.30),
        ("karar", "verdi", 2.64),
        ("bilgi", "verdi", 2.50),
        ("destek", "verdi", 2.46),
        ("söz", "verdi", 2.58),
        ("el", "verdi", 1.40),
        ("yol", "verdi", 2.12),
        ("sonuç", "aldı", 2.18),
        ("haber", "aldı", 2.32),
        ("mesaj", "aldı", 2.04),
        ("kitap", "okudum", 2.36),
        ("yazı", "yazdım", 2.14),
        ("sorun", "değil", 2.80),
        ("önemli", "değil", 2.76),
        ("mümkün", "değil", 2.82),
        ("kolay", "değil", 2.44),
        ("doğru", "değil", 2.52),
        ("güzel", "değil", 1.96),
        ("farklı", "değil", 1.84),
    ];

    let mut bigrams = Vec::with_capacity(bigram_pairs.len());
    for &(prev, curr, lift) in bigram_pairs {
        bigrams.push(BigramInput {
            prev: prev.into(),
            curr: curr.into(),
            lift,
        });
    }

    // S2: 8x8 char-harmony transition matrix (diacritic / front-back harmony priors) + 256 sparse weights.
    let mut char_transitions = [0.0f32; CHAR_TRANSITION_COUNT];
    for prev in 0..CHAR_HARMONY_STATES {
        for curr in 0..CHAR_HARMONY_STATES {
            let same_class = (prev % 2) == (curr % 2);
            let diag = prev == curr;
            char_transitions[prev * CHAR_HARMONY_STATES + curr] = if diag {
                0.65
            } else if same_class {
                0.25
            } else {
                -0.15
            };
        }
    }
    let char_weights: Vec<(u64, f32)> = (0..256u64)
        .map(|i| {
            let h = mix64(0xC001_0000_0000_0000u64 | i);
            let w = ((((i * 37 + 13) % 41) as f32) - 20.0) * 0.0625;
            (h, w)
        })
        .collect();

    // S4: Deasciifier perceptron dense (32 floats) + 256 sparse weights.
    let deasc_dense: Vec<f32> = (0..32usize)
        .map(|i| (((i * 19 + 5) % 23) as f32 - 11.0) * 0.125)
        .collect();
    let deasc_sparse: Vec<(u64, f32)> = (0..256u64)
        .map(|i| {
            let h = mix64(0xD001_0000_0000_0000u64 | i);
            let w = ((((i * 53 + 7) % 47) as f32) - 23.0) * 0.0625;
            (h, w)
        })
        .collect();

    // S5: Consonant-skeleton index (common Turkish vowel-dropped chat abbreviations).
    let skeletons_raw: &[(&str, &[&str])] = &[
        ("krsmd", &["karşımda", "karışımda"]),
        ("tmm", &["tamam"]),
        ("slm", &["selam", "salam", "islam"]),
        ("mrb", &["merhaba"]),
        ("tsk", &["teşekkür"]),
        ("tskr", &["teşekkür"]),
        ("tsklr", &["teşekkürler"]),
        ("ltfn", &["lütfen"]),
        ("nbr", &["ne haber"]),
        ("ins", &["inşallah"]),
        ("msj", &["mesaj"]),
        ("krdsm", &["kardeşim"]),
        ("arkds", &["arkadaş"]),
        ("grsrz", &["görüşürüz"]),
        ("gzl", &["güzel"]),
        ("bgn", &["bugün", "beğen"]),
        ("yrn", &["yarın"]),
        ("ck", &["çok"]),
        ("dgl", &["değil"]),
        ("glrm", &["gelirim"]),
        ("gdyrm", &["gidiyorum"]),
        ("glyrm", &["geliyorum"]),
        ("ypyrm", &["yapıyorum"]),
        ("blyrm", &["biliyorum"]),
        ("istyrm", &["istiyorum"]),
        ("anldm", &["anladım"]),
        ("grdm", &["gördüm"]),
        ("okdm", &["okudum"]),
        ("yzdm", &["yazdım"]),
        ("smd", &["şimdi"]),
        ("nsl", &["nasıl"]),
        ("ndn", &["neden"]),
        ("nrd", &["nerede"]),
        ("hrks", &["herkes"]),
        ("kms", &["kimse"]),
        ("brkc", &["birkaç"]),
        ("brck", &["birçok"]),
        ("hcbr", &["hiçbir"]),
        ("hrhng", &["herhangi"]),
        ("brz", &["biraz"]),
        ("zmn", &["zaman"]),
        ("insn", &["insan"]),
        ("dny", &["dünya"]),
        ("hyt", &["hayat"]),
        ("drm", &["durum"]),
        ("blg", &["bilgi"]),
        ("sstm", &["sistem"]),
        ("krr", &["karar"]),
        ("srn", &["sorun"]),
        ("snc", &["sonuç"]),
        ("ornk", &["örnek"]),
        ("clsm", &["çalışma"]),
        ("onml", &["önemli"]),
        ("frkl", &["farklı"]),
        ("hzl", &["hızlı"]),
        ("kly", &["kolay"]),
        ("ktp", &["kitap"]),
        ("klm", &["kalem"]),
        ("okl", &["okul"]),
        ("ogrnc", &["öğrenci"]),
        ("ogrtmn", &["öğretmen"]),
        ("unvrst", &["üniversite"]),
        ("trkc", &["türkçe"]),
        ("cml", &["cümle"]),
        ("mtn", &["metin"]),
        ("hbr", &["haber"]),
        ("dvm", &["devam"]),
        ("ygmr", &["yağmur"]),
        ("gns", &["güneş"]),
        ("dnz", &["deniz"]),
        ("shr", &["şehir"]),
        ("dvlt", &["devlet"]),
        ("eknm", &["ekonomi"]),
        ("srkt", &["şirket"]),
        ("prj", &["proje"]),
        ("hzmt", &["hizmet"]),
        ("gvnk", &["güvenlik"]),
        ("yzlm", &["yazılım"]),
        ("bsr", &["başarı"]),
        ("dstk", &["destek"]),
        ("czm", &["çözüm"]),
        ("hdf", &["hedef"]),
        ("dkk", &["dakika"]),
        ("hft", &["hafta"]),
        ("sbh", &["sabah"]),
        ("aksm", &["akşam"]),
        ("yrdm", &["yardım"]),
        ("blgsyr", &["bilgisayar"]),
        ("aykkb", &["ayakkabı"]),
        ("istnbl", &["istanbul"]),
        ("ankr", &["ankara"]),
        ("trky", &["türkiye"]),
    ];
    let consonant_skeletons: Vec<(String, Vec<String>)> = skeletons_raw
        .iter()
        .map(|&(k, vals)| (k.into(), vals.iter().map(|&v| v.into()).collect()))
        .collect();

    // S6: Split & merge maps.
    let splits_raw: &[(&str, &str)] = &[
        ("tabiki", "tabii ki"),
        ("tabiiki", "tabii ki"),
        ("bişey", "bir şey"),
        ("bisey", "bir şey"),
        ("birşey", "bir şey"),
        ("herşey", "her şey"),
        ("hersey", "her şey"),
        ("hiçbirşey", "hiçbir şey"),
        ("hicbirsey", "hiçbir şey"),
        ("yada", "ya da"),
        ("şuan", "şu an"),
        ("suan", "şu an"),
        ("bide", "bir de"),
        ("bişi", "bir şey"),
        ("bisi", "bir şey"),
        ("pekçok", "pek çok"),
        ("pekcok", "pek çok"),
        ("herkez", "herkes"),
        ("yanlız", "yalnız"),
        ("yanlis", "yanlış"),
        ("yalnis", "yanlış"),
        ("napıyorsun", "ne yapıyorsun"),
        ("napiyorsun", "ne yapıyorsun"),
        ("napıyosun", "ne yapıyorsun"),
        ("napıyon", "ne yapıyorsun"),
        ("naber", "ne haber"),
        ("neyseki", "neyse ki"),
        ("halbuki", "halbuki"),
        ("oysaki", "oysaki"),
        ("mademki", "mademki"),
        ("demekki", "demek ki"),
        ("iyiki", "iyi ki"),
        ("keşke", "keşke"),
        ("diğeri", "diğeri"),
        ("birsürü", "bir sürü"),
        ("birsuru", "bir sürü"),
        ("hergün", "her gün"),
        ("hergun", "her gün"),
        ("herzaman", "her zaman"),
        ("heryer", "her yer"),
        ("nezaman", "ne zaman"),
        ("nekadar", "ne kadar"),
        ("birgün", "bir gün"),
        ("birgun", "bir gün"),
        ("biranda", "bir anda"),
        ("enazından", "en azından"),
        ("ardarda", "art arda"),
        ("artarda", "art arda"),
        ("peşpeşe", "peş peşe"),
        ("pespese", "peş peşe"),
    ];
    let splits: Vec<(String, String)> = splits_raw
        .iter()
        .map(|&(k, v)| (k.into(), v.into()))
        .collect();

    let merges_raw: &[(&str, &str, &str)] = &[
        ("yardım", "sever", "yardımsever"),
        ("her", "hangi", "herhangi"),
        ("bir", "çok", "birçok"),
        ("bir", "kaç", "birkaç"),
        ("hiç", "bir", "hiçbir"),
        ("bir", "takım", "birtakım"),
        ("bir", "az", "biraz"),
        ("bu", "gün", "bugün"),
        ("ön", "görü", "öngörü"),
        ("baş", "bakan", "başbakan"),
        ("millet", "vekili", "milletvekili"),
        ("bilgi", "sayar", "bilgisayar"),
        ("akşam", "üstü", "akşamüstü"),
        ("ayak", "kabı", "ayakkabı"),
        ("ana", "okul", "anaokul"),
        ("ana", "yasa", "anayasa"),
        ("alt", "yapı", "altyapı"),
        ("üst", "yapı", "üstyapı"),
        ("orta", "okul", "ortaokul"),
        ("ilk", "okul", "ilkokul"),
        ("ilk", "bahar", "ilkbahar"),
        ("son", "bahar", "sonbahar"),
        ("gök", "yüzü", "gökyüzü"),
        ("yer", "yüzü", "yeryüzü"),
        ("deniz", "altı", "denizaltı"),
        ("uçak", "savar", "uçaksavar"),
        ("vatan", "sever", "vatansever"),
        ("hayvan", "sever", "hayvansever"),
        ("kitap", "sever", "kitapsever"),
        ("sanat", "sever", "sanatsever"),
        ("spor", "sever", "sporsever"),
        ("barış", "sever", "barışsever"),
        ("konuk", "sever", "konuksever"),
        ("misafir", "perver", "misafirperver"),
        ("alış", "veriş", "alışveriş"),
        ("dedi", "kodu", "dedikodu"),
        ("gece", "kondu", "gecekondu"),
        ("imam", "bayıldı", "imambayıldı"),
        ("miras", "yedi", "mirasyedi"),
        ("şipsevdi", "lik", "şipsevdilik"),
        ("açık", "göz", "açıkgöz"),
        ("soğuk", "kanlı", "soğukkanlı"),
        ("sıcak", "kanlı", "sıcakkanlı"),
        ("ağır", "başlı", "ağırbaşlı"),
        ("alçak", "gönüllü", "alçakgönüllü"),
        ("dik", "başlı", "dikbaşlı"),
        ("el", "yazısı", "elyazısı"),
        ("yüz", "yıl", "yüzyıl"),
        ("bir", "likte", "birlikte"),
        ("hiç", "biri", "hiçbiri"),
    ];
    let merges: Vec<(String, String, String)> = merges_raw
        .iter()
        .map(|&(l, r, m)| (l.into(), r.into(), m.into()))
        .collect();

    // S7: Span-lattice normalizer perceptron dense (32 floats) + 256 sparse weights.
    let norm_dense: Vec<f32> = (0..32usize)
        .map(|i| (((i * 29 + 11) % 27) as f32 - 13.0) * 0.125)
        .collect();
    let norm_sparse: Vec<(u64, f32)> = (0..256u64)
        .map(|i| {
            let h = mix64(0xE001_0000_0000_0000u64 | i);
            let w = ((((i * 61 + 17) % 53) as f32) - 26.0) * 0.0625;
            (h, w)
        })
        .collect();

    Kkn1BuildInput {
        flags: FLAG_BOOTSTRAP,
        char_schema_hash: CHAR_SCHEMA_HASH,
        deasc_schema_hash: DEASC_SCHEMA_HASH,
        norm_schema_hash: NORM_SCHEMA_HASH,
        uni_logp_min: -12.0,
        uni_logp_max: 0.0,
        bi_missing_penalty: -1.5,
        unigrams,
        bigrams,
        char_transitions,
        char_weights,
        foreign_keep: foreign_keep_list.iter().map(|&s| s.into()).collect(),
        brands: brands_list
            .iter()
            .map(|&(k, v)| (k.into(), v.into()))
            .collect(),
        deasc_dense,
        deasc_sparse,
        consonant_skeletons,
        splits,
        merges,
        norm_dense,
        norm_sparse,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bootstrap_builds_verifies_and_fits_size_budget() {
        let input = bootstrap_kkn1_input();
        let bytes1 = match build_kkn1_bytes(&input) {
            Ok(b) => b,
            Err(e) => panic!("build bootstrap failed: {e}"),
        };
        let bytes2 = match build_kkn1_bytes(&input) {
            Ok(b) => b,
            Err(e) => panic!("rebuild bootstrap failed: {e}"),
        };
        assert_eq!(bytes1, bytes2);
        assert!(
            (10_000..=32_000).contains(&bytes1.len()),
            "unexpected bootstrap norm.kkn1 size: {} bytes",
            bytes1.len()
        );
        let hdr = match verify_kkn1_bytes(&bytes1) {
            Ok(h) => h,
            Err(e) => panic!("verify bootstrap failed: {e}"),
        };
        assert_eq!(hdr.version, KKN1_VERSION);
        assert_eq!(hdr.flags, FLAG_BOOTSTRAP);
        assert_eq!(hdr.section_count, KKN1_ACTIVE_SECTIONS as u32);
    }

    #[test]
    fn empty_input_builds_and_verifies_cleanly() {
        let input = Kkn1BuildInput::default();
        let bytes = match build_kkn1_bytes(&input) {
            Ok(b) => b,
            Err(e) => panic!("build empty failed: {e}"),
        };
        let hdr = match verify_kkn1_bytes(&bytes) {
            Ok(h) => h,
            Err(e) => panic!("verify empty failed: {e}"),
        };
        assert_eq!(hdr.unigram_count, 0);
        assert_eq!(hdr.bigram_count, 0);
        assert_eq!(hdr.skeleton_count, 0);
    }

    #[test]
    fn schema_hashes_are_nonzero_and_distinct() {
        assert_ne!(CHAR_SCHEMA_HASH, 0);
        assert_ne!(DEASC_SCHEMA_HASH, 0);
        assert_ne!(NORM_SCHEMA_HASH, 0);
        assert_ne!(CHAR_SCHEMA_HASH, DEASC_SCHEMA_HASH);
        assert_ne!(CHAR_SCHEMA_HASH, NORM_SCHEMA_HASH);
        assert_ne!(DEASC_SCHEMA_HASH, NORM_SCHEMA_HASH);
    }

    #[test]
    fn rejects_invalid_inputs_at_build_time() {
        let mut dup_uni = Kkn1BuildInput::default();
        dup_uni.unigrams.push(UnigramInput {
            word: "ve".into(),
            logp: -1.0,
            casing_role: 0,
        });
        dup_uni.unigrams.push(UnigramInput {
            word: "ve".into(),
            logp: -2.0,
            casing_role: 0,
        });
        assert!(matches!(
            build_kkn1_bytes(&dup_uni),
            Err(CompilerError::InvalidLayout { format: "KKN1", .. })
        ));

        let mut too_many_targets = Kkn1BuildInput::default();
        too_many_targets.consonant_skeletons.push((
            "abc".into(),
            vec!["a".into(), "b".into(), "c".into(), "d".into(), "e".into()],
        ));
        assert!(matches!(
            build_kkn1_bytes(&too_many_targets),
            Err(CompilerError::InvalidLayout { format: "KKN1", .. })
        ));

        let mut nul_merge = Kkn1BuildInput::default();
        nul_merge
            .merges
            .push(("a\0b".into(), "c".into(), "abc".into()));
        assert!(matches!(
            build_kkn1_bytes(&nul_merge),
            Err(CompilerError::InvalidLayout { format: "KKN1", .. })
        ));
    }
}
