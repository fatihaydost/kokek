//! Integration tests for Task 5 (`kokek-norm`):
//! Semi-Markov `SpanNormalizer`, LM + context-ranked `SpellChecker`, public `Normalizer` facade,
//! Review Focus #1/#2/#3/#5 invariants, and `kokek_norm::tr` Turkish compatibility aliases.

use std::sync::Arc;

use kokek_compiler::kkn1::{BigramInput, Kkn1BuildInput, UnigramInput, build_kkn1_bytes};
use kokek_core::Analyzer;
use kokek_norm::kkn1::{
    CHAR_SCHEMA_HASH, CHAR_TRANSITION_COUNT, CasingRole, DEASC_SCHEMA_HASH, NORM_SCHEMA_HASH,
    NormalizationModel,
};
use kokek_norm::tr::{
    AralikDuzenlemesi, AralikIslemi, Normallestirici, NormallestiriciTrExt, NormallestirilmisCumle,
    NormallestirmeAyarlari, NormallestirmeModeli, SapkaPolitikasi, TurkcelestirmeAyarlari,
    YazimOnerisi,
};
use kokek_norm::{
    CircumflexPolicy, DeasciifyOptions, NormalizeOptions, NormalizedSentence, Normalizer, SpanEdit,
    SpanOp, SpellSuggestion,
};

fn base_kkn1_input() -> Kkn1BuildInput {
    Kkn1BuildInput {
        flags: 0,
        char_schema_hash: CHAR_SCHEMA_HASH,
        deasc_schema_hash: DEASC_SCHEMA_HASH,
        norm_schema_hash: NORM_SCHEMA_HASH,
        uni_logp_min: -12.0,
        uni_logp_max: 0.0,
        bi_missing_penalty: -1.5,
        unigrams: Vec::new(),
        bigrams: Vec::new(),
        char_transitions: [0.0; CHAR_TRANSITION_COUNT],
        char_weights: Vec::new(),
        foreign_keep: Vec::new(),
        brands: Vec::new(),
        deasc_dense: Vec::new(),
        deasc_sparse: Vec::new(),
        consonant_skeletons: Vec::new(),
        splits: Vec::new(),
        merges: Vec::new(),
        norm_dense: Vec::new(),
        norm_sparse: Vec::new(),
    }
}

fn compile_model(input: &Kkn1BuildInput) -> Arc<NormalizationModel> {
    let bytes = match build_kkn1_bytes(input) {
        Ok(b) => b,
        Err(err) => panic!("build_kkn1_bytes failed: {err}"),
    };
    match NormalizationModel::from_vec(bytes) {
        Ok(m) => Arc::new(m),
        Err(err) => panic!("NormalizationModel::from_vec failed: {err}"),
    }
}

fn uni(word: &str, logp: f32, lower: u8, title: u8, upper: u8, flags: u16) -> UnigramInput {
    UnigramInput {
        word: word.to_owned(),
        logp,
        casing_role: CasingRole::new(lower, title, upper, flags).raw(),
    }
}

fn bi(prev: &str, curr: &str, lift: f32) -> BigramInput {
    BigramInput {
        prev: prev.to_owned(),
        curr: curr.to_owned(),
        lift,
    }
}

