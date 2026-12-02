//! Semi-Markov span-lattice Turkish sentence normalizer (`span_len ∈ {1, 2, 3}`, Beam-10 Viterbi)
//! over `kokek-core` morphology and `KKN1` sections `S0..S7`.
//!
//! Enforces:
//! - exact preservation of protected spans (URLs, e-mails, `#hashtags`, `@mentions`, emoticons,
//!   numbers, punctuation) and inter-token whitespace via [`crate::protect`],
//! - sentence-initial lowercase preservation for common words while restoring proper-noun
//!   TitleCase, canonical mixed-case brands/acronyms (`S3`), and Turkish apostrophes respecting
//!   both [`kokek_core::ProperHeadwordInfo::no_quote`] and TDK derivational/language no-apostrophe
//!   rules (`Ümraniye'de`, `Ankara'dan` vs `Türkçede`, `Türkçenin`, `İngilizceden`, `Ankaralı`),
//! - `1→2`/`1→3` splits (`S6`, `informal_rewrites`, productive Turkish question/emphatic/`ki`
//!   clitics with valid-locative protection) and `2→1`/`3→1` compound merges (`S6` + `KKL2`),
//! - `S5` consonant-skeleton vowel-drop recovery (`karşmda` → `karşımda`, `braz` → `biraz`),
//! - OOV-gated `Analyzer::suggest` typo recovery with always-on `Vulgar` suppression, and
//! - structurally guaranteed splice-equivalence (`edits.is_empty()` iff text is unchanged).

use std::cmp::Ordering;

use kokek_core::phonology::{ascii_katla, kucult, sapkasiz};
use kokek_core::{Analysis, AnalysisMode, Analyzer, InformalRewriteKind, MorphemeId, Pos};

use crate::char_harmony::has_ascii_ambiguous_letter;
use crate::circumflex::{CircumflexPolicy, has_circumflex, strip_circumflex};
use crate::deasciify::{
    DeasciifyOptions, generate_deasc_candidates_inner, has_explicit_turkish_diacritic,
    preserves_explicit_tr_diacritics, score_deasc_candidate,
};
pub use crate::kkn1::NORM_SCHEMA_HASH;
use crate::kkn1::{FLAG_BOOTSTRAP, NormalizationModel, fnv1a_64};
use crate::protect::{ProtectedToken, TokenClass, scan_protected_tokens, splice_tokens};

/// Number of dense `f32` perceptron features scored by the `S7` span-lattice normalizer.
///
/// Feature index layout (shared identically by inference and `train-hooks` training):
/// - `0`: Span-scaled mean normalized `S0` unigram log-probability `src_len * mean_uni_norm`
/// - `1`: Span-scaled `S0` unigram presence ratio `src_len * uni_present_ratio`
/// - `2`: `S1` left bigram lift `bigram_lift(prev1_or_bos, target_lowers[0])`
/// - `3`: `S1` skip-bigram lift `bigram_lift(prev2, target_lowers[0])` (`0.0` when `prev2` empty)
/// - `4`: `S1` right lookahead bigram lift `bigram_lift(target_lowers.last(), next1_raw_lower)`
/// - `5`: Mean internal `S1` bigram lift across adjacent split target words (`0.0` if single word)
/// - `6`: Arc is byte-identical to source (`is_identity`)
/// - `7`: Identity & valid strict non-vulgar Turkish word (common POS, or capitalized proper noun)
/// - `8`: `clean_iv_identity` AND sentence already contains Turkish diacritics
/// - `9`: Span-scaled morphological validity (`src_len` if `is_morph_valid`, else `0.0`)
/// - `10`: Span-scaled strict orthographic validity (`src_len` if `is_strict_valid`, else `0.0`)
/// - `11`: Span-scaled common (non-ProperNoun / non-Abbreviation) POS support
/// - `12`: Proper-noun / canonical-brand casing bonus (`2.0` canonical brand, `1.0` capitalized
///   pure/verified proper, `0.6` unverified capitalized proper, `0.4` capitalized verified proper
///   with common twin, else `0.0`)
/// - `13`: Proper-noun apostrophe restoration bonus (`1.0` pure or verified proper, `0.5` unverified ambiguous proper)
/// - `14`: `S0` [`crate::kkn1::CasingRole`] compatibility bucket normalized to `[0.0, 1.0]`
/// - `15`: Non-deasciification edit distance (`0.0` for `SpanOp::Deascii`, `weighted` for `Typo`,
///   case-insensitive char edits for casing, else char diff)
/// - `16`: Candidate originated from `S6` split or merge table (`from_s6`)
/// - `17`: Candidate originated from `S5` consonant-skeleton index (`from_s5`)
/// - `18`: Extra source tokens absorbed by merge `(src_len - 1) as f32` (`0.0` for `1→*`, `1.0` for `2→1`)
/// - `19`: Source bigram lift between adjacent merged words (`0.0` for `src_len == 1`)
/// - `20`: Valid-source non-`S6` split guard (`1.0` when splitting a valid `Strict` word without `S6`)
/// - `21`: Operation prior cost by [`SpanOp`] class (`0.0` identity .. `1.5` soft homograph)
/// - `22`: Inverse morpheme-count simplicity `1.0 / (1.0 + min_morphemes)` for morph candidates
/// - `23`: `S2` char-harmony OOV margin (`is_oov_harmony`) or `-0.3` circumflex change prior
/// - `24`: Trained `S4` deasciifier log-margin (`s4_cand - s4_identity`, clamped to `[-6.0, 6.0]`)
///   for `SpanOp::Deascii` arcs (`0.0` otherwise)
/// - `25`: Positive `S4` deasciifier preference indicator (`1.0` iff `SpanOp::Deascii` and
///   `deasc_s4_margin > 0.0`, else `0.0`)
/// - `26`: Input contains explicit Turkish diacritics (`çğıöşüÇĞİÖŞÜ`) and 1-token strict-valid
///   target preserves them verbatim (modulo circumflexes)
/// - `27`: Pure diacritic character edit distance (`edit_distance` for `SpanOp::Deascii`, else `0.0`)
pub const NORM_DENSE_DIM: usize = 28;

/// Calibrated fallback dense weights used when `model` carries [`FLAG_BOOTSTRAP`] or lacks a
/// trained `NORM_DENSE_DIM`-length `S7` dense vector.
const DEFAULT_NORM_DENSE: [f32; NORM_DENSE_DIM] = [
    3.20,  // 0: span-scaled mean normalized S0 unigram logp
    1.10,  // 1: span-scaled S0 unigram presence ratio
    0.90,  // 2: S1 left bigram lift
    0.25,  // 3: S1 skip-bigram lift (prev2)
    0.25,  // 4: S1 right bigram lookahead (next1)
    0.75,  // 5: S1 internal split bigram lift
    0.20,  // 6: is_identity
    1.25,  // 7: clean_iv_identity guard
    0.35,  // 8: clean_iv_identity in diacritic-bearing sentence
    2.20,  // 9: span-scaled is_morph_valid
    0.85,  // 10: span-scaled is_strict_valid
    0.70,  // 11: span-scaled has_common_pos
    1.85,  // 12: proper_casing_bonus (brand / capitalized proper noun)
    2.40,  // 13: apostrophe_bonus
    0.65,  // 14: S0 CasingRole compatibility
    -0.25, // 15: non-Deascii edit_distance
    2.20,  // 16: from_s6_bonus
    1.60,  // 17: from_s5_bonus
    1.50,  // 18: extra_src_tokens (merge parity)
    -0.55, // 19: merge_src_bi_lift (high separate bigram lift discourages merge)
    -4.50, // 20: split_valid_src_penalty (protects valid locatives like "evde")
    -0.80, // 21: op_cost_prior
    0.35,  // 22: min_morph_simplicity
    0.75,  // 23: oov_harmony_or_circ_penalty
    0.90,  // 24: trained S4 deasciifier log-margin
    1.55,  // 25: positive S4 deasciifier preference indicator
    1.60,  // 26: preserves_tr_diacritics
    -0.06, // 27: pure diacritic edit count
];

const BEAM_WIDTH: usize = 10;
const MAX_DEASC_ARCS: usize = 6;
const MAX_OOV_S0_SPLITS: usize = 2;
const MAX_TYPO_ARCS: usize = 6;
const MAX_ARCS_PER_POS: usize = 24;

/// Sorted canonical lowercase (circumflex-stripped) Turkish language names and lexicalized
/// derivational proper-noun roots that NEVER take an apostrophe before inflectional suffixes under
/// TDK orthography (`Türkçede`, `Türkçenin`, `İngilizceden`, `Almancayı`, `Osmanlıda`, ...),
/// complementing `ProperHeadwordInfo::no_quote` from `data/zemberek/proper.dict`.
const TDK_NO_QUOTE_PROPER_ROOTS: &[&str] = &[
    "abazaca",
    "abhazca",
    "acemce",
    "afrikalı",
    "akadca",
    "almanca",
    "altayca",
    "amerikalı",
    "amerikanca",
    "amharca",
    "anadolulu",
    "ankaralı",
    "aramice",
    "arapça",
    "arnavutça",
    "asurca",
    "asyalı",
    "avrupalı",
    "azerbaycanca",
    "azerice",
    "balkarca",
    "baskça",
    "başkurtça",
    "bengalce",
    "boşnakça",
    "bulgarca",
    "bursalı",
    "cermence",
    "danca",
    "egeli",
    "endonezce",
    "ermenice",
    "eskimoca",
    "estonca",
    "farsça",
    "felemenkçe",
    "filipince",
    "fince",
    "flamanca",
    "fransızca",
    "frenkçe",
    "gagavuzca",
    "galce",
    "gotça",
    "grekçe",
    "göktürkçe",
    "gürcüce",
    "hakasça",
    "halaçça",
    "hazarca",
    "hintçe",
    "hititçe",
    "hollandaca",
    "hırvatça",
    "ibranca",
    "ibranice",
    "ingilizce",
    "irlandaca",
    "ispanyolca",
    "istanbullu",
    "isveççe",
    "italyanca",
    "izlandaca",
    "izmirli",
    "japonca",
    "karadenizli",
    "katalanca",
    "kazakça",
    "konyalı",
    "korece",
    "köktürkçe",
    "kürtçe",
    "kıbrıslı",
    "kıpçakça",
    "kırgızca",
    "kırımca",
    "latince",
    "lazca",
    "lehçe",
    "letonca",
    "litvanca",
    "macarca",
    "malayca",
    "moğolca",
    "norveççe",
    "osetçe",
    "osmanlı",
    "osmanlıca",
    "oğuzca",
    "peştuca",
    "pomakça",
    "portekizce",
    "romence",
    "rumca",
    "rumence",
    "rusça",
    "sanskritçe",
    "selçuklu",
    "slovakça",
    "slovence",
    "svahilice",
    "sümerce",
    "süryanice",
    "sırpça",
    "tatarca",
    "tayca",
    "trakyalı",
    "tuvaca",
    "türkiyeli",
    "türkmence",
    "türkçe",
    "ukraynaca",
    "urduca",
    "uygurca",
    "vietnamca",
    "yakutça",
    "yunanca",
    "zazaca",
    "çağatayca",
    "çekçe",
    "çerkezce",
    "çeçence",
    "çince",
    "çingenece",
    "çuvaşça",
    "özbekçe",
];

/// Valid lowercase Turkish nominal inflection suffixes eligible for apostrophe attachment onto
/// fused lowercase canonical brands (`"openaide"` → `"OpenAI'de"`, `"tbmmde"` → `"TBMM'de"`).
const BRAND_CASE_SUFFIXES: &[&str] = &[
    "nden", "ndan", "yden", "ydan", "den", "dan", "ten", "tan", "nin", "nın", "nun", "nün", "nde",
    "nda", "yle", "yla", "de", "da", "te", "ta", "ye", "ya", "yi", "yı", "yu", "yü", "in", "ın",
    "un", "ün", "le", "la", "ne", "na", "ni", "nı", "nu", "nü", "e", "a", "i", "ı", "u", "ü",
];

/// Configuration options controlling full Semi-Markov Turkish sentence normalization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NormalizeOptions {
    /// Policy controlling Turkish circumflex (`â`, `î`, `û`) handling (`default: Preserve`).
    pub circumflex: CircumflexPolicy,
    /// Restore canonical proper-noun TitleCase and brand/acronym casing (`"ismail"` → `"İsmail"`,
    /// `"openai"` → `"OpenAI"`, `"tbmm"` → `"TBMM"`), without auto-capitalizing sentence-initial
    /// common words (`default: true`).
    pub restore_casing: bool,
    /// Insert Turkish apostrophes between proper-noun stems and inflectional suffixes while
    /// respecting `NoQuote` and TDK derivational rules (`default: true`).
    pub restore_apostrophe: bool,
    /// Enable Semi-Markov `1→2`/`1→3` splits (`tabiki` → `tabii ki`, `kaşırmısın` → `kaşır mısın`)
    /// and `2→1`/`3→1` compound merges (`yardım sever` → `yardımsever`) (`default: true`).
    pub split_and_merge: bool,
    /// Expand elongations, spoken verb contractions, colloquial shorthands, and `S5` vowel-drop
    /// consonant skeletons (`default: true`).
    pub expand_informal: bool,
    /// Enable OOV-gated morphological spell-suggestion typo recovery (`default: true`).
    pub fix_typos: bool,
    /// Preserve foreign/loan words listed in `S3` / `CasingRole::FLAG_FOREIGN_KEEP` verbatim
    /// (`default: true`).
    pub preserve_foreign: bool,
}

impl Default for NormalizeOptions {
    #[inline]
    fn default() -> Self {
        Self {
            circumflex: CircumflexPolicy::Preserve,
            restore_casing: true,
            restore_apostrophe: true,
            split_and_merge: true,
            expand_informal: true,
            fix_typos: true,
            preserve_foreign: true,
        }
    }
}

/// Atomic edit classification carried by every non-identity [`SpanEdit`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SpanOp {
    /// Turkish diacritic restoration (`aksamlar` → `akşamlar`).
    Deascii,
    /// Repeated-letter elongation collapse (`çooook` → `çok`).
    Elongation,
    /// Spoken Turkish verb contraction expansion (`geliyom` → `geliyorum`).
    InformalVerb,
    /// Colloquial shorthand or `S5` vowel-drop expansion (`karşmda` → `karşımda`, `braz` → `biraz`).
    Shorthand,
    /// OOV spelling typo correction (`ktiap` → `kitap`).
    Typo,
    /// `1→2` / `1→3` token split (`tabiki` → `tabii ki`, `kaşırmısın` → `kaşır mısın`).
    Split,
    /// `2→1` / `3→1` adjacent token merge (`yardım sever` → `yardımsever`).
    Merge,
    /// Canonical proper-noun, brand, or acronym casing restoration (`ismail` → `İsmail`, `openai` → `OpenAI`).
    ProperCasing,
    /// Proper-noun or brand apostrophe insertion (`umraniyede` → `Ümraniye'de`).
    Apostrophe,
}

impl SpanOp {
    #[inline]
    const fn code(self) -> u8 {
        match self {
            Self::Deascii => 1,
            Self::Elongation => 2,
            Self::InformalVerb => 3,
            Self::Shorthand => 4,
            Self::Typo => 5,
            Self::Split => 6,
            Self::Merge => 7,
            Self::ProperCasing => 8,
            Self::Apostrophe => 9,
        }
    }
}

/// Single non-identity edit applied to a UTF-8 byte span of the original input text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpanEdit {
    /// Inclusive UTF-8 byte start offset in the input string.
    pub source_start: usize,
    /// Exclusive UTF-8 byte end offset in the input string.
    pub source_end: usize,
    /// Exact original source slice `&input[source_start..source_end]`.
    pub source: String,
    /// Normalized replacement text (guaranteed `target != source`).
    pub target: String,
    /// Primary normalization operation that produced this edit.
    pub op: SpanOp,
}

/// Detailed normalization output pairing the rewritten text with its ordered non-identity edits.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NormalizedSentence {
    /// Fully normalized output string.
    pub text: String,
    /// Non-identity edits only, in ascending non-overlapping UTF-8 byte order
    /// (`edits.is_empty()` iff `text` is byte-identical to the input).
    pub edits: Vec<SpanEdit>,
}

mod lattice_model {
    use super::SpanOp;

    /// Single Semi-Markov lattice arc spanning `src_start..src_end` (`1..=3` tokens) and emitting
    /// `1..=3` target words.
    #[derive(Clone, Debug, PartialEq)]
    pub struct LatticeArc {
        /// Inclusive start token index in the sentence segment.
        pub src_start: usize,
        /// Exclusive end token index in the sentence segment (`1 <= src_end - src_start <= 3`).
        pub src_end: usize,
        /// Original source text spanned by this arc.
        pub source: String,
        /// Candidate target surface string (space-separated for multi-word splits).
        pub target: String,
        /// Turkish-lowercased target words (`len ∈ 1..=3`) used for `S0`/`S1`/`S7` features.
        pub target_lowers: Vec<String>,
        /// Deep dictionary root of the head target word (empty if unanalyzed).
        pub head_root: String,
        /// Encoded primary POS byte of the head target word (`0` if unanalyzed).
        pub head_pos_tag: u8,
        /// Edit operation (`None` iff `target == source`).
        pub op: Option<SpanOp>,
        /// `true` iff `target == source`.
        pub is_identity: bool,
        /// `true` iff every target word has a non-vulgar morphological parse.
        pub is_morph_valid: bool,
        /// `true` iff every target word is valid under `AnalysisMode::Strict`.
        pub is_strict_valid: bool,
        /// `true` iff target has common (non-ProperNoun / non-Abbreviation) POS support.
        pub has_common_pos: bool,
        /// `true` iff the source/deasciified span also has a common-POS twin (`ProperNoun` + common
        /// homograph), preserving ambiguity even on apostrophe targets whose `has_common_pos` is `false`.
        pub has_common_twin: bool,
        /// `true` iff target has `ProperNoun` POS support.
        pub has_proper_pos: bool,
        /// `true` iff `ProperNoun` root is Tier-2 verified in `kokek-core`.
        pub verified_proper: bool,
        /// `true` iff target matches an `S3` canonical brand or acronym.
        pub is_canonical_brand: bool,
        /// `true` iff candidate originated from `S6` split or merge table.
        pub from_s6: bool,
        /// `true` iff candidate originated from `S5` consonant-skeleton lookup.
        pub from_s5: bool,
        /// `true` iff candidate came from a soft-homograph informal rewrite (`direk` → `direkt`).
        pub is_soft_homograph: bool,
        /// `true` iff the source span already has a valid `Strict` parse.
        pub src_is_strict_valid: bool,
        /// `true` iff target originated solely from `S2` char-harmony OOV fallback.
        pub is_oov_harmony: bool,
        /// `true` iff target restores/inserts a proper-noun or brand apostrophe.
        pub has_apostrophe_edit: bool,
        /// `true` iff target differs from source in circumflex placement.
        pub has_circumflex_diff: bool,
        /// Edit distance cost (`weighted` for `Typo`, case-insensitive char edits for casing, else char diff).
        pub edit_distance: f32,
        /// Relative `S2` char-harmony score margin (`0.0` for non-OOV candidates).
        pub char_harmony_score: f32,
        /// Minimum morpheme count of the head analysis (`u8::MAX` if unanalyzed).
        pub min_morphemes: u8,
        /// `S1` bigram lift of merged adjacent source words (`0.0` for `src_len == 1`).
        pub merged_src_bigram_lift: f32,
        /// Trained `S4` deasciifier log-margin (`s4_cand - s4_identity`, clamped to `[-6.0, 6.0]`)
        /// for `SpanOp::Deascii` arcs (`0.0` for non-deasciifier arcs).
        pub deasc_s4_margin: f32,
    }
}

