//! Morphotactic automaton state (`Durum`, 130 variants `0..=129`) and compact morpheme
//! identifiers (`EkId` / `MorphemeId`, `#[repr(u8)]`).

use std::fmt;

/// Total number of states in the morphotactic automaton.
pub const STATE_COUNT: usize = 130;

/// Morphotactic automaton state (1:1 with Zemberek `TurkishMorphotactics` states).
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Durum {
    // İsim (Zemberek noun_S, a3sg_S, a3pl_S, pnon_S, p1sg_S…, p3sg_S)
    #[default]
    Kok = 0,
    Tekil = 1,
    Cogul = 2,
    Pnon = 3,
    /// 1. ve 2. kişi iyeliği.
    Iyelik = 4,
    /// 3. kişi iyeliği: haller n'li.
    Iyelik3 = 5,
    Hal = 6,
    /// Bulunma: ardından `-ki` gelebilir (evde-ki).
    HalLoc = 7,
    /// İlgi: ardından `-ki` zamir yapar (masanın-ki).
    HalGen = 8,
    /// Sıfat (Zemberek adjectiveRoot_ST): sıfat kökü ya da `-ki`, `-lI`, `-sIz` gibi türetmeden sonra.
    SKok = 9,
    /// Bileşik ismin yalın, bitemeyen hali (Zemberek nom_S): yalnız türetme (zeytinyağ-lı).
    PnonBilesik = 10,
    /// İlgi + `-ki` → zamir (masanınki-ler-i).
    RelZamir = 11,
    RelZamirCogul = 12,
    /// Bileşik ismin iyeliksiz gövdesi (baştaç-).
    BilesikKok = 13,
    BilesikCogul = 14,
    // Zamir
    ZKisi = 15,
    ZKisiDegisik = 16,
    ZIsaret = 17,
    ZMiktar = 18,
    ZMiktarDegisik = 19,
    ZMiktar3Tekil = 20,
    ZMiktar3Cogul = 21,
    ZMiktar1Cogul = 22,
    ZMiktar2Cogul = 23,
    ZSoru = 24,
    ZSoru3Tekil = 25,
    ZSoru3Cogul = 26,
    ZDonus = 27,
    ZPnon = 28,
    ZP1sg = 29,
    ZP2sg = 30,
    ZP3sg = 31,
    ZP1pl = 32,
    ZP2pl = 33,
    ZP3pl = 34,
    ZHal = 35,
    ZHalLoc = 36,
    ZHalGen = 37,
    // Ek-fiil (Zemberek nVerb_S…; zamirde pvVerbRoot_S, kişi koşulları ayrı)
    NFiil = 38,
    PFiil = 39,
    NSimdiki = 40,
    NGecmis = 41,
    NRivayet = 42,
    NSart = 43,
    /// Kişi eki almış, bitebilir (A1sg… A3pl).
    NKisi = 44,
    /// Şimdiki zamanda boş 3. tekil: tek başına bitemez, `-DIr` ister (elma-dır).
    NA3sgBos = 45,
    /// Geçmiş/rivayet/şartta boş 3. tekil (elmaydı).
    NA3sgSon = 46,
    NKop = 47,
    NKopA3pl = 48,
    /// `+yken`, `-cAsInA`: zarfa dönen son ek.
    NZarf = 49,
    // Fiil (Zemberek connectVerbs)
    FKok = 50,
    FKokPasssiz = 51,
    FKokKavr = 52,
    FKokIyor = 53,
    FDeYe = 54,
    FDiYi = 55,
    FImp = 56,
    FImpYe = 57,
    FImpYi = 58,
    FNeg = 59,
    FNegProg = 60,
    FUnableProg = 61,
    FAbleNeg = 62,
    FProg1 = 63,
    FProg2 = 64,
    FAor = 65,
    FAorNeg = 66,
    FAorNegBos = 67,
    FPast = 68,
    FNarr = 69,
    FFut = 70,
    FOpt = 71,
    FDesr = 72,
    FNeces = 73,
    FCond = 74,
    FPastAfter = 75,
    FNarrAfter = 76,
    FA1sg = 77,
    FA2sg = 78,
    FA3sg = 79,
    FA1pl = 80,
    FA2pl = 81,
    FA3pl = 82,
    FCopA3pl = 83,
    FCop = 84,
    /// Kişiden sonra gelen ve sonu olan ek (yapar-lar-dı, geldi-m-se).
    FSon = 85,
    // imek (i-di, i-miş, i-se)
    IKok = 86,
    IPast = 87,
    INarr = 88,
    ICond = 89,
    IKisi = 90,
    IA3sg = 91,
    ICop = 92,
    FDegil = 93,
    // Fiilden türetme hedefleri
    /// -mAk isim-fiili (Zemberek nounInf1Root_S): yalnız yalın, -tAn, -tA, -lA.
    Inf1Pnon = 94,
    /// -mAcA (nounActOfRoot_S).
    ActOfKok = 95,
    ActOfPnon = 96,
    /// Sıfat-fiil sıfatı, iyelik alabilir (adjAfterVerb_S: -DIk, -yAcAk).
    SFiilS = 97,
    /// Sıfat-fiil sıfatı, terminal (adjAfterVerb_ST: -yIcI, -Ir, -yAn, -yAsI, -mAz).
    SFiil = 98,
    /// Sıfat-fiilin iyelikli hali (aP1sg_ST…), bitmiş.
    SFiilIyelik = 99,
    /// -yIncA (advNounRoot_ST): zarf, ardından yalnız yönelme (gelince-ye).
    ZarfIsim = 100,
    /// su / akarsu tekil (Zemberek a3sgSu_S): suyu, suyun.
    SuTekil = 101,
    /// -yAcAk, -yAn, -yAsI'dan sonra: isme yalnız ardında ek varsa (Zemberek HAS_TAIL).
    FutPartAra = 102,
    PresPartAra = 103,
    FeelLikeAra = 104,
    /// Son ünlüsü düşmüş gövde (nounLastVowelDropRoot_S, a3sg/a3pl/pNonLastVowelDrop_S).
    LvdKok = 105,
    LvdTekil = 106,
    LvdPnon = 107,
    // Kapalı sınıflar
    /// Sayı kökü (numeralRoot_ST).
    SayiKok = 108,
    /// Eksiz kök: bağlaç, ünlem, belirleyici, ikileme, zarf (…Root_ST).
    Eksiz = 109,
    /// öyle/böyle/şöyle (advForVerbDeriv_ST): ek-fiil alır.
    ZarfFiil = 110,
    /// Edat kökü (postpRoot_ST): ek-fiil alır; gibi/sonra isim gibi çekilir (po2n*).
    EKok = 111,
    PoKok = 112,
    PoA3sg = 113,
    PoA3pl = 114,
    PoP3sg = 115,
    PoPnon = 116,
    /// gibi-m-e, gibi-n-e, gibi-miz-e, gibi-niz-e: yalnız yönelme.
    PoP1 = 117,
    PoHal = 118,
    /// Soru eki (questionRoot_S ve q*).
    QKok = 119,
    QSimdiki = 120,
    QGecmis = 121,
    QRivayet = 122,
    /// 1./2. kişi, ardından -DIr gelebilir.
    QKisi = 123,
    /// Geçmişten sonra kişi: -DIr yok (mı-ydı-m-dır olmaz).
    QKisiG = 124,
    QA3sg = 125,
    QA3sgG = 126,
    QKopA3pl = 127,
    QSon = 128,
    /// Şimdiki ek-fiil 3. çoğul (`nPresent_S/pvPresent_S -> nA3pl_ST/pvA3pl_ST`):
    /// ardından `-dIr` ile (Abl/Dat/Ins/Loc sonrası veya zamirde) `-dI/-mIş/-sA/-ken` alabilir.
    NA3plPres = 129,
}

