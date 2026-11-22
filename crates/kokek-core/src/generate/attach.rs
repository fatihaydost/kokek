//! Smart Turkish dynamic suffixer (`attach()`, `SuffixSpec`, `ApostrophePolicy`) implementing
//! `docs/specs/core-engine.md` §3.3 across numerals, abbreviations, proper nouns, common lexicon
//! words, and OOV lowercase fallbacks.

use std::borrow::Cow;

use crate::automaton::{Durum, EkId};
use crate::error::{KokekError, Result};
use crate::lexicon::{KokRef, LexiconView, Oznitelik, Tur, ZamirTur, satir};
use crate::phonology::{
    Baglam, kisaltma_okunusu, kucult, sapkasiz, sayi_okunusu, turkce_buyut_harf,
};

use super::inflect::{generate_for_kok_ref, generate_forms, generate_suffix_only};

/// Apostrophe insertion policy for [`crate::analyze::Cozumleyici::attach`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ApostrophePolicy {
    /// TDK rules: insert `'` after proper nouns, non-dotted or uppercase dotted abbreviations
    /// (`TBMM'ye`, `T.C.'nin`), and numbers (`1923'te`, `5.'si`); omit for common words (`saatte`, `kalbi`).
    #[default]
    Auto,
    /// Always insert `'` between the input word and the realized suffix chain.
    Always,
    /// Never insert `'` (even after proper nouns, abbreviations, and numbers).
    Never,
}

/// Suffix specification for [`crate::analyze::Cozumleyici::attach`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuffixSpec<'a> {
    pub morphemes: Cow<'a, [EkId]>,
    pub apostrophe: ApostrophePolicy,
    /// Optional explicit POS hint (e.g. `Some(Tur::OzelIsim)` to disambiguate `"Van"` or `"Bolu"`).
    pub pos_hint: Option<Tur>,
}

impl<'a> SuffixSpec<'a> {
    /// Zero-allocation constructor borrowing a slice of canonical [`EkId`] morphemes.
    #[inline]
    pub const fn from_morphemes(morphemes: &'a [EkId]) -> Self {
        Self {
            morphemes: Cow::Borrowed(morphemes),
            apostrophe: ApostrophePolicy::Auto,
            pos_hint: None,
        }
    }

    /// Sets the apostrophe policy (`Auto`, `Always`, or `Never`).
    #[inline]
    pub const fn with_apostrophe(mut self, apostrophe: ApostrophePolicy) -> Self {
        self.apostrophe = apostrophe;
        self
    }

    /// Sets an explicit POS hint for disambiguating homographs (e.g. `"Van"` as proper noun vs noun).
    #[inline]
    pub const fn with_pos(mut self, pos: Tur) -> Self {
        self.pos_hint = Some(pos);
        self
    }

    /// Returns the morpheme sequence as a slice.
    #[inline]
    pub fn morphemes(&self) -> &[EkId] {
        self.morphemes.as_ref()
    }
}

impl SuffixSpec<'static> {
    /// Parses a `+`-separated specification accepting both canonical Zemberek morpheme IDs
    /// (`"Loc"`, `"A3pl+P1pl+Abl"`) and idiomatic Turkish archiphoneme shorthands
    /// (`"da"`, `"de"`, `"dan"`, `"den"`, `"a"`, `"e"`, `"ı"`, `"i"`, `"ın"`, `"in"`, `"la"`,
    /// `"le"`, `"lar"`, `"ler"`, `"ler+imiz+den"`).
    pub fn parse(spec: &str) -> Result<Self> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Ok(Self {
                morphemes: Cow::Owned(Vec::new()),
                apostrophe: ApostrophePolicy::Auto,
                pos_hint: None,
            });
        }
        let mut morphemes = Vec::new();
        for raw_tok in trimmed.split('+') {
            let tok = raw_tok.trim();
            if tok.is_empty() {
                return Err(KokekError::InvalidMorphemeSequence {
                    state: "SuffixSpec",
                    morpheme: raw_tok.to_string(),
                });
            }
            let ek =
                parse_morpheme_token(tok).ok_or_else(|| KokekError::InvalidMorphemeSequence {
                    state: "SuffixSpec",
                    morpheme: tok.to_string(),
                })?;
            morphemes.push(ek);
        }
        Ok(Self {
            morphemes: Cow::Owned(morphemes),
            apostrophe: ApostrophePolicy::Auto,
            pos_hint: None,
        })
    }
}

