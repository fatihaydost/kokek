//! Exact Viterbi and greedy sequence decoders shared cleanly between zero-copy
//! [`QuantizedModel`] (`KKM1`) and mutable training [`Model`] (`HashMap`) via a monomorphized
//! `ScoreTable` trait (zero dynamic dispatch, integer `i32` inner loops for `I16Linear`).

use crate::automaton::{Analysis, MorphemeId};
use crate::lexicon::{Pos, PronounKind, fx, tur_no};

use super::context::{Cumle, KonumBaglami};
use super::features::{
    BAS, EKSIZ, OzellikFn, UPOS, UposCumleOzeti, UposEmitBuf, h, ozellikler,
    upos_emisyon_v2_context_stack, upos_emisyon_v2_stack, upos_emisyon_v2_ve_ozet,
    upos_gecis1_v2_dizi, upos_gecis2_dizi, upos_ozellikleri_v2,
};
#[cfg(feature = "ud")]
use super::features::{LemmaKonumBaglami, ozellikler_lemma_hizli};
use super::kkm1::{
    Kkm1ScalarReader, Kkm1UposReader, QuantType, QuantizedModel, QuantizedUposModel, RadixIndex,
};
use super::model::{Model, UposModel};

const CARPAN: u64 = 0x51_7c_c1_b7_27_22_0a_95;

/// Enum-based, precomputed-hash equivalent of `SecimAdayOzeti` (0 runtime morpheme string hashing
/// and 0 string comparisons; bit-identical to `features::SecimAdayOzeti::cikar`).
#[derive(Clone, Copy)]
pub(crate) struct FastAdayOzeti {
    t: u64,
    r: u64,
    son: u64,
    dizi: u64,
    st: u64,
    cek: u64,
    ek_say: u64,
    tamlayan: u64,
}

impl FastAdayOzeti {
    #[inline]
    pub(crate) fn cikar(a: &Analysis) -> Self {
        use MorphemeId::*;
        let t = tur_no(a.pos);
        let r = fx(&a.root);
        let mut dizi = 0u64;
        let mut st_pos = a.pos;
        let mut cogul = 0u64;
        let mut iyelik = 0u64;
        let mut onceki = Zero;
        for e in &a.morphemes {
            let id = e.id;
            let h_id = id.fx_hash();
            dizi = (dizi.rotate_left(5) ^ h_id).wrapping_mul(CARPAN);
            match id {
                Become | Acquire | Caus | Pass | Able | Unable | EverSince | Repeat | Almost
                | Hastily | Stay | Start => {
                    st_pos = Pos::Verb;
                    cogul = 0;
                    iyelik = 0;
                }
                Inf1 | Inf2 | Inf3 | ActOf | NotState | Ness | Dim | Agt => {
                    st_pos = Pos::Noun;
                    cogul = 0;
                    iyelik = 0;
                }
                With | Without | FitFor | JustLike | Related | PastPart | FutPart | NarrPart
                | AorPart | PresPart | FeelLike => {
                    st_pos = Pos::Adjective;
                    cogul = 0;
                    iyelik = 0;
                }
                Rel => {
                    st_pos = if onceki == Gen && !matches!(a.pos, Pos::Pronoun(_)) {
                        Pos::Pronoun(PronounKind::Other)
                    } else {
                        Pos::Adjective
                    };
                    cogul = 0;
                    iyelik = 0;
                }
                Ly
                | While
                | When
                | SinceDoingSo
                | ByDoingSo
                | Adamantly
                | AfterDoingSo
                | WithoutBeingAbleToHaveDoneSo
                | AsLongAs
                | WithoutHavingDoneSo => {
                    st_pos = Pos::Adverb;
                    cogul = 0;
                    iyelik = 0;
                }
                AsIf => {
                    if st_pos != Pos::Adjective {
                        st_pos = Pos::Adverb;
                    }
                    cogul = 0;
                    iyelik = 0;
                }
                A3pl if st_pos != Pos::Verb => {
                    if matches!(st_pos, Pos::Adjective | Pos::Numeral | Pos::Postposition) {
                        st_pos = Pos::Noun;
                    }
                    cogul = 1;
                }
                P1sg => iyelik = 1,
                P2sg => iyelik = 2,
                P3sg => iyelik = 3,
                P1pl => iyelik = 4,
                P2pl => iyelik = 5,
                P3pl => iyelik = 6,
                Acc | Dat | Loc | Abl | Gen | Ins | Equ => {
                    if matches!(st_pos, Pos::Adjective | Pos::Numeral | Pos::Postposition) {
                        st_pos = Pos::Noun;
                    }
                }
                _ => {}
            }
            onceki = id;
        }
        let st = tur_no(st_pos);
        let cek = (cogul << 4) | iyelik;
        let ek_say = a.morphemes.len().min(6) as u64;
        let (son, son_id) = match a.morphemes.last() {
            Some(e) => (e.id.fx_hash(), e.id),
            None => (EKSIZ, Zero),
        };
        let tamlayan = if son_id == Gen && !matches!(a.root.as_str(), "ben" | "sen" | "biz" | "siz")
        {
            2
        } else if matches!(a.pos, Pos::Noun | Pos::ProperNoun | Pos::Abbreviation)
            && matches!(st, 1..=3)
            && !matches!(iyelik, 1 | 2 | 4 | 5)
            && !matches!(son_id, Acc | Dat | Loc | Abl | Gen | Ins | Equ)
        {
            1
        } else {
            0
        };
        FastAdayOzeti {
            t,
            r,
            son,
            dizi,
            st,
            cek,
            ek_say,
            tamlayan,
        }
    }
}

/// Monomorphized weight-lookup & accumulation interface for Viterbi / greedy decoders.
pub(crate) trait ScoreTable {
    type Acc: Copy;

    fn acc_zero(&self) -> Self::Acc;
    fn acc_add(&self, acc: Self::Acc, key: u64) -> Self::Acc;
    fn acc_add_slice(&self, mut acc: Self::Acc, keys: &[u64]) -> Self::Acc {
        for &k in keys {
            acc = self.acc_add(acc, k);
        }
        acc
    }
    fn acc_finish(&self, acc: Self::Acc) -> f32;

    #[inline]
    fn score_slice(&self, features: &[u64]) -> f32 {
        let acc = self.acc_add_slice(self.acc_zero(), features);
        self.acc_finish(acc)
    }
}

impl ScoreTable for Model {
    type Acc = f32;

    #[inline(always)]
    fn acc_zero(&self) -> f32 {
        0.0
    }

    #[inline(always)]
    fn acc_add(&self, acc: f32, key: u64) -> f32 {
        acc + self.agirlik_oku(key)
    }

    #[inline(always)]
    fn acc_finish(&self, acc: f32) -> f32 {
        acc
    }
}

/// Zero-overhead `I16Linear` adapter accumulating exact `i32` sums and multiplying by `scale` once.
#[derive(Clone, Copy)]
struct Kkm1I16<'a> {
    index: RadixIndex<'a>,
    scale: f32,
}

impl ScoreTable for Kkm1I16<'_> {
    type Acc = i32;

    #[inline(always)]
    fn acc_zero(&self) -> i32 {
        0
    }

    #[inline(always)]
    fn acc_add(&self, acc: i32, key: u64) -> i32 {
        acc + i32::from(self.index.get_quantized(key))
    }

    #[inline(always)]
    fn acc_add_slice(&self, acc: i32, keys: &[u64]) -> i32 {
        acc + self.index.sum_quantized(keys)
    }

    #[inline(always)]
    fn acc_finish(&self, acc: i32) -> f32 {
        (acc as f32) * self.scale
    }
}

/// Zero-weight fallback table for empty models.
struct EmptyTable;

impl ScoreTable for EmptyTable {
    type Acc = i32;

    #[inline(always)]
    fn acc_zero(&self) -> i32 {
        0
    }

    #[inline(always)]
    fn acc_add(&self, _acc: i32, _key: u64) -> i32 {
        0
    }

    #[inline(always)]
    fn acc_add_slice(&self, _acc: i32, _keys: &[u64]) -> i32 {
        0
    }

    #[inline(always)]
    fn acc_finish(&self, _acc: i32) -> f32 {
        0.0
    }
}

/// Exact `F32` `KKM1` adapter.
#[derive(Clone, Copy)]
struct Kkm1F32<'a>(Kkm1ScalarReader<'a>);

impl ScoreTable for Kkm1F32<'_> {
    type Acc = f32;

    #[inline(always)]
    fn acc_zero(&self) -> f32 {
        0.0
    }

    #[inline(always)]
    fn acc_add(&self, acc: f32, key: u64) -> f32 {
        acc + self.0.get_f32(key)
    }

    #[inline(always)]
    fn acc_finish(&self, acc: f32) -> f32 {
        acc
    }
}

fn geri_coz_duz(
    bitis: usize,
    bas: usize,
    dp: &[f32],
    geri_iz: &[usize],
    iz_bas: &[usize],
    cikti: &mut [Option<usize>],
) {
    if dp.is_empty() {
        return;
    }
    let mut en_k = 0usize;
    let mut en_s = dp[0];
    for (k, &s) in dp.iter().enumerate().skip(1) {
        if s > en_s {
            en_s = s;
            en_k = k;
        }
    }
    let mut k = en_k;
    for j in (bas..bitis).rev() {
        cikti[j] = Some(k);
        if j > bas {
            k = geri_iz[iz_bas[j] + k];
        }
    }
}

/// `FeatureSchema::V3Pruned` bağlamdan tamamen bağımsız 13 tekli özellik anahtarı
/// (`h(1..=11, 13, 51)`).
#[cfg(feature = "ud")]
#[inline(always)]
pub(crate) fn tekli_static_keys(w: u64, w3: u64, a: &FastAdayOzeti) -> [u64; 13] {
    let (t, r, son, dizi, st, cek) = (a.t, a.r, a.son, a.dizi, a.st, a.cek);
    [
        h(1, &[t]),
        h(2, &[r]),
        h(3, &[r, t]),
        h(4, &[dizi]),
        h(5, &[t, dizi]),
        h(6, &[son]),
        h(7, &[t, son]),
        h(8, &[t, a.ek_say]),
        h(9, &[w, r]),
        h(10, &[w, r, t]),
        h(11, &[w, t, st]),
        h(13, &[w3, t, son]),
        h(51, &[st, cek, son]),
    ]
}

/// `FeatureSchema::V3Pruned` bağlama bağımlı 9 veya 11 tekli özellik anahtarı
/// (`h(12, 14..=18, 52, 55, 56)` + koşullu `h(63, 64)`).
#[cfg(feature = "ud")]
#[inline(always)]
fn tekli_context_keys(kb: &KonumBaglami, a: &FastAdayOzeti) -> ([u64; 11], usize) {
    let (t, r, son, st, cek) = (a.t, a.r, a.son, a.st, a.cek);
    let mut keys = [
        h(12, &[kb.buyuk, kb.ilk, t]),
        h(14, &[kb.p, t]),
        h(15, &[kb.p, r]),
        h(16, &[kb.p2, t, son]),
        h(17, &[kb.n, t]),
        h(18, &[kb.n3, t, son]),
        h(52, &[kb.buyuk, kb.ilk, st, cek, son]),
        h(55, &[kb.p2, st, cek, son]),
        h(56, &[kb.n2, st, cek, son]),
        0,
        0,
    ];
    let (cogul, iyelik) = (cek >> 4, cek & 15);
    let len = if iyelik != 0 && kb.tam != 0 {
        keys[9] = h(63, &[kb.tam, iyelik]);
        keys[10] = h(64, &[kb.tam, cogul, iyelik]);
        11
    } else {
        9
    };
    (keys, len)
}

