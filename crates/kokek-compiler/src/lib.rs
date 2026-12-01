//! Offline compiler for `kokek` zero-copy binary formats (`KKL1` lexicon, `KKM1` models & `KKN1` normalization).
//!
//! Implements `docs/specs/binary-formats.md` with zero external runtime dependencies and
//! `#![forbid(unsafe_code)]`.

#![forbid(unsafe_code)]

pub mod dict_parser;
pub mod hash;
pub mod io_util;
pub mod kkl1;
pub mod kkm1;
pub mod kkn1;
pub mod prefix;

use std::fmt;

/// Typed errors returned by `kokek-compiler` encoders and validators.
#[non_exhaustive]
#[derive(Debug)]
pub enum CompilerError {
    InvalidMagic {
        expected: [u8; 4],
        found: [u8; 4],
    },
    UnsupportedVersion {
        format: &'static str,
        found: u16,
        supported: u16,
    },
    CorruptChecksum {
        format: &'static str,
        expected: u32,
        actual: u32,
    },
    TruncatedData {
        format: &'static str,
        expected_min: usize,
        actual: usize,
    },
    InvalidLayout {
        format: &'static str,
        detail: &'static str,
    },
    SchemaMismatch {
        model: &'static str,
        expected: u64,
        found: u64,
    },
    ModelKindMismatch {
        expected: u8,
        found: u8,
    },
    Io(std::io::Error),
}

impl fmt::Display for CompilerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic { expected, found } => {
                write!(f, "invalid magic: expected {expected:?}, found {found:?}")
            }
            Self::UnsupportedVersion {
                format,
                found,
                supported,
            } => write!(
                f,
                "unsupported {format} version {found} (supported: {supported})"
            ),
            Self::CorruptChecksum {
                format,
                expected,
                actual,
            } => write!(
                f,
                "corrupt {format} CRC-32: expected 0x{expected:08x}, computed 0x{actual:08x}"
            ),
            Self::TruncatedData {
                format,
                expected_min,
                actual,
            } => write!(
                f,
                "truncated {format} data: expected at least {expected_min} bytes, got {actual}"
            ),
            Self::InvalidLayout { format, detail } => {
                write!(f, "invalid {format} layout: {detail}")
            }
            Self::SchemaMismatch {
                model,
                expected,
                found,
            } => write!(
                f,
                "schema mismatch for {model}: expected 0x{expected:016x}, found 0x{found:016x}"
            ),
            Self::ModelKindMismatch { expected, found } => {
                write!(f, "model kind mismatch: expected {expected}, found {found}")
            }
            Self::Io(err) => write!(f, "I/O error: {err}"),
        }
    }
}

impl std::error::Error for CompilerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for CompilerError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}
