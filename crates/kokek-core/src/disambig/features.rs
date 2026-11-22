//! Feature extraction for morphological disambiguation, UD lemma selection, and UPOS tagging.

use crate::automaton::{Analiz, turetme_eki};
use crate::lexicon::{Tur, ZamirTur, fx, tur_no};
use crate::phonology::{kucult, sapkasiz_harf};

use super::context::{Cumle, M_ETKEN_FIIL, M_FIIL_VAR, M_SADECE_FIIL};

const CARPAN: u64 = 0x51_7c_c1_b7_27_22_0a_95;
/// Cümle sınırı ve eksiz aday için ayrılmış parça değerleri.
pub(super) const BAS: u64 = 0x9e37_79b9_7f4a_7c15;
pub(super) const SON: u64 = 0xc2b3_e1f7_3a5d_9b01;
pub(super) const EKSIZ: u64 = 0x7a1f_0c35_d2e4_8b63;

/// Özellik çıkarıcı imzası.
pub type OzellikFn = fn(&Cumle, usize, &Analiz, Option<&Analiz>, &mut Vec<u64>);

pub fn tur_adi(t: Tur) -> &'static str {
    match t {
        Tur::Isim => "Isim",
        Tur::OzelIsim => "Ozel",
        Tur::Kisaltma => "Kisa",
        Tur::Zamir(_) => "Zamir",
        Tur::Fiil => "Fiil",
        Tur::Sifat => "Sifat",
        Tur::Sayi => "Sayi",
        Tur::Zarf => "Zarf",
        Tur::Edat => "Edat",
        Tur::Soru => "Soru",
        Tur::Baglac => "Baglac",
        Tur::Unlem => "Unlem",
        Tur::Belirleyici => "Bel",
        Tur::Ikileme => "Ik",
    }
}

/// Özellik hash'i: etiket numarası ve önceden hesaplanmış parçalar (dize işi yok).
#[inline]
pub(super) fn h(etiket: u64, parcalar: &[u64]) -> u64 {
    parcalar.iter().fold(etiket.wrapping_mul(CARPAN), |s, p| {
        (s.rotate_left(5) ^ p).wrapping_mul(CARPAN)
    })
}

#[inline]
fn son_ek(a: &Analiz) -> u64 {
    a.ekler.last().map_or(EKSIZ, |e| fx(e.kimlik))
}

#[inline]
pub(super) fn son_harfler(s: &str, n: usize) -> &str {
    let k = s
        .char_indices()
        .rev()
        .nth(n.saturating_sub(1))
        .map_or(0, |(i, _)| i);
    &s[k..]
}

/// Bir yüzey biçiminin küçük harfli kelime (`w`) ve son 3 harf (`w3`) karma çiftini döndürür.
#[inline]
pub fn yuzey_w_w3(yuzey: &str) -> (u64, u64) {
    let k = kucult(yuzey);
    (fx(&k), fx(son_harfler(&k, 3)))
}

