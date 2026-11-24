//! Belirsizlik giderme modelini TrMor2018'den eğitir:
//! `cargo run --release --example egit -- veri/trmor/trmor2018.train [tur]`
//!
//! Cümleler `<DOC` belge sınırına göre deterministik bölünür (`BOLME=cumle` verilirse cümle sırasına
//! göre): `b % 10 == 8` geliştirme, `== 9` test, `< 8` eğitim. Altın çözümleme Oflazer etiket
//! dizisinin tamamıdır (kök + sözcük türü + ek kimlikleri); hem kök doğruluğu hem tam morfolojik
//! çözümleme doğruluğu ölçülür. Model `data/secim.bin`'e yazılır.
//!
//! UD lemma modeli: `ALAN=1 ESIK=2 CIKTI=data/lemma.bin cargo run --release --example egit -- ud
//! <train,dev dosyaları> <dev dosyaları> 10` (altın UD LEMMA sütunu; IMST eğitime giremez).

use kokek_core::disambig::{
    ANALYSIS_SCHEMA_HASH, ANALYSIS_SCHEMA_HASH_V2, Cumle, Egitici, Model, ModelKind, OzellikFn,
    QuantizedModel, QuantizedUposModel, UPOS, UPOS_SCHEMA_HASH, ozellikler, ozellikler_ablasyon,
    ozellikler_j7_aday, ozellikler_lemma,
};
use kokek_core::tr::{Analiz, AnalizTrExt, Cozumleyici, CozumleyiciTrExt, Tur, ZamirTur};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SemaSecimi {
    Varsayilan,
    V2Full,
    L3,
    L3_63_64,
    L3_63_64_65,
    L3_63_64_58,
}

impl SemaSecimi {
    fn from_env() -> Self {
        match std::env::var("SEMA").ok().as_deref() {
            None | Some("") | Some("varsayilan") | Some("default") | Some("v3")
            | Some("v3pruned") => Self::Varsayilan,
            Some("v2full") | Some("v2") | Some("l5") => Self::V2Full,
            Some("l3") => Self::L3,
            Some("l3_63_64") => Self::L3_63_64,
            Some("l3_63_64_65") => Self::L3_63_64_65,
            Some("l3_63_64_58") => Self::L3_63_64_58,
            Some(diger) => panic!(
                "bilinmeyen SEMA değeri: {diger} (varsayilan|v3pruned|v2full|l3|l3_63_64|l3_63_64_65|l3_63_64_58)"
            ),
        }
    }

    fn ad(self) -> &'static str {
        match self {
            Self::Varsayilan => "varsayilan",
            Self::V2Full => "V2Full",
            Self::L3 => "L3",
            Self::L3_63_64 => "L3+h(63,64)",
            Self::L3_63_64_65 => "L3+h(63,64,65)",
            Self::L3_63_64_58 => "L3+h(63,64)+h(58)",
        }
    }

    fn dosya_eki(self) -> &'static str {
        match self {
            Self::Varsayilan => "varsayilan",
            Self::V2Full => "v2full",
            Self::L3 => "l3",
            Self::L3_63_64 => "l3_63_64",
            Self::L3_63_64_65 => "l3_63_64_65",
            Self::L3_63_64_58 => "l3_63_64_58",
        }
    }

    fn baglam_gerekli(self) -> bool {
        matches!(self, Self::V2Full)
    }

    fn ozellik_fn(self) -> OzellikFn {
        match self {
            Self::Varsayilan => ozellikler,
            Self::V2Full => oz_v2full,
            Self::L3 => oz_l3,
            Self::L3_63_64 => oz_l3_63_64,
            Self::L3_63_64_65 => oz_l3_63_64_65,
            Self::L3_63_64_58 => oz_l3_63_64_58,
        }
    }
}

fn oz_v2full(c: &Cumle, i: usize, a: &Analiz, p: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_ablasyon(5, c, i, a, p, f);
}
fn oz_l3(c: &Cumle, i: usize, a: &Analiz, p: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_j7_aday(0, c, i, a, p, f);
}
fn oz_l3_63_64(c: &Cumle, i: usize, a: &Analiz, p: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_j7_aday(1, c, i, a, p, f);
}
fn oz_l3_63_64_65(c: &Cumle, i: usize, a: &Analiz, p: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_j7_aday(1 | 2, c, i, a, p, f);
}
fn oz_l3_63_64_58(c: &Cumle, i: usize, a: &Analiz, p: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_j7_aday(1 | 4, c, i, a, p, f);
}

thread_local! {
    /// Lemma adaylarıyla çalış (UD lemma modeli); yoksa kök/çözümleme adayları.
    static LEMMA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SEMA: std::cell::Cell<SemaSecimi> = const { std::cell::Cell::new(SemaSecimi::Varsayilan) };
}

fn ozellik_fn() -> OzellikFn {
    if LEMMA.with(|l| l.get()) {
        ozellikler_lemma
    } else {
        SEMA.with(|s| s.get()).ozellik_fn()
    }
}

struct Altin {
    kok: String,
    tur: Option<Tur>,
    ekler: Vec<&'static str>,
}

struct Ornek {
    belge: usize,
    kelimeler: Vec<String>,
    altin: Vec<Option<Altin>>,
    adaylar: Vec<Vec<Analiz>>,
    kok_uyum: Vec<Vec<bool>>,
    tam_uyum: Vec<Vec<bool>>,
    /// Kaynak ağaç bankası (alan uyarlaması için).
    alan: usize,
}

fn yasak_denetle(yol: &str) {
    let k = yol.to_ascii_lowercase();
    assert!(
        !k.contains("imst") && !k.contains("handtagged"),
        "yasaklı veri kümesi eğitime veya geliştirmeye giremez: {yol}"
    );
}

fn norm(k: &str) -> String {
    kokek_core::phonology::sapkasiz(&kokek_core::phonology::kucult(k))
        .chars()
        .filter(|c| !matches!(c, '\'' | '’' | '-'))
        .collect()
}

fn harf_mi(w: &str) -> bool {
    let mut parcalar = w.split(['\'', '’']);
    let uygun = |p: &str| !p.is_empty() && p.chars().all(char::is_alphabetic);
    parcalar.next().is_some_and(uygun)
        && parcalar.next().is_none_or(uygun)
        && parcalar.next().is_none()
}

fn dogru_kok(a: &Analiz, altin: &str) -> bool {
    let k = norm(&a.root);
    k == altin || (k.ends_with("mak") || k.ends_with("mek")) && k[..k.len() - 3] == *altin
}

fn tur_coz(etiket: &str, ozel: bool, parcalar: &[&str]) -> Option<Tur> {
    match etiket {
        "Noun" if ozel => Some(Tur::ProperNoun),
        "Noun" => Some(Tur::Noun),
        "Verb" => Some(Tur::Verb),
        "Adj" => Some(Tur::Adjective),
        "Adverb" => Some(Tur::Adverb),
        "Det" => Some(Tur::Determiner),
        "Conj" => Some(Tur::Conjunction),
        "Postp" => Some(Tur::Postposition),
        "Num" => Some(Tur::Numeral),
        "Ques" => Some(Tur::Question),
        "Interj" => Some(Tur::Interjection),
        "Dup" => Some(Tur::Duplicator),
        "Pron" => {
            if parcalar.contains(&"Pers") {
                Some(Tur::Pronoun(ZamirTur::Personal))
            } else if parcalar.contains(&"Demons") {
                Some(Tur::Pronoun(ZamirTur::Demonstrative))
            } else if parcalar.contains(&"Reflex") {
                Some(Tur::Pronoun(ZamirTur::Reflexive))
            } else if parcalar.contains(&"Ques") {
                Some(Tur::Pronoun(ZamirTur::Question))
            } else if parcalar.contains(&"Quant") {
                Some(Tur::Pronoun(ZamirTur::Quantifier))
            } else {
                Some(Tur::Pronoun(ZamirTur::Other))
            }
        }
        _ => None,
    }
}