#[cfg(feature = "train-hooks")]
pub use lattice_model::LatticeArc;
#[cfg(not(feature = "train-hooks"))]
use lattice_model::LatticeArc;

/// Builds the canonical ASCII consonant skeleton used by `S5` lookup and training.
///
/// Folds Turkish letters to lowercase ASCII (`ç→c, ğ→g, ı/İ/î→i, ö→o, ş→s, ü/û→u, â→a`), preserves
/// the first alphabetic character even when it is a vowel (`"arkadaş"` → `"arkds"`,
/// `"istanbul"` → `"istnbl"`, `"örnek"` → `"ornk"`), and strips all subsequent ASCII vowels
/// (`a, e, i, o, u`) and non-alphabetic characters (`"karşmda"` / `"karşımda"` → `"krsmd"`,
/// `"braz"` / `"biraz"` → `"brz"`, `"zayflayaym"` / `"zayıflayayım"` → `"zyflyym"`).
pub(crate) fn consonant_skeleton_inner(word: &str) -> String {
    let folded = ascii_katla(word);
    let mut out = String::with_capacity(folded.len());
    let mut is_first = true;
    for ch in folded.chars() {
        if !ch.is_ascii_alphabetic() {
            continue;
        }
        if is_first {
            out.push(ch);
            is_first = false;
        } else if !matches!(ch, 'a' | 'e' | 'i' | 'o' | 'u') {
            out.push(ch);
        }
    }
    out
}

/// Training hook (`train-hooks`): builds the exact canonical ASCII consonant skeleton hashed into
/// `KKN1` section `S5`.
///
/// Folds Turkish characters to lowercase ASCII (`ç→c, ğ→g, ı/İ/î→i, ö→o, ş→s, ü/û→u, â→a`), keeps
/// the leading alphabetic character (even if it is a vowel), and drops all subsequent ASCII vowels
/// (`a, e, i, o, u`).
#[cfg(feature = "train-hooks")]
pub fn consonant_skeleton(word: &str) -> String {
    consonant_skeleton_inner(word)
}

#[inline]
const fn pos_to_tag(pos: Pos) -> u8 {
    match pos {
        Pos::Noun => 1,
        Pos::ProperNoun => 2,
        Pos::Abbreviation => 3,
        Pos::Pronoun(_) => 4,
        Pos::Verb => 5,
        Pos::Adjective => 6,
        Pos::Numeral => 7,
        Pos::Adverb => 8,
        Pos::Postposition => 9,
        Pos::Question => 10,
        Pos::Conjunction => 11,
        Pos::Interjection => 12,
        Pos::Determiner => 13,
        Pos::Duplicator => 14,
    }
}

#[inline]
pub(crate) fn tr_upper_char(c: char) -> char {
    match c {
        'i' => 'İ',
        'ı' => 'I',
        'ç' => 'Ç',
        'ğ' => 'Ğ',
        'ö' => 'Ö',
        'ş' => 'Ş',
        'ü' => 'Ü',
        'â' => 'Â',
        'î' => 'Î',
        'û' => 'Û',
        other => other.to_ascii_uppercase(),
    }
}

#[inline]
pub(crate) fn tr_upper(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for c in s.chars() {
        out.push(tr_upper_char(c));
    }
    out
}

#[inline]
pub(crate) fn starts_uppercase(s: &str) -> bool {
    s.chars().next().is_some_and(|c| {
        c.is_ascii_uppercase() || matches!(c, 'Ç' | 'Ğ' | 'İ' | 'Ö' | 'Ş' | 'Ü' | 'Â' | 'Î' | 'Û')
    })
}

#[inline]
pub(crate) fn is_all_lowercase(s: &str) -> bool {
    let mut saw_alpha = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            saw_alpha = true;
            if c.is_uppercase() {
                return false;
            }
        }
    }
    saw_alpha
}

#[inline]
pub(crate) fn is_all_uppercase(s: &str) -> bool {
    let mut saw_alpha = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            saw_alpha = true;
            if c.is_lowercase() {
                return false;
            }
        }
    }
    saw_alpha
}

#[inline]
fn is_title_case(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_uppercase() {
        return false;
    }
    let mut saw_lower = false;
    for c in chars {
        if c.is_alphabetic() {
            if c.is_uppercase() {
                return false;
            }
            saw_lower = true;
        }
    }
    saw_lower
}

#[inline]
pub(crate) fn apply_case_like(src: &str, target: &str) -> String {
    if target.is_empty() {
        return String::new();
    }
    if src.chars().filter(|c| c.is_alphabetic()).count() >= 2 && is_all_uppercase(src) {
        return tr_upper(target);
    }
    if starts_uppercase(src) {
        let mut chars = target.chars();
        let Some(first) = chars.next() else {
            return String::new();
        };
        let mut out = String::with_capacity(target.len() + 2);
        out.push(tr_upper_char(first));
        out.push_str(chars.as_str());
        return out;
    }
    target.to_owned()
}

#[inline]
fn has_any_turkish_letter(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            'ç' | 'Ç'
                | 'ğ'
                | 'Ğ'
                | 'ı'
                | 'İ'
                | 'ö'
                | 'Ö'
                | 'ş'
                | 'Ş'
                | 'ü'
                | 'Ü'
                | 'â'
                | 'Â'
                | 'î'
                | 'Î'
                | 'û'
                | 'Û'
        )
    })
}

#[inline]
fn count_char_edits(a: &str, b: &str) -> f32 {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.len() == bc.len() {
        let diffs = ac.iter().zip(bc.iter()).filter(|(x, y)| x != y).count();
        return diffs as f32;
    }
    // Lightweight Levenshtein for length-changing rewrites (splits, merges, shorthands).
    let m = bc.len();
    let mut dp: Vec<usize> = (0..=m).collect();
    for (i, &ca) in ac.iter().enumerate() {
        let mut prev_diag = dp[0];
        dp[0] = i + 1;
        for (j, &cb) in bc.iter().enumerate() {
            let saved = dp[j + 1];
            let cost = usize::from(ca != cb);
            dp[j + 1] = (saved + 1).min(dp[j] + 1).min(prev_diag + cost);
            prev_diag = saved;
        }
    }
    dp[m] as f32
}

#[inline]
fn casing_adjusted_edits(source: &str, target: &str) -> f32 {
    let src_lo = kucult(source);
    let tgt_lo = kucult(target);
    if src_lo == tgt_lo {
        if source == target { 0.0 } else { 1.0 }
    } else {
        count_char_edits(&src_lo, &tgt_lo).max(1.0)
    }
}

#[inline]
fn circumflex_differs(a: &str, b: &str) -> bool {
    if !has_circumflex(a) && !has_circumflex(b) {
        return false;
    }
    strip_circumflex(a) == strip_circumflex(b) && a != b
}

#[inline]
fn split_apostrophe(s: &str) -> Option<(&str, &str)> {
    let idx = s.find(['\'', '’'])?;
    if idx == 0 {
        return None;
    }
    let ch_len = s[idx..].chars().next()?.len_utf8();
    let stem = &s[..idx];
    let tail = &s[idx + ch_len..];
    if tail.is_empty() {
        None
    } else {
        Some((stem, tail))
    }
}

#[inline]
fn is_tdk_no_quote_proper_root(root_lower: &str) -> bool {
    let plain = sapkasiz(root_lower);
    TDK_NO_QUOTE_PROPER_ROOTS
        .binary_search(&plain.as_str())
        .is_ok()
}

/// Returns `true` when TDK rules forbid inserting an apostrophe on `analysis` (`ProperNoun`).
///
/// Suppresses apostrophe when:
/// - `headword_no_quote` (`ProperHeadwordInfo::no_quote`) is set,
/// - the root itself is a TDK language or lexicalized derivational proper noun (`Türkçe`,
///   `İngilizce`, `Almanca`, `Fransızca`, `Arapça`, `Osmanlıca`, `Osmanlı`, ...), or
/// - the suffix chain starts with a TDK derivational or plural suffix (`-lı/-li/-lu/-lü`,
///   `-lık/-lik/-luk/-lük`, `-cı/-ci/-cu/-cü/-çı/-çi/-çu/-çü`, `-sız/-siz/-suz/-süz`,
///   `-ca/-ce/-ça/-çe`, `-lar/-ler`, `-sal/-sel`, `-laş/-leş`, `-cık/-cik`, `-gil`).
fn should_suppress_apostrophe(headword_no_quote: bool, analysis: &Analysis) -> bool {
    if headword_no_quote || is_tdk_no_quote_proper_root(&analysis.root) {
        return true;
    }
    let Some(first) = analysis.morphemes.iter().find(|m| !m.surface.is_empty()) else {
        return true;
    };
    if matches!(
        first.id,
        MorphemeId::With
            | MorphemeId::Ness
            | MorphemeId::Agt
            | MorphemeId::Without
            | MorphemeId::Equ
            | MorphemeId::Ly
            | MorphemeId::A3pl
            | MorphemeId::Related
            | MorphemeId::Become
            | MorphemeId::Dim
    ) {
        return true;
    }
    let surf_lo = kucult(&first.surface);
    surf_lo.starts_with("gil")
}

/// Returns `true` if `word` is only backed by `Vulgar`-tagged analyses (no clean common parse).
pub(crate) fn is_vulgar_only_surface(analyzer: &Analyzer, word: &str) -> bool {
    let strict = analyzer.analyze_with_mode(word, AnalysisMode::Strict);
    let has_vulgar = strict.iter().any(|a| analyzer.is_vulgar_analysis(a));
    if !has_vulgar {
        return false;
    }
    !strict.iter().any(|a| {
        !analyzer.is_vulgar_analysis(a) && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
    })
}

#[inline]
fn is_model_foreign_keep(model: &NormalizationModel, lower_ascii: &str) -> bool {
    model.is_foreign_keep(lower_ascii)
        || model
            .unigram(lower_ascii)
            .is_some_and(|(_, role)| role.is_foreign_keep())
}

#[derive(Default)]
struct SurfaceMorphInfo {
    is_strict_valid: bool,
    has_common_pos: bool,
    has_proper_pos: bool,
    verified_proper: bool,
    min_morphemes: u8,
    head_root: String,
    head_pos_tag: u8,
}

/// Single-pass `Strict` analysis returning `None` when `word` is vulgar-only (avoiding redundant
/// double `Strict` analyses across `S5`, `S6`, informal rewrites, and OOV typo checks).
fn inspect_strict_non_vulgar(analyzer: &Analyzer, word: &str) -> Option<SurfaceMorphInfo> {
    let analyses = analyzer.analyze_with_mode(word, AnalysisMode::Strict);
    let mut has_vulgar = false;
    let mut info = SurfaceMorphInfo {
        min_morphemes: u8::MAX,
        ..SurfaceMorphInfo::default()
    };
    for a in &analyses {
        if analyzer.is_vulgar_analysis(a) {
            has_vulgar = true;
            continue;
        }
        info.is_strict_valid = true;
        let is_common = !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation);
        let is_proper = a.pos == Pos::ProperNoun;
        info.has_common_pos |= is_common;
        info.has_proper_pos |= is_proper;
        if is_proper && !info.verified_proper {
            info.verified_proper = analyzer
                .proper_headword(&a.root)
                .is_some_and(|h| h.verified);
        }
        let mlen = a.morphemes.len().min(u8::MAX as usize) as u8;
        if mlen < info.min_morphemes || (mlen == info.min_morphemes && is_common) {
            info.min_morphemes = mlen;
            info.head_root.clone_from(&a.root);
            info.head_pos_tag = pos_to_tag(a.pos);
        }
    }
    if has_vulgar && !info.has_common_pos {
        return None;
    }
    Some(info)
}

#[inline]
fn is_mixed_case_token(s: &str) -> bool {
    let mut has_upper = false;
    let mut has_lower = false;
    let mut upper_after_first = false;
    for (idx, c) in s.chars().enumerate() {
        if c.is_uppercase() {
            has_upper = true;
            if idx > 0 {
                upper_after_first = true;
            }
        } else if c.is_lowercase() {
            has_lower = true;
        }
    }
    has_upper && has_lower && upper_after_first
}

/// Lowercases a token for `S0`/`S1` LM lookups, matching `egit_norm`'s exact key normalization:
/// ASCII mixed-case tokens (`OpenAI`, `FastAPI`, `LinkedIn`, `iPhone`) use ASCII lowercase so
/// `'I'` maps to `'i'` instead of Turkish dotless `'ı'`.
#[inline]
pub(crate) fn lm_lower_token(tok: &str) -> String {
    if tok.is_ascii() && is_mixed_case_token(tok) {
        tok.to_ascii_lowercase()
    } else {
        kucult(tok)
    }
}

fn inspect_strict_surface(analyzer: &Analyzer, word: &str) -> SurfaceMorphInfo {
    let analyses = analyzer.analyze_with_mode(word, AnalysisMode::Strict);
    let mut info = SurfaceMorphInfo {
        min_morphemes: u8::MAX,
        ..SurfaceMorphInfo::default()
    };
    for a in &analyses {
        if analyzer.is_vulgar_analysis(a) {
            continue;
        }
        info.is_strict_valid = true;
        let is_common = !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation);
        let is_proper = a.pos == Pos::ProperNoun;
        info.has_common_pos |= is_common;
        info.has_proper_pos |= is_proper;
        if is_proper && !info.verified_proper {
            info.verified_proper = analyzer
                .proper_headword(&a.root)
                .is_some_and(|h| h.verified);
        }
        let mlen = a.morphemes.len().min(u8::MAX as usize) as u8;
        if mlen < info.min_morphemes || (mlen == info.min_morphemes && is_common) {
            info.min_morphemes = mlen;
            info.head_root.clone_from(&a.root);
            info.head_pos_tag = pos_to_tag(a.pos);
        }
    }
    info
}

fn inspect_multi_word_target(analyzer: &Analyzer, words: &[&str]) -> SurfaceMorphInfo {
    let mut combined = SurfaceMorphInfo {
        is_strict_valid: !words.is_empty(),
        has_common_pos: !words.is_empty(),
        has_proper_pos: false,
        verified_proper: false,
        min_morphemes: u8::MAX,
        head_root: String::new(),
        head_pos_tag: 0,
    };
    for &w in words {
        let info = inspect_strict_surface(analyzer, w);
        combined.is_strict_valid &= info.is_strict_valid;
        combined.has_common_pos &= info.has_common_pos;
        combined.has_proper_pos |= info.has_proper_pos;
        combined.verified_proper |= info.verified_proper;
        if !info.head_root.is_empty() {
            combined.head_root = info.head_root;
            combined.head_pos_tag = info.head_pos_tag;
            combined.min_morphemes = combined.min_morphemes.min(info.min_morphemes);
        }
    }
    combined
}

/// Returns the expected Turkish 4-way question clitic vowel (`ı/i/u/ü`) harmonized to the last
/// vowel of `word`, or `None` if `word` contains no vowel.
#[inline]
fn harmonized_question_vowel(word: &str) -> Option<char> {
    let lo = kucult(word);
    for ch in lo.chars().rev() {
        match ch {
            'a' | 'ı' | 'â' => return Some('ı'),
            'e' | 'i' | 'î' => return Some('i'),
            'o' | 'u' | 'û' => return Some('u'),
            'ö' | 'ü' => return Some('ü'),
            _ => {}
        }
    }
    None
}

/// Returns the expected Turkish 2-way vowel (`a/e`) for emphatic `da/de` harmonized to `word`.
#[inline]
fn harmonized_da_de(word: &str) -> Option<&'static str> {
    let lo = kucult(word);
    for ch in lo.chars().rev() {
        match ch {
            'a' | 'ı' | 'o' | 'u' | 'â' | 'û' => return Some("da"),
            'e' | 'i' | 'ö' | 'ü' | 'î' => return Some("de"),
            _ => {}
        }
    }
    None
}

/// Returns `true` if `word` has at least one non-vulgar common-POS (`!ProperNoun && !Abbreviation`)
/// parse under `AnalysisMode::Strict`.
#[inline]
fn has_common_pos_surface(analyzer: &Analyzer, word: &str) -> bool {
    analyzer
        .analyze_with_mode(word, AnalysisMode::Strict)
        .iter()
        .any(|a| {
            !analyzer.is_vulgar_analysis(a) && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
        })
}

/// Returns `true` if a lowercase token ends with a fused Turkish `ki` or question-clitic suffix
/// pattern (`ki`, `mı/mi/mu/mü`, `mısın/misin/musun/müsün`, ...). Used solely to avoid granting
/// unverified Tier-1 corpus-noise protection (`Demekki`, `Varmı`) over valid common-POS clitic splits.
#[inline]
fn looks_like_fused_q_or_ki(lower: &str) -> bool {
    lower.ends_with("ki")
        || lower.ends_with("mı")
        || lower.ends_with("mi")
        || lower.ends_with("mu")
        || lower.ends_with("mü")
        || lower.ends_with("mısın")
        || lower.ends_with("misin")
        || lower.ends_with("musun")
        || lower.ends_with("müsün")
        || lower.ends_with("mıyım")
        || lower.ends_with("miyim")
        || lower.ends_with("muyum")
        || lower.ends_with("müyüm")
        || lower.ends_with("mısınız")
        || lower.ends_with("misiniz")
        || lower.ends_with("musunuz")
        || lower.ends_with("müsünüz")
}