/// `FeatureSchema::V3Pruned` tekli (`onceki`'den bağımsız) özellik anahtarları:
/// `h(1..=18, 51, 52, 55, 56)` + koşullu `h(63, 64)` (`22` veya `24` anahtar).
#[inline(always)]
fn tekli_anahtarlar(kb: &KonumBaglami, w: u64, w3: u64, a: &FastAdayOzeti) -> ([u64; 24], usize) {
    let (t, r, son, dizi, st, cek) = (a.t, a.r, a.son, a.dizi, a.st, a.cek);
    let mut keys = [
        h(1, &[t]),
        h(2, &[r]),
        h(3, &[r, t]),
        h(4, &[dizi]),
        h(5, &[t, dizi]),
        h(6, &[son]),
        h(7, &[t, son]),
        h(8, &[t, a.ek_say]),
        h(9, &[w, r]),
        h(10, &[w, r, t]),
        h(11, &[w, t, st]),
        h(12, &[kb.buyuk, kb.ilk, t]),
        h(13, &[w3, t, son]),
        h(14, &[kb.p, t]),
        h(15, &[kb.p, r]),
        h(16, &[kb.p2, t, son]),
        h(17, &[kb.n, t]),
        h(18, &[kb.n3, t, son]),
        h(51, &[st, cek, son]),
        h(52, &[kb.buyuk, kb.ilk, st, cek, son]),
        h(55, &[kb.p2, st, cek, son]),
        h(56, &[kb.n2, st, cek, son]),
        0,
        0,
    ];
    let (cogul, iyelik) = (cek >> 4, cek & 15);
    let len = if iyelik != 0 && kb.tam != 0 {
        keys[22] = h(63, &[kb.tam, iyelik]);
        keys[23] = h(64, &[kb.tam, cogul, iyelik]);
        24
    } else {
        22
    };
    (keys, len)
}

/// `V3Pruned` tekli (`onceki`'den bağımsız) aday puanlarının azamisini döner (`FlexiblePolicy` kapısı için).
fn max_tekli_skor_ic<S: ScoreTable>(
    model: &S,
    c: &Cumle,
    i: usize,
    adaylar: &[Analysis],
    aday_w_w3: Option<&[(u64, u64)]>,
) -> f32 {
    if adaylar.is_empty() {
        return f32::NEG_INFINITY;
    }
    let kb = KonumBaglami::cikar(c, i);
    let mut en = f32::NEG_INFINITY;
    for (j, a) in adaylar.iter().enumerate() {
        let (w, w3) = aday_w_w3
            .and_then(|v| v.get(j))
            .copied()
            .unwrap_or((kb.w, kb.w3));
        let a_oz = FastAdayOzeti::cikar(a);
        let s = tekli_skor(model, &kb, w, w3, &a_oz);
        if s > en {
            en = s;
        }
    }
    en
}

/// Önceki kelimeden bağımsız (tekli) `ozellikler` (`FeatureSchema::V3Pruned`) puanı.
#[inline]
fn tekli_skor<S: ScoreTable>(
    model: &S,
    kb: &KonumBaglami,
    w: u64,
    w3: u64,
    a: &FastAdayOzeti,
) -> f32 {
    let (keys, len) = tekli_anahtarlar(kb, w, w3, a);
    model.score_slice(&keys[..len])
}

/// Yalnız `ptam` (`0 | 1 | 2`) ve mevcut adaya bağlı `FeatureSchema::V3Pruned` geçiş özelliği (`h(53)`).
#[inline(always)]
fn gecis_ptam_anahtar(a: &FastAdayOzeti, ptam: u64) -> u64 {
    h(53, &[ptam, a.st, a.cek, a.son])
}

/// Yalnız `ptam` (`0 | 1 | 2`) ve mevcut adaya bağlı geçiş özelliğinin birikimi (`m > 1` iken önbelleklenir).
#[inline]
fn gecis_ptam_acc<S: ScoreTable>(model: &S, a: &FastAdayOzeti, ptam: u64) -> S::Acc {
    model.acc_add(model.acc_zero(), gecis_ptam_anahtar(a, ptam))
}

/// Önceki adayın `(t, son, r, st, cek)` alanlarına bağlı 8 geçiş özelliği (`h(19..=21, 57, 90..=93)`).
#[inline(always)]
fn gecis_cift_anahtarlar(a: &FastAdayOzeti, onceki: Option<&FastAdayOzeti>) -> [u64; 8] {
    let (pt, pson, pr, pst, pcek) = onceki.map_or((BAS, BAS, BAS, BAS, BAS), |o| {
        (o.t, o.son, o.r, o.st, o.cek)
    });
    let (t, r, son, st, cek) = (a.t, a.r, a.son, a.st, a.cek);
    [
        h(19, &[pt, t]),
        h(20, &[pt, pson, t, son]),
        h(21, &[pr, r]),
        h(57, &[pst, pson, pcek, st, cek, son]),
        h(90, &[pst, st]),
        h(91, &[pson, st]),
        h(92, &[pst, cek, son]),
        h(93, &[pson, cek]),
    ]
}

/// Önceki adayın `(t, son, r, st, cek)` alanlarına bağlı 8 geçiş özelliğini `base` üstüne ekler.
#[inline]
fn gecis_cift_skor<S: ScoreTable>(
    model: &S,
    a: &FastAdayOzeti,
    onceki: Option<&FastAdayOzeti>,
    base: S::Acc,
) -> f32 {
    let keys = gecis_cift_anahtarlar(a, onceki);
    model.acc_finish(model.acc_add_slice(base, &keys))
}

/// Yalnız önceki adaya (`onceki`) bağlı `ozellikler` (`FeatureSchema::V3Pruned`) geçiş puanı.
#[inline]
fn gecis_skor<S: ScoreTable>(model: &S, a: &FastAdayOzeti, onceki: Option<&FastAdayOzeti>) -> f32 {
    let ptam = onceki.map_or(0, |o| o.tamlayan);
    let base = gecis_ptam_acc(model, a, ptam);
    gecis_cift_skor(model, a, onceki, base)
}

/// Eğitim kancası (`train-hooks`): `FeatureSchema::V3Pruned` sıcak-yol aday özeti.
#[cfg(feature = "train-hooks")]
#[derive(Clone, Copy)]
pub struct V3AdayOzeti(FastAdayOzeti);

#[cfg(feature = "train-hooks")]
impl V3AdayOzeti {
    /// Bir `Analysis` için `V3Pruned` aday özetini çıkarır (`sec_aday_yuzeyli` ile bit-birebir).
    #[inline]
    pub fn cikar(a: &Analysis) -> Self {
        Self(FastAdayOzeti::cikar(a))
    }
}

/// Eğitim kancası (`train-hooks`): `FeatureSchema::V3Pruned` tekli anahtarlarını
/// isteğe bağlı aday-bazlı `(w, w3)` yüzeyiyle döndürür (`sec_aday_yuzeyli` ile bit-birebir).
#[cfg(feature = "train-hooks")]
#[inline]
pub fn v3_tekli_anahtarlar(
    c: &Cumle,
    i: usize,
    w_w3: Option<(u64, u64)>,
    a: &V3AdayOzeti,
) -> ([u64; 24], usize) {
    let kb = KonumBaglami::cikar(c, i);
    let (w, w3) = w_w3.unwrap_or((kb.w, kb.w3));
    tekli_anahtarlar(&kb, w, w3, &a.0)
}

/// Eğitim kancası (`train-hooks`): `FeatureSchema::V3Pruned` 9 geçiş anahtarını (`h(53)` + 8 çift)
/// döndürür (`sec_aday_yuzeyli` ile bit-birebir).
#[cfg(feature = "train-hooks")]
#[inline]
pub fn v3_gecis_anahtarlar(a: &V3AdayOzeti, onceki: Option<&V3AdayOzeti>) -> [u64; 9] {
    let p = onceki.map(|o| &o.0);
    let ptam = p.map_or(0, |o| o.tamlayan);
    let cift = gecis_cift_anahtarlar(&a.0, p);
    [
        gecis_ptam_anahtar(&a.0, ptam),
        cift[0],
        cift[1],
        cift[2],
        cift[3],
        cift[4],
        cift[5],
        cift[6],
        cift[7],
    ]
}

fn sec_viterbi_ic<S: ScoreTable, A: AsRef<[Analysis]>>(
    model: &S,
    c: &Cumle,
    adaylar: &[A],
    aday_w_w3: Option<&[Vec<(u64, u64)>]>,
    aday_ek_puan: Option<&[Vec<f32>]>,
) -> Vec<Option<usize>> {
    let n = adaylar.len();
    if n == 0 {
        return Vec::new();
    }
    if !adaylar.iter().any(|a| a.as_ref().len() > 1) {
        return adaylar
            .iter()
            .map(|a| (!a.as_ref().is_empty()).then_some(0))
            .collect();
    }

    let mut secim = vec![None; n];
    let toplam_aday: usize = adaylar.iter().map(|a| a.as_ref().len()).sum();
    let mut geri_iz: Vec<usize> = Vec::with_capacity(toplam_aday);
    let mut iz_bas: Vec<usize> = Vec::with_capacity(n);
    let mut dp_onceki: Vec<f32> = Vec::new();
    let mut dp_simdi: Vec<f32> = Vec::new();
    let mut oz_onceki: Vec<FastAdayOzeti> = Vec::new();
    let mut oz_simdi: Vec<FastAdayOzeti> = Vec::new();
    let mut zincir_bas: Option<usize> = None;

    for (i, aday_ref) in adaylar.iter().enumerate() {
        let aday = aday_ref.as_ref();
        let k_say = aday.len();
        iz_bas.push(geri_iz.len());
        if k_say == 0 {
            if let Some(bas) = zincir_bas.take() {
                geri_coz_duz(i, bas, &dp_onceki, &geri_iz, &iz_bas, &mut secim);
            }
            dp_onceki.clear();
            oz_onceki.clear();
            continue;
        }

        let m = dp_onceki.len();
        if zincir_bas.is_none() {
            zincir_bas = Some(i);
        }

        // Darboğaz: önceki konum en fazla 1 adaylı ve bu konum 1 adaylıysa dallanma yok;
        // yalnız sonraki konum çok adaylıysa bu tek adayın özeti gerekecek.
        if m <= 1 && k_say == 1 {
            geri_iz.push(0);
            dp_onceki.clear();
            dp_onceki.push(0.0);
            oz_onceki.clear();
            if adaylar
                .get(i + 1)
                .is_some_and(|sonraki| sonraki.as_ref().len() > 1)
            {
                oz_onceki.push(FastAdayOzeti::cikar(&aday[0]));
            }
            continue;
        }

        let kb = KonumBaglami::cikar(c, i);
        let w_satir = aday_w_w3.and_then(|t| t.get(i)).map(Vec::as_slice);
        let ek_satir = aday_ek_puan.and_then(|t| t.get(i)).map(Vec::as_slice);
        let aday_w = |j: usize| -> (u64, u64) {
            w_satir
                .and_then(|v| v.get(j))
                .copied()
                .unwrap_or((kb.w, kb.w3))
        };
        let aday_ek = |j: usize| -> f32 { ek_satir.and_then(|v| v.get(j)).copied().unwrap_or(0.0) };

        oz_simdi.clear();
        oz_simdi.extend(aday.iter().map(FastAdayOzeti::cikar));
        dp_simdi.clear();
        dp_simdi.reserve(k_say);

        if m == 0 {
            geri_iz.resize(geri_iz.len() + k_say, 0);
            for (j, a_oz) in oz_simdi.iter().enumerate() {
                let (w, w3) = aday_w(j);
                dp_simdi.push(
                    tekli_skor(model, &kb, w, w3, a_oz)
                        + aday_ek(j)
                        + gecis_skor(model, a_oz, None),
                );
            }
        } else if m == 1 {
            if oz_onceki.is_empty() {
                oz_onceki.push(FastAdayOzeti::cikar(&adaylar[i - 1].as_ref()[0]));
            }
            let p_oz = &oz_onceki[0];
            let taban = dp_onceki[0];
            geri_iz.resize(geri_iz.len() + k_say, 0);
            for (j, a_oz) in oz_simdi.iter().enumerate() {
                let (w, w3) = aday_w(j);
                dp_simdi.push(
                    taban
                        + tekli_skor(model, &kb, w, w3, a_oz)
                        + aday_ek(j)
                        + gecis_skor(model, a_oz, Some(p_oz)),
                );
            }
        } else if k_say == 1 {
            let a_oz = &oz_simdi[0];
            let mut ptam_cache: [Option<S::Acc>; 3] = [None; 3];
            let mut en_p = 0usize;
            let mut en_s = f32::NEG_INFINITY;
            for (p, &p_skor) in dp_onceki.iter().enumerate() {
                let o = &oz_onceki[p];
                let ptam_idx = o.tamlayan as usize;
                let base = *ptam_cache[ptam_idx]
                    .get_or_insert_with(|| gecis_ptam_acc(model, a_oz, o.tamlayan));
                let s = p_skor + gecis_cift_skor(model, a_oz, Some(o), base);
                if s > en_s {
                    en_s = s;
                    en_p = p;
                }
            }
            geri_iz.push(en_p);
            // Tek düğüm darboğazından sonra göreli fark sıfırlanır.
            dp_simdi.push(0.0);
        } else {
            for (j, a_oz) in oz_simdi.iter().enumerate() {
                let (w, w3) = aday_w(j);
                let tekli = tekli_skor(model, &kb, w, w3, a_oz) + aday_ek(j);
                let mut ptam_cache: [Option<S::Acc>; 3] = [None; 3];
                let mut en_p = 0usize;
                let mut en_s = f32::NEG_INFINITY;
                for (p, &p_skor) in dp_onceki.iter().enumerate() {
                    let o = &oz_onceki[p];
                    let ptam_idx = o.tamlayan as usize;
                    let base = *ptam_cache[ptam_idx]
                        .get_or_insert_with(|| gecis_ptam_acc(model, a_oz, o.tamlayan));
                    let s = p_skor + gecis_cift_skor(model, a_oz, Some(o), base);
                    if s > en_s {
                        en_s = s;
                        en_p = p;
                    }
                }
                geri_iz.push(en_p);
                dp_simdi.push(tekli + en_s);
            }
        }

        std::mem::swap(&mut dp_onceki, &mut dp_simdi);
        std::mem::swap(&mut oz_onceki, &mut oz_simdi);
    }

    if let Some(bas) = zincir_bas {
        geri_coz_duz(n, bas, &dp_onceki, &geri_iz, &iz_bas, &mut secim);
    }
    secim
}

