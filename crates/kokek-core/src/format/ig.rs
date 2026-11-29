//! Shared internal inflectional-group (IG) splitter and canonical lemma/stem helpers.
//!
//! Single source of truth powering [`crate::ud::UdFeats`], Oflazer (4 dialects), CoNLL-U (+ MWT
//! splitting), Apertium, UniMorph, Leipzig, and Zemberek default formatting.

use std::ops::Deref;

use crate::automaton::{Analysis, Morpheme, MorphemeId};
use crate::phonology::{kesme_mi, kucult_cow};
use crate::types::{Pos, PronounKind};

/// Flag on [`InflectionalGroup`]: participle IG nominalized by following nominal inflection.
pub(crate) const IG_FLAG_PARTICIPLE_NOMINALIZED: u8 = 1 << 0;

/// Single inflectional group (IG) referencing a contiguous slice of `Analysis::morphemes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InflectionalGroup {
    /// Derivational morpheme that opened this IG (`None` for IG 0; `Some(MorphemeId::Zero)` for
    /// zero-derivation `Adj/Num/Postp -> Noun` or `Nom/Pron/Adj -> Verb` copula).
    pub(crate) derivation: Option<MorphemeId>,
    /// Effective lexical POS of this IG.
    pub(crate) pos: Pos,
    /// Index of the derivational morpheme in `Analysis::morphemes`, or `u16::MAX` if IG 0 / zero.
    pub(crate) deriv_idx: u16,
    /// Start index (inclusive) of this IG's inflectional tail in `Analysis::morphemes`.
    pub(crate) tail_start: u16,
    /// End index (exclusive) of this IG's inflectional tail in `Analysis::morphemes`.
    pub(crate) tail_end: u16,
    /// Auxiliary IG classification bitmask (`IG_FLAG_*`).
    pub(crate) flags: u8,
}

impl InflectionalGroup {
    const EMPTY: Self = Self {
        derivation: None,
        pos: Pos::Noun,
        deriv_idx: u16::MAX,
        tail_start: 0,
        tail_end: 0,
        flags: 0,
    };

    #[inline]
    pub(crate) fn deriv_surface(self, analysis: &Analysis) -> &str {
        if self.deriv_idx == u16::MAX {
            ""
        } else {
            analysis
                .morphemes
                .get(self.deriv_idx as usize)
                .map_or("", |m| m.surface.as_str())
        }
    }

    #[inline]
    pub(crate) fn tail(self, analysis: &Analysis) -> &[Morpheme] {
        let start = (self.tail_start as usize).min(analysis.morphemes.len());
        let end = (self.tail_end as usize)
            .max(start)
            .min(analysis.morphemes.len());
        &analysis.morphemes[start..end]
    }

    /// Returns `true` iff this IG is a zero-derived copula (`Zero -> Verb`).
    #[inline]
    pub(crate) const fn is_zero_copula(self) -> bool {
        matches!(self.derivation, Some(MorphemeId::Zero)) && matches!(self.pos, Pos::Verb)
    }

    /// Total Unicode scalar (`char`) count of all surface morphemes (derivation + tail) in this IG.
    #[inline]
    pub(crate) fn surface_char_len(self, analysis: &Analysis) -> usize {
        let mut len = self.deriv_surface(analysis).chars().count();
        for m in self.tail(analysis) {
            len += m.surface.chars().count();
        }
        len
    }

    /// Appends all surface morphemes (derivation + tail) of this IG into `out`.
    #[inline]
    pub(crate) fn push_surface(self, analysis: &Analysis, out: &mut String) {
        out.push_str(self.deriv_surface(analysis));
        for m in self.tail(analysis) {
            out.push_str(&m.surface);
        }
    }
}

/// Zero-heap inline sequence of [`InflectionalGroup`]s (spills to heap only above 16 IGs).
pub(crate) enum IgSeq {
    Inline {
        buf: [InflectionalGroup; 16],
        len: u8,
    },
    Heap(Vec<InflectionalGroup>),
}

