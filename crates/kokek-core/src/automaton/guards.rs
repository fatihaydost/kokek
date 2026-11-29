//! Compact 16-byte DFS/generation history, `PronounMask(u64)` O(1) pronoun bitset guards,
//! and `GuardId` predicate evaluation for the static CSR morphotactic automaton.

use crate::lexicon::{ExtRootFlags, KokRef, Pos, PronounKind};

use super::Gecmis;
use super::state::{
    Durum, EkId, I_ABLE_PASTPART, I_ADJ, I_AGT, I_ASIF, I_DIM, I_FEELLIKE, I_FUTPART, I_INF1,
    I_INF2, I_INF3, I_JUSTLIKE, I_LY, I_NARRPART, I_NESS, I_PASTPART, I_PRESPART, I_RELATED,
    I_WITH, I_WITHOUT,
};

/// Sentinel `pronoun_bit` for non-pronouns and `Pos::Pronoun(PronounKind::Other)`.
pub(crate) const NO_PRONOUN: u8 = 255;

/// Canonical 34 pronoun roots referenced by morphotactic rules (exact Zemberek set).
pub(crate) const PRONOUN_ROOTS: [&str; 34] = [
    "bazı",    // 0
    "ben",     // 1
    "beriki",  // 2
    "birbiri", // 3
    "biri",    // 4
    "birkaçı", // 5
    "birçoğu", // 6
    "biz",     // 7
    "bu",      // 8
    "cümlesi", // 9
    "falan",   // 10
    "falanca", // 11
    "hep",     // 12
    "hepsi",   // 13
    "herbiri", // 14
    "herkes",  // 15
    "hiçbiri", // 16
    "kendi",   // 17
    "kim",     // 18
    "kimi",    // 19
    "kimse",   // 20
    "ne",      // 21
    "nere",    // 22
    "o",       // 23 (personal pronoun `o`)
    "o.d",     // 24 (demonstrative pronoun `o`)
    "sen",     // 25
    "siz",     // 26
    "topu",    // 27
    "tümü",    // 28
    "umum",    // 29
    "çoğu",    // 30
    "öbürkü",  // 31
    "öbürü",   // 32
    "şu",      // 33
];

const BIT_BEN: u8 = 1;
const BIT_BIZ: u8 = 7;
const BIT_SEN: u8 = 25;
const BIT_SIZ: u8 = 26;

/// O(1) bitset over the 34 morphotactically special Turkish pronoun roots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PronounMask(pub(crate) u64);

impl PronounMask {
    #[inline(always)]
    pub(crate) const fn contains(self, bit: u8) -> bool {
        bit < 64 && (self.0 & (1u64 << bit)) != 0
    }
}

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

const fn pronoun_bit_const(name: &str) -> u8 {
    let mut i = 0;
    while i < PRONOUN_ROOTS.len() {
        if const_str_eq(PRONOUN_ROOTS[i], name) {
            return i as u8;
        }
        i += 1;
    }
    panic!("unknown pronoun root in PronounMask")
}

const fn pmask(names: &[&str]) -> PronounMask {
    let mut bits = 0u64;
    let mut i = 0;
    while i < names.len() {
        bits |= 1u64 << pronoun_bit_const(names[i]);
        i += 1;
    }
    PronounMask(bits)
}

/// Computes the O(1) `pronoun_bit` (`0..34`, or [`NO_PRONOUN`] = `255`) once at root entry.
#[inline]
pub(crate) fn pronoun_bit(pos: Pos, root: &str) -> u8 {
    let Pos::Pronoun(zt) = pos else {
        return NO_PRONOUN;
    };
    if zt == PronounKind::Other {
        return NO_PRONOUN;
    }
    if zt == PronounKind::Demonstrative && root == "o" {
        return 24; // "o.d"
    }
    match root {
        "bazı" => 0,
        "ben" => 1,
        "beriki" => 2,
        "birbiri" => 3,
        "biri" => 4,
        "birkaçı" => 5,
        "birçoğu" => 6,
        "biz" => 7,
        "bu" => 8,
        "cümlesi" => 9,
        "falan" => 10,
        "falanca" => 11,
        "hep" => 12,
        "hepsi" => 13,
        "herbiri" => 14,
        "herkes" => 15,
        "hiçbiri" => 16,
        "kendi" => 17,
        "kim" => 18,
        "kimi" => 19,
        "kimse" => 20,
        "ne" => 21,
        "nere" => 22,
        "o" => 23,
        "sen" => 25,
        "siz" => 26,
        "topu" => 27,
        "tümü" => 28,
        "umum" => 29,
        "çoğu" => 30,
        "öbürkü" => 31,
        "öbürü" => 32,
        "şu" => 33,
        _ => NO_PRONOUN,
    }
}

