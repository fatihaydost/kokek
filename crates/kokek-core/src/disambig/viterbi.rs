//! Exact Viterbi and greedy sequence decoders shared cleanly between zero-copy
//! [`QuantizedModel`] (`KKM1`) and mutable training [`Model`] (`HashMap`) via a monomorphized
//! `ScoreTable` trait (zero dynamic dispatch, integer `i32` inner loops for `I16Linear`).

use crate::automaton::Analysis;

use super::context::{Cumle, KonumBaglami};
use super::features::{
    BAS, OzellikFn, SecimAdayOzeti, UPOS, h, ozellikler, upos_emisyon_ve_ozet, upos_gecis1_dizi,
    upos_gecis2_dizi, upos_ozellikleri,
};
use super::kkm1::{
    Kkm1ScalarReader, Kkm1UposReader, QuantType, QuantizedModel, QuantizedUposModel, RadixIndex,
};
use super::model::{Model, UposModel};

/// Monomorphized weight-lookup & accumulation interface for Viterbi / greedy decoders.
pub(crate) trait ScoreTable {
    type Acc: Copy;

    fn acc_zero(&self) -> Self::Acc;
    fn acc_add(&self, acc: Self::Acc, key: u64) -> Self::Acc;
    fn acc_finish(&self, acc: Self::Acc) -> f32;

    #[inline]
    fn score_slice(&self, features: &[u64]) -> f32 {
        let mut acc = self.acc_zero();
        for &k in features {
            acc = self.acc_add(acc, k);
        }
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

fn geri_coz(
    bitis: usize,
    bas: usize,
    dp: &[f32],
    izler: &[Vec<usize>],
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
            k = izler[j][k];
        }
    }
}

/// Önceki kelimeden bağımsız (tekli) `ozellikler` puanı.
#[inline]
fn tekli_skor<S: ScoreTable>(
    model: &S,
    kb: &KonumBaglami,
    w: u64,
    w3: u64,
    a: &SecimAdayOzeti,
) -> f32 {
    let (t, r, son, dizi, st, cek) = (a.t, a.r, a.son, a.dizi, a.st, a.cek);
    let mut s = model.acc_zero();
    s = model.acc_add(s, h(1, &[t]));
    s = model.acc_add(s, h(2, &[r]));
    s = model.acc_add(s, h(3, &[r, t]));
    s = model.acc_add(s, h(4, &[dizi]));
    s = model.acc_add(s, h(5, &[t, dizi]));
    s = model.acc_add(s, h(6, &[son]));
    s = model.acc_add(s, h(7, &[t, son]));
    s = model.acc_add(s, h(8, &[t, a.ek_say]));
    s = model.acc_add(s, h(9, &[w, r]));
    s = model.acc_add(s, h(10, &[w, r, t]));
    s = model.acc_add(s, h(11, &[w, t, st]));
    s = model.acc_add(s, h(12, &[kb.buyuk, kb.ilk, t]));
    s = model.acc_add(s, h(13, &[w3, t, son]));
    s = model.acc_add(s, h(14, &[kb.p, t]));
    s = model.acc_add(s, h(15, &[kb.p, r]));
    s = model.acc_add(s, h(16, &[kb.p2, t, son]));
    s = model.acc_add(s, h(17, &[kb.n, t]));
    s = model.acc_add(s, h(18, &[kb.n3, t, son]));
    s = model.acc_add(s, h(51, &[st, cek, son]));
    s = model.acc_add(s, h(52, &[kb.buyuk, kb.ilk, st, cek, son]));
    s = model.acc_add(s, h(55, &[kb.p2, st, cek, son]));
    s = model.acc_add(s, h(56, &[kb.n2, st, cek, son]));
    s = model.acc_add(s, h(58, &[kb.yuklem_mi, st, son]));
    s = model.acc_add(s, h(68, &[kb.sag_ipucu, st, cek, son]));
    s = model.acc_add(s, h(69, &[kb.sag_ipucu, t, a.son_yapim]));
    let (cogul, iyelik) = (cek >> 4, cek & 15);
    if iyelik != 0 && kb.tam != 0 {
        s = model.acc_add(s, h(63, &[kb.tam, iyelik]));
        s = model.acc_add(s, h(64, &[kb.tam, cogul, iyelik]));
    }
    model.acc_finish(s)
}

