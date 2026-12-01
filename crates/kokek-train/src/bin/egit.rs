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
//!
//! `KARISTIRMA_TOHUM` ortam değişkeni tur içi karıştırma LCG başlangıç tohumunu belirler
//! (ayarlı değilse veya boşsa varsayılan `7`).

use kokek_core::UposTag;
use kokek_core::disambig::{
    ANALYSIS_SCHEMA_HASH, ANALYSIS_SCHEMA_HASH_V2, Cumle, Egitici, Model, ModelKind, OzellikFn,
    QuantizedModel, QuantizedUposModel, UPOS, UPOS_SCHEMA_HASH, V3AdayOzeti, ozellikler,
    ozellikler_ablasyon, ozellikler_j7_aday, ozellikler_lemma, v3_gecis_anahtarlar,
    v3_tekli_anahtarlar,
};
use kokek_core::lexicon::{CompiledLexicon, LexiconView};
use kokek_core::tr::{Analiz, AnalizTrExt, Cozumleyici, CozumleyiciTrExt, Tur, ZamirTur};
use kokek_train::ud_feats_sema::{FeatsMap, GozetimSemasi, daralt_altin_kume, parse_feats};
use std::collections::HashMap;

const VARSAYILAN_KARISTIRMA_TOHUMU: u64 = 7;

fn karistirma_tohumu_coz(deger: Option<&str>) -> u64 {
    match deger.map(str::trim) {
        None | Some("") => VARSAYILAN_KARISTIRMA_TOHUMU,
        Some(s) => s
            .parse::<u64>()
            .unwrap_or_else(|_| panic!("geçersiz KARISTIRMA_TOHUM değeri: '{s}' (u64 beklenir)")),
    }
}

