//! ASCII/diacritic-tolerant two-pass flexible sentence disambiguation.

use std::borrow::Cow;

use crate::automaton::Analysis;
use crate::disambig::{Cumle, yuzey_w_w3};
use crate::normalize::{adaylardan_yuzey, analiz_yuzeyi};
use crate::phonology::{ascii_katlanabilir_mi, cumle_turkce_harfli, kesme_mi, sapkali_mi};
use crate::tokenize::sentence_spans;
use crate::types::{Pos, SpanKind};

use super::Analyzer;

/// Sıfır Türkçe harfli cümlelerde sözlükte doğrudan çözümlenen temiz yüzey adayları için eşitlik bozma önyargısı.
pub(crate) const DELTA_ASCII: f32 = 0.75;

impl Analyzer {
    /// Bir analizin sözlük güvenirlik katmanını verir:
    /// `0` = uydurma OOV, `1` = `proper-from-corpus.dict`, `2` = doğrulanmış sözlük veya `add_dictionary`.
    #[inline]
    fn sozluk_katmani(&self, a: &Analysis) -> u8 {
        self.lexicon_view().root_tier(&a.root, a.pos)
    }

    /// `normal` yalnızca OOV/derlem-özel-isim (`katman < 2`) veya büyük-harfli kesmeli cins isim
    /// (`Corum'dan`) ürettiyse `analyze_ascii` içindeki daha güvenilir adayları döndürür.
    fn esnek_oncelikli_adaylar(
        &self,
        kelime: &str,
        normal: &[Analysis],
        kucuk_bas: bool,
        kesmeli: bool,
        belirsiz_ascii: bool,
    ) -> Option<Vec<Analysis>> {
        let normal_katman = normal
            .iter()
            .map(|a| self.sozluk_katmani(a))
            .max()
            .unwrap_or(0);
        if normal_katman < 2 {
            let normal_turkce = normal.iter().any(|a| !a.root.is_ascii());
            let ust_adaylar: Vec<Analysis> = self
                .analyze_ascii(kelime)
                .into_iter()
                .filter(|a| {
                    if !kesmeli && kucuk_bas && matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                    {
                        return false;
                    }
                    let katman = self.sozluk_katmani(a);
                    katman > normal_katman
                        || (katman == 1
                            && normal_katman == 1
                            && !normal_turkce
                            && !a.root.is_ascii())
                })
                .collect();
            if !ust_adaylar.is_empty() {
                // Hem `katman == 2` hem `katman == 1` varsa doğrulanmış (`2`) katmanı koru.
                let azami = ust_adaylar
                    .iter()
                    .map(|a| self.sozluk_katmani(a))
                    .max()
                    .unwrap_or(0);
                let secilen_ust: Vec<Analysis> = ust_adaylar
                    .into_iter()
                    .filter(|a| self.sozluk_katmani(a) == azami)
                    .collect();
                return Some(secilen_ust);
            }
        }

        // `Corum'dan`, `Mus'tan`: büyük harfli + kesmeli ASCII girdide `normal` yalnızca cins isim
        // (`corum`, `mus`) bulabildiyse, doğrulanmış sözlükteki Türkçe harfli özel ismi (`Çorum`, `Muş`) seç.
        if belirsiz_ascii && !kucuk_bas && kesmeli && normal.iter().all(|a| a.pos == Pos::Noun) {
            let ozel_ascii: Vec<Analysis> = self
                .analyze_ascii(kelime)
                .into_iter()
                .filter(|a| {
                    matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                        && !a.root.is_ascii()
                        && self.sozluk_katmani(a) == 2
                })
                .collect();
            if !ozel_ascii.is_empty() {
                return Some(ozel_ascii);
            }
        }
        None
    }

