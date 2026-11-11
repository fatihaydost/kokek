//! Altın veriye karşı ölçüm:
//! - Üç sütunlu TSV (`kelime\tkök\tek+ek`): `cargo run --release --example olc -- veri/isim.tsv`
//! - TrMor2018 (`<DOC` belge bölmesi `b % 10 == 9` test kümesi; `BOLME=cumle` ile `i % 10 == 9`):
//!   `cargo run --release --example olc -- veri/trmor/trmor2018.train`
//! - UD CoNLL-U (`cumle_lemma` ve `cumle` kök doğruluğu):
//!   `cargo run --release --example olc -- veri/ud/BOUN-test.conllu`

use kokek::{Analiz, Cozumleyici};
use std::time::Instant;

fn norm(k: &str) -> String {
    kokek::ses::sapkasiz(&kokek::ses::kucult(k))
        .chars()
        .filter(|c| !matches!(c, '\'' | '’' | '-'))
        .collect()
}

fn harf_mi(w: &str) -> bool {
    let mut parcalar = w.split(['\'', '’']);
    let uygun = |p: &str| !p.is_empty() && p.chars().all(char::is_alphabetic);
    parcalar.next().is_some_and(uygun)
        && parcalar.next().is_none_or(uygun)
        && parcalar.next().is_none()
}

fn dogru_kok(a: &Analiz, altin: &str) -> bool {
    let k = norm(&a.kok);
    k == altin || (k.ends_with("mak") || k.ends_with("mek")) && k[..k.len() - 3] == *altin
}

fn olc_trmor(yol: &str, c: &Cozumleyici) {
    assert!(
        !yol.to_ascii_lowercase().contains("handtagged"),
        "handtagged alt kümesi kullanılamaz: {yol}"
    );
    let metin = std::fs::read_to_string(yol).expect("dosya okunamadı");
    let cumle_bolme = std::env::var("BOLME").is_ok_and(|s| s == "cumle");
    let mut cumleler: Vec<(usize, Vec<String>, Vec<Option<String>>)> = Vec::new();
    let (mut kelimeler, mut altin) = (Vec::new(), Vec::new());
    let (mut belge_say, mut aktif_belge) = (0usize, 0usize);
    for s in metin.lines() {
        if s.starts_with("<CORPUS") || s.starts_with("<DOC") {
            assert!(
                !s.to_ascii_lowercase().contains("handtagged"),
                "handtagged alt kümesi kullanılamaz: {s}"
            );
            if s.starts_with("<DOC") {
                aktif_belge = belge_say;
                belge_say += 1;
            }
        } else if s.starts_with("<S ") {
            kelimeler.clear();
            altin.clear();
        } else if s.starts_with("</S>") {
            if !kelimeler.is_empty() {
                cumleler.push((
                    aktif_belge,
                    std::mem::take(&mut kelimeler),
                    std::mem::take(&mut altin),
                ));
            }
        } else if !s.starts_with('<') {
            let p: Vec<&str> = s.split('\t').collect();
            kelimeler.push(p[0].to_string());
            let kok =
                (harf_mi(p[0]) && p.len() > 1).then(|| norm(p[1].split('+').next().unwrap_or("")));
            altin.push(kok);
        }
    }
    let t1 = Instant::now();
    let (mut top_cumle, mut n, mut ilk, mut model, mut tavan) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    for (sira, (belge, kel, alt)) in cumleler.iter().enumerate() {
        let anahtar = if cumle_bolme { sira } else { *belge };
        if anahtar % 10 != 9 {
            continue;
        }
        top_cumle += 1;
        let ham: Vec<&str> = kel.iter().map(String::as_str).collect();
        let secilen = c.cumle(&ham);
        for (i, g) in alt.iter().enumerate() {
            let Some(g) = g else { continue };
            n += 1;
            let ad = c.cozumle(&kel[i]);
            if ad.first().is_some_and(|a| dogru_kok(a, g)) {
                ilk += 1;
            }
            if secilen[i].as_ref().is_some_and(|a| dogru_kok(a, g)) {
                model += 1;
            }
            if ad.iter().any(|a| dogru_kok(a, g)) {
                tavan += 1;
            }
        }
    }
    let sure = t1.elapsed();
    let y = |x: usize| 100.0 * x as f64 / n.max(1) as f64;
    println!(
        "TrMor2018 test ({}) · {} cümle · {} kelime",
        if cumle_bolme {
            "cümle i%10==9"
        } else {
            "belge <DOC %10==9"
        },
        top_cumle,
        n
    );
    println!(
        "kök doğruluğu: ilk %{:.2} · model %{:.2} · tavan %{:.2} ({:.0} kelime/sn)",
        y(ilk),
        y(model),
        y(tavan),
        n as f64 / sure.as_secs_f64()
    );
}

