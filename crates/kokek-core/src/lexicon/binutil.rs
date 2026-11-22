//! Safe little-endian binary decoding primitives, `AlignedBytes`, IEEE 802.3 CRC-32, FNV-1a-64,
//! and 2-level superblock monotonic offset decoding (`Offset2L`) shared by `KKL1` and `KKM1`.
//!
//! All operations are `#![forbid(unsafe_code)]`, zero-dependency, panic-free, and overflow-checked
//! for 32-bit targets (`wasm32-unknown-unknown`).

use crate::error::{KokekError, Result};

/// Safe 8-byte aligned byte-array wrapper for static `include_bytes!` binary images.
#[repr(C, align(8))]
pub(crate) struct AlignedBytes<const N: usize>(pub(crate) [u8; N]);

impl<const N: usize> AlignedBytes<N> {
    #[inline]
    pub(crate) const fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// Compile-time 256-entry lookup table for IEEE 802.3 CRC-32 (`0xEDB8_8320`).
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

/// Incrementally updates an IEEE 802.3 CRC-32 checksum (pass `0` initially).
#[inline]
pub(crate) fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    crc = !crc;
    for &b in bytes {
        crc = CRC32_TABLE[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// Deterministic `const fn` FNV-1a-64 hash used for `KKM1` feature schema hashes.
pub(crate) const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    h
}

#[inline]
pub(crate) fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let end = off.checked_add(2)?;
    let b: [u8; 2] = buf.get(off..end)?.try_into().ok()?;
    Some(u16::from_le_bytes(b))
}

#[inline]
pub(crate) fn read_i16_le(buf: &[u8], off: usize) -> Option<i16> {
    let end = off.checked_add(2)?;
    let b: [u8; 2] = buf.get(off..end)?.try_into().ok()?;
    Some(i16::from_le_bytes(b))
}

#[inline]
pub(crate) fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    let b: [u8; 4] = buf.get(off..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(b))
}

#[inline]
pub(crate) fn read_u64_le(buf: &[u8], off: usize) -> Option<u64> {
    let end = off.checked_add(8)?;
    let b: [u8; 8] = buf.get(off..end)?.try_into().ok()?;
    Some(u64::from_le_bytes(b))
}

#[inline]
pub(crate) fn read_f32_le(buf: &[u8], off: usize) -> Option<f32> {
    let end = off.checked_add(4)?;
    let b: [u8; 4] = buf.get(off..end)?.try_into().ok()?;
    Some(f32::from_le_bytes(b))
}

/// Computes the exact encoded byte length of an `Offset2L<block>` section for `n` items.
#[inline]
pub(crate) fn offset_2l_byte_len(n: usize, block: usize) -> Option<usize> {
    if block == 0 {
        return None;
    }
    let num_sb = if n == 0 { 0 } else { n.div_ceil(block) };
    let sb_bytes = num_sb.checked_add(1)?.checked_mul(4)?;
    let rel_bytes = n.checked_mul(2)?;
    sb_bytes.checked_add(rel_bytes)
}

