//! kokek'in Python bağlayıcısı. Çalışma sırasında GIL bırakılır, nesne iş parçacıkları arasında
//! paylaşılabilir. Konumlar Python dizinleriyle uyumlu olsun diye karakter cinsindendir.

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
    /// (ek kimliği, yüzey) çiftleri.
    ekler: Vec<(&'static str, String)>,
    bolutleme: String,
}

#[pymethods]
impl Analiz {
    fn __repr__(&self) -> String {
        format!("Analiz({}, {})", self.bolutleme, self.tur)
    }
}

impl From<kokek_cekirdek::Analiz> for Analiz {
    fn from(a: kokek_cekirdek::Analiz) -> Self {
        Analiz {
            bolutleme: a.bolutleme(),
            tur: tur_adi(a.tur),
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

/// Bayt konumu → karakter konumu.
fn karakter_tablosu(metin: &str) -> Vec<usize> {
    let mut t = vec![0; metin.len() + 1];
    let mut n = 0;
    for (i, c) in metin.char_indices() {
        t[i..i + c.len_utf8()].fill(n);
        n += 1;
    }
    t[metin.len()] = n;
    t
}

/// Sözcük ve noktalama parçaları (karakter konumlarıyla).
#[pyfunction]
fn parcalar(py: Python<'_>, metin: &str) -> Vec<Parca> {
    py.detach(|| {
        let t = karakter_tablosu(metin);
        bolutleme::parcalar(metin)
            .into_iter()
            .map(|p| Parca {
                metin: p.metin.to_string(),
                bas: t[p.bas],
                son: t[p.son],
                tur: tur_yazi(p.tur),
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
struct Cozumleyici(kokek_cekirdek::Cozumleyici);

#[pymethods]
impl Cozumleyici {
    #[new]
    fn new(py: Python<'_>) -> Self {
        Cozumleyici(py.detach(kokek_cekirdek::Cozumleyici::new))
    }

    /// Kelimenin olası bütün çözümlemeleri.
    fn cozumle(&self, py: Python<'_>, kelime: &str) -> Vec<Analiz> {
        py.detach(|| {
            self.0
                .cozumle(kelime)
                .into_iter()
                .map(Analiz::from)
                .collect()
        })
    }

    /// Ham metni çözümler: cümle listesi, her cümle `Kelime` listesi (belirsizlik giderilmiş).
    fn metin(&self, py: Python<'_>, metin: &str) -> Vec<Vec<Kelime>> {
        py.detach(|| {
            let t = karakter_tablosu(metin);
            bolutleme::cumleler(metin)
                .into_iter()
                .map(|cumle| {
                    let taban = cumle.as_ptr() as usize - metin.as_ptr() as usize;
                    let p = bolutleme::parcalar(cumle);
                    let k: Vec<&str> = p.iter().map(|x| x.metin).collect();
                    p.iter()
                        .zip(self.0.cumle_tam(&k))
                        .map(|(x, o)| Kelime {
                            metin: x.metin.to_string(),
                            bas: t[taban + x.bas],
                            son: t[taban + x.son],
                            tur: tur_yazi(x.tur),
                            kok: o.analiz.as_ref().map(|a| a.kok.clone()),
                            lemma: o.lemma.map(|l| l.kok),
                            upos: o.upos,
                            analiz: o.analiz.map(Analiz::from),
                        })
                        .collect()
                })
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
