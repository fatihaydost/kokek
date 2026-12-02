//! Integration tests for `KKN1` zero-copy serialization, round-trip lookups,
//! determinism, corruption rejection, and embedded model integrity.

use std::fs;
use std::path::PathBuf;

use kokek_compiler::CompilerError;
use kokek_compiler::hash::crc32_update;
use kokek_compiler::kkn1::{
    BigramInput, Kkn1BuildInput, UnigramInput, build_kkn1_bytes, verify_kkn1_bytes,
};
use kokek_core::KokekError;
use kokek_norm::kkn1::{
    CHAR_SCHEMA_HASH, CasingRole, DEASC_SCHEMA_HASH, KKN1_HEADER_LEN, KKN1_MAGIC, KKN1_VERSION,
    NORM_SCHEMA_HASH, NormalizationModel,
};

fn synthetic_input() -> Kkn1BuildInput {
    let mut char_transitions = [0.0f32; 64];
    for prev in 0..8usize {
        for curr in 0..8usize {
            char_transitions[prev * 8 + curr] = ((prev as f32) * 0.25) - ((curr as f32) * 0.125);
        }
    }

    Kkn1BuildInput {
        flags: 0,
        char_schema_hash: CHAR_SCHEMA_HASH,
        deasc_schema_hash: DEASC_SCHEMA_HASH,
        norm_schema_hash: NORM_SCHEMA_HASH,
        uni_logp_min: -12.0,
        uni_logp_max: 0.0,
        bi_missing_penalty: -1.75,
        unigrams: vec![
            UnigramInput {
                word: "ve".into(),
                logp: -1.2,
                casing_role: CasingRole::new(
                    15,
                    1,
                    0,
                    CasingRole::FLAG_STOPWORD | CasingRole::FLAG_ASCII_CLEAN,
                )
                .raw(),
            },
            UnigramInput {
                word: "ankara".into(),
                logp: -4.8,
                casing_role: CasingRole::new(
                    2,
                    12,
                    1,
                    CasingRole::FLAG_APOSTROPHE_PROPER | CasingRole::FLAG_ASCII_CLEAN,
                )
                .raw(),
            },
            UnigramInput {
                word: "openai".into(),
                logp: -7.5,
                casing_role: CasingRole::new(
                    3,
                    9,
                    3,
                    CasingRole::FLAG_FOREIGN_KEEP | CasingRole::FLAG_APOSTROPHE_PROPER,
                )
                .raw(),
            },
            UnigramInput {
                word: "karşımda".into(),
                logp: -6.4,
                casing_role: CasingRole::new(14, 1, 0, 0).raw(),
            },
        ],
        bigrams: vec![
            BigramInput {
                prev: "tabii".into(),
                curr: "ki".into(),
                lift: 2.85,
            },
            BigramInput {
                prev: "bir".into(),
                curr: "şey".into(),
                lift: 1.90,
            },
            BigramInput {
                prev: "ankara".into(),
                curr: "hava".into(),
                lift: -0.65,
            },
        ],
        char_transitions,
        char_weights: vec![
            (1, 0.75),
            (2, -1.25),
            (0xDEAD_BEEF_CAFE_BABE, 2.50),
            (0x0123_4567_89AB_CDEF, -3.125),
        ],
        foreign_keep: vec![
            "python".into(),
            "docker".into(),
            "openai".into(),
            "github".into(),
        ],
        brands: vec![
            ("openai".into(), "OpenAI".into()),
            ("tbmm".into(), "TBMM".into()),
            ("github".into(), "GitHub".into()),
            ("ios".into(), "iOS".into()),
        ],
        deasc_dense: vec![0.5, -0.25, 1.125, -2.0, 0.0, 3.75],
        deasc_sparse: vec![
            (10, 1.5),
            (11, -0.75),
            (0xCAFE_BABE_0000_0001, 4.25),
            (0xFFFF_FFFF_FFFF_FFFE, -2.125),
        ],
        consonant_skeletons: vec![
            ("krsmd".into(), vec!["karşımda".into(), "karışımda".into()]),
            ("tmm".into(), vec!["tamam".into()]),
            (
                "slm".into(),
                vec!["selam".into(), "salam".into(), "islam".into()],
            ),
        ],
        splits: vec![
            ("tabiki".into(), "tabii ki".into()),
            ("herkez".into(), "herkes".into()),
            ("bişey".into(), "bir şey".into()),
        ],
        merges: vec![
            ("yardım".into(), "sever".into(), "yardımsever".into()),
            ("her".into(), "hangi".into(), "herhangi".into()),
            ("bir".into(), "çok".into(), "birçok".into()),
        ],
        norm_dense: vec![-1.0, 0.25, 2.5, 0.75],
        norm_sparse: vec![
            (100, 3.0),
            (101, -1.5),
            (0x1111_2222_3333_4444, 0.625),
            (0x8888_9999_AAAA_BBBB, -4.5),
        ],
    }
}

