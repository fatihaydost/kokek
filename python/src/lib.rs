//! Python bindings for `kokek` (English primary API + macro-generated Turkish compat aliases).
//!
//! Releases the GIL during Rust computation, exposes `Analyzer` as thread-safe (`RwLock`),
//! converts UTF-8 byte spans into Python character indices via `kokek::ByteCharCursor`, and
//! enforces `#![forbid(unsafe_code)]` with zero production `.unwrap()`/`.expect()` calls.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

use kokek_cekirdek::{
    Analysis as CoreAnalysis, AnalysisMode, Analyzer as CoreAnalyzer, AnalyzerBuilder,
    ApostrophePolicy, ByteCharCursor, ConlluMwtSpan as CoreConlluMwtSpan,
    ConlluSentence as CoreConlluSentence, ConlluToken as CoreConlluToken, KokekError, MorphemeId,
    MwtSplitMode, OflazerDialect, OutputFormat as CoreOutputFormat, Pos, PronounKind, SpanKind,
    SuffixSpec, Suggestion as CoreSuggestion, UdFeats, fallback_root as core_fallback_root,
    sentences as core_sentences, syllabify as core_syllabify,
    syllabify_strict as core_syllabify_strict, tokenize as core_tokenize,
};
use kokek_norm::{
    CircumflexPolicy, DeasciifyOptions, NormalizationModel, NormalizeOptions,
    Normalizer as CoreNormalizer, SpanOp as CoreSpanOp, SpellSuggestion as CoreSpellSuggestion,
};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;

fn to_py_err(err: KokekError) -> PyErr {
    match err {
        KokekError::UnknownRoot { .. }
        | KokekError::InvalidMorphemeSequence { .. }
        | KokekError::InvalidDictionaryLine { .. }
        | KokekError::InvalidMagic { .. }
        | KokekError::UnsupportedVersion { .. }
        | KokekError::CorruptChecksum { .. }
        | KokekError::TruncatedData { .. }
        | KokekError::InvalidLayout { .. }
        | KokekError::SchemaMismatch { .. }
        | KokekError::ModelKindMismatch { .. }
        | KokekError::InputTooLong { .. } => PyValueError::new_err(err.to_string()),
        KokekError::Io(io_err) => PyErr::from(io_err),
        other => PyRuntimeError::new_err(other.to_string()),
    }
}

fn parse_circumflex(policy: &str) -> PyResult<CircumflexPolicy> {
    match policy.to_ascii_lowercase().as_str() {
        "preserve" => Ok(CircumflexPolicy::Preserve),
        "restore" => Ok(CircumflexPolicy::Restore),
        "strip" => Ok(CircumflexPolicy::Strip),
        _ => Err(PyValueError::new_err(format!(
            "invalid circumflex policy {policy:?}: expected 'preserve', 'restore', or 'strip'"
        ))),
    }
}

const fn span_op_str(op: CoreSpanOp) -> &'static str {
    match op {
        CoreSpanOp::Deascii => "deascii",
        CoreSpanOp::Elongation => "elongation",
        CoreSpanOp::InformalVerb => "informal_verb",
        CoreSpanOp::Shorthand => "shorthand",
        CoreSpanOp::Typo => "typo",
        CoreSpanOp::Split => "split",
        CoreSpanOp::Merge => "merge",
        CoreSpanOp::ProperCasing => "proper_casing",
        CoreSpanOp::Apostrophe => "apostrophe",
    }
}

fn parse_span_op(op: &str) -> PyResult<CoreSpanOp> {
    match op {
        "deascii" | "Deascii" => Ok(CoreSpanOp::Deascii),
        "elongation" | "Elongation" => Ok(CoreSpanOp::Elongation),
        "informal_verb" | "InformalVerb" => Ok(CoreSpanOp::InformalVerb),
        "shorthand" | "Shorthand" => Ok(CoreSpanOp::Shorthand),
        "typo" | "Typo" => Ok(CoreSpanOp::Typo),
        "split" | "Split" => Ok(CoreSpanOp::Split),
        "merge" | "Merge" => Ok(CoreSpanOp::Merge),
        "proper_casing" | "ProperCasing" => Ok(CoreSpanOp::ProperCasing),
        "apostrophe" | "Apostrophe" => Ok(CoreSpanOp::Apostrophe),
        other => Err(PyValueError::new_err(format!(
            "invalid span op {other:?}: expected 'deascii', 'elongation', 'informal_verb', 'shorthand', 'typo', 'split', 'merge', 'proper_casing', or 'apostrophe' (PascalCase variants also accepted)"
        ))),
    }
}

