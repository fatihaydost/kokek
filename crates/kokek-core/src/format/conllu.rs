//! Universal Dependencies v2 `CoNLL-U` structured types, lossless parser/serializer, autonomous
//! Turkish Multi-Word Token (`i-j`) splitter, and `Analyzer` projection methods.
//!
//! Pure `MIT OR Apache-2.0` with zero external runtime dependencies. Under `#[cfg(feature = "ud")]`,
//! [`Analyzer::to_conllu_sentences`] uses `Analyzer::disambiguate_full` for UD lemma/UPOS; under
//! `default = []`, it uses deterministic IG-based projection.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;

use crate::analyze::Analyzer;
use crate::automaton::{Analysis, Morpheme, MorphemeId};
use crate::error::{KokekError, Result};
use crate::phonology::{kesme_mi, kucult_cow};
use crate::tokenize::sentence_spans;
use crate::types::{Pos, PronounKind, SpanKind, UposTag};
use crate::ud::UdFeats;

use super::ig::{
    InflectionalGroup, extract_surface_stem, is_degil, is_imek, is_implicit_imperative,
    is_lexical_derivation, is_participle, is_primary_tam, is_vnoun, pronoun_implicit_agreement,
    resolve_root_lemma, split_inflectional_groups, tail_has_agreement,
};

/// Multi-Word Token (`i-j`) splitting mode for Turkish UD v2 CoNLL-U export.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MwtSplitMode {
    /// UD_Turkish-BOUN default: split both overt bound copulas (`başlıyorlarmış -> başlıyorlar + mış`)
    /// and bound `-ki` (`evdeki -> evde + ki`).
    #[default]
    CopulaAndKi,
    /// Split overt nominal and verbal bound copulas only; keep `-ki` inside a single token.
    CopulaOnly,
    /// Strictly 1:1 surface tokens with no `i-j` MWT range spans.
    None,
}

/// Official CoNLL-U v2 feature-key comparator: case-insensitive ASCII alphabetical order with
/// bracketed sub-features sorted immediately after their base feature (`Number < Number[psor]`).
fn cmp_feat_key(a: &str, b: &str) -> Ordering {
    let mut ai = a
        .bytes()
        .filter(|&c| c != b'[' && c != b']')
        .map(|c| c.to_ascii_lowercase());
    let mut bi = b
        .bytes()
        .filter(|&c| c != b'[' && c != b']')
        .map(|c| c.to_ascii_lowercase());
    loop {
        match (ai.next(), bi.next()) {
            (Some(x), Some(y)) if x != y => return x.cmp(&y),
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => break,
            _ => {}
        }
    }
    let mut ai2 = a.bytes().map(|c| c.to_ascii_lowercase());
    let mut bi2 = b.bytes().map(|c| c.to_ascii_lowercase());
    loop {
        match (ai2.next(), bi2.next()) {
            (Some(x), Some(y)) if x != y => return x.cmp(&y),
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return a.cmp(b),
            _ => {}
        }
    }
}

/// Lossless Universal Dependencies v2 `FEATS` collection stored in canonical CoNLL-U key order.
///
/// Preserves both [`UdFeats`] projections and arbitrary UD v2 treebank keys such as
/// `Definite`, `Degree`, `Polite`, `ExtPos`, `Typo`, `Echo`, and `Foreign`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConlluFeats {
    pairs: Vec<(String, String)>,
}

impl ConlluFeats {
    /// Parses a CoNLL-U column-6 `FEATS` string (`"_"` yields empty features).
    pub fn parse(raw: &str) -> Result<Self> {
        if raw == "_" {
            return Ok(Self::default());
        }
        if raw.is_empty() {
            return Err(KokekError::InvalidLayout {
                format: "CoNLL-U",
                detail: "empty FEATS column",
            });
        }
        let mut feats = Self::default();
        for part in raw.split('|') {
            let Some((k, v)) = part.split_once('=') else {
                return Err(KokekError::InvalidLayout {
                    format: "CoNLL-U",
                    detail: "FEATS entry missing '='",
                });
            };
            if k.is_empty() || v.is_empty() || v.contains('=') {
                return Err(KokekError::InvalidLayout {
                    format: "CoNLL-U",
                    detail: "malformed FEATS key=value pair",
                });
            }
            feats.insert(k, v);
        }
        Ok(feats)
    }

    /// Looks up a feature value by exact key name (e.g. `"Case"`, `"Number[psor]"`).
    #[inline]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .binary_search_by(|(k, _)| cmp_feat_key(k, key))
            .ok()
            .and_then(|idx| self.pairs.get(idx))
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Inserts or replaces a `(key, value)` pair while maintaining canonical CoNLL-U sort order.
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let key = key.into();
        let value = value.into();
        match self.pairs.binary_search_by(|(k, _)| cmp_feat_key(k, &key)) {
            Ok(idx) => {
                if let Some(slot) = self.pairs.get_mut(idx) {
                    slot.0 = key;
                    slot.1 = value;
                }
            }
            Err(idx) => self.pairs.insert(idx, (key, value)),
        }
    }

    /// Inserts `(key, value)` only if `key` is not already present.
    #[inline]
    fn insert_if_absent(&mut self, key: &str, value: &str) {
        if let Err(idx) = self.pairs.binary_search_by(|(k, _)| cmp_feat_key(k, key)) {
            self.pairs.insert(idx, (key.to_string(), value.to_string()));
        }
    }

    /// Removes `key` if present.
    #[inline]
    fn remove(&mut self, key: &str) {
        if let Ok(idx) = self.pairs.binary_search_by(|(k, _)| cmp_feat_key(k, key)) {
            self.pairs.remove(idx);
        }
    }

    /// Returns all `(key, value)` pairs in canonical sorted CoNLL-U order.
    #[inline]
    pub fn pairs(&self) -> &[(String, String)] {
        &self.pairs
    }

    /// Returns `true` iff no features are set (formats as `"_"`).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }
}

impl From<UdFeats> for ConlluFeats {
    fn from(ud: UdFeats) -> Self {
        let mut pairs = Vec::with_capacity(8);
        for (k, v) in ud.as_pairs() {
            pairs.push((k.to_string(), v.to_string()));
        }
        Self { pairs }
    }
}

impl fmt::Display for ConlluFeats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.pairs.is_empty() {
            return f.write_str("_");
        }
        for (i, (k, v)) in self.pairs.iter().enumerate() {
            if i > 0 {
                f.write_str("|")?;
            }
            f.write_str(k)?;
            f.write_str("=")?;
            f.write_str(v)?;
        }
        Ok(())
    }
}

/// Multi-Word Token (`start-end`) range header in CoNLL-U v2 format.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConlluMwtSpan {
    /// First syntactic token ID covered by this surface word (`>= 1`).
    pub start: u32,
    /// Last syntactic token ID covered by this surface word (`> start`).
    pub end: u32,
    /// Original orthographic surface word (e.g. `"evdeki"`, `"başlıyorlarmış"`).
    pub form: String,
    /// Optional column-10 `MISC` attribute string (e.g. `"SpaceAfter=No"`).
    pub misc: Option<String>,
}

/// Single syntactic word row (`1..=N`) in 10-column CoNLL-U v2 format.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConlluToken {
    /// 1-indexed syntactic token ID.
    pub id: u32,
    /// Word form or punctuation symbol.
    pub form: String,
    /// Lemma or stem of the word form.
    pub lemma: String,
    /// Universal Dependencies v2 part-of-speech tag.
    pub upos: UposTag,
    /// Language-specific POS tag, or `"_"` when unspecified.
    pub xpos: String,
    /// Lossless Universal Dependencies v2 morphological features.
    pub feats: ConlluFeats,
    /// Syntactic head token ID (`0` for root; `None` writes `"_"`).
    pub head: Option<u32>,
    /// Universal dependency relation to `head` (`None` writes `"_"`).
    pub deprel: Option<String>,
    /// Column-9 enhanced dependency graph (`None` writes `"_"`).
    pub deps: Option<String>,
    /// Column-10 miscellaneous annotations (`None` writes `"_"`).
    pub misc: Option<String>,
}

