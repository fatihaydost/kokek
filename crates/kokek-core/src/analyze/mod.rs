//! Morphological analyzer orchestration (`Cozumleyici`), caching, search, stemming, and fallbacks.

pub mod cache;
pub mod fallback;
pub mod flexible;
pub(crate) mod policy;
pub(crate) mod search;
pub mod stem;

pub use crate::automaton::{Analiz, Ek};
pub use fallback::{yedek_arama_kokleri, yedek_arama_koku};

#[cfg(feature = "ud")]
use std::borrow::Cow;

use crate::disambig::{Cumle, secim_modeli};
use crate::lexicon::Sozluk;
use crate::tokenize::{ParcaTuru, cumle_parcalari};
#[cfg(feature = "ud")]
use crate::ud::Okuma;
use crate::ud::lemma_adaylari;

use flexible::DELTA_ASCII;
use policy::{AsciiPolicy, ExactPolicy};
use search::{AZAMI_KELIME_BAYT, analyze_uncached};

pub struct Cozumleyici {
    pub(crate) sozluk: Sozluk,
    sozluk_surumu: u64,
}

impl Default for Cozumleyici {
    fn default() -> Self {
        Self::new()
    }
}

impl Cozumleyici {
    pub fn new() -> Self {
        Cozumleyici {
            sozluk: Sozluk::yukle(),
            sozluk_surumu: 1,
        }
    }

    /// Zemberek `.dict` biçimindeki kullanıcı satırlarını (`"Trendyol [P:Prop]"`, `"fintek"`,
    /// `"logla [P:Verb]"`) çalışma zamanında sözlüğe ekler; yeni eklenen kök sayısını verir.
    pub fn sozluk_ekle(&mut self, satirlar: &str) -> usize {
        let eklenen = self.sozluk.ekle(satirlar);
        if eklenen > 0 {
            self.sozluk_surumu = cache::next_lexicon_version();
        }
        eklenen
    }

    #[cfg(feature = "ud")]
    #[inline]
    fn ek_sozluk_turleri(&self) -> Option<&crate::lexicon::HizliMap<u64, u32>> {
        (!self.sozluk.ek_kok_turleri.is_empty()).then_some(&self.sozluk.ek_kok_turleri)
    }

    /// Cümledeki her kelimenin en olası çözümlemesi (Exact Viterbi dizi çözümlemesi; çözülemeyen
    /// kelime `None`). Model TrMor2018'den eğitilmiş yapısal perceptrondur (`secim` modülü).
    pub fn cumle(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.cozumle(w)).collect();
        let c = Cumle::new(kelimeler);
        let secilen = secim_modeli().sec(&c, &adaylar);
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
        let secilen = secim_modeli().sec_acgozlu(&c, &adaylar);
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
            let secilen = secim_modeli().sec(&c, &adaylar);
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
    /// Model UD BOUN/Kenet/Penn eğitim bölümlerinden eğitilmiştir (`data/lemma.bin`, CC BY-SA 4.0).
    #[cfg(feature = "ud")]
    pub fn cumle_lemma(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.lemma_adaylari(w)).collect();
        crate::ud::lemma::cumle_lemma(kelimeler, adaylar, self.ek_sozluk_turleri())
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
        crate::ud::upos::cumle_tam_sec(kelimeler, adaylar, self.ek_sozluk_turleri())
    }

    /// ASCII/klavye katlamalı metin için Türkçe yüzey bağlamı onarılmış tam cümle çözümlemesi:
    /// kök (`analiz`), UD tarzı `lemma` ve `upos` birlikte döner.
    #[cfg(feature = "ud")]
    pub fn cumle_tam_esnek(&self, kelimeler: &[&str]) -> Vec<Okuma> {
        let (adaylar, yuzeyler, ascii_onarildi, ks) = self.esnek_cumle_coz(kelimeler, DELTA_ASCII);
        let uyumlu_adaylar: Vec<Vec<Analiz>> = (0..kelimeler.len())
            .map(|i| {
                if !ascii_onarildi[i] {
                    adaylar[i].clone()
                } else {
                    let hedef = yuzeyler[i].as_ref();
                    adaylar[i]
                        .iter()
                        .filter(|a| {
                            crate::normalize::analiz_yuzeyi(&self.sozluk, kelimeler[i], a) == hedef
                        })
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
            self.ek_sozluk_turleri(),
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

    pub fn kok_sayisi(&self) -> usize {
        self.sozluk.kokler.len()
    }

    /// Kelimenin olası bütün çözümlemeleri; çözülemezse boş.
    pub fn cozumle(&self, kelime: &str) -> Vec<Analiz> {
        if kelime.len() > AZAMI_KELIME_BAYT {
            return Vec::new();
        }
        cache::lookup_or_compute(self.sozluk_surumu, kelime, || {
            analyze_uncached::<ExactPolicy>(&self.sozluk, kelime)
        })
    }

    /// Türkçe harflerin ASCII karşılıklarıyla yazıldığı girdileri (`"isiktan"`, `"gonlumuzden"`,
    /// `"kitabini"`) $2^k$ dallanma yapmadan `ascii_govdeler` tablosu ve morfotaktik ünlü/ünsüz
    /// uyumu doğrulamasıyla çözümler.
    pub fn cozumle_ascii(&self, kelime: &str) -> Vec<Analiz> {
        if kelime.len() > AZAMI_KELIME_BAYT {
            return Vec::new();
        }
        analyze_uncached::<AsciiPolicy>(&self.sozluk, kelime)
    }
}

#[cfg(test)]
mod testler {
    use super::fallback::YEDEK_ARAMA_EKLERI;
    use super::*;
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
            adaylardan_yuzey(&c.sozluk, "Turkiye'den", &c.cozumle_ascii("Turkiye'den")).as_ref(),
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
}
