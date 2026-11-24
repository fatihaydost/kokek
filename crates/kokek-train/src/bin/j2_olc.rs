//! S8-J2 (`FlexiblePolicy`) geliştirme analizi, ızgara araması, kilitli test ve UD 2.18 ölçüm aracı.
//!
//! Sıfır veri sızıntısı disiplini:
//! - `handtagged` her zaman yasaktır.
//! - `dev-*` alt komutları yalnızca `TrMor2018 <DOC>` dev (`b % 10 == 8`, 3.329 cümle) üstünde çalışır.
//! - `test-trmor` (`b % 10 == 9`) ve `test-ud` (BOUN, IMST [OOD], Kenet, Penn) yalnızca kazanan
//!   politika kilitlendikten sonra Aşama C'de 1 kez çalıştırılır.

use std::collections::BTreeMap;
use std::time::Instant;

use kokek_core::AnalyzerBuilder;
use kokek_core::analyze::flexible::FlexiblePolicy;
use kokek_core::disambig::{Cumle, Model};
use kokek_core::phonology::{kucult, sapkasiz};
use kokek_core::tr::{Analiz, Cozumleyici, Tur, ZamirTur};

struct Altin {
    kok: String,
    tur: Option<Tur>,
    ekler: Vec<&'static str>,
}

struct TrmorCumle {
    #[allow(dead_code)]
    belge: usize,
    kelimeler: Vec<String>,
    altin: Vec<Option<Altin>>,
}

struct UdCumle {
    kelimeler: Vec<String>,
    /// Harfli tokenlar için altın UD lemma (`None`: noktalama/sayı/atlanan).
    altin_lemma: Vec<Option<String>>,
    /// Tüm MWT yüzey tokenları için altın UPOS etiketi.
    altin_upos: Vec<String>,
}

/// Deterministik SplitMix64 PRNG (0 dış bağımlılık).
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

    /// `[0.0, 1.0)` aralığında düzgün dağılımlı `f64`.
    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }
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

/// Büyük/küçük harf koruyarak Türkçe diyakritikleri ASCII karşılıklarına katlar (`temsiller.py` ile uyumlu).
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

/// Kelime düzeyi deterministik ASCII bozma: yalnızca en az bir Türkçe harfi içeren harfli
/// tokenları `rate` olasılığıyla ASCII'ye katlar.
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
                    belge: aktif_belge,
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

fn ud_oku(yol: &str) -> Vec<UdCumle> {
    let metin = std::fs::read_to_string(yol).expect("UD dosyası okunamadı");
    let mut cumleler = Vec::new();
    for blok in metin.split("\n\n") {
        let mut kel = Vec::new();
        let mut alt_lem = Vec::new();
        let mut alt_upos = Vec::new();
        let mut atla_son = 0usize;
        let mut bekleyen: Option<usize> = None;
        for s in blok
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let p: Vec<&str> = s.split('\t').collect();
            if p.len() < 4 {
                continue;
            }
            if let Some((x, y)) = p[0].split_once('-') {
                atla_son = y.parse().unwrap();
                bekleyen = Some(x.parse().unwrap());
                kel.push(p[1].to_string());
                alt_lem.push(None);
                alt_upos.push(String::new());
                continue;
            }
            let Ok(no) = p[0].parse::<usize>() else {
                continue;
            };
            if bekleyen == Some(no) {
                let son = alt_lem.len() - 1;
                alt_lem[son] = harf_mi(&kel[son]).then(|| norm(p[2]));
                alt_upos[son] = p[3].to_string();
                bekleyen = None;
                continue;
            }
            if no <= atla_son {
                continue;
            }
            kel.push(p[1].to_string());
            alt_lem.push(harf_mi(p[1]).then(|| norm(p[2])));
            alt_upos.push(p[3].to_string());
        }
        if !kel.is_empty() {
            cumleler.push(UdCumle {
                kelimeler: kel,
                altin_lemma: alt_lem,
                altin_upos: alt_upos,
            });
        }
    }
    cumleler
}

/// Kesin iki yönlü eşli McNemar p-değeri (tam log-faktöriyel + log-sum-exp; büyük `b+c` için taşmasız).
fn mcnemar_exact_p(b: usize, c: usize) -> f64 {
    let n = b + c;
    if n == 0 {
        return 1.0;
    }
    let k = b.min(c);
    if 2 * k == n {
        return 1.0;
    }
    let mut lnf = vec![0.0f64; n + 1];
    for i in 1..=n {
        lnf[i] = lnf[i - 1] + (i as f64).ln();
    }
    let ln2 = std::f64::consts::LN_2;
    let mut terms = Vec::with_capacity(k + 1);
    let mut max_lp = f64::NEG_INFINITY;
    for i in 0..=k {
        let lp = lnf[n] - lnf[i] - lnf[n - i] - (n as f64) * ln2;
        if lp > max_lp {
            max_lp = lp;
        }
        terms.push(lp);
    }
    let sum_exp: f64 = terms.iter().map(|&lp| (lp - max_lp).exp()).sum();
    let ln_tail = max_lp + sum_exp.ln() + ln2;
    if ln_tail >= 0.0 {
        1.0
    } else {
        ln_tail.exp().min(1.0)
    }
}

fn format_p(b: usize, c: usize) -> String {
    let p = mcnemar_exact_p(b, c);
    if p == 0.0 {
        // log10(p) gösterimi
        let n = b + c;
        let k = b.min(c);
        let mut lnf = vec![0.0f64; n + 1];
        for i in 1..=n {
            lnf[i] = lnf[i - 1] + (i as f64).ln();
        }
        let ln2 = std::f64::consts::LN_2;
        let lp = lnf[n] - lnf[k] - lnf[n - k] - (n as f64) * ln2 + ln2;
        let log10_p = lp / std::f64::consts::LN_10;
        format!("~1e{:.0}", log10_p)
    } else if p < 1e-3 {
        format!("{p:.3e}")
    } else {
        format!("{p:.4}")
    }
}

struct TrmorSonuc {
    n: usize,
    kok_v: Vec<u8>,
    tam_v: Vec<u8>,
    siki_v: Vec<u8>,
    yuzey_v: Vec<u8>,
    /// Yalnız bozulmuş (ASCII'ye katlanmış) harf tokenlarında yüzey onarımı.
    bozuk_n: usize,
    bozuk_yuzey: usize,
    sure_ms: f64,
}

impl TrmorSonuc {
    fn pct(v: &[u8]) -> f64 {
        let sum: usize = v.iter().map(|&x| usize::from(x)).sum();
        100.0 * sum as f64 / v.len().max(1) as f64
    }
    fn cnt(v: &[u8]) -> usize {
        v.iter().map(|&x| usize::from(x)).sum()
    }
}

/// Her altın harfli token için temiz referansın en yüksek `uyum_puani` (baz tavanı; `olc.rs` ile aynı).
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

#[derive(Clone, Copy)]
enum EvalPol {
    Legacy,
    Policy(FlexiblePolicy),
}

fn trmor_degerlendir(
    c: &Cozumleyici,
    cumleler: &[TrmorCumle],
    en_uyum: &[Vec<Option<i32>>],
    bozuk_cumleler: &[Vec<String>],
    pol: EvalPol,
) -> TrmorSonuc {
    let mut kok_v = Vec::new();
    let mut tam_v = Vec::new();
    let mut siki_v = Vec::new();
    let mut yuzey_v = Vec::new();
    let (mut bozuk_n, mut bozuk_yuzey) = (0usize, 0usize);

    let t0 = Instant::now();
    for ((cm, ep_satir), bozuk) in cumleler.iter().zip(en_uyum).zip(bozuk_cumleler) {
        let dilim: Vec<&str> = bozuk.iter().map(String::as_str).collect();
        let (adaylar, yuzeyler, _onar, secilen) = match pol {
            EvalPol::Legacy => c.disambiguate_flexible_legacy(&dilim),
            EvalPol::Policy(p) => c.disambiguate_flexible_policy(&dilim, p),
        };
        for (i, g) in cm.altin.iter().enumerate() {
            let Some(g) = g.as_ref() else { continue };
            let sec = secilen[i].map(|idx| &adaylar[i][idx]);
            let ok_kok = sec.is_some_and(|a| dogru_kok(a, &g.kok));
            let ok_tam = match (sec, ep_satir[i]) {
                (Some(a), Some(ep)) => ok_kok && uyum_puani(a, g) == ep,
                _ => false,
            };
            let ok_siki = sec.is_some_and(|a| siki_tam_uyum(a, g));
            let ok_yuzey = yuzeyler[i].as_ref() == cm.kelimeler[i].as_str();

            kok_v.push(u8::from(ok_kok));
            tam_v.push(u8::from(ok_tam));
            siki_v.push(u8::from(ok_siki));
            yuzey_v.push(u8::from(ok_yuzey));

            if bozuk[i] != cm.kelimeler[i] {
                bozuk_n += 1;
                if ok_yuzey {
                    bozuk_yuzey += 1;
                }
            }
        }
    }
    let sure_ms = t0.elapsed().as_secs_f64() * 1000.0;
    TrmorSonuc {
        n: kok_v.len(),
        kok_v,
        tam_v,
        siki_v,
        yuzey_v,
        bozuk_n,
        bozuk_yuzey,
        sure_ms,
    }
}

fn esli_bc(temel: &[u8], aday: &[u8]) -> (usize, usize) {
    let mut b = 0usize;
    let mut c = 0usize;
    for (&x, &y) in temel.iter().zip(aday) {
        if x == 0 && y == 1 {
            b += 1;
        } else if x == 1 && y == 0 {
            c += 1;
        }
    }
    (b, c)
}

fn yuzdelik(siralanmis: &[f32], q: f64) -> f32 {
    if siralanmis.is_empty() {
        return 0.0;
    }
    let idx = ((siralanmis.len() - 1) as f64 * q).round() as usize;
    siralanmis[idx.min(siralanmis.len() - 1)]
}

fn dev_rho_dagilimi(cumleler: &[TrmorCumle], c: &Cozumleyici) {
    println!(
        "=== Aşama A.1: TrMor2018 <DOC> dev (n_cumle={}) rho dağılımı ===",
        cumleler.len()
    );
    println!(
        "{:<10} | {:>6} | {:>6} | {:>6} | {:>6} | {:>6} | {:>6} | {:>8} | {:>10}",
        "Gürültü", "p10", "p25", "med", "p75", "p90", "ort", "rho==0%", "Pass0Kanit%"
    );
    for &(ad, rate) in &[("0%", 0.0), ("25%", 0.25), ("50%", 0.50), ("100%", 1.0)] {
        let mut rng = Rng64::new(42);
        let mut rhos = Vec::with_capacity(cumleler.len());
        let mut sifir = 0usize;
        let mut kanitli = 0usize;
        for cm in cumleler {
            let bozuk = cumle_boz(&cm.kelimeler, rate, &mut rng);
            let dilim: Vec<&str> = bozuk.iter().map(String::as_str).collect();
            let (tr, _pot, rho) = FlexiblePolicy::sentence_diacritic_density(&dilim);
            if tr == 0 {
                sifir += 1;
            }
            rhos.push(rho);
            if tr > 0 {
                let (ad_v, yuzey, onar, _) = c.disambiguate_flexible_legacy(&dilim);
                let var = dilim.iter().enumerate().any(|(i, &w)| {
                    let kucuk = w.chars().next().is_some_and(char::is_lowercase);
                    onar[i]
                        && kucuk
                        && !w.contains('\'')
                        && !w.contains('’')
                        && w.is_ascii()
                        && yuzey[i].as_ref() != w
                        && c.analyze(w).is_empty()
                        && ad_v[i].iter().any(|x| {
                            !matches!(x.pos, Tur::ProperNoun | Tur::Abbreviation)
                                && (!x.root.is_ascii()
                                    || x.morphemes.iter().any(|e| !e.surface.is_ascii()))
                        })
                });
                if var {
                    kanitli += 1;
                }
            }
        }
        rhos.sort_by(|a, b| a.total_cmp(b));
        let ort = rhos.iter().sum::<f32>() / rhos.len().max(1) as f32;
        let sifir_pct = 100.0 * sifir as f64 / rhos.len().max(1) as f64;
        let kanit_pct = 100.0 * kanitli as f64 / rhos.len().max(1) as f64;
        println!(
            "{:<10} | {:6.3} | {:6.3} | {:6.3} | {:6.3} | {:6.3} | {:6.3} | {:7.2}% | {:9.2}%",
            ad,
            yuzdelik(&rhos, 0.10),
            yuzdelik(&rhos, 0.25),
            yuzdelik(&rhos, 0.50),
            yuzdelik(&rhos, 0.75),
            yuzdelik(&rhos, 0.90),
            ort,
            sifir_pct,
            kanit_pct
        );
    }
}

