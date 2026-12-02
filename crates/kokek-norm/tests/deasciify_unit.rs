//! Unit and integration tests for Task 3 (`kokek-norm`):
//! protected span masking, circumflex policy realization, OOV char-harmony Viterbi (`S2`),
//! and contextual deasciifier (`S0..S4`).

use kokek_compiler::kkn1::{BigramInput, Kkn1BuildInput, UnigramInput, build_kkn1_bytes};
use kokek_core::{AnalysisMode, Analyzer};
use kokek_norm::char_harmony::{CHAR_SCHEMA_HASH, decode_oov_harmony};
use kokek_norm::circumflex::{CircumflexPolicy, apply_circumflex_policy};
use kokek_norm::deasciify::{
    DEASC_DENSE_DIM, DEASC_SCHEMA_HASH, DeasciifyOptions, deasciify_sentence, deasciify_text,
};
use kokek_norm::kkn1::{
    CHAR_TRANSITION_COUNT, CasingRole, NORM_SCHEMA_HASH, NormalizationModel, fnv1a_64,
};
use kokek_norm::protect::{TokenClass, scan_protected_tokens, splice_tokens};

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

fn compile_model(input: &Kkn1BuildInput) -> NormalizationModel {
    let bytes = match build_kkn1_bytes(input) {
        Ok(b) => b,
        Err(err) => panic!("build_kkn1_bytes failed: {err}"),
    };
    match NormalizationModel::from_vec(bytes) {
        Ok(m) => m,
        Err(err) => panic!("NormalizationModel::from_vec failed: {err}"),
    }
}

fn uni(word: &str, logp: f32, flags: u16) -> UnigramInput {
    UnigramInput {
        word: word.to_owned(),
        logp,
        casing_role: CasingRole::new(14, 2, 0, flags).raw(),
    }
}

fn bi(prev: &str, curr: &str, lift: f32) -> BigramInput {
    BigramInput {
        prev: prev.to_owned(),
        curr: curr.to_owned(),
        lift,
    }
}

#[test]
fn protect_preserves_emoticons_urls_mentions_hashtags_and_whitespace() {
    let text = "iyi aksamlar  :D\nhttps://a.tr/iyi #turkce @ismail ;p <3";
    let tokens = scan_protected_tokens(text);

    let summary: Vec<(&str, TokenClass)> = tokens.iter().map(|t| (t.text, t.class)).collect();
    assert_eq!(
        summary,
        vec![
            ("iyi", TokenClass::Word),
            ("aksamlar", TokenClass::Word),
            (":D", TokenClass::Protected),
            ("https://a.tr/iyi", TokenClass::Protected),
            ("#turkce", TokenClass::Protected),
            ("@ismail", TokenClass::Protected),
            (";p", TokenClass::Protected),
            ("<3", TokenClass::Protected),
        ]
    );
    for tok in &tokens {
        assert_eq!(tok.text, &text[tok.start..tok.end]);
    }

    // Splice replaces only Word spans and ignores any attempt to overwrite a Protected span.
    let spliced = splice_tokens(
        text,
        &tokens,
        &[
            (tokens[1].start, tokens[1].end, "akşamlar"),
            (tokens[2].start, tokens[2].end, "SHOULD_NOT_APPLY"),
        ],
    );
    assert_eq!(
        spliced,
        "iyi akşamlar  :D\nhttps://a.tr/iyi #turkce @ismail ;p <3"
    );

    // End-to-end deasciify_text preserves exact whitespace and all protected spans.
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    input.unigrams = vec![
        uni("iyi", -3.0, CasingRole::FLAG_ASCII_CLEAN),
        uni("akşamlar", -4.2, 0),
    ];
    input.bigrams = vec![bi("iyi", "akşamlar", 3.1)];
    let model = compile_model(&input);

    let out = deasciify_text(&analyzer, &model, text, &DeasciifyOptions::default());
    assert_eq!(
        out,
        "iyi akşamlar  :D\nhttps://a.tr/iyi #turkce @ismail ;p <3"
    );
}

