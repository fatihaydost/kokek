//! Ticket #04 (`tk3a-oneshot`) tek-atış mühürlü test değerlendirme ikilisi.
//!
//! Yalnız kamusal `kokek_core` (`features = ["ud"]`, `train-hooks` YOK) API'sini kullanır:
//! - `trmor`: TrMor2018 `<DOC>` test cümleleri (kök + tam analiz) için
//!   `default-strict`, `default-flex`, `ud-full-strict`, `ud-full-flex`,
//!   `ud-pool1-strict`, `ud-pool1-flex`, `ud-pool2-strict`, `ud-pool2-flex` kipleri.
//! - `ud`: UD 2.18 CoNLL-U test dosyası üzerinde kamusal `Analyzer::disambiguate_full`
//!   (ve kıyas modelleri için `--lemma-kkm1 <yol> --pool2`, isteğe bağlı `--flex` / `--zs-flex`)
//!   ile Lemma, `Reading.upos`, `Reading.lemma` kaba POS ve Şema A / Şema B üçlüsü.
//! - `tweets`: `#Turki$hTweets` üzerinde kamusal `Analyzer::restore_diacritics`
//!   (ve isteğe bağlı ayrı etiketli `--ud-lemma-kkm1 <yol>` tanılama satırı).

use std::fs::{self, File};
use std::io::{BufWriter, Write};

use kokek_core::disambig::{Cumle, LEMMA_SCHEMA_HASH, ModelKind, QuantizedModel, ozellikler_lemma};
use kokek_core::lexicon::{CompiledLexicon, LexiconView};
use kokek_core::phonology as ses;
use kokek_core::{Analysis, AnalysisMode, Analyzer, FlexiblePolicy, Pos, PronounKind, UposTag};
use kokek_train::ud_feats_sema::{
    FeatsMap, GozetimSemasi, aday_upos_feats_uyumu, dogru_kok_str, harf_mi, norm, normalize_feats,
    parse_feats, upos_uyumlu_kaba, upos_uyumlu_siki_derived,
};

const DELTA_ASCII: f32 = FlexiblePolicy::DEFAULT.delta;

fn pos_kanonik(pos: Pos) -> &'static str {
    match pos {
        Pos::Noun => "Noun",
        Pos::ProperNoun => "ProperNoun",
        Pos::Abbreviation => "Abbreviation",
        Pos::Pronoun(PronounKind::Personal) => "Pronoun:Personal",
        Pos::Pronoun(PronounKind::Demonstrative) => "Pronoun:Demonstrative",
        Pos::Pronoun(PronounKind::Quantifier) => "Pronoun:Quantifier",
        Pos::Pronoun(PronounKind::Question) => "Pronoun:Question",
        Pos::Pronoun(PronounKind::Reflexive) => "Pronoun:Reflexive",
        Pos::Pronoun(PronounKind::Other) => "Pronoun:Other",
        Pos::Verb => "Verb",
        Pos::Adjective => "Adjective",
        Pos::Numeral => "Numeral",
        Pos::Adverb => "Adverb",
        Pos::Postposition => "Postposition",
        Pos::Question => "Question",
        Pos::Conjunction => "Conjunction",
        Pos::Interjection => "Interjection",
        Pos::Determiner => "Determiner",
        Pos::Duplicator => "Duplicator",
    }
}

