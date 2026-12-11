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
    Cumle, Model, QuantizedUposModel, UPOS, UPOS_SCHEMA_HASH, UPOS_VITERBI_BEAM, UposCumleOzeti,
    UposModel, upos_anahtar, upos_ozellikleri_emisyon_v2, upos_ozellikleri_gecis1_v2,
    upos_ozellikleri_gecis2_v2, upos_ozellikleri_v2,
};
use kokek_core::{Analysis, Analyzer};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::time::Instant;

#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, _bytes: &[u8]) {}
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = i;
    }
}

type IdMap<V> = HashMap<u64, V, BuildHasherDefault<IdHasher>>;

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
    chosen_lemma: Vec<Option<Analysis>>,
    alan: usize,
}

fn analyzer_with_lemma_path(yol: Option<&str>) -> Analyzer {
    match yol {
        Some(p) => {
            let bytes =
                std::fs::read(p).unwrap_or_else(|e| panic!("LEMMA_MODEL okunamadı ({p}): {e}"));
            Analyzer::builder()
                .with_lemma_model_bytes(bytes)
                .unwrap_or_else(|e| panic!("LEMMA_MODEL geçersiz ({p}): {e}"))
                .build()
                .expect("Analyzer::builder başarısız")
        }
        None => Analyzer::new(),
    }
}

fn ornek_yap(
    k: Vec<String>,
    a: Vec<usize>,
    alan: usize,
    c: &Analyzer,
    use_chosen_lemma: bool,
) -> Ornek {
    let ham: Vec<&str> = k.iter().map(String::as_str).collect();
    let kok = c.disambiguate(&ham);
    let lemma = ham
        .iter()
        .map(|w| c.lemma_candidates_preserving_pos(w))
        .collect();
    let chosen_lemma = if use_chosen_lemma {
        c.disambiguate_lemma(&ham)
    } else {
        vec![None; ham.len()]
    };
    Ornek {
        kelimeler: k,
        altin: a,
        kok,
        lemma,
        chosen_lemma,
        alan,
    }
}

fn oku_with_analyzers(
    yol: &str,
    alan: usize,
    alt_ekle: bool,
    analyzers: &[Analyzer],
    use_chosen_lemma: bool,
) -> Vec<Ornek> {
    let metin = std::fs::read_to_string(yol).expect("ud");
    let mut v = Vec::new();
    let mut sent_idx = 0usize;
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
        let c = &analyzers[sent_idx % analyzers.len()];
        sent_idx += 1;
        v.push(ornek_yap(k, a, alan, c, use_chosen_lemma));
        if alt_ekle && coklu_var && !alt_k.is_empty() {
            v.push(ornek_yap(alt_k, alt_a, alan, c, use_chosen_lemma));
        }
    }
    v
}

fn oku(yol: &str, alan: usize, alt_ekle: bool, c: &Analyzer) -> Vec<Ornek> {
    let use_chosen_lemma = std::env::var("NO_CHOSEN_LEMMA").ok().as_deref() != Some("1");
    oku_with_analyzers(
        yol,
        alan,
        alt_ekle,
        std::slice::from_ref(c),
        use_chosen_lemma,
    )
}

/// Gruplu ortalamalı algılayıcı (`feat & !31 -> [f32; 17]`): 17× daha az karma araması.
#[derive(Default)]
struct UposEgitici {
    w: IdMap<[f32; UPOS_N]>,
    u: IdMap<[f32; UPOS_N]>,
    c: f32,
}

