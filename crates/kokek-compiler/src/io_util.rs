//! Safe little-endian binary I/O helpers and 2-level monotonic offset encoding (`Offset2L`).

use crate::CompilerError;

#[inline]
pub fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let end = off.checked_add(2)?;
    let b: [u8; 2] = buf.get(off..end)?.try_into().ok()?;
    Some(u16::from_le_bytes(b))
}

#[inline]
pub fn read_i16_le(buf: &[u8], off: usize) -> Option<i16> {
    let end = off.checked_add(2)?;
    let b: [u8; 2] = buf.get(off..end)?.try_into().ok()?;
    Some(i16::from_le_bytes(b))
}

#[inline]
pub fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    let b: [u8; 4] = buf.get(off..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(b))
}

#[inline]
pub fn read_u64_le(buf: &[u8], off: usize) -> Option<u64> {
    let end = off.checked_add(8)?;
    let b: [u8; 8] = buf.get(off..end)?.try_into().ok()?;
    Some(u64::from_le_bytes(b))
}

#[inline]
pub fn read_f32_le(buf: &[u8], off: usize) -> Option<f32> {
    let end = off.checked_add(4)?;
    let b: [u8; 4] = buf.get(off..end)?.try_into().ok()?;
    Some(f32::from_le_bytes(b))
}

/// Pads `buf` with `0x00` bytes up to the next multiple of `align` (power of two).
pub fn pad_to_align(buf: &mut Vec<u8>, align: usize) {
    let rem = buf.len() % align;
    if rem != 0 {
        buf.resize(buf.len() + (align - rem), 0);
    }
}

/// Computes the exact encoded byte length of an `Offset2L<block>` section for `n` items.
pub fn offset_2l_byte_len(n: usize, block: usize) -> Option<usize> {
    if block == 0 {
        return None;
    }
    let num_sb = if n == 0 { 0 } else { n.div_ceil(block) };
    let sb_bytes = num_sb.checked_add(1)?.checked_mul(4)?;
    let rel_bytes = n.checked_mul(2)?;
    sb_bytes.checked_add(rel_bytes)
}

/// Encodes `offsets` (length `n + 1`, monotonically non-decreasing, starting at `0`)
/// into `Offset2L<block>`: `[u32; num_sb + 1]` followed by `[u16; n]`.
pub fn encode_offset_2l(
    offsets: &[u32],
    block: usize,
    format: &'static str,
) -> Result<Vec<u8>, CompilerError> {
    if offsets.is_empty() || offsets[0] != 0 {
        return Err(CompilerError::InvalidLayout {
            format,
            detail: "Offset2L must start with offset 0",
        });
    }
    let n = offsets.len() - 1;
    let num_sb = if n == 0 { 0 } else { n.div_ceil(block) };
    let byte_len = offset_2l_byte_len(n, block).ok_or(CompilerError::InvalidLayout {
        format,
        detail: "Offset2L byte length overflow",
    })?;
    let mut out = Vec::with_capacity(byte_len);
    for sb in 0..num_sb {
        out.extend_from_slice(&offsets[sb * block].to_le_bytes());
    }
    out.extend_from_slice(&offsets[n].to_le_bytes());

    let mut prev = 0u32;
    for (i, &val) in offsets[..n].iter().enumerate() {
        if val < prev {
            return Err(CompilerError::InvalidLayout {
                format,
                detail: "Offset2L offsets are not monotonic",
            });
        }
        prev = val;
        let base = offsets[(i / block) * block];
        let delta = val - base;
        let rel = u16::try_from(delta).map_err(|_| CompilerError::InvalidLayout {
            format,
            detail: "Offset2L relative delta exceeds u16::MAX",
        })?;
        out.extend_from_slice(&rel.to_le_bytes());
    }
    if offsets[n] < prev {
        return Err(CompilerError::InvalidLayout {
            format,
            detail: "Offset2L final sentinel is smaller than preceding offset",
        });
    }
    debug_assert_eq!(out.len(), byte_len);
    Ok(out)
}