/// Enhanced-dependency empty node (`<after_id>.<sub_id>`, e.g. `5.1`) preserved losslessly during
/// CoNLL-U v2 round-trip parsing and serialization.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConlluEmptyNode {
    /// Preceding syntactic token ID (`0` if the empty node precedes token `1`).
    pub after_id: u32,
    /// Positive sub-index (`>= 1`).
    pub sub_id: u32,
    /// Form column (typically `"_"`).
    pub form: String,
    /// Lemma column.
    pub lemma: String,
    /// Optional UPOS tag (`None` writes `"_"`).
    pub upos: Option<UposTag>,
    /// Language-specific POS column (`"_"` when unspecified).
    pub xpos: String,
    /// Morphological features.
    pub feats: ConlluFeats,
    /// Column-9 enhanced dependencies (`None` writes `"_"`).
    pub deps: Option<String>,
    /// Column-10 miscellaneous annotations (`None` writes `"_"`).
    pub misc: Option<String>,
}

/// Structured Universal Dependencies v2 CoNLL-U sentence record.
///
/// Serves as the direct morphology-to-syntax seam for downstream dependency parsing (`kokek-dep`)
/// and lossless treebank I/O (`parse_all` ↔ `to_conllu`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConlluSentence {
    /// Optional `# sent_id = ...` header value.
    pub sent_id: Option<String>,
    /// Sentence raw text (`# text = ...`, omitted when empty).
    pub text: String,
    /// Non-`sent_id`/`text` `# ...` comment lines preserved verbatim in order (e.g. `# newdoc id`,
    /// `# old_sent_id`).
    pub comments: Vec<String>,
    /// Multi-Word Token (`i-j`) range spans.
    pub mwt_spans: Vec<ConlluMwtSpan>,
    /// Syntactic tokens (`1..=N`).
    pub tokens: Vec<ConlluToken>,
    /// Optional enhanced-dependency empty nodes (`i.k`) preserved from external UD v2 files.
    pub empty_nodes: Vec<ConlluEmptyNode>,
}

impl ConlluSentence {
    /// Serializes this sentence to 10-column CoNLL-U v2 text with a trailing newline.
    pub fn to_conllu(&self) -> String {
        let mut out = String::with_capacity(self.tokens.len() * 64 + 64);
        let _ = self.write_conllu(&mut out);
        out
    }

    /// Writes this sentence in 10-column CoNLL-U v2 format into `out` (with trailing newline).
    pub fn write_conllu(&self, out: &mut impl fmt::Write) -> fmt::Result {
        for comment in &self.comments {
            out.write_str(comment)?;
            out.write_char('\n')?;
        }
        if let Some(ref sid) = self.sent_id
            && !sid.is_empty()
        {
            out.write_str("# sent_id = ")?;
            out.write_str(sid)?;
            out.write_char('\n')?;
        }
        if !self.text.is_empty() {
            out.write_str("# text = ")?;
            out.write_str(&self.text)?;
            out.write_char('\n')?;
        }

        // Empty nodes preceding token 1 (`0.k`), if any.
        for en in &self.empty_nodes {
            if en.after_id == 0 {
                write_empty_node_row(en, out)?;
            }
        }

        for tok in &self.tokens {
            if let Some(span) = self.mwt_spans.iter().find(|s| s.start == tok.id) {
                writeln!(
                    out,
                    "{}-{}\t{}\t_\t_\t_\t_\t_\t_\t_\t{}",
                    span.start,
                    span.end,
                    non_empty_field(&span.form),
                    span.misc
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("_")
                )?;
            }
            write!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}\t",
                tok.id,
                non_empty_field(&tok.form),
                non_empty_field(&tok.lemma),
                tok.upos.as_str(),
                non_empty_field(&tok.xpos),
                tok.feats
            )?;
            match tok.head {
                Some(h) => write!(out, "{h}\t")?,
                None => out.write_str("_\t")?,
            }
            out.write_str(
                tok.deprel
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("_"),
            )?;
            out.write_char('\t')?;
            out.write_str(tok.deps.as_deref().filter(|s| !s.is_empty()).unwrap_or("_"))?;
            out.write_char('\t')?;
            out.write_str(tok.misc.as_deref().filter(|s| !s.is_empty()).unwrap_or("_"))?;
            out.write_char('\n')?;

            for en in &self.empty_nodes {
                if en.after_id == tok.id {
                    write_empty_node_row(en, out)?;
                }
            }
        }
        Ok(())
    }

    /// Parses all CoNLL-U v2 sentences from `input` losslessly, preserving comments, MWT spans,
    /// arbitrary `FEATS`, column-9 `DEPS`, and enhanced-dependency empty nodes (`i.k`).
    pub fn parse_all(input: &str) -> Result<Vec<Self>> {
        let mut sentences = Vec::new();
        let mut cur = Self::default();
        let mut has_any_row = false;

        for raw_line in input.lines() {
            let line = raw_line.trim_end_matches('\r');
            if line.trim().is_empty() {
                if has_any_row {
                    sentences.push(std::mem::take(&mut cur));
                    has_any_row = false;
                }
                continue;
            }
            if line.starts_with('#') {
                if let Some(rest) = line.strip_prefix("# sent_id =") {
                    cur.sent_id = Some(rest.trim().to_string());
                } else if let Some(rest) = line.strip_prefix("# text =") {
                    cur.text = rest.trim().to_string();
                } else {
                    cur.comments.push(line.to_string());
                }
                continue;
            }

            let mut cols = [""; 10];
            let mut col_count = 0usize;
            for part in line.split('\t') {
                if col_count >= 10 {
                    return Err(KokekError::InvalidLayout {
                        format: "CoNLL-U",
                        detail: "expected 10 tab-separated columns (too many)",
                    });
                }
                if part.is_empty() {
                    return Err(KokekError::InvalidLayout {
                        format: "CoNLL-U",
                        detail: "empty CoNLL-U column",
                    });
                }
                cols[col_count] = part;
                col_count += 1;
            }
            if col_count != 10 {
                return Err(KokekError::InvalidLayout {
                    format: "CoNLL-U",
                    detail: "expected 10 tab-separated columns",
                });
            }

            has_any_row = true;
            let id_field = cols[0];
            if let Some((a, b)) = id_field.split_once('.') {
                let after_id = a.parse::<u32>().map_err(|_| KokekError::InvalidLayout {
                    format: "CoNLL-U",
                    detail: "invalid empty node major id",
                })?;
                let sub_id = b.parse::<u32>().map_err(|_| KokekError::InvalidLayout {
                    format: "CoNLL-U",
                    detail: "invalid empty node minor id",
                })?;
                if sub_id == 0 {
                    return Err(KokekError::InvalidLayout {
                        format: "CoNLL-U",
                        detail: "empty node minor id must be >= 1",
                    });
                }
                let upos = if cols[3] == "_" {
                    None
                } else {
                    Some(UposTag::parse(cols[3]).ok_or(KokekError::InvalidLayout {
                        format: "CoNLL-U",
                        detail: "invalid UPOS tag on empty node",
                    })?)
                };
                let feats = ConlluFeats::parse(cols[5])?;
                cur.empty_nodes.push(ConlluEmptyNode {
                    after_id,
                    sub_id,
                    form: cols[1].to_string(),
                    lemma: cols[2].to_string(),
                    upos,
                    xpos: cols[4].to_string(),
                    feats,
                    deps: opt_field(cols[8]),
                    misc: opt_field(cols[9]),
                });
            } else if let Some((a, b)) = id_field.split_once('-') {
                let start = a.parse::<u32>().map_err(|_| KokekError::InvalidLayout {
                    format: "CoNLL-U",
                    detail: "invalid MWT start id",
                })?;
                let end = b.parse::<u32>().map_err(|_| KokekError::InvalidLayout {
                    format: "CoNLL-U",
                    detail: "invalid MWT end id",
                })?;
                if start == 0 || end <= start {
                    return Err(KokekError::InvalidLayout {
                        format: "CoNLL-U",
                        detail: "invalid MWT span range",
                    });
                }
                cur.mwt_spans.push(ConlluMwtSpan {
                    start,
                    end,
                    form: cols[1].to_string(),
                    misc: opt_field(cols[9]),
                });
            } else {
                let id = id_field
                    .parse::<u32>()
                    .map_err(|_| KokekError::InvalidLayout {
                        format: "CoNLL-U",
                        detail: "invalid token id",
                    })?;
                if id == 0 {
                    return Err(KokekError::InvalidLayout {
                        format: "CoNLL-U",
                        detail: "token id must be >= 1",
                    });
                }
                let upos = UposTag::parse(cols[3]).ok_or(KokekError::InvalidLayout {
                    format: "CoNLL-U",
                    detail: "invalid UPOS tag",
                })?;
                let feats = ConlluFeats::parse(cols[5])?;
                let head = if cols[6] == "_" {
                    None
                } else {
                    Some(
                        cols[6]
                            .parse::<u32>()
                            .map_err(|_| KokekError::InvalidLayout {
                                format: "CoNLL-U",
                                detail: "invalid HEAD integer",
                            })?,
                    )
                };
                cur.tokens.push(ConlluToken {
                    id,
                    form: cols[1].to_string(),
                    lemma: cols[2].to_string(),
                    upos,
                    xpos: cols[4].to_string(),
                    feats,
                    head,
                    deprel: opt_field(cols[7]),
                    deps: opt_field(cols[8]),
                    misc: opt_field(cols[9]),
                });
            }
        }

        if has_any_row {
            sentences.push(cur);
        }
        Ok(sentences)
    }

    /// Attaches 0-indexed syntactic `heads` and `deprels` matching `self.tokens.len()`.
    pub fn with_dependencies(mut self, heads: &[u32], deprels: &[&str]) -> Result<Self> {
        if heads.len() != self.tokens.len() || deprels.len() != self.tokens.len() {
            return Err(KokekError::InvalidLayout {
                format: "CoNLL-U",
                detail: "heads and deprels length must match token count",
            });
        }
        for ((tok, &head), &deprel) in self.tokens.iter_mut().zip(heads).zip(deprels) {
            tok.head = Some(head);
            tok.deprel = opt_field(deprel);
        }
        Ok(self)
    }
}

