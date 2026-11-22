//! Morphological analyzer orchestration (`Cozumleyici`, `AnalyzerBuilder`, `AnalysisMode`,
//! `CacheConfig`), zero-copy `KKL1` + `OverlayLexicon` lookup, stemming, and fallbacks.

pub mod builder;
pub mod cache;
pub mod compound;
pub mod fallback;
pub mod flexible;
pub(crate) mod policy;
pub(crate) mod search;
pub mod stem;

pub use crate::automaton::{Analiz, Ek};
pub use builder::AnalyzerBuilder;
pub use cache::CacheConfig;
pub use fallback::{yedek_arama_kokleri, yedek_arama_koku};

#[cfg(feature = "ud")]
use std::borrow::Cow;
use std::sync::Arc;

use crate::automaton::EkId;
#[cfg(feature = "ud")]
use crate::disambig::UposModelSource;
use crate::disambig::{Cumle, ModelSource, secim_modeli};
use crate::error::Result;
use crate::generate::{SuffixSpec, attach_suffix, generate_forms};
use crate::lexicon::{LexiconSource, LexiconView, OverlayLexicon, Tur};
use crate::tokenize::{ParcaTuru, cumle_parcalari};
#[cfg(feature = "ud")]
use crate::ud::Okuma;
use crate::ud::lemma_adaylari;

use cache::{CacheHandle, CacheKey};
use flexible::DELTA_ASCII;
use policy::{AsciiPolicy, ExactPolicy};
use search::{AZAMI_KELIME_BAYT, analyze_uncached};

/// Analysis orthographic strictness policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AnalysisMode {
    /// Exact Turkish orthography; 100.00% Zemberek 0.17.1 candidate parity.
    #[default]
    Strict,
    /// Tolerates ASCII/diacritic-folded input under full Turkish phonological harmony.
    Flexible,
    /// Opt-in colloquial/social-media normalizer layered above `Flexible` (full normalizer lands in S8).
    Informal,
}

impl AnalysisMode {
    #[inline]
    pub(crate) const fn cache_tag(self) -> u8 {
        match self {
            Self::Strict => 0,
            Self::Flexible => 1,
            Self::Informal => 2,
        }
    }
}

/// Zero-copy, O(1)-cloneable, thread-safe (`Clone + Send + Sync`) Turkish morphological analyzer.
#[derive(Clone)]
pub struct Cozumleyici {
    pub(crate) lexicon: LexiconSource,
    pub(crate) overlay: Option<Arc<OverlayLexicon>>,
    pub(crate) analysis_model: ModelSource,
    #[cfg(feature = "ud")]
    pub(crate) lemma_model: ModelSource,
    #[cfg(feature = "ud")]
    pub(crate) upos_model: UposModelSource,
    mode: AnalysisMode,
    cache: CacheHandle,
}

// Compile-time thread-safety contract (`ARCHITECTURE.md` §6, `docs/specs/core-engine.md` §1.4).
const _: fn() = || {
    fn assert_clone_send_sync<T: Clone + Send + Sync>() {}
    assert_clone_send_sync::<Cozumleyici>();
    assert_clone_send_sync::<AnalyzerBuilder>();
};

impl Default for Cozumleyici {
    fn default() -> Self {
        Self::new()
    }
}

impl Cozumleyici {
    /// Constructs an analyzer backed by the immutable zero-copy embedded `KKL1` lexicon and
    /// `KKM1` models (`< 0.01 ms` release init, 0 B lexicon/model heap allocation).
    pub fn new() -> Self {
        Cozumleyici {
            lexicon: LexiconSource::embedded(),
            overlay: None,
            analysis_model: ModelSource::Static(secim_modeli()),
            #[cfg(feature = "ud")]
            lemma_model: ModelSource::Static(crate::ud::lemma::lemma_modeli()),
            #[cfg(feature = "ud")]
            upos_model: UposModelSource::Static(crate::ud::upos::upos_modeli()),
            mode: AnalysisMode::Strict,
            cache: CacheHandle::from_config(CacheConfig::default()),
        }
    }

    /// Returns a fluent [`AnalyzerBuilder`] for custom mode, cache, lexicon bytes, or overlay entries.
    pub fn builder() -> AnalyzerBuilder {
        AnalyzerBuilder::new()
    }

    #[inline]
    pub fn mode(&self) -> AnalysisMode {
        self.mode
    }

    /// O(1) cheap clone returning an analyzer configured with `mode` sharing the same lexicon/overlay.
    #[inline]
    pub fn with_mode(&self, mode: AnalysisMode) -> Self {
        let mut cloned = self.clone();
        cloned.mode = mode;
        cloned
    }

    #[inline]
    pub fn cache_config(&self) -> CacheConfig {
        self.cache.config()
    }