fn sec_viterbi_ile_ic<S: ScoreTable>(
    model: &S,
    c: &Cumle,
    adaylar: &[Vec<Analysis>],
    ozellik: OzellikFn,
) -> Vec<Option<usize>> {
    let n = adaylar.len();
    if n == 0 {
        return Vec::new();
    }
    if !adaylar.iter().any(|a| a.len() > 1) {
        return adaylar
            .iter()
            .map(|a| (!a.is_empty()).then_some(0))
            .collect();
    }
    let mut secim = vec![None; n];
    let toplam_aday: usize = adaylar.iter().map(Vec::len).sum();
    let mut geri_iz: Vec<usize> = Vec::with_capacity(toplam_aday);
    let mut iz_bas: Vec<usize> = Vec::with_capacity(n);
    let mut dp_onceki: Vec<f32> = Vec::new();
    let mut dp_simdi: Vec<f32> = Vec::new();
    let mut f = Vec::new();
    let mut zincir_bas: Option<usize> = None;

    for (i, aday) in adaylar.iter().enumerate() {
        let k_say = aday.len();
        iz_bas.push(geri_iz.len());
        if k_say == 0 {
            if let Some(bas) = zincir_bas.take() {
                geri_coz_duz(i, bas, &dp_onceki, &geri_iz, &iz_bas, &mut secim);
            }
            dp_onceki.clear();
            continue;
        }
        let m = dp_onceki.len();
        if zincir_bas.is_none() {
            zincir_bas = Some(i);
        }
        if m <= 1 && k_say == 1 {
            geri_iz.push(0);
            dp_onceki.clear();
            dp_onceki.push(0.0);
            continue;
        }
        dp_simdi.clear();
        dp_simdi.reserve(k_say);
        if m == 0 {
            geri_iz.resize(geri_iz.len() + k_say, 0);
            for a in aday {
                ozellik(c, i, a, None, &mut f);
                dp_simdi.push(model.score_slice(&f));
            }
        } else if m == 1 {
            let onceki = Some(&adaylar[i - 1][0]);
            let taban = dp_onceki[0];
            geri_iz.resize(geri_iz.len() + k_say, 0);
            for a in aday {
                ozellik(c, i, a, onceki, &mut f);
                dp_simdi.push(taban + model.score_slice(&f));
            }
        } else {
            for a in aday {
                let mut en_p = 0usize;
                let mut en_s = f32::NEG_INFINITY;
                for (p, &p_skor) in dp_onceki.iter().enumerate() {
                    ozellik(c, i, a, Some(&adaylar[i - 1][p]), &mut f);
                    let s = p_skor + model.score_slice(&f);
                    if s > en_s {
                        en_s = s;
                        en_p = p;
                    }
                }
                geri_iz.push(en_p);
                dp_simdi.push(if k_say == 1 { 0.0 } else { en_s });
            }
        }
        std::mem::swap(&mut dp_onceki, &mut dp_simdi);
    }

    if let Some(bas) = zincir_bas {
        geri_coz_duz(n, bas, &dp_onceki, &geri_iz, &iz_bas, &mut secim);
    }
    secim
}

fn sec_acgozlu_ile_ic<S: ScoreTable, A: AsRef<[Analysis]>>(
    model: &S,
    c: &Cumle,
    adaylar: &[A],
    ozellik: OzellikFn,
) -> Vec<Option<usize>> {
    let mut secim: Vec<Option<usize>> = Vec::with_capacity(adaylar.len());
    let mut f = Vec::new();
    for (i, aday_ref) in adaylar.iter().enumerate() {
        let aday = aday_ref.as_ref();
        if aday.len() == 1 {
            secim.push(Some(0));
            continue;
        }
        let onceki = i
            .checked_sub(1)
            .and_then(|j| secim[j].map(|s| &adaylar[j].as_ref()[s]));
        let mut en: Option<(usize, f32)> = None;
        for (k, a) in aday.iter().enumerate() {
            ozellik(c, i, a, onceki, &mut f);
            let s = model.score_slice(&f);
            if en.is_none_or(|(_, e)| s > e) {
                en = Some((k, s));
            }
        }
        secim.push(en.map(|(k, _)| k));
    }
    secim
}

impl Model {
    /// Her kelime için seçilen adayın sırası (Exact Viterbi dizi çözümlemesi; adayı yoksa `None`).
    pub fn sec(&self, c: &Cumle, adaylar: &[Vec<Analysis>]) -> Vec<Option<usize>> {
        self.sec_viterbi(c, adaylar)
    }

    /// `ozellikler` için tekli/geçiş ayrışımlı hızlı Exact Viterbi dizi çözümlemesi.
    pub fn sec_viterbi(&self, c: &Cumle, adaylar: &[Vec<Analysis>]) -> Vec<Option<usize>> {
        sec_viterbi_ic(self, c, adaylar, None, None)
    }

    /// Aday başına onarılmış Türkçe yüzey (`w`, `w3`) ve isteğe bağlı ek puan önyargısıyla
    /// Exact Viterbi dizi çözümlemesi (`cumle_esnek` / `cumle_tam_esnek` için).
    pub fn sec_aday_yuzeyli(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
        aday_w_w3: &[Vec<(u64, u64)>],
        aday_ek_puan: Option<&[Vec<f32>]>,
    ) -> Vec<Option<usize>> {
        sec_viterbi_ic(self, c, adaylar, Some(aday_w_w3), aday_ek_puan)
    }

    /// Karşılaştırma ve ablasyon için soldan sağa açgözlü (greedy) seçim.
    pub fn sec_acgozlu(&self, c: &Cumle, adaylar: &[Vec<Analysis>]) -> Vec<Option<usize>> {
        self.sec_acgozlu_ile(c, adaylar, ozellikler)
    }

    /// Verilen özellik çıkarıcıyla Exact Viterbi dizi çözümlemesi.
    pub fn sec_viterbi_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
        ozellik: OzellikFn,
    ) -> Vec<Option<usize>> {
        sec_viterbi_ile_ic(self, c, adaylar, ozellik)
    }

    /// Verilen özellik çıkarıcıyla seçim (geriye dönük uyumluluk: soldan sağa açgözlü seçim).
    pub fn sec_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
        ozellik: OzellikFn,
    ) -> Vec<Option<usize>> {
        self.sec_acgozlu_ile(c, adaylar, ozellik)
    }

    /// Verilen özellik çıkarıcıyla soldan sağa açgözlü seçim.
    pub fn sec_acgozlu_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
        ozellik: OzellikFn,
    ) -> Vec<Option<usize>> {
        sec_acgozlu_ile_ic(self, c, adaylar, ozellik)
    }
}

impl QuantizedModel {
    /// Her kelime için seçilen adayın sırası (Exact Viterbi dizi çözümlemesi; adayı yoksa `None`).
    pub fn sec(&self, c: &Cumle, adaylar: &[Vec<Analysis>]) -> Vec<Option<usize>> {
        self.sec_viterbi(c, adaylar)
    }

    /// `ozellikler` için tekli/geçiş ayrışımlı hızlı Exact Viterbi dizi çözümlemesi.
    pub fn sec_viterbi(&self, c: &Cumle, adaylar: &[Vec<Analysis>]) -> Vec<Option<usize>> {
        self.sec_viterbi_dispatch(c, adaylar, None, None)
    }

    /// Aday başına onarılmış Türkçe yüzey (`w`, `w3`) ve isteğe bağlı ek puan önyargısıyla
    /// Exact Viterbi dizi çözümlemesi (`cumle_esnek` / `cumle_tam_esnek` için).
    pub fn sec_aday_yuzeyli(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
        aday_w_w3: &[Vec<(u64, u64)>],
        aday_ek_puan: Option<&[Vec<f32>]>,
    ) -> Vec<Option<usize>> {
        self.sec_viterbi_dispatch(c, adaylar, Some(aday_w_w3), aday_ek_puan)
    }