#[test]
fn protect_coalesces_emoticons_without_corrupting_times_or_words() {
    let text = "Saat 12:30 :-) ^_^ ^^ XD xD :P :( :/ :( merhaba:) (:D) foo:D";
    let tokens = scan_protected_tokens(text);
    let summary: Vec<(&str, TokenClass)> = tokens.iter().map(|t| (t.text, t.class)).collect();
    assert_eq!(
        summary,
        vec![
            ("Saat", TokenClass::Word),
            ("12:30", TokenClass::Protected),
            (":-)", TokenClass::Protected),
            ("^_^", TokenClass::Protected),
            ("^^", TokenClass::Protected),
            ("XD", TokenClass::Protected),
            ("xD", TokenClass::Protected),
            (":P", TokenClass::Protected),
            (":(", TokenClass::Protected),
            (":/", TokenClass::Protected),
            (":(", TokenClass::Protected),
            ("merhaba", TokenClass::Word),
            (":)", TokenClass::Protected),
            ("(", TokenClass::Protected),
            (":D", TokenClass::Protected),
            (")", TokenClass::Protected),
            ("foo", TokenClass::Word),
            (":", TokenClass::Protected),
            ("D", TokenClass::Word),
        ]
    );

    // Unsorted replacements, invalid byte spans, and whitespace-only inputs never panic.
    let ws = "  \t\n  ";
    assert_eq!(splice_tokens(ws, &[], &[]), ws);
    let sample = "iyi aksamlar guzel";
    let sample_toks = scan_protected_tokens(sample);
    let spliced = splice_tokens(
        sample,
        &sample_toks,
        &[
            (sample_toks[2].start, sample_toks[2].end, "güzel"),
            (sample_toks[1].start, sample_toks[1].end, "akşamlar"),
            (999, 1005, "oob"),
        ],
    );
    assert_eq!(spliced, "iyi akşamlar güzel");
}

#[test]
fn circumflex_policy_preserve_restore_and_strip() {
    // Direct projection unit assertions.
    assert_eq!(
        apply_circumflex_policy("hâlâ", "hala", "hâlâ", CircumflexPolicy::Preserve),
        "hâlâ"
    );
    assert_eq!(
        apply_circumflex_policy("kagit", "kağıt", "kâğıt", CircumflexPolicy::Preserve),
        "kağıt"
    );
    assert_eq!(
        apply_circumflex_policy("kagit", "kağıt", "kâğıt", CircumflexPolicy::Restore),
        "kâğıt"
    );
    assert_eq!(
        apply_circumflex_policy("KAGIT", "KAĞIT", "kâğıt", CircumflexPolicy::Restore),
        "KÂĞIT"
    );
    assert_eq!(
        apply_circumflex_policy("kagidi", "kağıdı", "kâğıt", CircumflexPolicy::Restore),
        "kâğıdı"
    );
    assert_eq!(
        apply_circumflex_policy("kâğıt", "kâğıt", "kâğıt", CircumflexPolicy::Strip),
        "kağıt"
    );
    assert_eq!(
        apply_circumflex_policy("ASKERÎ", "ASKERÎ", "askerî", CircumflexPolicy::Strip),
        "ASKERİ"
    );

    // Sentence-level contextual disambiguation under Preserve, Restore, Strip.
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    input.unigrams = vec![
        uni("hâlâ", -4.2, 0),
        uni("hala", -5.2, CasingRole::FLAG_ASCII_CLEAN),
        uni("buradayım", -5.0, 0),
        uni("bize", -3.8, CasingRole::FLAG_ASCII_CLEAN),
        uni("geldi", -3.2, CasingRole::FLAG_ASCII_CLEAN),
        uni("gelmedi", -4.1, CasingRole::FLAG_ASCII_CLEAN),
        uni("şirket", -3.8, 0),
        uni("çok", -2.4, 0),
        uni("kâr", -4.8, 0),
        uni("kar", -4.6, CasingRole::FLAG_ASCII_CLEAN),
        uni("etti", -3.5, CasingRole::FLAG_ASCII_CLEAN),
        uni("yağdı", -4.9, 0),
        uni("kağıt", -4.5, 0),
        uni("kâğıt", -5.0, 0),
        uni("aldım", -4.1, 0),
    ];
    input.bigrams = vec![
        bi("hala", "bize", 2.8),
        bi("hâlâ", "gelmedi", 3.4),
        bi("çok", "kâr", 3.2),
        bi("kâr", "etti", 3.4),
        bi("kar", "yağdı", 3.2),
    ];
    let model = compile_model(&input);

    let preserve_opts = DeasciifyOptions {
        circumflex: CircumflexPolicy::Preserve,
        ..DeasciifyOptions::default()
    };
    assert_eq!(
        deasciify_text(&analyzer, &model, "hâlâ buradayim", &preserve_opts),
        "hâlâ buradayım"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "hala bize geldi", &preserve_opts),
        "hala bize geldi"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "hala gelmedi", &preserve_opts),
        "hâlâ gelmedi"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "kâgit aldim", &preserve_opts),
        "kâğıt aldım"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "sirket cok kar etti", &preserve_opts),
        "şirket çok kâr etti"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "kar yagdi", &preserve_opts),
        "kar yağdı"
    );

    let restore_opts = DeasciifyOptions {
        circumflex: CircumflexPolicy::Restore,
        ..DeasciifyOptions::default()
    };
    assert_eq!(
        deasciify_text(&analyzer, &model, "kagit aldim", &restore_opts),
        "kâğıt aldım"
    );

    let strip_opts = DeasciifyOptions {
        circumflex: CircumflexPolicy::Strip,
        ..DeasciifyOptions::default()
    };
    assert_eq!(
        deasciify_text(&analyzer, &model, "kâğıt aldım", &strip_opts),
        "kağıt aldım"
    );
}

