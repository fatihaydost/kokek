//! Pan-Turkic and subword research formatters: Apertium Turkic, UniMorph (SIGMORPHON), and
//! Leipzig Interlinear Glossing Rules.
//!
//! Powered by the shared internal IG splitter (`format::ig`).

use std::fmt;

use crate::automaton::{Analysis, Morpheme, MorphemeId};
use crate::types::{Pos, PronounKind};

use super::ig::{
    append_infinitive, extract_surface_stem, is_degil, is_imek, is_implicit_imperative,
    is_lexical_derivation, is_primary_tam, pronoun_implicit_agreement, resolve_root_lemma,
    split_inflectional_groups, tail_has_agreement,
};

#[inline]
fn is_subordinating_conj(root: &str) -> bool {
    matches!(
        root,
        "ki" | "eğer" | "çünkü" | "şayet" | "madem" | "mademki" | "diye" | "halbuki" | "oysaki"
    )
}

// ---- Apertium Turkic ----

/// Formats `analysis` in the Apertium Turkic tagset (`kitap<n><pl><px1pl><abl>`).
pub(crate) fn write_apertium(
    analysis: &Analysis,
    surface: &str,
    out: &mut dyn fmt::Write,
) -> fmt::Result {
    if analysis.pos == Pos::Question {
        out.write_str("mi<qst>")?;
        if !analysis.morphemes.is_empty() {
            out.write_str("<cop>")?;
            write_apertium_verbal(out, &analysis.morphemes, true, false, true)?;
        }
        return Ok(());
    }

    if is_imek(analysis) {
        out.write_str("i<cop>")?;
        write_apertium_verbal(out, &analysis.morphemes, true, false, true)?;
        return Ok(());
    }

    let lemma = resolve_root_lemma(analysis, surface, true);
    out.write_str(&lemma)?;
    write_apertium_root_pos(out, analysis)?;

    let igs = split_inflectional_groups(analysis);
    let gc = igs.len();
    for (g, &ig) in igs.iter().enumerate() {
        let is_last = g + 1 == gc;
        if g > 0 {
            let deriv = ig.derivation.unwrap_or(MorphemeId::Zero);
            write_apertium_deriv(out, deriv, ig.pos)?;
        }
        let tail = ig.tail(analysis);
        match ig.pos {
            Pos::Verb => {
                let implicit_imp = is_implicit_imperative(analysis, ig, is_last);
                let emit_default_agr = implicit_imp
                    || ((is_last
                        || igs
                            .get(g + 1)
                            .is_some_and(|n| n.derivation == Some(MorphemeId::While)))
                        && (tail
                            .iter()
                            .any(|m| is_primary_tam(m.id) || m.id == MorphemeId::Cop)
                            || is_degil(analysis)
                            || ig.is_zero_copula()));
                write_apertium_verbal(
                    out,
                    tail,
                    ig.is_zero_copula(),
                    implicit_imp,
                    emit_default_agr,
                )?;
            }
            Pos::Noun | Pos::ProperNoun | Pos::Abbreviation => {
                write_apertium_nominal(out, tail, false, MorphemeId::A3sg)?;
            }
            Pos::Pronoun(kind) => {
                let default_agr = if g == 0 && kind == PronounKind::Personal {
                    pronoun_implicit_agreement(&analysis.root)
                } else {
                    MorphemeId::A3sg
                };
                write_apertium_nominal(out, tail, true, default_agr)?;
            }
            _ => {
                for m in tail {
                    write_apertium_nominal_one(out, m.id, false)?;
                }
            }
        }
    }
    Ok(())
}

