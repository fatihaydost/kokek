//! Zero-copy `KKN1` normalization model reader (`NormalizationModel`), header metadata
//! (`Kkn1Header`), and packed casing/role metadata (`CasingRole`).
//!
//! Implements `docs/specs/binary-formats.md` §5 and §6 byte-for-byte with zero external runtime
//! dependencies, `#![forbid(unsafe_code)]`, zero production `.unwrap()`/`.expect()`, and
//! `wasm32-unknown-unknown`-safe checked arithmetic.

use std::cmp::Ordering;
use std::fmt;
use std::iter::FusedIterator;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::sync::Arc;
#[cfg(feature = "embedded-model")]
use std::sync::OnceLock;

use kokek_core::{KokekError, Result};

/// 4-byte magic identifier at `bytes[0..4]`.
pub const KKN1_MAGIC: [u8; 4] = *b"KKN1";
/// Supported `KKN1` binary format version (`bytes[4..6]`).
pub const KKN1_VERSION: u16 = 1;
/// Exact fixed header byte length (8-byte aligned).
pub const KKN1_HEADER_LEN: usize = 256;
/// Total section descriptor slots in the 256-byte header (`S0..S7` active, `8..12` reserved).
pub const KKN1_SECTION_SLOTS: usize = 12;
/// Active section count in `KKN1` v1 (`S0..S7`).
pub const KKN1_ACTIVE_SECTIONS: usize = 8;

/// Header flag bit 0: set when the artifact carries deterministic synthetic bootstrap weights.
pub const FLAG_BOOTSTRAP: u16 = 0x0001;
const FLAG_KNOWN_MASK: u16 = FLAG_BOOTSTRAP;

/// Section index `S0`: Unigram log-probabilities + [`CasingRole`].
pub const SEC_UNIGRAM: usize = 0;
/// Section index `S1`: Pruned bigram Kneser-Ney lifts.
pub const SEC_BIGRAM: usize = 1;
/// Section index `S2`: Char-harmony Viterbi transition matrix + sparse `i16` weights.
pub const SEC_CHAR_HARMONY: usize = 2;
/// Section index `S3`: Foreign-keep sorted UTF-8 set + canonical mixed-case brand map.
pub const SEC_FOREIGN_BRAND: usize = 3;
/// Section index `S4`: Deasciifier perceptron dense `f32` + sparse `i16` weights.
pub const SEC_DEASC_PERCEPTRON: usize = 4;
/// Section index `S5`: Consonant-skeleton index (`u64` hash → up to 4 UTF-8 targets).
pub const SEC_CONSONANT_SKELETON: usize = 5;
/// Section index `S6`: Split (`lower -> "a b"`) & merge (`"left\0right" -> "merged"`) maps.
pub const SEC_SPLIT_MERGE: usize = 6;
/// Section index `S7`: Span-lattice normalizer perceptron dense `f32` + sparse `i16` weights.
pub const SEC_NORM_PERCEPTRON: usize = 7;

/// Maximum target words stored per consonant skeleton in `S5`.
pub const MAX_SKELETON_TARGETS: usize = 4;
/// Number of states in the `S2` char-harmony Viterbi transition matrix (`8 × 8 = 64`).
pub const CHAR_HARMONY_STATES: usize = 8;
/// Total transition entries in `S2` (`8 × 8 = 64`).
pub const CHAR_TRANSITION_COUNT: usize = CHAR_HARMONY_STATES * CHAR_HARMONY_STATES;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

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

/// Deterministic `const fn` FNV-1a-64 hash used for `KKN1` schema hashes.
#[inline]
pub const fn fnv1a_64(bytes: &[u8]) -> u64 {
    fnv1a_update(FNV_OFFSET, bytes)
}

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

/// Canonical initial v1 schema hash for `S2` char-harmony features.
pub const CHAR_SCHEMA_HASH: u64 =
    fnv1a_64(b"kokek:kkn1:char-harmony:v1|states=8|trans=64|hash=fnv1a64|quant=i16");
/// Canonical v2 schema hash for `S4` deasciifier perceptron features (`DEASC_DENSE_DIM = 23`).
pub const DEASC_SCHEMA_HASH: u64 = fnv1a_64(
    b"kokek:kkn1:deasc-perceptron:v2|dim=23|root_uni=1|secim=1|hash=fnv1a64|quant=i16+f32dense",
);
/// Canonical v2 schema hash for `S7` span-lattice normalizer features (`NORM_DENSE_DIM = 28`).
pub const NORM_SCHEMA_HASH: u64 =
    fnv1a_64(b"kokek:kkn1:norm-lattice:v2|dim=28|s4_sync=1|hash=fnv1a64|quant=i16+f32dense");

/// Canonical 64-bit hash for `S0` lowercase unigram keys.
#[inline]
pub const fn hash_unigram(lower_word: &str) -> u64 {
    let h = fnv1a_update(FNV_OFFSET, b"KNU1\0");
    mix64(fnv1a_update(h, lower_word.as_bytes()))
}

/// Canonical 64-bit hash for `S1` lowercase bigram keys `(prev_lower, curr_lower)`.
#[inline]
pub const fn hash_bigram(prev_lower: &str, curr_lower: &str) -> u64 {
    let h = fnv1a_update(FNV_OFFSET, b"KNB1\0");
    let h = fnv1a_update(h, prev_lower.as_bytes());
    let h = fnv1a_update(h, b"\0");
    mix64(fnv1a_update(h, curr_lower.as_bytes()))
}

/// Canonical 64-bit hash for `S5` ASCII consonant-skeleton keys.
#[inline]
pub const fn hash_skeleton(skeleton_ascii: &str) -> u64 {
    let h = fnv1a_update(FNV_OFFSET, b"KNS1\0");
    mix64(fnv1a_update(h, skeleton_ascii.as_bytes()))
}

/// Safe 8-byte aligned wrapper for static `include_bytes!` `KKN1` images.
#[cfg(feature = "embedded-model")]
#[repr(C, align(8))]
struct AlignedBytes<const N: usize>([u8; N]);

#[cfg(feature = "embedded-model")]
impl<const N: usize> AlignedBytes<N> {
    #[inline]
    const fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

#[cfg(feature = "embedded-model")]
static EMBEDDED_NORM_BYTES: AlignedBytes<{ include_bytes!("../data/norm.kkn1").len() }> =
    AlignedBytes(*include_bytes!("../data/norm.kkn1"));

#[cfg(feature = "embedded-model")]
const _: () = {
    let b = EMBEDDED_NORM_BYTES.as_bytes();
    assert!(b.len() >= KKN1_HEADER_LEN);
    assert!(b.len().is_multiple_of(8));
    assert!(b[0] == b'K' && b[1] == b'K' && b[2] == b'N' && b[3] == b'1');
    assert!(u16::from_le_bytes([b[4], b[5]]) == KKN1_VERSION);
    assert!(u32::from_le_bytes([b[12], b[13], b[14], b[15]]) as usize == b.len());
    assert!(
        u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]])
            == CHAR_SCHEMA_HASH
    );
    assert!(
        u64::from_le_bytes([b[24], b[25], b[26], b[27], b[28], b[29], b[30], b[31]])
            == DEASC_SCHEMA_HASH
    );
    assert!(
        u64::from_le_bytes([b[32], b[33], b[34], b[35], b[36], b[37], b[38], b[39]])
            == NORM_SCHEMA_HASH
    );
};

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut j = 0;
        while j < 8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
            j += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

#[inline]
fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    crc = !crc;
    for &b in bytes {
        crc = CRC32_TABLE[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

#[inline]
fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let end = off.checked_add(2)?;
    let b: [u8; 2] = buf.get(off..end)?.try_into().ok()?;
    Some(u16::from_le_bytes(b))
}

#[inline]
fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    let b: [u8; 4] = buf.get(off..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(b))
}

#[inline]
fn read_u64_le(buf: &[u8], off: usize) -> Option<u64> {
    let end = off.checked_add(8)?;
    let b: [u8; 8] = buf.get(off..end)?.try_into().ok()?;
    Some(u64::from_le_bytes(b))
}

