//! CLI entrypoint for `kokek-compiler` (zero external dependencies).
//!
//! Usage:
//!   kokek-compiler kkl1 --input <zemberek-dir> --output <out.kkl1> [--slim]
//!   kokek-compiler kkm1 --kind <analysis|lemma|upos> --input <in.bin> --output <out.kkm1> [--quant <i16|f32>] [--prune-threshold <f32>]
//!   kokek-compiler build-all [--data-dir <dir>] [--output-dir <dir>] [--ud-output-dir <dir>] [--manifest-prefix <prefix>] [--ud-manifest-prefix <prefix>] [--verify-accuracy]
//!   kokek-compiler build-slim [--data-dir <dir>] [--output-dir <dir>] [--prune-threshold <f32>] [--manifest-prefix <prefix>] [--verify-accuracy]
//!   kokek-compiler build-norm [--bootstrap] [--output <out.kkn1>] [--manifest <NORM.sha256>] [--manifest-prefix <prefix>] [--no-manifest]
//!   kokek-compiler verify --kkl1 <file.kkl1>
//!   kokek-compiler verify --kkm1 <file.kkm1> --kind <analysis|lemma|upos> [--verify-accuracy <legacy.bin>]
//!   kokek-compiler verify-norm --input <file.kkn1>

#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use kokek_compiler::hash::{hex_sha256, sha256};
use kokek_compiler::kkl1::{
    FLAG_INCLUDES_CORPUS_PROPER, Kkl1Options, Kkl1Reader, encode_kkl1_from_dir,
};
use kokek_compiler::kkm1::{
    Kkm1ScalarReader, Kkm1UposReader, ModelKind, QuantAccuracyReport, QuantType, encode_kkm1,
    parse_legacy_bin, prune_entries_by_magnitude, verify_scalar_quant_accuracy,
    verify_upos_quant_accuracy,
};
use kokek_compiler::kkn1::{bootstrap_kkn1_input, build_kkn1_bytes, verify_kkn1_bytes};

const EXPECTED_FULL_KKL1_BYTES: usize = 1_828_200;
const EXPECTED_SLIM_VERIFIED_ROOTS: u32 = 40_815;
const DEFAULT_SLIM_PRUNE_THRESHOLD: f32 = 1.45;
const ACCURACY_GROUPS: usize = 2_000;
const ACCURACY_SCALAR_CANDIDATES: usize = 4;
const ACCURACY_FEATURES: usize = 40;

fn usage() {
    eprintln!(
        "kokek-compiler: offline binary compiler for kokek (KKL1 / KKM1 / KKN1)\n\n\
         USAGE:\n  \
           kokek-compiler kkl1 --input <zemberek-dir> --output <out.kkl1> [--slim]\n  \
           kokek-compiler kkm1 --kind <analysis|lemma|upos> --input <in.bin> --output <out.kkm1> [--quant <i16|f32>] [--prune-threshold <f32>]\n  \
           kokek-compiler build-all [--data-dir <dir>] [--output-dir <dir>] [--ud-output-dir <dir>] [--manifest-prefix <prefix>] [--ud-manifest-prefix <prefix>] [--verify-accuracy]\n  \
           kokek-compiler build-slim [--data-dir <dir>] [--output-dir <dir>] [--prune-threshold <f32>] [--manifest-prefix <prefix>] [--verify-accuracy]\n  \
           kokek-compiler build-norm [--bootstrap] [--output <out.kkn1>] [--manifest <NORM.sha256>] [--manifest-prefix <prefix>] [--no-manifest]\n  \
           kokek-compiler verify --kkl1 <file.kkl1>\n  \
           kokek-compiler verify --kkm1 <file.kkm1> --kind <analysis|lemma|upos> [--verify-accuracy <legacy.bin>]\n  \
           kokek-compiler verify-norm --input <file.kkn1>"
    );
}