fn build_deasciify_options(
    circumflex: &str,
    preserve_foreign: bool,
    known_words_only: bool,
) -> PyResult<DeasciifyOptions> {
    Ok(DeasciifyOptions {
        circumflex: parse_circumflex(circumflex)?,
        preserve_foreign,
        known_words_only,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_normalize_options(
    circumflex: &str,
    restore_casing: bool,
    restore_apostrophe: bool,
    split_and_merge: bool,
    expand_informal: bool,
    fix_typos: bool,
    preserve_foreign: bool,
) -> PyResult<NormalizeOptions> {
    Ok(NormalizeOptions {
        circumflex: parse_circumflex(circumflex)?,
        restore_casing,
        restore_apostrophe,
        split_and_merge,
        expand_informal,
        fix_typos,
        preserve_foreign,
    })
}

fn default_module_analyzer() -> &'static CoreAnalyzer {
    static ANALYZER: OnceLock<CoreAnalyzer> = OnceLock::new();
    ANALYZER.get_or_init(CoreAnalyzer::new)
}

fn parse_mode(mode: &str) -> PyResult<AnalysisMode> {
    match mode {
        "strict" => Ok(AnalysisMode::Strict),
        "flexible" => Ok(AnalysisMode::Flexible),
        "informal" => Ok(AnalysisMode::Informal),
        other => Err(PyValueError::new_err(format!(
            "invalid mode {other:?}: expected 'strict', 'flexible', or 'informal'"
        ))),
    }
}

const fn mode_str(mode: AnalysisMode) -> &'static str {
    match mode {
        AnalysisMode::Strict => "strict",
        AnalysisMode::Flexible => "flexible",
        AnalysisMode::Informal => "informal",
    }
}

fn parse_mode_override(
    mode: Option<&str>,
    flexible: Option<bool>,
    esnek: Option<bool>,
) -> PyResult<Option<AnalysisMode>> {
    let flex_flag = match (flexible, esnek) {
        (Some(f), Some(e)) if f != e => {
            return Err(PyValueError::new_err(
                "conflicting 'flexible' and 'esnek' arguments",
            ));
        }
        (Some(f), _) => Some(f),
        (None, Some(e)) => Some(e),
        (None, None) => None,
    };
    match (mode, flex_flag) {
        (Some(_), Some(_)) => Err(PyValueError::new_err(
            "'mode' cannot be combined with 'flexible' or 'esnek'",
        )),
        (Some(m), None) => Ok(Some(parse_mode(m)?)),
        (None, Some(true)) => Ok(Some(AnalysisMode::Flexible)),
        (None, Some(false)) => Ok(Some(AnalysisMode::Strict)),
        (None, None) => Ok(None),
    }
}

fn parse_apostrophe(policy: &str) -> PyResult<ApostrophePolicy> {
    match policy.to_ascii_lowercase().as_str() {
        "auto" => Ok(ApostrophePolicy::Auto),
        "always" => Ok(ApostrophePolicy::Always),
        "never" => Ok(ApostrophePolicy::Never),
        _ => Err(PyValueError::new_err(format!(
            "invalid apostrophe policy {policy:?}: expected 'auto', 'always', or 'never'"
        ))),
    }
}

fn parse_style(style: &str) -> PyResult<CoreOutputFormat> {
    match style.to_ascii_lowercase().as_str() {
        "zemberek" => Ok(CoreOutputFormat::ZemberekDefault),
        "oflazer" => Ok(CoreOutputFormat::Oflazer(OflazerDialect::MetuSabanci)),
        "oflazer94" => Ok(CoreOutputFormat::Oflazer(OflazerDialect::Oflazer94)),
        "oflazer-sak" => Ok(CoreOutputFormat::Oflazer(OflazerDialect::Sak2008)),
        "oflazer-starlang" => Ok(CoreOutputFormat::Oflazer(OflazerDialect::StarlangUpper)),
        "apertium" => Ok(CoreOutputFormat::Apertium),
        "unimorph" => Ok(CoreOutputFormat::UniMorph),
        "leipzig" => Ok(CoreOutputFormat::Leipzig),
        "conllu" => Ok(CoreOutputFormat::Conllu(MwtSplitMode::CopulaAndKi)),
        _ => Err(PyValueError::new_err(format!(
            "invalid style {style:?}: expected 'zemberek', 'oflazer', 'oflazer94', 'oflazer-sak', 'oflazer-starlang', 'apertium', 'unimorph', 'leipzig', or 'conllu'"
        ))),
    }
}

fn parse_mwt(mwt: &str) -> PyResult<MwtSplitMode> {
    match mwt.to_ascii_lowercase().as_str() {
        "copula-and-ki" => Ok(MwtSplitMode::CopulaAndKi),
        "copula-only" => Ok(MwtSplitMode::CopulaOnly),
        "none" => Ok(MwtSplitMode::None),
        _ => Err(PyValueError::new_err(format!(
            "invalid mwt mode {mwt:?}: expected 'copula-and-ki', 'copula-only', or 'none'"
        ))),
    }
}

#[derive(Clone, Copy)]
enum PosTarget {
    Exact(Pos),
    AnyPronoun,
}

impl PosTarget {
    const ALL_PRONOUNS: [Pos; 6] = [
        Pos::Pronoun(PronounKind::Personal),
        Pos::Pronoun(PronounKind::Demonstrative),
        Pos::Pronoun(PronounKind::Reflexive),
        Pos::Pronoun(PronounKind::Question),
        Pos::Pronoun(PronounKind::Quantifier),
        Pos::Pronoun(PronounKind::Other),
    ];

    const fn as_pos_hint(self) -> Pos {
        match self {
            Self::Exact(p) => p,
            Self::AnyPronoun => Pos::Pronoun(PronounKind::Personal),
        }
    }
}

fn parse_pos(raw: &str) -> PyResult<PosTarget> {
    match raw.trim() {
        "Noun" | "noun" | "Isim" => Ok(PosTarget::Exact(Pos::Noun)),
        "ProperNoun" | "Prop" | "proper_noun" | "Ozel" | "OzelIsim" => {
            Ok(PosTarget::Exact(Pos::ProperNoun))
        }
        "Abbreviation" | "Abbr" | "abbreviation" | "Kisa" | "Kisaltma" => {
            Ok(PosTarget::Exact(Pos::Abbreviation))
        }
        "Pronoun" | "Pron" | "pronoun" | "Zamir" => Ok(PosTarget::AnyPronoun),
        "Pronoun(Personal)" | "Personal" => {
            Ok(PosTarget::Exact(Pos::Pronoun(PronounKind::Personal)))
        }
        "Pronoun(Demonstrative)" | "Demonstrative" => {
            Ok(PosTarget::Exact(Pos::Pronoun(PronounKind::Demonstrative)))
        }
        "Pronoun(Quantifier)" | "Quantifier" => {
            Ok(PosTarget::Exact(Pos::Pronoun(PronounKind::Quantifier)))
        }
        "Pronoun(Question)" => Ok(PosTarget::Exact(Pos::Pronoun(PronounKind::Question))),
        "Pronoun(Reflexive)" | "Reflexive" => {
            Ok(PosTarget::Exact(Pos::Pronoun(PronounKind::Reflexive)))
        }
        "Pronoun(Other)" => Ok(PosTarget::Exact(Pos::Pronoun(PronounKind::Other))),
        "Verb" | "verb" | "Fiil" => Ok(PosTarget::Exact(Pos::Verb)),
        "Adjective" | "Adj" | "adjective" | "Sifat" => Ok(PosTarget::Exact(Pos::Adjective)),
        "Numeral" | "Num" | "numeral" | "Sayi" => Ok(PosTarget::Exact(Pos::Numeral)),
        "Adverb" | "Adv" | "adverb" | "Zarf" => Ok(PosTarget::Exact(Pos::Adverb)),
        "Postposition" | "Postp" | "postposition" | "Edat" => {
            Ok(PosTarget::Exact(Pos::Postposition))
        }
        "Question" | "Ques" | "question" | "Soru" => Ok(PosTarget::Exact(Pos::Question)),
        "Conjunction" | "Conj" | "conjunction" | "Baglac" => Ok(PosTarget::Exact(Pos::Conjunction)),
        "Interjection" | "Interj" | "interjection" | "Unlem" => {
            Ok(PosTarget::Exact(Pos::Interjection))
        }
        "Determiner" | "Det" | "determiner" | "Bel" | "Belirleyici" => {
            Ok(PosTarget::Exact(Pos::Determiner))
        }
        "Duplicator" | "Dup" | "duplicator" | "Ik" | "Ikileme" => {
            Ok(PosTarget::Exact(Pos::Duplicator))
        }
        other => Err(PyValueError::new_err(format!("unknown POS tag: {other:?}"))),
    }
}

#[derive(FromPyObject)]
enum SuffixArg {
    Spec(String),
    Morphemes(Vec<String>),
}

impl SuffixArg {
    fn into_spec(self) -> PyResult<SuffixSpec<'static>> {
        match self {
            Self::Spec(s) => SuffixSpec::parse(&s).map_err(to_py_err),
            Self::Morphemes(list) => SuffixSpec::parse(&list.join("+")).map_err(to_py_err),
        }
    }
}

/// Expands a `#[pymethods]` impl block with declarative zero-boilerplate Turkish aliases.
macro_rules! py_tr_methods {
    (
        impl $ty:ident {
            getters {
                $(
                    $alias:ident : $ret:ty = |$s:ident| $body:expr;
                )*
            }
            methods {
                $($extra:item)*
            }
        }
    ) => {
        #[pymethods]
        impl $ty {
            $(
                #[getter]
                fn $alias(&self) -> $ret {
                    let $s = self;
                    $body
                }
            )*
            $($extra)*
        }
    };
    (
        impl $ty:ident {
            mode_aliases {
                $(
                    $tr_name:ident => $en_name:ident ($arg:ident : $arg_ty:ty) -> $mret:ty;
                )*
            }
            methods {
                $($extra:item)*
            }
        }
    ) => {
        #[pymethods]
        impl $ty {
            $(
                #[pyo3(signature = ($arg, esnek = None, *, flexible = None, mode = None))]
                fn $tr_name(
                    &self,
                    py: Python<'_>,
                    $arg: $arg_ty,
                    esnek: Option<bool>,
                    flexible: Option<bool>,
                    mode: Option<&str>,
                ) -> PyResult<$mret> {
                    self.$en_name(py, $arg, flexible, mode, esnek)
                }
            )*
            $($extra)*
        }
    };
}

