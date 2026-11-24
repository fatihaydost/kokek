//! Zero-copy Turkish rule-based tokenizer and sentence splitter.
//!
//! Splits raw text into [`Span`] slices (`text`, byte `start`/`end`, [`SpanKind`]) backed by
//! compiled `KKL1` abbreviation tables (see `NOTICE`).

use std::cell::RefCell;

use crate::lexicon::CompiledLexicon;
use crate::phonology::kesme_mi;
pub use crate::types::{Span, SpanKind};

/// Turkish compatibility alias for [`SpanKind`].
pub type ParcaTuru = SpanKind;
/// Turkish compatibility alias for [`Span`].
pub type Parca<'a> = Span<'a>;

/// Artan UTF-8 bayt konumlarını tek geçişte karakter konumuna çeviren hafif imleç (`O(1)` ek bellek).
/// Python ve WebAssembly bağlayıcıları arasında ortak kullanılır.
#[derive(Clone, Copy, Debug)]
pub struct ByteCharCursor<'a> {
    text: &'a str,
    byte: usize,
    char_idx: usize,
}

impl<'a> ByteCharCursor<'a> {
    #[inline]
    pub const fn new(text: &'a str) -> Self {
        Self {
            text,
            byte: 0,
            char_idx: 0,
        }
    }

    #[inline]
    pub fn byte_to_char(&mut self, target_byte: usize) -> usize {
        let clamped = target_byte.min(self.text.len());
        if clamped < self.byte {
            self.byte = 0;
            self.char_idx = 0;
        }
        if clamped > self.byte {
            if let Some(slice) = self.text.get(self.byte..clamped) {
                self.char_idx += slice.chars().count();
                self.byte = clamped;
            } else {
                // Fallback if `clamped` falls mid-UTF-8 code point: never panics.
                self.char_idx = self
                    .text
                    .char_indices()
                    .take_while(|&(i, _)| i < clamped)
                    .count();
                self.byte = self
                    .text
                    .char_indices()
                    .find(|&(i, _)| i >= clamped)
                    .map_or(self.text.len(), |(i, _)| i);
            }
        }
        self.char_idx
    }
}

#[inline]
fn kisaltma_mi(k: &str) -> bool {
    CompiledLexicon::embedded().is_abbreviation(k)
}

#[inline]
fn cakisan_kisaltma_mi(k: &str) -> bool {
    CompiledLexicon::embedded().is_colliding_abbreviation(k)
}

#[inline(always)]
fn tr_is_alphabetic(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphabetic()
    } else {
        matches!(
            c,
            'ç' | 'Ç'
                | 'ğ'
                | 'Ğ'
                | 'ı'
                | 'İ'
                | 'ö'
                | 'Ö'
                | 'ş'
                | 'Ş'
                | 'ü'
                | 'Ü'
                | 'â'
                | 'Â'
                | 'î'
                | 'Î'
                | 'û'
                | 'Û'
        ) || c.is_alphabetic()
    }
}

#[inline(always)]
fn tr_is_alphanumeric(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric()
    } else {
        matches!(
            c,
            'ç' | 'Ç'
                | 'ğ'
                | 'Ğ'
                | 'ı'
                | 'İ'
                | 'ö'
                | 'Ö'
                | 'ş'
                | 'Ş'
                | 'ü'
                | 'Ü'
                | 'â'
                | 'Â'
                | 'î'
                | 'Î'
                | 'û'
                | 'Û'
        ) || c.is_alphanumeric()
    }
}

#[inline(always)]
fn tr_is_uppercase(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_uppercase()
    } else {
        matches!(c, 'Ç' | 'Ğ' | 'İ' | 'Ö' | 'Ş' | 'Ü' | 'Â' | 'Î' | 'Û')
            || (!matches!(c, 'ç' | 'ğ' | 'ı' | 'ö' | 'ş' | 'ü' | 'â' | 'î' | 'û')
                && c.is_uppercase())
    }
}

#[inline(always)]
fn tr_is_lowercase(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_lowercase()
    } else {
        matches!(c, 'ç' | 'ğ' | 'ı' | 'ö' | 'ş' | 'ü' | 'â' | 'î' | 'û')
            || (!matches!(c, 'Ç' | 'Ğ' | 'İ' | 'Ö' | 'Ş' | 'Ü' | 'Â' | 'Î' | 'Û')
                && c.is_lowercase())
    }
}

#[inline(always)]
fn tr_is_whitespace(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_whitespace()
    } else {
        c.is_whitespace()
    }
}

