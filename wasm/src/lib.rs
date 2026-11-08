//! Tarayıcı bağlayıcısı. wasm-bindgen yerine düz C ABI: JS girdiyi `ayir` ile ayrılan
//! belleğe UTF-8 yazar, `cozumle` sonucu JSON olarak yazar ve işaretçisini döner,
//! uzunluk `sonuc_uzunluk` ile okunur.

use std::sync::{Mutex, OnceLock};

use kokek::{Analiz, Cozumleyici};

static COZUMLEYICI: OnceLock<Cozumleyici> = OnceLock::new();
static SONUC: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn cozumleyici() -> &'static Cozumleyici {
    COZUMLEYICI.get_or_init(Cozumleyici::new)
}

/// Sözlüğü önceden yükler; kök sayısını döner.
#[unsafe(no_mangle)]
pub extern "C" fn hazirla() -> usize {
    cozumleyici().kok_sayisi()
}

/// JS'in girdi yazacağı `n` baytlık alan. `birak` ile geri verilir.
#[unsafe(no_mangle)]
pub extern "C" fn ayir(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// `p` ve `n`, `ayir(n)` dönüşüyle aynı olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn birak(p: *mut u8, n: usize) {
    drop(unsafe { Vec::from_raw_parts(p, 0, n) });
}

/// # Safety
/// `p..p+n` geçerli bayt olmalı (`ayir` ile ayrılıp yazılmış).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cozumle(p: *const u8, n: usize) -> *const u8 {
    let girdi = unsafe { std::slice::from_raw_parts(p, n) };
    let kelime = String::from_utf8_lossy(girdi);
    let json = json(&cozumleyici().cozumle(&kelime));
    let mut s = SONUC.lock().unwrap();
    *s = json.into_bytes();
    s.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn sonuc_uzunluk() -> usize {
    SONUC.lock().unwrap().len()
}

fn json(analizler: &[Analiz]) -> String {
    let mut s = String::from("[");
    for (i, a) in analizler.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"bolutleme\":");
        dize(&mut s, &a.bolutleme());
        s.push_str(",\"kok\":");
        dize(&mut s, &a.kok);
        s.push_str(",\"lemma\":");
        dize(&mut s, &a.lemma);
        s.push_str(",\"tur\":");
        dize(&mut s, &format!("{:?}", a.tur));
        s.push_str(",\"ekler\":[");
        for (j, e) in a.ekler.iter().enumerate() {
            if j > 0 {
                s.push(',');
            }
            s.push_str("{\"kimlik\":");
            dize(&mut s, e.kimlik);
            s.push_str(",\"yuzey\":");
            dize(&mut s, &e.yuzey);
            s.push('}');
        }
        s.push_str("]}");
    }
    s.push(']');
    s
}

/// JSON dize kaçışı; yüzeyler girdiden geldiği için tırnak ve denetim karakteri olabilir.
fn dize(s: &mut String, d: &str) {
    s.push('"');
    for c in d.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            c if (c as u32) < 0x20 => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn json_cikti() {
        let j = json(&cozumleyici().cozumle("kitaplarımızdan"));
        assert!(
            j.starts_with("[{\"bolutleme\":\"kitap+lar+ımız+dan\""),
            "{j}"
        );
        let mut s = String::new();
        dize(&mut s, "a\"b\\\n");
        assert_eq!(s, "\"a\\\"b\\\\\\u000a\"");
    }
}