fn write_apertium_root_pos(out: &mut dyn fmt::Write, analysis: &Analysis) -> fmt::Result {
    if is_degil(analysis) {
        return out.write_str("<vaux><neg>");
    }
    match analysis.pos {
        Pos::Noun => out.write_str("<n>"),
        Pos::ProperNoun => out.write_str("<np><al>"),
        Pos::Abbreviation => out.write_str("<n><abbr>"),
        Pos::Verb => out.write_str("<v>"),
        Pos::Adjective => out.write_str("<adj>"),
        Pos::Adverb | Pos::Duplicator => out.write_str("<adv>"),
        Pos::Pronoun(kind) => {
            out.write_str("<prn>")?;
            if analysis.root == "birbiri" {
                out.write_str("<recip>")
            } else {
                match kind {
                    PronounKind::Personal => out.write_str("<pers>"),
                    PronounKind::Demonstrative => out.write_str("<dem>"),
                    PronounKind::Question => out.write_str("<itg>"),
                    PronounKind::Reflexive => out.write_str("<ref>"),
                    PronounKind::Quantifier => out.write_str("<qnt>"),
                    PronounKind::Other => Ok(()),
                }
            }
        }
        Pos::Determiner => match analysis.root.as_str() {
            "bu" | "şu" | "o" => out.write_str("<det><dem>"),
            _ => out.write_str("<det><ind>"),
        },
        Pos::Numeral => {
            if analysis.root.ends_with('.') {
                out.write_str("<num><ord>")
            } else if let Some((_, id, _)) = crate::ud::sayi_temel_koku(&analysis.root) {
                match id {
                    MorphemeId::Ord => out.write_str("<num><ord>"),
                    MorphemeId::Dist => out.write_str("<num><dist>"),
                    _ => out.write_str("<num>"),
                }
            } else {
                out.write_str("<num>")
            }
        }
        Pos::Postposition => out.write_str("<post>"),
        Pos::Conjunction => {
            if is_subordinating_conj(&analysis.root) {
                out.write_str("<cnjsub>")
            } else {
                out.write_str("<cnjcoo>")
            }
        }
        Pos::Interjection => out.write_str("<ij>"),
        Pos::Question => out.write_str("<qst>"),
    }
}

fn write_apertium_deriv(
    out: &mut dyn fmt::Write,
    deriv: MorphemeId,
    target_pos: Pos,
) -> fmt::Result {
    let tag = match deriv {
        MorphemeId::Zero => match target_pos {
            Pos::Noun => "<subst>",
            Pos::Verb => "<cop>",
            _ => "",
        },
        MorphemeId::Ness => "<abstr><n>",
        MorphemeId::With => "<with><adj>",
        MorphemeId::Without => "<without><adj>",
        MorphemeId::Dim => "<dim><n>",
        MorphemeId::Agt => {
            if target_pos == Pos::Adjective {
                "<agt><adj>"
            } else {
                "<agt><n>"
            }
        }
        MorphemeId::Rel => {
            if matches!(target_pos, Pos::Pronoun(_)) {
                "<rel><prn>"
            } else {
                "<rel><adj>"
            }
        }
        MorphemeId::Related => "<rel><adj>",
        MorphemeId::JustLike => "<sim><adj>",
        MorphemeId::FitFor => "<fitfor><adj>",
        MorphemeId::Ly => "<advl>",
        MorphemeId::Become => "<der_become><v>",
        MorphemeId::Acquire => "<der_acquire><v>",
        MorphemeId::Caus => "<caus>",
        MorphemeId::Pass => "<pass>",
        MorphemeId::Reflex => "<ref>",
        MorphemeId::Recip => "<coop>",
        MorphemeId::Able => "<abil>",
        MorphemeId::Hastily => "<iver>",
        MorphemeId::Almost => "<eyaz>",
        MorphemeId::Inf1 => "<inf>",
        MorphemeId::Inf2 | MorphemeId::ActOf => "<ger>",
        MorphemeId::Inf3 => "<ger_abst>",
        MorphemeId::NotState => "<neg><ger_abst>",
        MorphemeId::PresPart => {
            if target_pos == Pos::Noun {
                "<gpr_rsub><subst>"
            } else {
                "<gpr_rsub>"
            }
        }
        MorphemeId::PastPart | MorphemeId::NarrPart => {
            if target_pos == Pos::Noun {
                "<ger_past>"
            } else {
                "<gpr_past>"
            }
        }
        MorphemeId::FutPart => {
            if target_pos == Pos::Noun {
                "<ger_fut>"
            } else {
                "<gpr_fut>"
            }
        }
        MorphemeId::AorPart => "<gpr_aor>",
        MorphemeId::FeelLike => "<gpr_pot>",
        MorphemeId::AfterDoingSo => "<gna_perf>",
        MorphemeId::ByDoingSo => "<gna_impf>",
        MorphemeId::When => "<gna_when>",
        MorphemeId::While => "<gna_ken>",
        MorphemeId::AsLongAs => "<gna_cond>",
        MorphemeId::WithoutHavingDoneSo => "<gna_neg>",
        MorphemeId::WithoutBeingAbleToHaveDoneSo => "<abil><gna_neg>",
        other => {
            out.write_char('<')?;
            for b in other.as_str().bytes() {
                out.write_str(std::str::from_utf8(&[b.to_ascii_lowercase()]).unwrap_or(""))?;
            }
            return out.write_char('>');
        }
    };
    out.write_str(tag)
}