/// `A.B.D`, `T.C`, `A.Ş`, `U.S` biçimindeki tek büyük harfli noktalı kısaltma gövdesi mi.
fn nokta_dizisi_mi(s: &str) -> bool {
    s.contains('.')
        && s.split('.')
            .all(|p| p.chars().count() == 1 && p.chars().all(tr_is_uppercase))
}

/// `i`'de başlayan boşluksuz öbek URL/e-posta ise bitiş konumu.
fn adres_sonu(metin: &str, i: usize) -> Option<usize> {
    let kalan = &metin[i..];
    let bytes = kalan.as_bytes();
    let b0 = *bytes.first()?;
    let obek_len = bytes
        .iter()
        .position(|&b| b.is_ascii_whitespace() || b >= 0x80)
        .map_or(kalan.len(), |pos| {
            if bytes[pos].is_ascii_whitespace() {
                pos
            } else {
                kalan.find(char::is_whitespace).unwrap_or(kalan.len())
            }
        });
    let obek = &kalan[..obek_len];
    let maybe_url = matches!(b0, b'h' | b'H' | b'w' | b'W') && obek.len() >= 4;
    let has_at = obek.as_bytes().contains(&b'@');
    if !maybe_url && !has_at {
        return None;
    }
    let temiz = obek.trim_end_matches(|c: char| ".,;:!?)\"'”’»]".contains(c));
    let tb = temiz.as_bytes();
    let url = maybe_url
        && (tb.len() >= 7 && tb[..7].eq_ignore_ascii_case(b"http://")
            || tb.len() >= 8 && tb[..8].eq_ignore_ascii_case(b"https://")
            || tb.len() >= 4 && tb[..4].eq_ignore_ascii_case(b"www."));
    let eposta = has_at
        && temiz.split_once('@').is_some_and(|(a, b)| {
            !a.is_empty()
                && a.chars()
                    .all(|c| tr_is_alphanumeric(c) || matches!(c, '.' | '_' | '-' | '+'))
                && b.contains('.')
        });
    (url || eposta).then_some(i + temiz.len())
}

thread_local! {
    static TOK_CHARS: RefCell<Vec<(usize, char)>> = const { RefCell::new(Vec::new()) };
}

#[inline]
fn fill_chars_fast(text: &str, out: &mut Vec<(usize, char)>) {
    out.clear();
    let bytes = text.as_bytes();
    out.reserve(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            out.push((i, b as char));
            i += 1;
        } else if let Some(ch) = text[i..].chars().next() {
            out.push((i, ch));
            i += ch.len_utf8();
        } else {
            break;
        }
    }
}

/// Tokenizes `text` into zero-copy [`Span`] slices with UTF-8 byte offsets.
pub fn tokenize(text: &str) -> Vec<Span<'_>> {
    TOK_CHARS.with(|cell| {
        if let Ok(mut buf) = cell.try_borrow_mut() {
            fill_chars_fast(text, &mut buf);
            tokenize_with_chars(text, &buf)
        } else {
            let mut local = Vec::new();
            fill_chars_fast(text, &mut local);
            tokenize_with_chars(text, &local)
        }
    })
}