/// TrMor2018 (Oflazer) altın etiket dizisini `kokek` kök + tür + açık ek kimliklerine çevirir.
fn altin_coz(tam: &str) -> Altin {
    let (kok_ham, gerisi) = tam.split_once('+').unwrap_or((tam, ""));
    let kok = norm(kok_ham);
    let degil = kok == "değil";
    let bolumler: Vec<Vec<&str>> = gerisi
        .split("^DB+")
        .map(|bolum| bolum.split('+').filter(|s| !s.is_empty()).collect())
        .collect();
    let ilk_bolum = bolumler.first().map_or(&[][..], Vec::as_slice);
    let ilk_etiket = ilk_bolum.first().copied().unwrap_or("");
    let ozel = ilk_bolum.contains(&"Prop");
    let tur = tur_coz(ilk_etiket, ozel, ilk_bolum);

    let mut ham_ekler: Vec<(&str, usize)> = Vec::new();
    for (si, bp) in bolumler.iter().enumerate() {
        for &t in bp.get(1..).unwrap_or(&[]) {
            ham_ekler.push((t, si));
        }
    }

    let mut ekler: Vec<&'static str> = Vec::new();
    let mut i = 0;
    while i < ham_ekler.len() {
        let (t, si) = ham_ekler[i];
        let sonraki = ham_ekler.get(i + 1).map(|x| x.0);
        let sonraki2 = ham_ekler.get(i + 2).map(|x| x.0);

        if t == "Able" && sonraki == Some("Neg") {
            ekler.push("Unable");
            if sonraki2 == Some("Aor")
                && matches!(ham_ekler.get(i + 3).map(|x| x.0), Some("A1sg" | "A1pl"))
            {
                i += 3;
            } else {
                i += 2;
            }
            continue;
        }
        if t == "Neg" && sonraki == Some("Aor") && matches!(sonraki2, Some("A1sg" | "A1pl")) {
            if !degil {
                ekler.push("Neg");
            }
            i += 2;
            continue;
        }
        if t == "Imp" {
            if sonraki == Some("A3sg") {
                ekler.push("A3sg");
                i += 2;
                continue;
            } else if sonraki == Some("A2sg") {
                i += 2;
                continue;
            }
        }
        if si == 0 && ilk_etiket == "Pron" {
            if matches!(t, "A1sg" | "A2sg" | "A1pl" | "A2pl")
                && matches!(kok.as_str(), "ben" | "sen" | "biz" | "siz" | "kendi")
            {
                i += 1;
                continue;
            }
            if t == "A3pl"
                && matches!(
                    kok.as_str(),
                    "hepsi"
                        | "çoğu"
                        | "birçoğu"
                        | "birkaçı"
                        | "tümü"
                        | "topu"
                        | "cümlesi"
                        | "herkes"
                        | "umum"
                )
            {
                i += 1;
                continue;
            }
            if matches!(t, "P3sg" | "P3pl")
                && matches!(
                    kok.as_str(),
                    "biri"
                        | "hepsi"
                        | "çoğu"
                        | "birçoğu"
                        | "birkaçı"
                        | "tümü"
                        | "topu"
                        | "cümlesi"
                        | "herbiri"
                        | "hiçbiri"
                        | "öbürü"
                        | "kimi"
                )
            {
                i += 1;
                continue;
            }
        }

        let m: Option<&'static str> = match t {
            "A3sg" | "Pnon" | "P3non" | "Nom" | "Pos" | "Zero" | "Prop" | "Card" | "Ord"
            | "Real" | "Ratio" | "Dist" | "Distrib" | "Time" | "Pers" | "Demons" | "Quant"
            | "Ques" | "PCNom" | "PCDat" | "PCAbl" | "PCIns" | "PCGen" | "PCAcc" | "Imp"
            | "Pres" => None,
            "Neg" if degil => None,
            "Reflex" if ilk_etiket == "Pron" => None,
            "Since" => Some("SinceDoingSo"),
            "A1pl" => Some("A1pl"),
            "A1sg" => Some("A1sg"),
            "A2pl" => Some("A2pl"),
            "A2sg" => Some("A2sg"),
            "A3pl" => Some("A3pl"),
            "Abl" => Some("Abl"),
            "Able" => Some("Able"),
            "Acc" => Some("Acc"),
            "Acquire" => Some("Acquire"),
            "ActOf" => Some("ActOf"),
            "Adamantly" => Some("Adamantly"),
            "AfterDoingSo" => Some("AfterDoingSo"),
            "Agt" => Some("Agt"),
            "Aor" => Some("Aor"),
            "AorPart" => Some("AorPart"),
            "AsIf" => Some("AsIf"),
            "AsLongAs" => Some("AsLongAs"),
            "Become" => Some("Become"),
            "ByDoingSo" => Some("ByDoingSo"),
            "Caus" => Some("Caus"),
            "Cond" => Some("Cond"),
            "Cop" => Some("Cop"),
            "Dat" => Some("Dat"),
            "Desr" => Some("Desr"),
            "Dim" => Some("Dim"),
            "Equ" => Some("Equ"),
            "EverSince" => Some("EverSince"),
            "FeelLike" => Some("FeelLike"),
            "Fut" => Some("Fut"),
            "FutPart" => Some("FutPart"),
            "Gen" => Some("Gen"),
            "Hastily" => Some("Hastily"),
            "Inf1" | "Inf" => Some("Inf1"),
            "Inf2" => Some("Inf2"),
            "Inf3" => Some("Inf3"),
            "Ins" => Some("Ins"),
            "JustLike" => Some("JustLike"),
            "Loc" => Some("Loc"),
            "Ly" => Some("Ly"),
            "Narr" => Some("Narr"),
            "NarrPart" => Some("NarrPart"),
            "Neces" => Some("Neces"),
            "Neg" => Some("Neg"),
            "Ness" => Some("Ness"),
            "NotState" => Some("NotState"),
            "Opt" => Some("Opt"),
            "P1pl" => Some("P1pl"),
            "P1sg" => Some("P1sg"),
            "P2pl" => Some("P2pl"),
            "P2sg" => Some("P2sg"),
            "P3pl" => Some("P3pl"),
            "P3sg" => Some("P3sg"),
            "Pass" => Some("Pass"),
            "Past" => Some("Past"),
            "PastPart" => Some("PastPart"),
            "PresPart" => Some("PresPart"),
            "Prog1" => Some("Prog1"),
            "Prog2" => Some("Prog2"),
            "Rel" => Some("Rel"),
            "Related" => Some("Related"),
            "SinceDoingSo" => Some("SinceDoingSo"),
            "Stay" => Some("Stay"),
            "Unable" => Some("Unable"),
            "When" => Some("When"),
            "While" => Some("While"),
            "With" => Some("With"),
            "Without" => Some("Without"),
            "WithoutBeingAbleToHaveDoneSo" => Some("WithoutBeingAbleToHaveDoneSo"),
            "WithoutHavingDoneSo" => Some("WithoutHavingDoneSo"),
            _ => None,
        };
        if let Some(x) = m {
            ekler.push(x);
        }
        i += 1;
    }
    Altin { kok, tur, ekler }
}

