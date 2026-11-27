//! M1b UD dev ölçüm aracı:
//! 1) `lemma <model.kkm1> <pool2|pool3> <greedy|viterbi> <strict|flex> <girdi.tsv> <cikti.tsv>`
//!    `m1a_dev_olc` ile birebir aynı `+Flex` ve `Strict` lemma çıkarımı; `pool2` mevcut
//!    `lemma_candidates`, `pool3` POS-korumalı `lemma_candidates_preserving_pos` kullanır.
//! 2) `strict-full <model.kkm1> <pool1|pool2|pool3> <greedy|viterbi> <dev.conllu> <cikti.json>`
//!    Temiz Strict uçtan uca lemma, Şema A / Şema B biçimbirim üçlüsü (lemma ∧ UPOS ∧ FEATS)
//!    ve 12 özellik bazında uyum istatistikleri + token düzeyi kayıtları üretir.
//! 3) `oracle <dev.conllu> <cikti.json>`
//!    Havuz 1 (`analyze`), Havuz 2 (`lemma_candidates`) ve Havuz 3 (`lemma_candidates_preserving_pos`)
//!    için Şema A / Şema B tavan ve MWT istatistiklerini üretir.
//!
//! Veri sınırı: `ud_feats_sema::yasak_denetle` ile TrMor2018, IMST, tweets ve UD test reddedilir.

use std::collections::BTreeMap;
use std::io::{BufWriter, Write};

use kokek_core::disambig::{Cumle, LEMMA_SCHEMA_HASH, ModelKind, QuantizedModel, ozellikler_lemma};
use kokek_core::lexicon::{CompiledLexicon, LexiconView};
use kokek_core::phonology as ses;
use kokek_core::tr::{Analiz, Cozumleyici, CozumleyiciTrExt};
use kokek_core::{FlexiblePolicy, UposTag};
use kokek_train::ud_feats_sema::{
    FeatsMap, GozetimSemasi, RAPOR_OZELLIKLERI, aday_upos_feats_uyumu, daralt_altin_kume,
    dogru_kok_str, feats_canonical_str, harf_mi, norm, normalize_feats, parse_feats,
    strict_ud_lemma_uyumlu, ud_feats_to_map, upos_uyumlu_kaba, upos_uyumlu_mevcut,
    upos_uyumlu_siki_derived, yasak_denetle,
};

const DELTA_ASCII: f32 = FlexiblePolicy::DEFAULT.delta;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Havuz {
    Pool1,
    Pool2,
    Pool3,
}

impl Havuz {
    fn parse(s: &str) -> Self {
        match s {
            "pool1" => Self::Pool1,
            "pool2" => Self::Pool2,
            "pool3" => Self::Pool3,
            other => panic!("geçersiz havuz: {other} (pool1|pool2|pool3)"),
        }
    }

    fn adaylar(self, c: &Cozumleyici, w: &str) -> Vec<Analiz> {
        match self {
            Self::Pool1 => c.cozumle(w),
            Self::Pool2 => c.lemma_candidates(w),
            Self::Pool3 => c.lemma_candidates_preserving_pos(w),
        }
    }
}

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
    havuz: Havuz,
    viterbi: bool,
) -> Vec<String> {
    let ad: Vec<Vec<Analiz>> = w.iter().map(|x| havuz.adaylar(c, x)).collect();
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
    havuz_sec: Havuz,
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
    lemma_sec_yuzey(c, model, &y, havuz_sec, viterbi)
}

struct UdCumleTok {
    surface: String,
    altin: Option<UdAltin>,
}

struct UdAltin {
    lemma_raw: String,
    lemma_norm: String,
    upos_raw: String,
    upos: Option<UposTag>,
    feats_raw: FeatsMap,
    is_mwt: bool,
}

