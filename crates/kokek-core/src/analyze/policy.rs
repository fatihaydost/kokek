//! Zero-cost monomorphized matching policy (`MatchPolicy`) unifying exact and ASCII-flexible analysis.

use std::borrow::Cow;

use crate::automaton::Analiz;
use crate::lexicon::{FiilGovde, Govde, Kok, Sozluk};
use crate::phonology::{
    Baglam, InlineStr24, OnEleme, OnElemeAscii, ascii_katla, eslestir, eslestir_ascii_inline,
    esnek_kucult, esnek_uyumlu, kucult, sapkali_mi, sapkasiz,
};

/// Borrowed view of a matched lexicon stem (or temporary OOV root) handed into the DFS loop.
#[derive(Clone, Copy)]
pub(crate) struct StemHit<'a> {
    pub(crate) yuzey: &'a str,
    pub(crate) unlu_ister: Option<bool>,
    pub(crate) degisik_zamir: bool,
    pub(crate) bilesik_govde: bool,
    pub(crate) fiil: FiilGovde,
    pub(crate) kok: &'a Kok,
}

impl<'a> StemHit<'a> {
    #[inline]
    fn from_govde(g: &'a Govde, kok: &'a Kok) -> Self {
        Self {
            yuzey: &g.yuzey,
            unlu_ister: g.unlu_ister,
            degisik_zamir: g.degisik_zamir,
            bilesik_govde: g.bilesik_govde,
            fiil: g.fiil,
            kok,
        }
    }

    #[inline]
    fn temporary(kok: &'a Kok) -> Self {
        Self {
            yuzey: &kok.kok,
            unlu_ister: None,
            degisik_zamir: false,
            bilesik_govde: false,
            fiil: FiilGovde::Yok,
            kok,
        }
    }
}

