//! Tantivy 0.27 için Türkçe morfolojik tokenizer (`kokek`, saf MIT OR Apache-2.0).
//!
//! Üç kök üretme kipi ve esnek sorgu yardımcıları sunar:
//! 1. **Seçimli tek kök kipi (varsayılan — [`KokekTokenizer::secimli`], [`kaydet`]):**
//!    Metni tek geçişli `kokek::bolutleme::cumle_parcalari` ile cümle ve parçalara ayırır,
//!    `Cozumleyici::cumle` ile bağlama göre belirsizliği giderilmiş **tek** sözlük kökü üretir.
//!    `QueryParser::for_index` ile tek kelimeli sorgular, öbek sorguları ve pozisyonsuz
//!    (`IndexRecordOption::Basic`) şemalarda kutudan çıktığı gibi çalışır.
//! 2. **ASCII / klavye hoşgörülü esnek sorgu kipi ([`KokekTokenizer::esnek`],
//!    [`sorgu_ayristirici_esnek`]):**
//!    `Cozumleyici::cumle_esnek` ile İngilizce klavyeyle yazılmış sorguları (`"isiktan"`,
//!    `"gonlumuzden"`, `"ogrencilerin"`, `"sirketine"`, `"kitabini"`, `"okuyamadim"`) morfolojik
//!    ünlü/ünsüz uyumu doğrulamasıyla gerçek Türkçe köklerine indirger; hem seçimli hem iki
//!    aşamalı indekslerle birlikte kullanılabilir.
//! 3. **İki aşamalı yüksek duyarlılık kipi ([`KokekTokenizer::tum_kokler`] indeks +
//!    [`sorgu_ayristirici`] veya [`sorgu_ayristirici_esnek`] sorgu):**
//!    İndekslemede kelimenin olası bütün köklerini aynı pozisyonda yazar, sorguda ise tek kök
//!    üreten [`SORGU_AD`] ya da [`ESNEK_SORGU_AD`] analizörünü kullanır.
//!
//! ```
//! use tantivy::Index;
//! use tantivy::query::QueryParser;
//! use tantivy::schema::{IndexRecordOption, Schema, TextFieldIndexing, TextOptions};
//!
//! let mut sb = Schema::builder();
//! let secenek = TextOptions::default().set_indexing_options(
//!     TextFieldIndexing::default()
//!         .set_tokenizer(kokek_tantivy::AD)
//!         .set_index_option(IndexRecordOption::WithFreqsAndPositions),
//! );
//! let metin = sb.add_text_field("metin", secenek);
//! let index = Index::create_in_ram(sb.build());
//! kokek_tantivy::kaydet(&index);
//! let ayristirici = QueryParser::for_index(&index, vec![metin]);
//! assert!(ayristirici.parse_query("doğa").is_ok());
//! ```

use std::sync::{Arc, OnceLock};

use kokek::bolutleme::{self, ParcaTuru};
use kokek::{Cozumleyici, yedek_arama_kokleri, yedek_arama_koku};
use tantivy::Index;
use tantivy::query::QueryParser;
use tantivy::schema::{Field, FieldType};
use tantivy::tokenizer::{TextAnalyzer, Token, TokenStream, Tokenizer, TokenizerManager};

/// Şemada `.set_tokenizer(kokek_tantivy::AD)` ile verilecek varsayılan analizör adı.
pub const AD: &str = "kokek";

/// İki aşamalı kipte sorgu çözümlemesi için kullanılan tek köklü analizör adı.
pub const SORGU_AD: &str = "kokek_sorgu";

/// ASCII / klavye hoşgörülü tek köklü sorgu analizörü adı.
pub const ESNEK_SORGU_AD: &str = "kokek_esnek_sorgu";

static PAYLASILAN: OnceLock<Arc<Cozumleyici>> = OnceLock::new();

fn paylasilan_cozumleyici() -> Arc<Cozumleyici> {
    PAYLASILAN
        .get_or_init(|| Arc::new(Cozumleyici::new()))
        .clone()
}

/// Kök veya gövde üretme kipi.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kip {
    /// Cümle bağlamına göre belirsizliği giderilmiş tek kök (`Cozumleyici::cumle`).
    #[default]
    Secimli,
    /// ASCII / klavye yazım hoşgörülü tek kök (`Cozumleyici::cumle_esnek`).
    Esnek,
    /// Kelimenin olası bütün kökleri aynı pozisyonda (`Cozumleyici::cozumle`).
    TumKokler,
    /// Yapım eklerini koruyup çekim eklerini soyan bağlamsal tek gövde (`Cozumleyici::cumle_govde`).
    Govde,
    /// ASCII / klavye hoşgörülü yapım-koruyan tek gövde (`Cozumleyici::cumle_govde_esnek`).
    EsnekGovde,
    /// Kelimenin olası bütün yapım-koruyan gövdeleri aynı pozisyonda (`Analiz::govde`).
    TumGovdeler,
}

/// Sözlüğü süreç başına bir kez yükleyen Türkçe Tantivy tokenizer'ı; kopyaları aynı çözümleyiciyi paylaşır.
#[derive(Clone)]
pub struct KokekTokenizer {
    cozumleyici: Arc<Cozumleyici>,
    kip: Kip,
    tokenlar: Vec<Token>,
}

impl Default for KokekTokenizer {
    fn default() -> Self {
        Self::secimli()
    }
}

/// Seçimli (tek köklü) tokenizer'ı [`AD`] ve [`SORGU_AD`], esnek sorgu analizörünü ise
/// [`ESNEK_SORGU_AD`] adıyla indekse kaydeder.
///
/// Standart tek aşamalı kiptir: `QueryParser::for_index(&index, ...)` ile doğrudan ya da ASCII
/// hoşgörülü sorgular için [`sorgu_ayristirici_esnek`] ile kullanılır.
pub fn kaydet(index: &Index) {
    kaydet_ile(index, paylasilan_cozumleyici());
}

/// Özel sözlük eklenmiş paylaşımlı `Cozumleyici` ile tek aşamalı analizörleri indekse kaydeder.
pub fn kaydet_ile(index: &Index, cozumleyici: Arc<Cozumleyici>) {
    let secimli = TextAnalyzer::from(KokekTokenizer::cozumleyici_ile(
        cozumleyici.clone(),
        Kip::Secimli,
    ));
    let esnek = TextAnalyzer::from(KokekTokenizer::cozumleyici_ile(cozumleyici, Kip::Esnek));
    index.tokenizers().register(AD, secimli.clone());
    index.tokenizers().register(SORGU_AD, secimli);
    index.tokenizers().register(ESNEK_SORGU_AD, esnek);
}