impl IgSeq {
    #[inline]
    fn new(first: InflectionalGroup) -> Self {
        let mut buf = [InflectionalGroup::EMPTY; 16];
        buf[0] = first;
        Self::Inline { buf, len: 1 }
    }

    #[inline]
    fn push(&mut self, ig: InflectionalGroup) {
        match self {
            Self::Inline { buf, len } => {
                let n = *len as usize;
                if n < buf.len() {
                    buf[n] = ig;
                    *len = (n + 1) as u8;
                } else {
                    let mut v = Vec::with_capacity(n + 4);
                    v.extend_from_slice(&buf[..n]);
                    v.push(ig);
                    *self = Self::Heap(v);
                }
            }
            Self::Heap(v) => v.push(ig),
        }
    }

    #[inline]
    fn last_mut(&mut self) -> Option<&mut InflectionalGroup> {
        match self {
            Self::Inline { buf, len } => {
                let n = *len as usize;
                if n > 0 { Some(&mut buf[n - 1]) } else { None }
            }
            Self::Heap(v) => v.last_mut(),
        }
    }
}

impl Deref for IgSeq {
    type Target = [InflectionalGroup];

    #[inline]
    fn deref(&self) -> &[InflectionalGroup] {
        match self {
            Self::Inline { buf, len } => &buf[..(*len as usize)],
            Self::Heap(v) => v.as_slice(),
        }
    }
}

#[inline]
pub(crate) const fn is_agreement(id: MorphemeId) -> bool {
    matches!(
        id,
        MorphemeId::A1sg
            | MorphemeId::A2sg
            | MorphemeId::A3sg
            | MorphemeId::A1pl
            | MorphemeId::A2pl
            | MorphemeId::A3pl
    )
}

#[inline]
pub(crate) const fn is_possessive(id: MorphemeId) -> bool {
    matches!(
        id,
        MorphemeId::Pnon
            | MorphemeId::P1sg
            | MorphemeId::P2sg
            | MorphemeId::P3sg
            | MorphemeId::P1pl
            | MorphemeId::P2pl
            | MorphemeId::P3pl
    )
}

#[inline]
pub(crate) const fn is_case(id: MorphemeId) -> bool {
    matches!(
        id,
        MorphemeId::Nom
            | MorphemeId::Dat
            | MorphemeId::Acc
            | MorphemeId::Abl
            | MorphemeId::Loc
            | MorphemeId::Ins
            | MorphemeId::Gen
            | MorphemeId::Equ
    )
}

#[inline]
pub(crate) const fn is_nominal_inflection(id: MorphemeId) -> bool {
    matches!(
        id,
        MorphemeId::A3pl
            | MorphemeId::P1sg
            | MorphemeId::P2sg
            | MorphemeId::P3sg
            | MorphemeId::P1pl
            | MorphemeId::P2pl
            | MorphemeId::P3pl
            | MorphemeId::Nom
            | MorphemeId::Dat
            | MorphemeId::Acc
            | MorphemeId::Abl
            | MorphemeId::Loc
            | MorphemeId::Ins
            | MorphemeId::Gen
            | MorphemeId::Equ
    )
}

#[inline]
pub(crate) const fn is_verb_stem_deriv(id: MorphemeId) -> bool {
    matches!(
        id,
        MorphemeId::Pass
            | MorphemeId::Caus
            | MorphemeId::Reflex
            | MorphemeId::Recip
            | MorphemeId::Able
            | MorphemeId::EverSince
            | MorphemeId::Repeat
            | MorphemeId::Almost
            | MorphemeId::Hastily
            | MorphemeId::Stay
            | MorphemeId::Start
    )
}

#[inline]
pub(crate) const fn is_lexical_derivation(id: MorphemeId) -> bool {
    matches!(
        id,
        MorphemeId::Dim
            | MorphemeId::Ness
            | MorphemeId::With
            | MorphemeId::Without
            | MorphemeId::Related
            | MorphemeId::JustLike
            | MorphemeId::Agt
            | MorphemeId::Become
            | MorphemeId::Acquire
            | MorphemeId::Ly
            | MorphemeId::FitFor
    )
}

