//! Zero-copy `KKM1` quantized model readers (`Kkm1ScalarReader` & `Kkm1UposReader`).
//!
//! Implements `docs/specs/binary-formats.md` §4 and §6 byte-for-byte for `Analysis` (`secim.kkm1`),
//! `Lemma` (`lemma.kkm1`), and grouped `Upos` (`upos.kkm1`) models in both `I16Linear` and `F32`,
//! with zero external dependencies, `#![forbid(unsafe_code)]`, zero production `.unwrap()`, and
//! 32-bit `wasm32`-safe checked arithmetic.

use std::borrow::Cow;
use std::sync::Arc;

use crate::error::{KokekError, Result};
use crate::lexicon::binutil::{
    crc32_update, fnv1a_64, read_f32_le, read_u16_le, read_u32_le, read_u64_le,
};

pub const KKM1_MAGIC: [u8; 4] = *b"KKM1";
pub const KKM1_VERSION: u16 = 1;
pub const KKM1_HEADER_SIZE: usize = 32;
pub const KKM1_UPOS_SUBHEADER_SIZE: usize = 8;
pub const KKM1_RADIX_BUCKETS: usize = 65_536;
pub const KKM1_SUPERBLOCK_SPAN: usize = 64;
pub const KKM1_SUPERBLOCKS: usize = KKM1_RADIX_BUCKETS / KKM1_SUPERBLOCK_SPAN; // 1024

pub const KKM1_SCALAR_SB_OFF: usize = 32;
pub const KKM1_SCALAR_PAD_OFF: usize = 4_132;
pub const KKM1_SCALAR_REL_OFF: usize = 4_136;
pub const KKM1_SCALAR_ENTRIES_OFF: usize = 135_208;

pub const KKM1_UPOS_SB_OFF: usize = 40;
pub const KKM1_UPOS_PAD_OFF: usize = 4_140;
pub const KKM1_UPOS_REL_OFF: usize = 4_144;
pub const KKM1_UPOS_ENTRIES_OFF: usize = 135_216;

/// Default UD UPOS tag count (`UPOS.len() == 17`).
pub const DEFAULT_UPOS_NUM_TAGS: u8 = 17;
/// Maximum posting pairs representable in the 21-bit posting offset (`2^21 - 1`).
pub const MAX_UPOS_POSTINGS: usize = 0x001F_FFFF;

use super::features::FeatureSchema;

pub use super::features::ANALYSIS_SCHEMA_HASH_V2;

/// Canonical `schema_hash` for `secim.kkm1` (`model_kind = 1`, Analysis, `FeatureSchema::V3Pruned`).
pub const ANALYSIS_SCHEMA_HASH: u64 = FeatureSchema::V3Pruned.schema_hash();

/// Canonical `schema_hash` for `lemma.kkm1` (`model_kind = 2`, Lemma).
pub const LEMMA_SCHEMA_HASH: u64 =
    fnv1a_64(b"kokek:kkm1:lemma:v1|fx=517cc1b727220a95|pos=1..19|tpl=1..21,31..49,70..84");

/// Legacy `schema_hash` for `upos.kkm1` v1 (kept for drift-rejection tests).
pub const UPOS_SCHEMA_HASH_V1: u64 =
    fnv1a_64(b"kokek:kkm1:upos:v1|fx=517cc1b727220a95|pos=1..19|upos=17|tpl=100..163");

/// Canonical `schema_hash` for `upos.kkm1` (`model_kind = 3`, Upos v2 compact: Pool-3 `c_shared`,
/// `chosen_lemma`, compact `UdFeats`, `i-2..=i+2` morph/SOV/izafet window, and `KKL2`
/// `sozluk_turleri` & `propn_tier`, 53 static + 40 context emission templates).
pub const UPOS_SCHEMA_HASH: u64 = fnv1a_64(
    b"kokek:kkm1:upos:v2c|fx=517cc1b727220a95|pos=1..19|upos=17|pool=3|stat=53|ctx=40|tpl=100..246",
);

/// Canonical `model_kind` discriminants (`KKM1` header byte 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ModelKind {
    Analysis = 1,
    Lemma = 2,
    Upos = 3,
}

impl ModelKind {
    #[inline]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Analysis),
            2 => Some(Self::Lemma),
            3 => Some(Self::Upos),
            _ => None,
        }
    }

    #[inline]
    pub const fn canonical_schema_hash(self) -> u64 {
        match self {
            Self::Analysis => ANALYSIS_SCHEMA_HASH,
            Self::Lemma => LEMMA_SCHEMA_HASH,
            Self::Upos => UPOS_SCHEMA_HASH,
        }
    }

    #[inline]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Analysis => "secim",
            Self::Lemma => "lemma",
            Self::Upos => "upos",
        }
    }
}

/// Canonical `quant_type` discriminants (`KKM1` header byte 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum QuantType {
    F32 = 0,
    I16Linear = 1,
}

impl QuantType {
    #[inline]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::F32),
            1 => Some(Self::I16Linear),
            _ => None,
        }
    }
}

/// Parsed `KKM1` 32-byte common header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kkm1Header {
    pub version: u16,
    pub model_kind: ModelKind,
    pub quant_type: QuantType,
    pub schema_hash: u64,
    pub scale: f32,
    pub entry_count: u32,
    pub table_capacity: u32,
    pub crc32: u32,
}

/// Parsed 8-byte `Upos` sub-header (`bytes[32..40]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kkm1UposSubheader {
    pub posting_count: u32,
    pub num_tags: u8,
}

fn parse_and_validate_common_header(
    bytes: &[u8],
    expected_kind: ModelKind,
    expected_schema: u64,
    verify_crc: bool,
) -> Result<Kkm1Header> {
    if bytes.len() < KKM1_HEADER_SIZE {
        return Err(KokekError::TruncatedData {
            format: "KKM1",
            expected_min: KKM1_HEADER_SIZE,
            actual: bytes.len(),
        });
    }
    let found_magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
    if found_magic != KKM1_MAGIC {
        return Err(KokekError::InvalidMagic {
            expected: KKM1_MAGIC,
            found: found_magic,
        });
    }
    let version = read_u16_le(bytes, 4).ok_or(KokekError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read version",
    })?;
    if version != KKM1_VERSION {
        return Err(KokekError::UnsupportedVersion {
            format: "KKM1",
            found: version,
            supported: KKM1_VERSION,
        });
    }
    let raw_kind = bytes[6];
    let Some(model_kind) = ModelKind::from_u8(raw_kind) else {
        return Err(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "unknown model_kind",
        });
    };
    if model_kind != expected_kind {
        return Err(KokekError::ModelKindMismatch {
            expected: expected_kind as u8,
            found: raw_kind,
        });
    }
    let Some(quant_type) = QuantType::from_u8(bytes[7]) else {
        return Err(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "unsupported quant_type",
        });
    };
    let schema_hash = read_u64_le(bytes, 8).ok_or(KokekError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read schema_hash",
    })?;
    if schema_hash != expected_schema {
        return Err(KokekError::SchemaMismatch {
            model: expected_kind.name(),
            expected: expected_schema,
            found: schema_hash,
        });
    }
    let scale = read_f32_le(bytes, 16).ok_or(KokekError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read scale",
    })?;
    if !scale.is_finite() || scale <= 0.0 {
        return Err(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "invalid scale (must be finite and > 0.0)",
        });
    }
    let entry_count = read_u32_le(bytes, 20).ok_or(KokekError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read entry_count",
    })?;
    let table_capacity = read_u32_le(bytes, 24).ok_or(KokekError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read table_capacity",
    })?;
    if table_capacity != KKM1_RADIX_BUCKETS as u32 {
        return Err(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "unsupported table_capacity (expected 65536)",
        });
    }
    let crc32_expected = read_u32_le(bytes, 28).ok_or(KokekError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read crc32",
    })?;
    if verify_crc {
        let crc32_actual = crc32_update(crc32_update(0, &bytes[0..28]), &bytes[32..]);
        if crc32_actual != crc32_expected {
            return Err(KokekError::CorruptChecksum {
                format: "KKM1",
                expected: crc32_expected,
                actual: crc32_actual,
            });
        }
    }

    Ok(Kkm1Header {
        version,
        model_kind,
        quant_type,
        schema_hash,
        scale,
        entry_count,
        table_capacity,
        crc32: crc32_expected,
    })
}