#[test]
fn circumflex_uppercase_dotted_i_and_non_ascii_contrastive_stems() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    input.unigrams = vec![
        uni("millî", -4.0, 0),
        uni("milli", -5.2, CasingRole::FLAG_ASCII_CLEAN),
        uni("takım", -3.8, 0),
        uni("motor", -4.2, CasingRole::FLAG_ASCII_CLEAN),
        uni("âşık", -4.4, 0),
        uni("aşık", -5.4, 0),
        uni("ona", -3.0, CasingRole::FLAG_ASCII_CLEAN),
        uni("oldu", -2.9, CasingRole::FLAG_ASCII_CLEAN),
        uni("kemiği", -5.1, 0),
        uni("medenî", -4.5, 0),
    ];
    input.bigrams = vec![
        bi("millî", "takım", 3.4),
        bi("milli", "motor", 3.2),
        bi("âşık", "oldu", 3.4),
        bi("aşık", "kemiği", 3.4),
    ];
    let model = compile_model(&input);

    // Restore: ALL-CAPS dotted-'İ' words (`MİLLİ`, `MEDENİ`) must not be skipped by fast-path.
    let restore_opts = DeasciifyOptions {
        circumflex: CircumflexPolicy::Restore,
        ..DeasciifyOptions::default()
    };
    assert_eq!(
        deasciify_text(&analyzer, &model, "MİLLİ MEDENİ", &restore_opts),
        "MİLLÎ MEDENÎ"
    );

    // Preserve: ALL-CAPS dotted-'İ' contrastive (`MİLLİ`) and non-ASCII contrastive (`aşık`/`AŞIK`).
    let preserve_opts = DeasciifyOptions {
        circumflex: CircumflexPolicy::Preserve,
        ..DeasciifyOptions::default()
    };
    assert_eq!(
        deasciify_text(&analyzer, &model, "MİLLİ TAKIM", &preserve_opts),
        "MİLLÎ TAKIM"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "MİLLİ MOTOR", &preserve_opts),
        "MİLLİ MOTOR"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "ona aşık oldu", &preserve_opts),
        "ona âşık oldu"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "ONA AŞIK OLDU", &preserve_opts),
        "ONA ÂŞIK OLDU"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "aşık kemiği", &preserve_opts),
        "aşık kemiği"
    );
}

