//! Forward morphological inflection and derivation (`generate()`) backed by the static CSR
//! automaton (`automaton::table`) and zero-copy `KKL1` + `OverlayLexicon` stem reconstruction.

use std::borrow::Cow;

use crate::automaton::{
    Durum, EkId, baslangic_ref,
    guards::{GuardId, History, eval_guard},
    table::{PAT_EMPTY, state_edges, state_meta},
};
use crate::error::{KokekError, Result};
use crate::lexicon::{
    ExtRootFlags, FiilGovde, KokRef, LexiconView, Oznitelik, Pos, PronounKind, degisik_govde,
    son_unlu_duser_ref,
};
use crate::phonology::{Baglam, NextCharConstraint, kucult, realize_pattern, sapkasiz, unlu_mu};

/// Maximum consecutive empty-pattern (zero-surface) transitions allowed during forward generation.
/// The zero-edge subgraph is a strict DAG with longest valid chain = 6 (`SayiKok`/`SKok`/`FutPartAra`
/// -> `Kok` -> `Tekil` -> `Pnon` -> `NFiil` -> `NSimdiki` -> `NA3sgBos`); 8 provides headroom while
/// guaranteeing termination.
const MAX_ZERO_STEPS: u8 = 8;

/// Hard recursion bound for forward generation (matches analyzer `AZAMI_EK_DERINLIGI = 32` + zero steps).
const MAX_TOTAL_STEPS: u8 = 48;

/// Reconstructed surface stem entry for a canonical lexicon root.
pub(crate) struct ReconstructedStem<'a> {
    pub(crate) yuzey: Cow<'a, str>,
    pub(crate) unlu_ister: Option<bool>,
    pub(crate) degisik_zamir: bool,
    pub(crate) bilesik_govde: bool,
    pub(crate) fiil: FiilGovde,
}

/// Reconstructs all valid surface stems for `(kok, vowel_stem)` directly from `KKL1` attributes
/// and sparse tables (`extra_vstem`, `extra_comp`) without requiring any reverse `KKL1` table.
pub(crate) fn reconstruct_stems<'a>(
    kok: KokRef<'a>,
    vowel_stem: Option<&'a str>,
) -> Vec<ReconstructedStem<'a>> {
    let mut stems = Vec::with_capacity(3);
    if kok.tur == Pos::Verb {
        match kok.kok {
            "de" | "ye" => {
                let narrow = if kok.kok == "de" { "di" } else { "yi" };
                stems.push(ReconstructedStem {
                    yuzey: Cow::Borrowed(kok.kok),
                    unlu_ister: None,
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::DeYe,
                });
                stems.push(ReconstructedStem {
                    yuzey: Cow::Borrowed(narrow),
                    unlu_ister: None,
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::DiYi,
                });
                return stems;
            }
            "i" => {
                stems.push(ReconstructedStem {
                    yuzey: Cow::Borrowed(kok.kok),
                    unlu_ister: None,
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::Imek,
                });
                return stems;
            }
            "değil" => {
                stems.push(ReconstructedStem {
                    yuzey: Cow::Borrowed(kok.kok),
                    unlu_ister: None,
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::Degil,
                });
                return stems;
            }
            _ => {}
        }
        let oz = kok.oz;
        let asil_tur = if oz.dusme {
            FiilGovde::DusmeAsil
        } else {
            FiilGovde::Kok
        };
        stems.push(ReconstructedStem {
            yuzey: Cow::Borrowed(kok.kok),
            unlu_ister: if oz.yumusama { Some(false) } else { None },
            degisik_zamir: false,
            bilesik_govde: false,
            fiil: asil_tur,
        });
        if oz.yumusama {
            let voiced = vowel_stem.map(Cow::Borrowed).or_else(|| {
                let voice_only = Oznitelik {
                    yumusama: true,
                    ..Oznitelik::default()
                };
                degisik_govde(kok.kok, &voice_only).map(Cow::Owned)
            });
            if let Some(yuzey) = voiced {
                stems.push(ReconstructedStem {
                    yuzey,
                    unlu_ister: Some(true),
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::Kok,
                });
            }
        } else if oz.dusme {
            let mut chars: Vec<char> = kok.kok.chars().collect();
            let n = chars.len();
            if n >= 2 && !unlu_mu(chars[n - 1]) {
                chars.remove(n - 2);
                stems.push(ReconstructedStem {
                    yuzey: Cow::Owned(chars.into_iter().collect()),
                    unlu_ister: Some(true),
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::DusmeDegisik,
                });
            }
        } else if oz.ilerleyen_dusme {
            let mut chars: Vec<char> = kok.kok.chars().collect();
            if chars.len() > 1 {
                chars.pop();
                stems.push(ReconstructedStem {
                    yuzey: Cow::Owned(chars.into_iter().collect()),
                    unlu_ister: None,
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::Iyor,
                });
            }
        }
        return stems;
    }

    // Non-verb stems (exact mirror of `lexicon::Sozluk::kok_yerlestir` & `kokek-compiler`).
    if son_unlu_duser_ref(kok.kok, kok.tur) {
        let count = kok.kok.chars().count();
        let dropped: String = kok.kok.chars().take(count.saturating_sub(1)).collect();
        stems.push(ReconstructedStem {
            yuzey: Cow::Owned(dropped),
            unlu_ister: Some(false),
            degisik_zamir: false,
            bilesik_govde: false,
            fiil: FiilGovde::UnluDusmus,
        });
    }

    if let (Some(bk), Pos::Noun | Pos::ProperNoun | Pos::Adjective) = (kok.bilesik_kok, kok.tur) {
        stems.push(ReconstructedStem {
            yuzey: Cow::Borrowed(bk),
            unlu_ister: None,
            degisik_zamir: false,
            bilesik_govde: true,
            fiil: FiilGovde::Yok,
        });
    }

    let alt_stem = vowel_stem
        .map(Cow::Borrowed)
        .or_else(|| degisik_govde(kok.kok, &kok.oz).map(Cow::Owned));
    if let Some(alt) = alt_stem {
        stems.push(ReconstructedStem {
            yuzey: Cow::Borrowed(kok.kok),
            unlu_ister: Some(false),
            degisik_zamir: false,
            bilesik_govde: false,
            fiil: FiilGovde::Yok,
        });
        stems.push(ReconstructedStem {
            yuzey: alt,
            unlu_ister: Some(true),
            degisik_zamir: false,
            bilesik_govde: false,
            fiil: FiilGovde::Yok,
        });
    } else {
        stems.push(ReconstructedStem {
            yuzey: Cow::Borrowed(kok.kok),
            unlu_ister: None,
            degisik_zamir: false,
            bilesik_govde: false,
            fiil: FiilGovde::Yok,
        });
    }

    let special_pronoun = match (kok.tur, kok.kok) {
        (Pos::Pronoun(PronounKind::Personal), "ben") => Some("ban"),
        (Pos::Pronoun(PronounKind::Personal), "sen") => Some("san"),
        (Pos::Pronoun(PronounKind::Quantifier), "birbiri") => Some("birbir"),
        (Pos::Pronoun(PronounKind::Quantifier), "çoğu") => Some("çok"),
        (Pos::Pronoun(PronounKind::Quantifier), "öbürü") => Some("öbür"),
        (Pos::Pronoun(PronounKind::Quantifier), "birçoğu") => Some("birçok"),
        _ => None,
    };
    if let Some(sp) = special_pronoun {
        stems.push(ReconstructedStem {
            yuzey: Cow::Borrowed(sp),
            unlu_ister: None,
            degisik_zamir: true,
            bilesik_govde: false,
            fiil: FiilGovde::Yok,
        });
    }

    stems
}