fn dev_ozet_kiyas(cumleler: &[TrmorCumle], c: &Cozumleyici) {
    let en_uyum = trmor_en_uyum_hazirla(c, cumleler);
    let tohumlar = [42u64, 43, 44];
    println!(
        "=== Aşama A (Doğrulama): TrMor2018 <DOC> dev (b%10==8, {} cümle, Legacy vs FlexiblePolicy::DEFAULT) ===",
        cumleler.len()
    );
    trmor_bolme_raporla(cumleler, &en_uyum, c, &tohumlar);
}

fn mean_std(xs: &[f64]) -> (f64, f64) {
    let n = xs.len().max(1) as f64;
    let m = xs.iter().sum::<f64>() / n;
    let v = xs.iter().map(|&x| (x - m) * (x - m)).sum::<f64>() / n;
    (m, v.sqrt())
}

fn trmor_bolme_raporla(
    cumleler: &[TrmorCumle],
    en_uyum: &[Vec<Option<i32>>],
    c: &Cozumleyici,
    multi_seeds: &[u64],
) {
    for &(ad, rate, multi) in &[
        ("0%", 0.0, false),
        ("25%", 0.25, true),
        ("50%", 0.50, true),
        ("100%", 1.0, false),
    ] {
        let seeds: &[u64] = if multi { multi_seeds } else { &[42] };
        let mut baz_k = Vec::new();
        let mut baz_t = Vec::new();
        let mut baz_s = Vec::new();
        let mut baz_y = Vec::new();
        let mut baz_by = Vec::new();
        let mut baz_ms = Vec::new();

        let mut j2_k = Vec::new();
        let mut j2_t = Vec::new();
        let mut j2_s = Vec::new();
        let mut j2_y = Vec::new();
        let mut j2_by = Vec::new();
        let mut j2_ms = Vec::new();

        let mut s42_bc = ((0, 0), (0, 0), (0, 0), (0, 0));
        let mut n_tok = 0usize;
        let mut n_boz = 0usize;

        for (si, &seed) in seeds.iter().enumerate() {
            let mut rng = Rng64::new(seed);
            let bozuk: Vec<Vec<String>> = cumleler
                .iter()
                .map(|cm| cumle_boz(&cm.kelimeler, rate, &mut rng))
                .collect();
            let rb = trmor_degerlendir(c, cumleler, en_uyum, &bozuk, EvalPol::Legacy);
            let rj = trmor_degerlendir(
                c,
                cumleler,
                en_uyum,
                &bozuk,
                EvalPol::Policy(FlexiblePolicy::DEFAULT),
            );
            if si == 0 {
                n_tok = rb.n;
                n_boz = rb.bozuk_n;
                s42_bc = (
                    esli_bc(&rb.kok_v, &rj.kok_v),
                    esli_bc(&rb.tam_v, &rj.tam_v),
                    esli_bc(&rb.siki_v, &rj.siki_v),
                    esli_bc(&rb.yuzey_v, &rj.yuzey_v),
                );
            }
            baz_k.push(TrmorSonuc::pct(&rb.kok_v));
            baz_t.push(TrmorSonuc::pct(&rb.tam_v));
            baz_s.push(TrmorSonuc::pct(&rb.siki_v));
            baz_y.push(TrmorSonuc::pct(&rb.yuzey_v));
            baz_by.push(100.0 * rb.bozuk_yuzey as f64 / rb.bozuk_n.max(1) as f64);
            baz_ms.push(rb.sure_ms);

            j2_k.push(TrmorSonuc::pct(&rj.kok_v));
            j2_t.push(TrmorSonuc::pct(&rj.tam_v));
            j2_s.push(TrmorSonuc::pct(&rj.siki_v));
            j2_y.push(TrmorSonuc::pct(&rj.yuzey_v));
            j2_by.push(100.0 * rj.bozuk_yuzey as f64 / rj.bozuk_n.max(1) as f64);
            j2_ms.push(rj.sure_ms);
        }

        let (bk_m, bk_s) = mean_std(&baz_k);
        let (bt_m, bt_s) = mean_std(&baz_t);
        let (bs_m, bs_s) = mean_std(&baz_s);
        let (by_m, by_s) = mean_std(&baz_y);
        let (bby_m, _) = mean_std(&baz_by);
        let (bms_m, _) = mean_std(&baz_ms);

        let (jk_m, jk_s) = mean_std(&j2_k);
        let (jt_m, jt_s) = mean_std(&j2_t);
        let (js_m, js_s) = mean_std(&j2_s);
        let (jy_m, jy_s) = mean_std(&j2_y);
        let (jby_m, _) = mean_std(&j2_by);
        let (jms_m, _) = mean_std(&j2_ms);

        println!(
            "\n--- Gürültü {ad} (n={n_tok}, bozulmuş_tok={n_boz}, {} tohum) ---",
            seeds.len()
        );
        println!(
            "  Kök       : Baz {bk_m:.4}% (±{bk_s:.4}) | J2 {jk_m:.4}% (±{jk_s:.4}) | Δ={:+.4} pp | tohum42 McNemar b={}, c={}, p={}",
            jk_m - bk_m,
            s42_bc.0.0,
            s42_bc.0.1,
            format_p(s42_bc.0.0, s42_bc.0.1)
        );
        println!(
            "  tam_uyum  : Baz {bt_m:.4}% (±{bt_s:.4}) | J2 {jt_m:.4}% (±{jt_s:.4}) | Δ={:+.4} pp | tohum42 McNemar b={}, c={}, p={}",
            jt_m - bt_m,
            s42_bc.1.0,
            s42_bc.1.1,
            format_p(s42_bc.1.0, s42_bc.1.1)
        );
        println!(
            "  tam_siki  : Baz {bs_m:.4}% (±{bs_s:.4}) | J2 {js_m:.4}% (±{js_s:.4}) | Δ={:+.4} pp | tohum42 McNemar b={}, c={}, p={}",
            js_m - bs_m,
            s42_bc.2.0,
            s42_bc.2.1,
            format_p(s42_bc.2.0, s42_bc.2.1)
        );
        println!(
            "  Yüzey     : Baz {by_m:.4}% (±{by_s:.4}) | J2 {jy_m:.4}% (±{jy_s:.4}) | Δ={:+.4} pp | tohum42 McNemar b={}, c={}, p={}",
            jy_m - by_m,
            s42_bc.3.0,
            s42_bc.3.1,
            format_p(s42_bc.3.0, s42_bc.3.1)
        );
        if n_boz > 0 {
            println!(
                "  BozukYüzey: Baz {bby_m:.4}% | J2 {jby_m:.4}% | Δ={:+.4} pp",
                jby_m - bby_m
            );
        }
        println!(
            "  Hız       : Baz {:.0} tok/sn ({bms_m:.1}ms) | J2 {:.0} tok/sn ({jms_m:.1}ms)",
            n_tok as f64 / (bms_m / 1000.0),
            n_tok as f64 / (jms_m / 1000.0)
        );
    }
}

fn test_trmor_kilitli(cumleler: &[TrmorCumle], c: &Cozumleyici) {
    let en_uyum = trmor_en_uyum_hazirla(c, cumleler);
    let tohumlar_5 = [42u64, 43, 44, 45, 46];
    println!(
        "=== Aşama C.1: TrMor2018 <DOC> KİLİTLİ TEST (b%10==9, {} cümle) ===",
        cumleler.len()
    );
    trmor_bolme_raporla(cumleler, &en_uyum, c, &tohumlar_5);
}

struct UdEval {
    lem_v: Vec<u8>,
    kok_v: Vec<u8>,
    yuzey_v: Vec<u8>,
    upos_v: Vec<u8>,
    bozuk_n: usize,
    bozuk_yuzey: usize,
}

fn ud_degerlendir(
    c: &Cozumleyici,
    cumleler: &[UdCumle],
    bozuk_cumleler: &[Vec<String>],
    pol: EvalPol,
) -> UdEval {
    let mut lem_v = Vec::new();
    let mut kok_v = Vec::new();
    let mut yuzey_v = Vec::new();
    let mut upos_v = Vec::new();
    let (mut bozuk_n, mut bozuk_yuzey) = (0usize, 0usize);

    for (cm, bozuk) in cumleler.iter().zip(bozuk_cumleler) {
        let dilim: Vec<&str> = bozuk.iter().map(String::as_str).collect();
        let (okumalar, yuzeyler) = match pol {
            EvalPol::Legacy => c.disambiguate_full_flexible_legacy(&dilim),
            EvalPol::Policy(p) => c.disambiguate_full_flexible_policy(&dilim, p),
        };
        for (i, r) in okumalar.iter().enumerate() {
            if !cm.altin_upos[i].is_empty() {
                upos_v.push(u8::from(r.upos.as_str() == cm.altin_upos[i].as_str()));
            }
            if let Some(ref gl) = cm.altin_lemma[i] {
                let ok_lem = r.lemma.as_ref().is_some_and(|a| dogru_kok(a, gl));
                let ok_kok = r.analysis.as_ref().is_some_and(|a| dogru_kok(a, gl));
                let ok_yuz = yuzeyler[i].as_ref() == cm.kelimeler[i].as_str();
                lem_v.push(u8::from(ok_lem));
                kok_v.push(u8::from(ok_kok));
                yuzey_v.push(u8::from(ok_yuz));
                if bozuk[i] != cm.kelimeler[i] {
                    bozuk_n += 1;
                    if ok_yuz {
                        bozuk_yuzey += 1;
                    }
                }
            }
        }
    }
    UdEval {
        lem_v,
        kok_v,
        yuzey_v,
        upos_v,
        bozuk_n,
        bozuk_yuzey,
    }
}

