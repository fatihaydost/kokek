//! Behavioral integration tests for Zemberek 0.20.1 parity, asymmetric circumflex matching,
//! multi-pronunciation / `LocaleEn` branching, runtime alphanumeric/domain stems, and
//! `ExtRootFlags::VULGAR` suppression across `Strict`, `Flexible`, `restore_diacritics`,
//! `suggest`, `generate`, and `attach`.

use std::collections::HashSet;
use std::sync::OnceLock;

use kokek_core::lexicon::ExtRootFlags;
use kokek_core::{
    Analysis, AnalysisMode, Analyzer, ApostrophePolicy,
    MorphemeId::{self, *},
    Pos, SpanKind, SuffixSpec, tokenize,
};

fn analyzer() -> &'static Analyzer {
    static A: OnceLock<Analyzer> = OnceLock::new();
    A.get_or_init(Analyzer::new)
}

fn has_root_pos(analyses: &[Analysis], root: &str, pos: Pos) -> bool {
    analyses.iter().any(|a| a.root == root && a.pos == pos)
}

fn has_dict_pos(analyses: &[Analysis], dict: &str, pos: Pos) -> bool {
    analyses
        .iter()
        .any(|a| a.dictionary_form == dict && a.pos == pos)
}

fn has_morpheme(analyses: &[Analysis], root: &str, pos: Pos, mid: MorphemeId) -> bool {
    analyses
        .iter()
        .any(|a| a.root == root && a.pos == pos && a.morphemes.iter().any(|m| m.id == mid))
}

fn assert_no_duplicates(word: &str, analyses: &[Analysis]) {
    let mut seen = HashSet::new();
    for a in analyses {
        let key = (
            a.root.as_str(),
            a.pos,
            a.dictionary_form.as_str(),
            a.morphemes
                .iter()
                .map(|m| (m.id, m.surface.as_str()))
                .collect::<Vec<_>>(),
        );
        assert!(
            seen.insert(key),
            "duplicate analysis emitted for `{word}`: {a:?}"
        );
    }
}

#[test]
fn strict_circumflex_is_asymmetric_like_0201() {
    let a = analyzer();

    // Circumflexed input: ONLY matching circumflexed headwords survive in Strict mode.
    let hala_hat = a.analyze("hâlâ");
    assert_eq!(hala_hat.len(), 1, "hâlâ strict parses: {hala_hat:?}");
    assert_eq!(hala_hat[0].dictionary_form, "hâlâ");
    assert_eq!(hala_hat[0].pos, Pos::Adverb);

    let kar_hat = a.analyze("kâr");
    assert_eq!(kar_hat.len(), 1, "kâr strict parses: {kar_hat:?}");
    assert_eq!(kar_hat[0].dictionary_form, "kâr");
    assert_eq!(kar_hat[0].pos, Pos::Noun);

    let kagidi_hat = a.analyze("kâğıdı");
    assert!(!kagidi_hat.is_empty());
    assert!(
        kagidi_hat
            .iter()
            .all(|x| x.dictionary_form.starts_with("kâğıt")),
        "kâğıdı must only match circumflexed kâğıt stems: {kagidi_hat:?}"
    );

    // Plain input: asymmetric matching still finds circumflexed headwords alongside plain ones.
    let hala_plain = a.analyze("hala");
    assert!(
        has_dict_pos(&hala_plain, "hâlâ", Pos::Adverb),
        "hala must include hâlâ:Adv: {hala_plain:?}"
    );
    assert!(
        has_root_pos(&hala_plain, "hal", Pos::Noun),
        "hala must include hal+a: {hala_plain:?}"
    );
    assert!(
        has_dict_pos(&hala_plain, "hala", Pos::Noun),
        "hala must include hala:Noun: {hala_plain:?}"
    );

    let kar_plain = a.analyze("kar");
    assert!(has_dict_pos(&kar_plain, "kâr", Pos::Noun));
    assert!(has_dict_pos(&kar_plain, "kar", Pos::Noun));
    assert!(has_root_pos(&kar_plain, "kar", Pos::Verb));

    let kagit_plain = a.analyze("kağıt");
    assert!(has_dict_pos(&kagit_plain, "kâğıt", Pos::Noun));
    assert!(has_dict_pos(&kagit_plain, "kâğıt", Pos::Adjective));

    // Flexible mode keeps symmetric circumflex folding.
    let hala_flex = a.analyze_with_mode("hâlâ", AnalysisMode::Flexible);
    assert!(
        has_dict_pos(&hala_flex, "hâlâ", Pos::Adverb)
            && has_dict_pos(&hala_flex, "hala", Pos::Noun)
            && has_root_pos(&hala_flex, "hal", Pos::Noun),
        "Flexible mode must keep symmetric circumflex folding: {hala_flex:?}"
    );
    let kar_flex = a.analyze_with_mode("kâr", AnalysisMode::Flexible);
    assert!(
        has_dict_pos(&kar_flex, "kâr", Pos::Noun)
            && has_dict_pos(&kar_flex, "kar", Pos::Noun)
            && has_root_pos(&kar_flex, "kar", Pos::Verb),
        "Flexible mode must fold kâr symmetrically: {kar_flex:?}"
    );
}