#[inline]
fn opt_field(s: &str) -> Option<String> {
    if s == "_" || s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

#[inline]
fn non_empty_field(s: &str) -> &str {
    if s.is_empty() { "_" } else { s }
}

fn write_empty_node_row(en: &ConlluEmptyNode, out: &mut impl fmt::Write) -> fmt::Result {
    writeln!(
        out,
        "{}.{}\t{}\t{}\t{}\t{}\t{}\t_\t_\t{}\t{}",
        en.after_id,
        en.sub_id,
        non_empty_field(&en.form),
        non_empty_field(&en.lemma),
        en.upos.map_or("_", UposTag::as_str),
        non_empty_field(&en.xpos),
        en.feats,
        en.deps.as_deref().filter(|s| !s.is_empty()).unwrap_or("_"),
        en.misc.as_deref().filter(|s| !s.is_empty()).unwrap_or("_")
    )
}

// ---- UD_TURKIC_BOUN Morphological Projection & MWT Splitting ----

struct ProjectedToken {
    lemma: String,
    upos: UposTag,
    xpos: &'static str,
    feats: ConlluFeats,
    derived_from: Option<String>,
}

struct MwtSplit {
    form1: String,
    part1: ProjectedToken,
    form2: String,
    part2: ProjectedToken,
    derived_from: Option<String>,
}

#[inline]
fn is_subordinating_conj(low: &str) -> bool {
    matches!(
        low,
        "ki" | "eğer" | "çünkü" | "şayet" | "madem" | "mademki" | "diye" | "halbuki" | "oysaki"
    )
}

#[inline]
fn is_focus_particle(low: &str) -> bool {
    matches!(low, "da" | "de")
}

#[inline]
fn is_locative_pronoun(root: &str) -> bool {
    matches!(root, "bura" | "şura" | "ora")
}

#[inline]
fn is_negative_pronoun(root: &str) -> bool {
    matches!(root, "hiçbiri" | "hiçkimse" | "kimse")
}

fn project_unknown(surface: &str, kind: SpanKind) -> ProjectedToken {
    if kind == SpanKind::Punctuation
        || (!surface.is_empty() && !surface.chars().any(char::is_alphanumeric))
    {
        let upos = if kind == SpanKind::Punctuation
            || surface.chars().all(|c| {
                c.is_ascii_punctuation()
                    || matches!(c, '“' | '”' | '‘' | '’' | '…' | '–' | '—' | '«' | '»')
            }) {
            UposTag::Punct
        } else {
            UposTag::Sym
        };
        let xpos = if upos == UposTag::Punct { "Punc" } else { "_" };
        return ProjectedToken {
            lemma: surface.to_string(),
            upos,
            xpos,
            feats: ConlluFeats::default(),
            derived_from: None,
        };
    }
    if kind == SpanKind::Address {
        return ProjectedToken {
            lemma: surface.to_string(),
            upos: UposTag::X,
            xpos: "_",
            feats: ConlluFeats::default(),
            derived_from: None,
        };
    }
    if kind == SpanKind::Number {
        let mut feats = ConlluFeats::default();
        feats.insert(
            "NumType",
            if surface.ends_with('.') {
                "Ord"
            } else {
                "Card"
            },
        );
        return ProjectedToken {
            lemma: surface.to_string(),
            upos: UposTag::Num,
            xpos: "ANum",
            feats,
            derived_from: None,
        };
    }
    if surface.chars().next().is_some_and(char::is_uppercase) {
        let mut feats = ConlluFeats::default();
        feats.insert("Case", "Nom");
        feats.insert("Number", "Sing");
        feats.insert("Person", "3");
        return ProjectedToken {
            lemma: surface.to_string(),
            upos: UposTag::Propn,
            xpos: "Prop",
            feats,
            derived_from: None,
        };
    }
    ProjectedToken {
        lemma: kucult_cow(surface).into_owned(),
        upos: UposTag::X,
        xpos: "_",
        feats: ConlluFeats::default(),
        derived_from: None,
    }
}

fn project_question_particle(morphemes: &[Morpheme]) -> ProjectedToken {
    let mut feats = ConlluFeats::default();
    let mut voices = Vec::new();
    let mut moods = BTreeSet::new();
    extract_inflectional_feats(morphemes, true, &mut feats, &mut voices, &mut moods);
    feats.insert_if_absent("Number", "Sing");
    feats.insert_if_absent("Person", "3");
    feats.insert_if_absent("Tense", "Pres");
    if feats.get("Tense") == Some("Pres") {
        feats.insert_if_absent("Aspect", "Imp");
    }
    if !moods.is_empty() {
        let joined: String = moods.into_iter().collect();
        feats.insert("Mood", joined);
    }
    ProjectedToken {
        lemma: "mi".to_string(),
        upos: UposTag::Aux,
        xpos: "Ques",
        feats,
        derived_from: None,
    }
}

fn project_overt_auxiliary(analysis: &Analysis, morphemes: &[Morpheme]) -> ProjectedToken {
    let degil = is_degil(analysis);
    let mut feats = ConlluFeats::default();
    let mut voices = Vec::new();
    let mut moods = BTreeSet::new();
    extract_inflectional_feats(morphemes, false, &mut feats, &mut voices, &mut moods);
    if !moods.is_empty() {
        let joined: String = moods.into_iter().collect();
        feats.insert("Mood", joined);
    }
    if feats.get("VerbForm").is_none() {
        feats.insert_if_absent("Number", "Sing");
        feats.insert_if_absent("Person", "3");
        feats.insert_if_absent("Tense", "Pres");
    }
    feats.insert("Polarity", if degil { "Neg" } else { "Pos" });
    ProjectedToken {
        lemma: if degil { "değil" } else { "i" }.to_string(),
        upos: UposTag::Aux,
        xpos: "Overt",
        feats,
        derived_from: None,
    }
}

fn project_existential(analysis: &Analysis, morphemes: &[Morpheme]) -> ProjectedToken {
    let mut feats = ConlluFeats::default();
    let mut voices = Vec::new();
    let mut moods = BTreeSet::new();
    extract_inflectional_feats(morphemes, false, &mut feats, &mut voices, &mut moods);
    feats.insert_if_absent("Number", "Sing");
    feats.insert_if_absent("Person", "3");
    feats.insert(
        "Polarity",
        if analysis.root == "yok" { "Neg" } else { "Pos" },
    );
    ProjectedToken {
        lemma: analysis.root.clone(),
        upos: UposTag::Noun,
        xpos: "Exist",
        feats,
        derived_from: None,
    }
}

fn project_bound_copula(copula_morphemes: &[Morpheme]) -> ProjectedToken {
    let mut feats = ConlluFeats::default();
    let mut voices = Vec::new();
    let mut moods = BTreeSet::new();
    extract_inflectional_feats(copula_morphemes, false, &mut feats, &mut voices, &mut moods);
    let has_cop = copula_morphemes.iter().any(|m| m.id == MorphemeId::Cop);
    let has_past = copula_morphemes.iter().any(|m| m.id == MorphemeId::Past);
    if has_cop {
        feats.insert_if_absent("Aspect", "Perf");
    }
    if !moods.is_empty() {
        let joined: String = moods.into_iter().collect();
        feats.insert("Mood", joined);
    }
    if feats.get("VerbForm").is_none() {
        feats.insert_if_absent("Number", "Sing");
        feats.insert_if_absent("Person", "3");
        if !has_past && !has_cop {
            feats.insert_if_absent("Polarity", "Pos");
        }
        feats.insert_if_absent("Tense", "Pres");
    }
    ProjectedToken {
        lemma: "i".to_string(),
        upos: UposTag::Aux,
        xpos: "Zero",
        feats,
        derived_from: None,
    }
}

fn project_bound_ki(ki_tail: &[Morpheme], is_inflected_pronominal: bool) -> ProjectedToken {
    if !is_inflected_pronominal {
        return ProjectedToken {
            lemma: "ki".to_string(),
            upos: UposTag::Part,
            xpos: "Attr",
            feats: ConlluFeats::default(),
            derived_from: None,
        };
    }
    let mut feats = ConlluFeats::default();
    let mut voices = Vec::new();
    let mut moods = BTreeSet::new();
    extract_inflectional_feats(ki_tail, false, &mut feats, &mut voices, &mut moods);
    feats.insert_if_absent("Case", "Nom");
    feats.insert_if_absent("Number", "Sing");
    feats.insert_if_absent("Person", "3");
    ProjectedToken {
        lemma: "ki".to_string(),
        upos: UposTag::Pron,
        xpos: "Rel",
        feats,
        derived_from: None,
    }
}

fn project_analysis_slice(
    analysis: &Analysis,
    igs: &[InflectionalGroup],
    end_group: usize,
    explicit_morphemes: Option<&[Morpheme]>,
    surface: &str,
) -> ProjectedToken {
    let end_group = end_group.min(igs.len().saturating_sub(1));
    let mds: &[Morpheme] = match explicit_morphemes {
        Some(slice) => slice,
        None => {
            let end_idx = (igs[end_group].tail_end as usize).min(analysis.morphemes.len());
            &analysis.morphemes[..end_idx]
        }
    };

    if analysis.pos == Pos::Question {
        return project_question_particle(mds);
    }
    if is_imek(analysis) || is_degil(analysis) {
        return project_overt_auxiliary(analysis, mds);
    }
    if matches!(analysis.pos, Pos::Adjective | Pos::Noun)
        && matches!(analysis.root.as_str(), "var" | "yok")
        && end_group == 0
    {
        return project_existential(analysis, mds);
    }

    let base_root_lemma = resolve_root_lemma(analysis, surface, true);
    let mut current_lemma = base_root_lemma.clone();
    let mut derived_from: Option<String> = None;
    let mut effective_pos = analysis.pos;
    let mut built_surface = extract_surface_stem(analysis, surface).to_string();
    igs[0].push_surface(analysis, &mut built_surface);

    let mut has_participle = false;
    let mut has_vnoun = false;
    let mut has_inf1 = false;
    let mut has_converb = false;
    let mut zero_nominalized_num = false;
    let mut last_lex_group = 0usize;

    for (g, &ig) in igs.iter().enumerate().take(end_group + 1).skip(1) {
        if let Some(deriv) = ig.derivation {
            let dsurf = ig.deriv_surface(analysis);
            if is_lexical_derivation(deriv) {
                if !dsurf.is_empty() {
                    let mut cand = String::with_capacity(built_surface.len() + dsurf.len());
                    cand.push_str(&built_surface);
                    cand.push_str(dsurf);
                    if matches!(deriv, MorphemeId::Ness | MorphemeId::Dim) && cand.ends_with('ğ') {
                        cand.pop();
                        cand.push('k');
                    }
                    current_lemma = cand;
                }
                if derived_from.is_none() {
                    derived_from = Some(base_root_lemma.clone());
                }
                last_lex_group = g;
                effective_pos = ig.pos;
                has_participle = false;
                has_vnoun = false;
                has_inf1 = false;
                has_converb = false;
                zero_nominalized_num = false;
            } else if is_participle(deriv) {
                has_participle = true;
            } else if is_vnoun(deriv) {
                has_vnoun = true;
                if deriv == MorphemeId::Inf1 {
                    has_inf1 = true;
                }
            } else if super::ig::is_converb(deriv) {
                has_converb = true;
            } else if deriv == MorphemeId::Zero
                && ig.pos == Pos::Noun
                && !has_participle
                && !has_vnoun
            {
                if effective_pos == Pos::Numeral {
                    zero_nominalized_num = true;
                } else {
                    effective_pos = Pos::Noun;
                }
            } else if deriv != MorphemeId::Zero {
                effective_pos = ig.pos;
            }
        }
        ig.push_surface(analysis, &mut built_surface);
    }

    let active_start = if last_lex_group > 0 {
        (igs[last_lex_group].tail_start as usize).min(mds.len())
    } else {
        0
    };
    let active_mds = &mds[active_start..];
    for m in active_mds {
        if is_participle(m.id) {
            has_participle = true;
        } else if is_vnoun(m.id) {
            has_vnoun = true;
            if m.id == MorphemeId::Inf1 {
                has_inf1 = true;
            }
        } else if super::ig::is_converb(m.id) {
            has_converb = true;
        }
    }

    let is_derived = derived_from.is_some();
    let upos = determine_upos(
        analysis,
        effective_pos,
        has_participle,
        has_vnoun,
        has_converb,
        surface,
        is_derived,
    );
    let xpos = determine_xpos(
        analysis,
        upos,
        has_participle,
        has_vnoun,
        has_converb,
        zero_nominalized_num,
    );

    let mut feats = ConlluFeats::default();
    let mut voices: Vec<&'static str> = Vec::with_capacity(2);
    let mut moods: BTreeSet<&'static str> = BTreeSet::new();

    apply_root_lexical_feats(analysis, upos, is_derived, &mut feats);
    extract_inflectional_feats(active_mds, false, &mut feats, &mut voices, &mut moods);

    // Bare imperative verb (`gel`, `gelme`, `okut`, `gelin`).
    let last_ig = igs[end_group];
    if upos == UposTag::Verb
        && !has_participle
        && !has_vnoun
        && !has_converb
        && explicit_morphemes.is_none()
        && is_implicit_imperative(analysis, last_ig, true)
    {
        moods.insert("Imp");
        if !tail_has_agreement(last_ig.tail(analysis)) {
            feats.insert_if_absent("Number", "Sing");
            feats.insert_if_absent("Person", "2");
        }
    }

    if !voices.is_empty() {
        let joined: String = voices.into_iter().collect();
        feats.insert("Voice", joined);
    }
    if !moods.is_empty() {
        let joined: String = moods.into_iter().collect();
        feats.insert("Mood", joined);
    }

    apply_default_category_feats(
        upos,
        has_participle,
        has_vnoun,
        has_inf1,
        has_converb,
        zero_nominalized_num,
        &mut feats,
    );

    ProjectedToken {
        lemma: current_lemma,
        upos,
        xpos,
        feats,
        derived_from,
    }
}

fn determine_upos(
    analysis: &Analysis,
    effective_pos: Pos,
    has_participle: bool,
    has_vnoun: bool,
    has_converb: bool,
    surface: &str,
    is_derived: bool,
) -> UposTag {
    if has_participle || has_vnoun || has_converb {
        return UposTag::Verb;
    }
    if !is_derived
        && (analysis.pos == Pos::ProperNoun
            || (analysis.pos == Pos::Abbreviation
                && surface.chars().next().is_some_and(char::is_uppercase)))
    {
        return UposTag::Propn;
    }
    match effective_pos {
        Pos::Noun | Pos::Abbreviation => UposTag::Noun,
        Pos::ProperNoun => UposTag::Propn,
        Pos::Verb => UposTag::Verb,
        Pos::Adjective => UposTag::Adj,
        Pos::Adverb | Pos::Duplicator => UposTag::Adv,
        Pos::Pronoun(_) => UposTag::Pron,
        Pos::Determiner => UposTag::Det,
        Pos::Numeral => UposTag::Num,
        Pos::Postposition => UposTag::Adp,
        Pos::Conjunction => {
            let low = kucult_cow(surface);
            if is_focus_particle(low.as_ref()) {
                UposTag::Part
            } else if is_subordinating_conj(low.as_ref()) {
                UposTag::Sconj
            } else {
                UposTag::Cconj
            }
        }
        Pos::Interjection => UposTag::Intj,
        Pos::Question => UposTag::Aux,
    }
}

fn determine_xpos(
    analysis: &Analysis,
    upos: UposTag,
    has_participle: bool,
    has_vnoun: bool,
    has_converb: bool,
    zero_nominalized_num: bool,
) -> &'static str {
    if upos == UposTag::Part && analysis.pos == Pos::Conjunction {
        return "Emph";
    }
    if upos == UposTag::Num {
        return if zero_nominalized_num { "NNum" } else { "ANum" };
    }
    if upos == UposTag::Verb {
        if has_participle {
            return "Ptcp";
        }
        if has_vnoun {
            return "Vnoun";
        }
        if has_converb {
            return "Conv";
        }
        return "_";
    }
    if let Pos::Pronoun(kind) = analysis.pos {
        if analysis.root == "birbiri" {
            return "Recip";
        }
        return match kind {
            PronounKind::Personal => "Pers",
            PronounKind::Demonstrative => "Demons",
            PronounKind::Question => "Ques",
            PronounKind::Reflexive => "Reflex",
            PronounKind::Quantifier => "Quant",
            PronounKind::Other => "_",
        };
    }
    if upos == UposTag::Adj { "Adj" } else { "_" }
}