fn analiz_bicimle(a: &Analysis) -> String {
    let mut s = String::with_capacity(a.root.len() + 32);
    s.push_str(&a.root);
    s.push('|');
    s.push_str(pos_kanonik(a.pos));
    s.push('|');
    for (i, m) in a.morphemes.iter().enumerate() {
        if i > 0 {
            s.push('+');
        }
        s.push_str(m.id.as_str());
    }
    s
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

/// Kamusal `CompiledLexicon` + `LexiconView` üzerinden ASCII/esnek kelime + `Analysis` için
/// Türkçe yüzey biçimini yeniden kurar (`kokek_core::normalize::analiz_yuzeyi` eşleniği).
fn analiz_yuzeyi(lex: LexiconView<'_>, kelime: &str, a: &Analysis) -> String {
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
                Some(true) => ilk_unlu == Some(true),
                Some(false) => ilk_unlu != Some(true),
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

fn cogunluk_yuzeyi(yuzeyler: &[String], adaylar: &[Analysis], kelime: &str) -> String {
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

/// `lemma.kkm1` + `ozellikler_lemma` ile tek geçişli açgözlü seçim (sadeleştirilmiş `+Flex` ile uyumlu).
fn zs_sec(
    model: &QuantizedModel,
    yuzeyler: &[String],
    havuz: &[Vec<Analysis>],
    aday_yuzey: &[Vec<String>],
    onarildi: &[bool],
    ek: &[Vec<f32>],
) -> Vec<Option<usize>> {
    let ortak: Vec<&str> = yuzeyler.iter().map(String::as_str).collect();
    let mut cu = Cumle::new(&ortak);
    cu.turleri_kur(havuz);
    let mut secim: Vec<Option<usize>> = Vec::with_capacity(havuz.len());
    let mut f = Vec::new();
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
            let s = if onarildi[i] && aday_yuzey[i][k] != yuzeyler[i] {
                let mut yz = ortak.clone();
                yz[i] = aday_yuzey[i][k].as_str();
                let mut cu_k = Cumle::new(&yz);
                cu_k.turleri_kur(havuz);
                ozellikler_lemma(&cu_k, i, a, onceki, &mut f);
                model.skor(&f)
            } else {
                ozellikler_lemma(&cu, i, a, onceki, &mut f);
                model.skor(&f)
            } + ek[i][k];
            if en.is_none_or(|(_, e)| s > e) {
                en = Some((k, s));
            }
        }
        secim.push(en.map(|(k, _)| k));
    }
    secim
}

/// Kamusal `flex.disambiguate_detailed` esnek aday havuzu üzerinde tek geçişli `lemma.kkm1` seçimi.
/// `(havuz, secilen_dizinler, onarilmis_yuzeyler)` döner.
fn zs_esnek_havuz(
    strict: &Analyzer,
    flex: &Analyzer,
    lex: LexiconView<'_>,
    model: &QuantizedModel,
    w: &[&str],
) -> (Vec<Vec<Analysis>>, Vec<Option<usize>>, Vec<String>) {
    let turkce_harfli = w.iter().any(|x| x.chars().any(turkce_harf_mi));
    let havuz: Vec<Vec<Analysis>> = flex
        .disambiguate_detailed(w)
        .into_iter()
        .map(|(_, a)| a)
        .collect();
    let n = w.len();
    let mut onarildi = vec![false; n];
    let mut aday_yuzey: Vec<Vec<String>> = Vec::with_capacity(n);
    let mut ek: Vec<Vec<f32>> = Vec::with_capacity(n);
    let mut yuzeyler: Vec<String> = Vec::with_capacity(n);
    for i in 0..n {
        let normal = strict.analyze(w[i]);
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
    let secim = zs_sec(model, &yuzeyler, &havuz, &aday_yuzey, &onarildi, &ek);
    for i in 0..n {
        if let (true, Some(s)) = (onarildi[i], secim[i])
            && aday_yuzey[i][s] != yuzeyler[i]
        {
            yuzeyler[i] = aday_yuzey[i][s].clone();
        }
    }
    (havuz, secim, yuzeyler)
}

/// Kamusal `flex.disambiguate_detailed` üzerinden `secim.kkm1` ile onarılmış yüzeyleri çıkarır
/// (`--pool2 --flex` kıyas modelleri için).
fn esnek_onarilmis_yuzeyler(
    strict: &Analyzer,
    flex: &Analyzer,
    lex: LexiconView<'_>,
    w: &[&str],
) -> Vec<String> {
    let detay = flex.disambiguate_detailed(w);
    let mut yuzeyler = Vec::with_capacity(w.len());
    for (i, (sec, havuz)) in detay.into_iter().enumerate() {
        let normal = strict.analyze(w[i]);
        if havuz == normal {
            yuzeyler.push(w[i].to_string());
            continue;
        }
        if let Some(idx) = sec {
            let secilen = &havuz[idx];
            if !normal.is_empty() && normal.contains(secilen) {
                yuzeyler.push(w[i].to_string());
            } else {
                yuzeyler.push(analiz_yuzeyi(lex, w[i], secilen));
            }
        } else {
            yuzeyler.push(w[i].to_string());
        }
    }
    yuzeyler
}

/// Havuz 2 (`Analyzer::lemma_candidates`) ile `QuantizedModel` açgözlü UD lemma seçimi.
fn pool2_lemma_sec(
    strict: &Analyzer,
    model: &QuantizedModel,
    w: &[&str],
) -> (Vec<Option<Analysis>>, Vec<Vec<Analysis>>) {
    let ad: Vec<Vec<Analysis>> = w.iter().map(|x| strict.lemma_candidates(x)).collect();
    let mut cu = Cumle::new(w);
    cu.turleri_kur(&ad);
    let idx = model.sec_ile(&cu, &ad, ozellikler_lemma);
    let secilen = ad
        .iter()
        .zip(idx)
        .map(|(a, s)| s.map(|k| a[k].clone()))
        .collect();
    (secilen, ad)
}

/// Havuz 3 (`Analyzer::lemma_candidates_preserving_pos`) ile `QuantizedModel` açgözlü UD lemma seçimi.
fn pool3_lemma_sec(strict: &Analyzer, model: &QuantizedModel, w: &[&str]) -> Vec<Option<Analysis>> {
    let ad: Vec<Vec<Analysis>> = w
        .iter()
        .map(|x| strict.lemma_candidates_preserving_pos(x))
        .collect();
    let mut cu = Cumle::new(w);
    cu.turleri_kur(&ad);
    let idx = model.sec_ile(&cu, &ad, ozellikler_lemma);
    ad.into_iter()
        .zip(idx)
        .map(|(mut a, s)| s.map(|k| a.swap_remove(k)))
        .collect()
}

fn lemma_model_yukle(yol: &str) -> QuantizedModel {
    let bytes = fs::read(yol).expect("lemma.kkm1 okunamadı");
    QuantizedModel::from_vec(bytes, ModelKind::Lemma, LEMMA_SCHEMA_HASH)
        .expect("lemma.kkm1 doğrulanamadı")
}

fn analyzer_kur(mode: AnalysisMode, lemma_kkm1: Option<&str>) -> Analyzer {
    let mut b = Analyzer::builder().mode(mode);
    if let Some(yol) = lemma_kkm1 {
        let bytes = fs::read(yol).expect("lemma.kkm1 okunamadı");
        b = b
            .with_lemma_model_bytes(bytes)
            .expect("lemma.kkm1 geçersiz");
    }
    b.build().expect("Analyzer kurulamadı")
}

fn cumleleri_oku(yol: &str) -> Vec<Vec<String>> {
    let metin = fs::read_to_string(yol).expect("girdi TSV okunamadı");
    metin
        .lines()
        .map(|satir| {
            if satir.is_empty() {
                Vec::new()
            } else {
                satir.split('\t').map(String::from).collect()
            }
        })
        .collect()
}

fn cmd_trmor(args: &[String]) {
    assert!(
        args.len() >= 6,
        "kullanım: tek_atis_olc trmor <girdi.tsv> <cikti.tsv> --mode <kip> [--lemma-kkm1 <yol>]"
    );
    let girdi_yol = &args[2];
    let cikti_yol = &args[3];
    let mut kip: Option<&str> = None;
    let mut lemma_yol: Option<&str> = None;
    let mut i = 4usize;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" => {
                i += 1;
                kip = Some(args.get(i).expect("--mode değer bekliyor").as_str());
            }
            "--lemma-kkm1" => {
                i += 1;
                lemma_yol = Some(args.get(i).expect("--lemma-kkm1 yol bekliyor").as_str());
            }
            other => panic!("trmor: bilinmeyen argüman: {other}"),
        }
        i += 1;
    }
    let kip = kip.expect("--mode zorunlu");
    let cumleler = cumleleri_oku(girdi_yol);
    let lex = LexiconView::new(CompiledLexicon::embedded(), None);
    let strict = analyzer_kur(AnalysisMode::Strict, lemma_yol);
    let flex = analyzer_kur(AnalysisMode::Flexible, lemma_yol);

    let harici_lemma_model = matches!(
        kip,
        "ud-pool1-strict" | "ud-pool1-flex" | "ud-pool2-strict" | "ud-pool2-flex"
    )
    .then(|| lemma_model_yukle(lemma_yol.unwrap_or("crates/kokek-ud-data/data/lemma.kkm1")));

    let f = File::create(cikti_yol).expect("çıktı TSV oluşturulamadı");
    let mut yaz = BufWriter::new(f);

    for cum in &cumleler {
        let w: Vec<&str> = cum.iter().map(String::as_str).collect();
        let (secilen, havuz): (Vec<Option<Analysis>>, Vec<Vec<Analysis>>) = match kip {
            "default-strict" => {
                let ad: Vec<Vec<Analysis>> = w.iter().map(|x| strict.analyze(x)).collect();
                let s = strict.disambiguate(&w);
                (s, ad)
            }
            "default-flex" => {
                let detay = flex.disambiguate_detailed(&w);
                let mut s = Vec::with_capacity(detay.len());
                let mut ad = Vec::with_capacity(detay.len());
                for (idx, pool) in detay {
                    s.push(idx.map(|k| pool[k].clone()));
                    ad.push(pool);
                }
                (s, ad)
            }
            "ud-full-strict" => {
                let ad: Vec<Vec<Analysis>> = w.iter().map(|x| strict.analyze(x)).collect();
                let s = strict
                    .disambiguate_full(&w)
                    .into_iter()
                    .map(|r| r.lemma)
                    .collect();
                (s, ad)
            }
            "ud-full-flex" => {
                let ad: Vec<Vec<Analysis>> = flex
                    .disambiguate_detailed(&w)
                    .into_iter()
                    .map(|(_, a)| a)
                    .collect();
                let s = flex
                    .disambiguate_full(&w)
                    .into_iter()
                    .map(|r| r.lemma)
                    .collect();
                (s, ad)
            }
            "ud-pool1-strict" => {
                let m = harici_lemma_model.as_ref().expect("lemma modeli");
                let ad: Vec<Vec<Analysis>> = w.iter().map(|x| strict.analyze(x)).collect();
                let mut cu = Cumle::new(&w);
                cu.turleri_kur(&ad);
                let idx = m.sec_ile(&cu, &ad, ozellikler_lemma);
                let s = ad
                    .iter()
                    .zip(idx)
                    .map(|(a, k)| k.map(|j| a[j].clone()))
                    .collect();
                (s, ad)
            }
            "ud-pool1-flex" => {
                let m = harici_lemma_model.as_ref().expect("lemma modeli");
                let (ad, idx, _) = zs_esnek_havuz(&strict, &flex, lex, m, &w);
                let s = ad
                    .iter()
                    .zip(idx)
                    .map(|(a, k)| k.map(|j| a[j].clone()))
                    .collect();
                (s, ad)
            }
            "ud-pool2-strict" => {
                let m = harici_lemma_model.as_ref().expect("lemma modeli");
                let (s, _) = pool2_lemma_sec(&strict, m, &w);
                let ad: Vec<Vec<Analysis>> = w.iter().map(|x| strict.analyze(x)).collect();
                (s, ad)
            }
            "ud-pool2-flex" => {
                let m = harici_lemma_model.as_ref().expect("lemma modeli");
                let (ad, _, yuzeyler) = zs_esnek_havuz(&strict, &flex, lex, m, &w);
                let y_refs: Vec<&str> = yuzeyler.iter().map(String::as_str).collect();
                let (s, _) = pool2_lemma_sec(&strict, m, &y_refs);
                (s, ad)
            }
            other => panic!("bilinmeyen trmor kipi: {other}"),
        };

        for (ti, (sec, adaylar)) in secilen.iter().zip(&havuz).enumerate() {
            if ti > 0 {
                yaz.write_all(b"\t").expect("yazma hatası");
            }
            if let Some(a) = sec {
                yaz.write_all(analiz_bicimle(a).as_bytes())
                    .expect("yazma hatası");
            }
            yaz.write_all(b"##").expect("yazma hatası");
            for (ai, ad) in adaylar.iter().enumerate() {
                if ai > 0 {
                    yaz.write_all(b";").expect("yazma hatası");
                }
                yaz.write_all(analiz_bicimle(ad).as_bytes())
                    .expect("yazma hatası");
            }
        }
        yaz.write_all(b"\n").expect("yazma hatası");
    }
    yaz.flush().expect("flush hatası");
}

