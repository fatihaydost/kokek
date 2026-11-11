//! Ses bilgisi: ünlü uyumu, ünsüz benzeşmesi, ek kalıplarının yüzeye dökülmesi.

pub fn unlu_mu(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'ı' | 'i' | 'o' | 'ö' | 'u' | 'ü')
}

fn kalin_mi(c: char) -> bool {
    matches!(c, 'a' | 'ı' | 'o' | 'u')
}

fn yuvarlak_mi(c: char) -> bool {
    matches!(c, 'o' | 'ö' | 'u' | 'ü')
}

/// Sert ünsüzler (fıstıkçı şahap): `D` ve `C` bunlardan sonra t / ç olur.
pub fn sert_mi(c: char) -> bool {
    matches!(c, 'ç' | 'f' | 'h' | 'k' | 'p' | 's' | 'ş' | 't')
}

/// Rakamlı yazımın son okunan sözcüğü (1923 → üç, 100 → yüz, 5. → beşinci); Zemberek'in tanıdığı
/// biçimlerden değilse `None`: tam sayı, sıra sayısı, 3,5 · 1.5, 1-2, 1/2, %50, 10:30, 12.05.2020.
pub fn sayi_okunusu(s: &str) -> Option<String> {
    let g = s.strip_prefix(['+', '-']).unwrap_or(s);
    let tum = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let (g, sira) = match g.strip_suffix('.') {
        Some(x) if tum(x) => (x, true),
        _ => (g, false),
    };
    let yuzde = g.strip_prefix('%');
    let parcalar: Vec<&str> = yuzde
        .unwrap_or(g)
        .split(['.', ',', ':', '/', '-'])
        .collect();
    let ayrac_say = parcalar.len() - 1;
    let gecerli = parcalar.iter().all(|p| tum(p))
        && match ayrac_say {
            0 => true,
            1 => {
                let t = yuzde.unwrap_or(g);
                !t.contains(':') || (parcalar[1].len() == 2 && parcalar[0].len() <= 2)
            }
            // Tarih: gg.aa.yyyy, gg/aa/yyyy.
            2 => {
                parcalar[2].len() == 4
                    && parcalar[0].len() <= 2
                    && parcalar[1].len() <= 2
                    && !g.contains([',', ':', '-'])
            }
            _ => false,
        };
    if !gecerli {
        return None;
    }
    let son = parcalar[ayrac_say];
    const BIRLER: [&str; 10] = [
        "sıfır", "bir", "iki", "üç", "dört", "beş", "altı", "yedi", "sekiz", "dokuz",
    ];
    const ONLAR: [&str; 10] = [
        "", "on", "yirmi", "otuz", "kırk", "elli", "altmış", "yetmiş", "seksen", "doksan",
    ];
    let b = son.as_bytes();
    let sifir = b.iter().rev().take_while(|&&c| c == b'0').count();
    let ad = if sifir == b.len() {
        "sıfır"
    } else {
        match sifir {
            0 => BIRLER[(b[b.len() - 1] - b'0') as usize],
            1 => ONLAR[(b[b.len() - 2] - b'0') as usize],
            2 => "yüz",
            3..=5 => "bin",
            6..=8 => "milyon",
            9..=11 => "milyar",
            12..=14 => "trilyon",
            _ => "katrilyon",
        }
    };
    if !sira {
        return Some(ad.to_string());
    }
    Some(
        match ad {
            "sıfır" => "sıfırıncı",
            "bir" => "birinci",
            "iki" => "ikinci",
            "üç" => "üçüncü",
            "dört" => "dördüncü",
            "beş" => "beşinci",
            "altı" => "altıncı",
            "yedi" => "yedinci",
            "sekiz" => "sekizinci",
            "dokuz" => "dokuzuncu",
            "on" => "onuncu",
            "yirmi" => "yirminci",
            "otuz" => "otuzuncu",
            "kırk" => "kırkıncı",
            "elli" => "ellinci",
            "altmış" => "altmışıncı",
            "yetmiş" => "yetmişinci",
            "seksen" => "sekseninci",
            "doksan" => "doksanıncı",
            "yüz" => "yüzüncü",
            "bin" => "bininci",
            "milyon" => "milyonuncu",
            "milyar" => "milyarıncı",
            "trilyon" => "trilyonuncu",
            _ => "katrilyonuncu",
        }
        .to_string(),
    )
}

