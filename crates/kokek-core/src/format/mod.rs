//! Zero-dependency morphological output formatters and lossless Universal Dependencies v2 CoNLL-U
//! records (`MIT OR Apache-2.0`).
//!
//! Exposes six morphological formats behind [`OutputFormat`] and [`Analysis::format_as`]:
//! - [`OutputFormat::ZemberekDefault`]
//! - [`OutputFormat::Oflazer`] ([`OflazerDialect`]: `MetuSabanci`, `Oflazer94`, `Sak2008`, `StarlangUpper`)
//! - [`OutputFormat::Conllu`] ([`MwtSplitMode`]: `CopulaAndKi`, `CopulaOnly`, `None`)
//! - [`OutputFormat::Apertium`]
//! - [`OutputFormat::UniMorph`]
//! - [`OutputFormat::Leipzig`]
//!
//! Plus structured [`ConlluSentence`] / [`ConlluToken`] / [`ConlluMwtSpan`] / [`ConlluFeats`]
//! types for lossless CoNLL-U v2 round-trip I/O and downstream dependency parsing.

pub mod conllu;
pub(crate) mod ig;
pub mod oflazer;
pub mod research;

use std::fmt;

use crate::automaton::Analysis;

pub use conllu::{
    ConlluEmptyNode, ConlluFeats, ConlluMwtSpan, ConlluSentence, ConlluToken, MwtSplitMode,
};
pub use oflazer::OflazerDialect;

/// Target morphological output format for [`Analysis::format_as`] and [`Analysis::write_formatted`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum OutputFormat {
    /// Zemberek-style long format (`[kitap:Noun] kitap:Noun+lar:A3pl+ımız:P1pl+dan:Abl`),
    /// emitting realized morphemes without zero-surface morphemes or secondary POS tags.
    ZemberekDefault,
    /// Strict Kemal Oflazer notation in one of 4 research dialects.
    Oflazer(OflazerDialect),
    /// Universal Dependencies v2 CoNLL-U token projection with configurable MWT splitting.
    Conllu(MwtSplitMode),
    /// Apertium Turkic tagset (`kitap<n><pl><px1pl><abl>`).
    Apertium,
    /// UniMorph / SIGMORPHON 3-column TSV row (`kitap\tkitaplarımızdan\tN;ABL;PL;PSS1P`).
    UniMorph,
    /// Two-tier Leipzig Interlinear Glossing Rules (`kitab-ımız-dan\tkitap-POSS.1PL-ABL`).
    Leipzig,
}

impl Analysis {
    /// Formats this analysis in the requested [`OutputFormat`] using `surface` to recover
    /// realized stem allomorphs and proper-noun casing.
    pub fn format_as(&self, surface: &str, format: OutputFormat) -> String {
        let mut out = String::with_capacity(surface.len() * 2 + 24);
        let _ = self.write_formatted_dyn(surface, format, &mut out);
        out
    }

    /// Writes this analysis in the requested [`OutputFormat`] directly into `out`.
    pub fn write_formatted(
        &self,
        surface: &str,
        format: OutputFormat,
        out: &mut impl fmt::Write,
    ) -> fmt::Result {
        self.write_formatted_dyn(surface, format, out)
    }

    fn write_formatted_dyn(
        &self,
        surface: &str,
        format: OutputFormat,
        out: &mut dyn fmt::Write,
    ) -> fmt::Result {
        match format {
            OutputFormat::ZemberekDefault => oflazer::write_zemberek_default(self, surface, out),
            OutputFormat::Oflazer(dialect) => oflazer::write_oflazer(self, surface, dialect, out),
            OutputFormat::Conllu(mode) => conllu::write_conllu_analysis(self, surface, mode, out),
            OutputFormat::Apertium => research::write_apertium(self, surface, out),
            OutputFormat::UniMorph => research::write_unimorph(self, surface, out),
            OutputFormat::Leipzig => research::write_leipzig(self, surface, out),
        }
    }
}
