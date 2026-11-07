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
    pub kok: String,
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
        let kelime = ses::kucult(kelime);
        let mut sonuc: Vec<Analiz> = Vec::new();
        let sinirlar: Vec<usize> = kelime
            .char_indices()
            .map(|(i, _)| i)
            .skip(1)
            .chain([kelime.len()])
            .collect();
        for &i in &sinirlar {
            let (bas, kalan) = kelime.split_at(i);
            let Some(govdeler) = self.sozluk.govdeler.get(bas) else {
                continue;
            };
            for g in govdeler {
                let kok = &self.sozluk.kokler[g.kok];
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
                // Uyum kökün ünlüsünden gelir (hacim → hacm-i), son harf gövdeden (kitab-ı).
                let Some(mut b) = Baglam::kokten(&kok.kok, kok.oz.ters_uyum) else {
                    continue;
                };
                b.son = g.yuzey.chars().last().unwrap_or(b.son);
                let mut yol = Vec::new();
                ara(Durum::Kok, b, kalan, &mut yol, &mut |ekler| {
                    let a = Analiz {
                        kok: kok.kok.clone(),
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
