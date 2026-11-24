//! Turkish case conversion, circumflex stripping, ASCII folding, and surface helpers.

use std::borrow::Cow;

#[inline]
fn needs_kucult(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        let x = b[i];
        if x < 0x80 {
            if x.is_ascii_uppercase() {
                return true;
            }
            i += 1;
        } else if i + 1 < b.len()
            && matches!(
                (x, b[i + 1]),
                (0xC3, 0xA7 | 0xB6 | 0xBC | 0xA2 | 0xAE | 0xBB)
                    | (0xC4, 0x9F | 0xB1)
                    | (0xC5, 0x9F)
            )
        {
            i += 2;
        } else {
            return true;
        }
    }
    false
}

#[inline(always)]
fn kucult_harf(c: char) -> char {
    match c {
        'a'..='z' | 'ç' | 'ğ' | 'ı' | 'ö' | 'ş' | 'ü' | 'â' | 'î' | 'û' => c,
        'I' => 'ı',
        'İ' => 'i',
        'A'..='Z' => (c as u8 + 32) as char,
        'Ç' => 'ç',
        'Ğ' => 'ğ',
        'Ö' => 'ö',
        'Ş' => 'ş',
        'Ü' => 'ü',
        'Â' => 'â',
        'Î' => 'î',
        'Û' => 'û',
        _ if c.is_ascii() => c,
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

/// Öbek ayırmadan Türkçe küçük harfe çevirir (zaten küçük harfliyse ödünç verir).
#[inline]
pub(crate) fn kucult_cow(s: &str) -> Cow<'_, str> {
    if !needs_kucult(s) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        out.push(kucult_harf(c));
    }
    Cow::Owned(out)
}

/// Türkçe küçük harfe çevirir (I → ı, İ → i); şapkaları korur. Harf sayısı değişmez.
#[inline]
pub fn kucult(s: &str) -> String {
    if !needs_kucult(s) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        out.push(kucult_harf(c));
    }
    out
}

#[inline(always)]
pub fn sapkali_mi(c: char) -> bool {
    matches!(c, 'â' | 'î' | 'û')
}

/// Küçük harfli UTF-8 diliminde şapkalı harf (`â/î/û`) bulunup bulunmadığını bayt düzeyinde sınar.
#[inline]
pub(crate) fn sapkali_var_mi(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0usize;
    while i + 1 < b.len() {
        if b[i] == 0xC3 && matches!(b[i + 1], 0xA2 | 0xAE | 0xBB) {
            return true;
        }
        i += 1;
    }
    false
}

/// Küçük harfli metnin şapkalarını atar (â → a). Harf sayısı değişmez.
#[inline]
pub fn sapkasiz(s: &str) -> String {
    if !sapkali_var_mi(s) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(sapkasiz_harf(c));
    }
    out
}

#[inline(always)]
pub fn sapkasiz_harf(c: char) -> char {
    match c {
        'â' => 'a',
        'î' => 'i',
        'û' => 'u',
        c => c,
    }
}

/// Türkçe veya şapkalı küçük harfi ASCII karşılığına katlar (`ç→c, ğ→g, ı→i, ö→o, ş→s, ü→u`).
#[inline]
pub fn ascii_harf(c: char) -> char {
    match c {
        'ç' => 'c',
        'ğ' => 'g',
        'ı' | 'î' => 'i',
        'ö' => 'o',
        'ş' => 's',
        'ü' | 'û' => 'u',
        'â' => 'a',
        c => c,
    }
}

/// Metni küçük harfe çevirip Türkçe özel ve şapkalı harfleri ASCII karşılıklarına katlar.
pub fn ascii_katla(s: &str) -> String {
    ascii_katla_cow(s).into_owned()
}

/// Öbek ayırmadan ASCII-katlanmış görünüm döndürür (zaten saf küçük ASCII ise ödünç verir).
#[inline]
pub(crate) fn ascii_katla_cow(s: &str) -> Cow<'_, str> {
    if s.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(ascii_harf(kucult_harf(c)));
    }
    Cow::Owned(out)
}

#[inline]
fn needs_esnek_kucult(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        let x = b[i];
        if x < 0x80 {
            if x.is_ascii_uppercase() {
                return true;
            }
            i += 1;
        } else if i + 1 < b.len()
            && matches!(
                (x, b[i + 1]),
                (0xC3, 0xA7 | 0xB6 | 0xBC) | (0xC4, 0x9F | 0xB1) | (0xC5, 0x9F)
            )
        {
            i += 2;
        } else {
            return true;
        }
    }
    false
}

