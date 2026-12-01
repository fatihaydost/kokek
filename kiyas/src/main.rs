//! `kiyas aday <arac> <kelimeler.txt>`: kelime başına aday köklerini yazar (kelime \t kök,kök…).
//! `kiyas cumle <arac> <cumleler.txt>`: cümle başına (boşlukla ayrılmış) seçilen kökleri yazar.
//! `kiyas tam_analiz <arac> <cumleler.txt>`: cümle başına (\t ile ayrılmış) `<secilen>||<aday1>;<aday2>...` yazar.
//! Araçlar: kokek (derin kök Viterbi), kokek-onbelleksiz (CacheConfig::Disabled), kokek-acgozlu (derin kök açgözlü),
//! kokek-lemma (UD tarzı lemma), kokek-ud-kok (UD `lemma.kkm1` ağırlıklarıyla sıfır-atış derin kök),
//! kokek-ud-kok-onbelleksiz (önbelleksiz UD sıfır-atış), akana.
//! Süreler stderr'e: `yukleme_ms`, `sure_s`, `kelime`.

use std::io::{BufWriter, Write};
use std::time::Instant;

use kokek::disambig::{Cumle, LEMMA_SCHEMA_HASH, ModelKind, QuantizedModel, ozellikler_lemma};
use kokek::{Analysis, Analyzer, CacheConfig, Pos, PronounKind};

fn pos_kanonik(pos: Pos) -> &'static str {
    match pos {
        Pos::Noun => "Noun",
        Pos::ProperNoun => "ProperNoun",
        Pos::Abbreviation => "Abbreviation",
        Pos::Pronoun(PronounKind::Personal) => "Pronoun:Personal",
        Pos::Pronoun(PronounKind::Demonstrative) => "Pronoun:Demonstrative",
        Pos::Pronoun(PronounKind::Quantifier) => "Pronoun:Quantifier",
        Pos::Pronoun(PronounKind::Question) => "Pronoun:Question",
        Pos::Pronoun(PronounKind::Reflexive) => "Pronoun:Reflexive",
        Pos::Pronoun(PronounKind::Other) => "Pronoun:Other",
        Pos::Verb => "Verb",
        Pos::Adjective => "Adjective",
        Pos::Numeral => "Numeral",
        Pos::Adverb => "Adverb",
        Pos::Postposition => "Postposition",
        Pos::Question => "Question",
        Pos::Conjunction => "Conjunction",
        Pos::Interjection => "Interjection",
        Pos::Determiner => "Determiner",
        Pos::Duplicator => "Duplicator",
    }
}

fn analiz_bicimle(a: &Analysis) -> String {
    let mut s = String::with_capacity(a.root.len() + 32);
    s.push_str(&a.root);
    s.push('|');
    s.push_str(pos_kanonik(a.pos));
    s.push('|');
    for (i, m) in a.morphemes.iter().enumerate() {
        if i > 0 {
            s.push('+');
        }
        s.push_str(m.id.as_str());
    }
    s
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (kip, arac, yol) = (a[1].as_str(), a[2].as_str(), &a[3]);
    let metin = std::fs::read_to_string(yol).expect("girdi");
    let satirlar: Vec<&str> = metin.lines().collect();
    let mut cikti = BufWriter::new(std::io::stdout().lock());
    let t = Instant::now();
    let lemma = arac == "kokek-lemma";
    let acgozlu = arac == "kokek-acgozlu";
    let onbelleksiz = arac == "kokek-onbelleksiz" || arac == "kokek-ud-kok-onbelleksiz";
    let ud_kok = arac == "kokek-ud-kok" || arac == "kokek-ud-kok-onbelleksiz";
    let kokek_mi = arac == "kokek" || acgozlu || lemma || ud_kok || onbelleksiz;
    let kokek = kokek_mi.then(|| {
        if onbelleksiz {
            Analyzer::builder()
                .cache(CacheConfig::Disabled)
                .build()
                .expect("kokek-onbelleksiz")
        } else {
            Analyzer::new()
        }
    });
    let ud_model = (ud_kok && (kip == "cumle" || kip == "tam_analiz")).then(|| {
        QuantizedModel::from_bytes(
            include_bytes!("../../crates/kokek-ud-data/data/lemma.kkm1"),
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
        && (kip == "cumle" || kip == "tam_analiz")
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
            "tam_analiz" => {
                let toklar: Vec<&str> = s.split(' ').collect();
                n += toklar.len();
                let k = kokek.as_ref().expect("tam_analiz yalnızca kokek araçlarıyla çalışır");
                let ad_c: Vec<Vec<Analysis>> = toklar.iter().map(|w| k.analyze(w)).collect();
                let secilen: Vec<Option<Analysis>> = if let Some(m) = &ud_model {
                    let mut cu = Cumle::new(&toklar);
                    cu.turleri_kur(&ad_c);
                    let idx = m.sec_ile(&cu, &ad_c, ozellikler_lemma);
                    ad_c.iter()
                        .zip(idx)
                        .map(|(a, s)| s.map(|i| a[i].clone()))
                        .collect()
                } else if acgozlu {
                    k.disambiguate_greedy(&toklar)
                } else {
                    k.disambiguate(&toklar)
                };
                for (ti, (sec, adaylar)) in secilen.iter().zip(&ad_c).enumerate() {
                    if ti > 0 {
                        cikti.write_all(b"\t").unwrap();
                    }
                    if let Some(a) = sec {
                        cikti.write_all(analiz_bicimle(a).as_bytes()).unwrap();
                    }
                    cikti.write_all(b"##").unwrap();
                    for (ai, ad) in adaylar.iter().enumerate() {
                        if ai > 0 {
                            cikti.write_all(b";").unwrap();
                        }
                        cikti.write_all(analiz_bicimle(ad).as_bytes()).unwrap();
                    }
                }
                cikti.write_all(b"\n").unwrap();
            }
            _ => panic!("kip: aday | cumle | tam_analiz"),
        }
    }
    cikti.flush().unwrap();
    eprintln!(
        "yukleme_ms={:.0} sure_s={:.3} kelime={n}",
        yukleme.as_secs_f64() * 1e3,
        t.elapsed().as_secs_f64()
    );
}
