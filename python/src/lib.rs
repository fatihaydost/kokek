//! kokek'in Python bağlayıcısı. Çalışma sırasında GIL bırakılır, nesne iş parçacıkları arasında
//! paylaşılabilir. Konumlar Python dizinleriyle uyumlu olsun diye karakter cinsindendir.

use std::borrow::Cow;
use std::sync::RwLock;

use kokek_cekirdek::bolutleme::{self, ParcaTuru};
use kokek_cekirdek::secim::tur_adi;
use kokek_cekirdek::ses::unlu_mu;
use pyo3::prelude::*;

#[pyclass(frozen, get_all)]
#[derive(Clone)]
struct Analiz {
    kok: String,
    /// Sözlükteki yazım (kâğıt).
    sozluk: String,
    tur: &'static str,
    /// Yapım ekleri izlendikten sonraki türemiş sözcük türü.
    son_tur: &'static str,
    /// (ek kimliği, yüzey) çiftleri.
    ekler: Vec<(&'static str, String)>,
    bolutleme: String,
}

#[pymethods]
impl Analiz {
    fn __repr__(&self) -> String {
        if self.son_tur == self.tur {
            format!("Analiz({}, {})", self.bolutleme, self.tur)
        } else {
            format!("Analiz({}, {}->{})", self.bolutleme, self.tur, self.son_tur)
        }
    }
}

impl From<kokek_cekirdek::Analiz> for Analiz {
    fn from(a: kokek_cekirdek::Analiz) -> Self {
        let son_tur = tur_adi(a.son_tur());
        let bolutleme = a.bolutleme();
        Analiz {
            bolutleme,
            tur: tur_adi(a.tur),
            son_tur,
            ekler: a.ekler.into_iter().map(|e| (e.kimlik, e.yuzey)).collect(),
            kok: a.kok,
            sozluk: a.lemma,
        }
    }
}

#[pyclass(frozen, get_all)]
#[derive(Clone)]
struct Parca {
    metin: String,
    bas: usize,
    son: usize,
    tur: &'static str,
}

#[pymethods]
impl Parca {
    fn __repr__(&self) -> String {
        format!(
            "Parca({:?}, {}, {}, {})",
            self.metin, self.bas, self.son, self.tur
        )
    }
}

#[pyclass(frozen, get_all)]
#[derive(Clone)]
struct Kelime {
    metin: String,
    bas: usize,
    son: usize,
    tur: &'static str,
    /// En derin sözlük kökü; çözülemeyen kelimede ve noktalamada `None`.
    kok: Option<String>,
    /// UD tarzı lemma; bilinmeyen kelimede kelimenin kendisi, noktalamada `None`.
    lemma: Option<String>,
    /// UD evrensel sözcük türü.
    upos: &'static str,
    /// UPOS'la uyumlu çözümleme.
    analiz: Option<Analiz>,
}

#[pymethods]
impl Kelime {
    fn __repr__(&self) -> String {
        format!(
            "Kelime({:?}, kok={:?}, lemma={:?})",
            self.metin, self.kok, self.lemma
        )
    }
}

fn tur_yazi(t: ParcaTuru) -> &'static str {
    match t {
        ParcaTuru::Kelime => "kelime",
        ParcaTuru::Sayi => "sayi",
        ParcaTuru::Noktalama => "noktalama",
        ParcaTuru::Adres => "adres",
    }
}

/// Artan bayt konumlarını tek geçişte karakter konumuna çeviren hafif imleç (`O(1)` ek bellek).
struct BaytKarakterImleci<'a> {
    metin: &'a str,
    bayt: usize,
    karakter: usize,
}

impl<'a> BaytKarakterImleci<'a> {
    fn yeni(metin: &'a str) -> Self {
        Self {
            metin,
            bayt: 0,
            karakter: 0,
        }
    }

    fn cevir(&mut self, hedef_bayt: usize) -> usize {
        debug_assert!(hedef_bayt >= self.bayt && hedef_bayt <= self.metin.len());
        if hedef_bayt < self.bayt {
            self.bayt = 0;
            self.karakter = 0;
        }
        if hedef_bayt > self.bayt {
            self.karakter += self.metin[self.bayt..hedef_bayt].chars().count();
            self.bayt = hedef_bayt;
        }
        self.karakter
    }
}

fn turkce_bas_buyut(s: &str) -> String {
    let mut harfler = s.chars();
    let Some(ilk) = harfler.next() else {
        return String::new();
    };
    let mut cikti = String::with_capacity(s.len() + 2);
    match ilk {
        'i' => cikti.push('İ'),
        'ı' => cikti.push('I'),
        c => cikti.extend(c.to_uppercase()),
    }
    cikti.push_str(harfler.as_str());
    cikti
}

