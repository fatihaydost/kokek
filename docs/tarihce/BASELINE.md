# kokek v0.3 Pre-Refactor Engineering Baseline

> **Historical record (v0.1 → v0.3, November 2026):** Kept for engineering history; for current `0.5.0` numbers see [docs/olcumler.md](../olcumler.md) / [docs/benchmarks.md](../benchmarks.md).

Measured at the v0.1 baseline (before any v0.3 source changes). Every v0.3 refactor slice (`S1`–`S8`) is verified against these recorded numbers.

## 0. Measurement Environment & Caveats

| Property | Value |
| --- | --- |
| Git commit / tag / branch | v0.1 baseline (before the v0.3 refactor) |
| OS / Kernel | Linux 7.3.4-1-cachyos (`x86_64`, PREEMPT_DYNAMIC) |
| CPU | 11th Gen Intel(R) Core(TM) i5-11400H @ 2.70GHz |
| RAM | 15 GiB total |
| Rust toolchain | `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)` |
| Node.js | `v26.13.1` |
| Python venv | `~/.cache/kokek-deney/venv/bin/python` (`Python 3.12.16`) |
| Measurement date | 2026-11-20 |

> **Caveats:** Timings are single-threaded wall-clock measurements taken on a shared interactive desktop host under light-to-moderate background load (CPU scaling ~84% at probe time). Medians and min–max ranges across 3–5 cold process runs are reported rather than single-run bests. RSS (`VmRSS` / `VmHWM` from `/proc/self/status` and `Maximum resident set size` from `/usr/bin/time -v`) reflects glibc allocator arena retention and is stable across runs.

---

## 1. v0.3 Target Budgets vs. Baseline Summary

| Metric | Baseline | v0.3 Target | Status / Gap |
| --- | --- | --- | --- |
| Cold load (`Cozumleyici::new()`) | **108.4 ms** median (103.7–141.3 ms) | **< 5 ms** | ~22× reduction needed |
| Full cold init (`new` + `bolutleme` + `cumle` + `govde` + `cumle_tam`) | **~305 ms** cumulative | **< 5 ms** | Eliminated by `KKL1` + `KKM1` zero-copy |
| Peak RSS (`Cozumleyici::new()` / `cumle`) | **64.9 MB** (`VmHWM`) | **< 18 MB** | ~3.6× reduction needed |
| Peak RSS (`cumle_tam`, with `ud` models) | **72.4 MB** (`VmHWM`) | **< 18 MB** | ~4.0× reduction needed |
| Peak RSS (`new` + `govde` + `cumle_tam`) | **124.2 MB** (`VmHWM`) | **< 18 MB** | ~6.9× reduction needed (double `Sozluk::yukle`) |
| WASM artifact (`wasm/kokek_wasm.wasm`, raw) | **3,549,457 B** (3.39 MiB / 3.55 MB) | **< 2.2 MB raw** (`< 2,200,000 B`) | Full-parity zero-copy ~3.53 MB raw (~2.11 MB gz9); `< 2.2 MB` raw via WASM-slim (`FLAG_INCLUDES_CORPUS_PROPER=0` + J7/pruned `secim.kkm1`, see `binary-formats.md` §5.2) |
| `cargo clippy --workspace --all-targets` | **6 unique** (9 emitted incl. test dupes) | **0 warnings** (`-D warnings`) | 6 fixes |
| `.unwrap()` in core (`src/*.rs`) | **3 prod** / **43 total** | **0 in core** | 3 prod + 40 test |
| `.unwrap()` in bindings (`python` + `wasm`) | **36 prod** / **56 total** | **0 in prod** | 26 in `python`, 10 prod in `wasm` |
| Runtime `.dict` parsing paths | **4 independent paths** | **0 at runtime** (1 offline `KKL1`) | Eliminate all 4 |
| Zemberek 0.17.1 4-suite parity | **1,293,700 / 1,293,700 (100.00%)** | **100.00% (0 extra, 0 missing)** | Hard invariant on every slice |