/// Validates an encoded `Offset2L<block>` section and returns its final sentinel offset.
pub(crate) fn validate_offset_2l(
    section: &[u8],
    n: usize,
    block: usize,
    format: &'static str,
) -> Result<u32> {
    let expected = offset_2l_byte_len(n, block).ok_or(KokekError::InvalidLayout {
        format,
        detail: "Offset2L size overflow",
    })?;
    if section.len() != expected {
        return Err(KokekError::InvalidLayout {
            format,
            detail: "Offset2L section byte length mismatch",
        });
    }
    let num_sb = if n == 0 { 0 } else { n.div_ceil(block) };
    let rel_base = (num_sb + 1) * 4;
    let first_sb = read_u32_le(section, 0).ok_or(KokekError::InvalidLayout {
        format,
        detail: "missing Offset2L superblock 0",
    })?;
    if first_sb != 0 {
        return Err(KokekError::InvalidLayout {
            format,
            detail: "Offset2L superblock[0] must be 0",
        });
    }
    let final_end = read_u32_le(section, num_sb * 4).ok_or(KokekError::InvalidLayout {
        format,
        detail: "missing Offset2L final sentinel",
    })?;

    let mut prev = 0u32;
    for sb in 0..num_sb {
        let base = read_u32_le(section, sb * 4).ok_or(KokekError::InvalidLayout {
            format,
            detail: "superblock read out of bounds",
        })?;
        if base < prev {
            return Err(KokekError::InvalidLayout {
                format,
                detail: "Offset2L superblocks not monotonic",
            });
        }
        let first_idx = sb * block;
        let first_rel =
            read_u16_le(section, rel_base + first_idx * 2).ok_or(KokekError::InvalidLayout {
                format,
                detail: "rel_offset read out of bounds",
            })?;
        if first_rel != 0 {
            return Err(KokekError::InvalidLayout {
                format,
                detail: "Offset2L rel_offsets[sb * block] must be 0",
            });
        }
        let end_idx = first_idx.saturating_add(block).min(n);
        for i in first_idx..end_idx {
            let rel = read_u16_le(section, rel_base + i * 2).ok_or(KokekError::InvalidLayout {
                format,
                detail: "rel_offset read out of bounds",
            })?;
            let val = base
                .checked_add(u32::from(rel))
                .ok_or(KokekError::InvalidLayout {
                    format,
                    detail: "Offset2L offset overflow",
                })?;
            if val < prev || val > final_end {
                return Err(KokekError::InvalidLayout {
                    format,
                    detail: "Offset2L offsets not monotonic or exceed sentinel",
                });
            }
            prev = val;
        }
    }
    if final_end < prev {
        return Err(KokekError::InvalidLayout {
            format,
            detail: "Offset2L final sentinel precedes last entry",
        });
    }
    Ok(final_end)
}

/// Precomputes `rel_base = (n.div_ceil(256) + 1) * 4` for `Offset2L<256>` hot loops.
#[inline(always)]
pub(crate) fn offset_2l_rel_base_256(n: usize) -> Option<usize> {
    if n == 0 {
        return Some(4);
    }
    let num_sb = n.div_ceil(256);
    num_sb.checked_add(1)?.checked_mul(4)
}

/// Fast-path O(1) range lookup `(start, end)` for item `i` (`0 <= i < n`) in a validated
/// `Offset2L<256>` section with precomputed `rel_base`.
#[inline(always)]
pub(crate) fn offset_2l_range_256(
    section: &[u8],
    rel_base: usize,
    n: usize,
    i: usize,
) -> Option<(u32, u32)> {
    if i >= n {
        return None;
    }
    let sb = i >> 8;
    let base = read_u32_le(section, sb << 2)?;
    let rel_i = read_u16_le(section, rel_base.checked_add(i << 1)?)?;
    let start = base.checked_add(u32::from(rel_i))?;
    let next_i = i + 1;
    let end = if (next_i & 255) != 0 && next_i < n {
        let rel_next = read_u16_le(section, rel_base.checked_add(next_i << 1)?)?;
        base.checked_add(u32::from(rel_next))?
    } else {
        read_u32_le(section, (sb + 1) << 2)?
    };
    Some((start, end))
}

/// O(1) range lookup `(start, end)` for item `i` (`0 <= i < n`) in a validated `Offset2L<block>`.
#[inline]
pub(crate) fn offset_2l_range(
    section: &[u8],
    n: usize,
    block: usize,
    i: usize,
) -> Option<(u32, u32)> {
    if block == 0 || i >= n {
        return None;
    }
    let num_sb = n.div_ceil(block);
    let rel_base = num_sb.checked_add(1)?.checked_mul(4)?;
    let sb = i / block;
    let base = read_u32_le(section, sb.checked_mul(4)?)?;
    let rel_i = read_u16_le(section, rel_base.checked_add(i.checked_mul(2)?)?)?;
    let start = base.checked_add(u32::from(rel_i))?;
    let next_i = i.checked_add(1)?;
    let end = if !next_i.is_multiple_of(block) && next_i < n {
        let rel_next = read_u16_le(section, rel_base.checked_add(next_i.checked_mul(2)?)?)?;
        base.checked_add(u32::from(rel_next))?
    } else {
        read_u32_le(section, sb.checked_add(1)?.checked_mul(4)?)?
    };
    Some((start, end))
}