impl Durum {
    #[inline(always)]
    pub const fn as_usize(self) -> usize {
        self as usize
    }

    /// Returns `true` iff a Turkish surface word may legally end in this state.
    #[inline(always)]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Pnon
                | Self::Iyelik
                | Self::Iyelik3
                | Self::Hal
                | Self::HalLoc
                | Self::HalGen
                | Self::SKok
                | Self::RelZamir
                | Self::RelZamirCogul
                | Self::ZPnon
                | Self::ZP1sg
                | Self::ZP2sg
                | Self::ZP3sg
                | Self::ZP1pl
                | Self::ZP2pl
                | Self::ZP3pl
                | Self::ZHal
                | Self::ZHalLoc
                | Self::ZHalGen
                | Self::NKisi
                | Self::NA3plPres
                | Self::NA3sgSon
                | Self::NKop
                | Self::NZarf
                | Self::FA1sg
                | Self::FA2sg
                | Self::FA3sg
                | Self::FA1pl
                | Self::FA2pl
                | Self::FA3pl
                | Self::FCop
                | Self::FSon
                | Self::IKisi
                | Self::IA3sg
                | Self::ICop
                | Self::Inf1Pnon
                | Self::ActOfPnon
                | Self::SFiil
                | Self::SFiilIyelik
                | Self::ZarfIsim
                | Self::SayiKok
                | Self::Eksiz
                | Self::ZarfFiil
                | Self::EKok
                | Self::PoHal
                | Self::QKisi
                | Self::QKisiG
                | Self::QA3sg
                | Self::QA3sgG
                | Self::QSon
        )
    }

    /// Static ASCII diagnostic name of this state (used in `KokekError::InvalidMorphemeSequence`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Kok => "Kok",
            Self::Tekil => "Tekil",
            Self::Cogul => "Cogul",
            Self::Pnon => "Pnon",
            Self::Iyelik => "Iyelik",
            Self::Iyelik3 => "Iyelik3",
            Self::Hal => "Hal",
            Self::HalLoc => "HalLoc",
            Self::HalGen => "HalGen",
            Self::SKok => "SKok",
            Self::PnonBilesik => "PnonBilesik",
            Self::RelZamir => "RelZamir",
            Self::RelZamirCogul => "RelZamirCogul",
            Self::BilesikKok => "BilesikKok",
            Self::BilesikCogul => "BilesikCogul",
            Self::ZKisi => "ZKisi",
            Self::ZKisiDegisik => "ZKisiDegisik",
            Self::ZIsaret => "ZIsaret",
            Self::ZMiktar => "ZMiktar",
            Self::ZMiktarDegisik => "ZMiktarDegisik",
            Self::ZMiktar3Tekil => "ZMiktar3Tekil",
            Self::ZMiktar3Cogul => "ZMiktar3Cogul",
            Self::ZMiktar1Cogul => "ZMiktar1Cogul",
            Self::ZMiktar2Cogul => "ZMiktar2Cogul",
            Self::ZSoru => "ZSoru",
            Self::ZSoru3Tekil => "ZSoru3Tekil",
            Self::ZSoru3Cogul => "ZSoru3Cogul",
            Self::ZDonus => "ZDonus",
            Self::ZPnon => "ZPnon",
            Self::ZP1sg => "ZP1sg",
            Self::ZP2sg => "ZP2sg",
            Self::ZP3sg => "ZP3sg",
            Self::ZP1pl => "ZP1pl",
            Self::ZP2pl => "ZP2pl",
            Self::ZP3pl => "ZP3pl",
            Self::ZHal => "ZHal",
            Self::ZHalLoc => "ZHalLoc",
            Self::ZHalGen => "ZHalGen",
            Self::NFiil => "NFiil",
            Self::PFiil => "PFiil",
            Self::NSimdiki => "NSimdiki",
            Self::NGecmis => "NGecmis",
            Self::NRivayet => "NRivayet",
            Self::NSart => "NSart",
            Self::NKisi => "NKisi",
            Self::NA3sgBos => "NA3sgBos",
            Self::NA3sgSon => "NA3sgSon",
            Self::NKop => "NKop",
            Self::NKopA3pl => "NKopA3pl",
            Self::NZarf => "NZarf",
            Self::FKok => "FKok",
            Self::FKokPasssiz => "FKokPasssiz",
            Self::FKokKavr => "FKokKavr",
            Self::FKokIyor => "FKokIyor",
            Self::FDeYe => "FDeYe",
            Self::FDiYi => "FDiYi",
            Self::FImp => "FImp",
            Self::FImpYe => "FImpYe",
            Self::FImpYi => "FImpYi",
            Self::FNeg => "FNeg",
            Self::FNegProg => "FNegProg",
            Self::FUnableProg => "FUnableProg",
            Self::FAbleNeg => "FAbleNeg",
            Self::FProg1 => "FProg1",
            Self::FProg2 => "FProg2",
            Self::FAor => "FAor",
            Self::FAorNeg => "FAorNeg",
            Self::FAorNegBos => "FAorNegBos",
            Self::FPast => "FPast",
            Self::FNarr => "FNarr",
            Self::FFut => "FFut",
            Self::FOpt => "FOpt",
            Self::FDesr => "FDesr",
            Self::FNeces => "FNeces",
            Self::FCond => "FCond",
            Self::FPastAfter => "FPastAfter",
            Self::FNarrAfter => "FNarrAfter",
            Self::FA1sg => "FA1sg",
            Self::FA2sg => "FA2sg",
            Self::FA3sg => "FA3sg",
            Self::FA1pl => "FA1pl",
            Self::FA2pl => "FA2pl",
            Self::FA3pl => "FA3pl",
            Self::FCopA3pl => "FCopA3pl",
            Self::FCop => "FCop",
            Self::FSon => "FSon",
            Self::IKok => "IKok",
            Self::IPast => "IPast",
            Self::INarr => "INarr",
            Self::ICond => "ICond",
            Self::IKisi => "IKisi",
            Self::IA3sg => "IA3sg",
            Self::ICop => "ICop",
            Self::FDegil => "FDegil",
            Self::Inf1Pnon => "Inf1Pnon",
            Self::ActOfKok => "ActOfKok",
            Self::ActOfPnon => "ActOfPnon",
            Self::SFiilS => "SFiilS",
            Self::SFiil => "SFiil",
            Self::SFiilIyelik => "SFiilIyelik",
            Self::ZarfIsim => "ZarfIsim",
            Self::SuTekil => "SuTekil",
            Self::FutPartAra => "FutPartAra",
            Self::PresPartAra => "PresPartAra",
            Self::FeelLikeAra => "FeelLikeAra",
            Self::LvdKok => "LvdKok",
            Self::LvdTekil => "LvdTekil",
            Self::LvdPnon => "LvdPnon",
            Self::SayiKok => "SayiKok",
            Self::Eksiz => "Eksiz",
            Self::ZarfFiil => "ZarfFiil",
            Self::EKok => "EKok",
            Self::PoKok => "PoKok",
            Self::PoA3sg => "PoA3sg",
            Self::PoA3pl => "PoA3pl",
            Self::PoP3sg => "PoP3sg",
            Self::PoPnon => "PoPnon",
            Self::PoP1 => "PoP1",
            Self::PoHal => "PoHal",
            Self::QKok => "QKok",
            Self::QSimdiki => "QSimdiki",
            Self::QGecmis => "QGecmis",
            Self::QRivayet => "QRivayet",
            Self::QKisi => "QKisi",
            Self::QKisiG => "QKisiG",
            Self::QA3sg => "QA3sg",
            Self::QA3sgG => "QA3sgG",
            Self::QKopA3pl => "QKopA3pl",
            Self::QSon => "QSon",
            Self::NA3plPres => "NA3plPres",
        }
    }
}

