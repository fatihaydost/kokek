//! Feature-gated (`ud`) Universal Dependencies zero-copy UPOS model (`data/upos.kkm1`,
//! CC BY-SA 4.0) and full sentence reading ([`Reading`]).

use std::sync::OnceLock;

use crate::automaton::Analysis;
use crate::disambig::kkm1::KKM1_HEADER_SIZE;
use crate::disambig::{Cumle, ModelKind, QuantizedModel, QuantizedUposModel, UPOS_SCHEMA_HASH};
use crate::error::{KokekError, Result};
use crate::lexicon::LexiconView;
use crate::lexicon::binutil::AlignedBytes;
use crate::types::UposTag;

pub use crate::disambig::{
    UPOS, UPOS_VITERBI_BEAM, UposCumleOzeti, UposModel, compact_ud_feats, ozellikler_lemma,
    upos_anahtar, upos_ozellikleri, upos_ozellikleri_emisyon, upos_ozellikleri_emisyon_v2,
    upos_ozellikleri_gecis1, upos_ozellikleri_gecis1_v2, upos_ozellikleri_gecis2,
    upos_ozellikleri_gecis2_v2, upos_ozellikleri_v2,
};

use super::{lemma_adaylari_pos_koru, pos_compatible, upos_uyumlu_sec};

/// Static 8-byte aligned embedded `data/upos.kkm1` image (CC BY-SA 4.0, zero heap allocs).
static EMBEDDED_UPOS_BYTES: AlignedBytes<{ include_bytes!("../../../../data/upos.kkm1").len() }> =
    AlignedBytes(*include_bytes!("../../../../data/upos.kkm1"));

// Compile-time structural guard on the embedded binary image.
const _: () = {
    let b = EMBEDDED_UPOS_BYTES.as_bytes();
    assert!(b.len() >= KKM1_HEADER_SIZE);
    assert!(b[0] == b'K' && b[1] == b'K' && b[2] == b'M' && b[3] == b'1');
    assert!(b[4] == 1 && b[5] == 0);
    assert!(b[6] == ModelKind::Upos as u8);
};

/// Full sentence reading returned by [`crate::Analyzer::disambiguate_full`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Reading {
    /// UPOS-aligned morphological analysis (deepest dictionary root); `None` when unanalyzable.
    pub analysis: Option<Analysis>,
    /// UD-style lexicalized lemma candidate (`root` holds the UD lemma).
    pub lemma: Option<Analysis>,
    /// Universal Dependencies v2 part-of-speech tag.
    pub upos: UposTag,
}

/// Backward-compatible Turkish type alias for [`Reading`].
pub type Okuma = Reading;

/// Fallible zero-copy accessor for the embedded `data/upos.kkm1` model.
pub(crate) fn try_embedded_upos() -> Result<&'static QuantizedUposModel> {
    static EMBEDDED: OnceLock<Result<QuantizedUposModel>> = OnceLock::new();
    let res = EMBEDDED.get_or_init(|| {
        QuantizedUposModel::from_static_verified(EMBEDDED_UPOS_BYTES.as_bytes(), UPOS_SCHEMA_HASH)
    });
    match res {
        Ok(model) => Ok(model),
        Err(_) => match QuantizedUposModel::from_static_verified(
            EMBEDDED_UPOS_BYTES.as_bytes(),
            UPOS_SCHEMA_HASH,
        ) {
            Err(err) => Err(err),
            Ok(_) => Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "embedded UPOS model initialization failed",
            }),
        },
    }
}

/// Gömülü sıfır kopyalı UPOS modeli (`data/upos.kkm1`, CC BY-SA 4.0).
#[inline]
pub(crate) fn upos_modeli() -> &'static QuantizedUposModel {
    static EMPTY: OnceLock<QuantizedUposModel> = OnceLock::new();
    match try_embedded_upos() {
        Ok(model) => model,
        Err(_) => EMPTY.get_or_init(QuantizedUposModel::empty),
    }
}

