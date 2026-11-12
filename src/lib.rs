//! kokek: Türkçe morfolojik çözümleyici.
//!
//! `kitaplarımızdan` → `kitap+lar+ımız+dan`. Sözlük ve ek kuralları Zemberek-NLP'den
//! (Apache-2.0) uyarlanmıştır; bkz. `NOTICE`.

pub mod bolutleme;
pub mod morfotaktik;
pub mod secim;
pub mod ses;
pub mod sozluk;

use std::borrow::Cow;

use morfotaktik::{Durum, Gecmis, I_ADJ, baslangic, bitebilir, ek_biti, gecisler, turetme_mi};
use ses::{Baglam, eslestir, unlu_mu};
use sozluk::{Govde, Kok, Sozluk, Tur};

/// Tek köklü arama için yüksek kesinlikli Türkçe isim çekim eki zincirleri (en uzundan en kısaya).
const YEDEK_ARAMA_EKLERI: &[&str] = &[
    "ndakilerden",
    "ndekilerden",
    "larımızdan",
    "lerimizden",
    "larınızdan",
    "lerinizden",
    "dakilerden",
    "dekilerden",
    "takilerden",
    "tekilerden",
    "ndakilerin",
    "ndekilerin",
    "larımızda",
    "lerimizde",
    "larınızda",
    "lerinizde",
    "larımızın",
    "lerimizin",
    "larınızın",
    "lerinizin",
    "larımızla",
    "lerimizle",
    "larınızla",
    "lerinizle",
    "dakilerin",
    "dekilerin",
    "takilerin",
    "tekilerin",
    "ndakileri",
    "ndekileri",
    "larımızı",
    "lerimizi",
    "larınızı",
    "lerinizi",
    "dakileri",
    "dekileri",
    "takileri",
    "tekileri",
    "ndakiler",
    "ndekiler",
    "larından",
    "lerinden",
    "larımız",
    "lerimiz",
    "larınız",
    "leriniz",
    "dakiler",
    "dekiler",
    "takiler",
    "tekiler",
    "larında",
    "lerinde",
    "larının",
    "lerinin",
    "larıyla",
    "leriyle",
    "ımızdan",
    "imizden",
    "umuzdan",
    "ümüzden",
    "ınızdan",
    "inizden",
    "unuzdan",
    "ünüzden",
    "lardan",
    "lerden",
    "larını",
    "lerini",
    "larına",
    "lerine",
    "ımızda",
    "imizde",
    "umuzda",
    "ümüzde",
    "ınızda",
    "inizde",
    "unuzda",
    "ünüzde",
    "ımızın",
    "imizin",
    "umuzun",
    "ümüzün",
    "ınızın",
    "inizin",
    "unuzun",
    "ünüzün",
    "larda",
    "lerde",
    "ların",
    "lerin",
    "larla",
    "lerle",
    "ımızı",
    "imizi",
    "umuzu",
    "ümüzü",
    "ınızı",
    "inizi",
    "unuzu",
    "ünüzü",
    "ndaki",
    "ndeki",
    "ları",
    "leri",
    "lara",
    "lere",
    "daki",
    "deki",
    "taki",
    "teki",
    "ndan",
    "nden",
    "ımız",
    "imiz",
    "umuz",
    "ümüz",
    "ınız",
    "iniz",
    "unuz",
    "ünüz",
    "dan",
    "den",
    "tan",
    "ten",
    "nın",
    "nin",
    "nun",
    "nün",
    "yla",
    "yle",
    "lar",
    "ler",
    "ın",
    "ün",
    "yı",
    "yü",
    "ı",
    "ü",
];

/// İki aşamalı (`tum_kokler`) arama indekslemesinde ek olarak soyulan 2–3 harfli çekim sonekleri.
const YEDEK_COKLU_EKLER: &[&str] = &[
    "da", "de", "ta", "te", "nda", "nde", "ın", "in", "un", "ün", "ya", "ye", "yı", "yi", "yu",
    "yü", "na", "ne", "nı", "ni", "nu", "nü",
];

fn yedek_govde_gecerli_mi(govde: &str) -> bool {
    govde.chars().count() >= 4 && govde.chars().any(unlu_mu)
}

/// Tek köklü (`secimli`) arama kipi için sözlük dışı yedek kök.
///
/// Kesme işareti (`'` veya `’`) varsa kesmeden önceki gövdeyi küçültüp şapkasız döndürür
/// (`"Docker'dan"` → `"docker"`); boşsa tüm kelimeyi küçültüp döndürür. Kesme yoksa kalan gövde
/// en az 4 harf ve en az 1 ünlü içermek şartıyla yalnız yüksek kesinlikli Türkçe isim çekim eki
/// zincirlerini tek seferde soyar; kısa saf ASCII soneklere (`-de`, `-te`, `-in`, `-la` vb.) dokunmaz.
pub fn yedek_arama_koku(kelime: &str) -> String {
    let kucuk = ses::sapkasiz(&ses::kucult(kelime));
    if let Some((on, _)) = kucuk.split_once(kesme_mi) {
        return if on.is_empty() {
            kucuk
        } else {
            on.to_string()
        };
    }
    for &ek in YEDEK_ARAMA_EKLERI {
        if let Some(govde) = kucuk.strip_suffix(ek)
            && yedek_govde_gecerli_mi(govde)
        {
            return govde.to_string();
        }
    }
    kucuk
}

/// İki aşamalı (`tum_kokler`) arama indekslemesi için tekrarsız sözlük dışı kök listesi.
pub fn yedek_arama_kokleri(kelime: &str) -> Vec<String> {
    if kelime.chars().any(kesme_mi) {
        return vec![yedek_arama_koku(kelime)];
    }
    let kucuk = ses::sapkasiz(&ses::kucult(kelime));
    let mut kokler = vec![kucuk.clone()];
    let tekil = yedek_arama_koku(kelime);
    if !kokler.contains(&tekil) {
        kokler.push(tekil);
    }
    for &ek in YEDEK_COKLU_EKLER {
        if let Some(govde) = kucuk.strip_suffix(ek)
            && yedek_govde_gecerli_mi(govde)
            && !kokler.iter().any(|k| k == govde)
        {
            kokler.push(govde.to_string());
        }
    }
    kokler
}

fn turkce_buyut_harf(c: char) -> char {
    match c {
        'i' => 'İ',
        'ı' => 'I',
        'ç' => 'Ç',
        'ğ' => 'Ğ',
        'ö' => 'Ö',
        'ş' => 'Ş',
        'ü' => 'Ü',
        c => c.to_ascii_uppercase(),
    }
}

/// Çözümlenecek tek kelimenin azami UTF-8 bayt uzunluğu.
const AZAMI_KELIME_BAYT: usize = 256;
/// Bir kelimede kabul edilen azami ek zinciri derinliği.
const AZAMI_EK_DERINLIGI: usize = 32;

/// Bir ekin kimliği (Zemberek adlarıyla) ve yüzeydeki biçimi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ek {
    pub kimlik: &'static str,
    pub yuzey: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analiz {
    /// Şapkasız kök, bölütlemede yazılır (kağıt).
    pub kok: String,
    /// Sözlükteki yazım (kâğıt).
    pub lemma: String,
    pub tur: Tur,
    pub ekler: Vec<Ek>,
}

impl Analiz {
    /// `kitap+lar+ımız+dan` biçimi.
    pub fn bolutleme(&self) -> String {
        let mut s = self.kok.clone();
        for e in &self.ekler {
            s.push('+');
            s.push_str(&e.yuzey);
        }
        s
    }

    /// Kök türünden başlayıp yapım eklerini izleyerek kelimenin türemiş son sözcük türünü verir.
    pub fn son_tur(&self) -> Tur {
        self.ekler
            .iter()
            .fold(self.tur, |tur, e| ek_son_turu(tur, e.kimlik))
    }
}