#[pyclass(frozen, module = "kokek")]
#[derive(Clone)]
struct Analysis {
    core: CoreAnalysis,
    surface: String,
    #[pyo3(get)]
    root: String,
    #[pyo3(get)]
    stem: String,
    #[pyo3(get)]
    dictionary_form: String,
    pos: Pos,
    derived_pos: Pos,
    #[pyo3(get)]
    morphemes: Vec<(&'static str, String)>,
    #[pyo3(get)]
    segmentation: String,
    ud_feats: UdFeats,
}

py_tr_methods! {
    impl Analysis {
        getters {
            kok: &str = |s| &s.root;
            govde: &str = |s| &s.stem;
            lemma: &str = |s| &s.dictionary_form;
            sozluk: &str = |s| &s.dictionary_form;
            pos: &'static str = |s| s.pos.as_str();
            tur: &'static str = |s| s.pos.as_tr_str();
            derived_pos: &'static str = |s| s.derived_pos.as_str();
            son_tur: &'static str = |s| s.derived_pos.as_tr_str();
            ekler: Vec<(&'static str, String)> = |s| s.morphemes.clone();
            bolutleme: &str = |s| &s.segmentation;
            ud_feats_str: String = |s| s.ud_feats.to_string();
        }
        methods {
            #[getter]
            fn ud_feats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
                let dict = PyDict::new(py);
                for (k, v) in self.ud_feats.as_pairs() {
                    dict.set_item(k, v)?;
                }
                Ok(dict)
            }

            #[pyo3(signature = (style = "zemberek"))]
            fn format(&self, style: &str) -> PyResult<String> {
                let fmt = parse_style(style)?;
                Ok(self.core.format_as(&self.surface, fmt))
            }

            fn __repr__(&self) -> String {
                if self.derived_pos == self.pos {
                    format!("Analysis({}, {})", self.segmentation, self.pos.as_str())
                } else {
                    format!(
                        "Analysis({}, {}->{})",
                        self.segmentation,
                        self.pos.as_str(),
                        self.derived_pos.as_str()
                    )
                }
            }
        }
    }
}

impl Analysis {
    fn from_core(a: CoreAnalysis, surface: &str) -> Self {
        let stem = a.stem();
        let derived_pos = a.derived_pos();
        let segmentation = a.segmentation();
        let ud_feats = a.to_ud_feats();
        let core = a.clone();
        Self {
            core,
            surface: surface.to_string(),
            segmentation,
            stem,
            pos: a.pos,
            derived_pos,
            morphemes: a
                .morphemes
                .into_iter()
                .map(|m| (m.id.as_str(), m.surface))
                .collect(),
            root: a.root,
            dictionary_form: a.dictionary_form,
            ud_feats,
        }
    }
}

#[pyclass(frozen, module = "kokek")]
#[derive(Clone)]
struct Span {
    #[pyo3(get)]
    text: String,
    #[pyo3(get)]
    start: usize,
    #[pyo3(get)]
    end: usize,
    kind: SpanKind,
}

py_tr_methods! {
    impl Span {
        getters {
            metin: &str = |s| &s.text;
            bas: usize = |s| s.start;
            son: usize = |s| s.end;
            kind: &'static str = |s| s.kind.as_str();
            tur: &'static str = |s| s.kind.as_tr_str();
        }
        methods {
            fn __repr__(&self) -> String {
                format!(
                    "Span({:?}, {}, {}, {})",
                    self.text,
                    self.start,
                    self.end,
                    self.kind.as_str()
                )
            }
        }
    }
}

#[pyclass(frozen, module = "kokek")]
#[derive(Clone)]
struct Token {
    #[pyo3(get)]
    text: String,
    #[pyo3(get)]
    start: usize,
    #[pyo3(get)]
    end: usize,
    kind: SpanKind,
    #[pyo3(get)]
    root: Option<String>,
    #[pyo3(get)]
    stem: Option<String>,
    #[pyo3(get)]
    lemma: Option<String>,
    #[pyo3(get)]
    upos: &'static str,
    #[pyo3(get)]
    analysis: Option<Analysis>,
}

py_tr_methods! {
    impl Token {
        getters {
            metin: &str = |s| &s.text;
            bas: usize = |s| s.start;
            son: usize = |s| s.end;
            kind: &'static str = |s| s.kind.as_str();
            tur: &'static str = |s| s.kind.as_tr_str();
            kok: Option<&str> = |s| s.root.as_deref();
            govde: Option<&str> = |s| s.stem.as_deref();
            analiz: Option<Analysis> = |s| s.analysis.clone();
        }
        methods {
            fn __repr__(&self) -> String {
                format!(
                    "Token({:?}, root={:?}, stem={:?}, lemma={:?})",
                    self.text, self.root, self.stem, self.lemma
                )
            }
        }
    }
}

#[pyclass(frozen, module = "kokek")]
#[derive(Clone)]
struct Suggestion {
    #[pyo3(get)]
    word: String,
    #[pyo3(get)]
    distance: f32,
}

py_tr_methods! {
    impl Suggestion {
        getters {
            kelime: &str = |s| &s.word;
            mesafe: f32 = |s| s.distance;
        }
        methods {
            fn __repr__(&self) -> String {
                format!("Suggestion({:?}, distance={})", self.word, self.distance)
            }
        }
    }
}

impl From<CoreSuggestion> for Suggestion {
    fn from(s: CoreSuggestion) -> Self {
        Self {
            word: s.word,
            distance: s.distance,
        }
    }
}

#[pyclass(frozen, eq, module = "kokek")]
#[derive(Clone, PartialEq, Eq)]
struct ConlluMwtSpan(CoreConlluMwtSpan);

#[pymethods]
impl ConlluMwtSpan {
    #[getter]
    fn start(&self) -> u32 {
        self.0.start
    }

    #[getter]
    fn end(&self) -> u32 {
        self.0.end
    }

    #[getter]
    fn form(&self) -> &str {
        &self.0.form
    }

    #[getter]
    fn misc(&self) -> Option<&str> {
        self.0.misc.as_deref()
    }

    fn __repr__(&self) -> String {
        format!(
            "ConlluMwtSpan({}-{}, {:?}, misc={:?})",
            self.0.start, self.0.end, self.0.form, self.0.misc
        )
    }
}

impl From<CoreConlluMwtSpan> for ConlluMwtSpan {
    fn from(s: CoreConlluMwtSpan) -> Self {
        Self(s)
    }
}

#[pyclass(frozen, eq, module = "kokek")]
#[derive(Clone, PartialEq, Eq)]
struct ConlluToken(CoreConlluToken);

#[pymethods]
impl ConlluToken {
    #[getter]
    fn id(&self) -> u32 {
        self.0.id
    }

    #[getter]
    fn form(&self) -> &str {
        &self.0.form
    }

    #[getter]
    fn lemma(&self) -> &str {
        &self.0.lemma
    }

    #[getter]
    fn upos(&self) -> &'static str {
        self.0.upos.as_str()
    }

