//! Lightweight copy-on-write runtime dictionary overlay (`OverlayLexicon`) layered on top of an
//! immutable [`CompiledLexicon`].
//!
//! All runtime-added entries are treated as tier-2 (verified) roots, deduplicated against both
//! the base `CompiledLexicon` and existing overlay entries, and tracked by a global monotonic
//! `version: u64` for O(1) cache invalidation, O(1) `Clone`, and O(1) `reset_dictionary()`.

use crate::error::Result;
use crate::phonology::ascii_katla;

use super::kkl1::{CompiledLexicon, KokRef, PronIter, StemHitRef};
use super::{
    ExtRootFlags, FiilGovde, HizliMap, Kok, ParsedDictEntry, Pos, PronounKind, degisik_govde,
    fiil_govdeleri, next_lexicon_version, parse_dict_line_entry_lenient,
    parse_dict_line_entry_strict, son_unlu_duser, tur_no,
};

/// Stem record stored inside [`OverlayLexicon`].
#[derive(Clone, Debug)]
pub struct OverlayStemRecord {
    pub root_idx: usize,
    pub unlu_ister: Option<bool>,
    pub degisik_zamir: bool,
    pub bilesik_govde: bool,
    pub fiil: FiilGovde,
}

type StemBaseOverride = (Option<Box<str>>, Option<Box<str>>);

/// Runtime user-dictionary layer holding only entries added via `add_dictionary()` / `sozluk_ekle()`.
#[derive(Clone, Debug)]
pub struct OverlayLexicon {
    /// Monotonic version ID (`>= 2`) allocated via `next_lexicon_version` for O(1) cache keying.
    pub version: u64,
    roots: Vec<Kok>,
    stems: HizliMap<String, Vec<OverlayStemRecord>>,
    ascii_stems: HizliMap<String, Vec<String>>,
    root_pos_masks: HizliMap<String, u32>,
    stem_bases: HizliMap<(String, Pos), StemBaseOverride>,
}

impl Default for OverlayLexicon {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayLexicon {
    /// Creates an empty overlay with a fresh monotonic version ID.
    pub fn new() -> Self {
        Self {
            version: next_lexicon_version(),
            roots: Vec::new(),
            stems: HizliMap::default(),
            ascii_stems: HizliMap::default(),
            root_pos_masks: HizliMap::default(),
            stem_bases: HizliMap::default(),
        }
    }

    #[inline]
    pub fn version(&self) -> u64 {
        self.version
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    #[inline]
    pub fn root_count(&self) -> usize {
        self.roots.len()
    }

    /// Returns the sparse extended lexical attributes for local overlay `root_id`.
    #[inline]
    pub fn root_ext_flags(&self, root_id: u32) -> ExtRootFlags {
        self.roots
            .get(root_id as usize)
            .map_or(ExtRootFlags::EMPTY, |k| k.ext_flags)
    }

    /// Returns a zero-allocation iterator over all phonetic pronunciations for local overlay `root_id`.
    #[inline]
    pub fn root_pronunciations(&self, root_id: u32) -> PronIter<'_> {
        match self.roots.get(root_id as usize) {
            Some(k) => PronIter::from_overlay(k.okunus.as_deref(), &k.alt_okunuslar),
            None => PronIter::empty(),
        }
    }

    /// Returns `true` iff local overlay `root_id` carries [`ExtRootFlags::VULGAR`].
    #[inline]
    pub fn is_vulgar(&self, root_id: u32) -> bool {
        self.root_ext_flags(root_id).contains(ExtRootFlags::VULGAR)
    }

    /// Returns `true` iff an identical root (`Kok` equality) already exists in this overlay.
    pub fn contains_exact_root(&self, k: &Kok) -> bool {
        self.stems.get(&k.kok).is_some_and(|recs| {
            recs.iter().any(|r| {
                self.roots
                    .get(r.root_idx)
                    .is_some_and(|existing| existing == k)
            })
        })
    }

    /// Parses Zemberek `.dict` lines strictly, returning `Err(KokekError::InvalidDictionaryLine)`
    /// on any malformed non-comment line without mutating `self` (transactional). Deduplicates
    /// against both `base` and `self` and bumps `self.version` when at least one root is added.
    pub fn add_dictionary(&mut self, base: &CompiledLexicon, dict_text: &str) -> Result<usize> {
        let mut parsed = Vec::new();
        for (idx, line) in dict_text.lines().enumerate() {
            if let Some(entry) = parse_dict_line_entry_strict(idx + 1, line)? {
                parsed.push(entry);
            }
        }
        Ok(self.insert_parsed_entries(base, parsed))
    }

