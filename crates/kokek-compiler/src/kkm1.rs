//! `KKM1` versioned zero-copy quantized model encoder and full validating reader.
//!
//! Implements `docs/specs/binary-formats.md` §4 and §6 byte-for-byte for `Analysis` (`secim.kkm1`),
//! `Lemma` (`lemma.kkm1`), and grouped `Upos` (`upos.kkm1`) models in both `I16Linear` and `F32`.

use std::collections::BTreeMap;

use crate::CompilerError;
use crate::hash::{ANALYSIS_SCHEMA_HASH, LEMMA_SCHEMA_HASH, UPOS_SCHEMA_HASH, crc32_update};
use crate::io_util::{
    pad_to_align, read_f32_le, read_i16_le, read_u16_le, read_u32_le, read_u64_le,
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

/// Canonical `model_kind` discriminants (`KKM1` header byte 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ModelKind {
    Analysis = 1,
    Lemma = 2,
    Upos = 3,
}

impl ModelKind {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Analysis),
            2 => Some(Self::Lemma),
            3 => Some(Self::Upos),
            _ => None,
        }
    }

    pub fn canonical_schema_hash(self) -> u64 {
        match self {
            Self::Analysis => ANALYSIS_SCHEMA_HASH,
            Self::Lemma => LEMMA_SCHEMA_HASH,
            Self::Upos => UPOS_SCHEMA_HASH,
        }
    }

    pub fn name(self) -> &'static str {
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
    pub fn from_u8(v: u8) -> Option<Self> {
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

/// Quantization error metrics emitted by [`encode_kkm1`].
#[derive(Clone, Copy, Debug)]
pub struct QuantStats {
    pub input_pairs: usize,
    pub min_weight: f32,
    pub max_weight: f32,
    pub max_abs: f32,
    pub scale: f32,
    pub max_abs_err: f64,
    pub mean_abs_err: f64,
    pub rmse: f64,
    pub zero_collapsed: usize,
}

/// Output of `KKM1` compilation.
pub struct Kkm1BuildOutput {
    pub bytes: Vec<u8>,
    pub header: Kkm1Header,
    pub upos_subheader: Option<Kkm1UposSubheader>,
    pub stats: QuantStats,
}

/// Parses a legacy headerless `data/*.bin` file (`(u64, f32)` little-endian pairs).
pub fn parse_legacy_bin(bytes: &[u8]) -> Result<Vec<(u64, f32)>, CompilerError> {
    if !bytes.len().is_multiple_of(12) {
        return Err(CompilerError::InvalidLayout {
            format: "legacy-bin",
            detail: "legacy .bin byte length is not a multiple of 12",
        });
    }
    let count = bytes.len() / 12;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = i * 12;
        let k = read_u64_le(bytes, base).ok_or(CompilerError::InvalidLayout {
            format: "legacy-bin",
            detail: "failed reading legacy key",
        })?;
        let w = read_f32_le(bytes, base + 8).ok_or(CompilerError::InvalidLayout {
            format: "legacy-bin",
            detail: "failed reading legacy weight",
        })?;
        if !w.is_finite() {
            return Err(CompilerError::InvalidLayout {
                format: "legacy-bin",
                detail: "non-finite weight in legacy .bin",
            });
        }
        out.push((k, w));
    }
    Ok(out)
}

#[inline]
fn quantize_i16(w: f32, scale: f32) -> i16 {
    let q = (f64::from(w) / f64::from(scale)).round();
    q.clamp(-32767.0, 32767.0) as i16
}

fn compute_scale_and_stats(
    entries: &[(u64, f32)],
    quant: QuantType,
) -> Result<QuantStats, CompilerError> {
    if entries.is_empty() {
        return Ok(QuantStats {
            input_pairs: 0,
            min_weight: 0.0,
            max_weight: 0.0,
            max_abs: 0.0,
            scale: 1.0,
            max_abs_err: 0.0,
            mean_abs_err: 0.0,
            rmse: 0.0,
            zero_collapsed: 0,
        });
    }
    let mut min_w = f32::INFINITY;
    let mut max_w = f32::NEG_INFINITY;
    let mut max_abs = 0.0f32;
    for &(_, w) in entries {
        if !w.is_finite() {
            return Err(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "non-finite weight cannot be encoded",
            });
        }
        if w < min_w {
            min_w = w;
        }
        if w > max_w {
            max_w = w;
        }
        let a = w.abs();
        if a > max_abs {
            max_abs = a;
        }
    }
    let scale = match quant {
        QuantType::F32 => 1.0f32,
        QuantType::I16Linear => {
            if max_abs == 0.0 {
                1.0f32
            } else {
                (f64::from(max_abs) / 32767.0) as f32
            }
        }
    };
    if !scale.is_finite() || scale <= 0.0 {
        return Err(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "computed scale is non-finite or non-positive",
        });
    }

    let mut max_abs_err = 0.0f64;
    let mut sum_abs_err = 0.0f64;
    let mut sum_sq_err = 0.0f64;
    let mut zero_collapsed = 0usize;
    if quant == QuantType::I16Linear {
        for &(_, w) in entries {
            let q = quantize_i16(w, scale);
            if q == 0 && w != 0.0 {
                zero_collapsed += 1;
            }
            let dq = f64::from(q) * f64::from(scale);
            let err = (f64::from(w) - dq).abs();
            if err > max_abs_err {
                max_abs_err = err;
            }
            sum_abs_err += err;
            sum_sq_err += err * err;
        }
    }
    let n = entries.len() as f64;
    Ok(QuantStats {
        input_pairs: entries.len(),
        min_weight: min_w,
        max_weight: max_w,
        max_abs,
        scale,
        max_abs_err,
        mean_abs_err: sum_abs_err / n,
        rmse: (sum_sq_err / n).sqrt(),
        zero_collapsed,
    })
}