/// Compact canonical morpheme identifier (Zemberek tag inventory, `#[repr(u8)]`),
/// covering all 75 automaton morphemes, `Zero`, and 5 auxiliary tags (`Ord`, `Dist`,
/// `FitFor`, `Reflex`, `Recip`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MorphemeId {
    /// Zero/epsilon transition (no surface morpheme label).
    #[default]
    Zero = 0,
    // Agreement / person
    A1sg = 1,
    A2sg = 2,
    A3sg = 3,
    A1pl = 4,
    A2pl = 5,
    A3pl = 6,
    // Possessive
    Pnon = 7,
    P1sg = 8,
    P2sg = 9,
    P3sg = 10,
    P1pl = 11,
    P2pl = 12,
    P3pl = 13,
    // Nominal cases
    Nom = 14,
    Dat = 15,
    Acc = 16,
    Abl = 17,
    Loc = 18,
    Ins = 19,
    Gen = 20,
    Equ = 21,
    // Relative / copula / tense / aspect / mood
    Rel = 22,
    Pres = 23,
    Past = 24,
    Narr = 25,
    Cond = 26,
    Cop = 27,
    While = 28,
    Prog1 = 29,
    Prog2 = 30,
    Aor = 31,
    Fut = 32,
    Opt = 33,
    Desr = 34,
    Neces = 35,
    Neg = 36,
    // Voice / ability
    Caus = 37,
    Pass = 38,
    Able = 39,
    Unable = 40,
    // Deverbal derivations
    Inf1 = 41,
    Inf2 = 42,
    Inf3 = 43,
    ActOf = 44,
    PastPart = 45,
    FutPart = 46,
    NarrPart = 47,
    AorPart = 48,
    PresPart = 49,
    FeelLike = 50,
    NotState = 51,
    When = 52,
    SinceDoingSo = 53,
    ByDoingSo = 54,
    Adamantly = 55,
    AfterDoingSo = 56,
    WithoutBeingAbleToHaveDoneSo = 57,
    AsLongAs = 58,
    WithoutHavingDoneSo = 59,
    EverSince = 60,
    Repeat = 61,
    Almost = 62,
    Hastily = 63,
    Stay = 64,
    Start = 65,
    // Denominal / deadjectival derivations
    Dim = 66,
    Ness = 67,
    Agt = 68,
    With = 69,
    Without = 70,
    JustLike = 71,
    Related = 72,
    Become = 73,
    Acquire = 74,
    Ly = 75,
    AsIf = 76,
    // Auxiliary tags (synthesized by UD lemma normalization & voice/derivation mapping)
    Ord = 77,
    Dist = 78,
    FitFor = 79,
    Reflex = 80,
    Recip = 81,
}

