//! `+Flex` koruyucu/kapı ablasyonu ve eşik duyarlılığı toplu çıkarım aracı (`flex_ablasyon`).
//!
//! Kullanım:
//!   flex_ablasyon <kip> <girdi.tsv> <ayarlar.tsv> <cikti_dizini>
//!
//! Kipler:
//! - `tweets`        : satır başı `\t` ayrılmış tweet tokenları → `restore_diacritics_ablation`
//! - `default-root`  : satır başı `\t` ayrılmış cümle tokenları → `disambiguate_flexible_ablation` kökü
//! - `default-lemma` : satır başı `\t` ayrılmış cümle tokenları → `disambiguate_full_flexible_ablation` UD lemması
//! - `ud-root`       : `lemma.kkm1` sıfır-atış + esnek havuz (`ascii_ayni_kosul.py` eşleniği) kökü
//! - `ud-lemma`      : `lemma.kkm1` sıfır-atış + esnek havuz onarılmış yüzeyde `disambiguate_lemma`
//!
//! `ayarlar.tsv` satır biçimi (11 sütun, `#` ve boş satırlar atlanır):
//!   ad \t rho_clean \t delta \t tau_0 \t tau_slope \t tau_evidence \t evidence_overrides_clean
//!      \t proper_guard \t pos_guard \t evidence_flag \t redecode

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

use kokek_core::disambig::{Cumle, QuantizedModel, ozellikler_lemma};
use kokek_core::{Analysis, Analyzer, FlexibleGuards, FlexiblePolicy};

fn turkce_harf_mi(c: char) -> bool {
    matches!(
        c,
        'ç' | 'Ç'
            | 'ğ'
            | 'Ğ'
            | 'ı'
            | 'İ'
            | 'ö'
            | 'Ö'
            | 'ş'
            | 'Ş'
            | 'ü'
            | 'Ü'
            | 'â'
            | 'Â'
            | 'î'
            | 'Î'
            | 'û'
            | 'Û'
    )
}

fn ascii_katlanabilir_mi(k: &str) -> bool {
    k.bytes().any(|b| {
        matches!(
            b.to_ascii_lowercase(),
            b'c' | b'g' | b'i' | b'o' | b's' | b'u'
        )
    })
}

struct Ayar {
    ad: String,
    policy: FlexiblePolicy,
    guards: FlexibleGuards,
}

fn parse_f32(s: &str) -> f32 {
    match s.trim() {
        "-inf" | "-infinity" | "-INF" => f32::NEG_INFINITY,
        "inf" | "+inf" | "infinity" | "INF" => f32::INFINITY,
        other => other.parse::<f32>().expect("geçersiz f32"),
    }
}

fn parse_bool(s: &str) -> bool {
    match s.trim() {
        "true" | "1" => true,
        "false" | "0" => false,
        other => panic!("geçersiz bool: {other}"),
    }
}

fn ayarlari_oku(yol: &str) -> Vec<Ayar> {
    let metin = fs::read_to_string(yol).expect("ayar dosyası okunamadı");
    let mut out = Vec::new();
    for satir in metin.lines() {
        let s = satir.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let p: Vec<&str> = s.split('\t').collect();
        assert_eq!(p.len(), 11, "ayar satırı 11 sütun olmalı: {satir}");
        out.push(Ayar {
            ad: p[0].to_string(),
            policy: FlexiblePolicy {
                rho_clean: parse_f32(p[1]),
                delta: parse_f32(p[2]),
                tau_0: parse_f32(p[3]),
                tau_slope: parse_f32(p[4]),
                tau_evidence: parse_f32(p[5]),
                evidence_overrides_clean: parse_bool(p[6]),
            },
            guards: FlexibleGuards {
                proper_guard: parse_bool(p[7]),
                pos_guard: parse_bool(p[8]),
                evidence_flag: parse_bool(p[9]),
                redecode: parse_bool(p[10]),
            },
        });
    }
    out
}

fn cumleleri_oku(yol: &str) -> Vec<Vec<String>> {
    let metin = fs::read_to_string(yol).expect("girdi dosyası okunamadı");
    metin
        .lines()
        .map(|satir| {
            if satir.is_empty() {
                Vec::new()
            } else {
                satir.split('\t').map(String::from).collect()
            }
        })
        .collect()
}

fn cogunluk_yuzeyi(yuzeyler: &[String], adaylar: &[Analysis], kelime: &str) -> String {
    let mut sayac: Vec<(String, usize, usize)> = Vec::new();
    for (y, a) in yuzeyler.iter().zip(adaylar) {
        let e = a.morphemes.len();
        if let Some(g) = sayac.iter_mut().find(|(m, _, _)| m == y) {
            g.1 += 1;
            g.2 = g.2.min(e);
        } else {
            sayac.push((y.clone(), 1, e));
        }
    }
    sayac
        .into_iter()
        .max_by_key(|(_, adet, en_az)| (*adet, std::cmp::Reverse(*en_az)))
        .map_or_else(|| kelime.to_string(), |(y, _, _)| y)
}

