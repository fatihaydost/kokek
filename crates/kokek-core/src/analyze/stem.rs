//! Derivation-preserving canonical stemming (`Analiz::govde`).

use std::sync::OnceLock;

use crate::automaton::{Analiz, Ek};
use crate::lexicon::{FiilGovde, HizliMap, Sozluk, Tur};
use crate::phonology::unlu_mu;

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
fn govde_taban_haritasi() -> &'static HizliMap<(String, Tur), GovdeTabanBilgi> {
    static HARITA: OnceLock<HizliMap<(String, Tur), GovdeTabanBilgi>> = OnceLock::new();
    HARITA.get_or_init(|| {
        let sozluk = Sozluk::yukle();
        let mut unlu_govdeler: Vec<Option<String>> = vec![None; sozluk.kokler.len()];
        for (yuzey, gs) in &sozluk.govdeler {
            for g in gs {
                if g.unlu_ister == Some(true) && !matches!(g.fiil, FiilGovde::DusmeDegisik) {
                    unlu_govdeler[g.kok] = Some(yuzey.clone());
                }
            }
        }
        let mut harita = HizliMap::default();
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
        let ilk_unlu = ilk_acik.yuzey.chars().next().is_some_and(unlu_mu);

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
}
