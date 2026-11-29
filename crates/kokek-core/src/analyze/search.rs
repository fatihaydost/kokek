//! Unified monomorphized morphological graph search, apostrophe handling, and numeral dispatch
//! over zero-copy [`LexiconView`].

use crate::automaton::{
    Analysis, Durum, Morpheme, MorphemeId, baslangic_ref,
    guards::{GuardId, History, eval_guard},
    table::{PAT_EMPTY, state_active_edges, state_edges, state_meta},
};
use crate::lexicon::{
    ExtRootFlags, FiilGovde, Kok, KokRef, LexiconView, Oznitelik, kisaltma, ozel_isim,
};
use crate::phonology::{
    Baglam, harf_arasi_tiresiz, kesme_mi, kisaltma_okunusu, sapkali_mi, sayi_okunusu, unlu_mu,
};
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
    let r = analyze_lexicon::<P>(lex, kelime, false);
    if !r.is_empty() {
        return r;
    }
    if kelime.bytes().any(|b| b.is_ascii_digit()) {
        return analyze_number::<P>(lex, kelime);
    }
    if let Some(tiresiz) = harf_arasi_tiresiz(kelime) {
        return analyze_lexicon::<P>(lex, &tiresiz, true);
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
    search_word::<P>(lex, &cozulecek, None, false)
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

/// Asimetrik şapka doğrulaması (Zemberek 0.20.1 `RuleBasedAnalyzer.matchesCircumflex`):
/// Girdideki her `â`/`î`/`û` harfi, kökün `ham` (sözlük) biçiminde aynı konumda aynı şapkalı
/// harfle örtüşmelidir. Şapkasız girdide çağrılmaz (sıfır maliyet).
#[inline]
fn circumflex_matches(raw_input: &str, ham: &str) -> bool {
    for (i, c) in raw_input.chars().enumerate() {
        if sapkali_mi(c) && ham.chars().nth(i) != Some(c) {
            return false;
        }
    }
    true
}

/// Zemberek 0.20.1 sözlüğünde yalnızca tireli bulunan 21 birleşik kök (`e-posta`, `stand-by` vb.):
/// `ExactPolicy` altında tiresiz yazımla (`eposta`) doğrudan eşleşmez; `harf_arasi_tiresiz`
/// üstünden tireli girdiden (`e-postalarımızdan`) gelen aramalarda kabul edilir.
#[inline]
fn is_hyphen_only_stem(kok: &str) -> bool {
    matches!(
        kok,
        "bağfiil"
            | "bosnahersek"
            | "dhkpc"
            | "eposta"
            | "finugor"
            | "fueloil"
            | "görselişitsel"
            | "güntün"
            | "halftime"
            | "hintavrupa"
            | "parttime"
            | "pipeline"
            | "postscriptum"
            | "saintgermain"
            | "selfdeterminasyon"
            | "selfservis"
            | "snackbar"
            | "standby"
            | "sıfatfiil"
            | "uralaltay"
            | "zarffiil"
    )
}

#[inline]
fn is_known_tld(tld: &str) -> bool {
    matches!(
        tld,
        "com"
            | "org"
            | "net"
            | "edu"
            | "gov"
            | "tr"
            | "io"
            | "ai"
            | "co"
            | "dev"
            | "app"
            | "me"
            | "tv"
            | "uk"
            | "de"
            | "fr"
            | "ru"
            | "eu"
            | "us"
            | "ca"
            | "jp"
            | "cn"
            | "nl"
            | "it"
            | "es"
            | "ch"
            | "se"
            | "no"
            | "info"
            | "biz"
            | "xyz"
            | "gg"
            | "mil"
            | "int"
            | "ly"
            | "be"
            | "to"
            | "sh"
            | "so"
            | "fm"
    )
}

#[inline]
fn foreign_letter_fallback(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            'x' => out.push_str("ks"),
            'q' => out.push('k'),
            'w' => out.push('v'),
            _ => out.push(c),
        }
    }
    out
}

