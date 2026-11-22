//! Universal Dependencies (UD) helpers: rule-based POS compatibility and lemma candidate generation
//! (always compiled, zero weights), plus `#[cfg(feature = "ud")]` lemma and UPOS inference.

#[cfg(feature = "ud")]
pub mod lemma;
#[cfg(feature = "ud")]
pub mod upos;

#[cfg(feature = "ud")]
pub use upos::Okuma;

use crate::automaton::{Analiz, Ek, ek_son_turu, turetme_eki};
use crate::lexicon::Tur;
use crate::phonology::{harf_arasi_tiresiz, kesme_mi, kucult, sapkasiz};

/// UD ağaç bankalarında temel sayıya indirgenen sözlükleşmiş sıra ve üleştirme sayıları.
fn sayi_temel_koku(kok: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match kok {
        "sıfırıncı" => ("sıfır", "Ord", "ıncı"),
        "birinci" => ("bir", "Ord", "inci"),
        "ikinci" => ("iki", "Ord", "nci"),
        "üçüncü" => ("üç", "Ord", "üncü"),
        "dördüncü" => ("dört", "Ord", "üncü"),
        "beşinci" => ("beş", "Ord", "inci"),
        "altıncı" => ("altı", "Ord", "ncı"),
        "yedinci" => ("yedi", "Ord", "nci"),
        "sekizinci" => ("sekiz", "Ord", "inci"),
        "dokuzuncu" => ("dokuz", "Ord", "uncu"),
        "onuncu" => ("on", "Ord", "uncu"),
        "yirminci" => ("yirmi", "Ord", "nci"),
        "otuzuncu" => ("otuz", "Ord", "uncu"),
        "kırkıncı" => ("kırk", "Ord", "ıncı"),
        "ellinci" => ("elli", "Ord", "nci"),
        "altmışıncı" => ("altmış", "Ord", "ıncı"),
        "yetmişinci" => ("yetmiş", "Ord", "inci"),
        "sekseninci" => ("seksen", "Ord", "inci"),
        "doksanıncı" => ("doksan", "Ord", "ıncı"),
        "yüzüncü" => ("yüz", "Ord", "üncü"),
        "bininci" => ("bin", "Ord", "inci"),
        "milyonuncu" => ("milyon", "Ord", "uncu"),
        "milyarıncı" => ("milyar", "Ord", "ıncı"),
        "trilyonuncu" => ("trilyon", "Ord", "uncu"),
        "katrilyonuncu" => ("katrilyon", "Ord", "uncu"),
        "buçukuncu" => ("buçuk", "Ord", "uncu"),
        "sıfırar" => ("sıfır", "Dist", "ar"),
        "birer" => ("bir", "Dist", "er"),
        "ikişer" => ("iki", "Dist", "şer"),
        "üçer" => ("üç", "Dist", "er"),
        "dörder" => ("dört", "Dist", "er"),
        "beşer" => ("beş", "Dist", "er"),
        "altışar" => ("altı", "Dist", "şar"),
        "yedişer" => ("yedi", "Dist", "şer"),
        "sekizer" => ("sekiz", "Dist", "er"),
        "dokuzar" => ("dokuz", "Dist", "ar"),
        "onar" => ("on", "Dist", "ar"),
        "yirmişer" => ("yirmi", "Dist", "şer"),
        "otuzar" => ("otuz", "Dist", "ar"),
        "kırkar" => ("kırk", "Dist", "ar"),
        "ellişer" => ("elli", "Dist", "şer"),
        "altmışar" => ("altmış", "Dist", "ar"),
        "yetmişer" => ("yetmiş", "Dist", "er"),
        "seksener" => ("seksen", "Dist", "er"),
        "doksanar" => ("doksan", "Dist", "ar"),
        "yüzer" => ("yüz", "Dist", "er"),
        "biner" => ("bin", "Dist", "er"),
        "milyonar" => ("milyon", "Dist", "ar"),
        "milyarar" => ("milyar", "Dist", "ar"),
        "trilyonar" => ("trilyon", "Dist", "ar"),
        "katrilyonar" => ("katrilyon", "Dist", "ar"),
        "buçukar" => ("buçuk", "Dist", "ar"),
        _ => return None,
    })
}

