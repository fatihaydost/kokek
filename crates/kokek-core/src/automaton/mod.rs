//! Ek dizilişi (morfotaktik): durumlar ve kök koşullu geçişler.
//!
//! Zemberek `TurkishMorphotactics`'ten isim, `-ki` (Rel) ve zamir bölümleri. Uyum ve
//! agreement durumları (A3sg, Pnon gibi boş ekler) yüzeyde görünmediği için birleştirildi;
//! koşullar Zemberek'teki kök listeleriyle aynıdır.

pub(crate) mod transition;

pub use transition::{Analiz, Ek};
pub(crate) use transition::{ek_son_turu, gecis_ilerlet};

use crate::lexicon::{FiilGovde, Kok, KokRef, Tur, ZamirTur};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Durum {
    // İsim (Zemberek noun_S, a3sg_S, a3pl_S, pnon_S, p1sg_S…, p3sg_S)
    #[default]
    Kok,
    Tekil,
    Cogul,
    Pnon,
    /// 1. ve 2. kişi iyeliği.
    Iyelik,
    /// 3. kişi iyeliği: haller n'li.
    Iyelik3,
    Hal,
    /// Bulunma: ardından `-ki` gelebilir (evde-ki).
    HalLoc,
    /// İlgi: ardından `-ki` zamir yapar (masanın-ki).
    HalGen,
    /// Sıfat (Zemberek adjectiveRoot_ST): sıfat kökü ya da `-ki`, `-lI`, `-sIz` gibi türetmeden sonra.
    SKok,
    /// Bileşik ismin yalın, bitemeyen hali (Zemberek nom_S): yalnız türetme (zeytinyağ-lı).
    PnonBilesik,
    /// İlgi + `-ki` → zamir (masanınki-ler-i).
    RelZamir,
    RelZamirCogul,
    /// Bileşik ismin iyeliksiz gövdesi (baştaç-).
    BilesikKok,
    BilesikCogul,
    // Zamir
    ZKisi,
    ZKisiDegisik,
    ZIsaret,
    ZMiktar,
    ZMiktarDegisik,
    ZMiktar3Tekil,
    ZMiktar3Cogul,
    ZMiktar1Cogul,
    ZMiktar2Cogul,
    ZSoru,
    ZSoru3Tekil,
    ZSoru3Cogul,
    ZDonus,
    ZPnon,
    ZP1sg,
    ZP2sg,
    ZP3sg,
    ZP1pl,
    ZP2pl,
    ZP3pl,
    ZHal,
    ZHalLoc,
    ZHalGen,
    // Ek-fiil (Zemberek nVerb_S…; zamirde pvVerbRoot_S, kişi koşulları ayrı)
    NFiil,
    PFiil,
    NSimdiki,
    NGecmis,
    NRivayet,
    NSart,
    /// Kişi eki almış, bitebilir (A1sg… A3pl).
    NKisi,
    /// Şimdiki zamanda boş 3. tekil: tek başına bitemez, `-DIr` ister (elma-dır).
    NA3sgBos,
    /// Geçmiş/rivayet/şartta boş 3. tekil (elmaydı).
    NA3sgSon,
    NKop,
    NKopA3pl,
    /// `+yken`, `-cAsInA`: zarfa dönen son ek.
    NZarf,
    // Fiil (Zemberek connectVerbs; isim-fiil, sıfat-fiil, ulaç ve birleşik fiiller yok)
    FKok,
    FKokPasssiz,
    FKokKavr,
    FKokIyor,
    FDeYe,
    FDiYi,
    FImp,
    FImpYe,
    FImpYi,
    FNeg,
    FNegProg,
    FUnableProg,
    FAbleNeg,
    FProg1,
    FProg2,
    FAor,
    FAorNeg,
    FAorNegBos,
    FPast,
    FNarr,
    FFut,
    FOpt,
    FDesr,
    FNeces,
    FCond,
    FPastAfter,
    FNarrAfter,
    FA1sg,
    FA2sg,
    FA3sg,
    FA1pl,
    FA2pl,
    FA3pl,
    FCopA3pl,
    FCop,
    /// Kişiden sonra gelen ve sonu olan ek (yapar-lar-dı, geldi-m-se).
    FSon,
    // imek (i-di, i-miş, i-se)
    IKok,
    IPast,
    INarr,
    ICond,
    IKisi,
    IA3sg,
    ICop,
    FDegil,
    // Fiilden türetme hedefleri
    /// -mAk isim-fiili (Zemberek nounInf1Root_S): yalnız yalın, -tAn, -tA, -lA.
    Inf1Pnon,
    /// -mAcA (nounActOfRoot_S).
    ActOfKok,
    ActOfPnon,
    /// Sıfat-fiil sıfatı, iyelik alabilir (adjAfterVerb_S: -DIk, -yAcAk).
    SFiilS,
    /// Sıfat-fiil sıfatı, terminal (adjAfterVerb_ST: -yIcI, -Ir, -yAn, -yAsI, -mAz).
    SFiil,
    /// Sıfat-fiilin iyelikli hali (aP1sg_ST…), bitmiş.
    SFiilIyelik,
    /// -yIncA (advNounRoot_ST): zarf, ardından yalnız yönelme (gelince-ye).
    ZarfIsim,
    /// su / akarsu tekil (Zemberek a3sgSu_S): suyu, suyun.
    SuTekil,
    /// -yAcAk, -yAn, -yAsI'dan sonra: isme yalnız ardında ek varsa (Zemberek HAS_TAIL).
    FutPartAra,
    PresPartAra,
    FeelLikeAra,
    /// Son ünlüsü düşmüş gövde (nounLastVowelDropRoot_S, a3sg/a3pl/pNonLastVowelDrop_S).
    LvdKok,
    LvdTekil,
    LvdPnon,
    // Kapalı sınıflar
    /// Sayı kökü (numeralRoot_ST).
    SayiKok,
    /// Eksiz kök: bağlaç, ünlem, belirleyici, ikileme, zarf (…Root_ST).
    Eksiz,
    /// öyle/böyle/şöyle (advForVerbDeriv_ST): ek-fiil alır.
    ZarfFiil,
    /// Edat kökü (postpRoot_ST): ek-fiil alır; gibi/sonra isim gibi çekilir (po2n*).
    EKok,
    PoKok,
    PoA3sg,
    PoA3pl,
    PoP3sg,
    PoPnon,
    /// gibi-m-e, gibi-n-e, gibi-miz-e, gibi-niz-e: yalnız yönelme.
    PoP1,
    PoHal,
    /// Soru eki (questionRoot_S ve q*).
    QKok,
    QSimdiki,
    QGecmis,
    QRivayet,
    /// 1./2. kişi, ardından -DIr gelebilir.
    QKisi,
    /// Geçmişten sonra kişi: -DIr yok (mı-ydı-m-dır olmaz).
    QKisiG,
    QA3sg,
    QA3sgG,
    QKopA3pl,
    QSon,
}

use Durum::*;

pub type Gecis = (&'static str, &'static str, Durum);

/// Bir durumun geçişleri; aramanın her derinliği kendi `Vec`ini yeniden kullanır
/// (her adımda dizi kurup kopyalamamak için).
pub struct Liste<'a>(&'a mut Vec<Gecis>);

impl Liste<'_> {
    fn push(&mut self, g: Gecis) {
        self.0.push(g);
    }

    fn extend(&mut self, gs: impl IntoIterator<Item = Gecis>) {
        self.0.extend(gs);
    }
}