fn stem_phon_context_for(
    kok: KokRef<'_>,
    stem: &ReconstructedStem<'_>,
    pron_override: Option<&str>,
) -> Option<Baglam> {
    use FiilGovde as F;
    let yuzey = stem.yuzey.as_ref();
    let use_surface = stem.degisik_zamir
        || stem.bilesik_govde
        || (matches!(stem.fiil, F::Iyor | F::DeYe | F::DiYi | F::Imek)
            && yuzey.chars().any(unlu_mu));
    let kaynak = if use_surface {
        yuzey
    } else {
        pron_override.or(kok.okunus).unwrap_or(kok.kok)
    };
    let mut b = Baglam::kokten(kaynak, kok.oz.ters_uyum)?;
    if stem.unlu_ister == Some(true) || (pron_override.is_none() && kok.okunus.is_none()) {
        b.son = yuzey.chars().last().unwrap_or(b.son);
    }
    if !use_surface && pron_override.is_none() && kok.okunus.is_none() {
        b.son = match b.son {
            'x' => 's',
            'q' => 'k',
            'w' => 'v',
            c => c,
        };
    }
    Some(b)
}

#[inline]
pub(crate) fn english_lower_sapkasiz(s: &str) -> String {
    let lower: String = s
        .chars()
        .map(|c| match c {
            'I' | 'İ' => 'i',
            _ => c.to_lowercase().next().unwrap_or(c),
        })
        .collect();
    sapkasiz(&lower)
}

#[inline]
fn constraint_from_stem(unlu_ister: Option<bool>) -> Option<NextCharConstraint> {
    match unlu_ister {
        Some(true) => Some(NextCharConstraint::RequiresVowel),
        Some(false) => Some(NextCharConstraint::ForbidsVowel),
        None => None,
    }
}

