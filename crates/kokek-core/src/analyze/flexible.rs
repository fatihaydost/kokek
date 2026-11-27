//! ASCII/diacritic-tolerant two-pass flexible sentence disambiguation with word-level
//! confidence-gated asymmetric restoration ([`FlexiblePolicy`]).

use std::borrow::Cow;

use crate::automaton::Analysis;
use crate::disambig::{Cumle, yuzey_w_w3};
use crate::normalize::{adaylardan_yuzey, analiz_yuzeyi};
#[cfg(any(test, feature = "train-hooks"))]
use crate::phonology::cumle_turkce_harfli;
use crate::phonology::{ascii_katlanabilir_mi, kesme_mi, sapkali_mi, turkce_harf_mi};
use crate::tokenize::sentence_spans;
use crate::types::{Pos, SpanKind};

use super::Analyzer;

/// Legacy zero-diacritic clean-surface prior (`DELTA_ASCII = 0.75`) retained for baseline
/// comparison under `train-hooks` and unit tests.
#[cfg(any(test, feature = "train-hooks"))]
pub(crate) const LEGACY_DELTA_ASCII: f32 = 0.75;

/// Word-level confidence-gated policy for [`crate::AnalysisMode::Flexible`] disambiguation and
/// [`Analyzer::restore_diacritics`].
///
/// Replaces the legacy sentence-level binary switch (`cumle_turkce_harfli`) with continuous
/// sentence diacritic density `rho` (`tr_tokens / max(1, potential_tokens)`), Pass-0 strict-failure
/// ASCII evidence detection, structural guards (verified capitalized proper nouns and uncorroborated
/// open-to-closed POS shifts), a `V3Pruned` unigram margin gate `s*_ascii - s*_exact > tau(rho)`,
/// and a calibrated Viterbi clean-surface prior `delta`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlexiblePolicy {
    /// Upper sentence diacritic density threshold `rho_clean` (`0.0..=1.0`): when no Pass-0
    /// strict-failure ASCII repair was observed, sentences with `rho >= rho_clean` stay under
    /// strict asymmetric protection with zero extra `analyze_ascii` calls.
    pub rho_clean: f32,
    /// Clean-surface prior `delta` added to exact parses in two-pass Viterbi decoding (both for
    /// zero-diacritic `rho == 0.0` sentences and for admitted mixed-noise candidates).
    pub delta: f32,
    /// Base unigram margin threshold `tau_0` in `tau(rho) = tau_0 + tau_slope * rho` when no
    /// Pass-0 strict-failure ASCII repair was observed in the sentence.
    pub tau_0: f32,
    /// Density slope `tau_slope` in `tau(rho) = tau_0 + tau_slope * rho`.
    pub tau_slope: f32,
    /// Unigram margin threshold `tau_evidence` when Pass-0 unambiguously repaired at least one
    /// lowercase non-apostrophe purely-ASCII token (strict failure -> verified Tier-2 non-ASCII
    /// common word).
    pub tau_evidence: f32,
    /// Whether Pass-0 strict-failure ASCII repair evidence overrides `rho >= rho_clean`.
    pub evidence_overrides_clean: bool,
}

impl FlexiblePolicy {
    /// Dev-calibrated default policy (`TrMor2018 <DOC>` dev, `b % 10 == 8`).
    pub const DEFAULT: Self = Self {
        rho_clean: 0.65,
        delta: 2.0,
        tau_0: 12.0,
        tau_slope: 40.0,
        tau_evidence: 0.0,
        evidence_overrides_clean: true,
    };

    /// Computes sentence-level Turkish diacritic density `(tr_tokens, potential_tokens, rho)`.
    ///
    /// - `tr_tokens`: tokens containing at least one explicit Turkish diacritic letter
    ///   (`ç, ğ, ı, İ, ö, ş, ü, â, î, û`, any case).
    /// - `potential_tokens`: tokens with an explicit Turkish diacritic OR an ASCII-foldable
    ///   letter (`c, g, i, o, s, u`, any case).
    /// - `rho`: `0.0` when `tr_tokens == 0`, otherwise `tr_tokens / potential_tokens` in `(0.0, 1.0]`.
    #[inline]
    pub fn sentence_diacritic_density(words: &[&str]) -> (usize, usize, f32) {
        let mut tr = 0usize;
        let mut pot = 0usize;
        for &w in words {
            if w.chars().any(turkce_harf_mi) {
                tr += 1;
                pot += 1;
            } else if ascii_katlanabilir_mi(w) {
                pot += 1;
            }
        }
        let rho = if tr == 0 {
            0.0
        } else {
            tr as f32 / pot.max(1) as f32
        };
        (tr, pot, rho)
    }
}

impl Default for FlexiblePolicy {
    #[inline]
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Ablation toggles for [`FlexiblePolicy`] structural guards, Pass-0 ASCII evidence flag, and
/// second-pass Viterbi redecoding (`train-hooks` evaluation only; default runtime always keeps
/// all switches enabled).
#[cfg(any(test, feature = "train-hooks"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlexibleGuards {
    /// Verified capitalized proper-noun guard (`exact_ozel_koru`).
    pub proper_guard: bool,
    /// Open-to-closed POS shift guard when `!kanit_var && !exact_kapali_var`.
    pub pos_guard: bool,
    /// Pass-0 strict-failure ASCII evidence flag (`kanit_var`): when `false`, Pass-0 repairs do
    /// not override `rho_clean`, do not switch `tau` to `tau_evidence`, and do not relax
    /// `pos_guard`.
    pub evidence_flag: bool,
    /// Second-pass contextual Viterbi redecode after Pass-1 surface restoration.
    pub redecode: bool,
}

#[cfg(any(test, feature = "train-hooks"))]
impl FlexibleGuards {
    /// Production default with every structural guard, evidence flag, and redecoding enabled.
    pub const ALL_ON: Self = Self {
        proper_guard: true,
        pos_guard: true,
        evidence_flag: true,
        redecode: true,
    };
}

#[cfg(any(test, feature = "train-hooks"))]
impl Default for FlexibleGuards {
    #[inline]
    fn default() -> Self {
        Self::ALL_ON
    }
}

/// İç ablasyon anahtarları (`train-hooks` kapalıyken yalnız `ALL_ON` sabitiyle çağrılır).
#[derive(Clone, Copy)]
struct EsnekAnahtar {
    proper_guard: bool,
    pos_guard: bool,
    evidence_flag: bool,
    redecode: bool,
}

impl EsnekAnahtar {
    const ALL_ON: Self = Self {
        proper_guard: true,
        pos_guard: true,
        evidence_flag: true,
        redecode: true,
    };

    #[cfg(any(test, feature = "train-hooks"))]
    #[inline]
    const fn from_guards(g: FlexibleGuards) -> Self {
        Self {
            proper_guard: g.proper_guard,
            pos_guard: g.pos_guard,
            evidence_flag: g.evidence_flag,
            redecode: g.redecode,
        }
    }
}