#[inline]
fn read_f32_le(buf: &[u8], off: usize) -> Option<f32> {
    let end = off.checked_add(4)?;
    let b: [u8; 4] = buf.get(off..end)?.try_into().ok()?;
    Some(f32::from_le_bytes(b))
}

/// Packed 16-bit casing distribution and lexical role flags stored alongside every `S0` unigram.
///
/// Bit layout:
/// - Bits `0..4`: `lower_bucket` (4-bit quantized lowercase frequency bucket `0..=15`)
/// - Bits `4..8`: `title_bucket` (4-bit quantized Title-Case frequency bucket `0..=15`)
/// - Bits `8..12`: `upper_bucket` (4-bit quantized ALL-CAPS frequency bucket `0..=15`)
/// - Bit `12`: [`Self::FLAG_FOREIGN_KEEP`]
/// - Bit `13`: [`Self::FLAG_APOSTROPHE_PROPER`]
/// - Bit `14`: [`Self::FLAG_STOPWORD`]
/// - Bit `15`: [`Self::FLAG_ASCII_CLEAN`]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CasingRole(pub u16);

impl CasingRole {
    /// Bit 12: foreign/loan token preserved verbatim without Turkish diacritic restoration.
    pub const FLAG_FOREIGN_KEEP: u16 = 1 << 12;
    /// Bit 13: proper noun commonly taking a Turkish apostrophe before inflectional suffixes.
    pub const FLAG_APOSTROPHE_PROPER: u16 = 1 << 13;
    /// Bit 14: high-frequency Turkish function/stop word.
    pub const FLAG_STOPWORD: u16 = 1 << 14;
    /// Bit 15: canonical form contains only ASCII letters (no `çğışöü`).
    pub const FLAG_ASCII_CLEAN: u16 = 1 << 15;

    /// Constructs a [`CasingRole`] from 4-bit buckets (`0..=15`) and role flags (`bits 12..16`).
    #[inline]
    pub const fn new(lower_bucket: u8, title_bucket: u8, upper_bucket: u8, flags: u16) -> Self {
        let raw = (lower_bucket as u16 & 0x0F)
            | (((title_bucket as u16) & 0x0F) << 4)
            | (((upper_bucket as u16) & 0x0F) << 8)
            | (flags & 0xF000);
        Self(raw)
    }

    /// Wraps a raw packed `u16`.
    #[inline]
    pub const fn from_raw(raw: u16) -> Self {
        Self(raw)
    }

    /// Returns the raw packed `u16`.
    #[inline]
    pub const fn raw(self) -> u16 {
        self.0
    }

    /// Returns the 4-bit lowercase frequency bucket (`0..=15`, bits `0..4`).
    #[inline]
    pub const fn lower_bucket(self) -> u8 {
        (self.0 & 0x0F) as u8
    }

    /// Returns the 4-bit Title-Case frequency bucket (`0..=15`, bits `4..8`).
    #[inline]
    pub const fn title_bucket(self) -> u8 {
        ((self.0 >> 4) & 0x0F) as u8
    }

    /// Returns the 4-bit ALL-CAPS frequency bucket (`0..=15`, bits `8..12`).
    #[inline]
    pub const fn upper_bucket(self) -> u8 {
        ((self.0 >> 8) & 0x0F) as u8
    }

    /// Returns the high 4 role flag bits (`self.0 & 0xF000`).
    #[inline]
    pub const fn flags(self) -> u16 {
        self.0 & 0xF000
    }

    /// Returns `true` if [`Self::FLAG_FOREIGN_KEEP`] (bit 12) is set.
    #[inline]
    pub const fn is_foreign_keep(self) -> bool {
        (self.0 & Self::FLAG_FOREIGN_KEEP) != 0
    }

    /// Returns `true` if [`Self::FLAG_APOSTROPHE_PROPER`] (bit 13) is set.
    #[inline]
    pub const fn is_apostrophe_proper(self) -> bool {
        (self.0 & Self::FLAG_APOSTROPHE_PROPER) != 0
    }

    /// Returns `true` if [`Self::FLAG_STOPWORD`] (bit 14) is set.
    #[inline]
    pub const fn is_stopword(self) -> bool {
        (self.0 & Self::FLAG_STOPWORD) != 0
    }

    /// Returns `true` if [`Self::FLAG_ASCII_CLEAN`] (bit 15) is set.
    #[inline]
    pub const fn is_ascii_clean(self) -> bool {
        (self.0 & Self::FLAG_ASCII_CLEAN) != 0
    }
}

/// Parsed 256-byte `KKN1` file header (`bytes[0..256]`).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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

#[derive(Clone, Copy, Debug, Default)]
struct RadixMeta {
    entry_count: usize,
    radix_bits: u8,
    sb_shift: u8,
    sb_off: usize,
    rel_off: usize,
    entries_off: usize,
}

