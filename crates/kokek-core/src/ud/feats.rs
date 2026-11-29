//! Deterministic Universal Dependencies v2 morphological feature projection (`UdFeats`).
//!
//! Always compiled under pure `MIT OR Apache-2.0` with zero model weights and zero external
//! dependencies. Tracks inflectional groups (IGs) across derivational boundaries so [`UdFeats`]
//! always reflects the **final** derived inflectional group.

use std::fmt;

use crate::automaton::{Analysis, MorphemeId};
use crate::format::ig::{
    IG_FLAG_PARTICIPLE_NOMINALIZED, is_lexical_derivation, split_inflectional_groups,
};
use crate::types::{Pos, PronounKind};

/// Structured UD v2 morphological features (formats canonically in alphabetical key order as
/// `Case=Abl|Number=Plur|...`, or `_` when empty).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct UdFeats {
    pub abbr: Option<bool>,
    pub aspect: Option<&'static str>,
    pub case: Option<&'static str>,
    pub evident: Option<&'static str>,
    pub mood: Option<&'static str>,
    pub num_type: Option<&'static str>,
    pub number: Option<&'static str>,
    pub number_psor: Option<&'static str>,
    pub person: Option<&'static str>,
    pub person_psor: Option<&'static str>,
    pub polarity: Option<&'static str>,
    pub pron_type: Option<&'static str>,
    pub reflex: Option<bool>,
    pub tense: Option<&'static str>,
    pub verb_form: Option<&'static str>,
    pub voice: Option<&'static str>,
}

impl UdFeats {
    /// Returns `true` iff no UD v2 feature is set (in which case [`fmt::Display`] writes `"_"`).
    pub fn is_empty(&self) -> bool {
        self.abbr != Some(true)
            && self.aspect.is_none()
            && self.case.is_none()
            && self.evident.is_none()
            && self.mood.is_none()
            && self.number.is_none()
            && self.number_psor.is_none()
            && self.num_type.is_none()
            && self.person.is_none()
            && self.person_psor.is_none()
            && self.polarity.is_none()
            && self.pron_type.is_none()
            && self.reflex != Some(true)
            && self.tense.is_none()
            && self.verb_form.is_none()
            && self.voice.is_none()
    }

    /// Returns all active `(key, value)` pairs in canonical UD v2 alphabetical key order
    /// (case-insensitive ASCII sort: `Abbr`, `Aspect`, `Case`, `Evident`, `Mood`, `Number`,
    /// `Number[psor]`, `NumType`, `Person`, `Person[psor]`, `Polarity`, `PronType`, `Reflex`,
    /// `Tense`, `VerbForm`, `Voice`).
    pub fn as_pairs(&self) -> Vec<(&'static str, &'static str)> {
        let mut out = Vec::with_capacity(8);
        self.for_each_pair(|k, v| out.push((k, v)));
        out
    }

    /// Looks up an active feature value by its canonical UD v2 feature name (e.g. `"Case"`,
    /// `"Number[psor]"`, `"VerbForm"`, `"Abbr"`).
    pub fn get(&self, key: &str) -> Option<&'static str> {
        match key {
            "Abbr" => (self.abbr == Some(true)).then_some("Yes"),
            "Aspect" => self.aspect,
            "Case" => self.case,
            "Evident" => self.evident,
            "Mood" => self.mood,
            "Number" => self.number,
            "Number[psor]" => self.number_psor,
            "NumType" => self.num_type,
            "Person" => self.person,
            "Person[psor]" => self.person_psor,
            "Polarity" => self.polarity,
            "PronType" => self.pron_type,
            "Reflex" => (self.reflex == Some(true)).then_some("Yes"),
            "Tense" => self.tense,
            "VerbForm" => self.verb_form,
            "Voice" => self.voice,
            _ => None,
        }
    }

    #[inline]
    fn for_each_pair(&self, mut f: impl FnMut(&'static str, &'static str)) {
        if self.abbr == Some(true) {
            f("Abbr", "Yes");
        }
        if let Some(v) = self.aspect {
            f("Aspect", v);
        }
        if let Some(v) = self.case {
            f("Case", v);
        }
        if let Some(v) = self.evident {
            f("Evident", v);
        }
        if let Some(v) = self.mood {
            f("Mood", v);
        }
        if let Some(v) = self.number {
            f("Number", v);
        }
        if let Some(v) = self.number_psor {
            f("Number[psor]", v);
        }
        if let Some(v) = self.num_type {
            f("NumType", v);
        }
        if let Some(v) = self.person {
            f("Person", v);
        }
        if let Some(v) = self.person_psor {
            f("Person[psor]", v);
        }
        if let Some(v) = self.polarity {
            f("Polarity", v);
        }
        if let Some(v) = self.pron_type {
            f("PronType", v);
        }
        if self.reflex == Some(true) {
            f("Reflex", "Yes");
        }
        if let Some(v) = self.tense {
            f("Tense", v);
        }
        if let Some(v) = self.verb_form {
            f("VerbForm", v);
        }
        if let Some(v) = self.voice {
            f("Voice", v);
        }
    }
}

