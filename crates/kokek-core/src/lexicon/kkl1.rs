//! Zero-copy `KKL1` compiled lexicon reader (`CompiledLexicon`), `LexiconSource`, and
//! `LexiconView` unifying all four runtime dictionary consumers with zero external dependencies
//! and `#![forbid(unsafe_code)]`.
//!
//! Implements `docs/specs/binary-formats.md` §3 and §6 byte-for-byte.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt;
use std::iter::FusedIterator;
use std::sync::{Arc, OnceLock};

use crate::error::{KokekError, Result};
use crate::phonology::ascii_harf;

pub use super::ExtRootFlags;
use super::binutil::{
    AlignedBytes, crc32_update, offset_2l_byte_len, offset_2l_range, offset_2l_range_256,
    offset_2l_rel_base_256, read_u16_le, read_u32_le, read_u64_le, validate_offset_2l,
};
use super::overlay::OverlayLexicon;
use super::{FiilGovde, Kok, Oznitelik, Pos, PronounKind, next_lexicon_version, tur_no};

pub const KKL1_MAGIC: [u8; 4] = *b"KKL1";
pub const KKL1_VERSION: u16 = 2;
pub const KKL1_HEADER_SIZE: usize = 208;
pub const KKL1_SECTION_COUNT: usize = 17;
pub const KKL1_OFFSET_BLOCK: usize = 256;

/// Header flag bit 0: `1` for full 6-dict build, `0` for verified-only 5-dict slim build.
pub const FLAG_INCLUDES_CORPUS_PROPER: u16 = 0x0001;

/// Abbreviation entry flag bit 0: collides with a lowercase Turkish dictionary word/imperative.
pub const ABBR_COLLIDES_WITH_WORD: u8 = 0x01;

/// Maximum `root_id` encodable in 22 bits of `StemRecord`.
const MAX_ROOT_COUNT: usize = 0x003F_FFFF;

/// Total monotonic 2-char Turkish prefix buckets: `32 * 41 + 8 = 1,320`.
const NUM_PREFIX2_BUCKETS: usize = 1_320;
const R2: usize = 41;

/// Canonical section indices inside the 208-byte `KKL2` (`version = 2`) header directory.
pub const SEC_STRING_POOL: usize = 0;
pub const SEC_G_PREFIX2: usize = 1;
pub const SEC_G_STR_OFF_2L: usize = 2;
pub const SEC_G_REC_START_2L: usize = 3;
pub const SEC_G_RECORDS: usize = 4;
pub const SEC_A_PREFIX2: usize = 5;
pub const SEC_A_TGT_START_2L: usize = 6;
pub const SEC_A_TARGETS: usize = 7;
pub const SEC_ROOT_STEM_ID: usize = 8;
pub const SEC_ROOT_FLAGS: usize = 9;
pub const SEC_ROOT_POS: usize = 10;
pub const SEC_EXTRA_HAM: usize = 11;
pub const SEC_EXTRA_PRON: usize = 12;
pub const SEC_EXTRA_COMP: usize = 13;
pub const SEC_EXTRA_VSTEM: usize = 14;
pub const SEC_ABBREVIATIONS: usize = 15;
pub const SEC_EXTRA_ATTRS: usize = 16;

// `RootFlags` bit definitions (`u16`).
pub const FLAG_VOICING: u16 = 1 << 0;
pub const FLAG_LAST_VOWEL_DROP: u16 = 1 << 1;
pub const FLAG_DOUBLING: u16 = 1 << 2;
pub const FLAG_INVERSE_HARMONY: u16 = 1 << 3;
pub const FLAG_IMPLICIT_PLURAL: u16 = 1 << 4;
pub const FLAG_COMPOUND_P3SG: u16 = 1 << 5;
pub const FLAG_AORIST_A: u16 = 1 << 6;
pub const FLAG_AORIST_I: u16 = 1 << 7;
pub const FLAG_PROGRESSIVE_VOWEL_DROP: u16 = 1 << 8;
pub const FLAG_PASSIVE_IN: u16 = 1 << 9;
pub const FLAG_CAUSATIVE_T: u16 = 1 << 10;
pub const FLAG_TIME: u16 = 1 << 11;
pub const FLAG_HAS_HAM_DIFF: u16 = 1 << 12;
pub const FLAG_HAS_PRONUNCIATION: u16 = 1 << 13;
pub const FLAG_HAS_COMPOUND_ROOT: u16 = 1 << 14;
pub const FLAG_HAS_VOWEL_STEM: u16 = 1 << 15;

/// Static 8-byte aligned embedded `data/lexicon.kkl1` full 6-dict image (Apache-2.0, zero heap allocs).
#[cfg(not(feature = "slim"))]
static EMBEDDED_LEXICON_BYTES: AlignedBytes<{ include_bytes!("../../data/lexicon.kkl1").len() }> =
    AlignedBytes(*include_bytes!("../../data/lexicon.kkl1"));

/// Static 8-byte aligned embedded `data/lexicon_slim.kkl1` verified 5-dict image (`FLAG_INCLUDES_CORPUS_PROPER = 0`).
#[cfg(feature = "slim")]
static EMBEDDED_LEXICON_BYTES: AlignedBytes<
    { include_bytes!("../../data/lexicon_slim.kkl1").len() },
> = AlignedBytes(*include_bytes!("../../data/lexicon_slim.kkl1"));

// Compile-time structural guard on the embedded binary image.
const _: () = {
    let b = EMBEDDED_LEXICON_BYTES.as_bytes();
    assert!(b.len() >= KKL1_HEADER_SIZE);
    assert!(b[0] == b'K' && b[1] == b'K' && b[2] == b'L' && b[3] == b'1');
    assert!(u16::from_le_bytes([b[4], b[5]]) == KKL1_VERSION);
    #[cfg(not(feature = "slim"))]
    assert!(b[6] == 1 && b[7] == 0);
    #[cfg(feature = "slim")]
    assert!(b[6] == 0 && b[7] == 0);
};

/// Monotonic rank for the 2nd character of a string (`1..=40`; `0` means no 2nd character).
#[inline]
fn rank2(c: char) -> usize {
    let o = c as u32;
    if o < b'a' as u32 {
        1
    } else if o <= b'z' as u32 {
        (o - b'a' as u32) as usize + 2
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

/// Deterministic order-preserving bucket index in `0..1320` for any non-empty UTF-8 string.
#[inline]
fn prefix2_bucket(s: &str) -> usize {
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

/// Zero-allocation lexicographic comparison of `ascii_fold(tr_str)` against `ascii_query`.
#[inline]
fn cmp_ascii_folded(tr_str: &str, ascii_query: &str) -> Ordering {
    let mut tr_it = tr_str.chars().map(ascii_harf);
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
fn starts_with_ascii_folded(tr_str: &str, ascii_prefix: &str) -> bool {
    let mut tr_it = tr_str.chars().map(ascii_harf);
    for qc in ascii_prefix.chars() {
        if tr_it.next() != Some(qc) {
            return false;
        }
    }
    true
}

/// Maps canonical `KKL1` POS code (`1..=19`) back to [`Pos`].
#[inline]
pub fn pos_from_raw(raw: u8) -> Option<Pos> {
    match raw {
        1 => Some(Pos::Noun),
        2 => Some(Pos::ProperNoun),
        3 => Some(Pos::Abbreviation),
        4 => Some(Pos::Pronoun(PronounKind::Personal)),
        5 => Some(Pos::Verb),
        6 => Some(Pos::Adjective),
        7 => Some(Pos::Numeral),
        8 => Some(Pos::Adverb),
        9 => Some(Pos::Postposition),
        10 => Some(Pos::Question),
        11 => Some(Pos::Conjunction),
        12 => Some(Pos::Interjection),
        13 => Some(Pos::Determiner),
        14 => Some(Pos::Duplicator),
        15 => Some(Pos::Pronoun(PronounKind::Demonstrative)),
        16 => Some(Pos::Pronoun(PronounKind::Reflexive)),
        17 => Some(Pos::Pronoun(PronounKind::Question)),
        18 => Some(Pos::Pronoun(PronounKind::Quantifier)),
        19 => Some(Pos::Pronoun(PronounKind::Other)),
        _ => None,
    }
}

/// Maps canonical `KKL1` 4-bit `verb_stem_kind` (`0..=9`) back to [`FiilGovde`].
#[inline]
pub fn fiil_from_raw(raw: u8) -> Option<FiilGovde> {
    match raw {
        0 => Some(FiilGovde::Yok),
        1 => Some(FiilGovde::Kok),
        2 => Some(FiilGovde::Iyor),
        3 => Some(FiilGovde::DusmeAsil),
        4 => Some(FiilGovde::DusmeDegisik),
        5 => Some(FiilGovde::DeYe),
        6 => Some(FiilGovde::DiYi),
        7 => Some(FiilGovde::Imek),
        8 => Some(FiilGovde::Degil),
        9 => Some(FiilGovde::UnluDusmus),
        _ => None,
    }
}

/// Maps canonical `KKL1` 2-bit `vowel_req` (`0..=2`) back to `Option<bool>`.
#[inline]
pub fn vowel_req_from_raw(raw: u8) -> Option<Option<bool>> {
    match raw {
        0 => Some(None),
        1 => Some(Some(false)),
        2 => Some(Some(true)),
        _ => None,
    }
}

/// Decodes the low 11 `Oznitelik` bits from packed `root_flags: u16`.
#[inline]
pub fn oznitelik_from_flags(flags: u16) -> Oznitelik {
    Oznitelik {
        yumusama: (flags & FLAG_VOICING) != 0,
        dusme: (flags & FLAG_LAST_VOWEL_DROP) != 0,
        ikizlesme: (flags & FLAG_DOUBLING) != 0,
        ters_uyum: (flags & FLAG_INVERSE_HARMONY) != 0,
        ortuk_cogul: (flags & FLAG_IMPLICIT_PLURAL) != 0,
        bilesik: (flags & FLAG_COMPOUND_P3SG) != 0,
        aorist_a: (flags & FLAG_AORIST_A) != 0,
        aorist_i: (flags & FLAG_AORIST_I) != 0,
        ilerleyen_dusme: (flags & FLAG_PROGRESSIVE_VOWEL_DROP) != 0,
        edilgen_in: (flags & FLAG_PASSIVE_IN) != 0,
        ettirgen_t: (flags & FLAG_CAUSATIVE_T) != 0,
    }
}

/// Parsed `KKL2` (`version = 2`) 208-byte header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kkl1Header {
    pub version: u16,
    pub flags: u16,
    pub lexicon_hash: u64,
    pub crc32: u32,
    pub root_count: u32,
    pub verified_root_count: u32,
    pub stem_count: u32,
    pub stem_record_count: u32,
    pub ascii_stem_count: u32,
    pub ascii_target_count: u32,
    pub abbr_count: u32,
    pub extra_ham_count: u32,
    pub extra_pron_count: u32,
    pub extra_comp_count: u32,
    pub extra_vstem_count: u32,
    pub extra_attr_count: u32,
    pub sections: [(u32, u32); KKL1_SECTION_COUNT],
}

impl Kkl1Header {
    const fn empty() -> Self {
        Self {
            version: KKL1_VERSION,
            flags: 0,
            lexicon_hash: 0,
            crc32: 0,
            root_count: 0,
            verified_root_count: 0,
            stem_count: 0,
            stem_record_count: 0,
            ascii_stem_count: 0,
            ascii_target_count: 0,
            abbr_count: 0,
            extra_ham_count: 0,
            extra_pron_count: 0,
            extra_comp_count: 0,
            extra_vstem_count: 0,
            extra_attr_count: 0,
            sections: [(0, 0); KKL1_SECTION_COUNT],
        }
    }
}

/// Bitpacked 4-byte `StemRecord` (`GovdeRecord`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StemRecord(pub u32);

impl StemRecord {
    #[inline]
    pub const fn root_id(self) -> u32 {
        self.0 & 0x003F_FFFF
    }

    #[inline]
    pub const fn vowel_req_raw(self) -> u8 {
        ((self.0 >> 22) & 0x03) as u8
    }

    #[inline]
    pub fn vowel_req(self) -> Option<bool> {
        vowel_req_from_raw(self.vowel_req_raw()).unwrap_or(None)
    }

    #[inline]
    pub const fn modified_pronoun(self) -> bool {
        ((self.0 >> 24) & 1) != 0
    }

    #[inline]
    pub const fn compound_stem(self) -> bool {
        ((self.0 >> 25) & 1) != 0
    }

    #[inline]
    pub const fn verb_stem_kind_raw(self) -> u8 {
        ((self.0 >> 26) & 0x0F) as u8
    }

    #[inline]
    pub fn verb_stem_kind(self) -> FiilGovde {
        fiil_from_raw(self.verb_stem_kind_raw()).unwrap_or(FiilGovde::Yok)
    }

    #[inline]
    pub const fn is_canonical_root(self) -> bool {
        ((self.0 >> 30) & 1) != 0
    }
}

/// Zero-allocation stack iterator over all phonetic pronunciations of a lexicon root
/// (primary first, followed by alternatives in dictionary order).
#[derive(Clone)]
pub struct PronIter<'a> {
    inner: PronIterInner<'a>,
}

#[derive(Clone)]
enum PronIterInner<'a> {
    Empty,
    Compiled {
        lex: &'a CompiledLexicon,
        sec: &'a [u8],
        cur: usize,
        end: usize,
    },
    Overlay {
        primary: Option<&'a str>,
        alts: std::slice::Iter<'a, String>,
    },
}

impl<'a> PronIter<'a> {
    #[inline]
    pub(crate) const fn empty() -> Self {
        Self {
            inner: PronIterInner::Empty,
        }
    }

    #[inline]
    pub(crate) fn from_compiled(
        lex: &'a CompiledLexicon,
        sec: &'a [u8],
        cur: usize,
        end: usize,
    ) -> Self {
        if cur >= end {
            Self::empty()
        } else {
            Self {
                inner: PronIterInner::Compiled { lex, sec, cur, end },
            }
        }
    }

    #[inline]
    pub(crate) fn from_overlay(primary: Option<&'a str>, alts: &'a [String]) -> Self {
        if primary.is_none() && alts.is_empty() {
            Self::empty()
        } else {
            Self {
                inner: PronIterInner::Overlay {
                    primary,
                    alts: alts.iter(),
                },
            }
        }
    }
}

impl<'a> Iterator for PronIter<'a> {
    type Item = &'a str;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        match &mut self.inner {
            PronIterInner::Empty => None,
            PronIterInner::Compiled { lex, sec, cur, end } => {
                while *cur < *end {
                    let idx = *cur;
                    *cur += 1;
                    let off = read_u32_le(sec, idx * 12 + 4)? as usize;
                    let len = read_u16_le(sec, idx * 12 + 8)? as usize;
                    if let Some(s) = lex.pool_str(off, off.checked_add(len)?) {
                        return Some(s);
                    }
                }
                None
            }
            PronIterInner::Overlay { primary, alts } => {
                if let Some(p) = primary.take() {
                    Some(p)
                } else {
                    alts.next().map(String::as_str)
                }
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.len();
        (n, Some(n))
    }
}

impl ExactSizeIterator for PronIter<'_> {
    #[inline]
    fn len(&self) -> usize {
        match &self.inner {
            PronIterInner::Empty => 0,
            PronIterInner::Compiled { cur, end, .. } => end.saturating_sub(*cur),
            PronIterInner::Overlay { primary, alts } => usize::from(primary.is_some()) + alts.len(),
        }
    }
}

