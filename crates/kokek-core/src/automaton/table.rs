//! Static Compressed Sparse Row (CSR) morphotactic automaton tables in `.rodata`.
//!
//! Layout (`docs/specs/core-engine.md` §3.1):
//! - `STATES: [StateMeta; 129]` (4 bytes/state = 516 bytes)
//! - `TRANSITIONS: [Edge; TOTAL_EDGES]` (8 bytes/edge, ~5.5 KB total, L1-cache resident)
//! - `PATTERNS: [&str; 222]` (deduplicated archiphoneme pattern strings)
//!
//! All offsets, derivation bits, and pattern IDs are verified and flattened at compile time.

use crate::phonology::{pattern_first_class, pattern_min_bytes};

use super::guards::GuardId;
use super::state::{Durum, EkId, MorphemeId, STATE_COUNT};

use Durum::Pnon;
use Durum::*;
use GuardId::*;
use MorphemeId::*;

/// `StateMeta::flags` bit 0: a word may legally end in this state.
pub(crate) const STATE_FLAG_TERMINAL: u8 = 1 << 0;
/// `StateMeta::flags` bit 1: nominal state eligible for zero transition to `NFiil`.
pub(crate) const STATE_FLAG_NOMINAL_COPULA_SRC: u8 = 1 << 1;
/// `StateMeta::flags` bit 2: pronoun state eligible for zero transition to `PFiil`.
pub(crate) const STATE_FLAG_PRONOUN_COPULA_SRC: u8 = 1 << 2;
/// `StateMeta::flags` bit 3: verb tense/aspect/mood state updating `History::f_zaman`.
pub(crate) const STATE_FLAG_VERB_TENSE: u8 = 1 << 3;

/// `Edge::flags` bit 0: transition starts a new derivational group (`turetme_mi`).
pub(crate) const EDGE_DERIVATION: u8 = 1 << 0;
/// `Edge::flags` bit 1: analysis requires remaining input (`!kalan.is_empty()`); generation requires
/// remaining morphemes (`!remaining.is_empty()`).
pub(crate) const EDGE_ANALYZE_REQUIRES_TAIL: u8 = 1 << 1;
/// `Edge::flags` bit 2: transition is `Caus` with pattern `"t"` (`LastDeriv = CausT`).
pub(crate) const EDGE_CAUS_T: u8 = 1 << 2;

/// Per-state CSR slice descriptor (4 bytes exact).
#[derive(Clone, Copy, Debug)]
pub(crate) struct StateMeta {
    pub(crate) start: u16,
    pub(crate) len: u8,
    pub(crate) flags: u8,
}

impl StateMeta {
    #[inline(always)]
    pub(crate) const fn is_terminal(self) -> bool {
        (self.flags & STATE_FLAG_TERMINAL) != 0
    }
}

/// Compact static morphotactic transition edge (8 bytes exact on both wasm32 and 64-bit native).
///
/// Packs precomputed first-emitted-character classes (`first_class[0]` after consonant,
/// `first_class[1]` after vowel) and minimum realized byte lengths (`min_len`: low nibble cons,
/// high nibble vowel) directly into the 8-byte edge.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Edge {
    pub(crate) pattern_id: u8,
    pub(crate) guard: GuardId,
    pub(crate) morpheme: EkId,
    pub(crate) next: Durum,
    pub(crate) flags: u8,
    pub(crate) first_class: [u8; 2],
    pub(crate) min_len: u8,
}

impl Edge {
    const DUMMY: Self = Self {
        pattern_id: 0,
        guard: Always,
        morpheme: Zero,
        next: Kok,
        flags: 0,
        first_class: [0, 0],
        min_len: 0,
    };

    #[inline(always)]
    pub(crate) const fn is_derivation(self) -> bool {
        (self.flags & EDGE_DERIVATION) != 0
    }

    #[inline(always)]
    pub(crate) const fn requires_tail(self) -> bool {
        (self.flags & EDGE_ANALYZE_REQUIRES_TAIL) != 0
    }

    #[inline(always)]
    pub(crate) const fn is_caus_t(self) -> bool {
        (self.flags & EDGE_CAUS_T) != 0
    }

    #[inline(always)]
    pub(crate) const fn min_bytes(self, after_vowel_idx: usize) -> usize {
        ((self.min_len >> (after_vowel_idx * 4)) & 0x0F) as usize
    }

    #[inline(always)]
    pub(crate) const fn pattern(self) -> &'static str {
        PATTERNS[self.pattern_id as usize]
    }
}

const _: () = assert!(std::mem::size_of::<StateMeta>() == 4);
const _: () = assert!(std::mem::size_of::<Edge>() == 8);

/// Pattern ID for the empty (zero-surface) pattern `""`.
pub(crate) const PAT_EMPTY: u8 = 0;

/// Deduplicated sorted archiphoneme pattern strings (`PATTERNS[0] == ""`).
pub(crate) const PATTERNS: [&str; 223] = [
    "", "+msI", "+nA", "+nI", "+nIl", "+nIn", "+nInlA", "+ncA", "+ndA", "+ndAn", "+nlA", "+nlI",
    "+nsIz", "+sI", "+yA", "+yAbil", "+yAcA!ğ", "+yAcA~k", "+yAdur", "+yAgel", "+yAgör", "+yAkal",
    "+yAkoy", "+yAlI", "+yAm", "+yAmA", "+yAmAdAn", "+yAn", "+yArAk", "+yAsI", "+yAsIyA", "+yAyaz",
    "+yDI", "+yI", "+yIcI", "+yIm", "+yIn", "+yInIz", "+yIncA", "+yIp", "+yIver", "+yIz", "+yIş",
    "+ydI", "+yken", "+ylA", "+ylI", "+ymIş", "+ysA", "+ysIz", "A", "Ar", "CA", "CAsInA", "CI",
    "CI!ğ", "CI~k", "DA", "DAn", "DI", "DI!ğ", "DIkçA", "DIr", "DI~k", "I", "Il", "Im", "ImIz",
    "ImsI", "In", "InIl", "InIz", "Ir", "Iyor", "Iz", "cA", "cAğIz", "dA", "dAn", "dI", "dI!ğ",
    "dIkçA", "dIr", "dI~k", "di", "di!ğ", "dikçe", "dir", "di~k", "du", "dur", "e", "im", "imle",
    "in", "inle", "iz", "k", "ken", "ki", "kü", "lA", "lAn", "lAr", "lArI", "lAş", "lI", "lI!ğ",
    "lIm", "lI~k", "lar", "ler", "m", "mA", "mAcA", "mAdAn", "mAk", "mAksIzIn", "mAktA", "mAlI",
    "mAzlI!ğ", "mAzlI~k", "mA~k", "mIş", "me", "meden", "mek", "meksizin", "mekte", "meli",
    "mezli!ğ", "mezli~k", "miz", "miş", "muş", "n", "nA", "nI", "nIn", "nIz", "ncA", "ndA", "ndAn",
    "nil", "niz", "nlAr", "r", "sA", "sAl", "sAnA", "sAnIzA", "sI", "sIn", "sInIz", "sInlAr",
    "sIz", "sa", "se", "sene", "senize", "sin", "siniz", "sinler", "sun", "sunuz", "t", "tA",
    "tAn", "tI", "tIr", "tir", "um", "uz", "yA", "yAbil", "yAcA!ğ", "yAcA~k", "yAgör", "yAlI",
    "yAn", "yArAk", "yAsI", "yIm", "yImIz", "yIn", "yInIz", "yIncA", "yIp", "yIver", "yIz", "yIş",
    "ydI", "ye", "yebil", "yece!ğ", "yece~k", "yedur", "yegel", "yegör", "yekoy", "yeli",
    "yemeden", "yen", "yerek", "yesi", "yeyaz", "yin", "yiniz", "yip", "yiver", "yiş", "yken",
    "ylA", "ymIş", "yor", "ysA", "yse", "yu", "yum", "yumuz", "yun", "yunuz", "z",
];

