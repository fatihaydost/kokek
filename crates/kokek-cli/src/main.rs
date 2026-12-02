//! `kokek`: zero-dependency command-line interface for Turkish morphological analysis,
//! stemming, root extraction, forward generation, dynamic suffix attachment, diacritic
//! restoration, contextual deasciification, sentence normalization, spellchecking, and
//! `KKL1`/`KKM1`/`KKN1` binary artifact inspection.
//!
//! # Subcommands
//! - `analyze`: sentence disambiguation (`--word` for all per-word morphological parses)
//! - `stem`: derivation-preserving search stems (`Analyzer::search_stems`)
//! - `root`: deep dictionary search roots (`Analyzer::search_roots`)
//! - `generate`: forward morphological surface generation (`Analyzer::generate`)
//! - `attach`: smart Turkish dynamic suffix attachment (`Analyzer::attach`)
//! - `restore`: Turkish diacritic restoration (`Analyzer::restore_diacritics`)
//! - `suggest`: weighted Damerau-Levenshtein spelling suggestions (`Analyzer::suggest`)
//! - `deasciify`: contextual Turkish deasciifier (`kokek-norm`, requires `--features norm`)
//! - `normalize`: Semi-Markov Turkish sentence normalizer (`kokek-norm`, requires `--features norm`)
//! - `spell`: LM + context-ranked spellchecker (falls back to `kokek-core::suggest` without `norm`)
//! - `inspect`: zero-copy `KKL1` / `KKM1` / `KKN1` header, schema, and CRC-32 verification
//!
//! # Exit Codes
//! - `0`: Success (including clean termination on `BrokenPipe`)
//! - `1`: Runtime, I/O, corrupt binary artifact, dictionary, or morphology error
//! - `2`: Invalid CLI arguments, missing required parameters, or disabled optional feature

#![forbid(unsafe_code)]

mod args;
mod commands;
mod inspect;
mod json;

use std::env;
use std::io::{self, BufWriter, StdoutLock, Write};
use std::process::ExitCode;

/// Rebuild hint emitted with exit code `2` when a `kokek-norm` command runs without `norm`.
#[cfg(not(feature = "norm"))]
pub(crate) const NORM_REBUILD_HINT: &str = "Rebuild with: cargo build -p kokek-cli --features norm";

/// Typed CLI outcome error mapping cleanly to UNIX exit codes (`0`, `1`, `2`).
pub(crate) enum CliError {
    /// Downstream pipe closed (`EPIPE`); terminate silently with exit code `0`.
    BrokenPipe,
    /// Invalid CLI flag, unknown subcommand, or missing required argument (exit code `2`).
    Usage { message: String, hint: &'static str },
    /// Runtime, I/O, binary validation, dictionary, or morphological error (exit code `1`).
    Runtime(String),
}

impl CliError {
    pub(crate) fn usage(message: impl Into<String>, hint: &'static str) -> Self {
        Self::Usage {
            message: message.into(),
            hint,
        }
    }

    pub(crate) fn runtime(message: impl Into<String>) -> Self {
        Self::Runtime(message.into())
    }
}

/// Buffered `stdout` writer that treats `BrokenPipe` as clean termination instead of panicking.
pub(crate) struct Out<'a> {
    writer: BufWriter<StdoutLock<'a>>,
}

impl<'a> Out<'a> {
    pub(crate) fn new(lock: StdoutLock<'a>) -> Self {
        Self {
            writer: BufWriter::new(lock),
        }
    }

    pub(crate) fn write_str(&mut self, s: &str) -> Result<(), CliError> {
        self.writer.write_all(s.as_bytes()).map_err(map_io_err)
    }

    pub(crate) fn write_line(&mut self, s: &str) -> Result<(), CliError> {
        self.writer.write_all(s.as_bytes()).map_err(map_io_err)?;
        self.writer.write_all(b"\n").map_err(map_io_err)
    }

    pub(crate) fn flush(&mut self) -> Result<(), CliError> {
        self.writer.flush().map_err(map_io_err)
    }
}

fn map_io_err(err: io::Error) -> CliError {
    if err.kind() == io::ErrorKind::BrokenPipe {
        CliError::BrokenPipe
    } else {
        CliError::Runtime(format!("stdout write error: {err}"))
    }
}

fn run() -> Result<(), CliError> {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let stdout = io::stdout();
    let mut out = Out::new(stdout.lock());
    let cmd = args::parse_cli(&raw_args)?;
    commands::execute(cmd, &mut out)?;
    out.flush()
}

fn main() -> ExitCode {
    match run() {
        Ok(()) | Err(CliError::BrokenPipe) => ExitCode::SUCCESS,
        Err(CliError::Usage { message, hint }) => {
            let _ = writeln!(io::stderr(), "error: {message}\n{hint}");
            ExitCode::from(2)
        }
        Err(CliError::Runtime(message)) => {
            let _ = writeln!(io::stderr(), "error: {message}");
            ExitCode::from(1)
        }
    }
}
