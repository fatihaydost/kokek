//! Belirsizlik giderme: cümledeki her kelimenin adaylarından birini seçer.
//!
//! Ortalamalı perceptron (Zemberek'in yaklaşımı): aday, kendi kök/tür/ek özellikleri, kelimenin
//! kendisi, komşu kelimeler ve soldaki seçilmiş çözümlemeyle puanlanır; soldan sağa açgözlü seçim.
//! Model `examples/egit.rs` ile TrMor2018'den eğitilir.

use std::hash::Hasher;

use crate::Analiz;
use crate::sozluk::{FxHasher, HizliMap, Tur};

/// Özellik ağırlıkları (özellik hash'i → ağırlık).
#[derive(Default)]
pub struct Model {
    pub agirlik: HizliMap<u64, f32>,
}

/// Bir cümlenin seçime hazır hali: küçük harfli kelimeler ve büyük harf bilgisi.
pub struct Cumle<'a> {
    pub kucuk: Vec<String>,
    pub buyuk: Vec<bool>,
    pub ham: &'a [&'a str],
    /// Kelime başına önceden hesaplanmış hash'ler: tamamı, son 2, 3 ve 4 harf.
    parca: Vec<[u64; 4]>,
    /// Kelimenin aday türleri kümesi (bit maskesi); lemma özellikleri kullanır.
    pub turler: Vec<u64>,
    /// Şapkasız, kesmesiz küçük yazım; lemma özellikleri kullanır.
    pub duz: Vec<String>,
}

impl<'a> Cumle<'a> {
    pub fn new(ham: &'a [&'a str]) -> Self {
        let kucuk: Vec<String> = ham.iter().map(|w| crate::ses::kucult(w)).collect();
        Cumle {
            parca: kucuk
                .iter()
                .map(|w| {
                    [
                        fx(w),
                        fx(son_harfler(w, 2)),
                        fx(son_harfler(w, 3)),
                        fx(son_harfler(w, 4)),
                    ]
                })
                .collect(),
            kucuk,
            buyuk: ham
                .iter()
                .map(|w| w.chars().next().is_some_and(char::is_uppercase))
                .collect(),
            ham,
            turler: Vec::new(),
            duz: Vec::new(),
        }
    }

    /// Komşu kelimelerin aday türlerini hazırlar (`ozellikler_lemma` için).
    pub fn turleri_kur(&mut self, adaylar: &[Vec<Analiz>]) {
        self.duz = self
            .kucuk
            .iter()
            .map(|w| {
                crate::ses::sapkasiz(w)
                    .chars()
                    .filter(|c| !matches!(c, '\'' | '’'))
                    .collect()
            })
            .collect();
        self.turler = adaylar
            .iter()
            .map(|a| a.iter().fold(0, |m, x| m | (1u64 << tur_no(x.tur))))
            .collect();
    }
}

pub fn tur_adi(t: Tur) -> &'static str {
    match t {
        Tur::Isim => "Isim",
        Tur::OzelIsim => "Ozel",
        Tur::Kisaltma => "Kisa",
        Tur::Zamir(_) => "Zamir",
        Tur::Fiil => "Fiil",
        Tur::Sifat => "Sifat",
        Tur::Sayi => "Sayi",
        Tur::Zarf => "Zarf",
        Tur::Edat => "Edat",
        Tur::Soru => "Soru",
        Tur::Baglac => "Baglac",
        Tur::Unlem => "Unlem",
        Tur::Belirleyici => "Bel",
        Tur::Ikileme => "Ik",
    }
}

const CARPAN: u64 = 0x51_7c_c1_b7_27_22_0a_95;
/// Cümle sınırı ve eksiz aday için ayrılmış parça değerleri.
const BAS: u64 = 0x9e37_79b9_7f4a_7c15;
const SON: u64 = 0xc2b3_e1f7_3a5d_9b01;
const EKSIZ: u64 = 0x7a1f_0c35_d2e4_8b63;

#[inline]
fn fx(s: &str) -> u64 {
    let mut x = FxHasher::default();
    x.write(s.as_bytes());
    x.finish()
}

/// Özellik hash'i: etiket numarası ve önceden hesaplanmış parçalar (dize işi yok).
#[inline]
fn h(etiket: u64, parcalar: &[u64]) -> u64 {
    parcalar.iter().fold(etiket.wrapping_mul(CARPAN), |s, p| {
        (s.rotate_left(5) ^ p).wrapping_mul(CARPAN)
    })
}

fn tur_no(t: Tur) -> u64 {
    match t {
        Tur::Isim => 1,
        Tur::OzelIsim => 2,
        Tur::Kisaltma => 3,
        Tur::Zamir(_) => 4,
        Tur::Fiil => 5,
        Tur::Sifat => 6,
        Tur::Sayi => 7,
        Tur::Zarf => 8,
        Tur::Edat => 9,
        Tur::Soru => 10,
        Tur::Baglac => 11,
        Tur::Unlem => 12,
        Tur::Belirleyici => 13,
        Tur::Ikileme => 14,
    }
}

