//! Backward-compatible Turkish re-export seam (populated with full `CozumleyiciTrExt` aliases in S6).

pub use crate::analyze::{Cozumleyici, yedek_arama_kokleri, yedek_arama_koku};
pub use crate::automaton::{Analiz, Ek};
pub use crate::lexicon::{FiilGovde, Govde, Kok, Oznitelik, Sozluk, Tur, ZamirTur};
pub use crate::tokenize::{Parca, ParcaTuru, cumle_parcalari, cumleler, parcalar};
#[cfg(feature = "ud")]
pub use crate::ud::Okuma;
pub use crate::ud::tur_uyumlu;