    #[getter]
    fn xpos(&self) -> &str {
        &self.0.xpos
    }

    #[getter]
    fn feats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (k, v) in self.0.feats.pairs() {
            dict.set_item(k, v)?;
        }
        Ok(dict)
    }

    #[getter]
    fn feats_str(&self) -> String {
        self.0.feats.to_string()
    }

    #[getter]
    fn head(&self) -> Option<u32> {
        self.0.head
    }

    #[getter]
    fn deprel(&self) -> Option<&str> {
        self.0.deprel.as_deref()
    }

    #[getter]
    fn deps(&self) -> Option<&str> {
        self.0.deps.as_deref()
    }

    #[getter]
    fn misc(&self) -> Option<&str> {
        self.0.misc.as_deref()
    }

    fn __repr__(&self) -> String {
        format!(
            "ConlluToken({}, {:?}, lemma={:?}, upos={:?})",
            self.0.id,
            self.0.form,
            self.0.lemma,
            self.0.upos.as_str()
        )
    }
}

impl From<CoreConlluToken> for ConlluToken {
    fn from(t: CoreConlluToken) -> Self {
        Self(t)
    }
}

#[pyclass(frozen, eq, module = "kokek")]
#[derive(Clone, PartialEq, Eq)]
struct ConlluSentence(CoreConlluSentence);

#[pymethods]
impl ConlluSentence {
    #[getter]
    fn sent_id(&self) -> Option<&str> {
        self.0.sent_id.as_deref()
    }

    #[getter]
    fn text(&self) -> &str {
        &self.0.text
    }

    #[getter]
    fn comments(&self) -> Vec<String> {
        self.0.comments.clone()
    }

    #[getter]
    fn mwt_spans(&self) -> Vec<ConlluMwtSpan> {
        self.0
            .mwt_spans
            .iter()
            .cloned()
            .map(ConlluMwtSpan::from)
            .collect()
    }

    #[getter]
    fn tokens(&self) -> Vec<ConlluToken> {
        self.0
            .tokens
            .iter()
            .cloned()
            .map(ConlluToken::from)
            .collect()
    }

    fn to_conllu(&self, py: Python<'_>) -> String {
        py.detach(|| self.0.to_conllu())
    }

    #[staticmethod]
    fn parse_all(py: Python<'_>, input: &str) -> PyResult<Vec<Self>> {
        let parsed = py
            .detach(|| CoreConlluSentence::parse_all(input))
            .map_err(to_py_err)?;
        Ok(parsed.into_iter().map(Self).collect())
    }

    fn with_dependencies(&self, heads: Vec<u32>, deprels: Vec<String>) -> PyResult<Self> {
        let refs: Vec<&str> = deprels.iter().map(String::as_str).collect();
        self.0
            .clone()
            .with_dependencies(&heads, &refs)
            .map(Self)
            .map_err(to_py_err)
    }

    fn __str__(&self) -> String {
        self.0.to_conllu()
    }

    fn __repr__(&self) -> String {
        format!(
            "ConlluSentence(sent_id={:?}, text={:?}, tokens={})",
            self.0.sent_id,
            self.0.text,
            self.0.tokens.len()
        )
    }
}

impl From<CoreConlluSentence> for ConlluSentence {
    fn from(s: CoreConlluSentence) -> Self {
        Self(s)
    }
}

fn tokenize_spans(text: &str) -> Vec<Span> {
    let mut cursor = ByteCharCursor::new(text);
    core_tokenize(text)
        .into_iter()
        .map(|s| Span {
            text: s.text.to_string(),
            start: cursor.byte_to_char(s.start),
            end: cursor.byte_to_char(s.end),
            kind: s.kind,
        })
        .collect()
}

#[pyfunction]
fn tokenize(py: Python<'_>, text: &str) -> Vec<Span> {
    py.detach(|| tokenize_spans(text))
}

#[pyfunction]
fn parcalar(py: Python<'_>, metin: &str) -> Vec<Span> {
    tokenize(py, metin)
}

#[pyfunction]
fn sentences(py: Python<'_>, text: &str) -> Vec<String> {
    py.detach(|| {
        core_sentences(text)
            .into_iter()
            .map(str::to_string)
            .collect()
    })
}

#[pyfunction]
fn cumleler(py: Python<'_>, metin: &str) -> Vec<String> {
    sentences(py, metin)
}

#[pyfunction]
fn fallback_root(py: Python<'_>, word: &str) -> String {
    py.detach(|| core_fallback_root(word))
}

#[pyfunction]
fn yedek_arama_koku(py: Python<'_>, kelime: &str) -> String {
    fallback_root(py, kelime)
}

#[pyfunction]
fn syllabify(py: Python<'_>, word: &str) -> Vec<String> {
    py.detach(|| {
        core_syllabify(word)
            .into_iter()
            .map(str::to_string)
            .collect()
    })
}

#[pyfunction]
fn syllabify_strict(py: Python<'_>, word: &str) -> Option<Vec<String>> {
    py.detach(|| {
        core_syllabify_strict(word).map(|parts| parts.into_iter().map(str::to_string).collect())
    })
}

/// Thread-safe Turkish morphological analyzer, generator, and contextual disambiguator.
#[pyclass(frozen, module = "kokek")]
struct Analyzer(Arc<RwLock<CoreAnalyzer>>);

