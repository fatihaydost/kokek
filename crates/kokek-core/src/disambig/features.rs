//! Feature extraction for morphological disambiguation, UD lemma selection, and UPOS tagging.

use crate::automaton::{Analysis, MorphemeId, derived_pos_step, turetme_eki};
use crate::lexicon::binutil::fnv1a_64;
use crate::lexicon::{Pos, PronounKind, fx, tur_no};
use crate::phonology::{kucult, sapkasiz_harf};
use crate::ud::sayi_temel_koku;

use super::context::{Cumle, M_ETKEN_FIIL, M_FIIL_VAR, M_SADECE_FIIL, ek_sinifi_id};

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
pub(crate) fn son_harfler(s: &str, n: usize) -> &str {
    if s.is_ascii() {
        return &s[s.len().saturating_sub(n)..];
    }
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

/// `MorphemeId` tabanlı sıfır dize karmalı fiilimsi sınıfı (`fiilimsi_sinifi` ile birebir).
#[inline(always)]
const fn fiilimsi_sinifi_id(id: MorphemeId) -> u8 {
    use MorphemeId::*;
    match id {
        Inf1 => 1,
        Inf2 => 2,
        Inf3 | ActOf | NotState => 3,
        PastPart | FutPart | NarrPart | PresPart | AorPart | FeelLike => 4,
        ByDoingSo
        | AfterDoingSo
        | When
        | While
        | SinceDoingSo
        | WithoutHavingDoneSo
        | WithoutBeingAbleToHaveDoneSo
        | AsLongAs
        | Adamantly => 5,
        _ => 0,
    }
}

/// `Cumle::turleri_kur_ic` için sıfır dize karmalı tek-geçişli özet:
/// `(kst, udt, cekim, has_pass, has_deriv)` (`upos_analiz_ozeti` ile bit-birebir).
#[inline]
pub(super) fn upos_turler_ozeti(a: &Analysis) -> (u64, u64, u64, bool, bool) {
    use MorphemeId::*;
    let mut cur_pos = a.pos;
    let mut fiilimsi = 0u8;
    let mut cekim = 0u64;
    let mut guncel_fiil = a.pos == Pos::Verb;
    let mut has_pass = false;
    let mut has_deriv = false;
    for e in &a.morphemes {
        let id = e.id;
        cur_pos = derived_pos_step(cur_pos, id);
        if id == Pass {
            has_pass = true;
        }
        if id.is_derivational() {
            has_deriv = true;
            fiilimsi = fiilimsi_sinifi_id(id);
            cekim = 0;
            guncel_fiil = matches!(
                id,
                Become
                    | Acquire
                    | Caus
                    | Pass
                    | Able
                    | Unable
                    | EverSince
                    | Repeat
                    | Almost
                    | Hastily
                    | Stay
                    | Start
            );
        } else {
            match id {
                A3pl if !guncel_fiil => cekim |= 1,
                P1sg | P2sg | P3sg | P1pl | P2pl | P3pl => cekim |= 2,
                Acc | Dat | Loc | Abl | Gen | Ins | Equ => cekim |= 4,
                Cop => cekim |= 8,
                Past | Narr | Cond if !guncel_fiil => cekim |= 8,
                _ => {}
            }
        }
    }
    let kst = tur_no(cur_pos);
    let udt = if fiilimsi != 0 {
        tur_no(Pos::Verb)
    } else if kst == tur_no(Pos::Adjective) && (cekim & 7) != 0 {
        tur_no(Pos::Noun)
    } else {
        kst
    };
    (kst, udt, cekim, has_pass, has_deriv)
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

/// Konum `i` için `ozellikler_lemma_hizli` sabit bağlamı (adaylar arasında tek kez hesaplanır).
#[derive(Clone, Copy)]
pub(super) struct LemmaKonumBaglami<'a> {
    pub(super) w: u64,
    pub(super) w2: u64,
    pub(super) w3: u64,
    pub(super) w4: u64,
    pub(super) ilk: u64,
    pub(super) buyuk: u64,
    pub(super) p: u64,
    pub(super) p2: u64,
    pub(super) n: u64,
    pub(super) n3: u64,
    pub(super) pt: u64,
    pub(super) pson: u64,
    pub(super) pr: u64,
    pub(super) bt: u64,
    pub(super) nt_st: u64,
    pub(super) nt_tamlanan: u64,
    pub(super) nt_edilgen: u64,
    pub(super) pt_st: u64,
    pub(super) pt_hal: u64,
    pub(super) kucuk_chars: usize,
    pub(super) duz: &'a str,
}

impl<'a> LemmaKonumBaglami<'a> {
    #[inline]
    pub(super) fn cikar(c: &'a Cumle<'a>, i: usize, onceki: Option<&Analysis>) -> Self {
        let [w, w2, w3, w4] = c.parca[i];
        let ilk = u64::from(i == 0);
        let buyuk = u64::from(c.buyuk[i]);
        let (p, p2) = i
            .checked_sub(1)
            .map_or((BAS, BAS), |j| (c.parca[j][0], c.parca[j][1]));
        let (n, n3) = c.parca.get(i + 1).map_or((SON, SON), |x| (x[0], x[2]));
        let (pt, pson, pr) = onceki.map_or((BAS, BAS, BAS), |o| {
            let pson = o.morphemes.last().map_or(EKSIZ, |e| e.id.fx_hash());
            (tur_no(o.pos), pson, fx(&o.root))
        });
        let (nt_st, nt_tamlanan, nt_edilgen) = c.turler.get(i + 1).map_or((SON, 0, 0), |&x| {
            (x & 0xfffff, (x >> 42) & 1, (x >> 40) & 1)
        });
        let (pt_st, pt_hal) = i.checked_sub(1).map_or((BAS, 0), |j| {
            let x = c.turler[j];
            (x & 0xfffff, (x >> 43) & 0x7f)
        });
        let bt = c.turler[i] & 0xfffff;
        let kucuk_chars = c
            .char_len
            .get(i)
            .copied()
            .map_or_else(|| c.kucuk[i].chars().count(), usize::from);
        Self {
            w,
            w2,
            w3,
            w4,
            ilk,
            buyuk,
            p,
            p2,
            n,
            n3,
            pt,
            pson,
            pr,
            bt,
            nt_st,
            nt_tamlanan,
            nt_edilgen,
            pt_st,
            pt_hal,
            kucuk_chars,
            duz: c.duz_at(i).unwrap_or(""),
        }
    }

    #[cfg(feature = "ud")]
    #[inline(always)]
    pub(super) fn context_keys_t(&self, t: u64) -> [u64; 5] {
        [
            h(12, &[self.buyuk, self.ilk, t]),
            h(14, &[self.p, t]),
            h(17, &[self.n, t]),
            h(19, &[self.pt, t]),
            h(76, &[t, self.nt_st, self.nt_tamlanan]),
        ]
    }

    #[cfg(feature = "ud")]
    #[inline(always)]
    pub(super) fn context_keys_r(&self, r: u64) -> [u64; 5] {
        [
            h(15, &[self.p, r]),
            h(21, &[self.pr, r]),
            h(75, &[r, self.nt_st]),
            h(82, &[r, self.n]),
            h(83, &[r, self.p]),
        ]
    }

    #[cfg(feature = "ud")]
    #[inline(always)]
    pub(super) fn context_keys_tson(&self, t: u64, son: u64) -> [u64; 3] {
        [
            h(16, &[self.p2, t, son]),
            h(18, &[self.n3, t, son]),
            h(20, &[self.pt, self.pson, t, son]),
        ]
    }

    #[cfg(feature = "ud")]
    #[inline(always)]
    pub(super) fn context_keys_k(&self, k: u64) -> [u64; 7] {
        [
            h(38, &[k, self.nt_st]),
            h(39, &[k, self.pt_st]),
            h(40, &[k, self.pson]),
            h(41, &[k, self.p]),
            h(42, &[k, self.n]),
            h(77, &[k, self.w, self.nt_edilgen]),
            h(78, &[k, self.w, self.pt_hal]),
        ]
    }
}

/// Tek ters geçişte `root` için `(son_2_hash, son_3_hash, char_len)` döndürür.
#[inline]
fn kok_son23_ve_uz(s: &str) -> (u64, u64, usize) {
    if s.is_ascii() {
        let n = s.len();
        return (
            fx(&s[n.saturating_sub(2)..]),
            fx(&s[n.saturating_sub(3)..]),
            n,
        );
    }
    let mut b2 = 0usize;
    let mut b3 = 0usize;
    let mut seen = 0usize;
    for (idx, _) in s.char_indices().rev() {
        seen += 1;
        if seen == 2 {
            b2 = idx;
        } else if seen == 3 {
            b3 = idx;
        }
    }
    (fx(&s[b2..]), fx(&s[b3..]), seen)
}

/// Bir kelimenin tek bir Havuz-3 lemma adayı için bağlamdan tamamen bağımsız 35 `lemma.kkm1`
/// öznitelik anahtarını ve `(t, r, son, k)` özetini döndürür (`ozellikler_lemma` ile bit-birebir).
#[cfg(feature = "ud")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn lemma_static_keys(
    parca: [u64; 4],
    bt: u64,
    kucuk_chars: usize,
    duz: &str,
    a: &Analysis,
    kesilen: u64,
    derin_tur: u64,
    kesilen_say: u64,
    kesilen_sinif: u64,
    sozlukte_bu_tur: bool,
) -> ([u64; 35], u8, u64, u64, u8) {
    use MorphemeId::*;
    let [w, w2, w3, w4] = parca;
    let t = tur_no(a.pos);
    let r = fx(&a.root);
    let mut dizi = 0u64;
    let mut st_aday = a.pos;
    let mut st_der = a.pos;
    let mut kalan_sinif = 0u8;
    let mut onceki_id = Zero;
    for e in &a.morphemes {
        let id = e.id;
        dizi = (dizi.rotate_left(5) ^ id.fx_hash()).wrapping_mul(CARPAN);
        st_der = derived_pos_step(st_der, id);
        kalan_sinif |= ek_sinifi_id(id);
        match id {
            Become | Acquire | Caus | Pass | Able | Unable | EverSince | Repeat | Almost
            | Hastily | Stay | Start => st_aday = Pos::Verb,
            Inf1 | Inf2 | Inf3 | ActOf | NotState | Ness | Dim | Agt => st_aday = Pos::Noun,
            With | Without | FitFor | JustLike | Related | PastPart | FutPart | NarrPart
            | AorPart | PresPart | FeelLike => st_aday = Pos::Adjective,
            Rel => {
                st_aday = if onceki_id == Gen && !matches!(a.pos, Pos::Pronoun(_)) {
                    Pos::Pronoun(PronounKind::Other)
                } else {
                    Pos::Adjective
                };
            }
            Ly
            | While
            | When
            | SinceDoingSo
            | ByDoingSo
            | Adamantly
            | AfterDoingSo
            | WithoutBeingAbleToHaveDoneSo
            | AsLongAs
            | WithoutHavingDoneSo => st_aday = Pos::Adverb,
            AsIf => {
                if st_aday != Pos::Adjective {
                    st_aday = Pos::Adverb;
                }
            }
            A3pl if st_aday != Pos::Verb => {
                if matches!(st_aday, Pos::Adjective | Pos::Numeral | Pos::Postposition) {
                    st_aday = Pos::Noun;
                }
            }
            Acc | Dat | Loc | Abl | Gen | Ins | Equ => {
                if matches!(st_aday, Pos::Adjective | Pos::Numeral | Pos::Postposition) {
                    st_aday = Pos::Noun;
                }
            }
            _ => {}
        }
        onceki_id = id;
    }
    let st_a = tur_no(st_aday);
    let st = tur_no(st_der);
    let ek_say = a.morphemes.len().min(6) as u64;
    let ilk_ek = a.morphemes.first().map_or(EKSIZ, |e| e.id.fx_hash());
    let son = a.morphemes.last().map_or(EKSIZ, |e| e.id.fx_hash());
    let k = aday_turu(duz, a, sozlukte_bu_tur);
    let kalan_sinif = u64::from(kalan_sinif);
    let (rk2, rk3, root_chars) = kok_son23_ve_uz(&a.root);
    let uz = kucuk_chars.saturating_sub(root_chars).min(8) as u64;
    let keys = [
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
        h(11, &[w, t, st_a]),
        h(13, &[w3, t, son]),
        h(31, &[k]),
        h(32, &[k, t]),
        h(33, &[k, son]),
        h(34, &[k, uz]),
        h(35, &[k, r]),
        h(36, &[k, w]),
        h(37, &[k, bt]),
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
        h(79, &[k, rk2, kesilen]),
        h(80, &[k, kesilen_sinif, kalan_sinif]),
        h(81, &[t, kesilen_sinif, kalan_sinif]),
        h(84, &[k, u64::from(sozlukte_bu_tur), kesilen, ilk_ek]),
    ];
    (keys, t as u8, r, son, k as u8)
}