impl fmt::Display for UdFeats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        let mut res = Ok(());
        self.for_each_pair(|k, v| {
            if res.is_err() {
                return;
            }
            if !first {
                res = f.write_str("|");
            }
            first = false;
            if res.is_ok() {
                res = write!(f, "{k}={v}");
            }
        });
        res?;
        if first {
            f.write_str("_")?;
        }
        Ok(())
    }
}

#[cfg(feature = "serde")]
mod serde_de {
    use super::UdFeats;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct UdFeatsOwned {
        #[serde(default)]
        abbr: Option<bool>,
        #[serde(default)]
        aspect: Option<String>,
        #[serde(default)]
        case: Option<String>,
        #[serde(default)]
        evident: Option<String>,
        #[serde(default)]
        mood: Option<String>,
        #[serde(default)]
        num_type: Option<String>,
        #[serde(default)]
        number: Option<String>,
        #[serde(default)]
        number_psor: Option<String>,
        #[serde(default)]
        person: Option<String>,
        #[serde(default)]
        person_psor: Option<String>,
        #[serde(default)]
        polarity: Option<String>,
        #[serde(default)]
        pron_type: Option<String>,
        #[serde(default)]
        reflex: Option<bool>,
        #[serde(default)]
        tense: Option<String>,
        #[serde(default)]
        verb_form: Option<String>,
        #[serde(default)]
        voice: Option<String>,
    }

    fn intern_opt<E: serde::de::Error>(
        field: &str,
        raw: Option<String>,
        allowed: &[&'static str],
    ) -> Result<Option<&'static str>, E> {
        let Some(val) = raw else {
            return Ok(None);
        };
        allowed
            .iter()
            .copied()
            .find(|&cand| cand == val)
            .map(Some)
            .ok_or_else(|| E::custom(format!("unknown UD v2 {field} value: {val:?}")))
    }

    impl<'de> Deserialize<'de> for UdFeats {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let owned = UdFeatsOwned::deserialize(deserializer)?;
            Ok(Self {
                abbr: owned.abbr,
                aspect: intern_opt(
                    "aspect",
                    owned.aspect,
                    &["Perf", "Prog", "Hab", "Prosp", "Imp"],
                )?,
                case: intern_opt(
                    "case",
                    owned.case,
                    &["Nom", "Acc", "Dat", "Loc", "Abl", "Gen", "Ins", "Equ"],
                )?,
                evident: intern_opt("evident", owned.evident, &["Fh", "Nfh"])?,
                mood: intern_opt(
                    "mood",
                    owned.mood,
                    &["Ind", "Imp", "Opt", "Des", "Nec", "Cnd", "Pot", "Gen"],
                )?,
                num_type: intern_opt("num_type", owned.num_type, &["Card", "Ord", "Dist"])?,
                number: intern_opt("number", owned.number, &["Sing", "Plur"])?,
                number_psor: intern_opt("number_psor", owned.number_psor, &["Sing", "Plur"])?,
                person: intern_opt("person", owned.person, &["1", "2", "3"])?,
                person_psor: intern_opt("person_psor", owned.person_psor, &["1", "2", "3"])?,
                polarity: intern_opt("polarity", owned.polarity, &["Pos", "Neg"])?,
                pron_type: intern_opt(
                    "pron_type",
                    owned.pron_type,
                    &["Prs", "Dem", "Int", "Ind", "Rcp", "Neg"],
                )?,
                reflex: owned.reflex,
                tense: intern_opt("tense", owned.tense, &["Pres", "Past", "Fut", "Pqp"])?,
                verb_form: intern_opt(
                    "verb_form",
                    owned.verb_form,
                    &["Fin", "Vnoun", "Part", "Conv"],
                )?,
                voice: intern_opt(
                    "voice",
                    owned.voice,
                    &["Pass", "Cau", "Rfl", "Rcp", "CauPass"],
                )?,
            })
        }
    }
}