/// Yalnız eğitim kümesindeki gümüş (otomatik) TrMor2018 etiketlerinde ünsüzle biten eşsesli
/// gövdelerin (`senin evinde` → `P2sg`, `Sen otomobiline kurulmuşsun` → `P2sg`,
/// `Planları değiştirmeyin` → `A3pl+Acc`) dilbilgisel uyum hatalarını düzeltir.
/// Geliştirme ve test kümelerine dokunulmaz.
fn gumus_onar(o: &mut Ornek) -> usize {
    let n = o.kelimeler.len();
    let kucuk: Vec<String> = o
        .kelimeler
        .iter()
        .map(|w| kokek_core::phonology::kucult(w))
        .collect();
    let buyuk: Vec<bool> = o
        .kelimeler
        .iter()
        .map(|w| w.chars().next().is_some_and(char::is_uppercase))
        .collect();
    let uygun_zamir = |j: usize| -> bool {
        if !buyuk[j] || j == 0 {
            return true;
        }
        let onceki = o.kelimeler[j - 1].as_str();
        matches!(
            onceki,
            "\"" | "'" | "“" | "‘" | "«" | "." | "!" | "?" | ":" | ";"
        ) || (j == 1 && matches!(onceki, "-" | "–" | "—"))
    };
    let soru_eki = |w: &str| {
        matches!(
            w,
            "mı" | "mi"
                | "mu"
                | "mü"
                | "mısın"
                | "misin"
                | "musun"
                | "müsün"
                | "mıydı"
                | "miydi"
                | "muydu"
                | "müydü"
                | "mıydın"
                | "miydin"
                | "muydun"
                | "müydün"
        )
    };
    let fiil_mi = |a: &Analiz| -> bool {
        let mut st = a.pos == Tur::Verb;
        for e in &a.morphemes {
            match e.id.as_str() {
                "Become" | "Acquire" | "Caus" | "Pass" | "Able" | "Unable" | "EverSince"
                | "Repeat" | "Almost" | "Hastily" | "Stay" | "Start" => st = true,
                "Inf1"
                | "Inf2"
                | "Inf3"
                | "ActOf"
                | "NotState"
                | "Ness"
                | "Dim"
                | "Agt"
                | "With"
                | "Without"
                | "JustLike"
                | "Related"
                | "PastPart"
                | "FutPart"
                | "NarrPart"
                | "AorPart"
                | "PresPart"
                | "FeelLike"
                | "Rel"
                | "Ly"
                | "While"
                | "When"
                | "SinceDoingSo"
                | "ByDoingSo"
                | "Adamantly"
                | "AfterDoingSo"
                | "WithoutBeingAbleToHaveDoneSo"
                | "AsLongAs"
                | "WithoutHavingDoneSo"
                | "AsIf" => st = false,
                _ => {}
            }
        }
        st
    };
    let aday_kisi = |a: &Analiz| -> u8 {
        let fm = fiil_mi(a);
        for e in a.morphemes.iter().rev() {
            match e.id.as_str() {
                "A1sg" => return 1,
                "A2sg" => return 2,
                "A1pl" => return 4,
                "A2pl" => return 5,
                "A3pl" if fm => return 6,
                "A3sg" => return 3,
                _ => {}
            }
        }
        if fm {
            if a.morphemes.is_empty() { 2 } else { 3 }
        } else {
            0
        }
    };
    let mut kisi_maske = vec![0u8; n];
    let mut etken_fiil = vec![false; n];
    let mut fiil_var = vec![false; n];
    let mut isim_tamlayan = vec![false; n];
    for j in 0..n {
        let ad = &o.adaylar[j];
        let mut ortak_kisi: Option<u8> = None;
        if let Some(g) = &o.altin[j] {
            let son_k = g.ekler.last().copied().unwrap_or("");
            if (son_k == "Gen" && !matches!(g.kok.as_str(), "ben" | "sen" | "biz" | "siz"))
                || (matches!(g.tur, Some(Tur::Noun | Tur::ProperNoun | Tur::Abbreviation))
                    && !matches!(son_k, "Acc" | "Dat" | "Loc" | "Abl" | "Gen" | "Ins" | "Equ")
                    && !g
                        .ekler
                        .iter()
                        .any(|&e| matches!(e, "P1sg" | "P2sg" | "P1pl" | "P2pl")))
            {
                isim_tamlayan[j] = true;
            }
        }
        for a in ad {
            let fm = fiil_mi(a);
            if fm {
                fiil_var[j] = true;
                if !a.morphemes.iter().any(|e| e.id.as_str() == "Pass") {
                    etken_fiil[j] = true;
                }
            }
            let k = aday_kisi(a);
            if k != 0 {
                ortak_kisi = match ortak_kisi {
                    None => Some(k),
                    Some(x) if x == k => Some(x),
                    Some(_) => Some(255),
                };
            }
        }
        if let Some(k) = ortak_kisi.filter(|&k| k <= 6) {
            kisi_maske[j] = k;
        }
    }
    for j in 1..n {
        if soru_eki(&kucuk[j]) && kisi_maske[j] != 0 && fiil_var[j - 1] {
            kisi_maske[j - 1] = kisi_maske[j];
        }
    }
    let mut cumle_yuklem = usize::MAX;
    for j in (0..n).rev() {
        if o.kelimeler[j]
            .chars()
            .next()
            .is_some_and(char::is_alphanumeric)
        {
            cumle_yuklem = if j > 0 && soru_eki(&kucuk[j]) {
                j - 1
            } else {
                j
            };
            break;
        }
    }
    let mut alt_yuklem = vec![cumle_yuklem; n];
    let mut aktif = cumle_yuklem;
    for j in (0..n).rev() {
        if matches!(kucuk[j].as_str(), "," | ";" | ":") {
            aktif = usize::MAX;
            continue;
        }
        if aktif == usize::MAX
            && o.kelimeler[j]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric)
            && !soru_eki(&kucuk[j])
            && (fiil_var[j] || kisi_maske[j] != 0)
        {
            aktif = j;
        }
        if aktif != usize::MAX {
            alt_yuklem[j] = aktif;
        }
    }

    let (mut oz, mut tam, mut kalan) = (0u8, 0u8, 0u8);
    let mut duzeltilen = 0usize;
    for i in 0..n {
        let mevcut_tam = tam;
        let mevcut_oz = oz;
        let w = kucuk[i].as_str();
        match w {
            "," | ";" | ":" => {
                oz = 0;
                tam = 0;
                kalan = 0;
            }
            "ve" | "ama" | "fakat" | "ancak" | "çünkü" | "ki" | "oysa" => {
                tam = 0;
                kalan = 0;
            }
            "sen" if uygun_zamir(i) => oz = 2,
            "ben" if uygun_zamir(i) => oz = 1,
            "biz" if uygun_zamir(i) => oz = 4,
            "siz" if uygun_zamir(i) => oz = 5,
            "senin" if uygun_zamir(i) => (tam, kalan) = (2, 3),
            "onun" | "onların" if uygun_zamir(i) => (tam, kalan) = (3, 3),
            _ if kalan > 0
                && o.kelimeler[i]
                    .chars()
                    .next()
                    .is_some_and(char::is_alphanumeric) =>
            {
                kalan -= 1;
                if kalan == 0 {
                    tam = 0;
                }
            }
            _ => {}
        }

        let ky = alt_yuklem[i];
        if o.altin[i].is_none() || i == ky || i == cumle_yuklem {
            continue;
        }
        let ykisi = if ky < n { kisi_maske[ky] } else { 0 };
        let yetken = ky < n && etken_fiil[ky];
        let onceki_tamlayan = i > 0
            && (isim_tamlayan[i - 1]
                || matches!(kucuk[i - 1].as_str(), "tek" | "yalnız" | "kendi"));
        let ad = &o.adaylar[i];
        let km = &o.kok_uyum[i];
        let tm = &mut o.tam_uyum[i];

        // 1) Eşsesli `P3sg` -> `P2sg` (`senin` tamlayanı veya tamlamasız 2. tekil alt-cümle).
        if mevcut_tam == 2
            || ((mevcut_oz == 2 || ykisi == 2) && !onceki_tamlayan && mevcut_tam == 0)
        {
            let mut hedef_p2: Option<usize> = None;
            for (c3, a3) in ad.iter().enumerate() {
                if !tm[c3]
                    || matches!(a3.root.as_str(), "kendi" | "biri" | "hepsi" | "zor")
                    || !a3.morphemes.iter().any(|e| e.id.as_str() == "P3sg")
                {
                    continue;
                }
                let beklenen: Vec<&str> = a3
                    .morphemes
                    .iter()
                    .map(|e| {
                        let k = e.id.as_str();
                        if k == "P3sg" { "P2sg" } else { k }
                    })
                    .collect();
                if let Some((c2, _)) = ad.iter().enumerate().find(|(c2, a2)| {
                    km[*c2]
                        && a2.pos == a3.pos
                        && a2.root == a3.root
                        && a2
                            .morphemes
                            .iter()
                            .map(|e| e.id.as_str())
                            .eq(beklenen.iter().copied())
                }) {
                    hedef_p2 = Some(c2);
                    break;
                }
            }
            if let Some(c2) = hedef_p2 {
                tm.fill(false);
                tm[c2] = true;
                duzeltilen += 1;
                if mevcut_tam == 2 {
                    tam = 0;
                    kalan = 0;
                }
                continue;
            }
        }

        // 2) Tamlamasız `-ları/-leri` + 1./2. kişi etken fiil: `A3pl+P3sg`/`P3pl` -> `A3pl+Acc`.
        if !onceki_tamlayan && mevcut_tam == 0 && yetken && matches!(ykisi, 1 | 2 | 4 | 5) {
            let mut hedef_belirtme: Option<usize> = None;
            for (cn, an) in ad.iter().enumerate() {
                if !tm[cn] {
                    continue;
                }
                let ek_n: Vec<&str> = an.morphemes.iter().map(|e| e.id.as_str()).collect();
                if matches!(
                    ek_n.as_slice(),
                    ["A3pl", "P3sg"] | ["P3pl"] | ["A3pl", "P3pl"]
                ) && let Some((ca, _)) = ad.iter().enumerate().find(|(ca, aa)| {
                    km[*ca]
                        && aa.pos == an.pos
                        && aa.root == an.root
                        && aa
                            .morphemes
                            .iter()
                            .map(|e| e.id.as_str())
                            .eq(["A3pl", "Acc"])
                }) {
                    hedef_belirtme = Some(ca);
                    break;
                }
            }
            if let Some(ca) = hedef_belirtme {
                tm.fill(false);
                tm[ca] = true;
                duzeltilen += 1;
            }
        }
    }
    duzeltilen
}

/// Altın kökü tutan adayın Oflazer etiketleriyle uyum puanı.
fn uyum_puani(a: &Analiz, g: &Altin) -> i32 {
    if g.tur.is_none() && g.ekler.is_empty() {
        return 0;
    }
    let ae: Vec<&str> = a.morphemes.iter().map(|e| e.id.as_str()).collect();
    let mut p = if ae == g.ekler {
        100
    } else if g.ekler.first() == Some(&"P3sg") && ae.as_slice() == &g.ekler[1..] {
        // Bileşik isim (`yılbaşından`) ve `kendini` gibi kök içi örtük 3. tekil iyelik.
        95
    } else {
        let mut tablo = vec![vec![0i32; g.ekler.len() + 1]; ae.len() + 1];
        for i in 0..ae.len() {
            for j in 0..g.ekler.len() {
                tablo[i + 1][j + 1] = if ae[i] == g.ekler[j] {
                    tablo[i][j] + 1
                } else {
                    tablo[i + 1][j].max(tablo[i][j + 1])
                };
            }
        }
        let ortak = tablo[ae.len()][g.ekler.len()];
        let fazla = (ae.len() as i32 - ortak) + (g.ekler.len() as i32 - ortak);
        ortak * 10 - fazla * 6
    };
    if let Some(gt) = g.tur {
        if a.pos == gt {
            p += 20;
        } else if gt == Tur::ProperNoun && a.pos == Tur::Abbreviation {
            p += 18;
        } else if matches!((gt, a.pos), (Tur::Pronoun(_), Tur::Pronoun(_))) {
            p += 8;
        } else if matches!(
            (gt, a.pos),
            (Tur::Noun, Tur::Adjective) | (Tur::Adjective, Tur::Noun)
        ) {
            p += 6;
        } else if matches!(
            (gt, a.pos),
            (Tur::Noun, Tur::ProperNoun) | (Tur::ProperNoun, Tur::Noun)
        ) {
            p += 4;
        }
    }
    p
}