// Compile-time pronoun bitmasks (replacing all linear `bir(&[...])` scans).
const PM_ZHALGEN: PronounMask = pmask(&["nere", "bu", "şu", "o.d", "ne", "sen", "o", "biz", "siz"]);
const PM_ZKISI_PNON: PronounMask = pmask(&["ben", "sen", "o", "falan", "falanca", "biz", "siz"]);
const PM_ZKISI_O: PronounMask = pmask(&["o"]);
const PM_ZKISI_LAR: PronounMask = pmask(&["falan", "falanca", "biz", "siz"]);
const PM_ZMIKTAR_BLOCK_3SG: PronounMask = pmask(&[
    "herkes",
    "umum",
    "hepsi",
    "cümlesi",
    "hep",
    "tümü",
    "birkaçı",
    "topu",
]);
const PM_ZMIKTAR_BLOCK_3PL: PronounMask = pmask(&[
    "hep",
    "hepsi",
    "birkaçı",
    "umum",
    "cümlesi",
    "çoğu",
    "birçoğu",
    "herbiri",
    "tümü",
    "hiçbiri",
    "topu",
    "öbürü",
]);
const PM_BAZI: PronounMask = pmask(&["bazı"]);
const PM_ZMIKTAR_3PL_EMPTY: PronounMask = pmask(&[
    "herkes",
    "umum",
    "birkaçı",
    "hepsi",
    "cümlesi",
    "çoğu",
    "birçoğu",
    "tümü",
    "topu",
]);
const PM_ZMIKTAR_12PL: PronounMask = pmask(&[
    "biri",
    "bazı",
    "birbiri",
    "birkaçı",
    "herbiri",
    "hep",
    "kimi",
    "çoğu",
    "birçoğu",
    "tümü",
    "topu",
    "hiçbiri",
]);
const PM_KIMSE: PronounMask = pmask(&["kimse"]);
const PM_ZMIKTAR3SG_EMPTY: PronounMask = pmask(&[
    "biri",
    "birbiri",
    "kimi",
    "herbiri",
    "hiçbiri",
    "öbürü",
    "öbürkü",
    "beriki",
]);
const PM_ZMIKTAR3SG_SI: PronounMask = pmask(&[
    "biri",
    "bazı",
    "kimi",
    "birbiri",
    "herbiri",
    "hiçbiri",
    "öbürkü",
]);
const PM_ZMIKTAR3PL_I: PronounMask =
    pmask(&["biri", "bazı", "birbiri", "kimi", "öbürkü", "beriki"]);
const PM_ZMIKTAR3PL_P3PL: PronounMask = pmask(&[
    "hepsi",
    "birkaçı",
    "cümlesi",
    "çoğu",
    "tümü",
    "topu",
    "birçoğu",
]);
const PM_ZMIKTAR3PL_PNON: PronounMask = pmask(&["herkes", "umum", "öbürkü", "beriki"]);
const PM_NE: PronounMask = pmask(&["ne"]);
const PM_NERE: PronounMask = pmask(&["nere"]);
const PM_WITH_NLI: PronounMask = pmask(&["bu", "şu", "o.d", "ben", "sen", "o", "biz", "siz"]);
const PM_WITHOUT_NSIZ: PronounMask =
    pmask(&["nere", "bu", "şu", "o.d", "ben", "sen", "o", "biz", "siz"]);
const PM_PRON_Y: PronounMask = pmask(&["ne", "nere", "falan", "falanca", "hep", "herkes"]);
const PM_PRON_BLOCK_DAT_N: PronounMask =
    pmask(&["ben", "sen", "ne", "nere", "falan", "falanca", "herkes"]);
const PM_BIZ: PronounMask = pmask(&["biz"]);
const PM_BEN_BIZ_SEN: PronounMask = pmask(&["biz", "ben", "sen"]);
const PM_NINLA: PronounMask = pmask(&["bu", "şu", "o", "sen"]);
const PM_BEN_BIZ: PronounMask = pmask(&["ben", "biz"]);
const PM_SEN: PronounMask = pmask(&["sen"]);
const PM_SIZ: PronounMask = pmask(&["siz"]);
const PM_KENDI: PronounMask = pmask(&["kendi"]);
const PM_ZP1SG: PronounMask = pmask(&["kim", "ben", "ne", "nere", "kendi"]);
const PM_ZP2SG: PronounMask = pmask(&["kim", "sen", "ne", "nere", "kendi"]);
const PM_ZP3SG: PronounMask = pmask(&[
    "kendi", "kim", "ne", "nere", "o", "bazı", "biri", "birbiri", "herbiri", "hep", "kimi",
    "hiçbiri",
]);
const PM_ZP12PL: PronounMask = pmask(&[
    "kendi",
    "kim",
    "ne",
    "nere",
    "biz",
    "siz",
    "biri",
    "birbiri",
    "birkaçı",
    "herbiri",
    "hep",
    "kimi",
    "çoğu",
    "birçoğu",
    "tümü",
    "topu",
    "bazı",
    "hiçbiri",
]);
const PM_ZP3PL: PronounMask = pmask(&[
    "kendi",
    "kim",
    "ne",
    "nere",
    "o",
    "bazı",
    "biri",
    "herkes",
    "umum",
    "birkaçı",
    "hepsi",
    "cümlesi",
    "çoğu",
    "birçoğu",
    "birbiri",
    "tümü",
    "kimi",
    "topu",
]);
const PM_ZP3PL_GEN: PronounMask = pmask(&[
    "kendi",
    "kim",
    "ne",
    "nere",
    "o",
    "bazı",
    "biri",
    "herkes",
    "umum",
    "birkaçı",
    "hepsi",
    "cümlesi",
    "çoğu",
    "birçoğu",
    "birbiri",
    "tümü",
    "kimi",
    "topu",
    "sen",
    "siz",
]);

// Packed boolean flags in `History::flags: u16`.
const HF_BOS: u16 = 1 << 0;
const HF_SIFATLI: u16 = 1 << 1;
const HF_BILESIK_GOVDE: u16 = 1 << 2;
const HF_COGUL_GRUP: u16 = 1 << 3;
const HF_ZAMIR_FIIL: u16 = 1 << 4;
const HF_KOPULA_YASAK: u16 = 1 << 5;
const HF_RIVAYET: u16 = 1 << 6;
const HF_FIILDE: u16 = 1 << 7;
const HF_SON_UNLU: u16 = 1 << 8;
const HF_EDILGEN: u16 = 1 << 9;
const HF_F_KOSUL: u16 = 1 << 10;
const HF_IMEK_GECMIS: u16 = 1 << 11;
const HF_GRUP_BOS: u16 = 1 << 12;
const HF_SIFATTAN_ISIM: u16 = 1 << 13;
const HF_BOS_SIFAT_ISIM_GECTI: u16 = 1 << 14;
const HF_SU_TEKIL: u16 = 1 << 15;

