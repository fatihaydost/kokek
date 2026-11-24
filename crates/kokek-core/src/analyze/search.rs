//! Unified monomorphized morphological graph search, apostrophe handling, and numeral dispatch
//! over zero-copy [`LexiconView`].

use crate::automaton::{
    Analysis, Durum, Morpheme, MorphemeId, baslangic_ref,
    guards::{GuardId, History, eval_guard},
    table::{PAT_EMPTY, state_active_edges, state_edges, state_meta},
};
use crate::lexicon::{FiilGovde, Kok, KokRef, LexiconView, kisaltma, ozel_isim};
use crate::phonology::{Baglam, harf_arasi_tiresiz, kesme_mi, sayi_okunusu, unlu_mu};
use crate::types::Pos;

use super::policy::MatchPolicy;

/// Çözümlenecek tek kelimenin azami UTF-8 bayt uzunluğu.
pub(crate) const AZAMI_KELIME_BAYT: usize = 256;
/// Bir kelimede kabul edilen azami ek zinciri derinliği.
const AZAMI_EK_DERINLIGI: usize = 32;

/// Önbelleksiz kelime çözümlemesi (sözlük → sayı → harf-arası tireli bileşik).
pub(crate) fn analyze_uncached<P: for<'w> MatchPolicy<'w>>(
    lex: LexiconView<'_>,
    kelime: &str,
) -> Vec<Analysis> {
    let r = analyze_lexicon::<P>(lex, kelime);
    if !r.is_empty() {
        return r;
    }
    if kelime.bytes().any(|b| b.is_ascii_digit()) {
        return analyze_number::<P>(lex, kelime);
    }
    if let Some(tiresiz) = harf_arasi_tiresiz(kelime) {
        return analyze_lexicon::<P>(lex, &tiresiz);
    }
    r
}

/// Rakamla yazılmış sayı (1923'te, 5., 3,5'i): Zemberek `tryNumeral` gibi son okunan sözcük
/// üstünden çözümlenir, kök rakamlı yazımdır.
fn analyze_number<P: for<'w> MatchPolicy<'w>>(lex: LexiconView<'_>, kelime: &str) -> Vec<Analysis> {
    let ham = P::normalize_input(kelime).replace('’', "'");
    let (kok, ek) = match ham.split_once('\'') {
        Some(x) => x,
        None => ham.split_at(
            ham.rfind(|c: char| c.is_ascii_digit() || c == '.')
                .map_or(0, |i| i + 1),
        ),
    };
    // Kesmesiz ek yalnız düz sayıya bitişir (1923te); 10:30da, %50si Zemberek'te çözülmez.
    if !ham.contains('\'') && !ek.is_empty() && !kok.bytes().all(|b| b.is_ascii_digit()) {
        return Vec::new();
    }
    let Some(okunus) = sayi_okunusu(kok) else {
        return Vec::new();
    };
    let unlu_ek = ek.chars().next().is_some_and(unlu_mu);
    let cozulecek = if okunus == "dört" && unlu_ek {
        format!("dörd{ek}")
    } else {
        format!("{okunus}{ek}")
    };
    search_word::<P>(lex, &cozulecek, None)
        .into_iter()
        .filter(|a| a.pos == Pos::Numeral)
        .map(|a| Analysis {
            root: kok.to_string(),
            dictionary_form: kok.to_string(),
            stem_override: None,
            ..a
        })
        .collect()
}

