---
status: accepted
---

# 0007: `KKN1` Shared Normalization Format and Dual-Decoder Architecture

Introduce a single versioned, little-endian, IEEE CRC-32 checksummed, schema-hashed, zero-copy binary format—**`KKN1`** (`crates/kokek-norm/data/norm.kkn1`)—decoded in **100% safe, zero-dependency Rust** (`#![forbid(unsafe_code)]`, depending solely on `kokek-core`), to back `kokek-norm`'s dual normalization decoders (character-level deasciifier + token/span-lattice normalizer) without adding any bytes or dependencies to `kokek-core`.

## Context

Phase 2 (`v0.5`, `kokek-norm`) adds Turkish diacritic restoration (deasciification), informal/social-media spelling normalization, foreign-word & mixed-case brand preservation, consonant-skeleton recovery, and token split/merge rewriting. Implementing these capabilities cleanly requires eight distinct statistical and lexical parameter tables:

1. Unigram language model + per-word casing distribution and role flags (`S0`).
2. Pruned Kneser-Ney bigram lifts (`S1`).
3. Character-harmony Viterbi transition matrix and sparse feature weights (`S2`).
4. Foreign-keep set and canonical mixed-case brand/acronym map (`S3`).
5. Deasciifier perceptron dense + sparse weights (`S4`).
6. Consonant-skeleton recovery index (`S5`, up to 4 targets per skeleton).
7. Single-token split and adjacent-pair merge maps (`S6`).
8. Span-lattice normalizer perceptron dense + sparse weights (`S7`).

At the same time, workspace red lines remain strict:

- `kokek-core` must preserve `0` external runtime dependencies, `#![forbid(unsafe_code)]`, and its `< 2,300,000 B` raw WASM-slim ceiling (`ADR-0001`, `ADR-0005`).
- `kokek-norm` itself must also keep `#![forbid(unsafe_code)]`, `0` external runtime dependencies (`kokek-core` only; optional `serde`), compile cleanly on `wasm32-unknown-unknown` both with and without embedded weights, and reject corrupted/mismatched external artifacts deterministically via `kokek_core::KokekError`.
- Startup must stay `< 1 ms` for embedded usage while external artifacts are always fully verified.

## Decision

1. **Unified 8-Section `KKN1` Container (`magic = b"KKN1"`, `version = 1`, 256-Byte Header):**
   - Pack all 8 tables (`S0..S7`) into a single 8-byte-aligned binary image (`norm.kkn1`) with a 256-byte header holding `magic`, `version`, `flags` (`bit 0 = FLAG_BOOTSTRAP`), IEEE 802.3 `crc32`, exact `total_bytes`, three independent 64-bit FNV-1a schema hashes (`CHAR_SCHEMA_HASH`, `DEASC_SCHEMA_HASH`, `NORM_SCHEMA_HASH`), quantization scales/bounds, section counts, and 12 `(offset: u32, len: u32)` section descriptor slots (`S0..S7` active, slots `8..12` reserved `(0, 0)` for forward-compatible growth).
   - Both the character-level deasciifier decoder (`S2`, `S4`, shared `S0`/`S3`) and the span-lattice normalizer decoder (`S0`, `S1`, `S3`, `S5`, `S6`, `S7`) share one immutable, `Clone + Send + Sync` `NormalizationModel`, eliminating duplicate unigram/foreign/brand tables and multiple file opens.

2. **Adaptive 2-Level Radix-`B` Prefix-Elided Sorted Buckets (`B ∈ 0..=16`) + `mix64`:**
   - Mirror `KKM1`'s proven 2-level Radix-16 sorted-bucket lookup (`ADR-0002`) in `S0`, `S1`, `S2`, `S4`, and `S7`, generalized with a 16-byte self-describing sub-header carrying `radix_bits ∈ 0..=16` and `sb_shift = min(radix_bits, 6)`.
   - At production scale (`N > 32,768`), `kokek-compiler` selects `radix_bits = 16` (`65,536` buckets, `1,024 × 64` superblocks—identical L2-resident layout and `~15–25 ns` probe latency to `KKM1`). For compact tables or the deterministic bootstrap fixture, `radix_bits` scales down automatically (`0, 6, 8, 10, 12, 14`), avoiding `5 × 135 KB = 675 KB` of empty bucket overhead and keeping the bootstrap `norm.kkn1` at **`19,896 B`**.
   - Sparse feature keys (`S2`, `S4`, `S7`) pass through bijective MurmurHash3 `fmix64` (`mix64`), guaranteeing uniform bucket distribution even for sequential caller feature IDs and preventing superblock relative-offset overflow. String keys (`S0`, `S1`, `S5`) use domain-separated FNV-1a-64 + `mix64`.

