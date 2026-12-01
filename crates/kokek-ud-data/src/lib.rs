//! Precompiled, 8-byte aligned Universal Dependencies Turkish `KKM1` model weights for `kokek`.
//!
//! This crate isolates the `CC-BY-SA-4.0` UD weights (`lemma.kkm1` and `upos.kkm1`, trained on
//! `UD_Turkish-BOUN`, `UD_Turkish-Kenet`, and `UD_Turkish-Penn`; `UD_Turkish-IMST` excluded)
//! from `kokek-core`'s pure `MIT OR Apache-2.0` default package.
#![forbid(unsafe_code)]

/// Safe 8-byte aligned byte-array wrapper for static `include_bytes!` binary images.
#[repr(C, align(8))]
struct AlignedBytes<const N: usize>([u8; N]);

const LEMMA_ALIGNED: &AlignedBytes<{ include_bytes!("../data/lemma.kkm1").len() }> =
    &AlignedBytes(*include_bytes!("../data/lemma.kkm1"));

const UPOS_ALIGNED: &AlignedBytes<{ include_bytes!("../data/upos.kkm1").len() }> =
    &AlignedBytes(*include_bytes!("../data/upos.kkm1"));

/// Static 8-byte aligned `lemma.kkm1` binary image (`CC-BY-SA-4.0`, zero runtime heap allocation).
pub const LEMMA_KKM1: &[u8] = &LEMMA_ALIGNED.0;

/// Static 8-byte aligned `upos.kkm1` binary image (`CC-BY-SA-4.0`, zero runtime heap allocation).
pub const UPOS_KKM1: &[u8] = &UPOS_ALIGNED.0;

// Compile-time structural guards on both embedded KKM1 images.
const _: () = {
    assert!(LEMMA_KKM1.len() >= 32);
    assert!(
        LEMMA_KKM1[0] == b'K'
            && LEMMA_KKM1[1] == b'K'
            && LEMMA_KKM1[2] == b'M'
            && LEMMA_KKM1[3] == b'1'
    );
    assert!(LEMMA_KKM1[4] == 1 && LEMMA_KKM1[5] == 0);
    assert!(LEMMA_KKM1[6] == 2); // ModelKind::Lemma

    assert!(UPOS_KKM1.len() >= 32);
    assert!(
        UPOS_KKM1[0] == b'K'
            && UPOS_KKM1[1] == b'K'
            && UPOS_KKM1[2] == b'M'
            && UPOS_KKM1[3] == b'1'
    );
    assert!(UPOS_KKM1[4] == 1 && UPOS_KKM1[5] == 0);
    assert!(UPOS_KKM1[6] == 3); // ModelKind::Upos
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_ud_slices_are_8_byte_aligned_with_valid_headers() {
        assert_eq!(LEMMA_KKM1.as_ptr().align_offset(8), 0);
        assert_eq!(UPOS_KKM1.as_ptr().align_offset(8), 0);
        assert_eq!(LEMMA_KKM1.len(), 620_768);
        assert_eq!(UPOS_KKM1.len(), 1_944_264);
        assert_eq!(&LEMMA_KKM1[..4], b"KKM1");
        assert_eq!(&UPOS_KKM1[..4], b"KKM1");
        assert_eq!(LEMMA_KKM1[6], 2);
        assert_eq!(UPOS_KKM1[6], 3);
    }
}