// Compact `last_deriv` (low 3 bits) + extra bools in `History::meta: u8`.
const LAST_DERIV_MASK: u8 = 0x07;
const LD_NONE: u8 = 0;
const LD_CAUS_T: u8 = 1;
const LD_CAUS_TIR: u8 = 2;
const LD_PASS: u8 = 3;
const LD_ABLE: u8 = 4;
const META_COGUL_HEMEN: u8 = 1 << 4;
const META_SON_REL: u8 = 1 << 5;
const META_AORPART_NEG: u8 = 1 << 6;

/// Compact 16-byte register-friendly search/generation history (replaces 144-byte `Gecmis`
/// inside hot DFS and forward generation loops).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct History {
    pub(crate) icerir: u32,
    pub(crate) flags: u16,
    pub(crate) f_durum: Durum,
    pub(crate) f_zaman: EkId,
    pub(crate) son_ek: EkId,
    pub(crate) zamir_p: EkId,
    pub(crate) fiil_once: EkId,
    pub(crate) tur_son: EkId,
    pub(crate) tur_onceki: EkId,
    pub(crate) pronoun_bit: u8,
    pub(crate) meta: u8,
}

const _: () = assert!(std::mem::size_of::<History>() == 16);

impl History {
    /// Initializes root-entry history for `kok`, computing `pronoun_bit` once.
    #[inline]
    pub(crate) fn for_root(kok: KokRef<'_>, bilesik_govde: bool, ends_vowel: bool) -> Self {
        let mut flags = HF_BOS | HF_GRUP_BOS;
        if kok.tur == Pos::Adjective {
            flags |= HF_SIFATLI;
        }
        if bilesik_govde {
            flags |= HF_BILESIK_GOVDE;
        }
        if ends_vowel {
            flags |= HF_SON_UNLU;
        }
        Self {
            icerir: if kok.tur == Pos::Adjective { I_ADJ } else { 0 },
            flags,
            f_durum: Durum::Kok,
            f_zaman: EkId::Zero,
            son_ek: EkId::Zero,
            zamir_p: EkId::Zero,
            fiil_once: EkId::Zero,
            tur_son: EkId::Zero,
            tur_onceki: EkId::Zero,
            pronoun_bit: pronoun_bit(kok.tur, kok.kok),
            meta: LD_NONE,
        }
    }

    /// Converts a legacy [`Gecmis`] snapshot into compact [`History`] (for backward-compat `gecisler`).
    pub(crate) fn from_gecmis(kok: KokRef<'_>, g: Gecmis) -> Self {
        let mut flags = 0u16;
        if g.bos {
            flags |= HF_BOS;
        }
        if g.sifatli {
            flags |= HF_SIFATLI;
        }
        if g.bilesik_govde {
            flags |= HF_BILESIK_GOVDE;
        }
        if g.cogul_grup {
            flags |= HF_COGUL_GRUP;
        }
        if g.zamir_fiil {
            flags |= HF_ZAMIR_FIIL;
        }
        if g.kopula_yasak {
            flags |= HF_KOPULA_YASAK;
        }
        if g.rivayet {
            flags |= HF_RIVAYET;
        }
        if g.fiilde {
            flags |= HF_FIILDE;
        }
        if g.son_unlu {
            flags |= HF_SON_UNLU;
        }
        if g.edilgen {
            flags |= HF_EDILGEN;
        }
        if g.f_kosul {
            flags |= HF_F_KOSUL;
        }
        if g.imek_gecmis {
            flags |= HF_IMEK_GECMIS;
        }
        if g.grup_bos {
            flags |= HF_GRUP_BOS;
        }
        if g.sifattan_isim {
            flags |= HF_SIFATTAN_ISIM;
        }
        if g.bos_sifat_isim_gecti {
            flags |= HF_BOS_SIFAT_ISIM_GECTI;
        }
        if g.su_tekil {
            flags |= HF_SU_TEKIL;
        }
        let ld = match g.son_turetme {
            "CausT" => LD_CAUS_T,
            "CausTir" => LD_CAUS_TIR,
            "Pass" => LD_PASS,
            "Able" => LD_ABLE,
            _ => LD_NONE,
        };
        let mut meta = ld;
        if g.cogul_hemen {
            meta |= META_COGUL_HEMEN;
        }
        if g.son_rel {
            meta |= META_SON_REL;
        }
        Self {
            icerir: g.icerir,
            flags,
            f_durum: g.f_durum,
            f_zaman: EkId::from_name(g.f_zaman).unwrap_or(EkId::Zero),
            son_ek: EkId::from_name(g.son_ek).unwrap_or(EkId::Zero),
            zamir_p: EkId::from_name(g.zamir_p).unwrap_or(EkId::Zero),
            fiil_once: EkId::from_name(g.fiil_once).unwrap_or(EkId::Zero),
            tur_son: EkId::from_name(g.tur_son).unwrap_or(EkId::Zero),
            tur_onceki: EkId::from_name(g.tur_onceki).unwrap_or(EkId::Zero),
            pronoun_bit: pronoun_bit(kok.tur, kok.kok),
            meta,
        }
    }

    #[inline(always)]
    fn has(self, bit: u16) -> bool {
        (self.flags & bit) != 0
    }

    #[inline(always)]
    fn last_deriv(self) -> u8 {
        self.meta & LAST_DERIV_MASK
    }

    #[inline(always)]
    fn set_last_deriv(&mut self, ld: u8) {
        self.meta = (self.meta & !LAST_DERIV_MASK) | ld;
    }

    #[inline(always)]
    fn cogul_hemen(self) -> bool {
        (self.meta & META_COGUL_HEMEN) != 0
    }

    #[inline(always)]
    fn son_rel(self) -> bool {
        (self.meta & META_SON_REL) != 0
    }

