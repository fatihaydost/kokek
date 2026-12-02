//! Zero-dependency manual CLI argument parser and help text for `kokek`.

use std::path::PathBuf;

use kokek_core::{
    AnalysisMode, ApostrophePolicy, MwtSplitMode, OflazerDialect, OutputFormat as MorphFormat, Pos,
    PronounKind,
};

use crate::CliError;

const MAIN_HINT: &str = "Try 'kokek --help' for more information.";
const ANALYZE_HINT: &str = "Try 'kokek analyze --help' for usage.";
const STEM_HINT: &str = "Try 'kokek stem --help' for usage.";
const ROOT_HINT: &str = "Try 'kokek root --help' for usage.";
const GENERATE_HINT: &str = "Try 'kokek generate --help' for usage.";
const ATTACH_HINT: &str = "Try 'kokek attach --help' for usage.";
const RESTORE_HINT: &str = "Try 'kokek restore --help' for usage.";
const SUGGEST_HINT: &str = "Try 'kokek suggest --help' for usage.";
const DEASCIIFY_HINT: &str = "Try 'kokek deasciify --help' for usage.";
const NORMALIZE_HINT: &str = "Try 'kokek normalize --help' for usage.";
const SPELL_HINT: &str = "Try 'kokek spell --help' for usage.";
const INSPECT_HINT: &str = "Try 'kokek inspect --help' for usage.";

/// CLI-level circumflex policy option (`preserve` | `restore` | `strip`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CircumflexArg {
    Preserve,
    Restore,
    Strip,
}

#[cfg(feature = "norm")]
impl CircumflexArg {
    pub(crate) fn into_policy(self) -> kokek_norm::CircumflexPolicy {
        match self {
            Self::Preserve => kokek_norm::CircumflexPolicy::Preserve,
            Self::Restore => kokek_norm::CircumflexPolicy::Restore,
            Self::Strip => kokek_norm::CircumflexPolicy::Strip,
        }
    }
}

/// Supported CLI output encodings for non-`analyze` subcommands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutputFormat {
    Text,
    Tsv,
    Json,
}

/// Supported CLI output framings for `kokek analyze`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnalyzeFormat {
    Text,
    Tsv,
    Json,
    Conllu,
}

/// Parsed part-of-speech specification supporting both exact [`Pos`] and generic `"Pronoun"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParsedPos {
    Exact(Pos),
    AnyPronoun,
}