fn apply_root_lexical_feats(
    analysis: &Analysis,
    upos: UposTag,
    is_derived: bool,
    feats: &mut ConlluFeats,
) {
    if is_derived {
        return;
    }
    if analysis.pos == Pos::Abbreviation {
        feats.insert("Abbr", "Yes");
    }
    if analysis.pos == Pos::Duplicator {
        feats.insert("Echo", "Rdp");
    }
    match upos {
        UposTag::Num => {
            let nt = if analysis.root.ends_with('.') {
                "Ord"
            } else if let Some((_, id, _)) = crate::ud::sayi_temel_koku(&analysis.root) {
                match id {
                    MorphemeId::Ord => "Ord",
                    MorphemeId::Dist => "Dist",
                    _ => "Card",
                }
            } else {
                "Card"
            };
            feats.insert("NumType", nt);
        }
        UposTag::Det => {
            let pt = match analysis.root.as_str() {
                "bu" | "şu" | "o" | "her" | "tüm" | "bütün" => "Dem",
                "hiçbir" => "Neg",
                "hangi" | "kaç" => "Int",
                _ => "Ind",
            };
            feats.insert("PronType", pt);
        }
        UposTag::Pron => {
            if analysis.root == "birbiri" {
                feats.insert("PronType", "Rcp");
            } else if is_negative_pronoun(&analysis.root) {
                feats.insert("PronType", "Neg");
            } else if is_locative_pronoun(&analysis.root) {
                feats.insert("PronType", "Loc");
            } else if let Pos::Pronoun(kind) = analysis.pos {
                match kind {
                    PronounKind::Personal => {
                        feats.insert("PronType", "Prs");
                        match pronoun_implicit_agreement(&analysis.root) {
                            MorphemeId::A1sg => {
                                feats.insert("Number", "Sing");
                                feats.insert("Person", "1");
                            }
                            MorphemeId::A2sg => {
                                feats.insert("Number", "Sing");
                                feats.insert("Person", "2");
                            }
                            MorphemeId::A1pl => {
                                feats.insert("Number", "Plur");
                                feats.insert("Person", "1");
                            }
                            MorphemeId::A2pl => {
                                feats.insert("Number", "Plur");
                                feats.insert("Person", "2");
                            }
                            _ => {
                                feats.insert("Number", "Sing");
                                feats.insert("Person", "3");
                            }
                        }
                    }
                    PronounKind::Demonstrative => feats.insert("PronType", "Dem"),
                    PronounKind::Question => feats.insert("PronType", "Int"),
                    PronounKind::Reflexive => feats.insert("PronType", "Prs"),
                    PronounKind::Quantifier | PronounKind::Other => {
                        feats.insert("PronType", "Ind");
                    }
                }
            }
        }
        _ => {}
    }
}