/// Compile-time matching policy specialized into exact (`ExactPolicy`) and ASCII-flexible
/// (`AsciiPolicy`) search loops with zero dynamic dispatch.
pub(crate) trait MatchPolicy<'w>: Copy {
    type Surface: Copy;
    type Prefilter: Copy;
    type ApostropheCheck;

    const ALLOW_ASCII_OOV_FALLBACK: bool;
    const ALWAYS_TRY_INVERSE_HARMONY_ABBR: bool;

    fn normalize_input(word: &str) -> String;

    /// Strips circumflexes if needed for prefix matching and returns the last circumflex
    /// character index (if any) so `#111` rejects circumflexes inside suffixes.
    fn prepare_word(input: &str) -> (Cow<'_, str>, Option<usize>);

    fn prepare_apostrophe_check(duz: &str, on: &str) -> Self::ApostropheCheck;
    fn matches_apostrophe(check: &Self::ApostropheCheck, a: &Analiz) -> bool;

    fn for_each_stem<F>(sozluk: &Sozluk, bas: &str, gecici: Option<&Kok>, f: F)
    where
        F: FnMut(StemHit<'_>);

    fn prefilter(b: Baglam, kalan: &'w str) -> Self::Prefilter;
    fn prefilter_allows(pf: Self::Prefilter, kalip: &str) -> bool;

    fn match_pattern(
        kalip: &str,
        b: Baglam,
        kalan: &'w str,
    ) -> Option<(usize, Baglam, Self::Surface)>;

    fn materialize(surface: Self::Surface) -> String;
}

/// Exact Turkish orthography policy (100.00% Zemberek 0.17.1 parity; zero-copy `&'w str` surfaces).
#[derive(Clone, Copy)]
pub(crate) struct ExactPolicy;

/// Diacritic-tolerant ASCII-flexible policy (stack-allocated `InlineStr24` surfaces, zero heap allocs).
#[derive(Clone, Copy)]
pub(crate) struct AsciiPolicy;

impl<'w> MatchPolicy<'w> for ExactPolicy {
    type Surface = &'w str;
    type Prefilter = OnEleme;
    type ApostropheCheck = (String, String);

    const ALLOW_ASCII_OOV_FALLBACK: bool = false;
    const ALWAYS_TRY_INVERSE_HARMONY_ABBR: bool = false;

    #[inline]
    fn normalize_input(word: &str) -> String {
        kucult(word)
    }

    #[inline]
    fn prepare_word(input: &str) -> (Cow<'_, str>, Option<usize>) {
        if input.is_ascii() {
            return (Cow::Borrowed(input), None);
        }
        let son_sapka = input
            .chars()
            .enumerate()
            .filter_map(|(i, c)| sapkali_mi(c).then_some(i))
            .last();
        if son_sapka.is_some() {
            (Cow::Owned(sapkasiz(input)), son_sapka)
        } else {
            (Cow::Borrowed(input), None)
        }
    }

    #[inline]
    fn prepare_apostrophe_check(duz: &str, on: &str) -> Self::ApostropheCheck {
        (sapkasiz(duz), sapkasiz(on))
    }

    #[inline]
    fn matches_apostrophe(check: &Self::ApostropheCheck, a: &Analiz) -> bool {
        let ek: usize = a.ekler.iter().map(|e| e.yuzey.len()).sum();
        check.0.get(..check.0.len().saturating_sub(ek)) == Some(check.1.as_str())
    }

    #[inline]
    fn for_each_stem<F>(sozluk: &Sozluk, bas: &str, gecici: Option<&Kok>, mut f: F)
    where
        F: FnMut(StemHit<'_>),
    {
        if let Some(k) = gecici {
            if k.kok == bas {
                f(StemHit::temporary(k));
            }
            return;
        }
        if let Some(gs) = sozluk.govdeler.get(bas) {
            for g in gs {
                f(StemHit::from_govde(g, &sozluk.kokler[g.kok]));
            }
        }
    }

    #[inline]
    fn prefilter(b: Baglam, kalan: &'w str) -> Self::Prefilter {
        OnEleme::new(b, kalan)
    }

    #[inline(always)]
    fn prefilter_allows(pf: Self::Prefilter, kalip: &str) -> bool {
        pf.olabilir(kalip)
    }

    #[inline]
    fn match_pattern(
        kalip: &str,
        b: Baglam,
        kalan: &'w str,
    ) -> Option<(usize, Baglam, Self::Surface)> {
        let (bayt, b2) = eslestir(kalip, b, kalan)?;
        Some((bayt, b2, &kalan[..bayt]))
    }

    #[inline]
    fn materialize(surface: Self::Surface) -> String {
        surface.to_string()
    }
}

impl<'w> MatchPolicy<'w> for AsciiPolicy {
    type Surface = InlineStr24;
    type Prefilter = OnElemeAscii;
    type ApostropheCheck = (usize, usize);

    const ALLOW_ASCII_OOV_FALLBACK: bool = true;
    const ALWAYS_TRY_INVERSE_HARMONY_ABBR: bool = true;

    #[inline]
    fn normalize_input(word: &str) -> String {
        esnek_kucult(word)
    }

    #[inline]
    fn prepare_word(input: &str) -> (Cow<'_, str>, Option<usize>) {
        (Cow::Borrowed(input), None)
    }

    #[inline]
    fn prepare_apostrophe_check(duz: &str, on: &str) -> Self::ApostropheCheck {
        (duz.chars().count(), on.chars().count())
    }

    #[inline]
    fn matches_apostrophe(check: &Self::ApostropheCheck, a: &Analiz) -> bool {
        let ek_harf: usize = a.ekler.iter().map(|e| e.yuzey.chars().count()).sum();
        check.0.saturating_sub(ek_harf) == check.1
    }

    #[inline]
    fn for_each_stem<F>(sozluk: &Sozluk, bas: &str, gecici: Option<&Kok>, mut f: F)
    where
        F: FnMut(StemHit<'_>),
    {
        let bas_ascii = ascii_katla(bas);
        if let Some(k) = gecici {
            if ascii_katla(&k.kok) == bas_ascii && esnek_uyumlu(bas, &k.kok) {
                f(StemHit::temporary(k));
            }
            return;
        }
        if bas == bas_ascii
            && let Some(gs) = sozluk.govdeler.get(bas)
        {
            for g in gs {
                f(StemHit::from_govde(g, &sozluk.kokler[g.kok]));
            }
        }
        if let Some(anahtarlar) = sozluk.ascii_govdeler.get(&bas_ascii) {
            for y in anahtarlar {
                if esnek_uyumlu(bas, y)
                    && let Some(gs) = sozluk.govdeler.get(y)
                {
                    for g in gs {
                        f(StemHit::from_govde(g, &sozluk.kokler[g.kok]));
                    }
                }
            }
        }
    }

    #[inline]
    fn prefilter(b: Baglam, kalan: &'w str) -> Self::Prefilter {
        OnElemeAscii::new(b, kalan)
    }

    #[inline(always)]
    fn prefilter_allows(pf: Self::Prefilter, kalip: &str) -> bool {
        pf.olabilir(kalip)
    }

    #[inline]
    fn match_pattern(
        kalip: &str,
        b: Baglam,
        kalan: &'w str,
    ) -> Option<(usize, Baglam, Self::Surface)> {
        eslestir_ascii_inline(kalip, b, kalan)
    }

    #[inline]
    fn materialize(surface: Self::Surface) -> String {
        surface.as_str().to_string()
    }
}
