//! kokek: Türkçe morfolojik çözümleyici.
//!
//! `kitaplarımızdan` → `kitap+lar+ımız+dan`. Sözlük ve ek kuralları Zemberek-NLP'den
//! (Apache-2.0) uyarlanmıştır; bkz. `NOTICE`.

pub mod ses;
pub mod sozluk;

use ses::{Baglam, dok, unlu_mu};
use sozluk::{Sozluk, Tur};

/// Bir ekin kimliği (Zemberek adlarıyla) ve yüzeydeki biçimi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ek {
    pub kimlik: &'static str,
    pub yuzey: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analiz {
    /// Şapkasız kök, bölütlemede yazılır (kağıt).
    pub kok: String,
    /// Sözlükteki yazım (kâğıt).
    pub lemma: String,
    pub tur: Tur,
    pub ekler: Vec<Ek>,
}

impl Analiz {
    /// `kitap+lar+ımız+dan` biçimi.
    pub fn bolutleme(&self) -> String {
        let mut s = self.kok.clone();
        for e in &self.ekler {
            s.push('+');
            s.push_str(&e.yuzey);
        }
        s
    }
}

/// İsim çekimi durumları.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Durum {
    Kok,
    Cogul,
    Iyelik,
    Iyelik3,
    Hal,
}

type Gecis = (&'static str, &'static str, Durum);

const HALLER: [Gecis; 7] = [
    ("Dat", "+yA", Durum::Hal),
    ("Acc", "+yI", Durum::Hal),
    ("Loc", "DA", Durum::Hal),
    ("Abl", "DAn", Durum::Hal),
    ("Gen", "+nIn", Durum::Hal),
    ("Ins", "+ylA", Durum::Hal),
    ("Equ", "CA", Durum::Hal),
];

/// 3. kişi iyeliğinden sonra zamir n'si: evi-n-e, evleri-n-den.
const HALLER_N: [Gecis; 7] = [
    ("Dat", "nA", Durum::Hal),
    ("Acc", "nI", Durum::Hal),
    ("Loc", "ndA", Durum::Hal),
    ("Abl", "ndAn", Durum::Hal),
    ("Gen", "nIn", Durum::Hal),
    ("Ins", "+ylA", Durum::Hal),
    ("Equ", "ncA", Durum::Hal),
];

const IYELIK: [Gecis; 4] = [
    ("P1sg", "+Im", Durum::Iyelik),
    ("P2sg", "+In", Durum::Iyelik),
    ("P1pl", "+ImIz", Durum::Iyelik),
    ("P2pl", "+InIz", Durum::Iyelik),
];

fn gecisler(d: Durum) -> Vec<Gecis> {
    let mut g = Vec::new();
    match d {
        Durum::Kok => {
            g.push(("A3pl", "lAr", Durum::Cogul));
            g.extend(IYELIK);
            g.push(("P3sg", "+sI", Durum::Iyelik3));
            g.push(("P3pl", "lArI", Durum::Iyelik3));
            g.extend(HALLER);
        }
        Durum::Cogul => {
            g.extend(IYELIK);
            g.push(("P3sg", "+sI", Durum::Iyelik3));
            g.push(("P3pl", "+I", Durum::Iyelik3));
            g.extend(HALLER);
        }
        Durum::Iyelik => g.extend(HALLER),
        Durum::Iyelik3 => g.extend(HALLER_N),
        Durum::Hal => {}
    }
    g
}

pub struct Cozumleyici {
    sozluk: Sozluk,
}

impl Default for Cozumleyici {
    fn default() -> Self {
        Self::new()
    }
}

impl Cozumleyici {
    pub fn new() -> Self {
        Cozumleyici {
            sozluk: Sozluk::yukle(),
        }
    }

    pub fn kok_sayisi(&self) -> usize {
        self.sozluk.kokler.len()
    }