    /// Konum `i` için `V3Pruned` tekli (`onceki`'den bağımsız) en yüksek aday puanını döner.
    #[inline]
    pub(crate) fn max_tekli_skor(
        &self,
        c: &Cumle,
        i: usize,
        adaylar: &[Analysis],
        aday_w_w3: Option<&[(u64, u64)]>,
    ) -> f32 {
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => match reader.radix_index() {
                Some(index) => {
                    let tbl = Kkm1I16 {
                        index,
                        scale: reader.header().scale,
                    };
                    max_tekli_skor_ic(&tbl, c, i, adaylar, aday_w_w3)
                }
                None => max_tekli_skor_ic(&EmptyTable, c, i, adaylar, aday_w_w3),
            },
            QuantType::F32 => {
                let tbl = Kkm1F32(reader);
                max_tekli_skor_ic(&tbl, c, i, adaylar, aday_w_w3)
            }
        }
    }

    /// `ozellikler` için tekli/geçiş ayrışımlı hızlı Exact Viterbi dizi çözümlemesi (`&[A]` genel).
    #[inline]
    pub(crate) fn sec_viterbi_slice<A: AsRef<[Analysis]>>(
        &self,
        c: &Cumle,
        adaylar: &[A],
    ) -> Vec<Option<usize>> {
        self.sec_viterbi_dispatch(c, adaylar, None, None)
    }

    /// Karşılaştırma ve ablasyon için soldan sağa açgözlü (greedy) seçim (`&[A]` genel).
    #[inline]
    pub(crate) fn sec_acgozlu_slice<A: AsRef<[Analysis]>>(
        &self,
        c: &Cumle,
        adaylar: &[A],
    ) -> Vec<Option<usize>> {
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => match reader.radix_index() {
                Some(index) => {
                    let tbl = Kkm1I16 {
                        index,
                        scale: reader.header().scale,
                    };
                    sec_acgozlu_ile_ic(&tbl, c, adaylar, ozellikler)
                }
                None => sec_acgozlu_ile_ic(&EmptyTable, c, adaylar, ozellikler),
            },
            QuantType::F32 => {
                let tbl = Kkm1F32(reader);
                sec_acgozlu_ile_ic(&tbl, c, adaylar, ozellikler)
            }
        }
    }

    #[inline]
    fn sec_viterbi_dispatch<A: AsRef<[Analysis]>>(
        &self,
        c: &Cumle,
        adaylar: &[A],
        aday_w_w3: Option<&[Vec<(u64, u64)>]>,
        aday_ek_puan: Option<&[Vec<f32>]>,
    ) -> Vec<Option<usize>> {
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => match reader.radix_index() {
                Some(index) => {
                    let tbl = Kkm1I16 {
                        index,
                        scale: reader.header().scale,
                    };
                    sec_viterbi_ic(&tbl, c, adaylar, aday_w_w3, aday_ek_puan)
                }
                None => sec_viterbi_ic(&EmptyTable, c, adaylar, aday_w_w3, aday_ek_puan),
            },
            QuantType::F32 => {
                let tbl = Kkm1F32(reader);
                sec_viterbi_ic(&tbl, c, adaylar, aday_w_w3, aday_ek_puan)
            }
        }
    }

    /// Karşılaştırma ve ablasyon için soldan sağa açgözlü (greedy) seçim.
    pub fn sec_acgozlu(&self, c: &Cumle, adaylar: &[Vec<Analysis>]) -> Vec<Option<usize>> {
        self.sec_acgozlu_ile(c, adaylar, ozellikler)
    }

    /// Verilen özellik çıkarıcıyla Exact Viterbi dizi çözümlemesi.
    pub fn sec_viterbi_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
        ozellik: OzellikFn,
    ) -> Vec<Option<usize>> {
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => match reader.radix_index() {
                Some(index) => {
                    let tbl = Kkm1I16 {
                        index,
                        scale: reader.header().scale,
                    };
                    sec_viterbi_ile_ic(&tbl, c, adaylar, ozellik)
                }
                None => sec_viterbi_ile_ic(&EmptyTable, c, adaylar, ozellik),
            },
            QuantType::F32 => {
                let tbl = Kkm1F32(reader);
                sec_viterbi_ile_ic(&tbl, c, adaylar, ozellik)
            }
        }
    }

    /// Verilen özellik çıkarıcıyla seçim (soldan sağa açgözlü seçim).
    pub fn sec_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
        ozellik: OzellikFn,
    ) -> Vec<Option<usize>> {
        self.sec_acgozlu_ile(c, adaylar, ozellik)
    }

    /// Verilen özellik çıkarıcıyla soldan sağa açgözlü seçim.
    pub fn sec_acgozlu_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
        ozellik: OzellikFn,
    ) -> Vec<Option<usize>> {
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => match reader.radix_index() {
                Some(index) => {
                    let tbl = Kkm1I16 {
                        index,
                        scale: reader.header().scale,
                    };
                    sec_acgozlu_ile_ic(&tbl, c, adaylar, ozellik)
                }
                None => sec_acgozlu_ile_ic(&EmptyTable, c, adaylar, ozellik),
            },
            QuantType::F32 => {
                let tbl = Kkm1F32(reader);
                sec_acgozlu_ile_ic(&tbl, c, adaylar, ozellik)
            }
        }
    }

    /// Sıfır yığın ayırmalı, `ozellikler_lemma` ile bit-birebir hızlı açgözlü UD lemma seçimi.
    #[cfg(feature = "ud")]
    pub(crate) fn sec_lemma_fast(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
    ) -> Vec<Option<usize>> {
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => match reader.radix_index() {
                Some(index) => {
                    let tbl = Kkm1I16 {
                        index,
                        scale: reader.header().scale,
                    };
                    sec_lemma_fast_ic(&tbl, c, adaylar)
                }
                None => sec_lemma_fast_ic(&EmptyTable, c, adaylar),
            },
            QuantType::F32 => {
                let tbl = Kkm1F32(reader);
                sec_lemma_fast_ic(&tbl, c, adaylar)
            }
        }
    }

    /// Önceden önbelleklenmiş `(FastAdayOzeti, static_q)` özetleriyle sıfır-klonlu `I16Linear`
    /// Exact Viterbi `secim` çözümlemesi (`sec_viterbi` ile bit-birebir).
    #[cfg(feature = "ud")]
    pub(crate) fn sec_viterbi_precomputed(
        &self,
        c: &Cumle,
        pre: &[&[(FastAdayOzeti, i32)]],
    ) -> Vec<Option<usize>> {
        let reader = self.as_reader();
        let scale = reader.header().scale;
        let Some(index) = reader.radix_index() else {
            return pre.iter().map(|a| (!a.is_empty()).then_some(0)).collect();
        };
        sec_viterbi_precomputed_i16(index, scale, c, pre)
    }

    /// Önceden önbelleklenmiş 35 durağan özellik puanı + aday-değişmez eleme ile bit-birebir
    /// `I16Linear` açgözlü UD lemma seçimi.
    #[cfg(feature = "ud")]
    pub(crate) fn sec_lemma_precomputed(
        &self,
        c: &Cumle,
        lemma_adaylari: &[(&[Analysis], &[Analysis])],
        pre: &[&[LemmaCandPre]],
    ) -> Vec<Option<usize>> {
        let reader = self.as_reader();
        let Some(index) = reader.radix_index() else {
            return lemma_adaylari
                .iter()
                .map(|(b, e)| (!(b.is_empty() && e.is_empty())).then_some(0))
                .collect();
        };
        sec_lemma_precomputed_i16(index, c, lemma_adaylari, pre)
    }
}

/// Bir kelimenin tek Havuz-3 lemma adayı için önbelleklenmiş bağlam-bağımsız özet (`lemma.kkm1`).
#[cfg(feature = "ud")]
#[derive(Clone, Copy)]
pub(crate) struct LemmaCandPre {
    pub(crate) t: u8,
    pub(crate) k: u8,
    pub(crate) r: u64,
    pub(crate) son: u64,
    pub(crate) static_q: i32,
}

#[cfg(feature = "ud")]
fn sec_viterbi_precomputed_i16(
    index: RadixIndex<'_>,
    scale: f32,
    c: &Cumle,
    pre: &[&[(FastAdayOzeti, i32)]],
) -> Vec<Option<usize>> {
    let n = pre.len();
    if n == 0 {
        return Vec::new();
    }
    if !pre.iter().any(|a| a.len() > 1) {
        return pre.iter().map(|a| (!a.is_empty()).then_some(0)).collect();
    }

    let mut secim = vec![None; n];
    let toplam_aday: usize = pre.iter().map(|a| a.len()).sum();
    let mut geri_iz: Vec<usize> = Vec::with_capacity(toplam_aday);
    let mut iz_bas: Vec<usize> = Vec::with_capacity(n);
    let mut dp_onceki: Vec<f32> = Vec::new();
    let mut dp_simdi: Vec<f32> = Vec::new();
    let mut zincir_bas: Option<usize> = None;

    for (i, aday_pre) in pre.iter().enumerate() {
        let k_say = aday_pre.len();
        iz_bas.push(geri_iz.len());
        if k_say == 0 {
            if let Some(bas) = zincir_bas.take() {
                geri_coz_duz(i, bas, &dp_onceki, &geri_iz, &iz_bas, &mut secim);
            }
            dp_onceki.clear();
            continue;
        }

        let m = dp_onceki.len();
        if zincir_bas.is_none() {
            zincir_bas = Some(i);
        }
        if m <= 1 && k_say == 1 {
            geri_iz.push(0);
            dp_onceki.clear();
            dp_onceki.push(0.0);
            continue;
        }

        let kb = KonumBaglami::cikar(c, i);
        dp_simdi.clear();
        dp_simdi.reserve(k_say);

        if m == 0 {
            geri_iz.resize(geri_iz.len() + k_say, 0);
            for &(ref a_oz, static_q) in *aday_pre {
                let (ctx, clen) = tekli_context_keys(&kb, a_oz);
                let ptam_k = gecis_ptam_anahtar(a_oz, 0);
                let cift = gecis_cift_anahtarlar(a_oz, None);
                let mut batch = [0u64; 20];
                batch[..clen].copy_from_slice(&ctx[..clen]);
                batch[clen] = ptam_k;
                batch[clen + 1..clen + 9].copy_from_slice(&cift);
                let total_q = static_q + index.sum_quantized(&batch[..clen + 9]);
                dp_simdi.push((total_q as f32) * scale);
            }
        } else if m == 1 {
            let p_oz = &pre[i - 1][0].0;
            let taban = dp_onceki[0];
            geri_iz.resize(geri_iz.len() + k_say, 0);
            for &(ref a_oz, static_q) in *aday_pre {
                let (ctx, clen) = tekli_context_keys(&kb, a_oz);
                let ptam_k = gecis_ptam_anahtar(a_oz, p_oz.tamlayan);
                let cift = gecis_cift_anahtarlar(a_oz, Some(p_oz));
                let mut batch = [0u64; 20];
                batch[..clen].copy_from_slice(&ctx[..clen]);
                batch[clen] = ptam_k;
                batch[clen + 1..clen + 9].copy_from_slice(&cift);
                let total_q = static_q + index.sum_quantized(&batch[..clen + 9]);
                dp_simdi.push(taban + (total_q as f32) * scale);
            }
        } else if k_say == 1 {
            let a_oz = &aday_pre[0].0;
            let prev_pre = pre[i - 1];
            let mut ptam_cache: [Option<i32>; 3] = [None; 3];
            let mut en_p = 0usize;
            let mut en_s = f32::NEG_INFINITY;
            for (p, &p_skor) in dp_onceki.iter().enumerate() {
                let o = &prev_pre[p].0;
                let ptam_idx = o.tamlayan as usize;
                let base_q = *ptam_cache[ptam_idx].get_or_insert_with(|| {
                    i32::from(index.get_quantized(gecis_ptam_anahtar(a_oz, o.tamlayan)))
                });
                let cift = gecis_cift_anahtarlar(a_oz, Some(o));
                let s = p_skor + ((base_q + index.sum_quantized(&cift)) as f32) * scale;
                if s > en_s {
                    en_s = s;
                    en_p = p;
                }
            }
            geri_iz.push(en_p);
            dp_simdi.push(0.0);
        } else {
            let prev_pre = pre[i - 1];
            for &(ref a_oz, static_q) in *aday_pre {
                let (ctx, clen) = tekli_context_keys(&kb, a_oz);
                let tekli = ((static_q + index.sum_quantized(&ctx[..clen])) as f32) * scale;
                let mut ptam_cache: [Option<i32>; 3] = [None; 3];
                let mut en_p = 0usize;
                let mut en_s = f32::NEG_INFINITY;
                for (p, &p_skor) in dp_onceki.iter().enumerate() {
                    let o = &prev_pre[p].0;
                    let ptam_idx = o.tamlayan as usize;
                    let base_q = *ptam_cache[ptam_idx].get_or_insert_with(|| {
                        i32::from(index.get_quantized(gecis_ptam_anahtar(a_oz, o.tamlayan)))
                    });
                    let cift = gecis_cift_anahtarlar(a_oz, Some(o));
                    let s = p_skor + ((base_q + index.sum_quantized(&cift)) as f32) * scale;
                    if s > en_s {
                        en_s = s;
                        en_p = p;
                    }
                }
                geri_iz.push(en_p);
                dp_simdi.push(tekli + en_s);
            }
        }

        std::mem::swap(&mut dp_onceki, &mut dp_simdi);
    }

    if let Some(bas) = zincir_bas {
        geri_coz_duz(n, bas, &dp_onceki, &geri_iz, &iz_bas, &mut secim);
    }
    secim
}

