//! UD FEATS simetrik normalleştirme ve altın aday kümesi uyum yardımcıları.
//!
//! `dm-m1b-gate` (`m1b_kapsam`) ve M1b gözetimli eğitim/ölçüm (`egit`, `m1b_dev_olc`) tarafından
//! ortak kullanılır; kurallar ağaç bankasından bağımsız ve simetriktir (altın UD FEATS ile aday
//! `Analysis::to_ud_feats()` çıktılarına birebir aynı dönüşüm uygulanır).

use std::collections::{BTreeMap, BTreeSet};

use kokek_core::phonology::{kucult, sapkasiz};
use kokek_core::{Analysis, Pos, UdFeats, UposTag, pos_compatible};

pub type FeatsMap = BTreeMap<String, String>;

/// Çekirdek 11 UD özelliği + `Aspect` (raporlama için sabit sıra).
pub const RAPOR_OZELLIKLERI: [&str; 12] = [
    "Case",
    "Number",
    "Person",
    "Number[psor]",
    "Person[psor]",
    "Tense",
    "Aspect",
    "Mood",
    "Polarity",
    "Voice",
    "VerbForm",
    "Evident",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GozetimSemasi {
    /// Ham `Analysis::to_ud_feats()` — hiçbir özellik süzme veya eşleme kuralı yok.
    Ham,
    /// Şema A (muhafazakâr çekirdek): 11 çekimsel özellik + sıfır-biçimbirim varsayılan
    /// normalleştirmesi (`Person=3`, `Evident=Fh`, `Mood=Ind`, `VerbForm=Fin`, `Polarity=Pos`),
    /// bileşik kip indirgeme (`GenPot→Pot`, `CndGen/CndGenPot→Cnd`, `GenNec→Nec`), `Part|Vnoun→NonFin`;
    /// `Case` ve `Number` değerlerine dokunulmaz.
    SemaA,
    /// Şema B (işaretli-biçimbirim): Şema A + eksiz ad varsayılanları (`Case=Nom`, `Number=Sing`)
    /// ve `Mood=Gen` düşürülür, `Tense=Pqp→Past` birleştirilir.
    SemaB,
}

impl GozetimSemasi {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ham" | "raw" => Some(Self::Ham),
            "a" | "sema_a" | "semaa" | "schema_a" | "schema-a" => Some(Self::SemaA),
            "b" | "sema_b" | "semab" | "schema_b" | "schema-b" => Some(Self::SemaB),
            _ => None,
        }
    }

    pub const fn ad(self) -> &'static str {
        match self {
            Self::Ham => "ham",
            Self::SemaA => "sema_a",
            Self::SemaB => "sema_b",
        }
    }
}