fn validate_radix_index(
    bytes: &[u8],
    sb_off: usize,
    pad_off: usize,
    rel_off: usize,
    entry_count: u32,
) -> Result<()> {
    if bytes.get(pad_off..pad_off + 4) != Some(&[0, 0, 0, 0][..]) {
        return Err(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "non-zero pad4 in radix index",
        });
    }
    if read_u32_le(bytes, sb_off) != Some(0) {
        return Err(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "superblocks[0] != 0",
        });
    }
    if read_u32_le(bytes, sb_off + KKM1_SUPERBLOCKS * 4) != Some(entry_count) {
        return Err(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "superblocks[1024] != entry_count",
        });
    }
    let mut prev = 0u32;
    for sb in 0..KKM1_SUPERBLOCKS {
        let base = read_u32_le(bytes, sb_off + sb * 4).ok_or(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "superblock read failed",
        })?;
        if base < prev {
            return Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "non-monotonic superblocks",
            });
        }
        let b0 = sb * KKM1_SUPERBLOCK_SPAN;
        if read_u16_le(bytes, rel_off + b0 * 2) != Some(0) {
            return Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "rel_offsets[sb * 64] != 0",
            });
        }
        for j in 0..KKM1_SUPERBLOCK_SPAN {
            let rel =
                read_u16_le(bytes, rel_off + (b0 + j) * 2).ok_or(KokekError::InvalidLayout {
                    format: "KKM1",
                    detail: "rel_offset read failed",
                })?;
            let val = base
                .checked_add(u32::from(rel))
                .ok_or(KokekError::InvalidLayout {
                    format: "KKM1",
                    detail: "bucket offset overflow",
                })?;
            if val < prev || val > entry_count {
                return Err(KokekError::InvalidLayout {
                    format: "KKM1",
                    detail: "non-monotonic bucket offsets",
                });
            }
            prev = val;
        }
    }
    if entry_count < prev {
        return Err(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "final superblock precedes last bucket offset",
        });
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) struct RadixIndex<'a> {
    sb: &'a [[u8; 4]; KKM1_SUPERBLOCKS + 1],
    rel: &'a [[u8; 2]; KKM1_RADIX_BUCKETS],
    entries: &'a [[u8; 8]],
}

impl<'a> RadixIndex<'a> {
    #[inline]
    fn from_bytes(
        bytes: &'a [u8],
        sb_off: usize,
        rel_off: usize,
        entries_off: usize,
        entry_slots: usize,
    ) -> Option<Self> {
        let sb_bytes = bytes.get(sb_off..sb_off.checked_add((KKM1_SUPERBLOCKS + 1) * 4)?)?;
        let sb: &'a [[u8; 4]; KKM1_SUPERBLOCKS + 1] =
            sb_bytes.as_chunks::<4>().0.try_into().ok()?;
        let rel_bytes = bytes.get(rel_off..rel_off.checked_add(KKM1_RADIX_BUCKETS * 2)?)?;
        let rel: &'a [[u8; 2]; KKM1_RADIX_BUCKETS] =
            rel_bytes.as_chunks::<2>().0.try_into().ok()?;
        let entries_len = entry_slots.checked_mul(8)?;
        let entries_bytes = bytes.get(entries_off..entries_off.checked_add(entries_len)?)?;
        let entries = entries_bytes.as_chunks::<8>().0;
        Some(Self { sb, rel, entries })
    }

    #[inline(always)]
    fn bucket_range(&self, b: u16) -> (usize, usize) {
        let b = b as usize;
        let sb = b >> 6;
        let base = u32::from_le_bytes(self.sb[sb]) as usize;
        let start = base.wrapping_add(usize::from(u16::from_le_bytes(self.rel[b])));
        let end = if (b & 63) != 63 {
            base.wrapping_add(usize::from(u16::from_le_bytes(self.rel[(b + 1) & 0xFFFF])))
        } else {
            u32::from_le_bytes(self.sb[sb + 1]) as usize
        };
        (start, end)
    }

    #[inline(always)]
    fn probe_bucket(&self, start: usize, end: usize, target_hi: u64) -> i16 {
        if start >= end {
            return 0;
        }
        let Some(bucket) = self.entries.get(start..end) else {
            return 0;
        };
        for chunk in bucket {
            let entry = u64::from_le_bytes(*chunk);
            if entry >= target_hi {
                return if (entry ^ target_hi) <= 0xFFFF {
                    entry as u16 as i16
                } else {
                    0
                };
            }
        }
        0
    }

    #[inline(always)]
    fn get_quantized_inline(&self, key: u64) -> i16 {
        let (start, end) = self.bucket_range((key >> 48) as u16);
        self.probe_bucket(start, end, key << 16)
    }

    /// Hot-path quantized `i16` lookup (kept out-of-line for single-key callers).
    #[inline(never)]
    pub(super) fn get_quantized(&self, key: u64) -> i16 {
        self.get_quantized_inline(key)
    }

    /// Batched quantized `i16` sum over `keys` with 4-way software pipelining so independent
    /// `rel[]` and `entries[]` L2/L3 cache loads overlap in the CPU's out-of-order window.
    #[inline(never)]
    pub(super) fn sum_quantized(&self, keys: &[u64]) -> i32 {
        let mut sum = 0i32;
        let (chunks, rem) = keys.as_chunks::<4>();
        for &[k0, k1, k2, k3] in chunks {
            let (s0, e0) = self.bucket_range((k0 >> 48) as u16);
            let (s1, e1) = self.bucket_range((k1 >> 48) as u16);
            let (s2, e2) = self.bucket_range((k2 >> 48) as u16);
            let (s3, e3) = self.bucket_range((k3 >> 48) as u16);
            sum += i32::from(self.probe_bucket(s0, e0, k0 << 16));
            sum += i32::from(self.probe_bucket(s1, e1, k1 << 16));
            sum += i32::from(self.probe_bucket(s2, e2, k2 << 16));
            sum += i32::from(self.probe_bucket(s3, e3, k3 << 16));
        }
        for &key in rem {
            sum += i32::from(self.get_quantized_inline(key));
        }
        sum
    }
}