---

## 2. Verification Gates

All 4 verification suites pass with zero failures at the v0.1 baseline:

| Gate | Command | Passed | Failed | Ignored | Duration | Notes |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| Rust workspace (default, `ud` on) | `cargo test --workspace` | **66** | 0 | 0 | ~9.3 s | `kokek` lib: 19, `tests/ornekler.rs`: 26, `kokek-tantivy`: 12 + 1 doctest, `kokek-wasm`: 8 |
| Rust workspace (`--no-default-features`) | `cargo test --workspace --no-default-features` | **61** | 0 | 0 | ~8.9 s | `kokek` lib: 18 (-1 `ud`), `tests/ornekler.rs`: 22 (-4 `ud`), `kokek-tantivy`: 12 + 1 doctest, `kokek-wasm`: 8 |
| Python bindings (`python/tests/test_kokek.py`) | `~/.cache/kokek-deney/venv/bin/python` (direct test runner) | **12** | 0 | 0 | 0.66 s | `pytest` is not installed in this venv; all 12 `test_*` functions executed directly |
| WASM bindings (`wasm/test_kokek.mjs`) | `cd wasm && node test_kokek.mjs` | **7** | 0 | 0 | 3.67 s | Node `v26.13.1` built-in test runner |

**Excluded under `--no-default-features` (5 `ud`-gated tests):**
- Unit (1): `secim::testler::turemis_tur_upos_ve_lemma_kesimi`
- Integration (4): `cumlede_lemma`, `cumle_tam_tutarli`, `upos_son_tur_uyumu`, `cumle_tam_esnek_yuzey_ve_lemma_uyumu`

---

## 3. Zemberek 0.17.1 Golden Candidate Parity

Measured with `target/release/examples/olc_kume <veri/*.tsv>` (built via `cargo build --release --example olc_kume`).

### Core 4-Suite Parity Gate (Hard Invariant)

| Suite | Words | Exact Set Match | Exact % | True Positives | Extra (FP) | Missing (FN) | Precision | Recall | Wall Time | Max RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `veri/kume.tsv` | 163,112 | 163,112 | 100.00% | 269,957 | 0 | 0 | 100.00% | 100.00% | 3.97 s | 75,564 KB |
| `veri/fiil_kume.tsv` | 757,193 | 757,193 | 100.00% | 1,020,261 | 0 | 0 | 100.00% | 100.00% | 13.25 s | 108,444 KB |
| `veri/isim_tur_kume.tsv` | 207,004 | 207,004 | 100.00% | 231,154 | 0 | 0 | 100.00% | 100.00% | 2.98 s | 72,968 KB |
| `veri/fiil_tur_kume.tsv` | 166,391 | 166,391 | 100.00% | 255,575 | 0 | 0 | 100.00% | 100.00% | 2.99 s | 74,032 KB |
| **4-Suite Core Total** | **1,293,700** | **1,293,700** | **100.00%** | **1,776,947** | **0** | **0** | **100.00%** | **100.00%** | **23.19 s** | — |

### Secondary Reference Suites in `veri/`

| Suite | Words | Exact Set Match | Exact % | True Positives | Extra (FP) | Missing (FN) | Precision | Recall | Wall Time | Max RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `veri/trmor_kume.tsv` | 77,409 | 77,390 | 99.98%* | 110,459 | 16 | 8 | 99.99% | 99.99% | 1.27 s | 67,044 KB |
| `veri/kapali_kume.tsv` | 88,515 | 88,508 | 99.99% | 11,343 | 0 | 7 | 100.00% | 99.94% | 0.74 s | 66,100 KB |
| `veri/sayi_kume.tsv` | 23,315 | 23,295 | 99.91% | 5,684 | 5 | 16 | 99.91% | 99.72% | 0.31 s | 64,960 KB |