/// İki aşamalı (yüksek duyarlılık) kip: indekse [`AD`] adıyla tüm kökleri üreten analizörü,
/// [`SORGU_AD`] adıyla seçimli analizörü ve [`ESNEK_SORGU_AD`] adıyla ASCII esnek analizörü kaydeder.
///
/// Tantivy `QueryParser` şemadaki alan analizör adını (`AD`) aradığı için sorgu tarafında
/// [`sorgu_ayristirici`] veya [`sorgu_ayristirici_esnek`] kullanılmalıdır.
pub fn kaydet_iki_asamali(index: &Index) {
    kaydet_iki_asamali_ile(index, paylasilan_cozumleyici());
}

/// Özel sözlük eklenmiş paylaşımlı `Cozumleyici` ile iki aşamalı analizörleri indekse kaydeder.
pub fn kaydet_iki_asamali_ile(index: &Index, cozumleyici: Arc<Cozumleyici>) {
    index.tokenizers().register(
        AD,
        TextAnalyzer::from(KokekTokenizer::cozumleyici_ile(
            cozumleyici.clone(),
            Kip::TumKokler,
        )),
    );
    index.tokenizers().register(
        SORGU_AD,
        TextAnalyzer::from(KokekTokenizer::cozumleyici_ile(
            cozumleyici.clone(),
            Kip::Secimli,
        )),
    );
    index.tokenizers().register(
        ESNEK_SORGU_AD,
        TextAnalyzer::from(KokekTokenizer::cozumleyici_ile(cozumleyici, Kip::Esnek)),
    );
}

/// Yapım-koruyan gövdeleme kipini (`gözlüğüm` → `"gözlük"`, `bakanlıktan` → `"bakanlık"`)
/// [`AD`] ve [`SORGU_AD`], ASCII esnek karşılığını ise [`ESNEK_SORGU_AD`] adıyla indekse kaydeder.
pub fn kaydet_govde(index: &Index) {
    kaydet_govde_ile(index, paylasilan_cozumleyici());
}

/// Özel sözlük eklenmiş paylaşımlı `Cozumleyici` ile yapım-koruyan gövde analizörlerini kaydeder.
pub fn kaydet_govde_ile(index: &Index, cozumleyici: Arc<Cozumleyici>) {
    let govde = TextAnalyzer::from(KokekTokenizer::cozumleyici_ile(
        cozumleyici.clone(),
        Kip::Govde,
    ));
    let esnek = TextAnalyzer::from(KokekTokenizer::cozumleyici_ile(
        cozumleyici,
        Kip::EsnekGovde,
    ));
    index.tokenizers().register(AD, govde.clone());
    index.tokenizers().register(SORGU_AD, govde);
    index.tokenizers().register(ESNEK_SORGU_AD, esnek);
}

/// Yapım-koruyan iki aşamalı (yüksek duyarlılık) kip: indekse [`AD`] adıyla tüm gövdeleri üreten
/// analizörü, [`SORGU_AD`] adıyla seçimli gövde analizörünü ve [`ESNEK_SORGU_AD`] adıyla ASCII esnek
/// gövde analizörünü kaydeder.
pub fn kaydet_govde_iki_asamali(index: &Index) {
    kaydet_govde_iki_asamali_ile(index, paylasilan_cozumleyici());
}

/// Özel sözlük eklenmiş paylaşımlı `Cozumleyici` ile yapım-koruyan iki aşamalı analizörleri kaydeder.
pub fn kaydet_govde_iki_asamali_ile(index: &Index, cozumleyici: Arc<Cozumleyici>) {
    index.tokenizers().register(
        AD,
        TextAnalyzer::from(KokekTokenizer::cozumleyici_ile(
            cozumleyici.clone(),
            Kip::TumGovdeler,
        )),
    );
    index.tokenizers().register(
        SORGU_AD,
        TextAnalyzer::from(KokekTokenizer::cozumleyici_ile(
            cozumleyici.clone(),
            Kip::Govde,
        )),
    );
    index.tokenizers().register(
        ESNEK_SORGU_AD,
        TextAnalyzer::from(KokekTokenizer::cozumleyici_ile(
            cozumleyici,
            Kip::EsnekGovde,
        )),
    );
}

fn sema_analizorlerini_kopyala(index: &Index) -> TokenizerManager {
    let yonetici = TokenizerManager::default();
    for (_, girdi) in index.schema().fields() {
        let ad = match girdi.field_type() {
            FieldType::Str(s) => s.get_indexing_options().map(|i| i.tokenizer()),
            FieldType::JsonObject(s) => s.get_text_indexing_options().map(|i| i.tokenizer()),
            _ => None,
        };
        if let Some(ad) = ad
            && ad != AD
            && ad != SORGU_AD
            && ad != ESNEK_SORGU_AD
            && let Some(t) = index.tokenizers().get(ad)
        {
            yonetici.register(ad, t);
        }
    }
    yonetici
}

/// İndeks şemasındaki diğer analizörleri koruyarak [`AD`] ve [`SORGU_AD`] için seçimli (tek köklü)
/// analizörü bağlayan bağımsız bir [`TokenizerManager`] döndürür.
pub fn sorgu_yoneticisi(index: &Index) -> TokenizerManager {
    let yonetici = sema_analizorlerini_kopyala(index);
    let secimli = index
        .tokenizers()
        .get(SORGU_AD)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::secimli()));
    let esnek = index
        .tokenizers()
        .get(ESNEK_SORGU_AD)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::esnek()));
    yonetici.register(AD, secimli.clone());
    yonetici.register(SORGU_AD, secimli);
    yonetici.register(ESNEK_SORGU_AD, esnek);
    yonetici
}