impl FusedIterator for PronIter<'_> {}

impl fmt::Debug for PronIter<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

/// Zero-allocation borrowed view of a lexicon root (backed either by `CompiledLexicon` or
/// `OverlayLexicon` / temporary OOV `Kok`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KokRef<'a> {
    pub kok: &'a str,
    pub ham: &'a str,
    pub okunus: Option<&'a str>,
    pub tur: Pos,
    pub oz: Oznitelik,
    pub ext_flags: ExtRootFlags,
    pub zaman: bool,
    pub bilesik_kok: Option<&'a str>,
    pub verified: bool,
    pub root_id: Option<u32>,
}

impl<'a> KokRef<'a> {
    #[inline]
    pub fn from_kok(k: &'a Kok, verified: bool) -> Self {
        Self::from_kok_with_id(k, verified, None)
    }

    #[inline]
    pub fn from_kok_with_id(k: &'a Kok, verified: bool, root_id: Option<u32>) -> Self {
        Self {
            kok: k.kok.as_str(),
            ham: k.ham.as_str(),
            okunus: k.okunus.as_deref(),
            tur: k.tur,
            oz: k.oz,
            ext_flags: k.ext_flags,
            zaman: k.zaman,
            bilesik_kok: k.bilesik_kok.as_deref(),
            verified,
            root_id,
        }
    }

    #[inline]
    pub fn matches_kok(&self, k: &Kok) -> bool {
        self.kok == k.kok
            && self.ham == k.ham
            && self.okunus == k.okunus.as_deref()
            && self.tur == k.tur
            && self.oz == k.oz
            && self.ext_flags == k.ext_flags
            && self.zaman == k.zaman
            && self.bilesik_kok == k.bilesik_kok.as_deref()
    }

    /// Materializes an owned [`Kok`] (used only by legacy compatibility paths).
    pub fn to_owned_kok(&self) -> Kok {
        Kok {
            kok: self.kok.to_string(),
            ham: self.ham.to_string(),
            okunus: self.okunus.map(str::to_string),
            alt_okunuslar: Vec::new(),
            tur: self.tur,
            oz: self.oz,
            ext_flags: self.ext_flags,
            zaman: self.zaman,
            bilesik_kok: self.bilesik_kok.map(str::to_string),
        }
    }
}

/// Zero-allocation borrowed view of a matched lexicon stem + its owning root.
#[derive(Clone, Copy, Debug)]
pub struct StemHitRef<'a> {
    pub yuzey: &'a str,
    pub unlu_ister: Option<bool>,
    pub degisik_zamir: bool,
    pub bilesik_govde: bool,
    pub fiil: FiilGovde,
    pub kok: KokRef<'a>,
}

impl<'a> StemHitRef<'a> {
    #[inline]
    pub fn temporary(kok: &'a Kok) -> Self {
        Self {
            yuzey: kok.kok.as_str(),
            unlu_ister: None,
            degisik_zamir: false,
            bilesik_govde: false,
            fiil: FiilGovde::Yok,
            kok: KokRef::from_kok(kok, true),
        }
    }
}

#[derive(Clone)]
enum LexiconBytes {
    Static(&'static [u8]),
    Owned(Arc<[u8]>),
}

impl LexiconBytes {
    #[inline]
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Static(b) => b,
            Self::Owned(b) => b,
        }
    }
}

/// Zero-copy, immutable, `Clone + Send + Sync` compiled `KKL1` lexicon.
///
/// Supports both zero-allocation static `include_bytes!` images (`CompiledLexicon::embedded()`,
/// `base_id == 1`) and validated custom runtime images (`from_bytes`, `from_vec`, `from_arc`,
/// `from_cow`, `from_slice`, allocating unique `base_id >= 2` for cache isolation).
#[derive(Clone)]
pub struct CompiledLexicon {
    bytes: LexiconBytes,
    header: Kkl1Header,
    base_id: u64,
    pool_static: Option<&'static str>,
    g_str_rel_base: usize,
    g_rec_rel_base: usize,
    /// Zero-heap 4,096-bit Bloom prefilter over `SEC_EXTRA_ATTRS` root IDs (~97% skip rate on
    /// hot prefix hits; false positives fall through to the exact binary search).
    ext_attr_bloom: [u64; 64],
}

#[inline(always)]
const fn ext_bloom_bits(root_id: u32) -> (usize, u64, usize, u64) {
    let h1 = (root_id.wrapping_mul(0x9E37_79B1)) >> 20; // 12 bits (0..4096)
    let h2 = (root_id.wrapping_mul(0x85EB_CA77)) >> 20; // 12 bits (0..4096)
    (
        (h1 >> 6) as usize,
        1u64 << (h1 & 63),
        (h2 >> 6) as usize,
        1u64 << (h2 & 63),
    )
}

fn build_ext_attr_bloom(bytes: &[u8], header: &Kkl1Header) -> [u64; 64] {
    let mut bloom = [0u64; 64];
    let (off, len) = header.sections[SEC_EXTRA_ATTRS];
    let Some(s) = bytes.get(off as usize..off as usize + len as usize) else {
        return bloom;
    };
    let count = s.len() / 8;
    for i in 0..count {
        if let Some(rid) = read_u32_le(s, i * 8) {
            let (w1, m1, w2, m2) = ext_bloom_bits(rid);
            bloom[w1] |= m1;
            bloom[w2] |= m2;
        }
    }
    bloom
}

fn static_pool_str(bytes: &'static [u8], header: &Kkl1Header) -> Result<&'static str> {
    let (off, len) = header.sections[SEC_STRING_POOL];
    let start = off as usize;
    let end = start
        .checked_add(len as usize)
        .ok_or(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "string_pool range overflow",
        })?;
    let slice = bytes.get(start..end).ok_or(KokekError::InvalidLayout {
        format: "KKL1",
        detail: "string_pool out of bounds",
    })?;
    std::str::from_utf8(slice).map_err(|_| KokekError::InvalidLayout {
        format: "KKL1",
        detail: "string_pool is not valid UTF-8",
    })
}

