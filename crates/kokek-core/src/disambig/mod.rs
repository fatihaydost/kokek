//! Belirsizlik giderme: cümledeki her kelimenin adaylarından birini seçer.
//!
//! Ortalamalı perceptron (Zemberek'in yaklaşımı): aday, kendi kök/tür/ek özellikleri, kelimenin
//! kendisi, komşu kelimeler, cümledeki kişi/tamlayan ipuçları ve soldaki seçilmiş çözümlemeyle
//! puanlanır; Exact Viterbi dizi çözümlemesi ile seçilir.

pub mod context;
#[allow(dead_code)]
pub mod features;
pub mod kkm1;
pub mod model;
#[cfg(feature = "train-hooks")]
pub mod train;
pub mod viterbi;

pub use context::Cumle;
pub use features::{
    ANALYSIS_SCHEMA_DESC_V2, ANALYSIS_SCHEMA_DESC_V3, ANALYSIS_SCHEMA_HASH_V3, FeatureSchema,
    OzellikFn, UPOS, compact_ud_feats, ozellikler, ozellikler_lemma, tur_adi, upos_anahtar,
    upos_ozellikleri, upos_ozellikleri_emisyon, upos_ozellikleri_gecis1, upos_ozellikleri_gecis2,
    yuzey_w_w3,
};
#[doc(hidden)]
pub use features::{
    UposCumleOzeti, upos_ozellikleri_emisyon_v2, upos_ozellikleri_gecis1_v2,
    upos_ozellikleri_gecis2_v2, upos_ozellikleri_v2,
};
pub use kkm1::{
    ANALYSIS_SCHEMA_HASH, ANALYSIS_SCHEMA_HASH_V2, Kkm1Header, Kkm1ScalarReader, Kkm1UposReader,
    Kkm1UposSubheader, LEMMA_SCHEMA_HASH, ModelKind, QuantType, QuantizedModel, QuantizedUposModel,
    UPOS_SCHEMA_HASH, UPOS_SCHEMA_HASH_V1,
};
pub use model::{Model, UposModel};
#[cfg(feature = "train-hooks")]
pub use train::{
    Egitici, V3AdayOzeti, ozellikler_ablasyon, ozellikler_j7_aday, v3_gecis_anahtarlar,
    v3_tekli_anahtarlar,
};
pub use viterbi::UPOS_VITERBI_BEAM;

pub(crate) use kkm1::ModelSource;
#[cfg(feature = "ud")]
pub(crate) use kkm1::UposModelSource;
pub(crate) use model::{secim_modeli, try_embedded_secim};

#[cfg(test)]
mod testler {
    use crate::Analyzer;
    use crate::automaton::Analysis;
    use crate::types::Pos;
    #[cfg(feature = "ud")]
    use crate::types::UposTag;