fn ornek_kur(
    belge: usize,
    kelimeler: Vec<String>,
    altin: Vec<Option<Altin>>,
    alan: usize,
    c: &Cozumleyici,
) -> Ornek {
    let lemma_kip = LEMMA.with(|l| l.get());
    let adaylar: Vec<Vec<Analiz>> = kelimeler
        .iter()
        .zip(&altin)
        .map(|(w, g)| match g {
            Some(_) if lemma_kip => c.lemma_adaylari(w),
            Some(_) => c.cozumle(w),
            None => Vec::new(),
        })
        .collect();
    let mut kok_uyum = Vec::with_capacity(adaylar.len());
    let mut tam_uyum = Vec::with_capacity(adaylar.len());
    for (ad, g) in adaylar.iter().zip(&altin) {
        let Some(g) = g else {
            kok_uyum.push(Vec::new());
            tam_uyum.push(Vec::new());
            continue;
        };
        let km: Vec<bool> = ad.iter().map(|a| dogru_kok(a, &g.kok)).collect();
        let en = ad
            .iter()
            .zip(&km)
            .filter(|(_, uygun)| **uygun)
            .map(|(a, _)| uyum_puani(a, g))
            .max();
        let tm: Vec<bool> = match en {
            Some(ep) => ad
                .iter()
                .zip(&km)
                .map(|(a, &uygun)| uygun && uyum_puani(a, g) == ep)
                .collect(),
            None => vec![false; ad.len()],
        };
        kok_uyum.push(km);
        tam_uyum.push(tm);
    }
    Ornek {
        belge,
        kelimeler,
        altin,
        adaylar,
        kok_uyum,
        tam_uyum,
        alan,
    }
}

fn oku(yol: &str, c: &Cozumleyici) -> Vec<Ornek> {
    yasak_denetle(yol);
    let metin = std::fs::read_to_string(yol).expect("trmor");
    let mut v = Vec::new();
    let (mut k, mut a) = (Vec::new(), Vec::new());
    let mut belge_say = 0usize;
    let mut aktif_belge = 0usize;
    for s in metin.lines() {
        if s.starts_with("<CORPUS") || s.starts_with("<DOC") {
            assert!(
                !s.to_ascii_lowercase().contains("handtagged"),
                "handtagged alt kümesi eğitime giremez: {s}"
            );
            if s.starts_with("<DOC") {
                aktif_belge = belge_say;
                belge_say += 1;
            }
        } else if s.starts_with("<S ") {
            k.clear();
            a.clear();
        } else if s.starts_with("</S>") {
            if !k.is_empty() {
                v.push(ornek_kur(
                    aktif_belge,
                    std::mem::take(&mut k),
                    std::mem::take(&mut a),
                    0,
                    c,
                ));
            }
        } else if !s.starts_with('<') {
            let p: Vec<&str> = s.split('\t').collect();
            k.push(p[0].to_string());
            a.push((harf_mi(p[0]) && p.len() > 1).then(|| altin_coz(p[1])));
        }
    }
    v
}

/// UD CoNLL-U: çok sözcüklü token yüzeyiyle, ilk alt sözcüğün lemmasıyla (kiyas/olc.py gibi).
fn oku_ud(yol: &str, c: &Cozumleyici) -> Vec<Ornek> {
    let metin = std::fs::read_to_string(yol).expect("ud");
    let mut v = Vec::new();
    for (sira, blok) in metin.split("\n\n").enumerate() {
        let (mut k, mut a): (Vec<String>, Vec<Option<Altin>>) = (Vec::new(), Vec::new());
        let mut atla_son = 0usize;
        let mut bekleyen: Option<usize> = None;
        for s in blok
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let p: Vec<&str> = s.split('\t').collect();
            if let Some((x, y)) = p[0].split_once('-') {
                atla_son = y.parse().unwrap();
                bekleyen = Some(x.parse().unwrap());
                k.push(p[1].to_string());
                a.push(None);
                continue;
            }
            let Ok(no) = p[0].parse::<usize>() else {
                continue;
            };
            if bekleyen == Some(no) {
                let son = a.len() - 1;
                a[son] = harf_mi(&k[son]).then(|| Altin {
                    kok: norm(p[2]),
                    tur: None,
                    ekler: Vec::new(),
                });
                bekleyen = None;
                continue;
            }
            if no <= atla_son {
                continue;
            }
            k.push(p[1].to_string());
            a.push(harf_mi(p[1]).then(|| Altin {
                kok: norm(p[2]),
                tur: None,
                ekler: Vec::new(),
            }));
        }
        if !k.is_empty() {
            v.push(ornek_kur(sira, k, a, 0, c));
        }
    }
    v
}

struct Olcum {
    ilk_kok: f64,
    acgozlu_kok: f64,
    viterbi_kok: f64,
    ilk_tam: f64,
    acgozlu_tam: f64,
    viterbi_tam: f64,
    tavan: f64,
}

struct ViterbiAgirlik<'a> {
    w: &'a kokek_core::lexicon::HizliMap<u64, f32>,
    alan_w: &'a HashMap<u64, f32>,
    alan_ac: bool,
}

fn viterbi_agirlikla(
    cu: &Cumle,
    adaylar: &[Vec<Analiz>],
    oz: OzellikFn,
    ag: &ViterbiAgirlik<'_>,
    maske: Option<&[Vec<bool>]>,
    f: &mut Vec<u64>,
) -> Vec<Option<usize>> {
    let n = adaylar.len();
    let mut secim = vec![None; n];
    let mut zincir_bas: Option<usize> = None;
    let mut izler: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut onceki_skorlar: Vec<f32> = Vec::new();
    let mut simdi_skorlar: Vec<f32> = Vec::new();

    let anlik_skor = |f: &[u64]| -> f32 {
        if ag.alan_ac {
            f.iter()
                .map(|k| {
                    ag.w.get(k).copied().unwrap_or(0.0) + ag.alan_w.get(k).copied().unwrap_or(0.0)
                })
                .sum()
        } else {
            f.iter().map(|k| ag.w.get(k).copied().unwrap_or(0.0)).sum()
        }
    };

    let iz_coz = |bitis: usize,
                  bas: usize,
                  son_dp: &[f32],
                  iz_tablo: &[Vec<usize>],
                  cikti: &mut [Option<usize>]| {
        let mut en_k = 0usize;
        let mut en_s = f32::NEG_INFINITY;
        for (k, &s) in son_dp.iter().enumerate() {
            if s > en_s {
                en_s = s;
                en_k = k;
            }
        }
        let mut k = en_k;
        for j in (bas..bitis).rev() {
            cikti[j] = Some(k);
            if j > bas {
                k = iz_tablo[j][k];
            }
        }
    };

    for (i, ad) in adaylar.iter().enumerate() {
        if ad.is_empty() {
            if let Some(bas) = zincir_bas.take() {
                iz_coz(i, bas, &onceki_skorlar, &izler, &mut secim);
            }
            onceki_skorlar.clear();
            izler.push(Vec::new());
            continue;
        }
        if zincir_bas.is_none() {
            zincir_bas = Some(i);
        }
        let m = onceki_skorlar.len();
        if m <= 1 && ad.len() == 1 {
            izler.push(vec![0]);
            onceki_skorlar.clear();
            onceki_skorlar.push(0.0);
            continue;
        }
        let m_aktif = maske.and_then(|ms| {
            let mk = ms[i].as_slice();
            mk.iter().any(|&x| x).then_some(mk)
        });
        simdi_skorlar.clear();
        simdi_skorlar.resize(ad.len(), f32::NEG_INFINITY);
        let mut iz = vec![0usize; ad.len()];

        if m == 0 {
            for (k, a) in ad.iter().enumerate() {
                if m_aktif.is_some_and(|mk| !mk[k]) {
                    continue;
                }
                oz(cu, i, a, None, f);
                simdi_skorlar[k] = anlik_skor(f);
            }
        } else {
            for (k, a) in ad.iter().enumerate() {
                if m_aktif.is_some_and(|mk| !mk[k]) {
                    continue;
                }
                let mut en_p = 0usize;
                let mut en_s = f32::NEG_INFINITY;
                for (p, &p_skor) in onceki_skorlar.iter().enumerate() {
                    if p_skor == f32::NEG_INFINITY {
                        continue;
                    }
                    oz(cu, i, a, Some(&adaylar[i - 1][p]), f);
                    let s = p_skor + anlik_skor(f);
                    if s > en_s {
                        en_s = s;
                        en_p = p;
                    }
                }
                iz[k] = en_p;
                simdi_skorlar[k] = if ad.len() == 1 { 0.0 } else { en_s };
            }
        }
        izler.push(iz);
        std::mem::swap(&mut onceki_skorlar, &mut simdi_skorlar);
    }

    if let Some(bas) = zincir_bas {
        iz_coz(n, bas, &onceki_skorlar, &izler, &mut secim);
    }
    secim
}

fn siki_tam_uyum(a: &Analiz, g: &Altin) -> bool {
    if !dogru_kok(a, &g.kok) {
        return false;
    }
    let ae: Vec<&str> = a.morphemes.iter().map(|e| e.id.as_str()).collect();
    let ek_tam =
        ae == g.ekler || (g.ekler.first() == Some(&"P3sg") && ae.as_slice() == &g.ekler[1..]);
    if !ek_tam {
        return false;
    }
    match g.tur {
        None => true,
        Some(gt) => {
            a.pos == gt
                || (gt == Tur::ProperNoun && a.pos == Tur::Abbreviation)
                || matches!((gt, a.pos), (Tur::Pronoun(_), Tur::Pronoun(_)))
        }
    }
}

