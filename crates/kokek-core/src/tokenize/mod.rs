//! Ham metni kelimelere ve cümlelere böler. Kural tabanlı, dize ayırmaz (parçalar metinden dilim).
//! Noktalı kısaltma listesi Zemberek-NLP'den (TDK kısaltmaları, bkz. NOTICE).

use std::collections::HashSet;
use std::sync::OnceLock;

use crate::phonology::{kesme_mi, kucult};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParcaTuru {
    Kelime,
    Sayi,
    Noktalama,
    /// URL, e-posta, #etiket, @kullanıcı.
    Adres,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parca<'a> {
    pub metin: &'a str,
    /// Bayt konumları.
    pub bas: usize,
    pub son: usize,
    pub tur: ParcaTuru,
}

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

struct KisaltmaTablosu {
    hepsi: HashSet<String>,
    /// Küçük harfle yazıldığında gerçek Türkçe kelime ya da emir fiiliyle çakışanlar (`bul`, `öl`, `kim`…).
    cakisan: HashSet<String>,
}

fn kisaltma_tablosu() -> &'static KisaltmaTablosu {
    static TABLO: OnceLock<KisaltmaTablosu> = OnceLock::new();
    TABLO.get_or_init(|| {
        let hepsi: HashSet<String> =
            include_str!("../../../../data/zemberek/noktali-kisaltmalar.txt")
                .lines()
                .filter(|s| !s.is_empty())
                .map(kucult)
                .collect();
        let mut cakisan = HashSet::new();
        for satir in include_str!("../../../../data/zemberek/master-dictionary.dict").lines() {
            let s = satir.trim();
            if s.is_empty() || s.starts_with('#') {
                continue;
            }
            let (kelime, etiketler) = match s.find('[') {
                Some(i) => (s[..i].trim(), &s[i + 1..]),
                None => (s, ""),
            };
            if etiketler.contains("Abbrv")
                || etiketler.contains("Prop")
                || etiketler.contains("Punc")
            {
                continue;
            }
            let aday = if (etiketler.contains("Verb") || !etiketler.contains("P:"))
                && (kelime.ends_with("mak") || kelime.ends_with("mek"))
            {
                kucult(&kelime[..kelime.len() - 3])
            } else if kelime.chars().next().is_some_and(char::is_lowercase) {
                kucult(kelime)
            } else {
                continue;
            };
            if aday.chars().count() > 1 && aday != "vs" && hepsi.contains(&aday) {
                cakisan.insert(aday);
            }
        }
        KisaltmaTablosu { hepsi, cakisan }
    })
}

fn kisaltma_mi(k: &str) -> bool {
    kisaltma_tablosu().hepsi.contains(&kucult(k))
}

fn cakisan_kisaltma_mi(k: &str) -> bool {
    kisaltma_tablosu().cakisan.contains(&kucult(k))
}

/// `A.B.D`, `T.C`, `A.Ş`, `U.S` biçimindeki tek büyük harfli noktalı kısaltma gövdesi mi.
fn nokta_dizisi_mi(s: &str) -> bool {
    s.contains('.')
        && s.split('.')
            .all(|p| p.chars().count() == 1 && p.chars().all(char::is_uppercase))
}

/// `i`'de başlayan boşluksuz öbek URL/e-posta ise bitiş konumu.
fn adres_sonu(metin: &str, i: usize) -> Option<usize> {
    let kalan = &metin[i..];
    let obek = kalan.split(char::is_whitespace).next()?;
    let temiz = obek.trim_end_matches(|c: char| ".,;:!?)\"'”’»]".contains(c));
    let k = temiz.to_ascii_lowercase();
    let url = k.starts_with("http://") || k.starts_with("https://") || k.starts_with("www.");
    let eposta = temiz.split_once('@').is_some_and(|(a, b)| {
        !a.is_empty()
            && a.chars().all(|c| c.is_alphanumeric() || "._-+".contains(c))
            && b.contains('.')
    });
    (url || eposta).then(|| i + temiz.len())
}