/// `kelime`nin lemma adayları (bkz. `Cozumleyici::lemma_adaylari`).
pub(crate) fn lemma_adaylari(kelime: &str, analizler: &[Analiz]) -> Vec<Analiz> {
    let duz: String = sapkasiz(&kucult(kelime))
        .chars()
        .filter(|&c| !kesme_mi(c))
        .collect();
    let duz_tiresiz = harf_arasi_tiresiz(&duz);
    let govde_kaynagi = duz_tiresiz.as_deref().unwrap_or(&duz);
    let mut v: Vec<Analiz> = Vec::new();
    let ekle = |a: Analiz, v: &mut Vec<Analiz>| {
        if !v.iter().any(|b| b.kok == a.kok && b.ekler == a.ekler) {
            v.push(a);
        }
    };
    for a in analizler {
        ekle(a.clone(), &mut v);
        if a.tur == Tur::Soru {
            ekle(
                Analiz {
                    kok: "mi".into(),
                    ..a.clone()
                },
                &mut v,
            );
        }
        if let Some((temel, kimlik, yuzey)) = sayi_temel_koku(&a.kok) {
            let mut ekler = Vec::with_capacity(a.ekler.len() + 1);
            ekler.push(Ek {
                kimlik,
                yuzey: yuzey.into(),
            });
            ekler.extend(a.ekler.iter().cloned());
            ekle(
                Analiz {
                    kok: temel.into(),
                    lemma: temel.into(),
                    tur: Tur::Sayi,
                    ekler,
                },
                &mut v,
            );
        }
        if matches!(a.kok.as_str(), "camii" | "sanayii" | "bayii") {
            let temel = &a.kok[..a.kok.len() - 1];
            let mut ekler = Vec::with_capacity(a.ekler.len() + 1);
            ekler.push(Ek {
                kimlik: "P3sg",
                yuzey: "i".into(),
            });
            let mut ek_gezici = a.ekler.iter();
            if let Some(ilk) = ek_gezici.next() {
                if ilk.kimlik == "P2sg" && ilk.yuzey == "n" {
                    if let Some(ikinci) = ek_gezici.next() {
                        ekler.push(Ek {
                            kimlik: ikinci.kimlik,
                            yuzey: format!("n{}", ikinci.yuzey),
                        });
                    } else {
                        ekler.push(ilk.clone());
                    }
                } else {
                    ekler.push(ilk.clone());
                }
                ekler.extend(ek_gezici.cloned());
            }
            ekle(
                Analiz {
                    kok: temel.into(),
                    lemma: temel.into(),
                    tur: Tur::Isim,
                    ekler,
                },
                &mut v,
            );
        }
        let ek_uz: usize = a.ekler.iter().map(|e| e.yuzey.len()).sum();
        let Some(govde) = govde_kaynagi.get(..govde_kaynagi.len().saturating_sub(ek_uz)) else {
            continue;
        };
        let mut onek = govde.to_string();
        let mut guncel_tur = a.tur;
        for (j, e) in a.ekler.iter().enumerate() {
            guncel_tur = ek_son_turu(guncel_tur, e.kimlik);
            onek.push_str(&e.yuzey);
            if !turetme_eki(e.kimlik) || e.yuzey.is_empty() {
                continue;
            }
            let mut l = onek.clone();
            if l.ends_with('ğ') {
                l.pop();
                l.push('k');
            }
            ekle(
                Analiz {
                    kok: l,
                    tur: guncel_tur,
                    ekler: a.ekler[j + 1..].to_vec(),
                    ..a.clone()
                },
                &mut v,
            );
        }
    }
    if !duz.is_empty() && duz.chars().all(char::is_alphabetic) {
        let tur = analizler.first().map_or(Tur::OzelIsim, Analiz::son_tur);
        ekle(
            Analiz {
                kok: duz.clone(),
                lemma: duz,
                tur,
                ekler: Vec::new(),
            },
            &mut v,
        );
    } else if v.is_empty() && kelime.chars().any(char::is_alphanumeric) {
        let kucuk = sapkasiz(&kucult(kelime));
        let yedek = match kucuk.split_once(kesme_mi) {
            Some((on, _)) if !on.is_empty() => on.to_string(),
            _ => duz,
        };
        if !yedek.is_empty() {
            let tur = if yedek.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                Tur::Sayi
            } else {
                Tur::OzelIsim
            };
            v.push(Analiz {
                kok: yedek.clone(),
                lemma: yedek,
                tur,
                ekler: Vec::new(),
            });
        }
    }
    v
}

/// Seçilen kök analizini UPOS etiketiyle hizalar: önce türemiş son türe (`son_tur`), bulunamazsa
/// sözlük kök türüne (`tur`) bakar; halihazırda uyumluysa seçilen analizi bozmaz.
#[cfg(any(feature = "ud", test))]
pub(crate) fn upos_uyumlu_sec(k: Analiz, ad: Vec<Analiz>, upos: &str) -> Analiz {
    if tur_uyumlu(k.son_tur(), upos) {
        k
    } else if let Some(u) = ad
        .iter()
        .find(|a| a.kok == k.kok && tur_uyumlu(a.son_tur(), upos))
    {
        u.clone()
    } else if tur_uyumlu(k.tur, upos) {
        k
    } else {
        ad.into_iter()
            .find(|a| a.kok == k.kok && tur_uyumlu(a.tur, upos))
            .unwrap_or(k)
    }
}

/// Sözlük türü UPOS etiketiyle uyumlu mu.
pub fn tur_uyumlu(t: Tur, upos: &str) -> bool {
    match upos {
        "NOUN" => t == Tur::Isim,
        "PROPN" => t == Tur::OzelIsim,
        "ADJ" => t == Tur::Sifat,
        "VERB" | "AUX" => t == Tur::Fiil,
        "ADV" => t == Tur::Zarf,
        "PRON" => matches!(t, Tur::Zamir(_)),
        "NUM" => t == Tur::Sayi,
        "ADP" => t == Tur::Edat,
        "CCONJ" | "SCONJ" => t == Tur::Baglac,
        "DET" => t == Tur::Belirleyici,
        "INTJ" => t == Tur::Unlem,
        "PART" => t == Tur::Soru,
        _ => false,
    }
}