fn tokenize_with_chars<'a>(text: &'a str, harfler: &[(usize, char)]) -> Vec<Span<'a>> {
    let harf = |j: usize| harfler.get(j).map(|x| x.1);
    let konum = |j: usize| harfler.get(j).map_or(text.len(), |x| x.0);
    let mut v = Vec::with_capacity(text.len() / 5 + 4);
    let mut j = 0;
    while j < harfler.len() {
        let (i, c) = harfler[j];
        if tr_is_whitespace(c) {
            j += 1;
            continue;
        }
        let mut ekle = |son_j: usize, kind| {
            let end = konum(son_j);
            v.push(Span {
                text: &text[i..end],
                start: i,
                end,
                kind,
            });
        };
        let alnum = tr_is_alphanumeric(c);
        if let Some(son) = alnum.then(|| adres_sonu(text, i)).flatten() {
            let k = harfler.partition_point(|x| x.0 < son);
            ekle(k, SpanKind::Address);
            j = k;
            continue;
        }
        if matches!(c, '#' | '@') && harf(j + 1).is_some_and(tr_is_alphanumeric) {
            let mut k = j + 1;
            while harf(k).is_some_and(|c| tr_is_alphanumeric(c) || c == '_') {
                k += 1;
            }
            ekle(k, SpanKind::Address);
            j = k;
            continue;
        }
        if alnum {
            let mut k = j + 1;
            loop {
                let (Some(a), Some(b)) = (harf(k), harf(k + 1)) else {
                    if harf(k).is_some_and(tr_is_alphanumeric) {
                        k += 1;
                        continue;
                    }
                    break;
                };
                let onceki = harfler[k - 1].1;
                let birlesir = tr_is_alphanumeric(a)
                    || (kesme_mi(a) && tr_is_alphanumeric(b))
                    // Sayı içi ayraç: 3,5 · 1.000 · 10:30 · 1/2 · 1990-1995
                    || (matches!(a, '.' | ',' | ':' | '/' | '-') && onceki.is_ascii_digit() && b.is_ascii_digit())
                    // Kesmeli sıra sayısı: 5.'si · 1.'lik · 2.’ye
                    || (a == '.'
                        && harfler[j..k].iter().all(|x| x.1.is_ascii_digit())
                        && kesme_mi(b)
                        && harf(k + 2).is_some_and(tr_is_alphanumeric))
                    // Çok noktalı büyük harf kısaltması: A.B.D. · T.C. · A.Ş. · U.S.
                    || (a == '.'
                        && tr_is_uppercase(onceki)
                        && tr_is_uppercase(b)
                        && (k == j + 1 || harf(k - 2) == Some('.')))
                    // Noktalı kısaltma + kesmeli ek: Co.'nun · Corp.'un · Prof.'un · A.B.D.'de
                    || (a == '.'
                        && kesme_mi(b)
                        && harf(k + 2).is_some_and(tr_is_alphabetic)
                        && {
                            let on = &text[i..konum(k)];
                            kisaltma_mi(on)
                                || nokta_dizisi_mi(on)
                                || (k == j + 1 && tr_is_uppercase(c))
                        })
                    // Prudential-Bache, e-posta, P&G
                    || (a == '-' && tr_is_alphabetic(onceki) && tr_is_alphabetic(b))
                    || (a == '&' && tr_is_uppercase(onceki) && tr_is_uppercase(b));
                if !birlesir {
                    break;
                }
                k += 1;
            }
            let govde = &text[i..konum(k)];
            let sayi = govde.as_bytes().first().is_some_and(u8::is_ascii_digit);
            let mut kind = if sayi {
                SpanKind::Number
            } else {
                SpanKind::Word
            };
            if harf(k) == Some('.') {
                let mut s = k + 1;
                while harf(s).is_some_and(tr_is_whitespace) {
                    s += 1;
                }
                let sonraki = harf(s);
                let tek_buyuk = k - j == 1 && tr_is_uppercase(c);
                // Sıra sayısı: "5. madde", "1. Dünya Savaşı"; cümle sonundaki 4+ haneli yıl noktayı almaz.
                let hane = govde.len();
                let sira = sayi
                    && govde.bytes().all(|b| b.is_ascii_digit())
                    && (sonraki.is_some_and(tr_is_lowercase)
                        || (hane <= 3 && s > k + 1 && sonraki.is_some_and(tr_is_uppercase)));
                // Küçük harfli kelime/emir fiili cümle sonunda kısaltma sanılmasın ("Onu bul. Sonra ara.").
                let cumle_sonu_cakisma = tr_is_lowercase(c)
                    && cakisan_kisaltma_mi(govde)
                    && (sonraki.is_none() || (s > k + 1 && sonraki.is_some_and(tr_is_uppercase)));
                let gecerli_kisaltma = kisaltma_mi(govde) && !cumle_sonu_cakisma;
                if gecerli_kisaltma || tek_buyuk || nokta_dizisi_mi(govde) || sira {
                    k += 1;
                    if !sira {
                        kind = SpanKind::Word;
                    }
                }
            }
            ekle(k, kind);
            j = k;
            continue;
        }
        // Noktalama: üç nokta tek parça, gerisi tek karakter.
        let mut k = j + 1;
        if c == '.' {
            while harf(k) == Some('.') {
                k += 1;
            }
        }
        ekle(k, SpanKind::Punctuation);
        j = k;
    }
    v
}

/// Turkish compatibility alias for [`tokenize`].
#[inline]
pub fn parcalar(metin: &str) -> Vec<Span<'_>> {
    tokenize(metin)
}

