//! Property-based invariants (`proptest`, dev-dependency only) verifying:
//! 1. Arbitrary UTF-8 & noisy Turkish panic-freedom across all public entrypoints.
//! 2. Bidirectional `generate -> analyze` round-trip invariant across sampled roots & inflection
//!    chains plus the golden alternation matrix.
//! 3. `ExactPolicy ⊆ AsciiPolicy` subset guarantee for clean Turkish words.
//! 4. `syllabify` lossless slicing & `UdFeats` canonical UD v2 alphabetical ordering.

use std::sync::OnceLock;

use kokek_core::automaton::EkId::{self, *};
use kokek_core::bolutleme::{ByteCharCursor, cumle_parcalari, cumleler, parcalar};
use kokek_core::lexicon::{Tur, ZamirTur};
use kokek_core::phonology::{kucult, sapkali_mi, sapkasiz};
use kokek_core::{
    Analiz, ApostrophePolicy, Cozumleyici, SuffixSpec, UdFeats, syllabify, syllabify_strict,
};
use proptest::prelude::*;

fn analyzer() -> &'static Cozumleyici {
    static A: OnceLock<Cozumleyici> = OnceLock::new();
    A.get_or_init(Cozumleyici::new)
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

const NOUN_CHAINS: &[&[EkId]] = &[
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

const VERB_CHAINS: &[&[EkId]] = &[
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

const ADJ_CHAINS: &[&[EkId]] = &[
    &[],
    &[Ness],
    &[Ness, Abl],
    &[A3pl],
    &[Acc],
    &[Cop],
    &[Become, Past],
    &[Ly],
];

const IRREGULAR_CASES: &[(&str, Tur, &[EkId])] = &[
    ("ben", Tur::Zamir(ZamirTur::Kisi), &[Dat]),
    ("ben", Tur::Zamir(ZamirTur::Kisi), &[Gen]),
    ("sen", Tur::Zamir(ZamirTur::Kisi), &[Dat]),
    ("sen", Tur::Zamir(ZamirTur::Kisi), &[Ins]),
    ("o", Tur::Zamir(ZamirTur::Kisi), &[A3pl, Abl]),
    ("biz", Tur::Zamir(ZamirTur::Kisi), &[Gen]),
    ("kendi", Tur::Zamir(ZamirTur::Donus), &[P1sg, Loc]),
    ("kendi", Tur::Zamir(ZamirTur::Donus), &[P3sg, Dat]),
    ("gibi", Tur::Edat, &[P3sg, Dat]),
    ("mı", Tur::Soru, &[Past, A2sg]),
    ("mı", Tur::Soru, &[A1sg]),
];

fn verify_roundtrip(c: &Cozumleyici, root: &str, pos: Tur, chain: &[EkId]) {
    let Ok(surfaces) = c.generate(root, pos, chain) else {
        return;
    };
    assert!(
        !surfaces.is_empty(),
        "generate returned Ok(vec![]) for ({root:?}, {pos:?}, {chain:?})"
    );
    let canonical_root = sapkasiz(&kucult(root));
    let expected_ids: Vec<&str> = chain.iter().map(|e| e.as_str()).collect();
    for surface in surfaces {
        let parses = c.cozumle(&surface);
        let matched = parses.iter().find(|a| {
            a.kok == canonical_root
                && a.tur == pos
                && a.ekler
                    .iter()
                    .map(|e| e.kimlik)
                    .eq(expected_ids.iter().copied())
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
    let matrix: &[(&str, Tur, &[EkId], &str)] = &[
        ("kitap", Tur::Isim, &[Acc], "kitabı"),
        ("kitap", Tur::Isim, &[A3pl, P1pl, Abl], "kitaplarımızdan"),
        ("ağaç", Tur::Isim, &[Dat], "ağaca"),
        ("renk", Tur::Isim, &[P3sg], "rengi"),
        ("kalp", Tur::Isim, &[Acc], "kalbi"),
        ("saat", Tur::Isim, &[A3pl], "saatler"),
        ("saat", Tur::Isim, &[Loc], "saatte"),
        ("hayal", Tur::Isim, &[Dat], "hayale"),
        ("burun", Tur::Isim, &[P1sg], "burnum"),
        ("oğul", Tur::Isim, &[P3sg], "oğlu"),
        ("hak", Tur::Isim, &[P3sg], "hakkı"),
        ("sır", Tur::Isim, &[Acc], "sırrı"),
        ("su", Tur::Isim, &[Gen], "suyun"),
        ("anasınıfı", Tur::Isim, &[Loc], "anasınıfında"),
        ("zeytinyağı", Tur::Isim, &[With], "zeytinyağlı"),
        ("baştacı", Tur::Isim, &[A3pl, P3sg], "baştaçları"),
        ("git", Tur::Fiil, &[Prog1, A1sg], "gidiyorum"),
        ("başla", Tur::Fiil, &[Prog1, A1sg], "başlıyorum"),
        ("kavur", Tur::Fiil, &[Pass, Past], "kavruldu"),
        ("de", Tur::Fiil, &[Prog1, A1sg], "diyorum"),
        ("ye", Tur::Fiil, &[Fut, A1sg], "yiyeceğim"),
        ("oku", Tur::Fiil, &[Unable, Past, A1sg], "okuyamadım"),
        ("oku", Tur::Fiil, &[Fut, Past], "okuyacaktı"),
        ("ev", Tur::Isim, &[Loc, Rel, A3pl], "evdekiler"),
        ("güzel", Tur::Sifat, &[Ness, Abl], "güzellikten"),
        ("temiz", Tur::Sifat, &[Become, Past], "temizleşti"),
        ("ben", Tur::Zamir(ZamirTur::Kisi), &[Dat], "bana"),
        ("gibi", Tur::Edat, &[P3sg, Dat], "gibisine"),
        ("mı", Tur::Soru, &[Past, A2sg], "mıydın"),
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

        let exact = c.cozumle(&s);
        let ascii = c.cozumle_ascii(&s);
        for a in exact.iter().chain(&ascii) {
            assert_ud_feats_well_formed(&a.to_ud_feats());
        }

        let _ = c.cumle(&[s.as_str()]);
        let _ = c.cumle_esnek(&[s.as_str()]);
        let _ = c.arama_kokleri(&s, false);
        let _ = c.arama_kokleri(&s, true);
        let _ = c.arama_govdeleri(&s, false);

        let spans = parcalar(&s);
        let mut prev_end = 0usize;
        for sp in &spans {
            assert!(sp.bas >= prev_end && sp.bas <= sp.son && sp.son <= s.len());
            assert_eq!(sp.metin, &s[sp.bas..sp.son]);
            prev_end = sp.son;
        }
        let _ = cumle_parcalari(&s);
        let _ = cumleler(&s);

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
    }

    #[test]
    fn noisy_turkish_text_invariants(
        s in "[a-zA-ZçğıİöşüÇĞIÖŞÜâîû0-9'’.,!?\\-: \n\t@#🚀]{0,96}"
    ) {
        let c = analyzer();

        let spans = parcalar(&s);
        let mut cursor = ByteCharCursor::new(&s);
        for sp in &spans {
            assert_eq!(cursor.byte_to_char(sp.bas), s[..sp.bas].chars().count());
            assert_eq!(cursor.byte_to_char(sp.son), s[..sp.son].chars().count());
        }

        let _ = c.restore_diacritics(&s);
        let _ = c.arama_kokleri(&s, true);
        let _ = c.arama_govdeleri(&s, true);
        assert_eq!(syllabify(&s).concat(), s);
        let _ = c.attach(&s, &SuffixSpec::from_morphemes(&[A3pl, P1pl, Abl]));
        let _ = c.split_compound(&s);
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
                verify_roundtrip(c, root, Tur::Isim, chain);
            }
            1 => {
                let root = VERB_ROOTS[root_idx % VERB_ROOTS.len()];
                let chain = VERB_CHAINS[chain_idx % VERB_CHAINS.len()];
                verify_roundtrip(c, root, Tur::Fiil, chain);
            }
            2 => {
                let root = ADJ_ROOTS[root_idx % ADJ_ROOTS.len()];
                let chain = ADJ_CHAINS[chain_idx % ADJ_CHAINS.len()];
                verify_roundtrip(c, root, Tur::Sifat, chain);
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
                Tur::Isim,
                NOUN_CHAINS[chain_idx % NOUN_CHAINS.len()],
            ),
            1 => (
                VERB_ROOTS[root_idx % VERB_ROOTS.len()],
                Tur::Fiil,
                VERB_CHAINS[chain_idx % VERB_CHAINS.len()],
            ),
            _ => (
                ADJ_ROOTS[root_idx % ADJ_ROOTS.len()],
                Tur::Sifat,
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
            let exact: Vec<Analiz> = c.cozumle(&word);
            let ascii: Vec<Analiz> = c.cozumle_ascii(&word);
            for a in &exact {
                prop_assert!(
                    ascii.contains(a),
                    "ExactPolicy parse missing from AsciiPolicy for {word:?}: {a:?}"
                );
            }
        }
    }
}