fn son_ek(a: &Analiz) -> u64 {
    a.ekler.last().map_or(EKSIZ, |e| fx(e.kimlik))
}

fn son_harfler(s: &str, n: usize) -> &str {
    let k = s.char_indices().rev().nth(n - 1).map_or(0, |(i, _)| i);
    &s[k..]
}

/// `i`. kelimenin `a` adayının özellikleri; `onceki` soldaki seçilmiş çözümleme.
pub fn ozellikler(c: &Cumle, i: usize, a: &Analiz, onceki: Option<&Analiz>, f: &mut Vec<u64>) {
    f.clear();
    let [w, _, w3, _] = c.parca[i];
    let t = tur_no(a.tur);
    let r = fx(&a.kok);
    let son = son_ek(a);
    let dizi = a.ekler.iter().fold(0u64, |s, e| {
        (s.rotate_left(5) ^ fx(e.kimlik)).wrapping_mul(CARPAN)
    });
    let ilk = u64::from(i == 0);
    let buyuk = u64::from(c.buyuk[i]);
    let (p, p2) = i
        .checked_sub(1)
        .map_or((BAS, BAS), |j| (c.parca[j][0], c.parca[j][1]));
    let (n, n3) = c.parca.get(i + 1).map_or((SON, SON), |x| (x[0], x[2]));
    let (pt, pson, pr) = onceki.map_or((BAS, BAS, BAS), |o| (tur_no(o.tur), son_ek(o), fx(&o.kok)));
    let ek_say = a.ekler.len().min(6) as u64;
    f.extend([
        h(1, &[t]),
        h(2, &[r]),
        h(3, &[r, t]),
        h(4, &[dizi]),
        h(5, &[t, dizi]),
        h(6, &[son]),
        h(7, &[t, son]),
        h(8, &[t, ek_say]),
        h(9, &[w, r]),
        h(10, &[w, r, t]),
        h(11, &[w, t, dizi]),
        h(12, &[buyuk, ilk, t]),
        h(13, &[w3, t, son]),
        h(14, &[p, t]),
        h(15, &[p, r]),
        h(16, &[p2, t, son]),
        h(17, &[n, t]),
        h(18, &[n3, t, son]),
        h(19, &[pt, t]),
        h(20, &[pt, pson, t, son]),
        h(21, &[pr, r]),
    ]);
}

/// Lemma adayının türü: kelimenin kendisi, sözlük kökü ya da türev öneki.
fn aday_turu(duz: &str, a: &Analiz) -> u64 {
    if a.kok == duz {
        if a.ekler.is_empty() { 1 } else { 2 }
    } else if a
        .kok
        .chars()
        .eq(a.lemma.chars().map(crate::ses::sapkasiz_harf))
    {
        3
    } else {
        4
    }
}

/// Lemma modeli: kök özellikleri + aday türü ve komşu türleri.
pub fn ozellikler_lemma(
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) {
    ozellikler(c, i, a, onceki, f);
    let [w, w2, _, w4] = c.parca[i];
    let k = aday_turu(&c.duz[i], a);
    let t = tur_no(a.tur);
    let r = fx(&a.kok);
    let son = son_ek(a);
    let nt = c.turler.get(i + 1).copied().unwrap_or(SON);
    let pt = i.checked_sub(1).map_or(BAS, |j| c.turler[j]);
    let bt = c.turler[i];
    let pson = onceki.map_or(BAS, son_ek);
    let p = i.checked_sub(1).map_or(BAS, |j| c.parca[j][0]);
    let n = c.parca.get(i + 1).map_or(SON, |x| x[0]);
    let uz = c.kucuk[i]
        .chars()
        .count()
        .saturating_sub(a.kok.chars().count())
        .min(8) as u64;
    f.extend([
        h(31, &[k]),
        h(32, &[k, t]),
        h(33, &[k, son]),
        h(34, &[k, uz]),
        h(35, &[k, r]),
        h(36, &[k, w]),
        h(37, &[k, bt]),
        h(38, &[k, nt]),
        h(39, &[k, pt]),
        h(40, &[k, pson]),
        h(41, &[k, p]),
        h(42, &[k, n]),
        h(43, &[k, w2]),
        h(44, &[k, w4, t]),
    ]);
}

/// UD evrensel sözcük türleri.
pub const UPOS: [&str; 17] = [
    "ADJ", "ADP", "ADV", "AUX", "CCONJ", "DET", "INTJ", "NOUN", "NUM", "PART", "PRON", "PROPN",
    "PUNCT", "SCONJ", "SYM", "VERB", "X",
];

