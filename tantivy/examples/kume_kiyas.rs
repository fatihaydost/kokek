//! Snowball kök kesicisinin kelime gruplamasını Zemberek kökleriyle karşılaştırır:
//! `cargo run --release -p kokek-tantivy --example kume_kiyas -- veri/kume.tsv`.
//!
//! Yalnız tek köklü kelimeler alınır (altındaki bütün bölütlemeler aynı kökte). İki kelime
//! aynı köke sahipse aynı terime inmeli (yoksa eksik eşleşme), farklı köklerse inmemeli
//! (yoksa yanlış eşleşme). kokek bu altınla zaten %100 uyumlu olduğu için ona sıfır düşer;
//! sayılar Snowball'ın Zemberek'ten ne kadar ayrıştığıdır, bağımsız doğruluk değildir.

use std::collections::HashMap;

use tantivy::tokenizer::{
    Language, LowerCaser, SimpleTokenizer, Stemmer, TextAnalyzer, TokenStream,
};

fn ciftler(n: usize) -> u64 {
    (n as u64) * (n as u64).saturating_sub(1) / 2
}

fn main() {
    let yol = std::env::args()
        .nth(1)
        .expect("kullanım: kume_kiyas <kume.tsv>");
    let metin = std::fs::read_to_string(yol).expect("dosya okunamadı");
    let mut snowball = TextAnalyzer::builder(SimpleTokenizer::default())
        .filter(LowerCaser)
        .filter(Stemmer::new(Language::Turkish))
        .build();
    // (kök, terim) çiftlerinin sayısı; kökler ve terimler ayrıca sayılır.
    let mut kok_terim: HashMap<(String, String), usize> = HashMap::new();
    let mut ornek: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for satir in metin.lines() {
        let Some((kelime, alt)) = satir.split_once('\t') else {
            continue;
        };
        let mut kokler = alt
            .split(" ;; ")
            .filter(|s| !s.is_empty())
            .map(|b| b.split('+').next().unwrap_or(b));
        let Some(kok) = kokler.next() else { continue };
        if kokler.any(|k| k != kok) {
            continue;
        }
        let mut akis = snowball.token_stream(kelime);
        let mut terim = String::new();
        while akis.advance() {
            terim.push_str(&akis.token().text);
            terim.push(' ');
        }
        let terim = terim.trim_end().to_string();
        let o = ornek.entry(terim.clone()).or_default();
        if o.len() < 50 {
            o.push((kelime.to_string(), kok.to_string()));
        }
        *kok_terim.entry((kok.to_string(), terim)).or_default() += 1;
    }
    let mut kok_say: HashMap<&str, usize> = HashMap::new();
    let mut terim_say: HashMap<&str, usize> = HashMap::new();
    for ((k, t), n) in &kok_terim {
        *kok_say.entry(k).or_default() += n;
        *terim_say.entry(t).or_default() += n;
    }
    let ayni_ikisi: u64 = kok_terim.values().map(|&n| ciftler(n)).sum();
    let ayni_kok: u64 = kok_say.values().map(|&n| ciftler(n)).sum();
    let ayni_terim: u64 = terim_say.values().map(|&n| ciftler(n)).sum();
    let kelime: usize = kok_say.values().sum();
    let tam: usize = kok_terim
        .iter()
        .filter(|((k, t), _)| k == t)
        .map(|(_, n)| n)
        .sum();
    println!("tek köklü kelime: {kelime}, kök: {}", kok_say.len());
    println!(
        "Snowball terimi kökün kendisi: {tam} ({:.1}%)",
        100.0 * tam as f64 / kelime as f64
    );
    println!(
        "aynı kökteki çiftlerden aynı terime inen: {:.1}% (eksik eşleşme {:.1}%)",
        100.0 * ayni_ikisi as f64 / ayni_kok as f64,
        100.0 * (ayni_kok - ayni_ikisi) as f64 / ayni_kok as f64
    );
    println!(
        "aynı terime inen çiftlerden kökü farklı olan: {:.1}%",
        100.0 * (ayni_terim - ayni_ikisi) as f64 / ayni_terim as f64
    );
    // En kalabalık karışık terimlerden örnek.
    let mut karisik: Vec<(&str, usize)> = terim_say
        .iter()
        .filter(|(t, _)| ornek[**t].iter().any(|(_, k)| *k != ornek[**t][0].1))
        .map(|(t, n)| (*t, *n))
        .collect();
    karisik.sort_by(|a, b| b.1.cmp(&a.1));
    for (t, n) in karisik.iter().take(6) {
        let mut kokler: Vec<&str> = ornek[*t].iter().map(|(_, k)| k.as_str()).collect();
        kokler.sort();
        kokler.dedup();
        println!(
            "  {t:>10} ← {n} kelime, kökler: {}",
            kokler
                .iter()
                .take(6)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
}