/// `ozellikler_lemma` ile 100% bit-birebir, sıfır yığın ayırmalı ve sıfır dize karmalı sıcak yol.
#[inline]
pub(super) fn ozellikler_lemma_hizli(
    c: &Cumle,
    kb: &LemmaKonumBaglami<'_>,
    i: usize,
    hint_j: Option<usize>,
    a: &Analysis,
) -> [u64; 55] {
    use MorphemeId::*;
    let t = tur_no(a.pos);
    let r = fx(&a.root);
    let mut dizi = 0u64;
    let mut st_aday = a.pos;
    let mut st_der = a.pos;
    let mut kalan_sinif = 0u8;
    let mut onceki_id = Zero;
    for e in &a.morphemes {
        let id = e.id;
        dizi = (dizi.rotate_left(5) ^ id.fx_hash()).wrapping_mul(CARPAN);
        st_der = derived_pos_step(st_der, id);
        kalan_sinif |= ek_sinifi_id(id);
        match id {
            Become | Acquire | Caus | Pass | Able | Unable | EverSince | Repeat | Almost
            | Hastily | Stay | Start => st_aday = Pos::Verb,
            Inf1 | Inf2 | Inf3 | ActOf | NotState | Ness | Dim | Agt => st_aday = Pos::Noun,
            With | Without | FitFor | JustLike | Related | PastPart | FutPart | NarrPart
            | AorPart | PresPart | FeelLike => st_aday = Pos::Adjective,
            Rel => {
                st_aday = if onceki_id == Gen && !matches!(a.pos, Pos::Pronoun(_)) {
                    Pos::Pronoun(PronounKind::Other)
                } else {
                    Pos::Adjective
                };
            }
            Ly
            | While
            | When
            | SinceDoingSo
            | ByDoingSo
            | Adamantly
            | AfterDoingSo
            | WithoutBeingAbleToHaveDoneSo
            | AsLongAs
            | WithoutHavingDoneSo => st_aday = Pos::Adverb,
            AsIf => {
                if st_aday != Pos::Adjective {
                    st_aday = Pos::Adverb;
                }
            }
            A3pl if st_aday != Pos::Verb => {
                if matches!(st_aday, Pos::Adjective | Pos::Numeral | Pos::Postposition) {
                    st_aday = Pos::Noun;
                }
            }
            Acc | Dat | Loc | Abl | Gen | Ins | Equ => {
                if matches!(st_aday, Pos::Adjective | Pos::Numeral | Pos::Postposition) {
                    st_aday = Pos::Noun;
                }
            }
            _ => {}
        }
        onceki_id = id;
    }
    let st_a = tur_no(st_aday);
    let st = tur_no(st_der);
    let ek_say = a.morphemes.len().min(6) as u64;
    let ilk_ek = a.morphemes.first().map_or(EKSIZ, |e| e.id.fx_hash());
    let son = a.morphemes.last().map_or(EKSIZ, |e| e.id.fx_hash());
    let (kesilen, derin_tur, kesilen_say, kesilen_sinif, sozlukte_bu_tur) =
        c.kesim_bul_hizli(i, hint_j, &a.root, r, a.morphemes.len(), t);
    let k = aday_turu(kb.duz, a, sozlukte_bu_tur);
    let kalan_sinif = u64::from(kalan_sinif);
    let (rk2, rk3, root_chars) = kok_son23_ve_uz(&a.root);
    let uz = kb.kucuk_chars.saturating_sub(root_chars).min(8) as u64;

    [
        h(1, &[t]),
        h(2, &[r]),
        h(3, &[r, t]),
        h(4, &[dizi]),
        h(5, &[t, dizi]),
        h(6, &[son]),
        h(7, &[t, son]),
        h(8, &[t, ek_say]),
        h(9, &[kb.w, r]),
        h(10, &[kb.w, r, t]),
        h(11, &[kb.w, t, st_a]),
        h(12, &[kb.buyuk, kb.ilk, t]),
        h(13, &[kb.w3, t, son]),
        h(14, &[kb.p, t]),
        h(15, &[kb.p, r]),
        h(16, &[kb.p2, t, son]),
        h(17, &[kb.n, t]),
        h(18, &[kb.n3, t, son]),
        h(19, &[kb.pt, t]),
        h(20, &[kb.pt, kb.pson, t, son]),
        h(21, &[kb.pr, r]),
        h(31, &[k]),
        h(32, &[k, t]),
        h(33, &[k, son]),
        h(34, &[k, uz]),
        h(35, &[k, r]),
        h(36, &[k, kb.w]),
        h(37, &[k, kb.bt]),
        h(38, &[k, kb.nt_st]),
        h(39, &[k, kb.pt_st]),
        h(40, &[k, kb.pson]),
        h(41, &[k, kb.p]),
        h(42, &[k, kb.n]),
        h(43, &[k, kb.w2]),
        h(44, &[k, kb.w4, t]),
        h(45, &[k, ilk_ek]),
        h(46, &[k, st, ilk_ek]),
        h(47, &[k, rk2, ilk_ek]),
        h(48, &[k, rk3, t]),
        h(49, &[kb.w, t, dizi]),
        h(70, &[k, kesilen]),
        h(71, &[k, kesilen, ilk_ek]),
        h(72, &[k, derin_tur, t, kesilen]),
        h(73, &[k, kesilen_say, t, st]),
        h(74, &[r, kesilen, ilk_ek]),
        h(75, &[r, kb.nt_st]),
        h(76, &[t, kb.nt_st, kb.nt_tamlanan]),
        h(77, &[k, kb.w, kb.nt_edilgen]),
        h(78, &[k, kb.w, kb.pt_hal]),
        h(79, &[k, rk2, kesilen]),
        h(80, &[k, kesilen_sinif, kalan_sinif]),
        h(81, &[t, kesilen_sinif, kalan_sinif]),
        h(82, &[r, kb.n]),
        h(83, &[r, kb.p]),
        h(84, &[k, u64::from(sozlukte_bu_tur), kesilen, ilk_ek]),
    ]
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
pub(crate) fn sekil(w: &str) -> u64 {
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

/// Compact 18-bit bitpacked `UdFeats` signature extracted in a single zero-allocation
/// `MorphemeId` pass, matching `Analysis::to_ud_feats()` for the 7 core UPOS-discriminative
/// fields:
/// - `bits 0..4`: `Case` (`0=None, 1=Nom, 2=Acc, 3=Dat, 4=Loc, 5=Abl, 6=Gen, 7=Ins, 8=Equ`)
/// - `bits 4..7`: `VerbForm` (`0=None, 1=Fin, 2=Vnoun, 3=Part, 4=Conv`)
/// - `bits 7..10`: `Tense` (`0=None, 1=Pres, 2=Past, 3=Fut, 4=Pqp`)
/// - `bits 10..12`: `Polarity` (`0=None, 1=Pos, 2=Neg`)
/// - `bits 12..15`: `PronType` (`0=None, 1=Prs, 2=Dem, 3=Int, 4=Ind, 5=Rcp, 6=Neg`)
/// - `bits 15..17`: `NumType` (`0=None, 1=Card, 2=Ord, 3=Dist`)
/// - `bit 17`: `Abbr` (`0=false, 1=true`)
#[inline]
pub fn compact_ud_feats(a: &Analysis) -> u32 {
    use MorphemeId::*;
    let mut case = 0u32;
    let mut verb_form = 0u32;
    let mut tense = 0u32;
    let mut polarity = 0u32;
    let mut pron_type = 0u32;
    let mut num_type = 0u32;
    let mut abbr = 0u32;

    let mut cur_pos = a.pos;
    let mut has_nom_infl = false;
    let mut has_cop_tense = false;

    match a.pos {
        Pos::Abbreviation => abbr = 1,
        Pos::Numeral => {
            num_type = if a.root.ends_with('.') {
                2
            } else if let Some((_, kind, _)) = sayi_temel_koku(&a.root) {
                if kind == Ord { 2 } else { 3 }
            } else {
                1
            };
        }
        Pos::Pronoun(z) => {
            pron_type = match z {
                PronounKind::Personal | PronounKind::Reflexive => 1,
                PronounKind::Demonstrative => 2,
                PronounKind::Question => 3,
                PronounKind::Quantifier | PronounKind::Other => match a.root.as_str() {
                    "birbiri" => 5,
                    "hiçbiri" | "hiçkimse" => 6,
                    _ => 4,
                },
            };
        }
        Pos::Verb if a.root == "değil" => polarity = 2,
        _ => {}
    }

    for ek in &a.morphemes {
        let id = ek.id;
        match id {
            Become | Acquire | Ness | Dim | Agt | With | Without | JustLike | Related | FitFor
            | Rel | Ly | AsIf => {
                case = 0;
                verb_form = 0;
                tense = 0;
                polarity = 0;
                pron_type = 0;
                num_type = 0;
                abbr = 0;
                cur_pos = derived_pos_step(cur_pos, id);
                has_nom_infl = false;
                has_cop_tense = false;
            }
            Ord => num_type = 2,
            Dist => num_type = 3,
            Pass | Caus | Reflex | Recip | Able | EverSince | Repeat | Almost | Hastily | Stay
            | Start => {
                cur_pos = Pos::Verb;
            }
            Unable => {
                polarity = 2;
                cur_pos = Pos::Verb;
            }
            Inf1 | Inf2 | Inf3 | ActOf | NotState => {
                case = 0;
                tense = 0;
                pron_type = 0;
                num_type = 0;
                abbr = 0;
                verb_form = 2;
                if polarity == 0 {
                    polarity = 1;
                }
                cur_pos = Pos::Noun;
                has_nom_infl = false;
                has_cop_tense = false;
            }
            PastPart | NarrPart => {
                case = 0;
                pron_type = 0;
                num_type = 0;
                abbr = 0;
                verb_form = 3;
                tense = 2;
                if polarity == 0 {
                    polarity = 1;
                }
                cur_pos = Pos::Adjective;
                has_nom_infl = false;
                has_cop_tense = false;
            }
            FutPart => {
                case = 0;
                pron_type = 0;
                num_type = 0;
                abbr = 0;
                verb_form = 3;
                tense = 3;
                if polarity == 0 {
                    polarity = 1;
                }
                cur_pos = Pos::Adjective;
                has_nom_infl = false;
                has_cop_tense = false;
            }
            PresPart | AorPart => {
                case = 0;
                pron_type = 0;
                num_type = 0;
                abbr = 0;
                verb_form = 3;
                tense = 1;
                if polarity == 0 {
                    polarity = 1;
                }
                cur_pos = Pos::Adjective;
                has_nom_infl = false;
                has_cop_tense = false;
            }
            FeelLike => {
                case = 0;
                tense = 0;
                pron_type = 0;
                num_type = 0;
                abbr = 0;
                verb_form = 3;
                if polarity == 0 {
                    polarity = 1;
                }
                cur_pos = Pos::Adjective;
                has_nom_infl = false;
                has_cop_tense = false;
            }
            While => {
                verb_form = 4;
                if cur_pos == Pos::Verb && polarity == 0 {
                    polarity = 1;
                }
                cur_pos = Pos::Adverb;
            }
            When | SinceDoingSo | ByDoingSo | Adamantly | AfterDoingSo | AsLongAs => {
                case = 0;
                tense = 0;
                pron_type = 0;
                num_type = 0;
                abbr = 0;
                verb_form = 4;
                if polarity == 0 {
                    polarity = 1;
                }
                cur_pos = Pos::Adverb;
                has_nom_infl = false;
                has_cop_tense = false;
            }
            WithoutHavingDoneSo | WithoutBeingAbleToHaveDoneSo => {
                case = 0;
                tense = 0;
                pron_type = 0;
                num_type = 0;
                abbr = 0;
                verb_form = 4;
                polarity = 2;
                cur_pos = Pos::Adverb;
                has_nom_infl = false;
                has_cop_tense = false;
            }
            Neg => polarity = 2,
            Pres => {
                tense = 1;
                if cur_pos == Pos::Verb {
                    verb_form = 1;
                } else {
                    has_cop_tense = true;
                }
            }
            Past => {
                tense = if tense == 2 { 4 } else { 2 };
                if cur_pos == Pos::Verb {
                    verb_form = 1;
                } else {
                    has_cop_tense = true;
                }
            }
            Narr => {
                tense = 2;
                if cur_pos == Pos::Verb {
                    verb_form = 1;
                } else {
                    has_cop_tense = true;
                }
            }
            Prog1 | Prog2 | Aor => {
                tense = 1;
                verb_form = 1;
            }
            Fut => {
                tense = 3;
                verb_form = 1;
            }
            Opt | Desr | Neces => verb_form = 1,
            Cond => {
                if cur_pos == Pos::Verb {
                    verb_form = 1;
                } else {
                    has_cop_tense = true;
                }
            }
            Cop => {
                if cur_pos == Pos::Verb {
                    if verb_form == 0 {
                        verb_form = 1;
                    }
                } else {
                    has_cop_tense = true;
                }
            }
            A3pl if cur_pos != Pos::Verb => has_nom_infl = true,
            P1sg | P2sg | P3sg | P1pl | P2pl | P3pl => has_nom_infl = true,
            Nom => {
                case = 1;
                has_nom_infl = true;
            }
            Acc => {
                case = 2;
                has_nom_infl = true;
            }
            Dat => {
                case = 3;
                has_nom_infl = true;
            }
            Loc => {
                case = 4;
                has_nom_infl = true;
            }
            Abl => {
                case = 5;
                has_nom_infl = true;
            }
            Gen => {
                case = 6;
                has_nom_infl = true;
            }
            Ins => {
                case = 7;
                has_nom_infl = true;
            }
            Equ => {
                case = 8;
                has_nom_infl = true;
            }
            _ => {}
        }
    }

    match cur_pos {
        Pos::Verb => {
            if verb_form == 0 {
                verb_form = 1;
            }
            if verb_form == 1 && polarity == 0 {
                polarity = 1;
            }
        }
        Pos::Noun | Pos::ProperNoun | Pos::Abbreviation | Pos::Pronoun(_) => {
            if case == 0 {
                case = 1;
            }
        }
        Pos::Numeral => {
            if (has_nom_infl || has_cop_tense) && case == 0 {
                case = 1;
            }
        }
        Pos::Adjective => {
            if verb_form == 0 && has_nom_infl && case == 0 {
                case = 1;
            }
        }
        Pos::Postposition | Pos::Question | Pos::Adverb => {
            if has_nom_infl && case == 0 {
                case = 1;
            }
        }
        Pos::Conjunction | Pos::Interjection | Pos::Determiner | Pos::Duplicator => {}
    }

    case | (verb_form << 4)
        | (tense << 7)
        | (polarity << 10)
        | (pron_type << 12)
        | (num_type << 15)
        | (abbr << 17)
}

/// Single-pass `MorphemeId` extraction of all UPOS morphological signals for one `Analysis`.
#[inline]
pub(crate) fn upos_analiz_tam_hizli(
    a: &Analysis,
) -> (u8, u8, u8, u8, u8, u8, u64, u64, u64, u64, u64, u32) {
    use MorphemeId::*;
    let kt = tur_no(a.pos) as u8;
    let mut cur_pos = a.pos;
    let mut son_yapim = EKSIZ;
    let mut fiilimsi = 0u8;
    let mut cekim = 0u8;
    let mut guncel_fiil = a.pos == Pos::Verb;
    let mut dizi = 0u64;
    for e in &a.morphemes {
        let id = e.id;
        let h_id = id.fx_hash();
        dizi = (dizi.rotate_left(5) ^ h_id).wrapping_mul(CARPAN);
        cur_pos = derived_pos_step(cur_pos, id);
        if id.is_derivational() {
            son_yapim = h_id;
            fiilimsi = fiilimsi_sinifi_id(id);
            cekim = 0;
            guncel_fiil = matches!(
                id,
                Become
                    | Acquire
                    | Caus
                    | Pass
                    | Able
                    | Unable
                    | EverSince
                    | Repeat
                    | Almost
                    | Hastily
                    | Stay
                    | Start
            );
        } else {
            match id {
                A3pl if !guncel_fiil => cekim |= 1,
                P1sg | P2sg | P3sg | P1pl | P2pl | P3pl => cekim |= 2,
                Acc | Dat | Loc | Abl | Gen | Ins | Equ => cekim |= 4,
                Cop => cekim |= 8,
                Past | Narr | Cond if !guncel_fiil => cekim |= 8,
                _ => {}
            }
        }
    }
    let kst = tur_no(cur_pos) as u8;
    let udt = if fiilimsi != 0 {
        tur_no(Pos::Verb) as u8
    } else if kst == tur_no(Pos::Adjective) as u8 && (cekim & 7) != 0 {
        tur_no(Pos::Noun) as u8
    } else {
        kst
    };
    let mlen = a.morphemes.len();
    let ks = mlen.min(6) as u8;
    let kson = a.morphemes.last().map_or(EKSIZ, |e| e.id.fx_hash());
    let kson2 = if mlen >= 2 {
        h(1, &[a.morphemes[mlen - 2].id.fx_hash(), kson])
    } else {
        kson
    };
    let kr = fx(&a.root);
    let ud_feats = compact_ud_feats(a);
    (
        kt, kst, udt, fiilimsi, cekim, ks, son_yapim, kson, kson2, kr, dizi, ud_feats,
    )
}

/// Noktalama / sembol alt sınıfı (`0`: normal kelime, `1`: cümle sonu `.!?`, `2`: ayraç `,;:`,
/// `3`: tırnak/parantez, `4`: tire, `5`: sembol `%$€+=/*@#&`, `6`: diğer noktalama).
#[inline]
pub(crate) fn noktalama_sinifi(w: &str) -> u8 {
    let mut chars = w.chars();
    let Some(first) = chars.next() else {
        return 0;
    };
    if first.is_alphanumeric() {
        return 0;
    }
    if w.chars().any(char::is_alphanumeric) {
        return 0;
    }
    match first {
        '.' | '!' | '?' | '…' => 1,
        ',' | ';' | ':' => 2,
        '"' | '\'' | '“' | '”' | '‘' | '’' | '«' | '»' | '(' | ')' | '[' | ']' | '{' | '}' => {
            3
        }
        '-' | '–' | '—' => 4,
        '%' | '$' | '€' | '₺' | '£' | '+' | '=' | '/' | '*' | '@' | '#' | '&' | '<' | '>' | '^'
        | '°' | '§' | '±' | '×' | '÷' => 5,
        _ => 6,
    }
}

/// Precomputed per-token morphological summary shared across the `i-2..=i+2` window in `UposModel` v2.
#[derive(Clone, Copy, Default)]
pub struct UposTokenInfo {
    pub(crate) kt: u8,
    pub(crate) kst: u8,
    pub(crate) udt: u8,
    pub(crate) fiilimsi: u8,
    pub(crate) cekim: u8,
    pub(crate) ks: u8,
    pub(crate) bi: u8,
    pub(crate) punct_cls: u8,
    pub(crate) propn_tier: u8,
    pub(crate) lt: u8,
    pub(crate) lst: u8,
    pub(crate) ludt: u8,
    pub(crate) l_same_root: u8,
    pub(crate) ud_feats: u32,
    pub(crate) l_ud_feats: u32,
    pub(crate) sozluk_mask: u32,
    pub(crate) kok_sozluk_mask: u32,
    pub(crate) son_yapim: u64,
    pub(crate) kson: u64,
    pub(crate) kson2: u64,
    pub(crate) kr: u64,
    pub(crate) kd: u64,
    pub(crate) lr: u64,
    pub(crate) lson: u64,
}

/// Sentence-level precomputed UPOS v2 token summaries (computed once per sentence in `O(N)` with
/// zero repeated morpheme scans or surface shape walks).
#[derive(Clone, Default)]
pub struct UposCumleOzeti {
    pub(crate) tokens: Vec<UposTokenInfo>,
}

impl UposCumleOzeti {
    #[cfg(feature = "ud")]
    #[inline]
    pub(crate) fn from_tokens(tokens: Vec<UposTokenInfo>) -> Self {
        Self { tokens }
    }

    /// Builds `UposCumleOzeti` from arbitrary token accessor closures (zero `Analysis` cloning).
    pub(crate) fn from_fn<'a>(
        c: &Cumle<'_>,
        n: usize,
        mut kok_at: impl FnMut(usize) -> Option<&'a Analysis>,
        mut lemma_at: impl FnMut(usize) -> Option<&'a Analysis>,
    ) -> Self {
        let mut tokens = Vec::with_capacity(n);
        for i in 0..n {
            let bi = c
                .sekiller
                .get(i)
                .copied()
                .unwrap_or_else(|| sekil(c.ham[i]) as u8);
            let punct_cls = if bi == 2 {
                noktalama_sinifi(c.ham[i])
            } else {
                0
            };
            let sozluk_mask = c.sozluk_turleri.get(i).copied().unwrap_or(0);
            let duz_opt = c.duz_at(i);
            let buyuk_i = c.buyuk.get(i).copied().unwrap_or(false);

            let kok = kok_at(i);
            let (
                kt,
                kst,
                udt,
                fiilimsi,
                cekim,
                ks,
                son_yapim,
                kson,
                kson2,
                kr,
                kd,
                ud_feats,
                kok_sm,
            ) = match kok {
                Some(a) => {
                    let (kt, kst, udt, fl, ck, ks, sy, kson, kson2, kr, kd, uf) =
                        upos_analiz_tam_hizli(a);
                    let ksm = if duz_opt == Some(a.root.as_str()) {
                        sozluk_mask
                    } else {
                        c.verified_pos_mask(&a.root, kr)
                    };
                    (kt, kst, udt, fl, ck, ks, sy, kson, kson2, kr, kd, uf, ksm)
                }
                None => (0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0),
            };

            let propn_tier = if buyuk_i {
                let t_duz = duz_opt.map_or(0, |d| c.propn_tier(d));
                let t_kok = kok.map_or(0, |a| {
                    if duz_opt == Some(a.root.as_str()) {
                        t_duz
                    } else {
                        c.propn_tier(&a.root)
                    }
                });
                t_duz.max(t_kok)
            } else {
                0
            };

            let (lt, lst, ludt, l_ud_feats, lr, lson, l_same_root) = match lemma_at(i) {
                Some(la) => {
                    let same_analysis = kok.is_some_and(|ka| {
                        ka.pos == la.pos
                            && ka.morphemes.len() == la.morphemes.len()
                            && ka.root == la.root
                            && ka
                                .morphemes
                                .iter()
                                .zip(&la.morphemes)
                                .all(|(e1, e2)| e1.id == e2.id)
                    });
                    if same_analysis {
                        (kt, kst, udt, ud_feats, kr, kson, 2u8)
                    } else {
                        let (lt, lst, ludt, _, _, _, _, lson, _, lr, _, luf) =
                            upos_analiz_tam_hizli(la);
                        let same = match kok {
                            Some(ka) if ka.root == la.root => 2u8,
                            Some(_) => 1u8,
                            None => 0u8,
                        };
                        (lt, lst, ludt, luf, lr, lson, same)
                    }
                }
                None => (0, 0, 0, 0, 0, 0, 0),
            };

            tokens.push(UposTokenInfo {
                kt,
                kst,
                udt,
                fiilimsi,
                cekim,
                ks,
                bi,
                punct_cls,
                propn_tier,
                lt,
                lst,
                ludt,
                l_same_root,
                ud_feats,
                l_ud_feats,
                sozluk_mask,
                kok_sozluk_mask: kok_sm,
                son_yapim,
                kson,
                kson2,
                kr,
                kd,
                lr,
                lson,
            });
        }
        Self { tokens }
    }

    /// Builds `UposCumleOzeti` from owned `kok` and optional `chosen_lemma` slices.
    pub fn from_slices(
        c: &Cumle<'_>,
        kok: &[Option<Analysis>],
        chosen_lemma: Option<&[Option<Analysis>]>,
    ) -> Self {
        Self::from_fn(
            c,
            kok.len(),
            |i| kok[i].as_ref(),
            |i| chosen_lemma.and_then(|ls| ls.get(i).and_then(Option::as_ref)),
        )
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.tokens.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }
}

#[inline(always)]
const fn bi_buyuk_harf_mi(bi: u8) -> u64 {
    matches!(bi, 3 | 4 | 9 | 10) as u64
}

#[inline(always)]
const fn bi_kesmeli_mi(bi: u8) -> u64 {
    matches!(bi, 6 | 9 | 10 | 11) as u64
}

/// Konum `i` için `t1`/`t2` geçiş özelliklerinde tekrar kullanılan önceden hesaplanmış özet.
#[derive(Clone, Copy)]
pub(super) struct UposKonumOzeti {
    pub(super) w: u64,
    pub(super) w3: u64,
    pub(super) bi: u64,
    pub(super) cap: u64,
    pub(super) ilk: u64,
    pub(super) m_st: u64,
    pub(super) kson: u64,
    pub(super) kst: u64,
    pub(super) udt: u64,
    pub(super) lst: u64,
    pub(super) propn_tier: u64,
}

#[inline]
pub(super) fn upos_konum_ozeti_v2(c: &Cumle, oz: &UposCumleOzeti, i: usize) -> UposKonumOzeti {
    let [w, _, w3, _] = c.parca[i];
    let t = &oz.tokens[i];
    let m_st = c.turler.get(i).copied().unwrap_or(0) & 0xfffff;
    UposKonumOzeti {
        w,
        w3,
        bi: u64::from(t.bi),
        cap: bi_buyuk_harf_mi(t.bi),
        ilk: u64::from(i == 0),
        m_st,
        kson: t.kson,
        kst: u64::from(t.kst),
        udt: u64::from(t.udt),
        lst: u64::from(t.lst),
        propn_tier: u64::from(t.propn_tier),
    }
}

/// Sıfır yığın ayırmalı sabit kapasiteli UPOS v2 emisyon/geçiş özellik tamponu (119 + 8 + 2 ≤ 136).
pub(super) struct UposEmitBuf {
    buf: [u64; 136],
    len: usize,
}

impl UposEmitBuf {
    #[inline(always)]
    pub(super) const fn new() -> Self {
        Self {
            buf: [0u64; 136],
            len: 0,
        }
    }

    #[inline(always)]
    pub(super) fn as_slice(&self) -> &[u64] {
        &self.buf[..self.len]
    }

    #[inline(always)]
    pub(super) fn extend_from_slice(&mut self, xs: &[u64]) {
        let end = self.len + xs.len();
        if end <= self.buf.len() {
            self.buf[self.len..end].copy_from_slice(xs);
            self.len = end;
        }
    }
}

/// Konum ve komşulardan tamamen bağımsız 53 durağan UPOS v2 emisyon özniteliği.
#[allow(clippy::too_many_arguments)]
#[inline]
pub(crate) fn upos_emisyon_v2_static_keys(
    parca: [u64; 4],
    w5: u64,
    ham_m: u64,
    uz: u64,
    t: &UposTokenInfo,
) -> [u64; 53] {
    let [w, w2, w3, w4] = parca;
    let bi = u64::from(t.bi);
    let m_st = ham_m & 0xfffff;
    let m_ud = (ham_m >> 20) & 0xfffff;
    let m_sozluk = (ham_m >> 41) & 1;
    let m_ozel = (ham_m >> 50) & 1;

    let kt = u64::from(t.kt);
    let kst = u64::from(t.kst);
    let udt = u64::from(t.udt);
    let fiilimsi = u64::from(t.fiilimsi);
    let cekim = u64::from(t.cekim);
    let ks = u64::from(t.ks);
    let son_yapim = t.son_yapim;
    let kson = t.kson;
    let kson2 = t.kson2;
    let kr = t.kr;
    let kd = t.kd;

    let lt = u64::from(t.lt);
    let lst = u64::from(t.lst);
    let ludt = u64::from(t.ludt);
    let l_same_root = u64::from(t.l_same_root);
    let lr = t.lr;
    let lson = t.lson;

    let uf = u64::from(t.ud_feats);
    let luf = u64::from(t.l_ud_feats);
    let case_id = uf & 0xF;
    let vf = (uf >> 4) & 0x7;
    let tense = (uf >> 7) & 0x7;
    let pol = (uf >> 10) & 0x3;
    let pron = (uf >> 12) & 0x7;
    let numt = (uf >> 15) & 0x3;
    let abbr = (uf >> 17) & 0x1;

    let sm = u64::from(t.sozluk_mask);
    let ksm = u64::from(t.kok_sozluk_mask);

    [
        // Core v1 static (28)
        h(100, &[]),
        h(101, &[w]),
        h(102, &[w2]),
        h(103, &[w3]),
        h(104, &[w4]),
        h(105, &[bi]),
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
        h(132, &[kst]),
        h(133, &[kst, kson]),
        h(136, &[kst, w3]),
        h(139, &[m_ud]),
        h(140, &[udt]),
        h(141, &[udt, son_yapim, cekim]),
        h(142, &[udt, m_sozluk, son_yapim]),
        h(143, &[fiilimsi, m_sozluk, cekim]),
        h(144, &[kst, cekim, kson]),
        h(154, &[m_ozel, kson]),
        h(156, &[kt, kson]),
        h(159, &[kr, kst, son_yapim, cekim]),
        // Family A static (10)
        h(164, &[lst]),
        h(165, &[lt, lst, ludt]),
        h(166, &[kst, lst]),
        h(167, &[udt, ludt, l_same_root]),
        h(168, &[lr]),
        h(169, &[lr, lst]),
        h(170, &[lst, lson]),
        h(171, &[w, lst]),
        h(235, &[kt, lt, kst, lst, l_same_root]),
        h(236, &[fiilimsi, m_sozluk, l_same_root, case_id]),
        // Family B static (12)
        h(173, &[uf]),
        h(174, &[kst, uf]),
        h(175, &[lst, luf]),
        h(176, &[case_id, vf, tense, pol]),
        h(177, &[pron, numt, abbr, bi]),
        h(178, &[w, case_id, vf]),
        h(179, &[kr, vf, case_id]),
        h(220, &[kson2]),
        h(221, &[kst, kson2]),
        h(244, &[w5]),
        h(245, &[kst, w5]),
        h(246, &[kst, kd]),
        // Family D static (3)
        h(199, &[sm]),
        h(200, &[sm, kst, lst]),
        h(202, &[ksm, kst, uf]),
    ]
}

/// Bağlama/komşuya bağımlı 40 (`10×4` tam boru hattı bloğu) UPOS v2 emisyon özniteliğini `out`
/// tamponunun `start` ofsetinden başlayarak yazar ve geçişler için konum özetini döndürür.
fn upos_emisyon_v2_context_at(
    c: &Cumle,
    oz: &UposCumleOzeti,
    i: usize,
    start: usize,
    out: &mut UposEmitBuf,
) -> UposKonumOzeti {
    let n_len = oz.tokens.len();
    let t = &oz.tokens[i];
    let [w, _, w3, _] = c.parca[i];
    let bi = u64::from(t.bi);
    let ham_m = c.turler.get(i).copied().unwrap_or(0);
    let m_st = ham_m & 0xfffff;
    let m_sozluk = (ham_m >> 41) & 1;
    let ilk = u64::from(i == 0);

    let kt = u64::from(t.kt);
    let kst = u64::from(t.kst);
    let udt = u64::from(t.udt);
    let fiilimsi = u64::from(t.fiilimsi);
    let cekim = u64::from(t.cekim);
    let kson = t.kson;
    let kr = t.kr;

    let lst = u64::from(t.lst);
    let l_same_root = u64::from(t.l_same_root);

    let uf = u64::from(t.ud_feats);
    let case_id = uf & 0xF;
    let vf = (uf >> 4) & 0x7;

    let sm = u64::from(t.sozluk_mask);
    let propn_tier = u64::from(t.propn_tier);
    let has_common_pos =
        u64::from(((t.sozluk_mask | t.kok_sozluk_mask) & !((1 << 2) | (1 << 3))) != 0);
    let punct_cls = u64::from(t.punct_cls);
    let yuklem_konum = if i == c.yuklem {
        1u64
    } else if i + 1 == c.yuklem {
        2u64
    } else {
        0u64
    };

    // Neighbor i-1
    let (p, pm_ud, pm_hal, p1_kst, p1_udt, p1_lst, p1_case, p1_vf, p1_cap, p1_punct, p1_kson) = i
        .checked_sub(1)
        .map_or((BAS, BAS, 0, BAS, BAS, BAS, 0, 0, 0, 0, BAS), |j| {
            let x = c.turler.get(j).copied().unwrap_or(0);
            let pt = &oz.tokens[j];
            (
                c.parca[j][0],
                (x >> 20) & 0xfffff,
                (x >> 43) & 0x7f,
                u64::from(pt.kst),
                u64::from(pt.udt),
                u64::from(pt.lst),
                u64::from(pt.ud_feats & 0xF),
                u64::from((pt.ud_feats >> 4) & 0x7),
                bi_buyuk_harf_mi(pt.bi),
                u64::from(pt.punct_cls),
                pt.kson,
            )
        });

    // Neighbor i-2
    let (p2_kst, p2_cap) = i.checked_sub(2).map_or((BAS, 0), |j| {
        let pt = &oz.tokens[j];
        (u64::from(pt.kst), bi_buyuk_harf_mi(pt.bi))
    });

    // Neighbor i+1
    let (
        n,
        n1_cap,
        nm_st,
        nm_ud,
        nm_tamlanan,
        n1_kst,
        n1_udt,
        n1_lst,
        n1_case,
        n1_vf,
        n1_cekim,
        n1_punct,
        n1_kson,
    ) = if i + 1 < n_len {
        let y = c.turler.get(i + 1).copied().unwrap_or(0);
        let nt = &oz.tokens[i + 1];
        (
            c.parca[i + 1][0],
            bi_buyuk_harf_mi(nt.bi),
            y & 0xfffff,
            (y >> 20) & 0xfffff,
            (y >> 42) & 1,
            u64::from(nt.kst),
            u64::from(nt.udt),
            u64::from(nt.lst),
            u64::from(nt.ud_feats & 0xF),
            u64::from((nt.ud_feats >> 4) & 0x7),
            u64::from(nt.cekim),
            u64::from(nt.punct_cls),
            nt.kson,
        )
    } else {
        (SON, 0, SON, SON, 0, SON, SON, SON, 0, 0, 0, 0, SON)
    };

    // Neighbor i+2
    let (n2_kst, n2_cap) = if i + 2 < n_len {
        let nt = &oz.tokens[i + 2];
        (u64::from(nt.kst), bi_buyuk_harf_mi(nt.bi))
    } else {
        (SON, 0)
    };

    let cap = bi_buyuk_harf_mi(t.bi);
    let apo = bi_kesmeli_mi(t.bi);
    let cap_win5 = (p2_cap << 4) | (p1_cap << 3) | (cap << 2) | (n1_cap << 1) | n2_cap;
    let son_mu = u64::from(i + 1 >= n_len || n1_punct == 1);

    let ctx = [
        // Lexical & BOS/Shape (12)
        h(106, &[bi, ilk]),
        h(117, &[p]),
        h(120, &[n]),
        h(130, &[w, n]),
        h(131, &[p, w]),
        h(138, &[bi, ilk, kt, kst]),
        h(152, &[bi, ilk, udt, m_sozluk]),
        h(172, &[bi, ilk, lst, l_same_root]),
        h(187, &[w, n1_kst, n1_vf]),
        h(188, &[p1_kst, w]),
        h(216, &[kr, n1_udt]),
        h(217, &[p1_udt, kr]),
        // Morph/UD Bigrams & Trigrams (14)
        h(146, &[udt, nm_ud]),
        h(147, &[pm_ud, udt]),
        h(180, &[p1_kst, kst]),
        h(181, &[kst, n1_kst]),
        h(182, &[p1_kst, kst, n1_kst]),
        h(183, &[p1_lst, lst, n1_lst]),
        h(190, &[p2_kst, p1_kst, kst]),
        h(191, &[kst, n1_kst, n2_kst]),
        h(209, &[p1_udt, udt, n1_udt]),
        h(223, &[p, udt]),
        h(225, &[udt, n]),
        h(229, &[p1_kson, kst]),
        h(230, &[kst, n1_kson]),
        h(214, &[p1_punct, punct_cls, n1_punct, kst]),
        // Case / VerbForm / Izafet / Participle / SOV (8)
        h(148, &[fiilimsi, kson, nm_ud]),
        h(150, &[kst, pm_hal]),
        h(151, &[udt, nm_st, nm_tamlanan]),
        h(185, &[p1_case, p1_vf, kst]),
        h(186, &[kst, n1_case, n1_vf]),
        h(211, &[kst, cekim, n1_kst, n1_cekim]),
        h(212, &[fiilimsi, case_id, l_same_root, n1_udt]),
        h(213, &[yuklem_konum, kst, udt, vf]),
        // Clause-end & PROPN/KKL2 (6)
        h(239, &[son_mu, kst, udt, vf]),
        h(195, &[cap_win5, ilk, apo, propn_tier]),
        h(201, &[sm, bi, ilk]),
        h(203, &[sm, n1_kst]),
        h(207, &[bi, ilk, propn_tier, has_common_pos]),
        h(208, &[cap_win5, ilk, kst, has_common_pos]),
    ];
    let n_ctx = ctx.len();
    out.buf[start..start + n_ctx].copy_from_slice(&ctx);
    out.len = start + n_ctx;

    UposKonumOzeti {
        w,
        w3,
        bi,
        cap,
        ilk,
        m_st,
        kson,
        kst,
        udt,
        lst,
        propn_tier,
    }
}

/// Yalnız bağlama/komşuya bağımlı UPOS v2 emisyon özelliklerini `out` tamponuna yazar (53 durağan
/// özellik önceden önbellekten yüklendiğinde kullanılır).
#[inline]
pub(super) fn upos_emisyon_v2_context_stack(
    c: &Cumle,
    oz: &UposCumleOzeti,
    i: usize,
    out: &mut UposEmitBuf,
) -> UposKonumOzeti {
    upos_emisyon_v2_context_at(c, oz, i, 0, out)
}

/// Emisyon v2 özelliklerini sıfır yığın ayırmalı yığın tamponuna (`UposEmitBuf`) yazar ve
/// geçişler için konum özetini döndürür.
pub(super) fn upos_emisyon_v2_stack(
    c: &Cumle,
    oz: &UposCumleOzeti,
    i: usize,
    out: &mut UposEmitBuf,
) -> UposKonumOzeti {
    let t = &oz.tokens[i];
    let ham_m = c.turler.get(i).copied().unwrap_or(0);
    let uz = c
        .char_len
        .get(i)
        .copied()
        .map_or_else(|| c.kucuk[i].chars().count(), usize::from)
        .min(12) as u64;
    let w5 =
        c.w5.get(i)
            .copied()
            .unwrap_or_else(|| fx(son_harfler(&c.kucuk[i], 5)));
    let stat = upos_emisyon_v2_static_keys(c.parca[i], w5, ham_m, uz, t);
    out.buf[..stat.len()].copy_from_slice(&stat);
    upos_emisyon_v2_context_at(c, oz, i, stat.len(), out)
}

/// Emisyon v2 özelliklerini (`t1`, `t2`'den tamamen bağımsız) `f`'ye yazar ve geçişler için
/// konum özetini döndürür.
pub(super) fn upos_emisyon_v2_ve_ozet(
    c: &Cumle,
    oz: &UposCumleOzeti,
    i: usize,
    f: &mut Vec<u64>,
) -> UposKonumOzeti {
    f.clear();
    let mut buf = UposEmitBuf::new();
    let ko = upos_emisyon_v2_stack(c, oz, i, &mut buf);
    f.extend_from_slice(buf.as_slice());
    ko
}

/// Emisyon özelliklerini (`t1`, `t2`'den tamamen bağımsız) `f`'ye yazar ve geçişler için
/// konum özetini döndürür (geriye dönük v1 yardımcısı).
pub(super) fn upos_emisyon_ve_ozet(
    c: &Cumle,
    i: usize,
    kok: Option<&Analysis>,
    f: &mut Vec<u64>,
) -> UposKonumOzeti {
    f.clear();
    let [w, w2, w3, w4] = c.parca[i];
    let bi = c
        .sekiller
        .get(i)
        .copied()
        .map_or_else(|| sekil(c.ham[i]), u64::from);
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
                    c.sekiller
                        .get(i + 1)
                        .copied()
                        .map_or_else(|| sekil(c.ham[i + 1]), u64::from),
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
        cap: bi_buyuk_harf_mi(bi as u8),
        ilk,
        m_st,
        kson,
        kst,
        udt,
        lst: 0,
        propn_tier: 0,
    }
}