/// Metni parçalara böler.
pub fn parcalar(metin: &str) -> Vec<Parca<'_>> {
    let harfler: Vec<(usize, char)> = metin.char_indices().collect();
    let harf = |j: usize| harfler.get(j).map(|x| x.1);
    let konum = |j: usize| harfler.get(j).map_or(metin.len(), |x| x.0);
    let mut v = Vec::new();
    let mut j = 0;
    while j < harfler.len() {
        let (i, c) = harfler[j];
        if c.is_whitespace() {
            j += 1;
            continue;
        }
        let mut ekle = |son_j: usize, tur| {
            let son = konum(son_j);
            v.push(Parca {
                metin: &metin[i..son],
                bas: i,
                son,
                tur,
            });
        };
        if let Some(son) = c.is_alphanumeric().then(|| adres_sonu(metin, i)).flatten() {
            let k = harfler.partition_point(|x| x.0 < son);
            ekle(k, ParcaTuru::Adres);
            j = k;
            continue;
        }
        if matches!(c, '#' | '@') && harf(j + 1).is_some_and(char::is_alphanumeric) {
            let mut k = j + 1;
            while harf(k).is_some_and(|c| c.is_alphanumeric() || c == '_') {
                k += 1;
            }
            ekle(k, ParcaTuru::Adres);
            j = k;
            continue;
        }
        if c.is_alphanumeric() {
            let mut k = j + 1;
            loop {
                let (Some(a), Some(b)) = (harf(k), harf(k + 1)) else {
                    if harf(k).is_some_and(char::is_alphanumeric) {
                        k += 1;
                        continue;
                    }
                    break;
                };
                let onceki = harfler[k - 1].1;
                let birlesir = a.is_alphanumeric()
                    || (kesme_mi(a) && b.is_alphanumeric())
                    // Sayı içi ayraç: 3,5 · 1.000 · 10:30 · 1/2 · 1990-1995
                    || (matches!(a, '.' | ',' | ':' | '/' | '-') && onceki.is_ascii_digit() && b.is_ascii_digit())
                    // Kesmeli sıra sayısı: 5.'si · 1.'lik · 2.’ye
                    || (a == '.'
                        && harfler[j..k].iter().all(|x| x.1.is_ascii_digit())
                        && kesme_mi(b)
                        && harf(k + 2).is_some_and(char::is_alphanumeric))
                    // Çok noktalı büyük harf kısaltması: A.B.D. · T.C. · A.Ş. · U.S.
                    || (a == '.'
                        && onceki.is_uppercase()
                        && b.is_uppercase()
                        && (k == j + 1 || harf(k - 2) == Some('.')))
                    // Noktalı kısaltma + kesmeli ek: Co.'nun · Corp.'un · Prof.'un · A.B.D.'de
                    || (a == '.'
                        && kesme_mi(b)
                        && harf(k + 2).is_some_and(char::is_alphabetic)
                        && {
                            let on = &metin[i..konum(k)];
                            kisaltma_mi(on)
                                || nokta_dizisi_mi(on)
                                || (k == j + 1 && c.is_uppercase())
                        })
                    // Prudential-Bache, e-posta, P&G
                    || (a == '-' && onceki.is_alphabetic() && b.is_alphabetic())
                    || (a == '&' && onceki.is_uppercase() && b.is_uppercase());
                if !birlesir {
                    break;
                }
                k += 1;
            }
            let govde = &metin[i..konum(k)];
            let sayi = govde.chars().next().is_some_and(|c| c.is_ascii_digit());
            let mut tur = if sayi {
                ParcaTuru::Sayi
            } else {
                ParcaTuru::Kelime
            };
            if harf(k) == Some('.') {
                let mut s = k + 1;
                while harf(s).is_some_and(char::is_whitespace) {
                    s += 1;
                }
                let sonraki = harf(s);
                let tek_buyuk = govde.chars().count() == 1 && c.is_uppercase();
                // Sıra sayısı: "5. madde", "1. Dünya Savaşı"; cümle sonundaki 4+ haneli yıl noktayı almaz.
                let hane = govde.len();
                let sira = sayi
                    && govde.chars().all(|c| c.is_ascii_digit())
                    && (sonraki.is_some_and(char::is_lowercase)
                        || (hane <= 3 && s > k + 1 && sonraki.is_some_and(char::is_uppercase)));
                // Küçük harfli kelime/emir fiili cümle sonunda kısaltma sanılmasın ("Onu bul. Sonra ara.").
                let cumle_sonu_cakisma = c.is_lowercase()
                    && cakisan_kisaltma_mi(govde)
                    && (sonraki.is_none()
                        || (s > k + 1 && sonraki.is_some_and(char::is_uppercase)));
                let gecerli_kisaltma = kisaltma_mi(govde) && !cumle_sonu_cakisma;
                if gecerli_kisaltma || tek_buyuk || nokta_dizisi_mi(govde) || sira {
                    k += 1;
                    if !sira {
                        tur = ParcaTuru::Kelime;
                    }
                }
            }
            ekle(k, tur);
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
        ekle(k, ParcaTuru::Noktalama);
        j = k;
    }
    v
}