/// Yapım ekinin ürettiği sözcük türü; çekim eklerinde mevcut türü korur.
fn ek_son_turu(tur: Tur, kimlik: &str) -> Tur {
    match kimlik {
        "Become" | "Acquire" | "Caus" | "Pass" | "Able" | "Unable" | "EverSince" | "Repeat"
        | "Almost" | "Hastily" | "Stay" | "Start" => Tur::Fiil,
        "Ness" | "Dim" | "Inf1" | "Inf2" | "Inf3" | "ActOf" | "NotState" => Tur::Isim,
        "With" | "Without" | "Rel" | "Related" | "FitFor" | "JustLike" | "Agt" | "FeelLike"
        | "PastPart" | "FutPart" | "NarrPart" | "PresPart" | "AorPart" => Tur::Sifat,
        "Ly"
        | "AsIf"
        | "While"
        | "When"
        | "SinceDoingSo"
        | "ByDoingSo"
        | "Adamantly"
        | "AfterDoingSo"
        | "WithoutBeingAbleToHaveDoneSo"
        | "AsLongAs"
        | "WithoutHavingDoneSo" => Tur::Zarf,
        _ => tur,
    }
}

/// Gömülü seçim modeli, ilk kullanımda yüklenir.
fn secim_modeli() -> &'static secim::Model {
    static MODEL: std::sync::OnceLock<secim::Model> = std::sync::OnceLock::new();
    MODEL.get_or_init(|| secim::Model::baytlardan(include_bytes!("../data/secim.bin")))
}

/// Gömülü UPOS modeli (`data/upos.bin`, CC BY-SA 4.0).
#[cfg(feature = "ud")]
fn upos_modeli() -> &'static secim::UposModel {
    static MODEL: std::sync::OnceLock<secim::UposModel> = std::sync::OnceLock::new();
    MODEL.get_or_init(|| {
        secim::UposModel::modelden(&secim::Model::baytlardan(include_bytes!(
            "../data/upos.bin"
        )))
    })
}

/// Gömülü UD lemma modeli (`data/lemma.bin`, CC BY-SA 4.0).
#[cfg(feature = "ud")]
fn lemma_modeli() -> &'static secim::Model {
    static MODEL: std::sync::OnceLock<secim::Model> = std::sync::OnceLock::new();
    MODEL.get_or_init(|| secim::Model::baytlardan(include_bytes!("../data/lemma.bin")))
}

/// `Cozumleyici::cumle_tam` sonucu.
#[cfg(feature = "ud")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Okuma {
    /// UPOS'la uyumlu çözümleme (kök en derin sözlük kökü); çözülemeyen kelimede `None`.
    pub analiz: Option<Analiz>,
    /// UD tarzı lemma adayı (`kok` alanı lemmadır).
    pub lemma: Option<Analiz>,
    pub upos: &'static str,
}