#[inline]
fn upos_konum_ozeti(c: &Cumle, i: usize, kok: Option<&Analysis>) -> UposKonumOzeti {
    let [w, _, w3, _] = c.parca[i];
    let bi = c
        .sekiller
        .get(i)
        .copied()
        .map_or_else(|| sekil(c.ham[i]), u64::from);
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
        cap: bi_buyuk_harf_mi(bi as u8),
        ilk,
        m_st,
        kson,
        kst,
        udt,
        lst: 0,
        propn_tier: 0,
    }
}

/// Önceden çıkarılmış konum özetiyle 8 adet 1. derece (`t1`) geçiş özelliği (v1).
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

/// Önceden çıkarılmış konum özetiyle 8 adet 1. derece (`t1`) v2 geçiş özelliği
/// (`h(123, 125, 128, 134, 145, 205, 157, 219)` — tam 2×4 boru hattı bloğu).
#[inline]
pub(super) fn upos_gecis1_v2_dizi(oz: &UposKonumOzeti, t1: u64) -> [u64; 8] {
    [
        h(123, &[t1]),
        h(125, &[t1, oz.w]),
        h(128, &[t1, oz.kson]),
        h(134, &[t1, oz.kst]),
        h(145, &[t1, oz.udt]),
        h(205, &[t1, oz.lst]),
        h(157, &[t1, oz.bi, oz.ilk]),
        h(219, &[t1, oz.cap, oz.ilk, oz.propn_tier]),
    ]
}

