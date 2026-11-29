//! Pure safe Rust service layer for `kokek-wasm` (`0 unsafe`, `0 .unwrap()`/`.expect()`).
//!
//! Owns the global `Analyzer` singleton behind a poison-safe mutex lock helper and implements
//! every morphological operation exposed through `abi.rs`.

use std::sync::{Mutex, MutexGuard, OnceLock};

use kokek::{
    AnalysisMode, Analyzer, ApostrophePolicy, KokekError, MorphemeId, MwtSplitMode, OflazerDialect,
    OutputFormat, Pos, PronounKind, SpanKind, SuffixSpec, syllabify as core_syllabify,
    syllabify_strict as core_syllabify_strict, tokenize,
};

use crate::json;

static ANALYZER: OnceLock<Mutex<Analyzer>> = OnceLock::new();

/// Locks `mutex` without ever panicking on lock poisoning.
#[inline]
pub(crate) fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn analyzer() -> &'static Mutex<Analyzer> {
    ANALYZER.get_or_init(|| Mutex::new(Analyzer::new()))
}

/// Warms up the analyzer and returns the loaded root count.
pub(crate) fn init() -> usize {
    let a = lock_unpoisoned(analyzer());
    let _ = a.disambiguate(&["ev", "evde"]);
    a.root_count()
}

/// Returns the total number of roots (base `KKL1` + overlay).
pub(crate) fn root_count() -> usize {
    lock_unpoisoned(analyzer()).root_count()
}

/// Formats a [`KokekError`] without pulling `core::fmt` / `std::io::Error` formatting machinery
/// into the WASM binary.
#[inline(never)]
fn format_kokek_error(err: &KokekError) -> String {
    let mut out = String::with_capacity(64);
    match err {
        KokekError::InvalidDictionaryLine { line, detail } => {
            out.push_str("invalid dictionary line ");
            json::push_usize(&mut out, *line);
            out.push_str(": ");
            out.push_str(detail);
        }
        KokekError::UnknownRoot { root, pos } => {
            out.push_str("unknown root \"");
            out.push_str(root);
            out.push_str("\" with POS ");
            out.push_str(pos.as_str());
        }
        KokekError::InvalidMorphemeSequence { state, morpheme } => {
            out.push_str("invalid morpheme sequence at state \"");
            out.push_str(state);
            out.push_str("\": morpheme \"");
            out.push_str(morpheme);
            out.push_str("\" not accepted");
        }
        KokekError::InputTooLong { bytes, max_bytes } => {
            out.push_str("input length ");
            json::push_usize(&mut out, *bytes);
            out.push_str(" bytes exceeds maximum allowed ");
            json::push_usize(&mut out, *max_bytes);
            out.push_str(" bytes");
        }
        _ => out.push_str("kokek engine error"),
    }
    out
}

#[inline(never)]
fn err_msg(prefix: &str, value: &str, suffix: &str) -> String {
    let mut out = String::with_capacity(prefix.len() + value.len() + suffix.len() + 2);
    out.push_str(prefix);
    out.push('"');
    out.push_str(value);
    out.push('"');
    out.push_str(suffix);
    out
}

/// Strictly parses and layers Zemberek `.dict` lines onto the overlay lexicon.
pub(crate) fn add_dictionary(lines: &str) -> Result<usize, String> {
    lock_unpoisoned(analyzer())
        .add_dictionary(lines)
        .map_err(|err| format_kokek_error(&err))
}

/// O(1) clears all custom overlay entries and returns the base root count.
pub(crate) fn reset_dictionary() -> usize {
    let mut a = lock_unpoisoned(analyzer());
    a.reset_dictionary();
    a.root_count()
}

/// Analyzes a single word under the given [`AnalysisMode`] and returns a JSON candidate array.
pub(crate) fn analyze_with_mode(word: &str, mode: AnalysisMode) -> String {
    let a = lock_unpoisoned(analyzer());
    json::analyses_json(&a.analyze_with_mode(word, mode))
}