/// Zero-copy, fully validated reader for scalar `KKM1` models (`Analysis` and `Lemma`).
#[derive(Clone, Copy)]
pub struct Kkm1ScalarReader<'a> {
    bytes: &'a [u8],
    header: Kkm1Header,
    weights_f32_off: usize,
    index: Option<RadixIndex<'a>>,
}

impl<'a> Kkm1ScalarReader<'a> {
    /// Validates every rule in `docs/specs/binary-formats.md` §6 (steps 1–11), including full
    /// IEEE CRC-32 and 32-bit `wasm32`-safe overflow checks.
    pub fn from_bytes(
        bytes: &'a [u8],
        expected_kind: ModelKind,
        expected_schema: u64,
    ) -> Result<Self> {
        Self::parse_inner(bytes, expected_kind, expected_schema, true)
    }

    /// O(1) fast-path loader for compile-time `include_bytes!` artifacts (skips linear CRC-32 and
    /// bucket walk in release builds; still runs full validation in `#[cfg(debug_assertions)]`).
    pub(crate) fn from_static_verified(
        bytes: &'static [u8],
        expected_kind: ModelKind,
        expected_schema: u64,
    ) -> Result<Kkm1ScalarReader<'static>> {
        Kkm1ScalarReader::parse_inner(
            bytes,
            expected_kind,
            expected_schema,
            cfg!(debug_assertions),
        )
    }

    fn parse_inner(
        bytes: &'a [u8],
        expected_kind: ModelKind,
        expected_schema: u64,
        full_verify: bool,
    ) -> Result<Self> {
        if expected_kind == ModelKind::Upos {
            return Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "use Kkm1UposReader for Upos models",
            });
        }
        let header =
            parse_and_validate_common_header(bytes, expected_kind, expected_schema, full_verify)?;
        let n = header.entry_count as usize;
        let entries_bytes = n.checked_mul(8).ok_or(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "entries byte length overflow",
        })?;
        let weights_f32_off = KKM1_SCALAR_ENTRIES_OFF.checked_add(entries_bytes).ok_or(
            KokekError::InvalidLayout {
                format: "KKM1",
                detail: "weights offset overflow",
            },
        )?;
        let weights_bytes = match header.quant_type {
            QuantType::I16Linear => 0usize,
            QuantType::F32 => n.checked_mul(4).ok_or(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "f32 weights byte length overflow",
            })?,
        };
        let expected_len =
            weights_f32_off
                .checked_add(weights_bytes)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKM1",
                    detail: "total byte length overflow",
                })?;
        let expected_padded_len =
            expected_len
                .checked_next_multiple_of(8)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKM1",
                    detail: "total padded byte length overflow",
                })?;
        if bytes.len() < expected_padded_len {
            return Err(KokekError::TruncatedData {
                format: "KKM1",
                expected_min: expected_padded_len,
                actual: bytes.len(),
            });
        }
        if bytes.len() > expected_padded_len {
            return Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "trailing bytes after KKM1 payload",
            });
        }
        if bytes[expected_len..expected_padded_len]
            .iter()
            .any(|&b| b != 0)
        {
            return Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "non-zero tail padding",
            });
        }

        if full_verify {
            validate_radix_index(
                bytes,
                KKM1_SCALAR_SB_OFF,
                KKM1_SCALAR_PAD_OFF,
                KKM1_SCALAR_REL_OFF,
                header.entry_count,
            )?;

            if header.quant_type == QuantType::F32 {
                for i in 0..n {
                    let e = read_u64_le(bytes, KKM1_SCALAR_ENTRIES_OFF + i * 8).unwrap_or(1);
                    if (e & 0xFFFF) != 0 {
                        return Err(KokekError::InvalidLayout {
                            format: "KKM1",
                            detail: "F32 scalar entry has non-zero low 16 bits",
                        });
                    }
                    let w = read_f32_le(bytes, weights_f32_off + i * 4).unwrap_or(f32::NAN);
                    if !w.is_finite() {
                        return Err(KokekError::InvalidLayout {
                            format: "KKM1",
                            detail: "F32 scalar model contains non-finite weight",
                        });
                    }
                }
            }
        }

        let index = RadixIndex::from_bytes(
            bytes,
            KKM1_SCALAR_SB_OFF,
            KKM1_SCALAR_REL_OFF,
            KKM1_SCALAR_ENTRIES_OFF,
            n,
        );
        Ok(Self {
            bytes,
            header,
            weights_f32_off,
            index,
        })
    }

    #[inline]
    pub const fn header(&self) -> Kkm1Header {
        self.header
    }

    #[inline]
    pub(super) const fn radix_index(&self) -> Option<RadixIndex<'a>> {
        self.index
    }

    /// Returns the quantized `i16` weight (`0` on miss; valid for `QuantType::I16Linear`).
    #[inline]
    pub fn get_quantized(&self, key: u64) -> i16 {
        match self.index {
            Some(ref idx) => idx.get_quantized(key),
            None => 0,
        }
    }

    /// Returns the exact `F32` weight (`0.0` on miss; valid for `QuantType::F32`).
    #[inline(never)]
    pub fn get_f32(&self, key: u64) -> f32 {
        let Some(idx) = self.index else {
            return 0.0;
        };
        let (start, end) = idx.bucket_range((key >> 48) as u16);
        if start >= end {
            return 0.0;
        }
        let Some(bucket) = idx.entries.get(start..end) else {
            return 0.0;
        };
        let target_hi = key << 16;
        for (rel_idx, chunk) in bucket.iter().enumerate() {
            let entry = u64::from_le_bytes(*chunk);
            let entry_hi = entry & !0xFFFF;
            if entry_hi >= target_hi {
                return if entry_hi == target_hi {
                    read_f32_le(self.bytes, self.weights_f32_off + (start + rel_idx) * 4)
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
            }
        }
        0.0
    }

    /// Returns the dequantized (or exact `F32`) weight for `key` (`0.0` on miss).
    #[inline]
    pub fn get(&self, key: u64) -> f32 {
        match self.header.quant_type {
            QuantType::I16Linear => f32::from(self.get_quantized(key)) * self.header.scale,
            QuantType::F32 => self.get_f32(key),
        }
    }

    /// Sums the weights of all feature hashes in `features`.
    #[inline]
    pub fn score(&self, features: &[u64]) -> f32 {
        match self.header.quant_type {
            QuantType::I16Linear => {
                let sum_q = match self.index {
                    Some(ref idx) => idx.sum_quantized(features),
                    None => 0,
                };
                (sum_q as f32) * self.header.scale
            }
            QuantType::F32 => features.iter().map(|&k| self.get(k)).sum(),
        }
    }
}

