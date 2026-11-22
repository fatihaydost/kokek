//! Ek dizilişi (morfotaktik): `.rodata` üzerinde statik CSR geçiş tablosu, `PronounMask(u64)`
//! koruyucuları ve çift yönlü (`analyze` + `generate`) durum makinesi.

pub(crate) mod guards;
pub(crate) mod state;
pub(crate) mod table;
pub(crate) mod transition;

pub use state::{
    Durum, EkId, I_ABLE, I_ABLE_PASTPART, I_ADJ, I_AGT, I_AORPART, I_ASIF, I_DIM, I_FUTPART,
    I_INF1, I_INF2, I_INF3, I_JUSTLIKE, I_LY, I_NARRPART, I_NESS, I_PASTPART, I_PRESPART,
    I_RELATED, I_WITH, I_WITHOUT, MorphemeId, STATE_COUNT,
};
pub(crate) use transition::derived_pos_step;
pub use transition::{Analysis, Morpheme};

use crate::lexicon::{FiilGovde, Kok, KokRef, Pos, PronounKind};

use Durum::*;

pub type Gecis = (&'static str, &'static str, Durum);

/// Kelime bu durumda bitebilir mi.
#[inline(always)]
pub fn bitebilir(d: Durum) -> bool {
    table::state_meta(d).is_terminal()
}

/// Kökün başlangıç durumu.
pub fn baslangic(k: &Kok, degisik_zamir: bool, bilesik_govde: bool, fiil: FiilGovde) -> Durum {
    baslangic_ref(
        KokRef::from_kok(k, true),
        degisik_zamir,
        bilesik_govde,
        fiil,
    )
}

pub(crate) fn baslangic_ref(
    k: KokRef<'_>,
    degisik_zamir: bool,
    bilesik_govde: bool,
    fiil: FiilGovde,
) -> Durum {
    match fiil {
        FiilGovde::Yok => {}
        FiilGovde::Kok => return FKok,
        FiilGovde::Iyor => return FKokIyor,
        FiilGovde::DusmeAsil => return FKokPasssiz,
        FiilGovde::DusmeDegisik => return FKokKavr,
        FiilGovde::DeYe => return FDeYe,
        FiilGovde::DiYi => return FDiYi,
        FiilGovde::Imek => return IKok,
        FiilGovde::Degil => return FDegil,
        FiilGovde::UnluDusmus => return LvdKok,
    }
    // Zemberek getRootState: özel isim önce gelir, sahte gövdesi de olağan özel isim gibi çekilir.
    if bilesik_govde {
        return match k.tur {
            Pos::ProperNoun => Kok,
            // Zemberek getRootState: sıfatın sahte gövdesi tam sıfat (elyazması → elyaz).
            Pos::Adjective => SKok,
            _ => BilesikKok,
        };
    }
    match (k.tur, degisik_zamir) {
        (Pos::Pronoun(PronounKind::Personal), true) => ZKisiDegisik,
        (Pos::Pronoun(_), true) => ZMiktarDegisik,
        (Pos::Pronoun(PronounKind::Personal), false) => ZKisi,
        (Pos::Pronoun(PronounKind::Demonstrative), false) => ZIsaret,
        (Pos::Pronoun(PronounKind::Quantifier | PronounKind::Other), false) => ZMiktar,
        (Pos::Pronoun(PronounKind::Question), false) => ZSoru,
        (Pos::Pronoun(PronounKind::Reflexive), false) => ZDonus,
        (Pos::Adjective, _) => SKok,
        (Pos::Numeral, _) => SayiKok,
        (Pos::Adverb, _) if matches!(k.kok, "öyle" | "böyle" | "şöyle") => ZarfFiil,
        (Pos::Postposition, _) => EKok,
        (Pos::Question, _) => QKok,
        (
            Pos::Adverb | Pos::Conjunction | Pos::Interjection | Pos::Determiner | Pos::Duplicator,
            _,
        ) => Eksiz,
        _ => Kok,
    }
}

