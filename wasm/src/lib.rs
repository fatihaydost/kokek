//! Tarayıcı bağlayıcısı. `wasm-bindgen` yerine bağımlılıksız düz C ABI:
//! - Çağıran `ayir` (`kokek_ayir`) ile ayrılan belleğe UTF-8 baytlarını yazar,
//! - Tek kelime için `kokek_cozumle` (`cozumle`), tam metin için `kokek_metin` (`metin`) çağırır,
//! - Dönen işaretçiden itibaren `sonuc_uzunluk` (`kokek_sonuc_uzunluk`) baytlık UTF-8 JSON okur,
//! - Girdi belleğini `birak` (`kokek_birak`) ile geri verir.

use std::fmt::Write as _;
use std::sync::{Mutex, OnceLock};

use kokek::bolutleme::{self, ParcaTuru};
use kokek::{Analiz, Cozumleyici};

static COZUMLEYICI: OnceLock<Cozumleyici> = OnceLock::new();
static SONUC: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn cozumleyici() -> &'static Cozumleyici {
    COZUMLEYICI.get_or_init(Cozumleyici::new)
}

fn girdi_dilimi<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }
}

fn sonuc_yaz(json: String) -> *const u8 {
    let mut s = SONUC.lock().unwrap();
    *s = json.into_bytes();
    s.as_ptr()
}

/// Sözlüğü ve seçim modelini önceden yükler; toplam kök sayısını döner.
#[unsafe(no_mangle)]
pub extern "C" fn hazirla() -> usize {
    let c = cozumleyici();
    let _ = c.cumle(&["ev", "evde"]);
    c.kok_sayisi()
}

/// `hazirla` ile aynı; `kokek_` önekli C ABI adı.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_hazirla() -> usize {
    hazirla()
}

/// Çağıranın UTF-8 girdi yazacağı `n` baytlık bellek alanı ayırır; `birak` ile geri verilir.
#[unsafe(no_mangle)]
pub extern "C" fn ayir(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// `ayir` ile aynı; `kokek_` önekli C ABI adı.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_ayir(n: usize) -> usize {
    ayir(n) as usize
}

/// # Safety
/// `p` ve `n`, daha önce `ayir(n)` tarafından döndürülmüş olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn birak(p: *mut u8, n: usize) {
    if n > 0 && !p.is_null() {
        drop(unsafe { Vec::from_raw_parts(p, 0, n) });
    }
}

/// # Safety
/// `ptr` ve `len`, daha önce `kokek_ayir(len)` / `ayir(len)` ile ayrılmış olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_birak(ptr: usize, len: usize) {
    unsafe { birak(ptr as *mut u8, len) };
}

/// Tek bir kelimenin olası tüm çözümlemelerini JSON dizisi olarak yazar ve işaretçisini döner.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cozumle(p: *const u8, len: usize) -> *const u8 {
    let girdi = girdi_dilimi(p, len);
    let kelime = String::from_utf8_lossy(girdi);
    sonuc_yaz(kelime_json(&cozumleyici().cozumle(&kelime)))
}

/// `cozumle` fonksiyonunun `usize` imzalı C ABI karşılığı (geriye uyumlu).
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_cozumle(ptr: usize, len: usize) -> usize {
    (unsafe { cozumle(ptr as *const u8, len) }) as usize
}

/// Ham metni cümlelere ve parçalara ayırır; her parçanın karakter konumlarını, türünü,
/// bağlamsal seçilmiş çözümlemesini (`secim`) ve tüm `adaylar` listesini JSON olarak yazar.
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_metin(ptr: usize, len: usize) -> usize {
    let girdi = girdi_dilimi(ptr as *const u8, len);
    let metin = String::from_utf8_lossy(girdi);
    sonuc_yaz(metin_cozumle_json(&metin)) as usize
}

/// `kokek_metin` fonksiyonunun ham işaretçi dönen eşdeğeri.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn metin(p: *const u8, len: usize) -> *const u8 {
    (unsafe { kokek_metin(p as usize, len) }) as *const u8
}

/// Son üretilen JSON çıktısının bayt cinsinden uzunluğu.
#[unsafe(no_mangle)]
pub extern "C" fn sonuc_uzunluk() -> usize {
    SONUC.lock().unwrap().len()
}