impl Analyzer {
    fn read_inner(&self) -> PyResult<RwLockReadGuard<'_, CoreAnalyzer>> {
        self.0
            .read()
            .map_err(|_| PyRuntimeError::new_err("kokek analyzer lock poisoned"))
    }

    fn write_inner(&self) -> PyResult<RwLockWriteGuard<'_, CoreAnalyzer>> {
        self.0
            .write()
            .map_err(|_| PyRuntimeError::new_err("kokek analyzer lock poisoned"))
    }

    fn run_with_mode<T: Send>(
        &self,
        py: Python<'_>,
        mode: Option<&str>,
        flexible: Option<bool>,
        esnek: Option<bool>,
        f: impl FnOnce(&CoreAnalyzer) -> T + Send,
    ) -> PyResult<T> {
        let override_mode = parse_mode_override(mode, flexible, esnek)?;
        py.detach(|| {
            let ic = self.read_inner()?;
            let eff = override_mode.unwrap_or_else(|| ic.mode());
            if ic.mode() == eff {
                Ok(f(&ic))
            } else {
                let switched = ic.with_mode(eff);
                Ok(f(&switched))
            }
        })
    }

    fn single_term(
        active: &CoreAnalyzer,
        word: &str,
        preserve_derivations: bool,
    ) -> Option<String> {
        let span = core_tokenize(word)
            .into_iter()
            .find(|s| matches!(s.kind, SpanKind::Word | SpanKind::Number))?;
        Some(if preserve_derivations {
            active.stem(span.text)
        } else {
            active.root(span.text)
        })
    }

    fn analyze_text_inner(active: &CoreAnalyzer, text: &str) -> Vec<Vec<Token>> {
        let mut cursor = ByteCharCursor::new(text);
        let mut prev_span: Option<(usize, usize, usize, usize)> = None;
        active
            .analyze_text(text)
            .into_iter()
            .map(|sent| {
                sent.into_iter()
                    .map(|tok| {
                        let (start, end) = match prev_span {
                            Some((bs, be, cs, ce)) if bs == tok.start && be == tok.end => (cs, ce),
                            _ => {
                                let cs = cursor.byte_to_char(tok.start);
                                let ce = cursor.byte_to_char(tok.end);
                                prev_span = Some((tok.start, tok.end, cs, ce));
                                (cs, ce)
                            }
                        };
                        let analysis = tok.analysis.map(|a| Analysis::from_core(a, &tok.text));
                        let root = analysis.as_ref().map(|a| a.root.clone());
                        let stem = analysis.as_ref().map(|a| a.stem.clone());
                        Token {
                            text: tok.text,
                            start,
                            end,
                            kind: tok.kind,
                            root,
                            stem,
                            lemma: tok.lemma,
                            upos: tok.upos.as_str(),
                            analysis,
                        }
                    })
                    .collect()
            })
            .collect()
    }

    fn generate_inner(
        ic: &CoreAnalyzer,
        root: &str,
        pos: PosTarget,
        morphemes: &[MorphemeId],
    ) -> Result<Vec<String>, KokekError> {
        match pos {
            PosTarget::Exact(p) => ic.generate(root, p, morphemes),
            PosTarget::AnyPronoun => {
                let mut forms = Vec::new();
                let mut last_seq_err: Option<KokekError> = None;
                let mut last_err: Option<KokekError> = None;
                for candidate_pos in PosTarget::ALL_PRONOUNS {
                    match ic.generate(root, candidate_pos, morphemes) {
                        Ok(found) => {
                            for f in found {
                                if !forms.contains(&f) {
                                    forms.push(f);
                                }
                            }
                        }
                        Err(err @ KokekError::InvalidMorphemeSequence { .. }) => {
                            last_seq_err = Some(err);
                        }
                        Err(err) => last_err = Some(err),
                    }
                }
                if !forms.is_empty() {
                    Ok(forms)
                } else {
                    Err(last_seq_err
                        .or(last_err)
                        .unwrap_or_else(|| KokekError::UnknownRoot {
                            root: root.to_string(),
                            pos: Pos::Pronoun(PronounKind::Personal),
                        }))
                }
            }
        }
    }
}