    /// Advances morphotactic history across transition `(d -> sonraki)` before committing surface.
    #[inline(always)]
    pub(crate) fn step(
        self,
        d: Durum,
        sonraki: Durum,
        morpheme: EkId,
        is_caus_t: bool,
        is_derivation: bool,
    ) -> Self {
        let mut next = self;
        if sonraki == Durum::SKok {
            next.flags |= HF_SIFATLI;
        }
        next.icerir |= morpheme.bit()
            | if matches!(sonraki, Durum::SKok | Durum::SFiil | Durum::SFiilS) {
                I_ADJ
            } else {
                0
            };

        if is_derivation {
            if d == Durum::Pnon
                && self.has(HF_SIFATTAN_ISIM)
                && self.has(HF_GRUP_BOS)
                && !self.has(HF_COGUL_GRUP)
            {
                next.flags |= HF_BOS_SIFAT_ISIM_GECTI;
            }
            next.tur_onceki = self.tur_son;
            next.tur_son = morpheme;
            next.flags |= HF_GRUP_BOS;
            if morpheme == EkId::Zero && d == Durum::SKok && sonraki == Durum::Kok {
                next.flags |= HF_SIFATTAN_ISIM;
            } else {
                next.flags &= !HF_SIFATTAN_ISIM;
            }
            if !matches!(sonraki, Durum::NFiil | Durum::PFiil) {
                next.flags &= !HF_COGUL_GRUP;
            }
            next.set_last_deriv(LD_NONE);
        }

        if matches!(sonraki, Durum::Pnon | Durum::Iyelik | Durum::Iyelik3) {
            if d == Durum::Cogul {
                next.meta |= META_COGUL_HEMEN;
            } else {
                next.meta &= !META_COGUL_HEMEN;
            }
            if d == Durum::SuTekil {
                next.flags |= HF_SU_TEKIL;
            } else {
                next.flags &= !HF_SU_TEKIL;
            }
        }

        if morpheme == EkId::PastPart && d == Durum::FKok && self.son_ek == EkId::Able {
            next.icerir |= I_ABLE_PASTPART;
        }
        if d == Durum::FNeg && morpheme == EkId::AorPart && sonraki == Durum::SFiil {
            next.meta |= META_AORPART_NEG;
        } else {
            next.meta &= !META_AORPART_NEG;
        }
        if d == Durum::Pnon && sonraki == Durum::Hal && morpheme == EkId::Dat {
            next.son_ek = EkId::Dat;
        }

        match sonraki {
            Durum::Cogul => next.flags |= HF_COGUL_GRUP,
            Durum::SKok => next.flags &= !HF_COGUL_GRUP,
            Durum::ZP1sg => next.zamir_p = EkId::P1sg,
            Durum::ZP2sg => next.zamir_p = EkId::P2sg,
            Durum::ZP1pl => next.zamir_p = EkId::P1pl,
            Durum::ZP2pl => next.zamir_p = EkId::P2pl,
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
                next.f_durum = sonraki;
                next.f_zaman = match sonraki {
                    Durum::FProg1 => EkId::Prog1,
                    Durum::FProg2 => EkId::Prog2,
                    Durum::FAor | Durum::FAorNeg | Durum::FAorNegBos => EkId::Aor,
                    Durum::FPast | Durum::FPastAfter => EkId::Past,
                    Durum::FNarr | Durum::FNarrAfter => EkId::Narr,
                    Durum::FFut => EkId::Fut,
                    Durum::FOpt => EkId::Opt,
                    Durum::FDesr => EkId::Desr,
                    Durum::FNeces => EkId::Neces,
                    Durum::FCond => EkId::Cond,
                    _ => EkId::Zero,
                };
                if matches!(sonraki, Durum::FCond | Durum::FDesr) {
                    next.flags |= HF_F_KOSUL;
                }
            }
            Durum::IPast => next.flags |= HF_IMEK_GECMIS,
            Durum::NFiil | Durum::PFiil => {
                next.flags |= HF_FIILDE;
                if sonraki == Durum::PFiil {
                    next.flags |= HF_ZAMIR_FIIL;
                } else {
                    next.flags &= !HF_ZAMIR_FIIL;
                }
                next.fiil_once = self.son_ek;
            }
            _ => {}
        }

        match morpheme {
            EkId::Caus => next.set_last_deriv(if is_caus_t { LD_CAUS_T } else { LD_CAUS_TIR }),
            EkId::Pass => {
                next.set_last_deriv(LD_PASS);
                next.flags |= HF_EDILGEN;
            }
            EkId::Able if sonraki == Durum::FKok => next.set_last_deriv(LD_ABLE),
            _ => {}
        }

        next
    }

    /// Commits a non-empty surface realization onto `self` (updating `bos`, `grup_bos`,
    /// `son_ek`, `son_rel`, `son_unlu`, and copula `kopula_yasak`/`rivayet` incrementally).
    #[inline(always)]
    pub(crate) fn commit_surface(
        mut self,
        morpheme: EkId,
        is_derivation: bool,
        ends_vowel: bool,
    ) -> Self {
        self.flags &= !HF_BOS;
        if is_derivation {
            self.flags |= HF_GRUP_BOS;
        } else {
            self.flags &= !HF_GRUP_BOS;
        }
        if ends_vowel {
            self.flags |= HF_SON_UNLU;
        } else {
            self.flags &= !HF_SON_UNLU;
        }
        self.son_ek = morpheme;
        if morpheme == EkId::Rel {
            self.meta |= META_SON_REL;
        } else {
            self.meta &= !META_SON_REL;
        }
        if self.has(HF_FIILDE) {
            match morpheme {
                EkId::Past | EkId::Cond => {
                    self.flags |= HF_KOPULA_YASAK;
                    self.flags &= !HF_RIVAYET;
                }
                EkId::Cop => {
                    self.flags |= HF_KOPULA_YASAK;
                }
                EkId::Narr => {
                    self.flags |= HF_RIVAYET;
                }
                _ => {}
            }
        }
        self
    }
}