const fn const_str_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut i = 0;
    while i < ab.len() {
        if ab[i] != bb[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn pat(s: &str) -> u8 {
    let mut i = 0;
    while i < PATTERNS.len() {
        if const_str_eq(PATTERNS[i], s) {
            assert!(i <= u8::MAX as usize, "pattern_id exceeds u8");
            return i as u8;
        }
        i += 1;
    }
    panic!("pattern missing from PATTERNS table")
}

const PAT_T: u8 = pat("t");

const fn e(morpheme: EkId, pattern: &str, next: Durum) -> Edge {
    Edge {
        pattern_id: pat(pattern),
        guard: Always,
        morpheme,
        next,
        flags: 0,
        first_class: [0, 0],
        min_len: 0,
    }
}

const fn eg(morpheme: EkId, pattern: &str, next: Durum, guard: GuardId) -> Edge {
    Edge {
        pattern_id: pat(pattern),
        guard,
        morpheme,
        next,
        flags: 0,
        first_class: [0, 0],
        min_len: 0,
    }
}

const fn et(morpheme: EkId, pattern: &str, next: Durum, guard: GuardId) -> Edge {
    Edge {
        pattern_id: pat(pattern),
        guard,
        morpheme,
        next,
        flags: EDGE_ANALYZE_REQUIRES_TAIL,
        first_class: [0, 0],
        min_len: 0,
    }
}

const fn finalize_edge(src: Durum, mut edge: Edge) -> Edge {
    let deriv = edge.morpheme.is_derivation()
        || (matches!(edge.morpheme, Zero)
            && ((matches!(src, SKok | SayiKok) && matches!(edge.next, Kok))
                || matches!(edge.next, NFiil | PFiil)));
    if deriv {
        edge.flags |= EDGE_DERIVATION;
    }
    if matches!(edge.morpheme, Caus) && edge.pattern_id == PAT_T {
        edge.flags |= EDGE_CAUS_T;
    }
    let kalip = PATTERNS[edge.pattern_id as usize];
    let req_tail = (edge.flags & EDGE_ANALYZE_REQUIRES_TAIL) != 0;
    edge.first_class = [
        pattern_first_class(kalip, false, req_tail),
        pattern_first_class(kalip, true, req_tail),
    ];
    let min_cons = pattern_min_bytes(kalip, false);
    let min_vowel = pattern_min_bytes(kalip, true);
    edge.min_len = (min_vowel << 4) | (min_cons & 0x0F);
    edge
}

const fn state_flags(d: Durum) -> u8 {
    let mut f = 0u8;
    if d.is_terminal() {
        f |= STATE_FLAG_TERMINAL;
    }
    if matches!(
        d,
        Pnon | Iyelik | Iyelik3 | SKok | Inf1Pnon | ActOfPnon | Hal | HalLoc | HalGen
    ) {
        f |= STATE_FLAG_NOMINAL_COPULA_SRC;
    }
    if matches!(
        d,
        ZPnon
            | ZP1sg
            | ZP2sg
            | ZP3sg
            | ZP1pl
            | ZP2pl
            | ZP3pl
            | RelZamir
            | RelZamirCogul
            | ZHal
            | ZHalLoc
            | ZHalGen
    ) {
        f |= STATE_FLAG_PRONOUN_COPULA_SRC;
    }
    if matches!(
        d,
        FProg1
            | FProg2
            | FAor
            | FAorNeg
            | FAorNegBos
            | FPast
            | FNarr
            | FFut
            | FOpt
            | FDesr
            | FNeces
            | FCond
            | FPastAfter
            | FNarrAfter
            | FImp
            | FImpYe
            | FImpYi
    ) {
        f |= STATE_FLAG_VERB_TENSE;
    }
    f
}

// ---- Reusable shared edge sub-tables (flattened at compile time into `TRANSITIONS`) ----

const COPULA_NOM_ALWAYS: &[Edge] = &[et(Zero, "", NFiil, NotFiilde)];
const COPULA_NOM_CASE: &[Edge] = &[et(Zero, "", NFiil, NotFiildeAndNotAccEqu)];
const COPULA_PRON_ALWAYS: &[Edge] = &[et(Zero, "", PFiil, NotFiilde)];
const COPULA_PRON_CASE: &[Edge] = &[et(Zero, "", PFiil, NotFiildeAndNotAccEqu)];

const HALLER_REL_EDGES: &[Edge] = &[
    e(Dat, "+nA", ZHal),
    e(Acc, "+nI", ZHal),
    e(Abl, "+ndAn", ZHal),
    e(Loc, "+ndA", ZHalLoc),
    e(Ins, "+ylA", ZHal),
    e(Gen, "+nIn", ZHalGen),
];

const ISIM_TURETME_PNON: &[Edge] = &[
    eg(Dim, "CI~k", Kok, BosNotKisaltma),
    eg(Dim, "CI!ğ", Kok, BosNotKisaltma),
    eg(Dim, "cAğIz", Kok, BosNotKisaltma),
    eg(Ness, "lI~k", Kok, NomNessPnon),
    eg(Ness, "lI!ğ", Kok, NomNessPnon),
    eg(Agt, "CI", Kok, NomAgt),
    eg(With, "lI", SKok, NomWith),
    eg(Without, "sIz", SKok, NomWithout),
    eg(JustLike, "+msI", SKok, NomJustLike),
    eg(JustLike, "ImsI", SKok, NomJustLikeImsi),
    eg(Related, "sAl", SKok, NomRelated),
    eg(Become, "lAş", FKok, NomBecomeAcquire),
    eg(Acquire, "lAn", FKok, NomBecomeAcquire),
];

const ISIM_TURETME_IYELIK3: &[Edge] = &[
    eg(Dim, "CI~k", Kok, BosNotKisaltma),
    eg(Dim, "CI!ğ", Kok, BosNotKisaltma),
    eg(Dim, "cAğIz", Kok, BosNotKisaltma),
    eg(Ness, "lI~k", Kok, NomNessIyelik3),
    eg(Ness, "lI!ğ", Kok, NomNessIyelik3),
    eg(Agt, "CI", Kok, NomAgt),
    eg(With, "lI", SKok, NomWith),
    eg(Without, "sIz", SKok, NomWithout),
    eg(JustLike, "+msI", SKok, NomJustLike),
    eg(JustLike, "ImsI", SKok, NomJustLikeImsi),
    eg(Related, "sAl", SKok, NomRelated),
    eg(Become, "lAş", FKok, NomBecomeAcquire),
    eg(Acquire, "lAn", FKok, NomBecomeAcquire),
];

const ISIM_TURETME_BILESIK: &[Edge] = &[
    e(Become, "lAş", FKok),
    e(Acquire, "lAn", FKok),
    eg(With, "lI", SKok, BilesikNotWithWithout),
    eg(Without, "sIz", SKok, BilesikNotWithWithout),
    eg(Ness, "lI~k", Kok, BilesikNotNess),
    eg(Ness, "lI!ğ", Kok, BilesikNotNess),
    eg(Agt, "CI", Kok, BilesikNotAgt),
    eg(JustLike, "+msI", SKok, BilesikNotJustLike),
    eg(Dim, "CI~k", Kok, BilesikBosNotDim),
    eg(Dim, "CI!ğ", Kok, BilesikBosNotDim),
    eg(Dim, "cAğIz", Kok, BilesikBos),
];

const PRONOUN_WITH_WITHOUT: &[Edge] = &[
    eg(With, "+nlI", SKok, PmWithNli),
    eg(With, "lI", SKok, PmNere),
    eg(With, "+ylI", SKok, PmNe),
    eg(Without, "+ysIz", SKok, PmNe),
    eg(Without, "+nsIz", SKok, PmWithoutNsiz),
];

const PRONOUN_POSS_DAT_ACC: &[Edge] = &[
    eg(Dat, "+yA", ZHal, PmPronY),
    eg(Acc, "+yI", ZHal, PmPronY),
    eg(Dat, "+nA", ZHal, PmPronNotY),
    eg(Acc, "+nI", ZHal, PmPronNotY),
];

const VERB_COMMON_HEAD: &[Edge] = &[
    e(Zero, "", FImp),
    eg(Caus, "t", FKok, VerbCausT),
    eg(Caus, "DIr", FKok, VerbCausDir),
    eg(Prog1, "Iyor", FProg1, NotSonUnlu),
    e(Prog2, "mAktA", FProg2),
    eg(Aor, "Ir", FAor, AoristIOrNotBos),
    eg(Aor, "Ar", FAor, AoristAAndBos),
    eg(Neg, "mA", FNeg, SonEkNotAble),
    eg(Unable, "+yAmA", FNeg, SonEkNotAble),
    e(Neg, "m", FNegProg),
    eg(Able, "+yAbil", FKok, SonTuretmeNotAble),
    e(Unable, "+yAm", FUnableProg),
];

const VERB_PASS: &[Edge] = &[
    eg(Pass, "In", FKok, VerbPassIn),
    eg(Pass, "InIl", FKok, VerbPassIn),
    eg(Pass, "+nIl", FKok, VerbPassNil),
];

const VERB_COMMON_TAIL: &[Edge] = &[
    e(Past, "DI", FPast),
    e(Narr, "mIş", FNarr),
    e(Fut, "+yAcA~k", FFut),
    e(Fut, "+yAcA!ğ", FFut),
    e(Opt, "+yA", FOpt),
    e(Desr, "sA", FDesr),
    e(Neces, "mAlI", FNeces),
    e(Inf1, "mA~k", Inf1Pnon),
    e(Inf2, "mA", Kok),
    e(Inf3, "+yIş", Kok),
    e(Agt, "+yIcI", Kok),
    e(Agt, "+yIcI", SFiil),
    e(ActOf, "mAcA", ActOfKok),
    e(PastPart, "DI~k", Kok),
    e(PastPart, "DI~k", SFiilS),
    e(PastPart, "DI!ğ", Kok),
    e(PastPart, "DI!ğ", SFiilS),
    e(FutPart, "+yAcA~k", FutPartAra),
    e(FutPart, "+yAcA!ğ", FutPartAra),
    e(NarrPart, "mIş", SKok),
    eg(AorPart, "Ir", SFiil, AoristIOrNotBos),
    eg(AorPart, "Ar", SFiil, AoristAAndBos),
    e(PresPart, "+yAn", PresPartAra),
    e(FeelLike, "+yAsI", FeelLikeAra),
    e(NotState, "mAzlI~k", Kok),
    e(NotState, "mAzlI!ğ", Kok),
    eg(EverSince, "+yAgel", FKok, CokluNotCompoundVerb),
    eg(Repeat, "+yAdur", FKok, CokluNotCompoundVerb),
    eg(Repeat, "+yAgör", FKok, CokluNotCompoundVerb),
    eg(Almost, "+yAyaz", FKok, CokluNotCompoundVerb),
    eg(Hastily, "+yIver", FKok, CokluNotCompoundVerb),
    eg(Stay, "+yAkal", FKok, CokluNotCompoundVerb),
    eg(Start, "+yAkoy", FKok, CokluNotCompoundVerb),
    e(When, "+yIncA", ZarfIsim),
    e(SinceDoingSo, "+yAlI", NZarf),
    e(ByDoingSo, "+yArAk", NZarf),
    e(Adamantly, "+yAsIyA", NZarf),
    e(AfterDoingSo, "+yIp", NZarf),
    e(WithoutBeingAbleToHaveDoneSo, "+yAmAdAn", NZarf),
    e(AsLongAs, "DIkçA", NZarf),
    e(WithoutHavingDoneSo, "mAdAn", NZarf),
    e(WithoutHavingDoneSo, "mAksIzIn", NZarf),
];

const KISILER_PROG1: &[Edge] = &[
    e(A1sg, "um", FA1sg),
    e(A2sg, "sun", FA2sg),
    e(Zero, "", FA3sg),
    e(A1pl, "uz", FA1pl),
    e(A2pl, "sunuz", FA2pl),
    e(A3pl, "lar", FA3pl),
];

const KISILER_YIM: &[Edge] = &[
    e(A1sg, "yIm", FA1sg),
    e(A2sg, "sIn", FA2sg),
    e(Zero, "", FA3sg),
    e(A1pl, "yIz", FA1pl),
    e(A2pl, "sInIz", FA2pl),
    e(A3pl, "lAr", FA3pl),
];

const KISILER_IM: &[Edge] = &[
    e(A1sg, "Im", FA1sg),
    e(A2sg, "sIn", FA2sg),
    e(Zero, "", FA3sg),
    e(A1pl, "Iz", FA1pl),
    e(A2pl, "sInIz", FA2pl),
    e(A3pl, "lAr", FA3pl),
];

const KISILER_M: &[Edge] = &[
    e(A1sg, "m", FA1sg),
    e(A2sg, "n", FA2sg),
    e(Zero, "", FA3sg),
    e(A1pl, "k", FA1pl),
    e(A2pl, "nIz", FA2pl),
    e(A3pl, "lAr", FA3pl),
];

const KISILER_OPT: &[Edge] = &[
    e(A1sg, "yIm", FA1sg),
    e(A2sg, "sIn", FA2sg),
    e(Zero, "", FA3sg),
    e(A1pl, "lIm", FA1pl),
    e(A2pl, "sInIz", FA2pl),
    e(A3pl, "lAr", FA3pl),
];

const FA_PERSON_12: &[Edge] = &[
    eg(Cop, "dIr", FCop, KopulaZaman),
    eg(Cond, "sA", FSon, PastZamanAndNotKosul),
];

const NFIIL_EDGES: &[Edge] = &[
    e(Zero, "", NSimdiki),
    eg(Past, "+ydI", NGecmis, ZamirFiil),
    eg(Past, "+yDI", NGecmis, NotZamirFiil),
    e(Narr, "+ymIş", NRivayet),
    e(Cond, "+ysA", NSart),
    e(While, "+yken", NZarf),
];

const IMEK_PAST_KISI: &[Edge] = &[
    e(A1sg, "m", IKisi),
    e(A2sg, "n", IKisi),
    e(Zero, "", IA3sg),
    e(A1pl, "k", IKisi),
    e(A2pl, "niz", IKisi),
    e(A3pl, "ler", IKisi),
];

// ---- Exhaustive 129-state specification in exact `Durum` discriminant order (`0..=128`) ----

const STATE_SPEC: [(Durum, &[&[Edge]]); STATE_COUNT] = [
    // 0: Kok
    (
        Kok,
        &[&[
            eg(Zero, "", SuTekil, KokSuBos),
            eg(A3pl, "lar", Cogul, KokSuBos),
            eg(Zero, "", Tekil, KokNotSuNotOrtuk),
            eg(A3pl, "lAr", Cogul, KokNotSuNotOrtukNotBilesik),
            eg(Zero, "", Cogul, KokNotSuOrtuk),
        ]],
    ),
    // 1: Tekil
    (
        Tekil,
        &[&[
            eg(Zero, "", Pnon, NotFamilyMember),
            eg(P1sg, "Im", Iyelik, NotKisaltmaAndNotFamilyMember),
            eg(
                P2sg,
                "In",
                Iyelik,
                NotKisaltmaAndNotJustLikePrevAndNotFamilyMember,
            ),
            eg(P3sg, "+sI", Iyelik3, NotFamilyMember),
            eg(P1pl, "ImIz", Iyelik, NotKisaltmaAndNotFamilyMember),
            eg(
                P2pl,
                "InIz",
                Iyelik,
                NotKisaltmaAndNotJustLikePrevAndNotFamilyMember,
            ),
            eg(P3pl, "lArI", Iyelik3, NotFamilyMember),
            eg(Zero, "", Iyelik3, IsBilesik),
        ]],
    ),
    // 2: Cogul
    (
        Cogul,
        &[&[
            eg(Zero, "", Pnon, NotFamilyMember),
            eg(P1sg, "Im", Iyelik, NotKisaltmaAndNotFamilyMember),
            eg(P2sg, "In", Iyelik, NotKisaltmaAndNotFamilyMember),
            eg(P1sg, "", Iyelik, ImplicitP1sg),
            eg(P2sg, "", Iyelik, ImplicitP2sg),
            eg(P3sg, "I", Iyelik3, NotFamilyMember),
            eg(P1pl, "ImIz", Iyelik, NotKisaltmaAndNotFamilyMember),
            eg(P2pl, "InIz", Iyelik, NotKisaltmaAndNotFamilyMember),
            eg(P3pl, "I", Iyelik3, NotFamilyMember),
        ]],
    ),
    // 3: Pnon
    (
        Pnon,
        &[
            ISIM_TURETME_PNON,
            &[
                eg(Dat, "", Hal, ImplicitDative),
                eg(Dat, "+nA", Hal, IsBilesik),
                eg(Abl, "+ndAn", Hal, IsBilesik),
                eg(Loc, "+ndA", HalLoc, BilesikAndNotSonRel),
                eg(Loc, "+ndA", Hal, BilesikAndSonRel),
                eg(Acc, "+nI", Hal, IsBilesik),
                eg(Equ, "+ncA", Hal, BilesikAndEquNonPoss),
                eg(Dat, "+yA", Hal, NotBilesik),
                eg(Abl, "DAn", Hal, NotBilesik),
                eg(Loc, "DA", HalLoc, NotBilesikAndNotSonRel),
                eg(Loc, "DA", Hal, NotBilesikAndSonRel),
                eg(Acc, "+yI", Hal, NotBilesik),
                eg(Equ, "CA", Hal, NotBilesikAndEquNonPoss),
                eg(Gen, "yIn", HalGen, IsSuTekil),
                eg(Gen, "+nIn", HalGen, NotSuTekil),
                e(Ins, "+ylA", Hal),
                eg(Rel, "kü", SKok, TimeBosDun),
                eg(Rel, "ki", SKok, TimeBosNotDun),
                eg(Rel, "ki", SKok, RelSpaceNoun),
            ],
            COPULA_NOM_ALWAYS,
        ],
    ),
    // 4: Iyelik
    (
        Iyelik,
        &[
            ISIM_TURETME_PNON,
            &[
                e(Dat, "A", Hal),
                e(Loc, "dA", HalLoc),
                e(Abl, "dAn", Hal),
                e(Ins, "lA", Hal),
                e(Gen, "In", HalGen),
                eg(Equ, "cA", Hal, EquPoss),
                e(Acc, "I", Hal),
            ],
            COPULA_NOM_ALWAYS,
        ],
    ),
    // 5: Iyelik3
    (
        Iyelik3,
        &[
            ISIM_TURETME_IYELIK3,
            &[
                e(Dat, "nA", Hal),
                e(Loc, "ndA", HalLoc),
                e(Abl, "ndAn", Hal),
                e(Ins, "ylA", Hal),
                e(Gen, "nIn", HalGen),
                eg(Equ, "ncA", Hal, EquPoss3),
                e(Acc, "nI", Hal),
            ],
            COPULA_NOM_ALWAYS,
        ],
    ),
    // 6: Hal
    (Hal, &[COPULA_NOM_CASE]),
    // 7: HalLoc
    (HalLoc, &[&[e(Rel, "ki", SKok)], COPULA_NOM_CASE]),
    // 8: HalGen
    (HalGen, &[&[e(Rel, "ki", RelZamir)], COPULA_NOM_CASE]),
    // 9: SKok
    (
        SKok,
        &[
            &[
                et(Zero, "", Kok, Always),
                e(Ly, "CA", NZarf),
                eg(AsIf, "CA", SKok, SkokNotYasak),
                eg(Agt, "CI", Kok, SkokNotYasak),
                eg(JustLike, "+msI", SKok, GrupBosNotJustLike),
                eg(JustLike, "ImsI", SKok, GrupBosNotJustLikeNotSonUnlu),
                eg(Become, "lAş", FKok, GrupBos),
                eg(Acquire, "lAn", FKok, GrupBos),
                e(Ness, "lI~k", Kok),
                e(Ness, "lI!ğ", Kok),
            ],
            COPULA_NOM_ALWAYS,
        ],
    ),
    // 10: PnonBilesik
    (PnonBilesik, &[ISIM_TURETME_BILESIK]),
    // 11: RelZamir
    (
        RelZamir,
        &[
            &[e(A3pl, "lAr", RelZamirCogul)],
            HALLER_REL_EDGES,
            COPULA_PRON_ALWAYS,
        ],
    ),
    // 12: RelZamirCogul
    (RelZamirCogul, &[HALLER_REL_EDGES, COPULA_PRON_ALWAYS]),
    // 13: BilesikKok
    (
        BilesikKok,
        &[&[
            e(Zero, "", PnonBilesik),
            e(A3pl, "lAr", BilesikCogul),
            e(A3pl, "lArI", Hal),
            e(P3pl, "lArI", Iyelik3),
        ]],
    ),
    // 14: BilesikCogul
    (
        BilesikCogul,
        &[&[
            e(P3sg, "I", Iyelik3),
            e(P2sg, "In", Iyelik),
            e(P1sg, "Im", Iyelik),
            e(P1pl, "ImIz", Iyelik),
            e(P2pl, "InIz", Iyelik),
            e(P3pl, "I", Iyelik3),
        ]],
    ),
    // 15: ZKisi
    (
        ZKisi,
        &[&[
            eg(Zero, "", ZPnon, PmZKisiPnon),
            eg(A3pl, "nlAr", ZPnon, PmZKisiO),
            eg(A3pl, "lAr", ZPnon, PmZKisiLar),
        ]],
    ),
    // 16: ZKisiDegisik
    (ZKisiDegisik, &[&[e(Dat, "A", ZHal)]]),
    // 17: ZIsaret
    (ZIsaret, &[&[e(Zero, "", ZPnon), e(A3pl, "nlAr", ZPnon)]]),
    // 18: ZMiktar
    (
        ZMiktar,
        &[&[
            eg(Zero, "", ZMiktar3Tekil, PmZMiktarNotBlock3Sg),
            eg(A3pl, "lAr", ZMiktar3Cogul, PmZMiktarNotBlock3Pl),
            eg(A1pl, "lAr", ZMiktar1Cogul, PmBazi),
            eg(A2pl, "lAr", ZMiktar2Cogul, PmBazi),
            eg(Zero, "", ZMiktar3Cogul, PmZMiktar3PlEmpty),
            eg(Zero, "", ZMiktar1Cogul, PmZMiktar12Pl),
            eg(Zero, "", ZMiktar2Cogul, PmZMiktar12Pl),
            eg(Zero, "", Tekil, PmKimse),
            eg(A3pl, "lAr", Cogul, PmKimse),
        ]],
    ),
    // 19: ZMiktarDegisik
    (ZMiktarDegisik, &[&[e(P3pl, "lArI", ZP3pl)]]),
    // 20: ZMiktar3Tekil
    (
        ZMiktar3Tekil,
        &[&[
            eg(Zero, "", ZP3sg, PmZMiktar3SgEmpty),
            eg(P3sg, "sI", ZP3sg, PmZMiktar3SgSi),
        ]],
    ),
    // 21: ZMiktar3Cogul
    (
        ZMiktar3Cogul,
        &[&[
            eg(P3pl, "I", ZP3pl, PmZMiktar3PlI),
            eg(Zero, "", ZP3pl, PmZMiktar3PlP3pl),
            eg(Zero, "", ZPnon, PmZMiktar3PlPnon),
        ]],
    ),
    // 22: ZMiktar1Cogul
    (ZMiktar1Cogul, &[&[e(P1pl, "ImIz", ZP1pl)]]),
    // 23: ZMiktar2Cogul
    (ZMiktar2Cogul, &[&[e(P2pl, "InIz", ZP2pl)]]),
    // 24: ZSoru
    (
        ZSoru,
        &[&[e(Zero, "", ZSoru3Tekil), e(A3pl, "lAr", ZSoru3Cogul)]],
    ),
    // 25: ZSoru3Tekil
    (
        ZSoru3Tekil,
        &[&[
            e(Zero, "", ZPnon),
            e(P3sg, "+sI", ZP3sg),
            eg(P1sg, "yIm", ZP1sg, PmNe),
            eg(P2sg, "yIn", ZP2sg, PmNe),
            eg(P1pl, "yImIz", ZP1pl, PmNe),
            eg(P2pl, "yInIz", ZP2pl, PmNe),
            eg(P1sg, "Im", ZP1sg, PmNotNe),
            eg(P2sg, "In", ZP2sg, PmNotNe),
            eg(P1pl, "ImIz", ZP1pl, PmNotNe),
            eg(P2pl, "InIz", ZP2pl, PmNotNe),
        ]],
    ),
    // 26: ZSoru3Cogul
    (
        ZSoru3Cogul,
        &[&[
            e(Zero, "", ZPnon),
            e(P3sg, "I", ZP3sg),
            e(P1sg, "Im", ZP1sg),
            e(P1pl, "ImIz", ZP1pl),
        ]],
    ),
    // 27: ZDonus
    (
        ZDonus,
        &[&[
            e(P1sg, "Im", ZP1sg),
            e(P2sg, "In", ZP2sg),
            e(P3sg, "+sI", ZP3sg),
            e(Zero, "", ZP3sg),
            e(P1pl, "ImIz", ZP1pl),
            e(P2pl, "InIz", ZP2pl),
            e(P3pl, "lArI", ZP3pl),
        ]],
    ),
    // 28: ZPnon
    (
        ZPnon,
        &[
            PRONOUN_WITH_WITHOUT,
            &[
                eg(Dat, "+nA", ZHal, PmPronAllowDatN),
                eg(Dat, "+yA", ZHal, PmPronY),
                eg(Acc, "+yI", ZHal, PmPronY),
                eg(Loc, "DA", ZHalLoc, PmPronY),
                eg(Abl, "DAn", ZHal, PmPronY),
                eg(Ins, "+ylA", ZHal, PmPronY),
                eg(Gen, "+yIn", ZHalGen, PmPronYAndNotBiz),
                eg(Acc, "+nI", ZHal, PmPronNotY),
                eg(Loc, "+ndA", ZHalLoc, PmPronNotY),
                eg(Abl, "+ndAn", ZHal, PmPronNotY),
                eg(Ins, "+nlA", ZHal, PmPronNotY),
                eg(Gen, "+nIn", ZHalGen, PmPronNotYAndAllowGen),
                eg(Ins, "+nInlA", ZHal, PmPronNotYAndNinla),
                e(Equ, "CA", ZHal),
                eg(Gen, "im", ZHalGen, PmBenBiz),
                eg(Ins, "imle", ZHal, PmBenBiz),
                eg(Gen, "in", ZHalGen, PmSen),
                eg(Ins, "inle", ZHal, PmSiz),
            ],
            COPULA_PRON_ALWAYS,
        ],
    ),
    // 29: ZP1sg
    (
        ZP1sg,
        &[
            PRONOUN_WITH_WITHOUT,
            PRONOUN_POSS_DAT_ACC,
            &[
                eg(Loc, "+ndA", ZHalLoc, PmKendi),
                eg(Abl, "+ndAn", ZHal, PmKendi),
                eg(Equ, "+ncA", ZHal, PmKendi),
                eg(Ins, "+nlA", ZHal, PmZP1sg),
                eg(Gen, "+nIn", ZHalGen, PmZP1sg),
            ],
            COPULA_PRON_ALWAYS,
        ],
    ),
    // 30: ZP2sg
    (
        ZP2sg,
        &[
            PRONOUN_WITH_WITHOUT,
            PRONOUN_POSS_DAT_ACC,
            &[
                eg(Loc, "+ndA", ZHalLoc, PmKendi),
                eg(Abl, "+ndAn", ZHal, PmKendi),
                eg(Equ, "+ncA", ZHal, PmKendi),
                eg(Ins, "+nlA", ZHal, PmZP2sg),
                eg(Gen, "+nIn", ZHalGen, PmZP2sg),
            ],
            COPULA_PRON_ALWAYS,
        ],
    ),
    // 31: ZP3sg
    (
        ZP3sg,
        &[
            PRONOUN_WITH_WITHOUT,
            PRONOUN_POSS_DAT_ACC,
            &[
                eg(Loc, "+ndA", ZHalLoc, PmZP3sg),
                eg(Abl, "+ndAn", ZHal, PmZP3sg),
                eg(Equ, "ncA", ZHal, PmZP3sg),
                eg(Ins, "+ylA", ZHal, PmZP3sg),
                eg(Gen, "+nIn", ZHalGen, PmZP3sg),
            ],
            COPULA_PRON_ALWAYS,
        ],
    ),
    // 32: ZP1pl
    (
        ZP1pl,
        &[
            PRONOUN_WITH_WITHOUT,
            PRONOUN_POSS_DAT_ACC,
            &[
                eg(Loc, "+ndA", ZHalLoc, PmZP12pl),
                eg(Abl, "+ndAn", ZHal, PmZP12pl),
                eg(Equ, "+ncA", ZHal, PmZP12pl),
                eg(Ins, "+nlA", ZHal, PmZP12pl),
                eg(Gen, "+nIn", ZHalGen, PmZP12pl),
            ],
            COPULA_PRON_ALWAYS,
        ],
    ),
    // 33: ZP2pl
    (
        ZP2pl,
        &[
            PRONOUN_WITH_WITHOUT,
            PRONOUN_POSS_DAT_ACC,
            &[
                eg(Loc, "+ndA", ZHalLoc, PmZP12pl),
                eg(Abl, "+ndAn", ZHal, PmZP12pl),
                eg(Equ, "+ncA", ZHal, PmZP12pl),
                eg(Ins, "+nlA", ZHal, PmZP12pl),
                eg(Gen, "+nIn", ZHalGen, PmZP12pl),
            ],
            COPULA_PRON_ALWAYS,
        ],
    ),
    // 34: ZP3pl
    (
        ZP3pl,
        &[
            PRONOUN_WITH_WITHOUT,
            PRONOUN_POSS_DAT_ACC,
            &[
                eg(Loc, "+ndA", ZHalLoc, PmZP3pl),
                eg(Abl, "+ndAn", ZHal, PmZP3pl),
                eg(Equ, "+ncA", ZHal, PmZP3pl),
                eg(Ins, "+ylA", ZHal, PmZP3pl),
                eg(Gen, "+nIn", ZHalGen, PmZP3plGen),
            ],
            COPULA_PRON_ALWAYS,
        ],
    ),
    // 35: ZHal
    (ZHal, &[COPULA_PRON_CASE]),
    // 36: ZHalLoc
    (ZHalLoc, &[&[e(Rel, "ki", SKok)], COPULA_PRON_CASE]),
    // 37: ZHalGen
    (
        ZHalGen,
        &[&[eg(Rel, "ki", SKok, PmZHalGen)], COPULA_PRON_CASE],
    ),
    // 38: NFiil
    (NFiil, &[NFIIL_EDGES]),
    // 39: PFiil
    (PFiil, &[NFIIL_EDGES]),
    // 40: NSimdiki
    (
        NSimdiki,
        &[&[
            eg(A1sg, "+yIm", NKisi, KisiA1sg),
            eg(A2sg, "sIn", NKisi, KisiA2sg),
            eg(A1pl, "+yIz", NKisi, KisiA1pl),
            eg(A2pl, "sInIz", NKisi, KisiA2plNonCond),
            e(Zero, "", NA3sgBos),
            eg(Zero, "", NA3sgSon, IsFiilTur),
            eg(A3pl, "lAr", NA3plPres, KisiA3plSimdiki),
            e(Cop, "DIr", NKopA3pl),
        ]],
    ),
    // 41: NGecmis
    (
        NGecmis,
        &[&[
            eg(A1sg, "m", NKisi, KisiA1sg),
            eg(A2sg, "n", NKisi, KisiA2sg),
            eg(A1pl, "k", NKisi, KisiA1pl),
            eg(A2pl, "InIz", NKisi, KisiA2plNonCond),
            eg(A3pl, "lAr", NKisi, KisiA3plGecmis),
            e(Zero, "", NA3sgSon),
        ]],
    ),
    // 42: NRivayet
    (
        NRivayet,
        &[&[
            eg(A1sg, "Im", NKisi, KisiA1sg),
            eg(A2sg, "sIn", NKisi, KisiA2sg),
            eg(A1pl, "Iz", NKisi, KisiA1pl),
            eg(A2pl, "sInIz", NKisi, KisiA2plNonCond),
            eg(A3pl, "lAr", NKisi, KisiA3plGecmis),
            e(Zero, "", NA3sgSon),
            e(Cond, "sA", NSart),
        ]],
    ),
    // 43: NSart
    (
        NSart,
        &[&[
            eg(A1sg, "m", NKisi, KisiA1sg),
            eg(A2sg, "n", NKisi, KisiA2sg),
            eg(A1pl, "k", NKisi, KisiA1pl),
            eg(A2pl, "nIz", NKisi, KisiA2plCond),
            e(Zero, "", NA3sgSon),
            e(A3pl, "lAr", NKisi),
        ]],
    ),
    // 44: NKisi
    (
        NKisi,
        &[&[
            eg(Cop, "dIr", NKop, NotKopulaYasak),
            eg(AsIf, "CAsInA", NZarf, RivayetAndNotZamirFiil),
        ]],
    ),
    // 45: NA3sgBos
    (NA3sgBos, &[&[eg(Cop, "DIr", NKop, NotKopulaYasak)]]),
    // 46: NA3sgSon
    (
        NA3sgSon,
        &[&[eg(AsIf, "CAsInA", NZarf, RivayetAndNotZamirFiil)]],
    ),
    // 47: NKop
    (NKop, &[]),
    // 48: NKopA3pl
    (NKopA3pl, &[&[eg(A3pl, "lAr", NKisi, KisiA3plGecmis)]]),
    // 49: NZarf
    (NZarf, &[]),
    // 50: FKok
    (FKok, &[VERB_COMMON_HEAD, VERB_PASS, VERB_COMMON_TAIL]),
    // 51: FKokPasssiz
    (FKokPasssiz, &[VERB_COMMON_HEAD, VERB_COMMON_TAIL]),
    // 52: FKokKavr
    (FKokKavr, &[&[e(Pass, "Il", FKok)]]),
    // 53: FKokIyor
    (FKokIyor, &[&[e(Prog1, "Iyor", FProg1)]]),
    // 54: FDeYe
    (
        FDeYe,
        &[&[
            e(Caus, "dir", FKok),
            e(Pass, "n", FKok),
            e(Pass, "nil", FKok),
            e(Past, "di", FPast),
            e(Narr, "miş", FNarr),
            e(Aor, "r", FAor),
            e(Neg, "me", FNeg),
            e(Neg, "m", FNegProg),
            e(Prog2, "mekte", FProg2),
            e(Desr, "se", FDesr),
            e(Neces, "meli", FNeces),
            e(PastPart, "di~k", Kok),
            e(PastPart, "di~k", SFiilS),
            e(PastPart, "di!ğ", Kok),
            e(PastPart, "di!ğ", SFiilS),
            e(NarrPart, "miş", SKok),
            e(Inf1, "mek", Inf1Pnon),
            e(Inf2, "me", Kok),
            eg(Inf3, "yiş", Kok, KokIsDe),
            eg(AfterDoingSo, "yip", NZarf, KokIsDe),
            e(AsLongAs, "dikçe", NZarf),
            e(WithoutHavingDoneSo, "meden", NZarf),
            e(WithoutHavingDoneSo, "meksizin", NZarf),
            e(NotState, "mezli~k", Kok),
            e(NotState, "mezli!ğ", Kok),
            eg(Zero, "", FImp, KokIsDe),
            eg(Zero, "", FImpYe, KokNotDe),
        ]],
    ),
    // 55: FDiYi
    (
        FDiYi,
        &[&[
            e(Fut, "yece~k", FFut),
            e(Fut, "yece!ğ", FFut),
            e(Prog1, "yor", FProg1),
            e(Able, "yebil", FKok),
            e(Able, "ye", FAbleNeg),
            e(Opt, "ye", FOpt),
            e(Neces, "meli", FNeces),
            e(FutPart, "yece~k", FutPartAra),
            e(FutPart, "yece!ğ", FutPartAra),
            e(PresPart, "yen", PresPartAra),
            eg(EverSince, "yegel", FKok, CokluNotCompoundVerb),
            eg(Repeat, "yedur", FKok, CokluNotCompoundVerb),
            eg(Repeat, "yegör", FKok, CokluNotCompoundVerb),
            eg(Almost, "yeyaz", FKok, CokluNotCompoundVerb),
            eg(Start, "yekoy", FKok, CokluNotCompoundVerb),
            eg(Hastily, "yiver", FKok, CokluNotCompoundVerb),
            e(SinceDoingSo, "yeli", NZarf),
            e(ByDoingSo, "yerek", NZarf),
            e(FeelLike, "yesi", FeelLikeAra),
            e(WithoutBeingAbleToHaveDoneSo, "yemeden", NZarf),
            eg(AfterDoingSo, "yip", NZarf, KokIsYe),
            eg(Inf3, "yiş", Kok, KokIsYe),
            e(AsLongAs, "dikçe", NZarf),
            e(WithoutHavingDoneSo, "meden", NZarf),
            e(WithoutHavingDoneSo, "meksizin", NZarf),
            e(NotState, "mezli~k", Kok),
            e(NotState, "mezli!ğ", Kok),
            eg(Zero, "", FImpYi, KokIsYe),
        ]],
    ),
    // 56: FImp
    (
        FImp,
        &[&[
            e(Zero, "", FA2sg),
            e(A2sg, "sAnA", FA2sg),
            e(A3sg, "sIn", FA3sg),
            e(A2pl, "+yIn", FA2pl),
            e(A2pl, "+yInIz", FA2pl),
            e(A2pl, "sAnIzA", FA2pl),
            e(A3pl, "sInlAr", FA3pl),
        ]],
    ),
    // 57: FImpYe
    (
        FImpYe,
        &[&[
            e(Zero, "", FA2sg),
            e(A2sg, "sene", FA2sg),
            e(A3sg, "sin", FA3sg),
            e(A2pl, "senize", FA2pl),
            e(A3pl, "sinler", FA3pl),
        ]],
    ),
    // 58: FImpYi
    (FImpYi, &[&[e(A2pl, "yin", FA2pl), e(A2pl, "yiniz", FA2pl)]]),
    // 59: FNeg
    (
        FNeg,
        &[&[
            e(Zero, "", FImp),
            e(Past, "dI", FPast),
            e(Fut, "yAcA~k", FFut),
            e(Fut, "yAcA!ğ", FFut),
            e(Narr, "mIş", FNarr),
            e(Prog2, "mAktA", FProg2),
            e(Opt, "yA", FOpt),
            e(Desr, "sA", FDesr),
            e(Neces, "mAlI", FNeces),
            e(Aor, "z", FAorNeg),
            e(Zero, "", FAorNegBos),
            e(Able, "yAbil", FKok),
            e(Inf1, "mAk", Inf1Pnon),
            e(Inf2, "mA", Kok),
            e(Inf3, "yIş", Kok),
            e(ActOf, "mAcA", ActOfKok),
            e(PastPart, "dI~k", Kok),
            e(PastPart, "dI~k", SFiilS),
            e(PastPart, "dI!ğ", Kok),
            e(PastPart, "dI!ğ", SFiilS),
            e(FutPart, "yAcA~k", FutPartAra),
            e(FutPart, "yAcA!ğ", FutPartAra),
            e(PresPart, "yAn", PresPartAra),
            e(NarrPart, "mIş", SKok),
            e(SinceDoingSo, "yAlI", NZarf),
            e(ByDoingSo, "yArAk", NZarf),
            e(Hastily, "yIver", FKok),
            e(EverSince, "yAgör", FKok),
            e(AfterDoingSo, "yIp", NZarf),
            e(When, "yIncA", ZarfIsim),
            e(AsLongAs, "dIkçA", NZarf),
            e(NotState, "mAzlI~k", Kok),
            e(NotState, "mAzlI!ğ", Kok),
            e(FeelLike, "yAsI", FeelLikeAra),
            e(AorPart, "z", SFiil),
        ]],
    ),
    // 60: FNegProg
    (FNegProg, &[&[e(Prog1, "Iyor", FProg1)]]),
    // 61: FUnableProg
    (FUnableProg, &[&[e(Prog1, "Iyor", FProg1)]]),
    // 62: FAbleNeg
    (FAbleNeg, &[&[e(Neg, "mA", FNeg), e(Neg, "m", FNegProg)]]),
    // 63: FProg1
    (
        FProg1,
        &[
            KISILER_PROG1,
            &[
                e(Cond, "sa", FCond),
                e(Past, "du", FPastAfter),
                e(Narr, "muş", FNarrAfter),
                e(Cop, "dur", FCopA3pl),
                e(While, "ken", NZarf),
            ],
        ],
    ),
    // 64: FProg2
    (
        FProg2,
        &[
            KISILER_YIM,
            &[
                e(Cond, "ysA", FCond),
                e(Past, "ydI", FPastAfter),
                e(Narr, "ymIş", FNarrAfter),
                e(Cop, "dIr", FCopA3pl),
                e(While, "yken", NZarf),
            ],
        ],
    ),
    // 65: FAor
    (
        FAor,
        &[
            KISILER_IM,
            &[
                e(Past, "dI", FPastAfter),
                e(Narr, "mIş", FNarrAfter),
                e(Cond, "sA", FCond),
                e(Cop, "dIr", FCopA3pl),
                e(While, "ken", NZarf),
            ],
        ],
    ),
    // 66: FAorNeg
    (
        FAorNeg,
        &[&[
            e(A2sg, "sIn", FA2sg),
            e(Zero, "", FA3sg),
            e(A2pl, "sInIz", FA2pl),
            e(A3pl, "lAr", FA3pl),
            e(Past, "dI", FPastAfter),
            e(Narr, "mIş", FNarrAfter),
            e(Cond, "sA", FCond),
            e(Cop, "dIr", FCopA3pl),
            e(While, "ken", NZarf),
        ]],
    ),
    // 67: FAorNegBos
    (FAorNegBos, &[&[e(A1sg, "m", FA1sg), e(A1pl, "yIz", FA1pl)]]),
    // 68: FPast
    (FPast, &[KISILER_M, &[e(Cond, "ysA", FCond)]]),
    // 69: FNarr
    (
        FNarr,
        &[
            KISILER_IM,
            &[
                e(Cond, "sA", FCond),
                e(Past, "tI", FPastAfter),
                e(Cop, "tIr", FCopA3pl),
                e(While, "ken", NZarf),
                e(Narr, "mIş", FNarrAfter),
            ],
        ],
    ),
    // 70: FFut
    (
        FFut,
        &[
            KISILER_IM,
            &[
                e(Cond, "sA", FCond),
                e(Past, "tI", FPastAfter),
                e(Narr, "mIş", FNarrAfter),
                e(Cop, "tIr", FCopA3pl),
                e(While, "ken", NZarf),
            ],
        ],
    ),
    // 71: FOpt
    (
        FOpt,
        &[
            KISILER_OPT,
            &[e(Past, "ydI", FPastAfter), e(Narr, "ymIş", FNarrAfter)],
        ],
    ),
    // 72: FDesr
    (
        FDesr,
        &[
            KISILER_M,
            &[e(Past, "ydI", FPastAfter), e(Narr, "ymIş", FNarrAfter)],
        ],
    ),
    // 73: FNeces
    (
        FNeces,
        &[
            KISILER_YIM,
            &[
                e(Past, "ydI", FPastAfter),
                e(Cond, "ysA", FCond),
                e(Narr, "ymIş", FNarrAfter),
                e(Cop, "dIr", FCopA3pl),
                e(While, "yken", NZarf),
            ],
        ],
    ),
    // 74: FCond
    (FCond, &[KISILER_M]),
    // 75: FPastAfter
    (FPastAfter, &[KISILER_M]),
    // 76: FNarrAfter
    (
        FNarrAfter,
        &[
            KISILER_IM,
            &[e(While, "ken", NZarf), e(Cop, "tIr", FCopA3pl)],
        ],
    ),
    // 77: FA1sg
    (FA1sg, &[FA_PERSON_12]),
    // 78: FA2sg
    (FA2sg, &[FA_PERSON_12]),
    // 79: FA3sg
    (
        FA3sg,
        &[&[
            eg(Cop, "DIr", FCop, KopulaZaman),
            eg(AsIf, "CAsInA", NZarf, AorOrNarrZaman),
        ]],
    ),
    // 80: FA1pl
    (FA1pl, &[FA_PERSON_12]),
    // 81: FA2pl
    (FA2pl, &[FA_PERSON_12]),
    // 82: FA3pl
    (
        FA3pl,
        &[&[
            eg(Past, "dI", FSon, NotPastNarrCondDurum),
            eg(Narr, "mIş", FSon, NotPastNarrCondDurum),
            eg(Cond, "sA", FSon, NotPastNarrCondDurum),
            eg(Cop, "dIr", FCop, KopulaZaman),
            eg(While, "ken", NZarf, KopulaZaman),
        ]],
    ),
    // 83: FCopA3pl
    (FCopA3pl, &[&[e(A3pl, "lAr", FA3pl)]]),
    // 84: FCop
    (FCop, &[]),
    // 85: FSon
    (FSon, &[]),
    // 86: IKok
    (
        IKok,
        &[&[
            e(Past, "di", IPast),
            e(Narr, "miş", INarr),
            e(Cond, "se", ICond),
        ]],
    ),
    // 87: IPast
    (IPast, &[IMEK_PAST_KISI, &[e(Cond, "yse", ICond)]]),
    // 88: INarr
    (
        INarr,
        &[&[
            e(A1sg, "im", IKisi),
            e(A2sg, "sin", IKisi),
            e(Zero, "", IA3sg),
            e(A1pl, "iz", IKisi),
            e(A2pl, "siniz", IKisi),
            e(A3pl, "ler", IKisi),
            e(Cond, "se", ICond),
        ]],
    ),
    // 89: ICond
    (ICond, &[IMEK_PAST_KISI]),
    // 90: IKisi
    (IKisi, &[&[eg(Cop, "dir", ICop, NotImekGecmis)]]),
    // 91: IA3sg
    (IA3sg, &[&[eg(Cop, "tir", ICop, NotImekGecmis)]]),
    // 92: ICop
    (ICop, &[]),
    // 93: FDegil
    (FDegil, &[&[e(Zero, "", NFiil)]]),
    // 94: Inf1Pnon
    (
        Inf1Pnon,
        &[
            ISIM_TURETME_PNON,
            &[e(Abl, "tAn", Hal), e(Loc, "tA", HalLoc), e(Ins, "lA", Hal)],
            COPULA_NOM_ALWAYS,
        ],
    ),
    // 95: ActOfKok
    (
        ActOfKok,
        &[&[e(Zero, "", ActOfPnon), e(A3pl, "lar", ActOfPnon)]],
    ),
    // 96: ActOfPnon
    (ActOfPnon, &[ISIM_TURETME_PNON, COPULA_NOM_ALWAYS]),
    // 97: SFiilS
    (
        SFiilS,
        &[&[
            e(Zero, "", SFiilIyelik),
            e(P1sg, "Im", SFiilIyelik),
            e(P2sg, "In", SFiilIyelik),
            e(P3sg, "I", SFiilIyelik),
            e(P1pl, "ImIz", SFiilIyelik),
            e(P2pl, "InIz", SFiilIyelik),
            e(P3pl, "lArI", SFiilIyelik),
        ]],
    ),
    // 98: SFiil
    (
        SFiil,
        &[&[
            eg(Ness, "lI~k", Kok, SonEkIsAorPart),
            eg(Ness, "lI!ğ", Kok, SonEkIsAorPart),
            eg(Abl, "dAn", SFiilIyelik, AorPartNeg),
        ]],
    ),
    // 99: SFiilIyelik
    (SFiilIyelik, &[]),
    // 100: ZarfIsim
    (ZarfIsim, &[&[e(Dat, "+yA", SFiilIyelik)]]),
    // 101: SuTekil
    (
        SuTekil,
        &[&[
            e(Zero, "", Pnon),
            e(P1sg, "yum", Iyelik),
            e(P2sg, "yun", Iyelik),
            e(P3sg, "yu", Iyelik3),
            e(P1pl, "yumuz", Iyelik),
            e(P2pl, "yunuz", Iyelik),
            e(P3pl, "lArI", Iyelik3),
        ]],
    ),
    // 102: FutPartAra
    (
        FutPartAra,
        &[&[et(Zero, "", Kok, Always), e(Zero, "", SFiilS)]],
    ),
    // 103: PresPartAra
    (
        PresPartAra,
        &[&[et(Zero, "", Kok, Always), e(Zero, "", SFiil)]],
    ),
    // 104: FeelLikeAra
    (
        FeelLikeAra,
        &[&[et(Zero, "", Kok, Always), e(Zero, "", SFiil)]],
    ),
    // 105: LvdKok
    (
        LvdKok,
        &[&[e(A3sg, "", LvdTekil), e(A3pl, "lAr", LvdTekil)]],
    ),
    // 106: LvdTekil
    (LvdTekil, &[&[e(EkId::Pnon, "", LvdPnon)]]),
    // 107: LvdPnon
    (LvdPnon, &[&[e(Loc, "DA", HalLoc), e(Abl, "DAn", Hal)]]),
    // 108: SayiKok
    (
        SayiKok,
        &[&[
            et(Zero, "", Kok, Always),
            et(Zero, "", NFiil, Always),
            e(Ness, "lI~k", Kok),
            e(Ness, "lI!ğ", Kok),
            eg(JustLike, "+msI", SKok, GrupBosNotJustLike),
            eg(JustLike, "ImsI", SKok, GrupBosNotJustLikeNotSonUnlu),
        ]],
    ),
    // 109: Eksiz
    (Eksiz, &[]),
    // 110: ZarfFiil
    (ZarfFiil, &[&[et(Zero, "", NFiil, Always)]]),
    // 111: EKok
    (
        EKok,
        &[&[
            et(Zero, "", NFiil, Always),
            et(Zero, "", PoKok, KokIsGibiOrSonra),
        ]],
    ),
    // 112: PoKok
    (PoKok, &[&[e(A3sg, "", PoA3sg), e(A3pl, "lAr", PoA3pl)]]),
    // 113: PoA3sg
    (
        PoA3sg,
        &[&[
            e(P3sg, "+sI", PoP3sg),
            eg(P1sg, "m", PoP1, KokIsGibi),
            eg(P2sg, "n", PoP1, KokIsGibi),
            eg(P1pl, "miz", PoP1, KokIsGibi),
            eg(P2pl, "niz", PoP1, KokIsGibi),
        ]],
    ),
    // 114: PoA3pl
    (
        PoA3pl,
        &[&[e(P3sg, "+sI", PoP3sg), e(EkId::Pnon, "", PoPnon)]],
    ),
    // 115: PoP3sg
    (
        PoP3sg,
        &[&[
            e(Nom, "", PoHal),
            e(Dat, "nA", PoHal),
            e(Loc, "ndA", PoHal),
            e(Abl, "ndAn", PoHal),
            e(Ins, "ylA", PoHal),
            e(Gen, "nIn", PoHal),
            e(Acc, "nI", PoHal),
        ]],
    ),
    // 116: PoPnon
    (
        PoPnon,
        &[&[
            e(Nom, "", PoHal),
            e(Dat, "A", PoHal),
            e(Loc, "dA", PoHal),
            e(Abl, "dAn", PoHal),
            e(Ins, "lA", PoHal),
            e(Gen, "In", PoHal),
            e(Equ, "cA", PoHal),
            e(Acc, "I", PoHal),
        ]],
    ),
    // 117: PoP1
    (PoP1, &[&[e(Dat, "e", PoHal)]]),
    // 118: PoHal
    (PoHal, &[]),
    // 119: QKok
    (
        QKok,
        &[&[
            e(Pres, "", QSimdiki),
            e(Past, "ydI", QGecmis),
            e(Narr, "ymIş", QRivayet),
        ]],
    ),
    // 120: QSimdiki
    (
        QSimdiki,
        &[&[
            e(A1sg, "yIm", QKisi),
            e(A2sg, "sIn", QKisi),
            e(A3sg, "", QA3sg),
            e(A1pl, "+yIz", QKisi),
            e(A2pl, "sInIz", QKisi),
            e(Cop, "dIr", QKopA3pl),
        ]],
    ),
    // 121: QGecmis
    (
        QGecmis,
        &[&[
            e(A1sg, "m", QKisiG),
            e(A2sg, "n", QKisiG),
            e(A1pl, "k", QKisiG),
            e(A2pl, "InIz", QKisiG),
            e(A3pl, "lAr", QSon),
            e(A3sg, "", QA3sgG),
        ]],
    ),
    // 122: QRivayet
    (
        QRivayet,
        &[&[
            e(A1sg, "Im", QKisi),
            e(A2sg, "sIn", QKisi),
            e(A1pl, "Iz", QKisi),
            e(A2pl, "sInIz", QKisi),
            e(A3pl, "lAr", QSon),
            e(A3sg, "", QA3sg),
        ]],
    ),
    // 123: QKisi
    (QKisi, &[&[e(Cop, "dIr", QSon)]]),
    // 124: QKisiG
    (QKisiG, &[]),
    // 125: QA3sg
    (QA3sg, &[&[e(Cop, "DIr", QSon)]]),
    // 126: QA3sgG
    (QA3sgG, &[]),
    // 127: QKopA3pl
    (QKopA3pl, &[&[e(A3pl, "lAr", QSon)]]),
    // 128: QSon
    (QSon, &[]),
    // 129: NA3plPres
    (
        NA3plPres,
        &[&[
            eg(Cop, "dIr", NKop, NotKopulaYasak),
            eg(Past, "dI", FSon, NA3plPresAfter),
            eg(Narr, "mIş", FSon, NA3plPresAfter),
            eg(Cond, "sA", FSon, NA3plPresAfter),
            eg(While, "ken", NZarf, NA3plPresAfter),
        ]],
    ),
];

const fn count_total_edges() -> usize {
    let mut total = 0usize;
    let mut s = 0usize;
    while s < STATE_COUNT {
        let (st, chunks) = STATE_SPEC[s];
        assert!(st.as_usize() == s, "STATE_SPEC index mismatch with Durum");
        let mut c = 0usize;
        while c < chunks.len() {
            total += chunks[c].len();
            c += 1;
        }
        s += 1;
    }
    total
}

/// Exact flattened CSR transition count computed at compile time.
pub(crate) const TOTAL_EDGES: usize = count_total_edges();

const fn build_csr() -> (
    [StateMeta; STATE_COUNT],
    [Edge; TOTAL_EDGES],
    [[u32; 2]; STATE_COUNT],
) {
    let mut states = [StateMeta {
        start: 0,
        len: 0,
        flags: 0,
    }; STATE_COUNT];
    let mut edges = [Edge::DUMMY; TOTAL_EDGES];
    let mut masks = [[0u32; 2]; STATE_COUNT];
    let mut cursor = 0usize;
    let mut s = 0usize;
    while s < STATE_COUNT {
        let (st, chunks) = STATE_SPEC[s];
        let start = cursor;
        let mut m0 = 0u32;
        let mut m1 = 0u32;
        let mut c = 0usize;
        while c < chunks.len() {
            let chunk = chunks[c];
            let mut i = 0usize;
            while i < chunk.len() {
                let edge = finalize_edge(st, chunk[i]);
                m0 |= 1u32 << edge.first_class[0];
                m1 |= 1u32 << edge.first_class[1];
                edges[cursor] = edge;
                cursor += 1;
                i += 1;
            }
            c += 1;
        }
        let len = cursor - start;
        assert!(start <= u16::MAX as usize, "CSR start overflow");
        assert!(len <= 64, "state edge count exceeds u64 bitset");
        states[s] = StateMeta {
            start: start as u16,
            len: len as u8,
            flags: state_flags(st),
        };
        masks[s] = [m0, m1];
        s += 1;
    }
    assert!(cursor == TOTAL_EDGES, "CSR edge count mismatch");
    (states, edges, masks)
}

const CSR: (
    [StateMeta; STATE_COUNT],
    [Edge; TOTAL_EDGES],
    [[u32; 2]; STATE_COUNT],
) = build_csr();

/// Per-state CSR metadata array in `.rodata` (`129 × 4 = 516` bytes).
pub(crate) const STATES: [StateMeta; STATE_COUNT] = CSR.0;

/// Flattened static CSR transition array in `.rodata` (`TOTAL_EDGES × 8` bytes).
pub(crate) const TRANSITIONS: [Edge; TOTAL_EDGES] = CSR.1;

/// Per-state union bitmask of outgoing edge first-character classes (`[after_cons, after_vowel]`).
pub(crate) const STATE_CLASS_MASK: [[u32; 2]; STATE_COUNT] = CSR.2;

const fn count_class_slots() -> usize {
    let mut total = 0usize;
    let mut s = 0usize;
    while s < STATE_COUNT {
        total += STATE_CLASS_MASK[s][0].count_ones() as usize;
        total += STATE_CLASS_MASK[s][1].count_ones() as usize;
        s += 1;
    }
    total
}

const TOTAL_CLASS_SLOTS: usize = count_class_slots();

const fn build_class_index() -> ([[u16; 2]; STATE_COUNT], [u64; TOTAL_CLASS_SLOTS]) {
    let mut offsets = [[0u16; 2]; STATE_COUNT];
    let mut packed = [0u64; TOTAL_CLASS_SLOTS];
    let mut cursor = 0usize;
    let mut s = 0usize;
    while s < STATE_COUNT {
        let meta = STATES[s];
        let start = meta.start as usize;
        let len = meta.len as usize;
        let mut v = 0usize;
        while v < 2 {
            offsets[s][v] = cursor as u16;
            let mask = STATE_CLASS_MASK[s][v];
            let mut m = mask;
            while m != 0 {
                let cls = m.trailing_zeros() as u8;
                m &= m - 1;
                let mut bits = 0u64;
                let mut i = 0usize;
                while i < len {
                    if TRANSITIONS[start + i].first_class[v] == cls {
                        bits |= 1u64 << i;
                    }
                    i += 1;
                }
                packed[cursor] = bits;
                cursor += 1;
            }
            v += 1;
        }
        s += 1;
    }
    assert!(cursor == TOTAL_CLASS_SLOTS, "packed class slot mismatch");
    (offsets, packed)
}

const CLASS_INDEX: ([[u16; 2]; STATE_COUNT], [u64; TOTAL_CLASS_SLOTS]) = build_class_index();
const STATE_CLASS_OFFSET: [[u16; 2]; STATE_COUNT] = CLASS_INDEX.0;
const PACKED_CLASS_EDGES: [u64; TOTAL_CLASS_SLOTS] = CLASS_INDEX.1;

/// Returns the static `.rodata` transition slice for state `d` (zero allocations).
#[inline(always)]
pub(crate) fn state_edges(d: Durum) -> &'static [Edge] {
    let meta = STATES[d.as_usize()];
    let start = meta.start as usize;
    &TRANSITIONS[start..start + meta.len as usize]
}

/// Returns the [`StateMeta`] entry for state `d`.
#[inline(always)]
pub(crate) const fn state_meta(d: Durum) -> StateMeta {
    STATES[d.as_usize()]
}

/// Returns a `u64` bitmask of edge indices in `state_edges(d)` whose first-character class is
/// allowed by `allowed`, preserving exact ascending edge order via `trailing_zeros()`.
#[inline(always)]
pub(crate) fn state_active_edges(d: Durum, after_vowel_idx: usize, allowed: u32) -> u64 {
    let s = d.as_usize();
    let state_mask = STATE_CLASS_MASK[s][after_vowel_idx];
    let mut hit = state_mask & allowed;
    if hit == 0 {
        return 0;
    }
    let base = STATE_CLASS_OFFSET[s][after_vowel_idx] as usize;
    let mut active = 0u64;
    while hit != 0 {
        let cls = hit.trailing_zeros();
        hit &= hit - 1;
        let rank = (state_mask & ((1u32 << cls) - 1)).count_ones() as usize;
        active |= PACKED_CLASS_EDGES[base + rank];
    }
    active
}