/// Çalışma zamanı alan adı gövdesi (`meb.gov.tr'den`, `google.com'da`, `t.co'dan`):
/// mevcut `Pos::ProperNoun` türüne eşlenir; şema/yol içeren URL'ler reddedilir.
fn domain_stem(on_ham: &str) -> Option<Kok> {
    if !on_ham.contains('.')
        || on_ham.starts_with('.')
        || on_ham.ends_with('.')
        || on_ham.bytes().any(|b| {
            matches!(b, b':' | b'/' | b'@' | b'?' | b'#' | b'\\' | b'\'') || b.is_ascii_whitespace()
        })
    {
        return None;
    }
    let mut count = 0usize;
    let mut last_label = "";
    for label in on_ham.split('.') {
        if label.is_empty()
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return None;
        }
        count += 1;
        last_label = label;
    }
    if count < 2
        || last_label.len() < 2
        || !last_label.bytes().all(|b| b.is_ascii_lowercase())
        || (count == 2 && !is_known_tld(last_label))
    {
        return None;
    }
    let pron = if last_label.chars().any(unlu_mu) {
        foreign_letter_fallback(last_label)
    } else {
        kisaltma_okunusu(last_label)
    };
    Some(Kok {
        kok: on_ham.to_string(),
        ham: on_ham.to_string(),
        okunus: Some(pron),
        alt_okunuslar: Vec::new(),
        tur: Pos::ProperNoun,
        oz: Oznitelik::default(),
        ext_flags: ExtRootFlags::EMPTY,
        zaman: false,
        bilesik_kok: None,
    })
}

/// Çalışma zamanı alfasayısal gövde (`3G'ye`, `4.5G'ye`, `F-16'lar`, `COVID-19'a`, `B2B'ye`):
/// mevcut `Pos::ProperNoun` türüne eşlenir; ardışık rakam ve harf öbeklerinden okunuş türetilir.
fn alnum_stem(on_ham: &str) -> Option<Kok> {
    if on_ham.is_empty() || on_ham.starts_with(['-', '.']) || on_ham.ends_with(['-', '.']) {
        return None;
    }
    let mut has_digit = false;
    let mut has_letter = false;
    for c in on_ham.chars() {
        if c.is_ascii_digit() {
            has_digit = true;
        } else if c.is_ascii_lowercase() || "çğıöşüâîû".contains(c) {
            has_letter = true;
        } else if c == '-' || c == '.' {
            continue;
        } else {
            return None;
        }
    }
    if !(has_digit && has_letter) {
        return None;
    }
    let mut pron = String::new();
    let mut bytes_start = 0usize;
    let mut kind = 0u8; // 0 = sep, 1 = digit, 2 = letter
    let flush = |pron: &mut String, seg: &str, seg_kind: u8| {
        if seg.is_empty() {
            return;
        }
        if seg_kind == 1 {
            if let Some(ok) = sayi_okunusu(seg) {
                pron.push_str(&ok);
            } else {
                for b in seg.bytes() {
                    if let Some(d) = sayi_okunusu(std::str::from_utf8(&[b]).unwrap_or("")) {
                        pron.push_str(&d);
                    }
                }
            }
        } else if seg_kind == 2 {
            if !seg.chars().any(unlu_mu) || seg.chars().count() <= 2 {
                pron.push_str(&kisaltma_okunusu(seg));
            } else {
                pron.push_str(&foreign_letter_fallback(seg));
            }
        }
    };
    for (idx, c) in on_ham.char_indices() {
        let cur = if c.is_ascii_digit() {
            1
        } else if c == '-' || c == '.' {
            0
        } else {
            2
        };
        if cur != kind {
            if kind != 0 {
                flush(&mut pron, &on_ham[bytes_start..idx], kind);
            }
            bytes_start = idx;
            kind = cur;
        }
    }
    if kind != 0 {
        flush(&mut pron, &on_ham[bytes_start..], kind);
    }
    if pron.is_empty() {
        return None;
    }
    Some(Kok {
        kok: on_ham.to_string(),
        ham: on_ham.to_string(),
        okunus: Some(pron),
        alt_okunuslar: Vec::new(),
        tur: Pos::ProperNoun,
        oz: Oznitelik::default(),
        ext_flags: ExtRootFlags::EMPTY,
        zaman: false,
        bilesik_kok: None,
    })
}

