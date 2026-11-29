//! Property-based invariants (`proptest`, dev-dependency only) verifying:
//! 1. Arbitrary UTF-8 & noisy Turkish panic-freedom across all public entrypoints.
//! 2. Bidirectional `generate -> analyze` round-trip invariant across sampled roots & inflection
//!    chains plus the golden alternation matrix.
//! 3. `ExactPolicy ⊆ AsciiPolicy` subset guarantee for clean Turkish words.
//! 4. `syllabify` lossless slicing & `UdFeats` canonical UD v2 alphabetical ordering.

use std::sync::OnceLock;

use kokek_core::lexicon::{CompiledLexicon, ExtRootFlags};
use kokek_core::phonology::{kucult, sapkali_mi, sapkasiz};
use kokek_core::{
    Analysis, AnalysisMode, Analyzer, ApostrophePolicy, ByteCharCursor,
    MorphemeId::{self, *},
    Pos, PronounKind, SuffixSpec, UdFeats, sentence_spans, sentences, syllabify, syllabify_strict,
    tokenize,
};
use proptest::prelude::*;

fn analyzer() -> &'static Analyzer {
    static A: OnceLock<Analyzer> = OnceLock::new();
    A.get_or_init(Analyzer::new)
}

fn assert_ud_feats_well_formed(feats: &UdFeats) {
    let pairs = feats.as_pairs();
    let rendered = feats.to_string();
    assert_eq!(feats.is_empty(), pairs.is_empty());
    if pairs.is_empty() {
        assert_eq!(rendered, "_");
    } else {
        assert_ne!(rendered, "_");
        for win in pairs.windows(2) {
            let a = win[0].0.to_ascii_lowercase();
            let b = win[1].0.to_ascii_lowercase();
            assert!(a < b, "UD v2 keys out of alphabetical order: {pairs:?}");
        }
        let rejoined = pairs
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("|");
        assert_eq!(rendered, rejoined);
        for &(k, v) in &pairs {
            assert_eq!(feats.get(k), Some(v));
        }
    }
}

const NOUN_ROOTS: &[&str] = &[
    "kitap",
    "ağaç",
    "renk",
    "kap",
    "kalp",
    "saat",
    "hayal",
    "harf",
    "burun",
    "oğul",
    "ağız",
    "hak",
    "sır",
    "hat",
    "su",
    "ev",
    "masa",
    "araba",
    "kâğıt",
    "anasınıfı",
    "zeytinyağı",
    "baştacı",
    "atkuyruğu",
    "buzdolabı",
    "hanımeli",
    "gökkuşağı",
    "içeri",
    "gözlük",
    "şirket",
    "öğrenci",
];

const NOUN_CHAINS: &[&[MorphemeId]] = &[
    &[],
    &[Acc],
    &[Dat],
    &[Loc],
    &[Abl],
    &[Gen],
    &[Ins],
    &[A3pl],
    &[P1sg],
    &[P2sg],
    &[P3sg],
    &[P1pl],
    &[P2pl],
    &[A3pl, Acc],
    &[A3pl, Dat],
    &[A3pl, Loc],
    &[A3pl, Abl],
    &[A3pl, P1sg],
    &[A3pl, P1pl, Abl],
    &[A3pl, P3sg, Dat],
    &[P1sg, Loc],
    &[P3sg, Acc],
    &[P3sg, Abl],
    &[Loc, Rel],
    &[Loc, Rel, A3pl],
    &[With],
    &[Without],
    &[Ness],
    &[Ness, Abl],
    &[Cop],
    &[Loc, Past, A1sg],
];

const VERB_ROOTS: &[&str] = &[
    "git", "gel", "oku", "ara", "başla", "de", "ye", "kavur", "yaz", "yap", "al", "ver", "bil",
    "gör", "sev", "koş", "bak", "otur", "konuş", "çalış",
];