#[cfg(feature = "ud")]
fn sec_lemma_precomputed_i16(
    index: RadixIndex<'_>,
    c: &Cumle,
    lemma_adaylari: &[(&[Analysis], &[Analysis])],
    pre: &[&[LemmaCandPre]],
) -> Vec<Option<usize>> {
    let mut secim: Vec<Option<usize>> = Vec::with_capacity(pre.len());
    for (i, cands) in pre.iter().enumerate() {
        let (lb, le) = lemma_adaylari[i];
        let len = lb.len() + le.len();
        if len == 0 {
            secim.push(None);
            continue;
        }
        if len == 1 {
            secim.push(Some(0));
            continue;
        }
        let onceki = i.checked_sub(1).and_then(|j| {
            secim[j].and_then(|s| {
                let (pb, pe) = lemma_adaylari[j];
                if s < pb.len() {
                    Some(&pb[s])
                } else {
                    pe.get(s - pb.len())
                }
            })
        });
        let kb = LemmaKonumBaglami::cikar(c, i, onceki);

        let first = cands[0];
        let mut all_same_t = true;
        let mut all_same_r = true;
        let mut all_same_k = true;
        let mut all_same_son = true;
        for cand in &cands[1..] {
            all_same_t &= cand.t == first.t;
            all_same_r &= cand.r == first.r;
            all_same_k &= cand.k == first.k;
            all_same_son &= cand.son == first.son;
        }
        let need_t = !all_same_t;
        let need_r = !all_same_r;
        let need_tson = !(all_same_t && all_same_son);
        let need_k = !all_same_k;

        let mut keys_buf = [0u64; 20];
        let mut best_idx = 0usize;
        let mut best_q = i32::MIN;

        if cands.len() == 2 {
            for (idx, cand) in cands.iter().enumerate() {
                let mut q = cand.static_q;
                let mut n_keys = 0usize;
                if need_t {
                    let kt = kb.context_keys_t(u64::from(cand.t));
                    keys_buf[n_keys..n_keys + 5].copy_from_slice(&kt);
                    n_keys += 5;
                }
                if need_r {
                    let kr = kb.context_keys_r(cand.r);
                    keys_buf[n_keys..n_keys + 5].copy_from_slice(&kr);
                    n_keys += 5;
                }
                if need_tson {
                    let kts = kb.context_keys_tson(u64::from(cand.t), cand.son);
                    keys_buf[n_keys..n_keys + 3].copy_from_slice(&kts);
                    n_keys += 3;
                }
                if need_k {
                    let kk = kb.context_keys_k(u64::from(cand.k));
                    keys_buf[n_keys..n_keys + 7].copy_from_slice(&kk);
                    n_keys += 7;
                }
                if n_keys > 0 {
                    q += index.sum_quantized(&keys_buf[..n_keys]);
                }
                if idx == 0 || q > best_q {
                    best_q = q;
                    best_idx = idx;
                }
            }
        } else {
            let mut k_cache: [Option<i32>; 5] = [None; 5];
            let mut t_seen: [(u8, i32); 6] = [(u8::MAX, 0); 6];
            let mut t_len = 0usize;
            let mut r_seen: [(u64, i32); 6] = [(0, 0); 6];
            let mut r_len = 0usize;
            let mut ts_seen: [(u8, u64, i32); 6] = [(u8::MAX, 0, 0); 6];
            let mut ts_len = 0usize;

            for (idx, cand) in cands.iter().enumerate() {
                let mut q = cand.static_q;
                if need_t {
                    if let Some(&(_, v)) = t_seen[..t_len].iter().find(|&&(t, _)| t == cand.t) {
                        q += v;
                    } else {
                        let kt = kb.context_keys_t(u64::from(cand.t));
                        let v = index.sum_quantized(&kt);
                        if t_len < t_seen.len() {
                            t_seen[t_len] = (cand.t, v);
                            t_len += 1;
                        }
                        q += v;
                    }
                }
                if need_r {
                    if let Some(&(_, v)) = r_seen[..r_len].iter().find(|&&(r, _)| r == cand.r) {
                        q += v;
                    } else {
                        let kr = kb.context_keys_r(cand.r);
                        let v = index.sum_quantized(&kr);
                        if r_len < r_seen.len() {
                            r_seen[r_len] = (cand.r, v);
                            r_len += 1;
                        }
                        q += v;
                    }
                }
                if need_tson {
                    if let Some(&(_, _, v)) = ts_seen[..ts_len]
                        .iter()
                        .find(|&&(t, s, _)| t == cand.t && s == cand.son)
                    {
                        q += v;
                    } else {
                        let kts = kb.context_keys_tson(u64::from(cand.t), cand.son);
                        let v = index.sum_quantized(&kts);
                        if ts_len < ts_seen.len() {
                            ts_seen[ts_len] = (cand.t, cand.son, v);
                            ts_len += 1;
                        }
                        q += v;
                    }
                }
                if need_k {
                    let ki = usize::from(cand.k);
                    if ki < 5 {
                        if let Some(kq) = k_cache[ki] {
                            q += kq;
                        } else {
                            let kk = kb.context_keys_k(u64::from(cand.k));
                            let kq = index.sum_quantized(&kk);
                            k_cache[ki] = Some(kq);
                            q += kq;
                        }
                    } else {
                        let kk = kb.context_keys_k(u64::from(cand.k));
                        q += index.sum_quantized(&kk);
                    }
                }
                if idx == 0 || q > best_q {
                    best_q = q;
                    best_idx = idx;
                }
            }
        }
        secim.push(Some(best_idx));
    }
    secim
}

#[cfg(feature = "ud")]
fn sec_lemma_fast_ic<S: ScoreTable>(
    model: &S,
    c: &Cumle,
    adaylar: &[Vec<Analysis>],
) -> Vec<Option<usize>> {
    let mut secim: Vec<Option<usize>> = Vec::with_capacity(adaylar.len());
    for (i, aday) in adaylar.iter().enumerate() {
        if aday.len() == 1 {
            secim.push(Some(0));
            continue;
        }
        if aday.is_empty() {
            secim.push(None);
            continue;
        }
        let onceki = i
            .checked_sub(1)
            .and_then(|j| secim[j].map(|s| &adaylar[j][s]));
        let kb = LemmaKonumBaglami::cikar(c, i, onceki);
        let mut en: Option<(usize, f32)> = None;
        for (k, a) in aday.iter().enumerate() {
            let keys = ozellikler_lemma_hizli(c, &kb, i, Some(k), a);
            let s = model.score_slice(&keys);
            if en.is_none_or(|(_, e)| s > e) {
                en = Some((k, s));
            }
        }
        secim.push(en.map(|(k, _)| k));
    }
    secim
}

const UPOS_N: usize = UPOS.len();
/// 2. derece demetli Viterbi UPOS çözücüsü için varsayılan demet genişliği.
pub const UPOS_VITERBI_BEAM: usize = 8;
const UPOS_MAX_BEAM: usize = 16;
const NO_TAG: u8 = u8::MAX;

/// Monomorphized weight accumulation interface for UPOS greedy and structured Viterbi decoders.
trait UposScoreTable {
    type Delta: Copy;
    type Dp: Copy + PartialOrd;

    const DELTA_ZERO: Self::Delta;
    const DP_ZERO: Self::Dp;
    const DP_NEG_INF: Self::Dp;

    fn add_feature(&self, feat: u64, scores: &mut [Self::Delta; UPOS_N]);
    fn add_feature_slice(&self, feats: &[u64], scores: &mut [Self::Delta; UPOS_N]) {
        for &k in feats {
            self.add_feature(k, scores);
        }
    }
    fn dp_add(dp: Self::Dp, delta: Self::Delta) -> Self::Dp;
    fn delta_add(a: Self::Delta, b: Self::Delta) -> Self::Delta;
}

impl UposScoreTable for UposModel {
    type Delta = f32;
    type Dp = f32;

    const DELTA_ZERO: f32 = 0.0;
    const DP_ZERO: f32 = 0.0;
    const DP_NEG_INF: f32 = f32::NEG_INFINITY;

    #[inline]
    fn add_feature(&self, feat: u64, scores: &mut [f32; UPOS_N]) {
        if let Some(postings) = self.0.get(&(feat & !31)) {
            for &(y, w) in postings {
                if let Some(slot) = scores.get_mut(y as usize) {
                    *slot += w;
                }
            }
        }
    }

    #[inline(always)]
    fn dp_add(dp: f32, delta: f32) -> f32 {
        dp + delta
    }

    #[inline(always)]
    fn delta_add(a: f32, b: f32) -> f32 {
        a + b
    }
}

#[derive(Clone, Copy)]
struct Kkm1UposI16<'a>(Kkm1UposReader<'a>);

impl UposScoreTable for Kkm1UposI16<'_> {
    type Delta = i32;
    type Dp = i64;

    const DELTA_ZERO: i32 = 0;
    const DP_ZERO: i64 = 0;
    const DP_NEG_INF: i64 = i64::MIN / 4;

    #[inline]
    fn add_feature(&self, feat: u64, scores: &mut [i32; UPOS_N]) {
        self.0.accumulate_i32(feat, scores);
    }

    #[inline]
    fn add_feature_slice(&self, feats: &[u64], scores: &mut [i32; UPOS_N]) {
        self.0.accumulate_i32_slice(feats, scores);
    }

    #[inline(always)]
    fn dp_add(dp: i64, delta: i32) -> i64 {
        dp + i64::from(delta)
    }

    #[inline(always)]
    fn delta_add(a: i32, b: i32) -> i32 {
        a + b
    }
}

#[derive(Clone, Copy)]
struct Kkm1UposF32<'a>(Kkm1UposReader<'a>);

impl UposScoreTable for Kkm1UposF32<'_> {
    type Delta = f32;
    type Dp = f32;

    const DELTA_ZERO: f32 = 0.0;
    const DP_ZERO: f32 = 0.0;
    const DP_NEG_INF: f32 = f32::NEG_INFINITY;

    #[inline]
    fn add_feature(&self, feat: u64, scores: &mut [f32; UPOS_N]) {
        self.0.visit_feature(feat, |y, w| {
            if let Some(slot) = scores.get_mut(y as usize) {
                *slot += w;
            }
        });
    }

    #[inline(always)]
    fn dp_add(dp: f32, delta: f32) -> f32 {
        dp + delta
    }

    #[inline(always)]
    fn delta_add(a: f32, b: f32) -> f32 {
        a + b
    }
}

fn upos_sec_acgozlu_ic<S: UposScoreTable>(
    table: &S,
    c: &Cumle,
    oz: &UposCumleOzeti,
    f: &mut Vec<u64>,
) -> Vec<usize> {
    let n = oz.len();
    let (mut t1, mut t2) = (BAS, BAS);
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        upos_ozellikleri_v2(c, oz, i, t1, t2, f);
        let mut s = [S::DELTA_ZERO; UPOS_N];
        table.add_feature_slice(f, &mut s);
        let mut en = 0usize;
        let mut en_s = S::dp_add(S::DP_ZERO, s[0]);
        for (y, &dy) in s.iter().enumerate().skip(1) {
            let sy = S::dp_add(S::DP_ZERO, dy);
            if sy > en_s {
                en_s = sy;
                en = y;
            }
        }
        v.push(en);
        (t1, t2) = (en as u64 + 1, t1);
    }
    v
}

/// 1. derece kesin Viterbi UPOS çözücüsü (`17 × 17`, emisyon + `t1` geçiş özellikleri).
fn upos_sec_viterbi1_ic<S: UposScoreTable>(
    table: &S,
    c: &Cumle,
    oz: &UposCumleOzeti,
    f: &mut Vec<u64>,
) -> Vec<usize> {
    let n = oz.len();
    if n == 0 {
        return Vec::new();
    }
    let mut back: Vec<[u8; UPOS_N]> = vec![[0u8; UPOS_N]; n];
    let mut prev_dp = [S::DP_ZERO; UPOS_N];

    let oz0 = upos_emisyon_v2_ve_ozet(c, oz, 0, f);
    let mut s0 = [S::DELTA_ZERO; UPOS_N];
    table.add_feature_slice(f, &mut s0);
    table.add_feature_slice(&upos_gecis1_v2_dizi(&oz0, BAS), &mut s0);
    for y in 0..UPOS_N {
        prev_dp[y] = S::dp_add(S::DP_ZERO, s0[y]);
    }

    for (i, back_row) in back.iter_mut().enumerate().skip(1) {
        let ko = upos_emisyon_v2_ve_ozet(c, oz, i, f);
        let mut emit = [S::DELTA_ZERO; UPOS_N];
        table.add_feature_slice(f, &mut emit);
        let mut cur_dp = [S::DP_NEG_INF; UPOS_N];
        let mut bp = [0u8; UPOS_N];
        for (p, &p_score) in prev_dp.iter().enumerate() {
            let t1 = p as u64 + 1;
            let mut g1 = [S::DELTA_ZERO; UPOS_N];
            table.add_feature_slice(&upos_gecis1_v2_dizi(&ko, t1), &mut g1);
            for y in 0..UPOS_N {
                let cand = S::dp_add(p_score, g1[y]);
                if cand > cur_dp[y] {
                    cur_dp[y] = cand;
                    bp[y] = p as u8;
                }
            }
        }
        for y in 0..UPOS_N {
            cur_dp[y] = S::dp_add(cur_dp[y], emit[y]);
        }
        *back_row = bp;
        prev_dp = cur_dp;
    }

    let mut best_y = 0usize;
    let mut best_s = prev_dp[0];
    for (y, &s) in prev_dp.iter().enumerate().skip(1) {
        if s > best_s {
            best_s = s;
            best_y = y;
        }
    }
    let mut out = vec![0usize; n];
    let mut y = best_y;
    for i in (0..n).rev() {
        out[i] = y;
        y = back[i][y] as usize;
    }
    out
}