/// Yalnız önceki adaya (`onceki`) bağlı `ozellikler` geçiş puanı.
#[inline]
fn gecis_skor<S: ScoreTable>(
    model: &S,
    kb: &KonumBaglami,
    a: &SecimAdayOzeti,
    onceki: Option<&SecimAdayOzeti>,
) -> f32 {
    let (pt, pson, pr, pst, pcek, ptam) = onceki.map_or((BAS, BAS, BAS, BAS, BAS, 0), |o| {
        (o.t, o.son, o.r, o.st, o.cek, o.tamlayan)
    });
    let (t, r, son, st, cek) = (a.t, a.r, a.son, a.st, a.cek);
    let mut s = model.acc_zero();
    s = model.acc_add(s, h(19, &[pt, t]));
    s = model.acc_add(s, h(20, &[pt, pson, t, son]));
    s = model.acc_add(s, h(21, &[pr, r]));
    s = model.acc_add(s, h(53, &[ptam, st, cek, son]));
    s = model.acc_add(s, h(54, &[kb.sonraki_fiil, ptam, st, cek, son]));
    s = model.acc_add(s, h(57, &[pst, pson, pcek, st, cek, son]));
    s = model.acc_add(s, h(59, &[kb.ykisi, kb.yetken, ptam, cek, son]));
    s = model.acc_add(s, h(90, &[pst, st]));
    s = model.acc_add(s, h(91, &[pson, st]));
    s = model.acc_add(s, h(92, &[pst, cek, son]));
    s = model.acc_add(s, h(93, &[pson, cek]));
    let iyelik = cek & 15;
    if iyelik != 0 {
        s = model.acc_add(s, h(94, &[kb.tam, kb.oz, kb.ykisi, ptam, iyelik]));
        if kb.oz != 0 {
            s = model.acc_add(s, h(65, &[kb.oz, ptam, iyelik]));
            s = model.acc_add(s, h(66, &[kb.oz, kb.ykisi, ptam, iyelik]));
        }
        if kb.ykisi != 0 {
            s = model.acc_add(s, h(67, &[kb.ykisi, ptam, iyelik]));
        }
    }
    model.acc_finish(s)
}