/// Ortak Havuz-3 bağlamı (`c_shared`) üzerinden `secim → lemma → upos` kaskadıyla normal
/// (`Strict`) tam cümle okuması; tek `Cumle` + tek `lemma_adaylari_pos_koru` kurar,
/// `Reading.lemma` alanını UPOS hizalamasıyla değiştirmez.
pub(crate) fn cumle_tam_sec_pos_koru(
    kelimeler: &[&str],
    adaylar: Vec<Vec<Analysis>>,
    lex: LexiconView<'_>,
    analysis_model: &QuantizedModel,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
) -> Vec<Reading> {
    if kelimeler.is_empty() {
        return Vec::new();
    }
    let lemma_pos: Vec<Vec<Analysis>> = kelimeler
        .iter()
        .zip(&adaylar)
        .map(|(w, a)| lemma_adaylari_pos_koru(w, a))
        .collect();
    let mut c_shared = Cumle::new(kelimeler);
    c_shared.turleri_kur_sozluk(&lemma_pos, lex);

    let ks = analysis_model.sec(&c_shared, &adaylar);
    let ls = lemma_model.sec_lemma_fast(&c_shared, &lemma_pos);
    let up = upos_model.sec_with_lemma_indexed(&c_shared, &adaylar, &ks, &lemma_pos, &ls);

    adaylar
        .into_iter()
        .zip(ks)
        .zip(lemma_pos.into_iter().zip(ls))
        .zip(up)
        .map(|(((mut ad, k_idx), (mut l, l_idx)), y)| {
            let upos = UposTag::from_index(y).unwrap_or(UposTag::X);
            let analysis = k_idx.and_then(|k| {
                if k >= ad.len() {
                    return None;
                }
                if pos_compatible(ad[k].derived_pos(), upos) {
                    Some(ad.swap_remove(k))
                } else {
                    let chosen = ad.remove(k);
                    Some(upos_uyumlu_sec(chosen, ad, upos))
                }
            });
            Reading {
                analysis,
                lemma: l_idx.and_then(|s| (s < l.len()).then(|| l.swap_remove(s))),
                upos,
            }
        })
        .collect()
}

