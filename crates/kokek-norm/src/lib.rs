//! `kokek-norm`: zero-dependency Turkish text normalization, deasciification, and spelling model.
//!
//! Reads compact, versioned, checksummed, zero-copy `KKN1` normalization artifacts (`norm.kkn1`)
//! using 100% safe Rust (`#![forbid(unsafe_code)]`) with zero external runtime dependencies.
#![forbid(unsafe_code)]

pub mod char_harmony;
pub mod circumflex;
pub mod deasciify;
pub mod kkn1;
pub mod lm;
pub mod protect;

pub use circumflex::CircumflexPolicy;
pub use deasciify::DeasciifyOptions;
pub use kkn1::{
    CHAR_SCHEMA_HASH, CasingRole, DEASC_SCHEMA_HASH, KKN1_HEADER_LEN, KKN1_MAGIC, KKN1_VERSION,
    Kkn1Header, NORM_SCHEMA_HASH, NormalizationModel, SkeletonIter,
};
pub use lm::NormLm;