/// Turkish compatibility alias for [`MorphemeId`].
pub type EkId = MorphemeId;

pub const I_ADJ: u32 = 1;
pub const I_AGT: u32 = 1 << 1;
pub const I_NESS: u32 = 1 << 2;
pub const I_WITH: u32 = 1 << 3;
pub const I_WITHOUT: u32 = 1 << 4;
pub const I_JUSTLIKE: u32 = 1 << 5;
pub const I_RELATED: u32 = 1 << 6;
pub const I_ASIF: u32 = 1 << 7;
pub const I_LY: u32 = 1 << 8;
pub const I_DIM: u32 = 1 << 9;
pub const I_INF1: u32 = 1 << 10;
pub const I_INF2: u32 = 1 << 11;
pub const I_INF3: u32 = 1 << 12;
pub const I_PASTPART: u32 = 1 << 13;
pub const I_FUTPART: u32 = 1 << 14;
pub const I_PRESPART: u32 = 1 << 15;
pub const I_NARRPART: u32 = 1 << 16;
pub const I_ABLE: u32 = 1 << 17;
pub const I_AORPART: u32 = 1 << 18;
/// Bitişik `able verb pastPart` dizisi (Zemberek: yapabildiğince).
pub const I_ABLE_PASTPART: u32 = 1 << 19;
pub const I_FEELLIKE: u32 = 1 << 20;

