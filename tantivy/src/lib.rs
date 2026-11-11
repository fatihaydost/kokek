//! Tantivy 0.27 için Türkçe morfolojik tokenizer (`kokek`).
//!
//! İki çalışma kipi sunar:
//! 1. **Seçimli tek kök kipi (varsayılan — [`KokekTokenizer::secimli`], [`kaydet`]):**
//!    Metni `kokek::bolutleme` ile cümle ve kelimelere ayırır, `Cozumleyici::cumle` ile bağlama
//!    göre belirsizliği giderilmiş **tek** sözlük kökü üretir. Tantivy `QueryParser::for_index`
//!    çoklu terimi `PhraseQuery` (`AND`) yaptığı için hem tek terimli ve öbek sorgularda hem de
//!    pozisyonsuz (`IndexRecordOption::Basic`) şemalarda kutudan çıktığı gibi çalışır.
//! 2. **İki aşamalı yüksek duyarlılık kipi ([`KokekTokenizer::tum_kokler`] + [`KokekTokenizer::secimli`],
//!    [`kaydet_iki_asamali`] + [`sorgu_ayristirici`]):**
//!    İndekslemede kelimenin olası bütün köklerini aynı pozisyonda yazar, sorguda ise tek kök
//!    üreten [`SORGU_AD`] analizörünü kullanır.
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
use kokek::{Cozumleyici, ses};
use tantivy::Index;
use tantivy::query::QueryParser;
use tantivy::schema::{Field, FieldType};
use tantivy::tokenizer::{TextAnalyzer, Token, TokenStream, Tokenizer, TokenizerManager};

/// Şemada `.set_tokenizer(kokek_tantivy::AD)` ile verilecek varsayılan analizör adı.
pub const AD: &str = "kokek";

/// İki aşamalı kipte sorgu çözümlemesi için kullanılan tek köklü analizör adı.
pub const SORGU_AD: &str = "kokek_sorgu";

static PAYLASILAN: OnceLock<Arc<Cozumleyici>> = OnceLock::new();

fn paylasilan_cozumleyici() -> Arc<Cozumleyici> {
    PAYLASILAN
        .get_or_init(|| Arc::new(Cozumleyici::new()))
        .clone()
}

/// Kök üretme kipi.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kip {
    /// Cümle bağlamına göre belirsizliği giderilmiş tek kök (`Cozumleyici::cumle`).
    #[default]
    Secimli,
    /// Kelimenin olası bütün kökleri aynı pozisyonda (`Cozumleyici::cozumle`).
    TumKokler,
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

/// Seçimli (tek köklü) tokenizer'ı [`AD`] ve [`SORGU_AD`] adlarıyla indekse kaydeder.
///
/// Standart tek aşamalı kiptir: `QueryParser::for_index(&index, ...)` ile doğrudan kullanılır.
pub fn kaydet(index: &Index) {
    let secimli = TextAnalyzer::from(KokekTokenizer::secimli());
    index.tokenizers().register(AD, secimli.clone());
    index.tokenizers().register(SORGU_AD, secimli);
}

/// İki aşamalı (yüksek duyarlılık) kip: indekse [`AD`] adıyla tüm kökleri üreten analizörü,
/// [`SORGU_AD`] adıyla seçimli (tek köklü) analizörü kaydeder.
///
/// Tantivy `QueryParser` şemadaki alan analizör adını (`AD`) aradığı için sorgu tarafında
/// [`sorgu_ayristirici`] (veya [`sorgu_yoneticisi`]) kullanılmalıdır.
pub fn kaydet_iki_asamali(index: &Index) {
    index
        .tokenizers()
        .register(AD, TextAnalyzer::from(KokekTokenizer::tum_kokler()));
    index
        .tokenizers()
        .register(SORGU_AD, TextAnalyzer::from(KokekTokenizer::secimli()));
}

/// İndeks şemasındaki diğer analizörleri koruyarak [`AD`] ve [`SORGU_AD`] için seçimli (tek köklü)
/// analizörü bağlayan bağımsız bir [`TokenizerManager`] döndürür.
pub fn sorgu_yoneticisi(index: &Index) -> TokenizerManager {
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
            && let Some(t) = index.tokenizers().get(ad)
        {
            yonetici.register(ad, t);
        }
    }
    let secimli = index
        .tokenizers()
        .get(SORGU_AD)
        .unwrap_or_else(|| TextAnalyzer::from(KokekTokenizer::secimli()));
    yonetici.register(AD, secimli.clone());
    yonetici.register(SORGU_AD, secimli);
    yonetici
}

/// İki aşamalı kip (veya standart kip) için sorguda tek kök üreten [`QueryParser`] kurar.
pub fn sorgu_ayristirici(index: &Index, varsayilan_alanlar: Vec<Field>) -> QueryParser {
    QueryParser::new(index.schema(), varsayilan_alanlar, sorgu_yoneticisi(index))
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

    /// Kelimenin olası bütün köklerini aynı pozisyonda üreten yüksek duyarlılıklı indeksleme tokenizer'ı.
    pub fn tum_kokler() -> Self {
        Self::cozumleyici_ile(paylasilan_cozumleyici(), Kip::TumKokler)
    }

    /// Tokenizer'ın çalışma kipini döndürür.
    pub fn kip(&self) -> Kip {
        self.kip
    }

    /// Kelimenin olası bütün kökleri (tekrarsız); çözülemezse kesme öncesi küçültülmüş şapkasız gövde.
    pub fn terimler(&self, kelime: &str) -> Vec<String> {
        let mut t: Vec<String> = Vec::new();
        for a in self.cozumleyici.cozumle(kelime) {
            if !t.contains(&a.kok) {
                t.push(a.kok);
            }
        }
        if t.is_empty() {
            t.push(yedek_terim(kelime));
        }
        t
    }

    /// Tek kelimenin seçilen kökü; çözülemezse kesme öncesi küçültülmüş şapkasız gövde.
    pub fn secilen_terim(&self, kelime: &str) -> String {
        self.cozumleyici
            .cumle(&[kelime])
            .into_iter()
            .next()
            .flatten()
            .map_or_else(|| yedek_terim(kelime), |a| a.kok)
    }
}