fn parse_and_validate_kkl1(bytes: &[u8], full_verify: bool) -> Result<Kkl1Header> {
    // Step 1: check magic + version first so even a bare 192-byte v1 header reports
    // `UnsupportedVersion` cleanly while shorter slices report `TruncatedData`.
    if bytes.len() < 8 {
        return Err(KokekError::TruncatedData {
            format: "KKL1",
            expected_min: KKL1_HEADER_SIZE,
            actual: bytes.len(),
        });
    }
    // Step 2: magic.
    let found_magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
    if found_magic != KKL1_MAGIC {
        return Err(KokekError::InvalidMagic {
            expected: KKL1_MAGIC,
            found: found_magic,
        });
    }
    // Step 3: version.
    let version = read_u16_le(bytes, 4).ok_or(KokekError::InvalidLayout {
        format: "KKL1",
        detail: "cannot read version",
    })?;
    if version != KKL1_VERSION {
        return Err(KokekError::UnsupportedVersion {
            format: "KKL1",
            found: version,
            supported: KKL1_VERSION,
        });
    }
    if bytes.len() < KKL1_HEADER_SIZE {
        return Err(KokekError::TruncatedData {
            format: "KKL1",
            expected_min: KKL1_HEADER_SIZE,
            actual: bytes.len(),
        });
    }
    // Step 4: flags.
    let flags = read_u16_le(bytes, 6).ok_or(KokekError::InvalidLayout {
        format: "KKL1",
        detail: "cannot read flags",
    })?;
    if (flags & !FLAG_INCLUDES_CORPUS_PROPER) != 0 {
        return Err(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "unknown KKL1 flags",
        });
    }
    let lexicon_hash = read_u64_le(bytes, 8).ok_or(KokekError::InvalidLayout {
        format: "KKL1",
        detail: "cannot read lexicon_hash",
    })?;
    let crc32_expected = read_u32_le(bytes, 16).ok_or(KokekError::InvalidLayout {
        format: "KKL1",
        detail: "cannot read crc32",
    })?;

    // Step 5: IEEE CRC-32 (full verification path).
    if full_verify {
        let crc32_actual = crc32_update(crc32_update(0, &bytes[0..16]), &bytes[20..]);
        if crc32_actual != crc32_expected {
            return Err(KokekError::CorruptChecksum {
                format: "KKL1",
                expected: crc32_expected,
                actual: crc32_actual,
            });
        }
    }

    let u32_at = |off| {
        read_u32_le(bytes, off).ok_or(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "header read out of bounds",
        })
    };
    let root_count = u32_at(20)?;
    let verified_root_count = u32_at(24)?;
    let stem_count = u32_at(28)?;
    let stem_record_count = u32_at(32)?;
    let ascii_stem_count = u32_at(36)?;
    let ascii_target_count = u32_at(40)?;
    let abbr_count = u32_at(44)?;
    let extra_ham_count = u32_at(48)?;
    let extra_pron_count = u32_at(52)?;
    let extra_comp_count = u32_at(56)?;
    let extra_vstem_count = u32_at(60)?;
    let extra_attr_count = u32_at(64)?;
    let reserved = u32_at(68)?;
    if reserved != 0 {
        return Err(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "non-zero reserved header field",
        });
    }

    // Step 6: count invariants.
    if verified_root_count > root_count || (root_count as usize) > MAX_ROOT_COUNT || stem_count == 0
    {
        return Err(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "invalid root_count / verified_root_count / stem_count",
        });
    }

    let mut sections = [(0u32, 0u32); KKL1_SECTION_COUNT];
    for (idx, slot) in sections.iter_mut().enumerate() {
        let base = 72 + idx * 8;
        let off = u32_at(base)?;
        let len = u32_at(base + 4)?;
        // Step 7: section alignment and bounds.
        if (off as usize) < KKL1_HEADER_SIZE || !off.is_multiple_of(4) {
            return Err(KokekError::InvalidLayout {
                format: "KKL1",
                detail: "section offset before header end or not 4-byte aligned",
            });
        }
        let end = (off as usize)
            .checked_add(len as usize)
            .ok_or(KokekError::InvalidLayout {
                format: "KKL1",
                detail: "section range overflow",
            })?;
        if end > bytes.len() {
            return Err(KokekError::TruncatedData {
                format: "KKL1",
                expected_min: end,
                actual: bytes.len(),
            });
        }
        *slot = (off, len);
    }

    let header = Kkl1Header {
        version,
        flags,
        lexicon_hash,
        crc32: crc32_expected,
        root_count,
        verified_root_count,
        stem_count,
        stem_record_count,
        ascii_stem_count,
        ascii_target_count,
        abbr_count,
        extra_ham_count,
        extra_pron_count,
        extra_comp_count,
        extra_vstem_count,
        extra_attr_count,
        sections,
    };

    let sec = |idx: usize| -> &[u8] {
        let (off, len) = header.sections[idx];
        let start = off as usize;
        bytes.get(start..start + len as usize).unwrap_or(&[])
    };

    // Step 7 continued: exact byte lengths of fixed-width & Offset2L sections (32-bit safe).
    let check_len = |idx: usize, expected: Option<usize>, detail: &'static str| {
        if expected != Some(sec(idx).len()) {
            Err(KokekError::InvalidLayout {
                format: "KKL1",
                detail,
            })
        } else {
            Ok(())
        }
    };
    check_len(
        SEC_G_PREFIX2,
        (NUM_PREFIX2_BUCKETS + 1).checked_mul(4),
        "g_prefix2 byte length mismatch",
    )?;
    check_len(
        SEC_G_STR_OFF_2L,
        offset_2l_byte_len(stem_count as usize, KKL1_OFFSET_BLOCK),
        "g_str_off_2l byte length mismatch",
    )?;
    check_len(
        SEC_G_REC_START_2L,
        offset_2l_byte_len(stem_count as usize, KKL1_OFFSET_BLOCK),
        "g_rec_start_2l byte length mismatch",
    )?;
    check_len(
        SEC_G_RECORDS,
        (stem_record_count as usize).checked_mul(4),
        "g_records byte length mismatch",
    )?;
    check_len(
        SEC_A_PREFIX2,
        (NUM_PREFIX2_BUCKETS + 1).checked_mul(4),
        "a_prefix2 byte length mismatch",
    )?;
    check_len(
        SEC_A_TGT_START_2L,
        offset_2l_byte_len(ascii_stem_count as usize, KKL1_OFFSET_BLOCK),
        "a_tgt_start_2l byte length mismatch",
    )?;
    check_len(
        SEC_A_TARGETS,
        (ascii_target_count as usize).checked_mul(4),
        "a_targets byte length mismatch",
    )?;
    check_len(
        SEC_ROOT_STEM_ID,
        (root_count as usize).checked_mul(4),
        "root_stem_id byte length mismatch",
    )?;
    check_len(
        SEC_ROOT_FLAGS,
        (root_count as usize).checked_mul(2),
        "root_flags byte length mismatch",
    )?;
    check_len(
        SEC_ROOT_POS,
        Some(root_count as usize),
        "root_pos byte length mismatch",
    )?;
    check_len(
        SEC_EXTRA_HAM,
        (extra_ham_count as usize).checked_mul(12),
        "extra_ham byte length mismatch",
    )?;
    check_len(
        SEC_EXTRA_PRON,
        (extra_pron_count as usize).checked_mul(12),
        "extra_pron byte length mismatch",
    )?;
    check_len(
        SEC_EXTRA_COMP,
        (extra_comp_count as usize).checked_mul(12),
        "extra_comp byte length mismatch",
    )?;
    check_len(
        SEC_EXTRA_VSTEM,
        (extra_vstem_count as usize).checked_mul(8),
        "extra_vstem byte length mismatch",
    )?;
    check_len(
        SEC_ABBREVIATIONS,
        (abbr_count as usize).checked_mul(8),
        "abbreviations byte length mismatch",
    )?;
    check_len(
        SEC_EXTRA_ATTRS,
        (extra_attr_count as usize).checked_mul(8),
        "extra_attrs byte length mismatch",
    )?;

    if !full_verify {
        return Ok(header);
    }

    // Step 8: UTF-8 string pool validation.
    let string_pool =
        std::str::from_utf8(sec(SEC_STRING_POOL)).map_err(|_| KokekError::InvalidLayout {
            format: "KKL1",
            detail: "invalid UTF-8 in string_pool",
        })?;

    // Step 9: prefix2 monotonicity + Offset2L sentinels & superblock rel_offset[sb*256]==0.
    let check_prefix2 = |slice: &[u8], expected_end: u32, detail: &'static str| {
        let mut prev = 0u32;
        for i in 0..=NUM_PREFIX2_BUCKETS {
            let v = read_u32_le(slice, i * 4).ok_or(KokekError::InvalidLayout {
                format: "KKL1",
                detail,
            })?;
            if (i == 0 && v != 0) || v < prev {
                return Err(KokekError::InvalidLayout {
                    format: "KKL1",
                    detail,
                });
            }
            prev = v;
        }
        if prev != expected_end {
            return Err(KokekError::InvalidLayout {
                format: "KKL1",
                detail,
            });
        }
        Ok(())
    };
    check_prefix2(sec(SEC_G_PREFIX2), stem_count, "invalid g_prefix2 table")?;
    check_prefix2(
        sec(SEC_A_PREFIX2),
        ascii_stem_count,
        "invalid a_prefix2 table",
    )?;

    let g_str_end = validate_offset_2l(
        sec(SEC_G_STR_OFF_2L),
        stem_count as usize,
        KKL1_OFFSET_BLOCK,
        "KKL1",
    )?;
    if (g_str_end as usize) > string_pool.len() {
        return Err(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "g_str_off_2l exceeds string_pool length",
        });
    }
    let g_rec_end = validate_offset_2l(
        sec(SEC_G_REC_START_2L),
        stem_count as usize,
        KKL1_OFFSET_BLOCK,
        "KKL1",
    )?;
    if g_rec_end != stem_record_count {
        return Err(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "g_rec_start_2l sentinel != stem_record_count",
        });
    }
    let a_tgt_end = validate_offset_2l(
        sec(SEC_A_TGT_START_2L),
        ascii_stem_count as usize,
        KKL1_OFFSET_BLOCK,
        "KKL1",
    )?;
    if a_tgt_end != ascii_target_count {
        return Err(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "a_tgt_start_2l sentinel != ascii_target_count",
        });
    }

    // Step 10: full bounds & UTF-8 char-boundary checks.
    for sid in 0..stem_count as usize {
        let (s, e) = offset_2l_range(
            sec(SEC_G_STR_OFF_2L),
            stem_count as usize,
            KKL1_OFFSET_BLOCK,
            sid,
        )
        .ok_or(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "g_str_off_2l range out of bounds",
        })?;
        if !string_pool.is_char_boundary(s as usize) || !string_pool.is_char_boundary(e as usize) {
            return Err(KokekError::InvalidLayout {
                format: "KKL1",
                detail: "stem slice is not on UTF-8 char boundaries",
            });
        }
    }
    for &pos in sec(SEC_ROOT_POS) {
        if !(1..=19).contains(&pos) {
            return Err(KokekError::InvalidLayout {
                format: "KKL1",
                detail: "root_pos outside 1..=19",
            });
        }
    }
    let root_sid_sec = sec(SEC_ROOT_STEM_ID);
    for i in 0..root_count as usize {
        let sid = read_u32_le(root_sid_sec, i * 4).unwrap_or(u32::MAX);
        if sid >= stem_count {
            return Err(KokekError::InvalidLayout {
                format: "KKL1",
                detail: "root_stem_id out of range",
            });
        }
    }
    let a_tgt_sec = sec(SEC_A_TARGETS);
    for i in 0..ascii_target_count as usize {
        let sid = read_u32_le(a_tgt_sec, i * 4).unwrap_or(u32::MAX);
        if sid >= stem_count {
            return Err(KokekError::InvalidLayout {
                format: "KKL1",
                detail: "a_targets stem_id out of range",
            });
        }
    }
    let g_rec_sec = sec(SEC_G_RECORDS);
    for i in 0..stem_record_count as usize {
        let raw = read_u32_le(g_rec_sec, i * 4).unwrap_or(u32::MAX);
        let rec = StemRecord(raw);
        if rec.root_id() >= root_count
            || rec.vowel_req_raw() == 3
            || rec.verb_stem_kind_raw() > 9
            || (raw >> 31) != 0
        {
            return Err(KokekError::InvalidLayout {
                format: "KKL1",
                detail: "invalid StemRecord bitfield",
            });
        }
    }

    let check_str_ref = |off: u32, len: u16| -> Result<()> {
        let s = off as usize;
        let e = s
            .checked_add(len as usize)
            .ok_or(KokekError::InvalidLayout {
                format: "KKL1",
                detail: "StrRef overflow",
            })?;
        if e > string_pool.len()
            || !string_pool.is_char_boundary(s)
            || !string_pool.is_char_boundary(e)
        {
            return Err(KokekError::InvalidLayout {
                format: "KKL1",
                detail: "StrRef out of bounds or invalid char boundary",
            });
        }
        Ok(())
    };

    for idx in [SEC_EXTRA_HAM, SEC_EXTRA_COMP] {
        let s = sec(idx);
        let count = s.len() / 12;
        let mut prev_rid: Option<u32> = None;
        for i in 0..count {
            let rid = read_u32_le(s, i * 12).unwrap_or(u32::MAX);
            let off = read_u32_le(s, i * 12 + 4).unwrap_or(u32::MAX);
            let len = read_u16_le(s, i * 12 + 8).unwrap_or(u16::MAX);
            let pad = read_u16_le(s, i * 12 + 10).unwrap_or(1);
            if rid >= root_count || pad != 0 || prev_rid.is_some_and(|p| rid <= p) {
                return Err(KokekError::InvalidLayout {
                    format: "KKL1",
                    detail: "invalid sparse extra string entry",
                });
            }
            check_str_ref(off, len)?;
            prev_rid = Some(rid);
        }
    }
    // Section 12 (`extra_pron`) allows contiguous duplicate `root_id` records for
    // multi-pronunciation entries, so `root_id` must be monotonically non-decreasing.
    {
        let s = sec(SEC_EXTRA_PRON);
        let count = s.len() / 12;
        let mut prev_rid: Option<u32> = None;
        for i in 0..count {
            let rid = read_u32_le(s, i * 12).unwrap_or(u32::MAX);
            let off = read_u32_le(s, i * 12 + 4).unwrap_or(u32::MAX);
            let len = read_u16_le(s, i * 12 + 8).unwrap_or(u16::MAX);
            let pad = read_u16_le(s, i * 12 + 10).unwrap_or(1);
            if rid >= root_count || pad != 0 || prev_rid.is_some_and(|p| rid < p) {
                return Err(KokekError::InvalidLayout {
                    format: "KKL1",
                    detail: "invalid extra_pron entry",
                });
            }
            check_str_ref(off, len)?;
            prev_rid = Some(rid);
        }
    }
    {
        let s = sec(SEC_EXTRA_VSTEM);
        let count = s.len() / 8;
        let mut prev_rid: Option<u32> = None;
        for i in 0..count {
            let rid = read_u32_le(s, i * 8).unwrap_or(u32::MAX);
            let sid = read_u32_le(s, i * 8 + 4).unwrap_or(u32::MAX);
            if rid >= root_count || sid >= stem_count || prev_rid.is_some_and(|p| rid <= p) {
                return Err(KokekError::InvalidLayout {
                    format: "KKL1",
                    detail: "invalid extra_vstem entry",
                });
            }
            prev_rid = Some(rid);
        }
    }
    {
        let s = sec(SEC_ABBREVIATIONS);
        let count = s.len() / 8;
        for i in 0..count {
            let off = read_u32_le(s, i * 8).unwrap_or(u32::MAX);
            let len = read_u16_le(s, i * 8 + 4).unwrap_or(u16::MAX);
            let fl = s[i * 8 + 6];
            let pad = s[i * 8 + 7];
            if (fl & !ABBR_COLLIDES_WITH_WORD) != 0 || pad != 0 {
                return Err(KokekError::InvalidLayout {
                    format: "KKL1",
                    detail: "invalid abbreviation flags/padding",
                });
            }
            check_str_ref(off, len)?;
        }
    }
    {
        let s = sec(SEC_EXTRA_ATTRS);
        let count = s.len() / 8;
        let mut prev_rid: Option<u32> = None;
        for i in 0..count {
            let rid = read_u32_le(s, i * 8).unwrap_or(u32::MAX);
            let ext = read_u16_le(s, i * 8 + 4).unwrap_or(u16::MAX);
            let pad = read_u16_le(s, i * 8 + 6).unwrap_or(1);
            if rid >= root_count
                || ExtRootFlags::from_bits(ext).is_none()
                || pad != 0
                || prev_rid.is_some_and(|p| rid <= p)
            {
                return Err(KokekError::InvalidLayout {
                    format: "KKL1",
                    detail: "invalid extra_attrs entry",
                });
            }
            prev_rid = Some(rid);
        }
    }

    Ok(header)
}