fn sec_viterbi_ic<S: ScoreTable>(
    model: &S,
    c: &Cumle,
    adaylar: &[Vec<Analysis>],
    aday_w_w3: Option<&[Vec<(u64, u64)>]>,
    aday_ek_puan: Option<&[Vec<f32>]>,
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
    c.baglam_kur(adaylar);

    let mut secim = vec![None; n];
    let mut geri_iz: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut dp_onceki: Vec<f32> = Vec::new();
    let mut dp_simdi: Vec<f32> = Vec::new();
    let mut oz_onceki: Vec<SecimAdayOzeti> = Vec::new();
    let mut oz_simdi: Vec<SecimAdayOzeti> = Vec::new();
    let mut zincir_bas: Option<usize> = None;

    for (i, aday) in adaylar.iter().enumerate() {
        let k_say = aday.len();
        if k_say == 0 {
            if let Some(bas) = zincir_bas.take() {
                geri_coz(i, bas, &dp_onceki, &geri_iz, &mut secim);
            }
            dp_onceki.clear();
            oz_onceki.clear();
            geri_iz.push(Vec::new());
            continue;
        }

        let m = dp_onceki.len();
        if zincir_bas.is_none() {
            zincir_bas = Some(i);
        }

        // Darboğaz: önceki konum en fazla 1 adaylı ve bu konum 1 adaylıysa dallanma yok;
        // yalnız sonraki konum çok adaylıysa bu tek adayın özeti gerekecek.
        if m <= 1 && k_say == 1 {
            geri_iz.push(vec![0]);
            dp_onceki.clear();
            dp_onceki.push(0.0);
            oz_onceki.clear();
            if adaylar.get(i + 1).is_some_and(|sonraki| sonraki.len() > 1) {
                oz_onceki.push(SecimAdayOzeti::cikar(&aday[0]));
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
        oz_simdi.extend(aday.iter().map(SecimAdayOzeti::cikar));
        dp_simdi.clear();
        dp_simdi.reserve(k_say);

        if m == 0 {
            geri_iz.push(vec![0; k_say]);
            for (j, a_oz) in oz_simdi.iter().enumerate() {
                let (w, w3) = aday_w(j);
                dp_simdi.push(
                    tekli_skor(model, &kb, w, w3, a_oz)
                        + aday_ek(j)
                        + gecis_skor(model, &kb, a_oz, None),
                );
            }
        } else if m == 1 {
            if oz_onceki.is_empty() {
                oz_onceki.push(SecimAdayOzeti::cikar(&adaylar[i - 1][0]));
            }
            let p_oz = &oz_onceki[0];
            let taban = dp_onceki[0];
            geri_iz.push(vec![0; k_say]);
            for (j, a_oz) in oz_simdi.iter().enumerate() {
                let (w, w3) = aday_w(j);
                dp_simdi.push(
                    taban
                        + tekli_skor(model, &kb, w, w3, a_oz)
                        + aday_ek(j)
                        + gecis_skor(model, &kb, a_oz, Some(p_oz)),
                );
            }
        } else if k_say == 1 {
            let a_oz = &oz_simdi[0];
            let mut en_p = 0usize;
            let mut en_s = f32::NEG_INFINITY;
            for (p, &p_skor) in dp_onceki.iter().enumerate() {
                let s = p_skor + gecis_skor(model, &kb, a_oz, Some(&oz_onceki[p]));
                if s > en_s {
                    en_s = s;
                    en_p = p;
                }
            }
            geri_iz.push(vec![en_p]);
            // Tek düğüm darboğazından sonra göreli fark sıfırlanır.
            dp_simdi.push(0.0);
        } else {
            let mut iz = Vec::with_capacity(k_say);
            for (j, a_oz) in oz_simdi.iter().enumerate() {
                let (w, w3) = aday_w(j);
                let tekli = tekli_skor(model, &kb, w, w3, a_oz) + aday_ek(j);
                let mut en_p = 0usize;
                let mut en_s = f32::NEG_INFINITY;
                for (p, &p_skor) in dp_onceki.iter().enumerate() {
                    let s = p_skor + gecis_skor(model, &kb, a_oz, Some(&oz_onceki[p]));
                    if s > en_s {
                        en_s = s;
                        en_p = p;
                    }
                }
                iz.push(en_p);
                dp_simdi.push(tekli + en_s);
            }
            geri_iz.push(iz);
        }

        std::mem::swap(&mut dp_onceki, &mut dp_simdi);
        std::mem::swap(&mut oz_onceki, &mut oz_simdi);
    }

    if let Some(bas) = zincir_bas {
        geri_coz(n, bas, &dp_onceki, &geri_iz, &mut secim);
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
    let mut geri_iz: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut dp_onceki: Vec<f32> = Vec::new();
    let mut dp_simdi: Vec<f32> = Vec::new();
    let mut f = Vec::new();
    let mut zincir_bas: Option<usize> = None;

    for (i, aday) in adaylar.iter().enumerate() {
        let k_say = aday.len();
        if k_say == 0 {
            if let Some(bas) = zincir_bas.take() {
                geri_coz(i, bas, &dp_onceki, &geri_iz, &mut secim);
            }
            dp_onceki.clear();
            geri_iz.push(Vec::new());
            continue;
        }
        let m = dp_onceki.len();
        if zincir_bas.is_none() {
            zincir_bas = Some(i);
        }
        if m <= 1 && k_say == 1 {
            geri_iz.push(vec![0]);
            dp_onceki.clear();
            dp_onceki.push(0.0);
            continue;
        }
        dp_simdi.clear();
        dp_simdi.reserve(k_say);
        if m == 0 {
            geri_iz.push(vec![0; k_say]);
            for a in aday {
                ozellik(c, i, a, None, &mut f);
                dp_simdi.push(model.score_slice(&f));
            }
        } else if m == 1 {
            let onceki = Some(&adaylar[i - 1][0]);
            let taban = dp_onceki[0];
            geri_iz.push(vec![0; k_say]);
            for a in aday {
                ozellik(c, i, a, onceki, &mut f);
                dp_simdi.push(taban + model.score_slice(&f));
            }
        } else {
            let mut iz = Vec::with_capacity(k_say);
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
                iz.push(en_p);
                dp_simdi.push(if k_say == 1 { 0.0 } else { en_s });
            }
            geri_iz.push(iz);
        }
        std::mem::swap(&mut dp_onceki, &mut dp_simdi);
    }

    if let Some(bas) = zincir_bas {
        geri_coz(n, bas, &dp_onceki, &geri_iz, &mut secim);
    }
    secim
}

fn sec_acgozlu_ile_ic<S: ScoreTable>(
    model: &S,
    c: &Cumle,
    adaylar: &[Vec<Analysis>],
    ozellik: OzellikFn,
) -> Vec<Option<usize>> {
    let mut secim: Vec<Option<usize>> = Vec::with_capacity(adaylar.len());
    let mut f = Vec::new();
    for (i, aday) in adaylar.iter().enumerate() {
        if aday.len() == 1 {
            secim.push(Some(0));
            continue;
        }
        let onceki = i
            .checked_sub(1)
            .and_then(|j| secim[j].map(|s| &adaylar[j][s]));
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
        if adaylar.iter().any(|a| a.len() > 1) {
            c.baglam_kur(adaylar);
        }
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

    #[inline]
    fn sec_viterbi_dispatch(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analysis>],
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
        if adaylar.iter().any(|a| a.len() > 1) {
            c.baglam_kur(adaylar);
        }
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
    kok: &[Option<Analysis>],
) -> Vec<usize> {
    let (mut t1, mut t2) = (BAS, BAS);
    let mut f = Vec::with_capacity(64);
    let mut v = Vec::with_capacity(kok.len());
    for (i, a) in kok.iter().enumerate() {
        upos_ozellikleri(c, i, a.as_ref(), t1, t2, &mut f);
        let mut s = [S::DELTA_ZERO; UPOS_N];
        for &k in &f {
            table.add_feature(k, &mut s);
        }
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
    kok: &[Option<Analysis>],
) -> Vec<usize> {
    let n = kok.len();
    if n == 0 {
        return Vec::new();
    }
    let mut back: Vec<[u8; UPOS_N]> = vec![[0u8; UPOS_N]; n];
    let mut prev_dp = [S::DP_ZERO; UPOS_N];
    let mut f = Vec::with_capacity(64);

    let oz0 = upos_emisyon_ve_ozet(c, 0, kok[0].as_ref(), &mut f);
    let mut s0 = [S::DELTA_ZERO; UPOS_N];
    for &k in &f {
        table.add_feature(k, &mut s0);
    }
    for k in upos_gecis1_dizi(&oz0, BAS) {
        table.add_feature(k, &mut s0);
    }
    for y in 0..UPOS_N {
        prev_dp[y] = S::dp_add(S::DP_ZERO, s0[y]);
    }

    for (i, a) in kok.iter().enumerate().skip(1) {
        let oz = upos_emisyon_ve_ozet(c, i, a.as_ref(), &mut f);
        let mut emit = [S::DELTA_ZERO; UPOS_N];
        for &k in &f {
            table.add_feature(k, &mut emit);
        }
        let mut cur_dp = [S::DP_NEG_INF; UPOS_N];
        let mut bp = [0u8; UPOS_N];
        for (p, &p_score) in prev_dp.iter().enumerate() {
            let t1 = p as u64 + 1;
            let mut g1 = [S::DELTA_ZERO; UPOS_N];
            for k in upos_gecis1_dizi(&oz, t1) {
                table.add_feature(k, &mut g1);
            }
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
        back[i] = bp;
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

/// 2. derece demetli Viterbi UPOS çözücüsü (`(t2, t1)` Markov birleştirmeli, tüm `h(100..163)`).
fn upos_sec_viterbi2_ic<S: UposScoreTable>(
    table: &S,
    c: &Cumle,
    kok: &[Option<Analysis>],
    beam: usize,
) -> Vec<usize> {
    let n = kok.len();
    if n == 0 {
        return Vec::new();
    }
    let beam = beam.clamp(1, UPOS_MAX_BEAM);
    let mut f = Vec::with_capacity(64);
    let empty_state = UposBeamState {
        prev2: NO_TAG,
        prev1: 0,
        score: S::DP_NEG_INF,
    };
    let mut prev_beam = [empty_state; UPOS_MAX_BEAM];
    let mut cur_beam = [empty_state; UPOS_MAX_BEAM];
    let mut back: Vec<(u8, u8)> = vec![(0, 0); n * beam];

    // Konum 0: t1 = BAS, t2 = BAS.
    let oz0 = upos_emisyon_ve_ozet(c, 0, kok[0].as_ref(), &mut f);
    let mut s0 = [S::DELTA_ZERO; UPOS_N];
    for &k in &f {
        table.add_feature(k, &mut s0);
    }
    for k in upos_gecis1_dizi(&oz0, BAS) {
        table.add_feature(k, &mut s0);
    }
    for k in upos_gecis2_dizi(&oz0, BAS, BAS) {
        table.add_feature(k, &mut s0);
    }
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

    for (i, a) in kok.iter().enumerate().skip(1) {
        let oz = upos_emisyon_ve_ozet(c, i, a.as_ref(), &mut f);
        let mut emit = [S::DELTA_ZERO; UPOS_N];
        for &k in &f {
            table.add_feature(k, &mut emit);
        }

        // Aynı `prev1`'e sahip demet durumları için 1. derece geçiş skorunu yalnız 1 kez hesapla.
        let mut uniq_prev1 = [0u8; UPOS_MAX_BEAM];
        let mut num_uniq = 0usize;
        let mut state_to_uniq = [0u8; UPOS_MAX_BEAM];
        let mut g1_by_uniq = [[S::DELTA_ZERO; UPOS_N]; UPOS_MAX_BEAM];
        for b in 0..beam_len {
            let p1 = prev_beam[b].prev1;
            let u = match uniq_prev1[..num_uniq].iter().position(|&x| x == p1) {
                Some(pos) => pos,
                None => {
                    let pos = num_uniq;
                    uniq_prev1[pos] = p1;
                    let t1 = u64::from(p1) + 1;
                    for k in upos_gecis1_dizi(&oz, t1) {
                        table.add_feature(k, &mut g1_by_uniq[pos]);
                    }
                    num_uniq += 1;
                    pos
                }
            };
            state_to_uniq[b] = u as u8;
        }

        // Kesin 2. derece Markov birleştirmesi: aynı `(prev1, y)` durumundan yalnız en iyisi kalır.
        let mut recomb_score = [[S::DP_NEG_INF; UPOS_N]; UPOS_MAX_BEAM];
        let mut recomb_parent = [[0u8; UPOS_N]; UPOS_MAX_BEAM];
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
            for k in upos_gecis2_dizi(&oz, t1, t2) {
                table.add_feature(k, &mut g2);
            }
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
        let mut cur_parent = [0u8; UPOS_MAX_BEAM];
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

impl UposModel {
    /// Yapılandırılmış Viterbi UPOS seçimi; `kok` kök modelinin seçimleri, `c.turler` hazır olmalı.
    pub fn sec(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        self.sec_viterbi2(c, kok, UPOS_VITERBI_BEAM)
    }

    /// Karşılaştırma ve ablasyon için soldan sağa açgözlü UPOS seçimi.
    pub fn sec_acgozlu(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        upos_sec_acgozlu_ic(self, c, kok)
    }

    /// 1. derece kesin Viterbi UPOS seçimi (`17 × 17`, `t1` geçiş özellikleri).
    pub fn sec_viterbi1(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        upos_sec_viterbi1_ic(self, c, kok)
    }

    /// 2. derece demetli Viterbi UPOS seçimi (`beam` genişliğinde, tüm `h(100..163)`).
    pub fn sec_viterbi2(&self, c: &Cumle, kok: &[Option<Analysis>], beam: usize) -> Vec<usize> {
        upos_sec_viterbi2_ic(self, c, kok, beam)
    }
}

impl QuantizedUposModel {
    /// Sıfır kopyalı yapılandırılmış Viterbi UPOS seçimi (`data/upos.kkm1`); `I16Linear` modunda
    /// saf tam sayılı (`i32`/`i64`) iç döngü kullanır.
    pub fn sec(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        self.sec_viterbi2(c, kok, UPOS_VITERBI_BEAM)
    }

    /// Karşılaştırma ve ablasyon için soldan sağa açgözlü sıfır kopyalı UPOS seçimi.
    pub fn sec_acgozlu(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => upos_sec_acgozlu_ic(&Kkm1UposI16(reader), c, kok),
            QuantType::F32 => upos_sec_acgozlu_ic(&Kkm1UposF32(reader), c, kok),
        }
    }

    /// 1. derece kesin Viterbi sıfır kopyalı UPOS seçimi (`17 × 17`).
    pub fn sec_viterbi1(&self, c: &Cumle, kok: &[Option<Analysis>]) -> Vec<usize> {
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => upos_sec_viterbi1_ic(&Kkm1UposI16(reader), c, kok),
            QuantType::F32 => upos_sec_viterbi1_ic(&Kkm1UposF32(reader), c, kok),
        }
    }

    /// 2. derece demetli Viterbi sıfır kopyalı UPOS seçimi (`beam` genişliğinde).
    pub fn sec_viterbi2(&self, c: &Cumle, kok: &[Option<Analysis>], beam: usize) -> Vec<usize> {
        let reader = self.as_reader();
        match reader.header().quant_type {
            QuantType::I16Linear => upos_sec_viterbi2_ic(&Kkm1UposI16(reader), c, kok, beam),
            QuantType::F32 => upos_sec_viterbi2_ic(&Kkm1UposF32(reader), c, kok, beam),
        }
    }
}
