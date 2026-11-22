//! Two-tier Turkish compound word splitting (`Analyzer::split_compound`).
//!
//! - **Tier 1 (Deterministic `KKL1` `extra_comp`):** Resolves inflected inputs to their canonical
//!   root and splits the lexicon's joined `bilesik_kok` (`Roots:` metadata across 935 Zemberek
//!   compounds) at the verified `(left, right)` lexicon boundary (`"zeytinyağından"` →
//!   `["zeytin", "yağ"]`, `"anasınıfı"` → `["ana", "sınıf"]`, `"baştacı"` → `["baş", "taç"]`).
//! - **Tier 2 (Lexicon-backed productive fallback):** Splits unannotated productive compounds where
//!   `left` (≥ 3 chars) is a verified `Noun`/`Adjective` and `right` (≥ 3 chars) matches a verified
//!   `Noun` (bare or `P3sg`-marked) or verbal participle/past head (`"ayakkabı"` → `["ayak", "kap"]`,
//!   `"bilgisayar"` → `["bilgi", "sayar"]`). Returns `None` for non-compounds.

use crate::automaton::MorphemeId;
use crate::lexicon::LexiconView;
use crate::phonology::{kucult, sapkasiz};
use crate::types::Pos;

use super::Analyzer;
use super::search::AZAMI_KELIME_BAYT;

#[inline]
fn is_content_pos(t: Pos) -> bool {
    matches!(
        t,
        Pos::Noun | Pos::Adjective | Pos::Verb | Pos::ProperNoun | Pos::Numeral | Pos::Adverb
    )
}

#[inline]
fn is_noun_or_adj(t: Pos) -> bool {
    matches!(t, Pos::Noun | Pos::Adjective)
}

/// Evaluates a candidate component of a `KKL1` `extra_comp` string, returning
/// `(tier, is_noun_or_adj, canonical_root)` where `tier`:
/// - `3`: verified canonical content root
/// - `2`: verified inflected/voicing stem (e.g. `kitab` → `kitap`)
/// - `1`: any canonical root or stem in lexicon
/// - `0`: not found
fn resolve_extra_comp_part(
    lex: LexiconView<'_>,
    part: &str,
    prefer_noun: bool,
) -> (u8, bool, String) {
    let mut best_tier = 0u8;
    let mut best_pref = false;
    let mut best_root: Option<&str> = None;

    lex.for_each_canonical_root(part, |kref, _| {
        let tier = if kref.verified && is_content_pos(kref.tur) {
            3
        } else {
            1
        };
        let pref = if prefer_noun {
            kref.tur == Pos::Noun
        } else {
            is_noun_or_adj(kref.tur)
        };
        if (tier, pref) > (best_tier, best_pref) {
            best_tier = tier;
            best_pref = pref;
            best_root = Some(kref.kok);
        }
    });

    if best_tier < 3 {
        lex.for_each_stem(part, |hit| {
            let tier = if hit.kok.verified && is_content_pos(hit.kok.tur) {
                2
            } else {
                1
            };
            let pref = if prefer_noun {
                hit.kok.tur == Pos::Noun
            } else {
                is_noun_or_adj(hit.kok.tur)
            };
            if (tier, pref) > (best_tier, best_pref) {
                best_tier = tier;
                best_pref = pref;
                best_root = Some(hit.kok.kok);
            }
        });
    }

    (best_tier, best_pref, best_root.unwrap_or(part).to_string())
}

/// Deterministically splits a `KKL1` `extra_comp` string (e.g. `"zeytinyağ"`, `"baştaç"`,
/// `"anasınıf"`, `"atkuyruk"`, `"kitabev"`) at the verified `(left, right)` lexicon boundary.
fn split_extra_comp(lex: LexiconView<'_>, bilesik_kok: &str) -> Option<Vec<String>> {
    let norm = sapkasiz(&kucult(bilesik_kok));
    let char_bytes: Vec<usize> = norm.char_indices().map(|(i, _)| i).collect();
    let len = char_bytes.len();
    if len < 4 {
        return None;
    }

    let mut best_score: Option<(bool, u8, u8, usize, usize)> = None;
    let mut best_pair: Option<(String, String)> = None;

    for (k, &split_at) in char_bytes.iter().enumerate().take(len - 1).skip(2) {
        let left = &norm[..split_at];
        let right = &norm[split_at..];

        let (lt, lp, l_root) = resolve_extra_comp_part(lex, left, false);
        if lt == 0 {
            continue;
        }
        let (rt, rp, r_root) = resolve_extra_comp_part(lex, right, true);
        if rt == 0 {
            continue;
        }

        let both_canonical = lt >= 3 && rt >= 3;
        let score = (
            both_canonical,
            lt + rt,
            u8::from(lp) + u8::from(rp),
            k.min(len - k),
            k,
        );
        if best_score.is_none_or(|cur| score > cur) {
            best_score = Some(score);
            best_pair = Some((l_root, r_root));
        }
    }

    best_pair.map(|(l, r)| vec![l, r])
}

