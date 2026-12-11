//! Offline training, feature ablation, and Zemberek/TrMor/UD evaluation tools for `kokek`.
//!
//! Binaries (run via `cargo run --release -p kokek-train --bin <name>`):
//! - `egit`: TrMor2018 morphological disambiguator & UD lemma model trainer
//! - `egit_upos`: UD UPOS tagger trainer
//! - `olc`: TrMor2018 / UD / TSV accuracy evaluation
//! - `olc_kume`: Zemberek 0.20.1 golden segmentation-parity checker
//! - `egit_norm` / `norm_olc`: `kokek-norm` model trainer and locked evaluation
//! - `tek_atis_olc`: one-shot TrMor2018 / UD 2.18 evaluation
//! - `prob`: Interactive word analysis probe

#[cfg(feature = "ud")]
pub mod ud_feats_sema;