py_tr_methods! {
    impl Analyzer {
        mode_aliases {
            cozumle_toplu => analyze_batch(kelimeler: Vec<String>) -> Vec<Vec<Analysis>>;
            metin => analyze_text(metin: &str) -> Vec<Vec<Token>>;
            metin_toplu => analyze_text_batch(metinler: Vec<String>) -> Vec<Vec<Vec<Token>>>;
            kok => root(kelime: &str) -> Option<String>;
            govde => stem(kelime: &str) -> Option<String>;
            arama_kokleri => search_roots(metin: &str) -> Vec<String>;
            arama_kokleri_toplu => search_roots_batch(metinler: Vec<String>) -> Vec<Vec<String>>;
            arama_govdeleri => search_stems(metin: &str) -> Vec<String>;
            arama_govdeleri_toplu => search_stems_batch(metinler: Vec<String>) -> Vec<Vec<String>>;
        }
        methods {
            #[new]
        #[pyo3(signature = (dictionary = None, *, mode = "strict", sozluk = None))]
        fn new(
            py: Python<'_>,
            dictionary: Option<&str>,
            mode: &str,
            sozluk: Option<&str>,
        ) -> PyResult<Self> {
            if dictionary.is_some() && sozluk.is_some() {
                return Err(PyValueError::new_err(
                    "'dictionary' and 'sozluk' cannot both be specified",
                ));
            }
            let parsed_mode = parse_mode(mode)?;
            let extra = dictionary.or(sozluk);
            let core = py.detach(|| -> Result<CoreAnalyzer, KokekError> {
                let mut builder = AnalyzerBuilder::new().mode(parsed_mode);
                if let Some(lines) = extra {
                    builder = builder.add_dictionary(lines)?;
                }
                builder.build()
            });
            Ok(Self(Arc::new(RwLock::new(core.map_err(to_py_err)?))))
        }

        #[getter]
        fn mode(&self) -> PyResult<&'static str> {
            Ok(mode_str(self.read_inner()?.mode()))
        }

        #[getter]
        fn root_count(&self) -> PyResult<usize> {
            Ok(self.read_inner()?.root_count())
        }

        #[getter]
        fn kok_sayisi(&self) -> PyResult<usize> {
            self.root_count()
        }

        fn add_dictionary(&self, py: Python<'_>, lines: &str) -> PyResult<usize> {
            py.detach(|| self.write_inner()?.add_dictionary(lines).map_err(to_py_err))
        }

        fn sozluk_ekle(&self, py: Python<'_>, satirlar: &str) -> PyResult<usize> {
            self.add_dictionary(py, satirlar)
        }

        fn reset_dictionary(&self, py: Python<'_>) -> PyResult<()> {
            py.detach(|| {
                self.write_inner()?.reset_dictionary();
                Ok(())
            })
        }

        fn sozluk_sifirla(&self, py: Python<'_>) -> PyResult<()> {
            self.reset_dictionary(py)
        }

        #[pyo3(signature = (word, *, mode = None))]
        fn analyze(&self, py: Python<'_>, word: &str, mode: Option<&str>) -> PyResult<Vec<Analysis>> {
            self.run_with_mode(py, mode, None, None, |a| {
                a.analyze(word)
                    .into_iter()
                    .map(|item| Analysis::from_core(item, word))
                    .collect()
            })
        }

        #[pyo3(signature = (kelime, *, mode = None))]
        fn cozumle(&self, py: Python<'_>, kelime: &str, mode: Option<&str>) -> PyResult<Vec<Analysis>> {
            self.analyze(py, kelime, mode)
        }

        fn analyze_ascii(&self, py: Python<'_>, word: &str) -> PyResult<Vec<Analysis>> {
            self.analyze(py, word, Some("flexible"))
        }

        fn cozumle_ascii(&self, py: Python<'_>, kelime: &str) -> PyResult<Vec<Analysis>> {
            self.analyze(py, kelime, Some("flexible"))
        }

        #[pyo3(signature = (words, flexible = None, *, mode = None, esnek = None))]
        fn analyze_batch(
            &self,
            py: Python<'_>,
            words: Vec<String>,
            flexible: Option<bool>,
            mode: Option<&str>,
            esnek: Option<bool>,
        ) -> PyResult<Vec<Vec<Analysis>>> {
            self.run_with_mode(py, mode, flexible, esnek, |a| {
                words
                    .iter()
                    .map(|w| {
                        a.analyze(w)
                            .into_iter()
                            .map(|item| Analysis::from_core(item, w))
                            .collect()
                    })
                    .collect()
            })
        }

        #[pyo3(signature = (text, flexible = None, *, mode = None, esnek = None))]
        fn analyze_text(
            &self,
            py: Python<'_>,
            text: &str,
            flexible: Option<bool>,
            mode: Option<&str>,
            esnek: Option<bool>,
        ) -> PyResult<Vec<Vec<Token>>> {
            self.run_with_mode(py, mode, flexible, esnek, |a| Self::analyze_text_inner(a, text))
        }

        #[pyo3(signature = (texts, flexible = None, *, mode = None, esnek = None))]
        fn analyze_text_batch(
            &self,
            py: Python<'_>,
            texts: Vec<String>,
            flexible: Option<bool>,
            mode: Option<&str>,
            esnek: Option<bool>,
        ) -> PyResult<Vec<Vec<Vec<Token>>>> {
            self.run_with_mode(py, mode, flexible, esnek, |a| {
                texts.iter().map(|t| Self::analyze_text_inner(a, t)).collect()
            })
        }

        #[pyo3(signature = (text, mwt = "copula-and-ki", *, mode = None))]
        fn to_conllu(
            &self,
            py: Python<'_>,
            text: &str,
            mwt: &str,
            mode: Option<&str>,
        ) -> PyResult<String> {
            let mwt_mode = parse_mwt(mwt)?;
            self.run_with_mode(py, mode, None, None, |a| a.format_conllu(text, mwt_mode))
        }

        #[pyo3(signature = (text, mwt = "copula-and-ki", *, mode = None))]
        fn to_conllu_sentences(
            &self,
            py: Python<'_>,
            text: &str,
            mwt: &str,
            mode: Option<&str>,
        ) -> PyResult<Vec<ConlluSentence>> {
            let mwt_mode = parse_mwt(mwt)?;
            self.run_with_mode(py, mode, None, None, |a| {
                a.to_conllu_sentences(text, mwt_mode)
                    .into_iter()
                    .map(ConlluSentence::from)
                    .collect()
            })
        }

        #[pyo3(signature = (word, flexible = None, *, mode = None, esnek = None))]
        fn root(
            &self,
            py: Python<'_>,
            word: &str,
            flexible: Option<bool>,
            mode: Option<&str>,
            esnek: Option<bool>,
        ) -> PyResult<Option<String>> {
            self.run_with_mode(py, mode, flexible, esnek, |a| Self::single_term(a, word, false))
        }

        #[pyo3(signature = (word, flexible = None, *, mode = None, esnek = None))]
        fn stem(
            &self,
            py: Python<'_>,
            word: &str,
            flexible: Option<bool>,
            mode: Option<&str>,
            esnek: Option<bool>,
        ) -> PyResult<Option<String>> {
            self.run_with_mode(py, mode, flexible, esnek, |a| Self::single_term(a, word, true))
        }

        #[pyo3(signature = (text, flexible = None, *, mode = None, esnek = None))]
        fn search_roots(
            &self,
            py: Python<'_>,
            text: &str,
            flexible: Option<bool>,
            mode: Option<&str>,
            esnek: Option<bool>,
        ) -> PyResult<Vec<String>> {
            self.run_with_mode(py, mode, flexible, esnek, |a| a.search_roots(text))
        }

        #[pyo3(signature = (texts, flexible = None, *, mode = None, esnek = None))]
        fn search_roots_batch(
            &self,
            py: Python<'_>,
            texts: Vec<String>,
            flexible: Option<bool>,
            mode: Option<&str>,
            esnek: Option<bool>,
        ) -> PyResult<Vec<Vec<String>>> {
            self.run_with_mode(py, mode, flexible, esnek, |a| {
                texts.iter().map(|t| a.search_roots(t)).collect()
            })
        }

        #[pyo3(signature = (text, flexible = None, *, mode = None, esnek = None))]
        fn search_stems(
            &self,
            py: Python<'_>,
            text: &str,
            flexible: Option<bool>,
            mode: Option<&str>,
            esnek: Option<bool>,
        ) -> PyResult<Vec<String>> {
            self.run_with_mode(py, mode, flexible, esnek, |a| a.search_stems(text))
        }

        #[pyo3(signature = (texts, flexible = None, *, mode = None, esnek = None))]
        fn search_stems_batch(
            &self,
            py: Python<'_>,
            texts: Vec<String>,
            flexible: Option<bool>,
            mode: Option<&str>,
            esnek: Option<bool>,
        ) -> PyResult<Vec<Vec<String>>> {
            self.run_with_mode(py, mode, flexible, esnek, |a| {
                texts.iter().map(|t| a.search_stems(t)).collect()
            })
        }

        fn generate(
            &self,
            py: Python<'_>,
            root: &str,
            pos: &str,
            morphemes: Vec<String>,
        ) -> PyResult<Vec<String>> {
            let pos_target = parse_pos(pos)?;
            let mut ids = Vec::with_capacity(morphemes.len());
            for raw in &morphemes {
                let id = MorphemeId::parse(raw)
                    .filter(|&m| m != MorphemeId::Zero)
                    .ok_or_else(|| PyValueError::new_err(format!("unknown morpheme ID: {raw:?}")))?;
                ids.push(id);
            }
            py.detach(|| {
                let ic = self.read_inner()?;
                Self::generate_inner(&ic, root, pos_target, &ids).map_err(to_py_err)
            })
        }

        #[pyo3(signature = (word, suffix, *, apostrophe = "auto", pos = None))]
        fn attach(
            &self,
            py: Python<'_>,
            word: &str,
            suffix: SuffixArg,
            apostrophe: &str,
            pos: Option<&str>,
        ) -> PyResult<String> {
            let mut spec = suffix
                .into_spec()?
                .with_apostrophe(parse_apostrophe(apostrophe)?);
            if let Some(raw_pos) = pos {
                spec = spec.with_pos(parse_pos(raw_pos)?.as_pos_hint());
            }
            py.detach(|| Ok(self.read_inner()?.attach(word, &spec)))
        }

        fn syllabify(&self, py: Python<'_>, word: &str) -> Vec<String> {
            syllabify(py, word)
        }

        fn split_compound(&self, py: Python<'_>, word: &str) -> PyResult<Option<Vec<String>>> {
            py.detach(|| Ok(self.read_inner()?.split_compound(word)))
        }

        fn restore_diacritics(&self, py: Python<'_>, text: &str) -> PyResult<String> {
            py.detach(|| Ok(self.read_inner()?.restore_diacritics(text)))
        }

        #[pyo3(signature = (word, max_results = 5))]
        fn suggest(
            &self,
            py: Python<'_>,
            word: &str,
            max_results: usize,
        ) -> PyResult<Vec<Suggestion>> {
            py.detach(|| {
                let ic = self.read_inner()?;
                Ok(ic
                    .suggest(word, max_results)
                    .into_iter()
                    .map(Suggestion::from)
                    .collect())
            })
        }

        #[pyo3(signature = (kelime, azami = 5))]
        fn oner(
            &self,
            py: Python<'_>,
            kelime: &str,
            azami: usize,
        ) -> PyResult<Vec<Suggestion>> {
            self.suggest(py, kelime, azami)
        }
        }
    }
}

/// Single non-identity edit applied to a Python character-indexed span of the input string.
#[pyclass(frozen, eq, from_py_object, module = "kokek")]
#[derive(Clone, PartialEq, Eq)]
struct SpanEdit {
    #[pyo3(get)]
    source_start: usize,
    #[pyo3(get)]
    source_end: usize,
    #[pyo3(get)]
    source: String,
    #[pyo3(get)]
    target: String,
    op: CoreSpanOp,
}

#[pymethods]
impl SpanEdit {
    #[new]
    fn new(
        source_start: usize,
        source_end: usize,
        source: String,
        target: String,
        op: &str,
    ) -> PyResult<Self> {
        Ok(Self {
            source_start,
            source_end,
            source,
            target,
            op: parse_span_op(op)?,
        })
    }

    #[getter]
    fn op(&self) -> &'static str {
        span_op_str(self.op)
    }

    fn __repr__(&self) -> String {
        format!(
            "SpanEdit({}..{}, {:?} -> {:?}, op={:?})",
            self.source_start,
            self.source_end,
            self.source,
            self.target,
            span_op_str(self.op)
        )
    }
}