/// Parsed CLI command ready for execution.
#[derive(Debug)]
pub(crate) enum Command {
    Help(Option<HelpTopic>),
    Version,
    Analyze {
        mode: AnalysisMode,
        format: AnalyzeFormat,
        style: Option<MorphFormat>,
        mwt: MwtSplitMode,
        dicts: Vec<PathBuf>,
        word_mode: bool,
        text: Vec<String>,
    },
    Stem {
        mode: AnalysisMode,
        format: OutputFormat,
        dicts: Vec<PathBuf>,
        text: Vec<String>,
    },
    Root {
        mode: AnalysisMode,
        format: OutputFormat,
        dicts: Vec<PathBuf>,
        text: Vec<String>,
    },
    Generate {
        root: String,
        pos: ParsedPos,
        morphemes: Vec<String>,
        format: OutputFormat,
        dicts: Vec<PathBuf>,
    },
    Attach {
        word: String,
        suffix: String,
        apostrophe: ApostrophePolicy,
        pos: Option<Pos>,
        format: OutputFormat,
        dicts: Vec<PathBuf>,
    },
    Restore {
        mode: AnalysisMode,
        format: OutputFormat,
        dicts: Vec<PathBuf>,
        text: Vec<String>,
    },
    Suggest {
        max: usize,
        format: OutputFormat,
        dicts: Vec<PathBuf>,
        words: Vec<String>,
    },
    Deasciify {
        circumflex: CircumflexArg,
        known_only: bool,
        model: Option<PathBuf>,
        format: OutputFormat,
        dicts: Vec<PathBuf>,
        text: Vec<String>,
    },
    Normalize {
        circumflex: CircumflexArg,
        restore_casing: bool,
        restore_apostrophe: bool,
        split_and_merge: bool,
        expand_informal: bool,
        fix_typos: bool,
        model: Option<PathBuf>,
        format: OutputFormat,
        dicts: Vec<PathBuf>,
        text: Vec<String>,
    },
    Spell {
        context: bool,
        max: usize,
        model: Option<PathBuf>,
        format: OutputFormat,
        dicts: Vec<PathBuf>,
        text: Vec<String>,
    },
    Inspect {
        path: PathBuf,
        format: OutputFormat,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HelpTopic {
    Analyze,
    Stem,
    Root,
    Generate,
    Attach,
    Restore,
    Suggest,
    Deasciify,
    Normalize,
    Spell,
    Inspect,
}

pub(crate) fn version_string() -> &'static str {
    concat!("kokek ", env!("CARGO_PKG_VERSION"))
}

pub(crate) fn help_text(topic: Option<HelpTopic>) -> &'static str {
    match topic {
        None => "\
kokek: zero-dependency Turkish morphological analyzer CLI

USAGE:
  kokek <SUBCOMMAND> [OPTIONS] [ARGS...]
  kokek --help | --version

SUBCOMMANDS:
  analyze    Disambiguate text into morphological analyses (--word for all parses)
  stem       Extract derivation-preserving search stems
  root       Extract deep dictionary search roots
  generate   Generate surface forms from root, POS, and morpheme tags
  attach     Attach Turkish suffixes with smart phonology and apostrophe rules
  restore    Restore missing Turkish diacritics in text (kokek-core)
  suggest    Suggest spelling corrections for Turkish words (kokek-core)
  deasciify  Contextual Turkish deasciifier (kokek-norm, --features norm)
  normalize  Full Semi-Markov Turkish sentence normalizer (kokek-norm, --features norm)
  spell      LM + context-ranked Turkish spellchecker (falls back to kokek-core)
  inspect    Verify and summarize KKL1/KKL2, KKM1, or KKN1 binary artifacts
  help       Show help for kokek or a specific subcommand

GLOBAL OPTIONS:
  -h, --help      Print help information
  -V, --version   Print version information

COMMON OPTIONS (where applicable):
  --mode <strict|flexible|informal>   Analysis orthographic mode (default: strict)
  --format <text|tsv|json|conllu>     Output format (default: text; NDJSON on stdin)
  --dict <path>                       Load custom Zemberek .dict layer (repeatable)

EXIT CODES:
  0  Success (including clean exit on BrokenPipe)
  1  Runtime, I/O, corrupt binary, dictionary, or morphological error
  2  Invalid CLI arguments or missing parameters

Run 'kokek <SUBCOMMAND> --help' for subcommand details.",

        Some(HelpTopic::Analyze) => "\
USAGE:
  kokek analyze [--mode strict|flexible|informal] [--format text|tsv|json|conllu] [--style <STYLE>] [--mwt copula-and-ki|copula-only|none] [--dict <path>] [--word] [TEXT...]

DESCRIPTION:
  Segments text into sentences and tokens and disambiguates morphological analyses.
  With --word, lists all valid morphological candidate parses per input word.
  With --format conllu, emits 10-column Universal Dependencies v2 CoNLL-U sentences.
  Reads line-by-line from stdin when no TEXT is given or TEXT is '-'.

OPTIONS:
  -m, --mode <MODE>     strict (default), flexible, or informal
  -f, --format <FMT>    text (default), tsv, json (NDJSON on stdin), or conllu
      --style <STYLE>   Morphological notation: zemberek (default), oflazer, oflazer94,
                        oflazer-sak, oflazer-starlang, apertium, unimorph, or leipzig
      --mwt <MWT>       MWT splitting for --format conllu: copula-and-ki (default), copula-only, or none
  -d, --dict <PATH>     Load custom Zemberek .dict overlay file (repeatable)
  -w, --word            Emit all morphological candidates per word instead of disambiguating
  -h, --help            Print this help",

        Some(HelpTopic::Stem) => "\
USAGE:
  kokek stem [--mode strict|flexible|informal] [--format text|tsv|json] [--dict <path>] [TEXT...]

DESCRIPTION:
  Extracts derivation-preserving Turkish search stems (e.g. 'gözlükler' -> 'gözlük').
  Reads line-by-line from stdin when no TEXT is given or TEXT is '-'.

OPTIONS:
  -m, --mode <MODE>     strict (default), flexible, or informal
  -f, --format <FMT>    text (space-separated, default), tsv (token\\tstem), or json (array / NDJSON)
  -d, --dict <PATH>     Load custom Zemberek .dict overlay file (repeatable)
  -h, --help            Print this help",

        Some(HelpTopic::Root) => "\
USAGE:
  kokek root [--mode strict|flexible|informal] [--format text|tsv|json] [--dict <path>] [TEXT...]

DESCRIPTION:
  Extracts deep dictionary search roots (e.g. 'kulaklığım' -> 'kulak').
  Reads line-by-line from stdin when no TEXT is given or TEXT is '-'.

OPTIONS:
  -m, --mode <MODE>     strict (default), flexible, or informal
  -f, --format <FMT>    text (space-separated, default), tsv (token\\troot), or json (array / NDJSON)
  -d, --dict <PATH>     Load custom Zemberek .dict overlay file (repeatable)
  -h, --help            Print this help",

        Some(HelpTopic::Generate) => "\
USAGE:
  kokek generate <root> <pos> [morphemes...] [--format text|json] [--dict <path>]

DESCRIPTION:
  Generates valid Turkish surface forms for <root> and <pos> with optional morpheme tags.
  Morphemes may be passed as separate arguments or joined with ',' or '+'
  (e.g. 'kokek generate kitap Noun A3pl P1pl Abl' or 'A3pl+P1pl+Abl').
  Supports generic 'Pronoun' as well as specific POS tags.

OPTIONS:
  -f, --format <FMT>    text (one form per line, default) or json (string array)
  -d, --dict <PATH>     Load custom Zemberek .dict overlay file (repeatable)
  -h, --help            Print this help",

        Some(HelpTopic::Attach) => "\
USAGE:
  kokek attach <word> <suffix> [--apostrophe auto|always|never] [--pos <pos>] [--format text|json] [--dict <path>]

DESCRIPTION:
  Dynamically attaches Turkish suffixes to numerals, abbreviations, proper nouns,
  common words, or OOV words (e.g. '1923 Loc' -> \"1923'te\", 'TBMM Dat' -> \"TBMM'ye\").

OPTIONS:
  --apostrophe <POLICY>  auto (default), always, or never
  --pos <POS>            Optional explicit part-of-speech hint (e.g. ProperNoun, Noun)
  -f, --format <FMT>     text (default) or json
  -d, --dict <PATH>      Load custom Zemberek .dict overlay file (repeatable)
  -h, --help             Print this help",

        Some(HelpTopic::Restore) => "\
USAGE:
  kokek restore [--mode strict|flexible|informal] [--format text|json] [--dict <path>] [TEXT...]

DESCRIPTION:
  Restores missing Turkish diacritics (ç, ğ, ı, İ, ö, ş, ü) while preserving casing,
  punctuation, whitespace, abbreviations, and URLs. With --mode informal, also
  normalizes colloquial elongations, verb contractions, and fused forms.
  Reads line-by-line from stdin when no TEXT is given or TEXT is '-'.

OPTIONS:
  -m, --mode <MODE>     strict (default), flexible, or informal
  -f, --format <FMT>    text (default) or json (NDJSON when streaming stdin)
  -d, --dict <PATH>     Load custom Zemberek .dict overlay file (repeatable)
  -h, --help            Print this help",

        Some(HelpTopic::Suggest) => "\
USAGE:
  kokek suggest [--max <N>] [--format text|tsv|json] [--dict <path>] [WORD...]

DESCRIPTION:
  Suggests Turkish spelling corrections ranked by weighted Damerau-Levenshtein distance.
  Reads whitespace-separated words from stdin when no WORD is given or WORD is '-'.

OPTIONS:
  --max <N>             Maximum suggestions per word (default: 5)
  -f, --format <FMT>    text (word\\tdistance, default), tsv (word\\tdistance), or json
  -d, --dict <PATH>     Load custom Zemberek .dict overlay file (repeatable)
  -h, --help            Print this help",

        Some(HelpTopic::Deasciify) => "\
USAGE:
  kokek deasciify [--circumflex preserve|restore|strip] [--known-only] [--model <path>] [--format text|json] [--dict <path>] [TEXT...]

DESCRIPTION:
  Restores missing Turkish diacritics (ç, ğ, ı, İ, ö, ş, ü) using the contextual
  Viterbi deasciifier and KKN1 normalization model (requires --features norm).
  Reads line-by-line from stdin when no TEXT is given or TEXT is '-'.

OPTIONS:
      --circumflex <POLICY>  preserve (default), restore, or strip
      --known-only           Restrict restoration to lexicon-backed words (disable OOV harmony)
      --model <PATH>         Load a custom KKN1 model file instead of the embedded model
  -f, --format <FMT>         text (default) or json (NDJSON when streaming stdin)
  -d, --dict <PATH>          Load custom Zemberek .dict overlay file (repeatable)
  -h, --help                 Print this help",

        Some(HelpTopic::Normalize) => "\
USAGE:
  kokek normalize [--circumflex preserve|restore|strip] [--no-casing] [--no-apostrophe] [--no-split] [--no-informal] [--no-typos] [--model <path>] [--format text|json] [--dict <path>] [TEXT...]

DESCRIPTION:
  Normalizes noisy Turkish text using the Semi-Markov span-lattice decoder and KKN1
  normalization model (requires --features norm). With --format json, emits
  {\"text\":...,\"edits\":[...]} with exact UTF-8 byte offsets for non-identity edits.
  Reads line-by-line from stdin when no TEXT is given or TEXT is '-'.

OPTIONS:
      --circumflex <POLICY>  preserve (default), restore, or strip
      --no-casing            Disable proper-noun and canonical brand casing restoration
      --no-apostrophe        Disable proper-noun and brand apostrophe insertion
      --no-split             Disable Semi-Markov token splitting and compound merging
      --no-informal          Disable elongation, spoken-verb, and consonant-skeleton expansion
      --no-typos             Disable OOV spelling typo correction
      --model <PATH>         Load a custom KKN1 model file instead of the embedded model
  -f, --format <FMT>         text (default) or json (NDJSON when streaming stdin)
  -d, --dict <PATH>          Load custom Zemberek .dict overlay file (repeatable)
  -h, --help                 Print this help",

        Some(HelpTopic::Spell) => "\
USAGE:
  kokek spell [--context] [-n|--max <N>] [--model <path>] [--format text|tsv|json] [--dict <path>] [WORD_OR_TEXT...]

DESCRIPTION:
  Suggests LM-ranked Turkish spelling corrections (kokek-norm) or falls back to
  kokek-core::suggest when built without --features norm. With --context, evaluates
  every word in sentence context using KKN1 bigram lifts (requires --features norm).
  Reads from stdin when no positional input is given or input is '-'.

OPTIONS:
      --context          Rank suggestions using surrounding sentence context (requires --features norm)
  -n, --max <N>          Maximum suggestions per word (default: 5)
      --model <PATH>     Load a custom KKN1 model file (requires --features norm)
  -f, --format <FMT>     text (default), tsv, or json (NDJSON when streaming stdin)
  -d, --dict <PATH>      Load custom Zemberek .dict overlay file (repeatable)
  -h, --help             Print this help",

        Some(HelpTopic::Inspect) => "\
USAGE:
  kokek inspect <path> [--format text|tsv|json]

DESCRIPTION:
  Validates a KKL1/KKL2 lexicon, KKM1 quantized model, or KKN1 normalization model
  binary artifact using zero-copy readers (header, layout, schema hash, and IEEE CRC-32)
  and prints a structured summary. Inspecting KKN1 requires --features norm.

OPTIONS:
  -f, --format <FMT>    text (default), tsv, or json
  -h, --help            Print this help",
    }
}

pub(crate) fn parse_cli(args: &[String]) -> Result<Command, CliError> {
    let Some(first) = args.first().map(String::as_str) else {
        return Err(CliError::usage("missing subcommand", MAIN_HINT));
    };
    let rest = &args[1..];
    match first {
        "-h" | "--help" => Ok(Command::Help(None)),
        "-V" | "--version" => Ok(Command::Version),
        "help" => parse_help(rest),
        "analyze" => parse_analyze(rest),
        "stem" => parse_stem_or_root(rest, false),
        "root" => parse_stem_or_root(rest, true),
        "generate" => parse_generate(rest),
        "attach" => parse_attach(rest),
        "restore" => parse_restore(rest),
        "suggest" => parse_suggest(rest),
        "deasciify" => parse_deasciify(rest),
        "normalize" => parse_normalize(rest),
        "spell" => parse_spell(rest),
        "inspect" => parse_inspect(rest),
        other => Err(CliError::usage(
            format!("unknown subcommand {other:?}"),
            MAIN_HINT,
        )),
    }
}

fn parse_help(rest: &[String]) -> Result<Command, CliError> {
    match rest {
        [] => Ok(Command::Help(None)),
        [topic] => match topic.as_str() {
            "analyze" => Ok(Command::Help(Some(HelpTopic::Analyze))),
            "stem" => Ok(Command::Help(Some(HelpTopic::Stem))),
            "root" => Ok(Command::Help(Some(HelpTopic::Root))),
            "generate" => Ok(Command::Help(Some(HelpTopic::Generate))),
            "attach" => Ok(Command::Help(Some(HelpTopic::Attach))),
            "restore" => Ok(Command::Help(Some(HelpTopic::Restore))),
            "suggest" => Ok(Command::Help(Some(HelpTopic::Suggest))),
            "deasciify" => Ok(Command::Help(Some(HelpTopic::Deasciify))),
            "normalize" => Ok(Command::Help(Some(HelpTopic::Normalize))),
            "spell" => Ok(Command::Help(Some(HelpTopic::Spell))),
            "inspect" => Ok(Command::Help(Some(HelpTopic::Inspect))),
            other => Err(CliError::usage(
                format!("unknown help topic {other:?}"),
                MAIN_HINT,
            )),
        },
        _ => Err(CliError::usage(
            "too many arguments for 'help' (expected at most one subcommand)",
            MAIN_HINT,
        )),
    }
}

/// Splits `--flag=value` into `("--flag", Some("value"))`, or `("--flag", None)`.
fn split_flag(arg: &str) -> (&str, Option<&str>) {
    if arg.starts_with("--")
        && let Some((k, v)) = arg.split_once('=')
    {
        return (k, Some(v));
    }
    (arg, None)
}

/// Reads a required flag value either from `--flag=val` or from the next CLI argument.
fn take_value<'a>(
    args: &'a [String],
    idx: &mut usize,
    flag: &str,
    inline: Option<&'a str>,
    hint: &'static str,
) -> Result<&'a str, CliError> {
    if let Some(val) = inline {
        return Ok(val);
    }
    *idx += 1;
    args.get(*idx)
        .map(String::as_str)
        .ok_or_else(|| CliError::usage(format!("missing value for {flag}"), hint))
}