fn clear_agreement(feats: &mut ConlluFeats) {
    feats.remove("Number");
    feats.remove("Person");
}

fn extract_inflectional_feats(
    morphemes: &[Morpheme],
    is_question_particle: bool,
    feats: &mut ConlluFeats,
    voices: &mut Vec<&'static str>,
    moods: &mut BTreeSet<&'static str>,
) {
    let mut seen_past = false;
    let mut seen_narr = false;

    for m in morphemes {
        let id = m.id;
        if is_lexical_derivation(id) || id == MorphemeId::Rel {
            feats.remove("Case");
            feats.remove("Number");
            feats.remove("Person");
            feats.remove("Number[psor]");
            feats.remove("Person[psor]");
            feats.remove("VerbForm");
            feats.remove("Aspect");
            feats.remove("Tense");
            feats.remove("Polarity");
            feats.remove("Evident");
            feats.remove("Mood");
            feats.remove("Voice");
            voices.clear();
            moods.clear();
            continue;
        }

        match id {
            MorphemeId::A1sg => {
                feats.insert("Number", "Sing");
                feats.insert("Person", "1");
            }
            MorphemeId::A2sg => {
                feats.insert("Number", "Sing");
                feats.insert("Person", "2");
            }
            MorphemeId::A3sg => {
                feats.insert("Number", "Sing");
                feats.insert("Person", "3");
            }
            MorphemeId::A1pl => {
                feats.insert("Number", "Plur");
                feats.insert("Person", "1");
            }
            MorphemeId::A2pl => {
                feats.insert("Number", "Plur");
                feats.insert("Person", "2");
            }
            MorphemeId::A3pl => {
                feats.insert("Number", "Plur");
                feats.insert("Person", "3");
            }

            MorphemeId::P1sg => {
                feats.insert("Number[psor]", "Sing");
                feats.insert("Person[psor]", "1");
            }
            MorphemeId::P2sg => {
                feats.insert("Number[psor]", "Sing");
                feats.insert("Person[psor]", "2");
            }
            MorphemeId::P3sg => {
                feats.insert("Number[psor]", "Sing");
                feats.insert("Person[psor]", "3");
            }
            MorphemeId::P1pl => {
                feats.insert("Number[psor]", "Plur");
                feats.insert("Person[psor]", "1");
            }
            MorphemeId::P2pl => {
                feats.insert("Number[psor]", "Plur");
                feats.insert("Person[psor]", "2");
            }
            MorphemeId::P3pl => {
                feats.insert("Number[psor]", "Plur");
                feats.insert("Person[psor]", "3");
            }

            MorphemeId::Nom
            | MorphemeId::Acc
            | MorphemeId::Dat
            | MorphemeId::Loc
            | MorphemeId::Abl
            | MorphemeId::Gen
            | MorphemeId::Ins
            | MorphemeId::Equ => {
                feats.insert("Case", id.as_str());
            }

            MorphemeId::Caus => voices.push("Cau"),
            MorphemeId::Pass => voices.push("Pass"),
            MorphemeId::Reflex => voices.push("Rfl"),
            MorphemeId::Recip => voices.push("Rcp"),

            MorphemeId::Neg => feats.insert("Polarity", "Neg"),
            MorphemeId::Able => {
                moods.insert("Pot");
            }
            MorphemeId::Unable => {
                moods.insert("Pot");
                feats.insert("Polarity", "Neg");
            }

            MorphemeId::Hastily => feats.insert("Aspect", "Rapid"),
            MorphemeId::Stay | MorphemeId::EverSince | MorphemeId::Repeat => {
                feats.insert("Aspect", "Dur");
            }
            MorphemeId::Almost => feats.insert("Aspect", "Prosp"),

            MorphemeId::Past => {
                if seen_narr {
                    feats.insert("Tense", "Pqp");
                    feats.insert_if_absent("Aspect", "Perf");
                    feats.remove("Evident");
                } else {
                    feats.insert_if_absent("Aspect", "Perf");
                    feats.insert("Evident", "Fh");
                    feats.insert("Tense", "Past");
                }
                seen_past = true;
            }
            MorphemeId::Narr => {
                if seen_past {
                    feats.insert("Tense", "Pqp");
                    feats.insert_if_absent("Aspect", "Perf");
                } else {
                    feats.insert("Evident", "Nfh");
                    feats.insert("Tense", "Past");
                }
                seen_narr = true;
            }
            MorphemeId::Prog1 | MorphemeId::Prog2 => {
                feats.insert("Aspect", "Prog");
                feats.insert("Tense", "Pres");
            }
            MorphemeId::Aor => {
                feats.insert("Aspect", "Hab");
                feats.insert("Tense", "Pres");
            }
            MorphemeId::Fut => {
                feats.insert("Aspect", "Imp");
                feats.insert("Tense", "Fut");
            }
            MorphemeId::Pres => {
                if !is_question_particle {
                    feats.insert_if_absent("Tense", "Pres");
                }
            }
            MorphemeId::Opt => {
                moods.insert("Opt");
            }
            MorphemeId::Desr => {
                moods.insert("Des");
            }
            MorphemeId::Cond => {
                moods.insert("Cnd");
            }
            MorphemeId::Neces => {
                moods.insert("Nec");
                feats.insert_if_absent("Tense", "Pres");
            }
            MorphemeId::Cop => {
                moods.insert("Gen");
            }

            MorphemeId::PresPart => {
                feats.insert("VerbForm", "Part");
                feats.insert("Tense", "Pres");
                clear_agreement(feats);
            }
            MorphemeId::PastPart => {
                feats.insert("VerbForm", "Part");
                feats.insert("Aspect", "Perf");
                feats.insert("Tense", "Past");
                clear_agreement(feats);
            }
            MorphemeId::NarrPart => {
                feats.insert("VerbForm", "Part");
                feats.insert("Aspect", "Perf");
                feats.insert("Evident", "Nfh");
                feats.insert("Tense", "Past");
                clear_agreement(feats);
            }
            MorphemeId::FutPart => {
                feats.insert("VerbForm", "Part");
                feats.insert("Aspect", "Imp");
                feats.insert("Tense", "Fut");
                clear_agreement(feats);
            }
            MorphemeId::AorPart => {
                feats.insert("VerbForm", "Part");
                feats.insert("Aspect", "Hab");
                feats.insert("Tense", "Pres");
            }
            MorphemeId::FeelLike => {
                feats.insert("VerbForm", "Part");
                moods.insert("Des");
            }

            MorphemeId::Inf1
            | MorphemeId::Inf2
            | MorphemeId::Inf3
            | MorphemeId::ActOf
            | MorphemeId::NotState => {
                feats.insert("VerbForm", "Vnoun");
                if id == MorphemeId::NotState {
                    feats.insert("Polarity", "Neg");
                }
                clear_agreement(feats);
            }

            MorphemeId::ByDoingSo
            | MorphemeId::While
            | MorphemeId::When
            | MorphemeId::SinceDoingSo
            | MorphemeId::AsLongAs
            | MorphemeId::AfterDoingSo
            | MorphemeId::Adamantly
            | MorphemeId::AsIf
            | MorphemeId::WithoutHavingDoneSo
            | MorphemeId::WithoutBeingAbleToHaveDoneSo => {
                feats.insert("VerbForm", "Conv");
                match id {
                    MorphemeId::ByDoingSo => feats.insert_if_absent("Aspect", "Imp"),
                    MorphemeId::When => feats.insert_if_absent("Aspect", "Perf"),
                    MorphemeId::WithoutHavingDoneSo => feats.insert("Polarity", "Neg"),
                    MorphemeId::WithoutBeingAbleToHaveDoneSo => {
                        moods.insert("Pot");
                        feats.insert("Polarity", "Neg");
                    }
                    _ => {}
                }
                if id != MorphemeId::While {
                    clear_agreement(feats);
                }
            }
            _ => {}
        }
    }
}

