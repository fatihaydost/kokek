//! Ham metin yolu ölçümü: `hiz dosya [dok]`. Her satır bölünür, `cumle_tam` çalışır; süre
//! stderr'e. `dok`: sonuçları stdout'a yazar (değişiklik öncesi/sonrası karşılaştırma için).
use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = std::fs::read_to_string(&a[1]).unwrap();
    let dok = a.len() > 2;
    let c = kokek::Cozumleyici::new();
    let mut o = std::io::BufWriter::new(std::io::stdout().lock());
    let t = std::time::Instant::now();
    let mut n = 0usize;
    for s in m.lines() {
        for cumle in kokek::bolutleme::cumleler(s) {
            let p = kokek::bolutleme::parcalar(cumle);
            let k: Vec<&str> = p.iter().map(|x| x.metin).collect();
            n += k.len();
            let r = c.cumle_tam(&k);
            if dok {
                for (w, x) in k.iter().zip(r) {
                    writeln!(
                        o,
                        "{w}\t{:?}\t{:?}\t{}",
                        x.analiz.map(|a| a.bolutleme()),
                        x.lemma.map(|l| l.bolutleme()),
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