impl RadixMeta {
    #[inline]
    fn parse(
        bytes: &[u8],
        base: usize,
        len: usize,
        expected_entries: u32,
        tag_mask: u64,
        full_verify: bool,
    ) -> Result<Self> {
        let Some(sec) = bytes.get(
            base..base.checked_add(len).ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "radix slice overflow",
            })?,
        ) else {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "radix slice out of bounds",
            });
        };
        if sec.len() < 16 {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "radix table shorter than 16-byte subheader",
            });
        }
        let entry_count = read_u32_le(sec, 0).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read radix entry_count",
        })?;
        if entry_count != expected_entries {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "radix entry_count disagrees with header",
            });
        }
        let radix_bits = sec[4];
        let sb_shift = sec[5];
        let expected_sb_shift = if radix_bits >= 6 { 6 } else { radix_bits };
        if radix_bits > 16 || sb_shift != expected_sb_shift {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "invalid radix_bits or sb_shift",
            });
        }
        if sec[6..16].iter().any(|&b| b != 0) {
            return Err(KokekError::InvalidLayout {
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
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "superblocks size overflow",
            })?;
        let sb_end = sb_off
            .checked_add(sb_bytes)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "superblocks end overflow",
            })?;
        let rel_off = sb_end
            .checked_next_multiple_of(8)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "rel_off alignment overflow",
            })?;
        let rel_bytes = num_buckets
            .checked_mul(2)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "rel_offsets size overflow",
            })?;
        let rel_end = rel_off
            .checked_add(rel_bytes)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "rel_offsets end overflow",
            })?;
        let entries_off = rel_end
            .checked_next_multiple_of(8)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "entries_off alignment overflow",
            })?;
        let entries_bytes =
            (entry_count as usize)
                .checked_mul(8)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "entries size overflow",
                })?;
        let total_expected =
            entries_off
                .checked_add(entries_bytes)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "radix table total length overflow",
                })?;
        if sec.len() != total_expected {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "radix table byte length mismatch",
            });
        }

        if full_verify {
            if sec[sb_end..rel_off].iter().any(|&b| b != 0)
                || sec[rel_end..entries_off].iter().any(|&b| b != 0)
            {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "non-zero padding in radix table",
                });
            }
            if read_u32_le(sec, sb_off) != Some(0) {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "radix superblocks[0] != 0",
                });
            }
            if read_u32_le(sec, sb_off + num_sb * 4) != Some(entry_count) {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "radix final superblock != entry_count",
                });
            }

            let mut prev = 0u32;
            for sb in 0..num_sb {
                let sb_base =
                    read_u32_le(sec, sb_off + sb * 4).ok_or(KokekError::InvalidLayout {
                        format: "KKN1",
                        detail: "superblock read out of bounds",
                    })?;
                if sb_base < prev {
                    return Err(KokekError::InvalidLayout {
                        format: "KKN1",
                        detail: "non-monotonic radix superblocks",
                    });
                }
                let b0 = sb * sb_span;
                if read_u16_le(sec, rel_off + b0 * 2) != Some(0) {
                    return Err(KokekError::InvalidLayout {
                        format: "KKN1",
                        detail: "rel_offsets[sb * sb_span] != 0",
                    });
                }
                for j in 0..sb_span {
                    let b = b0 + j;
                    let rel =
                        read_u16_le(sec, rel_off + b * 2).ok_or(KokekError::InvalidLayout {
                            format: "KKN1",
                            detail: "rel_offset read out of bounds",
                        })?;
                    let start =
                        sb_base
                            .checked_add(u32::from(rel))
                            .ok_or(KokekError::InvalidLayout {
                                format: "KKN1",
                                detail: "bucket offset overflow",
                            })?;
                    if start < prev || start > entry_count {
                        return Err(KokekError::InvalidLayout {
                            format: "KKN1",
                            detail: "non-monotonic radix bucket offsets",
                        });
                    }
                    let end = if j + 1 < sb_span {
                        let next_rel = read_u16_le(sec, rel_off + (b + 1) * 2).ok_or(
                            KokekError::InvalidLayout {
                                format: "KKN1",
                                detail: "next rel_offset read out of bounds",
                            },
                        )?;
                        sb_base.checked_add(u32::from(next_rel)).ok_or(
                            KokekError::InvalidLayout {
                                format: "KKN1",
                                detail: "next bucket offset overflow",
                            },
                        )?
                    } else {
                        read_u32_le(sec, sb_off + (sb + 1) * 4).ok_or(
                            KokekError::InvalidLayout {
                                format: "KKN1",
                                detail: "next superblock read out of bounds",
                            },
                        )?
                    };
                    if end < start || end > entry_count {
                        return Err(KokekError::InvalidLayout {
                            format: "KKN1",
                            detail: "invalid radix bucket end",
                        });
                    }
                    let mut prev_tag: Option<u64> = None;
                    for idx in (start as usize)..(end as usize) {
                        let entry = read_u64_le(sec, entries_off + idx * 8).ok_or(
                            KokekError::InvalidLayout {
                                format: "KKN1",
                                detail: "entry read out of bounds",
                            },
                        )?;
                        let tag = entry & tag_mask;
                        if let Some(pt) = prev_tag
                            && tag <= pt
                        {
                            return Err(KokekError::InvalidLayout {
                                format: "KKN1",
                                detail: "radix bucket entries not strictly ascending",
                            });
                        }
                        prev_tag = Some(tag);
                    }
                    prev = start;
                }
            }
        }

        Ok(Self {
            entry_count: entry_count as usize,
            radix_bits,
            sb_shift,
            sb_off: base + sb_off,
            rel_off: base + rel_off,
            entries_off: base + entries_off,
        })
    }

    #[inline(always)]
    fn probe(&self, bytes: &[u8], h: u64, payload_mask: u64) -> Option<u32> {
        if self.entry_count == 0 {
            return None;
        }
        let b = if self.radix_bits == 0 {
            0usize
        } else {
            (h >> (64 - u32::from(self.radix_bits))) as usize
        };
        let sb = b >> self.sb_shift;
        let sb_base = read_u32_le(bytes, self.sb_off + sb * 4)? as usize;
        let start = sb_base.checked_add(usize::from(read_u16_le(bytes, self.rel_off + b * 2)?))?;
        let sb_mask = (1usize << self.sb_shift) - 1;
        let end = if (b & sb_mask) != sb_mask {
            sb_base.checked_add(usize::from(read_u16_le(bytes, self.rel_off + (b + 1) * 2)?))?
        } else {
            read_u32_le(bytes, self.sb_off + (sb + 1) * 4)? as usize
        };
        if start >= end || end > self.entry_count {
            return None;
        }
        let target_hi = (h << self.radix_bits) & !payload_mask;
        let entries_bytes = bytes.get(self.entries_off + start * 8..self.entries_off + end * 8)?;
        for chunk in entries_bytes.as_chunks::<8>().0 {
            let entry = u64::from_le_bytes(*chunk);
            if entry >= target_hi {
                return if (entry ^ target_hi) <= payload_mask {
                    Some((entry & payload_mask) as u32)
                } else {
                    None
                };
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct S3Meta {
    foreign_count: usize,
    brand_count: usize,
    f_offs_base: usize,
    bk_offs_base: usize,
    bv_offs_base: usize,
    f_pool_base: usize,
    f_pool_len: usize,
    bk_pool_base: usize,
    bk_pool_len: usize,
    bv_pool_base: usize,
    bv_pool_len: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct S5Meta {
    skeleton_count: usize,
    target_count: usize,
    keys_base: usize,
    tstarts_base: usize,
    toffs_base: usize,
    pool_base: usize,
    pool_len: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct S6Meta {
    split_count: usize,
    merge_count: usize,
    sk_offs_base: usize,
    sv_offs_base: usize,
    mk_offs_base: usize,
    mv_offs_base: usize,
    sk_pool_base: usize,
    sk_pool_len: usize,
    sv_pool_base: usize,
    sv_pool_len: usize,
    mk_pool_base: usize,
    mk_pool_len: usize,
    mv_pool_base: usize,
    mv_pool_len: usize,
}

fn validate_string_offsets(
    sec: &[u8],
    offs_base: usize,
    count: usize,
    pool: &str,
    require_strictly_sorted: bool,
    require_single_nul: bool,
) -> Result<()> {
    if read_u32_le(sec, offs_base) != Some(0) {
        return Err(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "string offset table[0] != 0",
        });
    }
    let pool_len = pool.len();
    let mut prev_off = 0usize;
    let mut prev_str: Option<&str> = None;
    for i in 0..count {
        let next_off =
            read_u32_le(sec, offs_base + (i + 1) * 4).ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "string offset read out of bounds",
            })? as usize;
        if next_off < prev_off || next_off > pool_len {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "non-monotonic or out-of-bounds string offset",
            });
        }
        if !pool.is_char_boundary(prev_off) || !pool.is_char_boundary(next_off) {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "string offset not on UTF-8 char boundary",
            });
        }
        let s = &pool[prev_off..next_off];
        if s.is_empty() {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "empty entry in string pool",
            });
        }
        if require_single_nul
            && (s.as_bytes().iter().filter(|&&b| b == 0).count() != 1
                || s.starts_with('\0')
                || s.ends_with('\0'))
        {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "merge key must contain exactly one interior NUL separator",
            });
        }
        if require_strictly_sorted {
            if let Some(ps) = prev_str
                && s.as_bytes().cmp(ps.as_bytes()) != Ordering::Greater
            {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "string table entries not strictly ascending",
                });
            }
            prev_str = Some(s);
        }
        prev_off = next_off;
    }
    if prev_off != pool_len {
        return Err(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "final string offset != pool length",
        });
    }
    Ok(())
}

#[inline]
fn cmp_pair_key(stored: &[u8], left: &[u8], right: &[u8]) -> Ordering {
    let mut s_it = stored.iter().copied();
    let mut q_it = left
        .iter()
        .copied()
        .chain(std::iter::once(0u8))
        .chain(right.iter().copied());
    loop {
        match (s_it.next(), q_it.next()) {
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

#[derive(Clone)]
enum ModelBytes {
    Static(&'static [u8]),
    Owned(Arc<Vec<u8>>),
}

impl ModelBytes {
    #[inline]
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Static(b) => b,
            Self::Owned(b) => b.as_slice(),
        }
    }
}

/// Zero-heap stack iterator over consonant-skeleton target words yielded by
/// [`NormalizationModel::consonant_skeleton_candidates`].
#[derive(Clone)]
pub struct SkeletonIter<'a> {
    bytes: &'a [u8],
    toffs_base: usize,
    pool_base: usize,
    pool_len: usize,
    cur: usize,
    end: usize,
}

impl<'a> SkeletonIter<'a> {
    #[inline]
    const fn empty() -> Self {
        Self {
            bytes: &[],
            toffs_base: 0,
            pool_base: 0,
            pool_len: 0,
            cur: 0,
            end: 0,
        }
    }
}

impl<'a> Iterator for SkeletonIter<'a> {
    type Item = &'a str;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.cur >= self.end {
            return None;
        }
        let idx = self.cur;
        self.cur += 1;
        let start = read_u32_le(self.bytes, self.toffs_base + idx * 4)? as usize;
        let stop = read_u32_le(self.bytes, self.toffs_base + (idx + 1) * 4)? as usize;
        if start > stop || stop > self.pool_len {
            return None;
        }
        let slice = self
            .bytes
            .get(self.pool_base + start..self.pool_base + stop)?;
        std::str::from_utf8(slice).ok()
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.end.saturating_sub(self.cur);
        (rem, Some(rem))
    }
}