fn parse_morpheme_token(tok: &str) -> Option<EkId> {
    if let Some(id) = EkId::from_name(tok)
        && id != EkId::Zero
    {
        return Some(id);
    }
    let lower = kucult(tok);
    match lower.as_str() {
        // Plural
        "lar" | "ler" => Some(EkId::A3pl),
        // Possessive shorthands (`ın`/`in` maps to Gen per spec §3.3)
        "ım" | "im" | "um" | "üm" => Some(EkId::P1sg),
        "sı" | "si" | "su" | "sü" => Some(EkId::P3sg),
        "ımız" | "imiz" | "umuz" | "ümüz" | "mız" | "miz" | "muz" | "müz" => Some(EkId::P1pl),
        "ınız" | "iniz" | "unuz" | "ünüz" | "nız" | "niz" | "nuz" | "nüz" => Some(EkId::P2pl),
        "ları" | "leri" => Some(EkId::P3pl),
        // Cases
        "da" | "de" | "ta" | "te" => Some(EkId::Loc),
        "dan" | "den" | "tan" | "ten" => Some(EkId::Abl),
        "a" | "e" | "ya" | "ye" => Some(EkId::Dat),
        "ı" | "i" | "u" | "ü" | "yı" | "yi" | "yu" | "yü" => Some(EkId::Acc),
        "ın" | "in" | "un" | "ün" | "nın" | "nin" | "nun" | "nün" => Some(EkId::Gen),
        "la" | "le" | "yla" | "yle" => Some(EkId::Ins),
        "ca" | "ce" | "ça" | "çe" => Some(EkId::Equ),
        // Common nominal derivations & copula
        "ki" | "kü" => Some(EkId::Rel),
        "dır" | "dir" | "dur" | "dür" | "tır" | "tir" | "tur" | "tür" => Some(EkId::Cop),
        "lı" | "li" | "lu" | "lü" => Some(EkId::With),
        "sız" | "siz" | "suz" | "süz" => Some(EkId::Without),
        "lık" | "lik" | "luk" | "lük" => Some(EkId::Ness),
        // Case-insensitive canonical ASCII tags (e.g. "loc", "abl", "a3pl", "p1pl")
        _ => parse_canonical_case_insensitive(&lower),
    }
}

fn parse_canonical_case_insensitive(lower: &str) -> Option<EkId> {
    Some(match lower {
        "a1sg" => EkId::A1sg,
        "a2sg" => EkId::A2sg,
        "a3sg" => EkId::A3sg,
        "a1pl" => EkId::A1pl,
        "a2pl" => EkId::A2pl,
        "a3pl" => EkId::A3pl,
        "pnon" => EkId::Pnon,
        "p1sg" => EkId::P1sg,
        "p2sg" => EkId::P2sg,
        "p3sg" => EkId::P3sg,
        "p1pl" => EkId::P1pl,
        "p2pl" => EkId::P2pl,
        "p3pl" => EkId::P3pl,
        "nom" => EkId::Nom,
        "dat" => EkId::Dat,
        "acc" => EkId::Acc,
        "abl" => EkId::Abl,
        "loc" => EkId::Loc,
        "ins" => EkId::Ins,
        "gen" => EkId::Gen,
        "equ" => EkId::Equ,
        "rel" => EkId::Rel,
        "pres" => EkId::Pres,
        "past" => EkId::Past,
        "narr" => EkId::Narr,
        "cond" => EkId::Cond,
        "cop" => EkId::Cop,
        "while" => EkId::While,
        "prog1" => EkId::Prog1,
        "prog2" => EkId::Prog2,
        "aor" => EkId::Aor,
        "fut" => EkId::Fut,
        "opt" => EkId::Opt,
        "desr" => EkId::Desr,
        "neces" => EkId::Neces,
        "neg" => EkId::Neg,
        "caus" => EkId::Caus,
        "pass" => EkId::Pass,
        "able" => EkId::Able,
        "unable" => EkId::Unable,
        "with" => EkId::With,
        "without" => EkId::Without,
        "ness" => EkId::Ness,
        "agt" => EkId::Agt,
        "dim" => EkId::Dim,
        "justlike" => EkId::JustLike,
        "related" => EkId::Related,
        "become" => EkId::Become,
        "acquire" => EkId::Acquire,
        "ly" => EkId::Ly,
        "asif" => EkId::AsIf,
        _ => return None,
    })
}

