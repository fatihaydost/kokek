//! Offline training hooks isolated behind `#[cfg(feature = "train-hooks")]` for `kokek-train`.

use crate::automaton::Analysis;
use crate::lexicon::HizliMap;

use super::context::Cumle;
use super::features::{ozellikler_l3_aday, ozellikler_seviye};
use super::model::Model;
pub use super::viterbi::{V3AdayOzeti, v3_gecis_anahtarlar, v3_tekli_anahtarlar};

/// Ortalamalı perceptron eğiticisi: w ağırlık, u adım ağırlıklı toplam; ortalama = w - u / c.
#[derive(Default)]
pub struct Egitici {
    pub w: HizliMap<u64, f32>,
    pub u: HizliMap<u64, f32>,
    pub c: f32,
}

impl Egitici {
    pub fn guncelle(&mut self, f: impl IntoIterator<Item = u64>, d: f32) {
        for k in f {
            *self.w.entry(k).or_default() += d;
            *self.u.entry(k).or_default() += self.c * d;
        }
    }

    pub fn model(&self) -> Model {
        let mut m = Model::default();
        for (k, w) in &self.w {
            let a = w - self.u[k] / self.c.max(1.0);
            if a != 0.0 {
                m.agirlik.insert(*k, a);
            }
        }
        m
    }
}

/// Özellik grubu ablasyonu için kademeli özellik çıkarımı (`seviye` 1..=5).
#[doc(hidden)]
pub fn ozellikler_ablasyon(
    seviye: u8,
    c: &Cumle,
    i: usize,
    a: &Analysis,
    onceki: Option<&Analysis>,
    f: &mut Vec<u64>,
) {
    ozellikler_seviye(seviye, c, i, a, onceki, f);
}

/// J7 dev şablon seçimi için `AdayBaglami`'sız L3+ek aday özellik çıkarımı.
/// `bayraklar`: bit 0 = `h(63,64)`, bit 1 = `h(65)`, bit 2 = `h(58)` (yalnız cümle sonu).
#[doc(hidden)]
pub fn ozellikler_j7_aday(
    bayraklar: u8,
    c: &Cumle,
    i: usize,
    a: &Analysis,
    onceki: Option<&Analysis>,
    f: &mut Vec<u64>,
) {
    ozellikler_l3_aday(bayraklar, c, i, a, onceki, f);
}
