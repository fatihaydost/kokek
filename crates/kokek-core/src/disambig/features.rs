//! Feature extraction for morphological disambiguation, UD lemma selection, and UPOS tagging.

use crate::automaton::{Analysis, turetme_eki};
use crate::lexicon::binutil::fnv1a_64;
use crate::lexicon::{Pos, PronounKind, fx, tur_no};
use crate::phonology::{kucult, sapkasiz_harf};

use super::context::{Cumle, M_ETKEN_FIIL, M_FIIL_VAR, M_SADECE_FIIL};

const CARPAN: u64 = 0x51_7c_c1_b7_27_22_0a_95;
/// Cümle sınırı ve eksiz aday için ayrılmış parça değerleri.
pub(super) const BAS: u64 = 0x9e37_79b9_7f4a_7c15;
pub(super) const SON: u64 = 0xc2b3_e1f7_3a5d_9b01;
pub(super) const EKSIZ: u64 = 0x7a1f_0c35_d2e4_8b63;

/// Canonical ASCII schema descriptor for legacy [`FeatureSchema::V2Full`] (`L5`).
pub const ANALYSIS_SCHEMA_DESC_V2: &[u8] =
    b"kokek:kkm1:analysis:v1|fx=517cc1b727220a95|pos=1..19|tpl=1..21,51..59,63..69,90..94";

/// Canonical ASCII schema descriptor for [`FeatureSchema::V3Pruned`] (`L3 + h(63,64)`).
pub const ANALYSIS_SCHEMA_DESC_V3: &[u8] =
    b"kokek:kkm1:analysis:v3|fx=517cc1b727220a95|pos=1..19|tpl=1..21,51..53,55..57,63..64,90..93";

/// Deterministic 64-bit FNV-1a schema hash for legacy [`FeatureSchema::V2Full`].
pub const ANALYSIS_SCHEMA_HASH_V2: u64 = fnv1a_64(ANALYSIS_SCHEMA_DESC_V2);

/// Deterministic 64-bit FNV-1a schema hash for [`FeatureSchema::V3Pruned`].
pub const ANALYSIS_SCHEMA_HASH_V3: u64 = fnv1a_64(ANALYSIS_SCHEMA_DESC_V3);

/// Feature template schema for morphological analysis disambiguation (`secim.kkm1`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FeatureSchema {
    /// Legacy full L5 template set (`h(1..21, 51..59, 63..69, 90..94)`), requiring the
    /// whole-sentence `AdayBaglami` pre-pass.
    V2Full,
    /// Ablation-pruned v0.3 template set (`h(1..21, 51..53, 55..57, 63..64, 90..93)`): L3 +
    /// local genitive-possessive agreement `h(63, 64)`, requiring no `AdayBaglami` pre-pass.
    #[default]
    V3Pruned,
}

impl FeatureSchema {
    /// Canonical ASCII schema descriptor hashed into `KKM1::schema_hash`.
    #[inline]
    pub const fn descriptor(self) -> &'static [u8] {
        match self {
            Self::V2Full => ANALYSIS_SCHEMA_DESC_V2,
            Self::V3Pruned => ANALYSIS_SCHEMA_DESC_V3,
        }
    }

    /// Deterministic 64-bit FNV-1a `KKM1::schema_hash` for this feature schema.
    #[inline]
    pub const fn schema_hash(self) -> u64 {
        match self {
            Self::V2Full => ANALYSIS_SCHEMA_HASH_V2,
            Self::V3Pruned => ANALYSIS_SCHEMA_HASH_V3,
        }
    }

    /// Returns whether this schema reads the whole-sentence candidate context (`Cumle::baglam`).
    #[inline]
    pub const fn needs_candidate_context(self) -> bool {
        match self {
            Self::V2Full => true,
            Self::V3Pruned => false,
        }
    }

    /// Extracts morphological disambiguation features for candidate `a` at token position `i`.
    #[inline]
    pub fn extract(
        self,
        c: &Cumle,
        i: usize,
        a: &Analysis,
        onceki: Option<&Analysis>,
        f: &mut Vec<u64>,
    ) {
        match self {
            Self::V2Full => ozellikler_seviye(5, c, i, a, onceki, f),
            Self::V3Pruned => ozellikler_v3_pruned(c, i, a, onceki, f),
        }
    }
}