/// Önceden çıkarılmış konum özetiyle 2 adet 2. derece (`t1`, `t2`) geçiş özelliği.
#[inline]
pub(super) fn upos_gecis2_dizi(oz: &UposKonumOzeti, t1: u64, t2: u64) -> [u64; 2] {
    [h(124, &[t1, t2]), h(149, &[t1, t2, oz.udt])]
}

/// UPOS v2 emisyon özellikleri (`t1`, `t2`'den bağımsız; önceden hazırlanmış `UposCumleOzeti` üzerinden).
pub fn upos_ozellikleri_emisyon_v2(c: &Cumle, oz: &UposCumleOzeti, i: usize, f: &mut Vec<u64>) {
    let _ = upos_emisyon_v2_ve_ozet(c, oz, i, f);
}

/// UPOS v2 1. derece geçiş özellikleri (`t1`'e bağlı 10 öznitelik).
pub fn upos_ozellikleri_gecis1_v2(
    c: &Cumle,
    oz: &UposCumleOzeti,
    i: usize,
    t1: u64,
    f: &mut Vec<u64>,
) {
    f.clear();
    let ko = upos_konum_ozeti_v2(c, oz, i);
    f.extend(upos_gecis1_v2_dizi(&ko, t1));
}

/// UPOS v2 2. derece geçiş özellikleri (`(t1, t2)`'ye bağlı 2 öznitelik).
pub fn upos_ozellikleri_gecis2_v2(
    c: &Cumle,
    oz: &UposCumleOzeti,
    i: usize,
    t1: u64,
    t2: u64,
    f: &mut Vec<u64>,
) {
    f.clear();
    let ko = upos_konum_ozeti_v2(c, oz, i);
    f.extend(upos_gecis2_dizi(&ko, t1, t2));
}

/// UPOS v2 tüm özellikler (emisyon + 1. derece + 2. derece geçiş).
pub fn upos_ozellikleri_v2(
    c: &Cumle,
    oz: &UposCumleOzeti,
    i: usize,
    t1: u64,
    t2: u64,
    f: &mut Vec<u64>,
) {
    let ko = upos_emisyon_v2_ve_ozet(c, oz, i, f);
    f.extend(upos_gecis1_v2_dizi(&ko, t1));
    f.extend(upos_gecis2_dizi(&ko, t1, t2));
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
