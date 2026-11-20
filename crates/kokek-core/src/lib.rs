//! kokek-core: Türkçe morfolojik çözümleyici çekirdeği (sıfır çalışma zamanı bağımlılığı).
//!
//! `kitaplarımızdan` → `kitap+lar+ımız+dan`. Sözlük ve ek kuralları Zemberek-NLP'den
//! (Apache-2.0) uyarlanmıştır; bkz. `NOTICE`.
#![forbid(unsafe_code)]

pub mod bolutleme;
pub mod error;
pub mod morfotaktik;
pub mod secim;
pub mod ses;
pub mod sozluk;

pub use error::{KokekError, Result};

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
    "ndakilere",
    "ndekilere",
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
    "larımıza",
    "lerimize",
    "larınıza",
    "lerinize",
    "dakileri",
    "dekileri",
    "takileri",
    "tekileri",
    "dakilere",
    "dekilere",
    "takilere",
    "tekilere",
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
    "ımızla",
    "imizle",
    "umuzla",
    "ümüzle",
    "ınızla",
    "inizle",
    "unuzla",
    "ünüzle",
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
    "ımıza",
    "imize",
    "umuza",
    "ümüze",
    "ınıza",
    "inize",
    "unuza",
    "ünüze",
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
        return if on.is_empty() { kucuk } else { on.to_string() };
    }
    for &ek in YEDEK_ARAMA_EKLERI {
        if let Some(govde) = kucuk.strip_suffix(ek)
            && !(ek == "lar" && govde.ends_with('u'))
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

/// Sıfır Türkçe harfli cümlelerde sözlükte doğrudan çözümlenen temiz yüzey adayları için eşitlik bozma önyargısı.
const DELTA_ASCII: f32 = 0.75;

fn turkce_harf_mi(c: char) -> bool {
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
}

fn cumle_turkce_harfli(kelimeler: &[&str]) -> bool {
    kelimeler.iter().any(|w| w.chars().any(turkce_harf_mi))
}

fn ascii_katlanabilir_mi(kelime: &str) -> bool {
    kelime.bytes().any(|b| {
        matches!(
            b.to_ascii_lowercase(),
            b'c' | b'g' | b'i' | b'o' | b's' | b'u'
        )
    })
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

/// Arama ve gövdelemede korunan sözlüksel yapım ekleri.
#[inline]
fn sozluksel_yapim_mi(kimlik: &str, onceki_ekler: &[Ek]) -> bool {
    match kimlik {
        "Ness" | "With" | "Without" | "Agt" | "Dim" | "Related" | "JustLike" | "FitFor"
        | "Become" | "Acquire" | "Caus" | "Reflex" | "Recip" => true,
        // `dünkü`, `bugünkü`, `şimdiki` korunur; `evdeki` (Loc+Rel), `benimki` (Gen+Rel) soyulur.
        "Rel" => onceki_ekler.is_empty(),
        _ => false,
    }
}

struct GovdeTabanBilgi {
    bilesik_kok: Option<Box<str>>,
    unlu_govde: Option<Box<str>>,
}

/// Gömülü sözlükteki köklerden yalnızca yapım eki önünde gövdesi değişen küçük alt kümeyi
/// ilk `Analiz::govde` çağrısında tek seferlik indeksler (`Analiz` alanlarını ve `PartialEq`'i bozmaz).
fn govde_taban_haritasi() -> &'static sozluk::HizliMap<(String, Tur), GovdeTabanBilgi> {
    static HARITA: std::sync::OnceLock<sozluk::HizliMap<(String, Tur), GovdeTabanBilgi>> =
        std::sync::OnceLock::new();
    HARITA.get_or_init(|| {
        let sozluk = Sozluk::yukle();
        let mut unlu_govdeler: Vec<Option<String>> = vec![None; sozluk.kokler.len()];
        for (yuzey, gs) in &sozluk.govdeler {
            for g in gs {
                if g.unlu_ister == Some(true) && !matches!(g.fiil, sozluk::FiilGovde::DusmeDegisik)
                {
                    unlu_govdeler[g.kok] = Some(yuzey.clone());
                }
            }
        }
        let mut harita = sozluk::HizliMap::default();
        for (idx, k) in sozluk.kokler.iter().enumerate() {
            if k.bilesik_kok.is_some() || unlu_govdeler[idx].is_some() {
                harita
                    .entry((k.kok.clone(), k.tur))
                    .or_insert_with(|| GovdeTabanBilgi {
                        bilesik_kok: k.bilesik_kok.as_deref().map(Into::into),
                        unlu_govde: unlu_govdeler[idx].as_deref().map(Into::into),
                    });
            }
        }
        harita
    })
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

    /// Çekim eklerini soyup sözlüksel yapım eklerini kanonik biçimde koruyan gövde
    /// (`gözlüğüm` → `"gözlük"`, `kulaklığım` → `"kulaklık"`, `okuyucular` → `"okuyucu"`,
    /// `önemlidir` → `"önemli"`, `temizleşti` → `"temizleş"`, `kitaplarımızdan` → `"kitap"`,
    /// `okuyamadım` → `"oku"`).
    pub fn govde(&self) -> String {
        let son_yapim = self
            .ekler
            .iter()
            .enumerate()
            .rfind(|(idx, e)| sozluksel_yapim_mi(e.kimlik, &self.ekler[..*idx]))
            .map(|(idx, _)| idx);
        let Some(son_idx) = son_yapim else {
            return self.kok.clone();
        };
        let Some(ilk_acik) = self.ekler[..=son_idx].iter().find(|e| !e.yuzey.is_empty()) else {
            return self.kok.clone();
        };
        let ilk_unlu = ilk_acik.yuzey.chars().next().is_some_and(ses::unlu_mu);

        let taban: &str = if self.tur == Tur::Fiil
            && matches!(self.kok.as_str(), "de" | "ye")
            && ilk_acik.yuzey.starts_with('y')
        {
            if self.kok == "de" { "di" } else { "yi" }
        } else if let Some(bilgi) = govde_taban_haritasi().get(&(self.kok.clone(), self.tur)) {
            if let Some(bk) = &bilgi.bilesik_kok {
                bk
            } else if ilk_unlu && let Some(ug) = &bilgi.unlu_govde {
                ug
            } else {
                &self.kok
            }
        } else {
            &self.kok
        };

        let ek_bayt: usize = self.ekler[..=son_idx].iter().map(|e| e.yuzey.len()).sum();
        let mut s = String::with_capacity(taban.len() + ek_bayt + 1);
        s.push_str(taban);
        for e in &self.ekler[..=son_idx] {
            s.push_str(&e.yuzey);
        }
        if s.ends_with('ğ') && self.ekler[son_idx].yuzey.ends_with('ğ') {
            s.pop();
            s.push('k');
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
    MODEL.get_or_init(|| secim::Model::baytlardan(include_bytes!("../../../data/secim.bin")))
}

/// Gömülü UPOS modeli (`data/upos.bin`, CC BY-SA 4.0).
#[cfg(feature = "ud")]
fn upos_modeli() -> &'static secim::UposModel {
    static MODEL: std::sync::OnceLock<secim::UposModel> = std::sync::OnceLock::new();
    MODEL.get_or_init(|| {
        secim::UposModel::modelden(&secim::Model::baytlardan(include_bytes!(
            "../../../data/upos.bin"
        )))
    })
}

/// Gömülü UD lemma modeli (`data/lemma.bin`, CC BY-SA 4.0).
#[cfg(feature = "ud")]
fn lemma_modeli() -> &'static secim::Model {
    static MODEL: std::sync::OnceLock<secim::Model> = std::sync::OnceLock::new();
    MODEL.get_or_init(|| secim::Model::baytlardan(include_bytes!("../../../data/lemma.bin")))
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

#[cfg(target_arch = "wasm32")]
const ONBELLEK_BOYUTU: usize = 4096;
#[cfg(not(target_arch = "wasm32"))]
const ONBELLEK_BOYUTU: usize = 8192;

#[derive(Default)]
struct OnbellekYuvasi {
    surum: u64,
    karma: u64,
    uzunluk: u8,
    anahtar: [u8; 32],
    adaylar: Vec<Analiz>,
}

thread_local! {
    static KELIME_ONBELLEGI: std::cell::RefCell<Option<Box<[OnbellekYuvasi]>>> =
        const { std::cell::RefCell::new(None) };
}

static SONRAKI_SOZLUK_SURUMU: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(2);

#[inline]
fn onbellek_karmasi(surum: u64, baytlar: &[u8]) -> u64 {
    use std::hash::Hasher;
    let mut h = sozluk::FxHasher::default();
    h.write(&surum.to_le_bytes());
    h.write(baytlar);
    h.finish()
}

pub struct Cozumleyici {
    sozluk: Sozluk,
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
            self.sozluk_surumu =
                SONRAKI_SOZLUK_SURUMU.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        eklenen
    }

    #[cfg(feature = "ud")]
    #[inline]
    fn ek_sozluk_turleri(&self) -> Option<&sozluk::HizliMap<u64, u32>> {
        (!self.sozluk.ek_kok_turleri.is_empty()).then_some(&self.sozluk.ek_kok_turleri)
    }

    /// Cümledeki her kelimenin en olası çözümlemesi (Exact Viterbi dizi çözümlemesi; çözülemeyen
    /// kelime `None`). Model TrMor2018'den eğitilmiş yapısal perceptrondur (`secim` modülü).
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

    /// Cümledeki her kelimenin soldan sağa açgözlü (greedy) adımla seçilmiş çözümlemesi.
    pub fn cumle_acgozlu(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.cozumle(w)).collect();
        let c = secim::Cumle::new(kelimeler);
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
            let c = secim::Cumle::new(kelimeler);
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

    /// Metindeki tüm kelime ve sayı parçalarının bağlamsal arama köklerini döndürür.
    pub fn arama_kokleri(&self, metin: &str, esnek: bool) -> Vec<String> {
        let mut terimler = Vec::new();
        for (_cumle, parca_listesi) in bolutleme::cumle_parcalari(metin) {
            let yuzeyler: Vec<&str> = parca_listesi.iter().map(|p| p.metin).collect();
            let secimler = if esnek {
                self.cumle_esnek(&yuzeyler)
            } else {
                self.cumle(&yuzeyler)
            };
            for (parca, secim) in parca_listesi.into_iter().zip(secimler) {
                if !matches!(
                    parca.tur,
                    bolutleme::ParcaTuru::Kelime | bolutleme::ParcaTuru::Sayi
                ) {
                    continue;
                }
                match secim {
                    Some(a) => terimler.push(a.kok),
                    None => terimler.push(yedek_arama_koku(parca.metin)),
                }
            }
        }
        terimler
    }

    /// Metindeki tüm kelime ve sayı parçalarının bağlamsal yapım-koruyan arama gövdelerini döndürür.
    pub fn arama_govdeleri(&self, metin: &str, esnek: bool) -> Vec<String> {
        let mut terimler = Vec::new();
        for (_cumle, parca_listesi) in bolutleme::cumle_parcalari(metin) {
            let yuzeyler: Vec<&str> = parca_listesi.iter().map(|p| p.metin).collect();
            let secimler = if esnek {
                self.cumle_esnek(&yuzeyler)
            } else {
                self.cumle(&yuzeyler)
            };
            for (parca, secim) in parca_listesi.into_iter().zip(secimler) {
                if !matches!(
                    parca.tur,
                    bolutleme::ParcaTuru::Kelime | bolutleme::ParcaTuru::Sayi
                ) {
                    continue;
                }
                match secim {
                    Some(a) => terimler.push(a.govde()),
                    None => terimler.push(yedek_arama_koku(parca.metin)),
                }
            }
        }
        terimler
    }

    /// Cümledeki her kelimenin UD tarzı lemması (sözlükleşmiş biçim: `tarafından`, `artış`,
    /// `gerçekleş`); seçilen adayın `kok` alanı lemmadır. Bilinmeyen kelimenin lemması kendisidir.
    /// Model UD BOUN/Kenet/Penn eğitim bölümlerinden eğitilmiştir (`data/lemma.bin`, CC BY-SA 4.0).
    #[cfg(feature = "ud")]
    pub fn cumle_lemma(&self, kelimeler: &[&str]) -> Vec<Option<Analiz>> {
        let adaylar: Vec<Vec<Analiz>> = kelimeler.iter().map(|w| self.lemma_adaylari(w)).collect();
        let mut c = secim::Cumle::new(kelimeler);
        c.turleri_kur_ek(&adaylar, self.ek_sozluk_turleri());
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
        c.turleri_kur_ek(&lemma, self.ek_sozluk_turleri()); // aday türleri lemma ve UPOS modellerinin girdisi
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
        let (adaylar, yuzeyler, ascii_onarildi, ks) = self.esnek_cumle_coz(kelimeler, DELTA_ASCII);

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
        c.turleri_kur_ek(&lemma, self.ek_sozluk_turleri());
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
        let baytlar = kelime.as_bytes();
        if !baytlar.is_empty() && baytlar.len() <= 32 {
            let surum = self.sozluk_surumu;
            let karma = onbellek_karmasi(surum, baytlar);
            let idx = (karma as usize) & (ONBELLEK_BOYUTU - 1);
            let bulundu = KELIME_ONBELLEGI.with(|huc| {
                huc.try_borrow().ok().and_then(|opt| {
                    let tablo = opt.as_ref()?;
                    let y = &tablo[idx];
                    (y.surum == surum
                        && y.karma == karma
                        && y.uzunluk as usize == baytlar.len()
                        && &y.anahtar[..baytlar.len()] == baytlar)
                        .then(|| y.adaylar.clone())
                })
            });
            if let Some(adaylar) = bulundu {
                return adaylar;
            }
            let sonuc = self.cozumle_ic(kelime);
            KELIME_ONBELLEGI.with(|huc| {
                if let Ok(mut opt) = huc.try_borrow_mut() {
                    let tablo = opt.get_or_insert_with(|| {
                        (0..ONBELLEK_BOYUTU)
                            .map(|_| OnbellekYuvasi::default())
                            .collect::<Vec<_>>()
                            .into_boxed_slice()
                    });
                    let y = &mut tablo[idx];
                    y.surum = surum;
                    y.karma = karma;
                    y.uzunluk = baytlar.len() as u8;
                    y.anahtar[..baytlar.len()].copy_from_slice(baytlar);
                    y.adaylar.clone_from(&sonuc);
                }
            });
            return sonuc;
        }
        self.cozumle_ic(kelime)
    }

    fn cozumle_ic(&self, kelime: &str) -> Vec<Analiz> {
        let r = self.cozumle_sozluk(kelime);
        if !r.is_empty() {
            return r;
        }
        if kelime.bytes().any(|b| b.is_ascii_digit()) {
            return self.cozumle_sayi_ic(kelime, false);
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
            return self.cozumle_sayi_ic(kelime, true);
        }
        if let Some(tiresiz) = harf_arasi_tiresiz(kelime) {
            return self.cozumle_sozluk_ascii(&tiresiz);
        }
        r
    }

    /// Bir analizin sözlük güvenirlik katmanını verir:
    /// `0` = uydurma OOV, `1` = `proper-from-corpus.dict`, `2` = doğrulanmış sözlük veya `sozluk_ekle`.
    fn sozluk_katmani(&self, a: &Analiz) -> u8 {
        if a.tur == Tur::Sayi {
            return 2;
        }
        let Some(gs) = self.sozluk.govdeler.get(&a.kok) else {
            return 0;
        };
        let mut en_iyi = 0u8;
        for g in gs {
            let k = &self.sozluk.kokler[g.kok];
            if k.kok == a.kok && k.tur == a.tur {
                if self.sozluk.derlem_ozel_araligi.contains(&g.kok) {
                    en_iyi = en_iyi.max(1);
                } else {
                    return 2;
                }
            }
        }
        en_iyi
    }

    /// `normal` yalnızca OOV/derlem-özel-isim (`katman < 2`) veya büyük-harfli kesmeli cins isim
    /// (`Corum'dan`) ürettiyse `cozumle_ascii` içindeki daha güvenilir adayları döndürür.
    fn esnek_oncelikli_adaylar(
        &self,
        kelime: &str,
        normal: &[Analiz],
        kucuk_bas: bool,
        kesmeli: bool,
        belirsiz_ascii: bool,
    ) -> Option<Vec<Analiz>> {
        let normal_katman = normal
            .iter()
            .map(|a| self.sozluk_katmani(a))
            .max()
            .unwrap_or(0);
        if normal_katman < 2 {
            let normal_turkce = normal.iter().any(|a| !a.kok.is_ascii());
            let ust_adaylar: Vec<Analiz> = self
                .cozumle_ascii(kelime)
                .into_iter()
                .filter(|a| {
                    if !kesmeli && kucuk_bas && matches!(a.tur, Tur::OzelIsim | Tur::Kisaltma) {
                        return false;
                    }
                    let katman = self.sozluk_katmani(a);
                    katman > normal_katman
                        || (katman == 1
                            && normal_katman == 1
                            && !normal_turkce
                            && !a.kok.is_ascii())
                })
                .collect();
            if !ust_adaylar.is_empty() {
                // Hem `katman == 2` hem `katman == 1` varsa doğrulanmış (`2`) katmanı koru.
                let azami = ust_adaylar
                    .iter()
                    .map(|a| self.sozluk_katmani(a))
                    .max()
                    .unwrap_or(0);
                let secilen_ust: Vec<Analiz> = ust_adaylar
                    .into_iter()
                    .filter(|a| self.sozluk_katmani(a) == azami)
                    .collect();
                return Some(secilen_ust);
            }
        }

        // `Corum'dan`, `Mus'tan`: büyük harfli + kesmeli ASCII girdide `normal` yalnızca cins isim
        // (`corum`, `mus`) bulabildiyse, doğrulanmış sözlükteki Türkçe harfli özel ismi (`Çorum`, `Muş`) seç.
        if belirsiz_ascii && !kucuk_bas && kesmeli && normal.iter().all(|a| a.tur == Tur::Isim) {
            let ozel_ascii: Vec<Analiz> = self
                .cozumle_ascii(kelime)
                .into_iter()
                .filter(|a| {
                    matches!(a.tur, Tur::OzelIsim | Tur::Kisaltma)
                        && !a.kok.is_ascii()
                        && self.sozluk_katmani(a) == 2
                })
                .collect();
            if !ozel_ascii.is_empty() {
                return Some(ozel_ascii);
            }
        }
        None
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
        let kesmeli = kelime.chars().any(kesme_mi);
        let belirsiz_ascii = kelime.is_ascii() && ascii_katlanabilir_mi(kelime);

        if let Some(secilen) =
            self.esnek_oncelikli_adaylar(kelime, &normal, kucuk_bas, kesmeli, belirsiz_ascii)
        {
            let yuzey = self.adaylardan_yuzey(kelime, &secilen);
            return (secilen, yuzey, true);
        }

        let yalniz_zayif = belirsiz_ascii
            && normal.iter().all(|a| {
                a.lemma.chars().any(ses::sapkali_mi)
                    || (!kesmeli && kucuk_bas && matches!(a.tur, Tur::OzelIsim | Tur::Kisaltma))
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
                        && !(!kesmeli
                            && kucuk_bas
                            && matches!(a.tur, Tur::OzelIsim | Tur::Kisaltma))
                })
                .collect();
            if !guclu.is_empty() {
                let yuzey = self.adaylardan_yuzey(kelime, &guclu);
                return (guclu, yuzey, true);
            }
        }

        // `ahlakin`, `insanin`, `vatanin`: şapkasız kayıtlı nispet `-i` sıfatı kalın ünlülü isim kökünü gölgelemesin.
        if belirsiz_ascii
            && normal
                .iter()
                .all(|a| a.tur == Tur::Sifat && a.kok.ends_with('i') && !a.ekler.is_empty())
        {
            let ek_isimler: Vec<Analiz> = self
                .cozumle_ascii(kelime)
                .into_iter()
                .filter(|b| {
                    b.tur == Tur::Isim
                        && (!b.kok.is_ascii() || b.ekler.iter().any(|e| !e.yuzey.is_ascii()))
                        && normal
                            .iter()
                            .any(|a| a.kok.strip_suffix('i') == Some(b.kok.as_str()))
                })
                .collect();
            if !ek_isimler.is_empty() {
                let mut birlesik = ek_isimler;
                for a in normal {
                    if !birlesik.contains(&a) {
                        birlesik.push(a);
                    }
                }
                let yuzey = self.adaylardan_yuzey(kelime, &birlesik);
                return (birlesik, yuzey, true);
            }
        }

        (normal, Cow::Borrowed(kelime), false)
    }

    /// Sıfır Türkçe harfli cümlelerde kelime başına `normal ∪ esnek` aday birleşimini,
    /// başlangıç yüzeyini, aday-bazlı `(w, w3)` dizisini ve temiz-yüzey önyargısını hazırlar.
    #[allow(clippy::type_complexity)]
    fn esnek_tam_ascii_adaylar<'a>(
        &self,
        kelime: &'a str,
        delta_ascii: f32,
    ) -> (Vec<Analiz>, Cow<'a, str>, bool, Vec<(u64, u64)>, Vec<f32>) {
        let normal = self.cozumle(kelime);
        if !ascii_katlanabilir_mi(kelime) {
            let ww3 = vec![secim::yuzey_w_w3(kelime); normal.len()];
            let ek = vec![0.0f32; normal.len()];
            return (normal, Cow::Borrowed(kelime), false, ww3, ek);
        }

        let (adaylar, yuzey, onarildi) = if normal.is_empty() {
            let ascii = self.cozumle_ascii(kelime);
            if ascii.is_empty() {
                return (ascii, Cow::Borrowed(kelime), false, Vec::new(), Vec::new());
            }
            let y = self.adaylardan_yuzey(kelime, &ascii);
            (ascii, y, true)
        } else {
            let bas_buyuk = kelime.chars().next().is_some_and(char::is_uppercase);
            let kucuk_bas = kelime.chars().next().is_some_and(char::is_lowercase);
            let kesmeli = kelime.chars().any(kesme_mi);
            if let Some(secilen) =
                self.esnek_oncelikli_adaylar(kelime, &normal, kucuk_bas, kesmeli, true)
            {
                let y = self.adaylardan_yuzey(kelime, &secilen);
                (secilen, y, true)
            } else {
                let esnek = self.cozumle_ascii(kelime);
                let ortak_tier2_var = normal.iter().chain(&esnek).any(|a| {
                    self.sozluk_katmani(a) == 2 && !matches!(a.tur, Tur::OzelIsim | Tur::Kisaltma)
                });
                let mut birlesik = normal.clone();
                for a in esnek {
                    if !kesmeli
                        && !bas_buyuk
                        && ortak_tier2_var
                        && matches!(a.tur, Tur::OzelIsim | Tur::Kisaltma)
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
            let y_ij = self.analiz_yuzeyi(kelime, a);
            ww3.push(secim::yuzey_w_w3(&y_ij));
            let temiz = normal.contains(a) || y_ij == kelime;
            ek_puan.push(if temiz { delta_ascii } else { 0.0 });
        }
        (adaylar, yuzey, onarildi, ww3, ek_puan)
    }

    /// Esnek cümle çözümlemesi (iki geçişli yüzey-onarımlı Viterbi):
    /// - Durum 1 (cümlede açık Türkçe harf var): asimetrik koruma (`esnek_adaylar_detay`)
    /// - Durum 2 (cümlede sıfır Türkçe harf): `normal ∪ esnek` aday birleşimi + aday-bazlı `(w, w3)` + `DELTA_ASCII`
    #[allow(clippy::type_complexity)]
    fn esnek_cumle_coz<'a>(
        &self,
        kelimeler: &[&'a str],
        delta_ascii: f32,
    ) -> (
        Vec<Vec<Analiz>>,
        Vec<Cow<'a, str>>,
        Vec<bool>,
        Vec<Option<usize>>,
    ) {
        let turkce_harfli = cumle_turkce_harfli(kelimeler);
        let mut adaylar = Vec::with_capacity(kelimeler.len());
        let mut yuzeyler = Vec::with_capacity(kelimeler.len());
        let mut onarildi = Vec::with_capacity(kelimeler.len());
        let mut aday_w_w3 = Vec::with_capacity(kelimeler.len());
        let mut aday_ek_puan = Vec::with_capacity(kelimeler.len());

        if turkce_harfli {
            for &w in kelimeler {
                let (a, y, onar) = self.esnek_adaylar_detay(w);
                let ww3 = if onar {
                    a.iter()
                        .map(|x| secim::yuzey_w_w3(&self.analiz_yuzeyi(w, x)))
                        .collect()
                } else {
                    vec![secim::yuzey_w_w3(y.as_ref()); a.len()]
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

        let ek_dilim = (!turkce_harfli).then_some(aday_ek_puan.as_slice());
        let ilk_dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
        let c1 = secim::Cumle::new(&ilk_dilimler);
        c1.baglam_kur(&adaylar);
        let mut secilen = secim_modeli().sec_aday_yuzeyli(&c1, &adaylar, &aday_w_w3, ek_dilim);

        let mut degisti = false;
        for i in 0..kelimeler.len() {
            if !onarildi[i] {
                continue;
            }
            if let Some(secilen_dizin) = secilen[i] {
                let secilen_yuzey = self.analiz_yuzeyi(kelimeler[i], &adaylar[i][secilen_dizin]);
                if yuzeyler[i].as_ref() != secilen_yuzey {
                    yuzeyler[i] = Cow::Owned(secilen_yuzey);
                    degisti = true;
                }
            }
        }

        if kelimeler.len() > 1 && degisti {
            let yeni_dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
            let c2 = secim::Cumle::new(&yeni_dilimler);
            c2.baglam_kur(&adaylar);
            secilen = secim_modeli().sec_aday_yuzeyli(&c2, &adaylar, &aday_w_w3, ek_dilim);
            for i in 0..kelimeler.len() {
                if !onarildi[i] {
                    continue;
                }
                if let Some(secilen_dizin) = secilen[i] {
                    let secilen_yuzey =
                        self.analiz_yuzeyi(kelimeler[i], &adaylar[i][secilen_dizin]);
                    if yuzeyler[i].as_ref() != secilen_yuzey {
                        yuzeyler[i] = Cow::Owned(secilen_yuzey);
                    }
                }
            }
        }

        (adaylar, yuzeyler, onarildi, secilen)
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
    fn cozumle_sayi_ic(&self, kelime: &str, ascii: bool) -> Vec<Analiz> {
        let ham = if ascii {
            ses::esnek_kucult(kelime).replace('’', "'")
        } else {
            ses::kucult(kelime).replace('’', "'")
        };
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
        let adaylar = if ascii {
            self.coz_ascii(&cozulecek, None)
        } else {
            self.coz(&cozulecek, None)
        };
        adaylar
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
        if noktali_kisaltma {
            for ters_uyum in [false, true] {
                let Some(gecici) = sozluk::kisaltma(&on, ters_uyum) else {
                    break;
                };
                let r: Vec<Analiz> = self
                    .coz_ascii(&duz, Some(&gecici))
                    .into_iter()
                    .filter(|a| a.tur == Tur::Kisaltma && govde_tutar(a))
                    .collect();
                if !r.is_empty() {
                    return r;
                }
            }
            return Vec::new();
        }
        let Some(gecici) = sozluk::ozel_isim(&on) else {
            return Vec::new();
        };
        let r: Vec<Analiz> = self
            .coz_ascii(&duz, Some(&gecici))
            .into_iter()
            .filter(|a| a.tur == Tur::OzelIsim && govde_tutar(a))
            .collect();
        if !r.is_empty() {
            return r;
        }
        // OOV kesmeli özel isimde ASCII ünlü (`i/ı`, `o/ö`, `u/ü`) ve son ünsüz (`c/ç`) belirsizliğini dene.
        let son_unlu_ters = {
            let mut h: Vec<char> = gecici.kok.chars().collect();
            if let Some(pos) = h.iter().rposition(|&c| unlu_mu(c)) {
                let yeni = match h[pos] {
                    'i' => Some('ı'),
                    'o' => Some('ö'),
                    'u' => Some('ü'),
                    _ => None,
                };
                yeni.map(|yc| {
                    h[pos] = yc;
                    h.into_iter().collect::<String>()
                })
            } else {
                None
            }
        };
        for taban in [Some(gecici.kok.clone()), son_unlu_ters]
            .into_iter()
            .flatten()
        {
            for c_sert in [false, taban.ends_with('c')] {
                if taban == gecici.kok && !c_sert {
                    continue;
                }
                let ok = if c_sert {
                    format!("{}ç", &taban[..taban.len() - 1])
                } else {
                    taban.clone()
                };
                let mut alt = gecici.clone();
                alt.okunus = Some(ok);
                let r2: Vec<Analiz> = self
                    .coz_ascii(&duz, Some(&alt))
                    .into_iter()
                    .filter(|a| a.tur == Tur::OzelIsim && govde_tutar(a))
                    .collect();
                if !r2.is_empty() {
                    return r2;
                }
            }
        }
        Vec::new()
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
            let dogrudan = (gecici.is_none() && bas == bas_ascii)
                .then(|| self.sozluk.govdeler.get(bas))
                .flatten();
            let anahtarlar = if gecici.is_some() {
                &[][..]
            } else {
                self.sozluk
                    .ascii_govdeler
                    .get(&bas_ascii)
                    .map_or(&[][..], Vec::as_slice)
            };
            if dogrudan.is_none() && anahtarlar.is_empty() && gecici_govde.is_none() {
                continue;
            }
            let sozluk_govdeleri = dogrudan.into_iter().flatten().chain(
                anahtarlar
                    .iter()
                    .filter(|y| ses::esnek_uyumlu(bas, y))
                    .filter_map(|y| self.sozluk.govdeler.get(y))
                    .flatten(),
            );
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
}
