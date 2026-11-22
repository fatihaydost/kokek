//! Exact Viterbi and greedy sequence decoders over [`Model`].

use crate::automaton::Analiz;

use super::context::{Cumle, KonumBaglami};
use super::features::{BAS, OzellikFn, SecimAdayOzeti, h, ozellikler};
use super::model::Model;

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

impl Model {
    /// Önceki kelimeden bağımsız (tekli) `ozellikler` puanı.
    #[inline]
    fn tekli_skor(&self, kb: &KonumBaglami, w: u64, w3: u64, a: &SecimAdayOzeti) -> f32 {
        let (t, r, son, dizi, st, cek) = (a.t, a.r, a.son, a.dizi, a.st, a.cek);
        let mut s = self.agirlik_oku(h(1, &[t]))
            + self.agirlik_oku(h(2, &[r]))
            + self.agirlik_oku(h(3, &[r, t]))
            + self.agirlik_oku(h(4, &[dizi]))
            + self.agirlik_oku(h(5, &[t, dizi]))
            + self.agirlik_oku(h(6, &[son]))
            + self.agirlik_oku(h(7, &[t, son]))
            + self.agirlik_oku(h(8, &[t, a.ek_say]))
            + self.agirlik_oku(h(9, &[w, r]))
            + self.agirlik_oku(h(10, &[w, r, t]))
            + self.agirlik_oku(h(11, &[w, t, st]))
            + self.agirlik_oku(h(12, &[kb.buyuk, kb.ilk, t]))
            + self.agirlik_oku(h(13, &[w3, t, son]))
            + self.agirlik_oku(h(14, &[kb.p, t]))
            + self.agirlik_oku(h(15, &[kb.p, r]))
            + self.agirlik_oku(h(16, &[kb.p2, t, son]))
            + self.agirlik_oku(h(17, &[kb.n, t]))
            + self.agirlik_oku(h(18, &[kb.n3, t, son]))
            + self.agirlik_oku(h(51, &[st, cek, son]))
            + self.agirlik_oku(h(52, &[kb.buyuk, kb.ilk, st, cek, son]))
            + self.agirlik_oku(h(55, &[kb.p2, st, cek, son]))
            + self.agirlik_oku(h(56, &[kb.n2, st, cek, son]))
            + self.agirlik_oku(h(58, &[kb.yuklem_mi, st, son]))
            + self.agirlik_oku(h(68, &[kb.sag_ipucu, st, cek, son]))
            + self.agirlik_oku(h(69, &[kb.sag_ipucu, t, a.son_yapim]));
        let (cogul, iyelik) = (cek >> 4, cek & 15);
        if iyelik != 0 && kb.tam != 0 {
            s += self.agirlik_oku(h(63, &[kb.tam, iyelik]))
                + self.agirlik_oku(h(64, &[kb.tam, cogul, iyelik]));
        }
        s
    }

    /// Yalnız önceki adaya (`onceki`) bağlı `ozellikler` geçiş puanı.
    #[inline]
    fn gecis_skor(
        &self,
        kb: &KonumBaglami,
        a: &SecimAdayOzeti,
        onceki: Option<&SecimAdayOzeti>,
    ) -> f32 {
        let (pt, pson, pr, pst, pcek, ptam) = onceki.map_or((BAS, BAS, BAS, BAS, BAS, 0), |o| {
            (o.t, o.son, o.r, o.st, o.cek, o.tamlayan)
        });
        let (t, r, son, st, cek) = (a.t, a.r, a.son, a.st, a.cek);
        let mut s = self.agirlik_oku(h(19, &[pt, t]))
            + self.agirlik_oku(h(20, &[pt, pson, t, son]))
            + self.agirlik_oku(h(21, &[pr, r]))
            + self.agirlik_oku(h(53, &[ptam, st, cek, son]))
            + self.agirlik_oku(h(54, &[kb.sonraki_fiil, ptam, st, cek, son]))
            + self.agirlik_oku(h(57, &[pst, pson, pcek, st, cek, son]))
            + self.agirlik_oku(h(59, &[kb.ykisi, kb.yetken, ptam, cek, son]))
            + self.agirlik_oku(h(90, &[pst, st]))
            + self.agirlik_oku(h(91, &[pson, st]))
            + self.agirlik_oku(h(92, &[pst, cek, son]))
            + self.agirlik_oku(h(93, &[pson, cek]));
        let iyelik = cek & 15;
        if iyelik != 0 {
            s += self.agirlik_oku(h(94, &[kb.tam, kb.oz, kb.ykisi, ptam, iyelik]));
            if kb.oz != 0 {
                s += self.agirlik_oku(h(65, &[kb.oz, ptam, iyelik]))
                    + self.agirlik_oku(h(66, &[kb.oz, kb.ykisi, ptam, iyelik]));
            }
            if kb.ykisi != 0 {
                s += self.agirlik_oku(h(67, &[kb.ykisi, ptam, iyelik]));
            }
        }
        s
    }

