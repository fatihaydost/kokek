//! Bölütleyici ölçümü için: `bolut tok|cumle dosya`. tok: satır başına kelimeler (sekmeyle); cumle:
//! dosyanın bütünü tek metin, satır başına bir cümle.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 || (a[1] != "tok" && a[1] != "cumle") {
        eprintln!("Kullanım: {} <tok|cumle> <dosya>", a[0]);
        std::process::exit(2);
    }
    let m = match std::fs::read_to_string(&a[2]) {
        Ok(icerik) => icerik,
        Err(hata) => {
            eprintln!("Dosya okunamadı ({}): {hata}", a[2]);
            std::process::exit(1);
        }
    };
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