impl CompiledLexicon {
    fn empty() -> Self {
        Self {
            bytes: LexiconBytes::Static(&[]),
            header: Kkl1Header::empty(),
            base_id: 1,
            pool_static: Some(""),
            g_str_rel_base: 4,
            g_rec_rel_base: 4,
            ext_attr_bloom: [0u64; 64],
        }
    }

    /// Fast-path static loader for compile-time embedded `KKL1` images (`base_id = 1`).
    /// Runs O(1) header/section bounds + UTF-8 string pool validation in release builds
    /// (`< 0.1 ms`), and full CRC-32 + structural verification in debug/test builds.
    pub(crate) fn from_static_verified(bytes: &'static [u8]) -> Result<Self> {
        let header = parse_and_validate_kkl1(bytes, cfg!(debug_assertions))?;
        let pool_static = static_pool_str(bytes, &header)?;
        let stem_count = header.stem_count as usize;
        let rel_base = offset_2l_rel_base_256(stem_count).ok_or(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "Offset2L rel_base overflow",
        })?;
        let ext_attr_bloom = build_ext_attr_bloom(bytes, &header);
        Ok(Self {
            bytes: LexiconBytes::Static(bytes),
            header,
            base_id: 1,
            pool_static: Some(pool_static),
            g_str_rel_base: rel_base,
            g_rec_rel_base: rel_base,
            ext_attr_bloom,
        })
    }

    /// Fallible accessor for the embedded `data/lexicon.kkl1` image.
    pub fn try_embedded() -> Result<&'static CompiledLexicon> {
        static EMBEDDED: OnceLock<Result<CompiledLexicon>> = OnceLock::new();
        let res = EMBEDDED.get_or_init(|| {
            CompiledLexicon::from_static_verified(EMBEDDED_LEXICON_BYTES.as_bytes())
        });
        match res {
            Ok(lex) => Ok(lex),
            Err(_) => {
                match CompiledLexicon::from_static_verified(EMBEDDED_LEXICON_BYTES.as_bytes()) {
                    Err(err) => Err(err),
                    Ok(_) => Err(KokekError::InvalidLayout {
                        format: "KKL1",
                        detail: "embedded lexicon initialization failed",
                    }),
                }
            }
        }
    }

    /// Returns the shared, zero-copy embedded `data/lexicon.kkl1` (`base_id == 1`, O(1) load,
    /// 0 B heap allocation, panic-free).
    #[inline]
    pub fn embedded() -> &'static CompiledLexicon {
        static EMPTY: OnceLock<CompiledLexicon> = OnceLock::new();
        match Self::try_embedded() {
            Ok(lex) => lex,
            Err(_) => EMPTY.get_or_init(CompiledLexicon::empty),
        }
    }

    /// Fully validates an external static `KKL1` byte slice (CRC-32, UTF-8, bounds, monotonicity)
    /// and allocates a unique `base_id >= 2` to prevent cache collisions across custom lexicons.
    pub fn from_bytes(bytes: &'static [u8]) -> Result<Self> {
        let header = parse_and_validate_kkl1(bytes, true)?;
        let pool_static = static_pool_str(bytes, &header)?;
        let stem_count = header.stem_count as usize;
        let rel_base = offset_2l_rel_base_256(stem_count).ok_or(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "Offset2L rel_base overflow",
        })?;
        let ext_attr_bloom = build_ext_attr_bloom(bytes, &header);
        Ok(Self {
            bytes: LexiconBytes::Static(bytes),
            header,
            base_id: next_lexicon_version(),
            pool_static: Some(pool_static),
            g_str_rel_base: rel_base,
            g_rec_rel_base: rel_base,
            ext_attr_bloom,
        })
    }

    /// Fully validates an owned `Vec<u8>` containing a `KKL1` image (`base_id >= 2`).
    pub fn from_vec(bytes: Vec<u8>) -> Result<Self> {
        Self::from_arc(Arc::from(bytes))
    }

    /// Fully validates a shared `Arc<[u8]>` containing a `KKL1` image (`base_id >= 2`).
    pub fn from_arc(bytes: Arc<[u8]>) -> Result<Self> {
        let header = parse_and_validate_kkl1(&bytes, true)?;
        let stem_count = header.stem_count as usize;
        let rel_base = offset_2l_rel_base_256(stem_count).ok_or(KokekError::InvalidLayout {
            format: "KKL1",
            detail: "Offset2L rel_base overflow",
        })?;
        let ext_attr_bloom = build_ext_attr_bloom(&bytes, &header);
        Ok(Self {
            bytes: LexiconBytes::Owned(bytes),
            header,
            base_id: next_lexicon_version(),
            pool_static: None,
            g_str_rel_base: rel_base,
            g_rec_rel_base: rel_base,
            ext_attr_bloom,
        })
    }

    /// Fully validates either a borrowed `'static` slice (zero copy) or owned `Vec<u8>` (`base_id >= 2`).
    pub fn from_cow(bytes: Cow<'static, [u8]>) -> Result<Self> {
        match bytes {
            Cow::Borrowed(slice) => Self::from_bytes(slice),
            Cow::Owned(vec) => Self::from_vec(vec),
        }
    }

    /// Copies and fully validates an arbitrary byte slice containing a `KKL1` image (`base_id >= 2`).
    pub fn from_slice(bytes: &[u8]) -> Result<Self> {
        Self::from_arc(Arc::from(bytes))
    }

    #[inline]
    pub fn header(&self) -> Kkl1Header {
        self.header
    }

    #[inline]
    pub fn base_id(&self) -> u64 {
        self.base_id
    }

    #[inline]
    pub fn root_count(&self) -> usize {
        self.header.root_count as usize
    }

    #[inline]
    pub fn verified_root_count(&self) -> usize {
        self.header.verified_root_count as usize
    }

    #[inline]
    pub fn stem_count(&self) -> usize {
        self.header.stem_count as usize
    }

    #[inline]
    fn section(&self, idx: usize) -> &[u8] {
        let (off, len) = self.header.sections[idx];
        let start = off as usize;
        let end = start.saturating_add(len as usize);
        self.bytes.as_slice().get(start..end).unwrap_or(&[])
    }

    #[inline]
    fn pool_str(&self, off: usize, end: usize) -> Option<&str> {
        if let Some(pool) = self.pool_static {
            pool.get(off..end)
        } else {
            let slice = self.section(SEC_STRING_POOL).get(off..end)?;
            std::str::from_utf8(slice).ok()
        }
    }

    #[inline]
    fn stem_range(&self, stem_id: u32) -> Option<(usize, usize)> {
        let (s, e) = offset_2l_range_256(
            self.section(SEC_G_STR_OFF_2L),
            self.g_str_rel_base,
            self.header.stem_count as usize,
            stem_id as usize,
        )?;
        Some((s as usize, e as usize))
    }

    #[inline]
    pub fn stem_str(&self, stem_id: u32) -> Option<&str> {
        let (s, e) = self.stem_range(stem_id)?;
        self.pool_str(s, e)
    }

    /// Binary search for exact surface stem `stem` in `G` via `g_prefix2` (raw byte comparison).
    pub fn get_stem_id(&self, stem: &str) -> Option<u32> {
        let stem_count = self.header.stem_count as usize;
        if stem.is_empty() || stem_count == 0 {
            return None;
        }
        let b = prefix2_bucket(stem);
        let p2 = self.section(SEC_G_PREFIX2);
        let mut lo = read_u32_le(p2, b * 4)? as usize;
        let mut hi = read_u32_le(p2, (b + 1) * 4)? as usize;
        let target = stem.as_bytes();
        let g_str_off = self.section(SEC_G_STR_OFF_2L);
        let pool = self.section(SEC_STRING_POOL);
        let rel_base = self.g_str_rel_base;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let (s, e) = offset_2l_range_256(g_str_off, rel_base, stem_count, mid)?;
            let cand = pool.get(s as usize..e as usize)?;
            match cand.cmp(target) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => return Some(mid as u32),
            }
        }
        None
    }

    /// Progressive galloping prefix scan over `G` (`docs/specs/binary-formats.md` §3.4.1).
    pub fn prefixes_of<'a>(&'a self, word: &str, mut visitor: impl FnMut(&'a str, u32)) {
        let stem_count = self.header.stem_count as usize;
        if stem_count == 0 {
            return;
        }
        let mut chars = word.char_indices();
        let Some((_, c0)) = chars.next() else {
            return;
        };
        let p1_len = c0.len_utf8();
        let p1 = &word[..p1_len];
        let p2_sec = self.section(SEC_G_PREFIX2);
        let g_str_off = self.section(SEC_G_STR_OFF_2L);
        let pool = self.section(SEC_STRING_POOL);
        let rel_base = self.g_str_rel_base;

        // 1-char prefix lookup using already-fetched section slices (most letters have empty 1-char bucket).
        let bk1 = prefix2_bucket(p1);
        if let (Some(lo1), Some(hi1)) = (
            read_u32_le(p2_sec, bk1 * 4),
            read_u32_le(p2_sec, (bk1 + 1) * 4),
        ) {
            let mut l1 = lo1 as usize;
            let mut r1 = hi1 as usize;
            let target1 = p1.as_bytes();
            while l1 < r1 {
                let mid = l1 + (r1 - l1) / 2;
                let Some((s, e)) = offset_2l_range_256(g_str_off, rel_base, stem_count, mid) else {
                    break;
                };
                let Some(cand) = pool.get(s as usize..e as usize) else {
                    break;
                };
                match cand.cmp(target1) {
                    Ordering::Less => l1 = mid + 1,
                    Ordering::Greater => r1 = mid,
                    Ordering::Equal => {
                        if let Some(st) = self.pool_str(s as usize, e as usize) {
                            visitor(st, mid as u32);
                        }
                        break;
                    }
                }
            }
        }

        let Some((_, c1)) = chars.next() else {
            return;
        };
        let p2_len = p1_len + c1.len_utf8();
        let bk2 = prefix2_bucket(&word[..p2_len]);
        let (Some(lo_u32), Some(hi_u32)) = (
            read_u32_le(p2_sec, bk2 * 4),
            read_u32_le(p2_sec, (bk2 + 1) * 4),
        ) else {
            return;
        };
        let mut lo = lo_u32 as usize;
        let hi = hi_u32 as usize;
        if lo >= hi {
            return;
        }

        let mut cached_lo: Option<(usize, usize, usize)> = None;
        let mut pos = p1_len;
        let wb = word.as_bytes();
        while pos < wb.len() {
            let b = wb[pos];
            pos += if b < 0x80 {
                1
            } else if b < 0xE0 {
                2
            } else if b < 0xF0 {
                3
            } else {
                4
            };
            let pref_b = &wb[..pos];
            if lo >= hi {
                break;
            }
            let (cs, ce) = match cached_lo {
                Some((cid, s, e)) if cid == lo => (s, e),
                _ => {
                    let Some((s, e)) = offset_2l_range_256(g_str_off, rel_base, stem_count, lo)
                    else {
                        break;
                    };
                    (s as usize, e as usize)
                }
            };
            let Some(cur_b) = pool.get(cs..ce) else {
                break;
            };
            let (cand_s, cand_e, cand_b) = if cur_b < pref_b {
                let mut delta = 1usize;
                let mut prev = lo;
                let mut cur = lo + 1;
                while cur < hi {
                    let Some((s, e)) = offset_2l_range_256(g_str_off, rel_base, stem_count, cur)
                    else {
                        break;
                    };
                    let Some(sb) = pool.get(s as usize..e as usize) else {
                        break;
                    };
                    if sb < pref_b {
                        prev = cur;
                        delta = delta.saturating_mul(2);
                        cur = lo.saturating_add(delta);
                    } else {
                        break;
                    }
                }
                let mut l = prev + 1;
                let mut r = cur.min(hi);
                while l < r {
                    let m = l + (r - l) / 2;
                    let Some((s, e)) = offset_2l_range_256(g_str_off, rel_base, stem_count, m)
                    else {
                        return;
                    };
                    let Some(sb) = pool.get(s as usize..e as usize) else {
                        return;
                    };
                    if sb < pref_b {
                        l = m + 1;
                    } else {
                        r = m;
                    }
                }
                lo = l;
                if lo >= hi {
                    break;
                }
                let Some((s, e)) = offset_2l_range_256(g_str_off, rel_base, stem_count, lo) else {
                    break;
                };
                let Some(sb) = pool.get(s as usize..e as usize) else {
                    break;
                };
                (s as usize, e as usize, sb)
            } else {
                (cs, ce, cur_b)
            };
            if !cand_b.starts_with(pref_b) {
                break;
            }
            if cand_b == pref_b {
                if let Some(cand_str) = self.pool_str(cand_s, cand_e) {
                    visitor(cand_str, lo as u32);
                }
                lo += 1;
                cached_lo = None;
            } else {
                cached_lo = Some((lo, cand_s, cand_e));
            }
        }
    }

    /// Returns an iterator over all `StemRecord`s belonging to `stem_id`.
    #[inline]
    pub fn stem_records(&self, stem_id: u32) -> impl Iterator<Item = StemRecord> + '_ {
        let range = offset_2l_range_256(
            self.section(SEC_G_REC_START_2L),
            self.g_rec_rel_base,
            self.header.stem_count as usize,
            stem_id as usize,
        )
        .map_or(0..0, |(s, e)| s as usize..e as usize);
        let recs = self.section(SEC_G_RECORDS);
        range.filter_map(move |i| read_u32_le(recs, i * 4).map(StemRecord))
    }

    /// Hot-path search stem visitor: filters by `unlu_ister` BEFORE resolving root metadata and
    /// defers `SEC_EXTRA_HAM` (`dictionary_form`) lookup until a parse actually completes (passes
    /// `Some(root_id)` when `FLAG_HAS_HAM_DIFF` is set; omits unused `bilesik_kok`).
    #[inline]
    pub(crate) fn for_each_stem_id_search<'a>(
        &'a self,
        stem_id: u32,
        surface: &'a str,
        kalan_ilk_unlu: Option<bool>,
        mut visitor: impl FnMut(StemHitRef<'a>, Option<u32>),
    ) {
        let Some((rs, re)) = offset_2l_range_256(
            self.section(SEC_G_REC_START_2L),
            self.g_rec_rel_base,
            self.header.stem_count as usize,
            stem_id as usize,
        ) else {
            return;
        };
        let recs = self.section(SEC_G_RECORDS);
        let root_sid_sec = self.section(SEC_ROOT_STEM_ID);
        let root_flags_sec = self.section(SEC_ROOT_FLAGS);
        let root_pos_sec = self.section(SEC_ROOT_POS);
        let root_count = self.header.root_count;
        let verified_count = self.header.verified_root_count;

        for i in rs as usize..re as usize {
            let Some(raw) = read_u32_le(recs, i * 4) else {
                continue;
            };
            let rec = StemRecord(raw);
            let unlu_ister = rec.vowel_req();
            if let Some(ister) = unlu_ister {
                let uygun = if ister {
                    kalan_ilk_unlu == Some(true)
                } else {
                    kalan_ilk_unlu != Some(true)
                };
                if !uygun {
                    continue;
                }
            }
            let root_id = rec.root_id();
            if root_id >= root_count {
                continue;
            }
            let ridx = root_id as usize;
            let Some(rsid) = read_u32_le(root_sid_sec, ridx * 4) else {
                continue;
            };
            let kok_str = if rsid == stem_id {
                surface
            } else {
                let Some(s) = self.stem_str(rsid) else {
                    continue;
                };
                s
            };
            let Some(flags) = read_u16_le(root_flags_sec, ridx * 2) else {
                continue;
            };
            let Some(tur) = root_pos_sec.get(ridx).copied().and_then(pos_from_raw) else {
                continue;
            };
            let okunus = if (flags & FLAG_HAS_PRONUNCIATION) == 0 {
                None
            } else {
                self.root_pronunciation(root_id)
            };
            let ham_diff = ((flags & FLAG_HAS_HAM_DIFF) != 0).then_some(root_id);
            let kok = KokRef {
                kok: kok_str,
                ham: kok_str,
                okunus,
                tur,
                oz: oznitelik_from_flags(flags),
                ext_flags: self.root_ext_flags(root_id),
                zaman: (flags & FLAG_TIME) != 0,
                bilesik_kok: None,
                verified: root_id < verified_count,
                root_id: Some(root_id),
            };
            visitor(
                StemHitRef {
                    yuzey: surface,
                    unlu_ister,
                    degisik_zamir: rec.modified_pronoun(),
                    bilesik_govde: rec.compound_stem(),
                    fiil: rec.verb_stem_kind(),
                    kok,
                },
                ham_diff,
            );
        }
    }

    /// Visits every [`StemHitRef`] belonging to a resolved `stem_id` (zero allocations).
    #[inline]
    pub fn for_each_stem_id<'a>(
        &'a self,
        stem_id: u32,
        surface: &'a str,
        mut visitor: impl FnMut(StemHitRef<'a>),
    ) {
        for rec in self.stem_records(stem_id) {
            if let Some(kok) = self.root_ref_with_stem_hint(rec.root_id(), stem_id, surface) {
                visitor(StemHitRef {
                    yuzey: surface,
                    unlu_ister: rec.vowel_req(),
                    degisik_zamir: rec.modified_pronoun(),
                    bilesik_govde: rec.compound_stem(),
                    fiil: rec.verb_stem_kind(),
                    kok,
                });
            }
        }
    }

    /// Visits every [`StemHitRef`] matching surface `stem` in `G` (zero allocations).
    #[inline]
    pub fn for_each_stem<'a>(&'a self, stem: &str, visitor: impl FnMut(StemHitRef<'a>)) {
        if let Some(sid) = self.get_stem_id(stem)
            && let Some(surface) = self.stem_str(sid)
        {
            self.for_each_stem_id(sid, surface, visitor);
        }
    }

    /// Zero-allocation lookup of all `(stem_id, surface_str)` targets in `G` whose surface stem
    /// ASCII-folds to `ascii_stem` (table `A`).
    pub fn for_each_ascii_target_stem<'a>(
        &'a self,
        ascii_stem: &str,
        mut visitor: impl FnMut(u32, &'a str),
    ) {
        if ascii_stem.is_empty() || self.header.ascii_stem_count == 0 {
            return;
        }
        let b = prefix2_bucket(ascii_stem);
        let p2 = self.section(SEC_A_PREFIX2);
        let (Some(lo_u32), Some(hi_u32)) = (read_u32_le(p2, b * 4), read_u32_le(p2, (b + 1) * 4))
        else {
            return;
        };
        let mut lo = lo_u32 as usize;
        let mut hi = hi_u32 as usize;
        let a_tgt_starts = self.section(SEC_A_TGT_START_2L);
        let a_targets = self.section(SEC_A_TARGETS);
        let a_count = self.header.ascii_stem_count as usize;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let Some((s, e)) = offset_2l_range(a_tgt_starts, a_count, KKL1_OFFSET_BLOCK, mid)
            else {
                return;
            };
            if s >= e {
                return;
            }
            let Some(first_sid) = read_u32_le(a_targets, (s as usize) * 4) else {
                return;
            };
            let Some(first_str) = self.stem_str(first_sid) else {
                return;
            };
            match cmp_ascii_folded(first_str, ascii_stem) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    for i in s as usize..e as usize {
                        if let Some(sid) = read_u32_le(a_targets, i * 4)
                            && let Some(surf) = self.stem_str(sid)
                        {
                            visitor(sid, surf);
                        }
                    }
                    return;
                }
            }
        }
    }

    /// Visits every [`StemHitRef`] in `G` whose surface stem ASCII-folds to `ascii_stem`.
    #[inline]
    pub fn for_each_ascii_stem<'a>(
        &'a self,
        ascii_stem: &str,
        mut visitor: impl FnMut(StemHitRef<'a>),
    ) {
        self.for_each_ascii_target_stem(ascii_stem, |sid, surf| {
            self.for_each_stem_id(sid, surf, &mut visitor);
        });
    }

    /// Checks whether any ASCII-folded stem key in `A` starts with `ascii_prefix`.
    pub fn has_ascii_prefix(&self, ascii_prefix: &str) -> bool {
        if ascii_prefix.is_empty() || self.header.ascii_stem_count == 0 {
            return false;
        }
        let a_tgt_starts = self.section(SEC_A_TGT_START_2L);
        let a_targets = self.section(SEC_A_TARGETS);
        let a_count = self.header.ascii_stem_count as usize;
        let mut lo = 0usize;
        let mut hi = a_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let Some((s, _)) = offset_2l_range(a_tgt_starts, a_count, KKL1_OFFSET_BLOCK, mid)
            else {
                return false;
            };
            let Some(first_sid) = read_u32_le(a_targets, (s as usize) * 4) else {
                return false;
            };
            let Some(first_str) = self.stem_str(first_sid) else {
                return false;
            };
            if cmp_ascii_folded(first_str, ascii_prefix) == Ordering::Less {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo >= a_count {
            return false;
        }
        let Some((s, _)) = offset_2l_range(a_tgt_starts, a_count, KKL1_OFFSET_BLOCK, lo) else {
            return false;
        };
        let Some(first_sid) = read_u32_le(a_targets, (s as usize) * 4) else {
            return false;
        };
        self.stem_str(first_sid)
            .is_some_and(|st| starts_with_ascii_folded(st, ascii_prefix))
    }

    #[inline]
    pub fn root_stem_id(&self, root_id: u32) -> Option<u32> {
        if root_id >= self.header.root_count {
            return None;
        }
        read_u32_le(self.section(SEC_ROOT_STEM_ID), (root_id as usize) * 4)
    }

    #[inline]
    pub fn root_kok(&self, root_id: u32) -> Option<&str> {
        self.stem_str(self.root_stem_id(root_id)?)
    }

    #[inline]
    pub fn root_flags(&self, root_id: u32) -> Option<u16> {
        if root_id >= self.header.root_count {
            return None;
        }
        read_u16_le(self.section(SEC_ROOT_FLAGS), (root_id as usize) * 2)
    }

    #[inline]
    pub fn root_pos_raw(&self, root_id: u32) -> Option<u8> {
        self.section(SEC_ROOT_POS).get(root_id as usize).copied()
    }

    #[inline]
    pub fn root_pos(&self, root_id: u32) -> Option<Pos> {
        pos_from_raw(self.root_pos_raw(root_id)?)
    }

    fn lookup_extra_str(&self, sec_idx: usize, root_id: u32) -> Option<&str> {
        let s = self.section(sec_idx);
        let count = s.len() / 12;
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let rid = read_u32_le(s, mid * 12)?;
            match rid.cmp(&root_id) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    let off = read_u32_le(s, mid * 12 + 4)? as usize;
                    let len = read_u16_le(s, mid * 12 + 8)? as usize;
                    return self.pool_str(off, off.checked_add(len)?);
                }
            }
        }
        None
    }

    #[inline]
    pub fn root_ham(&self, root_id: u32) -> Option<&str> {
        let flags = self.root_flags(root_id)?;
        if (flags & FLAG_HAS_HAM_DIFF) == 0 {
            self.root_kok(root_id)
        } else {
            self.lookup_extra_str(SEC_EXTRA_HAM, root_id)
        }
    }

    /// Returns the sparse extended lexical attributes for `root_id` from Section 16 (`extra_attrs`)
    /// via `O(log k)` binary search (`ExtRootFlags::EMPTY` when absent or out of bounds).
    #[inline]
    pub fn root_ext_flags(&self, root_id: u32) -> ExtRootFlags {
        if root_id >= self.header.root_count || self.header.extra_attr_count == 0 {
            return ExtRootFlags::EMPTY;
        }
        let (w1, m1, w2, m2) = ext_bloom_bits(root_id);
        if (self.ext_attr_bloom[w1] & m1) == 0 || (self.ext_attr_bloom[w2] & m2) == 0 {
            return ExtRootFlags::EMPTY;
        }
        self.root_ext_flags_slow(root_id)
    }

    #[inline(never)]
    fn root_ext_flags_slow(&self, root_id: u32) -> ExtRootFlags {
        let s = self.section(SEC_EXTRA_ATTRS);
        let count = s.len() / 8;
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let Some(rid) = read_u32_le(s, mid * 8) else {
                return ExtRootFlags::EMPTY;
            };
            match rid.cmp(&root_id) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    return read_u16_le(s, mid * 8 + 4)
                        .map_or(ExtRootFlags::EMPTY, ExtRootFlags::from_bits_truncate);
                }
            }
        }
        ExtRootFlags::EMPTY
    }

    /// Returns `true` iff `root_id` carries [`ExtRootFlags::VULGAR`].
    #[inline]
    pub fn is_vulgar(&self, root_id: u32) -> bool {
        self.root_ext_flags(root_id).contains(ExtRootFlags::VULGAR)
    }

    /// Returns a zero-allocation stack iterator over all phonetic pronunciations of `root_id`
    /// (primary first, followed by alternatives in dictionary order).
    #[inline]
    pub fn root_pronunciations(&self, root_id: u32) -> PronIter<'_> {
        let Some(flags) = self.root_flags(root_id) else {
            return PronIter::empty();
        };
        if (flags & FLAG_HAS_PRONUNCIATION) == 0 {
            return PronIter::empty();
        }
        let s = self.section(SEC_EXTRA_PRON);
        let count = s.len() / 12;
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let Some(rid) = read_u32_le(s, mid * 12) else {
                return PronIter::empty();
            };
            if rid < root_id {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut end = lo;
        while end < count && read_u32_le(s, end * 12) == Some(root_id) {
            end += 1;
        }
        PronIter::from_compiled(self, s, lo, end)
    }

    #[inline]
    pub fn root_pronunciation(&self, root_id: u32) -> Option<&str> {
        self.root_pronunciations(root_id).next()
    }

    #[inline]
    pub fn root_compound(&self, root_id: u32) -> Option<&str> {
        let flags = self.root_flags(root_id)?;
        if (flags & FLAG_HAS_COMPOUND_ROOT) == 0 {
            None
        } else {
            self.lookup_extra_str(SEC_EXTRA_COMP, root_id)
        }
    }

    #[inline]
    pub fn root_vowel_stem(&self, root_id: u32) -> Option<&str> {
        let flags = self.root_flags(root_id)?;
        if (flags & FLAG_HAS_VOWEL_STEM) == 0 {
            return None;
        }
        let s = self.section(SEC_EXTRA_VSTEM);
        let count = s.len() / 8;
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let rid = read_u32_le(s, mid * 8)?;
            match rid.cmp(&root_id) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    let sid = read_u32_le(s, mid * 8 + 4)?;
                    return self.stem_str(sid);
                }
            }
        }
        None
    }

    /// Zero-allocation borrowed view of root `root_id`, reusing `hint_surface` when `root_id`'s
    /// canonical stem equals `hint_sid` (skips an extra `Offset2L` + string pool lookup on ~90% of hits).
    #[inline]
    fn root_ref_with_stem_hint<'a>(
        &'a self,
        root_id: u32,
        hint_sid: u32,
        hint_surface: &'a str,
    ) -> Option<KokRef<'a>> {
        let rsid = self.root_stem_id(root_id)?;
        let kok = if rsid == hint_sid {
            hint_surface
        } else {
            self.stem_str(rsid)?
        };
        let flags = self.root_flags(root_id)?;
        let tur = self.root_pos(root_id)?;
        let ham = if (flags & FLAG_HAS_HAM_DIFF) == 0 {
            kok
        } else {
            self.lookup_extra_str(SEC_EXTRA_HAM, root_id).unwrap_or(kok)
        };
        let okunus = if (flags & FLAG_HAS_PRONUNCIATION) == 0 {
            None
        } else {
            self.root_pronunciation(root_id)
        };
        let bilesik_kok = if (flags & FLAG_HAS_COMPOUND_ROOT) == 0 {
            None
        } else {
            self.lookup_extra_str(SEC_EXTRA_COMP, root_id)
        };
        Some(KokRef {
            kok,
            ham,
            okunus,
            tur,
            oz: oznitelik_from_flags(flags),
            ext_flags: self.root_ext_flags(root_id),
            zaman: (flags & FLAG_TIME) != 0,
            bilesik_kok,
            verified: root_id < self.header.verified_root_count,
            root_id: Some(root_id),
        })
    }

    /// Zero-allocation borrowed view of root `root_id`.
    #[inline]
    pub fn root_ref(&self, root_id: u32) -> Option<KokRef<'_>> {
        let kok = self.root_kok(root_id)?;
        let flags = self.root_flags(root_id)?;
        let tur = self.root_pos(root_id)?;
        let ham = if (flags & FLAG_HAS_HAM_DIFF) == 0 {
            kok
        } else {
            self.lookup_extra_str(SEC_EXTRA_HAM, root_id).unwrap_or(kok)
        };
        let okunus = if (flags & FLAG_HAS_PRONUNCIATION) == 0 {
            None
        } else {
            self.root_pronunciation(root_id)
        };
        let bilesik_kok = if (flags & FLAG_HAS_COMPOUND_ROOT) == 0 {
            None
        } else {
            self.lookup_extra_str(SEC_EXTRA_COMP, root_id)
        };
        Some(KokRef {
            kok,
            ham,
            okunus,
            tur,
            oz: oznitelik_from_flags(flags),
            ext_flags: self.root_ext_flags(root_id),
            zaman: (flags & FLAG_TIME) != 0,
            bilesik_kok,
            verified: root_id < self.header.verified_root_count,
            root_id: Some(root_id),
        })
    }

    /// Returns `true` iff an identical root (`Kok` equality) already exists in this compiled lexicon.
    pub fn contains_exact_root(&self, k: &Kok) -> bool {
        let Some(stem_id) = self.get_stem_id(&k.kok) else {
            return false;
        };
        for rec in self.stem_records(stem_id) {
            let rid = rec.root_id();
            if rec.is_canonical_root()
                && self.root_ref(rid).is_some_and(|r| r.matches_kok(k))
                && self.root_pronunciations(rid).eq(k.pronunciations())
            {
                return true;
            }
        }
        false
    }

    /// Reliability tier of `(root, pos)`: `2` = verified 5-dict root (or `Pos::Numeral`),
    /// `1` = `proper-from-corpus.dict`, `0` = not present.
    #[inline]
    pub fn root_tier(&self, root: &str, pos: Pos) -> u8 {
        if pos == Pos::Numeral {
            return 2;
        }
        let Some(stem_id) = self.get_stem_id(root) else {
            return 0;
        };
        let pos_code = tur_no(pos) as u8;
        let mut best = 0u8;
        for rec in self.stem_records(stem_id) {
            if rec.is_canonical_root() && self.root_pos_raw(rec.root_id()) == Some(pos_code) {
                if rec.root_id() < self.header.verified_root_count {
                    return 2;
                }
                best = 1;
            }
        }
        best
    }

    /// Derives the verified 5-dict POS bitmask directly from `G[root]` (replaces
    /// `disambig::context::sozluk_kok_turleri` with 0 extra bytes and 0 heap allocations).
    #[inline]
    pub fn verified_pos_mask(&self, root: &str) -> u32 {
        let Some(stem_id) = self.get_stem_id(root) else {
            return 0;
        };
        let mut mask = 0u32;
        for rec in self.stem_records(stem_id) {
            if rec.is_canonical_root()
                && rec.root_id() < self.header.verified_root_count
                && let Some(pos) = self.root_pos_raw(rec.root_id())
            {
                mask |= 1u32 << pos;
            }
        }
        mask
    }

    /// Derives `(compound_root, vowel_stem)` for `(root, pos)` (replaces
    /// `analyze::stem::govde_taban_haritasi` with 0 separate hash map and 0 startup cost).
    #[inline]
    pub fn stem_base_override(&self, root: &str, pos: Pos) -> Option<(Option<&str>, Option<&str>)> {
        let stem_id = self.get_stem_id(root)?;
        let pos_code = tur_no(pos) as u8;
        for rec in self.stem_records(stem_id) {
            let rid = rec.root_id();
            if rec.is_canonical_root() && self.root_pos_raw(rid) == Some(pos_code) {
                let flags = self.root_flags(rid)?;
                if (flags & (FLAG_HAS_COMPOUND_ROOT | FLAG_HAS_VOWEL_STEM)) != 0 {
                    return Some((self.root_compound(rid), self.root_vowel_stem(rid)));
                }
            }
        }
        None
    }

    /// Zero-allocation case-insensitive Turkish abbreviation lookup (`docs/specs/binary-formats.md`
    /// §3.4.5). Returns `None` if not an abbreviation, or `Some(collides_with_lowercase_word)`.
    pub fn lookup_abbreviation(&self, word: &str) -> Option<bool> {
        if word.is_empty() || word.len() > 32 || self.header.abbr_count == 0 {
            return None;
        }
        let mut buf = [0u8; 32];
        let mut len = 0usize;
        for c in word.chars() {
            let mapped = match c {
                'I' => 'ı',
                'İ' => 'i',
                _ => c.to_lowercase().next().unwrap_or(c),
            };
            let mut ch_buf = [0u8; 4];
            let encoded = mapped.encode_utf8(&mut ch_buf).as_bytes();
            if len + encoded.len() > buf.len() {
                return None;
            }
            buf[len..len + encoded.len()].copy_from_slice(encoded);
            len += encoded.len();
        }
        let target = &buf[..len];

        let s = self.section(SEC_ABBREVIATIONS);
        let pool = self.section(SEC_STRING_POOL);
        let count = self.header.abbr_count as usize;
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let off = read_u32_le(s, mid * 8)? as usize;
            let elen = read_u16_le(s, mid * 8 + 4)? as usize;
            let entry = pool.get(off..off.checked_add(elen)?)?;
            match entry.cmp(target) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    return Some((s[mid * 8 + 6] & ABBR_COLLIDES_WITH_WORD) != 0);
                }
            }
        }
        None
    }

    /// Returns `true` iff `word` is a known Turkish dotted abbreviation (case-insensitive).
    #[inline]
    pub fn is_abbreviation(&self, word: &str) -> bool {
        self.lookup_abbreviation(word).is_some()
    }

    /// Returns `true` iff `word` is a known abbreviation that collides with a lowercase Turkish
    /// dictionary word or imperative (`bul`, `öl`, `kim`, ...), matching `tokenize::cakisan_kisaltma_mi`.
    #[inline]
    pub fn is_colliding_abbreviation(&self, word: &str) -> bool {
        self.lookup_abbreviation(word) == Some(true)
    }

    /// Visits every canonical `(KokRef, Option<vowel_stem>)` matching `root` in canonical
    /// dictionary order (zero extra `KKL1` reverse tables needed for `generate()`).
    pub fn for_each_canonical_root<'a>(
        &'a self,
        root: &str,
        mut visitor: impl FnMut(KokRef<'a>, Option<&'a str>),
    ) {
        let Some(sid) = self.get_stem_id(root) else {
            return;
        };
        let Some(surf) = self.stem_str(sid) else {
            return;
        };
        for rec in self.stem_records(sid) {
            if rec.is_canonical_root() {
                let rid = rec.root_id();
                if let Some(kok) = self.root_ref_with_stem_hint(rid, sid, surf) {
                    visitor(kok, self.root_vowel_stem(rid));
                }
            }
        }
    }

    /// Returns `true` iff `word` matches a verified non-proper-noun, non-abbreviation root in `G`.
    #[inline]
    pub fn has_lowercase_word(&self, word: &str) -> bool {
        let Some(stem_id) = self.get_stem_id(word) else {
            return false;
        };
        for rec in self.stem_records(stem_id) {
            if rec.is_canonical_root()
                && rec.root_id() < self.header.verified_root_count
                && let Some(pos) = self.root_pos(rec.root_id())
                && !matches!(pos, Pos::ProperNoun | Pos::Abbreviation)
            {
                return true;
            }
        }
        false
    }
}

