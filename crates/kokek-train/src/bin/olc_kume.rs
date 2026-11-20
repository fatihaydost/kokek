//! Küme ölçümü: `cargo run --release --example olc_kume -- <kume.tsv>`
//!
//! Satır: `kelime \t böl ;; böl ...` (Zemberek'in kapsam içi bölütlemeleri, `tools/Altin.java`).
//! Kelime başına kokek'in bölütleme kümesi altınla karşılaştırılır: kesinlik, duyarlılık ve
//! kümesi birebir aynı olan kelime oranı. Altını boş kelimeler olumsuz örnektir.

use kokek_core::Cozumleyici;
use std::collections::BTreeSet;

fn main() {
    let yol = std::env::args()
        .nth(1)
        .expect("kullanım: olc_kume <kume.tsv>");
    let metin = std::fs::read_to_string(&yol).expect("dosya okunamadı");
    let c = Cozumleyici::new();
    let (mut n, mut ayni, mut dp, mut yp, mut yn) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut fazla: Vec<String> = Vec::new();
    let mut eksik: Vec<String> = Vec::new();
    for satir in metin.lines() {
        let Some((kelime, alt)) = satir.split_once('\t') else {
            continue;
        };
        n += 1;
        let altin: BTreeSet<String> = alt
            .split(" ;; ")
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let bizim: BTreeSet<String> = c.cozumle(kelime).iter().map(|a| a.bolutleme()).collect();
        if altin == bizim {
            ayni += 1;
        }
        dp += altin.intersection(&bizim).count();
        for s in bizim.difference(&altin) {
            yp += 1;
            if fazla.len() < 100000 {
                fazla.push(format!("{kelime}\tfazla={s}\taltın={altin:?}"));
            }
        }
        for s in altin.difference(&bizim) {
            yn += 1;
            if eksik.len() < 100000 {
                eksik.push(format!("{kelime}\teksik={s}\tbizim={bizim:?}"));
            }
        }
    }
    let oran = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
    println!("kelime: {n}");
    println!("kümesi birebir aynı: {ayni} (%{:.1})", oran(ayni, n));
    println!(
        "kesinlik: %{:.2} ({dp} doğru, {yp} fazla)",
        oran(dp, dp + yp)
    );
    println!("duyarlılık: %{:.2} ({yn} eksik)", oran(dp, dp + yn));
    for s in eksik.iter().chain(&fazla) {
        eprintln!("{s}");
    }
}
