//! Integration tests for `kokek-core` v0.5 Seam 1 APIs consumed by `kokek-norm`:
//! - `Analyzer::render_analysis_surface`
//! - `Analyzer::is_vulgar_analysis`
//! - `Analyzer::proper_headword` (`ProperHeadwordInfo`)
//! - `Analyzer::informal_rewrites` (`InformalRewrite`, `InformalRewriteKind`)

use kokek_core::{
    AnalysisMode, Analyzer, InformalRewrite, InformalRewriteKind, Pos, ProperHeadwordInfo,
};

fn analyzer() -> Analyzer {
    Analyzer::new()
}

#[test]
fn render_analysis_surface_restores_diacritics_and_casing() {
    let a = analyzer();

    let gozluk_parses = a.analyze_with_mode("gozluk", AnalysisMode::Flexible);
    let gozluk = gozluk_parses
        .iter()
        .find(|p| p.root == "gözlük" && p.pos == Pos::Noun)
        .expect("flexible analysis must contain `gözlük`");
    assert_eq!(a.render_analysis_surface("gozluk", gozluk), "gözlük");

    let istanbul_parses = a.analyze_with_mode("Istanbul'dan", AnalysisMode::Flexible);
    let istanbul = istanbul_parses
        .iter()
        .find(|p| p.root == "istanbul" && p.pos == Pos::ProperNoun)
        .expect("flexible analysis must contain `istanbul` ProperNoun");
    assert_eq!(
        a.render_analysis_surface("Istanbul'dan", istanbul),
        "İstanbul'dan"
    );

    let kitabini_parses = a.analyze_with_mode("kitabini", AnalysisMode::Flexible);
    let kitabini = kitabini_parses
        .iter()
        .find(|p| p.root == "kitap" && p.pos == Pos::Noun)
        .expect("flexible analysis must contain `kitap` Noun");
    assert_eq!(a.render_analysis_surface("kitabini", kitabini), "kitabını");
}

#[test]
fn is_vulgar_analysis_identifies_vulgar_roots_and_excludes_clean_words() {
    let a = analyzer();

    let sik_parses = a.analyze_with_mode("sik", AnalysisMode::Strict);
    let sik_vulgar = sik_parses
        .iter()
        .find(|p| p.root == "sik" && p.pos == Pos::Noun)
        .expect("strict analysis must contain `sik` [Noun, Vulgar]");
    assert!(
        a.is_vulgar_analysis(sik_vulgar),
        "Vulgar-flagged `sik` must return true"
    );

    let kitap_parses = a.analyze_with_mode("kitap", AnalysisMode::Strict);
    assert!(!kitap_parses.is_empty());
    assert!(
        kitap_parses.iter().all(|p| !a.is_vulgar_analysis(p)),
        "`kitap` analyses must not be flagged vulgar"
    );

    let sik_clean_parses = a.analyze_with_mode("sık", AnalysisMode::Strict);
    assert!(!sik_clean_parses.is_empty());
    assert!(
        sik_clean_parses.iter().all(|p| !a.is_vulgar_analysis(p)),
        "`sık` analyses must not be flagged vulgar"
    );
}

