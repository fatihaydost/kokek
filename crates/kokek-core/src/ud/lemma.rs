//! Feature-gated (`ud`) Universal Dependencies lemma model (`data/lemma.bin`, CC BY-SA 4.0).

use std::sync::OnceLock;

use crate::automaton::Analiz;
use crate::disambig::{Cumle, Model, ozellikler_lemma};
use crate::lexicon::LexiconView;

/// Gömülü UD lemma modeli (`data/lemma.bin`, CC BY-SA 4.0).
pub(crate) fn lemma_modeli() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| Model::baytlardan(include_bytes!("../../../../data/lemma.bin")))
}

/// Cümledeki her kelime için UD lemma adaylarından en olası olanı seçer.
pub(crate) fn cumle_lemma(
    kelimeler: &[&str],
    adaylar: Vec<Vec<Analiz>>,
    lex: LexiconView<'_>,
) -> Vec<Option<Analiz>> {
    let mut c = Cumle::new(kelimeler);
    c.turleri_kur_sozluk(&adaylar, lex);
    let secilen = lemma_modeli().sec_ile(&c, &adaylar, ozellikler_lemma);
    adaylar
        .into_iter()
        .zip(secilen)
        .map(|(mut a, s)| s.map(|s| a.swap_remove(s)))
        .collect()
}
