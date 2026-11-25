//! M1b ön kapısı: UD FEATS oracle kapsam, ayırt edicilik ve ağaç bankaları arası uzlaşım teşhisi
//! (yalnız ölçüm; hiçbir model eğitmez).
//!
//! Kullanım:
//! `cargo run --release -p kokek-train --features ud --bin m1b_kapsam -- [cikti.json]`
//!
//! Veri sınırı: yalnız `veri/ud/{BOUN,Kenet,Penn}-{dev,train}.conllu`.
//! TrMor2018, IMST, UD test dosyaları ve tweet verisi yasaktır ve çalışma zamanında reddedilir.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::time::Instant;

use kokek_core::phonology::{kucult, sapkasiz};
use kokek_core::{Analysis, Analyzer, Pos, UdFeats, UposTag, pos_compatible};

const DEV_DOSYALAR: [(&str, &str); 3] = [
    ("BOUN", "veri/ud/BOUN-dev.conllu"),
    ("Kenet", "veri/ud/Kenet-dev.conllu"),
    ("Penn", "veri/ud/Penn-dev.conllu"),
];

const TRAIN_DOSYALAR: [(&str, &str); 3] = [
    ("BOUN", "veri/ud/BOUN-train.conllu"),
    ("Kenet", "veri/ud/Kenet-train.conllu"),
    ("Penn", "veri/ud/Penn-train.conllu"),
];

type FeatsMap = BTreeMap<String, String>;

#[derive(Clone, Debug)]
struct UdToken {
    surface: String,
    lemma_raw: String,
    lemma_norm: String,
    upos_raw: String,
    upos: Option<UposTag>,
    feats_raw: String,
    feats: FeatsMap,
    is_mwt: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GozetimSemasi {
    /// Ham `Analysis::to_ud_feats()` — hiçbir özellik süzme veya eşleme kuralı yok.
    Ham,
    /// Şema A (muhafazakâr çekirdek): 11 çekimsel özellik + sıfır-biçimbirim varsayılan
    /// normalleştirmesi (`Person=3`, `Evident=Fh`, `Mood=Ind`, `VerbForm=Fin`, `Polarity=Pos`),
    /// bileşik kip indirgeme (`GenPot→Pot`, `CndGen→Cnd`, `GenNec→Nec`), `Part|Vnoun→NonFin`;
    /// `Case` ve `Number` değerlerine dokunulmaz.
    SemaA,
    /// Şema B (işaretli-biçimbirim): Şema A + eksiz ad varsayılanları (`Case=Nom`, `Number=Sing`)
    /// ve `Mood=Gen` düşürülür, `Tense=Pqp→Past` birleştirilir.
    SemaB,
}

fn yasak_denetle(yol: &str) {
    let k = yol.to_ascii_lowercase();
    assert!(
        !k.contains("imst")
            && !k.contains("trmor")
            && !k.contains("handtagged")
            && !k.contains("tweet")
            && !k.contains("test"),
        "yasaklı veri kümesi M1b ön kapısına giremez: {yol}"
    );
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

fn parse_feats(raw: &str) -> FeatsMap {
    let mut m = BTreeMap::new();
    if raw == "_" || raw.is_empty() {
        return m;
    }
    for parca in raw.split('|') {
        if let Some((k, v)) = parca.split_once('=') {
            m.insert(k.to_string(), v.to_string());
        }
    }
    m
}

fn ud_feats_to_map(f: &UdFeats) -> FeatsMap {
    let mut m = BTreeMap::new();
    for (k, v) in f.as_pairs() {
        m.insert(k.to_string(), v.to_string());
    }
    m
}

fn feats_canonical_str(m: &FeatsMap) -> String {
    if m.is_empty() {
        return "_".to_string();
    }
    let mut out = String::new();
    for (i, (k, v)) in m.iter().enumerate() {
        if i > 0 {
            out.push('|');
        }
        out.push_str(k);
        out.push('=');
        out.push_str(v);
    }
    out
}

/// Önerilen gözetim şemasını hem altın UD FEATS'e hem aday `to_ud_feats()`'e simetrik uygular.
fn normalize_feats(raw: &FeatsMap, sema: GozetimSemasi) -> FeatsMap {
    if sema == GozetimSemasi::Ham {
        return raw.clone();
    }
    let mut out = BTreeMap::new();
    for (k, v) in raw {
        match k.as_str() {
            "Case" => {
                if sema == GozetimSemasi::SemaB && v == "Nom" {
                    continue;
                }
                out.insert(k.clone(), v.clone());
            }
            "Number" => {
                if sema == GozetimSemasi::SemaB && v == "Sing" {
                    continue;
                }
                out.insert(k.clone(), v.clone());
            }
            "Number[psor]" | "Person[psor]" | "Voice" => {
                out.insert(k.clone(), v.clone());
            }
            "Person" => {
                if v != "3" {
                    out.insert(k.clone(), v.clone());
                }
            }
            "Polarity" => {
                if v == "Neg" {
                    out.insert(k.clone(), v.clone());
                }
            }
            "Evident" => {
                if v == "Nfh" {
                    out.insert(k.clone(), v.clone());
                }
            }
            "Tense" => {
                let norm_v = if sema == GozetimSemasi::SemaB && v == "Pqp" {
                    "Past"
                } else {
                    v.as_str()
                };
                out.insert(k.clone(), norm_v.to_string());
            }
            "Mood" => {
                let mapped = match v.as_str() {
                    "Ind" => None,
                    "Gen" if sema == GozetimSemasi::SemaB => None,
                    "GenPot" => Some("Pot"),
                    "CndGen" | "CndGenPot" => Some("Cnd"),
                    "GenNec" => Some("Nec"),
                    other => Some(other),
                };
                if let Some(mv) = mapped {
                    out.insert(k.clone(), mv.to_string());
                }
            }
            "VerbForm" => {
                let mapped = match v.as_str() {
                    "Fin" => None,
                    "Part" | "Vnoun" => Some("NonFin"),
                    other => Some(other),
                };
                if let Some(mv) = mapped {
                    out.insert(k.clone(), mv.to_string());
                }
            }
            // Dışlanan özellikler: Aspect, PronType, Definite, Degree, Polite,
            // NumType, Abbr, Reflex, ExtPos, Typo, Echo.
            _ => {}
        }
    }
    out
}

/// Mevcut UD ölçümüyle (`olc.rs`, `egit.rs`, `j2_olc.rs`, `kiyas/olc.py`) birebir aynı token kuralı:
/// çok sözcüklü token (`a-b`) yüzeyiyle, ilk alt sözcüğün (`a`) LEMMA/UPOS/FEATS etiketiyle;
/// yalnız alfabetik (`harf_mi`) sözdizimsel kelimeler.
fn ud_oku(yol: &str) -> Vec<UdToken> {
    yasak_denetle(yol);
    let metin = fs::read_to_string(yol).expect("UD dosyası okunamadı");
    let mut out = Vec::new();
    for blok in metin.split("\n\n") {
        let mut atla_son = 0usize;
        let mut bekleyen: Option<(usize, String)> = None;
        for s in blok
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let p: Vec<&str> = s.split('\t').collect();
            if p.len() < 6 {
                continue;
            }
            if let Some((x, y)) = p[0].split_once('-') {
                atla_son = y.parse().expect("MWT bitiş dizini");
                bekleyen = Some((x.parse().expect("MWT başlangıç dizini"), p[1].to_string()));
                continue;
            }
            let Ok(no) = p[0].parse::<usize>() else {
                continue;
            };
            let (surface, is_mwt) = if let Some((bek_no, ref surf)) = bekleyen {
                if bek_no == no {
                    let s_owned = surf.clone();
                    bekleyen = None;
                    (s_owned, true)
                } else {
                    continue;
                }
            } else if no <= atla_son {
                continue;
            } else {
                (p[1].to_string(), false)
            };
            if !harf_mi(&surface) {
                continue;
            }
            let feats = parse_feats(p[5]);
            let feats_raw = feats_canonical_str(&feats);
            out.push(UdToken {
                surface,
                lemma_raw: p[2].to_string(),
                lemma_norm: norm(p[2]),
                upos_raw: p[3].to_string(),
                upos: UposTag::parse(p[3]),
                feats_raw,
                feats,
                is_mwt,
            });
        }
    }
    out
}

/// `ud/mod.rs::sayi_temel_koku` ile birebir aynı sayısal temel kök eşlemesi.
fn sayi_temel_koku_kok(kok: &str) -> Option<&'static str> {
    Some(match kok {
        "sıfırıncı" | "sıfırar" => "sıfır",
        "birinci" | "birer" => "bir",
        "ikinci" | "ikişer" => "iki",
        "üçüncü" | "üçer" => "üç",
        "dördüncü" | "dörder" => "dört",
        "beşinci" | "beşer" => "beş",
        "altıncı" | "altışar" => "altı",
        "yedinci" | "yedişer" => "yedi",
        "sekizinci" | "sekizer" => "sekiz",
        "dokuzuncu" | "dokuzar" => "dokuz",
        "onuncu" | "onar" => "on",
        "yirminci" | "yirmişer" => "yirmi",
        "otuzuncu" | "otuzar" => "otuz",
        "kırkıncı" | "kırkar" => "kırk",
        "ellinci" | "ellişer" => "elli",
        "altmışıncı" | "altmışar" => "altmış",
        "yetmişinci" | "yetmişer" => "yetmiş",
        "sekseninci" | "seksener" => "seksen",
        "doksanıncı" | "doksanar" => "doksan",
        "yüzüncü" | "yüzer" => "yüz",
        "bininci" | "biner" => "bin",
        "milyonuncu" | "milyonar" => "milyon",
        "milyarıncı" | "milyarar" => "milyar",
        "trilyonuncu" | "trilyonar" => "trilyon",
        "katrilyonuncu" | "katrilyonar" => "katrilyon",
        "buçukuncu" | "buçukar" => "buçuk",
        _ => return None,
    })
}