/// İndeks şemasındaki diğer analizörleri koruyarak [`AD`] için ASCII / klavye hoşgörülü
/// ([`Kip::Esnek`]) sorgu analizörünü bağlayan bağımsız bir [`TokenizerManager`] döndürür.
pub fn sorgu_yoneticisi_esnek(index: &Index) -> TokenizerManager {
    let yonetici = sema_analizorlerini_kopyala(index);
    let secimli = index
        .tokenizers()
        .get(SORGU_AD)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::secimli()));
    let esnek = index
        .tokenizers()
        .get(ESNEK_SORGU_AD)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::esnek()));
    yonetici.register(AD, esnek.clone());
    yonetici.register(SORGU_AD, secimli);
    yonetici.register(ESNEK_SORGU_AD, esnek);
    yonetici
}

/// İki aşamalı kip (veya standart kip) için sorguda tek kök üreten [`QueryParser`] kurar.
pub fn sorgu_ayristirici(index: &Index, varsayilan_alanlar: Vec<Field>) -> QueryParser {
    QueryParser::new(index.schema(), varsayilan_alanlar, sorgu_yoneticisi(index))
}

/// Hem seçimli hem iki aşamalı indeksler üzerinde İngilizce klavye / ASCII sorgularını
/// (`"isiktan"`, `"kitabini"`, `"ogrencilerin"`) Türkçe köklerle eşleştiren [`QueryParser`] kurar.
pub fn sorgu_ayristirici_esnek(index: &Index, varsayilan_alanlar: Vec<Field>) -> QueryParser {
    QueryParser::new(
        index.schema(),
        varsayilan_alanlar,
        sorgu_yoneticisi_esnek(index),
    )
}

/// Yapım-koruyan gövde kipi ([`Kip::Govde`]) için bağımsız [`TokenizerManager`] döndürür.
pub fn sorgu_yoneticisi_govde(index: &Index) -> TokenizerManager {
    let yonetici = sema_analizorlerini_kopyala(index);
    let govde = index
        .tokenizers()
        .get(SORGU_AD)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::govde()));
    let esnek = index
        .tokenizers()
        .get(ESNEK_SORGU_AD)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::esnek_govde()));
    yonetici.register(AD, govde.clone());
    yonetici.register(SORGU_AD, govde);
    yonetici.register(ESNEK_SORGU_AD, esnek);
    yonetici
}

/// Yapım-koruyan ASCII hoşgörülü gövde kipi ([`Kip::EsnekGovde`]) için [`TokenizerManager`] döndürür.
pub fn sorgu_yoneticisi_govde_esnek(index: &Index) -> TokenizerManager {
    let yonetici = sema_analizorlerini_kopyala(index);
    let govde = index
        .tokenizers()
        .get(SORGU_AD)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::govde()));
    let esnek = index
        .tokenizers()
        .get(ESNEK_SORGU_AD)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::esnek_govde()));
    yonetici.register(AD, esnek.clone());
    yonetici.register(SORGU_AD, govde);
    yonetici.register(ESNEK_SORGU_AD, esnek);
    yonetici
}

/// Yapım-koruyan gövde kipi (`kaydet_govde` / `kaydet_govde_iki_asamali`) için [`QueryParser`] kurar.
pub fn sorgu_ayristirici_govde(index: &Index, varsayilan_alanlar: Vec<Field>) -> QueryParser {
    QueryParser::new(
        index.schema(),
        varsayilan_alanlar,
        sorgu_yoneticisi_govde(index),
    )
}

/// Yapım-koruyan gövde indeksleri üzerinde ASCII hoşgörülü (`"gozlugum"`, `"bakanligin"`)
/// sorguları eşleştiren [`QueryParser`] kurar.
pub fn sorgu_ayristirici_govde_esnek(index: &Index, varsayilan_alanlar: Vec<Field>) -> QueryParser {
    QueryParser::new(
        index.schema(),
        varsayilan_alanlar,
        sorgu_yoneticisi_govde_esnek(index),
    )
}

impl KokekTokenizer {
    /// Verilen paylaşımlı çözümleyici ve kiple tokenizer kurar.
    pub fn cozumleyici_ile(cozumleyici: Arc<Cozumleyici>, kip: Kip) -> Self {
        KokekTokenizer {
            cozumleyici,
            kip,
            tokenlar: Vec::new(),
        }
    }

    /// Bağlama göre belirsizliği giderilmiş tek kök üreten varsayılan tokenizer.
    pub fn secimli() -> Self {
        Self::cozumleyici_ile(paylasilan_cozumleyici(), Kip::Secimli)
    }

    /// ASCII / klavye yazım hoşgörülü tek kök üreten sorgu tokenizer'ı (`Cozumleyici::cumle_esnek`).
    pub fn esnek() -> Self {
        Self::cozumleyici_ile(paylasilan_cozumleyici(), Kip::Esnek)
    }

    /// Kelimenin olası bütün köklerini aynı pozisyonda üreten yüksek duyarlılıklı indeksleme tokenizer'ı.
    pub fn tum_kokler() -> Self {
        Self::cozumleyici_ile(paylasilan_cozumleyici(), Kip::TumKokler)
    }

    /// Bağlama göre belirsizliği giderilmiş yapım-koruyan tek gövde üreten tokenizer (`Kip::Govde`).
    pub fn govde() -> Self {
        Self::cozumleyici_ile(paylasilan_cozumleyici(), Kip::Govde)
    }

    /// ASCII / klavye yazım hoşgörülü yapım-koruyan tek gövde üreten sorgu tokenizer'ı (`Kip::EsnekGovde`).
    pub fn esnek_govde() -> Self {
        Self::cozumleyici_ile(paylasilan_cozumleyici(), Kip::EsnekGovde)
    }

    /// Kelimenin olası bütün yapım-koruyan gövdelerini aynı pozisyonda üreten indeksleme tokenizer'ı (`Kip::TumGovdeler`).
    pub fn tum_govdeler() -> Self {
        Self::cozumleyici_ile(paylasilan_cozumleyici(), Kip::TumGovdeler)
    }

    /// Tokenizer'ın çalışma kipini döndürür.
    pub fn kip(&self) -> Kip {
        self.kip
    }

    /// Kelimenin olası bütün kökleri (tekrarsız); çözülemezse sözlük dışı yedek arama kökleri
    /// (`kokek::yedek_arama_kokleri`).
    pub fn terimler(&self, kelime: &str) -> Vec<String> {
        let mut t: Vec<String> = Vec::new();
        for a in self.cozumleyici.cozumle(kelime) {
            if !t.contains(&a.kok) {
                t.push(a.kok);
            }
        }
        if t.is_empty() {
            return yedek_arama_kokleri(kelime);
        }
        t
    }