impl ExactSizeIterator for SkeletonIter<'_> {
    #[inline]
    fn len(&self) -> usize {
        self.end.saturating_sub(self.cur)
    }
}

impl FusedIterator for SkeletonIter<'_> {}

impl fmt::Debug for SkeletonIter<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SkeletonIter")
            .field("remaining", &self.len())
            .finish()
    }
}

/// Zero-copy, immutable, `Clone + Send + Sync` reader for `KKN1` normalization models (`norm.kkn1`).
///
/// Supports both compile-time embedded models (`NormalizationModel::embedded`, gated by the
/// `embedded-model` Cargo feature) and fully validated external images ([`Self::from_static`],
/// [`Self::from_vec`], `NormalizationModel::from_file`).
#[derive(Clone)]
pub struct NormalizationModel {
    bytes: ModelBytes,
    header: Kkn1Header,
    s0: RadixMeta,
    s1: RadixMeta,
    s2_radix: RadixMeta,
    char_transitions: [f32; CHAR_TRANSITION_COUNT],
    s3: S3Meta,
    deasc_dense: Arc<[f32]>,
    s4_radix: RadixMeta,
    s5: S5Meta,
    s6: S6Meta,
    norm_dense: Arc<[f32]>,
    s7_radix: RadixMeta,
}

impl fmt::Debug for NormalizationModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NormalizationModel")
            .field("version", &self.header.version)
            .field("flags", &self.header.flags)
            .field("total_bytes", &self.header.total_bytes)
            .field("unigrams", &self.header.unigram_count)
            .field("bigrams", &self.header.bigram_count)
            .field("crc32", &format_args!("0x{:08x}", self.header.crc32))
            .finish()
    }
}

impl NormalizationModel {
    #[cfg(feature = "embedded-model")]
    fn empty_fallback() -> Self {
        Self {
            bytes: ModelBytes::Static(&[]),
            header: Kkn1Header {
                version: KKN1_VERSION,
                flags: 0,
                crc32: 0,
                total_bytes: 0,
                char_schema_hash: CHAR_SCHEMA_HASH,
                deasc_schema_hash: DEASC_SCHEMA_HASH,
                norm_schema_hash: NORM_SCHEMA_HASH,
                uni_logp_min: -12.0,
                uni_logp_max: 0.0,
                bi_scale: 1.0,
                bi_missing_penalty: -1.5,
                char_scale: 1.0,
                deasc_scale: 1.0,
                norm_scale: 1.0,
                unigram_count: 0,
                bigram_count: 0,
                char_weight_count: 0,
                foreign_keep_count: 0,
                brand_count: 0,
                deasc_dense_count: 0,
                deasc_sparse_count: 0,
                skeleton_count: 0,
                skeleton_target_count: 0,
                split_count: 0,
                merge_count: 0,
                norm_dense_count: 0,
                norm_sparse_count: 0,
                section_count: KKN1_ACTIVE_SECTIONS as u32,
                sections: [(0, 0); KKN1_SECTION_SLOTS],
            },
            s0: RadixMeta::default(),
            s1: RadixMeta::default(),
            s2_radix: RadixMeta::default(),
            char_transitions: [0.0; CHAR_TRANSITION_COUNT],
            s3: S3Meta::default(),
            deasc_dense: Arc::from([]),
            s4_radix: RadixMeta::default(),
            s5: S5Meta::default(),
            s6: S6Meta::default(),
            norm_dense: Arc::from([]),
            s7_radix: RadixMeta::default(),
        }
    }