    /// Kelimenin olası bütün çözümlemeleri; çözülemezse boş.
    pub fn cozumle(&self, kelime: &str) -> Vec<Analiz> {
        let ham = ses::kucult(kelime);
        // Kesme işareti gövde sınırını işaretler (Ankara'ya); Zemberek'te olduğu gibi tek kesme.
        let kesme_sayisi = ham.chars().filter(|&c| kesme_mi(c)).count();
        if kesme_sayisi > 1 {
            return Vec::new();
        }
        let kesme = ham.chars().position(kesme_mi);
        let ham: String = ham.chars().filter(|&c| !kesme_mi(c)).collect();
        let kelime = ses::sapkasiz(&ham);
        let ham_harfler: Vec<char> = ham.chars().collect();
        let sapkalar: Vec<usize> = ham_harfler
            .iter()
            .enumerate()
            .filter(|(_, c)| ses::sapkali_mi(**c))
            .map(|(i, _)| i)
            .collect();
        let mut sonuc: Vec<Analiz> = Vec::new();
        for (harf_sayisi, (i, _)) in kelime
            .char_indices()
            .skip(1)
            .chain([(kelime.len(), ' ')])
            .enumerate()
        {
            let harf_sayisi = harf_sayisi + 1;
            let (bas, kalan) = kelime.split_at(i);
            if let Some(k) = kesme
                && (k != harf_sayisi || kalan.is_empty())
            {
                continue;
            }
            // #111: şapkalı harf ekte olamaz, kökte de aynı yerde şapka olmalı (hâlâ ≠ hal+a).
            if sapkalar.iter().any(|&p| p >= harf_sayisi) {
                continue;
            }
            let Some(govdeler) = self.sozluk.govdeler.get(bas) else {
                continue;
            };
            for g in govdeler {
                let kok = &self.sozluk.kokler[g.kok];
                if !sapkalar.is_empty() {
                    let kok_ham: Vec<char> = kok.ham.chars().collect();
                    if sapkalar
                        .iter()
                        .any(|&p| kok_ham.get(p) != Some(&ham_harfler[p]))
                    {
                        continue;
                    }
                }
                if let Some(ister) = g.unlu_ister {
                    let ilk_unlu = kalan.chars().next().map(unlu_mu);
                    let uygun = if ister {
                        ilk_unlu == Some(true)
                    } else {
                        ilk_unlu != Some(true)
                    };
                    if !uygun {
                        continue;
                    }
                }
                // Uyum okunuştan ya da kökün ünlüsünden gelir (ABD → abede-ye, hacim → hacm-i);
                // son harf değişmiş gövdeden (kitab-ı), yoksa okunuştan.
                let kaynak = kok.okunus.as_deref().unwrap_or(&kok.kok);
                let Some(mut b) = Baglam::kokten(kaynak, kok.oz.ters_uyum) else {
                    continue;
                };
                if g.unlu_ister == Some(true) || kok.okunus.is_none() {
                    b.son = g.yuzey.chars().last().unwrap_or(b.son);
                }
                let mut yol = Vec::new();
                ara(Durum::Kok, b, kalan, &mut yol, &mut |ekler| {
                    let a = Analiz {
                        kok: kok.kok.clone(),
                        lemma: kok.ham.clone(),
                        tur: kok.tur,
                        ekler,
                    };
                    if !sonuc.contains(&a) {
                        sonuc.push(a);
                    }
                });
            }
        }
        sonuc
    }
}

fn kesme_mi(c: char) -> bool {
    matches!(c, '\'' | '’')
}

fn ara(d: Durum, b: Baglam, kalan: &str, yol: &mut Vec<Ek>, bulundu: &mut dyn FnMut(Vec<Ek>)) {
    if kalan.is_empty() {
        bulundu(yol.clone());
        return;
    }
    for (kimlik, kalip, sonraki) in gecisler(d) {
        let yuzey = dok(kalip, b);
        if yuzey.is_empty() || !kalan.starts_with(&yuzey) {
            continue;
        }
        yol.push(Ek {
            kimlik,
            yuzey: yuzey.clone(),
        });
        ara(
            sonraki,
            b.ilerle(&yuzey),
            &kalan[yuzey.len()..],
            yol,
            bulundu,
        );
        yol.pop();
    }
}
