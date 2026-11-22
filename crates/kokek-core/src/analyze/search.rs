//! Unified monomorphized morphological graph search, apostrophe handling, and numeral dispatch.

use crate::automaton::{
    Analiz, Durum, Ek, Gecis, Gecmis, I_ADJ, baslangic, bitebilir, gecis_ilerlet, gecisler,
};
use crate::lexicon::{FiilGovde, Kok, Sozluk, Tur, kisaltma, ozel_isim};
use crate::phonology::{Baglam, harf_arasi_tiresiz, kesme_mi, sayi_okunusu, unlu_mu};

use super::policy::MatchPolicy;

/// Çözümlenecek tek kelimenin azami UTF-8 bayt uzunluğu.
pub(crate) const AZAMI_KELIME_BAYT: usize = 256;
/// Bir kelimede kabul edilen azami ek zinciri derinliği.
const AZAMI_EK_DERINLIGI: usize = 32;

/// Önbelleksiz kelime çözümlemesi (sözlük → sayı → harf-arası tireli bileşik).
pub(crate) fn analyze_uncached<P: for<'w> MatchPolicy<'w>>(
    sozluk: &Sozluk,
    kelime: &str,
) -> Vec<Analiz> {
    let r = analyze_lexicon::<P>(sozluk, kelime);
    if !r.is_empty() {
        return r;
    }
    if kelime.bytes().any(|b| b.is_ascii_digit()) {
        return analyze_number::<P>(sozluk, kelime);
    }
    if let Some(tiresiz) = harf_arasi_tiresiz(kelime) {
        return analyze_lexicon::<P>(sozluk, &tiresiz);
    }
    r
}

/// Rakamla yazılmış sayı (1923'te, 5., 3,5'i): Zemberek `tryNumeral` gibi son okunan sözcük
/// üstünden çözümlenir, kök rakamlı yazımdır.
fn analyze_number<P: for<'w> MatchPolicy<'w>>(sozluk: &Sozluk, kelime: &str) -> Vec<Analiz> {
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
    search_word::<P>(sozluk, &cozulecek, None)
        .into_iter()
        .filter(|a| a.tur == Tur::Sayi)
        .map(|a| Analiz {
            kok: kok.to_string(),
            lemma: kok.to_string(),
            ..a
        })
        .collect()
}

