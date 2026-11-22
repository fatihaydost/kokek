//! Tarayıcı bağlayıcısı. `wasm-bindgen` yerine bağımlılıksız düz C ABI:
//! - Çağıran `ayir` (`kokek_ayir`) ile ayrılan belleğe UTF-8 baytlarını yazar,
//! - Tek kelime adayları için `kokek_cozumle` / `kokek_cozumle_ascii`, tek terim arama kökü için
//!   `kokek_kok` / `kokek_kok_esnek`, tam metin için `kokek_metin` / `kokek_metin_esnek`, özel
//!   sözlük için `kokek_sozluk_ekle` çağırır,
//! - Dönen işaretçiden itibaren `sonuc_uzunluk` (`kokek_sonuc_uzunluk`) baytlık UTF-8 çıktıyı okur,
//! - Girdi belleğini `birak` (`kokek_birak`) ile geri verir.

use std::fmt::Write as _;
use std::sync::{Mutex, OnceLock};

use kokek::tr::{
    Analiz, AnalizTrExt, Cozumleyici, CozumleyiciTrExt, ParcaTuru, bolutleme, yedek_arama_kokleri,
    yedek_arama_koku,
};
use kokek::{Pos, PronounKind};

static COZUMLEYICI: OnceLock<Mutex<Cozumleyici>> = OnceLock::new();
static SONUC: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn cozumleyici() -> &'static Mutex<Cozumleyici> {
    COZUMLEYICI.get_or_init(|| Mutex::new(Cozumleyici::new()))
}

fn girdi_dilimi<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }
}

fn sonuc_yaz(cikti: String) -> *const u8 {
    let mut s = SONUC.lock().unwrap();
    *s = cikti.into_bytes();
    s.as_ptr()
}

/// Sözlüğü ve seçim modelini önceden yükler; toplam kök sayısını döner.
#[unsafe(no_mangle)]
pub extern "C" fn hazirla() -> usize {
    let c = cozumleyici().lock().unwrap();
    let _ = c.cumle(&["ev", "evde"]);
    c.kok_sayisi()
}

/// `hazirla` ile aynı; `kokek_` önekli C ABI adı.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_hazirla() -> usize {
    hazirla()
}

/// Yüklü sözlükteki toplam kök sayısını döner.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_kok_sayisi() -> usize {
    cozumleyici().lock().unwrap().kok_sayisi()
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

/// Zemberek `.dict` biçimindeki kullanıcı sözlüğü satırlarını ekler; yeni eklenen kök sayısını döner.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sozluk_ekle(p: *const u8, len: usize) -> usize {
    let girdi = girdi_dilimi(p, len);
    let satirlar = String::from_utf8_lossy(girdi);
    cozumleyici().lock().unwrap().sozluk_ekle(&satirlar)
}

/// `sozluk_ekle` fonksiyonunun `usize` imzalı C ABI karşılığı.
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_sozluk_ekle(ptr: usize, len: usize) -> usize {
    unsafe { sozluk_ekle(ptr as *const u8, len) }
}

/// Kullanıcı sözlüğü eklemelerini temizleyip varsayılan sözlüğe döner; kök sayısını verir.
#[unsafe(no_mangle)]
pub extern "C" fn sozluk_sifirla() -> usize {
    let mut c = cozumleyici().lock().unwrap();
    c.sozluk_sifirla();
    c.kok_sayisi()
}

/// `sozluk_sifirla` ile aynı; `kokek_` önekli C ABI adı.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_sozluk_sifirla() -> usize {
    sozluk_sifirla()
}

/// Tek bir kelimenin olası tüm çözümlemelerini JSON dizisi olarak yazar ve işaretçisini döner.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cozumle(p: *const u8, len: usize) -> *const u8 {
    let girdi = girdi_dilimi(p, len);
    let kelime = String::from_utf8_lossy(girdi);
    let json = {
        let c = cozumleyici().lock().unwrap();
        kelime_json(&c.cozumle(&kelime))
    };
    sonuc_yaz(json)
}

