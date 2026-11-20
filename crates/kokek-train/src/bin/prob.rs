//! Kelimeleri çözümleyip yazdırır: `cargo run --example prob -- kelime...`
fn main() {
    let c = kokek_core::Cozumleyici::new();
    for k in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let a: Vec<String> = c
            .cozumle(&k)
            .iter()
            .map(|a| {
                let k: Vec<&str> = a.ekler.iter().map(|e| e.kimlik).collect();
                format!("{}({:?} {})", a.bolutleme(), a.tur, k.join(","))
            })
            .collect();
        println!("{k}\t{:?}\t{:.1}ms", a, t.elapsed().as_secs_f64() * 1e3);
    }
}