*\*Note: `olc_kume` prints `(%100.0)` for `trmor_kume.tsv` due to 1-decimal rounding (`77,390 / 77,409 = 99.9755%`).*

---

## 4. Static Code Health Audit

### 4.1 Clippy Audit

Command: `cargo clippy --workspace --all-targets` → **6 unique warnings** (9 total emitted, including 3 duplicate warnings across lib + lib-test targets).

| Crate / Target | Location | Lint | Detail |
| --- | --- | --- | --- |
| `kokek` (lib, lib test) | `src/lib.rs:498` | `clippy::derivable_impls` | Manual `impl Default for OnbellekYuvasi` can be derived |
| `kokek` (lib, lib test) | `src/lib.rs:1571` | `clippy::disallowed_names` | Local binding named `baz` |
| `kokek-wasm` (lib, lib test) | `wasm/src/lib.rs:420` | `clippy::type_complexity` | Complex tuple `Vec<(Parca<'_>, usize, usize, Option<usize>, Vec<Analiz>)>` |
| `kokek` (example `egit`) | `examples/egit.rs:806` | `clippy::too_many_arguments` | `viterbi_agirlikla` takes 8/7 arguments |
| `kokek` (example `makale_analiz`) | `examples/makale_analiz.rs:1319` | `clippy::needless_range_loop` | `for i in 0..o.kelimeler.len()` indexing `secimler` |
| `kokek` (example `makale_analiz`) | `examples/makale_analiz.rs:1547` | `clippy::type_complexity` | 8-element tuple type in `Vec<(...)>` |

Additional check: `cargo clippy --manifest-path python/Cargo.toml --all-targets` emits **0 warnings** in `python/src/lib.rs` (only the 2 upstream `kokek` lib warnings).

### 4.2 File Sizes & Pattern Counts

Production counts exclude code at or after the first `#[cfg(test)]` in each file. `OnceLock` counts actual `static ... OnceLock<...>` declarations (not imports/mentions).

| File | Lines | Bytes | `.unwrap()` prod (total) | `.expect()` prod (total) | `unsafe` prod: attr / fn / blk (test) | `static OnceLock` | `thread_local!` |
| --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| `src/lib.rs` | 2,596 | 94,255 | 1 (12) | 0 (0) | 0 / 0 / 0 (0) | 4 | 1 |
| `src/secim.rs` | 2,214 | 75,987 | 2 (22) | 0 (0) | 0 / 0 / 0 (0) | 1 | 0 |
| `src/morfotaktik.rs` | 1,793 | 62,659 | 0 (0) | 0 (0) | 0 / 0 / 0 (0) | 0 | 0 |
| `src/sozluk.rs` | 730 | 25,559 | 0 (5) | 0 (0) | 0 / 0 / 0 (0) | 0 | 0 |
| `src/ses.rs` | 489 | 15,277 | 0 (2) | 0 (0) | 0 / 0 / 0 (0) | 0 | 0 |
| `src/bolutleme.rs` | 442 | 16,031 | 0 (2) | 0 (0) | 0 / 0 / 0 (0) | 1 | 0 |
| **Core subtotal (`src/*.rs`)** | **8,264** | **289,768** | **3 (43)** | **0 (0)** | **0 / 0 / 0 (0)** | **6** | **1** |
| `tantivy/src/lib.rs` | 1,070 | 43,921 | 0 (0) | 0 (3) | 0 / 0 / 0 (0) | 1 | 0 |
| `python/src/lib.rs` | 865 | 23,417 | 26 (26) | 0 (0) | 0 / 0 / 0 (0) | 0 | 0 |
| `wasm/src/lib.rs` | 784 | 28,640 | 10 (30) | 0 (0) | 29 / 20 / 12 (10) | 1 | 0 |
| **Grand Total** | **10,983** | **385,746** | **39 (99)** | **0 (3)** | **29 / 20 / 12 (10)** | **8** | **1** |