/// Türkçe küçük harfe çevirir (I → ı, İ → i); şapkaları korur. Harf sayısı değişmez.
pub fn kucult(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'I' => 'ı',
            'İ' => 'i',
            c => c.to_lowercase().next().unwrap_or(c),
        })
        .collect()
}

pub fn sapkali_mi(c: char) -> bool {
    matches!(c, 'â' | 'î' | 'û')
}

/// Küçük harfli metnin şapkalarını atar (â → a). Harf sayısı değişmez.
pub fn sapkasiz(s: &str) -> String {
    s.chars().map(sapkasiz_harf).collect()
}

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
    if s.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return s.to_string();
    }
    kucult(s).chars().map(ascii_harf).collect()
}

/// Esnek çözümleme için girdiyi küçültür: açıkça yazılmış Türkçe harfleri (`ç, ğ, ı, ö, ş, ü`)
/// korur, ancak ASCII büyük `I` harfini belirsiz `i` olarak indirger ve şapkaları atar.
pub fn esnek_kucult(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'I' | 'İ' => 'i',
            c => sapkasiz_harf(c.to_lowercase().next().unwrap_or(c)),
        })
        .collect()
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

/// Ekin yüzeye dökülmesi için önceki metnin durumu.
#[derive(Clone, Copy, Debug)]
pub struct Baglam {
    /// Uyumu belirleyen son ünlü (ters uyumlu köklerde inceltilmiş hali).
    pub unlu: char,
    pub son: char,
}

impl Baglam {
    pub fn kokten(yuzey: &str, ters_uyum: bool) -> Option<Baglam> {
        let son = yuzey.chars().last()?;
        let mut unlu = yuzey.chars().rev().find(|&c| unlu_mu(c)).unwrap_or('e');
        if ters_uyum {
            // saat → saatler: kalın ünlü ince gibi davranır, yuvarlaklık korunur.
            unlu = match unlu {
                'a' => 'e',
                'ı' => 'i',
                'o' => 'ö',
                'u' => 'ü',
                c => c,
            };
        }
        Some(Baglam { unlu, son })
    }

    /// Yüzeyi eklenmiş metnin yeni bağlamı.
    pub fn ilerle(self, yuzey: &str) -> Baglam {
        let son = yuzey.chars().last().unwrap_or(self.son);
        let unlu = yuzey
            .chars()
            .rev()
            .find(|&c| unlu_mu(c))
            .unwrap_or(self.unlu);
        Baglam { unlu, son }
    }
}

/// Ek kalıbını yüzeye döker.
///
/// Kalıp harfleri: `A` → a/e, `I` → ı/i/u/ü, `D` → d/t, `C` → c/ç.
/// `+` işaretinden sonraki harf koşulludur: ünlüyse yalnız ünsüzden sonra,
/// ünsüzse yalnız ünlüden sonra yazılır (`+yA` → masa-ya, ev-e; `+Im` → masa-m, ev-im).
/// Zemberek `SurfaceTransition` gibi, ekin ilk harfi `A`/`I` ise `+` olmasa da ünlüden sonra
/// düşer (kendi + `Im` → kendi-m).
pub fn dok(kalip: &str, b: Baglam) -> String {
    let mut cikti = String::new();
    harf_harf(kalip, b, |c| {
        cikti.push(c);
        true
    });
    cikti
}

/// Ön eleme: kalıbın ilk yazılan harfi `kalan`ın ilk baytıyla tutabilir mi. Yanlış `true`
/// zararsız (tam eşleştirme karar verir), `false` kesin. Geçişlerin çoğu burada düşer; bağlama
/// bağlı beklenen baytlar arama adımı başına bir kez hesaplanır.
#[derive(Clone, Copy)]
pub struct OnEleme {
    k0: Option<u8>,
    /// Ünsüzden sonra ilk `A` / `I` yazılır: beklenen ilk bayt.
    a: Option<u8>,
    i: Option<u8>,
}