/// Zero-copy, fully validated reader for grouped `KKM1` `Upos` models (`upos.kkm1`).
#[derive(Clone, Copy)]
pub struct Kkm1UposReader<'a> {
    bytes: &'a [u8],
    header: Kkm1Header,
    subheader: Kkm1UposSubheader,
    weights_off: usize,
    tags_off: usize,
    index: Option<RadixIndex<'a>>,
    tags: &'a [u8],
    weights_i16: &'a [[u8; 2]],
}

impl<'a> Kkm1UposReader<'a> {
    /// Validates every rule in `docs/specs/binary-formats.md` §6 (steps 1–11), including full
    /// IEEE CRC-32 and 32-bit `wasm32`-safe overflow checks.
    pub fn from_bytes(bytes: &'a [u8], expected_schema: u64) -> Result<Self> {
        Self::parse_inner(bytes, expected_schema, true)
    }

    /// O(1) fast-path loader for compile-time `include_bytes!` artifacts (skips linear CRC-32 and
    /// posting walk in release builds; still runs full validation in `#[cfg(debug_assertions)]`).
    #[cfg(feature = "ud")]
    pub(crate) fn from_static_verified(
        bytes: &'static [u8],
        expected_schema: u64,
    ) -> Result<Kkm1UposReader<'static>> {
        Kkm1UposReader::parse_inner(bytes, expected_schema, cfg!(debug_assertions))
    }

    fn parse_inner(bytes: &'a [u8], expected_schema: u64, full_verify: bool) -> Result<Self> {
        let header =
            parse_and_validate_common_header(bytes, ModelKind::Upos, expected_schema, full_verify)?;
        if bytes.len() < KKM1_HEADER_SIZE + KKM1_UPOS_SUBHEADER_SIZE {
            return Err(KokekError::TruncatedData {
                format: "KKM1",
                expected_min: KKM1_HEADER_SIZE + KKM1_UPOS_SUBHEADER_SIZE,
                actual: bytes.len(),
            });
        }
        let posting_count = read_u32_le(bytes, 32).ok_or(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "cannot read UPOS posting_count",
        })?;
        let num_tags = bytes[36];
        if !(1..=32).contains(&num_tags)
            || (posting_count as usize) > MAX_UPOS_POSTINGS
            || bytes[37..40] != [0, 0, 0]
        {
            return Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "invalid UPOS subheader (num_tags / posting_count / reserved)",
            });
        }

        let m = header.entry_count as usize;
        let p = posting_count as usize;
        let entries_bytes =
            m.checked_add(1)
                .and_then(|v| v.checked_mul(8))
                .ok_or(KokekError::InvalidLayout {
                    format: "KKM1",
                    detail: "UPOS entries size overflow",
                })?;
        let weights_off =
            KKM1_UPOS_ENTRIES_OFF
                .checked_add(entries_bytes)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKM1",
                    detail: "UPOS weights offset overflow",
                })?;
        let weight_stride = match header.quant_type {
            QuantType::I16Linear => 2usize,
            QuantType::F32 => 4usize,
        };
        let weights_bytes = p
            .checked_mul(weight_stride)
            .ok_or(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "UPOS weights byte length overflow",
            })?;
        let tags_off = weights_off
            .checked_add(weights_bytes)
            .ok_or(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "UPOS tags offset overflow",
            })?;
        let expected_len = tags_off.checked_add(p).ok_or(KokekError::InvalidLayout {
            format: "KKM1",
            detail: "UPOS total length overflow",
        })?;
        let expected_padded_len =
            expected_len
                .checked_next_multiple_of(8)
                .ok_or(KokekError::InvalidLayout {
                    format: "KKM1",
                    detail: "UPOS total padded length overflow",
                })?;

        if bytes.len() < expected_padded_len {
            return Err(KokekError::TruncatedData {
                format: "KKM1",
                expected_min: expected_padded_len,
                actual: bytes.len(),
            });
        }
        if bytes.len() > expected_padded_len {
            return Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "trailing bytes after UPOS KKM1 payload",
            });
        }
        if bytes[expected_len..expected_padded_len]
            .iter()
            .any(|&b| b != 0)
        {
            return Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "non-zero tail padding in UPOS KKM1",
            });
        }

        if full_verify {
            validate_radix_index(
                bytes,
                KKM1_UPOS_SB_OFF,
                KKM1_UPOS_PAD_OFF,
                KKM1_UPOS_REL_OFF,
                header.entry_count,
            )?;

            let sentinel = read_u64_le(bytes, KKM1_UPOS_ENTRIES_OFF + m * 8).unwrap_or(u64::MAX);
            if sentinel != u64::from(posting_count) {
                return Err(KokekError::InvalidLayout {
                    format: "KKM1",
                    detail: "UPOS entries[M] sentinel != posting_count",
                });
            }
            let mut prev_post = 0u32;
            for i in 0..m {
                let e = read_u64_le(bytes, KKM1_UPOS_ENTRIES_OFF + i * 8).unwrap_or(u64::MAX);
                let post = (e & 0x001F_FFFF) as u32;
                if post < prev_post || post > posting_count {
                    return Err(KokekError::InvalidLayout {
                        format: "KKM1",
                        detail: "UPOS posting_offset not monotonic or exceeds posting_count",
                    });
                }
                if i > 0 {
                    let slice = &bytes[tags_off + prev_post as usize..tags_off + post as usize];
                    for win in slice.windows(2) {
                        if win[0] >= win[1] {
                            return Err(KokekError::InvalidLayout {
                                format: "KKM1",
                                detail: "UPOS feature tags must be strictly ascending",
                            });
                        }
                    }
                }
                prev_post = post;
            }
            if m > 0 {
                let tail = &bytes[tags_off + prev_post as usize..tags_off + p];
                for win in tail.windows(2) {
                    if win[0] >= win[1] {
                        return Err(KokekError::InvalidLayout {
                            format: "KKM1",
                            detail: "UPOS feature tags must be strictly ascending",
                        });
                    }
                }
            }
            for i in 0..p {
                if bytes[tags_off + i] >= num_tags {
                    return Err(KokekError::InvalidLayout {
                        format: "KKM1",
                        detail: "UPOS tag index >= num_tags",
                    });
                }
                if header.quant_type == QuantType::F32 {
                    let w = read_f32_le(bytes, weights_off + i * 4).unwrap_or(f32::NAN);
                    if !w.is_finite() {
                        return Err(KokekError::InvalidLayout {
                            format: "KKM1",
                            detail: "UPOS F32 model contains non-finite weight",
                        });
                    }
                }
            }
        }

        let index = RadixIndex::from_bytes(
            bytes,
            KKM1_UPOS_SB_OFF,
            KKM1_UPOS_REL_OFF,
            KKM1_UPOS_ENTRIES_OFF,
            m + 1,
        );
        let tags = bytes.get(tags_off..tags_off + p).unwrap_or(&[]);
        let weights_i16 = if header.quant_type == QuantType::I16Linear {
            bytes
                .get(weights_off..weights_off + p * 2)
                .map_or(&[][..], |s| s.as_chunks::<2>().0)
        } else {
            &[]
        };
        Ok(Self {
            bytes,
            header,
            subheader: Kkm1UposSubheader {
                posting_count,
                num_tags,
            },
            weights_off,
            tags_off,
            index,
            tags,
            weights_i16,
        })
    }

    #[inline]
    pub const fn header(&self) -> Kkm1Header {
        self.header
    }

    #[inline]
    pub const fn subheader(&self) -> Kkm1UposSubheader {
        self.subheader
    }

    /// Looks up all `(tag, weight)` pairs for feature key `feat` (bottom 5 bits masked off) and
    /// invokes `visitor(tag, weight_f32)`.
    pub fn visit_feature(&self, feat: u64, mut visitor: impl FnMut(u8, f32)) {
        let Some(idx) = self.index else {
            return;
        };
        let feat = feat & !31;
        let (start, end) = idx.bucket_range((feat >> 48) as u16);
        if start >= end {
            return;
        }
        let Some(bucket) = idx.entries.get(start..end) else {
            return;
        };
        let target_lo43 = (feat >> 5) & 0x07FF_FFFF_FFFF;
        for (rel_idx, chunk) in bucket.iter().enumerate() {
            let entry = u64::from_le_bytes(*chunk);
            let lo43 = entry >> 21;
            if lo43 >= target_lo43 {
                if lo43 == target_lo43 {
                    let p_start = (entry & 0x001F_FFFF) as usize;
                    let next_entry = idx
                        .entries
                        .get(start + rel_idx + 1)
                        .map_or(0, |c| u64::from_le_bytes(*c));
                    let p_end = (next_entry & 0x001F_FFFF) as usize;
                    let Some(tags) = self.tags.get(p_start..p_end) else {
                        return;
                    };
                    match self.header.quant_type {
                        QuantType::I16Linear => {
                            let Some(ws) = self.weights_i16.get(p_start..p_end) else {
                                return;
                            };
                            let scale = self.header.scale;
                            for (&tag, wchunk) in tags.iter().zip(ws) {
                                visitor(tag, f32::from(i16::from_le_bytes(*wchunk)) * scale);
                            }
                        }
                        QuantType::F32 => {
                            let Some(ws) = self
                                .bytes
                                .get(self.weights_off + p_start * 4..self.weights_off + p_end * 4)
                            else {
                                return;
                            };
                            for (&tag, wchunk) in tags.iter().zip(ws.as_chunks::<4>().0) {
                                visitor(tag, f32::from_le_bytes(*wchunk));
                            }
                        }
                    }
                }
                return;
            }
        }
    }

    #[inline(always)]
    fn find_postings_range(
        &self,
        idx: &RadixIndex<'a>,
        start: usize,
        end: usize,
        target_hi: u64,
    ) -> (usize, usize) {
        if start >= end {
            return (0, 0);
        }
        let Some(window) = idx.entries.get(start..=end) else {
            return (0, 0);
        };
        let len = end - start;
        for rel_idx in 0..len {
            let entry = u64::from_le_bytes(window[rel_idx]);
            if entry >= target_hi {
                if (entry ^ target_hi) <= 0x001F_FFFF {
                    let p_start = (entry & 0x001F_FFFF) as usize;
                    let next_entry = u64::from_le_bytes(window[rel_idx + 1]);
                    let p_end = (next_entry & 0x001F_FFFF) as usize;
                    return (p_start, p_end);
                }
                return (0, 0);
            }
        }
        (0, 0)
    }

    #[inline(always)]
    fn add_postings_range(&self, p_start: usize, p_end: usize, scores: &mut [i32]) {
        if p_start >= p_end {
            return;
        }
        if let (Some(tags), Some(ws)) = (
            self.tags.get(p_start..p_end),
            self.weights_i16.get(p_start..p_end),
        ) {
            for (&raw_tag, wchunk) in tags.iter().zip(ws) {
                let idx = usize::from(raw_tag);
                if idx < scores.len() {
                    scores[idx] += i32::from(i16::from_le_bytes(*wchunk));
                }
            }
        }
    }

    #[inline(always)]
    fn add_postings_range_32(&self, p_start: usize, p_end: usize, scores: &mut [i32; 32]) {
        let len = p_end.saturating_sub(p_start);
        if len == 0 {
            return;
        }
        // Tam-yoğun 17-etiketli özellik hızlı yolu: strictly-ascending tags ∈ [0..17] ⇒
        // tags == [0..17] garanti; `self.tags` önbellek satırına hiç dokunulmaz (SIMD).
        if len == 17 && self.subheader.num_tags == 17 {
            if let Some(ws) = self.weights_i16.get(p_start..p_start + 17) {
                for (dst, wchunk) in scores[..17].iter_mut().zip(ws) {
                    *dst += i32::from(i16::from_le_bytes(*wchunk));
                }
            }
            return;
        }
        if let (Some(tags), Some(ws)) = (
            self.tags.get(p_start..p_end),
            self.weights_i16.get(p_start..p_end),
        ) {
            for (&raw_tag, wchunk) in tags.iter().zip(ws) {
                scores[usize::from(raw_tag & 31)] += i32::from(i16::from_le_bytes(*wchunk));
            }
        }
    }

    /// Accumulates integer `i32` quantized scores into `scores[tag]` (fast path for `I16Linear`).
    #[inline]
    pub fn accumulate_i32(&self, feat: u64, scores: &mut [i32]) {
        debug_assert_eq!(self.header.quant_type, QuantType::I16Linear);
        let Some(idx) = self.index else {
            return;
        };
        let (start, end) = idx.bucket_range((feat >> 48) as u16);
        let (p_start, p_end) =
            self.find_postings_range(&idx, start, end, (feat << 16) & !0x001F_FFFF);
        self.add_postings_range(p_start, p_end, scores);
    }

    /// 4-way software-pipelined batch accumulation of integer `i32` quantized scores across
    /// `feats`, overlapping independent `rel[]` and `entries[]` L2/L3 cache misses.
    #[inline(never)]
    pub fn accumulate_i32_slice(&self, feats: &[u64], scores: &mut [i32]) {
        debug_assert_eq!(self.header.quant_type, QuantType::I16Linear);
        let Some(idx) = self.index else {
            return;
        };
        let (chunks, rem) = feats.as_chunks::<4>();
        for &[f0, f1, f2, f3] in chunks {
            let (s0, e0) = idx.bucket_range((f0 >> 48) as u16);
            let (s1, e1) = idx.bucket_range((f1 >> 48) as u16);
            let (s2, e2) = idx.bucket_range((f2 >> 48) as u16);
            let (s3, e3) = idx.bucket_range((f3 >> 48) as u16);
            let (ps0, pe0) = self.find_postings_range(&idx, s0, e0, (f0 << 16) & !0x001F_FFFF);
            let (ps1, pe1) = self.find_postings_range(&idx, s1, e1, (f1 << 16) & !0x001F_FFFF);
            let (ps2, pe2) = self.find_postings_range(&idx, s2, e2, (f2 << 16) & !0x001F_FFFF);
            let (ps3, pe3) = self.find_postings_range(&idx, s3, e3, (f3 << 16) & !0x001F_FFFF);
            self.add_postings_range(ps0, pe0, scores);
            self.add_postings_range(ps1, pe1, scores);
            self.add_postings_range(ps2, pe2, scores);
            self.add_postings_range(ps3, pe3, scores);
        }
        for &feat in rem {
            let (start, end) = idx.bucket_range((feat >> 48) as u16);
            let (ps, pe) = self.find_postings_range(&idx, start, end, (feat << 16) & !0x001F_FFFF);
            self.add_postings_range(ps, pe, scores);
        }
    }

    /// Fixed-width `[i32; 32]` 4-way software-pipelined batch accumulation for `UPOS_N = 17`
    /// (zero per-posting bounds checks via `tag & 31` + zero-`tags`-read SIMD full-17 fast path).
    #[inline]
    pub(crate) fn accumulate_i32_slice_32(&self, feats: &[u64], scores: &mut [i32; 32]) {
        debug_assert_eq!(self.header.quant_type, QuantType::I16Linear);
        let Some(idx) = self.index else {
            return;
        };
        let (chunks, rem) = feats.as_chunks::<4>();
        for &[f0, f1, f2, f3] in chunks {
            let (s0, e0) = idx.bucket_range((f0 >> 48) as u16);
            let (s1, e1) = idx.bucket_range((f1 >> 48) as u16);
            let (s2, e2) = idx.bucket_range((f2 >> 48) as u16);
            let (s3, e3) = idx.bucket_range((f3 >> 48) as u16);
            let (ps0, pe0) = self.find_postings_range(&idx, s0, e0, (f0 << 16) & !0x001F_FFFF);
            let (ps1, pe1) = self.find_postings_range(&idx, s1, e1, (f1 << 16) & !0x001F_FFFF);
            let (ps2, pe2) = self.find_postings_range(&idx, s2, e2, (f2 << 16) & !0x001F_FFFF);
            let (ps3, pe3) = self.find_postings_range(&idx, s3, e3, (f3 << 16) & !0x001F_FFFF);
            self.add_postings_range_32(ps0, pe0, scores);
            self.add_postings_range_32(ps1, pe1, scores);
            self.add_postings_range_32(ps2, pe2, scores);
            self.add_postings_range_32(ps3, pe3, scores);
        }
        for &feat in rem {
            let (start, end) = idx.bucket_range((feat >> 48) as u16);
            let (ps, pe) = self.find_postings_range(&idx, start, end, (feat << 16) & !0x001F_FFFF);
            self.add_postings_range_32(ps, pe, scores);
        }
    }

    /// Probes `feats` in 4-way pipelined batches and writes posting ranges `(p_start, p_end)`
    /// into `out` (`out.len() >= feats.len()`). Used by beam-8 2nd-order Viterbi `g2` lookup.
    #[inline]
    pub(super) fn batch_find_postings(&self, feats: &[u64], out: &mut [(usize, usize)]) {
        let Some(idx) = self.index else {
            for slot in out.iter_mut().take(feats.len()) {
                *slot = (0, 0);
            }
            return;
        };
        let mut offset = 0usize;
        let (chunks, rem) = feats.as_chunks::<4>();
        for &[f0, f1, f2, f3] in chunks {
            let (s0, e0) = idx.bucket_range((f0 >> 48) as u16);
            let (s1, e1) = idx.bucket_range((f1 >> 48) as u16);
            let (s2, e2) = idx.bucket_range((f2 >> 48) as u16);
            let (s3, e3) = idx.bucket_range((f3 >> 48) as u16);
            out[offset] = self.find_postings_range(&idx, s0, e0, (f0 << 16) & !0x001F_FFFF);
            out[offset + 1] = self.find_postings_range(&idx, s1, e1, (f1 << 16) & !0x001F_FFFF);
            out[offset + 2] = self.find_postings_range(&idx, s2, e2, (f2 << 16) & !0x001F_FFFF);
            out[offset + 3] = self.find_postings_range(&idx, s3, e3, (f3 << 16) & !0x001F_FFFF);
            offset += 4;
        }
        for &feat in rem {
            let (start, end) = idx.bucket_range((feat >> 48) as u16);
            out[offset] = self.find_postings_range(&idx, start, end, (feat << 16) & !0x001F_FFFF);
            offset += 1;
        }
    }

    #[inline(always)]
    pub(super) fn accumulate_postings_range_32(
        &self,
        range: (usize, usize),
        scores: &mut [i32; 32],
    ) {
        self.add_postings_range_32(range.0, range.1, scores);
    }
}