/// `cozumle` fonksiyonunun `usize` imzalı C ABI karşılığı (geriye uyumlu).
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_cozumle(ptr: usize, len: usize) -> usize {
    (unsafe { cozumle(ptr as *const u8, len) }) as usize
}

/// Türkçe harflerin ASCII karşılıklarıyla yazıldığı tek bir kelimenin olası tüm çözümlemelerini
/// JSON dizisi olarak yazar ve işaretçisini döner.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cozumle_ascii(p: *const u8, len: usize) -> *const u8 {
    let girdi = girdi_dilimi(p, len);
    let kelime = String::from_utf8_lossy(girdi);
    let json = {
        let c = cozumleyici().lock().unwrap();
        kelime_json(&c.cozumle_ascii(&kelime))
    };
    sonuc_yaz(json)
}

/// `cozumle_ascii` fonksiyonunun `usize` imzalı C ABI karşılığı.
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_cozumle_ascii(ptr: usize, len: usize) -> usize {
    (unsafe { cozumle_ascii(ptr as *const u8, len) }) as usize
}

fn tek_terim_sec(girdi_metin: &str, esnek: bool, govde_kipi: bool) -> String {
    let Some(parca) = bolutleme::parcalar(girdi_metin)
        .into_iter()
        .find(|p| matches!(p.kind, ParcaTuru::Word | ParcaTuru::Number))
    else {
        return String::new();
    };
    let c = cozumleyici().lock().unwrap();
    match (govde_kipi, esnek) {
        (false, false) => c.kok(parca.text),
        (false, true) => c.kok_esnek(parca.text),
        (true, false) => c.govde(parca.text),
        (true, true) => c.govde_esnek(parca.text),
    }
}

/// Tek bir kelimenin arama kökünü JSON tırnağı olmadan ham UTF-8 baytları olarak `SONUC`
/// tamponuna yazar ve işaretçisini döner. Kelime veya sayı parçası yoksa boş bayt (`uzunluk = 0`) yazar.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kok(p: *const u8, len: usize) -> *const u8 {
    let girdi = girdi_dilimi(p, len);
    let kelime = String::from_utf8_lossy(girdi);
    sonuc_yaz(tek_terim_sec(&kelime, false, false))
}

/// `kok` fonksiyonunun `usize` imzalı C ABI karşılığı.
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_kok(ptr: usize, len: usize) -> usize {
    (unsafe { kok(ptr as *const u8, len) }) as usize
}

/// Tek bir kelimenin klavye / ASCII hoşgörülü (`cumle_esnek`) arama kökünü ham UTF-8 baytları
/// olarak `SONUC` tamponuna yazar ve işaretçisini döner. Kelime veya sayı parçası yoksa boş bayt yazar.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kok_esnek(p: *const u8, len: usize) -> *const u8 {
    let girdi = girdi_dilimi(p, len);
    let kelime = String::from_utf8_lossy(girdi);
    sonuc_yaz(tek_terim_sec(&kelime, true, false))
}

/// `kok_esnek` fonksiyonunun `usize` imzalı C ABI karşılığı.
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_kok_esnek(ptr: usize, len: usize) -> usize {
    (unsafe { kok_esnek(ptr as *const u8, len) }) as usize
}

/// Tek bir kelimenin yapım-koruyan arama gövdesini (`govde`) ham UTF-8 baytları olarak `SONUC`
/// tamponuna yazar ve işaretçisini döner. Kelime veya sayı parçası yoksa boş bayt (`uzunluk = 0`) yazar.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn govde(p: *const u8, len: usize) -> *const u8 {
    let girdi = girdi_dilimi(p, len);
    let kelime = String::from_utf8_lossy(girdi);
    sonuc_yaz(tek_terim_sec(&kelime, false, true))
}