/// Sözlük ve kesmeli özel isim/kısaltma çözümlemesi (`ExactPolicy` ve `AsciiPolicy` için tek yol).
fn analyze_lexicon<P: for<'w> MatchPolicy<'w>>(sozluk: &Sozluk, kelime: &str) -> Vec<Analiz> {
    let norm = P::normalize_input(kelime);
    let Some((kesme_harf, (kesme_bayt, kesme_c))) = norm
        .char_indices()
        .enumerate()
        .find(|(_, (_, c))| kesme_mi(*c))
    else {
        return search_word::<P>(sozluk, &norm, None);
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
    let govde_tutar = |a: &Analiz| P::matches_apostrophe(&check, a);

    let sonuc: Vec<Analiz> = search_word::<P>(sozluk, &duz, None)
        .into_iter()
        .filter(|a| {
            matches!(a.tur, Tur::Isim | Tur::OzelIsim | Tur::Kisaltma)
                && (govde_tutar(a) || a.ekler.iter().any(|e| e.kimlik == "P3sg"))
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
            let r: Vec<Analiz> = search_word::<P>(sozluk, &duz, Some(&gecici))
                .into_iter()
                .filter(|a| a.tur == Tur::Kisaltma && govde_tutar(a))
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
    let r: Vec<Analiz> = search_word::<P>(sozluk, &duz, Some(&gecici))
        .into_iter()
        .filter(|a| a.tur == Tur::OzelIsim && govde_tutar(a))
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
            let r2: Vec<Analiz> = search_word::<P>(sozluk, &duz, Some(&alt))
                .into_iter()
                .filter(|a| a.tur == Tur::OzelIsim && govde_tutar(a))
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
    sozluk: &Sozluk,
    girdi: &str,
    gecici: Option<&Kok>,
) -> Vec<Analiz> {
    if girdi.len() > AZAMI_KELIME_BAYT {
        return Vec::new();
    }
    let (kelime_cow, son_sapka) = P::prepare_word(girdi);
    let kelime = kelime_cow.as_ref();
    let mut sonuc: Vec<Analiz> = Vec::new();
    let mut havuz: Vec<Vec<Gecis>> = Vec::new();
    let mut yol: Vec<(&'static str, <P as MatchPolicy<'_>>::Surface)> = Vec::new();

    for (harf_idx, (i, _)) in kelime
        .char_indices()
        .skip(1)
        .chain([(kelime.len(), ' ')])
        .enumerate()
    {
        let harf_sayisi = harf_idx + 1;
        // #111: şapkalı harf ekte olamaz (hâlâ ≠ hal+a); kökte şapka sözlükte olmasa da olur (mahlûk).
        if son_sapka.is_some_and(|p| p >= harf_sayisi) {
            continue;
        }
        let (bas, kalan) = kelime.split_at(i);
        P::for_each_stem(sozluk, bas, gecici, |g| {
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
                kok.okunus.as_deref().unwrap_or(&kok.kok)
            };
            let Some(mut b) = Baglam::kokten(kaynak, kok.oz.ters_uyum) else {
                return;
            };
            if g.unlu_ister == Some(true) || kok.okunus.is_none() {
                b.son = g.yuzey.chars().last().unwrap_or(b.son);
            }
            yol.clear();
            let d0 = baslangic(kok, g.degisik_zamir, g.bilesik_govde, g.fiil);
            let h = Gecmis {
                bos: true,
                grup_bos: true,
                sifatli: kok.tur == Tur::Sifat,
                icerir: if kok.tur == Tur::Sifat { I_ADJ } else { 0 },
                bilesik_govde: g.bilesik_govde,
                ..Gecmis::default()
            };
            dfs::<P, _>(d0, kok, b, h, kalan, &mut yol, &mut havuz, &mut |ekler| {
                let a = Analiz {
                    kok: kok.kok.clone(),
                    lemma: kok.ham.clone(),
                    tur: kok.tur,
                    ekler: ekler
                        .iter()
                        .map(|&(kimlik, yuzey)| Ek {
                            kimlik,
                            yuzey: P::materialize(yuzey),
                        })
                        .collect(),
                };
                if !sonuc.contains(&a) {
                    sonuc.push(a);
                }
            });
        });
    }
    sonuc
}

#[allow(clippy::too_many_arguments)]
fn dfs<'w, P, F>(
    d: Durum,
    kok: &Kok,
    b: Baglam,
    h: Gecmis,
    kalan: &'w str,
    yol: &mut Vec<(&'static str, P::Surface)>,
    havuz: &mut Vec<Vec<Gecis>>,
    bulundu: &mut F,
) where
    P: MatchPolicy<'w>,
    F: FnMut(&[(&'static str, P::Surface)]),
{
    if kalan.is_empty() && bitebilir(d) {
        bulundu(yol);
    }
    if yol.len() >= AZAMI_EK_DERINLIGI {
        return;
    }
    let son_ek = yol.last().map_or("", |e| e.0);
    let fiil = if h.fiilde {
        &yol[h.fiil_bas..]
    } else {
        &[][..]
    };
    let h_simdi = Gecmis {
        son_rel: son_ek == "Rel",
        son_unlu: unlu_mu(b.son),
        son_ek,
        kuyruk: !kalan.is_empty(),
        kopula_yasak: fiil.iter().any(|e| matches!(e.0, "Past" | "Cond" | "Cop")),
        rivayet: fiil
            .iter()
            .rev()
            .find(|e| matches!(e.0, "Past" | "Narr" | "Cond"))
            .is_some_and(|e| e.0 == "Narr"),
        ..h
    };
    let mut gs = havuz.pop().unwrap_or_default();
    gecisler(d, kok, h_simdi, &mut gs);
    let eleme = P::prefilter(b, kalan);
    for &(kimlik, kalip, sonraki) in &gs {
        // Önce yüzey: geçişlerin çoğu ilk harfte düşer, geçmişi boşuna kurmayalım.
        let eslesen = if kalip.is_empty() {
            None
        } else if !P::prefilter_allows(eleme, kalip) {
            continue;
        } else {
            match P::match_pattern(kalip, b, kalan) {
                Some(x) => Some(x),
                None => continue,
            }
        };
        let (sonraki_h, turetme) = gecis_ilerlet(d, sonraki, kimlik, kalip, h, son_ek, yol.len());
        match eslesen {
            None | Some((0, _, _)) => {
                dfs::<P, F>(sonraki, kok, b, sonraki_h, kalan, yol, havuz, bulundu);
            }
            Some((bayt, b2, yuzey)) => {
                yol.push((kimlik, yuzey));
                let sonraki_h = Gecmis {
                    bos: false,
                    grup_bos: turetme,
                    ..sonraki_h
                };
                dfs::<P, F>(
                    sonraki,
                    kok,
                    b2,
                    sonraki_h,
                    &kalan[bayt..],
                    yol,
                    havuz,
                    bulundu,
                );
                yol.pop();
            }
        }
    }
    havuz.push(gs);
}