#[test]
fn proper_headword_resolves_turkish_locale_en_no_quote_and_tier() {
    let a = analyzer();

    assert_eq!(
        a.proper_headword("ümraniye"),
        Some(ProperHeadwordInfo {
            canonical: "Ümraniye".to_string(),
            no_quote: false,
            verified: true,
        })
    );

    assert_eq!(
        a.proper_headword("istanbul"),
        Some(ProperHeadwordInfo {
            canonical: "İstanbul".to_string(),
            no_quote: false,
            verified: true,
        })
    );

    #[cfg(not(feature = "slim"))]
    assert_eq!(
        a.proper_headword("ismail"),
        Some(ProperHeadwordInfo {
            canonical: "İsmail".to_string(),
            no_quote: false,
            verified: false,
        })
    );

    // LocaleEn: ASCII `I`, NOT Turkish `İ`!
    let icardi = a
        .proper_headword("icardi")
        .expect("`icardi` must resolve as ProperNoun");
    assert_eq!(
        icardi,
        ProperHeadwordInfo {
            canonical: "Icardi".to_string(),
            no_quote: false,
            verified: true,
        }
    );
    assert!(
        icardi.canonical.starts_with('I') && !icardi.canonical.starts_with('İ'),
        "LocaleEn proper noun must start with ASCII `I`, got {:?}",
        icardi.canonical
    );
    assert_eq!(a.proper_headword("ıcardi"), Some(icardi));

    // ExtRootFlags::NO_QUOTE entries from Zemberek `proper.dict` (`Arap`, `Atatürkçü`, `Türkolog`).
    assert_eq!(
        a.proper_headword("arap"),
        Some(ProperHeadwordInfo {
            canonical: "Arap".to_string(),
            no_quote: true,
            verified: true,
        })
    );
    assert_eq!(
        a.proper_headword("atatürkçü"),
        Some(ProperHeadwordInfo {
            canonical: "Atatürkçü".to_string(),
            no_quote: true,
            verified: true,
        })
    );
    assert_eq!(
        a.proper_headword("türkolog"),
        Some(ProperHeadwordInfo {
            canonical: "Türkolog".to_string(),
            no_quote: true,
            verified: true,
        })
    );

    // Zemberek `proper.dict:1887` stores `Türkçe` without `[A:NoQuote]`; verify exact lexicon reflection.
    assert_eq!(
        a.proper_headword("türkçe"),
        Some(ProperHeadwordInfo {
            canonical: "Türkçe".to_string(),
            no_quote: false,
            verified: true,
        })
    );

    // Common nouns and empty/unknown stems must return `None`.
    assert_eq!(a.proper_headword("masa"), None);
    assert_eq!(a.proper_headword(""), None);
    assert_eq!(a.proper_headword("olmayanozelisim"), None);

    // Overlay proper noun with `NoQuote` resolves as verified.
    let mut with_overlay = analyzer();
    with_overlay
        .add_dictionary("Özeldeneme [P:Prop; A:NoQuote]\n")
        .expect("add overlay proper noun");
    assert_eq!(
        with_overlay.proper_headword("özeldeneme"),
        Some(ProperHeadwordInfo {
            canonical: "Özeldeneme".to_string(),
            no_quote: true,
            verified: true,
        })
    );
}

#[test]
fn informal_rewrites_emits_structured_candidates_by_kind() {
    let a = analyzer();

    let elong = a.informal_rewrites("tatlımmm");
    assert!(
        elong.contains(&InformalRewrite {
            parts: vec!["tatlım".to_string()],
            kind: InformalRewriteKind::Elongation,
            soft_homograph: false,
        }),
        "expected Elongation `[\"tatlım\"]`, got {elong:?}"
    );

    let verb = a.informal_rewrites("yapcam");
    assert!(
        verb.contains(&InformalRewrite {
            parts: vec!["yapacağım".to_string()],
            kind: InformalRewriteKind::SpokenVerb,
            soft_homograph: false,
        }),
        "expected SpokenVerb `[\"yapacağım\"]`, got {verb:?}"
    );

    let split = a.informal_rewrites("herşey");
    assert!(
        split.contains(&InformalRewrite {
            parts: vec!["her".to_string(), "şey".to_string()],
            kind: InformalRewriteKind::ColloquialSplit,
            soft_homograph: false,
        }),
        "expected ColloquialSplit `[\"her\", \"şey\"]`, got {split:?}"
    );

    let direk = a.informal_rewrites("direk");
    assert!(
        direk.iter().any(|r| {
            r.parts == ["direkt"]
                && r.kind == InformalRewriteKind::ColloquialSingle
                && r.soft_homograph
        }),
        "expected soft_homograph ColloquialSingle `[\"direkt\"]`, got {direk:?}"
    );

    let single = a.informal_rewrites("deil");
    assert!(
        single.contains(&InformalRewrite {
            parts: vec!["değil".to_string()],
            kind: InformalRewriteKind::ColloquialSingle,
            soft_homograph: false,
        }),
        "expected ColloquialSingle `[\"değil\"]`, got {single:?}"
    );

    let stem_err = a.informal_rewrites("herkezden");
    assert!(
        stem_err.contains(&InformalRewrite {
            parts: vec!["herkesten".to_string()],
            kind: InformalRewriteKind::StemMisspelling,
            soft_homograph: false,
        }),
        "expected StemMisspelling `[\"herkesten\"]`, got {stem_err:?}"
    );

    assert!(a.informal_rewrites("kitap").is_empty());
    assert!(a.informal_rewrites("#tatlımmm").is_empty());
}