fn kesme_mi(c: char) -> bool {
    matches!(c, '\'' | '’')
}

fn aranacak_mi(tur: ParcaTuru) -> bool {
    matches!(tur, ParcaTuru::Kelime | ParcaTuru::Sayi)
}

/// Çözülemeyen kelimede kesmeden sonrası ek sayılır (`Xyz'den` → `xyz`), şapka kaldırılır.
fn yedek_terim(kelime: &str) -> String {
    let govde = kelime.split(kesme_mi).next().unwrap_or(kelime);
    ses::sapkasiz(&ses::kucult(govde))
}

impl Tokenizer for KokekTokenizer {
    type TokenStream<'a> = KokekAkis<'a>;

    fn token_stream<'a>(&'a mut self, metin: &'a str) -> KokekAkis<'a> {
        self.tokenlar.clear();
        match self.kip {
            Kip::Secimli => {
                let cozumleyici = &self.cozumleyici;
                let akis = bolutleme::cumleler(metin).into_iter().flat_map(|cumle| {
                    let taban = cumle.as_ptr() as usize - metin.as_ptr() as usize;
                    let parcalar = bolutleme::parcalar(cumle);
                    let ham: Vec<&str> = parcalar.iter().map(|p| p.metin).collect();
                    let secilen = cozumleyici.cumle(&ham);
                    parcalar
                        .into_iter()
                        .zip(secilen)
                        .filter(|(p, _)| aranacak_mi(p.tur))
                        .map(move |(parca, analiz)| {
                            (
                                taban + parca.bas,
                                taban + parca.son,
                                analiz.map_or_else(|| yedek_terim(parca.metin), |a| a.kok),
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
            Kip::TumKokler => {
                for (pozisyon, parca) in bolutleme::parcalar(metin)
                    .into_iter()
                    .filter(|p| aranacak_mi(p.tur))
                    .enumerate()
                {
                    for terim in self.terimler(parca.metin) {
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
            Kip::Secimli => kaydet(&index),
            Kip::TumKokler => kaydet_iki_asamali(&index),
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
        let metin = "  \"Doğadan\" ilham aldı! 1923'te, 3,5 kg ve 5. madde; e-posta ile Ankara'ya...  ";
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

        let secimli = akis_detay(KokekTokenizer::secimli(), metin);
        let yuzeyler: Vec<&str> = secimli
            .iter()
            .map(|t| &metin[t.offset_from..t.offset_to])
            .collect();
        assert_eq!(yuzeyler, beklenen);
        for (beklenen_poz, tok) in secimli.iter().enumerate() {
            assert_eq!(tok.position, beklenen_poz);
        }

        let tum = akis_detay(KokekTokenizer::tum_kokler(), metin);
        for tok in &tum {
            assert_eq!(&metin[tok.offset_from..tok.offset_to], beklenen[tok.position]);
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
        ];
        let (index, metin) =
            ornek_indeks(&belgeler, Kip::Secimli, IndexRecordOption::WithFreqsAndPositions)?;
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
        let (index, metin) =
            ornek_indeks(&belgeler, Kip::TumKokler, IndexRecordOption::WithFreqsAndPositions)?;
        let ayristirici = sorgu_ayristirici(&index, vec![metin]);

        assert_eq!(belge_nolari(&index, &ayristirici, "doğa")?, vec![0]);
        assert_eq!(belge_nolari(&index, &ayristirici, "başkanlık")?, vec![2]);
        assert_eq!(
            belge_nolari(&index, &ayristirici, "bakanlığın")?,
            vec![3, 8]
        );
        // İki aşamalı kipte "Bakanlık" hem "bakanlık" hem "bakan" kökleriyle indekslenir;
        // "bakan" sorgusu hem 3 hem 4 ve 8'i bulur, "Camdan dışarı baktı" (5) ile karışmaz.
        assert_eq!(
            belge_nolari(&index, &ayristirici, "bakan")?,
            vec![3, 4, 8]
        );
        assert_eq!(belge_nolari(&index, &ayristirici, "1923")?, vec![6]);
        assert_eq!(belge_nolari(&index, &ayristirici, "kitap")?, vec![7]);
        assert_eq!(
            belge_nolari(&index, &ayristirici, "\"devlet bakanlığı\"")?,
            vec![8]
        );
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

        for kip in [Kip::Secimli, Kip::TumKokler] {
            let (index, metin) = ornek_indeks(&belgeler, kip, IndexRecordOption::Basic)?;
            let ayristirici = match kip {
                Kip::Secimli => QueryParser::for_index(&index, vec![metin]),
                Kip::TumKokler => sorgu_ayristirici(&index, vec![metin]),
            };
            assert_eq!(belge_nolari(&index, &ayristirici, "doğa")?, vec![0]);
            assert_eq!(belge_nolari(&index, &ayristirici, "başkanlık")?, vec![1]);
            assert_eq!(belge_nolari(&index, &ayristirici, "bakanlık")?, vec![2]);
            assert_eq!(belge_nolari(&index, &ayristirici, "gözler")?, vec![3]);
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
}