struct UdTok {
    surface: String,
    upos: Option<UposTag>,
    altin_alpha: Option<UdAlphaGold>,
}

struct UdAlphaGold {
    lemma_norm: String,
    is_under: bool,
    is_mwt: bool,
    feats_raw: FeatsMap,
}

struct HamConlluTok {
    orig_w: String,
    lemma: Option<String>,
    upos: Option<String>,
    feats: Option<String>,
    mwt_id: Option<usize>,
}

fn conllu_oku_test(yol: &str) -> Vec<Vec<UdTok>> {
    let metin = fs::read_to_string(yol).expect("CoNLL-U dosyası okunamadı");
    let mut cumleler: Vec<Vec<UdTok>> = Vec::new();
    let mut raw_cumle: Vec<HamConlluTok> = Vec::new();
    let mut atla_son = 0usize;

    let flush_cumle = |raw: &mut Vec<HamConlluTok>, out: &mut Vec<Vec<UdTok>>| {
        if raw.is_empty() {
            return;
        }
        let mut toklar = Vec::with_capacity(raw.len());
        for item in raw.drain(..) {
            let temiz_w: String = item.orig_w.split_whitespace().collect();
            let surface = if temiz_w.is_empty() {
                "_".to_string()
            } else {
                temiz_w
            };
            let upos = item.upos.as_deref().and_then(UposTag::parse);
            let altin_alpha = if harf_mi(&item.orig_w) {
                let lem_raw = item.lemma.unwrap_or_default();
                let is_under = lem_raw.is_empty() || lem_raw == "_";
                let lem_norm = norm(&lem_raw);
                if lem_norm.is_empty() {
                    None
                } else {
                    Some(UdAlphaGold {
                        lemma_norm: lem_norm,
                        is_under,
                        is_mwt: item.mwt_id.is_some(),
                        feats_raw: parse_feats(item.feats.as_deref().unwrap_or("_")),
                    })
                }
            } else {
                None
            };
            toklar.push(UdTok {
                surface,
                upos,
                altin_alpha,
            });
        }
        out.push(toklar);
    };

    for satir in metin.lines().chain(std::iter::once("")) {
        if satir.is_empty() {
            flush_cumle(&mut raw_cumle, &mut cumleler);
            atla_son = 0;
            continue;
        }
        if satir.starts_with('#') {
            continue;
        }
        let p: Vec<&str> = satir.split('\t').collect();
        if p.len() < 6 {
            continue;
        }
        if let Some((x, y)) = p[0].split_once('-') {
            let a: usize = x.parse().expect("MWT başlangıç");
            let b: usize = y.parse().expect("MWT bitiş");
            atla_son = b;
            raw_cumle.push(HamConlluTok {
                orig_w: p[1].to_string(),
                lemma: None,
                upos: None,
                feats: None,
                mwt_id: Some(a),
            });
            continue;
        }
        if p[0].contains('.') {
            continue;
        }
        let Ok(no) = p[0].parse::<usize>() else {
            continue;
        };
        if let Some(son) = raw_cumle.last_mut()
            && son.lemma.is_none()
            && son.mwt_id == Some(no)
        {
            son.lemma = Some(p[2].to_string());
            son.upos = Some(p[3].to_string());
            son.feats = Some(p[5].to_string());
            continue;
        }
        if no <= atla_son {
            continue;
        }
        raw_cumle.push(HamConlluTok {
            orig_w: p[1].to_string(),
            lemma: Some(p[2].to_string()),
            upos: Some(p[3].to_string()),
            feats: Some(p[5].to_string()),
            mwt_id: None,
        });
    }
    cumleler
}