    /// Kelimenin olası bütün yapım-koruyan gövdeleri (tekrarsız); çözülemezse yedek arama kökleri.
    pub fn govdeler(&self, kelime: &str) -> Vec<String> {
        let mut t: Vec<String> = Vec::new();
        for a in self.cozumleyici.cozumle(kelime) {
            let g = a.govde();
            if !t.contains(&g) {
                t.push(g);
            }
        }
        if t.is_empty() {
            return yedek_arama_kokleri(kelime);
        }
        t
    }

    /// Tek kelimenin seçilen kökü; çözülemezse sözlük dışı yedek arama kökü (`kokek::yedek_arama_koku`).
    pub fn secilen_terim(&self, kelime: &str) -> String {
        self.cozumleyici.kok(kelime)
    }

    /// Tek kelimenin ASCII / klavye hoşgörülü seçilen kökü; çözülemezse sözlük dışı yedek arama kökü.
    pub fn esnek_terim(&self, kelime: &str) -> String {
        self.cozumleyici.kok_esnek(kelime)
    }

    /// Tek kelimenin seçilen yapım-koruyan gövdesi; çözülemezse sözlük dışı yedek arama kökü.
    pub fn secilen_govde(&self, kelime: &str) -> String {
        self.cozumleyici.govde(kelime)
    }

    /// Tek kelimenin ASCII / klavye hoşgörülü yapım-koruyan gövdesi; çözülemezse sözlük dışı yedek arama kökü.
    pub fn esnek_secilen_govde(&self, kelime: &str) -> String {
        self.cozumleyici.govde_esnek(kelime)
    }
}

fn aranacak_mi(tur: ParcaTuru) -> bool {
    matches!(tur, ParcaTuru::Kelime | ParcaTuru::Sayi)
}

impl Tokenizer for KokekTokenizer {
    type TokenStream<'a> = KokekAkis<'a>;

    fn token_stream<'a>(&'a mut self, metin: &'a str) -> KokekAkis<'a> {
        self.tokenlar.clear();
        match self.kip {
            Kip::Secimli | Kip::Esnek | Kip::Govde | Kip::EsnekGovde => {
                let cozumleyici = &self.cozumleyici;
                let esnek = matches!(self.kip, Kip::Esnek | Kip::EsnekGovde);
                let govde_kip = matches!(self.kip, Kip::Govde | Kip::EsnekGovde);
                let akis =
                    bolutleme::cumle_parcalari(metin)
                        .into_iter()
                        .flat_map(|(_, parcalar)| {
                            let ham: Vec<&str> = parcalar.iter().map(|p| p.metin).collect();
                            let secilen = if esnek {
                                cozumleyici.cumle_esnek(&ham)
                            } else {
                                cozumleyici.cumle(&ham)
                            };
                            parcalar
                                .into_iter()
                                .zip(secilen)
                                .filter(|(p, _)| aranacak_mi(p.tur))
                                .map(move |(parca, analiz)| {
                                    (
                                        parca.bas,
                                        parca.son,
                                        analiz.map_or_else(
                                            || yedek_arama_koku(parca.metin),
                                            |a| if govde_kip { a.govde() } else { a.kok },
                                        ),
                                    )
                                })
                        });
                for (pozisyon, (bas, son, terim)) in akis.enumerate() {
                    self.tokenlar.push(Token {
                        offset_from: bas,
                        offset_to: son,
                        position: pozisyon,
                        text: terim,
                        position_length: 1,
                    });
                }
            }
            Kip::TumKokler | Kip::TumGovdeler => {
                let govde_kip = self.kip == Kip::TumGovdeler;
                for (pozisyon, parca) in bolutleme::parcalar(metin)
                    .into_iter()
                    .filter(|p| aranacak_mi(p.tur))
                    .enumerate()
                {
                    let liste = if govde_kip {
                        self.govdeler(parca.metin)
                    } else {
                        self.terimler(parca.metin)
                    };
                    for terim in liste {
                        self.tokenlar.push(Token {
                            offset_from: parca.bas,
                            offset_to: parca.son,
                            position: pozisyon,
                            text: terim,
                            position_length: 1,
                        });
                    }
                }
            }
        }
        KokekAkis {
            tokenlar: &mut self.tokenlar,
            sira: None,
        }
    }
}

pub struct KokekAkis<'a> {
    tokenlar: &'a mut Vec<Token>,
    sira: Option<usize>,
}

impl TokenStream for KokekAkis<'_> {
    fn advance(&mut self) -> bool {
        let s = self.sira.map_or(0, |s| s + 1);
        self.sira = Some(s);
        s < self.tokenlar.len()
    }

    fn token(&self) -> &Token {
        &self.tokenlar[self.sira.unwrap_or(0)]
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.tokenlar[self.sira.unwrap_or(0)]
    }
}

#[cfg(test)]
mod testler {
    use tantivy::collector::DocSetCollector;
    use tantivy::schema::{
        IndexRecordOption, STORED, Schema, TextFieldIndexing, TextOptions, Value,
    };
    use tantivy::{TantivyDocument, doc};

    use super::*;

    fn akis_detay(mut t: KokekTokenizer, metin: &str) -> Vec<Token> {
        let mut a = t.token_stream(metin);
        let mut v = Vec::new();
        while a.advance() {
            v.push(a.token().clone());
        }
        v
    }

    fn belge_nolari(
        index: &Index,
        ayristirici: &QueryParser,
        sorgu: &str,
    ) -> tantivy::Result<Vec<u64>> {
        let okuyucu = index.reader()?;
        let arayici = okuyucu.searcher();
        let no = index.schema().get_field("no")?;
        let q = ayristirici
            .parse_query(sorgu)
            .expect("sorgu ayrıştırılmalı");
        let mut bulunan: Vec<u64> = arayici
            .search(&q, &DocSetCollector)?
            .into_iter()
            .map(|adres| {
                let b: TantivyDocument = arayici.doc(adres).expect("belge okunmalı");
                b.get_first(no).and_then(|v| v.as_u64()).expect("no alanı")
            })
            .collect();
        bulunan.sort_unstable();
        Ok(bulunan)
    }