fn recompute_crc32(buf: &mut [u8]) {
    let crc = crc32_update(crc32_update(0, &buf[0..8]), &buf[12..]);
    buf[8..12].copy_from_slice(&crc.to_le_bytes());
}

fn assert_close(actual: f32, expected: f32, tol: f32, label: &str) {
    let diff = (actual - expected).abs();
    assert!(
        diff <= tol,
        "{label}: actual={actual} expected={expected} diff={diff} > tol={tol}"
    );
}

#[test]
fn roundtrip_all_sections_exact_lookups() {
    let input = synthetic_input();
    let bytes = match build_kkn1_bytes(&input) {
        Ok(b) => b,
        Err(err) => panic!("build_kkn1_bytes failed: {err}"),
    };

    assert!(bytes.len() >= KKN1_HEADER_LEN);
    assert_eq!(bytes.len() % 8, 0);
    assert_eq!(&bytes[0..4], &KKN1_MAGIC);

    let verified_hdr = match verify_kkn1_bytes(&bytes) {
        Ok(h) => h,
        Err(err) => panic!("verify_kkn1_bytes failed: {err}"),
    };
    assert_eq!(verified_hdr.version, KKN1_VERSION);
    assert_eq!(verified_hdr.unigram_count, 4);
    assert_eq!(verified_hdr.bigram_count, 3);

    let model = match NormalizationModel::from_vec(bytes.clone()) {
        Ok(m) => m,
        Err(err) => panic!("NormalizationModel::from_vec failed: {err}"),
    };

    let hdr = model.header();
    assert_eq!(hdr.version, KKN1_VERSION);
    assert_eq!(hdr.char_schema_hash, CHAR_SCHEMA_HASH);
    assert_eq!(hdr.deasc_schema_hash, DEASC_SCHEMA_HASH);
    assert_eq!(hdr.norm_schema_hash, NORM_SCHEMA_HASH);
    assert_eq!(hdr.unigram_count, 4);
    assert_eq!(hdr.bigram_count, 3);
    assert_eq!(hdr.char_weight_count, 4);
    assert_eq!(hdr.foreign_keep_count, 4);
    assert_eq!(hdr.brand_count, 4);
    assert_eq!(hdr.deasc_dense_count, 6);
    assert_eq!(hdr.deasc_sparse_count, 4);
    assert_eq!(hdr.skeleton_count, 3);
    assert_eq!(hdr.skeleton_target_count, 6);
    assert_eq!(hdr.split_count, 3);
    assert_eq!(hdr.merge_count, 3);
    assert_eq!(hdr.norm_dense_count, 4);
    assert_eq!(hdr.norm_sparse_count, 4);
    assert_eq!(hdr.section_count, 8);
    assert_eq!(hdr.sections[8], (0, 0));
    assert_eq!(hdr.sections[11], (0, 0));

    // S0: unigram + CasingRole bitfields.
    let uni_tol = (hdr.uni_logp_max - hdr.uni_logp_min) / 255.0 + 1e-4;
    let Some((ve_lp, ve_role)) = model.unigram("ve") else {
        panic!("missing unigram 've'");
    };
    assert_close(ve_lp, -1.2, uni_tol, "unigram('ve')");
    assert_eq!(ve_role.lower_bucket(), 15);
    assert_eq!(ve_role.title_bucket(), 1);
    assert_eq!(ve_role.upper_bucket(), 0);
    assert!(!ve_role.is_foreign_keep());
    assert!(!ve_role.is_apostrophe_proper());
    assert!(ve_role.is_stopword());
    assert!(ve_role.is_ascii_clean());

    let Some((ank_lp, ank_role)) = model.unigram("ankara") else {
        panic!("missing unigram 'ankara'");
    };
    assert_close(ank_lp, -4.8, uni_tol, "unigram('ankara')");
    assert_eq!(ank_role.lower_bucket(), 2);
    assert_eq!(ank_role.title_bucket(), 12);
    assert_eq!(ank_role.upper_bucket(), 1);
    assert!(ank_role.is_apostrophe_proper());
    assert!(ank_role.is_ascii_clean());
    assert!(!ank_role.is_stopword());

    let Some((oa_lp, oa_role)) = model.unigram("openai") else {
        panic!("missing unigram 'openai'");
    };
    assert_close(oa_lp, -7.5, uni_tol, "unigram('openai')");
    assert!(oa_role.is_foreign_keep());
    assert!(oa_role.is_apostrophe_proper());
    assert!(!oa_role.is_ascii_clean());
    assert_eq!(model.unigram("yokboylekelime"), None);

    // S1: bigram lift (present + missing backoff).
    let bi_tol = hdr.bi_scale + 1e-5;
    assert_close(
        model.bigram_lift("tabii", "ki"),
        2.85,
        bi_tol,
        "bigram('tabii','ki')",
    );
    assert_close(
        model.bigram_lift("bir", "şey"),
        1.90,
        bi_tol,
        "bigram('bir','şey')",
    );
    assert_close(
        model.bigram_lift("ankara", "hava"),
        -0.65,
        bi_tol,
        "bigram('ankara','hava')",
    );
    assert_eq!(model.bigram_lift("ki", "tabii"), hdr.bi_missing_penalty);
    assert_eq!(model.bigram_lift("yok", "kelime"), -1.75);

    // S2: char-harmony Viterbi weights + 8x8 transition matrix.
    let char_tol = hdr.char_scale + 1e-5;
    assert_close(model.char_weight(1), 0.75, char_tol, "char_weight(1)");
    assert_close(model.char_weight(2), -1.25, char_tol, "char_weight(2)");
    assert_close(
        model.char_weight(0xDEAD_BEEF_CAFE_BABE),
        2.50,
        char_tol,
        "char_weight(deadbeef)",
    );
    assert_close(
        model.char_weight(0x0123_4567_89AB_CDEF),
        -3.125,
        char_tol,
        "char_weight(0123)",
    );
    assert_eq!(model.char_weight(999_999), 0.0);
    for prev in 0..8usize {
        for curr in 0..8usize {
            let expected = ((prev as f32) * 0.25) - ((curr as f32) * 0.125);
            assert_eq!(model.char_transition(prev, curr), expected);
        }
    }
    assert_eq!(model.char_transition(8, 0), 0.0);
    assert_eq!(model.char_transition(0, 8), 0.0);

    // S3: foreign-keep set + canonical mixed-case brands.
    assert!(model.is_foreign_keep("openai"));
    assert!(model.is_foreign_keep("python"));
    assert!(model.is_foreign_keep("docker"));
    assert!(model.is_foreign_keep("github"));
    assert!(!model.is_foreign_keep("ankara"));
    assert!(!model.is_foreign_keep(""));
    assert_eq!(model.canonical_brand("openai"), Some("OpenAI"));
    assert_eq!(model.canonical_brand("tbmm"), Some("TBMM"));
    assert_eq!(model.canonical_brand("github"), Some("GitHub"));
    assert_eq!(model.canonical_brand("ios"), Some("iOS"));
    assert_eq!(model.canonical_brand("unknown"), None);

    // S4: deasciifier perceptron dense + sparse.
    assert_eq!(model.deasc_dense(), &[0.5, -0.25, 1.125, -2.0, 0.0, 3.75]);
    let deasc_tol = hdr.deasc_scale + 1e-5;
    assert_close(model.deasc_sparse(10), 1.5, deasc_tol, "deasc_sparse(10)");
    assert_close(model.deasc_sparse(11), -0.75, deasc_tol, "deasc_sparse(11)");
    assert_close(
        model.deasc_sparse(0xCAFE_BABE_0000_0001),
        4.25,
        deasc_tol,
        "deasc_sparse(cafebabe)",
    );
    assert_close(
        model.deasc_sparse(0xFFFF_FFFF_FFFF_FFFE),
        -2.125,
        deasc_tol,
        "deasc_sparse(fffe)",
    );
    assert_eq!(model.deasc_sparse(777_777), 0.0);

    // S5: consonant-skeleton index (zero-heap iterator).
    let krsmd: Vec<&str> = model.consonant_skeleton_candidates("krsmd").collect();
    assert_eq!(krsmd, vec!["karşımda", "karışımda"]);
    let tmm: Vec<&str> = model.consonant_skeleton_candidates("tmm").collect();
    assert_eq!(tmm, vec!["tamam"]);
    let slm: Vec<&str> = model.consonant_skeleton_candidates("slm").collect();
    assert_eq!(slm, vec!["selam", "salam", "islam"]);
    assert_eq!(model.consonant_skeleton_candidates("zzzzz").count(), 0);

    // S6: split & merge maps.
    assert_eq!(model.lookup_split("tabiki"), Some("tabii ki"));
    assert_eq!(model.lookup_split("herkez"), Some("herkes"));
    assert_eq!(model.lookup_split("bişey"), Some("bir şey"));
    assert_eq!(model.lookup_split("bilinmeyen"), None);

    assert_eq!(model.lookup_merge("yardım", "sever"), Some("yardımsever"));
    assert_eq!(model.lookup_merge("her", "hangi"), Some("herhangi"));
    assert_eq!(model.lookup_merge("bir", "çok"), Some("birçok"));
    assert_eq!(model.lookup_merge("yardı", "msever"), None);
    assert_eq!(model.lookup_merge("sever", "yardım"), None);

    // S7: span-lattice normalizer perceptron dense + sparse.
    assert_eq!(model.norm_dense(), &[-1.0, 0.25, 2.5, 0.75]);
    let norm_tol = hdr.norm_scale + 1e-5;
    assert_close(model.norm_sparse(100), 3.0, norm_tol, "norm_sparse(100)");
    assert_close(model.norm_sparse(101), -1.5, norm_tol, "norm_sparse(101)");
    assert_close(
        model.norm_sparse(0x1111_2222_3333_4444),
        0.625,
        norm_tol,
        "norm_sparse(1111)",
    );
    assert_close(
        model.norm_sparse(0x8888_9999_AAAA_BBBB),
        -4.5,
        norm_tol,
        "norm_sparse(8888)",
    );
    assert_eq!(model.norm_sparse(424_242), 0.0);

    // LM facade sanity check.
    let lm = model.lm();
    assert!(lm.is_stopword("ve"));
    assert!(lm.is_foreign_keep("openai"));
    assert_eq!(lm.canonical_brand("openai"), Some("OpenAI"));
    assert_eq!(lm.unigram_logp("yokboylekelime"), hdr.uni_logp_min);
    assert_eq!(lm.sequence_score(&[]), 0.0);
    assert!(lm.sequence_score(&["ve", "ankara"]).is_finite());

    // Verify `from_static` and `from_file` paths agree identically.
    let leaked: &'static [u8] = Box::leak(bytes.clone().into_boxed_slice());
    let static_model = match NormalizationModel::from_static(leaked) {
        Ok(m) => m,
        Err(err) => panic!("from_static failed: {err}"),
    };
    assert_eq!(static_model.header(), model.header());
    assert_eq!(static_model.canonical_brand("openai"), Some("OpenAI"));
    assert_eq!(static_model.lookup_split("tabiki"), Some("tabii ki"));

    let tmp_path: PathBuf =
        std::env::temp_dir().join(format!("kokek_norm_roundtrip_{}.kkn1", std::process::id()));
    if let Err(err) = fs::write(&tmp_path, &bytes) {
        panic!("failed writing temp kkn1: {err}");
    }
    let file_model = match NormalizationModel::from_file(&tmp_path) {
        Ok(m) => m,
        Err(err) => {
            let _ = fs::remove_file(&tmp_path);
            panic!("from_file failed: {err}");
        }
    };
    let _ = fs::remove_file(&tmp_path);
    assert_eq!(file_model.header(), model.header());
    assert_eq!(
        file_model.lookup_merge("yardım", "sever"),
        Some("yardımsever")
    );
}