fn apply_default_category_feats(
    upos: UposTag,
    has_participle: bool,
    has_vnoun: bool,
    has_inf1: bool,
    has_converb: bool,
    zero_nominalized_num: bool,
    feats: &mut ConlluFeats,
) {
    if matches!(upos, UposTag::Noun | UposTag::Propn | UposTag::Pron) || zero_nominalized_num {
        feats.insert_if_absent("Case", "Nom");
        feats.insert_if_absent("Number", "Sing");
        feats.insert_if_absent("Person", "3");
        return;
    }
    if upos == UposTag::Verb {
        feats.insert_if_absent("Polarity", "Pos");
        if has_vnoun {
            feats.insert_if_absent("Case", "Nom");
            if has_inf1 {
                clear_agreement(feats);
            } else {
                feats.insert_if_absent("Number", "Sing");
                feats.insert_if_absent("Person", "3");
            }
        } else if has_participle {
            let has_nom_or_plur =
                feats.get("Case").is_some() || feats.get("Number") == Some("Plur");
            if has_nom_or_plur {
                feats.insert_if_absent("Case", "Nom");
                feats.insert_if_absent("Number", "Sing");
                feats.insert_if_absent("Person", "3");
            } else {
                clear_agreement(feats);
            }
        } else if !has_converb {
            feats.insert_if_absent("Number", "Sing");
            feats.insert_if_absent("Person", "3");
        }
    }
}