3. **Zero-Copy & Safe `#![forbid(unsafe_code)]` Section Encodings:**
   - **`S0`:** Packs `(tag40 << 24) | (logp_u8 << 16) | casing_role_u16` per `u64`, exposing `CasingRole(u16)` (`lower_bucket` `0..4`, `title_bucket` `4..8`, `upper_bucket` `8..12`, `FLAG_FOREIGN_KEEP` bit 12, `FLAG_APOSTROPHE_PROPER` bit 13, `FLAG_STOPWORD` bit 14, `FLAG_ASCII_CLEAN` bit 15).
   - **`S1`:** Packs `(tag48 << 16) | (kn_lift_i16 as u16)`; absent bigrams return `header.bi_missing_penalty`.
   - **`S2`:** `[f32; 64]` row-major `8 × 8` Viterbi transition matrix (decoded inline into `[f32; 64]` on attach, `0 B` heap) + `i16` quantized sparse `RadixTable`.
   - **`S3` & `S6`:** Lexicographically sorted contiguous UTF-8 string pools with `[u32; count + 1]` offset arrays for zero-heap `O(log N)` binary search. `S6` merge keys store `"left\0right"` and compare via a zero-allocation chained byte iterator (`cmp_pair_key`).
   - **`S5`:** Strictly ascending `[u64; K]` skeleton hashes + `[u32; K + 1]` target spans (`1..=4` targets/skeleton) + UTF-8 string pool, yielding a zero-heap stack iterator `SkeletonIter<'a>` (`ExactSizeIterator + FusedIterator`).
   - **`S4` & `S7`:** Small dense perceptron weight vectors (`[f32; dense_count]`, typically `16..128` floats) are decoded safely once on attach via `f32::from_le_bytes` into `Arc<[f32]>` so `deasc_dense(&self) -> &[f32]` and `norm_dense(&self) -> &[f32]` return direct slices without `unsafe`, while bulk sparse tables remain zero-copy in the backing byte image.

4. **Dual Validation Tiers (`embedded()` vs External Loaders) & Feature Isolation:**
   - `crates/kokek-norm/Cargo.toml` defines `default = ["embedded-model"]`. Disabling default features (`default-features = false`) excludes `include_bytes!("../data/norm.kkn1")` at compile time (**0 embedded bytes**, ideal for thin WASM or external model loading).
   - `NormalizationModel::embedded()` wraps the static image in `#[repr(C, align(8))] AlignedBytes` with compile-time `const` assertions over magic, version, length, and all 3 schema hashes. Release builds attach in `O(1)` (`< 1 ms`); debug builds (`#[cfg(debug_assertions)]`) run full IEEE CRC-32 and internal layout verification.
   - External loaders (`from_static`, `from_vec`, and non-WASM `from_file`) unconditionally verify magic, version, 256 B header, exact `total_bytes`, all 3 schema hashes, section alignment/bounds/non-overlap, unused slots `(0, 0)`, full IEEE CRC-32, and all S0..S7 invariants—failing fast with typed `KokekError` variants (`InvalidMagic`, `UnsupportedVersion`, `TruncatedData`, `SchemaMismatch`, `InvalidLayout`, `CorruptChecksum`, `Io`).

5. **Reproducible Compilation & Provenance (`kokek-compiler` + `NORM.sha256`):**
   - `kokek-compiler` exposes `build_kkn1_bytes` / `verify_kkn1_bytes` plus CLI subcommands `build-norm` and `verify-norm`, sorting all inputs deterministically so repeated builds are bit-identical regardless of input order.
   - Phase 2 initially shipped a deterministic bootstrap fixture (`crates/kokek-norm/data/norm.kkn1`, `FLAG_BOOTSTRAP = 1`, `19,896 B`, checksummed in `crates/kokek-norm/data/NORM.sha256`) so all downstream crates and tests compiled and verified end-to-end immediately; **Status (sealed Run 3):** this bootstrap image has since been superseded by the corpus-trained Run 3 artifact (`8,172,936 B` raw / `6,869,288 B` `gzip -9`, `FLAG_BOOTSTRAP = 0`, CRC-32 `0x2bc18118`, SHA-256 `c3860fe5...`) recorded in `crates/kokek-norm/data/NORM.sha256` with full dataset/license provenance.

## Considered Options

- **Ship 8 separate model/table files (`unigram.kkm1`, `bigram.kkm1`, `brands.tsv`, etc.):** Multiplies file opens, runtime headers, CRC-32 checks, and deployment failure modes (partial upgrades where `deasc` and `unigram` tables drift out of sync). A single `KKN1` artifact is atomic and cross-checked by one CRC-32 and three schema hashes.
- **Hardcode fixed Radix-16 (`65,536` buckets, `135 KB`) per sparse table:** Wastes `~540–675 KB` on small/bootstrap tables (`S2`, `S4`, `S7`) where `N < 32,768`. Parameterizing `radix_bits ∈ 0..=16` preserves identical Radix-16 performance at scale while shrinking small tables by up to `4,000×`.
- **`unsafe` pointer cast from `&[u8]` to `&[f32]` for `deasc_dense`/`norm_dense`:** Violates `#![forbid(unsafe_code)]` and fails on unaligned external slices or big-endian hosts. Decoding `~32–128` floats once into `Arc<[f32]>` costs `< 1 µs` and keeps the entire crate 100% safe Rust.
- **Place normalization tables inside `kokek-core`:** Bloats `kokek-core` and breaches the `< 2.3 MB` WASM-slim budget for morphological-analysis-only users. Keeping `kokek-norm` as a sibling crate preserves clean separation.

## Consequences

- `kokek-norm` depends **only** on `kokek-core` (`0` external runtime crates), passes `#![forbid(unsafe_code)]`, and compiles cleanly for `wasm32-unknown-unknown` both with `embedded-model` (initially `19,896 B` bootstrap; now sealed Run 3 `8,172,936 B` raw / `6,869,288 B` `gzip -9`, `FLAG_BOOTSTRAP = 0`) and `--no-default-features` (`0 B` embedded).
- Feature-extractor changes in Tasks 3 or 5 require bumping `CHAR_SCHEMA_HASH`, `DEASC_SCHEMA_HASH`, or `NORM_SCHEMA_HASH` and recompiling `norm.kkn1`, turning silent model/feature drift into an immediate `Err(KokekError::SchemaMismatch)`.
- Full byte-exact offsets, probe algorithms, and defensive validation rules are specified in [binary-formats.md](../specs/binary-formats.md) §5 and §6.