#[inline]
pub(crate) const fn is_participle(id: MorphemeId) -> bool {
    matches!(
        id,
        MorphemeId::PresPart
            | MorphemeId::PastPart
            | MorphemeId::NarrPart
            | MorphemeId::FutPart
            | MorphemeId::AorPart
            | MorphemeId::FeelLike
    )
}

#[inline]
pub(crate) const fn is_vnoun(id: MorphemeId) -> bool {
    matches!(
        id,
        MorphemeId::Inf1
            | MorphemeId::Inf2
            | MorphemeId::Inf3
            | MorphemeId::ActOf
            | MorphemeId::NotState
    )
}

#[inline]
pub(crate) const fn is_converb(id: MorphemeId) -> bool {
    matches!(
        id,
        MorphemeId::ByDoingSo
            | MorphemeId::While
            | MorphemeId::When
            | MorphemeId::SinceDoingSo
            | MorphemeId::AsLongAs
            | MorphemeId::AfterDoingSo
            | MorphemeId::Adamantly
            | MorphemeId::AsIf
            | MorphemeId::WithoutHavingDoneSo
            | MorphemeId::WithoutBeingAbleToHaveDoneSo
    )
}

#[inline]
pub(crate) const fn is_primary_tam(id: MorphemeId) -> bool {
    matches!(
        id,
        MorphemeId::Pres
            | MorphemeId::Past
            | MorphemeId::Narr
            | MorphemeId::Cond
            | MorphemeId::Prog1
            | MorphemeId::Prog2
            | MorphemeId::Aor
            | MorphemeId::Fut
            | MorphemeId::Opt
            | MorphemeId::Desr
            | MorphemeId::Neces
    )
}

