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

/// `ust` dizgesinden alınan `alt` diliminin başlangıç bayt konumunu hesaplar.
fn dilim_bayt_konumu(ust: &str, alt: &str) -> usize {
    let ust_bas = ust.as_ptr() as usize;
    let alt_bas = alt.as_ptr() as usize;
    let fark = alt_bas
        .checked_sub(ust_bas)
        .expect("alt dilim üst metnin içinde olmalı");
    debug_assert!(fark + alt.len() <= ust.len());
    fark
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
struct Cozumleyici(kokek_cekirdek::Cozumleyici);

impl Cozumleyici {
    fn kelime_cozumle(&self, kelime: &str) -> Vec<Analiz> {
        self.0
            .cozumle(kelime)
            .into_iter()
            .map(Analiz::from)
            .collect()
    }

    fn metin_cozumle(&self, metin: &str) -> Vec<Vec<Kelime>> {
        let mut imlec = BaytKarakterImleci::yeni(metin);
        bolutleme::cumleler(metin)
            .into_iter()
            .map(|cumle| {
                let cumle_bas = dilim_bayt_konumu(metin, cumle);
                let parca_listesi = bolutleme::parcalar(cumle);
                let yuzeyler: Vec<&str> = parca_listesi.iter().map(|x| x.metin).collect();
                parca_listesi
                    .into_iter()
                    .zip(self.0.cumle_tam(&yuzeyler))
                    .map(|(x, o)| {
                        let bas = imlec.cevir(cumle_bas + x.bas);
                        let son = imlec.cevir(cumle_bas + x.son);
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
    fn new(py: Python<'_>) -> Self {
        Cozumleyici(py.detach(kokek_cekirdek::Cozumleyici::new))
    }

    /// Kelimenin olası bütün çözümlemeleri.
    fn cozumle(&self, py: Python<'_>, kelime: &str) -> Vec<Analiz> {
        py.detach(|| self.kelime_cozumle(kelime))
    }

    /// Kelime listesini tek GIL bırakma geçişiyle topluca çözümler.
    fn cozumle_toplu(&self, py: Python<'_>, kelimeler: Vec<String>) -> Vec<Vec<Analiz>> {
        py.detach(|| kelimeler.iter().map(|k| self.kelime_cozumle(k)).collect())
    }

    /// Ham metni çözümler: cümle listesi, her cümle `Kelime` listesi (belirsizlik giderilmiş).
    fn metin(&self, py: Python<'_>, metin: &str) -> Vec<Vec<Kelime>> {
        py.detach(|| self.metin_cozumle(metin))
    }

    /// Metin listesini tek GIL bırakma geçişiyle topluca çözümler.
    fn metin_toplu(&self, py: Python<'_>, metinler: Vec<String>) -> Vec<Vec<Vec<Kelime>>> {
        py.detach(|| metinler.iter().map(|m| self.metin_cozumle(m)).collect())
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