fn conllu_cumle_oku(yol: &str) -> Vec<Vec<UdCumleTok>> {
    yasak_denetle(yol);
    let metin = std::fs::read_to_string(yol).expect("CoNLL-U dosyası okunamadı");
    let mut cumleler = Vec::new();
    for blok in metin.split("\n\n") {
        let mut toklar: Vec<UdCumleTok> = Vec::new();
        let mut atla_son = 0usize;
        let mut bekleyen: Option<usize> = None;
        for s in blok
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let p: Vec<&str> = s.split('\t').collect();
            if p.len() < 6 {
                continue;
            }
            if let Some((x, y)) = p[0].split_once('-') {
                atla_son = y.parse().expect("MWT bitiş");
                bekleyen = Some(x.parse().expect("MWT başlangıç"));
                toklar.push(UdCumleTok {
                    surface: p[1].to_string(),
                    altin: None,
                });
                continue;
            }
            let Ok(no) = p[0].parse::<usize>() else {
                continue;
            };
            if bekleyen == Some(no) {
                let son = toklar.len() - 1;
                let surf = &toklar[son].surface;
                if harf_mi(surf) {
                    toklar[son].altin = Some(UdAltin {
                        lemma_raw: p[2].to_string(),
                        lemma_norm: norm(p[2]),
                        upos_raw: p[3].to_string(),
                        upos: UposTag::parse(p[3]),
                        feats_raw: parse_feats(p[5]),
                        is_mwt: true,
                    });
                }
                bekleyen = None;
                continue;
            }
            if no <= atla_son {
                continue;
            }
            let altin = harf_mi(p[1]).then(|| UdAltin {
                lemma_raw: p[2].to_string(),
                lemma_norm: norm(p[2]),
                upos_raw: p[3].to_string(),
                upos: UposTag::parse(p[3]),
                feats_raw: parse_feats(p[5]),
                is_mwt: false,
            });
            toklar.push(UdCumleTok {
                surface: p[1].to_string(),
                altin,
            });
        }
        if !toklar.is_empty() {
            cumleler.push(toklar);
        }
    }
    cumleler
}

#[derive(Default)]
struct OzSayac {
    both_eq: usize,
    both_neq: usize,
    gold_only: usize,
    cand_only: usize,
    neither: usize,
}

impl OzSayac {
    fn kaydet(&mut self, gv: Option<&str>, cv: Option<&str>) {
        match (gv, cv) {
            (Some(g), Some(c)) if g == c => self.both_eq += 1,
            (Some(_), Some(_)) => self.both_neq += 1,
            (Some(_), None) => self.gold_only += 1,
            (None, Some(_)) => self.cand_only += 1,
            (None, None) => self.neither += 1,
        }
    }

    fn to_json(&self) -> String {
        let akt = self.both_eq + self.both_neq + self.gold_only + self.cand_only;
        let gp = self.both_eq + self.both_neq + self.gold_only;
        let bp = self.both_eq + self.both_neq;
        let tot = akt + self.neither;
        let pct = |a: usize, b: usize| {
            if b == 0 {
                100.0
            } else {
                100.0 * a as f64 / b as f64
            }
        };
        format!(
            "{{\"both_eq\":{},\"both_neq\":{},\"gold_only\":{},\"cand_only\":{},\"neither\":{},\"aktif_uyum_yuzde\":{:.4},\"altin_duyarlilik_yuzde\":{:.4},\"ikisi_var_kesinlik_yuzde\":{:.4},\"genel_uyum_yuzde\":{:.4}}}",
            self.both_eq,
            self.both_neq,
            self.gold_only,
            self.cand_only,
            self.neither,
            pct(self.both_eq, akt),
            pct(self.both_eq, gp),
            pct(self.both_eq, bp),
            pct(self.both_eq + self.neither, tot),
        )
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn cmd_lemma(args: &[String]) {
    assert!(
        args.len() == 8,
        "kullanım: m1b_dev_olc lemma <model.kkm1> <pool2|pool3> <greedy|viterbi> <strict|flex> <girdi.tsv> <cikti.tsv>"
    );
    let model_yol = &args[2];
    let havuz = Havuz::parse(&args[3]);
    let viterbi = match args[4].as_str() {
        "greedy" => false,
        "viterbi" => true,
        other => panic!("geçersiz çözücü: {other}"),
    };
    let flex = match args[5].as_str() {
        "strict" => false,
        "flex" => true,
        other => panic!("geçersiz kip: {other}"),
    };
    let girdi_yol = &args[6];
    let cikti_yol = &args[7];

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
            flex_lemma_sec(&c, lex, &model, &w, havuz, viterbi)
        } else {
            lemma_sec_yuzey(&c, &model, &w, havuz, viterbi)
        };
        writeln!(yaz, "{}", tahmin.join("\t")).expect("yazma hatası");
    }
    yaz.flush().expect("flush hatası");
}