    /// Her kelime için seçilen adayın sırası (Exact Viterbi dizi çözümlemesi; adayı yoksa `None`).
    pub fn sec(&self, c: &Cumle, adaylar: &[Vec<Analiz>]) -> Vec<Option<usize>> {
        self.sec_viterbi(c, adaylar)
    }

    /// `ozellikler` için tekli/geçiş ayrışımlı hızlı Exact Viterbi dizi çözümlemesi.
    pub fn sec_viterbi(&self, c: &Cumle, adaylar: &[Vec<Analiz>]) -> Vec<Option<usize>> {
        self.sec_viterbi_ic(c, adaylar, None, None)
    }

    /// Aday başına onarılmış Türkçe yüzey (`w`, `w3`) ve isteğe bağlı ek puan önyargısıyla
    /// Exact Viterbi dizi çözümlemesi (`cumle_esnek` / `cumle_tam_esnek` için).
    pub fn sec_aday_yuzeyli(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analiz>],
        aday_w_w3: &[Vec<(u64, u64)>],
        aday_ek_puan: Option<&[Vec<f32>]>,
    ) -> Vec<Option<usize>> {
        self.sec_viterbi_ic(c, adaylar, Some(aday_w_w3), aday_ek_puan)
    }

    fn sec_viterbi_ic(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analiz>],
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
            let aday_ek =
                |j: usize| -> f32 { ek_satir.and_then(|v| v.get(j)).copied().unwrap_or(0.0) };

            oz_simdi.clear();
            oz_simdi.extend(aday.iter().map(SecimAdayOzeti::cikar));
            dp_simdi.clear();
            dp_simdi.reserve(k_say);

            if m == 0 {
                geri_iz.push(vec![0; k_say]);
                for (j, a_oz) in oz_simdi.iter().enumerate() {
                    let (w, w3) = aday_w(j);
                    dp_simdi.push(
                        self.tekli_skor(&kb, w, w3, a_oz)
                            + aday_ek(j)
                            + self.gecis_skor(&kb, a_oz, None),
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
                            + self.tekli_skor(&kb, w, w3, a_oz)
                            + aday_ek(j)
                            + self.gecis_skor(&kb, a_oz, Some(p_oz)),
                    );
                }
            } else if k_say == 1 {
                let a_oz = &oz_simdi[0];
                let mut en_p = 0usize;
                let mut en_s = f32::NEG_INFINITY;
                for (p, &p_skor) in dp_onceki.iter().enumerate() {
                    let s = p_skor + self.gecis_skor(&kb, a_oz, Some(&oz_onceki[p]));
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
                    let tekli = self.tekli_skor(&kb, w, w3, a_oz) + aday_ek(j);
                    let mut en_p = 0usize;
                    let mut en_s = f32::NEG_INFINITY;
                    for (p, &p_skor) in dp_onceki.iter().enumerate() {
                        let s = p_skor + self.gecis_skor(&kb, a_oz, Some(&oz_onceki[p]));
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

    /// Karşılaştırma ve ablasyon için soldan sağa açgözlü (greedy) seçim.
    pub fn sec_acgozlu(&self, c: &Cumle, adaylar: &[Vec<Analiz>]) -> Vec<Option<usize>> {
        if adaylar.iter().any(|a| a.len() > 1) {
            c.baglam_kur(adaylar);
        }
        self.sec_acgozlu_ile(c, adaylar, ozellikler)
    }

    /// Verilen özellik çıkarıcıyla Exact Viterbi dizi çözümlemesi.
    pub fn sec_viterbi_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analiz>],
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
                    dp_simdi.push(self.skor(&f));
                }
            } else if m == 1 {
                let onceki = Some(&adaylar[i - 1][0]);
                let taban = dp_onceki[0];
                geri_iz.push(vec![0; k_say]);
                for a in aday {
                    ozellik(c, i, a, onceki, &mut f);
                    dp_simdi.push(taban + self.skor(&f));
                }
            } else {
                let mut iz = Vec::with_capacity(k_say);
                for a in aday {
                    let mut en_p = 0usize;
                    let mut en_s = f32::NEG_INFINITY;
                    for (p, &p_skor) in dp_onceki.iter().enumerate() {
                        ozellik(c, i, a, Some(&adaylar[i - 1][p]), &mut f);
                        let s = p_skor + self.skor(&f);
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

    /// Verilen özellik çıkarıcıyla seçim (geriye dönük uyumluluk: soldan sağa açgözlü seçim).
    pub fn sec_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analiz>],
        ozellik: OzellikFn,
    ) -> Vec<Option<usize>> {
        self.sec_acgozlu_ile(c, adaylar, ozellik)
    }

    /// Verilen özellik çıkarıcıyla soldan sağa açgözlü seçim.
    pub fn sec_acgozlu_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analiz>],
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
                let s = self.skor(&f);
                if en.is_none_or(|(_, e)| s > e) {
                    en = Some((k, s));
                }
            }
            secim.push(en.map(|(k, _)| k));
        }
        secim
    }
}
