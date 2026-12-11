//! Zero-dependency WebAssembly C ABI binding for `kokek`.
//!
//! Architecture (`docs/specs/core-engine.md` §5.1):
//! - Crate root enforces `#![deny(unsafe_code)]`; `abi` is the **only** module with
//!   `#[allow(unsafe_code)]`, containing audited pointer primitives (Miri-tested) and thin 1-line
//!   Rust 2024 `#[unsafe(no_mangle)]` C ABI shims.
//! - `service` implements all morphological operations over `kokek::Analyzer` with zero `unsafe`
//!   and zero `.unwrap()` / `.expect()`.
//! - `json` serializes canonical English JSON payloads using `kokek::ByteCharCursor` with zero
//!   `unsafe` and zero `.unwrap()` / `.expect()`.

#![deny(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

#[allow(unsafe_code)]
mod abi;
mod json;
mod service;

pub use abi::{
    ERR_ANALYZER, ERR_INPUT_TOO_LONG, ERR_INVALID_UTF8, ERR_NONE, ERR_NULL_POINTER,
    MAX_INPUT_BYTES, WasmAbiError, alloc_bytes, ayir, birak, clear_error, cozumle, cozumle_ascii,
    free_bytes, govde, govde_esnek, hazirla, kok, kok_esnek, kokek_add_dictionary, kokek_alloc,
    kokek_analyze, kokek_analyze_ascii, kokek_analyze_informal, kokek_analyze_text,
    kokek_analyze_text_flexible, kokek_analyze_text_informal, kokek_attach, kokek_ayir,
    kokek_birak, kokek_cozumle, kokek_cozumle_ascii, kokek_format_analysis, kokek_free,
    kokek_generate, kokek_govde, kokek_govde_esnek, kokek_hazirla, kokek_init, kokek_kok,
    kokek_kok_esnek, kokek_kok_sayisi, kokek_last_error_code, kokek_last_error_len,
    kokek_last_error_ptr, kokek_metin, kokek_metin_esnek, kokek_reset_dictionary,
    kokek_restore_diacritics, kokek_result_len, kokek_root, kokek_root_count, kokek_root_flexible,
    kokek_root_informal, kokek_sonuc_uzunluk, kokek_sozluk_ekle, kokek_sozluk_sifirla,
    kokek_split_compound, kokek_stem, kokek_stem_flexible, kokek_stem_informal, kokek_suggest,
    kokek_syllabify, kokek_syllabify_strict, kokek_to_conllu, last_error_code, last_error_len,
    last_error_ptr, metin, metin_esnek, read_input, read_utf8_input, result_len, set_error,
    sonuc_uzunluk, sozluk_ekle, sozluk_sifirla, write_output,
};
#[cfg(feature = "norm-engine")]
pub use abi::{
    ERR_NORM_NOT_LOADED, MAX_NORM_MODEL_BYTES, kokek_norm_alloc, kokek_norm_check_spelling,
    kokek_norm_deasciify, kokek_norm_free_alloc, kokek_norm_is_loaded, kokek_norm_load_owned,
    kokek_norm_normalize, kokek_norm_spell_suggest_context, kokek_norm_unload,
};

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use kokek::{AnalysisMode, Suggestion};

    use super::*;
    use crate::json::{escape_json, suggestions_json};
    use crate::service::lock_unpoisoned;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn json_escape_special_characters() {
        let mut s = String::new();
        escape_json(&mut s, "İğne \"a\\b\"\n\r\t\u{0007}");
        assert_eq!(s, "\"İğne \\\"a\\\\b\\\"\\n\\r\\t\\u0007\"");
    }

    #[test]
    fn analyze_emits_english_keys_pos_and_ud_feats() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let j = service::analyze("kitaplarımızdan");
        assert!(
            j.starts_with("[{\"segmentation\":\"kitap+lar+ımız+dan\""),
            "{j}"
        );
        assert!(j.contains("\"root\":\"kitap\""), "{j}");
        assert!(j.contains("\"stem\":\"kitap\""), "{j}");
        assert!(j.contains("\"dictionaryForm\":\"kitap\""), "{j}");
        assert!(j.contains("\"pos\":\"Noun\""), "{j}");
        assert!(j.contains("\"derivedPos\":\"Noun\""), "{j}");
        assert!(
            j.contains("\"udFeats\":{\"Case\":\"Abl\",\"Number\":\"Plur\",\"Number[psor]\":\"Plur\",\"Person\":\"3\",\"Person[psor]\":\"1\"}"),
            "{j}"
        );
        assert!(
            j.contains(
                "\"udFeatsStr\":\"Case=Abl|Number=Plur|Number[psor]=Plur|Person=3|Person[psor]=1\""
            ),
            "{j}"
        );

        let j_onemli = service::analyze("önemli");
        assert!(
            j_onemli.contains(
                "\"root\":\"önem\",\"stem\":\"önemli\",\"dictionaryForm\":\"önem\",\"pos\":\"Noun\",\"derivedPos\":\"Adjective\""
            ),
            "{j_onemli}"
        );
        assert!(j_onemli.contains("\"udFeats\":{}"), "{j_onemli}");
        assert!(j_onemli.contains("\"udFeatsStr\":\"_\""), "{j_onemli}");
    }

    #[test]
    fn analyze_text_emits_english_sentences_spans_and_fallbacks() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let _ = kokek_reset_dictionary();
        let input =
            "Doğadan ilham alan bakanlık, 1923'te kuruldu.\n\"İğne\" https://ornek.tr adresinde.";
        let j = service::analyze_text(input, AnalysisMode::Strict);
        assert!(j.starts_with("{\"sentences\":["), "{j}");
        assert!(
            j.contains("\"text\":\"Doğadan\",\"start\":0,\"end\":7,\"kind\":\"word\""),
            "{j}"
        );
        assert!(j.contains("\"text\":\"1923'te\""), "{j}");
        assert!(j.contains("\"kind\":\"number\""), "{j}");
        assert!(j.contains("\"root\":\"1923\""), "{j}");
        assert!(j.contains("\"kind\":\"address\""), "{j}");
        assert!(j.contains("\"kind\":\"punctuation\""), "{j}");
        assert!(j.contains("\\\"İğne\\\""), "{j}");

        let oov = service::analyze_text("Dockerdan Kubekleri Groqun okudu.", AnalysisMode::Strict);
        assert!(
            oov.contains(
                "\"text\":\"Dockerdan\",\"start\":0,\"end\":9,\"kind\":\"word\",\"selection\":null,\"candidates\":[],\"fallbackRoot\":\"docker\",\"fallbackRoots\":[\"dockerdan\",\"docker\"]"
            ),
            "{oov}"
        );
        assert!(
            oov.contains(
                "\"text\":\"Kubekleri\",\"start\":10,\"end\":19,\"kind\":\"word\",\"selection\":null,\"candidates\":[],\"fallbackRoot\":\"kubek\",\"fallbackRoots\":[\"kubekleri\",\"kubek\"]"
            ),
            "{oov}"
        );
        assert!(
            oov.contains(
                "\"text\":\"Groqun\",\"start\":20,\"end\":26,\"kind\":\"word\",\"selection\":null,\"candidates\":[],\"fallbackRoot\":\"groqun\",\"fallbackRoots\":[\"groqun\",\"groq\"]"
            ),
            "{oov}"
        );
        assert!(
            oov.contains("\"text\":\"okudu\"")
                && oov.contains("\"fallbackRoot\":null,\"fallbackRoots\":[]"),
            "{oov}"
        );
    }

    #[test]
    fn ascii_analyze_and_flexible_text() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let j = service::analyze_ascii("gonlumuzden");
        assert!(j.contains("\"segmentation\":\"gönül+ümüz+den\""), "{j}");

        let text = "Ogrencilerimiz sirketin e-postasina kisa yanit yazdi, kitabini isikta okudu.";
        let jt = service::analyze_text(text, AnalysisMode::Flexible);
        for expected in [
            "\"root\":\"öğrenci\"",
            "\"root\":\"şirket\"",
            "\"root\":\"eposta\"",
            "\"root\":\"kısa\"",
            "\"root\":\"yanıt\"",
            "\"root\":\"kitap\"",
            "\"root\":\"ışık\"",
        ] {
            assert!(jt.contains(expected), "missing {expected}: {jt}");
        }

        let jg = service::analyze_text("yeni gozluk aldi.", AnalysisMode::Flexible);
        #[cfg(not(feature = "slim"))]
        assert!(
            jg.contains("\"text\":\"gozluk\"")
                && jg.contains("\"selection\":{\"segmentation\":\"gözlük\""),
            "{jg}"
        );
        #[cfg(feature = "slim")]
        assert!(
            jg.contains("\"text\":\"gozluk\"") && jg.contains("\"stem\":\"gözlük\""),
            "{jg}"
        );
    }

    #[test]
    fn custom_dictionary_overlay_and_fast_reset() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let base = kokek_reset_dictionary();
        let lines = "Trendyol [P:Prop]\nTogg [P:Prop]\nSolva [P:Prop]\nfintek\n";
        let added = service::add_dictionary(lines).unwrap();
        #[cfg(not(feature = "slim"))]
        let expected_added = 3usize;
        #[cfg(feature = "slim")]
        let expected_added = 4usize;
        assert_eq!(added, expected_added);
        assert_eq!(kokek_root_count(), base + expected_added);
        assert_eq!(kokek_kok_sayisi(), base + expected_added);

        let j = service::analyze("Solva");
        assert!(
            j.contains("\"root\":\"solva\"") && j.contains("\"pos\":\"ProperNoun\""),
            "{j}"
        );

        // Malformed dictionary line returns structured error without mutating overlay.
        assert!(service::add_dictionary("[P:Prop]").is_err());
        assert_eq!(kokek_root_count(), base + expected_added);

        assert_eq!(kokek_reset_dictionary(), base);
        assert_eq!(service::analyze("Solva"), "[]");
    }

    #[test]
    fn single_term_root_and_stem_and_empty_inputs() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let _ = kokek_reset_dictionary();

        assert_eq!(
            service::single_term("kitaplarımızdan", AnalysisMode::Strict, false),
            "kitap"
        );
        assert_eq!(
            service::single_term("Dockerdan", AnalysisMode::Strict, false),
            "docker"
        );
        assert_eq!(
            service::single_term("claude", AnalysisMode::Strict, false),
            "claude"
        );
        assert_eq!(
            service::single_term("1923'te", AnalysisMode::Strict, false),
            "1923"
        );
        assert_eq!(
            service::single_term("isiktan", AnalysisMode::Flexible, false),
            "ışık"
        );
        assert_eq!(
            service::single_term("gonlumuzden", AnalysisMode::Flexible, false),
            "gönül"
        );
        assert_eq!(service::single_term("...", AnalysisMode::Strict, false), "");
        assert_eq!(service::single_term("", AnalysisMode::Strict, false), "");
        assert_eq!(service::single_term("   ", AnalysisMode::Strict, false), "");
        assert_eq!(
            service::single_term("https://ornek.tr", AnalysisMode::Strict, false),
            ""
        );
        assert_eq!(
            service::single_term("iletisim@ornek.tr", AnalysisMode::Flexible, false),
            ""
        );

        assert_eq!(
            service::single_term("kulaklığım", AnalysisMode::Strict, true),
            "kulaklık"
        );
        assert_eq!(
            service::single_term("başkanlıktan", AnalysisMode::Strict, true),
            "başkanlık"
        );
        assert_eq!(
            service::single_term("baskanligin", AnalysisMode::Flexible, true),
            "başkanlık"
        );
        assert_eq!(
            service::single_term("kitaplarımızdan", AnalysisMode::Strict, true),
            "kitap"
        );
    }

    #[test]
    fn v03_generate_attach_restore_syllabify_split_compound() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let _ = kokek_reset_dictionary();

        // generate
        assert_eq!(
            service::generate("kitap\0Noun\0A3pl,P1pl,Abl").unwrap(),
            "[\"kitaplarımızdan\"]"
        );
        assert_eq!(
            service::generate("git\0Verb\0Prog1+A1sg").unwrap(),
            "[\"gidiyorum\"]"
        );
        assert_eq!(
            service::generate("ben\0Pronoun\0Dat").unwrap(),
            "[\"bana\"]"
        );
        assert!(service::generate("olmayankokxyz\0Noun\0Loc").is_err());
        assert!(service::generate("kitap\0Noun\0Prog1").is_err());
        assert!(service::generate("kitap\0BogusPos\0Loc").is_err());

        // attach
        assert_eq!(service::attach("1923\0Loc").unwrap(), "1923'te");
        assert_eq!(service::attach("TBMM\0Dat").unwrap(), "TBMM'ye");
        assert_eq!(
            service::attach("Tokat\0a\0auto\0ProperNoun").unwrap(),
            "Tokat'a"
        );
        assert_eq!(service::attach("ev\0da\0always").unwrap(), "ev'de");
        assert_eq!(service::attach("Ankara\0da\0never").unwrap(), "Ankarada");
        assert!(service::attach("ev\0BogusMorph").is_err());
        assert!(service::attach("ev\0Loc\0invalid_policy").is_err());

        // restore_diacritics
        assert_eq!(
            service::restore_diacritics("Ogrencilerimiz sirketin e-postasina kisa yanit yazdi."),
            "Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı."
        );
        assert_eq!(service::restore_diacritics(""), "");

        // syllabify & syllabify_strict
        assert_eq!(
            service::syllabify("kitaplarımızdan"),
            "[\"ki\",\"tap\",\"la\",\"rı\",\"mız\",\"dan\"]"
        );
        assert_eq!(service::syllabify_strict("tren"), "null");
        assert_eq!(service::syllabify_strict("kitap"), "[\"ki\",\"tap\"]");

        // split_compound
        assert_eq!(
            service::split_compound("zeytinyağından"),
            "[\"zeytin\",\"yağ\"]"
        );
        assert_eq!(service::split_compound("ayakkabı"), "[\"ayak\",\"kap\"]");
        assert_eq!(service::split_compound("kitap"), "null");
    }

    #[test]
    fn c_abi_init_and_empty_error_boundaries() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let count = kokek_init();
        #[cfg(not(feature = "slim"))]
        assert!(count >= 66_769);
        #[cfg(feature = "slim")]
        assert_eq!(count, 40_815);
        assert_eq!(hazirla(), count);
        assert_eq!(kokek_hazirla(), count);
        assert_eq!(kokek_last_error_code(), ERR_NONE);
        assert_eq!(
            service::analyze_text("", AnalysisMode::Strict),
            "{\"sentences\":[]}"
        );
        assert_eq!(
            service::analyze_text("", AnalysisMode::Informal),
            "{\"sentences\":[]}"
        );
        assert_eq!(service::analyze(""), "[]");
        assert_eq!(service::analyze_ascii(""), "[]");
        assert_eq!(service::analyze_informal(""), "[]");
    }

    #[test]
    fn informal_mode_and_suggest_service_json() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let _ = kokek_reset_dictionary();

        // Informal single-word, text, root, stem
        let gidicem = service::analyze_informal("gidicem");
        assert!(gidicem.contains("\"root\":\"git\""), "{gidicem}");
        assert_eq!(
            service::single_term("gidicem", AnalysisMode::Informal, false),
            "git"
        );
        assert_eq!(
            service::single_term("geliyom", AnalysisMode::Informal, true),
            "gel"
        );
        assert_eq!(
            service::single_term("çooook", AnalysisMode::Informal, false),
            "çok"
        );
        assert_eq!(
            service::single_term("#gidicem", AnalysisMode::Informal, false),
            ""
        );
        assert_eq!(service::analyze_informal("#gidicem"), "[]");
        assert_eq!(service::analyze_informal("@kullanici"), "[]");

        let inf_text = service::analyze_text(
            "Slm herşey çooook güzeeeel gidicem!",
            AnalysisMode::Informal,
        );
        assert!(inf_text.contains("\"root\":\"selam\""), "{inf_text}");
        assert!(inf_text.contains("\"root\":\"şey\""), "{inf_text}");
        assert!(inf_text.contains("\"root\":\"çok\""), "{inf_text}");
        assert!(inf_text.contains("\"root\":\"güzel\""), "{inf_text}");
        assert!(inf_text.contains("\"root\":\"git\""), "{inf_text}");

        // Suggest service & finite JSON number sanitization
        let ktiap = service::suggest("ktiap").unwrap();
        assert!(
            ktiap.starts_with("[{\"word\":\"kitap\",\"distance\":"),
            "{ktiap}"
        );
        assert_eq!(
            service::suggest("kitap\x005").unwrap(),
            "[{\"word\":\"kitap\",\"distance\":0}]"
        );
        assert_eq!(service::suggest("ktiap\x000").unwrap(), "[]");
        assert!(service::suggest("ktiap\x00").unwrap().contains("\"kitap\""));
        assert!(service::suggest("ktiap\x00abc").is_err());
        assert!(service::suggest("ktiap\x00-1").is_err());
        assert!(service::suggest("ktiap\x003\x00extra").is_err());

        // `suggestions_json` never emits NaN / Infinity / -0
        let sanitized = suggestions_json(&[
            Suggestion {
                word: "kitap".to_string(),
                distance: f32::NAN,
            },
            Suggestion {
                word: "defter".to_string(),
                distance: f32::INFINITY,
            },
            Suggestion {
                word: "kalem".to_string(),
                distance: -0.0,
            },
            Suggestion {
                word: "gözlüğüm".to_string(),
                distance: 0.25,
            },
        ]);
        assert_eq!(
            sanitized,
            "[{\"word\":\"kitap\",\"distance\":0},{\"word\":\"defter\",\"distance\":0},{\"word\":\"kalem\",\"distance\":0},{\"word\":\"gözlüğüm\",\"distance\":0.25}]"
        );
    }

    #[test]
    fn v04_format_analysis_and_to_conllu_service() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let _ = kokek_reset_dictionary();

        let zemberek = service::format_analysis("kitaplarımızdan").unwrap();
        assert!(
            zemberek.contains("\"[kitap:Noun] kitap:Noun+lar:A3pl+ımız:P1pl+dan:Abl\""),
            "{zemberek}"
        );
        assert_eq!(
            service::format_analysis("kitaplarımızdan\0zemberek\0strict").unwrap(),
            zemberek
        );
        assert!(
            service::format_analysis("kitaplarımızdan\0oflazer\0strict")
                .unwrap()
                .contains("\"kitap+Noun+A3pl+P1pl+Abl\"")
        );
        assert!(
            service::format_analysis("kitaplarımızdan\0oflazer-starlang\0strict")
                .unwrap()
                .contains("\"kitap+NOUN+A3PL+P1PL+ABL\"")
        );
        assert!(
            service::format_analysis("kitaplarımızdan\0apertium\0strict")
                .unwrap()
                .contains("\"kitap<n><pl><px1pl><abl>\"")
        );
        assert!(
            service::format_analysis("kitaplarımızdan\0unimorph\0strict")
                .unwrap()
                .contains("\"kitap\\tkitaplarımızdan\\tN;ABL;PL;PSS1P\"")
        );
        assert!(
            service::format_analysis("kitaplarımızdan\0leipzig\0strict")
                .unwrap()
                .contains("\"kitap-lar-ımız-dan\\tkitap-PL-POSS.1PL-ABL\"")
        );
        assert!(
            service::format_analysis("OpenAI'nin\0zemberek\0strict")
                .unwrap()
                .contains("OpenAI")
        );
        assert!(
            service::format_analysis("OpenAI'ın\0zemberek\0strict")
                .unwrap()
                .contains("OpenAI")
        );
        assert!(
            service::format_analysis("gonlumuzden\0oflazer\0flexible")
                .unwrap()
                .contains("\"gönül+Noun+A3sg+P1pl+Abl\"")
        );
        assert!(
            service::format_analysis("gidicem\0oflazer\0informal")
                .unwrap()
                .contains("\"git+Verb")
        );
        assert_eq!(service::format_analysis("\0oflazer\0strict").unwrap(), "[]");
        assert!(service::format_analysis("kitap\0bogus\0strict").is_err());
        assert!(service::format_analysis("kitap\0oflazer\0bogus").is_err());

        let conllu_both = service::to_conllu("Evdeki kitaplar.\0copula-and-ki\0strict").unwrap();
        assert!(conllu_both.contains("1-2\tEvdeki\t"), "{conllu_both}");
        assert!(conllu_both.contains("1\tEvde\tev\tNOUN\t"), "{conllu_both}");
        assert!(conllu_both.contains("2\tki\tki\tPART\t"), "{conllu_both}");

        let conllu_cop = service::to_conllu("Evdeki kitaplar.\0copula-only\0strict").unwrap();
        assert!(!conllu_cop.contains("1-2\tEvdeki"), "{conllu_cop}");

        let conllu_none = service::to_conllu("Başlıyorlarmış.\0none\0strict").unwrap();
        assert!(!conllu_none.contains("1-2\t"), "{conllu_none}");

        assert_eq!(service::to_conllu("\0copula-and-ki\0strict").unwrap(), "");
        assert!(service::to_conllu("Evdeki.\0bogus\0strict").is_err());
        assert!(service::to_conllu("Evdeki.\0none\0bogus").is_err());
    }

    #[cfg(feature = "norm-engine")]
    #[test]
    fn norm_engine_json_sanitization_and_real_model_roundtrip() {
        use kokek_norm::{NormalizedSentence, SpanEdit, SpanOp, SpellSuggestion};

        let _guard = lock_unpoisoned(&TEST_LOCK);

        // Signed score & finite float sanitization in `spell_suggestions_json`.
        let suggs = crate::json::spell_suggestions_json(&[
            SpellSuggestion {
                word: "kitap".to_string(),
                distance: 0.8,
                score: -2.3456,
            },
            SpellSuggestion {
                word: "defter".to_string(),
                distance: f32::NAN,
                score: f32::NEG_INFINITY,
            },
            SpellSuggestion {
                word: "kalem".to_string(),
                distance: -0.0,
                score: -0.0,
            },
            SpellSuggestion {
                word: "gözlük".to_string(),
                distance: 0.25,
                score: 4.5,
            },
        ]);
        assert_eq!(
            suggs,
            "[{\"word\":\"kitap\",\"distance\":0.8,\"score\":-2.3456},{\"word\":\"defter\",\"distance\":0,\"score\":0},{\"word\":\"kalem\",\"distance\":0,\"score\":0},{\"word\":\"gözlük\",\"distance\":0.25,\"score\":4.5}]"
        );

        let sent = NormalizedSentence {
            text: "iyi akşamlar".to_string(),
            edits: vec![SpanEdit {
                source_start: 4,
                source_end: 12,
                source: "aksamlar".to_string(),
                target: "akşamlar".to_string(),
                op: SpanOp::Deascii,
            }],
        };
        assert_eq!(
            crate::json::normalized_sentence_json(&sent),
            "{\"text\":\"iyi akşamlar\",\"edits\":[{\"sourceStart\":4,\"sourceEnd\":12,\"source\":\"aksamlar\",\"target\":\"akşamlar\",\"op\":\"Deascii\"}]}"
        );

        // Load real `crates/kokek-norm/data/norm.kkn1` and verify all 5 service entry points.
        let model_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../crates/kokek-norm/data/norm.kkn1");
        let bytes = std::fs::read(&model_path).expect("norm.kkn1 must exist");
        service::norm_unload();
        assert!(!service::norm_is_loaded());
        assert_eq!(
            service::norm_deasciify("iyi aksamlar", 0),
            Err(service::NormServiceError::NotLoaded)
        );

        service::norm_load_owned(bytes).expect("valid norm.kkn1 loads");
        assert!(service::norm_is_loaded());

        assert_eq!(
            service::norm_deasciify("Ogrencilerimiz isikta okudu.", 0).unwrap(),
            "Öğrencilerimiz ışıkta okudu."
        );
        let norm_json = service::norm_normalize(
            "iyi aksamlar ismail bugun geliyom tabiki",
            service::NORM_FLAG_DETAILED_JSON,
        )
        .unwrap();
        assert!(norm_json.starts_with("{\"text\":"), "{norm_json}");
        assert!(norm_json.contains("\"edits\":["), "{norm_json}");
        assert!(service::norm_check_spelling("kitap").unwrap());
        assert!(!service::norm_check_spelling("ktiap").unwrap());
        let ctx_json = service::norm_spell_suggest_context("yeni\0ktiap\0aldım", 1, 5).unwrap();
        assert!(ctx_json.contains("\"word\":\"kitap\""), "{ctx_json}");

        service::norm_unload();
        assert!(!service::norm_is_loaded());
    }
}