#[test]
fn multipron_and_locale_en() {
    let a = analyzer();

    let cases: &[(&str, &str, Pos)] = &[
        ("OpenAI'nin", "openai", Pos::ProperNoun),
        ("OpenAI'ın", "openai", Pos::ProperNoun),
        ("OpenAI'ye", "openai", Pos::ProperNoun),
        ("OpenAI", "openai", Pos::ProperNoun),
        ("Binance'in", "binance", Pos::ProperNoun),
        ("Binance'ın", "binance", Pos::ProperNoun),
        ("Zelenskiy'nin", "zelenskiy", Pos::ProperNoun),
        ("Zelenskiy'e", "zelenskiy", Pos::ProperNoun),
        ("Instagram'da", "ınstagram", Pos::ProperNoun),
        ("iPhone'u", "iphone", Pos::Noun),
        ("CIA'nın", "cia", Pos::Abbreviation),
        ("CIA'in", "cia", Pos::Abbreviation),
        ("CIA'ye", "cia", Pos::Abbreviation),
        ("Icardi'nin", "icardi", Pos::ProperNoun),
        ("Icardi'ye", "icardi", Pos::ProperNoun),
        #[cfg(not(feature = "slim"))]
        ("LinkedIn'de", "linkedin", Pos::ProperNoun),
        ("FBI'ın", "fbi", Pos::Abbreviation),
    ];

    for &(word, expected_root, expected_pos) in cases {
        let parses = a.analyze(word);
        assert_no_duplicates(word, &parses);
        assert!(
            has_root_pos(&parses, expected_root, expected_pos),
            "`{word}` expected ({expected_root}, {expected_pos:?}), got {parses:?}"
        );
    }

    // Bare OpenAI must produce a single deduplicated ProperNoun parse despite 2 pronunciations.
    let bare_openai = a.analyze("OpenAI");
    let openai_prop_count = bare_openai
        .iter()
        .filter(|x| x.root == "openai" && x.pos == Pos::ProperNoun)
        .count();
    assert_eq!(
        openai_prop_count, 1,
        "bare OpenAI must deduplicate identical parses: {bare_openai:?}"
    );

    // Multi-pronunciation generation produces both harmony realizations without duplicates.
    let gen_openai = a
        .generate("OpenAI", Pos::ProperNoun, &[Gen])
        .expect("OpenAI generate must resolve via LocaleEn");
    assert!(
        gen_openai.iter().any(|s| s == "openainin") && gen_openai.iter().any(|s| s == "openaiın"),
        "OpenAI+Gen should yield both pronunciations: {gen_openai:?}"
    );
    let unique_gen: HashSet<&str> = gen_openai.iter().map(String::as_str).collect();
    assert_eq!(
        unique_gen.len(),
        gen_openai.len(),
        "duplicate generated forms: {gen_openai:?}"
    );

    // attach() respects LocaleEn casing for ASCII-I roots.
    assert_eq!(
        a.attach("Instagram", &SuffixSpec::from_morphemes(&[Loc])),
        "Instagram'da"
    );
    assert_eq!(
        a.attach("Icardi", &SuffixSpec::from_morphemes(&[Dat])),
        "Icardi'ye"
    );
    assert_eq!(
        a.attach("OpenAI", &SuffixSpec::from_morphemes(&[Gen])),
        "OpenAI'nin"
    );
}

