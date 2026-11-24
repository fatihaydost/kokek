//! S8-J2 (`FlexiblePolicy`) geliştirme analizi, ızgara araması, kilitli test ve UD 2.18 ölçüm aracı.
//!
//! Sıfır veri sızıntısı disiplini:
//! - `handtagged` her zaman yasaktır.
//! - `dev-*` alt komutları yalnızca `TrMor2018 <DOC>` dev (`b % 10 == 8`, 3.329 cümle) üstünde çalışır.
//! - `test-trmor` (`b % 10 == 9`) ve `test-ud` (BOUN, IMST [OOD], Kenet, Penn) yalnızca kazanan
//!   politika kilitlendikten sonra Aşama C'de 1 kez çalıştırılır.

use std::time::Instant;

use kokek_core::analyze::flexible::FlexiblePolicy;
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!(
            "kullanım:\n  j2_olc dev-rho <trmor2018.train>\n  j2_olc dev-eval <trmor2018.train>\n  j2_olc test-trmor <trmor2018.train>\n  j2_olc test-ud <boun.conllu> [imst.conllu ...]\n  j2_olc bench <cumleler_tam.txt>\n  j2_olc perf-flex <legacy|j2> <0|50> <cumleler_tam.txt>"
        );
        std::process::exit(2);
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