/// Sözlük ve kesmeli özel isim/kısaltma çözümlemesi (`ExactPolicy` ve `AsciiPolicy` için tek yol).
fn analyze_lexicon<P: for<'w> MatchPolicy<'w>>(
    lex: LexiconView<'_>,
    kelime: &str,
    from_hyphenated: bool,
) -> Vec<Analysis> {
    let norm = P::normalize_input(kelime);
    let norm_s = norm.as_ref();
    if !norm_s.as_bytes().iter().any(|&b| b == b'\'' || b == 0xE2) {
        return search_word::<P>(lex, norm_s, None, from_hyphenated);
    }
    let Some((kesme_bayt, kesme_c)) = norm_s.char_indices().rfind(|(_, c)| kesme_mi(*c)) else {
        return search_word::<P>(lex, norm_s, None, from_hyphenated);
    };
    // Zemberek analyzeWordsWithApostrophe: son kesmeden bölünür, ön parçadaki kesmeler silinir
    // (`Kur'an'da` → `kuran+da`, `Ankara'ya`, `kitab'a`, `Bankası'nın`, `Co.'nun`).
    if kesme_bayt == 0 || kesme_bayt + kesme_c.len_utf8() == norm_s.len() {
        return Vec::new();
    }
    let on_ham = &norm[..kesme_bayt];
    let on_no_apo: String = on_ham.chars().filter(|&c| !kesme_mi(c)).collect();
    if on_no_apo.is_empty() {
        return Vec::new();
    }
    let noktali_kisaltma = on_no_apo.contains('.') && on_no_apo.chars().any(char::is_alphabetic);
    let on: String = if noktali_kisaltma {
        on_no_apo.chars().filter(|&c| c != '.').collect()
    } else {
        on_no_apo.clone()
    };
    let ek_duz: String = norm[kesme_bayt + kesme_c.len_utf8()..]
        .chars()
        .filter(|&c| !kesme_mi(c))
        .collect();
    let duz = format!("{on}{ek_duz}");
    let check = P::prepare_apostrophe_check(&duz, &on);
    let govde_tutar = |a: &Analysis| P::matches_apostrophe(&check, a);

    let sonuc: Vec<Analysis> = search_word::<P>(lex, &duz, None, from_hyphenated)
        .into_iter()
        .filter(|a| {
            matches!(a.pos, Pos::Noun | Pos::ProperNoun | Pos::Abbreviation)
                && (govde_tutar(a) || a.morphemes.iter().any(|e| e.id == MorphemeId::P3sg))
        })
        .collect();
    if !sonuc.is_empty() {
        return sonuc;
    }

    // Çalışma zamanı alan adı (`meb.gov.tr'den`, `google.com'da`, `t.co'dan`) ve alfasayısal
    // gövdeler (`3G'ye`, `4.5G'ye`, `F-16'lar`, `COVID-19'a`) → `Pos::ProperNoun`.
    if let Some(gecici) = domain_stem(on_ham).or_else(|| alnum_stem(on_ham)) {
        let duz_raw = format!("{on_ham}{ek_duz}");
        let check_raw = P::prepare_apostrophe_check(&duz_raw, on_ham);
        let r: Vec<Analysis> = search_word::<P>(lex, &duz_raw, Some(&gecici), false)
            .into_iter()
            .filter(|a| a.pos == Pos::ProperNoun && P::matches_apostrophe(&check_raw, a))
            .collect();
        if !r.is_empty() {
            return r;
        }
    }

    if noktali_kisaltma {
        let iki_deneme = P::ALWAYS_TRY_INVERSE_HARMONY_ABBR || kelime.starts_with('I');
        for ters_uyum in [false, true] {
            let Some(gecici) = kisaltma(&on, ters_uyum) else {
                break;
            };
            let r: Vec<Analysis> = search_word::<P>(lex, &duz, Some(&gecici), false)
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
    let r: Vec<Analysis> = search_word::<P>(lex, &duz, Some(&gecici), false)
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
            let r2: Vec<Analysis> = search_word::<P>(lex, &duz, Some(&alt), false)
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
    from_hyphenated: bool,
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
        if P::STRICT_CIRCUMFLEX && !from_hyphenated && is_hyphen_only_stem(kok.kok) {
            return;
        }
        if kok.tur == Pos::Abbreviation {
            // Zemberek 0.20.1 kısaltmalarda yumuşamış gövde üretmez (`Ank` ≠ `angın`).
            if g.unlu_ister == Some(true) {
                return;
            }
        } else if kok.ext_flags.contains(ExtRootFlags::OPT_LAST_VOWEL_DROP) {
            // Zemberek `StemTransitionsBase.isNonDroppedLastVowelDropVariant`:
            // düşmesiz varyant yalnızca ünlüyle başlayan ek alır (`atıfı`, `avucu`, `mühürü`).
            if kok.oz.yumusama {
                if g.unlu_ister == Some(false) {
                    return;
                }
            } else if kalan.chars().next().map(unlu_mu) != Some(true) {
                return;
            }
        } else if let Some(ister) = g.unlu_ister {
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

        let mut resolved_ham: Option<&str> = None;
        if P::STRICT_CIRCUMFLEX && son_sapka.is_some() {
            let ham = *resolved_ham.get_or_insert_with(|| match ham_diff_rid {
                Some(rid) => lex.base.root_ham(rid).unwrap_or(kok.kok),
                None => kok.ham,
            });
            if !circumflex_matches(girdi, ham) {
                return;
            }
        }

        let d0 = baslangic_ref(kok, g.degisik_zamir, g.bilesik_govde, g.fiil);
        let mut run_branch = |kaynak: &str, use_foreign_son: bool| {
            let Some(mut b) = Baglam::kokten(kaynak, kok.oz.ters_uyum) else {
                return;
            };
            if (g.unlu_ister == Some(true) || kok.okunus.is_none())
                && !std::ptr::eq(g.yuzey, kaynak)
                && g.yuzey != kaynak
            {
                b.son = g.yuzey.chars().last().unwrap_or(b.son);
            }
            if use_foreign_son {
                b.son = match b.son {
                    'x' => 's',
                    'q' => 'k',
                    'w' => 'v',
                    c => c,
                };
            }
            let h = History::for_root(kok, g.bilesik_govde, unlu_mu(b.son));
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
        };

        // Uyum okunuştan ya da kökün ünlüsünden gelir (ABD → abede-ye, hacim → hacm-i);
        // çoklu telaffuzlu köklerde `lex.root_pronunciations(rid)` ile sıfır-heap dallanılır.
        use FiilGovde as F;
        let use_surface_harmony = g.degisik_zamir
            || g.bilesik_govde
            || (matches!(g.fiil, F::Iyor | F::DeYe | F::DiYi | F::Imek)
                && g.yuzey.chars().any(unlu_mu));
        if use_surface_harmony {
            run_branch(g.yuzey, false);
        } else if kok.okunus.is_some() {
            if let Some(rid) = kok.root_id {
                let mut any = false;
                for (pron_idx, pron) in lex.root_pronunciations(rid).enumerate() {
                    any = true;
                    if pron_idx > 0 && kalan.is_empty() {
                        continue;
                    }
                    run_branch(pron, false);
                }
                if !any && let Some(ok) = kok.okunus {
                    run_branch(ok, false);
                }
            } else if let Some(ok) = kok.okunus {
                run_branch(ok, false);
            }
        } else {
            run_branch(kok.kok, true);
        }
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