/// Finds the best clean morphological surface for a split left-hand stem (`Strict` preferred,
/// otherwise highest-unigram `Flexible` common-POS candidate).
fn resolve_split_left(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    left_raw: &str,
) -> Option<String> {
    if left_raw.chars().count() < 2 {
        return None;
    }
    let strict = analyzer.analyze_with_mode(left_raw, AnalysisMode::Strict);
    if strict
        .iter()
        .any(|a| !analyzer.is_vulgar_analysis(a) && !matches!(a.pos, Pos::Abbreviation))
    {
        return Some(left_raw.to_owned());
    }
    if !has_ascii_ambiguous_letter(left_raw) {
        return None;
    }
    let flex = analyzer.analyze_with_mode(left_raw, AnalysisMode::Flexible);
    let mut best: Option<(bool, f32, String)> = None;
    for a in &flex {
        if analyzer.is_vulgar_analysis(a) || a.pos == Pos::Abbreviation {
            continue;
        }
        let rendered = analyzer.render_analysis_surface(left_raw, a);
        let common = a.pos != Pos::ProperNoun;
        let lp = model.lm().unigram_logp(&kucult(&rendered));
        let replace = match &best {
            None => true,
            Some((bc, blp, _)) => (common, lp) > (*bc, *blp),
        };
        if replace {
            best = Some((common, lp, rendered));
        }
    }
    best.map(|(_, _, s)| s)
}

#[allow(clippy::too_many_arguments)]
fn make_arc(
    src_start: usize,
    src_end: usize,
    source: &str,
    target: String,
    op: Option<SpanOp>,
    info: SurfaceMorphInfo,
    src_is_strict_valid: bool,
) -> LatticeArc {
    let is_identity = target == source;
    let target_lowers: Vec<String> = target.split_whitespace().map(lm_lower_token).collect();
    let edit_distance = match op {
        None => 0.0,
        Some(SpanOp::ProperCasing | SpanOp::Apostrophe) => casing_adjusted_edits(source, &target),
        _ => count_char_edits(source, &target),
    };
    LatticeArc {
        src_start,
        src_end,
        source: source.to_owned(),
        has_circumflex_diff: circumflex_differs(source, &target),
        target,
        target_lowers,
        head_root: info.head_root,
        head_pos_tag: info.head_pos_tag,
        op: if is_identity { None } else { op },
        is_identity,
        is_morph_valid: info.is_strict_valid,
        is_strict_valid: info.is_strict_valid,
        has_common_pos: info.has_common_pos,
        has_common_twin: info.has_common_pos,
        has_proper_pos: info.has_proper_pos,
        verified_proper: info.verified_proper,
        is_canonical_brand: false,
        from_s6: false,
        from_s5: false,
        is_soft_homograph: false,
        src_is_strict_valid,
        is_oov_harmony: false,
        has_apostrophe_edit: false,
        edit_distance,
        char_harmony_score: 0.0,
        min_morphemes: info.min_morphemes,
        merged_src_bigram_lift: 0.0,
        deasc_s4_margin: 0.0,
    }
}

fn push_or_merge_arc(arcs: &mut Vec<LatticeArc>, cand: LatticeArc) {
    if let Some(existing) = arcs
        .iter_mut()
        .find(|a| a.src_end == cand.src_end && a.target == cand.target)
    {
        existing.is_morph_valid |= cand.is_morph_valid;
        existing.is_strict_valid |= cand.is_strict_valid;
        existing.has_common_pos |= cand.has_common_pos;
        existing.has_common_twin |= cand.has_common_twin;
        existing.has_proper_pos |= cand.has_proper_pos;
        existing.verified_proper |= cand.verified_proper;
        existing.is_canonical_brand |= cand.is_canonical_brand;
        existing.from_s6 |= cand.from_s6;
        existing.from_s5 |= cand.from_s5;
        existing.has_apostrophe_edit |= cand.has_apostrophe_edit;
        if cand.op == Some(SpanOp::Deascii)
            && (existing.op == Some(SpanOp::Deascii) || existing.deasc_s4_margin == 0.0)
            && cand.deasc_s4_margin > existing.deasc_s4_margin
        {
            existing.deasc_s4_margin = cand.deasc_s4_margin;
        }
        if cand.min_morphemes < existing.min_morphemes {
            existing.min_morphemes = cand.min_morphemes;
            existing.head_root = cand.head_root;
            existing.head_pos_tag = cand.head_pos_tag;
        }
        // Prefer more specific op over generic Typo / Deascii when merging duplicate targets.
        if !existing.is_identity {
            let prefer_new = matches!(
                (existing.op, cand.op),
                (
                    Some(SpanOp::Typo | SpanOp::Deascii),
                    Some(
                        SpanOp::Apostrophe
                            | SpanOp::ProperCasing
                            | SpanOp::Split
                            | SpanOp::Merge
                            | SpanOp::Shorthand
                            | SpanOp::Elongation
                            | SpanOp::InformalVerb
                    )
                ) | (Some(SpanOp::ProperCasing), Some(SpanOp::Apostrophe))
            );
            if prefer_new {
                existing.op = cand.op;
                existing.edit_distance = existing.edit_distance.min(cand.edit_distance);
            }
        }
        return;
    }
    arcs.push(cand);
}

/// Generates proper-noun TitleCase / ALL-CAPS and apostrophe-restored candidates from a set of
/// morphological analyses on `surface`.
#[allow(clippy::too_many_arguments)]
fn add_proper_noun_arcs(
    arcs: &mut Vec<LatticeArc>,
    analyzer: &Analyzer,
    model: &NormalizationModel,
    src_idx: usize,
    orig_surface: &str,
    work_surface: &str,
    analyses: &[Analysis],
    has_any_common_pos: bool,
    src_is_strict_valid: bool,
    opts: &NormalizeOptions,
) {
    if !opts.restore_casing && !opts.restore_apostrophe {
        return;
    }
    let orig_all_upper = orig_surface.chars().filter(|c| c.is_alphabetic()).count() >= 2
        && is_all_uppercase(orig_surface);
    let orig_is_title = is_title_case(orig_surface);
    let already_has_apos = orig_surface.contains(['\'', '’']);
    let has_uninflected_proper = analyses.iter().any(|a| {
        a.pos == Pos::ProperNoun && !analyzer.is_vulgar_analysis(a) && a.morphemes.is_empty()
    });

    for a in analyses {
        if a.pos != Pos::ProperNoun || analyzer.is_vulgar_analysis(a) {
            continue;
        }
        let Some(head) = analyzer.proper_headword(&a.root) else {
            continue;
        };

        // Guard common+proper homographs (e.g., "deniz", "gül", "barış", "kitap", "ocak", "dünya",
        // "pazar", "ağrı"):
        // 1. Unverified Tier-1 (`proper-from-corpus.dict`) common+proper homographs (`Kitap`,
        //    `Ocak`, `Işık`, `Toprak`) NEVER bypass the common-noun guard, even in TitleCase or
        //    ALL-CAPS, unless `is_tdk_lang` or `s0_favors_title`.
        // 2. For verified common+proper / overwhelmingly-lowercase homographs (`Ağrı`, `Aydın`,
        //    `Dünya`, `Pazar`), ONLY explicit TitleCase (`orig_is_title`) is a proper-noun casing
        //    cue — ALL-CAPS (`DÜNYADA`, `PAZARDA`, `AĞRIDA`) is treated like lowercase.
        let is_tdk_lang = is_tdk_no_quote_proper_root(&a.root);
        let orig_lower = lm_lower_token(orig_surface);
        let surface_overwhelmingly_lower = model
            .unigram(&orig_lower)
            .is_some_and(|(_, role)| role.lower_bucket() > role.title_bucket().saturating_add(3));
        if has_any_common_pos && surface_overwhelmingly_lower && !orig_is_title && !is_tdk_lang {
            continue;
        }
        let s0_favors_title = model.unigram(&a.root).is_some_and(|(_, role)| {
            role.title_bucket() >= role.lower_bucket().saturating_add(3)
                || role.is_apostrophe_proper()
        });
        let s0_overwhelmingly_lower = model
            .unigram(&a.root)
            .is_some_and(|(_, role)| role.lower_bucket() > role.title_bucket().saturating_add(3));
        if has_any_common_pos && !head.verified && !is_tdk_lang && !s0_favors_title {
            continue;
        }
        if !head.verified
            && !orig_is_title
            && !orig_all_upper
            && !is_tdk_lang
            && model
                .unigram(&orig_lower)
                .is_some_and(|(_, role)| role.lower_bucket() > role.title_bucket())
        {
            continue;
        }
        if s0_overwhelmingly_lower && !orig_is_title && !is_tdk_lang {
            continue;
        }
        // Lowercase tokens that already have a valid common-POS parse (`çakmaktı`, `denizde`)
        // must NOT be converted into capitalized surname proper nouns (`Çakmak'tı`, `Deniz'de`).
        if has_any_common_pos && !orig_is_title && !is_tdk_lang {
            continue;
        }

        let rendered = analyzer.render_analysis_surface(work_surface, a);
        // Protect valid common-POS words (`Cebimin` = `cep+im+in`) from diacritic-changing proper
        // surname rewrites (`Çebi'min`).
        if has_any_common_pos
            && !already_has_apos
            && !is_tdk_lang
            && kucult(&rendered) != orig_lower
        {
            continue;
        }
        let suffix_str: String = a.morphemes.iter().map(|m| m.surface.as_str()).collect();
        let has_suffix = !suffix_str.is_empty();
        let suppress_apos = should_suppress_apostrophe(head.no_quote, a);

        // 1. Build canonical stem casing prefix for non-apostrophe rendering.
        let apply_canonical_prefix = |base: &str| -> String {
            if !opts.restore_casing {
                return base.to_owned();
            }
            if orig_all_upper {
                return tr_upper(base);
            }
            let mut b_chars = base.chars();
            let mut out = String::with_capacity(base.len() + 2);
            if let Some(first_canon) = head.canonical.chars().next()
                && b_chars.next().is_some()
            {
                out.push(first_canon);
                out.push_str(b_chars.as_str());
                return out;
            }
            base.to_owned()
        };

        // 2. If inflectional suffix is present, no exact uninflected ProperNoun headword already
        //    matches (protecting `Nevada` vs `Neva+da`), and apostrophe is allowed (TDK rules),
        //    emit apostrophe form. Guard against unverified Tier-1 `P2sg` (`-n-`) false splits on
        //    foreign names or lowercase common nouns (`Georgiana` → `Georgia'na`, `şilinden` → `Şili'nden`).
        let unverified_p2sg_false_split = !already_has_apos
            && !head.verified
            && a.morphemes
                .iter()
                .find(|m| !m.surface.is_empty())
                .is_some_and(|m| m.id == MorphemeId::P2sg);
        if opts.restore_apostrophe
            && has_suffix
            && !suppress_apos
            && !has_uninflected_proper
            && !unverified_p2sg_false_split
        {
            let target = if already_has_apos {
                if opts.restore_casing {
                    let stem_part = if orig_all_upper {
                        tr_upper(&head.canonical)
                    } else {
                        head.canonical.clone()
                    };
                    let tail_part = if orig_all_upper {
                        tr_upper(&suffix_str)
                    } else {
                        suffix_str.clone()
                    };
                    format!("{stem_part}'{tail_part}")
                } else {
                    rendered.clone()
                }
            } else {
                let stem_part = if opts.restore_casing {
                    if orig_all_upper {
                        tr_upper(&head.canonical)
                    } else {
                        head.canonical.clone()
                    }
                } else {
                    let suffix_chars = suffix_str.chars().count();
                    let rendered_chars = rendered.chars().count();
                    let stem_chars = rendered_chars.saturating_sub(suffix_chars);
                    let split_byte = rendered
                        .char_indices()
                        .nth(stem_chars)
                        .map_or(rendered.len(), |(b, _)| b);
                    rendered[..split_byte].to_owned()
                };
                let tail_part = if orig_all_upper {
                    tr_upper(&suffix_str)
                } else {
                    suffix_str.clone()
                };
                format!("{stem_part}'{tail_part}")
            };

            if target != orig_surface {
                let mut info = SurfaceMorphInfo {
                    is_strict_valid: true,
                    has_common_pos: false,
                    has_proper_pos: true,
                    verified_proper: head.verified,
                    min_morphemes: a.morphemes.len().min(u8::MAX as usize) as u8,
                    head_root: a.root.clone(),
                    head_pos_tag: pos_to_tag(Pos::ProperNoun),
                };
                // If word is already inflected with apostrophe, validate clean strict parse.
                if !already_has_apos {
                    info.is_strict_valid = true;
                }
                let mut arc = make_arc(
                    src_idx,
                    src_idx + 1,
                    orig_surface,
                    target,
                    Some(if already_has_apos {
                        SpanOp::ProperCasing
                    } else {
                        SpanOp::Apostrophe
                    }),
                    info,
                    src_is_strict_valid,
                );
                arc.has_apostrophe_edit = !already_has_apos;
                arc.has_common_twin = has_any_common_pos;
                push_or_merge_arc(arcs, arc);
            }
        }

        // 3. Emit non-apostrophe canonical-cased form when:
        //    - uninflected (`!has_suffix`), OR
        //    - apostrophe is suppressed by `NoQuote` / TDK derivational rules (`Türkçede`, `Ankaralı`), OR
        //    - `opts.restore_apostrophe` is disabled while `opts.restore_casing` is enabled.
        if opts.restore_casing && (!has_suffix || suppress_apos || !opts.restore_apostrophe) {
            let target = if !has_suffix {
                if orig_all_upper {
                    tr_upper(&head.canonical)
                } else {
                    head.canonical.clone()
                }
            } else {
                apply_canonical_prefix(&rendered)
            };
            if target != orig_surface {
                let info = SurfaceMorphInfo {
                    is_strict_valid: true,
                    has_common_pos: false,
                    has_proper_pos: true,
                    verified_proper: head.verified,
                    min_morphemes: a.morphemes.len().min(u8::MAX as usize) as u8,
                    head_root: a.root.clone(),
                    head_pos_tag: pos_to_tag(Pos::ProperNoun),
                };
                let mut arc = make_arc(
                    src_idx,
                    src_idx + 1,
                    orig_surface,
                    target,
                    Some(SpanOp::ProperCasing),
                    info,
                    src_is_strict_valid,
                );
                arc.has_common_twin = has_any_common_pos;
                push_or_merge_arc(arcs, arc);
            }
        }
    }
}

/// Generates productive Turkish question-clitic (`mı/mi/mu/mü` + inflections), emphatic `da/de`,
/// and conjunction `ki` `1→2` split arcs for `tok_text`.
///
/// - `src_blocks_da_de_split`: `true` whenever `tok_text` (or a deasciified form) has ANY valid
///   morphological parse (including Tier-1 `proper-from-corpus.dict` proper nouns like `Nevada`,
///   `NEVADA`, `Berlinde`, `BERLİNDE`), gating `da/de` splits by `S1` lift + `split_valid_src_penalty`
///   and requiring a common-POS left stem.
/// - `src_blocks_q_or_ki_split`: `true` only for common-POS or Tier-2 verified proper nouns,
///   allowing fused `ki` / question-clitic splits through noisy Tier-1 corpus entries (`Demekki`,
///   `Varmı`) when the left stem has a valid common-POS `Strict` parse.
///
/// Returns `true` if a high-confidence OOV clitic split was added (allowing OOV typo DFS to be
/// skipped on cleanly split clitic forms like `"kaşırmısın"` → `"kaşır mısın"`).
#[allow(clippy::too_many_arguments)]
fn add_clitic_split_arcs(
    arcs: &mut Vec<LatticeArc>,
    analyzer: &Analyzer,
    model: &NormalizationModel,
    src_idx: usize,
    tok_text: &str,
    tok_lower: &str,
    src_blocks_da_de_split: bool,
    src_blocks_q_or_ki_split: bool,
) -> bool {
    let char_len = tok_text.chars().count();
    if char_len < 4 || tok_text.contains(['\'', '’']) {
        return false;
    }
    let tier1_only_src = src_blocks_da_de_split && !src_blocks_q_or_ki_split;
    let mut added_oov_clitic = false;

    // 1. Productive question clitic (`mı/mi/mu/mü` + person/tense endings) — OOV or Tier-1 noise only.
    if !src_blocks_q_or_ki_split {
        let mut char_byte_offsets: Vec<usize> = tok_text.char_indices().map(|(b, _)| b).collect();
        char_byte_offsets.push(tok_text.len());
        let min_split_chars = 2usize;
        let max_tail_chars = 9usize;
        for (split_c, &byte_pos) in char_byte_offsets
            .iter()
            .enumerate()
            .take(char_len.saturating_sub(2) + 1)
            .skip(min_split_chars)
        {
            let tail_c = char_len - split_c;
            if tail_c > max_tail_chars {
                continue;
            }
            let left_raw = &tok_text[..byte_pos];
            let right_raw = &tok_text[byte_pos..];
            let Some(first_r) = right_raw.chars().next() else {
                continue;
            };
            if !matches!(first_r, 'm' | 'M') {
                continue;
            }
            let q_analyses = analyzer.analyze_with_mode(right_raw, AnalysisMode::Flexible);
            if !q_analyses.iter().any(|a| a.pos == Pos::Question) {
                continue;
            }
            let Some(left_surf) = resolve_split_left(analyzer, model, left_raw) else {
                continue;
            };
            if tier1_only_src && !has_common_pos_surface(analyzer, &left_surf) {
                continue;
            }
            let Some(exp_v) = harmonized_question_vowel(&left_surf) else {
                continue;
            };
            let mut best_right: Option<String> = None;
            for qa in &q_analyses {
                if qa.pos != Pos::Question || analyzer.is_vulgar_analysis(qa) {
                    continue;
                }
                let rendered_r = analyzer.render_analysis_surface(right_raw, qa);
                let r_lo = kucult(&rendered_r);
                let mut r_chars = r_lo.chars();
                if r_chars.next() == Some('m') && r_chars.next() == Some(exp_v) {
                    let strict_q = analyzer.analyze_with_mode(&rendered_r, AnalysisMode::Strict);
                    if strict_q.iter().any(|a| a.pos == Pos::Question) {
                        best_right = Some(rendered_r);
                        break;
                    }
                }
            }
            if let Some(right_surf) = best_right {
                let target = format!("{left_surf} {right_surf}");
                let info = inspect_multi_word_target(analyzer, &[&left_surf, &right_surf]);
                let arc = make_arc(
                    src_idx,
                    src_idx + 1,
                    tok_text,
                    target,
                    Some(SpanOp::Split),
                    info,
                    src_blocks_q_or_ki_split,
                );
                push_or_merge_arc(arcs, arc);
                added_oov_clitic = true;
            }
        }
    }

    // 2. Emphatic `da/de` split:
    //    - Always allowed when fused form is OOV (e.g., `gelsede` → `gelse de`, `olsada` → `olsa da`).
    //    - When fused form has ANY valid morphological parse (including Tier-1 proper nouns like
    //      `Nevada`, `NEVADA`, `Berlinde`, `BERLİNDE`), require a common-POS left stem AND
    //      strictly positive `S1` lift `(left, da/de)`, AND apply `split_valid_src_penalty` (`-4.50`).
    if tok_lower.ends_with("da") || tok_lower.ends_with("de") {
        let suffix_bytes = 2usize; // "da" and "de" are 2 ASCII bytes
        if tok_text.len() > suffix_bytes && tok_text.is_char_boundary(tok_text.len() - suffix_bytes)
        {
            let left_raw = &tok_text[..tok_text.len() - suffix_bytes];
            let right_raw = &tok_text[tok_text.len() - suffix_bytes..];
            let right_lo = kucult(right_raw);
            let skip_fast = src_blocks_da_de_split
                && !has_ascii_ambiguous_letter(left_raw)
                && model.bigram_lift(&kucult(left_raw), &right_lo) <= 0.0;
            if !skip_fast
                && let Some(left_surf) = resolve_split_left(analyzer, model, left_raw)
                && harmonized_da_de(&left_surf) == Some(right_lo.as_str())
                && (!src_blocks_da_de_split || has_common_pos_surface(analyzer, &left_surf))
            {
                let left_lo = kucult(&left_surf);
                let allow_split =
                    !src_blocks_da_de_split || model.bigram_lift(&left_lo, &right_lo) > 0.0;
                if allow_split {
                    let target = format!("{left_surf} {right_raw}");
                    let info = inspect_multi_word_target(analyzer, &[&left_surf, right_raw]);
                    let arc = make_arc(
                        src_idx,
                        src_idx + 1,
                        tok_text,
                        target,
                        Some(SpanOp::Split),
                        info,
                        src_blocks_da_de_split,
                    );
                    push_or_merge_arc(arcs, arc);
                    if !src_blocks_da_de_split {
                        added_oov_clitic = true;
                    }
                }
            }
        }
    }

    // 3. Conjunction `ki` split (OOV or noisy Tier-1 fused forms with common-POS left stem, e.g.,
    //    `demekki`, `iyiki`, `anladımki`, `DEMEKKİ`, `GELDİKİ`; never splitting lexicalized Strict
    //    words like `halbuki`, `oysaki`, `mademki`, `belki`, `sanki`). Compute split boundary by
    //    char index because uppercase Turkish `'İ'` (`U+0130`) is 2 UTF-8 bytes (`"Kİ"` is 3 bytes).
    if !src_blocks_q_or_ki_split
        && tok_lower.ends_with("ki")
        && let Some((split_byte, _)) = tok_text.char_indices().rev().nth(1)
        && split_byte > 0
    {
        let left_raw = &tok_text[..split_byte];
        let right_raw = &tok_text[split_byte..];
        if let Some(left_surf) = resolve_split_left(analyzer, model, left_raw)
            && (!tier1_only_src || has_common_pos_surface(analyzer, &left_surf))
        {
            let target = format!("{left_surf} {right_raw}");
            let info = inspect_multi_word_target(analyzer, &[&left_surf, right_raw]);
            let arc = make_arc(
                src_idx,
                src_idx + 1,
                tok_text,
                target,
                Some(SpanOp::Split),
                info,
                src_blocks_q_or_ki_split,
            );
            push_or_merge_arc(arcs, arc);
            added_oov_clitic = true;
        }
    }

    added_oov_clitic
}

