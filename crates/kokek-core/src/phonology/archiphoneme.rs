//! Archiphoneme template realization (`A`/`I`/`D`/`C`/`+`/`~`/`!`) and unified exact/ASCII matching.

use super::case::ascii_harf;
use super::harmony::{Baglam, kalin_mi, sert_mi, unlu_mu, yuvarlak_mi};
use super::inline_str::InlineStr24;

/// Forward boundary constraint imposed on the next emitted surface character (from stem
/// `unlu_ister` or suffix template `~` / `!` markers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NextCharConstraint {
    /// Next emitted character MUST be a Turkish vowel (and word cannot end here).
    RequiresVowel,
    /// Next emitted character MUST NOT be a Turkish vowel (word MAY end here).
    ForbidsVowel,
}

/// Realizes `kalip` forward from phonological context `b` into stack-allocated [`InlineStr24`],
/// returning `(surface, next_context, trailing_constraint)` with zero heap allocations.
#[inline]
pub(crate) fn realize_pattern(
    kalip: &str,
    b: Baglam,
) -> Option<(InlineStr24, Baglam, Option<NextCharConstraint>)> {
    if kalip.is_empty() {
        return Some((InlineStr24::EMPTY, b, None));
    }
    let mut out = InlineStr24::EMPTY;
    let b2 = harf_harf(kalip, b, |c| out.push(c))?;
    let constraint = if kalip.contains('!') {
        Some(NextCharConstraint::RequiresVowel)
    } else if kalip.contains('~') {
        Some(NextCharConstraint::ForbidsVowel)
    } else {
        None
    };
    Some((out, b2, constraint))
}

/// Ek kalıbını yüzeye döker.
///
/// Kalıp harfleri: `A` → a/e, `I` → ı/i/u/ü, `D` → d/t, `C` → c/ç.
/// `+` işaretinden sonraki harf koşulludur: ünlüyse yalnız ünsüzden sonra,
/// ünsüzse yalnız ünlüden sonra yazılır (`+yA` → masa-ya, ev-e; `+Im` → masa-m, ev-im).
/// Zemberek `SurfaceTransition` gibi, ekin ilk harfi `A`/`I` ise `+` olmasa da ünlüden sonra
/// düşer (kendi + `Im` → kendi-m).
pub fn dok(kalip: &str, b: Baglam) -> String {
    let mut cikti = String::new();
    harf_harf(kalip, b, |c| {
        cikti.push(c);
        true
    });
    cikti
}

/// Precomputed first-emitted-character class IDs (`0..20`) shared by CSR automaton edges
/// and the O(1) bitmask prefilter (`PrefilterMask`).
pub(crate) const CLS_EMPTY: u8 = 0;
pub(crate) const CLS_EMPTY_TAIL: u8 = 1;
pub(crate) const CLS_A: u8 = 2;
pub(crate) const CLS_I: u8 = 3;
pub(crate) const CLS_D: u8 = 4;
pub(crate) const CLS_C: u8 = 5;
pub(crate) const CLS_LIT_C: u8 = 6;
pub(crate) const CLS_LIT_D: u8 = 7;
pub(crate) const CLS_LIT_E: u8 = 8;
pub(crate) const CLS_LIT_I: u8 = 9;
pub(crate) const CLS_LIT_K: u8 = 10;
pub(crate) const CLS_LIT_L: u8 = 11;
pub(crate) const CLS_LIT_M: u8 = 12;
pub(crate) const CLS_LIT_N: u8 = 13;
pub(crate) const CLS_LIT_R: u8 = 14;
pub(crate) const CLS_LIT_S: u8 = 15;
pub(crate) const CLS_LIT_T: u8 = 16;
pub(crate) const CLS_LIT_U: u8 = 17;
pub(crate) const CLS_LIT_Y: u8 = 18;
pub(crate) const CLS_LIT_Z: u8 = 19;

