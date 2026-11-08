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
    /// Kelimenin aday türleri, sıralı ("Fiil|Isim"); lemma özellikleri kullanır.
    pub turler: Vec<String>,
}

impl<'a> Cumle<'a> {
    pub fn new(ham: &'a [&'a str]) -> Self {
        Cumle {
            kucuk: ham.iter().map(|w| crate::ses::kucult(w)).collect(),
            buyuk: ham
                .iter()
                .map(|w| w.chars().next().is_some_and(char::is_uppercase))
                .collect(),
            ham,
            turler: Vec::new(),
        }
    }

    /// Komşu kelimelerin aday türlerini hazırlar (`ozellikler_lemma` için).
    pub fn turleri_kur(&mut self, adaylar: &[Vec<Analiz>]) {
        self.turler = adaylar
            .iter()
            .map(|a| {
                let mut t: Vec<&str> = a.iter().map(|x| tur_adi(x.tur)).collect();
                t.sort_unstable();
                t.dedup();
                t.join("|")
            })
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

fn h(parcalar: &[&str]) -> u64 {
    let mut x = FxHasher::default();
    for p in parcalar {
        x.write(p.as_bytes());
        x.write_u8(0xff);
    }
    x.finish()
}

fn son_harfler(s: &str, n: usize) -> &str {
    let k = s.char_indices().rev().nth(n - 1).map_or(0, |(i, _)| i);
    &s[k..]
}

/// `i`. kelimenin `a` adayının özellikleri; `onceki` soldaki seçilmiş çözümleme.
pub fn ozellikler(c: &Cumle, i: usize, a: &Analiz, onceki: Option<&Analiz>, f: &mut Vec<u64>) {
    f.clear();
    let w = c.kucuk[i].as_str();
    let t = tur_adi(a.tur);
    let r = a.kok.as_str();
    let son = a.ekler.last().map_or("-", |e| e.kimlik);
    let mut dizi = String::new();
    for e in &a.ekler {
        dizi.push_str(e.kimlik);
        dizi.push('+');
    }
    let ilk = if i == 0 { "1" } else { "0" };
    let buyuk = if c.buyuk[i] { "B" } else { "k" };
    let p = if i > 0 {
        c.kucuk[i - 1].as_str()
    } else {
        "<s>"
    };
    let n = c.kucuk.get(i + 1).map_or("</s>", String::as_str);
    let (pt, pson, pr) = onceki.map_or(("<s>", "<s>", "<s>"), |o| {
        (
            tur_adi(o.tur),
            o.ekler.last().map_or("-", |e| e.kimlik),
            o.kok.as_str(),
        )
    });
    let ek_say = a.ekler.len().min(6).to_string();
    f.extend([
        h(&["t", t]),
        h(&["r", r]),
        h(&["rt", r, t]),
        h(&["e", &dizi]),
        h(&["te", t, &dizi]),
        h(&["son", son]),
        h(&["tson", t, son]),
        h(&["n", t, &ek_say]),
        h(&["wr", w, r]),
        h(&["wrt", w, r, t]),
        h(&["we", w, t, &dizi]),
        h(&["buyuk", buyuk, ilk, t]),
        h(&["s3", son_harfler(w, 3), t, son]),
        h(&["p", p, t]),
        h(&["pr", p, r]),
        h(&["ps", son_harfler(p, 2), t, son]),
        h(&["nx", n, t]),
        h(&["ns", son_harfler(n, 3), t, son]),
        h(&["pt", pt, t]),
        h(&["ptson", pt, pson, t, son]),
        h(&["prr", pr, r]),
    ]);
}

/// Lemma adayının türü: kelimenin kendisi, sözlük kökü ya da türev öneki.
fn aday_turu(w: &str, a: &Analiz) -> &'static str {
    let w: String = crate::ses::sapkasiz(w)
        .chars()
        .filter(|c| !matches!(c, '\'' | '’'))
        .collect();
    if a.kok == w {
        if a.ekler.is_empty() { "K" } else { "KE" }
    } else if a.kok == crate::ses::sapkasiz(&a.lemma) {
        "R"
    } else {
        "T"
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
    let w = c.kucuk[i].as_str();
    let k = aday_turu(w, a);
    let t = tur_adi(a.tur);
    let son = a.ekler.last().map_or("-", |e| e.kimlik);
    let bos = "";
    let nt = c.turler.get(i + 1).map_or("</s>", String::as_str);
    let pt = if i > 0 {
        c.turler.get(i - 1).map_or(bos, String::as_str)
    } else {
        "<s>"
    };
    let bt = c.turler.get(i).map_or(bos, String::as_str);
    let pson = onceki.map_or("<s>", |o| o.ekler.last().map_or("-", |e| e.kimlik));
    let p = if i > 0 {
        c.kucuk[i - 1].as_str()
    } else {
        "<s>"
    };
    let n = c.kucuk.get(i + 1).map_or("</s>", String::as_str);
    let uz = (w.chars().count().saturating_sub(a.kok.chars().count()))
        .min(8)
        .to_string();
    f.extend([
        h(&["k", k]),
        h(&["kt", k, t]),
        h(&["kson", k, son]),
        h(&["kuz", k, &uz]),
        h(&["kr", k, &a.kok]),
        h(&["kw", k, w]),
        h(&["kb", k, bt]),
        h(&["knt", k, nt]),
        h(&["kpt", k, pt]),
        h(&["kps", k, pson]),
        h(&["kp", k, p]),
        h(&["kn", k, n]),
        h(&["ks2", k, son_harfler(w, 2)]),
        h(&["ks4", k, son_harfler(w, 4), t]),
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
