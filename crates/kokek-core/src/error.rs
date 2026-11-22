//! Typed error definitions for `kokek-core` (zero external dependencies).

use std::fmt;

use crate::lexicon::Tur;

/// Part-of-speech type alias used by [`KokekError::UnknownRoot`] (promoted to the English `Pos`
/// enum in Slice S6).
pub type Pos = Tur;

/// Convenience result alias for fallible `kokek-core` operations.
pub type Result<T> = std::result::Result<T, KokekError>;

/// Errors returned by `kokek-core` binary loaders, dictionary parsers, and surface generators.
#[non_exhaustive]
#[derive(Debug)]
pub enum KokekError {
    /// Binary artifact header did not begin with the expected 4-byte magic identifier.
    InvalidMagic { expected: [u8; 4], found: [u8; 4] },
    /// Binary artifact format version is not supported by this build.
    UnsupportedVersion {
        format: &'static str,
        found: u16,
        supported: u16,
    },
    /// IEEE 802.3 CRC-32 checksum verification failed.
    CorruptChecksum {
        format: &'static str,
        expected: u32,
        actual: u32,
    },
    /// Binary artifact ended before the minimum required header or section byte length.
    TruncatedData {
        format: &'static str,
        expected_min: usize,
        actual: usize,
    },
    /// Binary artifact violated structural layout, alignment, bounds, or UTF-8 invariants.
    InvalidLayout {
        format: &'static str,
        detail: &'static str,
    },
    /// Model feature schema hash does not match this engine's feature extractor.
    SchemaMismatch {
        model: &'static str,
        expected: u64,
        found: u64,
    },
    /// Model header `model_kind` tag did not match the expected model role.
    ModelKindMismatch { expected: u8, found: u8 },
    /// Malformed line in a user-supplied Zemberek `.dict` overlay.
    InvalidDictionaryLine { line: usize, detail: String },
    /// Requested root and part-of-speech pair was not found in the lexicon.
    UnknownRoot { root: String, pos: Pos },
    /// Requested morpheme sequence is not accepted by the morphotactic automaton.
    InvalidMorphemeSequence {
        state: &'static str,
        morpheme: String,
    },
    /// Input string exceeded the maximum allowed UTF-8 byte length.
    InputTooLong { bytes: usize, max_bytes: usize },
    /// Underlying operating-system I/O failure.
    Io(std::io::Error),
}

fn format_magic(bytes: [u8; 4]) -> String {
    let mut out = String::with_capacity(4);
    for b in bytes {
        if b.is_ascii_graphic() || b == b' ' {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("\\x{b:02x}"));
        }
    }
    out
}

impl fmt::Display for KokekError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic { expected, found } => write!(
                f,
                "invalid binary magic: expected {:?}, found {:?}",
                format_magic(*expected),
                format_magic(*found)
            ),
            Self::UnsupportedVersion {
                format,
                found,
                supported,
            } => write!(
                f,
                "unsupported {format} format version {found} (supported: {supported})"
            ),
            Self::CorruptChecksum {
                format,
                expected,
                actual,
            } => write!(
                f,
                "corrupt {format} checksum: expected 0x{expected:08x}, computed 0x{actual:08x}"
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
                "model schema mismatch for {model}: expected 0x{expected:016x}, found 0x{found:016x}"
            ),
            Self::ModelKindMismatch { expected, found } => {
                write!(f, "model kind mismatch: expected {expected}, found {found}")
            }
            Self::InvalidDictionaryLine { line, detail } => {
                write!(f, "invalid dictionary line {line}: {detail}")
            }
            Self::UnknownRoot { root, pos } => {
                write!(f, "unknown root {root:?} with POS {pos:?}")
            }
            Self::InvalidMorphemeSequence { state, morpheme } => write!(
                f,
                "invalid morpheme sequence at state {state:?}: morpheme {morpheme:?} not accepted"
            ),
            Self::InputTooLong { bytes, max_bytes } => write!(
                f,
                "input length {bytes} bytes exceeds maximum allowed {max_bytes} bytes"
            ),
            Self::Io(err) => write!(f, "I/O error: {err}"),
        }
    }
}

impl std::error::Error for KokekError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for KokekError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use super::*;

    #[test]
    fn error_is_send_sync_and_formats_all_variants() {
        fn assert_error<T: std::error::Error + Send + Sync + 'static>() {}
        assert_error::<KokekError>();

        let io_err = KokekError::from(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "missing file",
        ));
        assert!(io_err.source().is_some());
        assert!(io_err.to_string().contains("missing file"));

        let cases = [
            KokekError::InvalidMagic {
                expected: *b"KKL1",
                found: *b"BAD\0",
            },
            KokekError::UnsupportedVersion {
                format: "KKL1",
                found: 2,
                supported: 1,
            },
            KokekError::CorruptChecksum {
                format: "KKM1",
                expected: 0x1234_5678,
                actual: 0xdead_beef,
            },
            KokekError::TruncatedData {
                format: "KKL1",
                expected_min: 192,
                actual: 16,
            },
            KokekError::InvalidLayout {
                format: "KKM1",
                detail: "non-monotonic bucket offsets",
            },
            KokekError::SchemaMismatch {
                model: "secim",
                expected: 0x1111,
                found: 0x2222,
            },
            KokekError::ModelKindMismatch {
                expected: 1,
                found: 3,
            },
            KokekError::InvalidDictionaryLine {
                line: 4,
                detail: "empty headword".into(),
            },
            KokekError::UnknownRoot {
                root: "qwrtz".into(),
                pos: Tur::Isim,
            },
            KokekError::InvalidMorphemeSequence {
                state: "Root",
                morpheme: "Past".into(),
            },
            KokekError::InputTooLong {
                bytes: 512,
                max_bytes: 256,
            },
        ];

        for err in cases {
            assert!(err.source().is_none());
            assert!(!err.to_string().is_empty());
        }
    }
}