/// Kelime bu durumda bitebilir mi.
pub fn bitebilir(d: Durum) -> bool {
    !matches!(
        d,
        Kok | Tekil
            | SuTekil
            | Cogul
            | BilesikKok
            | BilesikCogul
            | PnonBilesik
            | ZKisi
            | ZKisiDegisik
            | ZIsaret
            | ZMiktar
            | ZMiktarDegisik
            | ZMiktar3Tekil
            | ZMiktar3Cogul
            | ZMiktar1Cogul
            | ZMiktar2Cogul
            | ZSoru
            | ZSoru3Tekil
            | ZSoru3Cogul
            | ZDonus
            | NFiil
            | PFiil
            | NSimdiki
            | NGecmis
            | NRivayet
            | NSart
            | NA3sgBos
            | NKopA3pl
            | FKok
            | FKokPasssiz
            | FKokKavr
            | FKokIyor
            | FDeYe
            | FDiYi
            | FImp
            | FImpYe
            | FImpYi
            | FNeg
            | FNegProg
            | FUnableProg
            | FAbleNeg
            | FProg1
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
            | FCopA3pl
            | IKok
            | ActOfKok
            | SFiilS
            | FutPartAra
            | PresPartAra
            | FeelLikeAra
            | IPast
            | INarr
            | ICond
            | FDegil
            | LvdKok
            | LvdTekil
            | LvdPnon
            | PoKok
            | PoA3sg
            | PoA3pl
            | PoP3sg
            | PoPnon
            | PoP1
            | QKok
            | QSimdiki
            | QGecmis
            | QRivayet
            | QKopA3pl
    )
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
            Tur::OzelIsim => Kok,
            // Zemberek getRootState: sıfatın sahte gövdesi tam sıfat (elyazması → elyaz).
            Tur::Sifat => SKok,
            _ => BilesikKok,
        };
    }
    match (k.tur, degisik_zamir) {
        (Tur::Zamir(ZamirTur::Kisi), true) => ZKisiDegisik,
        (Tur::Zamir(_), true) => ZMiktarDegisik,
        (Tur::Zamir(ZamirTur::Kisi), false) => ZKisi,
        (Tur::Zamir(ZamirTur::Isaret), false) => ZIsaret,
        (Tur::Zamir(ZamirTur::Miktar | ZamirTur::Diger), false) => ZMiktar,
        (Tur::Zamir(ZamirTur::Soru), false) => ZSoru,
        (Tur::Zamir(ZamirTur::Donus), false) => ZDonus,
        (Tur::Sifat, _) => SKok,
        (Tur::Sayi, _) => SayiKok,
        (Tur::Zarf, _) if matches!(k.kok, "öyle" | "böyle" | "şöyle") => ZarfFiil,
        (Tur::Edat, _) => EKok,
        (Tur::Soru, _) => QKok,
        (Tur::Zarf | Tur::Baglac | Tur::Unlem | Tur::Belirleyici | Tur::Ikileme, _) => Eksiz,
        _ => Kok,
    }
}

/// Zemberek'teki kök adları; `o` kişi zamiri, `o.d` işaret zamiri.
fn kok_adi<'a>(k: KokRef<'a>) -> &'a str {
    match (k.tur, k.kok) {
        (Tur::Zamir(ZamirTur::Isaret), "o") => "o.d",
        (Tur::Zamir(ZamirTur::Diger), _) => "",
        (Tur::Zamir(_), s) => s,
        _ => "",
    }
}

/// `-ki` zamirinden sonraki haller (Zemberek `pPnonRel_S`).
const HALLER_REL: [Gecis; 6] = [
    ("Dat", "+nA", ZHal),
    ("Acc", "+nI", ZHal),
    ("Abl", "+ndAn", ZHal),
    ("Loc", "+ndA", ZHalLoc),
    ("Ins", "+ylA", ZHal),
    ("Gen", "+nIn", ZHalGen),
];

/// Arama sırasında taşınan, Zemberek koşullarının baktığı geçmiş.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gecmis {
    /// Henüz yüzeyde ek yok (Zemberek `CURRENT_GROUP_EMPTY`, yaklaşık).
    pub bos: bool,
    /// `-ki` ile sıfat olup isme dönmüş (Zemberek `ContainsMorpheme(adj)`).
    pub sifatli: bool,
    /// Son ek `-ki` (Zemberek `notRelRepetition`: evdeki-de-ki yok).
    pub son_rel: bool,
    /// Bileşik ismin sahte gövdesinden başlandı; Zemberek'te bu kök `CompoundP3sg` taşımaz.
    pub bilesik_govde: bool,
    /// Ardında okunacak harf var (Zemberek `HAS_TAIL`: isimden fiile geçiş yalnız ek varsa).
    pub kuyruk: bool,
    /// Son yüzeyli ekin kimliği.
    pub son_ek: &'static str,
    /// İçinde bulunulan isim grubunda çoğul durumundan geçildi (Zemberek `a3pl_S`).
    pub cogul_grup: bool,
    /// Zamirde geçilen iyelik durumu (`P1sg`…), kişi koşulları için.
    pub zamir_p: &'static str,
    /// Ek-fiil zamirden başladı.
    pub zamir_fiil: bool,
    /// Fiile geçmeden önceki son ek (elma-m + ım yok: P1sg + Nom).
    pub fiil_once: &'static str,
    /// Fiil kısmında geçmiş, şart ya da `-DIr` var (Zemberek `rejectNoCopula`).
    pub kopula_yasak: bool,
    /// Fiil kısmının zaman eki rivayet (`-cAsInA` koşulu).
    pub rivayet: bool,
    /// Ek-fiile geçildi; `fiil_bas` yoldaki ilk fiil ekinin sırası.
    pub fiilde: bool,
    pub fiil_bas: usize,
    // Fiil çekimi koşulları
    /// Son harf ünlü (Zemberek `LastLetterVowel`).
    pub son_unlu: bool,
    /// Son türetme: `CausT`, `CausTir`, `Pass`, `Able` (Zemberek `LastDerivationIs`).
    pub son_turetme: &'static str,
    /// Edilgen alındı (Zemberek `ContainsMorpheme(pass)`).
    pub edilgen: bool,
    /// Kişiden önceki zaman eki (Zemberek `PreviousMorphemeIs`): Prog1, Aor, Past…
    pub f_zaman: &'static str,
    /// Kişiden önceki zaman durumu (Zemberek `PreviousStateIsAny`).
    pub f_durum: Durum,
    /// Şart ya da dilek alındı (Zemberek `ContainsMorpheme(cond, desr)`).
    pub f_kosul: bool,
    /// imek'te geçmiş alındı (i-di-m-dir yok).
    pub imek_gecmis: bool,
    /// Son türetmeden (ya da kökten) beri yüzeyde ek yok (Zemberek `NoSurfaceAfterDerivation`,
    /// `CURRENT_GROUP_EMPTY`).
    pub grup_bos: bool,
    /// Yolda geçen morfemler (Zemberek `ContainsMorpheme`), `ICERIR_*` bitleri.
    pub icerir: u32,
    /// İsim grubu sıfattan sıfır türetmeyle başladı (Zemberek `adj zero noun …` dizisi).
    pub sifattan_isim: bool,
    /// Yolda bir kez `adj zero noun a3sg pnon nom` dizisi geçti (Zemberek `emptyAdjNounSeq`,
    /// yolun herhangi bir yerinde): ardından `-lIk` yok (ulu-sal-cı-lık yok).
    pub bos_sifat_isim_gecti: bool,
    /// İyeliksiz yalına su/akarsu tekilinden gelindi: ilgi `yIn` (suyun), `+nIn` değil.
    pub su_tekil: bool,
    /// İyelik durumuna doğrudan çoğuldan gelindi (Zemberek `equCond`: prviousMorphemeIs(a3pl)).
    pub cogul_hemen: bool,
    /// Bu grubu ve bir önceki grubu başlatan türetme (`Zero` boş türetme).
    pub tur_son: &'static str,
    pub tur_onceki: &'static str,
}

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

/// Ekin yol bitini verir (yoksa 0).
pub fn ek_biti(kimlik: &str) -> u32 {
    match kimlik {
        "Agt" => I_AGT,
        "Ness" => I_NESS,
        "With" => I_WITH,
        "Without" => I_WITHOUT,
        "JustLike" => I_JUSTLIKE,
        "Related" => I_RELATED,
        "AsIf" => I_ASIF,
        "Ly" => I_LY,
        "Dim" => I_DIM,
        "Inf1" => I_INF1,
        "Inf2" => I_INF2,
        "Inf3" => I_INF3,
        "PastPart" => I_PASTPART,
        "FutPart" => I_FUTPART,
        "PresPart" => I_PRESPART,
        "NarrPart" => I_NARRPART,
        "Able" => I_ABLE,
        "AorPart" => I_AORPART,
        _ => 0,
    }
}

/// Grup başlatan (türetme) geçiş mi: yeni grubun yüzeyi boş başlar.
pub fn turetme_mi(kimlik: &str, d: Durum, sonraki: Durum) -> bool {
    turetme_eki(kimlik)
        || (kimlik.is_empty()
            && (((d == SKok || d == SayiKok) && sonraki == Kok)
                || matches!(sonraki, NFiil | PFiil)))
}

/// Yeni türetme grubu başlatan ek kimliği (sıfır türetme hariç).
pub fn turetme_eki(kimlik: &str) -> bool {
    matches!(
        kimlik,
        "Inf1"
            | "Inf2"
            | "Inf3"
            | "ActOf"
            | "PastPart"
            | "FutPart"
            | "NarrPart"
            | "AorPart"
            | "PresPart"
            | "FeelLike"
            | "NotState"
            | "When"
            | "SinceDoingSo"
            | "ByDoingSo"
            | "Adamantly"
            | "AfterDoingSo"
            | "WithoutBeingAbleToHaveDoneSo"
            | "AsLongAs"
            | "WithoutHavingDoneSo"
            | "EverSince"
            | "Repeat"
            | "Almost"
            | "Hastily"
            | "Stay"
            | "Start"
            | "Rel"
            | "Dim"
            | "Ness"
            | "Agt"
            | "With"
            | "Without"
            | "JustLike"
            | "Related"
            | "Become"
            | "Acquire"
            | "Ly"
            | "AsIf"
            | "Caus"
            | "Pass"
            | "Able"
            | "Unable"
            | "While"
    )
}

