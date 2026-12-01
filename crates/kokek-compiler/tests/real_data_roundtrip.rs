//! Comprehensive end-to-end verification of `kokek-compiler` against the real `data/zemberek/*`
//! dictionaries, real `data/{secim,lemma,upos}.bin` models, and live `kokek-core` runtime state.
//!
//! All compiled artifacts stay strictly in memory or `std::env::temp_dir()`; `data/**` is never
//! modified.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use kokek_compiler::CompilerError;
use kokek_compiler::dict_parser::{
    FLAG_AORIST_A, FLAG_AORIST_I, FLAG_CAUSATIVE_T, FLAG_COMPOUND_P3SG, FLAG_DOUBLING,
    FLAG_IMPLICIT_PLURAL, FLAG_INVERSE_HARMONY, FLAG_LAST_VOWEL_DROP, FLAG_PASSIVE_IN,
    FLAG_PROGRESSIVE_VOWEL_DROP, FLAG_TIME, FLAG_VOICING, POS_ABBREVIATION, POS_ADJECTIVE,
    POS_ADVERB, POS_CONJUNCTION, POS_DETERMINER, POS_DUPLICATOR, POS_INTERJECTION, POS_NOUN,
    POS_NUMERAL, POS_POSTPOSITION, POS_PRONOUN_DEMONSTRATIVE, POS_PRONOUN_OTHER,
    POS_PRONOUN_PERSONAL, POS_PRONOUN_QUANTIFIER, POS_PRONOUN_QUESTION, POS_PRONOUN_REFLEXIVE,
    POS_PROPER_NOUN, POS_QUESTION, POS_VERB, VOWEL_REQ_CONSONANT, VOWEL_REQ_NONE, VOWEL_REQ_VOWEL,
    VSTEM_DE_YE, VSTEM_DEGIL, VSTEM_DI_YI, VSTEM_DROP_BASE, VSTEM_DROP_MOD, VSTEM_IMEK, VSTEM_IYOR,
    VSTEM_NONE, VSTEM_NOUN_DROP, VSTEM_ROOT, parse_abbreviations,
};
use kokek_compiler::hash::{
    ANALYSIS_SCHEMA_HASH, ANALYSIS_SCHEMA_HASH_V2, LEMMA_SCHEMA_HASH, UPOS_SCHEMA_HASH, hex_sha256,
    sha256,
};
use kokek_compiler::kkl1::{
    FLAG_INCLUDES_CORPUS_PROPER, KKL1_HEADER_SIZE, KKL1_MAGIC, KKL1_VERSION, Kkl1Options,
    Kkl1Reader, SEC_A_PREFIX2, SEC_A_TARGETS, SEC_A_TGT_START_2L, SEC_ABBREVIATIONS,
    SEC_EXTRA_ATTRS, SEC_EXTRA_COMP, SEC_EXTRA_HAM, SEC_EXTRA_PRON, SEC_EXTRA_VSTEM, SEC_G_PREFIX2,
    SEC_G_REC_START_2L, SEC_G_RECORDS, SEC_G_STR_OFF_2L, SEC_ROOT_FLAGS, SEC_ROOT_POS,
    SEC_ROOT_STEM_ID, SEC_STRING_POOL, encode_kkl1_from_dir,
};
use kokek_compiler::kkm1::{
    KKM1_MAGIC, KKM1_SCALAR_REL_OFF, Kkm1ScalarReader, Kkm1UposReader, ModelKind, QuantType,
    encode_kkm1, parse_legacy_bin, verify_scalar_quant_accuracy, verify_upos_quant_accuracy,
};
use kokek_core::disambig::{Model, UposModel};
use kokek_core::lexicon::{FiilGovde, Kok, Sozluk};
use kokek_core::types::{Pos, PronounKind};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn tur_to_pos(t: Pos) -> u8 {
    match t {
        Pos::Noun => POS_NOUN,
        Pos::ProperNoun => POS_PROPER_NOUN,
        Pos::Abbreviation => POS_ABBREVIATION,
        Pos::Pronoun(PronounKind::Personal) => POS_PRONOUN_PERSONAL,
        Pos::Verb => POS_VERB,
        Pos::Adjective => POS_ADJECTIVE,
        Pos::Numeral => POS_NUMERAL,
        Pos::Adverb => POS_ADVERB,
        Pos::Postposition => POS_POSTPOSITION,
        Pos::Question => POS_QUESTION,
        Pos::Conjunction => POS_CONJUNCTION,
        Pos::Interjection => POS_INTERJECTION,
        Pos::Determiner => POS_DETERMINER,
        Pos::Duplicator => POS_DUPLICATOR,
        Pos::Pronoun(PronounKind::Demonstrative) => POS_PRONOUN_DEMONSTRATIVE,
        Pos::Pronoun(PronounKind::Reflexive) => POS_PRONOUN_REFLEXIVE,
        Pos::Pronoun(PronounKind::Question) => POS_PRONOUN_QUESTION,
        Pos::Pronoun(PronounKind::Quantifier) => POS_PRONOUN_QUANTIFIER,
        Pos::Pronoun(PronounKind::Other) => POS_PRONOUN_OTHER,
    }
}

fn fiil_to_code(f: FiilGovde) -> u8 {
    match f {
        FiilGovde::Yok => VSTEM_NONE,
        FiilGovde::Kok => VSTEM_ROOT,
        FiilGovde::Iyor => VSTEM_IYOR,
        FiilGovde::DusmeAsil => VSTEM_DROP_BASE,
        FiilGovde::DusmeDegisik => VSTEM_DROP_MOD,
        FiilGovde::DeYe => VSTEM_DE_YE,
        FiilGovde::DiYi => VSTEM_DI_YI,
        FiilGovde::Imek => VSTEM_IMEK,
        FiilGovde::Degil => VSTEM_DEGIL,
        FiilGovde::UnluDusmus => VSTEM_NOUN_DROP,
    }
}

