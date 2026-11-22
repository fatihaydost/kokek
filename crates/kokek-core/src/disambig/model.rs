//! Disambiguation weight tables (`Model`, `UposModel`) and embedded model loader.

use std::sync::OnceLock;

use crate::automaton::Analiz;
use crate::lexicon::HizliMap;

use super::context::Cumle;
use super::features::{BAS, UPOS, upos_ozellikleri};

/// Özellik ağırlıkları (özellik hash'i → ağırlık).
#[derive(Default)]
pub struct Model {
    pub agirlik: HizliMap<u64, f32>,
}

impl Model {
    #[inline]
    pub(super) fn agirlik_oku(&self, anahtar: u64) -> f32 {
        self.agirlik.get(&anahtar).copied().unwrap_or(0.0)
    }

    pub fn skor(&self, f: &[u64]) -> f32 {
        f.iter().map(|&k| self.agirlik_oku(k)).sum()
    }

    /// İkili biçim: (u64 özellik, f32 ağırlık) çiftleri, küçük uçlu.
    #[cfg(feature = "train-hooks")]
    pub fn bayt(&self) -> Vec<u8> {
        let mut v: Vec<(u64, f32)> = self.agirlik.iter().map(|(k, w)| (*k, *w)).collect();
        v.sort_by_key(|x| x.0);
        let mut b = Vec::with_capacity(v.len() * 12);
        for (k, w) in v {
            b.extend(k.to_le_bytes());
            b.extend(w.to_le_bytes());
        }
        b
    }

    pub fn baytlardan(b: &[u8]) -> Model {
        let mut agirlik = HizliMap::default();
        agirlik.reserve(b.len() / 12);
        for p in b.as_chunks::<12>().0 {
            let k = u64::from_le_bytes([p[0], p[1], p[2], p[3], p[4], p[5], p[6], p[7]]);
            let w = f32::from_le_bytes([p[8], p[9], p[10], p[11]]);
            agirlik.insert(k, w);
        }
        Model { agirlik }
    }
}

/// Gömülü seçim modeli, ilk kullanımda yüklenir.
pub(crate) fn secim_modeli() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| Model::baytlardan(include_bytes!("../../../../data/secim.bin")))
}

/// UPOS modeli: özellik başına (etiket, ağırlık) listesi; her özellik tek aramayla okunur.
#[derive(Default)]
pub struct UposModel(HizliMap<u64, Vec<(u8, f32)>>);

impl UposModel {
    pub fn modelden(m: &Model) -> Self {
        let mut v = HizliMap::<u64, Vec<(u8, f32)>>::default();
        v.reserve(m.agirlik.len() / 2);
        for (&k, &w) in &m.agirlik {
            v.entry(k & !31).or_default().push(((k & 31) as u8, w));
        }
        UposModel(v)
    }

    /// Soldan sağa UPOS seçimi; `kok` kök modelinin seçimleri, `c.turler` hazır olmalı.
    pub fn sec(&self, c: &Cumle, kok: &[Option<Analiz>]) -> Vec<usize> {
        let (mut t1, mut t2) = (BAS, BAS);
        let mut f = Vec::new();
        let mut v = Vec::with_capacity(kok.len());
        for (i, a) in kok.iter().enumerate() {
            upos_ozellikleri(c, i, a.as_ref(), t1, t2, &mut f);
            let mut s = [0f32; UPOS.len()];
            for k in &f {
                for &(y, w) in self.0.get(&(k & !31)).map_or(&[][..], Vec::as_slice) {
                    if let Some(slot) = s.get_mut(y as usize) {
                        *slot += w;
                    }
                }
            }
            let en = (0..UPOS.len()).fold(0, |e, y| if s[y] > s[e] { y } else { e });
            v.push(en);
            (t1, t2) = (en as u64 + 1, t1);
        }
        v
    }
}