const LIT_ALPHA_TO_BIT: [u32; 26] = {
    let mut t = [0u32; 26];
    t[(b'c' - b'a') as usize] = 1u32 << CLS_LIT_C;
    t[(b'd' - b'a') as usize] = 1u32 << CLS_LIT_D;
    t[(b'e' - b'a') as usize] = 1u32 << CLS_LIT_E;
    t[(b'i' - b'a') as usize] = 1u32 << CLS_LIT_I;
    t[(b'k' - b'a') as usize] = 1u32 << CLS_LIT_K;
    t[(b'l' - b'a') as usize] = 1u32 << CLS_LIT_L;
    t[(b'm' - b'a') as usize] = 1u32 << CLS_LIT_M;
    t[(b'n' - b'a') as usize] = 1u32 << CLS_LIT_N;
    t[(b'r' - b'a') as usize] = 1u32 << CLS_LIT_R;
    t[(b's' - b'a') as usize] = 1u32 << CLS_LIT_S;
    t[(b't' - b'a') as usize] = 1u32 << CLS_LIT_T;
    t[(b'u' - b'a') as usize] = 1u32 << CLS_LIT_U;
    t[(b'y' - b'a') as usize] = 1u32 << CLS_LIT_Y;
    t[(b'z' - b'a') as usize] = 1u32 << CLS_LIT_Z;
    t
};

#[inline(always)]
const fn lit_byte_bit(b: u8) -> u32 {
    let idx = b.wrapping_sub(b'a') as usize;
    if idx < 26 { LIT_ALPHA_TO_BIT[idx] } else { 0 }
}

/// Computes the exact first-emitted-character class (`0..20`) for a static archiphoneme pattern
/// given whether the preceding surface ended in a vowel and whether the edge requires a tail.
pub(crate) const fn pattern_first_class(kalip: &str, after_vowel: bool, requires_tail: bool) -> u8 {
    let bytes = kalip.as_bytes();
    let mut i = 0usize;
    let mut kosullu = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'+' {
            kosullu = true;
            i += 1;
            continue;
        }
        if b == b'~' || b == b'!' {
            i += 1;
            continue;
        }
        if i == 0 && (b == b'A' || b == b'I') {
            kosullu = true;
        }
        let is_v = matches!(b, b'A' | b'I' | b'a' | b'e' | b'i' | b'o' | b'u');
        if kosullu {
            kosullu = false;
            if is_v == after_vowel {
                i += 1;
                continue;
            }
        }
        return match b {
            b'A' => CLS_A,
            b'I' => CLS_I,
            b'D' => CLS_D,
            b'C' => CLS_C,
            b'c' => CLS_LIT_C,
            b'd' => CLS_LIT_D,
            b'e' => CLS_LIT_E,
            b'i' => CLS_LIT_I,
            b'k' => CLS_LIT_K,
            b'l' => CLS_LIT_L,
            b'm' => CLS_LIT_M,
            b'n' => CLS_LIT_N,
            b'r' => CLS_LIT_R,
            b's' => CLS_LIT_S,
            b't' => CLS_LIT_T,
            b'u' => CLS_LIT_U,
            b'y' => CLS_LIT_Y,
            b'z' => CLS_LIT_Z,
            _ => panic!("unmapped first pattern byte"),
        };
    }
    if requires_tail {
        CLS_EMPTY_TAIL
    } else {
        CLS_EMPTY
    }
}

/// Computes a tight lower bound (in UTF-8 bytes, capped at 15) on the surface realization length
/// of a static archiphoneme pattern, valid for both exact and ASCII-flexible matching.
pub(crate) const fn pattern_min_bytes(kalip: &str, after_vowel: bool) -> u8 {
    let bytes = kalip.as_bytes();
    let mut i = 0usize;
    let mut kosullu = false;
    let mut son_unlu = after_vowel;
    let mut min_len = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'+' {
            kosullu = true;
            i += 1;
            continue;
        }
        if b == b'~' || b == b'!' {
            i += 1;
            continue;
        }
        if i == 0 && (b == b'A' || b == b'I') {
            kosullu = true;
        }
        let is_v = if b < 0x80 {
            i += 1;
            matches!(b, b'A' | b'I' | b'a' | b'e' | b'i' | b'o' | b'u')
        } else {
            // 2-byte Turkish UTF-8 char in PATTERNS (ç, ğ, ö, ş, ü): 1 byte in ASCII mode, 2 in exact.
            let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
            let v = b == 0xC3 && matches!(b1, 0xB6 | 0xBC); // ö, ü
            i += 2;
            v
        };
        if kosullu {
            kosullu = false;
            if is_v == son_unlu {
                continue;
            }
        }
        min_len += 1;
        son_unlu = is_v;
    }
    if min_len > 15 { 15 } else { min_len as u8 }
}