/// Adayın ek dizisi hash'i, yapım eklerinden sonraki son sözcük türü ve isim çekim (çoğul+iyelik) kodu.
#[inline]
pub(super) fn aday_ozeti(a: &Analiz) -> (u64, u64, u64) {
    let mut dizi = 0u64;
    let mut st = a.tur;
    let mut cogul = 0u64;
    let mut iyelik = 0u64;
    let mut onceki = "";
    for e in &a.ekler {
        let k = e.kimlik;
        dizi = (dizi.rotate_left(5) ^ fx(k)).wrapping_mul(CARPAN);
        match k {
            "Become" | "Acquire" | "Caus" | "Pass" | "Able" | "Unable" | "EverSince" | "Repeat"
            | "Almost" | "Hastily" | "Stay" | "Start" => {
                st = Tur::Fiil;
                cogul = 0;
                iyelik = 0;
            }
            "Inf1" | "Inf2" | "Inf3" | "ActOf" | "NotState" | "Ness" | "Dim" | "Agt" => {
                st = Tur::Isim;
                cogul = 0;
                iyelik = 0;
            }
            "With" | "Without" | "FitFor" | "JustLike" | "Related" | "PastPart" | "FutPart"
            | "NarrPart" | "AorPart" | "PresPart" | "FeelLike" => {
                st = Tur::Sifat;
                cogul = 0;
                iyelik = 0;
            }
            "Rel" => {
                st = if onceki == "Gen" && !matches!(a.tur, Tur::Zamir(_)) {
                    Tur::Zamir(ZamirTur::Diger)
                } else {
                    Tur::Sifat
                };
                cogul = 0;
                iyelik = 0;
            }
            "Ly"
            | "While"
            | "When"
            | "SinceDoingSo"
            | "ByDoingSo"
            | "Adamantly"
            | "AfterDoingSo"
            | "WithoutBeingAbleToHaveDoneSo"
            | "AsLongAs"
            | "WithoutHavingDoneSo" => {
                st = Tur::Zarf;
                cogul = 0;
                iyelik = 0;
            }
            "AsIf" => {
                if st != Tur::Sifat {
                    st = Tur::Zarf;
                }
                cogul = 0;
                iyelik = 0;
            }
            "A3pl" if st != Tur::Fiil => {
                if matches!(st, Tur::Sifat | Tur::Sayi | Tur::Edat) {
                    st = Tur::Isim;
                }
                cogul = 1;
            }
            "P1sg" => iyelik = 1,
            "P2sg" => iyelik = 2,
            "P3sg" => iyelik = 3,
            "P1pl" => iyelik = 4,
            "P2pl" => iyelik = 5,
            "P3pl" => iyelik = 6,
            "Acc" | "Dat" | "Loc" | "Abl" | "Gen" | "Ins" | "Equ" => {
                if matches!(st, Tur::Sifat | Tur::Sayi | Tur::Edat) {
                    st = Tur::Isim;
                }
            }
            _ => {}
        }
        onceki = k;
    }
    (dizi, tur_no(st), (cogul << 4) | iyelik)
}

/// Seçim modelinde bir adayın hem tekli hem geçiş puanlamasında kullanılan önceden hesaplanmış özeti.
#[derive(Clone, Copy)]
pub(super) struct SecimAdayOzeti {
    pub(super) t: u64,
    pub(super) r: u64,
    pub(super) son: u64,
    pub(super) dizi: u64,
    pub(super) st: u64,
    pub(super) cek: u64,
    pub(super) ek_say: u64,
    pub(super) son_yapim: u64,
    pub(super) tamlayan: u64,
}

impl SecimAdayOzeti {
    #[inline]
    pub(super) fn cikar(a: &Analiz) -> Self {
        let t = tur_no(a.tur);
        let r = fx(&a.kok);
        let son = son_ek(a);
        let (dizi, st, cek) = aday_ozeti(a);
        let ek_say = a.ekler.len().min(6) as u64;
        let son_yapim = a
            .ekler
            .iter()
            .rev()
            .find(|e| turetme_eki(e.kimlik))
            .map_or(EKSIZ, |e| fx(e.kimlik));
        let son_k = a.ekler.last().map_or("", |e| e.kimlik);
        let tamlayan = if son_k == "Gen" && !matches!(a.kok.as_str(), "ben" | "sen" | "biz" | "siz")
        {
            2
        } else if matches!(a.tur, Tur::Isim | Tur::OzelIsim | Tur::Kisaltma)
            && matches!(st, 1..=3)
            && !matches!(cek & 15, 1 | 2 | 4 | 5)
            && !matches!(son_k, "Acc" | "Dat" | "Loc" | "Abl" | "Gen" | "Ins" | "Equ")
        {
            1
        } else {
            0
        };
        SecimAdayOzeti {
            t,
            r,
            son,
            dizi,
            st,
            cek,
            ek_say,
            son_yapim,
            tamlayan,
        }
    }
}

/// Kök ve lemma modellerinin ortak temel özellikleri (`baglam` hücresinden bağımsız).
fn ozellikler_temel(
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) -> (u64, u64, u64, u64) {
    ozellikler_temel_seviye(5, c, i, a, onceki, f)
}

