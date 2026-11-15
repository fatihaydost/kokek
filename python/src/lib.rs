//! kokek'in Python bağlayıcısı. Çalışma sırasında GIL bırakılır, nesne iş parçacıkları arasında
//! paylaşılabilir. Konumlar Python dizinleriyle uyumlu olsun diye karakter cinsindendir.
//! Birincil API İngilizcedir (`Analyzer`, `Analysis`, `Token`, `Span`); Türkçe adlar
//! (`Cozumleyici`, `Analiz`, `Kelime`, `Parca` vb.) birebir geriye dönük uyumlu takma addır.

use std::sync::RwLock;

use kokek_cekirdek::bolutleme::{self, ParcaTuru};
use kokek_cekirdek::secim::tur_adi;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

#[pyclass(frozen, module = "kokek")]
#[derive(Clone)]
struct Analysis {
    kok: String,
    govde: String,
    sozluk: String,
    tur: &'static str,
    son_tur: &'static str,
    ekler: Vec<(&'static str, String)>,
    bolutleme: String,
}

#[pymethods]
impl Analysis {
    #[getter]
    fn root(&self) -> &str {
        &self.kok
    }

    #[getter]
    fn kok(&self) -> &str {
        &self.kok
    }

    #[getter]
    fn stem(&self) -> &str {
        &self.govde
    }

    #[getter]
    fn govde(&self) -> &str {
        &self.govde
    }

    #[getter]
    fn dictionary_form(&self) -> &str {
        &self.sozluk
    }

    #[getter]
    fn lemma(&self) -> &str {
        &self.sozluk
    }

    #[getter]
    fn sozluk(&self) -> &str {
        &self.sozluk
    }

    #[getter]
    fn pos(&self) -> &'static str {
        self.tur
    }

    #[getter]
    fn tur(&self) -> &'static str {
        self.tur
    }

    #[getter]
    fn derived_pos(&self) -> &'static str {
        self.son_tur
    }

    #[getter]
    fn son_tur(&self) -> &'static str {
        self.son_tur
    }

    #[getter]
    fn morphemes(&self) -> Vec<(&'static str, String)> {
        self.ekler.clone()
    }

    #[getter]
    fn ekler(&self) -> Vec<(&'static str, String)> {
        self.ekler.clone()
    }

    #[getter]
    fn segmentation(&self) -> &str {
        &self.bolutleme
    }

    #[getter]
    fn bolutleme(&self) -> &str {
        &self.bolutleme
    }

    fn __repr__(&self) -> String {
        if self.son_tur == self.tur {
            format!("Analysis({}, {})", self.bolutleme, self.tur)
        } else {
            format!("Analysis({}, {}->{})", self.bolutleme, self.tur, self.son_tur)
        }
    }
}

impl From<kokek_cekirdek::Analiz> for Analysis {
    fn from(a: kokek_cekirdek::Analiz) -> Self {
        let govde = a.govde();
        let son_tur = tur_adi(a.son_tur());
        let bolutleme = a.bolutleme();
        Analysis {
            bolutleme,
            govde,
            tur: tur_adi(a.tur),
            son_tur,
            ekler: a.ekler.into_iter().map(|e| (e.kimlik, e.yuzey)).collect(),
            kok: a.kok,
            sozluk: a.lemma,
        }
    }
}

#[pyclass(frozen, module = "kokek")]
#[derive(Clone)]
struct Span {
    metin: String,
    bas: usize,
    son: usize,
    tur: &'static str,
}

#[pymethods]
impl Span {
    #[getter]
    fn text(&self) -> &str {
        &self.metin
    }

    #[getter]
    fn metin(&self) -> &str {
        &self.metin
    }

    #[getter]
    fn start(&self) -> usize {
        self.bas
    }

    #[getter]
    fn bas(&self) -> usize {
        self.bas
    }

    #[getter]
    fn end(&self) -> usize {
        self.son
    }