/// Shareable base lexicon source (`Static` for embedded default, `Owned` for custom `KKL1` bytes).
#[derive(Clone)]
pub enum LexiconSource {
    Static(&'static CompiledLexicon),
    Owned(Arc<CompiledLexicon>),
}

impl LexiconSource {
    #[inline]
    pub fn embedded() -> Self {
        Self::Static(CompiledLexicon::embedded())
    }

    #[inline]
    pub fn from_compiled(lexicon: CompiledLexicon) -> Self {
        Self::Owned(Arc::new(lexicon))
    }

    #[inline]
    pub fn as_compiled(&self) -> &CompiledLexicon {
        match self {
            Self::Static(lex) => lex,
            Self::Owned(lex) => lex,
        }
    }

    #[inline]
    pub fn base_id(&self) -> u64 {
        self.as_compiled().base_id()
    }
}

/// Zero-cost borrowed composite view combining an immutable base [`CompiledLexicon`] with an
/// optional runtime [`OverlayLexicon`].
#[derive(Clone, Copy)]
pub struct LexiconView<'a> {
    pub base: &'a CompiledLexicon,
    pub overlay: Option<&'a OverlayLexicon>,
}

impl<'a> LexiconView<'a> {
    #[inline]
    pub const fn new(base: &'a CompiledLexicon, overlay: Option<&'a OverlayLexicon>) -> Self {
        Self { base, overlay }
    }