**Exact production `.unwrap()` locations:**
- `src/lib.rs:1801` — `std::str::from_utf8(&yuzey[..uz as usize]).unwrap()` inside `ara_ascii` closure
- `src/secim.rs:2054-2055` — `k.try_into().unwrap()` and `w.try_into().unwrap()` inside `Model::baytlardan`
- `python/src/lib.rs` — 26 `RwLock::read().unwrap()` / `write().unwrap()` calls across lines 496–839 (poison panics)
- `wasm/src/lib.rs` — 10 `Mutex::lock().unwrap()` calls on `SONUC` and `COZUMLEYICI` (lines 31, 39, 53, 95, 110, 130, 155, 177, 314, 407)

**All 8 `static OnceLock` & 1 `thread_local!` globals:**
1. `src/lib.rs:330` — `govde_taban_haritasi::HARITA` (`HizliMap<(String, Tur), GovdeTabanBilgi>`)
2. `src/lib.rs:452` — `secim_modeli::MODEL` (`secim::Model` from `data/secim.bin`)
3. `src/lib.rs:459` — `upos_modeli::MODEL` (`secim::UposModel` from `data/upos.bin`, via temporary `secim::Model`)
4. `src/lib.rs:470` — `lemma_modeli::MODEL` (`secim::Model` from `data/lemma.bin`)
5. `src/secim.rs:49` — `sozluk_kok_turleri::HARITA` (`HizliMap<u64, u32>`)
6. `src/bolutleme.rs:34` — `kisaltma_tablosu::TABLO` (`KisaltmaTablosu`)
7. `tantivy/src/lib.rs:56` — `PAYLASILAN` (`Arc<Cozumleyici>`)
8. `wasm/src/lib.rs:15` — `COZUMLEYICI` (`Mutex<Cozumleyici>`)
9. `src/lib.rs:510` — `thread_local! KELIME_ONBELLEGI` (`RefCell<Option<Box<[OnbellekYuvasi]>>>`, 8,192 slots on native / 4,096 on wasm32)

### 4.3 The 4 Duplicate Runtime `.dict` Parsing Paths

| # | Path | Trigger | Files Re-Parsed at Runtime | Embedded Bytes Parsed | Allocation / Cost Impact |
| --- | --- | --- | --- | ---: | --- |
| 1 | `src/sozluk.rs:517-542` (`Sozluk::yukle`) | Every `Cozumleyici::new()` | All 6 `data/zemberek/*.dict` | 816,345 B | ~108 ms; 48.0 MB settled RSS, 64.9 MB `VmHWM` (+17 MB transient `HashSet<Kok>`) |
| 2 | `src/lib.rs:329-357` (`govde_taban_haritasi`) | First `Analiz::govde()` on a word with a derivational suffix | Calls `Sozluk::yukle()` a **second full time** (all 6 `.dict` files) | 816,345 B | **~163 ms**; builds & drops a full second `Sozluk`, pushing `VmHWM` to **117–124 MB** (+40 MB settled RSS retained by allocator) |
| 3 | `src/secim.rs:14-20, 48-172` (`sozluk_kok_turleri`) | First `Cumle::turleri_kur_ek()` (`cumle_lemma` / `cumle_tam`) | 5 `.dict` files (all except `proper-from-corpus.dict`) | 601,455 B | Independent parser loop populating `HizliMap<u64, u32>` (~56k entries) |
| 4 | `src/bolutleme.rs:33-72` (`kisaltma_tablosu`) | First `bolutleme::cumleler` / `parcalar` | `master-dictionary.dict` + `noktali-kisaltmalar.txt` | 369,595 B | ~4.7 ms; +0.46 MB RSS (`HashSet<String>` for abbreviations & collisions) |

