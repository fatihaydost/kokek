//! 5-tohum karar kararlılığı (`#06 tk4-seeds`) toplu değerlendirme aracı (`tohum_olc`).
//!
//! Her tohumda Rust yeniden derlemesi yapmadan, harici `.kkm1` ağırlıklarını
//! `AnalyzerBuilder::{with_analysis_model_bytes, with_lemma_model_bytes, with_upos_model_bytes}`
//! kamusal API'siyle yükleyip şu üç katmanda token-düzeyi 0/1 doğruluk vektörleri üretir:
//! 1. `TrMor2018 <DOC>` test (`doc_id % 10 == 9`, `32.784` harf tokenı):
//!    - `default` Strict (`kok`, `tam_uyum`, `tam_siki`) ve `+Flex` `%0`/`%50`/`%100` (`kok`)
//!    - `UD` Havuz-1 (`kokek-ud-kok`) Strict (`kok`, `tam_uyum`, `tam_siki`)
//!    - `UD` `disambiguate_full` (`Reading.lemma`) Strict (`kok`, `tam_uyum`, `tam_siki`)
//!    - `UD +Flex` (`zs_esnek`, tek geçişli) `%0`/`%50`/`%100` (`kok`)
//!    - `default+UD` `disambiguate_full` `+Flex` `%0`/`%50`/`%100` (`kok`)
//! 2. `UD 2.18` 4 yerleşik test kümesi (`BOUN`, `Kenet`, `Penn`, OOD `IMST`):
//!    - `disambiguate_full` Strict: lemma, `Reading.upos`, `lemma ∧ UPOS_coarse`,
//!      Şema A & Şema B üçlüleri (hem `Reading.lemma` kaba POS hem `Reading.upos`),
//!      ve `Reading.upos` ↔ `Reading.lemma` kaba POS çelişme oranı
//!    - OOD `IMST` `%0`/`%50`/`%100` `+Flex`: `default+UD` lemma (`disambiguate_full`),
//!      `UD +Flex` lemma (`zs_esnek`), `default +Flex` kök (`disambiguate`)
//! 3. `#Turki$hTweets` (`2.000` tweet): kamusal `Analyzer::restore_diacritics` çıktısı.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use kokek_core::disambig::{Cumle, LEMMA_SCHEMA_HASH, ModelKind, QuantizedModel, ozellikler_lemma};
use kokek_core::lexicon::{CompiledLexicon, LexiconView};
use kokek_core::phonology as ses;
use kokek_core::{Analysis, AnalysisMode, Analyzer, FlexiblePolicy, Pos, PronounKind, UposTag};
use kokek_train::ud_feats_sema::{
    FeatsMap, GozetimSemasi, aday_upos_feats_uyumu, dogru_kok_str, harf_mi, norm, normalize_feats,
    parse_feats, upos_uyumlu_kaba,
};

const DELTA_ASCII: f32 = FlexiblePolicy::DEFAULT.delta;

// ===========================================================================
// TrMor2018 (Oflazer) altın çözümleyici ve puanlayıcı (`olc.rs` ile bit-bit özdeş)
// ===========================================================================

struct TrMorAltin {
    kok: String,
    tur: Option<Pos>,
    ekler: Vec<&'static str>,
}

fn tur_coz(etiket: &str, ozel: bool, parcalar: &[&str]) -> Option<Pos> {
    match etiket {
        "Noun" if ozel => Some(Pos::ProperNoun),
        "Noun" => Some(Pos::Noun),
        "Verb" => Some(Pos::Verb),
        "Adj" => Some(Pos::Adjective),
        "Adverb" => Some(Pos::Adverb),
        "Det" => Some(Pos::Determiner),
        "Conj" => Some(Pos::Conjunction),
        "Postp" => Some(Pos::Postposition),
        "Num" => Some(Pos::Numeral),
        "Ques" => Some(Pos::Question),
        "Interj" => Some(Pos::Interjection),
        "Dup" => Some(Pos::Duplicator),
        "Pron" => {
            if parcalar.contains(&"Pers") {
                Some(Pos::Pronoun(PronounKind::Personal))
            } else if parcalar.contains(&"Demons") {
                Some(Pos::Pronoun(PronounKind::Demonstrative))
            } else if parcalar.contains(&"Reflex") {
                Some(Pos::Pronoun(PronounKind::Reflexive))
            } else if parcalar.contains(&"Ques") {
                Some(Pos::Pronoun(PronounKind::Question))
            } else if parcalar.contains(&"Quant") {
                Some(Pos::Pronoun(PronounKind::Quantifier))
            } else {
                Some(Pos::Pronoun(PronounKind::Other))
            }
        }
        _ => None,
    }
}

fn trmor_altin_coz(tam: &str) -> TrMorAltin {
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
    TrMorAltin { kok, tur, ekler }
}

