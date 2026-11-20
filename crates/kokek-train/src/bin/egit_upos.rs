//! UPOS etiketleyiciyi UD ağaç bankalarından eğitir:
//! `ALAN=1 ESIK=e CIKTI=data/upos.bin UD=test,... cargo run --release --example egit_upos -- egitim,... gelistirme,... [tur]`
//! Çok sözcüklü tokenlar yüzeyiyle, ilk alt sözcüğün UPOS'uyla (kiyas/upos_olc.py gibi). ALAN=1:
//! dosya başına ek ağırlıklar, modele yalnız ortak ağırlıklar yazılır.

use kokek_core::Analiz;
use kokek_core::secim::{Cumle, Egitici, Model, UPOS, UposModel, upos_anahtar, upos_ozellikleri};
use std::collections::HashMap;

struct Ornek {
    kelimeler: Vec<String>,
    altin: Vec<usize>,
    kok: Vec<Option<Analiz>>,
    lemma: Vec<Vec<Analiz>>,
    alan: usize,
}

fn ornek_yap(k: Vec<String>, a: Vec<usize>, alan: usize, c: &kokek_core::Cozumleyici) -> Ornek {
    let ham: Vec<&str> = k.iter().map(String::as_str).collect();
    let kok = c.cumle(&ham);
    let lemma = ham.iter().map(|w| c.lemma_adaylari(w)).collect();
    Ornek {
        kelimeler: k,
        altin: a,
        kok,
        lemma,
        alan,
    }
}

fn oku(yol: &str, alan: usize, alt_ekle: bool, c: &kokek_core::Cozumleyici) -> Vec<Ornek> {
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

fn olc(m: &Model, o: &[&Ornek]) -> f64 {
    let (mut d, mut n) = (0usize, 0usize);
    let m = UposModel::modelden(m);
    for x in o {
        let ham: Vec<&str> = x.kelimeler.iter().map(String::as_str).collect();
        let mut c = Cumle::new(&ham);
        c.turleri_kur(&x.lemma);
        for (y, g) in m.sec(&c, &x.kok).iter().zip(&x.altin) {
            n += 1;
            d += usize::from(y == g);
        }
    }
    100.0 * d as f64 / n as f64
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let turlar: usize = a.get(3).map_or(8, |s| s.parse().unwrap());
    let c = kokek_core::Cozumleyici::new();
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
    let mut alanlar: Vec<HashMap<u64, f32>> = vec![HashMap::new(); 8];
    let mut e = Egitici::default();
    let mut f = Vec::new();
    let mut tohum: u64 = 7;
    let mut en_iyi: Option<(f64, Model)> = None;
    for tur in 0..turlar {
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
            let (mut t1, mut t2) = (0x9e37_79b9_7f4a_7c15u64, 0x9e37_79b9_7f4a_7c15u64);
            for i in 0..ham.len() {
                e.c += 1.0;
                upos_ozellikleri(&cu, i, o.kok[i].as_ref(), t1, t2, &mut f);
                let (mut en, mut en_s) = (0, f32::MIN);
                for y in 0..UPOS.len() {
                    let s: f32 = f
                        .iter()
                        .map(|&k| {
                            let a = upos_anahtar(k, y);
                            e.w.get(&a).copied().unwrap_or(0.0)
                                + alanlar[o.alan].get(&a).copied().unwrap_or(0.0)
                        })
                        .sum();
                    if s > en_s {
                        (en, en_s) = (y, s);
                    }
                }
                let g = o.altin[i];
                if en != g {
                    e.guncelle(f.iter().map(|&k| upos_anahtar(k, g)), 1.0);
                    e.guncelle(f.iter().map(|&k| upos_anahtar(k, en)), -1.0);
                    if alan_ac {
                        for &k in &f {
                            *alanlar[o.alan].entry(upos_anahtar(k, g)).or_default() += 1.0;
                            *alanlar[o.alan].entry(upos_anahtar(k, en)).or_default() -= 1.0;
                        }
                    }
                }
                (t1, t2) = (en as u64 + 1, t1);
            }
        }
        let m = e.model();
        let d = olc(&m, &gelistirme);
        eprintln!(
            "tur {tur}: geliştirme %{d:.2} · {} özellik",
            m.agirlik.len()
        );
        if en_iyi.as_ref().is_none_or(|(b, _)| d > *b) {
            en_iyi = Some((d, m));
        }
    }
    let (_, mut m) = en_iyi.unwrap();
    let esik: f32 = std::env::var("ESIK")
        .ok()
        .map_or(0.0, |s| s.parse().unwrap());
    m.agirlik.retain(|_, w| w.abs() >= esik);
    eprintln!(
        "eşik {esik}: {} özellik, geliştirme %{:.2}",
        m.agirlik.len(),
        olc(&m, &gelistirme)
    );
    if let Ok(ud) = std::env::var("UD") {
        for y in ud.split(',') {
            let o = oku(y, 0, false, &c);
            println!("{y}: %{:.2}", olc(&m, &o.iter().collect::<Vec<_>>()));
        }
    }
    if let Ok(c) = std::env::var("CIKTI") {
        std::fs::write(c, m.bayt()).unwrap();
    }
}