impl Analyzer {
    /// Splits a Turkish compound word into its constituent lemma components (`Tier 1` via `KKL1`'s
    /// 935 Zemberek `extra_comp` entries supporting inflected inputs like `"zeytinyağından"` →
    /// `["zeytin", "yağ"]`, falling back to `Tier 2` lexicon-backed productive 2-part splitting for
    /// compounds like `"ayakkabı"` → `["ayak", "kap"]` and `"bilgisayar"` → `["bilgi", "sayar"]`).
    ///
    /// Returns `None` for non-compounds, short words, or invalid inputs.
    pub fn split_compound(&self, word: &str) -> Option<Vec<String>> {
        if word.is_empty() || word.len() > AZAMI_KELIME_BAYT {
            return None;
        }
        let lex = self.lexicon_view();
        let analyses = self.analyze_strict(word);

        // Tier 1: check `extra_comp` (`bilesik_kok`) on resolved parses (preferring verified roots
        // with fewest suffixes).
        let mut best_tier1: Option<(bool, usize, String)> = None;
        for a in &analyses {
            lex.for_each_canonical_root(&a.root, |kref, _| {
                if kref.tur == a.pos
                    && let Some(bk) = kref.bilesik_kok
                {
                    let cand = (kref.verified, std::cmp::Reverse(a.morphemes.len()));
                    let replace = match &best_tier1 {
                        None => true,
                        Some((v, ek_len, _)) => cand > (*v, std::cmp::Reverse(*ek_len)),
                    };
                    if replace {
                        best_tier1 = Some((kref.verified, a.morphemes.len(), bk.to_string()));
                    }
                }
            });
        }
        if let Some((_, _, bk)) = best_tier1
            && let Some(parts) = split_extra_comp(lex, &bk)
        {
            return Some(parts);
        }

        // Also check the normalized input directly in case it is a bare `extra_comp` headword.
        let raw_norm = sapkasiz(&kucult(word));
        let mut bare_bk: Option<String> = None;
        lex.for_each_canonical_root(&raw_norm, |kref, _| {
            if bare_bk.is_none()
                && let Some(bk) = kref.bilesik_kok
            {
                bare_bk = Some(bk.to_string());
            }
        });
        if let Some(bk) = bare_bk
            && let Some(parts) = split_extra_comp(lex, &bk)
        {
            return Some(parts);
        }

        // Tier 2: lexicon-backed productive 2-part compound fallback.
        let base_root: String = if analyses.is_empty() {
            raw_norm
        } else {
            // Only split base `Noun`/`Adjective` roots (never proper nouns, verbs, numerals, or
            // derivational chains whose base root is short/simple).
            let best_nom = analyses
                .iter()
                .filter(|a| is_noun_or_adj(a.pos))
                .min_by_key(|a| {
                    let has_deriv = a.morphemes.iter().any(|e| e.id.is_derivational());
                    (has_deriv, a.morphemes.len())
                })?;
            best_nom.root.clone()
        };

        self.split_compound_tier2(lex, &base_root)
    }

    fn split_compound_tier2(&self, lex: LexiconView<'_>, base: &str) -> Option<Vec<String>> {
        if !base.chars().all(char::is_alphabetic) {
            return None;
        }
        let char_bytes: Vec<usize> = base.char_indices().map(|(i, _)| i).collect();
        let len = char_bytes.len();
        if len < 6 {
            return None;
        }

        let mut best_score: Option<(u8, u8, usize, usize)> = None;
        let mut best_pair: Option<(String, String)> = None;

        for (k, &split_at) in char_bytes.iter().enumerate().take(len - 2).skip(3) {
            let left = &base[..split_at];
            let right = &base[split_at..];

            let left_noun = lex.root_tier(left, Pos::Noun) == 2;
            let left_adj = lex.root_tier(left, Pos::Adjective) == 2;
            if !left_noun && !left_adj {
                continue;
            }

            let right_candidate = self.classify_tier2_right(lex, right, k, len - k);
            if let Some((pattern_tier, right_lemma)) = right_candidate {
                let score = (pattern_tier, u8::from(left_noun), k.min(len - k), k);
                if best_score.is_none_or(|cur| score > cur) {
                    best_score = Some(score);
                    best_pair = Some((left.to_string(), right_lemma));
                }
            }
        }

        best_pair.map(|(l, r)| vec![l, r])
    }

