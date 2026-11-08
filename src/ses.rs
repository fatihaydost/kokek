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
    s.chars()
        .map(|c| match c {
            'â' => 'a',
            'î' => 'i',
            'û' => 'u',
            c => c,
        })
        .collect()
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

/// Ön eleme: kalıbın ilk yazılan harfi `kalan`ın ilk baytıyla (`k0`) tutabilir mi. Yanlış
/// `true` zararsız (tam eşleştirme karar verir), `false` kesin. Geçişlerin çoğu burada düşer.
#[inline(always)]
pub fn olabilir(kalip: &str, b: Baglam, k0: Option<u8>) -> bool {
    let ilk = kalip.as_bytes()[0];
    match ilk {
        // Düz ünsüz koşulsuz yazılır.
        b'b'..=b'z' if !matches!(ilk, b'e' | b'i' | b'o' | b'u') => k0 == Some(ilk),
        b'D' => matches!(k0, Some(b'd' | b't')),
        // Ünsüzden sonra ilk A/I yazılır: uyumlu ünlü olmalı.
        b'A' if !unlu_mu(b.son) => k0 == Some(if kalin_mi(b.unlu) { b'a' } else { b'e' }),
        b'I' if !unlu_mu(b.son) => match (kalin_mi(b.unlu), yuvarlak_mi(b.unlu)) {
            // ı, ü iki baytlı: ilk baytları 0xC4 / 0xC3.
            (true, false) => k0 == Some(0xC4),
            (false, false) => k0 == Some(b'i'),
            (true, true) => k0 == Some(b'u'),
            (false, true) => k0 == Some(0xC3),
        },
        _ => true,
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