fn check_accuracy_report(label: &str, rep: QuantAccuracyReport) -> Result<(), String> {
    println!(
        "ACCURACY {label}: groups={} top1={}/{} ({:.2}%) clear_margin={}/{} i32_vs_f32={:.2}% pearson_r={:.8} rms_err={:.6} max_err={:.6}",
        rep.groups,
        rep.top1_matches,
        rep.groups,
        rep.top1_agreement * 100.0,
        rep.clear_margin_matches,
        rep.clear_margin_groups,
        rep.i32_vs_f32_top1_agreement * 100.0,
        rep.pearson_r,
        rep.score_rms_err,
        rep.score_max_err,
    );
    if rep.pearson_r < 0.9999 {
        return Err(format!(
            "{label} quantization pearson_r {:.8} below 0.9999 threshold",
            rep.pearson_r
        ));
    }
    if rep.top1_agreement < 0.99 {
        return Err(format!(
            "{label} quantization top1_agreement {:.4} below 0.99 threshold",
            rep.top1_agreement
        ));
    }
    if rep.clear_margin_matches != rep.clear_margin_groups {
        return Err(format!(
            "{label} quantization lost clear-margin ranking: {}/{}",
            rep.clear_margin_matches, rep.clear_margin_groups
        ));
    }
    Ok(())
}

fn default_manifest_prefix(output_dir: &Path) -> String {
    let raw = output_dir.to_string_lossy();
    let trimmed = raw.trim_start_matches("./").trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed == "." {
        String::new()
    } else {
        format!("{trimmed}/")
    }
}

fn format_manifest_prefix(explicit: Option<&str>, output_dir: &Path) -> String {
    match explicit {
        Some(p) => {
            let trimmed = p.trim_end_matches(['/', '\\']);
            if trimmed.is_empty() || trimmed == "." {
                String::new()
            } else {
                format!("{trimmed}/")
            }
        }
        None => default_manifest_prefix(output_dir),
    }
}

fn parse_kind(s: &str) -> Result<ModelKind, String> {
    match s {
        "analysis" | "secim" => Ok(ModelKind::Analysis),
        "lemma" => Ok(ModelKind::Lemma),
        "upos" => Ok(ModelKind::Upos),
        other => Err(format!(
            "unknown --kind {other:?} (expected analysis, lemma, or upos)"
        )),
    }
}

fn parse_quant(s: &str) -> Result<QuantType, String> {
    match s {
        "i16" | "i16linear" => Ok(QuantType::I16Linear),
        "f32" => Ok(QuantType::F32),
        other => Err(format!("unknown --quant {other:?} (expected i16 or f32)")),
    }
}

