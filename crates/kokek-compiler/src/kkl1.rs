//! `KKL1` zero-copy compiled lexicon encoder and full validating reader.
//!
//! Implements `docs/specs/binary-formats.md` §3 and §6 byte-for-byte.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use crate::CompilerError;
use crate::dict_parser::{
    EXT_OPT_LAST_VOWEL_DROP, EXT_VALID_MASK, EXT_VULGAR, FLAG_HAS_COMPOUND_ROOT, FLAG_HAS_HAM_DIFF,
    FLAG_HAS_PRONUNCIATION, FLAG_HAS_VOWEL_STEM, FLAG_LAST_VOWEL_DROP, ParsedRoot, VOWEL_REQ_VOWEL,
    VSTEM_DROP_MOD, ascii_fold, generate_stems_with_tr, parse_abbreviations,
    parse_dict_line_with_meta, strip_circumflex, turkish_lower,
};
use crate::hash::{Sha256, crc32_update};
use crate::io_util::{
    encode_offset_2l, offset_2l_range, pad_to_align, read_u16_le, read_u32_le, read_u64_le,
    validate_offset_2l,
};
use crate::prefix::{
    NUM_PREFIX2_BUCKETS, cmp_ascii_folded, prefix2_bucket, starts_with_ascii_folded,
};

pub const KKL1_MAGIC: [u8; 4] = *b"KKL1";
pub const KKL1_VERSION: u16 = 2;
pub const KKL1_HEADER_SIZE: usize = 208;
pub const KKL1_SECTION_COUNT: usize = 17;
pub const KKL1_OFFSET_BLOCK: usize = 256;

/// Header flag bit 0: `1` for full 6-dict build, `0` for verified-only 5-dict `--slim` build.
pub const FLAG_INCLUDES_CORPUS_PROPER: u16 = 0x0001;

/// Abbreviation entry flag bit 0: collides with a lowercase Turkish dictionary word/imperative.
pub const ABBR_COLLIDES_WITH_WORD: u8 = 0x01;

/// Maximum `root_id` encodable in 22 bits of `StemRecord`.
const MAX_ROOT_COUNT: usize = 0x003F_FFFF;

/// Canonical section indices inside the 208-byte `KKL2` (`version = 2`) header directory.
pub const SEC_STRING_POOL: usize = 0;
pub const SEC_G_PREFIX2: usize = 1;
pub const SEC_G_STR_OFF_2L: usize = 2;
pub const SEC_G_REC_START_2L: usize = 3;
pub const SEC_G_RECORDS: usize = 4;
pub const SEC_A_PREFIX2: usize = 5;
pub const SEC_A_TGT_START_2L: usize = 6;
pub const SEC_A_TARGETS: usize = 7;
pub const SEC_ROOT_STEM_ID: usize = 8;
pub const SEC_ROOT_FLAGS: usize = 9;
pub const SEC_ROOT_POS: usize = 10;
pub const SEC_EXTRA_HAM: usize = 11;
pub const SEC_EXTRA_PRON: usize = 12;
pub const SEC_EXTRA_COMP: usize = 13;
pub const SEC_EXTRA_VSTEM: usize = 14;
pub const SEC_ABBREVIATIONS: usize = 15;
pub const SEC_EXTRA_ATTRS: usize = 16;

/// Canonical Zemberek source files in deterministic loading order.
pub const VERIFIED_DICT_FILES: [&str; 5] = [
    "master-dictionary.dict",
    "non-tdk.dict",
    "proper.dict",
    "person-names.dict",
    "abbreviations.dict",
];
pub const CORPUS_PROPER_DICT_FILE: &str = "proper-from-corpus.dict";
pub const ABBREVIATIONS_TXT_FILE: &str = "noktali-kisaltmalar.txt";

/// Options controlling offline `KKL1` compilation.
#[derive(Clone, Copy, Debug)]
pub struct Kkl1Options {
    /// When `true` (default), includes `proper-from-corpus.dict` and sets
    /// `FLAG_INCLUDES_CORPUS_PROPER`. When `false` (`--slim`), emits the 5 verified dicts only.
    pub include_corpus_proper: bool,
}

impl Default for Kkl1Options {
    fn default() -> Self {
        Self {
            include_corpus_proper: true,
        }
    }
}

/// Raw in-memory source inputs for deterministic `KKL1` compilation.
pub struct Kkl1Sources<'a> {
    pub master_dict: &'a str,
    pub non_tdk_dict: &'a str,
    pub proper_dict: &'a str,
    pub person_names_dict: &'a str,
    pub abbreviations_dict: &'a str,
    pub corpus_proper_dict: Option<&'a str>,
    pub dotted_abbreviations_txt: &'a str,
}

/// Parsed `KKL2` (`version = 2`) 208-byte header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kkl1Header {
    pub version: u16,
    pub flags: u16,
    pub lexicon_hash: u64,
    pub crc32: u32,
    pub root_count: u32,
    pub verified_root_count: u32,
    pub stem_count: u32,
    pub stem_record_count: u32,
    pub ascii_stem_count: u32,
    pub ascii_target_count: u32,
    pub abbr_count: u32,
    pub extra_ham_count: u32,
    pub extra_pron_count: u32,
    pub extra_comp_count: u32,
    pub extra_vstem_count: u32,
    pub extra_attr_count: u32,
    pub sections: [(u32, u32); KKL1_SECTION_COUNT],
}

/// Bitpacked 4-byte `StemRecord` (`GovdeRecord`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StemRecord(pub u32);

impl StemRecord {
    #[inline]
    pub fn pack(
        root_id: u32,
        vowel_req: u8,
        modified_pronoun: bool,
        compound_stem: bool,
        verb_stem_kind: u8,
        is_canonical_root: bool,
    ) -> Self {
        let raw = (root_id & 0x003F_FFFF)
            | (u32::from(vowel_req & 0x03) << 22)
            | (u32::from(modified_pronoun) << 24)
            | (u32::from(compound_stem) << 25)
            | (u32::from(verb_stem_kind & 0x0F) << 26)
            | (u32::from(is_canonical_root) << 30);
        Self(raw)
    }

    #[inline]
    pub fn root_id(self) -> u32 {
        self.0 & 0x003F_FFFF
    }

    #[inline]
    pub fn vowel_req(self) -> u8 {
        ((self.0 >> 22) & 0x03) as u8
    }

    #[inline]
    pub fn modified_pronoun(self) -> bool {
        ((self.0 >> 24) & 1) != 0
    }

    #[inline]
    pub fn compound_stem(self) -> bool {
        ((self.0 >> 25) & 1) != 0
    }

    #[inline]
    pub fn verb_stem_kind(self) -> u8 {
        ((self.0 >> 26) & 0x0F) as u8
    }

    #[inline]
    pub fn is_canonical_root(self) -> bool {
        ((self.0 >> 30) & 1) != 0
    }
}

/// Output of `KKL1` compilation.
pub struct Kkl1BuildOutput {
    pub bytes: Vec<u8>,
    pub header: Kkl1Header,
}