fn write_apertium_nominal_one(
    out: &mut dyn fmt::Write,
    id: MorphemeId,
    is_pronoun: bool,
) -> fmt::Result {
    let s = match id {
        MorphemeId::A1sg => "<p1><sg>",
        MorphemeId::A2sg => "<p2><sg>",
        MorphemeId::A3sg => {
            if is_pronoun {
                "<p3><sg>"
            } else {
                ""
            }
        }
        MorphemeId::A1pl => "<p1><pl>",
        MorphemeId::A2pl => "<p2><pl>",
        MorphemeId::A3pl => {
            if is_pronoun {
                "<p3><pl>"
            } else {
                "<pl>"
            }
        }
        MorphemeId::P1sg => "<px1sg>",
        MorphemeId::P2sg => "<px2sg>",
        MorphemeId::P3sg => "<px3sp>",
        MorphemeId::P1pl => "<px1pl>",
        MorphemeId::P2pl => "<px2pl>",
        MorphemeId::P3pl => "<px3pl>",
        MorphemeId::Nom => "<nom>",
        MorphemeId::Gen => "<gen>",
        MorphemeId::Dat => "<dat>",
        MorphemeId::Acc => "<acc>",
        MorphemeId::Loc => "<loc>",
        MorphemeId::Abl => "<abl>",
        MorphemeId::Ins => "<ins>",
        MorphemeId::Equ => "<sim>",
        _ => "",
    };
    out.write_str(s)
}

fn write_apertium_nominal(
    out: &mut dyn fmt::Write,
    tail: &[Morpheme],
    is_pronoun: bool,
    default_agr: MorphemeId,
) -> fmt::Result {
    let has_agr = tail_has_agreement(tail);
    if !has_agr {
        write_apertium_nominal_one(out, default_agr, is_pronoun)?;
    }
    let mut saw_case = false;
    for m in tail {
        if matches!(
            m.id,
            MorphemeId::Nom
                | MorphemeId::Gen
                | MorphemeId::Dat
                | MorphemeId::Acc
                | MorphemeId::Loc
                | MorphemeId::Abl
                | MorphemeId::Ins
                | MorphemeId::Equ
        ) {
            saw_case = true;
        }
        write_apertium_nominal_one(out, m.id, is_pronoun)?;
    }
    if !saw_case {
        out.write_str("<nom>")?;
    }
    Ok(())
}

fn write_apertium_verbal(
    out: &mut dyn fmt::Write,
    tail: &[Morpheme],
    is_copula: bool,
    implicit_imp: bool,
    emit_default_agr: bool,
) -> fmt::Result {
    let mut seen_primary = false;
    if implicit_imp {
        out.write_str("<imp>")?;
        seen_primary = true;
    }
    for m in tail {
        match m.id {
            MorphemeId::Neg => {
                if !is_copula {
                    out.write_str("<neg>")?;
                }
            }
            MorphemeId::Unable => out.write_str("<abil><neg>")?,
            MorphemeId::Past => {
                out.write_str("<ifi>")?;
                seen_primary = true;
            }
            MorphemeId::Narr => {
                out.write_str(if seen_primary || is_copula {
                    "<evid>"
                } else {
                    "<past>"
                })?;
                seen_primary = true;
            }
            MorphemeId::Prog1 | MorphemeId::Prog2 => {
                out.write_str("<prog>")?;
                seen_primary = true;
            }
            MorphemeId::Aor => {
                out.write_str("<aor>")?;
                seen_primary = true;
            }
            MorphemeId::Fut => {
                out.write_str("<fut>")?;
                seen_primary = true;
            }
            MorphemeId::Neces => {
                out.write_str("<nec>")?;
                seen_primary = true;
            }
            MorphemeId::Opt => {
                out.write_str("<opt>")?;
                seen_primary = true;
            }
            MorphemeId::Cond | MorphemeId::Desr => {
                out.write_str("<cond>")?;
                seen_primary = true;
            }
            MorphemeId::Cop => out.write_str("<gm>")?,
            MorphemeId::A1sg => out.write_str("<p1><sg>")?,
            MorphemeId::A2sg => out.write_str("<p2><sg>")?,
            MorphemeId::A3sg => out.write_str("<p3><sg>")?,
            MorphemeId::A1pl => out.write_str("<p1><pl>")?,
            MorphemeId::A2pl => out.write_str("<p2><pl>")?,
            MorphemeId::A3pl => out.write_str("<p3><pl>")?,
            _ => {}
        }
    }
    if emit_default_agr && !tail_has_agreement(tail) {
        if implicit_imp {
            out.write_str("<p2><sg>")?;
        } else {
            out.write_str("<p3><sg>")?;
        }
    }
    Ok(())
}