fn cumle_sinirlari(p: &[Parca<'_>], mut ekle: impl FnMut(usize, usize)) {
    let mut bas_i: Option<usize> = None;
    let kapanis = |t: &str| matches!(t, "\"" | "'" | "”" | "’" | "»" | ")" | "]");
    let mut i = 0;
    while i < p.len() {
        let b = *bas_i.get_or_insert(i);
        let bitis = p[i].tur == ParcaTuru::Noktalama
            && (p[i].metin.starts_with('.') || matches!(p[i].metin, "!" | "?" | "…"));
        if bitis {
            let mut k = i + 1;
            // Bitişik kapanış tırnağı ve ek noktalama cümleye dahil (`?"`); boşluklu tırnak yeni cümle.
            while k < p.len()
                && p[k].bas == p[k - 1].son
                && (kapanis(p[k].metin)
                    || matches!(p[k].metin, "!" | "?" | "…")
                    || p[k].metin.starts_with('.'))
            {
                k += 1;
            }
            // Sonraki parça küçük harfle başlıyorsa cümle sürer.
            let surer = p
                .get(k)
                .is_some_and(|x| x.metin.chars().next().is_some_and(char::is_lowercase));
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

/// Metni tek geçişte cümle dilimlerine ve cümle içi parçalara böler; parçaların `bas` ve `son`
/// konumları doğrudan `metin` içindeki bayt konumlarıdır.
pub fn cumle_parcalari(metin: &str) -> Vec<(&str, Vec<Parca<'_>>)> {
    let p = parcalar(metin);
    let mut v = Vec::new();
    cumle_sinirlari(&p, |b, s| {
        v.push((&metin[p[b].bas..p[s - 1].son], p[b..s].to_vec()));
    });
    v
}

/// Metni cümlelere böler; her cümle kırpılmış metin dilimidir.
pub fn cumleler(metin: &str) -> Vec<&str> {
    let p = parcalar(metin);
    let mut v = Vec::new();
    cumle_sinirlari(&p, |b, s| {
        v.push(&metin[p[b].bas..p[s - 1].son]);
    });
    v
}

#[cfg(test)]
mod testler {
    use super::*;

    fn t(m: &str) -> Vec<&str> {
        parcalar(m).iter().map(|p| p.metin).collect()
    }

    #[test]
    fn byte_char_cursor_monotonic_and_rewind() {
        let text = "İstanbul'dan önemli örnekler!";
        let mut cur = ByteCharCursor::new(text);
        let spans = parcalar(text);
        for span in &spans {
            let start = cur.byte_to_char(span.bas);
            let end = cur.byte_to_char(span.son);
            let expected_start = text[..span.bas].chars().count();
            let expected_end = text[..span.son].chars().count();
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
            let p = parcalar(ornek);
            assert_eq!(p.len(), 1, "{ornek}: tek parça olmalı");
            assert_eq!(p[0].tur, ParcaTuru::Sayi);
            assert_eq!((p[0].bas, p[0].son), (0, ornek.len()));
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
            cumleler("Dr. Ali geldi. Gitti mi? \"Evet.\" dedi."),
            ["Dr. Ali geldi.", "Gitti mi?", "\"Evet.\" dedi."]
        );
        assert_eq!(cumleler("Bitmeyen cümle"), ["Bitmeyen cümle"]);
    }

    #[test]
    fn tek_gecis_cumle_parcalari() {
        let metin = "  İstanbul'dan 5.'si geldi!  \"Önemli bir e-posta mı?\" dedi. ";
        let cp = cumle_parcalari(metin);
        let c_dilimleri: Vec<&str> = cp.iter().map(|(c, _)| *c).collect();
        assert_eq!(c_dilimleri, cumleler(metin));

        let duz_parcalar: Vec<Parca<'_>> = cp.iter().flat_map(|(_, p)| p.iter().copied()).collect();
        assert_eq!(duz_parcalar, parcalar(metin));

        for (cumle, parca_listesi) in &cp {
            assert!(!parca_listesi.is_empty());
            let ilk = parca_listesi.first().unwrap().bas;
            let son = parca_listesi.last().unwrap().son;
            assert_eq!(*cumle, &metin[ilk..son]);
            for p in parca_listesi {
                assert_eq!(p.metin, &metin[p.bas..p.son]);
            }
        }
        assert!(cumle_parcalari("   \n\t  ").is_empty());
    }

    #[test]
    fn kisaltma_cakisma_ve_kesmeli_kisaltma() {
        // Küçük harfli kelime/emir fiili cümle sonunda noktalı kısaltma sanılmaz.
        assert_eq!(cumleler("Onu bul. Sonra ara."), ["Onu bul.", "Sonra ara."]);
        assert_eq!(
            t("Onu bul. Sonra ara."),
            ["Onu", "bul", ".", "Sonra", "ara", "."]
        );
        assert_eq!(
            cumleler("Erken doğ. Geç öl. Hep gör."),
            ["Erken doğ.", "Geç öl.", "Hep gör."]
        );
        // Gerçek kısaltma kullanımları korunur.
        assert_eq!(cumleler("Dr. Ali geldi."), ["Dr. Ali geldi."]);
        assert_eq!(
            cumleler("Atatürk Bul. No: 5 açıldı."),
            ["Atatürk Bul. No: 5 açıldı."]
        );
        assert_eq!(
            cumleler("bkz. Bölüm 2 ve vb. Başlıklar."),
            ["bkz. Bölüm 2 ve vb. Başlıklar."]
        );
        assert_eq!(
            cumleler("elma, armut vs. Meyveler alındı."),
            ["elma, armut vs. Meyveler alındı."]
        );

        // Noktalı kısaltma + kesme + ek tek Kelime parçası olarak kalır.
        let p = parcalar("Co.'nun Corp.'un ve Prof.'un A.B.D.'de T.C.'nin Inc.'den ofisi var.");
        let kelimeler: Vec<&str> = p
            .iter()
            .filter(|x| x.tur == ParcaTuru::Kelime)
            .map(|x| x.metin)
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
            cumleler("1. Dünya Savaşı başladı. 2. gün bitti."),
            ["1. Dünya Savaşı başladı.", "2. gün bitti."]
        );
        assert_eq!(
            cumleler("2. Abdülhamid döneminde 3. Lig yoktu. Tarih 1923. Yeni dönem başladı."),
            [
                "2. Abdülhamid döneminde 3. Lig yoktu.",
                "Tarih 1923.",
                "Yeni dönem başladı.",
            ]
        );
        let p = parcalar("1. Dünya Savaşı");
        assert_eq!(p[0].metin, "1.");
        assert_eq!(p[0].tur, ParcaTuru::Sayi);
    }
}