/// Validates an encoded `Offset2L<block>` section and returns its final sentinel offset.
pub fn validate_offset_2l(
    section: &[u8],
    n: usize,
    block: usize,
    format: &'static str,
) -> Result<u32, CompilerError> {
    let expected = offset_2l_byte_len(n, block).ok_or(CompilerError::InvalidLayout {
        format,
        detail: "Offset2L size overflow",
    })?;
    if section.len() != expected {
        return Err(CompilerError::InvalidLayout {
            format,
            detail: "Offset2L section byte length mismatch",
        });
    }
    let num_sb = if n == 0 { 0 } else { n.div_ceil(block) };
    let rel_base = (num_sb + 1) * 4;
    let first_sb = read_u32_le(section, 0).ok_or(CompilerError::InvalidLayout {
        format,
        detail: "missing Offset2L superblock 0",
    })?;
    if first_sb != 0 {
        return Err(CompilerError::InvalidLayout {
            format,
            detail: "Offset2L superblock[0] must be 0",
        });
    }
    let final_end = read_u32_le(section, num_sb * 4).ok_or(CompilerError::InvalidLayout {
        format,
        detail: "missing Offset2L final sentinel",
    })?;

    let mut prev = 0u32;
    for sb in 0..num_sb {
        let base = read_u32_le(section, sb * 4).ok_or(CompilerError::InvalidLayout {
            format,
            detail: "superblock read out of bounds",
        })?;
        if base < prev {
            return Err(CompilerError::InvalidLayout {
                format,
                detail: "Offset2L superblocks not monotonic",
            });
        }
        let first_idx = sb * block;
        let first_rel =
            read_u16_le(section, rel_base + first_idx * 2).ok_or(CompilerError::InvalidLayout {
                format,
                detail: "rel_offset read out of bounds",
            })?;
        if first_rel != 0 {
            return Err(CompilerError::InvalidLayout {
                format,
                detail: "Offset2L rel_offsets[sb * block] must be 0",
            });
        }
        let end_idx = first_idx.saturating_add(block).min(n);
        for i in first_idx..end_idx {
            let rel =
                read_u16_le(section, rel_base + i * 2).ok_or(CompilerError::InvalidLayout {
                    format,
                    detail: "rel_offset read out of bounds",
                })?;
            let val = base
                .checked_add(u32::from(rel))
                .ok_or(CompilerError::InvalidLayout {
                    format,
                    detail: "Offset2L offset overflow",
                })?;
            if val < prev || val > final_end {
                return Err(CompilerError::InvalidLayout {
                    format,
                    detail: "Offset2L offsets not monotonic or exceed sentinel",
                });
            }
            prev = val;
        }
    }
    if final_end < prev {
        return Err(CompilerError::InvalidLayout {
            format,
            detail: "Offset2L final sentinel precedes last entry",
        });
    }
    Ok(final_end)
}

/// O(1) range lookup `(start, end)` for item `i` (`0 <= i < n`) in a validated `Offset2L<block>`.
#[inline]
pub fn offset_2l_range(section: &[u8], n: usize, block: usize, i: usize) -> Option<(u32, u32)> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_2l_roundtrip_edge_cases() {
        for n in [0usize, 1, 255, 256, 257, 600] {
            let mut offs = Vec::with_capacity(n + 1);
            offs.push(0u32);
            for i in 0..n {
                offs.push(offs[i] + ((i % 7) as u32));
            }
            let enc = encode_offset_2l(&offs, 256, "TEST").expect("encode");
            let end = validate_offset_2l(&enc, n, 256, "TEST").expect("validate");
            assert_eq!(end, offs[n]);
            for i in 0..n {
                assert_eq!(
                    offset_2l_range(&enc, n, 256, i),
                    Some((offs[i], offs[i + 1]))
                );
            }
            assert_eq!(offset_2l_range(&enc, n, 256, n), None);
        }
    }

    #[test]
    fn offset_2l_rejects_overflow_and_zero_block() {
        assert_eq!(offset_2l_byte_len(10, 0), None);
        assert_eq!(offset_2l_byte_len(usize::MAX, 256), None);
        assert_eq!(offset_2l_byte_len(usize::MAX / 2, 256), None);
        assert_eq!(offset_2l_range(&[], 10, 0, 0), None);
        assert_eq!(offset_2l_range(&[], usize::MAX, 256, usize::MAX - 1), None);
    }
}