fn kok_low_flags(k: &Kok) -> u16 {
    let mut fl = 0u16;
    if k.oz.yumusama {
        fl |= FLAG_VOICING;
    }
    if k.oz.dusme {
        fl |= FLAG_LAST_VOWEL_DROP;
    }
    if k.oz.ikizlesme {
        fl |= FLAG_DOUBLING;
    }
    if k.oz.ters_uyum {
        fl |= FLAG_INVERSE_HARMONY;
    }
    if k.oz.ortuk_cogul {
        fl |= FLAG_IMPLICIT_PLURAL;
    }
    if k.oz.bilesik {
        fl |= FLAG_COMPOUND_P3SG;
    }
    if k.oz.aorist_a {
        fl |= FLAG_AORIST_A;
    }
    if k.oz.aorist_i {
        fl |= FLAG_AORIST_I;
    }
    if k.oz.ilerleyen_dusme {
        fl |= FLAG_PROGRESSIVE_VOWEL_DROP;
    }
    if k.oz.edilgen_in {
        fl |= FLAG_PASSIVE_IN;
    }
    if k.oz.ettirgen_t {
        fl |= FLAG_CAUSATIVE_T;
    }
    if k.zaman {
        fl |= FLAG_TIME;
    }
    fl
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct CanonicalRootKey {
    kok: String,
    ham: String,
    okunuslar: Vec<String>,
    pos: u8,
    low_flags: u16,
    ext_flags: u16,
    bilesik_kok: Option<String>,
    verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct CanonicalStemRec {
    root: CanonicalRootKey,
    vowel_req: u8,
    modified_pronoun: bool,
    compound_stem: bool,
    verb_stem_kind: u8,
}

#[test]
fn kkl1_full_compile_matches_spec_bytes_and_live_kokek_core_100_percent() {
    let zdir = workspace_root().join("data/zemberek");
    let built = encode_kkl1_from_dir(&zdir, Kkl1Options::default()).expect("compile KKL1");
    let built2 = encode_kkl1_from_dir(&zdir, Kkl1Options::default()).expect("deterministic KKL1");
    assert_eq!(
        built.bytes, built2.bytes,
        "KKL1 build must be deterministic"
    );

    // 1. Exact byte-level conformance to docs/specs/binary-formats.md §3.1 & §3.2 (`KKL2` v2).
    assert_eq!(built.bytes.len(), 1_828_200);
    assert_eq!(built.bytes.len() % 8, 0);
    assert_eq!(&built.bytes[0..4], &KKL1_MAGIC);

    let h = built.header;
    assert_eq!(h.version, KKL1_VERSION);
    assert_eq!(h.version, 2);
    assert_eq!(h.flags, FLAG_INCLUDES_CORPUS_PROPER);
    assert_eq!(h.root_count, 67_465);
    assert_eq!(h.verified_root_count, 40_815);
    assert_eq!(h.stem_count, 69_065);
    assert_eq!(h.stem_record_count, 74_917);
    assert_eq!(h.ascii_stem_count, 23_983);
    assert_eq!(h.ascii_target_count, 24_511);
    assert_eq!(h.abbr_count, 193);
    assert_eq!(h.extra_ham_count, 1_441);
    assert_eq!(h.extra_pron_count, 2_197);
    assert_eq!(h.extra_comp_count, 928);
    assert_eq!(h.extra_vstem_count, 4_641);
    assert_eq!(h.extra_attr_count, 410);

    let expected_sections: [(usize, u32, u32); 17] = [
        (SEC_STRING_POOL, 208, 523_928),
        (SEC_G_PREFIX2, 524_136, 5_284),
        (SEC_G_STR_OFF_2L, 529_420, 139_214),
        (SEC_G_REC_START_2L, 668_636, 139_214),
        (SEC_G_RECORDS, 807_852, 299_668),
        (SEC_A_PREFIX2, 1_107_520, 5_284),
        (SEC_A_TGT_START_2L, 1_112_804, 48_346),
        (SEC_A_TARGETS, 1_161_152, 98_044),
        (SEC_ROOT_STEM_ID, 1_259_196, 269_860),
        (SEC_ROOT_FLAGS, 1_529_056, 134_930),
        (SEC_ROOT_POS, 1_663_988, 67_465),
        (SEC_EXTRA_HAM, 1_731_456, 17_292),
        (SEC_EXTRA_PRON, 1_748_748, 26_364),
        (SEC_EXTRA_COMP, 1_775_112, 11_136),
        (SEC_EXTRA_VSTEM, 1_786_248, 37_128),
        (SEC_ABBREVIATIONS, 1_823_376, 1_544),
        (SEC_EXTRA_ATTRS, 1_824_920, 3_280),
    ];
    for (idx, exp_off, exp_len) in expected_sections {
        assert_eq!(
            h.sections[idx],
            (exp_off, exp_len),
            "section {idx} mismatch"
        );
    }

    // 2. Full validating zero-copy decode.
    let reader = Kkl1Reader::from_bytes(&built.bytes).expect("validate KKL1");
    assert_eq!(reader.header(), h);

    // 3. 100% lossless parity against live `kokek_core::lexicon::Sozluk::yukle()`.
    let live = Sozluk::yukle();
    assert_eq!(live.kokler.len(), h.root_count as usize);
    assert_eq!(
        live.derlem_ozel_araligi.start,
        h.verified_root_count as usize
    );
    assert_eq!(live.derlem_ozel_araligi.end, h.root_count as usize);
    assert_eq!(live.govdeler.len(), h.stem_count as usize);
    assert_eq!(live.ascii_govdeler.len(), h.ascii_stem_count as usize);

    // 3a. Exact multiset equality of all 67,465 roots (including verified tier, all 12 flags,
    //     all 14 ExtRootFlags, and full multi-pronunciation lists).
    let mut live_roots: BTreeSet<CanonicalRootKey> = BTreeSet::new();
    for (i, k) in live.kokler.iter().enumerate() {
        let key = CanonicalRootKey {
            kok: k.kok.clone(),
            ham: k.ham.clone(),
            okunuslar: k.pronunciations().map(str::to_string).collect(),
            pos: tur_to_pos(k.tur),
            low_flags: kok_low_flags(k),
            ext_flags: k.ext_flags.bits(),
            bilesik_kok: k.bilesik_kok.clone(),
            verified: !live.derlem_ozel_araligi.contains(&i),
        };
        assert!(live_roots.insert(key));
    }
    let mut kkl_roots: BTreeSet<CanonicalRootKey> = BTreeSet::new();
    for rid in 0..h.root_count {
        let key = CanonicalRootKey {
            kok: reader.root_kok(rid).expect("kok").to_string(),
            ham: reader.root_ham(rid).expect("ham").to_string(),
            okunuslar: reader
                .root_pronunciations(rid)
                .map(str::to_string)
                .collect(),
            pos: reader.root_pos_raw(rid).expect("pos"),
            low_flags: reader.root_flags(rid).expect("flags") & 0x0FFF,
            ext_flags: reader.root_ext_flags(rid),
            bilesik_kok: reader.root_compound(rid).map(str::to_string),
            verified: rid < h.verified_root_count,
        };
        assert!(kkl_roots.insert(key));
    }
    assert_eq!(live_roots, kkl_roots, "all 67,465 roots must match 100%");

    // 3b. Exact parity of all 69,065 surface stems & 74,917 StemRecords.
    let mut total_recs = 0usize;
    for (surface, live_gs) in &live.govdeler {
        let sid = reader
            .get_stem_id(surface)
            .unwrap_or_else(|| panic!("missing stem {surface:?} in KKL1"));
        assert_eq!(reader.stem_str(sid), Some(surface.as_str()));

        let mut exp_set: BTreeSet<CanonicalStemRec> = BTreeSet::new();
        for g in live_gs {
            let k = &live.kokler[g.kok];
            let vreq = match g.unlu_ister {
                None => VOWEL_REQ_NONE,
                Some(false) => VOWEL_REQ_CONSONANT,
                Some(true) => VOWEL_REQ_VOWEL,
            };
            exp_set.insert(CanonicalStemRec {
                root: CanonicalRootKey {
                    kok: k.kok.clone(),
                    ham: k.ham.clone(),
                    okunuslar: k.pronunciations().map(str::to_string).collect(),
                    pos: tur_to_pos(k.tur),
                    low_flags: kok_low_flags(k),
                    ext_flags: k.ext_flags.bits(),
                    bilesik_kok: k.bilesik_kok.clone(),
                    verified: !live.derlem_ozel_araligi.contains(&g.kok),
                },
                vowel_req: vreq,
                modified_pronoun: g.degisik_zamir,
                compound_stem: g.bilesik_govde,
                verb_stem_kind: fiil_to_code(g.fiil),
            });
        }

        let mut got_set: BTreeSet<CanonicalStemRec> = BTreeSet::new();
        for rec in reader.stem_records(sid) {
            total_recs += 1;
            let rid = rec.root_id();
            got_set.insert(CanonicalStemRec {
                root: CanonicalRootKey {
                    kok: reader.root_kok(rid).expect("kok").to_string(),
                    ham: reader.root_ham(rid).expect("ham").to_string(),
                    okunuslar: reader
                        .root_pronunciations(rid)
                        .map(str::to_string)
                        .collect(),
                    pos: reader.root_pos_raw(rid).expect("pos"),
                    low_flags: reader.root_flags(rid).expect("flags") & 0x0FFF,
                    ext_flags: reader.root_ext_flags(rid),
                    bilesik_kok: reader.root_compound(rid).map(str::to_string),
                    verified: rid < h.verified_root_count,
                },
                vowel_req: rec.vowel_req(),
                modified_pronoun: rec.modified_pronoun(),
                compound_stem: rec.compound_stem(),
                verb_stem_kind: rec.verb_stem_kind(),
            });
        }
        assert_eq!(got_set, exp_set, "stem records mismatch for {surface:?}");
    }
    assert_eq!(total_recs, 74_917);

    // 3c. Galloping `prefixes_of` matches exact prefix lookup on sampled stems + inflected words.
    for word in [
        "kitaplarımızdan",
        "gözlüğüm",
        "kurumsallaştırdık",
        "evdekiler",
        "başkanlıktan",
        "okuyamadım",
        "öğrencilerimiz",
        "ağaçtan",
        "ışıkta",
        "şirketlerden",
        "türkiye",
    ] {
        let mut got_prefs = Vec::new();
        reader.prefixes_of(word, |s, sid| {
            assert_eq!(reader.stem_str(sid), Some(s));
            got_prefs.push(s.to_string());
        });
        let mut exp_prefs = Vec::new();
        for (idx, ch) in word.char_indices() {
            let p = &word[..idx + ch.len_utf8()];
            if live.govdeler.contains_key(p) {
                exp_prefs.push(p.to_string());
            }
        }
        assert_eq!(got_prefs, exp_prefs, "prefixes_of mismatch for {word:?}");
    }

    // 3d. Exact parity of all 23,924 ASCII-folded stem keys -> 24,450 target stems.
    let mut total_ascii_targets = 0usize;
    for (ascii_key, live_targets) in &live.ascii_govdeler {
        let got_sids = reader
            .ascii_target_stems(ascii_key)
            .unwrap_or_else(|| panic!("missing ASCII key {ascii_key:?}"));
        total_ascii_targets += got_sids.len();
        let got_strs: BTreeSet<&str> = got_sids
            .iter()
            .map(|&sid| reader.stem_str(sid).expect("target stem"))
            .collect();
        let exp_strs: BTreeSet<&str> = live_targets.iter().map(String::as_str).collect();
        assert_eq!(
            got_strs, exp_strs,
            "ASCII targets mismatch for {ascii_key:?}"
        );
    }
    assert_eq!(total_ascii_targets, 24_511);

    // 3e. Exact parity of verified root POS bitmasks (`sozluk_kok_turleri`) on all stems.
    let mut exp_pos_masks: HashMap<&str, u32> = HashMap::new();
    for k in &live.kokler[..live.derlem_ozel_araligi.start] {
        *exp_pos_masks.entry(k.kok.as_str()).or_insert(0) |= 1u32 << tur_to_pos(k.tur);
    }
    for surface in live.govdeler.keys() {
        let exp = exp_pos_masks.get(surface.as_str()).copied().unwrap_or(0);
        let got = reader.verified_root_pos_mask(surface);
        assert_eq!(got, exp, "verified_root_pos_mask mismatch for {surface:?}");
    }

    // 3f. Exact parity of stem-base overrides (`govde_taban_haritasi`) on all (kok, pos) pairs.
    let mut live_unlu: Vec<Option<String>> = vec![None; live.kokler.len()];
    for (surface, gs) in &live.govdeler {
        for g in gs {
            if g.unlu_ister == Some(true) && !matches!(g.fiil, FiilGovde::DusmeDegisik) {
                live_unlu[g.kok] = Some(surface.clone());
            }
        }
    }
    type StemBaseMap<'a> = BTreeMap<(&'a str, u8), (Option<&'a str>, Option<&'a str>)>;
    let mut exp_taban: StemBaseMap<'_> = BTreeMap::new();
    for (idx, k) in live.kokler.iter().enumerate() {
        if k.bilesik_kok.is_some() || live_unlu[idx].is_some() {
            exp_taban
                .entry((k.kok.as_str(), tur_to_pos(k.tur)))
                .or_insert((k.bilesik_kok.as_deref(), live_unlu[idx].as_deref()));
        }
    }
    let all_pairs: BTreeSet<(&str, u8)> = live
        .kokler
        .iter()
        .map(|k| (k.kok.as_str(), tur_to_pos(k.tur)))
        .collect();
    assert!(all_pairs.len() > 66_500);
    for (kok, pos) in all_pairs {
        let exp = exp_taban.get(&(kok, pos)).copied();
        let got = reader.stem_base(kok, pos);
        assert_eq!(got, exp, "stem_base mismatch for ({kok:?}, {pos})");
    }

    // 3g. Exact parity of all 193 tokenizer abbreviations.
    let abbr_txt = fs::read_to_string(zdir.join("noktali-kisaltmalar.txt")).expect("abbr txt");
    let master_txt = fs::read_to_string(zdir.join("master-dictionary.dict")).expect("master dict");
    let exp_abbrs = parse_abbreviations(&abbr_txt, &master_txt);
    assert_eq!(exp_abbrs.len(), 193);
    assert!(exp_abbrs.iter().filter(|(_, c)| *c).count() >= 46);
    for (abbr, collides) in &exp_abbrs {
        assert_eq!(
            reader.lookup_abbreviation(abbr),
            Some(*collides),
            "abbr mismatch for {abbr:?}"
        );
    }
    assert_eq!(reader.lookup_abbreviation("Dr"), Some(false));
    assert_eq!(reader.lookup_abbreviation("bul"), Some(true));
    assert_eq!(reader.lookup_abbreviation("kitap"), None);
}

#[test]
fn kkl1_slim_mode_clears_corpus_flag_and_validates() {
    let zdir = workspace_root().join("data/zemberek");
    let slim = encode_kkl1_from_dir(
        &zdir,
        Kkl1Options {
            include_corpus_proper: false,
        },
    )
    .expect("compile slim KKL1");
    let reader = Kkl1Reader::from_bytes(&slim.bytes).expect("validate slim KKL1");
    let h = reader.header();
    assert_eq!(h.version, 2);
    assert_eq!(h.flags, 0);
    assert_eq!(h.root_count, 40_815);
    assert_eq!(h.verified_root_count, 40_815);
    assert_eq!(h.stem_count, 43_319);
    assert_eq!(h.stem_record_count, 48_254);
    assert_eq!(h.ascii_stem_count, 18_480);
    assert_eq!(h.ascii_target_count, 18_888);
    assert_eq!(h.abbr_count, 193);
    assert_eq!(h.extra_attr_count, 401);
    assert_eq!(slim.bytes.len(), 1_209_400);
    assert_eq!(slim.bytes.len() % 8, 0);
}

#[test]
fn kkl1_reader_rejects_corrupted_and_malformed_inputs() {
    let zdir = workspace_root().join("data/zemberek");
    let built = encode_kkl1_from_dir(
        &zdir,
        Kkl1Options {
            include_corpus_proper: false,
        },
    )
    .expect("slim KKL1");

    // Truncated header.
    assert!(matches!(
        Kkl1Reader::from_bytes(&built.bytes[..KKL1_HEADER_SIZE - 1]),
        Err(CompilerError::TruncatedData { format: "KKL1", .. })
    ));

    // Invalid magic.
    let mut bad_magic = built.bytes.clone();
    bad_magic[0..4].copy_from_slice(b"BAD!");
    assert!(matches!(
        Kkl1Reader::from_bytes(&bad_magic),
        Err(CompilerError::InvalidMagic { .. })
    ));

    // Unsupported version (v1 rejected by v2 reader).
    let mut bad_ver = built.bytes.clone();
    bad_ver[4..6].copy_from_slice(&1u16.to_le_bytes());
    assert!(matches!(
        Kkl1Reader::from_bytes(&bad_ver),
        Err(CompilerError::UnsupportedVersion {
            format: "KKL1",
            found: 1,
            supported: 2
        })
    ));

    // Corrupt CRC-32.
    let mut bad_crc = built.bytes.clone();
    bad_crc[300] ^= 0xFF;
    assert!(matches!(
        Kkl1Reader::from_bytes(&bad_crc),
        Err(CompilerError::CorruptChecksum { format: "KKL1", .. })
    ));

    // Unknown flags.
    let mut bad_flags = built.bytes.clone();
    bad_flags[6..8].copy_from_slice(&0x0002u16.to_le_bytes());
    assert!(matches!(
        Kkl1Reader::from_bytes(&bad_flags),
        Err(CompilerError::InvalidLayout { format: "KKL1", .. })
    ));
}

#[test]
fn kkm1_real_models_match_sha256_spec_bytes_quant_bounds_and_live_lookups() {
    let data_dir = workspace_root().join("data");

    // 0. Cross-check pure-Rust SHA-256 against data/MODELLER.sha256.
    let manifest = fs::read_to_string(data_dir.join("MODELLER.sha256")).expect("MODELLER.sha256");
    for line in manifest.lines().filter(|l| !l.trim().is_empty()) {
        let mut parts = line.split_whitespace();
        let exp_hex = parts.next().expect("hash");
        let rel_path = parts.next().expect("path");
        let raw = fs::read(workspace_root().join(rel_path)).expect("read model bin");
        assert_eq!(
            hex_sha256(&sha256(&raw)),
            exp_hex,
            "SHA-256 mismatch for {rel_path}"
        );
    }

    // 1. Scalar models: secim.bin -> secim.kkm1, lemma.bin -> lemma.kkm1.
    assert_eq!(
        ANALYSIS_SCHEMA_HASH,
        kokek_core::disambig::ANALYSIS_SCHEMA_HASH
    );
    assert_eq!(
        ANALYSIS_SCHEMA_HASH_V2,
        kokek_core::disambig::ANALYSIS_SCHEMA_HASH_V2
    );
    assert_ne!(ANALYSIS_SCHEMA_HASH, ANALYSIS_SCHEMA_HASH_V2);
    for (filename, kind, schema, exp_entries, exp_raw_i16, max_err_bound) in [
        (
            "secim.bin",
            ModelKind::Analysis,
            ANALYSIS_SCHEMA_HASH,
            166_125u32,
            1_464_208usize,
            5.0e-4f64,
        ),
        (
            "lemma.bin",
            ModelKind::Lemma,
            LEMMA_SCHEMA_HASH,
            60_695u32,
            620_768usize,
            7.0e-4f64,
        ),
    ] {
        let raw = fs::read(data_dir.join(filename)).expect("read legacy bin");
        let entries = parse_legacy_bin(&raw).expect("parse legacy bin");
        assert_eq!(entries.len(), exp_entries as usize);
        let live_model = Model::baytlardan(&raw);

        // I16Linear encoding & byte-exact checks.
        let built_i16 =
            encode_kkm1(&entries, kind, QuantType::I16Linear, schema).expect("encode i16 KKM1");
        assert_eq!(&built_i16.bytes[0..4], &KKM1_MAGIC);
        assert_eq!(built_i16.bytes.len(), exp_raw_i16, "{filename} i16 size");
        assert_eq!(built_i16.bytes.len() % 8, 0);
        assert_eq!(built_i16.header.entry_count, exp_entries);
        assert_eq!(built_i16.header.table_capacity, 65_536);
        assert_eq!(built_i16.stats.zero_collapsed, 0);
        assert!(
            built_i16.stats.max_abs_err <= max_err_bound,
            "{filename} max_abs_err={} > {max_err_bound}",
            built_i16.stats.max_abs_err
        );

        let reader =
            Kkm1ScalarReader::from_bytes(&built_i16.bytes, kind, schema).expect("validate KKM1");
        let half_step = f64::from(reader.header().scale) * 0.5;
        for &(k, w) in &entries {
            let live_w = *live_model.agirlik.get(&k).expect("live key");
            assert_eq!(live_w.to_bits(), w.to_bits());
            let q = reader.get_quantized(k);
            let dq_f64 = f64::from(q) * f64::from(reader.header().scale);
            assert!(
                (dq_f64 - f64::from(w)).abs() <= half_step + 1e-9,
                "{filename} key 0x{k:016x}: w={w}, dq_f64={dq_f64}, half_step={half_step}"
            );
            let got = reader.get(k);
            let f32_tol = half_step + f64::from(w.abs()) * f64::from(f32::EPSILON) + 1e-7;
            assert!(
                (f64::from(got) - f64::from(w)).abs() <= f32_tol,
                "{filename} key 0x{k:016x}: w={w}, got={got}, f32_tol={f32_tol}"
            );
        }
        // Synthetic miss keys return exact 0.0.
        for i in 1u64..=10_000 {
            let mk = i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            if !live_model.agirlik.contains_key(&mk) {
                assert_eq!(reader.get(mk), 0.0);
                assert_eq!(reader.get_quantized(mk), 0);
            }
        }

        // F32 encoding returns bit-for-bit exact weights.
        let built_f32 =
            encode_kkm1(&entries, kind, QuantType::F32, schema).expect("encode f32 KKM1");
        assert_eq!(built_f32.bytes.len() % 8, 0);
        let reader_f32 =
            Kkm1ScalarReader::from_bytes(&built_f32.bytes, kind, schema).expect("validate f32");
        for &(k, w) in entries.iter().step_by(17) {
            assert_eq!(reader_f32.get(k).to_bits(), w.to_bits());
        }
    }

    // 2. Grouped UPOS model: upos.bin -> upos.kkm1.
    let upos_raw = fs::read(data_dir.join("upos.bin")).expect("read upos.bin");
    let upos_entries = parse_legacy_bin(&upos_raw).expect("parse upos.bin");
    assert_eq!(upos_entries.len(), 309_679);
    let live_upos = UposModel::modelden(&Model::baytlardan(&upos_raw));
    let _ = live_upos;

    let built_upos = encode_kkm1(
        &upos_entries,
        ModelKind::Upos,
        QuantType::I16Linear,
        UPOS_SCHEMA_HASH,
    )
    .expect("encode upos KKM1");
    assert_eq!(built_upos.bytes.len(), 1_944_264);
    assert_eq!(built_upos.bytes.len() % 8, 0);
    assert_eq!(built_upos.header.entry_count, 110_000);
    assert_eq!(
        built_upos
            .upos_subheader
            .expect("upos subheader")
            .posting_count,
        309_679
    );
    assert_eq!(built_upos.stats.zero_collapsed, 0);
    assert!(built_upos.stats.max_abs_err <= 1.2e-3);

    let ureader =
        Kkm1UposReader::from_bytes(&built_upos.bytes, UPOS_SCHEMA_HASH).expect("validate upos");
    let half_step = f64::from(ureader.header().scale) * 0.500_001;

    // Group original entries for exhaustive verification of all 110,000 unique features & 309,679 pairs.
    let mut expected_groups: HashMap<u64, BTreeMap<u8, f32>> = HashMap::with_capacity(110_000);
    for &(k, w) in &upos_entries {
        expected_groups
            .entry(k & !31)
            .or_default()
            .insert((k & 31) as u8, w);
    }
    assert_eq!(expected_groups.len(), 110_000);

    let mut visited_pairs = 0usize;
    for (&feat, exp_tags) in &expected_groups {
        let mut got_tags: BTreeMap<u8, f32> = BTreeMap::new();
        ureader.visit_feature(feat, |tag, w| {
            assert!(got_tags.insert(tag, w).is_none());
            visited_pairs += 1;
        });
        assert_eq!(got_tags.len(), exp_tags.len());
        let mut i32_scores = [0i32; 17];
        ureader.accumulate_i32(feat, &mut i32_scores);
        for (&tag, &exp_w) in exp_tags {
            let got_w = got_tags[&tag];
            let f32_tol = half_step + f64::from(exp_w.abs()) * f64::from(f32::EPSILON) + 1e-7;
            assert!(
                (f64::from(got_w) - f64::from(exp_w)).abs() <= f32_tol,
                "upos feat=0x{feat:016x} tag={tag}: exp={exp_w}, got={got_w}"
            );
            assert!(
                (f64::from(i32_scores[tag as usize]) * f64::from(ureader.header().scale)
                    - f64::from(got_w))
                .abs()
                    <= f64::from(got_w.abs()) * f64::from(f32::EPSILON) + 1e-6
            );
        }
    }
    assert_eq!(visited_pairs, 309_679);

    // Also verify F32 Upos encoding & validation.
    let built_upos_f32 = encode_kkm1(
        &upos_entries,
        ModelKind::Upos,
        QuantType::F32,
        UPOS_SCHEMA_HASH,
    )
    .expect("encode f32 upos");
    let ureader_f32 =
        Kkm1UposReader::from_bytes(&built_upos_f32.bytes, UPOS_SCHEMA_HASH).expect("validate f32");
    for (&feat, exp_tags) in expected_groups.iter().take(500) {
        let mut got = BTreeMap::new();
        ureader_f32.visit_feature(feat, |t, w| {
            got.insert(t, w.to_bits());
        });
        let exp: BTreeMap<u8, u32> = exp_tags.iter().map(|(&t, &w)| (t, w.to_bits())).collect();
        assert_eq!(got, exp);
    }
}

#[test]
fn kkm1_readers_reject_drift_corruption_and_layout_violations() {
    let sample = vec![
        (0x0001_0000_0000_0010u64, 1.5f32),
        (0x0001_0000_0000_0020u64, -2.25f32),
        (0xFFFF_0000_0000_0001u64, 0.75f32),
    ];
    let built = encode_kkm1(
        &sample,
        ModelKind::Analysis,
        QuantType::I16Linear,
        ANALYSIS_SCHEMA_HASH,
    )
    .expect("encode sample");

    // Wrong model kind.
    assert!(matches!(
        Kkm1ScalarReader::from_bytes(&built.bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH),
        Err(CompilerError::ModelKindMismatch {
            expected: 2,
            found: 1
        })
    ));

    // Wrong schema hash (including legacy V2Full schema hash) -> SchemaMismatch.
    assert!(matches!(
        Kkm1ScalarReader::from_bytes(&built.bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH ^ 1),
        Err(CompilerError::SchemaMismatch { model: "secim", .. })
    ));
    let built_v2 = encode_kkm1(
        &sample,
        ModelKind::Analysis,
        QuantType::I16Linear,
        ANALYSIS_SCHEMA_HASH_V2,
    )
    .expect("encode legacy v2 sample");
    assert!(matches!(
        Kkm1ScalarReader::from_bytes(&built_v2.bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH),
        Err(CompilerError::SchemaMismatch {
            model: "secim",
            expected,
            found,
        }) if expected == ANALYSIS_SCHEMA_HASH && found == ANALYSIS_SCHEMA_HASH_V2
    ));

    // Corrupt CRC-32.
    let mut bad_crc = built.bytes.clone();
    bad_crc[135_208] ^= 0x01;
    assert!(matches!(
        Kkm1ScalarReader::from_bytes(&bad_crc, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH),
        Err(CompilerError::CorruptChecksum { format: "KKM1", .. })
    ));

    // Trailing bytes (even with recomputed CRC-32).
    let mut trailing = built.bytes.clone();
    trailing.extend_from_slice(&[0u8; 8]);
    let new_crc = kokek_compiler::hash::crc32_update(
        kokek_compiler::hash::crc32_update(0, &trailing[0..28]),
        &trailing[32..],
    );
    trailing[28..32].copy_from_slice(&new_crc.to_le_bytes());
    assert!(matches!(
        Kkm1ScalarReader::from_bytes(&trailing, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH),
        Err(CompilerError::InvalidLayout { format: "KKM1", .. })
    ));

    // Non-zero rel_offsets[sb * 64] (with recomputed CRC-32).
    let mut bad_rel = built.bytes.clone();
    bad_rel[KKM1_SCALAR_REL_OFF..KKM1_SCALAR_REL_OFF + 2].copy_from_slice(&1u16.to_le_bytes());
    let rel_crc = kokek_compiler::hash::crc32_update(
        kokek_compiler::hash::crc32_update(0, &bad_rel[0..28]),
        &bad_rel[32..],
    );
    bad_rel[28..32].copy_from_slice(&rel_crc.to_le_bytes());
    assert!(matches!(
        Kkm1ScalarReader::from_bytes(&bad_rel, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH),
        Err(CompilerError::InvalidLayout { format: "KKM1", .. })
    ));
}

#[test]
fn cli_compiles_and_verifies_in_temp_dir_without_touching_data() {
    let bin = env!("CARGO_BIN_EXE_kokek-compiler");
    let tmp = std::env::temp_dir().join(format!("kokek-compiler-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("create temp dir");

    let kkl1_out = tmp.join("lexicon.kkl1");
    let secim_out = tmp.join("secim.kkm1");
    let upos_out = tmp.join("upos.kkm1");

    let zdir = workspace_root().join("data/zemberek");
    let data_dir = workspace_root().join("data");

    let st1 = Command::new(bin)
        .args(["kkl1", "--input"])
        .arg(&zdir)
        .arg("--output")
        .arg(&kkl1_out)
        .status()
        .expect("run kkl1");
    assert!(st1.success());

    let st2 = Command::new(bin)
        .args(["verify", "--kkl1"])
        .arg(&kkl1_out)
        .status()
        .expect("verify kkl1");
    assert!(st2.success());

    let st3 = Command::new(bin)
        .args(["kkm1", "--kind", "analysis", "--input"])
        .arg(data_dir.join("secim.bin"))
        .arg("--output")
        .arg(&secim_out)
        .status()
        .expect("run kkm1 analysis");
    assert!(st3.success());

    let st4 = Command::new(bin)
        .args(["verify", "--kkm1"])
        .arg(&secim_out)
        .args(["--kind", "analysis"])
        .status()
        .expect("verify kkm1 analysis");
    assert!(st4.success());

    let st5 = Command::new(bin)
        .args(["kkm1", "--kind", "upos", "--input"])
        .arg(data_dir.join("upos.bin"))
        .arg("--output")
        .arg(&upos_out)
        .status()
        .expect("run kkm1 upos");
    assert!(st5.success());

    let st6 = Command::new(bin)
        .args(["verify", "--kkm1"])
        .arg(&upos_out)
        .args(["--kind", "upos"])
        .status()
        .expect("verify kkm1 upos");
    assert!(st6.success());

    assert_eq!(fs::metadata(&kkl1_out).expect("meta").len(), 1_828_200);
    assert_eq!(fs::metadata(&secim_out).expect("meta").len(), 1_464_208);
    assert_eq!(fs::metadata(&upos_out).expect("meta").len(), 1_944_264);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn kkm1_i16_quantization_preserves_model_rankings_and_score_correlation() {
    let root = workspace_root();
    let data_dir = root.join("data");
    let core_data_dir = root.join("crates/kokek-core/data");
    let ud_data_dir = root.join("crates/kokek-ud-data/data");

    // Read-only ranking & correlation check on scalar models (secim & lemma).
    for (bin_name, kkm_path, kkm_name, kind, schema) in [
        (
            "secim.bin",
            core_data_dir.join("secim.kkm1"),
            "secim.kkm1",
            ModelKind::Analysis,
            ANALYSIS_SCHEMA_HASH,
        ),
        (
            "lemma.bin",
            ud_data_dir.join("lemma.kkm1"),
            "lemma.kkm1",
            ModelKind::Lemma,
            LEMMA_SCHEMA_HASH,
        ),
    ] {
        let raw_bin = fs::read(data_dir.join(bin_name)).expect("read legacy bin");
        let entries = parse_legacy_bin(&raw_bin).expect("parse legacy bin");
        let raw_kkm = fs::read(&kkm_path).expect("read production kkm1");
        let reader =
            Kkm1ScalarReader::from_bytes(&raw_kkm, kind, schema).expect("validate production kkm1");

        let rep = verify_scalar_quant_accuracy(&entries, &reader, 2_000, 4, 40);
        assert!(
            rep.pearson_r >= 0.999_999,
            "{kkm_name} pearson_r={:.9}",
            rep.pearson_r
        );
        assert!(
            rep.top1_agreement >= 0.995,
            "{kkm_name} top1={}/{}",
            rep.top1_matches,
            rep.groups
        );
        assert_eq!(
            rep.clear_margin_matches, rep.clear_margin_groups,
            "{kkm_name} clear-margin mismatch"
        );
        assert!(
            (rep.i32_vs_f32_top1_agreement - 1.0).abs() < 1e-12,
            "{kkm_name} i32 vs f32 argmax diverged: {}",
            rep.i32_vs_f32_top1_agreement
        );
        assert!(
            rep.score_rms_err < 0.005,
            "{kkm_name} rms_err={}",
            rep.score_rms_err
        );
        assert!(
            rep.score_max_err < 0.02,
            "{kkm_name} max_err={}",
            rep.score_max_err
        );
    }

    // Read-only ranking & correlation check on grouped UPOS model.
    let upos_bin = fs::read(data_dir.join("upos.bin")).expect("read upos.bin");
    let upos_entries = parse_legacy_bin(&upos_bin).expect("parse upos.bin");
    let upos_kkm = fs::read(ud_data_dir.join("upos.kkm1")).expect("read upos.kkm1");
    let ureader = Kkm1UposReader::from_bytes(&upos_kkm, UPOS_SCHEMA_HASH).expect("validate upos");

    let urep = verify_upos_quant_accuracy(&upos_entries, &ureader, 2_000, 40);
    assert!(
        urep.pearson_r >= 0.999_999,
        "upos.kkm1 pearson_r={:.9}",
        urep.pearson_r
    );
    assert!(
        urep.top1_agreement >= 0.995,
        "upos.kkm1 top1={}/{}",
        urep.top1_matches,
        urep.groups
    );
    assert_eq!(
        urep.clear_margin_matches, urep.clear_margin_groups,
        "upos.kkm1 clear-margin mismatch"
    );
    assert!(
        (urep.i32_vs_f32_top1_agreement - 1.0).abs() < 1e-12,
        "upos.kkm1 i32 vs f32 argmax diverged: {}",
        urep.i32_vs_f32_top1_agreement
    );
    assert!(
        urep.score_rms_err < 0.005,
        "upos.kkm1 rms_err={}",
        urep.score_rms_err
    );
    assert!(
        urep.score_max_err < 0.02,
        "upos.kkm1 max_err={}",
        urep.score_max_err
    );
}

#[test]
fn production_binary_artifacts_match_manifest_and_validate_cleanly() {
    let root = workspace_root();
    let core_manifest_path = root.join("crates/kokek-core/data/BINARY.sha256");
    let core_manifest =
        fs::read_to_string(&core_manifest_path).expect("read crates/kokek-core/data/BINARY.sha256");
    let core_lines: Vec<&str> = core_manifest
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect();
    assert_eq!(
        core_lines.len(),
        2,
        "crates/kokek-core/data/BINARY.sha256 must list lexicon.kkl1 and secim.kkm1"
    );

    let expected_core_paths = [
        "crates/kokek-core/data/lexicon.kkl1",
        "crates/kokek-core/data/secim.kkm1",
    ];
    for (line, exp_rel) in core_lines.iter().zip(expected_core_paths.iter()) {
        let mut parts = line.split_whitespace();
        let exp_hex = parts.next().expect("sha256 hex");
        let rel = parts.next().expect("relative path");
        assert_eq!(rel, *exp_rel);
        let bytes = fs::read(root.join(rel)).expect("read binary artifact");
        assert_eq!(
            hex_sha256(&sha256(&bytes)),
            exp_hex,
            "SHA-256 mismatch for {rel}"
        );
    }

    let ud_manifest_path = root.join("crates/kokek-ud-data/data/UD.sha256");
    let ud_manifest =
        fs::read_to_string(&ud_manifest_path).expect("read crates/kokek-ud-data/data/UD.sha256");
    let ud_lines: Vec<&str> = ud_manifest
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect();
    assert_eq!(
        ud_lines.len(),
        2,
        "crates/kokek-ud-data/data/UD.sha256 must list lemma.kkm1 and upos.kkm1"
    );

    let expected_ud_paths = [
        "crates/kokek-ud-data/data/lemma.kkm1",
        "crates/kokek-ud-data/data/upos.kkm1",
    ];
    for (line, exp_rel) in ud_lines.iter().zip(expected_ud_paths.iter()) {
        let mut parts = line.split_whitespace();
        let exp_hex = parts.next().expect("sha256 hex");
        let rel = parts.next().expect("relative path");
        assert_eq!(rel, *exp_rel);
        let bytes = fs::read(root.join(rel)).expect("read UD binary artifact");
        assert_eq!(
            hex_sha256(&sha256(&bytes)),
            exp_hex,
            "SHA-256 mismatch for {rel}"
        );
    }

    let kkl_bytes =
        fs::read(root.join("crates/kokek-core/data/lexicon.kkl1")).expect("read lexicon.kkl1");
    assert_eq!(kkl_bytes.len(), 1_828_200);
    let kkl = Kkl1Reader::from_bytes(&kkl_bytes).expect("validate lexicon.kkl1");
    assert_eq!(kkl.header().version, 2);
    assert_eq!(kkl.header().flags, FLAG_INCLUDES_CORPUS_PROPER);
    assert_eq!(kkl.header().root_count, 67_465);
    assert_eq!(kkl.header().verified_root_count, 40_815);
    assert_eq!(kkl.header().extra_attr_count, 410);

    let secim_bytes =
        fs::read(root.join("crates/kokek-core/data/secim.kkm1")).expect("read secim.kkm1");
    assert_eq!(secim_bytes.len(), 1_464_208);
    let secim =
        Kkm1ScalarReader::from_bytes(&secim_bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)
            .expect("validate secim.kkm1");
    assert_eq!(secim.header().quant_type, QuantType::I16Linear);
    assert_eq!(secim.header().entry_count, 166_125);

    let lemma_bytes =
        fs::read(root.join("crates/kokek-ud-data/data/lemma.kkm1")).expect("read lemma.kkm1");
    assert_eq!(lemma_bytes.len(), 620_768);
    let lemma = Kkm1ScalarReader::from_bytes(&lemma_bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH)
        .expect("validate lemma.kkm1");
    assert_eq!(lemma.header().quant_type, QuantType::I16Linear);
    assert_eq!(lemma.header().entry_count, 60_695);

    let upos_bytes =
        fs::read(root.join("crates/kokek-ud-data/data/upos.kkm1")).expect("read upos.kkm1");
    assert_eq!(upos_bytes.len(), 1_944_264);
    let upos =
        Kkm1UposReader::from_bytes(&upos_bytes, UPOS_SCHEMA_HASH).expect("validate upos.kkm1");
    assert_eq!(upos.header().quant_type, QuantType::I16Linear);
    assert_eq!(upos.header().entry_count, 110_000);
    assert_eq!(upos.subheader().posting_count, 309_679);
}

#[test]
fn cli_build_all_is_deterministic_across_two_runs_and_matches_data() {
    let bin = env!("CARGO_BIN_EXE_kokek-compiler");
    let root = workspace_root();
    let data_dir = root.join("data");
    let core_prod_dir = root.join("crates/kokek-core/data");
    let ud_prod_dir = root.join("crates/kokek-ud-data/data");
    let tmp = std::env::temp_dir().join(format!("kokek-compiler-build-all-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let run1_core = tmp.join("run1-core");
    let run1_ud = tmp.join("run1-ud");
    let run2_core = tmp.join("run2-core");
    let run2_ud = tmp.join("run2-ud");

    let st1 = Command::new(bin)
        .args(["build-all", "--data-dir"])
        .arg(&data_dir)
        .arg("--output-dir")
        .arg(&run1_core)
        .arg("--ud-output-dir")
        .arg(&run1_ud)
        .args([
            "--manifest-prefix",
            "crates/kokek-core/data",
            "--ud-manifest-prefix",
            "crates/kokek-ud-data/data",
            "--verify-accuracy",
        ])
        .status()
        .expect("run build-all 1");
    assert!(st1.success());

    let st2 = Command::new(bin)
        .args(["build-all", "--data-dir"])
        .arg(&data_dir)
        .arg("--output-dir")
        .arg(&run2_core)
        .arg("--ud-output-dir")
        .arg(&run2_ud)
        .args([
            "--manifest-prefix",
            "crates/kokek-core/data",
            "--ud-manifest-prefix",
            "crates/kokek-ud-data/data",
        ])
        .status()
        .expect("run build-all 2");
    assert!(st2.success());

    for name in ["lexicon.kkl1", "secim.kkm1", "BINARY.sha256"] {
        let b1 = fs::read(run1_core.join(name)).expect("read run1 core");
        let b2 = fs::read(run2_core.join(name)).expect("read run2 core");
        let prod = fs::read(core_prod_dir.join(name)).expect("read prod core data");
        assert_eq!(b1, b2, "non-deterministic build-all output for {name}");
        assert_eq!(
            b1, prod,
            "production crates/kokek-core/data/{name} differs from fresh build-all"
        );
    }

    for name in ["lemma.kkm1", "upos.kkm1", "UD.sha256"] {
        let b1 = fs::read(run1_ud.join(name)).expect("read run1 ud");
        let b2 = fs::read(run2_ud.join(name)).expect("read run2 ud");
        let prod = fs::read(ud_prod_dir.join(name)).expect("read prod ud data");
        assert_eq!(b1, b2, "non-deterministic build-all output for {name}");
        assert_eq!(
            b1, prod,
            "production crates/kokek-ud-data/data/{name} differs from fresh build-all"
        );
    }

    // Also exercise `verify --verify-accuracy` CLI flag on scalar and UPOS models.
    let st3 = Command::new(bin)
        .args(["verify", "--kkm1"])
        .arg(run1_core.join("secim.kkm1"))
        .args(["--kind", "analysis", "--verify-accuracy"])
        .arg(data_dir.join("secim.bin"))
        .status()
        .expect("verify secim accuracy");
    assert!(st3.success());

    let st4 = Command::new(bin)
        .args(["verify", "--kkm1"])
        .arg(run1_ud.join("upos.kkm1"))
        .args(["--kind", "upos", "--verify-accuracy"])
        .arg(data_dir.join("upos.bin"))
        .status()
        .expect("verify upos accuracy");
    assert!(st4.success());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn slim_binary_artifacts_and_build_slim_are_deterministic_and_match_manifest() {
    let root = workspace_root();
    let data_dir = root.join("data");
    let core_data_dir = root.join("crates/kokek-core/data");
    let manifest_path = core_data_dir.join("SLIM.sha256");
    let manifest =
        fs::read_to_string(&manifest_path).expect("read crates/kokek-core/data/SLIM.sha256");
    let lines: Vec<&str> = manifest.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(
        lines.len(),
        2,
        "crates/kokek-core/data/SLIM.sha256 must list lexicon_slim.kkl1 and secim_slim.kkm1"
    );

    let expected_paths = [
        "crates/kokek-core/data/lexicon_slim.kkl1",
        "crates/kokek-core/data/secim_slim.kkm1",
    ];
    for (line, exp_rel) in lines.iter().zip(expected_paths.iter()) {
        let mut parts = line.split_whitespace();
        let exp_hex = parts.next().expect("sha256 hex");
        let rel = parts.next().expect("relative path");
        assert_eq!(rel, *exp_rel);
        let bytes = fs::read(root.join(rel)).expect("read slim binary artifact");
        assert_eq!(
            hex_sha256(&sha256(&bytes)),
            exp_hex,
            "SHA-256 mismatch for {rel}"
        );
    }

    let kkl_bytes =
        fs::read(core_data_dir.join("lexicon_slim.kkl1")).expect("read lexicon_slim.kkl1");
    let kkl = Kkl1Reader::from_bytes(&kkl_bytes).expect("validate lexicon_slim.kkl1");
    assert_eq!(kkl.header().version, 2);
    assert_eq!(kkl.header().flags, 0);
    assert_eq!(kkl.header().root_count, 40_815);
    assert_eq!(kkl.header().verified_root_count, 40_815);
    assert_eq!(kkl.header().stem_count, 43_319);
    assert_eq!(kkl.header().extra_attr_count, 401);

    let secim_bytes =
        fs::read(core_data_dir.join("secim_slim.kkm1")).expect("read secim_slim.kkm1");
    let secim =
        Kkm1ScalarReader::from_bytes(&secim_bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)
            .expect("validate secim_slim.kkm1");
    assert_eq!(secim.header().quant_type, QuantType::I16Linear);
    assert_eq!(secim.header().entry_count, 61_581);

    // 2-run bit-exact determinism of `kokek-compiler build-slim` + `kkm1 --prune-threshold`.
    let bin = env!("CARGO_BIN_EXE_kokek-compiler");
    let tmp =
        std::env::temp_dir().join(format!("kokek-compiler-build-slim-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let run1 = tmp.join("run1");
    let run2 = tmp.join("run2");

    let st1 = Command::new(bin)
        .args(["build-slim", "--data-dir"])
        .arg(&data_dir)
        .arg("--output-dir")
        .arg(&run1)
        .args([
            "--prune-threshold",
            "1.45",
            "--manifest-prefix",
            "crates/kokek-core/data",
            "--verify-accuracy",
        ])
        .status()
        .expect("run build-slim 1");
    assert!(st1.success());

    let st2 = Command::new(bin)
        .args(["build-slim", "--data-dir"])
        .arg(&data_dir)
        .arg("--output-dir")
        .arg(&run2)
        .args([
            "--prune-threshold",
            "1.45",
            "--manifest-prefix",
            "crates/kokek-core/data",
        ])
        .status()
        .expect("run build-slim 2");
    assert!(st2.success());

    for name in ["lexicon_slim.kkl1", "secim_slim.kkm1", "SLIM.sha256"] {
        let b1 = fs::read(run1.join(name)).expect("read run1 slim");
        let b2 = fs::read(run2.join(name)).expect("read run2 slim");
        let prod = fs::read(core_data_dir.join(name)).expect("read prod slim");
        assert_eq!(b1, b2, "non-deterministic build-slim output for {name}");
        assert_eq!(
            b1, prod,
            "production crates/kokek-core/data/{name} differs from fresh build-slim"
        );
    }

    let kkm_single = tmp.join("secim_pruned_single.kkm1");
    let st3 = Command::new(bin)
        .args(["kkm1", "--kind", "analysis", "--input"])
        .arg(data_dir.join("secim.bin"))
        .arg("--output")
        .arg(&kkm_single)
        .args(["--prune-threshold", "1.45"])
        .status()
        .expect("run kkm1 --prune-threshold");
    assert!(st3.success());
    assert_eq!(
        fs::read(&kkm_single).expect("read single pruned kkm1"),
        secim_bytes,
        "kkm1 --prune-threshold 1.45 must match build-slim secim_slim.kkm1 byte-for-byte"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn kkl2_roundtrip_ext_flags_and_multipron() {
    use kokek_compiler::kkl1::{Kkl1Sources, encode_kkl1_from_sources};
    use kokek_core::lexicon::{CompiledLexicon, ExtRootFlags, LexiconView, OverlayLexicon};

    let master = "\
kitap
omuz [A:LastVowelDrop]
sik [P:Noun; A:Vulgar]
testattrs [P:Noun; A:NoQuote,FamilyMember,NoSuffix,OptLastVowelDrop,NounConsInsert_n,ImplicitP1sg,ImplicitP2sg,ImplicitDative,Reciprocal,NonReciprocal,Reflexive,Informal]
";
    let non_tdk = "omuz [A:Ext; Index:1; Ref:omuz]\n";
    let proper = "OpenAI [P:Noun,Prop; Pr:opınayi,opıneyay; A:LocaleEn]\n";
    let abbrs = "CIA [Pr:siayey,sia,siaye; P:Abbrv; A:LocaleEn]\n";

    let built = encode_kkl1_from_sources(&Kkl1Sources {
        master_dict: master,
        non_tdk_dict: non_tdk,
        proper_dict: proper,
        person_names_dict: "",
        abbreviations_dict: abbrs,
        corpus_proper_dict: None,
        dotted_abbreviations_txt: "dr\n",
    })
    .expect("compile KKL2 from sources");

    assert_eq!(KKL1_HEADER_SIZE, 208);
    assert_eq!(built.header.version, 2);
    assert!(built.header.extra_attr_count >= 4);

    let reader = Kkl1Reader::from_bytes(&built.bytes).expect("Kkl1Reader validates KKL2");
    assert_eq!(reader.header().version, 2);
    assert_eq!(
        reader.header().extra_attr_count,
        built.header.extra_attr_count
    );

    let compiled =
        CompiledLexicon::from_vec(built.bytes.clone()).expect("CompiledLexicon loads KKL2");
    let h = compiled.header();
    assert_eq!(h.version, 2);
    assert_eq!(h.extra_attr_count, built.header.extra_attr_count);
    assert_eq!(h.extra_pron_count, 5); // 2 (OpenAI) + 3 (CIA)

    // Verify OpenAI via CompiledLexicon & LexiconView.
    let view = LexiconView::new(&compiled, None);
    let mut openai_rid = None;
    view.for_each_stem("openai", |hit| {
        if hit.kok.tur == Pos::ProperNoun {
            openai_rid = hit.kok.root_id;
            assert!(hit.kok.ext_flags.contains(ExtRootFlags::LOCALE_EN));
            assert_eq!(hit.kok.okunus, Some("opınayi"));
        }
    });
    let openai_rid = openai_rid.expect("openai root present");
    assert_eq!(compiled.root_ext_flags(openai_rid), ExtRootFlags::LOCALE_EN);
    assert_eq!(view.root_ext_flags(openai_rid), ExtRootFlags::LOCALE_EN);
    assert!(!compiled.is_vulgar(openai_rid));
    assert!(!view.is_vulgar(openai_rid));
    assert_eq!(
        compiled.root_pronunciations(openai_rid).collect::<Vec<_>>(),
        vec!["opınayi", "opıneyay"]
    );
    assert_eq!(
        view.root_pronunciations(openai_rid).collect::<Vec<_>>(),
        vec!["opınayi", "opıneyay"]
    );
    assert_eq!(
        reader.root_pronunciations(openai_rid).collect::<Vec<_>>(),
        vec!["opınayi", "opıneyay"]
    );

    // Dotless LocaleEn stem ("openaı") resolves to the exact same root_id.
    let mut openai_dotless = None;
    view.for_each_stem("openaı", |hit| {
        openai_dotless = hit.kok.root_id;
    });
    assert_eq!(openai_dotless, Some(openai_rid));

    // Verify CIA (3 pronunciations + LocaleEn).
    let mut cia_rid = None;
    view.for_each_stem("cia", |hit| {
        if hit.kok.tur == Pos::Abbreviation {
            cia_rid = hit.kok.root_id;
        }
    });
    let cia_rid = cia_rid.expect("cia root present");
    assert_eq!(compiled.root_ext_flags(cia_rid), ExtRootFlags::LOCALE_EN);
    assert_eq!(
        compiled.root_pronunciations(cia_rid).collect::<Vec<_>>(),
        vec!["siayey", "sia", "siaye"]
    );

    // Verify Vulgar root ("sik").
    let mut sik_rid = None;
    view.for_each_stem("sik", |hit| {
        if hit.kok.tur == Pos::Noun {
            sik_rid = hit.kok.root_id;
        }
    });
    let sik_rid = sik_rid.expect("sik root present");
    assert!(compiled.is_vulgar(sik_rid));
    assert!(view.is_vulgar(sik_rid));
    assert_eq!(compiled.root_ext_flags(sik_rid), ExtRootFlags::VULGAR);
    assert_eq!(compiled.root_pronunciations(sik_rid).count(), 0);

    // Verify all 12 remaining ExtRootFlags bits round-trip.
    let mut all_rid = None;
    view.for_each_stem("testattrs", |hit| {
        all_rid = hit.kok.root_id;
    });
    let all_rid = all_rid.expect("testattrs root present");
    let expected_all = ExtRootFlags::NO_QUOTE
        | ExtRootFlags::FAMILY_MEMBER
        | ExtRootFlags::NO_SUFFIX
        | ExtRootFlags::OPT_LAST_VOWEL_DROP
        | ExtRootFlags::NOUN_CONS_INSERT_N
        | ExtRootFlags::IMPLICIT_P1SG
        | ExtRootFlags::IMPLICIT_P2SG
        | ExtRootFlags::IMPLICIT_DATIVE
        | ExtRootFlags::RECIPROCAL
        | ExtRootFlags::NON_RECIPROCAL
        | ExtRootFlags::REFLEXIVE
        | ExtRootFlags::INFORMAL_ROOT;
    assert_eq!(compiled.root_ext_flags(all_rid), expected_all);
    assert_eq!(reader.root_ext_flags(all_rid), expected_all.bits());

    // Verify Ref-inferred OPT_LAST_VOWEL_DROP on non-dropped omuz variant.
    let mut omuz_opt_seen = false;
    view.for_each_canonical_root("omuz", |kok, _| {
        if !kok.oz.dusme && kok.ext_flags.contains(ExtRootFlags::OPT_LAST_VOWEL_DROP) {
            omuz_opt_seen = true;
        }
    });
    assert!(
        omuz_opt_seen,
        "non-dropped omuz Ref variant must carry OPT_LAST_VOWEL_DROP"
    );

    // Verify identical LexiconView behavior when adding OpenAI + testküfür to OverlayLexicon
    // on top of a minimal base that does NOT contain them.
    let min_built = encode_kkl1_from_sources(&Kkl1Sources {
        master_dict: "kitap\n",
        non_tdk_dict: "",
        proper_dict: "",
        person_names_dict: "",
        abbreviations_dict: "",
        corpus_proper_dict: None,
        dotted_abbreviations_txt: "dr\n",
    })
    .expect("compile minimal base");
    let min_base = CompiledLexicon::from_vec(min_built.bytes).expect("load minimal base");
    let mut ov = OverlayLexicon::new();
    let added = ov
        .add_dictionary(
            &min_base,
            "OpenAI [P:Noun,Prop; Pr:opınayi,opıneyay; A:LocaleEn]\ntestküfür [P:Noun; A:Vulgar]\n",
        )
        .expect("add to overlay");
    assert_eq!(added, 2);

    let ov_view = LexiconView::new(&min_base, Some(&ov));
    let mut ov_openai_rid = None;
    ov_view.for_each_stem("openai", |hit| {
        ov_openai_rid = hit.kok.root_id;
    });
    let ov_openai_rid = ov_openai_rid.expect("overlay openai");
    assert_eq!(
        ov_view.root_ext_flags(ov_openai_rid),
        compiled.root_ext_flags(openai_rid)
    );
    assert_eq!(
        ov_view.is_vulgar(ov_openai_rid),
        compiled.is_vulgar(openai_rid)
    );
    assert_eq!(
        ov_view
            .root_pronunciations(ov_openai_rid)
            .collect::<Vec<_>>(),
        compiled.root_pronunciations(openai_rid).collect::<Vec<_>>()
    );
}

#[test]
fn kkl2_rejects_v1_and_corrupt_section16() {
    use kokek_compiler::hash::crc32_update;
    use kokek_compiler::kkl1::{Kkl1Sources, SEC_EXTRA_ATTRS, encode_kkl1_from_sources};
    use kokek_core::KokekError;
    use kokek_core::lexicon::CompiledLexicon;

    let recompute_crc = |buf: &mut [u8]| {
        let crc = crc32_update(crc32_update(0, &buf[0..16]), &buf[20..]);
        buf[16..20].copy_from_slice(&crc.to_le_bytes());
    };

    let built = encode_kkl1_from_sources(&Kkl1Sources {
        master_dict: "kitap\nsik [P:Noun; A:Vulgar]\n",
        non_tdk_dict: "",
        proper_dict: "OpenAI [P:Noun,Prop; Pr:opınayi,opıneyay; A:LocaleEn]\n",
        person_names_dict: "",
        abbreviations_dict: "CIA [Pr:siayey,sia; P:Abbrv; A:LocaleEn]\n",
        corpus_proper_dict: None,
        dotted_abbreviations_txt: "dr\n",
    })
    .expect("compile KKL2 fixture");

    let base = built.bytes;
    let h = built.header;
    assert_eq!(h.version, 2);
    assert!(h.extra_attr_count >= 3);
    assert!(h.extra_pron_count >= 4);

    // 1. v1 header (both bare 192-byte v1 buffer and full-sized buffer with version=1).
    let mut v1_bare = vec![0u8; 192];
    v1_bare[0..4].copy_from_slice(&KKL1_MAGIC);
    v1_bare[4..6].copy_from_slice(&1u16.to_le_bytes());
    assert!(matches!(
        CompiledLexicon::from_slice(&v1_bare),
        Err(KokekError::UnsupportedVersion {
            format: "KKL1",
            found: 1,
            supported: 2,
        })
    ));
    assert!(matches!(
        Kkl1Reader::from_bytes(&v1_bare),
        Err(CompilerError::UnsupportedVersion {
            format: "KKL1",
            found: 1,
            supported: 2,
        })
    ));

    let mut v1_full = base.clone();
    v1_full[4..6].copy_from_slice(&1u16.to_le_bytes());
    recompute_crc(&mut v1_full);
    assert!(matches!(
        CompiledLexicon::from_vec(v1_full.clone()),
        Err(KokekError::UnsupportedVersion {
            format: "KKL1",
            found: 1,
            supported: 2,
        })
    ));
    assert!(matches!(
        Kkl1Reader::from_bytes(&v1_full),
        Err(CompilerError::UnsupportedVersion {
            format: "KKL1",
            found: 1,
            supported: 2,
        })
    ));

    // 2. Truncated Section 16 (file ends inside Section 16, even with recomputed CRC-32).
    let (s16_off, s16_len) = h.sections[SEC_EXTRA_ATTRS];
    assert!(s16_len >= 24);
    let mut trunc_s16 = base[..(s16_off as usize + 12)].to_vec();
    recompute_crc(&mut trunc_s16);
    assert!(matches!(
        CompiledLexicon::from_vec(trunc_s16.clone()),
        Err(KokekError::TruncatedData { format: "KKL1", .. })
    ));
    assert!(matches!(
        Kkl1Reader::from_bytes(&trunc_s16),
        Err(CompilerError::TruncatedData { format: "KKL1", .. })
    ));

    // 3. Mismatched Section 16 byte length (extra_attr_count * 8 != sec16.len()).
    let mut bad_s16_len = base.clone();
    let s16_hdr_len_off = 72 + SEC_EXTRA_ATTRS * 8 + 4;
    bad_s16_len[s16_hdr_len_off..s16_hdr_len_off + 4].copy_from_slice(&(s16_len - 4).to_le_bytes());
    recompute_crc(&mut bad_s16_len);
    assert!(matches!(
        CompiledLexicon::from_vec(bad_s16_len.clone()),
        Err(KokekError::InvalidLayout { format: "KKL1", .. })
    ));
    assert!(matches!(
        Kkl1Reader::from_bytes(&bad_s16_len),
        Err(CompilerError::InvalidLayout { format: "KKL1", .. })
    ));

    // 4. Unsorted Section 16 (`extra_attrs`): swap first two 8-byte records so rid0 > rid1.
    let mut unsorted_s16 = base.clone();
    let s16 = s16_off as usize;
    let rec0 = unsorted_s16[s16..s16 + 8].to_vec();
    let rec1 = unsorted_s16[s16 + 8..s16 + 16].to_vec();
    unsorted_s16[s16..s16 + 8].copy_from_slice(&rec1);
    unsorted_s16[s16 + 8..s16 + 16].copy_from_slice(&rec0);
    recompute_crc(&mut unsorted_s16);
    assert!(matches!(
        CompiledLexicon::from_vec(unsorted_s16.clone()),
        Err(KokekError::InvalidLayout { format: "KKL1", .. })
    ));
    assert!(matches!(
        Kkl1Reader::from_bytes(&unsorted_s16),
        Err(CompilerError::InvalidLayout { format: "KKL1", .. })
    ));

    // 5. Duplicate root_id in Section 16 (`extra_attrs` must be strictly ascending).
    let mut dup_s16 = base.clone();
    let rid0 = dup_s16[s16..s16 + 4].to_vec();
    dup_s16[s16 + 8..s16 + 12].copy_from_slice(&rid0);
    recompute_crc(&mut dup_s16);
    assert!(matches!(
        CompiledLexicon::from_vec(dup_s16.clone()),
        Err(KokekError::InvalidLayout { format: "KKL1", .. })
    ));
    assert!(matches!(
        Kkl1Reader::from_bytes(&dup_s16),
        Err(CompilerError::InvalidLayout { format: "KKL1", .. })
    ));

    // 6. Reserved ExtRootFlags bits (bit 14 or 15) and non-zero pad in Section 16.
    let mut bad_ext_bits = base.clone();
    bad_ext_bits[s16 + 4..s16 + 6].copy_from_slice(&0x8000u16.to_le_bytes());
    recompute_crc(&mut bad_ext_bits);
    assert!(matches!(
        CompiledLexicon::from_vec(bad_ext_bits.clone()),
        Err(KokekError::InvalidLayout { format: "KKL1", .. })
    ));
    assert!(matches!(
        Kkl1Reader::from_bytes(&bad_ext_bits),
        Err(CompilerError::InvalidLayout { format: "KKL1", .. })
    ));

    let mut bad_s16_pad = base.clone();
    bad_s16_pad[s16 + 6..s16 + 8].copy_from_slice(&1u16.to_le_bytes());
    recompute_crc(&mut bad_s16_pad);
    assert!(matches!(
        CompiledLexicon::from_vec(bad_s16_pad.clone()),
        Err(KokekError::InvalidLayout { format: "KKL1", .. })
    ));

    // 7. Unsorted Section 12 (`extra_pron`): move last record (higher root_id) to first slot.
    let (s12_off, s12_len) = h.sections[SEC_EXTRA_PRON];
    assert!(s12_len >= 36);
    let mut unsorted_pron = base.clone();
    let s12 = s12_off as usize;
    let last_off = s12 + (s12_len as usize) - 12;
    let first_rec = unsorted_pron[s12..s12 + 12].to_vec();
    let last_rec = unsorted_pron[last_off..last_off + 12].to_vec();
    unsorted_pron[s12..s12 + 12].copy_from_slice(&last_rec);
    unsorted_pron[last_off..last_off + 12].copy_from_slice(&first_rec);
    recompute_crc(&mut unsorted_pron);
    assert!(matches!(
        CompiledLexicon::from_vec(unsorted_pron.clone()),
        Err(KokekError::InvalidLayout { format: "KKL1", .. })
    ));
    assert!(matches!(
        Kkl1Reader::from_bytes(&unsorted_pron),
        Err(CompilerError::InvalidLayout { format: "KKL1", .. })
    ));

    // 8. Out-of-bounds `root_id` in Section 12 (`extra_pron`).
    let mut oob_pron = base.clone();
    oob_pron[last_off..last_off + 4].copy_from_slice(&h.root_count.to_le_bytes());
    recompute_crc(&mut oob_pron);
    assert!(matches!(
        CompiledLexicon::from_vec(oob_pron.clone()),
        Err(KokekError::InvalidLayout { format: "KKL1", .. })
    ));
    assert!(matches!(
        Kkl1Reader::from_bytes(&oob_pron),
        Err(CompilerError::InvalidLayout { format: "KKL1", .. })
    ));

    // 9. Non-zero reserved header field (bytes 68..72).
    let mut bad_reserved = base.clone();
    bad_reserved[68..72].copy_from_slice(&1u32.to_le_bytes());
    recompute_crc(&mut bad_reserved);
    assert!(matches!(
        CompiledLexicon::from_vec(bad_reserved.clone()),
        Err(KokekError::InvalidLayout { format: "KKL1", .. })
    ));
    assert!(matches!(
        Kkl1Reader::from_bytes(&bad_reserved),
        Err(CompilerError::InvalidLayout { format: "KKL1", .. })
    ));
}
