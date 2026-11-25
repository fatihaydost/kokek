//! Feature-gated (`ud`) Universal Dependencies zero-copy UPOS model (`data/upos.kkm1`,
//! CC BY-SA 4.0) and full sentence reading ([`Reading`]).

use std::sync::OnceLock;

use crate::automaton::Analysis;
use crate::disambig::kkm1::KKM1_HEADER_SIZE;
use crate::disambig::{Cumle, ModelKind, QuantizedModel, QuantizedUposModel, UPOS_SCHEMA_HASH};
use crate::error::{KokekError, Result};
use crate::lexicon::LexiconView;
use crate::lexicon::binutil::AlignedBytes;
use crate::types::UposTag;

pub use crate::disambig::{
    UPOS, UPOS_VITERBI_BEAM, UposModel, ozellikler_lemma, upos_anahtar, upos_ozellikleri,
    upos_ozellikleri_emisyon, upos_ozellikleri_gecis1, upos_ozellikleri_gecis2,
};

use super::{lemma_adaylari, lemma_adaylari_pos_koru, upos_uyumlu_sec};

/// Static 8-byte aligned embedded `data/upos.kkm1` image (CC BY-SA 4.0, zero heap allocs).
static EMBEDDED_UPOS_BYTES: AlignedBytes<{ include_bytes!("../../../../data/upos.kkm1").len() }> =
    AlignedBytes(*include_bytes!("../../../../data/upos.kkm1"));

// Compile-time structural guard on the embedded binary image.
const _: () = {
    let b = EMBEDDED_UPOS_BYTES.as_bytes();
    assert!(b.len() >= KKM1_HEADER_SIZE);
    assert!(b[0] == b'K' && b[1] == b'K' && b[2] == b'M' && b[3] == b'1');
    assert!(b[4] == 1 && b[5] == 0);
    assert!(b[6] == ModelKind::Upos as u8);
};

/// Full sentence reading returned by [`crate::Analyzer::disambiguate_full`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Reading {
    /// UPOS-aligned morphological analysis (deepest dictionary root); `None` when unanalyzable.
    pub analysis: Option<Analysis>,
    /// UD-style lexicalized lemma candidate (`root` holds the UD lemma).
    pub lemma: Option<Analysis>,
    /// Universal Dependencies v2 part-of-speech tag.
    pub upos: UposTag,
}

/// Backward-compatible Turkish type alias for [`Reading`].
pub type Okuma = Reading;

/// Fallible zero-copy accessor for the embedded `data/upos.kkm1` model.
pub(crate) fn try_embedded_upos() -> Result<&'static QuantizedUposModel> {
    static EMBEDDED: OnceLock<Result<QuantizedUposModel>> = OnceLock::new();
    let res = EMBEDDED.get_or_init(|| {
        QuantizedUposModel::from_static_verified(EMBEDDED_UPOS_BYTES.as_bytes(), UPOS_SCHEMA_HASH)
    });
    match res {
        Ok(model) => Ok(model),
        Err(_) => match QuantizedUposModel::from_static_verified(
            EMBEDDED_UPOS_BYTES.as_bytes(),
            UPOS_SCHEMA_HASH,
        ) {
            Err(err) => Err(err),
            Ok(_) => Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "embedded UPOS model initialization failed",
            }),
        },
    }
}

/// Gömülü sıfır kopyalı UPOS modeli (`data/upos.kkm1`, CC BY-SA 4.0).
#[inline]
pub(crate) fn upos_modeli() -> &'static QuantizedUposModel {
    static EMPTY: OnceLock<QuantizedUposModel> = OnceLock::new();
    match try_embedded_upos() {
        Ok(model) => model,
        Err(_) => EMPTY.get_or_init(QuantizedUposModel::empty),
    }
}

fn okumalar_olustur(
    c: &Cumle<'_>,
    kok: Vec<Option<Analysis>>,
    hizalama_adaylari: Vec<Vec<Analysis>>,
    lemma: Vec<Vec<Analysis>>,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
) -> Vec<Reading> {
    let ls = lemma_model.sec_ile(c, &lemma, ozellikler_lemma);
    let up = upos_model.sec(c, &kok);
    kok.into_iter()
        .zip(hizalama_adaylari)
        .zip(lemma.into_iter().zip(ls))
        .zip(up)
        .map(|(((k, ad), (mut l, s)), y)| {
            let upos = UposTag::from_index(y).unwrap_or(UposTag::X);
            let analysis = k.map(|k| upos_uyumlu_sec(k, ad, upos));
            Reading {
                analysis,
                lemma: s.map(|s| l.swap_remove(s)),
                upos,
            }
        })
        .collect()
}

/// Normal (`Strict`) tam cümle okuması (kök + UD lemma + UPOS).
pub(crate) fn cumle_tam_sec(
    kelimeler: &[&str],
    adaylar: Vec<Vec<Analysis>>,
    lex: LexiconView<'_>,
    analysis_model: &QuantizedModel,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
) -> Vec<Reading> {
    let lemma: Vec<Vec<Analysis>> = kelimeler
        .iter()
        .zip(&adaylar)
        .map(|(w, a)| lemma_adaylari(w, a))
        .collect();
    let mut c = Cumle::new(kelimeler);
    c.turleri_kur_sozluk(&lemma, lex); // aday türleri lemma ve UPOS modellerinin girdisi
    let ks = analysis_model.sec(&c, &adaylar);
    let kok: Vec<Option<Analysis>> = adaylar
        .iter()
        .zip(&ks)
        .map(|(a, k)| k.map(|k| a[k].clone()))
        .collect();
    okumalar_olustur(&c, kok, adaylar, lemma, lemma_model, upos_model)
}