pub struct Cozumleyici {
    sozluk: Sozluk,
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
        }
    }

    /// Zemberek `.dict` biçimindeki kullanıcı satırlarını (`"Trendyol [P:Prop]"`, `"fintek"`,
    /// `"logla [P:Verb]"`) çalışma zamanında sözlüğe ekler; yeni eklenen kök sayısını verir.
    pub fn sozluk_ekle(&mut self, satirlar: &str) -> usize {
        self.sozluk.ekle(satirlar)
    }

    /// Cümledeki her kelimenin en olası çözümlemesi (belirsizlik giderme; çözülemeyen kelime
    /// `None`). Model TrMor2018'den eğitilmiş ortalamalı perceptrondur (`secim` modülü).
    pub fn cumle(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.cozumle(w)).collect();
        let c = secim::Cumle::new(kelimeler);
        let secilen = secim_modeli().sec(&c, &adaylar);
        adaylar
            .into_iter()
            .zip(secilen)
            .map(|(mut a, s)| s.map(|s| a.swap_remove(s)))
            .collect()
    }

    /// ASCII/klavye katlamalı esnek cümle çözümlemesi: önce normal `cozumle` adaylarına bakar;
    /// boşsa ya da girdi tamamen ASCII olup Türkçe harfli kök/ek adayları varsa `cozumle_ascii`
    /// adaylarıyla ve onarılmış Türkçe yüzey bağlamıyla belirsizliği giderir
    /// (`"yeni gozluk aldi."` → `gözlük`, `"Onlarin kitabini aldi."` → `P3sg`).
    pub fn cumle_esnek(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let mut adaylar = Vec::with_capacity(kelimeler.len());
        let mut yuzeyler = Vec::with_capacity(kelimeler.len());
        for &w in kelimeler {
            let (a, y, _) = self.esnek_adaylar_detay(w);
            adaylar.push(a);
            yuzeyler.push(y);
        }
        let dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
        let c = secim::Cumle::new(&dilimler);
        let secilen = secim_modeli().sec(&c, &adaylar);
        adaylar
            .into_iter()
            .zip(secilen)
            .map(|(mut a, s)| s.map(|s| a.swap_remove(s)))
            .collect()
    }

    /// Cümledeki her kelimenin UD tarzı lemması (sözlükleşmiş biçim: `tarafından`, `artış`,
    /// `gerçekleş`); seçilen adayın `kok` alanı lemmadır. Bilinmeyen kelimenin lemması kendisidir.
    /// Model UD BOUN/Kenet/Penn eğitim bölümlerinden eğitilmiştir (`data/lemma.bin`, CC BY-SA 4.0).
    #[cfg(feature = "ud")]
    pub fn cumle_lemma(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.lemma_adaylari(w)).collect();
        let mut c = secim::Cumle::new(kelimeler);
        c.turleri_kur(&adaylar);
        let secilen = lemma_modeli().sec_ile(&c, &adaylar, secim::ozellikler_lemma);
        adaylar
            .into_iter()
            .zip(secilen)
            .map(|(mut a, s)| s.map(|s| a.swap_remove(s)))
            .collect()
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
        let lemma: Vec<Vec<Analiz>> = kelimeler
            .iter()
            .zip(&adaylar)
            .map(|(w, a)| lemma_adaylari(w, a))
            .collect();
        let mut c = secim::Cumle::new(kelimeler);
        c.turleri_kur(&lemma); // aday türleri lemma ve UPOS modellerinin girdisi
        let ks = secim_modeli().sec(&c, &adaylar);
        let ls = lemma_modeli().sec_ile(&c, &lemma, secim::ozellikler_lemma);
        let kok: Vec<Option<Analiz>> = adaylar
            .iter()
            .zip(&ks)
            .map(|(a, k)| k.map(|k| a[k].clone()))
            .collect();
        let up = upos_modeli().sec(&c, &kok);
        kok.into_iter()
            .zip(adaylar)
            .zip(lemma.into_iter().zip(ls))
            .zip(up)
            .map(|(((k, ad), (mut l, s)), y)| {
                let upos = secim::UPOS[y];
                let analiz = k.map(|k| upos_uyumlu_sec(k, ad, upos));
                Okuma {
                    analiz,
                    lemma: s.map(|s| l.swap_remove(s)),
                    upos,
                }
            })
            .collect()
    }

    /// ASCII/klavye katlamalı metin için Türkçe yüzey bağlamı onarılmış tam cümle çözümlemesi:
    /// kök (`analiz`), UD tarzı `lemma` ve `upos` birlikte döner.
    #[cfg(feature = "ud")]
    pub fn cumle_tam_esnek(&self, kelimeler: &[&str]) -> Vec<Okuma> {
        let mut adaylar = Vec::with_capacity(kelimeler.len());
        let mut yuzeyler = Vec::with_capacity(kelimeler.len());
        let mut ascii_onarildi = Vec::with_capacity(kelimeler.len());
        for &w in kelimeler {
            let (a, y, onarildi) = self.esnek_adaylar_detay(w);
            adaylar.push(a);
            yuzeyler.push(y);
            ascii_onarildi.push(onarildi);
        }
        let ilk_dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
        let c_ilk = secim::Cumle::new(&ilk_dilimler);
        let ks = secim_modeli().sec(&c_ilk, &adaylar);

        for i in 0..kelimeler.len() {
            if !ascii_onarildi[i] {
                continue;
            }
            if let Some(secilen_dizin) = ks[i] {
                let secilen_yuzey = self.analiz_yuzeyi(kelimeler[i], &adaylar[i][secilen_dizin]);
                if yuzeyler[i].as_ref() != secilen_yuzey {
                    yuzeyler[i] = Cow::Owned(secilen_yuzey);
                }
            }
        }

        let uyumlu_adaylar: Vec<Vec<Analiz>> = (0..kelimeler.len())
            .map(|i| {
                if !ascii_onarildi[i] {
                    adaylar[i].clone()
                } else {
                    let hedef = yuzeyler[i].as_ref();
                    adaylar[i]
                        .iter()
                        .filter(|a| self.analiz_yuzeyi(kelimeler[i], a) == hedef)
                        .cloned()
                        .collect()
                }
            })
            .collect();

        let dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
        let lemma: Vec<Vec<Analiz>> = dilimler
            .iter()
            .zip(&uyumlu_adaylar)
            .map(|(w, a)| lemma_adaylari(w, a))
            .collect();
        let mut c = secim::Cumle::new(&dilimler);
        c.turleri_kur(&lemma);
        let ls = lemma_modeli().sec_ile(&c, &lemma, secim::ozellikler_lemma);
        let kok: Vec<Option<Analiz>> = adaylar
            .iter()
            .zip(&ks)
            .map(|(a, k)| k.map(|k| a[k].clone()))
            .collect();
        let up = upos_modeli().sec(&c, &kok);
        kok.into_iter()
            .zip(uyumlu_adaylar)
            .zip(lemma.into_iter().zip(ls))
            .zip(up)
            .map(|(((k, ad), (mut l, s)), y)| {
                let upos = secim::UPOS[y];
                let analiz = k.map(|k| upos_uyumlu_sec(k, ad, upos));
                Okuma {
                    analiz,
                    lemma: s.map(|s| l.swap_remove(s)),
                    upos,
                }
            })
            .collect()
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
        let r = self.cozumle_sozluk(kelime);
        if !r.is_empty() {
            return r;
        }
        if kelime.bytes().any(|b| b.is_ascii_digit()) {
            return self.cozumle_sayi(kelime);
        }
        if let Some(tiresiz) = harf_arasi_tiresiz(kelime) {
            return self.cozumle_sozluk(&tiresiz);
        }
        r
    }

    /// Türkçe harflerin ASCII karşılıklarıyla yazıldığı girdileri (`"isiktan"`, `"gonlumuzden"`,
    /// `"kitabini"`) $2^k$ dallanma yapmadan `ascii_govdeler` tablosu ve morfotaktik ünlü/ünsüz
    /// uyumu doğrulamasıyla çözümler.
    pub fn cozumle_ascii(&self, kelime: &str) -> Vec<Analiz> {
        if kelime.len() > AZAMI_KELIME_BAYT {
            return Vec::new();
        }
        let r = self.cozumle_sozluk_ascii(kelime);
        if !r.is_empty() {
            return r;
        }
        if kelime.bytes().any(|b| b.is_ascii_digit()) {
            return self.cozumle_sayi(kelime);
        }
        if let Some(tiresiz) = harf_arasi_tiresiz(kelime) {
            return self.cozumle_sozluk_ascii(&tiresiz);
        }
        r
    }

    /// Esnek adayları, bağlam için onarılmış Türkçe yüzeyi ve ASCII onarımı yapılıp yapılmadığını döner.
    fn esnek_adaylar_detay<'a>(&self, kelime: &'a str) -> (Vec<Analiz>, Cow<'a, str>, bool) {
        let normal = self.cozumle(kelime);
        if normal.is_empty() {
            let ascii = self.cozumle_ascii(kelime);
            if ascii.is_empty() {
                return (ascii, Cow::Borrowed(kelime), false);
            }
            let yuzey = self.adaylardan_yuzey(kelime, &ascii);
            return (ascii, yuzey, true);
        }
        let kucuk_bas = kelime.chars().next().is_some_and(char::is_lowercase);
        let belirsiz_ascii = kelime.is_ascii()
            && kelime.bytes().any(|b| {
                matches!(
                    b.to_ascii_lowercase(),
                    b'c' | b'g' | b'i' | b'o' | b's' | b'u'
                )
            });
        let yalniz_zayif = belirsiz_ascii
            && normal.iter().all(|a| {
                a.lemma.chars().any(ses::sapkali_mi)
                    || (kucuk_bas && matches!(a.tur, Tur::OzelIsim | Tur::Kisaltma))
            });
        if yalniz_zayif {
            let guclu: Vec<Analiz> = self
                .cozumle_ascii(kelime)
                .into_iter()
                .filter(|a| {
                    let turkce_harfli = !a.kok.is_ascii()
                        || !a.lemma.is_ascii()
                        || a.ekler.iter().any(|e| !e.yuzey.is_ascii());
                    turkce_harfli
                        && !a.lemma.chars().any(ses::sapkali_mi)
                        && !(kucuk_bas && matches!(a.tur, Tur::OzelIsim | Tur::Kisaltma))
                })
                .collect();
            if !guclu.is_empty() {
                let yuzey = self.adaylardan_yuzey(kelime, &guclu);
                return (guclu, yuzey, true);
            }
        }
        (normal, Cow::Borrowed(kelime), false)
    }

    /// ASCII adayların ürettiği Türkçe yüzeyler arasından en çok adayca destekleneni (eşitlikte en az
    /// ekli/en sözlükleşmiş olanı) bağlam dizgesi olarak seçer.
    fn adaylardan_yuzey<'a>(&self, kelime: &'a str, adaylar: &[Analiz]) -> Cow<'a, str> {
        if adaylar.is_empty() {
            return Cow::Borrowed(kelime);
        }
        let mut sayac: Vec<(String, usize, usize)> = Vec::new();
        for a in adaylar {
            let y = self.analiz_yuzeyi(kelime, a);
            let ek_say = a.ekler.len();
            if let Some(giris) = sayac.iter_mut().find(|(mevcut, _, _)| *mevcut == y) {
                giris.1 += 1;
                giris.2 = giris.2.min(ek_say);
            } else {
                sayac.push((y, 1, ek_say));
            }
        }
        sayac
            .into_iter()
            .max_by_key(|(_, adet, en_az_ek)| (*adet, std::cmp::Reverse(*en_az_ek)))
            .map_or(Cow::Borrowed(kelime), |(y, _, _)| Cow::Owned(y))
    }

    /// Verilen ASCII/esnek girdi kelimesi ve `Analiz` için sözlük gövdesi + ek yüzeylerinden gerçek
    /// Türkçe yüzey biçimini (`"gozluk"` → `"gözlük"`, `"Onlarin"` → `"Onların"`, `"kitabini"` →
    /// `"kitabını"`, `"Istanbul'dan"` → `"İstanbul'dan"`) üretir.
    fn analiz_yuzeyi(&self, kelime: &str, a: &Analiz) -> String {
        let harfler: Vec<char> = kelime.chars().collect();
        let kesme_konumu = harfler.iter().position(|&c| kesme_mi(c));
        let noktali_kisaltma = kesme_konumu.is_some_and(|k| {
            harfler[..k].contains(&'.') && harfler[..k].iter().any(|c| c.is_alphabetic())
        });
        let atla = |i: usize, c: char| -> bool {
            if kesme_mi(c) {
                return true;
            }
            if noktali_kisaltma && kesme_konumu.is_some_and(|k| i < k) && c == '.' {
                return true;
            }
            c == '-'
                && i > 0
                && harfler[i - 1].is_alphabetic()
                && harfler.get(i + 1).copied().is_some_and(char::is_alphabetic)
        };

        let mut duz_esnek = String::with_capacity(kelime.len());
        for (i, &c) in harfler.iter().enumerate() {
            if !atla(i, c) {
                let k = match c {
                    'I' | 'İ' => 'i',
                    _ => ses::sapkasiz_harf(c.to_lowercase().next().unwrap_or(c)),
                };
                duz_esnek.push(k);
            }
        }

        let ek_harf: usize = a.ekler.iter().map(|e| e.yuzey.chars().count()).sum();
        let duz_harf = duz_esnek.chars().count();
        let Some(govde_harf) = duz_harf.checked_sub(ek_harf) else {
            return kelime.to_string();
        };
        let govde_bayt = duz_esnek
            .char_indices()
            .nth(govde_harf)
            .map_or(duz_esnek.len(), |(b, _)| b);
        let bas = &duz_esnek[..govde_bayt];
        let ilk_unlu = a
            .ekler
            .iter()
            .flat_map(|e| e.yuzey.chars())
            .next()
            .map(unlu_mu);

        let bas_ascii = ses::ascii_katla(bas);
        let govde_yuzey = self
            .sozluk
            .ascii_govdeler
            .get(&bas_ascii)
            .and_then(|anahtarlar| {
                anahtarlar.iter().find(|y| {
                    ses::esnek_uyumlu(bas, y)
                        && self.sozluk.govdeler.get(*y).is_some_and(|gs| {
                            gs.iter().any(|g| {
                                let k = &self.sozluk.kokler[g.kok];
                                let uygun = match g.unlu_ister {
                                    Some(ister) => {
                                        if ister {
                                            ilk_unlu == Some(true)
                                        } else {
                                            ilk_unlu != Some(true)
                                        }
                                    }
                                    None => true,
                                };
                                uygun && k.kok == a.kok && k.tur == a.tur && k.ham == a.lemma
                            })
                        })
                })
            })
            .map_or(bas, String::as_str);

        let mut tr_harfler = govde_yuzey
            .chars()
            .chain(a.ekler.iter().flat_map(|e| e.yuzey.chars()));
        let mut cikti = String::with_capacity(kelime.len() + 8);
        for (i, &c) in harfler.iter().enumerate() {
            if atla(i, c) {
                cikti.push(c);
                continue;
            }
            let Some(tc) = tr_harfler.next() else {
                return kelime.to_string();
            };
            if c.is_uppercase() {
                cikti.push(turkce_buyut_harf(tc));
            } else {
                cikti.push(tc);
            }
        }
        if tr_harfler.next().is_some() {
            return kelime.to_string();
        }
        cikti
    }

    /// Rakamla yazılmış sayı (1923'te, 5., 3,5'i): Zemberek `tryNumeral` gibi son okunan sözcük
    /// üstünden çözümlenir, kök rakamlı yazımdır.
    fn cozumle_sayi(&self, kelime: &str) -> Vec<Analiz> {
        let ham = ses::kucult(kelime).replace('’', "'");
        let (kok, ek) = match ham.split_once('\'') {
            Some(x) => x,
            None => ham.split_at(
                ham.rfind(|c: char| c.is_ascii_digit() || c == '.')
                    .map_or(0, |i| i + 1),
            ),
        };
        // Kesmesiz ek yalnız düz sayıya bitişir (1923te); 10:30da, %50si Zemberek'te çözülmez.
        if !ham.contains('\'') && !ek.is_empty() && !kok.bytes().all(|b| b.is_ascii_digit()) {
            return Vec::new();
        }
        let Some(okunus) = ses::sayi_okunusu(kok) else {
            return Vec::new();
        };
        let unlu_ek = ek.chars().next().is_some_and(unlu_mu);
        let cozulecek = if okunus == "dört" && unlu_ek {
            format!("dörd{ek}")
        } else {
            format!("{okunus}{ek}")
        };
        self.coz(&cozulecek, None)
            .into_iter()
            .filter(|a| a.tur == Tur::Sayi)
            .map(|a| Analiz {
                kok: kok.to_string(),
                lemma: kok.to_string(),
                ..a
            })
            .collect()
    }

    fn cozumle_sozluk(&self, kelime: &str) -> Vec<Analiz> {
        let ham = ses::kucult(kelime);
        let Some((kesme_harf, (kesme_bayt, kesme_c))) = ham
            .char_indices()
            .enumerate()
            .find(|(_, (_, c))| kesme_mi(*c))
        else {
            return self.coz(&ham, None);
        };
        // Zemberek analyzeWordsWithApostrophe: kesmeler silinip çözümlenir; isim olup ya
        // gövdesi kesmeden önceki parça olan ya da 3. tekil iyelik içeren okumalar kalır
        // (Ankara'ya, kitab'a, Bankası'nın, Co.'nun).
        if kesme_harf == 0 || kesme_harf == ham.chars().count() - 1 {
            return Vec::new();
        }
        let on_ham = &ham[..kesme_bayt];
        let noktali_kisaltma = on_ham.contains('.') && on_ham.chars().any(char::is_alphabetic);
        let on: String = if noktali_kisaltma {
            on_ham.chars().filter(|&c| c != '.').collect()
        } else {
            on_ham.to_string()
        };
        let ek_duz: String = ham[kesme_bayt + kesme_c.len_utf8()..]
            .chars()
            .filter(|&c| !kesme_mi(c))
            .collect();
        let duz = format!("{on}{ek_duz}");
        let duz_s = ses::sapkasiz(&duz);
        let on_s = ses::sapkasiz(&on);
        let govde_tutar = |a: &Analiz| {
            let ek: usize = a.ekler.iter().map(|e| e.yuzey.len()).sum();
            duz_s[..duz_s.len() - ek] == on_s
        };
        let sonuc: Vec<Analiz> = self
            .coz(&duz, None)
            .into_iter()
            .filter(|a| {
                matches!(a.tur, Tur::Isim | Tur::OzelIsim | Tur::Kisaltma)
                    && (govde_tutar(a) || a.ekler.iter().any(|e| e.kimlik == "P3sg"))
            })
            .collect();
        if !sonuc.is_empty() {
            return sonuc;
        }
        if noktali_kisaltma {
            for ters_uyum in [false, kelime.starts_with('I')] {
                let Some(gecici) = sozluk::kisaltma(&on, ters_uyum) else {
                    break;
                };
                let r: Vec<Analiz> = self
                    .coz(&duz, Some(&gecici))
                    .into_iter()
                    .filter(|a| a.tur == Tur::Kisaltma && govde_tutar(a))
                    .collect();
                if !r.is_empty() || !kelime.starts_with('I') {
                    return r;
                }
            }
            return Vec::new();
        }
        // Zemberek UnidentifiedTokenAnalyzer: sözlükte yoksa kesmeden öncesi geçici özel isim
        // (Mordasov'dakiler → mordasov+da+ki+ler); yalnız bu geçici özel ismin okumaları kalır.
        let Some(gecici) = sozluk::ozel_isim(&on) else {
            return Vec::new();
        };
        self.coz(&duz, Some(&gecici))
            .into_iter()
            .filter(|a| a.tur == Tur::OzelIsim && govde_tutar(a))
            .collect()
    }

    fn cozumle_sozluk_ascii(&self, kelime: &str) -> Vec<Analiz> {
        let esnek = ses::esnek_kucult(kelime);
        let Some((kesme_harf, (kesme_bayt, kesme_c))) = esnek
            .char_indices()
            .enumerate()
            .find(|(_, (_, c))| kesme_mi(*c))
        else {
            return self.coz_ascii(&esnek, None);
        };
        if kesme_harf == 0 || kesme_harf == esnek.chars().count() - 1 {
            return Vec::new();
        }
        let on_ham = &esnek[..kesme_bayt];
        let noktali_kisaltma = on_ham.contains('.') && on_ham.chars().any(char::is_alphabetic);
        let on: String = if noktali_kisaltma {
            on_ham.chars().filter(|&c| c != '.').collect()
        } else {
            on_ham.to_string()
        };
        let ek_duz: String = esnek[kesme_bayt + kesme_c.len_utf8()..]
            .chars()
            .filter(|&c| !kesme_mi(c))
            .collect();
        let duz = format!("{on}{ek_duz}");
        let on_harf = on.chars().count();
        let duz_harf = duz.chars().count();
        let govde_tutar = |a: &Analiz| {
            let ek_harf: usize = a.ekler.iter().map(|e| e.yuzey.chars().count()).sum();
            duz_harf.saturating_sub(ek_harf) == on_harf
        };
        let sonuc: Vec<Analiz> = self
            .coz_ascii(&duz, None)
            .into_iter()
            .filter(|a| {
                matches!(a.tur, Tur::Isim | Tur::OzelIsim | Tur::Kisaltma)
                    && (govde_tutar(a) || a.ekler.iter().any(|e| e.kimlik == "P3sg"))
            })
            .collect();
        if !sonuc.is_empty() {
            return sonuc;
        }
        let gecici = if noktali_kisaltma {
            sozluk::kisaltma(&on, false)
        } else {
            sozluk::ozel_isim(&on)
        };
        let Some(gecici) = gecici else {
            return Vec::new();
        };
        let beklenen_tur = gecici.tur;
        self.coz_ascii(&duz, Some(&gecici))
            .into_iter()
            .filter(|a| a.tur == beklenen_tur && govde_tutar(a))
            .collect()
    }

    /// Kesmesiz kelimeyi çözümler; `gecici` sözlüğe eklenmiş sayılan kök.
    fn coz(&self, ham: &str, gecici: Option<&Kok>) -> Vec<Analiz> {
        if ham.len() > AZAMI_KELIME_BAYT {
            return Vec::new();
        }
        let kelime = ses::sapkasiz(ham);
        let ham_harfler: Vec<char> = ham.chars().collect();
        let sapkalar: Vec<usize> = ham_harfler
            .iter()
            .enumerate()
            .filter(|(_, c)| ses::sapkali_mi(**c))
            .map(|(i, _)| i)
            .collect();
        let mut sonuc: Vec<Analiz> = Vec::new();
        let mut havuz = Vec::new();
        for (harf_sayisi, (i, _)) in kelime
            .char_indices()
            .skip(1)
            .chain([(kelime.len(), ' ')])
            .enumerate()
        {
            let harf_sayisi = harf_sayisi + 1;
            let (bas, kalan) = kelime.split_at(i);
            // #111: şapkalı harf ekte olamaz (hâlâ ≠ hal+a); kökte şapka sözlükte olmasa da olur (mahlûk).
            if sapkalar.iter().any(|&p| p >= harf_sayisi) {
                continue;
            }
            let gecici_govde = gecici.filter(|k| k.kok == bas).map(|k| Govde {
                kok: usize::MAX,
                yuzey: k.kok.clone(),
                unlu_ister: None,
                degisik_zamir: false,
                bilesik_govde: false,
                fiil: sozluk::FiilGovde::Yok,
            });
            let govdeler = if gecici.is_some() {
                &[][..]
            } else {
                self.sozluk.govdeler.get(bas).map_or(&[][..], Vec::as_slice)
            };
            if govdeler.is_empty() && gecici_govde.is_none() {
                continue;
            }
            for g in govdeler.iter().chain(gecici_govde.as_ref()) {
                let kok = match gecici {
                    Some(k) if g.kok == usize::MAX => k,
                    _ => &self.sozluk.kokler[g.kok],
                };
                if let Some(ister) = g.unlu_ister {
                    let ilk_unlu = kalan.chars().next().map(unlu_mu);
                    let uygun = if ister {
                        ilk_unlu == Some(true)
                    } else {
                        ilk_unlu != Some(true)
                    };
                    if !uygun {
                        continue;
                    }
                }
                // Uyum okunuştan ya da kökün ünlüsünden gelir (ABD → abede-ye, hacim → hacm-i);
                // son harf değişmiş gövdeden (kitab-ı), yoksa okunuştan.
                // Zamirin özel gövdesi kendi ünlüsüyle uyuşur (ban-a).
                use sozluk::FiilGovde as F;
                let kaynak = if g.degisik_zamir
                    || g.bilesik_govde
                    || matches!(g.fiil, F::Iyor | F::DeYe | F::DiYi | F::Imek)
                        && g.yuzey.chars().any(unlu_mu)
                {
                    &g.yuzey
                } else {
                    kok.okunus.as_deref().unwrap_or(&kok.kok)
                };
                let Some(mut b) = Baglam::kokten(kaynak, kok.oz.ters_uyum) else {
                    continue;
                };
                if g.unlu_ister == Some(true) || kok.okunus.is_none() {
                    b.son = g.yuzey.chars().last().unwrap_or(b.son);
                }
                let mut yol = Vec::new();
                let d0 = baslangic(kok, g.degisik_zamir, g.bilesik_govde, g.fiil);
                let h = Gecmis {
                    bos: true,
                    grup_bos: true,
                    sifatli: kok.tur == Tur::Sifat,
                    icerir: if kok.tur == Tur::Sifat { I_ADJ } else { 0 },
                    bilesik_govde: g.bilesik_govde,
                    ..Gecmis::default()
                };
                ara(d0, kok, b, h, kalan, &mut yol, &mut havuz, &mut |ekler| {
                    let a = Analiz {
                        kok: kok.kok.clone(),
                        lemma: kok.ham.clone(),
                        tur: kok.tur,
                        ekler: ekler
                            .iter()
                            .map(|&(kimlik, yuzey)| Ek {
                                kimlik,
                                yuzey: yuzey.to_string(),
                            })
                            .collect(),
                    };
                    if !sonuc.contains(&a) {
                        sonuc.push(a);
                    }
                });
            }
        }
        sonuc
    }

    /// ASCII-esnek kesmesiz kelime çözümlemesi: `ascii_govdeler` tablosundan gerçek Türkçe
    /// gövdeleri `O(1)` aramayla bulur ve ekleri gerçek ses uyumuyla doğrular.
    fn coz_ascii(&self, esnek: &str, gecici: Option<&Kok>) -> Vec<Analiz> {
        if esnek.len() > AZAMI_KELIME_BAYT {
            return Vec::new();
        }
        let mut sonuc: Vec<Analiz> = Vec::new();
        let mut havuz = Vec::new();
        let mut yol: Vec<AsciiParca> = Vec::new();
        for (i, _) in esnek.char_indices().skip(1).chain([(esnek.len(), ' ')]) {
            let (bas, kalan) = esnek.split_at(i);
            let bas_ascii = ses::ascii_katla(bas);
            let gecici_govde = gecici
                .filter(|k| ses::ascii_katla(&k.kok) == bas_ascii && ses::esnek_uyumlu(bas, &k.kok))
                .map(|k| Govde {
                    kok: usize::MAX,
                    yuzey: k.kok.clone(),
                    unlu_ister: None,
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: sozluk::FiilGovde::Yok,
                });
            let anahtarlar = if gecici.is_some() {
                &[][..]
            } else {
                self.sozluk
                    .ascii_govdeler
                    .get(&bas_ascii)
                    .map_or(&[][..], Vec::as_slice)
            };
            if anahtarlar.is_empty() && gecici_govde.is_none() {
                continue;
            }
            let sozluk_govdeleri = anahtarlar
                .iter()
                .filter(|y| ses::esnek_uyumlu(bas, y))
                .filter_map(|y| self.sozluk.govdeler.get(y))
                .flatten();
            for g in sozluk_govdeleri.chain(gecici_govde.as_ref()) {
                let kok = match gecici {
                    Some(k) if g.kok == usize::MAX => k,
                    _ => &self.sozluk.kokler[g.kok],
                };
                if let Some(ister) = g.unlu_ister {
                    let ilk_unlu = kalan.chars().next().map(unlu_mu);
                    let uygun = if ister {
                        ilk_unlu == Some(true)
                    } else {
                        ilk_unlu != Some(true)
                    };
                    if !uygun {
                        continue;
                    }
                }
                use sozluk::FiilGovde as F;
                let kaynak = if g.degisik_zamir
                    || g.bilesik_govde
                    || matches!(g.fiil, F::Iyor | F::DeYe | F::DiYi | F::Imek)
                        && g.yuzey.chars().any(unlu_mu)
                {
                    &g.yuzey
                } else {
                    kok.okunus.as_deref().unwrap_or(&kok.kok)
                };
                let Some(mut b) = Baglam::kokten(kaynak, kok.oz.ters_uyum) else {
                    continue;
                };
                if g.unlu_ister == Some(true) || kok.okunus.is_none() {
                    b.son = g.yuzey.chars().last().unwrap_or(b.son);
                }
                yol.clear();
                let d0 = baslangic(kok, g.degisik_zamir, g.bilesik_govde, g.fiil);
                let h = Gecmis {
                    bos: true,
                    grup_bos: true,
                    sifatli: kok.tur == Tur::Sifat,
                    icerir: if kok.tur == Tur::Sifat { I_ADJ } else { 0 },
                    bilesik_govde: g.bilesik_govde,
                    ..Gecmis::default()
                };
                ara_ascii(d0, kok, b, h, kalan, &mut yol, &mut havuz, &mut |ekler| {
                    let a = Analiz {
                        kok: kok.kok.clone(),
                        lemma: kok.ham.clone(),
                        tur: kok.tur,
                        ekler: ekler
                            .iter()
                            .map(|&(kimlik, yuzey, uz)| Ek {
                                kimlik,
                                yuzey: std::str::from_utf8(&yuzey[..uz as usize])
                                    .unwrap()
                                    .to_string(),
                            })
                            .collect(),
                    };
                    if !sonuc.contains(&a) {
                        sonuc.push(a);
                    }
                });
            }
        }
        sonuc
    }
}