    #[inline]
    pub(crate) fn lexicon_view(&self) -> LexiconView<'_> {
        LexiconView::new(self.lexicon.as_compiled(), self.overlay.as_deref())
    }

    #[inline]
    fn cache_key(&self, mode: AnalysisMode) -> CacheKey {
        CacheKey {
            base_lexicon_id: self.lexicon.base_id(),
            overlay_version: self.overlay.as_ref().map_or(0, |ov| ov.version),
            mode_tag: mode.cache_tag(),
        }
    }

    /// Zemberek `.dict` biçimindeki kullanıcı satırlarını (`"Trendyol [P:Prop]"`, `"fintek"`,
    /// `"logla [P:Verb]"`) çalışma zamanında ek sözlüğe (`OverlayLexicon`) ekler; yeni eklenen kök
    /// sayısını verir (geriye dönük uyumlu hoşgörülü ayrıştırma).
    pub fn sozluk_ekle(&mut self, satirlar: &str) -> usize {
        let base = self.lexicon.as_compiled();
        if let Some(ov_arc) = self.overlay.as_mut() {
            let ov = Arc::make_mut(ov_arc);
            ov.add_dictionary_lenient(base, satirlar)
        } else {
            let mut ov = OverlayLexicon::new();
            let added = ov.add_dictionary_lenient(base, satirlar);
            if added > 0 {
                self.overlay = Some(Arc::new(ov));
            }
            added
        }
    }

    /// Strictly parses and layers Zemberek `.dict` lines onto this analyzer's [`OverlayLexicon`]
    /// (transactional: malformed lines return `Err(KokekError::InvalidDictionaryLine)` with zero
    /// partial mutation). Returns the number of newly added roots.
    pub fn add_dictionary(&mut self, satirlar: &str) -> Result<usize> {
        let base = self.lexicon.as_compiled();
        if let Some(ov_arc) = self.overlay.as_mut() {
            let ov = Arc::make_mut(ov_arc);
            ov.add_dictionary(base, satirlar)
        } else {
            let mut ov = OverlayLexicon::new();
            let added = ov.add_dictionary(base, satirlar)?;
            if added > 0 {
                self.overlay = Some(Arc::new(ov));
            }
            Ok(added)
        }
    }

    /// O(1) clears all runtime-added [`OverlayLexicon`] entries and restores the base lexicon.
    #[inline]
    pub fn reset_dictionary(&mut self) {
        self.overlay = None;
    }

    /// Çalışma zamanında eklenen kullanıcı sözlüğü girdilerini O(1) sürede sıfırlar.
    #[inline]
    pub fn sozluk_sifirla(&mut self) {
        self.reset_dictionary();
    }

    /// Cümledeki her kelimenin en olası çözümlemesi (Exact Viterbi dizi çözümlemesi; çözülemeyen
    /// kelime `None`). Model TrMor2018'den eğitilmiş yapısal perceptrondur (`secim` modülü).
    pub fn cumle(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.cozumle(w)).collect();
        let c = Cumle::new(kelimeler);
        let secilen = self.analysis_model.as_model().sec(&c, &adaylar);
        adaylar
            .into_iter()
            .zip(secilen)
            .map(|(mut a, s)| s.map(|s| a.swap_remove(s)))
            .collect()
    }

    /// Cümledeki her kelimenin soldan sağa açgözlü (greedy) adımla seçilmiş çözümlemesi.
    pub fn cumle_acgozlu(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.cozumle(w)).collect();
        let c = Cumle::new(kelimeler);
        let secilen = self.analysis_model.as_model().sec_acgozlu(&c, &adaylar);
        adaylar
            .into_iter()
            .zip(secilen)
            .map(|(mut a, s)| s.map(|s| a.swap_remove(s)))
            .collect()
    }

    /// Cümledeki her kelime için seçilen aday dizinini ve tüm aday listesini tek geçişte döndürür.
    pub fn cumle_detay(
        &self,
        kelimeler: &[&str],
        esnek: bool,
    ) -> Vec<(Option<usize>, Vec<Analiz>)> {
        if esnek {
            let (adaylar, _, _, secilen) = self.esnek_cumle_coz(kelimeler, DELTA_ASCII);
            secilen.into_iter().zip(adaylar).collect()
        } else {
            let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.cozumle(w)).collect();
            let c = Cumle::new(kelimeler);
            let secilen = self.analysis_model.as_model().sec(&c, &adaylar);
            secilen.into_iter().zip(adaylar).collect()
        }
    }

    /// ASCII/klavye katlamalı esnek cümle çözümlemesi: önce normal `cozumle` adaylarına bakar;
    /// boşsa ya da girdi Türkçe harf içermiyorsa `cozumle_ascii` adaylarını da aday havuzuna
    /// katarak aday-bazlı onarılmış Türkçe yüzey bağlamıyla belirsizliği giderir
    /// (`"yeni gozluk aldi."` → `gözlük`, `"is sagligi"` → `iş`, `"Onlarin kitabini aldi."` → `P3sg`).
    pub fn cumle_esnek(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let (adaylar, _, _, secilen) = self.esnek_cumle_coz(kelimeler, DELTA_ASCII);
        adaylar
            .into_iter()
            .zip(secilen)
            .map(|(mut a, s)| s.map(|s| a.swap_remove(s)))
            .collect()
    }

    /// Cümledeki her kelimenin bağlamsal olarak seçilmiş yapım-koruyan gövdesi.
    pub fn cumle_govde(&self, kelimeler: &[&str]) -> Vec<Option<String>> {
        self.cumle(kelimeler)
            .into_iter()
            .map(|o| o.map(|a| a.govde()))
            .collect()
    }

    /// ASCII hoşgörülü cümle çözümlemesiyle her kelimenin yapım-koruyan gövdesi.
    pub fn cumle_govde_esnek(&self, kelimeler: &[&str]) -> Vec<Option<String>> {
        self.cumle_esnek(kelimeler)
            .into_iter()
            .map(|o| o.map(|a| a.govde()))
            .collect()
    }

    /// Tek kelimenin en olası en derin sözlük kökü; çözülemezse `yedek_arama_koku`.
    pub fn kok(&self, kelime: &str) -> String {
        self.cumle(&[kelime])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| yedek_arama_koku(kelime), |a| a.kok)
    }

    /// Tek kelimenin ASCII hoşgörülü en derin sözlük kökü; çözülemezse `yedek_arama_koku`.
    pub fn kok_esnek(&self, kelime: &str) -> String {
        self.cumle_esnek(&[kelime])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| yedek_arama_koku(kelime), |a| a.kok)
    }

    /// Tek kelimenin en olası yapım-koruyan gövdesi; çözülemezse `yedek_arama_koku`.
    pub fn govde(&self, kelime: &str) -> String {
        self.cumle(&[kelime])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| yedek_arama_koku(kelime), |a| a.govde())
    }

    /// Tek kelimenin ASCII hoşgörülü yapım-koruyan gövdesi; çözülemezse `yedek_arama_koku`.
    pub fn govde_esnek(&self, kelime: &str) -> String {
        self.cumle_esnek(&[kelime])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| yedek_arama_koku(kelime), |a| a.govde())
    }

    /// Generates all grammatically valid surface realizations of `(root, pos)` inflected or
    /// derived with `morphemes`, verified by the exact same CSR automaton and phonology rules
    /// used by `cozumle()`.
    pub fn generate(&self, root: &str, pos: Tur, morphemes: &[EkId]) -> Result<Vec<String>> {
        generate_forms(self.lexicon_view(), root, pos, morphemes)
    }

    /// Smart Turkish dynamic suffixer for numerals (`1923'te`, `5.'si`), abbreviations
    /// (`TBMM'ye`, `ABD'de`, `BJK'ya`, `T.C.'nin`), proper nouns (`Tokat'a`, `İkbal'e`,
    /// `Kemal'de`), common words (`saatte`, `kalbi`, `anasınıfında`, `suyun`), and OOV words
    /// (`finteği`), respecting [`crate::generate::ApostrophePolicy`].
    pub fn attach(&self, word: &str, spec: &SuffixSpec<'_>) -> String {
        attach_suffix(self.lexicon_view(), word, spec)
    }

    fn arama_terimleri(
        &self,
        metin: &str,
        esnek: bool,
        donustur: impl Fn(Analiz) -> String,
    ) -> Vec<String> {
        let mut terimler = Vec::new();
        for (_cumle, parca_listesi) in cumle_parcalari(metin) {
            let yuzeyler: Vec<&str> = parca_listesi.iter().map(|p| p.metin).collect();
            let secimler = if esnek {
                self.cumle_esnek(&yuzeyler)
            } else {
                self.cumle(&yuzeyler)
            };
            for (parca, secim) in parca_listesi.into_iter().zip(secimler) {
                if !matches!(parca.tur, ParcaTuru::Kelime | ParcaTuru::Sayi) {
                    continue;
                }
                match secim {
                    Some(a) => terimler.push(donustur(a)),
                    None => terimler.push(yedek_arama_koku(parca.metin)),
                }
            }
        }
        terimler
    }

    /// Metindeki tüm kelime ve sayı parçalarının bağlamsal arama köklerini döndürür.
    pub fn arama_kokleri(&self, metin: &str, esnek: bool) -> Vec<String> {
        self.arama_terimleri(metin, esnek, |a| a.kok)
    }

    /// Metindeki tüm kelime ve sayı parçalarının bağlamsal yapım-koruyan arama gövdelerini döndürür.
    pub fn arama_govdeleri(&self, metin: &str, esnek: bool) -> Vec<String> {
        self.arama_terimleri(metin, esnek, |a| a.govde())
    }

    /// Cümledeki her kelimenin UD tarzı lemması (sözlükleşmiş biçim: `tarafından`, `artış`,
    /// `gerçekleş`); seçilen adayın `kok` alanı lemmadır. Bilinmeyen kelimenin lemması kendisidir.
    /// Model UD BOUN/Kenet/Penn eğitim bölümlerinden eğitilmiştir (`data/lemma.kkm1`, CC BY-SA 4.0).
    #[cfg(feature = "ud")]
    pub fn cumle_lemma(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.lemma_adaylari(w)).collect();
        crate::ud::lemma::cumle_lemma(
            kelimeler,
            adaylar,
            self.lexicon_view(),
            self.lemma_model.as_model(),
        )
    }

    /// Lemma adayları: her çözümlemenin kökü, her türev ekinde kalan önek (sözlük biçimiyle,
    /// mezarlığ → mezarlık), soru ekinde `mi` ve noktalama dışındaki kelimenin kendisi/gövdesi.
    pub fn lemma_adaylari(&self, kelime: &str) -> Vec<Analiz> {
        lemma_adaylari(kelime, &self.cozumle(kelime))
    }

    /// Kök, lemma ve UPOS birlikte; kelimeler bir kez çözümlenir. `analiz`, kök modelinin seçtiği
    /// kökün UPOS'la uyumlu okumasıdır (`kısa`: ADJ ise sıfat; `eskimiş`: ADJ ise sıfat-fiil).
    #[cfg(feature = "ud")]
    pub fn cumle_tam(&self, kelimeler: &[&str]) -> Vec<Okuma> {
        let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.cozumle(w)).collect();
        crate::ud::upos::cumle_tam_sec(
            kelimeler,
            adaylar,
            self.lexicon_view(),
            self.analysis_model.as_model(),
            self.lemma_model.as_model(),
            self.upos_model.as_model(),
        )
    }

    /// ASCII/klavye katlamalı metin için Türkçe yüzey bağlamı onarılmış tam cümle çözümlemesi:
    /// kök (`analiz`), UD tarzı `lemma` ve `upos` birlikte döner.
    #[cfg(feature = "ud")]
    pub fn cumle_tam_esnek(&self, kelimeler: &[&str]) -> Vec<Okuma> {
        let lex = self.lexicon_view();
        let (adaylar, yuzeyler, ascii_onarildi, ks) = self.esnek_cumle_coz(kelimeler, DELTA_ASCII);
        let uyumlu_adaylar: Vec<Vec<Analiz>> = (0..kelimeler.len())
            .map(|i| {
                if !ascii_onarildi[i] {
                    adaylar[i].clone()
                } else {
                    let hedef = yuzeyler[i].as_ref();
                    adaylar[i]
                        .iter()
                        .filter(|a| crate::normalize::analiz_yuzeyi(lex, kelimeler[i], a) == hedef)
                        .cloned()
                        .collect()
                }
            })
            .collect();
        let dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
        crate::ud::upos::cumle_tam_esnek_sec(
            &dilimler,
            &adaylar,
            &ks,
            uyumlu_adaylar,
            lex,
            self.lemma_model.as_model(),
            self.upos_model.as_model(),
        )
    }

    /// Cümledeki her token'ın UD evrensel sözcük türü (`secim::UPOS`).
    #[cfg(feature = "ud")]
    pub fn cumle_upos(&self, kelimeler: &[&str]) -> Vec<&'static str> {
        self.cumle_tam(kelimeler)
            .into_iter()
            .map(|o| o.upos)
            .collect()
    }

    #[inline]
    pub fn kok_sayisi(&self) -> usize {
        self.lexicon_view().root_count()
    }

    #[inline]
    pub fn root_count(&self) -> usize {
        self.kok_sayisi()
    }

    /// Analyzes a single word under an explicit [`AnalysisMode`].
    pub fn analyze_with_mode(&self, kelime: &str, mode: AnalysisMode) -> Vec<Analiz> {
        match mode {
            AnalysisMode::Strict => self.cozumle(kelime),
            AnalysisMode::Flexible | AnalysisMode::Informal => self.cozumle_ascii(kelime),
        }
    }

    /// Kelimenin olası bütün çözümlemeleri; çözülemezse boş.
    pub fn cozumle(&self, kelime: &str) -> Vec<Analiz> {
        if kelime.len() > AZAMI_KELIME_BAYT {
            return Vec::new();
        }
        let lex = self.lexicon_view();
        let key = self.cache_key(AnalysisMode::Strict);
        self.cache
            .lookup_or_compute(key, kelime, || analyze_uncached::<ExactPolicy>(lex, kelime))
    }

    /// Türkçe harflerin ASCII karşılıklarıyla yazıldığı girdileri (`"isiktan"`, `"gonlumuzden"`,
    /// `"kitabini"`) $2^k$ dallanma yapmadan `KKL1` ASCII tablosu ve morfotaktik ünlü/ünsüz
    /// uyumu doğrulamasıyla çözümler.
    pub fn cozumle_ascii(&self, kelime: &str) -> Vec<Analiz> {
        if kelime.len() > AZAMI_KELIME_BAYT {
            return Vec::new();
        }
        let lex = self.lexicon_view();
        let key = self.cache_key(AnalysisMode::Flexible);
        self.cache
            .lookup_or_compute(key, kelime, || analyze_uncached::<AsciiPolicy>(lex, kelime))
    }
}