    /// Effective monotonic cache version ID (overlay version when present, otherwise base ID).
    #[inline]
    pub fn cache_version(&self) -> u64 {
        self.overlay.map_or(self.base.base_id(), |o| o.version)
    }

    #[inline]
    pub fn root_count(&self) -> usize {
        self.base.root_count() + self.overlay.map_or(0, OverlayLexicon::root_count)
    }

    /// Returns the sparse extended lexical attributes for logical `root_id` across `base` and
    /// `overlay` (`0..base.root_count()` in `base`, `base.root_count()..` in `overlay`).
    #[inline]
    pub fn root_ext_flags(&self, root_id: u32) -> ExtRootFlags {
        let base_count = self.base.header.root_count;
        if root_id < base_count {
            self.base.root_ext_flags(root_id)
        } else if let Some(ov) = self.overlay {
            ov.root_ext_flags(root_id - base_count)
        } else {
            ExtRootFlags::EMPTY
        }
    }

    /// Returns a zero-allocation stack iterator over all phonetic pronunciations of logical
    /// `root_id` across `base` and `overlay`.
    #[inline]
    pub fn root_pronunciations(&self, root_id: u32) -> PronIter<'a> {
        let base_count = self.base.header.root_count;
        if root_id < base_count {
            self.base.root_pronunciations(root_id)
        } else if let Some(ov) = self.overlay {
            ov.root_pronunciations(root_id - base_count)
        } else {
            PronIter::empty()
        }
    }

    /// Returns `true` iff logical `root_id` carries [`ExtRootFlags::VULGAR`].
    #[inline]
    pub fn is_vulgar(&self, root_id: u32) -> bool {
        self.root_ext_flags(root_id).contains(ExtRootFlags::VULGAR)
    }

    /// Returns `true` iff any canonical `(root, pos)` entry across `base` and `overlay`
    /// carries [`ExtRootFlags::VULGAR`].
    #[inline]
    pub fn is_vulgar_root(&self, root: &str, pos: Pos) -> bool {
        let mut vulgar = false;
        self.for_each_canonical_root(root, |kok, _| {
            if kok.tur == pos && kok.ext_flags.contains(ExtRootFlags::VULGAR) {
                vulgar = true;
            }
        });
        vulgar
    }

    /// Visits every canonical `(KokRef, Option<vowel_stem>)` matching `root` across `base` and `overlay`.
    #[inline]
    pub fn for_each_canonical_root(
        &self,
        root: &str,
        mut visitor: impl FnMut(KokRef<'a>, Option<&'a str>),
    ) {
        self.base.for_each_canonical_root(root, &mut visitor);
        if let Some(ov) = self.overlay {
            let base_count = self.base.header.root_count;
            ov.for_each_canonical_root(root, |mut kok, vstem| {
                kok.root_id = kok.root_id.map(|id| base_count + id);
                visitor(kok, vstem);
            });
        }
    }

    /// Visits all matching surface stems across `base` and `overlay` (zero allocations).
    #[inline]
    pub fn for_each_stem(&self, stem: &str, mut visitor: impl FnMut(StemHitRef<'a>)) {
        self.base.for_each_stem(stem, &mut visitor);
        if let Some(ov) = self.overlay {
            let base_count = self.base.header.root_count;
            ov.for_each_stem(stem, |mut hit| {
                hit.kok.root_id = hit.kok.root_id.map(|id| base_count + id);
                visitor(hit);
            });
        }
    }

    /// Visits all matching ASCII-folded stems across `base` and `overlay` whose surface stem
    /// passes `filter(surface)` (zero allocations).
    #[inline]
    pub fn for_each_ascii_stem_filtered(
        &self,
        ascii_stem: &str,
        mut filter: impl FnMut(&str) -> bool,
        mut visitor: impl FnMut(StemHitRef<'a>),
    ) {
        self.base
            .for_each_ascii_target_stem(ascii_stem, |sid, surf| {
                if filter(surf) {
                    self.base.for_each_stem_id(sid, surf, &mut visitor);
                }
            });
        if let Some(ov) = self.overlay {
            let base_count = self.base.header.root_count;
            ov.for_each_ascii_target_stem(ascii_stem, |surf| {
                if filter(surf) {
                    ov.for_each_stem(surf, |mut hit| {
                        hit.kok.root_id = hit.kok.root_id.map(|id| base_count + id);
                        visitor(hit);
                    });
                }
            });
        }
    }

    /// Reliability tier of `(root, pos)`: overlay roots are tier `2` (verified), checked alongside `base`.
    #[inline]
    pub fn root_tier(&self, root: &str, pos: Pos) -> u8 {
        if pos == Pos::Numeral {
            return 2;
        }
        if self.overlay.is_some_and(|ov| ov.root_tier(root, pos) == 2) {
            return 2;
        }
        self.base.root_tier(root, pos)
    }

    /// Combined verified POS bitmask (`base | overlay`) for UD lemma/UPOS context features.
    #[inline]
    pub fn verified_pos_mask(&self, root: &str) -> u32 {
        self.base.verified_pos_mask(root) | self.overlay.map_or(0, |ov| ov.root_pos_mask(root))
    }

    /// Derivation stem-base override (`base` checked first, then `overlay`).
    #[inline]
    pub fn stem_base_override(
        &self,
        root: &str,
        pos: Pos,
    ) -> Option<(Option<&'a str>, Option<&'a str>)> {
        self.base
            .stem_base_override(root, pos)
            .or_else(|| self.overlay.and_then(|ov| ov.stem_base_override(root, pos)))
    }

    #[inline]
    pub fn lookup_abbreviation(&self, word: &str) -> Option<bool> {
        self.base.lookup_abbreviation(word)
    }

    #[inline]
    pub fn is_abbreviation(&self, word: &str) -> bool {
        self.base.is_abbreviation(word)
    }

    #[inline]
    pub fn is_colliding_abbreviation(&self, word: &str) -> bool {
        self.base.is_colliding_abbreviation(word)
    }

    #[inline]
    pub fn has_lowercase_word(&self, word: &str) -> bool {
        self.base.has_lowercase_word(word)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::{BTreeMap, HashMap};

    use super::*;
    use crate::lexicon::Sozluk;

    #[test]
    fn embedded_lexicon_validates_strictly_and_is_send_sync() {
        fn assert_send_sync_clone<T: Clone + Send + Sync>() {}
        assert_send_sync_clone::<CompiledLexicon>();
        assert_send_sync_clone::<LexiconSource>();

        let emb = CompiledLexicon::try_embedded().expect("embedded KKL2 valid");
        assert_eq!(emb.base_id(), 1);
        assert_eq!(emb.header().version, 2);
        #[cfg(not(feature = "slim"))]
        {
            assert_eq!(emb.header().flags, FLAG_INCLUDES_CORPUS_PROPER);
            assert_eq!(emb.root_count(), 67_465);
            assert_eq!(emb.verified_root_count(), 40_815);
            assert_eq!(emb.stem_count(), 69_065);
            assert_eq!(emb.header().extra_attr_count, 410);
        }
        #[cfg(feature = "slim")]
        {
            assert_eq!(emb.header().flags, 0);
            assert_eq!(emb.root_count(), 40_815);
            assert_eq!(emb.verified_root_count(), 40_815);
            assert_eq!(emb.stem_count(), 43_319);
            assert_eq!(emb.header().extra_attr_count, 401);
        }

        // Full CRC-32 + UTF-8 + bounds validation on embedded bytes.
        let full = CompiledLexicon::from_bytes(EMBEDDED_LEXICON_BYTES.as_bytes())
            .expect("full validation");
        assert!(full.base_id() >= 2);
        let full2 = CompiledLexicon::from_slice(EMBEDDED_LEXICON_BYTES.as_bytes())
            .expect("from_slice validation");
        assert_ne!(full.base_id(), full2.base_id());
    }

    #[test]
    fn embedded_kkl1_matches_legacy_sozluk_100_percent() {
        let lex = CompiledLexicon::embedded();
        let live = Sozluk::yukle();

        assert_eq!(lex.root_count(), live.kokler.len());
        assert_eq!(lex.verified_root_count(), live.derlem_ozel_araligi.start);
        assert_eq!(lex.stem_count(), live.govdeler.len());

        // Verified POS bitmasks parity on all 68,499 stems.
        let mut exp_masks: HashMap<&str, u32> = HashMap::new();
        for k in &live.kokler[..live.derlem_ozel_araligi.start] {
            *exp_masks.entry(k.kok.as_str()).or_insert(0) |= 1u32 << tur_no(k.tur);
        }
        for surface in live.govdeler.keys() {
            let exp = exp_masks.get(surface.as_str()).copied().unwrap_or(0);
            assert_eq!(
                lex.verified_pos_mask(surface),
                exp,
                "POS mask for {surface}"
            );
        }

        // Stem-base override parity on all (kok, tur) pairs.
        let mut live_unlu: Vec<Option<String>> = vec![None; live.kokler.len()];
        for (surface, gs) in &live.govdeler {
            for g in gs {
                if g.unlu_ister == Some(true) && !matches!(g.fiil, FiilGovde::DusmeDegisik) {
                    live_unlu[g.kok] = Some(surface.clone());
                }
            }
        }
        type StemBaseMap<'a> = BTreeMap<(&'a str, u8), (Option<&'a str>, Option<&'a str>)>;
        let mut exp_taban: StemBaseMap<'_> = BTreeMap::new();
        for (idx, k) in live.kokler.iter().enumerate() {
            if k.bilesik_kok.is_some() || live_unlu[idx].is_some() {
                exp_taban
                    .entry((k.kok.as_str(), tur_no(k.tur) as u8))
                    .or_insert((k.bilesik_kok.as_deref(), live_unlu[idx].as_deref()));
            }
        }
        for k in &live.kokler {
            let exp = exp_taban
                .get(&(k.kok.as_str(), tur_no(k.tur) as u8))
                .copied();
            assert_eq!(
                lex.stem_base_override(&k.kok, k.tur),
                exp,
                "stem_base for ({}, {:?})",
                k.kok,
                k.tur
            );
        }

        // Tokenizer abbreviations & collisions.
        assert_eq!(lex.lookup_abbreviation("Dr"), Some(false));
        assert_eq!(lex.lookup_abbreviation("Prof"), Some(false));
        assert_eq!(lex.lookup_abbreviation("vs"), Some(false));
        assert_eq!(lex.lookup_abbreviation("bul"), Some(true));
        assert_eq!(lex.lookup_abbreviation("öl"), Some(true));
        assert_eq!(lex.lookup_abbreviation("kim"), Some(true));
        assert_eq!(lex.lookup_abbreviation("kitap"), None);
        assert!(lex.is_abbreviation("Dr"));
        assert!(!lex.is_colliding_abbreviation("Dr"));
        assert!(lex.is_colliding_abbreviation("bul"));
        assert!(lex.has_lowercase_word("kitap"));
        assert!(!lex.has_lowercase_word("xyznotaword"));
    }

    #[test]
    fn kkl1_rejects_corruption_and_32bit_overflow_headers() {
        let base = EMBEDDED_LEXICON_BYTES.as_bytes();
        assert!(matches!(
            CompiledLexicon::from_slice(&base[..100]),
            Err(KokekError::TruncatedData { format: "KKL1", .. })
        ));

        let mut bad_magic = base.to_vec();
        bad_magic[0..4].copy_from_slice(b"NOPE");
        assert!(matches!(
            CompiledLexicon::from_vec(bad_magic),
            Err(KokekError::InvalidMagic { .. })
        ));

        let mut bad_crc = base.to_vec();
        bad_crc[500] ^= 0xAA;
        assert!(matches!(
            CompiledLexicon::from_vec(bad_crc),
            Err(KokekError::CorruptChecksum { format: "KKL1", .. })
        ));

        // Crafted 32-bit overflow count with recomputed CRC-32.
        let mut overflow = base.to_vec();
        overflow[32..36].copy_from_slice(&0x4000_0000u32.to_le_bytes());
        let crc = crc32_update(crc32_update(0, &overflow[0..16]), &overflow[20..]);
        overflow[16..20].copy_from_slice(&crc.to_le_bytes());
        assert!(matches!(
            CompiledLexicon::from_vec(overflow),
            Err(KokekError::InvalidLayout { format: "KKL1", .. })
        ));
    }

    #[test]
    fn kkl2_rejects_v1_and_corrupt_section16() {
        let base = EMBEDDED_LEXICON_BYTES.as_bytes();
        let recompute = |buf: &mut [u8]| {
            let crc = crc32_update(crc32_update(0, &buf[0..16]), &buf[20..]);
            buf[16..20].copy_from_slice(&crc.to_le_bytes());
        };

        // v1 header rejected with UnsupportedVersion.
        let mut v1 = base.to_vec();
        v1[4..6].copy_from_slice(&1u16.to_le_bytes());
        recompute(&mut v1);
        assert!(matches!(
            CompiledLexicon::from_vec(v1),
            Err(KokekError::UnsupportedVersion {
                format: "KKL1",
                found: 1,
                supported: 2,
            })
        ));

        let hdr = CompiledLexicon::embedded().header();
        let (s16_off, s16_len) = hdr.sections[SEC_EXTRA_ATTRS];
        assert!(s16_len >= 16);

        // Truncated Section 16 rejected with TruncatedData.
        let mut trunc_s16 = base[..s16_off as usize + 8].to_vec();
        recompute(&mut trunc_s16);
        assert!(matches!(
            CompiledLexicon::from_vec(trunc_s16),
            Err(KokekError::TruncatedData { format: "KKL1", .. })
        ));

        // Unsorted Section 16 rejected with InvalidLayout.
        let mut unsorted_s16 = base.to_vec();
        let s16 = s16_off as usize;
        let r0 = unsorted_s16[s16..s16 + 8].to_vec();
        let r1 = unsorted_s16[s16 + 8..s16 + 16].to_vec();
        unsorted_s16[s16..s16 + 8].copy_from_slice(&r1);
        unsorted_s16[s16 + 8..s16 + 16].copy_from_slice(&r0);
        recompute(&mut unsorted_s16);
        assert!(matches!(
            CompiledLexicon::from_vec(unsorted_s16),
            Err(KokekError::InvalidLayout { format: "KKL1", .. })
        ));

        // Unsorted Section 12 (`extra_pron`) rejected with InvalidLayout.
        let (s12_off, s12_len) = hdr.sections[SEC_EXTRA_PRON];
        let s12 = s12_off as usize;
        let last_off = s12 + (s12_len as usize) - 12;
        let mut unsorted_pron = base.to_vec();
        let p0 = unsorted_pron[s12..s12 + 12].to_vec();
        let pn = unsorted_pron[last_off..last_off + 12].to_vec();
        unsorted_pron[s12..s12 + 12].copy_from_slice(&pn);
        unsorted_pron[last_off..last_off + 12].copy_from_slice(&p0);
        recompute(&mut unsorted_pron);
        assert!(matches!(
            CompiledLexicon::from_vec(unsorted_pron),
            Err(KokekError::InvalidLayout { format: "KKL1", .. })
        ));
    }
}