fn ozellikler_temel_seviye(
    seviye: u8,
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) -> (u64, u64, u64, u64) {
    f.clear();
    let [w, _, w3, _] = c.parca[i];
    let t = tur_no(a.tur);
    let r = fx(&a.kok);
    let son = son_ek(a);
    let (dizi, st, cek) = aday_ozeti(a);
    let ilk = u64::from(i == 0);
    let buyuk = u64::from(c.buyuk[i]);
    let ek_say = a.ekler.len().min(6) as u64;
    f.extend([
        h(1, &[t]),
        h(2, &[r]),
        h(3, &[r, t]),
        h(4, &[dizi]),
        h(5, &[t, dizi]),
        h(6, &[son]),
        h(7, &[t, son]),
        h(8, &[t, ek_say]),
        h(9, &[w, r]),
        h(10, &[w, r, t]),
        h(11, &[w, t, st]),
        h(12, &[buyuk, ilk, t]),
        h(13, &[w3, t, son]),
    ]);
    if seviye >= 2 {
        let (p, p2) = i
            .checked_sub(1)
            .map_or((BAS, BAS), |j| (c.parca[j][0], c.parca[j][1]));
        let (n, n3) = c.parca.get(i + 1).map_or((SON, SON), |x| (x[0], x[2]));
        f.extend([
            h(14, &[p, t]),
            h(15, &[p, r]),
            h(16, &[p2, t, son]),
            h(17, &[n, t]),
            h(18, &[n3, t, son]),
        ]);
    }
    if seviye >= 3 {
        let (pt, pson, pr) =
            onceki.map_or((BAS, BAS, BAS), |o| (tur_no(o.tur), son_ek(o), fx(&o.kok)));
        f.extend([h(19, &[pt, t]), h(20, &[pt, pson, t, son]), h(21, &[pr, r])]);
    }
    (son, dizi, st, cek)
}

/// `i`. kelimenin `a` adayının özellikleri; `onceki` soldaki seçilmiş çözümleme.
pub fn ozellikler(c: &Cumle, i: usize, a: &Analiz, onceki: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_seviye(5, c, i, a, onceki, f);
}

#[inline(always)]
pub(super) fn ozellikler_seviye(
    seviye: u8,
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) {
    let (son, _, st, cek) = ozellikler_temel_seviye(seviye, c, i, a, onceki, f);
    let ilk = u64::from(i == 0);
    let buyuk = u64::from(c.buyuk[i]);
    f.extend([h(51, &[st, cek, son]), h(52, &[buyuk, ilk, st, cek, son])]);
    if seviye < 2 {
        return;
    }
    let p2 = i.checked_sub(1).map_or(BAS, |j| c.parca[j][1]);
    let n2 = c.parca.get(i + 1).map_or(SON, |x| x[1]);
    f.extend([h(55, &[p2, st, cek, son]), h(56, &[n2, st, cek, son])]);
    if seviye < 3 {
        return;
    }
    let (pst, pson, pcek) = onceki.map_or((BAS, BAS, BAS), |o| {
        let (_, ost, ocek) = aday_ozeti(o);
        (ost, son_ek(o), ocek)
    });
    let onceki_tamlayan = onceki.map_or(0u64, |o| {
        let (_, ost, ocek) = aday_ozeti(o);
        let son_k = o.ekler.last().map_or("", |e| e.kimlik);
        if son_k == "Gen" && !matches!(o.kok.as_str(), "ben" | "sen" | "biz" | "siz") {
            2
        } else if matches!(o.tur, Tur::Isim | Tur::OzelIsim | Tur::Kisaltma)
            && matches!(ost, 1..=3)
            && !matches!(ocek & 15, 1 | 2 | 4 | 5)
            && !matches!(son_k, "Acc" | "Dat" | "Loc" | "Abl" | "Gen" | "Ins" | "Equ")
        {
            1
        } else {
            0
        }
    });
    f.extend([
        h(53, &[onceki_tamlayan, st, cek, son]),
        h(57, &[pst, pson, pcek, st, cek, son]),
        h(90, &[pst, st]),
        h(91, &[pson, st]),
        h(92, &[pst, cek, son]),
        h(93, &[pson, cek]),
    ]);
    if seviye < 4 {
        return;
    }
    let (sonraki_fiil, sag_ipucu, yuklem_mi, ykisi, yetken) = if let Some(bg) = c.baglam.get() {
        let (sf, si) = bg.maske.get(i + 1).map_or((0u64, 0u64), |&m| {
            let f_durum = if (m & M_SADECE_FIIL) != 0 && (m & M_ETKEN_FIIL) != 0 {
                2
            } else if (m & M_FIIL_VAR) != 0 {
                1
            } else {
                0
            };
            (f_durum, u64::from((m >> 9) & 15))
        });
        let ky = bg.alt_yuklem[i];
        let ymi = u64::from(i == ky || i == c.yuklem);
        let (yk, ye) = if ky < bg.maske.len() && ky != i {
            let ym = bg.maske[ky];
            (
                u64::from((ym >> 4) & 15),
                u64::from((ym & M_ETKEN_FIIL) != 0),
            )
        } else {
            (0, 0)
        };
        (sf, si, ymi, yk, ye)
    } else {
        (0, 0, u64::from(i == c.yuklem), 0, 0)
    };
    let son_yapim = a
        .ekler
        .iter()
        .rev()
        .find(|e| turetme_eki(e.kimlik))
        .map_or(EKSIZ, |e| fx(e.kimlik));
    f.extend([
        h(54, &[sonraki_fiil, onceki_tamlayan, st, cek, son]),
        h(58, &[yuklem_mi, st, son]),
        h(59, &[ykisi, yetken, onceki_tamlayan, cek, son]),
        h(68, &[sag_ipucu, st, cek, son]),
        h(69, &[sag_ipucu, tur_no(a.tur), son_yapim]),
    ]);
    if seviye < 5 {
        return;
    }
    let zb = c.zamir[i];
    let (tam, oz) = (u64::from(zb >> 4), u64::from(zb & 15));
    let (cogul, iyelik) = (cek >> 4, cek & 15);
    if iyelik != 0 {
        f.push(h(94, &[tam, oz, ykisi, onceki_tamlayan, iyelik]));
        if tam != 0 {
            f.push(h(63, &[tam, iyelik]));
            f.push(h(64, &[tam, cogul, iyelik]));
        }
        if oz != 0 {
            f.push(h(65, &[oz, onceki_tamlayan, iyelik]));
            f.push(h(66, &[oz, ykisi, onceki_tamlayan, iyelik]));
        }
        if ykisi != 0 {
            f.push(h(67, &[ykisi, onceki_tamlayan, iyelik]));
        }
    }
}