fn govde_adaylari(kok: &str) -> Vec<String> {
    let mut adaylar = vec![kok.to_string()];
    let harfler: Vec<char> = kok.chars().collect();
    if harfler.len() > 1 && harfler.last().copied().is_some_and(unlu_mu) {
        adaylar.push(harfler[..harfler.len() - 1].iter().collect());
    }
    for yumusa in [false, true] {
        for dusur in [false, true] {
            for ikizle in [false, true] {
                if !(yumusa || dusur || ikizle) {
                    continue;
                }
                let mut h = harfler.clone();
                if yumusa && !h.is_empty() {
                    let n = h.len();
                    let onceki = if n >= 2 { h[n - 2] } else { ' ' };
                    h[n - 1] = match h[n - 1] {
                        'p' => 'b',
                        'ç' => 'c',
                        't' => 'd',
                        'k' if onceki == 'n' => 'g',
                        'g' if onceki == 'n' => 'g',
                        'k' | 'g' => 'ğ',
                        c => c,
                    };
                }
                if dusur {
                    let Some(i) = h.iter().rposition(|&c| unlu_mu(c)) else {
                        continue;
                    };
                    h.remove(i);
                }
                if ikizle {
                    let Some(&son) = h.last() else {
                        continue;
                    };
                    h.push(son);
                }
                let g: String = h.into_iter().collect();
                if !g.is_empty() && !adaylar.contains(&g) {
                    adaylar.push(g);
                }
            }
        }
    }
    adaylar
}

/// ASCII/esnek kipte seçilen `Analiz`'in Türkçe yüzey biçimini üretir (`"kitabini"` → `"kitabını"`).
fn turkce_yuzey_onar<'a>(
    c: &kokek_cekirdek::Cozumleyici,
    kelime: &'a str,
    secim: &kokek_cekirdek::Analiz,
) -> Cow<'a, str> {
    if c.cozumle(kelime).contains(secim) {
        return Cow::Borrowed(kelime);
    }
    let ek_dizisi: String = secim.ekler.iter().map(|e| e.yuzey.as_str()).collect();
    let buyuk_bas = kelime.chars().next().is_some_and(char::is_uppercase);
    let kesmeli = kelime.contains('\'') || kelime.contains('’');

    for ham_govde in govde_adaylari(&secim.kok) {
        let govde = if buyuk_bas {
            turkce_bas_buyut(&ham_govde)
        } else {
            ham_govde
        };
        if kesmeli && !ek_dizisi.is_empty() {
            let kesmeli_aday = format!("{govde}'{ek_dizisi}");
            if c.cozumle(&kesmeli_aday).contains(secim) {
                return Cow::Owned(kesmeli_aday);
            }
        }
        let duz_aday = format!("{govde}{ek_dizisi}");
        if c.cozumle(&duz_aday).contains(secim) {
            return Cow::Owned(duz_aday);
        }
    }
    Cow::Borrowed(kelime)
}

/// Sözcük ve noktalama parçaları (karakter konumlarıyla).
#[pyfunction]
fn parcalar(py: Python<'_>, metin: &str) -> Vec<Parca> {
    py.detach(|| {
        let mut imlec = BaytKarakterImleci::yeni(metin);
        bolutleme::parcalar(metin)
            .into_iter()
            .map(|p| {
                let bas = imlec.cevir(p.bas);
                let son = imlec.cevir(p.son);
                Parca {
                    metin: p.metin.to_string(),
                    bas,
                    son,
                    tur: tur_yazi(p.tur),
                }
            })
            .collect()
    })
}

/// Metni cümlelere böler.
#[pyfunction]
fn cumleler(py: Python<'_>, metin: &str) -> Vec<String> {
    py.detach(|| {
        bolutleme::cumleler(metin)
            .into_iter()
            .map(str::to_string)
            .collect()
    })
}

/// Çözümleyici. İlk oluşturma sözlüğü yükler (~100 ms); nesne yeniden kullanılmalı.
#[pyclass(frozen)]
struct Cozumleyici(RwLock<kokek_cekirdek::Cozumleyici>);

impl Cozumleyici {
    fn kelime_cozumle(ic: &kokek_cekirdek::Cozumleyici, kelime: &str, esnek: bool) -> Vec<Analiz> {
        let liste = if esnek {
            ic.cozumle_ascii(kelime)
        } else {
            ic.cozumle(kelime)
        };
        liste.into_iter().map(Analiz::from).collect()
    }

