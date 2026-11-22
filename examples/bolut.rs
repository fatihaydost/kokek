//! Bölütleyici ölçümü için: `bolut tok|cumle dosya`. tok: satır başına kelimeler (sekmeyle); cumle:
//! dosyanın bütünü tek metin, satır başına bir cümle.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = std::fs::read_to_string(&a[2]).unwrap();
    if a[1] == "tok" {
        for s in m.lines() {
            let t: Vec<&str> = kokek::tokenize(s).iter().map(|p| p.text).collect();
            println!("{}", t.join("\t"));
        }
    } else {
        for c in kokek::sentences(&m) {
            println!("{}", c.replace('\n', " "));
        }
    }
}