// ---- UniMorph (SIGMORPHON / unimorph/tur) ----

/// Formats `analysis` as a 3-column UniMorph TSV row (`lemma\tsurface\tBUNDLE`).
pub(crate) fn write_unimorph(
    analysis: &Analysis,
    surface: &str,
    out: &mut dyn fmt::Write,
) -> fmt::Result {
    let igs = split_inflectional_groups(analysis);
    let citation = unimorph_citation_lemma(analysis, surface, &igs);
    out.write_str(&citation)?;
    out.write_char('\t')?;
    out.write_str(surface)?;
    out.write_char('\t')?;
    write_unimorph_bundle(analysis, &igs, out)
}

fn unimorph_citation_lemma(
    analysis: &Analysis,
    surface: &str,
    igs: &[super::ig::InflectionalGroup],
) -> String {
    let mut built = extract_surface_stem(analysis, surface).to_string();
    igs[0].push_surface(analysis, &mut built);
    let mut lex_stem: Option<String> = None;
    let mut lex_pos = analysis.pos;

    for &ig in &igs[1..] {
        if let Some(d) = ig.derivation
            && is_lexical_derivation(d)
        {
            let dsurf = ig.deriv_surface(analysis);
            let mut cand = String::with_capacity(built.len() + dsurf.len());
            cand.push_str(&built);
            cand.push_str(dsurf);
            if matches!(d, MorphemeId::Ness | MorphemeId::Dim) && cand.ends_with('ğ') {
                cand.pop();
                cand.push('k');
            }
            lex_stem = Some(cand);
            lex_pos = ig.pos;
        }
        ig.push_surface(analysis, &mut built);
    }

    if let Some(stem) = lex_stem {
        if lex_pos == Pos::Verb {
            let mut out = String::with_capacity(stem.len() + 3);
            append_infinitive(&stem, &mut out);
            return out;
        }
        return stem;
    }

    if analysis.pos == Pos::Verb {
        let mut out = String::with_capacity(analysis.root.len() + 3);
        append_infinitive(&analysis.root, &mut out);
        out
    } else {
        resolve_root_lemma(analysis, surface, true)
    }
}

fn write_unimorph_bundle(
    analysis: &Analysis,
    igs: &[super::ig::InflectionalGroup],
    out: &mut dyn fmt::Write,
) -> fmt::Result {
    let gc = igs.len();
    let mut last_lex_group = 0usize;
    let mut base_pos = analysis.pos;
    for (g, &ig) in igs.iter().enumerate().skip(1) {
        if ig.derivation.is_some_and(is_lexical_derivation) {
            last_lex_group = g;
            base_pos = ig.pos;
        }
    }

    let mut base_ids: Vec<MorphemeId> = Vec::with_capacity(analysis.morphemes.len());
    let mut copula_ids: Option<Vec<MorphemeId>> = None;
    let mut has_implicit_imp = false;

    for (g, &ig) in igs.iter().enumerate().skip(last_lex_group) {
        let is_last = g + 1 == gc;
        if g > last_lex_group && ig.is_zero_copula() {
            let tail = ig.tail(analysis);
            let mut c = Vec::with_capacity(tail.len());
            for m in tail {
                c.push(m.id);
            }
            copula_ids = Some(c);
        } else {
            if g > last_lex_group
                && let Some(d) = ig.derivation
                && d != MorphemeId::Zero
                && !is_lexical_derivation(d)
            {
                base_ids.push(d);
            }
            if is_implicit_imperative(analysis, ig, is_last) {
                has_implicit_imp = true;
            }
            for m in ig.tail(analysis) {
                base_ids.push(m.id);
            }
        }
    }

    match base_pos {
        Pos::Verb => {
            if let Some(cop) = copula_ids {
                base_ids.extend(cop);
            }
            let last_pos = igs.last().map_or(base_pos, |ig| ig.pos);
            let nominalized_tail = matches!(
                last_pos,
                Pos::Noun | Pos::ProperNoun | Pos::Abbreviation | Pos::Pronoun(_)
            );
            write_unimorph_verb(out, analysis, &base_ids, has_implicit_imp, nominalized_tail)
        }
        Pos::Noun | Pos::ProperNoun | Pos::Abbreviation | Pos::Pronoun(_) => {
            write_unimorph_nominal(out, base_pos, &base_ids, copula_ids.as_deref())
        }
        Pos::Adjective if copula_ids.is_some() => {
            write_unimorph_pred_adj(out, copula_ids.as_deref().unwrap_or(&[]))
        }
        Pos::Adjective => out.write_str("ADJ"),
        Pos::Adverb | Pos::Duplicator => out.write_str("ADV"),
        Pos::Numeral => out.write_str("NUM"),
        Pos::Determiner => out.write_str("DET"),
        Pos::Postposition => out.write_str("ADP"),
        Pos::Conjunction => out.write_str("CONJ"),
        Pos::Interjection => out.write_str("INTJ"),
        Pos::Question => out.write_str("PART;INTR"),
    }
}