/// Splits an [`Analysis`] into its ordered sequence of inflectional groups (IGs), reconstructing
/// zero-derivation boundaries (`Adj/Num/Postp -> Noun` and `Non-Verb -> Verb` copula).
pub(crate) fn split_inflectional_groups(analysis: &Analysis) -> IgSeq {
    let mut seq = IgSeq::new(InflectionalGroup {
        derivation: None,
        pos: analysis.pos,
        deriv_idx: u16::MAX,
        tail_start: 0,
        tail_end: 0,
        flags: 0,
    });

    let morphemes = &analysis.morphemes;
    for (i, m) in morphemes.iter().enumerate() {
        let i_u16 = (i.min(u16::MAX as usize - 1)) as u16;
        let next_u16 = ((i + 1).min(u16::MAX as usize - 1)) as u16;
        let id = m.id;
        let cur = seq.last().copied().unwrap_or(InflectionalGroup::EMPTY);
        let cur_pos = cur.pos;
        let cur_tail = cur.tail(analysis);

        // 1. Verbal stem derivations (`Caus`, `Pass`, `Able`, postverbials, etc.).
        if is_verb_stem_deriv(id) {
            seq.push(InflectionalGroup {
                derivation: Some(id),
                pos: Pos::Verb,
                deriv_idx: i_u16,
                tail_start: next_u16,
                tail_end: next_u16,
                flags: 0,
            });
            continue;
        }

        // 2. Denominal / deadjectival derivations.
        match id {
            MorphemeId::Become | MorphemeId::Acquire => {
                seq.push(InflectionalGroup {
                    derivation: Some(id),
                    pos: Pos::Verb,
                    deriv_idx: i_u16,
                    tail_start: next_u16,
                    tail_end: next_u16,
                    flags: 0,
                });
                continue;
            }
            MorphemeId::Ness | MorphemeId::Dim => {
                seq.push(InflectionalGroup {
                    derivation: Some(id),
                    pos: Pos::Noun,
                    deriv_idx: i_u16,
                    tail_start: next_u16,
                    tail_end: next_u16,
                    flags: 0,
                });
                continue;
            }
            MorphemeId::Agt => {
                let target = if cur_pos == Pos::Verb {
                    Pos::Adjective
                } else {
                    Pos::Noun
                };
                seq.push(InflectionalGroup {
                    derivation: Some(id),
                    pos: target,
                    deriv_idx: i_u16,
                    tail_start: next_u16,
                    tail_end: next_u16,
                    flags: 0,
                });
                continue;
            }
            MorphemeId::With
            | MorphemeId::Without
            | MorphemeId::JustLike
            | MorphemeId::Related
            | MorphemeId::FitFor => {
                seq.push(InflectionalGroup {
                    derivation: Some(id),
                    pos: Pos::Adjective,
                    deriv_idx: i_u16,
                    tail_start: next_u16,
                    tail_end: next_u16,
                    flags: 0,
                });
                continue;
            }
            MorphemeId::Ly | MorphemeId::AsIf => {
                seq.push(InflectionalGroup {
                    derivation: Some(id),
                    pos: Pos::Adverb,
                    deriv_idx: i_u16,
                    tail_start: next_u16,
                    tail_end: next_u16,
                    flags: 0,
                });
                continue;
            }
            MorphemeId::Rel => {
                let after_gen = cur_tail.last().is_some_and(|pm| pm.id == MorphemeId::Gen);
                let target = if after_gen {
                    Pos::Pronoun(PronounKind::Other)
                } else {
                    Pos::Adjective
                };
                seq.push(InflectionalGroup {
                    derivation: Some(id),
                    pos: target,
                    deriv_idx: i_u16,
                    tail_start: next_u16,
                    tail_end: next_u16,
                    flags: 0,
                });
                continue;
            }
            _ => {}
        }

        // 3. Deverbal verbal nouns.
        if is_vnoun(id) {
            seq.push(InflectionalGroup {
                derivation: Some(id),
                pos: Pos::Noun,
                deriv_idx: i_u16,
                tail_start: next_u16,
                tail_end: next_u16,
                flags: 0,
            });
            continue;
        }

        // 4. Deverbal participles.
        if is_participle(id) {
            let next_is_nom = morphemes
                .get(i + 1)
                .is_some_and(|nm| is_nominal_inflection(nm.id));
            let (target, flags) = if next_is_nom {
                (Pos::Noun, IG_FLAG_PARTICIPLE_NOMINALIZED)
            } else {
                (Pos::Adjective, 0)
            };
            seq.push(InflectionalGroup {
                derivation: Some(id),
                pos: target,
                deriv_idx: i_u16,
                tail_start: next_u16,
                tail_end: next_u16,
                flags,
            });
            continue;
        }

        // 5. Deverbal converbs (`While` on a non-verb passes through `Zero -> Verb` first).
        if id == MorphemeId::While {
            if cur_pos != Pos::Verb {
                seq.push(InflectionalGroup {
                    derivation: Some(MorphemeId::Zero),
                    pos: Pos::Verb,
                    deriv_idx: u16::MAX,
                    tail_start: i_u16,
                    tail_end: i_u16,
                    flags: 0,
                });
            }
            seq.push(InflectionalGroup {
                derivation: Some(MorphemeId::While),
                pos: Pos::Adverb,
                deriv_idx: i_u16,
                tail_start: next_u16,
                tail_end: next_u16,
                flags: 0,
            });
            continue;
        }
        if is_converb(id) {
            seq.push(InflectionalGroup {
                derivation: Some(id),
                pos: Pos::Adverb,
                deriv_idx: i_u16,
                tail_start: next_u16,
                tail_end: next_u16,
                flags: 0,
            });
            continue;
        }

        // 6. Zero-derived nominal/adjectival/pronominal copula (`Zero -> Verb`).
        let is_copular_start = cur_pos != Pos::Verb
            && cur_pos != Pos::Question
            && (matches!(
                id,
                MorphemeId::Past
                    | MorphemeId::Narr
                    | MorphemeId::Cond
                    | MorphemeId::Cop
                    | MorphemeId::A1sg
                    | MorphemeId::A2sg
                    | MorphemeId::A1pl
                    | MorphemeId::A2pl
            ) || (id == MorphemeId::A3pl
                && cur_tail.iter().any(|pm| {
                    is_case(pm.id) || is_possessive(pm.id) || pm.id == MorphemeId::A3pl
                })));
        if is_copular_start {
            seq.push(InflectionalGroup {
                derivation: Some(MorphemeId::Zero),
                pos: Pos::Verb,
                deriv_idx: u16::MAX,
                tail_start: i_u16,
                tail_end: next_u16,
                flags: 0,
            });
            continue;
        }

        // 7. Zero-derived substantivization (`Adj / Num / Postp -> Noun`).
        if matches!(cur_pos, Pos::Adjective | Pos::Numeral | Pos::Postposition)
            && is_nominal_inflection(id)
        {
            seq.push(InflectionalGroup {
                derivation: Some(MorphemeId::Zero),
                pos: Pos::Noun,
                deriv_idx: u16::MAX,
                tail_start: i_u16,
                tail_end: next_u16,
                flags: 0,
            });
            continue;
        }

        // 8. Inflectional morpheme staying inside the current IG.
        if let Some(last) = seq.last_mut() {
            last.tail_end = next_u16;
        }
    }

    seq
}