Additionally, `src/lib.rs:459-466` (`upos_modeli`) decodes `data/upos.bin` into a full temporary `secim::Model` (`HizliMap<u64, f32>`) and copies it into `secim::UposModel` before dropping the temporary map.

---

## 5. Artifact Sizes

### 5.1 Embedded Model Weights (`data/*.bin`)

Format: packed `(key: u64 LE, weight: f32 LE)` = 12 bytes/entry, no header, no version, no checksum.

| File | Raw Bytes | `gzip -9` Bytes | Weight Entries (`bytes / 12`) | License | SHA-256 (`data/MODELLER.sha256`) |
| --- | ---: | ---: | ---: | --- | --- |
| `data/secim.bin` | 1,973,424 B | 1,893,618 B | 164,452 | MIT (TrMor2018) | `254dfc54…b25fdd91` |
| `data/lemma.bin` | 1,408,632 B | 1,343,638 B | 117,386 | CC BY-SA 4.0 (`ud` feature) | `42a2bd61…3dd7fd25` |
| `data/upos.bin` | 1,441,920 B | 1,024,547 B | 120,160 | CC BY-SA 4.0 (`ud` feature) | `21e1e813…8d08a71f` |
| **Total `data/*.bin`** | **4,823,976 B** (4.60 MiB) | **4,261,803 B** (4.06 MiB) | **401,998** | — | — |

### 5.2 Embedded Zemberek Lexicon Text Files (`data/zemberek/*`)

| File | Raw Bytes | `gzip -9` Bytes | Total Lines | Active Entries |
| --- | ---: | ---: | ---: | ---: |
| `master-dictionary.dict` | 368,797 B | 108,132 B | 28,921 | 28,881 |
| `proper-from-corpus.dict` | 214,890 B | 87,468 B | 26,692 | 26,690 |
| `person-names.dict` | 99,247 B | 15,464 B | 4,383 | 4,383 |
| `non-tdk.dict` | 88,250 B | 21,619 B | 3,471 | 3,466 |
| `abbreviations.dict` | 23,875 B | 5,610 B | 1,482 | 1,478 |
| `proper.dict` | 21,286 B | 7,986 B | 1,921 | 1,921 |
| **Subtotal (6 `.dict` files)** | **816,345 B** | **246,279 B** | **66,870** | **66,819** (66,770 deduped roots) |
| `noktali-kisaltmalar.txt` | 798 B | 521 B | 197 | 197 |
| `LICENSE` | 572 B | 388 B | — | — |
| **Total `data/zemberek/*`** | **817,715 B** | **247,188 B** | — | — |

### 5.3 Built Binaries & Package Artifacts

| Artifact | Raw Bytes | `gzip -9` Bytes | Build Profile / Features |
| --- | ---: | ---: | --- |
| `wasm/kokek_wasm.wasm` | **3,549,457 B** (3.39 MiB) | **2,377,138 B** (2.27 MiB) | `wasm32`, `default-features = false` (no `ud`), `opt-level = "s"` |
| `wasm/kokek.js` | 15,987 B | 3,603 B | JS wrapper |
| `wasm/kokek.d.ts` | 7,606 B | 2,128 B | TypeScript definitions |
| `target/release/examples/olc_kume` | 1,597,344 B (1.52 MiB) | — | release (links lexicon + analyzer only) |
| `target/release/examples/cumle` | 3,567,496 B (3.40 MiB) | — | release (links lexicon + `secim.bin`) |
| `target/release/examples/hiz` | 7,172,136 B (6.84 MiB) | — | release (links lexicon + `secim.bin` + `lemma.bin` + `upos.bin`) |
| `python/python/kokek/kokek.abi3.so` | 7,628,776 B (7.28 MiB) | — | PyO3 `abi3-py310` cdylib (default features, `ud` on) |

---

## 6. Runtime Startup Latency, Throughput & Memory Footprint

### 6.1 Existing Release Examples (`/usr/bin/time -v`, 3 runs each)