#[test]
fn circumflex_strip_removes_circumflex_on_oov_with_ambiguous_ascii() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    // Synthetic S2 weights pushing 's' -> 'ş' in "a_x" context to verify S2 also runs on stripped form.
    input.char_weights = vec![
        (fnv1a_64("CH:lr|ş|ax".as_bytes()), 3.0),
        (fnv1a_64("CH:b0|ş|s".as_bytes()), 2.0),
    ];
    let model = compile_model(&input);

    let strip_oov_opts = DeasciifyOptions {
        circumflex: CircumflexPolicy::Strip,
        known_words_only: false,
        ..DeasciifyOptions::default()
    };
    let out_oov = deasciify_text(&analyzer, &model, "kâsxyz", &strip_oov_opts);
    assert!(
        !out_oov.contains('â'),
        "Strip must never retain circumflex on OOV word with ambiguous ASCII: got {out_oov:?}"
    );
    assert_eq!(out_oov, "kaşxyz");

    let strip_known_opts = DeasciifyOptions {
        circumflex: CircumflexPolicy::Strip,
        known_words_only: true,
        ..DeasciifyOptions::default()
    };
    assert_eq!(
        deasciify_text(&analyzer, &model, "kâsxyz", &strip_known_opts),
        "kasxyz"
    );

    // Even with zero S2 weights and known_words_only == false, Strip still strips 'â'.
    let empty_model = compile_model(&base_kkn1_input());
    assert_eq!(
        deasciify_text(&analyzer, &empty_model, "kâsxyz", &strip_oov_opts),
        "kasxyz"
    );
}

#[test]
fn foreign_keep_and_clean_iv_guard() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    input.foreign_keep = vec!["barbie".to_owned(), "kinder".to_owned()];
    input.brands = vec![("openai".to_owned(), "OpenAI".to_owned())];
    input.unigrams = vec![
        uni(
            "ve",
            -1.4,
            CasingRole::FLAG_STOPWORD | CasingRole::FLAG_ASCII_CLEAN,
        ),
        uni("aldım", -4.0, 0),
        uni("akşam", -3.4, 0),
        uni("akşamlar", -4.2, 0),
        uni("güzel", -3.2, 0),
        uni("python", -5.0, CasingRole::FLAG_FOREIGN_KEEP),
    ];
    let model = compile_model(&input);

    let opts = DeasciifyOptions::default();
    assert_eq!(
        deasciify_text(&analyzer, &model, "Barbie ve Kinder aldim", &opts),
        "Barbie ve Kinder aldım"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "akşamlar güzel", &opts),
        "akşamlar güzel"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "OpenAI ve Python guzel", &opts),
        "OpenAI ve Python güzel"
    );
    // Apostrophe proper-noun deasciification + ALL-CAPS Turkish vs acronym protection.
    assert_eq!(
        deasciify_text(&analyzer, &model, "Istanbul'dan TBMM GOZLUK AKSAM", &opts),
        "İstanbul'dan TBMM GÖZLÜK AKŞAM"
    );
}

#[test]
fn always_on_vulgar_suppression_and_no_hallucination() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    input.unigrams = vec![
        uni("çok", -2.3, 0),
        uni("şık", -4.4, 0),
        uni("sık", -4.1, 0),
        uni("elbise", -4.8, CasingRole::FLAG_ASCII_CLEAN),
    ];
    input.bigrams = vec![
        bi("çok", "şık", 3.1),
        bi("şık", "elbise", 2.5),
        bi("sık", "sık", 3.2),
    ];
    let model = compile_model(&input);
    let opts = DeasciifyOptions::default();

    // "sik" never resolves to a Vulgar-flagged candidate.
    let single = deasciify_sentence(&analyzer, &model, &["sik"], &opts);
    assert_eq!(single.len(), 1);
    let strict_out = analyzer.analyze_with_mode(&single[0], AnalysisMode::Strict);
    assert!(
        !strict_out.is_empty() && strict_out.iter().all(|a| !analyzer.is_vulgar_analysis(a)),
        "expected non-vulgar output for 'sik', got {:?}",
        single[0]
    );

    assert_eq!(
        deasciify_text(&analyzer, &model, "cok sik elbise", &opts),
        "çok şık elbise"
    );
    assert_eq!(
        deasciify_text(&analyzer, &model, "sik sik", &opts),
        "sık sık"
    );

    // Non-identity vulgar targets must never be synthesized ("got" -> never "göt", "cuk" -> never "çük",
    // and even aggressive S2 char-harmony weights cannot synthesize "puşt" from "pust").
    let got_out = deasciify_sentence(&analyzer, &model, &["got"], &opts);
    assert_ne!(got_out[0], "göt");
    let cuk_out = deasciify_sentence(&analyzer, &model, &["cuk"], &opts);
    assert_eq!(cuk_out[0], "cuk");

    let mut s2_vulgar_push = base_kkn1_input();
    s2_vulgar_push.char_weights = vec![
        (fnv1a_64("CH:lr|ş|ut".as_bytes()), 4.0),
        (fnv1a_64("CH:b0|ş|s".as_bytes()), 4.0),
    ];
    let s2_vulgar_model = compile_model(&s2_vulgar_push);
    let pust_out = deasciify_sentence(&analyzer, &s2_vulgar_model, &["pust"], &opts);
    assert_ne!(pust_out[0], "puşt");

    // Exact vulgar input without a clean twin stays verbatim (no hallucinated rewrite).
    for exact_vulgar in ["ibne", "bok", "sikmek", "göt"] {
        let out = deasciify_sentence(&analyzer, &model, &[exact_vulgar], &opts);
        assert_eq!(
            out[0], exact_vulgar,
            "exact vulgar input '{exact_vulgar}' must not be hallucinated into unrelated text"
        );
    }
}