/// Yalın isimden türetmeler (Zemberek nom_ST). `bilesik_nom`: bileşik gövdenin nom_S'si.
/// `pnon`: iyeliksiz yalın (Zemberek pnon_S → nom_ST); `emptyAdjNounSeq` yalnız orada tutar.
fn isim_turetmeleri(k: KokRef<'_>, h: Gecmis, g: &mut Liste<'_>, bilesik_nom: bool, pnon: bool) {
    let kis = k.tur == Tur::Kisaltma;
    let var = |b: u32| h.icerir & b != 0;
    if bilesik_nom {
        // Zemberek nom_S: koşulları gevşek (zeytinyağ-lı, -sız, -lık, -cı, -msı, -cık).
        g.push(("Become", "lAş", FKok));
        g.push(("Acquire", "lAn", FKok));
        if !var(I_WITH | I_WITHOUT) {
            g.push(("With", "lI", SKok));
            g.push(("Without", "sIz", SKok));
        }
        if !var(I_NESS) {
            g.push(("Ness", "lI~k", Kok));
            g.push(("Ness", "lI!ğ", Kok));
        }
        if !var(I_AGT) {
            g.push(("Agt", "CI", Kok));
        }
        if !var(I_JUSTLIKE) {
            g.push(("JustLike", "+msI", SKok));
        }
        if h.bos && !var(I_DIM) {
            g.push(("Dim", "CI~k", Kok));
            g.push(("Dim", "CI!ğ", Kok));
        }
        if h.bos {
            g.push(("Dim", "cAğIz", Kok));
        }
        return;
    }
    if h.bos && !kis {
        g.push(("Dim", "CI~k", Kok));
        g.push(("Dim", "CI!ğ", Kok));
        g.push(("Dim", "cAğIz", Kok));
    }
    if !h.grup_bos {
        return;
    }
    // adj zero noun a3sg pnon nom: sıfattan boş isme -lIk yok (sıfat yolundan gelir).
    let bos_sifat_isim = (pnon && h.sifattan_isim && !h.cogul_grup) || h.bos_sifat_isim_gecti;
    if !var(I_NESS) && !bos_sifat_isim && !kis {
        g.push(("Ness", "lI~k", Kok));
        g.push(("Ness", "lI!ğ", Kok));
    }
    if !var(I_ADJ | I_AGT) {
        g.push(("Agt", "CI", Kok));
    }
    if kis {
        return;
    }
    if !var(I_WITH | I_WITHOUT) {
        g.push(("With", "lI", SKok));
    }
    if !var(I_WITH | I_WITHOUT | I_INF1) {
        g.push(("Without", "sIz", SKok));
    }
    if !var(I_JUSTLIKE | I_FUTPART | I_PASTPART | I_PRESPART | I_ADJ) {
        g.push(("JustLike", "+msI", SKok));
        if !h.son_unlu {
            g.push(("JustLike", "ImsI", SKok));
        }
    }
    if !var(I_WITH | I_WITHOUT | I_RELATED) {
        g.push(("Related", "sAl", SKok));
    }
    if !var(I_ADJ | I_INF1 | I_INF2 | I_INF3 | I_PASTPART | I_FUTPART) {
        g.push(("Become", "lAş", FKok));
        g.push(("Acquire", "lAn", FKok));
    }
}

