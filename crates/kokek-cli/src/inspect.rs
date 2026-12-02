//! Zero-copy `KKL1` / `KKM1` / `KKN1` binary artifact inspection (`kokek inspect`).

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use kokek_core::disambig::{
    ANALYSIS_SCHEMA_HASH, Kkm1Header, Kkm1UposSubheader, LEMMA_SCHEMA_HASH, ModelKind, QuantType,
    QuantizedModel, QuantizedUposModel, UPOS_SCHEMA_HASH,
};
use kokek_core::lexicon::kkl1::{FLAG_INCLUDES_CORPUS_PROPER, KKL1_MAGIC, Kkl1Header};
use kokek_core::{CompiledLexicon, KokekError};
#[cfg(feature = "norm")]
use kokek_norm::kkn1::{FLAG_BOOTSTRAP, KKN1_ACTIVE_SECTIONS, Kkn1Header, NormalizationModel};

use crate::args::OutputFormat;
use crate::json::{push_json_f32, push_json_str};
use crate::{CliError, Out};

const KKM1_MAGIC: [u8; 4] = *b"KKM1";
const KKN1_MAGIC_BYTES: [u8; 4] = *b"KKN1";

#[cfg(feature = "norm")]
const KKN1_SECTION_NAMES: [(&str, &str); KKN1_ACTIVE_SECTIONS] = [
    ("S0", "unigram"),
    ("S1", "bigram"),
    ("S2", "char_harmony"),
    ("S3", "foreign_brand"),
    ("S4", "deasc_perceptron"),
    ("S5", "consonant_skeleton"),
    ("S6", "split_merge"),
    ("S7", "norm_perceptron"),
];

enum ArtifactReport {
    Kkl1 {
        size_bytes: usize,
        header: Kkl1Header,
        multi_pron_count: u32,
    },
    Kkm1Scalar {
        size_bytes: usize,
        header: Kkm1Header,
    },
    Kkm1Upos {
        size_bytes: usize,
        header: Kkm1Header,
        subheader: Kkm1UposSubheader,
    },
    #[cfg(feature = "norm")]
    Kkn1 {
        size_bytes: usize,
        header: Kkn1Header,
    },
}

fn validate_artifact(bytes: Vec<u8>) -> Result<ArtifactReport, KokekError> {
    let size_bytes = bytes.len();
    let Some(magic_slice) = bytes.get(0..4) else {
        return Err(KokekError::TruncatedData {
            format: "KKL1/KKM1/KKN1",
            expected_min: 4,
            actual: size_bytes,
        });
    };
    let magic = [
        magic_slice[0],
        magic_slice[1],
        magic_slice[2],
        magic_slice[3],
    ];

    if magic == KKL1_MAGIC {
        let lex = CompiledLexicon::from_vec(bytes)?;
        let header = lex.header();
        let multi_pron_count = (0..header.root_count)
            .filter(|&rid| lex.root_pronunciations(rid).len() > 1)
            .count() as u32;
        return Ok(ArtifactReport::Kkl1 {
            size_bytes,
            header,
            multi_pron_count,
        });
    }

    if magic == KKM1_MAGIC {
        let Some(&raw_kind) = bytes.get(6) else {
            // Delegate to QuantizedModel to emit the canonical TruncatedData error.
            let _ = QuantizedModel::from_vec(bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)?;
            return Err(KokekError::TruncatedData {
                format: "KKM1",
                expected_min: 32,
                actual: size_bytes,
            });
        };
        match ModelKind::from_u8(raw_kind) {
            Some(ModelKind::Analysis) => {
                let model =
                    QuantizedModel::from_vec(bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)?;
                return Ok(ArtifactReport::Kkm1Scalar {
                    size_bytes,
                    header: model.header(),
                });
            }
            Some(ModelKind::Lemma) => {
                let model = QuantizedModel::from_vec(bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH)?;
                return Ok(ArtifactReport::Kkm1Scalar {
                    size_bytes,
                    header: model.header(),
                });
            }
            Some(ModelKind::Upos) => {
                let model = QuantizedUposModel::from_vec(bytes, UPOS_SCHEMA_HASH)?;
                return Ok(ArtifactReport::Kkm1Upos {
                    size_bytes,
                    header: model.header(),
                    subheader: model.subheader(),
                });
            }
            None => {
                let _ = QuantizedModel::from_vec(bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)?;
                return Err(KokekError::InvalidLayout {
                    format: "KKM1",
                    detail: "unknown model_kind",
                });
            }
        }
    }

    #[cfg(feature = "norm")]
    if magic == KKN1_MAGIC_BYTES {
        let model = NormalizationModel::from_vec(bytes)?;
        return Ok(ArtifactReport::Kkn1 {
            size_bytes,
            header: *model.header(),
        });
    }

    Err(KokekError::InvalidMagic {
        expected: KKL1_MAGIC,
        found: magic,
    })
}

