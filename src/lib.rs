//! kokek: Türkçe morfolojik çözümleyici.
//!
//! `kitaplarımızdan` → `kitap+lar+ımız+dan`. Sözlük ve ek kuralları Zemberek-NLP'den
//! (Apache-2.0) uyarlanmıştır; bkz. `NOTICE`.

pub mod morfotaktik;
pub mod ses;
pub mod sozluk;

use morfotaktik::{Durum, Gecmis, baslangic, bitebilir, gecisler};
use ses::{Baglam, dok, unlu_mu};
use sozluk::{Kok, Sozluk, Tur};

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
                // Zamirin özel gövdesi kendi ünlüsüyle uyuşur (ban-a).
                let kaynak = if g.degisik_zamir || g.bilesik_govde {
                    &g.yuzey
                } else {
                    kok.okunus.as_deref().unwrap_or(&kok.kok)
                };
                let Some(mut b) = Baglam::kokten(kaynak, kok.oz.ters_uyum) else {
                    continue;
                };
                if g.unlu_ister == Some(true) || kok.okunus.is_none() {
                    b.son = g.yuzey.chars().last().unwrap_or(b.son);
                }
                let mut yol = Vec::new();
                let d0 = baslangic(kok, g.degisik_zamir, g.bilesik_govde);
                let h = Gecmis {
                    bos: true,
                    bilesik_govde: g.bilesik_govde,
                    ..Gecmis::default()
                };
                ara(d0, kok, b, h, kalan, &mut yol, &mut |ekler| {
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

fn ara(
    d: Durum,
    kok: &Kok,
    b: Baglam,
    h: Gecmis,
    kalan: &str,
    yol: &mut Vec<Ek>,
    bulundu: &mut dyn FnMut(Vec<Ek>),
) {
    if kalan.is_empty() && bitebilir(d) {
        bulundu(yol.clone());
    }
    let son_ek = yol.last().map_or("", |e| e.kimlik);
    let fiil = if h.fiilde {
        &yol[h.fiil_bas..]
    } else {
        &[][..]
    };
    let h_simdi = Gecmis {
        son_rel: son_ek == "Rel",
        son_ek,
        kuyruk: !kalan.is_empty(),
        kopula_yasak: fiil
            .iter()
            .any(|e| matches!(e.kimlik, "Past" | "Cond" | "Cop")),
        rivayet: fiil
            .iter()
            .rev()
            .find(|e| matches!(e.kimlik, "Past" | "Narr" | "Cond"))
            .is_some_and(|e| e.kimlik == "Narr"),
        ..h
    };
    for (kimlik, kalip, sonraki) in gecisler(d, kok, h_simdi) {
        let mut sonraki_h = Gecmis {
            sifatli: h.sifatli || sonraki == Durum::RelSifat,
            ..h
        };
        match sonraki {
            Durum::Cogul => sonraki_h.cogul_grup = true,
            Durum::RelSifat => sonraki_h.cogul_grup = false,
            Durum::ZP1sg => sonraki_h.zamir_p = "P1sg",
            Durum::ZP2sg => sonraki_h.zamir_p = "P2sg",
            Durum::ZP1pl => sonraki_h.zamir_p = "P1pl",
            Durum::ZP2pl => sonraki_h.zamir_p = "P2pl",
            Durum::NFiil | Durum::PFiil => {
                sonraki_h.fiilde = true;
                sonraki_h.fiil_bas = yol.len();
                sonraki_h.zamir_fiil = sonraki == Durum::PFiil;
                sonraki_h.fiil_once = son_ek;
            }
            _ => {}
        }
        // Boş kalıp (A3sg, Pnon gibi) ya da ünlüden sonra düşen tek ünlülü ek (ki + I):
        // Zemberek'te ikisi de yüzeysiz geçiştir.
        let yuzey = if kalip.is_empty() {
            String::new()
        } else {
            dok(kalip, b)
        };
        if yuzey.is_empty() {
            ara(sonraki, kok, b, sonraki_h, kalan, yol, bulundu);
            continue;
        }
        if !kalan.starts_with(&yuzey) {
            continue;
        }
        yol.push(Ek {
            kimlik,
            yuzey: yuzey.clone(),
        });
        let sonraki_h = Gecmis {
            bos: false,
            ..sonraki_h
        };
        ara(
            sonraki,
            kok,
            b.ilerle(&yuzey),
            sonraki_h,
            &kalan[yuzey.len()..],
            yol,
            bulundu,
        );
        yol.pop();
    }
}
