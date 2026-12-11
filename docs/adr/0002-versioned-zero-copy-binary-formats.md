---
status: accepted
---

# 0002: Versioned Zero-Copy Binary Formats (`KKL1` and `KKM1`)

Replace v0.1's 4× runtime `.dict` text parsing and unversioned `(u64, f32)` weight dumps (`data/*.bin`) with two self-describing, little-endian, checksummed, zero-copy binary formats—**`KKL1`** (`lexicon.kkl1`) and **`KKM1`** (`secim.kkm1`, `lemma.kkm1`, `upos.kkm1`)—decoded in **100% safe, zero-dependency Rust** (`from_le_bytes` / slice indexing, `#![forbid(unsafe_code)]`).

## Context

In v0.1, startup and memory usage are dominated by runtime parsing and heap materialization (see [docs/tarihce/BASELINE.md](../tarihce/BASELINE.md)):

- The 6 embedded Zemberek `.dict` text files (816,345 B raw, 66,770 deduplicated roots) plus `noktali-kisaltmalar.txt` are parsed **four independent times** at runtime (`src/sozluk.rs::Sozluk::yukle`, `src/secim.rs::sozluk_kok_turleri`, `src/bolutleme.rs::kisaltma_tablosu`, and `src/lib.rs::govde_taban_haritasi`), costing **108.4 ms** on `Cozumleyici::new()`, an additional **160.5 ms** on the first `Analiz::govde()` call, and spiking peak RSS (`VmHWM`) to **64.9–124.2 MB**.
- Model files (`data/secim.bin` 1,973,424 B, `data/lemma.bin` 1,408,632 B, `data/upos.bin` 1,441,920 B; 4,823,976 B total) store raw unheadered `(u64, f32)` tuples loaded into heap `HashMap`s (`HizliMap<u64, f32>` and `HizliMap<u64, Vec<(u8, f32)>>`) with no magic bytes, format version, checksum, or feature-schema hash—so feature-extractor changes silently corrupt scores against stale weights.

## Decision

1. **`KKL1` (`data/lexicon.kkl1`, Apache-2.0):**
   - **Header (192 B, 8-byte aligned):** `magic = b"KKL1"`, `version: u16 = 1`, `flags: u16` (bit 0 = `FLAG_INCLUDES_CORPUS_PROPER`), `lexicon_hash: u64`, `crc32: u32`, 11 `u32` section counts (`66,770` roots / `40,080` verified, `68,499` stems, `74,211` stem records, `23,924` ASCII stems, `193` abbreviations, and 4 sparse extra tables), plus 16 `(offset: u32, len: u32)` section descriptors.
   - **Layout:** Lexicographically sorted contiguous UTF-8 string pool (`516,295 B`), 1,320-bucket monotonic Turkish 2-character prefix index (`5,284 B`), 2-level superblock offsets (`block = 256`) for both surface stems (`G[stem] -> &[StemRecord]`) and ASCII stems (`A[ascii] -> &[StemId]` via zero-alloc `cmp_ascii_folded`), Struct-of-Arrays roots packing all 11 morphophonemic `Oznitelik` flags + `zaman` + 4 sparse-presence bits into `root_flags: [u16]`, 4 tiny sorted sparse tables (`extra_ham`, `extra_pron`, `extra_comp`, `extra_vstem`), and a sorted 193-entry `abbreviations` table (`1,544 B`).
   - **Single source of truth:** Unifies all four v0.1 `.dict` parse sites (`sozluk_kok_turleri` and `govde_taban_haritasi` derive directly from `G[root]`, `verified_root_count`, and the sparse tables with zero extra hash maps). Runtime `add_dictionary()` writes only to a lightweight `Arc<OverlayLexicon>` layered over `&'static CompiledLexicon`.
   - **Footprint:** `1,799,760 B` raw / `647,005 B` `gzip -9`, **0 B heap**, `< 0.01 ms` static load (`~1.4 ms` with optional IEEE CRC-32 validation).