/// Filters `(key, weight)` pairs by magnitude, retaining entries with `|weight| >= threshold`.
///
/// When `threshold == 0.0`, all finite entries are kept verbatim. Non-finite or negative
/// thresholds are rejected with [`CompilerError::InvalidLayout`].
pub fn prune_entries_by_magnitude(
    entries: &[(u64, f32)],
    threshold: f32,
) -> Result<Vec<(u64, f32)>, CompilerError> {
    if !threshold.is_finite() || threshold < 0.0 {
        return Err(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "prune threshold must be finite and >= 0.0",
        });
    }
    if threshold == 0.0 {
        return Ok(entries.to_vec());
    }
    Ok(entries
        .iter()
        .copied()
        .filter(|&(_, w)| w.abs() >= threshold)
        .collect())
}

/// Encodes `(u64, f32)` model weights into a byte-exact `KKM1` binary image.
///
/// For `ModelKind::Upos`, keys must use the canonical `(feat & !31) | tag` encoding with
/// `tag < DEFAULT_UPOS_NUM_TAGS` (17).
pub fn encode_kkm1(
    entries: &[(u64, f32)],
    kind: ModelKind,
    quant: QuantType,
    schema_hash: u64,
) -> Result<Kkm1BuildOutput, CompilerError> {
    let stats = compute_scale_and_stats(entries, quant)?;
    let scale = stats.scale;

    match kind {
        ModelKind::Analysis | ModelKind::Lemma => {
            // Check duplicate keys while bucketing by top 16 bits.
            let mut buckets: Vec<Vec<(u64, f32)>> = vec![Vec::new(); KKM1_RADIX_BUCKETS];
            for &(k, w) in entries {
                buckets[(k >> 48) as usize].push((k & 0xFFFF_FFFF_FFFF, w));
            }
            let mut bucket_offsets = Vec::with_capacity(KKM1_RADIX_BUCKETS + 1);
            bucket_offsets.push(0u32);
            let mut flat_entries = Vec::with_capacity(entries.len());
            let mut flat_weights_f32 = if quant == QuantType::F32 {
                Vec::with_capacity(entries.len())
            } else {
                Vec::new()
            };

            for bucket in &mut buckets {
                bucket.sort_unstable_by_key(|&(lo48, _)| lo48);
                for win in bucket.windows(2) {
                    if win[0].0 == win[1].0 {
                        return Err(CompilerError::InvalidLayout {
                            format: "KKM1",
                            detail: "duplicate feature key in scalar model",
                        });
                    }
                }
                for &(lo48, w) in bucket.iter() {
                    match quant {
                        QuantType::I16Linear => {
                            let q = quantize_i16(w, scale);
                            flat_entries.push((lo48 << 16) | u64::from(q as u16));
                        }
                        QuantType::F32 => {
                            flat_entries.push(lo48 << 16);
                            flat_weights_f32.push(w);
                        }
                    }
                }
                let next_off = u32::try_from(flat_entries.len()).map_err(|_| {
                    CompilerError::InvalidLayout {
                        format: "KKM1",
                        detail: "entry_count exceeds u32::MAX",
                    }
                })?;
                bucket_offsets.push(next_off);
            }

            let entry_count = flat_entries.len() as u32;
            let mut buf = Vec::with_capacity(
                KKM1_SCALAR_ENTRIES_OFF + flat_entries.len() * 8 + flat_weights_f32.len() * 4 + 8,
            );
            buf.resize(KKM1_HEADER_SIZE, 0);
            write_radix_index(&mut buf, &bucket_offsets)?;
            debug_assert_eq!(buf.len(), KKM1_SCALAR_ENTRIES_OFF);

            for &e in &flat_entries {
                buf.extend_from_slice(&e.to_le_bytes());
            }
            for &w in &flat_weights_f32 {
                buf.extend_from_slice(&w.to_le_bytes());
            }
            pad_to_align(&mut buf, 8);

            let header =
                finalize_kkm1_header(&mut buf, kind, quant, schema_hash, scale, entry_count);
            Ok(Kkm1BuildOutput {
                bytes: buf,
                header,
                upos_subheader: None,
                stats,
            })
        }
        ModelKind::Upos => {
            let num_tags = DEFAULT_UPOS_NUM_TAGS;
            // Group by feat = k & !31.
            let mut groups: BTreeMap<u64, Vec<(u8, f32)>> = BTreeMap::new();
            for &(k, w) in entries {
                let tag = (k & 31) as u8;
                if tag >= num_tags {
                    return Err(CompilerError::InvalidLayout {
                        format: "KKM1",
                        detail: "UPOS tag id >= num_tags",
                    });
                }
                groups.entry(k & !31).or_default().push((tag, w));
            }
            let total_postings: usize = groups.values().map(Vec::len).sum();
            if total_postings > MAX_UPOS_POSTINGS {
                return Err(CompilerError::InvalidLayout {
                    format: "KKM1",
                    detail: "UPOS posting_count exceeds 21-bit limit (0x1F_FFFF)",
                });
            }

            type UposBucketItem = (u64, Vec<(u8, f32)>);
            let mut buckets: Vec<Vec<UposBucketItem>> = vec![Vec::new(); KKM1_RADIX_BUCKETS];
            for (feat, mut pairs) in groups {
                pairs.sort_unstable_by_key(|&(t, _)| t);
                for win in pairs.windows(2) {
                    if win[0].0 == win[1].0 {
                        return Err(CompilerError::InvalidLayout {
                            format: "KKM1",
                            detail: "duplicate (feat, tag) key in UPOS model",
                        });
                    }
                }
                buckets[(feat >> 48) as usize].push((feat & 0xFFFF_FFFF_FFFF, pairs));
            }

            let mut bucket_offsets = Vec::with_capacity(KKM1_RADIX_BUCKETS + 1);
            bucket_offsets.push(0u32);
            let mut feat_entries: Vec<u64> = Vec::with_capacity(entries.len() / 2 + 1);
            let mut weights_bytes: Vec<u8> = Vec::with_capacity(
                total_postings * if quant == QuantType::I16Linear { 2 } else { 4 },
            );
            let mut tags: Vec<u8> = Vec::with_capacity(total_postings);

            for bucket in &mut buckets {
                bucket.sort_unstable_by_key(|(lo48, _)| *lo48);
                for (lo48, pairs) in bucket.iter() {
                    debug_assert_eq!(lo48 & 31, 0);
                    let lo43 = lo48 >> 5;
                    let post_off = tags.len() as u64;
                    feat_entries.push((lo43 << 21) | post_off);
                    for &(tag, w) in pairs {
                        tags.push(tag);
                        match quant {
                            QuantType::I16Linear => {
                                let q = quantize_i16(w, scale);
                                weights_bytes.extend_from_slice(&q.to_le_bytes());
                            }
                            QuantType::F32 => {
                                weights_bytes.extend_from_slice(&w.to_le_bytes());
                            }
                        }
                    }
                }
                bucket_offsets.push(feat_entries.len() as u32);
            }
            let unique_feats = feat_entries.len() as u32;
            let posting_count = tags.len() as u32;
            // Final sentinel entry holding total posting_count.
            feat_entries.push(u64::from(posting_count));

            let mut buf = Vec::with_capacity(
                KKM1_UPOS_ENTRIES_OFF
                    + feat_entries.len() * 8
                    + weights_bytes.len()
                    + tags.len()
                    + 8,
            );
            buf.resize(KKM1_HEADER_SIZE + KKM1_UPOS_SUBHEADER_SIZE, 0);
            // Write 8-byte UPOS sub-header at offset 32..40.
            buf[32..36].copy_from_slice(&posting_count.to_le_bytes());
            buf[36] = num_tags;
            buf[37..40].copy_from_slice(&[0, 0, 0]);

            write_radix_index(&mut buf, &bucket_offsets)?;
            debug_assert_eq!(buf.len(), KKM1_UPOS_ENTRIES_OFF);

            for &e in &feat_entries {
                buf.extend_from_slice(&e.to_le_bytes());
            }
            buf.extend_from_slice(&weights_bytes);
            buf.extend_from_slice(&tags);
            pad_to_align(&mut buf, 8);

            let header =
                finalize_kkm1_header(&mut buf, kind, quant, schema_hash, scale, unique_feats);
            Ok(Kkm1BuildOutput {
                bytes: buf,
                header,
                upos_subheader: Some(Kkm1UposSubheader {
                    posting_count,
                    num_tags,
                }),
                stats,
            })
        }
    }
}

