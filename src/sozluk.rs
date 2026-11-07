//! Kök sözlüğü: Zemberek `.dict` dosyalarından isim kökleri ve gövde biçimleri.
//!
//! Biçim: `kelime [P:Noun, Prop; A:Voicing, LastVowelDrop]`. Öznitelik çıkarımı Zemberek'in
//! `TurkishDictionaryLoader.inferMorphemicAttributes` kuralıyla aynıdır.

use crate::ses::{kucult, unlu_mu};
use std::collections::HashMap;

const DOSYALAR: [&str; 6] = [
    include_str!("../data/zemberek/master-dictionary.dict"),
    include_str!("../data/zemberek/non-tdk.dict"),
    include_str!("../data/zemberek/proper.dict"),
    include_str!("../data/zemberek/locations-tr.dict"),
    include_str!("../data/zemberek/person-names.dict"),
    include_str!("../data/zemberek/proper-from-corpus.dict"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tur {
    Isim,
    OzelIsim,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Oznitelik {
    pub yumusama: bool,
    pub dusme: bool,
    pub ikizlesme: bool,
    pub ters_uyum: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Kok {
    pub kok: String,
    pub tur: Tur,
    pub oz: Oznitelik,
}

/// Bir kökün yüzeyde görünen gövdesi.
#[derive(Clone, Debug)]
pub struct Govde {
    pub kok: usize,
    pub yuzey: String,
    /// `Some(true)`: ardından ünlüyle başlayan ek gelmeli (kitab-ı).
    /// `Some(false)`: ünsüzle başlayan ek gelmeli ya da kelime bitmeli (kitap-lar).
    pub unlu_ister: Option<bool>,
}

pub struct Sozluk {
    pub kokler: Vec<Kok>,
    pub govdeler: HashMap<String, Vec<Govde>>,
}

fn sert_durak(c: char) -> bool {
    matches!(c, 'ç' | 'k' | 'p' | 't' | 'g' | 'b' | 'c' | 'd')
}

/// Satırı çözer; isim değilse `None`.
fn satir(s: &str) -> Option<Kok> {
    let s = s.trim();
    if s.is_empty() || s.starts_with('#') {
        return None;
    }
    let (kelime, meta) = match s.find('[') {
        Some(i) => (s[..i].trim(), s[i + 1..].trim_end_matches(']')),
        None => (s, ""),
    };
    if kelime.contains(' ') || kelime.is_empty() {
        return None;
    }
    let mut pos = "";
    let mut ikincil = "";
    let mut oz_listesi: Vec<&str> = Vec::new();
    for parca in meta.split(';') {
        let Some((k, v)) = parca.split_once(':') else {
            continue;
        };
        let degerler: Vec<&str> = v.split(',').map(str::trim).collect();
        match k.trim() {
            "P" => {
                pos = degerler.first().copied().unwrap_or("");
                ikincil = degerler.get(1).copied().unwrap_or("");
            }
            "A" => oz_listesi = degerler,
            _ => {}
        }
    }
    let buyuk = kelime.chars().next().is_some_and(char::is_uppercase);
    let tur = match (pos, ikincil) {
        ("Noun", "Prop") => Tur::OzelIsim,
        ("Noun", "Abbrv") => return None,
        ("Noun", _) => Tur::Isim,
        ("", _) if buyuk => Tur::OzelIsim,
        ("", _) if kelime.ends_with("mak") || kelime.ends_with("mek") => return None,
        ("", _) => Tur::Isim,
        _ => return None,
    };
    let kok = kucult(kelime);
    let var = |a: &str| oz_listesi.contains(&a);
    let mut oz = Oznitelik {
        yumusama: var("Voicing"),
        dusme: var("LastVowelDrop"),
        ikizlesme: var("Doubling"),
        ters_uyum: var("InverseHarmony"),
    };
    // Zemberek çıkarımı: çok heceli, süreksiz ünsüzle biten cins isimler yumuşar.
    let unlu_sayisi = kok.chars().filter(|&c| unlu_mu(c)).count();
    let son = kok.chars().last()?;
    if tur == Tur::Isim && unlu_sayisi > 1 && sert_durak(son) && !var("NoVoicing") && !oz.ters_uyum
    {
        oz.yumusama = true;
    }
    if tur == Tur::Isim && (kok.ends_with("nk") || kok.ends_with("og")) && !var("NoVoicing") {
        oz.yumusama = true;
    }
    Some(Kok { kok, tur, oz })
}

/// Ünlüyle başlayan ekten önceki gövde (kitap → kitab, burun → burn, hak → hakk).
fn degisik_govde(kok: &str, oz: &Oznitelik) -> Option<String> {
    if !(oz.yumusama || oz.dusme || oz.ikizlesme) {
        return None;
    }
    let mut h: Vec<char> = kok.chars().collect();
    if oz.yumusama {
        let n = h.len();
        let onceki = if n >= 2 { h[n - 2] } else { ' ' };
        h[n - 1] = match h[n - 1] {
            'p' => 'b',
            'ç' => 'c',
            't' => 'd',
            'k' if onceki == 'n' => 'g',
            // rafting → raftingi: ng değişmez.
            'g' if onceki == 'n' => 'g',
            'k' | 'g' => 'ğ',
            c => c,
        };
    }
    if oz.dusme {
        let i = h.iter().rposition(|&c| unlu_mu(c))?;
        h.remove(i);
    }
    if oz.ikizlesme {
        let son = *h.last()?;
        h.push(son);
    }
    Some(h.into_iter().collect())
}

impl Sozluk {
    pub fn yukle() -> Sozluk {
        let mut kokler: Vec<Kok> = Vec::new();
        let mut gorulen = std::collections::HashSet::new();
        for dosya in DOSYALAR {
            for k in dosya.lines().filter_map(satir) {
                if gorulen.insert(k.clone()) {
                    kokler.push(k);
                }
            }
        }
        let mut govdeler: HashMap<String, Vec<Govde>> = HashMap::new();
        for (i, k) in kokler.iter().enumerate() {
            match degisik_govde(&k.kok, &k.oz) {
                Some(d) => {
                    govdeler.entry(k.kok.clone()).or_default().push(Govde {
                        kok: i,
                        yuzey: k.kok.clone(),
                        unlu_ister: Some(false),
                    });
                    govdeler.entry(d.clone()).or_default().push(Govde {
                        kok: i,
                        yuzey: d,
                        unlu_ister: Some(true),
                    });
                }
                None => govdeler.entry(k.kok.clone()).or_default().push(Govde {
                    kok: i,
                    yuzey: k.kok.clone(),
                    unlu_ister: None,
                }),
            }
        }
        Sozluk { kokler, govdeler }
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn govde_kurallari() {
        let oz = |y, d, i| Oznitelik {
            yumusama: y,
            dusme: d,
            ikizlesme: i,
            ters_uyum: false,
        };
        assert_eq!(
            degisik_govde("kitap", &oz(true, false, false)).as_deref(),
            Some("kitab")
        );
        assert_eq!(
            degisik_govde("renk", &oz(true, false, false)).as_deref(),
            Some("reng")
        );
        assert_eq!(
            degisik_govde("burun", &oz(false, true, false)).as_deref(),
            Some("burn")
        );
        assert_eq!(
            degisik_govde("hak", &oz(false, false, true)).as_deref(),
            Some("hakk")
        );
    }

    #[test]
    fn satir_cozumu() {
        let k = satir("kitap").unwrap();
        assert!(k.oz.yumusama);
        assert!(satir("kanıtlamak").is_none());
        assert!(!satir("riayet [A:NoVoicing]").unwrap().oz.yumusama);
        assert_eq!(satir("Abad [P: Noun,Prop]").unwrap().tur, Tur::OzelIsim);
    }
}