/// Kelimenin biçimi: rakam, noktalama, büyük harf, küçük harf.
fn sekil(w: &str) -> u64 {
    let mut h = w.chars();
    match h.next() {
        Some(c) if c.is_ascii_digit() => 1,
        Some(c) if !c.is_alphanumeric() => 2,
        Some(c) if c.is_uppercase() => {
            if h.all(|x| !x.is_lowercase()) {
                3
            } else {
                4
            }
        }
        _ => 5,
    }
}

/// UPOS etiketleyici özellikleri (etiketten bağımsız; `upos_anahtar` etiketle birleştirir).
/// `kok`: kök modelinin seçtiği çözümleme; `t1`, `t2`: soldaki iki etiket.
pub fn upos_ozellikleri(
    c: &Cumle,
    i: usize,
    kok: Option<&Analiz>,
    t1: u64,
    t2: u64,
    f: &mut Vec<u64>,
) {
    f.clear();
    let [w, w2, w3, w4] = c.parca[i];
    let bi = sekil(c.ham[i]);
    let m = c.turler[i];
    let ilk = u64::from(i == 0);
    let (p, p3, pm) = i.checked_sub(1).map_or((BAS, BAS, BAS), |j| {
        (c.parca[j][0], c.parca[j][2], c.turler[j])
    });
    let (n, n3, nm) = c
        .parca
        .get(i + 1)
        .map_or((SON, SON, SON), |x| (x[0], x[2], c.turler[i + 1]));
    let (kt, kson, kr, kd, ks) = kok.map_or((0, 0, 0, 0, 7), |a| {
        let d = a.ekler.iter().fold(0u64, |s, e| {
            (s.rotate_left(5) ^ fx(e.kimlik)).wrapping_mul(CARPAN)
        });
        (
            tur_no(a.tur),
            son_ek(a),
            fx(&a.kok),
            d,
            a.ekler.len().min(6) as u64,
        )
    });
    let uz = c.kucuk[i].chars().count().min(12) as u64;
    f.extend([
        h(100, &[]),
        h(101, &[w]),
        h(102, &[w2]),
        h(103, &[w3]),
        h(104, &[w4]),
        h(105, &[bi]),
        h(106, &[bi, ilk]),
        h(107, &[uz]),
        h(108, &[m]),
        h(109, &[kt]),
        h(110, &[kson]),
        h(111, &[kr]),
        h(112, &[kd]),
        h(113, &[ks, kt]),
        h(114, &[kt, kson]),
        h(115, &[m, kson]),
        h(116, &[m, w3]),
        h(117, &[p]),
        h(118, &[p3]),
        h(119, &[pm]),
        h(120, &[n]),
        h(121, &[n3]),
        h(122, &[nm]),
        h(123, &[t1]),
        h(124, &[t1, t2]),
        h(125, &[t1, w]),
        h(126, &[t1, w3]),
        h(127, &[t1, m]),
        h(128, &[t1, kson]),
        h(129, &[m, nm]),
        h(130, &[w, n]),
        h(131, &[p, w]),
    ]);
}

/// Özellik + etiket → ağırlık anahtarı: alt 5 bit etiket, üst bitler özellik.
#[inline]
pub fn upos_anahtar(f: u64, etiket: usize) -> u64 {
    (f & !31) | etiket as u64
}

/// UPOS modeli: özellik başına (etiket, ağırlık) listesi; her özellik tek aramayla okunur.
#[derive(Default)]
pub struct UposModel(HizliMap<u64, Vec<(u8, f32)>>);

impl UposModel {
    pub fn modelden(m: &Model) -> Self {
        let mut v = HizliMap::<u64, Vec<(u8, f32)>>::default();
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
                    s[y as usize] += w;
                }
            }
            let en = (0..UPOS.len()).fold(0, |e, y| if s[y] > s[e] { y } else { e });
            v.push(en);
            (t1, t2) = (en as u64 + 1, t1);
        }
        v
    }
}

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

/// Özellik çıkarıcı imzası.
pub type OzellikFn = fn(&Cumle, usize, &Analiz, Option<&Analiz>, &mut Vec<u64>);

impl Model {
    pub fn skor(&self, f: &[u64]) -> f32 {
        f.iter()
            .map(|k| self.agirlik.get(k).copied().unwrap_or(0.0))
            .sum()
    }

    /// Her kelime için seçilen adayın sırası (adayı yoksa `None`).
    pub fn sec(&self, c: &Cumle, adaylar: &[Vec<Analiz>]) -> Vec<Option<usize>> {
        self.sec_ile(c, adaylar, ozellikler)
    }

    /// Verilen özellik çıkarıcıyla soldan sağa açgözlü seçim.
    pub fn sec_ile(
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

    /// İkili biçim: (u64 özellik, f32 ağırlık) çiftleri, küçük uçlu.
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
        for p in b.as_chunks::<12>().0 {
            let (k, w) = p.split_at(8);
            let k = u64::from_le_bytes(k.try_into().unwrap());
            let w = f32::from_le_bytes(w.try_into().unwrap());
            agirlik.insert(k, w);
        }
        Model { agirlik }
    }
}
