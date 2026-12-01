//! Feature-gated (`ud`) Universal Dependencies zero-copy lemma model (`kokek-ud-data`, CC BY-SA 4.0).

use std::sync::OnceLock;

use crate::automaton::Analysis;
use crate::disambig::kkm1::KKM1_HEADER_SIZE;
use crate::disambig::{Cumle, LEMMA_SCHEMA_HASH, ModelKind, QuantizedModel, ozellikler_lemma};
use crate::error::{KokekError, Result};
use crate::lexicon::LexiconView;

// Compile-time structural guard on the embedded binary image from `kokek-ud-data`.
const _: () = {
    let b = kokek_ud_data::LEMMA_KKM1;
    assert!(b.len() >= KKM1_HEADER_SIZE);
    assert!(b[0] == b'K' && b[1] == b'K' && b[2] == b'M' && b[3] == b'1');
    assert!(b[4] == 1 && b[5] == 0);
    assert!(b[6] == ModelKind::Lemma as u8);
};

/// Fallible zero-copy accessor for the embedded `kokek-ud-data` `lemma.kkm1` model.
pub(crate) fn try_embedded_lemma() -> Result<&'static QuantizedModel> {
    static EMBEDDED: OnceLock<Result<QuantizedModel>> = OnceLock::new();
    let res = EMBEDDED.get_or_init(|| {
        QuantizedModel::from_static_verified(
            kokek_ud_data::LEMMA_KKM1,
            ModelKind::Lemma,
            LEMMA_SCHEMA_HASH,
        )
    });
    match res {
        Ok(model) => Ok(model),
        Err(_) => match QuantizedModel::from_static_verified(
            kokek_ud_data::LEMMA_KKM1,
            ModelKind::Lemma,
            LEMMA_SCHEMA_HASH,
        ) {
            Err(err) => Err(err),
            Ok(_) => Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "embedded lemma model initialization failed",
            }),
        },
    }
}

/// Gömülü sıfır kopyalı UD lemma modeli (`data/lemma.kkm1`, CC BY-SA 4.0).
#[inline]
pub(crate) fn lemma_modeli() -> &'static QuantizedModel {
    static EMPTY: OnceLock<QuantizedModel> = OnceLock::new();
    match try_embedded_lemma() {
        Ok(model) => model,
        Err(_) => EMPTY.get_or_init(|| QuantizedModel::empty(ModelKind::Lemma)),
    }
}

/// Cümledeki her kelime için UD lemma adaylarından en olası olanı seçer.
pub(crate) fn cumle_lemma(
    kelimeler: &[&str],
    adaylar: Vec<Vec<Analysis>>,
    lex: LexiconView<'_>,
    model: &QuantizedModel,
) -> Vec<Option<Analysis>> {
    let mut c = Cumle::new(kelimeler);
    c.turleri_kur_sozluk(&adaylar, lex);
    let secilen = model.sec_ile(&c, &adaylar, ozellikler_lemma);
    adaylar
        .into_iter()
        .zip(secilen)
        .map(|(mut a, s)| s.map(|s| a.swap_remove(s)))
        .collect()
}