/// Analyzes a single word in strict mode and returns a JSON array of candidates.
pub(crate) fn analyze(word: &str) -> String {
    analyze_with_mode(word, AnalysisMode::Strict)
}

/// Analyzes a single ASCII/diacritic-folded word and returns a JSON array of candidates.
pub(crate) fn analyze_ascii(word: &str) -> String {
    analyze_with_mode(word, AnalysisMode::Flexible)
}

/// Analyzes a single colloquial/informal word and returns a JSON array of candidates.
pub(crate) fn analyze_informal(word: &str) -> String {
    analyze_with_mode(word, AnalysisMode::Informal)
}

/// Segments and disambiguates raw text under `mode` into JSON `{ "sentences": [...] }`.
pub(crate) fn analyze_text(text: &str, mode: AnalysisMode) -> String {
    let a = lock_unpoisoned(analyzer());
    json::text_analysis_json(&a, text, mode)
}

/// Extracts the single-term search root or derivation-preserving stem for the first word/number
/// token in `input` under `mode` (empty string when none exists).
pub(crate) fn single_term(input: &str, mode: AnalysisMode, stem_mode: bool) -> String {
    let Some(span) = tokenize(input)
        .into_iter()
        .find(|p| matches!(p.kind, SpanKind::Word | SpanKind::Number))
    else {
        return String::new();
    };
    let a = lock_unpoisoned(analyzer());
    let mode_analyzer = (mode != a.mode()).then(|| a.with_mode(mode));
    let active = mode_analyzer.as_ref().unwrap_or(&a);
    if stem_mode {
        active.stem(span.text)
    } else {
        active.root(span.text)
    }
}

/// Parses NUL-delimited `<word>[\0<max_results>]` and returns ranked spelling suggestions as JSON.
pub(crate) fn suggest(payload: &str) -> Result<String, String> {
    let mut parts = payload.split('\0');
    let word = parts.next().unwrap_or("");
    let max_results = match parts.next() {
        None => 5usize,
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                5usize
            } else {
                trimmed.parse::<usize>().map_err(|_| {
                    err_msg(
                        "invalid max_results ",
                        raw,
                        ": expected a non-negative integer",
                    )
                })?
            }
        }
    };
    if parts.next().is_some() {
        return Err("suggest payload must be \"<word>[\\0<max_results>]\"".to_string());
    }
    let suggestions = lock_unpoisoned(analyzer()).suggest(word, max_results);
    Ok(json::suggestions_json(&suggestions))
}

/// Restores missing Turkish diacritics across `text` while preserving casing and punctuation.
pub(crate) fn restore_diacritics(text: &str) -> String {
    lock_unpoisoned(analyzer()).restore_diacritics(text)
}

/// Splits `word` into Turkish syllables (lenient right-to-left) as a JSON string array.
pub(crate) fn syllabify(word: &str) -> String {
    let parts = core_syllabify(word);
    json::str_slice_json(&parts)
}

/// Splits `word` into strict Zemberek-compatible Turkish syllables (`null` if invalid).
pub(crate) fn syllabify_strict(word: &str) -> String {
    let parts = core_syllabify_strict(word);
    json::optional_str_slice_json(parts.as_deref())
}