struct GenContext<'a> {
    kok: KokRef<'a>,
    total_morphemes: usize,
    buf: String,
    out: Vec<String>,
    furthest_consumed: usize,
    furthest_state: Durum,
    has_furthest: bool,
}

#[allow(clippy::too_many_arguments)]
fn gen_dfs(
    ctx: &mut GenContext<'_>,
    d: Durum,
    b: Baglam,
    h: History,
    remaining: &[EkId],
    pending: Option<NextCharConstraint>,
    zero_steps: u8,
    total_steps: u8,
) {
    let consumed = ctx.total_morphemes - remaining.len();
    if !ctx.has_furthest || consumed > ctx.furthest_consumed {
        ctx.has_furthest = true;
        ctx.furthest_consumed = consumed;
        ctx.furthest_state = d;
    }

    if remaining.is_empty()
        && state_meta(d).is_terminal()
        && pending != Some(NextCharConstraint::RequiresVowel)
        && !ctx.out.iter().any(|s| s == &ctx.buf)
    {
        ctx.out.push(ctx.buf.clone());
    }

    if total_steps >= MAX_TOTAL_STEPS {
        return;
    }

    let has_remaining = !remaining.is_empty();
    let next_wanted = remaining.first().copied();

    for &edge in state_edges(d) {
        if edge.requires_tail() && !has_remaining {
            continue;
        }
        if edge.guard != GuardId::Always && !eval_guard(edge.guard, ctx.kok, h) {
            continue;
        }

        let is_deriv = edge.is_derivation();
        if edge.pattern_id == PAT_EMPTY {
            // Optional explicit consumption if caller passed an empty-surface tag (`A3sg`, `Pnon`, `Nom`, `Pres`).
            if edge.morpheme != EkId::Zero && next_wanted == Some(edge.morpheme) {
                let next_h = h.step(d, edge.next, edge.morpheme, edge.is_caus_t(), is_deriv);
                gen_dfs(
                    ctx,
                    edge.next,
                    b,
                    next_h,
                    &remaining[1..],
                    pending,
                    0,
                    total_steps + 1,
                );
            }
            if zero_steps < MAX_ZERO_STEPS {
                let next_h = h.step(d, edge.next, edge.morpheme, edge.is_caus_t(), is_deriv);
                gen_dfs(
                    ctx,
                    edge.next,
                    b,
                    next_h,
                    remaining,
                    pending,
                    zero_steps + 1,
                    total_steps + 1,
                );
            }
            continue;
        }

        if next_wanted != Some(edge.morpheme) {
            continue;
        }

        let Some((surf_inline, b2, edge_constraint)) = realize_pattern(edge.pattern(), b) else {
            continue;
        };
        let surf = surf_inline.as_str();
        let next_h_base = h.step(d, edge.next, edge.morpheme, edge.is_caus_t(), is_deriv);

        if surf.is_empty() {
            gen_dfs(
                ctx,
                edge.next,
                b2,
                next_h_base,
                &remaining[1..],
                pending,
                0,
                total_steps + 1,
            );
            continue;
        }

        if let Some(req) = pending {
            let first_vowel = surf.chars().next().is_some_and(unlu_mu);
            let ok = match req {
                NextCharConstraint::RequiresVowel => first_vowel,
                NextCharConstraint::ForbidsVowel => !first_vowel,
            };
            if !ok {
                continue;
            }
        }

        let saved_len = ctx.buf.len();
        ctx.buf.push_str(surf);
        let next_h = next_h_base.commit_surface(edge.morpheme, is_deriv, unlu_mu(b2.son));
        gen_dfs(
            ctx,
            edge.next,
            b2,
            next_h,
            &remaining[1..],
            edge_constraint,
            0,
            total_steps + 1,
        );
        ctx.buf.truncate(saved_len);
    }
}

/// Generates all grammatically valid surface realizations for a single resolved `(kok, vowel_stem)`
/// pair (used for both lexicon roots and temporary OOV roots).
pub(crate) fn generate_for_kok_ref(
    kok: KokRef<'_>,
    vowel_stem: Option<&str>,
    morphemes: &[EkId],
    out: &mut Vec<String>,
    furthest: &mut Option<(usize, Durum)>,
) {
    generate_for_kok_ref_with_lex(None, kok, vowel_stem, morphemes, out, furthest);
}