/// Grammatical transition guard identifier (`#[repr(u16)]`, embedded in 8-byte `Edge`).
///
/// Analysis-only `HAS_TAIL` pruning is intentionally separated into `Edge::flags`
/// (`EDGE_ANALYZE_REQUIRES_TAIL`) so `generate()` can reinterpret it as `!remaining.is_empty()`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GuardId {
    Always = 0,
    // Noun root (`Kok`)
    KokSuBos = 1,
    KokNotSuNotOrtuk = 2,
    KokNotSuNotOrtukNotBilesik = 3,
    KokNotSuOrtuk = 4,
    // Noun singular / plural / cases
    IsBilesik = 7,
    NotBilesik = 8,
    BilesikAndNotSonRel = 9,
    BilesikAndSonRel = 10,
    NotBilesikAndNotSonRel = 11,
    NotBilesikAndSonRel = 12,
    BilesikAndEquNonPoss = 13,
    NotBilesikAndEquNonPoss = 14,
    IsSuTekil = 15,
    NotSuTekil = 16,
    TimeBosDun = 17,
    TimeBosNotDun = 18,
    RelSpaceNoun = 19,
    EquPoss = 20,
    EquPoss3 = 21,
    // Nominal derivations (`isim_turetmeleri`)
    BilesikNotWithWithout = 22,
    BilesikNotNess = 23,
    BilesikNotAgt = 24,
    BilesikNotJustLike = 25,
    BilesikBosNotDim = 26,
    BilesikBos = 27,
    BosNotKisaltma = 28,
    NomNessPnon = 29,
    NomNessIyelik3 = 30,
    NomAgt = 31,
    NomWith = 32,
    NomWithout = 33,
    NomJustLike = 34,
    NomJustLikeImsi = 35,
    NomRelated = 36,
    NomBecomeAcquire = 37,
    // Adjective (`SKok`) & Numeral (`SayiKok`)
    SkokNotYasak = 38,
    GrupBosNotJustLike = 39,
    GrupBosNotJustLikeNotSonUnlu = 40,
    GrupBos = 41,
    // Copula (`NFiil`, `PFiil`, `NSimdiki`, `NGecmis`, `NRivayet`, `NSart`, `NKisi`, `NA3sg*`)
    NotFiilde = 42,
    NotFiildeAndNotAccEqu = 43,
    ZamirFiil = 44,
    NotZamirFiil = 45,
    KisiA1sg = 46,
    KisiA2sg = 47,
    KisiA1pl = 48,
    KisiA2plNonCond = 49,
    KisiA2plCond = 50,
    KisiA3plSimdiki = 51,
    KisiA3plGecmis = 52,
    IsFiilTur = 53,
    NotKopulaYasak = 54,
    RivayetAndNotZamirFiil = 55,
    // Verbs (`FKok`, `FKokPasssiz`, `FDeYe`, `FDiYi`, `FA*`, `IKisi`, `IA3sg`, `SFiil`)
    VerbCausT = 56,
    VerbCausDir = 57,
    NotSonUnlu = 58,
    AoristIOrNotBos = 59,
    AoristAAndBos = 60,
    SonEkNotAble = 61,
    SonTuretmeNotAble = 62,
    VerbPassIn = 63,
    VerbPassNil = 64,
    CokluNotCompoundVerb = 65,
    KokIsYe = 66,
    KokIsDe = 67,
    KokNotDe = 68,
    NotPastNarrCondDurum = 69,
    KopulaZaman = 70,
    PastZamanAndNotKosul = 71,
    AorOrNarrZaman = 72,
    NotImekGecmis = 73,
    SonEkIsAorPart = 74,
    // Postpositions (`EKok`, `PoA3sg`)
    KokIsGibiOrSonra = 75,
    KokIsGibi = 76,
    // O(1) PronounMask guards
    PmZHalGen = 77,
    PmZKisiPnon = 78,
    PmZKisiO = 79,
    PmZKisiLar = 80,
    PmZMiktarNotBlock3Sg = 81,
    PmZMiktarNotBlock3Pl = 82,
    PmBazi = 83,
    PmZMiktar3PlEmpty = 84,
    PmZMiktar12Pl = 85,
    PmKimse = 86,
    PmZMiktar3SgEmpty = 87,
    PmZMiktar3SgSi = 88,
    PmZMiktar3PlI = 89,
    PmZMiktar3PlP3pl = 90,
    PmZMiktar3PlPnon = 91,
    PmNe = 92,
    PmNotNe = 93,
    PmWithNli = 94,
    PmNere = 95,
    PmWithoutNsiz = 96,
    PmPronY = 97,
    PmPronNotY = 98,
    PmPronAllowDatN = 99,
    PmPronYAndNotBiz = 100,
    PmPronNotYAndAllowGen = 101,
    PmPronNotYAndNinla = 102,
    PmBenBiz = 103,
    PmSen = 104,
    PmSiz = 105,
    PmKendi = 106,
    PmZP1sg = 107,
    PmZP2sg = 108,
    PmZP3sg = 109,
    PmZP12pl = 110,
    PmZP3pl = 111,
    PmZP3plGen = 112,
    // Zemberek 0.20.1 extended-attribute & copula/participle guards
    NotFamilyMember = 113,
    NotKisaltmaAndNotFamilyMember = 114,
    NotKisaltmaAndNotJustLikePrevAndNotFamilyMember = 115,
    ImplicitP1sg = 116,
    ImplicitP2sg = 117,
    ImplicitDative = 118,
    NA3plPresAfter = 119,
    AorPartNeg = 120,
}

