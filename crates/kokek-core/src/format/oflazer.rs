//! Strict Kemal Oflazer (4 research dialects) and Zemberek default morphological formatters.
//!
//! Powered by the shared internal IG splitter (`format::ig`).

use std::fmt;

use crate::automaton::{Analysis, Morpheme, MorphemeId};
use crate::types::{Pos, PronounKind};

use super::ig::{
    InflectionalGroup, append_infinitive, extract_surface_stem, is_agreement, is_case, is_degil,
    is_imek, is_implicit_imperative, is_possessive, is_primary_tam, is_verb_stem_deriv,
    pronoun_implicit_agreement, resolve_root_lemma, split_inflectional_groups, tail_has_agreement,
};

/// Strict Kemal Oflazer morphological output dialect profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum OflazerDialect {
    /// METU-Sabancı Treebank (2003): `Adv` label, capitalized `Prop`, copula IG split
    /// (`kitap+Noun+A3sg+Pnon+Nom^DB+Adj+Without`).
    MetuSabanci,
    /// Classic Oflazer (1994): `Adverb` label, 3-participle folding (`NarrPart -> PastPart`,
    /// `AorPart -> PresPart`), copula IG split.
    Oflazer94,
    /// Haşim Sak (2008/2011) disambiguator conventions: lowercase roots, `Adv` label, flat
    /// compound tenses (`ağla+Verb+Pos+Fut+Past+A3sg`).
    Sak2008,
    /// Starlang / KeNet / Turkish PropBank / FrameNet uppercase tags (`kitap+NOUN+A3PL+P1PL+ABL`).
    StarlangUpper,
}

#[inline]
fn write_tag(out: &mut dyn fmt::Write, raw: &str, upper: bool) -> fmt::Result {
    if upper {
        for b in raw.bytes() {
            out.write_str(std::str::from_utf8(&[b.to_ascii_uppercase()]).unwrap_or(""))?;
        }
        Ok(())
    } else {
        out.write_str(raw)
    }
}

#[inline]
fn pos_short(pos: Pos, dialect: OflazerDialect) -> &'static str {
    match pos {
        Pos::Noun | Pos::ProperNoun | Pos::Abbreviation => "Noun",
        Pos::Pronoun(_) => "Pron",
        Pos::Verb => "Verb",
        Pos::Adjective => "Adj",
        Pos::Numeral => "Num",
        Pos::Adverb => {
            if dialect == OflazerDialect::Oflazer94 {
                "Adverb"
            } else {
                "Adv"
            }
        }
        Pos::Postposition => "Postp",
        Pos::Question => "Ques",
        Pos::Conjunction => "Conj",
        Pos::Interjection => "Interj",
        Pos::Determiner => "Det",
        Pos::Duplicator => "Dup",
    }
}