fn karistirma_tohumu() -> u64 {
    karistirma_tohumu_coz(std::env::var("KARISTIRMA_TOHUM").ok().as_deref())
}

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
    /// UD kipinde POS-korumalı lemma havuzu (`lemma_candidates_preserving_pos`, Havuz 3).
    static UD_POS_KORU: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// UD kipinde simetrik UPOS + normalleştirilmiş FEATS gözetim şeması (`None` = yalnız lemma).
    static UD_FEATS_SEMA: std::cell::Cell<Option<GozetimSemasi>> = const { std::cell::Cell::new(None) };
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
    ud_upos: Option<UposTag>,
    ud_feats: FeatsMap,
    ud_mwt: bool,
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
    Altin {
        kok,
        tur,
        ekler,
        ud_upos: None,
        ud_feats: FeatsMap::new(),
        ud_mwt: false,
    }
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
    let ud_pos_koru = UD_POS_KORU.with(|x| x.get());
    let ud_feats_sema = UD_FEATS_SEMA.with(|x| x.get());
    let adaylar: Vec<Vec<Analiz>> = kelimeler
        .iter()
        .zip(&altin)
        .map(|(w, g)| match g {
            Some(_) if lemma_kip && ud_pos_koru => c.lemma_candidates_preserving_pos(w),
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
        let tm: Vec<bool> = if lemma_kip {
            match ud_feats_sema {
                Some(sema) => daralt_altin_kume(ad, &km, g.ud_upos, &g.ud_feats, g.ud_mwt, sema),
                None => km.clone(),
            }
        } else {
            let en = ad
                .iter()
                .zip(&km)
                .filter(|(_, uygun)| **uygun)
                .map(|(a, _)| uyum_puani(a, g))
                .max();
            match en {
                Some(ep) => ad
                    .iter()
                    .zip(&km)
                    .map(|(a, &uygun)| uygun && uyum_puani(a, g) == ep)
                    .collect(),
                None => vec![false; ad.len()],
            }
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
    let ud_feats_aktif = UD_FEATS_SEMA.with(|x| x.get()).is_some();
    let metin = std::fs::read_to_string(yol).expect("ud");
    let mut v = Vec::new();
    let mut mwt_harf = 0usize;
    let mut top_harf = 0usize;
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
                if harf_mi(&k[son]) {
                    top_harf += 1;
                    mwt_harf += 1;
                    a[son] = Some(Altin {
                        kok: norm(p[2]),
                        tur: None,
                        ekler: Vec::new(),
                        ud_upos: p.get(3).and_then(|u| UposTag::parse(u)),
                        ud_feats: if ud_feats_aktif {
                            p.get(5).map_or_else(FeatsMap::new, |f| parse_feats(f))
                        } else {
                            FeatsMap::new()
                        },
                        ud_mwt: true,
                    });
                }
                bekleyen = None;
                continue;
            }
            if no <= atla_son {
                continue;
            }
            k.push(p[1].to_string());
            let alt = harf_mi(p[1]).then(|| {
                top_harf += 1;
                Altin {
                    kok: norm(p[2]),
                    tur: None,
                    ekler: Vec::new(),
                    ud_upos: p.get(3).and_then(|u| UposTag::parse(u)),
                    ud_feats: if ud_feats_aktif {
                        p.get(5).map_or_else(FeatsMap::new, |f| parse_feats(f))
                    } else {
                        FeatsMap::new()
                    },
                    ud_mwt: false,
                }
            });
            a.push(alt);
        }
        if !k.is_empty() {
            v.push(ornek_kur(sira, k, a, 0, c));
        }
    }
    if ud_feats_aktif || UD_POS_KORU.with(|x| x.get()) {
        eprintln!(
            "  UD oku {yol}: {} cümle · {top_harf} harf tokenı · {mwt_harf} MWT (FEATS dışı, yalnız lemma)",
            v.len()
        );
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

/// Deterministik SplitMix64 PRNG (0 dış bağımlılık, `j2_olc.rs` ile birebir aynı).
struct Rng64(u64);

impl Rng64 {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    fn next_u64(&mut self) -> u64 {
        let mut z = self.0;
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }
}

fn tur_diyakritikli_mi(w: &str) -> bool {
    w.chars().any(|c| {
        matches!(
            c,
            'ç' | 'Ç'
                | 'ğ'
                | 'Ğ'
                | 'ı'
                | 'İ'
                | 'ö'
                | 'Ö'
                | 'ş'
                | 'Ş'
                | 'ü'
                | 'Ü'
                | 'â'
                | 'Â'
                | 'î'
                | 'Î'
                | 'û'
                | 'Û'
        )
    })
}

fn kelime_ascii_cevir(w: &str) -> String {
    let mut out = String::with_capacity(w.len());
    for c in w.chars() {
        out.push(match c {
            'ç' => 'c',
            'Ç' => 'C',
            'ğ' => 'g',
            'Ğ' => 'G',
            'ı' | 'î' => 'i',
            'İ' | 'Î' => 'I',
            'ö' => 'o',
            'Ö' => 'O',
            'ş' => 's',
            'Ş' => 'S',
            'ü' | 'û' => 'u',
            'Ü' | 'Û' => 'U',
            'â' => 'a',
            'Â' => 'A',
            other => other,
        });
    }
    out
}

/// Kelime düzeyi deterministik ASCII bozma (yalnız eğitim katmanlarında).
fn cumle_boz(kelimeler: &[String], rate: f64, rng: &mut Rng64) -> Vec<String> {
    if rate <= 0.0 {
        return kelimeler.to_vec();
    }
    kelimeler
        .iter()
        .map(|w| {
            if !tur_diyakritikli_mi(w) {
                return w.clone();
            }
            if rate >= 1.0 {
                return kelime_ascii_cevir(w);
            }
            if harf_mi(w) && rng.next_f64() < rate {
                kelime_ascii_cevir(w)
            } else {
                w.clone()
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GurultuModu {
    /// Her turda deterministik olarak yeni dilim/maske seçilir.
    Rotate,
    /// Eğitim öncesi tek sabit dilim/maske atanır.
    Fixed,
}

#[derive(Clone, Copy)]
struct GurultuKarisimi {
    temiz: f64,
    karma50: f64,
    ascii100: f64,
    delta: f32,
    tohum: u64,
    mod_sec: GurultuModu,
}

impl GurultuKarisimi {
    /// S8-J1 `<DOC>` dev (b % 10 == 8) ve çekirdek birim-test kapısı üzerinde seçilen sabit
    /// gürültü-artırımlı eğitim tarifi (`M2 + delta=2.0`):
    /// her turda aynı toplam cümle bütçesinde (`28.439`) deterministik dönen `%80` temiz /
    /// `%10` 50%-karma / `%10` 100%-ASCII dağılımı (`delta=2.0`, `tohum=20260801`, `rotate`).
    const VARSAYILAN: Self = Self {
        temiz: 0.80,
        karma50: 0.10,
        ascii100: 0.10,
        delta: 2.0,
        tohum: 20_260_801,
        mod_sec: GurultuModu::Rotate,
    };

    const TEMIZ_YALNIZ: Self = Self {
        temiz: 1.0,
        karma50: 0.0,
        ascii100: 0.0,
        delta: 0.0,
        tohum: 20_260_801,
        mod_sec: GurultuModu::Rotate,
    };

    fn aktif(self) -> bool {
        self.karma50 > 0.0 || self.ascii100 > 0.0
    }

    fn eklemeli_mi(self) -> bool {
        self.aktif() && (self.temiz + self.karma50 + self.ascii100) > 1.0 + 1e-6
    }

    fn parse_oranlar(spec: &str) -> (f64, f64, f64) {
        let s = spec.trim().to_ascii_lowercase();
        if matches!(s.as_str(), "" | "0" | "none" | "off" | "temiz") {
            return (1.0, 0.0, 0.0);
        }
        let parcalar: Vec<&str> = s.split(',').collect();
        assert!(
            parcalar.len() == 3,
            "geçersiz --noise-mix / GURULTU biçimi: '{spec}' (beklenen: temiz,karma50,ascii100 ör. 1.00,0.15,0.15 veya 0.70,0.15,0.15)"
        );
        let p0: f64 = parcalar[0].trim().parse().expect("geçersiz temiz oranı");
        let p1: f64 = parcalar[1].trim().parse().expect("geçersiz karma50 oranı");
        let p2: f64 = parcalar[2].trim().parse().expect("geçersiz ascii100 oranı");
        assert!(
            (0.0..=1.0).contains(&p0) && p1 >= 0.0 && p2 >= 0.0,
            "geçersiz gürültü oranları: {p0}, {p1}, {p2}"
        );
        (p0, p1, p2)
    }
}

struct GurultuluOrnek {
    kelimeler: Vec<String>,
    adaylar: Vec<Vec<Analiz>>,
    aday_w_w3: Vec<Vec<(u64, u64)>>,
    aday_ek_puan: Vec<Vec<f32>>,
    tam_uyum: Vec<Vec<bool>>,
    alan: usize,
    altin_var: Vec<bool>,
}

/// Temiz eğitim örneğinden (`gumus_onar` sonrası) belirlenimci gürültülü eğitim örneği kurar.
/// Aday havuzu `Flexible` (`normal ∪ ascii` + aday-bazlı `analiz_yuzeyi` `(w, w3)`) ile üretilir;
/// altın eşleştirme temiz cümledeki altın `(root, pos, morphemes)` çözümlemesiyle birebir yapılır.
fn gurultulu_ornek_kur(
    o: &Ornek,
    rate: f64,
    rng: &mut Rng64,
    delta_ascii: f32,
    c: &Cozumleyici,
) -> (GurultuluOrnek, usize, usize) {
    let bozuk = cumle_boz(&o.kelimeler, rate, rng);
    let n = bozuk.len();
    let mut kelimeler = Vec::with_capacity(n);
    let mut adaylar = Vec::with_capacity(n);
    let mut aday_w_w3 = Vec::with_capacity(n);
    let mut aday_ek_puan = Vec::with_capacity(n);
    let mut tam_uyum = Vec::with_capacity(n);
    let mut altin_var = Vec::with_capacity(n);
    let mut temiz_altin_tok = 0usize;
    let mut eslesen_altin_tok = 0usize;

    for (i, bw) in bozuk.iter().enumerate() {
        if o.altin[i].is_none() {
            kelimeler.push(bw.clone());
            adaylar.push(Vec::new());
            aday_w_w3.push(Vec::new());
            aday_ek_puan.push(Vec::new());
            tam_uyum.push(Vec::new());
            altin_var.push(false);
            continue;
        }
        let (ad, y, ww3, ek) = c.flexible_train_candidates(bw, delta_ascii);
        let temiz_tm = &o.tam_uyum[i];
        let temiz_var = temiz_tm.iter().any(|&x| x);
        let tm: Vec<bool> = if temiz_var {
            temiz_altin_tok += 1;
            let v: Vec<bool> = ad
                .iter()
                .map(|a| {
                    o.adaylar[i].iter().enumerate().any(|(k, ca)| {
                        temiz_tm[k]
                            && ca.root == a.root
                            && ca.pos == a.pos
                            && ca.morphemes == a.morphemes
                    })
                })
                .collect();
            if v.iter().any(|&x| x) {
                eslesen_altin_tok += 1;
            }
            v
        } else {
            vec![false; ad.len()]
        };
        kelimeler.push(y.into_owned());
        adaylar.push(ad);
        aday_w_w3.push(ww3);
        aday_ek_puan.push(ek);
        tam_uyum.push(tm);
        altin_var.push(true);
    }

    (
        GurultuluOrnek {
            kelimeler,
            adaylar,
            aday_w_w3,
            aday_ek_puan,
            tam_uyum,
            alan: o.alan,
            altin_var,
        },
        temiz_altin_tok,
        eslesen_altin_tok,
    )
}

fn kesme_mi_egit(c: char) -> bool {
    matches!(c, '\'' | '’')
}

fn turkce_buyut_harf_egit(c: char) -> char {
    match c {
        'i' => 'İ',
        'ı' => 'I',
        'ç' => 'Ç',
        'ğ' => 'Ğ',
        'ö' => 'Ö',
        'ş' => 'Ş',
        'ü' => 'Ü',
        other => other.to_ascii_uppercase(),
    }
}

fn ascii_katlanabilir_mi_egit(w: &str) -> bool {
    w.bytes().any(|b| {
        matches!(
            b.to_ascii_lowercase(),
            b'c' | b'g' | b'i' | b'o' | b's' | b'u'
        )
    })
}

/// `kokek_core::normalize::analiz_yuzeyi` ile birebir aynı aday-bazlı Türkçe yüzey üretimi.
fn analiz_yuzeyi_egit(lex: LexiconView<'_>, kelime: &str, a: &Analiz) -> String {
    let harfler: Vec<char> = kelime.chars().collect();
    let kesme_konumu = harfler.iter().position(|&c| kesme_mi_egit(c));
    let noktali_kisaltma = kesme_konumu.is_some_and(|k| {
        harfler[..k].contains(&'.') && harfler[..k].iter().any(|c| c.is_alphabetic())
    });
    let atla = |i: usize, c: char| -> bool {
        if kesme_mi_egit(c) {
            return true;
        }
        if noktali_kisaltma && kesme_konumu.is_some_and(|k| i < k) && c == '.' {
            return true;
        }
        c == '-'
            && i > 0
            && harfler[i - 1].is_alphabetic()
            && harfler.get(i + 1).copied().is_some_and(char::is_alphabetic)
    };

    let mut duz_esnek = String::with_capacity(kelime.len());
    for (i, &c) in harfler.iter().enumerate() {
        if !atla(i, c) {
            let k = match c {
                'I' | 'İ' => 'i',
                _ => kokek_core::phonology::sapkasiz_harf(c.to_lowercase().next().unwrap_or(c)),
            };
            duz_esnek.push(k);
        }
    }

    let ek_harf: usize = a.morphemes.iter().map(|e| e.surface.chars().count()).sum();
    let duz_harf = duz_esnek.chars().count();
    let Some(govde_harf) = duz_harf.checked_sub(ek_harf) else {
        return kelime.to_string();
    };
    let govde_bayt = duz_esnek
        .char_indices()
        .nth(govde_harf)
        .map_or(duz_esnek.len(), |(b, _)| b);
    let bas = &duz_esnek[..govde_bayt];
    let ilk_unlu = a
        .morphemes
        .iter()
        .flat_map(|e| e.surface.chars())
        .next()
        .map(kokek_core::phonology::unlu_mu);

    let bas_ascii = kokek_core::phonology::ascii_katla(bas);
    let mut govde_yuzey: Option<&str> = None;
    lex.for_each_ascii_stem_filtered(
        &bas_ascii,
        |y| kokek_core::phonology::esnek_uyumlu(bas, y),
        |hit| {
            if govde_yuzey.is_some() {
                return;
            }
            let uygun = match hit.unlu_ister {
                Some(ister) => {
                    if ister {
                        ilk_unlu == Some(true)
                    } else {
                        ilk_unlu != Some(true)
                    }
                }
                None => true,
            };
            if uygun
                && hit.kok.kok == a.root
                && hit.kok.tur == a.pos
                && hit.kok.ham == a.dictionary_form
            {
                govde_yuzey = Some(hit.yuzey);
            }
        },
    );
    let govde_yuzey = govde_yuzey.unwrap_or(bas);

    let mut tr_harfler = govde_yuzey
        .chars()
        .chain(a.morphemes.iter().flat_map(|e| e.surface.chars()));
    let mut cikti = String::with_capacity(kelime.len() + 8);
    for (i, &c) in harfler.iter().enumerate() {
        if atla(i, c) {
            cikti.push(c);
            continue;
        }
        let Some(tc) = tr_harfler.next() else {
            return kelime.to_string();
        };
        cikti.push(if c.is_uppercase() {
            turkce_buyut_harf_egit(tc)
        } else {
            tc
        });
    }
    if tr_harfler.next().is_some() {
        return kelime.to_string();
    }
    cikti
}

struct GurultuluUdOrnek {
    kelimeler: Vec<String>,
    adaylar: Vec<Vec<Analiz>>,
    aday_yuzey: Vec<Vec<String>>,
    aday_ek_puan: Vec<Vec<f32>>,
    tam_uyum: Vec<Vec<bool>>,
    alan: usize,
    altin_var: Vec<bool>,
}

/// Temiz UD eğitim örneğinden belirlenimci gürültülü UD lemma örneği kurar.
/// Esnek çözümleme adaylarını (`flexible_train_candidates`) aday yüzeyine göre gruplayıp her
/// yüzey için UD lemma adaylarını (`lemma_adaylari`) üretir; aday başına onarılmış yüzey ve
/// temiz-yüzey önyargısı (`delta_ascii`) korunur.
fn ud_gurultulu_ornek_kur(
    o: &Ornek,
    rate: f64,
    rng: &mut Rng64,
    delta_ascii: f32,
    c: &Cozumleyici,
    lex: LexiconView<'_>,
) -> (GurultuluUdOrnek, usize, usize) {
    let ud_pos_koru = UD_POS_KORU.with(|x| x.get());
    let ud_feats_sema = UD_FEATS_SEMA.with(|x| x.get());
    let aday_uret = |w: &str| -> Vec<Analiz> {
        if ud_pos_koru {
            c.lemma_candidates_preserving_pos(w)
        } else {
            c.lemma_adaylari(w)
        }
    };
    let bozuk = cumle_boz(&o.kelimeler, rate, rng);
    let n = bozuk.len();
    let mut kelimeler = Vec::with_capacity(n);
    let mut adaylar = Vec::with_capacity(n);
    let mut aday_yuzey = Vec::with_capacity(n);
    let mut aday_ek_puan = Vec::with_capacity(n);
    let mut tam_uyum = Vec::with_capacity(n);
    let mut altin_var = Vec::with_capacity(n);
    let mut temiz_altin_tok = 0usize;
    let mut eslesen_altin_tok = 0usize;

    for (i, bw) in bozuk.iter().enumerate() {
        let Some(g) = &o.altin[i] else {
            kelimeler.push(bw.clone());
            adaylar.push(Vec::new());
            aday_yuzey.push(Vec::new());
            aday_ek_puan.push(Vec::new());
            tam_uyum.push(Vec::new());
            altin_var.push(false);
            continue;
        };

        let (ad, y_init, yuzeyler_i, ek_i) = if !bw.is_ascii() || !ascii_katlanabilir_mi_egit(bw) {
            if bw == &o.kelimeler[i] {
                let a = o.adaylar[i].clone();
                let yv = vec![bw.clone(); a.len()];
                let ev = vec![0.0f32; a.len()];
                (a, bw.clone(), yv, ev)
            } else {
                let (_pa, y_cow, _, _) = c.flexible_train_candidates(bw, delta_ascii);
                let y_s = y_cow.into_owned();
                let a = aday_uret(&y_s);
                let yv = vec![y_s.clone(); a.len()];
                let ev = vec![0.0f32; a.len()];
                (a, y_s, yv, ev)
            }
        } else {
            let (parse_ad, y_cow, _ww3, ek_parse) = c.flexible_train_candidates(bw, delta_ascii);
            let y_s = y_cow.into_owned();
            if parse_ad.is_empty() {
                let a = aday_uret(bw);
                let yv = vec![bw.clone(); a.len()];
                let ev = vec![0.0f32; a.len()];
                (a, y_s, yv, ev)
            } else {
                // `parse_ad` adaylarını onarılmış yüzeylere ayır (ilk görülme sırası korunur).
                let mut yuzey_gruplar: Vec<(String, f32, Vec<Analiz>)> = Vec::new();
                for (pa, &ek_val) in parse_ad.into_iter().zip(&ek_parse) {
                    let ya = analiz_yuzeyi_egit(lex, bw, &pa);
                    if let Some(grp) = yuzey_gruplar.iter_mut().find(|(s, _, _)| *s == ya) {
                        if ek_val > grp.1 {
                            grp.1 = ek_val;
                        }
                        grp.2.push(pa);
                    } else {
                        yuzey_gruplar.push((ya, ek_val, vec![pa]));
                    }
                }
                let kucuk_bas = bw.chars().next().is_some_and(char::is_lowercase);
                let kesmeli = bw.chars().any(kesme_mi_egit);
                let mut birlesik_ad: Vec<Analiz> = Vec::new();
                let mut birlesik_yz: Vec<String> = Vec::new();
                let mut birlesik_ek: Vec<f32> = Vec::new();
                for (ys, surf_ek, surf_parses) in &yuzey_gruplar {
                    let mut ekle_aday = |cand: Analiz, yz: &str, ekv: f32| {
                        if !birlesik_ad.iter().any(|b| {
                            b.root == cand.root
                                && (!ud_pos_koru || b.pos == cand.pos)
                                && b.morphemes == cand.morphemes
                        }) {
                            birlesik_ad.push(cand);
                            birlesik_yz.push(yz.to_string());
                            birlesik_ek.push(ekv);
                        }
                    };
                    let surf_ozel_var = surf_parses
                        .iter()
                        .any(|p| matches!(p.pos, Tur::ProperNoun | Tur::Abbreviation));
                    for cand in aday_uret(ys) {
                        if !kesmeli
                            && kucuk_bas
                            && !surf_ozel_var
                            && matches!(cand.pos, Tur::ProperNoun | Tur::Abbreviation)
                        {
                            continue;
                        }
                        ekle_aday(cand, ys, *surf_ek);
                    }
                }
                (birlesik_ad, y_s, birlesik_yz, birlesik_ek)
            }
        };

        let temiz_var = o.tam_uyum[i].iter().any(|&x| x);
        let lm: Vec<bool> = ad.iter().map(|a| dogru_kok(a, &g.kok)).collect();
        let tm: Vec<bool> = match ud_feats_sema {
            Some(sema) => daralt_altin_kume(&ad, &lm, g.ud_upos, &g.ud_feats, g.ud_mwt, sema),
            None => lm,
        };
        if temiz_var {
            temiz_altin_tok += 1;
            if tm.iter().any(|&x| x) {
                eslesen_altin_tok += 1;
            }
        }
        kelimeler.push(y_init);
        adaylar.push(ad);
        aday_yuzey.push(yuzeyler_i);
        aday_ek_puan.push(ek_i);
        tam_uyum.push(tm);
        altin_var.push(true);
    }

    (
        GurultuluUdOrnek {
            kelimeler,
            adaylar,
            aday_yuzey,
            aday_ek_puan,
            tam_uyum,
            alan: o.alan,
            altin_var,
        },
        temiz_altin_tok,
        eslesen_altin_tok,
    )
}

#[allow(clippy::too_many_arguments)]
fn viterbi_ud_gurultulu_agirlikla(
    cu_baz: &Cumle<'_>,
    ov_cumleler: &[Vec<(Cumle<'_>, usize)>],
    surf_idx: &[Vec<Option<usize>>],
    adaylar: &[Vec<Analiz>],
    aday_ek_puan: Option<&[Vec<f32>]>,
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
        let ek_satir = aday_ek_puan.and_then(|t| t.get(i)).map(Vec::as_slice);
        simdi_skorlar.clear();
        simdi_skorlar.resize(ad.len(), f32::NEG_INFINITY);
        let mut iz = vec![0usize; ad.len()];

        if m == 0 {
            for (k, a) in ad.iter().enumerate() {
                if m_aktif.is_some_and(|mk| !mk[k]) {
                    continue;
                }
                let (cu_k, pos_k) = match surf_idx[i][k] {
                    Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                    None => (cu_baz, i),
                };
                ozellikler_lemma(cu_k, pos_k, a, None, f);
                let ek = ek_satir.and_then(|v| v.get(k).copied()).unwrap_or(0.0);
                simdi_skorlar[k] = anlik_skor(f) + ek;
            }
        } else {
            for (k, a) in ad.iter().enumerate() {
                if m_aktif.is_some_and(|mk| !mk[k]) {
                    continue;
                }
                let (cu_k, pos_k) = match surf_idx[i][k] {
                    Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                    None => (cu_baz, i),
                };
                let ek = ek_satir.and_then(|v| v.get(k).copied()).unwrap_or(0.0);
                let mut en_p = 0usize;
                let mut en_s = f32::NEG_INFINITY;
                for (p, &p_skor) in onceki_skorlar.iter().enumerate() {
                    if p_skor == f32::NEG_INFINITY {
                        continue;
                    }
                    ozellikler_lemma(cu_k, pos_k, a, Some(&adaylar[i - 1][p]), f);
                    let s = p_skor + anlik_skor(f);
                    if s > en_s {
                        en_s = s;
                        en_p = p;
                    }
                }
                iz[k] = en_p;
                simdi_skorlar[k] = if ad.len() == 1 { 0.0 } else { en_s + ek };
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

#[allow(clippy::too_many_arguments)]
fn ud_gurultulu_algilayici_adim(
    go: &GurultuluUdOrnek,
    viterbi_kip: bool,
    delta_aktif: bool,
    e: &mut Egitici,
    alanlar: &mut [HashMap<u64, f32>],
    alan_ac: bool,
    f: &mut Vec<u64>,
    g: &mut Vec<u64>,
) {
    let n = go.kelimeler.len();
    let ham: Vec<&str> = go.kelimeler.iter().map(String::as_str).collect();
    let mut cu_baz = Cumle::new(&ham);
    cu_baz.turleri_kur(&go.adaylar);

    // Yalnız aday yüzeyi `kelimeler[i]`'den farklı olan benzersiz yüzeyler için 1..=3 tokenlık
    // yerel pencere `Cumle`'leri kur (`ozellikler_lemma` yalnız `i-1, i, i+1` bağlamını okur).
    let mut surf_idx: Vec<Vec<Option<usize>>> = Vec::with_capacity(n);
    let mut ov_ham: Vec<Vec<(Vec<&str>, usize, usize)>> = Vec::with_capacity(n);
    for i in 0..n {
        let mut uniq: Vec<&str> = Vec::new();
        let mut idx_row = Vec::with_capacity(go.adaylar[i].len());
        for yz in &go.aday_yuzey[i] {
            if yz == &go.kelimeler[i] {
                idx_row.push(None);
            } else if let Some(u) = uniq.iter().position(|&s| s == yz.as_str()) {
                idx_row.push(Some(u));
            } else {
                idx_row.push(Some(uniq.len()));
                uniq.push(yz.as_str());
            }
        }
        surf_idx.push(idx_row);
        let bas = i.saturating_sub(1);
        let bit = (i + 2).min(n);
        let pos = i - bas;
        let mut row_ham = Vec::with_capacity(uniq.len());
        for s in uniq {
            let mut w = ham[bas..bit].to_vec();
            w[pos] = s;
            row_ham.push((w, bas, bit));
        }
        ov_ham.push(row_ham);
    }
    let ov_cumleler: Vec<Vec<(Cumle<'_>, usize)>> = ov_ham
        .iter()
        .enumerate()
        .map(|(i, row)| {
            row.iter()
                .map(|(w, bas, bit)| {
                    let mut cu_w = Cumle::new(w);
                    cu_w.turleri_kur(&go.adaylar[*bas..*bit]);
                    (cu_w, i - *bas)
                })
                .collect()
        })
        .collect();

    let ek_opt = delta_aktif.then_some(go.aday_ek_puan.as_slice());

    if viterbi_kip {
        e.c += 1.0;
        let ag = ViterbiAgirlik {
            w: &e.w,
            alan_w: &alanlar[go.alan],
            alan_ac,
        };
        let tahmin = viterbi_ud_gurultulu_agirlikla(
            &cu_baz,
            &ov_cumleler,
            &surf_idx,
            &go.adaylar,
            ek_opt,
            &ag,
            None,
            f,
        );
        let hata_var = go.adaylar.iter().enumerate().any(|(i, ad)| {
            if ad.is_empty() || !go.altin_var[i] {
                return false;
            }
            let tm = go.tam_uyum[i].as_slice();
            tm.iter().any(|&x| x) && tahmin[i].is_none_or(|t| !tm[t])
        });
        if hata_var {
            let altin_yol = viterbi_ud_gurultulu_agirlikla(
                &cu_baz,
                &ov_cumleler,
                &surf_idx,
                &go.adaylar,
                ek_opt,
                &ag,
                Some(&go.tam_uyum),
                f,
            );
            let mut onceki_d: Option<&Analiz> = None;
            let mut onceki_t: Option<&Analiz> = None;
            for (i, ad) in go.adaylar.iter().enumerate() {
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
                    let (cu_d, pos_d) = match surf_idx[i][d] {
                        Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                        None => (&cu_baz, i),
                    };
                    let (cu_t, pos_t) = match surf_idx[i][t] {
                        Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                        None => (&cu_baz, i),
                    };
                    ozellikler_lemma(cu_d, pos_d, &ad[d], onceki_d, f);
                    ozellikler_lemma(cu_t, pos_t, &ad[t], onceki_t, g);
                    e.guncelle(f.iter().copied(), 1.0);
                    e.guncelle(g.iter().copied(), -1.0);
                    if alan_ac {
                        for k in f.iter() {
                            *alanlar[go.alan].entry(*k).or_default() += 1.0;
                        }
                        for k in g.iter() {
                            *alanlar[go.alan].entry(*k).or_default() -= 1.0;
                        }
                    }
                }
                onceki_d = Some(&ad[d]);
                onceki_t = Some(&ad[t]);
            }
        }
    } else {
        let mut onceki: Option<&Analiz> = None;
        for (i, ad) in go.adaylar.iter().enumerate() {
            e.c += 1.0;
            if ad.is_empty() {
                onceki = None;
                continue;
            }
            let skor = |k: usize, buf: &mut Vec<u64>| {
                let (cu_k, pos_k) = match surf_idx[i][k] {
                    Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                    None => (&cu_baz, i),
                };
                ozellikler_lemma(cu_k, pos_k, &ad[k], onceki, buf);
                let s: f32 = buf
                    .iter()
                    .map(|key| {
                        e.w.get(key).copied().unwrap_or(0.0)
                            + alanlar[go.alan].get(key).copied().unwrap_or(0.0)
                    })
                    .sum();
                let ek = ek_opt
                    .and_then(|t| t.get(i))
                    .and_then(|v| v.get(k).copied())
                    .unwrap_or(0.0);
                s + ek
            };
            let en_filtre = |maske: Option<&[bool]>, buf: &mut Vec<u64>| {
                (0..ad.len())
                    .filter(|&k| maske.is_none_or(|m| m[k]))
                    .map(|k| (k, skor(k, buf)))
                    .max_by(|x, y| x.1.total_cmp(&y.1))
                    .map(|(k, _)| k)
            };
            let tahmin = en_filtre(None, f).unwrap();
            let tm = go.tam_uyum[i].as_slice();
            let dogru_k = if go.altin_var[i] {
                en_filtre(Some(tm), f)
            } else {
                None
            };
            match dogru_k {
                Some(d) if !tm[tahmin] => {
                    let (cu_d, pos_d) = match surf_idx[i][d] {
                        Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                        None => (&cu_baz, i),
                    };
                    let (cu_t, pos_t) = match surf_idx[i][tahmin] {
                        Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                        None => (&cu_baz, i),
                    };
                    ozellikler_lemma(cu_d, pos_d, &ad[d], onceki, f);
                    ozellikler_lemma(cu_t, pos_t, &ad[tahmin], onceki, g);
                    e.guncelle(f.iter().copied(), 1.0);
                    e.guncelle(g.iter().copied(), -1.0);
                    if alan_ac {
                        for k in f.iter() {
                            *alanlar[go.alan].entry(*k).or_default() += 1.0;
                        }
                        for k in g.iter() {
                            *alanlar[go.alan].entry(*k).or_default() -= 1.0;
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

/// Temiz bir UD cümlesi üzerinde tek algılayıcı eğitim adımı (`viterbi_kip` veya açgözlü).
#[allow(clippy::too_many_arguments)]
fn ud_temiz_algilayici_adim(
    o: &Ornek,
    viterbi_kip: bool,
    e: &mut Egitici,
    alanlar: &mut [HashMap<u64, f32>],
    alan_ac: bool,
    f: &mut Vec<u64>,
    g: &mut Vec<u64>,
) {
    let ham: Vec<&str> = o.kelimeler.iter().map(String::as_str).collect();
    let mut cu = Cumle::new(&ham);
    cu.turleri_kur(&o.adaylar);
    let oz = ozellik_fn();
    if viterbi_kip {
        e.c += 1.0;
        let ag = ViterbiAgirlik {
            w: &e.w,
            alan_w: &alanlar[o.alan],
            alan_ac,
        };
        let tahmin = viterbi_agirlikla(&cu, &o.adaylar, oz, &ag, None, f);
        let hata_var = o.adaylar.iter().enumerate().any(|(i, ad)| {
            if ad.is_empty() || o.altin[i].is_none() {
                return false;
            }
            let tm = o.tam_uyum[i].as_slice();
            tm.iter().any(|&x| x) && tahmin[i].is_none_or(|t| !tm[t])
        });
        if hata_var {
            let altin_yol = viterbi_agirlikla(&cu, &o.adaylar, oz, &ag, Some(&o.tam_uyum), f);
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
                    oz(&cu, i, &ad[d], onceki_d, f);
                    oz(&cu, i, &ad[t], onceki_t, g);
                    e.guncelle(f.iter().copied(), 1.0);
                    e.guncelle(g.iter().copied(), -1.0);
                    if alan_ac {
                        for k in f.iter() {
                            *alanlar[o.alan].entry(*k).or_default() += 1.0;
                        }
                        for k in g.iter() {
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
            let skor = |a: &Analiz, buf: &mut Vec<u64>| {
                oz(&cu, i, a, onceki, buf);
                buf.iter()
                    .map(|k| {
                        e.w.get(k).copied().unwrap_or(0.0)
                            + alanlar[o.alan].get(k).copied().unwrap_or(0.0)
                    })
                    .sum::<f32>()
            };
            let en_filtre = |ad: &[Analiz], maske: Option<&[bool]>, buf: &mut Vec<u64>| {
                ad.iter()
                    .enumerate()
                    .filter(|(k, _)| maske.is_none_or(|m| m[*k]))
                    .map(|(k, a)| (k, skor(a, buf)))
                    .max_by(|x, y| x.1.total_cmp(&y.1))
                    .map(|(k, _)| k)
            };
            let tahmin = en_filtre(ad, None, f).unwrap();
            let tm = o.tam_uyum[i].as_slice();
            let dogru_k = if o.altin[i].is_some() {
                en_filtre(ad, Some(tm), f)
            } else {
                None
            };
            match dogru_k {
                Some(d) if !tm[tahmin] => {
                    oz(&cu, i, &ad[d], onceki, f);
                    oz(&cu, i, &ad[tahmin], onceki, g);
                    e.guncelle(f.iter().copied(), 1.0);
                    e.guncelle(g.iter().copied(), -1.0);
                    if alan_ac {
                        for k in f.iter() {
                            *alanlar[o.alan].entry(*k).or_default() += 1.0;
                        }
                        for k in g.iter() {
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

/// `FeatureSchema::V3Pruned` sıcak-yol ayrışımlı kesin Viterbi çözücüsü (eğitim için).
/// `aday_w_w3` ve `aday_ek_puan` verildiğinde `sec_aday_yuzeyli` ile bit-birebir çalışır.
#[allow(clippy::too_many_arguments)]
fn viterbi_v3_agirlikla(
    cu: &Cumle,
    adaylar: &[Vec<Analiz>],
    aday_w_w3: Option<&[Vec<(u64, u64)>]>,
    aday_ek_puan: Option<&[Vec<f32>]>,
    ag: &ViterbiAgirlik<'_>,
    maske: Option<&[Vec<bool>]>,
) -> Vec<Option<usize>> {
    let n = adaylar.len();
    let mut secim = vec![None; n];
    let mut zincir_bas: Option<usize> = None;
    let mut izler: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut onceki_skorlar: Vec<f32> = Vec::new();
    let mut simdi_skorlar: Vec<f32> = Vec::new();
    let mut oz_onceki: Vec<V3AdayOzeti> = Vec::new();
    let mut oz_simdi: Vec<V3AdayOzeti> = Vec::new();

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
            oz_onceki.clear();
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
            oz_onceki.clear();
            if adaylar
                .get(i + 1)
                .is_some_and(|sonraki| !sonraki.is_empty())
            {
                oz_onceki.push(V3AdayOzeti::cikar(&ad[0]));
            }
            continue;
        }

        let m_aktif = maske.and_then(|ms| {
            let mk = ms[i].as_slice();
            mk.iter().any(|&x| x).then_some(mk)
        });
        let w_satir = aday_w_w3.and_then(|t| t.get(i)).map(Vec::as_slice);
        let ek_satir = aday_ek_puan.and_then(|t| t.get(i)).map(Vec::as_slice);

        oz_simdi.clear();
        oz_simdi.extend(ad.iter().map(V3AdayOzeti::cikar));
        simdi_skorlar.clear();
        simdi_skorlar.resize(ad.len(), f32::NEG_INFINITY);
        let mut iz = vec![0usize; ad.len()];

        if m == 0 {
            for (k, a_oz) in oz_simdi.iter().enumerate() {
                if m_aktif.is_some_and(|mk| !mk[k]) {
                    continue;
                }
                let ww3 = w_satir.and_then(|v| v.get(k).copied());
                let (tk, tlen) = v3_tekli_anahtarlar(cu, i, ww3, a_oz);
                let gk = v3_gecis_anahtarlar(a_oz, None);
                let ek = ek_satir.and_then(|v| v.get(k).copied()).unwrap_or(0.0);
                simdi_skorlar[k] = anlik_skor(&tk[..tlen]) + anlik_skor(&gk) + ek;
            }
        } else {
            for (k, a_oz) in oz_simdi.iter().enumerate() {
                if m_aktif.is_some_and(|mk| !mk[k]) {
                    continue;
                }
                let tekli = if ad.len() == 1 {
                    0.0
                } else {
                    let ww3 = w_satir.and_then(|v| v.get(k).copied());
                    let (tk, tlen) = v3_tekli_anahtarlar(cu, i, ww3, a_oz);
                    let ek = ek_satir.and_then(|v| v.get(k).copied()).unwrap_or(0.0);
                    anlik_skor(&tk[..tlen]) + ek
                };
                let mut en_p = 0usize;
                let mut en_s = f32::NEG_INFINITY;
                for (p, &p_skor) in onceki_skorlar.iter().enumerate() {
                    if p_skor == f32::NEG_INFINITY {
                        continue;
                    }
                    let gk = v3_gecis_anahtarlar(a_oz, Some(&oz_onceki[p]));
                    let s = p_skor + anlik_skor(&gk);
                    if s > en_s {
                        en_s = s;
                        en_p = p;
                    }
                }
                iz[k] = en_p;
                simdi_skorlar[k] = if ad.len() == 1 { 0.0 } else { tekli + en_s };
            }
        }
        izler.push(iz);
        std::mem::swap(&mut onceki_skorlar, &mut simdi_skorlar);
        std::mem::swap(&mut oz_onceki, &mut oz_simdi);
    }

    if let Some(bas) = zincir_bas {
        iz_coz(n, bas, &onceki_skorlar, &izler, &mut secim);
    }
    secim
}

#[allow(clippy::too_many_arguments)]
fn v3_algilayici_adim(
    kelimeler: &[String],
    adaylar: &[Vec<Analiz>],
    aday_w_w3: Option<&[Vec<(u64, u64)>]>,
    aday_ek_puan: Option<&[Vec<f32>]>,
    tam_uyum: &[Vec<bool>],
    altin_var: &[bool],
    alan: usize,
    e: &mut Egitici,
    alanlar: &mut [HashMap<u64, f32>],
    alan_ac: bool,
) {
    let ham: Vec<&str> = kelimeler.iter().map(String::as_str).collect();
    let cu = Cumle::new(&ham);
    e.c += 1.0;
    let ag = ViterbiAgirlik {
        w: &e.w,
        alan_w: &alanlar[alan],
        alan_ac,
    };
    let tahmin = viterbi_v3_agirlikla(&cu, adaylar, aday_w_w3, aday_ek_puan, &ag, None);
    let hata_var = adaylar.iter().enumerate().any(|(i, ad)| {
        if ad.is_empty() || !altin_var[i] {
            return false;
        }
        let tm = tam_uyum[i].as_slice();
        tm.iter().any(|&x| x) && tahmin[i].is_none_or(|t| !tm[t])
    });
    if !hata_var {
        return;
    }
    let altin_yol =
        viterbi_v3_agirlikla(&cu, adaylar, aday_w_w3, aday_ek_puan, &ag, Some(tam_uyum));
    let mut onceki_d: Option<(usize, V3AdayOzeti)> = None;
    let mut onceki_t: Option<(usize, V3AdayOzeti)> = None;
    for (i, ad) in adaylar.iter().enumerate() {
        let (Some(d), Some(t)) = (altin_yol[i], tahmin[i]) else {
            onceki_d = None;
            onceki_t = None;
            continue;
        };
        let ayni_onceki = match (onceki_d, onceki_t) {
            (None, None) => true,
            (Some((pd, _)), Some((pt, _))) => pd == pt,
            _ => false,
        };
        let oz_d = V3AdayOzeti::cikar(&ad[d]);
        let oz_t = if t == d {
            oz_d
        } else {
            V3AdayOzeti::cikar(&ad[t])
        };
        if d != t {
            let ww3_d = aday_w_w3.and_then(|v| v[i].get(d).copied());
            let ww3_t = aday_w_w3.and_then(|v| v[i].get(t).copied());
            let (tk_d, tlen_d) = v3_tekli_anahtarlar(&cu, i, ww3_d, &oz_d);
            let (tk_t, tlen_t) = v3_tekli_anahtarlar(&cu, i, ww3_t, &oz_t);
            e.guncelle(tk_d[..tlen_d].iter().copied(), 1.0);
            e.guncelle(tk_t[..tlen_t].iter().copied(), -1.0);
            if alan_ac {
                for &k in &tk_d[..tlen_d] {
                    *alanlar[alan].entry(k).or_default() += 1.0;
                }
                for &k in &tk_t[..tlen_t] {
                    *alanlar[alan].entry(k).or_default() -= 1.0;
                }
            }
        }
        if d != t || !ayni_onceki {
            let gk_d = v3_gecis_anahtarlar(&oz_d, onceki_d.as_ref().map(|(_, o)| o));
            let gk_t = v3_gecis_anahtarlar(&oz_t, onceki_t.as_ref().map(|(_, o)| o));
            e.guncelle(gk_d, 1.0);
            e.guncelle(gk_t, -1.0);
            if alan_ac {
                for k in gk_d {
                    *alanlar[alan].entry(k).or_default() += 1.0;
                }
                for k in gk_t {
                    *alanlar[alan].entry(k).or_default() -= 1.0;
                }
            }
        }
        onceki_d = Some((d, oz_d));
        onceki_t = Some((t, oz_t));
    }
}

#[derive(Clone, Copy)]
enum EgitimAdimi {
    Temiz(usize),
    Karma50(usize, u64),
    TamAscii(usize),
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

    let bas_tohum = karistirma_tohumu();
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
                    let mut tohum: u64 = bas_tohum;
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

    // 2. UD 2.18 salt-okuma UPOS yan-etki ölçümü (mevcut crates/kokek-ud-data/data/upos.kkm1 sabit, eski V2Full vs yeni V3Pruned secim).
    let upos_bytes = std::fs::read("crates/kokek-ud-data/data/upos.kkm1")
        .expect("crates/kokek-ud-data/data/upos.kkm1");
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
    let ham_args: Vec<String> = std::env::args().collect();
    if ham_args.get(1).map(String::as_str) == Some("j7-kiyas") {
        j7_kiyas_calistir(&ham_args);
        return;
    }

    // İsteğe bağlı gürültü ve M1b UD FEATS eğitim bayraklarını ayıkla.
    let mut a: Vec<String> = vec![ham_args[0].clone()];
    let mut cli_noise_mix: Option<String> = None;
    let mut cli_noise_delta: Option<f32> = None;
    let mut cli_noise_seed: Option<u64> = None;
    let mut cli_noise_mode: Option<GurultuModu> = None;
    let mut cli_ud_pos_preserve = false;
    let mut cli_ud_feats: Option<GozetimSemasi> = None;
    let mut idx = 1usize;
    while idx < ham_args.len() {
        let arg = ham_args[idx].as_str();
        if let Some(val) = arg.strip_prefix("--noise-mix=") {
            cli_noise_mix = Some(val.to_string());
        } else if arg == "--noise-mix" {
            idx += 1;
            cli_noise_mix = Some(
                ham_args
                    .get(idx)
                    .expect("--noise-mix bir değer bekler")
                    .clone(),
            );
        } else if let Some(val) = arg.strip_prefix("--noise-delta=") {
            cli_noise_delta = Some(val.parse().expect("geçersiz --noise-delta"));
        } else if arg == "--noise-delta" {
            idx += 1;
            cli_noise_delta = Some(
                ham_args
                    .get(idx)
                    .expect("--noise-delta bir değer bekler")
                    .parse()
                    .expect("geçersiz --noise-delta"),
            );
        } else if let Some(val) = arg.strip_prefix("--noise-seed=") {
            cli_noise_seed = Some(val.parse().expect("geçersiz --noise-seed"));
        } else if arg == "--noise-seed" {
            idx += 1;
            cli_noise_seed = Some(
                ham_args
                    .get(idx)
                    .expect("--noise-seed bir değer bekler")
                    .parse()
                    .expect("geçersiz --noise-seed"),
            );
        } else if let Some(val) = arg.strip_prefix("--noise-mode=") {
            cli_noise_mode = Some(match val {
                "rotate" => GurultuModu::Rotate,
                "fixed" => GurultuModu::Fixed,
                other => panic!("geçersiz --noise-mode: {other} (rotate|fixed)"),
            });
        } else if arg == "--noise-mode" {
            idx += 1;
            let val = ham_args
                .get(idx)
                .expect("--noise-mode bir değer bekler")
                .as_str();
            cli_noise_mode = Some(match val {
                "rotate" => GurultuModu::Rotate,
                "fixed" => GurultuModu::Fixed,
                other => panic!("geçersiz --noise-mode: {other} (rotate|fixed)"),
            });
        } else if arg == "--ud-pos-preserve" {
            cli_ud_pos_preserve = true;
        } else if let Some(val) = arg.strip_prefix("--ud-feats=") {
            cli_ud_feats = Some(
                GozetimSemasi::parse(val)
                    .unwrap_or_else(|| panic!("geçersiz --ud-feats: {val} (sema_a|sema_b)")),
            );
        } else if arg == "--ud-feats" {
            idx += 1;
            let val = ham_args
                .get(idx)
                .expect("--ud-feats bir değer bekler")
                .as_str();
            cli_ud_feats = Some(
                GozetimSemasi::parse(val)
                    .unwrap_or_else(|| panic!("geçersiz --ud-feats: {val} (sema_a|sema_b)")),
            );
        } else {
            a.push(ham_args[idx].clone());
        }
        idx += 1;
    }

    let turlar = 8;
    let c = Cozumleyici::new();
    // UD lemma modeli: `egit ud egitim1,egitim2 gelistirme1,gelistirme2 [tur]` (test yok, UD ile ölç).
    let ud_mod = a[1] == "ud";
    assert!(
        ud_mod || (!cli_ud_pos_preserve && cli_ud_feats.is_none()),
        "--ud-pos-preserve ve --ud-feats yalnız `egit ud` kipinde kullanılabilir"
    );
    LEMMA.with(|l| l.set(ud_mod));
    UD_POS_KORU.with(|x| x.set(cli_ud_pos_preserve));
    UD_FEATS_SEMA.with(|x| x.set(cli_ud_feats));
    let sema = if ud_mod {
        SemaSecimi::Varsayilan
    } else {
        SemaSecimi::from_env()
    };
    SEMA.with(|s| s.set(sema));

    let gurultu = {
        let mut g = if ud_mod {
            // UD kipinde bayrak/ortam değişkeni verilmezse temiz eğitim korunur (bayt-birebir).
            GurultuKarisimi {
                delta: GurultuKarisimi::VARSAYILAN.delta,
                ..GurultuKarisimi::TEMIZ_YALNIZ
            }
        } else {
            GurultuKarisimi::VARSAYILAN
        };
        let spec = cli_noise_mix.or_else(|| std::env::var("GURULTU").ok());
        if let Some(s) = spec {
            let (p0, p1, p2) = GurultuKarisimi::parse_oranlar(&s);
            g.temiz = p0;
            g.karma50 = p1;
            g.ascii100 = p2;
        }
        if let Some(d) = cli_noise_delta.or_else(|| {
            std::env::var("GURULTU_DELTA")
                .ok()
                .map(|s| s.parse().expect("geçersiz GURULTU_DELTA"))
        }) {
            g.delta = d;
        }
        if let Some(t) = cli_noise_seed.or_else(|| {
            std::env::var("GURULTU_TOHUM")
                .ok()
                .map(|s| s.parse().expect("geçersiz GURULTU_TOHUM"))
        }) {
            g.tohum = t;
        }
        if let Some(m) = cli_noise_mode.or_else(|| {
            std::env::var("GURULTU_MOD").ok().map(|s| match s.as_str() {
                "rotate" => GurultuModu::Rotate,
                "fixed" => GurultuModu::Fixed,
                other => panic!("geçersiz GURULTU_MOD: {other} (rotate|fixed)"),
            })
        }) {
            g.mod_sec = m;
        }
        g
    };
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
    let egitim: Vec<&Ornek> = ornekler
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
        if gurultu.aktif() {
            eprintln!(
                "gürültü-artırımlı eğitim: temiz={:.2}, karma50={:.2}, ascii100={:.2} · kip={} · mod={} · delta={:.2} · tohum={}",
                gurultu.temiz,
                gurultu.karma50,
                gurultu.ascii100,
                if gurultu.eklemeli_mi() {
                    "eklemeli"
                } else {
                    "bolmeli"
                },
                match gurultu.mod_sec {
                    GurultuModu::Rotate => "rotate",
                    GurultuModu::Fixed => "fixed",
                },
                gurultu.delta,
                gurultu.tohum,
            );
        }
    } else {
        eprintln!(
            "UD lemma · eğitim {} · geliştirme {} cümle",
            egitim.len(),
            gelistirme.len()
        );
        if gurultu.aktif() {
            eprintln!(
                "UD gürültü-artırımlı eğitim: temiz={:.2}, karma50={:.2}, ascii100={:.2} · kip={} · mod={} · delta={:.2} · tohum={}",
                gurultu.temiz,
                gurultu.karma50,
                gurultu.ascii100,
                if gurultu.eklemeli_mi() {
                    "eklemeli"
                } else {
                    "bolmeli"
                },
                match gurultu.mod_sec {
                    GurultuModu::Rotate => "rotate",
                    GurultuModu::Fixed => "fixed",
                },
                gurultu.delta,
                gurultu.tohum,
            );
        }
    }
    if !ud_mod && std::env::var("J7_DEV_ABLASYON").ok().as_deref() == Some("1") {
        let esik: f32 = std::env::var("ESIK")
            .ok()
            .map_or(0.8, |s| s.parse().unwrap());
        j7_dev_ablasyon_calistir(&egitim, &gelistirme, turlar, esik);
        return;
    }
    let viterbi_kip = std::env::var("VITERBI").map_or(!ud_mod, |s| s != "0");
    let v3_hizli_egitim = !ud_mod && viterbi_kip && sema == SemaSecimi::Varsayilan;
    assert!(
        !gurultu.aktif() || v3_hizli_egitim || ud_mod,
        "gürültü-artırımlı eğitim yalnız V3Pruned Viterbi veya UD kipinde desteklenir"
    );
    let mut e = Egitici::default();
    // Alan uyarlaması (ALAN=1): ağaç bankası başına ek ağırlıklar çelişen uzlaşımı emer; modele
    // yalnız ortak ağırlıklar yazılır (Daumé 2007).
    let alan_ac = std::env::var("ALAN").is_ok();
    let mut alanlar: Vec<HashMap<u64, f32>> = vec![HashMap::new(); 8];
    let mut f = Vec::new();
    let mut g = Vec::new();
    let mut tohum: u64 = karistirma_tohumu();
    let mut en_iyi: Option<(f64, Model)> = None;

    let temiz_altin_var: Vec<Vec<bool>> = if v3_hizli_egitim {
        egitim
            .iter()
            .map(|o| o.altin.iter().map(Option::is_some).collect())
            .collect()
    } else {
        Vec::new()
    };
    let mut sira_dizin: Vec<usize> = (0..egitim.len()).collect();
    let mut ascii_onbellek: Vec<Option<GurultuluOrnek>> = if v3_hizli_egitim && gurultu.aktif() {
        (0..egitim.len()).map(|_| None).collect()
    } else {
        Vec::new()
    };
    let mut sabit_karma_onbellek: Vec<Option<GurultuluOrnek>> =
        if v3_hizli_egitim && gurultu.aktif() && gurultu.mod_sec == GurultuModu::Fixed {
            (0..egitim.len()).map(|_| None).collect()
        } else {
            Vec::new()
        };
    let mut ud_ascii_onbellek: Vec<Option<GurultuluUdOrnek>> = if ud_mod && gurultu.aktif() {
        (0..egitim.len()).map(|_| None).collect()
    } else {
        Vec::new()
    };
    let mut ud_sabit_karma_onbellek: Vec<Option<GurultuluUdOrnek>> =
        if ud_mod && gurultu.aktif() && gurultu.mod_sec == GurultuModu::Fixed {
            (0..egitim.len()).map(|_| None).collect()
        } else {
            Vec::new()
        };
    let lex_gorunum = LexiconView::new(CompiledLexicon::embedded(), None);
    let mut en_iyi_tur: usize = 0;
    let mut temiz_altin_top = 0usize;
    let mut eslesen_altin_top = 0usize;

    let adim_listesi_kur = |tur_no: usize| -> Vec<EgitimAdimi> {
        let tur_tohum = if gurultu.mod_sec == GurultuModu::Fixed {
            gurultu.tohum
        } else {
            gurultu
                .tohum
                .wrapping_add((tur_no as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        };
        let mut rng = Rng64::new(tur_tohum);
        let mut adimlar = Vec::with_capacity(egitim.len() * 3 / 2);
        if gurultu.eklemeli_mi() {
            for idx in 0..egitim.len() {
                if gurultu.temiz >= 1.0 - 1e-9 || rng.next_f64() < gurultu.temiz {
                    adimlar.push(EgitimAdimi::Temiz(idx));
                }
                if gurultu.karma50 > 0.0 && rng.next_f64() < gurultu.karma50 {
                    let maske_tohum = rng.next_u64();
                    adimlar.push(EgitimAdimi::Karma50(idx, maske_tohum));
                }
                if gurultu.ascii100 > 0.0 && rng.next_f64() < gurultu.ascii100 {
                    adimlar.push(EgitimAdimi::TamAscii(idx));
                }
            }
        } else {
            let esik_temiz = gurultu.temiz;
            let esik_karma = gurultu.temiz + gurultu.karma50;
            for idx in 0..egitim.len() {
                let u = rng.next_f64();
                if u < esik_temiz {
                    adimlar.push(EgitimAdimi::Temiz(idx));
                } else if u < esik_karma {
                    let maske_tohum = rng.next_u64();
                    adimlar.push(EgitimAdimi::Karma50(idx, maske_tohum));
                } else {
                    adimlar.push(EgitimAdimi::TamAscii(idx));
                }
            }
        }
        adimlar
    };

    for tur in 0..turlar {
        if v3_hizli_egitim && gurultu.aktif() {
            let mut adimlar = adim_listesi_kur(tur);
            for i in (1..adimlar.len()).rev() {
                tohum = tohum
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                adimlar.swap(i, (tohum >> 33) as usize % (i + 1));
            }
            let delta_aktif = gurultu.delta != 0.0;
            let (mut n_temiz, mut n_karma, mut n_ascii) = (0usize, 0usize, 0usize);
            for adim in adimlar {
                match adim {
                    EgitimAdimi::Temiz(idx) => {
                        n_temiz += 1;
                        let o = egitim[idx];
                        v3_algilayici_adim(
                            &o.kelimeler,
                            &o.adaylar,
                            None,
                            None,
                            &o.tam_uyum,
                            &temiz_altin_var[idx],
                            o.alan,
                            &mut e,
                            &mut alanlar,
                            alan_ac,
                        );
                    }
                    EgitimAdimi::Karma50(idx, maske_tohum) => {
                        n_karma += 1;
                        let o = egitim[idx];
                        if gurultu.mod_sec == GurultuModu::Fixed {
                            let go = sabit_karma_onbellek[idx].get_or_insert_with(|| {
                                let mut mrng = Rng64::new(maske_tohum);
                                let (go, ta, ea) =
                                    gurultulu_ornek_kur(o, 0.50, &mut mrng, gurultu.delta, &c);
                                temiz_altin_top += ta;
                                eslesen_altin_top += ea;
                                go
                            });
                            let ek = delta_aktif.then_some(go.aday_ek_puan.as_slice());
                            v3_algilayici_adim(
                                &go.kelimeler,
                                &go.adaylar,
                                Some(&go.aday_w_w3),
                                ek,
                                &go.tam_uyum,
                                &go.altin_var,
                                go.alan,
                                &mut e,
                                &mut alanlar,
                                alan_ac,
                            );
                        } else {
                            let mut mrng = Rng64::new(maske_tohum);
                            let (go, ta, ea) =
                                gurultulu_ornek_kur(o, 0.50, &mut mrng, gurultu.delta, &c);
                            temiz_altin_top += ta;
                            eslesen_altin_top += ea;
                            let ek = delta_aktif.then_some(go.aday_ek_puan.as_slice());
                            v3_algilayici_adim(
                                &go.kelimeler,
                                &go.adaylar,
                                Some(&go.aday_w_w3),
                                ek,
                                &go.tam_uyum,
                                &go.altin_var,
                                go.alan,
                                &mut e,
                                &mut alanlar,
                                alan_ac,
                            );
                        }
                    }
                    EgitimAdimi::TamAscii(idx) => {
                        n_ascii += 1;
                        let o = egitim[idx];
                        let go = ascii_onbellek[idx].get_or_insert_with(|| {
                            let mut dummy = Rng64::new(0);
                            let (go, ta, ea) =
                                gurultulu_ornek_kur(o, 1.0, &mut dummy, gurultu.delta, &c);
                            temiz_altin_top += ta;
                            eslesen_altin_top += ea;
                            go
                        });
                        let ek = delta_aktif.then_some(go.aday_ek_puan.as_slice());
                        v3_algilayici_adim(
                            &go.kelimeler,
                            &go.adaylar,
                            Some(&go.aday_w_w3),
                            ek,
                            &go.tam_uyum,
                            &go.altin_var,
                            go.alan,
                            &mut e,
                            &mut alanlar,
                            alan_ac,
                        );
                    }
                }
            }
            if tur == 0 {
                eprintln!(
                    "  tur 0 örnek dağılımı: temiz={n_temiz} · karma50={n_karma} · ascii100={n_ascii} (toplam {}) · gürültülü altın eşleşme: {eslesen_altin_top}/{temiz_altin_top} ({:.3}%)",
                    n_temiz + n_karma + n_ascii,
                    100.0 * eslesen_altin_top as f64 / temiz_altin_top.max(1) as f64
                );
            }
        } else if ud_mod && gurultu.aktif() {
            let mut adimlar = adim_listesi_kur(tur);
            for i in (1..adimlar.len()).rev() {
                tohum = tohum
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                adimlar.swap(i, (tohum >> 33) as usize % (i + 1));
            }
            let delta_aktif = gurultu.delta != 0.0;
            let (mut n_temiz, mut n_karma, mut n_ascii) = (0usize, 0usize, 0usize);
            for adim in adimlar {
                match adim {
                    EgitimAdimi::Temiz(idx) => {
                        n_temiz += 1;
                        let o = egitim[idx];
                        ud_temiz_algilayici_adim(
                            o,
                            viterbi_kip,
                            &mut e,
                            &mut alanlar,
                            alan_ac,
                            &mut f,
                            &mut g,
                        );
                    }
                    EgitimAdimi::Karma50(idx, maske_tohum) => {
                        n_karma += 1;
                        let o = egitim[idx];
                        if gurultu.mod_sec == GurultuModu::Fixed {
                            let go = ud_sabit_karma_onbellek[idx].get_or_insert_with(|| {
                                let mut mrng = Rng64::new(maske_tohum);
                                let (go, ta, ea) = ud_gurultulu_ornek_kur(
                                    o,
                                    0.50,
                                    &mut mrng,
                                    gurultu.delta,
                                    &c,
                                    lex_gorunum,
                                );
                                temiz_altin_top += ta;
                                eslesen_altin_top += ea;
                                go
                            });
                            ud_gurultulu_algilayici_adim(
                                go,
                                viterbi_kip,
                                delta_aktif,
                                &mut e,
                                &mut alanlar,
                                alan_ac,
                                &mut f,
                                &mut g,
                            );
                        } else {
                            let mut mrng = Rng64::new(maske_tohum);
                            let (go, ta, ea) = ud_gurultulu_ornek_kur(
                                o,
                                0.50,
                                &mut mrng,
                                gurultu.delta,
                                &c,
                                lex_gorunum,
                            );
                            temiz_altin_top += ta;
                            eslesen_altin_top += ea;
                            ud_gurultulu_algilayici_adim(
                                &go,
                                viterbi_kip,
                                delta_aktif,
                                &mut e,
                                &mut alanlar,
                                alan_ac,
                                &mut f,
                                &mut g,
                            );
                        }
                    }
                    EgitimAdimi::TamAscii(idx) => {
                        n_ascii += 1;
                        let o = egitim[idx];
                        let go = ud_ascii_onbellek[idx].get_or_insert_with(|| {
                            let mut dummy = Rng64::new(0);
                            let (go, ta, ea) = ud_gurultulu_ornek_kur(
                                o,
                                1.0,
                                &mut dummy,
                                gurultu.delta,
                                &c,
                                lex_gorunum,
                            );
                            temiz_altin_top += ta;
                            eslesen_altin_top += ea;
                            go
                        });
                        ud_gurultulu_algilayici_adim(
                            go,
                            viterbi_kip,
                            delta_aktif,
                            &mut e,
                            &mut alanlar,
                            alan_ac,
                            &mut f,
                            &mut g,
                        );
                    }
                }
            }
            if tur == 0 {
                eprintln!(
                    "  tur 0 UD örnek dağılımı: temiz={n_temiz} · karma50={n_karma} · ascii100={n_ascii} (toplam {}) · gürültülü altın eşleşme: {eslesen_altin_top}/{temiz_altin_top} ({:.3}%)",
                    n_temiz + n_karma + n_ascii,
                    100.0 * eslesen_altin_top as f64 / temiz_altin_top.max(1) as f64
                );
            }
        } else {
            // Deterministik karıştırma (LCG + Fisher-Yates).
            for i in (1..egitim.len()).rev() {
                tohum = tohum
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let j = (tohum >> 33) as usize % (i + 1);
                sira_dizin.swap(i, j);
            }
            if v3_hizli_egitim {
                for &orig_idx in &sira_dizin {
                    let o = egitim[orig_idx];
                    v3_algilayici_adim(
                        &o.kelimeler,
                        &o.adaylar,
                        None,
                        None,
                        &o.tam_uyum,
                        &temiz_altin_var[orig_idx],
                        o.alan,
                        &mut e,
                        &mut alanlar,
                        alan_ac,
                    );
                }
            } else {
                for &orig_idx in &sira_dizin {
                    let o = egitim[orig_idx];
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
                            let en_filtre =
                                |ad: &[Analiz], maske: Option<&[bool]>, f: &mut Vec<u64>| {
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
            }
        }
        let m = e.model();
        let r = olc(&m, &gelistirme);
        let (aktif_kok, aktif_tam) = if viterbi_kip {
            (r.viterbi_kok, r.viterbi_tam)
        } else {
            (r.acgozlu_kok, r.acgozlu_tam)
        };
        let olcut = if ud_mod && cli_ud_feats.is_some() {
            eprintln!(
                "tur {tur}: geliştirme lemma ilk %{:.2} · açgözlü %{:.2} · viterbi %{:.2} | tam ilk %{:.2} · açgözlü %{:.2} · viterbi %{:.2} · tavan %{:.2} · {} özellik",
                r.ilk_kok,
                r.acgozlu_kok,
                r.viterbi_kok,
                r.ilk_tam,
                r.acgozlu_tam,
                r.viterbi_tam,
                r.tavan,
                m.agirlik.len()
            );
            aktif_kok + aktif_tam
        } else if ud_mod {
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
            en_iyi_tur = tur;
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
    if ud_mod && cli_ud_feats.is_some() {
        eprintln!(
            "eşik {esik} (en iyi tur {en_iyi_tur}): {} özellik, geliştirme lemma açg %{:.2} · vit %{:.2} | tam açg %{:.2} · vit %{:.2}",
            m.agirlik.len(),
            gr.acgozlu_kok,
            gr.viterbi_kok,
            gr.acgozlu_tam,
            gr.viterbi_tam
        );
    } else if ud_mod {
        eprintln!(
            "eşik {esik} (en iyi tur {en_iyi_tur}): {} özellik, geliştirme açg %{:.2} · vit %{:.2}",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn karistirma_tohumu_varsayilan_ve_ozel() {
        assert_eq!(karistirma_tohumu_coz(None), 7);
        assert_eq!(karistirma_tohumu_coz(Some("")), 7);
        assert_eq!(karistirma_tohumu_coz(Some("  ")), 7);
        assert_eq!(karistirma_tohumu_coz(Some("7")), 7);
        assert_eq!(karistirma_tohumu_coz(Some("19")), 19);
    }

    #[test]
    #[should_panic(expected = "KARISTIRMA_TOHUM")]
    fn karistirma_tohumu_gecersiz_panikler() {
        let _ = karistirma_tohumu_coz(Some("degil"));
    }
}