#[test]
fn build_kkn1_bytes_is_bit_deterministic_even_under_reordered_inputs() {
    let input1 = synthetic_input();
    let mut input2 = synthetic_input();
    input2.unigrams.reverse();
    input2.bigrams.reverse();
    input2.char_weights.reverse();
    input2.foreign_keep.reverse();
    input2.brands.reverse();
    input2.deasc_sparse.reverse();
    input2.consonant_skeletons.reverse();
    input2.splits.reverse();
    input2.merges.reverse();
    input2.norm_sparse.reverse();

    let bytes1 = match build_kkn1_bytes(&input1) {
        Ok(b) => b,
        Err(err) => panic!("build 1 failed: {err}"),
    };
    let bytes2 = match build_kkn1_bytes(&input1) {
        Ok(b) => b,
        Err(err) => panic!("build 2 failed: {err}"),
    };
    let bytes3 = match build_kkn1_bytes(&input2) {
        Ok(b) => b,
        Err(err) => panic!("build 3 failed: {err}"),
    };
    assert_eq!(bytes1, bytes2, "consecutive builds must be bit-identical");
    assert_eq!(
        bytes1, bytes3,
        "reordered input lists must produce bit-identical bytes"
    );
}

#[test]
fn rejects_all_corruption_and_mismatch_classes_with_typed_errors() {
    let valid = match build_kkn1_bytes(&synthetic_input()) {
        Ok(b) => b,
        Err(err) => panic!("build failed: {err}"),
    };

    // 1. Corrupted magic -> InvalidMagic.
    let mut bad_magic = valid.clone();
    bad_magic[0..4].copy_from_slice(b"BAD!");
    assert!(matches!(
        NormalizationModel::from_vec(bad_magic),
        Err(KokekError::InvalidMagic {
            expected: [b'K', b'K', b'N', b'1'],
            found: [b'B', b'A', b'D', b'!'],
        })
    ));

    // 2. Unsupported version 99 -> UnsupportedVersion.
    let mut bad_ver = valid.clone();
    bad_ver[4..6].copy_from_slice(&99u16.to_le_bytes());
    assert!(matches!(
        NormalizationModel::from_vec(bad_ver),
        Err(KokekError::UnsupportedVersion {
            format: "KKN1",
            found: 99,
            supported: KKN1_VERSION,
        })
    ));

    // 3. Flipped payload byte -> CorruptChecksum.
    let mut flipped = valid.clone();
    let payload_idx = KKN1_HEADER_LEN + 8;
    flipped[payload_idx] ^= 0x01;
    assert!(matches!(
        NormalizationModel::from_vec(flipped),
        Err(KokekError::CorruptChecksum { format: "KKN1", .. })
    ));

    // 4. Truncated header AND truncated section -> TruncatedData.
    assert!(matches!(
        NormalizationModel::from_vec(valid[..100].to_vec()),
        Err(KokekError::TruncatedData { format: "KKN1", .. })
    ));
    assert!(matches!(
        NormalizationModel::from_vec(valid[..valid.len() - 8].to_vec()),
        Err(KokekError::TruncatedData { format: "KKN1", .. })
    ));

    // 5a. Misaligned section offset (S0 off = 259) -> InvalidLayout.
    let mut misaligned = valid.clone();
    misaligned[160..164].copy_from_slice(&259u32.to_le_bytes());
    recompute_crc32(&mut misaligned);
    assert!(matches!(
        NormalizationModel::from_vec(misaligned),
        Err(KokekError::InvalidLayout { format: "KKN1", .. })
    ));

    // 5b. Out-of-bounds section (S7 len exceeds total_bytes) -> InvalidLayout.
    let mut oob = valid.clone();
    let s7_len_off = 160 + 7 * 8 + 4;
    oob[s7_len_off..s7_len_off + 4].copy_from_slice(&999_999u32.to_le_bytes());
    recompute_crc32(&mut oob);
    assert!(matches!(
        NormalizationModel::from_vec(oob),
        Err(KokekError::InvalidLayout { format: "KKN1", .. })
    ));

    // 5c. Non-zero unused section slot 8 -> InvalidLayout.
    let mut unused_slot = valid.clone();
    let s8_off = 160 + 8 * 8;
    unused_slot[s8_off..s8_off + 4].copy_from_slice(&256u32.to_le_bytes());
    unused_slot[s8_off + 4..s8_off + 8].copy_from_slice(&8u32.to_le_bytes());
    recompute_crc32(&mut unused_slot);
    assert!(matches!(
        NormalizationModel::from_vec(unused_slot),
        Err(KokekError::InvalidLayout { format: "KKN1", .. })
    ));

    // 6. Wrong schema hash (char / deasc / norm) -> SchemaMismatch.
    for (byte_off, expected_hash) in [
        (16usize, CHAR_SCHEMA_HASH),
        (24usize, DEASC_SCHEMA_HASH),
        (32usize, NORM_SCHEMA_HASH),
    ] {
        let mut wrong_schema = valid.clone();
        let bad_hash = expected_hash ^ 0x1;
        wrong_schema[byte_off..byte_off + 8].copy_from_slice(&bad_hash.to_le_bytes());
        recompute_crc32(&mut wrong_schema);
        assert!(matches!(
            NormalizationModel::from_vec(wrong_schema),
            Err(KokekError::SchemaMismatch {
                expected,
                found,
                ..
            }) if expected == expected_hash && found == bad_hash
        ));
    }
}