#[derive(Clone)]
enum Kkm1Bytes {
    Static(&'static [u8]),
    Owned(Arc<[u8]>),
}

impl Kkm1Bytes {
    #[inline]
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Static(b) => b,
            Self::Owned(b) => b,
        }
    }
}

/// Owned or `'static`-backed zero-copy scalar `KKM1` model (`Analysis` or `Lemma`),
/// `Clone + Send + Sync` with O(1) cloning and zero runtime heap allocation for embedded blobs.
#[derive(Clone)]
pub struct QuantizedModel {
    bytes: Kkm1Bytes,
    header: Kkm1Header,
    weights_f32_off: usize,
}

impl QuantizedModel {
    pub(crate) fn empty(kind: ModelKind) -> Self {
        Self {
            bytes: Kkm1Bytes::Static(&[]),
            header: Kkm1Header {
                version: KKM1_VERSION,
                model_kind: kind,
                quant_type: QuantType::I16Linear,
                schema_hash: kind.canonical_schema_hash(),
                scale: 1.0,
                entry_count: 0,
                table_capacity: KKM1_RADIX_BUCKETS as u32,
                crc32: 0,
            },
            weights_f32_off: KKM1_SCALAR_ENTRIES_OFF,
        }
    }

    pub(crate) fn from_static_verified(
        bytes: &'static [u8],
        expected_kind: ModelKind,
        expected_schema: u64,
    ) -> Result<Self> {
        let reader = Kkm1ScalarReader::from_static_verified(bytes, expected_kind, expected_schema)?;
        Ok(Self {
            bytes: Kkm1Bytes::Static(bytes),
            header: reader.header,
            weights_f32_off: reader.weights_f32_off,
        })
    }

