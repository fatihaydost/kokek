//! Altın veriye karşı ölçüm:
//! - Üç sütunlu TSV (`kelime\tkök\tek+ek`): `cargo run --release -p kokek-train --features ud --bin olc -- veri/altin-0.20.1/isim.tsv`
//! - TrMor2018 (`<DOC` belge bölmesi `b % 10 == 9` test kümesi; `BOLME=cumle` ile `i % 10 == 9`):
//!   `cargo run --release -p kokek-train --features ud --bin olc -- veri/trmor/trmor2018.train`
//! - UD CoNLL-U (`cumle_lemma` ve `cumle` kök doğruluğu):
//!   `cargo run --release -p kokek-train --features ud --bin olc -- veri/ud/BOUN-test.conllu`

use kokek_core::phonology::{kucult, sapkasiz};
use kokek_core::tr::{Analiz, AnalizTrExt, Cozumleyici, CozumleyiciTrExt, Tur, ZamirTur};
use std::time::Instant;

struct Altin {
    kok: String,
    tur: Option<Tur>,
    ekler: Vec<&'static str>,
}

fn norm(k: &str) -> String {
    sapkasiz(&kucult(k))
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

fn dogru_kok_str(aday_kok: &str, altin: &str) -> bool {
    let k = norm(aday_kok);
    k == altin || (k.ends_with("mak") || k.ends_with("mek")) && k[..k.len() - 3] == *altin
}

fn dogru_kok(a: &Analiz, altin: &str) -> bool {
    dogru_kok_str(&a.root, altin)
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

/// `examples/egit.rs` ile birebir aynı Oflazer tam çözümleme uyum puanı.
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

/// Kök + sözcük türü + tüm ek zincirinin sıkı (LCS yedeksiz) tam eşleşmesi.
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

fn olc_trmor(yol: &str, c: &Cozumleyici) {
    assert!(
        !yol.to_ascii_lowercase().contains("handtagged"),
        "handtagged alt kümesi kullanılamaz: {yol}"
    );
    let metin = std::fs::read_to_string(yol).expect("dosya okunamadı");
    let cumle_bolme = std::env::var("BOLME").is_ok_and(|s| s == "cumle");
    let mut cumleler: Vec<(usize, Vec<String>, Vec<Option<Altin>>)> = Vec::new();
    let (mut kelimeler, mut altin) = (Vec::new(), Vec::new());
    let (mut belge_say, mut aktif_belge) = (0usize, 0usize);
    for s in metin.lines() {
        if s.starts_with("<CORPUS") || s.starts_with("<DOC") {
            assert!(
                !s.to_ascii_lowercase().contains("handtagged"),
                "handtagged alt kümesi kullanılamaz: {s}"
            );
            if s.starts_with("<DOC") {
                aktif_belge = belge_say;
                belge_say += 1;
            }
        } else if s.starts_with("<S ") {
            kelimeler.clear();
            altin.clear();
        } else if s.starts_with("</S>") {
            if !kelimeler.is_empty() {
                cumleler.push((
                    aktif_belge,
                    std::mem::take(&mut kelimeler),
                    std::mem::take(&mut altin),
                ));
            }
        } else if !s.starts_with('<') {
            let p: Vec<&str> = s.split('\t').collect();
            kelimeler.push(p[0].to_string());
            let parsed = (harf_mi(p[0]) && p.len() > 1).then(|| altin_coz(p[1]));
            altin.push(parsed);
        }
    }
    let mut test_cumleleri = Vec::new();
    for (sira, (belge, kel, alt)) in cumleler.iter().enumerate() {
        let anahtar = if cumle_bolme { sira } else { *belge };
        if anahtar % 10 == 9 {
            test_cumleleri.push((*belge, sira, kel, alt));
        }
    }
    let t_vit = Instant::now();
    let vit_sonuclar: Vec<Vec<Option<Analiz>>> = test_cumleleri
        .iter()
        .map(|(_, _, kel, _)| {
            let ham: Vec<&str> = kel.iter().map(String::as_str).collect();
            c.cumle(&ham)
        })
        .collect();
    let sure_vit = t_vit.elapsed();

    #[cfg(feature = "ud")]
    let lemma_model =
        kokek_core::disambig::Model::baytlardan(include_bytes!("../../../../data/lemma.bin"));

    let (mut n, mut ilk_kok, mut acg_kok, mut vit_kok, mut tavan_kok) = (0usize, 0, 0, 0, 0);
    let (mut ilk_tam, mut acg_tam, mut vit_tam, mut tavan_tam) = (0usize, 0, 0, 0);
    let (mut ilk_siki, mut acg_siki, mut vit_siki, mut tavan_siki) = (0usize, 0, 0, 0);
    #[cfg(feature = "ud")]
    let (mut ud_lem_kok, mut ud_derin_kok, mut ud_cozumle_kok) = (0usize, 0usize, 0usize);

    let mut json_vektor_dosya = std::env::var("VEKTOR_CIKTI").ok();
    let mut v_belge: Vec<i32> = Vec::new();
    let mut v_cumle: Vec<i32> = Vec::new();
    let mut v_ilk_kok: Vec<u8> = Vec::new();
    let mut v_acg_kok: Vec<u8> = Vec::new();
    let mut v_vit_kok: Vec<u8> = Vec::new();
    let mut v_ilk_tam: Vec<u8> = Vec::new();
    let mut v_acg_tam: Vec<u8> = Vec::new();
    let mut v_vit_tam: Vec<u8> = Vec::new();
    let mut v_ilk_siki: Vec<u8> = Vec::new();
    let mut v_acg_siki: Vec<u8> = Vec::new();
    let mut v_vit_siki: Vec<u8> = Vec::new();

    for ((belge, sira, kel, alt), sec_vit) in test_cumleleri.iter().zip(&vit_sonuclar) {
        let ham: Vec<&str> = kel.iter().map(String::as_str).collect();
        let sec_acg = c.cumle_acgozlu(&ham);
        #[cfg(feature = "ud")]
        let sec_ud_lem = c.cumle_lemma(&ham);
        #[cfg(feature = "ud")]
        let sec_ud_coz = {
            let ad_c: Vec<Vec<Analiz>> = ham.iter().map(|w| c.cozumle(w)).collect();
            let mut cu = kokek_core::disambig::Cumle::new(&ham);
            cu.turleri_kur(&ad_c);
            let idx = lemma_model.sec_ile(&cu, &ad_c, kokek_core::disambig::ozellikler_lemma);
            ad_c.into_iter()
                .zip(idx)
                .map(|(mut a, s)| s.map(|s| a.swap_remove(s)))
                .collect::<Vec<Option<Analiz>>>()
        };

        for (i, g) in alt.iter().enumerate() {
            let Some(g) = g else { continue };
            n += 1;
            let ad = c.cozumle(&kel[i]);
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
            let sm: Vec<bool> = ad.iter().map(|a| siki_tam_uyum(a, g)).collect();

            let ik = km.first().copied().unwrap_or(false);
            let it = tm.first().copied().unwrap_or(false);
            let is_ = sm.first().copied().unwrap_or(false);

            let idx_acg = sec_acg[i]
                .as_ref()
                .and_then(|sa| ad.iter().position(|x| x == sa));
            let idx_vit = sec_vit[i]
                .as_ref()
                .and_then(|sv| ad.iter().position(|x| x == sv));

            let ak = idx_acg.is_some_and(|k| km[k]);
            let at = idx_acg.is_some_and(|k| tm[k]);
            let as_ = idx_acg.is_some_and(|k| sm[k]);

            let vk = idx_vit.is_some_and(|k| km[k]);
            let vt = idx_vit.is_some_and(|k| tm[k]);
            let vs = idx_vit.is_some_and(|k| sm[k]);

            ilk_kok += usize::from(ik);
            acg_kok += usize::from(ak);
            vit_kok += usize::from(vk);
            tavan_kok += usize::from(km.iter().any(|&x| x));

            ilk_tam += usize::from(it);
            acg_tam += usize::from(at);
            vit_tam += usize::from(vt);
            tavan_tam += usize::from(tm.iter().any(|&x| x));

            ilk_siki += usize::from(is_);
            acg_siki += usize::from(as_);
            vit_siki += usize::from(vs);
            tavan_siki += usize::from(sm.iter().any(|&x| x));

            #[cfg(feature = "ud")]
            {
                if sec_ud_lem[i].as_ref().is_some_and(|a| dogru_kok(a, &g.kok)) {
                    ud_lem_kok += 1;
                }
                if sec_ud_lem[i]
                    .as_ref()
                    .is_some_and(|a| dogru_kok_str(&a.dictionary_form, &g.kok))
                {
                    ud_derin_kok += 1;
                }
                if sec_ud_coz[i].as_ref().is_some_and(|a| dogru_kok(a, &g.kok)) {
                    ud_cozumle_kok += 1;
                }
            }

            if json_vektor_dosya.is_some() {
                v_belge.push(*belge as i32);
                v_cumle.push(*sira as i32);
                v_ilk_kok.push(u8::from(ik));
                v_acg_kok.push(u8::from(ak));
                v_vit_kok.push(u8::from(vk));
                v_ilk_tam.push(u8::from(it));
                v_acg_tam.push(u8::from(at));
                v_vit_tam.push(u8::from(vt));
                v_ilk_siki.push(u8::from(is_));
                v_acg_siki.push(u8::from(as_));
                v_vit_siki.push(u8::from(vs));
            }
        }
    }

    let y = |x: usize| 100.0 * x as f64 / n.max(1) as f64;
    if let Some(cikti_yol) = json_vektor_dosya.take() {
        let dizi = |v: &[u8]| v.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
        let dizi_i = |v: &[i32]| v.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
        let ozet = format!(
            "{{\"cumle_sayisi\":{},\"token_sayisi\":{},\"kok\":{{\"ilk_dogru\":{},\"ilk_yuzde\":{:.2},\"acgozlu_dogru\":{},\"acgozlu_yuzde\":{:.2},\"viterbi_dogru\":{},\"viterbi_yuzde\":{:.2},\"tavan_dogru\":{},\"tavan_yuzde\":{:.2}}},\"tam_uyum\":{{\"ilk_dogru\":{},\"ilk_yuzde\":{:.2},\"acgozlu_dogru\":{},\"acgozlu_yuzde\":{:.2},\"viterbi_dogru\":{},\"viterbi_yuzde\":{:.2},\"tavan_dogru\":{},\"tavan_yuzde\":{:.2}}},\"tam_siki\":{{\"ilk_dogru\":{},\"ilk_yuzde\":{:.2},\"acgozlu_dogru\":{},\"acgozlu_yuzde\":{:.2},\"viterbi_dogru\":{},\"viterbi_yuzde\":{:.2},\"tavan_dogru\":{},\"tavan_yuzde\":{:.2}}}}}",
            test_cumleleri.len(),
            n,
            ilk_kok,
            y(ilk_kok),
            acg_kok,
            y(acg_kok),
            vit_kok,
            y(vit_kok),
            tavan_kok,
            y(tavan_kok),
            ilk_tam,
            y(ilk_tam),
            acg_tam,
            y(acg_tam),
            vit_tam,
            y(vit_tam),
            tavan_tam,
            y(tavan_tam),
            ilk_siki,
            y(ilk_siki),
            acg_siki,
            y(acg_siki),
            vit_siki,
            y(vit_siki),
            tavan_siki,
            y(tavan_siki),
        );
        let icerik = format!(
            "{{\"ozet\":{},\"belge_id\":[{}],\"cumle_id\":[{}],\"ilk_kok\":[{}],\"acgozlu_kok\":[{}],\"viterbi_kok\":[{}],\"ilk_tam\":[{}],\"acgozlu_tam\":[{}],\"viterbi_tam\":[{}],\"ilk_siki\":[{}],\"acgozlu_siki\":[{}],\"viterbi_siki\":[{}]}}\n",
            ozet,
            dizi_i(&v_belge),
            dizi_i(&v_cumle),
            dizi(&v_ilk_kok),
            dizi(&v_acg_kok),
            dizi(&v_vit_kok),
            dizi(&v_ilk_tam),
            dizi(&v_acg_tam),
            dizi(&v_vit_tam),
            dizi(&v_ilk_siki),
            dizi(&v_acg_siki),
            dizi(&v_vit_siki),
        );
        std::fs::write(cikti_yol, icerik).expect("vektör dosyası yazılamadı");
    }
    println!(
        "TrMor2018 test ({}) · {} cümle · {} kelime",
        if cumle_bolme {
            "cümle i%10==9"
        } else {
            "belge <DOC %10==9"
        },
        test_cumleleri.len(),
        n
    );
    println!(
        "kök doğruluğu: ilk %{:.2} · açgözlü %{:.2} · viterbi %{:.2} · tavan %{:.2} ({:.0} kelime/sn)",
        y(ilk_kok),
        y(acg_kok),
        y(vit_kok),
        y(tavan_kok),
        n as f64 / sure_vit.as_secs_f64()
    );
    println!(
        "tam analiz doğruluğu (uyum): ilk %{:.2} · açgözlü %{:.2} · viterbi %{:.2} · tavan %{:.2}",
        y(ilk_tam),
        y(acg_tam),
        y(vit_tam),
        y(tavan_tam)
    );
    println!(
        "tam analiz doğruluğu (sıkı): ilk %{:.2} · açgözlü %{:.2} · viterbi %{:.2} · tavan %{:.2}",
        y(ilk_siki),
        y(acg_siki),
        y(vit_siki),
        y(tavan_siki)
    );
    #[cfg(feature = "ud")]
    println!(
        "UD sıfır-atış kök: cumle_lemma %{:.2} · cumle_lemma(derin) %{:.2} · lemma_model(cozumle) %{:.2}",
        y(ud_lem_kok),
        y(ud_derin_kok),
        y(ud_cozumle_kok)
    );
}

#[cfg(feature = "ud")]
fn olc_ud(yollar: &str, c: &Cozumleyici) {
    for yol in yollar.split(',') {
        let metin = std::fs::read_to_string(yol).expect("UD dosyası okunamadı");
        let (mut n, mut dogru_kok_say, mut dogru_lemma_say) = (0usize, 0usize, 0usize);
        let t1 = Instant::now();
        for blok in metin.split("\n\n") {
            let (mut kel, mut alt): (Vec<String>, Vec<Option<String>>) = (Vec::new(), Vec::new());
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
                    kel.push(p[1].to_string());
                    alt.push(None);
                    continue;
                }
                let Ok(no) = p[0].parse::<usize>() else {
                    continue;
                };
                if bekleyen == Some(no) {
                    let son = alt.len() - 1;
                    alt[son] = harf_mi(&kel[son]).then(|| norm(p[2]));
                    bekleyen = None;
                    continue;
                }
                if no <= atla_son {
                    continue;
                }
                kel.push(p[1].to_string());
                alt.push(harf_mi(p[1]).then(|| norm(p[2])));
            }
            if kel.is_empty() {
                continue;
            }
            let ham: Vec<&str> = kel.iter().map(String::as_str).collect();
            let sec_kok = c.cumle(&ham);
            let sec_lem = c.cumle_lemma(&ham);
            for (i, g) in alt.iter().enumerate() {
                let Some(g) = g else { continue };
                n += 1;
                if sec_kok[i].as_ref().is_some_and(|a| dogru_kok(a, g)) {
                    dogru_kok_say += 1;
                }
                if sec_lem[i].as_ref().is_some_and(|a| dogru_kok(a, g)) {
                    dogru_lemma_say += 1;
                }
            }
        }
        let sure = t1.elapsed();
        let y = |x: usize| 100.0 * x as f64 / n.max(1) as f64;
        println!(
            "{yol}: lemma %{:.2} · kök %{:.2} ({n} kelime, {:.0} kelime/sn)",
            y(dogru_lemma_say),
            y(dogru_kok_say),
            n as f64 / sure.as_secs_f64()
        );
    }
}