/// `sonuc_uzunluk` ile aynı; `kokek_` önekli C ABI adı.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_sonuc_uzunluk() -> usize {
    sonuc_uzunluk()
}

/// Artan bayt konumlarını tek geçişte karakter konumuna çeviren hafif imleç (`O(1)` ek bellek).
struct BaytKarakterImleci<'a> {
    metin: &'a str,
    bayt: usize,
    karakter: usize,
}

impl<'a> BaytKarakterImleci<'a> {
    fn yeni(metin: &'a str) -> Self {
        Self {
            metin,
            bayt: 0,
            karakter: 0,
        }
    }

    fn cevir(&mut self, hedef_bayt: usize) -> usize {
        debug_assert!(hedef_bayt >= self.bayt && hedef_bayt <= self.metin.len());
        if hedef_bayt < self.bayt {
            self.bayt = 0;
            self.karakter = 0;
        }
        if hedef_bayt > self.bayt {
            self.karakter += self.metin[self.bayt..hedef_bayt].chars().count();
            self.bayt = hedef_bayt;
        }
        self.karakter
    }
}

fn dilim_bayt_konumu(ust: &str, alt: &str) -> usize {
    let ust_bas = ust.as_ptr() as usize;
    let alt_bas = alt.as_ptr() as usize;
    let fark = alt_bas
        .checked_sub(ust_bas)
        .expect("alt dilim üst metnin içinde olmalı");
    debug_assert!(fark + alt.len() <= ust.len());
    fark
}

fn parca_turu_adi(t: ParcaTuru) -> &'static str {
    match t {
        ParcaTuru::Kelime => "kelime",
        ParcaTuru::Sayi => "sayi",
        ParcaTuru::Noktalama => "noktalama",
        ParcaTuru::Adres => "adres",
    }
}

fn analiz_yaz(s: &mut String, a: &Analiz) {
    s.push_str("{\"bolutleme\":");
    json_kacis(s, &a.bolutleme());
    s.push_str(",\"kok\":");
    json_kacis(s, &a.kok);
    s.push_str(",\"lemma\":");
    json_kacis(s, &a.lemma);
    s.push_str(",\"tur\":");
    json_kacis(s, &format!("{:?}", a.tur));
    s.push_str(",\"ekler\":[");
    for (j, e) in a.ekler.iter().enumerate() {
        if j > 0 {
            s.push(',');
        }
        s.push_str("{\"kimlik\":");
        json_kacis(s, e.kimlik);
        s.push_str(",\"yuzey\":");
        json_kacis(s, &e.yuzey);
        s.push('}');
    }
    s.push_str("]}");
}

fn analiz_dizisi_yaz(s: &mut String, analizler: &[Analiz]) {
    s.push('[');
    for (i, a) in analizler.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        analiz_yaz(s, a);
    }
    s.push(']');
}

fn kelime_json(analizler: &[Analiz]) -> String {
    let mut s = String::new();
    analiz_dizisi_yaz(&mut s, analizler);
    s
}