/// `govde` fonksiyonunun `usize` imzalı C ABI karşılığı.
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_govde(ptr: usize, len: usize) -> usize {
    (unsafe { govde(ptr as *const u8, len) }) as usize
}

/// Tek bir kelimenin ASCII hoşgörülü yapım-koruyan arama gövdesini ham UTF-8 baytları olarak yazar.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn govde_esnek(p: *const u8, len: usize) -> *const u8 {
    let girdi = girdi_dilimi(p, len);
    let kelime = String::from_utf8_lossy(girdi);
    sonuc_yaz(tek_terim_sec(&kelime, true, true))
}

/// `govde_esnek` fonksiyonunun `usize` imzalı C ABI karşılığı.
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_govde_esnek(ptr: usize, len: usize) -> usize {
    (unsafe { govde_esnek(ptr as *const u8, len) }) as usize
}

/// Ham metni tek geçişte cümlelere ve parçalara ayırır; her parçanın karakter konumlarını, türünü,
/// bağlamsal seçilmiş çözümlemesini (`secim`), tüm `adaylar` listesini ve sözlük dışı kelimeler
/// için yedek arama köklerini (`yedek_kok`, `yedek_kokler`) JSON olarak yazar.
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_metin(ptr: usize, len: usize) -> usize {
    let girdi = girdi_dilimi(ptr as *const u8, len);
    let metin = String::from_utf8_lossy(girdi);
    sonuc_yaz(metin_cozumle_json(&metin, false)) as usize
}

/// `kokek_metin` fonksiyonunun ham işaretçi dönen eşdeğeri.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn metin(p: *const u8, len: usize) -> *const u8 {
    (unsafe { kokek_metin(p as usize, len) }) as *const u8
}

/// Ham metni klavye / ASCII hoşgörülü (`cumle_esnek`) kipte cümlelere ve parçalara ayırıp JSON yazar.
///
/// # Safety
/// `len > 0` iken `ptr..ptr+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_metin_esnek(ptr: usize, len: usize) -> usize {
    let girdi = girdi_dilimi(ptr as *const u8, len);
    let metin = String::from_utf8_lossy(girdi);
    sonuc_yaz(metin_cozumle_json(&metin, true)) as usize
}

/// `kokek_metin_esnek` fonksiyonunun ham işaretçi dönen eşdeğeri.
///
/// # Safety
/// `len > 0` iken `p..p+len` geçerli okunabilir bellek olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn metin_esnek(p: *const u8, len: usize) -> *const u8 {
    (unsafe { kokek_metin_esnek(p as usize, len) }) as *const u8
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

fn parca_turu_adi(t: ParcaTuru) -> &'static str {
    t.as_tr_str()
}

fn legacy_tur_debug(p: Pos) -> &'static str {
    match p {
        Pos::Noun => "Isim",
        Pos::ProperNoun => "OzelIsim",
        Pos::Abbreviation => "Kisaltma",
        Pos::Pronoun(PronounKind::Personal) => "Zamir(Kisi)",
        Pos::Pronoun(PronounKind::Demonstrative) => "Zamir(Isaret)",
        Pos::Pronoun(PronounKind::Quantifier) => "Zamir(Miktar)",
        Pos::Pronoun(PronounKind::Question) => "Zamir(Soru)",
        Pos::Pronoun(PronounKind::Reflexive) => "Zamir(Donus)",
        Pos::Pronoun(PronounKind::Other) => "Zamir(Diger)",
        Pos::Verb => "Fiil",
        Pos::Adjective => "Sifat",
        Pos::Numeral => "Sayi",
        Pos::Adverb => "Zarf",
        Pos::Postposition => "Edat",
        Pos::Question => "Soru",
        Pos::Conjunction => "Baglac",
        Pos::Interjection => "Unlem",
        Pos::Determiner => "Belirleyici",
        Pos::Duplicator => "Ikileme",
    }
}