    /// Parses Zemberek `.dict` lines leniently (skipping unparseable lines, matching legacy
    /// `Sozluk::ekle`). Deduplicates against both `base` and `self` and bumps `self.version` when
    /// at least one root is added.
    pub fn add_dictionary_lenient(&mut self, base: &CompiledLexicon, dict_text: &str) -> usize {
        let parsed: Vec<ParsedDictEntry> = dict_text
            .lines()
            .filter_map(parse_dict_line_entry_lenient)
            .collect();
        self.insert_parsed_entries(base, parsed)
    }

    fn insert_parsed_entries(
        &mut self,
        base: &CompiledLexicon,
        parsed: Vec<ParsedDictEntry>,
    ) -> usize {
        let mut added = 0usize;
        for entry in parsed {
            if base.contains_exact_root(&entry.kok) || self.contains_exact_root(&entry.kok) {
                continue;
            }
            self.insert_root(entry.kok, entry.tr_stem.as_deref());
            added += 1;
        }
        if added > 0 {
            self.version = next_lexicon_version();
        }
        added
    }

    fn record_stem(&mut self, surface: String, rec: OverlayStemRecord) {
        let entry = self.stems.entry(surface.clone());
        let is_new = matches!(entry, std::collections::hash_map::Entry::Vacant(_));
        if is_new {
            let ascii = ascii_katla(&surface);
            if ascii != surface {
                self.ascii_stems.entry(ascii).or_default().push(surface);
            }
        }
        entry.or_default().push(rec);
    }

    fn insert_root(&mut self, k: Kok, tr_stem: Option<&str>) {
        let root_idx = self.roots.len();
        let bit = 1u32 << tur_no(k.tur);
        *self.root_pos_masks.entry(k.kok.clone()).or_insert(0) |= bit;

        let mut vowel_stem: Option<String> = None;

        if k.tur == Pos::Verb {
            for (yuzey, unlu_ister, fiil) in fiil_govdeleri(&k) {
                if unlu_ister == Some(true) && !matches!(fiil, FiilGovde::DusmeDegisik) {
                    vowel_stem = Some(yuzey.clone());
                }
                self.record_stem(
                    yuzey,
                    OverlayStemRecord {
                        root_idx,
                        unlu_ister,
                        degisik_zamir: false,
                        bilesik_govde: false,
                        fiil,
                    },
                );
            }
        } else {
            if son_unlu_duser(&k) {
                let char_count = k.kok.chars().count();
                let y: String = k.kok.chars().take(char_count.saturating_sub(1)).collect();
                self.record_stem(
                    y,
                    OverlayStemRecord {
                        root_idx,
                        unlu_ister: Some(false),
                        degisik_zamir: false,
                        bilesik_govde: false,
                        fiil: FiilGovde::UnluDusmus,
                    },
                );
            }
            match degisik_govde(&k.kok, &k.oz) {
                Some(d) => {
                    vowel_stem = Some(d.clone());
                    self.record_stem(
                        k.kok.clone(),
                        OverlayStemRecord {
                            root_idx,
                            unlu_ister: Some(false),
                            degisik_zamir: false,
                            bilesik_govde: false,
                            fiil: FiilGovde::Yok,
                        },
                    );
                    self.record_stem(
                        d,
                        OverlayStemRecord {
                            root_idx,
                            unlu_ister: Some(true),
                            degisik_zamir: false,
                            bilesik_govde: false,
                            fiil: FiilGovde::Yok,
                        },
                    );
                }
                None => self.record_stem(
                    k.kok.clone(),
                    OverlayStemRecord {
                        root_idx,
                        unlu_ister: None,
                        degisik_zamir: false,
                        bilesik_govde: false,
                        fiil: FiilGovde::Yok,
                    },
                ),
            }
            if let (Some(b), Pos::Noun | Pos::ProperNoun | Pos::Adjective) = (&k.bilesik_kok, k.tur)
            {
                self.record_stem(
                    b.clone(),
                    OverlayStemRecord {
                        root_idx,
                        unlu_ister: None,
                        degisik_zamir: false,
                        bilesik_govde: true,
                        fiil: FiilGovde::Yok,
                    },
                );
            }
            let ozel = match (k.tur, k.kok.as_str()) {
                (Pos::Pronoun(PronounKind::Personal), "ben") => Some("ban"),
                (Pos::Pronoun(PronounKind::Personal), "sen") => Some("san"),
                (Pos::Pronoun(PronounKind::Quantifier), "birbiri") => Some("birbir"),
                (Pos::Pronoun(PronounKind::Quantifier), "çoğu") => Some("çok"),
                (Pos::Pronoun(PronounKind::Quantifier), "öbürü") => Some("öbür"),
                (Pos::Pronoun(PronounKind::Quantifier), "birçoğu") => Some("birçok"),
                _ => None,
            };
            if let Some(o) = ozel {
                self.record_stem(
                    o.to_string(),
                    OverlayStemRecord {
                        root_idx,
                        unlu_ister: None,
                        degisik_zamir: true,
                        bilesik_govde: false,
                        fiil: FiilGovde::Yok,
                    },
                );
            }
            if k.ext_flags.contains(ExtRootFlags::LOCALE_EN) {
                let mut extra_surfaces: Vec<String> = Vec::new();
                if let Some(tr) = tr_stem
                    && tr != k.kok
                {
                    extra_surfaces.push(tr.to_string());
                }
                let dotless = k.kok.replace('i', "ı");
                if dotless != k.kok && !extra_surfaces.iter().any(|s| s == &dotless) {
                    extra_surfaces.push(dotless);
                }
                for surf in extra_surfaces {
                    self.record_stem(
                        surf,
                        OverlayStemRecord {
                            root_idx,
                            unlu_ister: None,
                            degisik_zamir: false,
                            bilesik_govde: false,
                            fiil: FiilGovde::Yok,
                        },
                    );
                }
            }
        }

        if k.bilesik_kok.is_some() || vowel_stem.is_some() {
            self.stem_bases
                .entry((k.kok.clone(), k.tur))
                .or_insert_with(|| {
                    (
                        k.bilesik_kok.as_deref().map(Into::into),
                        vowel_stem.as_deref().map(Into::into),
                    )
                });
        }
        self.roots.push(k);
    }