fn write_unimorph_nominal(
    out: &mut dyn fmt::Write,
    base_pos: Pos,
    nominal_ids: &[MorphemeId],
    copula_ids: Option<&[MorphemeId]>,
) -> fmt::Result {
    let pos_tag = if matches!(base_pos, Pos::Pronoun(_)) {
        "PRO"
    } else {
        "N"
    };
    let mut case_tag = "NOM";
    let mut num_tag = "SG";
    let mut poss_tag: Option<&'static str> = None;

    for &id in nominal_ids {
        match id {
            MorphemeId::A1pl | MorphemeId::A2pl | MorphemeId::A3pl => num_tag = "PL",
            MorphemeId::P1sg => poss_tag = Some("PSS1S"),
            MorphemeId::P2sg => poss_tag = Some("PSS2S"),
            MorphemeId::P3sg => poss_tag = Some("PSS3S"),
            MorphemeId::P1pl => poss_tag = Some("PSS1P"),
            MorphemeId::P2pl => poss_tag = Some("PSS2P"),
            MorphemeId::P3pl => poss_tag = Some("PSS3P"),
            MorphemeId::Acc => case_tag = "ACC",
            MorphemeId::Dat => case_tag = "DAT",
            MorphemeId::Loc => case_tag = "LOC",
            MorphemeId::Abl => case_tag = "ABL",
            MorphemeId::Gen => case_tag = "GEN",
            MorphemeId::Ins => case_tag = "INS",
            MorphemeId::Equ => case_tag = "EQTV",
            _ => {}
        }
    }

    if let Some(cop) = copula_ids {
        let mut arg_no = if num_tag == "PL" {
            "ARGNO3P"
        } else {
            "ARGNO3S"
        };
        let mut tam = "PRS";
        for &id in cop {
            match id {
                MorphemeId::A1sg => arg_no = "ARGNO1S",
                MorphemeId::A2sg => arg_no = "ARGNO2S",
                MorphemeId::A1pl => arg_no = "ARGNO1P",
                MorphemeId::A2pl => arg_no = "ARGNO2P",
                MorphemeId::A3pl => arg_no = "ARGNO3P",
                MorphemeId::Past => tam = "PST",
                MorphemeId::Narr => tam = "LGSPEC2",
                MorphemeId::Cond => tam = "COND",
                _ => {}
            }
        }
        return write!(out, "{pos_tag};{arg_no};{num_tag};{tam}");
    }

    if let Some(poss) = poss_tag {
        write!(out, "{pos_tag};{case_tag};{num_tag};{poss}")
    } else {
        write!(out, "{pos_tag};{case_tag};{num_tag}")
    }
}