fn analiz_yaz(s: &mut String, a: &Analiz) {
    s.push_str("{\"bolutleme\":");
    json_kacis(s, &a.bolutleme());
    s.push_str(",\"kok\":");
    json_kacis(s, &a.root);
    s.push_str(",\"lemma\":");
    json_kacis(s, &a.dictionary_form);
    s.push_str(",\"tur\":");
    json_kacis(s, legacy_tur_debug(a.pos));
    s.push_str(",\"son_tur\":");
    json_kacis(s, legacy_tur_debug(a.derived_pos()));
    s.push_str(",\"govde\":");
    json_kacis(s, &a.govde());
    s.push_str(",\"ekler\":[");
    for (j, e) in a.morphemes.iter().enumerate() {
        if j > 0 {
            s.push(',');
        }
        s.push_str("{\"kimlik\":");
        json_kacis(s, e.id.as_str());
        s.push_str(",\"yuzey\":");
        json_kacis(s, &e.surface);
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

type KonumluParca<'a> = (
    bolutleme::Parca<'a>,
    usize,
    usize,
    Option<usize>,
    Vec<Analiz>,
);

fn metin_cozumle_json(metin: &str, esnek: bool) -> String {
    let c = cozumleyici().lock().unwrap();
    let cumle_listesi = bolutleme::cumle_parcalari(metin);
    let mut imlec = BaytKarakterImleci::yeni(metin);
    let mut s = String::with_capacity(metin.len().saturating_mul(6) + 32);
    s.push_str("{\"cumleler\":[");

    for (ci, (cumle, parcalar)) in cumle_listesi.into_iter().enumerate() {
        if ci > 0 {
            s.push(',');
        }
        let yuzeyler: Vec<&str> = parcalar.iter().map(|p| p.text).collect();
        let detaylar = c.cumle_detay(&yuzeyler, esnek);

        let konumlu: Vec<KonumluParca<'_>> = parcalar
            .into_iter()
            .zip(detaylar)
            .map(|(p, (secilen, adaylar))| {
                let p_bas = imlec.cevir(p.start);
                let p_son = imlec.cevir(p.end);
                (p, p_bas, p_son, secilen, adaylar)
            })
            .collect();
        let c_bas = konumlu.first().map_or(0, |x| x.1);
        let c_son = konumlu.last().map_or(0, |x| x.2);

        s.push_str("{\"metin\":");
        json_kacis(&mut s, cumle);
        let _ = write!(s, ",\"bas\":{c_bas},\"son\":{c_son},\"parcalar\":[");

        for (pi, (parca, p_bas, p_son, secilen, mut adaylar)) in konumlu.into_iter().enumerate() {
            if pi > 0 {
                s.push(',');
            }
            let cozumlenebilir = matches!(parca.kind, ParcaTuru::Word | ParcaTuru::Number);
            if !cozumlenebilir {
                adaylar.clear();
            }
            let secim = if cozumlenebilir {
                secilen.and_then(|idx| adaylar.get(idx))
            } else {
                None
            };

            s.push_str("{\"metin\":");
            json_kacis(&mut s, parca.text);
            let _ = write!(
                s,
                ",\"bas\":{p_bas},\"son\":{p_son},\"tur\":\"{}\",\"secim\":",
                parca_turu_adi(parca.kind)
            );
            match secim {
                Some(a) => analiz_yaz(&mut s, a),
                None => s.push_str("null"),
            }
            s.push_str(",\"adaylar\":");
            analiz_dizisi_yaz(&mut s, &adaylar);
            if cozumlenebilir && adaylar.is_empty() {
                s.push_str(",\"yedek_kok\":");
                json_kacis(&mut s, &yedek_arama_koku(parca.text));
                s.push_str(",\"yedek_kokler\":[");
                for (yi, yk) in yedek_arama_kokleri(parca.text).iter().enumerate() {
                    if yi > 0 {
                        s.push(',');
                    }
                    json_kacis(&mut s, yk);
                }
                s.push(']');
            } else {
                s.push_str(",\"yedek_kok\":null,\"yedek_kokler\":[]");
            }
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

    static TEST_KILIDI: Mutex<()> = Mutex::new(());

    #[test]
    fn json_kacis_ozel_karakterler() {
        let mut s = String::new();
        json_kacis(&mut s, "İğne \"a\\b\"\n\r\t\u{0007}");
        assert_eq!(s, "\"İğne \\\"a\\\\b\\\"\\n\\r\\t\\u0007\"");
    }

    #[test]
    fn kelime_cozumle_ve_son_tur_json_cikti() {
        let _kilit = TEST_KILIDI.lock().unwrap();
        let c = cozumleyici().lock().unwrap();
        let j = kelime_json(&c.cozumle("kitaplarımızdan"));
        assert!(
            j.starts_with("[{\"bolutleme\":\"kitap+lar+ımız+dan\""),
            "{j}"
        );
        assert!(j.contains("\"son_tur\":\"Isim\""), "{j}");

        let j_onemli = kelime_json(&c.cozumle("önemli"));
        assert!(
            j_onemli.contains(
                "\"kok\":\"önem\",\"lemma\":\"önem\",\"tur\":\"Isim\",\"son_tur\":\"Sifat\""
            ),
            "{j_onemli}"
        );
    }

    #[test]
    fn metin_json_cumle_parca_ve_secim() {
        let _kilit = TEST_KILIDI.lock().unwrap();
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
    fn ascii_cozumle_ve_esnek_metin_json() {
        let _kilit = TEST_KILIDI.lock().unwrap();
        let k = "gonlumuzden";
        let kb = k.as_bytes();
        let kp = ayir(kb.len());
        unsafe {
            std::ptr::copy_nonoverlapping(kb.as_ptr(), kp, kb.len());
            let ptr = kokek_cozumle_ascii(kp as usize, kb.len()) as *const u8;
            let j = std::str::from_utf8(std::slice::from_raw_parts(ptr, sonuc_uzunluk())).unwrap();
            assert!(j.contains("\"bolutleme\":\"gönül+ümüz+den\""), "{j}");
            birak(kp, kb.len());
        }

        let metin = "Ogrencilerimiz sirketin e-postasina kisa yanit yazdi, kitabini isikta okudu.";
        let mb = metin.as_bytes();
        let mp = ayir(mb.len());
        unsafe {
            std::ptr::copy_nonoverlapping(mb.as_ptr(), mp, mb.len());
            let ptr = kokek_metin_esnek(mp as usize, mb.len()) as *const u8;
            let j = std::str::from_utf8(std::slice::from_raw_parts(ptr, sonuc_uzunluk())).unwrap();
            for beklenen in [
                "\"kok\":\"öğrenci\"",
                "\"kok\":\"şirket\"",
                "\"kok\":\"eposta\"",
                "\"kok\":\"kısa\"",
                "\"kok\":\"yanıt\"",
                "\"kok\":\"kitap\"",
                "\"kok\":\"ışık\"",
            ] {
                assert!(j.contains(beklenen), "eksik {beklenen}: {j}");
            }
            birak(mp, mb.len());
        }
    }

    #[test]
    fn ozel_sozluk_ekle_ve_sifirla() {
        let _kilit = TEST_KILIDI.lock().unwrap();
        let baslangic = kokek_sozluk_sifirla();
        let satirlar = "Trendyol [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]\nfintek\n";
        let sb = satirlar.as_bytes();
        let sp = ayir(sb.len());
        unsafe {
            std::ptr::copy_nonoverlapping(sb.as_ptr(), sp, sb.len());
            let eklenen = kokek_sozluk_ekle(sp as usize, sb.len());
            assert_eq!(eklenen, 3);
            assert_eq!(kokek_kok_sayisi(), baslangic + 3);
            birak(sp, sb.len());

            let k = "Labra";
            let kp = ayir(k.len());
            std::ptr::copy_nonoverlapping(k.as_ptr(), kp, k.len());
            let ptr = kokek_cozumle(kp as usize, k.len()) as *const u8;
            let j = std::str::from_utf8(std::slice::from_raw_parts(ptr, sonuc_uzunluk())).unwrap();
            assert!(j.contains("\"kok\":\"labra\""), "{j}");
            birak(kp, k.len());
        }
        assert_eq!(kokek_sozluk_sifirla(), baslangic);
    }

    #[test]
    fn bos_girdi_guvenli() {
        let _kilit = TEST_KILIDI.lock().unwrap();
        unsafe {
            let p = kokek_metin(0, 0) as *const u8;
            let j = std::str::from_utf8(std::slice::from_raw_parts(p, sonuc_uzunluk())).unwrap();
            assert_eq!(j, "{\"cumleler\":[]}");

            let pe = kokek_metin_esnek(0, 0) as *const u8;
            let je = std::str::from_utf8(std::slice::from_raw_parts(pe, sonuc_uzunluk())).unwrap();
            assert_eq!(je, "{\"cumleler\":[]}");

            let p2 = kokek_cozumle(0, 0) as *const u8;
            let j2 = std::str::from_utf8(std::slice::from_raw_parts(p2, sonuc_uzunluk())).unwrap();
            assert_eq!(j2, "[]");

            let p3 = kokek_cozumle_ascii(0, 0) as *const u8;
            let j3 = std::str::from_utf8(std::slice::from_raw_parts(p3, sonuc_uzunluk())).unwrap();
            assert_eq!(j3, "[]");
        }
    }

    #[test]
    fn yedek_kok_ve_esnek_yuzey_onarimi_json() {
        let _kilit = TEST_KILIDI.lock().unwrap();
        let _ = kokek_sozluk_sifirla();

        let girdi = "Dockerdan podcastleri Toggun okudu.";
        let gb = girdi.as_bytes();
        let gp = ayir(gb.len());
        unsafe {
            std::ptr::copy_nonoverlapping(gb.as_ptr(), gp, gb.len());
            let ptr = kokek_metin(gp as usize, gb.len()) as *const u8;
            let j = std::str::from_utf8(std::slice::from_raw_parts(ptr, sonuc_uzunluk())).unwrap();
            assert!(
                j.contains(
                    "\"metin\":\"Dockerdan\",\"bas\":0,\"son\":9,\"tur\":\"kelime\",\"secim\":null,\"adaylar\":[],\"yedek_kok\":\"docker\",\"yedek_kokler\":[\"dockerdan\",\"docker\"]"
                ),
                "{j}"
            );
            assert!(
                j.contains(
                    "\"metin\":\"podcastleri\",\"bas\":10,\"son\":21,\"tur\":\"kelime\",\"secim\":null,\"adaylar\":[],\"yedek_kok\":\"podcast\",\"yedek_kokler\":[\"podcastleri\",\"podcast\"]"
                ),
                "{j}"
            );
            assert!(
                j.contains(
                    "\"metin\":\"Toggun\",\"bas\":22,\"son\":28,\"tur\":\"kelime\",\"secim\":null,\"adaylar\":[],\"yedek_kok\":\"toggun\",\"yedek_kokler\":[\"toggun\",\"togg\"]"
                ),
                "{j}"
            );
            assert!(
                j.contains("\"metin\":\"okudu\"")
                    && j.contains("\"yedek_kok\":null,\"yedek_kokler\":[]"),
                "{j}"
            );
            birak(gp, gb.len());
        }

        let esnek_girdi = "yeni gozluk aldi.";
        let eb = esnek_girdi.as_bytes();
        let ep = ayir(eb.len());
        unsafe {
            std::ptr::copy_nonoverlapping(eb.as_ptr(), ep, eb.len());
            let ptr = kokek_metin_esnek(ep as usize, eb.len()) as *const u8;
            let j = std::str::from_utf8(std::slice::from_raw_parts(ptr, sonuc_uzunluk())).unwrap();
            assert!(
                j.contains("\"metin\":\"gozluk\"")
                    && j.contains("\"secim\":{\"bolutleme\":\"gözlük\""),
                "{j}"
            );
            birak(ep, eb.len());
        }
    }

    #[test]
    fn tek_terim_ham_utf8_kok_ve_kok_esnek() {
        let _kilit = TEST_KILIDI.lock().unwrap();
        let _ = kokek_sozluk_sifirla();

        fn cagir(girdi: &str, esnek: bool) -> String {
            let b = girdi.as_bytes();
            let p = ayir(b.len());
            unsafe {
                if !b.is_empty() {
                    std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
                }
                let cikti_ptr = if esnek {
                    kokek_kok_esnek(p as usize, b.len()) as *const u8
                } else {
                    kokek_kok(p as usize, b.len()) as *const u8
                };
                let uz = sonuc_uzunluk();
                let metin = std::str::from_utf8(std::slice::from_raw_parts(cikti_ptr, uz))
                    .unwrap()
                    .to_string();
                birak(p, b.len());
                metin
            }
        }

        assert_eq!(cagir("kitaplarımızdan", false), "kitap");
        assert_eq!(cagir("Dockerdan", false), "docker");
        assert_eq!(cagir("claude", false), "claude");
        assert_eq!(cagir("1923'te", false), "1923");
        assert_eq!(cagir("isiktan", true), "ışık");
        assert_eq!(cagir("gonlumuzden", true), "gönül");
        assert_eq!(cagir("...", false), "");
        assert_eq!(cagir("...", true), "");
        assert_eq!(cagir("", false), "");
        assert_eq!(cagir("", true), "");
        assert_eq!(cagir("   ", false), "");
        assert_eq!(cagir("https://ornek.tr", false), "");
        assert_eq!(cagir("iletisim@ornek.tr", true), "");

        unsafe {
            let _ = kok(std::ptr::null(), 0);
            assert_eq!(sonuc_uzunluk(), 0);
            let _ = kok_esnek(std::ptr::null(), 0);
            assert_eq!(sonuc_uzunluk(), 0);
            let _ = govde(std::ptr::null(), 0);
            assert_eq!(sonuc_uzunluk(), 0);
            let _ = govde_esnek(std::ptr::null(), 0);
            assert_eq!(sonuc_uzunluk(), 0);
        }

        fn cagir_govde(girdi: &str, esnek: bool) -> String {
            let b = girdi.as_bytes();
            let p = ayir(b.len());
            unsafe {
                if !b.is_empty() {
                    std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
                }
                let cikti_ptr = if esnek {
                    kokek_govde_esnek(p as usize, b.len()) as *const u8
                } else {
                    kokek_govde(p as usize, b.len()) as *const u8
                };
                let uz = sonuc_uzunluk();
                let metin = std::str::from_utf8(std::slice::from_raw_parts(cikti_ptr, uz))
                    .unwrap()
                    .to_string();
                birak(p, b.len());
                metin
            }
        }

        assert_eq!(cagir_govde("başkanlıktan", false), "başkanlık");
        assert_eq!(cagir_govde("kulaklığım", false), "kulaklık");
        assert_eq!(cagir_govde("okuyucular", false), "okuyucu");
        assert_eq!(cagir_govde("önemlidir", false), "önemli");
        assert_eq!(cagir_govde("temizleşti", false), "temizleş");
        assert_eq!(cagir_govde("kitaplarımızdan", false), "kitap");
        assert_eq!(cagir_govde("baskanligin", true), "başkanlık");
        assert_eq!(cagir_govde("gozlugum", true), "gözlük");
        assert_eq!(cagir_govde("Turkiye'den", true), "türkiye");
        assert_eq!(cagir_govde("...", false), "");
    }
}