/// Kesin iki yönlü McNemar binom p-değeri (`b`: baz yanlış & aday doğru, `c`: baz doğru & aday yanlış).
fn mcnemar_kesin_p(b: usize, c: usize) -> f64 {
    let n = b + c;
    if n == 0 {
        return 1.0;
    }
    let k = b.min(c);
    let mut ln_f = vec![0.0f64; n + 1];
    for i in 1..=n {
        ln_f[i] = ln_f[i - 1] + (i as f64).ln();
    }
    let n_ln2 = (n as f64) * std::f64::consts::LN_2;
    let mut top = 0.0f64;
    for i in 0..=k {
        let lp = ln_f[n] - ln_f[i] - ln_f[n - i] - n_ln2;
        top += lp.exp();
    }
    (2.0 * top).min(1.0)
}

type DogrulukVektor = [Vec<u8>; 3];

struct AdaySonuc {
    sema: SemaSecimi,
    en_tur: usize,
    ham_say: usize,
    bud_say: usize,
    vektor: DogrulukVektor,
}

fn mcnemar_say(taban: &[u8], aday: &[u8]) -> (usize, usize, f64) {
    let (mut b, mut c) = (0usize, 0usize);
    for (&x, &y) in taban.iter().zip(aday) {
        if x == 0 && y == 1 {
            b += 1;
        } else if x == 1 && y == 0 {
            c += 1;
        }
    }
    (b, c, mcnemar_kesin_p(b, c))
}

fn olc_vektor_sema(m: &Model, ornekler: &[&Ornek], sema: SemaSecimi) -> DogrulukVektor {
    let oz = sema.ozellik_fn();
    let mut v: [Vec<u8>; 3] = Default::default();
    for o in ornekler {
        let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
        let c = Cumle::new(&ham);
        if sema.baglam_gerekli() {
            c.baglam_kur(&o.adaylar);
        }
        let sec_vit = m.sec_viterbi_ile(&c, &o.adaylar, oz);
        for (i, g) in o.altin.iter().enumerate() {
            let Some(g) = g else {
                continue;
            };
            let (k, t, s) = sec_vit[i].map_or((false, false, false), |idx| {
                (
                    o.kok_uyum[i][idx],
                    o.tam_uyum[i][idx],
                    siki_tam_uyum(&o.adaylar[i][idx], g),
                )
            });
            v[0].push(u8::from(k));
            v[1].push(u8::from(t));
            v[2].push(u8::from(s));
        }
    }
    v
}