#[inline]
fn can_slice_tail(form: &str, tail_len: usize) -> bool {
    if tail_len == 0 || tail_len >= form.len() {
        return false;
    }
    let cut = form.len() - tail_len;
    if !form.is_char_boundary(cut) {
        return false;
    }
    let tail_slice = &form[cut..];
    !tail_slice.chars().any(kesme_mi)
}

#[inline]
fn find_secondary_copula_index(tail: &[Morpheme]) -> Option<usize> {
    let mut primary_tam: Option<MorphemeId> = None;
    for (i, m) in tail.iter().enumerate() {
        if primary_tam.is_none() {
            if is_primary_tam(m.id) {
                primary_tam = Some(m.id);
            }
        } else {
            let is_cop = matches!(m.id, MorphemeId::Past | MorphemeId::Narr | MorphemeId::Cond)
                || (m.id == MorphemeId::Cop
                    && matches!(primary_tam, Some(MorphemeId::Narr | MorphemeId::Fut)));
            if is_cop {
                if tail[i + 1..]
                    .iter()
                    .any(|nm| matches!(nm.id, MorphemeId::While | MorphemeId::AsIf))
                {
                    return None;
                }
                return Some(i);
            }
        }
    }
    None
}

#[inline]
fn slice_mwt_forms(form: &str, tail_len: usize) -> (String, String) {
    let mut cut = form.len() - tail_len;
    if let Some(prev) = form[..cut].chars().next_back()
        && kesme_mi(prev)
        && cut > prev.len_utf8()
    {
        cut -= prev.len_utf8();
    }
    (form[..cut].to_string(), form[cut..].to_string())
}

fn try_split_mwt(form: &str, analysis: &Analysis, mode: MwtSplitMode) -> Option<MwtSplit> {
    if mode == MwtSplitMode::None {
        return None;
    }
    let igs = split_inflectional_groups(analysis);
    let gc = igs.len();

    if gc >= 2 {
        // Case 1a: Nominal/adjectival copular converb `-yken` (`Zero -> Verb | While -> Adv`).
        if gc >= 3 {
            let prev = igs[gc - 2];
            let last = igs[gc - 1];
            if prev.is_zero_copula() && last.derivation == Some(MorphemeId::While) {
                let cop_len = prev.surface_byte_len(analysis) + last.surface_byte_len(analysis);
                if can_slice_tail(form, cop_len) {
                    let (form1, form2) = slice_mwt_forms(form, cop_len);
                    let cop_start = prev.tail_start as usize;
                    let cop_mds = &analysis.morphemes[cop_start..];
                    let part1 = project_analysis_slice(analysis, &igs, gc - 3, None, &form1);
                    let part2 = project_bound_copula(cop_mds);
                    let derived_from = part1.derived_from.clone();
                    return Some(MwtSplit {
                        form1,
                        part1,
                        form2,
                        part2,
                        derived_from,
                    });
                }
            }
        }

        // Case 1b: Final IG is `Zero -> Verb` (`İstanbul'daydı`, `vardı`, `evdeyim`, `evdedir`).
        let last = igs[gc - 1];
        if last.is_zero_copula()
            && !last
                .tail(analysis)
                .iter()
                .any(|m| matches!(m.id, MorphemeId::While | MorphemeId::AsIf))
        {
            let cop_len = last.surface_byte_len(analysis);
            if can_slice_tail(form, cop_len) {
                let (form1, form2) = slice_mwt_forms(form, cop_len);
                let part1 = project_analysis_slice(analysis, &igs, gc - 2, None, &form1);
                let part2 = project_bound_copula(last.tail(analysis));
                let derived_from = part1.derived_from.clone();
                return Some(MwtSplit {
                    form1,
                    part1,
                    form2,
                    part2,
                    derived_from,
                });
            }
        }

        // Case 2: Bound `-ki` (`evdeki`, `evdekiler`, `seninkiyle`).
        if mode == MwtSplitMode::CopulaAndKi
            && let Some(ki_split) = try_split_bound_ki(form, analysis, &igs)
        {
            return Some(ki_split);
        }
    }

    // Case 3: Compound-tense / `-dIr` finite verb in last IG (`başlıyorlarmış`, `olmayacaktır`).
    let last = igs[gc - 1];
    if last.pos == Pos::Verb && !is_degil(analysis) && !is_imek(analysis) {
        let last_tail = last.tail(analysis);
        if let Some(sec_rel_idx) = find_secondary_copula_index(last_tail) {
            let cop_slice = &last_tail[sec_rel_idx..];
            let cop_len: usize = cop_slice.iter().map(|m| m.surface.len()).sum();
            if can_slice_tail(form, cop_len) {
                let (form1, form2) = slice_mwt_forms(form, cop_len);
                let host_end = (last.tail_start as usize) + sec_rel_idx;
                let host_mds = &analysis.morphemes[..host_end];
                let mut part1 =
                    project_analysis_slice(analysis, &igs, gc - 1, Some(host_mds), &form1);
                part1.feats.insert_if_absent("VerbForm", "Part");
                let part2 = project_bound_copula(cop_slice);
                let derived_from = part1.derived_from.clone();
                return Some(MwtSplit {
                    form1,
                    part1,
                    form2,
                    part2,
                    derived_from,
                });
            }
        }
    }

    None
}

fn try_split_bound_ki(
    form: &str,
    analysis: &Analysis,
    igs: &[InflectionalGroup],
) -> Option<MwtSplit> {
    let gc = igs.len();
    let mut rel_idx: Option<usize> = None;
    for (g, &ig) in igs.iter().enumerate().skip(1) {
        if ig.derivation == Some(MorphemeId::Rel) {
            rel_idx = Some(g);
        } else if rel_idx.is_some() && ig.derivation.is_some_and(is_lexical_derivation) {
            return None;
        }
    }
    let rel_g = rel_idx?;
    let mut ki_len = 0usize;
    for &ig in &igs[rel_g..] {
        ki_len += ig.surface_byte_len(analysis);
    }
    if !can_slice_tail(form, ki_len) {
        return None;
    }

    let is_inflected_pron = rel_g + 1 < gc || matches!(igs[rel_g].pos, Pos::Pronoun(_));
    let cut = form.len() - ki_len;
    let form1 = form[..cut].to_string();
    let form2 = form[cut..].to_string();
    let ki_tail_start = (igs[rel_g].tail_start as usize).min(analysis.morphemes.len());
    let ki_tail = &analysis.morphemes[ki_tail_start..];
    let part1 = project_analysis_slice(analysis, igs, rel_g - 1, None, &form1);
    let part2 = project_bound_ki(ki_tail, is_inflected_pron);
    let derived_from = part1.derived_from.clone();
    Some(MwtSplit {
        form1,
        part1,
        form2,
        part2,
        derived_from,
    })
}