fn test_ud_kilitli(yollar: &[String], c: &Cozumleyici) {
    let tohumlar_5 = [42u64, 43, 44, 45, 46];
    let kumeler: Vec<(String, Vec<UdCumle>)> = yollar
        .iter()
        .map(|y| {
            let ad = std::path::Path::new(y)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(y)
                .to_string();
            (ad, ud_oku(y))
        })
        .collect();

    println!("=== Aşama C.2: UD 2.18 Test Kümeleri (Eski İkili vs Yeni J2) ===");
    for &(g_ad, rate, multi) in &[
        ("0%", 0.0, false),
        ("25%", 0.25, true),
        ("50%", 0.50, true),
        ("100%", 1.0, false),
    ] {
        let seeds: &[u64] = if multi { &tohumlar_5 } else { &[42] };
        println!(
            "\n==================== UD Gürültü: {g_ad} ({} tohum) ====================",
            seeds.len()
        );
        let mut mik_baz_lem_s42 = Vec::new();
        let mut mik_j2_lem_s42 = Vec::new();
        let mut mik_baz_kok_s42 = Vec::new();
        let mut mik_j2_kok_s42 = Vec::new();
        let mut mik_baz_yuz_s42 = Vec::new();
        let mut mik_j2_yuz_s42 = Vec::new();
        let mut mik_baz_upos_s42 = Vec::new();
        let mut mik_j2_upos_s42 = Vec::new();

        let mut mik_baz_lem_seeds = vec![(0usize, 0usize); seeds.len()];
        let mut mik_j2_lem_seeds = vec![(0usize, 0usize); seeds.len()];
        let mut mik_baz_kok_seeds = vec![(0usize, 0usize); seeds.len()];
        let mut mik_j2_kok_seeds = vec![(0usize, 0usize); seeds.len()];
        let mut mik_baz_yuz_seeds = vec![(0usize, 0usize); seeds.len()];
        let mut mik_j2_yuz_seeds = vec![(0usize, 0usize); seeds.len()];
        let mut mik_baz_upos_seeds = vec![(0usize, 0usize); seeds.len()];
        let mut mik_j2_upos_seeds = vec![(0usize, 0usize); seeds.len()];

        for (ad, cumleler) in &kumeler {
            let mut bl = Vec::new();
            let mut jl = Vec::new();
            let mut bk = Vec::new();
            let mut jk = Vec::new();
            let mut by = Vec::new();
            let mut jy = Vec::new();
            let mut bu = Vec::new();
            let mut ju = Vec::new();
            let mut bc_lem = (0, 0);
            let mut bc_kok = (0, 0);
            let mut bc_yuz = (0, 0);
            let mut bc_upos = (0, 0);
            let mut n_harf = 0usize;
            let mut n_mwt = 0usize;
            let mut n_boz = 0usize;
            let mut bby = 0.0;
            let mut jby = 0.0;

            for (si, &seed) in seeds.iter().enumerate() {
                let mut rng = Rng64::new(seed);
                let bozuk: Vec<Vec<String>> = cumleler
                    .iter()
                    .map(|cm| cumle_boz(&cm.kelimeler, rate, &mut rng))
                    .collect();
                let eb = ud_degerlendir(c, cumleler, &bozuk, EvalPol::Legacy);
                let ej = ud_degerlendir(
                    c,
                    cumleler,
                    &bozuk,
                    EvalPol::Policy(FlexiblePolicy::DEFAULT),
                );
                if si == 0 {
                    n_harf = eb.lem_v.len();
                    n_mwt = eb.upos_v.len();
                    n_boz = eb.bozuk_n;
                    bby = 100.0 * eb.bozuk_yuzey as f64 / eb.bozuk_n.max(1) as f64;
                    jby = 100.0 * ej.bozuk_yuzey as f64 / ej.bozuk_n.max(1) as f64;
                    bc_lem = esli_bc(&eb.lem_v, &ej.lem_v);
                    bc_kok = esli_bc(&eb.kok_v, &ej.kok_v);
                    bc_yuz = esli_bc(&eb.yuzey_v, &ej.yuzey_v);
                    bc_upos = esli_bc(&eb.upos_v, &ej.upos_v);
                    mik_baz_lem_s42.extend_from_slice(&eb.lem_v);
                    mik_j2_lem_s42.extend_from_slice(&ej.lem_v);
                    mik_baz_kok_s42.extend_from_slice(&eb.kok_v);
                    mik_j2_kok_s42.extend_from_slice(&ej.kok_v);
                    mik_baz_yuz_s42.extend_from_slice(&eb.yuzey_v);
                    mik_j2_yuz_s42.extend_from_slice(&ej.yuzey_v);
                    mik_baz_upos_s42.extend_from_slice(&eb.upos_v);
                    mik_j2_upos_s42.extend_from_slice(&ej.upos_v);
                }
                mik_baz_lem_seeds[si].0 += TrmorSonuc::cnt(&eb.lem_v);
                mik_baz_lem_seeds[si].1 += eb.lem_v.len();
                mik_j2_lem_seeds[si].0 += TrmorSonuc::cnt(&ej.lem_v);
                mik_j2_lem_seeds[si].1 += ej.lem_v.len();

                mik_baz_kok_seeds[si].0 += TrmorSonuc::cnt(&eb.kok_v);
                mik_baz_kok_seeds[si].1 += eb.kok_v.len();
                mik_j2_kok_seeds[si].0 += TrmorSonuc::cnt(&ej.kok_v);
                mik_j2_kok_seeds[si].1 += ej.kok_v.len();

                mik_baz_yuz_seeds[si].0 += TrmorSonuc::cnt(&eb.yuzey_v);
                mik_baz_yuz_seeds[si].1 += eb.yuzey_v.len();
                mik_j2_yuz_seeds[si].0 += TrmorSonuc::cnt(&ej.yuzey_v);
                mik_j2_yuz_seeds[si].1 += ej.yuzey_v.len();

                mik_baz_upos_seeds[si].0 += TrmorSonuc::cnt(&eb.upos_v);
                mik_baz_upos_seeds[si].1 += eb.upos_v.len();
                mik_j2_upos_seeds[si].0 += TrmorSonuc::cnt(&ej.upos_v);
                mik_j2_upos_seeds[si].1 += ej.upos_v.len();

                bl.push(TrmorSonuc::pct(&eb.lem_v));
                jl.push(TrmorSonuc::pct(&ej.lem_v));
                bk.push(TrmorSonuc::pct(&eb.kok_v));
                jk.push(TrmorSonuc::pct(&ej.kok_v));
                by.push(TrmorSonuc::pct(&eb.yuzey_v));
                jy.push(TrmorSonuc::pct(&ej.yuzey_v));
                bu.push(TrmorSonuc::pct(&eb.upos_v));
                ju.push(TrmorSonuc::pct(&ej.upos_v));
            }
            let (bl_m, bl_s) = mean_std(&bl);
            let (jl_m, jl_s) = mean_std(&jl);
            let (bk_m, bk_s) = mean_std(&bk);
            let (jk_m, jk_s) = mean_std(&jk);
            let (by_m, by_s) = mean_std(&by);
            let (jy_m, jy_s) = mean_std(&jy);
            let (bu_m, _) = mean_std(&bu);
            let (ju_m, _) = mean_std(&ju);

            println!(
                "{ad:<18} (mwt={n_mwt}, harf={n_harf}, boz={n_boz}):\n  lemma: Baz {bl_m:.3}%(±{bl_s:.3}) -> J2 {jl_m:.3}%(±{jl_s:.3}) Δ={:+.3}pp | b={},c={},p={}\n  kok  : Baz {bk_m:.3}%(±{bk_s:.3}) -> J2 {jk_m:.3}%(±{jk_s:.3}) Δ={:+.3}pp | b={},c={},p={}\n  yuzey: Baz {by_m:.3}%(±{by_s:.3}) -> J2 {jy_m:.3}%(±{jy_s:.3}) Δ={:+.3}pp (bozuk: {bby:.2}%->{jby:.2}%) | b={},c={},p={}\n  upos : Baz {bu_m:.3}% -> J2 {ju_m:.3}% Δ={:+.3}pp | b={},c={},p={}",
                jl_m - bl_m,
                bc_lem.0,
                bc_lem.1,
                format_p(bc_lem.0, bc_lem.1),
                jk_m - bk_m,
                bc_kok.0,
                bc_kok.1,
                format_p(bc_kok.0, bc_kok.1),
                jy_m - by_m,
                bc_yuz.0,
                bc_yuz.1,
                format_p(bc_yuz.0, bc_yuz.1),
                ju_m - bu_m,
                bc_upos.0,
                bc_upos.1,
                format_p(bc_upos.0, bc_upos.1),
            );
        }

        let pcts = |v: &[(usize, usize)]| -> (f64, f64) {
            let p: Vec<f64> = v
                .iter()
                .map(|&(a, b)| 100.0 * a as f64 / b.max(1) as f64)
                .collect();
            mean_std(&p)
        };
        let (bl_m, bl_s) = pcts(&mik_baz_lem_seeds);
        let (jl_m, jl_s) = pcts(&mik_j2_lem_seeds);
        let (bk_m, bk_s) = pcts(&mik_baz_kok_seeds);
        let (jk_m, jk_s) = pcts(&mik_j2_kok_seeds);
        let (by_m, by_s) = pcts(&mik_baz_yuz_seeds);
        let (jy_m, jy_s) = pcts(&mik_j2_yuz_seeds);
        let (bu_m, _) = pcts(&mik_baz_upos_seeds);
        let (ju_m, _) = pcts(&mik_j2_upos_seeds);
        let bc_lem = esli_bc(&mik_baz_lem_s42, &mik_j2_lem_s42);
        let bc_kok = esli_bc(&mik_baz_kok_s42, &mik_j2_kok_s42);
        let bc_yuz = esli_bc(&mik_baz_yuz_s42, &mik_j2_yuz_s42);
        let bc_upos = esli_bc(&mik_baz_upos_s42, &mik_j2_upos_s42);

        println!(
            "4-KÜME MİKRO (mwt={}, harf={}):\n  lemma: Baz {bl_m:.3}%(±{bl_s:.3}) -> J2 {jl_m:.3}%(±{jl_s:.3}) Δ={:+.3}pp | b={},c={},p={}\n  kok  : Baz {bk_m:.3}%(±{bk_s:.3}) -> J2 {jk_m:.3}%(±{jk_s:.3}) Δ={:+.3}pp | b={},c={},p={}\n  yuzey: Baz {by_m:.3}%(±{by_s:.3}) -> J2 {jy_m:.3}%(±{jy_s:.3}) Δ={:+.3}pp | b={},c={},p={}\n  upos : Baz {bu_m:.3}% -> J2 {ju_m:.3}% Δ={:+.3}pp | b={},c={},p={}",
            mik_baz_upos_s42.len(),
            mik_baz_lem_s42.len(),
            jl_m - bl_m,
            bc_lem.0,
            bc_lem.1,
            format_p(bc_lem.0, bc_lem.1),
            jk_m - bk_m,
            bc_kok.0,
            bc_kok.1,
            format_p(bc_kok.0, bc_kok.1),
            jy_m - by_m,
            bc_yuz.0,
            bc_yuz.1,
            format_p(bc_yuz.0, bc_yuz.1),
            ju_m - bu_m,
            bc_upos.0,
            bc_upos.1,
            format_p(bc_upos.0, bc_upos.1),
        );
    }
}

