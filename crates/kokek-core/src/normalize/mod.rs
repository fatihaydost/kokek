//! Surface restoration and diacritic normalization helpers (seam for S5/S8).

pub mod informal;
pub mod suggest;
pub use informal::{InformalRewrite, InformalRewriteKind};
pub use suggest::{SuggestBudget, Suggestion};

use std::borrow::Cow;

use crate::automaton::Analysis;
use crate::lexicon::LexiconView;
use crate::phonology::{
    ascii_katla_cow, esnek_uyumlu, kesme_mi, sapkasiz_harf, turkce_buyut_harf, unlu_mu,
};

/// ASCII adayların ürettiği Türkçe yüzeyler arasından en çok adayca destekleneni (eşitlikte en az
/// ekli/en sözlükleşmiş olanı) bağlam dizgesi olarak seçer.
pub(crate) fn adaylardan_yuzey<'a>(
    lex: LexiconView<'_>,
    kelime: &'a str,
    adaylar: &[Analysis],
) -> Cow<'a, str> {
    if adaylar.is_empty() {
        return Cow::Borrowed(kelime);
    }
    let mut sayac: Vec<(String, usize, usize)> = Vec::new();
    for a in adaylar {
        let y = analiz_yuzeyi(lex, kelime, a);
        let ek_say = a.morphemes.len();
        if let Some(giris) = sayac.iter_mut().find(|(mevcut, _, _)| *mevcut == y) {
            giris.1 += 1;
            giris.2 = giris.2.min(ek_say);
        } else {
            sayac.push((y, 1, ek_say));
        }
    }
    sayac
        .into_iter()
        .max_by_key(|(_, adet, en_az_ek)| (*adet, std::cmp::Reverse(*en_az_ek)))
        .map_or(Cow::Borrowed(kelime), |(y, _, _)| Cow::Owned(y))
}

/// Verilen ASCII/esnek girdi kelimesi ve `Analysis` için sözlük gövdesi + ek yüzeylerinden gerçek
/// Türkçe yüzey biçimini (`"gozluk"` → `"gözlük"`, `"Onlarin"` → `"Onların"`, `"kitabini"` →
/// `"kitabını"`, `"Istanbul'dan"` → `"İstanbul'dan"`) üretir.
pub(crate) fn analiz_yuzeyi(lex: LexiconView<'_>, kelime: &str, a: &Analysis) -> String {
    let harfler: Vec<char> = kelime.chars().collect();
    let kesme_konumu = harfler.iter().position(|&c| kesme_mi(c));
    let noktali_kisaltma = kesme_konumu.is_some_and(|k| {
        harfler[..k].contains(&'.') && harfler[..k].iter().any(|c| c.is_alphabetic())
    });
    let atla = |i: usize, c: char| -> bool {
        if kesme_mi(c) {
            return true;
        }
        if noktali_kisaltma && kesme_konumu.is_some_and(|k| i < k) && c == '.' {
            return true;
        }
        c == '-'
            && i > 0
            && harfler[i - 1].is_alphabetic()
            && harfler.get(i + 1).copied().is_some_and(char::is_alphabetic)
    };

    let mut duz_esnek = String::with_capacity(kelime.len());
    for (i, &c) in harfler.iter().enumerate() {
        if !atla(i, c) {
            let k = match c {
                'I' | 'İ' => 'i',
                _ => sapkasiz_harf(c.to_lowercase().next().unwrap_or(c)),
            };
            duz_esnek.push(k);
        }
    }

    let ek_harf: usize = a.morphemes.iter().map(|e| e.surface.chars().count()).sum();
    let duz_harf = duz_esnek.chars().count();
    let Some(govde_harf) = duz_harf.checked_sub(ek_harf) else {
        return kelime.to_string();
    };
    let govde_bayt = duz_esnek
        .char_indices()
        .nth(govde_harf)
        .map_or(duz_esnek.len(), |(b, _)| b);
    let bas = &duz_esnek[..govde_bayt];
    let ilk_unlu = a
        .morphemes
        .iter()
        .flat_map(|e| e.surface.chars())
        .next()
        .map(unlu_mu);

    let bas_ascii = ascii_katla_cow(bas);
    let mut govde_yuzey: Option<&str> = None;
    lex.for_each_ascii_stem_filtered(
        bas_ascii.as_ref(),
        |y| esnek_uyumlu(bas, y),
        |hit| {
            if govde_yuzey.is_some() {
                return;
            }
            let uygun = match hit.unlu_ister {
                Some(ister) => {
                    if ister {
                        ilk_unlu == Some(true)
                    } else {
                        ilk_unlu != Some(true)
                    }
                }
                None => true,
            };
            if uygun
                && hit.kok.kok == a.root
                && hit.kok.tur == a.pos
                && hit.kok.ham == a.dictionary_form
            {
                govde_yuzey = Some(hit.yuzey);
            }
        },
    );
    let govde_yuzey = govde_yuzey.unwrap_or(bas);

    let mut tr_harfler = govde_yuzey
        .chars()
        .chain(a.morphemes.iter().flat_map(|e| e.surface.chars()));
    let mut cikti = String::with_capacity(kelime.len() + 8);
    for (i, &c) in harfler.iter().enumerate() {
        if atla(i, c) {
            cikti.push(c);
            continue;
        }
        let Some(tc) = tr_harfler.next() else {
            return kelime.to_string();
        };
        if c.is_uppercase() {
            cikti.push(turkce_buyut_harf(tc));
        } else {
            cikti.push(tc);
        }
    }
    if tr_harfler.next().is_some() {
        return kelime.to_string();
    }
    cikti
}
