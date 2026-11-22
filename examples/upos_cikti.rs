//! `upos_cikti dosya`: satır başına boşlukla ayrılmış tokenlar → satır başına UPOS (kiyas/upos_olc.py).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = std::fs::read_to_string(&a[1]).unwrap();
    let c = kokek::Analyzer::new();
    let t = std::time::Instant::now();
    let mut n = 0;
    for s in m.lines() {
        let k: Vec<&str> = s.split(' ').collect();
        n += k.len();
        let tags: Vec<&str> = c
            .disambiguate_upos(&k)
            .into_iter()
            .map(kokek::UposTag::as_str)
            .collect();
        println!("{}", tags.join(" "));
    }
    eprintln!("sure_s={:.3} kelime={n}", t.elapsed().as_secs_f64());
}