fn hiz_cumleleri_yukle(yol: &str) -> (Vec<Vec<String>>, Vec<Vec<String>>, usize) {
    let metin = std::fs::read_to_string(yol).expect("hız dosyası okunamadı");
    let temiz_cumleler: Vec<Vec<String>> = metin
        .lines()
        .flat_map(kokek_core::sentences)
        .map(|s| {
            kokek_core::tokenize(s)
                .into_iter()
                .map(|sp| sp.text.to_owned())
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty())
        .collect();
    let mut rng = Rng64::new(42);
    let boz50_cumleler: Vec<Vec<String>> = temiz_cumleler
        .iter()
        .map(|cm| cumle_boz(cm, 0.50, &mut rng))
        .collect();
    let tok_say: usize = temiz_cumleler.iter().map(Vec::len).sum();
    (temiz_cumleler, boz50_cumleler, tok_say)
}

fn hiz_kiyas(yol: &str, c: &Cozumleyici) {
    let (temiz_cumleler, boz50_cumleler, tok_say) = hiz_cumleleri_yukle(yol);
    println!("=== Flexible Hız Kıyası (n_tok={tok_say}, 5 koşu medyan) ===");
    for (ad, kum) in [
        ("0% temiz", &temiz_cumleler),
        ("50% karma", &boz50_cumleler),
    ] {
        for (p_ad, pol) in [
            ("LegacyBinary", EvalPol::Legacy),
            ("J2-Default", EvalPol::Policy(FlexiblePolicy::DEFAULT)),
        ] {
            let mut sureler = [0.0f64; 5];
            for s in &mut sureler {
                let t0 = Instant::now();
                let mut say = 0usize;
                for cm in kum {
                    let d: Vec<&str> = cm.iter().map(String::as_str).collect();
                    let (_, _, _, sec) = match pol {
                        EvalPol::Legacy => c.disambiguate_flexible_legacy(&d),
                        EvalPol::Policy(p) => c.disambiguate_flexible_policy(&d, p),
                    };
                    say += sec.len();
                }
                std::hint::black_box(say);
                *s = t0.elapsed().as_secs_f64();
            }
            sureler.sort_by(|a, b| a.total_cmp(b));
            let med = sureler[2];
            println!(
                "  {ad:<10} | {p_ad:<12} | medyan {:7.2} ms [{:6.2}–{:6.2}] | {:>9.0} tok/sn",
                med * 1000.0,
                sureler[0] * 1000.0,
                sureler[4] * 1000.0,
                tok_say as f64 / med
            );
        }
    }
}

fn perf_flex(kip: &str, gurultu: &str, yol: &str, c: &Cozumleyici) {
    let (temiz, boz50, tok_say) = hiz_cumleleri_yukle(yol);
    let kum = match gurultu {
        "0" => &temiz,
        "50" => &boz50,
        other => panic!("bilinmeyen gürültü: {other} (0 | 50)"),
    };
    let pol = match kip {
        "legacy" => EvalPol::Legacy,
        "j2" => EvalPol::Policy(FlexiblePolicy::DEFAULT),
        other => panic!("bilinmeyen kip: {other} (legacy | j2)"),
    };
    let t0 = Instant::now();
    let mut say = 0usize;
    for cm in kum {
        let d: Vec<&str> = cm.iter().map(String::as_str).collect();
        let (_, _, _, sec) = match pol {
            EvalPol::Legacy => c.disambiguate_flexible_legacy(&d),
            EvalPol::Policy(p) => c.disambiguate_flexible_policy(&d, p),
        };
        say += sec.len();
    }
    std::hint::black_box(say);
    let d = t0.elapsed().as_secs_f64();
    eprintln!(
        "perf-flex {kip} {gurultu}%: {tok_say} tok · {:.0} tok/sn ({:.2} ms)",
        tok_say as f64 / d,
        d * 1000.0
    );
}

fn yukle_analizor_tam(
    kkl1_yol: Option<&str>,
    secim_yol: &str,
    upos_yol: Option<&str>,
) -> Cozumleyici {
    let secim_bayt = std::fs::read(secim_yol).expect("secim.kkm1 okunamadı");
    let mut b = AnalyzerBuilder::new()
        .with_analysis_model_bytes(secim_bayt)
        .expect("secim.kkm1 doğrulanamadı");
    if let Some(ky) = kkl1_yol {
        let kkl1_bayt = std::fs::read(ky).expect("lexicon.kkl1 okunamadı");
        b = b.with_lexicon_bytes(kkl1_bayt);
    }
    if let Some(uy) = upos_yol {
        let upos_bayt = std::fs::read(uy).expect("upos.kkm1 okunamadı");
        b = b
            .with_upos_model_bytes(upos_bayt)
            .expect("upos.kkm1 doğrulanamadı");
    }
    b.build().expect("Analyzer kurulamadı")
}

fn yukle_analizor(secim_yol: &str, upos_yol: Option<&str>) -> Cozumleyici {
    yukle_analizor_tam(None, secim_yol, upos_yol)
}

fn trmor_siki_degerlendir(
    c: &Cozumleyici,
    cumleler: &[TrmorCumle],
    en_uyum: &[Vec<Option<i32>>],
) -> TrmorSonuc {
    let mut kok_v = Vec::new();
    let mut tam_v = Vec::new();
    let mut siki_v = Vec::new();
    let mut yuzey_v = Vec::new();
    let t0 = Instant::now();
    for (cm, ep_satir) in cumleler.iter().zip(en_uyum) {
        let dilim: Vec<&str> = cm.kelimeler.iter().map(String::as_str).collect();
        let secilen = c.disambiguate(&dilim);
        for (i, g) in cm.altin.iter().enumerate() {
            let Some(g) = g.as_ref() else { continue };
            let sec = secilen[i].as_ref();
            let ok_kok = sec.is_some_and(|a| dogru_kok(a, &g.kok));
            let ok_tam = match (sec, ep_satir[i]) {
                (Some(a), Some(ep)) => ok_kok && uyum_puani(a, g) == ep,
                _ => false,
            };
            let ok_siki = sec.is_some_and(|a| siki_tam_uyum(a, g));
            kok_v.push(u8::from(ok_kok));
            tam_v.push(u8::from(ok_tam));
            siki_v.push(u8::from(ok_siki));
            yuzey_v.push(1);
        }
    }
    TrmorSonuc {
        n: kok_v.len(),
        kok_v,
        tam_v,
        siki_v,
        yuzey_v,
        bozuk_n: 0,
        bozuk_yuzey: 0,
        sure_ms: t0.elapsed().as_secs_f64() * 1000.0,
    }
}

fn esyazimli_raporla(
    baslik: &str,
    cumleler: &[TrmorCumle],
    bozuk_cumleler: &[Vec<String>],
    baz_c: &Cozumleyici,
    aday_c: &Cozumleyici,
    pol: EvalPol,
) {
    let mut kazanc: BTreeMap<(String, String), (usize, usize, usize)> = BTreeMap::new();
    let mut fp_ornek = Vec::new();
    for (cm, bozuk) in cumleler.iter().zip(bozuk_cumleler) {
        let dilim: Vec<&str> = bozuk.iter().map(String::as_str).collect();
        let (ad_b, yuz_b, _, sec_b) = match pol {
            EvalPol::Legacy => baz_c.disambiguate_flexible_legacy(&dilim),
            EvalPol::Policy(p) => baz_c.disambiguate_flexible_policy(&dilim, p),
        };
        let (ad_a, yuz_a, _, sec_a) = match pol {
            EvalPol::Legacy => aday_c.disambiguate_flexible_legacy(&dilim),
            EvalPol::Policy(p) => aday_c.disambiguate_flexible_policy(&dilim, p),
        };
        for (i, g) in cm.altin.iter().enumerate() {
            let Some(g) = g.as_ref() else { continue };
            let ok_b = sec_b[i]
                .map(|idx| &ad_b[i][idx])
                .is_some_and(|a| dogru_kok(a, &g.kok));
            let ok_a = sec_a[i]
                .map(|idx| &ad_a[i][idx])
                .is_some_and(|a| dogru_kok(a, &g.kok));
            if bozuk[i] != cm.kelimeler[i] {
                let key = (kucult(&bozuk[i]), kucult(&cm.kelimeler[i]));
                let ent = kazanc.entry(key).or_insert((0, 0, 0));
                ent.0 += 1;
                if !ok_b && ok_a {
                    ent.1 += 1;
                } else if ok_b && !ok_a {
                    ent.2 += 1;
                }
            } else if ok_b && !ok_a && yuz_a[i].as_ref() != cm.kelimeler[i].as_str() {
                fp_ornek.push(format!(
                    "{}->{}(baz={})",
                    cm.kelimeler[i], yuz_a[i], yuz_b[i]
                ));
            }
        }
    }
    let mut sirali: Vec<_> = kazanc
        .iter()
        .filter(|&(_, &(_, b, c))| b > 0 || c > 0)
        .map(|((boz, temiz), &(n, b, c))| (b as isize - c as isize, boz, temiz, n, b, c))
        .collect();
    sirali.sort_by(|x, y| y.0.cmp(&x.0).then_with(|| y.4.cmp(&x.4)));
    println!("  [{baslik}] En yüksek eşyazımlı kök kazanımları (bozuk->temiz: net, +b/-c, n):");
    for (net, boz, temiz, n, b, c) in sirali.iter().take(20) {
        println!("    {boz:<16} -> {temiz:<16} | net={net:+4} (+{b}/-{c}, n={n})");
    }
    let mut gerileyen: Vec<_> = sirali.iter().filter(|x| x.0 < 0).collect();
    gerileyen.sort_by_key(|x| x.0);
    if !gerileyen.is_empty() {
        println!("  [{baslik}] En çok gerileyen bozuk kelimeler:");
        for (net, boz, temiz, n, b, c) in gerileyen.iter().take(8) {
            println!("    {boz:<16} -> {temiz:<16} | net={net:+4} (+{b}/-{c}, n={n})");
        }
    }
    if !fp_ornek.is_empty() {
        let goster: Vec<&str> = fp_ornek.iter().take(12).map(String::as_str).collect();
        println!(
            "  [{baslik}] Bozulmamış tokenda yeni yanlış yeniden yazım sayısı={} (ör: {})",
            fp_ornek.len(),
            goster.join(", ")
        );
    }
}

fn j1_dev_karsilastir(trmor_yol: &str, baz_yol: &str, aday_yollar: &[String]) {
    let dev = trmor_oku(trmor_yol, 8);
    let baz_c = yukle_analizor(baz_yol, None);
    let en_uyum = trmor_en_uyum_hazirla(&baz_c, &dev);
    let tohumlar_3 = [42u64, 43, 44];

    // Bozuk kopyaları tek seferde kur (tüm adaylar birebir aynı girdide ölçülür).
    let bozuk_0: Vec<Vec<String>> = dev.iter().map(|cm| cm.kelimeler.clone()).collect();
    let bozuk_25: Vec<Vec<Vec<String>>> = tohumlar_3
        .iter()
        .map(|&s| {
            let mut rng = Rng64::new(s);
            dev.iter()
                .map(|cm| cumle_boz(&cm.kelimeler, 0.25, &mut rng))
                .collect()
        })
        .collect();
    let bozuk_50: Vec<Vec<Vec<String>>> = tohumlar_3
        .iter()
        .map(|&s| {
            let mut rng = Rng64::new(s);
            dev.iter()
                .map(|cm| cumle_boz(&cm.kelimeler, 0.50, &mut rng))
                .collect()
        })
        .collect();
    let bozuk_100: Vec<Vec<String>> = {
        let mut rng = Rng64::new(42);
        dev.iter()
            .map(|cm| cumle_boz(&cm.kelimeler, 1.0, &mut rng))
            .collect()
    };

    let baz_siki = trmor_siki_degerlendir(&baz_c, &dev, &en_uyum);
    let baz_f0 = trmor_degerlendir(
        &baz_c,
        &dev,
        &en_uyum,
        &bozuk_0,
        EvalPol::Policy(FlexiblePolicy::DEFAULT),
    );
    let baz_f25: Vec<TrmorSonuc> = bozuk_25
        .iter()
        .map(|bk| {
            trmor_degerlendir(
                &baz_c,
                &dev,
                &en_uyum,
                bk,
                EvalPol::Policy(FlexiblePolicy::DEFAULT),
            )
        })
        .collect();
    let baz_f50: Vec<TrmorSonuc> = bozuk_50
        .iter()
        .map(|bk| {
            trmor_degerlendir(
                &baz_c,
                &dev,
                &en_uyum,
                bk,
                EvalPol::Policy(FlexiblePolicy::DEFAULT),
            )
        })
        .collect();
    let baz_f100 = trmor_degerlendir(
        &baz_c,
        &dev,
        &en_uyum,
        &bozuk_100,
        EvalPol::Policy(FlexiblePolicy::DEFAULT),
    );

    let ort_pct = |v: &[TrmorSonuc], f: fn(&TrmorSonuc) -> f64| -> (f64, f64) {
        let xs: Vec<f64> = v.iter().map(f).collect();
        mean_std(&xs)
    };
    let fk = |r: &TrmorSonuc| TrmorSonuc::pct(&r.kok_v);
    let ft = |r: &TrmorSonuc| TrmorSonuc::pct(&r.tam_v);
    let fs = |r: &TrmorSonuc| TrmorSonuc::pct(&r.siki_v);
    let fy = |r: &TrmorSonuc| TrmorSonuc::pct(&r.yuzey_v);
    let fby = |r: &TrmorSonuc| 100.0 * r.bozuk_yuzey as f64 / r.bozuk_n.max(1) as f64;

    println!(
        "=== J1 AŞAMA A — TrMor2018 <DOC> DEV KARŞILAŞTIRMASI (b%10==8, {} cümle, n={}) ===",
        dev.len(),
        baz_siki.n
    );
    println!(
        "BAZ ({baz_yol}):\n  Strict 0% : kok={:.4}% | tam={:.4}% | siki={:.4}%\n  Flex   0% : kok={:.4}% | tam={:.4}% | siki={:.4}% | yuz={:.4}%\n  Flex  25% : kok={:.4}% | tam={:.4}% | yuz={:.4}% (boz={:.2}%)\n  Flex  50% : kok={:.4}% | tam={:.4}% | yuz={:.4}% (boz={:.2}%)\n  Flex 100% : kok={:.4}% | tam={:.4}% | yuz={:.4}% (boz={:.2}%)",
        fk(&baz_siki),
        ft(&baz_siki),
        fs(&baz_siki),
        fk(&baz_f0),
        ft(&baz_f0),
        fs(&baz_f0),
        fy(&baz_f0),
        ort_pct(&baz_f25, fk).0,
        ort_pct(&baz_f25, ft).0,
        ort_pct(&baz_f25, fy).0,
        ort_pct(&baz_f25, fby).0,
        ort_pct(&baz_f50, fk).0,
        ort_pct(&baz_f50, ft).0,
        ort_pct(&baz_f50, fy).0,
        ort_pct(&baz_f50, fby).0,
        fk(&baz_f100),
        ft(&baz_f100),
        fy(&baz_f100),
        fby(&baz_f100),
    );

    for yol in aday_yollar {
        let bayt_len = std::fs::metadata(yol).map(|m| m.len()).unwrap_or(0);
        let c = yukle_analizor(yol, None);
        let r_siki = trmor_siki_degerlendir(&c, &dev, &en_uyum);
        let r_f0 = trmor_degerlendir(
            &c,
            &dev,
            &en_uyum,
            &bozuk_0,
            EvalPol::Policy(FlexiblePolicy::DEFAULT),
        );
        let r_f25: Vec<TrmorSonuc> = bozuk_25
            .iter()
            .map(|bk| {
                trmor_degerlendir(
                    &c,
                    &dev,
                    &en_uyum,
                    bk,
                    EvalPol::Policy(FlexiblePolicy::DEFAULT),
                )
            })
            .collect();
        let r_f50: Vec<TrmorSonuc> = bozuk_50
            .iter()
            .map(|bk| {
                trmor_degerlendir(
                    &c,
                    &dev,
                    &en_uyum,
                    bk,
                    EvalPol::Policy(FlexiblePolicy::DEFAULT),
                )
            })
            .collect();
        let r_f100 = trmor_degerlendir(
            &c,
            &dev,
            &en_uyum,
            &bozuk_100,
            EvalPol::Policy(FlexiblePolicy::DEFAULT),
        );

        let (sk_b, sk_c) = esli_bc(&baz_siki.kok_v, &r_siki.kok_v);
        let (st_b, st_c) = esli_bc(&baz_siki.tam_v, &r_siki.tam_v);
        let (f0k_b, f0k_c) = esli_bc(&baz_f0.kok_v, &r_f0.kok_v);
        let (f0t_b, f0t_c) = esli_bc(&baz_f0.tam_v, &r_f0.tam_v);
        let (f0y_b, f0y_c) = esli_bc(&baz_f0.yuzey_v, &r_f0.yuzey_v);
        let (f25k_b, f25k_c) = esli_bc(&baz_f25[0].kok_v, &r_f25[0].kok_v);
        let (f50k_b, f50k_c) = esli_bc(&baz_f50[0].kok_v, &r_f50[0].kok_v);
        let (f50t_b, f50t_c) = esli_bc(&baz_f50[0].tam_v, &r_f50[0].tam_v);
        let (f50y_b, f50y_c) = esli_bc(&baz_f50[0].yuzey_v, &r_f50[0].yuzey_v);
        let (f100k_b, f100k_c) = esli_bc(&baz_f100.kok_v, &r_f100.kok_v);
        let (f100t_b, f100t_c) = esli_bc(&baz_f100.tam_v, &r_f100.tam_v);
        let (f100y_b, f100y_c) = esli_bc(&baz_f100.yuzey_v, &r_f100.yuzey_v);

        // `0%` temizde Flexible'ın Strict'e göre sapmasını ölç.
        let (fs_diff_k_b, fs_diff_k_c) = esli_bc(&r_siki.kok_v, &r_f0.kok_v);

        println!("\nADAY ({yol}, {bayt_len} B):");
        println!(
            "  Strict 0% : kok={:.4}% (Δ={:+.4}pp, b={sk_b},c={sk_c},p={}) | tam={:.4}% (Δ={:+.4}pp, b={st_b},c={st_c},p={}) | siki={:.4}% (Δ={:+.4}pp)",
            fk(&r_siki),
            fk(&r_siki) - fk(&baz_siki),
            format_p(sk_b, sk_c),
            ft(&r_siki),
            ft(&r_siki) - ft(&baz_siki),
            format_p(st_b, st_c),
            fs(&r_siki),
            fs(&r_siki) - fs(&baz_siki),
        );
        println!(
            "  Flex   0% : kok={:.4}% (Δ={:+.4}pp, b={f0k_b},c={f0k_c},p={}) | tam={:.4}% (Δ={:+.4}pp, b={f0t_b},c={f0t_c},p={}) | yuz={:.4}% (Δ={:+.4}pp, b={f0y_b},c={f0y_c}) | Flex-Strict kok b={fs_diff_k_b},c={fs_diff_k_c}",
            fk(&r_f0),
            fk(&r_f0) - fk(&baz_f0),
            format_p(f0k_b, f0k_c),
            ft(&r_f0),
            ft(&r_f0) - ft(&baz_f0),
            format_p(f0t_b, f0t_c),
            fy(&r_f0),
            fy(&r_f0) - fy(&baz_f0),
        );
        println!(
            "  Flex  25% : kok={:.4}% (Δ={:+.4}pp, t42 b={f25k_b},c={f25k_c},p={}) | tam={:.4}% (Δ={:+.4}pp) | yuz={:.4}% (Δ={:+.4}pp, boz={:.2}%)",
            ort_pct(&r_f25, fk).0,
            ort_pct(&r_f25, fk).0 - ort_pct(&baz_f25, fk).0,
            format_p(f25k_b, f25k_c),
            ort_pct(&r_f25, ft).0,
            ort_pct(&r_f25, ft).0 - ort_pct(&baz_f25, ft).0,
            ort_pct(&r_f25, fy).0,
            ort_pct(&r_f25, fy).0 - ort_pct(&baz_f25, fy).0,
            ort_pct(&r_f25, fby).0,
        );
        println!(
            "  Flex  50% : kok={:.4}% (Δ={:+.4}pp, t42 b={f50k_b},c={f50k_c},p={}) | tam={:.4}% (Δ={:+.4}pp, b={f50t_b},c={f50t_c},p={}) | yuz={:.4}% (Δ={:+.4}pp, boz={:.2}%, b={f50y_b},c={f50y_c},p={})",
            ort_pct(&r_f50, fk).0,
            ort_pct(&r_f50, fk).0 - ort_pct(&baz_f50, fk).0,
            format_p(f50k_b, f50k_c),
            ort_pct(&r_f50, ft).0,
            ort_pct(&r_f50, ft).0 - ort_pct(&baz_f50, ft).0,
            format_p(f50t_b, f50t_c),
            ort_pct(&r_f50, fy).0,
            ort_pct(&r_f50, fy).0 - ort_pct(&baz_f50, fy).0,
            ort_pct(&r_f50, fby).0,
            format_p(f50y_b, f50y_c),
        );
        println!(
            "  Flex 100% : kok={:.4}% (Δ={:+.4}pp, b={f100k_b},c={f100k_c},p={}) | tam={:.4}% (Δ={:+.4}pp, b={f100t_b},c={f100t_c},p={}) | yuz={:.4}% (Δ={:+.4}pp, boz={:.2}%, b={f100y_b},c={f100y_c},p={})",
            fk(&r_f100),
            fk(&r_f100) - fk(&baz_f100),
            format_p(f100k_b, f100k_c),
            ft(&r_f100),
            ft(&r_f100) - ft(&baz_f100),
            format_p(f100t_b, f100t_c),
            fy(&r_f100),
            fy(&r_f100) - fy(&baz_f100),
            fby(&r_f100),
            format_p(f100y_b, f100y_c),
        );
        if std::env::var("ESYAZIMLI").ok().as_deref() == Some("1") {
            esyazimli_raporla(
                "dev-50%",
                &dev,
                &bozuk_50[0],
                &baz_c,
                &c,
                EvalPol::Policy(FlexiblePolicy::DEFAULT),
            );
            esyazimli_raporla(
                "dev-100%",
                &dev,
                &bozuk_100,
                &baz_c,
                &c,
                EvalPol::Policy(FlexiblePolicy::DEFAULT),
            );
        }
    }
}

fn j1_test_trmor_3yollu(trmor_yol: &str, temiz_kkm1: &str, j1_kkm1: &str, j1_bin: &str) {
    let test = trmor_oku(trmor_yol, 9);
    let temiz_c = yukle_analizor(temiz_kkm1, None);
    let j1_c = yukle_analizor(j1_kkm1, None);
    let en_uyum = trmor_en_uyum_hazirla(&temiz_c, &test);
    let tohumlar_5 = [42u64, 43, 44, 45, 46];

    println!(
        "=== J1 AŞAMA C.1 — TrMor2018 <DOC> KİLİTLİ TEST 3-YOLLU AYRIŞTIRMA (b%10==9, {} cümle) ===",
        test.len()
    );

    // 1. Strict 0% temiz kıyas + i16 sadakati
    let s_temiz = trmor_siki_degerlendir(&temiz_c, &test, &en_uyum);
    let s_j1 = trmor_siki_degerlendir(&j1_c, &test, &en_uyum);
    let (sk_b, sk_c) = esli_bc(&s_temiz.kok_v, &s_j1.kok_v);
    let (st_b, st_c) = esli_bc(&s_temiz.tam_v, &s_j1.tam_v);
    let (ss_b, ss_c) = esli_bc(&s_temiz.siki_v, &s_j1.siki_v);
    println!(
        "\n--- Strict 0% Temiz (s8-j7 temiz vs s8-j1 gürültü-artırımlı, n={}) ---",
        s_temiz.n
    );
    println!(
        "  Kök      : temiz {:.4}% | J1 {:.4}% | Δ={:+.4} pp | McNemar b={sk_b}, c={sk_c}, p={}",
        TrmorSonuc::pct(&s_temiz.kok_v),
        TrmorSonuc::pct(&s_j1.kok_v),
        TrmorSonuc::pct(&s_j1.kok_v) - TrmorSonuc::pct(&s_temiz.kok_v),
        format_p(sk_b, sk_c)
    );
    println!(
        "  tam_uyum : temiz {:.4}% | J1 {:.4}% | Δ={:+.4} pp | McNemar b={st_b}, c={st_c}, p={}",
        TrmorSonuc::pct(&s_temiz.tam_v),
        TrmorSonuc::pct(&s_j1.tam_v),
        TrmorSonuc::pct(&s_j1.tam_v) - TrmorSonuc::pct(&s_temiz.tam_v),
        format_p(st_b, st_c)
    );
    println!(
        "  tam_siki : temiz {:.4}% | J1 {:.4}% | Δ={:+.4} pp | McNemar b={ss_b}, c={ss_c}, p={}",
        TrmorSonuc::pct(&s_temiz.siki_v),
        TrmorSonuc::pct(&s_j1.siki_v),
        TrmorSonuc::pct(&s_j1.siki_v) - TrmorSonuc::pct(&s_temiz.siki_v),
        format_p(ss_b, ss_c)
    );

    // 2. i16 sadakati (secim.bin f32 vs secim.kkm1 i16)
    let j1_bin_bytes = std::fs::read(j1_bin).expect("j1 secim.bin okunamadı");
    let j1_f32 = Model::baytlardan(&j1_bin_bytes);
    let (mut tok_tumu, mut tok_ayni, mut tok_altin, mut tok_altin_ayni) = (0usize, 0, 0, 0);
    for cm in &test {
        let dilim: Vec<&str> = cm.kelimeler.iter().map(String::as_str).collect();
        let adaylar: Vec<Vec<Analiz>> = dilim.iter().map(|w| j1_c.analyze(w)).collect();
        let cu = Cumle::new(&dilim);
        let s_f32 = j1_f32.sec_viterbi(&cu, &adaylar);
        let s_i16 = j1_c.disambiguate_detailed(&dilim);
        for (i, g) in cm.altin.iter().enumerate() {
            if !adaylar[i].is_empty() {
                tok_tumu += 1;
                if s_f32[i] == s_i16[i].0 {
                    tok_ayni += 1;
                }
            }
            if g.is_some() {
                tok_altin += 1;
                if s_f32[i] == s_i16[i].0 {
                    tok_altin_ayni += 1;
                }
            }
        }
    }
    println!(
        "  i16 Sadakati (f32 vs kkm1): altın {tok_altin_ayni}/{tok_altin} ({:.4}%) · tüm adaylı {tok_ayni}/{tok_tumu} ({:.4}%)",
        100.0 * tok_altin_ayni as f64 / tok_altin.max(1) as f64,
        100.0 * tok_ayni as f64 / tok_tumu.max(1) as f64,
    );

    // 3. 3-yollu: (1) Legacy+temiz, (2) J2+temiz, (3) J2+J1
    for &(ad, rate, multi) in &[
        ("0%", 0.0, false),
        ("25%", 0.25, true),
        ("50%", 0.50, true),
        ("100%", 1.0, false),
    ] {
        let seeds: &[u64] = if multi { &tohumlar_5 } else { &[42] };
        let (mut l_k, mut l_t, mut l_s, mut l_y, mut l_by) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (mut j2_k, mut j2_t, mut j2_s, mut j2_y, mut j2_by) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (mut j1_k, mut j1_t, mut j1_s, mut j1_y, mut j1_by) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut bc_vs_j2 = ((0, 0), (0, 0), (0, 0), (0, 0));
        let mut bc_vs_leg = ((0, 0), (0, 0), (0, 0), (0, 0));
        let mut n_tok = 0usize;
        let mut n_boz = 0usize;
        let mut boz_s42: Vec<Vec<String>> = Vec::new();

        for (si, &seed) in seeds.iter().enumerate() {
            let mut rng = Rng64::new(seed);
            let bozuk: Vec<Vec<String>> = test
                .iter()
                .map(|cm| cumle_boz(&cm.kelimeler, rate, &mut rng))
                .collect();
            let rl = trmor_degerlendir(&temiz_c, &test, &en_uyum, &bozuk, EvalPol::Legacy);
            let r2 = trmor_degerlendir(
                &temiz_c,
                &test,
                &en_uyum,
                &bozuk,
                EvalPol::Policy(FlexiblePolicy::DEFAULT),
            );
            let r1 = trmor_degerlendir(
                &j1_c,
                &test,
                &en_uyum,
                &bozuk,
                EvalPol::Policy(FlexiblePolicy::DEFAULT),
            );
            if si == 0 {
                n_tok = rl.n;
                n_boz = rl.bozuk_n;
                bc_vs_j2 = (
                    esli_bc(&r2.kok_v, &r1.kok_v),
                    esli_bc(&r2.tam_v, &r1.tam_v),
                    esli_bc(&r2.siki_v, &r1.siki_v),
                    esli_bc(&r2.yuzey_v, &r1.yuzey_v),
                );
                bc_vs_leg = (
                    esli_bc(&rl.kok_v, &r1.kok_v),
                    esli_bc(&rl.tam_v, &r1.tam_v),
                    esli_bc(&rl.siki_v, &r1.siki_v),
                    esli_bc(&rl.yuzey_v, &r1.yuzey_v),
                );
                if matches!(ad, "50%" | "100%") {
                    boz_s42 = bozuk;
                }
            }
            for (r, kv, tv, sv, yv, byv) in [
                (&rl, &mut l_k, &mut l_t, &mut l_s, &mut l_y, &mut l_by),
                (&r2, &mut j2_k, &mut j2_t, &mut j2_s, &mut j2_y, &mut j2_by),
                (&r1, &mut j1_k, &mut j1_t, &mut j1_s, &mut j1_y, &mut j1_by),
            ] {
                kv.push(TrmorSonuc::pct(&r.kok_v));
                tv.push(TrmorSonuc::pct(&r.tam_v));
                sv.push(TrmorSonuc::pct(&r.siki_v));
                yv.push(TrmorSonuc::pct(&r.yuzey_v));
                byv.push(100.0 * r.bozuk_yuzey as f64 / r.bozuk_n.max(1) as f64);
            }
        }
        println!(
            "\n--- TrMor Test Gürültü {ad} (n={n_tok}, boz={n_boz}, {} tohum) ---",
            seeds.len()
        );
        for (m_ad, lv, j2v, j1v, bc2, bcl) in [
            ("Kök      ", &l_k, &j2_k, &j1_k, bc_vs_j2.0, bc_vs_leg.0),
            ("tam_uyum ", &l_t, &j2_t, &j1_t, bc_vs_j2.1, bc_vs_leg.1),
            ("tam_siki ", &l_s, &j2_s, &j1_s, bc_vs_j2.2, bc_vs_leg.2),
            ("Yüzey    ", &l_y, &j2_y, &j1_y, bc_vs_j2.3, bc_vs_leg.3),
        ] {
            let (lm, ls) = mean_std(lv);
            let (m2, s2) = mean_std(j2v);
            let (m1, s1) = mean_std(j1v);
            println!(
                "  {m_ad}: Leg {lm:.4}%(±{ls:.4}) | J2 {m2:.4}%(±{s2:.4}) | J2+J1 {m1:.4}%(±{s1:.4}) | Δ(J1-J2)={:+.4}pp [b={},c={},p={}] | Δ(J1-Leg)={:+.4}pp [b={},c={},p={}]",
                m1 - m2,
                bc2.0,
                bc2.1,
                format_p(bc2.0, bc2.1),
                m1 - lm,
                bcl.0,
                bcl.1,
                format_p(bcl.0, bcl.1),
            );
        }
        if n_boz > 0 {
            let (lm, _) = mean_std(&l_by);
            let (m2, _) = mean_std(&j2_by);
            let (m1, _) = mean_std(&j1_by);
            println!(
                "  BozYüzey : Leg {lm:.4}% | J2 {m2:.4}% | J2+J1 {m1:.4}% | Δ(J1-J2)={:+.4}pp | Δ(J1-Leg)={:+.4}pp",
                m1 - m2,
                m1 - lm
            );
        }
        if !boz_s42.is_empty() {
            esyazimli_raporla(
                &format!("test-{ad} J2->J2+J1"),
                &test,
                &boz_s42,
                &temiz_c,
                &j1_c,
                EvalPol::Policy(FlexiblePolicy::DEFAULT),
            );
        }
    }
}

fn j1_test_ud_kilitli(
    temiz_secim: &str,
    eski_upos: &str,
    j1_secim: &str,
    yeni_upos: &str,
    yollar: &[String],
) {
    let temiz_c = yukle_analizor(temiz_secim, Some(eski_upos));
    let j1_c = yukle_analizor(j1_secim, Some(yeni_upos));
    let tohumlar_5 = [42u64, 43, 44, 45, 46];
    let kumeler: Vec<(String, Vec<UdCumle>)> = yollar
        .iter()
        .map(|y| {
            let ad = std::path::Path::new(y)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(y)
                .to_string();
            (ad, ud_oku(y))
        })
        .collect();

    println!("=== J1 AŞAMA C.2 — UD 2.18 TEST (J2+temiz vs J2+J1, 3-yollu) ===");
    for &(g_ad, rate, multi) in &[
        ("0%", 0.0, false),
        ("25%", 0.25, true),
        ("50%", 0.50, true),
        ("100%", 1.0, false),
    ] {
        let seeds: &[u64] = if multi { &tohumlar_5 } else { &[42] };
        println!(
            "\n==================== UD Gürültü: {g_ad} ({} tohum) ====================",
            seeds.len()
        );
        let mut mik_leg_s42 = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut mik_j2_s42 = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut mik_j1_s42 = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut mik_leg_seeds = vec![[(0usize, 0usize); 4]; seeds.len()];
        let mut mik_j2_seeds = vec![[(0usize, 0usize); 4]; seeds.len()];
        let mut mik_j1_seeds = vec![[(0usize, 0usize); 4]; seeds.len()];

        for (ad, cumleler) in &kumeler {
            let mut leg_m = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
            let mut j2_m = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
            let mut j1_m = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
            let mut bc2 = [(0, 0); 4];
            let mut bcl = [(0, 0); 4];
            let (mut n_harf, mut n_mwt, mut n_boz) = (0, 0, 0);
            let (mut lby, mut by2, mut by1) = (0.0, 0.0, 0.0);

            for (si, &seed) in seeds.iter().enumerate() {
                let mut rng = Rng64::new(seed);
                let bozuk: Vec<Vec<String>> = cumleler
                    .iter()
                    .map(|cm| cumle_boz(&cm.kelimeler, rate, &mut rng))
                    .collect();
                let el = ud_degerlendir(&temiz_c, cumleler, &bozuk, EvalPol::Legacy);
                let e2 = ud_degerlendir(
                    &temiz_c,
                    cumleler,
                    &bozuk,
                    EvalPol::Policy(FlexiblePolicy::DEFAULT),
                );
                let e1 = ud_degerlendir(
                    &j1_c,
                    cumleler,
                    &bozuk,
                    EvalPol::Policy(FlexiblePolicy::DEFAULT),
                );
                if si == 0 {
                    n_harf = el.lem_v.len();
                    n_mwt = el.upos_v.len();
                    n_boz = el.bozuk_n;
                    lby = 100.0 * el.bozuk_yuzey as f64 / el.bozuk_n.max(1) as f64;
                    by2 = 100.0 * e2.bozuk_yuzey as f64 / e2.bozuk_n.max(1) as f64;
                    by1 = 100.0 * e1.bozuk_yuzey as f64 / e1.bozuk_n.max(1) as f64;
                    bc2 = [
                        esli_bc(&e2.lem_v, &e1.lem_v),
                        esli_bc(&e2.kok_v, &e1.kok_v),
                        esli_bc(&e2.yuzey_v, &e1.yuzey_v),
                        esli_bc(&e2.upos_v, &e1.upos_v),
                    ];
                    bcl = [
                        esli_bc(&el.lem_v, &e1.lem_v),
                        esli_bc(&el.kok_v, &e1.kok_v),
                        esli_bc(&el.yuzey_v, &e1.yuzey_v),
                        esli_bc(&el.upos_v, &e1.upos_v),
                    ];
                    mik_leg_s42.0.extend_from_slice(&el.lem_v);
                    mik_leg_s42.1.extend_from_slice(&el.kok_v);
                    mik_leg_s42.2.extend_from_slice(&el.yuzey_v);
                    mik_leg_s42.3.extend_from_slice(&el.upos_v);
                    mik_j2_s42.0.extend_from_slice(&e2.lem_v);
                    mik_j2_s42.1.extend_from_slice(&e2.kok_v);
                    mik_j2_s42.2.extend_from_slice(&e2.yuzey_v);
                    mik_j2_s42.3.extend_from_slice(&e2.upos_v);
                    mik_j1_s42.0.extend_from_slice(&e1.lem_v);
                    mik_j1_s42.1.extend_from_slice(&e1.kok_v);
                    mik_j1_s42.2.extend_from_slice(&e1.yuzey_v);
                    mik_j1_s42.3.extend_from_slice(&e1.upos_v);
                }
                for (ev, ms, acc) in [
                    (&el, &mut mik_leg_seeds[si], &mut leg_m),
                    (&e2, &mut mik_j2_seeds[si], &mut j2_m),
                    (&e1, &mut mik_j1_seeds[si], &mut j1_m),
                ] {
                    let vs = [&ev.lem_v, &ev.kok_v, &ev.yuzey_v, &ev.upos_v];
                    for k in 0..4 {
                        ms[k].0 += TrmorSonuc::cnt(vs[k]);
                        ms[k].1 += vs[k].len();
                        acc[k].push(TrmorSonuc::pct(vs[k]));
                    }
                }
            }
            println!(
                "{ad:<18} (mwt={n_mwt}, harf={n_harf}, boz={n_boz}, bozyuz: Leg {lby:.2}% | J2 {by2:.2}% | J2+J1 {by1:.2}%):"
            );
            for (k, m_ad) in ["lemma", "kok  ", "yuzey", "upos "].iter().enumerate() {
                let (lm, _) = mean_std(&leg_m[k]);
                let (m2, s2) = mean_std(&j2_m[k]);
                let (m1, s1) = mean_std(&j1_m[k]);
                println!(
                    "  {m_ad}: Leg {lm:.3}% | J2 {m2:.3}%(±{s2:.3}) | J2+J1 {m1:.3}%(±{s1:.3}) | Δ(J1-J2)={:+.3}pp [b={},c={},p={}] | Δ(J1-Leg)={:+.3}pp [b={},c={},p={}]",
                    m1 - m2,
                    bc2[k].0,
                    bc2[k].1,
                    format_p(bc2[k].0, bc2[k].1),
                    m1 - lm,
                    bcl[k].0,
                    bcl[k].1,
                    format_p(bcl[k].0, bcl[k].1),
                );
            }
        }

        let pcts = |v: &[[(usize, usize); 4]], k: usize| -> (f64, f64) {
            let p: Vec<f64> = v
                .iter()
                .map(|row| 100.0 * row[k].0 as f64 / row[k].1.max(1) as f64)
                .collect();
            mean_std(&p)
        };
        let bc2 = [
            esli_bc(&mik_j2_s42.0, &mik_j1_s42.0),
            esli_bc(&mik_j2_s42.1, &mik_j1_s42.1),
            esli_bc(&mik_j2_s42.2, &mik_j1_s42.2),
            esli_bc(&mik_j2_s42.3, &mik_j1_s42.3),
        ];
        let bcl = [
            esli_bc(&mik_leg_s42.0, &mik_j1_s42.0),
            esli_bc(&mik_leg_s42.1, &mik_j1_s42.1),
            esli_bc(&mik_leg_s42.2, &mik_j1_s42.2),
            esli_bc(&mik_leg_s42.3, &mik_j1_s42.3),
        ];
        println!(
            "4-KÜME MİKRO (mwt={}, harf={}):",
            mik_leg_s42.3.len(),
            mik_leg_s42.0.len()
        );
        for (k, m_ad) in ["lemma", "kok  ", "yuzey", "upos "].iter().enumerate() {
            let (lm, _) = pcts(&mik_leg_seeds, k);
            let (m2, s2) = pcts(&mik_j2_seeds, k);
            let (m1, s1) = pcts(&mik_j1_seeds, k);
            println!(
                "  {m_ad}: Leg {lm:.3}% | J2 {m2:.3}%(±{s2:.3}) | J2+J1 {m1:.3}%(±{s1:.3}) | Δ(J1-J2)={:+.3}pp [b={},c={},p={}] | Δ(J1-Leg)={:+.3}pp [b={},c={},p={}]",
                m1 - m2,
                bc2[k].0,
                bc2[k].1,
                format_p(bc2[k].0, bc2[k].1),
                m1 - lm,
                bcl[k].0,
                bcl[k].1,
                format_p(bcl[k].0, bcl[k].1),
            );
        }
    }
}

fn j1_unit_diag(yollar: &[String]) {
    let flex_testler = [
        ("Yeni urun cok beğenildi.", "Yeni ürün çok beğenildi."),
        (
            "Ünlü oyuncu çok acik konuştu.",
            "Ünlü oyuncu çok açık konuştu.",
        ),
        ("Bu soz beni çok üzdü.", "Bu söz beni çok üzdü."),
        (
            "Gecen yıl çok güzel bir evleri vardi.",
            "Geçen yıl çok güzel bir evleri vardı.",
        ),
        (
            "Öğrencilerimiz bugün çok güzel şenlikler düzenledi, cok eglendi.",
            "Öğrencilerimiz bugün çok güzel şenlikler düzenledi, çok eğlendi.",
        ),
        (
            "Simdi ayni biçimde çok yakin bir sonuç aldık.",
            "Şimdi aynı biçimde çok yakın bir sonuç aldık.",
        ),
        (
            "Bugün cok kotu bir durum oldu ama yine de başardık.",
            "Bugün çok kötü bir durum oldu ama yine de başardık.",
        ),
    ];
    let temiz_testler = [
        "İstanbul'da 1923'te güzel bir gün geçti.",
        "Ali bugün okula gitti.",
        "İs kokusu odayı sardı.",
        "Ali dün oldu.",
        "Ali ve Yasin su içti, sonra eve gitti.",
        "Sami eve gelip su istedi, sonra ışığı kapattı.",
    ];
    let ek_dizisi =
        |a: &Analiz| -> Vec<&'static str> { a.morphemes.iter().map(|e| e.id.as_str()).collect() };
    for yol in yollar {
        let c = yukle_analizor(yol, None);
        let mut hatalar = Vec::new();
        let s1 = c.disambiguate(&["Ali", "kitabını", "aldı", "."]);
        if s1[1].as_ref().map(ek_dizisi).as_deref() != Some(&["P3sg", "Acc"][..]) {
            hatalar.push(format!("Ali kitabını={:?}", s1[1].as_ref().map(ek_dizisi)));
        }
        let s2 = c.disambiguate(&["Sen", "kitabını", "aldın", "."]);
        if s2[1].as_ref().map(ek_dizisi).as_deref() != Some(&["P2sg", "Acc"][..]) {
            hatalar.push(format!("Sen kitabını={:?}", s2[1].as_ref().map(ek_dizisi)));
        }
        let s3 = c.disambiguate(&["Senin", "kitabını", "okudum", "."]);
        if s3[1].as_ref().map(ek_dizisi).as_deref() != Some(&["P2sg", "Acc"][..]) {
            hatalar.push(format!(
                "Senin kitabını={:?}",
                s3[1].as_ref().map(ek_dizisi)
            ));
        }
        let s4 = c.disambiguate(&["Sen", "evine", "gittin", "."]);
        if s4[1].as_ref().map(ek_dizisi).as_deref() != Some(&["P2sg", "Dat"][..]) {
            hatalar.push(format!("Sen evine={:?}", s4[1].as_ref().map(ek_dizisi)));
        }
        let s5 = c.disambiguate(&["Kitapları", "okuyamadım", "."]);
        if s5[0].as_ref().map(ek_dizisi).as_deref() != Some(&["A3pl", "Acc"][..]) {
            hatalar.push(format!("Kitapları={:?}", s5[0].as_ref().map(ek_dizisi)));
        }
        let s6 = c.disambiguate(&["Ders", "kitapları", "masada", "."]);
        if s6[1].as_ref().map(ek_dizisi).as_deref() != Some(&["A3pl", "P3sg"][..]) {
            hatalar.push(format!(
                "Ders kitapları={:?}",
                s6[1].as_ref().map(ek_dizisi)
            ));
        }
        let s7 = c.disambiguate(&["Sen", "Ali'nin", "kitabını", "aldın", "."]);
        if s7[2].as_ref().map(ek_dizisi).as_deref() != Some(&["P3sg", "Acc"][..]) {
            hatalar.push(format!(
                "Sen Ali'nin kitabını={:?}",
                s7[2].as_ref().map(ek_dizisi)
            ));
        }
        let s8 = c
            .with_mode(kokek_core::AnalysisMode::Flexible)
            .disambiguate(&["yeni", "gozluk", "aldi", "."]);
        if s8[1].as_ref().map(|a| a.root.as_str()) != Some("gözlük") {
            hatalar.push(format!(
                "yeni gozluk={:?}",
                s8[1].as_ref().map(|a| a.segmentation())
            ));
        }
        for (inp, exp) in flex_testler {
            let got = c.restore_diacritics(inp);
            if got != exp {
                hatalar.push(format!("flex({inp}) -> '{got}'"));
            }
        }
        for clean in temiz_testler {
            let got = c.restore_diacritics(clean);
            if got != clean {
                hatalar.push(format!("clean({clean}) -> '{got}'"));
            }
        }
        let ad = std::path::Path::new(yol)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(yol);
        if hatalar.is_empty() {
            println!("{ad:<18} : ALL UNIT TESTS PASS");
        } else {
            println!(
                "{ad:<18} : FAIL ({}) -> {}",
                hatalar.len(),
                hatalar.join(" | ")
            );
        }
    }
}

fn slim_dev_pareto(
    trmor_yol: &str,
    full_kkl1: &str,
    full_kkm1: &str,
    slim_kkl1: &str,
    aday_kkm1ler: &[String],
) {
    let dev = trmor_oku(trmor_yol, 8);
    let full_c = yukle_analizor_tam(Some(full_kkl1), full_kkm1, None);
    let en_uyum = trmor_en_uyum_hazirla(&full_c, &dev);

    let bozuk_50: Vec<Vec<String>> = {
        let mut rng = Rng64::new(42);
        dev.iter()
            .map(|cm| cumle_boz(&cm.kelimeler, 0.50, &mut rng))
            .collect()
    };
    let bozuk_100: Vec<Vec<String>> = {
        let mut rng = Rng64::new(42);
        dev.iter()
            .map(|cm| cumle_boz(&cm.kelimeler, 1.0, &mut rng))
            .collect()
    };

    let fk = |r: &TrmorSonuc| TrmorSonuc::pct(&r.kok_v);
    let ft = |r: &TrmorSonuc| TrmorSonuc::pct(&r.tam_v);
    let fs = |r: &TrmorSonuc| TrmorSonuc::pct(&r.siki_v);
    let fy = |r: &TrmorSonuc| TrmorSonuc::pct(&r.yuzey_v);

    let full_siki = trmor_siki_degerlendir(&full_c, &dev, &en_uyum);
    let full_f50 = trmor_degerlendir(
        &full_c,
        &dev,
        &en_uyum,
        &bozuk_50,
        EvalPol::Policy(FlexiblePolicy::DEFAULT),
    );
    let full_f100 = trmor_degerlendir(
        &full_c,
        &dev,
        &en_uyum,
        &bozuk_100,
        EvalPol::Policy(FlexiblePolicy::DEFAULT),
    );

    println!(
        "=== SLIM AŞAMA A — TrMor2018 <DOC> DEV PARETO (b%10==8, {} cümle, n={}) ===",
        dev.len(),
        full_siki.n
    );
    println!(
        "FULL ({full_kkl1} + {full_kkm1}):\n  Strict 0% : kok={:.4}% | tam={:.4}% | siki={:.4}%\n  Flex  50% : kok={:.4}% | tam={:.4}% | yuz={:.4}%\n  Flex 100% : kok={:.4}% | tam={:.4}% | yuz={:.4}%",
        fk(&full_siki),
        ft(&full_siki),
        fs(&full_siki),
        fk(&full_f50),
        ft(&full_f50),
        fy(&full_f50),
        fk(&full_f100),
        ft(&full_f100),
        fy(&full_f100),
    );

    println!(
        "\n{:<22} | {:>9} | {:>8} | {:>8} | {:>8} | {:>8} | {:>8} | {:>8} | {:>8}",
        "Aday",
        "kkm1_B",
        "S0_kok%",
        "S0_tam%",
        "S0_siki%",
        "F50_kok%",
        "F50_tam%",
        "F100_kok%",
        "F100_tam%"
    );
    for yol in aday_kkm1ler {
        let bayt_len = std::fs::metadata(yol).map(|m| m.len()).unwrap_or(0);
        let c = yukle_analizor_tam(Some(slim_kkl1), yol, None);
        let r_siki = trmor_siki_degerlendir(&c, &dev, &en_uyum);
        let r_f50 = trmor_degerlendir(
            &c,
            &dev,
            &en_uyum,
            &bozuk_50,
            EvalPol::Policy(FlexiblePolicy::DEFAULT),
        );
        let r_f100 = trmor_degerlendir(
            &c,
            &dev,
            &en_uyum,
            &bozuk_100,
            EvalPol::Policy(FlexiblePolicy::DEFAULT),
        );
        let ad = std::path::Path::new(yol)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(yol);
        let (sk_b, sk_c) = esli_bc(&full_siki.kok_v, &r_siki.kok_v);
        let (st_b, st_c) = esli_bc(&full_siki.tam_v, &r_siki.tam_v);
        let (f5k_b, f5k_c) = esli_bc(&full_f50.kok_v, &r_f50.kok_v);
        let (f1k_b, f1k_c) = esli_bc(&full_f100.kok_v, &r_f100.kok_v);
        println!(
            "{ad:<22} | {bayt_len:>9} | {:>7.4}% | {:>7.4}% | {:>7.4}% | {:>7.4}% | {:>7.4}% | {:>8.4}% | {:>8.4}%  [ΔS0k={:+.4}pp(b={sk_b},c={sk_c}), ΔS0t={:+.4}pp(b={st_b},c={st_c}), ΔF50k={:+.4}pp(b={f5k_b},c={f5k_c}), ΔF100k={:+.4}pp(b={f1k_b},c={f1k_c})]",
            fk(&r_siki),
            ft(&r_siki),
            fs(&r_siki),
            fk(&r_f50),
            ft(&r_f50),
            fk(&r_f100),
            ft(&r_f100),
            fk(&r_siki) - fk(&full_siki),
            ft(&r_siki) - ft(&full_siki),
            fk(&r_f50) - fk(&full_f50),
            fk(&r_f100) - fk(&full_f100),
        );
    }
}

fn slim_test_trmor(
    trmor_yol: &str,
    full_kkl1: &str,
    full_kkm1: &str,
    slim_kkl1: &str,
    slim_kkm1: &str,
) {
    let test = trmor_oku(trmor_yol, 9);
    let full_c = yukle_analizor_tam(Some(full_kkl1), full_kkm1, None);
    let slim_c = yukle_analizor_tam(Some(slim_kkl1), slim_kkm1, None);
    let en_uyum = trmor_en_uyum_hazirla(&full_c, &test);

    println!(
        "=== SLIM AŞAMA C.1 — TrMor2018 <DOC> KİLİTLİ TEST (b%10==9, {} cümle, full vs slim) ===",
        test.len()
    );

    let s_full = trmor_siki_degerlendir(&full_c, &test, &en_uyum);
    let s_slim = trmor_siki_degerlendir(&slim_c, &test, &en_uyum);
    println!("\n--- Strict 0% (n={}) ---", s_full.n);
    for (ad, fv, sv) in [
        ("Kök      ", &s_full.kok_v, &s_slim.kok_v),
        ("tam_uyum ", &s_full.tam_v, &s_slim.tam_v),
        ("tam_siki ", &s_full.siki_v, &s_slim.siki_v),
    ] {
        let (b, c) = esli_bc(fv, sv);
        let fp = TrmorSonuc::pct(fv);
        let sp = TrmorSonuc::pct(sv);
        println!(
            "  {ad}: Full {fp:.4}% | Slim {sp:.4}% | Δ={:+.4} pp | McNemar b={b}, c={c}, p={}",
            sp - fp,
            format_p(b, c)
        );
    }

    for &(g_ad, rate) in &[("Flex 50% (tohum 42)", 0.50), ("Flex 100%", 1.0)] {
        let mut rng = Rng64::new(42);
        let bozuk: Vec<Vec<String>> = test
            .iter()
            .map(|cm| cumle_boz(&cm.kelimeler, rate, &mut rng))
            .collect();
        let rf = trmor_degerlendir(
            &full_c,
            &test,
            &en_uyum,
            &bozuk,
            EvalPol::Policy(FlexiblePolicy::DEFAULT),
        );
        let rs = trmor_degerlendir(
            &slim_c,
            &test,
            &en_uyum,
            &bozuk,
            EvalPol::Policy(FlexiblePolicy::DEFAULT),
        );
        println!("\n--- {g_ad} (n={}, boz={}) ---", rf.n, rf.bozuk_n);
        for (ad, fv, sv) in [
            ("Kök      ", &rf.kok_v, &rs.kok_v),
            ("tam_uyum ", &rf.tam_v, &rs.tam_v),
            ("tam_siki ", &rf.siki_v, &rs.siki_v),
            ("Yüzey    ", &rf.yuzey_v, &rs.yuzey_v),
        ] {
            let (b, c) = esli_bc(fv, sv);
            let fp = TrmorSonuc::pct(fv);
            let sp = TrmorSonuc::pct(sv);
            println!(
                "  {ad}: Full {fp:.4}% | Slim {sp:.4}% | Δ={:+.4} pp | McNemar b={b}, c={c}, p={}",
                sp - fp,
                format_p(b, c)
            );
        }
        if rf.bozuk_n > 0 {
            let fby = 100.0 * rf.bozuk_yuzey as f64 / rf.bozuk_n as f64;
            let sby = 100.0 * rs.bozuk_yuzey as f64 / rs.bozuk_n as f64;
            println!(
                "  BozYüzey : Full {fby:.4}% | Slim {sby:.4}% | Δ={:+.4} pp",
                sby - fby
            );
        }
    }
}

fn ud_strict_degerlendir(c: &Cozumleyici, cumleler: &[UdCumle]) -> UdEval {
    let mut lem_v = Vec::new();
    let mut kok_v = Vec::new();
    let mut yuzey_v = Vec::new();
    let mut upos_v = Vec::new();
    for cm in cumleler {
        let dilim: Vec<&str> = cm.kelimeler.iter().map(String::as_str).collect();
        let okumalar = c.disambiguate_full(&dilim);
        for (i, r) in okumalar.iter().enumerate() {
            if !cm.altin_upos[i].is_empty() {
                upos_v.push(u8::from(r.upos.as_str() == cm.altin_upos[i].as_str()));
            }
            if let Some(ref gl) = cm.altin_lemma[i] {
                let ok_lem = r.lemma.as_ref().is_some_and(|a| dogru_kok(a, gl));
                let ok_kok = r.analysis.as_ref().is_some_and(|a| dogru_kok(a, gl));
                lem_v.push(u8::from(ok_lem));
                kok_v.push(u8::from(ok_kok));
                yuzey_v.push(1);
            }
        }
    }
    UdEval {
        lem_v,
        kok_v,
        yuzey_v,
        upos_v,
        bozuk_n: 0,
        bozuk_yuzey: 0,
    }
}

fn slim_test_ud(
    full_kkl1: &str,
    full_kkm1: &str,
    slim_kkl1: &str,
    slim_kkm1: &str,
    yollar: &[String],
) {
    let full_c = yukle_analizor_tam(Some(full_kkl1), full_kkm1, None);
    let slim_c = yukle_analizor_tam(Some(slim_kkl1), slim_kkm1, None);
    let kumeler: Vec<(String, Vec<UdCumle>)> = yollar
        .iter()
        .map(|y| {
            let ad = std::path::Path::new(y)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(y)
                .to_string();
            (ad, ud_oku(y))
        })
        .collect();

    println!(
        "=== SLIM AŞAMA C.2 — UD 2.18 TEST (Full vs Slim, BOUN / IMST[OOD] / Kenet / Penn) ==="
    );
    for &(g_ad, rate, strict) in &[
        ("0% Temiz (Strict)", 0.0, true),
        ("0% Temiz (Flex)", 0.0, false),
        ("50% Karma (Flex, tohum 42)", 0.50, false),
    ] {
        println!("\n==================== UD: {g_ad} ====================");
        let mut mik_f = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut mik_s = (Vec::new(), Vec::new(), Vec::new(), Vec::new());

        for (ad, cumleler) in &kumeler {
            let (ef, es) = if strict {
                (
                    ud_strict_degerlendir(&full_c, cumleler),
                    ud_strict_degerlendir(&slim_c, cumleler),
                )
            } else {
                let mut rng = Rng64::new(42);
                let bozuk: Vec<Vec<String>> = cumleler
                    .iter()
                    .map(|cm| cumle_boz(&cm.kelimeler, rate, &mut rng))
                    .collect();
                (
                    ud_degerlendir(
                        &full_c,
                        cumleler,
                        &bozuk,
                        EvalPol::Policy(FlexiblePolicy::DEFAULT),
                    ),
                    ud_degerlendir(
                        &slim_c,
                        cumleler,
                        &bozuk,
                        EvalPol::Policy(FlexiblePolicy::DEFAULT),
                    ),
                )
            };

            mik_f.0.extend_from_slice(&ef.lem_v);
            mik_f.1.extend_from_slice(&ef.kok_v);
            mik_f.2.extend_from_slice(&ef.yuzey_v);
            mik_f.3.extend_from_slice(&ef.upos_v);
            mik_s.0.extend_from_slice(&es.lem_v);
            mik_s.1.extend_from_slice(&es.kok_v);
            mik_s.2.extend_from_slice(&es.yuzey_v);
            mik_s.3.extend_from_slice(&es.upos_v);

            println!(
                "{ad:<18} (mwt={}, harf={}, boz={}):",
                ef.upos_v.len(),
                ef.lem_v.len(),
                ef.bozuk_n
            );
            for (m_ad, fv, sv) in [
                ("lemma", &ef.lem_v, &es.lem_v),
                ("kok  ", &ef.kok_v, &es.kok_v),
                ("yuzey", &ef.yuzey_v, &es.yuzey_v),
                ("upos ", &ef.upos_v, &es.upos_v),
            ] {
                let (b, c) = esli_bc(fv, sv);
                let fp = TrmorSonuc::pct(fv);
                let sp = TrmorSonuc::pct(sv);
                println!(
                    "  {m_ad}: Full {fp:.3}% | Slim {sp:.3}% | Δ={:+.3}pp | b={b}, c={c}, p={}",
                    sp - fp,
                    format_p(b, c)
                );
            }
        }
        println!(
            "4-KÜME MİKRO (mwt={}, harf={}):",
            mik_f.3.len(),
            mik_f.0.len()
        );
        for (m_ad, fv, sv) in [
            ("lemma", &mik_f.0, &mik_s.0),
            ("kok  ", &mik_f.1, &mik_s.1),
            ("yuzey", &mik_f.2, &mik_s.2),
            ("upos ", &mik_f.3, &mik_s.3),
        ] {
            let (b, c) = esli_bc(fv, sv);
            let fp = TrmorSonuc::pct(fv);
            let sp = TrmorSonuc::pct(sv);
            println!(
                "  {m_ad}: Full {fp:.3}% | Slim {sp:.3}% | Δ={:+.3}pp | b={b}, c={c}, p={}",
                sp - fp,
                format_p(b, c)
            );
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!(
            "kullanım:\n  j2_olc dev-rho <trmor2018.train>\n  j2_olc dev-eval <trmor2018.train>\n  j2_olc test-trmor <trmor2018.train>\n  j2_olc test-ud <boun.conllu> [imst.conllu ...]\n  j2_olc bench <cumleler_tam.txt>\n  j2_olc perf-flex <legacy|j2> <0|50> <cumleler_tam.txt>\n  j2_olc j1-dev <trmor2018.train> <base.kkm1> <cand1.kkm1> [...]\n  j2_olc j1-test-trmor <trmor2018.train> <clean.kkm1> <j1.kkm1> <j1.bin>\n  j2_olc j1-test-ud <clean.kkm1> <old_upos.kkm1> <j1.kkm1> <new_upos.kkm1> <ud1.conllu> [...]\n  j2_olc slim-dev <trmor2018.train> <full.kkl1> <full.kkm1> <slim.kkl1> <cand1.kkm1> [...]\n  j2_olc slim-test-trmor <trmor2018.train> <full.kkl1> <full.kkm1> <slim.kkl1> <slim.kkm1>\n  j2_olc slim-test-ud <full.kkl1> <full.kkm1> <slim.kkl1> <slim.kkm1> <ud1.conllu> [...]"
        );
        std::process::exit(2);
    }
    match args[1].as_str() {
        "slim-dev" => {
            if args.len() < 7 {
                eprintln!(
                    "kullanım: j2_olc slim-dev <trmor2018.train> <full.kkl1> <full.kkm1> <slim.kkl1> <cand1.kkm1> [...]"
                );
                std::process::exit(2);
            }
            slim_dev_pareto(&args[2], &args[3], &args[4], &args[5], &args[6..]);
            return;
        }
        "slim-test-trmor" => {
            if args.len() < 7 {
                eprintln!(
                    "kullanım: j2_olc slim-test-trmor <trmor2018.train> <full.kkl1> <full.kkm1> <slim.kkl1> <slim.kkm1>"
                );
                std::process::exit(2);
            }
            slim_test_trmor(&args[2], &args[3], &args[4], &args[5], &args[6]);
            return;
        }
        "slim-test-ud" => {
            if args.len() < 7 {
                eprintln!(
                    "kullanım: j2_olc slim-test-ud <full.kkl1> <full.kkm1> <slim.kkl1> <slim.kkm1> <ud1.conllu> [...]"
                );
                std::process::exit(2);
            }
            slim_test_ud(&args[2], &args[3], &args[4], &args[5], &args[6..]);
            return;
        }
        "j1-dev" => {
            if args.len() < 5 {
                eprintln!(
                    "kullanım: j2_olc j1-dev <trmor2018.train> <base.kkm1> <cand1.kkm1> [...]"
                );
                std::process::exit(2);
            }
            j1_dev_karsilastir(&args[2], &args[3], &args[4..]);
            return;
        }
        "j1-unit-diag" => {
            j1_unit_diag(&args[2..]);
            return;
        }
        "j1-test-trmor" => {
            if args.len() < 6 {
                eprintln!(
                    "kullanım: j2_olc j1-test-trmor <trmor2018.train> <clean.kkm1> <j1.kkm1> <j1.bin>"
                );
                std::process::exit(2);
            }
            j1_test_trmor_3yollu(&args[2], &args[3], &args[4], &args[5]);
            return;
        }
        "j1-test-ud" => {
            if args.len() < 7 {
                eprintln!(
                    "kullanım: j2_olc j1-test-ud <clean.kkm1> <old_upos.kkm1> <j1.kkm1> <new_upos.kkm1> <ud1.conllu> [...]"
                );
                std::process::exit(2);
            }
            j1_test_ud_kilitli(&args[2], &args[3], &args[4], &args[5], &args[6..]);
            return;
        }
        _ => {}
    }
    let c = Cozumleyici::new();
    match args[1].as_str() {
        "dev-rho" => {
            let dev = trmor_oku(&args[2], 8);
            dev_rho_dagilimi(&dev, &c);
        }
        "dev-eval" => {
            let dev = trmor_oku(&args[2], 8);
            dev_ozet_kiyas(&dev, &c);
        }
        "test-trmor" => {
            let test = trmor_oku(&args[2], 9);
            test_trmor_kilitli(&test, &c);
        }
        "test-ud" => {
            test_ud_kilitli(&args[2..], &c);
        }
        "bench" => {
            hiz_kiyas(&args[2], &c);
        }
        "perf-flex" => {
            if args.len() < 5 {
                eprintln!("kullanım: j2_olc perf-flex <legacy|j2> <0|50> <cumleler_tam.txt>");
                std::process::exit(2);
            }
            perf_flex(&args[2], &args[3], &args[4], &c);
        }
        other => {
            eprintln!("bilinmeyen komut: {other}");
            std::process::exit(2);
        }
    }
}