/// Compile-time `FxHash` matching `lexicon::fx` bit-for-bit (`0x517cc1b727220a95`).
pub(crate) const fn fx_const(s: &str) -> u64 {
    const K: u64 = 0x51_7c_c1_b7_27_22_0a_95;
    let bytes = s.as_bytes();
    let mut h = 0u64;
    let mut i = 0usize;
    while i + 8 <= bytes.len() {
        let word = u64::from_le_bytes([
            bytes[i],
            bytes[i + 1],
            bytes[i + 2],
            bytes[i + 3],
            bytes[i + 4],
            bytes[i + 5],
            bytes[i + 6],
            bytes[i + 7],
        ]);
        h = (h.rotate_left(5) ^ word).wrapping_mul(K);
        i += 8;
    }
    while i < bytes.len() {
        h = (h.rotate_left(5) ^ (bytes[i] as u64)).wrapping_mul(K);
        i += 1;
    }
    h
}

/// Total number of [`MorphemeId`] variants (`0..=81`).
pub(crate) const MORPHEME_ID_COUNT: usize = 82;

const MORPHEME_ALL: [MorphemeId; MORPHEME_ID_COUNT] = [
    MorphemeId::Zero,
    MorphemeId::A1sg,
    MorphemeId::A2sg,
    MorphemeId::A3sg,
    MorphemeId::A1pl,
    MorphemeId::A2pl,
    MorphemeId::A3pl,
    MorphemeId::Pnon,
    MorphemeId::P1sg,
    MorphemeId::P2sg,
    MorphemeId::P3sg,
    MorphemeId::P1pl,
    MorphemeId::P2pl,
    MorphemeId::P3pl,
    MorphemeId::Nom,
    MorphemeId::Dat,
    MorphemeId::Acc,
    MorphemeId::Abl,
    MorphemeId::Loc,
    MorphemeId::Ins,
    MorphemeId::Gen,
    MorphemeId::Equ,
    MorphemeId::Rel,
    MorphemeId::Pres,
    MorphemeId::Past,
    MorphemeId::Narr,
    MorphemeId::Cond,
    MorphemeId::Cop,
    MorphemeId::While,
    MorphemeId::Prog1,
    MorphemeId::Prog2,
    MorphemeId::Aor,
    MorphemeId::Fut,
    MorphemeId::Opt,
    MorphemeId::Desr,
    MorphemeId::Neces,
    MorphemeId::Neg,
    MorphemeId::Caus,
    MorphemeId::Pass,
    MorphemeId::Able,
    MorphemeId::Unable,
    MorphemeId::Inf1,
    MorphemeId::Inf2,
    MorphemeId::Inf3,
    MorphemeId::ActOf,
    MorphemeId::PastPart,
    MorphemeId::FutPart,
    MorphemeId::NarrPart,
    MorphemeId::AorPart,
    MorphemeId::PresPart,
    MorphemeId::FeelLike,
    MorphemeId::NotState,
    MorphemeId::When,
    MorphemeId::SinceDoingSo,
    MorphemeId::ByDoingSo,
    MorphemeId::Adamantly,
    MorphemeId::AfterDoingSo,
    MorphemeId::WithoutBeingAbleToHaveDoneSo,
    MorphemeId::AsLongAs,
    MorphemeId::WithoutHavingDoneSo,
    MorphemeId::EverSince,
    MorphemeId::Repeat,
    MorphemeId::Almost,
    MorphemeId::Hastily,
    MorphemeId::Stay,
    MorphemeId::Start,
    MorphemeId::Dim,
    MorphemeId::Ness,
    MorphemeId::Agt,
    MorphemeId::With,
    MorphemeId::Without,
    MorphemeId::JustLike,
    MorphemeId::Related,
    MorphemeId::Become,
    MorphemeId::Acquire,
    MorphemeId::Ly,
    MorphemeId::AsIf,
    MorphemeId::Ord,
    MorphemeId::Dist,
    MorphemeId::FitFor,
    MorphemeId::Reflex,
    MorphemeId::Recip,
];