fn reconcile_ud_upos(
    proj: &mut ProjectedToken,
    ud_upos: UposTag,
    surface: &str,
    analysis: Option<&Analysis>,
) {
    let prev_upos = proj.upos;
    proj.upos = ud_upos;
    match ud_upos {
        UposTag::Punct => {
            proj.xpos = "Punc";
            proj.feats = ConlluFeats::default();
        }
        UposTag::Cconj
        | UposTag::Sconj
        | UposTag::Adp
        | UposTag::Part
        | UposTag::Intj
        | UposTag::Sym
        | UposTag::X => {
            proj.feats = ConlluFeats::default();
        }
        UposTag::Det => {
            proj.feats = ConlluFeats::default();
            let low = kucult_cow(surface);
            let pt = match low.as_ref() {
                "bu" | "şu" | "o" | "her" | "tüm" | "bütün" => "Dem",
                "hiçbir" => "Neg",
                "hangi" | "kaç" => "Int",
                _ => "Ind",
            };
            proj.feats.insert("PronType", pt);
        }
        UposTag::Adj | UposTag::Adv => {
            if prev_upos == UposTag::Verb
                || (matches!(prev_upos, UposTag::Noun | UposTag::Propn)
                    && analysis.is_none_or(|a| a.morphemes.is_empty()))
            {
                proj.feats = ConlluFeats::default();
            }
        }
        UposTag::Noun | UposTag::Propn
            if prev_upos != UposTag::Noun && prev_upos != UposTag::Propn =>
        {
            for k in [
                "Aspect", "Evident", "Mood", "Polarity", "Tense", "VerbForm", "Voice", "PronType",
                "NumType",
            ] {
                proj.feats.remove(k);
            }
            proj.feats.insert_if_absent("Case", "Nom");
            proj.feats.insert_if_absent("Number", "Sing");
            proj.feats.insert_if_absent("Person", "3");
        }
        _ => {}
    }
}

fn build_misc(derived_from: Option<&str>, space_after_no: bool) -> Option<String> {
    let mut parts: Vec<String> = Vec::with_capacity(2);
    if let Some(df) = derived_from
        && !df.is_empty()
    {
        let safe: String = df
            .chars()
            .map(|c| match c {
                '|' | '\t' | '\n' | '\r' => '_',
                _ => c,
            })
            .collect();
        parts.push(format!("DerivedFrom={safe}"));
    }
    if space_after_no {
        parts.push("SpaceAfter=No".to_string());
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("|"))
    }
}

/// Formats a single [`Analysis`] in 4-column CoNLL-U token notation (`LEMMA\tUPOS\tXPOS\tFEATS`),
/// emitting two newline-separated lines when `mode` splits the token as an MWT.
pub(crate) fn write_conllu_analysis(
    analysis: &Analysis,
    surface: &str,
    mode: MwtSplitMode,
    out: &mut dyn fmt::Write,
) -> fmt::Result {
    if let Some(split) = try_split_mwt(surface, analysis, mode) {
        write!(
            out,
            "{}\t{}\t{}\t{}\n{}\t{}\t{}\t{}",
            split.part1.lemma,
            split.part1.upos.as_str(),
            split.part1.xpos,
            split.part1.feats,
            split.part2.lemma,
            split.part2.upos.as_str(),
            split.part2.xpos,
            split.part2.feats,
        )
    } else {
        let igs = split_inflectional_groups(analysis);
        let p = project_analysis_slice(analysis, &igs, igs.len() - 1, None, surface);
        write!(
            out,
            "{}\t{}\t{}\t{}",
            p.lemma,
            p.upos.as_str(),
            p.xpos,
            p.feats
        )
    }
}

impl Analyzer {
    /// Projects analyzed text into structured Universal Dependencies v2 [`ConlluSentence`] records.
    ///
    /// Uses `disambiguate_full` (UD lemma + UPOS models) when compiled with `--features ud`, and
    /// deterministic IG-based projection under `default = []`.
    pub fn to_conllu_sentences(&self, text: &str, mode: MwtSplitMode) -> Vec<ConlluSentence> {
        let mut sentences_out = Vec::new();
        for (sent_idx, (sent_text, spans)) in sentence_spans(text).into_iter().enumerate() {
            if spans.is_empty() {
                continue;
            }
            let surfaces: Vec<&str> = spans.iter().map(|s| s.text).collect();

            #[cfg(feature = "ud")]
            let readings = self.disambiguate_full(&surfaces);
            #[cfg(not(feature = "ud"))]
            let analyses = self.disambiguate(&surfaces);

            let mut tokens = Vec::with_capacity(spans.len() + 2);
            let mut mwt_spans = Vec::new();
            let mut next_id = 1u32;

            for i in 0..spans.len() {
                let span = spans[i];
                let space_after_no = spans.get(i + 1).is_some_and(|next| span.end == next.start);

                #[cfg(feature = "ud")]
                let (best_analysis, ud_lemma, ud_upos) = {
                    let r = &readings[i];
                    (r.analysis.as_ref(), r.lemma.as_ref(), Some(r.upos))
                };
                #[cfg(not(feature = "ud"))]
                let (best_analysis, ud_lemma, ud_upos): (
                    Option<&Analysis>,
                    Option<&Analysis>,
                    Option<UposTag>,
                ) = (analyses[i].as_ref(), None, None);

                let mwt = best_analysis.and_then(|a| try_split_mwt(span.text, a, mode));
                if let Some(split) = mwt {
                    let id1 = next_id;
                    let id2 = next_id + 1;
                    next_id += 2;
                    mwt_spans.push(ConlluMwtSpan {
                        start: id1,
                        end: id2,
                        form: span.text.to_string(),
                        misc: build_misc(split.derived_from.as_deref(), space_after_no),
                    });
                    tokens.push(ConlluToken {
                        id: id1,
                        form: split.form1,
                        lemma: split.part1.lemma,
                        upos: split.part1.upos,
                        xpos: split.part1.xpos.to_string(),
                        feats: split.part1.feats,
                        head: None,
                        deprel: None,
                        deps: None,
                        misc: None,
                    });
                    tokens.push(ConlluToken {
                        id: id2,
                        form: split.form2,
                        lemma: split.part2.lemma,
                        upos: split.part2.upos,
                        xpos: split.part2.xpos.to_string(),
                        feats: split.part2.feats,
                        head: None,
                        deprel: None,
                        deps: None,
                        misc: None,
                    });
                } else {
                    let mut proj = match best_analysis {
                        Some(a) => {
                            let igs = split_inflectional_groups(a);
                            project_analysis_slice(a, &igs, igs.len() - 1, None, span.text)
                        }
                        None => project_unknown(span.text, span.kind),
                    };
                    if let Some(u) = ud_upos {
                        reconcile_ud_upos(&mut proj, u, span.text, best_analysis);
                    }
                    if let Some(l) = ud_lemma
                        && !l.root.is_empty()
                        && proj.upos != UposTag::Punct
                    {
                        proj.lemma = resolve_root_lemma(l, span.text, proj.upos == UposTag::Propn);
                    }
                    let id = next_id;
                    next_id += 1;
                    tokens.push(ConlluToken {
                        id,
                        form: span.text.to_string(),
                        lemma: proj.lemma,
                        upos: proj.upos,
                        xpos: proj.xpos.to_string(),
                        feats: proj.feats,
                        head: None,
                        deprel: None,
                        deps: None,
                        misc: build_misc(proj.derived_from.as_deref(), space_after_no),
                    });
                }
            }

            sentences_out.push(ConlluSentence {
                sent_id: Some((sent_idx + 1).to_string()),
                text: sent_text.trim().to_string(),
                comments: Vec::new(),
                mwt_spans,
                tokens,
                empty_nodes: Vec::new(),
            });
        }
        sentences_out
    }

    /// Formats `text` directly as 10-column Universal Dependencies v2 CoNLL-U text (sentences
    /// separated by blank lines; empty string for empty input).
    pub fn format_conllu(&self, text: &str, mode: MwtSplitMode) -> String {
        let sentences = self.to_conllu_sentences(text, mode);
        if sentences.is_empty() {
            return String::new();
        }
        let mut out = String::with_capacity(sentences.len() * 256);
        for (i, s) in sentences.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let _ = s.write_conllu(&mut out);
        }
        out
    }
}
