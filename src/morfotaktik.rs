//! Ek dizilişi (morfotaktik): durumlar ve kök koşullu geçişler.
//!
//! Zemberek `TurkishMorphotactics`'ten isim, `-ki` (Rel) ve zamir bölümleri. Uyum ve
//! agreement durumları (A3sg, Pnon gibi boş ekler) yüzeyde görünmediği için birleştirildi;
//! koşullar Zemberek'teki kök listeleriyle aynıdır.

use crate::sozluk::{Kok, Tur, ZamirTur};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Durum {
    // İsim (Zemberek noun_S, a3sg_S, a3pl_S, pnon_S, p1sg_S…, p3sg_S)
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
}

use Durum::*;

pub type Gecis = (&'static str, &'static str, Durum);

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
    )
}

/// Kökün başlangıç durumu.
pub fn baslangic(k: &Kok, degisik_zamir: bool, bilesik_govde: bool) -> Durum {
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
}

pub fn gecisler(d: Durum, k: &Kok, h: Gecmis) -> Vec<Gecis> {
    let ad = kok_adi(k);
    let bilesik = k.oz.bilesik && !h.bilesik_govde;
    let bir = |liste: &[&str]| liste.contains(&ad);
    let mut g: Vec<Gecis> = Vec::new();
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
    }
    g
}