fn cmd_strict_full(args: &[String]) {
    assert!(
        args.len() == 7,
        "kullanım: m1b_dev_olc strict-full <model.kkm1> <pool1|pool2|pool3> <greedy|viterbi> <dev.conllu> <cikti.json>"
    );
    let model_yol = &args[2];
    let havuz = Havuz::parse(&args[3]);
    let viterbi = match args[4].as_str() {
        "greedy" => false,
        "viterbi" => true,
        other => panic!("geçersiz çözücü: {other}"),
    };
    let conllu_yol = &args[5];
    let cikti_yol = &args[6];

    let model_bytes = std::fs::read(model_yol).expect("model.kkm1 okunamadı");
    let model = QuantizedModel::from_vec(model_bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH)
        .expect("model.kkm1 doğrulanamadı");
    let c = Cozumleyici::new();
    let cumleler = conllu_cumle_oku(conllu_yol);

    let mut n = 0usize;
    let mut n_mwt = 0usize;
    let mut lem_dogru = 0usize;
    let mut upos_dogru = 0usize;
    let mut tri_a_dogru = 0usize;
    let mut tri_b_dogru = 0usize;
    let mut near_a_dogru = 0usize;
    let mut tri_a_non_mwt = 0usize;

    let mut oz_sema_a: BTreeMap<&'static str, OzSayac> = RAPOR_OZELLIKLERI
        .iter()
        .map(|&k| (k, OzSayac::default()))
        .collect();
    let mut oz_ham: BTreeMap<&'static str, OzSayac> = RAPOR_OZELLIKLERI
        .iter()
        .map(|&k| (k, OzSayac::default()))
        .collect();

    let mut v_lem: Vec<u8> = Vec::new();
    let mut v_upos: Vec<u8> = Vec::new();
    let mut v_tri_a: Vec<u8> = Vec::new();
    let mut v_tri_b: Vec<u8> = Vec::new();
    let mut tok_kayitlar: Vec<String> = Vec::new();

    for (ci, cum) in cumleler.iter().enumerate() {
        let ham: Vec<&str> = cum.iter().map(|t| t.surface.as_str()).collect();
        let ad: Vec<Vec<Analiz>> = ham.iter().map(|w| havuz.adaylar(&c, w)).collect();
        let mut cu = Cumle::new(&ham);
        cu.turleri_kur(&ad);
        let sec = if viterbi {
            model.sec_viterbi_ile(&cu, &ad, ozellikler_lemma)
        } else {
            model.sec_acgozlu_ile(&cu, &ad, ozellikler_lemma)
        };

        for (ti, tok) in cum.iter().enumerate() {
            let Some(g) = &tok.altin else {
                continue;
            };
            n += 1;
            if g.is_mwt {
                n_mwt += 1;
            }
            let gold_a = normalize_feats(&g.feats_raw, GozetimSemasi::SemaA);
            let gold_b = normalize_feats(&g.feats_raw, GozetimSemasi::SemaB);

            let secilen = sec[ti].map(|k| &ad[ti][k]);
            let (
                lem_ok,
                up_ok,
                ta_ok,
                tb_ok,
                na_ok,
                p_root,
                p_pos,
                p_dpos,
                p_seg,
                p_fa,
                p_fb,
                cand_ham_map,
                cand_a_map,
            ) = if let Some(a) = secilen {
                let l_ok = match havuz {
                    Havuz::Pool1 => strict_ud_lemma_uyumlu(&tok.surface, a, &g.lemma_norm),
                    Havuz::Pool2 | Havuz::Pool3 => dogru_kok_str(&a.root, &g.lemma_norm),
                };
                let uf = a.to_ud_feats();
                let u_ok = upos_uyumlu_kaba(a, &uf, g.upos);
                let raw_m = ud_feats_to_map(&uf);
                let fa = normalize_feats(&raw_m, GozetimSemasi::SemaA);
                let fb = normalize_feats(&raw_m, GozetimSemasi::SemaB);
                let (ua, da) = aday_upos_feats_uyumu(a, g.upos, &gold_a, GozetimSemasi::SemaA);
                let (ub, db) = aday_upos_feats_uyumu(a, g.upos, &gold_b, GozetimSemasi::SemaB);
                (
                    l_ok,
                    l_ok && u_ok,
                    l_ok && ua && da == 0,
                    l_ok && ub && db == 0,
                    l_ok && ua && da <= 1,
                    a.root.clone(),
                    a.pos.as_str().to_string(),
                    a.derived_pos().as_str().to_string(),
                    a.segmentation(),
                    feats_canonical_str(&fa),
                    feats_canonical_str(&fb),
                    raw_m,
                    fa,
                )
            } else {
                (
                    false,
                    false,
                    false,
                    false,
                    false,
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    "_".to_string(),
                    "_".to_string(),
                    FeatsMap::new(),
                    FeatsMap::new(),
                )
            };

            lem_dogru += usize::from(lem_ok);
            upos_dogru += usize::from(up_ok);
            tri_a_dogru += usize::from(ta_ok);
            tri_b_dogru += usize::from(tb_ok);
            near_a_dogru += usize::from(na_ok);
            if !g.is_mwt && ta_ok {
                tri_a_non_mwt += 1;
            }

            v_lem.push(u8::from(lem_ok));
            v_upos.push(u8::from(up_ok));
            v_tri_a.push(u8::from(ta_ok));
            v_tri_b.push(u8::from(tb_ok));

            for &oz in &RAPOR_OZELLIKLERI {
                oz_sema_a.get_mut(oz).expect("oz").kaydet(
                    gold_a.get(oz).map(String::as_str),
                    cand_a_map.get(oz).map(String::as_str),
                );
                oz_ham.get_mut(oz).expect("oz").kaydet(
                    g.feats_raw.get(oz).map(String::as_str),
                    cand_ham_map.get(oz).map(String::as_str),
                );
            }

            tok_kayitlar.push(format!(
                "{{\"c\":{},\"t\":{},\"y\":{},\"mwt\":{},\"gl\":{},\"gu\":{},\"gfa\":{},\"pr\":{},\"pp\":{},\"pdp\":{},\"ps\":{},\"pfa\":{},\"pfb\":{},\"lo\":{},\"ta\":{},\"tb\":{}}}",
                ci,
                ti,
                json_escape(&tok.surface),
                g.is_mwt,
                json_escape(&g.lemma_raw),
                json_escape(&g.upos_raw),
                json_escape(&feats_canonical_str(&gold_a)),
                json_escape(&p_root),
                json_escape(&p_pos),
                json_escape(&p_dpos),
                json_escape(&p_seg),
                json_escape(&p_fa),
                json_escape(&p_fb),
                u8::from(lem_ok),
                u8::from(ta_ok),
                u8::from(tb_ok),
            ));
        }
    }

    let pct = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
    let vec_str = |v: &[u8]| v.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
    let oz_json = |m: &BTreeMap<&'static str, OzSayac>| -> String {
        let items: Vec<String> = RAPOR_OZELLIKLERI
            .iter()
            .map(|&k| format!("{}:{}", json_escape(k), m[k].to_json()))
            .collect();
        format!("{{{}}}", items.join(","))
    };

    let n_non_mwt = n.saturating_sub(n_mwt);
    let json = format!(
        "{{\n  \"n\":{n},\n  \"n_mwt\":{n_mwt},\n  \"n_non_mwt\":{n_non_mwt},\n  \"lemma_dogru\":{lem_dogru},\n  \"lemma_yuzde\":{:.4},\n  \"lemma_upos_dogru\":{upos_dogru},\n  \"lemma_upos_yuzde\":{:.4},\n  \"uclu_sema_a_dogru\":{tri_a_dogru},\n  \"uclu_sema_a_yuzde\":{:.4},\n  \"uclu_sema_a_non_mwt_dogru\":{tri_a_non_mwt},\n  \"uclu_sema_a_non_mwt_yuzde\":{:.4},\n  \"uclu_sema_a_le1_dogru\":{near_a_dogru},\n  \"uclu_sema_a_le1_yuzde\":{:.4},\n  \"uclu_sema_b_dogru\":{tri_b_dogru},\n  \"uclu_sema_b_yuzde\":{:.4},\n  \"ozellik_uyumu_sema_a\":{},\n  \"ozellik_uyumu_ham\":{},\n  \"v_lemma\":[{}],\n  \"v_upos\":[{}],\n  \"v_uclu_sema_a\":[{}],\n  \"v_uclu_sema_b\":[{}],\n  \"tokenlar\":[{}]\n}}\n",
        pct(lem_dogru, n),
        pct(upos_dogru, n),
        pct(tri_a_dogru, n),
        pct(tri_a_non_mwt, n_non_mwt),
        pct(near_a_dogru, n),
        pct(tri_b_dogru, n),
        oz_json(&oz_sema_a),
        oz_json(&oz_ham),
        vec_str(&v_lem),
        vec_str(&v_upos),
        vec_str(&v_tri_a),
        vec_str(&v_tri_b),
        tok_kayitlar.join(","),
    );
    std::fs::write(cikti_yol, json).expect("JSON yazılamadı");
}