/// Bir Strict `Analysis` adayının UD lemma uzlaşımına göre üretebildiği kök/gövdelerle
/// (`ud/mod.rs::lemma_adaylari` kuralları) altın UD lemmasını eşler.
fn strict_ud_lemma_uyumlu(surface: &str, a: &Analysis, gold_lemma: &str) -> bool {
    if dogru_kok_str(&a.root, gold_lemma) {
        return true;
    }
    if a.pos == Pos::Question && gold_lemma == "mi" {
        return true;
    }
    if sayi_temel_koku_kok(&a.root).is_some_and(|t| t == gold_lemma) {
        return true;
    }
    if matches!(a.root.as_str(), "camii" | "sanayii" | "bayii") {
        let temel = &a.root[..a.root.len() - 1];
        if temel == gold_lemma {
            return true;
        }
    }
    let has_deriv = a
        .morphemes
        .iter()
        .any(|e| e.id.is_derivational() && !e.surface.is_empty());
    if !has_deriv {
        return false;
    }
    let duz = norm(surface);
    let ek_uz: usize = a.morphemes.iter().map(|e| e.surface.len()).sum();
    let Some(govde) = duz.get(..duz.len().saturating_sub(ek_uz)) else {
        return false;
    };
    let mut onek = String::with_capacity(duz.len());
    onek.push_str(govde);
    for e in &a.morphemes {
        onek.push_str(&e.surface);
        if !e.id.is_derivational() || e.surface.is_empty() {
            continue;
        }
        let mut l = onek.clone();
        if l.ends_with('ğ') {
            l.pop();
            l.push('k');
        }
        if dogru_kok_str(&l, gold_lemma) {
            return true;
        }
    }
    false
}

/// Mevcut `kokek-core::ud::mod::upos_uyumlu_sec` kuralı (`derived_pos` veya kök `pos` uyumu).
fn upos_uyumlu_mevcut(a: &Analysis, gold_upos: Option<UposTag>) -> bool {
    let Some(u) = gold_upos else {
        return false;
    };
    pos_compatible(a.derived_pos(), u) || pos_compatible(a.pos, u)
}

/// Yalnız türemiş son tür (`derived_pos`) ile `pos_compatible`.
fn upos_uyumlu_siki_derived(a: &Analysis, gold_upos: Option<UposTag>) -> bool {
    let Some(u) = gold_upos else {
        return false;
    };
    pos_compatible(a.derived_pos(), u)
}

/// Kaba UD v2 sınıf eşlemesi: `derived_pos` veya kök `pos` + UD'ye özgü deterministik köprüler
/// (`Vnoun/Part/Conv -> VERB|AUX`, `Abbreviation -> NOUN|PROPN`, `Question -> PART|AUX`).
fn upos_uyumlu_kaba(a: &Analysis, feats: &UdFeats, gold_upos: Option<UposTag>) -> bool {
    let Some(u) = gold_upos else {
        return false;
    };
    let dp = a.derived_pos();
    if pos_compatible(dp, u) || pos_compatible(a.pos, u) {
        return true;
    }
    if feats.verb_form.is_some() && matches!(u, UposTag::Verb | UposTag::Aux) {
        return true;
    }
    if matches!(dp, Pos::Abbreviation) && matches!(u, UposTag::Noun | UposTag::Propn) {
        return true;
    }
    if matches!(dp, Pos::Question) && matches!(u, UposTag::Part | UposTag::Aux) {
        return true;
    }
    false
}

fn feats_diff(gold: &FeatsMap, cand: &FeatsMap) -> usize {
    let mut keys: BTreeSet<&str> = BTreeSet::new();
    for k in gold.keys() {
        keys.insert(k.as_str());
    }
    for k in cand.keys() {
        keys.insert(k.as_str());
    }
    let mut d = 0usize;
    for k in keys {
        if gold.get(k) != cand.get(k) {
            d += 1;
        }
    }
    d
}

fn feats_delta_sig(gold: &FeatsMap, cand: &FeatsMap) -> String {
    let mut keys: BTreeSet<&str> = BTreeSet::new();
    for k in gold.keys() {
        keys.insert(k.as_str());
    }
    for k in cand.keys() {
        keys.insert(k.as_str());
    }
    let mut parts = Vec::new();
    for k in keys {
        let gv = gold.get(k).map(String::as_str);
        let cv = cand.get(k).map(String::as_str);
        if gv != cv {
            match (gv, cv) {
                (Some(g), None) => parts.push(format!("{k}:{g}→∅")),
                (None, Some(c)) => parts.push(format!("{k}:∅→{c}")),
                (Some(g), Some(c)) => parts.push(format!("{k}:{g}→{c}")),
                (None, None) => {}
            }
        }
    }
    parts.join(" | ")
}

#[derive(Default, Clone)]
struct Merdiven {
    toplam: usize,
    oov: usize,
    a_lemma: usize,
    b_lemma_upos: usize,
    c_exact: usize,
    d_near: usize,
    d2_le2: usize,
    c_exact_upos_haric: usize,
    d_near_upos_haric: usize,
}

impl Merdiven {
    fn ekle(&mut self, o: &Self) {
        self.toplam += o.toplam;
        self.oov += o.oov;
        self.a_lemma += o.a_lemma;
        self.b_lemma_upos += o.b_lemma_upos;
        self.c_exact += o.c_exact;
        self.d_near += o.d_near;
        self.d2_le2 += o.d2_le2;
        self.c_exact_upos_haric += o.c_exact_upos_haric;
        self.d_near_upos_haric += o.d_near_upos_haric;
    }

    fn to_json(&self) -> String {
        format!(
            "{{\"toplam\":{},\"oov\":{},\"oov_yuzde\":{:.4},\"a_lemma\":{},\"a_lemma_yuzde\":{:.4},\"b_lemma_upos\":{},\"b_lemma_upos_yuzde\":{:.4},\"c_exact\":{},\"c_exact_yuzde\":{:.4},\"d_near_le1\":{},\"d_near_le1_yuzde\":{:.4},\"le2\":{},\"le2_yuzde\":{:.4},\"c_exact_upos_haric\":{},\"c_exact_upos_haric_yuzde\":{:.4},\"d_near_upos_haric\":{},\"d_near_upos_haric_yuzde\":{:.4}}}",
            self.toplam,
            self.oov,
            pct(self.oov, self.toplam),
            self.a_lemma,
            pct(self.a_lemma, self.toplam),
            self.b_lemma_upos,
            pct(self.b_lemma_upos, self.toplam),
            self.c_exact,
            pct(self.c_exact, self.toplam),
            self.d_near,
            pct(self.d_near, self.toplam),
            self.d2_le2,
            pct(self.d2_le2, self.toplam),
            self.c_exact_upos_haric,
            pct(self.c_exact_upos_haric, self.toplam),
            self.d_near_upos_haric,
            pct(self.d_near_upos_haric, self.toplam),
        )
    }
}

#[derive(Default, Clone)]
struct Dagilim {
    toplam_token: usize,
    aday_toplami: usize,
    c0: usize,
    c1: usize,
    c2: usize,
    c3: usize,
    c4: usize,
    c5p: usize,
}

impl Dagilim {
    fn kaydet(&mut self, k: usize) {
        self.toplam_token += 1;
        self.aday_toplami += k;
        match k {
            0 => self.c0 += 1,
            1 => self.c1 += 1,
            2 => self.c2 += 1,
            3 => self.c3 += 1,
            4 => self.c4 += 1,
            _ => self.c5p += 1,
        }
    }

    fn ekle(&mut self, o: &Self) {
        self.toplam_token += o.toplam_token;
        self.aday_toplami += o.aday_toplami;
        self.c0 += o.c0;
        self.c1 += o.c1;
        self.c2 += o.c2;
        self.c3 += o.c3;
        self.c4 += o.c4;
        self.c5p += o.c5p;
    }

    fn ort(&self) -> f64 {
        self.aday_toplami as f64 / self.toplam_token.max(1) as f64
    }

    fn tek_yuzde(&self) -> f64 {
        pct(self.c1, self.toplam_token)
    }

    fn to_json(&self) -> String {
        format!(
            "{{\"token\":{},\"ort\":{:.4},\"tek_yuzde\":{:.4},\"c0\":{},\"c1\":{},\"c2\":{},\"c3\":{},\"c4\":{},\"c5_arti\":{}}}",
            self.toplam_token,
            self.ort(),
            self.tek_yuzde(),
            self.c0,
            self.c1,
            self.c2,
            self.c3,
            self.c4,
            self.c5p,
        )
    }
}

#[derive(Default, Clone)]
struct AyirtStats {
    toplam_token: usize,
    lemma_eslesen: Dagilim,
    upos_sonrasi: Dagilim,
    exact_sonrasi: Dagilim,
    near_sonrasi: Dagilim,
    en_iyi_upos_sonrasi: Dagilim,
    en_iyi_tum_sonrasi: Dagilim,
    // Yalnız lemma >= 2 (belirsiz) alt küme:
    belirsiz_lemma: Dagilim,
    belirsiz_upos: Dagilim,
    belirsiz_exact: Dagilim,
    belirsiz_near: Dagilim,
    belirsiz_en_iyi_upos: Dagilim,
    belirsiz_en_iyi_tum: Dagilim,
    /// `|L| >= 2` iken tüm lemma-eşleşen adayların FEATS+UPOS imzası özdeş olan token sayısı
    /// (yani FEATS/UPOS'un yapısal olarak asla ayıramayacağı türetme/eşad belirsizliği).
    belirsiz_ayni_feats_upos: usize,
}

