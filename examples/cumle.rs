//! Cümleyi çözümleyip her kelime için seçilen okumayı yazar: `cargo run --example cumle -- "metin"`
fn main() {
    let c = kokek::Analyzer::new();
    let metin = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let kelimeler: Vec<&str> = metin.split_whitespace().collect();
    for (w, a) in kelimeler.iter().zip(c.disambiguate(&kelimeler)) {
        match a {
            Some(a) => println!("{w}\t{}\t{:?}", a.segmentation(), a.pos),
            None => println!("{w}\t?"),
        }
    }
}