2. **`KKM1` (`data/secim.kkm1`, `data/lemma.kkm1`, `data/upos.kkm1`):**
   - **Header (32 B, 8-byte aligned):** `magic = b"KKM1"`, `version: u16 = 1`, `model_kind: u8` (`1 = Analysis`, `2 = Lemma`, `3 = Upos`), `quant_type: u8` (`0 = F32`, `1 = I16Linear`), `schema_hash: u64`, `scale: f32`, `entry_count: u32`, `table_capacity: u32 = 65_536`, `crc32: u32` (plus an 8 B UPOS sub-header `posting_count: u32, num_tags: u8, reserved: [u8; 3]` at bytes `32..40`).
   - **Lookup structure — 2-Level Radix-16 Prefix-Elided Sorted Buckets:** `superblocks: [u32; 1025]` + 4 B pad + `rel_offsets: [u16; 65_536]` (135 KB L2-resident index) + `[u64; N]` packing `(lo48 << 16) | (q_i16 as u16)` for 100% lossless 64-bit key lookup (`~15–25 ns`, 99.86% of buckets fit in one cache line). `UposModel` groups by `feat = k & !31` (`65,800` unique features) into `[u64; M + 1]` packing `(lo43 << 21) | posting_offset` + flat `weights: [i16; P]` + `tags: [u8; P]`.
   - **Quantization & footprint:** Linear `i16` quantization shrinks raw model bytes by 23.7–29.1% (`secim.kkm1`: `1,450,824 B` raw / `1,356,065 B` gz9, max error `4.54e-4`; `lemma.kkm1`: `1,074,296 B` raw / `977,370 B` gz9, max error `5.56e-4`; `upos.kkm1`: `1,022,104 B` raw / `791,985 B` gz9, max error `8.83e-4`; **0 weights collapse to zero**), with **0 B heap** and `< 0.01 ms` static load (`~1.1 ms` with CRC-32).

3. **Safety & validation invariants:** All multi-byte reads decode explicitly via little-endian `from_le_bytes` over validated byte slices—zero `unsafe` pointer casts, zero alignment assumptions, and zero external crates. Header/version/checksum/schema mismatches fail fast with typed `KokekError` variants (`InvalidMagic`, `UnsupportedVersion`, `CorruptChecksum`, `TruncatedData`, `InvalidLayout`, `SchemaMismatch`, `ModelKindMismatch`).

## Considered Options

- **`rkyv` or `zerocopy` crate:** Requires external dependencies in `kokek-core`, couples binary compatibility to third-party derive internals, and introduces `unsafe` or strict alignment wrappers across targets.
- **Open-addressed hash table stored directly in `.bin`:** Requires `1.4×–2×` load-factor padding (bloating WASM and binary sizes) and degrades gzip compressibility compared to prefix-elided sorted radix buckets.
- **Minimal perfect hash (CHD / PTHash):** Cuts index bytes slightly, but adds fragile offline builder complexity and still requires storing full/partial key fingerprints to reject unknown features (the common case in perceptron inference), yielding slower probes than a 135 KB L2-resident radix-16 index.
- **Keep `f32` weights without `i16` quantization:** Wastes 2 bytes per entry (~804 KB raw across all 3 models) while `i16` linear quantization keeps max weight error `< 9e-4` with zero collapsed weights.

## Consequences

- Startup latency drops from `108.4 ms` (`~305 ms` cumulative across lazy `OnceLock`s) to sub-millisecond zero-copy attachment, and heap allocations for baseline lexicon + models drop to **0 B**.
- Feature-extractor edits must bump `schema_hash` and regenerate `*.kkm1` via `kokek-train`, turning silent score drift into an immediate deterministic `Err(KokekError::SchemaMismatch)`.
- `lexicon.kkl1` (Apache-2.0), `secim.kkm1` (MIT), and `ud`-gated `lemma.kkm1` / `upos.kkm1` (CC BY-SA 4.0) remain strictly separate files so license boundaries stay enforceable at compile time.
- Full byte-exact layouts, probe pseudocode, and CRC-32 validation rules are specified in [binary-formats.md](../specs/binary-formats.md).
