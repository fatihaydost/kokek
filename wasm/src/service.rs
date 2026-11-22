//! Pure safe Rust service layer for `kokek-wasm` (`0 unsafe`, `0 .unwrap()`/`.expect()`).
//!
//! Owns the global `Analyzer` singleton behind a poison-safe mutex lock helper and implements
//! every morphological operation exposed through `abi.rs`.

use std::sync::{Mutex, MutexGuard, OnceLock};

use kokek::{
    AnalysisMode, Analyzer, ApostrophePolicy, KokekError, MorphemeId, Pos, PronounKind, SpanKind,
    SuffixSpec, syllabify as core_syllabify, syllabify_strict as core_syllabify_strict, tokenize,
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

/// Strictly parses and layers Zemberek `.dict` lines onto the overlay lexicon.
pub(crate) fn add_dictionary(lines: &str) -> Result<usize, String> {
    lock_unpoisoned(analyzer())
        .add_dictionary(lines)
        .map_err(|err| err.to_string())
}

/// O(1) clears all custom overlay entries and returns the base root count.
pub(crate) fn reset_dictionary() -> usize {
    let mut a = lock_unpoisoned(analyzer());
    a.reset_dictionary();
    a.root_count()
}

/// Analyzes a single word in strict mode and returns a JSON array of candidates.
pub(crate) fn analyze(word: &str) -> String {
    let a = lock_unpoisoned(analyzer());
    json::analyses_json(&a.analyze(word))
}

/// Analyzes a single ASCII/diacritic-folded word and returns a JSON array of candidates.
pub(crate) fn analyze_ascii(word: &str) -> String {
    let a = lock_unpoisoned(analyzer());
    json::analyses_json(&a.analyze_with_mode(word, AnalysisMode::Flexible))
}

/// Segments and disambiguates raw text into JSON `{ "sentences": [...] }`.
pub(crate) fn analyze_text(text: &str, flexible: bool) -> String {
    let a = lock_unpoisoned(analyzer());
    json::text_analysis_json(&a, text, flexible)
}

/// Extracts the single-term search root or derivation-preserving stem for the first word/number
/// token in `input` (empty string when none exists).
pub(crate) fn single_term(input: &str, flexible: bool, stem_mode: bool) -> String {
    let Some(span) = tokenize(input)
        .into_iter()
        .find(|p| matches!(p.kind, SpanKind::Word | SpanKind::Number))
    else {
        return String::new();
    };
    let a = lock_unpoisoned(analyzer());
    if flexible {
        let flex = a.with_mode(AnalysisMode::Flexible);
        if stem_mode {
            flex.stem(span.text)
        } else {
            flex.root(span.text)
        }
    } else if stem_mode {
        a.stem(span.text)
    } else {
        a.root(span.text)
    }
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
        other => Err(format!(
            "invalid apostrophe policy {other:?}: expected \"auto\", \"always\", or \"never\""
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

    let parsed_pos = parse_pos(pos_raw).ok_or_else(|| format!("unknown POS tag {pos_raw:?}"))?;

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
                .ok_or_else(|| format!("unknown morpheme ID {tok:?}"))?;
            morphemes.push(id);
        }
    }

    let a = lock_unpoisoned(analyzer());
    let forms = match parsed_pos {
        ParsedPos::Exact(pos) => a
            .generate(root, pos, &morphemes)
            .map_err(|err| err.to_string())?,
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
                return Err(err.to_string());
            } else if let Some(err) = last_unknown_err {
                return Err(err.to_string());
            } else {
                return Err(format!("unknown pronoun root {root:?}"));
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

    let mut spec = SuffixSpec::parse(suffix_raw).map_err(|err| err.to_string())?;
    spec = spec.with_apostrophe(parse_apostrophe_policy(apostrophe_raw)?);

    let pos_trimmed = pos_raw.trim();
    if !pos_trimmed.is_empty() {
        let pos = match parse_pos(pos_trimmed) {
            Some(ParsedPos::Exact(p)) => p,
            Some(ParsedPos::AnyPronoun) => Pos::Pronoun(PronounKind::Personal),
            None => return Err(format!("unknown POS hint {pos_trimmed:?}")),
        };
        spec = spec.with_pos(pos);
    }

    Ok(lock_unpoisoned(analyzer()).attach(word, &spec))
}
