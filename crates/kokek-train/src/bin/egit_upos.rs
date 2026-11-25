//! UPOS etiketleyiciyi UD ağaç bankalarından eğitir (yapılandırılmış Viterbi algılayıcı):
//! `ALAN=1 ESIK=3 CIKTI=data/upos.bin UD=test,... cargo run --release -p kokek-train --features train --bin egit_upos -- egitim,... gelistirme,... [tur]`
//!
//! Ortam değişkenleri:
//! - `MOD`: `greedy` | `viterbi1` | `viterbi2` (varsayılan: `viterbi2`)
//! - `BEAM`: 2. derece demet genişliği (varsayılan: `8`, 1..=16)
//! - `EARLY`: `1` ise 2. derece demet eğitiminde erken güncelleme (Collins & Roark 2004)
//! - `ALAN`: tanımlıysa ağaç bankası başına ek ağırlıklar, modele yalnız ortak ağırlıklar yazılır
//! - `ESIK`: ağırlık budama eşiği (varsayılan: `0.0`; `tools/modelleri-egit.sh` `ESIK=3` geçirir)
//! - `ESIK_TARA`: `1` ise geliştirme kümesinde aday eşikleri tarar
//! - `KARISTIRMA_TOHUM`: tur içi karıştırma LCG başlangıç tohumu (varsayılan: `7`)
//! - `CIKTI`: üretilen `.bin` model dosya yolu
//! - `UD`: değerlendirilecek ek CoNLL-U dosyaları (virgülle ayrılmış)

use kokek_core::disambig::{
    Cumle, Model, QuantizedUposModel, UPOS, UPOS_SCHEMA_HASH, UPOS_VITERBI_BEAM, UposModel,
    upos_anahtar, upos_ozellikleri, upos_ozellikleri_emisyon, upos_ozellikleri_gecis1,
    upos_ozellikleri_gecis2,
};
use kokek_core::{Analysis, Analyzer};
use std::collections::HashMap;
use std::time::Instant;

const UPOS_N: usize = UPOS.len();
const BAS: u64 = 0x9e37_79b9_7f4a_7c15;
const NO_TAG: u8 = u8::MAX;
const MAX_BEAM: usize = 16;
const VARSAYILAN_KARISTIRMA_TOHUMU: u64 = 7;

fn karistirma_tohumu_coz(deger: Option<&str>) -> u64 {
    match deger.map(str::trim) {
        None | Some("") => VARSAYILAN_KARISTIRMA_TOHUMU,
        Some(s) => s
            .parse::<u64>()
            .unwrap_or_else(|_| panic!("geçersiz KARISTIRMA_TOHUM değeri: '{s}' (u64 beklenir)")),
    }
}

fn karistirma_tohumu() -> u64 {
    karistirma_tohumu_coz(std::env::var("KARISTIRMA_TOHUM").ok().as_deref())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EgitimModu {
    Greedy,
    Viterbi1,
    Viterbi2,
}

impl EgitimModu {
    fn from_env() -> Self {
        match std::env::var("MOD").ok().as_deref() {
            Some("greedy") => Self::Greedy,
            Some("viterbi1") => Self::Viterbi1,
            Some("viterbi2") | None => Self::Viterbi2,
            Some(diger) => panic!("bilinmeyen MOD değeri: {diger} (greedy|viterbi1|viterbi2)"),
        }
    }

    fn ad(self) -> &'static str {
        match self {
            Self::Greedy => "greedy",
            Self::Viterbi1 => "viterbi1",
            Self::Viterbi2 => "viterbi2",
        }
    }
}

struct Ornek {
    kelimeler: Vec<String>,
    altin: Vec<usize>,
    kok: Vec<Option<Analysis>>,
    lemma: Vec<Vec<Analysis>>,
    alan: usize,
}

fn ornek_yap(k: Vec<String>, a: Vec<usize>, alan: usize, c: &Analyzer) -> Ornek {
    let ham: Vec<&str> = k.iter().map(String::as_str).collect();
    let kok = c.disambiguate(&ham);
    let lemma = ham.iter().map(|w| c.lemma_candidates(w)).collect();
    Ornek {
        kelimeler: k,
        altin: a,
        kok,
        lemma,
        alan,
    }
}

