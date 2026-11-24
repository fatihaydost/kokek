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
    SEC_EXTRA_COMP, SEC_EXTRA_HAM, SEC_EXTRA_PRON, SEC_EXTRA_VSTEM, SEC_G_PREFIX2,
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
    okunus: Option<String>,
    pos: u8,
    low_flags: u16,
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

    // 1. Exact byte-level conformance to docs/specs/binary-formats.md §3.1 & §3.2.
    assert_eq!(built.bytes.len(), 1_799_760);
    assert_eq!(built.bytes.len() % 8, 0);
    assert_eq!(&built.bytes[0..4], &KKL1_MAGIC);

    let h = built.header;
    assert_eq!(h.version, KKL1_VERSION);
    assert_eq!(h.flags, FLAG_INCLUDES_CORPUS_PROPER);
    assert_eq!(h.root_count, 66_770);
    assert_eq!(h.verified_root_count, 40_080);
    assert_eq!(h.stem_count, 68_499);
    assert_eq!(h.stem_record_count, 74_211);
    assert_eq!(h.ascii_stem_count, 23_924);
    assert_eq!(h.ascii_target_count, 24_450);
    assert_eq!(h.abbr_count, 193);
    assert_eq!(h.extra_ham_count, 1_442);
    assert_eq!(h.extra_pron_count, 1_540);
    assert_eq!(h.extra_comp_count, 935);
    assert_eq!(h.extra_vstem_count, 4_717);

    let expected_sections: [(usize, u32, u32); 16] = [
        (SEC_STRING_POOL, 192, 516_295),
        (SEC_G_PREFIX2, 516_488, 5_284),
        (SEC_G_STR_OFF_2L, 521_772, 138_074),
        (SEC_G_REC_START_2L, 659_848, 138_074),
        (SEC_G_RECORDS, 797_924, 296_844),
        (SEC_A_PREFIX2, 1_094_768, 5_284),
        (SEC_A_TGT_START_2L, 1_100_052, 48_228),
        (SEC_A_TARGETS, 1_148_280, 97_800),
        (SEC_ROOT_STEM_ID, 1_246_080, 267_080),
        (SEC_ROOT_FLAGS, 1_513_160, 133_540),
        (SEC_ROOT_POS, 1_646_700, 66_770),
        (SEC_EXTRA_HAM, 1_713_472, 17_304),
        (SEC_EXTRA_PRON, 1_730_776, 18_480),
        (SEC_EXTRA_COMP, 1_749_256, 11_220),
        (SEC_EXTRA_VSTEM, 1_760_476, 37_736),
        (SEC_ABBREVIATIONS, 1_798_212, 1_544),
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

    // 3. 100% lossless parity against live `kokek_core::sozluk::Sozluk::yukle()`.
    let live = Sozluk::yukle();
    assert_eq!(live.kokler.len(), h.root_count as usize);
    assert_eq!(
        live.derlem_ozel_araligi.start,
        h.verified_root_count as usize
    );
    assert_eq!(live.derlem_ozel_araligi.end, h.root_count as usize);
    assert_eq!(live.govdeler.len(), h.stem_count as usize);
    assert_eq!(live.ascii_govdeler.len(), h.ascii_stem_count as usize);

    // 3a. Exact multiset equality of all 66,770 roots (including verified tier & all 12 flags).
    let mut live_roots: BTreeSet<CanonicalRootKey> = BTreeSet::new();
    for (i, k) in live.kokler.iter().enumerate() {
        let key = CanonicalRootKey {
            kok: k.kok.clone(),
            ham: k.ham.clone(),
            okunus: k.okunus.clone(),
            pos: tur_to_pos(k.tur),
            low_flags: kok_low_flags(k),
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
            okunus: reader.root_pronunciation(rid).map(str::to_string),
            pos: reader.root_pos_raw(rid).expect("pos"),
            low_flags: reader.root_flags(rid).expect("flags") & 0x0FFF,
            bilesik_kok: reader.root_compound(rid).map(str::to_string),
            verified: rid < h.verified_root_count,
        };
        assert!(kkl_roots.insert(key));
    }
    assert_eq!(live_roots, kkl_roots, "all 66,770 roots must match 100%");

    // 3b. Exact parity of all 68,499 surface stems & 74,211 StemRecords.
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
                    okunus: k.okunus.clone(),
                    pos: tur_to_pos(k.tur),
                    low_flags: kok_low_flags(k),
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
                    okunus: reader.root_pronunciation(rid).map(str::to_string),
                    pos: reader.root_pos_raw(rid).expect("pos"),
                    low_flags: reader.root_flags(rid).expect("flags") & 0x0FFF,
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
    assert_eq!(total_recs, 74_211);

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
    assert_eq!(total_ascii_targets, 24_450);

    // 3e. Exact parity of verified root POS bitmasks (`sozluk_kok_turleri`) on all 68,499 stems.
    let mut exp_pos_masks: HashMap<&str, u32> = HashMap::new();
    for k in &live.kokler[..live.derlem_ozel_araligi.start] {
        *exp_pos_masks.entry(k.kok.as_str()).or_insert(0) |= 1u32 << tur_to_pos(k.tur);
    }
    for surface in live.govdeler.keys() {
        let exp = exp_pos_masks.get(surface.as_str()).copied().unwrap_or(0);
        let got = reader.verified_root_pos_mask(surface);
        assert_eq!(got, exp, "verified_root_pos_mask mismatch for {surface:?}");
    }

    // 3f. Exact parity of stem-base overrides (`govde_taban_haritasi`) on all 66,531 (kok, pos) pairs.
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
    assert_eq!(all_pairs.len(), 66_531);
    for (kok, pos) in all_pairs {
        let exp = exp_taban.get(&(kok, pos)).copied();
        let got = reader.stem_base(kok, pos);
        assert_eq!(got, exp, "stem_base mismatch for ({kok:?}, {pos})");
    }

    // 3g. Exact parity of all 193 tokenizer abbreviations (46 colliding).
    let abbr_txt = fs::read_to_string(zdir.join("noktali-kisaltmalar.txt")).expect("abbr txt");
    let master_txt = fs::read_to_string(zdir.join("master-dictionary.dict")).expect("master dict");
    let exp_abbrs = parse_abbreviations(&abbr_txt, &master_txt);
    assert_eq!(exp_abbrs.len(), 193);
    assert_eq!(exp_abbrs.iter().filter(|(_, c)| *c).count(), 46);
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
    assert_eq!(h.flags, 0);
    assert_eq!(h.root_count, 40_080);
    assert_eq!(h.verified_root_count, 40_080);
    assert_eq!(h.stem_count, 42_671);
    assert_eq!(h.stem_record_count, 47_521);
    assert_eq!(h.ascii_stem_count, 18_395);
    assert_eq!(h.ascii_target_count, 18_803);
    assert_eq!(h.abbr_count, 193);
    assert_eq!(slim.bytes.len(), 1_185_880);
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

    // Unsupported version.
    let mut bad_ver = built.bytes.clone();
    bad_ver[4..6].copy_from_slice(&2u16.to_le_bytes());
    assert!(matches!(
        Kkl1Reader::from_bytes(&bad_ver),
        Err(CompilerError::UnsupportedVersion {
            format: "KKL1",
            found: 2,
            supported: 1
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
            165_529u32,
            1_459_440usize,
            4.0e-4f64,
        ),
        (
            "lemma.bin",
            ModelKind::Lemma,
            LEMMA_SCHEMA_HASH,
            117_386u32,
            1_074_296usize,
            5.56e-4f64,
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
    assert_eq!(upos_entries.len(), 197_639);
    let live_upos = UposModel::modelden(&Model::baytlardan(&upos_raw));
    let _ = live_upos;

    let built_upos = encode_kkm1(
        &upos_entries,
        ModelKind::Upos,
        QuantType::I16Linear,
        UPOS_SCHEMA_HASH,
    )
    .expect("encode upos KKM1");
    assert_eq!(built_upos.bytes.len(), 1_624_584);
    assert_eq!(built_upos.bytes.len() % 8, 0);
    assert_eq!(built_upos.header.entry_count, 112_055);
    assert_eq!(
        built_upos
            .upos_subheader
            .expect("upos subheader")
            .posting_count,
        197_639
    );
    assert_eq!(built_upos.stats.zero_collapsed, 0);
    assert!(built_upos.stats.max_abs_err <= 1.2e-3);

    let ureader =
        Kkm1UposReader::from_bytes(&built_upos.bytes, UPOS_SCHEMA_HASH).expect("validate upos");
    let half_step = f64::from(ureader.header().scale) * 0.500_001;

    // Group original entries for exhaustive verification of all 112,055 unique features & 197,639 pairs.
    let mut expected_groups: HashMap<u64, BTreeMap<u8, f32>> = HashMap::with_capacity(112_055);
    for &(k, w) in &upos_entries {
        expected_groups
            .entry(k & !31)
            .or_default()
            .insert((k & 31) as u8, w);
    }
    assert_eq!(expected_groups.len(), 112_055);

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
    assert_eq!(visited_pairs, 197_639);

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

    assert_eq!(fs::metadata(&kkl1_out).expect("meta").len(), 1_799_760);
    assert_eq!(fs::metadata(&secim_out).expect("meta").len(), 1_459_440);
    assert_eq!(fs::metadata(&upos_out).expect("meta").len(), 1_624_584);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn kkm1_i16_quantization_preserves_model_rankings_and_score_correlation() {
    let data_dir = workspace_root().join("data");

    // Read-only ranking & correlation check on scalar models (secim & lemma).
    for (bin_name, kkm_name, kind, schema) in [
        (
            "secim.bin",
            "secim.kkm1",
            ModelKind::Analysis,
            ANALYSIS_SCHEMA_HASH,
        ),
        (
            "lemma.bin",
            "lemma.kkm1",
            ModelKind::Lemma,
            LEMMA_SCHEMA_HASH,
        ),
    ] {
        let raw_bin = fs::read(data_dir.join(bin_name)).expect("read legacy bin");
        let entries = parse_legacy_bin(&raw_bin).expect("parse legacy bin");
        let raw_kkm = fs::read(data_dir.join(kkm_name)).expect("read production kkm1");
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
    let upos_kkm = fs::read(data_dir.join("upos.kkm1")).expect("read upos.kkm1");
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
    let manifest_path = root.join("data/BINARY.sha256");
    let manifest = fs::read_to_string(&manifest_path).expect("read data/BINARY.sha256");
    let lines: Vec<&str> = manifest.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(
        lines.len(),
        4,
        "data/BINARY.sha256 must list all 4 binary artifacts"
    );

    let expected_paths = [
        "data/lexicon.kkl1",
        "data/secim.kkm1",
        "data/lemma.kkm1",
        "data/upos.kkm1",
    ];
    for (line, exp_rel) in lines.iter().zip(expected_paths.iter()) {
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

    let kkl_bytes = fs::read(root.join("data/lexicon.kkl1")).expect("read lexicon.kkl1");
    assert_eq!(kkl_bytes.len(), 1_799_760);
    let kkl = Kkl1Reader::from_bytes(&kkl_bytes).expect("validate lexicon.kkl1");
    assert_eq!(kkl.header().flags, FLAG_INCLUDES_CORPUS_PROPER);
    assert_eq!(kkl.header().root_count, 66_770);
    assert_eq!(kkl.header().verified_root_count, 40_080);

    let secim_bytes = fs::read(root.join("data/secim.kkm1")).expect("read secim.kkm1");
    assert_eq!(secim_bytes.len(), 1_459_440);
    let secim =
        Kkm1ScalarReader::from_bytes(&secim_bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)
            .expect("validate secim.kkm1");
    assert_eq!(secim.header().quant_type, QuantType::I16Linear);
    assert_eq!(secim.header().entry_count, 165_529);

    let lemma_bytes = fs::read(root.join("data/lemma.kkm1")).expect("read lemma.kkm1");
    assert_eq!(lemma_bytes.len(), 1_074_296);
    let lemma = Kkm1ScalarReader::from_bytes(&lemma_bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH)
        .expect("validate lemma.kkm1");
    assert_eq!(lemma.header().quant_type, QuantType::I16Linear);
    assert_eq!(lemma.header().entry_count, 117_386);

    let upos_bytes = fs::read(root.join("data/upos.kkm1")).expect("read upos.kkm1");
    assert_eq!(upos_bytes.len(), 1_624_584);
    let upos =
        Kkm1UposReader::from_bytes(&upos_bytes, UPOS_SCHEMA_HASH).expect("validate upos.kkm1");
    assert_eq!(upos.header().quant_type, QuantType::I16Linear);
    assert_eq!(upos.header().entry_count, 112_055);
    assert_eq!(upos.subheader().posting_count, 197_639);
}

#[test]
fn cli_build_all_is_deterministic_across_two_runs_and_matches_data() {
    let bin = env!("CARGO_BIN_EXE_kokek-compiler");
    let data_dir = workspace_root().join("data");
    let tmp = std::env::temp_dir().join(format!("kokek-compiler-build-all-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let run1 = tmp.join("run1");
    let run2 = tmp.join("run2");

    let st1 = Command::new(bin)
        .args(["build-all", "--data-dir"])
        .arg(&data_dir)
        .arg("--output-dir")
        .arg(&run1)
        .args(["--manifest-prefix", "data", "--verify-accuracy"])
        .status()
        .expect("run build-all 1");
    assert!(st1.success());

    let st2 = Command::new(bin)
        .args(["build-all", "--data-dir"])
        .arg(&data_dir)
        .arg("--output-dir")
        .arg(&run2)
        .args(["--manifest-prefix", "data"])
        .status()
        .expect("run build-all 2");
    assert!(st2.success());

    for name in [
        "lexicon.kkl1",
        "secim.kkm1",
        "lemma.kkm1",
        "upos.kkm1",
        "BINARY.sha256",
    ] {
        let b1 = fs::read(run1.join(name)).expect("read run1");
        let b2 = fs::read(run2.join(name)).expect("read run2");
        let prod = fs::read(data_dir.join(name)).expect("read prod data");
        assert_eq!(b1, b2, "non-deterministic build-all output for {name}");
        assert_eq!(
            b1, prod,
            "production data/{name} differs from fresh build-all"
        );
    }

    // Also exercise `verify --verify-accuracy` CLI flag on scalar and UPOS models.
    let st3 = Command::new(bin)
        .args(["verify", "--kkm1"])
        .arg(run1.join("secim.kkm1"))
        .args(["--kind", "analysis", "--verify-accuracy"])
        .arg(data_dir.join("secim.bin"))
        .status()
        .expect("verify secim accuracy");
    assert!(st3.success());

    let st4 = Command::new(bin)
        .args(["verify", "--kkm1"])
        .arg(run1.join("upos.kkm1"))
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
    let manifest_path = data_dir.join("SLIM.sha256");
    let manifest = fs::read_to_string(&manifest_path).expect("read data/SLIM.sha256");
    let lines: Vec<&str> = manifest.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(
        lines.len(),
        2,
        "data/SLIM.sha256 must list lexicon_slim.kkl1 and secim_slim.kkm1"
    );

    let expected_paths = ["data/lexicon_slim.kkl1", "data/secim_slim.kkm1"];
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

    let kkl_bytes = fs::read(data_dir.join("lexicon_slim.kkl1")).expect("read lexicon_slim.kkl1");
    let kkl = Kkl1Reader::from_bytes(&kkl_bytes).expect("validate lexicon_slim.kkl1");
    assert_eq!(kkl.header().flags, 0);
    assert_eq!(kkl.header().root_count, 40_080);
    assert_eq!(kkl.header().verified_root_count, 40_080);
    assert_eq!(kkl.header().stem_count, 42_671);

    let secim_bytes = fs::read(data_dir.join("secim_slim.kkm1")).expect("read secim_slim.kkm1");
    let secim =
        Kkm1ScalarReader::from_bytes(&secim_bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)
            .expect("validate secim_slim.kkm1");
    assert_eq!(secim.header().quant_type, QuantType::I16Linear);
    assert_eq!(secim.header().entry_count, 61_557);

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
            "data",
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
        .args(["--prune-threshold", "1.45", "--manifest-prefix", "data"])
        .status()
        .expect("run build-slim 2");
    assert!(st2.success());

    for name in ["lexicon_slim.kkl1", "secim_slim.kkm1", "SLIM.sha256"] {
        let b1 = fs::read(run1.join(name)).expect("read run1 slim");
        let b2 = fs::read(run2.join(name)).expect("read run2 slim");
        let prod = fs::read(data_dir.join(name)).expect("read prod slim");
        assert_eq!(b1, b2, "non-deterministic build-slim output for {name}");
        assert_eq!(
            b1, prod,
            "production data/{name} differs from fresh build-slim"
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
