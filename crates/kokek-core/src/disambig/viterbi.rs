//! Exact Viterbi and greedy sequence decoders shared cleanly between zero-copy
//! [`QuantizedModel`] (`KKM1`) and mutable training [`Model`] (`HashMap`) via a monomorphized
//! `ScoreTable` trait (zero dynamic dispatch, integer `i32` inner loops for `I16Linear`).

use crate::automaton::Analysis;

use super::context::{Cumle, KonumBaglami};
use super::features::{BAS, OzellikFn, SecimAdayOzeti, h, ozellikler};
use super::kkm1::{Kkm1ScalarReader, QuantType, QuantizedModel, RadixIndex};
use super::model::Model;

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