    /// Validates an external `'static` scalar `KKM1` image (full CRC-32, schema hash, bounds).
    pub fn from_bytes(
        bytes: &'static [u8],
        expected_kind: ModelKind,
        expected_schema: u64,
    ) -> Result<Self> {
        let reader = Kkm1ScalarReader::from_bytes(bytes, expected_kind, expected_schema)?;
        Ok(Self {
            bytes: Kkm1Bytes::Static(bytes),
            header: reader.header,
            weights_f32_off: reader.weights_f32_off,
        })
    }

    /// Validates an owned `Vec<u8>` scalar `KKM1` image (full CRC-32, schema hash, bounds).
    pub fn from_vec(
        bytes: Vec<u8>,
        expected_kind: ModelKind,
        expected_schema: u64,
    ) -> Result<Self> {
        Self::from_arc(Arc::from(bytes), expected_kind, expected_schema)
    }

    /// Validates a shared `Arc<[u8]>` scalar `KKM1` image (full CRC-32, schema hash, bounds).
    pub fn from_arc(
        bytes: Arc<[u8]>,
        expected_kind: ModelKind,
        expected_schema: u64,
    ) -> Result<Self> {
        let reader = Kkm1ScalarReader::from_bytes(&bytes, expected_kind, expected_schema)?;
        Ok(Self {
            header: reader.header,
            weights_f32_off: reader.weights_f32_off,
            bytes: Kkm1Bytes::Owned(bytes),
        })
    }