fn uyum_puani(a: &Analysis, g: &TrMorAltin) -> i32 {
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
        } else if gt == Pos::ProperNoun && a.pos == Pos::Abbreviation {
            p += 18;
        } else if matches!((gt, a.pos), (Pos::Pronoun(_), Pos::Pronoun(_))) {
            p += 8;
        } else if matches!(
            (gt, a.pos),
            (Pos::Noun, Pos::Adjective) | (Pos::Adjective, Pos::Noun)
        ) {
            p += 6;
        } else if matches!(
            (gt, a.pos),
            (Pos::Noun, Pos::ProperNoun) | (Pos::ProperNoun, Pos::Noun)
        ) {
            p += 4;
        }
    }
    p
}

fn siki_tam_uyum(a: &Analysis, g: &TrMorAltin) -> bool {
    if !dogru_kok_str(&a.root, &g.kok) {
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
                || (gt == Pos::ProperNoun && a.pos == Pos::Abbreviation)
                || matches!((gt, a.pos), (Pos::Pronoun(_), Pos::Pronoun(_)))
        }
    }
}

struct TrMorCumle {
    kelimeler: Vec<String>,
    altin: Vec<Option<TrMorAltin>>,
}

fn oku_trmor_doc_test(yol: &str) -> Vec<TrMorCumle> {
    assert!(
        !yol.to_ascii_lowercase().contains("handtagged"),
        "handtagged alt kümesi yasaktır: {yol}"
    );
    let metin = fs::read_to_string(yol).expect("TrMor dosyası okunamadı");
    let mut cumleler: Vec<(usize, TrMorCumle)> = Vec::new();
    let (mut kelimeler, mut altin) = (Vec::new(), Vec::new());
    let (mut belge_say, mut aktif_belge) = (0usize, 0usize);
    for s in metin.lines() {
        if s.starts_with("<CORPUS") || s.starts_with("<DOC") {
            assert!(
                !s.to_ascii_lowercase().contains("handtagged"),
                "handtagged alt kümesi yasaktır: {s}"
            );
            if s.starts_with("<DOC") {
                aktif_belge = belge_say;
                belge_say += 1;
            }
        } else if s.starts_with("<S ") {
            kelimeler = Vec::new();
            altin = Vec::new();
        } else if s.starts_with("</S>") {
            if !kelimeler.is_empty() {
                cumleler.push((
                    aktif_belge,
                    TrMorCumle {
                        kelimeler: std::mem::take(&mut kelimeler),
                        altin: std::mem::take(&mut altin),
                    },
                ));
            }
        } else if !s.starts_with('<') {
            let mut p = s.split('\t');
            let w = p.next().unwrap_or("");
            let a = p.next();
            kelimeler.push(w.to_string());
            altin.push(if harf_mi(w) {
                a.map(trmor_altin_coz)
            } else {
                None
            });
        }
    }
    cumleler
        .into_iter()
        .filter(|(b, _)| b % 10 == 9)
        .map(|(_, c)| c)
        .collect()
}

fn oku_tsv_cumleler(yol: &str) -> Vec<Vec<String>> {
    let metin = fs::read_to_string(yol).expect("TSV okunamadı");
    metin
        .lines()
        .map(|s| {
            if s.is_empty() {
                Vec::new()
            } else {
                s.split('\t').map(String::from).collect()
            }
        })
        .collect()
}

// ===========================================================================
// Sıfır-atış `UD +Flex` (`zs_esnek`, `flex_ablasyon.rs` tek geçişli ile birebir)
// ===========================================================================

fn turkce_harf_mi(c: char) -> bool {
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
}

fn ascii_katlanabilir_mi(k: &str) -> bool {
    k.bytes().any(|b| {
        matches!(
            b.to_ascii_lowercase(),
            b'c' | b'g' | b'i' | b'o' | b's' | b'u'
        )
    })
}

fn kesme_mi(c: char) -> bool {
    matches!(c, '\'' | '’')
}