/// Harfler arasındaki `-` karakterlerini kaldırır (`e-postalar` → `epostalar`); kaldırılan tire yoksa `None`.
fn harf_arasi_tiresiz(kelime: &str) -> Option<String> {
    if !kelime.contains('-') {
        return None;
    }
    let harfler: Vec<char> = kelime.chars().collect();
    let mut cikti = String::with_capacity(kelime.len());
    let mut silindi = false;
    for (i, &c) in harfler.iter().enumerate() {
        let harf_arasi = c == '-'
            && i > 0
            && harfler[i - 1].is_alphabetic()
            && harfler.get(i + 1).copied().is_some_and(char::is_alphabetic);
        if harf_arasi {
            silindi = true;
        } else {
            cikti.push(c);
        }
    }
    silindi.then_some(cikti)
}

/// UD ağaç bankalarında temel sayıya indirgenen sözlükleşmiş sıra ve üleştirme sayıları.
fn sayi_temel_koku(kok: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match kok {
        "sıfırıncı" => ("sıfır", "Ord", "ıncı"),
        "birinci" => ("bir", "Ord", "inci"),
        "ikinci" => ("iki", "Ord", "nci"),
        "üçüncü" => ("üç", "Ord", "üncü"),
        "dördüncü" => ("dört", "Ord", "üncü"),
        "beşinci" => ("beş", "Ord", "inci"),
        "altıncı" => ("altı", "Ord", "ncı"),
        "yedinci" => ("yedi", "Ord", "nci"),
        "sekizinci" => ("sekiz", "Ord", "inci"),
        "dokuzuncu" => ("dokuz", "Ord", "uncu"),
        "onuncu" => ("on", "Ord", "uncu"),
        "yirminci" => ("yirmi", "Ord", "nci"),
        "otuzuncu" => ("otuz", "Ord", "uncu"),
        "kırkıncı" => ("kırk", "Ord", "ıncı"),
        "ellinci" => ("elli", "Ord", "nci"),
        "altmışıncı" => ("altmış", "Ord", "ıncı"),
        "yetmişinci" => ("yetmiş", "Ord", "inci"),
        "sekseninci" => ("seksen", "Ord", "inci"),
        "doksanıncı" => ("doksan", "Ord", "ıncı"),
        "yüzüncü" => ("yüz", "Ord", "üncü"),
        "bininci" => ("bin", "Ord", "inci"),
        "milyonuncu" => ("milyon", "Ord", "uncu"),
        "milyarıncı" => ("milyar", "Ord", "ıncı"),
        "trilyonuncu" => ("trilyon", "Ord", "uncu"),
        "katrilyonuncu" => ("katrilyon", "Ord", "uncu"),
        "buçukuncu" => ("buçuk", "Ord", "uncu"),
        "sıfırar" => ("sıfır", "Dist", "ar"),
        "birer" => ("bir", "Dist", "er"),
        "ikişer" => ("iki", "Dist", "şer"),
        "üçer" => ("üç", "Dist", "er"),
        "dörder" => ("dört", "Dist", "er"),
        "beşer" => ("beş", "Dist", "er"),
        "altışar" => ("altı", "Dist", "şar"),
        "yedişer" => ("yedi", "Dist", "şer"),
        "sekizer" => ("sekiz", "Dist", "er"),
        "dokuzar" => ("dokuz", "Dist", "ar"),
        "onar" => ("on", "Dist", "ar"),
        "yirmişer" => ("yirmi", "Dist", "şer"),
        "otuzar" => ("otuz", "Dist", "ar"),
        "kırkar" => ("kırk", "Dist", "ar"),
        "ellişer" => ("elli", "Dist", "şer"),
        "altmışar" => ("altmış", "Dist", "ar"),
        "yetmişer" => ("yetmiş", "Dist", "er"),
        "seksener" => ("seksen", "Dist", "er"),
        "doksanar" => ("doksan", "Dist", "ar"),
        "yüzer" => ("yüz", "Dist", "er"),
        "biner" => ("bin", "Dist", "er"),
        "milyonar" => ("milyon", "Dist", "ar"),
        "milyarar" => ("milyar", "Dist", "ar"),
        "trilyonar" => ("trilyon", "Dist", "ar"),
        "katrilyonar" => ("katrilyon", "Dist", "ar"),
        "buçukar" => ("buçuk", "Dist", "ar"),
        _ => return None,
    })
}