#[test]
fn oov_char_harmony_fallback_recovers_panpisler_and_respects_known_words_only() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    // Synthetic S2 weights favoring 'ş' in "i_l" / "pi_le" / "_ler" context and 'i' before "-ler".
    input.char_weights = vec![
        (fnv1a_64("CH:lr|ş|il".as_bytes()), 2.5),
        (fnv1a_64("CH:tM1|ş|pil".as_bytes()), 2.5),
        (fnv1a_64("CH:tR|ş|ler".as_bytes()), 2.0),
        (fnv1a_64("CH:vB|i|a|e".as_bytes()), 1.5),
        (fnv1a_64("CH:sf3|i|ler".as_bytes()), 1.5),
    ];
    let model = compile_model(&input);

    // Direct S2 decoder check (lowercase and uppercase preservation).
    let oov_cands = decode_oov_harmony(&model, "panpisler", 3);
    assert!(!oov_cands.is_empty());
    assert_eq!(oov_cands[0].0, "panpişler");

    let upper_cands = decode_oov_harmony(&model, "PANPISLER", 3);
    assert!(!upper_cands.is_empty());
    assert_eq!(upper_cands[0].0, "PANPİŞLER");

    // Through deasciifier: recovered when known_words_only == false.
    let opts_oov = DeasciifyOptions {
        known_words_only: false,
        ..DeasciifyOptions::default()
    };
    assert_eq!(
        deasciify_text(&analyzer, &model, "panpisler", &opts_oov),
        "panpişler"
    );

    // Untouched when known_words_only == true.
    let opts_known = DeasciifyOptions {
        known_words_only: true,
        ..DeasciifyOptions::default()
    };
    assert_eq!(
        deasciify_text(&analyzer, &model, "panpisler", &opts_known),
        "panpisler"
    );
}

#[test]
fn fast_path_invariance_preserves_unambiguous_words() {
    assert_eq!(DEASC_DENSE_DIM, 23);
    let analyzer = Analyzer::new();
    let model = compile_model(&base_kkn1_input());
    let opts = DeasciifyOptions::default();

    let out = deasciify_sentence(&analyzer, &model, &["masa", "kalem", "elma"], &opts);
    assert_eq!(out, vec!["masa", "kalem", "elma"]);

    // Direct S2 decoder fast-path on words without ASCII-ambiguous letters.
    assert_eq!(
        decode_oov_harmony(&model, "kalem", 3),
        vec![("kalem".to_owned(), 0.0)]
    );
    assert_eq!(
        decode_oov_harmony(&model, "elma", 3),
        vec![("elma".to_owned(), 0.0)]
    );
}

