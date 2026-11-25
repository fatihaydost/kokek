//! Universal Dependencies (UD) helpers: rule-based POS compatibility and lemma candidate generation
//! (always compiled, zero weights), plus `#[cfg(feature = "ud")]` lemma and UPOS inference.

pub mod feats;
#[cfg(feature = "ud")]
pub mod lemma;
#[cfg(feature = "ud")]
pub mod upos;

pub use feats::UdFeats;
#[cfg(feature = "ud")]
pub use upos::{Okuma, Reading};

use std::borrow::Cow;

use crate::automaton::{Analysis, Morpheme, MorphemeId, derived_pos_step};
use crate::phonology::{harf_arasi_tiresiz, kesme_mi, kucult_cow, sapkali_var_mi, sapkasiz};
use crate::types::{Pos, UposTag};

/// UD ağaç bankalarında temel sayıya indirgenen sözlükleşmiş sıra ve üleştirme sayıları.
pub(crate) fn sayi_temel_koku(kok: &str) -> Option<(&'static str, MorphemeId, &'static str)> {
    use MorphemeId::{Dist, Ord};
    Some(match kok {
        "sıfırıncı" => ("sıfır", Ord, "ıncı"),
        "birinci" => ("bir", Ord, "inci"),
        "ikinci" => ("iki", Ord, "nci"),
        "üçüncü" => ("üç", Ord, "üncü"),
        "dördüncü" => ("dört", Ord, "üncü"),
        "beşinci" => ("beş", Ord, "inci"),
        "altıncı" => ("altı", Ord, "ncı"),
        "yedinci" => ("yedi", Ord, "nci"),
        "sekizinci" => ("sekiz", Ord, "inci"),
        "dokuzuncu" => ("dokuz", Ord, "uncu"),
        "onuncu" => ("on", Ord, "uncu"),
        "yirminci" => ("yirmi", Ord, "nci"),
        "otuzuncu" => ("otuz", Ord, "uncu"),
        "kırkıncı" => ("kırk", Ord, "ıncı"),
        "ellinci" => ("elli", Ord, "nci"),
        "altmışıncı" => ("altmış", Ord, "ıncı"),
        "yetmişinci" => ("yetmiş", Ord, "inci"),
        "sekseninci" => ("seksen", Ord, "inci"),
        "doksanıncı" => ("doksan", Ord, "ıncı"),
        "yüzüncü" => ("yüz", Ord, "üncü"),
        "bininci" => ("bin", Ord, "inci"),
        "milyonuncu" => ("milyon", Ord, "uncu"),
        "milyarıncı" => ("milyar", Ord, "ıncı"),
        "trilyonuncu" => ("trilyon", Ord, "uncu"),
        "katrilyonuncu" => ("katrilyon", Ord, "uncu"),
        "buçukuncu" => ("buçuk", Ord, "uncu"),
        "sıfırar" => ("sıfır", Dist, "ar"),
        "birer" => ("bir", Dist, "er"),
        "ikişer" => ("iki", Dist, "şer"),
        "üçer" => ("üç", Dist, "er"),
        "dörder" => ("dört", Dist, "er"),
        "beşer" => ("beş", Dist, "er"),
        "altışar" => ("altı", Dist, "şar"),
        "yedişer" => ("yedi", Dist, "şer"),
        "sekizer" => ("sekiz", Dist, "er"),
        "dokuzar" => ("dokuz", Dist, "ar"),
        "onar" => ("on", Dist, "ar"),
        "yirmişer" => ("yirmi", Dist, "şer"),
        "otuzar" => ("otuz", Dist, "ar"),
        "kırkar" => ("kırk", Dist, "ar"),
        "ellişer" => ("elli", Dist, "şer"),
        "altmışar" => ("altmış", Dist, "ar"),
        "yetmişer" => ("yetmiş", Dist, "er"),
        "seksener" => ("seksen", Dist, "er"),
        "doksanar" => ("doksan", Dist, "ar"),
        "yüzer" => ("yüz", Dist, "er"),
        "biner" => ("bin", Dist, "er"),
        "milyonar" => ("milyon", Dist, "ar"),
        "milyarar" => ("milyar", Dist, "ar"),
        "trilyonar" => ("trilyon", Dist, "ar"),
        "katrilyonar" => ("katrilyon", Dist, "ar"),
        "buçukar" => ("buçuk", Dist, "ar"),
        _ => return None,
    })
}