/// Resolves one half of a bounded OOV `1→2` `S0+S0` split (`left` or `right`), requiring clean
/// non-vulgar morphological validity (common POS or verified Tier-2 proper noun) AND explicit `S0`
/// unigram attestation. Two-character halves additionally require `uni_norm >= 0.30` so obscure
/// 2-letter stems do not create false splits on typos.
fn resolve_s0_split_part(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    raw: &str,
) -> Option<(String, String, f32)> {
    let chars = raw.chars().count();
    if chars < 2 {
        return None;
    }
    let hdr = model.header();
    let uni_span = (hdr.uni_logp_max - hdr.uni_logp_min).max(1.0);
    let min_norm_for_len = if chars == 2 { 0.30 } else { 0.0 };
    let has_ambig = has_ascii_ambiguous_letter(raw);
    let raw_lo = lm_lower_token(raw);

    if !has_ambig {
        let (lp, _) = model.unigram(&raw_lo)?;
        if ((lp - hdr.uni_logp_min) / uni_span) < min_norm_for_len {
            return None;
        }
        let strict = analyzer.analyze_with_mode(raw, AnalysisMode::Strict);
        let ok = strict.iter().any(|a| {
            !analyzer.is_vulgar_analysis(a)
                && (!matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                    || (a.pos == Pos::ProperNoun
                        && analyzer
                            .proper_headword(&a.root)
                            .is_some_and(|h| h.verified)))
        });
        return ok.then_some((raw.to_owned(), raw_lo, lp));
    }

    // `Flexible` is a superset of `Strict`, so a single pass captures both exact surfaces and
    // diacritic-restored halves (`cokguzel` → `çok güzel`, `iyiaksamlar` → `iyi akşamlar`).
    let flex = analyzer.analyze_with_mode(raw, AnalysisMode::Flexible);
    let mut best: Option<(bool, f32, String, String)> = None;
    for a in &flex {
        if analyzer.is_vulgar_analysis(a) || a.pos == Pos::Abbreviation {
            continue;
        }
        let is_common = a.pos != Pos::ProperNoun;
        if !is_common
            && !analyzer
                .proper_headword(&a.root)
                .is_some_and(|h| h.verified)
        {
            continue;
        }
        let rendered = analyzer.render_analysis_surface(raw, a);
        let lo = lm_lower_token(&rendered);
        let Some((lp, _)) = model.unigram(&lo) else {
            continue;
        };
        if ((lp - hdr.uni_logp_min) / uni_span) < min_norm_for_len {
            continue;
        }
        let replace = match &best {
            None => true,
            Some((bc, blp, _, _)) => (is_common, lp) > (*bc, *blp),
        };
        if replace {
            best = Some((is_common, lp, rendered, lo));
        }
    }
    best.map(|(_, lp, surf, lo)| (surf, lo, lp))
}

/// Bounded OOV-only `1→2` `S0+S0` split generator (Spec §5.3): scans interior split points
/// (`left_chars >= 2 && right_chars >= 2`) of an OOV token (`4..=24` chars for lowercase high-PMI
/// pairs, `6..=24` chars otherwise) that is not already a well-attested `S0` word, keeping only
/// pairs where both halves resolve cleanly via morphology AND appear in `S0`.
/// - On capitalized/TitleCase tokens, requires strong `S1` lift (`bi_lift > 0.5`) so formal proper
///   names and loanwords on `TrMor` are never falsely split.
/// - On `4–5` char lowercase OOV tokens, requires high-PMI `S1` lift (`bi_lift > 1.5`) and strong
///   `S0` support (`>= 0.35`) on both halves.
/// - Returns `true` iff a high-confidence split (`bi_lift > 1.0`) was added so speculative splits
///   do not suppress OOV typo recovery.
fn add_oov_s0_split_arcs(
    arcs: &mut Vec<LatticeArc>,
    analyzer: &Analyzer,
    model: &NormalizationModel,
    src_idx: usize,
    tok_text: &str,
    tok_lower: &str,
    src_is_strict_valid: bool,
) -> bool {
    let char_len = tok_text.chars().count();
    let is_capitalized = starts_uppercase(tok_text);
    let min_len = if is_capitalized { 6 } else { 4 };
    if !(min_len..=24).contains(&char_len) || tok_text.contains(['\'', '’']) {
        return false;
    }
    // Protect real OOV-from-KKL2 words/loanwords that are already attested in S0 (`fiziken`).
    let hdr = model.header();
    let uni_span = (hdr.uni_logp_max - hdr.uni_logp_min).max(1.0);
    if model
        .unigram(tok_lower)
        .is_some_and(|(lp, _)| ((lp - hdr.uni_logp_min) / uni_span) >= 0.20)
    {
        return false;
    }

    let mut char_byte_offsets: Vec<usize> = tok_text.char_indices().map(|(b, _)| b).collect();
    char_byte_offsets.push(tok_text.len());

    let mut pairs: Vec<(f32, f32, String, String)> = Vec::new();
    for (split_c, &byte_pos) in char_byte_offsets
        .iter()
        .enumerate()
        .take(char_len - 1)
        .skip(2)
    {
        let left_c = split_c;
        let right_c = char_len - split_c;
        let left_raw = &tok_text[..byte_pos];
        let right_raw = &tok_text[byte_pos..];
        let Some((left_surf, left_lo, lp_l)) = resolve_s0_split_part(analyzer, model, left_raw)
        else {
            continue;
        };
        let Some((right_surf, right_lo, lp_r)) = resolve_s0_split_part(analyzer, model, right_raw)
        else {
            continue;
        };
        let bi_lift = model.bigram_lift(&left_lo, &right_lo);
        let l_norm = ((lp_l - hdr.uni_logp_min) / uni_span).clamp(0.0, 1.0);
        let r_norm = ((lp_r - hdr.uni_logp_min) / uni_span).clamp(0.0, 1.0);
        let qualifies = if is_capitalized {
            bi_lift > 0.5
        } else if char_len < 6 {
            bi_lift > 1.5 && l_norm >= 0.35 && r_norm >= 0.35
        } else {
            bi_lift > -0.25 || (left_c >= 3 && right_c >= 3 && l_norm >= 0.35 && r_norm >= 0.35)
        };
        if !qualifies {
            continue;
        }
        pairs.push((lp_l + lp_r + bi_lift, bi_lift, left_surf, right_surf));
    }

    if pairs.is_empty() {
        return false;
    }

    pairs.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });
    pairs.dedup_by(|a, b| a.2 == b.2 && a.3 == b.3);

    let mut added_strong = false;
    for (_, bi_lift, left_surf, right_surf) in pairs.into_iter().take(MAX_OOV_S0_SPLITS) {
        if bi_lift > 1.0 {
            added_strong = true;
        }
        let target = format!("{left_surf} {right_surf}");
        let info = inspect_multi_word_target(analyzer, &[&left_surf, &right_surf]);
        let arc = make_arc(
            src_idx,
            src_idx + 1,
            tok_text,
            target,
            Some(SpanOp::Split),
            info,
            src_is_strict_valid,
        );
        push_or_merge_arc(arcs, arc);
    }
    added_strong
}

/// Checks whether the raw source gap between `left` and `right` is pure horizontal whitespace
/// (`" "` or `"\t"`), ensuring merges never cross newlines, punctuation, or protected spans.
#[inline]
fn is_horizontal_space_gap(
    text: &str,
    left: ProtectedToken<'_>,
    right: ProtectedToken<'_>,
) -> bool {
    let Some(gap) = text.get(left.end..right.start) else {
        return false;
    };
    !gap.is_empty() && gap.bytes().all(|b| b == b' ' || b == b'\t')
}

