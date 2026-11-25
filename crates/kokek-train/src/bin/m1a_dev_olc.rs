//! M1a UD dev ölçüm aracı: verilen `lemma.kkm1` modelini Strict veya `+Flex` kipinde,
//! açgözlü veya Viterbi çözmeyle sekme-ayrımlı cümle satırları üzerinde koşturur.
//!
//! Kullanım:
//!   m1a_dev_olc <model.kkm1> <greedy|viterbi> <strict|flex> <girdi.tsv> <cikti.tsv>
//!
//! `+Flex` yolu `makale/deneyler/ascii_ayni_kosul.py` `zs_esnek(lemma_kipi=true)` tanımıyla
//! birebir uyumludur; ancak 2. aşama UD lemma seçimi gömülü `data/lemma.kkm1` yerine verilen
//! aday `<model.kkm1>` ve seçilen çözücü (`greedy|viterbi`) ile yapılır.

use std::io::{BufWriter, Write};

use kokek_core::FlexiblePolicy;
use kokek_core::disambig::{Cumle, LEMMA_SCHEMA_HASH, ModelKind, QuantizedModel, ozellikler_lemma};
use kokek_core::lexicon::{CompiledLexicon, LexiconView};
use kokek_core::phonology as ses;
use kokek_core::tr::{Analiz, Cozumleyici, CozumleyiciTrExt};

const DELTA_ASCII: f32 = FlexiblePolicy::DEFAULT.delta;

fn turkce_harf_mi(c: char) -> bool {
    matches!(
        c,
        'ç' | 'Ç'
            | 'ğ'
            | 'Ğ'
            | 'ı'
            | 'İ'
            | 'ö'
            | 'Ö'
            | 'ş'
            | 'Ş'
            | 'ü'
            | 'Ü'
            | 'â'
            | 'Â'
            | 'î'
            | 'Î'
            | 'û'
            | 'Û'
    )
}

fn ascii_katlanabilir_mi(k: &str) -> bool {
    k.bytes().any(|b| {
        matches!(
            b.to_ascii_lowercase(),
            b'c' | b'g' | b'i' | b'o' | b's' | b'u'
        )
    })
}

fn kesme_mi(c: char) -> bool {
    matches!(c, '\'' | '’')
}

fn turkce_buyut_harf(c: char) -> char {
    match c {
        'i' => 'İ',
        'ı' => 'I',
        'ç' => 'Ç',
        'ğ' => 'Ğ',
        'ö' => 'Ö',
        'ş' => 'Ş',
        'ü' => 'Ü',
        other => other.to_ascii_uppercase(),
    }
}