fn rich_test_model() -> Arc<NormalizationModel> {
    let mut input = base_kkn1_input();
    input.unigrams = vec![
        uni("iyi", -2.8, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("akşamlar", -4.1, 13, 2, 0, 0),
        uni("ismail", -5.2, 1, 13, 1, CasingRole::FLAG_APOSTROPHE_PROPER),
        uni(
            "ümraniye",
            -5.5,
            1,
            13,
            1,
            CasingRole::FLAG_APOSTROPHE_PROPER,
        ),
        uni("ankara", -4.0, 1, 13, 1, CasingRole::FLAG_APOSTROPHE_PROPER),
        uni("türkçe", -4.3, 2, 13, 1, 0),
        uni("ingilizce", -4.6, 2, 13, 1, 0),
        uni(
            "almanya",
            -4.5,
            1,
            13,
            1,
            CasingRole::FLAG_APOSTROPHE_PROPER,
        ),
        uni("evde", -4.2, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("ev", -3.4, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("de", -1.9, 15, 0, 0, CasingRole::FLAG_STOPWORD),
        uni("kaldım", -4.4, 14, 1, 0, 0),
        uni("tabii", -4.0, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("ki", -2.2, 15, 0, 0, CasingRole::FLAG_STOPWORD),
        uni("kaşır", -6.2, 14, 1, 0, 0),
        uni("mısın", -3.8, 14, 1, 0, 0),
        uni("geliyor", -3.6, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("musun", -4.0, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("var", -2.5, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("mı", -2.3, 15, 0, 0, CasingRole::FLAG_STOPWORD),
        uni("her", -2.4, 14, 1, 0, CasingRole::FLAG_STOPWORD),
        uni("bir", -1.5, 14, 1, 0, CasingRole::FLAG_STOPWORD),
        uni("şey", -2.6, 14, 1, 0, 0),
        uni("yardım", -4.1, 14, 1, 0, 0),
        uni("sever", -4.6, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("yardımsever", -5.0, 14, 1, 0, 0),
        uni("karşımda", -5.0, 14, 1, 0, 0),
        uni("karışımda", -9.2, 14, 1, 0, 0),
        uni("biraz", -3.5, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("kitap", -3.4, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("katip", -8.8, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("hitap", -7.2, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("çok", -2.2, 14, 1, 0, CasingRole::FLAG_STOPWORD),
        uni("geliyorum", -4.5, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("kâr", -4.8, 14, 1, 0, 0),
        uni("kar", -4.6, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("etti", -3.5, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("yağdı", -4.9, 14, 1, 0, 0),
        uni("barbie", -5.8, 6, 7, 1, CasingRole::FLAG_FOREIGN_KEEP),
        uni("okudum", -4.3, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("resmi", -4.1, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("ettim", -3.7, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("halbuki", -4.9, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
    ];
    input.bigrams = vec![
        bi("iyi", "akşamlar", 3.2),
        bi("tabii", "ki", 3.3),
        bi("evde", "kaldım", 2.8),
        bi("kaşır", "mısın", 2.4),
        bi("geliyor", "musun", 2.9),
        bi("var", "mı", 3.1),
        bi("her", "şey", 2.8),
        bi("bir", "şey", 2.7),
        bi("kitap", "okudum", 3.1),
        bi("hitap", "ettim", 3.5),
        bi("çok", "kâr", 3.2),
        bi("kâr", "etti", 3.4),
        bi("kar", "yağdı", 3.2),
    ];
    input.foreign_keep = vec!["barbie".to_owned(), "download".to_owned()];
    input.brands = vec![
        ("openai".to_owned(), "OpenAI".to_owned()),
        ("tbmm".to_owned(), "TBMM".to_owned()),
        ("github".to_owned(), "GitHub".to_owned()),
    ];
    input.consonant_skeletons = vec![
        (
            "krsmd".to_owned(),
            vec!["karşımda".to_owned(), "karışımda".to_owned()],
        ),
        ("brz".to_owned(), vec!["biraz".to_owned()]),
    ];
    input.splits = vec![
        ("tabiki".to_owned(), "tabii ki".to_owned()),
        ("herşey".to_owned(), "her şey".to_owned()),
        ("birşey".to_owned(), "bir şey".to_owned()),
        // Identity S6 entry (like Task 2 bootstrap fixture) must NEVER emit SpanOp::Split.
        ("halbuki".to_owned(), "halbuki".to_owned()),
    ];
    input.merges = vec![(
        "yardım".to_owned(),
        "sever".to_owned(),
        "yardımsever".to_owned(),
    )];
    compile_model(&input)
}

fn manual_splice(input: &str, edits: &[SpanEdit]) -> String {
    let mut out = String::with_capacity(input.len() + 32);
    let mut cursor = 0usize;
    for e in edits {
        assert!(
            input.is_char_boundary(e.source_start),
            "source_start {} not char boundary",
            e.source_start
        );
        assert!(
            input.is_char_boundary(e.source_end),
            "source_end {} not char boundary",
            e.source_end
        );
        assert!(e.source_start < e.source_end, "empty span edit: {e:?}");
        assert!(
            cursor <= e.source_start,
            "edits not strictly ascending/non-overlapping: cursor={cursor}, edit={e:?}"
        );
        assert_eq!(
            &input[e.source_start..e.source_end],
            e.source.as_str(),
            "edit.source disagrees with input byte slice"
        );
        assert_ne!(
            e.source, e.target,
            "identity edit must never be emitted: {e:?}"
        );
        out.push_str(&input[cursor..e.source_start]);
        out.push_str(&e.target);
        cursor = e.source_end;
    }
    out.push_str(&input[cursor..]);
    out
}

#[test]
fn review_focus_1_casing_proper_nouns_brands_and_tdk_no_apostrophe() {
    let analyzer = Analyzer::new();
    let model = rich_test_model();
    let norm = Normalizer::with_model(&analyzer, model);

    // Sentence-initial common word stays lowercase; proper noun gets TitleCase.
    let res = norm.normalize_detailed("iyi aksamlar ismail", NormalizeOptions::default());
    assert_eq!(res.text, "iyi akşamlar İsmail");
    assert_eq!(manual_splice("iyi aksamlar ismail", &res.edits), res.text);
    assert_eq!(res.edits.len(), 2);
    assert_eq!(res.edits[0].op, SpanOp::Deascii);
    assert_eq!(res.edits[1].op, SpanOp::ProperCasing);

    // Proper-noun inflection takes apostrophe when not NoQuote / not derivational.
    let umr = norm.normalize_detailed("umraniyede", NormalizeOptions::default());
    assert_eq!(umr.text, "Ümraniye'de");
    assert_eq!(umr.edits.len(), 1);
    assert_eq!(umr.edits[0].op, SpanOp::Apostrophe);
    assert_eq!(norm.normalize("ankaradan"), "Ankara'dan");

    // TDK No-Apostrophe Rule: language names (-ca/-ce/-ça/-çe) and derivational suffixes (-lı).
    assert_eq!(norm.normalize("turkcede"), "Türkçede");
    assert_eq!(norm.normalize("turkcenin"), "Türkçenin");
    assert_eq!(norm.normalize("ingilizceden"), "İngilizceden");
    assert_eq!(norm.normalize("ankarali"), "Ankaralı");
    assert_eq!(norm.normalize("almanyali"), "Almanyalı");

    // Canonical brands & acronyms via S3, foreign-keep preserved verbatim.
    let brand_res = norm.normalize_detailed("openai ve tbmm", NormalizeOptions::default());
    assert_eq!(brand_res.text, "OpenAI ve TBMM");
    assert_eq!(brand_res.edits[0].op, SpanOp::ProperCasing);
    assert_eq!(brand_res.edits[1].op, SpanOp::ProperCasing);
    assert_eq!(norm.normalize("barbie"), "barbie");

    // Option toggle: disabling restore_casing & restore_apostrophe keeps lowercase.
    let no_case_opts = NormalizeOptions {
        restore_casing: false,
        restore_apostrophe: false,
        ..NormalizeOptions::default()
    };
    assert_eq!(norm.normalize_with("openai", no_case_opts), "openai");

    // Circumflex policies through Normalizer::normalize_with: Preserve, Restore, Strip.
    let restore_opts = NormalizeOptions {
        circumflex: CircumflexPolicy::Restore,
        ..NormalizeOptions::default()
    };
    let strip_opts = NormalizeOptions {
        circumflex: CircumflexPolicy::Strip,
        ..NormalizeOptions::default()
    };
    assert_eq!(norm.normalize("kağıt"), "kağıt");
    assert_eq!(norm.normalize_with("kağıt", restore_opts), "kâğıt");
    assert_eq!(norm.normalize_with("kagit", restore_opts), "kâğıt");
    assert_eq!(norm.normalize_with("kâğıt", strip_opts), "kağıt");
}

#[test]
fn review_focus_2_semi_markov_splits_merges_and_locative_protection() {
    let analyzer = Analyzer::new();
    let model = rich_test_model();
    let norm = Normalizer::with_model(&analyzer, model);

    // 1->2 S6 split.
    let tabiki = norm.normalize_detailed("tabiki", NormalizeOptions::default());
    assert_eq!(tabiki.text, "tabii ki");
    assert_eq!(tabiki.edits.len(), 1);
    assert_eq!(tabiki.edits[0].op, SpanOp::Split);

    // 1->2 productive question-clitic splits.
    let kasir = norm.normalize_detailed("kaşırmısın", NormalizeOptions::default());
    assert_eq!(kasir.text, "kaşır mısın");
    assert_eq!(kasir.edits.len(), 1);
    assert_eq!(kasir.edits[0].op, SpanOp::Split);
    assert_eq!(norm.normalize("geliyormusun"), "geliyor musun");
    assert_eq!(norm.normalize("varmı"), "var mı");

    // 1->2 colloquial split via informal_rewrites / S6.
    assert_eq!(norm.normalize("herşey"), "her şey");
    assert_eq!(norm.normalize("birşey"), "bir şey");

    // 2->1 merge.
    let merge = norm.normalize_detailed("yardım sever", NormalizeOptions::default());
    assert_eq!(merge.text, "yardımsever");
    assert_eq!(merge.edits.len(), 1);
    assert_eq!(merge.edits[0].op, SpanOp::Merge);

    // Valid locative MUST NOT be split (`edits.is_empty()`).
    let loc = norm.normalize_detailed("evde kaldım", NormalizeOptions::default());
    assert_eq!(loc.text, "evde kaldım");
    assert!(
        loc.edits.is_empty(),
        "valid locative must emit zero edits, got: {:?}",
        loc.edits
    );

    // Identity S6 entry MUST NOT emit spurious SpanOp::Split.
    let id_s6 = norm.normalize_detailed("halbuki", NormalizeOptions::default());
    assert_eq!(id_s6.text, "halbuki");
    assert!(id_s6.edits.is_empty());

    // Multi-word merges MUST NOT cross protected spans, punctuation, or newlines.
    assert_eq!(norm.normalize("yardım :D sever"), "yardım :D sever");
    assert_eq!(norm.normalize("yardım, sever"), "yardım, sever");
    assert_eq!(norm.normalize("yardım\nsever"), "yardım\nsever");
}

#[test]
fn review_focus_3_consonant_skeleton_informal_and_typo_recovery() {
    let analyzer = Analyzer::new();
    let model = rich_test_model();
    let norm = Normalizer::with_model(&analyzer, model);

    // S5 vowel-drop consonant skeletons.
    let krsmd = norm.normalize_detailed("karşmda", NormalizeOptions::default());
    assert_eq!(krsmd.text, "karşımda");
    assert_eq!(krsmd.edits.len(), 1);
    assert_eq!(krsmd.edits[0].op, SpanOp::Shorthand);

    let brz = norm.normalize_detailed("braz", NormalizeOptions::default());
    assert_eq!(brz.text, "biraz");
    assert_eq!(brz.edits.len(), 1);
    assert_eq!(brz.edits[0].op, SpanOp::Shorthand);

    // Informal elongation & spoken verb contraction.
    let elong = norm.normalize_detailed("çooook", NormalizeOptions::default());
    assert_eq!(elong.text, "çok");
    assert_eq!(elong.edits[0].op, SpanOp::Elongation);

    let verb = norm.normalize_detailed("geliyom", NormalizeOptions::default());
    assert_eq!(verb.text, "geliyorum");
    assert_eq!(verb.edits[0].op, SpanOp::InformalVerb);

    // OOV typo correction.
    let typo = norm.normalize_detailed("ktiap okudum", NormalizeOptions::default());
    assert_eq!(typo.text, "kitap okudum");
    assert_eq!(typo.edits.len(), 1);
    assert_eq!(typo.edits[0].op, SpanOp::Typo);

    // Always-on vulgar suppression.
    assert_ne!(norm.normalize("got"), "göt");
}

#[test]
fn review_focus_5_splice_equivalence_invariant_multibyte_mixed_ops() {
    let analyzer = Analyzer::new();
    let model = rich_test_model();
    let norm = Normalizer::with_model(&analyzer, model);

    let samples = [
        "iyi aksamlar ismail  :D\ntabiki umraniyede yardım sever karşmda #turkce https://a.tr/iyi",
        "turkcede openai ve tbmm braz kaşırmısın ;p @user",
        "evde kaldım!  çooook geliyom  ktiap",
        "   \t\n  ",
        "",
    ];

    for input in samples {
        let res: NormalizedSentence = norm.normalize_detailed(input, NormalizeOptions::default());
        let spliced = manual_splice(input, &res.edits);
        assert_eq!(
            spliced, res.text,
            "splice-equivalence violated for input: {input:?}\nedits: {:?}",
            res.edits
        );
        assert_eq!(
            res.edits.is_empty(),
            res.text == input,
            "edits.is_empty() must hold iff text is unchanged for input: {input:?}"
        );
    }

    // Explicitly verify multi-op sentence produced all expected rewrites + preserved exact whitespace/protected spans.
    let complex =
        "iyi aksamlar ismail  :D\ntabiki umraniyede yardım sever karşmda #turkce https://a.tr/iyi";
    let res = norm.normalize_detailed(complex, NormalizeOptions::default());
    assert_eq!(
        res.text,
        "iyi akşamlar İsmail  :D\ntabii ki Ümraniye'de yardımsever karşımda #turkce https://a.tr/iyi"
    );
    let ops: Vec<SpanOp> = res.edits.iter().map(|e| e.op).collect();
    assert!(ops.contains(&SpanOp::Deascii), "missing Deascii in {ops:?}");
    assert!(
        ops.contains(&SpanOp::ProperCasing),
        "missing ProperCasing in {ops:?}"
    );
    assert!(ops.contains(&SpanOp::Split), "missing Split in {ops:?}");
    assert!(
        ops.contains(&SpanOp::Apostrophe),
        "missing Apostrophe in {ops:?}"
    );
    assert!(ops.contains(&SpanOp::Merge), "missing Merge in {ops:?}");
    assert!(
        ops.contains(&SpanOp::Shorthand),
        "missing Shorthand in {ops:?}"
    );
}

#[test]
fn spellchecker_check_suggest_context_ranking_and_vulgar_filter() {
    let analyzer = Analyzer::new();
    let model = rich_test_model();
    let norm = Normalizer::with_model(&analyzer, model);

    // check_spelling
    assert!(norm.check_spelling("kitap"));
    assert!(norm.check_spelling("Ümraniye'de"));
    assert!(norm.check_spelling("Türkçede"));
    assert!(norm.check_spelling("barbie"));
    assert!(!norm.check_spelling("ktiap"));
    assert!(!norm.check_spelling(""));
    assert!(!norm.check_spelling("   "));

    // Isolated suggest ranks higher-frequency candidate first (kitap >> katip).
    let suggs: Vec<SpellSuggestion> = norm.suggest("ktiap", 5);
    assert!(!suggs.is_empty());
    assert_eq!(suggs[0].word, "kitap");
    assert!(suggs.len() <= 5);
    for pair in suggs.windows(2) {
        assert!(
            pair[0].score >= pair[1].score,
            "suggestions must be sorted by descending score: {suggs:?}"
        );
    }

    // S5 consonant-skeleton suggestion for vowel-drop typo.
    let skel_suggs = norm.suggest("karşmda", 5);
    assert!(
        skel_suggs.first().is_some_and(|s| s.word == "karşımda"),
        "expected 'karşımda' #1 for 'karşmda', got: {skel_suggs:?}"
    );

    // Context-ranked suggest flips ranking when S1 bigram lift strongly supports another candidate.
    // "kitap" has much higher unigram than "hitap", but "hitap ettim" has strong S1 lift (+3.5).
    let ctx_kitap = norm.suggest_in_context(&["kitap", "okudum"], 0, 5);
    assert_eq!(ctx_kitap[0].word, "kitap");

    let ctx_hitap = norm.suggest_in_context(&["litap", "ettim"], 0, 5);
    let ctx_kitap_typo = norm.suggest_in_context(&["litap", "okudum"], 0, 5);
    assert_eq!(
        ctx_kitap_typo.first().map(|s| s.word.as_str()),
        Some("kitap"),
        "expected 'kitap' before 'okudum', got: {ctx_kitap_typo:?}"
    );
    assert_eq!(
        ctx_hitap.first().map(|s| s.word.as_str()),
        Some("hitap"),
        "expected 'hitap' before 'ettim' via S1 right-bigram lift, got: {ctx_hitap:?}"
    );
    // Real-word ASCII homograph (`aksam+lar`) repaired in context via S0 + S1 ("iyi akşamlar").
    assert_eq!(
        norm.suggest_in_context(&["iyi", "aksamlar"], 1, 3)
            .first()
            .map(|s| s.word.as_str()),
        Some("akşamlar")
    );

    // Always-on Vulgar suppression in suggest & suggest_in_context.
    for typo in ["got", "bko", "sık"] {
        let out = norm.suggest(typo, 10);
        for s in &out {
            if s.word != typo {
                assert!(
                    !matches!(s.word.as_str(), "göt" | "bok" | "sik"),
                    "vulgar suggestion {:?} leaked for {:?}",
                    s.word,
                    typo
                );
            }
        }
    }
}

#[test]
fn turkish_aliases_match_english_api() {
    fn assert_clone_send_sync<T: Clone + Send + Sync>() {}
    assert_clone_send_sync::<Normalizer<'_>>();

    let analyzer = Analyzer::new();
    let model = rich_test_model();
    let en = Normalizer::with_model(&analyzer, Arc::clone(&model));
    let tr_norm: Normallestirici<'_> = Normallestirici::with_model(&analyzer, model);
    let _model_ref: &NormallestirmeModeli = tr_norm.model();

    let deasc_opts = DeasciifyOptions {
        circumflex: CircumflexPolicy::Preserve,
        ..DeasciifyOptions::default()
    };
    let tr_deasc_opts: TurkcelestirmeAyarlari = TurkcelestirmeAyarlari {
        circumflex: SapkaPolitikasi::Preserve,
        ..TurkcelestirmeAyarlari::default()
    };
    assert_eq!(
        en.deasciify_with("iyi aksamlar", deasc_opts),
        tr_norm.turkcelestir_ayarli("iyi aksamlar", tr_deasc_opts)
    );
    assert_eq!(
        en.deasciify("iyi aksamlar"),
        tr_norm.turkcelestir("iyi aksamlar")
    );

    let norm_opts = NormalizeOptions::default();
    let tr_norm_opts: NormallestirmeAyarlari = NormallestirmeAyarlari::default();
    let en_det = en.normalize_detailed("tabiki evde kaldım", norm_opts);
    let tr_det: NormallestirilmisCumle =
        tr_norm.normallestir_detayli("tabiki evde kaldım", tr_norm_opts);
    assert_eq!(en_det, tr_det);
    let first_edit: &AralikDuzenlemesi = &tr_det.edits[0];
    let first_op: AralikIslemi = first_edit.op;
    assert_eq!(first_op, SpanOp::Split);
    assert_eq!(
        en.normalize("tabiki evde kaldım"),
        tr_norm.normallestir("tabiki evde kaldım")
    );
    assert_eq!(
        en.normalize_with("tabiki", norm_opts),
        tr_norm.normallestir_ayarli("tabiki", tr_norm_opts)
    );

    assert_eq!(en.check_spelling("kitap"), tr_norm.yazim_dogru_mu("kitap"));
    let en_suggs = en.suggest("ktiap", 3);
    let tr_suggs: Vec<YazimOnerisi> = tr_norm.oner("ktiap", 3);
    assert_eq!(en_suggs, tr_suggs);
    assert_eq!(
        en.suggest_in_context(&["ktiap", "okudum"], 0, 3),
        tr_norm.baglamda_oner(&["ktiap", "okudum"], 0, 3)
    );
}

#[cfg(feature = "embedded-model")]
#[test]
fn embedded_normalizer_attaches_and_normalizes_cleanly() {
    let analyzer = Analyzer::new();
    let norm = Normalizer::new(&analyzer);
    let tr_norm = Normallestirici::new(&analyzer);

    assert_eq!(norm.deasciify("iyi aksamlar"), "iyi akşamlar");
    assert_eq!(norm.normalize("tabiki evde kaldım"), "tabii ki evde kaldım");
    assert_eq!(norm.normalize("halbuki"), "halbuki");
    assert!(
        norm.normalize_detailed("halbuki", NormalizeOptions::default())
            .edits
            .is_empty(),
        "bootstrap S6 identity entry 'halbuki' must emit zero edits"
    );
    assert_eq!(
        tr_norm.normallestir("yardım sever"),
        norm.normalize("yardım sever")
    );
    assert_eq!(norm.normalize("yardım sever"), "yardımsever");
    assert_eq!(norm.normalize("yardım sever openai"), "yardımsever OpenAI");
    assert_eq!(
        norm.normalize("karşmda braz kaşırmısın"),
        "karşımda biraz kaşır mısın"
    );
    assert!(norm.check_spelling("kitap"));
    assert_eq!(
        norm.suggest("ktiap", 3).first().map(|s| s.word.as_str()),
        Some("kitap")
    );
    assert_eq!(
        norm.suggest("gunaydin", 3).first().map(|s| s.word.as_str()),
        Some("günaydın")
    );
}

#[cfg(feature = "train-hooks")]
#[test]
fn train_hooks_s7_feature_extractors_and_bootstrap_guard_zero_skew() {
    use kokek_norm::kkn1::FLAG_BOOTSTRAP;
    use kokek_norm::span_norm::{
        NORM_DENSE_DIM, build_sentence_lattice, consonant_skeleton, extract_norm_dense_features,
        extract_norm_sparse_features,
    };

    assert_eq!(consonant_skeleton("karşmda"), "krsmd");
    assert_eq!(consonant_skeleton("karşımda"), "krsmd");
    assert_eq!(consonant_skeleton("braz"), "brz");
    assert_eq!(consonant_skeleton("İstanbul"), "istnbl");

    let analyzer = Analyzer::new();
    let opts = NormalizeOptions::default();

    // Base model with both "ev de" (positive S1 lift) and "evde" valid.
    let mut base_in = base_kkn1_input();
    base_in.unigrams = vec![
        uni("evde", -4.0, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("ev", -3.8, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("de", -2.0, 15, 0, 0, CasingRole::FLAG_STOPWORD),
        uni("güzel", -3.5, 14, 1, 0, 0),
    ];
    base_in.bigrams = vec![bi("ev", "de", 1.8), bi("de", "güzel", 2.0)];
    let base_model = compile_model(&base_in);

    // Without trained S7 weights, valid locative "evde" stays intact.
    let norm_base = Normalizer::with_model(&analyzer, Arc::clone(&base_model));
    assert_eq!(norm_base.normalize("evde güzel"), "evde güzel");

    // Extract exact lattice + S7 sparse features for the split arc "ev de" at next1="güzel".
    let lattice = build_sentence_lattice(&analyzer, &base_model, &["evde", "güzel"], &opts);
    assert_eq!(lattice.len(), 2);
    let Some(split_arc) = lattice[0].iter().find(|a| a.target == "ev de") else {
        panic!("competing split arc 'ev de' must exist when S1('ev','de') > 0");
    };
    let dense_vec = extract_norm_dense_features(&base_model, "", "", "güzel", split_arc, true);
    assert_eq!(dense_vec.len(), NORM_DENSE_DIM);
    assert!(
        dense_vec[20] > 0.0,
        "split_valid_src_penalty must be active"
    );

    let mut sparse_hashes = Vec::new();
    extract_norm_sparse_features("", "", "güzel", split_arc, &mut sparse_hashes);
    assert!(!sparse_hashes.is_empty());

    // Build a trained (non-bootstrap) model with NORM_DENSE_DIM weights + sparse boost on split_arc.
    let mut trained_in = base_in.clone();
    trained_in.flags = 0;
    trained_in.norm_dense = vec![0.0; NORM_DENSE_DIM];
    let mut unique_hashes = sparse_hashes.clone();
    unique_hashes.sort_unstable();
    unique_hashes.dedup();
    trained_in.norm_sparse = unique_hashes.iter().map(|&h| (h, 4.0f32)).collect();
    let trained_model = compile_model(&trained_in);

    let norm_trained = Normalizer::with_model(&analyzer, trained_model);
    assert_eq!(
        norm_trained.normalize("evde güzel"),
        "ev de güzel",
        "trained non-bootstrap S7 sparse/dense weights must drive Semi-Markov decoding with zero skew"
    );

    // Setting FLAG_BOOTSTRAP on the exact same weights must cleanly bypass S7 and fall back to defaults.
    let mut boot_in = trained_in.clone();
    boot_in.flags = FLAG_BOOTSTRAP;
    let boot_model = compile_model(&boot_in);
    let norm_boot = Normalizer::with_model(&analyzer, boot_model);
    assert_eq!(
        norm_boot.normalize("evde güzel"),
        "evde güzel",
        "FLAG_BOOTSTRAP must ignore synthetic S7 weights and use calibrated defaults"
    );

    // Fix Round 1 / Critical #1: Non-bootstrap model (`flags == 0`) with empty or mismatched
    // `norm_dense` length MUST ignore `norm_sparse` and fall back to `DEFAULT_NORM_DENSE`.
    let mut empty_dense_in = trained_in.clone();
    empty_dense_in.norm_dense = Vec::new();
    let empty_dense_model = compile_model(&empty_dense_in);
    let norm_empty_dense = Normalizer::with_model(&analyzer, empty_dense_model);
    assert_eq!(
        norm_empty_dense.normalize("evde güzel"),
        "evde güzel",
        "non-bootstrap model with empty norm_dense must NOT activate S7 sparse weights"
    );

    let mut bad_dim_in = trained_in;
    bad_dim_in.norm_dense = vec![0.0; NORM_DENSE_DIM + 4];
    let bad_dim_model = compile_model(&bad_dim_in);
    let norm_bad_dim = Normalizer::with_model(&analyzer, bad_dim_model);
    assert_eq!(
        norm_bad_dim.normalize("evde güzel"),
        "evde güzel",
        "non-bootstrap model with mismatched norm_dense.len() must NOT activate S7 sparse weights"
    );
}

#[test]
fn fix_round_1_all_caps_turkish_dotted_i_ki_clitic_split() {
    let analyzer = Analyzer::new();
    let model = rich_test_model();
    let norm = Normalizer::with_model(&analyzer, model);

    // Fix Round 1 / Critical #2: UTF-8 2-byte Turkish `'İ'` (`"Kİ"` = 3 bytes) must split by char
    // index rather than subtracting 2 bytes (which previously corrupted `"GELDİKİ"` -> `"GELDİK İ"`).
    let demekki = norm.normalize_detailed("DEMEKKİ", NormalizeOptions::default());
    assert_eq!(demekki.text, "DEMEK Kİ");
    assert_eq!(manual_splice("DEMEKKİ", &demekki.edits), demekki.text);
    assert_eq!(demekki.edits.len(), 1);
    assert_eq!(demekki.edits[0].op, SpanOp::Split);

    let geldiki = norm.normalize_detailed("GELDİKİ", NormalizeOptions::default());
    assert_eq!(geldiki.text, "GELDİ Kİ");
    assert_eq!(manual_splice("GELDİKİ", &geldiki.edits), geldiki.text);
    assert_eq!(geldiki.edits.len(), 1);
    assert_eq!(geldiki.edits[0].op, SpanOp::Split);

    let combined = "DEMEKKİ GELDİKİ";
    let both = norm.normalize_detailed(combined, NormalizeOptions::default());
    assert_eq!(both.text, "DEMEK Kİ GELDİ Kİ");
    assert_eq!(manual_splice(combined, &both.edits), both.text);
}

#[test]
fn fix_round_1_capitalized_proper_homograph_apostrophe_restoration() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    // Overwhelmingly lowercase S0 entries (`lower_bucket > title_bucket + 3`) for Turkish
    // common+proper homographs (Ağrı/ağrı, Aydın/aydın).
    input.unigrams = vec![
        uni("ağrı", -4.2, 14, 2, 0, 0),
        uni("ağrıda", -6.0, 13, 1, 0, 0),
        uni("aydın", -4.0, 14, 2, 0, 0),
        uni("aydında", -5.8, 13, 1, 0, 0),
        uni("hava", -3.8, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("güzel", -3.5, 14, 1, 0, 0),
    ];
    let model = compile_model(&input);
    let norm = Normalizer::with_model(&analyzer, model);

    // Fix Round 1 / Important #4: Explicitly capitalized inflected homographs MUST get apostrophe.
    let agri = norm.normalize_detailed("Ağrıda hava güzel", NormalizeOptions::default());
    assert_eq!(agri.text, "Ağrı'da hava güzel");
    assert_eq!(manual_splice("Ağrıda hava güzel", &agri.edits), agri.text);
    assert_eq!(agri.edits.len(), 1);
    assert_eq!(agri.edits[0].op, SpanOp::Apostrophe);

    let aydin = norm.normalize_detailed("Aydında hava güzel", NormalizeOptions::default());
    assert_eq!(aydin.text, "Aydın'da hava güzel");
    assert_eq!(
        manual_splice("Aydında hava güzel", &aydin.edits),
        aydin.text
    );
    assert_eq!(aydin.edits.len(), 1);
    assert_eq!(aydin.edits[0].op, SpanOp::Apostrophe);

    // Lowercase forms MUST remain common nouns untouched (`edits.is_empty()`).
    let lower_agri = norm.normalize_detailed("ağrıda", NormalizeOptions::default());
    assert_eq!(lower_agri.text, "ağrıda");
    assert!(lower_agri.edits.is_empty());

    let lower_aydin = norm.normalize_detailed("aydında", NormalizeOptions::default());
    assert_eq!(lower_aydin.text, "aydında");
    assert!(lower_aydin.edits.is_empty());
}

#[test]
fn fix_round_1_spellchecker_uncached_single_pass_and_known_words_only() {
    use kokek_core::CacheConfig;

    let Ok(analyzer) = Analyzer::builder().cache(CacheConfig::Disabled).build() else {
        panic!("failed to build uncached Analyzer");
    };
    let model = rich_test_model();
    let norm = Normalizer::with_model(&analyzer, model);

    // S5 skeleton + edit1 + context + vulgar filter all work under single-pass Strict & known_words_only.
    let skel = norm.suggest("karşmda", 5);
    assert_eq!(skel.first().map(|s| s.word.as_str()), Some("karşımda"));

    let edit1 = norm.suggest("ktiap", 5);
    assert_eq!(edit1.first().map(|s| s.word.as_str()), Some("kitap"));

    let ctx = norm.suggest_in_context(&["litap", "ettim"], 0, 5);
    assert_eq!(ctx.first().map(|s| s.word.as_str()), Some("hitap"));

    // Non-Turkish gibberish with ASCII-ambiguous letters must not yield fabricated S2 OOV strings.
    let oov = norm.suggest("xqcgiosuzzz", 5);
    for s in &oov {
        assert!(
            norm.check_spelling(&s.word),
            "spell suggestion must be lexicon/model-verified, got {:?}",
            s
        );
    }

    // Vulgar suppression remains enforced in single-pass loop.
    for typo in ["got", "bko"] {
        for s in norm.suggest(typo, 10) {
            if s.word != typo {
                assert!(!matches!(s.word.as_str(), "göt" | "bok"));
            }
        }
    }
}

#[test]
fn fix_round_2_no_false_apostrophe_on_titlecase_tier1_or_all_caps_homographs() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    input.unigrams = vec![
        uni("kitap", -3.4, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("kitapta", -5.2, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("ocak", -4.4, 13, 2, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("ocakta", -5.6, 13, 2, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("dünya", -3.2, 14, 1, 0, 0),
        uni("dünyada", -4.2, 14, 1, 0, 0),
        uni("pazar", -4.3, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("pazarda", -5.4, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("güneş", -4.1, 14, 1, 0, 0),
        uni("güneşte", -5.9, 14, 1, 0, 0),
        uni("ağrı", -4.2, 14, 2, 0, 0),
        uni("ağrıda", -6.0, 13, 1, 0, 0),
        uni("aydın", -4.0, 14, 2, 0, 0),
        uni("aydında", -5.8, 13, 1, 0, 0),
        uni("güzel", -3.5, 14, 1, 0, 0),
        uni("şeyler", -4.0, 14, 1, 0, 0),
        uni("var", -2.5, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("yemek", -4.0, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("her", -2.4, 14, 1, 0, CasingRole::FLAG_STOPWORD),
        uni("şey", -2.6, 14, 1, 0, 0),
        uni("domates", -5.0, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("yandım", -6.1, 14, 1, 0, 0),
        uni("sızı", -6.2, 14, 1, 0, 0),
        uni("hava", -3.8, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
    ];
    let model = compile_model(&input);
    let norm = Normalizer::with_model(&analyzer, model);

    // Sentence-initial TitleCase Tier-1 common+proper nouns MUST stay untouched (`edits.is_empty()`).
    for sentence in ["Kitapta güzel şeyler var", "Ocakta yemek var"] {
        let res = norm.normalize_detailed(sentence, NormalizeOptions::default());
        assert_eq!(res.text, sentence);
        assert!(
            res.edits.is_empty(),
            "TitleCase Tier-1 common noun must not get false apostrophe in {sentence:?}: {:?}",
            res.edits
        );
    }

    // ALL-CAPS common+proper homographs MUST stay untouched (`edits.is_empty()`).
    for sentence in [
        "DÜNYADA HER ŞEY",
        "PAZARDA DOMATES",
        "GÜNEŞTE YANDIM",
        "AĞRIDA SIZI VAR",
    ] {
        let res = norm.normalize_detailed(sentence, NormalizeOptions::default());
        assert_eq!(res.text, sentence);
        assert!(
            res.edits.is_empty(),
            "ALL-CAPS homograph must not get false apostrophe in {sentence:?}: {:?}",
            res.edits
        );
    }

    // Verified explicitly TitleCase homographs MUST still restore apostrophes.
    assert_eq!(norm.normalize("Ağrıda hava güzel"), "Ağrı'da hava güzel");
    assert_eq!(norm.normalize("Aydında hava güzel"), "Aydın'da hava güzel");
}

#[test]
fn fix_round_2_tier1_proper_nouns_protected_from_da_de_clitic_split() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    // Even if `da`/`de`/`neva` appear in S0 (and even with positive S1("neva","da")),
    // valid Tier-1 proper nouns must NEVER be clitic-split into `"Neva da"` / `"Berlin de"`.
    input.unigrams = vec![
        uni("da", -1.9, 15, 0, 0, CasingRole::FLAG_STOPWORD),
        uni("de", -1.9, 15, 0, 0, CasingRole::FLAG_STOPWORD),
        uni("ki", -2.2, 15, 0, 0, CasingRole::FLAG_STOPWORD),
        uni("mı", -2.3, 15, 0, 0, CasingRole::FLAG_STOPWORD),
        uni("var", -2.5, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("neva", -6.0, 8, 7, 0, CasingRole::FLAG_ASCII_CLEAN),
    ];
    input.bigrams = vec![bi("neva", "da", 1.5), bi("var", "mı", 3.1)];
    let model = compile_model(&input);
    let norm = Normalizer::with_model(&analyzer, model);

    let no_apos_opts = NormalizeOptions {
        restore_apostrophe: false,
        ..NormalizeOptions::default()
    };

    // Uninflected Tier-1 proper nouns ending in `da`: NEVER split into `"Neva da"` / `"NEVA DA"`.
    for word in ["Nevada", "NEVADA"] {
        let res_def = norm.normalize_detailed(word, NormalizeOptions::default());
        assert_eq!(res_def.text, word);
        assert!(
            res_def.edits.is_empty(),
            "unexpected edit on {word:?}: {:?}",
            res_def.edits
        );

        let res_no_apos = norm.normalize_detailed(word, no_apos_opts);
        assert_eq!(res_no_apos.text, word);
        assert!(res_no_apos.edits.is_empty());
    }

    // Inflected Tier-1 proper nouns ending in `de`: NEVER split into `"Berlin de"` / `"BERLİN DE"`,
    // and under default options MUST restore the apostrophe cleanly (`"Berlin'de"`, `"BERLİN'DE"`).
    for (word, expected_def) in [("Berlinde", "Berlin'de"), ("BERLİNDE", "BERLİN'DE")] {
        let res_def = norm.normalize_detailed(word, NormalizeOptions::default());
        assert_eq!(
            res_def.text, expected_def,
            "Tier-1 proper noun {word:?} must restore apostrophe under default opts"
        );
        assert_eq!(manual_splice(word, &res_def.edits), res_def.text);
        assert_eq!(res_def.edits.len(), 1);
        assert_eq!(res_def.edits[0].op, SpanOp::Apostrophe);

        let res_no_apos = norm.normalize_detailed(word, no_apos_opts);
        assert_eq!(
            res_no_apos.text, word,
            "Tier-1 proper noun {word:?} with restore_apostrophe=false must stay intact"
        );
        assert!(res_no_apos.edits.is_empty());
    }

    // Round 1 fused `ki` and question-clitic splits MUST still work!
    assert_eq!(norm.normalize("DEMEKKİ"), "DEMEK Kİ");
    assert_eq!(norm.normalize("GELDİKİ"), "GELDİ Kİ");
    assert_eq!(norm.normalize("varmı"), "var mı");
}

#[test]
fn fix_round_3_capitalized_pure_tier1_proper_noun_apostrophe_restoration() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    // Realistic S0 containing BOTH stem and inflected forms (with equal and stem-favored logp)
    // plus diacritic-bearing context words (`yaşıyorum`, `kitabı`) so `sent_has_diacritics` is true.
    input.unigrams = vec![
        uni("berlin", -5.2, 1, 13, 1, CasingRole::FLAG_ASCII_CLEAN),
        uni("berlinde", -5.2, 2, 12, 1, CasingRole::FLAG_ASCII_CLEAN),
        uni("ahmet", -4.8, 1, 14, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("ahmetin", -4.8, 2, 12, 1, CasingRole::FLAG_ASCII_CLEAN),
        uni("mehmet", -4.7, 1, 14, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("mehmete", -5.5, 2, 12, 1, CasingRole::FLAG_ASCII_CLEAN),
        uni("ismail", -5.1, 1, 14, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("ismailde", -6.0, 2, 12, 1, CasingRole::FLAG_ASCII_CLEAN),
        uni("zeynep", -4.9, 1, 14, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("zeynepte", -5.8, 2, 12, 1, CasingRole::FLAG_ASCII_CLEAN),
        uni("londra", -5.0, 1, 14, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("londrada", -5.8, 2, 12, 1, CasingRole::FLAG_ASCII_CLEAN),
        uni("paris", -4.9, 1, 14, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("pariste", -5.7, 2, 12, 1, CasingRole::FLAG_ASCII_CLEAN),
        uni("yaşıyorum", -4.9, 14, 1, 0, 0),
        uni("kitabı", -4.6, 14, 1, 0, 0),
    ];
    let model = compile_model(&input);
    let norm = Normalizer::with_model(&analyzer, model);

    // Diacritic-bearing sentences with both stem & inflected form in S0 MUST restore apostrophes.
    for (src, expected) in [
        ("Berlinde", "Berlin'de"),
        ("BERLİNDE", "BERLİN'DE"),
        ("berlinde", "Berlin'de"),
        ("Berlinde yaşıyorum", "Berlin'de yaşıyorum"),
        ("Ahmetin kitabı", "Ahmet'in kitabı"),
        ("Mehmete kitabı verdim", "Mehmet'e kitabı verdim"),
        ("İsmailde kitabı var", "İsmail'de kitabı var"),
        ("Zeynepte kitabı var", "Zeynep'te kitabı var"),
        ("Londrada yaşıyorum", "Londra'da yaşıyorum"),
        ("Pariste yaşıyorum", "Paris'te yaşıyorum"),
    ] {
        let res = norm.normalize_detailed(src, NormalizeOptions::default());
        assert_eq!(res.text, expected, "failed for {src:?}");
        assert_eq!(manual_splice(src, &res.edits), res.text);
        assert!(
            res.edits.iter().any(|e| e.op == SpanOp::Apostrophe),
            "expected SpanOp::Apostrophe on {src:?}, got {:?}",
            res.edits
        );
    }

    // Empty-S0 model with diacritic-bearing context must also restore apostrophes cleanly.
    let empty_model = compile_model(&base_kkn1_input());
    let norm_empty = Normalizer::with_model(&analyzer, empty_model);
    assert_eq!(
        norm_empty.normalize("Berlinde yaşıyorum"),
        "Berlin'de yaşıyorum"
    );
    assert_eq!(norm_empty.normalize("Ahmetin kitabı"), "Ahmet'in kitabı");
    assert_eq!(norm_empty.normalize("BERLİNDE"), "BERLİN'DE");

    // `restore_apostrophe: false` MUST keep capitalized pure Tier-1 proper nouns verbatim.
    let no_apos_opts = NormalizeOptions {
        restore_apostrophe: false,
        ..NormalizeOptions::default()
    };
    for src in [
        "Berlinde",
        "BERLİNDE",
        "Berlinde yaşıyorum",
        "Ahmetin kitabı",
    ] {
        let res = norm.normalize_detailed(src, no_apos_opts);
        assert_eq!(res.text, src, "restore_apostrophe=false altered {src:?}");
        assert!(res.edits.is_empty(), "unexpected edits: {:?}", res.edits);
    }
}

#[test]
fn oov_s0_s0_split_qkey_typos_abbrev_spell_and_mixed_case_i_brands() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    // Deliberately leave `splits` empty to verify the bounded OOV 1->2 S0+S0 splitter works
    // without S6 memorization.
    input.unigrams = vec![
        uni("herhangi", -4.6, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni(
            "bir",
            -2.5,
            14,
            1,
            0,
            CasingRole::FLAG_ASCII_CLEAN | CasingRole::FLAG_STOPWORD,
        ),
        uni("çok", -3.1, 14, 1, 0, 0),
        uni("güzel", -4.1, 14, 1, 0, 0),
        uni("iyi", -3.6, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("akşamlar", -5.0, 14, 1, 0, 0),
        uni("sorun", -4.5, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("kitap", -4.2, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("okudum", -4.8, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("evet", -3.9, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("geldim", -4.6, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("gün", -3.7, 14, 1, 0, 0),
        uni(
            "openai",
            -5.2,
            0,
            15,
            0,
            CasingRole::FLAG_FOREIGN_KEEP | CasingRole::FLAG_ASCII_CLEAN,
        ),
        uni(
            "fastapi",
            -5.6,
            0,
            15,
            0,
            CasingRole::FLAG_FOREIGN_KEEP | CasingRole::FLAG_ASCII_CLEAN,
        ),
        uni("yeni", -3.5, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("model", -4.6, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("tbmm", -4.8, 0, 0, 15, CasingRole::FLAG_ASCII_CLEAN),
        uni("tdk", -5.1, 0, 0, 15, CasingRole::FLAG_ASCII_CLEAN),
    ];
    input.bigrams = vec![
        bi("herhangi", "bir", 2.8),
        bi("çok", "güzel", 3.1),
        bi("iyi", "akşamlar", 3.4),
        bi("kitap", "okudum", 2.6),
        bi("openai", "yeni", 2.2),
        bi("fastapi", "yeni", 2.0),
    ];
    input.brands = vec![
        ("openai".to_string(), "OpenAI".to_string()),
        ("fastapi".to_string(), "FastAPI".to_string()),
    ];
    let model = compile_model(&input);
    let norm = Normalizer::with_model(&analyzer, model);

    // 1. OOV 1->2 S0+S0 splits + splice equivalence (with zero S6 entries!).
    for (src, expected) in [
        ("herhangibir sorun", "herhangi bir sorun"),
        ("çokgüzel bir gün", "çok güzel bir gün"),
        ("cokguzel bir gun", "çok güzel bir gün"),
        ("iyiaksamlar", "iyi akşamlar"),
    ] {
        let res = norm.normalize_detailed(src, NormalizeOptions::default());
        assert_eq!(res.text, expected, "OOV S0+S0 split failed on {src:?}");
        assert_eq!(manual_splice(src, &res.edits), res.text);
        assert!(
            res.edits.iter().any(|e| e.op == SpanOp::Split),
            "expected SpanOp::Split on {src:?}, got {:?}",
            res.edits
        );
    }

    // 2. Turkish Q-keyboard `q/w/x` typos are NOT skipped by `skip_suggest_shape`.
    for (src, expected) in [
        ("kitqp okudum", "kitap okudum"),
        ("güzxl bir gün", "güzel bir gün"),
        ("wvet geldim", "evet geldim"),
    ] {
        let res = norm.normalize_detailed(src, NormalizeOptions::default());
        assert_eq!(res.text, expected, "Q-key q/w/x typo failed on {src:?}");
        assert_eq!(manual_splice(src, &res.edits), res.text);
    }

    // 3. `Pos::Abbreviation` (`TBMM`, `TDK`) is NOT hit by the -2.60 Tier-1 penalty in spellcheck.
    for abbr in ["TBMM", "TDK"] {
        let suggs = norm.suggest(abbr, 5);
        assert_eq!(
            suggs.first().map(|s| s.word.as_str()),
            Some(abbr),
            "expected exact abbreviation {abbr} at Top-1, got {suggs:?}"
        );
        assert!(
            suggs[0].score > 3.0,
            "abbreviation {abbr} should not receive -2.60 penalty, got score {}",
            suggs[0].score
        );
    }

    // 4. Mixed-case `'I'` brand lookup (`OpenAI`, `FastAPI`) preserves canonical spelling and
    //    queries ASCII lowercase `"openai"`/`"fastapi"` in S0/S1 without Turkish `'I' -> 'ı'` skew.
    assert_eq!(norm.normalize("OpenAI yeni model"), "OpenAI yeni model");
    assert_eq!(norm.normalize("FastAPI yeni model"), "FastAPI yeni model");
    assert_eq!(norm.normalize("openai yeni model"), "OpenAI yeni model");
}

#[test]
fn clean_formal_protects_acronyms_spaced_apostrophes_and_oov_harmony_names() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    input.unigrams = vec![
        uni("deyip", -4.2, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("manga", -4.8, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("yerden", -4.4, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("yeni", -3.5, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("karar", -3.9, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("aldı", -3.6, 14, 1, 0, 0),
        uni("büyük", -3.4, 14, 1, 0, 0),
    ];
    // Register consonant skeletons that collide with short ALL-CAPS acronyms (`DYP`, `MNG`).
    input.consonant_skeletons = vec![
        ("dyp".to_string(), vec!["deyip".to_string()]),
        ("mng".to_string(), vec!["manga".to_string()]),
    ];
    let model = compile_model(&input);
    let norm = Normalizer::with_model(&analyzer, model);

    // 1. Short ALL-CAPS acronyms must NOT expand via S5 vowel-drop (`DYP != DEYİP`, `MNG != MANGA`).
    assert_eq!(norm.normalize("DYP yeni karar aldı"), "DYP yeni karar aldı");
    assert_eq!(norm.normalize("MNG yeni karar aldı"), "MNG yeni karar aldı");

    // 2. Detached suffixes after spaced apostrophe (`' ı`, `' lerden`, `' nda`), after numbers
    //    (`1970 lerden`, `1960 lardaki`), `nd-` onset suffixes (`Grubu ndan`), single-char Ottoman
    //    izafet (`Defter - i Aşk`), and short lowercase `Pos::Abbreviation` fragments (`b`, `c`,
    //    `cm`) must NOT be uppercased or rewritten.
    for clean in [
        "Türkbank ' ı aldı",
        "2000 ' lerden beri",
        "1990 ' nda büyük karar",
        "1970 lerden beri",
        "1960 lardaki büyük karar",
        "Oyak Grubu ndan karar",
        "Defter - i Aşk büyük",
        "madde b ve c",
        "5 cm büyük",
    ] {
        let res = norm.normalize_detailed(clean, NormalizeOptions::default());
        assert_eq!(res.text, clean, "clean formal sentence altered: {clean:?}");
        assert!(
            res.edits.is_empty(),
            "unexpected edits on {clean:?}: {:?}",
            res.edits
        );
    }

    // 3. Tight single-quoted ASCII word (`'buyuk'`) STILL deasciifies normally.
    assert_eq!(norm.normalize("'buyuk' karar"), "'büyük' karar");
}

#[test]
fn run3_unprotected_oov_foreign_deasc_sync_acronyms_short_splits_and_sparse_parity() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    // Deliberately leave `Krasic`, `Twitter`, `Barbie` OUT of `foreign_keep` & `brands`!
    input.unigrams = vec![
        uni("yaş", -3.9, 14, 1, 0, 0),
        uni("yas", -6.5, 14, 1, 0, 0),
        uni("akşam", -4.1, 14, 1, 0, 0),
        uni("şimdi", -3.2, 14, 1, 0, CasingRole::FLAG_STOPWORD),
        uni("bölmek", -4.7, 14, 1, 0, 0),
        uni("bol", -4.2, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("geldi", -3.8, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("gün", -3.6, 14, 1, 0, 0),
        uni("çok", -3.0, 14, 1, 0, 0),
        uni("az", -4.0, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("ne", -2.8, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("var", -3.1, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("karar", -3.9, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("aldı", -3.6, 14, 1, 0, 0),
        uni("yeni", -3.5, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("oyun", -4.2, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("ağa", -5.2, 7, 7, 1, 0),
        uni("yüzmek", -4.6, 14, 1, 0, 0),
        uni("yazmak", -3.9, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("yolcuları", -5.1, 14, 1, 0, 0),
        uni("yolcular", -4.0, 14, 1, 0, CasingRole::FLAG_ASCII_CLEAN),
        uni("teşekkür", -4.1, 14, 1, 0, 0),
        uni("vın", -8.8, 2, 1, 12, 0),
        uni("vin", -6.8, 2, 12, 1, CasingRole::FLAG_APOSTROPHE_PROPER),
        uni(
            "krasic",
            -8.2,
            0,
            15,
            0,
            CasingRole::FLAG_APOSTROPHE_PROPER | CasingRole::FLAG_ASCII_CLEAN,
        ),
        uni("openai", -5.0, 0, 15, 0, CasingRole::FLAG_ASCII_CLEAN),
    ];
    input.bigrams = vec![
        bi("ne", "var", 2.9),
        bi("çok", "az", 2.6),
        bi("bu", "akşam", 2.5),
    ];
    input.consonant_skeletons = vec![
        ("yzmk".to_string(), vec!["yazmak".to_string()]),
        ("ylclr".to_string(), vec!["yolcular".to_string()]),
        ("tskr".to_string(), vec!["teşekkür".to_string()]),
    ];
    let model = compile_model(&input);
    let norm = Normalizer::with_model(&analyzer, model.clone());

    // 1. Unprotected OOV foreign words NOT in S3 (`Krasic`, `Twitter'da`, `Barbie`) stay verbatim.
    for clean_foreign in [
        "Krasic yeni oyun aldı",
        "Twitter'da yeni karar aldı",
        "Barbie yeni oyun aldı",
        "Vin yeni karar aldı",
        "AGA yeni karar aldı",
        "ABD'li yeni karar aldı",
        "AB'nin yeni kararı",
    ] {
        assert_eq!(
            norm.normalize(clean_foreign),
            clean_foreign,
            "unprotected OOV foreign/acronym altered: {clean_foreign:?}"
        );
    }

    // 2. Normalizer matches Deasciifier on valid-ASCII homographs & rare-Strict decoys, and S5
    //    never hallucinates vowel substitutions (`yuzmek` -> `yazmak`, `yolculari` -> `yolcular`)
    //    while still recovering genuine geminate vowel drops (`tskr` -> `teşekkür`).
    for phrase in [
        "simdi geldi",
        "aksam geldi",
        "yas gun",
        "bolunsun",
        "yuzmek",
        "yolculari",
    ] {
        assert_eq!(
            norm.normalize(phrase),
            norm.deasciify(phrase),
            "Normalizer lagged Deasciifier on {phrase:?}"
        );
    }
    assert_eq!(norm.normalize("simdi geldi"), "şimdi geldi");
    assert_eq!(norm.normalize("aksam geldi"), "akşam geldi");
    assert_eq!(norm.normalize("bolunsun"), "bölünsün");
    assert_eq!(norm.normalize("yuzmek"), "yüzmek");
    assert_eq!(norm.normalize("yolculari"), "yolcuları");
    assert_eq!(norm.normalize("tskr"), "teşekkür");

    // 3. 4-5 char high-PMI lowercase OOV split (`nevar` -> `ne var`, `cokaz` -> `çok az`)
    //    vs TitleCase formal non-split (low-PMI TitleCase token stays unsplit).
    assert_eq!(norm.normalize("nevar"), "ne var");
    assert_eq!(norm.normalize("cokaz"), "çok az");
    assert_eq!(
        norm.normalize("Geldikarar yeni oyun"),
        "Geldikarar yeni oyun"
    );

    // 4. Mixed-case `'I'` `extract_norm_sparse_features` parity with `decode_segment`.
    #[cfg(feature = "train-hooks")]
    {
        use kokek_norm::span_norm::{
            NORM_DENSE_DIM, build_sentence_lattice, extract_norm_sparse_features,
        };
        let lattice = build_sentence_lattice(
            &analyzer,
            &model,
            &["OpenAI", "yeni"],
            &NormalizeOptions::default(),
        );
        let id_arc = &lattice[0][0];
        let mut feats = Vec::new();
        extract_norm_sparse_features("", "", "yeni", id_arc, &mut feats);
        // Verify NS:op key uses ASCII-lowered `"openai"` (NOT Turkish-lowered `"openaı"`!).
        let mut expected_op = Vec::from(&b"NS:op"[..]);
        expected_op.push(0x1F);
        expected_op.push(0u8);
        expected_op.push(0x1F);
        expected_op.extend_from_slice(b"openai");
        let expected_hash = kokek_norm::kkn1::fnv1a_64(&expected_op);
        assert!(
            feats.contains(&expected_hash),
            "extract_norm_sparse_features must use lm_lower_token(\"OpenAI\") == \"openai\""
        );
        assert_eq!(NORM_DENSE_DIM, 28);
    }
}