#[cfg(feature = "train-hooks")]
#[test]
fn train_hooks_feature_extractors_drive_s2_and_s4_with_zero_skew() {
    use kokek_norm::char_harmony::{char_harmony_state, extract_char_features};
    use kokek_norm::deasciify::{
        extract_deasc_dense_features, extract_deasc_sparse_features, generate_deasc_candidates,
    };

    // 1. Verify S2 train-hooks extractor directly trains "panpisler" -> "panpişler".
    let chars: Vec<char> = "panpisler".chars().collect();
    let mut pos5_feats = Vec::new();
    extract_char_features(&chars, 5, 'ş', &mut pos5_feats);
    assert!(!pos5_feats.is_empty());
    assert!(char_harmony_state(0, 'ş') < 8);

    let mut pos4_feats = Vec::new();
    extract_char_features(&chars, 4, 'i', &mut pos4_feats);
    assert!(!pos4_feats.is_empty());

    let mut s2_input = base_kkn1_input();
    for h in pos5_feats.into_iter().chain(pos4_feats) {
        s2_input.char_weights.push((h, 0.5));
    }
    let s2_model = compile_model(&s2_input);
    let decoded = decode_oov_harmony(&s2_model, "panpisler", 2);
    assert_eq!(decoded[0].0, "panpişler");

    // 2. Verify S4 train-hooks dense + sparse extractors match DEASC_DENSE_DIM and drive decoding.
    let analyzer = Analyzer::new();
    let opts = DeasciifyOptions::default();
    let empty_model = compile_model(&base_kkn1_input());
    let cands = generate_deasc_candidates(&analyzer, &empty_model, "kar", &opts);
    let kar_circ = match cands.iter().find(|c| c.surface == "kâr") {
        Some(c) => c,
        None => panic!("expected contrastive candidate 'kâr' for 'kar'"),
    };

    let dense =
        extract_deasc_dense_features(&empty_model, "kar", "", "yüksek", "etti", kar_circ, false);
    assert_eq!(dense.len(), DEASC_DENSE_DIM);

    let mut sparse = Vec::new();
    extract_deasc_sparse_features("kar", "", "yüksek", "etti", kar_circ, &mut sparse);
    assert!(!sparse.is_empty());

    let mut s4_input = base_kkn1_input();
    s4_input.deasc_dense = vec![0.0; DEASC_DENSE_DIM];
    s4_input.deasc_sparse = sparse.into_iter().map(|h| (h, 1.5)).collect();
    let s4_model = compile_model(&s4_input);

    let out = deasciify_sentence(&analyzer, &s4_model, &["yüksek", "kar", "etti"], &opts);
    assert_eq!(out[1], "kâr");
}

#[cfg(feature = "train-hooks")]
#[test]
fn train_hooks_verified_proper_merge_and_char_harmony_helpers() {
    use kokek_norm::char_harmony::{feature_lower_char, first_vowel_position};
    use kokek_norm::deasciify::{extract_deasc_dense_features, generate_deasc_candidates};

    // Important #3: verified ProperNoun (`Güneş`) merging onto common-noun (`güneş`) candidate
    // preserves `verified_proper == true` and sets dense feature 13 (`F_PROPER_MATCH`) to `1.0`.
    let analyzer = Analyzer::new();
    let empty_model = compile_model(&base_kkn1_input());
    let opts = DeasciifyOptions::default();

    let cands = generate_deasc_candidates(&analyzer, &empty_model, "Gunes", &opts);
    let gunes = match cands.iter().find(|c| c.surface == "Güneş") {
        Some(c) => c,
        None => panic!("expected candidate 'Güneş' for 'Gunes'"),
    };
    assert!(gunes.has_common_pos);
    assert!(gunes.has_proper_pos);
    assert!(
        gunes.verified_proper,
        "verified_proper must remain true when ProperNoun merges onto existing common-noun candidate"
    );
    let dense = extract_deasc_dense_features(&empty_model, "Gunes", "", "", "", gunes, false);
    assert!(
        (dense[13] - 1.0).abs() < 1e-6,
        "expected F_PROPER_MATCH == 1.0, got {}",
        dense[13]
    );

    // Important #4: exported S2 preprocessing helpers match inference conventions exactly.
    assert_eq!(feature_lower_char('I'), 'i');
    assert_eq!(feature_lower_char('İ'), 'i');
    assert_eq!(feature_lower_char('Ş'), 'ş');
    assert_eq!(feature_lower_char('Â'), 'â');
    let panp: Vec<char> = "panpisler".chars().map(feature_lower_char).collect();
    assert_eq!(first_vowel_position(&panp), 1);
    let goz: Vec<char> = "GOZ".chars().map(feature_lower_char).collect();
    assert_eq!(first_vowel_position(&goz), 1);
    let vowelless: Vec<char> = "tsk".chars().map(feature_lower_char).collect();
    assert_eq!(first_vowel_position(&vowelless), 3);
}