impl AyirtStats {
    fn ekle(&mut self, o: &Self) {
        self.toplam_token += o.toplam_token;
        self.lemma_eslesen.ekle(&o.lemma_eslesen);
        self.upos_sonrasi.ekle(&o.upos_sonrasi);
        self.exact_sonrasi.ekle(&o.exact_sonrasi);
        self.near_sonrasi.ekle(&o.near_sonrasi);
        self.en_iyi_upos_sonrasi.ekle(&o.en_iyi_upos_sonrasi);
        self.en_iyi_tum_sonrasi.ekle(&o.en_iyi_tum_sonrasi);
        self.belirsiz_lemma.ekle(&o.belirsiz_lemma);
        self.belirsiz_upos.ekle(&o.belirsiz_upos);
        self.belirsiz_exact.ekle(&o.belirsiz_exact);
        self.belirsiz_near.ekle(&o.belirsiz_near);
        self.belirsiz_en_iyi_upos.ekle(&o.belirsiz_en_iyi_upos);
        self.belirsiz_en_iyi_tum.ekle(&o.belirsiz_en_iyi_tum);
        self.belirsiz_ayni_feats_upos += o.belirsiz_ayni_feats_upos;
    }

    fn to_json(&self) -> String {
        format!(
            "{{\"toplam_token\":{},\"lemma_zaten_tek_tum_yuzde\":{:.4},\"lemma_zaten_tek_lm_yuzde\":{:.4},\"belirsiz_lm_yuzde\":{:.4},\"belirsiz_ayni_feats_upos\":{},\"belirsiz_ayni_feats_upos_yuzde\":{:.4},\"lemma_eslesen\":{},\"upos_sonrasi\":{},\"exact_sonrasi\":{},\"near_sonrasi\":{},\"en_iyi_upos_sonrasi\":{},\"en_iyi_tum_sonrasi\":{},\"belirsiz_lemma\":{},\"belirsiz_upos\":{},\"belirsiz_exact\":{},\"belirsiz_near\":{},\"belirsiz_en_iyi_upos\":{},\"belirsiz_en_iyi_tum\":{}}}",
            self.toplam_token,
            pct(self.lemma_eslesen.c1, self.toplam_token),
            self.lemma_eslesen.tek_yuzde(),
            pct(
                self.belirsiz_lemma.toplam_token,
                self.lemma_eslesen.toplam_token
            ),
            self.belirsiz_ayni_feats_upos,
            pct(
                self.belirsiz_ayni_feats_upos,
                self.belirsiz_lemma.toplam_token
            ),
            self.lemma_eslesen.to_json(),
            self.upos_sonrasi.to_json(),
            self.exact_sonrasi.to_json(),
            self.near_sonrasi.to_json(),
            self.en_iyi_upos_sonrasi.to_json(),
            self.en_iyi_tum_sonrasi.to_json(),
            self.belirsiz_lemma.to_json(),
            self.belirsiz_upos.to_json(),
            self.belirsiz_exact.to_json(),
            self.belirsiz_near.to_json(),
            self.belirsiz_en_iyi_upos.to_json(),
            self.belirsiz_en_iyi_tum.to_json(),
        )
    }
}

#[derive(Default, Clone)]
struct OzellikSayac {
    both_eq: usize,
    both_neq: usize,
    gold_only: usize,
    cand_only: usize,
    neither: usize,
    catisma: BTreeMap<String, usize>,
}

impl OzellikSayac {
    fn ekle(&mut self, o: &Self) {
        self.both_eq += o.both_eq;
        self.both_neq += o.both_neq;
        self.gold_only += o.gold_only;
        self.cand_only += o.cand_only;
        self.neither += o.neither;
        for (k, &v) in &o.catisma {
            *self.catisma.entry(k.clone()).or_insert(0) += v;
        }
    }

    fn to_json(&self) -> String {
        let akt = self.both_eq + self.both_neq + self.gold_only + self.cand_only;
        let gold_p = self.both_eq + self.both_neq + self.gold_only;
        let both_p = self.both_eq + self.both_neq;
        let tot = akt + self.neither;
        let mut cat_v: Vec<(&String, &usize)> = self.catisma.iter().collect();
        cat_v.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let cat_json: Vec<String> = cat_v
            .iter()
            .take(5)
            .map(|(k, v)| format!("{{\"degisim\":{},\"sayi\":{}}}", json_escape(k), v))
            .collect();
        format!(
            "{{\"both_eq\":{},\"both_neq\":{},\"gold_only\":{},\"cand_only\":{},\"neither\":{},\"aktif_uyum_yuzde\":{:.4},\"altin_duyarlilik_yuzde\":{:.4},\"ikisi_var_kesinlik_yuzde\":{:.4},\"genel_uyum_yuzde\":{:.4},\"en_sik_catismalar\":[{}]}}",
            self.both_eq,
            self.both_neq,
            self.gold_only,
            self.cand_only,
            self.neither,
            if akt > 0 {
                pct(self.both_eq, akt)
            } else {
                100.0
            },
            if gold_p > 0 {
                pct(self.both_eq, gold_p)
            } else {
                100.0
            },
            if both_p > 0 {
                pct(self.both_eq, both_p)
            } else {
                100.0
            },
            pct(self.both_eq + self.neither, tot),
            cat_json.join(","),
        )
    }
}

#[derive(Clone, Debug)]
struct KalipOrnek {
    tb: String,
    surface: String,
    gold_lemma: String,
    gold_upos: String,
    gold_feats: String,
    cand_seg: String,
    cand_pos: String,
    cand_derived_pos: String,
    cand_feats: String,
}

impl KalipOrnek {
    fn to_json(&self) -> String {
        format!(
            "{{\"treebank\":{},\"yuzey\":{},\"altin_lemma\":{},\"altin_upos\":{},\"altin_feats\":{},\"aday_bolut\":{},\"aday_pos\":{},\"aday_turemis_pos\":{},\"aday_feats\":{}}}",
            json_escape(&self.tb),
            json_escape(&self.surface),
            json_escape(&self.gold_lemma),
            json_escape(&self.gold_upos),
            json_escape(&self.gold_feats),
            json_escape(&self.cand_seg),
            json_escape(&self.cand_pos),
            json_escape(&self.cand_derived_pos),
            json_escape(&self.cand_feats),
        )
    }
}

#[derive(Default)]
struct KalipKaydi {
    toplam: usize,
    tb_say: [usize; 3],
    upos_uyumsuz_say: usize,
    ornekler: Vec<KalipOrnek>,
}

#[derive(Clone, Debug)]
struct EsitlikOrnek {
    tb: String,
    surface: String,
    gold_lemma: String,
    gold_upos: String,
    gold_feats: String,
    adaylar: Vec<String>,
}

impl EsitlikOrnek {
    fn to_json(&self) -> String {
        let ad: Vec<String> = self.adaylar.iter().map(|s| json_escape(s)).collect();
        format!(
            "{{\"treebank\":{},\"yuzey\":{},\"altin_lemma\":{},\"altin_upos\":{},\"altin_feats\":{},\"adaylar\":[{}]}}",
            json_escape(&self.tb),
            json_escape(&self.surface),
            json_escape(&self.gold_lemma),
            json_escape(&self.gold_upos),
            json_escape(&self.gold_feats),
            ad.join(","),
        )
    }
}

