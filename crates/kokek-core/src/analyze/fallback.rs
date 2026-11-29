//! Out-of-vocabulary fallback stemming for Turkish search indexing
//! ([`fallback_root`] / [`fallback_roots`]).

use crate::phonology::{kesme_mi, kucult, sapkasiz, unlu_mu};

/// Tek köklü arama için yüksek kesinlikli Türkçe isim çekim eki zincirleri (en uzundan en kısaya).
pub(crate) const YEDEK_ARAMA_EKLERI: &[&str] = &[
    "ndakilerden",
    "ndekilerden",
    "larımızdan",
    "lerimizden",
    "larınızdan",
    "lerinizden",
    "dakilerden",
    "dekilerden",
    "takilerden",
    "tekilerden",
    "ndakilerin",
    "ndekilerin",
    "ndakilere",
    "ndekilere",
    "larımızda",
    "lerimizde",
    "larınızda",
    "lerinizde",
    "larımızın",
    "lerimizin",
    "larınızın",
    "lerinizin",
    "larımızla",
    "lerimizle",
    "larınızla",
    "lerinizle",
    "dakilerin",
    "dekilerin",
    "takilerin",
    "tekilerin",
    "ndakileri",
    "ndekileri",
    "larımızı",
    "lerimizi",
    "larınızı",
    "lerinizi",
    "larımıza",
    "lerimize",
    "larınıza",
    "lerinize",
    "dakileri",
    "dekileri",
    "takileri",
    "tekileri",
    "dakilere",
    "dekilere",
    "takilere",
    "tekilere",
    "ndakiler",
    "ndekiler",
    "larından",
    "lerinden",
    "larımız",
    "lerimiz",
    "larınız",
    "leriniz",
    "dakiler",
    "dekiler",
    "takiler",
    "tekiler",
    "larında",
    "lerinde",
    "larının",
    "lerinin",
    "larıyla",
    "leriyle",
    "ımızdan",
    "imizden",
    "umuzdan",
    "ümüzden",
    "ınızdan",
    "inizden",
    "unuzdan",
    "ünüzden",
    "lardan",
    "lerden",
    "larını",
    "lerini",
    "larına",
    "lerine",
    "ımızda",
    "imizde",
    "umuzda",
    "ümüzde",
    "ınızda",
    "inizde",
    "unuzda",
    "ünüzde",
    "ımızın",
    "imizin",
    "umuzun",
    "ümüzün",
    "ınızın",
    "inizin",
    "unuzun",
    "ünüzün",
    "ımızla",
    "imizle",
    "umuzla",
    "ümüzle",
    "ınızla",
    "inizle",
    "unuzla",
    "ünüzle",
    "larda",
    "lerde",
    "ların",
    "lerin",
    "larla",
    "lerle",
    "ımızı",
    "imizi",
    "umuzu",
    "ümüzü",
    "ınızı",
    "inizi",
    "unuzu",
    "ünüzü",
    "ımıza",
    "imize",
    "umuza",
    "ümüze",
    "ınıza",
    "inize",
    "unuza",
    "ünüze",
    "ndaki",
    "ndeki",
    "ları",
    "leri",
    "lara",
    "lere",
    "daki",
    "deki",
    "taki",
    "teki",
    "ndan",
    "nden",
    "ımız",
    "imiz",
    "umuz",
    "ümüz",
    "ınız",
    "iniz",
    "unuz",
    "ünüz",
    "dan",
    "den",
    "tan",
    "ten",
    "nın",
    "nin",
    "nun",
    "nün",
    "yla",
    "yle",
    "lar",
    "ler",
    "ın",
    "ün",
    "yı",
    "yü",
    "ı",
    "ü",
];

/// İki aşamalı (`tum_kokler`) arama indekslemesinde ek olarak soyulan 2–3 harfli çekim sonekleri.
const YEDEK_COKLU_EKLER: &[&str] = &[
    "da", "de", "ta", "te", "nda", "nde", "ın", "in", "un", "ün", "ya", "ye", "yı", "yi", "yu",
    "yü", "na", "ne", "nı", "ni", "nu", "nü",
];

fn yedek_govde_gecerli_mi(govde: &str) -> bool {
    govde.chars().count() >= 4 && govde.chars().any(unlu_mu)
}

/// High-precision out-of-vocabulary fallback root for single-stem search indexing.
///
/// If an apostrophe (`'` or `’`) is present, strips the suffix after it and returns the
/// lowercased, circumflex-free prefix (`"Docker'dan"` → `"docker"`). Otherwise strips a single
/// high-precision Turkish nominal inflection chain when the remaining stem has at least 4 letters
/// and at least 1 vowel; leaves short pure-ASCII suffixes (`-de`, `-te`, `-in`, `-la`) untouched.
pub fn fallback_root(word: &str) -> String {
    let kucuk = sapkasiz(&kucult(word));
    if let Some((on, _)) = kucuk.rsplit_once(kesme_mi) {
        return if on.is_empty() { kucuk } else { on.to_string() };
    }
    for &ek in YEDEK_ARAMA_EKLERI {
        if let Some(govde) = kucuk.strip_suffix(ek)
            && !(ek == "lar" && govde.ends_with('u'))
            && yedek_govde_gecerli_mi(govde)
        {
            return govde.to_string();
        }
    }
    kucuk
}

/// Deduplicated out-of-vocabulary candidate roots for multi-token search indexing.
pub fn fallback_roots(word: &str) -> Vec<String> {
    if word.chars().any(kesme_mi) {
        return vec![fallback_root(word)];
    }
    let kucuk = sapkasiz(&kucult(word));
    let mut kokler = vec![kucuk.clone()];
    let tekil = fallback_root(word);
    if !kokler.contains(&tekil) {
        kokler.push(tekil);
    }
    for &ek in YEDEK_COKLU_EKLER {
        if let Some(govde) = kucuk.strip_suffix(ek)
            && yedek_govde_gecerli_mi(govde)
            && !kokler.iter().any(|k| k == govde)
        {
            kokler.push(govde.to_string());
        }
    }
    kokler
}