/// Sözlük ve kesmeli özel isim/kısaltma çözümlemesi (`ExactPolicy` ve `AsciiPolicy` için tek yol).
fn analyze_lexicon<P: for<'w> MatchPolicy<'w>>(
    lex: LexiconView<'_>,
    kelime: &str,
) -> Vec<Analysis> {
    let norm = P::normalize_input(kelime);
    let norm_s = norm.as_ref();
    if !norm_s.as_bytes().iter().any(|&b| b == b'\'' || b == 0xE2) {
        return search_word::<P>(lex, norm_s, None);
    }
    let Some((kesme_harf, (kesme_bayt, kesme_c))) = norm_s
        .char_indices()
        .enumerate()
        .find(|(_, (_, c))| kesme_mi(*c))
    else {
        return search_word::<P>(lex, norm_s, None);
    };
    // Zemberek analyzeWordsWithApostrophe: kesmeler silinip çözümlenir; isim olup ya
    // gövdesi kesmeden önceki parça olan ya da 3. tekil iyelik içeren okumalar kalır
    // (Ankara'ya, kitab'a, Bankası'nın, Co.'nun).
    if kesme_harf == 0 || kesme_harf == norm.chars().count() - 1 {
        return Vec::new();
    }
    let on_ham = &norm[..kesme_bayt];
    let noktali_kisaltma = on_ham.contains('.') && on_ham.chars().any(char::is_alphabetic);
    let on: String = if noktali_kisaltma {
        on_ham.chars().filter(|&c| c != '.').collect()
    } else {
        on_ham.to_string()
    };
    let ek_duz: String = norm[kesme_bayt + kesme_c.len_utf8()..]
        .chars()
        .filter(|&c| !kesme_mi(c))
        .collect();
    let duz = format!("{on}{ek_duz}");
    let check = P::prepare_apostrophe_check(&duz, &on);
    let govde_tutar = |a: &Analysis| P::matches_apostrophe(&check, a);

    let sonuc: Vec<Analysis> = search_word::<P>(lex, &duz, None)
        .into_iter()
        .filter(|a| {
            matches!(a.pos, Pos::Noun | Pos::ProperNoun | Pos::Abbreviation)
                && (govde_tutar(a) || a.morphemes.iter().any(|e| e.id == MorphemeId::P3sg))
        })
        .collect();
    if !sonuc.is_empty() {
        return sonuc;
    }

    if noktali_kisaltma {
        let iki_deneme = P::ALWAYS_TRY_INVERSE_HARMONY_ABBR || kelime.starts_with('I');
        for ters_uyum in [false, true] {
            let Some(gecici) = kisaltma(&on, ters_uyum) else {
                break;
            };
            let r: Vec<Analysis> = search_word::<P>(lex, &duz, Some(&gecici))
                .into_iter()
                .filter(|a| a.pos == Pos::Abbreviation && govde_tutar(a))
                .collect();
            if !r.is_empty() || !iki_deneme {
                return r;
            }
        }
        return Vec::new();
    }

    // Zemberek UnidentifiedTokenAnalyzer: sözlükte yoksa kesmeden öncesi geçici özel isim
    // (Mordasov'dakiler → mordasov+da+ki+ler); yalnız bu geçici özel ismin okumaları kalır.
    let Some(gecici) = ozel_isim(&on) else {
        return Vec::new();
    };
    let r: Vec<Analysis> = search_word::<P>(lex, &duz, Some(&gecici))
        .into_iter()
        .filter(|a| a.pos == Pos::ProperNoun && govde_tutar(a))
        .collect();
    if !r.is_empty() || !P::ALLOW_ASCII_OOV_FALLBACK {
        return r;
    }

    // OOV kesmeli özel isimde ASCII ünlü (`i/ı`, `o/ö`, `u/ü`) ve son ünsüz (`c/ç`) belirsizliğini dene.
    let son_unlu_ters = {
        let mut h: Vec<char> = gecici.kok.chars().collect();
        if let Some(pos) = h.iter().rposition(|&c| unlu_mu(c)) {
            let yeni = match h[pos] {
                'i' => Some('ı'),
                'o' => Some('ö'),
                'u' => Some('ü'),
                _ => None,
            };
            yeni.map(|yc| {
                h[pos] = yc;
                h.into_iter().collect::<String>()
            })
        } else {
            None
        }
    };
    for taban in [Some(gecici.kok.clone()), son_unlu_ters]
        .into_iter()
        .flatten()
    {
        for c_sert in [false, taban.ends_with('c')] {
            if taban == gecici.kok && !c_sert {
                continue;
            }
            let ok = if c_sert {
                format!("{}ç", &taban[..taban.len() - 1])
            } else {
                taban.clone()
            };
            let mut alt = gecici.clone();
            alt.okunus = Some(ok);
            let r2: Vec<Analysis> = search_word::<P>(lex, &duz, Some(&alt))
                .into_iter()
                .filter(|a| a.pos == Pos::ProperNoun && govde_tutar(a))
                .collect();
            if !r2.is_empty() {
                return r2;
            }
        }
    }
    Vec::new()
}

