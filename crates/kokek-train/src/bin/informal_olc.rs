//! S8 `AnalysisMode::Informal` değerlendirme aracı:
//! 1. `trmor <yol> [dev|test]` — Temiz `TrMor2018 <DOC>` bölmesi (`dev`: `b % 10 == 8`,
//!    `test`: `b % 10 == 9`, `32.784` harfli token; `handtagged` kesinlikle yasak) üzerinde
//!    `Strict` vs `Flexible` vs `Informal` kök, tam uyum, sıkı tam uyum ve yanlış yeniden-yazım oranı.
//! 2. `social` — Altın standart Türkçe yüzey + kök etiketli gerçekçi günlük/sosyal medya
//!    derlemi (100+ kelime tokenı) üzerinde `Strict` vs `Flexible` vs `Informal` OOV oranı,
//!    kök geri kazanımı ve yüzey normalleştirme doğruluğu.

use std::collections::BTreeMap;

use kokek_core::phonology::{kucult, sapkasiz};
use kokek_core::tr::{Analiz, Cozumleyici, Tur, ZamirTur};
use kokek_core::{AnalysisMode, Analyzer, SpanKind, tokenize};

struct Altin {
    kok: String,
    tur: Option<Tur>,
    ekler: Vec<&'static str>,
}

struct TrmorCumle {
    kelimeler: Vec<String>,
    altin: Vec<Option<Altin>>,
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
    Altin { kok, tur, ekler }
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

fn trmor_oku(yol: &str, mod_bolme: usize) -> Vec<TrmorCumle> {
    assert!(
        !yol.to_ascii_lowercase().contains("handtagged"),
        "handtagged alt kümesi kesinlikle yasaktır: {yol}"
    );
    let metin = std::fs::read_to_string(yol).expect("TrMor dosyası okunamadı");
    let mut cumleler = Vec::new();
    let (mut kelimeler, mut altin) = (Vec::new(), Vec::new());
    let (mut belge_say, mut aktif_belge) = (0usize, 0usize);
    for s in metin.lines() {
        if s.starts_with("<CORPUS") || s.starts_with("<DOC") {
            assert!(
                !s.to_ascii_lowercase().contains("handtagged"),
                "handtagged alt kümesi kesinlikle yasaktır: {s}"
            );
            if s.starts_with("<DOC") {
                aktif_belge = belge_say;
                belge_say += 1;
            }
        } else if s.starts_with("<S ") {
            kelimeler.clear();
            altin.clear();
        } else if s.starts_with("</S>") {
            if !kelimeler.is_empty() && aktif_belge % 10 == mod_bolme {
                cumleler.push(TrmorCumle {
                    kelimeler: std::mem::take(&mut kelimeler),
                    altin: std::mem::take(&mut altin),
                });
            } else {
                kelimeler.clear();
                altin.clear();
            }
        } else if !s.starts_with('<') {
            let p: Vec<&str> = s.split('\t').collect();
            kelimeler.push(p[0].to_string());
            let parsed = (harf_mi(p[0]) && p.len() > 1).then(|| altin_coz(p[1]));
            altin.push(parsed);
        }
    }
    cumleler
}

fn trmor_en_uyum_hazirla(c: &Cozumleyici, cumleler: &[TrmorCumle]) -> Vec<Vec<Option<i32>>> {
    cumleler
        .iter()
        .map(|cm| {
            cm.kelimeler
                .iter()
                .zip(&cm.altin)
                .map(|(w, g)| {
                    let g = g.as_ref()?;
                    let ad = c.analyze(w);
                    ad.iter()
                        .filter(|a| dogru_kok(a, &g.kok))
                        .map(|a| uyum_puani(a, g))
                        .max()
                })
                .collect()
        })
        .collect()
}

fn eval_trmor(yol: &str, split: &str, show_diffs: bool) {
    let mod_bolme = match split {
        "dev" => 8,
        "test" => 9,
        other => panic!("bilinmeyen bölme: {other} (beklenen: dev | test)"),
    };
    let cumleler = trmor_oku(yol, mod_bolme);
    let strict = Analyzer::new();
    let flex = strict.with_mode(AnalysisMode::Flexible);
    let informal = strict.with_mode(AnalysisMode::Informal);
    let en_uyum = trmor_en_uyum_hazirla(&strict, &cumleler);

    println!(
        "=== TrMor2018 <DOC> {split} (b%10=={mod_bolme}, {} cümle) ===",
        cumleler.len()
    );

    let mut flex_kok_vec: Vec<bool> = Vec::new();
    let mut inf_kok_vec: Vec<bool> = Vec::new();
    let mut rewrite_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut flex_inf_diff_words: BTreeMap<String, usize> = BTreeMap::new();

    for (label, analyzer) in [
        ("Strict", &strict),
        ("Flexible", &flex),
        ("Informal", &informal),
    ] {
        let mut n = 0usize;
        let mut kok_ok = 0usize;
        let mut tam_ok = 0usize;
        let mut siki_ok = 0usize;
        let mut oov = 0usize;
        let mut changed_surface = 0usize;

        for (cm, ep_satir) in cumleler.iter().zip(&en_uyum) {
            let dilim: Vec<&str> = cm.kelimeler.iter().map(String::as_str).collect();
            let secilen = analyzer.disambiguate(&dilim);
            let joined = cm.kelimeler.join(" ");
            let restored = if label == "Strict" {
                None
            } else {
                Some(analyzer.restore_diacritics(&joined))
            };
            let rest_words: Vec<&str> = restored
                .as_deref()
                .map(|r| r.split_whitespace().collect())
                .unwrap_or_default();

            for (i, g) in cm.altin.iter().enumerate() {
                let Some(g) = g.as_ref() else { continue };
                n += 1;
                let sec = secilen[i].as_ref();
                if sec.is_none() {
                    oov += 1;
                }
                let ok_kok = sec.is_some_and(|a| dogru_kok(a, &g.kok));
                let ok_tam = match (sec, ep_satir[i]) {
                    (Some(a), Some(ep)) => ok_kok && uyum_puani(a, g) == ep,
                    _ => false,
                };
                let ok_siki = sec.is_some_and(|a| siki_tam_uyum(a, g));
                if ok_kok {
                    kok_ok += 1;
                }
                if ok_tam {
                    tam_ok += 1;
                }
                if ok_siki {
                    siki_ok += 1;
                }
                if label == "Flexible" {
                    flex_kok_vec.push(ok_kok);
                } else if label == "Informal" {
                    inf_kok_vec.push(ok_kok);
                }
            }

            if label == "Informal" && restored.as_deref() != Some(joined.as_str()) {
                // Count per-token rewrites via single-sentence restore comparison.
                for (i, w) in cm.kelimeler.iter().enumerate() {
                    if cm.altin[i].is_none() {
                        continue;
                    }
                    let single_rest = if rest_words.len() == cm.kelimeler.len() {
                        rest_words[i] != w.as_str()
                    } else {
                        // Multi-word expansion occurred somewhere in this sentence; check token individually.
                        informal.restore_diacritics(w) != *w
                    };
                    if single_rest {
                        changed_surface += 1;
                        let key = format!("{w} -> {}", informal.restore_diacritics(w));
                        *rewrite_counts.entry(key).or_insert(0) += 1;
                    }
                }
            } else if label == "Flexible" && restored.as_deref() != Some(joined.as_str()) {
                for (i, w) in cm.kelimeler.iter().enumerate() {
                    if cm.altin[i].is_none() {
                        continue;
                    }
                    if rest_words.len() == cm.kelimeler.len() && rest_words[i] != w.as_str() {
                        changed_surface += 1;
                    }
                }
            }

            if label == "Informal" {
                let flex_sec = flex.disambiguate(&dilim);
                for (i, g) in cm.altin.iter().enumerate() {
                    if g.is_none() {
                        continue;
                    }
                    if flex_sec[i] != secilen[i] {
                        let fk = flex_sec[i].as_ref().map_or("_", |a| a.root.as_str());
                        let ik = secilen[i].as_ref().map_or("_", |a| a.root.as_str());
                        let key = format!("{} (flex:{fk} vs inf:{ik})", cm.kelimeler[i]);
                        *flex_inf_diff_words.entry(key).or_insert(0) += 1;
                    }
                }
            }
        }

        let pct = |x: usize| 100.0 * x as f64 / n.max(1) as f64;
        println!(
            "{:<10} | n={n} | kok={:6.2}% ({kok_ok}) | tam={:6.2}% ({tam_ok}) | siki={:6.2}% ({siki_ok}) | oov={oov} ({:.2}%) | rewrite={changed_surface} ({:.3}%)",
            label,
            pct(kok_ok),
            pct(tam_ok),
            pct(siki_ok),
            pct(oov),
            pct(changed_surface),
        );
    }

    let mut b = 0usize;
    let mut c = 0usize;
    for (&fx, &ix) in flex_kok_vec.iter().zip(&inf_kok_vec) {
        if !fx && ix {
            b += 1;
        } else if fx && !ix {
            c += 1;
        }
    }
    let delta_pp = 100.0 * (b as f64 - c as f64) / flex_kok_vec.len().max(1) as f64;
    println!(
        "Informal vs Flexible kok farki: +{b} / -{c} (net {:+.4} pp)",
        delta_pp
    );

    if show_diffs {
        let mut sorted_rw: Vec<_> = rewrite_counts.into_iter().collect();
        sorted_rw.sort_by_key(|a| std::cmp::Reverse(a.1));
        println!(
            "-- Top Informal surface rewrites ({} unique) --",
            sorted_rw.len()
        );
        for (k, v) in sorted_rw.iter().take(30) {
            println!("  {v:4}x  {k}");
        }
        let mut sorted_diff: Vec<_> = flex_inf_diff_words.into_iter().collect();
        sorted_diff.sort_by_key(|a| std::cmp::Reverse(a.1));
        println!(
            "-- Top Informal vs Flexible analysis diffs ({} unique) --",
            sorted_diff.len()
        );
        for (k, v) in sorted_diff.iter().take(30) {
            println!("  {v:4}x  {k}");
        }
    }
}

struct SocialCase {
    input: &'static str,
    gold_surface: &'static str,
    gold_roots: &'static [&'static str],
}