/// Lemma adayının türü: sözlükteki eksiz kelime, en derin kök, sözlükleşmiş ya da üretken türev.
fn aday_turu(duz: &str, a: &Analiz, sozlukte_bu_tur: bool) -> u64 {
    if a.kok == duz {
        if !a.ekler.is_empty() {
            2
        } else if sozlukte_bu_tur {
            1
        } else {
            5
        }
    } else if a.kok.chars().eq(a.lemma.chars().map(sapkasiz_harf)) {
        3
    } else if sozlukte_bu_tur {
        6
    } else {
        4
    }
}

/// Lemma kesim noktası için ek sınıfı bit maskesi.
#[inline]
pub(super) fn ek_sinifi(kimlik: &str) -> u8 {
    match kimlik {
        "Become" | "Acquire" => 1 << 0,
        "Caus" => 1 << 1,
        "Pass" => 1 << 2,
        "Ness" | "Dim" | "With" | "Without" | "Rel" | "Related" | "FitFor" | "JustLike" | "Agt"
        | "Ly" | "AsIf" => 1 << 3,
        "Inf1"
        | "Inf2"
        | "Inf3"
        | "ActOf"
        | "NotState"
        | "PastPart"
        | "FutPart"
        | "NarrPart"
        | "PresPart"
        | "AorPart"
        | "FeelLike"
        | "ByDoingSo"
        | "AfterDoingSo"
        | "When"
        | "While"
        | "SinceDoingSo"
        | "WithoutHavingDoneSo"
        | "WithoutBeingAbleToHaveDoneSo"
        | "AsLongAs"
        | "Adamantly" => 1 << 4,
        "Ord" | "Dist" => 1 << 5,
        "Able" | "Unable" | "Neg" | "EverSince" | "Repeat" | "Almost" | "Hastily" | "Stay"
        | "Start" => 1 << 6,
        _ => 1 << 7,
    }
}

/// Hal ekinin bit sırası (`1..=7`); hal eki değilse `0`.
#[inline]
pub(super) fn hal_kodu(kimlik: &str) -> u64 {
    match kimlik {
        "Dat" => 1,
        "Abl" => 2,
        "Ins" => 3,
        "Gen" => 4,
        "Loc" => 5,
        "Acc" => 6,
        "Equ" => 7,
        _ => 0,
    }
}