    /// Visits every canonical `(KokRef, Option<vowel_stem>)` matching `root` in this overlay.
    pub fn for_each_canonical_root<'a>(
        &'a self,
        root: &str,
        mut visitor: impl FnMut(KokRef<'a>, Option<&'a str>),
    ) {
        let Some(recs) = self.stems.get(root) else {
            return;
        };
        let mut seen: Vec<usize> = Vec::new();
        for r in recs {
            if seen.contains(&r.root_idx) {
                continue;
            }
            if let Some(k) = self.roots.get(r.root_idx)
                && k.kok == root
            {
                seen.push(r.root_idx);
                let vstem = self
                    .stem_bases
                    .get(&(k.kok.clone(), k.tur))
                    .and_then(|(_, v)| v.as_deref());
                visitor(
                    KokRef::from_kok_with_id(k, true, Some(r.root_idx as u32)),
                    vstem,
                );
            }
        }
    }

    /// Visits every [`StemHitRef`] matching surface `stem` in this overlay.
    #[inline]
    pub fn for_each_stem<'a>(&'a self, stem: &str, mut visitor: impl FnMut(StemHitRef<'a>)) {
        if let Some((key, recs)) = self.stems.get_key_value(stem) {
            for r in recs {
                if let Some(k) = self.roots.get(r.root_idx) {
                    visitor(StemHitRef {
                        yuzey: key.as_str(),
                        unlu_ister: r.unlu_ister,
                        degisik_zamir: r.degisik_zamir,
                        bilesik_govde: r.bilesik_govde,
                        fiil: r.fiil,
                        kok: KokRef::from_kok_with_id(k, true, Some(r.root_idx as u32)),
                    });
                }
            }
        }
    }