/// Precomputed `fx(id.as_str())` hashes for all 82 [`MorphemeId`] variants (zero runtime hashing).
const MORPHEME_FX: [u64; MORPHEME_ID_COUNT] = {
    let mut table = [0u64; MORPHEME_ID_COUNT];
    let mut i = 0usize;
    while i < MORPHEME_ID_COUNT {
        assert!(MORPHEME_ALL[i] as usize == i, "MORPHEME_ALL order mismatch");
        table[i] = fx_const(MORPHEME_ALL[i].as_str());
        i += 1;
    }
    table
};

impl MorphemeId {
    /// Precomputed `fx(self.as_str())` hash (bit-identical to `lexicon::fx`, O(1) table load).
    #[inline(always)]
    pub(crate) const fn fx_hash(self) -> u64 {
        MORPHEME_FX[self as usize]
    }

    /// Canonical Zemberek morpheme label (`""` for [`MorphemeId::Zero`]).
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Zero => "",
            Self::A1sg => "A1sg",
            Self::A2sg => "A2sg",
            Self::A3sg => "A3sg",
            Self::A1pl => "A1pl",
            Self::A2pl => "A2pl",
            Self::A3pl => "A3pl",
            Self::Pnon => "Pnon",
            Self::P1sg => "P1sg",
            Self::P2sg => "P2sg",
            Self::P3sg => "P3sg",
            Self::P1pl => "P1pl",
            Self::P2pl => "P2pl",
            Self::P3pl => "P3pl",
            Self::Nom => "Nom",
            Self::Dat => "Dat",
            Self::Acc => "Acc",
            Self::Abl => "Abl",
            Self::Loc => "Loc",
            Self::Ins => "Ins",
            Self::Gen => "Gen",
            Self::Equ => "Equ",
            Self::Rel => "Rel",
            Self::Pres => "Pres",
            Self::Past => "Past",
            Self::Narr => "Narr",
            Self::Cond => "Cond",
            Self::Cop => "Cop",
            Self::While => "While",
            Self::Prog1 => "Prog1",
            Self::Prog2 => "Prog2",
            Self::Aor => "Aor",
            Self::Fut => "Fut",
            Self::Opt => "Opt",
            Self::Desr => "Desr",
            Self::Neces => "Neces",
            Self::Neg => "Neg",
            Self::Caus => "Caus",
            Self::Pass => "Pass",
            Self::Able => "Able",
            Self::Unable => "Unable",
            Self::Inf1 => "Inf1",
            Self::Inf2 => "Inf2",
            Self::Inf3 => "Inf3",
            Self::ActOf => "ActOf",
            Self::PastPart => "PastPart",
            Self::FutPart => "FutPart",
            Self::NarrPart => "NarrPart",
            Self::AorPart => "AorPart",
            Self::PresPart => "PresPart",
            Self::FeelLike => "FeelLike",
            Self::NotState => "NotState",
            Self::When => "When",
            Self::SinceDoingSo => "SinceDoingSo",
            Self::ByDoingSo => "ByDoingSo",
            Self::Adamantly => "Adamantly",
            Self::AfterDoingSo => "AfterDoingSo",
            Self::WithoutBeingAbleToHaveDoneSo => "WithoutBeingAbleToHaveDoneSo",
            Self::AsLongAs => "AsLongAs",
            Self::WithoutHavingDoneSo => "WithoutHavingDoneSo",
            Self::EverSince => "EverSince",
            Self::Repeat => "Repeat",
            Self::Almost => "Almost",
            Self::Hastily => "Hastily",
            Self::Stay => "Stay",
            Self::Start => "Start",
            Self::Dim => "Dim",
            Self::Ness => "Ness",
            Self::Agt => "Agt",
            Self::With => "With",
            Self::Without => "Without",
            Self::JustLike => "JustLike",
            Self::Related => "Related",
            Self::Become => "Become",
            Self::Acquire => "Acquire",
            Self::Ly => "Ly",
            Self::AsIf => "AsIf",
            Self::Ord => "Ord",
            Self::Dist => "Dist",
            Self::FitFor => "FitFor",
            Self::Reflex => "Reflex",
            Self::Recip => "Recip",
        }
    }

    /// Parses a canonical Zemberek morpheme tag (exact match).
    #[inline]
    pub fn parse(name: &str) -> Option<Self> {
        Self::from_name(name)
    }

    /// Parses a canonical Zemberek morpheme tag (exact match).
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "" | "Zero" => Self::Zero,
            "A1sg" => Self::A1sg,
            "A2sg" => Self::A2sg,
            "A3sg" => Self::A3sg,
            "A1pl" => Self::A1pl,
            "A2pl" => Self::A2pl,
            "A3pl" => Self::A3pl,
            "Pnon" => Self::Pnon,
            "P1sg" => Self::P1sg,
            "P2sg" => Self::P2sg,
            "P3sg" => Self::P3sg,
            "P1pl" => Self::P1pl,
            "P2pl" => Self::P2pl,
            "P3pl" => Self::P3pl,
            "Nom" => Self::Nom,
            "Dat" => Self::Dat,
            "Acc" => Self::Acc,
            "Abl" => Self::Abl,
            "Loc" => Self::Loc,
            "Ins" => Self::Ins,
            "Gen" => Self::Gen,
            "Equ" => Self::Equ,
            "Rel" => Self::Rel,
            "Pres" => Self::Pres,
            "Past" => Self::Past,
            "Narr" => Self::Narr,
            "Cond" => Self::Cond,
            "Cop" => Self::Cop,
            "While" => Self::While,
            "Prog1" => Self::Prog1,
            "Prog2" => Self::Prog2,
            "Aor" => Self::Aor,
            "Fut" => Self::Fut,
            "Opt" => Self::Opt,
            "Desr" => Self::Desr,
            "Neces" => Self::Neces,
            "Neg" => Self::Neg,
            "Caus" => Self::Caus,
            "Pass" => Self::Pass,
            "Able" => Self::Able,
            "Unable" => Self::Unable,
            "Inf1" => Self::Inf1,
            "Inf2" => Self::Inf2,
            "Inf3" => Self::Inf3,
            "ActOf" => Self::ActOf,
            "PastPart" => Self::PastPart,
            "FutPart" => Self::FutPart,
            "NarrPart" => Self::NarrPart,
            "AorPart" => Self::AorPart,
            "PresPart" => Self::PresPart,
            "FeelLike" => Self::FeelLike,
            "NotState" => Self::NotState,
            "When" => Self::When,
            "SinceDoingSo" => Self::SinceDoingSo,
            "ByDoingSo" => Self::ByDoingSo,
            "Adamantly" => Self::Adamantly,
            "AfterDoingSo" => Self::AfterDoingSo,
            "WithoutBeingAbleToHaveDoneSo" => Self::WithoutBeingAbleToHaveDoneSo,
            "AsLongAs" => Self::AsLongAs,
            "WithoutHavingDoneSo" => Self::WithoutHavingDoneSo,
            "EverSince" => Self::EverSince,
            "Repeat" => Self::Repeat,
            "Almost" => Self::Almost,
            "Hastily" => Self::Hastily,
            "Stay" => Self::Stay,
            "Start" => Self::Start,
            "Dim" => Self::Dim,
            "Ness" => Self::Ness,
            "Agt" => Self::Agt,
            "With" => Self::With,
            "Without" => Self::Without,
            "JustLike" => Self::JustLike,
            "Related" => Self::Related,
            "Become" => Self::Become,
            "Acquire" => Self::Acquire,
            "Ly" => Self::Ly,
            "AsIf" => Self::AsIf,
            "Ord" => Self::Ord,
            "Dist" => Self::Dist,
            "FitFor" => Self::FitFor,
            "Reflex" => Self::Reflex,
            "Recip" => Self::Recip,
            _ => return None,
        })
    }

    /// History containment bit (`I_*`) for this morpheme (0 if not tracked).
    #[inline(always)]
    pub const fn bit(self) -> u32 {
        match self {
            Self::Agt => I_AGT,
            Self::Ness => I_NESS,
            Self::With => I_WITH,
            Self::Without => I_WITHOUT,
            Self::JustLike => I_JUSTLIKE,
            Self::Related => I_RELATED,
            Self::AsIf => I_ASIF,
            Self::Ly => I_LY,
            Self::Dim => I_DIM,
            Self::Inf1 => I_INF1,
            Self::Inf2 => I_INF2,
            Self::Inf3 => I_INF3,
            Self::PastPart => I_PASTPART,
            Self::FutPart => I_FUTPART,
            Self::PresPart => I_PRESPART,
            Self::NarrPart => I_NARRPART,
            Self::Able => I_ABLE,
            Self::AorPart => I_AORPART,
            Self::FeelLike => I_FEELLIKE,
            _ => 0,
        }
    }

    /// Returns `true` iff this morpheme starts a new derivational group (excluding zero derivation).
    #[inline(always)]
    pub const fn is_derivational(self) -> bool {
        self.is_derivation()
    }

    /// Returns `true` iff this morpheme starts a new derivational group (excluding zero derivation).
    #[inline(always)]
    pub const fn is_derivation(self) -> bool {
        matches!(
            self,
            Self::Inf1
                | Self::Inf2
                | Self::Inf3
                | Self::ActOf
                | Self::PastPart
                | Self::FutPart
                | Self::NarrPart
                | Self::AorPart
                | Self::PresPart
                | Self::FeelLike
                | Self::NotState
                | Self::When
                | Self::SinceDoingSo
                | Self::ByDoingSo
                | Self::Adamantly
                | Self::AfterDoingSo
                | Self::WithoutBeingAbleToHaveDoneSo
                | Self::AsLongAs
                | Self::WithoutHavingDoneSo
                | Self::EverSince
                | Self::Repeat
                | Self::Almost
                | Self::Hastily
                | Self::Stay
                | Self::Start
                | Self::Rel
                | Self::Dim
                | Self::Ness
                | Self::Agt
                | Self::With
                | Self::Without
                | Self::JustLike
                | Self::Related
                | Self::Become
                | Self::Acquire
                | Self::Ly
                | Self::AsIf
                | Self::Caus
                | Self::Pass
                | Self::Able
                | Self::Unable
                | Self::While
        )
    }
}

impl fmt::Display for MorphemeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