#[cfg(feature = "embedded-model")]
#[test]
fn embedded_bootstrap_model_deasciifies_cleanly() {
    let analyzer = Analyzer::new();
    let model = NormalizationModel::embedded();
    let opts = DeasciifyOptions::default();
    assert_eq!(
        deasciify_text(&analyzer, model, "iyi aksamlar", &opts),
        "iyi akşamlar"
    );
    assert_eq!(
        deasciify_text(&analyzer, model, "akşamlar güzel", &opts),
        "akşamlar güzel"
    );
}

#[test]
fn partially_diacriticized_oov_words_restore_cleanly() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    input.unigrams = vec![
        uni("çalışıyorum", -4.8, 0),
        uni("görüşmek", -4.7, 0),
        uni("üzere", -4.1, 0),
        uni("teşekkür", -4.5, 0),
        uni("ederim", -4.2, CasingRole::FLAG_ASCII_CLEAN),
        uni("günaydın", -4.6, 0),
        uni("arkadaşlar", -4.4, 0),
    ];
    let model = compile_model(&input);
    let opts = DeasciifyOptions::default();

    for (src, expected) in [
        ("çalisiyorum", "çalışıyorum"),
        ("görüsmek üzere", "görüşmek üzere"),
        ("teşekkur ederim", "teşekkür ederim"),
        ("günaydin arkadaşlar", "günaydın arkadaşlar"),
    ] {
        assert_eq!(
            deasciify_text(&analyzer, &model, src, &opts),
            expected,
            "partial diacritic restoration failed on {src:?}"
        );
    }

    #[cfg(feature = "train-hooks")]
    {
        use kokek_norm::deasciify::{extract_deasc_dense_features, generate_deasc_candidates};
        let cands = generate_deasc_candidates(&analyzer, &model, "çalisiyorum", &opts);
        let id = &cands[0];
        let fixed = match cands.iter().find(|c| c.surface == "çalışıyorum") {
            Some(c) => c,
            None => panic!("expected 'çalışıyorum' candidate for 'çalisiyorum'"),
        };
        let f_id = extract_deasc_dense_features(&model, "çalisiyorum", "", "", "", id, true);
        let f_fix = extract_deasc_dense_features(&model, "çalisiyorum", "", "", "", fixed, true);
        assert!(
            f_id[6].abs() < 1e-6,
            "broken OOV partial-diacritic identity must get preserves_tr_diacritics=0.0, got {}",
            f_id[6]
        );
        assert!(
            (f_fix[6] - 1.0).abs() < 1e-6,
            "valid restoration preserving explicit 'ç' must get preserves_tr_diacritics=1.0, got {}",
            f_fix[6]
        );
    }
}

