//! Turkish vowel/consonant harmony context, strict syllabification, and numeral/abbreviation readings.

#[inline(always)]
pub fn unlu_mu(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'ı' | 'i' | 'o' | 'ö' | 'u' | 'ü')
}

#[inline(always)]
pub(crate) fn kalin_mi(c: char) -> bool {
    matches!(c, 'a' | 'ı' | 'o' | 'u')
}

#[inline(always)]
pub(crate) fn yuvarlak_mi(c: char) -> bool {
    matches!(c, 'o' | 'ö' | 'u' | 'ü')
}

/// Sert ünsüzler (fıstıkçı şahap): `D` ve `C` bunlardan sonra t / ç olur.
#[inline(always)]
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
    #[inline]
    pub fn kokten(yuzey: &str, ters_uyum: bool) -> Option<Baglam> {
        let mut rev = yuzey.chars().rev();
        let son = rev.next()?;
        let mut unlu = if unlu_mu(son) {
            son
        } else {
            rev.find(|&c| unlu_mu(c)).unwrap_or('e')
        };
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

/// Heceleme için büyük/küçük ve şapkalı tüm Türkçe ünlü harflerini tanır.
#[inline]
fn hece_unlusu(c: char) -> bool {
    matches!(
        c,
        'a' | 'e'
            | 'ı'
            | 'i'
            | 'o'
            | 'ö'
            | 'u'
            | 'ü'
            | 'A'
            | 'E'
            | 'I'
            | 'İ'
            | 'O'
            | 'Ö'
            | 'U'
            | 'Ü'
            | 'â'
            | 'î'
            | 'û'
            | 'Â'
            | 'Î'
            | 'Û'
    )
}

#[inline]
fn kucuk_unsuz(c: char) -> char {
    match c {
        'Ç' => 'ç',
        'Ğ' => 'ğ',
        'Ş' => 'ş',
        'A'..='Z' => c.to_ascii_lowercase(),
        _ => c,
    }
}

/// Türkçe hece sonu ünsüz çifti mi (`türk-ler`, `kalp-ler`, `sert-lik`, `çift-çi`, `genç-lik`).
#[inline]
fn turkce_son_cift(a: char, b: char) -> bool {
    matches!(
        (kucuk_unsuz(a), kucuk_unsuz(b)),
        (
            'r',
            'k' | 't' | 'p' | 's' | 'ş' | 'ç' | 'f' | 'm' | 'n' | 'z'
        ) | ('l', 'k' | 't' | 'p' | 'f' | 'm' | 'ç' | 's')
            | ('n', 'k' | 't' | 'ç' | 's' | 'z' | 'c')
            | ('m', 'p')
            | ('s', 't' | 'k')
            | ('f', 't')
            | ('ş', 't' | 'k')
            | ('ç', 't')
            | ('k', 's')
            | ('p', 's')
    )
}

/// Alıntı sözcüklerde 3+ ünsüzlü öbeklerde sağ heceye başlangıç olabilen ünsüz çiftleri
/// (`e-lek-trik`, `kon-trol`, `sür-priz`, `ek-spres`).
#[inline]
fn alinti_bas_cift(a: char, b: char) -> bool {
    matches!(
        (kucuk_unsuz(a), kucuk_unsuz(b)),
        ('t' | 'p' | 'b' | 'd' | 'f' | 'g' | 'k', 'r')
            | ('p' | 'b' | 'f' | 'g' | 'k', 'l')
            | ('s', 'p' | 't' | 'k' | 'f')
    )
}

/// Zero-copy right-to-left Turkish syllable splitter returning `&str` slices directly into `word`
/// (`"kitaplarımızdan"` → `["ki", "tap", "la", "rı", "mız", "dan"]`, `"elektrik"` →
/// `["e", "lek", "trik"]`, `"türk"` → `["türk"]`).
///
/// Always preserves exact UTF-8 slices such that `syllabify(word).concat() == word` and never
/// panics on arbitrary Unicode input.
pub fn syllabify(word: &str) -> Vec<&str> {
    if word.is_empty() {
        return Vec::new();
    }
    let chars: Vec<(usize, char)> = word.char_indices().collect();
    let vowels: Vec<usize> = chars
        .iter()
        .enumerate()
        .filter_map(|(idx, &(_, c))| hece_unlusu(c).then_some(idx))
        .collect();

    if vowels.len() <= 1 {
        return vec![word];
    }

    let mut bounds: Vec<usize> = Vec::with_capacity(vowels.len() + 1);
    bounds.push(0);
    for pair in vowels.windows(2) {
        let v_prev = pair[0];
        let v_next = pair[1];
        let cons = v_next - v_prev - 1;
        let split_char_idx = match cons {
            0 => v_next,
            1 | 2 => v_next - 1,
            _ => {
                let c_last = chars[v_next - 1].1;
                let c_prev = chars[v_next - 2].1;
                let c_prev2 = chars[v_next - 3].1;
                let keep_two_onset = if kucuk_unsuz(c_last) == 'r' {
                    alinti_bas_cift(c_prev, c_last)
                } else {
                    !turkce_son_cift(c_prev2, c_prev) && alinti_bas_cift(c_prev, c_last)
                };
                if keep_two_onset {
                    v_next - 2
                } else {
                    v_next - 1
                }
            }
        };
        bounds.push(chars[split_char_idx].0);
    }
    bounds.push(word.len());

    let mut out = Vec::with_capacity(vowels.len());
    for win in bounds.windows(2) {
        out.push(&word[win[0]..win[1]]);
    }
    out
}

/// Zero-copy strict Turkish syllabifier matching Zemberek `TurkishSyllableExtractor.STRICT`
/// semantics (rejects coda clusters like `"kart"` and onset clusters like `"tren"`/`"url"`).
pub fn syllabify_strict(word: &str) -> Option<Vec<&str>> {
    if word.is_empty() {
        return Some(Vec::new());
    }
    let chars: Vec<(usize, char)> = word.char_indices().collect();
    let u = |i: usize| hece_unlusu(chars[i].1);
    let byte_at = |i: usize| {
        if i == chars.len() {
            word.len()
        } else {
            chars[i].0
        }
    };
    let mut rev_slices: Vec<&str> = Vec::new();
    let mut son = chars.len();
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
            return None;
        } else if u(son - 2) {
            if son == 2 || u(son - 3) {
                2
            } else if son == 3 || u(son - 4) {
                3
            } else if son == 4 {
                return None;
            } else {
                3
            }
        } else {
            // STRICT: iki ünsüzle biten hece yok.
            return None;
        };
        let bas = son - n;
        rev_slices.push(&word[byte_at(bas)..byte_at(son)]);
        son = bas;
    }
    rev_slices.reverse();
    Some(rev_slices)
}