/// Compiles a Zemberek dictionary directory (`data/zemberek/`) into a byte-exact `KKL1` image.
#[cfg(not(target_arch = "wasm32"))]
pub fn encode_kkl1_from_dir(
    zemberek_dir: &Path,
    opts: Kkl1Options,
) -> Result<Kkl1BuildOutput, CompilerError> {
    let read = |name: &str| -> Result<String, CompilerError> {
        Ok(fs::read_to_string(zemberek_dir.join(name))?)
    };
    let master = read(VERIFIED_DICT_FILES[0])?;
    let non_tdk = read(VERIFIED_DICT_FILES[1])?;
    let proper = read(VERIFIED_DICT_FILES[2])?;
    let person_names = read(VERIFIED_DICT_FILES[3])?;
    let abbrev_dict = read(VERIFIED_DICT_FILES[4])?;
    let corpus_proper = if opts.include_corpus_proper {
        Some(read(CORPUS_PROPER_DICT_FILE)?)
    } else {
        None
    };
    let dotted_abbr = read(ABBREVIATIONS_TXT_FILE)?;

    encode_kkl1_from_sources(&Kkl1Sources {
        master_dict: &master,
        non_tdk_dict: &non_tdk,
        proper_dict: &proper,
        person_names_dict: &person_names,
        abbreviations_dict: &abbrev_dict,
        corpus_proper_dict: corpus_proper.as_deref(),
        dotted_abbreviations_txt: &dotted_abbr,
    })
}