fn write_unimorph_pred_adj(out: &mut dyn fmt::Write, copula_ids: &[MorphemeId]) -> fmt::Result {
    let mut tam = "PRS";
    let mut person = "3";
    let mut num = "SG";
    for &id in copula_ids {
        match id {
            MorphemeId::Past => tam = "PST",
            MorphemeId::Narr => tam = "LGSPEC2",
            MorphemeId::A1sg => {
                person = "1";
                num = "SG";
            }
            MorphemeId::A2sg => {
                person = "2";
                num = "SG";
            }
            MorphemeId::A3sg => {
                person = "3";
                num = "SG";
            }
            MorphemeId::A1pl => {
                person = "1";
                num = "PL";
            }
            MorphemeId::A2pl => {
                person = "2";
                num = "PL";
            }
            MorphemeId::A3pl => {
                person = "3";
                num = "PL";
            }
            _ => {}
        }
    }
    write!(out, "ADJ;LGSPEC1;{tam};{person};{num};POS;DECL")
}

fn write_unimorph_verb(
    out: &mut dyn fmt::Write,
    analysis: &Analysis,
    ids: &[MorphemeId],
    implicit_imp: bool,
    nominalized_tail: bool,
) -> fmt::Result {
    let mut voices: Vec<&'static str> = Vec::with_capacity(2);
    let mut pot = false;
    let mut polarity = if is_degil(analysis) { "NEG" } else { "POS" };
    let mut non_finite: Option<&'static str> = None;
    let mut mood = if implicit_imp { "IMP" } else { "IND" };
    let mut evidential: Option<&'static str> = None;
    let mut tense: Option<&'static str> = None;
    let mut aspect: Option<&'static str> = None;
    let mut person = if implicit_imp { "2" } else { "3" };
    let mut number = "SG";
    let mut case_tag: Option<&'static str> = None;
    let mut poss_tag: Option<&'static str> = None;
    let mut seen_primary = false;

    for &id in ids {
        match id {
            MorphemeId::Caus => voices.push("CAUS"),
            MorphemeId::Pass => voices.push("PASS"),
            MorphemeId::Reflex => voices.push("REFL"),
            MorphemeId::Recip => voices.push("RECP"),
            MorphemeId::Able => pot = true,
            MorphemeId::Unable => {
                pot = true;
                polarity = "NEG";
            }
            MorphemeId::Neg => polarity = "NEG",

            // Non-finite
            MorphemeId::PresPart => {
                non_finite = Some("V.PTCP");
                tense = Some("PRS");
            }
            MorphemeId::PastPart | MorphemeId::NarrPart => {
                non_finite = Some("V.PTCP");
                tense = Some("PST");
            }
            MorphemeId::FutPart => {
                non_finite = Some("V.PTCP");
                tense = Some("FUT");
            }
            MorphemeId::AorPart => {
                non_finite = Some("V.PTCP");
                aspect = Some("HAB");
            }
            MorphemeId::Inf1 | MorphemeId::Inf2 | MorphemeId::Inf3 | MorphemeId::ActOf => {
                non_finite = Some("V.MSDR");
            }
            MorphemeId::NotState => {
                non_finite = Some("V.MSDR");
                polarity = "NEG";
            }
            MorphemeId::ByDoingSo
            | MorphemeId::AfterDoingSo
            | MorphemeId::When
            | MorphemeId::While
            | MorphemeId::SinceDoingSo
            | MorphemeId::AsLongAs
            | MorphemeId::Adamantly
            | MorphemeId::AsIf => non_finite = Some("V.CVB"),
            MorphemeId::WithoutHavingDoneSo => {
                non_finite = Some("V.CVB");
                polarity = "NEG";
            }
            MorphemeId::WithoutBeingAbleToHaveDoneSo => {
                non_finite = Some("V.CVB");
                pot = true;
                polarity = "NEG";
            }

            // Finite TAM
            MorphemeId::Prog1 | MorphemeId::Prog2 => {
                tense = Some("PRS");
                aspect = Some("PROG");
                seen_primary = true;
            }
            MorphemeId::Aor => {
                tense = Some("PRS");
                aspect = Some("HAB");
                seen_primary = true;
            }
            MorphemeId::Fut => {
                tense = Some("FUT");
                seen_primary = true;
            }
            MorphemeId::Past => {
                if seen_primary {
                    if tense == Some("FUT") {
                        aspect = Some("PROSP");
                    } else if tense == Some("PST") {
                        aspect = Some("PFV");
                    }
                }
                tense = Some("PST");
                seen_primary = true;
            }
            MorphemeId::Narr => {
                evidential = Some("INFR");
                if !seen_primary {
                    tense = Some("PST");
                }
                seen_primary = true;
            }
            MorphemeId::Neces => {
                mood = "OBLIG";
                tense.get_or_insert("PRS");
                seen_primary = true;
            }
            MorphemeId::Opt => mood = "OPT",
            MorphemeId::Desr | MorphemeId::Cond => mood = "COND",

            // Agreement & nominalized tail
            MorphemeId::A1sg => {
                person = "1";
                number = "SG";
            }
            MorphemeId::A2sg => {
                person = "2";
                number = "SG";
            }
            MorphemeId::A3sg => {
                person = "3";
                number = "SG";
            }
            MorphemeId::A1pl => {
                person = "1";
                number = "PL";
            }
            MorphemeId::A2pl => {
                person = "2";
                number = "PL";
            }
            MorphemeId::A3pl => {
                person = "3";
                number = "PL";
            }
            MorphemeId::P1sg => poss_tag = Some("PSS1S"),
            MorphemeId::P2sg => poss_tag = Some("PSS2S"),
            MorphemeId::P3sg => poss_tag = Some("PSS3S"),
            MorphemeId::P1pl => poss_tag = Some("PSS1P"),
            MorphemeId::P2pl => poss_tag = Some("PSS2P"),
            MorphemeId::P3pl => poss_tag = Some("PSS3P"),
            MorphemeId::Acc => case_tag = Some("ACC"),
            MorphemeId::Dat => case_tag = Some("DAT"),
            MorphemeId::Loc => case_tag = Some("LOC"),
            MorphemeId::Abl => case_tag = Some("ABL"),
            MorphemeId::Gen => case_tag = Some("GEN"),
            MorphemeId::Ins => case_tag = Some("INS"),
            _ => {}
        }
    }

    let mut first = true;
    let mut push = |out: &mut dyn fmt::Write, tag: &str| -> fmt::Result {
        if !first {
            out.write_char(';')?;
        }
        first = false;
        out.write_str(tag)
    };

    if let Some(nf) = non_finite {
        push(out, nf)?;
        for v in &voices {
            push(out, v)?;
        }
        if pot {
            push(out, "POT")?;
        }
        if let Some(t) = tense {
            push(out, t)?;
        }
        if let Some(a) = aspect {
            push(out, a)?;
        }
        push(out, polarity)?;
        if nominalized_tail && case_tag.is_none() {
            case_tag = Some("NOM");
        }
        if let Some(c) = case_tag {
            push(out, c)?;
        }
        if number == "PL" {
            push(out, "PL")?;
        }
        if let Some(p) = poss_tag {
            push(out, p)?;
        }
        return Ok(());
    }

    push(out, "V")?;
    for v in &voices {
        push(out, v)?;
    }
    if pot {
        push(out, "POT")?;
    }
    if mood == "IMP" {
        push(out, "IMP")?;
        push(out, person)?;
        push(out, number)?;
        push(out, polarity)?;
        return push(out, "DECL");
    }
    if mood == "OBLIG" {
        push(out, "OBLIG")?;
        if let Some(ev) = evidential {
            push(out, ev)?;
        }
    } else if let Some(ev) = evidential {
        push(out, ev)?;
        if mood != "IND" {
            push(out, mood)?;
        }
    } else {
        push(out, mood)?;
    }
    if let Some(t) = tense {
        push(out, t)?;
    }
    if let Some(a) = aspect {
        push(out, a)?;
    }
    push(out, person)?;
    push(out, number)?;
    push(out, polarity)?;
    push(out, "DECL")
}

