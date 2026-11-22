//! ASCII/diacritic-tolerant two-pass flexible sentence disambiguation.

use std::borrow::Cow;

use crate::automaton::Analiz;
use crate::disambig::{Cumle, secim_modeli, yuzey_w_w3};
use crate::lexicon::Tur;
use crate::normalize::{adaylardan_yuzey, analiz_yuzeyi};
use crate::phonology::{ascii_katlanabilir_mi, cumle_turkce_harfli, kesme_mi, sapkali_mi};

use super::Cozumleyici;

/// Sıfır Türkçe harfli cümlelerde sözlükte doğrudan çözümlenen temiz yüzey adayları için eşitlik bozma önyargısı.
pub(crate) const DELTA_ASCII: f32 = 0.75;

impl Cozumleyici {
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
    pub(crate) fn esnek_adaylar_detay<'a>(
        &self,
        kelime: &'a str,
    ) -> (Vec<Analiz>, Cow<'a, str>, bool) {
        let normal = self.cozumle(kelime);
        if normal.is_empty() {
            let ascii = self.cozumle_ascii(kelime);
            if ascii.is_empty() {
                return (ascii, Cow::Borrowed(kelime), false);
            }
            let yuzey = adaylardan_yuzey(&self.sozluk, kelime, &ascii);
            return (ascii, yuzey, true);
        }
        let kucuk_bas = kelime.chars().next().is_some_and(char::is_lowercase);
        let kesmeli = kelime.chars().any(kesme_mi);
        let belirsiz_ascii = kelime.is_ascii() && ascii_katlanabilir_mi(kelime);

        if let Some(secilen) =
            self.esnek_oncelikli_adaylar(kelime, &normal, kucuk_bas, kesmeli, belirsiz_ascii)
        {
            let yuzey = adaylardan_yuzey(&self.sozluk, kelime, &secilen);
            return (secilen, yuzey, true);
        }

        let yalniz_zayif = belirsiz_ascii
            && normal.iter().all(|a| {
                a.lemma.chars().any(sapkali_mi)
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
                        && !a.lemma.chars().any(sapkali_mi)
                        && !(!kesmeli
                            && kucuk_bas
                            && matches!(a.tur, Tur::OzelIsim | Tur::Kisaltma))
                })
                .collect();
            if !guclu.is_empty() {
                let yuzey = adaylardan_yuzey(&self.sozluk, kelime, &guclu);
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
                let yuzey = adaylardan_yuzey(&self.sozluk, kelime, &birlesik);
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
            let ww3 = vec![yuzey_w_w3(kelime); normal.len()];
            let ek = vec![0.0f32; normal.len()];
            return (normal, Cow::Borrowed(kelime), false, ww3, ek);
        }

        let (adaylar, yuzey, onarildi) = if normal.is_empty() {
            let ascii = self.cozumle_ascii(kelime);
            if ascii.is_empty() {
                return (ascii, Cow::Borrowed(kelime), false, Vec::new(), Vec::new());
            }
            let y = adaylardan_yuzey(&self.sozluk, kelime, &ascii);
            (ascii, y, true)
        } else {
            let bas_buyuk = kelime.chars().next().is_some_and(char::is_uppercase);
            let kucuk_bas = kelime.chars().next().is_some_and(char::is_lowercase);
            let kesmeli = kelime.chars().any(kesme_mi);
            if let Some(secilen) =
                self.esnek_oncelikli_adaylar(kelime, &normal, kucuk_bas, kesmeli, true)
            {
                let y = adaylardan_yuzey(&self.sozluk, kelime, &secilen);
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
            let y_ij = analiz_yuzeyi(&self.sozluk, kelime, a);
            ww3.push(yuzey_w_w3(&y_ij));
            let temiz = normal.contains(a) || y_ij == kelime;
            ek_puan.push(if temiz { delta_ascii } else { 0.0 });
        }
        (adaylar, yuzey, onarildi, ww3, ek_puan)
    }

    /// Esnek cümle çözümlemesi (iki geçişli yüzey-onarımlı Viterbi):
    /// - Durum 1 (cümlede açık Türkçe harf var): asimetrik koruma (`esnek_adaylar_detay`)
    /// - Durum 2 (cümlede sıfır Türkçe harf): `normal ∪ esnek` aday birleşimi + aday-bazlı `(w, w3)` + `DELTA_ASCII`
    #[allow(clippy::type_complexity)]
    pub(crate) fn esnek_cumle_coz<'a>(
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
                        .map(|x| yuzey_w_w3(&analiz_yuzeyi(&self.sozluk, w, x)))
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

        let ek_dilim = (!turkce_harfli).then_some(aday_ek_puan.as_slice());
        let ilk_dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
        let c1 = Cumle::new(&ilk_dilimler);
        c1.baglam_kur(&adaylar);
        let mut secilen = secim_modeli().sec_aday_yuzeyli(&c1, &adaylar, &aday_w_w3, ek_dilim);

        let mut degisti = false;
        for i in 0..kelimeler.len() {
            if !onarildi[i] {
                continue;
            }
            if let Some(secilen_dizin) = secilen[i] {
                let secilen_yuzey =
                    analiz_yuzeyi(&self.sozluk, kelimeler[i], &adaylar[i][secilen_dizin]);
                if yuzeyler[i].as_ref() != secilen_yuzey {
                    yuzeyler[i] = Cow::Owned(secilen_yuzey);
                    degisti = true;
                }
            }
        }

        if kelimeler.len() > 1 && degisti {
            let yeni_dilimler: Vec<&str> = yuzeyler.iter().map(Cow::as_ref).collect();
            let c2 = Cumle::new(&yeni_dilimler);
            c2.baglam_kur(&adaylar);
            secilen = secim_modeli().sec_aday_yuzeyli(&c2, &adaylar, &aday_w_w3, ek_dilim);
            for i in 0..kelimeler.len() {
                if !onarildi[i] {
                    continue;
                }
                if let Some(secilen_dizin) = secilen[i] {
                    let secilen_yuzey =
                        analiz_yuzeyi(&self.sozluk, kelimeler[i], &adaylar[i][secilen_dizin]);
                    if yuzeyler[i].as_ref() != secilen_yuzey {
                        yuzeyler[i] = Cow::Owned(secilen_yuzey);
                    }
                }
            }
        }

        (adaylar, yuzeyler, onarildi, secilen)
    }
}