/// Compact O(1) bitmask prefilter for CSR DFS loops (`allowed` covers all 20 first-char classes,
/// `after_vowel_idx` selects `[cls_cons, cls_vowel]`).
#[derive(Clone, Copy)]
pub(crate) struct PrefilterMask {
    pub(crate) allowed: u32,
    pub(crate) after_vowel_idx: usize,
}

impl PrefilterMask {
    #[inline(always)]
    pub(crate) fn exact(b: Baglam, kalan: &str) -> Self {
        let after_vowel_idx = usize::from(unlu_mu(b.son));
        let tb = kalan.as_bytes();
        if tb.is_empty() {
            return Self {
                allowed: 1u32 << CLS_EMPTY,
                after_vowel_idx,
            };
        }
        let k0 = tb[0];
        let mut allowed = (1u32 << CLS_EMPTY) | (1u32 << CLS_EMPTY_TAIL) | lit_byte_bit(k0);
        let kalin = kalin_mi(b.unlu);
        let exp_a = if kalin { b'a' } else { b'e' };
        if k0 == exp_a {
            allowed |= 1u32 << CLS_A;
        }
        let i_ok = match (kalin, yuvarlak_mi(b.unlu)) {
            (true, false) => k0 == 0xC4 && tb.get(1) == Some(&0xB1),
            (false, false) => k0 == b'i',
            (true, true) => k0 == b'u',
            (false, true) => k0 == 0xC3 && tb.get(1) == Some(&0xBC),
        };
        if i_ok {
            allowed |= 1u32 << CLS_I;
        }
        let sert = sert_mi(b.son);
        let exp_d = if sert { b't' } else { b'd' };
        if k0 == exp_d {
            allowed |= 1u32 << CLS_D;
        }
        let c_ok = if sert {
            k0 == 0xC3 && tb.get(1) == Some(&0xA7)
        } else {
            k0 == b'c'
        };
        if c_ok {
            allowed |= 1u32 << CLS_C;
        }
        Self {
            allowed,
            after_vowel_idx,
        }
    }

    #[inline(always)]
    pub(crate) fn ascii(b: Baglam, kalan: &str) -> Self {
        let after_vowel_idx = usize::from(unlu_mu(b.son));
        let Some(c0) = kalan.chars().next() else {
            return Self {
                allowed: 1u32 << CLS_EMPTY,
                after_vowel_idx,
            };
        };
        let mut allowed = (1u32 << CLS_EMPTY) | (1u32 << CLS_EMPTY_TAIL);
        let folded = ascii_harf(c0);
        if folded.is_ascii() {
            let b0 = folded as u8;
            allowed |= lit_byte_bit(b0);
            let exp_a = if kalin_mi(b.unlu) { b'a' } else { b'e' };
            if b0 == exp_a {
                allowed |= 1u32 << CLS_A;
            }
            let exp_i = if yuvarlak_mi(b.unlu) { b'u' } else { b'i' };
            if b0 == exp_i {
                allowed |= 1u32 << CLS_I;
            }
            let exp_d = if sert_mi(b.son) { b't' } else { b'd' };
            if b0 == exp_d {
                allowed |= 1u32 << CLS_D;
            }
            if b0 == b'c' {
                allowed |= 1u32 << CLS_C;
            }
        }
        Self {
            allowed,
            after_vowel_idx,
        }
    }
}

/// Birleştirilmiş ilk-bayt ön elemesi (`ASCII = false` tam eşleşme, `ASCII = true` ASCII-esnek).
/// Yanlış `true` zararsız (tam eşleştirme karar verir), `false` kesin.
#[derive(Clone, Copy)]
pub struct Prefilter<const ASCII: bool> {
    k0: Option<u8>,
    /// Ünsüzden sonra ilk `A` / `I` yazılır: beklenen ilk bayt.
    a: Option<u8>,
    i: Option<u8>,
}