/// `ascii_ayni_kosul.py` `zs_sec` ile birebir aynı: `lemma.kkm1` + `ozellikler_lemma` açgözlü seçim.
fn zs_sec(
    model: &QuantizedModel,
    yuzeyler: &[String],
    havuz: &[Vec<Analysis>],
    aday_yuzey: &[Vec<String>],
    onarildi: &[bool],
    ek: &[Vec<f32>],
) -> Vec<Option<usize>> {
    let ortak: Vec<&str> = yuzeyler.iter().map(String::as_str).collect();
    let mut cu = Cumle::new(&ortak);
    cu.turleri_kur(havuz);
    let mut secim: Vec<Option<usize>> = Vec::with_capacity(havuz.len());
    let mut f = Vec::new();
    for (i, adaylar) in havuz.iter().enumerate() {
        if adaylar.is_empty() {
            secim.push(None);
            continue;
        }
        if adaylar.len() == 1 {
            secim.push(Some(0));
            continue;
        }
        let onceki = i
            .checked_sub(1)
            .and_then(|j| secim[j].map(|s| &havuz[j][s]));
        let mut en: Option<(usize, f32)> = None;
        for (k, a) in adaylar.iter().enumerate() {
            let s = if onarildi[i] && aday_yuzey[i][k] != yuzeyler[i] {
                let mut yz = ortak.clone();
                yz[i] = aday_yuzey[i][k].as_str();
                let mut cu_k = Cumle::new(&yz);
                cu_k.turleri_kur(havuz);
                ozellikler_lemma(&cu_k, i, a, onceki, &mut f);
                model.skor(&f)
            } else {
                ozellikler_lemma(&cu, i, a, onceki, &mut f);
                model.skor(&f)
            } + ek[i][k];
            if en.is_none_or(|(_, e)| s > e) {
                en = Some((k, s));
            }
        }
        secim.push(en.map(|(k, _)| k));
    }
    secim
}

/// `ascii_ayni_kosul.py` `zs_esnek` eşleniği: ablasyonlu esnek aday havuzu + `lemma.kkm1` seçimi.
fn zs_esnek(
    c: &Analyzer,
    model: &QuantizedModel,
    w: &[&str],
    policy: FlexiblePolicy,
    guards: FlexibleGuards,
    lemma_kipi: bool,
) -> Vec<String> {
    let turkce_harfli = w.iter().any(|x| x.chars().any(turkce_harf_mi));
    let (havuz, _, _, _) = c.disambiguate_flexible_ablation(w, policy, guards);
    let n = w.len();
    let delta = policy.delta;
    let mut onarildi = vec![false; n];
    let mut aday_yuzey: Vec<Vec<String>> = Vec::with_capacity(n);
    let mut ek: Vec<Vec<f32>> = Vec::with_capacity(n);
    let mut yuzeyler: Vec<String> = Vec::with_capacity(n);
    for i in 0..n {
        let normal = c.analyze(w[i]);
        let p = &havuz[i];
        onarildi[i] = if turkce_harfli {
            *p != normal
        } else {
            ascii_katlanabilir_mi(w[i]) && !p.is_empty()
        };
        let ay: Vec<String> = if onarildi[i] {
            p.iter().map(|a| c.restored_surface(w[i], a)).collect()
        } else {
            vec![w[i].to_string(); p.len()]
        };
        let birlesik = !normal.is_empty()
            && normal.iter().all(|a| p.contains(a))
            && (!turkce_harfli || p.len() > normal.len());
        let e: Vec<f32> = if onarildi[i] && (!turkce_harfli || birlesik) {
            p.iter()
                .zip(&ay)
                .map(|(a, y)| {
                    if normal.contains(a) || y == w[i] {
                        delta
                    } else {
                        0.0
                    }
                })
                .collect()
        } else {
            vec![0.0; p.len()]
        };
        yuzeyler.push(if onarildi[i] && !birlesik {
            cogunluk_yuzeyi(&ay, p, w[i])
        } else {
            w[i].to_string()
        });
        aday_yuzey.push(ay);
        ek.push(e);
    }
    let mut secim = zs_sec(model, &yuzeyler, &havuz, &aday_yuzey, &onarildi, &ek);
    let mut degisti = false;
    for i in 0..n {
        if let (true, Some(s)) = (onarildi[i], secim[i])
            && aday_yuzey[i][s] != yuzeyler[i]
        {
            yuzeyler[i] = aday_yuzey[i][s].clone();
            degisti = true;
        }
    }
    if guards.redecode && n > 1 && degisti {
        secim = zs_sec(model, &yuzeyler, &havuz, &aday_yuzey, &onarildi, &ek);
        for i in 0..n {
            if let (true, Some(s)) = (onarildi[i], secim[i]) {
                yuzeyler[i] = aday_yuzey[i][s].clone();
            }
        }
    }
    if lemma_kipi {
        let y: Vec<&str> = yuzeyler.iter().map(String::as_str).collect();
        c.disambiguate_lemma(&y)
            .into_iter()
            .map(|o| o.map(|a| a.root).unwrap_or_default())
            .collect()
    } else {
        havuz
            .iter()
            .zip(&secim)
            .map(|(p, s)| s.map(|s| p[s].root.clone()).unwrap_or_default())
            .collect()
    }
}