// ---- Leipzig Interlinear Glossing ----

#[inline]
fn leipzig_gloss(id: MorphemeId) -> &'static str {
    match id {
        MorphemeId::A1sg => "1SG",
        MorphemeId::A2sg => "2SG",
        MorphemeId::A3sg => "3SG",
        MorphemeId::A1pl => "1PL",
        MorphemeId::A2pl => "2PL",
        MorphemeId::A3pl => "PL",
        MorphemeId::P1sg => "POSS.1SG",
        MorphemeId::P2sg => "POSS.2SG",
        MorphemeId::P3sg => "POSS.3SG",
        MorphemeId::P1pl => "POSS.1PL",
        MorphemeId::P2pl => "POSS.2PL",
        MorphemeId::P3pl => "POSS.3PL",
        MorphemeId::Acc => "ACC",
        MorphemeId::Dat => "DAT",
        MorphemeId::Loc => "LOC",
        MorphemeId::Abl => "ABL",
        MorphemeId::Gen => "GEN",
        MorphemeId::Ins => "INS",
        MorphemeId::Equ => "EQU",
        MorphemeId::Past => "PST",
        MorphemeId::Narr => "EVID",
        MorphemeId::Prog1 | MorphemeId::Prog2 => "PROG",
        MorphemeId::Aor => "AOR",
        MorphemeId::Fut => "FUT",
        MorphemeId::Cond | MorphemeId::Desr => "COND",
        MorphemeId::Opt => "OPT",
        MorphemeId::Neces => "NEC",
        MorphemeId::Cop => "COP",
        MorphemeId::Neg => "NEG",
        MorphemeId::Able => "ABIL",
        MorphemeId::Unable => "ABIL.NEG",
        MorphemeId::Pass => "PASS",
        MorphemeId::Caus => "CAUS",
        MorphemeId::Reflex => "REFL",
        MorphemeId::Recip => "RECP",
        MorphemeId::Inf1 => "INF",
        MorphemeId::Inf2 | MorphemeId::Inf3 => "VN",
        MorphemeId::PresPart => "PTCP.PRS",
        MorphemeId::PastPart => "PTCP.PST",
        MorphemeId::NarrPart => "PTCP.EVID",
        MorphemeId::FutPart => "PTCP.FUT",
        MorphemeId::AorPart => "PTCP.AOR",
        MorphemeId::ByDoingSo => "CVB.MNR",
        MorphemeId::AfterDoingSo => "CVB.SEQ",
        MorphemeId::When => "CVB.TEMP",
        MorphemeId::While => "CVB.SIM",
        MorphemeId::AsLongAs => "CVB.DUR",
        MorphemeId::SinceDoingSo => "CVB.ABL",
        MorphemeId::WithoutHavingDoneSo => "CVB.PRIV",
        MorphemeId::WithoutBeingAbleToHaveDoneSo => "ABIL.NEG.CVB",
        MorphemeId::With => "WITH",
        MorphemeId::Without => "PRIV",
        MorphemeId::Ness => "NMLZ",
        MorphemeId::Dim => "DIM",
        MorphemeId::Agt => "AGT",
        MorphemeId::Rel => "REL",
        MorphemeId::Become => "INCH",
        MorphemeId::Acquire => "VRBZ",
        MorphemeId::Ly => "ADVZ",
        _ => id.as_str(),
    }
}