/// Özellik çıkarıcı imzası.
pub type OzellikFn = fn(&Cumle, usize, &Analysis, Option<&Analysis>, &mut Vec<u64>);

pub fn tur_adi(t: Pos) -> &'static str {
    t.as_tr_str()
}

/// Özellik hash'i: etiket numarası ve önceden hesaplanmış parçalar (dize işi yok).
#[inline]
pub(super) fn h(etiket: u64, parcalar: &[u64]) -> u64 {
    parcalar.iter().fold(etiket.wrapping_mul(CARPAN), |s, p| {
        (s.rotate_left(5) ^ p).wrapping_mul(CARPAN)
    })
}

#[inline]
fn son_ek(a: &Analysis) -> u64 {
    a.morphemes.last().map_or(EKSIZ, |e| fx(e.id.as_str()))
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
pub(super) fn aday_ozeti(a: &Analysis) -> (u64, u64, u64) {
    let mut dizi = 0u64;
    let mut st = a.pos;
    let mut cogul = 0u64;
    let mut iyelik = 0u64;
    let mut onceki = "";
    for e in &a.morphemes {
        let k = e.id.as_str();
        dizi = (dizi.rotate_left(5) ^ fx(k)).wrapping_mul(CARPAN);
        match k {
            "Become" | "Acquire" | "Caus" | "Pass" | "Able" | "Unable" | "EverSince" | "Repeat"
            | "Almost" | "Hastily" | "Stay" | "Start" => {
                st = Pos::Verb;
                cogul = 0;
                iyelik = 0;
            }
            "Inf1" | "Inf2" | "Inf3" | "ActOf" | "NotState" | "Ness" | "Dim" | "Agt" => {
                st = Pos::Noun;
                cogul = 0;
                iyelik = 0;
            }
            "With" | "Without" | "FitFor" | "JustLike" | "Related" | "PastPart" | "FutPart"
            | "NarrPart" | "AorPart" | "PresPart" | "FeelLike" => {
                st = Pos::Adjective;
                cogul = 0;
                iyelik = 0;
            }
            "Rel" => {
                st = if onceki == "Gen" && !matches!(a.pos, Pos::Pronoun(_)) {
                    Pos::Pronoun(PronounKind::Other)
                } else {
                    Pos::Adjective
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
                st = Pos::Adverb;
                cogul = 0;
                iyelik = 0;
            }
            "AsIf" => {
                if st != Pos::Adjective {
                    st = Pos::Adverb;
                }
                cogul = 0;
                iyelik = 0;
            }
            "A3pl" if st != Pos::Verb => {
                if matches!(st, Pos::Adjective | Pos::Numeral | Pos::Postposition) {
                    st = Pos::Noun;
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
                if matches!(st, Pos::Adjective | Pos::Numeral | Pos::Postposition) {
                    st = Pos::Noun;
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
    pub(super) tamlayan: u64,
}

impl SecimAdayOzeti {
    #[inline]
    pub(super) fn cikar(a: &Analysis) -> Self {
        let t = tur_no(a.pos);
        let r = fx(&a.root);
        let son = son_ek(a);
        let (dizi, st, cek) = aday_ozeti(a);
        let ek_say = a.morphemes.len().min(6) as u64;
        let son_k = a.morphemes.last().map_or("", |e| e.id.as_str());
        let tamlayan =
            if son_k == "Gen" && !matches!(a.root.as_str(), "ben" | "sen" | "biz" | "siz") {
                2
            } else if matches!(a.pos, Pos::Noun | Pos::ProperNoun | Pos::Abbreviation)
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
            tamlayan,
        }
    }
}

/// Kök ve lemma modellerinin ortak temel özellikleri (`baglam` hücresinden bağımsız).
fn ozellikler_temel(
    c: &Cumle,
    i: usize,
    a: &Analysis,
    onceki: Option<&Analysis>,
    f: &mut Vec<u64>,
) -> (u64, u64, u64, u64) {
    ozellikler_temel_seviye(5, c, i, a, onceki, f)
}

fn ozellikler_temel_seviye(
    seviye: u8,
    c: &Cumle,
    i: usize,
    a: &Analysis,
    onceki: Option<&Analysis>,
    f: &mut Vec<u64>,
) -> (u64, u64, u64, u64) {
    f.clear();
    let [w, _, w3, _] = c.parca[i];
    let t = tur_no(a.pos);
    let r = fx(&a.root);
    let son = son_ek(a);
    let (dizi, st, cek) = aday_ozeti(a);
    let ilk = u64::from(i == 0);
    let buyuk = u64::from(c.buyuk[i]);
    let ek_say = a.morphemes.len().min(6) as u64;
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
            onceki.map_or((BAS, BAS, BAS), |o| (tur_no(o.pos), son_ek(o), fx(&o.root)));
        f.extend([h(19, &[pt, t]), h(20, &[pt, pson, t, son]), h(21, &[pr, r])]);
    }
    (son, dizi, st, cek)
}

/// `i`. kelimenin `a` adayının varsayılan (`FeatureSchema::V3Pruned`) özellikleri;
/// `onceki` soldaki seçilmiş çözümleme (`AdayBaglami` gerektirmez).
pub fn ozellikler(c: &Cumle, i: usize, a: &Analysis, onceki: Option<&Analysis>, f: &mut Vec<u64>) {
    ozellikler_v3_pruned(c, i, a, onceki, f);
}

/// `FeatureSchema::V3Pruned`: L3 (`h(1..21, 51..53, 55..57, 90..93)`) + yakın tamlayan-iyelik
/// uyumu `h(63, 64)` (`AdayBaglami` gerektirmez).
#[inline(always)]
pub(super) fn ozellikler_v3_pruned(
    c: &Cumle,
    i: usize,
    a: &Analysis,
    onceki: Option<&Analysis>,
    f: &mut Vec<u64>,
) {
    let (_, _, cek, _) = ozellikler_l3_ic(c, i, a, onceki, f);
    let (cogul, iyelik) = (cek >> 4, cek & 15);
    let tam = u64::from(c.zamir[i] >> 4);
    if iyelik != 0 && tam != 0 {
        f.push(h(63, &[tam, iyelik]));
        f.push(h(64, &[tam, cogul, iyelik]));
    }
}

#[inline(always)]
fn onceki_tamlayan_kodu(onceki: Option<&Analysis>) -> u64 {
    onceki.map_or(0u64, |o| {
        let (_, ost, ocek) = aday_ozeti(o);
        let son_k = o.morphemes.last().map_or("", |e| e.id.as_str());
        if son_k == "Gen" && !matches!(o.root.as_str(), "ben" | "sen" | "biz" | "siz") {
            2
        } else if matches!(o.pos, Pos::Noun | Pos::ProperNoun | Pos::Abbreviation)
            && matches!(ost, 1..=3)
            && !matches!(ocek & 15, 1 | 2 | 4 | 5)
            && !matches!(son_k, "Acc" | "Dat" | "Loc" | "Abl" | "Gen" | "Ins" | "Equ")
        {
            1
        } else {
            0
        }
    })
}

/// Seviye 3 (L3: `h(1..21, 51..53, 55..57, 90..93)`) özelliklerini yazar ve `(son, st, cek, onceki_tamlayan)` döndürür.
#[inline(always)]
fn ozellikler_l3_ic(
    c: &Cumle,
    i: usize,
    a: &Analysis,
    onceki: Option<&Analysis>,
    f: &mut Vec<u64>,
) -> (u64, u64, u64, u64) {
    let (son, _, st, cek) = ozellikler_temel_seviye(3, c, i, a, onceki, f);
    let ilk = u64::from(i == 0);
    let buyuk = u64::from(c.buyuk[i]);
    let p2 = i.checked_sub(1).map_or(BAS, |j| c.parca[j][1]);
    let n2 = c.parca.get(i + 1).map_or(SON, |x| x[1]);
    let (pst, pson, pcek) = onceki.map_or((BAS, BAS, BAS), |o| {
        let (_, ost, ocek) = aday_ozeti(o);
        (ost, son_ek(o), ocek)
    });
    let onceki_tamlayan = onceki_tamlayan_kodu(onceki);
    f.extend([
        h(51, &[st, cek, son]),
        h(52, &[buyuk, ilk, st, cek, son]),
        h(55, &[p2, st, cek, son]),
        h(56, &[n2, st, cek, son]),
        h(53, &[onceki_tamlayan, st, cek, son]),
        h(57, &[pst, pson, pcek, st, cek, son]),
        h(90, &[pst, st]),
        h(91, &[pson, st]),
        h(92, &[pst, cek, son]),
        h(93, &[pson, cek]),
    ]);
    (son, st, cek, onceki_tamlayan)
}

/// L3 tabanı üzerine `AdayBaglami` gerektirmeyen aday şablon kombinasyonları (J7 dev ablasyonu için).
/// `bayraklar`: bit 0 = `h(63,64)`, bit 1 = `h(65)`, bit 2 = `h(58)` (yalnız cümle sonu).
#[cfg(feature = "train-hooks")]
#[inline(always)]
pub(super) fn ozellikler_l3_aday(
    bayraklar: u8,
    c: &Cumle,
    i: usize,
    a: &Analysis,
    onceki: Option<&Analysis>,
    f: &mut Vec<u64>,
) {
    let ek_63_64 = (bayraklar & 1) != 0;
    let ek_65 = (bayraklar & 2) != 0;
    let ek_58_cumle = (bayraklar & 4) != 0;
    let (son, st, cek, onceki_tamlayan) = ozellikler_l3_ic(c, i, a, onceki, f);
    if ek_58_cumle {
        f.push(h(58, &[u64::from(i == c.yuklem), st, son]));
    }
    if ek_63_64 || ek_65 {
        let zb = c.zamir[i];
        let (tam, oz) = (u64::from(zb >> 4), u64::from(zb & 15));
        let (cogul, iyelik) = (cek >> 4, cek & 15);
        if iyelik != 0 {
            if ek_63_64 && tam != 0 {
                f.push(h(63, &[tam, iyelik]));
                f.push(h(64, &[tam, cogul, iyelik]));
            }
            if ek_65 && oz != 0 {
                f.push(h(65, &[oz, onceki_tamlayan, iyelik]));
            }
        }
    }
}

#[inline(always)]
pub(super) fn ozellikler_seviye(
    seviye: u8,
    c: &Cumle,
    i: usize,
    a: &Analysis,
    onceki: Option<&Analysis>,
    f: &mut Vec<u64>,
) {
    if seviye < 3 {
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
        return;
    }
    let (son, st, cek, onceki_tamlayan) = ozellikler_l3_ic(c, i, a, onceki, f);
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
        .morphemes
        .iter()
        .rev()
        .find(|e| e.id.is_derivational())
        .map_or(EKSIZ, |e| fx(e.id.as_str()));
    f.extend([
        h(54, &[sonraki_fiil, onceki_tamlayan, st, cek, son]),
        h(58, &[yuklem_mi, st, son]),
        h(59, &[ykisi, yetken, onceki_tamlayan, cek, son]),
        h(68, &[sag_ipucu, st, cek, son]),
        h(69, &[sag_ipucu, tur_no(a.pos), son_yapim]),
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
fn aday_turu(duz: &str, a: &Analysis, sozlukte_bu_tur: bool) -> u64 {
    if a.root == duz {
        if !a.morphemes.is_empty() {
            2
        } else if sozlukte_bu_tur {
            1
        } else {
            5
        }
    } else if a
        .root
        .chars()
        .eq(a.dictionary_form.chars().map(sapkasiz_harf))
    {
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

/// Analizden kök türü, `derived_pos()`, UD etkin tür, son yapım eki, fiilimsi sınıfı ve çekim özeti çıkarır.
#[inline]
pub(super) fn upos_analiz_ozeti(a: &Analysis) -> (u64, u64, u64, u64, u64, u64) {
    let kt = tur_no(a.pos);
    let kst = tur_no(a.derived_pos());
    let mut son_yapim = EKSIZ;
    let mut fiilimsi = 0u64;
    let mut cekim = 0u64;
    let mut guncel_fiil = a.pos == Pos::Verb;
    for e in &a.morphemes {
        let k = e.id.as_str();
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
        tur_no(Pos::Verb)
    } else if kst == tur_no(Pos::Adjective) && (cekim & 7) != 0 {
        tur_no(Pos::Noun)
    } else {
        kst
    };
    (kt, kst, udt, son_yapim, fiilimsi, cekim)
}

/// Lemma modeli: kök özellikleri + aday türü, kesim noktası, türemiş tür ve komşu bağlamı.
pub fn ozellikler_lemma(
    c: &Cumle,
    i: usize,
    a: &Analysis,
    onceki: Option<&Analysis>,
    f: &mut Vec<u64>,
) {
    let (son, dizi, _, _) = ozellikler_temel(c, i, a, onceki, f);
    let [w, w2, _, w4] = c.parca[i];
    let t = tur_no(a.pos);
    let st = tur_no(a.derived_pos());
    let r = fx(&a.root);
    let (kesilen, derin_tur, kesilen_say, kesilen_sinif, sozlukte_bu_tur) =
        c.kesim_bul(i, &a.root, r, a.morphemes.len(), t);
    let k = aday_turu(&c.duz[i], a, sozlukte_bu_tur);
    let ilk_ek = a.morphemes.first().map_or(EKSIZ, |e| fx(e.id.as_str()));
    let kalan_sinif = u64::from(
        a.morphemes
            .iter()
            .fold(0u8, |s, e| s | ek_sinifi(e.id.as_str())),
    );
    let rk2 = fx(son_harfler(&a.root, 2));
    let rk3 = fx(son_harfler(&a.root, 3));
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
        .saturating_sub(a.root.chars().count())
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

/// Konum `i` için `t1`/`t2` geçiş özelliklerinde tekrar kullanılan önceden hesaplanmış özet.
#[derive(Clone, Copy)]
pub(super) struct UposKonumOzeti {
    pub(super) w: u64,
    pub(super) w3: u64,
    pub(super) bi: u64,
    pub(super) ilk: u64,
    pub(super) m_st: u64,
    pub(super) kson: u64,
    pub(super) kst: u64,
    pub(super) udt: u64,
}

/// Emisyon özelliklerini (`t1`, `t2`'den tamamen bağımsız) `f`'ye yazar ve geçişler için
/// konum özetini döndürür.
pub(super) fn upos_emisyon_ve_ozet(
    c: &Cumle,
    i: usize,
    kok: Option<&Analysis>,
    f: &mut Vec<u64>,
) -> UposKonumOzeti {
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
                fx(&a.root),
                d,
                a.morphemes.len().min(6) as u64,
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
        h(129, &[m_st, nm_st]),
        h(130, &[w, n]),
        h(131, &[p, w]),
        h(132, &[kst]),
        h(133, &[kst, kson]),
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
        h(146, &[udt, nm_ud]),
        h(147, &[pm_ud, udt]),
        h(148, &[fiilimsi, kson, nm_ud]),
        h(150, &[kst, pm_hal]),
        h(151, &[udt, nm_st, nm_tamlanan]),
        h(152, &[bi, ilk, udt, m_sozluk]),
        h(153, &[bi, ilk, m_ozel, m_st]),
        h(154, &[m_ozel, kson]),
        h(155, &[udt, nm_edilgen]),
        h(156, &[kt, kson]),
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
    UposKonumOzeti {
        w,
        w3,
        bi,
        ilk,
        m_st,
        kson,
        kst,
        udt,
    }
}

#[inline]
fn upos_konum_ozeti(c: &Cumle, i: usize, kok: Option<&Analysis>) -> UposKonumOzeti {
    let [w, _, w3, _] = c.parca[i];
    let bi = sekil(c.ham[i]);
    let m_st = c.turler[i] & 0xfffff;
    let ilk = u64::from(i == 0);
    let (kst, udt, kson) = kok.map_or((0, 0, 0), |a| {
        let (_, kst, udt, _, _, _) = upos_analiz_ozeti(a);
        (kst, udt, son_ek(a))
    });
    UposKonumOzeti {
        w,
        w3,
        bi,
        ilk,
        m_st,
        kson,
        kst,
        udt,
    }
}

/// Önceden çıkarılmış konum özetiyle 8 adet 1. derece (`t1`) geçiş özelliği.
#[inline]
pub(super) fn upos_gecis1_dizi(oz: &UposKonumOzeti, t1: u64) -> [u64; 8] {
    [
        h(123, &[t1]),
        h(125, &[t1, oz.w]),
        h(126, &[t1, oz.w3]),
        h(127, &[t1, oz.m_st]),
        h(128, &[t1, oz.kson]),
        h(134, &[t1, oz.kst]),
        h(145, &[t1, oz.udt]),
        h(157, &[t1, oz.bi, oz.ilk]),
    ]
}

/// Önceden çıkarılmış konum özetiyle 2 adet 2. derece (`t1`, `t2`) geçiş özelliği.
#[inline]
pub(super) fn upos_gecis2_dizi(oz: &UposKonumOzeti, t1: u64, t2: u64) -> [u64; 2] {
    [h(124, &[t1, t2]), h(149, &[t1, t2, oz.udt])]
}

/// UPOS emisyon özellikleri: `t1` ve `t2`'den tamamen bağımsız, kelime başına 1 kez hesaplanır.
pub fn upos_ozellikleri_emisyon(c: &Cumle, i: usize, kok: Option<&Analysis>, f: &mut Vec<u64>) {
    let _ = upos_emisyon_ve_ozet(c, i, kok, f);
}

/// UPOS 1. derece geçiş özellikleri: yalnız `t1`'e bağlı 8 öznitelik (`h(123, 125..128, 134, 145, 157)`).
pub fn upos_ozellikleri_gecis1(
    c: &Cumle,
    i: usize,
    kok: Option<&Analysis>,
    t1: u64,
    f: &mut Vec<u64>,
) {
    f.clear();
    let oz = upos_konum_ozeti(c, i, kok);
    f.extend(upos_gecis1_dizi(&oz, t1));
}

/// UPOS 2. derece geçiş özellikleri: `(t1, t2)`'ye bağlı 2 öznitelik (`h(124, 149)`).
pub fn upos_ozellikleri_gecis2(
    c: &Cumle,
    i: usize,
    kok: Option<&Analysis>,
    t1: u64,
    t2: u64,
    f: &mut Vec<u64>,
) {
    f.clear();
    let oz = upos_konum_ozeti(c, i, kok);
    f.extend(upos_gecis2_dizi(&oz, t1, t2));
}

/// UPOS etiketleyici özellikleri (etiketten bağımsız; `upos_anahtar` etiketle birleştirir).
/// `kok`: kök modelinin seçtiği çözümleme; `t1`, `t2`: soldaki iki etiket.
pub fn upos_ozellikleri(
    c: &Cumle,
    i: usize,
    kok: Option<&Analysis>,
    t1: u64,
    t2: u64,
    f: &mut Vec<u64>,
) {
    let oz = upos_emisyon_ve_ozet(c, i, kok, f);
    f.extend(upos_gecis1_dizi(&oz, t1));
    f.extend(upos_gecis2_dizi(&oz, t1, t2));
}

/// Özellik + etiket → ağırlık anahtarı: alt 5 bit etiket, üst bitler özellik.
#[inline]
pub fn upos_anahtar(f: u64, etiket: usize) -> u64 {
    (f & !31) | etiket as u64
}