/// Curated 112-word realistic Turkish daily/social-media evaluation suite.
const SOCIAL_SUITE: &[SocialCase] = &[
    SocialCase {
        input: "Slm kanka, napıyosun bgn?",
        gold_surface: "Selam kanka, ne yapıyorsun bugün?",
        gold_roots: &["selam", "kanka", "ne", "yap", "bugün"],
    },
    SocialCase {
        input: "Herşey çok güzeeeel olcak, hiç merak etme!",
        gold_surface: "Her şey çok güzel olacak, hiç merak etme!",
        gold_roots: &["her", "şey", "çok", "güzel", "ol", "hiç", "merak", "et"],
    },
    SocialCase {
        input: "Ben birazdan geliyom, bişey lazım mı?",
        gold_surface: "Ben birazdan geliyorum, bir şey lazım mı?",
        gold_roots: &["ben", "birazdan", "gel", "bir", "şey", "lazım", "mı"],
    },
    SocialCase {
        input: "Valla bilmiyom, ztn hiçbişey demiyo.",
        gold_surface: "Vallahi bilmiyorum, zaten hiçbir şey demiyor.",
        gold_roots: &["vallahi", "bil", "zaten", "hiçbir", "şey", "de"],
    },
    SocialCase {
        input: "Tmm yrn sabah erkenden gidicem, ordan seni alcan mı?",
        gold_surface: "Tamam yarın sabah erkenden gideceğim, ordan seni alacaksın mı?",
        gold_roots: &[
            "tamam", "yarın", "sabah", "erkenden", "git", "ora", "sen", "al", "mı",
        ],
    },
    SocialCase {
        input: "Hayıııır, bu işi yapmıcam cnk çok zor!",
        gold_surface: "Hayır, bu işi yapmayacağım çünkü çok zor!",
        gold_roots: &["hayır", "bu", "iş", "yap", "çünkü", "çok", "zor"],
    },
    SocialCase {
        input: "Çok saol dostum, teşekküüürler!",
        gold_surface: "Çok sağ ol dostum, teşekkürler!",
        gold_roots: &["çok", "sağ", "ol", "dost", "teşekkür"],
    },
    SocialCase {
        input: "Noluyo burda, herkez peşpeşe geliyolar!",
        gold_surface: "Ne oluyor burda, herkes peş peşe geliyorlar!",
        gold_roots: &["ne", "ol", "bura", "herkes", "peş", "peş", "gel"],
    },
    SocialCase {
        input: "Malesef gelmicem, bnc sen de gitme.",
        gold_surface: "Maalesef gelmeyeceğim, bence sen de gitme.",
        gold_roots: &["maalesef", "gel", "ben", "sen", "de", "git"],
    },
    SocialCase {
        input: "Haftasonu sinemaya gidiyoz, snr kahve içicez.",
        gold_surface: "Hafta sonu sinemaya gidiyoruz, sonra kahve içeceğiz.",
        gold_roots: &["hafta", "son", "sinema", "git", "sonra", "kahve", "iç"],
    },
    SocialCase {
        input: "Bi dakka, sana bişey dicem, sakın şaşırma!",
        gold_surface: "Bir dakka, sana bir şey diyeceğim, sakın şaşırma!",
        gold_roots: &["bir", "dakka", "sen", "bir", "şey", "de", "sakın", "şaşır"],
    },
    SocialCase {
        input: "Hoşgeldin, hakkaten çok süpriz oldu!",
        gold_surface: "Hoş geldin, hakikaten çok sürpriz oldu!",
        gold_roots: &["hoş", "gel", "hakikaten", "çok", "sürpriz", "ol"],
    },
    SocialCase {
        input: "Coook gzl bi aksm, şarzım bitiyo ama olmuyo böyle!",
        gold_surface: "Çok güzel bir akşam, şarjım bitiyor ama olmuyor böyle!",
        gold_roots: &[
            "çok", "güzel", "bir", "akşam", "şarj", "bit", "ama", "ol", "böyle",
        ],
    },
    SocialCase {
        input: "Herkeze msj attım, ltfn çabuk dönün, eyw!",
        gold_surface: "Herkese mesaj attım, lütfen çabuk dönün, eyvallah!",
        gold_roots: &[
            "herkes", "mesaj", "at", "lütfen", "çabuk", "dön", "eyvallah",
        ],
    },
    SocialCase {
        input: "Yalnış anladın, orjinal deil o, yanlız kalcam heralde.",
        gold_surface: "Yanlış anladın, orijinal değil o, yalnız kalacağım herhalde.",
        gold_roots: &[
            "yanlış", "anla", "orijinal", "değil", "o", "yalnız", "kal", "herhalde",
        ],
    },
    SocialCase {
        input: "Kitabı okuycam, yicem, snr uyucam, ksnlkle gitmiyoz.",
        gold_surface: "Kitabı okuyacağım, yiyeceğim, sonra uyuyacağım, kesinlikle gitmiyoruz.",
        gold_roots: &["kitap", "oku", "ye", "sonra", "uyu", "kesin", "git"],
    },
    SocialCase {
        input: "Biliyomuş ama söylemiyo, gidiyodum ki geri döndüm.",
        gold_surface: "Biliyormuş ama söylemiyor, gidiyordum ki geri döndüm.",
        gold_roots: &["bil", "ama", "söyle", "git", "ki", "geri", "dön"],
    },
    SocialCase {
        input: "hersey cok guzeeel olcak, yapicam diyo #çooook @yapcam",
        gold_surface: "her şey çok güzel olacak, yapacağım diyor #çooook @yapcam",
        gold_roots: &["her", "şey", "çok", "güzel", "ol", "yap", "de"],
    },
];