#[derive(Clone, Copy)]
struct UposBeamState<D: Copy> {
    prev2: u8,
    prev1: u8,
    score: D,
}

/// Göreli demet budama marjı (`I16Linear` biriminde; `32_767 == max |w|`). En iyi durumdan
/// bu marjdan fazla geride kalan kuyruk durumları elenir; `beam_len == 1` hızlı yolunu açar.
const UPOS_BEAM_MARGIN_I64: i64 = 32_000;
/// Kısa cümleler için yığın geri-izleme kapasitesi (64 sözcük; > 99.5% cümlede 0 yığın ayırma).
const UPOS_BACK_STACK_N: usize = 64;

/// İkinci derece demetli Viterbi UPOS çözücüsü (`I16Linear` hızlı yol: yığın emisyon tamponu,
/// sabit `[i32; 32]` 4-yollu boru hattı, göreli-marj demet budama, `beam_len == 1` hızlı yol,
/// `g1+emit` füzyonu ve boş `g2` kısayolu).
fn upos_sec_viterbi2_i16_const<const MAX_B: usize, const PRECOMPUTED: bool>(
    reader: Kkm1UposReader<'_>,
    c: &Cumle,
    oz: &UposCumleOzeti,
    static_emit: &[[i32; 17]],
    beam: usize,
) -> Vec<usize> {
    let n = oz.len();
    if n == 0 {
        return Vec::new();
    }
    let beam = beam.clamp(1, MAX_B);
    let neg_inf = i64::MIN / 4;
    let empty_state = UposBeamState {
        prev2: NO_TAG,
        prev1: 0,
        score: neg_inf,
    };
    let mut prev_beam = [empty_state; MAX_B];
    let mut cur_beam = [empty_state; MAX_B];
    let mut back_stack = [(0u8, 0u8); 64 * 16];
    let mut back_heap: Vec<(u8, u8)> = if n <= UPOS_BACK_STACK_N {
        Vec::new()
    } else {
        vec![(0, 0); n * beam]
    };
    let back: &mut [(u8, u8)] = if n <= UPOS_BACK_STACK_N {
        &mut back_stack[..n * beam]
    } else {
        &mut back_heap[..]
    };
    let mut emit_buf = UposEmitBuf::new();

    // Konum 0: t1 = BAS, t2 = BAS (tek toplu accumulate çağrısı).
    let mut s0 = [0i32; 32];
    let oz0 = if PRECOMPUTED {
        s0[..UPOS_N].copy_from_slice(&static_emit[0]);
        upos_emisyon_v2_context_stack(c, oz, 0, &mut emit_buf)
    } else {
        upos_emisyon_v2_stack(c, oz, 0, &mut emit_buf)
    };
    emit_buf.extend_from_slice(&upos_gecis1_v2_dizi(&oz0, BAS));
    emit_buf.extend_from_slice(&upos_gecis2_dizi(&oz0, BAS, BAS));
    reader.accumulate_i32_slice_32(emit_buf.as_slice(), &mut s0);
    let mut beam_len = 0usize;
    for (y, &dy) in s0[..UPOS_N].iter().enumerate() {
        let score = i64::from(dy);
        if beam_len == beam && score <= prev_beam[beam - 1].score {
            continue;
        }
        let mut pos = beam_len.min(beam - 1);
        if beam_len < beam {
            beam_len += 1;
        }
        while pos > 0 && score > prev_beam[pos - 1].score {
            prev_beam[pos] = prev_beam[pos - 1];
            pos -= 1;
        }
        prev_beam[pos] = UposBeamState {
            prev2: NO_TAG,
            prev1: y as u8,
            score,
        };
    }
    let min_keep0 = prev_beam[0].score - UPOS_BEAM_MARGIN_I64;
    while beam_len > 1 && prev_beam[beam_len - 1].score < min_keep0 {
        beam_len -= 1;
    }
    for slot in 0..beam_len {
        back[slot] = (0, prev_beam[slot].prev1);
    }

    for i in 1..n {
        let mut emit = [0i32; 32];
        let ko = if PRECOMPUTED {
            if let Some(se) = static_emit.get(i) {
                emit[..UPOS_N].copy_from_slice(se);
            }
            upos_emisyon_v2_context_stack(c, oz, i, &mut emit_buf)
        } else {
            upos_emisyon_v2_stack(c, oz, i, &mut emit_buf)
        };

        if beam_len == 1 {
            // Hızlı yol: tek canlı önceki durum (`num_uniq == 1`), `emit + g1 + g2` tek toplu çağrıda.
            let st = prev_beam[0];
            let p1 = st.prev1;
            let t1 = u64::from(p1) + 1;
            let t2 = if st.prev2 == NO_TAG {
                BAS
            } else {
                u64::from(st.prev2) + 1
            };
            emit_buf.extend_from_slice(&upos_gecis1_v2_dizi(&ko, t1));
            emit_buf.extend_from_slice(&upos_gecis2_dizi(&ko, t1, t2));
            reader.accumulate_i32_slice_32(emit_buf.as_slice(), &mut emit);

            let mut cur_len = 0usize;
            let mut threshold = neg_inf;
            let base = st.score;
            for (y, &dy) in emit[..UPOS_N].iter().enumerate() {
                let score = base + i64::from(dy);
                if cur_len == beam && score <= threshold {
                    continue;
                }
                let mut pos = cur_len.min(beam - 1);
                if cur_len < beam {
                    cur_len += 1;
                }
                while pos > 0 && score > cur_beam[pos - 1].score {
                    cur_beam[pos] = cur_beam[pos - 1];
                    pos -= 1;
                }
                cur_beam[pos] = UposBeamState {
                    prev2: p1,
                    prev1: y as u8,
                    score,
                };
                if cur_len == beam {
                    threshold = cur_beam[beam - 1].score;
                }
            }
            let min_keep = cur_beam[0].score - UPOS_BEAM_MARGIN_I64;
            while cur_len > 1 && cur_beam[cur_len - 1].score < min_keep {
                cur_len -= 1;
            }
            let row = i * beam;
            for slot in 0..cur_len {
                prev_beam[slot] = cur_beam[slot];
                back[row + slot] = (0, cur_beam[slot].prev1);
            }
            beam_len = cur_len;
            continue;
        }

        reader.accumulate_i32_slice_32(emit_buf.as_slice(), &mut emit);

        // Aynı `prev1` için `emit + g1` skorunu tek seferde 4-yollu boru hattıyla hesapla.
        let mut uniq_prev1 = [0u8; MAX_B];
        let mut num_uniq = 0usize;
        let mut state_to_uniq = [0u8; MAX_B];
        let mut g1_plus_emit = [[0i32; 32]; MAX_B];
        for b in 0..beam_len {
            let p1 = prev_beam[b].prev1;
            let u = match uniq_prev1[..num_uniq].iter().position(|&x| x == p1) {
                Some(pos) => pos,
                None => {
                    let pos = num_uniq;
                    uniq_prev1[pos] = p1;
                    g1_plus_emit[pos] = emit;
                    let t1 = u64::from(p1) + 1;
                    reader.accumulate_i32_slice_32(
                        &upos_gecis1_v2_dizi(&ko, t1),
                        &mut g1_plus_emit[pos],
                    );
                    num_uniq += 1;
                    pos
                }
            };
            state_to_uniq[b] = u as u8;
        }

        // Tüm `beam_len * 2` adet 2. derece geçiş anahtarını tek 4-yollu toplu sorguda ara.
        let mut g2_keys = [0u64; 32];
        let mut g2_ranges = [(0usize, 0usize); 32];
        for b in 0..beam_len {
            let st = prev_beam[b];
            let t1 = u64::from(st.prev1) + 1;
            let t2 = if st.prev2 == NO_TAG {
                BAS
            } else {
                u64::from(st.prev2) + 1
            };
            let pair = upos_gecis2_dizi(&ko, t1, t2);
            g2_keys[b * 2] = pair[0];
            g2_keys[b * 2 + 1] = pair[1];
        }
        let g2_count = beam_len * 2;
        reader.batch_find_postings(&g2_keys[..g2_count], &mut g2_ranges[..g2_count]);

        // Kesin 2. derece Markov birleştirmesi (`g1` + `emit` dışarı alındı; tamsayı toplamı kesin).
        let mut recomb_score = [[neg_inf; UPOS_N]; MAX_B];
        let mut recomb_parent = [[0u8; UPOS_N]; MAX_B];
        for b in 0..beam_len {
            let st = prev_beam[b];
            let u = state_to_uniq[b] as usize;
            let r0 = g2_ranges[b * 2];
            let r1 = g2_ranges[b * 2 + 1];
            let rs = &mut recomb_score[u];
            let rp = &mut recomb_parent[u];
            if r0.0 >= r0.1 && r1.0 >= r1.1 {
                let cand = st.score;
                for y in 0..UPOS_N {
                    if cand > rs[y] {
                        rs[y] = cand;
                        rp[y] = b as u8;
                    }
                }
            } else {
                let mut g2 = [0i32; 32];
                reader.accumulate_postings_range_32(r0, &mut g2);
                reader.accumulate_postings_range_32(r1, &mut g2);
                for y in 0..UPOS_N {
                    let cand = st.score + i64::from(g2[y]);
                    if cand > rs[y] {
                        rs[y] = cand;
                        rp[y] = b as u8;
                    }
                }
            }
        }

        let mut cur_len = 0usize;
        let mut cur_parent = [0u8; MAX_B];
        let mut threshold = neg_inf;
        for u in 0..num_uniq {
            let p1 = uniq_prev1[u];
            let rs = &recomb_score[u];
            let rp = &recomb_parent[u];
            let ge = &g1_plus_emit[u];
            for y in 0..UPOS_N {
                let score = rs[y] + i64::from(ge[y]);
                if cur_len == beam && score <= threshold {
                    continue;
                }
                let mut pos = cur_len.min(beam - 1);
                if cur_len < beam {
                    cur_len += 1;
                }
                while pos > 0 && score > cur_beam[pos - 1].score {
                    cur_beam[pos] = cur_beam[pos - 1];
                    cur_parent[pos] = cur_parent[pos - 1];
                    pos -= 1;
                }
                cur_beam[pos] = UposBeamState {
                    prev2: p1,
                    prev1: y as u8,
                    score,
                };
                cur_parent[pos] = rp[y];
                if cur_len == beam {
                    threshold = cur_beam[beam - 1].score;
                }
            }
        }
        let min_keep = cur_beam[0].score - UPOS_BEAM_MARGIN_I64;
        while cur_len > 1 && cur_beam[cur_len - 1].score < min_keep {
            cur_len -= 1;
        }

        let row = i * beam;
        for slot in 0..cur_len {
            prev_beam[slot] = cur_beam[slot];
            back[row + slot] = (cur_parent[slot], cur_beam[slot].prev1);
        }
        beam_len = cur_len;
    }

    let mut out = vec![0usize; n];
    let mut slot = 0usize;
    for i in (0..n).rev() {
        let (parent, tag) = back[i * beam + slot];
        out[i] = tag as usize;
        slot = parent as usize;
    }
    out
}