impl UposEgitici {
    #[inline]
    fn ekle_skor(
        &self,
        alan_w: &IdMap<[f32; UPOS_N]>,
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
        alan_w: &mut IdMap<[f32; UPOS_N]>,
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
        alan_w: &mut IdMap<[f32; UPOS_N]>,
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

    fn sifirla_ortalama(&mut self) {
        self.c = 0.0;
        for u_arr in self.u.values_mut() {
            *u_arr = [0.0; UPOS_N];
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

/// Kesin O(1) L2 ağırlık azaltmalı + Polyak ortalamalı 1. derece doğrusal CRF tablosu.
struct CrfTablo {
    w: IdMap<[f32; UPOS_N]>,
    u: IdMap<[f32; UPOS_N]>,
    scale: f64,
    s_sum: f64,
    count: u64,
    l2: f64,
}

impl CrfTablo {
    fn yeni(l2: f64) -> Self {
        Self {
            w: IdMap::default(),
            u: IdMap::default(),
            scale: 1.0,
            s_sum: 0.0,
            count: 0,
            l2,
        }
    }

    #[inline]
    fn ekle_ham(&self, feat: u64, skor: &mut [f64; UPOS_N]) {
        let key = feat & !31;
        if let Some(arr) = self.w.get(&key) {
            for (s, &w) in skor.iter_mut().zip(arr) {
                *s += f64::from(w);
            }
        }
    }

    #[inline]
    fn adim_baslat(&mut self, eta: f64) -> (f32, f32) {
        let s_prev = self.s_sum;
        self.scale *= (1.0 - eta * self.l2).max(1e-6);
        self.s_sum += self.scale;
        self.count += 1;
        let step_raw = -(eta / self.scale) as f32;
        (step_raw, s_prev as f32)
    }

    #[inline]
    fn guncelle(&mut self, feat: u64, grad: &[f32; UPOS_N], step_raw: f32, s_prev: f32) {
        let key = feat & !31;
        let w = self.w.entry(key).or_insert([0.0; UPOS_N]);
        let u = self.u.entry(key).or_insert([0.0; UPOS_N]);
        for y in 0..UPOS_N {
            let gy = grad[y];
            if gy.abs() > 1e-6 {
                let d = step_raw * gy;
                w[y] += d;
                u[y] += s_prev * d;
            }
        }
    }

    fn sifirla_ortalama(&mut self) {
        self.s_sum = 0.0;
        self.count = 0;
        for u_arr in self.u.values_mut() {
            *u_arr = [0.0; UPOS_N];
        }
    }

    fn model(&self) -> Model {
        let mut m = Model::default();
        let bolen = self.count.max(1) as f64;
        let s_sum = self.s_sum;
        for (&key, w_arr) in &self.w {
            let u_arr = &self.u[&key];
            for y in 0..UPOS_N {
                let a = ((s_sum * f64::from(w_arr[y]) - f64::from(u_arr[y])) / bolen) as f32;
                if a != 0.0 {
                    m.agirlik.insert(upos_anahtar(key, y), a);
                }
            }
        }
        m
    }
}

#[inline]
fn logsumexp17(v: &[f64; UPOS_N]) -> f64 {
    let mut mx = f64::NEG_INFINITY;
    for &x in v {
        if x > mx {
            mx = x;
        }
    }
    if !mx.is_finite() {
        return f64::NEG_INFINITY;
    }
    let mut s = 0.0f64;
    for &x in v {
        s += (x - mx).exp();
    }
    mx + s.ln()
}

#[allow(clippy::too_many_arguments)]
fn crf_cumle_adim(
    ortak: &mut CrfTablo,
    alan_t: &mut CrfTablo,
    alan_ac: bool,
    eta: f64,
    cu: &Cumle,
    oz: &UposCumleOzeti,
    altin: &[usize],
    emit_cache: &mut Vec<Vec<u64>>,
    g1_buf: &mut Vec<u64>,
) {
    let n = oz.len();
    if n == 0 {
        return;
    }

    emit_cache.clear();
    let mut emit = vec![[0.0f64; UPOS_N]; n];
    let mut g1_bos = [0.0f64; UPOS_N];
    let mut g1_scores = vec![[[0.0f64; UPOS_N]; UPOS_N]; n];
    let mut g1_keys_bos = Vec::with_capacity(8);
    let os = ortak.scale;
    let as_ = alan_t.scale;

    for i in 0..n {
        let mut em = Vec::with_capacity(112);
        upos_ozellikleri_emisyon_v2(cu, oz, i, &mut em);
        let mut eo = [0.0f64; UPOS_N];
        for &k in &em {
            ortak.ekle_ham(k, &mut eo);
        }
        if alan_ac {
            let mut ea = [0.0f64; UPOS_N];
            for &k in &em {
                alan_t.ekle_ham(k, &mut ea);
            }
            for y in 0..UPOS_N {
                emit[i][y] = eo[y] * os + ea[y] * as_;
            }
        } else {
            for y in 0..UPOS_N {
                emit[i][y] = eo[y] * os;
            }
        }
        emit_cache.push(em);
        if i == 0 {
            upos_ozellikleri_gecis1_v2(cu, oz, 0, BAS, &mut g1_keys_bos);
            let mut go = [0.0f64; UPOS_N];
            for &k in &g1_keys_bos {
                ortak.ekle_ham(k, &mut go);
            }
            if alan_ac {
                let mut ga = [0.0f64; UPOS_N];
                for &k in &g1_keys_bos {
                    alan_t.ekle_ham(k, &mut ga);
                }
                for y in 0..UPOS_N {
                    g1_bos[y] = go[y] * os + ga[y] * as_;
                }
            } else {
                for y in 0..UPOS_N {
                    g1_bos[y] = go[y] * os;
                }
            }
        } else {
            for (p, g1_row) in g1_scores[i].iter_mut().enumerate() {
                let t1 = p as u64 + 1;
                upos_ozellikleri_gecis1_v2(cu, oz, i, t1, g1_buf);
                let mut go = [0.0f64; UPOS_N];
                for &k in g1_buf.iter() {
                    ortak.ekle_ham(k, &mut go);
                }
                if alan_ac {
                    let mut ga = [0.0f64; UPOS_N];
                    for &k in g1_buf.iter() {
                        alan_t.ekle_ham(k, &mut ga);
                    }
                    for y in 0..UPOS_N {
                        g1_row[y] = go[y] * os + ga[y] * as_;
                    }
                } else {
                    for y in 0..UPOS_N {
                        g1_row[y] = go[y] * os;
                    }
                }
            }
        }
    }

    // İleri geçiş (alpha)
    let mut alpha = vec![[0.0f64; UPOS_N]; n];
    for y in 0..UPOS_N {
        alpha[0][y] = emit[0][y] + g1_bos[y];
    }
    for i in 1..n {
        for y in 0..UPOS_N {
            let mut tmp = [0.0f64; UPOS_N];
            for p in 0..UPOS_N {
                tmp[p] = alpha[i - 1][p] + g1_scores[i][p][y];
            }
            alpha[i][y] = emit[i][y] + logsumexp17(&tmp);
        }
    }
    let log_z = logsumexp17(&alpha[n - 1]);
    if !log_z.is_finite() {
        return;
    }

    // Geri geçiş (beta)
    let mut beta = vec![[0.0f64; UPOS_N]; n];
    for i in (0..n - 1).rev() {
        for p in 0..UPOS_N {
            let mut tmp = [0.0f64; UPOS_N];
            for y in 0..UPOS_N {
                tmp[y] = g1_scores[i + 1][p][y] + emit[i + 1][y] + beta[i + 1][y];
            }
            beta[i][p] = logsumexp17(&tmp);
        }
    }

    // O(1) L2 + Polyak adımı
    let (o_step, o_sprev) = ortak.adim_baslat(eta);
    let (a_step, a_sprev) = if alan_ac {
        alan_t.adim_baslat(eta)
    } else {
        (0.0, 0.0)
    };

    // Düğüm ve kenar marjinalleriyle gradyan güncellemesi
    let mut p_prev = [0.0f64; UPOS_N];
    for i in 0..n {
        let gi = altin[i];
        let mut p_node = [0.0f64; UPOS_N];
        let mut grad = [0.0f32; UPOS_N];
        for y in 0..UPOS_N {
            let py = (alpha[i][y] + beta[i][y] - log_z).exp();
            p_node[y] = py;
            grad[y] = (py - if y == gi { 1.0 } else { 0.0 }) as f32;
        }
        if 1.0 - p_node[gi] > 1e-4 {
            for &k in &emit_cache[i] {
                ortak.guncelle(k, &grad, o_step, o_sprev);
                if alan_ac {
                    alan_t.guncelle(k, &grad, a_step, a_sprev);
                }
            }
        }
        if i == 0 {
            if 1.0 - p_node[gi] > 1e-4 {
                for &k in &g1_keys_bos {
                    ortak.guncelle(k, &grad, o_step, o_sprev);
                    if alan_ac {
                        alan_t.guncelle(k, &grad, a_step, a_sprev);
                    }
                }
            }
        } else {
            let g_prev = altin[i - 1];
            for p in 0..UPOS_N {
                if p != g_prev && p_prev[p] < 1e-3 {
                    continue;
                }
                let mut e_grad = [0.0f32; UPOS_N];
                let mut max_abs = 0.0f32;
                let ap = alpha[i - 1][p];
                for y in 0..UPOS_N {
                    let pe = (ap + g1_scores[i][p][y] + emit[i][y] + beta[i][y] - log_z).exp();
                    let target = if p == g_prev && y == gi { 1.0 } else { 0.0 };
                    let gy = (pe - target) as f32;
                    e_grad[y] = gy;
                    let a = gy.abs();
                    if a > max_abs {
                        max_abs = a;
                    }
                }
                if max_abs > 1e-4 {
                    upos_ozellikleri_gecis1_v2(cu, oz, i, p as u64 + 1, g1_buf);
                    for &k in g1_buf.iter() {
                        ortak.guncelle(k, &e_grad, o_step, o_sprev);
                        if alan_ac {
                            alan_t.guncelle(k, &e_grad, a_step, a_sprev);
                        }
                    }
                }
            }
        }
        p_prev = p_node;
    }
}

fn olc_mod_hazir(
    m: &Model,
    o: &[Ornek],
    cumleler: &[Cumle<'_>],
    ozetler: &[UposCumleOzeti],
    mod_sec: EgitimModu,
    beam: usize,
) -> (f64, usize, usize) {
    let (mut d, mut n) = (0usize, 0usize);
    let um = UposModel::modelden(m);
    for ((x, c), oz) in o.iter().zip(cumleler).zip(ozetler) {
        let tahmin = match mod_sec {
            EgitimModu::Greedy => um.sec_acgozlu_ozet(c, oz),
            EgitimModu::Viterbi1 => um.sec_viterbi1_ozet(c, oz),
            EgitimModu::Viterbi2 => um.sec_viterbi2_ozet(c, oz, beam),
        };
        for (y, g) in tahmin.iter().zip(&x.altin) {
            n += 1;
            d += usize::from(y == g);
        }
    }
    (100.0 * d as f64 / n as f64, d, n)
}

fn olc_mod(m: &Model, o: &[&Ornek], mod_sec: EgitimModu, beam: usize) -> (f64, usize, usize) {
    let (mut d, mut n) = (0usize, 0usize);
    let um = UposModel::modelden(m);
    for x in o {
        let ham: Vec<&str> = x.kelimeler.iter().map(String::as_str).collect();
        let mut c = Cumle::new(&ham);
        c.turleri_kur(&x.lemma);
        let tahmin = match mod_sec {
            EgitimModu::Greedy => um.sec_acgozlu_with_lemma(&c, &x.kok, Some(&x.chosen_lemma)),
            EgitimModu::Viterbi1 => um.sec_viterbi1_with_lemma(&c, &x.kok, Some(&x.chosen_lemma)),
            EgitimModu::Viterbi2 => {
                um.sec_viterbi2_with_lemma(&c, &x.kok, Some(&x.chosen_lemma), beam)
            }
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
    alan_w: &IdMap<[f32; UPOS_N]>,
    alan_ac: bool,
    cu: &Cumle,
    oz: &UposCumleOzeti,
    altin: &[usize],
    marj: f32,
    emit_cache: &mut Vec<Vec<u64>>,
    g1_buf: &mut Vec<u64>,
) -> Vec<usize> {
    let n = oz.len();
    if n == 0 {
        return Vec::new();
    }
    emit_cache.clear();
    let mut back: Vec<[u8; UPOS_N]> = vec![[0u8; UPOS_N]; n];
    let mut prev_dp = [0.0f32; UPOS_N];

    let mut em0 = Vec::with_capacity(112);
    upos_ozellikleri_emisyon_v2(cu, oz, 0, &mut em0);
    for &k in &em0 {
        e.ekle_skor(alan_w, alan_ac, k, &mut prev_dp);
    }
    emit_cache.push(em0);
    upos_ozellikleri_gecis1_v2(cu, oz, 0, BAS, g1_buf);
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

    for i in 1..n {
        let mut em = Vec::with_capacity(112);
        upos_ozellikleri_emisyon_v2(cu, oz, i, &mut em);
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
            upos_ozellikleri_gecis1_v2(cu, oz, i, t1, g1_buf);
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
    alan_w: &IdMap<[f32; UPOS_N]>,
    alan_ac: bool,
    cu: &Cumle,
    oz: &UposCumleOzeti,
    altin: &[usize],
    marj: f32,
    beam: usize,
    early_gold: Option<&[usize]>,
    emit_cache: &mut Vec<Vec<u64>>,
    g1_buf: &mut Vec<u64>,
    g2_buf: &mut Vec<u64>,
) -> Vec<usize> {
    let n = oz.len();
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

    let mut em0 = Vec::with_capacity(112);
    upos_ozellikleri_emisyon_v2(cu, oz, 0, &mut em0);
    let mut s0 = [0.0f32; UPOS_N];
    for &k in &em0 {
        e.ekle_skor(alan_w, alan_ac, k, &mut s0);
    }
    emit_cache.push(em0);
    upos_ozellikleri_gecis1_v2(cu, oz, 0, BAS, g1_buf);
    for &k in g1_buf.iter() {
        e.ekle_skor(alan_w, alan_ac, k, &mut s0);
    }
    upos_ozellikleri_gecis2_v2(cu, oz, 0, BAS, BAS, g2_buf);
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

    for i in 1..bitis {
        let mut em = Vec::with_capacity(112);
        upos_ozellikleri_emisyon_v2(cu, oz, i, &mut em);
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
                    upos_ozellikleri_gecis1_v2(cu, oz, i, t1, g1_buf);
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
            upos_ozellikleri_gecis2_v2(cu, oz, i, t1, t2, g2_buf);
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
        chosen_lemma: &[Option<Analysis>],
        mod_sec: EgitimModu,
        beam: usize,
    ) -> Vec<usize> {
        match (self, mod_sec) {
            (Self::Kkm1(m), EgitimModu::Greedy) => {
                m.sec_acgozlu_with_lemma(c, kok, Some(chosen_lemma))
            }
            (Self::Kkm1(m), EgitimModu::Viterbi1) => {
                m.sec_viterbi1_with_lemma(c, kok, Some(chosen_lemma))
            }
            (Self::Kkm1(m), EgitimModu::Viterbi2) => {
                m.sec_viterbi2_with_lemma(c, kok, Some(chosen_lemma), beam)
            }
            (Self::Bin(m), EgitimModu::Greedy) => {
                m.sec_acgozlu_with_lemma(c, kok, Some(chosen_lemma))
            }
            (Self::Bin(m), EgitimModu::Viterbi1) => {
                m.sec_viterbi1_with_lemma(c, kok, Some(chosen_lemma))
            }
            (Self::Bin(m), EgitimModu::Viterbi2) => {
                m.sec_viterbi2_with_lemma(c, kok, Some(chosen_lemma), beam)
            }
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
    let lemma_yol = std::env::var("LEMMA_MODEL").ok();
    let c = analyzer_with_lemma_path(lemma_yol.as_deref());

    let (mut top_da, mut top_db, mut top_n, mut top_b, mut top_c) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    let (mut top_agree, mut top_sent_agree, mut top_sents) = (0usize, 0usize, 0usize);
    let (mut top_ta, mut top_tb) = (0.0f64, 0.0f64);

    for yol in args[4].split(',') {
        let ornekler = oku(yol, 0, false, &c);
        type KiyasCumle<'a> = (
            Vec<&'a str>,
            Vec<Option<Analysis>>,
            Vec<Vec<Analysis>>,
            Vec<Option<Analysis>>,
            Vec<usize>,
        );
        let mut cumleler: Vec<KiyasCumle<'_>> = Vec::with_capacity(ornekler.len());
        let mut n = 0usize;
        for o in &ornekler {
            let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
            n += o.altin.len();
            cumleler.push((
                ham,
                o.kok.clone(),
                o.lemma.clone(),
                o.chosen_lemma.clone(),
                o.altin.clone(),
            ));
        }
        let hazir: Vec<Cumle<'_>> = cumleler
            .iter()
            .map(|(ham, _, lemma, _, _)| {
                let mut cu = Cumle::new(ham);
                cu.turleri_kur(lemma);
                cu
            })
            .collect();

        let ta0 = Instant::now();
        let tahmin_a: Vec<Vec<usize>> = hazir
            .iter()
            .zip(&cumleler)
            .map(|(cu, (_, kok, _, ch_lem, _))| ma.sec(cu, kok, ch_lem, mod_a, beam))
            .collect();
        let ta = ta0.elapsed().as_secs_f64();

        let tb0 = Instant::now();
        let tahmin_b: Vec<Vec<usize>> = hazir
            .iter()
            .zip(&cumleler)
            .map(|(cu, (_, kok, _, ch_lem, _))| mb.sec(cu, kok, ch_lem, mod_b, beam))
            .collect();
        let tb = tb0.elapsed().as_secs_f64();

        let (mut da, mut db, mut bc_b, mut bc_c) = (0usize, 0usize, 0usize, 0usize);
        let (mut agree, mut sent_agree) = (0usize, 0usize);
        for ((pa, pb), (_, _, _, _, altin)) in tahmin_a.iter().zip(&tahmin_b).zip(&cumleler) {
            if pa == pb {
                sent_agree += 1;
            }
            for ((&ya, &yb), &g) in pa.iter().zip(pb).zip(altin) {
                agree += usize::from(ya == yb);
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
        let agree_pct = 100.0 * agree as f64 / n as f64;
        let sent_pct = 100.0 * sent_agree as f64 / cumleler.len().max(1) as f64;
        println!(
            "{yol}: A={acc_a:.3}% ({da}/{n}, {:.0} tok/s) | B={acc_b:.3}% ({db}/{n}, {:.0} tok/s) | delta={:+.3} pp | uyum={agree_pct:.4}% ({agree}/{n}, cumle={sent_pct:.3}% {sent_agree}/{}) | McNemar b={bc_b}, c={bc_c}, p={p:.3e}",
            n as f64 / ta,
            n as f64 / tb,
            acc_b - acc_a,
            cumleler.len(),
        );
        top_da += da;
        top_db += db;
        top_n += n;
        top_b += bc_b;
        top_c += bc_c;
        top_agree += agree;
        top_sent_agree += sent_agree;
        top_sents += cumleler.len();
        top_ta += ta;
        top_tb += tb;
    }
    if top_n > 0 {
        let acc_a = 100.0 * top_da as f64 / top_n as f64;
        let acc_b = 100.0 * top_db as f64 / top_n as f64;
        let p = mcnemar_kesin_p(top_b, top_c);
        let agree_pct = 100.0 * top_agree as f64 / top_n as f64;
        let sent_pct = 100.0 * top_sent_agree as f64 / top_sents.max(1) as f64;
        println!(
            "MIKRO: A={acc_a:.3}% ({top_da}/{top_n}, {:.0} tok/s) | B={acc_b:.3}% ({top_db}/{top_n}, {:.0} tok/s) | delta={:+.3} pp | uyum={agree_pct:.4}% ({top_agree}/{top_n}, cumle={sent_pct:.3}% {top_sent_agree}/{top_sents}) | McNemar b={top_b}, c={top_c}, p={p:.3e}",
            top_n as f64 / top_ta,
            top_n as f64 / top_tb,
            acc_b - acc_a,
        );
    }
}

fn hata_analiz(args: &[String]) {
    let yol_m = &args[2];
    let beam: usize = std::env::var("BEAM")
        .ok()
        .map_or(UPOS_VITERBI_BEAM, |s| s.parse().unwrap());
    let m = YukluUpos::yukle(yol_m);
    let c = Analyzer::new();

    let mut karisiklik: HashMap<(usize, usize), usize> = HashMap::new();
    let mut kelime_hata: HashMap<(String, usize, usize), usize> = HashMap::new();
    let ornek_filtre = std::env::var("ORNEK").ok();
    let mut ornek_say = 0usize;
    let (mut top_d, mut top_n) = (0usize, 0usize);

    for yol in args[3].split(',') {
        let k = yol.to_ascii_lowercase();
        assert!(
            !k.contains("imst") && !k.contains("handtagged"),
            "yasaklı veri kümesi hata analizine giremez: {yol}"
        );
        let ornekler = oku(yol, 0, false, &c);
        let (mut d, mut n) = (0usize, 0usize);
        for o in &ornekler {
            let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
            let mut cu = Cumle::new(&ham);
            cu.turleri_kur(&o.lemma);
            let tahmin = m.sec(&cu, &o.kok, &o.chosen_lemma, EgitimModu::Viterbi2, beam);
            for (idx, ((w, &p), &g)) in o.kelimeler.iter().zip(&tahmin).zip(&o.altin).enumerate() {
                n += 1;
                if p == g {
                    d += 1;
                } else {
                    *karisiklik.entry((g, p)).or_insert(0) += 1;
                    *kelime_hata.entry((w.to_lowercase(), g, p)).or_insert(0) += 1;
                    if let Some(ref flt) = ornek_filtre
                        && ornek_say < 25
                        && format!("{}:{}", UPOS[g], UPOS[p]) == *flt
                    {
                        ornek_say += 1;
                        let sol = idx.checked_sub(1).map_or("<BOS>", |j| ham[j]);
                        let sag = ham.get(idx + 1).copied().unwrap_or("<EOS>");
                        let kok_s = o.kok[idx].as_ref().map_or("-".to_string(), |a| {
                            format!("{:?}/{:?}", a.pos, a.derived_pos())
                        });
                        let lem_s = o.chosen_lemma[idx].as_ref().map_or("-".to_string(), |a| {
                            format!("{:?}/{:?}", a.pos, a.derived_pos())
                        });
                        println!(
                            "  [{yol}] idx={idx} '{sol}' [{w}] '{sag}' | kok={kok_s} lem={lem_s} | alt={} tah={}",
                            UPOS[g], UPOS[p]
                        );
                    }
                }
            }
        }
        println!("{yol}: %{:.3} ({d}/{n})", 100.0 * d as f64 / n as f64);
        top_d += d;
        top_n += n;
    }
    println!(
        "MIKRO: %{:.3} ({top_d}/{top_n}), toplam hata={}",
        100.0 * top_d as f64 / top_n as f64,
        top_n - top_d
    );
    let mut kv: Vec<_> = karisiklik.into_iter().collect();
    kv.sort_by_key(|a| std::cmp::Reverse(a.1));
    println!("\nEn sık 20 karışıklık (altın -> tahmin):");
    for ((g, p), say) in kv.into_iter().take(20) {
        println!("  {:5} -> {:5} : {say}", UPOS[g], UPOS[p]);
    }
    let mut wv: Vec<_> = kelime_hata.into_iter().collect();
    wv.sort_by_key(|a| std::cmp::Reverse(a.1));
    println!("\nEn sık 30 hatalı kelime (altın -> tahmin):");
    for ((w, g, p), say) in wv.into_iter().take(30) {
        println!("  {w:18} {:5} -> {:5} : {say}", UPOS[g], UPOS[p]);
    }
}

fn main() {
    let t_bas = Instant::now();
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).map(String::as_str) == Some("kiyas") {
        kiyas_calistir(&a);
        return;
    }
    if a.get(1).map(String::as_str) == Some("hata") {
        hata_analiz(&a);
        return;
    }
    let turlar: usize = a.get(3).map_or(10, |s| s.parse().unwrap());
    let mod_sec = EgitimModu::from_env();
    let beam: usize = std::env::var("BEAM")
        .ok()
        .map_or(UPOS_VITERBI_BEAM, |s| s.parse().unwrap());
    let crf = std::env::var("CRF").ok().as_deref() == Some("1");
    let crf_eta: f64 = std::env::var("CRF_ETA")
        .ok()
        .map_or(0.05, |s| s.parse().unwrap());
    let crf_decay: f64 = std::env::var("CRF_DECAY")
        .ok()
        .map_or(0.25, |s| s.parse().unwrap());
    let crf_l2: f64 = std::env::var("CRF_L2")
        .ok()
        .map_or(5e-5, |s| s.parse().unwrap());
    let crf_alan_l2: f64 = std::env::var("CRF_ALAN_L2")
        .ok()
        .map_or(crf_l2 * 2.0, |s| s.parse().unwrap());
    let early = std::env::var("EARLY").ok().as_deref() == Some("1");
    let mira = std::env::var("MIRA").ok().as_deref() == Some("1");
    let mira_c: f32 = std::env::var("MIRA_C")
        .ok()
        .map_or(1.0, |s| s.parse().unwrap());
    let marj: f32 = std::env::var("MARJ")
        .ok()
        .map_or(if mira { 100.0 } else { 0.0 }, |s| s.parse().unwrap());
    let use_chosen_lemma = std::env::var("NO_CHOSEN_LEMMA").ok().as_deref() != Some("1");
    let sabit_tur = std::env::var("SABIT_TUR").ok().as_deref() == Some("1");
    let lemma_yol = std::env::var("LEMMA_MODEL").ok();
    let c = analyzer_with_lemma_path(lemma_yol.as_deref());
    let train_analyzers: Vec<Analyzer> = match std::env::var("OOF_LEMMA_MODELS").ok() {
        Some(list) if !list.trim().is_empty() => list
            .split(',')
            .map(|p| analyzer_with_lemma_path(Some(p.trim())))
            .collect(),
        _ => vec![analyzer_with_lemma_path(lemma_yol.as_deref())],
    };
    let oku_hep = |s: &str, alt_ekle: bool, analyzers: &[Analyzer]| -> Vec<Ornek> {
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
                oku_with_analyzers(y, alan, alt_ekle, analyzers, use_chosen_lemma)
            })
            .collect()
    };
    let (ornekler, gel) = (
        oku_hep(&a[1], true, &train_analyzers),
        oku_hep(&a[2], false, std::slice::from_ref(&c)),
    );
    let ham_egitim: Vec<Vec<&str>> = ornekler
        .iter()
        .map(|o| o.kelimeler.iter().map(String::as_str).collect())
        .collect();
    let cumle_egitim: Vec<Cumle<'_>> = ham_egitim
        .iter()
        .zip(&ornekler)
        .map(|(ham, o)| {
            let mut cu = Cumle::new(ham);
            cu.turleri_kur(&o.lemma);
            cu
        })
        .collect();
    let ozet_egitim: Vec<UposCumleOzeti> = cumle_egitim
        .iter()
        .zip(&ornekler)
        .map(|(cu, o)| {
            UposCumleOzeti::from_slices(cu, &o.kok, use_chosen_lemma.then_some(&o.chosen_lemma))
        })
        .collect();

    let ham_gel: Vec<Vec<&str>> = gel
        .iter()
        .map(|o| o.kelimeler.iter().map(String::as_str).collect())
        .collect();
    let cumle_gel: Vec<Cumle<'_>> = ham_gel
        .iter()
        .zip(&gel)
        .map(|(ham, o)| {
            let mut cu = Cumle::new(ham);
            cu.turleri_kur(&o.lemma);
            cu
        })
        .collect();
    let ozet_gel: Vec<UposCumleOzeti> = cumle_gel
        .iter()
        .zip(&gel)
        .map(|(cu, o)| {
            UposCumleOzeti::from_slices(cu, &o.kok, use_chosen_lemma.then_some(&o.chosen_lemma))
        })
        .collect();

    let mut sira: Vec<usize> = (0..ornekler.len()).collect();
    let alan_ac = std::env::var("ALAN").is_ok();
    eprintln!(
        "UPOS eğitim v2: mod={} beam={} early={} mira={} mira_c={} marj={} alan={} turlar={} chosen_lemma={} oof_folds={} sabit_tur={} · eğitim {} · geliştirme {} cümle",
        mod_sec.ad(),
        beam,
        early,
        mira,
        mira_c,
        marj,
        alan_ac,
        turlar,
        use_chosen_lemma,
        train_analyzers.len(),
        sabit_tur,
        ornekler.len(),
        gel.len()
    );

    let mut alanlar: Vec<IdMap<[f32; UPOS_N]>> = (0..8).map(|_| IdMap::default()).collect();
    let mut e = UposEgitici::default();
    let mut crf_ortak = CrfTablo::yeni(crf_l2);
    let mut crf_alanlar: Vec<CrfTablo> = (0..8).map(|_| CrfTablo::yeni(crf_alan_l2)).collect();
    if crf {
        eprintln!(
            "  CRF L2-SGD+Polyak: eta={crf_eta} decay={crf_decay} l2={crf_l2} alan_l2={crf_alan_l2}"
        );
    }
    let mut f = Vec::with_capacity(112);
    let mut emit_cache: Vec<Vec<u64>> = Vec::new();
    let mut g1_g = Vec::with_capacity(12);
    let mut g1_p = Vec::with_capacity(12);
    let mut g2_g = Vec::with_capacity(4);
    let mut g2_p = Vec::with_capacity(4);
    let mut diff_buf: Vec<(u64, i32)> = Vec::with_capacity(1024);
    let ort_bas: usize = std::env::var("ORT_BAS")
        .ok()
        .map_or(0, |s| s.parse().unwrap());
    let mut tohum: u64 = karistirma_tohumu();
    let mut en_iyi: Option<(f64, usize, Model)> = None;
    let n_ornek = ornekler.len().max(1) as f64;
    let mut adim_say = 0u64;

    for tur in 0..turlar {
        if ort_bas > 0 && tur == ort_bas {
            if crf {
                crf_ortak.sifirla_ortalama();
            } else {
                e.sifirla_ortalama();
            }
        }
        let tur_bas = Instant::now();
        for i in (1..sira.len()).rev() {
            tohum = tohum
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            sira.swap(i, (tohum >> 33) as usize % (i + 1));
        }

        for &idx in &sira {
            let o = &ornekler[idx];
            let cu = &cumle_egitim[idx];
            let oz = &ozet_egitim[idx];
            if crf {
                let eta_t = crf_eta / (1.0 + crf_decay * (adim_say as f64 / n_ornek));
                adim_say += 1;
                crf_cumle_adim(
                    &mut crf_ortak,
                    &mut crf_alanlar[o.alan],
                    alan_ac,
                    eta_t,
                    cu,
                    oz,
                    &o.altin,
                    &mut emit_cache,
                    &mut g1_p,
                );
                continue;
            }
            let alan_w = &mut alanlar[o.alan];

            match mod_sec {
                EgitimModu::Greedy => {
                    let (mut t1, mut t2) = (BAS, BAS);
                    // `i` drives the feature extractor as well as the gold lookup; keep the index form.
                    #[allow(clippy::needless_range_loop)]
                    for i in 0..oz.len() {
                        e.c += 1.0;
                        upos_ozellikleri_v2(cu, oz, i, t1, t2, &mut f);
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
                        cu,
                        oz,
                        &o.altin,
                        marj,
                        &mut emit_cache,
                        &mut g1_p,
                    );
                    if tahmin != o.altin {
                        for i in 0..oz.len() {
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
                                upos_ozellikleri_gecis1_v2(cu, oz, i, t1_g, &mut g1_g);
                                upos_ozellikleri_gecis1_v2(cu, oz, i, t1_p, &mut g1_p);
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
                        cu,
                        oz,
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
                        if mira {
                            diff_buf.clear();
                            let mut hamming = 0usize;
                            for i in 0..len {
                                let g = o.altin[i];
                                let p = tahmin[i];
                                if g != p {
                                    hamming += 1;
                                    for &k in &emit_cache[i] {
                                        diff_buf.push((upos_anahtar(k, g), 1));
                                        diff_buf.push((upos_anahtar(k, p), -1));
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
                                    upos_ozellikleri_gecis1_v2(cu, oz, i, t1_g, &mut g1_g);
                                    upos_ozellikleri_gecis1_v2(cu, oz, i, t1_p, &mut g1_p);
                                    for &k in &g1_g {
                                        diff_buf.push((upos_anahtar(k, g), 1));
                                    }
                                    for &k in &g1_p {
                                        diff_buf.push((upos_anahtar(k, p), -1));
                                    }
                                }
                                if g != p || t1_g != t1_p || t2_g != t2_p {
                                    upos_ozellikleri_gecis2_v2(cu, oz, i, t1_g, t2_g, &mut g2_g);
                                    upos_ozellikleri_gecis2_v2(cu, oz, i, t1_p, t2_p, &mut g2_p);
                                    for &k in &g2_g {
                                        diff_buf.push((upos_anahtar(k, g), 1));
                                    }
                                    for &k in &g2_p {
                                        diff_buf.push((upos_anahtar(k, p), -1));
                                    }
                                }
                            }
                            diff_buf.sort_unstable_by_key(|&(k, _)| k);
                            let mut norm_sq = 0.0f32;
                            let mut dot = 0.0f32;
                            let mut write_idx = 0usize;
                            let mut r = 0usize;
                            while r < diff_buf.len() {
                                let k = diff_buf[r].0;
                                let mut cnt = diff_buf[r].1;
                                r += 1;
                                while r < diff_buf.len() && diff_buf[r].0 == k {
                                    cnt += diff_buf[r].1;
                                    r += 1;
                                }
                                if cnt != 0 {
                                    let fkey = k & !31;
                                    let tag = (k & 31) as usize;
                                    let mut w_tot = e.w.get(&fkey).map_or(0.0, |arr| arr[tag]);
                                    if alan_ac {
                                        w_tot += alan_w.get(&fkey).map_or(0.0, |arr| arr[tag]);
                                    }
                                    let cf = cnt as f32;
                                    dot += w_tot * cf;
                                    norm_sq += cf * cf;
                                    diff_buf[write_idx] = (k, cnt);
                                    write_idx += 1;
                                }
                            }
                            let loss = marj * (hamming as f32);
                            let viol = loss - dot;
                            if viol > 0.0 && norm_sq > 0.0 {
                                let eff_norm = if alan_ac { 2.0 * norm_sq } else { norm_sq };
                                let tau = (viol / eff_norm).min(mira_c);
                                for &(k, cnt) in &diff_buf[..write_idx] {
                                    e.guncelle_tek(
                                        alan_w,
                                        alan_ac,
                                        k & !31,
                                        (k & 31) as usize,
                                        tau * (cnt as f32),
                                    );
                                }
                            }
                        } else {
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
                                    upos_ozellikleri_gecis1_v2(cu, oz, i, t1_g, &mut g1_g);
                                    upos_ozellikleri_gecis1_v2(cu, oz, i, t1_p, &mut g1_p);
                                    for &k in &g1_g {
                                        e.guncelle_tek(alan_w, alan_ac, k, g, 1.0);
                                    }
                                    for &k in &g1_p {
                                        e.guncelle_tek(alan_w, alan_ac, k, p, -1.0);
                                    }
                                }
                                if g != p || t1_g != t1_p || t2_g != t2_p {
                                    upos_ozellikleri_gecis2_v2(cu, oz, i, t1_g, t2_g, &mut g2_g);
                                    upos_ozellikleri_gecis2_v2(cu, oz, i, t1_p, t2_p, &mut g2_p);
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
        }

        let m = if crf { crf_ortak.model() } else { e.model() };
        let (d, dogru, toplam) = olc_mod_hazir(&m, &gel, &cumle_gel, &ozet_gel, mod_sec, beam);
        eprintln!(
            "tur {tur}: geliştirme %{d:.3} ({dogru}/{toplam}) · {} özellik · {:.1}s",
            m.agirlik.len(),
            tur_bas.elapsed().as_secs_f64()
        );
        if sabit_tur || en_iyi.as_ref().is_none_or(|(b, _, _)| d > *b) {
            en_iyi = Some((d, tur, m));
        }
    }

    let (en_d, en_tur, mut m) = en_iyi.unwrap();
    if sabit_tur {
        eprintln!("sabit son tur: {en_tur} (geliştirme %{en_d:.3})");
    } else {
        eprintln!("en iyi tur: {en_tur} (geliştirme %{en_d:.3})");
    }

    let budama_k: usize = std::env::var("BUDAMA_K")
        .ok()
        .map_or(0, |s| s.parse().unwrap());
    let ince_tur: usize = std::env::var("INCE_TUR")
        .ok()
        .map_or(4, |s| s.parse().unwrap());
    if budama_k > 0 && mod_sec == EgitimModu::Viterbi2 {
        // Anahtar-grubu L2 budaması: üst `budama_k` benzersiz özellik anahtarını koru.
        let mut gruplar: IdMap<[f32; UPOS_N]> = IdMap::default();
        for (&k, &w) in &m.agirlik {
            gruplar.entry(k & !31).or_insert([0.0; UPOS_N])[(k & 31) as usize] = w;
        }
        let mut sirali: Vec<(u64, f32)> = gruplar
            .iter()
            .map(|(&fk, arr)| {
                let l2: f32 = arr.iter().map(|&x| x * x).sum();
                (fk, l2)
            })
            .collect();
        sirali.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        sirali.truncate(budama_k);

        let mut e2 = UposEgitici::default();
        for &(fk, _) in &sirali {
            if let Some(&arr) = gruplar.get(&fk) {
                e2.w.insert(fk, arr);
                e2.u.insert(fk, [0.0; UPOS_N]);
            }
        }
        let mut alanlar2: Vec<IdMap<[f32; UPOS_N]>> = (0..8)
            .map(|a_idx| {
                let mut m_a = IdMap::default();
                if alan_ac {
                    for &(fk, _) in &sirali {
                        if let Some(&arr) = alanlar[a_idx].get(&fk) {
                            m_a.insert(fk, arr);
                        }
                    }
                }
                m_a
            })
            .collect();

        let m_bud = e2.model();
        let (db, dob, tob) = olc_mod_hazir(&m_bud, &gel, &cumle_gel, &ozet_gel, mod_sec, beam);
        eprintln!(
            "2. aşama grup budama (K={}): {} özellik -> geliştirme %{db:.3} ({dob}/{tob})",
            e2.w.len(),
            m_bud.agirlik.len()
        );
        let mut en_iyi2 = (db, 0usize, m_bud);
        let mira_c2 = mira_c * 0.5;

        for ft in 1..=ince_tur {
            let ft_bas = Instant::now();
            for i in (1..sira.len()).rev() {
                tohum = tohum
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                sira.swap(i, (tohum >> 33) as usize % (i + 1));
            }
            for &idx in &sira {
                let o = &ornekler[idx];
                let cu = &cumle_egitim[idx];
                let oz = &ozet_egitim[idx];
                let alan_w = &mut alanlar2[o.alan];
                e2.c += 1.0;
                let tahmin = viterbi2_egitim_coz(
                    &e2,
                    alan_w,
                    alan_ac,
                    cu,
                    oz,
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
                    diff_buf.clear();
                    let mut hamming = 0usize;
                    for i in 0..len {
                        let g = o.altin[i];
                        let p = tahmin[i];
                        if g != p {
                            hamming += 1;
                            for &k in &emit_cache[i] {
                                diff_buf.push((upos_anahtar(k, g), 1));
                                diff_buf.push((upos_anahtar(k, p), -1));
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
                            upos_ozellikleri_gecis1_v2(cu, oz, i, t1_g, &mut g1_g);
                            upos_ozellikleri_gecis1_v2(cu, oz, i, t1_p, &mut g1_p);
                            for &k in &g1_g {
                                diff_buf.push((upos_anahtar(k, g), 1));
                            }
                            for &k in &g1_p {
                                diff_buf.push((upos_anahtar(k, p), -1));
                            }
                        }
                        if g != p || t1_g != t1_p || t2_g != t2_p {
                            upos_ozellikleri_gecis2_v2(cu, oz, i, t1_g, t2_g, &mut g2_g);
                            upos_ozellikleri_gecis2_v2(cu, oz, i, t1_p, t2_p, &mut g2_p);
                            for &k in &g2_g {
                                diff_buf.push((upos_anahtar(k, g), 1));
                            }
                            for &k in &g2_p {
                                diff_buf.push((upos_anahtar(k, p), -1));
                            }
                        }
                    }
                    diff_buf.sort_unstable_by_key(|&(k, _)| k);
                    let mut norm_sq = 0.0f32;
                    let mut dot = 0.0f32;
                    let mut write_idx = 0usize;
                    let mut r = 0usize;
                    while r < diff_buf.len() {
                        let k = diff_buf[r].0;
                        let mut cnt = diff_buf[r].1;
                        r += 1;
                        while r < diff_buf.len() && diff_buf[r].0 == k {
                            cnt += diff_buf[r].1;
                            r += 1;
                        }
                        let fkey = k & !31;
                        if cnt != 0 && e2.w.contains_key(&fkey) {
                            let tag = (k & 31) as usize;
                            let mut w_tot = e2.w[&fkey][tag];
                            if alan_ac {
                                w_tot += alan_w.get(&fkey).map_or(0.0, |arr| arr[tag]);
                            }
                            let cf = cnt as f32;
                            dot += w_tot * cf;
                            norm_sq += cf * cf;
                            diff_buf[write_idx] = (k, cnt);
                            write_idx += 1;
                        }
                    }
                    let tau_opt = if mira {
                        let loss = marj * (hamming as f32);
                        let viol = loss - dot;
                        if viol > 0.0 && norm_sq > 0.0 {
                            let eff_norm = if alan_ac { 2.0 * norm_sq } else { norm_sq };
                            Some((viol / eff_norm).min(mira_c2))
                        } else {
                            None
                        }
                    } else if write_idx > 0 {
                        Some(0.5f32)
                    } else {
                        None
                    };
                    if let Some(tau) = tau_opt {
                        for &(k, cnt) in &diff_buf[..write_idx] {
                            let fk = k & !31;
                            let tag = (k & 31) as usize;
                            let d = tau * (cnt as f32);
                            if let Some(arr) = e2.w.get_mut(&fk) {
                                arr[tag] += d;
                            }
                            if let Some(arr) = e2.u.get_mut(&fk) {
                                arr[tag] += e2.c * d;
                            }
                            if alan_ac {
                                alan_w.entry(fk).or_insert([0.0; UPOS_N])[tag] += d;
                            }
                        }
                    }
                }
            }
            let mf = e2.model();
            let (df, dof, tof) = olc_mod_hazir(&mf, &gel, &cumle_gel, &ozet_gel, mod_sec, beam);
            eprintln!(
                "  ince tur {ft}: geliştirme %{df:.3} ({dof}/{tof}) · {} özellik · {:.1}s",
                mf.agirlik.len(),
                ft_bas.elapsed().as_secs_f64()
            );
            if sabit_tur || df >= en_iyi2.0 {
                en_iyi2 = (df, ft, mf);
            }
        }
        eprintln!(
            "2. aşama {} ince tur: {} (geliştirme %{:.3})",
            if sabit_tur { "sabit son" } else { "en iyi" },
            en_iyi2.1,
            en_iyi2.0
        );
        m = en_iyi2.2;
    }

    let kkm1_boyut = |md: &Model| -> (usize, usize, f64) {
        let mut anahtarlar: std::collections::HashSet<u64, BuildHasherDefault<IdHasher>> =
            std::collections::HashSet::default();
        for &k in md.agirlik.keys() {
            anahtarlar.insert(k & !31);
        }
        let m_say = anahtarlar.len();
        let p_say = md.agirlik.len();
        let bayt = 135_204 + (m_say + 1) * 8 + p_say * 3;
        (m_say, p_say, bayt as f64 / (1024.0 * 1024.0))
    };

    if std::env::var("ESIK_TARA").ok().as_deref() == Some("1") {
        let grid: &[f32] = if mira {
            &[
                0.0, 0.0005, 0.001, 0.0015, 0.002, 0.0025, 0.003, 0.004, 0.005, 0.007, 0.01,
            ]
        } else {
            &[0.0, 0.25, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0]
        };
        let mut onceki_n = usize::MAX;
        for &es in grid {
            let mut dm = Model {
                agirlik: m.agirlik.clone(),
            };
            dm.agirlik.retain(|_, w| w.abs() >= es);
            let n_oz = dm.agirlik.len();
            if es > 0.0 && (n_oz == onceki_n || !(5_000..=1_500_000).contains(&n_oz)) {
                continue;
            }
            onceki_n = n_oz;
            let (m_say, p_say, mb) = kkm1_boyut(&dm);
            let (dd, dogru, toplam) =
                olc_mod_hazir(&dm, &gel, &cumle_gel, &ozet_gel, mod_sec, beam);
            eprintln!(
                "  eşik_tara {es:.4}: M={m_say} P={p_say} (~{mb:.2} MB) · geliştirme %{dd:.3} ({dogru}/{toplam})"
            );
        }
    }

    let esik: f32 = std::env::var("ESIK")
        .ok()
        .map_or(0.0, |s| s.parse().unwrap());
    m.agirlik.retain(|_, w| w.abs() >= esik);
    let (m_son, p_son, mb_son) = kkm1_boyut(&m);
    let (d_son, dogru_son, toplam_son) =
        olc_mod_hazir(&m, &gel, &cumle_gel, &ozet_gel, mod_sec, beam);
    eprintln!(
        "eşik {esik}: M={m_son} P={p_son} (~{mb_son:.2} MB), geliştirme %{d_son:.3} ({dogru_son}/{toplam_son}) · toplam {:.1}s",
        t_bas.elapsed().as_secs_f64()
    );
    {
        let um_son = UposModel::modelden(&m);
        let mut alan_stat = [(0usize, 0usize); 8];
        for ((x, cu), oz) in gel.iter().zip(&cumle_gel).zip(&ozet_gel) {
            let tahmin = match mod_sec {
                EgitimModu::Greedy => um_son.sec_acgozlu_ozet(cu, oz),
                EgitimModu::Viterbi1 => um_son.sec_viterbi1_ozet(cu, oz),
                EgitimModu::Viterbi2 => um_son.sec_viterbi2_ozet(cu, oz, beam),
            };
            let st = &mut alan_stat[x.alan];
            for (y, g) in tahmin.iter().zip(&x.altin) {
                st.1 += 1;
                st.0 += usize::from(y == g);
            }
        }
        for (a_idx, ad) in [(0, "BOUN"), (1, "Kenet"), (2, "Penn")] {
            let (d, n) = alan_stat[a_idx];
            if n > 0 {
                eprintln!(
                    "  geliştirme-{ad}: %{:.3} ({d}/{n})",
                    100.0 * d as f64 / n as f64
                );
            }
        }
    }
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
