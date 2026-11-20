//! `kokek`: Türkçe morfolojik çözümleyici.
//!
//! Bu kök paket, sıfır çalışma zamanı bağımlılıklı [`kokek_core`] çekirdeğini dışa aktaran ince
//! uyumluluk cephesidir (`crates/kokek-core`).
#![forbid(unsafe_code)]

pub use kokek_core::*;