#[cfg(not(feature = "ud"))]
fn olc_ud(_yollar: &str, _c: &Cozumleyici) {
    panic!("UD ölçümü için `ud` özelliği açık olmalıdır");
}

fn main() {
    let yol = std::env::args()
        .nth(1)
        .expect("kullanım: olc <dosya.tsv | trmor2018.train | dosya.conllu>");
    let t0 = Instant::now();
    let c = Cozumleyici::new();
    let yukleme = t0.elapsed();
    if yol.ends_with(".conllu") {
        olc_ud(&yol, &c);
        return;
    }
    let metin = std::fs::read_to_string(&yol).expect("dosya okunamadı");
    if metin.trim_start().starts_with('<') {
        olc_trmor(&yol, &c);
        return;
    }
    let (mut n, mut kapsam, mut dogru) = (0usize, 0usize, 0usize);
    let mut kacan: Vec<String> = Vec::new();
    let t1 = Instant::now();
    for satir in metin.lines() {
        let f: Vec<&str> = satir.split('\t').collect();
        if f.len() < 3 {
            continue;
        }
        n += 1;
        let altin = format!("{}+{}", f[1], f[2]);
        let analizler = c.cozumle(f[0]);
        if !analizler.is_empty() {
            kapsam += 1;
        }
        if analizler.iter().any(|a| a.bolutleme() == altin) {
            dogru += 1;
        } else if kacan.len() < 25 {
            let bulunan: Vec<String> = analizler.iter().map(|a| a.bolutleme()).collect();
            kacan.push(format!("{}\taltın={}\tbulunan={:?}", f[0], altin, bulunan));
        }
    }
    let sure = t1.elapsed();
    let yuzde = |x: usize| 100.0 * x as f64 / n.max(1) as f64;
    println!(
        "kök sayısı: {}  (yükleme {:.0} ms)",
        c.kok_sayisi(),
        yukleme.as_secs_f64() * 1e3
    );
    println!("satır: {n}");
    println!("kapsam: {kapsam} (%{:.1})", yuzde(kapsam));
    println!("birebir bölütleme: {dogru} (%{:.1})", yuzde(dogru));
    println!("hız: {:.0} kelime/sn", n as f64 / sure.as_secs_f64());
    for k in &kacan {
        eprintln!("{k}");
    }
}