#[cfg(test)]
mod testler {
    use super::fallback::YEDEK_ARAMA_EKLERI;
    use super::*;
    use crate::error::KokekError;
    use crate::lexicon::Tur;
    use crate::normalize::adaylardan_yuzey;
    use crate::ud::upos_uyumlu_sec;

    #[test]
    fn upos_hizalama_son_tur_ve_secim_koruma() {
        let c = Cozumleyici::new();

        // "Eskimiş ayakkabıyı attı." cümlesinde kök modeli Narr seçse bile UPOS == "ADJ" iken
        // sıfat-fiil (NarrPart, son_tur == Sifat) okumasına geçilmeli.
        let secilen = c
            .cumle(&["Eskimiş", "ayakkabıyı", "attı", "."])
            .into_iter()
            .next()
            .flatten()
            .unwrap();
        let adaylar = c.cozumle("Eskimiş");
        let sifat_okuma = upos_uyumlu_sec(secilen.clone(), adaylar.clone(), "ADJ");
        assert_eq!(sifat_okuma.son_tur(), Tur::Sifat);
        assert!(sifat_okuma.ekler.iter().any(|e| e.kimlik == "NarrPart"));

        let fiil_okuma = upos_uyumlu_sec(sifat_okuma, adaylar, "VERB");
        assert_eq!(fiil_okuma.son_tur(), Tur::Fiil);
        assert!(fiil_okuma.ekler.iter().any(|e| e.kimlik == "Narr"));

        // Seçilen aday zaten UPOS ile uyumluysa iç ek ayrımı (P3sg vs P2sg) korunmalı.
        let kitap_adaylari = c.cozumle("kitabını");
        let p3 = kitap_adaylari
            .iter()
            .find(|a| a.kok == "kitap" && a.ekler.iter().any(|e| e.kimlik == "P3sg"))
            .unwrap()
            .clone();
        let korunan = upos_uyumlu_sec(p3.clone(), kitap_adaylari, "NOUN");
        assert_eq!(korunan, p3);
    }