const VERB_CHAINS: &[&[MorphemeId]] = &[
    &[],
    &[Neg],
    &[Past],
    &[Past, A1sg],
    &[Past, A2sg],
    &[Past, A1pl],
    &[Neg, Past, A1sg],
    &[Narr],
    &[Narr, Past],
    &[Prog1, A1sg],
    &[Prog1, A3pl],
    &[Neg, Prog1, A1sg],
    &[Fut, A1sg],
    &[Fut, Past],
    &[Aor, A1sg],
    &[Aor, A1pl],
    &[Neg, Aor, A1sg],
    &[Able, Prog1, A1sg],
    &[Unable, Past, A1sg],
    &[Pass, Past],
    &[Caus, Past],
    &[Caus, Pass, Neg, Past],
    &[Inf1],
    &[Inf1, Abl],
    &[Inf2, P1sg],
    &[PastPart, P1sg],
    &[FutPart, P3sg],
    &[PresPart],
    &[ByDoingSo],
    &[When],
    &[WithoutHavingDoneSo],
    &[WithoutBeingAbleToHaveDoneSo],
    &[Neces, A1sg],
    &[Opt, A1pl],
    &[Desr, A1sg],
];

const ADJ_ROOTS: &[&str] = &["güzel", "kısa", "büyük", "küçük", "temiz", "yeşil", "yeni"];

const ADJ_CHAINS: &[&[MorphemeId]] = &[
    &[],
    &[Ness],
    &[Ness, Abl],
    &[A3pl],
    &[Acc],
    &[Cop],
    &[Become, Past],
    &[Ly],
];

const IRREGULAR_CASES: &[(&str, Pos, &[MorphemeId])] = &[
    ("ben", Pos::Pronoun(PronounKind::Personal), &[Dat]),
    ("ben", Pos::Pronoun(PronounKind::Personal), &[Gen]),
    ("sen", Pos::Pronoun(PronounKind::Personal), &[Dat]),
    ("sen", Pos::Pronoun(PronounKind::Personal), &[Ins]),
    ("o", Pos::Pronoun(PronounKind::Personal), &[A3pl, Abl]),
    ("biz", Pos::Pronoun(PronounKind::Personal), &[Gen]),
    ("kendi", Pos::Pronoun(PronounKind::Reflexive), &[P1sg, Loc]),
    ("kendi", Pos::Pronoun(PronounKind::Reflexive), &[P3sg, Dat]),
    ("gibi", Pos::Postposition, &[P3sg, Dat]),
    ("mı", Pos::Question, &[Past, A2sg]),
    ("mı", Pos::Question, &[A1sg]),
];

fn implicit_zero_surface_flags(canonical_root: &str, pos: Pos) -> ExtRootFlags {
    let mut flags = ExtRootFlags::EMPTY;
    CompiledLexicon::embedded().for_each_canonical_root(canonical_root, |kok, _| {
        if kok.tur == pos {
            flags |= kok.ext_flags;
        }
    });
    flags
}

fn strip_implicit_morphemes(chain: &[MorphemeId], flags: ExtRootFlags) -> Vec<MorphemeId> {
    chain
        .iter()
        .copied()
        .filter(|&m| {
            !(m == Dat && flags.contains(ExtRootFlags::IMPLICIT_DATIVE)
                || m == P1sg && flags.contains(ExtRootFlags::IMPLICIT_P1SG)
                || m == P2sg && flags.contains(ExtRootFlags::IMPLICIT_P2SG))
        })
        .collect()
}

fn verify_roundtrip(c: &Analyzer, root: &str, pos: Pos, chain: &[MorphemeId]) {
    let Ok(surfaces) = c.generate(root, pos, chain) else {
        return;
    };
    assert!(
        !surfaces.is_empty(),
        "generate returned Ok(vec![]) for ({root:?}, {pos:?}, {chain:?})"
    );
    let canonical_root = sapkasiz(&kucult(root));
    let ext_flags = implicit_zero_surface_flags(&canonical_root, pos);
    let implicit_chain = strip_implicit_morphemes(chain, ext_flags);
    let allow_implicit = implicit_chain.len() < chain.len();

    for surface in surfaces {
        let parses = c.analyze(&surface);
        let matched = parses.iter().find(|a| {
            a.root == canonical_root
                && a.pos == pos
                && (a.morphemes.iter().map(|e| e.id).eq(chain.iter().copied())
                    || (allow_implicit
                        && a.morphemes
                            .iter()
                            .map(|e| e.id)
                            .eq(implicit_chain.iter().copied())))
        });
        assert!(
            matched.is_some(),
            "generate -> analyze round-trip failed for ({root:?}, {pos:?}, {chain:?}) -> {surface:?}; parses={parses:?}"
        );
        if let Some(a) = matched {
            assert_ud_feats_well_formed(&a.to_ud_feats());
        }
    }
}