#[cfg(feature = "embedded-model")]
#[test]
fn embedded_bootstrap_model_attaches_and_serves_all_sections() {
    let model = NormalizationModel::embedded();
    let hdr = model.header();
    assert_eq!(hdr.version, KKN1_VERSION);
    assert_eq!(hdr.char_schema_hash, CHAR_SCHEMA_HASH);
    assert_eq!(hdr.deasc_schema_hash, DEASC_SCHEMA_HASH);
    assert_eq!(hdr.norm_schema_hash, NORM_SCHEMA_HASH);
    assert!(hdr.unigram_count > 0);
    assert!(hdr.bigram_count > 0);
    assert!(hdr.foreign_keep_count > 0);
    assert!(hdr.brand_count > 0);
    assert!(hdr.skeleton_count > 0);
    assert!(hdr.split_count > 0);
    assert!(hdr.merge_count > 0);
    assert!(!model.deasc_dense().is_empty());
    assert!(!model.norm_dense().is_empty());
    assert_eq!(model.canonical_brand("openai"), Some("OpenAI"));
    assert_eq!(model.lookup_split("tabiki"), Some("tabii ki"));
    assert_eq!(model.lookup_merge("yardım", "sever"), Some("yardımsever"));
    assert!(
        model
            .consonant_skeleton_candidates("krsmd")
            .any(|w| w == "karşımda")
    );
}