/// Öbek ayırmadan esnek küçük harfe çevirir (zaten uygunsa ödünç verir).
#[inline]
pub(crate) fn esnek_kucult_cow(s: &str) -> Cow<'_, str> {
    if !needs_esnek_kucult(s) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(esnek_kucult(s))
}

/// Esnek çözümleme için girdiyi küçültür: açıkça yazılmış Türkçe harfleri (`ç, ğ, ı, ö, ş, ü`)
/// korur, ancak ASCII büyük `I` harfini belirsiz `i` olarak indirger ve şapkaları atar.
pub fn esnek_kucult(s: &str) -> String {
    if !needs_esnek_kucult(s) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let k = match c {
            'a'..='z' | 'ç' | 'ğ' | 'ı' | 'ö' | 'ş' | 'ü' => c,
            'I' | 'İ' => 'i',
            'A'..='Z' => (c as u8 + 32) as char,
            'Ç' => 'ç',
            'Ğ' => 'ğ',
            'Ö' => 'ö',
            'Ş' => 'ş',
            'Ü' => 'ü',
            'â' | 'Â' => 'a',
            'î' | 'Î' => 'i',
            'û' | 'Û' => 'u',
            _ if c.is_ascii() => c,
            _ => sapkasiz_harf(c.to_lowercase().next().unwrap_or(c)),
        };
        out.push(k);
    }
    out
}

/// `esnek_kucult` çıktısındaki dilimin gerçek Türkçe yüzeyle uyumlu olup olmadığını denetler:
/// ASCII harfler Türkçe karşılıklarıyla eşleşebilir, açıkça yazılmış Türkçe harfler ise birebir tutmalıdır.
#[inline]
pub fn esnek_uyumlu(esnek: &str, gercek: &str) -> bool {
    let mut esnek_harfler = esnek.chars();
    let mut gercek_harfler = gercek.chars();
    loop {
        match (esnek_harfler.next(), gercek_harfler.next()) {
            (None, None) => return true,
            (Some(eh), Some(gh)) if eh == gh || (eh.is_ascii() && eh == ascii_harf(gh)) => {}
            _ => return false,
        }
    }
}

#[inline]
pub(crate) fn turkce_buyut_harf(c: char) -> char {
    match c {
        'i' => 'İ',
        'ı' => 'I',
        'ç' => 'Ç',
        'ğ' => 'Ğ',
        'ö' => 'Ö',
        'ş' => 'Ş',
        'ü' => 'Ü',
        c => c.to_ascii_uppercase(),
    }
}

#[inline]
pub(crate) fn turkce_harf_mi(c: char) -> bool {
    matches!(
        c,
        'ç' | 'Ç'
            | 'ğ'
            | 'Ğ'
            | 'ı'
            | 'İ'
            | 'ö'
            | 'Ö'
            | 'ş'
            | 'Ş'
            | 'ü'
            | 'Ü'
            | 'â'
            | 'Â'
            | 'î'
            | 'Î'
            | 'û'
            | 'Û'
    )
}

#[cfg(any(test, feature = "train-hooks"))]
pub(crate) fn cumle_turkce_harfli(kelimeler: &[&str]) -> bool {
    kelimeler.iter().any(|w| w.chars().any(turkce_harf_mi))
}

#[inline]
pub(crate) fn ascii_katlanabilir_mi(kelime: &str) -> bool {
    kelime.bytes().any(|b| {
        matches!(
            b.to_ascii_lowercase(),
            b'c' | b'g' | b'i' | b'o' | b's' | b'u'
        )
    })
}

#[inline]
pub(crate) fn kesme_mi(c: char) -> bool {
    matches!(c, '\'' | '’')
}

/// Harfler arasındaki `-` karakterlerini kaldırır (`e-postalar` → `epostalar`); kaldırılan tire yoksa `None`.
pub(crate) fn harf_arasi_tiresiz(kelime: &str) -> Option<String> {
    if !kelime.contains('-') {
        return None;
    }
    let harfler: Vec<char> = kelime.chars().collect();
    let mut cikti = String::with_capacity(kelime.len());
    let mut silindi = false;
    for (i, &c) in harfler.iter().enumerate() {
        let harf_arasi = c == '-'
            && i > 0
            && harfler[i - 1].is_alphabetic()
            && harfler.get(i + 1).copied().is_some_and(char::is_alphabetic);
        if harf_arasi {
            silindi = true;
        } else {
            cikti.push(c);
        }
    }
    silindi.then_some(cikti)
}