impl Analyzer {
    /// Bir analizin sözlük güvenirlik katmanını verir:
    /// `0` = uydurma OOV, `1` = `proper-from-corpus.dict`, `2` = doğrulanmış sözlük veya `add_dictionary`.
    #[inline]
    pub(crate) fn sozluk_katmani(&self, a: &Analysis) -> u8 {
        self.lexicon_view().root_tier(&a.root, a.pos)
    }

    /// `normal` yalnızca OOV/derlem-özel-isim (`katman < 2`) veya büyük-harfli kesmeli cins isim
    /// (`Corum'dan`) ürettiyse `analyze_ascii` içindeki daha güvenilir adayları döndürür.
    fn esnek_oncelikli_adaylar(
        &self,
        kelime: &str,
        normal: &[Analysis],
        kucuk_bas: bool,
        kesmeli: bool,
        belirsiz_ascii: bool,
    ) -> Option<Vec<Analysis>> {
        let normal_katman = normal
            .iter()
            .map(|a| self.sozluk_katmani(a))
            .max()
            .unwrap_or(0);
        if normal_katman < 2 {
            let normal_turkce = normal.iter().any(|a| !a.root.is_ascii());
            let ust_adaylar: Vec<Analysis> = self
                .analyze_ascii(kelime)
                .into_iter()
                .filter(|a| {
                    if !kesmeli && kucuk_bas && matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                    {
                        return false;
                    }
                    let katman = self.sozluk_katmani(a);
                    katman > normal_katman
                        || (katman == 1
                            && normal_katman == 1
                            && !normal_turkce
                            && !a.root.is_ascii())
                })
                .collect();
            if !ust_adaylar.is_empty() {
                // Hem `katman == 2` hem `katman == 1` varsa doğrulanmış (`2`) katmanı koru.
                let azami = ust_adaylar
                    .iter()
                    .map(|a| self.sozluk_katmani(a))
                    .max()
                    .unwrap_or(0);
                let secilen_ust: Vec<Analysis> = ust_adaylar
                    .into_iter()
                    .filter(|a| self.sozluk_katmani(a) == azami)
                    .collect();
                return Some(secilen_ust);
            }
        }

        // `Corum'dan`, `Mus'tan`: büyük harfli + kesmeli ASCII girdide `normal` yalnızca cins isim
        // (`corum`, `mus`) bulabildiyse, doğrulanmış sözlükteki Türkçe harfli özel ismi (`Çorum`, `Muş`) seç.
        if belirsiz_ascii && !kucuk_bas && kesmeli && normal.iter().all(|a| a.pos == Pos::Noun) {
            let ozel_ascii: Vec<Analysis> = self
                .analyze_ascii(kelime)
                .into_iter()
                .filter(|a| {
                    matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                        && !a.root.is_ascii()
                        && self.sozluk_katmani(a) == 2
                })
                .collect();
            if !ozel_ascii.is_empty() {
                return Some(ozel_ascii);
            }
        }
        None
    }