#[test]
fn root_unigram_secim_rescue_apostrophized_acronyms_and_tier1_s2_oov() {
    let analyzer = Analyzer::new();
    let mut input = base_kkn1_input();
    // Populate root/verb-infinitive unigrams ONLY (inflected surfaces `bölünsün`, `Sultanımızın`,
    // `eşlerinde`, `yaşlıysa`, `aşklarından` deliberately ABSENT from S0!).
    input.unigrams = vec![
        uni("bol", -4.2, CasingRole::FLAG_ASCII_CLEAN),
        uni("bölmek", -4.8, 0),
        uni("sultan", -4.1, 0),
        uni("sultani", -8.5, 0),
        uni("eş", -4.0, 0),
        uni("es", -7.8, 0),
        uni("yaş", -3.9, 0),
        uni("yaşlı", -4.4, 0),
        uni("yas", -6.8, 0),
        uni("aşk", -4.0, 0),
        uni("ask", -8.8, 0),
    ];
    let model = compile_model(&input);
    let opts = DeasciifyOptions::default();

    // 1. Root-unigram + secim.kkm1 rescues inflected rare-Strict decoys even when surfaces miss S0.
    for (src, expected) in [
        ("bolunsun", "bölünsün"),
        ("Sultanimizin", "Sultanımızın"),
        ("eslerinde", "eşlerinde"),
        ("yasliysa", "yaşlıysa"),
        ("asklarindan", "aşklarından"),
    ] {
        assert_eq!(
            deasciify_text(&analyzer, &model, src, &opts),
            expected,
            "root-unigram/secim rescue failed on {src:?}"
        );
    }

    // 2. Apostrophized ALL-CAPS acronyms (`ABD'li`, `AB'nin`, `BM'ye`, `GS'li`, `FB'li`) stay
    //    protected verbatim even when `S3` is completely empty, while ASCII-folded suffixes on
    //    vowel-bearing acronyms (`ANAP'in` -> `ANAP'ın`) still deasciify and 1-char stems
    //    (`O'nu`) or explicit circumflexes (`İslamî`) stay intact!
    for acronym in [
        "ABD'li", "AB'nin", "BM'ye", "GS'li", "FB'li", "O'nu", "İslamî",
    ] {
        assert_eq!(
            deasciify_text(&analyzer, &model, acronym, &opts),
            acronym,
            "apostrophized acronym/1-char stem/circumflex must stay verbatim: {acronym:?}"
        );
    }
    assert_eq!(
        deasciify_text(&analyzer, &model, "ANAP'in", &opts),
        "ANAP'ın",
        "vowel-bearing acronym with ASCII-folded suffix must deasciify suffix while keeping stem"
    );

    // 3. Lowercase abbreviation / Tier-1-only parse does NOT suppress `S2` OOV char-harmony
    //    fallback (`deasciify.rs:479` fix). `"varmi"` has an unverified Tier-1 ProperNoun parse
    //    (`Varmı`) only, so `has_any_clean_morph` stays false and S2 OOV candidates are generated.
    #[cfg(feature = "train-hooks")]
    {
        use kokek_norm::char_harmony::extract_char_features;
        use kokek_norm::deasciify::{extract_deasc_dense_features, generate_deasc_candidates};

        // Tier-1-only lowercase token (`"varmi"` has Tier-1 proper parse `"Varmı"` only) and
        // lowercase abbreviation (`"cs"`) must NOT suppress `S2` OOV char-harmony fallback.
        let mut s2_in = base_kkn1_input();
        let mut feats = Vec::new();
        for (word, pos, target) in [("varmi", 4usize, 'ı'), ("cs", 0usize, 'ç')] {
            let chars: Vec<char> = word.chars().collect();
            extract_char_features(&chars, pos, target, &mut feats);
        }
        s2_in.char_weights = feats.into_iter().map(|h| (h, 0.8)).collect();
        let s2_model = compile_model(&s2_in);

        // Verify `extract_deasc_dense_features` populates root-unigram features [20..=22].
        let cands = generate_deasc_candidates(&analyzer, &model, "Sultanimizin", &opts);
        let good = match cands.iter().find(|c| c.surface == "Sultanımızın") {
            Some(c) => c,
            None => panic!("expected 'Sultanımızın' candidate"),
        };
        let decoy = match cands.iter().find(|c| c.surface == "Sultanimizin") {
            Some(c) => c,
            None => panic!("expected 'Sultanimizin' decoy"),
        };
        let fg = extract_deasc_dense_features(&model, "Sultanimizin", "", "", "", good, false);
        let fd = extract_deasc_dense_features(&model, "Sultanimizin", "", "", "", decoy, false);
        assert!(
            fg[20] > fd[20] && fg[21] > fd[21],
            "expected root_uni_norm ({} vs {}) and oov_surface_root_uni_norm ({} vs {}) to favor Sultanımızın",
            fg[20],
            fd[20],
            fg[21],
            fd[21]
        );
        assert!(
            (fg[22] - 1.0).abs() < 1e-6 && fd[22].abs() < 1e-6,
            "expected secim preference on Sultanımızın (fg[22]={}, fd[22]={})",
            fg[22],
            fd[22]
        );

        let tier1_cands = generate_deasc_candidates(&analyzer, &s2_model, "varmi", &opts);
        assert!(
            tier1_cands
                .iter()
                .any(|c| c.surface == "varmı" && c.char_harmony_score > 0.0),
            "Tier-1-only parse must NOT suppress S2 char-harmony scoring: {tier1_cands:?}"
        );
        let abbrev_cands = generate_deasc_candidates(&analyzer, &s2_model, "cs", &opts);
        assert!(
            abbrev_cands.iter().any(|c| c.is_oov_harmony),
            "lowercase abbreviation must NOT suppress S2 OOV candidates: {abbrev_cands:?}"
        );
    }
}