/// 2. derece demetli Viterbi UPOS çözücüsü (`(t2, t1)` Markov birleştirmeli, v2 şablonları).
fn upos_sec_viterbi2_const<S: UposScoreTable, const MAX_B: usize>(
    table: &S,
    c: &Cumle,
    oz: &UposCumleOzeti,
    beam: usize,
    f: &mut Vec<u64>,
) -> Vec<usize> {
    let n = oz.len();
    if n == 0 {
        return Vec::new();
    }
    let beam = beam.clamp(1, MAX_B);
    let empty_state = UposBeamState {
        prev2: NO_TAG,
        prev1: 0,
        score: S::DP_NEG_INF,
    };
    let mut prev_beam = [empty_state; MAX_B];
    let mut cur_beam = [empty_state; MAX_B];
    let mut back: Vec<(u8, u8)> = vec![(0, 0); n * beam];

    // Konum 0: t1 = BAS, t2 = BAS.
    let oz0 = upos_emisyon_v2_ve_ozet(c, oz, 0, f);
    let mut s0 = [S::DELTA_ZERO; UPOS_N];
    table.add_feature_slice(f, &mut s0);
    table.add_feature_slice(&upos_gecis1_v2_dizi(&oz0, BAS), &mut s0);
    table.add_feature_slice(&upos_gecis2_dizi(&oz0, BAS, BAS), &mut s0);
    let mut beam_len = 0usize;
    for (y, &dy) in s0.iter().enumerate() {
        let score = S::dp_add(S::DP_ZERO, dy);
        if beam_len == beam
            && score.partial_cmp(&prev_beam[beam - 1].score) != Some(std::cmp::Ordering::Greater)
        {
            continue;
        }
        let mut pos = beam_len.min(beam - 1);
        if beam_len < beam {
            beam_len += 1;
        }
        while pos > 0 && score > prev_beam[pos - 1].score {
            prev_beam[pos] = prev_beam[pos - 1];
            pos -= 1;
        }
        prev_beam[pos] = UposBeamState {
            prev2: NO_TAG,
            prev1: y as u8,
            score,
        };
    }
    for slot in 0..beam_len {
        back[slot] = (0, prev_beam[slot].prev1);
    }

    for i in 1..n {
        let ko = upos_emisyon_v2_ve_ozet(c, oz, i, f);
        let mut emit = [S::DELTA_ZERO; UPOS_N];
        table.add_feature_slice(f, &mut emit);

        // Aynı `prev1`'e sahip demet durumları için 1. derece geçiş skorunu yalnız 1 kez hesapla.
        let mut uniq_prev1 = [0u8; MAX_B];
        let mut num_uniq = 0usize;
        let mut state_to_uniq = [0u8; MAX_B];
        let mut g1_by_uniq = [[S::DELTA_ZERO; UPOS_N]; MAX_B];
        for b in 0..beam_len {
            let p1 = prev_beam[b].prev1;
            let u = match uniq_prev1[..num_uniq].iter().position(|&x| x == p1) {
                Some(pos) => pos,
                None => {
                    let pos = num_uniq;
                    uniq_prev1[pos] = p1;
                    let t1 = u64::from(p1) + 1;
                    table.add_feature_slice(&upos_gecis1_v2_dizi(&ko, t1), &mut g1_by_uniq[pos]);
                    num_uniq += 1;
                    pos
                }
            };
            state_to_uniq[b] = u as u8;
        }

        // Kesin 2. derece Markov birleştirmesi: aynı `(prev1, y)` durumundan yalnız en iyisi kalır.
        let mut recomb_score = [[S::DP_NEG_INF; UPOS_N]; MAX_B];
        let mut recomb_parent = [[0u8; UPOS_N]; MAX_B];
        for b in 0..beam_len {
            let st = prev_beam[b];
            let u = state_to_uniq[b] as usize;
            let t1 = u64::from(st.prev1) + 1;
            let t2 = if st.prev2 == NO_TAG {
                BAS
            } else {
                u64::from(st.prev2) + 1
            };
            let mut g2 = [S::DELTA_ZERO; UPOS_N];
            table.add_feature_slice(&upos_gecis2_dizi(&ko, t1, t2), &mut g2);
            let g1 = &g1_by_uniq[u];
            let rs = &mut recomb_score[u];
            let rp = &mut recomb_parent[u];
            for y in 0..UPOS_N {
                let cand = S::dp_add(st.score, S::delta_add(g1[y], g2[y]));
                if cand > rs[y] {
                    rs[y] = cand;
                    rp[y] = b as u8;
                }
            }
        }

        let mut cur_len = 0usize;
        let mut cur_parent = [0u8; MAX_B];
        for u in 0..num_uniq {
            let p1 = uniq_prev1[u];
            let rs = &recomb_score[u];
            let rp = &recomb_parent[u];
            for y in 0..UPOS_N {
                let score = S::dp_add(rs[y], emit[y]);
                if cur_len == beam
                    && score.partial_cmp(&cur_beam[beam - 1].score)
                        != Some(std::cmp::Ordering::Greater)
                {
                    continue;
                }
                let mut pos = cur_len.min(beam - 1);
                if cur_len < beam {
                    cur_len += 1;
                }
                while pos > 0 && score > cur_beam[pos - 1].score {
                    cur_beam[pos] = cur_beam[pos - 1];
                    cur_parent[pos] = cur_parent[pos - 1];
                    pos -= 1;
                }
                cur_beam[pos] = UposBeamState {
                    prev2: p1,
                    prev1: y as u8,
                    score,
                };
                cur_parent[pos] = rp[y];
            }
        }

        let row = i * beam;
        for slot in 0..cur_len {
            prev_beam[slot] = cur_beam[slot];
            back[row + slot] = (cur_parent[slot], cur_beam[slot].prev1);
        }
        beam_len = cur_len;
    }

    let mut out = vec![0usize; n];
    let mut slot = 0usize;
    for i in (0..n).rev() {
        let (parent, tag) = back[i * beam + slot];
        out[i] = tag as usize;
        slot = parent as usize;
    }
    out
}

fn upos_sec_viterbi2_ic<S: UposScoreTable>(
    table: &S,
    c: &Cumle,
    oz: &UposCumleOzeti,
    beam: usize,
    f: &mut Vec<u64>,
) -> Vec<usize> {
    if beam <= UPOS_VITERBI_BEAM {
        upos_sec_viterbi2_const::<S, UPOS_VITERBI_BEAM>(table, c, oz, beam, f)
    } else {
        upos_sec_viterbi2_const::<S, UPOS_MAX_BEAM>(table, c, oz, beam, f)
    }
}

impl UposModel {
    /// Yapılandırılmış Viterbi UPOS seçimi; `kok` kök modelinin seçimleri, `c.turler` hazır olmalı.
    /// Geriye dönük uyumluluk için `sec_with_lemma(c, kok, None)` çağrısına yönlendirilir.
    pub fn sec(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        self.sec_with_lemma(c, kok, None)
    }

    /// Seçilen Havuz-3 lemma adaylarını (`chosen_lemma`) da bağlama katan 2. derece Viterbi UPOS seçimi.
    pub fn sec_with_lemma(
        &self,
        c: &Cumle,
        kok: &[Option<Analysis>],
        chosen_lemma: Option<&[Option<Analysis>]>,
    ) -> Vec<usize> {
        self.sec_viterbi2_with_lemma(c, kok, chosen_lemma, UPOS_VITERBI_BEAM)
    }

    /// Karşılaştırma ve ablasyon için soldan sağa açgözlü UPOS seçimi.
    pub fn sec_acgozlu(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        self.sec_acgozlu_with_lemma(c, kok, None)
    }

    /// Seçilen lemma adaylarıyla soldan sağa açgözlü UPOS seçimi.
    pub fn sec_acgozlu_with_lemma(
        &self,
        c: &Cumle,
        kok: &[Option<Analysis>],
        chosen_lemma: Option<&[Option<Analysis>]>,
    ) -> Vec<usize> {
        let oz = UposCumleOzeti::from_slices(c, kok, chosen_lemma);
        let mut f = Vec::with_capacity(112);
        upos_sec_acgozlu_ic(self, c, &oz, &mut f)
    }

    /// 1. derece kesin Viterbi UPOS seçimi (`17 × 17`, `t1` geçiş özellikleri).
    pub fn sec_viterbi1(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        self.sec_viterbi1_with_lemma(c, kok, None)
    }

    /// Seçilen lemma adaylarıyla 1. derece kesin Viterbi UPOS seçimi (`17 × 17`).
    pub fn sec_viterbi1_with_lemma(
        &self,
        c: &Cumle,
        kok: &[Option<Analysis>],
        chosen_lemma: Option<&[Option<Analysis>]>,
    ) -> Vec<usize> {
        let oz = UposCumleOzeti::from_slices(c, kok, chosen_lemma);
        let mut f = Vec::with_capacity(112);
        upos_sec_viterbi1_ic(self, c, &oz, &mut f)
    }

    /// 2. derece demetli Viterbi UPOS seçimi (`beam` genişliğinde, v2 şablonları).
    pub fn sec_viterbi2(&self, c: &Cumle, kok: &[Option<Analysis>], beam: usize) -> Vec<usize> {
        self.sec_viterbi2_with_lemma(c, kok, None, beam)
    }

    /// Seçilen lemma adaylarıyla 2. derece demetli Viterbi UPOS seçimi (`beam` genişliğinde).
    pub fn sec_viterbi2_with_lemma(
        &self,
        c: &Cumle,
        kok: &[Option<Analysis>],
        chosen_lemma: Option<&[Option<Analysis>]>,
        beam: usize,
    ) -> Vec<usize> {
        let oz = UposCumleOzeti::from_slices(c, kok, chosen_lemma);
        let mut f = Vec::with_capacity(112);
        upos_sec_viterbi2_ic(self, c, &oz, beam, &mut f)
    }

    /// Önceden hesaplanmış `UposCumleOzeti` üzerinden 2. derece demetli Viterbi UPOS seçimi.
    pub fn sec_viterbi2_ozet(&self, c: &Cumle, oz: &UposCumleOzeti, beam: usize) -> Vec<usize> {
        let mut f = Vec::with_capacity(112);
        upos_sec_viterbi2_ic(self, c, oz, beam, &mut f)
    }

    /// Önceden hesaplanmış `UposCumleOzeti` üzerinden 1. derece Viterbi UPOS seçimi.
    pub fn sec_viterbi1_ozet(&self, c: &Cumle, oz: &UposCumleOzeti) -> Vec<usize> {
        let mut f = Vec::with_capacity(112);
        upos_sec_viterbi1_ic(self, c, oz, &mut f)
    }

    /// Önceden hesaplanmış `UposCumleOzeti` üzerinden açgözlü UPOS seçimi.
    pub fn sec_acgozlu_ozet(&self, c: &Cumle, oz: &UposCumleOzeti) -> Vec<usize> {
        let mut f = Vec::with_capacity(112);
        upos_sec_acgozlu_ic(self, c, oz, &mut f)
    }
}

impl QuantizedUposModel {
    /// Sıfır kopyalı yapılandırılmış Viterbi UPOS seçimi (`data/upos.kkm1`); `I16Linear` modunda
    /// saf tam sayılı (`i32`/`i64`) iç döngü kullanır. Geriye dönük uyumluluk için
    /// `sec_with_lemma(c, kok, None)` çağrısına yönlendirilir.
    pub fn sec(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        self.sec_with_lemma(c, kok, None)
    }

    /// Seçilen Havuz-3 lemma adaylarını (`chosen_lemma`) da bağlama katan sıfır kopyalı
    /// 2. derece demetli Viterbi UPOS seçimi.
    pub fn sec_with_lemma(
        &self,
        c: &Cumle,
        kok: &[Option<Analysis>],
        chosen_lemma: Option<&[Option<Analysis>]>,
    ) -> Vec<usize> {
        self.sec_viterbi2_with_lemma(c, kok, chosen_lemma, UPOS_VITERBI_BEAM)
    }

    /// Sıfır `Analysis` klonlamalı iç kaskad girişi (`cumle_tam_sec_pos_koru` için).
    #[cfg(feature = "ud")]
    pub(crate) fn sec_with_lemma_indexed(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
        kok_idx: &[Option<usize>],
        lemma_adaylari: &[Vec<Analysis>],
        lemma_idx: &[Option<usize>],
    ) -> Vec<usize> {
        let oz = UposCumleOzeti::from_fn(
            c,
            kok_idx.len(),
            |i| kok_idx[i].and_then(|k| adaylar.get(i).and_then(|v| v.get(k))),
            |i| {
                lemma_idx
                    .get(i)
                    .copied()
                    .flatten()
                    .and_then(|k| lemma_adaylari.get(i).and_then(|v| v.get(k)))
            },
        );
        self.sec_viterbi2_ozet(c, &oz, UPOS_VITERBI_BEAM)
    }

    /// Önceden önbelleklenmiş 53 durağan emisyon puanıyla sıfır-klonlu `I16Linear` UPOS v2 seçimi.
    #[cfg(feature = "ud")]
    pub(crate) fn sec_viterbi2_i16_precomputed(
        &self,
        c: &Cumle,
        oz: &UposCumleOzeti,
        static_emit: &[[i32; 17]],
    ) -> Vec<usize> {
        let reader = self.as_reader();
        upos_sec_viterbi2_i16_const::<UPOS_VITERBI_BEAM, true>(
            reader,
            c,
            oz,
            static_emit,
            UPOS_VITERBI_BEAM,
        )
    }

