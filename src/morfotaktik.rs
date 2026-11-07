//! Ek dizilişi (morfotaktik): durumlar ve kök koşullu geçişler.
//!
//! Zemberek `TurkishMorphotactics`'ten isim, `-ki` (Rel) ve zamir bölümleri. Uyum ve
//! agreement durumları (A3sg, Pnon gibi boş ekler) yüzeyde görünmediği için birleştirildi;
//! koşullar Zemberek'teki kök listeleriyle aynıdır.

use crate::sozluk::{FiilGovde, Kok, Tur, ZamirTur};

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
    /// `-ki` ile sıfat, sonra sıfırla isim (evdeki-ler); doğrudan bulunmadan sonra tekrar `-ki` yok.
    RelSifat,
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
}

use Durum::*;

pub type Gecis = (&'static str, &'static str, Durum);

/// Bir durumun geçişleri; yığında durur (aramanın her adımında yığın ayırmamak için).
pub struct Liste {
    a: [Gecis; 32],
    n: usize,
}

impl Liste {
    fn new() -> Self {
        Liste {
            a: [("", "", Hal); 32],
            n: 0,
        }
    }

    fn push(&mut self, g: Gecis) {
        // En kalabalık durum (ZPnon) ~20 geçiş; taşarsa bu bir programlama hatasıdır.
        self.a[self.n] = g;
        self.n += 1;
    }

    fn extend(&mut self, gs: impl IntoIterator<Item = Gecis>) {
        for g in gs {
            self.push(g);
        }
    }
}

impl IntoIterator for Liste {
    type Item = Gecis;
    type IntoIter = std::iter::Take<std::array::IntoIter<Gecis, 32>>;

    fn into_iter(self) -> Self::IntoIter {
        self.a.into_iter().take(self.n)
    }
}

/// Kelime bu durumda bitebilir mi.
pub fn bitebilir(d: Durum) -> bool {
    !matches!(
        d,
        Kok | Tekil
            | Cogul
            | BilesikKok
            | BilesikCogul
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
            | IPast
            | INarr
            | ICond
            | FDegil
    )
}

/// Kökün başlangıç durumu.
pub fn baslangic(k: &Kok, degisik_zamir: bool, bilesik_govde: bool, fiil: FiilGovde) -> Durum {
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
    }
    // Zemberek getRootState: özel isim önce gelir, sahte gövdesi de olağan özel isim gibi çekilir.
    if bilesik_govde {
        return if k.tur == Tur::OzelIsim {
            Kok
        } else {
            BilesikKok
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
        _ => Kok,
    }
}

/// Zemberek'teki kök adları; `o` kişi zamiri, `o.d` işaret zamiri.
fn kok_adi(k: &Kok) -> &str {
    match (k.tur, k.kok.as_str()) {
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
}

/// Fiil çekimi geçişleri (Zemberek `connectVerbs`, `connectImek`).
fn fiil_gecisleri(d: Durum, k: &Kok, h: Gecmis, g: &mut Liste) {
    // Kişi ekleri: (A1sg, A2sg, A1pl, A2pl, A3pl) kalıpları, A3sg boş.
    let kisiler = |g: &mut Liste,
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
        // değil: ek-fiil (Zemberek nVerbDegil_S → nNeg_S, nVerb_S geçişleri).
        FDegil => g.push(("", "", NFiil)),
        _ => {}
    }
}

/// Zemberek `allowA1sgTrans` vb.: ekle çakışan kişi yok (elma-m-ım, biz-im A1sg).
/// `sart_a2pl`: zamirde A2pl koşulu yalnız şartta uygulanır.
fn kisi_olur(k: &Kok, h: Gecmis, kisi: &str, sart_a2pl: bool) -> bool {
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
    match kisi {
        "A1sg" => o != "P1sg",
        "A2sg" => o != "P2sg",
        "A1pl" => !matches!(o, "P1sg" | "P1pl"),
        "A2pl" => o != "P2pl",
        "A3pl" => !h.cogul_grup && o != "P3pl",
        _ => true,
    }
}

pub fn gecisler(d: Durum, k: &Kok, h: Gecmis) -> Liste {
    let ad = kok_adi(k);
    let bilesik = k.oz.bilesik && !h.bilesik_govde;
    let bir = |liste: &[&str]| liste.contains(&ad);
    let mut g = Liste::new();
    match d {
        // ---- İsim (Zemberek connectNounStates)
        Kok => {
            let isim = k.tur == Tur::Isim;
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
                g.push(("P1sg", "Im", Iyelik));
                g.push(("P2sg", "In", Iyelik));
                g.push(("P3sg", "+sI", Iyelik3));
                g.push(("P1pl", "ImIz", Iyelik));
                g.push(("P2pl", "InIz", Iyelik));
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
            let loc = if h.son_rel { Hal } else { HalLoc };
            if bilesik {
                // zeytinyağı-na, -ndan, -nda, -nı
                g.push(("Dat", "+nA", Hal));
                g.push(("Abl", "+ndAn", Hal));
                g.push(("Loc", "+ndA", loc));
                g.push(("Acc", "+nI", Hal));
                if !h.sifatli {
                    g.push(("Equ", "+ncA", Hal));
                }
            } else {
                g.push(("Dat", "+yA", Hal));
                g.push(("Abl", "DAn", Hal));
                g.push(("Loc", "DA", loc));
                g.push(("Acc", "+yI", Hal));
                if !h.sifatli {
                    g.push(("Equ", "CA", Hal));
                }
            }
            g.push(("Gen", "+nIn", HalGen));
            g.push(("Ins", "+ylA", Hal));
            // dünkü, haftaki (yalın, eksiz zaman ismi); öteki, geriki.
            let kok = k.kok.as_str();
            let dun = matches!(kok, "dün" | "gün" | "bugün");
            if h.bos && k.zaman {
                g.push(("Rel", if dun { "kü" } else { "ki" }, RelSifat));
            }
            if k.tur == Tur::Isim && matches!(kok, "ileri" | "geri" | "öte" | "beri") {
                g.push(("Rel", "ki", RelSifat));
            }
        }
        Iyelik => {
            g.push(("Dat", "A", Hal));
            g.push(("Loc", "dA", HalLoc));
            g.push(("Abl", "dAn", Hal));
            g.push(("Ins", "lA", Hal));
            g.push(("Gen", "In", HalGen));
            if !h.sifatli {
                g.push(("Equ", "cA", Hal));
            }
            g.push(("Acc", "I", Hal));
        }
        Iyelik3 => {
            g.push(("Dat", "nA", Hal));
            g.push(("Loc", "ndA", HalLoc));
            g.push(("Abl", "ndAn", Hal));
            g.push(("Ins", "ylA", Hal));
            g.push(("Gen", "nIn", HalGen));
            if !h.sifatli {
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
        HalLoc | ZHalLoc => g.push(("Rel", "ki", RelSifat)),
        HalGen => g.push(("Rel", "ki", RelZamir)),
        ZHalGen => {
            if bir(&["nere", "bu", "şu", "o.d", "ne", "sen", "o", "biz", "siz"]) {
                g.push(("Rel", "ki", RelSifat));
            }
        }
        // -ki'li sıfat, sıfırla isme döner; kökün öznitelikleri geçerli kalır.
        RelSifat => g.push(("", "", Kok)),
        BilesikKok => {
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
        let isim = matches!(d, Pnon | Iyelik | Iyelik3 | RelSifat)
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
    g
}