/// Fiil çekimi geçişleri (Zemberek `connectVerbs`, `connectImek`).
fn fiil_gecisleri(d: Durum, k: KokRef<'_>, h: Gecmis, g: &mut Liste<'_>) {
    // Kişi ekleri: (A1sg, A2sg, A1pl, A2pl, A3pl) kalıpları, A3sg boş.
    let kisiler = |g: &mut Liste<'_>,
                   k1: &'static str,
                   k2: &'static str,
                   c1: &'static str,
                   c2: &'static str,
                   c3: &'static str| {
        g.push(("A1sg", k1, FA1sg));
        g.push(("A2sg", k2, FA2sg));
        g.push(("", "", FA3sg));
        g.push(("A1pl", c1, FA1pl));
        g.push(("A2pl", c2, FA2pl));
        g.push(("A3pl", c3, FA3pl));
    };
    let kopula_zaman = matches!(
        h.f_zaman,
        "Prog1" | "Prog2" | "Neces" | "Fut" | "Narr" | "Aor"
    );
    match d {
        FKok | FKokPasssiz => {
            let st = h.son_turetme;
            g.push(("", "", FImp));
            if (k.oz.ettirgen_t || st == "CausTir") && !matches!(st, "CausT" | "Pass" | "Able") {
                g.push(("Caus", "t", FKok));
            }
            if !h.son_unlu && !matches!(st, "CausTir" | "Pass" | "Able") {
                g.push(("Caus", "DIr", FKok));
            }
            if !h.son_unlu {
                g.push(("Prog1", "Iyor", FProg1));
            }
            g.push(("Prog2", "mAktA", FProg2));
            if k.oz.aorist_i || !h.bos {
                g.push(("Aor", "Ir", FAor));
            }
            if k.oz.aorist_a && h.bos {
                g.push(("Aor", "Ar", FAor));
            }
            if h.son_ek != "Able" {
                g.push(("Neg", "mA", FNeg));
                g.push(("Unable", "+yAmA", FNeg));
            }
            g.push(("Neg", "m", FNegProg));
            if st != "Able" {
                g.push(("Able", "+yAbil", FKok));
            }
            g.push(("Unable", "+yAm", FUnableProg));
            if d == FKok {
                if k.oz.edilgen_in && !h.edilgen {
                    g.push(("Pass", "In", FKok));
                    g.push(("Pass", "InIl", FKok));
                }
                let caus_hemen = h.son_ek == "Caus";
                if caus_hemen || (!k.oz.edilgen_in && !h.edilgen) {
                    g.push(("Pass", "+nIl", FKok));
                }
            }
            g.push(("Past", "DI", FPast));
            g.push(("Narr", "mIş", FNarr));
            g.push(("Fut", "+yAcA~k", FFut));
            g.push(("Fut", "+yAcA!ğ", FFut));
            g.push(("Opt", "+yA", FOpt));
            g.push(("Desr", "sA", FDesr));
            g.push(("Neces", "mAlI", FNeces));
            // ---- Fiilden türetme (isim-fiil, sıfat-fiil, ulaç, birleşik fiil)
            let coklu = !matches!(
                h.son_ek,
                "EverSince" | "Repeat" | "Almost" | "Hastily" | "Stay" | "Start"
            );
            g.push(("Inf1", "mA~k", Inf1Pnon));
            g.push(("Inf2", "mA", Kok));
            g.push(("Inf3", "+yIş", Kok));
            g.push(("Agt", "+yIcI", Kok));
            g.push(("Agt", "+yIcI", SFiil));
            g.push(("ActOf", "mAcA", ActOfKok));
            for t in ["DI~k", "DI!ğ"] {
                g.push(("PastPart", t, Kok));
                g.push(("PastPart", t, SFiilS));
            }
            g.push(("FutPart", "+yAcA~k", FutPartAra));
            g.push(("FutPart", "+yAcA!ğ", FutPartAra));
            g.push(("NarrPart", "mIş", SKok));
            if k.oz.aorist_i || !h.bos {
                g.push(("AorPart", "Ir", SFiil));
            }
            if k.oz.aorist_a && h.bos {
                g.push(("AorPart", "Ar", SFiil));
            }
            g.push(("PresPart", "+yAn", PresPartAra));
            g.push(("FeelLike", "+yAsI", FeelLikeAra));
            g.push(("NotState", "mAzlI~k", Kok));
            g.push(("NotState", "mAzlI!ğ", Kok));
            if coklu {
                g.push(("EverSince", "+yAgel", FKok));
                g.push(("Repeat", "+yAdur", FKok));
                g.push(("Repeat", "+yAgör", FKok));
                g.push(("Almost", "+yAyaz", FKok));
                g.push(("Hastily", "+yIver", FKok));
                g.push(("Stay", "+yAkal", FKok));
                g.push(("Start", "+yAkoy", FKok));
            }
            g.push(("When", "+yIncA", ZarfIsim));
            g.push(("SinceDoingSo", "+yAlI", NZarf));
            g.push(("ByDoingSo", "+yArAk", NZarf));
            g.push(("Adamantly", "+yAsIyA", NZarf));
            g.push(("AfterDoingSo", "+yIp", NZarf));
            g.push(("WithoutBeingAbleToHaveDoneSo", "+yAmAdAn", NZarf));
            g.push(("AsLongAs", "DIkçA", NZarf));
            g.push(("WithoutHavingDoneSo", "mAdAn", NZarf));
            g.push(("WithoutHavingDoneSo", "mAksIzIn", NZarf));
        }
        FKokKavr => g.push(("Pass", "Il", FKok)),
        FKokIyor => g.push(("Prog1", "Iyor", FProg1)),
        FDiYi => {
            g.push(("Fut", "yece~k", FFut));
            g.push(("Fut", "yece!ğ", FFut));
            g.push(("Prog1", "yor", FProg1));
            g.push(("Able", "yebil", FKok));
            g.push(("Able", "ye", FAbleNeg));
            g.push(("Opt", "ye", FOpt));
            // Zemberek'te `meli` koşulsuz: di-meli, yi-meli de kabul edilir.
            g.push(("Neces", "meli", FNeces));
            let coklu = !matches!(
                h.son_ek,
                "EverSince" | "Repeat" | "Almost" | "Hastily" | "Stay" | "Start"
            );
            g.push(("FutPart", "yece~k", FutPartAra));
            g.push(("FutPart", "yece!ğ", FutPartAra));
            g.push(("PresPart", "yen", PresPartAra));
            if coklu {
                g.push(("EverSince", "yegel", FKok));
                g.push(("Repeat", "yedur", FKok));
                g.push(("Repeat", "yegör", FKok));
                g.push(("Almost", "yeyaz", FKok));
                g.push(("Start", "yekoy", FKok));
                g.push(("Hastily", "yiver", FKok));
            }
            g.push(("SinceDoingSo", "yeli", NZarf));
            g.push(("ByDoingSo", "yerek", NZarf));
            g.push(("FeelLike", "yesi", FeelLikeAra));
            g.push(("WithoutBeingAbleToHaveDoneSo", "yemeden", NZarf));
            // Zemberek'te -yIp dar gövdeye bağlanır: di-yip, yi-yip.
            g.push(("AfterDoingSo", "yip", NZarf));
            if k.kok == "ye" {
                g.push(("Inf3", "yiş", Kok));
            }
            // vDeYeRoot_S'te koşulsuz olanlar: iki gövdeye de bağlanır.
            g.push(("AsLongAs", "dikçe", NZarf));
            g.push(("WithoutHavingDoneSo", "meden", NZarf));
            g.push(("WithoutHavingDoneSo", "meksizin", NZarf));
            g.push(("NotState", "mezli~k", Kok));
            g.push(("NotState", "mezli!ğ", Kok));

            if k.kok == "ye" {
                g.push(("", "", FImpYi));
            }
        }
        FDeYe => {
            g.push(("Caus", "dir", FKok));
            g.push(("Pass", "n", FKok));
            g.push(("Pass", "nil", FKok));
            g.push(("Past", "di", FPast));
            g.push(("Narr", "miş", FNarr));
            g.push(("Aor", "r", FAor));
            g.push(("Neg", "me", FNeg));
            g.push(("Neg", "m", FNegProg));
            g.push(("Prog2", "mekte", FProg2));
            g.push(("Desr", "se", FDesr));
            g.push(("Neces", "meli", FNeces));
            for t in ["di~k", "di!ğ"] {
                g.push(("PastPart", t, Kok));
                g.push(("PastPart", t, SFiilS));
            }
            g.push(("NarrPart", "miş", SKok));
            g.push(("Inf1", "mek", Inf1Pnon));
            g.push(("Inf2", "me", Kok));
            if k.kok == "de" {
                g.push(("Inf3", "yiş", Kok));
            }
            // vDeYeRoot_S'te koşulsuz olanlar: iki gövdeye de bağlanır.
            g.push(("AsLongAs", "dikçe", NZarf));
            g.push(("WithoutHavingDoneSo", "meden", NZarf));
            g.push(("WithoutHavingDoneSo", "meksizin", NZarf));
            g.push(("NotState", "mezli~k", Kok));
            g.push(("NotState", "mezli!ğ", Kok));
            g.push(("", "", if k.kok == "de" { FImp } else { FImpYe }));
        }
        FImp => {
            g.push(("", "", FA2sg));
            g.push(("A2sg", "sAnA", FA2sg));
            g.push(("A3sg", "sIn", FA3sg));
            g.push(("A2pl", "+yIn", FA2pl));
            g.push(("A2pl", "+yInIz", FA2pl));
            g.push(("A2pl", "sAnIzA", FA2pl));
            g.push(("A3pl", "sInlAr", FA3pl));
        }
        FImpYe => {
            g.push(("", "", FA2sg));
            g.push(("A2sg", "sene", FA2sg));
            g.push(("A3sg", "sin", FA3sg));
            g.push(("A2pl", "senize", FA2pl));
            g.push(("A3pl", "sinler", FA3pl));
        }
        FImpYi => {
            g.push(("A2pl", "yin", FA2pl));
            g.push(("A2pl", "yiniz", FA2pl));
        }
        FNeg => {
            g.push(("", "", FImp));
            g.push(("Past", "dI", FPast));
            g.push(("Fut", "yAcA~k", FFut));
            g.push(("Fut", "yAcA!ğ", FFut));
            g.push(("Narr", "mIş", FNarr));
            g.push(("Prog2", "mAktA", FProg2));
            g.push(("Opt", "yA", FOpt));
            g.push(("Desr", "sA", FDesr));
            g.push(("Neces", "mAlI", FNeces));
            g.push(("Aor", "z", FAorNeg));
            g.push(("", "", FAorNegBos));
            g.push(("Able", "yAbil", FKok));
            // Olumsuzdan türetme
            g.push(("Inf1", "mAk", Inf1Pnon));
            g.push(("Inf2", "mA", Kok));
            g.push(("Inf3", "yIş", Kok));
            g.push(("ActOf", "mAcA", ActOfKok));
            for t in ["dI~k", "dI!ğ"] {
                g.push(("PastPart", t, Kok));
                g.push(("PastPart", t, SFiilS));
            }
            g.push(("FutPart", "yAcA~k", FutPartAra));
            g.push(("FutPart", "yAcA!ğ", FutPartAra));
            g.push(("PresPart", "yAn", PresPartAra));
            g.push(("NarrPart", "mIş", SKok));
            g.push(("SinceDoingSo", "yAlI", NZarf));
            g.push(("ByDoingSo", "yArAk", NZarf));
            g.push(("Hastily", "yIver", FKok));
            g.push(("EverSince", "yAgör", FKok));
            g.push(("AfterDoingSo", "yIp", NZarf));
            g.push(("When", "yIncA", ZarfIsim));
            g.push(("AsLongAs", "dIkçA", NZarf));
            g.push(("NotState", "mAzlI~k", Kok));
            g.push(("NotState", "mAzlI!ğ", Kok));
            g.push(("FeelLike", "yAsI", FeelLikeAra));
            g.push(("AorPart", "z", SFiil));
        }
        FNegProg | FUnableProg => g.push(("Prog1", "Iyor", FProg1)),
        FAbleNeg => {
            g.push(("Neg", "mA", FNeg));
            g.push(("Neg", "m", FNegProg));
        }
        FProg1 => {
            kisiler(g, "um", "sun", "uz", "sunuz", "lar");
            g.push(("Cond", "sa", FCond));
            g.push(("Past", "du", FPastAfter));
            g.push(("Narr", "muş", FNarrAfter));
            g.push(("Cop", "dur", FCopA3pl));
            g.push(("While", "ken", NZarf));
        }
        FProg2 => {
            kisiler(g, "yIm", "sIn", "yIz", "sInIz", "lAr");
            g.push(("Cond", "ysA", FCond));
            g.push(("Past", "ydI", FPastAfter));
            g.push(("Narr", "ymIş", FNarrAfter));
            g.push(("Cop", "dIr", FCopA3pl));
            g.push(("While", "yken", NZarf));
        }
        FAor => {
            kisiler(g, "Im", "sIn", "Iz", "sInIz", "lAr");
            g.push(("Past", "dI", FPastAfter));
            g.push(("Narr", "mIş", FNarrAfter));
            g.push(("Cond", "sA", FCond));
            g.push(("Cop", "dIr", FCopA3pl));
            g.push(("While", "ken", NZarf));
        }
        FAorNeg => {
            g.push(("A2sg", "sIn", FA2sg));
            g.push(("", "", FA3sg));
            g.push(("A2pl", "sInIz", FA2pl));
            g.push(("A3pl", "lAr", FA3pl));
            g.push(("Past", "dI", FPastAfter));
            g.push(("Narr", "mIş", FNarrAfter));
            g.push(("Cond", "sA", FCond));
            g.push(("Cop", "dIr", FCopA3pl));
            g.push(("While", "ken", NZarf));
        }
        FAorNegBos => {
            g.push(("A1sg", "m", FA1sg));
            g.push(("A1pl", "yIz", FA1pl));
        }
        FCond | FPastAfter => kisiler(g, "m", "n", "k", "nIz", "lAr"),
        FPast => {
            kisiler(g, "m", "n", "k", "nIz", "lAr");
            g.push(("Cond", "ysA", FCond));
        }
        FNarr => {
            kisiler(g, "Im", "sIn", "Iz", "sInIz", "lAr");
            g.push(("Cond", "sA", FCond));
            g.push(("Past", "tI", FPastAfter));
            g.push(("Cop", "tIr", FCopA3pl));
            g.push(("While", "ken", NZarf));
            g.push(("Narr", "mIş", FNarrAfter));
        }
        FNarrAfter => {
            kisiler(g, "Im", "sIn", "Iz", "sInIz", "lAr");
            g.push(("While", "ken", NZarf));
            g.push(("Cop", "tIr", FCopA3pl));
        }
        FFut => {
            kisiler(g, "Im", "sIn", "Iz", "sInIz", "lAr");
            g.push(("Cond", "sA", FCond));
            g.push(("Past", "tI", FPastAfter));
            g.push(("Narr", "mIş", FNarrAfter));
            g.push(("Cop", "tIr", FCopA3pl));
            g.push(("While", "ken", NZarf));
        }
        FOpt => {
            kisiler(g, "yIm", "sIn", "lIm", "sInIz", "lAr");
            g.push(("Past", "ydI", FPastAfter));
            g.push(("Narr", "ymIş", FNarrAfter));
        }
        FDesr => {
            kisiler(g, "m", "n", "k", "nIz", "lAr");
            g.push(("Past", "ydI", FPastAfter));
            g.push(("Narr", "ymIş", FNarrAfter));
        }
        FNeces => {
            kisiler(g, "yIm", "sIn", "yIz", "sInIz", "lAr");
            g.push(("Past", "ydI", FPastAfter));
            g.push(("Cond", "ysA", FCond));
            g.push(("Narr", "ymIş", FNarrAfter));
            g.push(("Cop", "dIr", FCopA3pl));
            g.push(("While", "yken", NZarf));
        }
        FA3pl => {
            if !matches!(h.f_durum, FPastAfter | FNarrAfter | FCond) {
                g.push(("Past", "dI", FSon));
                g.push(("Narr", "mIş", FSon));
                g.push(("Cond", "sA", FSon));
            }
            if kopula_zaman {
                g.push(("Cop", "dIr", FCop));
                g.push(("While", "ken", NZarf));
            }
        }
        FA1sg | FA2sg | FA1pl | FA2pl => {
            if kopula_zaman {
                g.push(("Cop", "dIr", FCop));
            }
            // geldinse, geldikse (Zemberek vCondAfterPerson_ST)
            if h.f_zaman == "Past" && !h.f_kosul {
                g.push(("Cond", "sA", FSon));
            }
        }
        FA3sg => {
            if kopula_zaman {
                g.push(("Cop", "DIr", FCop));
            }
            if matches!(h.f_zaman, "Aor" | "Narr") {
                g.push(("AsIf", "CAsInA", NZarf));
            }
        }
        FCopA3pl => g.push(("A3pl", "lAr", FA3pl)),
        FCop | FSon => {}
        // ---- Sayı (Zemberek connectNumeralStates)
        SayiKok => {
            if h.kuyruk {
                g.push(("", "", Kok));
                g.push(("", "", NFiil));
            }
            g.push(("Ness", "lI~k", Kok));
            g.push(("Ness", "lI!ğ", Kok));
            if h.grup_bos && h.icerir & I_JUSTLIKE == 0 {
                g.push(("JustLike", "+msI", SKok));
                if !h.son_unlu {
                    g.push(("JustLike", "ImsI", SKok));
                }
            }
        }
        Eksiz | PoHal | QSon => {}
        // ---- Son ünlüsü düşen gövde (connectLastVowelDropWords)
        LvdKok => {
            g.push(("A3sg", "", LvdTekil));
            g.push(("A3pl", "lAr", LvdTekil));
        }
        LvdTekil => g.push(("Pnon", "", LvdPnon)),
        LvdPnon => {
            g.push(("Loc", "DA", HalLoc));
            g.push(("Abl", "DAn", Hal));
        }
        // ---- Zarf, edat (connectAdverbs, connectPostpositives)
        ZarfFiil if h.kuyruk => g.push(("", "", NFiil)),
        ZarfFiil => {}
        EKok => {
            if h.kuyruk {
                g.push(("", "", NFiil));
                if matches!(k.kok, "gibi" | "sonra") {
                    g.push(("", "", PoKok));
                }
            }
        }
        PoKok => {
            g.push(("A3sg", "", PoA3sg));
            g.push(("A3pl", "lAr", PoA3pl));
        }
        PoA3sg => {
            g.push(("P3sg", "+sI", PoP3sg));
            if k.kok == "gibi" {
                g.push(("P1sg", "m", PoP1));
                g.push(("P2sg", "n", PoP1));
                g.push(("P1pl", "miz", PoP1));
                g.push(("P2pl", "niz", PoP1));
            }
        }
        PoA3pl => {
            g.push(("P3sg", "+sI", PoP3sg));
            g.push(("Pnon", "", PoPnon));
        }
        PoP3sg => g.extend([
            ("Nom", "", PoHal),
            ("Dat", "nA", PoHal),
            ("Loc", "ndA", PoHal),
            ("Abl", "ndAn", PoHal),
            ("Ins", "ylA", PoHal),
            ("Gen", "nIn", PoHal),
            ("Acc", "nI", PoHal),
        ]),
        PoPnon => g.extend([
            ("Nom", "", PoHal),
            ("Dat", "A", PoHal),
            ("Loc", "dA", PoHal),
            ("Abl", "dAn", PoHal),
            ("Ins", "lA", PoHal),
            ("Gen", "In", PoHal),
            ("Equ", "cA", PoHal),
            ("Acc", "I", PoHal),
        ]),
        PoP1 => g.push(("Dat", "e", PoHal)),
        // ---- Soru eki (connectQuestion)
        QKok => {
            g.push(("Pres", "", QSimdiki));
            g.push(("Past", "ydI", QGecmis));
            g.push(("Narr", "ymIş", QRivayet));
        }
        QSimdiki => g.extend([
            ("A1sg", "yIm", QKisi),
            ("A2sg", "sIn", QKisi),
            ("A3sg", "", QA3sg),
            ("A1pl", "+yIz", QKisi),
            ("A2pl", "sInIz", QKisi),
            ("Cop", "dIr", QKopA3pl),
        ]),
        QGecmis => g.extend([
            ("A1sg", "m", QKisiG),
            ("A2sg", "n", QKisiG),
            ("A1pl", "k", QKisiG),
            ("A2pl", "InIz", QKisiG),
            ("A3pl", "lAr", QSon),
            ("A3sg", "", QA3sgG),
        ]),
        QRivayet => g.extend([
            ("A1sg", "Im", QKisi),
            ("A2sg", "sIn", QKisi),
            ("A1pl", "Iz", QKisi),
            ("A2pl", "sInIz", QKisi),
            ("A3pl", "lAr", QSon),
            ("A3sg", "", QA3sg),
        ]),
        QKisi => g.push(("Cop", "dIr", QSon)),
        QA3sg => g.push(("Cop", "DIr", QSon)),
        QKisiG | QA3sgG => {}
        QKopA3pl => g.push(("A3pl", "lAr", QSon)),
        // ---- imek
        IKok => {
            g.push(("Past", "di", IPast));
            g.push(("Narr", "miş", INarr));
            g.push(("Cond", "se", ICond));
        }
        IPast | INarr | ICond => {
            let (k1, k2, c1, c2) = match d {
                INarr => ("im", "sin", "iz", "siniz"),
                _ => ("m", "n", "k", "niz"),
            };
            g.push(("A1sg", k1, IKisi));
            g.push(("A2sg", k2, IKisi));
            g.push(("", "", IA3sg));
            g.push(("A1pl", c1, IKisi));
            g.push(("A2pl", c2, IKisi));
            g.push(("A3pl", "ler", IKisi));
            match d {
                IPast => g.push(("Cond", "yse", ICond)),
                INarr => g.push(("Cond", "se", ICond)),
                _ => {}
            }
        }
        IKisi | IA3sg => {
            if !h.imek_gecmis {
                g.push(("Cop", if d == IA3sg { "tir" } else { "dir" }, ICop));
            }
        }
        ICop => {}
        Inf1Pnon => {
            isim_turetmeleri(k, h, g, false, true);
            g.push(("Abl", "tAn", Hal));
            g.push(("Loc", "tA", HalLoc));
            g.push(("Ins", "lA", Hal));
        }
        ActOfKok => {
            g.push(("", "", ActOfPnon));
            g.push(("A3pl", "lar", ActOfPnon));
        }
        ActOfPnon => isim_turetmeleri(k, h, g, false, true),
        FutPartAra | PresPartAra | FeelLikeAra => {
            if h.kuyruk {
                g.push(("", "", Kok));
            }
            g.push(("", "", if d == FutPartAra { SFiilS } else { SFiil }));
        }
        SFiilS => {
            g.push(("", "", SFiilIyelik));
            g.push(("P1sg", "Im", SFiilIyelik));
            g.push(("P2sg", "In", SFiilIyelik));
            g.push(("P3sg", "I", SFiilIyelik));
            g.push(("P1pl", "ImIz", SFiilIyelik));
            g.push(("P2pl", "InIz", SFiilIyelik));
            g.push(("P3pl", "lArI", SFiilIyelik));
        }
        SFiil => {
            // master'da yalnız `lI~k`; 0.17.1 (ölçüt) ünlüden önce `lI!ğ`'yi de kabul eder.
            if h.son_ek == "AorPart" {
                g.push(("Ness", "lI~k", Kok));
                g.push(("Ness", "lI!ğ", Kok));
            }
        }
        ZarfIsim => g.push(("Dat", "+yA", SFiilIyelik)),
        SFiilIyelik => {}
        // değil: ek-fiil (Zemberek nVerbDegil_S → nNeg_S, nVerb_S geçişleri).
        FDegil => g.push(("", "", NFiil)),
        _ => {}
    }
}

