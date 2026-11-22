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

pub(crate) use archiphoneme::{NextCharConstraint, eslestir_ascii_inline, realize_pattern};
pub(crate) use case::{
    ascii_katla_cow, ascii_katlanabilir_mi, cumle_turkce_harfli, harf_arasi_tiresiz, kesme_mi,
    turkce_buyut_harf,
};
pub(crate) use harmony::{kisaltma_okunusu, sert_durak};
