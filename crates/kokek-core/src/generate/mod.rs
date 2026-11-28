//! Bidirectional Turkish morphological generation (`generate`) and smart suffixing (`attach`).

pub mod attach;
pub mod inflect;

pub(crate) use attach::attach_suffix;
pub use attach::{ApostrophePolicy, SuffixSpec};
pub(crate) use inflect::generate_forms;

#[cfg(test)]
mod tests {
    use crate::analyze::Analyzer;
    use crate::automaton::MorphemeId::{self, *};
    use crate::error::KokekError;
    use crate::types::{Pos, PronounKind};

    use super::{ApostrophePolicy, SuffixSpec};

    #[test]
    fn generate_spec_examples_and_irregulars() {
        let c = Analyzer::new();

        // Core §3.2 examples
        assert_eq!(
            c.generate("kitap", Pos::Noun, &[A3pl, P1pl, Abl]).unwrap(),
            vec!["kitaplarımızdan"]
        );
        assert_eq!(
            c.generate("kitap", Pos::Noun, &[Acc]).unwrap(),
            vec!["kitabı"]
        );
        assert_eq!(
            c.generate("git", Pos::Verb, &[Prog1, A1sg]).unwrap(),
            vec!["gidiyorum"]
        );
        assert_eq!(
            c.generate("saat", Pos::Noun, &[A3pl]).unwrap(),
            vec!["saatler"]
        );
        assert_eq!(
            c.generate("burun", Pos::Noun, &[P1sg]).unwrap(),
            vec!["burnum"]
        );
        let hak_p3sg = c.generate("hak", Pos::Noun, &[P3sg]).unwrap();
        assert_eq!(hak_p3sg.first().map(String::as_str), Some("hakkı"));
        assert_eq!(
            c.generate("oku", Pos::Verb, &[Fut, A1sg]).unwrap(),
            vec!["okuyacağım"]
        );
        assert_eq!(
            c.generate("oku", Pos::Verb, &[Fut, Past]).unwrap(),
            vec!["okuyacaktı"]
        );

        // Special stems, irregular pronouns, compounds, long zero chains, circumflex roots
        assert_eq!(
            c.generate("de", Pos::Verb, &[Prog1, A1sg]).unwrap(),
            vec!["diyorum"]
        );
        assert_eq!(
            c.generate("ye", Pos::Verb, &[Prog1, A1sg]).unwrap(),
            vec!["yiyorum"]
        );
        assert_eq!(
            c.generate("ben", Pos::Pronoun(PronounKind::Personal), &[Dat])
                .unwrap(),
            vec!["bana"]
        );
        assert_eq!(c.generate("su", Pos::Noun, &[Gen]).unwrap(), vec!["suyun"]);
        assert_eq!(
            c.generate("anasınıfı", Pos::Noun, &[Loc]).unwrap(),
            vec!["anasınıfında"]
        );
        assert_eq!(
            c.generate("zeytinyağı", Pos::Noun, &[With])
                .unwrap()
                .first()
                .map(String::as_str),
            Some("zeytinyağlı")
        );
        assert_eq!(c.generate("ev", Pos::Noun, &[Cop]).unwrap(), vec!["evdir"]);
        assert_eq!(
            c.generate("güzel", Pos::Adjective, &[Cop]).unwrap(),
            vec!["güzeldir"]
        );
        assert_eq!(
            c.generate("mı", Pos::Question, &[A1sg]).unwrap(),
            vec!["mıyım"]
        );
        assert_eq!(
            c.generate("mı", Pos::Question, &[Pres, A1sg]).unwrap(),
            vec!["mıyım"]
        );
        assert_eq!(
            c.generate("gibi", Pos::Postposition, &[P3sg, Dat]).unwrap(),
            vec!["gibisine"]
        );
        assert!(
            c.generate("içeri", Pos::Noun, &[Loc])
                .unwrap()
                .contains(&"içerde".to_string())
        );
        assert_eq!(
            c.generate("kâğıt", Pos::Noun, &[Acc]).unwrap(),
            vec!["kağıdı"]
        );
        assert_eq!(
            c.generate("başla", Pos::Verb, &[Prog1, A1sg]).unwrap(),
            vec!["başlıyorum"]
        );
        assert_eq!(
            c.generate("kavur", Pos::Verb, &[Pass, Past]).unwrap(),
            vec!["kavruldu"]
        );

        // Runtime overlay lexicon generation
        let custom = Analyzer::builder()
            .add_dictionary("çörçilok [P:Noun; A:Voicing]")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(
            custom.generate("çörçilok", Pos::Noun, &[Acc]).unwrap(),
            vec!["çörçiloğu"]
        );
    }