/// Zemberek `equCond`: sıfat ya da sıfat-fiil içeren yolda eşitlik yok; çoğuldan doğrudan iyeliğe
/// gelindiyse, iyelikte -DIk varsa (yaptığımca) ya da -yAbil…-DIk dizisinde (yapabildiğince) var.
fn esit_olur(h: Gecmis, iyelik: bool) -> bool {
    let yasak = I_ADJ | I_FUTPART | I_PRESPART | I_NARRPART | I_PASTPART;
    h.icerir & yasak == 0
        || h.cogul_hemen
        || (iyelik && h.icerir & I_PASTPART != 0)
        || (!iyelik && h.icerir & I_ABLE_PASTPART != 0)
}

/// Zemberek `allowA1sgTrans` vb.: ekle çakışan kişi yok (elma-m-ım, biz-im A1sg).
/// `sart_a2pl`: zamirde A2pl koşulu yalnız şartta uygulanır.
fn kisi_olur(k: KokRef<'_>, h: Gecmis, kisi: &str, sart_a2pl: bool) -> bool {
    if h.zamir_fiil {
        let ad = kok_adi(k);
        let p = h.zamir_p;
        return match kisi {
            "A1sg" => ad != "biz" && p != "P1sg",
            "A1pl" => !matches!(ad, "ben" | "sen") && !matches!(p, "P1sg" | "P2sg"),
            "A2sg" => ad != "siz" && p != "P2sg",
            "A2pl" => !sart_a2pl || (ad != "sen" && p != "P2pl"),
            _ => true,
        };
    }
    let o = h.fiil_once;
    // Zemberek: fiilden türeyen isimde (verbDeriv) kişi ekli ek-fiil yok.
    if h.icerir & (I_INF1 | I_INF2 | I_INF3 | I_PASTPART | I_FUTPART) != 0 {
        return false;
    }
    match kisi {
        "A1sg" => o != "P1sg",
        "A2sg" => o != "P2sg",
        "A1pl" => !matches!(o, "P1sg" | "P1pl"),
        "A2pl" => o != "P2pl",
        "A3pl" => !h.cogul_grup && o != "P3pl",
        _ => true,
    }
}