    #[test]
    fn yedek_ek_siralama_ve_yuzey_onarimi() {
        assert!(
            YEDEK_ARAMA_EKLERI
                .windows(2)
                .all(|w| w[0].chars().count() >= w[1].chars().count()),
            "YEDEK_ARAMA_EKLERI en uzundan en kısaya sıralı olmalı"
        );

        let c = Cozumleyici::new();
        for (girdi, beklenen) in [
            ("gozluk", "gözlük"),
            ("aldi", "aldı"),
            ("kitabini", "kitabını"),
            ("Onlarin", "Onların"),
            ("cunku", "çünkü"),
            ("agaci", "ağacı"),
            ("agactan", "ağaçtan"),
            ("e-postasina", "e-postasına"),
        ] {
            let (_, yuzey, onarildi) = c.esnek_adaylar_detay(girdi);
            assert!(onarildi, "{girdi} ASCII onarımından geçmeli");
            assert_eq!(yuzey.as_ref(), beklenen, "{girdi} yüzey onarımı hatalı");
        }
        for korunan in ["gözlük", "aldı", "onun"] {
            let (_, yuzey, onarildi) = c.esnek_adaylar_detay(korunan);
            assert!(!onarildi, "{korunan} normal adaylarını korumalı");
            assert_eq!(yuzey.as_ref(), korunan);
        }
        assert_eq!(
            adaylardan_yuzey(
                c.lexicon_view(),
                "Turkiye'den",
                &c.cozumle_ascii("Turkiye'den")
            )
            .as_ref(),
            "Türkiye'den"
        );
    }