    /// Esnek adayları, bağlam için onarılmış Türkçe yüzeyi ve ASCII onarımı yapılıp yapılmadığını döner.
    pub(crate) fn esnek_adaylar_detay<'a>(
        &self,
        kelime: &'a str,
    ) -> (Vec<Analysis>, Cow<'a, str>, bool) {
        let lex = self.lexicon_view();
        let normal = self.analyze_strict(kelime);
        if normal.is_empty() {
            let ascii = self.analyze_ascii(kelime);
            if ascii.is_empty() {
                return (ascii, Cow::Borrowed(kelime), false);
            }
            let yuzey = adaylardan_yuzey(lex, kelime, &ascii);
            return (ascii, yuzey, true);
        }
        let kucuk_bas = kelime.chars().next().is_some_and(char::is_lowercase);
        let kesmeli = kelime.chars().any(kesme_mi);
        let belirsiz_ascii = kelime.is_ascii() && ascii_katlanabilir_mi(kelime);

        if let Some(secilen) =
            self.esnek_oncelikli_adaylar(kelime, &normal, kucuk_bas, kesmeli, belirsiz_ascii)
        {
            let yuzey = adaylardan_yuzey(lex, kelime, &secilen);
            return (secilen, yuzey, true);
        }

        let yalniz_zayif = belirsiz_ascii
            && normal.iter().all(|a| {
                a.dictionary_form.chars().any(sapkali_mi)
                    || (!kesmeli
                        && kucuk_bas
                        && matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation))
            });
        if yalniz_zayif {
            let guclu: Vec<Analysis> = self
                .analyze_ascii(kelime)
                .into_iter()
                .filter(|a| {
                    let turkce_harfli = !a.root.is_ascii()
                        || !a.dictionary_form.is_ascii()
                        || a.morphemes.iter().any(|e| !e.surface.is_ascii());
                    turkce_harfli
                        && !a.dictionary_form.chars().any(sapkali_mi)
                        && !(!kesmeli
                            && kucuk_bas
                            && matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation))
                })
                .collect();
            if !guclu.is_empty() {
                let yuzey = adaylardan_yuzey(lex, kelime, &guclu);
                return (guclu, yuzey, true);
            }
        }

        // `ahlakin`, `insanin`, `vatanin`: şapkasız kayıtlı nispet `-i` sıfatı kalın ünlülü isim kökünü gölgelemesin.
        if belirsiz_ascii
            && normal.iter().all(|a| {
                a.pos == Pos::Adjective && a.root.ends_with('i') && !a.morphemes.is_empty()
            })
        {
            let ek_isimler: Vec<Analysis> = self
                .analyze_ascii(kelime)
                .into_iter()
                .filter(|b| {
                    b.pos == Pos::Noun
                        && (!b.root.is_ascii() || b.morphemes.iter().any(|e| !e.surface.is_ascii()))
                        && normal
                            .iter()
                            .any(|a| a.root.strip_suffix('i') == Some(b.root.as_str()))
                })
                .collect();
            if !ek_isimler.is_empty() {
                let mut birlesik = ek_isimler;
                for a in normal {
                    if !birlesik.contains(&a) {
                        birlesik.push(a);
                    }
                }
                let yuzey = adaylardan_yuzey(lex, kelime, &birlesik);
                return (birlesik, yuzey, true);
            }
        }

        (normal, Cow::Borrowed(kelime), false)
    }

    /// Sıfır Türkçe harfli cümlelerde kelime başına `normal ∪ esnek` aday birleşimini,
    /// başlangıç yüzeyini, aday-bazlı `(w, w3)` dizisini ve temiz-yüzey önyargısını hazırlar.
    #[allow(clippy::type_complexity)]
    fn esnek_tam_ascii_adaylar<'a>(
        &self,
        kelime: &'a str,
        delta_ascii: f32,
    ) -> (Vec<Analysis>, Cow<'a, str>, bool, Vec<(u64, u64)>, Vec<f32>) {
        let lex = self.lexicon_view();
        let normal = self.analyze_strict(kelime);
        if !ascii_katlanabilir_mi(kelime) {
            let ww3 = vec![yuzey_w_w3(kelime); normal.len()];
            let ek = vec![0.0f32; normal.len()];
            return (normal, Cow::Borrowed(kelime), false, ww3, ek);
        }

        let (adaylar, yuzey, onarildi) = if normal.is_empty() {
            let ascii = self.analyze_ascii(kelime);
            if ascii.is_empty() {
                return (ascii, Cow::Borrowed(kelime), false, Vec::new(), Vec::new());
            }
            let y = adaylardan_yuzey(lex, kelime, &ascii);
            (ascii, y, true)
        } else {
            let bas_buyuk = kelime.chars().next().is_some_and(char::is_uppercase);
            let kucuk_bas = kelime.chars().next().is_some_and(char::is_lowercase);
            let kesmeli = kelime.chars().any(kesme_mi);
            if let Some(secilen) =
                self.esnek_oncelikli_adaylar(kelime, &normal, kucuk_bas, kesmeli, true)
            {
                let y = adaylardan_yuzey(lex, kelime, &secilen);
                (secilen, y, true)
            } else {
                let esnek = self.analyze_ascii(kelime);
                let ortak_tier2_var = normal.iter().chain(&esnek).any(|a| {
                    self.sozluk_katmani(a) == 2
                        && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                });
                let mut birlesik = normal.clone();
                for a in esnek {
                    if !kesmeli
                        && !bas_buyuk
                        && ortak_tier2_var
                        && matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                        && !normal.contains(&a)
                    {
                        continue;
                    }
                    if !birlesik.contains(&a) {
                        birlesik.push(a);
                    }
                }
                (birlesik, Cow::Borrowed(kelime), true)
            }
        };

        let mut ww3 = Vec::with_capacity(adaylar.len());
        let mut ek_puan = Vec::with_capacity(adaylar.len());
        for a in &adaylar {
            let y_ij = analiz_yuzeyi(lex, kelime, a);
            ww3.push(yuzey_w_w3(&y_ij));
            let temiz = normal.contains(a) || y_ij == kelime;
            ek_puan.push(if temiz { delta_ascii } else { 0.0 });
        }
        (adaylar, yuzey, onarildi, ww3, ek_puan)
    }

    /// Esnek cümle çözümlemesi (iki geçişli yüzey-onarımlı Viterbi):
    /// - Durum 1 (cümlede açık Türkçe harf var): asimetrik koruma (`esnek_adaylar_detay`)
    /// - Durum 2 (cümlede sıfır Türkçe harf): `normal ∪ esnek` aday birleşimi + aday-bazlı `(w, w3)` + `DELTA_ASCII`
    #[allow(clippy::type_complexity)]
    pub(crate) fn esnek_cumle_coz<'a>(
        &self,
        kelimeler: &[&'a str],
        delta_ascii: f32,
    ) -> (
        Vec<Vec<Analysis>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        let lex = self.lexicon_view();
        let turkce_harfli = cumle_turkce_harfli(kelimeler);
        let mut adaylar = Vec::with_capacity(kelimeler.len());
        let mut yuzeyler = Vec::with_capacity(kelimeler.len());
        let mut onarildi = Vec::with_capacity(kelimeler.len());
        let mut aday_w_w3 = Vec::with_capacity(kelimeler.len());
        let mut aday_ek_puan = Vec::with_capacity(kelimeler.len());

        if turkce_harfli {
            for &w in kelimeler {
                let (a, y, onar) = self.esnek_adaylar_detay(w);
                let ww3 = if onar {
                    a.iter()
                        .map(|x| yuzey_w_w3(&analiz_yuzeyi(lex, w, x)))
                        .collect()
                } else {
                    vec![yuzey_w_w3(y.as_ref()); a.len()]
                };
                adaylar.push(a);
                yuzeyler.push(y);
                onarildi.push(onar);
                aday_w_w3.push(ww3);
            }
        } else {
            for &w in kelimeler {
                let (a, y, onar, ww3, ek) = self.esnek_tam_ascii_adaylar(w, delta_ascii);
                adaylar.push(a);
                yuzeyler.push(y);
                onarildi.push(onar);
                aday_w_w3.push(ww3);
                aday_ek_puan.push(ek);
            }
        }

        let ek_dilim = (!turkce_harfli).then_some(aday_ek_puan.as_slice());
        let ilk_dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
        let c1 = Cumle::new(&ilk_dilimler);
        c1.baglam_kur(&adaylar);
        let mut secilen = self
            .analysis_model
            .as_model()
            .sec_aday_yuzeyli(&c1, &adaylar, &aday_w_w3, ek_dilim);

        let mut degisti = false;
        for i in 0..kelimeler.len() {
            if !onarildi[i] {
                continue;
            }
            if let Some(secilen_dizin) = secilen[i] {
                let secilen_yuzey = analiz_yuzeyi(lex, kelimeler[i], &adaylar[i][secilen_dizin]);
                if yuzeyler[i].as_ref() != secilen_yuzey {
                    yuzeyler[i] = Cow::Owned(secilen_yuzey);
                    degisti = true;
                }
            }
        }

        if kelimeler.len() > 1 && degisti {
            let yeni_dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
            let c2 = Cumle::new(&yeni_dilimler);
            c2.baglam_kur(&adaylar);
            secilen = self
                .analysis_model
                .as_model()
                .sec_aday_yuzeyli(&c2, &adaylar, &aday_w_w3, ek_dilim);
            for i in 0..kelimeler.len() {
                if !onarildi[i] {
                    continue;
                }
                if let Some(secilen_dizin) = secilen[i] {
                    let secilen_yuzey =
                        analiz_yuzeyi(lex, kelimeler[i], &adaylar[i][secilen_dizin]);
                    if yuzeyler[i].as_ref() != secilen_yuzey {
                        yuzeyler[i] = Cow::Owned(secilen_yuzey);
                    }
                }
            }
        }

        (adaylar, yuzeyler, onarildi, secilen)
    }

    /// Restores missing Turkish diacritics (`ç, ğ, ı, İ, ö, ş, ü`) across arbitrary text via
    /// two-pass Viterbi surface disambiguation, preserving exact original casing, apostrophes,
    /// hyphens, dotted abbreviations, addresses/URLs, whitespace, and punctuation verbatim.
    pub fn restore_diacritics(&self, text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let mut out = String::with_capacity(text.len() + text.len() / 8);
        let mut cursor = 0usize;

        for (_sentence, spans) in sentence_spans(text) {
            let tokens: Vec<&str> = spans.iter().map(|p| p.text).collect();
            let (_adaylar, yuzeyler, onarildi, _secilen) =
                self.esnek_cumle_coz(&tokens, DELTA_ASCII);

            for (span, (yuzey, &onar)) in spans.iter().zip(yuzeyler.iter().zip(&onarildi)) {
                if span.start >= cursor
                    && let Some(gap) = text.get(cursor..span.start)
                {
                    out.push_str(gap);
                }
                if onar && matches!(span.kind, SpanKind::Word | SpanKind::Number) {
                    out.push_str(yuzey.as_ref());
                } else {
                    out.push_str(span.text);
                }
                cursor = span.end;
            }
        }

        if let Some(tail) = text.get(cursor..) {
            out.push_str(tail);
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use crate::Analyzer;

    #[test]
    fn restore_diacritics_spec_examples_and_verbatim_preservation() {
        let c = Analyzer::new();

        // Core §3.4 spec example
        assert_eq!(
            c.restore_diacritics("Ogrencilerimiz sirketin e-postasina kisa yanit yazdi."),
            "Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı."
        );

        // Multi-sentence, arbitrary whitespace/newlines, URLs/emails/mentions, numbers, casing
        assert_eq!(
            c.restore_diacritics(
                "  Turkiye'den  yeni gozluk aldi!\n\t1923'un onemi: https://ornek.tr/sirket a@b.co #gundem  "
            ),
            "  Türkiye'den  yeni gözlük aldı!\n\t1923'ün önemi: https://ornek.tr/sirket a@b.co #gundem  "
        );

        // Dotted abbreviation + apostrophe + ALL CAPS casing preserved
        assert_eq!(c.restore_diacritics("I.T.U.'den"), "İ.T.Ü.'den");
        assert_eq!(c.restore_diacritics("TURKIYE'DEN"), "TÜRKİYE'DEN");
        assert_eq!(
            c.restore_diacritics("Dr. Ayse yeni gozluk aldi."),
            "Dr. Ayşe yeni gözlük aldı."
        );

        // Clean Turkish input stays verbatim
        let clean = "İstanbul'da 1923'te güzel bir gün geçti.";
        assert_eq!(c.restore_diacritics(clean), clean);

        // Empty & whitespace-only inputs
        assert_eq!(c.restore_diacritics(""), "");
        assert_eq!(c.restore_diacritics("   \n\t  "), "   \n\t  ");
    }
}