/// Compiles in-memory dictionary sources into a byte-exact `KKL1` image.
pub fn encode_kkl1_from_sources(
    sources: &Kkl1Sources<'_>,
) -> Result<Kkl1BuildOutput, CompilerError> {
    // 1. Compute deterministic lexicon_hash: first 8 bytes (LE u64) of SHA-256 over canonical stream.
    let mut sha = Sha256::new();
    sha.update(sources.master_dict.as_bytes());
    sha.update(sources.non_tdk_dict.as_bytes());
    sha.update(sources.proper_dict.as_bytes());
    sha.update(sources.person_names_dict.as_bytes());
    sha.update(sources.abbreviations_dict.as_bytes());
    if let Some(corpus) = sources.corpus_proper_dict {
        sha.update(corpus.as_bytes());
    }
    sha.update(sources.dotted_abbreviations_txt.as_bytes());
    let digest = sha.finalize();
    let lexicon_hash = u64::from_le_bytes([
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
    ]);

    // 2. Parse & deduplicate roots in Zemberek canonical order.
    let mut seen: HashSet<ParsedRoot> = HashSet::new();
    let mut vowel_drop_roots: HashSet<(String, u8)> = HashSet::new();
    let mut verified_roots: Vec<(usize, ParsedRoot, Option<String>)> = Vec::new();
    let mut corpus_roots: Vec<(usize, ParsedRoot, Option<String>)> = Vec::new();
    let mut orig_idx = 0usize;

    for text in [
        sources.master_dict,
        sources.non_tdk_dict,
        sources.proper_dict,
        sources.person_names_dict,
        sources.abbreviations_dict,
    ] {
        for line in text.lines() {
            if let Some(mut parsed) = parse_dict_line_with_meta(line) {
                if (parsed.root.flags & FLAG_LAST_VOWEL_DROP) != 0 {
                    vowel_drop_roots.insert((parsed.root.kok.clone(), parsed.root.pos));
                } else if let Some(ref target) = parsed.ref_target {
                    let ref_base = target.split('_').next().unwrap_or(target.as_str());
                    let ref_kok = strip_circumflex(&turkish_lower(ref_base));
                    if ref_kok == parsed.root.kok
                        && vowel_drop_roots.contains(&(parsed.root.kok.clone(), parsed.root.pos))
                    {
                        parsed.root.ext_flags |= EXT_OPT_LAST_VOWEL_DROP;
                    }
                }
                if seen.insert(parsed.root.clone()) {
                    verified_roots.push((orig_idx, parsed.root, parsed.tr_stem));
                    orig_idx += 1;
                }
            }
        }
    }
    if let Some(corpus) = sources.corpus_proper_dict {
        for line in corpus.lines() {
            if let Some(parsed) = parse_dict_line_with_meta(line)
                && seen.insert(parsed.root.clone())
            {
                corpus_roots.push((orig_idx, parsed.root, parsed.tr_stem));
                orig_idx += 1;
            }
        }
    }

    // Stably sort each partition by (kok UTF-8 bytes, original_index).
    verified_roots
        .sort_by(|(ia, a, _), (ib, b, _)| a.kok.as_bytes().cmp(b.kok.as_bytes()).then(ia.cmp(ib)));
    corpus_roots
        .sort_by(|(ia, a, _), (ib, b, _)| a.kok.as_bytes().cmp(b.kok.as_bytes()).then(ia.cmp(ib)));

    let verified_root_count = verified_roots.len();
    let mut roots: Vec<(ParsedRoot, Option<String>)> =
        Vec::with_capacity(verified_roots.len() + corpus_roots.len());
    roots.extend(verified_roots.into_iter().map(|(_, r, tr)| (r, tr)));
    roots.extend(corpus_roots.into_iter().map(|(_, r, tr)| (r, tr)));

    if roots.is_empty() || roots.len() > MAX_ROOT_COUNT {
        return Err(CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "root_count out of valid range (1..=0x3F_FFFF)",
        });
    }

    // 3. Generate surface stems (BTreeMap keeps UTF-8 sorted order) & ASCII-folded stems.
    let mut stem_map: BTreeMap<String, Vec<StemRecord>> = BTreeMap::new();
    let mut ascii_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut vowel_stems: Vec<Option<String>> = vec![None; roots.len()];

    for (root_idx, (root, tr_stem)) in roots.iter().enumerate() {
        let rid = root_idx as u32;
        for st in generate_stems_with_tr(root, tr_stem.as_deref()) {
            if st.vowel_req == VOWEL_REQ_VOWEL && st.verb_stem_kind != VSTEM_DROP_MOD {
                vowel_stems[root_idx] = Some(st.surface.clone());
            }
            let is_canon = st.surface == root.kok;
            let rec = StemRecord::pack(
                rid,
                st.vowel_req,
                st.modified_pronoun,
                st.compound_stem,
                st.verb_stem_kind,
                is_canon,
            );
            let is_new = !stem_map.contains_key(&st.surface);
            if is_new {
                let folded = ascii_fold(&st.surface);
                if folded != st.surface {
                    ascii_map
                        .entry(folded)
                        .or_default()
                        .insert(st.surface.clone());
                }
            }
            stem_map.entry(st.surface).or_default().push(rec);
        }
    }

    // 4. Build contiguous UTF-8 string_pool (sorted stems first), stem_to_id, g_prefix2, g_str_off,
    //    g_rec_start, g_records.
    let stem_count = stem_map.len();
    let mut stem_to_id: HashMap<String, u32> = HashMap::with_capacity(stem_count);
    let mut string_pool: Vec<u8> = Vec::with_capacity(stem_count * 8);
    let mut intern_map: HashMap<String, (u32, u16)> = HashMap::with_capacity(stem_count + 4096);
    let mut g_prefix2_counts = [0u32; NUM_PREFIX2_BUCKETS + 1];
    let mut g_str_offs: Vec<u32> = Vec::with_capacity(stem_count + 1);
    let mut g_rec_starts: Vec<u32> = Vec::with_capacity(stem_count + 1);
    let mut g_records: Vec<u32> = Vec::with_capacity(stem_count + stem_count / 8);

    for (stem_idx, (surface, records)) in stem_map.into_iter().enumerate() {
        let sid = stem_idx as u32;
        let off = u32::try_from(string_pool.len()).map_err(|_| CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "string_pool exceeds u32::MAX",
        })?;
        let len = u16::try_from(surface.len()).map_err(|_| CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "stem string exceeds u16::MAX",
        })?;
        g_str_offs.push(off);
        string_pool.extend_from_slice(surface.as_bytes());
        g_prefix2_counts[prefix2_bucket(&surface) + 1] += 1;

        g_rec_starts.push(g_records.len() as u32);
        for rec in records {
            g_records.push(rec.0);
        }

        intern_map.insert(surface.clone(), (off, len));
        stem_to_id.insert(surface, sid);
    }
    g_str_offs.push(u32::try_from(string_pool.len()).map_err(|_| {
        CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "string_pool exceeds u32::MAX",
        }
    })?);
    g_rec_starts.push(g_records.len() as u32);

    for i in 1..g_prefix2_counts.len() {
        g_prefix2_counts[i] += g_prefix2_counts[i - 1];
    }

    // Intern helper for deduplicated extra strings (reuses stem slice on exact match).
    let mut intern_str = |s: &str| -> Result<(u32, u16), CompilerError> {
        if let Some(&r) = intern_map.get(s) {
            return Ok(r);
        }
        let off = u32::try_from(string_pool.len()).map_err(|_| CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "string_pool exceeds u32::MAX",
        })?;
        let len = u16::try_from(s.len()).map_err(|_| CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "extra string exceeds u16::MAX",
        })?;
        string_pool.extend_from_slice(s.as_bytes());
        intern_map.insert(s.to_string(), (off, len));
        Ok((off, len))
    };

    // 5. Build ASCII table A (sorted by ASCII key, targets sorted ascending by StemId).
    let ascii_stem_count = ascii_map.len();
    let mut a_prefix2_counts = [0u32; NUM_PREFIX2_BUCKETS + 1];
    let mut a_tgt_starts: Vec<u32> = Vec::with_capacity(ascii_stem_count + 1);
    let mut a_targets: Vec<u32> = Vec::with_capacity(ascii_stem_count + ascii_stem_count / 16);

    for (ascii_key, surfaces) in ascii_map {
        a_prefix2_counts[prefix2_bucket(&ascii_key) + 1] += 1;
        a_tgt_starts.push(a_targets.len() as u32);
        let mut sids: Vec<u32> = surfaces
            .into_iter()
            .map(|surf| {
                stem_to_id
                    .get(&surf)
                    .copied()
                    .ok_or(CompilerError::InvalidLayout {
                        format: "KKL1",
                        detail: "ASCII target stem missing from G",
                    })
            })
            .collect::<Result<_, _>>()?;
        sids.sort_unstable();
        a_targets.extend(sids);
    }
    a_tgt_starts.push(a_targets.len() as u32);
    for i in 1..a_prefix2_counts.len() {
        a_prefix2_counts[i] += a_prefix2_counts[i - 1];
    }

    // 6. Build SoA root tables & 5 sorted sparse extra tables (incl. Section 16 extra_attrs).
    let mut root_stem_ids: Vec<u32> = Vec::with_capacity(roots.len());
    let mut root_flags: Vec<u16> = Vec::with_capacity(roots.len());
    let mut root_pos: Vec<u8> = Vec::with_capacity(roots.len());

    let mut extra_ham: Vec<(u32, u32, u16)> = Vec::new();
    let mut extra_pron: Vec<(u32, u32, u16)> = Vec::new();
    let mut extra_comp: Vec<(u32, u32, u16)> = Vec::new();
    let mut extra_vstem: Vec<(u32, u32)> = Vec::new();
    let mut extra_attrs: Vec<(u32, u16)> = Vec::new();

    for (idx, (root, _)) in roots.iter().enumerate() {
        let rid = idx as u32;
        let sid = *stem_to_id
            .get(&root.kok)
            .ok_or(CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "root kok missing from G",
            })?;
        let mut fl = root.flags & 0x0FFF;
        if root.ham != root.kok {
            fl |= FLAG_HAS_HAM_DIFF;
            let (o, l) = intern_str(&root.ham)?;
            extra_ham.push((rid, o, l));
        }
        if !root.okunuslar.is_empty() {
            fl |= FLAG_HAS_PRONUNCIATION;
            for pron in &root.okunuslar {
                let (o, l) = intern_str(pron)?;
                extra_pron.push((rid, o, l));
            }
        }
        if let Some(ref comp) = root.bilesik_kok {
            fl |= FLAG_HAS_COMPOUND_ROOT;
            let (o, l) = intern_str(comp)?;
            extra_comp.push((rid, o, l));
        }
        if let Some(ref vs) = vowel_stems[idx] {
            fl |= FLAG_HAS_VOWEL_STEM;
            let vsid = *stem_to_id.get(vs).ok_or(CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "vowel stem missing from G",
            })?;
            extra_vstem.push((rid, vsid));
        }
        if root.ext_flags != 0 {
            extra_attrs.push((rid, root.ext_flags & EXT_VALID_MASK));
        }
        root_stem_ids.push(sid);
        root_flags.push(fl);
        root_pos.push(root.pos);
    }

    // 7. Build sorted abbreviations table.
    let abbrs = parse_abbreviations(sources.dotted_abbreviations_txt, sources.master_dict);
    let mut abbr_bytes: Vec<u8> = Vec::with_capacity(abbrs.len() * 8);
    for (abbr, collides) in &abbrs {
        let (o, l) = intern_str(abbr)?;
        abbr_bytes.extend_from_slice(&o.to_le_bytes());
        abbr_bytes.extend_from_slice(&l.to_le_bytes());
        abbr_bytes.push(if *collides {
            ABBR_COLLIDES_WITH_WORD
        } else {
            0
        });
        abbr_bytes.push(0);
    }

    // 8. Serialize all 17 sections.
    let encode_u32_slice = |s: &[u32]| -> Vec<u8> {
        let mut b = Vec::with_capacity(s.len() * 4);
        for &v in s {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    };
    let encode_u16_slice = |s: &[u16]| -> Vec<u8> {
        let mut b = Vec::with_capacity(s.len() * 2);
        for &v in s {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    };
    let encode_extra_str = |v: &[(u32, u32, u16)]| -> Vec<u8> {
        let mut b = Vec::with_capacity(v.len() * 12);
        for &(rid, off, len) in v {
            b.extend_from_slice(&rid.to_le_bytes());
            b.extend_from_slice(&off.to_le_bytes());
            b.extend_from_slice(&len.to_le_bytes());
            b.extend_from_slice(&0u16.to_le_bytes());
        }
        b
    };
    let encode_extra_vstem = |v: &[(u32, u32)]| -> Vec<u8> {
        let mut b = Vec::with_capacity(v.len() * 8);
        for &(rid, sid) in v {
            b.extend_from_slice(&rid.to_le_bytes());
            b.extend_from_slice(&sid.to_le_bytes());
        }
        b
    };
    let encode_extra_attrs = |v: &[(u32, u16)]| -> Vec<u8> {
        let mut b = Vec::with_capacity(v.len() * 8);
        for &(rid, ext) in v {
            b.extend_from_slice(&rid.to_le_bytes());
            b.extend_from_slice(&ext.to_le_bytes());
            b.extend_from_slice(&0u16.to_le_bytes());
        }
        b
    };

    let section_payloads: [Vec<u8>; KKL1_SECTION_COUNT] = [
        string_pool,
        encode_u32_slice(&g_prefix2_counts),
        encode_offset_2l(&g_str_offs, KKL1_OFFSET_BLOCK, "KKL1")?,
        encode_offset_2l(&g_rec_starts, KKL1_OFFSET_BLOCK, "KKL1")?,
        encode_u32_slice(&g_records),
        encode_u32_slice(&a_prefix2_counts),
        encode_offset_2l(&a_tgt_starts, KKL1_OFFSET_BLOCK, "KKL1")?,
        encode_u32_slice(&a_targets),
        encode_u32_slice(&root_stem_ids),
        encode_u16_slice(&root_flags),
        root_pos,
        encode_extra_str(&extra_ham),
        encode_extra_str(&extra_pron),
        encode_extra_str(&extra_comp),
        encode_extra_vstem(&extra_vstem),
        abbr_bytes,
        encode_extra_attrs(&extra_attrs),
    ];

    let total_est: usize = KKL1_HEADER_SIZE
        + section_payloads.iter().map(Vec::len).sum::<usize>()
        + KKL1_SECTION_COUNT * 4
        + 8;
    let mut buf = Vec::with_capacity(total_est);
    buf.resize(KKL1_HEADER_SIZE, 0);

    let mut sections = [(0u32, 0u32); KKL1_SECTION_COUNT];
    for (idx, payload) in section_payloads.iter().enumerate() {
        pad_to_align(&mut buf, 4);
        let off = u32::try_from(buf.len()).map_err(|_| CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "KKL1 file size exceeds u32::MAX",
        })?;
        let len = u32::try_from(payload.len()).map_err(|_| CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "KKL1 section size exceeds u32::MAX",
        })?;
        sections[idx] = (off, len);
        buf.extend_from_slice(payload);
    }
    pad_to_align(&mut buf, 8);

    // 9. Write 208-byte header and compute IEEE CRC-32 over 0..16 || 20..file_len.
    let flags = if sources.corpus_proper_dict.is_some() {
        FLAG_INCLUDES_CORPUS_PROPER
    } else {
        0
    };
    let mut header = Kkl1Header {
        version: KKL1_VERSION,
        flags,
        lexicon_hash,
        crc32: 0,
        root_count: roots.len() as u32,
        verified_root_count: verified_root_count as u32,
        stem_count: stem_count as u32,
        stem_record_count: g_records.len() as u32,
        ascii_stem_count: ascii_stem_count as u32,
        ascii_target_count: a_targets.len() as u32,
        abbr_count: abbrs.len() as u32,
        extra_ham_count: extra_ham.len() as u32,
        extra_pron_count: extra_pron.len() as u32,
        extra_comp_count: extra_comp.len() as u32,
        extra_vstem_count: extra_vstem.len() as u32,
        extra_attr_count: extra_attrs.len() as u32,
        sections,
    };

    buf[0..4].copy_from_slice(&KKL1_MAGIC);
    buf[4..6].copy_from_slice(&header.version.to_le_bytes());
    buf[6..8].copy_from_slice(&header.flags.to_le_bytes());
    buf[8..16].copy_from_slice(&header.lexicon_hash.to_le_bytes());
    // 16..20 is crc32 (filled after calculation).
    buf[20..24].copy_from_slice(&header.root_count.to_le_bytes());
    buf[24..28].copy_from_slice(&header.verified_root_count.to_le_bytes());
    buf[28..32].copy_from_slice(&header.stem_count.to_le_bytes());
    buf[32..36].copy_from_slice(&header.stem_record_count.to_le_bytes());
    buf[36..40].copy_from_slice(&header.ascii_stem_count.to_le_bytes());
    buf[40..44].copy_from_slice(&header.ascii_target_count.to_le_bytes());
    buf[44..48].copy_from_slice(&header.abbr_count.to_le_bytes());
    buf[48..52].copy_from_slice(&header.extra_ham_count.to_le_bytes());
    buf[52..56].copy_from_slice(&header.extra_pron_count.to_le_bytes());
    buf[56..60].copy_from_slice(&header.extra_comp_count.to_le_bytes());
    buf[60..64].copy_from_slice(&header.extra_vstem_count.to_le_bytes());
    buf[64..68].copy_from_slice(&header.extra_attr_count.to_le_bytes());
    // 68..72 is reserved u32 (0).
    buf[68..72].copy_from_slice(&0u32.to_le_bytes());
    for (idx, &(off, len)) in header.sections.iter().enumerate() {
        let base = 72 + idx * 8;
        buf[base..base + 4].copy_from_slice(&off.to_le_bytes());
        buf[base + 4..base + 8].copy_from_slice(&len.to_le_bytes());
    }

    let crc = crc32_update(crc32_update(0, &buf[0..16]), &buf[20..]);
    header.crc32 = crc;
    buf[16..20].copy_from_slice(&crc.to_le_bytes());

    Ok(Kkl1BuildOutput { bytes: buf, header })
}