/// Detailed normalization result pairing rewritten text with character-indexed non-identity edits.
#[pyclass(frozen, eq, module = "kokek")]
#[derive(Clone, PartialEq, Eq)]
struct NormalizedSentence {
    #[pyo3(get)]
    text: String,
    #[pyo3(get)]
    edits: Vec<SpanEdit>,
}

#[pymethods]
impl NormalizedSentence {
    #[new]
    fn new(text: String, edits: Vec<SpanEdit>) -> Self {
        Self { text, edits }
    }

    fn __str__(&self) -> &str {
        &self.text
    }

    fn __repr__(&self) -> String {
        format!(
            "NormalizedSentence(text={:?}, edits={})",
            self.text,
            self.edits.len()
        )
    }
}

/// Ranked spelling suggestion returned by `Normalizer.suggest` and `Normalizer.suggest_in_context`.
#[pyclass(frozen, eq, module = "kokek")]
#[derive(Clone, PartialEq)]
struct SpellSuggestion {
    #[pyo3(get)]
    word: String,
    #[pyo3(get)]
    distance: f32,
    #[pyo3(get)]
    score: f32,
}

py_tr_methods! {
    impl SpellSuggestion {
        getters {
            kelime: &str = |s| &s.word;
            mesafe: f32 = |s| s.distance;
            puan: f32 = |s| s.score;
        }
        methods {
            #[new]
            fn new(word: String, distance: f32, score: f32) -> Self {
                Self {
                    word,
                    distance,
                    score,
                }
            }

            fn __repr__(&self) -> String {
                format!(
                    "SpellSuggestion({:?}, distance={}, score={})",
                    self.word, self.distance, self.score
                )
            }
        }
    }
}

impl From<CoreSpellSuggestion> for SpellSuggestion {
    fn from(s: CoreSpellSuggestion) -> Self {
        Self {
            word: s.word,
            distance: s.distance,
            score: s.score,
        }
    }
}

fn detailed_to_py(input: &str, detailed: kokek_norm::NormalizedSentence) -> NormalizedSentence {
    let mut cursor = ByteCharCursor::new(input);
    let edits = detailed
        .edits
        .into_iter()
        .map(|e| SpanEdit {
            source_start: cursor.byte_to_char(e.source_start),
            source_end: cursor.byte_to_char(e.source_end),
            source: e.source,
            target: e.target,
            op: e.op,
        })
        .collect();
    NormalizedSentence {
        text: detailed.text,
        edits,
    }
}

/// Thread-safe Turkish contextual deasciifier, Semi-Markov sentence normalizer, and LM-ranked
/// spellchecker (releases the GIL during Rust computation).
#[pyclass(frozen, module = "kokek")]
struct Normalizer {
    analyzer: Arc<RwLock<CoreAnalyzer>>,
    model: Option<Arc<NormalizationModel>>,
}

impl Normalizer {
    fn read_analyzer(&self) -> PyResult<RwLockReadGuard<'_, CoreAnalyzer>> {
        self.analyzer
            .read()
            .map_err(|_| PyRuntimeError::new_err("kokek analyzer lock poisoned"))
    }

    fn with_core<T: Send>(
        &self,
        py: Python<'_>,
        f: impl FnOnce(&CoreNormalizer<'_>) -> T + Send,
    ) -> PyResult<T> {
        py.detach(|| {
            let guard = self.read_analyzer()?;
            let core = match &self.model {
                None => CoreNormalizer::new(&guard),
                Some(m) => CoreNormalizer::with_model(&guard, Arc::clone(m)),
            };
            Ok(f(&core))
        })
    }
}

#[pymethods]
impl Normalizer {
    #[new]
    #[pyo3(signature = (analyzer = None, model_path = None))]
    fn new(
        py: Python<'_>,
        analyzer: Option<PyRef<'_, Analyzer>>,
        model_path: Option<PathBuf>,
    ) -> PyResult<Self> {
        let shared_analyzer = analyzer.map(|a| Arc::clone(&a.0));
        py.detach(|| -> PyResult<Self> {
            let model = match model_path {
                Some(path) => Some(Arc::new(
                    NormalizationModel::from_file(&path).map_err(to_py_err)?,
                )),
                None => None,
            };
            let analyzer = match shared_analyzer {
                Some(a) => a,
                None => Arc::new(RwLock::new(CoreAnalyzer::new())),
            };
            Ok(Self { analyzer, model })
        })
    }

    #[pyo3(signature = (text, circumflex = "preserve", preserve_foreign = true, known_words_only = false))]
    fn deasciify(
        &self,
        py: Python<'_>,
        text: &str,
        circumflex: &str,
        preserve_foreign: bool,
        known_words_only: bool,
    ) -> PyResult<String> {
        let opts = build_deasciify_options(circumflex, preserve_foreign, known_words_only)?;
        self.with_core(py, |n| n.deasciify_with(text, opts))
    }