/// Kesmesiz kelimeyi `MatchPolicy` altında çözümler; `gecici` sözlüğe eklenmiş sayılan kök.
fn search_word<P: for<'w> MatchPolicy<'w>>(
    lex: LexiconView<'_>,
    girdi: &str,
    gecici: Option<&Kok>,
) -> Vec<Analysis> {
    if girdi.len() > AZAMI_KELIME_BAYT {
        return Vec::new();
    }
    let (kelime_cow, son_sapka) = P::prepare_word(girdi);
    let kelime = kelime_cow.as_ref();
    let custom_lex = lex.overlay.is_some() || lex.base.base_id() != 1;
    let mut sonuc: Vec<Analysis> = Vec::new();
    let mut yol: [(MorphemeId, <P as MatchPolicy<'_>>::Surface); AZAMI_EK_DERINLIGI] =
        [(MorphemeId::Zero, P::EMPTY_SURFACE); AZAMI_EK_DERINLIGI];

    P::for_each_prefix_hit(lex, kelime, son_sapka, gecici, |g, kalan, ham_diff_rid| {
        let kok = g.kok;
        if let Some(ister) = g.unlu_ister {
            let ilk_unlu = kalan.chars().next().map(unlu_mu);
            let uygun = if ister {
                ilk_unlu == Some(true)
            } else {
                ilk_unlu != Some(true)
            };
            if !uygun {
                return;
            }
        }
        // Uyum okunuştan ya da kökün ünlüsünden gelir (ABD → abede-ye, hacim → hacm-i);
        // son harf değişmiş gövdeden (kitab-ı), yoksa okunuştan.
        // Zamirin özel gövdesi kendi ünlüsüyle uyuşur (ban-a).
        use FiilGovde as F;
        let kaynak = if g.degisik_zamir
            || g.bilesik_govde
            || matches!(g.fiil, F::Iyor | F::DeYe | F::DiYi | F::Imek)
                && g.yuzey.chars().any(unlu_mu)
        {
            g.yuzey
        } else {
            kok.okunus.unwrap_or(kok.kok)
        };
        let Some(mut b) = Baglam::kokten(kaynak, kok.oz.ters_uyum) else {
            return;
        };
        if (g.unlu_ister == Some(true) || kok.okunus.is_none())
            && !std::ptr::eq(g.yuzey, kaynak)
            && g.yuzey != kaynak
        {
            b.son = g.yuzey.chars().last().unwrap_or(b.son);
        }
        let d0 = baslangic_ref(kok, g.degisik_zamir, g.bilesik_govde, g.fiil);
        let h = History::for_root(kok, g.bilesik_govde, unlu_mu(b.son));
        let mut resolved_ham: Option<&str> = None;
        dfs::<P, _>(d0, kok, b, h, kalan, &mut yol, 0, &mut |ekler| {
            let ham = *resolved_ham.get_or_insert_with(|| match ham_diff_rid {
                Some(rid) => lex.base.root_ham(rid).unwrap_or(kok.kok),
                None => kok.ham,
            });
            let duplicate = sonuc.iter().any(|existing| {
                existing.pos == kok.tur
                    && existing.root == kok.kok
                    && existing.dictionary_form == ham
                    && existing.morphemes.len() == ekler.len()
                    && existing
                        .morphemes
                        .iter()
                        .zip(ekler)
                        .all(|(m, &(id, yuzey))| {
                            m.id == id && m.surface == P::surface_as_str(&yuzey)
                        })
            });
            if duplicate {
                return;
            }
            let stem_override = if custom_lex && !ekler.is_empty() {
                lex.stem_base_override(kok.kok, kok.tur)
                    .map(|(bk, ug)| Box::new((bk.map(Into::into), ug.map(Into::into))))
            } else {
                None
            };
            sonuc.push(Analysis {
                root: kok.kok.to_string(),
                dictionary_form: ham.to_string(),
                pos: kok.tur,
                morphemes: ekler
                    .iter()
                    .map(|&(id, yuzey)| Morpheme {
                        id,
                        surface: P::materialize(yuzey),
                    })
                    .collect(),
                stem_override,
            });
        });
    });
    sonuc
}

#[allow(clippy::too_many_arguments)]
fn dfs<'w, P, F>(
    d: Durum,
    kok: KokRef<'_>,
    b: Baglam,
    h: History,
    kalan: &'w str,
    yol: &mut [(MorphemeId, P::Surface); AZAMI_EK_DERINLIGI],
    yol_len: usize,
    bulundu: &mut F,
) where
    P: MatchPolicy<'w>,
    F: FnMut(&[(MorphemeId, P::Surface)]),
{
    if kalan.is_empty() && state_meta(d).is_terminal() {
        bulundu(&yol[..yol_len]);
    }
    if yol_len >= AZAMI_EK_DERINLIGI {
        return;
    }
    let eleme = P::prefilter(b, kalan);
    let mut active = state_active_edges(d, eleme.after_vowel_idx, eleme.allowed);
    if active == 0 {
        return;
    }
    let edges = state_edges(d);
    let kalan_len = kalan.len();
    while active != 0 {
        let idx = active.trailing_zeros() as usize;
        active &= active - 1;
        let edge = edges[idx];
        if kalan_len < edge.min_bytes(eleme.after_vowel_idx) {
            continue;
        }
        if edge.guard != GuardId::Always && !eval_guard(edge.guard, kok, h) {
            continue;
        }
        let eslesen = if edge.pattern_id == PAT_EMPTY {
            None
        } else {
            match P::match_pattern(edge.pattern(), b, kalan) {
                Some(x) => Some(x),
                None => continue,
            }
        };
        let is_deriv = edge.is_derivation();
        let next_h = h.step(d, edge.next, edge.morpheme, edge.is_caus_t(), is_deriv);
        match eslesen {
            None | Some((0, _, _)) => {
                dfs::<P, F>(edge.next, kok, b, next_h, kalan, yol, yol_len, bulundu);
            }
            Some((bayt, b2, yuzey)) => {
                yol[yol_len] = (edge.morpheme, yuzey);
                let next_h = next_h.commit_surface(edge.morpheme, is_deriv, unlu_mu(b2.son));
                dfs::<P, F>(
                    edge.next,
                    kok,
                    b2,
                    next_h,
                    &kalan[bayt..],
                    yol,
                    yol_len + 1,
                    bulundu,
                );
            }
        }
    }
}