fn oku(yol: &str, alan: usize, alt_ekle: bool, c: &Analyzer) -> Vec<Ornek> {
    let metin = std::fs::read_to_string(yol).expect("ud");
    let mut v = Vec::new();
    for blok in metin.split("\n\n") {
        let (mut k, mut a): (Vec<String>, Vec<usize>) = (Vec::new(), Vec::new());
        let (mut alt_k, mut alt_a): (Vec<String>, Vec<usize>) = (Vec::new(), Vec::new());
        let mut atla = 0usize;
        let mut bekle: Option<usize> = None;
        let mut coklu_var = false;
        for s in blok
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let p: Vec<&str> = s.split('\t').collect();
            if let Some((x, y)) = p[0].split_once('-') {
                atla = y.parse().unwrap();
                bekle = Some(x.parse().unwrap());
                k.push(p[1].to_string());
                a.push(usize::MAX);
                coklu_var = true;
                continue;
            }
            let Ok(no) = p[0].parse::<usize>() else {
                continue;
            };
            let y = UPOS.iter().position(|u| *u == p[3]).unwrap_or(16);
            if alt_ekle {
                alt_k.push(p[1].to_string());
                alt_a.push(y);
            }
            if bekle == Some(no) {
                *a.last_mut().unwrap() = y;
                bekle = None;
            } else if no > atla {
                k.push(p[1].to_string());
                a.push(y);
            }
        }
        if k.is_empty() {
            continue;
        }
        v.push(ornek_yap(k, a, alan, c));
        if alt_ekle && coklu_var && !alt_k.is_empty() {
            v.push(ornek_yap(alt_k, alt_a, alan, c));
        }
    }
    v
}

/// Gruplu ortalamalı algılayıcı (`feat & !31 -> [f32; 17]`): 17× daha az karma araması.
#[derive(Default)]
struct UposEgitici {
    w: HashMap<u64, [f32; UPOS_N]>,
    u: HashMap<u64, [f32; UPOS_N]>,
    c: f32,
}

impl UposEgitici {
    #[inline]
    fn ekle_skor(
        &self,
        alan_w: &HashMap<u64, [f32; UPOS_N]>,
        alan_ac: bool,
        feat: u64,
        skor: &mut [f32; UPOS_N],
    ) {
        let key = feat & !31;
        if let Some(arr) = self.w.get(&key) {
            for (s, &w) in skor.iter_mut().zip(arr) {
                *s += w;
            }
        }
        if alan_ac && let Some(arr) = alan_w.get(&key) {
            for (s, &w) in skor.iter_mut().zip(arr) {
                *s += w;
            }
        }
    }

    #[inline]
    fn guncelle_tek(
        &mut self,
        alan_w: &mut HashMap<u64, [f32; UPOS_N]>,
        alan_ac: bool,
        feat: u64,
        etiket: usize,
        delta: f32,
    ) {
        let key = feat & !31;
        self.w.entry(key).or_insert([0.0; UPOS_N])[etiket] += delta;
        self.u.entry(key).or_insert([0.0; UPOS_N])[etiket] += self.c * delta;
        if alan_ac {
            alan_w.entry(key).or_insert([0.0; UPOS_N])[etiket] += delta;
        }
    }

    #[inline]
    fn guncelle_cift(
        &mut self,
        alan_w: &mut HashMap<u64, [f32; UPOS_N]>,
        alan_ac: bool,
        feat: u64,
        altin: usize,
        tahmin: usize,
    ) {
        let key = feat & !31;
        let w = self.w.entry(key).or_insert([0.0; UPOS_N]);
        w[altin] += 1.0;
        w[tahmin] -= 1.0;
        let u = self.u.entry(key).or_insert([0.0; UPOS_N]);
        u[altin] += self.c;
        u[tahmin] -= self.c;
        if alan_ac {
            let aw = alan_w.entry(key).or_insert([0.0; UPOS_N]);
            aw[altin] += 1.0;
            aw[tahmin] -= 1.0;
        }
    }

    fn model(&self) -> Model {
        let mut m = Model::default();
        let bolen = self.c.max(1.0);
        for (&key, w_arr) in &self.w {
            let u_arr = &self.u[&key];
            for y in 0..UPOS_N {
                let a = w_arr[y] - u_arr[y] / bolen;
                if a != 0.0 {
                    m.agirlik.insert(upos_anahtar(key, y), a);
                }
            }
        }
        m
    }
}

fn olc_mod(m: &Model, o: &[&Ornek], mod_sec: EgitimModu, beam: usize) -> (f64, usize, usize) {
    let (mut d, mut n) = (0usize, 0usize);
    let um = UposModel::modelden(m);
    for x in o {
        let ham: Vec<&str> = x.kelimeler.iter().map(String::as_str).collect();
        let mut c = Cumle::new(&ham);
        c.turleri_kur(&x.lemma);
        let tahmin = match mod_sec {
            EgitimModu::Greedy => um.sec_acgozlu(&c, &x.kok),
            EgitimModu::Viterbi1 => um.sec_viterbi1(&c, &x.kok),
            EgitimModu::Viterbi2 => um.sec_viterbi2(&c, &x.kok, beam),
        };
        for (y, g) in tahmin.iter().zip(&x.altin) {
            n += 1;
            d += usize::from(y == g);
        }
    }
    (100.0 * d as f64 / n as f64, d, n)
}