    fn ornek_indeks(
        belgeler: &[&str],
        kayit_kipi: Kip,
        kayit_secenegi: IndexRecordOption,
    ) -> tantivy::Result<(Index, Field)> {
        let mut sb = Schema::builder();
        let secenek = TextOptions::default().set_stored().set_indexing_options(
            TextFieldIndexing::default()
                .set_tokenizer(AD)
                .set_index_option(kayit_secenegi),
        );
        let metin = sb.add_text_field("metin", secenek);
        let no = sb.add_u64_field("no", STORED);
        let index = Index::create_in_ram(sb.build());
        match kayit_kipi {
            Kip::Secimli | Kip::Esnek => kaydet(&index),
            Kip::TumKokler => kaydet_iki_asamali(&index),
            Kip::Govde | Kip::EsnekGovde => kaydet_govde(&index),
            Kip::TumGovdeler => kaydet_govde_iki_asamali(&index),
        }
        let mut yazar = index.writer_with_num_threads(1, 15_000_000)?;
        for (i, b) in belgeler.iter().enumerate() {
            yazar.add_document(doc!(metin => *b, no => i as u64))?;
        }
        yazar.commit()?;
        Ok((index, metin))
    }

    #[test]
    fn tum_kokler_ayni_pozisyonda() {
        let v: Vec<(String, usize)> = akis_detay(
            KokekTokenizer::tum_kokler(),
            "Kitaplarımızdan, Ankara'ya; balıkçı bal.",
        )
        .into_iter()
        .map(|t| (t.text, t.position))
        .collect();
        assert!(v.contains(&("kitap".into(), 0)), "{v:?}");
        assert!(v.contains(&("ankara".into(), 1)), "{v:?}");
        assert!(v.iter().any(|(t, p)| t == "balık" && *p == 2), "{v:?}");
        assert!(v.contains(&("bal".into(), 3)), "{v:?}");
        assert!(!v.iter().any(|(t, p)| t == "bal" && *p == 2), "{v:?}");
    }

    #[test]
    fn bolutleme_ve_bayt_konumlari() {
        let metin =
            "  \"Doğadan\" ilham aldı! 1923'te, 3,5 kg ve 5. madde; e-posta ile Ankara'ya...  ";
        let beklenen = [
            "Doğadan",
            "ilham",
            "aldı",
            "1923'te",
            "3,5",
            "kg",
            "ve",
            "5.",
            "madde",
            "e-posta",
            "ile",
            "Ankara'ya",
        ];

        for t in [KokekTokenizer::secimli(), KokekTokenizer::esnek()] {
            let tokenlar = akis_detay(t, metin);
            let yuzeyler: Vec<&str> = tokenlar
                .iter()
                .map(|tok| &metin[tok.offset_from..tok.offset_to])
                .collect();
            assert_eq!(yuzeyler, beklenen);
            for (beklenen_poz, tok) in tokenlar.iter().enumerate() {
                assert_eq!(tok.position, beklenen_poz);
            }
        }

        let tum = akis_detay(KokekTokenizer::tum_kokler(), metin);
        for tok in &tum {
            assert_eq!(
                &metin[tok.offset_from..tok.offset_to],
                beklenen[tok.position]
            );
        }
        assert_eq!(tum.last().map(|t| t.position), Some(beklenen.len() - 1));
    }

    #[test]
    fn cozulemeyen_kelime() {
        let t = KokekTokenizer::default();
        assert_eq!(t.terimler("Qwrtz'xyz"), ["qwrtz"]);
        assert_eq!(t.secilen_terim("Qwrtz'xyz"), "qwrtz");
    }

    #[test]
    fn secimli_kip_arama_ve_obek_sorgulari() -> tantivy::Result<()> {
        let belgeler = [
            "Doğadan ilham aldı.",
            "Sabah güneş erkenden doğdu.",
            "Başkan konuştu.",
            "Bakanlık açıklama yaptı.",
            "Camdan dışarı baktı.",
            "Cumhuriyet 1923'te kuruldu.",
            "Kitapları okuyamadım.",
            "Devlet bakanlığı yeni genelge yayımladı.",
            "Bakanlığı devlet denetledi.",
            "Yeni e-postalar kutuya düştü.",
            "Yarışmanın 5.'si ödül aldı.",
        ];
        let (index, metin) = ornek_indeks(
            &belgeler,
            Kip::Secimli,
            IndexRecordOption::WithFreqsAndPositions,
        )?;
        let ayristirici = QueryParser::for_index(&index, vec![metin]);

        assert_eq!(belge_nolari(&index, &ayristirici, "doğa")?, vec![0]);
        assert_eq!(belge_nolari(&index, &ayristirici, "Doğadan")?, vec![0]);
        assert_eq!(belge_nolari(&index, &ayristirici, "başkanlık")?, vec![2]);
        assert_eq!(
            belge_nolari(&index, &ayristirici, "bakanlığın")?,
            vec![3, 7, 8]
        );
        assert_eq!(belge_nolari(&index, &ayristirici, "bakmak")?, vec![4]);
        assert_eq!(belge_nolari(&index, &ayristirici, "1923")?, vec![5]);
        assert_eq!(belge_nolari(&index, &ayristirici, "kitap")?, vec![6]);
        assert_eq!(belge_nolari(&index, &ayristirici, "kitabını")?, vec![6]);
        assert_eq!(belge_nolari(&index, &ayristirici, "okumak")?, vec![6]);
        assert_eq!(
            belge_nolari(&index, &ayristirici, "\"devlet bakanlığı\"")?,
            vec![7]
        );
        assert_eq!(belge_nolari(&index, &ayristirici, "e-posta")?, vec![9]);
        assert_eq!(belge_nolari(&index, &ayristirici, "\"5. ödül\"")?, vec![10]);
        Ok(())
    }

