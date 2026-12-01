//! Makale Deney 1 ek analizleri (salt-okuma; `data/*.bin` dosyalarına DOKUNMAZ):
//! 1. Gömülü model hiperparametreleri, ham/budanmış özellik sayıları ve bayt boyutları
//! 2. TrMor2018 `<DOC>` geliştirme/test üzerinde 5 aşamalı özellik grubu ablasyonu `(a)-(e)`
//! 3. TrMor2018 80/10/10 cümle-düzeyi ve `<DOC>`-düzeyi 5 tohum (`42..=46`) + deterministik
//!    (`i%10==9` vs `belge%10==9`) sızıntı (leakage) deneyi
//! 4. TrMor2018 `<DOC>` test kümesinde karşılıklı dışlayıcı kök hatası taksonomisi
//!
//! Çalıştırma: `cargo run --release --example makale_analiz`

use kokek_core::automaton::turetme_eki;
use kokek_core::disambig::{
    ANALYSIS_SCHEMA_HASH, Cumle, Egitici, Model, ModelKind, OzellikFn, QuantizedModel, ozellikler,
    ozellikler_ablasyon,
};
use kokek_core::lexicon::HizliMap;
use kokek_core::tr::{Analiz, Cozumleyici, CozumleyiciTrExt, Tur, ZamirTur};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::time::Instant;

const TRMOR_YOL: &str = "veri/trmor/trmor2018.train";
const CIKTI_YOL: &str = "makale/deneyler/sonuclar/deney1_ablasyon_hata_801010.json";
const TURLAR: usize = 8;
const ESIK: f32 = 0.8;

#[derive(Clone)]
struct Altin {
    ham: String,
    kok: String,
    tur: Option<Tur>,
    ekler: Vec<&'static str>,
}

#[derive(Clone)]
struct Ornek {
    belge: usize,
    kelimeler: Vec<String>,
    altin: Vec<Option<Altin>>,
    adaylar: Vec<Vec<Analiz>>,
    kok_uyum: Vec<Vec<bool>>,
    tam_uyum: Vec<Vec<bool>>,
}

struct Olcum {
    cumle: usize,
    token: usize,
    tavan_kok: f64,
    kok: f64,
    tam_uyumlu: f64,
    tam_siki: f64,
}

fn oz_lvl1(c: &Cumle, i: usize, a: &Analiz, p: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_ablasyon(1, c, i, a, p, f);
}
fn oz_lvl2(c: &Cumle, i: usize, a: &Analiz, p: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_ablasyon(2, c, i, a, p, f);
}
fn oz_lvl3(c: &Cumle, i: usize, a: &Analiz, p: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_ablasyon(3, c, i, a, p, f);
}
fn oz_lvl4(c: &Cumle, i: usize, a: &Analiz, p: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_ablasyon(4, c, i, a, p, f);
}
fn oz_lvl5(c: &Cumle, i: usize, a: &Analiz, p: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_ablasyon(5, c, i, a, p, f);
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
    Altin {
        ham: tam.to_string(),
        kok,
        tur,
        ekler,
    }
}

fn uyum_puani(a: &Analiz, g: &Altin) -> i32 {
    if g.tur.is_none() && g.ekler.is_empty() {
        return 0;
    }
    let ae: Vec<&str> = a.morphemes.iter().map(|e| e.id.as_str()).collect();
    let mut p = if ae == g.ekler {
        100
    } else if g.ekler.first() == Some(&"P3sg") && ae.as_slice() == &g.ekler[1..] {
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

fn ornek_kur(
    belge: usize,
    kelimeler: Vec<String>,
    altin: Vec<Option<Altin>>,
    c: &Cozumleyici,
) -> Ornek {
    let adaylar: Vec<Vec<Analiz>> = kelimeler
        .iter()
        .zip(&altin)
        .map(|(w, g)| match g {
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
    }
}

fn trmor_oku(yol: &str, c: &Cozumleyici) -> (Vec<Ornek>, usize) {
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
                    c,
                ));
            }
        } else if !s.starts_with('<') {
            let p: Vec<&str> = s.split('\t').collect();
            k.push(p[0].to_string());
            a.push((harf_mi(p[0]) && p.len() > 1).then(|| altin_coz(p[1])));
        }
    }
    (v, belge_say)
}