#[test]
fn golden_alternation_matrix_roundtrip_and_ud_feats() {
    let c = analyzer();

    // Exhaustive golden alternation checks: Voicing, InverseHarmony, LastVowelDrop, Doubling,
    // CompoundP3sg, ProgressiveVowelDrop, DeYe/DiYi, Su, Irregular Pronouns, Copula, Derivations.
    let matrix: &[(&str, Pos, &[MorphemeId], &str)] = &[
        ("kitap", Pos::Noun, &[Acc], "kitabı"),
        ("kitap", Pos::Noun, &[A3pl, P1pl, Abl], "kitaplarımızdan"),
        ("ağaç", Pos::Noun, &[Dat], "ağaca"),
        ("renk", Pos::Noun, &[P3sg], "rengi"),
        ("kalp", Pos::Noun, &[Acc], "kalbi"),
        ("saat", Pos::Noun, &[A3pl], "saatler"),
        ("saat", Pos::Noun, &[Loc], "saatte"),
        ("hayal", Pos::Noun, &[Dat], "hayale"),
        ("burun", Pos::Noun, &[P1sg], "burnum"),
        ("oğul", Pos::Noun, &[P3sg], "oğlu"),
        ("hak", Pos::Noun, &[P3sg], "hakkı"),
        ("sır", Pos::Noun, &[Acc], "sırrı"),
        ("su", Pos::Noun, &[Gen], "suyun"),
        ("anasınıfı", Pos::Noun, &[Loc], "anasınıfında"),
        ("zeytinyağı", Pos::Noun, &[With], "zeytinyağlı"),
        ("baştacı", Pos::Noun, &[A3pl, P3sg], "baştaçları"),
        ("git", Pos::Verb, &[Prog1, A1sg], "gidiyorum"),
        ("başla", Pos::Verb, &[Prog1, A1sg], "başlıyorum"),
        ("kavur", Pos::Verb, &[Pass, Past], "kavruldu"),
        ("de", Pos::Verb, &[Prog1, A1sg], "diyorum"),
        ("ye", Pos::Verb, &[Fut, A1sg], "yiyeceğim"),
        ("oku", Pos::Verb, &[Unable, Past, A1sg], "okuyamadım"),
        ("oku", Pos::Verb, &[Fut, Past], "okuyacaktı"),
        ("ev", Pos::Noun, &[Loc, Rel, A3pl], "evdekiler"),
        ("güzel", Pos::Adjective, &[Ness, Abl], "güzellikten"),
        ("temiz", Pos::Adjective, &[Become, Past], "temizleşti"),
        ("ben", Pos::Pronoun(PronounKind::Personal), &[Dat], "bana"),
        ("gibi", Pos::Postposition, &[P3sg, Dat], "gibisine"),
        ("mı", Pos::Question, &[Past, A2sg], "mıydın"),
        ("içeri", Pos::Noun, &[Dat], "içeriye"),
        ("içeri", Pos::Noun, &[A3pl, Dat], "içerilere"),
    ];

    for &(root, pos, chain, expected_surface) in matrix {
        let forms = c
            .generate(root, pos, chain)
            .unwrap_or_else(|e| panic!("generate({root:?}, {pos:?}, {chain:?}) failed: {e}"));
        assert!(
            forms.iter().any(|s| s == expected_surface),
            "expected {expected_surface:?} in {forms:?} for ({root:?}, {pos:?}, {chain:?})"
        );
        verify_roundtrip(c, root, pos, chain);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn arbitrary_utf8_panic_freedom(s in "\\PC{0,64}") {
        let c = analyzer();
        let flex = c.with_mode(AnalysisMode::Flexible);
        let informal = c.with_mode(AnalysisMode::Informal);

        let exact = c.analyze(&s);
        let ascii = flex.analyze(&s);
        let inf = informal.analyze(&s);
        for a in exact.iter().chain(&ascii).chain(&inf) {
            assert_ud_feats_well_formed(&a.to_ud_feats());
        }

        let _ = c.disambiguate(&[s.as_str()]);
        let _ = flex.disambiguate(&[s.as_str()]);
        let inf_dis = informal.disambiguate(&[s.as_str()]);
        prop_assert_eq!(inf_dis.len(), 1);
        let _ = c.search_roots(&s);
        let _ = flex.search_roots(&s);
        let _ = informal.search_roots(&s);
        let _ = c.search_stems(&s);
        let _ = informal.search_stems(&s);
        for sent in informal.analyze_text(&s) {
            for tok in sent {
                prop_assert!(tok.start <= tok.end && tok.end <= s.len());
                prop_assert!(s.is_char_boundary(tok.start) && s.is_char_boundary(tok.end));
            }
        }
        let _ = informal.restore_diacritics(&s);

        let spans = tokenize(&s);
        let mut prev_end = 0usize;
        for sp in &spans {
            assert!(sp.start >= prev_end && sp.start <= sp.end && sp.end <= s.len());
            assert_eq!(sp.text, &s[sp.start..sp.end]);
            prev_end = sp.end;
        }
        let _ = sentence_spans(&s);
        let _ = sentences(&s);

        let syls = syllabify(&s);
        assert_eq!(syls.concat(), s);
        if let Some(strict) = syllabify_strict(&s) {
            assert_eq!(strict.concat(), s);
        }

        let loc_auto = SuffixSpec::from_morphemes(&[Loc]);
        let acc_always = SuffixSpec::from_morphemes(&[Acc]).with_apostrophe(ApostrophePolicy::Always);
        let gen_never = SuffixSpec::from_morphemes(&[Gen]).with_apostrophe(ApostrophePolicy::Never);
        let _ = c.attach(&s, &loc_auto);
        let _ = c.attach(&s, &acc_always);
        let _ = c.attach(&s, &gen_never);

        let _ = c.restore_diacritics(&s);
        if let Some(parts) = c.split_compound(&s) {
            assert_eq!(parts.len(), 2);
            assert!(parts.iter().all(|p| !p.is_empty()));
        }

        let suggestions = c.suggest(&s, 5);
        assert!(suggestions.len() <= 5);
        for item in &suggestions {
            assert!(item.distance.is_finite());
            assert!(item.distance >= 0.0);
        }
        for win in suggestions.windows(2) {
            assert!(win[0].distance <= win[1].distance);
        }
        for (i, item) in suggestions.iter().enumerate() {
            assert!(
                !suggestions[i + 1..].iter().any(|o| o.word == item.word),
                "duplicate suggestion {:?} in {suggestions:?}",
                item.word
            );
        }
    }

    #[test]
    fn noisy_turkish_text_invariants(
        s in "[a-zA-ZçğıİöşüÇĞIÖŞÜâîû0-9'’.,!?\\-: \n\t@#🚀]{0,96}"
    ) {
        let c = analyzer();
        let flex = c.with_mode(AnalysisMode::Flexible);
        let informal = c.with_mode(AnalysisMode::Informal);

        let spans = tokenize(&s);
        let mut cursor = ByteCharCursor::new(&s);
        for sp in &spans {
            assert_eq!(cursor.byte_to_char(sp.start), s[..sp.start].chars().count());
            assert_eq!(cursor.byte_to_char(sp.end), s[..sp.end].chars().count());
        }

        let _ = c.restore_diacritics(&s);
        let _ = informal.restore_diacritics(&s);
        let _ = flex.search_roots(&s);
        let _ = flex.search_stems(&s);
        let _ = informal.search_roots(&s);
        let _ = informal.search_stems(&s);
        for sent in informal.analyze_text(&s) {
            for tok in sent {
                prop_assert!(tok.start <= tok.end && tok.end <= s.len());
                prop_assert!(s.is_char_boundary(tok.start) && s.is_char_boundary(tok.end));
            }
        }
        assert_eq!(syllabify(&s).concat(), s);
        let _ = c.attach(&s, &SuffixSpec::from_morphemes(&[A3pl, P1pl, Abl]));
        let _ = c.split_compound(&s);

        let suggestions = c.suggest(&s, 5);
        assert!(suggestions.len() <= 5);
        for item in &suggestions {
            assert!(item.distance.is_finite());
            assert!(item.distance >= 0.0);
        }
        for win in suggestions.windows(2) {
            assert!(win[0].distance <= win[1].distance);
        }
        for (i, item) in suggestions.iter().enumerate() {
            assert!(
                !suggestions[i + 1..].iter().any(|o| o.word == item.word),
                "duplicate suggestion {:?} in {suggestions:?}",
                item.word
            );
        }
    }

    #[test]
    fn bidirectional_generate_analyze_roundtrip(
        kind in 0u8..4,
        root_idx in 0usize..64,
        chain_idx in 0usize..64,
    ) {
        let c = analyzer();
        match kind {
            0 => {
                let root = NOUN_ROOTS[root_idx % NOUN_ROOTS.len()];
                let chain = NOUN_CHAINS[chain_idx % NOUN_CHAINS.len()];
                verify_roundtrip(c, root, Pos::Noun, chain);
            }
            1 => {
                let root = VERB_ROOTS[root_idx % VERB_ROOTS.len()];
                let chain = VERB_CHAINS[chain_idx % VERB_CHAINS.len()];
                verify_roundtrip(c, root, Pos::Verb, chain);
            }
            2 => {
                let root = ADJ_ROOTS[root_idx % ADJ_ROOTS.len()];
                let chain = ADJ_CHAINS[chain_idx % ADJ_CHAINS.len()];
                verify_roundtrip(c, root, Pos::Adjective, chain);
            }
            _ => {
                let (root, pos, chain) = IRREGULAR_CASES[root_idx % IRREGULAR_CASES.len()];
                verify_roundtrip(c, root, pos, chain);
            }
        }
    }

    #[test]
    fn exact_policy_is_subset_of_ascii_policy(
        kind in 0u8..3,
        root_idx in 0usize..64,
        chain_idx in 0usize..64,
        capitalize in any::<bool>(),
    ) {
        let c = analyzer();
        let (root, pos, chain) = match kind {
            0 => (
                NOUN_ROOTS[root_idx % NOUN_ROOTS.len()],
                Pos::Noun,
                NOUN_CHAINS[chain_idx % NOUN_CHAINS.len()],
            ),
            1 => (
                VERB_ROOTS[root_idx % VERB_ROOTS.len()],
                Pos::Verb,
                VERB_CHAINS[chain_idx % VERB_CHAINS.len()],
            ),
            _ => (
                ADJ_ROOTS[root_idx % ADJ_ROOTS.len()],
                Pos::Adjective,
                ADJ_CHAINS[chain_idx % ADJ_CHAINS.len()],
            ),
        };
        let Ok(forms) = c.generate(root, pos, chain) else {
            return Ok(());
        };
        for form in forms {
            // Skip circumflex inputs (circumflex suffix guard is Exact-specific by design).
            if form.chars().any(sapkali_mi) {
                continue;
            }
            let word = if capitalize {
                let mut chs = form.chars();
                match chs.next() {
                    Some('i') => format!("İ{}", chs.as_str()),
                    Some('ı') => format!("I{}", chs.as_str()),
                    Some(first) => format!("{}{}", first.to_uppercase(), chs.as_str()),
                    None => form,
                }
            } else {
                form
            };
            let exact: Vec<Analysis> = c.analyze_with_mode(&word, AnalysisMode::Strict);
            let ascii: Vec<Analysis> = c.analyze_with_mode(&word, AnalysisMode::Flexible);
            for a in &exact {
                prop_assert!(
                    ascii.contains(a),
                    "ExactPolicy parse missing from AsciiPolicy for {word:?}: {a:?}"
                );
            }
        }
    }
}
