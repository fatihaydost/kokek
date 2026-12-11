//! Opt-in colloquial and social-media normalizer backing [`AnalysisMode::Informal`].
//!
//! Strictly isolated from [`AnalysisMode::Strict`] (Zemberek 0.20.1 segmentation-level parity,
//! ADR-0006) and [`AnalysisMode::Flexible`] (J2+J1 diacritic restoration). Four-stage architecture:
//!
//! 1. **Letter elongation collapser** (`collapse_elongations`): collapses runs of `>= 3` identical
//!    Turkish letters into 1- and 2-letter candidates (capped at 4 elongated groups, `<= 16`
//!    variants), preserving valid 2-letter roots (`saat`, `teşekkür`, `madde`, `hakkım`, `sessiz`).
//! 2. **Spoken Turkish verb contraction expander**: deterministic `-AcAk` future (`yapcam`,
//!    `gidicem`, `gelcez`, `alcan`, `okuycam`, `dicem`, `yicem`, `yapmıcam`, `gelmicem`) and
//!    `-Iyor` progressive `-r`-drop (`geliyom`, `yapıyon`, `biliyo`, `gidiyoz`, `geliyolar`,
//!    `gidiyodum`, `biliyomuş`, `bilmiyom`, `olmuyo`) rules, plus fused verb+question clitics
//!    (`olcakmı`, `yapcakmısın`, `geliyomusun`). Every candidate is verified through the lexicon
//!    and CSR automaton (`Pos::Verb` + `Fut`/`Prog1`, Tier-2 root).
//! 3. **Curated static colloquial & fused lexicon**: ~130 zero-dependency entries covering
//!    single-token informal abbreviations/misspellings (`deil`, `bi`, `tmm`, `slm`, `mrb`,
//!    `herkez`, `malesef`, `süpriz`, `yanlız`, `yalnış`, ...) and multi-word fused expressions
//!    (`herşey` → `her şey`, `bişey` → `bir şey`, `hiçbişey` → `hiçbir şey`, `saol` → `sağ ol`,
//!    `noluyo` → `ne oluyor`, `napıyosun` → `ne yapıyorsun`, `hoşgeldin` → `hoş geldin`, ...).
//! 4. **Formal homograph protection & candidate-union scoring**: protected tokens (`#hashtag`,
//!    `@mention`, URLs, emails, Roman numerals, dotted abbreviations, numerals) are untouched;
//!    valid Tier-2 formal homographs (`direk`, `ark`, `foto`) retain their exact parses while
//!    informal alternatives enter the Viterbi candidate union with `INFORMAL_PENALTY`.
//!
//! ### Multi-word expansion semantics
//! - [`Analyzer::analyze_with_mode`] (`AnalysisMode::Informal`) returns single-word analyses of
//!   the deterministic lexical head of a fused expression (e.g., `herşeyi` → `şey+i [Acc]`,
//!   `noluyo` → `ol+uyor`, `olcakmı` → `ol+acak`).
//! - [`Analyzer::disambiguate`] / [`Analyzer::disambiguate_detailed`] preserve the 1:1 token
//!   length contract by running Viterbi over the expanded context and returning the disambiguated
//!   head analysis for each input token.
//! - [`Analyzer::restore_diacritics`] (under `AnalysisMode::Informal`) expands multi-word forms
//!   inline while preserving original casing, whitespace, punctuation, hashtags, mentions, and URLs.
//! - [`Analyzer::analyze_text`] (under `AnalysisMode::Informal`) emits one [`Token`] per expanded
//!   component sharing the source span's byte offsets (`start <= end <= text.len()`).

use std::borrow::Cow;

use crate::analyze::flexible::FlexiblePolicy;
use crate::analyze::search::AZAMI_KELIME_BAYT;
use crate::analyze::{AnalysisMode, Analyzer, Token, fallback_root};
use crate::automaton::{Analysis, MorphemeId};
use crate::disambig::{Cumle, yuzey_w_w3};
use crate::normalize::{adaylardan_yuzey, analiz_yuzeyi};
use crate::phonology::{
    ascii_katlanabilir_mi, kesme_mi, kucult, sapkasiz, turkce_buyut_harf, unlu_mu,
};
use crate::tokenize::sentence_spans;
use crate::types::{Pos, Span, SpanKind};
#[cfg(feature = "ud")]
use crate::ud::Reading;

/// Viterbi score penalty applied to informal alternatives when a valid Tier-2 formal parse exists
/// (e.g., `"direk"` [Noun] vs `"direkt"` [Adv/Adj]).
pub(crate) const INFORMAL_PENALTY: f32 = 8.0;

/// Maximum number of `>= 3`-char elongated groups expanded combinatorially (`2^4 = 16` variants).
const MAX_ELONG_GROUPS: usize = 4;

/// Maximum byte length of a single token considered for informal rewriting.
const MAX_INFORMAL_WORD_BYTES: usize = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryPolicy {
    /// Unambiguous colloquial spelling or `non-tdk` form; applies directly.
    Direct,
    /// Short informal abbreviation; suppressed on ALL-CAPS acronyms (e.g., `TSK`, `BI`, `NYSE`, `KCK`)
    /// and mid-sentence Title-case proper names.
    AbbrevGuarded,
    /// Valid Tier-2 formal Turkish word (`direk`, `ark`, `foto`); never replaces `Strict` parses,
    /// enters the candidate union with [`INFORMAL_PENALTY`].
    SoftHomograph,
}

struct SingleEntry {
    key: &'static str,
    target: &'static str,
    policy: EntryPolicy,
}

struct MultiEntry {
    key: &'static str,
    parts: &'static [&'static str],
    head_idx: usize,
    policy: EntryPolicy,
}

struct StemMisspelling {
    wrong: &'static str,
    right: &'static str,
    /// When `true` and the remaining tail starts with `'d'`, also test `'t'` (e.g., `herkezden` → `herkesten`).
    devoice_d: bool,
}

/// Curated single-token colloquial abbreviations and common misspellings (zero external deps).
const SINGLE_LEXICON: &[SingleEntry] = &[
    // Negation & core function words
    SingleEntry {
        key: "deil",
        target: "değil",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "diil",
        target: "değil",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "dğl",
        target: "değil",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "dgl",
        target: "değil",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "bi",
        target: "bir",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "cnk",
        target: "çünkü",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "çünki",
        target: "çünkü",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "cunki",
        target: "çünkü",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "ztn",
        target: "zaten",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "fln",
        target: "falan",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "kdr",
        target: "kadar",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "icn",
        target: "için",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "içn",
        target: "için",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "smd",
        target: "şimdi",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "şmd",
        target: "şimdi",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "snr",
        target: "sonra",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "snra",
        target: "sonra",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "onc",
        target: "önce",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "bnc",
        target: "bence",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "nie",
        target: "niye",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "yksa",
        target: "yoksa",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "snki",
        target: "sanki",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "yni",
        target: "yani",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "nyse",
        target: "neyse",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "aslnda",
        target: "aslında",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "msla",
        target: "mesela",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "bikaç",
        target: "birkaç",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "bikac",
        target: "birkaç",
        policy: EntryPolicy::Direct,
    },
    // Conversational greetings, particles, affirmations
    SingleEntry {
        key: "tmm",
        target: "tamam",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "slm",
        target: "selam",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "slmlar",
        target: "selamlar",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "mrb",
        target: "merhaba",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "mrhb",
        target: "merhaba",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "eyw",
        target: "eyvallah",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "eyv",
        target: "eyvallah",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "valla",
        target: "vallahi",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "vallaha",
        target: "vallahi",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "hakkaten",
        target: "hakikaten",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "heralde",
        target: "herhalde",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "herhal",
        target: "herhalde",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "glba",
        target: "galiba",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "galba",
        target: "galiba",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "malesef",
        target: "maalesef",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "pki",
        target: "peki",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "evt",
        target: "evet",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "hyr",
        target: "hayır",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "tşk",
        target: "teşekkürler",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "tsk",
        target: "teşekkürler",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "ltf",
        target: "lütfen",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "ltfn",
        target: "lütfen",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "gnydn",
        target: "günaydın",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "tbrk",
        target: "tebrikler",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "ozr",
        target: "özür",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "grşrz",
        target: "görüşürüz",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "grsrz",
        target: "görüşürüz",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "inş",
        target: "inşallah",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "mşlh",
        target: "maşallah",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "mslh",
        target: "maşallah",
        policy: EntryPolicy::AbbrevGuarded,
    },
    // Shortened verbs, adjectives, adverbs, nouns
    SingleEntry {
        key: "blyrm",
        target: "biliyorum",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "blmm",
        target: "bilmem",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "olr",
        target: "olur",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "olmz",
        target: "olmaz",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "olblr",
        target: "olabilir",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "gzl",
        target: "güzel",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "ksnlkle",
        target: "kesinlikle",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "ksn",
        target: "kesin",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "grcktn",
        target: "gerçekten",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "grçktn",
        target: "gerçekten",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "arkds",
        target: "arkadaş",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "arkdş",
        target: "arkadaş",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "prblm",
        target: "problem",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "msj",
        target: "mesaj",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "tlf",
        target: "telefon",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "nrml",
        target: "normal",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "byk",
        target: "büyük",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "kck",
        target: "küçük",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "spr",
        target: "süper",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "hrka",
        target: "harika",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "cbk",
        target: "çabuk",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "dkkt",
        target: "dikkat",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "kndne",
        target: "kendine",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "bgn",
        target: "bugün",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "yrn",
        target: "yarın",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "aksm",
        target: "akşam",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "sbh",
        target: "sabah",
        policy: EntryPolicy::AbbrevGuarded,
    },
    SingleEntry {
        key: "gce",
        target: "gece",
        policy: EntryPolicy::AbbrevGuarded,
    },
    // High-frequency Turkish orthography errors
    SingleEntry {
        key: "yanlız",
        target: "yalnız",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "yanliz",
        target: "yalnız",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "yalnış",
        target: "yanlış",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "yalnis",
        target: "yanlış",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "herkez",
        target: "herkes",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "herkeze",
        target: "herkese",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "şarz",
        target: "şarj",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "sarz",
        target: "şarj",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "egsoz",
        target: "egzoz",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "süpriz",
        target: "sürpriz",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "supriz",
        target: "sürpriz",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "orjinal",
        target: "orijinal",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "traş",
        target: "tıraş",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "kiprik",
        target: "kirpik",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "stajer",
        target: "stajyer",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "antreman",
        target: "antrenman",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "piskoloji",
        target: "psikoloji",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "eşortman",
        target: "eşofman",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "esortman",
        target: "eşofman",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "şöför",
        target: "şoför",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "döküman",
        target: "doküman",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "kontür",
        target: "kontör",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "pardesü",
        target: "pardösü",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "meyva",
        target: "meyve",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "ayriyetten",
        target: "ayrıyeten",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "filim",
        target: "film",
        policy: EntryPolicy::Direct,
    },
    SingleEntry {
        key: "eşki",
        target: "ekşi",
        policy: EntryPolicy::Direct,
    },
    // Formal homographs: NEVER blindly overwrite Strict Tier-2 parses; join candidate union with INFORMAL_PENALTY
    SingleEntry {
        key: "direk",
        target: "direkt",
        policy: EntryPolicy::SoftHomograph,
    },
    SingleEntry {
        key: "ark",
        target: "arkadaş",
        policy: EntryPolicy::SoftHomograph,
    },
    SingleEntry {
        key: "foto",
        target: "fotoğraf",
        policy: EntryPolicy::SoftHomograph,
    },
];