/// Onarılmış yüzeyler ve önceden seçilmiş kök dizinleri üzerinden tam cümle okuması.
pub(crate) fn cumle_tam_esnek_sec(
    dilimler: &[&str],
    adaylar: &[Vec<Analysis>],
    ks: &[Option<usize>],
    uyumlu_adaylar: Vec<Vec<Analysis>>,
    lex: LexiconView<'_>,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
) -> Vec<Reading> {
    let lemma: Vec<Vec<Analysis>> = dilimler
        .iter()
        .zip(&uyumlu_adaylar)
        .map(|(w, a)| lemma_adaylari(w, a))
        .collect();
    let mut c = Cumle::new(dilimler);
    c.turleri_kur_sozluk(&lemma, lex);
    let kok: Vec<Option<Analysis>> = adaylar
        .iter()
        .zip(ks)
        .map(|(a, k)| k.map(|k| a[k].clone()))
        .collect();
    okumalar_olustur(&c, kok, uyumlu_adaylar, lemma, lemma_model, upos_model)
}

fn okumalar_olustur_ayri_baglam(
    c_upos: &Cumle<'_>,
    c_lemma: &Cumle<'_>,
    kok: Vec<Option<Analysis>>,
    hizalama_adaylari: Vec<Vec<Analysis>>,
    lemma: Vec<Vec<Analysis>>,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
) -> Vec<Reading> {
    let ls = lemma_model.sec_ile(c_lemma, &lemma, ozellikler_lemma);
    let up = upos_model.sec(c_upos, &kok);
    kok.into_iter()
        .zip(hizalama_adaylari)
        .zip(lemma.into_iter().zip(ls))
        .zip(up)
        .map(|(((k, ad), (mut l, s)), y)| {
            let upos = UposTag::from_index(y).unwrap_or(UposTag::X);
            let analysis = k.map(|k| upos_uyumlu_sec(k, ad, upos));
            Reading {
                analysis,
                lemma: s.map(|s| l.swap_remove(s)),
                upos,
            }
        })
        .collect()
}

/// Seçmeli POS-korumalı lemma havuzuyla (`lemma_adaylari_pos_koru`) normal (`Strict`) tam cümle
/// okuması; `upos_model` mevcut `lemma_adaylari` bağlamını korur.
pub(crate) fn cumle_tam_sec_pos_koru(
    kelimeler: &[&str],
    adaylar: Vec<Vec<Analysis>>,
    lex: LexiconView<'_>,
    analysis_model: &QuantizedModel,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
) -> Vec<Reading> {
    let lemma_upos: Vec<Vec<Analysis>> = kelimeler
        .iter()
        .zip(&adaylar)
        .map(|(w, a)| lemma_adaylari(w, a))
        .collect();
    let lemma_pos: Vec<Vec<Analysis>> = kelimeler
        .iter()
        .zip(&adaylar)
        .map(|(w, a)| lemma_adaylari_pos_koru(w, a))
        .collect();
    let mut c_upos = Cumle::new(kelimeler);
    c_upos.turleri_kur_sozluk(&lemma_upos, lex);
    let mut c_lemma = Cumle::new(kelimeler);
    c_lemma.turleri_kur_sozluk(&lemma_pos, lex);
    let ks = analysis_model.sec(&c_upos, &adaylar);
    let kok: Vec<Option<Analysis>> = adaylar
        .iter()
        .zip(&ks)
        .map(|(a, k)| k.map(|k| a[k].clone()))
        .collect();
    okumalar_olustur_ayri_baglam(
        &c_upos,
        &c_lemma,
        kok,
        adaylar,
        lemma_pos,
        lemma_model,
        upos_model,
    )
}

/// Seçmeli POS-korumalı lemma havuzuyla (`lemma_adaylari_pos_koru`) esnek tam cümle okuması;
/// `upos_model` mevcut `lemma_adaylari` bağlamını korur.
pub(crate) fn cumle_tam_esnek_sec_pos_koru(
    dilimler: &[&str],
    adaylar: &[Vec<Analysis>],
    ks: &[Option<usize>],
    uyumlu_adaylar: Vec<Vec<Analysis>>,
    lex: LexiconView<'_>,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
) -> Vec<Reading> {
    let lemma_upos: Vec<Vec<Analysis>> = dilimler
        .iter()
        .zip(&uyumlu_adaylar)
        .map(|(w, a)| lemma_adaylari(w, a))
        .collect();
    let lemma_pos: Vec<Vec<Analysis>> = dilimler
        .iter()
        .zip(&uyumlu_adaylar)
        .map(|(w, a)| lemma_adaylari_pos_koru(w, a))
        .collect();
    let mut c_upos = Cumle::new(dilimler);
    c_upos.turleri_kur_sozluk(&lemma_upos, lex);
    let mut c_lemma = Cumle::new(dilimler);
    c_lemma.turleri_kur_sozluk(&lemma_pos, lex);
    let kok: Vec<Option<Analysis>> = adaylar
        .iter()
        .zip(ks)
        .map(|(a, k)| k.map(|k| a[k].clone()))
        .collect();
    okumalar_olustur_ayri_baglam(
        &c_upos,
        &c_lemma,
        kok,
        uyumlu_adaylar,
        lemma_pos,
        lemma_model,
        upos_model,
    )
}