fn generate_for_kok_ref_with_lex(
    lex: Option<LexiconView<'_>>,
    kok: KokRef<'_>,
    vowel_stem: Option<&str>,
    morphemes: &[EkId],
    out: &mut Vec<String>,
    furthest: &mut Option<(usize, Durum)>,
) {
    use FiilGovde as F;
    let stems = reconstruct_stems(kok, vowel_stem);
    for stem in &stems {
        if kok.tur == Pos::Abbreviation && stem.unlu_ister == Some(true) {
            continue;
        }
        let mut stem_constraint = if kok.tur == Pos::Abbreviation {
            None
        } else {
            constraint_from_stem(stem.unlu_ister)
        };
        if kok.ext_flags.contains(ExtRootFlags::OPT_LAST_VOWEL_DROP) {
            if kok.oz.yumusama {
                if stem.unlu_ister == Some(false) {
                    continue;
                }
            } else {
                stem_constraint = Some(NextCharConstraint::RequiresVowel);
            }
        }

        let d0 = baslangic_ref(kok, stem.degisik_zamir, stem.bilesik_govde, stem.fiil);
        let mut run_branch = |pron_override: Option<&str>| {
            let Some(b) = stem_phon_context_for(kok, stem, pron_override) else {
                return;
            };
            let h0 = History::for_root(kok, stem.bilesik_govde, unlu_mu(b.son));
            let mut ctx = GenContext {
                kok,
                total_morphemes: morphemes.len(),
                buf: stem.yuzey.as_ref().to_string(),
                out: Vec::new(),
                furthest_consumed: 0,
                furthest_state: d0,
                has_furthest: false,
            };
            gen_dfs(&mut ctx, d0, b, h0, morphemes, stem_constraint, 0, 0);
            for form in ctx.out {
                if !out.contains(&form) {
                    out.push(form);
                }
            }
            if ctx.has_furthest && furthest.is_none_or(|(best_c, _)| ctx.furthest_consumed > best_c)
            {
                *furthest = Some((ctx.furthest_consumed, ctx.furthest_state));
            }
        };

        let yuzey = stem.yuzey.as_ref();
        let use_surface = stem.degisik_zamir
            || stem.bilesik_govde
            || (matches!(stem.fiil, F::Iyor | F::DeYe | F::DiYi | F::Imek)
                && yuzey.chars().any(unlu_mu));
        if !use_surface
            && kok.okunus.is_some()
            && let (Some(lv), Some(rid)) = (lex, kok.root_id)
        {
            let mut any = false;
            for (pron_idx, pron) in lv.root_pronunciations(rid).enumerate() {
                any = true;
                if pron_idx > 0 && morphemes.is_empty() {
                    continue;
                }
                run_branch(Some(pron));
            }
            if !any {
                run_branch(None);
            }
        } else {
            run_branch(None);
        }
    }
}

/// Generates ONLY the realized suffix string for a fixed, unmutated base (used by `attach()` for
/// numerals, abbreviations, proper nouns, and `ApostrophePolicy::Always`).
pub(crate) fn generate_suffix_only(
    kok: KokRef<'_>,
    b: Baglam,
    d0: Durum,
    morphemes: &[EkId],
) -> Option<String> {
    let h0 = History::for_root(kok, false, unlu_mu(b.son));
    let mut ctx = GenContext {
        kok,
        total_morphemes: morphemes.len(),
        buf: String::new(),
        out: Vec::new(),
        furthest_consumed: 0,
        furthest_state: d0,
        has_furthest: false,
    };
    gen_dfs(&mut ctx, d0, b, h0, morphemes, None, 0, 0);
    ctx.out.into_iter().next()
}

/// Public backend for [`crate::Analyzer::generate`].
pub(crate) fn generate_forms(
    lex: LexiconView<'_>,
    root: &str,
    pos: Pos,
    morphemes: &[EkId],
) -> Result<Vec<String>> {
    let norm = sapkasiz(&kucult(root));
    let mut found_root = false;
    let mut out: Vec<String> = Vec::new();
    let mut furthest: Option<(usize, Durum)> = None;

    lex.for_each_canonical_root(&norm, |kok, vstem| {
        if kok.tur == pos {
            found_root = true;
            generate_for_kok_ref_with_lex(
                Some(lex),
                kok,
                vstem,
                morphemes,
                &mut out,
                &mut furthest,
            );
        }
    });

    if root.contains('I') {
        let en_norm = english_lower_sapkasiz(root);
        if en_norm != norm {
            lex.for_each_canonical_root(&en_norm, |kok, vstem| {
                if kok.tur == pos && kok.ext_flags.contains(ExtRootFlags::LOCALE_EN) {
                    found_root = true;
                    generate_for_kok_ref_with_lex(
                        Some(lex),
                        kok,
                        vstem,
                        morphemes,
                        &mut out,
                        &mut furthest,
                    );
                }
            });
        }
    }

    if !found_root {
        return Err(KokekError::UnknownRoot {
            root: root.to_string(),
            pos,
        });
    }

    if out.is_empty() {
        let (consumed, state) = furthest.unwrap_or((0, Durum::Kok));
        let blocking = morphemes
            .get(consumed)
            .map_or_else(|| "<end>".to_string(), |m| m.as_str().to_string());
        return Err(KokekError::InvalidMorphemeSequence {
            state: state.name(),
            morpheme: blocking,
        });
    }

    Ok(out)
}
