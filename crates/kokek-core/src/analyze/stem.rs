//! Derivation-preserving canonical stemming (`Analiz::govde`) backed by zero-copy `KKL1`.

use crate::automaton::{Analiz, Ek};
use crate::lexicon::{CompiledLexicon, Tur};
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

impl Analiz {
    /// Çekim eklerini soyup sözlüksel yapım eklerini kanonik biçimde koruyan gövde
    /// (`gözlüğüm` → `"gözlük"`, `kulaklığım` → `"kulaklık"`, `okuyucular` → `"okuyucu"`,
    /// `önemlidir` → `"önemli"`, `temizleşti` → `"temizleş"`, `kitaplarımızdan` → `"kitap"`,
    /// `okuyamadım` → `"oku"`).
    ///
    /// Ön-derlenmiş sıfır-kopya `KKL1` sözlüğünden (`CompiledLexicon::embedded()`) veya
    /// çalışma zamanı ek sözlüğünden (`stem_override`) doğrudan okur (sıfır `.dict` ayrıştırması).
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
        } else if let Some(ov) = &self.stem_override {
            if let Some(bk) = ov.0.as_deref() {
                bk
            } else if ilk_unlu && let Some(ug) = ov.1.as_deref() {
                ug
            } else {
                &self.kok
            }
        } else if let Some((bk, ug)) =
            CompiledLexicon::embedded().stem_base_override(&self.kok, self.tur)
        {
            if let Some(bk) = bk {
                bk
            } else if ilk_unlu && let Some(ug) = ug {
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