    fn sec_viterbi2_ozet(&self, c: &Cumle, oz: &UposCumleOzeti, beam: usize) -> Vec<usize> {
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => {
                if beam <= UPOS_VITERBI_BEAM {
                    upos_sec_viterbi2_i16_const::<UPOS_VITERBI_BEAM, false>(
                        reader,
                        c,
                        oz,
                        &[],
                        beam,
                    )
                } else {
                    upos_sec_viterbi2_i16_const::<UPOS_MAX_BEAM, false>(reader, c, oz, &[], beam)
                }
            }
            QuantType::F32 => {
                let mut f = Vec::with_capacity(128);
                upos_sec_viterbi2_ic(&Kkm1UposF32(reader), c, oz, beam, &mut f)
            }
        }
    }

    /// Karşılaştırma ve ablasyon için soldan sağa açgözlü sıfır kopyalı UPOS seçimi.
    pub fn sec_acgozlu(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        self.sec_acgozlu_with_lemma(c, kok, None)
    }

    /// Seçilen lemma adaylarıyla soldan sağa açgözlü sıfır kopyalı UPOS seçimi.
    pub fn sec_acgozlu_with_lemma(
        &self,
        c: &Cumle,
        kok: &[Option<Analysis>],
        chosen_lemma: Option<&[Option<Analysis>]>,
    ) -> Vec<usize> {
        let oz = UposCumleOzeti::from_slices(c, kok, chosen_lemma);
        let mut f = Vec::with_capacity(112);
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => upos_sec_acgozlu_ic(&Kkm1UposI16(reader), c, &oz, &mut f),
            QuantType::F32 => upos_sec_acgozlu_ic(&Kkm1UposF32(reader), c, &oz, &mut f),
        }
    }

    /// 1. derece kesin Viterbi sıfır kopyalı UPOS seçimi (`17 × 17`).
    pub fn sec_viterbi1(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        self.sec_viterbi1_with_lemma(c, kok, None)
    }

    /// Seçilen lemma adaylarıyla 1. derece kesin Viterbi sıfır kopyalı UPOS seçimi (`17 × 17`).
    pub fn sec_viterbi1_with_lemma(
        &self,
        c: &Cumle,
        kok: &[Option<Analysis>],
        chosen_lemma: Option<&[Option<Analysis>]>,
    ) -> Vec<usize> {
        let oz = UposCumleOzeti::from_slices(c, kok, chosen_lemma);
        let mut f = Vec::with_capacity(112);
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => upos_sec_viterbi1_ic(&Kkm1UposI16(reader), c, &oz, &mut f),
            QuantType::F32 => upos_sec_viterbi1_ic(&Kkm1UposF32(reader), c, &oz, &mut f),
        }
    }

    /// 2. derece demetli Viterbi sıfır kopyalı UPOS seçimi (`beam` genişliğinde).
    pub fn sec_viterbi2(&self, c: &Cumle, kok: &[Option<Analysis>], beam: usize) -> Vec<usize> {
        self.sec_viterbi2_with_lemma(c, kok, None, beam)
    }

    /// Seçilen lemma adaylarıyla 2. derece demetli Viterbi sıfır kopyalı UPOS seçimi (`beam` genişliğinde).
    pub fn sec_viterbi2_with_lemma(
        &self,
        c: &Cumle,
        kok: &[Option<Analysis>],
        chosen_lemma: Option<&[Option<Analysis>]>,
        beam: usize,
    ) -> Vec<usize> {
        let oz = UposCumleOzeti::from_slices(c, kok, chosen_lemma);
        self.sec_viterbi2_ozet(c, &oz, beam)
    }
}

#[cfg(test)]
mod tests {
    use super::{FastAdayOzeti, gecis_cift_anahtarlar, gecis_ptam_anahtar, tekli_anahtarlar};
    use crate::Analyzer;
    use crate::disambig::context::{Cumle, KonumBaglami};
    use crate::disambig::features::{FeatureSchema, SecimAdayOzeti, ozellikler};

    #[test]
    fn fast_aday_ozeti_matches_secim_aday_ozeti_bit_for_bit() {
        let c = Analyzer::new();
        let kelimeler = [
            "kitaplarımızdan",
            "evdekiler",
            "masanınkiler",
            "gözlükçülerimizdenmiş",
            "yapabildiğince",
            "okuyamadım",
            "eskimiş",
            "geliyormuşsunuz",
            "benimkini",
            "onların",
            "çocukçasına",
            "güzelleştirebilecekmiş",
            "Türkiye'den",
            "1923'te",
            "değilmiş",
            "gibiydiler",
        ];
        let mut checked = 0usize;
        for w in kelimeler {
            for a in c.analyze(w) {
                let fast = FastAdayOzeti::cikar(&a);
                let orig = SecimAdayOzeti::cikar(&a);
                assert_eq!(
                    (
                        fast.t,
                        fast.r,
                        fast.son,
                        fast.dizi,
                        fast.st,
                        fast.cek,
                        fast.ek_say,
                        fast.tamlayan
                    ),
                    (
                        orig.t,
                        orig.r,
                        orig.son,
                        orig.dizi,
                        orig.st,
                        orig.cek,
                        orig.ek_say,
                        orig.tamlayan
                    ),
                    "FastAdayOzeti mismatch for {w}: {a:?}"
                );
                checked += 1;
            }
        }
        assert!(checked > 25);
    }

    #[test]
    fn v3_pruned_viterbi_hot_path_matches_features_bit_for_bit() {
        let c = Analyzer::new();
        let cumleler: &[&[&str]] = &[
            &["Benim", "kitabımı", "aldın", "mı", "?"],
            &["Senin", "kitaplarını", "okudum", "."],
            &["Onun", "evine", "gitti", "."],
            &["Bizim", "okulumuzun", "bahçesinde", "bekledik", "."],
            &["Sizin", "sözleriniz", "çok", "önemli", "."],
            &["Onların", "kararları", "yarın", "açıklanacak", "."],
            &["Ali", "kitabını", "aldı", "."],
            &["Sen", "Ali'nin", "kitabını", "aldın", "."],
            &["Gelen", "adam", "gelecek", "hafta", "gidecek", "."],
            &["Yüzü", "güldü", ",", "kazı", "başladı", "."],
            &[
                "Bilinmeyenxyz",
                "kelimesinden",
                "sonra",
                "evine",
                "gittin",
                ".",
            ],
        ];

        let mut pairs_checked = 0usize;
        let mut h63_64_hit = 0usize;
        let mut feat_buf = Vec::new();
        let mut hot_buf = Vec::new();

        for kelimeler in cumleler {
            let adaylar: Vec<Vec<_>> = kelimeler.iter().map(|w| c.analyze(w)).collect();
            let cu = Cumle::new(kelimeler);
            for (i, ad) in adaylar.iter().enumerate() {
                let kb = KonumBaglami::cikar(&cu, i);
                let prev_list: Vec<Option<&crate::Analysis>> =
                    if i == 0 || adaylar[i - 1].is_empty() {
                        vec![None]
                    } else {
                        std::iter::once(None)
                            .chain(adaylar[i - 1].iter().map(Some))
                            .collect()
                    };
                for a in ad {
                    let a_oz = FastAdayOzeti::cikar(a);
                    for &onceki in &prev_list {
                        let p_oz = onceki.map(FastAdayOzeti::cikar);
                        let ptam = p_oz.as_ref().map_or(0, |o| o.tamlayan);

                        ozellikler(&cu, i, a, onceki, &mut feat_buf);
                        let mut via_enum = Vec::new();
                        FeatureSchema::V3Pruned.extract(&cu, i, a, onceki, &mut via_enum);
                        assert_eq!(feat_buf, via_enum);

                        hot_buf.clear();
                        let (tekli, tlen) = tekli_anahtarlar(&kb, kb.w, kb.w3, &a_oz);
                        if tlen == 24 {
                            h63_64_hit += 1;
                        }
                        hot_buf.extend_from_slice(&tekli[..tlen]);
                        hot_buf.push(gecis_ptam_anahtar(&a_oz, ptam));
                        hot_buf.extend_from_slice(&gecis_cift_anahtarlar(&a_oz, p_oz.as_ref()));

                        #[cfg(feature = "train-hooks")]
                        {
                            let oz_hook = super::V3AdayOzeti::cikar(a);
                            let p_hook = onceki.map(super::V3AdayOzeti::cikar);
                            let (hk_t, hk_len) = super::v3_tekli_anahtarlar(&cu, i, None, &oz_hook);
                            let hk_g = super::v3_gecis_anahtarlar(&oz_hook, p_hook.as_ref());
                            let mut hk_all = Vec::with_capacity(hk_len + 9);
                            hk_all.extend_from_slice(&hk_t[..hk_len]);
                            hk_all.extend_from_slice(&hk_g);
                            hk_all.sort_unstable();
                            let mut hot_sorted = hot_buf.clone();
                            hot_sorted.sort_unstable();
                            assert_eq!(hk_all, hot_sorted, "train-hooks v3 keys mismatch");
                        }

                        feat_buf.sort_unstable();
                        hot_buf.sort_unstable();
                        assert_eq!(
                            hot_buf, feat_buf,
                            "viterbi hot-path != features::ozellikler at {kelimeler:?} i={i} a={a:?} onceki={onceki:?}"
                        );
                        pairs_checked += 1;
                    }
                }
            }
            assert!(
                cu.baglam.get().is_none(),
                "V3Pruned feature extraction must not populate AdayBaglami"
            );
        }
        assert!(pairs_checked > 200);
        assert!(
            h63_64_hit > 0,
            "test corpus must exercise h(63, 64) genitive-possessive path"
        );
    }

    #[test]
    fn v3_pruned_viterbi_skips_candidate_context_prepass() {
        let c = Analyzer::new();
        let m = crate::disambig::secim_modeli();
        let kelimeler = &["Senin", "kitabını", "okudum", "."];
        let adaylar: Vec<Vec<_>> = kelimeler.iter().map(|w| c.analyze(w)).collect();
        let cu = Cumle::new(kelimeler);
        assert!(cu.baglam.get().is_none());
        let _ = m.sec_viterbi(&cu, &adaylar);
        assert!(
            cu.baglam.get().is_none(),
            "V3Pruned sec_viterbi must skip AdayBaglami pre-pass"
        );
        let _ = m.sec_acgozlu(&cu, &adaylar);
        assert!(
            cu.baglam.get().is_none(),
            "V3Pruned sec_acgozlu must skip AdayBaglami pre-pass"
        );
    }

    #[cfg(feature = "ud")]
    #[test]
    fn upos_sec_with_lemma_matches_backwards_compat_when_none() {
        let c = Analyzer::new();
        let qm = crate::ud::upos::upos_modeli();
        let mut raw = crate::disambig::Model::default();
        raw.agirlik
            .insert(crate::disambig::upos_anahtar(super::h(100, &[]), 7), 1.5);
        let um = crate::disambig::UposModel::modelden(&raw);

        let cumleler: &[&[&str]] = &[
            &[],
            &["Gel", "."],
            &["Ali", "kitabını", "aldı", "."],
            &[
                "Kısa",
                "vadeli",
                "anlaşma",
                "önemli",
                "satış",
                "sağladı",
                ".",
            ],
            &["https://a.tr", "🚀"],
        ];
        for kelimeler in cumleler {
            let lemma_pos: Vec<Vec<_>> = kelimeler
                .iter()
                .map(|w| c.lemma_candidates_preserving_pos(w))
                .collect();
            let mut cu = Cumle::new(kelimeler);
            cu.turleri_kur(&lemma_pos);
            let kok = c.disambiguate(kelimeler);

            assert_eq!(
                qm.sec_with_lemma(&cu, &kok, None),
                qm.sec(&cu, &kok),
                "QuantizedUposModel::sec_with_lemma(None) != sec for {kelimeler:?}"
            );
            assert_eq!(
                um.sec_with_lemma(&cu, &kok, None),
                um.sec(&cu, &kok),
                "UposModel::sec_with_lemma(None) != sec for {kelimeler:?}"
            );
        }
    }
}