#[test]
fn post_0171_morphotactics() {
    let a = analyzer();

    // deyip / yiyip / !diyip
    let deyip = a.analyze("deyip");
    assert!(
        has_morpheme(&deyip, "de", Pos::Verb, AfterDoingSo),
        "deyip must parse as de+yip: {deyip:?}"
    );
    let yiyip = a.analyze("yiyip");
    assert!(
        has_morpheme(&yiyip, "ye", Pos::Verb, AfterDoingSo),
        "yiyip must parse as ye+yip: {yiyip:?}"
    );
    assert!(
        a.analyze("diyip").is_empty(),
        "diyip must remain invalid in Strict mode: {:?}",
        a.analyze("diyip")
    );

    // -mada / -yışta + copula person / Cop
    assert!(has_morpheme(
        &a.analyze("yapmadadır"),
        "yap",
        Pos::Verb,
        Inf2
    ));
    assert!(has_morpheme(
        &a.analyze("bakıştadır"),
        "bak",
        Pos::Verb,
        Inf3
    ));
    assert!(has_morpheme(
        &a.analyze("erişteydiniz"),
        "er",
        Pos::Verb,
        Inf3
    ));
    assert!(has_morpheme(
        &a.analyze("kaplamalardaydın"),
        "kapla",
        Pos::Verb,
        Inf2
    ));
    // Negative AorPart + Abl (gelmezden)
    let gelmezden = a.analyze("gelmezden");
    assert!(
        gelmezden.iter().any(|x| {
            x.root == "gel"
                && x.pos == Pos::Verb
                && x.morphemes.iter().any(|m| m.id == AorPart)
                && x.morphemes.iter().any(|m| m.id == Abl)
        }),
        "gelmezden must parse with AorPart+Abl: {gelmezden:?}"
    );

    // FeelLike / Inf2 without Abl/Loc/Ins must NOT accept copula person (0.20.1 fix)
    let acilanasiniz = a.analyze("acılanasınız");
    assert!(
        !acilanasiniz.iter().any(|x| {
            x.morphemes.iter().any(|m| m.id == FeelLike)
                && x.morphemes
                    .iter()
                    .any(|m| matches!(m.id, A1sg | A2sg | A1pl | A2pl | A3pl))
        }),
        "FeelLike without Abl/Loc/Ins must reject copula person: {acilanasiniz:?}"
    );
    assert!(
        a.analyze("radyolojilerdedirler").is_empty(),
        "nCopBeforeA3pl must reject double A3pl: {:?}",
        a.analyze("radyolojilerdedirler")
    );

    // nA3pl after Pres with Dat/Loc/Abl/Ins -> Past/Narr/Cond/While
    let naralarmis = a.analyze("naralarmış");
    assert!(
        naralarmis.iter().any(|x| {
            x.root == "nar"
                && x.morphemes.iter().any(|m| m.id == Dat)
                && x.morphemes.iter().any(|m| m.id == A3pl)
                && x.morphemes.iter().any(|m| m.id == Narr)
        }),
        "naralarmış must parse via nA3pl_ST -> Narr: {naralarmis:?}"
    );

    // Abbreviations + With / Without / Ness (ABD'li, ABD'siz, ABD'lik)
    assert!(has_morpheme(
        &a.analyze("ABD'li"),
        "abd",
        Pos::Abbreviation,
        With
    ));
    assert!(has_morpheme(
        &a.analyze("ABD'siz"),
        "abd",
        Pos::Abbreviation,
        Without
    ));
    assert!(has_morpheme(
        &a.analyze("ABD'lik"),
        "abd",
        Pos::Abbreviation,
        Ness
    ));

    // Multi-apostrophe proper noun (Kur'an'da, Kur'an'ı)
    assert!(has_morpheme(
        &a.analyze("Kur'an'da"),
        "kuran",
        Pos::ProperNoun,
        Loc
    ));
    assert!(has_morpheme(
        &a.analyze("Kur'an'ı"),
        "kuran",
        Pos::ProperNoun,
        Acc
    ));

    // Runtime alphanumeric & domain stems -> Pos::ProperNoun
    for &(word, expected_mid) in &[
        ("3G'ye", Dat),
        ("3G'nin", Gen),
        ("4.5G'ye", Dat),
        ("F-16'lar", A3pl),
        ("COVID-19'a", Dat),
        ("meb.gov.tr'den", Abl),
        ("google.com'da", Loc),
        ("t.co'dan", Abl),
    ] {
        let parses = a.analyze(word);
        assert!(
            parses.iter().any(|x| {
                x.pos == Pos::ProperNoun && x.morphemes.iter().any(|m| m.id == expected_mid)
            }),
            "`{word}` must parse as Pos::ProperNoun with {expected_mid:?}, got {parses:?}"
        );
    }

    // Tokenizer keeps URL/www spans as SpanKind::Address; full URLs stay unanalyzed.
    let toks = tokenize("www.meb.gov.tr adresi");
    assert_eq!(toks[0].kind, SpanKind::Address);
    assert_eq!(toks[0].text, "www.meb.gov.tr");
    assert!(
        a.analyze("https://ornek.tr/yapcam").is_empty(),
        "full URL with scheme/path must not be analyzed as domain stem"
    );

    // FamilyMember / ImplicitP1sg / ImplicitP2sg
    assert!(has_root_pos(&a.analyze("annemler"), "annemler", Pos::Noun));
    assert!(has_morpheme(
        &a.analyze("annemleri"),
        "annemler",
        Pos::Noun,
        Acc
    ));
    assert!(
        a.analyze("annemlerim").is_empty(),
        "FamilyMember must block P1sg suffix: {:?}",
        a.analyze("annemlerim")
    );
    assert!(has_root_pos(&a.analyze("annenler"), "annenler", Pos::Noun));
    assert!(has_morpheme(
        &a.analyze("anneannenlerceğizlikdeki"),
        "anneannenler",
        Pos::Noun,
        Rel
    ));

    // NounConsInsert_n (Boğaziçi'nde, Boğaziçi'ne)
    assert!(has_morpheme(
        &a.analyze("Boğaziçi'nde"),
        "boğaziçi",
        Pos::ProperNoun,
        Loc
    ));
    assert!(has_morpheme(
        &a.analyze("Boğaziçi'ne"),
        "boğaziçi",
        Pos::ProperNoun,
        Dat
    ));

    // Optional LastVowelDrop (all 6 Ref: pairs in non-tdk.dict)
    for &(undropped, dropped, root) in &[
        ("atıfı", "atfı", "atıf"),
        ("avucu", "avcu", "avuç"),
        ("mühürü", "mührü", "mühür"),
        ("omuzu", "omzu", "omuz"),
        ("zehiri", "zehri", "zehir"),
        ("fuhuşu", "fuhşu", "fuhuş"),
    ] {
        assert!(
            has_root_pos(&a.analyze(undropped), root, Pos::Noun),
            "optional LastVowelDrop undropped `{undropped}` must parse as `{root}`"
        );
        assert!(
            has_root_pos(&a.analyze(dropped), root, Pos::Noun),
            "optional LastVowelDrop dropped `{dropped}` must parse as `{root}`"
        );
    }

    // NoQuote in attach(..., Auto): Arap / Atatürkçü omit apostrophe
    let arap_dat = a.attach(
        "Arap",
        &SuffixSpec::from_morphemes(&[Dat]).with_apostrophe(ApostrophePolicy::Auto),
    );
    assert_eq!(arap_dat, "Arapa");
    let ataturkcu_loc = a.attach(
        "Atatürkçü",
        &SuffixSpec::from_morphemes(&[Loc]).with_apostrophe(ApostrophePolicy::Auto),
    );
    assert_eq!(ataturkcu_loc, "Atatürkçüde");
}

