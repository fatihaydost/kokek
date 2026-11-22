//! Feature-gated (`ud`) Universal Dependencies UPOS model (`data/upos.bin`, CC BY-SA 4.0)
//! and full sentence reading (`Okuma`).

use std::sync::OnceLock;

use crate::automaton::Analiz;
use crate::disambig::{Cumle, Model, secim_modeli};
use crate::lexicon::HizliMap;

pub use crate::disambig::{UPOS, UposModel, ozellikler_lemma, upos_anahtar, upos_ozellikleri};

use super::lemma::lemma_modeli;
use super::{lemma_adaylari, upos_uyumlu_sec};

/// `Cozumleyici::cumle_tam` sonucu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Okuma {
    /// UPOS'la uyumlu çözümleme (kök en derin sözlük kökü); çözülemeyen kelimede `None`.
    pub analiz: Option<Analiz>,
    /// UD tarzı lemma adayı (`kok` alanı lemmadır).
    pub lemma: Option<Analiz>,
    pub upos: &'static str,
}

/// Gömülü UPOS modeli (`data/upos.bin`, CC BY-SA 4.0).
pub(crate) fn upos_modeli() -> &'static UposModel {
    static MODEL: OnceLock<UposModel> = OnceLock::new();
    MODEL.get_or_init(|| {
        UposModel::modelden(&Model::baytlardan(include_bytes!(
            "../../../../data/upos.bin"
        )))
    })
}

fn okumalar_olustur(
    c: &Cumle<'_>,
    kok: Vec<Option<Analiz>>,
    hizalama_adaylari: Vec<Vec<Analiz>>,
    lemma: Vec<Vec<Analiz>>,
) -> Vec<Okuma> {
    let ls = lemma_modeli().sec_ile(c, &lemma, ozellikler_lemma);
    let up = upos_modeli().sec(c, &kok);
    kok.into_iter()
        .zip(hizalama_adaylari)
        .zip(lemma.into_iter().zip(ls))
        .zip(up)
        .map(|(((k, ad), (mut l, s)), y)| {
            let upos = UPOS[y];
            let analiz = k.map(|k| upos_uyumlu_sec(k, ad, upos));
            Okuma {
                analiz,
                lemma: s.map(|s| l.swap_remove(s)),
                upos,
            }
        })
        .collect()
}

/// Normal (`Strict`) tam cümle okuması (kök + UD lemma + UPOS).
pub(crate) fn cumle_tam_sec(
    kelimeler: &[&str],
    adaylar: Vec<Vec<Analiz>>,
    ek_sozluk: Option<&HizliMap<u64, u32>>,
) -> Vec<Okuma> {
    let lemma: Vec<Vec<Analiz>> = kelimeler
        .iter()
        .zip(&adaylar)
        .map(|(w, a)| lemma_adaylari(w, a))
        .collect();
    let mut c = Cumle::new(kelimeler);
    c.turleri_kur_ek(&lemma, ek_sozluk); // aday türleri lemma ve UPOS modellerinin girdisi
    let ks = secim_modeli().sec(&c, &adaylar);
    let kok: Vec<Option<Analiz>> = adaylar
        .iter()
        .zip(&ks)
        .map(|(a, k)| k.map(|k| a[k].clone()))
        .collect();
    okumalar_olustur(&c, kok, adaylar, lemma)
}

/// Onarılmış yüzeyler ve önceden seçilmiş kök dizinleri üzerinden tam cümle okuması.
pub(crate) fn cumle_tam_esnek_sec(
    dilimler: &[&str],
    adaylar: &[Vec<Analiz>],
    ks: &[Option<usize>],
    uyumlu_adaylar: Vec<Vec<Analiz>>,
    ek_sozluk: Option<&HizliMap<u64, u32>>,
) -> Vec<Okuma> {
    let lemma: Vec<Vec<Analiz>> = dilimler
        .iter()
        .zip(&uyumlu_adaylar)
        .map(|(w, a)| lemma_adaylari(w, a))
        .collect();
    let mut c = Cumle::new(dilimler);
    c.turleri_kur_ek(&lemma, ek_sozluk);
    let kok: Vec<Option<Analiz>> = adaylar
        .iter()
        .zip(ks)
        .map(|(a, k)| k.map(|k| a[k].clone()))
        .collect();
    okumalar_olustur(&c, kok, uyumlu_adaylar, lemma)
}