/// `kelime`nin lemma adayları (bkz. `Cozumleyici::lemma_adaylari`).
fn lemma_adaylari(kelime: &str, analizler: &[Analiz]) -> Vec<Analiz> {
    let duz: String = ses::sapkasiz(&ses::kucult(kelime))
        .chars()
        .filter(|&c| !kesme_mi(c))
        .collect();
    let duz_tiresiz = harf_arasi_tiresiz(&duz);
    let govde_kaynagi = duz_tiresiz.as_deref().unwrap_or(&duz);
    let mut v: Vec<Analiz> = Vec::new();
    let ekle = |a: Analiz, v: &mut Vec<Analiz>| {
        if !v.iter().any(|b| b.kok == a.kok && b.ekler == a.ekler) {
            v.push(a);
        }
    };
    for a in analizler {
        ekle(a.clone(), &mut v);
        if a.tur == Tur::Soru {
            ekle(
                Analiz {
                    kok: "mi".into(),
                    ..a.clone()
                },
                &mut v,
            );
        }
        if let Some((temel, kimlik, yuzey)) = sayi_temel_koku(&a.kok) {
            let mut ekler = Vec::with_capacity(a.ekler.len() + 1);
            ekler.push(Ek {
                kimlik,
                yuzey: yuzey.into(),
            });
            ekler.extend(a.ekler.iter().cloned());
            ekle(
                Analiz {
                    kok: temel.into(),
                    lemma: temel.into(),
                    tur: Tur::Sayi,
                    ekler,
                },
                &mut v,
            );
        }
        if matches!(a.kok.as_str(), "camii" | "sanayii" | "bayii") {
            let temel = &a.kok[..a.kok.len() - 1];
            let mut ekler = Vec::with_capacity(a.ekler.len() + 1);
            ekler.push(Ek {
                kimlik: "P3sg",
                yuzey: "i".into(),
            });
            let mut ek_gezici = a.ekler.iter();
            if let Some(ilk) = ek_gezici.next() {
                if ilk.kimlik == "P2sg" && ilk.yuzey == "n" {
                    if let Some(ikinci) = ek_gezici.next() {
                        ekler.push(Ek {
                            kimlik: ikinci.kimlik,
                            yuzey: format!("n{}", ikinci.yuzey),
                        });
                    } else {
                        ekler.push(ilk.clone());
                    }
                } else {
                    ekler.push(ilk.clone());
                }
                ekler.extend(ek_gezici.cloned());
            }
            ekle(
                Analiz {
                    kok: temel.into(),
                    lemma: temel.into(),
                    tur: Tur::Isim,
                    ekler,
                },
                &mut v,
            );
        }
        let ek_uz: usize = a.ekler.iter().map(|e| e.yuzey.len()).sum();
        let Some(govde) = govde_kaynagi.get(..govde_kaynagi.len().saturating_sub(ek_uz)) else {
            continue;
        };
        let mut onek = govde.to_string();
        let mut guncel_tur = a.tur;
        for (j, e) in a.ekler.iter().enumerate() {
            guncel_tur = ek_son_turu(guncel_tur, e.kimlik);
            onek.push_str(&e.yuzey);
            if !morfotaktik::turetme_eki(e.kimlik) || e.yuzey.is_empty() {
                continue;
            }
            let mut l = onek.clone();
            if l.ends_with('ğ') {
                l.pop();
                l.push('k');
            }
            ekle(
                Analiz {
                    kok: l,
                    tur: guncel_tur,
                    ekler: a.ekler[j + 1..].to_vec(),
                    ..a.clone()
                },
                &mut v,
            );
        }
    }
    if !duz.is_empty() && duz.chars().all(char::is_alphabetic) {
        let tur = analizler.first().map_or(Tur::OzelIsim, Analiz::son_tur);
        ekle(
            Analiz {
                kok: duz.clone(),
                lemma: duz,
                tur,
                ekler: Vec::new(),
            },
            &mut v,
        );
    } else if v.is_empty() && kelime.chars().any(char::is_alphanumeric) {
        let kucuk = ses::sapkasiz(&ses::kucult(kelime));
        let yedek = match kucuk.split_once(kesme_mi) {
            Some((on, _)) if !on.is_empty() => on.to_string(),
            _ => duz,
        };
        if !yedek.is_empty() {
            let tur = if yedek.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                Tur::Sayi
            } else {
                Tur::OzelIsim
            };
            v.push(Analiz {
                kok: yedek.clone(),
                lemma: yedek,
                tur,
                ekler: Vec::new(),
            });
        }
    }
    v
}

