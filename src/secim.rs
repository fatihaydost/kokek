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
