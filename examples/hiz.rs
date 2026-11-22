//! Ham metin yolu ölçümü: `hiz dosya [dok]`. Her satır bölünür, `disambiguate_full` çalışır;
//! süre stderr'e. `dok`: sonuçları stdout'a yazar (değişiklik öncesi/sonrası karşılaştırma için).
use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = std::fs::read_to_string(&a[1]).unwrap();
    let dok = a.len() > 2;
    let c = kokek::Analyzer::new();
    let mut o = std::io::BufWriter::new(std::io::stdout().lock());
    let t = std::time::Instant::now();
    let mut n = 0usize;
    for s in m.lines() {
        for cumle in kokek::sentences(s) {
            let p = kokek::tokenize(cumle);
            let k: Vec<&str> = p.iter().map(|x| x.text).collect();
            n += k.len();
            let r = c.disambiguate_full(&k);
            if dok {
                for (w, x) in k.iter().zip(r) {
                    writeln!(
                        o,
                        "{w}\t{:?}\t{:?}\t{}",
                        x.analysis.map(|a| a.segmentation()),
                        x.lemma.map(|l| l.segmentation()),
                        x.upos
                    )
                    .unwrap();
                }
            }
        }
    }
    let d = t.elapsed().as_secs_f64();
    eprintln!("{n} token · {:.0} token/sn", n as f64 / d);
}
