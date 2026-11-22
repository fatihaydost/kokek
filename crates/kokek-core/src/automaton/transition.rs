//! Morphological parse types (`Ek`, `Analiz`), derivational POS updates, and history stepping.

use crate::lexicon::Tur;

use super::{Durum, Gecmis, I_ABLE_PASTPART, I_ADJ, ek_biti, turetme_mi};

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

#[inline(always)]
pub(crate) fn gecis_ilerlet(
    d: Durum,
    sonraki: Durum,
    kimlik: &'static str,
    kalip: &'static str,
    h: Gecmis,
    son_ek: &'static str,
    yol_uz: usize,
) -> (Gecmis, bool) {
    let mut sonraki_h = Gecmis {
        sifatli: h.sifatli || sonraki == Durum::SKok,
        icerir: h.icerir
            | ek_biti(kimlik)
            | if matches!(sonraki, Durum::SKok | Durum::SFiil | Durum::SFiilS) {
                I_ADJ
            } else {
                0
            },
        ..h
    };
    let turetme = turetme_mi(kimlik, d, sonraki);
    if turetme {
        if d == Durum::Pnon && h.sifattan_isim && h.grup_bos && !h.cogul_grup {
            sonraki_h.bos_sifat_isim_gecti = true;
        }
        sonraki_h.tur_onceki = h.tur_son;
        sonraki_h.tur_son = if kimlik.is_empty() { "Zero" } else { kimlik };
        sonraki_h.grup_bos = true;
        sonraki_h.sifattan_isim = kimlik.is_empty() && d == Durum::SKok && sonraki == Durum::Kok;
        // Fiile geçişte çoğul bilgisi kalır: kişi koşulu önceki (isim) grubuna bakar.
        if !matches!(sonraki, Durum::NFiil | Durum::PFiil) {
            sonraki_h.cogul_grup = false;
        }
    }
    if matches!(sonraki, Durum::Pnon | Durum::Iyelik | Durum::Iyelik3) {
        sonraki_h.cogul_hemen = d == Durum::Cogul;
        sonraki_h.su_tekil = d == Durum::SuTekil;
    }
    if kimlik == "PastPart" && d == Durum::FKok && son_ek == "Able" {
        sonraki_h.icerir |= I_ABLE_PASTPART;
    }
    match sonraki {
        Durum::Cogul => sonraki_h.cogul_grup = true,
        Durum::SKok => sonraki_h.cogul_grup = false,
        Durum::ZP1sg => sonraki_h.zamir_p = "P1sg",
        Durum::ZP2sg => sonraki_h.zamir_p = "P2sg",
        Durum::ZP1pl => sonraki_h.zamir_p = "P1pl",
        Durum::ZP2pl => sonraki_h.zamir_p = "P2pl",
        Durum::FProg1
        | Durum::FProg2
        | Durum::FAor
        | Durum::FAorNeg
        | Durum::FAorNegBos
        | Durum::FPast
        | Durum::FNarr
        | Durum::FFut
        | Durum::FOpt
        | Durum::FDesr
        | Durum::FNeces
        | Durum::FCond
        | Durum::FPastAfter
        | Durum::FNarrAfter
        | Durum::FImp
        | Durum::FImpYe
        | Durum::FImpYi => {
            sonraki_h.f_durum = sonraki;
            sonraki_h.f_zaman = match sonraki {
                Durum::FProg1 => "Prog1",
                Durum::FProg2 => "Prog2",
                Durum::FAor | Durum::FAorNeg | Durum::FAorNegBos => "Aor",
                Durum::FPast | Durum::FPastAfter => "Past",
                Durum::FNarr | Durum::FNarrAfter => "Narr",
                Durum::FFut => "Fut",
                Durum::FOpt => "Opt",
                Durum::FDesr => "Desr",
                Durum::FNeces => "Neces",
                Durum::FCond => "Cond",
                _ => "Imp",
            };
            if matches!(sonraki, Durum::FCond | Durum::FDesr) {
                sonraki_h.f_kosul = true;
            }
        }
        Durum::IPast => sonraki_h.imek_gecmis = true,
        Durum::NFiil | Durum::PFiil => {
            sonraki_h.fiilde = true;
            sonraki_h.fiil_bas = yol_uz;
            sonraki_h.zamir_fiil = sonraki == Durum::PFiil;
            sonraki_h.fiil_once = son_ek;
        }
        _ => {}
    }
    // Boş kalıp (A3sg, Pnon gibi) ya da ünlüden sonra düşen tek ünlülü ek (ki + I):
    // Zemberek'te ikisi de yüzeysiz geçiştir.
    // Zemberek LastDerivationIs: her türetme son türetmeyi değiştirir.
    if turetme {
        sonraki_h.son_turetme = "";
    }
    match (kimlik, kalip) {
        ("Caus", "t") => sonraki_h.son_turetme = "CausT",
        ("Caus", _) => sonraki_h.son_turetme = "CausTir",
        ("Pass", _) => {
            sonraki_h.son_turetme = "Pass";
            sonraki_h.edilgen = true;
        }
        ("Able", _) if sonraki == Durum::FKok => sonraki_h.son_turetme = "Able",
        _ => {}
    }
    (sonraki_h, turetme)
}