    #[test]
    fn generate_errors_are_typed_and_informative() {
        let c = Analyzer::new();
        let err_unknown = c.generate("olmayankokxyz", Pos::Noun, &[Loc]).unwrap_err();
        assert!(matches!(
            err_unknown,
            KokekError::UnknownRoot { pos: Pos::Noun, .. }
        ));

        let err_seq = c.generate("kitap", Pos::Noun, &[Prog1]).unwrap_err();
        assert!(matches!(
            err_seq,
            KokekError::InvalidMorphemeSequence { ref morpheme, .. } if morpheme == "Prog1"
        ));

        let err_double_neg = c.generate("git", Pos::Verb, &[Neg, Neg]).unwrap_err();
        assert!(matches!(
            err_double_neg,
            KokekError::InvalidMorphemeSequence {
                state: "FNeg",
                ref morpheme,
            } if morpheme == "Neg"
        ));
    }

    #[test]
    fn generate_to_analyze_roundtrip_invariant() {
        let c = Analyzer::new();
        let cases: &[(&str, Pos, &[MorphemeId])] = &[
            ("kitap", Pos::Noun, &[]),
            ("kitap", Pos::Noun, &[Acc]),
            ("kitap", Pos::Noun, &[A3pl, P1pl, Abl]),
            ("ev", Pos::Noun, &[Loc, Rel, A3pl, Gen]),
            ("ev", Pos::Noun, &[Past, A1sg]),
            ("ev", Pos::Noun, &[Cop]),
            ("saat", Pos::Noun, &[A3pl, Loc]),
            ("kalp", Pos::Noun, &[Acc]),
            ("burun", Pos::Noun, &[P1sg, Abl]),
            ("hak", Pos::Noun, &[P3sg, Dat]),
            ("renk", Pos::Noun, &[P3sg]),
            ("su", Pos::Noun, &[Gen]),
            ("su", Pos::Noun, &[P1sg]),
            ("anasınıfı", Pos::Noun, &[Loc]),
            ("zeytinyağı", Pos::Noun, &[With]),
            ("git", Pos::Verb, &[Prog1, A1sg]),
            ("git", Pos::Verb, &[Aor, A1pl]),
            ("gel", Pos::Verb, &[Neg, Past, A1sg]),
            ("oku", Pos::Verb, &[Fut, A1sg]),
            ("oku", Pos::Verb, &[Fut, Past]),
            ("oku", Pos::Verb, &[Unable, Past, A1sg]),
            ("oku", Pos::Verb, &[Inf1, Abl]),
            ("oku", Pos::Verb, &[PastPart, P1sg]),
            ("de", Pos::Verb, &[Prog1, A1sg]),
            ("ye", Pos::Verb, &[Fut, A1sg]),
            ("başla", Pos::Verb, &[Prog1, A3pl]),
            ("güzel", Pos::Adjective, &[Ness, Abl]),
            ("güzel", Pos::Adjective, &[Cop]),
            ("ben", Pos::Pronoun(PronounKind::Personal), &[Dat]),
            ("ben", Pos::Pronoun(PronounKind::Personal), &[Gen]),
            ("o", Pos::Pronoun(PronounKind::Personal), &[A3pl, Abl]),
            ("kendi", Pos::Pronoun(PronounKind::Reflexive), &[P1sg, Loc]),
            ("gibi", Pos::Postposition, &[P3sg, Dat]),
            ("mı", Pos::Question, &[Past, A2sg]),
        ];

        for &(root, pos, morphemes) in cases {
            let surfaces = c.generate(root, pos, morphemes).unwrap_or_else(|e| {
                panic!("generate({root:?}, {pos:?}, {morphemes:?}) failed: {e}")
            });
            assert!(
                !surfaces.is_empty(),
                "empty generation for ({root:?}, {pos:?}, {morphemes:?})"
            );
            let expected_ids: Vec<MorphemeId> = morphemes.to_vec();
            for surf in surfaces {
                let parses = c.analyze(&surf);
                let matched = parses.iter().any(|a| {
                    a.root == root
                        && a.pos == pos
                        && a.morphemes
                            .iter()
                            .map(|e| e.id)
                            .eq(expected_ids.iter().copied())
                });
                assert!(
                    matched,
                    "round-trip failed for ({root:?}, {pos:?}, {morphemes:?}) -> {surf:?}; parses={parses:?}"
                );
            }
        }
    }

