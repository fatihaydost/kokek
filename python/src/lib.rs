//! kokek'in Python bağlayıcısı. Çalışma sırasında GIL bırakılır, nesne iş parçacıkları arasında
//! paylaşılabilir. Konumlar Python dizinleriyle uyumlu olsun diye karakter cinsindendir.

use std::sync::RwLock;

use kokek_cekirdek::bolutleme::{self, ParcaTuru};
use kokek_cekirdek::secim::tur_adi;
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

/// Sözlük dışı kelimeler için yüksek kesinlikli yedek arama kökü üretir.
#[pyfunction]
fn yedek_arama_koku(py: Python<'_>, kelime: &str) -> String {
    py.detach(|| kokek_cekirdek::yedek_arama_koku(kelime))
}

/// Çözümleyici. İlk oluşturma sözlüğü yükler (~100 ms); nesne yeniden kullanılmalı.
#[pyclass(frozen)]
struct Cozumleyici(RwLock<kokek_cekirdek::Cozumleyici>);

impl Cozumleyici {
    fn tek_kok(
        ic: &kokek_cekirdek::Cozumleyici,
        kelime: &str,
        esnek: bool,
    ) -> Option<String> {
        let parca = bolutleme::parcalar(kelime)
            .into_iter()
            .find(|p| matches!(p.tur, ParcaTuru::Kelime | ParcaTuru::Sayi))?;
        let mut secimler = if esnek {
            ic.cumle_esnek(&[parca.metin])
        } else {
            ic.cumle(&[parca.metin])
        };
        Some(match secimler.pop().flatten() {
            Some(a) => a.kok,
            None => kokek_cekirdek::yedek_arama_koku(parca.metin),
        })
    }

    fn metin_arama_kokleri(
        ic: &kokek_cekirdek::Cozumleyici,
        metin: &str,
        esnek: bool,
    ) -> Vec<String> {
        let cumle_listesi = bolutleme::cumle_parcalari(metin);
        let mut terimler = Vec::new();
        for (_cumle, parca_listesi) in cumle_listesi {
            let yuzeyler: Vec<&str> = parca_listesi.iter().map(|p| p.metin).collect();
            let secimler = if esnek {
                ic.cumle_esnek(&yuzeyler)
            } else {
                ic.cumle(&yuzeyler)
            };
            for (parca, secim) in parca_listesi.into_iter().zip(secimler) {
                if !matches!(parca.tur, ParcaTuru::Kelime | ParcaTuru::Sayi) {
                    continue;
                }
                match secim {
                    Some(a) => terimler.push(a.kok),
                    None => terimler.push(kokek_cekirdek::yedek_arama_koku(parca.metin)),
                }
            }
        }
        terimler
    }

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
                let okumalar = if esnek {
                    ic.cumle_tam_esnek(&yuzeyler)
                } else {
                    ic.cumle_tam(&yuzeyler)
                };
                parca_listesi
                    .into_iter()
                    .zip(okumalar)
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

    /// Tek kelimenin arama kökünü döndürür; kelime veya sayı parçası yoksa `None`.
    #[pyo3(signature = (kelime, esnek = false))]
    fn kok(&self, py: Python<'_>, kelime: &str, esnek: bool) -> Option<String> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::tek_kok(&ic, kelime, esnek)
        })
    }

    /// Ham metindeki kelime ve sayıların bağlamsal arama köklerini (ve sözlük dışı yedek köklerini)
    /// sırasını ve tekrar sıklığını (`TF`) koruyarak döndürür.
    #[pyo3(signature = (metin, esnek = false))]
    fn arama_kokleri(&self, py: Python<'_>, metin: &str, esnek: bool) -> Vec<String> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::metin_arama_kokleri(&ic, metin, esnek)
        })
    }

    /// Belge listesini tek GIL bırakma geçişiyle BM25 arama kökü dizilerine çevirir.
    #[pyo3(signature = (metinler, esnek = false))]
    fn arama_kokleri_toplu(
        &self,
        py: Python<'_>,
        metinler: Vec<String>,
        esnek: bool,
    ) -> Vec<Vec<String>> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            metinler
                .iter()
                .map(|m| Self::metin_arama_kokleri(&ic, m, esnek))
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
    m.add_function(wrap_pyfunction!(yedek_arama_koku, m)?)?;
    Ok(())
}