/// Zemberek `TurkishSyllableExtractor.STRICT`: sondan hece hece ayırır; ayrılamazsa `false`
/// (iki ünsüzle biten `kart`, başı iki ünsüz `tren`, `url`).
#[inline]
pub(crate) fn hecelenir(k: &str) -> bool {
    syllabify_strict(k).is_some()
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

        // Zero-copy syllabify (spec §3.4 examples + edge cases)
        assert_eq!(
            syllabify("kitaplarımızdan"),
            vec!["ki", "tap", "la", "rı", "mız", "dan"]
        );
        assert_eq!(syllabify("elektrik"), vec!["e", "lek", "trik"]);
        assert_eq!(syllabify("türk"), vec!["türk"]);
        assert_eq!(syllabify("türkçe"), vec!["türk", "çe"]);
        assert_eq!(syllabify("türkler"), vec!["türk", "ler"]);
        assert_eq!(syllabify("kalpler"), vec!["kalp", "ler"]);
        assert_eq!(syllabify("kontrol"), vec!["kon", "trol"]);
        assert_eq!(syllabify("istanbul"), vec!["is", "tan", "bul"]);
        assert_eq!(syllabify("Ankara"), vec!["An", "ka", "ra"]);
        assert_eq!(syllabify("kâğıt"), vec!["kâ", "ğıt"]);
        assert_eq!(syllabify("saat"), vec!["sa", "at"]);
        assert_eq!(syllabify("aile"), vec!["a", "i", "le"]);
        assert_eq!(syllabify("tren"), vec!["tren"]);
        assert_eq!(syllabify("kart"), vec!["kart"]);
        assert_eq!(syllabify("tbmm"), vec!["tbmm"]);
        assert!(syllabify("").is_empty());

        // Strict Zemberek syllabifier
        assert_eq!(syllabify_strict("kitap"), Some(vec!["ki", "tap"]));
        assert_eq!(
            syllabify_strict("kitaplarımızdan"),
            Some(vec!["ki", "tap", "la", "rı", "mız", "dan"])
        );
        assert_eq!(syllabify_strict("tübitak"), Some(vec!["tü", "bi", "tak"]));
        assert_eq!(syllabify_strict("kart"), None);
        assert_eq!(syllabify_strict("tren"), None);
        assert_eq!(syllabify_strict("url"), None);
        assert_eq!(syllabify_strict(""), Some(Vec::new()));
    }
}