/// Formats `analysis` as two-tier tab-separated Leipzig Interlinear Glossing Rules
/// (`kitab-ımız-dan\tkitap-POSS.1PL-ABL`, `gid-iyor\tgit-PROG`).
pub(crate) fn write_leipzig(
    analysis: &Analysis,
    surface: &str,
    out: &mut dyn fmt::Write,
) -> fmt::Result {
    let surf_stem = extract_surface_stem(analysis, surface);
    let canon_stem = resolve_root_lemma(analysis, surface, true);
    let igs = split_inflectional_groups(analysis);

    // Tier 1: surface segmentation
    out.write_str(surf_stem)?;
    for m in &analysis.morphemes {
        if !m.surface.is_empty() {
            out.write_char('-')?;
            out.write_str(&m.surface)?;
        }
    }

    out.write_char('\t')?;

    // Tier 2: canonical lemma + Leipzig glosses
    out.write_str(&canon_stem)?;
    for m in &analysis.morphemes {
        if !m.surface.is_empty() {
            out.write_char('-')?;
            let g = leipzig_gloss(m.id);
            if g == m.id.as_str() {
                for b in g.bytes() {
                    out.write_str(std::str::from_utf8(&[b.to_ascii_uppercase()]).unwrap_or(""))?;
                }
            } else {
                out.write_str(g)?;
            }
        }
    }

    // Reconstruct zero-surface imperative gloss (`.IMP` / `.2SG`) on bare final verbs (`okut`).
    if let Some(&last_ig) = igs.last()
        && is_implicit_imperative(analysis, last_ig, true)
    {
        out.write_str(".IMP")?;
        if !tail_has_agreement(last_ig.tail(analysis)) {
            out.write_str(".2SG")?;
        }
    }
    Ok(())
}
