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
    OzellikFn, UPOS, ozellikler, ozellikler_lemma, tur_adi, upos_anahtar, upos_ozellikleri,
    yuzey_w_w3,
};
pub use kkm1::{
    ANALYSIS_SCHEMA_HASH, Kkm1Header, Kkm1ScalarReader, Kkm1UposReader, Kkm1UposSubheader,
    LEMMA_SCHEMA_HASH, ModelKind, QuantType, QuantizedModel, QuantizedUposModel, UPOS_SCHEMA_HASH,
};
pub use model::{Model, UposModel};
#[cfg(feature = "train-hooks")]
pub use train::{Egitici, ozellikler_ablasyon};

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

        let s = c.disambiguate(&["Sen", "evine", "gittin", "."]);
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

        let u2 = c.disambiguate_upos(&["Evlenmek", "ve", "konuşmaya", "başlamak", "istedi", "."]);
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
        assert_eq!(l2[1].as_ref().unwrap().root, "açıklama");
        assert_eq!(l2[3].as_ref().unwrap().root, "belirt");
    }

    #[test]
    fn viterbi_hizli_ve_genel_esdegerligi() {
        let c = Analyzer::new();
        let m = super::secim_modeli();
        let cumleler: &[&[&str]] = &[
            &["Ali", "kitabını", "aldı", "."],
            &["Sen", "kitabını", "aldın", "."],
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
            cu.baglam_kur(&adaylar);
            let hizli = m.sec_viterbi(&cu, &adaylar);
            let genel = m.sec_viterbi_ile(&cu, &adaylar, super::ozellikler);
            assert_eq!(hizli, genel, "Viterbi eşdeğerliği bozuldu: {kelimeler:?}");
        }
    }
}