    /// Validates either a `'static` borrowed slice (zero copy) or owned `Vec<u8>`.
    pub fn from_cow(
        bytes: Cow<'static, [u8]>,
        expected_kind: ModelKind,
        expected_schema: u64,
    ) -> Result<Self> {
        match bytes {
            Cow::Borrowed(slice) => Self::from_bytes(slice, expected_kind, expected_schema),
            Cow::Owned(vec) => Self::from_vec(vec, expected_kind, expected_schema),
        }
    }

    /// Copies and fully validates an arbitrary byte slice containing a scalar `KKM1` image.
    pub fn from_slice(
        bytes: &[u8],
        expected_kind: ModelKind,
        expected_schema: u64,
    ) -> Result<Self> {
        Self::from_arc(Arc::from(bytes), expected_kind, expected_schema)
    }

    #[inline]
    pub fn as_reader(&self) -> Kkm1ScalarReader<'_> {
        let bytes = self.bytes.as_slice();
        let index = RadixIndex::from_bytes(
            bytes,
            KKM1_SCALAR_SB_OFF,
            KKM1_SCALAR_REL_OFF,
            KKM1_SCALAR_ENTRIES_OFF,
            self.header.entry_count as usize,
        );
        Kkm1ScalarReader {
            bytes,
            header: self.header,
            weights_f32_off: self.weights_f32_off,
            index,
        }
    }

    #[inline]
    pub const fn header(&self) -> Kkm1Header {
        self.header
    }

    #[inline]
    pub fn get_quantized(&self, key: u64) -> i16 {
        self.as_reader().get_quantized(key)
    }

    #[inline]
    pub fn get(&self, key: u64) -> f32 {
        self.as_reader().get(key)
    }

    #[inline]
    pub fn skor(&self, features: &[u64]) -> f32 {
        self.as_reader().score(features)
    }

    #[cfg(feature = "ud")]
    #[inline]
    pub(crate) fn sum_quantized_i16(&self, keys: &[u64]) -> i32 {
        match self.as_reader().radix_index() {
            Some(idx) => idx.sum_quantized(keys),
            None => 0,
        }
    }

    #[cfg(feature = "ud")]
    #[inline]
    pub(crate) fn model_signature(&self) -> u64 {
        let h = self.header;
        (u64::from(h.crc32) << 32)
            ^ u64::from(h.entry_count)
            ^ u64::from(h.scale.to_bits()).rotate_left(13)
            ^ h.schema_hash.rotate_left(7)
            ^ (u64::from(h.quant_type as u8) << 56)
    }
}

/// Owned or `'static`-backed zero-copy grouped `Upos` `KKM1` model (`Clone + Send + Sync`).
#[derive(Clone)]
pub struct QuantizedUposModel {
    bytes: Kkm1Bytes,
    header: Kkm1Header,
    subheader: Kkm1UposSubheader,
    weights_off: usize,
    tags_off: usize,
}

impl QuantizedUposModel {
    #[cfg(feature = "ud")]
    pub(crate) fn empty() -> Self {
        Self {
            bytes: Kkm1Bytes::Static(&[]),
            header: Kkm1Header {
                version: KKM1_VERSION,
                model_kind: ModelKind::Upos,
                quant_type: QuantType::I16Linear,
                schema_hash: UPOS_SCHEMA_HASH,
                scale: 1.0,
                entry_count: 0,
                table_capacity: KKM1_RADIX_BUCKETS as u32,
                crc32: 0,
            },
            subheader: Kkm1UposSubheader {
                posting_count: 0,
                num_tags: DEFAULT_UPOS_NUM_TAGS,
            },
            weights_off: KKM1_UPOS_ENTRIES_OFF,
            tags_off: KKM1_UPOS_ENTRIES_OFF,
        }
    }

    #[cfg(feature = "ud")]
    pub(crate) fn from_static_verified(bytes: &'static [u8], expected_schema: u64) -> Result<Self> {
        let reader = Kkm1UposReader::from_static_verified(bytes, expected_schema)?;
        Ok(Self {
            bytes: Kkm1Bytes::Static(bytes),
            header: reader.header,
            subheader: reader.subheader,
            weights_off: reader.weights_off,
            tags_off: reader.tags_off,
        })
    }

    /// Validates an external `'static` UPOS `KKM1` image (full CRC-32, schema hash, bounds).
    pub fn from_bytes(bytes: &'static [u8], expected_schema: u64) -> Result<Self> {
        let reader = Kkm1UposReader::from_bytes(bytes, expected_schema)?;
        Ok(Self {
            bytes: Kkm1Bytes::Static(bytes),
            header: reader.header,
            subheader: reader.subheader,
            weights_off: reader.weights_off,
            tags_off: reader.tags_off,
        })
    }

    /// Validates an owned `Vec<u8>` UPOS `KKM1` image (full CRC-32, schema hash, bounds).
    pub fn from_vec(bytes: Vec<u8>, expected_schema: u64) -> Result<Self> {
        Self::from_arc(Arc::from(bytes), expected_schema)
    }

    /// Validates a shared `Arc<[u8]>` UPOS `KKM1` image (full CRC-32, schema hash, bounds).
    pub fn from_arc(bytes: Arc<[u8]>, expected_schema: u64) -> Result<Self> {
        let reader = Kkm1UposReader::from_bytes(&bytes, expected_schema)?;
        Ok(Self {
            header: reader.header,
            subheader: reader.subheader,
            weights_off: reader.weights_off,
            tags_off: reader.tags_off,
            bytes: Kkm1Bytes::Owned(bytes),
        })
    }

    /// Validates either a `'static` borrowed slice (zero copy) or owned `Vec<u8>`.
    pub fn from_cow(bytes: Cow<'static, [u8]>, expected_schema: u64) -> Result<Self> {
        match bytes {
            Cow::Borrowed(slice) => Self::from_bytes(slice, expected_schema),
            Cow::Owned(vec) => Self::from_vec(vec, expected_schema),
        }
    }

    /// Copies and fully validates an arbitrary byte slice containing a UPOS `KKM1` image.
    pub fn from_slice(bytes: &[u8], expected_schema: u64) -> Result<Self> {
        Self::from_arc(Arc::from(bytes), expected_schema)
    }