/// `kelime`nin lemma adayları (bkz. `Analyzer::lemma_candidates`).
pub(crate) fn lemma_adaylari(kelime: &str, analizler: &[Analysis]) -> Vec<Analysis> {
    lemma_adaylari_ic::<false>(kelime, analizler)
}

/// `kelime`nin sözcük türü (`pos`) korunan UD lemma adayları (`(root, pos, morphemes)` tekilleştirme).
#[cfg(feature = "ud")]
pub(crate) fn lemma_adaylari_pos_koru(kelime: &str, analizler: &[Analysis]) -> Vec<Analysis> {
    lemma_adaylari_ic::<true>(kelime, analizler)
}

fn lemma_adaylari_ic<const POS_KORU: bool>(kelime: &str, analizler: &[Analysis]) -> Vec<Analysis> {
    let kucuk = kucult_cow(kelime);
    let kucuk_sapkasiz: Cow<'_, str> = if sapkali_var_mi(kucuk.as_ref()) {
        Cow::Owned(sapkasiz(kucuk.as_ref()))
    } else {
        kucuk
    };
    let has_apo = kucuk_sapkasiz
        .as_bytes()
        .iter()
        .any(|&b| b == b'\'' || b == 0xE2)
        && kucuk_sapkasiz.chars().any(kesme_mi);
    let duz: Cow<'_, str> = if has_apo {
        Cow::Owned(kucuk_sapkasiz.chars().filter(|&c| !kesme_mi(c)).collect())
    } else {
        Cow::Borrowed(kucuk_sapkasiz.as_ref())
    };
    let duz_tiresiz = harf_arasi_tiresiz(duz.as_ref());
    let govde_kaynagi = duz_tiresiz.as_deref().unwrap_or(duz.as_ref());
    let mut v: Vec<Analysis> = Vec::with_capacity(analizler.len() + 2);
    let ekle = |a: Analysis, v: &mut Vec<Analysis>| {
        if !v.iter().any(|b| {
            b.root == a.root && (!POS_KORU || b.pos == a.pos) && b.morphemes == a.morphemes
        }) {
            v.push(a);
        }
    };
    for a in analizler {
        if !v.iter().any(|b| {
            b.root == a.root && (!POS_KORU || b.pos == a.pos) && b.morphemes == a.morphemes
        }) {
            v.push(a.clone());
        }
        if a.pos == Pos::Question {
            ekle(
                Analysis {
                    root: "mi".into(),
                    ..a.clone()
                },
                &mut v,
            );
        }
        if let Some((temel, id, surface)) = sayi_temel_koku(&a.root) {
            let mut morphemes = Vec::with_capacity(a.morphemes.len() + 1);
            morphemes.push(Morpheme {
                id,
                surface: surface.into(),
            });
            morphemes.extend(a.morphemes.iter().cloned());
            ekle(
                Analysis::new(temel.into(), temel.into(), Pos::Numeral, morphemes),
                &mut v,
            );
        }
        if matches!(a.root.as_str(), "camii" | "sanayii" | "bayii") {
            let temel = &a.root[..a.root.len() - 1];
            let mut morphemes = Vec::with_capacity(a.morphemes.len() + 1);
            morphemes.push(Morpheme {
                id: MorphemeId::P3sg,
                surface: "i".into(),
            });
            let mut ek_gezici = a.morphemes.iter();
            if let Some(ilk) = ek_gezici.next() {
                if ilk.id == MorphemeId::P2sg && ilk.surface == "n" {
                    if let Some(ikinci) = ek_gezici.next() {
                        morphemes.push(Morpheme {
                            id: ikinci.id,
                            surface: format!("n{}", ikinci.surface),
                        });
                    } else {
                        morphemes.push(ilk.clone());
                    }
                } else {
                    morphemes.push(ilk.clone());
                }
                morphemes.extend(ek_gezici.cloned());
            }
            ekle(
                Analysis::new(temel.into(), temel.into(), Pos::Noun, morphemes),
                &mut v,
            );
        }
        let has_deriv = a
            .morphemes
            .iter()
            .any(|e| e.id.is_derivational() && !e.surface.is_empty());
        if !has_deriv {
            continue;
        }
        let ek_uz: usize = a.morphemes.iter().map(|e| e.surface.len()).sum();
        let Some(govde) = govde_kaynagi.get(..govde_kaynagi.len().saturating_sub(ek_uz)) else {
            continue;
        };
        let mut onek = String::with_capacity(govde_kaynagi.len());
        onek.push_str(govde);
        let mut guncel_tur = a.pos;
        for (j, e) in a.morphemes.iter().enumerate() {
            guncel_tur = derived_pos_step(guncel_tur, e.id);
            onek.push_str(&e.surface);
            if !e.id.is_derivational() || e.surface.is_empty() {
                continue;
            }
            let mut l = onek.clone();
            if l.ends_with('ğ') {
                l.pop();
                l.push('k');
            }
            let tail = &a.morphemes[j + 1..];
            if !v
                .iter()
                .any(|b| b.root == l && (!POS_KORU || b.pos == guncel_tur) && b.morphemes == tail)
            {
                v.push(Analysis {
                    root: l,
                    dictionary_form: a.dictionary_form.clone(),
                    pos: guncel_tur,
                    morphemes: tail.to_vec(),
                    stem_override: a.stem_override.clone(),
                });
            }
        }
    }
    if !duz.is_empty() && duz.chars().all(char::is_alphabetic) {
        if !v
            .iter()
            .any(|b| b.root == duz.as_ref() && b.morphemes.is_empty())
        {
            let tur = analizler
                .first()
                .map_or(Pos::ProperNoun, Analysis::derived_pos);
            let duz_s = duz.into_owned();
            v.push(Analysis::new(duz_s.clone(), duz_s, tur, Vec::new()));
        }
    } else if v.is_empty() && kelime.chars().any(char::is_alphanumeric) {
        let yedek = match kucuk_sapkasiz.split_once(kesme_mi) {
            Some((on, _)) if !on.is_empty() => on.to_string(),
            _ => duz.into_owned(),
        };
        if !yedek.is_empty() {
            let tur = if yedek.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                Pos::Numeral
            } else {
                Pos::ProperNoun
            };
            v.push(Analysis::new(yedek.clone(), yedek, tur, Vec::new()));
        }
    }
    v
}

