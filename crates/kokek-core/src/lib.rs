//! kokek-core: Türkçe morfolojik çözümleyici çekirdeği (sıfır çalışma zamanı bağımlılığı).
//!
//! `kitaplarımızdan` → `kitap+lar+ımız+dan`. Sözlük ve ek kuralları Zemberek-NLP'den
//! (Apache-2.0) uyarlanmıştır; bkz. `NOTICE`.
#![forbid(unsafe_code)]

pub mod analyze;
pub mod automaton;
pub mod disambig;
pub mod error;
pub mod generate;
pub mod lexicon;
pub mod normalize;
pub mod phonology;
pub mod tokenize;
pub mod tr;
pub mod ud;

// Backward-compatible module aliases preserved during S2–S5 (English promotion happens in S6).
pub use automaton as morfotaktik;
pub use disambig as secim;
pub use lexicon as sozluk;
pub use phonology as ses;
pub use tokenize as bolutleme;

// Core public re-exports (backward-compatible Turkish root symbols + v0.3 configuration types).
pub use analyze::{
    Analiz, AnalysisMode, AnalyzerBuilder, CacheConfig, Cozumleyici, Ek, yedek_arama_kokleri,
    yedek_arama_koku,
};
pub use automaton::{EkId, MorphemeId};
pub use disambig::{QuantizedModel, QuantizedUposModel};
pub use error::{KokekError, Result};
pub use generate::{ApostrophePolicy, SuffixSpec};
pub use lexicon::{CompiledLexicon, OverlayLexicon};
pub use phonology::{syllabify, syllabify_strict};
#[cfg(feature = "ud")]
pub use ud::Okuma;
pub use ud::{UdFeats, tur_uyumlu};