/// Fiilimsi ekinin sınıfı: `1` `-mAk`, `2` `-mA`, `3` diğer isim-fiiller, `4` sıfat-fiil, `5` zarf-fiil.
#[inline]
fn fiilimsi_sinifi(kimlik: &str) -> u64 {
    match kimlik {
        "Inf1" => 1,
        "Inf2" => 2,
        "Inf3" | "ActOf" | "NotState" => 3,
        "PastPart" | "FutPart" | "NarrPart" | "PresPart" | "AorPart" | "FeelLike" => 4,
        "ByDoingSo"
        | "AfterDoingSo"
        | "When"
        | "While"
        | "SinceDoingSo"
        | "WithoutHavingDoneSo"
        | "WithoutBeingAbleToHaveDoneSo"
        | "AsLongAs"
        | "Adamantly" => 5,
        _ => 0,
    }
}

/// Analizden kök türü, `son_tur()`, UD etkin tür, son yapım eki, fiilimsi sınıfı ve çekim özeti çıkarır.
#[inline]
pub(super) fn upos_analiz_ozeti(a: &Analiz) -> (u64, u64, u64, u64, u64, u64) {
    let kt = tur_no(a.tur);
    let kst = tur_no(a.son_tur());
    let mut son_yapim = EKSIZ;
    let mut fiilimsi = 0u64;
    let mut cekim = 0u64;
    let mut guncel_fiil = a.tur == Tur::Fiil;
    for e in &a.ekler {
        let k = e.kimlik;
        if turetme_eki(k) {
            son_yapim = fx(k);
            fiilimsi = fiilimsi_sinifi(k);
            cekim = 0;
            guncel_fiil = matches!(
                k,
                "Become"
                    | "Acquire"
                    | "Caus"
                    | "Pass"
                    | "Able"
                    | "Unable"
                    | "EverSince"
                    | "Repeat"
                    | "Almost"
                    | "Hastily"
                    | "Stay"
                    | "Start"
            );
        } else {
            match k {
                "A3pl" if !guncel_fiil => cekim |= 1,
                "P1sg" | "P2sg" | "P3sg" | "P1pl" | "P2pl" | "P3pl" => cekim |= 2,
                "Acc" | "Dat" | "Loc" | "Abl" | "Gen" | "Ins" | "Equ" => cekim |= 4,
                "Cop" => cekim |= 8,
                "Past" | "Narr" | "Cond" if !guncel_fiil => cekim |= 8,
                _ => {}
            }
        }
    }
    let udt = if fiilimsi != 0 {
        tur_no(Tur::Fiil)
    } else if kst == tur_no(Tur::Sifat) && (cekim & 7) != 0 {
        tur_no(Tur::Isim)
    } else {
        kst
    };
    (kt, kst, udt, son_yapim, fiilimsi, cekim)
}

/// Lemma modeli: kök özellikleri + aday türü, kesim noktası, türemiş tür ve komşu bağlamı.
pub fn ozellikler_lemma(
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) {
    let (son, dizi, _, _) = ozellikler_temel(c, i, a, onceki, f);
    let [w, w2, _, w4] = c.parca[i];
    let t = tur_no(a.tur);
    let st = tur_no(a.son_tur());
    let r = fx(&a.kok);
    let (kesilen, derin_tur, kesilen_say, kesilen_sinif, sozlukte_bu_tur) =
        c.kesim_bul(i, &a.kok, r, a.ekler.len(), t);
    let k = aday_turu(&c.duz[i], a, sozlukte_bu_tur);
    let ilk_ek = a.ekler.first().map_or(EKSIZ, |e| fx(e.kimlik));
    let kalan_sinif = u64::from(a.ekler.iter().fold(0u8, |s, e| s | ek_sinifi(e.kimlik)));
    let rk2 = fx(son_harfler(&a.kok, 2));
    let rk3 = fx(son_harfler(&a.kok, 3));
    let (_, nt_st, nt_tamlanan, nt_edilgen) = c.turler.get(i + 1).map_or((SON, SON, 0, 0), |&x| {
        (x, x & 0xfffff, (x >> 42) & 1, (x >> 40) & 1)
    });
    let (_, pt_st, pt_hal) = i.checked_sub(1).map_or((BAS, BAS, 0), |j| {
        let x = c.turler[j];
        (x, x & 0xfffff, (x >> 43) & 0x7f)
    });
    let bt = c.turler[i] & 0xfffff;
    let pson = onceki.map_or(BAS, son_ek);
    let p = i.checked_sub(1).map_or(BAS, |j| c.parca[j][0]);
    let n = c.parca.get(i + 1).map_or(SON, |x| x[0]);
    let uz = c.kucuk[i]
        .chars()
        .count()
        .saturating_sub(a.kok.chars().count())
        .min(8) as u64;
    f.extend([
        h(31, &[k]),
        h(32, &[k, t]),
        h(33, &[k, son]),
        h(34, &[k, uz]),
        h(35, &[k, r]),
        h(36, &[k, w]),
        h(37, &[k, bt]),
        h(38, &[k, nt_st]),
        h(39, &[k, pt_st]),
        h(40, &[k, pson]),
        h(41, &[k, p]),
        h(42, &[k, n]),
        h(43, &[k, w2]),
        h(44, &[k, w4, t]),
        h(45, &[k, ilk_ek]),
        h(46, &[k, st, ilk_ek]),
        h(47, &[k, rk2, ilk_ek]),
        h(48, &[k, rk3, t]),
        h(49, &[w, t, dizi]),
        h(70, &[k, kesilen]),
        h(71, &[k, kesilen, ilk_ek]),
        h(72, &[k, derin_tur, t, kesilen]),
        h(73, &[k, kesilen_say, t, st]),
        h(74, &[r, kesilen, ilk_ek]),
        h(75, &[r, nt_st]),
        h(76, &[t, nt_st, nt_tamlanan]),
        h(77, &[k, w, nt_edilgen]),
        h(78, &[k, w, pt_hal]),
        h(79, &[k, rk2, kesilen]),
        h(80, &[k, kesilen_sinif, kalan_sinif]),
        h(81, &[t, kesilen_sinif, kalan_sinif]),
        h(82, &[r, n]),
        h(83, &[r, p]),
        h(84, &[k, u64::from(sozlukte_bu_tur), kesilen, ilk_ek]),
    ]);
}