#[inline(always)]
fn esit_olur(h: History, iyelik: bool) -> bool {
    const YASAK: u32 = I_ADJ | I_FUTPART | I_PRESPART | I_NARRPART | I_PASTPART;
    (h.icerir & YASAK) == 0
        || h.cogul_hemen()
        || (iyelik && (h.icerir & I_PASTPART) != 0)
        || (!iyelik && (h.icerir & I_ABLE_PASTPART) != 0)
}

#[inline(always)]
fn kisi_olur(k: KokRef<'_>, h: History, kisi: EkId, sart_a2pl: bool) -> bool {
    if h.has(HF_ZAMIR_FIIL) {
        let pb = h.pronoun_bit;
        let p = h.zamir_p;
        return match kisi {
            EkId::A1sg => pb != BIT_BIZ && p != EkId::P1sg,
            EkId::A1pl => pb != BIT_BEN && pb != BIT_SEN && !matches!(p, EkId::P1sg | EkId::P2sg),
            EkId::A2sg => pb != BIT_SIZ && p != EkId::P2sg,
            EkId::A2pl => !sart_a2pl || (pb != BIT_SEN && p != EkId::P2pl),
            _ => true,
        };
    }
    if k.ext_flags.contains(ExtRootFlags::FAMILY_MEMBER) {
        return false;
    }
    if (h.icerir & I_INF1) != 0 {
        return false;
    }
    let o = h.fiil_once;
    if (h.icerir & (I_INF2 | I_INF3 | I_FEELLIKE | I_PASTPART | I_FUTPART)) != 0
        && !matches!(o, EkId::Abl | EkId::Loc | EkId::Ins)
    {
        return false;
    }
    match kisi {
        EkId::A1sg => o != EkId::P1sg,
        EkId::A2sg => o != EkId::P2sg,
        EkId::A1pl => !matches!(o, EkId::P1sg | EkId::P1pl),
        EkId::A2pl => o != EkId::P2pl,
        EkId::A3pl => !h.has(HF_COGUL_GRUP) && o != EkId::P3pl,
        _ => true,
    }
}

