//! Zero-copy `KKM1` quantized model readers (`Kkm1ScalarReader` & `Kkm1UposReader`).
//!
//! Implements `docs/specs/binary-formats.md` §4 and §6 byte-for-byte for `Analysis` (`secim.kkm1`),
//! `Lemma` (`lemma.kkm1`), and grouped `Upos` (`upos.kkm1`) models in both `I16Linear` and `F32`,
//! with zero external dependencies, `#![forbid(unsafe_code)]`, zero production `.unwrap()`, and
//! 32-bit `wasm32`-safe checked arithmetic.

use crate::error::{KokekError, Result};
use crate::lexicon::binutil::{
    crc32_update, fnv1a_64, read_f32_le, read_i16_le, read_u16_le, read_u32_le, read_u64_le,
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

/// Canonical `schema_hash` for `secim.kkm1` (`model_kind = 1`, Analysis).
pub const ANALYSIS_SCHEMA_HASH: u64 = fnv1a_64(
    b"kokek:kkm1:analysis:v1|fx=517cc1b727220a95|pos=1..19|tpl=1..21,51..59,63..69,90..94",
);

/// Canonical `schema_hash` for `lemma.kkm1` (`model_kind = 2`, Lemma).
pub const LEMMA_SCHEMA_HASH: u64 =
    fnv1a_64(b"kokek:kkm1:lemma:v1|fx=517cc1b727220a95|pos=1..19|tpl=1..21,31..49,70..84");

/// Canonical `schema_hash` for `upos.kkm1` (`model_kind = 3`, Upos).
pub const UPOS_SCHEMA_HASH: u64 =
    fnv1a_64(b"kokek:kkm1:upos:v1|fx=517cc1b727220a95|pos=1..19|upos=17|tpl=100..163");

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

#[inline]
fn bucket_range(bytes: &[u8], sb_off: usize, rel_off: usize, b: usize) -> Option<(usize, usize)> {
    let sb = b >> 6;
    let base = read_u32_le(bytes, sb_off + sb * 4)?;
    let start = base.checked_add(u32::from(read_u16_le(bytes, rel_off + b * 2)?))?;
    let end = if (b & 63) != 63 {
        base.checked_add(u32::from(read_u16_le(bytes, rel_off + (b + 1) * 2)?))?
    } else {
        read_u32_le(bytes, sb_off + (sb + 1) * 4)?
    };
    Some((start as usize, end as usize))
}

/// Zero-copy, fully validated reader for scalar `KKM1` models (`Analysis` and `Lemma`).
#[derive(Clone, Copy)]
pub struct Kkm1ScalarReader<'a> {
    bytes: &'a [u8],
    header: Kkm1Header,
    weights_f32_off: usize,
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
    #[allow(dead_code)]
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

        Ok(Self {
            bytes,
            header,
            weights_f32_off,
        })
    }

    #[inline]
    pub const fn header(&self) -> Kkm1Header {
        self.header
    }

    /// Returns the quantized `i16` weight (`0` on miss; valid for `QuantType::I16Linear`).
    #[inline]
    pub fn get_quantized(&self, key: u64) -> i16 {
        let b = (key >> 48) as usize;
        let Some((start, end)) =
            bucket_range(self.bytes, KKM1_SCALAR_SB_OFF, KKM1_SCALAR_REL_OFF, b)
        else {
            return 0;
        };
        let target_hi = key << 16;
        for idx in start..end {
            let entry = read_u64_le(self.bytes, KKM1_SCALAR_ENTRIES_OFF + idx * 8).unwrap_or(0);
            let entry_hi = entry & !0xFFFF;
            if entry_hi == target_hi {
                return (entry & 0xFFFF) as u16 as i16;
            }
            if entry_hi > target_hi {
                break;
            }
        }
        0
    }

    /// Returns the dequantized (or exact `F32`) weight for `key` (`0.0` on miss).
    #[inline]
    pub fn get(&self, key: u64) -> f32 {
        match self.header.quant_type {
            QuantType::I16Linear => f32::from(self.get_quantized(key)) * self.header.scale,
            QuantType::F32 => {
                let b = (key >> 48) as usize;
                let Some((start, end)) =
                    bucket_range(self.bytes, KKM1_SCALAR_SB_OFF, KKM1_SCALAR_REL_OFF, b)
                else {
                    return 0.0;
                };
                let target_hi = key << 16;
                for idx in start..end {
                    let entry =
                        read_u64_le(self.bytes, KKM1_SCALAR_ENTRIES_OFF + idx * 8).unwrap_or(0);
                    let entry_hi = entry & !0xFFFF;
                    if entry_hi == target_hi {
                        return read_f32_le(self.bytes, self.weights_f32_off + idx * 4)
                            .unwrap_or(0.0);
                    }
                    if entry_hi > target_hi {
                        break;
                    }
                }
                0.0
            }
        }
    }

    /// Sums the weights of all feature hashes in `features`.
    #[inline]
    pub fn score(&self, features: &[u64]) -> f32 {
        match self.header.quant_type {
            QuantType::I16Linear => {
                let sum_q: i32 = features
                    .iter()
                    .map(|&k| i32::from(self.get_quantized(k)))
                    .sum();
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
}

impl<'a> Kkm1UposReader<'a> {
    /// Validates every rule in `docs/specs/binary-formats.md` §6 (steps 1–11), including full
    /// IEEE CRC-32 and 32-bit `wasm32`-safe overflow checks.
    pub fn from_bytes(bytes: &'a [u8], expected_schema: u64) -> Result<Self> {
        Self::parse_inner(bytes, expected_schema, true)
    }

    /// O(1) fast-path loader for compile-time `include_bytes!` artifacts (skips linear CRC-32 and
    /// posting walk in release builds; still runs full validation in `#[cfg(debug_assertions)]`).
    #[allow(dead_code)]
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
                prev_post = post;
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

        Ok(Self {
            bytes,
            header,
            subheader: Kkm1UposSubheader {
                posting_count,
                num_tags,
            },
            weights_off,
            tags_off,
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
        let feat = feat & !31;
        let b = (feat >> 48) as usize;
        let Some((start, end)) = bucket_range(self.bytes, KKM1_UPOS_SB_OFF, KKM1_UPOS_REL_OFF, b)
        else {
            return;
        };
        let target_lo43 = (feat >> 5) & 0x07FF_FFFF_FFFF;
        for idx in start..end {
            let entry = read_u64_le(self.bytes, KKM1_UPOS_ENTRIES_OFF + idx * 8).unwrap_or(0);
            let lo43 = entry >> 21;
            if lo43 == target_lo43 {
                let p_start = (entry & 0x001F_FFFF) as usize;
                let next_entry =
                    read_u64_le(self.bytes, KKM1_UPOS_ENTRIES_OFF + (idx + 1) * 8).unwrap_or(0);
                let p_end = (next_entry & 0x001F_FFFF) as usize;
                for p in p_start..p_end {
                    let Some(&tag) = self.bytes.get(self.tags_off + p) else {
                        break;
                    };
                    let w = match self.header.quant_type {
                        QuantType::I16Linear => {
                            let q = read_i16_le(self.bytes, self.weights_off + p * 2).unwrap_or(0);
                            f32::from(q) * self.header.scale
                        }
                        QuantType::F32 => {
                            read_f32_le(self.bytes, self.weights_off + p * 4).unwrap_or(0.0)
                        }
                    };
                    visitor(tag, w);
                }
                return;
            }
            if lo43 > target_lo43 {
                break;
            }
        }
    }

    /// Accumulates integer `i32` quantized scores into `scores[tag]` (fast path for `I16Linear`).
    pub fn accumulate_i32(&self, feat: u64, scores: &mut [i32]) {
        debug_assert_eq!(self.header.quant_type, QuantType::I16Linear);
        let feat = feat & !31;
        let b = (feat >> 48) as usize;
        let Some((start, end)) = bucket_range(self.bytes, KKM1_UPOS_SB_OFF, KKM1_UPOS_REL_OFF, b)
        else {
            return;
        };
        let target_lo43 = (feat >> 5) & 0x07FF_FFFF_FFFF;
        for idx in start..end {
            let entry = read_u64_le(self.bytes, KKM1_UPOS_ENTRIES_OFF + idx * 8).unwrap_or(0);
            let lo43 = entry >> 21;
            if lo43 == target_lo43 {
                let p_start = (entry & 0x001F_FFFF) as usize;
                let next_entry =
                    read_u64_le(self.bytes, KKM1_UPOS_ENTRIES_OFF + (idx + 1) * 8).unwrap_or(0);
                let p_end = (next_entry & 0x001F_FFFF) as usize;
                for p in p_start..p_end {
                    let Some(&raw_tag) = self.bytes.get(self.tags_off + p) else {
                        break;
                    };
                    let tag = raw_tag as usize;
                    let q = read_i16_le(self.bytes, self.weights_off + p * 2).unwrap_or(0);
                    if let Some(slot) = scores.get_mut(tag) {
                        *slot += i32::from(q);
                    }
                }
                return;
            }
            if lo43 > target_lo43 {
                break;
            }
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
        let data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");

        let secim_bytes = std::fs::read(data_dir.join("secim.kkm1")).expect("read secim.kkm1");
        let secim =
            Kkm1ScalarReader::from_bytes(&secim_bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)
                .expect("validate secim.kkm1");
        assert_eq!(secim.header().entry_count, 164_452);
        assert_eq!(secim.header().quant_type, QuantType::I16Linear);

        // Schema mismatch and model kind mismatch rejected with typed KokekError.
        assert!(matches!(
            Kkm1ScalarReader::from_bytes(
                &secim_bytes,
                ModelKind::Analysis,
                ANALYSIS_SCHEMA_HASH ^ 1
            ),
            Err(KokekError::SchemaMismatch { model: "secim", .. })
        ));
        assert!(matches!(
            Kkm1ScalarReader::from_bytes(&secim_bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH),
            Err(KokekError::ModelKindMismatch {
                expected: 2,
                found: 1
            })
        ));

        let lemma_bytes = std::fs::read(data_dir.join("lemma.kkm1")).expect("read lemma.kkm1");
        let lemma = Kkm1ScalarReader::from_bytes(&lemma_bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH)
            .expect("validate lemma.kkm1");
        assert_eq!(lemma.header().entry_count, 117_386);

        let upos_bytes = std::fs::read(data_dir.join("upos.kkm1")).expect("read upos.kkm1");
        let upos =
            Kkm1UposReader::from_bytes(&upos_bytes, UPOS_SCHEMA_HASH).expect("validate upos.kkm1");
        assert_eq!(upos.header().entry_count, 65_800);
        assert_eq!(upos.subheader().posting_count, 120_160);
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