fn turkce_buyut_harf(c: char) -> char {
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

fn analiz_yuzeyi(lex: LexiconView<'_>, kelime: &str, a: &Analysis) -> String {
    let harfler: Vec<char> = kelime.chars().collect();
    let kesme_konumu = harfler.iter().position(|&c| kesme_mi(c));
    let noktali_kisaltma = kesme_konumu.is_some_and(|k| {
        harfler[..k].contains(&'.') && harfler[..k].iter().any(|c| c.is_alphabetic())
    });
    let atla = |i: usize, c: char| -> bool {
        if kesme_mi(c) {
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
                _ => ses::sapkasiz_harf(c.to_lowercase().next().unwrap_or(c)),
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
        .map(ses::unlu_mu);
    let bas_ascii = ses::ascii_katla(bas);
    let mut govde_yuzey: Option<&str> = None;
    lex.for_each_ascii_stem_filtered(
        &bas_ascii,
        |y| ses::esnek_uyumlu(bas, y),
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
            turkce_buyut_harf(tc)
        } else {
            tc
        });
    }
    if tr_harfler.next().is_some() {
        return kelime.to_string();
    }
    cikti
}

fn cogunluk_yuzeyi(yuzeyler: &[String], adaylar: &[Analysis], kelime: &str) -> String {
    let mut sayac: Vec<(String, usize, usize)> = Vec::new();
    for (y, a) in yuzeyler.iter().zip(adaylar) {
        let e = a.morphemes.len();
        if let Some(g) = sayac.iter_mut().find(|(m, _, _)| m == y) {
            g.1 += 1;
            g.2 = g.2.min(e);
        } else {
            sayac.push((y.clone(), 1, e));
        }
    }
    sayac
        .into_iter()
        .max_by_key(|(_, adet, en_az)| (*adet, std::cmp::Reverse(*en_az)))
        .map_or_else(|| kelime.to_string(), |(y, _, _)| y)
}

fn zs_sec(
    model: &QuantizedModel,
    yuzeyler: &[String],
    havuz: &[Vec<Analysis>],
    aday_yuzey: &[Vec<String>],
    onarildi: &[bool],
    ek: &[Vec<f32>],
) -> Vec<Option<usize>> {
    let ortak: Vec<&str> = yuzeyler.iter().map(String::as_str).collect();
    let mut cu = Cumle::new(&ortak);
    cu.turleri_kur(havuz);
    let mut secim: Vec<Option<usize>> = Vec::with_capacity(havuz.len());
    let mut f = Vec::new();
    for (i, adaylar) in havuz.iter().enumerate() {
        if adaylar.is_empty() {
            secim.push(None);
            continue;
        }
        if adaylar.len() == 1 {
            secim.push(Some(0));
            continue;
        }
        let onceki = i
            .checked_sub(1)
            .and_then(|j| secim[j].map(|s| &havuz[j][s]));
        let mut en: Option<(usize, f32)> = None;
        for (k, a) in adaylar.iter().enumerate() {
            let s = if onarildi[i] && aday_yuzey[i][k] != yuzeyler[i] {
                let mut yz = ortak.clone();
                yz[i] = aday_yuzey[i][k].as_str();
                let mut cu_k = Cumle::new(&yz);
                cu_k.turleri_kur(havuz);
                ozellikler_lemma(&cu_k, i, a, onceki, &mut f);
                model.skor(&f)
            } else {
                ozellikler_lemma(&cu, i, a, onceki, &mut f);
                model.skor(&f)
            } + ek[i][k];
            if en.is_none_or(|(_, e)| s > e) {
                en = Some((k, s));
            }
        }
        secim.push(en.map(|(k, _)| k));
    }
    secim
}

fn zs_esnek(
    c_strict: &Analyzer,
    c_flex: &Analyzer,
    lex: LexiconView<'_>,
    lemma_model: &QuantizedModel,
    w: &[&str],
    lemma_kipi: bool,
) -> Vec<String> {
    let turkce_harfli = w.iter().any(|x| x.chars().any(turkce_harf_mi));
    let havuz: Vec<Vec<Analysis>> = c_flex
        .disambiguate_detailed(w)
        .into_iter()
        .map(|(_, a)| a)
        .collect();
    let n = w.len();
    let mut onarildi = vec![false; n];
    let mut aday_yuzey: Vec<Vec<String>> = Vec::with_capacity(n);
    let mut ek: Vec<Vec<f32>> = Vec::with_capacity(n);
    let mut yuzeyler: Vec<String> = Vec::with_capacity(n);
    for i in 0..n {
        let normal = c_strict.analyze(w[i]);
        let p = &havuz[i];
        onarildi[i] = if turkce_harfli {
            *p != normal
        } else {
            ascii_katlanabilir_mi(w[i]) && !p.is_empty()
        };
        let ay: Vec<String> = if onarildi[i] {
            p.iter().map(|a| analiz_yuzeyi(lex, w[i], a)).collect()
        } else {
            vec![w[i].to_string(); p.len()]
        };
        let birlesik = !normal.is_empty()
            && normal.iter().all(|a| p.contains(a))
            && (!turkce_harfli || p.len() > normal.len());
        let e: Vec<f32> = if onarildi[i] && (!turkce_harfli || birlesik) {
            p.iter()
                .zip(&ay)
                .map(|(a, y)| {
                    if normal.contains(a) || y == w[i] {
                        DELTA_ASCII
                    } else {
                        0.0
                    }
                })
                .collect()
        } else {
            vec![0.0; p.len()]
        };
        yuzeyler.push(if onarildi[i] && !birlesik {
            cogunluk_yuzeyi(&ay, p, w[i])
        } else {
            w[i].to_string()
        });
        aday_yuzey.push(ay);
        ek.push(e);
    }
    let secim = zs_sec(lemma_model, &yuzeyler, &havuz, &aday_yuzey, &onarildi, &ek);
    for i in 0..n {
        if let (true, Some(s)) = (onarildi[i], secim[i])
            && aday_yuzey[i][s] != yuzeyler[i]
        {
            yuzeyler[i] = aday_yuzey[i][s].clone();
        }
    }
    if lemma_kipi {
        let y: Vec<&str> = yuzeyler.iter().map(String::as_str).collect();
        c_strict
            .disambiguate_lemma(&y)
            .into_iter()
            .map(|o| o.map(|a| a.root).unwrap_or_default())
            .collect()
    } else {
        havuz
            .iter()
            .zip(&secim)
            .map(|(p, s)| s.map(|s| p[s].root.clone()).unwrap_or_default())
            .collect()
    }
}

// ===========================================================================
// UD 2.18 CoNLL-U okuyucu (`ud_noral_olc.py` ile bit-bit aynı MWT çökertme)
// ===========================================================================

struct UdAltin {
    lemma_norm: String,
    upos: Option<UposTag>,
    feats_raw: FeatsMap,
}

struct UdTok {
    surface: String,
    upos_raw: String,
    altin: Option<UdAltin>,
}

fn oku_ud_conllu(yol: &Path) -> Vec<Vec<UdTok>> {
    let metin = fs::read_to_string(yol).expect("CoNLL-U okunamadı");
    let mut cumleler = Vec::new();
    for blok in metin.split("\n\n") {
        let mut toklar: Vec<UdTok> = Vec::new();
        let mut atla_son = 0usize;
        let mut bekleyen: Option<usize> = None;
        for s in blok
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let p: Vec<&str> = s.split('\t').collect();
            if p.len() < 6 {
                continue;
            }
            if let Some((x, y)) = p[0].split_once('-') {
                atla_son = y.parse().expect("MWT bitiş");
                bekleyen = Some(x.parse().expect("MWT başlangıç"));
                toklar.push(UdTok {
                    surface: p[1].to_string(),
                    upos_raw: "X".to_string(),
                    altin: None,
                });
                continue;
            }
            let Ok(no) = p[0].parse::<usize>() else {
                continue;
            };
            if bekleyen == Some(no) {
                let son = toklar.len() - 1;
                toklar[son].upos_raw = p[3].to_string();
                let ln = norm(p[2]);
                if harf_mi(&toklar[son].surface) && !ln.is_empty() {
                    toklar[son].altin = Some(UdAltin {
                        lemma_norm: ln,
                        upos: UposTag::parse(p[3]),
                        feats_raw: parse_feats(p[5]),
                    });
                }
                bekleyen = None;
                continue;
            }
            if no <= atla_son {
                continue;
            }
            let ln = norm(p[2]);
            let altin = (harf_mi(p[1]) && !ln.is_empty()).then(|| UdAltin {
                lemma_norm: ln,
                upos: UposTag::parse(p[3]),
                feats_raw: parse_feats(p[5]),
            });
            toklar.push(UdTok {
                surface: p[1].to_string(),
                upos_raw: p[3].to_string(),
                altin,
            });
        }
        if !toklar.is_empty() {
            cumleler.push(toklar);
        }
    }
    cumleler
}

