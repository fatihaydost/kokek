//! Ses bilgisi: ünlü uyumu, ünsüz benzeşmesi, ek kalıplarının yüzeye dökülmesi ve harf katlama.

pub mod archiphoneme;
pub mod case;
pub mod harmony;
pub mod inline_str;

pub use archiphoneme::{
    AsciiEslesme, OnEleme, OnElemeAscii, Prefilter, dok, eslestir, eslestir_ascii,
};
pub use case::{
    ascii_harf, ascii_katla, esnek_kucult, esnek_uyumlu, kucult, sapkali_mi, sapkasiz,
    sapkasiz_harf,
};
pub use harmony::{Baglam, sayi_okunusu, sert_mi, syllabify, syllabify_strict, unlu_mu};
pub use inline_str::InlineStr24;

pub(crate) use archiphoneme::{
    NextCharConstraint, PrefilterMask, eslestir_ascii_inline, pattern_first_class,
    pattern_min_bytes, realize_pattern,
};
#[cfg(any(test, feature = "train-hooks"))]
pub(crate) use case::cumle_turkce_harfli;
pub(crate) use case::{
    ascii_katla_cow, ascii_katlanabilir_mi, esnek_kucult_cow, harf_arasi_tiresiz, kesme_mi,
    kucult_cow, sapkali_var_mi, turkce_buyut_harf, turkce_harf_mi,
};
pub(crate) use harmony::{kisaltma_okunusu, sert_durak};
