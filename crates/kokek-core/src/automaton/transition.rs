//! Morphological parse types (`Morpheme`, `Analysis`) and derivational POS updates.

use crate::types::Pos;

use super::state::MorphemeId;

/// A single surface-realized morpheme in a morphological analysis chain.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Morpheme {
    /// Canonical Zemberek morpheme tag.
    pub id: MorphemeId,
    /// Surface string realized in the analyzed word.
    pub surface: String,
}

/// Optional stem-base override `(compound_root, vowel_stem)` carried ONLY for non-default
/// (`OverlayLexicon` / custom `KKL1`) roots whose derivation base differs from the embedded lexicon.
pub(crate) type StemBaseBox = Box<(Option<Box<str>>, Option<Box<str>>)>;

/// Single morphological parse of a Turkish word.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Analysis {
    /// Deep dictionary root without circumflex (`"kağıt"`, `"göz"`, `"kitap"`).
    pub root: String,
    /// Original dictionary headword preserving circumflex (`"kâğıt"`).
    pub dictionary_form: String,
    /// Root lexical part-of-speech.
    pub pos: Pos,
    /// Surface-realized morpheme chain.
    pub morphemes: Vec<Morpheme>,
    #[cfg_attr(feature = "serde", serde(skip))]
    pub(crate) stem_override: Option<StemBaseBox>,
}

impl PartialEq for Analysis {
    fn eq(&self, other: &Self) -> bool {
        self.root == other.root
            && self.dictionary_form == other.dictionary_form
            && self.pos == other.pos
            && self.morphemes == other.morphemes
    }
}

impl Eq for Analysis {}

impl Analysis {
    #[inline]
    pub(crate) fn new(
        root: String,
        dictionary_form: String,
        pos: Pos,
        morphemes: Vec<Morpheme>,
    ) -> Self {
        Self {
            root,
            dictionary_form,
            pos,
            morphemes,
            stem_override: None,
        }
    }

    /// Root + surface morpheme segmentation (`"kitap+lar+ımız+dan"`).
    pub fn segmentation(&self) -> String {
        let mut s = self.root.clone();
        for m in &self.morphemes {
            s.push('+');
            s.push_str(&m.surface);
        }
        s
    }

    /// Part-of-speech after applying all derivational morphemes (`"önem+li"` -> `Pos::Adjective`).
    pub fn derived_pos(&self) -> Pos {
        self.morphemes
            .iter()
            .fold(self.pos, |pos, m| derived_pos_step(pos, m.id))
    }
}

/// Applies a single derivational morpheme's target POS; inflectional morphemes preserve `pos`.
#[inline]
pub(crate) fn derived_pos_step(pos: Pos, id: MorphemeId) -> Pos {
    use MorphemeId::*;
    match id {
        Become | Acquire | Caus | Pass | Able | Unable | EverSince | Repeat | Almost | Hastily
        | Stay | Start => Pos::Verb,
        Ness | Dim | Inf1 | Inf2 | Inf3 | ActOf | NotState => Pos::Noun,
        With | Without | Rel | Related | FitFor | JustLike | Agt | FeelLike | PastPart
        | FutPart | NarrPart | PresPart | AorPart => Pos::Adjective,
        Ly
        | AsIf
        | While
        | When
        | SinceDoingSo
        | ByDoingSo
        | Adamantly
        | AfterDoingSo
        | WithoutBeingAbleToHaveDoneSo
        | AsLongAs
        | WithoutHavingDoneSo => Pos::Adverb,
        _ => pos,
    }
}