/// Generates `2→1` and `3→1` merge arcs starting at `i` within `seg_tokens`.
fn add_merge_arcs(
    arcs: &mut Vec<LatticeArc>,
    analyzer: &Analyzer,
    model: &NormalizationModel,
    seg_tokens: &[ProtectedToken<'_>],
    best_single_lowers: &[String],
    text: Option<&str>,
    i: usize,
) {
    if i + 1 >= seg_tokens.len() {
        return;
    }
    let t0 = seg_tokens[i];
    let t1 = seg_tokens[i + 1];
    if t0.class != TokenClass::Word || t1.class != TokenClass::Word {
        return;
    }
    if let Some(full_text) = text
        && !is_horizontal_space_gap(full_text, t0, t1)
    {
        return;
    }

    let src2 = match text {
        Some(full_text) => full_text
            .get(t0.start..t1.end)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{} {}", t0.text, t1.text)),
        None => format!("{} {}", t0.text, t1.text),
    };
    let l0_raw = lm_lower_token(t0.text);
    let l1_raw = lm_lower_token(t1.text);
    let l0_best = best_single_lowers
        .get(i)
        .map_or(l0_raw.as_str(), String::as_str);
    let l1_best = best_single_lowers
        .get(i + 1)
        .map_or(l1_raw.as_str(), String::as_str);
    let src_bi_lift = model.bigram_lift(l0_best, l1_best);

    // 1. S6 explicit merge table (check raw lowers first, then best deasciified lowers).
    let s6_hit = model
        .lookup_merge(&l0_raw, &l1_raw)
        .or_else(|| model.lookup_merge(l0_best, l1_best));
    if let Some(merged_lo) = s6_hit
        && !merged_lo.contains(char::is_whitespace)
        && merged_lo != l0_raw
        && merged_lo != l1_raw
        && !is_vulgar_only_surface(analyzer, merged_lo)
    {
        let target = apply_case_like(t0.text, merged_lo);
        let info = inspect_strict_surface(analyzer, &target);
        let mut arc = make_arc(i, i + 2, &src2, target, Some(SpanOp::Merge), info, true);
        arc.from_s6 = true;
        arc.merged_src_bigram_lift = src_bi_lift;
        push_or_merge_arc(arcs, arc);
    }

    // 2. KKL2-verified compound merge (`concat` must be a single non-proper common lexeme whose
    //    root is strictly longer than `l0_best`, preventing false stem+suffix merges like "ev de").
    //    Check `model.unigram(&concat)` FIRST (O(1) radix lookup) to skip 99%+ of non-compounds
    //    without paying for two `Strict` morphological analyses on every adjacent word pair.
    let l0_chars = l0_best.chars().count();
    let l1_chars = l1_best.chars().count();
    let is_clitic_or_case = matches!(
        l1_best,
        "de" | "da" | "ki" | "mi" | "mı" | "mu" | "mü" | "la" | "le" | "ta" | "te"
    );
    if l0_chars >= 2 && l1_chars >= 2 && !is_clitic_or_case {
        let concat = format!("{l0_best}{l1_best}");
        if model.unigram(&concat).is_some() {
            let strict = analyzer.analyze_with_mode(&concat, AnalysisMode::Strict);
            let is_true_compound = strict.iter().any(|a| {
                !analyzer.is_vulgar_analysis(a)
                    && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                    && a.root.chars().count() > l0_chars
            });
            if is_true_compound {
                let target = apply_case_like(t0.text, &concat);
                let info = inspect_strict_surface(analyzer, &target);
                let mut arc = make_arc(i, i + 2, &src2, target, Some(SpanOp::Merge), info, true);
                arc.merged_src_bigram_lift = src_bi_lift;
                push_or_merge_arc(arcs, arc);
            }
        }
    }

    // 3. `3→1` compound merge (`span_len = 3`) when three adjacent words form a single KKL2 lexeme
    //    (e.g., space-broken compound `"yardım sever lik"` → `"yardımseverlik"`).
    if i + 2 < seg_tokens.len() {
        let t2 = seg_tokens[i + 2];
        if t2.class == TokenClass::Word
            && text.is_none_or(|full_text| is_horizontal_space_gap(full_text, t1, t2))
        {
            let l2_raw = lm_lower_token(t2.text);
            let l2_best = best_single_lowers
                .get(i + 2)
                .map_or(l2_raw.as_str(), String::as_str);
            if l0_chars >= 2 && l1_chars >= 2 && !l2_best.is_empty() {
                let concat3 = format!("{l0_best}{l1_best}{l2_best}");
                let uni_ok = model.header().unigram_count == 0 || model.unigram(&concat3).is_some();
                if uni_ok {
                    let strict3 = analyzer.analyze_with_mode(&concat3, AnalysisMode::Strict);
                    let is_true_compound3 = strict3.iter().any(|a| {
                        !analyzer.is_vulgar_analysis(a)
                            && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                            && a.root.chars().count() > l0_chars + l1_chars
                    });
                    if is_true_compound3 {
                        let src3 = match text {
                            Some(full_text) => full_text
                                .get(t0.start..t2.end)
                                .map(str::to_owned)
                                .unwrap_or_else(|| format!("{} {} {}", t0.text, t1.text, t2.text)),
                            None => format!("{} {} {}", t0.text, t1.text, t2.text),
                        };
                        let target = apply_case_like(t0.text, &concat3);
                        let info = inspect_strict_surface(analyzer, &target);
                        let mut arc =
                            make_arc(i, i + 3, &src3, target, Some(SpanOp::Merge), info, true);
                        arc.merged_src_bigram_lift =
                            0.5 * (src_bi_lift + model.bigram_lift(l1_best, l2_best));
                        push_or_merge_arc(arcs, arc);
                    }
                }
            }
        }
    }
}

/// Returns `true` when `ascii_katla(source)` is a subsequence of `ascii_katla(target)` whose
/// only omitted characters are ASCII vowels (`a, e, i, o, u`) or deduplicated geminate consonants
/// (e.g., `tskr` -> `teşekkür`), indicating a genuine vowel-drop match.
pub(crate) fn is_pure_vowel_drop(source: &str, target: &str) -> bool {
    let s = ascii_katla(source);
    let t = ascii_katla(target);
    if t.len() <= s.len() {
        return false;
    }
    let mut s_it = s.bytes().peekable();
    let mut prev_matched_cons: Option<u8> = None;
    for tb in t.bytes() {
        if s_it.peek() == Some(&tb) {
            let _ = s_it.next();
            if !matches!(tb, b'a' | b'e' | b'i' | b'o' | b'u') {
                prev_matched_cons = Some(tb);
            }
        } else if matches!(tb, b'a' | b'e' | b'i' | b'o' | b'u') {
            // Omitted vowel recovered.
        } else if prev_matched_cons == Some(tb) {
            // Deduplicated geminate consonant recovered.
        } else {
            return false;
        }
    }
    s_it.next().is_none()
}

/// Returns `true` when `lower_ascii` exhibits strong English/foreign orthographic cues that do not
/// occur in native Turkish spelling.
#[inline]
fn has_foreign_ortho_shape(lower_ascii: &str) -> bool {
    const PATTERNS: &[&str] = &[
        "sh", "ch", "th", "ph", "ck", "gh", "wh", "qu", "oo", "ee", "tion", "ment", "ness", "ing",
        "able", "ible", "ious",
    ];
    PATTERNS.iter().any(|p| lower_ascii.contains(p))
}

/// Checks whether `cand` repairs a single `q`/`w`/`x` typo in `src`:
/// - On pure-ASCII lowercase inputs, requires same char length and a single Turkish Q-keyboard
///   neighbor substitution (`q↔a/w/s`, `w↔q/a/s/e`, `x↔z/s/d/c`).
/// - On inputs that already contain explicit Turkish diacritics (`güzxl` → `güzel`), requires same
///   char length and a single substitution at the `q`/`w`/`x` character position.
fn is_qwx_qkey_single_edit(src: &str, cand: &str) -> bool {
    let has_tr_diac = has_explicit_turkish_diacritic(src);
    let mut isrc = src.chars();
    let mut icnd = cand.chars();
    let mut diffs = 0usize;
    loop {
        match (isrc.next(), icnd.next()) {
            (Some(sc), Some(cc)) => {
                if sc != cc {
                    diffs += 1;
                    if diffs > 1 {
                        return false;
                    }
                    let sc_lo = sc.to_ascii_lowercase();
                    let cc_lo = cc.to_ascii_lowercase();
                    if has_tr_diac {
                        if !matches!(sc_lo, 'q' | 'w' | 'x') {
                            return false;
                        }
                    } else {
                        let qkey_ok = matches!(
                            (sc_lo, cc_lo),
                            ('q', 'a' | 'w' | 's')
                                | ('w', 'q' | 'a' | 's' | 'e')
                                | ('x', 'z' | 's' | 'd' | 'c')
                        );
                        if !qkey_ok {
                            return false;
                        }
                    }
                }
            }
            (None, None) => return diffs == 1,
            _ => return false,
        }
    }
}

/// Returns normalized `S0` unigram support in `[0.0, 1.0]` for `word` (falling back to the stem
/// before an apostrophe).
#[inline]
fn s0_surface_norm(model: &NormalizationModel, word_lower: &str) -> f32 {
    let hdr = model.header();
    let span = (hdr.uni_logp_max - hdr.uni_logp_min).max(1.0);
    model
        .unigram(word_lower)
        .or_else(|| split_apostrophe(word_lower).and_then(|(stem, _)| model.unigram(stem)))
        .map_or(0.0, |(lp, _)| {
            ((lp - hdr.uni_logp_min) / span).clamp(0.0, 1.0)
        })
}

/// Core Semi-Markov lattice builder shared identically by inference and `train-hooks` training.
fn build_segment_lattice_inner(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    seg_tokens: &[ProtectedToken<'_>],
    text: Option<&str>,
    opts: &NormalizeOptions,
) -> Vec<Vec<LatticeArc>> {
    let n = seg_tokens.len();
    let mut lattice: Vec<Vec<LatticeArc>> = Vec::with_capacity(n);
    let mut best_single_lowers: Vec<String> = Vec::with_capacity(n);

    let deasc_opts = DeasciifyOptions {
        circumflex: opts.circumflex,
        preserve_foreign: opts.preserve_foreign,
        known_words_only: false,
    };
    let sent_has_diacritics = seg_tokens
        .iter()
        .any(|t| t.class == TokenClass::Word && has_any_turkish_letter(t.text));
    let sent_has_lowercase = seg_tokens
        .iter()
        .any(|t| t.class == TokenClass::Word && t.text.chars().any(char::is_lowercase));
    let raw_word_lowers: Vec<String> = seg_tokens
        .iter()
        .map(|t| {
            if t.class == TokenClass::Word {
                lm_lower_token(t.text)
            } else {
                String::new()
            }
        })
        .collect();
    let mut next_word_at: Vec<Option<usize>> = vec![None; n + 1];
    let mut last_word: Option<usize> = None;
    for idx in (0..n).rev() {
        if seg_tokens[idx].class == TokenClass::Word {
            last_word = Some(idx);
        }
        next_word_at[idx] = last_word;
    }

    // Pass 1: Build all `1→1`, `1→2`, and `1→3` arcs per token position.
    for (i, &tok) in seg_tokens.iter().enumerate() {
        if tok.class == TokenClass::Protected {
            best_single_lowers.push(String::new());
            let mut id_arc = make_arc(
                i,
                i + 1,
                tok.text,
                tok.text.to_owned(),
                None,
                SurfaceMorphInfo {
                    is_strict_valid: true,
                    has_common_pos: true,
                    min_morphemes: 0,
                    ..SurfaceMorphInfo::default()
                },
                true,
            );
            id_arc.target_lowers.clear();
            lattice.push(vec![id_arc]);
            continue;
        }

        let tok_lower = raw_word_lowers[i].clone();
        let tok_ascii = ascii_katla(tok.text);
        let tok_chars = tok.text.chars().count();
        // Detached Turkish suffix fragments in space-tokenized formal text:
        // - after spaced apostrophe (`Türkbank ' ı`, `2000 ' lerden`), while leaving tight
        //   single-quoted prose (`'buyuk'`) untouched (`seg_tokens[i - 1].end == tok.start`);
        // - plural/case suffix after a numeric token (`1970 lerden`, `1960 lardaki`, `2.30 lara`);
        // - impossible-onset `nd-` case suffixes (`Oyak Grubu ndan`, `Avrupa Yakası nda`).
        let after_spaced_apos = i >= 2
            && matches!(seg_tokens[i - 1].text, "'" | "’")
            && seg_tokens[i - 1].end < tok.start
            && tok_chars <= 8
            && is_all_lowercase(tok.text)
            && (seg_tokens[i - 2].class == TokenClass::Word
                || seg_tokens[i - 2].text.bytes().any(|b| b.is_ascii_digit()));
        let after_number_suffix = i > 0
            && seg_tokens[i - 1].text.bytes().any(|b| b.is_ascii_digit())
            && is_all_lowercase(tok.text)
            && (tok_lower.starts_with("lar")
                || tok_lower.starts_with("ler")
                || matches!(
                    tok_lower.as_str(),
                    "da" | "de"
                        | "ta"
                        | "te"
                        | "dan"
                        | "den"
                        | "tan"
                        | "ten"
                        | "daki"
                        | "deki"
                        | "taki"
                        | "teki"
                        | "in"
                        | "ın"
                        | "un"
                        | "ün"
                        | "nin"
                        | "nın"
                        | "nun"
                        | "nün"
                        | "a"
                        | "e"
                        | "ı"
                        | "i"
                        | "u"
                        | "ü"
                        | "ya"
                        | "ye"
                        | "yı"
                        | "yi"
                        | "yu"
                        | "yü"
                        | "nci"
                        | "ncı"
                        | "ncu"
                        | "ncü"
                        | "inci"
                        | "ıncı"
                        | "uncu"
                        | "üncü"
                ));
        let is_detached_nd_suffix = i > 0
            && is_all_lowercase(tok.text)
            && matches!(
                tok_lower.as_str(),
                "nda" | "nde" | "ndan" | "nden" | "ndaki" | "ndeki"
            );
        let after_proper_genitive = i > 0
            && sent_has_diacritics
            && starts_uppercase(seg_tokens[i - 1].text)
            && is_all_lowercase(tok.text)
            && matches!(
                tok_lower.as_str(),
                "nun" | "nin" | "nın" | "nün" | "in" | "ın" | "un" | "ün"
            );
        let is_detached_suffix = after_spaced_apos || after_number_suffix || is_detached_nd_suffix;
        let strict_info = inspect_strict_surface(analyzer, tok.text);
        // Unverified Tier-1 `proper-from-corpus.dict` collisions on lowercase tokens (e.g. `Varmı`)
        // must NOT block clitic splits, S5 vowel-drop recovery, or OOV typo repair.
        let src_is_strict_valid = strict_info.is_strict_valid
            && (strict_info.has_common_pos
                || (strict_info.has_proper_pos
                    && (strict_info.verified_proper || starts_uppercase(tok.text))));

        let mut arcs: Vec<LatticeArc> = Vec::with_capacity(12);
        // Identity arc is always at index 0.
        arcs.push(make_arc(
            i,
            i + 1,
            tok.text,
            tok.text.to_owned(),
            None,
            strict_info,
            src_is_strict_valid,
        ));

        // Check S3 canonical brands / acronyms (`openai` → `OpenAI`, `tbmm` → `TBMM`) and foreign-keep.
        let brand_hit = model.canonical_brand(&tok_lower).or_else(|| {
            (tok_ascii != tok_lower)
                .then(|| model.canonical_brand(&tok_ascii))
                .flatten()
        });
        if let Some(canon_brand) = brand_hit {
            // Preserve ASCII-lowercase key for ASCII brands (`"OpenAI"` → `"openai"`, not `"openaı"`)
            // so `S0`/`S1` lookups match canonical lowercase keys without Turkish `'I' -> 'ı'` drift.
            let brand_lm_lower = if canon_brand.is_ascii() {
                canon_brand.to_ascii_lowercase()
            } else {
                kucult(canon_brand)
            };
            // Do not force lowercase common Turkish words (`"mit"` = myth) into ALL-CAPS acronyms
            // unless `S0` confirms overwhelming uppercase usage (`upper >= lower + 10`, e.g., `ABD`).
            let skip_lower_common_brand = is_all_lowercase(tok.text)
                && arcs[0].has_common_pos
                && model
                    .unigram(&tok_lower)
                    .is_some_and(|(_, r)| r.upper_bucket() < r.lower_bucket().saturating_add(10));
            if opts.restore_casing && canon_brand != tok.text && !skip_lower_common_brand {
                let info = SurfaceMorphInfo {
                    is_strict_valid: true,
                    has_common_pos: false,
                    has_proper_pos: true,
                    verified_proper: true,
                    min_morphemes: 0,
                    head_root: brand_lm_lower.clone(),
                    head_pos_tag: pos_to_tag(Pos::ProperNoun),
                };
                let mut arc = make_arc(
                    i,
                    i + 1,
                    tok.text,
                    canon_brand.to_owned(),
                    Some(SpanOp::ProperCasing),
                    info,
                    src_is_strict_valid,
                );
                arc.target_lowers = vec![brand_lm_lower.clone()];
                arc.is_canonical_brand = true;
                push_or_merge_arc(&mut arcs, arc);
            }
            best_single_lowers.push(brand_lm_lower);
            lattice.push(arcs);
            continue;
        }

        // Apostrophe-inflected canonical brand or foreign-keep token (`openai'de`, `ABD'li`, `barbie'nin`).
        if let Some((stem, tail)) = split_apostrophe(tok.text) {
            let stem_lo = lm_lower_token(stem);
            let stem_ascii = ascii_katla(stem);
            if let Some(canon_brand) = model.canonical_brand(&stem_lo).or_else(|| {
                (stem_ascii != stem_lo)
                    .then(|| model.canonical_brand(&stem_ascii))
                    .flatten()
            }) {
                let brand_lm_lower = if canon_brand.is_ascii() {
                    canon_brand.to_ascii_lowercase()
                } else {
                    kucult(canon_brand)
                };
                if opts.restore_casing {
                    let target = format!("{canon_brand}'{tail}");
                    if target != tok.text {
                        let info = SurfaceMorphInfo {
                            is_strict_valid: true,
                            has_common_pos: false,
                            has_proper_pos: true,
                            verified_proper: true,
                            min_morphemes: 1,
                            head_root: brand_lm_lower.clone(),
                            head_pos_tag: pos_to_tag(Pos::ProperNoun),
                        };
                        let mut arc = make_arc(
                            i,
                            i + 1,
                            tok.text,
                            target,
                            Some(SpanOp::ProperCasing),
                            info,
                            src_is_strict_valid,
                        );
                        arc.target_lowers = vec![format!("{brand_lm_lower}'{}", kucult(tail))];
                        arc.is_canonical_brand = true;
                        push_or_merge_arc(&mut arcs, arc);
                    }
                }
                best_single_lowers.push(tok_lower);
                lattice.push(arcs);
                continue;
            }
            if opts.preserve_foreign && is_model_foreign_keep(model, &stem_ascii) {
                best_single_lowers.push(tok_lower);
                lattice.push(arcs);
                continue;
            }
        }

        // Foreign-keep verbatim guard (`download`, ...).
        if opts.preserve_foreign && is_model_foreign_keep(model, &tok_ascii) {
            best_single_lowers.push(tok_lower);
            lattice.push(arcs);
            continue;
        }

        // Protect short ALL-CAPS ASCII acronyms (`AGA`, `DYP`, `MNG`, `YKM`) inside normal
        // mixed-case diacritic-bearing sentences from speculative deasciification or rewriting.
        if opts.preserve_foreign
            && sent_has_diacritics
            && sent_has_lowercase
            && (2..=4).contains(&tok_chars)
            && tok.text.is_ascii()
            && is_all_uppercase(tok.text)
            && !src_is_strict_valid
        {
            best_single_lowers.push(tok_lower);
            lattice.push(arcs);
            continue;
        }

        // Fused lowercase brand + Turkish nominal suffix (`openaide` → `OpenAI'de`, `tbmmde` → `TBMM'de`).
        if opts.restore_casing && opts.restore_apostrophe && !src_is_strict_valid {
            for &sfx in BRAND_CASE_SUFFIXES {
                if let Some(stem_lo) = tok_lower.strip_suffix(sfx)
                    && stem_lo.len() >= 2
                    && let Some(canon_brand) = model.canonical_brand(stem_lo).or_else(|| {
                        let st_ascii = ascii_katla(stem_lo);
                        (st_ascii != stem_lo)
                            .then(|| model.canonical_brand(&st_ascii))
                            .flatten()
                    })
                {
                    let brand_lm_lower = if canon_brand.is_ascii() {
                        canon_brand.to_ascii_lowercase()
                    } else {
                        kucult(canon_brand)
                    };
                    let target = format!("{canon_brand}'{sfx}");
                    let info = SurfaceMorphInfo {
                        is_strict_valid: true,
                        has_common_pos: false,
                        has_proper_pos: true,
                        verified_proper: true,
                        min_morphemes: 1,
                        head_root: brand_lm_lower.clone(),
                        head_pos_tag: pos_to_tag(Pos::ProperNoun),
                    };
                    let mut arc = make_arc(
                        i,
                        i + 1,
                        tok.text,
                        target,
                        Some(SpanOp::Apostrophe),
                        info,
                        src_is_strict_valid,
                    );
                    arc.target_lowers = vec![format!("{brand_lm_lower}'{sfx}")];
                    arc.is_canonical_brand = true;
                    arc.has_apostrophe_edit = true;
                    push_or_merge_arc(&mut arcs, arc);
                    break;
                }
            }
        }

        // Top-6 contextual deasciifier candidates scored & ranked by the trained `S4` model
        // (feeding `S4`'s log-margin directly into `S7` dense features `24..25`).
        // Filter by `c.surface != tok.text` (not `!c.is_identity`) so `CircumflexPolicy::Restore`
        // exact circumflex projections (`"kağıt"` -> `"kâğıt"`) are retained.
        let mut prev1_lo = "";
        let mut prev2_lo = "";
        for prev_w in best_single_lowers.iter().rev() {
            if prev_w.is_empty() {
                continue;
            }
            if prev1_lo.is_empty() {
                prev1_lo = prev_w.as_str();
            } else {
                prev2_lo = prev_w.as_str();
                break;
            }
        }
        let next1_lo = next_word_at
            .get(i + 1)
            .copied()
            .flatten()
            .and_then(|wi| raw_word_lowers.get(wi))
            .map_or("", String::as_str);

        let deasc_cands = generate_deasc_candidates_inner(analyzer, model, tok.text, &deasc_opts);
        let id_s4_score = deasc_cands.first().map_or(0.0, |id_c| {
            score_deasc_candidate(
                model,
                tok.text,
                &tok_lower,
                prev2_lo,
                prev1_lo,
                next1_lo,
                sent_has_diacritics,
                id_c,
            )
        });
        let mut best_deasc_lower = tok_lower.clone();
        let mut has_any_morph_deasc = src_is_strict_valid;
        let mut has_any_common_pos = arcs[0].has_common_pos;

        let mut non_id_deasc: Vec<(f32, f32, _)> = deasc_cands
            .into_iter()
            .filter(|c| c.surface != tok.text)
            .map(|c| {
                let sc = score_deasc_candidate(
                    model,
                    tok.text,
                    &tok_lower,
                    prev2_lo,
                    prev1_lo,
                    next1_lo,
                    sent_has_diacritics,
                    &c,
                );
                let margin = (sc - id_s4_score).clamp(-6.0, 6.0);
                (sc, margin, c)
            })
            .collect();
        non_id_deasc.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| b.2.is_morph_valid.cmp(&a.2.is_morph_valid))
                .then_with(|| b.2.has_common_pos.cmp(&a.2.has_common_pos))
                .then_with(|| a.2.min_morphemes.cmp(&b.2.min_morphemes))
                .then_with(|| a.2.surface.cmp(&b.2.surface))
        });

        // Under `CircumflexPolicy::Strip`, a circumflex-bearing input must yield to its stripped form.
        if opts.circumflex == CircumflexPolicy::Strip && has_circumflex(tok.text) {
            arcs[0].is_morph_valid = false;
            arcs[0].is_strict_valid = false;
            arcs[0].has_common_pos = false;
        }

        // Allow `S2` OOV char-harmony on partially-diacriticized lowercase OOV tokens (removing
        // blanket `has_any_turkish_letter` skip) while shielding detached suffixes, formal
        // TitleCase names, mixed-case identifiers, and ALL-CAPS acronyms/diacriticized words
        // (`BİTMİŞARTIK`, `FERROLI`, `PIRELLI`, `LagendIjk`).
        let skip_oov_harmony = is_detached_suffix
            || is_mixed_case_token(tok.text)
            || (is_title_case(tok.text) && (i > 0 || sent_has_diacritics))
            || (is_all_uppercase(tok.text)
                && (has_explicit_turkish_diacritic(tok.text)
                    || (sent_has_diacritics && sent_has_lowercase)));
        let title_s0_proper_lp =
            (sent_has_diacritics && is_title_case(tok.text) && !src_is_strict_valid)
                .then(|| {
                    model.unigram(&tok_lower).and_then(|(lp, r)| {
                        (r.title_bucket() >= r.lower_bucket().saturating_add(3)).then_some(lp)
                    })
                })
                .flatten();

        for (s4_score, s4_margin, cand) in non_id_deasc.iter().take(MAX_DEASC_ARCS) {
            if after_proper_genitive || (cand.is_oov_harmony && skip_oov_harmony) {
                continue;
            }
            if let Some(id_lp) = title_s0_proper_lp
                && model
                    .unigram(&cand.lower)
                    .is_none_or(|(c_lp, _)| id_lp >= c_lp)
            {
                continue;
            }
            if cand.is_morph_valid {
                if cand.has_common_pos || cand.verified_proper || starts_uppercase(tok.text) {
                    has_any_morph_deasc = true;
                }
                has_any_common_pos |= cand.has_common_pos;
            }
            if best_deasc_lower == tok_lower && *s4_score > id_s4_score {
                best_deasc_lower.clone_from(&cand.lower);
            }
            let mut info = SurfaceMorphInfo {
                is_strict_valid: cand.is_strict_valid,
                has_common_pos: cand.has_common_pos,
                has_proper_pos: cand.has_proper_pos,
                verified_proper: cand.verified_proper,
                min_morphemes: cand.min_morphemes,
                head_root: cand.root.clone(),
                head_pos_tag: cand.pos_tag,
            };
            let mut is_morph_valid = cand.is_morph_valid;
            if opts.circumflex == CircumflexPolicy::Strip
                && !is_morph_valid
                && cand.has_circumflex_diff
            {
                let stripped_info = inspect_strict_surface(analyzer, &cand.surface);
                if stripped_info.is_strict_valid {
                    info = stripped_info;
                    is_morph_valid = true;
                }
            }
            let restore_exact = opts.circumflex == CircumflexPolicy::Restore
                && has_circumflex(&cand.surface)
                && strip_circumflex(&cand.surface) == tok.text;
            if restore_exact {
                // Prefer dictionary circumflex projection over stripped input under `Restore`.
                arcs[0].is_morph_valid = false;
                arcs[0].is_strict_valid = false;
                arcs[0].has_common_pos = false;
            }
            let mut arc = make_arc(
                i,
                i + 1,
                tok.text,
                cand.surface.clone(),
                Some(SpanOp::Deascii),
                info,
                src_is_strict_valid,
            );
            arc.is_morph_valid = is_morph_valid;
            arc.is_oov_harmony = cand.is_oov_harmony;
            arc.char_harmony_score = cand.char_harmony_score;
            arc.has_circumflex_diff = !restore_exact && cand.has_circumflex_diff;
            arc.edit_distance = f32::from(cand.edit_count);
            arc.deasc_s4_margin = *s4_margin;
            push_or_merge_arc(&mut arcs, arc);
        }

        // Proper-noun casing & apostrophe restoration (skip redundant `Flexible` re-analysis on
        // pure common-POS tokens that have zero ProperNoun candidates and aren't eligible for
        // lowercase acronym expansion).
        let may_have_proper_or_abbrev = arcs[0].has_proper_pos
            || non_id_deasc.iter().any(|(_, _, c)| c.has_proper_pos)
            || (!has_any_common_pos && is_all_lowercase(tok.text));
        if (opts.restore_casing || opts.restore_apostrophe) && may_have_proper_or_abbrev {
            let proper_analyses = if has_ascii_ambiguous_letter(tok.text) {
                analyzer.analyze_with_mode(tok.text, AnalysisMode::Flexible)
            } else {
                analyzer.analyze_with_mode(tok.text, AnalysisMode::Strict)
            };
            let any_common_all = has_any_common_pos
                || proper_analyses.iter().any(|a| {
                    !analyzer.is_vulgar_analysis(a)
                        && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                });
            add_proper_noun_arcs(
                &mut arcs,
                analyzer,
                model,
                i,
                tok.text,
                tok.text,
                &proper_analyses,
                any_common_all,
                src_is_strict_valid,
                opts,
            );
            // Propagate `S4` deasciifier margin onto proper-casing / apostrophe arcs that realize
            // the same deasciified letter sequence (`"turkcede"` → `"Türkçede"` vs `"türkçede"`,
            // `"umraniyede"` → `"Ümraniye'de"` vs `"ümraniyede"`), so `S4` sync boosts both equally.
            if !non_id_deasc.is_empty() {
                for arc in &mut arcs {
                    if matches!(arc.op, Some(SpanOp::ProperCasing | SpanOp::Apostrophe))
                        && arc.deasc_s4_margin == 0.0
                        && let Some(tlo) = arc.target_lowers.first()
                    {
                        let t_no_apos: String = tlo.chars().filter(|&c| c != '\'').collect();
                        if let Some((_, m, _)) = non_id_deasc.iter().find(|(_, _, c)| {
                            c.lower == *tlo
                                || c.lower
                                    .chars()
                                    .filter(|&ch| ch != '\'')
                                    .eq(t_no_apos.chars())
                        }) {
                            arc.deasc_s4_margin = *m;
                        }
                    }
                }
            }

            // ALL-CAPS acronym fallback from S0 (`upper_bucket >= 10` and strictly dominant over
            // `lower_bucket` and `title_bucket`) when not listed in S3 brands. Do NOT blindly
            // uppercase `Pos::Abbreviation`, because 1–3 char Turkish suffix fragments (`i`, `ı`,
            // `ın`, `b`, `c`, `nda`, `na`, `cm`, `lu`) carry `Pos::Abbreviation` in KKL2.
            if opts.restore_casing
                && is_all_lowercase(tok.text)
                && !any_common_all
                && !is_detached_suffix
            {
                let s0_prefers_upper = tok_chars >= 3
                    && model.unigram(&tok_lower).is_some_and(|(_, role)| {
                        role.upper_bucket() >= 10
                            && role.upper_bucket() > role.lower_bucket()
                            && role.upper_bucket() > role.title_bucket()
                    });
                if s0_prefers_upper {
                    let upper_surf = tr_upper(tok.text);
                    let info = SurfaceMorphInfo {
                        is_strict_valid: true,
                        has_common_pos: false,
                        has_proper_pos: true,
                        verified_proper: true,
                        min_morphemes: 0,
                        head_root: tok_lower.clone(),
                        head_pos_tag: pos_to_tag(Pos::Abbreviation),
                    };
                    let mut arc = make_arc(
                        i,
                        i + 1,
                        tok.text,
                        upper_surf,
                        Some(SpanOp::ProperCasing),
                        info,
                        src_is_strict_valid,
                    );
                    arc.is_canonical_brand = true;
                    push_or_merge_arc(&mut arcs, arc);
                }
            }
        }

        // `S6` explicit split lookup (ignoring identity or whitespace-free entries per Note #2!).
        let mut has_direct_split_or_informal = false;
        if opts.split_and_merge {
            let s6_split = model
                .lookup_split(&tok_lower)
                .or_else(|| model.lookup_split(&best_deasc_lower));
            if let Some(split_target) = s6_split
                && split_target != tok_lower
                && split_target.contains(' ')
            {
                let parts: Vec<&str> = split_target.split_whitespace().collect();
                if (2..=3).contains(&parts.len()) {
                    let cased = apply_case_like(tok.text, split_target);
                    let cased_parts: Vec<&str> = cased.split_whitespace().collect();
                    if !cased_parts
                        .iter()
                        .any(|w| is_vulgar_only_surface(analyzer, w))
                    {
                        let info = inspect_multi_word_target(analyzer, &cased_parts);
                        let mut arc = make_arc(
                            i,
                            i + 1,
                            tok.text,
                            cased,
                            Some(SpanOp::Split),
                            info,
                            src_is_strict_valid,
                        );
                        arc.from_s6 = true;
                        push_or_merge_arc(&mut arcs, arc);
                        has_direct_split_or_informal = true;
                    }
                }
            }
        }

        // `analyzer.informal_rewrites` (elongations, spoken verbs, colloquial shorthands/splits,
        // stem misspellings).
        if opts.expand_informal || opts.split_and_merge {
            for rw in analyzer.informal_rewrites(tok.text) {
                if rw.parts.is_empty() {
                    continue;
                }
                if rw.kind == InformalRewriteKind::ColloquialSplit || rw.parts.len() > 1 {
                    if !opts.split_and_merge || rw.parts.len() > 3 {
                        continue;
                    }
                    let joined = rw.parts.join(" ");
                    if joined == tok.text {
                        continue;
                    }
                    let part_refs: Vec<&str> = rw.parts.iter().map(String::as_str).collect();
                    if part_refs
                        .iter()
                        .any(|w| is_vulgar_only_surface(analyzer, w))
                    {
                        continue;
                    }
                    let info = inspect_multi_word_target(analyzer, &part_refs);
                    let mut arc = make_arc(
                        i,
                        i + 1,
                        tok.text,
                        joined,
                        Some(SpanOp::Split),
                        info,
                        src_is_strict_valid,
                    );
                    arc.is_soft_homograph = rw.soft_homograph;
                    push_or_merge_arc(&mut arcs, arc);
                    if !rw.soft_homograph {
                        has_direct_split_or_informal = true;
                    }
                } else if opts.expand_informal {
                    let target = rw.parts[0].clone();
                    if target == tok.text || is_vulgar_only_surface(analyzer, &target) {
                        continue;
                    }
                    let op = match rw.kind {
                        InformalRewriteKind::Elongation => SpanOp::Elongation,
                        InformalRewriteKind::SpokenVerb => SpanOp::InformalVerb,
                        InformalRewriteKind::ColloquialSingle => SpanOp::Shorthand,
                        InformalRewriteKind::StemMisspelling => SpanOp::Typo,
                        InformalRewriteKind::ColloquialSplit => SpanOp::Split,
                    };
                    let info = inspect_strict_surface(analyzer, &target);
                    let mut arc = make_arc(
                        i,
                        i + 1,
                        tok.text,
                        target,
                        Some(op),
                        info,
                        src_is_strict_valid,
                    );
                    arc.is_soft_homograph = rw.soft_homograph;
                    push_or_merge_arc(&mut arcs, arc);
                    if !rw.soft_homograph {
                        has_direct_split_or_informal = true;
                    }
                }
            }
        }

        // Productive Turkish clitic splits (`mı/mi/mu/mü`, `da/de`, `ki`).
        // - `src_blocks_da_de_split`: protects ALL valid parses including Tier-1 proper nouns
        //   (`Nevada`, `NEVADA`, `Berlinde`, `BERLİNDE`) from zero-penalty `da/de` splitting.
        // - `src_blocks_q_or_ki_split`: restricts Tier-1 bypass strictly to `ki` and question
        //   clitics with a common-POS left stem (`DEMEKKİ` → `DEMEK Kİ`, `varmı` → `var mı`).
        let src_blocks_da_de_split = arcs[0].is_strict_valid
            || non_id_deasc.iter().take(MAX_DEASC_ARCS).any(|(_, _, c)| {
                c.is_morph_valid
                    && (c.has_common_pos || c.verified_proper || starts_uppercase(tok.text))
            });
        let src_blocks_q_or_ki_split = (arcs[0].is_strict_valid
            && (arcs[0].has_common_pos || arcs[0].verified_proper))
            || non_id_deasc
                .iter()
                .take(MAX_DEASC_ARCS)
                .any(|(_, _, c)| c.is_morph_valid && (c.has_common_pos || c.verified_proper));
        if opts.split_and_merge
            && add_clitic_split_arcs(
                &mut arcs,
                analyzer,
                model,
                i,
                tok.text,
                &tok_lower,
                src_blocks_da_de_split,
                src_blocks_q_or_ki_split,
            )
        {
            has_direct_split_or_informal = true;
        }

        // Turkish quote-attached suffix fragments (`Burası"ndan`, `“Ev”den`) must NOT undergo S5
        // vowel-drop expansion, OOV splitting, or typo rewriting as standalone words.
        let attached_after_quote = text.is_some_and(|full| {
            tok.start > 0
                && full
                    .get(..tok.start)
                    .and_then(|prefix| prefix.chars().next_back())
                    .is_some_and(|c| matches!(c, '"' | '”' | '“' | '\'' | '’'))
        });

        // Shared `S0`/`S3` OOV protection (strictly restricted to `FLAG_FOREIGN_KEEP`, canonical
        // brands, and capitalized `S0` proper/acronym entries — never blindly suppressing lowercase
        // misspellings via raw `S0 >= 0.12`).
        let is_protected_oov_entry = |lo: &str, ascii: &str, is_upper_form: bool| -> bool {
            is_model_foreign_keep(model, ascii)
                || model.canonical_brand(lo).is_some()
                || (ascii != lo && model.canonical_brand(ascii).is_some())
                || model.unigram(lo).is_some_and(|(_, role)| {
                    role.is_foreign_keep()
                        || (is_upper_form
                            && (role.title_bucket() >= role.lower_bucket().saturating_add(3)
                                || role.upper_bucket() >= 10))
                })
        };
        let is_s0_protected_oov =
            is_protected_oov_entry(&tok_lower, &tok_ascii, starts_uppercase(tok.text))
                || split_apostrophe(tok.text).is_some_and(|(stem, _)| {
                    is_protected_oov_entry(
                        &lm_lower_token(stem),
                        &ascii_katla(stem),
                        starts_uppercase(stem),
                    )
                });
        let has_s0_corpus = model.header().unigram_count > 0;

        // Bounded OOV-only `1→2` `S0+S0` split generator (Spec §5.3): runs strictly on unprotected
        // OOV tokens (`4..=24` chars for high-PMI lowercase pairs, `6..=24` chars otherwise)
        // without apostrophes, guarding TitleCase/ALL-CAPS foreign proper names (`Krasic`, `Sali`,
        // `Vin`, `AGA`) against false splitting.
        let mut has_strong_oov_s0_split = false;
        let oov_split_len_ok = tok_chars >= 6 || (is_all_lowercase(tok.text) && tok_chars >= 4);
        if opts.split_and_merge
            && !attached_after_quote
            && !is_detached_suffix
            && !is_s0_protected_oov
            && !(is_title_case(tok.text) && i > 0)
            && !(is_all_uppercase(tok.text) && tok_chars <= 6)
            && !src_is_strict_valid
            && !has_any_morph_deasc
            && oov_split_len_ok
            && !tok.text.contains(['\'', '’'])
        {
            has_strong_oov_s0_split = add_oov_s0_split_arcs(
                &mut arcs,
                analyzer,
                model,
                i,
                tok.text,
                &tok_lower,
                src_is_strict_valid,
            );
        }

        // `S5` Consonant-Skeleton vowel-drop recovery (`karşmda` → `karşımda`, `braz` → `biraz`).
        // Gated on `opts.expand_informal && tok_chars >= 3` and NOT already `Strict`-valid (which
        // protects verified proper nouns like `TÜRK` from mapping to `TEORİK`), nor apostrophe-
        // inflected, quote-attached/detached suffix fragments, `S0`/`S3` foreign/proper entries,
        // TitleCase proper names, or short ALL-CAPS acronyms (`DYP`, `MNG`, `YKM`, `KSS`, `AGA`).
        let skip_s5_proper = attached_after_quote
            || is_detached_suffix
            || is_s0_protected_oov
            || tok.text.contains(['\'', '’'])
            || (is_title_case(tok.text) && (i > 0 || sent_has_diacritics))
            || (is_all_uppercase(tok.text) && tok_chars <= 6);
        let mut has_pure_vowel_drop_s5 = false;
        if opts.expand_informal
            && tok_chars >= 3
            && !src_is_strict_valid
            && !has_any_morph_deasc
            && !skip_s5_proper
        {
            let skel = consonant_skeleton_inner(tok.text);
            if skel.len() >= 2 {
                for cand_lo in model.consonant_skeleton_candidates(&skel) {
                    if cand_lo == tok_lower {
                        continue;
                    }
                    let cased = apply_case_like(tok.text, cand_lo);
                    // Only admit true vowel-drop recoveries (e.g. `slm` -> `selam`, `karsmda` ->
                    // `karşımda`, `tskr` -> `teşekkür`), never vowel-substitution hallucinations
                    // (`yuzmek` -> `yazmak`, `balli` -> `belli`, `yolculari` -> `yolcular`).
                    if !is_pure_vowel_drop(tok.text, &cased) {
                        continue;
                    }
                    // Require positive `S0` corpus support (`uni_norm >= 0.25`) when competing
                    // against an OOV identity arc so rare dictionary entries never overwrite clean
                    // foreign/social/neologism tokens.
                    if has_s0_corpus && s0_surface_norm(model, cand_lo) < 0.25 {
                        continue;
                    }
                    let parts: Vec<&str> = cased.split_whitespace().collect();
                    if parts.is_empty() || parts.len() > 3 {
                        continue;
                    }
                    if parts.iter().any(|w| is_vulgar_only_surface(analyzer, w)) {
                        continue;
                    }
                    let info = if parts.len() == 1 {
                        inspect_strict_surface(analyzer, parts[0])
                    } else {
                        inspect_multi_word_target(analyzer, &parts)
                    };
                    let verified = info.is_strict_valid || model.unigram(cand_lo).is_some();
                    if !verified {
                        continue;
                    }
                    if info.is_strict_valid {
                        has_pure_vowel_drop_s5 = true;
                    }
                    let mut arc = make_arc(
                        i,
                        i + 1,
                        tok.text,
                        cased,
                        Some(SpanOp::Shorthand),
                        info,
                        src_is_strict_valid,
                    );
                    arc.from_s5 = true;
                    push_or_merge_arc(&mut arcs, arc);
                }
            }
        }

        // OOV-gated `analyzer.suggest_bounded(tok, 6, 1.25, 400)` typo recovery with surgical
        // foreign/`q/w/x`/OOV protection:
        // - For `q/w/x` tokens outside `S3`, ONLY allow all-lowercase (`len >= 4`, no apostrophe,
        //   single `q/w/x`, non-foreign-shaped) single Turkish Q-key neighbor repairs with strong
        //   `S0` support (`uni_norm >= 0.35`).
        // - NEVER rewrite TitleCase/uppercase/apostrophized foreign proper names (`Barbie`,
        //   `Krasic`, `Twitter'da`, `Sali'nin`, `Vin`, `AGA`).
        // - Require positive `S0` support (`uni_norm >= 0.25`) on all OOV `Typo` candidates.
        let has_verified_strict = src_is_strict_valid
            && (arcs[0].has_common_pos
                || (arcs[0].has_proper_pos
                    && (arcs[0].verified_proper || starts_uppercase(tok.text))));
        let qwx_count = tok
            .text
            .bytes()
            .filter(|b| matches!(b, b'q' | b'w' | b'x' | b'Q' | b'W' | b'X'))
            .count();
        let has_qwx = qwx_count > 0;
        let qwx_disallowed = has_qwx
            && !(is_all_lowercase(tok.text)
                && tok_chars >= 4
                && qwx_count == 1
                && !tok.text.contains(['\'', '’'])
                && !has_foreign_ortho_shape(&tok_ascii));
        let skip_apos_capitalized = split_apostrophe(tok.text).is_some_and(|(stem, _)| {
            starts_uppercase(stem)
                && (has_qwx
                    || has_foreign_ortho_shape(&ascii_katla(stem))
                    || (i > 0 && sent_has_diacritics))
        });
        let skip_suggest_shape = attached_after_quote
            || is_detached_suffix
            || has_strong_oov_s0_split
            || tok_chars > 15
            || tok.text.contains('.')
            || tok.text.bytes().any(|b| b.is_ascii_digit())
            || (tok_chars <= 6 && is_all_uppercase(tok.text) && !has_any_turkish_letter(tok.text))
            || is_mixed_case_token(tok.text)
            || qwx_disallowed
            || skip_apos_capitalized
            || (is_title_case(tok.text)
                && !tok.text.contains(['\'', '’'])
                && (i > 0 || sent_has_diacritics || has_foreign_ortho_shape(&tok_ascii)))
            || is_s0_protected_oov;
        if opts.fix_typos
            && !has_verified_strict
            && !has_any_morph_deasc
            && !has_direct_split_or_informal
            && !has_pure_vowel_drop_s5
            && !skip_suggest_shape
            && tok_chars >= 3
        {
            for s in analyzer.suggest_bounded(tok.text, MAX_TYPO_ARCS, 1.25, 400) {
                if s.word == tok.text {
                    continue;
                }
                if has_qwx && !is_qwx_qkey_single_edit(tok.text, &s.word) {
                    continue;
                }
                if has_s0_corpus {
                    let cand_lo = lm_lower_token(&s.word);
                    let min_s0 = if has_qwx { 0.35 } else { 0.25 };
                    if s0_surface_norm(model, &cand_lo) < min_s0 {
                        continue;
                    }
                }
                let Some(info) = inspect_strict_non_vulgar(analyzer, &s.word) else {
                    continue;
                };
                if !info.is_strict_valid {
                    continue;
                }
                let mut arc = make_arc(
                    i,
                    i + 1,
                    tok.text,
                    s.word,
                    Some(SpanOp::Typo),
                    info,
                    src_is_strict_valid,
                );
                arc.edit_distance = s.distance;
                push_or_merge_arc(&mut arcs, arc);
            }
        }

        best_single_lowers.push(best_deasc_lower);
        lattice.push(arcs);
    }

    // Pass 2: Add `2→1` and `3→1` merge arcs now that `best_single_lowers` is ready.
    if opts.split_and_merge {
        for i in 0..n {
            if seg_tokens[i].class == TokenClass::Word {
                add_merge_arcs(
                    &mut lattice[i],
                    analyzer,
                    model,
                    seg_tokens,
                    &best_single_lowers,
                    text,
                    i,
                );
            }
        }
    }

    // Deterministically cap arc count per position while always preserving Identity at index 0.
    for arcs in &mut lattice {
        if arcs.len() > MAX_ARCS_PER_POS {
            let id = arcs.remove(0);
            arcs.sort_by(|a, b| {
                b.from_s6
                    .cmp(&a.from_s6)
                    .then_with(|| b.from_s5.cmp(&a.from_s5))
                    .then_with(|| b.is_canonical_brand.cmp(&a.is_canonical_brand))
                    .then_with(|| b.has_apostrophe_edit.cmp(&a.has_apostrophe_edit))
                    .then_with(|| b.is_strict_valid.cmp(&a.is_strict_valid))
                    .then_with(|| a.edit_distance.total_cmp(&b.edit_distance))
                    .then_with(|| a.target.cmp(&b.target))
            });
            arcs.truncate(MAX_ARCS_PER_POS - 1);
            arcs.insert(0, id);
        }
    }

    lattice
}