fn viterbi_agirlikla(
    cu: &Cumle,
    adaylar: &[Vec<Analiz>],
    oz: OzellikFn,
    w: &HizliMap<u64, f32>,
    maske: Option<&[Vec<bool>]>,
    f: &mut Vec<u64>,
) -> Vec<Option<usize>> {
    let n = adaylar.len();
    let mut secim = vec![None; n];
    let mut zincir_bas: Option<usize> = None;
    let mut izler: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut onceki_skorlar: Vec<f32> = Vec::new();
    let mut simdi_skorlar: Vec<f32> = Vec::new();

    let anlik_skor =
        |f: &[u64]| -> f32 { f.iter().map(|k| w.get(k).copied().unwrap_or(0.0)).sum() };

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

fn olc_ile(m: &Model, ornekler: &[&Ornek], oz: OzellikFn, viterbi: bool) -> Olcum {
    let (mut token, mut tavan, mut kok, mut tam_uyumlu, mut tam_siki) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    for o in ornekler {
        let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
        let c = Cumle::new(&ham);
        c.baglam_kur(&o.adaylar);
        let secim = if viterbi {
            m.sec_viterbi_ile(&c, &o.adaylar, oz)
        } else {
            m.sec_acgozlu_ile(&c, &o.adaylar, oz)
        };
        for (i, g) in o.altin.iter().enumerate() {
            let Some(g) = g else {
                continue;
            };
            token += 1;
            let km = &o.kok_uyum[i];
            let tm = &o.tam_uyum[i];
            tavan += usize::from(km.iter().any(|&x| x));
            if let Some(s) = secim[i] {
                kok += usize::from(km[s]);
                tam_uyumlu += usize::from(tm[s]);
                tam_siki += usize::from(siki_tam_uyum(&o.adaylar[i][s], g));
            }
        }
    }
    let y = |x: usize| 100.0 * x as f64 / token.max(1) as f64;
    Olcum {
        cumle: ornekler.len(),
        token,
        tavan_kok: y(tavan),
        kok: y(kok),
        tam_uyumlu: y(tam_uyumlu),
        tam_siki: y(tam_siki),
    }
}

#[allow(dead_code)]
struct EgitimSonucu {
    model: Model,
    ham_ozellik: usize,
    budanmis_ozellik: usize,
    gel: Olcum,
    test: Olcum,
}

/// `olc_ile` ile aynı ölçüt, token düzeyinde: (kök, uyumlu tam, sıkı tam) doğru/yanlış.
fn olc_vektor(m: &Model, ornekler: &[&Ornek], oz: OzellikFn, viterbi: bool) -> [Vec<u8>; 3] {
    let mut v: [Vec<u8>; 3] = Default::default();
    for o in ornekler {
        let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
        let c = Cumle::new(&ham);
        c.baglam_kur(&o.adaylar);
        let secim = if viterbi {
            m.sec_viterbi_ile(&c, &o.adaylar, oz)
        } else {
            m.sec_acgozlu_ile(&c, &o.adaylar, oz)
        };
        for (i, g) in o.altin.iter().enumerate() {
            let Some(g) = g else { continue };
            let (k, t, s) = secim[i].map_or((false, false, false), |s| {
                (
                    o.kok_uyum[i][s],
                    o.tam_uyum[i][s],
                    siki_tam_uyum(&o.adaylar[i][s], g),
                )
            });
            v[0].push(u8::from(k));
            v[1].push(u8::from(t));
            v[2].push(u8::from(s));
        }
    }
    v
}

fn olc_quantized(m: &QuantizedModel, ornekler: &[&Ornek]) -> Olcum {
    let (mut token, mut tavan, mut kok, mut tam_uyumlu, mut tam_siki) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    for o in ornekler {
        let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
        let c = Cumle::new(&ham);
        let secim = m.sec_viterbi(&c, &o.adaylar);
        for (i, g) in o.altin.iter().enumerate() {
            let Some(g) = g else {
                continue;
            };
            token += 1;
            let km = &o.kok_uyum[i];
            let tm = &o.tam_uyum[i];
            tavan += usize::from(km.iter().any(|&x| x));
            if let Some(s) = secim[i] {
                kok += usize::from(km[s]);
                tam_uyumlu += usize::from(tm[s]);
                tam_siki += usize::from(siki_tam_uyum(&o.adaylar[i][s], g));
            }
        }
    }
    let y = |x: usize| 100.0 * x as f64 / token.max(1) as f64;
    Olcum {
        cumle: ornekler.len(),
        token,
        tavan_kok: y(tavan),
        kok: y(kok),
        tam_uyumlu: y(tam_uyumlu),
        tam_siki: y(tam_siki),
    }
}

fn olc_vektor_quantized(m: &QuantizedModel, ornekler: &[&Ornek]) -> [Vec<u8>; 3] {
    let mut v: [Vec<u8>; 3] = Default::default();
    for o in ornekler {
        let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
        let c = Cumle::new(&ham);
        let secim = m.sec_viterbi(&c, &o.adaylar);
        for (i, g) in o.altin.iter().enumerate() {
            let Some(g) = g else { continue };
            let (k, t, s) = secim[i].map_or((false, false, false), |s| {
                (
                    o.kok_uyum[i][s],
                    o.tam_uyum[i][s],
                    siki_tam_uyum(&o.adaylar[i][s], g),
                )
            });
            v[0].push(u8::from(k));
            v[1].push(u8::from(t));
            v[2].push(u8::from(s));
        }
    }
    v
}

fn ablasyon_vektor_kaydet(
    yol: &str,
    tum: &[Ornek],
    e: &[usize],
    g: &[usize],
    t: &[usize],
    gomulu: &QuantizedModel,
) {
    let tanim: [(&str, OzellikFn, bool); 6] = [
        ("a_unigram_acgozlu", oz_lvl1, false),
        ("b_komsu_ikili_acgozlu", oz_lvl2, false),
        ("c_viterbi_gecis", oz_lvl3, true),
        ("d_yuklem_sag_ipucu", oz_lvl4, true),
        ("e_zamir_iyelik_tam", oz_lvl5, true),
        ("f_v3pruned", ozellikler, true),
    ];
    let test_ref: Vec<&Ornek> = t.iter().map(|&i| &tum[i]).collect();
    let mut sonuclar: Vec<(String, usize, [Vec<u8>; 3])> = std::thread::scope(|s| {
        let h: Vec<_> = tanim
            .iter()
            .map(|&(k, oz, vit)| {
                let test_ref = &test_ref;
                s.spawn(move || {
                    let r = egit_ve_olc(tum, e, g, t, oz, vit);
                    eprintln!(
                        "  [ablasyon vektör] {k}: {} özellik, test kök %{:.4}",
                        r.budanmis_ozellik, r.test.kok
                    );
                    (
                        k.to_string(),
                        r.budanmis_ozellik,
                        olc_vektor(&r.model, test_ref, oz, vit),
                    )
                })
            })
            .collect();
        h.into_iter().map(|x| x.join().unwrap()).collect()
    });
    sonuclar.push((
        "gomulu_secim_bin".into(),
        gomulu.header().entry_count as usize,
        olc_vektor_quantized(gomulu, &test_ref),
    ));
    let dizi = |v: &[u8]| v.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
    let belge: Vec<String> = test_ref
        .iter()
        .flat_map(|o| {
            o.altin
                .iter()
                .filter(|a| a.is_some())
                .map(|_| o.belge.to_string())
        })
        .collect();
    let mut j = format!(
        "{{\n  \"belge_id\": [{}],\n  \"modeller\": {{\n",
        belge.join(",")
    );
    for (n, (k, oz, v)) in sonuclar.iter().enumerate() {
        let virgul = if n + 1 < sonuclar.len() { "," } else { "" };
        let _ = writeln!(
            j,
            "    \"{k}\": {{\"ozellik\": {oz}, \"kok\": [{}], \"tam_uyumlu\": [{}], \"tam_siki\": [{}]}}{virgul}",
            dizi(&v[0]),
            dizi(&v[1]),
            dizi(&v[2])
        );
    }
    j.push_str("  }\n}\n");
    std::fs::write(yol, j).expect("ablasyon vektör yaz");
}

fn egit_ve_olc(
    tum: &[Ornek],
    egitim_idx: &[usize],
    gel_idx: &[usize],
    test_idx: &[usize],
    oz: OzellikFn,
    viterbi: bool,
) -> EgitimSonucu {
    let mut egitim: Vec<Ornek> = egitim_idx.iter().map(|&i| tum[i].clone()).collect();
    for o in &mut egitim {
        gumus_onar(o);
    }
    let mut egitim_ref: Vec<&Ornek> = egitim.iter().collect();
    let gel_ref: Vec<&Ornek> = gel_idx.iter().map(|&i| &tum[i]).collect();
    let test_ref: Vec<&Ornek> = test_idx.iter().map(|&i| &tum[i]).collect();

    let mut e = Egitici::default();
    let mut f = Vec::new();
    let mut g = Vec::new();
    let mut tohum: u64 = 7;
    let mut en_iyi: Option<(f64, Model)> = None;

    for _tur in 0..TURLAR {
        for i in (1..egitim_ref.len()).rev() {
            tohum = tohum
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            egitim_ref.swap(i, (tohum >> 33) as usize % (i + 1));
        }
        for o in &egitim_ref {
            let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
            let cu = Cumle::new(&ham);
            cu.baglam_kur(&o.adaylar);
            if viterbi {
                e.c += 1.0;
                let tahmin = viterbi_agirlikla(&cu, &o.adaylar, oz, &e.w, None, &mut f);
                let hata_var = o.adaylar.iter().enumerate().any(|(i, ad)| {
                    if ad.is_empty() || o.altin[i].is_none() {
                        return false;
                    }
                    let tm = o.tam_uyum[i].as_slice();
                    tm.iter().any(|&x| x) && tahmin[i].is_none_or(|t| !tm[t])
                });
                if hata_var {
                    let altin_yol =
                        viterbi_agirlikla(&cu, &o.adaylar, oz, &e.w, Some(&o.tam_uyum), &mut f);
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
                            .map(|k| e.w.get(k).copied().unwrap_or(0.0))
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
                            onceki = Some(&ad[d]);
                        }
                        Some(_) | None => onceki = Some(&ad[tahmin]),
                    }
                }
            }
        }
        let m = e.model();
        let r = olc_ile(&m, &gel_ref, oz, viterbi);
        let olcut = r.kok + r.tam_uyumlu;
        if en_iyi.as_ref().is_none_or(|(b, _)| olcut > *b) {
            en_iyi = Some((olcut, m));
        }
    }

    let (_, mut m) = en_iyi.unwrap();
    let ham_ozellik = m.agirlik.len();
    m.agirlik.retain(|_, w| w.abs() >= ESIK);
    let budanmis_ozellik = m.agirlik.len();
    let gel = olc_ile(&m, &gel_ref, oz, viterbi);
    let test = olc_ile(&m, &test_ref, oz, viterbi);
    EgitimSonucu {
        model: m,
        ham_ozellik,
        budanmis_ozellik,
        gel,
        test,
    }
}

