//! Zero-cost monomorphized matching policy (`MatchPolicy`) unifying exact and ASCII-flexible
//! analysis over zero-copy [`LexiconView`].

use std::borrow::Cow;

use crate::automaton::Analysis;
use crate::lexicon::{Kok, LexiconView, StemHitRef};
use crate::phonology::{
    Baglam, InlineStr24, PrefilterMask, ascii_katla_cow, eslestir, eslestir_ascii_inline,
    esnek_kucult_cow, esnek_uyumlu, kucult_cow, sapkali_mi, sapkali_var_mi, sapkasiz, unlu_mu,
};

/// Compile-time matching policy specialized into exact (`ExactPolicy`) and ASCII-flexible
/// (`AsciiPolicy`) search loops with zero dynamic dispatch.
pub(crate) trait MatchPolicy<'w>: Copy {
    type Surface: Copy;
    type ApostropheCheck;

    const EMPTY_SURFACE: Self::Surface;
    const ALLOW_ASCII_OOV_FALLBACK: bool;
    const ALWAYS_TRY_INVERSE_HARMONY_ABBR: bool;
    const STRICT_CIRCUMFLEX: bool;

    fn normalize_input(word: &str) -> Cow<'_, str>;

    /// Strips circumflexes if needed for prefix matching and returns the last circumflex
    /// character index (if any) so `#111` rejects circumflexes inside suffixes.
    fn prepare_word(input: &str) -> (Cow<'_, str>, Option<usize>);

    fn prepare_apostrophe_check(duz: &str, on: &str) -> Self::ApostropheCheck;
    fn matches_apostrophe(check: &Self::ApostropheCheck, a: &Analysis) -> bool;

    /// Visits every matching `(StemHitRef, remaining_suffix, lazy_ham_root_id)` prefix split of `kelime`.
    fn for_each_prefix_hit<'a, F>(
        lex: LexiconView<'a>,
        kelime: &'w str,
        son_sapka: Option<usize>,
        gecici: Option<&'a Kok>,
        f: F,
    ) where
        F: FnMut(StemHitRef<'a>, &'w str, Option<u32>);

    fn prefilter(b: Baglam, kalan: &'w str) -> PrefilterMask;

    fn match_pattern(
        kalip: &str,
        b: Baglam,
        kalan: &'w str,
    ) -> Option<(usize, Baglam, Self::Surface)>;

    fn surface_as_str(surface: &Self::Surface) -> &str;
    fn materialize(surface: Self::Surface) -> String;
}

/// Exact Turkish orthography policy (Zemberek 0.20.1 parity with asymmetric circumflex matching;
/// zero-copy `&'w str` surfaces).
#[derive(Clone, Copy)]
pub(crate) struct ExactPolicy;

/// Diacritic-tolerant ASCII-flexible policy (stack-allocated `InlineStr24` surfaces, zero heap allocs).
#[derive(Clone, Copy)]
pub(crate) struct AsciiPolicy;

impl<'w> MatchPolicy<'w> for ExactPolicy {
    type Surface = &'w str;
    type ApostropheCheck = (String, String);

    const EMPTY_SURFACE: Self::Surface = "";
    const ALLOW_ASCII_OOV_FALLBACK: bool = false;
    const ALWAYS_TRY_INVERSE_HARMONY_ABBR: bool = false;
    const STRICT_CIRCUMFLEX: bool = true;