    #[getter]
    fn son(&self) -> usize {
        self.son
    }

    #[getter]
    fn kind(&self) -> &'static str {
        self.tur
    }

    #[getter]
    fn tur(&self) -> &'static str {
        self.tur
    }

    fn __repr__(&self) -> String {
        format!(
            "Span({:?}, {}, {}, {})",
            self.metin, self.bas, self.son, self.tur
        )
    }
}

#[pyclass(frozen, module = "kokek")]
#[derive(Clone)]
struct Token {
    metin: String,
    bas: usize,
    son: usize,
    tur: &'static str,
    kok: Option<String>,
    govde: Option<String>,
    lemma: Option<String>,
    upos: &'static str,
    analiz: Option<Analysis>,
}

#[pymethods]
impl Token {
    #[getter]
    fn text(&self) -> &str {
        &self.metin
    }

    #[getter]
    fn metin(&self) -> &str {
        &self.metin
    }

    #[getter]
    fn start(&self) -> usize {
        self.bas
    }

    #[getter]
    fn bas(&self) -> usize {
        self.bas
    }

    #[getter]
    fn end(&self) -> usize {
        self.son
    }

    #[getter]
    fn son(&self) -> usize {
        self.son
    }

    #[getter]
    fn kind(&self) -> &'static str {
        self.tur
    }

    #[getter]
    fn tur(&self) -> &'static str {
        self.tur
    }

    #[getter]
    fn root(&self) -> Option<&str> {
        self.kok.as_deref()
    }

    #[getter]
    fn kok(&self) -> Option<&str> {
        self.kok.as_deref()
    }

    #[getter]
    fn stem(&self) -> Option<&str> {
        self.govde.as_deref()
    }

    #[getter]
    fn govde(&self) -> Option<&str> {
        self.govde.as_deref()
    }

    #[getter]
    fn lemma(&self) -> Option<&str> {
        self.lemma.as_deref()
    }

    #[getter]
    fn upos(&self) -> &'static str {
        self.upos
    }

    #[getter]
    fn analysis(&self) -> Option<Analysis> {
        self.analiz.clone()
    }

    #[getter]
    fn analiz(&self) -> Option<Analysis> {
        self.analiz.clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "Token({:?}, root={:?}, stem={:?}, lemma={:?})",
            self.metin, self.kok, self.govde, self.lemma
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

fn metin_parcalari(metin: &str) -> Vec<Span> {
    let mut imlec = BaytKarakterImleci::yeni(metin);
    bolutleme::parcalar(metin)
        .into_iter()
        .map(|p| {
            let bas = imlec.cevir(p.bas);
            let son = imlec.cevir(p.son);
            Span {
                metin: p.metin.to_string(),
                bas,
                son,
                tur: tur_yazi(p.tur),
            }
        })
        .collect()
}

fn metin_cumleleri(metin: &str) -> Vec<String> {
    bolutleme::cumleler(metin)
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// Sözcük ve noktalama parçaları (karakter konumlarıyla).
#[pyfunction]
fn tokenize(py: Python<'_>, text: &str) -> Vec<Span> {
    py.detach(|| metin_parcalari(text))
}

/// Sözcük ve noktalama parçaları (`tokenize` için Türkçe takma ad).
#[pyfunction]
fn parcalar(py: Python<'_>, metin: &str) -> Vec<Span> {
    py.detach(|| metin_parcalari(metin))
}

/// Metni cümlelere böler.
#[pyfunction]
fn sentences(py: Python<'_>, text: &str) -> Vec<String> {
    py.detach(|| metin_cumleleri(text))
}

/// Metni cümlelere böler (`sentences` için Türkçe takma ad).
#[pyfunction]
fn cumleler(py: Python<'_>, metin: &str) -> Vec<String> {
    py.detach(|| metin_cumleleri(metin))
}

/// Sözlük dışı kelimeler için yüksek kesinlikli yedek arama kökü üretir.
#[pyfunction]
fn fallback_root(py: Python<'_>, word: &str) -> String {
    py.detach(|| kokek_cekirdek::yedek_arama_koku(word))
}

/// Sözlük dışı kelimeler için yüksek kesinlikli yedek arama kökü üretir (`fallback_root` takma adı).
#[pyfunction]
fn yedek_arama_koku(py: Python<'_>, kelime: &str) -> String {
    py.detach(|| kokek_cekirdek::yedek_arama_koku(kelime))
}

/// Çözümleyici. İlk oluşturma sözlüğü yükler; nesne yeniden kullanılmalı ve iş parçacıkları
/// arasında güvenle paylaşılabilir.
#[pyclass(frozen, module = "kokek")]
struct Analyzer(RwLock<kokek_cekirdek::Cozumleyici>);

impl Analyzer {
    fn tek_terim(
        ic: &kokek_cekirdek::Cozumleyici,
        kelime: &str,
        esnek: bool,
        govde_kipi: bool,
    ) -> Option<String> {
        let parca = bolutleme::parcalar(kelime)
            .into_iter()
            .find(|p| matches!(p.tur, ParcaTuru::Kelime | ParcaTuru::Sayi))?;
        Some(match (govde_kipi, esnek) {
            (false, false) => ic.kok(parca.metin),
            (false, true) => ic.kok_esnek(parca.metin),
            (true, false) => ic.govde(parca.metin),
            (true, true) => ic.govde_esnek(parca.metin),
        })
    }

    fn kelime_cozumle(
        ic: &kokek_cekirdek::Cozumleyici,
        kelime: &str,
        esnek: bool,
    ) -> Vec<Analysis> {
        let liste = if esnek {
            ic.cozumle_ascii(kelime)
        } else {
            ic.cozumle(kelime)
        };
        liste.into_iter().map(Analysis::from).collect()
    }

    fn metin_cozumle(
        ic: &kokek_cekirdek::Cozumleyici,
        metin: &str,
        esnek: bool,
    ) -> Vec<Vec<Token>> {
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
                        let analiz = o.analiz.map(Analysis::from);
                        let kok = analiz.as_ref().map(|a| a.kok.clone());
                        let govde = analiz.as_ref().map(|a| a.govde.clone());
                        Token {
                            metin: x.metin.to_string(),
                            bas,
                            son,
                            tur: tur_yazi(x.tur),
                            kok,
                            govde,
                            lemma: o.lemma.map(|l| l.kok),
                            upos: o.upos,
                            analiz,
                        }
                    })
                    .collect()
            })
            .collect()
    }
}