    fn classify_tier2_right(
        &self,
        lex: LexiconView<'_>,
        right: &str,
        left_chars: usize,
        right_chars: usize,
    ) -> Option<(u8, String)> {
        let parses = self.analyze_strict(right);

        // Pattern B (highest priority): verified Noun + `P3sg` (classic belirtisiz isim tamlaması,
        // e.g. `kabı` → `kap`, `altı` → `alt`, `yüzü` → `yüz`, `tabanı` → `taban`).
        for p in &parses {
            if p.pos == Pos::Noun
                && lex.root_tier(&p.root, Pos::Noun) == 2
                && p.root.chars().count() >= 3
                && p.morphemes.len() == 1
                && p.morphemes[0].id == MorphemeId::P3sg
            {
                return Some((3, p.root.clone()));
            }
        }

        // Pattern A: bare verified Noun (requires `left >= 4 && right >= 4` or `right >= 5` to
        // reject 3+4 accidental splits like `has+tane` / `ark+adaş` while accepting `baş+bakan`,
        // `ana+bilgisayar`, `yüksek+okul`, `yapay+zeka`).
        if ((left_chars >= 4 && right_chars >= 4) || right_chars >= 5)
            && lex.root_tier(right, Pos::Noun) == 2
        {
            return Some((2, right.to_string()));
        }

        // Pattern C: verbal participle / past head (e.g. `bilgi+sayar`, `gece+kondu`, `gök+delen`,
        // `imam+bayıldı`).
        if left_chars + right_chars >= 7 {
            for p in &parses {
                if p.pos == Pos::Verb
                    && lex.root_tier(&p.root, Pos::Verb) == 2
                    && p.root.chars().count() >= 3
                    && p.morphemes.len() == 1
                    && matches!(
                        p.morphemes[0].id,
                        MorphemeId::AorPart
                            | MorphemeId::PresPart
                            | MorphemeId::NarrPart
                            | MorphemeId::Past
                    )
                {
                    return Some((1, right.to_string()));
                }
            }
        }

        None
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use crate::Analyzer;

    #[test]
    fn split_compound_tier1_tier2_and_non_compounds() {
        let c = Analyzer::new();

        // Tier 1: KKL1 `extra_comp` (bare + inflected + voicing left stem)
        assert_eq!(
            c.split_compound("zeytinyağından"),
            Some(vec!["zeytin".to_string(), "yağ".to_string()])
        );
        assert_eq!(
            c.split_compound("zeytinyağı"),
            Some(vec!["zeytin".to_string(), "yağ".to_string()])
        );
        assert_eq!(
            c.split_compound("anasınıfı"),
            Some(vec!["ana".to_string(), "sınıf".to_string()])
        );
        assert_eq!(
            c.split_compound("anasınıfında"),
            Some(vec!["ana".to_string(), "sınıf".to_string()])
        );
        assert_eq!(
            c.split_compound("baştacı"),
            Some(vec!["baş".to_string(), "taç".to_string()])
        );
        assert_eq!(
            c.split_compound("baştaçları"),
            Some(vec!["baş".to_string(), "taç".to_string()])
        );
        assert_eq!(
            c.split_compound("atkuyruğu"),
            Some(vec!["at".to_string(), "kuyruk".to_string()])
        );
        assert_eq!(
            c.split_compound("buzdolabı"),
            Some(vec!["buz".to_string(), "dolap".to_string()])
        );
        assert_eq!(
            c.split_compound("gökkuşağı"),
            Some(vec!["gök".to_string(), "kuşak".to_string()])
        );
        assert_eq!(
            c.split_compound("hanımeli"),
            Some(vec!["hanım".to_string(), "el".to_string()])
        );
        assert_eq!(
            c.split_compound("kitabevi"),
            Some(vec!["kitap".to_string(), "ev".to_string()])
        );

        // Tier 2: lexicon-backed productive compounds (bare + inflected + OOV)
        assert_eq!(
            c.split_compound("ayakkabı"),
            Some(vec!["ayak".to_string(), "kap".to_string()])
        );
        assert_eq!(
            c.split_compound("ayakkabısından"),
            Some(vec!["ayak".to_string(), "kap".to_string()])
        );
        assert_eq!(
            c.split_compound("bilgisayar"),
            Some(vec!["bilgi".to_string(), "sayar".to_string()])
        );
        assert_eq!(
            c.split_compound("bilgisayardan"),
            Some(vec!["bilgi".to_string(), "sayar".to_string()])
        );
        assert_eq!(
            c.split_compound("başbakan"),
            Some(vec!["baş".to_string(), "bakan".to_string()])
        );
        assert_eq!(
            c.split_compound("denizaltı"),
            Some(vec!["deniz".to_string(), "alt".to_string()])
        );
        assert_eq!(
            c.split_compound("yeryüzü"),
            Some(vec!["yer".to_string(), "yüz".to_string()])
        );
        assert_eq!(
            c.split_compound("gecekondu"),
            Some(vec!["gece".to_string(), "kondu".to_string()])
        );
        assert_eq!(
            c.split_compound("veritabanı"),
            Some(vec!["veri".to_string(), "taban".to_string()])
        );

        // Non-compounds must cleanly return None
        for non_compound in [
            "",
            "ev",
            "kitap",
            "kitaplarımızdan",
            "kitaplık",
            "güzellik",
            "geliyorum",
            "karar",
            "kalem",
            "savaş",
            "telefon",
            "pencere",
            "sandalye",
            "hastane",
            "arkadaş",
            "merhaba",
            "öğretmen",
            "1923",
            "İstanbul",
            "🚀",
        ] {
            assert_eq!(
                c.split_compound(non_compound),
                None,
                "{non_compound:?} should not split as compound"
            );
        }
    }
}