    /// Esnek adayları, bağlam için onarılmış Türkçe yüzeyi, ASCII onarımı yapılıp yapılmadığını ve
    /// bunun sıkı çözümleme başarısızlığından (`normal` boş veya `katman < 2`) kaynaklanıp
    /// kaynaklanmadığını döner.
    pub(crate) fn esnek_adaylar_detay_ic<'a>(
        &self,
        kelime: &'a str,
    ) -> (Vec<Analysis>, Cow<'a, str>, bool, bool) {
        let lex = self.lexicon_view();
        let normal = self.analyze_strict(kelime);
        if normal.is_empty() {
            let ascii = self.analyze_ascii(kelime);
            if ascii.is_empty() {
                return (ascii, Cow::Borrowed(kelime), false, false);
            }
            let yuzey = adaylardan_yuzey(lex, kelime, &ascii);
            return (ascii, yuzey, true, true);
        }
        let kucuk_bas = kelime.chars().next().is_some_and(char::is_lowercase);
        let kesmeli = kelime.chars().any(kesme_mi);
        let belirsiz_ascii = kelime.is_ascii() && ascii_katlanabilir_mi(kelime);

        if let Some(secilen) =
            self.esnek_oncelikli_adaylar(kelime, &normal, kucuk_bas, kesmeli, belirsiz_ascii)
        {
            let yuzey = adaylardan_yuzey(lex, kelime, &secilen);
            let siki_basarisiz = normal
                .iter()
                .map(|a| self.sozluk_katmani(a))
                .max()
                .unwrap_or(0)
                < 2;
            return (secilen, yuzey, true, siki_basarisiz);
        }

        let yalniz_zayif = belirsiz_ascii
            && normal.iter().all(|a| {
                a.dictionary_form.chars().any(sapkali_mi)
                    || (!kesmeli
                        && kucuk_bas
                        && matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation))
            });
        if yalniz_zayif {
            let guclu: Vec<Analysis> = self
                .analyze_ascii(kelime)
                .into_iter()
                .filter(|a| {
                    let turkce_harfli = !a.root.is_ascii()
                        || !a.dictionary_form.is_ascii()
                        || a.morphemes.iter().any(|e| !e.surface.is_ascii());
                    turkce_harfli
                        && !a.dictionary_form.chars().any(sapkali_mi)
                        && !(!kesmeli
                            && kucuk_bas
                            && matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation))
                })
                .collect();
            if !guclu.is_empty() {
                let yuzey = adaylardan_yuzey(lex, kelime, &guclu);
                return (guclu, yuzey, true, false);
            }
        }

        // `ahlakin`, `insanin`, `vatanin`: şapkasız kayıtlı nispet `-i` sıfatı kalın ünlülü isim kökünü gölgelemesin.
        if belirsiz_ascii
            && normal.iter().all(|a| {
                a.pos == Pos::Adjective && a.root.ends_with('i') && !a.morphemes.is_empty()
            })
        {
            let ek_isimler: Vec<Analysis> = self
                .analyze_ascii(kelime)
                .into_iter()
                .filter(|b| {
                    b.pos == Pos::Noun
                        && (!b.root.is_ascii() || b.morphemes.iter().any(|e| !e.surface.is_ascii()))
                        && normal
                            .iter()
                            .any(|a| a.root.strip_suffix('i') == Some(b.root.as_str()))
                })
                .collect();
            if !ek_isimler.is_empty() {
                let mut birlesik = ek_isimler;
                for a in normal {
                    if !birlesik.contains(&a) {
                        birlesik.push(a);
                    }
                }
                let yuzey = adaylardan_yuzey(lex, kelime, &birlesik);
                return (birlesik, yuzey, true, false);
            }
        }

        (normal, Cow::Borrowed(kelime), false, false)
    }

    /// Esnek adayları, bağlam için onarılmış Türkçe yüzeyi ve ASCII onarımı yapılıp yapılmadığını döner.
    #[cfg(test)]
    pub(crate) fn esnek_adaylar_detay<'a>(
        &self,
        kelime: &'a str,
    ) -> (Vec<Analysis>, Cow<'a, str>, bool) {
        let (a, y, onar, _) = self.esnek_adaylar_detay_ic(kelime);
        (a, y, onar)
    }

    /// Sıfır Türkçe harfli cümlelerde kelime başına `normal ∪ esnek` aday birleşimini,
    /// başlangıç yüzeyini, aday-bazlı `(w, w3)` dizisini ve temiz-yüzey önyargısını hazırlar.
    #[allow(clippy::type_complexity)]
    pub(crate) fn esnek_tam_ascii_adaylar<'a>(
        &self,
        kelime: &'a str,
        delta_ascii: f32,
    ) -> (Vec<Analysis>, Cow<'a, str>, bool, Vec<(u64, u64)>, Vec<f32>) {
        let lex = self.lexicon_view();
        let normal = self.analyze_strict(kelime);
        if !ascii_katlanabilir_mi(kelime) {
            let ww3 = vec![yuzey_w_w3(kelime); normal.len()];
            let ek = vec![0.0f32; normal.len()];
            return (normal, Cow::Borrowed(kelime), false, ww3, ek);
        }

        let (adaylar, yuzey, onarildi) = if normal.is_empty() {
            let ascii = self.analyze_ascii(kelime);
            if ascii.is_empty() {
                return (ascii, Cow::Borrowed(kelime), false, Vec::new(), Vec::new());
            }
            let y = adaylardan_yuzey(lex, kelime, &ascii);
            (ascii, y, true)
        } else {
            let bas_buyuk = kelime.chars().next().is_some_and(char::is_uppercase);
            let kucuk_bas = kelime.chars().next().is_some_and(char::is_lowercase);
            let kesmeli = kelime.chars().any(kesme_mi);
            if let Some(secilen) =
                self.esnek_oncelikli_adaylar(kelime, &normal, kucuk_bas, kesmeli, true)
            {
                let y = adaylardan_yuzey(lex, kelime, &secilen);
                (secilen, y, true)
            } else {
                let esnek = self.analyze_ascii(kelime);
                let ortak_tier2_var = normal.iter().chain(&esnek).any(|a| {
                    self.sozluk_katmani(a) == 2
                        && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                });
                let mut birlesik = normal.clone();
                for a in esnek {
                    if !kesmeli
                        && !bas_buyuk
                        && ortak_tier2_var
                        && matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                        && !normal.contains(&a)
                    {
                        continue;
                    }
                    if !birlesik.contains(&a) {
                        birlesik.push(a);
                    }
                }
                (birlesik, Cow::Borrowed(kelime), true)
            }
        };

        let mut ww3 = Vec::with_capacity(adaylar.len());
        let mut ek_puan = Vec::with_capacity(adaylar.len());
        for a in &adaylar {
            let y_ij = analiz_yuzeyi(lex, kelime, a);
            ww3.push(yuzey_w_w3(&y_ij));
            let temiz = normal.contains(a) || y_ij == kelime;
            ek_puan.push(if temiz { delta_ascii } else { 0.0 });
        }
        (adaylar, yuzey, onarildi, ww3, ek_puan)
    }

    /// Tek ortak esnek cümle çözümleme kapısı (varsayılan [`FlexiblePolicy::DEFAULT`]).
    #[allow(clippy::type_complexity)]
    pub(crate) fn esnek_cumle_coz<'a>(
        &self,
        kelimeler: &[&'a str],
    ) -> (
        Vec<Vec<Analysis>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        self.esnek_cumle_coz_politika(kelimeler, FlexiblePolicy::DEFAULT)
    }

    /// Belirtilen [`FlexiblePolicy`] ile kelime düzeyi güven kapılı iki geçişli esnek cümle çözümlemesi.
    #[allow(clippy::type_complexity)]
    pub(crate) fn esnek_cumle_coz_politika<'a>(
        &self,
        kelimeler: &[&'a str],
        policy: FlexiblePolicy,
    ) -> (
        Vec<Vec<Analysis>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        self.esnek_cumle_coz_ic(kelimeler, policy, EsnekAnahtar::ALL_ON)
    }

    /// İç esnek cümle çözümleme motoru: `train-hooks` kapalıyken yalnız `EsnekAnahtar::ALL_ON`
    /// sabitiyle çağrıldığından tüm koruyucu kontrolleri derleme zamanında sabitlenir.
    #[cfg_attr(not(any(test, feature = "train-hooks")), inline(always))]
    #[allow(clippy::type_complexity)]
    fn esnek_cumle_coz_ic<'a>(
        &self,
        kelimeler: &[&'a str],
        policy: FlexiblePolicy,
        anahtar: EsnekAnahtar,
    ) -> (
        Vec<Vec<Analysis>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        let lex = self.lexicon_view();
        let n = kelimeler.len();
        let (tr_say, _pot_say, rho) = FlexiblePolicy::sentence_diacritic_density(kelimeler);

        // Durum 0 (sıfır Türkçe harfli cümle, rho == 0.0): tam-ASCII birleşimi + delta temiz önyargısı.
        if tr_say == 0 {
            let mut adaylar = Vec::with_capacity(n);
            let mut yuzeyler = Vec::with_capacity(n);
            let mut onarildi = Vec::with_capacity(n);
            let mut aday_w_w3 = Vec::with_capacity(n);
            let mut aday_ek_puan = Vec::with_capacity(n);
            for &w in kelimeler {
                let (a, y, onar, ww3, ek) = self.esnek_tam_ascii_adaylar(w, policy.delta);
                adaylar.push(a);
                yuzeyler.push(y);
                onarildi.push(onar);
                aday_w_w3.push(ww3);
                aday_ek_puan.push(ek);
            }
            return self.iki_gecisli_viterbi(
                kelimeler,
                adaylar,
                yuzeyler,
                onarildi,
                aday_w_w3,
                Some(aday_ek_puan),
                None,
                anahtar.redecode,
            );
        }

        // Geçiş 0: her kelime için asimetrik koruma (OOV / katman < 2 / zayıf / nispet kuralları).
        let mut adaylar = Vec::with_capacity(n);
        let mut yuzeyler = Vec::with_capacity(n);
        let mut onarildi = Vec::with_capacity(n);
        let mut aday_w_w3 = Vec::with_capacity(n);
        let mut exact_say = Vec::with_capacity(n);
        let mut onarilan_saf_ascii = 0usize;

        for &w in kelimeler {
            let (a, y, onar, siki_basarisiz) = self.esnek_adaylar_detay_ic(w);
            let ww3 = if onar {
                // Güçlü Pass-0 ASCII gürültü kanıtı: küçük harfli, kesmesiz, saf ASCII bir kelime
                // sıkı çözümlemede başarısız olup (boş veya katman < 2) doğrulanmış (katman 2)
                // Türkçe harfli cins kelimeye onarıldı (şapkalı `yalniz_zayif` / nispet hariç).
                let kucuk_bas = w.chars().next().is_some_and(char::is_lowercase);
                if siki_basarisiz
                    && kucuk_bas
                    && !w.chars().any(kesme_mi)
                    && w.is_ascii()
                    && ascii_katlanabilir_mi(w)
                    && y.as_ref() != w
                    && a.iter().any(|x| {
                        self.sozluk_katmani(x) == 2
                            && !matches!(x.pos, Pos::ProperNoun | Pos::Abbreviation)
                            && (!x.root.is_ascii()
                                || x.morphemes.iter().any(|e| !e.surface.is_ascii()))
                    })
                {
                    onarilan_saf_ascii += 1;
                }
                a.iter()
                    .map(|x| yuzey_w_w3(&analiz_yuzeyi(lex, w, x)))
                    .collect()
            } else {
                vec![yuzey_w_w3(y.as_ref()); a.len()]
            };
            exact_say.push(if onar { 0 } else { a.len() });
            adaylar.push(a);
            yuzeyler.push(y);
            onarildi.push(onar);
            aday_w_w3.push(ww3);
        }

        let kanit_var = anahtar.evidence_flag && onarilan_saf_ascii > 0;
        let karisik_rejim =
            rho < policy.rho_clean || (policy.evidence_overrides_clean && kanit_var);

        // Yüksek yoğunluklu temiz cümle (rho >= rho_clean, Pass-0 ASCII kanıtı yok): ek `analyze_ascii` yok.
        if !karisik_rejim {
            return self.iki_gecisli_viterbi(
                kelimeler,
                adaylar,
                yuzeyler,
                onarildi,
                aday_w_w3,
                None,
                None,
                anahtar.redecode,
            );
        }

        // Karma gürültü rejimi (0 < rho < rho_clean veya Pass-0 küçük-harfli ASCII kanıtı):
        // Geçiş 1 bağlamını tek kez kur; hem tekli marj kapısı hem Geçiş 1 Viterbi paylaşır.
        let tau = if kanit_var {
            policy.tau_evidence
        } else {
            policy.tau_0 + policy.tau_slope * rho
        };
        let model = self.analysis_model.as_model();
        let mut aday_ek_puan: Option<Vec<Vec<f32>>> = None;

        let secilen_ilk = {
            let ilk_dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
            let c1 = Cumle::new(&ilk_dilimler);

            for (i, &w) in kelimeler.iter().enumerate() {
                if onarildi[i]
                    || adaylar[i].is_empty()
                    || !w.is_ascii()
                    || !ascii_katlanabilir_mi(w)
                {
                    continue;
                }
                let kucuk_bas = w.chars().next().is_some_and(char::is_lowercase);
                let kesmeli = w.chars().any(kesme_mi);
                let buyuk_i = w.as_bytes().contains(&b'I');
                // Büyük harfli doğrulanmış özel ad koruması (`Ali`, `Yasin`, `Sami` gibi temiz özel
                // adları cins isim ASCII adaylarına (`Alı`, `Yaşın`, `Samı`) ezdirme).
                let exact_ozel_koru = anahtar.proper_guard
                    && !kucuk_bas
                    && !kesmeli
                    && adaylar[i].iter().any(|a| {
                        matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                            && self.sozluk_katmani(a) == 2
                    })
                    && (i > 0
                        || adaylar[i]
                            .iter()
                            .all(|a| matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)));
                // Kanıt yokken açık-sınıf temiz kelimeleri kapalı-sınıf (`Determiner`/`Pronoun`/
                // `Question`, ör. `su -> şu`) ağırlık enflasyonuyla ezme.
                let exact_kapali_var = adaylar[i].iter().any(|a| {
                    matches!(
                        a.pos,
                        Pos::Determiner | Pos::Pronoun(_) | Pos::Question | Pos::Conjunction
                    )
                });

                let esnek = self.analyze_ascii_shared(w);
                let mut yeni_adaylar: Vec<Analysis> = Vec::new();
                let mut yeni_ww3: Vec<(u64, u64)> = Vec::new();
                for a in esnek.iter() {
                    if !buyuk_i
                        && a.root.is_ascii()
                        && a.morphemes.iter().all(|e| e.surface.is_ascii())
                    {
                        continue;
                    }
                    if !kesmeli && kucuk_bas && matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                    {
                        continue;
                    }
                    if exact_ozel_koru && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation) {
                        continue;
                    }
                    if anahtar.pos_guard
                        && !kanit_var
                        && !exact_kapali_var
                        && matches!(a.pos, Pos::Determiner | Pos::Pronoun(_) | Pos::Question)
                    {
                        continue;
                    }
                    if self.sozluk_katmani(a) < 2 {
                        continue;
                    }
                    if adaylar[i].contains(a) {
                        continue;
                    }
                    let y_ij = analiz_yuzeyi(lex, w, a);
                    if y_ij == w {
                        continue;
                    }
                    yeni_ww3.push(yuzey_w_w3(&y_ij));
                    yeni_adaylar.push(a.clone());
                }

                if yeni_adaylar.is_empty() {
                    continue;
                }

                let s_exact = model.max_tekli_skor(&c1, i, &adaylar[i], Some(&aday_w_w3[i]));
                let s_ascii = model.max_tekli_skor(&c1, i, &yeni_adaylar, Some(&yeni_ww3));
                if s_ascii - s_exact <= tau {
                    continue;
                }

                let ek_tablo = aday_ek_puan
                    .get_or_insert_with(|| adaylar.iter().map(|v| vec![0.0f32; v.len()]).collect());
                ek_tablo[i].fill(policy.delta);
                let yeni_len = yeni_adaylar.len();
                adaylar[i].extend(yeni_adaylar);
                aday_w_w3[i].extend(yeni_ww3);
                ek_tablo[i].extend(std::iter::repeat_n(0.0, yeni_len));
                onarildi[i] = true;
            }

            model.sec_aday_yuzeyli(&c1, &adaylar, &aday_w_w3, aday_ek_puan.as_deref())
        };

        self.iki_gecisli_viterbi_devam(
            kelimeler,
            adaylar,
            yuzeyler,
            onarildi,
            aday_w_w3,
            aday_ek_puan,
            Some(&exact_say),
            secilen_ilk,
            anahtar.redecode,
        )
    }

    #[allow(clippy::type_complexity, clippy::too_many_arguments)]
    fn iki_gecisli_viterbi<'a>(
        &self,
        kelimeler: &[&'a str],
        adaylar: Vec<Vec<Analysis>>,
        yuzeyler: Vec<Cow<'a, str>>,
        onarildi: Vec<bool>,
        aday_w_w3: Vec<Vec<(u64, u64)>>,
        aday_ek_puan: Option<Vec<Vec<f32>>>,
        exact_say: Option<&[usize]>,
        redecode: bool,
    ) -> (
        Vec<Vec<Analysis>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        let secilen = {
            let ilk_dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
            let c1 = Cumle::new(&ilk_dilimler);
            self.analysis_model.as_model().sec_aday_yuzeyli(
                &c1,
                &adaylar,
                &aday_w_w3,
                aday_ek_puan.as_deref(),
            )
        };
        self.iki_gecisli_viterbi_devam(
            kelimeler,
            adaylar,
            yuzeyler,
            onarildi,
            aday_w_w3,
            aday_ek_puan,
            exact_say,
            secilen,
            redecode,
        )
    }

    #[allow(clippy::type_complexity, clippy::too_many_arguments)]
    fn iki_gecisli_viterbi_devam<'a>(
        &self,
        kelimeler: &[&'a str],
        adaylar: Vec<Vec<Analysis>>,
        mut yuzeyler: Vec<Cow<'a, str>>,
        onarildi: Vec<bool>,
        aday_w_w3: Vec<Vec<(u64, u64)>>,
        aday_ek_puan: Option<Vec<Vec<f32>>>,
        exact_say: Option<&[usize]>,
        mut secilen: Vec<Option<usize>>,
        redecode: bool,
    ) -> (
        Vec<Vec<Analysis>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        let lex = self.lexicon_view();
        let ek_dilim = aday_ek_puan.as_deref();

        let mut degisti = false;
        for i in 0..kelimeler.len() {
            if !onarildi[i] {
                continue;
            }
            if let Some(secilen_dizin) = secilen[i] {
                let korunan_exact = exact_say.is_some_and(|ex| secilen_dizin < ex[i]);
                if korunan_exact {
                    if yuzeyler[i].as_ref() != kelimeler[i] {
                        yuzeyler[i] = Cow::Borrowed(kelimeler[i]);
                        degisti = true;
                    }
                } else {
                    let secilen_yuzey =
                        analiz_yuzeyi(lex, kelimeler[i], &adaylar[i][secilen_dizin]);
                    if yuzeyler[i].as_ref() != secilen_yuzey {
                        yuzeyler[i] = Cow::Owned(secilen_yuzey);
                        degisti = true;
                    }
                }
            }
        }

        if redecode && kelimeler.len() > 1 && degisti {
            let yeni_dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
            let c2 = Cumle::new(&yeni_dilimler);
            secilen = self
                .analysis_model
                .as_model()
                .sec_aday_yuzeyli(&c2, &adaylar, &aday_w_w3, ek_dilim);
            for i in 0..kelimeler.len() {
                if !onarildi[i] {
                    continue;
                }
                if let Some(secilen_dizin) = secilen[i] {
                    let korunan_exact = exact_say.is_some_and(|ex| secilen_dizin < ex[i]);
                    if korunan_exact {
                        if yuzeyler[i].as_ref() != kelimeler[i] {
                            yuzeyler[i] = Cow::Borrowed(kelimeler[i]);
                        }
                    } else {
                        let secilen_yuzey =
                            analiz_yuzeyi(lex, kelimeler[i], &adaylar[i][secilen_dizin]);
                        if yuzeyler[i].as_ref() != secilen_yuzey {
                            yuzeyler[i] = Cow::Owned(secilen_yuzey);
                        }
                    }
                }
            }
        }

        (adaylar, yuzeyler, onarildi, secilen)
    }

    /// Eski ikili cümle kapısı (`cumle_turkce_harfli`) — yalnız kıyaslama/ablasyon için.
    #[cfg(any(test, feature = "train-hooks"))]
    #[allow(clippy::type_complexity)]
    fn esnek_cumle_coz_ikili<'a>(
        &self,
        kelimeler: &[&'a str],
        delta_ascii: f32,
    ) -> (
        Vec<Vec<Analysis>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        let lex = self.lexicon_view();
        let turkce_harfli = cumle_turkce_harfli(kelimeler);
        let mut adaylar = Vec::with_capacity(kelimeler.len());
        let mut yuzeyler = Vec::with_capacity(kelimeler.len());
        let mut onarildi = Vec::with_capacity(kelimeler.len());
        let mut aday_w_w3 = Vec::with_capacity(kelimeler.len());
        let mut aday_ek_puan = Vec::with_capacity(kelimeler.len());

        if turkce_harfli {
            for &w in kelimeler {
                let (a, y, onar, _) = self.esnek_adaylar_detay_ic(w);
                let ww3 = if onar {
                    a.iter()
                        .map(|x| yuzey_w_w3(&analiz_yuzeyi(lex, w, x)))
                        .collect()
                } else {
                    vec![yuzey_w_w3(y.as_ref()); a.len()]
                };
                adaylar.push(a);
                yuzeyler.push(y);
                onarildi.push(onar);
                aday_w_w3.push(ww3);
            }
        } else {
            for &w in kelimeler {
                let (a, y, onar, ww3, ek) = self.esnek_tam_ascii_adaylar(w, delta_ascii);
                adaylar.push(a);
                yuzeyler.push(y);
                onarildi.push(onar);
                aday_w_w3.push(ww3);
                aday_ek_puan.push(ek);
            }
        }

        let ek_puan = (!turkce_harfli).then_some(aday_ek_puan);
        self.iki_gecisli_viterbi(
            kelimeler, adaylar, yuzeyler, onarildi, aday_w_w3, ek_puan, None, true,
        )
    }

    /// Evaluation hook (`train-hooks`): runs flexible sentence disambiguation under an explicit
    /// [`FlexiblePolicy`] and returns `(analyses, restored_surfaces, repaired_flags, selected)`.
    #[cfg(feature = "train-hooks")]
    #[allow(clippy::type_complexity)]
    pub fn disambiguate_flexible_policy<'a>(
        &self,
        words: &[&'a str],
        policy: FlexiblePolicy,
    ) -> (
        Vec<Vec<Analysis>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        self.esnek_cumle_coz_politika(words, policy)
    }

    /// Evaluation hook (`train-hooks`): runs flexible sentence disambiguation under an explicit
    /// [`FlexiblePolicy`] and [`FlexibleGuards`] ablation switches.
    #[cfg(feature = "train-hooks")]
    #[allow(clippy::type_complexity)]
    pub fn disambiguate_flexible_ablation<'a>(
        &self,
        words: &[&'a str],
        policy: FlexiblePolicy,
        guards: FlexibleGuards,
    ) -> (
        Vec<Vec<Analysis>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        self.esnek_cumle_coz_ic(words, policy, EsnekAnahtar::from_guards(guards))
    }

    /// Evaluation hook (`train-hooks`): reconstructs the Turkish diacritic surface for a candidate
    /// analysis using the active compiled lexicon.
    #[cfg(feature = "train-hooks")]
    pub fn restored_surface(&self, word: &str, analysis: &Analysis) -> String {
        analiz_yuzeyi(self.lexicon_view(), word, analysis)
    }

    /// Evaluation hook (`train-hooks` + `ud`): exposes the active UD lemma model for paired
    /// zero-shot flexible ablations.
    #[cfg(all(feature = "train-hooks", feature = "ud"))]
    pub fn lemma_model(&self) -> &crate::disambig::QuantizedModel {
        self.lemma_model.as_model()
    }

    /// Evaluation hook (`train-hooks`): runs the legacy pre-J2 binary sentence-gate decoder
    /// (`cumle_turkce_harfli`, `DELTA_ASCII = 0.75`) for paired comparison.
    #[cfg(feature = "train-hooks")]
    #[allow(clippy::type_complexity)]
    pub fn disambiguate_flexible_legacy<'a>(
        &self,
        words: &[&'a str],
    ) -> (
        Vec<Vec<Analysis>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        self.esnek_cumle_coz_ikili(words, LEGACY_DELTA_ASCII)
    }

    /// Training hook (`train-hooks`): builds the flexible candidate pool, initial Pass-1 surface,
    /// per-candidate restored `(w, w3)` hashes, and clean-surface prior `ek_puan` for one token
    /// during noise-augmented selector training (`egit --noise-mix`).
    ///
    /// - Purely ASCII foldable tokens (`w.is_ascii() && ascii_katlanabilir_mi(w)`) use
    ///   `esnek_tam_ascii_adaylar(w, delta_ascii)` (`normal ∪ ascii` + candidate-level
    ///   `analiz_yuzeyi` `(w, w3)` + `delta_ascii` clean-surface bias).
    /// - Tokens already containing explicit Turkish diacritics or non-foldable ASCII use Pass-0
    ///   `esnek_adaylar_detay_ic(w)` (keeping exact parses for valid Turkish words).
    #[cfg(feature = "train-hooks")]
    #[allow(clippy::type_complexity)]
    pub fn flexible_train_candidates<'a>(
        &self,
        word: &'a str,
        delta_ascii: f32,
    ) -> (Vec<Analysis>, Cow<'a, str>, Vec<(u64, u64)>, Vec<f32>) {
        if word.is_ascii() && ascii_katlanabilir_mi(word) {
            let (a, y, _onar, ww3, ek) = self.esnek_tam_ascii_adaylar(word, delta_ascii);
            (a, y, ww3, ek)
        } else {
            let lex = self.lexicon_view();
            let (a, y, onar, _) = self.esnek_adaylar_detay_ic(word);
            let ww3 = if onar {
                a.iter()
                    .map(|x| yuzey_w_w3(&analiz_yuzeyi(lex, word, x)))
                    .collect()
            } else {
                vec![yuzey_w_w3(y.as_ref()); a.len()]
            };
            let ek = vec![0.0f32; a.len()];
            (a, y, ww3, ek)
        }
    }

    /// Evaluation hook (`train-hooks` + `ud`): runs full flexible UD reading (aligned analysis +
    /// lemma + UPOS) under an explicit [`FlexiblePolicy`], returning `(readings, restored_surfaces)`.
    #[cfg(all(feature = "train-hooks", feature = "ud"))]
    pub fn disambiguate_full_flexible_policy<'a>(
        &self,
        words: &[&'a str],
        policy: FlexiblePolicy,
    ) -> (Vec<crate::ud::Reading>, Vec<Cow<'a, str>>) {
        let lex = self.lexicon_view();
        let (adaylar, yuzeyler, ascii_onarildi, ks) = self.esnek_cumle_coz_politika(words, policy);
        self.tam_esnek_okuma_olustur(words, adaylar, yuzeyler, ascii_onarildi, ks, lex)
    }

    /// Evaluation hook (`train-hooks` + `ud`): runs full flexible UD reading (aligned analysis +
    /// lemma + UPOS) under an explicit [`FlexiblePolicy`] and [`FlexibleGuards`] ablation switches.
    #[cfg(all(feature = "train-hooks", feature = "ud"))]
    pub fn disambiguate_full_flexible_ablation<'a>(
        &self,
        words: &[&'a str],
        policy: FlexiblePolicy,
        guards: FlexibleGuards,
    ) -> (Vec<crate::ud::Reading>, Vec<Cow<'a, str>>) {
        let lex = self.lexicon_view();
        let (adaylar, yuzeyler, ascii_onarildi, ks) =
            self.esnek_cumle_coz_ic(words, policy, EsnekAnahtar::from_guards(guards));
        self.tam_esnek_okuma_olustur(words, adaylar, yuzeyler, ascii_onarildi, ks, lex)
    }

    /// Evaluation hook (`train-hooks` + `ud`): runs full flexible UD reading under the legacy
    /// pre-J2 binary sentence gate for paired comparison.
    #[cfg(all(feature = "train-hooks", feature = "ud"))]
    pub fn disambiguate_full_flexible_legacy<'a>(
        &self,
        words: &[&'a str],
    ) -> (Vec<crate::ud::Reading>, Vec<Cow<'a, str>>) {
        let lex = self.lexicon_view();
        let (adaylar, yuzeyler, ascii_onarildi, ks) =
            self.esnek_cumle_coz_ikili(words, LEGACY_DELTA_ASCII);
        self.tam_esnek_okuma_olustur(words, adaylar, yuzeyler, ascii_onarildi, ks, lex)
    }

    #[cfg(all(feature = "train-hooks", feature = "ud"))]
    fn tam_esnek_okuma_olustur<'a>(
        &self,
        words: &[&'a str],
        adaylar: Vec<Vec<Analysis>>,
        yuzeyler: Vec<Cow<'a, str>>,
        ascii_onarildi: Vec<bool>,
        ks: Vec<Option<usize>>,
        lex: crate::lexicon::LexiconView<'_>,
    ) -> (Vec<crate::ud::Reading>, Vec<Cow<'a, str>>) {
        let uyumlu_adaylar: Vec<Vec<Analysis>> = (0..words.len())
            .map(|i| {
                if !ascii_onarildi[i] {
                    adaylar[i].clone()
                } else {
                    let hedef = yuzeyler[i].as_ref();
                    adaylar[i]
                        .iter()
                        .filter(|a| analiz_yuzeyi(lex, words[i], a) == hedef)
                        .cloned()
                        .collect()
                }
            })
            .collect();
        let dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
        let readings = crate::ud::upos::cumle_tam_esnek_sec_pos_koru(
            &dilimler,
            &adaylar,
            &ks,
            uyumlu_adaylar,
            lex,
            self.lemma_model.as_model(),
            self.upos_model.as_model(),
        );
        (readings, yuzeyler)
    }

    #[cfg_attr(not(any(test, feature = "train-hooks")), inline(always))]
    fn restore_diacritics_ic(
        &self,
        text: &str,
        policy: FlexiblePolicy,
        anahtar: EsnekAnahtar,
    ) -> String {
        if text.is_empty() {
            return String::new();
        }
        let mut out = String::with_capacity(text.len() + text.len() / 8);
        let mut cursor = 0usize;

        for (_sentence, spans) in sentence_spans(text) {
            let tokens: Vec<&str> = spans.iter().map(|p| p.text).collect();
            let (_adaylar, yuzeyler, onarildi, _secilen) =
                self.esnek_cumle_coz_ic(&tokens, policy, anahtar);

            for (span, (yuzey, &onar)) in spans.iter().zip(yuzeyler.iter().zip(&onarildi)) {
                if span.start >= cursor
                    && let Some(gap) = text.get(cursor..span.start)
                {
                    out.push_str(gap);
                }
                if onar && matches!(span.kind, SpanKind::Word | SpanKind::Number) {
                    out.push_str(yuzey.as_ref());
                } else {
                    out.push_str(span.text);
                }
                cursor = span.end;
            }
        }

        if let Some(tail) = text.get(cursor..) {
            out.push_str(tail);
        }
        out
    }

    /// Evaluation hook (`train-hooks`): restores Turkish diacritics under an explicit
    /// [`FlexiblePolicy`] and [`FlexibleGuards`] ablation configuration.
    #[cfg(feature = "train-hooks")]
    pub fn restore_diacritics_ablation(
        &self,
        text: &str,
        policy: FlexiblePolicy,
        guards: FlexibleGuards,
    ) -> String {
        self.restore_diacritics_ic(text, policy, EsnekAnahtar::from_guards(guards))
    }

    /// Restores missing Turkish diacritics (`ç, ğ, ı, İ, ö, ş, ü`) across arbitrary text via
    /// word-level confidence-gated two-pass Viterbi surface disambiguation, preserving exact
    /// original casing, apostrophes, hyphens, dotted abbreviations, addresses/URLs, whitespace,
    /// and punctuation verbatim.
    ///
    /// When the analyzer is configured with [`crate::AnalysisMode::Informal`], additionally
    /// normalizes colloquial elongations, spoken verb contractions, and fused multi-word forms.
    pub fn restore_diacritics(&self, text: &str) -> String {
        if self.mode() == crate::AnalysisMode::Informal {
            return self.restore_informal_text(text);
        }
        self.restore_diacritics_ic(text, FlexiblePolicy::DEFAULT, EsnekAnahtar::ALL_ON)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::{EsnekAnahtar, FlexibleGuards, FlexiblePolicy};
    use crate::tr::CozumleyiciTrExt;
    use crate::{AnalysisMode, Analyzer};

    #[test]
    fn sentence_diacritic_density_bounds_and_cases() {
        assert_eq!(FlexiblePolicy::sentence_diacritic_density(&[]), (0, 0, 0.0));
        assert_eq!(
            FlexiblePolicy::sentence_diacritic_density(&[".", "1923", "!"]),
            (0, 0, 0.0)
        );
        assert_eq!(
            FlexiblePolicy::sentence_diacritic_density(&["yeni", "urun", "fiyatlari"]),
            (0, 3, 0.0)
        );
        assert_eq!(
            FlexiblePolicy::sentence_diacritic_density(&[
                "Öğrencilerimiz",
                "şirketin",
                "kısa",
                "yanıt",
                "yazdı",
                "."
            ]),
            (5, 5, 1.0)
        );
        let (tr, pot, rho) =
            FlexiblePolicy::sentence_diacritic_density(&["Ali", "bugün", "okula", "gitti", "."]);
        assert_eq!((tr, pot), (1, 4));
        assert!((rho - 0.25).abs() < 1e-6);
    }

    #[test]
    fn restore_diacritics_spec_examples_and_verbatim_preservation() {
        let c = Analyzer::new();

        // Core §3.4 spec example
        assert_eq!(
            c.restore_diacritics("Ogrencilerimiz sirketin e-postasina kisa yanit yazdi."),
            "Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı."
        );

        // Multi-sentence, arbitrary whitespace/newlines, URLs/emails/mentions, numbers, casing
        assert_eq!(
            c.restore_diacritics(
                "  Turkiye'den  yeni gozluk aldi!\n\t1923'un onemi: https://ornek.tr/sirket a@b.co #gundem  "
            ),
            "  Türkiye'den  yeni gözlük aldı!\n\t1923'ün önemi: https://ornek.tr/sirket a@b.co #gundem  "
        );

        // Dotted abbreviation + apostrophe + ALL CAPS casing preserved
        assert_eq!(c.restore_diacritics("I.T.U.'den"), "İ.T.Ü.'den");
        assert_eq!(c.restore_diacritics("TURKIYE'DEN"), "TÜRKİYE'DEN");
        #[cfg(not(feature = "slim"))]
        assert_eq!(
            c.restore_diacritics("Dr. Ayse yeni gozluk aldi."),
            "Dr. Ayşe yeni gözlük aldı."
        );

        // Clean Turkish inputs stay verbatim (including proper nouns, `su`, `İs`, `oldu`)
        for clean in [
            "İstanbul'da 1923'te güzel bir gün geçti.",
            "Ali bugün okula gitti.",
            "İs kokusu odayı sardı.",
            "Ali dün oldu.",
            "Ali ve Yasin su içti, sonra eve gitti.",
            "Sami eve gelip su istedi, sonra ışığı kapattı.",
        ] {
            assert_eq!(
                c.restore_diacritics(clean),
                clean,
                "clean Turkish sentence must stay verbatim: {clean}"
            );
        }

        // Empty & whitespace-only inputs
        assert_eq!(c.restore_diacritics(""), "");
        assert_eq!(c.restore_diacritics("   \n\t  "), "   \n\t  ");
    }

    #[test]
    fn j2_mixed_diacritic_homograph_restoration_and_unified_gate() {
        let c = Analyzer::new();
        let flex = c.with_mode(AnalysisMode::Flexible);

        // Half-Turkish / half-ASCII sentences where exact Tier-2 homographs previously blocked
        // restoration under the legacy binary `cumle_turkce_harfli` gate:
        assert_eq!(
            c.restore_diacritics("Yeni urun cok beğenildi."),
            "Yeni ürün çok beğenildi."
        );
        assert_eq!(
            c.restore_diacritics("Ünlü oyuncu çok acik konuştu."),
            "Ünlü oyuncu çok açık konuştu."
        );
        assert_eq!(
            c.restore_diacritics("Bu soz beni çok üzdü."),
            "Bu söz beni çok üzdü."
        );
        assert_eq!(
            c.restore_diacritics("Gecen yıl çok güzel bir evleri vardi."),
            "Geçen yıl çok güzel bir evleri vardı."
        );
        // Pass-0 strict-failure evidence (`eglendi` -> `eğlendi`) overrides `rho >= 0.65` (`6/8 = 0.75`)
        // so the exact Tier-2 homograph `cok` is still restored to `çok`.
        assert_eq!(
            c.restore_diacritics(
                "Öğrencilerimiz bugün çok güzel şenlikler düzenledi, cok eglendi."
            ),
            "Öğrencilerimiz bugün çok güzel şenlikler düzenledi, çok eğlendi."
        );
        assert_eq!(
            c.restore_diacritics("Simdi ayni biçimde çok yakin bir sonuç aldık."),
            "Şimdi aynı biçimde çok yakın bir sonuç aldık."
        );
        assert_eq!(
            c.restore_diacritics("Bugün cok kotu bir durum oldu ama yine de başardık."),
            "Bugün çok kötü bir durum oldu ama yine de başardık."
        );

        // Verify legacy binary gate failed on exact Tier-2 homographs (`"Gecen"`, `"vardi"`,
        // `"urun"`, `"cok"`) in mixed-diacritic sentences, whereas J2 restores them.
        let mixed_words = [
            "Gecen", "yıl", "çok", "güzel", "bir", "evleri", "vardi", ".",
        ];
        let (_la, ly, _lo, _ls) = c.esnek_cumle_coz_ikili(&mixed_words, super::LEGACY_DELTA_ASCII);
        let (_ja, jy, _jo, _js) = c.esnek_cumle_coz(&mixed_words);
        assert_eq!(ly[0].as_ref(), "Gecen");
        assert_eq!(ly[6].as_ref(), "vardi");
        assert_eq!(jy[0].as_ref(), "Geçen");
        assert_eq!(jy[6].as_ref(), "vardı");

        // Candidate-pool verification for mixed-noise sentences: `disambiguate`, `analyze_text`,
        // `cumle_esnek`, and `restore_diacritics` all pass through the same `esnek_cumle_coz` gate.
        let words = ["Yeni", "urun", "cok", "beğenildi", "."];
        let (_la2, ly2, _lo2, _ls2) = c.esnek_cumle_coz_ikili(&words, super::LEGACY_DELTA_ASCII);
        assert_eq!(ly2[1].as_ref(), "urun");
        let dis = flex.disambiguate(&words);
        let tr_dis = c.cumle_esnek(&words);
        assert_eq!(dis, tr_dis);
        assert_eq!(dis[1].as_ref().map(|a| a.root.as_str()), Some("ürün"));
        assert_eq!(dis[2].as_ref().map(|a| a.root.as_str()), Some("çok"));

        let text_tokens = flex.analyze_text("Gecen yıl çok güzel bir evleri vardi.");
        assert_eq!(text_tokens.len(), 1);
        assert_eq!(
            text_tokens[0][0].analysis.as_ref().map(|a| a.root.as_str()),
            Some("geçen")
        );
        assert_eq!(
            text_tokens[0][6].analysis.as_ref().map(|a| a.root.as_str()),
            Some("var")
        );

        // Full-ASCII and edge cases (single word, punctuation, URL, numbers, uppercase).
        assert_eq!(c.restore_diacritics("urun"), "ürün");
        assert_eq!(c.restore_diacritics("gozluk"), "gözlük");
        assert_eq!(c.restore_diacritics("oldu"), "oldu");
        assert_eq!(c.restore_diacritics(".,!?"), ".,!?");
        assert_eq!(
            c.restore_diacritics("Bağlantı: https://ornek.tr/urun/1923 ve 2023'un verisi."),
            "Bağlantı: https://ornek.tr/urun/1923 ve 2023'ün verisi."
        );
        assert_eq!(c.restore_diacritics("ISIK"), "IŞIK");
    }

    #[test]
    fn flexible_guards_ablation_switches_and_all_on_parity() {
        let c = Analyzer::new();

        // `ALL_ON` tüm örneklerde varsayılan `restore_diacritics` ile birebir aynı olmalı.
        for ornek in [
            "Yeni urun cok beğenildi.",
            "Öğrencilerimiz bugün çok güzel şenlikler düzenledi, cok eglendi.",
            "Ali ve Yasin su içti, sonra eve gitti.",
            "Ogrencilerimiz sirketin e-postasina kisa yanit yazdi.",
        ] {
            assert_eq!(
                c.restore_diacritics_ic(
                    ornek,
                    FlexiblePolicy::DEFAULT,
                    EsnekAnahtar::from_guards(FlexibleGuards::ALL_ON),
                ),
                c.restore_diacritics(ornek),
                "ALL_ON varsayılan çıktıyla birebir eşleşmeli: {ornek}"
            );
        }

        // `evidence_flag = false` iken `rho >= 0.65` olan cümlede Pass-0 `eglendi` kanıtı temiz
        // rejim kapısını aşmaz; sıkı sözlükte geçerli olan `gecen` (`gece+n`) onarılmaz.
        let kanitli = "Öğrencilerimiz bugün çok güzel şenlikler düzenledi, gecen yıl eglendi.";
        assert_eq!(
            c.restore_diacritics(kanitli),
            "Öğrencilerimiz bugün çok güzel şenlikler düzenledi, geçen yıl eğlendi."
        );
        let kanitsiz_pol = FlexiblePolicy {
            evidence_overrides_clean: false,
            ..FlexiblePolicy::DEFAULT
        };
        let kanitsiz_anahtar = EsnekAnahtar::from_guards(FlexibleGuards {
            evidence_flag: false,
            ..FlexibleGuards::ALL_ON
        });
        assert_eq!(
            c.restore_diacritics_ic(kanitli, kanitsiz_pol, kanitsiz_anahtar),
            "Öğrencilerimiz bugün çok güzel şenlikler düzenledi, gecen yıl eğlendi."
        );

        // `pos_guard = false` + `tau = -inf`: `su` için kapalı-sınıf `şu` adayı havuza girebilir.
        let marjsiz = FlexiblePolicy {
            tau_0: f32::NEG_INFINITY,
            tau_slope: 0.0,
            tau_evidence: f32::NEG_INFINITY,
            ..FlexiblePolicy::DEFAULT
        };
        let cumle = ["Ali", "ve", "Yasin", "su", "içti", "."];
        let (aday_korumali, _, _, _) = c.esnek_cumle_coz_ic(
            &cumle,
            marjsiz,
            EsnekAnahtar::from_guards(FlexibleGuards::ALL_ON),
        );
        let (aday_pos_kapali, _, _, _) = c.esnek_cumle_coz_ic(
            &cumle,
            marjsiz,
            EsnekAnahtar::from_guards(FlexibleGuards {
                pos_guard: false,
                ..FlexibleGuards::ALL_ON
            }),
        );
        assert!(
            !aday_korumali[3].iter().any(|a| a.root == "şu"
                && matches!(a.pos, crate::Pos::Determiner | crate::Pos::Pronoun(_))),
            "POS koruyucusu açıkken `su` havuzuna kapalı-sınıf `şu` (Det/Pron) girmemeli"
        );
        assert!(
            aday_pos_kapali[3].iter().any(|a| a.root == "şu"
                && matches!(a.pos, crate::Pos::Determiner | crate::Pos::Pronoun(_))),
            "POS koruyucusu kapalıyken `su` havuzuna kapalı-sınıf `şu` (Det/Pron) girmeli"
        );

        // `proper_guard = false` + `tau = -inf`: büyük harfli doğrulanmış özel ad `Yasin` için
        // cins isim ASCII adayı (`yaşın` / `yaş`) havuza girebilir.
        let (aday_ozel_kapali, _, _, _) = c.esnek_cumle_coz_ic(
            &cumle,
            marjsiz,
            EsnekAnahtar::from_guards(FlexibleGuards {
                proper_guard: false,
                ..FlexibleGuards::ALL_ON
            }),
        );
        assert!(
            !aday_korumali[2].iter().any(|a| a.root == "yaş"),
            "Özel ad koruyucusu açıkken `Yasin` havuzuna `yaş` girmemeli"
        );
        assert!(
            aday_ozel_kapali[2].iter().any(|a| a.root == "yaş"),
            "Özel ad koruyucusu kapalıyken `Yasin` havuzuna `yaş` girmeli"
        );
    }
}
