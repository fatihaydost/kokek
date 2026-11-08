//! Ham metni kelimelere ve cümlelere böler. Kural tabanlı, dize ayırmaz (parçalar metinden dilim).
//! Noktalı kısaltma listesi Zemberek-NLP'den (TDK kısaltmaları, bkz. NOTICE).

use std::collections::HashSet;
use std::sync::OnceLock;

use crate::ses::kucult;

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

fn kisaltma_mi(k: &str) -> bool {
    static KUME: OnceLock<HashSet<String>> = OnceLock::new();
    KUME.get_or_init(|| {
        include_str!("../data/zemberek/noktali-kisaltmalar.txt")
            .lines()
            .map(kucult)
            .collect()
    })
    .contains(&kucult(k))
}

fn kesme_mi(c: char) -> bool {
    matches!(c, '\'' | '’')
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
                // Sıra sayısı: "5. madde"; cümle sonundaki sayı noktayı almaz.
                let sira = sayi
                    && govde.chars().all(|c| c.is_ascii_digit())
                    && sonraki.is_some_and(char::is_lowercase);
                if kisaltma_mi(govde) || tek_buyuk || sira {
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

/// Metni cümlelere böler; her cümle kırpılmış metin dilimidir.
pub fn cumleler(metin: &str) -> Vec<&str> {
    let p = parcalar(metin);
    let mut v = Vec::new();
    let mut bas: Option<usize> = None;
    let kapanis = |t: &str| matches!(t, "\"" | "'" | "”" | "’" | "»" | ")" | "]");
    let mut i = 0;
    while i < p.len() {
        bas.get_or_insert(p[i].bas);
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
                v.push(&metin[bas.take().unwrap()..p[k - 1].son]);
                i = k;
                continue;
            }
        }
        i += 1;
    }
    if let Some(b) = bas {
        v.push(metin[b..].trim_end());
    }
    v
}

#[cfg(test)]
mod testler {
    use super::*;

    fn t(m: &str) -> Vec<&str> {
        parcalar(m).iter().map(|p| p.metin).collect()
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
        assert_eq!(t("e-posta P&G (x)"), ["e-posta", "P&G", "(", "x", ")"]);
        assert_eq!(
            t("bak: https://a.co/b?x=1. #etiket a@b.co"),
            ["bak", ":", "https://a.co/b?x=1", ".", "#etiket", "a@b.co"]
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
}