#[allow(clippy::too_many_arguments)]
fn viterbi1_egitim_coz(
    e: &UposEgitici,
    alan_w: &HashMap<u64, [f32; UPOS_N]>,
    alan_ac: bool,
    cu: &Cumle,
    kok: &[Option<Analysis>],
    altin: &[usize],
    marj: f32,
    emit_cache: &mut Vec<Vec<u64>>,
    g1_buf: &mut Vec<u64>,
) -> Vec<usize> {
    let n = kok.len();
    if n == 0 {
        return Vec::new();
    }
    emit_cache.clear();
    let mut back: Vec<[u8; UPOS_N]> = vec![[0u8; UPOS_N]; n];
    let mut prev_dp = [0.0f32; UPOS_N];

    let mut em0 = Vec::with_capacity(64);
    upos_ozellikleri_emisyon(cu, 0, kok[0].as_ref(), &mut em0);
    for &k in &em0 {
        e.ekle_skor(alan_w, alan_ac, k, &mut prev_dp);
    }
    emit_cache.push(em0);
    upos_ozellikleri_gecis1(cu, 0, kok[0].as_ref(), BAS, g1_buf);
    for &k in g1_buf.iter() {
        e.ekle_skor(alan_w, alan_ac, k, &mut prev_dp);
    }
    if marj > 0.0 {
        for (y, s) in prev_dp.iter_mut().enumerate() {
            if y != altin[0] {
                *s += marj;
            }
        }
    }

    for (i, a) in kok.iter().enumerate().skip(1) {
        let mut em = Vec::with_capacity(64);
        upos_ozellikleri_emisyon(cu, i, a.as_ref(), &mut em);
        let mut emit = [0.0f32; UPOS_N];
        for &k in &em {
            e.ekle_skor(alan_w, alan_ac, k, &mut emit);
        }
        emit_cache.push(em);
        if marj > 0.0 {
            for (y, s) in emit.iter_mut().enumerate() {
                if y != altin[i] {
                    *s += marj;
                }
            }
        }

        let mut cur_dp = [f32::NEG_INFINITY; UPOS_N];
        let mut bp = [0u8; UPOS_N];
        for (p, &p_score) in prev_dp.iter().enumerate() {
            let t1 = p as u64 + 1;
            upos_ozellikleri_gecis1(cu, i, a.as_ref(), t1, g1_buf);
            let mut g1 = [0.0f32; UPOS_N];
            for &k in g1_buf.iter() {
                e.ekle_skor(alan_w, alan_ac, k, &mut g1);
            }
            for y in 0..UPOS_N {
                let cand = p_score + g1[y];
                if cand > cur_dp[y] {
                    cur_dp[y] = cand;
                    bp[y] = p as u8;
                }
            }
        }
        for y in 0..UPOS_N {
            cur_dp[y] += emit[y];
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
struct TrainBeam {
    prev2: u8,
    prev1: u8,
    score: f32,
}

/// 2. derece demetli Viterbi çözümleyici (isteğe bağlı `early_gold` ile erken güncelleme).
///
/// Döndürür: `(tahmin_onek, guncelleme_uzunlugu)`.
#[allow(clippy::too_many_arguments)]
fn viterbi2_egitim_coz(
    e: &UposEgitici,
    alan_w: &HashMap<u64, [f32; UPOS_N]>,
    alan_ac: bool,
    cu: &Cumle,
    kok: &[Option<Analysis>],
    altin: &[usize],
    marj: f32,
    beam: usize,
    early_gold: Option<&[usize]>,
    emit_cache: &mut Vec<Vec<u64>>,
    g1_buf: &mut Vec<u64>,
    g2_buf: &mut Vec<u64>,
) -> Vec<usize> {
    let n = kok.len();
    if n == 0 {
        return Vec::new();
    }
    let beam = beam.clamp(1, MAX_BEAM);
    emit_cache.clear();
    let empty = TrainBeam {
        prev2: NO_TAG,
        prev1: 0,
        score: f32::NEG_INFINITY,
    };
    let mut prev_beam = [empty; MAX_BEAM];
    let mut cur_beam = [empty; MAX_BEAM];
    let mut back: Vec<(u8, u8)> = vec![(0, 0); n * beam];

    let mut em0 = Vec::with_capacity(64);
    upos_ozellikleri_emisyon(cu, 0, kok[0].as_ref(), &mut em0);
    let mut s0 = [0.0f32; UPOS_N];
    for &k in &em0 {
        e.ekle_skor(alan_w, alan_ac, k, &mut s0);
    }
    emit_cache.push(em0);
    upos_ozellikleri_gecis1(cu, 0, kok[0].as_ref(), BAS, g1_buf);
    for &k in g1_buf.iter() {
        e.ekle_skor(alan_w, alan_ac, k, &mut s0);
    }
    upos_ozellikleri_gecis2(cu, 0, kok[0].as_ref(), BAS, BAS, g2_buf);
    for &k in g2_buf.iter() {
        e.ekle_skor(alan_w, alan_ac, k, &mut s0);
    }
    if marj > 0.0 {
        for (y, s) in s0.iter_mut().enumerate() {
            if y != altin[0] {
                *s += marj;
            }
        }
    }

    let mut beam_len = 0usize;
    for (y, &score) in s0.iter().enumerate() {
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
        prev_beam[pos] = TrainBeam {
            prev2: NO_TAG,
            prev1: y as u8,
            score,
        };
    }
    for slot in 0..beam_len {
        back[slot] = (0, prev_beam[slot].prev1);
    }

    let mut bitis = n;
    if let Some(gold) = early_gold {
        let g0 = gold[0] as u8;
        if !prev_beam[..beam_len].iter().any(|st| st.prev1 == g0) {
            bitis = 1;
        }
    }

    for (i, a) in kok.iter().enumerate().take(bitis).skip(1) {
        let mut em = Vec::with_capacity(64);
        upos_ozellikleri_emisyon(cu, i, a.as_ref(), &mut em);
        let mut emit = [0.0f32; UPOS_N];
        for &k in &em {
            e.ekle_skor(alan_w, alan_ac, k, &mut emit);
        }
        emit_cache.push(em);
        if marj > 0.0 {
            for (y, s) in emit.iter_mut().enumerate() {
                if y != altin[i] {
                    *s += marj;
                }
            }
        }

        let mut uniq_prev1 = [0u8; MAX_BEAM];
        let mut num_uniq = 0usize;
        let mut state_to_uniq = [0u8; MAX_BEAM];
        let mut g1_by_uniq = [[0.0f32; UPOS_N]; MAX_BEAM];
        for b in 0..beam_len {
            let p1 = prev_beam[b].prev1;
            let u = match uniq_prev1[..num_uniq].iter().position(|&x| x == p1) {
                Some(pos) => pos,
                None => {
                    let pos = num_uniq;
                    uniq_prev1[pos] = p1;
                    let t1 = u64::from(p1) + 1;
                    upos_ozellikleri_gecis1(cu, i, a.as_ref(), t1, g1_buf);
                    for &k in g1_buf.iter() {
                        e.ekle_skor(alan_w, alan_ac, k, &mut g1_by_uniq[pos]);
                    }
                    num_uniq += 1;
                    pos
                }
            };
            state_to_uniq[b] = u as u8;
        }

        let mut recomb_score = [[f32::NEG_INFINITY; UPOS_N]; MAX_BEAM];
        let mut recomb_parent = [[0u8; UPOS_N]; MAX_BEAM];
        for b in 0..beam_len {
            let st = prev_beam[b];
            let u = state_to_uniq[b] as usize;
            let t1 = u64::from(st.prev1) + 1;
            let t2 = if st.prev2 == NO_TAG {
                BAS
            } else {
                u64::from(st.prev2) + 1
            };
            upos_ozellikleri_gecis2(cu, i, a.as_ref(), t1, t2, g2_buf);
            let mut g2 = [0.0f32; UPOS_N];
            for &k in g2_buf.iter() {
                e.ekle_skor(alan_w, alan_ac, k, &mut g2);
            }
            let g1 = &g1_by_uniq[u];
            let rs = &mut recomb_score[u];
            let rp = &mut recomb_parent[u];
            for y in 0..UPOS_N {
                let cand = st.score + (g1[y] + g2[y]);
                if cand > rs[y] {
                    rs[y] = cand;
                    rp[y] = b as u8;
                }
            }
        }

        let mut cur_len = 0usize;
        let mut cur_parent = [0u8; MAX_BEAM];
        for u in 0..num_uniq {
            let p1 = uniq_prev1[u];
            let rs = &recomb_score[u];
            let rp = &recomb_parent[u];
            for y in 0..UPOS_N {
                let score = rs[y] + emit[y];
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
                cur_beam[pos] = TrainBeam {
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

        if let Some(gold) = early_gold {
            let gi = gold[i] as u8;
            let gi_prev = gold[i - 1] as u8;
            if !prev_beam[..beam_len]
                .iter()
                .any(|st| st.prev1 == gi && st.prev2 == gi_prev)
            {
                bitis = i + 1;
                break;
            }
        }
    }

    let mut out = vec![0usize; bitis];
    let mut slot = 0usize;
    for i in (0..bitis).rev() {
        let (parent, tag) = back[i * beam + slot];
        out[i] = tag as usize;
        slot = parent as usize;
    }
    out
}

enum YukluUpos {
    Kkm1(QuantizedUposModel),
    Bin(UposModel),
}

impl YukluUpos {
    fn yukle(yol: &str) -> Self {
        let bayt = std::fs::read(yol).expect("model okunamadı");
        if bayt.starts_with(b"KKM1") {
            let m = QuantizedUposModel::from_vec(bayt, UPOS_SCHEMA_HASH)
                .expect("KKM1 UPOS doğrulanamadı");
            Self::Kkm1(m)
        } else {
            Self::Bin(UposModel::modelden(&Model::baytlardan(&bayt)))
        }
    }

    fn sec(
        &self,
        c: &Cumle,
        kok: &[Option<Analysis>],
        mod_sec: EgitimModu,
        beam: usize,
    ) -> Vec<usize> {
        match (self, mod_sec) {
            (Self::Kkm1(m), EgitimModu::Greedy) => m.sec_acgozlu(c, kok),
            (Self::Kkm1(m), EgitimModu::Viterbi1) => m.sec_viterbi1(c, kok),
            (Self::Kkm1(m), EgitimModu::Viterbi2) => m.sec_viterbi2(c, kok, beam),
            (Self::Bin(m), EgitimModu::Greedy) => m.sec_acgozlu(c, kok),
            (Self::Bin(m), EgitimModu::Viterbi1) => m.sec_viterbi1(c, kok),
            (Self::Bin(m), EgitimModu::Viterbi2) => m.sec_viterbi2(c, kok, beam),
        }
    }
}

fn mod_ayristir(s: &str) -> EgitimModu {
    match s {
        "greedy" => EgitimModu::Greedy,
        "viterbi1" => EgitimModu::Viterbi1,
        "viterbi2" => EgitimModu::Viterbi2,
        diger => panic!("bilinmeyen mod: {diger}"),
    }
}

/// Kesin iki yönlü McNemar binom p-değeri (`b`: A yanlış B doğru, `c`: A doğru B yanlış).
fn mcnemar_kesin_p(b: usize, c: usize) -> f64 {
    let n = b + c;
    if n == 0 {
        return 1.0;
    }
    let k = b.min(c);
    let mut ln_f = vec![0.0f64; n + 1];
    for i in 1..=n {
        ln_f[i] = ln_f[i - 1] + (i as f64).ln();
    }
    let n_ln2 = (n as f64) * std::f64::consts::LN_2;
    let mut top = 0.0f64;
    for i in 0..=k {
        let lp = ln_f[n] - ln_f[i] - ln_f[n - i] - n_ln2;
        top += lp.exp();
    }
    (2.0 * top).min(1.0)
}

fn kiyas_calistir(args: &[String]) {
    let (yol_a, mod_a_s) = args[2].split_once(':').expect("yol:mod beklenir");
    let (yol_b, mod_b_s) = args[3].split_once(':').expect("yol:mod beklenir");
    let mod_a = mod_ayristir(mod_a_s);
    let mod_b = mod_ayristir(mod_b_s);
    let beam: usize = std::env::var("BEAM")
        .ok()
        .map_or(UPOS_VITERBI_BEAM, |s| s.parse().unwrap());
    let ma = YukluUpos::yukle(yol_a);
    let mb = YukluUpos::yukle(yol_b);
    let c = Analyzer::new();

    let (mut top_da, mut top_db, mut top_n, mut top_b, mut top_c) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    let (mut top_ta, mut top_tb) = (0.0f64, 0.0f64);

    for yol in args[4].split(',') {
        let ornekler = oku(yol, 0, false, &c);
        type KiyasCumle<'a> = (
            Vec<&'a str>,
            Vec<Option<Analysis>>,
            Vec<Vec<Analysis>>,
            Vec<usize>,
        );
        let mut cumleler: Vec<KiyasCumle<'_>> = Vec::with_capacity(ornekler.len());
        let mut n = 0usize;
        for o in &ornekler {
            let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
            n += o.altin.len();
            cumleler.push((ham, o.kok.clone(), o.lemma.clone(), o.altin.clone()));
        }
        let hazir: Vec<Cumle<'_>> = cumleler
            .iter()
            .map(|(ham, _, lemma, _)| {
                let mut cu = Cumle::new(ham);
                cu.turleri_kur(lemma);
                cu
            })
            .collect();

        let ta0 = Instant::now();
        let tahmin_a: Vec<Vec<usize>> = hazir
            .iter()
            .zip(&cumleler)
            .map(|(cu, (_, kok, _, _))| ma.sec(cu, kok, mod_a, beam))
            .collect();
        let ta = ta0.elapsed().as_secs_f64();

        let tb0 = Instant::now();
        let tahmin_b: Vec<Vec<usize>> = hazir
            .iter()
            .zip(&cumleler)
            .map(|(cu, (_, kok, _, _))| mb.sec(cu, kok, mod_b, beam))
            .collect();
        let tb = tb0.elapsed().as_secs_f64();

        let (mut da, mut db, mut bc_b, mut bc_c) = (0usize, 0usize, 0usize, 0usize);
        for ((pa, pb), (_, _, _, altin)) in tahmin_a.iter().zip(&tahmin_b).zip(&cumleler) {
            for ((&ya, &yb), &g) in pa.iter().zip(pb).zip(altin) {
                let ok_a = ya == g;
                let ok_b = yb == g;
                da += usize::from(ok_a);
                db += usize::from(ok_b);
                if !ok_a && ok_b {
                    bc_b += 1;
                } else if ok_a && !ok_b {
                    bc_c += 1;
                }
            }
        }
        let acc_a = 100.0 * da as f64 / n as f64;
        let acc_b = 100.0 * db as f64 / n as f64;
        let p = mcnemar_kesin_p(bc_b, bc_c);
        println!(
            "{yol}: A={acc_a:.3}% ({da}/{n}, {:.0} tok/s) | B={acc_b:.3}% ({db}/{n}, {:.0} tok/s) | delta={:+.3} pp | McNemar b={bc_b}, c={bc_c}, p={p:.3e}",
            n as f64 / ta,
            n as f64 / tb,
            acc_b - acc_a,
        );
        top_da += da;
        top_db += db;
        top_n += n;
        top_b += bc_b;
        top_c += bc_c;
        top_ta += ta;
        top_tb += tb;
    }
    if top_n > 0 {
        let acc_a = 100.0 * top_da as f64 / top_n as f64;
        let acc_b = 100.0 * top_db as f64 / top_n as f64;
        let p = mcnemar_kesin_p(top_b, top_c);
        println!(
            "MIKRO: A={acc_a:.3}% ({top_da}/{top_n}, {:.0} tok/s) | B={acc_b:.3}% ({top_db}/{top_n}, {:.0} tok/s) | delta={:+.3} pp | McNemar b={top_b}, c={top_c}, p={p:.3e}",
            top_n as f64 / top_ta,
            top_n as f64 / top_tb,
            acc_b - acc_a,
        );
    }
}

fn main() {
    let t_bas = Instant::now();
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).map(String::as_str) == Some("kiyas") {
        kiyas_calistir(&a);
        return;
    }
    let turlar: usize = a.get(3).map_or(10, |s| s.parse().unwrap());
    let mod_sec = EgitimModu::from_env();
    let beam: usize = std::env::var("BEAM")
        .ok()
        .map_or(UPOS_VITERBI_BEAM, |s| s.parse().unwrap());
    let early = std::env::var("EARLY").ok().as_deref() == Some("1");
    let marj: f32 = std::env::var("MARJ")
        .ok()
        .map_or(0.0, |s| s.parse().unwrap());
    let c = Analyzer::new();
    let oku_hep = |s: &str, alt_ekle: bool| -> Vec<Ornek> {
        s.split(',')
            .enumerate()
            .flat_map(|(i, y)| {
                let k = y.to_ascii_lowercase();
                assert!(
                    !k.contains("imst") && !k.contains("handtagged"),
                    "yasaklı veri kümesi eğitime veya geliştirmeye giremez: {y}"
                );
                let alan = if k.contains("boun") {
                    0
                } else if k.contains("kenet") {
                    1
                } else if k.contains("penn") {
                    2
                } else {
                    (i + 3).min(7)
                };
                oku(y, alan, alt_ekle, &c)
            })
            .collect()
    };
    let (ornekler, gel) = (oku_hep(&a[1], true), oku_hep(&a[2], false));
    let mut egitim: Vec<&Ornek> = ornekler.iter().collect();
    let gelistirme: Vec<&Ornek> = gel.iter().collect();
    let alan_ac = std::env::var("ALAN").is_ok();
    eprintln!(
        "UPOS eğitim: mod={} beam={} early={} marj={} alan={} turlar={} · eğitim {} · geliştirme {} cümle",
        mod_sec.ad(),
        beam,
        early,
        marj,
        alan_ac,
        turlar,
        egitim.len(),
        gelistirme.len()
    );

    let mut alanlar: Vec<HashMap<u64, [f32; UPOS_N]>> = vec![HashMap::new(); 8];
    let mut e = UposEgitici::default();
    let mut f = Vec::with_capacity(64);
    let mut emit_cache: Vec<Vec<u64>> = Vec::new();
    let mut g1_g = Vec::with_capacity(8);
    let mut g1_p = Vec::with_capacity(8);
    let mut g2_g = Vec::with_capacity(2);
    let mut g2_p = Vec::with_capacity(2);
    let mut tohum: u64 = karistirma_tohumu();
    let mut en_iyi: Option<(f64, usize, Model)> = None;

    for tur in 0..turlar {
        let tur_bas = Instant::now();
        for i in (1..egitim.len()).rev() {
            tohum = tohum
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            egitim.swap(i, (tohum >> 33) as usize % (i + 1));
        }

        for o in &egitim {
            let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
            let mut cu = Cumle::new(&ham);
            cu.turleri_kur(&o.lemma);
            let alan_w = &mut alanlar[o.alan];

            match mod_sec {
                EgitimModu::Greedy => {
                    let (mut t1, mut t2) = (BAS, BAS);
                    for i in 0..ham.len() {
                        e.c += 1.0;
                        upos_ozellikleri(&cu, i, o.kok[i].as_ref(), t1, t2, &mut f);
                        let mut skor = [0.0f32; UPOS_N];
                        for &k in &f {
                            e.ekle_skor(alan_w, alan_ac, k, &mut skor);
                        }
                        let mut en = 0usize;
                        let mut en_s = skor[0];
                        for (y, &s) in skor.iter().enumerate().skip(1) {
                            if s > en_s {
                                en_s = s;
                                en = y;
                            }
                        }
                        let g = o.altin[i];
                        if en != g {
                            for &k in &f {
                                e.guncelle_cift(alan_w, alan_ac, k, g, en);
                            }
                        }
                        (t1, t2) = (en as u64 + 1, t1);
                    }
                }
                EgitimModu::Viterbi1 => {
                    e.c += 1.0;
                    let tahmin = viterbi1_egitim_coz(
                        &e,
                        alan_w,
                        alan_ac,
                        &cu,
                        &o.kok,
                        &o.altin,
                        marj,
                        &mut emit_cache,
                        &mut g1_p,
                    );
                    if tahmin != o.altin {
                        for i in 0..ham.len() {
                            let g = o.altin[i];
                            let p = tahmin[i];
                            if g != p {
                                for &k in &emit_cache[i] {
                                    e.guncelle_cift(alan_w, alan_ac, k, g, p);
                                }
                            }
                            let t1_g = if i == 0 {
                                BAS
                            } else {
                                o.altin[i - 1] as u64 + 1
                            };
                            let t1_p = if i == 0 {
                                BAS
                            } else {
                                tahmin[i - 1] as u64 + 1
                            };
                            if g != p || t1_g != t1_p {
                                upos_ozellikleri_gecis1(&cu, i, o.kok[i].as_ref(), t1_g, &mut g1_g);
                                upos_ozellikleri_gecis1(&cu, i, o.kok[i].as_ref(), t1_p, &mut g1_p);
                                for &k in &g1_g {
                                    e.guncelle_tek(alan_w, alan_ac, k, g, 1.0);
                                }
                                for &k in &g1_p {
                                    e.guncelle_tek(alan_w, alan_ac, k, p, -1.0);
                                }
                            }
                        }
                    }
                }
                EgitimModu::Viterbi2 => {
                    e.c += 1.0;
                    let tahmin = viterbi2_egitim_coz(
                        &e,
                        alan_w,
                        alan_ac,
                        &cu,
                        &o.kok,
                        &o.altin,
                        marj,
                        beam,
                        early.then_some(o.altin.as_slice()),
                        &mut emit_cache,
                        &mut g1_p,
                        &mut g2_p,
                    );
                    let len = tahmin.len();
                    if tahmin.as_slice() != &o.altin[..len] {
                        for i in 0..len {
                            let g = o.altin[i];
                            let p = tahmin[i];
                            if g != p {
                                for &k in &emit_cache[i] {
                                    e.guncelle_cift(alan_w, alan_ac, k, g, p);
                                }
                            }
                            let t1_g = if i == 0 {
                                BAS
                            } else {
                                o.altin[i - 1] as u64 + 1
                            };
                            let t1_p = if i == 0 {
                                BAS
                            } else {
                                tahmin[i - 1] as u64 + 1
                            };
                            let t2_g = if i < 2 {
                                BAS
                            } else {
                                o.altin[i - 2] as u64 + 1
                            };
                            let t2_p = if i < 2 { BAS } else { tahmin[i - 2] as u64 + 1 };
                            if g != p || t1_g != t1_p {
                                upos_ozellikleri_gecis1(&cu, i, o.kok[i].as_ref(), t1_g, &mut g1_g);
                                upos_ozellikleri_gecis1(&cu, i, o.kok[i].as_ref(), t1_p, &mut g1_p);
                                for &k in &g1_g {
                                    e.guncelle_tek(alan_w, alan_ac, k, g, 1.0);
                                }
                                for &k in &g1_p {
                                    e.guncelle_tek(alan_w, alan_ac, k, p, -1.0);
                                }
                            }
                            if g != p || t1_g != t1_p || t2_g != t2_p {
                                upos_ozellikleri_gecis2(
                                    &cu,
                                    i,
                                    o.kok[i].as_ref(),
                                    t1_g,
                                    t2_g,
                                    &mut g2_g,
                                );
                                upos_ozellikleri_gecis2(
                                    &cu,
                                    i,
                                    o.kok[i].as_ref(),
                                    t1_p,
                                    t2_p,
                                    &mut g2_p,
                                );
                                for &k in &g2_g {
                                    e.guncelle_tek(alan_w, alan_ac, k, g, 1.0);
                                }
                                for &k in &g2_p {
                                    e.guncelle_tek(alan_w, alan_ac, k, p, -1.0);
                                }
                            }
                        }
                    }
                }
            }
        }

        let m = e.model();
        let (d, dogru, toplam) = olc_mod(&m, &gelistirme, mod_sec, beam);
        eprintln!(
            "tur {tur}: geliştirme %{d:.3} ({dogru}/{toplam}) · {} özellik · {:.1}s",
            m.agirlik.len(),
            tur_bas.elapsed().as_secs_f64()
        );
        if en_iyi.as_ref().is_none_or(|(b, _, _)| d > *b) {
            en_iyi = Some((d, tur, m));
        }
    }

    let (en_d, en_tur, mut m) = en_iyi.unwrap();
    eprintln!("en iyi tur: {en_tur} (geliştirme %{en_d:.3})");

    if std::env::var("ESIK_TARA").ok().as_deref() == Some("1") {
        for es in [0.0f32, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0] {
            let mut dm = Model {
                agirlik: m.agirlik.clone(),
            };
            dm.agirlik.retain(|_, w| w.abs() >= es);
            let (dd, dogru, toplam) = olc_mod(&dm, &gelistirme, mod_sec, beam);
            eprintln!(
                "  eşik_tara {es:.1}: {} özellik · geliştirme %{dd:.3} ({dogru}/{toplam})",
                dm.agirlik.len()
            );
        }
    }

    let esik: f32 = std::env::var("ESIK")
        .ok()
        .map_or(0.0, |s| s.parse().unwrap());
    m.agirlik.retain(|_, w| w.abs() >= esik);
    let (d_son, dogru_son, toplam_son) = olc_mod(&m, &gelistirme, mod_sec, beam);
    eprintln!(
        "eşik {esik}: {} özellik, geliştirme %{d_son:.3} ({dogru_son}/{toplam_son}) · toplam {:.1}s",
        m.agirlik.len(),
        t_bas.elapsed().as_secs_f64()
    );
    if let Ok(ud) = std::env::var("UD") {
        let (mut td, mut tn) = (0usize, 0usize);
        for y in ud.split(',') {
            let o = oku(y, 0, false, &c);
            let (dd, dogru, toplam) = olc_mod(&m, &o.iter().collect::<Vec<_>>(), mod_sec, beam);
            println!("{y}: %{dd:.3} ({dogru}/{toplam})");
            td += dogru;
            tn += toplam;
        }
        if tn > 0 {
            println!(
                "UD mikro: %{:.3} ({td}/{tn})",
                100.0 * td as f64 / tn as f64
            );
        }
    }
    if let Ok(cikti) = std::env::var("CIKTI") {
        std::fs::write(cikti, m.bayt()).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn karistirma_tohumu_varsayilan_ve_ozel() {
        assert_eq!(karistirma_tohumu_coz(None), 7);
        assert_eq!(karistirma_tohumu_coz(Some("")), 7);
        assert_eq!(karistirma_tohumu_coz(Some("7")), 7);
        assert_eq!(karistirma_tohumu_coz(Some("13")), 13);
    }

    #[test]
    #[should_panic(expected = "KARISTIRMA_TOHUM")]
    fn karistirma_tohumu_gecersiz_panikler() {
        let _ = karistirma_tohumu_coz(Some("-1"));
    }
}
