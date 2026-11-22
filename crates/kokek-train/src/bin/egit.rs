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

use kokek_core::disambig::{Cumle, Egitici, Model, OzellikFn, ozellikler, ozellikler_lemma};
use kokek_core::tr::{Analiz, AnalizTrExt, Cozumleyici, CozumleyiciTrExt, Tur, ZamirTur};
use std::collections::HashMap;

thread_local! {
    /// Lemma adaylarıyla çalış (UD lemma modeli); yoksa kök/çözümleme adayları.
    static LEMMA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn ozellik_fn() -> OzellikFn {
    if LEMMA.with(|l| l.get()) {
        ozellikler_lemma
    } else {
        ozellikler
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

fn olc(m: &Model, ornekler: &[&Ornek]) -> Olcum {
    let lemma_kip = LEMMA.with(|l| l.get());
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
        } else {
            c.baglam_kur(&o.adaylar);
            let a = m.sec_acgozlu(&c, &o.adaylar);
            let v = m.sec_viterbi(&c, &o.adaylar);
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

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let turlar = 8;
    let c = Cozumleyici::new();
    // UD lemma modeli: `egit ud egitim1,egitim2 gelistirme1,gelistirme2 [tur]` (test yok, UD ile ölç).
    let ud_mod = a[1] == "ud";
    LEMMA.with(|l| l.set(ud_mod));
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
            } else {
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
    if !test.is_empty() {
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
                        cu.baglam_kur(&x.adaylar);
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