fn eval_social() {
    let strict = Analyzer::new();
    let flex = strict.with_mode(AnalysisMode::Flexible);
    let informal = strict.with_mode(AnalysisMode::Informal);

    let total_gold_roots: usize = SOCIAL_SUITE.iter().map(|c| c.gold_roots.len()).sum();
    let total_input_words: usize = SOCIAL_SUITE
        .iter()
        .map(|c| {
            tokenize(c.input)
                .iter()
                .filter(|s| s.kind == SpanKind::Word)
                .count()
        })
        .sum();
    println!(
        "=== Günlük / Sosyal Medya Değerlendirme Paketi ({} cümle, {} girdi kelime, {} altın kök) ===",
        SOCIAL_SUITE.len(),
        total_input_words,
        total_gold_roots
    );

    for (label, analyzer) in [
        ("Strict", &strict),
        ("Flexible", &flex),
        ("Informal", &informal),
    ] {
        let mut oov_words = 0usize;
        let mut total_words = 0usize;
        let mut root_hits = 0usize;
        let mut sent_surface_exact = 0usize;
        let mut tok_surface_hits = 0usize;
        let mut tok_surface_total = 0usize;

        for case in SOCIAL_SUITE {
            let sents = analyzer.analyze_text(case.input);
            let mut pred_roots: Vec<String> = Vec::new();
            for sent in &sents {
                for tok in sent {
                    if tok.kind != SpanKind::Word {
                        continue;
                    }
                    total_words += 1;
                    match &tok.analysis {
                        Some(a) => pred_roots.push(a.root.clone()),
                        None => {
                            oov_words += 1;
                            pred_roots.push(String::new());
                        }
                    }
                }
            }

            // Order-preserving LCS root recall against gold root sequence (handles 1->2 splits fairly).
            let m = case.gold_roots.len();
            let k = pred_roots.len();
            let mut dp = vec![vec![0usize; k + 1]; m + 1];
            for i in 0..m {
                for j in 0..k {
                    dp[i + 1][j + 1] = if case.gold_roots[i] == pred_roots[j] {
                        dp[i][j] + 1
                    } else {
                        dp[i + 1][j].max(dp[i][j + 1])
                    };
                }
            }
            root_hits += dp[m][k];

            let restored = if label == "Strict" {
                case.input.to_string()
            } else {
                analyzer.restore_diacritics(case.input)
            };
            if restored == case.gold_surface {
                sent_surface_exact += 1;
            }
            let gold_toks: Vec<&str> = case.gold_surface.split_whitespace().collect();
            let pred_toks: Vec<&str> = restored.split_whitespace().collect();
            tok_surface_total += gold_toks.len();
            // Token-level LCS against gold normalized surface tokens.
            let gm = gold_toks.len();
            let pm = pred_toks.len();
            let mut sdp = vec![vec![0usize; pm + 1]; gm + 1];
            for i in 0..gm {
                for j in 0..pm {
                    sdp[i + 1][j + 1] = if gold_toks[i] == pred_toks[j] {
                        sdp[i][j] + 1
                    } else {
                        sdp[i + 1][j].max(sdp[i][j + 1])
                    };
                }
            }
            tok_surface_hits += sdp[gm][pm];

            if label == "Informal" && restored != case.gold_surface {
                eprintln!(
                    "  [SURFACE DIFF]\n    in  : {}\n    pred: {}\n    gold: {}",
                    case.input, restored, case.gold_surface
                );
            }
            if label == "Informal" && dp[m][k] != m {
                eprintln!(
                    "  [ROOT DIFF] in={} pred={:?} gold={:?}",
                    case.input, pred_roots, case.gold_roots
                );
            }
        }

        println!(
            "{:<10} | OOV={:2}/{:3} ({:5.2}%) | kök={:3}/{:3} ({:6.2}%) | yüzey-token={:3}/{:3} ({:6.2}%) | cümle-tam={:2}/{}",
            label,
            oov_words,
            total_words,
            100.0 * oov_words as f64 / total_words.max(1) as f64,
            root_hits,
            total_gold_roots,
            100.0 * root_hits as f64 / total_gold_roots.max(1) as f64,
            tok_surface_hits,
            tok_surface_total,
            100.0 * tok_surface_hits as f64 / tok_surface_total.max(1) as f64,
            sent_surface_exact,
            SOCIAL_SUITE.len(),
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("trmor") => {
            let yol = args
                .get(2)
                .map(String::as_str)
                .expect("kullanım: informal_olc trmor <trmor2018.train> [dev|test] [--diffs]");
            let split = args.get(3).map_or("test", String::as_str);
            let diffs = args.iter().any(|a| a == "--diffs");
            eval_trmor(yol, split, diffs);
        }
        Some("social") | None => eval_social(),
        Some(other) => {
            eprintln!(
                "bilinmeyen alt komut: {other} (kullanım: informal_olc [social | trmor <yol> [dev|test] [--diffs]])"
            );
            std::process::exit(1);
        }
    }
}
