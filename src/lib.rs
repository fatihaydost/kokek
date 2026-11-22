//! `kokek`: fast, zero-dependency Turkish morphological analyzer, generator, and disambiguator.
//!
//! This root crate is a thin façade re-exporting [`kokek_core`]'s English primary API alongside
//! [`tr`] and deprecated root-level Turkish aliases for v0.3.x source compatibility.
#![forbid(unsafe_code)]

pub use kokek_core::*;

// Deprecated root-level Turkish compatibility aliases (use `kokek::*` English API or `kokek::tr::*`).

#[deprecated(
    since = "0.3.0",
    note = "use `kokek::Analyzer` or `kokek::tr::Cozumleyici`"
)]
pub type Cozumleyici = kokek_core::Analyzer;

#[deprecated(since = "0.3.0", note = "use `kokek::Analysis` or `kokek::tr::Analiz`")]
pub type Analiz = kokek_core::Analysis;

#[deprecated(since = "0.3.0", note = "use `kokek::Morpheme` or `kokek::tr::Ek`")]
pub type Ek = kokek_core::Morpheme;

#[deprecated(since = "0.3.0", note = "use `kokek::MorphemeId` or `kokek::tr::EkId`")]
pub type EkId = kokek_core::MorphemeId;

#[cfg(feature = "ud")]
#[deprecated(since = "0.3.0", note = "use `kokek::Reading` or `kokek::tr::Okuma`")]
pub type Okuma = kokek_core::Reading;

#[deprecated(
    since = "0.3.0",
    note = "use `kokek::fallback_root` or `kokek::tr::yedek_arama_koku`"
)]
pub use kokek_core::tr::yedek_arama_koku;

#[deprecated(
    since = "0.3.0",
    note = "use `kokek::fallback_roots` or `kokek::tr::yedek_arama_kokleri`"
)]
pub use kokek_core::tr::yedek_arama_kokleri;

#[deprecated(
    since = "0.3.0",
    note = "use `kokek::pos_compatible` or `kokek::tr::tur_uyumlu`"
)]
pub use kokek_core::tr::tur_uyumlu;

#[deprecated(
    since = "0.3.0",
    note = "use `kokek::tokenize` or `kokek::tr::bolutleme`"
)]
pub use kokek_core::tokenize as bolutleme;

#[deprecated(
    since = "0.3.0",
    note = "use `kokek::automaton` or `kokek::tr::morfotaktik`"
)]
pub use kokek_core::automaton as morfotaktik;

#[deprecated(since = "0.3.0", note = "use `kokek::disambig` or `kokek::tr::secim`")]
pub use kokek_core::disambig as secim;

#[deprecated(since = "0.3.0", note = "use `kokek::phonology` or `kokek::tr::ses`")]
pub use kokek_core::phonology as ses;

#[deprecated(since = "0.3.0", note = "use `kokek::lexicon` or `kokek::tr::sozluk`")]
pub use kokek_core::lexicon as sozluk;