    fn metin_cozumle(
        ic: &kokek_cekirdek::Cozumleyici,
        metin: &str,
        esnek: bool,
    ) -> Vec<Vec<Kelime>> {
        let mut imlec = BaytKarakterImleci::yeni(metin);
        bolutleme::cumle_parcalari(metin)
            .into_iter()
            .map(|(_cumle, parca_listesi)| {
                let yuzeyler: Vec<&str> = parca_listesi.iter().map(|x| x.metin).collect();
                if !esnek {
                    return parca_listesi
                        .into_iter()
                        .zip(ic.cumle_tam(&yuzeyler))
                        .map(|(x, o)| {
                            let bas = imlec.cevir(x.bas);
                            let son = imlec.cevir(x.son);
                            Kelime {
                                metin: x.metin.to_string(),
                                bas,
                                son,
                                tur: tur_yazi(x.tur),
                                kok: o.analiz.as_ref().map(|a| a.kok.clone()),
                                lemma: o.lemma.map(|l| l.kok),
                                upos: o.upos,
                                analiz: o.analiz.map(Analiz::from),
                            }
                        })
                        .collect();
                }

                let esnek_secimler = ic.cumle_esnek(&yuzeyler);
                let onarilmis: Vec<Cow<'_, str>> = yuzeyler
                    .iter()
                    .zip(&esnek_secimler)
                    .map(|(&w, secim)| match secim {
                        Some(a) => turkce_yuzey_onar(ic, w, a),
                        None => Cow::Borrowed(w),
                    })
                    .collect();
                let onarilmis_dilimler: Vec<&str> = onarilmis.iter().map(Cow::as_ref).collect();
                let okumalar = ic.cumle_tam(&onarilmis_dilimler);

                parca_listesi
                    .into_iter()
                    .zip(okumalar.into_iter().zip(esnek_secimler))
                    .map(|(x, (o, yedek_secim))| {
                        let bas = imlec.cevir(x.bas);
                        let son = imlec.cevir(x.son);
                        let tam_cozuldu = o.analiz.is_some();
                        let secilen = o.analiz.or(yedek_secim);
                        let lemma = if tam_cozuldu {
                            o.lemma.map(|l| l.kok)
                        } else if let Some(ref a) = secilen {
                            Some(a.kok.clone())
                        } else {
                            o.lemma.map(|l| l.kok)
                        };
                        Kelime {
                            metin: x.metin.to_string(),
                            bas,
                            son,
                            tur: tur_yazi(x.tur),
                            kok: secilen.as_ref().map(|a| a.kok.clone()),
                            lemma,
                            upos: o.upos,
                            analiz: secilen.map(Analiz::from),
                        }
                    })
                    .collect()
            })
            .collect()
    }
}

#[pymethods]
impl Cozumleyici {
    #[new]
    #[pyo3(signature = (sozluk = None))]
    fn new(py: Python<'_>, sozluk: Option<&str>) -> Self {
        let ic = py.detach(|| {
            let mut c = kokek_cekirdek::Cozumleyici::new();
            if let Some(satirlar) = sozluk {
                c.sozluk_ekle(satirlar);
            }
            c
        });
        Cozumleyici(RwLock::new(ic))
    }

    /// Yüklü sözlükteki toplam kök sayısı.
    #[getter]
    fn kok_sayisi(&self) -> usize {
        self.0.read().unwrap().kok_sayisi()
    }

    /// Zemberek `.dict` biçimindeki özel sözlük satırlarını ekler; yeni eklenen kök sayısını döner.
    fn sozluk_ekle(&self, py: Python<'_>, satirlar: &str) -> usize {
        py.detach(|| self.0.write().unwrap().sozluk_ekle(satirlar))
    }

    /// Kelimenin olası bütün çözümlemeleri.
    fn cozumle(&self, py: Python<'_>, kelime: &str) -> Vec<Analiz> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::kelime_cozumle(&ic, kelime, false)
        })
    }

    /// Türkçe harflerin ASCII karşılıklarıyla yazıldığı kelimenin olası çözümlemeleri.
    fn cozumle_ascii(&self, py: Python<'_>, kelime: &str) -> Vec<Analiz> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::kelime_cozumle(&ic, kelime, true)
        })
    }

    /// Kelime listesini tek GIL bırakma geçişiyle topluca çözümler.
    #[pyo3(signature = (kelimeler, esnek = false))]
    fn cozumle_toplu(
        &self,
        py: Python<'_>,
        kelimeler: Vec<String>,
        esnek: bool,
    ) -> Vec<Vec<Analiz>> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            kelimeler
                .iter()
                .map(|k| Self::kelime_cozumle(&ic, k, esnek))
                .collect()
        })
    }

    /// Ham metni çözümler: cümle listesi, her cümle `Kelime` listesi (belirsizlik giderilmiş).
    #[pyo3(signature = (metin, esnek = false))]
    fn metin(&self, py: Python<'_>, metin: &str, esnek: bool) -> Vec<Vec<Kelime>> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::metin_cozumle(&ic, metin, esnek)
        })
    }

    /// Metin listesini tek GIL bırakma geçişiyle topluca çözümler.
    #[pyo3(signature = (metinler, esnek = false))]
    fn metin_toplu(
        &self,
        py: Python<'_>,
        metinler: Vec<String>,
        esnek: bool,
    ) -> Vec<Vec<Vec<Kelime>>> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            metinler
                .iter()
                .map(|m| Self::metin_cozumle(&ic, m, esnek))
                .collect()
        })
    }
}

#[pymodule]
fn kokek(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Cozumleyici>()?;
    m.add_class::<Analiz>()?;
    m.add_class::<Kelime>()?;
    m.add_class::<Parca>()?;
    m.add_function(wrap_pyfunction!(parcalar, m)?)?;
    m.add_function(wrap_pyfunction!(cumleler, m)?)?;
    Ok(())
}