fn metin_cozumle_json(metin: &str) -> String {
    let c = cozumleyici();
    let cumle_dilimleri = bolutleme::cumleler(metin);
    let mut cumle_imlec = BaytKarakterImleci::yeni(metin);
    let mut parca_imlec = BaytKarakterImleci::yeni(metin);
    let mut s = String::with_capacity(metin.len().saturating_mul(6) + 32);
    s.push_str("{\"cumleler\":[");

    for (ci, cumle) in cumle_dilimleri.into_iter().enumerate() {
        if ci > 0 {
            s.push(',');
        }
        let cumle_bayt = dilim_bayt_konumu(metin, cumle);
        let c_bas = cumle_imlec.cevir(cumle_bayt);
        let c_son = cumle_imlec.cevir(cumle_bayt + cumle.len());

        let parcalar = bolutleme::parcalar(cumle);
        let yuzeyler: Vec<&str> = parcalar.iter().map(|p| p.metin).collect();
        let secimler = c.cumle(&yuzeyler);

        s.push_str("{\"metin\":");
        json_kacis(&mut s, cumle);
        let _ = write!(s, ",\"bas\":{c_bas},\"son\":{c_son},\"parcalar\":[");

        for (pi, (parca, secim)) in parcalar.into_iter().zip(secimler).enumerate() {
            if pi > 0 {
                s.push(',');
            }
            let p_bas = parca_imlec.cevir(cumle_bayt + parca.bas);
            let p_son = parca_imlec.cevir(cumle_bayt + parca.son);
            let cozumlenebilir = matches!(parca.tur, ParcaTuru::Kelime | ParcaTuru::Sayi);
            let adaylar = if cozumlenebilir {
                c.cozumle(parca.metin)
            } else {
                Vec::new()
            };
            let secim = if cozumlenebilir { secim } else { None };

            s.push_str("{\"metin\":");
            json_kacis(&mut s, parca.metin);
            let _ = write!(
                s,
                ",\"bas\":{p_bas},\"son\":{p_son},\"tur\":\"{}\",\"secim\":",
                parca_turu_adi(parca.tur)
            );
            match secim {
                Some(ref a) => analiz_yaz(&mut s, a),
                None => s.push_str("null"),
            }
            s.push_str(",\"adaylar\":");
            analiz_dizisi_yaz(&mut s, &adaylar);
            s.push('}');
        }

        s.push_str("]}");
    }

    s.push_str("]}");
    s
}

/// JSON dize kaçışı: `"`, `\`, `\n`, `\r`, `\t` ve tüm denetim karakterleri (`< 0x20`).
fn json_kacis(s: &mut String, d: &str) {
    s.push('"');
    for c in d.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            '\u{08}' => s.push_str("\\b"),
            '\u{0c}' => s.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(s, "\\u{:04x}", c as u32);
            }
            c => s.push(c),
        }
    }
    s.push('"');
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn json_kacis_ozel_karakterler() {
        let mut s = String::new();
        json_kacis(&mut s, "İğne \"a\\b\"\n\r\t\u{0007}");
        assert_eq!(s, "\"İğne \\\"a\\\\b\\\"\\n\\r\\t\\u0007\"");
    }

    #[test]
    fn kelime_cozumle_json_cikti() {
        let j = kelime_json(&cozumleyici().cozumle("kitaplarımızdan"));
        assert!(
            j.starts_with("[{\"bolutleme\":\"kitap+lar+ımız+dan\""),
            "{j}"
        );
    }

    #[test]
    fn metin_json_cumle_parca_ve_secim() {
        let girdi =
            "Doğadan ilham alan bakanlık, 1923'te kuruldu.\n\"İğne\" https://ornek.tr adresinde.";
        let b = girdi.as_bytes();
        let p = ayir(b.len());
        unsafe {
            std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
            let cikti_ptr = kokek_metin(p as usize, b.len()) as *const u8;
            let uz = sonuc_uzunluk();
            let j = std::str::from_utf8(std::slice::from_raw_parts(cikti_ptr, uz)).unwrap();
            assert!(j.starts_with("{\"cumleler\":["));
            assert!(j.contains("\"metin\":\"Doğadan\",\"bas\":0,\"son\":7,\"tur\":\"kelime\""));
            assert!(j.contains("\"metin\":\"1923'te\""));
            assert!(j.contains("\"tur\":\"sayi\""));
            assert!(j.contains("\"kok\":\"1923\""));
            assert!(j.contains("\"tur\":\"adres\""));
            assert!(j.contains("\"tur\":\"noktalama\""));
            assert!(j.contains("\\\"İğne\\\""));
            birak(p, b.len());
        }
    }

    #[test]
    fn bos_girdi_guvenli() {
        unsafe {
            let p = kokek_metin(0, 0) as *const u8;
            let j = std::str::from_utf8(std::slice::from_raw_parts(p, sonuc_uzunluk())).unwrap();
            assert_eq!(j, "{\"cumleler\":[]}");

            let p2 = kokek_cozumle(0, 0) as *const u8;
            let j2 = std::str::from_utf8(std::slice::from_raw_parts(p2, sonuc_uzunluk())).unwrap();
            assert_eq!(j2, "[]");
        }
    }
}