/// Seçilen kök analizini UPOS etiketiyle hizalar: önce türemiş son türe (`son_tur`), bulunamazsa
/// sözlük kök türüne (`tur`) bakar; halihazırda uyumluysa seçilen analizi bozmaz.
#[cfg(any(feature = "ud", test))]
fn upos_uyumlu_sec(k: Analiz, ad: Vec<Analiz>, upos: &str) -> Analiz {
    if tur_uyumlu(k.son_tur(), upos) {
        k
    } else if let Some(u) = ad
        .iter()
        .find(|a| a.kok == k.kok && tur_uyumlu(a.son_tur(), upos))
    {
        u.clone()
    } else if tur_uyumlu(k.tur, upos) {
        k
    } else {
        ad.into_iter()
            .find(|a| a.kok == k.kok && tur_uyumlu(a.tur, upos))
            .unwrap_or(k)
    }
}

/// Sözlük türü UPOS etiketiyle uyumlu mu.
pub fn tur_uyumlu(t: Tur, upos: &str) -> bool {
    match upos {
        "NOUN" => t == Tur::Isim,
        "PROPN" => t == Tur::OzelIsim,
        "ADJ" => t == Tur::Sifat,
        "VERB" | "AUX" => t == Tur::Fiil,
        "ADV" => t == Tur::Zarf,
        "PRON" => matches!(t, Tur::Zamir(_)),
        "NUM" => t == Tur::Sayi,
        "ADP" => t == Tur::Edat,
        "CCONJ" | "SCONJ" => t == Tur::Baglac,
        "DET" => t == Tur::Belirleyici,
        "INTJ" => t == Tur::Unlem,
        "PART" => t == Tur::Soru,
        _ => false,
    }
}

