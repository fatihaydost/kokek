//! Smart Turkish dynamic suffixer (`attach()`, `SuffixSpec`, `ApostrophePolicy`) implementing
//! `docs/specs/core-engine.md` §3.3 across numerals, abbreviations, proper nouns, common lexicon
//! words, and OOV lowercase fallbacks.

use std::borrow::Cow;

use crate::automaton::{Durum, MorphemeId};
use crate::error::{KokekError, Result};
use crate::lexicon::{ExtRootFlags, KokRef, LexiconView, Oznitelik, Pos, PronounKind, satir};
use crate::phonology::{
    Baglam, kisaltma_okunusu, kucult, sapkasiz, sayi_okunusu, turkce_buyut_harf,
};

use super::inflect::{
    english_lower_sapkasiz, generate_for_kok_ref, generate_forms, generate_suffix_only,
};

/// Apostrophe insertion policy for [`crate::Analyzer::attach`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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

/// Suffix specification for [`crate::Analyzer::attach`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuffixSpec<'a> {
    pub morphemes: Cow<'a, [MorphemeId]>,
    pub apostrophe: ApostrophePolicy,
    /// Optional explicit POS hint (e.g. `Some(Pos::ProperNoun)` to disambiguate `"Van"` or `"Bolu"`).
    pub pos_hint: Option<Pos>,
}