    fn ek_dizisi(a: &Analysis) -> Vec<&'static str> {
        a.morphemes.iter().map(|e| e.id.as_str()).collect()
    }

    #[test]
    fn ayni_koklu_ek_ve_baglam_secimi() {
        let c = Analyzer::new();

        let s = c.disambiguate(&["Ali", "kitabını", "aldı", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.root, "kitap");
        assert_eq!(a.pos, Pos::Noun);
        assert_eq!(ek_dizisi(a), vec!["P3sg", "Acc"]);

        let s = c.disambiguate(&["Sen", "kitabını", "aldın", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.root, "kitap");
        assert_eq!(a.pos, Pos::Noun);
        assert_eq!(ek_dizisi(a), vec!["P2sg", "Acc"]);

        let s = c.disambiguate(&["Senin", "kitabını", "okudum", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.root, "kitap");
        assert_eq!(ek_dizisi(a), vec!["P2sg", "Acc"]);

        let s = c.disambiguate(&["Çocuk", "evine", "gitti", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.root, "ev");
        assert_eq!(a.pos, Pos::Noun);
        assert_eq!(ek_dizisi(a), vec!["P3sg", "Dat"]);

        let s = c.disambiguate(&["Senin", "evine", "gittin", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.root, "ev");
        assert_eq!(ek_dizisi(a), vec!["P2sg", "Dat"]);

        let s = c.disambiguate(&["Kitapları", "okuyamadım", "."]);
        let a = s[0].as_ref().unwrap();
        assert_eq!(a.root, "kitap");
        assert_eq!(a.pos, Pos::Noun);
        assert_eq!(ek_dizisi(a), vec!["A3pl", "Acc"]);

        let s = c.disambiguate(&["Ders", "kitapları", "masada", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.root, "kitap");
        assert_eq!(ek_dizisi(a), vec!["A3pl", "P3sg"]);

        let s = c.disambiguate(&["Sen", "devlet", "kurallarına", "uymalısın", "."]);
        let a = s[2].as_ref().unwrap();
        assert_eq!(a.root, "kural");
        assert_eq!(ek_dizisi(a), vec!["A3pl", "P3sg", "Dat"]);

        let s = c.disambiguate(&["Sen", "Ali'nin", "kitabını", "aldın", "."]);
        let a = s[2].as_ref().unwrap();
        assert_eq!(a.root, "kitap");
        assert_eq!(ek_dizisi(a), vec!["P3sg", "Acc"]);

        let s = c.disambiguate(&["Yüzü", "güldü", "."]);
        let a = s[0].as_ref().unwrap();
        assert_eq!(a.root, "yüz");
        assert_eq!(a.pos, Pos::Noun);
        assert_eq!(ek_dizisi(a), vec!["P3sg"]);

        let s = c.disambiguate(&["Kazı", "başladı", "."]);
        let a = s[0].as_ref().unwrap();
        assert_eq!(a.root, "kazı");
        assert_eq!(a.pos, Pos::Noun);
        assert!(a.morphemes.is_empty());

        let s = c.disambiguate(&["Gelen", "adam", "gelecek", "hafta", "gidecek", "."]);
        assert_eq!(ek_dizisi(s[0].as_ref().unwrap()), vec!["PresPart"]);
        assert_eq!(ek_dizisi(s[2].as_ref().unwrap()), vec!["FutPart"]);
        assert_eq!(ek_dizisi(s[4].as_ref().unwrap()), vec!["Fut"]);

        let s = c.disambiguate(&["Eskimiş", "ayakkabıyı", "attı", "."]);
        assert_eq!(s[0].as_ref().unwrap().root, "eski");

        let s = c.disambiguate(&["Önemli", "bir", "karar", "aldı", "."]);
        let a = s[0].as_ref().unwrap();
        assert_eq!(a.root, "önem");
        assert_eq!(a.derived_pos(), Pos::Adjective);
    }

    #[cfg(feature = "ud")]
    #[test]
    fn turemis_tur_upos_ve_lemma_kesimi() {
        let c = Analyzer::new();

        let u = c.disambiguate_upos(&[
            "Kısa",
            "vadeli",
            "anlaşma",
            "önemli",
            "satış",
            "sağladı",
            ".",
        ]);
        assert_eq!(u[1], UposTag::Adj);
        assert_eq!(u[2], UposTag::Noun);
        assert_eq!(u[3], UposTag::Adj);
        assert_eq!(u[4], UposTag::Noun);
        assert_eq!(u[5], UposTag::Verb);

        let u2 = c.disambiguate_upos(&["Evlenmek", "ve", "gitmeye", "başlamak", "istedi", "."]);
        assert_eq!(u2[0], UposTag::Verb);
        assert_eq!(u2[2], UposTag::Verb);
        assert_eq!(u2[3], UposTag::Verb);

        let l = c.disambiguate_lemma(&[
            "Mahkeme",
            "tarafından",
            "kapıları",
            "kapatmak",
            "kararlaştırıldı",
            ".",
        ]);
        assert_eq!(l[1].as_ref().unwrap().root, "tarafından");
        assert_eq!(l[3].as_ref().unwrap().root, "kapat");

        let l2 = c.disambiguate_lemma(&["Yapılan", "açıklama", "raporda", "belirtildi", "."]);
        // Sözlükleşmiş "açıklama" adı ("anlaşma" gibi) tam kök olarak korunur.
        assert_eq!(l2[1].as_ref().unwrap().root, "açıklama");
        assert_eq!(l2[2].as_ref().unwrap().root, "rapor");
        assert_eq!(l2[3].as_ref().unwrap().root, "belirt");

        // Sözlükleşmiş türev ad/sıfat lemmaları (vade+li, sat+ış) korunur.
        let l3 = c.disambiguate_lemma(&[
            "Kısa",
            "vadeli",
            "anlaşma",
            "önemli",
            "satış",
            "sağladı",
            ".",
        ]);
        assert_eq!(l3[1].as_ref().unwrap().root, "vadeli");
        assert_eq!(l3[2].as_ref().unwrap().root, "anlaşma");
        assert_eq!(l3[3].as_ref().unwrap().root, "önemli");
        assert_eq!(l3[4].as_ref().unwrap().root, "satış");
    }

    #[test]
    fn viterbi_hizli_ve_genel_esdegerligi() {
        let c = Analyzer::new();
        let m = super::secim_modeli();
        let cumleler: &[&[&str]] = &[
            &["Ali", "kitabını", "aldı", "."],
            &["Sen", "kitabını", "aldın", "."],
            &["Senin", "kitabını", "okudum", "."],
            &["Benim", "evimde", "kaldı", "."],
            &["Gelen", "adam", "gelecek", "hafta", "gidecek", "."],
            &["Yüzü", "güldü", ",", "kazı", "başladı", "."],
            &["Ders", "kitapları", "masada", "kaldı", "."],
            &[
                "Bakanlığın",
                "aldığı",
                "kararlar",
                "yarın",
                "yürürlüğe",
                "girecek",
                ".",
            ],
            &[
                "Bilinmeyenxyz",
                "kelimesinden",
                "sonra",
                "evine",
                "gittin",
                ".",
            ],
        ];
        for kelimeler in cumleler {
            let adaylar: Vec<Vec<Analysis>> = kelimeler.iter().map(|w| c.analyze(w)).collect();
            let cu = super::Cumle::new(kelimeler);
            let hizli = m.sec_viterbi(&cu, &adaylar);
            let genel = m.sec_viterbi_ile(&cu, &adaylar, super::ozellikler);
            assert_eq!(hizli, genel, "Viterbi eşdeğerliği bozuldu: {kelimeler:?}");
            assert!(
                cu.baglam.get().is_none(),
                "V3Pruned yolunda AdayBaglami kurulmamalı: {kelimeler:?}"
            );
        }
    }

    #[test]
    fn upos_ozellik_ayristirma_esitligi() {
        let c = Analyzer::new();
        let cumleler: &[&[&str]] = &[
            &["Ali", "kitabını", "aldı", "."],
            &["Evlenmek", "ve", "konuşmaya", "başlamak", "istedi", "."],
            &["Bilinmeyenxyz", "1923'te", "Ankara'ya", "gitti", "."],
        ];
        let mut tam = Vec::new();
        let mut em = Vec::new();
        let mut g1 = Vec::new();
        let mut g2 = Vec::new();
        let mut birlesik = Vec::new();

        for kelimeler in cumleler {
            let adaylar: Vec<Vec<Analysis>> = kelimeler.iter().map(|w| c.analyze(w)).collect();
            let mut cu = super::Cumle::new(kelimeler);
            cu.turleri_kur(&adaylar);
            let kok = c.disambiguate(kelimeler);
            for (i, a) in kok.iter().enumerate() {
                for &t1 in &[super::features::BAS, 1u64, 8, 16] {
                    for &t2 in &[super::features::BAS, 1u64, 12, 17] {
                        super::upos_ozellikleri(&cu, i, a.as_ref(), t1, t2, &mut tam);
                        super::upos_ozellikleri_emisyon(&cu, i, a.as_ref(), &mut em);
                        super::upos_ozellikleri_gecis1(&cu, i, a.as_ref(), t1, &mut g1);
                        super::upos_ozellikleri_gecis2(&cu, i, a.as_ref(), t1, t2, &mut g2);
                        birlesik.clear();
                        birlesik.extend_from_slice(&em);
                        birlesik.extend_from_slice(&g1);
                        birlesik.extend_from_slice(&g2);
                        tam.sort_unstable();
                        birlesik.sort_unstable();
                        assert_eq!(
                            tam, birlesik,
                            "upos_ozellikleri != emisyon ∪ gecis1 ∪ gecis2 (i={i}, t1={t1}, t2={t2})"
                        );
                    }
                }
            }
        }
    }

    #[cfg(feature = "ud")]
    #[test]
    fn upos_viterbi2_beam1_acgozlu_esdegerligi() {
        let c = Analyzer::new();
        let um = crate::ud::upos::upos_modeli();
        let cumleler: &[&[&str]] = &[
            &[
                "Kısa",
                "vadeli",
                "anlaşma",
                "önemli",
                "satış",
                "sağladı",
                ".",
            ],
            &["Evlenmek", "ve", "konuşmaya", "başlamak", "istedi", "."],
            &[
                "Bakanlığın",
                "aldığı",
                "kararlar",
                "yarın",
                "yürürlüğe",
                "girecek",
                ".",
            ],
        ];
        for kelimeler in cumleler {
            let lemma: Vec<Vec<Analysis>> =
                kelimeler.iter().map(|w| c.lemma_candidates(w)).collect();
            let mut cu = super::Cumle::new(kelimeler);
            cu.turleri_kur(&lemma);
            let kok = c.disambiguate(kelimeler);
            assert_eq!(
                um.sec_acgozlu(&cu, &kok),
                um.sec_viterbi2(&cu, &kok, 1),
                "beam=1 açgözlüyle birebir eşleşmeli: {kelimeler:?}"
            );
        }
    }

    #[test]
    fn upos_viterbi1_kaba_kuvvet_kesin_esitligi() {
        let c = Analyzer::new();
        let kelimeler: &[&str] = &["Ali", "eve", "gitti"];
        let adaylar: Vec<Vec<Analysis>> = kelimeler.iter().map(|w| c.analyze(w)).collect();
        let mut cu = super::Cumle::new(kelimeler);
        cu.turleri_kur(&adaylar);
        let kok = c.disambiguate(kelimeler);
        let oz = super::UposCumleOzeti::from_slices(&cu, &kok, None);

        // Deterministik sentetik ağırlık tablosu (v2 emisyon + 1. derece geçiş).
        let mut m = super::Model::default();
        let mut em = Vec::new();
        let mut g1 = Vec::new();
        for i in 0..kok.len() {
            super::upos_ozellikleri_emisyon_v2(&cu, &oz, i, &mut em);
            for (idx, &k) in em.iter().enumerate() {
                for y in 0..super::UPOS.len() {
                    let w = (((k.wrapping_add(y as u64 * 131 + idx as u64 * 17)) % 23) as f32
                        - 11.0)
                        * 0.125;
                    m.agirlik.insert(super::upos_anahtar(k, y), w);
                }
            }
            let t1_adaylar: Vec<u64> = if i == 0 {
                vec![super::features::BAS]
            } else {
                (1..=super::UPOS.len() as u64).collect()
            };
            for t1 in t1_adaylar {
                super::upos_ozellikleri_gecis1_v2(&cu, &oz, i, t1, &mut g1);
                for &k in &g1 {
                    for y in 0..super::UPOS.len() {
                        let w = (((k.wrapping_mul(31).wrapping_add(y as u64 * 73)) % 29) as f32
                            - 14.0)
                            * 0.25;
                        m.agirlik.insert(super::upos_anahtar(k, y), w);
                    }
                }
            }
        }
        let um = super::UposModel::modelden(&m);
        let vit = um.sec_viterbi1(&cu, &kok);

        // Kaba kuvvet: tüm 17^3 = 4913 diziyi tara ve kesin en yüksek puanlı yolu bul.
        let mut en_yol = [0usize; 3];
        let mut en_skor = f32::NEG_INFINITY;
        for y0 in 0..super::UPOS.len() {
            for y1 in 0..super::UPOS.len() {
                for y2 in 0..super::UPOS.len() {
                    let yol = [y0, y1, y2];
                    let mut toplam = 0.0f32;
                    for (i, &y) in yol.iter().enumerate() {
                        let t1 = if i == 0 {
                            super::features::BAS
                        } else {
                            yol[i - 1] as u64 + 1
                        };
                        super::upos_ozellikleri_emisyon_v2(&cu, &oz, i, &mut em);
                        super::upos_ozellikleri_gecis1_v2(&cu, &oz, i, t1, &mut g1);
                        for &k in em.iter().chain(g1.iter()) {
                            toplam += m
                                .agirlik
                                .get(&super::upos_anahtar(k, y))
                                .copied()
                                .unwrap_or(0.0);
                        }
                    }
                    if toplam > en_skor {
                        en_skor = toplam;
                        en_yol = yol;
                    }
                }
            }
        }
        assert_eq!(vit, en_yol.to_vec());
    }

    #[test]
    fn upos_v2_ozellik_ayristirma_esitligi() {
        let c = Analyzer::new();
        let cumleler: &[&[&str]] = &[
            &["Ali", "kitabını", "aldı", "."],
            &["Evlenmek", "ve", "konuşmaya", "başlamak", "istedi", "."],
            &["Bilinmeyenxyz", "1923'te", "Ankara'ya", "gitti", "."],
            &["Gel", "."],
        ];
        let mut tam = Vec::new();
        let mut em = Vec::new();
        let mut g1 = Vec::new();
        let mut g2 = Vec::new();
        let mut birlesik = Vec::new();

        for kelimeler in cumleler {
            let adaylar: Vec<Vec<Analysis>> =
                kelimeler.iter().map(|w| c.lemma_candidates(w)).collect();
            let mut cu = super::Cumle::new(kelimeler);
            cu.turleri_kur(&adaylar);
            let kok = c.disambiguate(kelimeler);
            let oz = super::UposCumleOzeti::from_slices(&cu, &kok, Some(&kok));
            for i in 0..kok.len() {
                for &t1 in &[super::features::BAS, 1u64, 8, 16] {
                    for &t2 in &[super::features::BAS, 1u64, 12, 17] {
                        super::upos_ozellikleri_v2(&cu, &oz, i, t1, t2, &mut tam);
                        super::upos_ozellikleri_emisyon_v2(&cu, &oz, i, &mut em);
                        super::upos_ozellikleri_gecis1_v2(&cu, &oz, i, t1, &mut g1);
                        super::upos_ozellikleri_gecis2_v2(&cu, &oz, i, t1, t2, &mut g2);
                        birlesik.clear();
                        birlesik.extend_from_slice(&em);
                        birlesik.extend_from_slice(&g1);
                        birlesik.extend_from_slice(&g2);
                        tam.sort_unstable();
                        birlesik.sort_unstable();
                        assert_eq!(
                            tam, birlesik,
                            "upos_ozellikleri_v2 != emisyon_v2 ∪ gecis1_v2 ∪ gecis2_v2 (i={i}, t1={t1}, t2={t2})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn compact_ud_feats_matches_to_ud_feats() {
        let c = Analyzer::new();
        let words = [
            "kitaplarımızdan",
            "evdeki",
            "gelmeyecekmiş",
            "okuyamadım",
            "yapabildiğince",
            "büyük",
            "güzeller",
            "birinci",
            "ikişer",
            "1923'te",
            "5.",
            "TBMM'ye",
            "kendisi",
            "birbirimize",
            "hiçbiri",
            "değilmiş",
            "gel",
            "gelme",
            "giderken",
            "olmadan",
            "okumak",
            "gördüğüm",
            "bu",
            "kim",
            "benim",
            "gözlüklerimizden",
            "yapılmayacakmış",
            "anlatıverdi",
            "insanlık",
        ];
        let mut checked = 0usize;
        for w in words {
            for a in c.analyze(w) {
                let full = a.to_ud_feats();
                let bits = super::compact_ud_feats(&a);
                let exp_case = match full.case {
                    None => 0,
                    Some("Nom") => 1,
                    Some("Acc") => 2,
                    Some("Dat") => 3,
                    Some("Loc") => 4,
                    Some("Abl") => 5,
                    Some("Gen") => 6,
                    Some("Ins") => 7,
                    Some("Equ") => 8,
                    other => panic!("unexpected case: {other:?}"),
                };
                let exp_vf = match full.verb_form {
                    None => 0,
                    Some("Fin") => 1,
                    Some("Vnoun") => 2,
                    Some("Part") => 3,
                    Some("Conv") => 4,
                    other => panic!("unexpected verb_form: {other:?}"),
                };
                let exp_tense = match full.tense {
                    None => 0,
                    Some("Pres") => 1,
                    Some("Past") => 2,
                    Some("Fut") => 3,
                    Some("Pqp") => 4,
                    other => panic!("unexpected tense: {other:?}"),
                };
                let exp_pol = match full.polarity {
                    None => 0,
                    Some("Pos") => 1,
                    Some("Neg") => 2,
                    other => panic!("unexpected polarity: {other:?}"),
                };
                let exp_pron = match full.pron_type {
                    None => 0,
                    Some("Prs") => 1,
                    Some("Dem") => 2,
                    Some("Int") => 3,
                    Some("Ind") => 4,
                    Some("Rcp") => 5,
                    Some("Neg") => 6,
                    other => panic!("unexpected pron_type: {other:?}"),
                };
                let exp_num = match full.num_type {
                    None => 0,
                    Some("Card") => 1,
                    Some("Ord") => 2,
                    Some("Dist") => 3,
                    other => panic!("unexpected num_type: {other:?}"),
                };
                let exp_abbr = u32::from(full.abbr == Some(true));
                let expected = exp_case
                    | (exp_vf << 4)
                    | (exp_tense << 7)
                    | (exp_pol << 10)
                    | (exp_pron << 12)
                    | (exp_num << 15)
                    | (exp_abbr << 17);
                assert_eq!(bits, expected, "compact_ud_feats mismatch for {w}: {a:?}");
                checked += 1;
            }
        }
        assert!(checked > 40);
    }

    #[cfg(feature = "ud")]
    #[test]
    fn sec_lemma_fast_matches_ozellikler_lemma_bit_for_bit() {
        let c = Analyzer::new();
        let lm = crate::ud::lemma::lemma_modeli();
        let cumleler: &[&[&str]] = &[
            &[
                "Mahkeme",
                "tarafından",
                "kapıları",
                "kapatmak",
                "kararlaştırıldı",
                ".",
            ],
            &["Yapılan", "açıklama", "raporda", "belirtildi", "."],
            &[
                "Kısa",
                "vadeli",
                "anlaşma",
                "önemli",
                "satış",
                "sağladı",
                ".",
            ],
            &[
                "Bakanlığın",
                "aldığı",
                "kararlar",
                "yarın",
                "yürürlüğe",
                "girecek",
                ".",
            ],
            &[
                "Türkiye'deki",
                "gözlükçülerimizden",
                "birinci",
                "camii",
                "gördük",
                ".",
            ],
        ];
        for kelimeler in cumleler {
            let adaylar: Vec<Vec<Analysis>> = kelimeler
                .iter()
                .map(|w| c.lemma_candidates_preserving_pos(w))
                .collect();
            let mut cu = super::Cumle::new(kelimeler);
            cu.turleri_kur(&adaylar);
            let slow = lm.sec_ile(&cu, &adaylar, super::ozellikler_lemma);
            let fast = lm.sec_lemma_fast(&cu, &adaylar);
            assert_eq!(fast, slow, "sec_lemma_fast != sec_ile for {kelimeler:?}");
        }
    }
}