    #[test]
    fn yapim_koruyan_govde_ornekleri() {
        let c = Cozumleyici::new();
        for (kelime, beklenen_govde) in [
            ("gözlükler", "gözlük"),
            ("gözlüğüm", "gözlük"),
            ("bakanlıktan", "bakanlık"),
            ("bakanlığın", "bakanlık"),
            ("kulaklığım", "kulaklık"),
            ("vatandaşlarımız", "vatandaş"),
            ("okuyucular", "okuyucu"),
            ("önemlidir", "önemli"),
            ("temizleşti", "temizleş"),
            ("kurumsallaştırdık", "kurumsallaştır"),
            ("kitaplarımızdan", "kitap"),
            ("okuyamadım", "oku"),
            ("evdekiler", "ev"),
            ("Türkiye'deki", "türkiye"),
            ("dünkü", "dünkü"),
            ("kitapçığım", "kitapçık"),
            ("başörtüsüz", "başörtüsüz"),
            ("affedici", "affedici"),
            ("ayırıcı", "ayırıcı"),
        ] {
            assert_eq!(c.govde(kelime), beklenen_govde, "{kelime} gövde hatası");
        }
        assert_eq!(c.govde_esnek("gozlugum"), "gözlük");
        assert_eq!(c.govde_esnek("bakanligin"), "bakanlık");
        assert_eq!(c.govde_esnek("kulakligim"), "kulaklık");
        assert_eq!(
            c.arama_govdeleri("Yeni gözlükler ve kulaklığım önemlidir.", false),
            ["yeni", "gözlük", "ve", "kulaklık", "önemli"]
        );
    }

    #[test]
    fn denetci_kenar_durumlari_ve_onbellek() {
        let mut c = Cozumleyici::new();

        // Hata 1: Kesme + ASCII sözlük kökleri
        for (girdi, beklenen_kok) in [
            ("Turkiye'den", "türkiye"),
            ("turkiye'den", "türkiye"),
            ("Istanbul'dan", "istanbul"),
            ("Izmir'den", "izmir"),
            ("Inonu'nun", "inönü"),
            ("Irak'tan", "ırak"),
            ("Isparta'dan", "ısparta"),
            ("Uskudar'dan", "üsküdar"),
            ("Corum'dan", "çorum"),
            ("Mus'tan", "muş"),
            ("Ataturk'un", "atatürk"),
            ("Ozyigit'ten", "özyiğit"),
            ("I.T.U.'den", "itü"),
        ] {
            assert_eq!(c.kok_esnek(girdi), beklenen_kok, "{girdi} esnek kök hatası");
        }

        // Hata 2: Gerçek OOV kesmeli ASCII özel isimler
        assert_eq!(c.kok_esnek("Karabayindir'dan"), "karabayindir");
        assert_eq!(c.kok_esnek("karabayindir'dan"), "karabayindir");
        assert_eq!(c.kok("Mordasov'dakiler"), "mordasov");

        // Hata 3: Sayılar ve sıra sayılarında ASCII ek çözümleme
        for (girdi, beklenen_kok) in [
            ("2023'un", "2023"),
            ("100'un", "100"),
            ("3'u", "3"),
            ("6.'si", "6."),
            ("4.'su", "4."),
            ("2.'ligi", "2."),
            ("%40'i", "%40"),
            ("1940'larin", "1940"),
            ("6'ncisi", "6"),
        ] {
            assert!(
                !c.cozumle_ascii(girdi).is_empty(),
                "{girdi} cozumle_ascii boş dönmemeli"
            );
            assert_eq!(c.kok_esnek(girdi), beklenen_kok, "{girdi} sayı kökü hatası");
        }
        assert_eq!(c.govde_esnek("2.'ligi"), "2.lik");

        // Hata 4: Nispet `-i` sıfatı gölgelemesi (`ahlakin`, `insanin`)
        assert_eq!(
            c.cumle_esnek(&["Toplum", "ahlakin", "temelidir", "."])[1]
                .as_ref()
                .map(|a| a.kok.as_str()),
            Some("ahlak")
        );
        assert_eq!(
            c.cumle_esnek(&["Her", "insanin", "hakki", "var", "."])[1]
                .as_ref()
                .map(|a| a.kok.as_str()),
            Some("insan")
        );

        // Hata 6: Yedek arama kökleri ve çalışma zamanı sözlük + önbellek sürümü
        for (girdi, beklenen) in [
            ("podcastlerimize", "podcast"),
            ("videolarımıza", "video"),
            ("tweetlerinize", "tweet"),
            ("sistemimizle", "sistem"),
            ("platformdakilere", "platform"),
            ("Angular", "angular"),
            ("Angular'da", "angular"),
        ] {
            assert_eq!(
                yedek_arama_koku(girdi),
                beklenen,
                "{girdi} yedek kök hatası"
            );
        }

        assert!(c.cozumle("finteklerden").is_empty());
        assert_eq!(c.sozluk_ekle("fintek\nKur’an-ı [P:Prop]"), 2);
        assert_eq!(c.kok("finteklerden"), "fintek");
        assert_eq!(c.govde("fintekçilikten"), "fintekçilik");
    }

