---
status: accepted
---

# 0001: Multi-Crate Workspace and Zero-Dependency Core

Split `kokek` into a Cargo workspace centered on `crates/kokek-core` with **zero default runtime dependencies** (`std` only) and `default = []` (`MIT OR Apache-2.0`), isolating offline dictionary compilation (`crates/kokek-compiler`), offline model training/ablation (`crates/kokek-train`), and thin target adapters (`tantivy/`, `python/` [standalone manifest], `wasm/`, `crates/kokek-cli`, and future `crates/kokek-sqlite`) while keeping the root `kokek` package as a thin re-export façade.

## Context

In v0.1, the core crate bundles runtime inference alongside offline training (`src/secim.rs::Egitici`, `ozellikler_ablasyon`, `examples/egit.rs`, `examples/egit_upos.rs`), keeps `python/Cargo.toml` outside the Cargo workspace, and enables `default = ["ud"]`, which embeds CC BY-SA 4.0 weights (`data/lemma.bin`, `data/upos.bin`) into default builds (`license = "(MIT OR Apache-2.0) AND CC-BY-SA-4.0"`). Meanwhile, `kokek-core` must compile cleanly to `wasm32-unknown-unknown` with minimal bundle size and clean permissive licensing for search engines and embedded applications.

## Decision

1. **Workspace crates:**
   - Root `kokek` crate: thin compatibility façade re-exporting `kokek-core` so `cargo add kokek` preserves crates.io continuity.
   - `crates/kokek-core`: runtime morphology, tokenization, generation, normalization, and disambiguation with **zero default external dependencies**. Optional Cargo features are `ud` (CC BY-SA 4.0 `lemma.kkm1` + `upos.kkm1`), `serde`, and `rayon`.
   - `crates/kokek-compiler`: offline compiler turning Zemberek `.dict` files and `noktali-kisaltmalar.txt` into `lexicon.kkl1`.
   - `crates/kokek-train`: offline perceptron training, ablation, and corpus evaluation producing `secim.kkm1`, `lemma.kkm1`, and `upos.kkm1`. Never linked into runtime or WASM artifacts.
   - Target adapters: `tantivy/` (`kokek-tantivy`), `python/` (`kokek-py`, standalone `[workspace]` with its own `python/Cargo.lock` for `maturin` packaging), `wasm/` (`kokek-wasm`), `crates/kokek-cli`, and future `crates/kokek-sqlite`.
2. **Permissive default license boundary:** `kokek-core` sets `default = []`, so default builds embed only `MIT OR Apache-2.0` code, Apache-2.0 Zemberek lexicon data (`lexicon.kkl1`), and MIT `secim.kkm1` (trained on TrMor2018). Rule-based `UdFeats` projection (`Analysis::to_ud_feats`) has no model weights and stays always available under `MIT OR Apache-2.0`. Only `#[cfg(feature = "ud")]` embeds CC BY-SA 4.0 `lemma.kkm1` and `upos.kkm1` (trained on UD_Turkish-BOUN, UD_Turkish-Kenet, and UD_Turkish-Penn; UD_Turkish-IMST is CC BY-NC-SA and strictly excluded from training).

## Considered Options

- **Single monolithic crate with feature flags for training/compiling:** Leaks dev/training code paths into core, slows incremental rebuilds, and blurs the boundary between runtime and offline tooling.
- **Permitting utility crates in `kokek-core` (`thiserror`, `hashbrown`, `rkyv`, `crc32fast`, `wasm-bindgen`):** Increases WASM binary size, adds transitive dependency audits for search/embedded adopters, and introduces lockfile churn for primitives implementable in ~100 lines of `std` Rust.

## Consequences

- `KokekError` implements `std::error::Error + Display` directly without `thiserror`; `FxHasher`, CRC32, and little-endian zero-copy binary readers live inside `kokek-core` with zero external crates.
- Changing `default = ["ud"]` to `default = []` on `kokek-core` is a deliberate v0.3 breaking change so every downstream search or commercial adopter receives pure `MIT OR Apache-2.0` artifacts without remembering `default-features = false`.
- `tantivy/`, `wasm/`, and `crates/kokek-cli` share the root workspace `Cargo.lock`, while `python/` remains a standalone manifest with `python/Cargo.lock` verified in CI alongside the workspace.