impl<'a> SuffixSpec<'a> {
    /// Zero-allocation constructor borrowing a slice of canonical [`MorphemeId`] morphemes.
    #[inline]
    pub const fn from_morphemes(morphemes: &'a [MorphemeId]) -> Self {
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
    pub const fn with_pos(mut self, pos: Pos) -> Self {
        self.pos_hint = Some(pos);
        self
    }

    /// Returns the morpheme sequence as a slice.
    #[inline]
    pub fn morphemes(&self) -> &[MorphemeId] {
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

fn parse_morpheme_token(tok: &str) -> Option<MorphemeId> {
    if let Some(id) = MorphemeId::parse(tok)
        && id != MorphemeId::Zero
    {
        return Some(id);
    }
    let lower = kucult(tok);
    match lower.as_str() {
        // Plural
        "lar" | "ler" => Some(MorphemeId::A3pl),
        // Possessive shorthands (`ın`/`in` maps to Gen per spec §3.3)
        "ım" | "im" | "um" | "üm" => Some(MorphemeId::P1sg),
        "sı" | "si" | "su" | "sü" => Some(MorphemeId::P3sg),
        "ımız" | "imiz" | "umuz" | "ümüz" | "mız" | "miz" | "muz" | "müz" => {
            Some(MorphemeId::P1pl)
        }
        "ınız" | "iniz" | "unuz" | "ünüz" | "nız" | "niz" | "nuz" | "nüz" => {
            Some(MorphemeId::P2pl)
        }
        "ları" | "leri" => Some(MorphemeId::P3pl),
        // Cases
        "da" | "de" | "ta" | "te" => Some(MorphemeId::Loc),
        "dan" | "den" | "tan" | "ten" => Some(MorphemeId::Abl),
        "a" | "e" | "ya" | "ye" => Some(MorphemeId::Dat),
        "ı" | "i" | "u" | "ü" | "yı" | "yi" | "yu" | "yü" => Some(MorphemeId::Acc),
        "ın" | "in" | "un" | "ün" | "nın" | "nin" | "nun" | "nün" => Some(MorphemeId::Gen),
        "la" | "le" | "yla" | "yle" => Some(MorphemeId::Ins),
        "ca" | "ce" | "ça" | "çe" => Some(MorphemeId::Equ),
        // Common nominal derivations & copula
        "ki" | "kü" => Some(MorphemeId::Rel),
        "dır" | "dir" | "dur" | "dür" | "tır" | "tir" | "tur" | "tür" => Some(MorphemeId::Cop),
        "lı" | "li" | "lu" | "lü" => Some(MorphemeId::With),
        "sız" | "siz" | "suz" | "süz" => Some(MorphemeId::Without),
        "lık" | "lik" | "luk" | "lük" => Some(MorphemeId::Ness),
        // Case-insensitive canonical ASCII tags (e.g. "loc", "abl", "a3pl", "p1pl")
        _ => parse_canonical_case_insensitive(&lower),
    }
}

fn parse_canonical_case_insensitive(lower: &str) -> Option<MorphemeId> {
    Some(match lower {
        "a1sg" => MorphemeId::A1sg,
        "a2sg" => MorphemeId::A2sg,
        "a3sg" => MorphemeId::A3sg,
        "a1pl" => MorphemeId::A1pl,
        "a2pl" => MorphemeId::A2pl,
        "a3pl" => MorphemeId::A3pl,
        "pnon" => MorphemeId::Pnon,
        "p1sg" => MorphemeId::P1sg,
        "p2sg" => MorphemeId::P2sg,
        "p3sg" => MorphemeId::P3sg,
        "p1pl" => MorphemeId::P1pl,
        "p2pl" => MorphemeId::P2pl,
        "p3pl" => MorphemeId::P3pl,
        "nom" => MorphemeId::Nom,
        "dat" => MorphemeId::Dat,
        "acc" => MorphemeId::Acc,
        "abl" => MorphemeId::Abl,
        "loc" => MorphemeId::Loc,
        "ins" => MorphemeId::Ins,
        "gen" => MorphemeId::Gen,
        "equ" => MorphemeId::Equ,
        "rel" => MorphemeId::Rel,
        "pres" => MorphemeId::Pres,
        "past" => MorphemeId::Past,
        "narr" => MorphemeId::Narr,
        "cond" => MorphemeId::Cond,
        "cop" => MorphemeId::Cop,
        "while" => MorphemeId::While,
        "prog1" => MorphemeId::Prog1,
        "prog2" => MorphemeId::Prog2,
        "aor" => MorphemeId::Aor,
        "fut" => MorphemeId::Fut,
        "opt" => MorphemeId::Opt,
        "desr" => MorphemeId::Desr,
        "neces" => MorphemeId::Neces,
        "neg" => MorphemeId::Neg,
        "caus" => MorphemeId::Caus,
        "pass" => MorphemeId::Pass,
        "able" => MorphemeId::Able,
        "unable" => MorphemeId::Unable,
        "with" => MorphemeId::With,
        "without" => MorphemeId::Without,
        "ness" => MorphemeId::Ness,
        "agt" => MorphemeId::Agt,
        "dim" => MorphemeId::Dim,
        "justlike" => MorphemeId::JustLike,
        "related" => MorphemeId::Related,
        "become" => MorphemeId::Become,
        "acquire" => MorphemeId::Acquire,
        "ly" => MorphemeId::Ly,
        "asif" => MorphemeId::AsIf,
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

fn strip_lookup_key_en(word: &str, stripped: &str) -> Option<String> {
    if !word.contains('I') {
        return None;
    }
    let clean: String = english_lower_sapkasiz(word)
        .chars()
        .filter(|&c| !matches!(c, '.' | '-' | '\'' | '’'))
        .collect();
    (!clean.is_empty() && clean != stripped).then_some(clean)
}

fn for_each_matching_root<'a>(
    lex: LexiconView<'a>,
    stripped: &str,
    en_stripped: Option<&str>,
    mut f: impl FnMut(KokRef<'a>, Option<&'a str>),
) {
    lex.for_each_canonical_root(stripped, &mut f);
    if let Some(en) = en_stripped {
        lex.for_each_canonical_root(en, |kok, vstem| {
            if kok.ext_flags.contains(ExtRootFlags::LOCALE_EN) {
                f(kok, vstem);
            }
        });
    }
}

const COMMON_POS_ORDER: [Pos; 19] = [
    Pos::Noun,
    Pos::Adjective,
    Pos::Pronoun(PronounKind::Personal),
    Pos::Pronoun(PronounKind::Demonstrative),
    Pos::Pronoun(PronounKind::Question),
    Pos::Pronoun(PronounKind::Reflexive),
    Pos::Pronoun(PronounKind::Quantifier),
    Pos::Pronoun(PronounKind::Other),
    Pos::Numeral,
    Pos::Verb,
    Pos::Postposition,
    Pos::Adverb,
    Pos::Question,
    Pos::Conjunction,
    Pos::Interjection,
    Pos::Determiner,
    Pos::Duplicator,
    Pos::ProperNoun,
    Pos::Abbreviation,
];

fn attach_numeral(word: &str, reading: &str, spec: &SuffixSpec<'_>) -> Option<String> {
    let b = Baglam::kokten(reading, false)?;
    let kok = KokRef {
        kok: reading,
        ham: reading,
        okunus: None,
        tur: Pos::Numeral,
        oz: Oznitelik::default(),
        ext_flags: ExtRootFlags::EMPTY,
        zaman: false,
        bilesik_kok: None,
        verified: true,
        root_id: None,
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
        if kok.tur == Pos::Abbreviation && lex_okunus.is_none() {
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
        tur: Pos::Abbreviation,
        oz: Oznitelik {
            ters_uyum,
            ..Oznitelik::default()
        },
        ext_flags: ExtRootFlags::EMPTY,
        zaman: false,
        bilesik_kok: None,
        verified: true,
        root_id: None,
    };
    let suffix = generate_suffix_only(abbr_kok, b, Durum::Kok, morphemes).or_else(|| {
        let fallback_kok = KokRef {
            tur: Pos::ProperNoun,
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
    en_stripped: Option<&str>,
    spec: &SuffixSpec<'_>,
) -> Option<String> {
    let mut prop_okunus: Option<&str> = None;
    let mut prop_kok: &str = norm;
    let mut prop_ters = false;
    let mut prop_no_quote = false;
    let mut found_prop = false;
    let mut primary_noun_checked = false;
    let mut primary_noun_ters = false;

    for_each_matching_root(lex, norm, en_stripped, |kok, _| {
        if kok.tur == Pos::ProperNoun && !found_prop {
            found_prop = true;
            prop_kok = kok.kok;
            prop_okunus = kok.okunus;
            prop_ters = kok.oz.ters_uyum;
            prop_no_quote = kok.ext_flags.contains(ExtRootFlags::NO_QUOTE);
        } else if kok.tur == Pos::Noun && kok.verified && !primary_noun_checked {
            primary_noun_checked = true;
            primary_noun_ters = kok.oz.ters_uyum;
        }
    });

    // Proper names derived from front-harmonic loanwords (e.g. İkbal, Kemal, Hilâl, Hayal)
    // inherit `InverseHarmony` from their primary verified common-noun lexicon entry.
    let ters_uyum = prop_ters || primary_noun_ters;
    let reading = prop_okunus.unwrap_or(prop_kok);
    let b = Baglam::kokten(reading, ters_uyum)?;
    let kok = KokRef {
        kok: prop_kok,
        ham: prop_kok,
        okunus: prop_okunus,
        tur: Pos::ProperNoun,
        oz: Oznitelik {
            ters_uyum,
            ..Oznitelik::default()
        },
        ext_flags: if prop_no_quote {
            ExtRootFlags::NO_QUOTE
        } else {
            ExtRootFlags::EMPTY
        },
        zaman: false,
        bilesik_kok: None,
        verified: true,
        root_id: None,
    };
    let suffix = generate_suffix_only(kok, b, Durum::Kok, spec.morphemes())?;
    Some(join_suffix(
        word,
        &suffix,
        resolve_apostrophe(spec.apostrophe, !prop_no_quote),
    ))
}

fn attach_common_with_apostrophe(
    lex: LexiconView<'_>,
    word: &str,
    norm: &str,
    en_stripped: Option<&str>,
    pos: Pos,
    spec: &SuffixSpec<'_>,
) -> Option<String> {
    let mut chosen: Option<KokRef<'_>> = None;
    for_each_matching_root(lex, norm, en_stripped, |kok, _| {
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

/// Public backend for [`crate::Analyzer::attach`].
pub(crate) fn attach_suffix(lex: LexiconView<'_>, word: &str, spec: &SuffixSpec<'_>) -> String {
    let morphemes = spec.morphemes();
    if word.is_empty() || morphemes.is_empty() {
        return word.to_string();
    }

    // 1. Numeral detection (`1923'te`, `1923'ün`, `5.'si`, `4'ü`, `%50'si`, `10:30'da`).
    if matches!(spec.pos_hint, None | Some(Pos::Numeral))
        && let Some(reading) = sayi_okunusu(word)
        && let Some(res) = attach_numeral(word, &reading, spec)
    {
        return res;
    }

    let stripped = strip_lookup_key(word);
    if stripped.is_empty() {
        return word.to_string();
    }
    let en_stripped = strip_lookup_key_en(word, &stripped);
    let en_ref = en_stripped.as_deref();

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
    for_each_matching_root(lex, &stripped, en_ref, |kok, _| match kok.tur {
        Pos::Abbreviation => has_abbr = true,
        Pos::ProperNoun => has_proper = true,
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
        Some(Pos::Abbreviation) => true,
        None => dotted_abbr || acronym_upper || lex_only_abbr,
        Some(_) => false,
    };
    if is_abbr && let Some(res) = attach_abbreviation(lex, word, &stripped, all_alpha_upper, spec) {
        return res;
    }

    // 3. Proper noun detection (`Tokat'a`, `Zonguldak'a`, `İkbal'e`, `Kemal'de`, `Docker'de`),
    //    plus ALL-CAPS known Turkish words (`TÜRK'e`, `SAAT'te`, `KALP'i`) keeping base unmutated.
    let is_proper = match spec.pos_hint {
        Some(Pos::ProperNoun) => true,
        None => {
            (first_upper && (has_proper || !has_common)) || (alpha_count >= 2 && all_alpha_upper)
        }
        Some(_) => false,
    };
    if is_proper && let Some(res) = attach_proper_noun(lex, word, &stripped, en_ref, spec) {
        return res;
    }

    // 4. Common lexicon word (`saatte`, `kalbi`, `kitabı`, `burnu`, `hakkı`, `anasınıfında`, `suyun`,
    //    plus Title Case `Saatte`, `Kalbi`).
    let pos_candidates: &[Pos] = match &spec.pos_hint {
        Some(p) => std::slice::from_ref(p),
        None => &COMMON_POS_ORDER,
    };
    let force_apos = resolve_apostrophe(spec.apostrophe, false);
    for &pos in pos_candidates {
        if force_apos {
            if let Some(res) =
                attach_common_with_apostrophe(lex, word, &stripped, en_ref, pos, spec)
            {
                return res;
            }
        } else if let Ok(forms) =
            generate_forms(lex, &stripped, pos, morphemes).or_else(|e| match en_ref {
                Some(en) => generate_forms(lex, en, pos, morphemes),
                None => Err(e),
            })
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
