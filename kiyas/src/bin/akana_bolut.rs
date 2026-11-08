//! akana bölütleyicisi: `akana_bolut tok|cumle dosya` (examples/bolut.rs ile aynı çıktı).
use akana_core::{SentenceSegmenter, TurkishTokenizer};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = std::fs::read_to_string(&a[2]).unwrap();
    if a[1] == "tok" {
        for s in m.lines() {
            println!("{}", TurkishTokenizer::tokenize_words(s).join("\t"));
        }
    } else {
        for c in SentenceSegmenter::segment(&m) {
            println!("{}", c.text.replace('\n', " "));
        }
    }
}