fn parse_mode(raw: &str, hint: &'static str) -> Result<AnalysisMode, CliError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "strict" => Ok(AnalysisMode::Strict),
        "flexible" => Ok(AnalysisMode::Flexible),
        "informal" => Ok(AnalysisMode::Informal),
        _ => Err(CliError::usage(
            format!("invalid --mode {raw:?} (expected strict, flexible, or informal)"),
            hint,
        )),
    }
}

fn parse_format(raw: &str, allow_tsv: bool, hint: &'static str) -> Result<OutputFormat, CliError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "text" => Ok(OutputFormat::Text),
        "json" => Ok(OutputFormat::Json),
        "tsv" if allow_tsv => Ok(OutputFormat::Tsv),
        "tsv" => Err(CliError::usage(
            "invalid --format \"tsv\" for this subcommand (expected text or json)",
            hint,
        )),
        _ => {
            let expected = if allow_tsv {
                "text, tsv, or json"
            } else {
                "text or json"
            };
            Err(CliError::usage(
                format!("invalid --format {raw:?} (expected {expected})"),
                hint,
            ))
        }
    }
}

fn parse_analyze_format(raw: &str, hint: &'static str) -> Result<AnalyzeFormat, CliError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "text" => Ok(AnalyzeFormat::Text),
        "tsv" => Ok(AnalyzeFormat::Tsv),
        "json" => Ok(AnalyzeFormat::Json),
        "conllu" => Ok(AnalyzeFormat::Conllu),
        _ => Err(CliError::usage(
            format!("invalid --format {raw:?} (expected text, tsv, json, or conllu)"),
            hint,
        )),
    }
}