/// Ortak Havuz-3 bağlamı (`c_shared`) üzerinden esnek tam cümle okuması (`secim → lemma → upos`).
pub(crate) fn cumle_tam_esnek_sec_pos_koru(
    dilimler: &[&str],
    adaylar: &[Vec<Analysis>],
    ks: &[Option<usize>],
    uyumlu_adaylar: Vec<Vec<Analysis>>,
    lex: LexiconView<'_>,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
) -> Vec<Reading> {
    if dilimler.is_empty() {
        return Vec::new();
    }
    let lemma_pos: Vec<Vec<Analysis>> = dilimler
        .iter()
        .zip(&uyumlu_adaylar)
        .map(|(w, a)| lemma_adaylari_pos_koru(w, a))
        .collect();
    let mut c_shared = Cumle::new(dilimler);
    c_shared.turleri_kur_sozluk(&lemma_pos, lex);

    let ls = lemma_model.sec_lemma_fast(&c_shared, &lemma_pos);
    let up = upos_model.sec_with_lemma_indexed(&c_shared, adaylar, ks, &lemma_pos, &ls);

    adaylar
        .iter()
        .zip(ks)
        .zip(uyumlu_adaylar)
        .zip(lemma_pos.into_iter().zip(ls))
        .zip(up)
        .map(|((((a, &k_idx), ad), (mut l, l_idx)), y)| {
            let upos = UposTag::from_index(y).unwrap_or(UposTag::X);
            let analysis = k_idx.and_then(|k| a.get(k)).map(|chosen| {
                if pos_compatible(chosen.derived_pos(), upos) {
                    chosen.clone()
                } else {
                    upos_uyumlu_sec(chosen.clone(), ad, upos)
                }
            });
            Reading {
                analysis,
                lemma: l_idx.and_then(|s| (s < l.len()).then(|| l.swap_remove(s))),
                upos,
            }
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::borrow::Cow;

    use super::*;
    use crate::disambig::kkm1::{KKM1_UPOS_ENTRIES_OFF, UPOS_SCHEMA_HASH_V1};
    use crate::lexicon::binutil::crc32_update;
    use crate::{AnalysisMode, Analyzer, tokenize};

    #[test]
    fn disambiguate_full_degenerate_sentences_zero_panic() {
        let strict = Analyzer::new();
        let flex = strict.with_mode(AnalysisMode::Flexible);

        // Direct empty and edge token slices through disambiguate_full.
        assert!(strict.disambiguate_full(&[]).is_empty());
        assert!(flex.disambiguate_full(&[]).is_empty());

        for tokens in [
            &[""][..],
            &["..."][..],
            &["Gel", "."][..],
            &["https://a.tr", "🚀"][..],
        ] {
            let r_s = strict.disambiguate_full(tokens);
            assert_eq!(r_s.len(), tokens.len(), "strict len mismatch: {tokens:?}");
            let r_f = flex.disambiguate_full(tokens);
            assert_eq!(r_f.len(), tokens.len(), "flex len mismatch: {tokens:?}");
        }

        // Full text tokenization + disambiguate_full pipeline on degenerate strings.
        for text in ["", "...", "Gel.", "https://a.tr 🚀"] {
            let spans = tokenize(text);
            let sents = strict.analyze_text(text);
            let total_tokens: usize = sents.iter().map(Vec::len).sum();
            assert_eq!(
                total_tokens,
                spans.len(),
                "analyze_text token count mismatch for {text:?}"
            );
            let sents_flex = flex.analyze_text(text);
            let total_flex: usize = sents_flex.iter().map(Vec::len).sum();
            assert_eq!(
                total_flex,
                spans.len(),
                "flexible analyze_text token count mismatch for {text:?}"
            );
        }
    }

    #[test]
    fn upos_v2_schema_hash_rejects_v1_weights() {
        assert_ne!(
            UPOS_SCHEMA_HASH, UPOS_SCHEMA_HASH_V1,
            "UPOS_SCHEMA_HASH must be bumped to v2"
        );
        // Take the embedded v2 KKM1 image, stamp v1 schema hash with a valid CRC-32,
        // and confirm QuantizedUposModel::from_cow rejects it with SchemaMismatch.
        let mut v1_bytes = EMBEDDED_UPOS_BYTES.as_bytes().to_vec();
        assert!(v1_bytes.len() >= KKM1_UPOS_ENTRIES_OFF);
        v1_bytes[8..16].copy_from_slice(&UPOS_SCHEMA_HASH_V1.to_le_bytes());
        let crc = crc32_update(crc32_update(0, &v1_bytes[0..28]), &v1_bytes[32..]);
        v1_bytes[28..32].copy_from_slice(&crc.to_le_bytes());

        let err = QuantizedUposModel::from_cow(Cow::Owned(v1_bytes), UPOS_SCHEMA_HASH)
            .err()
            .expect("v1 schema hash must be rejected");
        assert!(
            matches!(
                err,
                KokekError::SchemaMismatch {
                    model: "upos",
                    expected,
                    found,
                } if expected == UPOS_SCHEMA_HASH && found == UPOS_SCHEMA_HASH_V1
            ),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn reading_lemma_preserved_under_upos_projection() {
        let c = Analyzer::new();
        let sentences: &[&[&str]] = &[
            &["Yardım", "etti", "."],
            &["Hazır", "oldu", "."],
            &["Eskimiş", "ayakkabıyı", "attı", "."],
            &["Yapılan", "açıklama", "önemli", "oldu", "."],
            &["Bu", "ev", "güzel", "değil", "."],
        ];
        for words in sentences {
            let full = c.disambiguate_full(words);
            let lemmas = c.disambiguate_lemma(words);
            assert_eq!(full.len(), lemmas.len());
            for (i, (r, l)) in full.iter().zip(&lemmas).enumerate() {
                assert_eq!(
                    r.lemma, *l,
                    "Reading.lemma must not be overwritten by UPOS ({:?}) at {words:?}[{i}]",
                    r.upos
                );
            }
        }
    }
}