    #[test]
    fn kisa_kelime_ascii_es_sesli_ve_iki_gecisli_secim() {
        let c = Cozumleyici::new();

        // Aday havuzu: sıfır Türkçe harfli girdilerde kısa ASCII kelimeler artık Türkçe karşılıklarını içerir.
        let detay_is = c.cumle_detay(&["is", "sagligi", "ve", "guvenligi"], true);
        assert!(
            detay_is[0].1.iter().any(|a| a.kok == "iş"),
            "\"is\" adaylarında \"iş\" bulunmalı"
        );
        let detay_yasayan = c.cumle_detay(&["yasayan"], true);
        assert!(
            detay_yasayan[0].1.iter().any(|a| a.kok == "yaşa"),
            "\"yasayan\" adaylarında \"yaşa\" bulunmalı"
        );
        let detay_unlu = c.cumle_detay(&["unlu"], true);
        assert!(
            detay_unlu[0]
                .1
                .iter()
                .any(|a| a.kok == "ün" && a.govde() == "ünlü"),
            "\"unlu\" adaylarında \"ünlü\" bulunmalı"
        );
        let detay_oldu = c.cumle_detay(&["Dedem", "gecen", "yil", "oldu", "."], true);
        assert!(
            detay_oldu[3].1.iter().any(|a| a.kok == "öl"),
            "\"oldu\" adaylarında \"öl\" bulunmalı"
        );

        // Bağlamsal ve morfolojik seçim:
        let urun: Vec<String> = c
            .cumle_esnek(&["yeni", "urun", "fiyatlari"])
            .into_iter()
            .map(|o| o.unwrap().kok)
            .collect();
        assert_eq!(urun, ["yeni", "ürün", "fiyat"]);

        assert_eq!(c.kok_esnek("kitabini"), "kitap");
        assert_eq!(c.kok_esnek("gözluk"), "gözlük");

        // Durum 1 (cümlede açık Türkçe harf var): asimetrik koruma temiz Türkçe cümleyi bozmaz.
        let ali_oldu = c.cumle_esnek(&["Ali", "dün", "oldu", "."]);
        assert_eq!(ali_oldu[2].as_ref().unwrap().kok, "ol");

        // Çift geçişli yüzey güncellemesi: tam analiz (lemma + UPOS) disambigüe edilen yüzeyi görür.
        #[cfg(feature = "ud")]
        {
            let tam_urun = c.cumle_tam_esnek(&["yeni", "urun", "fiyatlari"]);
            assert_eq!(tam_urun[1].analiz.as_ref().unwrap().kok, "ürün");
            assert_eq!(tam_urun[1].lemma.as_ref().unwrap().kok, "ürün");
            assert_eq!(tam_urun[1].upos, "NOUN");

            let tam_is = c.cumle_tam_esnek(&["is", "sagligi", "ve", "guvenligi"]);
            assert_eq!(tam_is[1].analiz.as_ref().unwrap().kok, "sağlık");
            assert_eq!(tam_is[1].lemma.as_ref().unwrap().kok, "sağlık");
            assert_eq!(tam_is[3].analiz.as_ref().unwrap().kok, "güvenlik");
            assert_eq!(tam_is[3].lemma.as_ref().unwrap().kok, "güvenlik");

            // İki geçişli bağlam: Onlarin -> Onların (P3sg), Senin -> Senin (P2sg)
            let tam_onlar = c.cumle_tam_esnek(&["Onlarin", "yeni", "urun", "fiyatlari"]);
            assert_eq!(tam_onlar[2].analiz.as_ref().unwrap().kok, "ürün");
            assert_eq!(tam_onlar[2].upos, "NOUN");
        }
    }

    #[test]
    fn match_policy_subset_circumflex_and_panic_freedom() {
        let c = Cozumleyici::new();

        // ExactPolicy ⊆ AsciiPolicy for standard Turkish inputs (without circumflex suffix guard).
        for w in [
            "kitaplarımızdan",
            "gözlüğüm",
            "okuyamadım",
            "Ankara'ya",
            "1923'te",
            "e-postalarımızdan",
            "saatler",
            "burun",
            "burnum",
        ] {
            let exact = c.cozumle(w);
            let ascii = c.cozumle_ascii(w);
            assert!(!exact.is_empty(), "{w} exact boş olmamalı");
            for a in &exact {
                assert!(
                    ascii.contains(a),
                    "ExactPolicy sonucu AsciiPolicy kümesinde olmalı: {w} -> {a:?}"
                );
            }
        }

        // #111: şapkalı harf ekte reddedilir, kökte kabul edilir.
        assert!(!c.cozumle("hâlâ").iter().any(|a| a.bolutleme() == "hal+a"));
        assert!(
            c.cozumle("kâğıdı")
                .iter()
                .any(|a| a.bolutleme() == "kağıt+ı")
        );

        // Keyfi / bozuk UTF-8 girdilerinde sıfır panik.
        let uzun = "ğ".repeat(200); // 400 bytes > AZAMI_KELIME_BAYT
        for girdi in [
            "",
            "'",
            "''",
            "a'",
            "'a",
            "’",
            "-",
            "---",
            "a--b",
            ".",
            "...",
            ".'",
            "A.'",
            "1923'",
            "🚀✨🔥",
            "a🚀'da",
            uzun.as_str(),
        ] {
            let _ = c.cozumle(girdi);
            let _ = c.cozumle_ascii(girdi);
            let _ = c.kok(girdi);
            let _ = c.kok_esnek(girdi);
            let _ = c.govde(girdi);
            let _ = c.govde_esnek(girdi);
            let _ = c.cumle(&[girdi]);
            let _ = c.cumle_esnek(&[girdi]);
        }
    }

