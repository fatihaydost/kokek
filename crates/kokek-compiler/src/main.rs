//! CLI entrypoint for `kokek-compiler` (zero external dependencies).
//!
//! Usage:
//!   kokek-compiler kkl1 --input <zemberek-dir> --output <out.kkl1> [--slim]
//!   kokek-compiler kkm1 --kind <analysis|lemma|upos> --input <in.bin> --output <out.kkm1> [--quant <i16|f32>]
//!   kokek-compiler verify --kkl1 <file.kkl1>
//!   kokek-compiler verify --kkm1 <file.kkm1> --kind <analysis|lemma|upos>

#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use kokek_compiler::hash::{hex_sha256, sha256};
use kokek_compiler::kkl1::{Kkl1Options, Kkl1Reader, encode_kkl1_from_dir};
use kokek_compiler::kkm1::{
    Kkm1ScalarReader, Kkm1UposReader, ModelKind, QuantType, encode_kkm1, parse_legacy_bin,
};

fn usage() {
    eprintln!(
        "kokek-compiler: offline binary compiler for kokek (KKL1 / KKM1)\n\n\
         USAGE:\n  \
           kokek-compiler kkl1 --input <zemberek-dir> --output <out.kkl1> [--slim]\n  \
           kokek-compiler kkm1 --kind <analysis|lemma|upos> --input <in.bin> --output <out.kkm1> [--quant <i16|f32>]\n  \
           kokek-compiler verify --kkl1 <file.kkl1>\n  \
           kokek-compiler verify --kkm1 <file.kkm1> --kind <analysis|lemma|upos>"
    );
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
                    flag => return Err(format!("unknown kkm1 flag: {flag}")),
                }
                i += 1;
            }
            let kind = kind.ok_or("missing --kind <analysis|lemma|upos>")?;
            let input = input.ok_or("missing --input <in.bin>")?;
            let output = output.ok_or("missing --output <out.kkm1>")?;
            let raw = fs::read(&input).map_err(|e| format!("read {}: {e}", input.display()))?;
            let entries = parse_legacy_bin(&raw).map_err(|e| e.to_string())?;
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
                "KKM1 OK: {} kind={:?} quant={:?} bytes={} entries={} scale={:.6e} max_err={:.6e} crc32=0x{:08x} sha256={}",
                output.display(),
                kind,
                quant,
                built.bytes.len(),
                built.header.entry_count,
                built.header.scale,
                built.stats.max_abs_err,
                built.header.crc32,
                digest,
            );
            Ok(())
        }
        "verify" => {
            let mut kkl1_path: Option<PathBuf> = None;
            let mut kkm1_path: Option<PathBuf> = None;
            let mut kind: Option<ModelKind> = None;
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
                    }
                }
                Ok(())
            } else {
                Err("verify requires --kkl1 <file> or --kkm1 <file> --kind <kind>".into())
            }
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