/// UD evrensel sözcük türleri.
pub const UPOS: [&str; 17] = [
    "ADJ", "ADP", "ADV", "AUX", "CCONJ", "DET", "INTJ", "NOUN", "NUM", "PART", "PRON", "PROPN",
    "PUNCT", "SCONJ", "SYM", "VERB", "X",
];

/// Kelimenin biçimi: rakam, noktalama, büyük harf, kesme işareti ve küçük harf.
fn sekil(w: &str) -> u64 {
    let ic = w.trim_start_matches(['"', '\'', '“', '‘', '«', '(', '[']);
    let bak = if ic.chars().any(char::is_alphanumeric) {
        ic
    } else {
        w
    };
    let kesmeli = bak.bytes().any(|b| b == b'\'') || bak.contains('’');
    let mut harfler = bak.chars();
    match harfler.next() {
        Some(c) if c.is_ascii_digit() => {
            if kesmeli {
                6
            } else if bak.ends_with('.') {
                7
            } else {
                1
            }
        }
        Some(c) if !c.is_alphanumeric() => {
            if bak.bytes().any(|b| b.is_ascii_digit()) {
                8
            } else {
                2
            }
        }
        Some(c) if c.is_uppercase() => {
            let tum_buyuk = harfler
                .filter(|x| x.is_alphabetic())
                .all(|x| !x.is_lowercase());
            match (tum_buyuk, kesmeli) {
                (true, false) => 3,
                (true, true) => 9,
                (false, false) => 4,
                (false, true) => 10,
            }
        }
        _ => {
            if kesmeli {
                11
            } else {
                5
            }
        }
    }
}