/// Evaluates grammatical transition guard `guard` against `(k, h)`.
#[inline]
pub(crate) fn eval_guard(guard: GuardId, k: KokRef<'_>, h: History) -> bool {
    let bilesik = k.oz.bilesik && !h.has(HF_BILESIK_GOVDE);
    let pb = h.pronoun_bit;
    match guard {
        GuardId::Always => true,
        GuardId::KokSuBos => {
            k.tur == Pos::Noun && matches!(k.kok, "su" | "akarsu") && h.has(HF_BOS)
        }
        GuardId::KokNotSuNotOrtuk => {
            let su = k.tur == Pos::Noun && matches!(k.kok, "su" | "akarsu") && h.has(HF_BOS);
            let isim = !h.has(HF_BOS) || !matches!(k.tur, Pos::ProperNoun | Pos::Abbreviation);
            !su && !(isim && k.oz.ortuk_cogul)
        }
        GuardId::KokNotSuNotOrtukNotBilesik => {
            let su = k.tur == Pos::Noun && matches!(k.kok, "su" | "akarsu") && h.has(HF_BOS);
            let isim = !h.has(HF_BOS) || !matches!(k.tur, Pos::ProperNoun | Pos::Abbreviation);
            !su && !(isim && k.oz.ortuk_cogul) && !(isim && bilesik)
        }
        GuardId::KokNotSuOrtuk => {
            let su = k.tur == Pos::Noun && matches!(k.kok, "su" | "akarsu") && h.has(HF_BOS);
            let isim = !h.has(HF_BOS) || !matches!(k.tur, Pos::ProperNoun | Pos::Abbreviation);
            !su && isim && k.oz.ortuk_cogul
        }
        GuardId::IsBilesik => bilesik,
        GuardId::NotBilesik => !bilesik,
        GuardId::BilesikAndNotSonRel => bilesik && !h.son_rel(),
        GuardId::BilesikAndSonRel => bilesik && h.son_rel(),
        GuardId::NotBilesikAndNotSonRel => !bilesik && !h.son_rel(),
        GuardId::NotBilesikAndSonRel => !bilesik && h.son_rel(),
        GuardId::BilesikAndEquNonPoss => bilesik && esit_olur(h, false),
        GuardId::NotBilesikAndEquNonPoss => !bilesik && esit_olur(h, false),
        GuardId::IsSuTekil => h.has(HF_SU_TEKIL),
        GuardId::NotSuTekil => !h.has(HF_SU_TEKIL),
        GuardId::TimeBosDun => h.has(HF_BOS) && k.zaman && matches!(k.kok, "dün" | "gün" | "bugün"),
        GuardId::TimeBosNotDun => {
            h.has(HF_BOS) && k.zaman && !matches!(k.kok, "dün" | "gün" | "bugün")
        }
        GuardId::RelSpaceNoun => {
            k.tur == Pos::Noun && matches!(k.kok, "ileri" | "geri" | "öte" | "beri")
        }
        GuardId::EquPoss => esit_olur(h, true),
        GuardId::EquPoss3 => esit_olur(h, true) || h.son_ek == EkId::P3pl,
        GuardId::BilesikNotWithWithout => (h.icerir & (I_WITH | I_WITHOUT)) == 0,
        GuardId::BilesikNotNess => (h.icerir & I_NESS) == 0,
        GuardId::BilesikNotAgt => (h.icerir & I_AGT) == 0,
        GuardId::BilesikNotJustLike => (h.icerir & I_JUSTLIKE) == 0,
        GuardId::BilesikBosNotDim => h.has(HF_BOS) && (h.icerir & I_DIM) == 0,
        GuardId::BilesikBos => h.has(HF_BOS),
        GuardId::BosNotKisaltma => h.has(HF_BOS) && k.tur != Pos::Abbreviation,
        GuardId::NomNessPnon => {
            h.has(HF_GRUP_BOS)
                && (h.icerir & I_NESS) == 0
                && !((h.has(HF_SIFATTAN_ISIM) && !h.has(HF_COGUL_GRUP))
                    || h.has(HF_BOS_SIFAT_ISIM_GECTI))
        }
        GuardId::NomNessIyelik3 => {
            h.has(HF_GRUP_BOS) && (h.icerir & I_NESS) == 0 && !h.has(HF_BOS_SIFAT_ISIM_GECTI)
        }
        GuardId::NomAgt => h.has(HF_GRUP_BOS) && (h.icerir & (I_ADJ | I_AGT)) == 0,
        GuardId::NomWith => h.has(HF_GRUP_BOS) && (h.icerir & (I_WITH | I_WITHOUT)) == 0,
        GuardId::NomWithout => {
            h.has(HF_GRUP_BOS) && (h.icerir & (I_WITH | I_WITHOUT | I_INF1)) == 0
        }
        GuardId::NomJustLike => {
            h.has(HF_GRUP_BOS)
                && k.tur != Pos::Abbreviation
                && (h.icerir & (I_JUSTLIKE | I_FUTPART | I_PASTPART | I_PRESPART | I_ADJ)) == 0
        }
        GuardId::NomJustLikeImsi => {
            h.has(HF_GRUP_BOS)
                && k.tur != Pos::Abbreviation
                && !h.has(HF_SON_UNLU)
                && (h.icerir & (I_JUSTLIKE | I_FUTPART | I_PASTPART | I_PRESPART | I_ADJ)) == 0
        }
        GuardId::NomRelated => {
            h.has(HF_GRUP_BOS)
                && k.tur != Pos::Abbreviation
                && (h.icerir & (I_WITH | I_WITHOUT | I_RELATED)) == 0
        }
        GuardId::NomBecomeAcquire => {
            h.has(HF_GRUP_BOS)
                && k.tur != Pos::Abbreviation
                && (h.icerir & (I_ADJ | I_INF1 | I_INF2 | I_INF3 | I_PASTPART | I_FUTPART)) == 0
        }
        GuardId::SkokNotYasak => (h.icerir & (I_ASIF | I_LY | I_AGT | I_WITH | I_JUSTLIKE)) == 0,
        GuardId::GrupBosNotJustLike => h.has(HF_GRUP_BOS) && (h.icerir & I_JUSTLIKE) == 0,
        GuardId::GrupBosNotJustLikeNotSonUnlu => {
            h.has(HF_GRUP_BOS) && (h.icerir & I_JUSTLIKE) == 0 && !h.has(HF_SON_UNLU)
        }
        GuardId::GrupBos => h.has(HF_GRUP_BOS),
        GuardId::NotFiilde => !h.has(HF_FIILDE),
        GuardId::NotFiildeAndNotAccEqu => {
            !h.has(HF_FIILDE) && !matches!(h.son_ek, EkId::Acc | EkId::Equ)
        }
        GuardId::ZamirFiil => h.has(HF_ZAMIR_FIIL),
        GuardId::NotZamirFiil => !h.has(HF_ZAMIR_FIIL),
        GuardId::KisiA1sg => kisi_olur(k, h, EkId::A1sg, false),
        GuardId::KisiA2sg => kisi_olur(k, h, EkId::A2sg, false),
        GuardId::KisiA1pl => kisi_olur(k, h, EkId::A1pl, false),
        GuardId::KisiA2plNonCond => h.has(HF_ZAMIR_FIIL) || kisi_olur(k, h, EkId::A2pl, false),
        GuardId::KisiA2plCond => kisi_olur(k, h, EkId::A2pl, true),
        GuardId::KisiA3plSimdiki => {
            if h.has(HF_ZAMIR_FIIL) {
                h.fiil_once == EkId::Loc
            } else {
                !bilesik && kisi_olur(k, h, EkId::A3pl, false)
            }
        }
        GuardId::KisiA3plGecmis => {
            h.has(HF_ZAMIR_FIIL) || (!bilesik && kisi_olur(k, h, EkId::A3pl, false))
        }
        GuardId::IsFiilTur => k.tur == Pos::Verb,
        GuardId::NotKopulaYasak => !h.has(HF_KOPULA_YASAK),
        GuardId::RivayetAndNotZamirFiil => h.has(HF_RIVAYET) && !h.has(HF_ZAMIR_FIIL),
        GuardId::VerbCausT => {
            let st = h.last_deriv();
            (k.oz.ettirgen_t || st == LD_CAUS_TIR) && !matches!(st, LD_CAUS_T | LD_PASS | LD_ABLE)
        }
        GuardId::VerbCausDir => {
            let st = h.last_deriv();
            !h.has(HF_SON_UNLU) && !matches!(st, LD_CAUS_TIR | LD_PASS | LD_ABLE)
        }
        GuardId::NotSonUnlu => !h.has(HF_SON_UNLU),
        GuardId::AoristIOrNotBos => k.oz.aorist_i || !h.has(HF_BOS),
        GuardId::AoristAAndBos => k.oz.aorist_a && h.has(HF_BOS),
        GuardId::SonEkNotAble => h.son_ek != EkId::Able,
        GuardId::SonTuretmeNotAble => h.last_deriv() != LD_ABLE,
        GuardId::VerbPassIn => k.oz.edilgen_in && !h.has(HF_EDILGEN),
        GuardId::VerbPassNil => h.son_ek == EkId::Caus || (!k.oz.edilgen_in && !h.has(HF_EDILGEN)),
        GuardId::CokluNotCompoundVerb => !matches!(
            h.son_ek,
            EkId::EverSince
                | EkId::Repeat
                | EkId::Almost
                | EkId::Hastily
                | EkId::Stay
                | EkId::Start
        ),
        GuardId::KokIsYe => k.kok == "ye",
        GuardId::KokIsDe => k.kok == "de",
        GuardId::KokNotDe => k.kok != "de",
        GuardId::NotPastNarrCondDurum => !matches!(
            h.f_durum,
            Durum::FPastAfter | Durum::FNarrAfter | Durum::FCond
        ),
        GuardId::KopulaZaman => matches!(
            h.f_zaman,
            EkId::Prog1 | EkId::Prog2 | EkId::Neces | EkId::Fut | EkId::Narr | EkId::Aor
        ),
        GuardId::PastZamanAndNotKosul => h.f_zaman == EkId::Past && !h.has(HF_F_KOSUL),
        GuardId::AorOrNarrZaman => matches!(h.f_zaman, EkId::Aor | EkId::Narr),
        GuardId::NotImekGecmis => !h.has(HF_IMEK_GECMIS),
        GuardId::SonEkIsAorPart => h.son_ek == EkId::AorPart,
        GuardId::KokIsGibiOrSonra => matches!(k.kok, "gibi" | "sonra"),
        GuardId::KokIsGibi => k.kok == "gibi",
        // Pronoun bitmasks (single u64 bit test!)
        GuardId::PmZHalGen => PM_ZHALGEN.contains(pb),
        GuardId::PmZKisiPnon => PM_ZKISI_PNON.contains(pb),
        GuardId::PmZKisiO => PM_ZKISI_O.contains(pb),
        GuardId::PmZKisiLar => PM_ZKISI_LAR.contains(pb),
        GuardId::PmZMiktarNotBlock3Sg => !PM_ZMIKTAR_BLOCK_3SG.contains(pb),
        GuardId::PmZMiktarNotBlock3Pl => !PM_ZMIKTAR_BLOCK_3PL.contains(pb),
        GuardId::PmBazi => PM_BAZI.contains(pb),
        GuardId::PmZMiktar3PlEmpty => PM_ZMIKTAR_3PL_EMPTY.contains(pb),
        GuardId::PmZMiktar12Pl => PM_ZMIKTAR_12PL.contains(pb),
        GuardId::PmKimse => PM_KIMSE.contains(pb),
        GuardId::PmZMiktar3SgEmpty => PM_ZMIKTAR3SG_EMPTY.contains(pb),
        GuardId::PmZMiktar3SgSi => PM_ZMIKTAR3SG_SI.contains(pb),
        GuardId::PmZMiktar3PlI => PM_ZMIKTAR3PL_I.contains(pb),
        GuardId::PmZMiktar3PlP3pl => PM_ZMIKTAR3PL_P3PL.contains(pb),
        GuardId::PmZMiktar3PlPnon => PM_ZMIKTAR3PL_PNON.contains(pb),
        GuardId::PmNe => PM_NE.contains(pb),
        GuardId::PmNotNe => !PM_NE.contains(pb),
        GuardId::PmWithNli => PM_WITH_NLI.contains(pb),
        GuardId::PmNere => PM_NERE.contains(pb),
        GuardId::PmWithoutNsiz => PM_WITHOUT_NSIZ.contains(pb),
        GuardId::PmPronY => PM_PRON_Y.contains(pb),
        GuardId::PmPronNotY => !PM_PRON_Y.contains(pb),
        GuardId::PmPronAllowDatN => !PM_PRON_BLOCK_DAT_N.contains(pb),
        GuardId::PmPronYAndNotBiz => PM_PRON_Y.contains(pb) && !PM_BIZ.contains(pb),
        GuardId::PmPronNotYAndAllowGen => !PM_PRON_Y.contains(pb) && !PM_BEN_BIZ_SEN.contains(pb),
        GuardId::PmPronNotYAndNinla => !PM_PRON_Y.contains(pb) && PM_NINLA.contains(pb),
        GuardId::PmBenBiz => PM_BEN_BIZ.contains(pb),
        GuardId::PmSen => PM_SEN.contains(pb),
        GuardId::PmSiz => PM_SIZ.contains(pb),
        GuardId::PmKendi => PM_KENDI.contains(pb),
        GuardId::PmZP1sg => PM_ZP1SG.contains(pb),
        GuardId::PmZP2sg => PM_ZP2SG.contains(pb),
        GuardId::PmZP3sg => PM_ZP3SG.contains(pb),
        GuardId::PmZP12pl => PM_ZP12PL.contains(pb),
        GuardId::PmZP3pl => PM_ZP3PL.contains(pb),
        GuardId::PmZP3plGen => PM_ZP3PL_GEN.contains(pb),
        GuardId::NotFamilyMember => !k.ext_flags.contains(ExtRootFlags::FAMILY_MEMBER),
        GuardId::NotKisaltmaAndNotFamilyMember => {
            k.tur != Pos::Abbreviation && !k.ext_flags.contains(ExtRootFlags::FAMILY_MEMBER)
        }
        GuardId::NotKisaltmaAndNotJustLikePrevAndNotFamilyMember => {
            k.tur != Pos::Abbreviation
                && h.tur_onceki != EkId::JustLike
                && !k.ext_flags.contains(ExtRootFlags::FAMILY_MEMBER)
        }
        GuardId::ImplicitP1sg => k.ext_flags.contains(ExtRootFlags::IMPLICIT_P1SG),
        GuardId::ImplicitP2sg => k.ext_flags.contains(ExtRootFlags::IMPLICIT_P2SG),
        GuardId::ImplicitDative => k.ext_flags.contains(ExtRootFlags::IMPLICIT_DATIVE),
        GuardId::NA3plPresAfter => {
            h.has(HF_ZAMIR_FIIL)
                || matches!(h.fiil_once, EkId::Abl | EkId::Dat | EkId::Ins | EkId::Loc)
        }
        GuardId::AorPartNeg => (h.meta & META_AORPART_NEG) != 0,
    }
}