fn cumle_sinirlari(p: &[Span<'_>], mut ekle: impl FnMut(usize, usize)) {
    let mut bas_i: Option<usize> = None;
    let kapanis = |t: &str| matches!(t, "\"" | "'" | "”" | "’" | "»" | ")" | "]");
    let mut i = 0;
    while i < p.len() {
        let b = *bas_i.get_or_insert(i);
        let bitis = p[i].kind == SpanKind::Punctuation
            && (p[i].text.starts_with('.') || matches!(p[i].text, "!" | "?" | "…"));
        if bitis {
            let mut k = i + 1;
            // Bitişik kapanış tırnağı ve ek noktalama cümleye dahil (`?"`); boşluklu tırnak yeni cümle.
            while k < p.len()
                && p[k].start == p[k - 1].end
                && (kapanis(p[k].text)
                    || matches!(p[k].text, "!" | "?" | "…")
                    || p[k].text.starts_with('.'))
            {
                k += 1;
            }
            // Sonraki parça küçük harfle başlıyorsa cümle sürer.
            let surer = p
                .get(k)
                .is_some_and(|x| x.text.chars().next().is_some_and(char::is_lowercase));
            if !surer {
                ekle(b, k);
                bas_i = None;
                i = k;
                continue;
            }
        }
        i += 1;
    }
    if let Some(b) = bas_i {
        ekle(b, p.len());
    }
}

/// Splits `text` in a single pass into `(sentence_slice, token_spans)` pairs whose `start`/`end`
/// byte offsets index directly into `text`.
pub fn sentence_spans(text: &str) -> Vec<(&str, Vec<Span<'_>>)> {
    let p = tokenize(text);
    let mut v = Vec::new();
    cumle_sinirlari(&p, |b, s| {
        v.push((&text[p[b].start..p[s - 1].end], p[b..s].to_vec()));
    });
    v
}

/// Turkish compatibility alias for [`sentence_spans`].
#[inline]
pub fn cumle_parcalari(metin: &str) -> Vec<(&str, Vec<Span<'_>>)> {
    sentence_spans(metin)
}

/// Splits `text` into trimmed sentence slices.
pub fn sentences(text: &str) -> Vec<&str> {
    let p = tokenize(text);
    let mut v = Vec::new();
    cumle_sinirlari(&p, |b, s| {
        v.push(&text[p[b].start..p[s - 1].end]);
    });
    v
}

/// Turkish compatibility alias for [`sentences`].
#[inline]
pub fn cumleler(metin: &str) -> Vec<&str> {
    sentences(metin)
}

#[cfg(test)]
mod testler {
    use super::*;

    fn t(m: &str) -> Vec<&str> {
        tokenize(m).iter().map(|p| p.text).collect()
    }

    #[test]
    fn byte_char_cursor_monotonic_and_rewind() {
        let text = "İstanbul'dan önemli örnekler!";
        let mut cur = ByteCharCursor::new(text);
        let spans = tokenize(text);
        for span in &spans {
            let start = cur.byte_to_char(span.start);
            let end = cur.byte_to_char(span.end);
            let expected_start = text[..span.start].chars().count();
            let expected_end = text[..span.end].chars().count();
            assert_eq!(start, expected_start);
            assert_eq!(end, expected_end);
        }
        // Rewind and out-of-bounds / mid-codepoint offsets never panic.
        assert_eq!(cur.byte_to_char(0), 0);
        assert_eq!(cur.byte_to_char(1), 1); // mid-'İ'
        assert_eq!(cur.byte_to_char(text.len() + 99), text.chars().count());
    }

    #[test]
    fn kelimeler() {
        assert_eq!(
            t("Ankara'ya gittik, 1923'te."),
            ["Ankara'ya", "gittik", ",", "1923'te", "."]
        );
        assert_eq!(
            t("Dr. Ali 3,5 kg aldı..."),
            ["Dr.", "Ali", "3,5", "kg", "aldı", "..."]
        );
        assert_eq!(t("5. madde 2005."), ["5.", "madde", "2005", "."]);
        assert_eq!(
            t("5.'si 1.'lik ve 2.’ye kaldı."),
            ["5.'si", "1.'lik", "ve", "2.’ye", "kaldı", "."]
        );
        assert_eq!(t("e-posta P&G (x)"), ["e-posta", "P&G", "(", "x", ")"]);
        assert_eq!(
            t("bak: https://a.co/b?x=1. #etiket a@b.co"),
            ["bak", ":", "https://a.co/b?x=1", ".", "#etiket", "a@b.co"]
        );
    }

    #[test]
    fn kesmeli_sira_sayilari() {
        for ornek in ["5.'si", "1.'lik", "2.’ye", "100.'sü"] {
            let p = tokenize(ornek);
            assert_eq!(p.len(), 1, "{ornek}: tek parça olmalı");
            assert_eq!(p[0].kind, SpanKind::Number);
            assert_eq!((p[0].start, p[0].end), (0, ornek.len()));
        }
        // Tek tırnak kapaması kesmeli sıra sayısıyla karışmamalı.
        assert_eq!(
            t("Sayısı '5.' dedi."),
            ["Sayısı", "'", "5", ".", "'", "dedi", "."]
        );
    }

    #[test]
    fn cumle_bolme() {
        assert_eq!(
            sentences("Dr. Ali geldi. Gitti mi? \"Evet.\" dedi."),
            ["Dr. Ali geldi.", "Gitti mi?", "\"Evet.\" dedi."]
        );
        assert_eq!(sentences("Bitmeyen cümle"), ["Bitmeyen cümle"]);
    }

    #[test]
    fn tek_gecis_cumle_parcalari() {
        let metin = "  İstanbul'dan 5.'si geldi!  \"Önemli bir e-posta mı?\" dedi. ";
        let cp = sentence_spans(metin);
        let c_dilimleri: Vec<&str> = cp.iter().map(|(c, _)| *c).collect();
        assert_eq!(c_dilimleri, sentences(metin));

        let duz_parcalar: Vec<Span<'_>> = cp.iter().flat_map(|(_, p)| p.iter().copied()).collect();
        assert_eq!(duz_parcalar, tokenize(metin));

        for (cumle, parca_listesi) in &cp {
            assert!(!parca_listesi.is_empty());
            let ilk = parca_listesi.first().unwrap().start;
            let son = parca_listesi.last().unwrap().end;
            assert_eq!(*cumle, &metin[ilk..son]);
            for p in parca_listesi {
                assert_eq!(p.text, &metin[p.start..p.end]);
            }
        }
        assert!(sentence_spans("   \n\t  ").is_empty());
    }

    #[test]
    fn kisaltma_cakisma_ve_kesmeli_kisaltma() {
        // Küçük harfli kelime/emir fiili cümle sonunda noktalı kısaltma sanılmaz.
        assert_eq!(sentences("Onu bul. Sonra ara."), ["Onu bul.", "Sonra ara."]);
        assert_eq!(
            t("Onu bul. Sonra ara."),
            ["Onu", "bul", ".", "Sonra", "ara", "."]
        );
        assert_eq!(
            sentences("Erken doğ. Geç öl. Hep gör."),
            ["Erken doğ.", "Geç öl.", "Hep gör."]
        );
        // Gerçek kısaltma kullanımları korunur.
        assert_eq!(sentences("Dr. Ali geldi."), ["Dr. Ali geldi."]);
        assert_eq!(
            sentences("Atatürk Bul. No: 5 açıldı."),
            ["Atatürk Bul. No: 5 açıldı."]
        );
        assert_eq!(
            sentences("bkz. Bölüm 2 ve vb. Başlıklar."),
            ["bkz. Bölüm 2 ve vb. Başlıklar."]
        );
        assert_eq!(
            sentences("elma, armut vs. Meyveler alındı."),
            ["elma, armut vs. Meyveler alındı."]
        );

        // Noktalı kısaltma + kesme + ek tek Kelime parçası olarak kalır.
        let p = tokenize("Co.'nun Corp.'un ve Prof.'un A.B.D.'de T.C.'nin Inc.'den ofisi var.");
        let kelimeler: Vec<&str> = p
            .iter()
            .filter(|x| x.kind == SpanKind::Word)
            .map(|x| x.text)
            .collect();
        assert_eq!(
            kelimeler,
            [
                "Co.'nun",
                "Corp.'un",
                "ve",
                "Prof.'un",
                "A.B.D.'de",
                "T.C.'nin",
                "Inc.'den",
                "ofisi",
                "var",
            ]
        );
    }

    #[test]
    fn sira_sayisi_ve_ozel_isim() {
        assert_eq!(
            sentences("1. Dünya Savaşı başladı. 2. gün bitti."),
            ["1. Dünya Savaşı başladı.", "2. gün bitti."]
        );
        assert_eq!(
            sentences("2. Abdülhamid döneminde 3. Lig yoktu. Tarih 1923. Yeni dönem başladı."),
            [
                "2. Abdülhamid döneminde 3. Lig yoktu.",
                "Tarih 1923.",
                "Yeni dönem başladı.",
            ]
        );
        let p = tokenize("1. Dünya Savaşı");
        assert_eq!(p[0].text, "1.");
        assert_eq!(p[0].kind, SpanKind::Number);
    }
}