#[pymethods]
impl Analyzer {
    #[new]
    #[pyo3(signature = (dictionary = None, *, sozluk = None))]
    fn new(
        py: Python<'_>,
        dictionary: Option<&str>,
        sozluk: Option<&str>,
    ) -> PyResult<Self> {
        if dictionary.is_some() && sozluk.is_some() {
            return Err(PyValueError::new_err(
                "dictionary ve sozluk parametreleri aynı anda verilemez",
            ));
        }
        let ek_satirlar = dictionary.or(sozluk);
        let ic = py.detach(|| {
            let mut c = kokek_cekirdek::Cozumleyici::new();
            if let Some(satirlar) = ek_satirlar {
                c.sozluk_ekle(satirlar);
            }
            c
        });
        Ok(Analyzer(RwLock::new(ic)))
    }

    /// Yüklü sözlükteki toplam kök sayısı.
    #[getter]
    fn root_count(&self) -> usize {
        self.0.read().unwrap().kok_sayisi()
    }

    /// Yüklü sözlükteki toplam kök sayısı (`root_count` için Türkçe takma ad).
    #[getter]
    fn kok_sayisi(&self) -> usize {
        self.0.read().unwrap().kok_sayisi()
    }

    /// Zemberek `.dict` biçimindeki özel sözlük satırlarını ekler; yeni eklenen kök sayısını döner.
    fn add_dictionary(&self, py: Python<'_>, lines: &str) -> usize {
        py.detach(|| self.0.write().unwrap().sozluk_ekle(lines))
    }