/// Resets per-IG features when a denominal/deadjectival lexical derivation opens a new IG.
#[inline]
fn reset_lexical_ig(feats: &mut UdFeats) {
    *feats = UdFeats::default();
}

/// Clears nominal/finite-only slots when a verb enters a non-finite verbal IG (`Vnoun`/`Part`/`Conv`),
/// preserving stem-level `voice`, `polarity`, and potential `mood`.
#[inline]
fn begin_nonfinite_ig(feats: &mut UdFeats) {
    let voice = feats.voice;
    let polarity = feats.polarity;
    let pot_mood = (feats.mood == Some("Pot")).then_some("Pot");
    *feats = UdFeats {
        voice,
        polarity,
        mood: pot_mood,
        ..UdFeats::default()
    };
}

impl Analysis {
    /// Projects `(self.pos, &self.morphemes)` to a deterministic Universal Dependencies v2 [`UdFeats`]
    /// bundle reflecting the **final** derived inflectional group.
    pub fn to_ud_feats(&self) -> UdFeats {
        let mut feats = UdFeats::default();
        let igs = split_inflectional_groups(self);
        let mut cur_pos = self.pos;
        let mut has_nominal_inflection = false;
        let mut has_copular_tense = false;

        // Root-level lexical features (IG 0).
        match self.pos {
            Pos::Abbreviation => {
                feats.abbr = Some(true);
            }
            Pos::Numeral => {
                feats.num_type = Some(if self.root.ends_with('.') {
                    "Ord"
                } else if let Some((_, kind, _)) = super::sayi_temel_koku(&self.root) {
                    kind.as_str()
                } else {
                    "Card"
                });
            }
            Pos::Pronoun(z) => match z {
                PronounKind::Personal => {
                    feats.pron_type = Some("Prs");
                    match self.root.as_str() {
                        "ben" => {
                            feats.person = Some("1");
                            feats.number = Some("Sing");
                        }
                        "sen" => {
                            feats.person = Some("2");
                            feats.number = Some("Sing");
                        }
                        "o" => {
                            feats.person = Some("3");
                            feats.number = Some("Sing");
                        }
                        "biz" => {
                            feats.person = Some("1");
                            feats.number = Some("Plur");
                        }
                        "siz" => {
                            feats.person = Some("2");
                            feats.number = Some("Plur");
                        }
                        _ => {}
                    }
                }
                PronounKind::Demonstrative => {
                    feats.pron_type = Some("Dem");
                }
                PronounKind::Question => {
                    feats.pron_type = Some("Int");
                }
                PronounKind::Reflexive => {
                    feats.pron_type = Some("Prs");
                    feats.reflex = Some(true);
                }
                PronounKind::Quantifier | PronounKind::Other => {
                    feats.pron_type = Some(match self.root.as_str() {
                        "birbiri" => "Rcp",
                        "hiçbiri" | "hiçkimse" => "Neg",
                        _ => "Ind",
                    });
                }
            },
            Pos::Verb if self.root == "değil" => {
                feats.polarity = Some("Neg");
            }
            _ => {}
        }

        // Walk the shared IG chain from `format::ig::split_inflectional_groups`.
        for (g, &ig) in igs.iter().enumerate() {
            if g > 0
                && let Some(deriv) = ig.derivation
            {
                if is_lexical_derivation(deriv)
                    || matches!(deriv, MorphemeId::Rel | MorphemeId::AsIf)
                {
                    reset_lexical_ig(&mut feats);
                    cur_pos = ig.pos;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                } else {
                    match deriv {
                        MorphemeId::Zero => {
                            // Preserve prior nominal/numeral features across zero-derivation
                            // (`Adj/Num -> Noun` or nominal copula `Zero -> Verb`).
                            if ig.is_zero_copula() {
                                has_copular_tense = true;
                            } else {
                                has_nominal_inflection = true;
                            }
                        }
                        MorphemeId::Pass => {
                            feats.voice = match feats.voice {
                                Some("Cau" | "CauPass") => Some("CauPass"),
                                _ => Some("Pass"),
                            };
                            cur_pos = Pos::Verb;
                        }
                        MorphemeId::Caus => {
                            feats.voice = match feats.voice {
                                Some("Pass" | "CauPass") => Some("CauPass"),
                                _ => Some("Cau"),
                            };
                            cur_pos = Pos::Verb;
                        }
                        MorphemeId::Reflex => {
                            feats.voice = Some("Rfl");
                            cur_pos = Pos::Verb;
                        }
                        MorphemeId::Recip => {
                            feats.voice = Some("Rcp");
                            cur_pos = Pos::Verb;
                        }
                        MorphemeId::Able => {
                            feats.mood = Some("Pot");
                            cur_pos = Pos::Verb;
                        }
                        MorphemeId::EverSince
                        | MorphemeId::Repeat
                        | MorphemeId::Almost
                        | MorphemeId::Hastily
                        | MorphemeId::Stay
                        | MorphemeId::Start => {
                            cur_pos = Pos::Verb;
                        }
                        MorphemeId::Inf1
                        | MorphemeId::Inf2
                        | MorphemeId::Inf3
                        | MorphemeId::ActOf
                        | MorphemeId::NotState => {
                            begin_nonfinite_ig(&mut feats);
                            feats.verb_form = Some("Vnoun");
                            feats.polarity.get_or_insert("Pos");
                            cur_pos = Pos::Noun;
                            has_nominal_inflection = false;
                            has_copular_tense = false;
                        }
                        MorphemeId::PastPart => {
                            begin_nonfinite_ig(&mut feats);
                            feats.verb_form = Some("Part");
                            feats.tense = Some("Past");
                            feats.polarity.get_or_insert("Pos");
                            cur_pos = Pos::Adjective;
                            has_nominal_inflection = false;
                            has_copular_tense = false;
                        }
                        MorphemeId::FutPart => {
                            begin_nonfinite_ig(&mut feats);
                            feats.verb_form = Some("Part");
                            feats.tense = Some("Fut");
                            feats.polarity.get_or_insert("Pos");
                            cur_pos = Pos::Adjective;
                            has_nominal_inflection = false;
                            has_copular_tense = false;
                        }
                        MorphemeId::NarrPart => {
                            begin_nonfinite_ig(&mut feats);
                            feats.verb_form = Some("Part");
                            feats.tense = Some("Past");
                            feats.evident = Some("Nfh");
                            feats.polarity.get_or_insert("Pos");
                            cur_pos = Pos::Adjective;
                            has_nominal_inflection = false;
                            has_copular_tense = false;
                        }
                        MorphemeId::PresPart => {
                            begin_nonfinite_ig(&mut feats);
                            feats.verb_form = Some("Part");
                            feats.tense = Some("Pres");
                            feats.polarity.get_or_insert("Pos");
                            cur_pos = Pos::Adjective;
                            has_nominal_inflection = false;
                            has_copular_tense = false;
                        }
                        MorphemeId::AorPart => {
                            begin_nonfinite_ig(&mut feats);
                            feats.verb_form = Some("Part");
                            feats.aspect = Some("Hab");
                            feats.tense = Some("Pres");
                            feats.polarity.get_or_insert("Pos");
                            cur_pos = Pos::Adjective;
                            has_nominal_inflection = false;
                            has_copular_tense = false;
                        }
                        MorphemeId::FeelLike => {
                            begin_nonfinite_ig(&mut feats);
                            feats.verb_form = Some("Part");
                            feats.polarity.get_or_insert("Pos");
                            cur_pos = Pos::Adjective;
                            has_nominal_inflection = false;
                            has_copular_tense = false;
                        }
                        MorphemeId::While => {
                            feats.verb_form = Some("Conv");
                            if cur_pos == Pos::Verb {
                                feats.polarity.get_or_insert("Pos");
                            }
                            cur_pos = Pos::Adverb;
                        }
                        MorphemeId::When
                        | MorphemeId::SinceDoingSo
                        | MorphemeId::ByDoingSo
                        | MorphemeId::Adamantly
                        | MorphemeId::AfterDoingSo
                        | MorphemeId::AsLongAs => {
                            begin_nonfinite_ig(&mut feats);
                            feats.verb_form = Some("Conv");
                            feats.polarity.get_or_insert("Pos");
                            cur_pos = Pos::Adverb;
                            has_nominal_inflection = false;
                            has_copular_tense = false;
                        }
                        MorphemeId::WithoutHavingDoneSo => {
                            begin_nonfinite_ig(&mut feats);
                            feats.verb_form = Some("Conv");
                            feats.polarity = Some("Neg");
                            cur_pos = Pos::Adverb;
                            has_nominal_inflection = false;
                            has_copular_tense = false;
                        }
                        MorphemeId::WithoutBeingAbleToHaveDoneSo => {
                            begin_nonfinite_ig(&mut feats);
                            feats.verb_form = Some("Conv");
                            feats.polarity = Some("Neg");
                            feats.mood = Some("Pot");
                            cur_pos = Pos::Adverb;
                            has_nominal_inflection = false;
                            has_copular_tense = false;
                        }
                        _ => {}
                    }
                }
            }

            let in_participle =
                (ig.flags & IG_FLAG_PARTICIPLE_NOMINALIZED) != 0 || feats.verb_form == Some("Part");
            let is_zero_cop = ig.is_zero_copula();

            for ek in ig.tail(self) {
                match ek.id {
                    MorphemeId::Ord => feats.num_type = Some("Ord"),
                    MorphemeId::Dist => feats.num_type = Some("Dist"),

                    MorphemeId::Unable => {
                        feats.mood = Some("Pot");
                        feats.polarity = Some("Neg");
                        cur_pos = Pos::Verb;
                    }
                    MorphemeId::Neg => {
                        feats.polarity = Some("Neg");
                    }

                    MorphemeId::Pres => {
                        feats.tense = Some("Pres");
                        if cur_pos == Pos::Verb && !is_zero_cop {
                            feats.verb_form = Some("Fin");
                        } else {
                            has_copular_tense = true;
                        }
                    }
                    MorphemeId::Past => {
                        if feats.tense == Some("Past") {
                            feats.tense = Some("Pqp");
                        } else {
                            feats.tense = Some("Past");
                        }
                        feats.aspect.get_or_insert("Perf");
                        if cur_pos == Pos::Verb && !is_zero_cop {
                            feats.verb_form = Some("Fin");
                        } else {
                            has_copular_tense = true;
                        }
                    }
                    MorphemeId::Narr => {
                        feats.evident = Some("Nfh");
                        feats.tense = Some("Past");
                        feats.aspect.get_or_insert("Perf");
                        if cur_pos == Pos::Verb && !is_zero_cop {
                            feats.verb_form = Some("Fin");
                        } else {
                            has_copular_tense = true;
                        }
                    }
                    MorphemeId::Prog1 | MorphemeId::Prog2 => {
                        feats.aspect = Some("Prog");
                        feats.tense = Some("Pres");
                        feats.verb_form = Some("Fin");
                    }
                    MorphemeId::Aor => {
                        feats.aspect = Some("Hab");
                        feats.tense = Some("Pres");
                        feats.verb_form = Some("Fin");
                    }
                    MorphemeId::Fut => {
                        feats.aspect = Some("Prosp");
                        feats.tense = Some("Fut");
                        feats.verb_form = Some("Fin");
                    }
                    MorphemeId::Opt => {
                        feats.mood.get_or_insert("Opt");
                        feats.verb_form = Some("Fin");
                    }
                    MorphemeId::Desr => {
                        feats.mood.get_or_insert("Des");
                        feats.verb_form = Some("Fin");
                    }
                    MorphemeId::Neces => {
                        feats.mood.get_or_insert("Nec");
                        feats.verb_form = Some("Fin");
                    }
                    MorphemeId::Cond => {
                        feats.mood = Some("Cnd");
                        if cur_pos == Pos::Verb && !is_zero_cop {
                            feats.verb_form = Some("Fin");
                        } else {
                            has_copular_tense = true;
                        }
                    }
                    MorphemeId::Cop => {
                        feats.mood = Some("Gen");
                        if cur_pos == Pos::Verb && !is_zero_cop {
                            feats.verb_form.get_or_insert("Fin");
                        } else {
                            has_copular_tense = true;
                        }
                    }

                    MorphemeId::A1sg => {
                        feats.person = Some("1");
                        feats.number = Some("Sing");
                    }
                    MorphemeId::A2sg => {
                        feats.person = Some("2");
                        feats.number = Some("Sing");
                    }
                    MorphemeId::A3sg => {
                        feats.person = Some("3");
                        feats.number = Some("Sing");
                    }
                    MorphemeId::A1pl => {
                        feats.person = Some("1");
                        feats.number = Some("Plur");
                    }
                    MorphemeId::A2pl => {
                        feats.person = Some("2");
                        feats.number = Some("Plur");
                    }
                    MorphemeId::A3pl => {
                        feats.person = Some("3");
                        feats.number = Some("Plur");
                        if cur_pos != Pos::Verb && !in_participle {
                            has_nominal_inflection = true;
                        }
                    }

                    MorphemeId::P1sg => {
                        feats.person_psor = Some("1");
                        feats.number_psor = Some("Sing");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::P2sg => {
                        feats.person_psor = Some("2");
                        feats.number_psor = Some("Sing");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::P3sg => {
                        feats.person_psor = Some("3");
                        feats.number_psor = Some("Sing");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::P1pl => {
                        feats.person_psor = Some("1");
                        feats.number_psor = Some("Plur");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::P2pl => {
                        feats.person_psor = Some("2");
                        feats.number_psor = Some("Plur");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::P3pl => {
                        feats.person_psor = Some("3");
                        feats.number_psor = Some("Plur");
                        has_nominal_inflection = true;
                    }

                    MorphemeId::Nom => {
                        feats.case = Some("Nom");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::Acc => {
                        feats.case = Some("Acc");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::Dat => {
                        feats.case = Some("Dat");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::Loc => {
                        feats.case = Some("Loc");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::Abl => {
                        feats.case = Some("Abl");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::Gen => {
                        feats.case = Some("Gen");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::Ins => {
                        feats.case = Some("Ins");
                        has_nominal_inflection = true;
                    }
                    MorphemeId::Equ => {
                        feats.case = Some("Equ");
                        has_nominal_inflection = true;
                    }

                    _ => {}
                }
            }
        }

        // Finalize defaults for the final active IG.
        match cur_pos {
            Pos::Verb => {
                if feats.verb_form.is_none() {
                    feats.verb_form = Some("Fin");
                    if self.root == "değil" {
                        feats.mood.get_or_insert("Ind");
                        feats.number.get_or_insert("Sing");
                        feats.person.get_or_insert("3");
                    } else if feats.tense.is_none() && feats.mood.is_none() {
                        // Bare verb stem / imperative (`gel`, `gelme`, `gelin`, `gelsin`).
                        feats.mood = Some("Imp");
                        feats.number.get_or_insert("Sing");
                        feats.person.get_or_insert("2");
                    }
                }
                if feats.verb_form == Some("Fin") {
                    feats.mood.get_or_insert("Ind");
                    feats.polarity.get_or_insert("Pos");
                    feats.number.get_or_insert("Sing");
                    feats.person.get_or_insert("3");
                }
            }
            Pos::Noun | Pos::ProperNoun | Pos::Abbreviation | Pos::Pronoun(_) => {
                feats.case.get_or_insert("Nom");
                feats.number.get_or_insert("Sing");
                feats.person.get_or_insert("3");
            }
            Pos::Numeral => {
                if has_nominal_inflection || has_copular_tense {
                    feats.case.get_or_insert("Nom");
                    feats.number.get_or_insert("Sing");
                    feats.person.get_or_insert("3");
                }
            }
            Pos::Adjective => {
                if feats.verb_form.is_none() && has_nominal_inflection {
                    feats.case.get_or_insert("Nom");
                    feats.number.get_or_insert("Sing");
                    feats.person.get_or_insert("3");
                }
            }
            Pos::Postposition | Pos::Question | Pos::Adverb => {
                if has_nominal_inflection {
                    feats.case.get_or_insert("Nom");
                    feats.number.get_or_insert("Sing");
                    feats.person.get_or_insert("3");
                }
            }
            Pos::Conjunction | Pos::Interjection | Pos::Determiner | Pos::Duplicator => {}
        }

        feats
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::Analyzer;

    fn find_parse(c: &Analyzer, word: &str, pred: impl Fn(&Analysis) -> bool) -> Analysis {
        c.analyze(word)
            .into_iter()
            .find(pred)
            .unwrap_or_else(|| panic!("no matching parse for {word:?}"))
    }

    #[test]
    fn ud_feats_spec_examples_and_alphabetical_order() {
        let c = Analyzer::new();

        // Spec example 1: "kitaplarımızdan"
        let p1 = find_parse(&c, "kitaplarımızdan", |a| {
            a.root == "kitap" && a.pos == Pos::Noun
        });
        let f1 = p1.to_ud_feats();
        assert_eq!(
            f1.to_string(),
            "Case=Abl|Number=Plur|Number[psor]=Plur|Person=3|Person[psor]=1"
        );
        assert!(!f1.is_empty());
        assert_eq!(f1.get("Case"), Some("Abl"));
        assert_eq!(f1.get("Number[psor]"), Some("Plur"));
        assert_eq!(f1.get("Person[psor]"), Some("1"));
        assert_eq!(f1.get("NonExistent"), None);
        assert_eq!(
            f1.as_pairs(),
            vec![
                ("Case", "Abl"),
                ("Number", "Plur"),
                ("Number[psor]", "Plur"),
                ("Person", "3"),
                ("Person[psor]", "1"),
            ]
        );

        // Spec example 2: "okuyamadım"
        let p2 = find_parse(&c, "okuyamadım", |a| a.root == "oku" && a.pos == Pos::Verb);
        let f2 = p2.to_ud_feats();
        assert_eq!(
            f2.to_string(),
            "Aspect=Perf|Mood=Pot|Number=Sing|Person=1|Polarity=Neg|Tense=Past|VerbForm=Fin"
        );
    }

    #[test]
    fn ud_feats_final_inflectional_group_and_categories() {
        let c = Analyzer::new();

        // Derivational boundary resets prior IG: "evdekiler" (ev+de+ki+ler -> NO Case=Loc leak).
        let evdekiler = find_parse(&c, "evdekiler", |a| {
            a.root == "ev" && a.morphemes.iter().any(|e| e.id == MorphemeId::Rel)
        });
        let fe = evdekiler.to_ud_feats();
        assert_eq!(fe.get("Case"), Some("Nom"));
        assert_eq!(fe.get("Number"), Some("Plur"));

        // "önemli" (önem+li -> plain derived Adj -> "_")
        let onemli = find_parse(&c, "önemli", |a| {
            a.root == "önem" && a.derived_pos() == Pos::Adjective
        });
        let fo = onemli.to_ud_feats();
        assert!(fo.is_empty());
        assert_eq!(fo.to_string(), "_");

        // "temizleşti" (temiz+leş+ti -> derived Verb + Past)
        let temizlesti = find_parse(&c, "temizleşti", |a| a.root == "temiz");
        assert_eq!(
            temizlesti.to_ud_feats().to_string(),
            "Aspect=Perf|Mood=Ind|Number=Sing|Person=3|Polarity=Pos|Tense=Past|VerbForm=Fin"
        );

        // Causative + Passive + Negation: "okutulmadı"
        let okutulmadi = find_parse(&c, "okutulmadı", |a| a.root == "oku");
        assert_eq!(
            okutulmadi.to_ud_feats().to_string(),
            "Aspect=Perf|Mood=Ind|Number=Sing|Person=3|Polarity=Neg|Tense=Past|VerbForm=Fin|Voice=CauPass"
        );

        // Pluperfect + Evident=Nfh: "gelmişti"
        let gelmisti = find_parse(&c, "gelmişti", |a| a.root == "gel");
        assert_eq!(
            gelmisti.to_ud_feats().to_string(),
            "Aspect=Perf|Evident=Nfh|Mood=Ind|Number=Sing|Person=3|Polarity=Pos|Tense=Pqp|VerbForm=Fin"
        );

        // Verbal noun: "okumaktan"
        let okumaktan = find_parse(&c, "okumaktan", |a| a.root == "oku");
        assert_eq!(
            okumaktan.to_ud_feats().to_string(),
            "Case=Abl|Number=Sing|Person=3|Polarity=Pos|VerbForm=Vnoun"
        );

        // Participle with possessive: "okuduğum"
        let okudugum = find_parse(&c, "okuduğum", |a| {
            a.root == "oku" && a.morphemes.iter().any(|e| e.id == MorphemeId::PastPart)
        });
        assert_eq!(
            okudugum.to_ud_feats().to_string(),
            "Number[psor]=Sing|Person[psor]=1|Polarity=Pos|Tense=Past|VerbForm=Part"
        );

        // Converb: "okuyamadan"
        let okuyamadan = find_parse(&c, "okuyamadan", |a| a.root == "oku");
        assert_eq!(
            okuyamadan.to_ud_feats().to_string(),
            "Mood=Pot|Polarity=Neg|VerbForm=Conv"
        );

        // Imperative: "gel" & "gelme"
        let gel = find_parse(&c, "gel", |a| a.root == "gel" && a.pos == Pos::Verb);
        assert_eq!(
            gel.to_ud_feats().to_string(),
            "Mood=Imp|Number=Sing|Person=2|Polarity=Pos|VerbForm=Fin"
        );
        let gelme = find_parse(&c, "gelme", |a| {
            a.root == "gel"
                && a.pos == Pos::Verb
                && a.morphemes.iter().any(|e| e.id == MorphemeId::Neg)
        });
        assert_eq!(
            gelme.to_ud_feats().to_string(),
            "Mood=Imp|Number=Sing|Person=2|Polarity=Neg|VerbForm=Fin"
        );

        // Pronouns, Reflexive, Abbreviation, Numeral (Number < NumType alphabetical order!)
        let benim = find_parse(&c, "benim", |a| {
            a.root == "ben" && a.morphemes.iter().any(|e| e.id == MorphemeId::Gen)
        });
        assert_eq!(
            benim.to_ud_feats().to_string(),
            "Case=Gen|Number=Sing|Person=1|PronType=Prs"
        );

        let kendim = find_parse(&c, "kendim", |a| a.root == "kendi");
        assert_eq!(
            kendim.to_ud_feats().to_string(),
            "Case=Nom|Number=Sing|Number[psor]=Sing|Person=3|Person[psor]=1|PronType=Prs|Reflex=Yes"
        );

        let abdye = find_parse(&c, "ABD'ye", |a| a.pos == Pos::Abbreviation);
        assert_eq!(
            abdye.to_ud_feats().to_string(),
            "Abbr=Yes|Case=Dat|Number=Sing|Person=3"
        );

        let yil = find_parse(&c, "1923'te", |a| a.pos == Pos::Numeral);
        assert_eq!(
            yil.to_ud_feats().to_string(),
            "Case=Loc|Number=Sing|NumType=Card|Person=3"
        );

        // Lexicalized & dotted ordinals (`NumType=Ord`) and distributives (`NumType=Dist`)
        // directly from `analyze()` (as well as `lemma_candidates()`).
        for (word, expected_num_type) in [
            ("birinci", "Ord"),
            ("beşinci", "Ord"),
            ("5.", "Ord"),
            ("5.'si", "Ord"),
            ("ikişer", "Dist"),
            ("üçer", "Dist"),
            ("beş", "Card"),
        ] {
            let p = find_parse(&c, word, |a| a.pos == Pos::Numeral);
            assert_eq!(
                p.to_ud_feats().get("NumType"),
                Some(expected_num_type),
                "NumType mismatch for {word:?}: {:?}",
                p.to_ud_feats()
            );
        }
        let birincisi = find_parse(&c, "birincisi", |a| a.pos == Pos::Numeral);
        assert_eq!(
            birincisi.to_ud_feats().to_string(),
            "Case=Nom|Number=Sing|Number[psor]=Sing|NumType=Ord|Person=3|Person[psor]=3"
        );
        let ikiser_lemma = c
            .lemma_candidates("ikişer")
            .into_iter()
            .find(|a| a.root == "iki")
            .unwrap();
        assert_eq!(ikiser_lemma.to_ud_feats().get("NumType"), Some("Dist"));

        // Closed class conjunction: "ve" -> "_"
        let ve = find_parse(&c, "ve", |a| a.pos == Pos::Conjunction);
        assert!(ve.to_ud_feats().is_empty());
        assert_eq!(ve.to_ud_feats().to_string(), "_");
    }
}