fn write_radix_index(buf: &mut Vec<u8>, bucket_offsets: &[u32]) -> Result<(), CompilerError> {
    debug_assert_eq!(bucket_offsets.len(), KKM1_RADIX_BUCKETS + 1);
    for sb in 0..KKM1_SUPERBLOCKS {
        buf.extend_from_slice(&bucket_offsets[sb * KKM1_SUPERBLOCK_SPAN].to_le_bytes());
    }
    buf.extend_from_slice(&bucket_offsets[KKM1_RADIX_BUCKETS].to_le_bytes());
    // 4-byte zero alignment padding so `entries` sits on an 8-byte boundary.
    buf.extend_from_slice(&[0, 0, 0, 0]);
    for sb in 0..KKM1_SUPERBLOCKS {
        let base = bucket_offsets[sb * KKM1_SUPERBLOCK_SPAN];
        for j in 0..KKM1_SUPERBLOCK_SPAN {
            let b = sb * KKM1_SUPERBLOCK_SPAN + j;
            let delta = bucket_offsets[b] - base;
            let rel = u16::try_from(delta).map_err(|_| CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "radix superblock rel_offset exceeds u16::MAX",
            })?;
            buf.extend_from_slice(&rel.to_le_bytes());
        }
    }
    Ok(())
}

fn finalize_kkm1_header(
    buf: &mut [u8],
    kind: ModelKind,
    quant: QuantType,
    schema_hash: u64,
    scale: f32,
    entry_count: u32,
) -> Kkm1Header {
    let table_capacity = KKM1_RADIX_BUCKETS as u32;
    buf[0..4].copy_from_slice(&KKM1_MAGIC);
    buf[4..6].copy_from_slice(&KKM1_VERSION.to_le_bytes());
    buf[6] = kind as u8;
    buf[7] = quant as u8;
    buf[8..16].copy_from_slice(&schema_hash.to_le_bytes());
    buf[16..20].copy_from_slice(&scale.to_le_bytes());
    buf[20..24].copy_from_slice(&entry_count.to_le_bytes());
    buf[24..28].copy_from_slice(&table_capacity.to_le_bytes());
    let crc = crc32_update(crc32_update(0, &buf[0..28]), &buf[32..]);
    buf[28..32].copy_from_slice(&crc.to_le_bytes());

    Kkm1Header {
        version: KKM1_VERSION,
        model_kind: kind,
        quant_type: quant,
        schema_hash,
        scale,
        entry_count,
        table_capacity,
        crc32: crc,
    }
}