/// Training hook (`train-hooks`): builds the exact Semi-Markov sentence lattice (`Vec<Vec<LatticeArc>>`,
/// indexed by source token position `0..tokens.len()`) scored by [`normalize_detailed`].
///
/// Adjacent lexical tokens in `tokens` are treated as separated by single horizontal spaces;
/// protected spans (emoticons, URLs, hashtags, mentions, numbers, punctuation) become fixed
/// identity anchors that merges never cross.
#[cfg(feature = "train-hooks")]
pub fn build_sentence_lattice(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    tokens: &[&str],
    opts: &NormalizeOptions,
) -> Vec<Vec<LatticeArc>> {
    let mut joined = String::new();
    let mut seg_tokens: Vec<ProtectedToken<'_>> = Vec::with_capacity(tokens.len());
    let mut byte_pos = 0usize;
    for (idx, &tok) in tokens.iter().enumerate() {
        if idx > 0 {
            joined.push(' ');
            byte_pos += 1;
        }
        let start = byte_pos;
        joined.push_str(tok);
        byte_pos += tok.len();
        let scanned = scan_protected_tokens(tok);
        let class = if scanned.len() == 1 && scanned[0].class == TokenClass::Word {
            TokenClass::Word
        } else {
            TokenClass::Protected
        };
        seg_tokens.push(ProtectedToken {
            text: tok,
            start,
            end: byte_pos,
            class,
        });
    }
    build_segment_lattice_inner(analyzer, model, &seg_tokens, Some(&joined), opts)
}