#[test]
fn vulgar_suppression_strict_vs_flexible_and_suggest() {
    let a = analyzer();
    let lex = kokek_core::CompiledLexicon::embedded();

    let is_vulgar_only_word = |w: &str| -> bool {
        let parses = a.analyze(w);
        if parses.is_empty() {
            return false;
        }
        parses.iter().all(|analysis| {
            let mut vulgar = false;
            lex.for_each_canonical_root(&analysis.root, |kok, _| {
                if kok.tur == analysis.pos && kok.ext_flags.contains(ExtRootFlags::VULGAR) {
                    vulgar = true;
                }
            });
            vulgar
        })
    };

    // 1. Strict analyze() preserves exact vulgar dictionary entries.
    assert!(has_root_pos(&a.analyze("orospu"), "orospu", Pos::Noun));
    assert!(has_root_pos(&a.analyze("sik"), "sik", Pos::Noun));
    assert!(has_root_pos(&a.analyze("sik"), "sik", Pos::Verb));
    assert!(has_root_pos(&a.analyze("puşt"), "puşt", Pos::Noun));
    assert!(has_root_pos(&a.analyze("göt"), "göt", Pos::Noun));

    // 2. Flexible / restore_diacritics suppresses vulgar when clean twins exist,
    //    blocks non-identity rewrites to ExtRootFlags::VULGAR roots (`pust` -> never `puşt`,
    //    `got` -> never `göt`, `surtuk` -> never `sürtük`),
    //    and never crashes on exact vulgar words without a clean twin.
    let flex = a.with_mode(AnalysisMode::Flexible);
    let restored_sik = flex.restore_diacritics("sik");
    assert!(
        restored_sik == "sık" || restored_sik == "şık",
        "restore_diacritics(\"sik\") must prefer clean twin (sık/şık), got `{restored_sik}`"
    );
    let restored_sent1 = flex.restore_diacritics("Onu cok sik goruyorum.");
    assert!(
        restored_sent1.contains("sık"),
        "expected sık in `{restored_sent1}`"
    );
    let restored_sent2 = flex.restore_diacritics("Bu cok sik bir kiyafet.");
    assert!(
        restored_sent2.contains("şık") || restored_sent2.contains("sık"),
        "expected clean twin in `{restored_sent2}`"
    );
    assert_eq!(flex.restore_diacritics("sokuk"), "sökük");
    assert_ne!(flex.restore_diacritics("pust"), "puşt");
    assert_ne!(flex.restore_diacritics("got"), "göt");
    assert_ne!(flex.restore_diacritics("surtuk"), "sürtük");
    assert!(
        !has_root_pos(
            &a.analyze_with_mode("pust", AnalysisMode::Flexible),
            "puşt",
            Pos::Noun
        ),
        "Flexible analyze(\"pust\") must not synthesize non-identity vulgar root `puşt`"
    );
    // Exact vulgar word with no clean twin must not panic or corrupt into another vulgar word.
    assert_eq!(flex.restore_diacritics("orospu"), "orospu");
    assert_eq!(flex.restore_diacritics("puşt"), "puşt");
    assert_eq!(flex.restore_diacritics("göt"), "göt");

    // 3. suggest() never synthesizes ExtRootFlags::VULGAR roots from non-identity inputs.
    let sokuk_sug = a.suggest("sokuk", 5);
    assert!(
        sokuk_sug.iter().any(|s| s.word == "sökük"),
        "suggest(\"sokuk\", 5) must include sökük: {sokuk_sug:?}"
    );
    for s in &sokuk_sug {
        assert!(
            !is_vulgar_only_word(&s.word),
            "suggest(\"sokuk\") emitted vulgar candidate: {s:?}"
        );
    }

    for probe in &["orosp", "sikm", "pust", "got", "surtuk", "amk", "sik"] {
        let sugs = a.suggest(probe, 5);
        for s in &sugs {
            if s.word != *probe {
                assert!(
                    !is_vulgar_only_word(&s.word),
                    "suggest({probe:?}) synthesized vulgar non-identity candidate: {s:?}"
                );
            }
        }
    }
    assert_eq!(
        a.suggest("orospu", 5).first().map(|s| s.word.as_str()),
        Some("orospu")
    );
    let sik_sug = a.suggest("sik", 5);
    assert!(
        sik_sug.iter().any(|s| s.word == "sık" || s.word == "şık"),
        "suggest(\"sik\", 5) should prefer clean twins sık/şık: {sik_sug:?}"
    );
}