impl<const ASCII: bool> Prefilter<ASCII> {
    #[inline]
    pub fn new(b: Baglam, kalan: &str) -> Self {
        let (a, i) = if unlu_mu(b.son) {
            (None, None)
        } else {
            let a = Some(if kalin_mi(b.unlu) { b'a' } else { b'e' });
            let i = if ASCII {
                Some(if yuvarlak_mi(b.unlu) { b'u' } else { b'i' })
            } else {
                // ı, ü iki baytlı: ilk baytları 0xC4 / 0xC3.
                Some(match (kalin_mi(b.unlu), yuvarlak_mi(b.unlu)) {
                    (true, false) => 0xC4,
                    (false, false) => b'i',
                    (true, true) => b'u',
                    (false, true) => 0xC3,
                })
            };
            (a, i)
        };
        let k0 = if ASCII {
            kalan
                .chars()
                .next()
                .map(ascii_harf)
                .and_then(|c| u8::try_from(u32::from(c)).ok())
        } else {
            kalan.as_bytes().first().copied()
        };
        Self { k0, a, i }
    }

    #[inline(always)]
    pub fn olabilir(self, kalip: &str) -> bool {
        let Some(&ilk) = kalip.as_bytes().first() else {
            return true;
        };
        match ilk {
            // Düz ünsüz koşulsuz yazılır.
            b'b'..=b'd' | b'f'..=b'h' | b'j'..=b'n' | b'p'..=b't' | b'v'..=b'z' => {
                self.k0 == Some(ilk)
            }
            b'D' => matches!(self.k0, Some(b'd' | b't')),
            b'C' if ASCII => self.k0 == Some(b'c'),
            b'A' => self.a.is_none() || self.k0 == self.a,
            b'I' => self.i.is_none() || self.k0 == self.i,
            _ => true,
        }
    }
}

/// Tam eşleştirme ön elemesi (`Prefilter<false>`).
pub type OnEleme = Prefilter<false>;

/// ASCII-esnek arama için adım başına hızlı ilk-bayt ön elemesi (`Prefilter<true>`).
pub type OnElemeAscii = Prefilter<true>;

/// ASCII-esnek ek eşleştirmesinin yığın üstü sonucu (arama sırasında öbek ayırmaz).
#[derive(Clone, Copy)]
pub struct AsciiEslesme {
    pub bayt: usize,
    pub baglam: Baglam,
    pub yuzey: [u8; 24],
    pub yuzey_uz: u8,
}

#[inline]
fn eslestir_gen<F>(kalip: &str, b: Baglam, kalan: &str, mut esles: F) -> Option<(usize, Baglam)>
where
    F: FnMut(char, char) -> bool,
{
    let mut harfler = kalan.chars();
    let mut bayt = 0usize;
    let mut son_kisit: u8 = 0;
    let son = harf_harf_kisit(kalip, b, &mut son_kisit, |c| {
        let Some(kh) = harfler.next() else {
            return false;
        };
        if !esles(kh, c) {
            return false;
        }
        bayt += kh.len_utf8();
        true
    })?;
    if son_kisit != 0 {
        // Zemberek `~k` / `!ğ`: son harfin biçimi ardından gelene bağlı (okuyacak-tı, okuyacağ-ım).
        let sonraki_unlu = kalan
            .get(bayt..)
            .and_then(|s| s.chars().next())
            .map(unlu_mu);
        if (son_kisit & 1) != 0 && sonraki_unlu == Some(true) {
            return None;
        }
        if (son_kisit & 2) != 0 && sonraki_unlu != Some(true) {
            return None;
        }
    }
    Some((bayt, son))
}