    #[test]
    fn iki_asamali_kip_yuksek_duyarlilik() -> tantivy::Result<()> {
        let belgeler = [
            "Doğadan ilham aldı.",
            "Sabah güneş erkenden doğdu.",
            "Başkan konuştu.",
            "Bakanlık açıklama yaptı.",
            "Bakan kürsüde konuştu.",
            "Camdan dışarı baktı.",
            "Cumhuriyet 1923'te kuruldu.",
            "Kitapları okuyamadım.",
            "Devlet bakanlığı yeni genelge yayımladı.",
        ];
        let (index, metin) = ornek_indeks(
            &belgeler,
            Kip::TumKokler,
            IndexRecordOption::WithFreqsAndPositions,
        )?;
        let ayristirici = sorgu_ayristirici(&index, vec![metin]);

        assert_eq!(belge_nolari(&index, &ayristirici, "doğa")?, vec![0]);
        assert_eq!(belge_nolari(&index, &ayristirici, "başkanlık")?, vec![2]);
        assert_eq!(
            belge_nolari(&index, &ayristirici, "bakanlığın")?,
            vec![3, 8]
        );
        // İki aşamalı kipte "Bakanlık" hem "bakanlık" hem "bakan" kökleriyle indekslenir;
        // "bakan" sorgusu hem 3 hem 4 ve 8'i bulur, "Camdan dışarı baktı" (5) ile karışmaz.
        assert_eq!(belge_nolari(&index, &ayristirici, "bakan")?, vec![3, 4, 8]);
        assert_eq!(belge_nolari(&index, &ayristirici, "1923")?, vec![6]);
        assert_eq!(belge_nolari(&index, &ayristirici, "kitap")?, vec![7]);
        assert_eq!(
            belge_nolari(&index, &ayristirici, "\"devlet bakanlığı\"")?,
            vec![8]
        );
        Ok(())
    }

    #[test]
    fn esnek_ascii_sorgu_hem_secimli_hem_iki_asamali_indekste_eslesir() -> tantivy::Result<()> {
        let belgeler = [
            "Parlak ışıktan gözlerimiz kamaştı.",
            "Gönlümüzden geçen dilek gerçek oldu.",
            "Okuldaki öğrenciler sınava girdi.",
            "Yeni şirketine dün başladı.",
            "Çocuk kitabını okuyamadı.",
            "Bakanlık dün yeni açıklama yaptı.",
        ];

        for kayit_kipi in [Kip::Secimli, Kip::TumKokler] {
            let (index, metin) = ornek_indeks(
                &belgeler,
                kayit_kipi,
                IndexRecordOption::WithFreqsAndPositions,
            )?;
            let ayristirici = sorgu_ayristirici_esnek(&index, vec![metin]);

            assert_eq!(belge_nolari(&index, &ayristirici, "isiktan")?, vec![0]);
            assert_eq!(belge_nolari(&index, &ayristirici, "gonlumuzden")?, vec![1]);
            assert_eq!(belge_nolari(&index, &ayristirici, "ogrencilerin")?, vec![2]);
            assert_eq!(belge_nolari(&index, &ayristirici, "sirketine")?, vec![3]);
            assert_eq!(belge_nolari(&index, &ayristirici, "kitabini")?, vec![4]);
            assert_eq!(belge_nolari(&index, &ayristirici, "okuyamadim")?, vec![4]);
            assert_eq!(
                belge_nolari(&index, &ayristirici, "\"kitabini okuyamadim\"")?,
                vec![4]
            );
            assert_eq!(belge_nolari(&index, &ayristirici, "bakanligin")?, vec![5]);
            if kayit_kipi == Kip::TumKokler {
                assert_eq!(belge_nolari(&index, &ayristirici, "bakan")?, vec![5]);
            }
        }
        Ok(())
    }

