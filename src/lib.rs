//! kokek: Türkçe morfolojik çözümleyici.
//!
//! `kitaplarımızdan` → `kitap+lar+ımız+dan`. Sözlük ve ek kuralları Zemberek-NLP'den
//! (Apache-2.0) uyarlanmıştır; bkz. `NOTICE`.

pub mod bolutleme;
pub mod morfotaktik;
pub mod secim;
pub mod ses;
pub mod sozluk;

use morfotaktik::{Durum, Gecmis, I_ADJ, baslangic, bitebilir, ek_biti, gecisler, turetme_mi};
use ses::{Baglam, eslestir, unlu_mu};
use sozluk::{Govde, Kok, Sozluk, Tur};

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
        let mut tur = self.tur;
        for e in &self.ekler {
            tur = match e.kimlik {
                "Become" | "Acquire" | "Caus" | "Pass" | "Able" | "Unable" | "EverSince"
                | "Repeat" | "Almost" | "Hastily" | "Stay" | "Start" => Tur::Fiil,
                "Ness" | "Dim" | "Inf1" | "Inf2" | "Inf3" | "ActOf" | "NotState" => Tur::Isim,
                "With" | "Without" | "Rel" | "Related" | "FitFor" | "JustLike" | "Agt"
                | "FeelLike" | "PastPart" | "FutPart" | "NarrPart" | "PresPart" | "AorPart" => {
                    Tur::Sifat
                }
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
            };
        }
        tur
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
        let Some(kesme) = ham.chars().position(kesme_mi) else {
            return self.coz(&ham, None);
        };
        // Zemberek analyzeWordsWithApostrophe: kesmeler silinip çözümlenir; isim olup ya
        // gövdesi kesmeden önceki parça olan ya da 3. tekil iyelik içeren okumalar kalır
        // (Ankara'ya, kitab'a, Bankası'nın).
        if kesme == 0 || kesme == ham.chars().count() - 1 {
            return Vec::new();
        }
        let duz: String = ham.chars().filter(|&c| !kesme_mi(c)).collect();
        let duz_s = ses::sapkasiz(&duz);
        let on: String = ham.chars().take(kesme).collect();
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
        let ek_uz: usize = a.ekler.iter().map(|e| e.yuzey.len()).sum();
        let Some(govde) = govde_kaynagi.get(..govde_kaynagi.len().saturating_sub(ek_uz)) else {
            continue;
        };
        let mut onek = govde.to_string();
        for (j, e) in a.ekler.iter().enumerate() {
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
                    ekler: a.ekler[j + 1..].to_vec(),
                    ..a.clone()
                },
                &mut v,
            );
        }
    }
    if !duz.is_empty() && duz.chars().all(char::is_alphabetic) {
        let tur = analizler.first().map_or(Tur::OzelIsim, |a| a.tur);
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
            sonraki_h.sifattan_isim =
                kimlik.is_empty() && d == Durum::SKok && sonraki == Durum::Kok;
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
                sonraki_h.fiil_bas = yol.len();
                sonraki_h.zamir_fiil = sonraki == Durum::PFiil;
                sonraki_h.fiil_once = son_ek;
            }
            _ => {}
        }
        // Boş kalıp (A3sg, Pnon gibi) ya da ünlüden sonra düşen tek ünlülü ek (ki + I):
        // Zemberek'te ikisi de yüzeysiz geçiştir.
        // Zemberek LastDerivationIs: her türetme son türetmeyi değiştirir.
        if turetme_mi(kimlik, d, sonraki) {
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
}