#[test]
fn empty_model_roundtrip_returns_clean_misses() {
    let bytes = match build_kkn1_bytes(&Kkn1BuildInput::default()) {
        Ok(b) => b,
        Err(err) => panic!("build empty failed: {err}"),
    };
    let model = match NormalizationModel::from_vec(bytes) {
        Ok(m) => m,
        Err(err) => panic!("from_vec empty failed: {err}"),
    };
    assert_eq!(model.unigram("ve"), None);
    assert_eq!(model.bigram_lift("a", "b"), -1.5);
    assert_eq!(model.char_weight(1), 0.0);
    assert_eq!(model.char_transition(0, 0), 0.0);
    assert!(!model.is_foreign_keep("openai"));
    assert_eq!(model.canonical_brand("openai"), None);
    assert!(model.deasc_dense().is_empty());
    assert_eq!(model.deasc_sparse(1), 0.0);
    assert_eq!(model.consonant_skeleton_candidates("krsmd").count(), 0);
    assert_eq!(model.lookup_split("tabiki"), None);
    assert_eq!(model.lookup_merge("a", "b"), None);
    assert!(model.norm_dense().is_empty());
    assert_eq!(model.norm_sparse(1), 0.0);
}

#[test]
fn multi_superblock_radix_tables_roundtrip() {
    let mut input = Kkn1BuildInput::default();
    // 2,500 entries forces radix_bits=12 (4096 buckets, 64 superblocks, non-zero sb_pad).
    for i in 0..2_500u32 {
        input.unigrams.push(UnigramInput {
            word: format!("kelime_{i}"),
            logp: -1.0 - ((i % 100) as f32) * 0.1,
            casing_role: CasingRole::new((i % 16) as u8, ((i / 16) % 16) as u8, 0, 0).raw(),
        });
        input.bigrams.push(BigramInput {
            prev: format!("sol_{i}"),
            curr: format!("sag_{i}"),
            lift: (((i % 201) as f32) - 100.0) * 0.05,
        });
        input
            .deasc_sparse
            .push((u64::from(i) + 1, (((i % 101) as f32) - 50.0) * 0.1));
    }

    let bytes = match build_kkn1_bytes(&input) {
        Ok(b) => b,
        Err(err) => panic!("build large failed: {err}"),
    };
    if let Err(err) = verify_kkn1_bytes(&bytes) {
        panic!("verify large failed: {err}");
    }
    let model = match NormalizationModel::from_vec(bytes) {
        Ok(m) => m,
        Err(err) => panic!("from_vec large failed: {err}"),
    };

    let hdr = model.header();
    let uni_tol = (hdr.uni_logp_max - hdr.uni_logp_min) / 255.0 + 1e-4;
    let bi_tol = hdr.bi_scale + 1e-5;
    let deasc_tol = hdr.deasc_scale + 1e-5;

    for i in 0..2_500u32 {
        let w = format!("kelime_{i}");
        let expected_lp = -1.0 - ((i % 100) as f32) * 0.1;
        let Some((lp, role)) = model.unigram(&w) else {
            panic!("missing unigram {w}");
        };
        assert_close(lp, expected_lp, uni_tol, &w);
        assert_eq!(role.lower_bucket(), (i % 16) as u8);
        assert_eq!(role.title_bucket(), ((i / 16) % 16) as u8);

        let lift = model.bigram_lift(&format!("sol_{i}"), &format!("sag_{i}"));
        let expected_lift = (((i % 201) as f32) - 100.0) * 0.05;
        assert_close(lift, expected_lift, bi_tol, "bigram_lift");

        let dw = model.deasc_sparse(u64::from(i) + 1);
        let expected_dw = (((i % 101) as f32) - 50.0) * 0.1;
        assert_close(dw, expected_dw, deasc_tol, "deasc_sparse");
    }
    assert_eq!(model.unigram("kelime_99999"), None);
    assert_eq!(
        model.bigram_lift("sol_99999", "sag_99999"),
        hdr.bi_missing_penalty
    );
    assert_eq!(model.deasc_sparse(999_999), 0.0);
}

