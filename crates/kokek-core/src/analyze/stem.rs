//! Derivation-preserving canonical stemming (`Analysis::stem`) backed by zero-copy `KKL1`.

use crate::automaton::{Analysis, Morpheme, MorphemeId};
use crate::lexicon::CompiledLexicon;
use crate::phonology::unlu_mu;
use crate::types::Pos;

/// Arama ve gövdelemede korunan sözlüksel yapım ekleri.
#[inline]
fn sozluksel_yapim_mi(id: MorphemeId, onceki_ekler: &[Morpheme]) -> bool {
    match id {
        MorphemeId::Ness
        | MorphemeId::With
        | MorphemeId::Without
        | MorphemeId::Agt
        | MorphemeId::Dim
        | MorphemeId::Related
        | MorphemeId::JustLike
        | MorphemeId::FitFor
        | MorphemeId::Become
        | MorphemeId::Acquire
        | MorphemeId::Caus
        | MorphemeId::Reflex
        | MorphemeId::Recip => true,
        // `dünkü`, `bugünkü`, `şimdiki` korunur; `evdeki` (Loc+Rel), `benimki` (Gen+Rel) soyulur.
        MorphemeId::Rel => onceki_ekler.is_empty(),
        _ => false,
    }
}

impl Analysis {
    /// Derivation-preserving canonical stem that strips inflectional suffixes while keeping
    /// lexical derivations (`gözlüğüm` → `"gözlük"`, `kulaklığım` → `"kulaklık"`,
    /// `okuyucular` → `"okuyucu"`, `önemlidir` → `"önemli"`, `temizleşti` → `"temizleş"`,
    /// `kitaplarımızdan` → `"kitap"`, `okuyamadım` → `"oku"`).
    ///
    /// Reads stem-base alternations directly from zero-copy [`CompiledLexicon::embedded`] or the
    /// optional `OverlayLexicon` override (`stem_override`) without re-parsing `.dict` files.
    pub fn stem(&self) -> String {
        let son_yapim = self
            .morphemes
            .iter()
            .enumerate()
            .rfind(|(idx, e)| sozluksel_yapim_mi(e.id, &self.morphemes[..*idx]))
            .map(|(idx, _)| idx);
        let Some(son_idx) = son_yapim else {
            return self.root.clone();
        };
        let Some(ilk_acik) = self.morphemes[..=son_idx]
            .iter()
            .find(|e| !e.surface.is_empty())
        else {
            return self.root.clone();
        };
        let ilk_unlu = ilk_acik.surface.chars().next().is_some_and(unlu_mu);

        let taban: &str = if self.pos == Pos::Verb
            && matches!(self.root.as_str(), "de" | "ye")
            && ilk_acik.surface.starts_with('y')
        {
            if self.root == "de" { "di" } else { "yi" }
        } else if let Some(ov) = &self.stem_override {
            if let Some(bk) = ov.0.as_deref() {
                bk
            } else if ilk_unlu && let Some(ug) = ov.1.as_deref() {
                ug
            } else {
                &self.root
            }
        } else if let Some((bk, ug)) =
            CompiledLexicon::embedded().stem_base_override(&self.root, self.pos)
        {
            if let Some(bk) = bk {
                bk
            } else if ilk_unlu && let Some(ug) = ug {
                ug
            } else {
                &self.root
            }
        } else {
            &self.root
        };

        let ek_bayt: usize = self.morphemes[..=son_idx]
            .iter()
            .map(|e| e.surface.len())
            .sum();
        let mut s = String::with_capacity(taban.len() + ek_bayt + 1);
        s.push_str(taban);
        for e in &self.morphemes[..=son_idx] {
            s.push_str(&e.surface);
        }
        if s.ends_with('ğ') && self.morphemes[son_idx].surface.ends_with('ğ') {
            s.pop();
            s.push('k');
        }
        s
    }
}