    /// Visits every `(surface, StemHitRef)` in this overlay (used by `Analyzer::suggest`).
    pub(crate) fn for_each_all_stems<'a>(
        &'a self,
        mut visitor: impl FnMut(&'a str, StemHitRef<'a>),
    ) {
        for (surface, recs) in &self.stems {
            for r in recs {
                if let Some(k) = self.roots.get(r.root_idx) {
                    visitor(
                        surface.as_str(),
                        StemHitRef {
                            yuzey: surface.as_str(),
                            unlu_ister: r.unlu_ister,
                            degisik_zamir: r.degisik_zamir,
                            bilesik_govde: r.bilesik_govde,
                            fiil: r.fiil,
                            kok: KokRef::from_kok_with_id(k, true, Some(r.root_idx as u32)),
                        },
                    );
                }
            }
        }
    }

    /// Visits every surface stem string in this overlay whose ASCII fold equals `ascii_stem`.
    #[inline]
    pub fn for_each_ascii_target_stem<'a>(
        &'a self,
        ascii_stem: &str,
        mut visitor: impl FnMut(&'a str),
    ) {
        if let Some(surfaces) = self.ascii_stems.get(ascii_stem) {
            for surf in surfaces {
                visitor(surf.as_str());
            }
        }
    }

    /// Visits every [`StemHitRef`] in this overlay whose surface stem ASCII-folds to `ascii_stem`.
    #[inline]
    pub fn for_each_ascii_stem<'a>(
        &'a self,
        ascii_stem: &str,
        mut visitor: impl FnMut(StemHitRef<'a>),
    ) {
        self.for_each_ascii_target_stem(ascii_stem, |surf| {
            self.for_each_stem(surf, &mut visitor);
        });
    }

    /// Reliability tier in this overlay (`2` if `(root, pos)` was added at runtime, else `0`).
    #[inline]
    pub fn root_tier(&self, root: &str, pos: Pos) -> u8 {
        let mask = self.root_pos_mask(root);
        if (mask & (1u32 << tur_no(pos))) != 0 {
            2
        } else {
            0
        }
    }

    /// Verified POS bitmask for `root` from runtime-added entries.
    #[inline]
    pub fn root_pos_mask(&self, root: &str) -> u32 {
        self.root_pos_masks.get(root).copied().unwrap_or(0)
    }

    /// Stem-base override `(compound_root, vowel_stem)` for runtime-added `(root, pos)`.
    #[inline]
    pub fn stem_base_override(&self, root: &str, pos: Pos) -> Option<(Option<&str>, Option<&str>)> {
        // Avoid allocating a String on the hot path when the overlay has no stem-base overrides.
        if self.stem_bases.is_empty() {
            return None;
        }
        self.stem_bases
            .get(&(root.to_string(), pos))
            .map(|(comp, vs)| (comp.as_deref(), vs.as_deref()))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::error::KokekError;
    use crate::lexicon::LexiconView;

    #[test]
    fn overlay_dedups_against_base_and_tracks_version_and_ascii() {
        fn assert_send_sync_clone<T: Clone + Send + Sync>() {}
        assert_send_sync_clone::<OverlayLexicon>();

        let base = CompiledLexicon::embedded();
        let mut ov = OverlayLexicon::new();
        let v0 = ov.version();

        // "kitap" already exists in base -> deduplicated (0 added, version unchanged).
        let added_dup = ov
            .add_dictionary(base, "kitap\n# comment\n\n")
            .expect("valid lines");
        assert_eq!(added_dup, 0);
        assert_eq!(ov.version(), v0);
        assert!(ov.is_empty());

        // Add genuinely new words (including Turkish diacritic + voicing + proper noun).
        let added = ov
            .add_dictionary(
                base,
                "fintek\nTogg [P:Prop]\nçörçilok [P:Noun; A:Voicing]\nfintek\n",
            )
            .expect("valid new entries");
        assert_eq!(added, 3);
        assert!(ov.version() > v0);
        assert_eq!(ov.root_count(), 3);

        let view = LexiconView::new(base, Some(&ov));
        assert_eq!(view.root_count(), base.root_count() + 3);
        assert_eq!(view.root_tier("fintek", Pos::Noun), 2);
        assert_eq!(view.root_tier("togg", Pos::ProperNoun), 2);
        assert_ne!(
            view.verified_pos_mask("fintek") & (1 << tur_no(Pos::Noun)),
            0
        );
        assert_eq!(
            view.stem_base_override("çörçilok", Pos::Noun),
            Some((None, Some("çörçiloğ")))
        );

        let mut ascii_hits = Vec::new();
        ov.for_each_ascii_target_stem("corcilog", |s| ascii_hits.push(s.to_string()));
        assert_eq!(ascii_hits, vec!["çörçiloğ"]);
    }

    #[test]
    fn overlay_strict_rejects_malformed_lines_transactionally() {
        let base = CompiledLexicon::embedded();
        let mut ov = OverlayLexicon::new();
        let v0 = ov.version();

        // Line 2 has an unknown POS tag; line 1 ("fintek") must NOT be partially applied.
        let err = ov
            .add_dictionary(base, "fintek\nbadword [P:NotAPos]\n")
            .expect_err("must reject unknown POS");
        assert!(matches!(
            err,
            KokekError::InvalidDictionaryLine { line: 2, .. }
        ));
        assert!(ov.is_empty());
        assert_eq!(ov.version(), v0);

        // Unclosed bracket rejected.
        let err2 = ov
            .add_dictionary(base, "foo [P:Noun")
            .expect_err("must reject unclosed bracket");
        assert!(matches!(
            err2,
            KokekError::InvalidDictionaryLine { line: 1, .. }
        ));

        // Lenient mode skips malformed lines and still adds valid ones.
        let added = ov.add_dictionary_lenient(base, "fintek\nbadword [P:NotAPos]\n");
        assert_eq!(added, 1);
        assert_eq!(ov.root_count(), 1);
    }

    #[test]
    fn overlay_lexicon_supports_multipron_and_ext_flags() {
        let base = CompiledLexicon::embedded();
        let mut ov = OverlayLexicon::new();
        let added = ov
            .add_dictionary(
                base,
                "AcmeAI [P:Noun,Prop; Pr:akmeayi,akmeeyay; A:LocaleEn]\n\
                 testküfür [P:Noun; A:Vulgar]\n\
                 özelöznit [P:Noun; A:NoQuote,FamilyMember,NoSuffix,OptLastVowelDrop,NounConsInsert_n,ImplicitP1sg,ImplicitP2sg,ImplicitDative,Reciprocal,NonReciprocal,Reflexive,Informal]\n",
            )
            .expect("valid multipron and extended attribute lines");
        assert_eq!(added, 3);

        // Local overlay root_id queries on OverlayLexicon directly.
        assert_eq!(ov.root_ext_flags(0), ExtRootFlags::LOCALE_EN);
        assert!(!ov.is_vulgar(0));
        let acme_prons: Vec<&str> = ov.root_pronunciations(0).collect();
        assert_eq!(acme_prons, vec!["akmeayi", "akmeeyay"]);

        assert_eq!(ov.root_ext_flags(1), ExtRootFlags::VULGAR);
        assert!(ov.is_vulgar(1));
        assert_eq!(ov.root_pronunciations(1).count(), 0);

        let all_other = ExtRootFlags::NO_QUOTE
            | ExtRootFlags::FAMILY_MEMBER
            | ExtRootFlags::NO_SUFFIX
            | ExtRootFlags::OPT_LAST_VOWEL_DROP
            | ExtRootFlags::NOUN_CONS_INSERT_N
            | ExtRootFlags::IMPLICIT_P1SG
            | ExtRootFlags::IMPLICIT_P2SG
            | ExtRootFlags::IMPLICIT_DATIVE
            | ExtRootFlags::RECIPROCAL
            | ExtRootFlags::NON_RECIPROCAL
            | ExtRootFlags::REFLEXIVE
            | ExtRootFlags::INFORMAL_ROOT;
        assert_eq!(ov.root_ext_flags(2), all_other);

        // Unified LexiconView queries across base + overlay logical root_ids.
        let view = LexiconView::new(base, Some(&ov));
        let mut acme_rid = None;
        view.for_each_stem("acmeai", |hit| {
            if hit.kok.tur == Pos::ProperNoun {
                acme_rid = hit.kok.root_id;
                assert!(hit.kok.ext_flags.contains(ExtRootFlags::LOCALE_EN));
                assert_eq!(hit.kok.okunus, Some("akmeayi"));
            }
        });
        let acme_rid = acme_rid.expect("acmeai stem must resolve via LexiconView");
        assert!(
            view.root_ext_flags(acme_rid)
                .contains(ExtRootFlags::LOCALE_EN)
        );
        assert!(!view.is_vulgar(acme_rid));
        assert_eq!(
            view.root_pronunciations(acme_rid).collect::<Vec<_>>(),
            vec!["akmeayi", "akmeeyay"]
        );

        // Dotless LocaleEn stem ("acmeaı") also resolves to the same logical root_id.
        let mut dotless_rid = None;
        view.for_each_stem("acmeaı", |hit| {
            if hit.kok.tur == Pos::ProperNoun {
                dotless_rid = hit.kok.root_id;
            }
        });
        assert_eq!(dotless_rid, Some(acme_rid));

        let mut vulgar_rid = None;
        view.for_each_stem("testküfür", |hit| {
            vulgar_rid = hit.kok.root_id;
            assert!(hit.kok.ext_flags.contains(ExtRootFlags::VULGAR));
        });
        let vulgar_rid = vulgar_rid.expect("testküfür stem must resolve via LexiconView");
        assert!(view.is_vulgar(vulgar_rid));
        assert!(
            view.root_ext_flags(vulgar_rid)
                .contains(ExtRootFlags::VULGAR)
        );
    }
}