/// `kokek_core::normalize::analiz_yuzeyi` ile birebir aynı yüzey onarımı.
fn analiz_yuzeyi(lex: LexiconView<'_>, kelime: &str, a: &Analiz) -> String {
    let harfler: Vec<char> = kelime.chars().collect();
    let kesme_konumu = harfler.iter().position(|&c| kesme_mi(c));
    let noktali_kisaltma = kesme_konumu.is_some_and(|k| {
        harfler[..k].contains(&'.') && harfler[..k].iter().any(|c| c.is_alphabetic())
    });
    let atla = |i: usize, c: char| -> bool {
        if kesme_mi(c) {
            return true;
        }
        if noktali_kisaltma && kesme_konumu.is_some_and(|k| i < k) && c == '.' {
            return true;
        }
        c == '-'
            && i > 0
            && harfler[i - 1].is_alphabetic()
            && harfler.get(i + 1).copied().is_some_and(char::is_alphabetic)
    };
    let mut duz_esnek = String::with_capacity(kelime.len());
    for (i, &c) in harfler.iter().enumerate() {
        if !atla(i, c) {
            let k = match c {
                'I' | 'İ' => 'i',
                _ => ses::sapkasiz_harf(c.to_lowercase().next().unwrap_or(c)),
            };
            duz_esnek.push(k);
        }
    }
    let ek_harf: usize = a.morphemes.iter().map(|e| e.surface.chars().count()).sum();
    let duz_harf = duz_esnek.chars().count();
    let Some(govde_harf) = duz_harf.checked_sub(ek_harf) else {
        return kelime.to_string();
    };
    let govde_bayt = duz_esnek
        .char_indices()
        .nth(govde_harf)
        .map_or(duz_esnek.len(), |(b, _)| b);
    let bas = &duz_esnek[..govde_bayt];
    let ilk_unlu = a
        .morphemes
        .iter()
        .flat_map(|e| e.surface.chars())
        .next()
        .map(ses::unlu_mu);
    let bas_ascii = ses::ascii_katla(bas);
    let mut govde_yuzey: Option<&str> = None;
    lex.for_each_ascii_stem_filtered(
        &bas_ascii,
        |y| ses::esnek_uyumlu(bas, y),
        |hit| {
            if govde_yuzey.is_some() {
                return;
            }
            let uygun = match hit.unlu_ister {
                Some(ister) => {
                    if ister {
                        ilk_unlu == Some(true)
                    } else {
                        ilk_unlu != Some(true)
                    }
                }
                None => true,
            };
            if uygun
                && hit.kok.kok == a.root
                && hit.kok.tur == a.pos
                && hit.kok.ham == a.dictionary_form
            {
                govde_yuzey = Some(hit.yuzey);
            }
        },
    );
    let govde_yuzey = govde_yuzey.unwrap_or(bas);
    let mut tr_harfler = govde_yuzey
        .chars()
        .chain(a.morphemes.iter().flat_map(|e| e.surface.chars()));
    let mut cikti = String::with_capacity(kelime.len() + 8);
    for (i, &c) in harfler.iter().enumerate() {
        if atla(i, c) {
            cikti.push(c);
            continue;
        }
        let Some(tc) = tr_harfler.next() else {
            return kelime.to_string();
        };
        cikti.push(if c.is_uppercase() {
            turkce_buyut_harf(tc)
        } else {
            tc
        });
    }
    if tr_harfler.next().is_some() {
        return kelime.to_string();
    }
    cikti
}

fn cogunluk_yuzeyi(yuzeyler: &[String], adaylar: &[Analiz], kelime: &str) -> String {
    let mut sayac: Vec<(String, usize, usize)> = Vec::new();
    for (y, a) in yuzeyler.iter().zip(adaylar) {
        let e = a.morphemes.len();
        if let Some(g) = sayac.iter_mut().find(|(m, _, _)| m == y) {
            g.1 += 1;
            g.2 = g.2.min(e);
        } else {
            sayac.push((y.clone(), 1, e));
        }
    }
    sayac
        .into_iter()
        .max_by_key(|(_, adet, en_az)| (*adet, std::cmp::Reverse(*en_az)))
        .map_or_else(|| kelime.to_string(), |(y, _, _)| y)
}

type YerelPencere<'a> = (Vec<&'a str>, usize, usize);
type YerelBaglam<'a> = (Vec<Vec<Option<usize>>>, Vec<Vec<YerelPencere<'a>>>);

fn zs_sec_yerel_baglam<'a>(
    ortak: &[&'a str],
    yuzeyler: &[String],
    havuz: &[Vec<Analiz>],
    aday_yuzey: &'a [Vec<String>],
    onarildi: &[bool],
) -> YerelBaglam<'a> {
    let n = havuz.len();
    let mut surf_idx = Vec::with_capacity(n);
    let mut ov_ham = Vec::with_capacity(n);
    for i in 0..n {
        let mut uniq: Vec<&'a str> = Vec::new();
        let mut row = Vec::with_capacity(havuz[i].len());
        for yz in &aday_yuzey[i] {
            if !onarildi[i] || yz == &yuzeyler[i] {
                row.push(None);
            } else if let Some(u) = uniq.iter().position(|&s| s == yz.as_str()) {
                row.push(Some(u));
            } else {
                row.push(Some(uniq.len()));
                uniq.push(yz.as_str());
            }
        }
        surf_idx.push(row);
        let bas = i.saturating_sub(1);
        let bit = (i + 2).min(n);
        let pos = i - bas;
        let mut w_row = Vec::with_capacity(uniq.len());
        for s in uniq {
            let mut w = ortak[bas..bit].to_vec();
            w[pos] = s;
            w_row.push((w, bas, bit));
        }
        ov_ham.push(w_row);
    }
    (surf_idx, ov_ham)
}

