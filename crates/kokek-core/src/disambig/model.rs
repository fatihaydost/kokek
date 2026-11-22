//! Disambiguation weight tables (`Model`, `UposModel`) and zero-copy embedded `KKM1` loader.

use std::sync::OnceLock;

use crate::automaton::Analysis;
use crate::error::{KokekError, Result};
use crate::lexicon::HizliMap;
use crate::lexicon::binutil::AlignedBytes;

use super::context::Cumle;
use super::features::{BAS, UPOS, upos_ozellikleri};
use super::kkm1::{
    ANALYSIS_SCHEMA_HASH, KKM1_HEADER_SIZE, ModelKind, QuantType, QuantizedModel,
    QuantizedUposModel,
};

/// Static 8-byte aligned embedded `data/secim.kkm1` image (MIT TrMor2018, zero heap allocs).
static EMBEDDED_SECIM_BYTES: AlignedBytes<{ include_bytes!("../../../../data/secim.kkm1").len() }> =
    AlignedBytes(*include_bytes!("../../../../data/secim.kkm1"));

// Compile-time structural guard on the embedded binary image.
const _: () = {
    let b = EMBEDDED_SECIM_BYTES.as_bytes();
    assert!(b.len() >= KKM1_HEADER_SIZE);
    assert!(b[0] == b'K' && b[1] == b'K' && b[2] == b'M' && b[3] == b'1');
    assert!(b[4] == 1 && b[5] == 0);
    assert!(b[6] == ModelKind::Analysis as u8);
};

/// Özellik ağırlıkları (özellik hash'i → ağırlık; eğitim ve dışa aktarım için).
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

/// Fallible zero-copy accessor for the embedded `data/secim.kkm1` model.
pub(crate) fn try_embedded_secim() -> Result<&'static QuantizedModel> {
    static EMBEDDED: OnceLock<Result<QuantizedModel>> = OnceLock::new();
    let res = EMBEDDED.get_or_init(|| {
        QuantizedModel::from_static_verified(
            EMBEDDED_SECIM_BYTES.as_bytes(),
            ModelKind::Analysis,
            ANALYSIS_SCHEMA_HASH,
        )
    });
    match res {
        Ok(model) => Ok(model),
        Err(_) => match QuantizedModel::from_static_verified(
            EMBEDDED_SECIM_BYTES.as_bytes(),
            ModelKind::Analysis,
            ANALYSIS_SCHEMA_HASH,
        ) {
            Err(err) => Err(err),
            Ok(_) => Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "embedded analysis model initialization failed",
            }),
        },
    }
}

/// Gömülü sıfır kopyalı seçim modeli (`data/secim.kkm1`, O(1) yükleme, 0 B yığın ayırması).
#[inline]
pub(crate) fn secim_modeli() -> &'static QuantizedModel {
    static EMPTY: OnceLock<QuantizedModel> = OnceLock::new();
    match try_embedded_secim() {
        Ok(model) => model,
        Err(_) => EMPTY.get_or_init(|| QuantizedModel::empty(ModelKind::Analysis)),
    }
}

/// UPOS modeli: özellik başına (etiket, ağırlık) listesi; eğitim/değerlendirme için.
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
    pub fn sec(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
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

impl QuantizedUposModel {
    /// Soldan sağa sıfır kopyalı UPOS seçimi (`data/upos.kkm1`); `kok` kök modelinin seçimleri,
    /// `c.turler` hazır olmalı. `I16Linear` modunda saf `i32` biriktirme kullanır.
    pub fn sec(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        let reader = self.as_reader();
        let (mut t1, mut t2) = (BAS, BAS);
        let mut f = Vec::new();
        let mut v = Vec::with_capacity(kok.len());
        match reader.header().quant_type {
            QuantType::I16Linear => {
                for (i, a) in kok.iter().enumerate() {
                    upos_ozellikleri(c, i, a.as_ref(), t1, t2, &mut f);
                    let mut s = [0i32; UPOS.len()];
                    for &k in &f {
                        reader.accumulate_i32(k, &mut s);
                    }
                    let en = (0..UPOS.len()).fold(0, |e, y| if s[y] > s[e] { y } else { e });
                    v.push(en);
                    (t1, t2) = (en as u64 + 1, t1);
                }
            }
            QuantType::F32 => {
                for (i, a) in kok.iter().enumerate() {
                    upos_ozellikleri(c, i, a.as_ref(), t1, t2, &mut f);
                    let mut s = [0f32; UPOS.len()];
                    for &k in &f {
                        reader.visit_feature(k, |y, w| {
                            if let Some(slot) = s.get_mut(y as usize) {
                                *slot += w;
                            }
                        });
                    }
                    let en = (0..UPOS.len()).fold(0, |e, y| if s[y] > s[e] { y } else { e });
                    v.push(en);
                    (t1, t2) = (en as u64 + 1, t1);
                }
            }
        }
        v
    }
}