fn parse_and_validate_common_header(
    bytes: &[u8],
    expected_kind: ModelKind,
    expected_schema: u64,
) -> Result<Kkm1Header, CompilerError> {
    if bytes.len() < KKM1_HEADER_SIZE {
        return Err(CompilerError::TruncatedData {
            format: "KKM1",
            expected_min: KKM1_HEADER_SIZE,
            actual: bytes.len(),
        });
    }
    let found_magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
    if found_magic != KKM1_MAGIC {
        return Err(CompilerError::InvalidMagic {
            expected: KKM1_MAGIC,
            found: found_magic,
        });
    }
    let version = read_u16_le(bytes, 4).ok_or(CompilerError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read version",
    })?;
    if version != KKM1_VERSION {
        return Err(CompilerError::UnsupportedVersion {
            format: "KKM1",
            found: version,
            supported: KKM1_VERSION,
        });
    }
    let raw_kind = bytes[6];
    let Some(model_kind) = ModelKind::from_u8(raw_kind) else {
        return Err(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "unknown model_kind",
        });
    };
    if model_kind != expected_kind {
        return Err(CompilerError::ModelKindMismatch {
            expected: expected_kind as u8,
            found: raw_kind,
        });
    }
    let Some(quant_type) = QuantType::from_u8(bytes[7]) else {
        return Err(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "unsupported quant_type",
        });
    };
    let schema_hash = read_u64_le(bytes, 8).ok_or(CompilerError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read schema_hash",
    })?;
    if schema_hash != expected_schema {
        return Err(CompilerError::SchemaMismatch {
            model: expected_kind.name(),
            expected: expected_schema,
            found: schema_hash,
        });
    }
    let scale = read_f32_le(bytes, 16).ok_or(CompilerError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read scale",
    })?;
    if !scale.is_finite() || scale <= 0.0 {
        return Err(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "invalid scale (must be finite and > 0.0)",
        });
    }
    let entry_count = read_u32_le(bytes, 20).ok_or(CompilerError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read entry_count",
    })?;
    let table_capacity = read_u32_le(bytes, 24).ok_or(CompilerError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read table_capacity",
    })?;
    if table_capacity != KKM1_RADIX_BUCKETS as u32 {
        return Err(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "unsupported table_capacity (expected 65536)",
        });
    }
    let crc32_expected = read_u32_le(bytes, 28).ok_or(CompilerError::InvalidLayout {
        format: "KKM1",
        detail: "cannot read crc32",
    })?;
    let crc32_actual = crc32_update(crc32_update(0, &bytes[0..28]), &bytes[32..]);
    if crc32_actual != crc32_expected {
        return Err(CompilerError::CorruptChecksum {
            format: "KKM1",
            expected: crc32_expected,
            actual: crc32_actual,
        });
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
) -> Result<(), CompilerError> {
    if bytes.get(pad_off..pad_off + 4) != Some(&[0, 0, 0, 0][..]) {
        return Err(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "non-zero pad4 in radix index",
        });
    }
    if read_u32_le(bytes, sb_off) != Some(0) {
        return Err(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "superblocks[0] != 0",
        });
    }
    if read_u32_le(bytes, sb_off + KKM1_SUPERBLOCKS * 4) != Some(entry_count) {
        return Err(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "superblocks[1024] != entry_count",
        });
    }
    let mut prev = 0u32;
    for sb in 0..KKM1_SUPERBLOCKS {
        let base = read_u32_le(bytes, sb_off + sb * 4).ok_or(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "superblock read failed",
        })?;
        if base < prev {
            return Err(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "non-monotonic superblocks",
            });
        }
        let b0 = sb * KKM1_SUPERBLOCK_SPAN;
        if read_u16_le(bytes, rel_off + b0 * 2) != Some(0) {
            return Err(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "rel_offsets[sb * 64] != 0",
            });
        }
        for j in 0..KKM1_SUPERBLOCK_SPAN {
            let rel =
                read_u16_le(bytes, rel_off + (b0 + j) * 2).ok_or(CompilerError::InvalidLayout {
                    format: "KKM1",
                    detail: "rel_offset read failed",
                })?;
            let val = base
                .checked_add(u32::from(rel))
                .ok_or(CompilerError::InvalidLayout {
                    format: "KKM1",
                    detail: "bucket offset overflow",
                })?;
            if val < prev || val > entry_count {
                return Err(CompilerError::InvalidLayout {
                    format: "KKM1",
                    detail: "non-monotonic bucket offsets",
                });
            }
            prev = val;
        }
    }
    if entry_count < prev {
        return Err(CompilerError::InvalidLayout {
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
pub struct Kkm1ScalarReader<'a> {
    bytes: &'a [u8],
    header: Kkm1Header,
    weights_f32_off: usize,
}

impl<'a> Kkm1ScalarReader<'a> {
    /// Validates every rule in `docs/specs/binary-formats.md` §6 (steps 1–11).
    pub fn from_bytes(
        bytes: &'a [u8],
        expected_kind: ModelKind,
        expected_schema: u64,
    ) -> Result<Self, CompilerError> {
        if expected_kind == ModelKind::Upos {
            return Err(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "use Kkm1UposReader for Upos models",
            });
        }
        let header = parse_and_validate_common_header(bytes, expected_kind, expected_schema)?;
        let n = header.entry_count as usize;
        let entries_bytes = n.checked_mul(8).ok_or(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "entries byte length overflow",
        })?;
        let weights_f32_off = KKM1_SCALAR_ENTRIES_OFF.checked_add(entries_bytes).ok_or(
            CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "weights offset overflow",
            },
        )?;
        let weights_bytes = match header.quant_type {
            QuantType::I16Linear => 0usize,
            QuantType::F32 => n.checked_mul(4).ok_or(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "f32 weights byte length overflow",
            })?,
        };
        let expected_len =
            weights_f32_off
                .checked_add(weights_bytes)
                .ok_or(CompilerError::InvalidLayout {
                    format: "KKM1",
                    detail: "total byte length overflow",
                })?;
        let expected_padded_len =
            expected_len
                .checked_next_multiple_of(8)
                .ok_or(CompilerError::InvalidLayout {
                    format: "KKM1",
                    detail: "total padded byte length overflow",
                })?;
        if bytes.len() < expected_padded_len {
            return Err(CompilerError::TruncatedData {
                format: "KKM1",
                expected_min: expected_padded_len,
                actual: bytes.len(),
            });
        }
        if bytes.len() > expected_padded_len {
            return Err(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "trailing bytes after KKM1 payload",
            });
        }
        if bytes[expected_len..expected_padded_len]
            .iter()
            .any(|&b| b != 0)
        {
            return Err(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "non-zero tail padding",
            });
        }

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
                    return Err(CompilerError::InvalidLayout {
                        format: "KKM1",
                        detail: "F32 scalar entry has non-zero low 16 bits",
                    });
                }
                let w = read_f32_le(bytes, weights_f32_off + i * 4).unwrap_or(f32::NAN);
                if !w.is_finite() {
                    return Err(CompilerError::InvalidLayout {
                        format: "KKM1",
                        detail: "F32 scalar model contains non-finite weight",
                    });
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
    pub fn header(&self) -> Kkm1Header {
        self.header
    }

    /// Returns the quantized `i16` weight (`0` on miss; only valid for `QuantType::I16Linear`).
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
}