fn model_kind_label(kind: ModelKind) -> &'static str {
    match kind {
        ModelKind::Analysis => "analysis",
        ModelKind::Lemma => "lemma",
        ModelKind::Upos => "upos",
    }
}

fn quant_type_label(q: QuantType) -> &'static str {
    match q {
        QuantType::F32 => "F32",
        QuantType::I16Linear => "I16Linear",
    }
}

pub(crate) fn run_inspect(
    path: &Path,
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let bytes = fs::read(path)
        .map_err(|err| CliError::runtime(format!("{}: {}", path.display(), KokekError::Io(err))))?;
    #[cfg(not(feature = "norm"))]
    if bytes.get(0..4) == Some(KKN1_MAGIC_BYTES.as_slice()) {
        return Err(CliError::usage(
            "inspecting KKN1 artifacts requires the 'norm' feature",
            crate::NORM_REBUILD_HINT,
        ));
    }
    let report = validate_artifact(bytes)
        .map_err(|err| CliError::runtime(format!("{}: {err}", path.display())))?;

    let path_str = path.to_string_lossy();
    let mut buf = String::with_capacity(512);
    match format {
        OutputFormat::Text => match report {
            ArtifactReport::Kkl1 {
                size_bytes,
                header,
                multi_pron_count,
            } => {
                let includes_proper = (header.flags & FLAG_INCLUDES_CORPUS_PROPER) != 0;
                let profile = if includes_proper {
                    "full: includes corpus proper nouns"
                } else {
                    "slim: verified dictionaries only"
                };
                let _ = writeln!(buf, "format: KKL1");
                let _ = writeln!(buf, "path: {path_str}");
                let _ = writeln!(buf, "size_bytes: {size_bytes}");
                let _ = writeln!(buf, "version: {}", header.version);
                let _ = writeln!(buf, "flags: 0x{:04x} ({profile})", header.flags);
                let _ = writeln!(buf, "lexicon_hash: 0x{:016x}", header.lexicon_hash);
                let _ = writeln!(buf, "crc32: 0x{:08x} (ok)", header.crc32);
                let _ = writeln!(
                    buf,
                    "roots: {} (verified: {})",
                    header.root_count, header.verified_root_count
                );
                let _ = writeln!(
                    buf,
                    "stems: {} (records: {})",
                    header.stem_count, header.stem_record_count
                );
                let _ = writeln!(
                    buf,
                    "ascii_stems: {} (targets: {})",
                    header.ascii_stem_count, header.ascii_target_count
                );
                let _ = writeln!(buf, "abbreviations: {}", header.abbr_count);
                let _ = writeln!(buf, "extra_attr_count: {}", header.extra_attr_count);
                let _ = writeln!(buf, "multi_pron_count: {multi_pron_count}");
                let _ = writeln!(
                    buf,
                    "extras: ham={} pron={} (multi_pron={multi_pron_count}) comp={} vstem={} attrs={}",
                    header.extra_ham_count,
                    header.extra_pron_count,
                    header.extra_comp_count,
                    header.extra_vstem_count,
                    header.extra_attr_count,
                );
            }
            ArtifactReport::Kkm1Scalar { size_bytes, header } => {
                let _ = writeln!(buf, "format: KKM1");
                let _ = writeln!(buf, "path: {path_str}");
                let _ = writeln!(buf, "size_bytes: {size_bytes}");
                let _ = writeln!(buf, "version: {}", header.version);
                let _ = writeln!(buf, "model_kind: {}", model_kind_label(header.model_kind));
                let _ = writeln!(buf, "quant_type: {}", quant_type_label(header.quant_type));
                let _ = writeln!(buf, "schema_hash: 0x{:016x} (ok)", header.schema_hash);
                let _ = writeln!(buf, "scale: {}", header.scale);
                let _ = writeln!(buf, "entry_count: {}", header.entry_count);
                let _ = writeln!(buf, "table_capacity: {}", header.table_capacity);
                let _ = writeln!(buf, "crc32: 0x{:08x} (ok)", header.crc32);
            }
            ArtifactReport::Kkm1Upos {
                size_bytes,
                header,
                subheader,
            } => {
                let _ = writeln!(buf, "format: KKM1");
                let _ = writeln!(buf, "path: {path_str}");
                let _ = writeln!(buf, "size_bytes: {size_bytes}");
                let _ = writeln!(buf, "version: {}", header.version);
                let _ = writeln!(buf, "model_kind: {}", model_kind_label(header.model_kind));
                let _ = writeln!(buf, "quant_type: {}", quant_type_label(header.quant_type));
                let _ = writeln!(buf, "schema_hash: 0x{:016x} (ok)", header.schema_hash);
                let _ = writeln!(buf, "scale: {}", header.scale);
                let _ = writeln!(buf, "entry_count: {}", header.entry_count);
                let _ = writeln!(buf, "posting_count: {}", subheader.posting_count);
                let _ = writeln!(buf, "num_tags: {}", subheader.num_tags);
                let _ = writeln!(buf, "table_capacity: {}", header.table_capacity);
                let _ = writeln!(buf, "crc32: 0x{:08x} (ok)", header.crc32);
            }
            #[cfg(feature = "norm")]
            ArtifactReport::Kkn1 { size_bytes, header } => {
                let bootstrap = (header.flags & FLAG_BOOTSTRAP) != 0;
                let profile = if bootstrap { "bootstrap" } else { "trained" };
                let _ = writeln!(buf, "format: KKN1");
                let _ = writeln!(buf, "path: {path_str}");
                let _ = writeln!(buf, "size_bytes: {size_bytes}");
                let _ = writeln!(buf, "total_bytes: {}", header.total_bytes);
                let _ = writeln!(buf, "version: {}", header.version);
                let _ = writeln!(buf, "flags: 0x{:04x} ({profile})", header.flags);
                let _ = writeln!(
                    buf,
                    "char_schema_hash: 0x{:016x} (ok)",
                    header.char_schema_hash
                );
                let _ = writeln!(
                    buf,
                    "deasc_schema_hash: 0x{:016x} (ok)",
                    header.deasc_schema_hash
                );
                let _ = writeln!(
                    buf,
                    "norm_schema_hash: 0x{:016x} (ok)",
                    header.norm_schema_hash
                );
                let _ = writeln!(buf, "crc32: 0x{:08x} (ok)", header.crc32);
                let _ = writeln!(buf, "unigrams: {}", header.unigram_count);
                let _ = writeln!(buf, "bigrams: {}", header.bigram_count);
                let _ = writeln!(buf, "char_weights: {}", header.char_weight_count);
                let _ = writeln!(
                    buf,
                    "foreign_keep: {} (brands: {})",
                    header.foreign_keep_count, header.brand_count
                );
                let _ = writeln!(
                    buf,
                    "deasc_weights: dense={} sparse={}",
                    header.deasc_dense_count, header.deasc_sparse_count
                );
                let _ = writeln!(
                    buf,
                    "skeletons: {} (targets: {})",
                    header.skeleton_count, header.skeleton_target_count
                );
                let _ = writeln!(
                    buf,
                    "split_merge: splits={} merges={}",
                    header.split_count, header.merge_count
                );
                let _ = writeln!(
                    buf,
                    "norm_weights: dense={} sparse={}",
                    header.norm_dense_count, header.norm_sparse_count
                );
                let _ = writeln!(buf, "sections: {}", header.section_count);
                for (idx, (id, name)) in KKN1_SECTION_NAMES.iter().enumerate() {
                    let (off, len) = header.sections[idx];
                    let _ = writeln!(buf, "  {id} {name}: offset={off} bytes={len}");
                }
            }
        },
        OutputFormat::Json => {
            match report {
                ArtifactReport::Kkl1 {
                    size_bytes,
                    header,
                    multi_pron_count,
                } => {
                    let includes_proper = (header.flags & FLAG_INCLUDES_CORPUS_PROPER) != 0;
                    buf.push_str("{\"format\":\"KKL1\",\"path\":");
                    push_json_str(&mut buf, &path_str);
                    let _ = write!(
                        buf,
                        ",\"size_bytes\":{size_bytes},\"version\":{},\"flags\":\"0x{:04x}\",\"includes_corpus_proper\":{includes_proper},\"lexicon_hash\":\"0x{:016x}\",\"crc32\":\"0x{:08x}\",\"crc32_valid\":true,\"root_count\":{},\"verified_root_count\":{},\"stem_count\":{},\"stem_record_count\":{},\"ascii_stem_count\":{},\"ascii_target_count\":{},\"abbr_count\":{},\"extra_ham_count\":{},\"extra_pron_count\":{},\"multi_pron_count\":{multi_pron_count},\"extra_comp_count\":{},\"extra_vstem_count\":{},\"extra_attr_count\":{}}}",
                        header.version,
                        header.flags,
                        header.lexicon_hash,
                        header.crc32,
                        header.root_count,
                        header.verified_root_count,
                        header.stem_count,
                        header.stem_record_count,
                        header.ascii_stem_count,
                        header.ascii_target_count,
                        header.abbr_count,
                        header.extra_ham_count,
                        header.extra_pron_count,
                        header.extra_comp_count,
                        header.extra_vstem_count,
                        header.extra_attr_count,
                    );
                }
                ArtifactReport::Kkm1Scalar { size_bytes, header } => {
                    buf.push_str("{\"format\":\"KKM1\",\"path\":");
                    push_json_str(&mut buf, &path_str);
                    let _ = write!(
                        buf,
                        ",\"size_bytes\":{size_bytes},\"version\":{},\"model_kind\":\"{}\",\"quant_type\":\"{}\",\"schema_hash\":\"0x{:016x}\",\"schema_valid\":true,\"scale\":",
                        header.version,
                        model_kind_label(header.model_kind),
                        quant_type_label(header.quant_type),
                        header.schema_hash,
                    );
                    push_json_f32(&mut buf, header.scale);
                    let _ = write!(
                        buf,
                        ",\"entry_count\":{},\"table_capacity\":{},\"crc32\":\"0x{:08x}\",\"crc32_valid\":true}}",
                        header.entry_count, header.table_capacity, header.crc32,
                    );
                }
                ArtifactReport::Kkm1Upos {
                    size_bytes,
                    header,
                    subheader,
                } => {
                    buf.push_str("{\"format\":\"KKM1\",\"path\":");
                    push_json_str(&mut buf, &path_str);
                    let _ = write!(
                        buf,
                        ",\"size_bytes\":{size_bytes},\"version\":{},\"model_kind\":\"{}\",\"quant_type\":\"{}\",\"schema_hash\":\"0x{:016x}\",\"schema_valid\":true,\"scale\":",
                        header.version,
                        model_kind_label(header.model_kind),
                        quant_type_label(header.quant_type),
                        header.schema_hash,
                    );
                    push_json_f32(&mut buf, header.scale);
                    let _ = write!(
                        buf,
                        ",\"entry_count\":{},\"posting_count\":{},\"num_tags\":{},\"table_capacity\":{},\"crc32\":\"0x{:08x}\",\"crc32_valid\":true}}",
                        header.entry_count,
                        subheader.posting_count,
                        subheader.num_tags,
                        header.table_capacity,
                        header.crc32,
                    );
                }
                #[cfg(feature = "norm")]
                ArtifactReport::Kkn1 { size_bytes, header } => {
                    let bootstrap = (header.flags & FLAG_BOOTSTRAP) != 0;
                    buf.push_str("{\"format\":\"KKN1\",\"path\":");
                    push_json_str(&mut buf, &path_str);
                    let _ = write!(
                        buf,
                        ",\"size_bytes\":{size_bytes},\"total_bytes\":{},\"version\":{},\"flags\":\"0x{:04x}\",\"bootstrap\":{bootstrap},\"char_schema_hash\":\"0x{:016x}\",\"deasc_schema_hash\":\"0x{:016x}\",\"norm_schema_hash\":\"0x{:016x}\",\"schema_valid\":true,\"crc32\":\"0x{:08x}\",\"crc32_valid\":true,\"unigram_count\":{},\"bigram_count\":{},\"char_weight_count\":{},\"foreign_keep_count\":{},\"brand_count\":{},\"deasc_dense_count\":{},\"deasc_sparse_count\":{},\"skeleton_count\":{},\"skeleton_target_count\":{},\"split_count\":{},\"merge_count\":{},\"norm_dense_count\":{},\"norm_sparse_count\":{},\"section_count\":{},\"sections\":[",
                        header.total_bytes,
                        header.version,
                        header.flags,
                        header.char_schema_hash,
                        header.deasc_schema_hash,
                        header.norm_schema_hash,
                        header.crc32,
                        header.unigram_count,
                        header.bigram_count,
                        header.char_weight_count,
                        header.foreign_keep_count,
                        header.brand_count,
                        header.deasc_dense_count,
                        header.deasc_sparse_count,
                        header.skeleton_count,
                        header.skeleton_target_count,
                        header.split_count,
                        header.merge_count,
                        header.norm_dense_count,
                        header.norm_sparse_count,
                        header.section_count,
                    );
                    for (idx, (id, name)) in KKN1_SECTION_NAMES.iter().enumerate() {
                        if idx > 0 {
                            buf.push(',');
                        }
                        let (off, len) = header.sections[idx];
                        let _ = write!(
                            buf,
                            "{{\"id\":\"{id}\",\"name\":\"{name}\",\"offset\":{off},\"bytes\":{len}}}",
                        );
                    }
                    buf.push_str("]}");
                }
            }
            buf.push('\n');
        }
        OutputFormat::Tsv => match report {
            ArtifactReport::Kkl1 {
                size_bytes,
                header,
                multi_pron_count,
            } => {
                let includes_proper = (header.flags & FLAG_INCLUDES_CORPUS_PROPER) != 0;
                let _ = writeln!(buf, "format\tKKL1");
                let _ = writeln!(buf, "path\t{path_str}");
                let _ = writeln!(buf, "size_bytes\t{size_bytes}");
                let _ = writeln!(buf, "version\t{}", header.version);
                let _ = writeln!(buf, "flags\t0x{:04x}", header.flags);
                let _ = writeln!(buf, "includes_corpus_proper\t{includes_proper}");
                let _ = writeln!(buf, "lexicon_hash\t0x{:016x}", header.lexicon_hash);
                let _ = writeln!(buf, "crc32\t0x{:08x}", header.crc32);
                let _ = writeln!(buf, "crc32_valid\ttrue");
                let _ = writeln!(buf, "root_count\t{}", header.root_count);
                let _ = writeln!(buf, "verified_root_count\t{}", header.verified_root_count);
                let _ = writeln!(buf, "stem_count\t{}", header.stem_count);
                let _ = writeln!(buf, "stem_record_count\t{}", header.stem_record_count);
                let _ = writeln!(buf, "ascii_stem_count\t{}", header.ascii_stem_count);
                let _ = writeln!(buf, "ascii_target_count\t{}", header.ascii_target_count);
                let _ = writeln!(buf, "abbr_count\t{}", header.abbr_count);
                let _ = writeln!(buf, "extra_ham_count\t{}", header.extra_ham_count);
                let _ = writeln!(buf, "extra_pron_count\t{}", header.extra_pron_count);
                let _ = writeln!(buf, "multi_pron_count\t{multi_pron_count}");
                let _ = writeln!(buf, "extra_comp_count\t{}", header.extra_comp_count);
                let _ = writeln!(buf, "extra_vstem_count\t{}", header.extra_vstem_count);
                let _ = writeln!(buf, "extra_attr_count\t{}", header.extra_attr_count);
            }
            ArtifactReport::Kkm1Scalar { size_bytes, header } => {
                let _ = writeln!(buf, "format\tKKM1");
                let _ = writeln!(buf, "path\t{path_str}");
                let _ = writeln!(buf, "size_bytes\t{size_bytes}");
                let _ = writeln!(buf, "version\t{}", header.version);
                let _ = writeln!(buf, "model_kind\t{}", model_kind_label(header.model_kind));
                let _ = writeln!(buf, "quant_type\t{}", quant_type_label(header.quant_type));
                let _ = writeln!(buf, "schema_hash\t0x{:016x}", header.schema_hash);
                let _ = writeln!(buf, "schema_valid\ttrue");
                let _ = writeln!(buf, "scale\t{}", header.scale);
                let _ = writeln!(buf, "entry_count\t{}", header.entry_count);
                let _ = writeln!(buf, "table_capacity\t{}", header.table_capacity);
                let _ = writeln!(buf, "crc32\t0x{:08x}", header.crc32);
                let _ = writeln!(buf, "crc32_valid\ttrue");
            }
            ArtifactReport::Kkm1Upos {
                size_bytes,
                header,
                subheader,
            } => {
                let _ = writeln!(buf, "format\tKKM1");
                let _ = writeln!(buf, "path\t{path_str}");
                let _ = writeln!(buf, "size_bytes\t{size_bytes}");
                let _ = writeln!(buf, "version\t{}", header.version);
                let _ = writeln!(buf, "model_kind\t{}", model_kind_label(header.model_kind));
                let _ = writeln!(buf, "quant_type\t{}", quant_type_label(header.quant_type));
                let _ = writeln!(buf, "schema_hash\t0x{:016x}", header.schema_hash);
                let _ = writeln!(buf, "schema_valid\ttrue");
                let _ = writeln!(buf, "scale\t{}", header.scale);
                let _ = writeln!(buf, "entry_count\t{}", header.entry_count);
                let _ = writeln!(buf, "posting_count\t{}", subheader.posting_count);
                let _ = writeln!(buf, "num_tags\t{}", subheader.num_tags);
                let _ = writeln!(buf, "table_capacity\t{}", header.table_capacity);
                let _ = writeln!(buf, "crc32\t0x{:08x}", header.crc32);
                let _ = writeln!(buf, "crc32_valid\ttrue");
            }
            #[cfg(feature = "norm")]
            ArtifactReport::Kkn1 { size_bytes, header } => {
                let bootstrap = (header.flags & FLAG_BOOTSTRAP) != 0;
                let _ = writeln!(buf, "format\tKKN1");
                let _ = writeln!(buf, "path\t{path_str}");
                let _ = writeln!(buf, "size_bytes\t{size_bytes}");
                let _ = writeln!(buf, "total_bytes\t{}", header.total_bytes);
                let _ = writeln!(buf, "version\t{}", header.version);
                let _ = writeln!(buf, "flags\t0x{:04x}", header.flags);
                let _ = writeln!(buf, "bootstrap\t{bootstrap}");
                let _ = writeln!(buf, "char_schema_hash\t0x{:016x}", header.char_schema_hash);
                let _ = writeln!(
                    buf,
                    "deasc_schema_hash\t0x{:016x}",
                    header.deasc_schema_hash
                );
                let _ = writeln!(buf, "norm_schema_hash\t0x{:016x}", header.norm_schema_hash);
                let _ = writeln!(buf, "schema_valid\ttrue");
                let _ = writeln!(buf, "crc32\t0x{:08x}", header.crc32);
                let _ = writeln!(buf, "crc32_valid\ttrue");
                let _ = writeln!(buf, "unigram_count\t{}", header.unigram_count);
                let _ = writeln!(buf, "bigram_count\t{}", header.bigram_count);
                let _ = writeln!(buf, "char_weight_count\t{}", header.char_weight_count);
                let _ = writeln!(buf, "foreign_keep_count\t{}", header.foreign_keep_count);
                let _ = writeln!(buf, "brand_count\t{}", header.brand_count);
                let _ = writeln!(buf, "deasc_dense_count\t{}", header.deasc_dense_count);
                let _ = writeln!(buf, "deasc_sparse_count\t{}", header.deasc_sparse_count);
                let _ = writeln!(buf, "skeleton_count\t{}", header.skeleton_count);
                let _ = writeln!(
                    buf,
                    "skeleton_target_count\t{}",
                    header.skeleton_target_count
                );
                let _ = writeln!(buf, "split_count\t{}", header.split_count);
                let _ = writeln!(buf, "merge_count\t{}", header.merge_count);
                let _ = writeln!(buf, "norm_dense_count\t{}", header.norm_dense_count);
                let _ = writeln!(buf, "norm_sparse_count\t{}", header.norm_sparse_count);
                let _ = writeln!(buf, "section_count\t{}", header.section_count);
                for (idx, (id, name)) in KKN1_SECTION_NAMES.iter().enumerate() {
                    let (_, len) = header.sections[idx];
                    let id_lower = id.to_ascii_lowercase();
                    let _ = writeln!(buf, "section_{id_lower}_{name}_bytes\t{len}");
                }
            }
        },
    }

    out.write_str(&buf)
}
