//! Morphological parse types (`Ek`, `Analiz`) and derivational POS updates.

use crate::lexicon::Tur;

/// Bir ekin kimliği (Zemberek adlarıyla) ve yüzeydeki biçimi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ek {
    pub kimlik: &'static str,
    pub yuzey: String,
}

/// Optional stem-base override `(compound_root, vowel_stem)` carried ONLY for non-default
/// (`OverlayLexicon` / custom `KKL1`) roots whose derivation base differs from the embedded lexicon.
pub(crate) type StemBaseBox = Box<(Option<Box<str>>, Option<Box<str>>)>;

#[derive(Clone, Debug)]
pub struct Analiz {
    /// Şapkasız kök, bölütlemede yazılır (kağıt).
    pub kok: String,
    /// Sözlükteki yazım (kâğıt).
    pub lemma: String,
    pub tur: Tur,
    pub ekler: Vec<Ek>,
    pub(crate) stem_override: Option<StemBaseBox>,
}

impl PartialEq for Analiz {
    fn eq(&self, other: &Self) -> bool {
        self.kok == other.kok
            && self.lemma == other.lemma
            && self.tur == other.tur
            && self.ekler == other.ekler
    }
}

impl Eq for Analiz {}

impl Analiz {
    #[inline]
    pub(crate) fn new(kok: String, lemma: String, tur: Tur, ekler: Vec<Ek>) -> Self {
        Self {
            kok,
            lemma,
            tur,
            ekler,
            stem_override: None,
        }
    }

    /// `kitap+lar+ımız+dan` biçimi.
    pub fn bolutleme(&self) -> String {
        let mut s = self.kok.clone();
        for e in &self.ekler {
            s.push('+');
            s.push_str(&e.yuzey);
        }
        s
    }

    /// Kök türünden başlayıp yapım eklerini izleyerek kelimenin türemiş son sözcük türünü verir.
    pub fn son_tur(&self) -> Tur {
        self.ekler
            .iter()
            .fold(self.tur, |tur, e| ek_son_turu(tur, e.kimlik))
    }
}

/// Yapım ekinin ürettiği sözcük türü; çekim eklerinde mevcut türü korur.
pub(crate) fn ek_son_turu(tur: Tur, kimlik: &str) -> Tur {
    match kimlik {
        "Become" | "Acquire" | "Caus" | "Pass" | "Able" | "Unable" | "EverSince" | "Repeat"
        | "Almost" | "Hastily" | "Stay" | "Start" => Tur::Fiil,
        "Ness" | "Dim" | "Inf1" | "Inf2" | "Inf3" | "ActOf" | "NotState" => Tur::Isim,
        "With" | "Without" | "Rel" | "Related" | "FitFor" | "JustLike" | "Agt" | "FeelLike"
        | "PastPart" | "FutPart" | "NarrPart" | "PresPart" | "AorPart" => Tur::Sifat,
        "Ly"
        | "AsIf"
        | "While"
        | "When"
        | "SinceDoingSo"
        | "ByDoingSo"
        | "Adamantly"
        | "AfterDoingSo"
        | "WithoutBeingAbleToHaveDoneSo"
        | "AsLongAs"
        | "WithoutHavingDoneSo" => Tur::Zarf,
        _ => tur,
    }
}