    #[inline]
    fn normalize_input(word: &str) -> Cow<'_, str> {
        kucult_cow(word)
    }

    #[inline]
    fn prepare_word(input: &str) -> (Cow<'_, str>, Option<usize>) {
        if input.is_ascii() || !sapkali_var_mi(input) {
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
    fn matches_apostrophe(check: &Self::ApostropheCheck, a: &Analysis) -> bool {
        let ek: usize = a.morphemes.iter().map(|e| e.surface.len()).sum();
        check.0.get(..check.0.len().saturating_sub(ek)) == Some(check.1.as_str())
    }

    #[inline]
    fn for_each_prefix_hit<'a, F>(
        lex: LexiconView<'a>,
        kelime: &'w str,
        son_sapka: Option<usize>,
        gecici: Option<&'a Kok>,
        mut f: F,
    ) where
        F: FnMut(StemHitRef<'a>, &'w str, Option<u32>),
    {
        if let Some(k) = gecici {
            if !k.kok.is_empty()
                && let Some(kalan) = kelime.strip_prefix(k.kok.as_str())
                && !son_sapka.is_some_and(|p| p >= k.kok.chars().count())
            {
                f(StemHitRef::temporary(k), kalan, None);
            }
            return;
        }
        // Hot path: single galloping prefix scan over compiled `KKL1` (`g_prefix2`) with early exit.
        lex.base.prefixes_of(kelime, |bas, sid| {
            // #111: şapkalı harf ekte olamaz (hâlâ ≠ hal+a); kökte şapka sözlükte olmasa da olur.
            if son_sapka.is_some_and(|p| p >= bas.chars().count()) {
                return;
            }
            if let Some(kalan) = kelime.get(bas.len()..) {
                let kalan_ilk_unlu = kalan.chars().next().map(unlu_mu);
                lex.base
                    .for_each_stem_id_search(sid, bas, kalan_ilk_unlu, |hit, ham_diff| {
                        f(hit, kalan, ham_diff)
                    });
            }
        });
        // Optional runtime overlay scan (predicted not-taken when no custom dict is loaded).
        if let Some(ov) = lex.overlay {
            for (harf_idx, (i, _)) in kelime
                .char_indices()
                .skip(1)
                .chain([(kelime.len(), ' ')])
                .enumerate()
            {
                let harf_sayisi = harf_idx + 1;
                if son_sapka.is_some_and(|p| p >= harf_sayisi) {
                    continue;
                }
                let (bas, kalan) = kelime.split_at(i);
                ov.for_each_stem(bas, |hit| f(hit, kalan, None));
            }
        }
    }

    #[inline(always)]
    fn prefilter(b: Baglam, kalan: &'w str) -> PrefilterMask {
        PrefilterMask::exact(b, kalan)
    }

    #[inline(always)]
    fn match_pattern(
        kalip: &str,
        b: Baglam,
        kalan: &'w str,
    ) -> Option<(usize, Baglam, Self::Surface)> {
        let (bayt, b2) = eslestir(kalip, b, kalan)?;
        Some((bayt, b2, &kalan[..bayt]))
    }

    #[inline(always)]
    fn surface_as_str(surface: &Self::Surface) -> &str {
        surface
    }

    #[inline]
    fn materialize(surface: Self::Surface) -> String {
        surface.to_string()
    }
}

impl<'w> MatchPolicy<'w> for AsciiPolicy {
    type Surface = InlineStr24;
    type ApostropheCheck = (usize, usize);

    const EMPTY_SURFACE: Self::Surface = InlineStr24::EMPTY;
    const ALLOW_ASCII_OOV_FALLBACK: bool = true;
    const ALWAYS_TRY_INVERSE_HARMONY_ABBR: bool = true;
    const STRICT_CIRCUMFLEX: bool = false;

    #[inline]
    fn normalize_input(word: &str) -> Cow<'_, str> {
        esnek_kucult_cow(word)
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
    fn matches_apostrophe(check: &Self::ApostropheCheck, a: &Analysis) -> bool {
        let ek_harf: usize = a.morphemes.iter().map(|e| e.surface.chars().count()).sum();
        check.0.saturating_sub(ek_harf) == check.1
    }

    #[inline]
    fn for_each_prefix_hit<'a, F>(
        lex: LexiconView<'a>,
        kelime: &'w str,
        _son_sapka: Option<usize>,
        gecici: Option<&'a Kok>,
        mut f: F,
    ) where
        F: FnMut(StemHitRef<'a>, &'w str, Option<u32>),
    {
        for (i, _) in kelime.char_indices().skip(1).chain([(kelime.len(), ' ')]) {
            let (bas, kalan) = kelime.split_at(i);
            let bas_ascii = ascii_katla_cow(bas);
            if let Some(k) = gecici {
                if ascii_katla_cow(&k.kok).as_ref() == bas_ascii.as_ref()
                    && esnek_uyumlu(bas, &k.kok)
                {
                    f(StemHitRef::temporary(k), kalan, None);
                }
                continue;
            }
            if bas == bas_ascii.as_ref() {
                lex.for_each_stem(bas, |hit| f(hit, kalan, None));
            }
            lex.for_each_ascii_stem_filtered(
                bas_ascii.as_ref(),
                |surf| esnek_uyumlu(bas, surf),
                |hit| f(hit, kalan, None),
            );
        }
    }

    #[inline(always)]
    fn prefilter(b: Baglam, kalan: &'w str) -> PrefilterMask {
        PrefilterMask::ascii(b, kalan)
    }

    #[inline]
    fn match_pattern(
        kalip: &str,
        b: Baglam,
        kalan: &'w str,
    ) -> Option<(usize, Baglam, Self::Surface)> {
        eslestir_ascii_inline(kalip, b, kalan)
    }

    #[inline(always)]
    fn surface_as_str(surface: &Self::Surface) -> &str {
        surface.as_str()
    }

    #[inline]
    fn materialize(surface: Self::Surface) -> String {
        surface.as_str().to_string()
    }
}