fn vec_u8_json(v: &[u8]) -> String {
    let mut s = String::with_capacity(v.len() * 2 + 2);
    s.push('[');
    for (i, &x) in v.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push(if x == 0 { '0' } else { '1' });
    }
    s.push(']');
    s
}

fn vec_usize_json(v: &[usize]) -> String {
    let mut s = String::with_capacity(v.len() * 5 + 2);
    s.push('[');
    for (i, &x) in v.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&x.to_string());
    }
    s.push(']');
    s
}

fn cmd_ud(args: &[String]) {
    assert!(
        args.len() >= 4,
        "kullanım: tek_atis_olc ud <conllu_yol> <cikti.json> [--lemma-kkm1 <yol>] [--pool2] [--surface-tsv <yol>] [--flex] [--zs-flex]"
    );
    let conllu_yol = &args[2];
    let cikti_yol = &args[3];
    let mut lemma_yol: Option<&str> = None;
    let mut pool2 = false;
    let mut surface_tsv: Option<&str> = None;
    let mut flex_mod = false;
    let mut zs_flex = false;
    let mut i = 4usize;
    while i < args.len() {
        match args[i].as_str() {
            "--lemma-kkm1" => {
                i += 1;
                lemma_yol = Some(args.get(i).expect("--lemma-kkm1 yol bekliyor").as_str());
            }
            "--pool2" => pool2 = true,
            "--surface-tsv" => {
                i += 1;
                surface_tsv = Some(args.get(i).expect("--surface-tsv yol bekliyor").as_str());
            }
            "--flex" => flex_mod = true,
            "--zs-flex" => zs_flex = true,
            other => panic!("ud: bilinmeyen argüman: {other}"),
        }
        i += 1;
    }

    let cumleler = conllu_oku_test(conllu_yol);
    let ozel_yuzeyler: Option<Vec<Vec<String>>> = surface_tsv.map(cumleleri_oku);
    if let Some(ref yz) = ozel_yuzeyler {
        assert_eq!(
            yz.len(),
            cumleler.len(),
            "surface-tsv cümle sayısı CoNLL-U ile uyuşmuyor"
        );
    }

    let strict = analyzer_kur(AnalysisMode::Strict, lemma_yol);
    let flex = analyzer_kur(AnalysisMode::Flexible, lemma_yol);
    let active = if flex_mod { &flex } else { &strict };
    let lex = LexiconView::new(CompiledLexicon::embedded(), None);
    let harici_model = (pool2 || zs_flex)
        .then(|| lemma_model_yukle(lemma_yol.unwrap_or("crates/kokek-ud-data/data/lemma.kkm1")));

    let mut upos_cid: Vec<usize> = Vec::new();
    let mut v_reading_upos: Vec<u8> = Vec::new();

    let mut alpha_cid: Vec<usize> = Vec::new();
    let mut alpha_is_mwt: Vec<u8> = Vec::new();
    let mut alpha_is_under: Vec<u8> = Vec::new();
    let mut v_lemma: Vec<u8> = Vec::new();
    let mut v_lemma_exact: Vec<u8> = Vec::new();
    let mut v_default_root: Vec<u8> = Vec::new();
    let mut v_reading_upos_alpha: Vec<u8> = Vec::new();
    let mut v_lemma_pos_kaba: Vec<u8> = Vec::new();
    let mut v_lemma_pos_siki: Vec<u8> = Vec::new();
    let mut v_feats_a: Vec<u8> = Vec::new();
    let mut v_feats_b: Vec<u8> = Vec::new();
    let mut v_feats_a_le1: Vec<u8> = Vec::new();
    let mut v_lemma_none: Vec<u8> = Vec::new();
    let mut v_conflict_kaba: Vec<u8> = Vec::new();
    let mut v_conflict_siki: Vec<u8> = Vec::new();
    let mut v_triple_a_lemma_pos: Vec<u8> = Vec::new();
    let mut v_triple_a_reading_upos: Vec<u8> = Vec::new();
    let mut v_triple_b_lemma_pos: Vec<u8> = Vec::new();
    let mut v_triple_b_reading_upos: Vec<u8> = Vec::new();
    let mut v_lemma_upos_lemma_pos: Vec<u8> = Vec::new();
    let mut v_lemma_upos_reading_upos: Vec<u8> = Vec::new();

    for (ci, cum) in cumleler.iter().enumerate() {
        let w: Vec<&str> = match &ozel_yuzeyler {
            Some(yz) => {
                assert_eq!(yz[ci].len(), cum.len(), "cümle {ci} token sayısı uyumsuz");
                yz[ci].iter().map(String::as_str).collect()
            }
            None => cum.iter().map(|t| t.surface.as_str()).collect(),
        };

        let okumalar = active.disambiguate_full(&w);
        let def_kokler = active.disambiguate(&w);

        let ozel_lemmalar: Option<Vec<Option<Analysis>>> = if zs_flex {
            let m = harici_model.as_ref().expect("lemma modeli");
            let (_, _, yuzeyler) = zs_esnek_havuz(&strict, &flex, lex, m, &w);
            let y_refs: Vec<&str> = yuzeyler.iter().map(String::as_str).collect();
            if pool2 {
                Some(pool2_lemma_sec(&strict, m, &y_refs).0)
            } else {
                Some(pool3_lemma_sec(&strict, m, &y_refs))
            }
        } else if pool2 {
            let m = harici_model.as_ref().expect("lemma modeli");
            if flex_mod {
                let yuzeyler = esnek_onarilmis_yuzeyler(&strict, &flex, lex, &w);
                let y_refs: Vec<&str> = yuzeyler.iter().map(String::as_str).collect();
                Some(pool2_lemma_sec(&strict, m, &y_refs).0)
            } else {
                Some(pool2_lemma_sec(&strict, m, &w).0)
            }
        } else {
            None
        };

        for (ti, tok) in cum.iter().enumerate() {
            let okuma = &okumalar[ti];
            let upos_ok = Some(okuma.upos) == tok.upos;
            upos_cid.push(ci);
            v_reading_upos.push(u8::from(upos_ok));

            let Some(g) = &tok.altin_alpha else {
                continue;
            };
            alpha_cid.push(ci);
            alpha_is_mwt.push(u8::from(g.is_mwt));
            alpha_is_under.push(u8::from(g.is_under));
            v_reading_upos_alpha.push(u8::from(upos_ok));

            let def_ok = def_kokler[ti]
                .as_ref()
                .is_some_and(|a| dogru_kok_str(&a.root, &g.lemma_norm));
            v_default_root.push(u8::from(def_ok));

            let la_opt = match &ozel_lemmalar {
                Some(v) => v[ti].as_ref(),
                None => okuma.lemma.as_ref(),
            };

            if let Some(la) = la_opt {
                let lem_ok = dogru_kok_str(&la.root, &g.lemma_norm);
                let lem_exact = norm(&la.root) == g.lemma_norm;
                let uf = la.to_ud_feats();
                let lpos_kaba = upos_uyumlu_kaba(la, &uf, tok.upos);
                let lpos_siki = upos_uyumlu_siki_derived(la, tok.upos);

                let gold_a = normalize_feats(&g.feats_raw, GozetimSemasi::SemaA);
                let gold_b = normalize_feats(&g.feats_raw, GozetimSemasi::SemaB);
                let (ua, da) = aday_upos_feats_uyumu(la, tok.upos, &gold_a, GozetimSemasi::SemaA);
                let (ub, db) = aday_upos_feats_uyumu(la, tok.upos, &gold_b, GozetimSemasi::SemaB);

                let conf_kaba = !upos_uyumlu_kaba(la, &uf, Some(okuma.upos));
                let conf_siki = !upos_uyumlu_siki_derived(la, Some(okuma.upos));

                v_lemma.push(u8::from(lem_ok));
                v_lemma_exact.push(u8::from(lem_exact));
                v_lemma_pos_kaba.push(u8::from(lpos_kaba));
                v_lemma_pos_siki.push(u8::from(lpos_siki));
                v_feats_a.push(u8::from(da == 0));
                v_feats_b.push(u8::from(db == 0));
                v_feats_a_le1.push(u8::from(da <= 1));
                v_lemma_none.push(0);
                v_conflict_kaba.push(u8::from(conf_kaba));
                v_conflict_siki.push(u8::from(conf_siki));

                v_triple_a_lemma_pos.push(u8::from(lem_ok && ua && da == 0));
                v_triple_a_reading_upos.push(u8::from(lem_ok && upos_ok && da == 0));
                v_triple_b_lemma_pos.push(u8::from(lem_ok && ub && db == 0));
                v_triple_b_reading_upos.push(u8::from(lem_ok && upos_ok && db == 0));
                v_lemma_upos_lemma_pos.push(u8::from(lem_ok && lpos_kaba));
                v_lemma_upos_reading_upos.push(u8::from(lem_ok && upos_ok));
            } else {
                v_lemma.push(0);
                v_lemma_exact.push(0);
                v_lemma_pos_kaba.push(0);
                v_lemma_pos_siki.push(0);
                v_feats_a.push(0);
                v_feats_b.push(0);
                v_feats_a_le1.push(0);
                v_lemma_none.push(1);
                v_conflict_kaba.push(1);
                v_conflict_siki.push(1);
                v_triple_a_lemma_pos.push(0);
                v_triple_a_reading_upos.push(0);
                v_triple_b_lemma_pos.push(0);
                v_triple_b_reading_upos.push(0);
                v_lemma_upos_lemma_pos.push(0);
                v_lemma_upos_reading_upos.push(0);
            }
        }
    }

    let json = format!(
        concat!(
            "{{\n",
            "  \"n_upos\": {},\n",
            "  \"n_alpha\": {},\n",
            "  \"upos_cid\": {},\n",
            "  \"v_reading_upos\": {},\n",
            "  \"alpha_cid\": {},\n",
            "  \"alpha_is_mwt\": {},\n",
            "  \"alpha_is_under\": {},\n",
            "  \"v_lemma\": {},\n",
            "  \"v_lemma_exact\": {},\n",
            "  \"v_default_root\": {},\n",
            "  \"v_reading_upos_alpha\": {},\n",
            "  \"v_lemma_pos_kaba\": {},\n",
            "  \"v_lemma_pos_siki\": {},\n",
            "  \"v_feats_a\": {},\n",
            "  \"v_feats_b\": {},\n",
            "  \"v_feats_a_le1\": {},\n",
            "  \"v_lemma_none\": {},\n",
            "  \"v_conflict_kaba\": {},\n",
            "  \"v_conflict_siki\": {},\n",
            "  \"v_triple_a_lemma_pos\": {},\n",
            "  \"v_triple_a_reading_upos\": {},\n",
            "  \"v_triple_b_lemma_pos\": {},\n",
            "  \"v_triple_b_reading_upos\": {},\n",
            "  \"v_lemma_upos_lemma_pos\": {},\n",
            "  \"v_lemma_upos_reading_upos\": {}\n",
            "}}\n"
        ),
        v_reading_upos.len(),
        v_lemma.len(),
        vec_usize_json(&upos_cid),
        vec_u8_json(&v_reading_upos),
        vec_usize_json(&alpha_cid),
        vec_u8_json(&alpha_is_mwt),
        vec_u8_json(&alpha_is_under),
        vec_u8_json(&v_lemma),
        vec_u8_json(&v_lemma_exact),
        vec_u8_json(&v_default_root),
        vec_u8_json(&v_reading_upos_alpha),
        vec_u8_json(&v_lemma_pos_kaba),
        vec_u8_json(&v_lemma_pos_siki),
        vec_u8_json(&v_feats_a),
        vec_u8_json(&v_feats_b),
        vec_u8_json(&v_feats_a_le1),
        vec_u8_json(&v_lemma_none),
        vec_u8_json(&v_conflict_kaba),
        vec_u8_json(&v_conflict_siki),
        vec_u8_json(&v_triple_a_lemma_pos),
        vec_u8_json(&v_triple_a_reading_upos),
        vec_u8_json(&v_triple_b_lemma_pos),
        vec_u8_json(&v_triple_b_reading_upos),
        vec_u8_json(&v_lemma_upos_lemma_pos),
        vec_u8_json(&v_lemma_upos_reading_upos),
    );
    fs::write(cikti_yol, json).expect("UD JSON yazılamadı");
}