impl OnEleme {
    pub fn new(b: Baglam, kalan: &str) -> Self {
        let (a, i) = if unlu_mu(b.son) {
            (None, None)
        } else {
            (
                Some(if kalin_mi(b.unlu) { b'a' } else { b'e' }),
                // ı, ü iki baytlı: ilk baytları 0xC4 / 0xC3.
                Some(match (kalin_mi(b.unlu), yuvarlak_mi(b.unlu)) {
                    (true, false) => 0xC4,
                    (false, false) => b'i',
                    (true, true) => b'u',
                    (false, true) => 0xC3,
                }),
            )
        };
        OnEleme {
            k0: kalan.as_bytes().first().copied(),
            a,
            i,
        }
    }

    #[inline(always)]
    pub fn olabilir(self, kalip: &str) -> bool {
        let ilk = kalip.as_bytes()[0];
        match ilk {
            // Düz ünsüz koşulsuz yazılır.
            b'b'..=b'd' | b'f'..=b'h' | b'j'..=b'n' | b'p'..=b't' | b'v'..=b'z' => {
                self.k0 == Some(ilk)
            }
            b'D' => matches!(self.k0, Some(b'd' | b't')),
            b'A' => self.a.is_none() || self.k0 == self.a,
            b'I' => self.i.is_none() || self.k0 == self.i,
            _ => true,
        }
    }
}

/// Kalıbı dökerken `kalan`ın başıyla karşılaştırır, dize ayırmaz. Eşleşirse tüketilen bayt
/// sayısını ve ekten sonraki bağlamı verir (0 bayt: yüzeysiz ek).
pub fn eslestir(kalip: &str, b: Baglam, kalan: &str) -> Option<(usize, Baglam)> {
    let mut harfler = kalan.chars();
    let mut bayt = 0;
    let son = harf_harf(kalip, b, |c| {
        if harfler.next() == Some(c) {
            bayt += c.len_utf8();
            true
        } else {
            false
        }
    })?;
    // Zemberek `~k` / `!ğ`: son harfin biçimi ardından gelene bağlı (okuyacak-tı, okuyacağ-ım).
    let sonraki_unlu = kalan[bayt..].chars().next().map(unlu_mu);
    if kalip.contains('~') && sonraki_unlu == Some(true) {
        return None;
    }
    if kalip.contains('!') && sonraki_unlu != Some(true) {
        return None;
    }
    Some((bayt, son))
}

/// ASCII-esnek ek eşleştirmesinin yığın üstü sonucu (arama sırasında öbek ayırmaz).
#[derive(Clone, Copy)]
pub struct AsciiEslesme {
    pub bayt: usize,
    pub baglam: Baglam,
    pub yuzey: [u8; 24],
    pub yuzey_uz: u8,
}

/// ASCII-esnek arama için adım başına hızlı ilk-bayt ön elemesi.
#[derive(Clone, Copy)]
pub struct OnElemeAscii {
    k0: Option<u8>,
    a: Option<u8>,
    i: Option<u8>,
}

impl OnElemeAscii {
    pub fn new(b: Baglam, kalan: &str) -> Self {
        let (a, i) = if unlu_mu(b.son) {
            (None, None)
        } else {
            (
                Some(if kalin_mi(b.unlu) { b'a' } else { b'e' }),
                Some(if yuvarlak_mi(b.unlu) { b'u' } else { b'i' }),
            )
        };
        let k0 = kalan
            .chars()
            .next()
            .map(ascii_harf)
            .and_then(|c| u8::try_from(u32::from(c)).ok());
        OnElemeAscii { k0, a, i }
    }

    #[inline(always)]
    pub fn olabilir(self, kalip: &str) -> bool {
        let ilk = kalip.as_bytes()[0];
        match ilk {
            b'b'..=b'd' | b'f'..=b'h' | b'j'..=b'n' | b'p'..=b't' | b'v'..=b'z' => {
                self.k0 == Some(ilk)
            }
            b'D' => matches!(self.k0, Some(b'd' | b't')),
            b'C' => self.k0 == Some(b'c'),
            b'A' => self.a.is_none() || self.k0 == self.a,
            b'I' => self.i.is_none() || self.k0 == self.i,
            _ => true,
        }
    }
}