    #[inline]
    pub fn as_reader(&self) -> Kkm1UposReader<'_> {
        let bytes = self.bytes.as_slice();
        let m = self.header.entry_count as usize;
        let p = self.subheader.posting_count as usize;
        let index = RadixIndex::from_bytes(
            bytes,
            KKM1_UPOS_SB_OFF,
            KKM1_UPOS_REL_OFF,
            KKM1_UPOS_ENTRIES_OFF,
            m.saturating_add(1),
        );
        let tags = bytes
            .get(self.tags_off..self.tags_off.saturating_add(p))
            .unwrap_or(&[]);
        let weights_i16 = if self.header.quant_type == QuantType::I16Linear {
            bytes
                .get(self.weights_off..self.weights_off.saturating_add(p.saturating_mul(2)))
                .map_or(&[][..], |s| s.as_chunks::<2>().0)
        } else {
            &[]
        };
        Kkm1UposReader {
            bytes,
            header: self.header,
            subheader: self.subheader,
            weights_off: self.weights_off,
            tags_off: self.tags_off,
            index,
            tags,
            weights_i16,
        }
    }

    #[inline]
    pub const fn header(&self) -> Kkm1Header {
        self.header
    }

    #[inline]
    pub const fn subheader(&self) -> Kkm1UposSubheader {
        self.subheader
    }

    #[cfg(feature = "ud")]
    #[inline]
    pub(crate) fn model_signature(&self) -> u64 {
        let h = self.header;
        (u64::from(h.crc32) << 32)
            ^ u64::from(h.entry_count)
            ^ u64::from(self.subheader.posting_count).rotate_left(21)
            ^ u64::from(h.scale.to_bits()).rotate_left(13)
            ^ h.schema_hash.rotate_left(7)
            ^ (u64::from(h.quant_type as u8) << 56)
    }
}

/// Shareable scalar model source (`Static` embedded or `Owned` custom validated `KKM1`).
#[derive(Clone)]
pub(crate) enum ModelSource {
    Static(&'static QuantizedModel),
    Owned(Arc<QuantizedModel>),
}

impl ModelSource {
    #[inline]
    pub(crate) fn from_model(model: QuantizedModel) -> Self {
        Self::Owned(Arc::new(model))
    }

    #[inline]
    pub(crate) fn as_model(&self) -> &QuantizedModel {
        match self {
            Self::Static(m) => m,
            Self::Owned(m) => m,
        }
    }
}

/// Shareable UPOS model source (`Static` embedded or `Owned` custom validated `KKM1`).
#[cfg(feature = "ud")]
#[derive(Clone)]
pub(crate) enum UposModelSource {
    Static(&'static QuantizedUposModel),
    Owned(Arc<QuantizedUposModel>),
}

#[cfg(feature = "ud")]
impl UposModelSource {
    #[inline]
    pub(crate) fn from_model(model: QuantizedUposModel) -> Self {
        Self::Owned(Arc::new(model))
    }

    #[inline]
    pub(crate) fn as_model(&self) -> &QuantizedUposModel {
        match self {
            Self::Static(m) => m,
            Self::Owned(m) => m,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn readers_are_copy_send_sync_and_reject_invalid_headers() {
        fn assert_copy_send_sync<T: Copy + Send + Sync>() {}
        assert_copy_send_sync::<Kkm1ScalarReader<'static>>();
        assert_copy_send_sync::<Kkm1UposReader<'static>>();

        assert!(matches!(
            Kkm1ScalarReader::from_bytes(&[], ModelKind::Analysis, ANALYSIS_SCHEMA_HASH),
            Err(KokekError::TruncatedData { format: "KKM1", .. })
        ));
        assert!(matches!(
            Kkm1UposReader::from_bytes(&[0u8; 32], UPOS_SCHEMA_HASH),
            Err(KokekError::InvalidMagic { .. })
        ));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn production_kkm1_artifacts_validate_and_reject_drift_and_overflow() {
        let data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data");

        let secim_bytes = std::fs::read(data_dir.join("secim.kkm1")).expect("read secim.kkm1");
        let secim =
            Kkm1ScalarReader::from_bytes(&secim_bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)
                .expect("validate secim.kkm1");
        assert_eq!(secim.header().entry_count, 166_125);
        assert_eq!(secim.header().quant_type, QuantType::I16Linear);

        // Schema mismatch (including legacy V2Full schema hash with valid CRC-32) and model kind mismatch rejected.
        assert!(matches!(
            Kkm1ScalarReader::from_bytes(
                &secim_bytes,
                ModelKind::Analysis,
                ANALYSIS_SCHEMA_HASH ^ 1
            ),
            Err(KokekError::SchemaMismatch { model: "secim", .. })
        ));
        let mut legacy_v2 = secim_bytes.clone();
        legacy_v2[8..16].copy_from_slice(&ANALYSIS_SCHEMA_HASH_V2.to_le_bytes());
        let v2_crc = crc32_update(crc32_update(0, &legacy_v2[0..28]), &legacy_v2[32..]);
        legacy_v2[28..32].copy_from_slice(&v2_crc.to_le_bytes());
        assert!(matches!(
            Kkm1ScalarReader::from_bytes(&legacy_v2, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH),
            Err(KokekError::SchemaMismatch {
                model: "secim",
                expected,
                found,
            }) if expected == ANALYSIS_SCHEMA_HASH && found == ANALYSIS_SCHEMA_HASH_V2
        ));
        assert!(matches!(
            Kkm1ScalarReader::from_bytes(&secim_bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH),
            Err(KokekError::ModelKindMismatch {
                expected: 2,
                found: 1
            })
        ));

        #[cfg(feature = "ud")]
        {
            let lemma_bytes = kokek_ud_data::LEMMA_KKM1;
            let lemma =
                Kkm1ScalarReader::from_bytes(lemma_bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH)
                    .expect("validate lemma.kkm1");
            assert_eq!(lemma.header().entry_count, 60_695);

            let upos_bytes = kokek_ud_data::UPOS_KKM1;
            let upos = Kkm1UposReader::from_bytes(upos_bytes, UPOS_SCHEMA_HASH)
                .expect("validate upos.kkm1");
            assert_eq!(upos.header().entry_count, 110_000);
            assert_eq!(upos.subheader().posting_count, 309_679);
            assert_eq!(upos.subheader().num_tags, 17);

            // 32-bit overflow craft on UPOS entry_count = u32::MAX with recomputed CRC-32.
            let mut bad_upos = upos_bytes[..KKM1_UPOS_ENTRIES_OFF].to_vec();
            bad_upos[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
            let crc = crc32_update(crc32_update(0, &bad_upos[0..28]), &bad_upos[32..]);
            bad_upos[28..32].copy_from_slice(&crc.to_le_bytes());
            assert!(matches!(
                Kkm1UposReader::from_bytes(&bad_upos, UPOS_SCHEMA_HASH),
                Err(KokekError::InvalidLayout { format: "KKM1", .. }
                    | KokekError::TruncatedData { format: "KKM1", .. })
            ));
        }
    }
}