/// Arama sırasında taşınan, Zemberek koşullarının baktığı geçmiş (geriye dönük uyumlu görünüm).
#[derive(Clone, Copy, Debug, Default)]
pub struct Gecmis {
    pub bos: bool,
    pub sifatli: bool,
    pub son_rel: bool,
    pub bilesik_govde: bool,
    pub kuyruk: bool,
    pub son_ek: &'static str,
    pub cogul_grup: bool,
    pub zamir_p: &'static str,
    pub zamir_fiil: bool,
    pub fiil_once: &'static str,
    pub kopula_yasak: bool,
    pub rivayet: bool,
    pub fiilde: bool,
    pub fiil_bas: usize,
    pub son_unlu: bool,
    pub son_turetme: &'static str,
    pub edilgen: bool,
    pub f_zaman: &'static str,
    pub f_durum: Durum,
    pub f_kosul: bool,
    pub imek_gecmis: bool,
    pub grup_bos: bool,
    pub icerir: u32,
    pub sifattan_isim: bool,
    pub bos_sifat_isim_gecti: bool,
    pub su_tekil: bool,
    pub cogul_hemen: bool,
    pub tur_son: &'static str,
    pub tur_onceki: &'static str,
}

/// Ekin yol bitini verir (yoksa 0).
#[inline]
pub fn ek_biti(kimlik: &str) -> u32 {
    EkId::from_name(kimlik).map_or(0, EkId::bit)
}

/// Yeni türetme grubu başlatan ek kimliği (sıfır türetme hariç).
#[inline]
pub fn turetme_eki(kimlik: &str) -> bool {
    EkId::from_name(kimlik).is_some_and(EkId::is_derivation)
}

/// Grup başlatan (türetme) geçiş mi: yeni grubun yüzeyi boş başlar.
#[inline]
pub fn turetme_mi(kimlik: &str, d: Durum, sonraki: Durum) -> bool {
    turetme_eki(kimlik)
        || (kimlik.is_empty()
            && (((d == SKok || d == SayiKok) && sonraki == Kok)
                || matches!(sonraki, NFiil | PFiil)))
}

/// `d` durumunun geçişlerini statik CSR tablosundan değerlendirip `cikti`ya yazar (önce temizler).
pub fn gecisler(d: Durum, k: &Kok, h: Gecmis, cikti: &mut Vec<Gecis>) {
    let kref = KokRef::from_kok(k, true);
    let ch = guards::History::from_gecmis(kref, h);
    cikti.clear();
    for &edge in table::state_edges(d) {
        if edge.requires_tail() && !h.kuyruk {
            continue;
        }
        if edge.guard == guards::GuardId::Always || guards::eval_guard(edge.guard, kref, ch) {
            cikti.push((edge.morpheme.as_str(), edge.pattern(), edge.next));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csr_table_layout_and_pronoun_bits_are_valid() {
        assert_eq!(std::mem::size_of::<table::StateMeta>(), 4);
        assert_eq!(std::mem::size_of::<table::Edge>(), 8);
        assert_eq!(std::mem::size_of::<guards::History>(), 16);
        assert_eq!(table::STATES.len(), STATE_COUNT);
        assert_eq!(table::TRANSITIONS.len(), table::TOTAL_EDGES);
        const {
            assert!(table::TOTAL_EDGES > 500 && table::TOTAL_EDGES < 1024);
        }

        let mut seen = 0u64;
        for (i, &name) in guards::PRONOUN_ROOTS.iter().enumerate() {
            let (pos, root) = if name == "o.d" {
                (Pos::Pronoun(PronounKind::Demonstrative), "o")
            } else {
                (Pos::Pronoun(PronounKind::Personal), name)
            };
            let bit = guards::pronoun_bit(pos, root);
            assert_eq!(bit as usize, i, "bit index mismatch for {name}");
            assert_eq!(seen & (1u64 << bit), 0, "duplicate pronoun bit for {name}");
            seen |= 1u64 << bit;
        }
        assert_eq!(seen.count_ones(), 34);
        assert_eq!(
            guards::pronoun_bit(Pos::Pronoun(PronounKind::Other), "bazı"),
            guards::NO_PRONOUN
        );
        assert_eq!(guards::pronoun_bit(Pos::Noun, "ben"), guards::NO_PRONOUN);
    }

    #[test]
    fn ek_id_roundtrip_and_zero_table_consistency() {
        assert_eq!(table::PATTERNS[table::PAT_EMPTY as usize], "");
        for &edge in &table::TRANSITIONS {
            let name = edge.morpheme.as_str();
            assert_eq!(EkId::from_name(name), Some(edge.morpheme));
            assert!(!edge.pattern().is_empty() || edge.pattern_id == table::PAT_EMPTY);
        }
    }
}