/// Returns `true` iff `analysis` represents the auxiliary verb `imek` (`root == "i"`).
#[inline]
pub(crate) fn is_imek(analysis: &Analysis) -> bool {
    analysis.pos == Pos::Verb && analysis.root == "i"
}

/// Returns `true` iff `analysis` represents the negative auxiliary `değil`.
#[inline]
pub(crate) fn is_degil(analysis: &Analysis) -> bool {
    analysis.pos == Pos::Verb && analysis.root == "değil"
}

/// Appends the Turkish infinitive suffix (`-mak` / `-mek`) to a verbal stem.
pub(crate) fn append_infinitive(stem: &str, out: &mut String) {
    out.push_str(stem);
    if stem == "değil" {
        return;
    }
    for c in stem.chars().rev() {
        match c {
            'e' | 'i' | 'ö' | 'ü' | 'î' => {
                out.push_str("mek");
                return;
            }
            'a' | 'ı' | 'o' | 'u' | 'â' | 'û' => {
                out.push_str("mak");
                return;
            }
            _ => {}
        }
    }
    out.push_str("mak");
}

/// Turkish uppercase conversion for a single character.
#[inline]
fn tr_upper_char(c: char) -> char {
    match c {
        'i' => 'İ',
        'ı' => 'I',
        'ç' => 'Ç',
        'ğ' => 'Ğ',
        'ö' => 'Ö',
        'ş' => 'Ş',
        'ü' => 'Ü',
        'â' => 'Â',
        'î' => 'Î',
        'û' => 'Û',
        c if c.is_ascii_lowercase() => c.to_ascii_uppercase(),
        _ => c,
    }
}

/// Turkish titlecase (`ankara` -> `Ankara`, `istanbul` -> `İstanbul`).
fn tr_titlecase(s: &str) -> String {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(tr_upper_char(first));
    out.push_str(chars.as_str());
    out
}

/// Turkish uppercase (`tbmm` -> `TBMM`, `abd` -> `ABD`).
fn tr_uppercase(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(tr_upper_char(c));
    }
    out
}

/// Resolves the canonical unmutated root/lemma of `analysis`, recovering proper-noun or
/// abbreviation casing from `surface` when `preserve_prop_case` is `true`.
pub(crate) fn resolve_root_lemma(
    analysis: &Analysis,
    surface: &str,
    preserve_prop_case: bool,
) -> String {
    if analysis.pos == Pos::Verb || !preserve_prop_case {
        return analysis.root.clone();
    }
    match analysis.pos {
        Pos::ProperNoun | Pos::Abbreviation => {
            // 1. Prefer the exact prefix before an apostrophe when it matches case-insensitively.
            if let Some(pos) = surface.find(kesme_mi) {
                let prefix = &surface[..pos];
                let clean: String = prefix.chars().filter(|&c| c != '.').collect();
                if !prefix.is_empty()
                    && (kucult_cow(&clean).as_ref() == analysis.root
                        || kucult_cow(&clean).as_ref() == analysis.dictionary_form
                        || clean.eq_ignore_ascii_case(&analysis.root))
                {
                    return prefix.to_string();
                }
            }
            // 2. If the surface starts with uppercase and its prefix matches the root char count,
            //    preserve the surface prefix casing (e.g. `Ankara`, `TBMM`, `OpenAI`).
            let root_chars = analysis.root.chars().count();
            if surface.chars().next().is_some_and(char::is_uppercase) {
                let end_byte = surface
                    .char_indices()
                    .nth(root_chars)
                    .map_or(surface.len(), |(idx, _)| idx);
                let prefix = &surface[..end_byte];
                if kucult_cow(prefix).as_ref() == analysis.root
                    || kucult_cow(prefix).as_ref() == analysis.dictionary_form
                    || prefix.eq_ignore_ascii_case(&analysis.root)
                {
                    return prefix.to_string();
                }
            }
            // 3. Fallback: uppercase for abbreviations, Turkish titlecase for proper nouns.
            if analysis.pos == Pos::Abbreviation {
                tr_uppercase(&analysis.root)
            } else {
                tr_titlecase(&analysis.root)
            }
        }
        _ => analysis.root.clone(),
    }
}