#[inline]
fn casing_role_score(
    model: &NormalizationModel,
    surface: &str,
    lower_key: &str,
    proper_root_fallback: Option<&str>,
) -> f32 {
    let lookup = model
        .unigram(lower_key)
        .or_else(|| split_apostrophe(lower_key).and_then(|(stem, _)| model.unigram(stem)))
        .or_else(|| proper_root_fallback.and_then(|root| model.unigram(root)));
    let Some((_, role)) = lookup else {
        return 0.0;
    };
    let check_surface = split_apostrophe(surface).map_or(surface, |(stem, _)| stem);
    let bucket = if is_all_lowercase(check_surface) {
        role.lower_bucket()
    } else if is_title_case(check_surface) {
        role.title_bucket()
    } else if is_all_uppercase(check_surface) {
        role.upper_bucket()
    } else {
        0
    };
    f32::from(bucket) / 15.0
}

#[inline]
fn op_prior_cost(arc: &LatticeArc) -> f32 {
    match arc.op {
        None => 0.0,
        Some(SpanOp::ProperCasing | SpanOp::Apostrophe) => 0.10,
        Some(SpanOp::Deascii) => 0.02,
        Some(SpanOp::Split | SpanOp::Merge) => 0.20,
        Some(SpanOp::Elongation | SpanOp::InformalVerb) => 0.25,
        Some(SpanOp::Shorthand) => {
            if arc.is_soft_homograph {
                1.50
            } else {
                0.35
            }
        }
        Some(SpanOp::Typo) => 0.65,
    }
}

/// Core dense feature extractor (`NORM_DENSE_DIM = 24`) shared verbatim by inference and training.
pub(crate) fn compute_norm_dense_features(
    model: &NormalizationModel,
    prev2_lower: &str,
    prev1_lower: &str,
    next1_lower: &str,
    arc: &LatticeArc,
    sent_has_diacritics: bool,
) -> [f32; NORM_DENSE_DIM] {
    let hdr = model.header();
    let uni_span = (hdr.uni_logp_max - hdr.uni_logp_min).max(1.0);
    let src_len = arc.src_end.saturating_sub(arc.src_start).max(1) as f32;

    let (mean_uni_norm, uni_present_ratio) = if arc.target_lowers.is_empty() {
        (0.0f32, 0.0f32)
    } else {
        let mut sum_norm = 0.0f32;
        let mut present = 0usize;
        for w in &arc.target_lowers {
            let hit = model
                .unigram(w)
                .or_else(|| split_apostrophe(w).and_then(|(stem, _)| model.unigram(stem)));
            if let Some((lp, _)) = hit {
                sum_norm += ((lp - hdr.uni_logp_min) / uni_span).clamp(0.0, 1.0);
                present += 1;
            }
        }
        let denom = arc.target_lowers.len() as f32;
        (sum_norm / denom, (present as f32) / denom)
    };

    let first_lo = arc.target_lowers.first().map_or("", String::as_str);
    let last_lo = arc.target_lowers.last().map_or("", String::as_str);

    let prev1_key = if prev1_lower.is_empty() {
        "<s>"
    } else {
        prev1_lower
    };
    let bi_left = if first_lo.is_empty() {
        0.0
    } else {
        model.bigram_lift(prev1_key, first_lo)
    };
    let bi_prev2 = if prev2_lower.is_empty() || first_lo.is_empty() {
        0.0
    } else {
        model.bigram_lift(prev2_lower, first_lo)
    };
    let bi_right = if next1_lower.is_empty() || last_lo.is_empty() {
        0.0
    } else {
        model.bigram_lift(last_lo, next1_lower)
    };
    let bi_internal = if arc.target_lowers.len() >= 2 {
        let mut sum = 0.0f32;
        for pair in arc.target_lowers.windows(2) {
            let lift = model.bigram_lift(&pair[0], &pair[1]);
            // Keep missing pruned-S1 split pairs neutral (0.0) relative to 1->1 arcs while
            // preserving explicit positive/negative S1 lifts.
            if (lift - hdr.bi_missing_penalty).abs() > 1e-5 {
                sum += lift;
            }
        }
        sum / ((arc.target_lowers.len() - 1) as f32)
    } else {
        0.0
    };

    let src_upper = starts_uppercase(&arc.source);
    let tgt_upper = starts_uppercase(&arc.target);
    let is_tdk_proper_root =
        !arc.head_root.is_empty() && is_tdk_no_quote_proper_root(&arc.head_root);
    let s0_favors_title = !first_lo.is_empty()
        && model
            .unigram(first_lo)
            .or_else(|| split_apostrophe(first_lo).and_then(|(stem, _)| model.unigram(stem)))
            .is_some_and(|(_, role)| role.title_bucket() > role.lower_bucket());
    let unverified_fused_clitic =
        !arc.verified_proper && !s0_favors_title && looks_like_fused_q_or_ki(first_lo);
    let clean_iv_identity = arc.is_identity
        && arc.is_strict_valid
        && ((arc.has_common_pos && !is_tdk_proper_root)
            || (arc.has_proper_pos && src_upper && !unverified_fused_clitic));

    let proper_casing_bonus = if arc.is_canonical_brand {
        2.0
    } else if arc.has_proper_pos && tgt_upper && (!arc.has_common_pos || is_tdk_proper_root) {
        if arc.verified_proper || s0_favors_title || is_tdk_proper_root {
            1.0
        } else if !unverified_fused_clitic || is_title_case(&arc.target) {
            0.6
        } else {
            0.0
        }
    } else if arc.has_proper_pos && tgt_upper && arc.verified_proper {
        0.4
    } else {
        0.0
    };

    let apostrophe_bonus = if arc.has_apostrophe_edit && arc.has_proper_pos {
        if arc.verified_proper || !arc.has_common_twin {
            1.0
        } else {
            0.5
        }
    } else {
        0.0
    };

    let first_surface = arc.target.split_whitespace().next().unwrap_or("");
    let proper_root_fallback =
        (arc.has_proper_pos && !arc.head_root.is_empty()).then_some(arc.head_root.as_str());
    let casing_match = if arc.is_canonical_brand {
        1.0
    } else {
        casing_role_score(model, first_surface, first_lo, proper_root_fallback)
    };

    let extra_src_tokens = (arc.src_end.saturating_sub(arc.src_start).saturating_sub(1)) as f32;
    let split_valid_src_penalty =
        if arc.op == Some(SpanOp::Split) && arc.src_is_strict_valid && !arc.from_s6 {
            1.0
        } else {
            0.0
        };
    let min_morph_simplicity = if arc.is_morph_valid && arc.min_morphemes < u8::MAX {
        1.0 / (1.0 + f32::from(arc.min_morphemes))
    } else {
        0.0
    };
    let oov_or_circ = if arc.is_oov_harmony {
        arc.char_harmony_score
    } else if arc.has_circumflex_diff {
        -0.30
    } else {
        0.0
    };

    let is_deasc_op = arc.op == Some(SpanOp::Deascii);
    let non_deasc_edit = if is_deasc_op { 0.0 } else { arc.edit_distance };
    let deasc_edit = if is_deasc_op { arc.edit_distance } else { 0.0 };
    let carries_s4_margin = matches!(
        arc.op,
        Some(SpanOp::Deascii | SpanOp::ProperCasing | SpanOp::Apostrophe)
    );
    let deasc_s4_margin = if carries_s4_margin {
        arc.deasc_s4_margin.clamp(-6.0, 6.0)
    } else {
        0.0
    };
    let deasc_s4_positive = if carries_s4_margin && deasc_s4_margin > 0.0 {
        1.0
    } else {
        0.0
    };
    // Signed explicit-diacritic preservation for `SpanOp::Deascii` (`+1.0` when a strict-valid
    // restoration preserves every explicit Turkish diacritic of a partially-diacriticized input
    // like `çalisiyorum` → `çalışıyorum`, `-1.0` when a deasciification drops/flips an explicit
    // Turkish diacritic like `yaş` → `yas`, `0.0` on Identity/Split/Merge/Apostrophe/ProperCasing
    // to preserve exact Semi-Markov span-additivity).
    let preserves_tr_diacritics = if is_deasc_op && has_explicit_turkish_diacritic(&arc.source) {
        if arc.is_strict_valid && preserves_explicit_tr_diacritics(&arc.source, &arc.target) {
            1.0
        } else if !preserves_explicit_tr_diacritics(&arc.source, &arc.target) {
            -1.0
        } else {
            0.0
        }
    } else {
        0.0
    };

    [
        src_len * mean_uni_norm,
        src_len * uni_present_ratio,
        bi_left,
        bi_prev2,
        bi_right,
        bi_internal,
        if arc.is_identity { 1.0 } else { 0.0 },
        if clean_iv_identity { 1.0 } else { 0.0 },
        if clean_iv_identity && sent_has_diacritics {
            1.0
        } else {
            0.0
        },
        if arc.is_morph_valid { src_len } else { 0.0 },
        if arc.is_strict_valid { src_len } else { 0.0 },
        if arc.has_common_pos { src_len } else { 0.0 },
        proper_casing_bonus,
        apostrophe_bonus,
        casing_match,
        non_deasc_edit,
        if arc.from_s6 { 1.0 } else { 0.0 },
        if arc.from_s5 { 1.0 } else { 0.0 },
        extra_src_tokens,
        arc.merged_src_bigram_lift,
        split_valid_src_penalty,
        op_prior_cost(arc),
        min_morph_simplicity,
        oov_or_circ,
        deasc_s4_margin,
        deasc_s4_positive,
        preserves_tr_diacritics,
        deasc_edit,
    ]
}

/// Training hook (`train-hooks`): extracts the exact `NORM_DENSE_DIM`-element dense feature vector
/// scored by the `S7` span-lattice normalizer perceptron.
///
/// # Context Contract (Zero Train/Serve Skew)
/// - `prev2_lower` and `prev1_lower` are the **last two decoded target words' `.lower` forms**
///   emitted by the preceding Semi-Markov beam hypothesis (`""` at BOS). After a `1→2` split
///   `[w1, w2]`, `(prev2_lower, prev1_lower)` advances to `(w1, w2)`; after a `1→1` or `2→1` arc
///   `[w1]`, it advances to `(old_prev1, w1)`.
/// - `next1_lower` **must** be the **raw (un-normalized) input lookahead**
///   `kokek_core::phonology::kucult(next_word_token)` immediately following `arc.src_end` (or `""`
///   at EOS), **not** the gold or normalized next token, matching [`normalize_detailed`]'s exact
///   inference lookahead on dense feature `4` (`bi_right`).
#[cfg(feature = "train-hooks")]
pub fn extract_norm_dense_features(
    model: &NormalizationModel,
    prev2_lower: &str,
    prev1_lower: &str,
    next1_lower: &str,
    arc: &LatticeArc,
    sent_has_diacritics: bool,
) -> [f32; NORM_DENSE_DIM] {
    compute_norm_dense_features(
        model,
        prev2_lower,
        prev1_lower,
        next1_lower,
        arc,
        sent_has_diacritics,
    )
}

/// Zero-allocation stack hasher for `S7` sparse contextual perceptron features.
struct SparseKeyBuf {
    buf: [u8; 160],
    len: usize,
}

impl SparseKeyBuf {
    #[inline]
    fn new(tag: &[u8]) -> Self {
        let mut buf = [0u8; 160];
        let n = tag.len().min(160);
        buf[..n].copy_from_slice(&tag[..n]);
        Self { buf, len: n }
    }

    #[inline]
    fn push_field(&mut self, s: &str) {
        if self.len < self.buf.len() {
            self.buf[self.len] = 0x1F;
            self.len += 1;
        }
        let rem = self.buf.len().saturating_sub(self.len);
        let bytes = s.as_bytes();
        let take = bytes.len().min(rem);
        self.buf[self.len..self.len + take].copy_from_slice(&bytes[..take]);
        self.len += take;
    }

    #[inline]
    fn push_u8(&mut self, b: u8) {
        if self.len + 2 <= self.buf.len() {
            self.buf[self.len] = 0x1F;
            self.buf[self.len + 1] = b;
            self.len += 2;
        }
    }

    #[inline]
    fn finish(&self) -> u64 {
        fnv1a_64(&self.buf[..self.len])
    }
}

