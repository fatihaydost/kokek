//! Altın veriye karşı ölçüm: `cargo run --release --example olc -- <dosya.tsv>`
//!
//! TSV sütunları: kelime, kök, `ek+ek` (sonraki sütunlar yok sayılır). Satır, kökü ve ek
//! yüzeyleri altınla aynı olan en az bir çözümleme varsa doğru sayılır.

use kokek::Cozumleyici;
use std::time::Instant;

fn main() {
    let yol = std::env::args().nth(1).expect("kullanım: olc <dosya.tsv>");
    let metin = std::fs::read_to_string(&yol).expect("dosya okunamadı");
    let t0 = Instant::now();
    let c = Cozumleyici::new();
    let yukleme = t0.elapsed();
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
