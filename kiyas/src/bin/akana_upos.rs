//! akana etiketleri: `akana_upos dosya`, satır başına tokenlar → satır başına UPOS; stderr'e sure_s/kelime.
//! Eşleme yaklaşık (bkz. kiyas/upos_olc.py).
use akana_core::{MorphParse, MorphologicalDisambiguator, PrimaryPos, SecondaryPos};
use std::time::Instant;

fn upos(p: &MorphParse, w: &str) -> &'static str {
    match p.pos {
        PrimaryPos::Noun if p.secondary_pos == SecondaryPos::ProperNoun => "PROPN",
        PrimaryPos::Noun => "NOUN",
        PrimaryPos::Adj => "ADJ",
        PrimaryPos::Adv => "ADV",
        PrimaryPos::Verb => "VERB",
        PrimaryPos::Pron => "PRON",
        PrimaryPos::Num => "NUM",
        PrimaryPos::Det => "DET",
        PrimaryPos::Postp => "ADP",
        PrimaryPos::Conj => "CCONJ",
        PrimaryPos::Interj => "INTJ",
        PrimaryPos::Q => "AUX",
        PrimaryPos::Punc => "PUNCT",
        PrimaryPos::Unknown if !w.chars().any(char::is_alphanumeric) => "PUNCT",
        _ => "X",
    }
}

fn main() {
    let yol = std::env::args().nth(1).expect("dosya");
    let m = std::fs::read_to_string(yol).unwrap();
    let d = MorphologicalDisambiguator::new();
    let (mut n, mut cikti) = (0, String::new());
    let t = Instant::now();
    for s in m.lines() {
        let toklar: Vec<&str> = s.split(' ').collect();
        n += toklar.len();
        let e: Vec<&str> = d
            .disambiguate(&toklar)
            .iter()
            .zip(&toklar)
            .map(|(p, w)| upos(p, w))
            .collect();
        cikti.push_str(&e.join(" "));
        cikti.push('\n');
    }
    let sure = t.elapsed().as_secs_f64();
    print!("{cikti}");
    eprintln!("sure_s={sure:.3} kelime={n}");
}
