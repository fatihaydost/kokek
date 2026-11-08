//! `kiyas aday <arac> <kelimeler.txt>`: kelime başına aday köklerini yazar (kelime \t kök,kök…).
//! `kiyas cumle <arac> <cumleler.txt>`: cümle başına (boşlukla ayrılmış) seçilen kökleri yazar.
//! Araçlar: kokek (derin kök), kokek-lemma (UD tarzı lemma), akana. Süreler stderr'e: `yukleme_ms`, `sure_s`, `kelime`.

use std::io::{BufWriter, Write};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (kip, arac, yol) = (a[1].as_str(), a[2].as_str(), &a[3]);
    let metin = std::fs::read_to_string(yol).expect("girdi");
    let satirlar: Vec<&str> = metin.lines().collect();
    let mut cikti = BufWriter::new(std::io::stdout().lock());
    let t = Instant::now();
    let lemma = arac == "kokek-lemma";
    let kokek = (arac == "kokek" || lemma).then(kokek::Cozumleyici::new);
    let akana = (arac == "akana").then(akana_core::TurkishMorphology::new);
    let akana_s = (arac == "akana" && kip == "cumle")
        .then(|| akana_core::MorphologicalDisambiguator::with_morphology(akana.clone().unwrap()));
    if let Some(m) = &akana {
        m.analyze("ev"); // tembel ilklendirme yüklemeye sayılsın
    }
    let yukleme = t.elapsed();
    let kokler = |w: &str| -> Vec<String> {
        if let Some(k) = &kokek {
            let a = if lemma {
                k.lemma_adaylari(w)
            } else {
                k.cozumle(w)
            };
            a.into_iter().map(|a| a.kok).collect()
        } else {
            akana
                .as_ref()
                .unwrap()
                .analyze(w)
                .into_iter()
                .map(|p| p.root)
                .collect()
        }
    };
    let t = Instant::now();
    let mut n = 0usize;
    for s in &satirlar {
        match kip {
            "aday" => {
                let mut r = kokler(s);
                r.dedup();
                n += 1;
                writeln!(cikti, "{s}\t{}", r.join(",")).unwrap();
            }
            "cumle" => {
                let toklar: Vec<&str> = s.split(' ').collect();
                n += toklar.len();
                let secilen: Vec<String> = if let Some(d) = &akana_s {
                    d.disambiguate(&toklar)
                        .into_iter()
                        .map(|p| p.root)
                        .collect()
                } else {
                    let k = kokek.as_ref().unwrap();
                    if lemma {
                        k.cumle_lemma(&toklar)
                    } else {
                        k.cumle(&toklar)
                    }
                    .into_iter()
                    .map(|a| a.map(|a| a.kok).unwrap_or_default())
                    .collect()
                };
                writeln!(cikti, "{}", secilen.join(" ")).unwrap();
            }
            _ => panic!("kip: aday | cumle"),
        }
    }
    cikti.flush().unwrap();
    eprintln!(
        "yukleme_ms={:.0} sure_s={:.3} kelime={n}",
        yukleme.as_secs_f64() * 1e3,
        t.elapsed().as_secs_f64()
    );
}