fn lcg_karistir<T>(dilim: &mut [T], seed: u64) {
    let mut s = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    for i in (1..dilim.len()).rev() {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = ((s >> 32) as usize) % (i + 1);
        dilim.swap(i, j);
    }
}

fn bol_80_10_10_cumle(n: usize, seed: u64) -> (Vec<usize>, Vec<usize>, Vec<usize>) {
    let mut idx: Vec<usize> = (0..n).collect();
    lcg_karistir(&mut idx, seed);
    let n_egitim = n * 80 / 100;
    let n_gel = n * 10 / 100;
    let egitim = idx[..n_egitim].to_vec();
    let gel = idx[n_egitim..n_egitim + n_gel].to_vec();
    let test = idx[n_egitim + n_gel..].to_vec();
    (egitim, gel, test)
}

fn bol_80_10_10_belge(
    tum: &[Ornek],
    belge_say: usize,
    seed: u64,
) -> (Vec<usize>, Vec<usize>, Vec<usize>) {
    let mut belgeler: Vec<usize> = (0..belge_say).collect();
    lcg_karistir(&mut belgeler, seed);
    let n_egitim = belge_say * 80 / 100;
    let n_gel = belge_say * 10 / 100;
    let mut bolge = vec![2u8; belge_say];
    for &b in &belgeler[..n_egitim] {
        bolge[b] = 0;
    }
    for &b in &belgeler[n_egitim..n_egitim + n_gel] {
        bolge[b] = 1;
    }
    let (mut egitim, mut gel, mut test) = (Vec::new(), Vec::new(), Vec::new());
    for (i, o) in tum.iter().enumerate() {
        match bolge[o.belge] {
            0 => egitim.push(i),
            1 => gel.push(i),
            _ => test.push(i),
        }
    }
    (egitim, gel, test)
}

