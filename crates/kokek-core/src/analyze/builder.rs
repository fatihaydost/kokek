//! Builder interface (`AnalyzerBuilder`) for configuring [`Cozumleyici`].

use std::borrow::Cow;
use std::sync::Arc;

use crate::error::Result;
use crate::lexicon::{CompiledLexicon, LexiconSource, OverlayLexicon, parse_dict_line_strict};

use super::cache::{CacheConfig, CacheHandle};
use super::{AnalysisMode, Cozumleyici};

/// Fluent builder for constructing a configured [`Cozumleyici`] (`Clone + Send + Sync`).
#[derive(Clone, Default)]
pub struct AnalyzerBuilder {
    mode: AnalysisMode,
    cache: CacheConfig,
    lexicon_bytes: Option<Cow<'static, [u8]>>,
    dict_entries: Vec<String>,
}

impl AnalyzerBuilder {
    /// Creates a new builder with default embedded `KKL1` lexicon, [`AnalysisMode::Strict`], and
    /// default [`CacheConfig`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the default orthographic analysis mode (`Strict`, `Flexible`, or `Informal`).
    pub fn mode(mut self, mode: AnalysisMode) -> Self {
        self.mode = mode;
        self
    }

    /// Sets the word-analysis cache policy (`Disabled`, `ThreadLocal(cap)`, or `Bounded(cap)`).
    pub fn cache(mut self, config: CacheConfig) -> Self {
        self.cache = config;
        self
    }

    /// Supplies custom `KKL1` binary lexicon bytes (owned `Vec<u8>` or `'static` slice) validated
    /// with full CRC-32, UTF-8, and structural checks during [`Self::build`].
    pub fn with_lexicon_bytes(mut self, bytes: impl Into<Cow<'static, [u8]>>) -> Self {
        self.lexicon_bytes = Some(bytes.into());
        self
    }

    /// Validates and queues Zemberek `.dict` lines to layer onto the base lexicon as an
    /// [`OverlayLexicon`]. Fails fast on malformed lines with `KokekError::InvalidDictionaryLine`.
    pub fn add_dictionary(mut self, dict_lines: impl AsRef<str>) -> Result<Self> {
        let text = dict_lines.as_ref();
        for (idx, line) in text.lines().enumerate() {
            let _ = parse_dict_line_strict(idx + 1, line)?;
        }
        self.dict_entries.push(text.to_string());
        Ok(self)
    }

    /// Finalizes and validates the analyzer configuration.
    pub fn build(self) -> Result<Cozumleyici> {
        let lexicon = match self.lexicon_bytes {
            Some(bytes) => LexiconSource::from_compiled(CompiledLexicon::from_cow(bytes)?),
            None => LexiconSource::Static(CompiledLexicon::try_embedded()?),
        };
        let overlay = if self.dict_entries.is_empty() {
            None
        } else {
            let mut ov = OverlayLexicon::new();
            let base = lexicon.as_compiled();
            for entry in &self.dict_entries {
                ov.add_dictionary(base, entry)?;
            }
            (!ov.is_empty()).then(|| Arc::new(ov))
        };
        Ok(Cozumleyici {
            lexicon,
            overlay,
            mode: self.mode,
            cache: CacheHandle::from_config(self.cache),
        })
    }
}
