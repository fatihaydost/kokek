//! Strictly acyclic leaf domain types shared across `kokek-core` (`Pos`, `PronounKind`,
//! `SpanKind`, `Span`, `UposTag`). Zero internal module imports and zero default runtime deps.

use std::fmt;

/// Lexical part-of-speech (14 variants, 1:1 with Zemberek's primary POS inventory).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Pos {
    Noun,
    ProperNoun,
    Abbreviation,
    Pronoun(PronounKind),
    Verb,
    Adjective,
    Numeral,
    Adverb,
    Postposition,
    Question,
    Conjunction,
    Interjection,
    Determiner,
    Duplicator,
}

/// Pronoun sub-category carried by [`Pos::Pronoun`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PronounKind {
    Personal,
    Demonstrative,
    Quantifier,
    Question,
    Reflexive,
    Other,
}

impl Pos {
    /// Canonical English tag (`"Noun"`, `"ProperNoun"`, `"Abbreviation"`, `"Pronoun"`, ...).
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Noun => "Noun",
            Self::ProperNoun => "ProperNoun",
            Self::Abbreviation => "Abbreviation",
            Self::Pronoun(_) => "Pronoun",
            Self::Verb => "Verb",
            Self::Adjective => "Adjective",
            Self::Numeral => "Numeral",
            Self::Adverb => "Adverb",
            Self::Postposition => "Postposition",
            Self::Question => "Question",
            Self::Conjunction => "Conjunction",
            Self::Interjection => "Interjection",
            Self::Determiner => "Determiner",
            Self::Duplicator => "Duplicator",
        }
    }

    /// Legacy Turkish compatibility tag (`"Isim"`, `"Ozel"`, `"Kisa"`, `"Zamir"`, `"Fiil"`, ...).
    #[inline]
    pub const fn as_tr_str(self) -> &'static str {
        match self {
            Self::Noun => "Isim",
            Self::ProperNoun => "Ozel",
            Self::Abbreviation => "Kisa",
            Self::Pronoun(_) => "Zamir",
            Self::Verb => "Fiil",
            Self::Adjective => "Sifat",
            Self::Numeral => "Sayi",
            Self::Adverb => "Zarf",
            Self::Postposition => "Edat",
            Self::Question => "Soru",
            Self::Conjunction => "Baglac",
            Self::Interjection => "Unlem",
            Self::Determiner => "Bel",
            Self::Duplicator => "Ik",
        }
    }
}

impl fmt::Display for Pos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Tokenizer span classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "lowercase")
)]
pub enum SpanKind {
    Word,
    Number,
    Punctuation,
    /// URL, e-mail address, hashtag (`#tag`), or mention (`@user`).
    Address,
}

impl SpanKind {
    /// Canonical English tag: `"word"`, `"number"`, `"punctuation"`, `"address"`.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Word => "word",
            Self::Number => "number",
            Self::Punctuation => "punctuation",
            Self::Address => "address",
        }
    }

    /// Legacy Turkish compatibility tag: `"kelime"`, `"sayi"`, `"noktalama"`, `"adres"`.
    #[inline]
    pub const fn as_tr_str(self) -> &'static str {
        match self {
            Self::Word => "kelime",
            Self::Number => "sayi",
            Self::Punctuation => "noktalama",
            Self::Address => "adres",
        }
    }
}

impl fmt::Display for SpanKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Zero-copy token slice with UTF-8 byte offsets into source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Span<'a> {
    pub text: &'a str,
    pub start: usize,
    pub end: usize,
    pub kind: SpanKind,
}

/// Universal Dependencies v2 part-of-speech tag (17 canonical variants, alphabetical order
/// matching `KKM1` UPOS model tag indices `0..17`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "UPPERCASE")
)]
pub enum UposTag {
    Adj = 0,
    Adp = 1,
    Adv = 2,
    Aux = 3,
    Cconj = 4,
    Det = 5,
    Intj = 6,
    Noun = 7,
    Num = 8,
    Part = 9,
    Pron = 10,
    Propn = 11,
    Punct = 12,
    Sconj = 13,
    Sym = 14,
    Verb = 15,
    X = 16,
}

impl UposTag {
    /// Canonical uppercase UD v2 tag string (`"ADJ"`, `"ADP"`, ..., `"X"`).
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Adj => "ADJ",
            Self::Adp => "ADP",
            Self::Adv => "ADV",
            Self::Aux => "AUX",
            Self::Cconj => "CCONJ",
            Self::Det => "DET",
            Self::Intj => "INTJ",
            Self::Noun => "NOUN",
            Self::Num => "NUM",
            Self::Part => "PART",
            Self::Pron => "PRON",
            Self::Propn => "PROPN",
            Self::Punct => "PUNCT",
            Self::Sconj => "SCONJ",
            Self::Sym => "SYM",
            Self::Verb => "VERB",
            Self::X => "X",
        }
    }

    /// Converts a canonical `0..17` UPOS tag index into a [`UposTag`].
    #[inline]
    pub const fn from_index(index: usize) -> Option<Self> {
        Some(match index {
            0 => Self::Adj,
            1 => Self::Adp,
            2 => Self::Adv,
            3 => Self::Aux,
            4 => Self::Cconj,
            5 => Self::Det,
            6 => Self::Intj,
            7 => Self::Noun,
            8 => Self::Num,
            9 => Self::Part,
            10 => Self::Pron,
            11 => Self::Propn,
            12 => Self::Punct,
            13 => Self::Sconj,
            14 => Self::Sym,
            15 => Self::Verb,
            16 => Self::X,
            _ => return None,
        })
    }

    /// Parses a canonical uppercase UD v2 UPOS tag string (`"NOUN"`, `"VERB"`, etc.).
    #[inline]
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "ADJ" => Self::Adj,
            "ADP" => Self::Adp,
            "ADV" => Self::Adv,
            "AUX" => Self::Aux,
            "CCONJ" => Self::Cconj,
            "DET" => Self::Det,
            "INTJ" => Self::Intj,
            "NOUN" => Self::Noun,
            "NUM" => Self::Num,
            "PART" => Self::Part,
            "PRON" => Self::Pron,
            "PROPN" => Self::Propn,
            "PUNCT" => Self::Punct,
            "SCONJ" => Self::Sconj,
            "SYM" => Self::Sym,
            "VERB" => Self::Verb,
            "X" => Self::X,
            _ => return None,
        })
    }
}

impl fmt::Display for UposTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