fn parse_prune_threshold(s: &str) -> Result<f32, String> {
    let val: f32 = s
        .parse()
        .map_err(|_| format!("invalid --prune-threshold {s:?} (expected non-negative f32)"))?;
    if !val.is_finite() || val < 0.0 {
        return Err(format!(
            "invalid --prune-threshold {s:?} (must be finite and >= 0.0)"
        ));
    }
    Ok(val)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        usage();
        return Err("missing subcommand".into());
    };
    let rest = &args[1..];

    match cmd {
        "kkl1" => {
            let mut input: Option<PathBuf> = None;
            let mut output: Option<PathBuf> = None;
            let mut slim = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--input" | "-i" => {
                        i += 1;
                        input = rest.get(i).map(PathBuf::from);
                    }
                    "--output" | "-o" => {
                        i += 1;
                        output = rest.get(i).map(PathBuf::from);
                    }
                    "--slim" => slim = true,
                    flag => return Err(format!("unknown kkl1 flag: {flag}")),
                }
                i += 1;
            }
            let input = input.ok_or("missing --input <zemberek-dir>")?;
            let output = output.ok_or("missing --output <out.kkl1>")?;
            let built = encode_kkl1_from_dir(
                &input,
                Kkl1Options {
                    include_corpus_proper: !slim,
                },
            )
            .map_err(|e| e.to_string())?;
            // Self-validate before writing.
            let _ = Kkl1Reader::from_bytes(&built.bytes).map_err(|e| e.to_string())?;
            fs::write(&output, &built.bytes)
                .map_err(|e| format!("write {}: {e}", output.display()))?;
            let digest = hex_sha256(&sha256(&built.bytes));
            println!(
                "KKL1 OK: {} bytes={} roots={} (verified={}) stems={} recs={} ascii={} abbr={} crc32=0x{:08x} sha256={}",
                output.display(),
                built.bytes.len(),
                built.header.root_count,
                built.header.verified_root_count,
                built.header.stem_count,
                built.header.stem_record_count,
                built.header.ascii_stem_count,
                built.header.abbr_count,
                built.header.crc32,
                digest,
            );
            Ok(())
        }
        "kkm1" => {
            let mut kind: Option<ModelKind> = None;
            let mut quant = QuantType::I16Linear;
            let mut input: Option<PathBuf> = None;
            let mut output: Option<PathBuf> = None;
            let mut prune_threshold: f32 = 0.0;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--kind" | "-k" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --kind")?;
                        kind = Some(parse_kind(val)?);
                    }
                    "--quant" | "-q" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --quant")?;
                        quant = parse_quant(val)?;
                    }
                    "--input" | "-i" => {
                        i += 1;
                        input = rest.get(i).map(PathBuf::from);
                    }
                    "--output" | "-o" => {
                        i += 1;
                        output = rest.get(i).map(PathBuf::from);
                    }
                    "--prune-threshold" | "-t" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --prune-threshold")?;
                        prune_threshold = parse_prune_threshold(val)?;
                    }
                    flag => return Err(format!("unknown kkm1 flag: {flag}")),
                }
                i += 1;
            }
            let kind = kind.ok_or("missing --kind <analysis|lemma|upos>")?;
            let input = input.ok_or("missing --input <in.bin>")?;
            let output = output.ok_or("missing --output <out.kkm1>")?;
            let raw = fs::read(&input).map_err(|e| format!("read {}: {e}", input.display()))?;
            let raw_entries = parse_legacy_bin(&raw).map_err(|e| e.to_string())?;
            let entries = prune_entries_by_magnitude(&raw_entries, prune_threshold)
                .map_err(|e| e.to_string())?;
            let schema = kind.canonical_schema_hash();
            let built = encode_kkm1(&entries, kind, quant, schema).map_err(|e| e.to_string())?;
            // Self-validate before writing.
            match kind {
                ModelKind::Analysis | ModelKind::Lemma => {
                    let _ = Kkm1ScalarReader::from_bytes(&built.bytes, kind, schema)
                        .map_err(|e| e.to_string())?;
                }
                ModelKind::Upos => {
                    let _ = Kkm1UposReader::from_bytes(&built.bytes, schema)
                        .map_err(|e| e.to_string())?;
                }
            }
            fs::write(&output, &built.bytes)
                .map_err(|e| format!("write {}: {e}", output.display()))?;
            let digest = hex_sha256(&sha256(&built.bytes));
            println!(
                "KKM1 OK: {} kind={:?} quant={:?} prune_tau={:.4} bytes={} entries={}/{} scale={:.6e} max_err={:.6e} crc32=0x{:08x} sha256={}",
                output.display(),
                kind,
                quant,
                prune_threshold,
                built.bytes.len(),
                built.header.entry_count,
                raw_entries.len(),
                built.header.scale,
                built.stats.max_abs_err,
                built.header.crc32,
                digest,
            );
            Ok(())
        }
        "build-all" => {
            let mut data_dir = PathBuf::from("data");
            let mut output_dir: Option<PathBuf> = None;
            let mut ud_output_dir: Option<PathBuf> = None;
            let mut manifest_prefix: Option<String> = None;
            let mut ud_manifest_prefix: Option<String> = None;
            let mut verify_accuracy = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--data-dir" | "-d" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --data-dir")?;
                        data_dir = PathBuf::from(val);
                    }
                    "--output-dir" | "-o" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --output-dir")?;
                        output_dir = Some(PathBuf::from(val));
                    }
                    "--ud-output-dir" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --ud-output-dir")?;
                        ud_output_dir = Some(PathBuf::from(val));
                    }
                    "--manifest-prefix" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --manifest-prefix")?;
                        manifest_prefix = Some(val.clone());
                    }
                    "--ud-manifest-prefix" => {
                        i += 1;
                        let val = rest
                            .get(i)
                            .ok_or("missing value for --ud-manifest-prefix")?;
                        ud_manifest_prefix = Some(val.clone());
                    }
                    "--verify-accuracy" => verify_accuracy = true,
                    flag => return Err(format!("unknown build-all flag: {flag}")),
                }
                i += 1;
            }
            let explicit_out = output_dir.is_some();
            let core_out_dir =
                output_dir.unwrap_or_else(|| PathBuf::from("crates/kokek-core/data"));
            let ud_out_dir = ud_output_dir.unwrap_or_else(|| {
                if explicit_out {
                    core_out_dir.clone()
                } else {
                    PathBuf::from("crates/kokek-ud-data/data")
                }
            });
            fs::create_dir_all(&core_out_dir)
                .map_err(|e| format!("create_dir_all {}: {e}", core_out_dir.display()))?;
            fs::create_dir_all(&ud_out_dir)
                .map_err(|e| format!("create_dir_all {}: {e}", ud_out_dir.display()))?;
            let core_prefix = format_manifest_prefix(manifest_prefix.as_deref(), &core_out_dir);
            let ud_prefix = format_manifest_prefix(
                ud_manifest_prefix.as_deref().or_else(|| {
                    (ud_out_dir == core_out_dir)
                        .then_some(manifest_prefix.as_deref())
                        .flatten()
                }),
                &ud_out_dir,
            );
            let mut core_manifest_lines: Vec<String> = Vec::with_capacity(2);
            let mut ud_manifest_lines: Vec<String> = Vec::with_capacity(2);

            // 1. Full 6-dict lexicon.kkl1 (flags = 0x0001, MIT/Apache-2.0 -> kokek-core/data).
            let zdir = data_dir.join("zemberek");
            let kkl_built = encode_kkl1_from_dir(
                &zdir,
                Kkl1Options {
                    include_corpus_proper: true,
                },
            )
            .map_err(|e| format!("compile lexicon.kkl1 from {}: {e}", zdir.display()))?;
            if kkl_built.header.flags != FLAG_INCLUDES_CORPUS_PROPER {
                return Err(format!(
                    "expected full KKL1 flags=0x{FLAG_INCLUDES_CORPUS_PROPER:04x}, got 0x{:04x}",
                    kkl_built.header.flags
                ));
            }
            if kkl_built.bytes.len() != EXPECTED_FULL_KKL1_BYTES {
                return Err(format!(
                    "expected full lexicon.kkl1 byte length {EXPECTED_FULL_KKL1_BYTES}, got {}",
                    kkl_built.bytes.len()
                ));
            }
            let kkl_reader = Kkl1Reader::from_bytes(&kkl_built.bytes).map_err(|e| e.to_string())?;
            let kkl_out = core_out_dir.join("lexicon.kkl1");
            fs::write(&kkl_out, &kkl_built.bytes)
                .map_err(|e| format!("write {}: {e}", kkl_out.display()))?;
            let kkl_sha = hex_sha256(&sha256(&kkl_built.bytes));
            core_manifest_lines.push(format!("{kkl_sha}  {core_prefix}lexicon.kkl1"));
            println!(
                "KKL1 OK: {} bytes={} flags=0x{:04x} roots={} (verified={}) stems={} crc32=0x{:08x} sha256={}",
                kkl_out.display(),
                kkl_built.bytes.len(),
                kkl_reader.header().flags,
                kkl_reader.header().root_count,
                kkl_reader.header().verified_root_count,
                kkl_reader.header().stem_count,
                kkl_reader.header().crc32,
                kkl_sha,
            );

            // 2. All 3 I16Linear KKM1 models: secim.kkm1 -> core_out_dir, lemma.kkm1 & upos.kkm1 -> ud_out_dir.
            for (src_name, dst_name, kind, is_ud) in [
                ("secim.bin", "secim.kkm1", ModelKind::Analysis, false),
                ("lemma.bin", "lemma.kkm1", ModelKind::Lemma, true),
                ("upos.bin", "upos.kkm1", ModelKind::Upos, true),
            ] {
                let src_path = data_dir.join(src_name);
                let dst_dir = if is_ud { &ud_out_dir } else { &core_out_dir };
                let dst_path = dst_dir.join(dst_name);
                let raw =
                    fs::read(&src_path).map_err(|e| format!("read {}: {e}", src_path.display()))?;
                let entries = parse_legacy_bin(&raw).map_err(|e| e.to_string())?;
                let schema = kind.canonical_schema_hash();
                let built = encode_kkm1(&entries, kind, QuantType::I16Linear, schema)
                    .map_err(|e| e.to_string())?;

                match kind {
                    ModelKind::Analysis | ModelKind::Lemma => {
                        let reader = Kkm1ScalarReader::from_bytes(&built.bytes, kind, schema)
                            .map_err(|e| e.to_string())?;
                        if verify_accuracy {
                            let rep = verify_scalar_quant_accuracy(
                                &entries,
                                &reader,
                                ACCURACY_GROUPS,
                                ACCURACY_SCALAR_CANDIDATES,
                                ACCURACY_FEATURES,
                            );
                            check_accuracy_report(dst_name, rep)?;
                        }
                    }
                    ModelKind::Upos => {
                        let reader = Kkm1UposReader::from_bytes(&built.bytes, schema)
                            .map_err(|e| e.to_string())?;
                        if verify_accuracy {
                            let rep = verify_upos_quant_accuracy(
                                &entries,
                                &reader,
                                ACCURACY_GROUPS,
                                ACCURACY_FEATURES,
                            );
                            check_accuracy_report(dst_name, rep)?;
                        }
                    }
                }

                fs::write(&dst_path, &built.bytes)
                    .map_err(|e| format!("write {}: {e}", dst_path.display()))?;
                let digest = hex_sha256(&sha256(&built.bytes));
                if is_ud {
                    ud_manifest_lines.push(format!("{digest}  {ud_prefix}{dst_name}"));
                } else {
                    core_manifest_lines.push(format!("{digest}  {core_prefix}{dst_name}"));
                }
                println!(
                    "KKM1 OK: {} kind={:?} quant=I16Linear bytes={} entries={} scale={:.6e} max_err={:.6e} crc32=0x{:08x} sha256={}",
                    dst_path.display(),
                    kind,
                    built.bytes.len(),
                    built.header.entry_count,
                    built.header.scale,
                    built.stats.max_abs_err,
                    built.header.crc32,
                    digest,
                );
            }

            // 3. Deterministic SHA-256 manifests (`BINARY.sha256` for MIT/Apache-2.0 core, `UD.sha256` for CC BY-SA 4.0 UD).
            let core_manifest_path = core_out_dir.join("BINARY.sha256");
            let mut core_manifest_body = core_manifest_lines.join("\n");
            core_manifest_body.push('\n');
            fs::write(&core_manifest_path, core_manifest_body.as_bytes())
                .map_err(|e| format!("write {}: {e}", core_manifest_path.display()))?;
            println!(
                "MANIFEST OK: {} ({} artifacts)",
                core_manifest_path.display(),
                core_manifest_lines.len()
            );

            let ud_manifest_path = ud_out_dir.join("UD.sha256");
            let mut ud_manifest_body = ud_manifest_lines.join("\n");
            ud_manifest_body.push('\n');
            fs::write(&ud_manifest_path, ud_manifest_body.as_bytes())
                .map_err(|e| format!("write {}: {e}", ud_manifest_path.display()))?;
            println!(
                "UD MANIFEST OK: {} ({} artifacts)",
                ud_manifest_path.display(),
                ud_manifest_lines.len()
            );
            Ok(())
        }
        "build-slim" => {
            let mut data_dir = PathBuf::from("data");
            let mut output_dir: Option<PathBuf> = None;
            let mut manifest_prefix: Option<String> = None;
            let mut prune_threshold: f32 = DEFAULT_SLIM_PRUNE_THRESHOLD;
            let mut verify_accuracy = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--data-dir" | "-d" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --data-dir")?;
                        data_dir = PathBuf::from(val);
                    }
                    "--output-dir" | "-o" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --output-dir")?;
                        output_dir = Some(PathBuf::from(val));
                    }
                    "--manifest-prefix" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --manifest-prefix")?;
                        manifest_prefix = Some(val.clone());
                    }
                    "--prune-threshold" | "-t" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --prune-threshold")?;
                        prune_threshold = parse_prune_threshold(val)?;
                    }
                    "--verify-accuracy" => verify_accuracy = true,
                    flag => return Err(format!("unknown build-slim flag: {flag}")),
                }
                i += 1;
            }
            let out_dir = output_dir.unwrap_or_else(|| PathBuf::from("crates/kokek-core/data"));
            fs::create_dir_all(&out_dir)
                .map_err(|e| format!("create_dir_all {}: {e}", out_dir.display()))?;
            let prefix = format_manifest_prefix(manifest_prefix.as_deref(), &out_dir);
            let mut manifest_lines: Vec<String> = Vec::with_capacity(2);

            // 1. Verified-only 5-dict lexicon_slim.kkl1 (flags = 0x0000, 40,080 roots).
            let zdir = data_dir.join("zemberek");
            let kkl_built = encode_kkl1_from_dir(
                &zdir,
                Kkl1Options {
                    include_corpus_proper: false,
                },
            )
            .map_err(|e| format!("compile lexicon_slim.kkl1 from {}: {e}", zdir.display()))?;
            if kkl_built.header.flags != 0 {
                return Err(format!(
                    "expected slim KKL1 flags=0x0000, got 0x{:04x}",
                    kkl_built.header.flags
                ));
            }
            if kkl_built.header.root_count != EXPECTED_SLIM_VERIFIED_ROOTS
                || kkl_built.header.verified_root_count != EXPECTED_SLIM_VERIFIED_ROOTS
            {
                return Err(format!(
                    "expected slim KKL1 roots=verified={EXPECTED_SLIM_VERIFIED_ROOTS}, got roots={} verified={}",
                    kkl_built.header.root_count, kkl_built.header.verified_root_count
                ));
            }
            let kkl_reader = Kkl1Reader::from_bytes(&kkl_built.bytes).map_err(|e| e.to_string())?;
            let kkl_out = out_dir.join("lexicon_slim.kkl1");
            fs::write(&kkl_out, &kkl_built.bytes)
                .map_err(|e| format!("write {}: {e}", kkl_out.display()))?;
            let kkl_sha = hex_sha256(&sha256(&kkl_built.bytes));
            manifest_lines.push(format!("{kkl_sha}  {prefix}lexicon_slim.kkl1"));
            println!(
                "KKL1 SLIM OK: {} bytes={} flags=0x{:04x} roots={} (verified={}) stems={} crc32=0x{:08x} sha256={}",
                kkl_out.display(),
                kkl_built.bytes.len(),
                kkl_reader.header().flags,
                kkl_reader.header().root_count,
                kkl_reader.header().verified_root_count,
                kkl_reader.header().stem_count,
                kkl_reader.header().crc32,
                kkl_sha,
            );

            // 2. Magnitude-pruned I16Linear secim_slim.kkm1 from data/secim.bin.
            let src_path = data_dir.join("secim.bin");
            let dst_path = out_dir.join("secim_slim.kkm1");
            let raw =
                fs::read(&src_path).map_err(|e| format!("read {}: {e}", src_path.display()))?;
            let raw_entries = parse_legacy_bin(&raw).map_err(|e| e.to_string())?;
            let pruned = prune_entries_by_magnitude(&raw_entries, prune_threshold)
                .map_err(|e| e.to_string())?;
            let schema = ModelKind::Analysis.canonical_schema_hash();
            let built = encode_kkm1(&pruned, ModelKind::Analysis, QuantType::I16Linear, schema)
                .map_err(|e| e.to_string())?;
            let reader = Kkm1ScalarReader::from_bytes(&built.bytes, ModelKind::Analysis, schema)
                .map_err(|e| e.to_string())?;
            if verify_accuracy {
                let rep = verify_scalar_quant_accuracy(
                    &pruned,
                    &reader,
                    ACCURACY_GROUPS,
                    ACCURACY_SCALAR_CANDIDATES,
                    ACCURACY_FEATURES,
                );
                check_accuracy_report("secim_slim.kkm1", rep)?;
            }
            fs::write(&dst_path, &built.bytes)
                .map_err(|e| format!("write {}: {e}", dst_path.display()))?;
            let secim_sha = hex_sha256(&sha256(&built.bytes));
            manifest_lines.push(format!("{secim_sha}  {prefix}secim_slim.kkm1"));
            println!(
                "KKM1 SLIM OK: {} prune_tau={:.4} bytes={} entries={}/{} scale={:.6e} max_err={:.6e} crc32=0x{:08x} sha256={}",
                dst_path.display(),
                prune_threshold,
                built.bytes.len(),
                built.header.entry_count,
                raw_entries.len(),
                built.header.scale,
                built.stats.max_abs_err,
                built.header.crc32,
                secim_sha,
            );

            // 3. Deterministic SHA-256 manifest for slim profile.
            let manifest_path = out_dir.join("SLIM.sha256");
            let mut manifest_body = manifest_lines.join("\n");
            manifest_body.push('\n');
            fs::write(&manifest_path, manifest_body.as_bytes())
                .map_err(|e| format!("write {}: {e}", manifest_path.display()))?;
            println!(
                "SLIM MANIFEST OK: {} ({} artifacts)",
                manifest_path.display(),
                manifest_lines.len()
            );
            Ok(())
        }
        "verify" => {
            let mut kkl1_path: Option<PathBuf> = None;
            let mut kkm1_path: Option<PathBuf> = None;
            let mut kind: Option<ModelKind> = None;
            let mut legacy_bin_path: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--kkl1" => {
                        i += 1;
                        kkl1_path = rest.get(i).map(PathBuf::from);
                    }
                    "--kkm1" => {
                        i += 1;
                        kkm1_path = rest.get(i).map(PathBuf::from);
                    }
                    "--kind" | "-k" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --kind")?;
                        kind = Some(parse_kind(val)?);
                    }
                    "--verify-accuracy" => {
                        i += 1;
                        let val = rest
                            .get(i)
                            .ok_or("missing legacy .bin path for --verify-accuracy")?;
                        legacy_bin_path = Some(PathBuf::from(val));
                    }
                    flag => return Err(format!("unknown verify flag: {flag}")),
                }
                i += 1;
            }
            if let Some(p) = kkl1_path {
                let data = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
                let r = Kkl1Reader::from_bytes(&data).map_err(|e| e.to_string())?;
                println!(
                    "VERIFY KKL1 OK: {} bytes={} roots={} stems={} crc32=0x{:08x}",
                    p.display(),
                    data.len(),
                    r.header().root_count,
                    r.header().stem_count,
                    r.header().crc32,
                );
                Ok(())
            } else if let Some(p) = kkm1_path {
                let kind = kind.ok_or("verify --kkm1 requires --kind <analysis|lemma|upos>")?;
                let data = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
                let schema = kind.canonical_schema_hash();
                let ref_entries = match &legacy_bin_path {
                    Some(ref_p) => {
                        let raw = fs::read(ref_p)
                            .map_err(|e| format!("read {}: {e}", ref_p.display()))?;
                        Some(parse_legacy_bin(&raw).map_err(|e| e.to_string())?)
                    }
                    None => None,
                };
                match kind {
                    ModelKind::Analysis | ModelKind::Lemma => {
                        let r = Kkm1ScalarReader::from_bytes(&data, kind, schema)
                            .map_err(|e| e.to_string())?;
                        println!(
                            "VERIFY KKM1 OK: {} kind={:?} bytes={} entries={} crc32=0x{:08x}",
                            p.display(),
                            kind,
                            data.len(),
                            r.header().entry_count,
                            r.header().crc32,
                        );
                        if let Some(ref entries) = ref_entries {
                            let rep = verify_scalar_quant_accuracy(
                                entries,
                                &r,
                                ACCURACY_GROUPS,
                                ACCURACY_SCALAR_CANDIDATES,
                                ACCURACY_FEATURES,
                            );
                            check_accuracy_report(kind.name(), rep)?;
                        }
                    }
                    ModelKind::Upos => {
                        let r =
                            Kkm1UposReader::from_bytes(&data, schema).map_err(|e| e.to_string())?;
                        println!(
                            "VERIFY KKM1 OK: {} kind=Upos bytes={} feats={} postings={} crc32=0x{:08x}",
                            p.display(),
                            data.len(),
                            r.header().entry_count,
                            r.subheader().posting_count,
                            r.header().crc32,
                        );
                        if let Some(ref entries) = ref_entries {
                            let rep = verify_upos_quant_accuracy(
                                entries,
                                &r,
                                ACCURACY_GROUPS,
                                ACCURACY_FEATURES,
                            );
                            check_accuracy_report(kind.name(), rep)?;
                        }
                    }
                }
                Ok(())
            } else {
                Err("verify requires --kkl1 <file> or --kkm1 <file> --kind <kind>".into())
            }
        }
        "build-norm" => {
            let mut bootstrap = false;
            let mut output: Option<PathBuf> = None;
            let mut manifest: Option<PathBuf> = None;
            let mut manifest_prefix: Option<String> = None;
            let mut no_manifest = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--bootstrap" => bootstrap = true,
                    "--output" | "-o" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --output")?;
                        output = Some(PathBuf::from(val));
                    }
                    "--manifest" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --manifest")?;
                        manifest = Some(PathBuf::from(val));
                    }
                    "--manifest-prefix" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --manifest-prefix")?;
                        manifest_prefix = Some(val.clone());
                    }
                    "--no-manifest" => no_manifest = true,
                    flag => return Err(format!("unknown build-norm flag: {flag}")),
                }
                i += 1;
            }
            let _ = bootstrap; // Deterministic bootstrap fixture until Task 6 adds trained inputs.
            let out_path =
                output.unwrap_or_else(|| PathBuf::from("crates/kokek-norm/data/norm.kkn1"));
            let out_dir = out_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            fs::create_dir_all(out_dir)
                .map_err(|e| format!("create_dir_all {}: {e}", out_dir.display()))?;

            let input = bootstrap_kkn1_input();
            let bytes = build_kkn1_bytes(&input).map_err(|e| e.to_string())?;
            let hdr = verify_kkn1_bytes(&bytes).map_err(|e| e.to_string())?;
            fs::write(&out_path, &bytes)
                .map_err(|e| format!("write {}: {e}", out_path.display()))?;
            let digest = hex_sha256(&sha256(&bytes));
            println!(
                "KKN1 OK: {} bytes={} flags=0x{:04x} uni={} bi={} char={} foreign={} brands={} deasc={}+{} skel={}/{} split={} merge={} norm={}+{} crc32=0x{:08x} sha256={}",
                out_path.display(),
                bytes.len(),
                hdr.flags,
                hdr.unigram_count,
                hdr.bigram_count,
                hdr.char_weight_count,
                hdr.foreign_keep_count,
                hdr.brand_count,
                hdr.deasc_dense_count,
                hdr.deasc_sparse_count,
                hdr.skeleton_count,
                hdr.skeleton_target_count,
                hdr.split_count,
                hdr.merge_count,
                hdr.norm_dense_count,
                hdr.norm_sparse_count,
                hdr.crc32,
                digest,
            );
            if !no_manifest {
                let manifest_path = manifest.unwrap_or_else(|| out_dir.join("NORM.sha256"));
                let prefix = format_manifest_prefix(manifest_prefix.as_deref(), out_dir);
                let file_name = out_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or("invalid --output file name")?;
                let body = format!("{digest}  {prefix}{file_name}\n");
                fs::write(&manifest_path, body.as_bytes())
                    .map_err(|e| format!("write {}: {e}", manifest_path.display()))?;
                println!("NORM MANIFEST OK: {}", manifest_path.display());
            }
            Ok(())
        }
        "verify-norm" => {
            let mut input: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--input" | "-i" => {
                        i += 1;
                        let val = rest.get(i).ok_or("missing value for --input")?;
                        input = Some(PathBuf::from(val));
                    }
                    flag => return Err(format!("unknown verify-norm flag: {flag}")),
                }
                i += 1;
            }
            let path = input.ok_or("verify-norm requires --input <file.kkn1>")?;
            let data = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let hdr = verify_kkn1_bytes(&data).map_err(|e| e.to_string())?;
            let digest = hex_sha256(&sha256(&data));
            println!(
                "VERIFY KKN1 OK: {} bytes={} flags=0x{:04x} uni={} bi={} char={} foreign={} brands={} deasc={}+{} skel={}/{} split={} merge={} norm={}+{} crc32=0x{:08x} sha256={}",
                path.display(),
                data.len(),
                hdr.flags,
                hdr.unigram_count,
                hdr.bigram_count,
                hdr.char_weight_count,
                hdr.foreign_keep_count,
                hdr.brand_count,
                hdr.deasc_dense_count,
                hdr.deasc_sparse_count,
                hdr.skeleton_count,
                hdr.skeleton_target_count,
                hdr.split_count,
                hdr.merge_count,
                hdr.norm_dense_count,
                hdr.norm_sparse_count,
                hdr.crc32,
                digest,
            );
            Ok(())
        }
        "-h" | "--help" | "help" => {
            usage();
            Ok(())
        }
        other => {
            usage();
            Err(format!("unknown subcommand: {other}"))
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}