fn pct(a: usize, b: usize) -> f64 {
    100.0 * a as f64 / b.max(1) as f64
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[allow(clippy::too_many_arguments)]
fn degerlendir_bir_kip<F, U>(
    tb_idx: usize,
    tb_ad: &str,
    toklar: &[UdToken],
    c: &Analyzer,
    sema: GozetimSemasi,
    mut aday_al: F,
    mut upos_fn: U,
    kayit_detay: bool,
    kaliplar: &mut HashMap<String, KalipKaydi>,
    upos_kaliplar: &mut HashMap<String, usize>,
    ozellik_tablo: &mut BTreeMap<String, OzellikSayac>,
    esitlik_ornekler: &mut Vec<EsitlikOrnek>,
) -> (Merdiven, AyirtStats)
where
    F: FnMut(&Analyzer, &UdToken) -> (Vec<Analysis>, Vec<bool>),
    U: FnMut(&Analysis, &UdFeats, Option<UposTag>) -> bool,
{
    let mut m = Merdiven::default();
    let mut ay = AyirtStats::default();

    for tok in toklar {
        m.toplam += 1;
        ay.toplam_token += 1;
        let (adaylar, lemma_ok) = aday_al(c, tok);
        if adaylar.is_empty() {
            m.oov += 1;
            continue;
        }
        let mut lm_idx: Vec<usize> = Vec::new();
        for (i, &ok) in lemma_ok.iter().enumerate() {
            if ok {
                lm_idx.push(i);
            }
        }
        if lm_idx.is_empty() {
            continue;
        }
        m.a_lemma += 1;

        let gold_fm = normalize_feats(&tok.feats, sema);

        let mut cand_feats: Vec<(FeatsMap, bool, usize)> = Vec::with_capacity(lm_idx.len());
        let mut upos_cnt = 0usize;
        let mut exact_cnt = 0usize;
        let mut near_cnt = 0usize;
        let mut le2_cnt = 0usize;
        let mut exact_no_upos = false;
        let mut near_no_upos = false;

        for &idx in &lm_idx {
            let a = &adaylar[idx];
            let uf = a.to_ud_feats();
            let raw_fm = ud_feats_to_map(&uf);
            let fm = normalize_feats(&raw_fm, sema);
            let u_ok = upos_fn(a, &uf, tok.upos);
            let d = feats_diff(&gold_fm, &fm);
            if d == 0 {
                exact_no_upos = true;
            }
            if d <= 1 {
                near_no_upos = true;
            }
            if u_ok {
                upos_cnt += 1;
                if d == 0 {
                    exact_cnt += 1;
                }
                if d <= 1 {
                    near_cnt += 1;
                }
                if d <= 2 {
                    le2_cnt += 1;
                }
            }
            cand_feats.push((fm, u_ok, d));
        }

        if upos_cnt > 0 {
            m.b_lemma_upos += 1;
        }
        if exact_cnt > 0 {
            m.c_exact += 1;
        }
        if near_cnt > 0 {
            m.d_near += 1;
        }
        if le2_cnt > 0 {
            m.d2_le2 += 1;
        }
        if exact_no_upos {
            m.c_exact_upos_haric += 1;
        }
        if near_no_upos {
            m.d_near_upos_haric += 1;
        }

        let min_d_upos = cand_feats.iter().filter(|x| x.1).map(|x| x.2).min();
        let best_upos_cnt = match min_d_upos {
            Some(md) => cand_feats.iter().filter(|x| x.1 && x.2 == md).count(),
            None => 0,
        };
        let min_d_all = cand_feats.iter().map(|x| x.2).min().unwrap_or(usize::MAX);
        let best_all_cnt = if let Some(md) = min_d_upos {
            cand_feats.iter().filter(|x| x.1 && x.2 == md).count()
        } else {
            cand_feats.iter().filter(|x| x.2 == min_d_all).count()
        };

        ay.lemma_eslesen.kaydet(lm_idx.len());
        ay.upos_sonrasi.kaydet(upos_cnt);
        ay.exact_sonrasi.kaydet(exact_cnt);
        ay.near_sonrasi.kaydet(near_cnt);
        ay.en_iyi_upos_sonrasi.kaydet(best_upos_cnt);
        ay.en_iyi_tum_sonrasi.kaydet(best_all_cnt);

        if lm_idx.len() >= 2 {
            ay.belirsiz_lemma.kaydet(lm_idx.len());
            ay.belirsiz_upos.kaydet(upos_cnt);
            ay.belirsiz_exact.kaydet(exact_cnt);
            ay.belirsiz_near.kaydet(near_cnt);
            ay.belirsiz_en_iyi_upos.kaydet(best_upos_cnt);
            ay.belirsiz_en_iyi_tum.kaydet(best_all_cnt);

            let first_u = cand_feats[0].1;
            let first_fm = &cand_feats[0].0;
            if cand_feats
                .iter()
                .all(|x| x.1 == first_u && x.0 == *first_fm)
            {
                ay.belirsiz_ayni_feats_upos += 1;
            }

            if kayit_detay && best_upos_cnt >= 2 && esitlik_ornekler.len() < 25 {
                let md = min_d_upos.unwrap_or(0);
                let tied: Vec<String> = lm_idx
                    .iter()
                    .zip(&cand_feats)
                    .filter(|(_, x)| x.1 && x.2 == md)
                    .map(|(&idx, x)| {
                        let a = &adaylar[idx];
                        let ekler: Vec<&str> = a.morphemes.iter().map(|e| e.id.as_str()).collect();
                        format!(
                            "{} [{}/{}|{}] ({})",
                            a.segmentation(),
                            a.pos.as_str(),
                            a.derived_pos().as_str(),
                            ekler.join("+"),
                            feats_canonical_str(&x.0),
                        )
                    })
                    .collect();
                esitlik_ornekler.push(EsitlikOrnek {
                    tb: tb_ad.to_string(),
                    surface: tok.surface.clone(),
                    gold_lemma: tok.lemma_raw.clone(),
                    gold_upos: tok.upos_raw.clone(),
                    gold_feats: feats_canonical_str(&gold_fm),
                    adaylar: tied,
                });
            }
        }

        if !kayit_detay {
            continue;
        }

        // En iyi tekil aday: önce UPOS uyumu, sonra en küçük diff, sonra aday FEATS boyutu.
        let mut best_pos = 0usize;
        for j in 1..cand_feats.len() {
            let cur = &cand_feats[j];
            let best = &cand_feats[best_pos];
            let cur_key = (!cur.1, cur.2, cur.0.len());
            let best_key = (!best.1, best.2, best.0.len());
            if cur_key < best_key {
                best_pos = j;
            }
        }
        let best_cand = &adaylar[lm_idx[best_pos]];
        let (ref best_fm, best_upos_ok, best_diff) = cand_feats[best_pos];

        // 5. Özellik bazında uyum.
        let mut tum_anahtarlar: BTreeSet<&str> = BTreeSet::new();
        for k in gold_fm.keys() {
            tum_anahtarlar.insert(k.as_str());
        }
        for k in best_fm.keys() {
            tum_anahtarlar.insert(k.as_str());
        }
        for k in &tum_anahtarlar {
            let entry = ozellik_tablo.entry((*k).to_string()).or_default();
            match (gold_fm.get(*k), best_fm.get(*k)) {
                (Some(g), Some(cv)) if g == cv => entry.both_eq += 1,
                (Some(g), Some(cv)) => {
                    entry.both_neq += 1;
                    *entry.catisma.entry(format!("{g}→{cv}")).or_insert(0) += 1;
                }
                (Some(_), None) => entry.gold_only += 1,
                (None, Some(_)) => entry.cand_only += 1,
                (None, None) => {}
            }
        }

        // 3. (c) başarısız, (a) başarılı uyumsuzluk kalıpları.
        if exact_cnt == 0 {
            if !best_upos_ok {
                let uk = format!(
                    "{} vs {}/{}",
                    tok.upos_raw,
                    best_cand.pos.as_str(),
                    best_cand.derived_pos().as_str()
                );
                *upos_kaliplar.entry(uk).or_insert(0) += 1;
            }
            let sig = if best_diff == 0 {
                format!(
                    "UPOS_YALNIZ(gold:{} ↔ cand:{}/{})",
                    tok.upos_raw,
                    best_cand.pos.as_str(),
                    best_cand.derived_pos().as_str()
                )
            } else {
                feats_delta_sig(&gold_fm, best_fm)
            };
            let kayit = kaliplar.entry(sig).or_default();
            kayit.toplam += 1;
            kayit.tb_say[tb_idx] += 1;
            if !best_upos_ok {
                kayit.upos_uyumsuz_say += 1;
            }
            if kayit.ornekler.len() < 5 {
                kayit.ornekler.push(KalipOrnek {
                    tb: tb_ad.to_string(),
                    surface: tok.surface.clone(),
                    gold_lemma: tok.lemma_raw.clone(),
                    gold_upos: tok.upos_raw.clone(),
                    gold_feats: feats_canonical_str(&gold_fm),
                    cand_seg: best_cand.segmentation(),
                    cand_pos: best_cand.pos.as_str().to_string(),
                    cand_derived_pos: best_cand.derived_pos().as_str().to_string(),
                    cand_feats: feats_canonical_str(best_fm),
                });
            }
        }
    }

    if kayit_detay {
        for v in ozellik_tablo.values_mut() {
            let aktif = v.both_eq + v.both_neq + v.gold_only + v.cand_only;
            v.neither = m.a_lemma.saturating_sub(aktif);
        }
    }

    (m, ay)
}

type DomEntry = Option<(String, usize, usize)>;
type CatisanTip = (String, String, usize, [DomEntry; 3]);
type TbSayim = [HashMap<String, usize>; 3];
type OzellikTrainTablo = HashMap<(String, String), BTreeMap<String, TbSayim>>;

struct TrainCatismaSonuc {
    ortak2_tip: usize,
    catisan2_tip: usize,
    ortak2_token: usize,
    catisan2_token: usize,
    ortak3_tip: usize,
    catisan3_tip: usize,
    ortak3_token: usize,
    catisan3_token: usize,
    ikili: [(String, usize, usize, usize, usize); 3],
    ozellik_catisma: Vec<(String, usize, usize, usize, usize, usize, usize)>,
    en_sik_catisan: Vec<CatisanTip>,
}

impl TrainCatismaSonuc {
    fn to_json(&self) -> String {
        let ikili_json: Vec<String> = self
            .ikili
            .iter()
            .map(|(ad, ot, ct, ow, cw)| {
                format!(
                    "{{\"cift\":{},\"ortak_tip\":{},\"catisan_tip\":{},\"catisan_tip_yuzde\":{:.4},\"ortak_token\":{},\"catisan_token\":{},\"catisan_token_yuzde\":{:.4}}}",
                    json_escape(ad),
                    ot,
                    ct,
                    pct(*ct, *ot),
                    ow,
                    cw,
                    pct(*cw, *ow),
                )
            })
            .collect();
        let oz_json: Vec<String> = self
            .ozellik_catisma
            .iter()
            .map(|(k, ot, ct, dct, ow, cw, dcw)| {
                format!(
                    "{{\"ozellik\":{},\"ortak_tip\":{},\"catisan_tip\":{},\"catisan_tip_yuzde\":{:.4},\"deger_catisan_tip\":{},\"deger_catisan_tip_yuzde\":{:.4},\"ortak_token\":{},\"catisan_token\":{},\"catisan_token_yuzde\":{:.4},\"deger_catisan_token\":{},\"deger_catisan_token_yuzde\":{:.4}}}",
                    json_escape(k),
                    ot,
                    ct,
                    pct(*ct, *ot),
                    dct,
                    pct(*dct, *ot),
                    ow,
                    cw,
                    pct(*cw, *ow),
                    dcw,
                    pct(*dcw, *ow),
                )
            })
            .collect();
        let fmt_dom = |o: &DomEntry| match o {
            Some((f, dc, tc)) => format!(
                "{{\"feats\":{},\"baskin_sayi\":{},\"toplam\":{}}}",
                json_escape(f),
                dc,
                tc
            ),
            None => "null".to_string(),
        };
        let top_json: Vec<String> = self
            .en_sik_catisan
            .iter()
            .map(|(surf, lem, tok_w, doms)| {
                format!(
                    "{{\"yuzey\":{},\"lemma\":{},\"toplam_token\":{},\"BOUN\":{},\"Kenet\":{},\"Penn\":{}}}",
                    json_escape(surf),
                    json_escape(lem),
                    tok_w,
                    fmt_dom(&doms[0]),
                    fmt_dom(&doms[1]),
                    fmt_dom(&doms[2]),
                )
            })
            .collect();
        format!(
            "{{\"ortak_en_az_2_tip\":{},\"catisan_en_az_2_tip\":{},\"catisan_en_az_2_tip_yuzde\":{:.4},\"ortak_en_az_2_token\":{},\"catisan_en_az_2_token\":{},\"catisan_en_az_2_token_yuzde\":{:.4},\"ortak_3_tip\":{},\"catisan_3_tip\":{},\"catisan_3_tip_yuzde\":{:.4},\"ortak_3_token\":{},\"catisan_3_token\":{},\"catisan_3_token_yuzde\":{:.4},\"ikili\":[{}],\"ozellik_bazinda\":[{}],\"en_sik_catisan_tipler\":[{}]}}",
            self.ortak2_tip,
            self.catisan2_tip,
            pct(self.catisan2_tip, self.ortak2_tip),
            self.ortak2_token,
            self.catisan2_token,
            pct(self.catisan2_token, self.ortak2_token),
            self.ortak3_tip,
            self.catisan3_tip,
            pct(self.catisan3_tip, self.ortak3_tip),
            self.ortak3_token,
            self.catisan3_token,
            pct(self.catisan3_token, self.ortak3_token),
            ikili_json.join(","),
            oz_json.join(","),
            top_json.join(","),
        )
    }
}

fn train_catisma_olc(
    train_veriler: &[(&str, Vec<UdToken>)],
    sema: GozetimSemasi,
) -> TrainCatismaSonuc {
    let mut tablo: HashMap<(String, String), TbSayim> = HashMap::new();
    let mut oz_tablo: OzellikTrainTablo = HashMap::new();
    let mut tum_oz: BTreeSet<String> = BTreeSet::new();

    for (ti, (_, toklar)) in train_veriler.iter().enumerate() {
        for tok in toklar {
            let key = (kucult(&tok.surface), tok.lemma_norm.clone());
            let norm_fm = normalize_feats(&tok.feats, sema);
            let f_str = if sema == GozetimSemasi::Ham {
                tok.feats_raw.clone()
            } else {
                feats_canonical_str(&norm_fm)
            };
            let entry = tablo.entry(key.clone()).or_default();
            *entry[ti].entry(f_str).or_insert(0) += 1;

            let oz_e = oz_tablo.entry(key).or_default();
            for (k, v) in &norm_fm {
                tum_oz.insert(k.clone());
                let arr = oz_e.entry(k.clone()).or_default();
                *arr[ti].entry(v.clone()).or_insert(0) += 1;
            }
        }
    }

    let baskin = |m: &HashMap<String, usize>| -> DomEntry {
        if m.is_empty() {
            return None;
        }
        let top: usize = m.values().sum();
        let mut best: Option<(&String, usize)> = None;
        for (k, &v) in m {
            match best {
                None => best = Some((k, v)),
                Some((bk, bv)) if v > bv || (v == bv && k < bk) => best = Some((k, v)),
                _ => {}
            }
        }
        best.map(|(k, v)| (k.clone(), v, top))
    };

    let mut ortak2_tip = 0usize;
    let mut catisan2_tip = 0usize;
    let mut ortak2_token = 0usize;
    let mut catisan2_token = 0usize;
    let mut ortak3_tip = 0usize;
    let mut catisan3_tip = 0usize;
    let mut ortak3_token = 0usize;
    let mut catisan3_token = 0usize;

    let mut ikili_say = [(0usize, 0usize, 0usize, 0usize); 3];
    let mut catisan_liste: Vec<CatisanTip> = Vec::new();

    let mut oz_say: BTreeMap<String, (usize, usize, usize, usize, usize, usize)> = BTreeMap::new();
    for k in &tum_oz {
        oz_say.insert(k.clone(), (0, 0, 0, 0, 0, 0));
    }

    for ((surf, lem), arr) in &tablo {
        let doms: [DomEntry; 3] = [baskin(&arr[0]), baskin(&arr[1]), baskin(&arr[2])];
        let present: usize = doms.iter().filter(|x| x.is_some()).count();
        if present < 2 {
            continue;
        }
        let top_tok: usize = doms.iter().filter_map(|x| x.as_ref().map(|t| t.2)).sum();
        let distinct: BTreeSet<&str> = doms
            .iter()
            .filter_map(|x| x.as_ref().map(|t| t.0.as_str()))
            .collect();
        let catisir = distinct.len() >= 2;

        ortak2_tip += 1;
        ortak2_token += top_tok;
        if catisir {
            catisan2_tip += 1;
            catisan2_token += top_tok;
            catisan_liste.push((surf.clone(), lem.clone(), top_tok, doms.clone()));
        }
        if present == 3 {
            ortak3_tip += 1;
            ortak3_token += top_tok;
            if catisir {
                catisan3_tip += 1;
                catisan3_token += top_tok;
            }
        }

        for (pi, (a, b)) in [(0, 1), (0, 2), (1, 2)].into_iter().enumerate() {
            if let (Some(da), Some(db)) = (&doms[a], &doms[b]) {
                let w = da.2 + db.2;
                ikili_say[pi].0 += 1;
                ikili_say[pi].2 += w;
                if da.0 != db.0 {
                    ikili_say[pi].1 += 1;
                    ikili_say[pi].3 += w;
                }
            }
        }

        let oz_m = oz_tablo.get(&(surf.clone(), lem.clone()));
        for k in &tum_oz {
            let mut f_doms: [Option<String>; 3] = [None, None, None];
            let mut any_present_feat = false;
            for ti in 0..3 {
                let Some((_, _, tb_top)) = &doms[ti] else {
                    continue;
                };
                let mut val_counts: HashMap<String, usize> = HashMap::new();
                let mut present_sum = 0usize;
                if let Some(om) = oz_m
                    && let Some(farr) = om.get(k)
                {
                    for (v, &cnt) in &farr[ti] {
                        val_counts.insert(v.clone(), cnt);
                        present_sum += cnt;
                    }
                }
                if present_sum > 0 {
                    any_present_feat = true;
                }
                let yok = tb_top.saturating_sub(present_sum);
                if yok > 0 {
                    val_counts.insert("∅".to_string(), yok);
                }
                f_doms[ti] = baskin(&val_counts).map(|x| x.0);
            }
            if !any_present_feat {
                continue;
            }
            let vals: BTreeSet<&str> = f_doms.iter().filter_map(|x| x.as_deref()).collect();
            let non_empty_vals: BTreeSet<&str> = f_doms
                .iter()
                .filter_map(|x| x.as_deref())
                .filter(|&v| v != "∅")
                .collect();
            let rec = oz_say.get_mut(k).expect("ozellik anahtari");
            rec.0 += 1;
            rec.3 += top_tok;
            if vals.len() >= 2 {
                rec.1 += 1;
                rec.4 += top_tok;
            }
            if non_empty_vals.len() >= 2 {
                rec.2 += 1;
                rec.5 += top_tok;
            }
        }
    }

    catisan_liste.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    catisan_liste.truncate(25);

    let mut ozellik_catisma: Vec<_> = oz_say
        .into_iter()
        .map(|(k, v)| (k, v.0, v.1, v.2, v.3, v.4, v.5))
        .collect();
    ozellik_catisma.sort_by(|a, b| b.5.cmp(&a.5).then_with(|| a.0.cmp(&b.0)));

    let ikili = [
        (
            "BOUN_vs_Kenet".to_string(),
            ikili_say[0].0,
            ikili_say[0].1,
            ikili_say[0].2,
            ikili_say[0].3,
        ),
        (
            "BOUN_vs_Penn".to_string(),
            ikili_say[1].0,
            ikili_say[1].1,
            ikili_say[1].2,
            ikili_say[1].3,
        ),
        (
            "Kenet_vs_Penn".to_string(),
            ikili_say[2].0,
            ikili_say[2].1,
            ikili_say[2].2,
            ikili_say[2].3,
        ),
    ];

    TrainCatismaSonuc {
        ortak2_tip,
        catisan2_tip,
        ortak2_token,
        catisan2_token,
        ortak3_tip,
        catisan3_tip,
        ortak3_token,
        catisan3_token,
        ikili,
        ozellik_catisma,
        en_sik_catisan: catisan_liste,
    }
}

fn yazdir_merdiven(baslik: &str, tb_sonuclar: &[(&str, Merdiven)], mikro: &Merdiven) {
    println!("\n=== {baslik} ===");
    println!(
        "{:<8} {:>7} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}",
        "Küme", "Token", "(e)OOV%", "(a)Lem%", "(b)+UP%", "(c)Tam%", "(d)≤1%", "≤2%", "Tam(-UP)"
    );
    for (ad, m) in tb_sonuclar {
        println!(
            "{:<8} {:>7} {:>7.2}% {:>7.2}% {:>7.2}% {:>7.2}% {:>7.2}% {:>7.2}% {:>7.2}%",
            ad,
            m.toplam,
            pct(m.oov, m.toplam),
            pct(m.a_lemma, m.toplam),
            pct(m.b_lemma_upos, m.toplam),
            pct(m.c_exact, m.toplam),
            pct(m.d_near, m.toplam),
            pct(m.d2_le2, m.toplam),
            pct(m.c_exact_upos_haric, m.toplam),
        );
    }
    println!(
        "{:<8} {:>7} {:>7.2}% {:>7.2}% {:>7.2}% {:>7.2}% {:>7.2}% {:>7.2}% {:>7.2}%",
        "MİKRO",
        mikro.toplam,
        pct(mikro.oov, mikro.toplam),
        pct(mikro.a_lemma, mikro.toplam),
        pct(mikro.b_lemma_upos, mikro.toplam),
        pct(mikro.c_exact, mikro.toplam),
        pct(mikro.d_near, mikro.toplam),
        pct(mikro.d2_le2, mikro.toplam),
        pct(mikro.c_exact_upos_haric, mikro.toplam),
    );
}

fn merdiven_grup_json(tb_sonuclar: &[(&str, Merdiven)], mikro: &Merdiven) -> String {
    let mut parts: Vec<String> = tb_sonuclar
        .iter()
        .map(|(ad, m)| format!("{}:{}", json_escape(ad), m.to_json()))
        .collect();
    parts.push(format!("\"mikro\":{}", mikro.to_json()));
    format!("{{{}}}", parts.join(","))
}

fn ayirt_grup_json(tb_sonuclar: &[(&str, AyirtStats)], mikro: &AyirtStats) -> String {
    let mut parts: Vec<String> = tb_sonuclar
        .iter()
        .map(|(ad, a)| format!("{}:{}", json_escape(ad), a.to_json()))
        .collect();
    parts.push(format!("\"mikro\":{}", mikro.to_json()));
    format!("{{{}}}", parts.join(","))
}

fn kalip_liste_json(kaliplar: &HashMap<String, KalipKaydi>, limit: usize) -> String {
    let mut sirali: Vec<(&String, &KalipKaydi)> = kaliplar.iter().collect();
    sirali.sort_by(|a, b| b.1.toplam.cmp(&a.1.toplam).then_with(|| a.0.cmp(b.0)));
    let items: Vec<String> = sirali
        .iter()
        .take(limit)
        .enumerate()
        .map(|(i, (sig, rec))| {
            let orn: Vec<String> = rec.ornekler.iter().map(KalipOrnek::to_json).collect();
            format!(
                "{{\"sira\":{},\"kalip\":{},\"toplam\":{},\"BOUN\":{},\"Kenet\":{},\"Penn\":{},\"upos_uyumsuz\":{},\"ornekler\":[{}]}}",
                i + 1,
                json_escape(sig),
                rec.toplam,
                rec.tb_say[0],
                rec.tb_say[1],
                rec.tb_say[2],
                rec.upos_uyumsuz_say,
                orn.join(","),
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn main() {
    let t0 = Instant::now();
    let cikti_yol = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "makale/deneyler/sonuclar/m1b_kapsam.json".to_string());
    let c = Analyzer::new();

    let dev_veriler: Vec<(&str, Vec<UdToken>)> = DEV_DOSYALAR
        .iter()
        .map(|(ad, yol)| (*ad, ud_oku(yol)))
        .collect();
    let train_veriler: Vec<(&str, Vec<UdToken>)> = TRAIN_DOSYALAR
        .iter()
        .map(|(ad, yol)| (*ad, ud_oku(yol)))
        .collect();

    // Ana ölçüm (ham to_ud_feats + Strict UD-lemma + mevcut UPOS)
    let mut ana_m: Vec<(&str, Merdiven)> = Vec::new();
    let mut ana_ay: Vec<(&str, AyirtStats)> = Vec::new();
    let mut ana_mikro_m = Merdiven::default();
    let mut ana_mikro_ay = AyirtStats::default();
    let mut kaliplar: HashMap<String, KalipKaydi> = HashMap::new();
    let mut upos_kaliplar: HashMap<String, usize> = HashMap::new();
    let mut ozellik_tb: Vec<(&str, BTreeMap<String, OzellikSayac>)> = Vec::new();
    let mut esitlik_ornekler: Vec<EsitlikOrnek> = Vec::new();

    // Karşılaştırmalı ham kipler:
    let mut derived_only_m: Vec<(&str, Merdiven)> = Vec::new();
    let mut derived_only_mikro = Merdiven::default();
    let mut kaba_upos_m: Vec<(&str, Merdiven)> = Vec::new();
    let mut kaba_upos_mikro = Merdiven::default();
    let mut derin_kok_m: Vec<(&str, Merdiven)> = Vec::new();
    let mut derin_kok_mikro = Merdiven::default();
    let mut lem_cand_m: Vec<(&str, Merdiven)> = Vec::new();
    let mut lem_cand_mikro = Merdiven::default();

    // 6. Önerilen gözetim şemaları (Şema A ve Şema B):
    let mut sema_a_m: Vec<(&str, Merdiven)> = Vec::new();
    let mut sema_a_ay: Vec<(&str, AyirtStats)> = Vec::new();
    let mut sema_a_mikro_m = Merdiven::default();
    let mut sema_a_mikro_ay = AyirtStats::default();
    let mut sema_a_kaliplar: HashMap<String, KalipKaydi> = HashMap::new();
    let mut sema_a_upos_kal: HashMap<String, usize> = HashMap::new();
    let mut sema_a_oz_tb: Vec<(&str, BTreeMap<String, OzellikSayac>)> = Vec::new();
    let mut sema_a_esitlik: Vec<EsitlikOrnek> = Vec::new();

    let mut sema_b_m: Vec<(&str, Merdiven)> = Vec::new();
    let mut sema_b_ay: Vec<(&str, AyirtStats)> = Vec::new();
    let mut sema_b_mikro_m = Merdiven::default();
    let mut sema_b_mikro_ay = AyirtStats::default();
    let mut sema_b_kaliplar: HashMap<String, KalipKaydi> = HashMap::new();

    let mut bos_kal = HashMap::new();
    let mut bos_up = HashMap::new();
    let mut bos_oz = BTreeMap::new();
    let mut bos_es = Vec::new();

    let strict_ud_aday = |an: &Analyzer, tok: &UdToken| {
        let adl = an.analyze(&tok.surface);
        let ok = adl
            .iter()
            .map(|a| strict_ud_lemma_uyumlu(&tok.surface, a, &tok.lemma_norm))
            .collect();
        (adl, ok)
    };

    for (ti, (ad, toklar)) in dev_veriler.iter().enumerate() {
        let mut tb_oz = BTreeMap::new();
        let (m, ay) = degerlendir_bir_kip(
            ti,
            ad,
            toklar,
            &c,
            GozetimSemasi::Ham,
            strict_ud_aday,
            |a, _uf, u| upos_uyumlu_mevcut(a, u),
            true,
            &mut kaliplar,
            &mut upos_kaliplar,
            &mut tb_oz,
            &mut esitlik_ornekler,
        );
        ana_mikro_m.ekle(&m);
        ana_mikro_ay.ekle(&ay);
        ana_m.push((ad, m));
        ana_ay.push((ad, ay));
        ozellik_tb.push((ad, tb_oz));

        let (m_do, _) = degerlendir_bir_kip(
            ti,
            ad,
            toklar,
            &c,
            GozetimSemasi::Ham,
            strict_ud_aday,
            |a, _uf, u| upos_uyumlu_siki_derived(a, u),
            false,
            &mut bos_kal,
            &mut bos_up,
            &mut bos_oz,
            &mut bos_es,
        );
        derived_only_mikro.ekle(&m_do);
        derived_only_m.push((ad, m_do));

        let (m_ku, _) = degerlendir_bir_kip(
            ti,
            ad,
            toklar,
            &c,
            GozetimSemasi::Ham,
            strict_ud_aday,
            upos_uyumlu_kaba,
            false,
            &mut bos_kal,
            &mut bos_up,
            &mut bos_oz,
            &mut bos_es,
        );
        kaba_upos_mikro.ekle(&m_ku);
        kaba_upos_m.push((ad, m_ku));

        let (m_dk, _) = degerlendir_bir_kip(
            ti,
            ad,
            toklar,
            &c,
            GozetimSemasi::Ham,
            |an, tok| {
                let adl = an.analyze(&tok.surface);
                let ok = adl
                    .iter()
                    .map(|a| dogru_kok_str(&a.root, &tok.lemma_norm))
                    .collect();
                (adl, ok)
            },
            |a, _uf, u| upos_uyumlu_mevcut(a, u),
            false,
            &mut bos_kal,
            &mut bos_up,
            &mut bos_oz,
            &mut bos_es,
        );
        derin_kok_mikro.ekle(&m_dk);
        derin_kok_m.push((ad, m_dk));

        let (m_lc, _) = degerlendir_bir_kip(
            ti,
            ad,
            toklar,
            &c,
            GozetimSemasi::Ham,
            |an, tok| {
                let adl = an.lemma_candidates(&tok.surface);
                let ok = adl
                    .iter()
                    .map(|a| dogru_kok_str(&a.root, &tok.lemma_norm))
                    .collect();
                (adl, ok)
            },
            |a, _uf, u| upos_uyumlu_mevcut(a, u),
            false,
            &mut bos_kal,
            &mut bos_up,
            &mut bos_oz,
            &mut bos_es,
        );
        lem_cand_mikro.ekle(&m_lc);
        lem_cand_m.push((ad, m_lc));

        // Şema A
        let mut sa_oz = BTreeMap::new();
        let (ma, aya) = degerlendir_bir_kip(
            ti,
            ad,
            toklar,
            &c,
            GozetimSemasi::SemaA,
            strict_ud_aday,
            upos_uyumlu_kaba,
            true,
            &mut sema_a_kaliplar,
            &mut sema_a_upos_kal,
            &mut sa_oz,
            &mut sema_a_esitlik,
        );
        sema_a_mikro_m.ekle(&ma);
        sema_a_mikro_ay.ekle(&aya);
        sema_a_m.push((ad, ma));
        sema_a_ay.push((ad, aya));
        sema_a_oz_tb.push((ad, sa_oz));

        // Şema B
        let (mb, ayb) = degerlendir_bir_kip(
            ti,
            ad,
            toklar,
            &c,
            GozetimSemasi::SemaB,
            strict_ud_aday,
            upos_uyumlu_kaba,
            true,
            &mut sema_b_kaliplar,
            &mut bos_up,
            &mut bos_oz,
            &mut bos_es,
        );
        sema_b_mikro_m.ekle(&mb);
        sema_b_mikro_ay.ekle(&ayb);
        sema_b_m.push((ad, mb));
        sema_b_ay.push((ad, ayb));
    }

    // BOUN MWT duyarlılığı (Ham ve Şema A)
    let boun_mwt_disi: Vec<UdToken> = dev_veriler[0]
        .1
        .iter()
        .filter(|t| !t.is_mwt)
        .cloned()
        .collect();
    let boun_mwt_yalniz: Vec<UdToken> = dev_veriler[0]
        .1
        .iter()
        .filter(|t| t.is_mwt)
        .cloned()
        .collect();
    let (m_boun_nonmwt, _) = degerlendir_bir_kip(
        0,
        "BOUN-nonMWT",
        &boun_mwt_disi,
        &c,
        GozetimSemasi::Ham,
        strict_ud_aday,
        |a, _uf, u| upos_uyumlu_mevcut(a, u),
        false,
        &mut bos_kal,
        &mut bos_up,
        &mut bos_oz,
        &mut bos_es,
    );
    let (m_boun_mwt, _) = degerlendir_bir_kip(
        0,
        "BOUN-MWT",
        &boun_mwt_yalniz,
        &c,
        GozetimSemasi::Ham,
        strict_ud_aday,
        |a, _uf, u| upos_uyumlu_mevcut(a, u),
        false,
        &mut bos_kal,
        &mut bos_up,
        &mut bos_oz,
        &mut bos_es,
    );
    let (m_boun_sa_nonmwt, _) = degerlendir_bir_kip(
        0,
        "BOUN-SA-nonMWT",
        &boun_mwt_disi,
        &c,
        GozetimSemasi::SemaA,
        strict_ud_aday,
        upos_uyumlu_kaba,
        false,
        &mut bos_kal,
        &mut bos_up,
        &mut bos_oz,
        &mut bos_es,
    );

    // 4. Train ağaç bankaları arası çelişki (Ham, Şema A, Şema B)
    let tc_ham = train_catisma_olc(&train_veriler, GozetimSemasi::Ham);
    let tc_sa = train_catisma_olc(&train_veriler, GozetimSemasi::SemaA);
    let tc_sb = train_catisma_olc(&train_veriler, GozetimSemasi::SemaB);

    // Konsol özeti
    yazdir_merdiven(
        "1. HAM KAPSAM MERDİVENİ (Strict + UD-lemma + mevcut UPOS)",
        &ana_m,
        &ana_mikro_m,
    );
    yazdir_merdiven(
        "6a. ÖNERİLEN ŞEMA A (11 özellik + sıfır-ek normalleştirme + kaba UPOS)",
        &sema_a_m,
        &sema_a_mikro_m,
    );
    yazdir_merdiven(
        "6b. ÖNERİLEN ŞEMA B (Şema A + eksiz Case=Nom/Number=Sing + Mood=Gen + Pqp→Past)",
        &sema_b_m,
        &sema_b_mikro_m,
    );
    println!(
        "\nBOUN MWT duyarlılığı: Ham non-MWT ({}) c=%{:.2} d=%{:.2} | Ham MWT ({}) c=%{:.2} d=%{:.2} | ŞemaA non-MWT c=%{:.2} d=%{:.2}",
        m_boun_nonmwt.toplam,
        pct(m_boun_nonmwt.c_exact, m_boun_nonmwt.toplam),
        pct(m_boun_nonmwt.d_near, m_boun_nonmwt.toplam),
        m_boun_mwt.toplam,
        pct(m_boun_mwt.c_exact, m_boun_mwt.toplam),
        pct(m_boun_mwt.d_near, m_boun_mwt.toplam),
        pct(m_boun_sa_nonmwt.c_exact, m_boun_sa_nonmwt.toplam),
        pct(m_boun_sa_nonmwt.d_near, m_boun_sa_nonmwt.toplam),
    );

    println!("\n=== AYIRT EDİCİLİK KIYASI (MİKRO) ===");
    for (ad, ay) in [
        ("Ham", &ana_mikro_ay),
        ("Şema A", &sema_a_mikro_ay),
        ("Şema B", &sema_b_mikro_ay),
    ] {
        let bl = &ay.belirsiz_lemma;
        println!(
            "{:<7}: |L|=1 %{:.2} (tüm %{:.2}) | |L|>=2={} (aynı FEATS+UPOS: %{:.2}) -> UPOS tek=%{:.2} | Exact tek=%{:.2} | Near tek=%{:.2} | Best(UPOS) ort={:.3} tek=%{:.2}",
            ad,
            ay.lemma_eslesen.tek_yuzde(),
            pct(ay.lemma_eslesen.c1, ay.toplam_token),
            bl.toplam_token,
            pct(ay.belirsiz_ayni_feats_upos, bl.toplam_token),
            ay.belirsiz_upos.tek_yuzde(),
            ay.belirsiz_exact.tek_yuzde(),
            ay.belirsiz_near.tek_yuzde(),
            ay.belirsiz_en_iyi_upos.ort(),
            ay.belirsiz_en_iyi_upos.tek_yuzde(),
        );
    }

    println!("\n=== TRAIN AĞAÇ BANKALARI ARASI ÇELİŞKİ KIYASI ===");
    for (ad, tc) in [("Ham", &tc_ham), ("Şema A", &tc_sa), ("Şema B", &tc_sb)] {
        println!(
            "{:<7}: ≥2 tb tip=%{:.2} ({}/{}), tok=%{:.2} ({}/{}) | 3 tb tip=%{:.2}, tok=%{:.2} | B-K tok=%{:.2}, B-P tok=%{:.2}, K-P tok=%{:.2}",
            ad,
            pct(tc.catisan2_tip, tc.ortak2_tip),
            tc.catisan2_tip,
            tc.ortak2_tip,
            pct(tc.catisan2_token, tc.ortak2_token),
            tc.catisan2_token,
            tc.ortak2_token,
            pct(tc.catisan3_tip, tc.ortak3_tip),
            pct(tc.catisan3_token, tc.ortak3_token),
            pct(tc.ikili[0].4, tc.ikili[0].3),
            pct(tc.ikili[1].4, tc.ikili[1].3),
            pct(tc.ikili[2].4, tc.ikili[2].3),
        );
    }

    println!("\n=== ŞEMA A KALAN İLK 15 UYUMSUZLUK KALIBI ===");
    let mut sa_sirali: Vec<(&String, &KalipKaydi)> = sema_a_kaliplar.iter().collect();
    sa_sirali.sort_by(|a, b| b.1.toplam.cmp(&a.1.toplam).then_with(|| a.0.cmp(b.0)));
    for (i, (sig, rec)) in sa_sirali.iter().take(15).enumerate() {
        let orn: Vec<String> = rec
            .ornekler
            .iter()
            .take(2)
            .map(|o| {
                format!(
                    "{}:{}({})[{}]↔{}[{}]",
                    o.tb, o.surface, o.gold_lemma, o.gold_upos, o.cand_seg, o.cand_derived_pos
                )
            })
            .collect();
        println!(
            "{:>2}. {:>4} (B:{:>3} K:{:>3} P:{:>3} upX:{:>3}) {}  ||  {}",
            i + 1,
            rec.toplam,
            rec.tb_say[0],
            rec.tb_say[1],
            rec.tb_say[2],
            rec.upos_uyumsuz_say,
            sig,
            orn.join(" ; ")
        );
    }

    println!("\n=== ŞEMA A ÖZELLİK BAZINDA UYUM (DEV) ===");
    let mut sa_oz_keys: BTreeSet<String> = BTreeSet::new();
    for (_, m) in &sema_a_oz_tb {
        for k in m.keys() {
            sa_oz_keys.insert(k.clone());
        }
    }
    for k in &sa_oz_keys {
        let mut mikro_o = OzellikSayac::default();
        let mut tb_s = Vec::new();
        for (_, m) in &sema_a_oz_tb {
            let s = m.get(k).cloned().unwrap_or_default();
            mikro_o.ekle(&s);
            let akt = s.both_eq + s.both_neq + s.gold_only + s.cand_only;
            let gp = s.both_eq + s.both_neq + s.gold_only;
            tb_s.push(format!(
                "{:>5.1}/{:>5.1}",
                if akt > 0 { pct(s.both_eq, akt) } else { 100.0 },
                if gp > 0 { pct(s.both_eq, gp) } else { 100.0 },
            ));
        }
        println!(
            "  {:<13}: B={} | K={} | P={} | eq={} neq={} gO={} cO={}",
            k,
            tb_s[0],
            tb_s[1],
            tb_s[2],
            mikro_o.both_eq,
            mikro_o.both_neq,
            mikro_o.gold_only,
            mikro_o.cand_only,
        );
    }

    // Özellik JSON yardımcısı
    let ozellik_tablo_json = |oz_list: &[(&str, BTreeMap<String, OzellikSayac>)]| -> String {
        let mut keys: BTreeSet<String> = BTreeSet::new();
        for (_, m) in oz_list {
            for k in m.keys() {
                keys.insert(k.clone());
            }
        }
        let rows: Vec<String> = keys
            .iter()
            .map(|k| {
                let mut mikro = OzellikSayac::default();
                let mut tb_parts = Vec::new();
                for (ad, m) in oz_list {
                    let s = m.get(k).cloned().unwrap_or_default();
                    mikro.ekle(&s);
                    tb_parts.push(format!("{}:{}", json_escape(ad), s.to_json()));
                }
                tb_parts.push(format!("\"mikro\":{}", mikro.to_json()));
                format!("{}:{{{}}}", json_escape(k), tb_parts.join(","))
            })
            .collect();
        format!("{{{}}}", rows.join(","))
    };

    let mut up_sirali: Vec<(&String, &usize)> = upos_kaliplar.iter().collect();
    up_sirali.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    let upos_uyumsuz_json: Vec<String> = up_sirali
        .iter()
        .take(20)
        .map(|(k, v)| format!("{{\"kalip\":{},\"sayi\":{}}}", json_escape(k), v))
        .collect();

    let esitlik_json: Vec<String> = esitlik_ornekler.iter().map(EsitlikOrnek::to_json).collect();
    let sema_a_esitlik_json: Vec<String> =
        sema_a_esitlik.iter().map(EsitlikOrnek::to_json).collect();

    // JSON yazımı (mutlak yol yok)
    let json = format!(
        concat!(
            "{{\n",
            "  \"meta\": {{\n",
            "    \"gorev\": \"dm-m1b-gate\",\n",
            "    \"dev_kumesi\": [\"BOUN-dev.conllu\", \"Kenet-dev.conllu\", \"Penn-dev.conllu\"],\n",
            "    \"train_kumesi\": [\"BOUN-train.conllu\", \"Kenet-train.conllu\", \"Penn-train.conllu\"],\n",
            "    \"token_kurali\": \"mevcut UD kurali: MWT (a-b) yuzeyi + ilk alt sozcuk (a) altin etiketi, yalniz alfabetik (harf_mi)\",\n",
            "    \"upos_notu\": \"Analysis->UposTag deterministik 1:1 degil (Verb->{{VERB,AUX}}, Conjunction->{{CCONJ,SCONJ}}, Abbreviation/Duplicator pos_compatible'da yok, non-finite Vnoun/Part/Conv derived_pos'ta Noun/Adj/Adv); ana tabloda mevcut ud/mod.rs::upos_uyumlu_sec kurali (derived_pos || pos), karsilastirmada siki derived_pos ve kaba UD sinif eslemesi raporlandi.\",\n",
            "    \"karar_esigi_dev_mikro_d_yuzde\": 80.0,\n",
            "    \"olcum_suresi_sn\": {:.3}\n",
            "  }},\n",
            "  \"kapsam_merdiveni\": {{\n",
            "    \"ham_strict_ud_lemma_mevcut_upos\": {},\n",
            "    \"ham_strict_ud_lemma_siki_derived_upos\": {},\n",
            "    \"ham_strict_ud_lemma_kaba_upos\": {},\n",
            "    \"ham_strict_derin_kok_mevcut_upos\": {},\n",
            "    \"ham_lemma_candidates_mevcut_upos\": {},\n",
            "    \"boun_mwt_duyarliligi\": {{\n",
            "      \"ham_non_mwt\": {},\n",
            "      \"ham_yalniz_mwt\": {},\n",
            "      \"sema_a_non_mwt\": {}\n",
            "    }}\n",
            "  }},\n",
            "  \"ayirt_edicilik_ham\": {},\n",
            "  \"sistematik_uyumsuzluklar_ham\": {{\n",
            "    \"toplam_a_basarili_c_basarisiz\": {},\n",
            "    \"ilk_35_kalip\": {},\n",
            "    \"ilk_20_upos_uyumsuzlugu\": [{}],\n",
            "    \"en_iyi_feats_esitlik_ornekleri\": [{}]\n",
            "  }},\n",
            "  \"agac_bankalari_arasi_celiski_train\": {{\n",
            "    \"ham\": {},\n",
            "    \"sema_a\": {},\n",
            "    \"sema_b\": {}\n",
            "  }},\n",
            "  \"ozellik_bazinda_uyum_dev_ham\": {},\n",
            "  \"onerilen_gozetim_semasi\": {{\n",
            "    \"sema_a_aciklama\": \"11 cekimsel ozellik (Case, Number, Person, Number[psor], Person[psor], Tense, Mood, Polarity, Voice, VerbForm, Evident) + kaba UD UPOS + simetrik sifir-ek normallestirme (Person=3, Evident=Fh, Mood=Ind, VerbForm=Fin, Polarity=Pos dusurulur; GenPot->Pot, CndGen/CndGenPot->Cnd, GenNec->Nec; Part|Vnoun->NonFin); Case ve Number korunur.\",\n",
            "    \"sema_a_kapsam\": {},\n",
            "    \"sema_a_ayirt_edicilik\": {},\n",
            "    \"sema_a_ozellik_uyumu\": {},\n",
            "    \"sema_a_ilk_20_kalan_kalip\": {},\n",
            "    \"sema_a_esitlik_ornekleri\": [{}],\n",
            "    \"sema_b_aciklama\": \"Sema A + eksiz ad varsayilanlari (Case=Nom, Number=Sing) ve Mood=Gen dusurulur, Tense=Pqp->Past birlestirilir.\",\n",
            "    \"sema_b_kapsam\": {},\n",
            "    \"sema_b_ayirt_edicilik\": {},\n",
            "    \"sema_b_ilk_20_kalan_kalip\": {}\n",
            "  }}\n",
            "}}\n"
        ),
        t0.elapsed().as_secs_f64(),
        merdiven_grup_json(&ana_m, &ana_mikro_m),
        merdiven_grup_json(&derived_only_m, &derived_only_mikro),
        merdiven_grup_json(&kaba_upos_m, &kaba_upos_mikro),
        merdiven_grup_json(&derin_kok_m, &derin_kok_mikro),
        merdiven_grup_json(&lem_cand_m, &lem_cand_mikro),
        m_boun_nonmwt.to_json(),
        m_boun_mwt.to_json(),
        m_boun_sa_nonmwt.to_json(),
        ayirt_grup_json(&ana_ay, &ana_mikro_ay),
        ana_mikro_m.a_lemma - ana_mikro_m.c_exact,
        kalip_liste_json(&kaliplar, 35),
        upos_uyumsuz_json.join(","),
        esitlik_json.join(","),
        tc_ham.to_json(),
        tc_sa.to_json(),
        tc_sb.to_json(),
        ozellik_tablo_json(&ozellik_tb),
        merdiven_grup_json(&sema_a_m, &sema_a_mikro_m),
        ayirt_grup_json(&sema_a_ay, &sema_a_mikro_ay),
        ozellik_tablo_json(&sema_a_oz_tb),
        kalip_liste_json(&sema_a_kaliplar, 20),
        sema_a_esitlik_json.join(","),
        merdiven_grup_json(&sema_b_m, &sema_b_mikro_m),
        ayirt_grup_json(&sema_b_ay, &sema_b_mikro_ay),
        kalip_liste_json(&sema_b_kaliplar, 20),
    );

    if let Some(parent) = Path::new(&cikti_yol).parent() {
        fs::create_dir_all(parent).expect("çıktı dizini oluşturulamadı");
    }
    fs::write(&cikti_yol, json).expect("JSON yazılamadı");
    eprintln!(
        "\nTamamlandı: {:.2} sn · JSON yazıldı: {cikti_yol}",
        t0.elapsed().as_secs_f64()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "yasaklı veri kümesi")]
    fn yasak_imst_reddedilir() {
        yasak_denetle("veri/ud/IMST-dev.conllu");
    }

    #[test]
    #[should_panic(expected = "yasaklı veri kümesi")]
    fn yasak_test_reddedilir() {
        yasak_denetle("veri/ud/BOUN-test.conllu");
    }

    #[test]
    #[should_panic(expected = "yasaklı veri kümesi")]
    fn yasak_trmor_reddedilir() {
        yasak_denetle("veri/trmor/trmor2018.train");
    }

    #[test]
    fn izinli_yollar_gecer() {
        yasak_denetle("veri/ud/BOUN-dev.conllu");
        yasak_denetle("veri/ud/Kenet-train.conllu");
        yasak_denetle("veri/ud/Penn-dev.conllu");
    }

    #[test]
    fn sema_a_ve_b_simetrik_normallestirme() {
        // BOUN ve Kenet aynı fiili farklı varsayılanlarla etiketler; Şema A ikisini birleştirir.
        let boun_past =
            parse_feats("Aspect=Perf|Evident=Fh|Number=Sing|Person=3|Polarity=Pos|Tense=Past");
        let kenet_past = parse_feats(
            "Aspect=Perf|Evident=Fh|Mood=Ind|Number=Sing|Person=3|Polarity=Pos|Tense=Past|VerbForm=Fin",
        );
        assert_eq!(
            normalize_feats(&boun_past, GozetimSemasi::SemaA),
            normalize_feats(&kenet_past, GozetimSemasi::SemaA)
        );
        assert_eq!(
            feats_canonical_str(&normalize_feats(&boun_past, GozetimSemasi::SemaA)),
            "Number=Sing|Tense=Past"
        );
        assert_eq!(
            feats_canonical_str(&normalize_feats(&boun_past, GozetimSemasi::SemaB)),
            "Tense=Past"
        );

        // -dIk ortacı: BOUN VerbForm=Part vs Kenet VerbForm=Vnoun -> ikisi de VerbForm=NonFin.
        let boun_dik =
            parse_feats("Case=Acc|Number[psor]=Sing|Person[psor]=3|Tense=Past|VerbForm=Part");
        let kenet_dik = parse_feats(
            "Aspect=Perf|Case=Acc|Number=Sing|Number[psor]=Sing|Person=3|Person[psor]=3|Polarity=Pos|Tense=Past|VerbForm=Vnoun",
        );
        assert_eq!(
            normalize_feats(&boun_dik, GozetimSemasi::SemaB),
            normalize_feats(&kenet_dik, GozetimSemasi::SemaB)
        );
        assert_eq!(
            feats_diff(
                &normalize_feats(&boun_dik, GozetimSemasi::SemaA),
                &normalize_feats(&kenet_dik, GozetimSemasi::SemaA)
            ),
            1 // yalnız Number=Sing farkı
        );
    }

    #[test]
    fn strict_ud_lemma_turemis_ve_soru_esler() {
        let c = Analyzer::new();
        let ad_g = c.analyze("gerçekleşir");
        assert!(
            ad_g.iter()
                .any(|a| strict_ud_lemma_uyumlu("gerçekleşir", a, "gerçekleş")),
            "türemiş fiil gövdesi 'gerçekleş' Strict adaylarda eşleşmeli"
        );
        let ad_m = c.analyze("mı");
        assert!(
            ad_m.iter().any(|a| strict_ud_lemma_uyumlu("mı", a, "mi")),
            "soru edatı 'mı' -> 'mi' eşleşmeli"
        );
    }
}