    #[pyo3(signature = (text, circumflex = "preserve", preserve_foreign = true, known_words_only = false))]
    fn turkcelestir(
        &self,
        py: Python<'_>,
        text: &str,
        circumflex: &str,
        preserve_foreign: bool,
        known_words_only: bool,
    ) -> PyResult<String> {
        self.deasciify(py, text, circumflex, preserve_foreign, known_words_only)
    }

    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        text,
        circumflex = "preserve",
        restore_casing = true,
        restore_apostrophe = true,
        split_and_merge = true,
        expand_informal = true,
        fix_typos = true,
        preserve_foreign = true
    ))]
    fn normalize(
        &self,
        py: Python<'_>,
        text: &str,
        circumflex: &str,
        restore_casing: bool,
        restore_apostrophe: bool,
        split_and_merge: bool,
        expand_informal: bool,
        fix_typos: bool,
        preserve_foreign: bool,
    ) -> PyResult<String> {
        let opts = build_normalize_options(
            circumflex,
            restore_casing,
            restore_apostrophe,
            split_and_merge,
            expand_informal,
            fix_typos,
            preserve_foreign,
        )?;
        self.with_core(py, |n| n.normalize_with(text, opts))
    }

    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        text,
        circumflex = "preserve",
        restore_casing = true,
        restore_apostrophe = true,
        split_and_merge = true,
        expand_informal = true,
        fix_typos = true,
        preserve_foreign = true
    ))]
    fn normallestir(
        &self,
        py: Python<'_>,
        text: &str,
        circumflex: &str,
        restore_casing: bool,
        restore_apostrophe: bool,
        split_and_merge: bool,
        expand_informal: bool,
        fix_typos: bool,
        preserve_foreign: bool,
    ) -> PyResult<String> {
        self.normalize(
            py,
            text,
            circumflex,
            restore_casing,
            restore_apostrophe,
            split_and_merge,
            expand_informal,
            fix_typos,
            preserve_foreign,
        )
    }

    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        text,
        circumflex = "preserve",
        restore_casing = true,
        restore_apostrophe = true,
        split_and_merge = true,
        expand_informal = true,
        fix_typos = true,
        preserve_foreign = true
    ))]
    fn normalize_detailed(
        &self,
        py: Python<'_>,
        text: &str,
        circumflex: &str,
        restore_casing: bool,
        restore_apostrophe: bool,
        split_and_merge: bool,
        expand_informal: bool,
        fix_typos: bool,
        preserve_foreign: bool,
    ) -> PyResult<NormalizedSentence> {
        let opts = build_normalize_options(
            circumflex,
            restore_casing,
            restore_apostrophe,
            split_and_merge,
            expand_informal,
            fix_typos,
            preserve_foreign,
        )?;
        self.with_core(py, |n| {
            detailed_to_py(text, n.normalize_detailed(text, opts))
        })
    }

    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        text,
        circumflex = "preserve",
        restore_casing = true,
        restore_apostrophe = true,
        split_and_merge = true,
        expand_informal = true,
        fix_typos = true,
        preserve_foreign = true
    ))]
    fn normallestir_detayli(
        &self,
        py: Python<'_>,
        text: &str,
        circumflex: &str,
        restore_casing: bool,
        restore_apostrophe: bool,
        split_and_merge: bool,
        expand_informal: bool,
        fix_typos: bool,
        preserve_foreign: bool,
    ) -> PyResult<NormalizedSentence> {
        self.normalize_detailed(
            py,
            text,
            circumflex,
            restore_casing,
            restore_apostrophe,
            split_and_merge,
            expand_informal,
            fix_typos,
            preserve_foreign,
        )
    }

    fn check_spelling(&self, py: Python<'_>, word: &str) -> PyResult<bool> {
        self.with_core(py, |n| n.check_spelling(word))
    }

    fn yazim_kontrol(&self, py: Python<'_>, word: &str) -> PyResult<bool> {
        self.check_spelling(py, word)
    }

    #[pyo3(signature = (word, max_results = 5))]
    fn suggest(
        &self,
        py: Python<'_>,
        word: &str,
        max_results: usize,
    ) -> PyResult<Vec<SpellSuggestion>> {
        self.with_core(py, |n| {
            n.suggest(word, max_results)
                .into_iter()
                .map(SpellSuggestion::from)
                .collect()
        })
    }

    #[pyo3(signature = (kelime, azami = 5))]
    fn oner(&self, py: Python<'_>, kelime: &str, azami: usize) -> PyResult<Vec<SpellSuggestion>> {
        self.suggest(py, kelime, azami)
    }

    #[pyo3(signature = (words, index, max_results = 5))]
    fn suggest_in_context(
        &self,
        py: Python<'_>,
        words: Vec<String>,
        index: usize,
        max_results: usize,
    ) -> PyResult<Vec<SpellSuggestion>> {
        self.with_core(py, |n| {
            let refs: Vec<&str> = words.iter().map(String::as_str).collect();
            n.suggest_in_context(&refs, index, max_results)
                .into_iter()
                .map(SpellSuggestion::from)
                .collect()
        })
    }

    #[pyo3(signature = (words, index, max_results = 5))]
    fn baglamli_oner(
        &self,
        py: Python<'_>,
        words: Vec<String>,
        index: usize,
        max_results: usize,
    ) -> PyResult<Vec<SpellSuggestion>> {
        self.suggest_in_context(py, words, index, max_results)
    }

    fn __repr__(&self) -> String {
        let model_kind = if self.model.is_some() {
            "custom"
        } else {
            "embedded"
        };
        format!("Normalizer(model={model_kind:?})")
    }
}

#[pyfunction]
#[pyo3(signature = (text, circumflex = "preserve", preserve_foreign = true, known_words_only = false))]
fn turkcelestir(
    py: Python<'_>,
    text: &str,
    circumflex: &str,
    preserve_foreign: bool,
    known_words_only: bool,
) -> PyResult<String> {
    let opts = build_deasciify_options(circumflex, preserve_foreign, known_words_only)?;
    Ok(py.detach(|| CoreNormalizer::new(default_module_analyzer()).deasciify_with(text, opts)))
}

#[allow(clippy::too_many_arguments)]
#[pyfunction]
#[pyo3(signature = (
    text,
    circumflex = "preserve",
    restore_casing = true,
    restore_apostrophe = true,
    split_and_merge = true,
    expand_informal = true,
    fix_typos = true,
    preserve_foreign = true
))]
fn normallestir(
    py: Python<'_>,
    text: &str,
    circumflex: &str,
    restore_casing: bool,
    restore_apostrophe: bool,
    split_and_merge: bool,
    expand_informal: bool,
    fix_typos: bool,
    preserve_foreign: bool,
) -> PyResult<String> {
    let opts = build_normalize_options(
        circumflex,
        restore_casing,
        restore_apostrophe,
        split_and_merge,
        expand_informal,
        fix_typos,
        preserve_foreign,
    )?;
    Ok(py.detach(|| CoreNormalizer::new(default_module_analyzer()).normalize_with(text, opts)))
}

#[pyfunction]
fn yazim_kontrol(py: Python<'_>, word: &str) -> bool {
    py.detach(|| CoreNormalizer::new(default_module_analyzer()).check_spelling(word))
}

#[pyfunction]
#[pyo3(signature = (words, index, max_results = 5))]
fn baglamli_oner(
    py: Python<'_>,
    words: Vec<String>,
    index: usize,
    max_results: usize,
) -> Vec<SpellSuggestion> {
    py.detach(|| {
        let refs: Vec<&str> = words.iter().map(String::as_str).collect();
        CoreNormalizer::new(default_module_analyzer())
            .suggest_in_context(&refs, index, max_results)
            .into_iter()
            .map(SpellSuggestion::from)
            .collect()
    })
}

#[pymodule]
fn kokek(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Analyzer>()?;
    m.add_class::<Analysis>()?;
    m.add_class::<ConlluSentence>()?;
    m.add_class::<ConlluToken>()?;
    m.add_class::<ConlluMwtSpan>()?;
    m.add_class::<Token>()?;
    m.add_class::<Span>()?;
    m.add_class::<Suggestion>()?;
    m.add_class::<Normalizer>()?;
    m.add_class::<NormalizedSentence>()?;
    m.add_class::<SpanEdit>()?;
    m.add_class::<SpellSuggestion>()?;
    m.add("Cozumleyici", m.getattr("Analyzer")?)?;
    m.add("Analiz", m.getattr("Analysis")?)?;
    m.add("Kelime", m.getattr("Token")?)?;
    m.add("Parca", m.getattr("Span")?)?;
    m.add("Oneri", m.getattr("Suggestion")?)?;
    m.add("Normallestirici", m.getattr("Normalizer")?)?;
    m.add_function(wrap_pyfunction!(tokenize, m)?)?;
    m.add_function(wrap_pyfunction!(parcalar, m)?)?;
    m.add_function(wrap_pyfunction!(sentences, m)?)?;
    m.add_function(wrap_pyfunction!(cumleler, m)?)?;
    m.add_function(wrap_pyfunction!(fallback_root, m)?)?;
    m.add_function(wrap_pyfunction!(yedek_arama_koku, m)?)?;
    m.add_function(wrap_pyfunction!(syllabify, m)?)?;
    m.add_function(wrap_pyfunction!(syllabify_strict, m)?)?;
    m.add_function(wrap_pyfunction!(turkcelestir, m)?)?;
    m.add_function(wrap_pyfunction!(normallestir, m)?)?;
    m.add_function(wrap_pyfunction!(yazim_kontrol, m)?)?;
    m.add_function(wrap_pyfunction!(baglamli_oner, m)?)?;
    Ok(())
}