| Benchmark | Command | Wall Time (3 runs) | User / Sys | Throughput | Peak RSS (`Max RSS`) |
| --- | --- | --- | --- | --- | --- |
| Cold `examples/cumle` (4 words) | `target/release/examples/cumle "Kitaplarımızdan önemli örnekler okuduk."` | 0.16 s, 0.16 s, 0.18 s (**0.16 s** med) | 0.13–0.15 s / 0.01–0.02 s | — | **64,772 KB** med (64,676–65,440 KB) |
| Cold `examples/hiz` (1 line, 5 tokens) | `target/release/examples/hiz <one_line.txt>` | 0.20 s, 0.18 s, 0.16 s (**0.18 s** med) | 0.14–0.17 s / 0.02 s | 146–192 tok/s (dominated by cold `cumle_tam`) | **72,252 KB** med (72,196–72,288 KB) |
| Corpus `examples/hiz` (2,905 lines / 40,866 tokens) | `target/release/examples/hiz veri/kiyas/cumleler_tam.txt` | 0.78 s, 0.70 s, 0.70 s (**0.70 s** med) | 0.67–0.74 s / 0.02 s | **73,506 tok/s** med (65,014–73,535 tok/s) | **72,884 KB** med (72,712–72,944 KB) |

### 6.2 Stage-by-Stage Cold Initialization Breakdown (Native Rust Release)

Measured via `/proc/self/status` (`VmRSS` / `VmHWM`) and `std::time::Instant` against the exact `kokek` crate at the v0.1 baseline (3 isolated cold-process runs per stage + 5 sequential full-chain runs):

| Stage (Cold) | Underlying Lazy Work | Median Latency | Range | Settled `VmRSS` | Peak `VmHWM` |
| --- | --- | ---: | --- | ---: | ---: |
| Process entry | — | 0.00 ms | — | 2,688 KB | 2,688 KB |
| `Cozumleyici::new()` | `Sozluk::yukle()` — parses 6 `.dict` files (66,770 roots) | **108.4 ms** | 103.7–141.3 ms | 47,960 KB (~46.8 MiB) | **64,868 KB** (~63.3 MiB) |
| First `bolutleme::cumleler()` (isolated) | `kisaltma_tablosu()` — parses `master-dictionary.dict` + `noktali-kisaltmalar.txt` | **4.73 ms** | 4.49–7.33 ms | 48,420 KB (+0.46 MB) | 64,868 KB |
| First `cozumle()` | Allocates 8,192-slot `KELIME_ONBELLEGI` thread-local cache | **0.26 ms** | 0.24–0.36 ms | 49,028 KB (+0.68 MB) | 64,868 KB |
| First `cumle()` (isolated) | `secim_modeli()` — decodes `secim.bin` (164,452 weights → `HizliMap`) | **2.27 ms** | 1.87–3.06 ms | 55,072 KB (+7.1 MB) | 65,284 KB |
| First `govde()` on **inflected-only** word (`kitaplarımızdan`) | Short-circuits (`son_yapim == None`); does not init table | **< 0.01 ms** | 0.00 ms | unchanged | unchanged |
| First `govde()` on **derived** word (`okuyucular`) (isolated) | `govde_taban_haritasi()` — runs a **2nd full `Sozluk::yukle()`**! | **160.5 ms** | 154.4–216.1 ms | **88,072 KB** (+40.1 MB) | **116,924 KB** (~114.2 MiB) |
| First `cumle_tam()` (isolated, after `new()`) | `sozluk_kok_turleri()` (5 `.dict` files) + `secim.bin` + `lemma.bin` + `upos.bin` | **19.90 ms** | 19.85–21.53 ms | **72,372 KB** (~70.7 MiB) | **72,372 KB** (~70.7 MiB) |
| Full chain (`new` → `bolutleme` → `cumle` → `govde(derived)` → `cumle_tam`) | All 4 `.dict` parses + all 3 `.bin` models loaded in one process | **~305 ms** | 289–385 ms | **101,824 KB** (~99.4 MiB) | **124,224 KB** (~121.3 MiB) |

