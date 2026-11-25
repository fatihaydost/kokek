//! Offline training, feature ablation, and Zemberek/TrMor/UD evaluation tools for `kokek`.
//!
//! Binaries (run via `cargo run --release -p kokek-train --bin <name>`):
//! - `egit`: TrMor2018 morphological disambiguator & UD lemma model trainer
//! - `egit_upos`: UD UPOS tagger trainer
//! - `olc`: TrMor2018 / UD / TSV accuracy evaluation
//! - `olc_kume`: Zemberek 0.17.1 golden candidate-set parity checker
//! - `makale_analiz`: Feature-group ablation, leakage splits, and error taxonomy
//! - `prob`: Interactive word analysis probe

#[cfg(feature = "ud")]
pub mod ud_feats_sema;