/// Returns the UTF-8 byte offset `cut > 0` that strips exactly `tail_chars` trailing Unicode
/// scalar values from `form`, or `None` if `tail_chars == 0` or `tail_chars >= form.chars().count()`.
///
/// Using character counts rather than UTF-8 byte lengths keeps slicing exact when uppercase
/// Turkish `I` (1 B) <-> `ı` (2 B), `İ` (2 B) <-> `i` (1 B), or `Flexible` ASCII-folded forms
/// differ in byte width from canonical lowercase morpheme surfaces.
#[inline]
pub(crate) fn tail_char_cut(form: &str, tail_chars: usize) -> Option<usize> {
    if tail_chars == 0 {
        return None;
    }
    form.char_indices()
        .rev()
        .nth(tail_chars - 1)
        .map(|(idx, _)| idx)
        .filter(|&cut| cut > 0)
}

/// Extracts the realized surface stem of `analysis` from `surface` by stripping the trailing
/// suffix morphemes (plus any apostrophe immediately preceding the suffix chain).
pub(crate) fn extract_surface_stem<'a>(analysis: &'a Analysis, surface: &'a str) -> &'a str {
    let suffix_chars: usize = analysis
        .morphemes
        .iter()
        .map(|m| m.surface.chars().count())
        .sum();
    if suffix_chars == 0 {
        return surface;
    }
    if let Some(cut) = tail_char_cut(surface, suffix_chars) {
        let stem = &surface[..cut];
        return stem.trim_end_matches(kesme_mi);
    }
    // Fallback when surface and suffix char lengths differ (e.g., apostrophe/contraction mismatch).
    if let Some(pos) = surface.find(kesme_mi) {
        return &surface[..pos];
    }
    &analysis.root
}

/// Returns `true` iff a bare verbal IG (no TAM, no `değil`/`imek`, not `Zero`-copula, final IG)
/// represents an implicit imperative (`gel`, `gelme`, `okut`, `gelin`, `gelsin`).
#[inline]
pub(crate) fn is_implicit_imperative(
    analysis: &Analysis,
    ig: InflectionalGroup,
    is_last_group: bool,
) -> bool {
    if !is_last_group || ig.pos != Pos::Verb || ig.is_zero_copula() {
        return false;
    }
    if is_degil(analysis) || is_imek(analysis) {
        return false;
    }
    let tail = ig.tail(analysis);
    !tail
        .iter()
        .any(|m| is_primary_tam(m.id) || m.id == MorphemeId::Cop)
}

/// Returns the implicit person/number agreement for a personal pronoun root (`ben` -> `A1sg`, etc.).
#[inline]
pub(crate) fn pronoun_implicit_agreement(root: &str) -> MorphemeId {
    match root {
        "ben" => MorphemeId::A1sg,
        "sen" => MorphemeId::A2sg,
        "biz" => MorphemeId::A1pl,
        "siz" => MorphemeId::A2pl,
        _ => MorphemeId::A3sg,
    }
}

/// Checks if a verbal tail has an explicit person/number agreement morpheme.
#[inline]
pub(crate) fn tail_has_agreement(tail: &[Morpheme]) -> bool {
    tail.iter().any(|m| is_agreement(m.id))
}