#[cfg(feature = "ud")]
fn olc_ud(yollar: &str, c: &Cozumleyici) {
    for yol in yollar.split(',') {
        let metin = std::fs::read_to_string(yol).expect("UD dosyası okunamadı");
        let (mut n, mut dogru_kok_say, mut dogru_lemma_say) = (0usize, 0usize, 0usize);
        let t1 = Instant::now();
        for blok in metin.split("\n\n") {
            let (mut kel, mut alt): (Vec<String>, Vec<Option<String>>) = (Vec::new(), Vec::new());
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
                    kel.push(p[1].to_string());
                    alt.push(None);
                    continue;
                }
                let Ok(no) = p[0].parse::<usize>() else {
                    continue;
                };
                if bekleyen == Some(no) {
                    let son = alt.len() - 1;
                    alt[son] = harf_mi(&kel[son]).then(|| norm(p[2]));
                    bekleyen = None;
                    continue;
                }
                if no <= atla_son {
                    continue;
                }
                kel.push(p[1].to_string());
                alt.push(harf_mi(p[1]).then(|| norm(p[2])));
            }
            if kel.is_empty() {
                continue;
            }
            let ham: Vec<&str> = kel.iter().map(String::as_str).collect();
            let sec_kok = c.cumle(&ham);
            let sec_lem = c.cumle_lemma(&ham);
            for (i, g) in alt.iter().enumerate() {
                let Some(g) = g else { continue };
                n += 1;
                if sec_kok[i].as_ref().is_some_and(|a| dogru_kok(a, g)) {
                    dogru_kok_say += 1;
                }
                if sec_lem[i].as_ref().is_some_and(|a| dogru_kok(a, g)) {
                    dogru_lemma_say += 1;
                }
            }
        }
        let sure = t1.elapsed();
        let y = |x: usize| 100.0 * x as f64 / n.max(1) as f64;
        println!(
            "{yol}: lemma %{:.2} · kök %{:.2} ({n} kelime, {:.0} kelime/sn)",
            y(dogru_lemma_say),
            y(dogru_kok_say),
            n as f64 / sure.as_secs_f64()
        );
    }
}

#[cfg(not(feature = "ud"))]
fn olc_ud(_yollar: &str, _c: &Cozumleyici) {
    panic!("UD ölçümü için `ud` özelliği açık olmalıdır");
}

fn main() {
    let yol = std::env::args()
        .nth(1)
        .expect("kullanım: olc <dosya.tsv | trmor2018.train | dosya.conllu>");
    let t0 = Instant::now();
    let c = Cozumleyici::new();
    let yukleme = t0.elapsed();
    if yol.ends_with(".conllu") {
        olc_ud(&yol, &c);
        return;
    }
    let metin = std::fs::read_to_string(&yol).expect("dosya okunamadı");
    if metin.trim_start().starts_with('<') {
        olc_trmor(&yol, &c);
        return;
    }
    let (mut n, mut kapsam, mut dogru) = (0usize, 0usize, 0usize);
    let mut kacan: Vec<String> = Vec::new();
    let t1 = Instant::now();
    for satir in metin.lines() {
        let f: Vec<&str> = satir.split('\t').collect();
        if f.len() < 3 {
            continue;
        }
        n += 1;
        let altin = format!("{}+{}", f[1], f[2]);
        let analizler = c.cozumle(f[0]);
        if !analizler.is_empty() {
            kapsam += 1;
        }
        if analizler.iter().any(|a| a.bolutleme() == altin) {
            dogru += 1;
        } else if kacan.len() < 25 {
            let bulunan: Vec<String> = analizler.iter().map(|a| a.bolutleme()).collect();
            kacan.push(format!("{}\taltın={}\tbulunan={:?}", f[0], altin, bulunan));
        }
    }
    let sure = t1.elapsed();
    let yuzde = |x: usize| 100.0 * x as f64 / n.max(1) as f64;
    println!(
        "kök sayısı: {}  (yükleme {:.0} ms)",
        c.kok_sayisi(),
        yukleme.as_secs_f64() * 1e3
    );
    println!("satır: {n}");
    println!("kapsam: {kapsam} (%{:.1})", yuzde(kapsam));
    println!("birebir bölütleme: {dogru} (%{:.1})", yuzde(dogru));
    println!("hız: {:.0} kelime/sn", n as f64 / sure.as_secs_f64());
    for k in &kacan {
        eprintln!("{k}");
    }
}
