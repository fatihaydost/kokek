//! Deterministic Universal Dependencies v2 morphological feature projection (`UdFeats`).
//!
//! Always compiled under pure `MIT OR Apache-2.0` with zero model weights and zero external
//! dependencies. Tracks inflectional groups (IGs) across derivational boundaries so [`UdFeats`]
//! always reflects the **final** derived inflectional group.

use std::fmt;

use crate::automaton::{Analiz, ek_son_turu};
use crate::lexicon::{Tur, ZamirTur};

/// Structured UD v2 morphological features (formats canonically in alphabetical key order as
/// `Case=Abl|Number=Plur|...`, or `_` when empty).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

impl Analiz {
    /// Projects `(self.tur, &self.ekler)` to a deterministic Universal Dependencies v2 [`UdFeats`]
    /// bundle reflecting the **final** derived inflectional group.
    pub fn to_ud_feats(&self) -> UdFeats {
        let mut feats = UdFeats::default();
        let mut cur_pos = self.tur;
        let mut has_nominal_inflection = false;
        let mut has_copular_tense = false;

        // Root-level lexical features (IG 0).
        match self.tur {
            Tur::Kisaltma => {
                feats.abbr = Some(true);
            }
            Tur::Sayi => {
                feats.num_type = Some(if self.kok.ends_with('.') {
                    "Ord"
                } else if let Some((_, kind, _)) = super::sayi_temel_koku(&self.kok) {
                    kind
                } else {
                    "Card"
                });
            }
            Tur::Zamir(z) => match z {
                ZamirTur::Kisi => {
                    feats.pron_type = Some("Prs");
                    match self.kok.as_str() {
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
                ZamirTur::Isaret => {
                    feats.pron_type = Some("Dem");
                }
                ZamirTur::Soru => {
                    feats.pron_type = Some("Int");
                }
                ZamirTur::Donus => {
                    feats.pron_type = Some("Prs");
                    feats.reflex = Some(true);
                }
                ZamirTur::Miktar | ZamirTur::Diger => {
                    feats.pron_type = Some(match self.kok.as_str() {
                        "birbiri" => "Rcp",
                        "hiçbiri" | "hiçkimse" => "Neg",
                        _ => "Ind",
                    });
                }
            },
            Tur::Fiil if self.kok == "değil" => {
                feats.polarity = Some("Neg");
            }
            _ => {}
        }

        for ek in &self.ekler {
            let id = ek.kimlik;
            match id {
                // Denominal / deadjectival lexical derivations: open a fresh IG.
                "Become" | "Acquire" | "Ness" | "Dim" | "Agt" | "With" | "Without" | "JustLike"
                | "Related" | "FitFor" | "Rel" | "Ly" | "AsIf" => {
                    reset_lexical_ig(&mut feats);
                    cur_pos = ek_son_turu(cur_pos, id);
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }

                // Auxiliary numeral derivations (from lemma_adaylari).
                "Ord" => feats.num_type = Some("Ord"),
                "Dist" => feats.num_type = Some("Dist"),

                // Voice & ability (stay inside the active verbal IG).
                "Pass" => {
                    feats.voice = match feats.voice {
                        Some("Cau" | "CauPass") => Some("CauPass"),
                        _ => Some("Pass"),
                    };
                    cur_pos = Tur::Fiil;
                }
                "Caus" => {
                    feats.voice = match feats.voice {
                        Some("Pass" | "CauPass") => Some("CauPass"),
                        _ => Some("Cau"),
                    };
                    cur_pos = Tur::Fiil;
                }
                "Reflex" => {
                    feats.voice = Some("Rfl");
                    cur_pos = Tur::Fiil;
                }
                "Recip" => {
                    feats.voice = Some("Rcp");
                    cur_pos = Tur::Fiil;
                }
                "Able" => {
                    feats.mood = Some("Pot");
                    cur_pos = Tur::Fiil;
                }
                "Unable" => {
                    feats.mood = Some("Pot");
                    feats.polarity = Some("Neg");
                    cur_pos = Tur::Fiil;
                }
                // Aspectual compound-verb suffixes (stay in verbal IG).
                "EverSince" | "Repeat" | "Almost" | "Hastily" | "Stay" | "Start" => {
                    cur_pos = Tur::Fiil;
                }

                // Deverbal verbal nouns.
                "Inf1" | "Inf2" | "Inf3" | "ActOf" | "NotState" => {
                    begin_nonfinite_ig(&mut feats);
                    feats.verb_form = Some("Vnoun");
                    feats.polarity.get_or_insert("Pos");
                    cur_pos = Tur::Isim;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }

                // Deverbal participles.
                "PastPart" => {
                    begin_nonfinite_ig(&mut feats);
                    feats.verb_form = Some("Part");
                    feats.tense = Some("Past");
                    feats.polarity.get_or_insert("Pos");
                    cur_pos = Tur::Sifat;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }
                "FutPart" => {
                    begin_nonfinite_ig(&mut feats);
                    feats.verb_form = Some("Part");
                    feats.tense = Some("Fut");
                    feats.polarity.get_or_insert("Pos");
                    cur_pos = Tur::Sifat;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }
                "NarrPart" => {
                    begin_nonfinite_ig(&mut feats);
                    feats.verb_form = Some("Part");
                    feats.tense = Some("Past");
                    feats.evident = Some("Nfh");
                    feats.polarity.get_or_insert("Pos");
                    cur_pos = Tur::Sifat;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }
                "PresPart" => {
                    begin_nonfinite_ig(&mut feats);
                    feats.verb_form = Some("Part");
                    feats.tense = Some("Pres");
                    feats.polarity.get_or_insert("Pos");
                    cur_pos = Tur::Sifat;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }
                "AorPart" => {
                    begin_nonfinite_ig(&mut feats);
                    feats.verb_form = Some("Part");
                    feats.aspect = Some("Hab");
                    feats.tense = Some("Pres");
                    feats.polarity.get_or_insert("Pos");
                    cur_pos = Tur::Sifat;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }
                "FeelLike" => {
                    begin_nonfinite_ig(&mut feats);
                    feats.verb_form = Some("Part");
                    feats.polarity.get_or_insert("Pos");
                    cur_pos = Tur::Sifat;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }

                // Converbs.
                "While" => {
                    // `-ken` attaches to finite tenses (`okuyorken`) or nouns (`evdeyken`),
                    // preserving aspect/tense/case while marking `VerbForm=Conv`.
                    feats.verb_form = Some("Conv");
                    if cur_pos == Tur::Fiil {
                        feats.polarity.get_or_insert("Pos");
                    }
                    cur_pos = Tur::Zarf;
                }
                "When" | "SinceDoingSo" | "ByDoingSo" | "Adamantly" | "AfterDoingSo"
                | "AsLongAs" => {
                    begin_nonfinite_ig(&mut feats);
                    feats.verb_form = Some("Conv");
                    feats.polarity.get_or_insert("Pos");
                    cur_pos = Tur::Zarf;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }
                "WithoutHavingDoneSo" => {
                    begin_nonfinite_ig(&mut feats);
                    feats.verb_form = Some("Conv");
                    feats.polarity = Some("Neg");
                    cur_pos = Tur::Zarf;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }
                "WithoutBeingAbleToHaveDoneSo" => {
                    begin_nonfinite_ig(&mut feats);
                    feats.verb_form = Some("Conv");
                    feats.polarity = Some("Neg");
                    feats.mood = Some("Pot");
                    cur_pos = Tur::Zarf;
                    has_nominal_inflection = false;
                    has_copular_tense = false;
                }

                // Polarity.
                "Neg" => {
                    feats.polarity = Some("Neg");
                }

                // Tense / Aspect / Mood / Evidentiality.
                "Pres" => {
                    feats.tense = Some("Pres");
                    if cur_pos == Tur::Fiil {
                        feats.verb_form = Some("Fin");
                    } else {
                        has_copular_tense = true;
                    }
                }
                "Past" => {
                    if feats.tense == Some("Past") {
                        feats.tense = Some("Pqp");
                    } else {
                        feats.tense = Some("Past");
                    }
                    feats.aspect.get_or_insert("Perf");
                    if cur_pos == Tur::Fiil {
                        feats.verb_form = Some("Fin");
                    } else {
                        has_copular_tense = true;
                    }
                }
                "Narr" => {
                    feats.evident = Some("Nfh");
                    feats.tense = Some("Past");
                    feats.aspect.get_or_insert("Perf");
                    if cur_pos == Tur::Fiil {
                        feats.verb_form = Some("Fin");
                    } else {
                        has_copular_tense = true;
                    }
                }
                "Prog1" | "Prog2" => {
                    feats.aspect = Some("Prog");
                    feats.tense = Some("Pres");
                    feats.verb_form = Some("Fin");
                }
                "Aor" => {
                    feats.aspect = Some("Hab");
                    feats.tense = Some("Pres");
                    feats.verb_form = Some("Fin");
                }
                "Fut" => {
                    feats.aspect = Some("Prosp");
                    feats.tense = Some("Fut");
                    feats.verb_form = Some("Fin");
                }
                "Opt" => {
                    feats.mood.get_or_insert("Opt");
                    feats.verb_form = Some("Fin");
                }
                "Desr" => {
                    feats.mood.get_or_insert("Des");
                    feats.verb_form = Some("Fin");
                }
                "Neces" => {
                    feats.mood.get_or_insert("Nec");
                    feats.verb_form = Some("Fin");
                }
                "Cond" => {
                    feats.mood = Some("Cnd");
                    if cur_pos == Tur::Fiil {
                        feats.verb_form = Some("Fin");
                    } else {
                        has_copular_tense = true;
                    }
                }
                "Cop" => {
                    feats.mood = Some("Gen");
                    if cur_pos == Tur::Fiil {
                        feats.verb_form.get_or_insert("Fin");
                    } else {
                        has_copular_tense = true;
                    }
                }

                // Agreement / Number / Person.
                "A1sg" => {
                    feats.person = Some("1");
                    feats.number = Some("Sing");
                }
                "A2sg" => {
                    feats.person = Some("2");
                    feats.number = Some("Sing");
                }
                "A3sg" => {
                    feats.person = Some("3");
                    feats.number = Some("Sing");
                }
                "A1pl" => {
                    feats.person = Some("1");
                    feats.number = Some("Plur");
                }
                "A2pl" => {
                    feats.person = Some("2");
                    feats.number = Some("Plur");
                }
                "A3pl" => {
                    feats.person = Some("3");
                    feats.number = Some("Plur");
                    if cur_pos != Tur::Fiil {
                        has_nominal_inflection = true;
                    }
                }

                // Possessives.
                "P1sg" => {
                    feats.person_psor = Some("1");
                    feats.number_psor = Some("Sing");
                    has_nominal_inflection = true;
                }
                "P2sg" => {
                    feats.person_psor = Some("2");
                    feats.number_psor = Some("Sing");
                    has_nominal_inflection = true;
                }
                "P3sg" => {
                    feats.person_psor = Some("3");
                    feats.number_psor = Some("Sing");
                    has_nominal_inflection = true;
                }
                "P1pl" => {
                    feats.person_psor = Some("1");
                    feats.number_psor = Some("Plur");
                    has_nominal_inflection = true;
                }
                "P2pl" => {
                    feats.person_psor = Some("2");
                    feats.number_psor = Some("Plur");
                    has_nominal_inflection = true;
                }
                "P3pl" => {
                    feats.person_psor = Some("3");
                    feats.number_psor = Some("Plur");
                    has_nominal_inflection = true;
                }

                // Nominal cases.
                "Nom" => {
                    feats.case = Some("Nom");
                    has_nominal_inflection = true;
                }
                "Acc" => {
                    feats.case = Some("Acc");
                    has_nominal_inflection = true;
                }
                "Dat" => {
                    feats.case = Some("Dat");
                    has_nominal_inflection = true;
                }
                "Loc" => {
                    feats.case = Some("Loc");
                    has_nominal_inflection = true;
                }
                "Abl" => {
                    feats.case = Some("Abl");
                    has_nominal_inflection = true;
                }
                "Gen" => {
                    feats.case = Some("Gen");
                    has_nominal_inflection = true;
                }
                "Ins" => {
                    feats.case = Some("Ins");
                    has_nominal_inflection = true;
                }
                "Equ" => {
                    feats.case = Some("Equ");
                    has_nominal_inflection = true;
                }

                _ => {}
            }
        }

        // Finalize defaults for the final active IG.
        match cur_pos {
            Tur::Fiil => {
                if feats.verb_form.is_none() {
                    feats.verb_form = Some("Fin");
                    if self.kok == "değil" {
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
            Tur::Isim | Tur::OzelIsim | Tur::Kisaltma | Tur::Zamir(_) => {
                feats.case.get_or_insert("Nom");
                feats.number.get_or_insert("Sing");
                feats.person.get_or_insert("3");
            }
            Tur::Sayi => {
                if has_nominal_inflection || has_copular_tense {
                    feats.case.get_or_insert("Nom");
                    feats.number.get_or_insert("Sing");
                    feats.person.get_or_insert("3");
                }
            }
            Tur::Sifat => {
                // Plain adjectives (`güzel`, `önemli`) stay clean (`_`); nominalized/inflected
                // adjectives (`güzeller`, `güzeli`) receive standard nominal defaults, while
                // participles (`okuduğum`) keep only explicitly realized nominal/possessive feats.
                if feats.verb_form.is_none() && has_nominal_inflection {
                    feats.case.get_or_insert("Nom");
                    feats.number.get_or_insert("Sing");
                    feats.person.get_or_insert("3");
                }
            }
            Tur::Edat | Tur::Soru | Tur::Zarf => {
                if has_nominal_inflection {
                    feats.case.get_or_insert("Nom");
                    feats.number.get_or_insert("Sing");
                    feats.person.get_or_insert("3");
                }
            }
            Tur::Baglac | Tur::Unlem | Tur::Belirleyici | Tur::Ikileme => {}
        }

        feats
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::Cozumleyici;

    fn find_parse(c: &Cozumleyici, word: &str, pred: impl Fn(&Analiz) -> bool) -> Analiz {
        c.cozumle(word)
            .into_iter()
            .find(pred)
            .unwrap_or_else(|| panic!("no matching parse for {word:?}"))
    }

    #[test]
    fn ud_feats_spec_examples_and_alphabetical_order() {
        let c = Cozumleyici::new();

        // Spec example 1: "kitaplarımızdan"
        let p1 = find_parse(&c, "kitaplarımızdan", |a| {
            a.kok == "kitap" && a.tur == Tur::Isim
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
        let p2 = find_parse(&c, "okuyamadım", |a| a.kok == "oku" && a.tur == Tur::Fiil);
        let f2 = p2.to_ud_feats();
        assert_eq!(
            f2.to_string(),
            "Aspect=Perf|Mood=Pot|Number=Sing|Person=1|Polarity=Neg|Tense=Past|VerbForm=Fin"
        );
    }

    #[test]
    fn ud_feats_final_inflectional_group_and_categories() {
        let c = Cozumleyici::new();

        // Derivational boundary resets prior IG: "evdekiler" (ev+de+ki+ler -> NO Case=Loc leak).
        let evdekiler = find_parse(&c, "evdekiler", |a| {
            a.kok == "ev" && a.ekler.iter().any(|e| e.kimlik == "Rel")
        });
        let fe = evdekiler.to_ud_feats();
        assert_eq!(fe.get("Case"), Some("Nom"));
        assert_eq!(fe.get("Number"), Some("Plur"));

        // "önemli" (önem+li -> plain derived Adj -> "_")
        let onemli = find_parse(&c, "önemli", |a| {
            a.kok == "önem" && a.son_tur() == Tur::Sifat
        });
        let fo = onemli.to_ud_feats();
        assert!(fo.is_empty());
        assert_eq!(fo.to_string(), "_");

        // "temizleşti" (temiz+leş+ti -> derived Verb + Past)
        let temizlesti = find_parse(&c, "temizleşti", |a| a.kok == "temiz");
        assert_eq!(
            temizlesti.to_ud_feats().to_string(),
            "Aspect=Perf|Mood=Ind|Number=Sing|Person=3|Polarity=Pos|Tense=Past|VerbForm=Fin"
        );

        // Causative + Passive + Negation: "okutulmadı"
        let okutulmadi = find_parse(&c, "okutulmadı", |a| a.kok == "oku");
        assert_eq!(
            okutulmadi.to_ud_feats().to_string(),
            "Aspect=Perf|Mood=Ind|Number=Sing|Person=3|Polarity=Neg|Tense=Past|VerbForm=Fin|Voice=CauPass"
        );

        // Pluperfect + Evident=Nfh: "gelmişti"
        let gelmisti = find_parse(&c, "gelmişti", |a| a.kok == "gel");
        assert_eq!(
            gelmisti.to_ud_feats().to_string(),
            "Aspect=Perf|Evident=Nfh|Mood=Ind|Number=Sing|Person=3|Polarity=Pos|Tense=Pqp|VerbForm=Fin"
        );

        // Verbal noun: "okumaktan"
        let okumaktan = find_parse(&c, "okumaktan", |a| a.kok == "oku");
        assert_eq!(
            okumaktan.to_ud_feats().to_string(),
            "Case=Abl|Number=Sing|Person=3|Polarity=Pos|VerbForm=Vnoun"
        );

        // Participle with possessive: "okuduğum"
        let okudugum = find_parse(&c, "okuduğum", |a| {
            a.kok == "oku" && a.ekler.iter().any(|e| e.kimlik == "PastPart")
        });
        assert_eq!(
            okudugum.to_ud_feats().to_string(),
            "Number[psor]=Sing|Person[psor]=1|Polarity=Pos|Tense=Past|VerbForm=Part"
        );

        // Converb: "okuyamadan"
        let okuyamadan = find_parse(&c, "okuyamadan", |a| a.kok == "oku");
        assert_eq!(
            okuyamadan.to_ud_feats().to_string(),
            "Mood=Pot|Polarity=Neg|VerbForm=Conv"
        );

        // Imperative: "gel" & "gelme"
        let gel = find_parse(&c, "gel", |a| a.kok == "gel" && a.tur == Tur::Fiil);
        assert_eq!(
            gel.to_ud_feats().to_string(),
            "Mood=Imp|Number=Sing|Person=2|Polarity=Pos|VerbForm=Fin"
        );
        let gelme = find_parse(&c, "gelme", |a| {
            a.kok == "gel" && a.tur == Tur::Fiil && a.ekler.iter().any(|e| e.kimlik == "Neg")
        });
        assert_eq!(
            gelme.to_ud_feats().to_string(),
            "Mood=Imp|Number=Sing|Person=2|Polarity=Neg|VerbForm=Fin"
        );

        // Pronouns, Reflexive, Abbreviation, Numeral (Number < NumType alphabetical order!)
        let benim = find_parse(&c, "benim", |a| {
            a.kok == "ben" && a.ekler.iter().any(|e| e.kimlik == "Gen")
        });
        assert_eq!(
            benim.to_ud_feats().to_string(),
            "Case=Gen|Number=Sing|Person=1|PronType=Prs"
        );

        let kendim = find_parse(&c, "kendim", |a| a.kok == "kendi");
        assert_eq!(
            kendim.to_ud_feats().to_string(),
            "Case=Nom|Number=Sing|Number[psor]=Sing|Person=3|Person[psor]=1|PronType=Prs|Reflex=Yes"
        );

        let abdye = find_parse(&c, "ABD'ye", |a| a.tur == Tur::Kisaltma);
        assert_eq!(
            abdye.to_ud_feats().to_string(),
            "Abbr=Yes|Case=Dat|Number=Sing|Person=3"
        );

        let yil = find_parse(&c, "1923'te", |a| a.tur == Tur::Sayi);
        assert_eq!(
            yil.to_ud_feats().to_string(),
            "Case=Loc|Number=Sing|NumType=Card|Person=3"
        );

        // Lexicalized & dotted ordinals (`NumType=Ord`) and distributives (`NumType=Dist`)
        // directly from `cozumle()` (as well as `lemma_adaylari()`).
        for (word, expected_num_type) in [
            ("birinci", "Ord"),
            ("beşinci", "Ord"),
            ("5.", "Ord"),
            ("5.'si", "Ord"),
            ("ikişer", "Dist"),
            ("üçer", "Dist"),
            ("beş", "Card"),
        ] {
            let p = find_parse(&c, word, |a| a.tur == Tur::Sayi);
            assert_eq!(
                p.to_ud_feats().get("NumType"),
                Some(expected_num_type),
                "NumType mismatch for {word:?}: {:?}",
                p.to_ud_feats()
            );
        }
        let birincisi = find_parse(&c, "birincisi", |a| a.tur == Tur::Sayi);
        assert_eq!(
            birincisi.to_ud_feats().to_string(),
            "Case=Nom|Number=Sing|Number[psor]=Sing|NumType=Ord|Person=3|Person[psor]=3"
        );
        let ikiser_lemma = c
            .lemma_adaylari("ikişer")
            .into_iter()
            .find(|a| a.kok == "iki")
            .unwrap();
        assert_eq!(ikiser_lemma.to_ud_feats().get("NumType"), Some("Dist"));

        // Closed class conjunction: "ve" -> "_"
        let ve = find_parse(&c, "ve", |a| a.tur == Tur::Baglac);
        assert!(ve.to_ud_feats().is_empty());
        assert_eq!(ve.to_ud_feats().to_string(), "_");
    }
}
