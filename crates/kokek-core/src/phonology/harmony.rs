//! Turkish vowel/consonant harmony context, strict syllabification, and numeral/abbreviation readings.

pub fn unlu_mu(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'ı' | 'i' | 'o' | 'ö' | 'u' | 'ü')
}

#[inline]
pub(crate) fn kalin_mi(c: char) -> bool {
    matches!(c, 'a' | 'ı' | 'o' | 'u')
}

#[inline]
pub(crate) fn yuvarlak_mi(c: char) -> bool {
    matches!(c, 'o' | 'ö' | 'u' | 'ü')
}

/// Sert ünsüzler (fıstıkçı şahap): `D` ve `C` bunlardan sonra t / ç olur.
pub fn sert_mi(c: char) -> bool {
    matches!(c, 'ç' | 'f' | 'h' | 'k' | 'p' | 's' | 'ş' | 't')
}

/// Zemberek `TurkishAlphabet.stopConsonants`: kendiliğinden yumuşayan son harfler.
#[inline]
pub(crate) fn sert_durak(c: char) -> bool {
    matches!(c, 'ç' | 'k' | 'p' | 't')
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

/// Zemberek `TurkishSyllableExtractor.STRICT`: sondan hece hece ayırır; ayrılamazsa `false`
/// (iki ünsüzle biten `kart`, başı iki ünsüz `tren`, `url`).
pub(crate) fn hecelenir(k: &str) -> bool {
    let h: Vec<char> = k.chars().collect();
    let u = |i: usize| unlu_mu(h[i]);
    let mut son = h.len();
    while son > 0 {
        let n = if u(son - 1) {
            if son == 1 || u(son - 2) {
                1
            } else if son == 2 {
                2
            } else if !u(son - 3) && son == 3 {
                3
            } else {
                2
            }
        } else if son == 1 {
            return false;
        } else if u(son - 2) {
            if son == 2 || u(son - 3) {
                2
            } else if son == 3 || u(son - 4) {
                3
            } else if son == 4 {
                return false;
            } else {
                3
            }
        } else {
            // STRICT: iki ünsüzle biten hece yok.
            return false;
        };
        son -= n;
    }
    true
}

/// Zemberek `PronunciationGuesser.guessForAbbreviation`: hecelenemeyen, kısa ya da iki ünsüzle
/// başlayan kısaltma harf harf okunur (TBMM → tebememe, Url → urele), gerisi yazıldığı gibi (Tübitak).
pub(crate) fn kisaltma_okunusu(k: &str) -> String {
    let h: Vec<char> = k.chars().collect();
    let harf_harf = !hecelenir(k) || h.len() < 3 || (!unlu_mu(h[0]) && !unlu_mu(h[1]));
    if !harf_harf {
        return k.replace('w', "v").replace('q', "k").replace('x', "ks");
    }
    h.iter()
        .enumerate()
        .map(|(i, &c)| match c {
            // Zemberek: kısaltmaların çoğu sondaki k'yı "ka" okur (AK → aka, BJK → bejeka).
            'k' if i == h.len() - 1 => "ka".to_string(),
            'b' => "be".to_string(),
            'c' => "ce".to_string(),
            'ç' => "çe".to_string(),
            'd' => "de".to_string(),
            'f' => "fe".to_string(),
            'g' => "ge".to_string(),
            'ğ' => "yumuşakge".to_string(),
            'h' => "he".to_string(),
            'j' => "je".to_string(),
            'k' => "ke".to_string(),
            'l' => "le".to_string(),
            'm' => "me".to_string(),
            'n' => "ne".to_string(),
            'p' => "pe".to_string(),
            'r' => "re".to_string(),
            's' => "se".to_string(),
            'ş' => "şe".to_string(),
            't' => "te".to_string(),
            'v' => "ve".to_string(),
            'y' => "ye".to_string(),
            'z' => "ze".to_string(),
            'w' => "dabılyu".to_string(),
            'q' => "kü".to_string(),
            'x' => "iks".to_string(),
            c => c.to_string(),
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hece_ve_kisaltma() {
        assert!(hecelenir("kitap"));
        assert!(hecelenir("tübitak"));
        assert!(!hecelenir("kart"));
        assert!(!hecelenir("url"));
        assert!(!hecelenir("tren"));
        assert_eq!(kisaltma_okunusu("url"), "urele");
        assert_eq!(kisaltma_okunusu("tübitak"), "tübitak");
        assert_eq!(kisaltma_okunusu("tbmm"), "tebememe");
    }
}
