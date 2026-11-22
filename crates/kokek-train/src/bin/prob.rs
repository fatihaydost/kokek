//! Kelimeleri çözümleyip yazdırır: `cargo run --example prob -- kelime...`
fn main() {
    let c = kokek_core::Analyzer::new();
    for k in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let a: Vec<String> = c
            .analyze(&k)
            .iter()
            .map(|a| {
                let k: Vec<&str> = a.morphemes.iter().map(|e| e.id.as_str()).collect();
                format!("{}({:?} {})", a.segmentation(), a.pos, k.join(","))
            })
            .collect();
        println!("{k}\t{:?}\t{:.1}ms", a, t.elapsed().as_secs_f64() * 1e3);
    }
}