    /// Returns a `&'static` reference to the compile-time embedded `norm.kkn1` model.
    ///
    /// In release builds, attaches in `O(1)` (`< 1 ms`) relying on compile-time header invariants;
    /// in debug builds (`#[cfg(debug_assertions)]`), runs full IEEE CRC-32 and structural layout
    /// validation on first access.
    #[cfg(feature = "embedded-model")]
    pub fn embedded() -> &'static Self {
        static EMBEDDED: OnceLock<NormalizationModel> = OnceLock::new();
        EMBEDDED.get_or_init(|| {
            match Self::parse_inner(
                ModelBytes::Static(EMBEDDED_NORM_BYTES.as_bytes()),
                cfg!(debug_assertions),
            ) {
                Ok(model) => model,
                Err(err) => {
                    debug_assert!(false, "embedded norm.kkn1 failed validation: {err}");
                    Self::empty_fallback()
                }
            }
        })
    }

    /// Validates and attaches a `'static` `KKN1` byte slice with zero payload copying.
    ///
    /// Always verifies magic, version, header alignment/bounds, schema hashes, full IEEE CRC-32,
    /// and internal section invariants.
    pub fn from_static(bytes: &'static [u8]) -> Result<Self> {
        Self::parse_inner(ModelBytes::Static(bytes), true)
    }

    /// Validates and wraps an owned `Vec<u8>` containing a `KKN1` image.
    ///
    /// Always verifies magic, version, header alignment/bounds, schema hashes, full IEEE CRC-32,
    /// and internal section invariants.
    pub fn from_vec(bytes: Vec<u8>) -> Result<Self> {
        Self::parse_inner(ModelBytes::Owned(Arc::new(bytes)), true)
    }

    /// Reads and fully validates a `KKN1` file from disk.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let raw = std::fs::read(path)?;
        Self::from_vec(raw)
    }

    fn parse_inner(backing: ModelBytes, full_verify: bool) -> Result<Self> {
        let bytes = backing.as_slice();
        if bytes.len() < 8 {
            return Err(KokekError::TruncatedData {
                format: "KKN1",
                expected_min: KKN1_HEADER_LEN,
                actual: bytes.len(),
            });
        }
        let found_magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
        if found_magic != KKN1_MAGIC {
            return Err(KokekError::InvalidMagic {
                expected: KKN1_MAGIC,
                found: found_magic,
            });
        }
        let version = read_u16_le(bytes, 4).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read version",
        })?;
        if version != KKN1_VERSION {
            return Err(KokekError::UnsupportedVersion {
                format: "KKN1",
                found: version,
                supported: KKN1_VERSION,
            });
        }
        if bytes.len() < KKN1_HEADER_LEN {
            return Err(KokekError::TruncatedData {
                format: "KKN1",
                expected_min: KKN1_HEADER_LEN,
                actual: bytes.len(),
            });
        }

        let flags = read_u16_le(bytes, 6).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read flags",
        })?;
        let crc32_expected = read_u32_le(bytes, 8).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read crc32",
        })?;
        let total_bytes = read_u32_le(bytes, 12).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read total_bytes",
        })?;
        if (total_bytes as usize) > bytes.len() {
            return Err(KokekError::TruncatedData {
                format: "KKN1",
                expected_min: total_bytes as usize,
                actual: bytes.len(),
            });
        }
        if (total_bytes as usize) < KKN1_HEADER_LEN
            || !(total_bytes as usize).is_multiple_of(8)
            || (total_bytes as usize) != bytes.len()
        {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "invalid total_bytes or trailing bytes",
            });
        }

        let char_schema_hash = read_u64_le(bytes, 16).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read char_schema_hash",
        })?;
        if char_schema_hash != CHAR_SCHEMA_HASH {
            return Err(KokekError::SchemaMismatch {
                model: "kkn1-char",
                expected: CHAR_SCHEMA_HASH,
                found: char_schema_hash,
            });
        }
        let deasc_schema_hash = read_u64_le(bytes, 24).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read deasc_schema_hash",
        })?;
        if deasc_schema_hash != DEASC_SCHEMA_HASH {
            return Err(KokekError::SchemaMismatch {
                model: "kkn1-deasc",
                expected: DEASC_SCHEMA_HASH,
                found: deasc_schema_hash,
            });
        }
        let norm_schema_hash = read_u64_le(bytes, 32).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read norm_schema_hash",
        })?;
        if norm_schema_hash != NORM_SCHEMA_HASH {
            return Err(KokekError::SchemaMismatch {
                model: "kkn1-norm",
                expected: NORM_SCHEMA_HASH,
                found: norm_schema_hash,
            });
        }

        if (flags & !FLAG_KNOWN_MASK) != 0 {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "unknown header flags",
            });
        }
        let uni_logp_min = read_f32_le(bytes, 40).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read uni_logp_min",
        })?;
        let uni_logp_max = read_f32_le(bytes, 44).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read uni_logp_max",
        })?;
        if !uni_logp_min.is_finite()
            || !uni_logp_max.is_finite()
            || uni_logp_max < uni_logp_min
            || !(uni_logp_max - uni_logp_min).is_finite()
        {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "invalid unigram logp range",
            });
        }
        let bi_scale = read_f32_le(bytes, 48).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read bi_scale",
        })?;
        let bi_missing_penalty = read_f32_le(bytes, 52).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read bi_missing_penalty",
        })?;
        let char_scale = read_f32_le(bytes, 56).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read char_scale",
        })?;
        let deasc_scale = read_f32_le(bytes, 60).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read deasc_scale",
        })?;
        let norm_scale = read_f32_le(bytes, 64).ok_or(KokekError::InvalidLayout {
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
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "invalid scale or penalty in header",
            });
        }

        let unigram_count = read_u32_le(bytes, 68).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read unigram_count",
        })?;
        let bigram_count = read_u32_le(bytes, 72).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read bigram_count",
        })?;
        let char_weight_count = read_u32_le(bytes, 76).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read char_weight_count",
        })?;
        let foreign_keep_count = read_u32_le(bytes, 80).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read foreign_keep_count",
        })?;
        let brand_count = read_u32_le(bytes, 84).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read brand_count",
        })?;
        let deasc_dense_count = read_u32_le(bytes, 88).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read deasc_dense_count",
        })?;
        let deasc_sparse_count = read_u32_le(bytes, 92).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read deasc_sparse_count",
        })?;
        let skeleton_count = read_u32_le(bytes, 96).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read skeleton_count",
        })?;
        let skeleton_target_count = read_u32_le(bytes, 100).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read skeleton_target_count",
        })?;
        let split_count = read_u32_le(bytes, 104).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read split_count",
        })?;
        let merge_count = read_u32_le(bytes, 108).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read merge_count",
        })?;
        let norm_dense_count = read_u32_le(bytes, 112).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read norm_dense_count",
        })?;
        let norm_sparse_count = read_u32_le(bytes, 116).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read norm_sparse_count",
        })?;
        let section_count = read_u32_le(bytes, 120).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read section_count",
        })?;
        if section_count != KKN1_ACTIVE_SECTIONS as u32 {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "unsupported section_count (expected 8)",
            });
        }
        if bytes[124..160].iter().any(|&b| b != 0) {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "non-zero reserved bytes in header",
            });
        }

        let mut sections = [(0u32, 0u32); KKN1_SECTION_SLOTS];
        let mut prev_end = KKN1_HEADER_LEN;
        for (i, slot) in sections.iter_mut().enumerate() {
            let base = 160 + i * 8;
            let off = read_u32_le(bytes, base).ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "cannot read section offset",
            })?;
            let len = read_u32_le(bytes, base + 4).ok_or(KokekError::InvalidLayout {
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
                    return Err(KokekError::InvalidLayout {
                        format: "KKN1",
                        detail: "misaligned, out-of-order, or overlapping section descriptor",
                    });
                }
                let end = off_u.checked_add(len_u).ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "section end overflow",
                })?;
                if end > bytes.len() {
                    return Err(KokekError::InvalidLayout {
                        format: "KKN1",
                        detail: "section descriptor exceeds total_bytes",
                    });
                }
                prev_end = end;
            } else if off != 0 || len != 0 {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "unused section slot must be (0, 0)",
                });
            }
        }

        if full_verify {
            let crc32_actual = crc32_update(crc32_update(0, &bytes[0..8]), &bytes[12..]);
            if crc32_actual != crc32_expected {
                return Err(KokekError::CorruptChecksum {
                    format: "KKN1",
                    expected: crc32_expected,
                    actual: crc32_actual,
                });
            }
        }

        // S0: Unigram + CasingRole.
        let (s0_off, s0_len) = sections[SEC_UNIGRAM];
        let s0 = RadixMeta::parse(
            bytes,
            s0_off as usize,
            s0_len as usize,
            unigram_count,
            !0x00FF_FFFF,
            full_verify,
        )?;

        // S1: Bigram Lift.
        let (s1_off, s1_len) = sections[SEC_BIGRAM];
        let s1 = RadixMeta::parse(
            bytes,
            s1_off as usize,
            s1_len as usize,
            bigram_count,
            !0xFFFF,
            full_verify,
        )?;

        // S2: Char-Harmony Viterbi.
        let (s2_off, s2_len) = sections[SEC_CHAR_HARMONY];
        let s2_off_u = s2_off as usize;
        let s2_len_u = s2_len as usize;
        let trans_bytes = CHAR_TRANSITION_COUNT * 4;
        if s2_len_u < trans_bytes {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S2 shorter than 64-float transition matrix",
            });
        }
        let mut char_transitions = [0.0f32; CHAR_TRANSITION_COUNT];
        for (i, slot) in char_transitions.iter_mut().enumerate() {
            let v = read_f32_le(bytes, s2_off_u + i * 4).ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S2 transition read failed",
            })?;
            if !v.is_finite() {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "non-finite S2 char transition",
                });
            }
            *slot = v;
        }
        let s2_radix = RadixMeta::parse(
            bytes,
            s2_off_u + trans_bytes,
            s2_len_u - trans_bytes,
            char_weight_count,
            !0xFFFF,
            full_verify,
        )?;

        // S3: Foreign-Keep Set + Canonical Brand Map.
        let (s3_off, s3_len) = sections[SEC_FOREIGN_BRAND];
        let s3 = Self::parse_s3(
            bytes,
            s3_off as usize,
            s3_len as usize,
            foreign_keep_count,
            brand_count,
            full_verify,
        )?;

        // S4: Deasciifier Perceptron (dense f32 + sparse i16).
        let (s4_off, s4_len) = sections[SEC_DEASC_PERCEPTRON];
        let (deasc_dense, s4_radix) = Self::parse_dense_plus_sparse(
            bytes,
            s4_off as usize,
            s4_len as usize,
            deasc_dense_count,
            deasc_sparse_count,
            full_verify,
        )?;

        // S5: Consonant-Skeleton Index.
        let (s5_off, s5_len) = sections[SEC_CONSONANT_SKELETON];
        let s5 = Self::parse_s5(
            bytes,
            s5_off as usize,
            s5_len as usize,
            skeleton_count,
            skeleton_target_count,
            full_verify,
        )?;

        // S6: Split & Merge Maps.
        let (s6_off, s6_len) = sections[SEC_SPLIT_MERGE];
        let s6 = Self::parse_s6(
            bytes,
            s6_off as usize,
            s6_len as usize,
            split_count,
            merge_count,
            full_verify,
        )?;

        // S7: Span-Lattice Normalizer Perceptron (dense f32 + sparse i16).
        let (s7_off, s7_len) = sections[SEC_NORM_PERCEPTRON];
        let (norm_dense, s7_radix) = Self::parse_dense_plus_sparse(
            bytes,
            s7_off as usize,
            s7_len as usize,
            norm_dense_count,
            norm_sparse_count,
            full_verify,
        )?;

        let header = Kkn1Header {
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
        };

        Ok(Self {
            bytes: backing,
            header,
            s0,
            s1,
            s2_radix,
            char_transitions,
            s3,
            deasc_dense,
            s4_radix,
            s5,
            s6,
            norm_dense,
            s7_radix,
        })
    }

    fn parse_dense_plus_sparse(
        bytes: &[u8],
        base: usize,
        len: usize,
        expected_dense: u32,
        expected_sparse: u32,
        full_verify: bool,
    ) -> Result<(Arc<[f32]>, RadixMeta)> {
        let sec = bytes
            .get(base..base + len)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "perceptron section out of bounds",
            })?;
        if sec.len() < 8 {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "perceptron section shorter than 8-byte subheader",
            });
        }
        let dense_count = read_u32_le(sec, 0).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read dense_count",
        })?;
        if dense_count != expected_dense || read_u32_le(sec, 4) != Some(0) {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "perceptron subheader mismatch or non-zero reserved",
            });
        }
        let dc = dense_count as usize;
        let dense_bytes = dc.checked_mul(4).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "dense_bytes overflow",
        })?;
        let dense_end = 8usize
            .checked_add(dense_bytes)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "dense_end overflow",
            })?;
        let radix_rel = dense_end
            .checked_next_multiple_of(8)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "radix alignment overflow",
            })?;
        if sec.len() < radix_rel {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "perceptron section truncated before radix table",
            });
        }
        if full_verify && sec[dense_end..radix_rel].iter().any(|&b| b != 0) {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "non-zero padding after dense weights",
            });
        }
        let mut dense = Vec::with_capacity(dc);
        for i in 0..dc {
            let w = read_f32_le(sec, 8 + i * 4).ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "dense f32 read out of bounds",
            })?;
            if !w.is_finite() {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "non-finite dense perceptron weight",
                });
            }
            dense.push(w);
        }
        let radix = RadixMeta::parse(
            bytes,
            base + radix_rel,
            len - radix_rel,
            expected_sparse,
            !0xFFFF,
            full_verify,
        )?;
        Ok((Arc::from(dense), radix))
    }

    fn parse_s3(
        bytes: &[u8],
        base: usize,
        len: usize,
        expected_foreign: u32,
        expected_brands: u32,
        full_verify: bool,
    ) -> Result<S3Meta> {
        let sec = bytes
            .get(base..base + len)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S3 out of bounds",
            })?;
        if sec.len() < 24 {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S3 shorter than 24-byte subheader",
            });
        }
        let fc_u32 = read_u32_le(sec, 0).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S3 foreign_count",
        })?;
        let bc_u32 = read_u32_le(sec, 4).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S3 brand_count",
        })?;
        let f_pool_len = read_u32_le(sec, 8).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S3 foreign_pool_len",
        })? as usize;
        let bk_pool_len = read_u32_le(sec, 12).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S3 brand_key_pool_len",
        })? as usize;
        let bv_pool_len = read_u32_le(sec, 16).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S3 brand_val_pool_len",
        })? as usize;
        if fc_u32 != expected_foreign
            || bc_u32 != expected_brands
            || read_u32_le(sec, 20) != Some(0)
        {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S3 subheader mismatch or non-zero reserved",
            });
        }
        let fc = fc_u32 as usize;
        let bc = bc_u32 as usize;
        let f_offs_rel = 24usize;
        let bk_offs_rel = f_offs_rel
            .checked_add(fc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S3 foreign_offs overflow",
                },
            )?)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S3 bk_offs_rel overflow",
            })?;
        let bv_offs_rel = bk_offs_rel
            .checked_add(bc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S3 brand_key_offs overflow",
                },
            )?)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S3 bv_offs_rel overflow",
            })?;
        let f_pool_rel = bv_offs_rel
            .checked_add(bc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S3 brand_val_offs overflow",
                },
            )?)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S3 f_pool_rel overflow",
            })?;
        let bk_pool_rel = f_pool_rel
            .checked_add(f_pool_len)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S3 bk_pool_rel overflow",
            })?;
        let bv_pool_rel =
            bk_pool_rel
                .checked_add(bk_pool_len)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S3 bv_pool_rel overflow",
                })?;
        let unpadded_end =
            bv_pool_rel
                .checked_add(bv_pool_len)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S3 end overflow",
                })?;
        let padded_end =
            unpadded_end
                .checked_next_multiple_of(8)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S3 padded end overflow",
                })?;
        if sec.len() != padded_end {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S3 section byte length mismatch",
            });
        }
        if full_verify {
            if sec[unpadded_end..padded_end].iter().any(|&b| b != 0) {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S3 non-zero padding",
                });
            }
            let f_pool = std::str::from_utf8(&sec[f_pool_rel..bk_pool_rel]).map_err(|_| {
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "invalid UTF-8 in S3 foreign_pool",
                }
            })?;
            let bk_pool = std::str::from_utf8(&sec[bk_pool_rel..bv_pool_rel]).map_err(|_| {
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "invalid UTF-8 in S3 brand_key_pool",
                }
            })?;
            let bv_pool = std::str::from_utf8(&sec[bv_pool_rel..unpadded_end]).map_err(|_| {
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "invalid UTF-8 in S3 brand_val_pool",
                }
            })?;
            validate_string_offsets(sec, f_offs_rel, fc, f_pool, true, false)?;
            validate_string_offsets(sec, bk_offs_rel, bc, bk_pool, true, false)?;
            validate_string_offsets(sec, bv_offs_rel, bc, bv_pool, false, false)?;
        }

        Ok(S3Meta {
            foreign_count: fc,
            brand_count: bc,
            f_offs_base: base + f_offs_rel,
            bk_offs_base: base + bk_offs_rel,
            bv_offs_base: base + bv_offs_rel,
            f_pool_base: base + f_pool_rel,
            f_pool_len,
            bk_pool_base: base + bk_pool_rel,
            bk_pool_len,
            bv_pool_base: base + bv_pool_rel,
            bv_pool_len,
        })
    }

    fn parse_s5(
        bytes: &[u8],
        base: usize,
        len: usize,
        expected_k: u32,
        expected_t: u32,
        full_verify: bool,
    ) -> Result<S5Meta> {
        let sec = bytes
            .get(base..base + len)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S5 out of bounds",
            })?;
        if sec.len() < 16 {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S5 shorter than 16-byte subheader",
            });
        }
        let k_u32 = read_u32_le(sec, 0).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S5 skeleton_count",
        })?;
        let t_u32 = read_u32_le(sec, 4).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S5 target_count",
        })?;
        let pool_len = read_u32_le(sec, 8).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S5 pool_len",
        })? as usize;
        if k_u32 != expected_k || t_u32 != expected_t || read_u32_le(sec, 12) != Some(0) {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S5 subheader mismatch or non-zero reserved",
            });
        }
        let k = k_u32 as usize;
        let t = t_u32 as usize;
        let keys_rel = 16usize;
        let tstarts_rel = keys_rel
            .checked_add(k.checked_mul(8).ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S5 keys overflow",
            })?)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S5 tstarts_rel overflow",
            })?;
        let toffs_rel = tstarts_rel
            .checked_add(k.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S5 tstarts overflow",
                },
            )?)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S5 toffs_rel overflow",
            })?;
        let pool_rel = toffs_rel
            .checked_add(t.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S5 toffs overflow",
                },
            )?)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S5 pool_rel overflow",
            })?;
        let unpadded_end = pool_rel
            .checked_add(pool_len)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S5 end overflow",
            })?;
        let padded_end =
            unpadded_end
                .checked_next_multiple_of(8)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S5 padded end overflow",
                })?;
        if sec.len() != padded_end {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S5 section byte length mismatch",
            });
        }
        if full_verify {
            if sec[unpadded_end..padded_end].iter().any(|&b| b != 0) {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S5 non-zero padding",
                });
            }
            let mut prev_key: Option<u64> = None;
            for i in 0..k {
                let key = read_u64_le(sec, keys_rel + i * 8).ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S5 key read failed",
                })?;
                if let Some(pk) = prev_key
                    && key <= pk
                {
                    return Err(KokekError::InvalidLayout {
                        format: "KKN1",
                        detail: "S5 keys not strictly ascending",
                    });
                }
                prev_key = Some(key);
            }
            if read_u32_le(sec, tstarts_rel) != Some(0)
                || read_u32_le(sec, tstarts_rel + k * 4) != Some(t_u32)
            {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S5 target_starts endpoints mismatch",
                });
            }
            let mut prev_ts = 0u32;
            for i in 0..k {
                let next_ts = read_u32_le(sec, tstarts_rel + (i + 1) * 4).ok_or(
                    KokekError::InvalidLayout {
                        format: "KKN1",
                        detail: "S5 target_starts read failed",
                    },
                )?;
                let count_i = next_ts
                    .checked_sub(prev_ts)
                    .ok_or(KokekError::InvalidLayout {
                        format: "KKN1",
                        detail: "S5 target_starts not monotonic",
                    })?;
                if count_i == 0 || (count_i as usize) > MAX_SKELETON_TARGETS || next_ts > t_u32 {
                    return Err(KokekError::InvalidLayout {
                        format: "KKN1",
                        detail: "S5 skeleton target count outside 1..=4",
                    });
                }
                prev_ts = next_ts;
            }
            let pool = std::str::from_utf8(&sec[pool_rel..unpadded_end]).map_err(|_| {
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "invalid UTF-8 in S5 string pool",
                }
            })?;
            validate_string_offsets(sec, toffs_rel, t, pool, false, false)?;
        }

        Ok(S5Meta {
            skeleton_count: k,
            target_count: t,
            keys_base: base + keys_rel,
            tstarts_base: base + tstarts_rel,
            toffs_base: base + toffs_rel,
            pool_base: base + pool_rel,
            pool_len,
        })
    }

    fn parse_s6(
        bytes: &[u8],
        base: usize,
        len: usize,
        expected_splits: u32,
        expected_merges: u32,
        full_verify: bool,
    ) -> Result<S6Meta> {
        let sec = bytes
            .get(base..base + len)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S6 out of bounds",
            })?;
        if sec.len() < 32 {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S6 shorter than 32-byte subheader",
            });
        }
        let sc_u32 = read_u32_le(sec, 0).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S6 split_count",
        })?;
        let mc_u32 = read_u32_le(sec, 4).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S6 merge_count",
        })?;
        let sk_pool_len = read_u32_le(sec, 8).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S6 split_key_pool_len",
        })? as usize;
        let sv_pool_len = read_u32_le(sec, 12).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S6 split_val_pool_len",
        })? as usize;
        let mk_pool_len = read_u32_le(sec, 16).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S6 merge_key_pool_len",
        })? as usize;
        let mv_pool_len = read_u32_le(sec, 20).ok_or(KokekError::InvalidLayout {
            format: "KKN1",
            detail: "cannot read S6 merge_val_pool_len",
        })? as usize;
        if sc_u32 != expected_splits || mc_u32 != expected_merges || read_u64_le(sec, 24) != Some(0)
        {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S6 subheader mismatch or non-zero reserved",
            });
        }
        let sc = sc_u32 as usize;
        let mc = mc_u32 as usize;
        let sk_offs_rel = 32usize;
        let sv_offs_rel = sk_offs_rel
            .checked_add(sc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S6 sk_offs overflow",
                },
            )?)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S6 sv_offs_rel overflow",
            })?;
        let mk_offs_rel = sv_offs_rel
            .checked_add(sc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S6 sv_offs overflow",
                },
            )?)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S6 mk_offs_rel overflow",
            })?;
        let mv_offs_rel = mk_offs_rel
            .checked_add(mc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S6 mk_offs overflow",
                },
            )?)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S6 mv_offs_rel overflow",
            })?;
        let sk_pool_rel = mv_offs_rel
            .checked_add(mc.checked_add(1).and_then(|v| v.checked_mul(4)).ok_or(
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S6 mv_offs overflow",
                },
            )?)
            .ok_or(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S6 sk_pool_rel overflow",
            })?;
        let sv_pool_rel =
            sk_pool_rel
                .checked_add(sk_pool_len)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S6 sv_pool_rel overflow",
                })?;
        let mk_pool_rel =
            sv_pool_rel
                .checked_add(sv_pool_len)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S6 mk_pool_rel overflow",
                })?;
        let mv_pool_rel =
            mk_pool_rel
                .checked_add(mk_pool_len)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S6 mv_pool_rel overflow",
                })?;
        let unpadded_end =
            mv_pool_rel
                .checked_add(mv_pool_len)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S6 end overflow",
                })?;
        let padded_end =
            unpadded_end
                .checked_next_multiple_of(8)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S6 padded end overflow",
                })?;
        if sec.len() != padded_end {
            return Err(KokekError::InvalidLayout {
                format: "KKN1",
                detail: "S6 section byte length mismatch",
            });
        }
        if full_verify {
            if sec[unpadded_end..padded_end].iter().any(|&b| b != 0) {
                return Err(KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "S6 non-zero padding",
                });
            }
            let sk_pool = std::str::from_utf8(&sec[sk_pool_rel..sv_pool_rel]).map_err(|_| {
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "invalid UTF-8 in S6 split_key_pool",
                }
            })?;
            let sv_pool = std::str::from_utf8(&sec[sv_pool_rel..mk_pool_rel]).map_err(|_| {
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "invalid UTF-8 in S6 split_val_pool",
                }
            })?;
            let mk_pool = std::str::from_utf8(&sec[mk_pool_rel..mv_pool_rel]).map_err(|_| {
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "invalid UTF-8 in S6 merge_key_pool",
                }
            })?;
            let mv_pool = std::str::from_utf8(&sec[mv_pool_rel..unpadded_end]).map_err(|_| {
                KokekError::InvalidLayout {
                    format: "KKN1",
                    detail: "invalid UTF-8 in S6 merge_val_pool",
                }
            })?;
            validate_string_offsets(sec, sk_offs_rel, sc, sk_pool, true, false)?;
            validate_string_offsets(sec, sv_offs_rel, sc, sv_pool, false, false)?;
            validate_string_offsets(sec, mk_offs_rel, mc, mk_pool, true, true)?;
            validate_string_offsets(sec, mv_offs_rel, mc, mv_pool, false, false)?;
        }

        Ok(S6Meta {
            split_count: sc,
            merge_count: mc,
            sk_offs_base: base + sk_offs_rel,
            sv_offs_base: base + sv_offs_rel,
            mk_offs_base: base + mk_offs_rel,
            mv_offs_base: base + mv_offs_rel,
            sk_pool_base: base + sk_pool_rel,
            sk_pool_len,
            sv_pool_base: base + sv_pool_rel,
            sv_pool_len,
            mk_pool_base: base + mk_pool_rel,
            mk_pool_len,
            mv_pool_base: base + mv_pool_rel,
            mv_pool_len,
        })
    }

    #[inline]
    fn pool_entry_bytes(
        &self,
        offs_base: usize,
        pool_base: usize,
        pool_len: usize,
        idx: usize,
    ) -> Option<&[u8]> {
        let bytes = self.bytes.as_slice();
        let start = read_u32_le(bytes, offs_base + idx * 4)? as usize;
        let stop = read_u32_le(bytes, offs_base + (idx + 1) * 4)? as usize;
        if start > stop || stop > pool_len {
            return None;
        }
        bytes.get(pool_base + start..pool_base + stop)
    }

    #[inline]
    fn pool_entry_str(
        &self,
        offs_base: usize,
        pool_base: usize,
        pool_len: usize,
        idx: usize,
    ) -> Option<&str> {
        let slice = self.pool_entry_bytes(offs_base, pool_base, pool_len, idx)?;
        std::str::from_utf8(slice).ok()
    }

    /// Returns the parsed 256-byte `KKN1` header.
    #[inline]
    pub const fn header(&self) -> &Kkn1Header {
        &self.header
    }

    /// Returns a lightweight language-model facade ([`crate::lm::NormLm`]) backed by this model.
    #[inline]
    pub const fn lm(&self) -> crate::lm::NormLm<'_> {
        crate::lm::NormLm::new(self)
    }

    /// Looks up a lowercase word in `S0` and returns its dequantized unigram log-probability and
    /// [`CasingRole`] metadata (`None` if absent).
    #[inline]
    pub fn unigram(&self, lower_word: &str) -> Option<(f32, CasingRole)> {
        let payload =
            self.s0
                .probe(self.bytes.as_slice(), hash_unigram(lower_word), 0x00FF_FFFF)?;
        let logp_u8 = ((payload >> 16) & 0xFF) as u8;
        let role = CasingRole((payload & 0xFFFF) as u16);
        let logp = self.header.uni_logp_min
            + (f32::from(logp_u8) / 255.0) * (self.header.uni_logp_max - self.header.uni_logp_min);
        Some((logp, role))
    }

    /// Looks up the pruned Kneser-Ney bigram lift for `(prev_lower, curr_lower)` in `S1`.
    ///
    /// Returns [`Kkn1Header::bi_missing_penalty`] when the pair is absent.
    #[inline]
    pub fn bigram_lift(&self, prev_lower: &str, curr_lower: &str) -> f32 {
        match self.s1.probe(
            self.bytes.as_slice(),
            hash_bigram(prev_lower, curr_lower),
            0xFFFF,
        ) {
            Some(q) => f32::from(q as u16 as i16) * self.header.bi_scale,
            None => self.header.bi_missing_penalty,
        }
    }

    /// Looks up a sparse char-harmony feature weight in `S2` (`0.0` on miss).
    #[inline]
    pub fn char_weight(&self, feat_hash: u64) -> f32 {
        match self
            .s2_radix
            .probe(self.bytes.as_slice(), mix64(feat_hash), 0xFFFF)
        {
            Some(q) => f32::from(q as u16 as i16) * self.header.char_scale,
            None => 0.0,
        }
    }

    /// Returns the `S2` char-harmony Viterbi transition score for `prev_state -> curr_state`.
    ///
    /// Returns `0.0` when `prev_state >= 8` or `curr_state >= 8`.
    #[inline]
    pub fn char_transition(&self, prev_state: usize, curr_state: usize) -> f32 {
        if prev_state >= CHAR_HARMONY_STATES || curr_state >= CHAR_HARMONY_STATES {
            return 0.0;
        }
        self.char_transitions[prev_state * CHAR_HARMONY_STATES + curr_state]
    }

    /// Returns `true` if `lower_ascii` appears in the `S3` sorted foreign-keep set.
    #[inline]
    pub fn is_foreign_keep(&self, lower_ascii: &str) -> bool {
        let mut lo = 0usize;
        let mut hi = self.s3.foreign_count;
        let needle = lower_ascii.as_bytes();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let Some(entry) = self.pool_entry_bytes(
                self.s3.f_offs_base,
                self.s3.f_pool_base,
                self.s3.f_pool_len,
                mid,
            ) else {
                return false;
            };
            match entry.cmp(needle) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => return true,
            }
        }
        false
    }

    /// Looks up the canonical mixed-case brand/acronym spelling for `lower` in `S3`
    /// (e.g., `"openai"` → `Some("OpenAI")`).
    #[inline]
    pub fn canonical_brand(&self, lower: &str) -> Option<&str> {
        let mut lo = 0usize;
        let mut hi = self.s3.brand_count;
        let needle = lower.as_bytes();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let entry = self.pool_entry_bytes(
                self.s3.bk_offs_base,
                self.s3.bk_pool_base,
                self.s3.bk_pool_len,
                mid,
            )?;
            match entry.cmp(needle) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    return self.pool_entry_str(
                        self.s3.bv_offs_base,
                        self.s3.bv_pool_base,
                        self.s3.bv_pool_len,
                        mid,
                    );
                }
            }
        }
        None
    }

    /// Returns the dense `f32` weight slice for the `S4` deasciifier perceptron.
    #[inline]
    pub fn deasc_dense(&self) -> &[f32] {
        &self.deasc_dense
    }

    /// Looks up a sparse deasciifier perceptron feature weight in `S4` (`0.0` on miss).
    #[inline]
    pub fn deasc_sparse(&self, feat_hash: u64) -> f32 {
        match self
            .s4_radix
            .probe(self.bytes.as_slice(), mix64(feat_hash), 0xFFFF)
        {
            Some(q) => f32::from(q as u16 as i16) * self.header.deasc_scale,
            None => 0.0,
        }
    }

    /// Returns a zero-heap iterator over up to 4 candidate expansions for `skeleton_ascii` in `S5`
    /// (e.g., `"krsmd"` → `["karşımda", ...]`).
    #[inline]
    pub fn consonant_skeleton_candidates(&self, skeleton_ascii: &str) -> SkeletonIter<'_> {
        let bytes = self.bytes.as_slice();
        let target = hash_skeleton(skeleton_ascii);
        let mut lo = 0usize;
        let mut hi = self.s5.skeleton_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let Some(key) = read_u64_le(bytes, self.s5.keys_base + mid * 8) else {
                return SkeletonIter::empty();
            };
            match key.cmp(&target) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    let Some(start) = read_u32_le(bytes, self.s5.tstarts_base + mid * 4) else {
                        return SkeletonIter::empty();
                    };
                    let Some(end) = read_u32_le(bytes, self.s5.tstarts_base + (mid + 1) * 4) else {
                        return SkeletonIter::empty();
                    };
                    let start = start as usize;
                    let end = end as usize;
                    if start > end || end > self.s5.target_count {
                        return SkeletonIter::empty();
                    }
                    return SkeletonIter {
                        bytes,
                        toffs_base: self.s5.toffs_base,
                        pool_base: self.s5.pool_base,
                        pool_len: self.s5.pool_len,
                        cur: start,
                        end,
                    };
                }
            }
        }
        SkeletonIter::empty()
    }

    /// Looks up a single-token split rewrite in `S6` (e.g., `"tabiki"` → `Some("tabii ki")`).
    #[inline]
    pub fn lookup_split(&self, lower: &str) -> Option<&str> {
        let mut lo = 0usize;
        let mut hi = self.s6.split_count;
        let needle = lower.as_bytes();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let entry = self.pool_entry_bytes(
                self.s6.sk_offs_base,
                self.s6.sk_pool_base,
                self.s6.sk_pool_len,
                mid,
            )?;
            match entry.cmp(needle) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    return self.pool_entry_str(
                        self.s6.sv_offs_base,
                        self.s6.sv_pool_base,
                        self.s6.sv_pool_len,
                        mid,
                    );
                }
            }
        }
        None
    }

    /// Looks up an adjacent two-token merge rewrite in `S6` with zero heap allocation
    /// (e.g., `("yardım", "sever")` → `Some("yardımsever")`).
    #[inline]
    pub fn lookup_merge(&self, left_lower: &str, right_lower: &str) -> Option<&str> {
        let mut lo = 0usize;
        let mut hi = self.s6.merge_count;
        let left = left_lower.as_bytes();
        let right = right_lower.as_bytes();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let entry = self.pool_entry_bytes(
                self.s6.mk_offs_base,
                self.s6.mk_pool_base,
                self.s6.mk_pool_len,
                mid,
            )?;
            match cmp_pair_key(entry, left, right) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    return self.pool_entry_str(
                        self.s6.mv_offs_base,
                        self.s6.mv_pool_base,
                        self.s6.mv_pool_len,
                        mid,
                    );
                }
            }
        }
        None
    }

    /// Returns the dense `f32` weight slice for the `S7` span-lattice normalizer perceptron.
    #[inline]
    pub fn norm_dense(&self) -> &[f32] {
        &self.norm_dense
    }

    /// Looks up a sparse span-lattice normalizer perceptron feature weight in `S7` (`0.0` on miss).
    #[inline]
    pub fn norm_sparse(&self, feat_hash: u64) -> f32 {
        match self
            .s7_radix
            .probe(self.bytes.as_slice(), mix64(feat_hash), 0xFFFF)
        {
            Some(q) => f32::from(q as u16 as i16) * self.header.norm_scale,
            None => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casing_role_bitfields_roundtrip() {
        let role = CasingRole::new(
            11,
            3,
            2,
            CasingRole::FLAG_FOREIGN_KEEP | CasingRole::FLAG_STOPWORD,
        );
        assert_eq!(role.lower_bucket(), 11);
        assert_eq!(role.title_bucket(), 3);
        assert_eq!(role.upper_bucket(), 2);
        assert!(role.is_foreign_keep());
        assert!(!role.is_apostrophe_proper());
        assert!(role.is_stopword());
        assert!(!role.is_ascii_clean());
        assert_eq!(CasingRole::from_raw(role.raw()), role);
    }

    #[test]
    fn model_is_send_sync_clone() {
        fn assert_traits<T: Send + Sync + Clone>() {}
        assert_traits::<NormalizationModel>();
    }

    #[test]
    fn schema_hashes_nonzero_and_distinct() {
        assert_ne!(CHAR_SCHEMA_HASH, 0);
        assert_ne!(DEASC_SCHEMA_HASH, 0);
        assert_ne!(NORM_SCHEMA_HASH, 0);
        assert_ne!(CHAR_SCHEMA_HASH, DEASC_SCHEMA_HASH);
        assert_ne!(CHAR_SCHEMA_HASH, NORM_SCHEMA_HASH);
        assert_ne!(DEASC_SCHEMA_HASH, NORM_SCHEMA_HASH);
    }
}