fn bits_to_str(v: &[u8]) -> String {
    let mut s = String::with_capacity(v.len());
    for &b in v {
        s.push(if b != 0 { '1' } else { '0' });
    }
    s
}

fn dogru_kok_nonempty(aday_kok: &str, altin: &str) -> bool {
    !aday_kok.is_empty() && dogru_kok_str(aday_kok, altin)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut secim_yol: Option<String> = None;
    let mut lemma_yol: Option<String> = None;
    let mut upos_yol: Option<String> = None;
    let mut trmor_yol: Option<String> = None;
    let mut trmor_50_yol: Option<String> = None;
    let mut trmor_100_yol: Option<String> = None;
    let mut ud_dir: Option<String> = None;
    let mut imst_50_yol: Option<String> = None;
    let mut imst_100_yol: Option<String> = None;
    let mut tweets_in: Option<String> = None;
    let mut tweets_out: Option<String> = None;
    let mut out_yol: Option<String> = None;

    let mut i = 1usize;
    while i < args.len() {
        let flag = args[i].as_str();
        let mut next = || -> String {
            i += 1;
            args.get(i)
                .unwrap_or_else(|| panic!("{flag} değer bekliyor"))
                .clone()
        };
        match flag {
            "--secim-kkm1" => secim_yol = Some(next()),
            "--lemma-kkm1" => lemma_yol = Some(next()),
            "--upos-kkm1" => upos_yol = Some(next()),
            "--trmor" => trmor_yol = Some(next()),
            "--trmor-50" => trmor_50_yol = Some(next()),
            "--trmor-100" => trmor_100_yol = Some(next()),
            "--ud-dir" => ud_dir = Some(next()),
            "--imst-50" => imst_50_yol = Some(next()),
            "--imst-100" => imst_100_yol = Some(next()),
            "--tweets-in" => tweets_in = Some(next()),
            "--tweets-out" => tweets_out = Some(next()),
            "--out" => out_yol = Some(next()),
            other => panic!("bilinmeyen bayrak: {other}"),
        }
        i += 1;
    }

    let secim_bytes = fs::read(secim_yol.expect("--secim-kkm1 gerekli")).expect("secim.kkm1");
    let lemma_bytes = fs::read(lemma_yol.expect("--lemma-kkm1 gerekli")).expect("lemma.kkm1");
    let lemma_model =
        QuantizedModel::from_vec(lemma_bytes.clone(), ModelKind::Lemma, LEMMA_SCHEMA_HASH)
            .expect("lemma.kkm1 geçersiz");

    let mut builder = Analyzer::builder()
        .mode(AnalysisMode::Strict)
        .with_analysis_model_bytes(secim_bytes)
        .expect("secim.kkm1 geçersiz")
        .with_lemma_model_bytes(lemma_bytes)
        .expect("lemma.kkm1 geçersiz");
    if let Some(u_yol) = upos_yol {
        let upos_bytes = fs::read(u_yol).expect("upos.kkm1");
        builder = builder
            .with_upos_model_bytes(upos_bytes)
            .expect("upos.kkm1 geçersiz");
    }
    let c_strict = builder.build().expect("Analyzer kurulamadı");
    let c_flex = c_strict.with_mode(AnalysisMode::Flexible);
    let lex = LexiconView::new(CompiledLexicon::embedded(), None);

    // -----------------------------------------------------------------------
    // 1. TrMor2018 <DOC> test (32.784 harf tokenı)
    // -----------------------------------------------------------------------
    let trmor_cumleler = oku_trmor_doc_test(&trmor_yol.expect("--trmor gerekli"));
    let trmor_50 = oku_tsv_cumleler(&trmor_50_yol.expect("--trmor-50 gerekli"));
    let trmor_100 = oku_tsv_cumleler(&trmor_100_yol.expect("--trmor-100 gerekli"));
    assert_eq!(trmor_cumleler.len(), trmor_50.len());
    assert_eq!(trmor_cumleler.len(), trmor_100.len());

    let mut tr_def_kok: Vec<u8> = Vec::new();
    let mut tr_def_uyum: Vec<u8> = Vec::new();
    let mut tr_def_siki: Vec<u8> = Vec::new();
    let mut tr_ud1_kok: Vec<u8> = Vec::new();
    let mut tr_ud1_uyum: Vec<u8> = Vec::new();
    let mut tr_ud1_siki: Vec<u8> = Vec::new();
    let mut tr_udf_kok: Vec<u8> = Vec::new();
    let mut tr_udf_uyum: Vec<u8> = Vec::new();
    let mut tr_udf_siki: Vec<u8> = Vec::new();

    let mut tr_def_flex_0: Vec<u8> = Vec::new();
    let mut tr_def_flex_50: Vec<u8> = Vec::new();
    let mut tr_def_flex_100: Vec<u8> = Vec::new();
    let mut tr_ud_flex_0: Vec<u8> = Vec::new();
    let mut tr_ud_flex_50: Vec<u8> = Vec::new();
    let mut tr_ud_flex_100: Vec<u8> = Vec::new();
    let mut tr_dfull_flex_50: Vec<u8> = Vec::new();
    let mut tr_dfull_flex_100: Vec<u8> = Vec::new();

    for ((cum, c50), c100) in trmor_cumleler.iter().zip(&trmor_50).zip(&trmor_100) {
        let w0: Vec<&str> = cum.kelimeler.iter().map(String::as_str).collect();
        let w50: Vec<&str> = c50.iter().map(String::as_str).collect();
        let w100: Vec<&str> = c100.iter().map(String::as_str).collect();

        // Pool-1 adaylar (tüm Strict tam_uyum tavanı)
        let pool1: Vec<Vec<Analysis>> = w0.iter().map(|w| c_strict.analyze(w)).collect();
        let sec_def = c_strict.disambiguate(&w0);

        let mut cu_ud1 = Cumle::new(&w0);
        cu_ud1.turleri_kur(&pool1);
        let idx_ud1 = lemma_model.sec_ile(&cu_ud1, &pool1, ozellikler_lemma);

        let full_0 = c_strict.disambiguate_full(&w0);

        let df0 = c_flex.disambiguate(&w0);
        let df50 = c_flex.disambiguate(&w50);
        let df100 = c_flex.disambiguate(&w100);

        let uf0 = zs_esnek(&c_strict, &c_flex, lex, &lemma_model, &w0, false);
        let uf50 = zs_esnek(&c_strict, &c_flex, lex, &lemma_model, &w50, false);
        let uf100 = zs_esnek(&c_strict, &c_flex, lex, &lemma_model, &w100, false);

        let ff50 = c_flex.disambiguate_full(&w50);
        let ff100 = c_flex.disambiguate_full(&w100);

        for (ti, alt_opt) in cum.altin.iter().enumerate() {
            let Some(g) = alt_opt else {
                continue;
            };
            let en_kendi: Option<i32> = pool1[ti]
                .iter()
                .filter(|a| dogru_kok_str(&a.root, &g.kok))
                .map(|a| uyum_puani(a, g))
                .max();

            let puanla = |sec: Option<&Analysis>| -> (u8, u8, u8) {
                let Some(a) = sec else {
                    return (0, 0, 0);
                };
                let kok_ok = dogru_kok_str(&a.root, &g.kok);
                let uyum_ok = if kok_ok {
                    let up = uyum_puani(a, g);
                    let en_eff = en_kendi.map_or(up, |e| e.max(up));
                    up == en_eff
                } else {
                    false
                };
                let siki_ok = siki_tam_uyum(a, g);
                (u8::from(kok_ok), u8::from(uyum_ok), u8::from(siki_ok))
            };

            let (dk, du, ds) = puanla(sec_def[ti].as_ref());
            tr_def_kok.push(dk);
            tr_def_uyum.push(du);
            tr_def_siki.push(ds);

            let sec_ud1 = idx_ud1[ti].map(|k| &pool1[ti][k]);
            let (u1k, u1u, u1s) = puanla(sec_ud1);
            tr_ud1_kok.push(u1k);
            tr_ud1_uyum.push(u1u);
            tr_ud1_siki.push(u1s);

            let (ufk, ufu, ufs) = puanla(full_0[ti].lemma.as_ref());
            tr_udf_kok.push(ufk);
            tr_udf_uyum.push(ufu);
            tr_udf_siki.push(ufs);

            tr_def_flex_0.push(u8::from(
                df0[ti]
                    .as_ref()
                    .is_some_and(|a| dogru_kok_str(&a.root, &g.kok)),
            ));
            tr_def_flex_50.push(u8::from(
                df50[ti]
                    .as_ref()
                    .is_some_and(|a| dogru_kok_str(&a.root, &g.kok)),
            ));
            tr_def_flex_100.push(u8::from(
                df100[ti]
                    .as_ref()
                    .is_some_and(|a| dogru_kok_str(&a.root, &g.kok)),
            ));
            tr_ud_flex_0.push(u8::from(dogru_kok_nonempty(&uf0[ti], &g.kok)));
            tr_ud_flex_50.push(u8::from(dogru_kok_nonempty(&uf50[ti], &g.kok)));
            tr_ud_flex_100.push(u8::from(dogru_kok_nonempty(&uf100[ti], &g.kok)));
            tr_dfull_flex_50.push(u8::from(
                ff50[ti]
                    .lemma
                    .as_ref()
                    .is_some_and(|a| dogru_kok_str(&a.root, &g.kok)),
            ));
            tr_dfull_flex_100.push(u8::from(
                ff100[ti]
                    .lemma
                    .as_ref()
                    .is_some_and(|a| dogru_kok_str(&a.root, &g.kok)),
            ));
        }
    }

    // -----------------------------------------------------------------------
    // 2. UD 2.18 4 yerleşik test kümesi (BOUN, Kenet, Penn, IMST)
    // -----------------------------------------------------------------------
    let ud_kok = Path::new(ud_dir.as_deref().expect("--ud-dir gerekli"));
    let imst_50 = oku_tsv_cumleler(&imst_50_yol.expect("--imst-50 gerekli"));
    let imst_100 = oku_tsv_cumleler(&imst_100_yol.expect("--imst-100 gerekli"));

    let mut ud_json_parcalar: Vec<String> = Vec::new();
    let mut imst_flex_json = String::new();

    for tb in ["BOUN", "Kenet", "Penn", "IMST"] {
        let cumleler = oku_ud_conllu(&ud_kok.join(format!("{tb}-test.conllu")));
        let mut v_lemma: Vec<u8> = Vec::new();
        let mut v_upos: Vec<u8> = Vec::new();
        let mut v_lem_upos_kaba: Vec<u8> = Vec::new();
        let mut v_tri_a_lpos: Vec<u8> = Vec::new();
        let mut v_tri_a_rupos: Vec<u8> = Vec::new();
        let mut v_tri_b_lpos: Vec<u8> = Vec::new();
        let mut v_tri_b_rupos: Vec<u8> = Vec::new();
        let mut v_upos_celisme: Vec<u8> = Vec::new();

        for cum in &cumleler {
            let w: Vec<&str> = cum.iter().map(|t| t.surface.as_str()).collect();
            let okumalar = c_strict.disambiguate_full(&w);
            for (tok, okuma) in cum.iter().zip(&okumalar) {
                let rupos_ok = okuma.upos.as_str() == tok.upos_raw;
                v_upos.push(u8::from(rupos_ok));
                let Some(g) = &tok.altin else {
                    continue;
                };
                let gold_a = normalize_feats(&g.feats_raw, GozetimSemasi::SemaA);
                let gold_b = normalize_feats(&g.feats_raw, GozetimSemasi::SemaB);
                let upos_gold_ok = Some(okuma.upos) == g.upos;
                if let Some(la) = okuma.lemma.as_ref() {
                    let lem_ok = dogru_kok_str(&la.root, &g.lemma_norm);
                    let uf = la.to_ud_feats();
                    let kaba_gold = upos_uyumlu_kaba(la, &uf, g.upos);
                    let kaba_celisme = !upos_uyumlu_kaba(la, &uf, Some(okuma.upos));
                    let (ua, da) = aday_upos_feats_uyumu(la, g.upos, &gold_a, GozetimSemasi::SemaA);
                    let (ub, db) = aday_upos_feats_uyumu(la, g.upos, &gold_b, GozetimSemasi::SemaB);
                    v_lemma.push(u8::from(lem_ok));
                    v_lem_upos_kaba.push(u8::from(lem_ok && kaba_gold));
                    v_tri_a_lpos.push(u8::from(lem_ok && ua && da == 0));
                    v_tri_a_rupos.push(u8::from(lem_ok && upos_gold_ok && da == 0));
                    v_tri_b_lpos.push(u8::from(lem_ok && ub && db == 0));
                    v_tri_b_rupos.push(u8::from(lem_ok && upos_gold_ok && db == 0));
                    v_upos_celisme.push(u8::from(kaba_celisme));
                } else {
                    v_lemma.push(0);
                    v_lem_upos_kaba.push(0);
                    v_tri_a_lpos.push(0);
                    v_tri_a_rupos.push(0);
                    v_tri_b_lpos.push(0);
                    v_tri_b_rupos.push(0);
                    v_upos_celisme.push(1);
                }
            }
        }

        ud_json_parcalar.push(format!(
            "\"{tb}\":{{\"n_lemma\":{},\"n_upos\":{},\"v_lemma\":\"{}\",\"v_upos\":\"{}\",\"v_lem_upos_kaba\":\"{}\",\"v_tri_a_lpos\":\"{}\",\"v_tri_a_rupos\":\"{}\",\"v_tri_b_lpos\":\"{}\",\"v_tri_b_rupos\":\"{}\",\"v_upos_celisme\":\"{}\"}}",
            v_lemma.len(),
            v_upos.len(),
            bits_to_str(&v_lemma),
            bits_to_str(&v_upos),
            bits_to_str(&v_lem_upos_kaba),
            bits_to_str(&v_tri_a_lpos),
            bits_to_str(&v_tri_a_rupos),
            bits_to_str(&v_tri_b_lpos),
            bits_to_str(&v_tri_b_rupos),
            bits_to_str(&v_upos_celisme),
        ));

        if tb == "IMST" {
            assert_eq!(cumleler.len(), imst_50.len());
            assert_eq!(cumleler.len(), imst_100.len());
            let mut def_ud_0: Vec<u8> = Vec::new();
            let mut def_ud_50: Vec<u8> = Vec::new();
            let mut def_ud_100: Vec<u8> = Vec::new();
            let mut ud_zs_0: Vec<u8> = Vec::new();
            let mut ud_zs_50: Vec<u8> = Vec::new();
            let mut ud_zs_100: Vec<u8> = Vec::new();
            let mut def_kok_0: Vec<u8> = Vec::new();
            let mut def_kok_50: Vec<u8> = Vec::new();
            let mut def_kok_100: Vec<u8> = Vec::new();

            for ((cum, c50), c100) in cumleler.iter().zip(&imst_50).zip(&imst_100) {
                let w0: Vec<&str> = cum.iter().map(|t| t.surface.as_str()).collect();
                let w50: Vec<&str> = c50.iter().map(String::as_str).collect();
                let w100: Vec<&str> = c100.iter().map(String::as_str).collect();

                let f0 = c_flex.disambiguate_full(&w0);
                let f50 = c_flex.disambiguate_full(&w50);
                let f100 = c_flex.disambiguate_full(&w100);

                let z0 = zs_esnek(&c_strict, &c_flex, lex, &lemma_model, &w0, true);
                let z50 = zs_esnek(&c_strict, &c_flex, lex, &lemma_model, &w50, true);
                let z100 = zs_esnek(&c_strict, &c_flex, lex, &lemma_model, &w100, true);

                let d0 = c_flex.disambiguate(&w0);
                let d50 = c_flex.disambiguate(&w50);
                let d100 = c_flex.disambiguate(&w100);

                for (ti, tok) in cum.iter().enumerate() {
                    let Some(g) = &tok.altin else {
                        continue;
                    };
                    def_ud_0.push(u8::from(
                        f0[ti]
                            .lemma
                            .as_ref()
                            .is_some_and(|a| dogru_kok_str(&a.root, &g.lemma_norm)),
                    ));
                    def_ud_50.push(u8::from(
                        f50[ti]
                            .lemma
                            .as_ref()
                            .is_some_and(|a| dogru_kok_str(&a.root, &g.lemma_norm)),
                    ));
                    def_ud_100.push(u8::from(
                        f100[ti]
                            .lemma
                            .as_ref()
                            .is_some_and(|a| dogru_kok_str(&a.root, &g.lemma_norm)),
                    ));
                    ud_zs_0.push(u8::from(dogru_kok_nonempty(&z0[ti], &g.lemma_norm)));
                    ud_zs_50.push(u8::from(dogru_kok_nonempty(&z50[ti], &g.lemma_norm)));
                    ud_zs_100.push(u8::from(dogru_kok_nonempty(&z100[ti], &g.lemma_norm)));
                    def_kok_0.push(u8::from(
                        d0[ti]
                            .as_ref()
                            .is_some_and(|a| dogru_kok_str(&a.root, &g.lemma_norm)),
                    ));
                    def_kok_50.push(u8::from(
                        d50[ti]
                            .as_ref()
                            .is_some_and(|a| dogru_kok_str(&a.root, &g.lemma_norm)),
                    ));
                    def_kok_100.push(u8::from(
                        d100[ti]
                            .as_ref()
                            .is_some_and(|a| dogru_kok_str(&a.root, &g.lemma_norm)),
                    ));
                }
            }
            imst_flex_json = format!(
                "{{\"n\":{},\"default_ud_0\":\"{}\",\"default_ud_50\":\"{}\",\"default_ud_100\":\"{}\",\"ud_zs_0\":\"{}\",\"ud_zs_50\":\"{}\",\"ud_zs_100\":\"{}\",\"default_kok_0\":\"{}\",\"default_kok_50\":\"{}\",\"default_kok_100\":\"{}\"}}",
                def_ud_0.len(),
                bits_to_str(&def_ud_0),
                bits_to_str(&def_ud_50),
                bits_to_str(&def_ud_100),
                bits_to_str(&ud_zs_0),
                bits_to_str(&ud_zs_50),
                bits_to_str(&ud_zs_100),
                bits_to_str(&def_kok_0),
                bits_to_str(&def_kok_50),
                bits_to_str(&def_kok_100),
            );
        }
    }

    // -----------------------------------------------------------------------
    // 3. #Turki$hTweets (2.000 tweet)
    // -----------------------------------------------------------------------
    let tw_girdi = oku_tsv_cumleler(&tweets_in.expect("--tweets-in gerekli"));
    let tw_dosya = File::create(tweets_out.expect("--tweets-out gerekli")).expect("tweets-out");
    let mut tw_yaz = BufWriter::new(tw_dosya);
    let mut tw_uyumsuz = 0usize;
    for toklar in &tw_girdi {
        let metin = toklar.join(" ");
        let onar = c_strict.restore_diacritics(&metin);
        let parcalar: Vec<String> = onar.split_whitespace().map(String::from).collect();
        let cikti_satir: Vec<String> = if parcalar.len() == toklar.len() {
            parcalar
        } else {
            tw_uyumsuz += 1;
            toklar
                .iter()
                .map(|w| c_strict.restore_diacritics(w))
                .collect()
        };
        writeln!(tw_yaz, "{}", cikti_satir.join("\t")).expect("tweets yazma hatası");
    }
    tw_yaz.flush().expect("tweets flush hatası");

    // JSON çıktısı
    let json = format!(
        "{{\n  \"trmor\":{{\"n\":{},\"default_kok\":\"{}\",\"default_tam_uyum\":\"{}\",\"default_tam_siki\":\"{}\",\"ud_pool1_kok\":\"{}\",\"ud_pool1_tam_uyum\":\"{}\",\"ud_pool1_tam_siki\":\"{}\",\"ud_full_kok\":\"{}\",\"ud_full_tam_uyum\":\"{}\",\"ud_full_tam_siki\":\"{}\",\"default_flex_0\":\"{}\",\"default_flex_50\":\"{}\",\"default_flex_100\":\"{}\",\"ud_flex_0\":\"{}\",\"ud_flex_50\":\"{}\",\"ud_flex_100\":\"{}\",\"dfull_flex_50\":\"{}\",\"dfull_flex_100\":\"{}\"}},\n  \"ud\":{{{}}},\n  \"imst_flex\":{},\n  \"tweets_uyumsuz\":{}\n}}\n",
        tr_def_kok.len(),
        bits_to_str(&tr_def_kok),
        bits_to_str(&tr_def_uyum),
        bits_to_str(&tr_def_siki),
        bits_to_str(&tr_ud1_kok),
        bits_to_str(&tr_ud1_uyum),
        bits_to_str(&tr_ud1_siki),
        bits_to_str(&tr_udf_kok),
        bits_to_str(&tr_udf_uyum),
        bits_to_str(&tr_udf_siki),
        bits_to_str(&tr_def_flex_0),
        bits_to_str(&tr_def_flex_50),
        bits_to_str(&tr_def_flex_100),
        bits_to_str(&tr_ud_flex_0),
        bits_to_str(&tr_ud_flex_50),
        bits_to_str(&tr_ud_flex_100),
        bits_to_str(&tr_dfull_flex_50),
        bits_to_str(&tr_dfull_flex_100),
        ud_json_parcalar.join(","),
        imst_flex_json,
        tw_uyumsuz,
    );
    fs::write(out_yol.expect("--out gerekli"), json).expect("JSON yazılamadı");
}