/// UPOS etiketleyici özellikleri (etiketten bağımsız; `upos_anahtar` etiketle birleştirir).
/// `kok`: kök modelinin seçtiği çözümleme; `t1`, `t2`: soldaki iki etiket.
pub fn upos_ozellikleri(
    c: &Cumle,
    i: usize,
    kok: Option<&Analiz>,
    t1: u64,
    t2: u64,
    f: &mut Vec<u64>,
) {
    f.clear();
    let [w, w2, w3, w4] = c.parca[i];
    let bi = sekil(c.ham[i]);
    let ham_m = c.turler[i];
    let m_st = ham_m & 0xfffff;
    let m_ud = (ham_m >> 20) & 0xfffff;
    let m_sozluk = (ham_m >> 41) & 1;
    let m_ozel = (ham_m >> 50) & 1;
    let ilk = u64::from(i == 0);
    let (p, p3, pm_st, pm_ud, pm_hal) = i.checked_sub(1).map_or((BAS, BAS, BAS, BAS, 0), |j| {
        let x = c.turler[j];
        (
            c.parca[j][0],
            c.parca[j][2],
            x & 0xfffff,
            (x >> 20) & 0xfffff,
            (x >> 43) & 0x7f,
        )
    });
    let (n, n3, nbi, nm_st, nm_ud, nm_tamlanan, nm_edilgen) =
        c.parca
            .get(i + 1)
            .map_or((SON, SON, SON, SON, SON, 0, 0), |x| {
                let y = c.turler[i + 1];
                (
                    x[0],
                    x[2],
                    sekil(c.ham[i + 1]),
                    y & 0xfffff,
                    (y >> 20) & 0xfffff,
                    (y >> 42) & 1,
                    (y >> 40) & 1,
                )
            });
    let (kt, kst, udt, son_yapim, fiilimsi, cekim, kson, kr, kd, ks) =
        kok.map_or((0, 0, 0, 0, 0, 0, 0, 0, 0, 7), |a| {
            let (d, _, _) = aday_ozeti(a);
            let (kt, kst, udt, sy, fl, ck) = upos_analiz_ozeti(a);
            (
                kt,
                kst,
                udt,
                sy,
                fl,
                ck,
                son_ek(a),
                fx(&a.kok),
                d,
                a.ekler.len().min(6) as u64,
            )
        });
    let uz = c.kucuk[i].chars().count().min(12) as u64;
    f.extend([
        h(100, &[]),
        h(101, &[w]),
        h(102, &[w2]),
        h(103, &[w3]),
        h(104, &[w4]),
        h(105, &[bi]),
        h(106, &[bi, ilk]),
        h(107, &[uz]),
        h(108, &[m_st]),
        h(109, &[kt]),
        h(110, &[kson]),
        h(111, &[kr]),
        h(112, &[kd]),
        h(113, &[ks, kst]),
        h(114, &[kt, kst, son_yapim]),
        h(115, &[m_st, kson]),
        h(116, &[m_st, w3]),
        h(117, &[p]),
        h(118, &[p3]),
        h(119, &[pm_st]),
        h(120, &[n]),
        h(121, &[n3]),
        h(122, &[nm_st]),
        h(123, &[t1]),
        h(124, &[t1, t2]),
        h(125, &[t1, w]),
        h(126, &[t1, w3]),
        h(127, &[t1, m_st]),
        h(128, &[t1, kson]),
        h(129, &[m_st, nm_st]),
        h(130, &[w, n]),
        h(131, &[p, w]),
        h(132, &[kst]),
        h(133, &[kst, kson]),
        h(134, &[t1, kst]),
        h(135, &[kst, nm_st]),
        h(136, &[kst, w3]),
        h(137, &[kst, pm_st]),
        h(138, &[bi, ilk, kt, kst]),
        h(139, &[m_ud]),
        h(140, &[udt]),
        h(141, &[udt, son_yapim, cekim]),
        h(142, &[udt, m_sozluk, son_yapim]),
        h(143, &[fiilimsi, m_sozluk, cekim]),
        h(144, &[kst, cekim, kson]),
        h(145, &[t1, udt]),
        h(146, &[udt, nm_ud]),
        h(147, &[pm_ud, udt]),
        h(148, &[fiilimsi, kson, nm_ud]),
        h(149, &[t1, t2, udt]),
        h(150, &[kst, pm_hal]),
        h(151, &[udt, nm_st, nm_tamlanan]),
        h(152, &[bi, ilk, udt, m_sozluk]),
        h(153, &[bi, ilk, m_ozel, m_st]),
        h(154, &[m_ozel, kson]),
        h(155, &[udt, nm_edilgen]),
        h(156, &[kt, kson]),
        h(157, &[t1, bi, ilk]),
        h(158, &[bi, ilk, nbi]),
        h(159, &[kr, kst, son_yapim, cekim]),
    ]);
    if fiilimsi == 0 {
        f.extend([
            h(160, &[w, nm_ud]),
            h(161, &[w, pm_ud]),
            h(162, &[w, pm_hal]),
            h(163, &[w, nm_edilgen]),
        ]);
    }
}

/// Özellik + etiket → ağırlık anahtarı: alt 5 bit etiket, üst bitler özellik.
#[inline]
pub fn upos_anahtar(f: u64, etiket: usize) -> u64 {
    (f & !31) | etiket as u64
}