#[inline]
fn secondary_pos_tag(analysis: &Analysis, dialect: OflazerDialect) -> Option<&'static str> {
    match analysis.pos {
        Pos::ProperNoun | Pos::Abbreviation => Some("Prop"),
        Pos::Pronoun(kind) => match kind {
            PronounKind::Personal => Some(if dialect == OflazerDialect::StarlangUpper {
                "Pers"
            } else {
                "PersP"
            }),
            PronounKind::Demonstrative => Some("DemonsP"),
            PronounKind::Question => Some("QuesP"),
            PronounKind::Reflexive => Some("ReflexP"),
            PronounKind::Quantifier => Some("QuantP"),
            PronounKind::Other => None,
        },
        Pos::Numeral => {
            if analysis.root.ends_with('.') {
                Some("Ord")
            } else if let Some((_, id, _)) = crate::ud::sayi_temel_koku(&analysis.root) {
                match id {
                    MorphemeId::Dist => Some("Distrib"),
                    MorphemeId::Ord => Some("Ord"),
                    _ => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

#[inline]
fn deriv_tag(id: MorphemeId, dialect: OflazerDialect) -> &'static str {
    match dialect {
        OflazerDialect::Oflazer94 => match id {
            MorphemeId::NarrPart => "PastPart",
            MorphemeId::AorPart => "PresPart",
            _ => id.as_str(),
        },
        OflazerDialect::StarlangUpper => match id {
            MorphemeId::NotState => "NotAbleState",
            _ => id.as_str(),
        },
        OflazerDialect::MetuSabanci | OflazerDialect::Sak2008 => id.as_str(),
    }
}

/// Formats `analysis` in strict Kemal Oflazer notation under `dialect`.
pub(crate) fn write_oflazer(
    analysis: &Analysis,
    surface: &str,
    dialect: OflazerDialect,
    out: &mut dyn fmt::Write,
) -> fmt::Result {
    let upper = dialect == OflazerDialect::StarlangUpper;
    let preserve_case = dialect != OflazerDialect::Sak2008;
    let lemma = resolve_root_lemma(analysis, surface, preserve_case);
    out.write_str(&lemma)?;

    let igs = split_inflectional_groups(analysis);
    let gc = igs.len();

    for (g, &ig) in igs.iter().enumerate() {
        let next_deriv = igs.get(g + 1).and_then(|next| next.derivation);
        let is_last = g + 1 == gc;
        let effective_pos;

        if g == 0 {
            effective_pos = ig.pos;
            out.write_char('+')?;
            write_tag(out, pos_short(effective_pos, dialect), upper)?;
            if let Some(sec) = secondary_pos_tag(analysis, dialect) {
                out.write_char('+')?;
                write_tag(out, sec, upper)?;
            }
        } else {
            let deriv = ig.derivation.unwrap_or(MorphemeId::Zero);
            if deriv == MorphemeId::WithoutBeingAbleToHaveDoneSo
                && dialect != OflazerDialect::StarlangUpper
            {
                out.write_str("^DB+")?;
                write_tag(out, "Verb", upper)?;
                out.write_char('+')?;
                write_tag(out, "Able", upper)?;
                out.write_char('+')?;
                write_tag(out, "Neg", upper)?;
                out.write_str("^DB+")?;
                write_tag(out, pos_short(Pos::Adverb, dialect), upper)?;
                out.write_char('+')?;
                write_tag(out, "WithoutHavingDoneSo", upper)?;
                continue;
            }
            effective_pos = write_deriv_header(out, deriv, ig.pos, dialect, upper)?;
        }

        let tail = ig.tail(analysis);
        match effective_pos {
            Pos::Noun | Pos::ProperNoun | Pos::Abbreviation => {
                write_nominal_tail(out, tail, MorphemeId::A3sg, upper)?;
            }
            Pos::Pronoun(kind) => {
                let default_agr = if g == 0 && kind == PronounKind::Personal {
                    pronoun_implicit_agreement(&analysis.root)
                } else {
                    MorphemeId::A3sg
                };
                write_nominal_tail(out, tail, default_agr, upper)?;
            }
            Pos::Verb => {
                write_verbal_tail(
                    out, analysis, ig, g, is_last, tail, next_deriv, dialect, upper,
                )?;
            }
            _ => {
                for m in tail {
                    out.write_char('+')?;
                    write_tag(out, m.id.as_str(), upper)?;
                }
            }
        }
    }

    Ok(())
}

fn write_deriv_header(
    out: &mut dyn fmt::Write,
    deriv: MorphemeId,
    target_pos: Pos,
    dialect: OflazerDialect,
    upper: bool,
) -> Result<Pos, fmt::Error> {
    let expand = matches!(
        dialect,
        OflazerDialect::Oflazer94 | OflazerDialect::MetuSabanci
    );

    if expand
        && target_pos == Pos::Noun
        && matches!(deriv, MorphemeId::PresPart | MorphemeId::NarrPart)
    {
        out.write_str("^DB+")?;
        write_tag(out, "Adj", upper)?;
        out.write_char('+')?;
        write_tag(out, deriv_tag(deriv, dialect), upper)?;
        out.write_str("^DB+")?;
        write_tag(out, "Noun", upper)?;
        out.write_char('+')?;
        write_tag(out, "Zero", upper)?;
        return Ok(Pos::Noun);
    }

    if expand && matches!(target_pos, Pos::Pronoun(_)) && deriv == MorphemeId::Rel {
        out.write_str("^DB+")?;
        write_tag(out, "Noun", upper)?;
        out.write_char('+')?;
        write_tag(out, "Rel", upper)?;
        return Ok(Pos::Noun);
    }

    out.write_str("^DB+")?;
    write_tag(out, pos_short(target_pos, dialect), upper)?;
    out.write_char('+')?;
    let label = if deriv == MorphemeId::Zero {
        "Zero"
    } else {
        deriv_tag(deriv, dialect)
    };
    write_tag(out, label, upper)?;
    Ok(target_pos)
}

fn write_nominal_tail(
    out: &mut dyn fmt::Write,
    tail: &[Morpheme],
    default_agr: MorphemeId,
    upper: bool,
) -> fmt::Result {
    let mut idx = 0usize;
    if let Some(m) = tail.get(idx) {
        if is_agreement(m.id) {
            out.write_char('+')?;
            write_tag(out, m.id.as_str(), upper)?;
            idx += 1;
        } else {
            out.write_char('+')?;
            write_tag(out, default_agr.as_str(), upper)?;
        }
    } else {
        out.write_char('+')?;
        write_tag(out, default_agr.as_str(), upper)?;
    }

    if let Some(m) = tail.get(idx) {
        if is_possessive(m.id) {
            out.write_char('+')?;
            write_tag(out, m.id.as_str(), upper)?;
            idx += 1;
        } else {
            out.write_char('+')?;
            write_tag(out, "Pnon", upper)?;
        }
    } else {
        out.write_char('+')?;
        write_tag(out, "Pnon", upper)?;
    }

    if let Some(m) = tail.get(idx) {
        if is_case(m.id) {
            out.write_char('+')?;
            write_tag(out, m.id.as_str(), upper)?;
            idx += 1;
        } else {
            out.write_char('+')?;
            write_tag(out, "Nom", upper)?;
        }
    } else {
        out.write_char('+')?;
        write_tag(out, "Nom", upper)?;
    }

    for m in &tail[idx..] {
        out.write_char('+')?;
        write_tag(out, m.id.as_str(), upper)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_verbal_tail(
    out: &mut dyn fmt::Write,
    analysis: &Analysis,
    ig: InflectionalGroup,
    group_idx: usize,
    is_last: bool,
    tail: &[Morpheme],
    next_deriv: Option<MorphemeId>,
    dialect: OflazerDialect,
    upper: bool,
) -> fmt::Result {
    let degil = group_idx == 0 && is_degil(analysis);
    let imek = group_idx == 0 && is_imek(analysis);
    let zero_cop = ig.is_zero_copula();

    let mut idx = 0usize;
    let mut handled_pol = false;
    if let Some(first) = tail.first() {
        if first.id == MorphemeId::Unable {
            out.write_str("^DB+")?;
            write_tag(out, "Verb", upper)?;
            out.write_char('+')?;
            write_tag(out, "Able", upper)?;
            out.write_char('+')?;
            write_tag(out, "Neg", upper)?;
            idx = 1;
            handled_pol = true;
        } else if first.id == MorphemeId::Neg {
            if !degil || dialect == OflazerDialect::StarlangUpper {
                out.write_char('+')?;
                write_tag(out, "Neg", upper)?;
            }
            idx = 1;
            handled_pol = true;
        }
    }

    if !handled_pol && !degil && !imek && !zero_cop {
        let next_continues_stem = next_deriv.is_some_and(|nd| {
            is_verb_stem_deriv(nd)
                || (nd == MorphemeId::WithoutBeingAbleToHaveDoneSo
                    && dialect != OflazerDialect::StarlangUpper)
        });
        if !next_continues_stem {
            out.write_char('+')?;
            write_tag(out, "Pos", upper)?;
        }
    }

    let rem = &tail[idx..];

    // Reconstruct implicit `Pres` on copular `değil` / `Zero -> Verb` when no overt tense appears.
    let needs_pres = (degil || zero_cop)
        && !rem.iter().any(|m| {
            matches!(
                m.id,
                MorphemeId::Pres | MorphemeId::Past | MorphemeId::Narr | MorphemeId::Cond
            )
        })
        && (is_last || !rem.is_empty());

    // Reconstruct implicit `Imp` on bare final finite verbs (`gel`, `okut`, `gelin`).
    let implicit_imp = is_implicit_imperative(analysis, ig, is_last);

    let split_compound = matches!(
        dialect,
        OflazerDialect::Oflazer94 | OflazerDialect::MetuSabanci
    );
    if split_compound && let Some(split_idx) = find_secondary_tam_index(rem) {
        let host = &rem[..split_idx];
        let cop = &rem[split_idx..];
        write_verb_morphemes(out, host, false, false, false, upper)?;
        out.write_str("^DB+")?;
        write_tag(out, "Verb", upper)?;
        out.write_char('+')?;
        write_tag(out, "Zero", upper)?;
        let cop_needs_a3sg = !tail_has_agreement(cop);
        write_verb_morphemes(out, cop, false, false, cop_needs_a3sg, upper)?;
        return Ok(());
    }

    let needs_default_agr = if implicit_imp {
        !tail_has_agreement(rem)
    } else if is_last || next_deriv == Some(MorphemeId::While) {
        (needs_pres
            || rem
                .iter()
                .any(|m| is_primary_tam(m.id) || m.id == MorphemeId::Cop))
            && !tail_has_agreement(rem)
    } else {
        false
    };

    write_verb_morphemes(out, rem, needs_pres, implicit_imp, needs_default_agr, upper)
}

#[inline]
fn find_secondary_tam_index(morphemes: &[Morpheme]) -> Option<usize> {
    let mut seen_primary = false;
    for (i, m) in morphemes.iter().enumerate() {
        if !seen_primary {
            seen_primary = is_primary_tam(m.id);
        } else if matches!(m.id, MorphemeId::Past | MorphemeId::Narr | MorphemeId::Cond) {
            return Some(i);
        }
    }
    None
}

fn write_verb_morphemes(
    out: &mut dyn fmt::Write,
    morphemes: &[Morpheme],
    emit_pres: bool,
    emit_imp: bool,
    emit_default_agr: bool,
    upper: bool,
) -> fmt::Result {
    if emit_pres {
        out.write_char('+')?;
        write_tag(out, "Pres", upper)?;
    }
    if emit_imp {
        out.write_char('+')?;
        write_tag(out, "Imp", upper)?;
    }
    let mut i = 0;
    while i < morphemes.len() {
        let cur = morphemes[i].id;
        if cur == MorphemeId::A3sg
            && morphemes
                .get(i + 1)
                .is_some_and(|n| n.id == MorphemeId::Cop)
        {
            out.write_char('+')?;
            write_tag(out, "Cop", upper)?;
            out.write_char('+')?;
            write_tag(out, "A3sg", upper)?;
            i += 2;
        } else {
            out.write_char('+')?;
            write_tag(out, cur.as_str(), upper)?;
            i += 1;
        }
    }
    if emit_default_agr {
        out.write_char('+')?;
        write_tag(out, if emit_imp { "A2sg" } else { "A3sg" }, upper)?;
    }
    Ok(())
}

/// Formats `analysis` in Zemberek `DEFAULT` notation
/// (e.g. `[kitap:Noun] kitap:Noun+lar:A3pl+ımız:P1pl+dan:Abl`, `[gitmek:Verb] gid:Verb+iyor:Prog1+A3sg`).
pub(crate) fn write_zemberek_default(
    analysis: &Analysis,
    surface: &str,
    out: &mut dyn fmt::Write,
) -> fmt::Result {
    let mut citation = String::with_capacity(analysis.root.len() + 4);
    if analysis.pos == Pos::Verb {
        append_infinitive(&analysis.root, &mut citation);
    } else {
        citation = resolve_root_lemma(analysis, surface, true);
    }

    let root_pos_label = pos_short(analysis.pos, OflazerDialect::MetuSabanci);
    out.write_char('[')?;
    out.write_str(&citation)?;
    out.write_char(':')?;
    out.write_str(root_pos_label)?;
    match analysis.pos {
        Pos::ProperNoun => out.write_str(",Prop")?,
        Pos::Abbreviation => out.write_str(",Abbrv")?,
        Pos::Pronoun(PronounKind::Personal) => out.write_str(",Pers")?,
        Pos::Pronoun(PronounKind::Demonstrative) => out.write_str(",Demons")?,
        Pos::Pronoun(PronounKind::Question) => out.write_str(",Ques")?,
        Pos::Pronoun(PronounKind::Reflexive) => out.write_str(",Reflex")?,
        Pos::Pronoun(PronounKind::Quantifier) => out.write_str(",Quant")?,
        _ => {}
    }
    out.write_str("] ")?;

    let stem = extract_surface_stem(analysis, surface);
    out.write_str(stem)?;
    out.write_char(':')?;
    out.write_str(root_pos_label)?;

    let igs = split_inflectional_groups(analysis);
    let gc = igs.len();
    for (g, &ig) in igs.iter().enumerate() {
        let is_last = g + 1 == gc;
        if g > 0 {
            out.write_char('|')?;
            let deriv = ig.derivation.unwrap_or(MorphemeId::Zero);
            let dsurf = ig.deriv_surface(analysis);
            if !dsurf.is_empty() {
                out.write_str(dsurf)?;
                out.write_char(':')?;
            }
            if deriv == MorphemeId::Zero {
                out.write_str("Zero")?;
            } else {
                out.write_str(deriv.as_str())?;
            }
            out.write_char('→')?;
            out.write_str(pos_short(ig.pos, OflazerDialect::MetuSabanci))?;
        }
        let tail = ig.tail(analysis);
        let implicit_imp = is_implicit_imperative(analysis, ig, is_last);
        if implicit_imp {
            out.write_str("+Imp")?;
        }
        for m in tail {
            out.write_char('+')?;
            if !m.surface.is_empty() {
                out.write_str(&m.surface)?;
                out.write_char(':')?;
            }
            out.write_str(m.id.as_str())?;
        }
        if matches!(ig.pos, Pos::Noun | Pos::ProperNoun | Pos::Abbreviation)
            && !tail_has_agreement(tail)
            && tail.is_empty()
            && is_last
        {
            out.write_str("+A3sg")?;
        } else if ig.pos == Pos::Verb && !tail_has_agreement(tail) {
            if implicit_imp {
                out.write_str("+A2sg")?;
            } else if (is_last
                || igs
                    .get(g + 1)
                    .is_some_and(|n| n.derivation == Some(MorphemeId::While)))
                && (tail
                    .iter()
                    .any(|m| is_primary_tam(m.id) || m.id == MorphemeId::Cop)
                    || is_degil(analysis)
                    || ig.is_zero_copula())
            {
                out.write_str("+A3sg")?;
            }
        }
    }
    Ok(())
}