    #[test]
    fn clone_send_sync_and_o1_reset_dictionary() {
        fn assert_send_sync<T: Clone + Send + Sync + 'static>() {}
        assert_send_sync::<Cozumleyici>();
        assert_send_sync::<AnalyzerBuilder>();

        let base = Cozumleyici::new();
        let base_roots = base.root_count();
        assert_eq!(base_roots, 66_770);

        // Clone + copy-on-write mutation does not affect original instance.
        let mut cloned = base.clone();
        assert_eq!(cloned.add_dictionary("fintek\nTogg [P:Prop]\n").unwrap(), 2);
        assert_eq!(cloned.root_count(), base_roots + 2);
        assert_eq!(base.root_count(), base_roots);
        assert!(!cloned.cozumle("finteklerden").is_empty());
        assert!(base.cozumle("finteklerden").is_empty());

        // O(1) reset_dictionary clears overlay and immediately invalidates cache.
        cloned.reset_dictionary();
        assert_eq!(cloned.root_count(), base_roots);
        assert!(cloned.cozumle("finteklerden").is_empty());

        // Concurrent lock-free reads across threads.
        let shared = Arc::new(
            Cozumleyici::builder()
                .cache(CacheConfig::Bounded(64))
                .add_dictionary("fintek\n")
                .unwrap()
                .build()
                .unwrap(),
        );
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let a = Arc::clone(&shared);
                std::thread::spawn(move || {
                    for _ in 0..32 {
                        assert_eq!(a.kok("kitaplarımızdan"), "kitap");
                        assert_eq!(a.kok("finteklerden"), "fintek");
                        assert_eq!(a.govde("gözlüğüm"), "gözlük");
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
    }

    #[test]
    fn analyzer_builder_modes_caches_and_overlay_stem_override() {
        // Strict malformed dictionary line fails fast in builder.
        let err = Cozumleyici::builder().add_dictionary("bad [P:NotAPos]");
        assert!(matches!(
            err,
            Err(KokekError::InvalidDictionaryLine { line: 1, .. })
        ));

        let expected = Cozumleyici::new().cozumle("kitaplarımızdan");
        for cfg in [
            CacheConfig::Disabled,
            CacheConfig::ThreadLocal(0),
            CacheConfig::ThreadLocal(64),
            CacheConfig::Bounded(0),
            CacheConfig::Bounded(64),
        ] {
            let a = Cozumleyici::builder()
                .mode(AnalysisMode::Flexible)
                .cache(cfg)
                .build()
                .unwrap();
            assert_eq!(a.mode(), AnalysisMode::Flexible);
            assert_eq!(
                a.with_mode(AnalysisMode::Strict).mode(),
                AnalysisMode::Strict
            );
            // Warm + repeated lookup must match exactly across every CacheConfig.
            assert_eq!(a.cozumle("kitaplarımızdan"), expected);
            assert_eq!(a.cozumle("kitaplarımızdan"), expected);
            // Cross-mode cache isolation on same word ("isik": strict empty, flexible finds "ışık").
            assert!(a.cozumle("isik").is_empty());
            assert!(a.cozumle_ascii("isik").iter().any(|x| x.kok == "ışık"));
            assert!(a.cozumle("isik").is_empty());
            assert!(
                a.analyze_with_mode("isik", AnalysisMode::Flexible)
                    .iter()
                    .any(|x| x.kok == "ışık")
            );
        }

        // Overlay voicing root carries stem_override so Analiz::govde() works even detached.
        let a = Cozumleyici::builder()
            .add_dictionary("çörçilok [P:Noun; A:Voicing]\n")
            .unwrap()
            .build()
            .unwrap();
        let parses = a.cozumle("çörçiloğumsular");
        let hit = parses
            .iter()
            .find(|p| p.kok == "çörçilok" && p.ekler.iter().any(|e| e.kimlik == "JustLike"))
            .expect("voicing overlay root should analyze with -ImsI");
        assert_eq!(hit.govde(), "çörçiloğumsu");
    }

    #[test]
    fn custom_lexicon_bytes_validation_and_cache_isolation() {
        let embedded_bytes: &'static [u8] = include_bytes!("../../../../data/lexicon.kkl1");

        // Rejects corrupt magic / checksum cleanly.
        assert!(matches!(
            Cozumleyici::builder()
                .with_lexicon_bytes(b"NOPE".to_vec())
                .build(),
            Err(KokekError::TruncatedData { format: "KKL1", .. })
        ));
        let mut bad_crc = embedded_bytes.to_vec();
        bad_crc[500] ^= 0x55;
        assert!(matches!(
            Cozumleyici::builder().with_lexicon_bytes(bad_crc).build(),
            Err(KokekError::CorruptChecksum { format: "KKL1", .. })
        ));

        // Valid custom bytes allocate a distinct base_lexicon_id >= 2 and never collide in ThreadLocal cache.
        let default_a = Cozumleyici::builder()
            .cache(CacheConfig::ThreadLocal(64))
            .build()
            .unwrap();
        let mut custom_a = Cozumleyici::builder()
            .cache(CacheConfig::ThreadLocal(64))
            .with_lexicon_bytes(embedded_bytes.to_vec())
            .build()
            .unwrap();
        assert_ne!(default_a.lexicon.base_id(), custom_a.lexicon.base_id());
        assert_eq!(custom_a.add_dictionary("zorbak\n").unwrap(), 1);

        // Interleave same-thread ThreadLocal lookups on default vs custom+overlay analyzers.
        assert!(default_a.cozumle("zorbaklar").is_empty());
        assert!(!custom_a.cozumle("zorbaklar").is_empty());
        assert!(default_a.cozumle("zorbaklar").is_empty());
        assert!(!custom_a.cozumle("zorbaklar").is_empty());

        custom_a.reset_dictionary();
        assert!(custom_a.cozumle("zorbaklar").is_empty());
    }

    fn recompute_kkm1_crc32(buf: &mut [u8]) {
        use crate::lexicon::binutil::crc32_update;
        let crc = crc32_update(crc32_update(0, &buf[0..28]), &buf[32..]);
        buf[28..32].copy_from_slice(&crc.to_le_bytes());
    }

    #[test]
    fn custom_kkm1_analysis_model_validation_and_builder() {
        let secim_bytes: &'static [u8] = include_bytes!("../../../../data/secim.kkm1");

        // Embedded model initializes cleanly via fallible loader.
        let embedded = crate::disambig::try_embedded_secim().unwrap();
        assert_eq!(embedded.header().entry_count, 164_452);

        // TruncatedData
        assert!(matches!(
            Cozumleyici::builder().with_analysis_model_bytes(b"KKM1".to_vec()),
            Err(KokekError::TruncatedData { format: "KKM1", .. })
        ));

        // InvalidMagic
        let mut bad_magic = secim_bytes.to_vec();
        bad_magic[0..4].copy_from_slice(b"NOPE");
        assert!(matches!(
            Cozumleyici::builder().with_analysis_model_bytes(bad_magic),
            Err(KokekError::InvalidMagic {
                expected: [b'K', b'K', b'M', b'1'],
                found: [b'N', b'O', b'P', b'E']
            })
        ));

        // UnsupportedVersion
        let mut bad_ver = secim_bytes.to_vec();
        bad_ver[4..6].copy_from_slice(&2u16.to_le_bytes());
        assert!(matches!(
            Cozumleyici::builder().with_analysis_model_bytes(bad_ver),
            Err(KokekError::UnsupportedVersion {
                format: "KKM1",
                found: 2,
                supported: 1
            })
        ));

        // CorruptChecksum
        let mut bad_crc = secim_bytes.to_vec();
        bad_crc[1024] ^= 0xA5;
        assert!(matches!(
            Cozumleyici::builder().with_analysis_model_bytes(bad_crc),
            Err(KokekError::CorruptChecksum { format: "KKM1", .. })
        ));

        // SchemaMismatch (with valid recomputed CRC-32)
        let mut bad_schema = secim_bytes.to_vec();
        bad_schema[8] ^= 0x01;
        recompute_kkm1_crc32(&mut bad_schema);
        assert!(matches!(
            Cozumleyici::builder().with_analysis_model_bytes(bad_schema),
            Err(KokekError::SchemaMismatch { model: "secim", .. })
        ));

        // ModelKindMismatch (kind=Lemma=2 with valid recomputed CRC-32)
        let mut bad_kind = secim_bytes.to_vec();
        bad_kind[6] = 2;
        recompute_kkm1_crc32(&mut bad_kind);
        assert!(matches!(
            Cozumleyici::builder().with_analysis_model_bytes(bad_kind),
            Err(KokekError::ModelKindMismatch {
                expected: 1,
                found: 2
            })
        ));

        // InvalidLayout (scale = 0.0 with valid recomputed CRC-32)
        let mut bad_scale = secim_bytes.to_vec();
        bad_scale[16..20].copy_from_slice(&0.0f32.to_le_bytes());
        recompute_kkm1_crc32(&mut bad_scale);
        assert!(matches!(
            Cozumleyici::builder().with_analysis_model_bytes(bad_scale),
            Err(KokekError::InvalidLayout { format: "KKM1", .. })
        ));

        // Happy path: both borrowed &'static [u8] and owned Vec<u8> match default analyzer exactly.
        let default_a = Cozumleyici::new();
        let borrowed_a = Cozumleyici::builder()
            .with_analysis_model_bytes(secim_bytes)
            .unwrap()
            .build()
            .unwrap();
        let owned_a = Cozumleyici::builder()
            .with_analysis_model_bytes(secim_bytes.to_vec())
            .unwrap()
            .build()
            .unwrap();

        let sentence = &["Sen", "Ali'nin", "kitabını", "aldın", "."];
        let expected = default_a.cumle(sentence);
        assert_eq!(borrowed_a.cumle(sentence), expected);
        assert_eq!(owned_a.cumle(sentence), expected);
        assert_eq!(
            owned_a.cumle_esnek(&["yeni", "urun", "fiyatlari"]),
            default_a.cumle_esnek(&["yeni", "urun", "fiyatlari"])
        );
    }

    #[cfg(feature = "ud")]
    #[test]
    fn custom_kkm1_ud_models_validation_and_builder() {
        let secim_bytes: &'static [u8] = include_bytes!("../../../../data/secim.kkm1");
        let lemma_bytes: &'static [u8] = include_bytes!("../../../../data/lemma.kkm1");
        let upos_bytes: &'static [u8] = include_bytes!("../../../../data/upos.kkm1");

        // Embedded UD models validate cleanly via fallible loaders.
        assert_eq!(
            crate::ud::lemma::try_embedded_lemma()
                .unwrap()
                .header()
                .entry_count,
            117_386
        );
        assert_eq!(
            crate::ud::upos::try_embedded_upos()
                .unwrap()
                .header()
                .entry_count,
            65_800
        );

        // Swapped model kinds rejected with typed ModelKindMismatch.
        assert!(matches!(
            Cozumleyici::builder().with_lemma_model_bytes(secim_bytes),
            Err(KokekError::ModelKindMismatch {
                expected: 2,
                found: 1
            })
        ));
        assert!(matches!(
            Cozumleyici::builder().with_upos_model_bytes(lemma_bytes),
            Err(KokekError::ModelKindMismatch {
                expected: 3,
                found: 2
            })
        ));
        assert!(matches!(
            Cozumleyici::builder().with_analysis_model_bytes(upos_bytes),
            Err(KokekError::ModelKindMismatch {
                expected: 1,
                found: 3
            })
        ));

        // Corrupt checksum & schema mismatch on lemma and UPOS models.
        let mut bad_lemma_crc = lemma_bytes.to_vec();
        bad_lemma_crc[2048] ^= 0x3C;
        assert!(matches!(
            Cozumleyici::builder().with_lemma_model_bytes(bad_lemma_crc),
            Err(KokekError::CorruptChecksum { format: "KKM1", .. })
        ));

        let mut bad_lemma_schema = lemma_bytes.to_vec();
        bad_lemma_schema[8] ^= 0x04;
        recompute_kkm1_crc32(&mut bad_lemma_schema);
        assert!(matches!(
            Cozumleyici::builder().with_lemma_model_bytes(bad_lemma_schema),
            Err(KokekError::SchemaMismatch { model: "lemma", .. })
        ));

        let mut bad_upos_crc = upos_bytes.to_vec();
        bad_upos_crc[2048] ^= 0x7E;
        assert!(matches!(
            Cozumleyici::builder().with_upos_model_bytes(bad_upos_crc),
            Err(KokekError::CorruptChecksum { format: "KKM1", .. })
        ));

        let mut bad_upos_schema = upos_bytes.to_vec();
        bad_upos_schema[8] ^= 0x08;
        recompute_kkm1_crc32(&mut bad_upos_schema);
        assert!(matches!(
            Cozumleyici::builder().with_upos_model_bytes(bad_upos_schema),
            Err(KokekError::SchemaMismatch { model: "upos", .. })
        ));

        // Happy path: full custom analysis + lemma + upos analyzer matches default identically.
        let default_a = Cozumleyici::new();
        let custom_a = Cozumleyici::builder()
            .with_analysis_model_bytes(secim_bytes.to_vec())
            .unwrap()
            .with_lemma_model_bytes(lemma_bytes.to_vec())
            .unwrap()
            .with_upos_model_bytes(upos_bytes.to_vec())
            .unwrap()
            .build()
            .unwrap();

        let sentence = &[
            "Mahkeme",
            "tarafından",
            "kapıları",
            "kapatmak",
            "kararlaştırıldı",
            ".",
        ];
        assert_eq!(
            custom_a.cumle_lemma(sentence),
            default_a.cumle_lemma(sentence)
        );
        assert_eq!(custom_a.cumle_tam(sentence), default_a.cumle_tam(sentence));
        assert_eq!(
            custom_a.cumle_tam_esnek(&["yeni", "urun", "fiyatlari"]),
            default_a.cumle_tam_esnek(&["yeni", "urun", "fiyatlari"])
        );
    }
}
