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
    kokek_analyze, kokek_analyze_ascii, kokek_analyze_text, kokek_analyze_text_flexible,
    kokek_attach, kokek_ayir, kokek_birak, kokek_cozumle, kokek_cozumle_ascii, kokek_free,
    kokek_generate, kokek_govde, kokek_govde_esnek, kokek_hazirla, kokek_init, kokek_kok,
    kokek_kok_esnek, kokek_kok_sayisi, kokek_last_error_code, kokek_last_error_len,
    kokek_last_error_ptr, kokek_metin, kokek_metin_esnek, kokek_reset_dictionary,
    kokek_restore_diacritics, kokek_result_len, kokek_root, kokek_root_count, kokek_root_flexible,
    kokek_sonuc_uzunluk, kokek_sozluk_ekle, kokek_sozluk_sifirla, kokek_split_compound, kokek_stem,
    kokek_stem_flexible, kokek_syllabify, kokek_syllabify_strict, last_error_code, last_error_len,
    last_error_ptr, metin, metin_esnek, read_input, read_utf8_input, result_len, set_error,
    sonuc_uzunluk, sozluk_ekle, sozluk_sifirla, write_output,
};

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::json::escape_json;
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
        let j = service::analyze_text(input, false);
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

        let oov = service::analyze_text("Dockerdan podcastleri Toggun okudu.", false);
        assert!(
            oov.contains(
                "\"text\":\"Dockerdan\",\"start\":0,\"end\":9,\"kind\":\"word\",\"selection\":null,\"candidates\":[],\"fallbackRoot\":\"docker\",\"fallbackRoots\":[\"dockerdan\",\"docker\"]"
            ),
            "{oov}"
        );
        assert!(
            oov.contains(
                "\"text\":\"podcastleri\",\"start\":10,\"end\":21,\"kind\":\"word\",\"selection\":null,\"candidates\":[],\"fallbackRoot\":\"podcast\",\"fallbackRoots\":[\"podcastleri\",\"podcast\"]"
            ),
            "{oov}"
        );
        assert!(
            oov.contains(
                "\"text\":\"Toggun\",\"start\":22,\"end\":28,\"kind\":\"word\",\"selection\":null,\"candidates\":[],\"fallbackRoot\":\"toggun\",\"fallbackRoots\":[\"toggun\",\"togg\"]"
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
        let jt = service::analyze_text(text, true);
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

        let jg = service::analyze_text("yeni gozluk aldi.", true);
        assert!(
            jg.contains("\"text\":\"gozluk\"")
                && jg.contains("\"selection\":{\"segmentation\":\"gözlük\""),
            "{jg}"
        );
    }

    #[test]
    fn custom_dictionary_overlay_and_fast_reset() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let base = kokek_reset_dictionary();
        let lines = "Trendyol [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]\nfintek\n";
        let added = service::add_dictionary(lines).unwrap();
        #[cfg(not(feature = "slim"))]
        let expected_added = 3usize;
        #[cfg(feature = "slim")]
        let expected_added = 4usize;
        assert_eq!(added, expected_added);
        assert_eq!(kokek_root_count(), base + expected_added);
        assert_eq!(kokek_kok_sayisi(), base + expected_added);

        let j = service::analyze("Labra");
        assert!(
            j.contains("\"root\":\"labra\"") && j.contains("\"pos\":\"ProperNoun\""),
            "{j}"
        );

        // Malformed dictionary line returns structured error without mutating overlay.
        assert!(service::add_dictionary("[P:Prop]").is_err());
        assert_eq!(kokek_root_count(), base + expected_added);

        assert_eq!(kokek_reset_dictionary(), base);
        assert_eq!(service::analyze("Labra"), "[]");
    }

    #[test]
    fn single_term_root_and_stem_and_empty_inputs() {
        let _guard = lock_unpoisoned(&TEST_LOCK);
        let _ = kokek_reset_dictionary();

        assert_eq!(
            service::single_term("kitaplarımızdan", false, false),
            "kitap"
        );
        assert_eq!(service::single_term("Dockerdan", false, false), "docker");
        assert_eq!(service::single_term("claude", false, false), "claude");
        assert_eq!(service::single_term("1923'te", false, false), "1923");
        assert_eq!(service::single_term("isiktan", true, false), "ışık");
        assert_eq!(service::single_term("gonlumuzden", true, false), "gönül");
        assert_eq!(service::single_term("...", false, false), "");
        assert_eq!(service::single_term("", false, false), "");
        assert_eq!(service::single_term("   ", false, false), "");
        assert_eq!(service::single_term("https://ornek.tr", false, false), "");
        assert_eq!(service::single_term("iletisim@ornek.tr", true, false), "");

        assert_eq!(service::single_term("kulaklığım", false, true), "kulaklık");
        assert_eq!(
            service::single_term("başkanlıktan", false, true),
            "başkanlık"
        );
        assert_eq!(service::single_term("baskanligin", true, true), "başkanlık");
        assert_eq!(
            service::single_term("kitaplarımızdan", false, true),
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
        assert_eq!(count, 40_080);
        assert_eq!(hazirla(), count);
        assert_eq!(kokek_hazirla(), count);
        assert_eq!(kokek_last_error_code(), ERR_NONE);
        assert_eq!(service::analyze_text("", false), "{\"sentences\":[]}");
        assert_eq!(service::analyze(""), "[]");
        assert_eq!(service::analyze_ascii(""), "[]");
    }
}