#[test]
fn internal_section_corruption_and_compiler_verifier_parity() {
    let valid = match build_kkn1_bytes(&synthetic_input()) {
        Ok(b) => b,
        Err(err) => panic!("build failed: {err}"),
    };
    let hdr = match verify_kkn1_bytes(&valid) {
        Ok(h) => h,
        Err(err) => panic!("verify failed: {err}"),
    };

    // Non-zero reserved byte in header.
    let mut bad_res = valid.clone();
    bad_res[130] = 0xAA;
    recompute_crc32(&mut bad_res);
    assert!(matches!(
        NormalizationModel::from_vec(bad_res.clone()),
        Err(KokekError::InvalidLayout { format: "KKN1", .. })
    ));
    assert!(verify_kkn1_bytes(&bad_res).is_err());

    // Invalid radix_bits (17 > 16) in S0.
    let mut bad_radix = valid.clone();
    let s0_off = hdr.sections[0].0 as usize;
    bad_radix[s0_off + 4] = 17;
    recompute_crc32(&mut bad_radix);
    assert!(matches!(
        NormalizationModel::from_vec(bad_radix.clone()),
        Err(KokekError::InvalidLayout { format: "KKN1", .. })
    ));
    assert!(verify_kkn1_bytes(&bad_radix).is_err());

    // NaN transition weight in S2.
    let mut bad_nan = valid.clone();
    let s2_off = hdr.sections[2].0 as usize;
    bad_nan[s2_off..s2_off + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    recompute_crc32(&mut bad_nan);
    assert!(matches!(
        NormalizationModel::from_vec(bad_nan.clone()),
        Err(KokekError::InvalidLayout { format: "KKN1", .. })
    ));
    assert!(verify_kkn1_bytes(&bad_nan).is_err());

    // Overlapping section descriptors (S1 offset < S0 end).
    let mut overlap = valid.clone();
    overlap[168..172].copy_from_slice(&(hdr.sections[0].0).to_le_bytes());
    recompute_crc32(&mut overlap);
    assert!(matches!(
        NormalizationModel::from_vec(overlap.clone()),
        Err(KokekError::InvalidLayout { format: "KKN1", .. })
    ));
    assert!(verify_kkn1_bytes(&overlap).is_err());
}

#[test]
fn rejects_u32_max_section_counts_without_overflow() {
    let valid = match build_kkn1_bytes(&synthetic_input()) {
        Ok(b) => b,
        Err(err) => panic!("build failed: {err}"),
    };
    let hdr = match verify_kkn1_bytes(&valid) {
        Ok(h) => h,
        Err(err) => panic!("verify failed: {err}"),
    };

    let s3_off = hdr.sections[3].0 as usize;
    let s5_off = hdr.sections[5].0 as usize;
    let s6_off = hdr.sections[6].0 as usize;

    let cases: &[(&str, usize, usize)] = &[
        ("S3 foreign_keep_count", 80, s3_off),
        ("S3 brand_count", 84, s3_off + 4),
        ("S5 skeleton_target_count", 100, s5_off + 4),
        ("S6 split_count", 104, s6_off),
        ("S6 merge_count", 108, s6_off + 4),
    ];

    for &(label, hdr_off, sub_off) in cases {
        let mut forged = valid.clone();
        forged[hdr_off..hdr_off + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        forged[sub_off..sub_off + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        recompute_crc32(&mut forged);

        assert!(
            matches!(
                NormalizationModel::from_vec(forged.clone()),
                Err(KokekError::InvalidLayout { format: "KKN1", .. })
            ),
            "{label}: NormalizationModel::from_vec must reject u32::MAX count with InvalidLayout"
        );
        assert!(
            matches!(
                verify_kkn1_bytes(&forged),
                Err(CompilerError::InvalidLayout { format: "KKN1", .. })
            ),
            "{label}: verify_kkn1_bytes must reject u32::MAX count with InvalidLayout"
        );
    }
}

#[test]
fn rejects_overflowing_unigram_logp_span() {
    let mut bad_input = synthetic_input();
    bad_input.uni_logp_min = -f32::MAX;
    bad_input.uni_logp_max = f32::MAX;
    assert!(matches!(
        build_kkn1_bytes(&bad_input),
        Err(CompilerError::InvalidLayout { format: "KKN1", .. })
    ));

    let mut forged = match build_kkn1_bytes(&synthetic_input()) {
        Ok(b) => b,
        Err(err) => panic!("build failed: {err}"),
    };
    forged[40..44].copy_from_slice(&(-f32::MAX).to_le_bytes());
    forged[44..48].copy_from_slice(&f32::MAX.to_le_bytes());
    recompute_crc32(&mut forged);

    assert!(matches!(
        NormalizationModel::from_vec(forged.clone()),
        Err(KokekError::InvalidLayout { format: "KKN1", .. })
    ));
    assert!(matches!(
        verify_kkn1_bytes(&forged),
        Err(CompilerError::InvalidLayout { format: "KKN1", .. })
    ));
}

#[test]
fn rejects_s6_merge_key_with_empty_side() {
    let mut input = Kkn1BuildInput::default();
    input.merges.push(("ab".into(), "cd".into(), "abcd".into()));
    let valid = match build_kkn1_bytes(&input) {
        Ok(b) => b,
        Err(err) => panic!("build failed: {err}"),
    };
    let hdr = match verify_kkn1_bytes(&valid) {
        Ok(h) => h,
        Err(err) => panic!("verify failed: {err}"),
    };
    let s6_off = hdr.sections[6].0 as usize;
    // 32-byte sub-header + 4 (split_key_offs) + 4 (split_val_offs) + 8 (merge_key_offs) + 8 (merge_val_offs)
    let merge_key_pool_off = s6_off + 32 + 4 + 4 + 8 + 8;
    assert_eq!(
        &valid[merge_key_pool_off..merge_key_pool_off + 5],
        b"ab\0cd"
    );

    for (label, bad_key) in [("leading NUL", b"\0abcd"), ("trailing NUL", b"abcd\0")] {
        let mut forged = valid.clone();
        forged[merge_key_pool_off..merge_key_pool_off + 5].copy_from_slice(bad_key);
        recompute_crc32(&mut forged);

        assert!(
            matches!(
                NormalizationModel::from_vec(forged.clone()),
                Err(KokekError::InvalidLayout { format: "KKN1", .. })
            ),
            "{label}: NormalizationModel::from_vec must reject empty merge-key side"
        );
        assert!(
            matches!(
                verify_kkn1_bytes(&forged),
                Err(CompilerError::InvalidLayout { format: "KKN1", .. })
            ),
            "{label}: verify_kkn1_bytes must reject empty merge-key side"
        );
    }
}
