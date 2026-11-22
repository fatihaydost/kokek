//! Builder interface (`AnalyzerBuilder`) for configuring [`Cozumleyici`].

use std::borrow::Cow;
use std::sync::Arc;

use crate::disambig::{
    ANALYSIS_SCHEMA_HASH, ModelKind, ModelSource, QuantizedModel, try_embedded_secim,
};
#[cfg(feature = "ud")]
use crate::disambig::{LEMMA_SCHEMA_HASH, QuantizedUposModel, UPOS_SCHEMA_HASH, UposModelSource};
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
    analysis_model: Option<ModelSource>,
    #[cfg(feature = "ud")]
    lemma_model: Option<ModelSource>,
    #[cfg(feature = "ud")]
    upos_model: Option<UposModelSource>,
    dict_entries: Vec<String>,
}

impl AnalyzerBuilder {
    /// Creates a new builder with default embedded `KKL1` lexicon, embedded `KKM1` models,
    /// [`AnalysisMode::Strict`], and default [`CacheConfig`].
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

    /// Supplies and eagerly validates a custom `KKM1` morphological disambiguation model
    /// (`ModelKind::Analysis`, full IEEE CRC-32 + `ANALYSIS_SCHEMA_HASH` + layout checks).
    pub fn with_analysis_model_bytes(
        mut self,
        bytes: impl Into<Cow<'static, [u8]>>,
    ) -> Result<Self> {
        let model =
            QuantizedModel::from_cow(bytes.into(), ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)?;
        self.analysis_model = Some(ModelSource::from_model(model));
        Ok(self)
    }

    /// Supplies and eagerly validates a custom `KKM1` UD lemma model (`ModelKind::Lemma`, full
    /// IEEE CRC-32 + `LEMMA_SCHEMA_HASH` + layout checks).
    #[cfg(feature = "ud")]
    pub fn with_lemma_model_bytes(mut self, bytes: impl Into<Cow<'static, [u8]>>) -> Result<Self> {
        let model = QuantizedModel::from_cow(bytes.into(), ModelKind::Lemma, LEMMA_SCHEMA_HASH)?;
        self.lemma_model = Some(ModelSource::from_model(model));
        Ok(self)
    }

    /// Supplies and eagerly validates a custom `KKM1` UD UPOS model (`ModelKind::Upos`, full
    /// IEEE CRC-32 + `UPOS_SCHEMA_HASH` + layout checks).
    #[cfg(feature = "ud")]
    pub fn with_upos_model_bytes(mut self, bytes: impl Into<Cow<'static, [u8]>>) -> Result<Self> {
        let model = QuantizedUposModel::from_cow(bytes.into(), UPOS_SCHEMA_HASH)?;
        self.upos_model = Some(UposModelSource::from_model(model));
        Ok(self)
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
        let analysis_model = match self.analysis_model {
            Some(model) => model,
            None => ModelSource::Static(try_embedded_secim()?),
        };
        #[cfg(feature = "ud")]
        let lemma_model = match self.lemma_model {
            Some(model) => model,
            None => ModelSource::Static(crate::ud::lemma::try_embedded_lemma()?),
        };
        #[cfg(feature = "ud")]
        let upos_model = match self.upos_model {
            Some(model) => model,
            None => UposModelSource::Static(crate::ud::upos::try_embedded_upos()?),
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
            analysis_model,
            #[cfg(feature = "ud")]
            lemma_model,
            #[cfg(feature = "ud")]
            upos_model,
            mode: self.mode,
            cache: CacheHandle::from_config(self.cache),
        })
    }
}