/// Seçilen kök analizini UPOS etiketiyle hizalar: önce türemiş son türe (`derived_pos`), bulunamazsa
/// sözlük kök türüne (`pos`) bakar; halihazırda uyumluysa seçilen analizi bozmaz.
#[cfg(any(feature = "ud", test))]
pub(crate) fn upos_uyumlu_sec(k: Analysis, ad: Vec<Analysis>, upos: UposTag) -> Analysis {
    if pos_compatible(k.derived_pos(), upos) {
        k
    } else if let Some(u) = ad
        .iter()
        .find(|a| a.root == k.root && pos_compatible(a.derived_pos(), upos))
    {
        u.clone()
    } else if pos_compatible(k.pos, upos) {
        k
    } else {
        ad.into_iter()
            .find(|a| a.root == k.root && pos_compatible(a.pos, upos))
            .unwrap_or(k)
    }
}

/// Returns `true` iff a lexical [`Pos`] tag is compatible with a Universal Dependencies [`UposTag`].
#[inline]
pub const fn pos_compatible(pos: Pos, upos: UposTag) -> bool {
    match upos {
        UposTag::Noun => matches!(pos, Pos::Noun),
        UposTag::Propn => matches!(pos, Pos::ProperNoun),
        UposTag::Adj => matches!(pos, Pos::Adjective),
        UposTag::Verb | UposTag::Aux => matches!(pos, Pos::Verb),
        UposTag::Adv => matches!(pos, Pos::Adverb),
        UposTag::Pron => matches!(pos, Pos::Pronoun(_)),
        UposTag::Num => matches!(pos, Pos::Numeral),
        UposTag::Adp => matches!(pos, Pos::Postposition),
        UposTag::Cconj | UposTag::Sconj => matches!(pos, Pos::Conjunction),
        UposTag::Det => matches!(pos, Pos::Determiner),
        UposTag::Intj => matches!(pos, Pos::Interjection),
        UposTag::Part => matches!(pos, Pos::Question),
        UposTag::Punct | UposTag::Sym | UposTag::X => false,
    }
}

/// Sözlük türü UPOS etiketiyle uyumlu mu (`kokek_core::tr` uyumluluk yardımcısı).
#[inline]
pub fn tur_uyumlu(t: Pos, upos: &str) -> bool {
    UposTag::parse(upos).is_some_and(|tag| pos_compatible(t, tag))
}