/// Kalıbı dökerken `kalan`ın başıyla doğrudan UTF-8 bayt düzeyinde karşılaştırır, dize ayırmaz.
/// Eşleşirse tüketilen bayt sayısını ve ekten sonraki bağlamı verir (0 bayt: yüzeysiz ek).
#[inline]
pub fn eslestir(kalip: &str, mut b: Baglam, kalan: &str) -> Option<(usize, Baglam)> {
    let kb = kalip.as_bytes();
    let tb = kalan.as_bytes();
    let mut ki = 0usize;
    let mut ti = 0usize;
    let mut kosullu = false;
    let mut son_kisit: u8 = 0;
    let mut son_unlu = unlu_mu(b.son);

    while ki < kb.len() {
        let byte = kb[ki];
        if byte == b'+' {
            kosullu = true;
            ki += 1;
            continue;
        }
        if byte == b'~' {
            son_kisit |= 1;
            ki += 1;
            continue;
        }
        if byte == b'!' {
            son_kisit |= 2;
            ki += 1;
            continue;
        }
        if ki == 0 && (byte == b'A' || byte == b'I') {
            kosullu = true;
        }
        if byte < 0x80 {
            ki += 1;
            match byte {
                b'A' => {
                    if kosullu {
                        kosullu = false;
                        if son_unlu {
                            continue;
                        }
                    }
                    let exp = if kalin_mi(b.unlu) { b'a' } else { b'e' };
                    if tb.get(ti) != Some(&exp) {
                        return None;
                    }
                    ti += 1;
                    let c = exp as char;
                    b.son = c;
                    b.unlu = c;
                    son_unlu = true;
                }
                b'I' => {
                    if kosullu {
                        kosullu = false;
                        if son_unlu {
                            continue;
                        }
                    }
                    let c = match (kalin_mi(b.unlu), yuvarlak_mi(b.unlu)) {
                        (true, false) => {
                            if tb.get(ti..ti + 2) != Some(&[0xC4, 0xB1]) {
                                return None;
                            }
                            ti += 2;
                            'ı'
                        }
                        (false, false) => {
                            if tb.get(ti) != Some(&b'i') {
                                return None;
                            }
                            ti += 1;
                            'i'
                        }
                        (true, true) => {
                            if tb.get(ti) != Some(&b'u') {
                                return None;
                            }
                            ti += 1;
                            'u'
                        }
                        (false, true) => {
                            if tb.get(ti..ti + 2) != Some(&[0xC3, 0xBC]) {
                                return None;
                            }
                            ti += 2;
                            'ü'
                        }
                    };
                    b.son = c;
                    b.unlu = c;
                    son_unlu = true;
                }
                b'D' => {
                    if kosullu {
                        kosullu = false;
                        if !son_unlu {
                            continue;
                        }
                    }
                    let exp = if sert_mi(b.son) { b't' } else { b'd' };
                    if tb.get(ti) != Some(&exp) {
                        return None;
                    }
                    ti += 1;
                    b.son = exp as char;
                    son_unlu = false;
                }
                b'C' => {
                    if kosullu {
                        kosullu = false;
                        if !son_unlu {
                            continue;
                        }
                    }
                    if sert_mi(b.son) {
                        if tb.get(ti..ti + 2) != Some(&[0xC3, 0xA7]) {
                            return None;
                        }
                        ti += 2;
                        b.son = 'ç';
                    } else {
                        if tb.get(ti) != Some(&b'c') {
                            return None;
                        }
                        ti += 1;
                        b.son = 'c';
                    }
                    son_unlu = false;
                }
                _ => {
                    let is_v = matches!(byte, b'a' | b'e' | b'i' | b'o' | b'u');
                    if kosullu {
                        kosullu = false;
                        if is_v == son_unlu {
                            continue;
                        }
                    }
                    if tb.get(ti) != Some(&byte) {
                        return None;
                    }
                    ti += 1;
                    let c = byte as char;
                    b.son = c;
                    if is_v {
                        b.unlu = c;
                    }
                    son_unlu = is_v;
                }
            }
        } else {
            let c = kalip.get(ki..)?.chars().next()?;
            let clen = c.len_utf8();
            let cbytes = kb.get(ki..ki + clen)?;
            ki += clen;
            let is_v = unlu_mu(c);
            if kosullu {
                kosullu = false;
                if is_v == son_unlu {
                    continue;
                }
            }
            if tb.get(ti..ti + clen) != Some(cbytes) {
                return None;
            }
            ti += clen;
            b.son = c;
            if is_v {
                b.unlu = c;
            }
            son_unlu = is_v;
        }
    }

    if son_kisit != 0 {
        let sonraki_unlu = kalan.get(ti..).and_then(|s| s.chars().next()).map(unlu_mu);
        if (son_kisit & 1) != 0 && sonraki_unlu == Some(true) {
            return None;
        }
        if (son_kisit & 2) != 0 && sonraki_unlu != Some(true) {
            return None;
        }
    }
    Some((ti, b))
}