fn sizinti_metrikleri(
    tum: &[Ornek],
    egitim_idx: &[usize],
    test_idx: &[usize],
) -> (f64, f64, f64, f64) {
    let mut egitim_belge = HashSet::new();
    let mut egitim_kok = HashSet::new();
    let mut egitim_yuzey = HashSet::new();
    for &i in egitim_idx {
        let o = &tum[i];
        egitim_belge.insert(o.belge);
        for (w, g) in o.kelimeler.iter().zip(&o.altin) {
            if let Some(g) = g {
                egitim_kok.insert(g.kok.as_str());
                egitim_yuzey.insert(kokek_core::phonology::kucult(w));
            }
        }
    }
    let mut ayni_belge_cumle = 0usize;
    let mut ayni_belge_token = 0usize;
    let mut toplam_token = 0usize;
    let mut oov_kok_token = 0usize;
    let mut oov_yuzey_token = 0usize;
    for &i in test_idx {
        let o = &tum[i];
        let ortak_b = egitim_belge.contains(&o.belge);
        if ortak_b {
            ayni_belge_cumle += 1;
        }
        for (w, g) in o.kelimeler.iter().zip(&o.altin) {
            let Some(g) = g else {
                continue;
            };
            toplam_token += 1;
            if ortak_b {
                ayni_belge_token += 1;
            }
            if !egitim_kok.contains(g.kok.as_str()) {
                oov_kok_token += 1;
            }
            if !egitim_yuzey.contains(&kokek_core::phonology::kucult(w)) {
                oov_yuzey_token += 1;
            }
        }
    }
    let n_c = test_idx.len().max(1) as f64;
    let n_t = toplam_token.max(1) as f64;
    (
        100.0 * ayni_belge_cumle as f64 / n_c,
        100.0 * ayni_belge_token as f64 / n_t,
        100.0 * oov_kok_token as f64 / n_t,
        100.0 * oov_yuzey_token as f64 / n_t,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HataTuru {
    OovVeyaAdayYok,
    EsSesliTurKarisimi,
    TuretmeKokDerinligi,
    BuyukHarfOzelIsim,
}

#[derive(Clone)]
struct HataOrnegi {
    kelime: String,
    tahmin: String,
    altin: String,
    cumle_baglami: String,
}

struct TaksonomiSonucu {
    toplam_cumle: usize,
    toplam_token: usize,
    degerlendirilen_token: usize,
    dogru_kok_sayisi: usize,
    toplam_kok_hatasi: usize,
    oov_sayisi: usize,
    oov_analizsiz: usize,
    oov_konvansiyon_veya_turev: usize,
    es_sesli_pos: usize,
    turetme_derinlik: usize,
    ozel_isim_buyuk_harf: usize,
    ornekler_oov: Vec<HataOrnegi>,
    ornekler_es_sesli: Vec<HataOrnegi>,
    ornekler_turetme: Vec<HataOrnegi>,
    ornekler_ozel: Vec<HataOrnegi>,
}

fn analiz_kisa(a: &Analiz) -> String {
    let ek: Vec<&str> = a.morphemes.iter().map(|e| e.id.as_str()).collect();
    if ek.is_empty() {
        format!("{}+{:?}", a.root, a.pos)
    } else {
        format!("{}+{:?}+{}", a.root, a.pos, ek.join("+"))
    }
}

fn cumle_kesit(kelimeler: &[String], i: usize) -> String {
    let bas = i.saturating_sub(2);
    let bit = (i + 3).min(kelimeler.len());
    kelimeler[bas..bit]
        .iter()
        .enumerate()
        .map(|(off, w)| {
            if bas + off == i {
                format!("[{w}]")
            } else {
                w.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn hata_taksonomisi(tum: &[Ornek], test_idx: &[usize], c: &Cozumleyici) -> TaksonomiSonucu {
    let mut r = TaksonomiSonucu {
        toplam_cumle: test_idx.len(),
        toplam_token: 0,
        degerlendirilen_token: 0,
        dogru_kok_sayisi: 0,
        toplam_kok_hatasi: 0,
        oov_sayisi: 0,
        oov_analizsiz: 0,
        oov_konvansiyon_veya_turev: 0,
        es_sesli_pos: 0,
        turetme_derinlik: 0,
        ozel_isim_buyuk_harf: 0,
        ornekler_oov: Vec::new(),
        ornekler_es_sesli: Vec::new(),
        ornekler_turetme: Vec::new(),
        ornekler_ozel: Vec::new(),
    };

    let mut gorulen_oov = HashSet::new();
    let mut gorulen_es = HashSet::new();
    let mut gorulen_tur = HashSet::new();
    let mut gorulen_ozel = HashSet::new();

    for &idx in test_idx {
        let o = &tum[idx];
        r.toplam_token += o.kelimeler.len();
        let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
        let secimler = c.cumle(&ham);
        for (i, pred_slot) in secimler.iter().enumerate().take(o.kelimeler.len()) {
            let Some(g) = &o.altin[i] else {
                continue;
            };
            r.degerlendirilen_token += 1;
            let pred_opt = pred_slot.as_ref();
            if pred_opt.is_some_and(|p| dogru_kok(p, &g.kok)) {
                r.dogru_kok_sayisi += 1;
                continue;
            }
            r.toplam_kok_hatasi += 1;

            let ad = &o.adaylar[i];
            let km = &o.kok_uyum[i];
            let en_iyi_altin = ad
                .iter()
                .enumerate()
                .filter(|(k, _)| km[*k])
                .max_by_key(|(_, a)| uyum_puani(a, g))
                .map(|(_, a)| a);

            let (tur, pred_str) = match (pred_opt, en_iyi_altin) {
                (_, None) => {
                    if ad.is_empty() {
                        r.oov_analizsiz += 1;
                    } else {
                        r.oov_konvansiyon_veya_turev += 1;
                    }
                    let ps = pred_opt.map_or_else(|| "<NONE>".to_string(), analiz_kisa);
                    (HataTuru::OovVeyaAdayYok, ps)
                }
                (None, Some(_)) => {
                    r.oov_analizsiz += 1;
                    (HataTuru::OovVeyaAdayYok, "<NONE>".to_string())
                }
                (Some(pred), Some(ga)) => {
                    let pred_ozel = matches!(pred.pos, Tur::ProperNoun | Tur::Abbreviation);
                    let altin_ozel = matches!(ga.pos, Tur::ProperNoun | Tur::Abbreviation)
                        || matches!(g.tur, Some(Tur::ProperNoun | Tur::Abbreviation));
                    let tur = if pred_ozel != altin_ozel {
                        HataTuru::BuyukHarfOzelIsim
                    } else {
                        let d_pred = pred
                            .morphemes
                            .iter()
                            .filter(|e| turetme_eki(e.id.as_str()))
                            .count();
                        let d_altin = ga
                            .morphemes
                            .iter()
                            .filter(|e| turetme_eki(e.id.as_str()))
                            .count();
                        if d_pred != d_altin || (d_pred > 0 && pred.pos == ga.pos) {
                            HataTuru::TuretmeKokDerinligi
                        } else {
                            HataTuru::EsSesliTurKarisimi
                        }
                    };
                    (tur, analiz_kisa(pred))
                }
            };

            let ornek = HataOrnegi {
                kelime: o.kelimeler[i].clone(),
                tahmin: pred_str,
                altin: g.ham.clone(),
                cumle_baglami: cumle_kesit(&o.kelimeler, i),
            };
            let anahtar = format!(
                "{}=>{}",
                kokek_core::phonology::kucult(&o.kelimeler[i]),
                g.kok
            );
            match tur {
                HataTuru::OovVeyaAdayYok => {
                    r.oov_sayisi += 1;
                    if r.ornekler_oov.len() < 8 && gorulen_oov.insert(anahtar) {
                        r.ornekler_oov.push(ornek);
                    }
                }
                HataTuru::EsSesliTurKarisimi => {
                    r.es_sesli_pos += 1;
                    if r.ornekler_es_sesli.len() < 8 && gorulen_es.insert(anahtar) {
                        r.ornekler_es_sesli.push(ornek);
                    }
                }
                HataTuru::TuretmeKokDerinligi => {
                    r.turetme_derinlik += 1;
                    if r.ornekler_turetme.len() < 8 && gorulen_tur.insert(anahtar) {
                        r.ornekler_turetme.push(ornek);
                    }
                }
                HataTuru::BuyukHarfOzelIsim => {
                    r.ozel_isim_buyuk_harf += 1;
                    if r.ornekler_ozel.len() < 8 && gorulen_ozel.insert(anahtar) {
                        r.ornekler_ozel.push(ornek);
                    }
                }
            }
        }
    }
    assert_eq!(
        r.oov_sayisi + r.es_sesli_pos + r.turetme_derinlik + r.ozel_isim_buyuk_harf,
        r.toplam_kok_hatasi
    );
    r
}

fn ort_sd(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let ort = xs.iter().sum::<f64>() / n;
    let var = if xs.len() > 1 {
        xs.iter().map(|x| (x - ort).powi(2)).sum::<f64>() / (n - 1.0)
    } else {
        0.0
    };
    (ort, var.sqrt())
}

fn json_kac(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn ornekler_json(ornekler: &[HataOrnegi]) -> String {
    let mut s = String::from("[");
    for (i, o) in ornekler.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let _ = write!(
            s,
            "\n          {{\"kelime\": {}, \"tahmin\": {}, \"altin\": {}, \"baglam\": {}}}",
            json_kac(&o.kelime),
            json_kac(&o.tahmin),
            json_kac(&o.altin),
            json_kac(&o.cumle_baglami)
        );
    }
    s.push_str("\n        ]");
    s
}

struct SizintiCalisma {
    ad: String,
    tohum: Option<u64>,
    egitim_cumle: usize,
    gel_cumle: usize,
    egitim: EgitimSonucu,
    ayni_belge_cumle_yuzde: f64,
    ayni_belge_token_yuzde: f64,
    oov_kok_yuzde: f64,
    oov_yuzey_yuzde: f64,
}

fn main() {
    let t0 = Instant::now();
    let c = Cozumleyici::new();
    eprintln!("TrMor2018 yükleniyor: {TRMOR_YOL}...");
    let (ornekler, belge_say) = trmor_oku(TRMOR_YOL, &c);
    eprintln!(
        "Yüklendi: {} cümle, {} <DOC> belgesi ({:.2}s)",
        ornekler.len(),
        belge_say,
        t0.elapsed().as_secs_f64()
    );

    // 1. Gömülü modeller ve bayt boyutları (v0.3 KKM1 sıfır-kopya + .bin arşiv boyutları)
    let secim_bayt = std::fs::metadata("data/secim.bin").unwrap().len();
    let lemma_bayt = std::fs::metadata("data/lemma.bin").unwrap().len();
    let upos_bayt = std::fs::metadata("data/upos.bin").unwrap().len();
    let secim_kkm1_bayt = std::fs::metadata("crates/kokek-core/data/secim.kkm1")
        .unwrap()
        .len();
    let lemma_kkm1_bayt = std::fs::metadata("crates/kokek-ud-data/data/lemma.kkm1")
        .unwrap()
        .len();
    let upos_kkm1_bayt = std::fs::metadata("crates/kokek-ud-data/data/upos.kkm1")
        .unwrap()
        .len();
    let secim_model = QuantizedModel::from_bytes(
        include_bytes!("../../../kokek-core/data/secim.kkm1"),
        ModelKind::Analysis,
        ANALYSIS_SCHEMA_HASH,
    )
    .expect("secim.kkm1");
    let lemma_model = Model::baytlardan(include_bytes!("../../../../data/lemma.bin"));
    let upos_model = Model::baytlardan(include_bytes!("../../../../data/upos.bin"));

    // Deterministik <DOC> bölmesi (belge % 10 < 8 / == 8 / == 9)
    let mut doc_egitim = Vec::new();
    let mut doc_gel = Vec::new();
    let mut doc_test = Vec::new();
    let mut sent_egitim = Vec::new();
    let mut sent_gel = Vec::new();
    let mut sent_test = Vec::new();
    for (i, o) in ornekler.iter().enumerate() {
        match o.belge % 10 {
            0..=7 => doc_egitim.push(i),
            8 => doc_gel.push(i),
            _ => doc_test.push(i),
        }
        match i % 10 {
            0..=7 => sent_egitim.push(i),
            8 => sent_gel.push(i),
            _ => sent_test.push(i),
        }
    }

    // İsteğe bağlı: yalnız ablasyon (a)-(e) + gömülü model için `<DOC>` test token vektörlerini yaz ve çık
    // (`ABLASYON_VEKTOR=yol.json`); ana JSON çıktısına dokunulmaz.
    if let Ok(yol) = std::env::var("ABLASYON_VEKTOR") {
        ablasyon_vektor_kaydet(
            &yol,
            &ornekler,
            &doc_egitim,
            &doc_gel,
            &doc_test,
            &secim_model,
        );
        return;
    }

    // 4. Hata taksonomisi (yerleşik Cozumleyici üzerinde salt-okuma)
    let taksonomi = hata_taksonomisi(&ornekler, &doc_test, &c);
    let doc_kok_dogruluk =
        100.0 * taksonomi.dogru_kok_sayisi as f64 / taksonomi.degerlendirilen_token as f64;
    eprintln!(
        "Gömülü Cozumleyici <DOC> test: {} cümle, {} harf tokeni (toplam {} token), kök %{:.2}, {} kök hatası",
        taksonomi.toplam_cumle,
        taksonomi.degerlendirilen_token,
        taksonomi.toplam_token,
        doc_kok_dogruluk,
        taksonomi.toplam_kok_hatasi
    );

    // 2 + 3. Ablasyon (5 çalıştırma) + Sızıntı (5+5+2 çalıştırma) paralel yürütülür.
    let ablasyon_tanim: &[(&str, &str, OzellikFn, bool)] = &[
        (
            "a_unigram_acgozlu",
            "(a) Unigram morph+lexical (greedy)",
            oz_lvl1,
            false,
        ),
        (
            "b_komsu_ikili_acgozlu",
            "(b) +Neighbor surface bigrams (greedy)",
            oz_lvl2,
            false,
        ),
        (
            "c_viterbi_gecis",
            "(c) +First-order Viterbi transitions",
            oz_lvl3,
            true,
        ),
        (
            "d_yuklem_sag_ipucu",
            "(d) +Clause-final predicate & lookahead cues",
            oz_lvl4,
            true,
        ),
        (
            "e_zamir_iyelik_tam",
            "(e) +Pronoun & possessive agreement (V2Full)",
            oz_lvl5,
            true,
        ),
        (
            "f_v3pruned",
            "(f) V3Pruned (J7 feature schema, clean train)",
            ozellikler,
            true,
        ),
    ];

    type DeneyIsi = (
        usize,
        String,
        Option<u64>,
        Vec<usize>,
        Vec<usize>,
        Vec<usize>,
        OzellikFn,
        bool,
    );

    let tohumlar: [u64; 5] = [42, 43, 44, 45, 46];
    let is_parcalari = {
        let mut jobs: Vec<DeneyIsi> = Vec::new();
        for (idx, (kod, _, oz, vit)) in ablasyon_tanim.iter().enumerate() {
            jobs.push((
                idx,
                format!("abl:{kod}"),
                None,
                doc_egitim.clone(),
                doc_gel.clone(),
                doc_test.clone(),
                *oz,
                *vit,
            ));
        }
        for &seed in &tohumlar {
            let (e_idx, g_idx, t_idx) = bol_80_10_10_cumle(ornekler.len(), seed);
            jobs.push((
                100 + seed as usize,
                "random_sentence_80_10_10".to_string(),
                Some(seed),
                e_idx,
                g_idx,
                t_idx,
                ozellikler,
                true,
            ));
            let (e_idx, g_idx, t_idx) = bol_80_10_10_belge(&ornekler, belge_say, seed);
            jobs.push((
                200 + seed as usize,
                "doc_grouped_80_10_10".to_string(),
                Some(seed),
                e_idx,
                g_idx,
                t_idx,
                ozellikler,
                true,
            ));
        }
        jobs.push((
            300,
            "deterministic_sentence_mod10".to_string(),
            None,
            sent_egitim.clone(),
            sent_gel.clone(),
            sent_test.clone(),
            ozellikler,
            true,
        ));
        jobs.push((
            301,
            "deterministic_doc_mod10".to_string(),
            None,
            doc_egitim.clone(),
            doc_gel.clone(),
            doc_test.clone(),
            ozellikler,
            true,
        ));
        jobs
    };

    let eszamanli = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 6));
    eprintln!(
        "Toplam {} eğitim/değerlendirme işi {eszamanli} iş parçacığında koşuluyor...",
        is_parcalari.len()
    );

    let mut ablasyon_sonuclari: Vec<(usize, EgitimSonucu)> = Vec::new();
    let mut sizinti_sonuclari: Vec<(usize, SizintiCalisma)> = Vec::new();

    for grup in is_parcalari.chunks(eszamanli) {
        let sonuclar = std::thread::scope(|s| {
            let handles: Vec<_> = grup
                .iter()
                .map(|(tag, ad, tohum, e_idx, g_idx, t_idx, oz, vit)| {
                    let ornekler_ref = &ornekler;
                    s.spawn(move || {
                        let jt = Instant::now();
                        let res = egit_ve_olc(ornekler_ref, e_idx, g_idx, t_idx, *oz, *vit);
                        let (ab_c, ab_t, oov_k, oov_y) = if *tag >= 100 {
                            sizinti_metrikleri(ornekler_ref, e_idx, t_idx)
                        } else {
                            (0.0, 0.0, 0.0, 0.0)
                        };
                        eprintln!(
                            "  [bitti] {ad} (seed={tohum:?}): test kök %{:.2} · uyumlu tam %{:.2} · sıkı tam %{:.2} · {}/{} özellik ({:.1}s)",
                            res.test.kok,
                            res.test.tam_uyumlu,
                            res.test.tam_siki,
                            res.budanmis_ozellik,
                            res.ham_ozellik,
                            jt.elapsed().as_secs_f64()
                        );
                        (*tag, ad.clone(), *tohum, e_idx.len(), g_idx.len(), res, ab_c, ab_t, oov_k, oov_y)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .collect::<Vec<_>>()
        });
        for (tag, ad, tohum, ec, gc, res, ab_c, ab_t, oov_k, oov_y) in sonuclar {
            if tag < 100 {
                ablasyon_sonuclari.push((tag, res));
            } else {
                sizinti_sonuclari.push((
                    tag,
                    SizintiCalisma {
                        ad,
                        tohum,
                        egitim_cumle: ec,
                        gel_cumle: gc,
                        egitim: res,
                        ayni_belge_cumle_yuzde: ab_c,
                        ayni_belge_token_yuzde: ab_t,
                        oov_kok_yuzde: oov_k,
                        oov_yuzey_yuzde: oov_y,
                    },
                ));
            }
        }
    }

    ablasyon_sonuclari.sort_by_key(|x| x.0);
    sizinti_sonuclari.sort_by_key(|x| x.0);

    // Ayrıca gömülü data/secim.kkm1 (V3Pruned + J1 noise-mix) için <DOC> dev & test ölçümü
    let doc_gel_ref: Vec<&Ornek> = doc_gel.iter().map(|&i| &ornekler[i]).collect();
    let doc_test_ref: Vec<&Ornek> = doc_test.iter().map(|&i| &ornekler[i]).collect();
    let gomulu_gel = olc_quantized(&secim_model, &doc_gel_ref);
    let gomulu_test = olc_quantized(&secim_model, &doc_test_ref);

    let full_abl = &ablasyon_sonuclari[5].1;

    // JSON oluşturma
    let mut json = String::new();
    json.push_str("{\n");
    let _ = writeln!(
        json,
        "  \"meta\": {{\n    \"veri_seti\": {},\n    \"toplam_cumle\": {},\n    \"toplam_belge\": {},\n    \"toplam_sure_sn\": {:.2}\n  }},",
        json_kac(TRMOR_YOL),
        ornekler.len(),
        belge_say,
        t0.elapsed().as_secs_f64()
    );

    // Bölüm 1: Hiperparametreler ve model boyutu
    let _ = writeln!(
        json,
        "  \"model_hiperparametreleri_ve_boyutu\": {{\n    \"secim\": {{\n      \"algoritma\": \"Averaged structured perceptron with first-order Viterbi decoding (V3Pruned + J1 80/10/10 noise-mix, KKM1 int16)\",\n      \"egitim_turu_epochs\": {TURLAR},\n      \"karistirma_tohumu\": 7,\n      \"budama_esigi_ESIK\": {ESIK:.1},\n      \"gumus_uyum_onarimi\": \"train_only\",\n      \"ham_ozellik_sayisi_full_doc\": {},\n      \"budanmis_ozellik_sayisi_full_doc\": {},\n      \"gomulu_secim_bin_ozellik_sayisi\": {},\n      \"gomulu_secim_bin_bayt\": {secim_bayt},\n      \"gomulu_secim_kkm1_bayt\": {secim_kkm1_bayt},\n      \"gomulu_doc_gelistirme_kok_yuzde\": {:.4},\n      \"gomulu_doc_gelistirme_uyumlu_tam_yuzde\": {:.4},\n      \"gomulu_doc_test_kok_yuzde\": {:.4},\n      \"gomulu_doc_test_uyumlu_tam_yuzde\": {:.4},\n      \"gomulu_doc_test_siki_tam_yuzde\": {:.4}\n    }},\n    \"lemma\": {{\n      \"algoritma\": \"Averaged perceptron with domain adaptation (ALAN=1, greedy, KKM1 int16)\",\n      \"gomulu_lemma_bin_ozellik_sayisi\": {},\n      \"gomulu_lemma_bin_bayt\": {lemma_bayt},\n      \"gomulu_lemma_kkm1_bayt\": {lemma_kkm1_bayt}\n    }},\n    \"upos\": {{\n      \"algoritma\": \"Averaged perceptron with domain adaptation (ALAN=1, second-order beam-8 Viterbi, KKM1 int16)\",\n      \"gomulu_upos_bin_ozellik_sayisi\": {},\n      \"gomulu_upos_bin_bayt\": {upos_bayt},\n      \"gomulu_upos_kkm1_bayt\": {upos_kkm1_bayt}\n    }}\n  }},",
        full_abl.ham_ozellik,
        full_abl.budanmis_ozellik,
        secim_model.header().entry_count as usize,
        gomulu_gel.kok,
        gomulu_gel.tam_uyumlu,
        gomulu_test.kok,
        gomulu_test.tam_uyumlu,
        gomulu_test.tam_siki,
        lemma_model.agirlik.len(),
        upos_model.agirlik.len()
    );

    // Bölüm 2: Ablasyon
    json.push_str("  \"ozellik_grubu_ablasyonu_trmor_doc\": [\n");
    for (idx, (_, res)) in ablasyon_sonuclari.iter().enumerate() {
        let (kod, aciklama, _, vit) = ablasyon_tanim[idx];
        let virgul = if idx + 1 < ablasyon_sonuclari.len() {
            ","
        } else {
            ""
        };
        let _ = writeln!(
            json,
            "    {{\n      \"id\": {},\n      \"aciklama\": {},\n      \"cozucu\": {},\n      \"ham_ozellik\": {},\n      \"budanmis_ozellik\": {},\n      \"gelistirme\": {{\n        \"cumle\": {},\n        \"harf_tokeni\": {},\n        \"kok_yuzde\": {:.4},\n        \"uyumlu_tam_yuzde\": {:.4},\n        \"siki_tam_yuzde\": {:.4},\n        \"tavan_kok_yuzde\": {:.4}\n      }},\n      \"test\": {{\n        \"cumle\": {},\n        \"harf_tokeni\": {},\n        \"kok_yuzde\": {:.4},\n        \"uyumlu_tam_yuzde\": {:.4},\n        \"siki_tam_yuzde\": {:.4},\n        \"tavan_kok_yuzde\": {:.4}\n      }}\n    }}{virgul}",
            json_kac(kod),
            json_kac(aciklama),
            json_kac(if vit { "viterbi" } else { "greedy" }),
            res.ham_ozellik,
            res.budanmis_ozellik,
            res.gel.cumle,
            res.gel.token,
            res.gel.kok,
            res.gel.tam_uyumlu,
            res.gel.tam_siki,
            res.gel.tavan_kok,
            res.test.cumle,
            res.test.token,
            res.test.kok,
            res.test.tam_uyumlu,
            res.test.tam_siki,
            res.test.tavan_kok
        );
    }
    json.push_str("  ],\n");

    // Bölüm 3: Sızıntı deneyi
    let yaz_ozet = |isim: &str, liste: &[&SizintiCalisma]| -> String {
        let kok_v: Vec<f64> = liste.iter().map(|x| x.egitim.test.kok).collect();
        let tam_u_v: Vec<f64> = liste.iter().map(|x| x.egitim.test.tam_uyumlu).collect();
        let tam_s_v: Vec<f64> = liste.iter().map(|x| x.egitim.test.tam_siki).collect();
        let doc_ov_c: Vec<f64> = liste.iter().map(|x| x.ayni_belge_cumle_yuzde).collect();
        let doc_ov_t: Vec<f64> = liste.iter().map(|x| x.ayni_belge_token_yuzde).collect();
        let oov_k_v: Vec<f64> = liste.iter().map(|x| x.oov_kok_yuzde).collect();
        let oov_y_v: Vec<f64> = liste.iter().map(|x| x.oov_yuzey_yuzde).collect();
        let (mk, sk) = ort_sd(&kok_v);
        let (mu, su) = ort_sd(&tam_u_v);
        let (ms, ss) = ort_sd(&tam_s_v);
        let (mc, sc) = ort_sd(&doc_ov_c);
        let (mt, st) = ort_sd(&doc_ov_t);
        let (mo, so) = ort_sd(&oov_k_v);
        let (my, sy) = ort_sd(&oov_y_v);
        format!(
            "      \"{}\": {{\n        \"n_seeds\": {},\n        \"kok_ort\": {:.4}, \"kok_sd\": {:.4},\n        \"uyumlu_tam_ort\": {:.4}, \"uyumlu_tam_sd\": {:.4},\n        \"siki_tam_ort\": {:.4}, \"siki_tam_sd\": {:.4},\n        \"ayni_doc_cumle_ort_yuzde\": {:.4}, \"ayni_doc_cumle_sd_yuzde\": {:.4},\n        \"ayni_doc_token_ort_yuzde\": {:.4}, \"ayni_doc_token_sd_yuzde\": {:.4},\n        \"oov_kok_ort_yuzde\": {:.4}, \"oov_kok_sd_yuzde\": {:.4},\n        \"oov_yuzey_ort_yuzde\": {:.4}, \"oov_yuzey_sd_yuzde\": {:.4}\n      }}",
            isim,
            liste.len(),
            mk,
            sk,
            mu,
            su,
            ms,
            ss,
            mc,
            sc,
            mt,
            st,
            mo,
            so,
            my,
            sy
        )
    };
    let rand_cumle: Vec<&SizintiCalisma> = sizinti_sonuclari
        .iter()
        .filter(|(t, _)| (100..200).contains(t))
        .map(|x| &x.1)
        .collect();
    let rand_belge: Vec<&SizintiCalisma> = sizinti_sonuclari
        .iter()
        .filter(|(t, _)| (200..300).contains(t))
        .map(|x| &x.1)
        .collect();

    json.push_str("  \"trmor_sizinti_deneyi\": {\n    \"ozet\": {\n");
    json.push_str(&yaz_ozet("random_sentence_80_10_10", &rand_cumle));
    json.push_str(",\n");
    json.push_str(&yaz_ozet("doc_grouped_80_10_10", &rand_belge));
    json.push_str("\n    },\n    \"kosumlar\": [\n");
    for (idx, (_, s)) in sizinti_sonuclari.iter().enumerate() {
        let virgul = if idx + 1 < sizinti_sonuclari.len() {
            ","
        } else {
            ""
        };
        let seed_str = s
            .tohum
            .map_or_else(|| "null".to_string(), |x| x.to_string());
        let _ = writeln!(
            json,
            "      {{\n        \"bolme_tipi\": {},\n        \"tohum\": {seed_str},\n        \"egitim_cumle\": {},\n        \"gelistirme_cumle\": {},\n        \"test_cumle\": {},\n        \"test_harf_tokeni\": {},\n        \"test_kok_yuzde\": {:.4},\n        \"test_uyumlu_tam_yuzde\": {:.4},\n        \"test_siki_tam_yuzde\": {:.4},\n        \"ayni_doc_cumle_yuzde\": {:.4},\n        \"ayni_doc_token_yuzde\": {:.4},\n        \"oov_kok_yuzde\": {:.4},\n        \"oov_yuzey_yuzde\": {:.4},\n        \"budanmis_ozellik\": {}\n      }}{virgul}",
            json_kac(&s.ad),
            s.egitim_cumle,
            s.gel_cumle,
            s.egitim.test.cumle,
            s.egitim.test.token,
            s.egitim.test.kok,
            s.egitim.test.tam_uyumlu,
            s.egitim.test.tam_siki,
            s.ayni_belge_cumle_yuzde,
            s.ayni_belge_token_yuzde,
            s.oov_kok_yuzde,
            s.oov_yuzey_yuzde,
            s.egitim.budanmis_ozellik
        );
    }
    json.push_str("    ]\n  },\n");

    // Bölüm 4: Hata taksonomisi
    let h_tot = taksonomi.toplam_kok_hatasi.max(1) as f64;
    let p_oov = 100.0 * taksonomi.oov_sayisi as f64 / h_tot;
    let p_es = 100.0 * taksonomi.es_sesli_pos as f64 / h_tot;
    let p_tur = 100.0 * taksonomi.turetme_derinlik as f64 / h_tot;
    let p_oz = 100.0 * taksonomi.ozel_isim_buyuk_harf as f64 / h_tot;
    let _ = writeln!(
        json,
        "  \"kok_hata_taksonomisi_trmor_doc_test\": {{\n    \"test_cumle_sayisi\": {},\n    \"test_toplam_token_sayisi\": {},\n    \"test_degerlendirilen_harf_tokeni\": {},\n    \"dogru_kok_sayisi\": {},\n    \"kok_dogrulugu_yuzde\": {:.4},\n    \"toplam_kok_hatasi\": {},\n    \"kategoriler\": {{\n      \"i_oov_veya_aday_yok_uzlasim_farki\": {{\n        \"sayi\": {},\n        \"hata_payi_yuzde\": {:.4},\n        \"tum_token_orani_yuzde\": {:.4},\n        \"alt_dagilim\": {{\n          \"analiz_uretilmedi_oov\": {},\n          \"aday_kumesinde_altin_kok_yok_uzlasim_veya_sozluk_disi\": {}\n        }},\n        \"ornekler\": {}\n      }},\n      \"ii_aday_mevcut_essesli_pos_karisikligi\": {{\n        \"sayi\": {},\n        \"hata_payi_yuzde\": {:.4},\n        \"tum_token_orani_yuzde\": {:.4},\n        \"ornekler\": {}\n      }},\n      \"iii_aday_mevcut_turetme_ve_kok_derinligi_belirsizligi\": {{\n        \"sayi\": {},\n        \"hata_payi_yuzde\": {:.4},\n        \"tum_token_orani_yuzde\": {:.4},\n        \"ornekler\": {}\n      }},\n      \"iv_buyuk_harf_ozel_isim_belirsizligi\": {{\n        \"sayi\": {},\n        \"hata_payi_yuzde\": {:.4},\n        \"tum_token_orani_yuzde\": {:.4},\n        \"ornekler\": {}\n      }}\n    }}\n  }}\n}}",
        taksonomi.toplam_cumle,
        taksonomi.toplam_token,
        taksonomi.degerlendirilen_token,
        taksonomi.dogru_kok_sayisi,
        doc_kok_dogruluk,
        taksonomi.toplam_kok_hatasi,
        taksonomi.oov_sayisi,
        p_oov,
        100.0 * taksonomi.oov_sayisi as f64 / taksonomi.degerlendirilen_token as f64,
        taksonomi.oov_analizsiz,
        taksonomi.oov_konvansiyon_veya_turev,
        ornekler_json(&taksonomi.ornekler_oov),
        taksonomi.es_sesli_pos,
        p_es,
        100.0 * taksonomi.es_sesli_pos as f64 / taksonomi.degerlendirilen_token as f64,
        ornekler_json(&taksonomi.ornekler_es_sesli),
        taksonomi.turetme_derinlik,
        p_tur,
        100.0 * taksonomi.turetme_derinlik as f64 / taksonomi.degerlendirilen_token as f64,
        ornekler_json(&taksonomi.ornekler_turetme),
        taksonomi.ozel_isim_buyuk_harf,
        p_oz,
        100.0 * taksonomi.ozel_isim_buyuk_harf as f64 / taksonomi.degerlendirilen_token as f64,
        ornekler_json(&taksonomi.ornekler_ozel),
    );

    if let Some(parent) = std::path::Path::new(CIKTI_YOL).parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(CIKTI_YOL, json).unwrap();
    eprintln!(
        "Tamamlandı -> {CIKTI_YOL} ({:.2}s)",
        t0.elapsed().as_secs_f64()
    );
}