/// Ek kalıbını gerçek Türkçe bağlamla yüzeye dökerken ASCII-esnek `kalan` dilimiyle eşleştirir.
pub fn eslestir_ascii(kalip: &str, b: Baglam, kalan: &str) -> Option<AsciiEslesme> {
    let mut harfler = kalan.chars();
    let mut bayt = 0usize;
    let mut yuzey = [0u8; 24];
    let mut yuzey_uz = 0usize;
    let baglam = harf_harf(kalip, b, |c| {
        let Some(kh) = harfler.next() else {
            return false;
        };
        if !(kh == c || (kh.is_ascii() && kh == ascii_harf(c))) {
            return false;
        }
        bayt += kh.len_utf8();
        yuzey_uz += c.encode_utf8(&mut yuzey[yuzey_uz..]).len();
        true
    })?;
    let sonraki_unlu = kalan[bayt..].chars().next().map(unlu_mu);
    if kalip.contains('~') && sonraki_unlu == Some(true) {
        return None;
    }
    if kalip.contains('!') && sonraki_unlu != Some(true) {
        return None;
    }
    Some(AsciiEslesme {
        bayt,
        baglam,
        yuzey,
        yuzey_uz: yuzey_uz as u8,
    })
}

/// Kalıbın her yüzey harfini `yaz`a verir; `yaz` `false` dönerse durur ve `None` verir.
fn harf_harf(kalip: &str, mut b: Baglam, mut yaz: impl FnMut(char) -> bool) -> Option<Baglam> {
    let mut kosullu = false;
    for (i, k) in kalip.chars().enumerate() {
        if k == '+' {
            kosullu = true;
            continue;
        }
        if k == '~' || k == '!' {
            continue;
        }
        if i == 0 && matches!(k, 'A' | 'I') {
            kosullu = true;
        }
        let c = match k {
            'A' => {
                if kalin_mi(b.unlu) {
                    'a'
                } else {
                    'e'
                }
            }
            'I' => match (kalin_mi(b.unlu), yuvarlak_mi(b.unlu)) {
                (true, false) => 'ı',
                (false, false) => 'i',
                (true, true) => 'u',
                (false, true) => 'ü',
            },
            'D' => {
                if sert_mi(b.son) {
                    't'
                } else {
                    'd'
                }
            }
            'C' => {
                if sert_mi(b.son) {
                    'ç'
                } else {
                    'c'
                }
            }
            c => c,
        };
        if kosullu {
            kosullu = false;
            if unlu_mu(c) == unlu_mu(b.son) {
                continue;
            }
        }
        if !yaz(c) {
            return None;
        }
        b.son = c;
        if unlu_mu(c) {
            b.unlu = c;
        }
    }
    Some(b)
}

#[cfg(test)]
mod testler {
    use super::*;

    fn d(kok: &str, kalip: &str) -> String {
        dok(kalip, Baglam::kokten(kok, false).unwrap())
    }

    #[test]
    fn unlu_uyumu_ve_benzesme() {
        assert_eq!(d("kitap", "lAr"), "lar");
        assert_eq!(d("ev", "lAr"), "ler");
        assert_eq!(d("göz", "+Im"), "üm");
        assert_eq!(d("masa", "+Im"), "m");
        assert_eq!(d("masa", "+yA"), "ya");
        assert_eq!(d("ev", "+yA"), "e");
        assert_eq!(d("kitap", "DAn"), "tan");
        assert_eq!(d("okul", "DAn"), "dan");
        assert_eq!(d("masa", "+nIn"), "nın");
        assert_eq!(d("gül", "+nIn"), "ün");
    }

    #[test]
    fn ters_uyum() {
        assert_eq!(dok("lAr", Baglam::kokten("saat", true).unwrap()), "ler");
    }
}