    #[test]
    fn ozel_sozluk_ve_cozumleyici_ile_arama() -> tantivy::Result<()> {
        let mut ozel = Cozumleyici::new();
        // `Trendyol` korpus sözlüğünde zaten var (yineleme önlenir), diğer 3 kök yeni eklenir.
        let eklenen =
            ozel.sozluk_ekle("Trendyol [P:Prop]\nTogg [P:Prop]\nHepsipay [P:Prop]\nfintek\n");
        assert_eq!(eklenen, 3);
        let paylasilan = Arc::new(ozel);

        let belgeler = [
            "Trendyol'dan sipariş verdi.",
            "Togg'un bataryası yerli üretildi.",
            "Toggun menzili uzadı.",
            "Hepsipaydan iade geldi.",
            "Finteğin büyümesi hızlandı.",
        ];

        // 1. Doğrudan `KokekTokenizer::cozumleyici_ile` akışı
        let t = KokekTokenizer::cozumleyici_ile(paylasilan.clone(), Kip::Secimli);
        assert_eq!(t.secilen_terim("Trendyol'dan"), "trendyol");
        assert_eq!(t.secilen_terim("Togg'un"), "togg");
        assert_eq!(t.secilen_terim("Toggun"), "togg");
        assert_eq!(t.secilen_terim("Hepsipaydan"), "hepsipay");
        assert_eq!(t.secilen_terim("Finteğin"), "fintek");
        assert_eq!(t.esnek_terim("fintegin"), "fintek");
        let akis = akis_detay(
            KokekTokenizer::cozumleyici_ile(paylasilan.clone(), Kip::Secimli),
            "Trendyol'dan ve Togg'un",
        );
        assert_eq!(akis[0].text, "trendyol");
        assert_eq!(akis[2].text, "togg");

        // 2. Tantivy indeksi (hem tek aşamalı hem iki aşamalı + esnek sorgu)
        for iki_asamali in [false, true] {
            let mut sb = Schema::builder();
            let secenek = TextOptions::default().set_stored().set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer(AD)
                    .set_index_option(IndexRecordOption::WithFreqsAndPositions),
            );
            let metin = sb.add_text_field("metin", secenek);
            let no = sb.add_u64_field("no", STORED);
            let index = Index::create_in_ram(sb.build());
            if iki_asamali {
                kaydet_iki_asamali_ile(&index, paylasilan.clone());
            } else {
                kaydet_ile(&index, paylasilan.clone());
            }
            let mut yazar = index.writer_with_num_threads(1, 15_000_000)?;
            for (i, b) in belgeler.iter().enumerate() {
                yazar.add_document(doc!(metin => *b, no => i as u64))?;
            }
            yazar.commit()?;

            let ayristirici = sorgu_ayristirici_esnek(&index, vec![metin]);
            assert_eq!(belge_nolari(&index, &ayristirici, "trendyol")?, vec![0]);
            assert_eq!(belge_nolari(&index, &ayristirici, "togg")?, vec![1, 2]);
            assert_eq!(belge_nolari(&index, &ayristirici, "hepsipay")?, vec![3]);
            assert_eq!(belge_nolari(&index, &ayristirici, "fintek")?, vec![4]);
            assert_eq!(belge_nolari(&index, &ayristirici, "fintegin")?, vec![4]);
        }
        Ok(())
    }

    #[test]
    fn pozisyonsuz_basic_sema_cok_koklu_sorguda_cokmez() -> tantivy::Result<()> {
        let belgeler = [
            "Doğadan ilham aldı.",
            "Başkan konuştu.",
            "Bakanlık açıklama yaptı.",
            "Gözlerimiz yoruldu.",
        ];

        for kip in [
            Kip::Secimli,
            Kip::Esnek,
            Kip::TumKokler,
            Kip::Govde,
            Kip::EsnekGovde,
            Kip::TumGovdeler,
        ] {
            let (index, metin) = ornek_indeks(&belgeler, kip, IndexRecordOption::Basic)?;
            let ayristirici = match kip {
                Kip::Secimli | Kip::Govde => QueryParser::for_index(&index, vec![metin]),
                Kip::Esnek => sorgu_ayristirici_esnek(&index, vec![metin]),
                Kip::TumKokler => sorgu_ayristirici(&index, vec![metin]),
                Kip::EsnekGovde | Kip::TumGovdeler => {
                    sorgu_ayristirici_govde_esnek(&index, vec![metin])
                }
            };
            assert_eq!(belge_nolari(&index, &ayristirici, "doğa")?, vec![0]);
            if matches!(kip, Kip::Secimli | Kip::Esnek | Kip::TumKokler) {
                assert_eq!(belge_nolari(&index, &ayristirici, "başkanlık")?, vec![1]);
            } else {
                assert_eq!(
                    belge_nolari(&index, &ayristirici, "başkanlık")?,
                    Vec::<u64>::new()
                );
                assert_eq!(belge_nolari(&index, &ayristirici, "başkanlarda")?, vec![1]);
            }
            assert_eq!(belge_nolari(&index, &ayristirici, "bakanlık")?, vec![2]);
            assert_eq!(belge_nolari(&index, &ayristirici, "gözler")?, vec![3]);
            if matches!(kip, Kip::Esnek | Kip::EsnekGovde | Kip::TumGovdeler) {
                assert_eq!(belge_nolari(&index, &ayristirici, "dogadan")?, vec![0]);
                assert_eq!(belge_nolari(&index, &ayristirici, "gozlerimiz")?, vec![3]);
            }
        }
        Ok(())
    }

    #[test]
    fn sorgu_yoneticisi_ozel_alan_analizorunu_korur() -> tantivy::Result<()> {
        use tantivy::tokenizer::{LowerCaser, SimpleTokenizer};

        let mut sb = Schema::builder();
        let tr_secenek = TextOptions::default().set_indexing_options(
            TextFieldIndexing::default()
                .set_tokenizer(AD)
                .set_index_option(IndexRecordOption::WithFreqsAndPositions),
        );
        let ozel_secenek = TextOptions::default().set_indexing_options(
            TextFieldIndexing::default()
                .set_tokenizer("ozel_basit")
                .set_index_option(IndexRecordOption::WithFreqsAndPositions),
        );
        let tr = sb.add_text_field("tr", tr_secenek);
        let ozel = sb.add_text_field("ozel", ozel_secenek);
        let no = sb.add_u64_field("no", STORED);
        let index = Index::create_in_ram(sb.build());
        index.tokenizers().register(
            "ozel_basit",
            TextAnalyzer::builder(SimpleTokenizer::default())
                .filter(LowerCaser)
                .build(),
        );
        kaydet_iki_asamali(&index);

        let mut yazar = index.writer_with_num_threads(1, 15_000_000)?;
        yazar.add_document(doc!(tr => "Doğadan ilham aldı.", ozel => "Merkez-1", no => 1u64))?;
        yazar.commit()?;

        let ayristirici = sorgu_ayristirici(&index, vec![tr, ozel]);
        assert_eq!(belge_nolari(&index, &ayristirici, "doğa")?, vec![1]);
        assert_eq!(belge_nolari(&index, &ayristirici, "ozel:merkez")?, vec![1]);
        Ok(())
    }

    #[test]
    fn kesmesiz_sozluk_disi_yedek_kokler_ve_bozulmama() -> tantivy::Result<()> {
        let secimli = KokekTokenizer::secimli();
        let esnek = KokekTokenizer::esnek();
        let tum = KokekTokenizer::tum_kokler();

        // Yüksek kesinlikli kesmesiz OOV isim çekim soyma:
        for (girdi, beklenen) in [
            ("Dockerdan", "docker"),
            ("podcastleri", "podcast"),
            ("finteklerin", "fintek"),
        ] {
            assert_eq!(secimli.secilen_terim(girdi), beklenen, "{girdi}");
            assert_eq!(esnek.esnek_terim(girdi), beklenen, "{girdi}");
        }

        // Kısa saf ASCII sonekli yalın teknik terimler seçimli/esnek kipte bozulmaz;
        // iki aşamalı kipte de tam gövde ilk terim olarak korunur:
        for yalin in ["claude", "vscode", "sqlite", "kotlin"] {
            assert_eq!(secimli.secilen_terim(yalin), yalin, "{yalin}");
            assert_eq!(esnek.esnek_terim(yalin), yalin, "{yalin}");
            assert_eq!(tum.terimler(yalin)[0], yalin, "{yalin}");
        }

        // İki aşamalı kipte kısa ekli OOV kelimeler aynı pozisyonda birden çok aday üretir:
        let togg_terimler = tum.terimler("Toggun");
        assert!(
            togg_terimler.contains(&"toggun".to_string()),
            "{togg_terimler:?}"
        );
        assert!(
            togg_terimler.contains(&"togg".to_string()),
            "{togg_terimler:?}"
        );

        let kotlin_terimler = tum.terimler("Kotlinde");
        assert!(
            kotlin_terimler.contains(&"kotlinde".to_string()),
            "{kotlin_terimler:?}"
        );
        assert!(
            kotlin_terimler.contains(&"kotlin".to_string()),
            "{kotlin_terimler:?}"
        );

        let akis = akis_detay(KokekTokenizer::tum_kokler(), "Toggun Kotlinde");
        assert!(
            akis.iter().any(|t| t.text == "togg" && t.position == 0),
            "{akis:?}"
        );
        assert!(
            akis.iter().any(|t| t.text == "toggun" && t.position == 0),
            "{akis:?}"
        );
        assert!(
            akis.iter().any(|t| t.text == "kotlin" && t.position == 1),
            "{akis:?}"
        );
        assert!(
            akis.iter().any(|t| t.text == "kotlinde" && t.position == 1),
            "{akis:?}"
        );

        // Özel sözlük eklemeden gerçek Tantivy araması:
        let belgeler = [
            "Dockerdan konteyner imajı indirdik.",
            "Sabah yürüyüşünde podcastleri dinledik.",
            "Yerli finteklerin büyümesi hızlandı.",
            "Toggun menzili uzadı.",
            "Kotlinde mikroservis yazdık.",
            "Claude, vscode ve sqlite kuruldu.",
        ];

        let (secimli_index, secimli_alan) = ornek_indeks(
            &belgeler,
            Kip::Secimli,
            IndexRecordOption::WithFreqsAndPositions,
        )?;
        let secimli_esnek = sorgu_ayristirici_esnek(&secimli_index, vec![secimli_alan]);
        assert_eq!(
            belge_nolari(&secimli_index, &secimli_esnek, "docker")?,
            vec![0]
        );
        assert_eq!(
            belge_nolari(&secimli_index, &secimli_esnek, "podcast")?,
            vec![1]
        );
        assert_eq!(
            belge_nolari(&secimli_index, &secimli_esnek, "fintek")?,
            vec![2]
        );
        assert_eq!(
            belge_nolari(&secimli_index, &secimli_esnek, "claude")?,
            vec![5]
        );
        assert_eq!(
            belge_nolari(&secimli_index, &secimli_esnek, "vscode")?,
            vec![5]
        );
        assert_eq!(
            belge_nolari(&secimli_index, &secimli_esnek, "sqlite")?,
            vec![5]
        );

        let (tum_index, tum_alan) = ornek_indeks(
            &belgeler,
            Kip::TumKokler,
            IndexRecordOption::WithFreqsAndPositions,
        )?;
        let tum_esnek = sorgu_ayristirici_esnek(&tum_index, vec![tum_alan]);
        assert_eq!(belge_nolari(&tum_index, &tum_esnek, "docker")?, vec![0]);
        assert_eq!(belge_nolari(&tum_index, &tum_esnek, "podcast")?, vec![1]);
        assert_eq!(belge_nolari(&tum_index, &tum_esnek, "fintek")?, vec![2]);
        assert_eq!(belge_nolari(&tum_index, &tum_esnek, "togg")?, vec![3]);
        assert_eq!(belge_nolari(&tum_index, &tum_esnek, "kotlin")?, vec![4]);
        assert_eq!(belge_nolari(&tum_index, &tum_esnek, "claude")?, vec![5]);
        assert_eq!(belge_nolari(&tum_index, &tum_esnek, "vscode")?, vec![5]);
        assert_eq!(belge_nolari(&tum_index, &tum_esnek, "sqlite")?, vec![5]);
        Ok(())
    }

    #[test]
    fn cok_kelimeli_ascii_esnek_sorgu_yuzey_baglami() -> tantivy::Result<()> {
        let belgeler = [
            "Yeni gözlük aldı.",
            "Parlak ışıktan gözlerimiz kamaştı.",
            "Okuldaki öğrenciler sınava girdi.",
        ];

        for kayit_kipi in [Kip::Secimli, Kip::TumKokler] {
            let (index, metin) = ornek_indeks(
                &belgeler,
                kayit_kipi,
                IndexRecordOption::WithFreqsAndPositions,
            )?;
            let mut ayristirici = sorgu_ayristirici_esnek(&index, vec![metin]);
            assert_eq!(belge_nolari(&index, &ayristirici, "yeni gozluk")?, vec![0]);
            assert_eq!(
                belge_nolari(&index, &ayristirici, "\"yeni gozluk\"")?,
                vec![0]
            );

            ayristirici.set_conjunction_by_default();
            assert_eq!(belge_nolari(&index, &ayristirici, "yeni gozluk")?, vec![0]);
        }
        Ok(())
    }

    #[test]
    fn yapim_koruyan_govde_arama_ve_esnek_sorgu() -> tantivy::Result<()> {
        let belgeler = [
            "Gözlüğümü ve kulaklığımı masaya bıraktım.",
            "Parlak ışıktan gözlerimiz kamaştı.",
            "Bakanlıktan yeni açıklama yapıldı.",
            "Pencereden dışarı bakan çocuk gülümsedi.",
            "Türkiye'den okuyucularımıza teşekkürler.",
        ];

        for kayit_kipi in [Kip::Govde, Kip::TumGovdeler] {
            let (index, metin) = ornek_indeks(
                &belgeler,
                kayit_kipi,
                IndexRecordOption::WithFreqsAndPositions,
            )?;
            let ayristirici = sorgu_ayristirici_govde(&index, vec![metin]);
            let esnek = sorgu_ayristirici_govde_esnek(&index, vec![metin]);

            assert_eq!(belge_nolari(&index, &ayristirici, "gözlükler")?, vec![0]);
            assert_eq!(belge_nolari(&index, &ayristirici, "göz")?, vec![1]);
            assert_eq!(belge_nolari(&index, &ayristirici, "bakanlığın")?, vec![2]);
            assert_eq!(belge_nolari(&index, &ayristirici, "okuyucular")?, vec![4]);

            assert_eq!(belge_nolari(&index, &esnek, "gozlugum")?, vec![0]);
            assert_eq!(belge_nolari(&index, &esnek, "kulakligim")?, vec![0]);
            assert_eq!(belge_nolari(&index, &esnek, "bakanligin")?, vec![2]);
            assert_eq!(belge_nolari(&index, &esnek, "Turkiyeden")?, vec![4]);
            assert_eq!(belge_nolari(&index, &esnek, "turkiyeden")?, vec![4]);

            let (q, _) = esnek.parse_query_lenient("Turkiye'den");
            let okuyucu = index.reader()?;
            let arayici = okuyucu.searcher();
            assert_eq!(arayici.search(&q, &DocSetCollector)?.len(), 1);
        }

        let tokenlar: Vec<String> = akis_detay(
            KokekTokenizer::esnek_govde(),
            "Turkiye'den bakanligin gozlugum",
        )
        .into_iter()
        .map(|t| t.text)
        .collect();
        assert_eq!(tokenlar, vec!["türkiye", "bakanlık", "gözlük"]);
        Ok(())
    }
}