#[inline]
fn resolve_apostrophe(policy: ApostrophePolicy, auto_value: bool) -> bool {
    match policy {
        ApostrophePolicy::Auto => auto_value,
        ApostrophePolicy::Always => true,
        ApostrophePolicy::Never => false,
    }
}

fn join_suffix(word: &str, suffix: &str, use_apostrophe: bool) -> String {
    let mut out = String::with_capacity(word.len() + suffix.len() + usize::from(use_apostrophe));
    out.push_str(word);
    if use_apostrophe && !suffix.is_empty() {
        out.push('\'');
    }
    out.push_str(suffix);
    out
}

fn apply_title_casing(original: &str, generated_lower: &str) -> String {
    let first_upper = original.chars().next().is_some_and(char::is_uppercase);
    if !first_upper {
        return generated_lower.to_string();
    }
    let mut chars = generated_lower.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(generated_lower.len() + 2);
    out.push(turkce_buyut_harf(first));
    out.push_str(chars.as_str());
    out
}

fn strip_lookup_key(word: &str) -> String {
    let stripped: String = kucult(word)
        .chars()
        .filter(|&c| !matches!(c, '.' | '-' | '\'' | '’'))
        .collect();
    sapkasiz(&stripped)
}

const COMMON_POS_ORDER: [Tur; 19] = [
    Tur::Isim,
    Tur::Sifat,
    Tur::Zamir(ZamirTur::Kisi),
    Tur::Zamir(ZamirTur::Isaret),
    Tur::Zamir(ZamirTur::Soru),
    Tur::Zamir(ZamirTur::Donus),
    Tur::Zamir(ZamirTur::Miktar),
    Tur::Zamir(ZamirTur::Diger),
    Tur::Sayi,
    Tur::Fiil,
    Tur::Edat,
    Tur::Zarf,
    Tur::Soru,
    Tur::Baglac,
    Tur::Unlem,
    Tur::Belirleyici,
    Tur::Ikileme,
    Tur::OzelIsim,
    Tur::Kisaltma,
];

fn attach_numeral(word: &str, reading: &str, spec: &SuffixSpec<'_>) -> Option<String> {
    let b = Baglam::kokten(reading, false)?;
    let kok = KokRef {
        kok: reading,
        ham: reading,
        okunus: None,
        tur: Tur::Sayi,
        oz: Oznitelik::default(),
        zaman: false,
        bilesik_kok: None,
        verified: true,
    };
    let morphemes = spec.morphemes();
    let suffix = generate_suffix_only(kok, b, Durum::SayiKok, morphemes)
        .or_else(|| generate_suffix_only(kok, b, Durum::Kok, morphemes))?;
    Some(join_suffix(
        word,
        &suffix,
        resolve_apostrophe(spec.apostrophe, true),
    ))
}

fn attach_abbreviation(
    lex: LexiconView<'_>,
    word: &str,
    stripped: &str,
    all_alpha_upper: bool,
    spec: &SuffixSpec<'_>,
) -> Option<String> {
    let mut lex_okunus: Option<&str> = None;
    let mut ters_uyum = false;
    lex.for_each_canonical_root(stripped, |kok, _| {
        if kok.tur == Tur::Kisaltma && lex_okunus.is_none() {
            lex_okunus = kok.okunus;
            ters_uyum = kok.oz.ters_uyum;
        }
    });
    let guessed;
    let reading: &str = match lex_okunus {
        Some(r) => r,
        None => {
            guessed = kisaltma_okunusu(stripped);
            &guessed
        }
    };
    let b = Baglam::kokten(reading, ters_uyum)?;
    let morphemes = spec.morphemes();
    let abbr_kok = KokRef {
        kok: stripped,
        ham: stripped,
        okunus: Some(reading),
        tur: Tur::Kisaltma,
        oz: Oznitelik {
            ters_uyum,
            ..Oznitelik::default()
        },
        zaman: false,
        bilesik_kok: None,
        verified: true,
    };
    let suffix = generate_suffix_only(abbr_kok, b, Durum::Kok, morphemes).or_else(|| {
        let fallback_kok = KokRef {
            tur: Tur::OzelIsim,
            ..abbr_kok
        };
        generate_suffix_only(fallback_kok, b, Durum::Kok, morphemes)
    })?;
    let auto_apos = !word.ends_with('.') || all_alpha_upper;
    Some(join_suffix(
        word,
        &suffix,
        resolve_apostrophe(spec.apostrophe, auto_apos),
    ))
}