/// Emits the 7 left-context-independent `S7` sparse features (hoisted once per lattice arc in
/// [`decode_segment`] and combined verbatim with [`for_each_norm_sparse_dynamic`] in
/// [`extract_norm_sparse_features`], guaranteeing zero train/serve skew).
fn for_each_norm_sparse_static(
    source_lower: &str,
    next1_lower: &str,
    arc: &LatticeArc,
    mut emit: impl FnMut(u64),
) {
    let n1 = if next1_lower.is_empty() {
        "</s>"
    } else {
        next1_lower
    };
    let first_lo = arc.target_lowers.first().map_or("", String::as_str);
    let last_lo = arc.target_lowers.last().map_or("", String::as_str);
    let op_code = arc.op.map_or(0u8, SpanOp::code);

    // 1. Direct source -> target lexical rewrite bias.
    let mut k = SparseKeyBuf::new(b"NS:st");
    k.push_field(source_lower);
    k.push_field(first_lo);
    if arc.target_lowers.len() >= 2 {
        k.push_field(last_lo);
    }
    emit(k.finish());

    // 2. Source + SpanOp bias.
    let mut k = SparseKeyBuf::new(b"NS:op");
    k.push_u8(op_code);
    k.push_field(source_lower);
    emit(k.finish());

    // 4. Target last word + right lookahead word.
    let mut k = SparseKeyBuf::new(b"NS:tn1");
    k.push_field(last_lo);
    k.push_field(n1);
    emit(k.finish());

    // 8. Root + right lookahead.
    if !arc.head_root.is_empty() {
        let mut k = SparseKeyBuf::new(b"NS:rn1");
        k.push_field(&arc.head_root);
        k.push_field(n1);
        emit(k.finish());
    }

    // 10. POS tag + right lookahead.
    if arc.head_pos_tag != 0 {
        let mut k = SparseKeyBuf::new(b"NS:pos_n1");
        k.push_u8(arc.head_pos_tag);
        k.push_field(n1);
        emit(k.finish());
    }

    // 12. SpanOp + right lookahead.
    let mut k = SparseKeyBuf::new(b"NS:op_n1");
    k.push_u8(op_code);
    k.push_field(n1);
    emit(k.finish());

    // 13. Internal split pair bias for `1→2`/`1→3` splits.
    if arc.target_lowers.len() >= 2 {
        let mut k = SparseKeyBuf::new(b"NS:int");
        k.push_field(&arc.target_lowers[0]);
        k.push_field(&arc.target_lowers[1]);
        emit(k.finish());
    }
}

/// Emits the 6 left-context-dependent (`prev2`, `prev1`) `S7` sparse features shared verbatim by
/// [`decode_segment`] and [`extract_norm_sparse_features`].
#[inline]
fn for_each_norm_sparse_dynamic(
    prev2_lower: &str,
    prev1_lower: &str,
    next1_lower: &str,
    arc: &LatticeArc,
    mut emit: impl FnMut(u64),
) {
    let p1 = if prev1_lower.is_empty() {
        "<s>"
    } else {
        prev1_lower
    };
    let n1 = if next1_lower.is_empty() {
        "</s>"
    } else {
        next1_lower
    };
    let first_lo = arc.target_lowers.first().map_or("", String::as_str);
    let op_code = arc.op.map_or(0u8, SpanOp::code);

    // 3. Left word + target first word.
    let mut k = SparseKeyBuf::new(b"NS:p1t");
    k.push_field(p1);
    k.push_field(first_lo);
    emit(k.finish());

    // 5. Contextual trigram window (prev1, target_first, next1).
    let mut k = SparseKeyBuf::new(b"NS:p1tn1");
    k.push_field(p1);
    k.push_field(first_lo);
    k.push_field(n1);
    emit(k.finish());

    // 6. Skip-1 left context (prev2, target_first).
    if !prev2_lower.is_empty() {
        let mut k = SparseKeyBuf::new(b"NS:p2t");
        k.push_field(prev2_lower);
        k.push_field(first_lo);
        emit(k.finish());
    }

    // 7. Root + left word.
    if !arc.head_root.is_empty() {
        let mut k = SparseKeyBuf::new(b"NS:p1r");
        k.push_field(p1);
        k.push_field(&arc.head_root);
        emit(k.finish());
    }

    // 9. POS tag + left word.
    if arc.head_pos_tag != 0 {
        let mut k = SparseKeyBuf::new(b"NS:pos_p1");
        k.push_field(p1);
        k.push_u8(arc.head_pos_tag);
        emit(k.finish());
    }

    // 11. SpanOp + left word.
    let mut k = SparseKeyBuf::new(b"NS:op_p1");
    k.push_u8(op_code);
    k.push_field(p1);
    emit(k.finish());
}

/// Training hook (`train-hooks`): extracts all `S7` sparse contextual feature hashes for scoring
/// `arc` at `(prev2_lower, prev1_lower, next1_lower)`, appending hashes to `out`.
///
/// Shares the exact same internal emitters as [`normalize_detailed`], guaranteeing zero train/serve
/// skew.
///
/// # Context Contract (Zero Train/Serve Skew)
/// - `prev2_lower` and `prev1_lower` are the **last two decoded target words' `.lower` forms** from
///   the preceding Semi-Markov beam hypothesis (`""` at BOS).
/// - `next1_lower` **must** be the **raw (un-normalized) input lookahead**
///   `kokek_core::phonology::kucult(next_word_token)` immediately following `arc.src_end` (or `""`
///   at EOS), **not** the gold or normalized next token, matching [`normalize_detailed`]'s exact
///   inference lookahead on `NS:tn1`, `NS:p1tn1`, `NS:rn1`, `NS:pos_n1`, and `NS:op_n1`.
#[cfg(feature = "train-hooks")]
pub fn extract_norm_sparse_features(
    prev2_lower: &str,
    prev1_lower: &str,
    next1_lower: &str,
    arc: &LatticeArc,
    out: &mut Vec<u64>,
) {
    let source_lower = if arc.src_end == arc.src_start + 1 {
        lm_lower_token(&arc.source)
    } else {
        arc.source
            .split_whitespace()
            .map(lm_lower_token)
            .collect::<Vec<_>>()
            .join(" ")
    };
    for_each_norm_sparse_static(&source_lower, next1_lower, arc, |h| out.push(h));
    for_each_norm_sparse_dynamic(prev2_lower, prev1_lower, next1_lower, arc, |h| out.push(h));
}

#[inline]
fn active_norm_weights(model: &NormalizationModel) -> (&[f32], bool) {
    let hdr = model.header();
    let model_dense = model.norm_dense();
    let has_trained_s7 = (hdr.flags & FLAG_BOOTSTRAP) == 0 && model_dense.len() == NORM_DENSE_DIM;
    if has_trained_s7 {
        (model_dense, hdr.norm_sparse_count > 0)
    } else {
        (&DEFAULT_NORM_DENSE, false)
    }
}

#[derive(Clone)]
struct SemiHyp {
    score: f32,
    prev2: String,
    prev1: String,
    back_pos: usize,
    back_hyp: usize,
    arc_idx: usize,
}

#[inline]
fn cmp_semi_hyp(a: &SemiHyp, b: &SemiHyp) -> Ordering {
    b.score
        .total_cmp(&a.score)
        .then_with(|| a.prev1.cmp(&b.prev1))
        .then_with(|| a.prev2.cmp(&b.prev2))
        .then_with(|| a.arc_idx.cmp(&b.arc_idx))
}

fn advance_context(prev1: &str, target_lowers: &[String]) -> (String, String) {
    match target_lowers.len() {
        0 => (String::new(), prev1.to_owned()),
        1 => (prev1.to_owned(), target_lowers[0].clone()),
        k => (target_lowers[k - 2].clone(), target_lowers[k - 1].clone()),
    }
}

/// Decodes a single contiguous segment using Beam-10 2nd-order Semi-Markov Viterbi and appends
/// strictly non-identity [`SpanEdit`] entries to `edits`.
fn decode_segment(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    text: &str,
    seg_tokens: &[ProtectedToken<'_>],
    opts: &NormalizeOptions,
    edits: &mut Vec<SpanEdit>,
) {
    let n = seg_tokens.len();
    if n == 0 {
        return;
    }
    let lattice = build_segment_lattice_inner(analyzer, model, seg_tokens, Some(text), opts);

    // Fast-path when every position has only a single identity arc.
    if lattice
        .iter()
        .all(|arcs| arcs.len() == 1 && arcs[0].is_identity)
    {
        return;
    }

    let sent_has_diacritics = seg_tokens
        .iter()
        .any(|t| t.class == TokenClass::Word && has_any_turkish_letter(t.text));
    let raw_word_lowers: Vec<String> = seg_tokens
        .iter()
        .map(|t| {
            if t.class == TokenClass::Word {
                lm_lower_token(t.text)
            } else {
                String::new()
            }
        })
        .collect();

    // Precompute next lexical word index at or after every position `0..=n`.
    let mut next_word_at: Vec<Option<usize>> = vec![None; n + 1];
    let mut last_word: Option<usize> = None;
    for idx in (0..n).rev() {
        if seg_tokens[idx].class == TokenClass::Word {
            last_word = Some(idx);
        }
        next_word_at[idx] = last_word;
    }

    let (dense_weights, use_sparse) = active_norm_weights(model);

    let mut states: Vec<Vec<SemiHyp>> = vec![Vec::new(); n + 1];
    states[0].push(SemiHyp {
        score: 0.0,
        prev2: String::new(),
        prev1: String::new(),
        back_pos: 0,
        back_hyp: 0,
        arc_idx: 0,
    });

    for pos in 0..n {
        if states[pos].is_empty() {
            continue;
        }
        states[pos].sort_by(cmp_semi_hyp);
        states[pos].truncate(BEAM_WIDTH);

        let is_protected = seg_tokens[pos].class == TokenClass::Protected;
        let (left_states, right_states) = states.split_at_mut(pos + 1);
        let cur_beam = &left_states[pos];

        for (a_idx, arc) in lattice[pos].iter().enumerate() {
            let end_pos = arc.src_end;
            if end_pos <= pos || end_pos > n {
                continue;
            }
            let dest_states = &mut right_states[end_pos - (pos + 1)];
            if is_protected {
                for (h_idx, hyp) in cur_beam.iter().enumerate() {
                    let total = hyp.score;
                    if let Some(existing) = dest_states
                        .iter_mut()
                        .find(|e| e.prev1 == hyp.prev1 && e.prev2 == hyp.prev2)
                    {
                        if total > existing.score {
                            existing.score = total;
                            existing.back_pos = pos;
                            existing.back_hyp = h_idx;
                            existing.arc_idx = a_idx;
                        }
                    } else {
                        dest_states.push(SemiHyp {
                            score: total,
                            prev2: hyp.prev2.clone(),
                            prev1: hyp.prev1.clone(),
                            back_pos: pos,
                            back_hyp: h_idx,
                            arc_idx: a_idx,
                        });
                    }
                }
                continue;
            }

            let next1_lower = next_word_at
                .get(end_pos)
                .copied()
                .flatten()
                .and_then(|wi| raw_word_lowers.get(wi))
                .map_or("", String::as_str);
            let source_lower_owned: String;
            let source_lower: &str = if arc.src_end == pos + 1 {
                &raw_word_lowers[pos]
            } else {
                source_lower_owned = arc
                    .source
                    .split_whitespace()
                    .map(lm_lower_token)
                    .collect::<Vec<_>>()
                    .join(" ");
                &source_lower_owned
            };

            // Hoist all left-context-independent dense (22/24) + sparse (7/13) scores ONCE per arc.
            let base_dense =
                compute_norm_dense_features(model, "", "", next1_lower, arc, sent_has_diacritics);
            let w2 = dense_weights.get(2).copied().unwrap_or(0.0);
            let w3 = dense_weights.get(3).copied().unwrap_or(0.0);
            let mut static_score = 0.0f32;
            for (k, (&w, &f)) in dense_weights.iter().zip(base_dense.iter()).enumerate() {
                if k != 2 && k != 3 {
                    static_score += w * f;
                }
            }
            if use_sparse {
                for_each_norm_sparse_static(source_lower, next1_lower, arc, |h| {
                    static_score += model.norm_sparse(h);
                });
            }
            let first_lo = arc.target_lowers.first().map_or("", String::as_str);

            for (h_idx, hyp) in cur_beam.iter().enumerate() {
                let bi_left = if first_lo.is_empty() {
                    0.0
                } else {
                    let prev1_key = if hyp.prev1.is_empty() {
                        "<s>"
                    } else {
                        hyp.prev1.as_str()
                    };
                    model.bigram_lift(prev1_key, first_lo)
                };
                let bi_prev2 = if hyp.prev2.is_empty() || first_lo.is_empty() {
                    0.0
                } else {
                    model.bigram_lift(&hyp.prev2, first_lo)
                };
                let mut step_score = static_score + w2 * bi_left + w3 * bi_prev2;
                if use_sparse {
                    for_each_norm_sparse_dynamic(&hyp.prev2, &hyp.prev1, next1_lower, arc, |h| {
                        step_score += model.norm_sparse(h);
                    });
                }
                let (new_prev2, new_prev1) = advance_context(&hyp.prev1, &arc.target_lowers);
                let total = hyp.score + step_score;

                if let Some(existing) = dest_states
                    .iter_mut()
                    .find(|e| e.prev1 == new_prev1 && e.prev2 == new_prev2)
                {
                    if total > existing.score {
                        existing.score = total;
                        existing.back_pos = pos;
                        existing.back_hyp = h_idx;
                        existing.arc_idx = a_idx;
                    }
                } else {
                    dest_states.push(SemiHyp {
                        score: total,
                        prev2: new_prev2,
                        prev1: new_prev1,
                        back_pos: pos,
                        back_hyp: h_idx,
                        arc_idx: a_idx,
                    });
                }
            }
        }
    }

    if states[n].is_empty() {
        return;
    }
    states[n].sort_by(cmp_semi_hyp);

    // Backtrack winning arc path from `n` back to `0`.
    let mut chosen: Vec<(usize, usize)> = Vec::new();
    let mut cur_pos = n;
    let mut cur_hyp_idx = 0usize;
    while cur_pos > 0 {
        let Some(hyp) = states[cur_pos].get(cur_hyp_idx) else {
            break;
        };
        chosen.push((hyp.back_pos, hyp.arc_idx));
        let next_pos = hyp.back_pos;
        let next_hyp = hyp.back_hyp;
        if next_pos >= cur_pos {
            break;
        }
        cur_pos = next_pos;
        cur_hyp_idx = next_hyp;
    }
    chosen.reverse();

    // Emit strictly non-identity `SpanEdit` entries in ascending byte order.
    for (pos, a_idx) in chosen {
        let Some(arc) = lattice.get(pos).and_then(|v| v.get(a_idx)) else {
            continue;
        };
        let Some(op) = arc.op else {
            continue;
        };
        let Some(first_tok) = seg_tokens.get(arc.src_start) else {
            continue;
        };
        let Some(last_tok) = seg_tokens.get(arc.src_end.saturating_sub(1)) else {
            continue;
        };
        let byte_start = first_tok.start;
        let byte_end = last_tok.end;
        let Some(orig_slice) = text.get(byte_start..byte_end) else {
            continue;
        };
        if arc.target == orig_slice {
            continue;
        }
        edits.push(SpanEdit {
            source_start: byte_start,
            source_end: byte_end,
            source: orig_slice.to_owned(),
            target: arc.target.clone(),
            op,
        });
    }
}

#[inline]
fn is_sentence_boundary_punct(text: &str) -> bool {
    text.starts_with('.') || matches!(text, "!" | "?" | "…")
}

/// Normalizes Turkish `text` using the Semi-Markov span-lattice decoder and returns both the
/// rewritten text and the exact ordered list of non-identity [`SpanEdit`]s.
///
/// Splicing `edits` into `text` is structurally guaranteed to reproduce `NormalizedSentence::text`
/// byte-for-byte, and `edits.is_empty()` holds iff `NormalizedSentence::text == text`.
pub fn normalize_detailed(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    text: &str,
    opts: &NormalizeOptions,
) -> NormalizedSentence {
    if text.is_empty() {
        return NormalizedSentence {
            text: String::new(),
            edits: Vec::new(),
        };
    }

    let protected = scan_protected_tokens(text);
    if protected.is_empty() {
        return NormalizedSentence {
            text: text.to_owned(),
            edits: Vec::new(),
        };
    }

    let mut edits: Vec<SpanEdit> = Vec::new();
    let mut seg_start = 0usize;
    let mut prev_end: Option<usize> = None;

    for (idx, tok) in protected.iter().enumerate() {
        if let Some(pe) = prev_end
            && let Some(gap) = text.get(pe..tok.start)
            && gap.contains('\n')
            && seg_start < idx
        {
            decode_segment(
                analyzer,
                model,
                text,
                &protected[seg_start..idx],
                opts,
                &mut edits,
            );
            seg_start = idx;
        }

        if tok.class == TokenClass::Protected && is_sentence_boundary_punct(tok.text) {
            if seg_start < idx {
                decode_segment(
                    analyzer,
                    model,
                    text,
                    &protected[seg_start..idx],
                    opts,
                    &mut edits,
                );
            }
            seg_start = idx + 1;
        }

        prev_end = Some(tok.end);
    }

    if seg_start < protected.len() {
        decode_segment(
            analyzer,
            model,
            text,
            &protected[seg_start..],
            opts,
            &mut edits,
        );
    }

    if edits.is_empty() {
        return NormalizedSentence {
            text: text.to_owned(),
            edits,
        };
    }

    let slices: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| (e.source_start, e.source_end, e.target.as_str()))
        .collect();
    let normalized = splice_tokens(text, &protected, &slices);
    NormalizedSentence {
        text: normalized,
        edits,
    }
}

/// Normalizes Turkish `text` using the Semi-Markov span-lattice decoder and returns the rewritten
/// string directly.
pub fn normalize_text(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    text: &str,
    opts: &NormalizeOptions,
) -> String {
    normalize_detailed(analyzer, model, text, opts).text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tdk_no_quote_table_is_strictly_sorted() {
        for pair in TDK_NO_QUOTE_PROPER_ROOTS.windows(2) {
            assert!(
                pair[0] < pair[1],
                "TDK_NO_QUOTE_PROPER_ROOTS not sorted: {:?} >= {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn consonant_skeleton_matches_s5_convention() {
        assert_eq!(consonant_skeleton_inner("karşmda"), "krsmd");
        assert_eq!(consonant_skeleton_inner("karşımda"), "krsmd");
        assert_eq!(consonant_skeleton_inner("braz"), "brz");
        assert_eq!(consonant_skeleton_inner("biraz"), "brz");
        assert_eq!(consonant_skeleton_inner("zayflayaym"), "zyflyym");
        assert_eq!(consonant_skeleton_inner("zayıflayayım"), "zyflyym");
        assert_eq!(consonant_skeleton_inner("doyasna"), "dysn");
        assert_eq!(consonant_skeleton_inner("doyasına"), "dysn");
        assert_eq!(consonant_skeleton_inner("arkadaş"), "arkds");
        assert_eq!(consonant_skeleton_inner("İstanbul"), "istnbl");
        assert_eq!(consonant_skeleton_inner("örnek"), "ornk");
        assert_eq!(consonant_skeleton_inner("önemli"), "onml");
        assert_eq!(consonant_skeleton_inner("üniversite"), "unvrst");
    }
}