/// Zero-copy, fully validating `KKL1` reader implementing every rule in
/// `docs/specs/binary-formats.md` §3 and §6 (zero `unsafe`, zero heap allocations on lookup).
pub struct Kkl1Reader<'a> {
    bytes: &'a [u8],
    header: Kkl1Header,
    string_pool: &'a str,
}

impl<'a> Kkl1Reader<'a> {
    /// Validates all header, checksum, UTF-8, section alignment, monotonicity, and bounds
    /// invariants from `docs/specs/binary-formats.md` §6 (`KKL2` `version = 2`).
    pub fn from_bytes(bytes: &'a [u8]) -> Result<Self, CompilerError> {
        // Step 1: check magic + version first so even a bare 192-byte v1 header reports
        // `UnsupportedVersion` cleanly while shorter slices report `TruncatedData`.
        if bytes.len() < 8 {
            return Err(CompilerError::TruncatedData {
                format: "KKL1",
                expected_min: KKL1_HEADER_SIZE,
                actual: bytes.len(),
            });
        }
        // Step 2: magic.
        let found_magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
        if found_magic != KKL1_MAGIC {
            return Err(CompilerError::InvalidMagic {
                expected: KKL1_MAGIC,
                found: found_magic,
            });
        }
        // Step 3: version.
        let version = read_u16_le(bytes, 4).ok_or(CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "cannot read version",
        })?;
        if version != KKL1_VERSION {
            return Err(CompilerError::UnsupportedVersion {
                format: "KKL1",
                found: version,
                supported: KKL1_VERSION,
            });
        }
        if bytes.len() < KKL1_HEADER_SIZE {
            return Err(CompilerError::TruncatedData {
                format: "KKL1",
                expected_min: KKL1_HEADER_SIZE,
                actual: bytes.len(),
            });
        }
        // Step 4: flags.
        let flags = read_u16_le(bytes, 6).ok_or(CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "cannot read flags",
        })?;
        if (flags & !FLAG_INCLUDES_CORPUS_PROPER) != 0 {
            return Err(CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "unknown KKL1 flags",
            });
        }
        let lexicon_hash = read_u64_le(bytes, 8).ok_or(CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "cannot read lexicon_hash",
        })?;
        let crc32_expected = read_u32_le(bytes, 16).ok_or(CompilerError::InvalidLayout {
            format: "KKL1",
            detail: "cannot read crc32",
        })?;
        // Step 5: IEEE CRC-32.
        let crc32_actual = crc32_update(crc32_update(0, &bytes[0..16]), &bytes[20..]);
        if crc32_actual != crc32_expected {
            return Err(CompilerError::CorruptChecksum {
                format: "KKL1",
                expected: crc32_expected,
                actual: crc32_actual,
            });
        }

        let u32_at = |off| {
            read_u32_le(bytes, off).ok_or(CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "header read out of bounds",
            })
        };
        let root_count = u32_at(20)?;
        let verified_root_count = u32_at(24)?;
        let stem_count = u32_at(28)?;
        let stem_record_count = u32_at(32)?;
        let ascii_stem_count = u32_at(36)?;
        let ascii_target_count = u32_at(40)?;
        let abbr_count = u32_at(44)?;
        let extra_ham_count = u32_at(48)?;
        let extra_pron_count = u32_at(52)?;
        let extra_comp_count = u32_at(56)?;
        let extra_vstem_count = u32_at(60)?;
        let extra_attr_count = u32_at(64)?;
        let reserved = u32_at(68)?;
        if reserved != 0 {
            return Err(CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "non-zero reserved header field",
            });
        }

        // Step 6: count invariants.
        if verified_root_count > root_count
            || (root_count as usize) > MAX_ROOT_COUNT
            || stem_count == 0
        {
            return Err(CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "invalid root_count / verified_root_count / stem_count",
            });
        }

        let mut sections = [(0u32, 0u32); KKL1_SECTION_COUNT];
        for (idx, slot) in sections.iter_mut().enumerate() {
            let base = 72 + idx * 8;
            let off = u32_at(base)?;
            let len = u32_at(base + 4)?;
            // Step 7: section alignment and bounds.
            if (off as usize) < KKL1_HEADER_SIZE || !off.is_multiple_of(4) {
                return Err(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail: "section offset before header end or not 4-byte aligned",
                });
            }
            let end =
                (off as usize)
                    .checked_add(len as usize)
                    .ok_or(CompilerError::InvalidLayout {
                        format: "KKL1",
                        detail: "section range overflow",
                    })?;
            if end > bytes.len() {
                return Err(CompilerError::TruncatedData {
                    format: "KKL1",
                    expected_min: end,
                    actual: bytes.len(),
                });
            }
            *slot = (off, len);
        }

        let header = Kkl1Header {
            version,
            flags,
            lexicon_hash,
            crc32: crc32_expected,
            root_count,
            verified_root_count,
            stem_count,
            stem_record_count,
            ascii_stem_count,
            ascii_target_count,
            abbr_count,
            extra_ham_count,
            extra_pron_count,
            extra_comp_count,
            extra_vstem_count,
            extra_attr_count,
            sections,
        };

        let sec = |idx: usize| -> &'a [u8] {
            let (off, len) = header.sections[idx];
            &bytes[off as usize..(off as usize) + (len as usize)]
        };

        // Step 7 continued: verify exact byte lengths of fixed-width sections (32-bit safe).
        let check_len = |idx: usize, expected: Option<usize>, detail: &'static str| {
            if expected != Some(sec(idx).len()) {
                Err(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail,
                })
            } else {
                Ok(())
            }
        };
        check_len(
            SEC_G_PREFIX2,
            (NUM_PREFIX2_BUCKETS + 1).checked_mul(4),
            "g_prefix2 byte length mismatch",
        )?;
        check_len(
            SEC_G_RECORDS,
            (stem_record_count as usize).checked_mul(4),
            "g_records byte length mismatch",
        )?;
        check_len(
            SEC_A_PREFIX2,
            (NUM_PREFIX2_BUCKETS + 1).checked_mul(4),
            "a_prefix2 byte length mismatch",
        )?;
        check_len(
            SEC_A_TARGETS,
            (ascii_target_count as usize).checked_mul(4),
            "a_targets byte length mismatch",
        )?;
        check_len(
            SEC_ROOT_STEM_ID,
            (root_count as usize).checked_mul(4),
            "root_stem_id byte length mismatch",
        )?;
        check_len(
            SEC_ROOT_FLAGS,
            (root_count as usize).checked_mul(2),
            "root_flags byte length mismatch",
        )?;
        check_len(
            SEC_ROOT_POS,
            Some(root_count as usize),
            "root_pos byte length mismatch",
        )?;
        check_len(
            SEC_EXTRA_HAM,
            (extra_ham_count as usize).checked_mul(12),
            "extra_ham byte length mismatch",
        )?;
        check_len(
            SEC_EXTRA_PRON,
            (extra_pron_count as usize).checked_mul(12),
            "extra_pron byte length mismatch",
        )?;
        check_len(
            SEC_EXTRA_COMP,
            (extra_comp_count as usize).checked_mul(12),
            "extra_comp byte length mismatch",
        )?;
        check_len(
            SEC_EXTRA_VSTEM,
            (extra_vstem_count as usize).checked_mul(8),
            "extra_vstem byte length mismatch",
        )?;
        check_len(
            SEC_ABBREVIATIONS,
            (abbr_count as usize).checked_mul(8),
            "abbreviations byte length mismatch",
        )?;
        check_len(
            SEC_EXTRA_ATTRS,
            (extra_attr_count as usize).checked_mul(8),
            "extra_attrs byte length mismatch",
        )?;

        // Step 8: UTF-8 string pool validation.
        let string_pool = std::str::from_utf8(sec(SEC_STRING_POOL)).map_err(|_| {
            CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "invalid UTF-8 in string_pool",
            }
        })?;

        // Step 9: prefix2 monotonicity + Offset2L sentinels & superblock rel_offset[sb*256]==0.
        let check_prefix2 = |slice: &[u8], expected_end: u32, detail: &'static str| {
            let mut prev = 0u32;
            for i in 0..=NUM_PREFIX2_BUCKETS {
                let v = read_u32_le(slice, i * 4).ok_or(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail,
                })?;
                if (i == 0 && v != 0) || v < prev {
                    return Err(CompilerError::InvalidLayout {
                        format: "KKL1",
                        detail,
                    });
                }
                prev = v;
            }
            if prev != expected_end {
                return Err(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail,
                });
            }
            Ok(())
        };
        check_prefix2(sec(SEC_G_PREFIX2), stem_count, "invalid g_prefix2 table")?;
        check_prefix2(
            sec(SEC_A_PREFIX2),
            ascii_stem_count,
            "invalid a_prefix2 table",
        )?;

        let g_str_end = validate_offset_2l(
            sec(SEC_G_STR_OFF_2L),
            stem_count as usize,
            KKL1_OFFSET_BLOCK,
            "KKL1",
        )?;
        if (g_str_end as usize) > string_pool.len() {
            return Err(CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "g_str_off_2l exceeds string_pool length",
            });
        }
        let g_rec_end = validate_offset_2l(
            sec(SEC_G_REC_START_2L),
            stem_count as usize,
            KKL1_OFFSET_BLOCK,
            "KKL1",
        )?;
        if g_rec_end != stem_record_count {
            return Err(CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "g_rec_start_2l sentinel != stem_record_count",
            });
        }
        let a_tgt_end = validate_offset_2l(
            sec(SEC_A_TGT_START_2L),
            ascii_stem_count as usize,
            KKL1_OFFSET_BLOCK,
            "KKL1",
        )?;
        if a_tgt_end != ascii_target_count {
            return Err(CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "a_tgt_start_2l sentinel != ascii_target_count",
            });
        }

        // Step 10: full bounds & UTF-8 char-boundary checks.
        for sid in 0..stem_count as usize {
            let (s, e) = offset_2l_range(
                sec(SEC_G_STR_OFF_2L),
                stem_count as usize,
                KKL1_OFFSET_BLOCK,
                sid,
            )
            .ok_or(CompilerError::InvalidLayout {
                format: "KKL1",
                detail: "g_str_off_2l range out of bounds",
            })?;
            if !string_pool.is_char_boundary(s as usize)
                || !string_pool.is_char_boundary(e as usize)
            {
                return Err(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail: "stem slice is not on UTF-8 char boundaries",
                });
            }
        }
        for &pos in sec(SEC_ROOT_POS) {
            if !(1..=19).contains(&pos) {
                return Err(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail: "root_pos outside 1..=19",
                });
            }
        }
        let root_sid_sec = sec(SEC_ROOT_STEM_ID);
        for i in 0..root_count as usize {
            let sid = read_u32_le(root_sid_sec, i * 4).unwrap_or(u32::MAX);
            if sid >= stem_count {
                return Err(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail: "root_stem_id out of range",
                });
            }
        }
        let a_tgt_sec = sec(SEC_A_TARGETS);
        for i in 0..ascii_target_count as usize {
            let sid = read_u32_le(a_tgt_sec, i * 4).unwrap_or(u32::MAX);
            if sid >= stem_count {
                return Err(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail: "a_targets stem_id out of range",
                });
            }
        }
        let g_rec_sec = sec(SEC_G_RECORDS);
        for i in 0..stem_record_count as usize {
            let raw = read_u32_le(g_rec_sec, i * 4).unwrap_or(u32::MAX);
            let rec = StemRecord(raw);
            if rec.root_id() >= root_count
                || rec.vowel_req() == 3
                || rec.verb_stem_kind() > 9
                || (raw >> 31) != 0
            {
                return Err(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail: "invalid StemRecord bitfield",
                });
            }
        }

        let check_str_ref = |off: u32, len: u16| -> Result<(), CompilerError> {
            let s = off as usize;
            let e = s
                .checked_add(len as usize)
                .ok_or(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail: "StrRef overflow",
                })?;
            if e > string_pool.len()
                || !string_pool.is_char_boundary(s)
                || !string_pool.is_char_boundary(e)
            {
                return Err(CompilerError::InvalidLayout {
                    format: "KKL1",
                    detail: "StrRef out of bounds or invalid char boundary",
                });
            }
            Ok(())
        };

        for idx in [SEC_EXTRA_HAM, SEC_EXTRA_COMP] {
            let s = sec(idx);
            let count = s.len() / 12;
            let mut prev_rid: Option<u32> = None;
            for i in 0..count {
                let rid = read_u32_le(s, i * 12).unwrap_or(u32::MAX);
                let off = read_u32_le(s, i * 12 + 4).unwrap_or(u32::MAX);
                let len = read_u16_le(s, i * 12 + 8).unwrap_or(u16::MAX);
                let pad = read_u16_le(s, i * 12 + 10).unwrap_or(1);
                if rid >= root_count || pad != 0 || prev_rid.is_some_and(|p| rid <= p) {
                    return Err(CompilerError::InvalidLayout {
                        format: "KKL1",
                        detail: "invalid sparse extra string entry",
                    });
                }
                check_str_ref(off, len)?;
                prev_rid = Some(rid);
            }
        }
        // Section 12 (`extra_pron`) allows contiguous duplicate `root_id` records for
        // multi-pronunciation entries, so `root_id` must be monotonically non-decreasing.
        {
            let s = sec(SEC_EXTRA_PRON);
            let count = s.len() / 12;
            let mut prev_rid: Option<u32> = None;
            for i in 0..count {
                let rid = read_u32_le(s, i * 12).unwrap_or(u32::MAX);
                let off = read_u32_le(s, i * 12 + 4).unwrap_or(u32::MAX);
                let len = read_u16_le(s, i * 12 + 8).unwrap_or(u16::MAX);
                let pad = read_u16_le(s, i * 12 + 10).unwrap_or(1);
                if rid >= root_count || pad != 0 || prev_rid.is_some_and(|p| rid < p) {
                    return Err(CompilerError::InvalidLayout {
                        format: "KKL1",
                        detail: "invalid extra_pron entry",
                    });
                }
                check_str_ref(off, len)?;
                prev_rid = Some(rid);
            }
        }
        {
            let s = sec(SEC_EXTRA_VSTEM);
            let count = s.len() / 8;
            let mut prev_rid: Option<u32> = None;
            for i in 0..count {
                let rid = read_u32_le(s, i * 8).unwrap_or(u32::MAX);
                let sid = read_u32_le(s, i * 8 + 4).unwrap_or(u32::MAX);
                if rid >= root_count || sid >= stem_count || prev_rid.is_some_and(|p| rid <= p) {
                    return Err(CompilerError::InvalidLayout {
                        format: "KKL1",
                        detail: "invalid extra_vstem entry",
                    });
                }
                prev_rid = Some(rid);
            }
        }
        {
            let s = sec(SEC_ABBREVIATIONS);
            let count = s.len() / 8;
            for i in 0..count {
                let off = read_u32_le(s, i * 8).unwrap_or(u32::MAX);
                let len = read_u16_le(s, i * 8 + 4).unwrap_or(u16::MAX);
                let fl = s[i * 8 + 6];
                let pad = s[i * 8 + 7];
                if (fl & !ABBR_COLLIDES_WITH_WORD) != 0 || pad != 0 {
                    return Err(CompilerError::InvalidLayout {
                        format: "KKL1",
                        detail: "invalid abbreviation flags/padding",
                    });
                }
                check_str_ref(off, len)?;
            }
        }
        {
            let s = sec(SEC_EXTRA_ATTRS);
            let count = s.len() / 8;
            let mut prev_rid: Option<u32> = None;
            for i in 0..count {
                let rid = read_u32_le(s, i * 8).unwrap_or(u32::MAX);
                let ext = read_u16_le(s, i * 8 + 4).unwrap_or(u16::MAX);
                let pad = read_u16_le(s, i * 8 + 6).unwrap_or(1);
                if rid >= root_count
                    || (ext & !EXT_VALID_MASK) != 0
                    || pad != 0
                    || prev_rid.is_some_and(|p| rid <= p)
                {
                    return Err(CompilerError::InvalidLayout {
                        format: "KKL1",
                        detail: "invalid extra_attrs entry",
                    });
                }
                prev_rid = Some(rid);
            }
        }

        Ok(Self {
            bytes,
            header,
            string_pool,
        })
    }

    #[inline]
    pub fn header(&self) -> Kkl1Header {
        self.header
    }

    #[inline]
    fn section(&self, idx: usize) -> &'a [u8] {
        let (off, len) = self.header.sections[idx];
        &self.bytes[off as usize..(off as usize) + (len as usize)]
    }

    #[inline]
    pub fn stem_str(&self, stem_id: u32) -> Option<&'a str> {
        let (s, e) = offset_2l_range(
            self.section(SEC_G_STR_OFF_2L),
            self.header.stem_count as usize,
            KKL1_OFFSET_BLOCK,
            stem_id as usize,
        )?;
        self.string_pool.get(s as usize..e as usize)
    }

    /// Binary search for exact surface stem `stem` in `G` via `g_prefix2`.
    pub fn get_stem_id(&self, stem: &str) -> Option<u32> {
        if stem.is_empty() {
            return None;
        }
        let b = prefix2_bucket(stem);
        let p2 = self.section(SEC_G_PREFIX2);
        let mut lo = read_u32_le(p2, b * 4)? as usize;
        let mut hi = read_u32_le(p2, (b + 1) * 4)? as usize;
        let target = stem.as_bytes();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let s = self.stem_str(mid as u32)?.as_bytes();
            match s.cmp(target) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Some(mid as u32),
            }
        }
        None
    }

    /// Progressive galloping prefix scan over `G` (`docs/specs/binary-formats.md` §3.4.1).
    pub fn prefixes_of(&self, word: &str, mut visitor: impl FnMut(&'a str, u32)) {
        let mut chars = word.char_indices();
        let Some((_, c0)) = chars.next() else {
            return;
        };
        let p1_len = c0.len_utf8();
        let p1 = &word[..p1_len];
        if let Some(sid) = self.get_stem_id(p1)
            && let Some(s) = self.stem_str(sid)
        {
            visitor(s, sid);
        }
        let Some((_, c1)) = chars.next() else {
            return;
        };
        let p2_len = p1_len + c1.len_utf8();
        let bk2 = prefix2_bucket(&word[..p2_len]);
        let p2_sec = self.section(SEC_G_PREFIX2);
        let (Some(lo_u32), Some(hi_u32)) = (
            read_u32_le(p2_sec, bk2 * 4),
            read_u32_le(p2_sec, (bk2 + 1) * 4),
        ) else {
            return;
        };
        let mut lo = lo_u32 as usize;
        let hi = hi_u32 as usize;

        let mut pos = p1_len;
        for ch in word[p1_len..].chars() {
            pos += ch.len_utf8();
            let pref = &word[..pos];
            let pref_b = pref.as_bytes();
            if lo >= hi {
                break;
            }
            let Some(cur_s) = self.stem_str(lo as u32) else {
                break;
            };
            if cur_s.as_bytes() < pref_b {
                let mut delta = 1usize;
                let mut prev = lo;
                let mut cur = lo + 1;
                while cur < hi {
                    let Some(s) = self.stem_str(cur as u32) else {
                        break;
                    };
                    if s.as_bytes() < pref_b {
                        prev = cur;
                        delta = delta.saturating_mul(2);
                        cur = lo.saturating_add(delta);
                    } else {
                        break;
                    }
                }
                let mut l = prev + 1;
                let mut r = cur.min(hi);
                while l < r {
                    let m = l + (r - l) / 2;
                    let Some(s) = self.stem_str(m as u32) else {
                        return;
                    };
                    if s.as_bytes() < pref_b {
                        l = m + 1;
                    } else {
                        r = m;
                    }
                }
                lo = l;
            }
            if lo >= hi {
                break;
            }
            let Some(cand) = self.stem_str(lo as u32) else {
                break;
            };
            if !cand.as_bytes().starts_with(pref_b) {
                break;
            }
            if cand.as_bytes() == pref_b {
                visitor(cand, lo as u32);
                lo += 1;
            }
        }
    }

    /// Returns an iterator over all `StemRecord`s belonging to `stem_id`.
    pub fn stem_records(&self, stem_id: u32) -> impl Iterator<Item = StemRecord> + '_ {
        let range = offset_2l_range(
            self.section(SEC_G_REC_START_2L),
            self.header.stem_count as usize,
            KKL1_OFFSET_BLOCK,
            stem_id as usize,
        )
        .map_or(0..0, |(s, e)| s as usize..e as usize);
        let recs = self.section(SEC_G_RECORDS);
        range.filter_map(move |i| read_u32_le(recs, i * 4).map(StemRecord))
    }

    /// Looks up all target `StemId`s in `G` whose surface stem ASCII-folds to `ascii_stem`.
    pub fn ascii_target_stems(&self, ascii_stem: &str) -> Option<Vec<u32>> {
        if ascii_stem.is_empty() || self.header.ascii_stem_count == 0 {
            return None;
        }
        let b = prefix2_bucket(ascii_stem);
        let p2 = self.section(SEC_A_PREFIX2);
        let mut lo = read_u32_le(p2, b * 4)? as usize;
        let mut hi = read_u32_le(p2, (b + 1) * 4)? as usize;
        let a_tgt_starts = self.section(SEC_A_TGT_START_2L);
        let a_targets = self.section(SEC_A_TARGETS);
        let a_count = self.header.ascii_stem_count as usize;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let (s, e) = offset_2l_range(a_tgt_starts, a_count, KKL1_OFFSET_BLOCK, mid)?;
            if s >= e {
                return None;
            }
            let first_sid = read_u32_le(a_targets, (s as usize) * 4)?;
            let first_str = self.stem_str(first_sid)?;
            match cmp_ascii_folded(first_str, ascii_stem) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    let mut out = Vec::with_capacity((e - s) as usize);
                    for i in s as usize..e as usize {
                        out.push(read_u32_le(a_targets, i * 4)?);
                    }
                    return Some(out);
                }
            }
        }
        None
    }

    /// Checks whether any ASCII-folded key starts with `ascii_prefix`.
    pub fn has_ascii_prefix(&self, ascii_prefix: &str) -> bool {
        if ascii_prefix.is_empty() || self.header.ascii_stem_count == 0 {
            return false;
        }
        let a_tgt_starts = self.section(SEC_A_TGT_START_2L);
        let a_targets = self.section(SEC_A_TARGETS);
        let a_count = self.header.ascii_stem_count as usize;
        let mut lo = 0usize;
        let mut hi = a_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let Some((s, _)) = offset_2l_range(a_tgt_starts, a_count, KKL1_OFFSET_BLOCK, mid)
            else {
                return false;
            };
            let Some(first_sid) = read_u32_le(a_targets, (s as usize) * 4) else {
                return false;
            };
            let Some(first_str) = self.stem_str(first_sid) else {
                return false;
            };
            if cmp_ascii_folded(first_str, ascii_prefix) == std::cmp::Ordering::Less {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo >= a_count {
            return false;
        }
        let Some((s, _)) = offset_2l_range(a_tgt_starts, a_count, KKL1_OFFSET_BLOCK, lo) else {
            return false;
        };
        let Some(first_sid) = read_u32_le(a_targets, (s as usize) * 4) else {
            return false;
        };
        self.stem_str(first_sid)
            .is_some_and(|st| starts_with_ascii_folded(st, ascii_prefix))
    }

    #[inline]
    pub fn root_stem_id(&self, root_id: u32) -> Option<u32> {
        if root_id >= self.header.root_count {
            return None;
        }
        read_u32_le(self.section(SEC_ROOT_STEM_ID), (root_id as usize) * 4)
    }

    #[inline]
    pub fn root_kok(&self, root_id: u32) -> Option<&'a str> {
        self.stem_str(self.root_stem_id(root_id)?)
    }

    #[inline]
    pub fn root_flags(&self, root_id: u32) -> Option<u16> {
        if root_id >= self.header.root_count {
            return None;
        }
        read_u16_le(self.section(SEC_ROOT_FLAGS), (root_id as usize) * 2)
    }

    #[inline]
    pub fn root_pos_raw(&self, root_id: u32) -> Option<u8> {
        self.section(SEC_ROOT_POS).get(root_id as usize).copied()
    }

    fn lookup_extra_str(&self, sec_idx: usize, root_id: u32) -> Option<&'a str> {
        let s = self.section(sec_idx);
        let count = s.len() / 12;
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let rid = read_u32_le(s, mid * 12)?;
            match rid.cmp(&root_id) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    let off = read_u32_le(s, mid * 12 + 4)? as usize;
                    let len = read_u16_le(s, mid * 12 + 8)? as usize;
                    return self.string_pool.get(off..off.checked_add(len)?);
                }
            }
        }
        None
    }

    #[inline]
    pub fn root_ham(&self, root_id: u32) -> Option<&'a str> {
        let flags = self.root_flags(root_id)?;
        if (flags & FLAG_HAS_HAM_DIFF) == 0 {
            self.root_kok(root_id)
        } else {
            self.lookup_extra_str(SEC_EXTRA_HAM, root_id)
        }
    }

    /// Returns sparse `ExtRootFlags` bits (`u16`) from Section 16 (`0` when absent).
    #[inline]
    pub fn root_ext_flags(&self, root_id: u32) -> u16 {
        if root_id >= self.header.root_count || self.header.extra_attr_count == 0 {
            return 0;
        }
        let s = self.section(SEC_EXTRA_ATTRS);
        let count = s.len() / 8;
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let Some(rid) = read_u32_le(s, mid * 8) else {
                return 0;
            };
            match rid.cmp(&root_id) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    return read_u16_le(s, mid * 8 + 4).unwrap_or(0) & EXT_VALID_MASK;
                }
            }
        }
        0
    }

    #[inline]
    pub fn is_vulgar(&self, root_id: u32) -> bool {
        (self.root_ext_flags(root_id) & EXT_VULGAR) != 0
    }

    /// Zero-allocation iterator over all pronunciations of `root_id` (primary first).
    #[inline]
    pub fn root_pronunciations(&self, root_id: u32) -> impl Iterator<Item = &'a str> + '_ {
        let range = match self.root_flags(root_id) {
            Some(flags) if (flags & FLAG_HAS_PRONUNCIATION) != 0 => {
                let s = self.section(SEC_EXTRA_PRON);
                let count = s.len() / 12;
                let mut lo = 0usize;
                let mut hi = count;
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    let Some(rid) = read_u32_le(s, mid * 12) else {
                        lo = count;
                        break;
                    };
                    if rid < root_id {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                let mut end = lo;
                while end < count && read_u32_le(s, end * 12) == Some(root_id) {
                    end += 1;
                }
                lo..end
            }
            _ => 0..0,
        };
        let s = self.section(SEC_EXTRA_PRON);
        let pool = self.string_pool;
        range.filter_map(move |i| {
            let off = read_u32_le(s, i * 12 + 4)? as usize;
            let len = read_u16_le(s, i * 12 + 8)? as usize;
            pool.get(off..off.checked_add(len)?)
        })
    }

    #[inline]
    pub fn root_pronunciation(&self, root_id: u32) -> Option<&'a str> {
        self.root_pronunciations(root_id).next()
    }

    #[inline]
    pub fn root_compound(&self, root_id: u32) -> Option<&'a str> {
        let flags = self.root_flags(root_id)?;
        if (flags & FLAG_HAS_COMPOUND_ROOT) == 0 {
            None
        } else {
            self.lookup_extra_str(SEC_EXTRA_COMP, root_id)
        }
    }

    #[inline]
    pub fn root_vowel_stem(&self, root_id: u32) -> Option<&'a str> {
        let flags = self.root_flags(root_id)?;
        if (flags & FLAG_HAS_VOWEL_STEM) == 0 {
            return None;
        }
        let s = self.section(SEC_EXTRA_VSTEM);
        let count = s.len() / 8;
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let rid = read_u32_le(s, mid * 8)?;
            match rid.cmp(&root_id) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    let sid = read_u32_le(s, mid * 8 + 4)?;
                    return self.stem_str(sid);
                }
            }
        }
        None
    }

    /// Derives the verified 5-dict POS bitmask directly from `G[root]` (replaces
    /// `secim::sozluk_kok_turleri` with 0 extra bytes).
    pub fn verified_root_pos_mask(&self, root: &str) -> u32 {
        let Some(stem_id) = self.get_stem_id(root) else {
            return 0;
        };
        let mut mask = 0u32;
        for rec in self.stem_records(stem_id) {
            if rec.is_canonical_root()
                && rec.root_id() < self.header.verified_root_count
                && let Some(pos) = self.root_pos_raw(rec.root_id())
            {
                mask |= 1u32 << pos;
            }
        }
        mask
    }

    /// Derives `(compound_root, vowel_stem)` for `(root, pos)` (replaces
    /// `lib::govde_taban_haritasi` with 0 separate hash map).
    pub fn stem_base(&self, root: &str, pos: u8) -> Option<(Option<&'a str>, Option<&'a str>)> {
        let stem_id = self.get_stem_id(root)?;
        for rec in self.stem_records(stem_id) {
            let rid = rec.root_id();
            if rec.is_canonical_root() && self.root_pos_raw(rid) == Some(pos) {
                let flags = self.root_flags(rid)?;
                if (flags & (FLAG_HAS_COMPOUND_ROOT | FLAG_HAS_VOWEL_STEM)) != 0 {
                    return Some((self.root_compound(rid), self.root_vowel_stem(rid)));
                }
            }
        }
        None
    }

    /// Looks up a tokenizer abbreviation (case-insensitive Turkish lowercase).
    /// Returns `None` if not an abbreviation, or `Some(collides_with_word)`.
    pub fn lookup_abbreviation(&self, word: &str) -> Option<bool> {
        if word.is_empty() || word.len() > 32 {
            return None;
        }
        let lowered = turkish_lower(word);
        let target = lowered.as_bytes();
        let s = self.section(SEC_ABBREVIATIONS);
        let count = self.header.abbr_count as usize;
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let off = read_u32_le(s, mid * 8)? as usize;
            let len = read_u16_le(s, mid * 8 + 4)? as usize;
            let entry = self.string_pool.get(off..off.checked_add(len)?)?.as_bytes();
            match entry.cmp(target) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    return Some((s[mid * 8 + 6] & ABBR_COLLIDES_WITH_WORD) != 0);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_kkl1_bytes() -> Vec<u8> {
        let built = encode_kkl1_from_sources(&Kkl1Sources {
            master_dict: "kitap\n",
            non_tdk_dict: "",
            proper_dict: "",
            person_names_dict: "",
            abbreviations_dict: "",
            corpus_proper_dict: None,
            dotted_abbreviations_txt: "dr\n",
        })
        .expect("encode minimal KKL1");
        built.bytes
    }

    fn recompute_kkl1_crc(buf: &mut [u8]) {
        let crc = crc32_update(crc32_update(0, &buf[0..16]), &buf[20..]);
        buf[16..20].copy_from_slice(&crc.to_le_bytes());
    }

    #[test]
    fn kkl1_reader_rejects_32bit_overflow_counts_without_panic() {
        let base = minimal_kkl1_bytes();
        assert!(Kkl1Reader::from_bytes(&base).is_ok());

        // Offsets in header for counts multiplied by 4/8/12 in section length validation.
        for (hdr_off, crafted_count) in [
            (28usize, u32::MAX),    // stem_count
            (32usize, 0x4000_0000), // stem_record_count (* 4 wraps to 0 on 32-bit)
            (40usize, 0x4000_0000), // ascii_target_count (* 4 wraps to 0 on 32-bit)
            (44usize, 0x2000_0000), // abbr_count (* 8 wraps to 0 on 32-bit)
            (48usize, 0x2AAA_AAAB), // extra_ham_count (* 12 overflows on 32-bit)
            (52usize, 0x2AAA_AAAB), // extra_pron_count (* 12 overflows on 32-bit)
            (56usize, 0x2AAA_AAAB), // extra_comp_count (* 12 overflows on 32-bit)
            (60usize, 0x2000_0000), // extra_vstem_count (* 8 wraps to 0 on 32-bit)
            (64usize, 0x2000_0000), // extra_attr_count (* 8 wraps to 0 on 32-bit)
        ] {
            let mut bad = base.clone();
            bad[hdr_off..hdr_off + 4].copy_from_slice(&crafted_count.to_le_bytes());
            recompute_kkl1_crc(&mut bad);
            assert!(
                matches!(
                    Kkl1Reader::from_bytes(&bad),
                    Err(CompilerError::InvalidLayout { format: "KKL1", .. })
                ),
                "expected InvalidLayout for crafted header offset {hdr_off} count 0x{crafted_count:08x}"
            );
        }
    }
}
