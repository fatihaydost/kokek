//! Belirsizlik giderme modelini TrMor2018'den eğitir:
//! `cargo run --release --example egit -- veri/trmor/trmor2018.train [tur]`
//!
//! Cümleler sırasına göre bölünür: i % 10 == 8 geliştirme, == 9 test, gerisi eğitim. Altın kök
//! Oflazer çözümlemesinin kökü (kiyas/olc.py ile aynı normalleştirme). Model `data/secim.bin`'e
//! yazılır; ölçüt harf tokenlarında seçilen kökün doğruluğu.
//!
//! UD lemma modeli: `ALAN=1 ESIK=2 CIKTI=data/lemma.bin cargo run --release --example egit -- ud
//! <train,dev dosyaları> <dev dosyaları> 10` (altın UD LEMMA sütunu).

use kokek::Analiz;
use kokek::secim::{Cumle, Model, OzellikFn, ozellikler, ozellikler_lemma};
use std::collections::HashMap;

thread_local! {
    /// Lemma adaylarıyla çalış (UD lemma modeli); yoksa kök adayları.
    static LEMMA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn ozellik_fn() -> OzellikFn {
    if LEMMA.with(|l| l.get()) {
        ozellikler_lemma
    } else {
        ozellikler
    }
}

struct Ornek {
    kelimeler: Vec<String>,
    altin: Vec<Option<String>>,
    adaylar: Vec<Vec<Analiz>>,
    /// Kaynak ağaç bankası (alan uyarlaması için).
    alan: usize,
}

fn norm(k: &str) -> String {
    kokek::ses::sapkasiz(&kokek::ses::kucult(k))
        .chars()
        .filter(|c| !matches!(c, '\'' | '’' | '-'))
        .collect()
}

fn harf_mi(w: &str) -> bool {
    let mut parcalar = w.split(['\'', '’']);
    let ok = |p: &str| !p.is_empty() && p.chars().all(char::is_alphabetic);
    parcalar.next().is_some_and(ok) && parcalar.next().is_none_or(ok) && parcalar.next().is_none()
}

fn dogru(a: &Analiz, altin: &str) -> bool {
    let k = norm(&a.kok);
    k == altin || (k.ends_with("mak") || k.ends_with("mek")) && k[..k.len() - 3] == *altin
}

fn oku(yol: &str, c: &kokek::Cozumleyici) -> Vec<Ornek> {
    let metin = std::fs::read_to_string(yol).expect("trmor");
    let mut v = Vec::new();
    let (mut k, mut a) = (Vec::new(), Vec::new());
    for s in metin.lines() {
        if s.starts_with("<S ") {
            k.clear();
            a.clear();
        } else if s.starts_with("</S>") {
            if !k.is_empty() {
                let adaylar = k
                    .iter()
                    .zip(&a)
                    .map(|(w, g): (&String, &Option<String>)| match g {
                        Some(_) if LEMMA.with(|l| l.get()) => c.lemma_adaylari(w),
                        Some(_) => c.cozumle(w),
                        None => Vec::new(),
                    })
                    .collect();
                v.push(Ornek {
                    kelimeler: k.clone(),
                    altin: a.clone(),
                    adaylar,
                    alan: 0,
                });
            }
        } else if !s.starts_with('<') {
            let p: Vec<&str> = s.split('\t').collect();
            k.push(p[0].to_string());
            a.push((harf_mi(p[0]) && p.len() > 1).then(|| norm(p[1].split('+').next().unwrap())));
        }
    }
    v
}

/// Ortalamalı perceptron: w ağırlık, u adım ağırlıklı toplam; ortalama = w - u / c.
#[derive(Default)]
struct Egitici {
    w: HashMap<u64, f32>,
    u: HashMap<u64, f32>,
    c: f32,
}

impl Egitici {
    fn guncelle(&mut self, f: &[u64], d: f32) {
        for k in f {
            *self.w.entry(*k).or_default() += d;
            *self.u.entry(*k).or_default() += self.c * d;
        }
    }

    fn model(&self) -> Model {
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

/// UD CoNLL-U: çok sözcüklü token yüzeyiyle, ilk alt sözcüğün lemmasıyla (kiyas/olc.py gibi).
fn oku_ud(yol: &str, c: &kokek::Cozumleyici) -> Vec<Ornek> {
    let metin = std::fs::read_to_string(yol).expect("ud");
    let mut v = Vec::new();
    for blok in metin.split("\n\n") {
        let (mut k, mut a): (Vec<String>, Vec<Option<String>>) = (Vec::new(), Vec::new());
        let mut atla_son = 0usize;
        let mut bekleyen: Option<usize> = None;
        for s in blok
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let p: Vec<&str> = s.split('\t').collect();
            if let Some((x, y)) = p[0].split_once('-') {
                atla_son = y.parse().unwrap();
                bekleyen = Some(x.parse().unwrap());
                k.push(p[1].to_string());
                a.push(None);
                continue;
            }
            let Ok(no) = p[0].parse::<usize>() else {
                continue;
            };
            if bekleyen == Some(no) {
                let son = a.len() - 1;
                a[son] = harf_mi(&k[son]).then(|| norm(p[2]));
                bekleyen = None;
                continue;
            }
            if no <= atla_son {
                continue;
            }
            k.push(p[1].to_string());
            a.push(harf_mi(p[1]).then(|| norm(p[2])));
        }
        if !k.is_empty() {
            let adaylar = k
                .iter()
                .zip(&a)
                .map(|(w, g)| match g {
                    Some(_) if LEMMA.with(|l| l.get()) => c.lemma_adaylari(w),
                    Some(_) => c.cozumle(w),
                    None => Vec::new(),
                })
                .collect();
            v.push(Ornek {
                kelimeler: k,
                altin: a,
                adaylar,
                alan: 0,
            });
        }
    }
    v
}

fn olc(m: &Model, ornekler: &[&Ornek]) -> (f64, f64, f64) {
    let (mut n, mut ilk, mut model, mut tavan) = (0usize, 0usize, 0usize, 0usize);
    for o in ornekler {
        let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
        let mut c = Cumle::new(&ham);
        c.turleri_kur(&o.adaylar);
        let secim = m.sec_ile(&c, &o.adaylar, ozellik_fn());
        for (i, g) in o.altin.iter().enumerate() {
            let Some(g) = g else { continue };
            n += 1;
            let ad = &o.adaylar[i];
            ilk += ad.first().is_some_and(|a| dogru(a, g)) as usize;
            model += secim[i].is_some_and(|s| dogru(&ad[s], g)) as usize;
            tavan += ad.iter().any(|a| dogru(a, g)) as usize;
        }
    }
    let y = |x: usize| 100.0 * x as f64 / n as f64;
    (y(ilk), y(model), y(tavan))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let turlar = 6;
    let c = kokek::Cozumleyici::new();
    // UD lemma modeli: `egit ud egitim1,egitim2 gelistirme1,gelistirme2 [tur]` (test yok, UD ile ölç).
    let ud_mod = a[1] == "ud";
    LEMMA.with(|l| l.set(ud_mod));
    let ud_oku = |yollar: &str| -> Vec<Ornek> {
        yollar
            .split(',')
            .enumerate()
            .flat_map(|(alan, y)| {
                let mut v = oku_ud(y, &c);
                v.iter_mut().for_each(|o| o.alan = alan);
                v
            })
            .collect()
    };
    let (ornekler, ud_gelistirme) = if ud_mod {
        (ud_oku(&a[2]), ud_oku(&a[3]))
    } else {
        (oku(&a[1], &c), Vec::new())
    };
    let turlar: usize = a
        .get(if ud_mod { 4 } else { 2 })
        .map_or(turlar, |s| s.parse().unwrap());
    let bol = |r: usize| -> Vec<&Ornek> {
        ornekler
            .iter()
            .enumerate()
            .filter(|(i, _)| !ud_mod && i % 10 == r)
            .map(|(_, o)| o)
            .collect()
    };
    let (gelistirme, test) = if ud_mod {
        (ud_gelistirme.iter().collect(), Vec::new())
    } else {
        (bol(8), bol(9))
    };
    let mut egitim: Vec<&Ornek> = ornekler
        .iter()
        .enumerate()
        .filter(|(i, _)| ud_mod || i % 10 < 8)
        .map(|(_, o)| o)
        .collect();
    eprintln!(
        "eğitim {} · geliştirme {} · test {} cümle",
        egitim.len(),
        gelistirme.len(),
        test.len()
    );
    let mut e = Egitici::default();
    // Alan uyarlaması (ALAN=1): ağaç bankası başına ek ağırlıklar çelişen uzlaşımı emer; modele
    // yalnız ortak ağırlıklar yazılır (Daumé 2007).
    let alan_ac = std::env::var("ALAN").is_ok();
    let mut alanlar: Vec<HashMap<u64, f32>> = vec![HashMap::new(); 8];
    let mut f = Vec::new();
    let mut g = Vec::new();
    let mut tohum: u64 = 7;
    let mut en_iyi: Option<(f64, Model)> = None;
    for tur in 0..turlar {
        // Deterministik karıştırma (LCG + Fisher-Yates).
        for i in (1..egitim.len()).rev() {
            tohum = tohum
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            egitim.swap(i, (tohum >> 33) as usize % (i + 1));
        }
        for o in &egitim {
            let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
            let mut cu = Cumle::new(&ham);
            cu.turleri_kur(&o.adaylar);
            let oz = ozellik_fn();
            let mut onceki: Option<&Analiz> = None;
            for (i, ad) in o.adaylar.iter().enumerate() {
                e.c += 1.0;
                if ad.is_empty() {
                    onceki = None;
                    continue;
                }
                let skor = |a: &Analiz, f: &mut Vec<u64>| {
                    oz(&cu, i, a, onceki, f);
                    f.iter()
                        .map(|k| {
                            e.w.get(k).copied().unwrap_or(0.0)
                                + alanlar[o.alan].get(k).copied().unwrap_or(0.0)
                        })
                        .sum::<f32>()
                };
                let en = |ad: &[Analiz], filtre: &dyn Fn(&Analiz) -> bool, f: &mut Vec<u64>| {
                    ad.iter()
                        .enumerate()
                        .filter(|(_, a)| filtre(a))
                        .map(|(k, a)| (k, skor(a, f)))
                        .max_by(|x, y| x.1.total_cmp(&y.1))
                        .map(|(k, _)| k)
                };
                let tahmin = en(ad, &|_| true, &mut f).unwrap();
                let altin = o.altin[i].as_deref();
                let dogru_k = altin.and_then(|g| en(ad, &|a| dogru(a, g), &mut f));
                match dogru_k {
                    Some(d) if !dogru(&ad[tahmin], altin.unwrap()) => {
                        oz(&cu, i, &ad[d], onceki, &mut f);
                        oz(&cu, i, &ad[tahmin], onceki, &mut g);
                        e.guncelle(&f, 1.0);
                        e.guncelle(&g, -1.0);
                        if alan_ac {
                            for k in &f {
                                *alanlar[o.alan].entry(*k).or_default() += 1.0;
                            }
                            for k in &g {
                                *alanlar[o.alan].entry(*k).or_default() -= 1.0;
                            }
                        }
                        onceki = Some(&ad[d]);
                    }
                    Some(d) => {
                        onceki = Some(
                            &ad[if dogru(&ad[tahmin], altin.unwrap()) {
                                tahmin
                            } else {
                                d
                            }],
                        )
                    }
                    None => onceki = Some(&ad[tahmin]),
                }
            }
        }
        let m = e.model();
        let (ilk, model, tavan) = olc(&m, &gelistirme);
        eprintln!(
            "tur {tur}: geliştirme ilk aday %{ilk:.2} · model %{model:.2} · tavan %{tavan:.2} · {} özellik",
            m.agirlik.len()
        );
        if en_iyi.as_ref().is_none_or(|(b, _)| model > *b) {
            en_iyi = Some((model, m));
        }
    }
    let (_, mut m) = en_iyi.unwrap();
    // Budama: küçük ağırlıklar modeli büyütür, doğruluğa katkısı yok denecek kadar az.
    let esik: f32 = std::env::var("ESIK")
        .ok()
        .map_or(1.0, |s| s.parse().unwrap());
    m.agirlik.retain(|_, w| w.abs() >= esik);
    let (_, gm, _) = olc(&m, &gelistirme);
    eprintln!(
        "eşik {esik}: {} özellik, geliştirme %{gm:.2}",
        m.agirlik.len()
    );
    let (ilk, model, tavan) = if test.is_empty() {
        (0.0, 0.0, 0.0)
    } else {
        olc(&m, &test)
    };
    println!("test: ilk aday %{ilk:.2} · model %{model:.2} · tavan %{tavan:.2}");
    // Alan dışı: UD ağaç bankaları (UD=yol,yol…).
    if let Ok(ud) = std::env::var("UD") {
        let (mut top, mut n) = (0.0, 0usize);
        for yol in ud.split(',') {
            let o = oku_ud(yol, &c);
            let r: Vec<&Ornek> = o.iter().collect();
            let say: usize = o.iter().map(|x| x.altin.iter().flatten().count()).sum();
            let (ilk, model, tavan) = olc(&m, &r);
            if std::env::var("HATA").is_ok() {
                let mut h = String::new();
                for x in &o {
                    let ham: Vec<&str> = x.kelimeler.iter().map(String::as_str).collect();
                    let mut cu = Cumle::new(&ham);
                    cu.turleri_kur(&x.adaylar);
                    let sec = m.sec_ile(&cu, &x.adaylar, ozellik_fn());
                    for (i, g) in x.altin.iter().enumerate() {
                        let (Some(g), Some(s)) = (g, sec[i]) else {
                            continue;
                        };
                        if !dogru(&x.adaylar[i][s], g) && x.adaylar[i].iter().any(|a| dogru(a, g)) {
                            let ad: Vec<String> = x.adaylar[i]
                                .iter()
                                .map(|a| {
                                    format!("{}:{}", a.bolutleme(), kokek::secim::tur_adi(a.tur))
                                })
                                .collect();
                            h.push_str(&format!(
                                "{}\t{g}\t{}\t{}\n",
                                x.kelimeler[i],
                                x.adaylar[i][s].kok,
                                ad.join(" ")
                            ));
                        }
                    }
                }
                std::fs::write(format!("{yol}.hata"), h).unwrap();
            }
            println!("{yol}: ilk %{ilk:.2} · model %{model:.2} · tavan %{tavan:.2} ({say} token)");
            top += model * say as f64;
            n += say;
        }
        println!("UD toplam: model %{:.2}", top / n as f64);
    }
    let cikti = std::env::var("CIKTI").unwrap_or_else(|_| "data/secim.bin".into());
    std::fs::write(&cikti, m.bayt()).unwrap();
    eprintln!("{cikti}: {} özellik", m.agirlik.len());
}