/// Curated multi-word fused colloquial expressions.
const MULTI_LEXICON: &[MultiEntry] = &[
    // `her şey` / `bir şey` / `hiçbir şey` (exact + common inflections)
    MultiEntry {
        key: "herşey",
        parts: &["her", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hersey",
        parts: &["her", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "herşeyi",
        parts: &["her", "şeyi"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "herseyi",
        parts: &["her", "şeyi"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "herşeyin",
        parts: &["her", "şeyin"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "herseyin",
        parts: &["her", "şeyin"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "bişey",
        parts: &["bir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "bisey",
        parts: &["bir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "birşey",
        parts: &["bir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "birsey",
        parts: &["bir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "bişeyi",
        parts: &["bir", "şeyi"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "biseyi",
        parts: &["bir", "şeyi"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "bişeyler",
        parts: &["bir", "şeyler"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "biseyler",
        parts: &["bir", "şeyler"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "bişi",
        parts: &["bir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "bisi",
        parts: &["bir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "bişiler",
        parts: &["bir", "şeyler"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hiçbişey",
        parts: &["hiçbir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hicbisey",
        parts: &["hiçbir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hiçbirşey",
        parts: &["hiçbir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hicbirsey",
        parts: &["hiçbir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hiçbişi",
        parts: &["hiçbir", "şey"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    // `sağ ol` family
    MultiEntry {
        key: "saol",
        parts: &["sağ", "ol"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "sağol",
        parts: &["sağ", "ol"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "sagol",
        parts: &["sağ", "ol"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "saolun",
        parts: &["sağ", "olun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "sağolun",
        parts: &["sağ", "olun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "sagolun",
        parts: &["sağ", "olun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "saolasın",
        parts: &["sağ", "olasın"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "saolasin",
        parts: &["sağ", "olasın"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "sağolasın",
        parts: &["sağ", "olasın"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "sagolasin",
        parts: &["sağ", "olasın"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "saolsun",
        parts: &["sağ", "olsun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "sağolsun",
        parts: &["sağ", "olsun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    // `ne oluyor` / `ne oldu` / `ne olacak` / `ne haber`
    MultiEntry {
        key: "noluyo",
        parts: &["ne", "oluyor"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "noluyor",
        parts: &["ne", "oluyor"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "noldu",
        parts: &["ne", "oldu"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "nolcak",
        parts: &["ne", "olacak"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "nolucak",
        parts: &["ne", "olacak"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "nolacak",
        parts: &["ne", "olacak"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "nolmuş",
        parts: &["ne", "olmuş"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "nolmus",
        parts: &["ne", "olmuş"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "nolur",
        parts: &["ne", "olur"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "noolur",
        parts: &["ne", "olur"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "naber",
        parts: &["ne", "haber"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "nbr",
        parts: &["ne", "haber"],
        head_idx: 1,
        policy: EntryPolicy::AbbrevGuarded,
    },
    // `ne yapıyorsun` / `ne yapacağım` family
    MultiEntry {
        key: "napıyosun",
        parts: &["ne", "yapıyorsun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napiyosun",
        parts: &["ne", "yapıyorsun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıyon",
        parts: &["ne", "yapıyorsun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napiyon",
        parts: &["ne", "yapıyorsun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "nabıyon",
        parts: &["ne", "yapıyorsun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "nabiyon",
        parts: &["ne", "yapıyorsun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıyorsun",
        parts: &["ne", "yapıyorsun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napiyorsun",
        parts: &["ne", "yapıyorsun"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıyo",
        parts: &["ne", "yapıyor"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napiyo",
        parts: &["ne", "yapıyor"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıyor",
        parts: &["ne", "yapıyor"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıyom",
        parts: &["ne", "yapıyorum"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napiyom",
        parts: &["ne", "yapıyorum"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıyoz",
        parts: &["ne", "yapıyoruz"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napiyoz",
        parts: &["ne", "yapıyoruz"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıyosunuz",
        parts: &["ne", "yapıyorsunuz"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napiyosunuz",
        parts: &["ne", "yapıyorsunuz"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıcam",
        parts: &["ne", "yapacağım"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napicam",
        parts: &["ne", "yapacağım"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napcam",
        parts: &["ne", "yapacağım"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napacağım",
        parts: &["ne", "yapacağım"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıcaz",
        parts: &["ne", "yapacağız"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napicaz",
        parts: &["ne", "yapacağız"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napcaz",
        parts: &["ne", "yapacağız"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıcan",
        parts: &["ne", "yapacaksın"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napican",
        parts: &["ne", "yapacaksın"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napcan",
        parts: &["ne", "yapacaksın"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napıcak",
        parts: &["ne", "yapacak"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napicak",
        parts: &["ne", "yapacak"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napcak",
        parts: &["ne", "yapacak"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "naptın",
        parts: &["ne", "yaptın"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "naptin",
        parts: &["ne", "yaptın"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "naptı",
        parts: &["ne", "yaptı"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "napti",
        parts: &["ne", "yaptı"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "naptık",
        parts: &["ne", "yaptık"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "naptiniz",
        parts: &["ne", "yaptınız"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "naptınız",
        parts: &["ne", "yaptınız"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    // Fused greetings & TDK-separate compounds
    MultiEntry {
        key: "hoşgeldin",
        parts: &["hoş", "geldin"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hosgeldin",
        parts: &["hoş", "geldin"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hoşgeldiniz",
        parts: &["hoş", "geldiniz"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hosgeldiniz",
        parts: &["hoş", "geldiniz"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hoşbulduk",
        parts: &["hoş", "bulduk"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hosbulduk",
        parts: &["hoş", "bulduk"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hoşbuldum",
        parts: &["hoş", "buldum"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hoşçakal",
        parts: &["hoşça", "kal"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hoscakal",
        parts: &["hoşça", "kal"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "hoşçakalın",
        parts: &["hoşça", "kalın"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "peşpeşe",
        parts: &["peş", "peşe"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "pespese",
        parts: &["peş", "peşe"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "ardarda",
        parts: &["art", "arda"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "yanyana",
        parts: &["yan", "yana"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "haftasonu",
        parts: &["hafta", "sonu"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "haftasonları",
        parts: &["hafta", "sonları"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "haftasonlari",
        parts: &["hafta", "sonları"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "yinede",
        parts: &["yine", "de"],
        head_idx: 0,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "biara",
        parts: &["bir", "ara"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "bitane",
        parts: &["bir", "tane"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "biyer",
        parts: &["bir", "yer"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "biyere",
        parts: &["bir", "yere"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
    MultiEntry {
        key: "biyerde",
        parts: &["bir", "yerde"],
        head_idx: 1,
        policy: EntryPolicy::Direct,
    },
];

/// Productive misspelled stems whose inflected forms (`süprizler`, `şarzım`, `herkezden`,
/// `yanlızlık`, `yalnışlıkla`, `orjinali`, ...) are rewritten when verified by the automaton.
const STEM_MISSPELLINGS: &[StemMisspelling] = &[
    StemMisspelling {
        wrong: "süpriz",
        right: "sürpriz",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "supriz",
        right: "sürpriz",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "şarz",
        right: "şarj",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "sarz",
        right: "şarj",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "herkez",
        right: "herkes",
        devoice_d: true,
    },
    StemMisspelling {
        wrong: "yanlız",
        right: "yalnız",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "yanliz",
        right: "yalnız",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "yalnış",
        right: "yanlış",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "yalnis",
        right: "yanlış",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "orjinal",
        right: "orijinal",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "egsoz",
        right: "egzoz",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "antreman",
        right: "antrenman",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "stajer",
        right: "stajyer",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "piskoloji",
        right: "psikoloji",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "eşortman",
        right: "eşofman",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "esortman",
        right: "eşofman",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "kiprik",
        right: "kirpik",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "traş",
        right: "tıraş",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "şöför",
        right: "şoför",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "döküman",
        right: "doküman",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "pardesü",
        right: "pardösü",
        devoice_d: false,
    },
    StemMisspelling {
        wrong: "kontür",
        right: "kontör",
        devoice_d: false,
    },
];

/// Productive fused `herşey*` / `bişey*` / `birşey*` / `hiçbişey*` prefixes.
const FUSED_SEY_PREFIXES: &[(&str, &str)] = &[
    ("hiçbirşey", "hiçbir"),
    ("hicbirsey", "hiçbir"),
    ("hiçbişey", "hiçbir"),
    ("hicbisey", "hiçbir"),
    ("herşey", "her"),
    ("hersey", "her"),
    ("birşey", "bir"),
    ("birsey", "bir"),
    ("bişey", "bir"),
    ("bisey", "bir"),
];

/// Fused verb + question clitic endings (`olcakmı` → `olacak mı`, `yapcakmısın` → `yapacak mısın`).
const FUSED_QUESTION_CLITICS: &[(&str, &str)] = &[
    ("mısınız", "mısınız"),
    ("misiniz", "misiniz"),
    ("musunuz", "musunuz"),
    ("müsünüz", "müsünüz"),
    ("misiniz", "misiniz"),
    ("mıyım", "mıyım"),
    ("miyim", "miyim"),
    ("muyum", "muyum"),
    ("müyüm", "müyüm"),
    ("mıyız", "mıyız"),
    ("miyiz", "miyiz"),
    ("muyuz", "muyuz"),
    ("müyüz", "müyüz"),
    ("mısın", "mısın"),
    ("misin", "misin"),
    ("musun", "musun"),
    ("müsün", "müsün"),
    ("mı", "mı"),
    ("mi", "mi"),
    ("mu", "mu"),
    ("mü", "mü"),
];

/// Future `-AcAk` contraction pattern kind.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FutKind {
    /// Full vowel retained: `-AcAm`, `-AcAn`, `-AcAz`, `-AcAnIz`.
    FullVowel,
    /// Narrowed high vowel before `c`: `-IcAm`, `-IcAn`, `-IcAz`, `-IcAk...` (positive or negative).
    Narrowed(char),
    /// Vowel dropped before `c`: `-cAm`, `-cAn`, `-cAz`, `-cAk...`.
    Syncopated,
}

struct FutRule {
    suffix: &'static str,
    standard: &'static str,
    back: bool,
    kind: FutKind,
}

/// Spoken Turkish future `-AcAk` contraction suffix rules (ordered longest-first within groups).
const FUT_RULES: &[FutRule] = &[
    // Full vowel retained (`yapacam`, `gidecem`, `gelicez`, `alacan`)
    FutRule {
        suffix: "acanız",
        standard: "acaksınız",
        back: true,
        kind: FutKind::FullVowel,
    },
    FutRule {
        suffix: "acaniz",
        standard: "acaksınız",
        back: true,
        kind: FutKind::FullVowel,
    },
    FutRule {
        suffix: "eceniz",
        standard: "eceksiniz",
        back: false,
        kind: FutKind::FullVowel,
    },
    FutRule {
        suffix: "acam",
        standard: "acağım",
        back: true,
        kind: FutKind::FullVowel,
    },
    FutRule {
        suffix: "acan",
        standard: "acaksın",
        back: true,
        kind: FutKind::FullVowel,
    },
    FutRule {
        suffix: "acaz",
        standard: "acağız",
        back: true,
        kind: FutKind::FullVowel,
    },
    FutRule {
        suffix: "ecem",
        standard: "eceğim",
        back: false,
        kind: FutKind::FullVowel,
    },
    FutRule {
        suffix: "ecen",
        standard: "eceksin",
        back: false,
        kind: FutKind::FullVowel,
    },
    FutRule {
        suffix: "ecez",
        standard: "eceğiz",
        back: false,
        kind: FutKind::FullVowel,
    },
    // Narrowed back (`-ıcam`, `-ucam`, ASCII `-icam`, plus negative `-mıcam` / `-micam`)
    FutRule {
        suffix: "ıcaksınız",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaksınız",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icaksiniz",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaksiniz",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "ıcaksın",
        standard: "acaksın",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaksın",
        standard: "acaksın",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icaksin",
        standard: "acaksın",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaksin",
        standard: "acaksın",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "ıcaklar",
        standard: "acaklar",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaklar",
        standard: "acaklar",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icaklar",
        standard: "acaklar",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ıcaktım",
        standard: "acaktım",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaktım",
        standard: "acaktım",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icaktim",
        standard: "acaktım",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaktim",
        standard: "acaktım",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "ıcaktın",
        standard: "acaktın",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaktın",
        standard: "acaktın",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icaktin",
        standard: "acaktın",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ıcaktık",
        standard: "acaktık",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaktık",
        standard: "acaktık",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icaktik",
        standard: "acaktık",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ıcaktı",
        standard: "acaktı",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaktı",
        standard: "acaktı",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icakti",
        standard: "acaktı",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucakti",
        standard: "acaktı",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "ıcakmış",
        standard: "acakmış",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucakmış",
        standard: "acakmış",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icakmis",
        standard: "acakmış",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucakmis",
        standard: "acakmış",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "ıcaksa",
        standard: "acaksa",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaksa",
        standard: "acaksa",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icaksa",
        standard: "acaksa",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ıcanız",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucanız",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icaniz",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ıcam",
        standard: "acağım",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucam",
        standard: "acağım",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icam",
        standard: "acağım",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ıcan",
        standard: "acaksın",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucan",
        standard: "acaksın",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "ican",
        standard: "acaksın",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ıcaz",
        standard: "acağız",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucaz",
        standard: "acağız",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icaz",
        standard: "acağız",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ıcak",
        standard: "acak",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    FutRule {
        suffix: "ucak",
        standard: "acak",
        back: true,
        kind: FutKind::Narrowed('u'),
    },
    FutRule {
        suffix: "icak",
        standard: "acak",
        back: true,
        kind: FutKind::Narrowed('ı'),
    },
    // Narrowed front (`-icem`, `-ücem`, ASCII `-ucem`, plus negative `-micem` / `-mücem`)
    FutRule {
        suffix: "iceksiniz",
        standard: "eceksiniz",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "üceksiniz",
        standard: "eceksiniz",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "uceksiniz",
        standard: "eceksiniz",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "iceksin",
        standard: "eceksin",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "üceksin",
        standard: "eceksin",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "uceksin",
        standard: "eceksin",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icekler",
        standard: "ecekler",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücekler",
        standard: "ecekler",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "ucekler",
        standard: "ecekler",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icektim",
        standard: "ecektim",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücektim",
        standard: "ecektim",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "ucektim",
        standard: "ecektim",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icektin",
        standard: "ecektin",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücektin",
        standard: "ecektin",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icektik",
        standard: "ecektik",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücektik",
        standard: "ecektik",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icekti",
        standard: "ecekti",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücekti",
        standard: "ecekti",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "ucekti",
        standard: "ecekti",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icekmiş",
        standard: "ecekmiş",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücekmiş",
        standard: "ecekmiş",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icekmis",
        standard: "ecekmiş",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ucekmis",
        standard: "ecekmiş",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icekse",
        standard: "ecekse",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücekse",
        standard: "ecekse",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "ucekse",
        standard: "ecekse",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "iceniz",
        standard: "eceksiniz",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "üceniz",
        standard: "eceksiniz",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icem",
        standard: "eceğim",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücem",
        standard: "eceğim",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "ucem",
        standard: "eceğim",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icen",
        standard: "eceksin",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücen",
        standard: "eceksin",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "ucen",
        standard: "eceksin",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icez",
        standard: "eceğiz",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücez",
        standard: "eceğiz",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "ucez",
        standard: "eceğiz",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "icek",
        standard: "ecek",
        back: false,
        kind: FutKind::Narrowed('i'),
    },
    FutRule {
        suffix: "ücek",
        standard: "ecek",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    FutRule {
        suffix: "ucek",
        standard: "ecek",
        back: false,
        kind: FutKind::Narrowed('ü'),
    },
    // Syncopated (`yapcam`, `gelcez`, `alcan`, `yapcak`, `okuycam`, `olcak`, `yapcaksın`, `yapcaktım`)
    FutRule {
        suffix: "caksınız",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caksiniz",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "ceksiniz",
        standard: "eceksiniz",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caksın",
        standard: "acaksın",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caksin",
        standard: "acaksın",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "ceksin",
        standard: "eceksin",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caklar",
        standard: "acaklar",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cekler",
        standard: "ecekler",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caktım",
        standard: "acaktım",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caktim",
        standard: "acaktım",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cektim",
        standard: "ecektim",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caktın",
        standard: "acaktın",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caktin",
        standard: "acaktın",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cektin",
        standard: "ecektin",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caktık",
        standard: "acaktık",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caktik",
        standard: "acaktık",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cektik",
        standard: "ecektik",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caktı",
        standard: "acaktı",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cakti",
        standard: "acaktı",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cekti",
        standard: "ecekti",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cakmış",
        standard: "acakmış",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cakmis",
        standard: "acakmış",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cekmiş",
        standard: "ecekmiş",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cekmis",
        standard: "ecekmiş",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caksa",
        standard: "acaksa",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cekse",
        standard: "ecekse",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "canız",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caniz",
        standard: "acaksınız",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "ceniz",
        standard: "eceksiniz",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cam",
        standard: "acağım",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cem",
        standard: "eceğim",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "can",
        standard: "acaksın",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cen",
        standard: "eceksin",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "caz",
        standard: "acağız",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cez",
        standard: "eceğiz",
        back: false,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cak",
        standard: "acak",
        back: true,
        kind: FutKind::Syncopated,
    },
    FutRule {
        suffix: "cek",
        standard: "ecek",
        back: false,
        kind: FutKind::Syncopated,
    },
];

/// Progressive `-Iyor` `-r`-drop suffix tails (preceded by `I ∈ {ı, i, u, ü}` + `yo`).
const PROG_TAIL_RULES: &[(&str, &str)] = &[
    ("sunuz", "rsunuz"),
    ("muşsunuz", "rmuşsunuz"),
    ("mussunuz", "rmuşsunuz"),
    ("muşsun", "rmuşsun"),
    ("mussun", "rmuşsun"),
    ("muşum", "rmuşum"),
    ("musum", "rmuşum"),
    ("muşuz", "rmuşuz"),
    ("musuz", "rmuşuz"),
    ("muşlar", "rmuşlar"),
    ("muslar", "rmuşlar"),
    ("dunuz", "rdunuz"),
    ("dular", "rdular"),
    ("lardı", "rlardı"),
    ("lardi", "rlardı"),
    ("larsa", "rlarsa"),
    ("sanız", "rsanız"),
    ("saniz", "rsanız"),
    ("sun", "rsun"),
    ("lar", "rlar"),
    ("dum", "rdum"),
    ("dun", "rdun"),
    ("duk", "rduk"),
    ("dur", "rdur"),
    ("muş", "rmuş"),
    ("mus", "rmuş"),
    ("sam", "rsam"),
    ("san", "rsan"),
    ("sak", "rsak"),
    ("du", "rdu"),
    ("sa", "rsa"),
    ("m", "rum"),
    ("n", "rsun"),
    ("z", "ruz"),
    ("", "r"),
];

/// Returns `true` when `word` is an all-caps Roman numeral (`III`, `VIII`, `XVIII`, ...).
fn is_roman_numeral(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 12
        && word
            .bytes()
            .all(|b| matches!(b, b'I' | b'V' | b'X' | b'L' | b'C' | b'D' | b'M'))
}

/// Returns `true` when `word` must never undergo informal rewriting (hashtags, mentions, URLs,
/// emails, numbers, dotted abbreviations, Roman numerals, pure punctuation, or overlong strings).
#[inline]
pub(crate) fn is_informal_protected(word: &str) -> bool {
    if word.is_empty() || word.len() > MAX_INFORMAL_WORD_BYTES {
        return true;
    }
    let bytes = word.as_bytes();
    if matches!(bytes[0], b'#' | b'@') {
        return true;
    }
    if bytes.contains(&b'@')
        || bytes.contains(&b'.')
        || bytes.contains(&b'/')
        || bytes.iter().any(u8::is_ascii_digit)
    {
        return true;
    }
    if !word.chars().any(char::is_alphabetic) {
        return true;
    }
    is_roman_numeral(word)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CaseStyle {
    Lower,
    Title,
    AllUpper,
}

fn detect_case_style(word: &str) -> CaseStyle {
    let mut alpha_count = 0usize;
    let mut upper_count = 0usize;
    let mut first_upper = false;
    for c in word.chars() {
        if c.is_alphabetic() {
            if alpha_count == 0 {
                first_upper = c.is_uppercase();
            }
            alpha_count += 1;
            if c.is_uppercase() {
                upper_count += 1;
            }
        }
    }
    if alpha_count >= 2 && upper_count == alpha_count {
        CaseStyle::AllUpper
    } else if first_upper {
        CaseStyle::Title
    } else {
        CaseStyle::Lower
    }
}

/// Applies the Turkish casing pattern of `orig` (`lower`, `Title`, `ALLCAPS`) onto lowercase `target`.
pub(crate) fn apply_case_like(orig: &str, target: &str) -> String {
    match detect_case_style(orig) {
        CaseStyle::Lower => target.to_string(),
        CaseStyle::AllUpper => target.chars().map(turkce_buyut_harf).collect(),
        CaseStyle::Title => {
            let mut chars = target.chars();
            match chars.next() {
                Some(first) => {
                    let mut out = String::with_capacity(target.len() + 2);
                    out.push(turkce_buyut_harf(first));
                    out.push_str(chars.as_str());
                    out
                }
                None => String::new(),
            }
        }
    }
}

/// Applies `orig`'s casing across a multi-word expansion (`"Herşey"` → `["Her", "şey"]`,
/// `"HERŞEY"` → `["HER", "ŞEY"]`, `"herşey"` → `["her", "şey"]`).
fn apply_case_multi(orig: &str, parts: &[&str]) -> Vec<String> {
    let style = detect_case_style(orig);
    parts
        .iter()
        .enumerate()
        .map(|(i, &p)| match style {
            CaseStyle::Lower => p.to_string(),
            CaseStyle::AllUpper => p.chars().map(turkce_buyut_harf).collect(),
            CaseStyle::Title => {
                if i == 0 {
                    apply_case_like(orig, p)
                } else {
                    p.to_string()
                }
            }
        })
        .collect()
}

/// Component 1: Collapses runs of `>= 3` consecutive identical letters (Turkish case-insensitive)
/// into 1-letter and 2-letter candidate strings.
///
/// - Returns an empty `Vec` if `word` contains no run of `>= 3` identical alphabetic chars.
/// - Valid 2-letter sequences (`saat`, `teşekkür`, `hakkım`, `sessiz`) are left untouched.
/// - Caps combinatorial expansion at `MAX_ELONG_GROUPS` (`4` groups, `<= 16` candidates) to prevent blowup.
pub fn collapse_elongations(word: &str) -> Vec<String> {
    if is_informal_protected(word) {
        return Vec::new();
    }
    let lower = sapkasiz(&kucult(word));
    let mut runs: Vec<(char, usize)> = Vec::new();
    let mut elong_count = 0usize;
    for c in lower.chars() {
        if let Some(last) = runs.last_mut()
            && last.0 == c
            && c.is_alphabetic()
        {
            last.1 += 1;
            if last.1 == 3 {
                elong_count += 1;
            }
        } else {
            runs.push((c, 1));
        }
    }
    if elong_count == 0 {
        return Vec::new();
    }

    // Track up to MAX_ELONG_GROUPS elongated groups for 1-char vs 2-char branching; any excess
    // elongated groups collapse directly to 1 char so total candidates stay `<= 16`.
    let active_groups = elong_count.min(MAX_ELONG_GROUPS);
    let combo_count = 1usize << active_groups;
    let mut out = Vec::with_capacity(combo_count);

    for mask in 0..combo_count {
        let mut s = String::with_capacity(lower.len());
        let mut g_idx = 0usize;
        for &(ch, len) in &runs {
            if len >= 3 && ch.is_alphabetic() {
                let target_len = if g_idx < active_groups && (mask & (1 << g_idx)) != 0 {
                    2
                } else {
                    1
                };
                g_idx += 1;
                for _ in 0..target_len {
                    s.push(ch);
                }
            } else {
                for _ in 0..len {
                    s.push(ch);
                }
            }
        }
        if s.chars().count() >= 2 && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// Final-stop voicing helper (`git` → `gid`, `et` → `ed`, `yap` → `yab`) for syncopated `-cAm`.
fn voice_final_stop(stem: &str) -> Option<String> {
    let last = stem.chars().last()?;
    let voiced = match last {
        't' => 'd',
        'p' => 'b',
        'ç' => 'c',
        'k' => 'ğ',
        _ => return None,
    };
    let cut = stem.len() - last.len_utf8();
    let mut out = String::with_capacity(stem.len() + 1);
    out.push_str(&stem[..cut]);
    out.push(voiced);
    Some(out)
}

/// Unrounded ↔ rounded colloquial high-vowel counterpart (`söyliyom` → `söylüyorum`, `olmıyo` → `olmuyor`).
#[inline]
fn alt_prog_vowel(v: char) -> char {
    match v {
        'i' => 'ü',
        'ı' => 'u',
        'ü' => 'i',
        'u' => 'ı',
        c => c,
    }
}

/// Category of an informal surface rewrite produced by [`Analyzer::informal_rewrites`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum InformalRewriteKind {
    /// Collapsed repeated-letter elongation (`"tatlımmm"` → `["tatlım"]`).
    Elongation,
    /// Spoken Turkish `-AcAk` / `-Iyor` verb contraction (`"yapcam"` → `["yapacağım"]`).
    SpokenVerb,
    /// Single-token curated colloquialism or spelling error (`"deil"` → `["değil"]`, `"direk"` → `["direkt"]`).
    ColloquialSingle,
    /// Multi-word fused colloquial expression or verb+clitic split (`"herşey"` → `["her", "şey"]`).
    ColloquialSplit,
    /// Productive misspelled stem rewrite (`"herkezden"` → `["herkesten"]`).
    StemMisspelling,
}

/// A single lexicon-verified informal rewrite candidate returned by [`Analyzer::informal_rewrites`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct InformalRewrite {
    /// Rewritten surface part(s) preserving the input token's casing pattern.
    pub parts: Vec<String>,
    /// Rule stage that produced this rewrite candidate.
    pub kind: InformalRewriteKind,
    /// `true` when the input is also a valid formal Turkish word (e.g. `"direk"` vs `"direkt"`),
    /// so the rewrite should only compete softly in context rather than blindly replacing it.
    pub soft_homograph: bool,
}

/// Verified candidate surface + analyses produced by an informal rewrite rule.
#[derive(Clone)]
struct VerifiedRewrite {
    /// Restored lowercase Turkish surface (casing applied at output time).
    surface: String,
    analyses: Vec<Analysis>,
}

/// Sentence-level rewrite plan for a single input token.
enum TokenPlan {
    PassThrough,
    /// Valid formal word with a soft informal homograph alternative (`direk` → `direkt`).
    SoftUnion {
        target: String,
        informal_analyses: Vec<Analysis>,
    },
    /// Single-word informal rewrite (1 or more verified candidate surfaces, e.g., `saaaat` → `saat`/`sat`).
    SingleRewrite {
        rewrites: Vec<VerifiedRewrite>,
    },
    /// Multi-word fused expression (`herşey` → `["her", "şey"]`, `olcakmı` → `["olacak", "mı"]`).
    MultiWord {
        parts: Vec<String>,
        head_idx: usize,
    },
}

/// Expanded informal sentence disambiguation result shared by `disambiguate`, `analyze_text`,
/// `restore_diacritics`, `search_roots`, `search_stems`, and `disambiguate_full`.
pub(crate) struct InformalSentence<'a> {
    pub(crate) exp_adaylar: Vec<Vec<Analysis>>,
    pub(crate) exp_yuzeyler: Vec<Cow<'a, str>>,
    #[cfg(feature = "ud")]
    pub(crate) exp_cand_surfaces: Vec<Option<Vec<String>>>,
    pub(crate) exp_onarildi: Vec<bool>,
    pub(crate) exp_secilen: Vec<Option<usize>>,
    /// Per original input token: `(exp_start, exp_len, head_offset, is_multi_word)`.
    pub(crate) mapping: Vec<(usize, usize, usize, bool)>,
}

/// Returns `true` for synthetic `... + AsIf (-cA) + P1sg/P2sg (-m/-n)` or lexicalized
/// `-ca/-ce` adjective + `P1sg/P2sg` parses (`gidi+ce+m`, `al+ca+n`, `başlı+ca+m`, `başlıca+m`)
/// that collide with spoken Turkish future contractions (`gidicem`, `alcan`, `başlıcam`).
#[inline]
fn is_asif_poss_ghost(a: &Analysis) -> bool {
    let n = a.morphemes.len();
    if n >= 2
        && a.morphemes[n - 2].id == MorphemeId::AsIf
        && matches!(a.morphemes[n - 1].id, MorphemeId::P1sg | MorphemeId::P2sg)
    {
        return true;
    }
    a.pos == Pos::Adjective
        && n == 1
        && matches!(a.morphemes[0].id, MorphemeId::P1sg | MorphemeId::P2sg)
        && (a.root.ends_with("ca") || a.root.ends_with("ce"))
}

impl Analyzer {
    /// Returns `true` if `word` has a verified Tier-2 formal `Strict` parse that should protect it
    /// from speculative informal rewriting.
    ///
    /// Note: lowercase inputs matching ONLY `ProperNoun`/`Abbreviation` (e.g., `slm`, `tsk`,
    /// `alcan`) or Tier-1 `proper-from-corpus.dict` entries (`saol`, `heralde`, `yanlız`, `naber`)
    /// are NOT treated as formal common parses, whereas ALL-CAPS acronyms (`TSK`, `NYSE`) and
    /// mid-sentence capitalized proper nouns (`Alcan`, `Olcan`) ARE protected.
    fn has_formal_strict_parse(&self, word: &str, is_sentence_start: bool) -> bool {
        let strict = self.analyze_strict_shared(word);
        if strict.is_empty() {
            return false;
        }
        let style = detect_case_style(word);
        let has_apostrophe = word.chars().any(kesme_mi);
        strict.iter().any(|a| {
            let tier = self.sozluk_katmani(a);
            if tier == 2
                && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                && !is_asif_poss_ghost(a)
            {
                return true;
            }
            // Protect ALL-CAPS verified acronyms (`TSK`, `NYSE`) and capitalized proper nouns.
            if tier == 2 && style != CaseStyle::Lower {
                return true;
            }
            // Protect mid-sentence or apostrophe-marked capitalized proper names even in Tier 1
            // (`Olcan Adın`, `Alcan'ın`) so surnames/first names never turn into spoken verbs.
            if tier >= 1
                && a.pos == Pos::ProperNoun
                && style == CaseStyle::Title
                && (!is_sentence_start || has_apostrophe)
            {
                return true;
            }
            false
        })
    }

    /// Validates a single lowercase candidate word via `Strict` (preferred) or `Flexible`, keeping
    /// only Tier-2 parses (and optionally filtering by a predicate such as verb tense).
    fn verify_informal_candidate(
        &self,
        candidate_lower: &str,
        filter: impl Fn(&Analysis) -> bool,
    ) -> Option<VerifiedRewrite> {
        let lex = self.lexicon_view();

        let strict_hits: Vec<Analysis> = self
            .analyze_strict_shared(candidate_lower)
            .iter()
            .filter(|a| self.sozluk_katmani(a) == 2 && filter(a))
            .cloned()
            .collect();
        if !strict_hits.is_empty() {
            return Some(VerifiedRewrite {
                surface: candidate_lower.to_string(),
                analyses: strict_hits,
            });
        }

        let ascii_hits: Vec<Analysis> = self
            .analyze_ascii_shared(candidate_lower)
            .iter()
            .filter(|a| {
                self.sozluk_katmani(a) == 2
                    && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                    && filter(a)
            })
            .cloned()
            .collect();
        if !ascii_hits.is_empty() {
            let surface = adaylardan_yuzey(lex, candidate_lower, &ascii_hits).into_owned();
            // Keep candidates aligned with the reconstructed canonical Turkish surface.
            let aligned: Vec<Analysis> = ascii_hits
                .iter()
                .filter(|a| analiz_yuzeyi(lex, candidate_lower, a) == surface)
                .cloned()
                .collect();
            let analyses = if aligned.is_empty() {
                ascii_hits
            } else {
                aligned
            };
            return Some(VerifiedRewrite { surface, analyses });
        }
        None
    }

    /// Checks whether an `AbbrevGuarded` lexicon entry is allowed for `orig` given its casing and
    /// sentence position.
    fn abbrev_entry_allowed(&self, orig: &str, key: &str, is_sentence_start: bool) -> bool {
        let style = detect_case_style(orig);
        match style {
            CaseStyle::Lower => true,
            CaseStyle::Title => {
                // Allow sentence-initial (`"Bi dakika."`, `"Tmm geliyorum."`, `"Slm millet"`),
                // but avoid corrupting mid-sentence proper names.
                is_sentence_start
            }
            CaseStyle::AllUpper => {
                // Never corrupt 2-letter ALL-CAPS technical tokens (`BI`, `VR`, `II`, `YK`) or
                // acronyms that exist in `abbreviations.dict` (`TSK`, `SLM`, `NYSE`, `KCK`, `CK`).
                if key.chars().count() <= 2 {
                    return false;
                }
                !self.analyze_strict_shared(orig).iter().any(|a| {
                    self.sozluk_katmani(a) == 2
                        && matches!(a.pos, Pos::Abbreviation | Pos::ProperNoun)
                })
            }
        }
    }

    /// Looks up static single-token colloquial entry or productive misspelled stem.
    fn lookup_single_lexicon<const WITH_META: bool>(
        &self,
        orig: &str,
        lower: &str,
        is_sentence_start: bool,
    ) -> Option<(VerifiedRewrite, EntryPolicy, InformalRewriteKind)> {
        if let Some(entry) = SINGLE_LEXICON.iter().find(|e| e.key == lower) {
            if entry.policy == EntryPolicy::AbbrevGuarded
                && !self.abbrev_entry_allowed(orig, entry.key, is_sentence_start)
            {
                return None;
            }
            let verified = self.verify_informal_candidate(entry.target, |_| true)?;
            return Some((
                verified,
                entry.policy,
                InformalRewriteKind::ColloquialSingle,
            ));
        }

        // Productive misspelled stems (`süprizler` → `sürprizler`, `şarzım` → `şarjım`,
        // `herkezden` → `herkesten`, `yanlızlık` → `yalnızlık`, `yalnışlıkla` → `yanlışlıkla`).
        let stem_kind = if WITH_META {
            InformalRewriteKind::StemMisspelling
        } else {
            InformalRewriteKind::ColloquialSingle
        };
        for stem in STEM_MISSPELLINGS {
            if let Some(tail) = lower.strip_prefix(stem.wrong)
                && !tail.is_empty()
            {
                let direct = format!("{}{tail}", stem.right);
                if let Some(v) = self.verify_informal_candidate(&direct, |_| true) {
                    return Some((v, EntryPolicy::Direct, stem_kind));
                }
                if stem.devoice_d
                    && let Some(rest) = tail.strip_prefix('d')
                {
                    let devoiced = format!("{}t{rest}", stem.right);
                    if let Some(v) = self.verify_informal_candidate(&devoiced, |_| true) {
                        return Some((v, EntryPolicy::Direct, stem_kind));
                    }
                }
            }
        }
        None
    }

    /// Looks up static multi-word fused entries and productive `herşey*`/`bişey*`/`hiçbişey*` forms.
    fn lookup_multi_lexicon(
        &self,
        orig: &str,
        lower: &str,
        is_sentence_start: bool,
    ) -> Option<(Vec<String>, usize)> {
        if let Some(entry) = MULTI_LEXICON.iter().find(|e| e.key == lower) {
            if entry.policy == EntryPolicy::AbbrevGuarded
                && !self.abbrev_entry_allowed(orig, entry.key, is_sentence_start)
            {
                return None;
            }
            return Some((apply_case_multi(orig, entry.parts), entry.head_idx));
        }

        // Productive inflected `herşey*` / `bişey*` / `birşey*` / `hiçbişey*` (e.g., `herşeyimizden`).
        for &(prefix, first_word) in FUSED_SEY_PREFIXES {
            if let Some(tail) = lower.strip_prefix(prefix)
                && !tail.is_empty()
            {
                let cand = format!("şey{tail}");
                if let Some(verified) = self.verify_informal_candidate(&cand, |a| a.root == "şey")
                {
                    let parts = apply_case_multi(orig, &[first_word, verified.surface.as_str()]);
                    return Some((parts, 1));
                }
            }
        }
        None
    }

    /// Component 2: Expands spoken Turkish `-AcAk` and `-Iyor` verb contractions on lowercase `lower`,
    /// returning all lexicon+automaton verified standard verb forms (`Pos::Verb` + `Fut` or `Prog1`).
    fn expand_verb_contractions_lower(&self, lower: &str) -> Vec<VerifiedRewrite> {
        let mut results: Vec<VerifiedRewrite> = Vec::new();
        let mut push_verified = |cand: &str, required_morph: MorphemeId| -> bool {
            if let Some(v) = self.verify_informal_candidate(cand, |a| {
                a.pos == Pos::Verb && a.morphemes.iter().any(|m| m.id == required_morph)
            }) {
                if !results.iter().any(|r| r.surface == v.surface) {
                    results.push(v);
                }
                return true;
            }
            false
        };

        // 2A. Future `-AcAk` contractions (positive, negative, vowel-stem, de/ye, voicing).
        for rule in FUT_RULES {
            let Some(stem) = lower.strip_suffix(rule.suffix) else {
                continue;
            };
            if stem.is_empty() {
                continue;
            }
            let neg_mid = if rule.back { "ay" } else { "ey" };

            match rule.kind {
                FutKind::FullVowel => {
                    let direct = format!("{stem}{}", rule.standard);
                    push_verified(&direct, MorphemeId::Fut);
                    // Narrowed vowel-stem before buffer `y` (`başlıyacam` → `başlayacağım`, `bekliyecem` → `bekleyeceğim`).
                    if let Some(base) = stem.strip_suffix('y')
                        && let Some(prev) = base.chars().last()
                        && matches!(prev, 'ı' | 'i' | 'u' | 'ü')
                    {
                        let cut = base.len() - prev.len_utf8();
                        let cand = format!("{}{neg_mid}{}", &base[..cut], rule.standard);
                        push_verified(&cand, MorphemeId::Fut);
                    }
                }
                FutKind::Narrowed(narrow_v) => {
                    // 1) High-vowel-final verb stem (`uyucam` → `uyuyacağım`, `okucam` → `okuyacağım`,
                    //    `yürücem` → `yürüyeceğim`, `taşıcam` → `taşıyacağım`): when `stem + narrow_v`
                    //    is itself a valid vowel-final verb stem, prefer it over consonant-stem `uy+acağım`.
                    let with_high_y = format!("{stem}{narrow_v}y{}", rule.standard);
                    let high_stem_hit = push_verified(&with_high_y, MorphemeId::Fut);
                    // 2) Direct attachment (`gidicem` → `gideceğim`, `yapıcam` → `yapacağım`, `görücem` → `göreceğim`).
                    if !high_stem_hit {
                        let direct = format!("{stem}{}", rule.standard);
                        push_verified(&direct, MorphemeId::Fut);
                    }
                    // 3) Negated / inability future (`yapmıcam` → `yapmayacağım`, `gelmicem` → `gelmeyeceğim`,
                    //    `yapamıcam` → `yapamayacağım`, `etmicen` → `etmeyeceksin`, `görmücem` → `görmeyeceğim`).
                    if stem.ends_with('m') && stem.len() >= 2 {
                        let neg = format!("{stem}{neg_mid}{}", rule.standard);
                        push_verified(&neg, MorphemeId::Fut);
                    }
                    // 4) `dicem` → `diyeceğim`, `yicem` → `yiyeceğim`.
                    if !rule.back && matches!(stem, "d" | "y") {
                        let deye = format!("{stem}iy{}", rule.standard);
                        push_verified(&deye, MorphemeId::Fut);
                    }
                    // 5) Low-vowel-final verb stems (`beklicem` → `bekleyeceğim`, `başlıcam` → `başlayacağım`,
                    //    `söylicem` → `söyleyeceğim`, `anlıcam` → `anlayacağım`, `istiycem` → `isteyeceğim`).
                    let with_ae_y = format!("{stem}{neg_mid}{}", rule.standard);
                    push_verified(&with_ae_y, MorphemeId::Fut);
                    if !high_stem_hit {
                        let alt_v = alt_prog_vowel(narrow_v);
                        let with_alt_y = format!("{stem}{alt_v}y{}", rule.standard);
                        push_verified(&with_alt_y, MorphemeId::Fut);
                    }
                }
                FutKind::Syncopated => {
                    // 1) Direct attachment (`yapcam` → `yapacağım`, `gelcez` → `geleceğiz`, `okuycam` → `okuyacağım`).
                    let direct = format!("{stem}{}", rule.standard);
                    push_verified(&direct, MorphemeId::Fut);
                    // 2) Stop voicing (`gitcem` → `gideceğim`, `etcem` → `edeceğim`).
                    if let Some(voiced) = voice_final_stop(stem) {
                        let cand = format!("{voiced}{}", rule.standard);
                        push_verified(&cand, MorphemeId::Fut);
                    }
                    // 3) Narrowed vowel + `y` (`yapmıycam` → `yapmayacağım`, `gelmiycem` → `gelmeyeceğim`,
                    //    `bekliycem` → `bekleyeceğim`, `istiycem` → `isteyeceğim`).
                    if let Some(base) = stem.strip_suffix('y')
                        && let Some(prev) = base.chars().last()
                        && matches!(prev, 'ı' | 'i' | 'u' | 'ü')
                    {
                        let cut = base.len() - prev.len_utf8();
                        let cand = format!("{}{neg_mid}{}", &base[..cut], rule.standard);
                        push_verified(&cand, MorphemeId::Fut);
                    }
                }
            }
        }

        // 2B. Progressive `-Iyor` `-r`-drop contractions (`geliyom`, `yapıyon`, `biliyo`, `gidiyoz`,
        //     `geliyolar`, `gidiyodum`, `biliyomuş`, `bilmiyom`, `gelmiyo`, `olmuyo`, `gitmiyoz`, `demiyo`).
        for &(tail, std_tail) in PROG_TAIL_RULES {
            let Some(before_tail) = lower.strip_suffix(tail) else {
                continue;
            };
            let Some(before_yo) = before_tail.strip_suffix("yo") else {
                continue;
            };
            let Some(v) = before_yo.chars().last() else {
                continue;
            };
            if !matches!(v, 'ı' | 'i' | 'u' | 'ü') {
                continue;
            }
            let stem_cut = before_yo.len() - v.len_utf8();
            if stem_cut == 0 {
                continue;
            }
            let stem = &before_yo[..stem_cut];
            let primary = format!("{stem}{v}yo{std_tail}");
            // Colloquial unrounded/rounded harmony repair (`söyliyom` → `söylüyorum`,
            // `görmiyo` → `görmüyor`, `olmıyo` → `olmuyor`).
            if !push_verified(&primary, MorphemeId::Prog1) {
                let alt_v = alt_prog_vowel(v);
                let alt = format!("{stem}{alt_v}yo{std_tail}");
                push_verified(&alt, MorphemeId::Prog1);
            }
        }

        results
    }

    /// Tries fused verb + question clitic splits (`olcakmı` → `["olacak", "mı"]`,
    /// `yapcakmısın` → `["yapacak", "mısın"]`, `geliyomusun` → `["geliyor", "musun"]`).
    fn expand_fused_question(&self, orig: &str, lower: &str) -> Option<(Vec<String>, usize)> {
        let style = detect_case_style(orig);
        if style == CaseStyle::Title && orig.chars().any(kesme_mi) {
            return None;
        }
        for &(clitic_raw, clitic_std) in FUSED_QUESTION_CLITICS {
            let Some(prefix) = lower.strip_suffix(clitic_raw) else {
                continue;
            };
            if prefix.chars().count() < 3 {
                continue;
            }
            // Either `prefix` is a contracted verb (`olcak`, `yapcak`, `geliyo`, `biliyo`)
            // or an already-standard `-Iyor`/`-AcAk` verb fused to the question particle (`geliyormusun`).
            let verb_surface = if let Some(first) = self
                .expand_verb_contractions_lower(prefix)
                .into_iter()
                .next()
            {
                Some(first.surface)
            } else {
                self.verify_informal_candidate(prefix, |a| {
                    a.pos == Pos::Verb
                        && a.morphemes
                            .iter()
                            .any(|m| matches!(m.id, MorphemeId::Fut | MorphemeId::Prog1))
                })
                .map(|v| v.surface)
            };

            if let Some(verb_surf) = verb_surface {
                // Verify harmony between `verb_surf` and the question clitic via `analyze_ascii`
                // on the restored clitic (`mi` → `mı/mi/mu/mü` matching the verb's final vowel).
                let harmonized_clitic = harmonize_question_clitic(&verb_surf, clitic_std);
                let parts =
                    apply_case_multi(orig, &[verb_surf.as_str(), harmonized_clitic.as_str()]);
                return Some((parts, 0));
            }
        }
        None
    }

    /// Returns lexicon-verified informal rewrite candidates for a single `surface` token
    /// (elongation collapse, spoken verb contractions, colloquial lexicon entries, fused
    /// multi-word splits, and productive stem misspellings).
    pub fn informal_rewrites(&self, surface: &str) -> Vec<InformalRewrite> {
        let (plan, kind, has_viterbi_tail) = self.plan_informal_core::<true>(surface, true);
        match plan {
            TokenPlan::PassThrough => Vec::new(),
            TokenPlan::SoftUnion { target, .. } => vec![InformalRewrite {
                parts: vec![target],
                kind,
                soft_homograph: true,
            }],
            TokenPlan::SingleRewrite { mut rewrites } => {
                if has_viterbi_tail {
                    rewrites.pop();
                }
                rewrites
                    .into_iter()
                    .map(|r| InformalRewrite {
                        parts: vec![apply_case_like(surface, &r.surface)],
                        kind,
                        soft_homograph: false,
                    })
                    .collect()
            }
            TokenPlan::MultiWord { parts, .. } => vec![InformalRewrite {
                parts,
                kind: InformalRewriteKind::ColloquialSplit,
                soft_homograph: false,
            }],
        }
    }

    /// Plans how a single input token `word` should be handled under `AnalysisMode::Informal`.
    #[inline]
    fn plan_informal_token(&self, word: &str, is_sentence_start: bool) -> TokenPlan {
        self.plan_informal_core::<false>(word, is_sentence_start).0
    }

    /// Shared rule engine backing both [`Self::plan_informal_token`] (zero metadata overhead when
    /// `WITH_META == false`) and [`Analyzer::informal_rewrites`] (`WITH_META == true`).
    fn plan_informal_core<const WITH_META: bool>(
        &self,
        word: &str,
        is_sentence_start: bool,
    ) -> (TokenPlan, InformalRewriteKind, bool) {
        let pass = || {
            (
                TokenPlan::PassThrough,
                InformalRewriteKind::Elongation,
                false,
            )
        };
        let mk = |plan: TokenPlan, kind: InformalRewriteKind, tail: bool| {
            if WITH_META {
                (plan, kind, tail)
            } else {
                (plan, InformalRewriteKind::Elongation, false)
            }
        };

        if is_informal_protected(word) {
            return pass();
        }

        let lower = sapkasiz(&kucult(word));
        let style = detect_case_style(word);
        let has_apostrophe = word.chars().any(kesme_mi);

        // Step 1: Curated multi-word fused forms (`herşey`, `bişey`, `saol`, `noluyo`, `napıyosun`, ...).
        // Applies even to `non-tdk.dict` entries (`herşey`, `birşey`, `peşpeşe`, `yanyana`, `haftasonu`).
        if !has_apostrophe
            && let Some((parts, head_idx)) =
                self.lookup_multi_lexicon(word, &lower, is_sentence_start)
        {
            return mk(
                TokenPlan::MultiWord { parts, head_idx },
                InformalRewriteKind::ColloquialSplit,
                false,
            );
        }

        // Step 2: Curated single-token lexicon (`deil`, `bi`, `tmm`, `slm`, `orjinal`, `traş`, `direk`, ...).
        if !has_apostrophe
            && let Some((verified, policy, kind)) =
                self.lookup_single_lexicon::<WITH_META>(word, &lower, is_sentence_start)
        {
            let plan = match policy {
                EntryPolicy::SoftHomograph => {
                    if self.has_formal_strict_parse(word, is_sentence_start) {
                        TokenPlan::SoftUnion {
                            target: apply_case_like(word, &verified.surface),
                            informal_analyses: verified.analyses,
                        }
                    } else {
                        TokenPlan::SingleRewrite {
                            rewrites: vec![verified],
                        }
                    }
                }
                EntryPolicy::Direct | EntryPolicy::AbbrevGuarded => {
                    // Explicit `non-tdk` spelling errors (`orjinal`, `traş`, `çünki`, `şöför`,
                    // `döküman`, `kontür`, `pardesü`, `meyva`) rewrite directly; any user-added
                    // OverlayLexicon formal homograph (`bi` in custom technical dictionary) stays protected.
                    let is_custom_overlay_formal = self
                        .overlay
                        .as_deref()
                        .is_some_and(|ov| ov.contains_stem(&lower));
                    if is_custom_overlay_formal {
                        TokenPlan::SoftUnion {
                            target: apply_case_like(word, &verified.surface),
                            informal_analyses: verified.analyses,
                        }
                    } else {
                        TokenPlan::SingleRewrite {
                            rewrites: vec![verified],
                        }
                    }
                }
            };
            return mk(plan, kind, false);
        }

        // Step 3: If `Strict` already has a verified formal parse, NEVER run speculative
        // elongation collapse or spoken verb contraction.
        if self.has_formal_strict_parse(word, is_sentence_start) {
            return pass();
        }

        // Step 4: Letter elongation collapse (`çooook`, `güzeeeel`, `maddde`, `coooook`,
        // `teşekküüürler`, `geliyoooor`, plus chained `geliyooooom` / `saooool` / `tmmmm`).
        let collapsed = collapse_elongations(word);
        if !collapsed.is_empty() {
            let allow_proper = style != CaseStyle::Lower;
            let mut rewrites: Vec<VerifiedRewrite> = Vec::new();
            for variant in &collapsed {
                // 4a) Direct lexicon/automaton match (Strict preferred, then Flexible); ignore
                //     lowercase-only Abbreviation/ProperNoun collisions (`tmmmm` → `tm` [Abbrv])
                //     so Step 4b can recover `tmm` → `tamam`.
                if let Some(v) = self.verify_informal_candidate(variant, |a| {
                    allow_proper || !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                }) && !rewrites.iter().any(|r| r.surface == v.surface)
                {
                    rewrites.push(v);
                }
            }
            if !rewrites.is_empty() {
                return mk(
                    TokenPlan::SingleRewrite { rewrites },
                    InformalRewriteKind::Elongation,
                    false,
                );
            }
            // 4b) Chain collapsed variants into multi-word lexicon (`saooool`, `herşeeey`, `noluyoooo`),
            //     single-word lexicon (`tmmmm`, `slmmm`), or verb contractions (`geliyooooom`, `yapcaaaam`).
            if !has_apostrophe {
                for variant in &collapsed {
                    if let Some((parts, head_idx)) =
                        self.lookup_multi_lexicon(word, variant, is_sentence_start)
                    {
                        return mk(
                            TokenPlan::MultiWord { parts, head_idx },
                            InformalRewriteKind::ColloquialSplit,
                            false,
                        );
                    }
                    if let Some((v, EntryPolicy::Direct | EntryPolicy::AbbrevGuarded, kind)) =
                        self.lookup_single_lexicon::<WITH_META>(word, variant, is_sentence_start)
                    {
                        return mk(TokenPlan::SingleRewrite { rewrites: vec![v] }, kind, false);
                    }
                    let verbs = self.expand_verb_contractions_lower(variant);
                    if !verbs.is_empty() {
                        return mk(
                            TokenPlan::SingleRewrite { rewrites: verbs },
                            InformalRewriteKind::SpokenVerb,
                            false,
                        );
                    }
                }
            }
            return pass();
        }

        // Step 5: Spoken Turkish verb contractions & fused verb+question clitics.
        // Guard against apostrophes and mid-sentence Title-case proper nouns (`Alcan`, `Olcan`).
        if has_apostrophe || (style == CaseStyle::Title && !is_sentence_start) {
            return pass();
        }

        let mut verb_rewrites = self.expand_verb_contractions_lower(&lower);
        if !verb_rewrites.is_empty() {
            // If `Flexible` (`analyze_ascii`) also finds a Tier-2 non-ghost common parse
            // (e.g., `kalcam` → `kalçam` [Noun] vs `kalacağım` [Verb]), include it in the
            // candidate union so Viterbi resolves between the ASCII noun and spoken verb by context.
            let mut has_viterbi_tail = false;
            if let Some(ascii_common) = self.verify_informal_candidate(&lower, |a| {
                !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation) && !is_asif_poss_ghost(a)
            }) && !verb_rewrites
                .iter()
                .any(|r| r.surface == ascii_common.surface)
            {
                verb_rewrites.push(ascii_common);
                has_viterbi_tail = true;
            }
            return mk(
                TokenPlan::SingleRewrite {
                    rewrites: verb_rewrites,
                },
                InformalRewriteKind::SpokenVerb,
                has_viterbi_tail,
            );
        }

        if let Some((parts, head_idx)) = self.expand_fused_question(word, &lower) {
            return mk(
                TokenPlan::MultiWord { parts, head_idx },
                InformalRewriteKind::ColloquialSplit,
                false,
            );
        }

        pass()
    }

    /// Single-word informal morphological analysis backing `Analyzer::analyze_with_mode(word, Informal)`.
    ///
    /// Cached under `AnalysisMode::Informal` (`mode_tag = 2`). For multi-word fused expressions,
    /// returns the verified parses of the deterministic lexical head (`herşeyi` → `şey+i [Acc]`,
    /// `noluyo` → `ol+uyor`, `olcakmı` → `ol+acak`).
    pub(crate) fn analyze_informal(&self, word: &str) -> Vec<Analysis> {
        if word.len() > AZAMI_KELIME_BAYT {
            return Vec::new();
        }
        let key = self.cache_key(AnalysisMode::Informal);
        self.cache.lookup_or_compute(key, word, || {
            let mut out = self.analyze_ascii(word);
            match self.plan_informal_token(word, true) {
                TokenPlan::PassThrough => out,
                TokenPlan::SoftUnion {
                    informal_analyses, ..
                } => {
                    for a in informal_analyses {
                        if !out.contains(&a) {
                            out.push(a);
                        }
                    }
                    out
                }
                TokenPlan::SingleRewrite { rewrites } => {
                    for r in rewrites {
                        for a in r.analyses {
                            if !out.contains(&a) {
                                out.push(a);
                            }
                        }
                    }
                    out
                }
                TokenPlan::MultiWord { parts, head_idx } => {
                    if let Some(head) = parts.get(head_idx) {
                        for a in self.analyze_ascii(head) {
                            if !out.contains(&a) {
                                out.push(a);
                            }
                        }
                    }
                    out
                }
            }
        })
    }

    /// Core sentence-level informal normalization + two-pass Viterbi disambiguation.
    ///
    /// Fast path: when no token in `words` triggers an informal plan, delegates directly to
    /// `esnek_cumle_coz` with zero overhead and 0.00 pp difference vs `AnalysisMode::Flexible`.
    pub(crate) fn informal_cumle_coz<'a>(
        &self,
        words: &[&'a str],
        word_mask: Option<&[bool]>,
    ) -> InformalSentence<'a> {
        let n = words.len();
        let mut plans: Vec<TokenPlan> = Vec::with_capacity(n);
        let mut any_informal = false;
        let mut informal_ascii_evidence = false;

        for (i, &w) in words.iter().enumerate() {
            let allowed = word_mask.is_none_or(|m| m[i]);
            let plan = if allowed {
                self.plan_informal_token(w, i == 0)
            } else {
                TokenPlan::PassThrough
            };
            if !matches!(plan, TokenPlan::PassThrough) {
                any_informal = true;
                if w.is_ascii() && ascii_katlanabilir_mi(w) {
                    let restored_non_ascii = match &plan {
                        TokenPlan::SingleRewrite { rewrites } => {
                            rewrites.iter().any(|r| !r.surface.is_ascii())
                        }
                        TokenPlan::MultiWord { parts, .. } => parts.iter().any(|p| !p.is_ascii()),
                        TokenPlan::SoftUnion { .. } | TokenPlan::PassThrough => false,
                    };
                    if restored_non_ascii {
                        informal_ascii_evidence = true;
                    }
                }
            }
            plans.push(plan);
        }

        // Fast path: untouched clean/standard sentence → identical to `Flexible`.
        if !any_informal {
            let (adaylar, yuzeyler, onarildi, secilen) = self.esnek_cumle_coz(words);
            let mapping = (0..n).map(|i| (i, 1, 0, false)).collect();
            return InformalSentence {
                exp_adaylar: adaylar,
                exp_yuzeyler: yuzeyler,
                #[cfg(feature = "ud")]
                exp_cand_surfaces: vec![None; n],
                exp_onarildi: onarildi,
                exp_secilen: secilen,
                mapping,
            };
        }

        let lex = self.lexicon_view();
        let policy = FlexiblePolicy::DEFAULT;
        let (orig_tr_say, _orig_pot, orig_rho) = FlexiblePolicy::sentence_diacritic_density(words);

        let mut exp_orig: Vec<Cow<'a, str>> = Vec::with_capacity(n + 4);
        let mut exp_adaylar: Vec<Vec<Analysis>> = Vec::with_capacity(n + 4);
        let mut exp_yuzeyler: Vec<Cow<'a, str>> = Vec::with_capacity(n + 4);
        let mut exp_cand_surfaces: Vec<Option<Vec<String>>> = Vec::with_capacity(n + 4);
        let mut exp_onarildi: Vec<bool> = Vec::with_capacity(n + 4);
        let mut exp_ww3: Vec<Vec<(u64, u64)>> = Vec::with_capacity(n + 4);
        let mut exp_ek_puan: Vec<Vec<f32>> = Vec::with_capacity(n + 4);
        let mut exp_exact_say: Vec<usize> = Vec::with_capacity(n + 4);
        let mut exp_is_passthrough: Vec<bool> = Vec::with_capacity(n + 4);
        let mut mapping: Vec<(usize, usize, usize, bool)> = Vec::with_capacity(n);
        let mut onarilan_saf_ascii = usize::from(informal_ascii_evidence);
        let mut has_any_ek_puan = false;

        for (i, plan) in plans.into_iter().enumerate() {
            let w = words[i];
            let exp_start = exp_adaylar.len();
            match plan {
                TokenPlan::PassThrough => {
                    if orig_tr_say == 0 {
                        let (a, y, onar, ww3, ek) = self.esnek_tam_ascii_adaylar(w, policy.delta);
                        if ek.iter().any(|&v| v != 0.0) {
                            has_any_ek_puan = true;
                        }
                        exp_orig.push(Cow::Borrowed(w));
                        exp_exact_say.push(0);
                        exp_adaylar.push(a);
                        exp_yuzeyler.push(y);
                        exp_cand_surfaces.push(None);
                        exp_onarildi.push(onar);
                        exp_ww3.push(ww3);
                        exp_ek_puan.push(ek);
                        exp_is_passthrough.push(false);
                    } else {
                        let (a, y, onar, siki_basarisiz) = self.esnek_adaylar_detay_ic(w);
                        let ww3 = if onar {
                            let kucuk_bas = w.chars().next().is_some_and(char::is_lowercase);
                            if siki_basarisiz
                                && kucuk_bas
                                && !w.chars().any(kesme_mi)
                                && w.is_ascii()
                                && ascii_katlanabilir_mi(w)
                                && y.as_ref() != w
                                && a.iter().any(|x| {
                                    self.sozluk_katmani(x) == 2
                                        && !matches!(x.pos, Pos::ProperNoun | Pos::Abbreviation)
                                        && (!x.root.is_ascii()
                                            || x.morphemes.iter().any(|e| !e.surface.is_ascii()))
                                })
                            {
                                onarilan_saf_ascii += 1;
                            }
                            a.iter()
                                .map(|x| yuzey_w_w3(&analiz_yuzeyi(lex, w, x)))
                                .collect()
                        } else {
                            vec![yuzey_w_w3(y.as_ref()); a.len()]
                        };
                        let ek = vec![0.0f32; a.len()];
                        exp_orig.push(Cow::Borrowed(w));
                        exp_exact_say.push(if onar { 0 } else { a.len() });
                        exp_adaylar.push(a);
                        exp_yuzeyler.push(y);
                        exp_cand_surfaces.push(None);
                        exp_onarildi.push(onar);
                        exp_ww3.push(ww3);
                        exp_ek_puan.push(ek);
                        exp_is_passthrough.push(true);
                    }
                    mapping.push((exp_start, 1, 0, false));
                }
                TokenPlan::SoftUnion {
                    target,
                    informal_analyses,
                } => {
                    let exact = self.analyze_strict(w);
                    let exact_len = exact.len();
                    let mut aday = exact;
                    let mut surfs = vec![w.to_string(); exact_len];
                    let mut ww3 = vec![yuzey_w_w3(w); exact_len];
                    let mut ek = vec![0.0f32; exact_len];
                    let target_ww3 = yuzey_w_w3(&target);

                    for a in informal_analyses {
                        if !aday.contains(&a) {
                            aday.push(a);
                            surfs.push(target.clone());
                            ww3.push(target_ww3);
                            ek.push(-INFORMAL_PENALTY);
                            has_any_ek_puan = true;
                        }
                    }

                    exp_orig.push(Cow::Borrowed(w));
                    exp_exact_say.push(exact_len);
                    exp_adaylar.push(aday);
                    exp_yuzeyler.push(Cow::Borrowed(w));
                    exp_cand_surfaces.push(Some(surfs));
                    exp_onarildi.push(true);
                    exp_ww3.push(ww3);
                    exp_ek_puan.push(ek);
                    exp_is_passthrough.push(false);
                    mapping.push((exp_start, 1, 0, false));
                }
                TokenPlan::SingleRewrite { rewrites } => {
                    let mut aday: Vec<Analysis> = Vec::new();
                    let mut surfs: Vec<String> = Vec::new();
                    let mut ww3: Vec<(u64, u64)> = Vec::new();

                    for r in rewrites {
                        let cased = apply_case_like(w, &r.surface);
                        let cased_ww3 = yuzey_w_w3(&cased);
                        for a in r.analyses {
                            if !aday.contains(&a) {
                                aday.push(a);
                                surfs.push(cased.clone());
                                ww3.push(cased_ww3);
                            }
                        }
                    }
                    let init_surf = surfs.first().cloned().unwrap_or_else(|| w.to_string());
                    let ek = vec![0.0f32; aday.len()];

                    exp_orig.push(Cow::Owned(init_surf.clone()));
                    exp_exact_say.push(0);
                    exp_adaylar.push(aday);
                    exp_yuzeyler.push(Cow::Owned(init_surf));
                    exp_cand_surfaces.push(Some(surfs));
                    exp_onarildi.push(true);
                    exp_ww3.push(ww3);
                    exp_ek_puan.push(ek);
                    exp_is_passthrough.push(false);
                    mapping.push((exp_start, 1, 0, false));
                }
                TokenPlan::MultiWord { parts, head_idx } => {
                    let part_count = parts.len();
                    for part in parts {
                        let (a, y, _onar, _) = self.esnek_adaylar_detay_ic(&part);
                        let restored = y.into_owned();
                        let ww3: Vec<(u64, u64)> = a
                            .iter()
                            .map(|x| yuzey_w_w3(&analiz_yuzeyi(lex, &restored, x)))
                            .collect();
                        let surfs = vec![restored.clone(); a.len()];
                        let ek = vec![0.0f32; a.len()];

                        exp_orig.push(Cow::Owned(restored.clone()));
                        exp_exact_say.push(0);
                        exp_adaylar.push(a);
                        exp_yuzeyler.push(Cow::Owned(restored));
                        exp_cand_surfaces.push(Some(surfs));
                        exp_onarildi.push(true);
                        exp_ww3.push(ww3);
                        exp_ek_puan.push(ek);
                        exp_is_passthrough.push(false);
                    }
                    let safe_head = head_idx.min(part_count.saturating_sub(1));
                    mapping.push((exp_start, part_count, safe_head, part_count > 1));
                }
            }
        }

        // Mixed-noise J2 gate on remaining PassThrough tokens when `orig_tr_say > 0`.
        let kanit_var = onarilan_saf_ascii > 0;
        let karisik_rejim = orig_tr_say > 0
            && (orig_rho < policy.rho_clean || (policy.evidence_overrides_clean && kanit_var));
        let model = self.analysis_model.as_model();

        let mut secilen = {
            let ilk_dilimler: Vec<&str> = exp_yuzeyler.iter().map(Cow::as_ref).collect();
            let c1 = Cumle::new(&ilk_dilimler);

            if karisik_rejim {
                let tau = if kanit_var {
                    policy.tau_evidence
                } else {
                    policy.tau_0 + policy.tau_slope * orig_rho
                };
                for i in 0..exp_adaylar.len() {
                    if !exp_is_passthrough[i] || exp_onarildi[i] || exp_adaylar[i].is_empty() {
                        continue;
                    }
                    let w = exp_orig[i].as_ref();
                    if !w.is_ascii() || !ascii_katlanabilir_mi(w) {
                        continue;
                    }
                    let kucuk_bas = w.chars().next().is_some_and(char::is_lowercase);
                    let kesmeli = w.chars().any(kesme_mi);
                    let buyuk_i = w.as_bytes().contains(&b'I');
                    let exact_ozel_koru = !kucuk_bas
                        && !kesmeli
                        && exp_adaylar[i].iter().any(|a| {
                            matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                                && self.sozluk_katmani(a) == 2
                        })
                        && (i > 0
                            || exp_adaylar[i]
                                .iter()
                                .all(|a| matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)));
                    let exact_kapali_var = exp_adaylar[i].iter().any(|a| {
                        matches!(
                            a.pos,
                            Pos::Determiner | Pos::Pronoun(_) | Pos::Question | Pos::Conjunction
                        )
                    });

                    let esnek = self.analyze_ascii_shared(w);
                    let mut yeni_adaylar: Vec<Analysis> = Vec::new();
                    let mut yeni_ww3: Vec<(u64, u64)> = Vec::new();
                    for a in esnek.iter() {
                        if !buyuk_i
                            && a.root.is_ascii()
                            && a.morphemes.iter().all(|e| e.surface.is_ascii())
                        {
                            continue;
                        }
                        if !kesmeli
                            && kucuk_bas
                            && matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                        {
                            continue;
                        }
                        if exact_ozel_koru && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                        {
                            continue;
                        }
                        if !kanit_var
                            && !exact_kapali_var
                            && matches!(a.pos, Pos::Determiner | Pos::Pronoun(_) | Pos::Question)
                        {
                            continue;
                        }
                        if self.sozluk_katmani(a) < 2 || exp_adaylar[i].contains(a) {
                            continue;
                        }
                        let y_ij = analiz_yuzeyi(lex, w, a);
                        if y_ij == w {
                            continue;
                        }
                        yeni_ww3.push(yuzey_w_w3(&y_ij));
                        yeni_adaylar.push(a.clone());
                    }
                    if yeni_adaylar.is_empty() {
                        continue;
                    }
                    let s_exact = model.max_tekli_skor(&c1, i, &exp_adaylar[i], Some(&exp_ww3[i]));
                    let s_ascii = model.max_tekli_skor(&c1, i, &yeni_adaylar, Some(&yeni_ww3));
                    if s_ascii - s_exact <= tau {
                        continue;
                    }
                    exp_ek_puan[i].fill(policy.delta);
                    let yeni_len = yeni_adaylar.len();
                    exp_adaylar[i].extend(yeni_adaylar);
                    exp_ww3[i].extend(yeni_ww3);
                    exp_ek_puan[i].extend(std::iter::repeat_n(0.0, yeni_len));
                    exp_onarildi[i] = true;
                    has_any_ek_puan = true;
                }
            }

            let ek_opt = has_any_ek_puan.then_some(exp_ek_puan.as_slice());
            model.sec_aday_yuzeyli(&c1, &exp_adaylar, &exp_ww3, ek_opt)
        };

        // Pass 2 surface update + re-decode when any repaired token's winning surface changed.
        let update_surfaces = |sec: &[Option<usize>], yuzeyler: &mut [Cow<'a, str>]| -> bool {
            let mut changed = false;
            for i in 0..exp_adaylar.len() {
                if !exp_onarildi[i] {
                    continue;
                }
                if let Some(idx) = sec[i] {
                    let chosen_surface = if let Some(ref surfs) = exp_cand_surfaces[i] {
                        surfs.get(idx).cloned()
                    } else if idx < exp_exact_say[i] {
                        Some(exp_orig[i].to_string())
                    } else {
                        Some(analiz_yuzeyi(lex, &exp_orig[i], &exp_adaylar[i][idx]))
                    };
                    if let Some(s) = chosen_surface
                        && yuzeyler[i].as_ref() != s
                    {
                        yuzeyler[i] = Cow::Owned(s);
                        changed = true;
                    }
                }
            }
            changed
        };

        let degisti = update_surfaces(&secilen, &mut exp_yuzeyler);
        if exp_adaylar.len() > 1 && degisti {
            let yeni_dilimler: Vec<&str> = exp_yuzeyler.iter().map(Cow::as_ref).collect();
            let c2 = Cumle::new(&yeni_dilimler);
            let ek_opt = has_any_ek_puan.then_some(exp_ek_puan.as_slice());
            secilen = model.sec_aday_yuzeyli(&c2, &exp_adaylar, &exp_ww3, ek_opt);
            let _ = update_surfaces(&secilen, &mut exp_yuzeyler);
        }

        // For `SoftUnion` tokens where the exact formal parse won, mark `onarildi = false` so
        // `restore_diacritics` emits the verbatim input token.
        for i in 0..exp_adaylar.len() {
            if exp_exact_say[i] > 0
                && let Some(idx) = secilen[i]
                && idx < exp_exact_say[i]
                && exp_yuzeyler[i].as_ref() == exp_orig[i].as_ref()
            {
                exp_onarildi[i] = false;
            }
        }

        InformalSentence {
            exp_adaylar,
            exp_yuzeyler,
            #[cfg(feature = "ud")]
            exp_cand_surfaces,
            exp_onarildi,
            exp_secilen: secilen,
            mapping,
        }
    }

    fn informal_cumle_coz_spans<'a>(&self, spans: &[Span<'a>]) -> InformalSentence<'a> {
        let words: Vec<&'a str> = spans.iter().map(|s| s.text).collect();
        let mask: Vec<bool> = spans.iter().map(|s| s.kind == SpanKind::Word).collect();
        self.informal_cumle_coz(&words, Some(&mask))
    }

    /// 1:1 contextual sentence disambiguation under `AnalysisMode::Informal`.
    pub(crate) fn disambiguate_informal(&self, words: &[&str]) -> Vec<Option<Analysis>> {
        let res = self.informal_cumle_coz(words, None);
        res.mapping
            .into_iter()
            .map(|(start, _len, head_off, _)| {
                let idx = start + head_off;
                res.exp_secilen[idx].map(|k| res.exp_adaylar[idx][k].clone())
            })
            .collect()
    }

    /// 1:1 detailed sentence disambiguation under `AnalysisMode::Informal`.
    pub(crate) fn disambiguate_detailed_informal(
        &self,
        words: &[&str],
    ) -> Vec<(Option<usize>, Vec<Analysis>)> {
        let res = self.informal_cumle_coz(words, None);
        res.mapping
            .into_iter()
            .map(|(start, _len, head_off, _)| {
                let idx = start + head_off;
                (res.exp_secilen[idx], res.exp_adaylar[idx].clone())
            })
            .collect()
    }

    /// Text normalization under `AnalysisMode::Informal` backing `Analyzer::restore_diacritics`.
    ///
    /// Restores elongations, spoken verb contractions, colloquialisms, multi-word fused forms,
    /// and missing diacritics while preserving original casing, whitespace, punctuation, hashtags,
    /// mentions, URLs, emails, and numbers verbatim.
    pub(crate) fn restore_informal_text(&self, text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let mut out = String::with_capacity(text.len() + text.len() / 6);
        let mut cursor = 0usize;

        for (_sentence, spans) in sentence_spans(text) {
            let res = self.informal_cumle_coz_spans(&spans);
            for (span, &(start, len, _head_off, is_multi)) in spans.iter().zip(&res.mapping) {
                if span.start >= cursor
                    && let Some(gap) = text.get(cursor..span.start)
                {
                    out.push_str(gap);
                }
                if is_multi && span.kind == SpanKind::Word {
                    for (offset, y) in res.exp_yuzeyler[start..start + len].iter().enumerate() {
                        if offset > 0 {
                            out.push(' ');
                        }
                        out.push_str(y.as_ref());
                    }
                } else if res.exp_onarildi[start]
                    && matches!(span.kind, SpanKind::Word | SpanKind::Number)
                {
                    out.push_str(res.exp_yuzeyler[start].as_ref());
                } else {
                    out.push_str(span.text);
                }
                cursor = span.end;
            }
        }

        if let Some(tail) = text.get(cursor..) {
            out.push_str(tail);
        }
        out
    }

    /// Full text analysis under `AnalysisMode::Informal`, preserving source byte-offset invariants
    /// (`start <= end <= text.len()`). Multi-word fused forms emit one [`Token`] per component
    /// sharing the original token's `(start, end)` byte span.
    pub(crate) fn analyze_text_informal(&self, text: &str) -> Vec<Vec<Token>> {
        let mut sentences_out = Vec::new();
        for (_sentence, spans) in sentence_spans(text) {
            let res = self.informal_cumle_coz_spans(&spans);
            #[cfg(feature = "ud")]
            let exp_readings = self.informal_expanded_readings(&res);

            let mut tokens = Vec::with_capacity(res.exp_adaylar.len());
            for (span, &(start, len, _head_off, is_multi)) in spans.iter().zip(&res.mapping) {
                for (offset, yuzey) in res.exp_yuzeyler[start..start + len].iter().enumerate() {
                    let j = start + offset;
                    let tok_text = if is_multi {
                        yuzey.as_ref().to_string()
                    } else {
                        span.text.to_string()
                    };
                    #[cfg(feature = "ud")]
                    {
                        let r = &exp_readings[j];
                        tokens.push(Token {
                            text: tok_text,
                            start: span.start,
                            end: span.end,
                            kind: span.kind,
                            analysis: r.analysis.clone(),
                            lemma: r.lemma.as_ref().map(|l| l.root.clone()),
                            upos: r.upos,
                        });
                    }
                    #[cfg(not(feature = "ud"))]
                    {
                        let analysis = res.exp_secilen[j].map(|k| res.exp_adaylar[j][k].clone());
                        tokens.push(Token {
                            text: tok_text,
                            start: span.start,
                            end: span.end,
                            kind: span.kind,
                            analysis,
                        });
                    }
                }
            }
            sentences_out.push(tokens);
        }
        sentences_out
    }

    /// Contextual search roots/stems under `AnalysisMode::Informal` (expands multi-word fused forms).
    pub(crate) fn search_terms_informal(
        &self,
        text: &str,
        transform: impl Fn(Analysis) -> String,
    ) -> Vec<String> {
        let mut terms = Vec::new();
        for (_sentence, spans) in sentence_spans(text) {
            let res = self.informal_cumle_coz_spans(&spans);
            for (span, &(start, len, _head_off, _is_multi)) in spans.iter().zip(&res.mapping) {
                if !matches!(span.kind, SpanKind::Word | SpanKind::Number) {
                    continue;
                }
                for j in start..start + len {
                    match res.exp_secilen[j] {
                        Some(k) => terms.push(transform(res.exp_adaylar[j][k].clone())),
                        None => terms.push(fallback_root(res.exp_yuzeyler[j].as_ref())),
                    }
                }
            }
        }
        terms
    }

    #[cfg(feature = "ud")]
    fn informal_expanded_readings(&self, res: &InformalSentence<'_>) -> Vec<Reading> {
        let lex = self.lexicon_view();
        let uyumlu_adaylar: Vec<Vec<Analysis>> = (0..res.exp_adaylar.len())
            .map(|j| {
                if !res.exp_onarildi[j] {
                    res.exp_adaylar[j].clone()
                } else {
                    let hedef = res.exp_yuzeyler[j].as_ref();
                    let filtered: Vec<Analysis> = if let Some(ref surfs) = res.exp_cand_surfaces[j]
                    {
                        res.exp_adaylar[j]
                            .iter()
                            .zip(surfs)
                            .filter(|(_, s)| s.as_str() == hedef)
                            .map(|(a, _)| a.clone())
                            .collect()
                    } else {
                        res.exp_adaylar[j]
                            .iter()
                            .filter(|a| analiz_yuzeyi(lex, hedef, a) == hedef)
                            .cloned()
                            .collect()
                    };
                    if filtered.is_empty() {
                        res.exp_adaylar[j].clone()
                    } else {
                        filtered
                    }
                }
            })
            .collect();
        let dilimler: Vec<&str> = res.exp_yuzeyler.iter().map(Cow::as_ref).collect();
        crate::ud::upos::cumle_tam_esnek_sec_pos_koru(
            &dilimler,
            &res.exp_adaylar,
            &res.exp_secilen,
            uyumlu_adaylar,
            lex,
            self.lemma_model.as_model(),
            self.upos_model.as_model(),
        )
    }

    /// 1:1 full UD sentence reading (analysis + lemma + UPOS) under `AnalysisMode::Informal`.
    #[cfg(feature = "ud")]
    pub(crate) fn disambiguate_full_informal(&self, words: &[&str]) -> Vec<Reading> {
        let res = self.informal_cumle_coz(words, None);
        let readings = self.informal_expanded_readings(&res);
        res.mapping
            .into_iter()
            .map(|(start, _len, head_off, _)| readings[start + head_off].clone())
            .collect()
    }
}

/// Harmonizes a question clitic (`mı`/`mi`/`mu`/`mü` + person suffix) to the last vowel of `verb`.
fn harmonize_question_clitic(verb: &str, clitic: &str) -> String {
    let last_vowel = verb.chars().rev().find(|&c| unlu_mu(c)).unwrap_or('e');
    let v = match last_vowel {
        'a' | 'ı' => 'ı',
        'e' | 'i' => 'i',
        'o' | 'u' => 'u',
        'ö' | 'ü' => 'ü',
        _ => 'i',
    };
    let mut out = String::with_capacity(clitic.len() + 2);
    for c in clitic.chars() {
        if matches!(c, 'ı' | 'i' | 'u' | 'ü') {
            out.push(v);
        } else {
            out.push(c);
        }
    }
    out
}

/// Helper used by `OverlayLexicon` homograph check.
impl crate::lexicon::OverlayLexicon {
    #[inline]
    pub(crate) fn contains_stem(&self, stem: &str) -> bool {
        let mut found = false;
        self.for_each_stem(stem, |_| {
            found = true;
        });
        found
    }
}

/// Returns curated static lexicon counts `(single_entries, multi_entries, stem_misspellings)` for
/// diagnostics and testing.
#[cfg(test)]
pub(crate) const fn informal_lexicon_counts() -> (usize, usize, usize) {
    (
        SINGLE_LEXICON.len(),
        MULTI_LEXICON.len(),
        STEM_MISSPELLINGS.len(),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn inf() -> Analyzer {
        Analyzer::new().with_mode(AnalysisMode::Informal)
    }

    #[test]
    fn elongation_collapser_and_double_letter_protection() {
        let a = inf();

        // Elongated Turkish and ASCII-folded words
        for (input, expected_surface, expected_root) in [
            ("çooook", "çok", "çok"),
            ("güzeeeel", "güzel", "güzel"),
            ("hayıııır", "hayır", "hayır"),
            ("teşekküüürler", "teşekkürler", "teşekkür"),
            ("geliyoooor", "geliyor", "gel"),
            ("coooook", "çok", "çok"),
            ("guzeeeeel", "güzel", "güzel"),
            ("maddde", "madde", "madde"),
            ("hakkııım", "hakkım", "hak"),
            ("sesssizzz", "sessiz", "ses"),
            ("ÇOOOOK", "ÇOK", "çok"),
            ("Güzeeeel", "Güzel", "güzel"),
            ("geliyooooom", "geliyorum", "gel"),
            ("yapcaaaam", "yapacağım", "yap"),
            ("saooool", "sağ ol", "ol"),
            ("tmmmm", "tamam", "tamam"),
        ] {
            assert_eq!(
                a.restore_diacritics(input),
                expected_surface,
                "elongation restore failed for {input}"
            );
            assert_eq!(
                a.root(input),
                expected_root,
                "elongation root failed for {input}"
            );
        }

        // Valid 2-letter roots & suffixes must NEVER be corrupted
        for valid in [
            "saat",
            "teşekkür",
            "madde",
            "hakkım",
            "sessiz",
            "anne",
            "maalesef",
        ] {
            assert!(
                collapse_elongations(valid).is_empty(),
                "{valid} must not trigger elongation collapse"
            );
            assert_eq!(a.restore_diacritics(valid), valid);
        }

        // Combinatorial cap: >= 5 elongated groups never explode (`<= 16` candidates)
        let extreme = collapse_elongations("aaabbbcccdddeeefffggg");
        assert!(extreme.len() <= 16);

        // Context disambiguates `saaaat` (`saat` vs `sat`)
        assert_eq!(
            a.restore_diacritics("Üç saaaat bekledim."),
            "Üç saat bekledim."
        );
    }

    #[test]
    fn spoken_verb_contractions_future_progressive_negative_and_ascii() {
        let a = inf();

        let cases: &[(&str, &str, &str)] = &[
            // Future `-AcAk` positive
            ("yapcam", "yapacağım", "yap"),
            ("gidicem", "gideceğim", "git"),
            ("gelcez", "geleceğiz", "gel"),
            ("alcan", "alacaksın", "al"),
            ("yapcak", "yapacak", "yap"),
            ("görücem", "göreceğim", "gör"),
            ("okuycam", "okuyacağım", "oku"),
            ("dicem", "diyeceğim", "de"),
            ("yicem", "yiyeceğim", "ye"),
            ("olcak", "olacak", "ol"),
            ("yapcaksın", "yapacaksın", "yap"),
            ("yapcaksınız", "yapacaksınız", "yap"),
            ("gelcekler", "gelecekler", "gel"),
            ("yapcaktım", "yapacaktım", "yap"),
            ("olcakmış", "olacakmış", "ol"),
            ("gitcem", "gideceğim", "git"),
            ("beklicem", "bekleyeceğim", "bekle"),
            ("başlıcam", "başlayacağım", "başla"),
            ("söylicem", "söyleyeceğim", "söyle"),
            ("yapabilcem", "yapabileceğim", "yap"),
            // Future `-AcAk` negative
            ("yapmıcam", "yapmayacağım", "yap"),
            ("gelmicem", "gelmeyeceğim", "gel"),
            ("etmicen", "etmeyeceksin", "et"),
            ("gitmicez", "gitmeyeceğiz", "git"),
            ("olmucak", "olmayacak", "ol"),
            ("görmücem", "görmeyeceğim", "gör"),
            ("yapamıcam", "yapamayacağım", "yap"),
            ("yapmıycam", "yapmayacağım", "yap"),
            // Progressive `-Iyor` `-r`-drop positive
            ("geliyom", "geliyorum", "gel"),
            ("yapıyon", "yapıyorsun", "yap"),
            ("biliyo", "biliyor", "bil"),
            ("gidiyoz", "gidiyoruz", "git"),
            ("yapıyosun", "yapıyorsun", "yap"),
            ("yapıyosunuz", "yapıyorsunuz", "yap"),
            ("geliyolar", "geliyorlar", "gel"),
            ("gidiyodum", "gidiyordum", "git"),
            ("gidiyodun", "gidiyordun", "git"),
            ("gidiyodu", "gidiyordu", "git"),
            ("gidiyoduk", "gidiyorduk", "git"),
            ("biliyomuş", "biliyormuş", "bil"),
            ("biliyosa", "biliyorsa", "bil"),
            ("söyliyom", "söylüyorum", "söyle"),
            // Progressive `-Iyor` negative
            ("bilmiyom", "bilmiyorum", "bil"),
            ("gelmiyo", "gelmiyor", "gel"),
            ("olmuyo", "olmuyor", "ol"),
            ("gitmiyoz", "gitmiyoruz", "git"),
            ("demiyo", "demiyor", "de"),
            ("görmiyo", "görmüyor", "gör"),
            // ASCII + contraction combinations
            ("yapicam", "yapacağım", "yap"),
            ("goricem", "göreceğim", "gör"),
            ("yapiyon", "yapıyorsun", "yap"),
            ("biliyomus", "biliyormuş", "bil"),
            ("yapmicam", "yapmayacağım", "yap"),
            // Fused verb + question clitic
            ("olcakmı", "olacak mı", "ol"),
            ("yapcakmısın", "yapacak mısın", "yap"),
            ("geliyomusun", "geliyor musun", "gel"),
        ];

        let strict = Analyzer::new();
        for &(input, expected_surface, expected_root) in cases {
            assert_eq!(
                a.restore_diacritics(input),
                expected_surface,
                "contraction surface failed for {input}"
            );
            // Single-word disambiguation matches Strict on the expanded surface (or exact root).
            let got_root = a.root(input);
            let strict_surface_root = strict.root(
                expected_surface
                    .split_whitespace()
                    .next()
                    .unwrap_or(expected_surface),
            );
            assert!(
                got_root == expected_root || got_root == strict_surface_root,
                "contraction root failed for {input}: got {got_root:?}, expected {expected_root:?} (strict on {expected_surface:?} -> {strict_surface_root:?})"
            );
            let parses = a.analyze_with_mode(input, AnalysisMode::Informal);
            assert!(
                parses
                    .iter()
                    .any(|p| p.root == expected_root && p.pos == Pos::Verb),
                "analyze_with_mode({input:?}, Informal) missing verb root {expected_root:?}: {parses:?}"
            );
        }

        // Spoken contraction (`kalcam` → `kalacağım`) alongside formal Turkish (`Kalçam`) protection:
        assert_eq!(
            a.restore_diacritics("Yalnız kalcam heralde."),
            "Yalnız kalacağım herhalde."
        );
        assert_eq!(
            a.restore_diacritics("Kalçam çok ağrıyor."),
            "Kalçam çok ağrıyor."
        );
        let kalcam_parses = a.analyze_with_mode("kalcam", AnalysisMode::Informal);
        assert!(
            kalcam_parses
                .iter()
                .any(|p| p.root == "kal" && p.pos == Pos::Verb)
        );
        assert!(
            kalcam_parses
                .iter()
                .any(|p| p.root == "kalça" && p.pos == Pos::Noun)
        );

        // Bogus/non-verb strings must NEVER be fabricated into fake verbs
        for bogus in ["qxzwcam", "fintekiyom", "klmncam", "xyziyo"] {
            assert!(
                a.analyze_with_mode(bogus, AnalysisMode::Informal)
                    .is_empty(),
                "bogus verb {bogus:?} should not parse"
            );
            assert_eq!(a.restore_diacritics(bogus), bogus);
        }
    }

    #[test]
    fn static_lexicon_and_multiword_normalization_consistency() {
        let a = inf();
        let (s_cnt, m_cnt, st_cnt) = informal_lexicon_counts();
        assert!(
            s_cnt + m_cnt >= 120,
            "expected >= 120 curated lexicon entries, got single={s_cnt} multi={m_cnt} stems={st_cnt}"
        );

        // Single-token colloquialisms & misspellings
        for (input, expected) in [
            ("deil", "değil"),
            ("diil", "değil"),
            ("dğl", "değil"),
            ("bi", "bir"),
            ("tmm", "tamam"),
            ("slm", "selam"),
            ("mrb", "merhaba"),
            ("mrhb", "merhaba"),
            ("eyw", "eyvallah"),
            ("eyv", "eyvallah"),
            ("valla", "vallahi"),
            ("hakkaten", "hakikaten"),
            ("fln", "falan"),
            ("cnk", "çünkü"),
            ("ztn", "zaten"),
            ("bnc", "bence"),
            ("blyrm", "biliyorum"),
            ("kdr", "kadar"),
            ("icn", "için"),
            ("smd", "şimdi"),
            ("snr", "sonra"),
            ("onc", "önce"),
            ("heralde", "herhalde"),
            ("glba", "galiba"),
            ("malesef", "maalesef"),
            ("yanlız", "yalnız"),
            ("yalnış", "yanlış"),
            ("herkez", "herkes"),
            ("herkeze", "herkese"),
            ("herkezden", "herkesten"),
            ("şarz", "şarj"),
            ("şarzım", "şarjım"),
            ("egsoz", "egzoz"),
            ("süpriz", "sürpriz"),
            ("süprizler", "sürprizler"),
            ("orjinal", "orijinal"),
            ("traş", "tıraş"),
            ("pki", "peki"),
            ("olr", "olur"),
            ("olmz", "olmaz"),
            ("tşk", "teşekkürler"),
            ("tsk", "teşekkürler"),
            ("ltf", "lütfen"),
            ("ltfn", "lütfen"),
            ("gzl", "güzel"),
            ("ksnlkle", "kesinlikle"),
            ("grcktn", "gerçekten"),
            ("arkds", "arkadaş"),
            ("prblm", "problem"),
            ("msj", "mesaj"),
            ("tlf", "telefon"),
            ("nrml", "normal"),
            ("nie", "niye"),
        ] {
            assert_eq!(
                a.restore_diacritics(input),
                expected,
                "single-token restore failed for {input}"
            );
        }

        // Multi-word fused expressions + casing
        for (input, expected) in [
            ("herşey", "her şey"),
            ("Herşey", "Her şey"),
            ("HERŞEY", "HER ŞEY"),
            ("herşeyi", "her şeyi"),
            ("herşeyin", "her şeyin"),
            ("herşeyimizden", "her şeyimizden"),
            ("bişey", "bir şey"),
            ("birşey", "bir şey"),
            ("bişeyi", "bir şeyi"),
            ("bişeyler", "bir şeyler"),
            ("bişi", "bir şey"),
            ("hiçbişey", "hiçbir şey"),
            ("saol", "sağ ol"),
            ("sağol", "sağ ol"),
            ("saolasın", "sağ olasın"),
            ("sağolun", "sağ olun"),
            ("noluyo", "ne oluyor"),
            ("noluyor", "ne oluyor"),
            ("napıyosun", "ne yapıyorsun"),
            ("napıyon", "ne yapıyorsun"),
            ("nabıyon", "ne yapıyorsun"),
            ("napıcam", "ne yapacağım"),
            ("napcam", "ne yapacağım"),
            ("naber", "ne haber"),
            ("nbr", "ne haber"),
            ("hoşgeldin", "hoş geldin"),
            ("hoşbulduk", "hoş bulduk"),
            ("peşpeşe", "peş peşe"),
            ("ardarda", "art arda"),
            ("yanyana", "yan yana"),
            ("haftasonu", "hafta sonu"),
        ] {
            assert_eq!(
                a.restore_diacritics(input),
                expected,
                "multi-word restore failed for {input}"
            );
        }

        // Spec sentence examples: multi-word + elongation + contraction + ASCII
        assert_eq!(
            a.restore_diacritics("herşey çok güzeeeel olcak"),
            "her şey çok güzel olacak"
        );
        assert_eq!(
            a.restore_diacritics("Herşey çok güzeeeel olcak!"),
            "Her şey çok güzel olacak!"
        );
        assert_eq!(
            a.restore_diacritics("hersey cok iyi olcak"),
            "her şey çok iyi olacak"
        );
        assert_eq!(
            a.restore_diacritics("Slm, napıyosun? Ben birazdan geliyom, bişey lazım mı?"),
            "Selam, ne yapıyorsun? Ben birazdan geliyorum, bir şey lazım mı?"
        );

        // Single-word `analyze_with_mode` returns deterministic lexical head (`herşeyi` → `şey+Acc`)
        let herseyi_parses = a.analyze_with_mode("herşeyi", AnalysisMode::Informal);
        assert!(
            herseyi_parses
                .iter()
                .any(|p| p.root == "şey" && p.morphemes.iter().any(|m| m.id == MorphemeId::Acc)),
            "herşeyi should analyze with lexical head `şey+Acc`: {herseyi_parses:?}"
        );

        // `analyze_text` preserves exact byte offsets (`start <= end <= text.len()`) and splits multi-word
        let text = "Herşey çok güzeeeel olcak!";
        let sents = a.analyze_text(text);
        assert_eq!(sents.len(), 1);
        let toks = &sents[0];
        assert_eq!(toks.len(), 6); // Her, şey, çok, güzeeeel, olcak, !
        assert_eq!(toks[0].text, "Her");
        assert_eq!(toks[1].text, "şey");
        assert_eq!((toks[0].start, toks[0].end), (toks[1].start, toks[1].end));
        assert_eq!(&text[toks[0].start..toks[0].end], "Herşey");
        assert_eq!(toks[0].analysis.as_ref().unwrap().root, "her");
        assert_eq!(toks[1].analysis.as_ref().unwrap().root, "şey");
        assert_eq!(toks[3].analysis.as_ref().unwrap().root, "güzel");
        assert_eq!(toks[4].analysis.as_ref().unwrap().root, "ol");
        for t in toks {
            assert!(t.start <= t.end && t.end <= text.len());
            assert!(text.is_char_boundary(t.start) && text.is_char_boundary(t.end));
        }

        // `disambiguate` keeps 1:1 token length contract
        let dis = a.disambiguate(&["herşeyi", "anlattım", "."]);
        assert_eq!(dis.len(), 3);
        assert_eq!(dis[0].as_ref().unwrap().root, "şey");
        assert_eq!(dis[1].as_ref().unwrap().root, "anla");
        assert_eq!(dis[1].as_ref().unwrap().stem(), "anlat");

        // `search_roots` expands multi-word forms cleanly
        assert_eq!(
            a.search_roots("herşey çok güzeeeel olcak"),
            vec!["her", "şey", "çok", "güzel", "ol"]
        );
    }

    #[test]
    fn formal_homographs_hashtags_mentions_urls_and_strict_isolation() {
        let strict = Analyzer::new();
        let flex = strict.with_mode(AnalysisMode::Flexible);
        let informal = strict.with_mode(AnalysisMode::Informal);

        // Hashtags, mentions, URLs, emails, Roman numerals, dotted abbreviations are NEVER rewritten
        let social = "Bak #çooook güzel @yapcam https://ornek.tr/herşey a@b.co III. Selim Dr. Ali!";
        assert_eq!(informal.restore_diacritics(social), social);
        assert!(informal.analyze("#çooook").is_empty());
        assert!(informal.analyze("@yapcam").is_empty());
        assert!(informal.analyze("https://ornek.tr/yapcam").is_empty());

        // Formal homograph & clean Turkish sentence protection
        for clean in [
            "Elektrik direği devrildi.",
            "Yolun kenarında uzun bir direk var.",
            "Saat üçte buluşalım.",
            "İs kokusu geldi.",
            "TSK yeni açıklama yaptı.",
            "Ali dün oldu.",
            "Hakkım olanı aldım.",
            "Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı.",
            "Olcan Adın güzel bir gol attı.",
        ] {
            assert_eq!(
                informal.restore_diacritics(clean),
                clean,
                "clean formal sentence must not be corrupted: {clean}"
            );
        }

        // Custom overlay technical term `bi` is protected by candidate-union scoring
        let mut tech = informal.clone();
        tech.add_dictionary("bi [P:Noun]\n").unwrap();
        let bi_parses = tech.analyze("bi");
        assert!(
            bi_parses
                .iter()
                .any(|p| p.root == "bi" && p.pos == Pos::Noun)
        );
        assert!(bi_parses.iter().any(|p| p.root == "bir"));

        // Strict and Flexible modes remain 100% isolated from Informal rewrites
        for w in ["çooook", "yapcam", "geliyom", "tmm", "deil", "noluyo"] {
            assert!(
                strict.analyze(w).is_empty(),
                "Strict must remain untouched for {w}"
            );
            assert!(
                flex.analyze(w).is_empty(),
                "Flexible must remain untouched for {w}"
            );
            assert!(!informal.analyze(w).is_empty(), "Informal must analyze {w}");
        }
        assert_eq!(
            flex.restore_diacritics("herşey çok güzeeeel olcak"),
            "herşey çok güzeeeel olcak"
        );
        assert_eq!(
            strict.restore_diacritics("herşey çok güzeeeel olcak"),
            "herşey çok güzeeeel olcak"
        );

        // `disambiguate_detailed` and `search_stems` work consistently under Informal.
        let det = informal.disambiguate_detailed(&["herşey", "güzeeeel", "olcak"]);
        assert_eq!(det.len(), 3);
        assert!(
            det.iter()
                .all(|(sel, cands)| sel.is_some() && !cands.is_empty())
        );
        assert_eq!(
            informal.search_stems("teşekküüürler, herşey güzeeeel olcak"),
            vec!["teşekkür", "her", "şey", "güzel", "ol"]
        );
    }

    #[cfg(feature = "ud")]
    #[test]
    fn informal_ud_readings_and_analyze_text_alignment() {
        use crate::types::UposTag;

        let a = inf();
        let readings = a.disambiguate_full(&["Herşey", "çok", "güzeeeel", "olcak", "."]);
        assert_eq!(readings.len(), 5);
        assert_eq!(readings[0].analysis.as_ref().unwrap().root, "şey");
        assert_eq!(readings[2].analysis.as_ref().unwrap().root, "güzel");
        assert_eq!(readings[3].analysis.as_ref().unwrap().root, "ol");
        assert_eq!(readings[3].upos, UposTag::Verb);

        let text = "Herşey çok güzeeeel olcak!";
        let sents = a.analyze_text(text);
        assert_eq!(sents.len(), 1);
        assert_eq!(sents[0].len(), 6);
        assert_eq!(sents[0][0].text, "Her");
        assert_eq!(sents[0][1].text, "şey");
        assert_eq!(sents[0][4].upos, UposTag::Verb);
        assert_eq!(sents[0][4].lemma.as_deref(), Some("ol"));
    }
}