    #[test]
    fn attach_spec_examples_and_policies() {
        let c = Analyzer::new();

        // Numerals
        assert_eq!(
            c.attach("1923", &SuffixSpec::from_morphemes(&[Loc])),
            "1923'te"
        );
        assert_eq!(
            c.attach("1923", &SuffixSpec::from_morphemes(&[Gen])),
            "1923'ün"
        );
        assert_eq!(
            c.attach("5.", &SuffixSpec::from_morphemes(&[P3sg])),
            "5.'si"
        );
        assert_eq!(c.attach("4", &SuffixSpec::from_morphemes(&[Acc])), "4'ü");
        assert_eq!(
            c.attach("10:30", &SuffixSpec::parse("da").unwrap()),
            "10:30'da"
        );
        assert_eq!(
            c.attach("%50", &SuffixSpec::from_morphemes(&[P3sg])),
            "%50'si"
        );
        assert_eq!(c.attach("3,5", &SuffixSpec::parse("ı").unwrap()), "3,5'i");
        assert_eq!(
            c.attach("1923", &SuffixSpec::parse("ler+de").unwrap()),
            "1923'lerde"
        );

        // Abbreviations
        assert_eq!(
            c.attach("TBMM", &SuffixSpec::from_morphemes(&[Dat])),
            "TBMM'ye"
        );
        assert_eq!(
            c.attach("ABD", &SuffixSpec::from_morphemes(&[Loc])),
            "ABD'de"
        );
        assert_eq!(
            c.attach("BJK", &SuffixSpec::from_morphemes(&[Dat])),
            "BJK'ya"
        );
        assert_eq!(
            c.attach("T.C.", &SuffixSpec::from_morphemes(&[Gen])),
            "T.C.'nin"
        );
        assert_eq!(
            c.attach("A.B.D.", &SuffixSpec::parse("de").unwrap()),
            "A.B.D.'de"
        );
        assert_eq!(
            c.attach("Tübitak", &SuffixSpec::parse("a").unwrap()),
            "Tübitak'a"
        );

        // Proper nouns (including InverseHarmony loanword names & OOV capitalized)
        assert_eq!(
            c.attach("Tokat", &SuffixSpec::from_morphemes(&[Dat])),
            "Tokat'a"
        );
        assert_eq!(
            c.attach("Zonguldak", &SuffixSpec::from_morphemes(&[Dat])),
            "Zonguldak'a"
        );
        assert_eq!(
            c.attach("İkbal", &SuffixSpec::from_morphemes(&[Dat])),
            "İkbal'e"
        );
        #[cfg(not(feature = "slim"))]
        assert_eq!(
            c.attach("Kemal", &SuffixSpec::from_morphemes(&[Loc])),
            "Kemal'de"
        );
        #[cfg(feature = "slim")]
        assert_eq!(
            c.attach(
                "Kemal",
                &SuffixSpec::from_morphemes(&[Loc]).with_pos(Pos::ProperNoun)
            ),
            "Kemal'de"
        );
        assert_eq!(
            c.attach("İstanbul", &SuffixSpec::parse("a").unwrap()),
            "İstanbul'a"
        );
        assert_eq!(
            c.attach("Ahmet", &SuffixSpec::parse("e").unwrap()),
            "Ahmet'e"
        );
        assert_eq!(
            c.attach("Docker", &SuffixSpec::parse("da").unwrap()),
            "Docker'de"
        );
        assert_eq!(
            c.attach("zeytinyağı", &SuffixSpec::from_morphemes(&[With])),
            "zeytinyağlı"
        );
        assert_eq!(
            c.attach(
                "Van",
                &SuffixSpec::from_morphemes(&[Dat]).with_pos(Pos::ProperNoun)
            ),
            "Van'a"
        );

        // Common words + Title Case preservation
        assert_eq!(
            c.attach("saat", &SuffixSpec::from_morphemes(&[Loc])),
            "saatte"
        );
        assert_eq!(
            c.attach("kalp", &SuffixSpec::from_morphemes(&[Acc])),
            "kalbi"
        );
        assert_eq!(
            c.attach("kitap", &SuffixSpec::from_morphemes(&[Acc])),
            "kitabı"
        );
        assert_eq!(
            c.attach("burun", &SuffixSpec::from_morphemes(&[Acc])),
            "burnu"
        );
        assert_eq!(
            c.attach("hak", &SuffixSpec::from_morphemes(&[Acc])),
            "hakkı"
        );
        assert_eq!(
            c.attach("anasınıfı", &SuffixSpec::from_morphemes(&[Loc])),
            "anasınıfında"
        );
        assert_eq!(c.attach("su", &SuffixSpec::from_morphemes(&[Gen])), "suyun");
        assert_eq!(
            c.attach("Saat", &SuffixSpec::from_morphemes(&[Loc])),
            "Saatte"
        );
        assert_eq!(
            c.attach("Kalp", &SuffixSpec::from_morphemes(&[Acc])),
            "Kalbi"
        );
        assert_eq!(
            c.attach("e-posta", &SuffixSpec::parse("a").unwrap()),
            "e-postaya"
        );

        // OOV lowercase fallback
        assert_eq!(
            c.attach("bloktek", &SuffixSpec::from_morphemes(&[Acc])),
            "blokteği"
        );
        assert_eq!(
            c.attach("bloktek", &SuffixSpec::parse("da").unwrap()),
            "bloktekte"
        );

        // SuffixSpec::parse shorthands & chaining
        assert_eq!(
            c.attach("kitap", &SuffixSpec::parse("ler+imiz+den").unwrap()),
            "kitaplarımızdan"
        );
        assert_eq!(
            c.attach("kitap", &SuffixSpec::parse("da").unwrap()),
            "kitapta"
        );
        assert_eq!(c.attach("ev", &SuffixSpec::parse("dan").unwrap()), "evden");
        assert_eq!(c.attach("masa", &SuffixSpec::parse("e").unwrap()), "masaya");
        assert_eq!(c.attach("masa", &SuffixSpec::parse("i").unwrap()), "masayı");
        assert_eq!(
            c.attach("kitap", &SuffixSpec::parse("in").unwrap()),
            "kitabın"
        );
        assert_eq!(
            c.attach("araba", &SuffixSpec::parse("le").unwrap()),
            "arabayla"
        );
        assert_eq!(c.attach("ev", &SuffixSpec::parse("lar").unwrap()), "evler");
        assert_eq!(
            c.attach("ev", &SuffixSpec::parse("A3pl+Loc").unwrap()),
            "evlerde"
        );
        assert_eq!(c.attach("ev", &SuffixSpec::parse("").unwrap()), "ev");
        assert!(SuffixSpec::parse("bilinmeyen_ek").is_err());
        assert!(SuffixSpec::parse("ler+").is_err());

        // ApostrophePolicy overrides
        assert_eq!(
            c.attach(
                "kitap",
                &SuffixSpec::from_morphemes(&[Acc]).with_apostrophe(ApostrophePolicy::Always)
            ),
            "kitap'ı"
        );
        assert_eq!(
            c.attach(
                "Tokat",
                &SuffixSpec::from_morphemes(&[Dat]).with_apostrophe(ApostrophePolicy::Never)
            ),
            "Tokata"
        );
        assert_eq!(
            c.attach(
                "1923",
                &SuffixSpec::from_morphemes(&[Loc]).with_apostrophe(ApostrophePolicy::Never)
            ),
            "1923te"
        );

        // ALL-CAPS Turkish words (non-abbreviations) vs real/OOV acronyms
        assert_eq!(
            c.attach("TÜRK", &SuffixSpec::from_morphemes(&[Dat])),
            "TÜRK'e"
        );
        assert_eq!(
            c.attach("TÜRK", &SuffixSpec::from_morphemes(&[Loc])),
            "TÜRK'te"
        );
        assert_eq!(
            c.attach("İKBAL", &SuffixSpec::from_morphemes(&[Dat])),
            "İKBAL'e"
        );
        assert_eq!(
            c.attach("KEMAL", &SuffixSpec::from_morphemes(&[Loc])),
            "KEMAL'de"
        );
        assert_eq!(
            c.attach("SAAT", &SuffixSpec::from_morphemes(&[Loc])),
            "SAAT'te"
        );
        assert_eq!(
            c.attach("KART", &SuffixSpec::from_morphemes(&[Loc])),
            "KART'ta"
        );
        assert_eq!(
            c.attach("TREN", &SuffixSpec::from_morphemes(&[Dat])),
            "TREN'e"
        );
        assert_eq!(
            c.attach("KALP", &SuffixSpec::from_morphemes(&[Acc])),
            "KALP'i"
        );
        assert_eq!(
            c.attach("TDK", &SuffixSpec::from_morphemes(&[Dat])),
            "TDK'ya"
        );
        assert_eq!(
            c.attach("İTÜ", &SuffixSpec::from_morphemes(&[Loc])),
            "İTÜ'de"
        );
        assert_eq!(
            c.attach("HTML", &SuffixSpec::from_morphemes(&[Loc])),
            "HTML'de"
        );
        // Zemberek 2026 `abbreviations.dict` defines `Url [Pr:yuerel; P:Abbrv]` → `"URL'i"`.
        assert_eq!(
            c.attach("URL", &SuffixSpec::from_morphemes(&[Acc])),
            "URL'i"
        );
        // Zemberek 2026 `abbreviations.dict` defines `JSON [Pr:ceyson; P:Abbrv]` → `"JSON'da"`.
        assert_eq!(
            c.attach("JSON", &SuffixSpec::from_morphemes(&[Loc])),
            "JSON'da"
        );
        assert_eq!(
            c.attach("SQL", &SuffixSpec::from_morphemes(&[Loc])),
            "SQL'de"
        );
        assert_eq!(
            c.attach("API", &SuffixSpec::from_morphemes(&[Dat])),
            "API'ya"
        );
        assert_eq!(
            c.attach("APİ", &SuffixSpec::from_morphemes(&[Dat])),
            "APİ'ye"
        );
    }
}