fn satirlari_yaz(yol: &Path, satirlar: &[Vec<String>]) {
    let f = File::create(yol).expect("çıktı dosyası açılamadı");
    let mut w = BufWriter::new(f);
    for row in satirlar {
        for (idx, tok) in row.iter().enumerate() {
            if idx > 0 {
                w.write_all(b"\t").expect("yazma hatası");
            }
            w.write_all(tok.as_bytes()).expect("yazma hatası");
        }
        w.write_all(b"\n").expect("yazma hatası");
    }
    w.flush().expect("flush hatası");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert_eq!(
        args.len(),
        5,
        "kullanım: flex_ablasyon <tweets|default-root|default-lemma|ud-root|ud-lemma> <girdi.tsv> <ayarlar.tsv> <cikti_dizini>"
    );
    let kip = args[1].as_str();
    let girdi = cumleleri_oku(&args[2]);
    let ayarlar = ayarlari_oku(&args[3]);
    let cikti_dizin = Path::new(&args[4]);
    fs::create_dir_all(cikti_dizin).expect("çıktı dizini oluşturulamadı");

    let c = Analyzer::new();
    let lemma_model = c.lemma_model();

    for ayar in &ayarlar {
        let t0 = Instant::now();
        let mut uyumsuz = 0usize;
        let mut sonuclar: Vec<Vec<String>> = Vec::with_capacity(girdi.len());
        match kip {
            "tweets" => {
                for toklar in &girdi {
                    let metin = toklar.join(" ");
                    let onar = c.restore_diacritics_ablation(&metin, ayar.policy, ayar.guards);
                    let parcalar: Vec<String> = onar.split_whitespace().map(String::from).collect();
                    if parcalar.len() == toklar.len() {
                        sonuclar.push(parcalar);
                    } else {
                        uyumsuz += 1;
                        sonuclar.push(
                            toklar
                                .iter()
                                .map(|w| c.restore_diacritics_ablation(w, ayar.policy, ayar.guards))
                                .collect(),
                        );
                    }
                }
            }
            "default-root" => {
                for cum in &girdi {
                    let w: Vec<&str> = cum.iter().map(String::as_str).collect();
                    let (adaylar, _, _, secilen) =
                        c.disambiguate_flexible_ablation(&w, ayar.policy, ayar.guards);
                    sonuclar.push(
                        adaylar
                            .into_iter()
                            .zip(secilen)
                            .map(|(mut a, s)| {
                                s.map(|idx| a.swap_remove(idx).root).unwrap_or_default()
                            })
                            .collect(),
                    );
                }
            }
            "default-lemma" => {
                for cum in &girdi {
                    let w: Vec<&str> = cum.iter().map(String::as_str).collect();
                    let (okumalar, _) =
                        c.disambiguate_full_flexible_ablation(&w, ayar.policy, ayar.guards);
                    sonuclar.push(
                        okumalar
                            .into_iter()
                            .map(|o| o.lemma.map(|a| a.root).unwrap_or_default())
                            .collect(),
                    );
                }
            }
            "ud-root" => {
                for cum in &girdi {
                    let w: Vec<&str> = cum.iter().map(String::as_str).collect();
                    sonuclar.push(zs_esnek(
                        &c,
                        lemma_model,
                        &w,
                        ayar.policy,
                        ayar.guards,
                        false,
                    ));
                }
            }
            "ud-lemma" => {
                for cum in &girdi {
                    let w: Vec<&str> = cum.iter().map(String::as_str).collect();
                    sonuclar.push(zs_esnek(
                        &c,
                        lemma_model,
                        &w,
                        ayar.policy,
                        ayar.guards,
                        true,
                    ));
                }
            }
            other => panic!("bilinmeyen kip: {other}"),
        }
        let sure = t0.elapsed().as_secs_f64();
        satirlari_yaz(&cikti_dizin.join(format!("{}.tsv", ayar.ad)), &sonuclar);
        println!("{}\tuyumsuz={}\tsure_s={:.4}", ayar.ad, uyumsuz, sure);
    }
}
