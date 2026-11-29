//! Küme ölçümü: `cargo run --release -p kokek-train --bin olc_kume -- <kume.tsv>`
//!
//! Satır: `kelime \t böl ;; böl ...` (Zemberek 0.20.1 kapsam içi bölütlemeleri, `tools/Altin.java`).
//! Kelime başına kokek'in bölütleme kümesi altınla karşılaştırılır: kesinlik, duyarlılık,
//! kümesi birebir aynı olan kelime oranı ve açık `#428/#430` 8-kayıtlı sözlük izin listesi isabetleri.

use kokek_core::{Analyzer, Pos};
use std::collections::BTreeSet;

/// Zemberek `0.20.1` JAR ile sabitlenmiş `master` (`4ff17019`, PR #428/#430) arasındaki
/// açık ve denetlenebilir 8 kayıtlık sözlük farkı (bkz. `docs/adr/0006-zemberek-0201-parity.md`).
///
/// - `4ff17019` ile eklenen özel isimler (`0.20.1` JAR'a göre izinli fazla): `+Ali`, `+Fethi`
/// - `4ff17019` ile çıkarılan kayıtlar (`0.20.1` JAR'a göre izinli eksik):
///   `-şimdikiler`, `-Hasiktir`, `-Hassiktir`, `-Siker`, `-Sikik`, `-Ssik`
const ALLOWLIST_ADDED_PROPER: [&str; 2] = ["ali", "fethi"];
const ALLOWLIST_REMOVED_ROOTS: [&str; 6] = [
    "şimdikiler",
    "hasiktir",
    "hassiktir",
    "siker",
    "sikik",
    "ssik",
];

#[inline]
fn seg_root(seg: &str) -> &str {
    seg.split_once('+').map_or(seg, |(r, _)| r)
}

fn main() {
    let yol = std::env::args()
        .nth(1)
        .expect("kullanım: olc_kume <kume.tsv>");
    let metin = std::fs::read_to_string(&yol).expect("dosya okunamadı");
    let c = Analyzer::new();
    let (mut n, mut ayni, mut dp, mut yp, mut yn) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let (mut allow_fp, mut allow_fn) = (0usize, 0usize);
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
        let analizler = c.analyze(kelime);
        let bizim: BTreeSet<String> = analizler.iter().map(|a| a.segmentation()).collect();
        dp += altin.intersection(&bizim).count();
        let mut word_has_real_diff = false;
        for s in bizim.difference(&altin) {
            let root = seg_root(s);
            let is_allowed_proper = ALLOWLIST_ADDED_PROPER.contains(&root)
                && analizler
                    .iter()
                    .any(|a| a.pos == Pos::ProperNoun && a.segmentation() == *s);
            if is_allowed_proper {
                allow_fp += 1;
                continue;
            }
            word_has_real_diff = true;
            yp += 1;
            if fazla.len() < 100000 {
                fazla.push(format!("{kelime}\tfazla={s}\taltın={altin:?}"));
            }
        }
        for s in altin.difference(&bizim) {
            if ALLOWLIST_REMOVED_ROOTS.contains(&seg_root(s)) {
                allow_fn += 1;
                continue;
            }
            word_has_real_diff = true;
            yn += 1;
            if eksik.len() < 100000 {
                eksik.push(format!("{kelime}\teksik={s}\tbizim={bizim:?}"));
            }
        }
        if !word_has_real_diff {
            ayni += 1;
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
    println!("izinli #428/#430: +{allow_fp} fazla, -{allow_fn} eksik");
    for s in eksik.iter().chain(&fazla) {
        eprintln!("{s}");
    }
}