**Warm single-sentence latency (4 words, post-init):**
- `cumle()`: **0.034 ms** median (0.031–0.101 ms)
- `cumle_tam()`: **0.066 ms** median (0.053–0.092 ms)

### 6.3 WASM Cold Startup in Node.js (`v26.13.1`, single probe)

| Operation (`wasm/kokek.js`) | Latency | Notes |
| --- | ---: | --- |
| `await load()` | **138.68 ms** | Compiles & instantiates 3.55 MB `.wasm` + `yukle()` (`Sozluk::yukle()`) |
| First `analyze("kitaplarımızdan")` | **1.12 ms** | Single-word analysis + 4,096-slot cache init |
| First `analyzeText("Kitaplarımızdan önemli örnekler okuduk.")` | **173.80 ms** | Triggers `bolutleme`, `secim_modeli`, AND `govde_taban_haritasi` (2nd full `Sozluk::yukle()`) inside WASM! |
| First `stems(...)` / `searchStems(..., { mode: "stem" })` | **0.69 ms / 0.22 ms** | Warm after `analyzeText` |
| Node process RSS | **139.89 MB** | Includes Node/V8 + WASM linear memory |

---

## 7. Key Baseline Findings Driving v0.3 Architecture

1. **`govde_taban_haritasi()` is the single worst hidden latency & memory cliff:** On native Rust, the first `Analiz::govde()` on any derived word triggers a full second `Sozluk::yukle()`, adding **~161 ms** and nearly **doubling `VmHWM` from 64.9 MB to 117–124 MB**. In WASM, the same duplicate parse hits users on the first `analyzeText()` call (**173.8 ms**).
2. **Startup & RSS are dominated by runtime text parsing and uncompacted hash maps:** Parsing 816 KB of `.dict` text into heap-allocated `String`/`Vec`/`HashMap` structures inflates 0.82 MB of lexicon data to **48.0 MB settled / 64.9 MB peak RSS** (~59×–79× memory expansion) and **~108 ms** startup. Replacing runtime `.dict` parsing with a single zero-copy `&'static CompiledLexicon` (`KKL1`) eliminates all 4 parse paths and directly addresses both the `< 5 ms` load and `< 18 MB` RSS targets.
3. **WASM size is dominated by uncompressed `f32` weights + raw `.dict` text (and a duplicate `master-dictionary.dict` segment):** `wasm/kokek_wasm.wasm` is **3,549,457 B** (`3.39 MiB`) raw / **2,377,138 B** (`2.27 MiB`) gz9 even with `--no-default-features`. Full-parity zero-copy `lexicon.kkl1` (all 6 dicts) + `secim.kkm1` (`i16`, unpruned) + code lands at **`~3.53 MB` raw / `~2.11 MB` gz9** (-11.3% wire size, `< 2 ms` load, >40 MB linear-memory savings); reaching the **`< 2.2 MB raw`** target uses the format-compatible **WASM-slim** profile (`FLAG_INCLUDES_CORPUS_PROPER = 0` + J7/magnitude-pruned `secim.kkm1`, yielding `~2.18 MB` raw / `~1.25 MB` gz9; see `docs/specs/binary-formats.md` §5.2 and `docs/specs/core-engine.md` §5.3/S8).
4. **Core safety is already clean, but bindings carry panic/unsafe debt:** `src/*.rs` has `0 unsafe` and only `3` production `.unwrap()`s, whereas `python/src/lib.rs` has `26` `RwLock::unwrap()`s and `wasm/src/lib.rs` has `10` production `Mutex::unwrap()`s plus `61` production `unsafe` occurrences (`29` attrs, `20` fns, `12` blocks).