/// Zero-copy, fully validated reader for grouped `KKM1` `Upos` models (`upos.kkm1`).
pub struct Kkm1UposReader<'a> {
    bytes: &'a [u8],
    header: Kkm1Header,
    subheader: Kkm1UposSubheader,
    weights_off: usize,
    tags_off: usize,
}

impl<'a> Kkm1UposReader<'a> {
    /// Validates every rule in `docs/specs/binary-formats.md` §6 (steps 1–11).
    pub fn from_bytes(bytes: &'a [u8], expected_schema: u64) -> Result<Self, CompilerError> {
        let header = parse_and_validate_common_header(bytes, ModelKind::Upos, expected_schema)?;
        if bytes.len() < KKM1_HEADER_SIZE + KKM1_UPOS_SUBHEADER_SIZE {
            return Err(CompilerError::TruncatedData {
                format: "KKM1",
                expected_min: KKM1_HEADER_SIZE + KKM1_UPOS_SUBHEADER_SIZE,
                actual: bytes.len(),
            });
        }
        let posting_count = read_u32_le(bytes, 32).ok_or(CompilerError::InvalidLayout {
            format: "KKM1",
            detail: "cannot read UPOS posting_count",
        })?;
        let num_tags = bytes[36];
        if !(1..=32).contains(&num_tags)
            || (posting_count as usize) > MAX_UPOS_POSTINGS
            || bytes[37..40] != [0, 0, 0]
        {
            return Err(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "invalid UPOS subheader (num_tags / posting_count / reserved)",
            });
        }