fn cmd_oracle(args: &[String]) {
    assert!(
        args.len() == 4,
        "kullanım: m1b_dev_olc oracle <dev.conllu> <cikti.json>"
    );
    let conllu_yol = &args[2];
    let cikti_yol = &args[3];
    let c = Cozumleyici::new();
    let cumleler = conllu_cumle_oku(conllu_yol);

    let havuzlar = [
        ("pool1_strict", Havuz::Pool1),
        ("pool2_lemma_candidates", Havuz::Pool2),
        ("pool3_lemma_pos_preserve", Havuz::Pool3),
    ];

    let mut parts = Vec::new();
    for (ad, hv) in havuzlar {
        let (
            mut n,
            mut n_mwt,
            mut oov,
            mut a_lem,
            mut b_upos,
            mut c_a,
            mut c_b,
            mut amb,
            mut dar_a,
            mut dar_b,
        ) = (0usize, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        for cum in &cumleler {
            for tok in cum {
                let Some(g) = &tok.altin else {
                    continue;
                };
                n += 1;
                if g.is_mwt {
                    n_mwt += 1;
                }
                let adl = hv.adaylar(&c, &tok.surface);
                if adl.is_empty() {
                    oov += 1;
                    continue;
                }
                let lm: Vec<bool> = match hv {
                    Havuz::Pool1 => adl
                        .iter()
                        .map(|a| strict_ud_lemma_uyumlu(&tok.surface, a, &g.lemma_norm))
                        .collect(),
                    Havuz::Pool2 | Havuz::Pool3 => adl
                        .iter()
                        .map(|a| dogru_kok_str(&a.root, &g.lemma_norm))
                        .collect(),
                };
                let lm_cnt = lm.iter().filter(|&&x| x).count();
                if lm_cnt == 0 {
                    continue;
                }
                a_lem += 1;
                if lm_cnt >= 2 {
                    amb += 1;
                    let da = daralt_altin_kume(
                        &adl,
                        &lm,
                        g.upos,
                        &g.feats_raw,
                        g.is_mwt,
                        GozetimSemasi::SemaA,
                    );
                    if da.iter().filter(|&&x| x).count() < lm_cnt {
                        dar_a += 1;
                    }
                    let db = daralt_altin_kume(
                        &adl,
                        &lm,
                        g.upos,
                        &g.feats_raw,
                        g.is_mwt,
                        GozetimSemasi::SemaB,
                    );
                    if db.iter().filter(|&&x| x).count() < lm_cnt {
                        dar_b += 1;
                    }
                }
                let gfa = normalize_feats(&g.feats_raw, GozetimSemasi::SemaA);
                let gfb = normalize_feats(&g.feats_raw, GozetimSemasi::SemaB);
                if adl
                    .iter()
                    .zip(&lm)
                    .any(|(a, &ok)| ok && upos_uyumlu_kaba(a, &a.to_ud_feats(), g.upos))
                {
                    b_upos += 1;
                }
                if adl.iter().zip(&lm).any(|(a, &ok)| {
                    ok && aday_upos_feats_uyumu(a, g.upos, &gfa, GozetimSemasi::SemaA) == (true, 0)
                }) {
                    c_a += 1;
                }
                if adl.iter().zip(&lm).any(|(a, &ok)| {
                    ok && aday_upos_feats_uyumu(a, g.upos, &gfb, GozetimSemasi::SemaB) == (true, 0)
                }) {
                    c_b += 1;
                }
            }
        }
        let pct = |x: usize| 100.0 * x as f64 / n.max(1) as f64;
        parts.push(format!(
            "  {}: {{\"n\":{n},\"n_mwt\":{n_mwt},\"oov\":{oov},\"a_lemma\":{a_lem},\"a_lemma_yuzde\":{:.4},\"b_lemma_upos\":{b_upos},\"b_lemma_upos_yuzde\":{:.4},\"c_sema_a\":{c_a},\"c_sema_a_yuzde\":{:.4},\"c_sema_b\":{c_b},\"c_sema_b_yuzde\":{:.4},\"belirsiz_lemma\":{amb},\"daralan_sema_a\":{dar_a},\"daralan_sema_b\":{dar_b}}}",
            json_escape(ad),
            pct(a_lem),
            pct(b_upos),
            pct(c_a),
            pct(c_b),
        ));
    }
    let json = format!("{{\n{}\n}}\n", parts.join(",\n"));
    std::fs::write(cikti_yol, json).expect("oracle JSON yazılamadı");
}

#[derive(Default)]
struct UposCelismeSayac {
    n: usize,
    n_mwt: usize,
    lemma_none: usize,
    siki_celisme: usize,
    mevcut_celisme: usize,
    kaba_celisme: usize,
    kaba_celisme_upos_dogru: usize,
    kaba_celisme_lemma_dogru: usize,
    kaba_celisme_ikisi_dogru: usize,
    kaba_celisme_ikisi_yanlis: usize,
    siki_celisme_upos_dogru: usize,
    siki_celisme_lemma_dogru: usize,
    siki_celisme_ikisi_yanlis: usize,
    upos_model_dogru: usize,
    lemma_kaba_gold_dogru: usize,
    lemma_siki_gold_dogru: usize,
    lemma_dogru: usize,
    uclu_a_lemma_pos: usize,
    uclu_a_reading_upos: usize,
    kaba_ciftler: BTreeMap<(String, String), usize>,
    siki_ciftler: BTreeMap<(String, String), usize>,
}

impl UposCelismeSayac {
    fn ekle(&mut self, diger: &Self) {
        self.n += diger.n;
        self.n_mwt += diger.n_mwt;
        self.lemma_none += diger.lemma_none;
        self.siki_celisme += diger.siki_celisme;
        self.mevcut_celisme += diger.mevcut_celisme;
        self.kaba_celisme += diger.kaba_celisme;
        self.kaba_celisme_upos_dogru += diger.kaba_celisme_upos_dogru;
        self.kaba_celisme_lemma_dogru += diger.kaba_celisme_lemma_dogru;
        self.kaba_celisme_ikisi_dogru += diger.kaba_celisme_ikisi_dogru;
        self.kaba_celisme_ikisi_yanlis += diger.kaba_celisme_ikisi_yanlis;
        self.siki_celisme_upos_dogru += diger.siki_celisme_upos_dogru;
        self.siki_celisme_lemma_dogru += diger.siki_celisme_lemma_dogru;
        self.siki_celisme_ikisi_yanlis += diger.siki_celisme_ikisi_yanlis;
        self.upos_model_dogru += diger.upos_model_dogru;
        self.lemma_kaba_gold_dogru += diger.lemma_kaba_gold_dogru;
        self.lemma_siki_gold_dogru += diger.lemma_siki_gold_dogru;
        self.lemma_dogru += diger.lemma_dogru;
        self.uclu_a_lemma_pos += diger.uclu_a_lemma_pos;
        self.uclu_a_reading_upos += diger.uclu_a_reading_upos;
        for (k, &v) in &diger.kaba_ciftler {
            *self.kaba_ciftler.entry(k.clone()).or_default() += v;
        }
        for (k, &v) in &diger.siki_ciftler {
            *self.siki_ciftler.entry(k.clone()).or_default() += v;
        }
    }

    fn yazdir(&self, ad: &str) {
        let pct = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
        println!(
            "{ad}: n={} (MWT={}, lemma_none={}) | çelişme: derived_pos={}/{} ({:.4}%) · mevcut(derived|pos)={}/{} ({:.4}%) · kaba_UD={}/{} ({:.4}%)",
            self.n,
            self.n_mwt,
            self.lemma_none,
            self.siki_celisme,
            self.n,
            pct(self.siki_celisme, self.n),
            self.mevcut_celisme,
            self.n,
            pct(self.mevcut_celisme, self.n),
            self.kaba_celisme,
            self.n,
            pct(self.kaba_celisme, self.n),
        );
        println!(
            "  kaba çelişme kırılımı (n={}): yalnız Reading.upos doğru={} ({:.2}%) · yalnız lemma POS doğru={} ({:.2}%) · ikisi doğru={} · ikisi yanlış={} ({:.2}%)",
            self.kaba_celisme,
            self.kaba_celisme_upos_dogru,
            pct(self.kaba_celisme_upos_dogru, self.kaba_celisme),
            self.kaba_celisme_lemma_dogru,
            pct(self.kaba_celisme_lemma_dogru, self.kaba_celisme),
            self.kaba_celisme_ikisi_dogru,
            self.kaba_celisme_ikisi_yanlis,
            pct(self.kaba_celisme_ikisi_yanlis, self.kaba_celisme),
        );
        println!(
            "  derived_pos çelişme kırılımı (n={}): Reading.upos doğru={} ({:.2}%) · lemma derived_pos doğru={} ({:.2}%) · ikisi yanlış={} ({:.2}%)",
            self.siki_celisme,
            self.siki_celisme_upos_dogru,
            pct(self.siki_celisme_upos_dogru, self.siki_celisme),
            self.siki_celisme_lemma_dogru,
            pct(self.siki_celisme_lemma_dogru, self.siki_celisme),
            self.siki_celisme_ikisi_yanlis,
            pct(self.siki_celisme_ikisi_yanlis, self.siki_celisme),
        );
        println!(
            "  genel API doğruluk: Reading.upos={}/{} ({:.4}%) · lemma_kaba_UPOS={}/{} ({:.4}%) · lemma_derived_UPOS={}/{} ({:.4}%) · lemma={}/{} ({:.4}%) · Şema A üçlü(lemma POS)={}/{} ({:.4}%) · Şema A üçlü(Reading.upos)={}/{} ({:.4}%)",
            self.upos_model_dogru,
            self.n,
            pct(self.upos_model_dogru, self.n),
            self.lemma_kaba_gold_dogru,
            self.n,
            pct(self.lemma_kaba_gold_dogru, self.n),
            self.lemma_siki_gold_dogru,
            self.n,
            pct(self.lemma_siki_gold_dogru, self.n),
            self.lemma_dogru,
            self.n,
            pct(self.lemma_dogru, self.n),
            self.uclu_a_lemma_pos,
            self.n,
            pct(self.uclu_a_lemma_pos, self.n),
            self.uclu_a_reading_upos,
            self.n,
            pct(self.uclu_a_reading_upos, self.n),
        );
        let mut en_cok: Vec<(&(String, String), &usize)> = self.kaba_ciftler.iter().collect();
        en_cok.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let ozet: Vec<String> = en_cok
            .into_iter()
            .take(12)
            .map(|((u, p), c)| format!("{u}/{p}={c}"))
            .collect();
        println!(
            "  en sık kaba çelişme çiftleri (Reading.upos / lemma.derived_pos): {}",
            ozet.join(", ")
        );
        let mut en_cok_siki: Vec<(&(String, String), &usize)> = self.siki_ciftler.iter().collect();
        en_cok_siki.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let ozet_siki: Vec<String> = en_cok_siki
            .into_iter()
            .take(12)
            .map(|((u, p), c)| format!("{u}/{p}={c}"))
            .collect();
        println!(
            "  en sık derived_pos çelişme çiftleri (Reading.upos / lemma.derived_pos): {}",
            ozet_siki.join(", ")
        );
    }
}

fn cmd_upos_celisme(args: &[String]) {
    let mut lemma_kkm1_yol: Option<&str> = None;
    let mut dosyalar: Vec<&str> = Vec::new();
    let mut i = 2usize;
    while i < args.len() {
        if args[i] == "--lemma-kkm1" {
            i += 1;
            lemma_kkm1_yol = Some(args.get(i).expect("--lemma-kkm1 yol bekliyor").as_str());
        } else {
            dosyalar.push(args[i].as_str());
        }
        i += 1;
    }
    assert!(
        !dosyalar.is_empty(),
        "kullanım: m1b_dev_olc upos-celisme [--lemma-kkm1 <yol>] <dev.conllu>..."
    );

    let c = match lemma_kkm1_yol {
        Some(yol) => {
            let bytes = std::fs::read(yol).expect("lemma.kkm1 okunamadı");
            Cozumleyici::builder()
                .with_lemma_model_bytes(bytes)
                .expect("lemma.kkm1 geçersiz")
                .build()
                .expect("Analyzer kurulamadı")
        }
        None => Cozumleyici::new(),
    };

    let mut mikro = UposCelismeSayac::default();
    for yol in &dosyalar {
        let cumleler = conllu_cumle_oku(yol);
        let mut s = UposCelismeSayac::default();
        for cum in &cumleler {
            let ham: Vec<&str> = cum.iter().map(|t| t.surface.as_str()).collect();
            let okumalar = c.disambiguate_full(&ham);
            for (tok, okuma) in cum.iter().zip(&okumalar) {
                let Some(g) = &tok.altin else {
                    continue;
                };
                s.n += 1;
                if g.is_mwt {
                    s.n_mwt += 1;
                }
                let upos_gold_ok = Some(okuma.upos) == g.upos;
                s.upos_model_dogru += usize::from(upos_gold_ok);

                let Some(la) = okuma.lemma.as_ref() else {
                    s.lemma_none += 1;
                    s.siki_celisme += 1;
                    s.mevcut_celisme += 1;
                    s.kaba_celisme += 1;
                    if upos_gold_ok {
                        s.kaba_celisme_upos_dogru += 1;
                        s.siki_celisme_upos_dogru += 1;
                    } else {
                        s.kaba_celisme_ikisi_yanlis += 1;
                        s.siki_celisme_ikisi_yanlis += 1;
                    }
                    *s.kaba_ciftler
                        .entry((okuma.upos.as_str().to_string(), "NONE".to_string()))
                        .or_default() += 1;
                    *s.siki_ciftler
                        .entry((okuma.upos.as_str().to_string(), "NONE".to_string()))
                        .or_default() += 1;
                    continue;
                };

                let uf = la.to_ud_feats();
                let siki_ok = upos_uyumlu_siki_derived(la, Some(okuma.upos));
                let mevcut_ok = upos_uyumlu_mevcut(la, Some(okuma.upos));
                let kaba_ok = upos_uyumlu_kaba(la, &uf, Some(okuma.upos));

                let lemma_kaba_gold = upos_uyumlu_kaba(la, &uf, g.upos);
                let lemma_siki_gold = upos_uyumlu_siki_derived(la, g.upos);
                s.lemma_kaba_gold_dogru += usize::from(lemma_kaba_gold);
                s.lemma_siki_gold_dogru += usize::from(lemma_siki_gold);

                let lem_ok = dogru_kok_str(&la.root, &g.lemma_norm);
                s.lemma_dogru += usize::from(lem_ok);
                let gold_a = normalize_feats(&g.feats_raw, GozetimSemasi::SemaA);
                let (ua, da) = aday_upos_feats_uyumu(la, g.upos, &gold_a, GozetimSemasi::SemaA);
                if lem_ok && ua && da == 0 {
                    s.uclu_a_lemma_pos += 1;
                }
                if lem_ok && upos_gold_ok && da == 0 {
                    s.uclu_a_reading_upos += 1;
                }

                if !siki_ok {
                    s.siki_celisme += 1;
                    if upos_gold_ok && !lemma_siki_gold {
                        s.siki_celisme_upos_dogru += 1;
                    } else if lemma_siki_gold && !upos_gold_ok {
                        s.siki_celisme_lemma_dogru += 1;
                    } else if !upos_gold_ok && !lemma_siki_gold {
                        s.siki_celisme_ikisi_yanlis += 1;
                    }
                    *s.siki_ciftler
                        .entry((
                            okuma.upos.as_str().to_string(),
                            la.derived_pos().as_str().to_string(),
                        ))
                        .or_default() += 1;
                }
                if !mevcut_ok {
                    s.mevcut_celisme += 1;
                }
                if !kaba_ok {
                    s.kaba_celisme += 1;
                    match (upos_gold_ok, lemma_kaba_gold) {
                        (true, false) => s.kaba_celisme_upos_dogru += 1,
                        (false, true) => s.kaba_celisme_lemma_dogru += 1,
                        (true, true) => s.kaba_celisme_ikisi_dogru += 1,
                        (false, false) => s.kaba_celisme_ikisi_yanlis += 1,
                    }
                    *s.kaba_ciftler
                        .entry((
                            okuma.upos.as_str().to_string(),
                            la.derived_pos().as_str().to_string(),
                        ))
                        .or_default() += 1;
                }
            }
        }
        s.yazdir(yol);
        mikro.ekle(&s);
    }
    mikro.yazdir("MIKRO");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert!(
        args.len() >= 2,
        "kullanım: m1b_dev_olc <lemma|strict-full|oracle|upos-celisme> ..."
    );
    match args[1].as_str() {
        "lemma" => cmd_lemma(&args),
        "strict-full" => cmd_strict_full(&args),
        "oracle" => cmd_oracle(&args),
        "upos-celisme" => cmd_upos_celisme(&args),
        other => panic!("bilinmeyen alt komut: {other}"),
    }
}