fn kesme_mi(c: char) -> bool {
    matches!(c, '\'' | '’')
}

/// Aramadaki ek: kimlik ve kelimeden dilim (her ek için dize ayırmamak için).
type Parca<'w> = (&'static str, &'w str);
/// ASCII-esnek aramadaki ek: kimlik, gerçek Türkçe yüzey bayt tamponu ve bayt uzunluğu.
type AsciiParca = (&'static str, [u8; 24], u8);

#[inline(always)]
fn gecis_ilerlet(
    d: Durum,
    sonraki: Durum,
    kimlik: &'static str,
    kalip: &'static str,
    h: Gecmis,
    son_ek: &'static str,
    yol_uz: usize,
) -> (Gecmis, bool) {
    let mut sonraki_h = Gecmis {
        sifatli: h.sifatli || sonraki == Durum::SKok,
        icerir: h.icerir
            | ek_biti(kimlik)
            | if matches!(sonraki, Durum::SKok | Durum::SFiil | Durum::SFiilS) {
                I_ADJ
            } else {
                0
            },
        ..h
    };
    let turetme = turetme_mi(kimlik, d, sonraki);
    if turetme {
        if d == Durum::Pnon && h.sifattan_isim && h.grup_bos && !h.cogul_grup {
            sonraki_h.bos_sifat_isim_gecti = true;
        }
        sonraki_h.tur_onceki = h.tur_son;
        sonraki_h.tur_son = if kimlik.is_empty() { "Zero" } else { kimlik };
        sonraki_h.grup_bos = true;
        sonraki_h.sifattan_isim = kimlik.is_empty() && d == Durum::SKok && sonraki == Durum::Kok;
        // Fiile geçişte çoğul bilgisi kalır: kişi koşulu önceki (isim) grubuna bakar.
        if !matches!(sonraki, Durum::NFiil | Durum::PFiil) {
            sonraki_h.cogul_grup = false;
        }
    }
    if matches!(sonraki, Durum::Pnon | Durum::Iyelik | Durum::Iyelik3) {
        sonraki_h.cogul_hemen = d == Durum::Cogul;
        sonraki_h.su_tekil = d == Durum::SuTekil;
    }
    if kimlik == "PastPart" && d == Durum::FKok && son_ek == "Able" {
        sonraki_h.icerir |= morfotaktik::I_ABLE_PASTPART;
    }
    match sonraki {
        Durum::Cogul => sonraki_h.cogul_grup = true,
        Durum::SKok => sonraki_h.cogul_grup = false,
        Durum::ZP1sg => sonraki_h.zamir_p = "P1sg",
        Durum::ZP2sg => sonraki_h.zamir_p = "P2sg",
        Durum::ZP1pl => sonraki_h.zamir_p = "P1pl",
        Durum::ZP2pl => sonraki_h.zamir_p = "P2pl",
        Durum::FProg1
        | Durum::FProg2
        | Durum::FAor
        | Durum::FAorNeg
        | Durum::FAorNegBos
        | Durum::FPast
        | Durum::FNarr
        | Durum::FFut
        | Durum::FOpt
        | Durum::FDesr
        | Durum::FNeces
        | Durum::FCond
        | Durum::FPastAfter
        | Durum::FNarrAfter
        | Durum::FImp
        | Durum::FImpYe
        | Durum::FImpYi => {
            sonraki_h.f_durum = sonraki;
            sonraki_h.f_zaman = match sonraki {
                Durum::FProg1 => "Prog1",
                Durum::FProg2 => "Prog2",
                Durum::FAor | Durum::FAorNeg | Durum::FAorNegBos => "Aor",
                Durum::FPast | Durum::FPastAfter => "Past",
                Durum::FNarr | Durum::FNarrAfter => "Narr",
                Durum::FFut => "Fut",
                Durum::FOpt => "Opt",
                Durum::FDesr => "Desr",
                Durum::FNeces => "Neces",
                Durum::FCond => "Cond",
                _ => "Imp",
            };
            if matches!(sonraki, Durum::FCond | Durum::FDesr) {
                sonraki_h.f_kosul = true;
            }
        }
        Durum::IPast => sonraki_h.imek_gecmis = true,
        Durum::NFiil | Durum::PFiil => {
            sonraki_h.fiilde = true;
            sonraki_h.fiil_bas = yol_uz;
            sonraki_h.zamir_fiil = sonraki == Durum::PFiil;
            sonraki_h.fiil_once = son_ek;
        }
        _ => {}
    }
    // Boş kalıp (A3sg, Pnon gibi) ya da ünlüden sonra düşen tek ünlülü ek (ki + I):
    // Zemberek'te ikisi de yüzeysiz geçiştir.
    // Zemberek LastDerivationIs: her türetme son türetmeyi değiştirir.
    if turetme {
        sonraki_h.son_turetme = "";
    }
    match (kimlik, kalip) {
        ("Caus", "t") => sonraki_h.son_turetme = "CausT",
        ("Caus", _) => sonraki_h.son_turetme = "CausTir",
        ("Pass", _) => {
            sonraki_h.son_turetme = "Pass";
            sonraki_h.edilgen = true;
        }
        ("Able", _) if sonraki == Durum::FKok => sonraki_h.son_turetme = "Able",
        _ => {}
    }
    (sonraki_h, turetme)
}

#[allow(clippy::too_many_arguments)]
fn ara<'w>(
    d: Durum,
    kok: &Kok,
    b: Baglam,
    h: Gecmis,
    kalan: &'w str,
    yol: &mut Vec<Parca<'w>>,
    havuz: &mut Vec<Vec<morfotaktik::Gecis>>,
    bulundu: &mut dyn FnMut(&[Parca<'w>]),
) {
    if kalan.is_empty() && bitebilir(d) {
        bulundu(yol);
    }
    if yol.len() >= AZAMI_EK_DERINLIGI {
        return;
    }
    let son_ek = yol.last().map_or("", |e| e.0);
    let fiil = if h.fiilde {
        &yol[h.fiil_bas..]
    } else {
        &[][..]
    };
    let h_simdi = Gecmis {
        son_rel: son_ek == "Rel",
        son_unlu: unlu_mu(b.son),
        son_ek,
        kuyruk: !kalan.is_empty(),
        kopula_yasak: fiil.iter().any(|e| matches!(e.0, "Past" | "Cond" | "Cop")),
        rivayet: fiil
            .iter()
            .rev()
            .find(|e| matches!(e.0, "Past" | "Narr" | "Cond"))
            .is_some_and(|e| e.0 == "Narr"),
        ..h
    };
    let mut gs = havuz.pop().unwrap_or_default();
    gecisler(d, kok, h_simdi, &mut gs);
    let eleme = ses::OnEleme::new(b, kalan);
    for &(kimlik, kalip, sonraki) in &gs {
        // Önce yüzey: geçişlerin çoğu ilk harfte düşer, geçmişi boşuna kurmayalım.
        let (bayt, b2) = if kalip.is_empty() {
            (0, b)
        } else if !eleme.olabilir(kalip) {
            continue;
        } else {
            match eslestir(kalip, b, kalan) {
                Some(x) => x,
                None => continue,
            }
        };
        let (sonraki_h, turetme) = gecis_ilerlet(d, sonraki, kimlik, kalip, h, son_ek, yol.len());
        if bayt == 0 {
            ara(sonraki, kok, b, sonraki_h, kalan, yol, havuz, bulundu);
            continue;
        }
        yol.push((kimlik, &kalan[..bayt]));
        let sonraki_h = Gecmis {
            bos: false,
            grup_bos: turetme,
            ..sonraki_h
        };
        ara(
            sonraki,
            kok,
            b2,
            sonraki_h,
            &kalan[bayt..],
            yol,
            havuz,
            bulundu,
        );
        yol.pop();
    }
    havuz.push(gs);
}

#[allow(clippy::too_many_arguments)]
fn ara_ascii(
    d: Durum,
    kok: &Kok,
    b: Baglam,
    h: Gecmis,
    kalan: &str,
    yol: &mut Vec<AsciiParca>,
    havuz: &mut Vec<Vec<morfotaktik::Gecis>>,
    bulundu: &mut dyn FnMut(&[AsciiParca]),
) {
    if kalan.is_empty() && bitebilir(d) {
        bulundu(yol);
    }
    if yol.len() >= AZAMI_EK_DERINLIGI {
        return;
    }
    let son_ek = yol.last().map_or("", |e| e.0);
    let fiil = if h.fiilde {
        &yol[h.fiil_bas..]
    } else {
        &[][..]
    };
    let h_simdi = Gecmis {
        son_rel: son_ek == "Rel",
        son_unlu: unlu_mu(b.son),
        son_ek,
        kuyruk: !kalan.is_empty(),
        kopula_yasak: fiil.iter().any(|e| matches!(e.0, "Past" | "Cond" | "Cop")),
        rivayet: fiil
            .iter()
            .rev()
            .find(|e| matches!(e.0, "Past" | "Narr" | "Cond"))
            .is_some_and(|e| e.0 == "Narr"),
        ..h
    };
    let mut gs = havuz.pop().unwrap_or_default();
    gecisler(d, kok, h_simdi, &mut gs);
    let eleme = ses::OnElemeAscii::new(b, kalan);
    for &(kimlik, kalip, sonraki) in &gs {
        let (bayt, b2, yuzey, yuzey_uz) = if kalip.is_empty() {
            (0, b, [0u8; 24], 0)
        } else if !eleme.olabilir(kalip) {
            continue;
        } else {
            match ses::eslestir_ascii(kalip, b, kalan) {
                Some(x) => (x.bayt, x.baglam, x.yuzey, x.yuzey_uz),
                None => continue,
            }
        };
        let (sonraki_h, turetme) = gecis_ilerlet(d, sonraki, kimlik, kalip, h, son_ek, yol.len());
        if bayt == 0 {
            ara_ascii(sonraki, kok, b, sonraki_h, kalan, yol, havuz, bulundu);
            continue;
        }
        yol.push((kimlik, yuzey, yuzey_uz));
        let sonraki_h = Gecmis {
            bos: false,
            grup_bos: turetme,
            ..sonraki_h
        };
        ara_ascii(
            sonraki,
            kok,
            b2,
            sonraki_h,
            &kalan[bayt..],
            yol,
            havuz,
            bulundu,
        );
        yol.pop();
    }
    havuz.push(gs);
}

#[cfg(test)]
mod testler {
    use super::*;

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
            c.adaylardan_yuzey("Turkiye'den", &c.cozumle_ascii("Turkiye'den"))
                .as_ref(),
            "Türkiye'den"
        );
    }
}