/// Ek kalıbını gerçek Türkçe bağlamla yüzeye dökerken ASCII-esnek `kalan` dilimiyle eşleştirir;
/// gerçek Türkçe yüzeyi yığın-üstü [`InlineStr24`] içinde döndürür (öbek ayırmaz, paniklemez).
#[inline]
pub(crate) fn eslestir_ascii_inline(
    kalip: &str,
    b: Baglam,
    kalan: &str,
) -> Option<(usize, Baglam, InlineStr24)> {
    let mut yuzey = InlineStr24::EMPTY;
    let (bayt, baglam) = eslestir_gen(kalip, b, kalan, |kh, c| {
        if !(kh == c || (kh.is_ascii() && kh == ascii_harf(c))) {
            return false;
        }
        yuzey.push(c)
    })?;
    Some((bayt, baglam, yuzey))
}

/// Ek kalıbını gerçek Türkçe bağlamla yüzeye dökerken ASCII-esnek `kalan` dilimiyle eşleştirir.
#[inline]
pub fn eslestir_ascii(kalip: &str, b: Baglam, kalan: &str) -> Option<AsciiEslesme> {
    let (bayt, baglam, inline) = eslestir_ascii_inline(kalip, b, kalan)?;
    let (yuzey, yuzey_uz) = inline.into_raw();
    Some(AsciiEslesme {
        bayt,
        baglam,
        yuzey,
        yuzey_uz,
    })
}

/// Kalıbın her yüzey harfini `yaz`a verir; `yaz` `false` dönerse durur ve `None` verir.
#[inline]
fn harf_harf(kalip: &str, b: Baglam, yaz: impl FnMut(char) -> bool) -> Option<Baglam> {
    let mut _kisit = 0u8;
    harf_harf_kisit(kalip, b, &mut _kisit, yaz)
}

fn harf_harf_kisit(
    kalip: &str,
    mut b: Baglam,
    son_kisit: &mut u8,
    mut yaz: impl FnMut(char) -> bool,
) -> Option<Baglam> {
    let mut kosullu = false;
    let mut son_unlu = unlu_mu(b.son);
    for (i, k) in kalip.chars().enumerate() {
        if k == '+' {
            kosullu = true;
            continue;
        }
        if k == '~' {
            *son_kisit |= 1;
            continue;
        }
        if k == '!' {
            *son_kisit |= 2;
            continue;
        }
        if i == 0 && matches!(k, 'A' | 'I') {
            kosullu = true;
        }
        let c = match k {
            'A' => {
                if kalin_mi(b.unlu) {
                    'a'
                } else {
                    'e'
                }
            }
            'I' => match (kalin_mi(b.unlu), yuvarlak_mi(b.unlu)) {
                (true, false) => 'ı',
                (false, false) => 'i',
                (true, true) => 'u',
                (false, true) => 'ü',
            },
            'D' => {
                if sert_mi(b.son) {
                    't'
                } else {
                    'd'
                }
            }
            'C' => {
                if sert_mi(b.son) {
                    'ç'
                } else {
                    'c'
                }
            }
            c => c,
        };
        let c_unlu = unlu_mu(c);
        if kosullu {
            kosullu = false;
            if c_unlu == son_unlu {
                continue;
            }
        }
        if !yaz(c) {
            return None;
        }
        b.son = c;
        if c_unlu {
            b.unlu = c;
        }
        son_unlu = c_unlu;
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(kok: &str, kalip: &str) -> String {
        dok(kalip, Baglam::kokten(kok, false).unwrap())
    }

    #[test]
    fn unlu_uyumu_ve_benzesme() {
        assert_eq!(d("kitap", "lAr"), "lar");
        assert_eq!(d("ev", "lAr"), "ler");
        assert_eq!(d("göz", "+Im"), "üm");
        assert_eq!(d("masa", "+Im"), "m");
        assert_eq!(d("masa", "+yA"), "ya");
        assert_eq!(d("ev", "+yA"), "e");
        assert_eq!(d("kitap", "DAn"), "tan");
        assert_eq!(d("okul", "DAn"), "dan");
        assert_eq!(d("masa", "+nIn"), "nın");
        assert_eq!(d("gül", "+nIn"), "ün");
    }

    #[test]
    fn ters_uyum() {
        assert_eq!(dok("lAr", Baglam::kokten("saat", true).unwrap()), "ler");
    }

    #[test]
    fn prefilter_handles_empty_pattern_safely() {
        let b = Baglam::kokten("kitap", false).unwrap();
        assert!(OnEleme::new(b, "lar").olabilir(""));
        assert!(OnElemeAscii::new(b, "lar").olabilir(""));
    }
}