fn attach_proper_noun(
    lex: LexiconView<'_>,
    word: &str,
    norm: &str,
    spec: &SuffixSpec<'_>,
) -> Option<String> {
    let mut prop_okunus: Option<&str> = None;
    let mut prop_ters = false;
    let mut found_prop = false;
    let mut primary_noun_checked = false;
    let mut primary_noun_ters = false;

    lex.for_each_canonical_root(norm, |kok, _| {
        if kok.tur == Tur::OzelIsim && !found_prop {
            found_prop = true;
            prop_okunus = kok.okunus;
            prop_ters = kok.oz.ters_uyum;
        } else if kok.tur == Tur::Isim && kok.verified && !primary_noun_checked {
            primary_noun_checked = true;
            primary_noun_ters = kok.oz.ters_uyum;
        }
    });

    // Proper names derived from front-harmonic loanwords (e.g. İkbal, Kemal, Hilâl, Hayal)
    // inherit `InverseHarmony` from their primary verified common-noun lexicon entry.
    let ters_uyum = prop_ters || primary_noun_ters;
    let reading = prop_okunus.unwrap_or(norm);
    let b = Baglam::kokten(reading, ters_uyum)?;
    let kok = KokRef {
        kok: norm,
        ham: norm,
        okunus: prop_okunus,
        tur: Tur::OzelIsim,
        oz: Oznitelik {
            ters_uyum,
            ..Oznitelik::default()
        },
        zaman: false,
        bilesik_kok: None,
        verified: true,
    };
    let suffix = generate_suffix_only(kok, b, Durum::Kok, spec.morphemes())?;
    Some(join_suffix(
        word,
        &suffix,
        resolve_apostrophe(spec.apostrophe, true),
    ))
}

fn attach_common_with_apostrophe(
    lex: LexiconView<'_>,
    word: &str,
    norm: &str,
    pos: Tur,
    spec: &SuffixSpec<'_>,
) -> Option<String> {
    let mut chosen: Option<KokRef<'_>> = None;
    lex.for_each_canonical_root(norm, |kok, _| {
        if kok.tur == pos && chosen.is_none() {
            chosen = Some(kok);
        }
    });
    let kok = chosen?;
    let reading = kok.okunus.unwrap_or(kok.kok);
    let b = Baglam::kokten(reading, kok.oz.ters_uyum)?;
    let no_mutate = KokRef {
        oz: Oznitelik {
            yumusama: false,
            dusme: false,
            ikizlesme: false,
            ..kok.oz
        },
        ..kok
    };
    let d0 =
        crate::automaton::baslangic_ref(no_mutate, false, false, crate::lexicon::FiilGovde::Yok);
    let suffix = generate_suffix_only(no_mutate, b, d0, spec.morphemes())?;
    Some(join_suffix(word, &suffix, true))
}