fn parse_style(raw: &str, hint: &'static str) -> Result<MorphFormat, CliError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "zemberek" => Ok(MorphFormat::ZemberekDefault),
        "oflazer" => Ok(MorphFormat::Oflazer(OflazerDialect::MetuSabanci)),
        "oflazer94" => Ok(MorphFormat::Oflazer(OflazerDialect::Oflazer94)),
        "oflazer-sak" => Ok(MorphFormat::Oflazer(OflazerDialect::Sak2008)),
        "oflazer-starlang" => Ok(MorphFormat::Oflazer(OflazerDialect::StarlangUpper)),
        "apertium" => Ok(MorphFormat::Apertium),
        "unimorph" => Ok(MorphFormat::UniMorph),
        "leipzig" => Ok(MorphFormat::Leipzig),
        _ => Err(CliError::usage(
            format!(
                "invalid --style {raw:?} (expected zemberek, oflazer, oflazer94, oflazer-sak, oflazer-starlang, apertium, unimorph, or leipzig)"
            ),
            hint,
        )),
    }
}

fn parse_mwt(raw: &str, hint: &'static str) -> Result<MwtSplitMode, CliError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "copula-and-ki" => Ok(MwtSplitMode::CopulaAndKi),
        "copula-only" => Ok(MwtSplitMode::CopulaOnly),
        "none" => Ok(MwtSplitMode::None),
        _ => Err(CliError::usage(
            format!("invalid --mwt {raw:?} (expected copula-and-ki, copula-only, or none)"),
            hint,
        )),
    }
}