fn cmd_tweets(args: &[String]) {
    assert!(
        args.len() >= 4,
        "kullanım: tek_atis_olc tweets <girdi.tsv> <cikti.tsv> [--ud-lemma-kkm1 <yol>]"
    );
    let girdi_yol = &args[2];
    let cikti_yol = &args[3];
    let mut ud_lemma_yol: Option<&str> = None;
    let mut i = 4usize;
    while i < args.len() {
        match args[i].as_str() {
            "--ud-lemma-kkm1" => {
                i += 1;
                ud_lemma_yol = Some(args.get(i).expect("--ud-lemma-kkm1 yol bekliyor").as_str());
            }
            other => panic!("tweets: bilinmeyen argüman: {other}"),
        }
        i += 1;
    }

    let tweetler = cumleleri_oku(girdi_yol);
    let c = Analyzer::new();
    let flex = Analyzer::builder()
        .mode(AnalysisMode::Flexible)
        .build()
        .expect("Flexible Analyzer");
    let lex = LexiconView::new(CompiledLexicon::embedded(), None);
    let ud_model = ud_lemma_yol.map(lemma_model_yukle);

    let f = File::create(cikti_yol).expect("tweets çıktı TSV oluşturulamadı");
    let mut yaz = BufWriter::new(f);
    let mut uyumsuz = 0usize;

    for toklar in &tweetler {
        let satir_out: Vec<String> = if let Some(ref m) = ud_model {
            let refs: Vec<&str> = toklar.iter().map(String::as_str).collect();
            let (_, _, yuzeyler) = zs_esnek_havuz(&c, &flex, lex, m, &refs);
            yuzeyler
        } else {
            let metin = toklar.join(" ");
            let onar = c.restore_diacritics(&metin);
            let parcalar: Vec<String> = onar.split_whitespace().map(String::from).collect();
            if parcalar.len() == toklar.len() {
                parcalar
            } else {
                uyumsuz += 1;
                toklar.iter().map(|w| c.restore_diacritics(w)).collect()
            }
        };
        for (ti, tok) in satir_out.iter().enumerate() {
            if ti > 0 {
                yaz.write_all(b"\t").expect("yazma hatası");
            }
            yaz.write_all(tok.as_bytes()).expect("yazma hatası");
        }
        yaz.write_all(b"\n").expect("yazma hatası");
    }
    yaz.flush().expect("flush hatası");
    eprintln!("uyumsuz_tweet={uyumsuz}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert!(
        args.len() >= 2,
        "kullanım: tek_atis_olc <trmor|ud|tweets> ..."
    );
    match args[1].as_str() {
        "trmor" => cmd_trmor(&args),
        "ud" => cmd_ud(&args),
        "tweets" => cmd_tweets(&args),
        other => panic!("bilinmeyen alt komut: {other}"),
    }
}