fn j7_dev_ablasyon_calistir(
    egitim_ham: &[&Ornek],
    gelistirme: &[&Ornek],
    turlar: usize,
    esik: f32,
) {
    let adaylar = [
        SemaSecimi::V2Full,
        SemaSecimi::L3,
        SemaSecimi::L3_63_64,
        SemaSecimi::L3_63_64_65,
        SemaSecimi::L3_63_64_58,
    ];
    let cikti_dizin = std::env::var("J7_OUT_DIR").ok();
    if let Some(ref d) = cikti_dizin {
        std::fs::create_dir_all(d).expect("J7_OUT_DIR oluşturulamadı");
    }

    let sonuclar: Vec<AdaySonuc> = std::thread::scope(|s| {
        let handles: Vec<_> = adaylar
            .iter()
            .map(|&sema| {
                let cikti_dizin = &cikti_dizin;
                s.spawn(move || {
                    let oz = sema.ozellik_fn();
                    let mut egitim: Vec<&Ornek> = egitim_ham.to_vec();
                    let mut e = Egitici::default();
                    let bos_alan: HashMap<u64, f32> = HashMap::new();
                    let mut f = Vec::new();
                    let mut g = Vec::new();
                    let mut tohum: u64 = 7;
                    let mut en_iyi: Option<(f64, usize, Model)> = None;

                    for tur in 0..turlar {
                        for i in (1..egitim.len()).rev() {
                            tohum = tohum
                                .wrapping_mul(6364136223846793005)
                                .wrapping_add(1442695040888963407);
                            egitim.swap(i, (tohum >> 33) as usize % (i + 1));
                        }
                        for o in &egitim {
                            let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
                            let cu = Cumle::new(&ham);
                            if sema.baglam_gerekli() {
                                cu.baglam_kur(&o.adaylar);
                            }
                            e.c += 1.0;
                            let ag = ViterbiAgirlik {
                                w: &e.w,
                                alan_w: &bos_alan,
                                alan_ac: false,
                            };
                            let tahmin = viterbi_agirlikla(&cu, &o.adaylar, oz, &ag, None, &mut f);
                            let hata_var = o.adaylar.iter().enumerate().any(|(i, ad)| {
                                if ad.is_empty() || o.altin[i].is_none() {
                                    return false;
                                }
                                let tm = o.tam_uyum[i].as_slice();
                                tm.iter().any(|&x| x) && tahmin[i].is_none_or(|t| !tm[t])
                            });
                            if hata_var {
                                let altin_yol = viterbi_agirlikla(
                                    &cu,
                                    &o.adaylar,
                                    oz,
                                    &ag,
                                    Some(&o.tam_uyum),
                                    &mut f,
                                );
                                let mut onceki_d: Option<&Analiz> = None;
                                let mut onceki_t: Option<&Analiz> = None;
                                for (i, ad) in o.adaylar.iter().enumerate() {
                                    let (Some(d), Some(t)) = (altin_yol[i], tahmin[i]) else {
                                        onceki_d = None;
                                        onceki_t = None;
                                        continue;
                                    };
                                    let ayni_onceki = match (onceki_d, onceki_t) {
                                        (None, None) => true,
                                        (Some(x), Some(y)) => std::ptr::eq(x, y),
                                        _ => false,
                                    };
                                    if d != t || !ayni_onceki {
                                        oz(&cu, i, &ad[d], onceki_d, &mut f);
                                        oz(&cu, i, &ad[t], onceki_t, &mut g);
                                        e.guncelle(f.iter().copied(), 1.0);
                                        e.guncelle(g.iter().copied(), -1.0);
                                    }
                                    onceki_d = Some(&ad[d]);
                                    onceki_t = Some(&ad[t]);
                                }
                            }
                        }
                        let m = e.model();
                        let v = olc_vektor_sema(&m, gelistirme, sema);
                        let n = v[0].len().max(1) as f64;
                        let kok_p = 100.0 * v[0].iter().filter(|&&x| x == 1).count() as f64 / n;
                        let tam_p = 100.0 * v[1].iter().filter(|&&x| x == 1).count() as f64 / n;
                        let siki_p = 100.0 * v[2].iter().filter(|&&x| x == 1).count() as f64 / n;
                        eprintln!(
                            "  [{}] tur {tur}: dev kök %{kok_p:.3} · tam_uyum %{tam_p:.3} · tam_siki %{siki_p:.3} · {} ham özellik",
                            sema.ad(),
                            m.agirlik.len()
                        );
                        let olcut = kok_p + tam_p;
                        if en_iyi.as_ref().is_none_or(|(b, _, _)| olcut > *b) {
                            en_iyi = Some((olcut, tur, m));
                        }
                    }

                    let (_, en_tur, mut m) = en_iyi.unwrap();
                    let ham_say = m.agirlik.len();
                    m.agirlik.retain(|_, w| w.abs() >= esik);
                    let bud_say = m.agirlik.len();
                    let v = olc_vektor_sema(&m, gelistirme, sema);
                    if let Some(d) = cikti_dizin {
                        let yol = format!("{d}/{}.bin", sema.dosya_eki());
                        std::fs::write(&yol, m.bayt()).expect("aday bin yazılamadı");
                    }
                    AdaySonuc {
                        sema,
                        en_tur,
                        ham_say,
                        bud_say,
                        vektor: v,
                    }
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let taban = &sonuclar[0].vektor;
    let n = taban[0].len();
    println!(
        "\n=== J7 AŞAMA A — TrMor2018 <DOC> DEV ŞABLON SEÇİMİ (n={n} harf tokenı, test DOKUNULMADI) ==="
    );
    for s in &sonuclar {
        let v = &s.vektor;
        let dk = v[0].iter().filter(|&&x| x == 1).count();
        let dt = v[1].iter().filter(|&&x| x == 1).count();
        let ds = v[2].iter().filter(|&&x| x == 1).count();
        let pk = 100.0 * dk as f64 / n as f64;
        let pt = 100.0 * dt as f64 / n as f64;
        let ps = 100.0 * ds as f64 / n as f64;
        let (bk, ck, pval_k) = mcnemar_say(&taban[0], &v[0]);
        let (bt, ct, pval_t) = mcnemar_say(&taban[1], &v[1]);
        let (bs, cs, pval_s) = mcnemar_say(&taban[2], &v[2]);
        println!(
            "{:<20} | tur={} | ham={:>7} | bud={:>7} | kok={pk:.4}% ({dk}) [b={bk},c={ck},p={pval_k:.3e}] | tam_uyum={pt:.4}% ({dt}) [b={bt},c={ct},p={pval_t:.3e}] | tam_siki={ps:.4}% ({ds}) [b={bs},c={cs},p={pval_s:.3e}]",
            s.sema.ad(),
            s.en_tur,
            s.ham_say,
            s.bud_say,
        );
    }
    println!("\n=== İKİLİ KARŞILAŞTIRMALAR (Aday i vs Aday j, DEV) ===");
    for i in 1..sonuclar.len() {
        for j in (i + 1)..sonuclar.len() {
            let (bk, ck, pval_k) = mcnemar_say(&sonuclar[i].vektor[0], &sonuclar[j].vektor[0]);
            let (bt, ct, pval_t) = mcnemar_say(&sonuclar[i].vektor[1], &sonuclar[j].vektor[1]);
            let (bs, cs, pval_s) = mcnemar_say(&sonuclar[i].vektor[2], &sonuclar[j].vektor[2]);
            println!(
                "{:<18} -> {:<18} | kok [b={bk},c={ck},p={pval_k:.3e}] | tam_uyum [b={bt},c={ct},p={pval_t:.3e}] | tam_siki [b={bs},c={cs},p={pval_s:.3e}]",
                sonuclar[i].sema.ad(),
                sonuclar[j].sema.ad()
            );
        }
    }
}

fn olc(m: &Model, ornekler: &[&Ornek]) -> Olcum {
    let lemma_kip = LEMMA.with(|l| l.get());
    let sema = SEMA.with(|s| s.get());
    let (
        mut n,
        mut ilk_kok,
        mut acg_kok,
        mut vit_kok,
        mut ilk_tam,
        mut acg_tam,
        mut vit_tam,
        mut tavan,
    ) = (
        0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize,
    );
    for o in ornekler {
        let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
        let mut c = Cumle::new(&ham);
        let (secim_acg, secim_vit) = if lemma_kip {
            c.turleri_kur(&o.adaylar);
            let a = m.sec_acgozlu_ile(&c, &o.adaylar, ozellik_fn());
            let v = m.sec_viterbi_ile(&c, &o.adaylar, ozellik_fn());
            (a, v)
        } else if sema == SemaSecimi::Varsayilan {
            let a = m.sec_acgozlu(&c, &o.adaylar);
            let v = m.sec_viterbi(&c, &o.adaylar);
            (a, v)
        } else {
            if sema.baglam_gerekli() {
                c.baglam_kur(&o.adaylar);
            }
            let oz = sema.ozellik_fn();
            let a = m.sec_acgozlu_ile(&c, &o.adaylar, oz);
            let v = m.sec_viterbi_ile(&c, &o.adaylar, oz);
            (a, v)
        };
        for (i, g) in o.altin.iter().enumerate() {
            if g.is_none() {
                continue;
            }
            n += 1;
            let km = &o.kok_uyum[i];
            let tm = &o.tam_uyum[i];
            ilk_kok += usize::from(km.first().copied().unwrap_or(false));
            ilk_tam += usize::from(tm.first().copied().unwrap_or(false));
            if let Some(s) = secim_acg[i] {
                acg_kok += usize::from(km[s]);
                acg_tam += usize::from(tm[s]);
            }
            if let Some(s) = secim_vit[i] {
                vit_kok += usize::from(km[s]);
                vit_tam += usize::from(tm[s]);
            }
            tavan += usize::from(km.iter().any(|&x| x));
        }
    }
    let y = |x: usize| 100.0 * x as f64 / n.max(1) as f64;
    Olcum {
        ilk_kok: y(ilk_kok),
        acgozlu_kok: y(acg_kok),
        viterbi_kok: y(vit_kok),
        ilk_tam: y(ilk_tam),
        acgozlu_tam: y(acg_tam),
        viterbi_tam: y(vit_tam),
        tavan: y(tavan),
    }
}

fn j7_kiyas_calistir(args: &[String]) {
    let old_kkm1_yol = &args[2];
    let new_kkm1_yol = &args[3];
    let new_bin_yol = &args[4];
    let trmor_yol = &args[5];
    let ud_yollar = &args[6];

    let c = Cozumleyici::new();
    let old_bytes = std::fs::read(old_kkm1_yol).expect("old secim.kkm1");
    let old_q = QuantizedModel::from_vec(old_bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH_V2)
        .expect("old V2Full KKM1 doğrulanamadı");
    let new_bytes = std::fs::read(new_kkm1_yol).expect("new secim.kkm1");
    let new_q = QuantizedModel::from_vec(new_bytes, ModelKind::Analysis, ANALYSIS_SCHEMA_HASH)
        .expect("new V3Pruned KKM1 doğrulanamadı");
    let new_bin_bytes = std::fs::read(new_bin_yol).expect("new secim.bin");
    let new_f32 = Model::baytlardan(&new_bin_bytes);

    // 1. TrMor2018 <DOC> test (b % 10 == 9): V2Full (0b00ee6) vs V3Pruned + i16 sadakat + hızlı↔genel eşitliği.
    let ornekler = oku(trmor_yol, &c);
    let test: Vec<&Ornek> = ornekler.iter().filter(|o| o.belge % 10 == 9).collect();

    let mut old_v: DogrulukVektor = Default::default();
    let mut new_v: DogrulukVektor = Default::default();
    let mut f32_v: DogrulukVektor = Default::default();
    let (mut tok_tumu, mut tok_i16_ayni, mut tok_altin, mut tok_altin_i16_ayni) = (0usize, 0, 0, 0);
    let mut hizli_genel_fark = 0usize;

    for o in &test {
        let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
        let cu_old = Cumle::new(&ham);
        cu_old.baglam_kur(&o.adaylar);
        let s_old = old_q.sec_viterbi_ile(&cu_old, &o.adaylar, oz_v2full);

        let cu_new = Cumle::new(&ham);
        let s_new = new_q.sec_viterbi(&cu_new, &o.adaylar);
        let s_new_genel = new_q.sec_viterbi_ile(&cu_new, &o.adaylar, ozellikler);
        if s_new != s_new_genel {
            hizli_genel_fark += 1;
        }
        let s_f32 = new_f32.sec_viterbi(&cu_new, &o.adaylar);

        for (i, g) in o.altin.iter().enumerate() {
            if !o.adaylar[i].is_empty() {
                tok_tumu += 1;
                if s_new[i] == s_f32[i] {
                    tok_i16_ayni += 1;
                }
            }
            let Some(g) = g else {
                continue;
            };
            tok_altin += 1;
            if s_new[i] == s_f32[i] {
                tok_altin_i16_ayni += 1;
            }
            for (sec, out) in [
                (&s_old, &mut old_v),
                (&s_new, &mut new_v),
                (&s_f32, &mut f32_v),
            ] {
                let (k, t, s) = sec[i].map_or((false, false, false), |idx| {
                    (
                        o.kok_uyum[i][idx],
                        o.tam_uyum[i][idx],
                        siki_tam_uyum(&o.adaylar[i][idx], g),
                    )
                });
                out[0].push(u8::from(k));
                out[1].push(u8::from(t));
                out[2].push(u8::from(s));
            }
        }
    }

    let y = |v: &[u8]| {
        let d = v.iter().filter(|&&x| x == 1).count();
        (100.0 * d as f64 / v.len().max(1) as f64, d)
    };
    println!(
        "\n=== J7 AŞAMA C.1 — TrMor2018 <DOC> KİLİTLİ TEST (cümle={}, harf tokenı={tok_altin}) ===",
        test.len()
    );
    for (ad, idx) in [("kok", 0), ("tam_uyum", 1), ("tam_siki", 2)] {
        let (po, do_) = y(&old_v[idx]);
        let (pn, dn) = y(&new_v[idx]);
        let (pf, df) = y(&f32_v[idx]);
        let (b, c_cnt, p) = mcnemar_say(&old_v[idx], &new_v[idx]);
        println!(
            "{ad:<10} | eski V2Full(0b00ee6)={po:.4}% ({do_}) | yeni V3Pruned(i16)={pn:.4}% ({dn}) | f32={pf:.4}% ({df}) | fark={:+.4} pp | McNemar b={b}, c={c_cnt}, p={p:.4e}",
            pn - po
        );
    }
    println!(
        "=== J7 AŞAMA C.2 — i16 NİCEMLEME SADAKATİ & HIZLI↔GENEL DENETİMİ ===\n\
         altin tokenlar: {tok_altin_i16_ayni}/{tok_altin} ({:.4}%) · tüm adaylı tokenlar: {tok_i16_ayni}/{tok_tumu} ({:.4}%) · hızlı!=genel cümle: {hizli_genel_fark}",
        100.0 * tok_altin_i16_ayni as f64 / tok_altin.max(1) as f64,
        100.0 * tok_i16_ayni as f64 / tok_tumu.max(1) as f64,
    );

    // 2. UD 2.18 salt-okuma UPOS yan-etki ölçümü (mevcut data/upos.kkm1 sabit, eski V2Full vs yeni V3Pruned secim).
    let upos_bytes = std::fs::read("data/upos.kkm1").expect("data/upos.kkm1");
    let upos = QuantizedUposModel::from_vec(upos_bytes, UPOS_SCHEMA_HASH).expect("upos.kkm1");
    println!(
        "\n=== J7 AŞAMA C.4 — UD 2.18 UPOS SALT-OKUMA YAN-ETKİ KONTROLÜ (data/upos.kkm1 SABİT) ==="
    );
    let (mut top_da, mut top_db, mut top_n, mut top_b, mut top_c) = (0usize, 0, 0, 0, 0);
    for yol in ud_yollar.split(',') {
        let metin = std::fs::read_to_string(yol).expect("UD test dosyası");
        let (mut da, mut db, mut n, mut bc_b, mut bc_c) = (0usize, 0, 0, 0, 0);
        for blok in metin.split("\n\n") {
            let (mut k, mut alt): (Vec<String>, Vec<usize>) = (Vec::new(), Vec::new());
            let mut atla = 0usize;
            let mut bekle: Option<usize> = None;
            for s in blok
                .lines()
                .filter(|s| !s.starts_with('#') && !s.is_empty())
            {
                let p: Vec<&str> = s.split('\t').collect();
                if let Some((x, y_end)) = p[0].split_once('-') {
                    atla = y_end.parse().unwrap();
                    bekle = Some(x.parse().unwrap());
                    k.push(p[1].to_string());
                    alt.push(usize::MAX);
                    continue;
                }
                let Ok(no) = p[0].parse::<usize>() else {
                    continue;
                };
                let tag = UPOS.iter().position(|u| *u == p[3]).unwrap_or(16);
                if bekle == Some(no) {
                    *alt.last_mut().unwrap() = tag;
                    bekle = None;
                } else if no > atla {
                    k.push(p[1].to_string());
                    alt.push(tag);
                }
            }
            if k.is_empty() {
                continue;
            }
            let ham: Vec<&str> = k.iter().map(String::as_str).collect();
            let adaylar: Vec<Vec<Analiz>> = ham.iter().map(|w| c.cozumle(w)).collect();
            let lemma: Vec<Vec<Analiz>> = ham.iter().map(|w| c.lemma_adaylari(w)).collect();

            let cu_old = Cumle::new(&ham);
            cu_old.baglam_kur(&adaylar);
            let idx_old = old_q.sec_viterbi_ile(&cu_old, &adaylar, oz_v2full);
            let kok_old: Vec<Option<Analiz>> = adaylar
                .iter()
                .zip(idx_old)
                .map(|(ad, s)| s.map(|i| ad[i].clone()))
                .collect();

            let kok_new = c.cumle(&ham);

            let mut cu_u = Cumle::new(&ham);
            cu_u.turleri_kur(&lemma);
            let pred_old = upos.sec(&cu_u, &kok_old);
            let pred_new = upos.sec(&cu_u, &kok_new);

            for ((&yo, &yn), &g) in pred_old.iter().zip(&pred_new).zip(&alt) {
                n += 1;
                let ok_o = yo == g;
                let ok_n = yn == g;
                da += usize::from(ok_o);
                db += usize::from(ok_n);
                if !ok_o && ok_n {
                    bc_b += 1;
                } else if ok_o && !ok_n {
                    bc_c += 1;
                }
            }
        }
        let po = 100.0 * da as f64 / n.max(1) as f64;
        let pn = 100.0 * db as f64 / n.max(1) as f64;
        let p = mcnemar_kesin_p(bc_b, bc_c);
        println!(
            "{yol}: eski(V2Full)={po:.3}% ({da}/{n}) | yeni(V3Pruned)={pn:.3}% ({db}/{n}) | fark={:+.3} pp | McNemar b={bc_b}, c={bc_c}, p={p:.3e}",
            pn - po
        );
        top_da += da;
        top_db += db;
        top_n += n;
        top_b += bc_b;
        top_c += bc_c;
    }
    if top_n > 0 {
        let po = 100.0 * top_da as f64 / top_n as f64;
        let pn = 100.0 * top_db as f64 / top_n as f64;
        let p = mcnemar_kesin_p(top_b, top_c);
        println!(
            "MIKRO: eski(V2Full)={po:.3}% ({top_da}/{top_n}) | yeni(V3Pruned)={pn:.3}% ({top_db}/{top_n}) | fark={:+.3} pp | McNemar b={top_b}, c={top_c}, p={p:.3e}",
            pn - po
        );
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).map(String::as_str) == Some("j7-kiyas") {
        j7_kiyas_calistir(&a);
        return;
    }
    let turlar = 8;
    let c = Cozumleyici::new();
    // UD lemma modeli: `egit ud egitim1,egitim2 gelistirme1,gelistirme2 [tur]` (test yok, UD ile ölç).
    let ud_mod = a[1] == "ud";
    LEMMA.with(|l| l.set(ud_mod));
    let sema = if ud_mod {
        SemaSecimi::Varsayilan
    } else {
        SemaSecimi::from_env()
    };
    SEMA.with(|s| s.set(sema));
    let alan_no = |y: &str, sira: usize| -> usize {
        let k = y.to_ascii_lowercase();
        if k.contains("boun") {
            0
        } else if k.contains("kenet") {
            1
        } else if k.contains("penn") {
            2
        } else {
            (sira + 3).min(7)
        }
    };
    let ud_oku = |yollar: &str| -> Vec<Ornek> {
        yollar
            .split(',')
            .enumerate()
            .flat_map(|(sira, y)| {
                yasak_denetle(y);
                let alan = alan_no(y, sira);
                let mut v = oku_ud(y, &c);
                v.iter_mut().for_each(|o| o.alan = alan);
                v
            })
            .collect()
    };
    let (mut ornekler, ud_gelistirme) = if ud_mod {
        (ud_oku(&a[2]), ud_oku(&a[3]))
    } else {
        (oku(&a[1], &c), Vec::new())
    };
    let turlar: usize = a
        .get(if ud_mod { 4 } else { 2 })
        .map_or(turlar, |s| s.parse().unwrap());
    let cumle_bolme = std::env::var("BOLME").is_ok_and(|s| s == "cumle");
    let anahtar = |i: usize, o: &Ornek| if cumle_bolme { i } else { o.belge };
    let mut onarilan = 0usize;
    if !ud_mod {
        for (i, o) in ornekler.iter_mut().enumerate() {
            if anahtar(i, o) % 10 < 8 {
                onarilan += gumus_onar(o);
            }
        }
    }
    let bol = |r: usize| -> Vec<&Ornek> {
        ornekler
            .iter()
            .enumerate()
            .filter(|(i, o)| !ud_mod && anahtar(*i, o) % 10 == r)
            .map(|(_, o)| o)
            .collect()
    };
    let (gelistirme, test) = if ud_mod {
        (ud_gelistirme.iter().collect(), Vec::new())
    } else {
        (bol(8), bol(9))
    };
    let mut egitim: Vec<&Ornek> = ornekler
        .iter()
        .enumerate()
        .filter(|(i, o)| ud_mod || anahtar(*i, o) % 10 < 8)
        .map(|(_, o)| o)
        .collect();
    if !ud_mod {
        eprintln!(
            "bölme: {} · eğitim {} · geliştirme {} · test {} cümle (gümüş uyum düzeltmesi: {} kelime)",
            if cumle_bolme {
                "cümle (i%10)"
            } else {
                "belge (<DOC %10)"
            },
            egitim.len(),
            gelistirme.len(),
            test.len(),
            onarilan
        );
    } else {
        eprintln!(
            "UD lemma · eğitim {} · geliştirme {} cümle",
            egitim.len(),
            gelistirme.len()
        );
    }
    if !ud_mod && std::env::var("J7_DEV_ABLASYON").ok().as_deref() == Some("1") {
        let esik: f32 = std::env::var("ESIK")
            .ok()
            .map_or(0.8, |s| s.parse().unwrap());
        j7_dev_ablasyon_calistir(&egitim, &gelistirme, turlar, esik);
        return;
    }
    let viterbi_kip = std::env::var("VITERBI").map_or(!ud_mod, |s| s != "0");
    let mut e = Egitici::default();
    // Alan uyarlaması (ALAN=1): ağaç bankası başına ek ağırlıklar çelişen uzlaşımı emer; modele
    // yalnız ortak ağırlıklar yazılır (Daumé 2007).
    let alan_ac = std::env::var("ALAN").is_ok();
    let mut alanlar: Vec<HashMap<u64, f32>> = vec![HashMap::new(); 8];
    let mut f = Vec::new();
    let mut g = Vec::new();
    let mut tohum: u64 = 7;
    let mut en_iyi: Option<(f64, Model)> = None;
    for tur in 0..turlar {
        // Deterministik karıştırma (LCG + Fisher-Yates).
        for i in (1..egitim.len()).rev() {
            tohum = tohum
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            egitim.swap(i, (tohum >> 33) as usize % (i + 1));
        }
        for o in &egitim {
            let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
            let mut cu = Cumle::new(&ham);
            if ud_mod {
                cu.turleri_kur(&o.adaylar);
            } else if sema.baglam_gerekli() {
                cu.baglam_kur(&o.adaylar);
            }
            let oz = ozellik_fn();
            if viterbi_kip {
                e.c += 1.0;
                let ag = ViterbiAgirlik {
                    w: &e.w,
                    alan_w: &alanlar[o.alan],
                    alan_ac,
                };
                let tahmin = viterbi_agirlikla(&cu, &o.adaylar, oz, &ag, None, &mut f);
                let hata_var = o.adaylar.iter().enumerate().any(|(i, ad)| {
                    if ad.is_empty() || o.altin[i].is_none() {
                        return false;
                    }
                    let tm = o.tam_uyum[i].as_slice();
                    tm.iter().any(|&x| x) && tahmin[i].is_none_or(|t| !tm[t])
                });
                if hata_var {
                    let altin_yol =
                        viterbi_agirlikla(&cu, &o.adaylar, oz, &ag, Some(&o.tam_uyum), &mut f);
                    let mut onceki_d: Option<&Analiz> = None;
                    let mut onceki_t: Option<&Analiz> = None;
                    for (i, ad) in o.adaylar.iter().enumerate() {
                        let (Some(d), Some(t)) = (altin_yol[i], tahmin[i]) else {
                            onceki_d = None;
                            onceki_t = None;
                            continue;
                        };
                        let ayni_onceki = match (onceki_d, onceki_t) {
                            (None, None) => true,
                            (Some(x), Some(y)) => std::ptr::eq(x, y),
                            _ => false,
                        };
                        if d != t || !ayni_onceki {
                            oz(&cu, i, &ad[d], onceki_d, &mut f);
                            oz(&cu, i, &ad[t], onceki_t, &mut g);
                            e.guncelle(f.iter().copied(), 1.0);
                            e.guncelle(g.iter().copied(), -1.0);
                            if alan_ac {
                                for k in &f {
                                    *alanlar[o.alan].entry(*k).or_default() += 1.0;
                                }
                                for k in &g {
                                    *alanlar[o.alan].entry(*k).or_default() -= 1.0;
                                }
                            }
                        }
                        onceki_d = Some(&ad[d]);
                        onceki_t = Some(&ad[t]);
                    }
                }
            } else {
                let mut onceki: Option<&Analiz> = None;
                for (i, ad) in o.adaylar.iter().enumerate() {
                    e.c += 1.0;
                    if ad.is_empty() {
                        onceki = None;
                        continue;
                    }
                    let skor = |a: &Analiz, f: &mut Vec<u64>| {
                        oz(&cu, i, a, onceki, f);
                        f.iter()
                            .map(|k| {
                                e.w.get(k).copied().unwrap_or(0.0)
                                    + alanlar[o.alan].get(k).copied().unwrap_or(0.0)
                            })
                            .sum::<f32>()
                    };
                    let en_filtre = |ad: &[Analiz], maske: Option<&[bool]>, f: &mut Vec<u64>| {
                        ad.iter()
                            .enumerate()
                            .filter(|(k, _)| maske.is_none_or(|m| m[*k]))
                            .map(|(k, a)| (k, skor(a, f)))
                            .max_by(|x, y| x.1.total_cmp(&y.1))
                            .map(|(k, _)| k)
                    };
                    let tahmin = en_filtre(ad, None, &mut f).unwrap();
                    let tm = o.tam_uyum[i].as_slice();
                    let dogru_k = if o.altin[i].is_some() {
                        en_filtre(ad, Some(tm), &mut f)
                    } else {
                        None
                    };
                    match dogru_k {
                        Some(d) if !tm[tahmin] => {
                            oz(&cu, i, &ad[d], onceki, &mut f);
                            oz(&cu, i, &ad[tahmin], onceki, &mut g);
                            e.guncelle(f.iter().copied(), 1.0);
                            e.guncelle(g.iter().copied(), -1.0);
                            if alan_ac {
                                for k in &f {
                                    *alanlar[o.alan].entry(*k).or_default() += 1.0;
                                }
                                for k in &g {
                                    *alanlar[o.alan].entry(*k).or_default() -= 1.0;
                                }
                            }
                            onceki = Some(&ad[d]);
                        }
                        Some(_) => onceki = Some(&ad[tahmin]),
                        None => onceki = Some(&ad[tahmin]),
                    }
                }
            }
        }
        let m = e.model();
        let r = olc(&m, &gelistirme);
        let (aktif_kok, aktif_tam) = if viterbi_kip {
            (r.viterbi_kok, r.viterbi_tam)
        } else {
            (r.acgozlu_kok, r.acgozlu_tam)
        };
        let olcut = if ud_mod {
            eprintln!(
                "tur {tur}: geliştirme ilk %{:.2} · açgözlü %{:.2} · viterbi %{:.2} · tavan %{:.2} · {} özellik",
                r.ilk_kok,
                r.acgozlu_kok,
                r.viterbi_kok,
                r.tavan,
                m.agirlik.len()
            );
            aktif_kok
        } else {
            eprintln!(
                "tur {tur}: geliştirme kök vit %{:.2} / açg %{:.2} (ilk %{:.2}) · tam vit %{:.2} / açg %{:.2} (ilk %{:.2}) · tavan %{:.2} · {} özellik",
                r.viterbi_kok,
                r.acgozlu_kok,
                r.ilk_kok,
                r.viterbi_tam,
                r.acgozlu_tam,
                r.ilk_tam,
                r.tavan,
                m.agirlik.len()
            );
            aktif_kok + aktif_tam
        };
        if en_iyi.as_ref().is_none_or(|(b, _)| olcut > *b) {
            en_iyi = Some((olcut, m));
        }
    }
    let (_, mut m) = en_iyi.unwrap();
    if !ud_mod && std::env::var("ESIK").is_err() {
        for deneme_esik in [0.5f32, 0.7, 0.85, 1.0] {
            let mut dm = Model {
                agirlik: m.agirlik.clone(),
            };
            dm.agirlik.retain(|_, w| w.abs() >= deneme_esik);
            let dr = olc(&dm, &gelistirme);
            eprintln!(
                "  aday eşik {deneme_esik:.2}: {} özellik ({} KB) · geliştirme kök vit %{:.2} (açg %{:.2}) · tam vit %{:.2} (açg %{:.2})",
                dm.agirlik.len(),
                dm.agirlik.len() * 12 / 1024,
                dr.viterbi_kok,
                dr.acgozlu_kok,
                dr.viterbi_tam,
                dr.acgozlu_tam
            );
        }
    }
    // Budama: küçük ağırlıklar modeli büyütür, doğruluğa katkısı yok denecek kadar az.
    let esik: f32 = std::env::var("ESIK")
        .ok()
        .map_or(0.8, |s| s.parse().unwrap());
    m.agirlik.retain(|_, w| w.abs() >= esik);
    let gr = olc(&m, &gelistirme);
    if ud_mod {
        eprintln!(
            "eşik {esik}: {} özellik, geliştirme açg %{:.2} · vit %{:.2}",
            m.agirlik.len(),
            gr.acgozlu_kok,
            gr.viterbi_kok
        );
    } else {
        eprintln!(
            "eşik {esik}: {} özellik, geliştirme kök vit %{:.2} (açg %{:.2}) · tam vit %{:.2} (açg %{:.2})",
            m.agirlik.len(),
            gr.viterbi_kok,
            gr.acgozlu_kok,
            gr.viterbi_tam,
            gr.acgozlu_tam
        );
    }
    let dev_sadece = std::env::var("DEV_SADECE").ok().as_deref() == Some("1");
    if !test.is_empty() && !dev_sadece {
        let tr = olc(&m, &test);
        println!(
            "test: kök ilk %{:.2} · açgözlü %{:.2} · viterbi %{:.2} · tam ilk %{:.2} · açgözlü %{:.2} · viterbi %{:.2} · tavan %{:.2}",
            tr.ilk_kok,
            tr.acgozlu_kok,
            tr.viterbi_kok,
            tr.ilk_tam,
            tr.acgozlu_tam,
            tr.viterbi_tam,
            tr.tavan
        );
    }
    // Alan dışı: UD ağaç bankaları (UD=yol,yol…).
    if let Ok(ud) = std::env::var("UD") {
        let (mut top, mut n) = (0.0, 0usize);
        for yol in ud.split(',') {
            let o = oku_ud(yol, &c);
            let r: Vec<&Ornek> = o.iter().collect();
            let say: usize = o.iter().map(|x| x.altin.iter().flatten().count()).sum();
            let sonuc = olc(&m, &r);
            let model_kok = if viterbi_kip {
                sonuc.viterbi_kok
            } else {
                sonuc.acgozlu_kok
            };
            if std::env::var("HATA").is_ok() {
                let mut h = String::new();
                for x in &o {
                    let ham: Vec<&str> = x.kelimeler.iter().map(String::as_str).collect();
                    let mut cu = Cumle::new(&ham);
                    let sec = if ud_mod {
                        cu.turleri_kur(&x.adaylar);
                        m.sec_acgozlu_ile(&cu, &x.adaylar, ozellik_fn())
                    } else {
                        if sema.baglam_gerekli() {
                            cu.baglam_kur(&x.adaylar);
                        }
                        m.sec(&cu, &x.adaylar)
                    };
                    for (i, g) in x.altin.iter().enumerate() {
                        let (Some(g), Some(s)) = (g, sec[i]) else {
                            continue;
                        };
                        if !x.kok_uyum[i][s] && x.kok_uyum[i].iter().any(|&uygun| uygun) {
                            let ad: Vec<String> = x.adaylar[i]
                                .iter()
                                .map(|a| {
                                    format!(
                                        "{}:{}",
                                        a.bolutleme(),
                                        kokek_core::disambig::tur_adi(a.pos)
                                    )
                                })
                                .collect();
                            h.push_str(&format!(
                                "{}\t{}\t{}\t{}\n",
                                x.kelimeler[i],
                                g.kok,
                                x.adaylar[i][s].root,
                                ad.join(" ")
                            ));
                        }
                    }
                }
                std::fs::write(format!("{yol}.hata"), h).unwrap();
            }
            println!(
                "{yol}: ilk %{:.2} · açgözlü %{:.2} · viterbi %{:.2} · tavan %{:.2} ({say} token)",
                sonuc.ilk_kok, sonuc.acgozlu_kok, sonuc.viterbi_kok, sonuc.tavan
            );
            top += model_kok * say as f64;
            n += say;
        }
        println!("UD toplam: model %{:.2}", top / n as f64);
    }
    let cikti = std::env::var("CIKTI").unwrap_or_else(|_| "data/secim.bin".into());
    std::fs::write(&cikti, m.bayt()).unwrap();
    eprintln!(
        "{cikti}: {} özellik ({} bayt)",
        m.agirlik.len(),
        m.bayt().len()
    );
}