fn parse_apostrophe(raw: &str, hint: &'static str) -> Result<ApostrophePolicy, CliError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "auto" => Ok(ApostrophePolicy::Auto),
        "always" => Ok(ApostrophePolicy::Always),
        "never" => Ok(ApostrophePolicy::Never),
        _ => Err(CliError::usage(
            format!("invalid --apostrophe {raw:?} (expected auto, always, or never)"),
            hint,
        )),
    }
}

pub(crate) fn parse_pos(raw: &str) -> Option<ParsedPos> {
    let s = raw.trim();
    match s {
        "Noun" | "Isim" | "noun" => Some(ParsedPos::Exact(Pos::Noun)),
        "ProperNoun" | "OzelIsim" | "Ozel" | "Prop" | "proper_noun" | "propernoun" => {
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

fn parse_analyze(args: &[String]) -> Result<Command, CliError> {
    let mut mode = AnalysisMode::Strict;
    let mut format = AnalyzeFormat::Text;
    let mut style = None;
    let mut mwt = MwtSplitMode::CopulaAndKi;
    let mut dicts = Vec::new();
    let mut word_mode = false;
    let mut text = Vec::new();
    let mut positional_only = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if positional_only || arg == "-" || !arg.starts_with('-') {
            text.push(args[i].clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline) = split_flag(arg);
        match flag {
            "-h" | "--help" => return Ok(Command::Help(Some(HelpTopic::Analyze))),
            "-m" | "--mode" => {
                let val = take_value(args, &mut i, flag, inline, ANALYZE_HINT)?;
                mode = parse_mode(val, ANALYZE_HINT)?;
            }
            "-f" | "--format" => {
                let val = take_value(args, &mut i, flag, inline, ANALYZE_HINT)?;
                format = parse_analyze_format(val, ANALYZE_HINT)?;
            }
            "--style" => {
                let val = take_value(args, &mut i, flag, inline, ANALYZE_HINT)?;
                style = Some(parse_style(val, ANALYZE_HINT)?);
            }
            "--mwt" => {
                let val = take_value(args, &mut i, flag, inline, ANALYZE_HINT)?;
                mwt = parse_mwt(val, ANALYZE_HINT)?;
            }
            "-d" | "--dict" => {
                let val = take_value(args, &mut i, flag, inline, ANALYZE_HINT)?;
                dicts.push(PathBuf::from(val));
            }
            "-w" | "--word" => {
                if inline.is_some() {
                    return Err(CliError::usage(
                        format!("{flag} does not accept a value"),
                        ANALYZE_HINT,
                    ));
                }
                word_mode = true;
            }
            other => {
                return Err(CliError::usage(
                    format!("unknown option {other:?} for 'analyze'"),
                    ANALYZE_HINT,
                ));
            }
        }
        i += 1;
    }

    if format == AnalyzeFormat::Conllu && word_mode {
        return Err(CliError::usage(
            "--format conllu cannot be combined with --word (CoNLL-U requires sentence disambiguation)",
            ANALYZE_HINT,
        ));
    }
    if format == AnalyzeFormat::Conllu && style.is_some() {
        return Err(CliError::usage(
            "--format conllu cannot be combined with --style (use --mwt to configure CoNLL-U MWT splitting)",
            ANALYZE_HINT,
        ));
    }

    Ok(Command::Analyze {
        mode,
        format,
        style,
        mwt,
        dicts,
        word_mode,
        text,
    })
}

fn parse_stem_or_root(args: &[String], is_root: bool) -> Result<Command, CliError> {
    let (cmd_name, topic, hint) = if is_root {
        ("root", HelpTopic::Root, ROOT_HINT)
    } else {
        ("stem", HelpTopic::Stem, STEM_HINT)
    };
    let mut mode = AnalysisMode::Strict;
    let mut format = OutputFormat::Text;
    let mut dicts = Vec::new();
    let mut text = Vec::new();
    let mut positional_only = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if positional_only || arg == "-" || !arg.starts_with('-') {
            text.push(args[i].clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline) = split_flag(arg);
        match flag {
            "-h" | "--help" => return Ok(Command::Help(Some(topic))),
            "-m" | "--mode" => {
                let val = take_value(args, &mut i, flag, inline, hint)?;
                mode = parse_mode(val, hint)?;
            }
            "-f" | "--format" => {
                let val = take_value(args, &mut i, flag, inline, hint)?;
                format = parse_format(val, true, hint)?;
            }
            "-d" | "--dict" => {
                let val = take_value(args, &mut i, flag, inline, hint)?;
                dicts.push(PathBuf::from(val));
            }
            other => {
                return Err(CliError::usage(
                    format!("unknown option {other:?} for '{cmd_name}'"),
                    hint,
                ));
            }
        }
        i += 1;
    }

    if is_root {
        Ok(Command::Root {
            mode,
            format,
            dicts,
            text,
        })
    } else {
        Ok(Command::Stem {
            mode,
            format,
            dicts,
            text,
        })
    }
}

fn parse_generate(args: &[String]) -> Result<Command, CliError> {
    let mut format = OutputFormat::Text;
    let mut dicts = Vec::new();
    let mut positional = Vec::new();
    let mut positional_only = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if positional_only || !arg.starts_with('-') || arg == "-" {
            positional.push(args[i].clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline) = split_flag(arg);
        match flag {
            "-h" | "--help" => return Ok(Command::Help(Some(HelpTopic::Generate))),
            "-f" | "--format" => {
                let val = take_value(args, &mut i, flag, inline, GENERATE_HINT)?;
                format = parse_format(val, false, GENERATE_HINT)?;
            }
            "-d" | "--dict" => {
                let val = take_value(args, &mut i, flag, inline, GENERATE_HINT)?;
                dicts.push(PathBuf::from(val));
            }
            other => {
                return Err(CliError::usage(
                    format!("unknown option {other:?} for 'generate'"),
                    GENERATE_HINT,
                ));
            }
        }
        i += 1;
    }

    let mut pos_iter = positional.into_iter();
    let Some(root) = pos_iter.next() else {
        return Err(CliError::usage(
            "missing required <root> argument for 'generate'",
            GENERATE_HINT,
        ));
    };
    let Some(pos_raw) = pos_iter.next() else {
        return Err(CliError::usage(
            "missing required <pos> argument for 'generate'",
            GENERATE_HINT,
        ));
    };
    let pos = parse_pos(&pos_raw).ok_or_else(|| {
        CliError::usage(
            format!(
                "unknown POS tag {pos_raw:?} (expected Noun, ProperNoun, Verb, Adjective, Pronoun, Numeral, Adverb, Postposition, Question, Conjunction, Interjection, Determiner, Duplicator, Abbreviation)"
            ),
            GENERATE_HINT,
        )
    })?;
    let morphemes: Vec<String> = pos_iter.collect();

    Ok(Command::Generate {
        root,
        pos,
        morphemes,
        format,
        dicts,
    })
}

fn parse_attach(args: &[String]) -> Result<Command, CliError> {
    let mut apostrophe = ApostrophePolicy::Auto;
    let mut pos: Option<Pos> = None;
    let mut format = OutputFormat::Text;
    let mut dicts = Vec::new();
    let mut positional = Vec::new();
    let mut positional_only = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if positional_only || !arg.starts_with('-') || arg == "-" {
            positional.push(args[i].clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline) = split_flag(arg);
        match flag {
            "-h" | "--help" => return Ok(Command::Help(Some(HelpTopic::Attach))),
            "--apostrophe" => {
                let val = take_value(args, &mut i, flag, inline, ATTACH_HINT)?;
                apostrophe = parse_apostrophe(val, ATTACH_HINT)?;
            }
            "--pos" => {
                let val = take_value(args, &mut i, flag, inline, ATTACH_HINT)?;
                pos = Some(match parse_pos(val) {
                    Some(ParsedPos::Exact(p)) => p,
                    Some(ParsedPos::AnyPronoun) => Pos::Pronoun(PronounKind::Personal),
                    None => {
                        return Err(CliError::usage(
                            format!("unknown --pos value {val:?}"),
                            ATTACH_HINT,
                        ));
                    }
                });
            }
            "-f" | "--format" => {
                let val = take_value(args, &mut i, flag, inline, ATTACH_HINT)?;
                format = parse_format(val, false, ATTACH_HINT)?;
            }
            "-d" | "--dict" => {
                let val = take_value(args, &mut i, flag, inline, ATTACH_HINT)?;
                dicts.push(PathBuf::from(val));
            }
            other => {
                return Err(CliError::usage(
                    format!("unknown option {other:?} for 'attach'"),
                    ATTACH_HINT,
                ));
            }
        }
        i += 1;
    }

    let mut pos_iter = positional.into_iter();
    let Some(word) = pos_iter.next() else {
        return Err(CliError::usage(
            "missing required <word> argument for 'attach'",
            ATTACH_HINT,
        ));
    };
    let Some(suffix) = pos_iter.next() else {
        return Err(CliError::usage(
            "missing required <suffix> argument for 'attach'",
            ATTACH_HINT,
        ));
    };
    if let Some(extra) = pos_iter.next() {
        return Err(CliError::usage(
            format!("unexpected extra argument {extra:?} for 'attach'"),
            ATTACH_HINT,
        ));
    }

    Ok(Command::Attach {
        word,
        suffix,
        apostrophe,
        pos,
        format,
        dicts,
    })
}

fn parse_restore(args: &[String]) -> Result<Command, CliError> {
    let mut mode = AnalysisMode::Strict;
    let mut format = OutputFormat::Text;
    let mut dicts = Vec::new();
    let mut text = Vec::new();
    let mut positional_only = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if positional_only || arg == "-" || !arg.starts_with('-') {
            text.push(args[i].clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline) = split_flag(arg);
        match flag {
            "-h" | "--help" => return Ok(Command::Help(Some(HelpTopic::Restore))),
            "-m" | "--mode" => {
                let val = take_value(args, &mut i, flag, inline, RESTORE_HINT)?;
                mode = parse_mode(val, RESTORE_HINT)?;
            }
            "-f" | "--format" => {
                let val = take_value(args, &mut i, flag, inline, RESTORE_HINT)?;
                format = parse_format(val, false, RESTORE_HINT)?;
            }
            "-d" | "--dict" => {
                let val = take_value(args, &mut i, flag, inline, RESTORE_HINT)?;
                dicts.push(PathBuf::from(val));
            }
            other => {
                return Err(CliError::usage(
                    format!("unknown option {other:?} for 'restore'"),
                    RESTORE_HINT,
                ));
            }
        }
        i += 1;
    }

    Ok(Command::Restore {
        mode,
        format,
        dicts,
        text,
    })
}

fn parse_suggest(args: &[String]) -> Result<Command, CliError> {
    let mut max = 5usize;
    let mut format = OutputFormat::Text;
    let mut dicts = Vec::new();
    let mut words = Vec::new();
    let mut positional_only = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if positional_only || arg == "-" || !arg.starts_with('-') {
            words.push(args[i].clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline) = split_flag(arg);
        match flag {
            "-h" | "--help" => return Ok(Command::Help(Some(HelpTopic::Suggest))),
            "--max" => {
                let val = take_value(args, &mut i, flag, inline, SUGGEST_HINT)?;
                max = val.parse::<usize>().map_err(|_| {
                    CliError::usage(
                        format!("invalid --max value {val:?} (expected non-negative integer)"),
                        SUGGEST_HINT,
                    )
                })?;
            }
            "-f" | "--format" => {
                let val = take_value(args, &mut i, flag, inline, SUGGEST_HINT)?;
                format = parse_format(val, true, SUGGEST_HINT)?;
            }
            "-d" | "--dict" => {
                let val = take_value(args, &mut i, flag, inline, SUGGEST_HINT)?;
                dicts.push(PathBuf::from(val));
            }
            other => {
                return Err(CliError::usage(
                    format!("unknown option {other:?} for 'suggest'"),
                    SUGGEST_HINT,
                ));
            }
        }
        i += 1;
    }

    Ok(Command::Suggest {
        max,
        format,
        dicts,
        words,
    })
}

fn parse_inspect(args: &[String]) -> Result<Command, CliError> {
    let mut format = OutputFormat::Text;
    let mut positional = Vec::new();
    let mut positional_only = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if positional_only || !arg.starts_with('-') || arg == "-" {
            positional.push(args[i].clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline) = split_flag(arg);
        match flag {
            "-h" | "--help" => return Ok(Command::Help(Some(HelpTopic::Inspect))),
            "-f" | "--format" => {
                let val = take_value(args, &mut i, flag, inline, INSPECT_HINT)?;
                format = parse_format(val, true, INSPECT_HINT)?;
            }
            other => {
                return Err(CliError::usage(
                    format!("unknown option {other:?} for 'inspect'"),
                    INSPECT_HINT,
                ));
            }
        }
        i += 1;
    }

    let mut pos_iter = positional.into_iter();
    let Some(path) = pos_iter.next() else {
        return Err(CliError::usage(
            "missing required <path> argument for 'inspect'",
            INSPECT_HINT,
        ));
    };
    if let Some(extra) = pos_iter.next() {
        return Err(CliError::usage(
            format!("unexpected extra argument {extra:?} for 'inspect'"),
            INSPECT_HINT,
        ));
    }

    Ok(Command::Inspect {
        path: PathBuf::from(path),
        format,
    })
}

fn parse_circumflex(raw: &str, hint: &'static str) -> Result<CircumflexArg, CliError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "preserve" => Ok(CircumflexArg::Preserve),
        "restore" => Ok(CircumflexArg::Restore),
        "strip" => Ok(CircumflexArg::Strip),
        _ => Err(CliError::usage(
            format!("invalid --circumflex {raw:?} (expected preserve, restore, or strip)"),
            hint,
        )),
    }
}

fn reject_flag_value(flag: &str, inline: Option<&str>, hint: &'static str) -> Result<(), CliError> {
    if inline.is_some() {
        Err(CliError::usage(
            format!("{flag} does not accept a value"),
            hint,
        ))
    } else {
        Ok(())
    }
}

fn parse_deasciify(args: &[String]) -> Result<Command, CliError> {
    let mut circumflex = CircumflexArg::Preserve;
    let mut known_only = false;
    let mut model = None;
    let mut format = OutputFormat::Text;
    let mut dicts = Vec::new();
    let mut text = Vec::new();
    let mut positional_only = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if positional_only || arg == "-" || !arg.starts_with('-') {
            text.push(args[i].clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline) = split_flag(arg);
        match flag {
            "-h" | "--help" => return Ok(Command::Help(Some(HelpTopic::Deasciify))),
            "--circumflex" => {
                let val = take_value(args, &mut i, flag, inline, DEASCIIFY_HINT)?;
                circumflex = parse_circumflex(val, DEASCIIFY_HINT)?;
            }
            "--known-only" => {
                reject_flag_value(flag, inline, DEASCIIFY_HINT)?;
                known_only = true;
            }
            "--model" => {
                let val = take_value(args, &mut i, flag, inline, DEASCIIFY_HINT)?;
                model = Some(PathBuf::from(val));
            }
            "-f" | "--format" => {
                let val = take_value(args, &mut i, flag, inline, DEASCIIFY_HINT)?;
                format = parse_format(val, false, DEASCIIFY_HINT)?;
            }
            "-d" | "--dict" => {
                let val = take_value(args, &mut i, flag, inline, DEASCIIFY_HINT)?;
                dicts.push(PathBuf::from(val));
            }
            other => {
                return Err(CliError::usage(
                    format!("unknown option {other:?} for 'deasciify'"),
                    DEASCIIFY_HINT,
                ));
            }
        }
        i += 1;
    }

    Ok(Command::Deasciify {
        circumflex,
        known_only,
        model,
        format,
        dicts,
        text,
    })
}

fn parse_normalize(args: &[String]) -> Result<Command, CliError> {
    let mut circumflex = CircumflexArg::Preserve;
    let mut restore_casing = true;
    let mut restore_apostrophe = true;
    let mut split_and_merge = true;
    let mut expand_informal = true;
    let mut fix_typos = true;
    let mut model = None;
    let mut format = OutputFormat::Text;
    let mut dicts = Vec::new();
    let mut text = Vec::new();
    let mut positional_only = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if positional_only || arg == "-" || !arg.starts_with('-') {
            text.push(args[i].clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline) = split_flag(arg);
        match flag {
            "-h" | "--help" => return Ok(Command::Help(Some(HelpTopic::Normalize))),
            "--circumflex" => {
                let val = take_value(args, &mut i, flag, inline, NORMALIZE_HINT)?;
                circumflex = parse_circumflex(val, NORMALIZE_HINT)?;
            }
            "--no-casing" => {
                reject_flag_value(flag, inline, NORMALIZE_HINT)?;
                restore_casing = false;
            }
            "--no-apostrophe" => {
                reject_flag_value(flag, inline, NORMALIZE_HINT)?;
                restore_apostrophe = false;
            }
            "--no-split" => {
                reject_flag_value(flag, inline, NORMALIZE_HINT)?;
                split_and_merge = false;
            }
            "--no-informal" => {
                reject_flag_value(flag, inline, NORMALIZE_HINT)?;
                expand_informal = false;
            }
            "--no-typos" => {
                reject_flag_value(flag, inline, NORMALIZE_HINT)?;
                fix_typos = false;
            }
            "--model" => {
                let val = take_value(args, &mut i, flag, inline, NORMALIZE_HINT)?;
                model = Some(PathBuf::from(val));
            }
            "-f" | "--format" => {
                let val = take_value(args, &mut i, flag, inline, NORMALIZE_HINT)?;
                format = parse_format(val, false, NORMALIZE_HINT)?;
            }
            "-d" | "--dict" => {
                let val = take_value(args, &mut i, flag, inline, NORMALIZE_HINT)?;
                dicts.push(PathBuf::from(val));
            }
            other => {
                return Err(CliError::usage(
                    format!("unknown option {other:?} for 'normalize'"),
                    NORMALIZE_HINT,
                ));
            }
        }
        i += 1;
    }

    Ok(Command::Normalize {
        circumflex,
        restore_casing,
        restore_apostrophe,
        split_and_merge,
        expand_informal,
        fix_typos,
        model,
        format,
        dicts,
        text,
    })
}

fn parse_spell(args: &[String]) -> Result<Command, CliError> {
    let mut context = false;
    let mut max = 5usize;
    let mut model = None;
    let mut format = OutputFormat::Text;
    let mut dicts = Vec::new();
    let mut text = Vec::new();
    let mut positional_only = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if positional_only || arg == "-" || !arg.starts_with('-') {
            text.push(args[i].clone());
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline) = split_flag(arg);
        match flag {
            "-h" | "--help" => return Ok(Command::Help(Some(HelpTopic::Spell))),
            "--context" => {
                reject_flag_value(flag, inline, SPELL_HINT)?;
                context = true;
            }
            "-n" | "--max" => {
                let val = take_value(args, &mut i, flag, inline, SPELL_HINT)?;
                max = val.parse::<usize>().map_err(|_| {
                    CliError::usage(
                        format!("invalid {flag} value {val:?} (expected non-negative integer)"),
                        SPELL_HINT,
                    )
                })?;
            }
            "--model" => {
                let val = take_value(args, &mut i, flag, inline, SPELL_HINT)?;
                model = Some(PathBuf::from(val));
            }
            "-f" | "--format" => {
                let val = take_value(args, &mut i, flag, inline, SPELL_HINT)?;
                format = parse_format(val, true, SPELL_HINT)?;
            }
            "-d" | "--dict" => {
                let val = take_value(args, &mut i, flag, inline, SPELL_HINT)?;
                dicts.push(PathBuf::from(val));
            }
            other => {
                return Err(CliError::usage(
                    format!("unknown option {other:?} for 'spell'"),
                    SPELL_HINT,
                ));
            }
        }
        i += 1;
    }

    Ok(Command::Spell {
        context,
        max,
        model,
        format,
        dicts,
        text,
    })
}