fn zs_sec(
    model: &QuantizedModel,
    yuzeyler: &[String],
    havuz: &[Vec<Analiz>],
    aday_yuzey: &[Vec<String>],
    onarildi: &[bool],
    ek: &[Vec<f32>],
    viterbi: bool,
) -> Vec<Option<usize>> {
    let n = havuz.len();
    let ortak: Vec<&str> = yuzeyler.iter().map(String::as_str).collect();
    let mut cu_baz = Cumle::new(&ortak);
    cu_baz.turleri_kur(havuz);
    let (surf_idx, ov_ham) = zs_sec_yerel_baglam(&ortak, yuzeyler, havuz, aday_yuzey, onarildi);
    let ov_cumleler: Vec<Vec<(Cumle<'_>, usize)>> = ov_ham
        .iter()
        .enumerate()
        .map(|(i, row)| {
            row.iter()
                .map(|(w, bas, bit)| {
                    let mut cu_w = Cumle::new(w);
                    cu_w.turleri_kur(&havuz[*bas..*bit]);
                    (cu_w, i - *bas)
                })
                .collect()
        })
        .collect();

    let mut f = Vec::new();
    if !viterbi {
        let mut secim: Vec<Option<usize>> = Vec::with_capacity(n);
        for (i, adaylar) in havuz.iter().enumerate() {
            if adaylar.is_empty() {
                secim.push(None);
                continue;
            }
            if adaylar.len() == 1 {
                secim.push(Some(0));
                continue;
            }
            let onceki = i
                .checked_sub(1)
                .and_then(|j| secim[j].map(|s| &havuz[j][s]));
            let mut en: Option<(usize, f32)> = None;
            for (k, a) in adaylar.iter().enumerate() {
                let (cu_k, pos_k) = match surf_idx[i][k] {
                    Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                    None => (&cu_baz, i),
                };
                ozellikler_lemma(cu_k, pos_k, a, onceki, &mut f);
                let s = model.skor(&f) + ek[i][k];
                if en.is_none_or(|(_, e)| s > e) {
                    en = Some((k, s));
                }
            }
            secim.push(en.map(|(k, _)| k));
        }
        return secim;
    }

    // Exact 1. derece Viterbi (aday-bazlı yüzey ve `ek` önyargısıyla).
    let mut secim = vec![None; n];
    let mut zincir_bas: Option<usize> = None;
    let mut izler: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut dp_onceki: Vec<f32> = Vec::new();
    let mut dp_simdi: Vec<f32> = Vec::new();

    let iz_coz = |bitis: usize,
                  bas: usize,
                  dp: &[f32],
                  iz_tablo: &[Vec<usize>],
                  cikti: &mut [Option<usize>]| {
        if dp.is_empty() {
            return;
        }
        let mut en_k = 0usize;
        let mut en_s = dp[0];
        for (k, &s) in dp.iter().enumerate().skip(1) {
            if s > en_s {
                en_s = s;
                en_k = k;
            }
        }
        let mut k = en_k;
        for j in (bas..bitis).rev() {
            cikti[j] = Some(k);
            if j > bas {
                k = iz_tablo[j][k];
            }
        }
    };

    for (i, ad) in havuz.iter().enumerate() {
        if ad.is_empty() {
            if let Some(bas) = zincir_bas.take() {
                iz_coz(i, bas, &dp_onceki, &izler, &mut secim);
            }
            dp_onceki.clear();
            izler.push(Vec::new());
            continue;
        }
        if zincir_bas.is_none() {
            zincir_bas = Some(i);
        }
        let m = dp_onceki.len();
        if m <= 1 && ad.len() == 1 {
            izler.push(vec![0]);
            dp_onceki.clear();
            dp_onceki.push(0.0);
            continue;
        }
        dp_simdi.clear();
        dp_simdi.reserve(ad.len());
        let mut iz = vec![0usize; ad.len()];
        if m == 0 {
            for (k, a) in ad.iter().enumerate() {
                let (cu_k, pos_k) = match surf_idx[i][k] {
                    Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                    None => (&cu_baz, i),
                };
                ozellikler_lemma(cu_k, pos_k, a, None, &mut f);
                dp_simdi.push(model.skor(&f) + ek[i][k]);
            }
        } else if m == 1 {
            let onceki = Some(&havuz[i - 1][0]);
            let taban = dp_onceki[0];
            for (k, a) in ad.iter().enumerate() {
                let (cu_k, pos_k) = match surf_idx[i][k] {
                    Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                    None => (&cu_baz, i),
                };
                ozellikler_lemma(cu_k, pos_k, a, onceki, &mut f);
                dp_simdi.push(taban + model.skor(&f) + ek[i][k]);
            }
        } else {
            for (k, a) in ad.iter().enumerate() {
                let (cu_k, pos_k) = match surf_idx[i][k] {
                    Some(s) => (&ov_cumleler[i][s].0, ov_cumleler[i][s].1),
                    None => (&cu_baz, i),
                };
                let mut en_p = 0usize;
                let mut en_s = f32::NEG_INFINITY;
                for (p, &p_skor) in dp_onceki.iter().enumerate() {
                    ozellikler_lemma(cu_k, pos_k, a, Some(&havuz[i - 1][p]), &mut f);
                    let s = p_skor + model.skor(&f);
                    if s > en_s {
                        en_s = s;
                        en_p = p;
                    }
                }
                iz[k] = en_p;
                dp_simdi.push(if ad.len() == 1 { 0.0 } else { en_s + ek[i][k] });
            }
        }
        izler.push(iz);
        std::mem::swap(&mut dp_onceki, &mut dp_simdi);
    }

    if let Some(bas) = zincir_bas {
        iz_coz(n, bas, &dp_onceki, &izler, &mut secim);
    }
    secim
}

fn lemma_sec_yuzey(
    c: &Cozumleyici,
    model: &QuantizedModel,
    w: &[&str],
    viterbi: bool,
) -> Vec<String> {
    let ad: Vec<Vec<Analiz>> = w.iter().map(|x| c.lemma_candidates(x)).collect();
    let mut cu = Cumle::new(w);
    cu.turleri_kur(&ad);
    let idx = if viterbi {
        model.sec_viterbi_ile(&cu, &ad, ozellikler_lemma)
    } else {
        model.sec_acgozlu_ile(&cu, &ad, ozellikler_lemma)
    };
    ad.into_iter()
        .zip(idx)
        .map(|(mut a, s)| s.map(|k| a.swap_remove(k).root).unwrap_or_default())
        .collect()
}

fn flex_lemma_sec(
    c: &Cozumleyici,
    lex: LexiconView<'_>,
    model: &QuantizedModel,
    w: &[&str],
    viterbi: bool,
) -> Vec<String> {
    let turkce_harfli = w.iter().any(|x| x.chars().any(turkce_harf_mi));
    let havuz: Vec<Vec<Analiz>> = c.cumle_detay(w, true).into_iter().map(|(_, a)| a).collect();
    let n = w.len();
    let mut onarildi = vec![false; n];
    let mut aday_yuzey: Vec<Vec<String>> = Vec::with_capacity(n);
    let mut ek: Vec<Vec<f32>> = Vec::with_capacity(n);
    let mut yuzeyler: Vec<String> = Vec::with_capacity(n);
    for i in 0..n {
        let normal = c.cozumle(w[i]);
        let p = &havuz[i];
        onarildi[i] = if turkce_harfli {
            *p != normal
        } else {
            ascii_katlanabilir_mi(w[i]) && !p.is_empty()
        };
        let ay: Vec<String> = if onarildi[i] {
            p.iter().map(|a| analiz_yuzeyi(lex, w[i], a)).collect()
        } else {
            vec![w[i].to_string(); p.len()]
        };
        let birlesik = !normal.is_empty()
            && normal.iter().all(|a| p.contains(a))
            && (!turkce_harfli || p.len() > normal.len());
        let e: Vec<f32> = if onarildi[i] && (!turkce_harfli || birlesik) {
            p.iter()
                .zip(&ay)
                .map(|(a, y)| {
                    if normal.contains(a) || y == w[i] {
                        DELTA_ASCII
                    } else {
                        0.0
                    }
                })
                .collect()
        } else {
            vec![0.0; p.len()]
        };
        yuzeyler.push(if onarildi[i] && !birlesik {
            cogunluk_yuzeyi(&ay, p, w[i])
        } else {
            w[i].to_string()
        });
        aday_yuzey.push(ay);
        ek.push(e);
    }

    let mut secim = zs_sec(
        model,
        &yuzeyler,
        &havuz,
        &aday_yuzey,
        &onarildi,
        &ek,
        viterbi,
    );
    let mut degisti = false;
    for i in 0..n {
        if let (true, Some(s)) = (onarildi[i], secim[i])
            && aday_yuzey[i][s] != yuzeyler[i]
        {
            yuzeyler[i] = aday_yuzey[i][s].clone();
            degisti = true;
        }
    }
    if n > 1 && degisti {
        secim = zs_sec(
            model,
            &yuzeyler,
            &havuz,
            &aday_yuzey,
            &onarildi,
            &ek,
            viterbi,
        );
        for i in 0..n {
            if let (true, Some(s)) = (onarildi[i], secim[i]) {
                yuzeyler[i] = aday_yuzey[i][s].clone();
            }
        }
    }

    let y: Vec<&str> = yuzeyler.iter().map(String::as_str).collect();
    lemma_sec_yuzey(c, model, &y, viterbi)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert!(
        args.len() == 6,
        "kullanım: m1a_dev_olc <model.kkm1> <greedy|viterbi> <strict|flex> <girdi.tsv> <cikti.tsv>"
    );
    let model_yol = &args[1];
    let viterbi = match args[2].as_str() {
        "greedy" => false,
        "viterbi" => true,
        other => panic!("geçersiz çözücü: {other} (greedy|viterbi)"),
    };
    let flex = match args[3].as_str() {
        "strict" => false,
        "flex" => true,
        other => panic!("geçersiz kip: {other} (strict|flex)"),
    };
    let girdi_yol = &args[4];
    let cikti_yol = &args[5];

    let model_bytes = std::fs::read(model_yol).expect("model.kkm1 okunamadı");
    let model = QuantizedModel::from_vec(model_bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH)
        .expect("model.kkm1 doğrulanamadı");
    let c = Cozumleyici::new();
    let lex = LexiconView::new(CompiledLexicon::embedded(), None);

    let girdi = std::fs::read_to_string(girdi_yol).expect("girdi.tsv okunamadı");
    let dosya = std::fs::File::create(cikti_yol).expect("cikti.tsv oluşturulamadı");
    let mut yaz = BufWriter::new(dosya);

    for satir in girdi.lines() {
        if satir.is_empty() {
            writeln!(yaz).expect("yazma hatası");
            continue;
        }
        let w: Vec<&str> = satir.split('\t').collect();
        let tahmin = if flex {
            flex_lemma_sec(&c, lex, &model, &w, viterbi)
        } else {
            lemma_sec_yuzey(&c, &model, &w, viterbi)
        };
        writeln!(yaz, "{}", tahmin.join("\t")).expect("yazma hatası");
    }
    yaz.flush().expect("flush hatası");
}