    /// `add_dictionary` için Türkçe takma ad.
    fn sozluk_ekle(&self, py: Python<'_>, satirlar: &str) -> usize {
        py.detach(|| self.0.write().unwrap().sozluk_ekle(satirlar))
    }

    /// Kelimenin olası bütün çözümlemeleri.
    fn analyze(&self, py: Python<'_>, word: &str) -> Vec<Analysis> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::kelime_cozumle(&ic, word, false)
        })
    }

    /// `analyze` için Türkçe takma ad.
    fn cozumle(&self, py: Python<'_>, kelime: &str) -> Vec<Analysis> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::kelime_cozumle(&ic, kelime, false)
        })
    }

    /// Türkçe harflerin ASCII karşılıklarıyla yazıldığı kelimenin olası çözümlemeleri.
    fn analyze_ascii(&self, py: Python<'_>, word: &str) -> Vec<Analysis> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::kelime_cozumle(&ic, word, true)
        })
    }

    /// `analyze_ascii` için Türkçe takma ad.
    fn cozumle_ascii(&self, py: Python<'_>, kelime: &str) -> Vec<Analysis> {
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::kelime_cozumle(&ic, kelime, true)
        })
    }

    /// Kelime listesini tek GIL bırakma geçişiyle topluca çözümler.
    #[pyo3(signature = (words, flexible = false, *, esnek = None))]
    fn analyze_batch(
        &self,
        py: Python<'_>,
        words: Vec<String>,
        flexible: bool,
        esnek: Option<bool>,
    ) -> Vec<Vec<Analysis>> {
        let kip = esnek.unwrap_or(flexible);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            words
                .iter()
                .map(|k| Self::kelime_cozumle(&ic, k, kip))
                .collect()
        })
    }

    /// `analyze_batch` için Türkçe takma ad.
    #[pyo3(signature = (kelimeler, esnek = false, *, flexible = None))]
    fn cozumle_toplu(
        &self,
        py: Python<'_>,
        kelimeler: Vec<String>,
        esnek: bool,
        flexible: Option<bool>,
    ) -> Vec<Vec<Analysis>> {
        let kip = flexible.unwrap_or(esnek);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            kelimeler
                .iter()
                .map(|k| Self::kelime_cozumle(&ic, k, kip))
                .collect()
        })
    }

    /// Ham metni çözümler: cümle listesi, her cümle `Token` listesi (belirsizlik giderilmiş).
    #[pyo3(signature = (text, flexible = false, *, esnek = None))]
    fn analyze_text(
        &self,
        py: Python<'_>,
        text: &str,
        flexible: bool,
        esnek: Option<bool>,
    ) -> Vec<Vec<Token>> {
        let kip = esnek.unwrap_or(flexible);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::metin_cozumle(&ic, text, kip)
        })
    }

    /// `analyze_text` için Türkçe takma ad.
    #[pyo3(signature = (metin, esnek = false, *, flexible = None))]
    fn metin(
        &self,
        py: Python<'_>,
        metin: &str,
        esnek: bool,
        flexible: Option<bool>,
    ) -> Vec<Vec<Token>> {
        let kip = flexible.unwrap_or(esnek);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::metin_cozumle(&ic, metin, kip)
        })
    }

    /// Metin listesini tek GIL bırakma geçişiyle topluca çözümler.
    #[pyo3(signature = (texts, flexible = false, *, esnek = None))]
    fn analyze_text_batch(
        &self,
        py: Python<'_>,
        texts: Vec<String>,
        flexible: bool,
        esnek: Option<bool>,
    ) -> Vec<Vec<Vec<Token>>> {
        let kip = esnek.unwrap_or(flexible);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            texts
                .iter()
                .map(|m| Self::metin_cozumle(&ic, m, kip))
                .collect()
        })
    }

    /// `analyze_text_batch` için Türkçe takma ad.
    #[pyo3(signature = (metinler, esnek = false, *, flexible = None))]
    fn metin_toplu(
        &self,
        py: Python<'_>,
        metinler: Vec<String>,
        esnek: bool,
        flexible: Option<bool>,
    ) -> Vec<Vec<Vec<Token>>> {
        let kip = flexible.unwrap_or(esnek);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            metinler
                .iter()
                .map(|m| Self::metin_cozumle(&ic, m, kip))
                .collect()
        })
    }

    /// Tek kelimenin en derin arama kökünü döndürür; kelime veya sayı parçası yoksa `None`.
    #[pyo3(signature = (word, flexible = false, *, esnek = None))]
    fn root(
        &self,
        py: Python<'_>,
        word: &str,
        flexible: bool,
        esnek: Option<bool>,
    ) -> Option<String> {
        let kip = esnek.unwrap_or(flexible);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::tek_terim(&ic, word, kip, false)
        })
    }

    /// `root` için Türkçe takma ad.
    #[pyo3(signature = (kelime, esnek = false, *, flexible = None))]
    fn kok(
        &self,
        py: Python<'_>,
        kelime: &str,
        esnek: bool,
        flexible: Option<bool>,
    ) -> Option<String> {
        let kip = flexible.unwrap_or(esnek);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::tek_terim(&ic, kelime, kip, false)
        })
    }

    /// Tek kelimenin yapım-koruyan arama gövdesini döndürür; kelime veya sayı parçası yoksa `None`.
    #[pyo3(signature = (word, flexible = false, *, esnek = None))]
    fn stem(
        &self,
        py: Python<'_>,
        word: &str,
        flexible: bool,
        esnek: Option<bool>,
    ) -> Option<String> {
        let kip = esnek.unwrap_or(flexible);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::tek_terim(&ic, word, kip, true)
        })
    }

    /// `stem` için Türkçe takma ad.
    #[pyo3(signature = (kelime, esnek = false, *, flexible = None))]
    fn govde(
        &self,
        py: Python<'_>,
        kelime: &str,
        esnek: bool,
        flexible: Option<bool>,
    ) -> Option<String> {
        let kip = flexible.unwrap_or(esnek);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            Self::tek_terim(&ic, kelime, kip, true)
        })
    }

    /// Ham metindeki kelime ve sayıların bağlamsal en derin arama köklerini (`TF` korunarak) döndürür.
    #[pyo3(signature = (text, flexible = false, *, esnek = None))]
    fn search_roots(
        &self,
        py: Python<'_>,
        text: &str,
        flexible: bool,
        esnek: Option<bool>,
    ) -> Vec<String> {
        let kip = esnek.unwrap_or(flexible);
        py.detach(|| self.0.read().unwrap().arama_kokleri(text, kip))
    }

    /// `search_roots` için Türkçe takma ad.
    #[pyo3(signature = (metin, esnek = false, *, flexible = None))]
    fn arama_kokleri(
        &self,
        py: Python<'_>,
        metin: &str,
        esnek: bool,
        flexible: Option<bool>,
    ) -> Vec<String> {
        let kip = flexible.unwrap_or(esnek);
        py.detach(|| self.0.read().unwrap().arama_kokleri(metin, kip))
    }

    /// Belge listesini tek GIL bırakma geçişiyle BM25 arama kökü dizilerine çevirir.
    #[pyo3(signature = (texts, flexible = false, *, esnek = None))]
    fn search_roots_batch(
        &self,
        py: Python<'_>,
        texts: Vec<String>,
        flexible: bool,
        esnek: Option<bool>,
    ) -> Vec<Vec<String>> {
        let kip = esnek.unwrap_or(flexible);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            texts
                .iter()
                .map(|m| ic.arama_kokleri(m, kip))
                .collect()
        })
    }

    /// `search_roots_batch` için Türkçe takma ad.
    #[pyo3(signature = (metinler, esnek = false, *, flexible = None))]
    fn arama_kokleri_toplu(
        &self,
        py: Python<'_>,
        metinler: Vec<String>,
        esnek: bool,
        flexible: Option<bool>,
    ) -> Vec<Vec<String>> {
        let kip = flexible.unwrap_or(esnek);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            metinler
                .iter()
                .map(|m| ic.arama_kokleri(m, kip))
                .collect()
        })
    }

    /// Ham metindeki kelime ve sayıların bağlamsal yapım-koruyan arama gövdelerini (`TF` korunarak) döndürür.
    #[pyo3(signature = (text, flexible = false, *, esnek = None))]
    fn search_stems(
        &self,
        py: Python<'_>,
        text: &str,
        flexible: bool,
        esnek: Option<bool>,
    ) -> Vec<String> {
        let kip = esnek.unwrap_or(flexible);
        py.detach(|| self.0.read().unwrap().arama_govdeleri(text, kip))
    }

    /// `search_stems` için Türkçe takma ad.
    #[pyo3(signature = (metin, esnek = false, *, flexible = None))]
    fn arama_govdeleri(
        &self,
        py: Python<'_>,
        metin: &str,
        esnek: bool,
        flexible: Option<bool>,
    ) -> Vec<String> {
        let kip = flexible.unwrap_or(esnek);
        py.detach(|| self.0.read().unwrap().arama_govdeleri(metin, kip))
    }

    /// Belge listesini tek GIL bırakma geçişiyle yapım-koruyan BM25 arama gövdesi dizilerine çevirir.
    #[pyo3(signature = (texts, flexible = false, *, esnek = None))]
    fn search_stems_batch(
        &self,
        py: Python<'_>,
        texts: Vec<String>,
        flexible: bool,
        esnek: Option<bool>,
    ) -> Vec<Vec<String>> {
        let kip = esnek.unwrap_or(flexible);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            texts
                .iter()
                .map(|m| ic.arama_govdeleri(m, kip))
                .collect()
        })
    }

    /// `search_stems_batch` için Türkçe takma ad.
    #[pyo3(signature = (metinler, esnek = false, *, flexible = None))]
    fn arama_govdeleri_toplu(
        &self,
        py: Python<'_>,
        metinler: Vec<String>,
        esnek: bool,
        flexible: Option<bool>,
    ) -> Vec<Vec<String>> {
        let kip = flexible.unwrap_or(esnek);
        py.detach(|| {
            let ic = self.0.read().unwrap();
            metinler
                .iter()
                .map(|m| ic.arama_govdeleri(m, kip))
                .collect()
        })
    }
}

#[pymodule]
fn kokek(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Analyzer>()?;
    m.add_class::<Analysis>()?;
    m.add_class::<Token>()?;
    m.add_class::<Span>()?;
    m.add("Cozumleyici", m.getattr("Analyzer")?)?;
    m.add("Analiz", m.getattr("Analysis")?)?;
    m.add("Kelime", m.getattr("Token")?)?;
    m.add("Parca", m.getattr("Span")?)?;
    m.add_function(wrap_pyfunction!(tokenize, m)?)?;
    m.add_function(wrap_pyfunction!(parcalar, m)?)?;
    m.add_function(wrap_pyfunction!(sentences, m)?)?;
    m.add_function(wrap_pyfunction!(cumleler, m)?)?;
    m.add_function(wrap_pyfunction!(fallback_root, m)?)?;
    m.add_function(wrap_pyfunction!(yedek_arama_koku, m)?)?;
    Ok(())
}
