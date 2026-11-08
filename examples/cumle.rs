//! Cümleyi çözümleyip her kelime için seçilen okumayı yazar: `cargo run --example cumle -- "metin"`
fn main() {
    let c = kokek::Cozumleyici::new();
    let metin = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let kelimeler: Vec<&str> = metin.split_whitespace().collect();
    for (w, a) in kelimeler.iter().zip(c.cumle(&kelimeler)) {
        match a {
            Some(a) => println!("{w}\t{}\t{:?}", a.bolutleme(), a.tur),
            None => println!("{w}\t?"),
        }
    }
}