/// Public backend for [`crate::analyze::Cozumleyici::attach`].
pub(crate) fn attach_suffix(lex: LexiconView<'_>, word: &str, spec: &SuffixSpec<'_>) -> String {
    let morphemes = spec.morphemes();
    if word.is_empty() || morphemes.is_empty() {
        return word.to_string();
    }

    // 1. Numeral detection (`1923'te`, `1923'ün`, `5.'si`, `4'ü`, `%50'si`, `10:30'da`).
    if matches!(spec.pos_hint, None | Some(Tur::Sayi))
        && let Some(reading) = sayi_okunusu(word)
        && let Some(res) = attach_numeral(word, &reading, spec)
    {
        return res;
    }

    let stripped = strip_lookup_key(word);
    if stripped.is_empty() {
        return word.to_string();
    }

    let mut alpha_count = 0usize;
    let mut all_alpha_upper = true;
    let mut first_upper = false;
    for (idx, c) in word.chars().enumerate() {
        if idx == 0 {
            first_upper = c.is_uppercase();
        }
        if c.is_alphabetic() {
            alpha_count += 1;
            if !c.is_uppercase() {
                all_alpha_upper = false;
            }
        }
    }
    let has_alpha = alpha_count > 0;
    all_alpha_upper = has_alpha && all_alpha_upper;

    let mut has_abbr = false;
    let mut has_proper = false;
    let mut has_common = false;
    lex.for_each_canonical_root(&stripped, |kok, _| match kok.tur {
        Tur::Kisaltma => has_abbr = true,
        Tur::OzelIsim => has_proper = true,
        _ => has_common = true,
    });

    // 2. Abbreviation detection (`TBMM'ye`, `ABD'de`, `BJK'ya`, `T.C.'nin`, `Tübitak'a`, `Dr.'a`).
    //    ALL-CAPS known Turkish words without an abbreviation entry (`TÜRK`, `İKBAL`, `KEMAL`,
    //    `SAAT`, `KART`, `TREN`, `KALP`) bypass letter-by-letter acronym pronunciation.
    let dotted_abbr = word.contains('.') && has_alpha;
    let acronym_upper =
        alpha_count >= 2 && all_alpha_upper && (has_abbr || (!has_common && !has_proper));
    let lex_only_abbr = first_upper && has_abbr && !has_common && !has_proper;
    let is_abbr = match spec.pos_hint {
        Some(Tur::Kisaltma) => true,
        None => dotted_abbr || acronym_upper || lex_only_abbr,
        Some(_) => false,
    };
    if is_abbr && let Some(res) = attach_abbreviation(lex, word, &stripped, all_alpha_upper, spec) {
        return res;
    }

    // 3. Proper noun detection (`Tokat'a`, `Zonguldak'a`, `İkbal'e`, `Kemal'de`, `Docker'de`),
    //    plus ALL-CAPS known Turkish words (`TÜRK'e`, `SAAT'te`, `KALP'i`) keeping base unmutated.
    let is_proper = match spec.pos_hint {
        Some(Tur::OzelIsim) => true,
        None => {
            (first_upper && (has_proper || !has_common)) || (alpha_count >= 2 && all_alpha_upper)
        }
        Some(_) => false,
    };
    if is_proper && let Some(res) = attach_proper_noun(lex, word, &stripped, spec) {
        return res;
    }

    // 4. Common lexicon word (`saatte`, `kalbi`, `kitabı`, `burnu`, `hakkı`, `anasınıfında`, `suyun`,
    //    plus Title Case `Saatte`, `Kalbi`).
    let pos_candidates: &[Tur] = match &spec.pos_hint {
        Some(p) => std::slice::from_ref(p),
        None => &COMMON_POS_ORDER,
    };
    let force_apos = resolve_apostrophe(spec.apostrophe, false);
    for &pos in pos_candidates {
        if force_apos {
            if let Some(res) = attach_common_with_apostrophe(lex, word, &stripped, pos, spec) {
                return res;
            }
        } else if let Ok(forms) = generate_forms(lex, &stripped, pos, morphemes)
            && let Some(first) = forms.into_iter().next()
        {
            if word.contains('-')
                && let Some(suffix) = first.strip_prefix(&stripped)
            {
                return join_suffix(word, suffix, false);
            }
            return apply_title_casing(word, &first);
        }
    }

    // 5. OOV lowercase fallback (`fintek` + `Acc` → `finteği`) using Zemberek attribute inference.
    let dict_line = format!("{stripped} [P:Noun]");
    if let Some(tmp_kok) = satir(&dict_line) {
        let kref = KokRef::from_kok(&tmp_kok, false);
        if force_apos {
            if let Some(b) = Baglam::kokten(kref.okunus.unwrap_or(kref.kok), kref.oz.ters_uyum)
                && let Some(suffix) = generate_suffix_only(kref, b, Durum::Kok, morphemes)
            {
                return join_suffix(word, &suffix, true);
            }
        } else {
            let mut out = Vec::new();
            let mut furthest = None;
            generate_for_kok_ref(kref, None, morphemes, &mut out, &mut furthest);
            if let Some(first) = out.into_iter().next() {
                return apply_title_casing(word, &first);
            }
        }
    }

    word.to_string()
}
