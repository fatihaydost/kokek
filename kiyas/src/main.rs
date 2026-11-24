//! `kiyas aday <arac> <kelimeler.txt>`: kelime başına aday köklerini yazar (kelime \t kök,kök…).
//! `kiyas cumle <arac> <cumleler.txt>`: cümle başına (boşlukla ayrılmış) seçilen kökleri yazar.
//! Araçlar: kokek (derin kök Viterbi), kokek-acgozlu (derin kök açgözlü), kokek-lemma (UD tarzı lemma),
//! kokek-ud-kok (UD `lemma.bin` ağırlıklarıyla TrMor2018-görmemiş sıfır-atış derin kök), akana.
//! Süreler stderr'e: `yukleme_ms`, `sure_s`, `kelime`.

use std::io::{BufWriter, Write};
use std::time::Instant;

use kokek::disambig::{Cumle, LEMMA_SCHEMA_HASH, ModelKind, QuantizedModel, ozellikler_lemma};
use kokek::{Analysis, Analyzer};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (kip, arac, yol) = (a[1].as_str(), a[2].as_str(), &a[3]);
    let metin = std::fs::read_to_string(yol).expect("girdi");
    let satirlar: Vec<&str> = metin.lines().collect();
    let mut cikti = BufWriter::new(std::io::stdout().lock());
    let t = Instant::now();
    let lemma = arac == "kokek-lemma";
    let acgozlu = arac == "kokek-acgozlu";
    let ud_kok = arac == "kokek-ud-kok";
    let kokek = (arac == "kokek" || acgozlu || lemma || ud_kok).then(Analyzer::new);
    let ud_model = (ud_kok && kip == "cumle").then(|| {
        QuantizedModel::from_bytes(
            include_bytes!("../../data/lemma.kkm1"),
            ModelKind::Lemma,
            LEMMA_SCHEMA_HASH,
        )
        .expect("lemma.kkm1")
    });
    if let (Some(k), Some(m)) = (&kokek, &ud_model) {
        let isinma = vec![k.analyze("ev")];
        let mut cu = Cumle::new(&["ev"]);
        cu.turleri_kur(&isinma);
        let _ = m.sec_ile(&cu, &isinma, ozellikler_lemma);
    } else if let Some(k) = &kokek
        && kip == "cumle"
    {
        if lemma {
            let _ = k.disambiguate_lemma(&["ev"]);
        } else {
            let _ = k.disambiguate(&["ev"]);
        }
    }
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
                k.lemma_candidates(w)
            } else {
                k.analyze(w)
            };
            a.into_iter().map(|a| a.root).collect()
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
                } else if let Some(m) = &ud_model {
                    let k = kokek.as_ref().unwrap();
                    let ad_c: Vec<Vec<Analysis>> =
                        toklar.iter().map(|w| k.analyze(w)).collect();
                    let mut cu = Cumle::new(&toklar);
                    cu.turleri_kur(&ad_c);
                    let idx = m.sec_ile(&cu, &ad_c, ozellikler_lemma);
                    ad_c.into_iter()
                        .zip(idx)
                        .map(|(mut a, s)| s.map(|s| a.swap_remove(s).root).unwrap_or_default())
                        .collect()
                } else {
                    let k = kokek.as_ref().unwrap();
                    if lemma {
                        k.disambiguate_lemma(&toklar)
                    } else if acgozlu {
                        k.disambiguate_greedy(&toklar)
                    } else {
                        k.disambiguate(&toklar)
                    }
                    .into_iter()
                    .map(|a| a.map(|a| a.root).unwrap_or_default())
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