        let m = header.entry_count as usize;
        let p = posting_count as usize;
        let entries_bytes = m.checked_add(1).and_then(|v| v.checked_mul(8)).ok_or(
            CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "UPOS entries size overflow",
            },
        )?;
        let weights_off = KKM1_UPOS_ENTRIES_OFF.checked_add(entries_bytes).ok_or(
            CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "UPOS weights offset overflow",
            },
        )?;
        let weight_stride = match header.quant_type {
            QuantType::I16Linear => 2usize,
            QuantType::F32 => 4usize,
        };
        let weights_bytes = p
            .checked_mul(weight_stride)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "UPOS weights byte length overflow",
            })?;
        let tags_off =
            weights_off
                .checked_add(weights_bytes)
                .ok_or(CompilerError::InvalidLayout {
                    format: "KKM1",
                    detail: "UPOS tags offset overflow",
                })?;
        let expected_len = tags_off
            .checked_add(p)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "UPOS total length overflow",
            })?;
        let expected_padded_len =
            expected_len
                .checked_next_multiple_of(8)
                .ok_or(CompilerError::InvalidLayout {
                    format: "KKM1",
                    detail: "total padded byte length overflow",
                })?;

        if bytes.len() < expected_padded_len {
            return Err(CompilerError::TruncatedData {
                format: "KKM1",
                expected_min: expected_padded_len,
                actual: bytes.len(),
            });
        }
        if bytes.len() > expected_padded_len {
            return Err(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "trailing bytes after UPOS KKM1 payload",
            });
        }
        if bytes[expected_len..expected_padded_len]
            .iter()
            .any(|&b| b != 0)
        {
            return Err(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "non-zero tail padding in UPOS KKM1",
            });
        }

        validate_radix_index(
            bytes,
            KKM1_UPOS_SB_OFF,
            KKM1_UPOS_PAD_OFF,
            KKM1_UPOS_REL_OFF,
            header.entry_count,
        )?;

        let sentinel = read_u64_le(bytes, KKM1_UPOS_ENTRIES_OFF + m * 8).unwrap_or(u64::MAX);
        if sentinel != u64::from(posting_count) {
            return Err(CompilerError::InvalidLayout {
                format: "KKM1",
                detail: "UPOS entries[M] sentinel != posting_count",
            });
        }
        let mut prev_post = 0u32;
        for i in 0..m {
            let e = read_u64_le(bytes, KKM1_UPOS_ENTRIES_OFF + i * 8).unwrap_or(u64::MAX);
            let post = (e & 0x001F_FFFF) as u32;
            if post < prev_post || post > posting_count {
                return Err(CompilerError::InvalidLayout {
                    format: "KKM1",
                    detail: "UPOS posting_offset not monotonic or exceeds posting_count",
                });
            }
            prev_post = post;
        }
        for i in 0..p {
            if bytes[tags_off + i] >= num_tags {
                return Err(CompilerError::InvalidLayout {
                    format: "KKM1",
                    detail: "UPOS tag index >= num_tags",
                });
            }
            if header.quant_type == QuantType::F32 {
                let w = read_f32_le(bytes, weights_off + i * 4).unwrap_or(f32::NAN);
                if !w.is_finite() {
                    return Err(CompilerError::InvalidLayout {
                        format: "KKM1",
                        detail: "UPOS F32 model contains non-finite weight",
                    });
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
    pub fn header(&self) -> Kkm1Header {
        self.header
    }

    #[inline]
    pub fn subheader(&self) -> Kkm1UposSubheader {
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

/// Read-only quantization accuracy metrics comparing exact `f32` reference sums against
/// `KKM1` scores over deterministic feature-subset decision groups.
#[derive(Clone, Copy, Debug)]
pub struct QuantAccuracyReport {
    pub groups: usize,
    pub candidates_per_group: usize,
    pub features_per_candidate: usize,
    pub top1_matches: usize,
    pub top1_agreement: f64,
    pub clear_margin_groups: usize,
    pub clear_margin_matches: usize,
    pub i32_vs_f32_top1_agreement: f64,
    pub pearson_r: f64,
    pub score_rms_err: f64,
    pub score_max_err: f64,
}

#[inline]
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn argmax_f64_with_margin(scores: &[f64]) -> (usize, f64) {
    let mut best_idx = 0usize;
    let mut best_val = f64::NEG_INFINITY;
    let mut second_val = f64::NEG_INFINITY;
    for (i, &s) in scores.iter().enumerate() {
        if s > best_val {
            second_val = best_val;
            best_val = s;
            best_idx = i;
        } else if s > second_val {
            second_val = s;
        }
    }
    let margin = if scores.len() >= 2 {
        best_val - second_val
    } else {
        f64::INFINITY
    };
    (best_idx, margin)
}

fn argmax_i32(scores: &[i32]) -> usize {
    let mut best_idx = 0usize;
    let mut best_val = i32::MIN;
    for (i, &s) in scores.iter().enumerate() {
        if s > best_val {
            best_val = s;
            best_idx = i;
        }
    }
    best_idx
}

fn pearson_correlation(pairs: &[(f64, f64)]) -> f64 {
    if pairs.len() < 2 {
        return 1.0;
    }
    let n = pairs.len() as f64;
    let mean_x = pairs.iter().map(|&(x, _)| x).sum::<f64>() / n;
    let mean_y = pairs.iter().map(|&(_, y)| y).sum::<f64>() / n;
    let mut num = 0.0f64;
    let mut den_x = 0.0f64;
    let mut den_y = 0.0f64;
    for &(x, y) in pairs {
        let dx = x - mean_x;
        let dy = y - mean_y;
        num += dx * dy;
        den_x += dx * dx;
        den_y += dy * dy;
    }
    let den = (den_x * den_y).sqrt();
    if den == 0.0 { 1.0 } else { num / den }
}

/// Evaluates ranking preservation and score correlation of a scalar `KKM1` model (`Analysis` or
/// `Lemma`) against exact `f32` reference `(key, weight)` pairs across deterministic random and
/// shared-context feature subsets.
pub fn verify_scalar_quant_accuracy(
    reference: &[(u64, f32)],
    reader: &Kkm1ScalarReader<'_>,
    groups: usize,
    candidates_per_group: usize,
    features_per_candidate: usize,
) -> QuantAccuracyReport {
    if reference.is_empty() || groups == 0 || candidates_per_group == 0 {
        return QuantAccuracyReport {
            groups: 0,
            candidates_per_group,
            features_per_candidate,
            top1_matches: 0,
            top1_agreement: 1.0,
            clear_margin_groups: 0,
            clear_margin_matches: 0,
            i32_vs_f32_top1_agreement: 1.0,
            pearson_r: 1.0,
            score_rms_err: 0.0,
            score_max_err: 0.0,
        };
    }

    let n = reference.len();
    let mut rng: u64 = 0x4b4f_4b45_4b5f_5141 ^ reader.header().schema_hash;
    let mut pairs: Vec<(f64, f64)> =
        Vec::with_capacity(groups.saturating_mul(candidates_per_group));
    let mut ref_scores = vec![0.0f64; candidates_per_group];
    let mut q_f32_scores = vec![0.0f64; candidates_per_group];
    let mut q_i32_scores = vec![0i32; candidates_per_group];

    let mut top1_matches = 0usize;
    let mut clear_margin_groups = 0usize;
    let mut clear_margin_matches = 0usize;
    let mut i32_vs_f32_matches = 0usize;
    let mut sum_sq_err = 0.0f64;
    let mut max_err = 0.0f64;

    let half_groups = groups / 2;
    let shared_count = features_per_candidate / 2;
    let is_i16 = reader.header().quant_type == QuantType::I16Linear;

    for g in 0..groups {
        // First half: independent feature subsets; second half: shared-context + candidate-specific
        // subsets mirroring real competing morphological analyses.
        let mut shared_ref = 0.0f64;
        let mut shared_qf32 = 0.0f64;
        let mut shared_qi32 = 0i32;
        let specific_count = if g >= half_groups {
            for _ in 0..shared_count {
                let idx = (splitmix64(&mut rng) as usize) % n;
                let (k, w) = reference[idx];
                shared_ref += f64::from(w);
                shared_qf32 += f64::from(reader.get(k));
                if is_i16 {
                    shared_qi32 = shared_qi32.saturating_add(i32::from(reader.get_quantized(k)));
                }
            }
            features_per_candidate - shared_count
        } else {
            features_per_candidate
        };

        for c in 0..candidates_per_group {
            let mut r_sum = shared_ref;
            let mut q_sum = shared_qf32;
            let mut i_sum = shared_qi32;
            for _ in 0..specific_count {
                let idx = (splitmix64(&mut rng) as usize) % n;
                let (k, w) = reference[idx];
                r_sum += f64::from(w);
                q_sum += f64::from(reader.get(k));
                if is_i16 {
                    i_sum = i_sum.saturating_add(i32::from(reader.get_quantized(k)));
                }
            }
            ref_scores[c] = r_sum;
            q_f32_scores[c] = q_sum;
            q_i32_scores[c] = i_sum;
            pairs.push((r_sum, q_sum));
            let err = (r_sum - q_sum).abs();
            if err > max_err {
                max_err = err;
            }
            sum_sq_err += err * err;
        }

        let (ref_best, margin) = argmax_f64_with_margin(&ref_scores);
        let (q_best, _) = argmax_f64_with_margin(&q_f32_scores);
        if ref_best == q_best {
            top1_matches += 1;
        }
        if margin >= 0.02 {
            clear_margin_groups += 1;
            if ref_best == q_best {
                clear_margin_matches += 1;
            }
        }
        let i32_best = if is_i16 {
            argmax_i32(&q_i32_scores)
        } else {
            q_best
        };
        if i32_best == q_best {
            i32_vs_f32_matches += 1;
        }
    }

    let total_scores = pairs.len() as f64;
    QuantAccuracyReport {
        groups,
        candidates_per_group,
        features_per_candidate,
        top1_matches,
        top1_agreement: top1_matches as f64 / groups as f64,
        clear_margin_groups,
        clear_margin_matches,
        i32_vs_f32_top1_agreement: i32_vs_f32_matches as f64 / groups as f64,
        pearson_r: pearson_correlation(&pairs),
        score_rms_err: (sum_sq_err / total_scores).sqrt(),
        score_max_err: max_err,
    }
}

/// Evaluates UPOS tag ranking preservation and score correlation of a grouped `Upos` `KKM1` model
/// against exact `f32` reference `(feat | tag, weight)` pairs across deterministic feature subsets.
pub fn verify_upos_quant_accuracy(
    reference: &[(u64, f32)],
    reader: &Kkm1UposReader<'_>,
    groups: usize,
    features_per_token: usize,
) -> QuantAccuracyReport {
    let num_tags = reader.subheader().num_tags as usize;
    if reference.is_empty() || groups == 0 || num_tags == 0 {
        return QuantAccuracyReport {
            groups: 0,
            candidates_per_group: num_tags,
            features_per_candidate: features_per_token,
            top1_matches: 0,
            top1_agreement: 1.0,
            clear_margin_groups: 0,
            clear_margin_matches: 0,
            i32_vs_f32_top1_agreement: 1.0,
            pearson_r: 1.0,
            score_rms_err: 0.0,
            score_max_err: 0.0,
        };
    }

    let mut grouped: BTreeMap<u64, Vec<(u8, f32)>> = BTreeMap::new();
    for &(k, w) in reference {
        let tag = (k & 31) as u8;
        if (tag as usize) < num_tags {
            grouped.entry(k & !31).or_default().push((tag, w));
        }
    }
    let feats: Vec<(u64, Vec<(u8, f32)>)> = grouped.into_iter().collect();
    let n = feats.len();
    let mut rng: u64 = 0x5550_4f53_5f51_4131 ^ reader.header().schema_hash;
    let mut pairs: Vec<(f64, f64)> = Vec::with_capacity(groups.saturating_mul(num_tags));
    let mut ref_scores = vec![0.0f64; num_tags];
    let mut q_f32_scores = vec![0.0f64; num_tags];
    let mut q_i32_scores = vec![0i32; num_tags];

    let mut top1_matches = 0usize;
    let mut clear_margin_groups = 0usize;
    let mut clear_margin_matches = 0usize;
    let mut i32_vs_f32_matches = 0usize;
    let mut sum_sq_err = 0.0f64;
    let mut max_err = 0.0f64;
    let is_i16 = reader.header().quant_type == QuantType::I16Linear;

    for _ in 0..groups {
        ref_scores.fill(0.0);
        q_f32_scores.fill(0.0);
        q_i32_scores.fill(0);

        for _ in 0..features_per_token {
            let idx = (splitmix64(&mut rng) as usize) % n;
            let (feat, postings) = &feats[idx];
            for &(tag, w) in postings {
                ref_scores[tag as usize] += f64::from(w);
            }
            reader.visit_feature(*feat, |tag, w| {
                if let Some(slot) = q_f32_scores.get_mut(tag as usize) {
                    *slot += f64::from(w);
                }
            });
            if is_i16 {
                reader.accumulate_i32(*feat, &mut q_i32_scores);
            }
        }

        for t in 0..num_tags {
            let r_val = ref_scores[t];
            let q_val = q_f32_scores[t];
            pairs.push((r_val, q_val));
            let err = (r_val - q_val).abs();
            if err > max_err {
                max_err = err;
            }
            sum_sq_err += err * err;
        }

        let (ref_best, margin) = argmax_f64_with_margin(&ref_scores);
        let (q_best, _) = argmax_f64_with_margin(&q_f32_scores);
        if ref_best == q_best {
            top1_matches += 1;
        }
        if margin >= 0.02 {
            clear_margin_groups += 1;
            if ref_best == q_best {
                clear_margin_matches += 1;
            }
        }
        let i32_best = if is_i16 {
            argmax_i32(&q_i32_scores)
        } else {
            q_best
        };
        if i32_best == q_best {
            i32_vs_f32_matches += 1;
        }
    }

    let total_scores = pairs.len() as f64;
    QuantAccuracyReport {
        groups,
        candidates_per_group: num_tags,
        features_per_candidate: features_per_token,
        top1_matches,
        top1_agreement: top1_matches as f64 / groups as f64,
        clear_margin_groups,
        clear_margin_matches,
        i32_vs_f32_top1_agreement: i32_vs_f32_matches as f64 / groups as f64,
        pearson_r: pearson_correlation(&pairs),
        score_rms_err: (sum_sq_err / total_scores).sqrt(),
        score_max_err: max_err,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recompute_kkm1_crc(buf: &mut [u8]) {
        let crc = crc32_update(crc32_update(0, &buf[0..28]), &buf[32..]);
        buf[28..32].copy_from_slice(&crc.to_le_bytes());
    }

    #[test]
    fn kkm1_readers_reject_32bit_overflow_entry_counts_without_panic() {
        // UPOS reader: entry_count = u32::MAX must not overflow `(m + 1) * 8` on 32-bit wasm32.
        let upos_sample = vec![(0x0010_0000_0000_0020u64, 1.25f32)];
        let upos_built = encode_kkm1(
            &upos_sample,
            ModelKind::Upos,
            QuantType::I16Linear,
            UPOS_SCHEMA_HASH,
        )
        .expect("encode upos");
        for crafted_m in [u32::MAX, 0x1FFF_FFFD, 0x2000_0000] {
            let mut bad = upos_built.bytes.clone();
            bad[20..24].copy_from_slice(&crafted_m.to_le_bytes());
            recompute_kkm1_crc(&mut bad);
            let res = Kkm1UposReader::from_bytes(&bad, UPOS_SCHEMA_HASH);
            assert!(
                matches!(
                    res,
                    Err(CompilerError::InvalidLayout { format: "KKM1", .. }
                        | CompilerError::TruncatedData { format: "KKM1", .. })
                ),
                "expected clean error for UPOS entry_count=0x{crafted_m:08x}"
            );
        }

        // Scalar reader (I16Linear and F32): huge entry_count must not overflow `next_multiple_of(8)`.
        for quant in [QuantType::I16Linear, QuantType::F32] {
            let scalar_sample = vec![(0x0001_0000_0000_0001u64, 2.5f32)];
            let built = encode_kkm1(
                &scalar_sample,
                ModelKind::Analysis,
                quant,
                ANALYSIS_SCHEMA_HASH,
            )
            .expect("encode scalar");
            for crafted_n in [u32::MAX, 0x1FFF_FFFD, 0x1555_2952] {
                let mut bad = built.bytes.clone();
                bad[20..24].copy_from_slice(&crafted_n.to_le_bytes());
                recompute_kkm1_crc(&mut bad);
                let res =
                    Kkm1ScalarReader::from_bytes(&bad, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH);
                assert!(
                    matches!(
                        res,
                        Err(CompilerError::InvalidLayout { format: "KKM1", .. }
                            | CompilerError::TruncatedData { format: "KKM1", .. })
                    ),
                    "expected clean error for scalar {quant:?} entry_count=0x{crafted_n:08x}"
                );
            }
        }
    }

    #[test]
    fn synthetic_quant_accuracy_helpers_preserve_rankings() {
        let mut rng = 0x1234_5678_9abc_def0u64;
        let scalar_entries: Vec<(u64, f32)> = (0..500)
            .map(|i| {
                let k = splitmix64(&mut rng) ^ (i as u64);
                let w = ((splitmix64(&mut rng) % 2000) as f32 - 1000.0) / 100.0;
                (k, w)
            })
            .collect();
        let built = encode_kkm1(
            &scalar_entries,
            ModelKind::Analysis,
            QuantType::I16Linear,
            ANALYSIS_SCHEMA_HASH,
        )
        .expect("encode scalar");
        let reader =
            Kkm1ScalarReader::from_bytes(&built.bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)
                .expect("read scalar");
        let rep = verify_scalar_quant_accuracy(&scalar_entries, &reader, 200, 4, 20);
        assert!(rep.pearson_r > 0.999_99, "r={}", rep.pearson_r);
        assert!(rep.top1_agreement >= 0.99, "top1={}", rep.top1_agreement);
        assert_eq!(rep.clear_margin_matches, rep.clear_margin_groups);
        assert!((rep.i32_vs_f32_top1_agreement - 1.0).abs() < 1e-12);

        let upos_entries: Vec<(u64, f32)> = (0..300)
            .flat_map(|i| {
                let base = (splitmix64(&mut rng) ^ ((i as u64) << 5)) & !31;
                let t1 = (i % 17) as u64;
                let t2 = ((i + 5) % 17) as u64;
                let w1 = ((i as f32) * 0.13).sin() * 10.0;
                let w2 = ((i as f32) * 0.29).cos() * 8.0;
                [(base | t1, w1), (base | t2, w2)]
            })
            .collect();
        let upos_built = encode_kkm1(
            &upos_entries,
            ModelKind::Upos,
            QuantType::I16Linear,
            UPOS_SCHEMA_HASH,
        )
        .expect("encode upos");
        let ureader =
            Kkm1UposReader::from_bytes(&upos_built.bytes, UPOS_SCHEMA_HASH).expect("read upos");
        let urep = verify_upos_quant_accuracy(&upos_entries, &ureader, 200, 20);
        assert!(urep.pearson_r > 0.999_99, "r={}", urep.pearson_r);
        assert!(urep.top1_agreement >= 0.99, "top1={}", urep.top1_agreement);
        assert_eq!(urep.clear_margin_matches, urep.clear_margin_groups);
        assert!((urep.i32_vs_f32_top1_agreement - 1.0).abs() < 1e-12);
    }

    #[test]
    fn prune_entries_by_magnitude_filters_deterministically_and_validates() {
        let entries = vec![
            (1u64, -2.5f32),
            (2u64, 0.8f32),
            (3u64, -1.5f32),
            (4u64, 1.499f32),
            (5u64, 1.5f32),
        ];
        assert_eq!(
            prune_entries_by_magnitude(&entries, 0.0).expect("zero threshold keeps all"),
            entries
        );
        let pruned = prune_entries_by_magnitude(&entries, 1.5).expect("prune at 1.5");
        assert_eq!(
            pruned,
            vec![(1u64, -2.5f32), (3u64, -1.5f32), (5u64, 1.5f32)]
        );
        for bad in [-0.1f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(matches!(
                prune_entries_by_magnitude(&entries, bad),
                Err(CompilerError::InvalidLayout { format: "KKM1", .. })
            ));
        }
    }
}
