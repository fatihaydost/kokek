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
    let son = harf_harf(kalip, b, |c| {
        let Some(kh) = harfler.next() else {
            return false;
        };
        if !esles(kh, c) {
            return false;
        }
        bayt += kh.len_utf8();
        true
    })?;
    // Zemberek `~k` / `!ğ`: son harfin biçimi ardından gelene bağlı (okuyacak-tı, okuyacağ-ım).
    let sonraki_unlu = kalan
        .get(bayt..)
        .and_then(|s| s.chars().next())
        .map(unlu_mu);
    if kalip.contains('~') && sonraki_unlu == Some(true) {
        return None;
    }
    if kalip.contains('!') && sonraki_unlu != Some(true) {
        return None;
    }
    Some((bayt, son))
}

/// Kalıbı dökerken `kalan`ın başıyla karşılaştırır, dize ayırmaz. Eşleşirse tüketilen bayt
/// sayısını ve ekten sonraki bağlamı verir (0 bayt: yüzeysiz ek).
#[inline]
pub fn eslestir(kalip: &str, b: Baglam, kalan: &str) -> Option<(usize, Baglam)> {
    eslestir_gen(kalip, b, kalan, |kh, c| kh == c)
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
fn harf_harf(kalip: &str, mut b: Baglam, mut yaz: impl FnMut(char) -> bool) -> Option<Baglam> {
    let mut kosullu = false;
    for (i, k) in kalip.chars().enumerate() {
        if k == '+' {
            kosullu = true;
            continue;
        }
        if k == '~' || k == '!' {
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
        if kosullu {
            kosullu = false;
            if unlu_mu(c) == unlu_mu(b.son) {
                continue;
            }
        }
        if !yaz(c) {
            return None;
        }
        b.son = c;
        if unlu_mu(c) {
            b.unlu = c;
        }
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