/// `d` durumunun geçişlerini `cikti`ya yazar (önce temizler).
pub fn gecisler(d: Durum, k: &Kok, h: Gecmis, cikti: &mut Vec<Gecis>) {
    gecisler_ref(d, KokRef::from_kok(k, true), h, cikti);
}

pub(crate) fn gecisler_ref(d: Durum, k: KokRef<'_>, h: Gecmis, cikti: &mut Vec<Gecis>) {
    let ad = kok_adi(k);
    let bilesik = k.oz.bilesik && !h.bilesik_govde;
    let bir = |liste: &[&str]| liste.contains(&ad);
    cikti.clear();
    let mut g = Liste(cikti);
    match d {
        // ---- İsim (Zemberek connectNounStates)
        // Zemberek nounSuRoot_S: su, akarsu (suyu, suyun, sular).
        Kok if k.tur == Tur::Isim && matches!(k.kok, "su" | "akarsu") && h.bos => {
            g.push(("", "", SuTekil));
            g.push(("A3pl", "lar", Cogul));
        }
        SuTekil => {
            g.push(("", "", Pnon));
            g.push(("P1sg", "yum", Iyelik));
            g.push(("P2sg", "yun", Iyelik));
            g.push(("P3sg", "yu", Iyelik3));
            g.push(("P1pl", "yumuz", Iyelik));
            g.push(("P2pl", "yunuz", Iyelik));
            g.push(("P3pl", "lArI", Iyelik3));
        }
        Kok => {
            // Zemberek noun_S koşulları kök özniteliğine bakar; özel isim ve kısaltma ayrı kök durumunda.
            let isim = !matches!(k.tur, Tur::OzelIsim | Tur::Kisaltma);
            let ortuk = isim && k.oz.ortuk_cogul;
            if !ortuk {
                g.push(("", "", Tekil));
                if !(isim && bilesik) {
                    g.push(("A3pl", "lAr", Cogul));
                }
            } else {
                g.push(("", "", Cogul));
            }
        }
        Tekil => {
            g.push(("", "", Pnon));
            if k.tur != Tur::Kisaltma {
                // Zemberek: -msI'dan türeyen isimde 2. kişi iyeliği yok.
                let p2 = h.tur_onceki != "JustLike";
                g.push(("P1sg", "Im", Iyelik));
                if p2 {
                    g.push(("P2sg", "In", Iyelik));
                }
                g.push(("P3sg", "+sI", Iyelik3));
                g.push(("P1pl", "ImIz", Iyelik));
                if p2 {
                    g.push(("P2pl", "InIz", Iyelik));
                }
                g.push(("P3pl", "lArI", Iyelik3));
            }
            if bilesik {
                g.push(("", "", Iyelik3));
            }
        }
        Cogul => {
            g.push(("", "", Pnon));
            if k.tur != Tur::Kisaltma {
                g.push(("P1sg", "Im", Iyelik));
                g.push(("P2sg", "In", Iyelik));
                g.push(("P3sg", "I", Iyelik3));
                g.push(("P1pl", "ImIz", Iyelik));
                g.push(("P2pl", "InIz", Iyelik));
                g.push(("P3pl", "I", Iyelik3));
            }
        }
        Pnon => {
            isim_turetmeleri(k, h, &mut g, false, true);
            let loc = if h.son_rel { Hal } else { HalLoc };
            if bilesik {
                // zeytinyağı-na, -ndan, -nda, -nı
                g.push(("Dat", "+nA", Hal));
                g.push(("Abl", "+ndAn", Hal));
                g.push(("Loc", "+ndA", loc));
                g.push(("Acc", "+nI", Hal));
                if esit_olur(h, false) {
                    g.push(("Equ", "+ncA", Hal));
                }
            } else {
                g.push(("Dat", "+yA", Hal));
                g.push(("Abl", "DAn", Hal));
                g.push(("Loc", "DA", loc));
                g.push(("Acc", "+yI", Hal));
                if esit_olur(h, false) {
                    g.push(("Equ", "CA", Hal));
                }
            }
            if h.su_tekil {
                g.push(("Gen", "yIn", HalGen));
            } else {
                g.push(("Gen", "+nIn", HalGen));
            }
            g.push(("Ins", "+ylA", Hal));
            // dünkü, haftaki (yalın, eksiz zaman ismi); öteki, geriki.
            let kok = k.kok;
            let dun = matches!(kok, "dün" | "gün" | "bugün");
            if h.bos && k.zaman {
                g.push(("Rel", if dun { "kü" } else { "ki" }, SKok));
            }
            if k.tur == Tur::Isim && matches!(kok, "ileri" | "geri" | "öte" | "beri") {
                g.push(("Rel", "ki", SKok));
            }
        }
        Iyelik => {
            g.push(("Dat", "A", Hal));
            g.push(("Loc", "dA", HalLoc));
            g.push(("Abl", "dAn", Hal));
            g.push(("Ins", "lA", Hal));
            g.push(("Gen", "In", HalGen));
            if esit_olur(h, true) {
                g.push(("Equ", "cA", Hal));
            }
            g.push(("Acc", "I", Hal));
        }
        Iyelik3 => {
            isim_turetmeleri(k, h, &mut g, false, false);
            g.push(("Dat", "nA", Hal));
            g.push(("Loc", "ndA", HalLoc));
            g.push(("Abl", "ndAn", Hal));
            g.push(("Ins", "ylA", Hal));
            g.push(("Gen", "nIn", HalGen));
            if esit_olur(h, true) || h.son_ek == "P3pl" {
                g.push(("Equ", "ncA", Hal));
            }
            g.push(("Acc", "nI", Hal));
        }
        Hal | ZHal => {}
        NFiil | PFiil => {
            g.push(("", "", NSimdiki));
            g.push(("Past", if h.zamir_fiil { "+ydI" } else { "+yDI" }, NGecmis));
            g.push(("Narr", "+ymIş", NRivayet));
            g.push(("Cond", "+ysA", NSart));
            g.push(("While", "+yken", NZarf));
        }
        NSimdiki => {
            if kisi_olur(k, h, "A1sg", false) {
                g.push(("A1sg", "+yIm", NKisi));
            }
            if kisi_olur(k, h, "A2sg", false) {
                g.push(("A2sg", "sIn", NKisi));
            }
            if kisi_olur(k, h, "A1pl", false) {
                g.push(("A1pl", "+yIz", NKisi));
            }
            if h.zamir_fiil || kisi_olur(k, h, "A2pl", false) {
                g.push(("A2pl", "sInIz", NKisi));
            }
            g.push(("", "", NA3sgBos));
            // değil tek başına biter (Zemberek nPresent_S → nA3sg_ST, rootIs değil).
            if k.tur == Tur::Fiil {
                g.push(("", "", NA3sgSon));
            }
            let a3pl = if h.zamir_fiil {
                h.fiil_once == "Loc"
            } else {
                !bilesik && kisi_olur(k, h, "A3pl", false)
            };
            if a3pl {
                g.push(("A3pl", "lAr", NKisi));
            }
            g.push(("Cop", "DIr", NKopA3pl));
        }
        NGecmis | NRivayet => {
            let rivayet = d == NRivayet;
            if kisi_olur(k, h, "A1sg", false) {
                g.push(("A1sg", if rivayet { "Im" } else { "m" }, NKisi));
            }
            if kisi_olur(k, h, "A2sg", false) {
                g.push(("A2sg", if rivayet { "sIn" } else { "n" }, NKisi));
            }
            if kisi_olur(k, h, "A1pl", false) {
                g.push(("A1pl", if rivayet { "Iz" } else { "k" }, NKisi));
            }
            if h.zamir_fiil || kisi_olur(k, h, "A2pl", false) {
                g.push(("A2pl", if rivayet { "sInIz" } else { "InIz" }, NKisi));
            }
            if h.zamir_fiil || (!bilesik && kisi_olur(k, h, "A3pl", false)) {
                g.push(("A3pl", "lAr", NKisi));
            }
            g.push(("", "", NA3sgSon));
            if rivayet {
                g.push(("Cond", "sA", NSart));
            }
        }
        NSart => {
            if kisi_olur(k, h, "A1sg", false) {
                g.push(("A1sg", "m", NKisi));
            }
            if kisi_olur(k, h, "A2sg", false) {
                g.push(("A2sg", "n", NKisi));
            }
            if kisi_olur(k, h, "A1pl", false) {
                g.push(("A1pl", "k", NKisi));
            }
            if kisi_olur(k, h, "A2pl", true) {
                g.push(("A2pl", "nIz", NKisi));
            }
            g.push(("", "", NA3sgSon));
            g.push(("A3pl", "lAr", NKisi));
        }
        NKisi | NA3sgSon => {
            if d == NKisi && !h.kopula_yasak {
                g.push(("Cop", "dIr", NKop));
            }
            if h.rivayet && !h.zamir_fiil {
                g.push(("AsIf", "CAsInA", NZarf));
            }
        }
        NA3sgBos => {
            if !h.kopula_yasak {
                g.push(("Cop", "DIr", NKop));
            }
        }
        NKopA3pl => g.push(("A3pl", "lAr", NKisi)),
        NKop | NZarf => {}
        HalLoc | ZHalLoc => g.push(("Rel", "ki", SKok)),
        HalGen => g.push(("Rel", "ki", RelZamir)),
        ZHalGen => {
            if bir(&["nere", "bu", "şu", "o.d", "ne", "sen", "o", "biz", "siz"]) {
                g.push(("Rel", "ki", SKok));
            }
        }
        // Sıfat (Zemberek connectAdjectiveStates).
        SKok => {
            if h.kuyruk {
                // Sıfırla isme; kökün öznitelikleri geçerli kalır (evdeki-ler, yeşil-i).
                g.push(("", "", Kok));
            }
            let yasak = h.icerir & (I_ASIF | I_LY | I_AGT | I_WITH | I_JUSTLIKE) != 0;
            g.push(("Ly", "CA", NZarf));
            if !yasak {
                g.push(("AsIf", "CA", SKok));
                g.push(("Agt", "CI", Kok));
            }
            if h.grup_bos && h.icerir & I_JUSTLIKE == 0 {
                g.push(("JustLike", "+msI", SKok));
                if !h.son_unlu {
                    g.push(("JustLike", "ImsI", SKok));
                }
            }
            if h.grup_bos {
                g.push(("Become", "lAş", FKok));
                g.push(("Acquire", "lAn", FKok));
            }
            g.push(("Ness", "lI~k", Kok));
            g.push(("Ness", "lI!ğ", Kok));
        }
        PnonBilesik => isim_turetmeleri(k, h, &mut g, true, false),
        BilesikKok => {
            g.push(("", "", PnonBilesik));
            g.push(("A3pl", "lAr", BilesikCogul));
            g.push(("A3pl", "lArI", Hal));
            g.push(("P3pl", "lArI", Iyelik3));
        }
        BilesikCogul => {
            g.push(("P3sg", "I", Iyelik3));
            g.push(("P2sg", "In", Iyelik));
            g.push(("P1sg", "Im", Iyelik));
            g.push(("P1pl", "ImIz", Iyelik));
            g.push(("P2pl", "InIz", Iyelik));
            g.push(("P3pl", "I", Iyelik3));
        }
        RelZamir => {
            g.push(("A3pl", "lAr", RelZamirCogul));
            g.extend(HALLER_REL);
        }
        RelZamirCogul => g.extend(HALLER_REL),

        // ---- Kişi zamirleri
        ZKisi => {
            if bir(&["ben", "sen", "o", "falan", "falanca", "biz", "siz"]) {
                g.push(("", "", ZPnon));
            }
            if bir(&["o"]) {
                g.push(("A3pl", "nlAr", ZPnon));
            }
            if bir(&["falan", "falanca", "biz", "siz"]) {
                g.push(("A3pl", "lAr", ZPnon));
            }
        }
        ZKisiDegisik => g.push(("Dat", "A", ZHal)),
        ZIsaret => {
            g.push(("", "", ZPnon));
            g.push(("A3pl", "nlAr", ZPnon));
        }

        // ---- Miktar zamirleri
        ZMiktar => {
            if !bir(&[
                "herkes",
                "umum",
                "hepsi",
                "cümlesi",
                "hep",
                "tümü",
                "birkaçı",
                "topu",
            ]) {
                g.push(("", "", ZMiktar3Tekil));
            }
            if !bir(&[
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
            ]) {
                g.push(("A3pl", "lAr", ZMiktar3Cogul));
            }
            if bir(&["bazı"]) {
                g.push(("A1pl", "lAr", ZMiktar1Cogul));
                g.push(("A2pl", "lAr", ZMiktar2Cogul));
            }
            if bir(&[
                "herkes",
                "umum",
                "birkaçı",
                "hepsi",
                "cümlesi",
                "çoğu",
                "birçoğu",
                "tümü",
                "topu",
            ]) {
                g.push(("", "", ZMiktar3Cogul));
            }
            let cogul12 = [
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
            ];
            if bir(&cogul12) {
                g.push(("", "", ZMiktar1Cogul));
                g.push(("", "", ZMiktar2Cogul));
            }
            if bir(&["kimse"]) {
                // kimse isim gibi davranır (Zemberek a3sg_S / a3pl_S).
                g.push(("", "", Tekil));
                g.push(("A3pl", "lAr", Cogul));
            }
        }
        ZMiktarDegisik => g.push(("P3pl", "lArI", ZP3pl)),
        ZMiktar3Tekil => {
            if bir(&[
                "biri",
                "birbiri",
                "kimi",
                "herbiri",
                "hiçbiri",
                "öbürü",
                "öbürkü",
                "beriki",
            ]) {
                g.push(("", "", ZP3sg));
            }
            if bir(&[
                "biri",
                "bazı",
                "kimi",
                "birbiri",
                "herbiri",
                "hiçbiri",
                "öbürkü",
            ]) {
                g.push(("P3sg", "sI", ZP3sg));
            }
        }
        ZMiktar3Cogul => {
            if bir(&["biri", "bazı", "birbiri", "kimi", "öbürkü", "beriki"]) {
                g.push(("P3pl", "I", ZP3pl));
            }
            if bir(&[
                "hepsi",
                "birkaçı",
                "cümlesi",
                "çoğu",
                "tümü",
                "topu",
                "birçoğu",
            ]) {
                g.push(("", "", ZP3pl));
            }
            if bir(&["herkes", "umum", "öbürkü", "beriki"]) {
                g.push(("", "", ZPnon));
            }
        }
        ZMiktar1Cogul => g.push(("P1pl", "ImIz", ZP1pl)),
        ZMiktar2Cogul => g.push(("P2pl", "InIz", ZP2pl)),

        // ---- Soru zamirleri
        ZSoru => {
            g.push(("", "", ZSoru3Tekil));
            g.push(("A3pl", "lAr", ZSoru3Cogul));
        }
        ZSoru3Tekil => {
            g.push(("", "", ZPnon));
            g.push(("P3sg", "+sI", ZP3sg));
            if bir(&["ne"]) {
                g.push(("P1sg", "yIm", ZP1sg));
                g.push(("P2sg", "yIn", ZP2sg));
                g.push(("P1pl", "yImIz", ZP1pl));
            } else {
                g.push(("P1sg", "Im", ZP1sg));
                g.push(("P2sg", "In", ZP2sg));
                g.push(("P1pl", "ImIz", ZP1pl));
            }
        }
        ZSoru3Cogul => {
            g.push(("", "", ZPnon));
            g.push(("P3sg", "I", ZP3sg));
            g.push(("P1sg", "Im", ZP1sg));
            g.push(("P1pl", "ImIz", ZP1pl));
        }

        // ---- Dönüşlülük zamiri (kendi)
        ZDonus => {
            g.push(("P1sg", "Im", ZP1sg));
            g.push(("P2sg", "In", ZP2sg));
            g.push(("P3sg", "+sI", ZP3sg));
            g.push(("", "", ZP3sg));
            g.push(("P1pl", "ImIz", ZP1pl));
            g.push(("P2pl", "InIz", ZP2pl));
            g.push(("P3pl", "lArI", ZP3pl));
        }

        // ---- Zamir halleri (Zemberek `connectPronounStates` sonu)
        ZPnon => {
            // Zemberek pNom_ST: zamirden -lI / -sIz (onlu, sensiz, nereli, nesiz).
            if bir(&["bu", "şu", "o.d", "ben", "sen", "o", "biz", "siz"]) {
                g.push(("With", "+nlI", SKok));
            }
            if bir(&["nere"]) {
                g.push(("With", "lI", SKok));
            }
            if bir(&["ne"]) {
                g.push(("With", "+ylI", SKok));
                g.push(("Without", "+ysIz", SKok));
            }
            if bir(&["nere", "bu", "şu", "o.d", "ben", "sen", "o", "biz", "siz"]) {
                g.push(("Without", "+nsIz", SKok));
            }
            let y = bir(&["ne", "nere", "falan", "falanca", "hep", "herkes"]);
            let n = !y;
            if !bir(&["ben", "sen", "ne", "nere", "falan", "falanca", "herkes"]) {
                g.push(("Dat", "+nA", ZHal));
            }
            if y {
                g.push(("Dat", "+yA", ZHal));
                g.push(("Acc", "+yI", ZHal));
                g.push(("Loc", "DA", ZHalLoc));
                g.push(("Abl", "DAn", ZHal));
                g.push(("Ins", "+ylA", ZHal));
                if !bir(&["biz"]) {
                    g.push(("Gen", "+yIn", ZHalGen));
                }
            }
            if n {
                g.push(("Acc", "+nI", ZHal));
                g.push(("Loc", "+ndA", ZHalLoc));
                g.push(("Abl", "+ndAn", ZHal));
                g.push(("Ins", "+nlA", ZHal));
                if !bir(&["biz", "ben", "sen"]) {
                    g.push(("Gen", "+nIn", ZHalGen));
                }
                if bir(&["bu", "şu", "o", "sen"]) {
                    g.push(("Ins", "+nInlA", ZHal));
                }
            }
            g.push(("Equ", "CA", ZHal));
            if bir(&["ben", "biz"]) {
                g.push(("Gen", "im", ZHalGen));
                g.push(("Ins", "imle", ZHal));
            }
            if bir(&["sen"]) {
                g.push(("Gen", "in", ZHalGen));
            }
            if bir(&["siz"]) {
                g.push(("Ins", "inle", ZHal));
            }
        }
        ZP1sg | ZP2sg | ZP3sg | ZP1pl | ZP2pl | ZP3pl => {
            // Zemberek pNom_ST: zamirden -lI / -sIz (onlu, sensiz, nereli, nesiz).
            if bir(&["bu", "şu", "o.d", "ben", "sen", "o", "biz", "siz"]) {
                g.push(("With", "+nlI", SKok));
            }
            if bir(&["nere"]) {
                g.push(("With", "lI", SKok));
            }
            if bir(&["ne"]) {
                g.push(("With", "+ylI", SKok));
                g.push(("Without", "+ysIz", SKok));
            }
            if bir(&["nere", "bu", "şu", "o.d", "ben", "sen", "o", "biz", "siz"]) {
                g.push(("Without", "+nsIz", SKok));
            }
            let y = bir(&["ne", "nere", "falan", "falanca", "hep", "herkes"]);
            if y {
                g.push(("Dat", "+yA", ZHal));
                g.push(("Acc", "+yI", ZHal));
            } else {
                g.push(("Dat", "+nA", ZHal));
                g.push(("Acc", "+nI", ZHal));
            }
            let (kosul, ins, equ): (bool, &str, &str) = match d {
                ZP1sg => (bir(&["kim", "ben", "ne", "nere", "kendi"]), "+nlA", "+ncA"),
                ZP2sg => (bir(&["kim", "sen", "ne", "nere", "kendi"]), "+nlA", "+ncA"),
                ZP3sg => (
                    bir(&[
                        "kendi", "kim", "ne", "nere", "o", "bazı", "biri", "birbiri", "herbiri",
                        "hep", "kimi", "hiçbiri",
                    ]),
                    "+ylA",
                    "ncA",
                ),
                ZP1pl | ZP2pl => (
                    bir(&[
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
                    ]),
                    "+nlA",
                    "+ncA",
                ),
                _ => (
                    bir(&[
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
                    ]),
                    "+ylA",
                    "+ncA",
                ),
            };
            match d {
                // Tekil 1. ve 2. kişide bulunma/ayrılma/eşitlik yalnız `kendi`de.
                ZP1sg | ZP2sg => {
                    if bir(&["kendi"]) {
                        g.push(("Loc", "+ndA", ZHalLoc));
                        g.push(("Abl", "+ndAn", ZHal));
                        g.push(("Equ", "+ncA", ZHal));
                    }
                    if kosul {
                        g.push(("Ins", ins, ZHal));
                        g.push(("Gen", "+nIn", ZHalGen));
                    }
                }
                _ => {
                    if kosul {
                        g.push(("Loc", "+ndA", ZHalLoc));
                        g.push(("Abl", "+ndAn", ZHal));
                        g.push(("Equ", equ, ZHal));
                        g.push(("Ins", ins, ZHal));
                    }
                    if kosul || (d == ZP3pl && bir(&["sen", "siz"])) {
                        g.push(("Gen", "+nIn", ZHalGen));
                    }
                }
            }
        }
        _ => fiil_gecisleri(d, k, h, &mut g),
    }
    // İsimden ve zamirden ek-fiile sıfır geçiş (Zemberek nounZeroDeriv_S, pronZeroDeriv_S):
    // yalın, yönelme, bulunma, ayrılma, ilgi, vasıta hallerinden; ardında ek varsa.
    if h.kuyruk && !h.fiilde {
        let hal = !matches!(h.son_ek, "Acc" | "Equ");
        let isim = matches!(d, Pnon | Iyelik | Iyelik3 | SKok | Inf1Pnon | ActOfPnon)
            || (hal && matches!(d, Hal | HalLoc | HalGen));
        let zamir = matches!(
            d,
            ZPnon | ZP1sg | ZP2sg | ZP3sg | ZP1pl | ZP2pl | ZP3pl | RelZamir | RelZamirCogul
        ) || (hal && matches!(d, ZHal | ZHalLoc | ZHalGen));
        if isim {
            g.push(("", "", NFiil));
        }
        if zamir {
            g.push(("", "", PFiil));
        }
    }
}