/// M1b protokolü veri sınırı denetimi: yalnız `BOUN/Kenet/Penn` `train`/`dev` izinli.
pub fn yasak_denetle(yol: &str) {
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

pub fn norm(k: &str) -> String {
    sapkasiz(&kucult(k))
        .chars()
        .filter(|c| !matches!(c, '\'' | '’' | '-'))
        .collect()
}

pub fn harf_mi(w: &str) -> bool {
    let mut parcalar = w.split(['\'', '’']);
    let uygun = |p: &str| !p.is_empty() && p.chars().all(char::is_alphabetic);
    parcalar.next().is_some_and(uygun)
        && parcalar.next().is_none_or(uygun)
        && parcalar.next().is_none()
}

pub fn dogru_kok_str(aday_kok: &str, altin: &str) -> bool {
    let k = norm(aday_kok);
    k == altin || (k.ends_with("mak") || k.ends_with("mek")) && k[..k.len() - 3] == *altin
}

pub fn parse_feats(raw: &str) -> FeatsMap {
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

pub fn ud_feats_to_map(f: &UdFeats) -> FeatsMap {
    let mut m = BTreeMap::new();
    for (k, v) in f.as_pairs() {
        m.insert(k.to_string(), v.to_string());
    }
    m
}

pub fn feats_canonical_str(m: &FeatsMap) -> String {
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
pub fn normalize_feats(raw: &FeatsMap, sema: GozetimSemasi) -> FeatsMap {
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

/// `ud/mod.rs::sayi_temel_koku` ile birebir aynı sayısal temel kök eşlemesi.
pub fn sayi_temel_koku_kok(kok: &str) -> Option<&'static str> {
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
pub fn strict_ud_lemma_uyumlu(surface: &str, a: &Analysis, gold_lemma: &str) -> bool {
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
pub fn upos_uyumlu_mevcut(a: &Analysis, gold_upos: Option<UposTag>) -> bool {
    let Some(u) = gold_upos else {
        return false;
    };
    pos_compatible(a.derived_pos(), u) || pos_compatible(a.pos, u)
}

/// Yalnız türemiş son tür (`derived_pos`) ile `pos_compatible`.
pub fn upos_uyumlu_siki_derived(a: &Analysis, gold_upos: Option<UposTag>) -> bool {
    let Some(u) = gold_upos else {
        return false;
    };
    pos_compatible(a.derived_pos(), u)
}

/// Kaba UD v2 sınıf eşlemesi: `derived_pos` veya kök `pos` + UD'ye özgü deterministik köprüler
/// (`Vnoun/Part/Conv -> VERB|AUX`, `Abbreviation -> NOUN|PROPN`, `Question -> PART|AUX`).
pub fn upos_uyumlu_kaba(a: &Analysis, feats: &UdFeats, gold_upos: Option<UposTag>) -> bool {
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

pub fn feats_diff(gold: &FeatsMap, cand: &FeatsMap) -> usize {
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

pub fn feats_delta_sig(gold: &FeatsMap, cand: &FeatsMap) -> String {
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

/// Bir adayın `(UPOS_kaba, normalleştirilmiş FEATS)` uyum derecesini döndürür:
/// `(upos_uyumlu, feats_fark_sayisi)`.
/// Küçük `( !upos_ok, diff )` daha iyi uyumdur; `(true, 0)` tam eşleşmedir.
pub fn aday_upos_feats_uyumu(
    a: &Analysis,
    gold_upos: Option<UposTag>,
    gold_feats_norm: &FeatsMap,
    sema: GozetimSemasi,
) -> (bool, usize) {
    let uf = a.to_ud_feats();
    let u_ok = upos_uyumlu_kaba(a, &uf, gold_upos);
    let cand_fm = normalize_feats(&ud_feats_to_map(&uf), sema);
    let diff = feats_diff(gold_feats_norm, &cand_fm);
    (u_ok, diff)
}

/// Lemma-eşleşen adaylar (`lemma_maske[k] == true`) arasında UPOS + normalleştirilmiş FEATS
/// uyumu en yüksek olan(lar)ı seçer:
/// - `is_mwt == true` ise FEATS gözetimi yapılmaz, `lemma_maske` aynen döner.
/// - Lemma-eşleşen aday yoksa tüm `false` döner (bugünkü davranış).
/// - UPOS uyumlu ve `diff == 0` tam eşleşme varsa yalnız onlar; yoksa UPOS öncelikli en küçük
///   `feats_diff` (en yüksek kısmi uyum) taşıyan adaylar seçilir.
pub fn daralt_altin_kume(
    adaylar: &[Analysis],
    lemma_maske: &[bool],
    gold_upos: Option<UposTag>,
    gold_feats_raw: &FeatsMap,
    is_mwt: bool,
    sema: GozetimSemasi,
) -> Vec<bool> {
    if is_mwt || !lemma_maske.iter().any(|&x| x) {
        return lemma_maske.to_vec();
    }
    let gold_norm = normalize_feats(gold_feats_raw, sema);
    let mut en_iyi: Option<(bool, usize)> = None;
    let mut skorlar: Vec<Option<(bool, usize)>> = Vec::with_capacity(adaylar.len());
    for (a, &lm_ok) in adaylar.iter().zip(lemma_maske) {
        if !lm_ok {
            skorlar.push(None);
            continue;
        }
        let (u_ok, diff) = aday_upos_feats_uyumu(a, gold_upos, &gold_norm, sema);
        let anahtar = (!u_ok, diff);
        if en_iyi.is_none_or(|b| anahtar < b) {
            en_iyi = Some(anahtar);
        }
        skorlar.push(Some(anahtar));
    }
    let Some(hedef) = en_iyi else {
        return lemma_maske.to_vec();
    };
    skorlar.into_iter().map(|s| s == Some(hedef)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kokek_core::Analyzer;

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
            1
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

    #[test]
    fn daralt_altin_kume_evini_ve_mwt_korur() {
        let c = Analyzer::new();
        let ad = c.lemma_candidates("evini");
        let lm: Vec<bool> = ad.iter().map(|a| dogru_kok_str(&a.root, "ev")).collect();
        assert!(
            lm.iter().filter(|&&x| x).count() >= 2,
            "evini birden fazla lemma-eşleşen adaya sahip olmalı"
        );
        let gold_p3 = parse_feats("Case=Acc|Number=Sing|Number[psor]=Sing|Person=3|Person[psor]=3");
        let dar = daralt_altin_kume(
            &ad,
            &lm,
            Some(UposTag::Noun),
            &gold_p3,
            false,
            GozetimSemasi::SemaA,
        );
        let secilen: Vec<&Analysis> = ad
            .iter()
            .zip(&dar)
            .filter_map(|(a, &ok)| ok.then_some(a))
            .collect();
        assert_eq!(secilen.len(), 1);
        assert_eq!(secilen[0].to_ud_feats().person_psor, Some("3"));

        // MWT ise daraltma yapılmaz, tüm lemma-eşleşenler korunur.
        let mwt_dar = daralt_altin_kume(
            &ad,
            &lm,
            Some(UposTag::Noun),
            &gold_p3,
            true,
            GozetimSemasi::SemaA,
        );
        assert_eq!(mwt_dar, lm);
    }
}