/// Splits a Turkish compound word into constituent roots (`null` for non-compounds).
pub(crate) fn split_compound(word: &str) -> String {
    let parts = lock_unpoisoned(analyzer()).split_compound(word);
    json::optional_strings_json(parts.as_deref())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParsedPos {
    Exact(Pos),
    AnyPronoun,
}

fn parse_pos(raw: &str) -> Option<ParsedPos> {
    let s = raw.trim();
    match s {
        "Noun" | "Isim" | "noun" => Some(ParsedPos::Exact(Pos::Noun)),
        "ProperNoun" | "OzelIsim" | "Ozel" | "Prop" | "proper_noun" => {
            Some(ParsedPos::Exact(Pos::ProperNoun))
        }
        "Abbreviation" | "Kisaltma" | "Kisa" | "Abbr" | "abbreviation" => {
            Some(ParsedPos::Exact(Pos::Abbreviation))
        }
        "Pronoun" | "Zamir" | "Pron" | "pronoun" => Some(ParsedPos::AnyPronoun),
        "PersonalPronoun" | "Pronoun(Personal)" | "Zamir(Kisi)" => {
            Some(ParsedPos::Exact(Pos::Pronoun(PronounKind::Personal)))
        }
        "DemonstrativePronoun" | "Pronoun(Demonstrative)" | "Zamir(Isaret)" => {
            Some(ParsedPos::Exact(Pos::Pronoun(PronounKind::Demonstrative)))
        }
        "QuantifierPronoun" | "Pronoun(Quantifier)" | "Zamir(Miktar)" => {
            Some(ParsedPos::Exact(Pos::Pronoun(PronounKind::Quantifier)))
        }
        "QuestionPronoun" | "Pronoun(Question)" | "Zamir(Soru)" => {
            Some(ParsedPos::Exact(Pos::Pronoun(PronounKind::Question)))
        }
        "ReflexivePronoun" | "Pronoun(Reflexive)" | "Zamir(Donus)" => {
            Some(ParsedPos::Exact(Pos::Pronoun(PronounKind::Reflexive)))
        }
        "OtherPronoun" | "Pronoun(Other)" | "Zamir(Diger)" => {
            Some(ParsedPos::Exact(Pos::Pronoun(PronounKind::Other)))
        }
        "Verb" | "Fiil" | "verb" => Some(ParsedPos::Exact(Pos::Verb)),
        "Adjective" | "Sifat" | "Adj" | "adjective" => Some(ParsedPos::Exact(Pos::Adjective)),
        "Numeral" | "Sayi" | "Num" | "numeral" => Some(ParsedPos::Exact(Pos::Numeral)),
        "Adverb" | "Zarf" | "Adv" | "adverb" => Some(ParsedPos::Exact(Pos::Adverb)),
        "Postposition" | "Edat" | "Postp" | "postposition" => {
            Some(ParsedPos::Exact(Pos::Postposition))
        }
        "Question" | "Soru" | "Ques" | "question" => Some(ParsedPos::Exact(Pos::Question)),
        "Conjunction" | "Baglac" | "Conj" | "conjunction" => {
            Some(ParsedPos::Exact(Pos::Conjunction))
        }
        "Interjection" | "Unlem" | "Interj" | "interjection" => {
            Some(ParsedPos::Exact(Pos::Interjection))
        }
        "Determiner" | "Belirleyici" | "Bel" | "Det" | "determiner" => {
            Some(ParsedPos::Exact(Pos::Determiner))
        }
        "Duplicator" | "Ikileme" | "Ik" | "Dup" | "duplicator" => {
            Some(ParsedPos::Exact(Pos::Duplicator))
        }
        _ => None,
    }
}

fn parse_apostrophe_policy(raw: &str) -> Result<ApostrophePolicy, String> {
    match raw.trim() {
        "" | "auto" | "Auto" | "otomatik" => Ok(ApostrophePolicy::Auto),
        "always" | "Always" | "her_zaman" => Ok(ApostrophePolicy::Always),
        "never" | "Never" | "asla" => Ok(ApostrophePolicy::Never),
        other => Err(err_msg(
            "invalid apostrophe policy ",
            other,
            ": expected \"auto\", \"always\", or \"never\"",
        )),
    }
}

/// Forward morphological generation from NUL-delimited payload `<root>\0<pos>\0<morphemes>`.
///
/// `<morphemes>` may be empty or separated by `,` or `+` (canonical `MorphemeId` tags).
pub(crate) fn generate(payload: &str) -> Result<String, String> {
    let mut parts = payload.splitn(3, '\0');
    let root = parts.next().unwrap_or("");
    let pos_raw = parts
        .next()
        .ok_or_else(|| "generate payload must be \"<root>\\0<pos>\\0<morphemes>\"".to_string())?;
    let morphs_raw = parts.next().unwrap_or("");

    let parsed_pos = parse_pos(pos_raw).ok_or_else(|| err_msg("unknown POS tag ", pos_raw, ""))?;

    let mut morphemes = Vec::new();
    let trimmed = morphs_raw.trim();
    if !trimmed.is_empty() {
        for raw_tok in trimmed.split([',', '+']) {
            let tok = raw_tok.trim();
            if tok.is_empty() {
                continue;
            }
            let id = MorphemeId::parse(tok)
                .filter(|&id| id != MorphemeId::Zero)
                .ok_or_else(|| err_msg("unknown morpheme ID ", tok, ""))?;
            morphemes.push(id);
        }
    }

    let a = lock_unpoisoned(analyzer());
    let forms = match parsed_pos {
        ParsedPos::Exact(pos) => a
            .generate(root, pos, &morphemes)
            .map_err(|err| format_kokek_error(&err))?,
        ParsedPos::AnyPronoun => {
            const KINDS: [PronounKind; 6] = [
                PronounKind::Personal,
                PronounKind::Demonstrative,
                PronounKind::Quantifier,
                PronounKind::Question,
                PronounKind::Reflexive,
                PronounKind::Other,
            ];
            let mut combined = Vec::new();
            let mut last_seq_err: Option<KokekError> = None;
            let mut last_unknown_err: Option<KokekError> = None;
            for kind in KINDS {
                match a.generate(root, Pos::Pronoun(kind), &morphemes) {
                    Ok(list) => {
                        for form in list {
                            if !combined.contains(&form) {
                                combined.push(form);
                            }
                        }
                    }
                    Err(err @ KokekError::InvalidMorphemeSequence { .. }) => {
                        last_seq_err = Some(err);
                    }
                    Err(err) => {
                        last_unknown_err = Some(err);
                    }
                }
            }
            if !combined.is_empty() {
                combined
            } else if let Some(err) = last_seq_err {
                return Err(format_kokek_error(&err));
            } else if let Some(err) = last_unknown_err {
                return Err(format_kokek_error(&err));
            } else {
                return Err(err_msg("unknown pronoun root ", root, ""));
            }
        }
    };

    Ok(json::strings_json(&forms))
}

/// Smart dynamic suffixing from NUL-delimited payload
/// `<word>\0<suffix_spec>[\0<apostrophe>[\0<pos_hint>]]`.
pub(crate) fn attach(payload: &str) -> Result<String, String> {
    let mut parts = payload.splitn(4, '\0');
    let word = parts.next().unwrap_or("");
    let suffix_raw = parts.next().ok_or_else(|| {
        "attach payload must be \"<word>\\0<suffix>[\\0<apostrophe>[\\0<pos>]]\"".to_string()
    })?;
    let apostrophe_raw = parts.next().unwrap_or("");
    let pos_raw = parts.next().unwrap_or("");

    let mut spec = SuffixSpec::parse(suffix_raw).map_err(|err| format_kokek_error(&err))?;
    spec = spec.with_apostrophe(parse_apostrophe_policy(apostrophe_raw)?);

    let pos_trimmed = pos_raw.trim();
    if !pos_trimmed.is_empty() {
        let pos = match parse_pos(pos_trimmed) {
            Some(ParsedPos::Exact(p)) => p,
            Some(ParsedPos::AnyPronoun) => Pos::Pronoun(PronounKind::Personal),
            None => return Err(err_msg("unknown POS hint ", pos_trimmed, "")),
        };
        spec = spec.with_pos(pos);
    }

    Ok(lock_unpoisoned(analyzer()).attach(word, &spec))
}

fn parse_morph_style(raw: &str) -> Result<OutputFormat, String> {
    match raw.trim() {
        "zemberek" => Ok(OutputFormat::ZemberekDefault),
        "oflazer" => Ok(OutputFormat::Oflazer(OflazerDialect::MetuSabanci)),
        "oflazer94" => Ok(OutputFormat::Oflazer(OflazerDialect::Oflazer94)),
        "oflazer-sak" => Ok(OutputFormat::Oflazer(OflazerDialect::Sak2008)),
        "oflazer-starlang" => Ok(OutputFormat::Oflazer(OflazerDialect::StarlangUpper)),
        "apertium" => Ok(OutputFormat::Apertium),
        "unimorph" => Ok(OutputFormat::UniMorph),
        "leipzig" => Ok(OutputFormat::Leipzig),
        other => Err(err_msg(
            "unknown morph style ",
            other,
            ": expected \"zemberek\", \"oflazer\", \"oflazer94\", \"oflazer-sak\", \"oflazer-starlang\", \"apertium\", \"unimorph\", or \"leipzig\"",
        )),
    }
}

fn parse_mwt_mode(raw: &str) -> Result<MwtSplitMode, String> {
    match raw.trim() {
        "copula-and-ki" => Ok(MwtSplitMode::CopulaAndKi),
        "copula-only" => Ok(MwtSplitMode::CopulaOnly),
        "none" => Ok(MwtSplitMode::None),
        other => Err(err_msg(
            "unknown MWT split mode ",
            other,
            ": expected \"copula-and-ki\", \"copula-only\", or \"none\"",
        )),
    }
}

fn parse_analysis_mode(raw: &str) -> Result<AnalysisMode, String> {
    match raw.trim() {
        "strict" => Ok(AnalysisMode::Strict),
        "flexible" => Ok(AnalysisMode::Flexible),
        "informal" => Ok(AnalysisMode::Informal),
        other => Err(err_msg(
            "unknown analysis mode ",
            other,
            ": expected \"strict\", \"flexible\", or \"informal\"",
        )),
    }
}

/// Formats all analyses of a single word from NUL-delimited `<word>[\0<style>[\0<mode>]]`
/// as a JSON string array.
pub(crate) fn format_analysis(payload: &str) -> Result<String, String> {
    let mut parts = payload.split('\0');
    let word = parts.next().unwrap_or("");
    let format = match parts.next() {
        None => OutputFormat::ZemberekDefault,
        Some(raw) => parse_morph_style(raw)?,
    };
    let mode = match parts.next() {
        None => AnalysisMode::Strict,
        Some(raw) => parse_analysis_mode(raw)?,
    };
    if parts.next().is_some() {
        return Err(
            "format_analysis payload must be \"<word>[\\0<style>[\\0<mode>]]\"".to_string(),
        );
    }
    if word.is_empty() {
        return Ok("[]".to_string());
    }
    let analyses = lock_unpoisoned(analyzer()).analyze_with_mode(word, mode);
    let formatted: Vec<String> = analyses
        .iter()
        .map(|analysis| analysis.format_as(word, format))
        .collect();
    Ok(json::strings_json(&formatted))
}

/// Projects raw UTF-8 text to Universal Dependencies v2 CoNLL-U from NUL-delimited
/// `<text>[\0<mwt>[\0<mode>]]`.
pub(crate) fn to_conllu(payload: &str) -> Result<String, String> {
    let mut parts = payload.split('\0');
    let text = parts.next().unwrap_or("");
    let mwt = match parts.next() {
        None => MwtSplitMode::CopulaAndKi,
        Some(raw) => parse_mwt_mode(raw)?,
    };
    let mode = match parts.next() {
        None => AnalysisMode::Strict,
        Some(raw) => parse_analysis_mode(raw)?,
    };
    if parts.next().is_some() {
        return Err("to_conllu payload must be \"<text>[\\0<mwt>[\\0<mode>]]\"".to_string());
    }
    if text.is_empty() {
        return Ok(String::new());
    }
    let a = lock_unpoisoned(analyzer());
    let mode_analyzer = (mode != a.mode()).then(|| a.with_mode(mode));
    let active = mode_analyzer.as_ref().unwrap_or(&a);
    Ok(active.format_conllu(text, mwt))
}
