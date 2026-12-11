# `kokek` v0.3 Engineering Benchmarks (Before / After)

> **Historical record (v0.3, November 2026):** Kept for engineering history; for current `0.5.0` numbers see [docs/olcumler.md](../olcumler.md) / [docs/benchmarks.md](../benchmarks.md).

Reproducible before/after engineering evaluation comparing the frozen v0.1 baseline (see [`BASELINE.md`](BASELINE.md)) against the completed `v0.3-arch` tree (Slices S1–S8, independently audited on a quiet single core).

Every number in this report is directly measured against the live `v0.3-arch` tree or traced to its exact Slice S8 verification run. Baseline academic tables live in the separate paper repository.

---

## 0. Measurement Environment & Scope

| Property | Value |
|---|---|
| Baseline commit / tag | v0.1 baseline ([`BASELINE.md`](BASELINE.md)) |
| Measured v0.3 branch | `v0.3-arch` final S1–S8 (`KKL1`, `KKM1`, CSR automaton, `generate`/`attach`/`UdFeats`, `s8-infra`, `s8-upos`, `s8-perf`, `s8-j7`, `s8-j2`, `s8-j1`, `s8-wasm-slim`, `s8-informal`, `s8-suggest`, `s8-cli`, `s8-bindings`) |
| OS / Kernel | Linux 7.3.5-2-cachyos (`x86_64`, PREEMPT_DYNAMIC) |
| CPU / RAM | 11th Gen Intel(R) Core(TM) i5-11400H @ 2.70 GHz / 15 GiB RAM |
| Toolchains | `rustc 1.99.1`, `cargo 1.99.1`, Node.js `v26.13.1`, Python `3.12.16` |

> **Methodology notes:** All final S8 timing benchmarks run on a quiet CPU pinned to a single logical core (`taskset -c 5`) across **5 independent cold processes**, reporting **median `[min–max]`** alongside `Max RSS` (`/usr/bin/time -v`), `VmHWM` (`/proc/self/status`), and deterministic hardware counters (`perf stat -e instructions:u,cycles:u,branches:u,branch-misses:u`). Rows marked *(S6 isolated cold-chain)* were measured in isolated cold-process harnesses on the same `KKL1`/`KKM1` zero-copy load path and are kept for direct comparison with [`BASELINE.md`](BASELINE.md).

---

## 1. Before / After Performance & Footprint Summary

### 1.1 Headline Comparison (v0.1 Baseline vs Final `v0.3-arch` S1–S8)

| Benchmark / Workload | Baseline | `v0.3-arch` (Final S1–S8) | Improvement |
|---|---:|---:|---:|
| Cold `Analyzer::new()` (`default = []`, `MIT OR Apache-2.0`) | `108.4 ms` / `64.9 MB` `VmHWM` | **`0.622 ms`** `[0.594–0.655]` (5× cold) / `3.48–3.61 MB` `VmHWM`\* | **~174× faster**, **~18× lower RSS** |
| Cold `Analyzer::new()` (`--features ud`) | *(bundled in default v0.1)* | **`0.590 ms`** `[0.578–0.650]` (5× cold) | Sub-millisecond zero-copy init |
| Cold `tokenize::sentences()` *(S6 isolated)* | `4.73 ms` | **`8.1 µs`** | **584× faster** |
| Cold `stem("okuyucular")` *(S6 isolated)* | `160.5 ms` / `116.9 MB` `VmHWM` | **`0.8 µs`** / **`4.69 MB`** `VmHWM` | **~200,000× faster**, **24.9× lower RSS** |
| Default cold chain (`default = []`, 0 CC BY-SA weights) *(S6 isolated)* | *(not isolated in v0.1; `ud` always on)* | **`0.99–1.08 ms`** / **`6.55–6.63 MB`** `VmHWM` | Sub-millisecond cold start, `< 7 MB` RSS |
| Full cold UD chain (`new` → `tok` → `analyze` → `stem` → `disambig` → `upos`) *(S6 isolated)* | `~305 ms` / `124.2 MB` `VmHWM` | **`1.13–1.33 ms`** / **`8.72–8.82 MB`** `VmHWM` | **~230–269× faster**, **~14× lower RSS** |
| Corpus throughput (`examples/hiz`, 40,866 tok, `--features ud`, 5× `taskset -c 5`) | `73,506 tok/s` (`0.70 s` wall, `72.9 MB` RSS) | **`94,103 tok/s`** `[82,410–96,531]` (**`0.43 s`** wall `[0.42–0.50]`, **`14.05 MiB`** `Max RSS`)† | **+28.0% tok/s**, **-38.6% wall**, **5.1× lower RSS** |
| Full-parity WASM artifact (`wasm/kokek_wasm.wasm`, `wasm-release`) | `3,549,457 B` raw / `2,377,138 B` `gzip -9` | **`3,638,252 B`** raw / **`2,164,318 B`** `gzip -9`‡ | **-9.0% `gzip -9`** (`-213 KB` wire, incl. S7+S8 APIs) |
| **Slim WASM artifact** (`wasm/kokek_wasm_slim.wasm`, `τ = 1.45`) | *(not available in v0.1)* | **`2,192,607 B`** raw (`< 2.2 MB`) / **`1,116,522 B`** `gzip -9` | **-38.2% raw** / **-53.0% `gzip -9`** vs baseline (**-39.7% / -48.4%** vs full) |
| WASM Node.js cold `load()` (5× `taskset -c 5`, Full / Slim) | `138.68 ms` (`139.89 MB` RSS) | **`9.21 ms`** (`70.78 MiB` RSS) / **`8.10 ms`** (`66.79 MiB` RSS) | **15.1× / 17.1× faster**, **~2.0× lower RSS** |
| WASM Node.js first `analyzeText()` (5× `taskset -c 5`, Full / Slim) | `173.80 ms` | **`2.58 ms`** / **`2.55 ms`** | **67.4× / 68.0× faster** |
| WASM Node.js `resetDictionary()` (5× `taskset -c 5`, Full / Slim) | `~138 ms` *(6-dict reparse)* | **`0.070 ms`** / **`0.069 ms`** *(O(1) overlay drop)* | **~1,980× faster** |

*\*Cold `Analyzer::new()` isolated `VmHWM` (`3.48–3.61 MB`) reflects lexicon + `secim.kkm1` zero-copy load only; running the full `bench_v03` suite (which loads `kelimeler_tam.txt` + `cumleler_tam.txt` into memory) peaks at `23.50 MiB` (`default`) / `26.20 MiB` (`--features ud`).*  
*†Final `examples/hiz --features ud` runs the **2nd-order `beam = 8` Viterbi UPOS decoder** (`+0.165 pp` 4-treebank UPOS accuracy over v0.1/S7 greedy) and noise-augmented `V3Pruned` `secim.kkm1`, yet still beats baseline wall time by `-38.6%` (`0.70 s → 0.43 s`) and S7 throughput (`75,632 tok/s`) by `+24.4%` thanks to `s8-perf` + `s8-j7`.*  
*‡Full-parity `kokek_wasm.wasm` (`3,638,252 B` raw / `2,164,318 B` `gzip -9`) includes all v0.3 exports (`generate`, `attach`, `restoreDiacritics`, `syllabify`, `splitCompound`, `udFeats`, `Informal` mode, `suggest()`), structured error ABI (`kokek_last_error_*`), and all legacy Turkish C ABI aliases, built with `-C link-arg=--strip-all -C link-arg=--compress-relocations -C panic=abort -C opt-level=z -C codegen-units=1 -C lto=fat`.*

### 1.2 Native Single-Core Throughput & Hardware Counters (`examples/bench_v03` & `perf stat`)

Measured across **5 independent processes** pinned via `taskset -c 5` on `veri/kiyas/cumleler_tam.txt` (`40,866` tokens) and `veri/kiyas/kelimeler_tam.txt` (`77,409` words):

| Workload | Profile | Median Latency `[min–max]` | Median Throughput `[min–max]` | `perf stat` (`instructions:u` / `cycles:u` / `branches:u` / `branch-misses:u`) |
|---|---|---:|---:|---|
| `Analyzer::new()` (cold first init) | `default` | `0.622 ms` `[0.594–0.655]` | — | — |
| `Analyzer::new()` (cold first init) | `ud` | `0.590 ms` `[0.578–0.650]` | — | — |
| `analyze` (`77,409` words) | `default` | `320.65 ms` `[317.21–325.41]` | **`241,411 words/s`** `[237,882–244,030]` | *(163,112-word `olc_kume kume.tsv`: `10.044B` insn = `61,575`/word, `-44.9%` vs S7)* |
| `disambiguate` (`40,866` tok) | `default` | `109.86 ms` `[107.84–121.40]` | **`371,983 tok/s`** `[336,613–378,953]` | **`788.06M`** (`19,284`/tok, **`-44.4%`** vs S7 `1,416.2M`) / `556.30M` / `149.97M` / `9.11M` |
| `analyze_text` (`40,866` tok) | `default` | `114.27 ms` `[112.76–124.06]` | **`357,641 tok/s`** `[329,419–362,410]` | **`771.16M`** (`18,870`/tok, **`-44.2%`** vs S7 `1,383.1M`) / `551.10M` / `146.38M` / `9.04M` |
| `analyze_text` (`40,866` tok, full UD) | `ud` | `412.20 ms` `[402.42–426.75]` | **`99,141 tok/s`** `[95,760–101,550]` | **`2,109.82M`** (`51,628`/tok) / `1,863.28M` / `418.22M` / `30.39M` |
| `examples/hiz` (`40,866` tok, full UD) | `ud` | `0.43 s` wall `[0.42–0.50]` | **`94,103 tok/s`** `[82,410–96,531]` | **`2,125.36M`** (`52,008`/tok) / `1,886.54M` / `422.11M` / `30.46M` (`14,392 KB` `Max RSS`) |
| `stem` (`10,000` words) | `default` | `38.63 ms` `[38.07–44.06]` | **`258,867 words/s`** `[226,964–262,707]` | — |
| `generate` (`3,000` forms) | `default` | `3.21 ms` `[3.16–3.30]` | **`933,950 forms/s`** `[910,033–950,619]` | — |
| `restore_diacritics` (`920` tok) | `default` | `3.47 ms` `[3.24–3.53]` | **`265,428 tok/s`** `[260,695–284,308]` | — |
| `suggest()` (`4,000` typos, uncached) | `default` | **p50 `0.383 ms`** (p95 `4.463 ms`) | **Top-1 `73.33%` / Top-5 `90.65%`** | `0 B` extra binary (`TrMor2018 <DOC>` test, `CacheConfig::Disabled`) |

### 1.3 Node.js WASM 5-Process Measurement (Full vs Slim `τ = 1.45`, `taskset -c 5`)

Measured across 5 independent fresh Node.js `v26.13.1` processes pinned to core 5 (`analyzeText("Türkiye'nin dört bir yanından gelen öğrencilerimiz yeni projelerini sundu.")`, `addDictionary("hede [P:Noun]")` → `resetDictionary()`, and `suggest("ktiap", 5)` → `kitap` at distance `0.80`):

| Metric (5 independent processes) | Full (`kokek_wasm.wasm`) | Slim (`kokek_wasm_slim.wasm`, `τ = 1.45`) | Delta (Slim vs Full) |
|---|---:|---:|---:|
| Binary size (raw / `gzip -9`) | `3,638,252 B` / `2,164,318 B` | **`2,192,607 B`** / **`1,116,522 B`** | **`-39.73%` raw** / **`-48.41%` gz9** |
| Embedded `rootCount` | `66,770` | `40,080` | `-40.0%` |
| Cold `load()` median `[min–max]` | `9.21 ms` `[8.80–9.33]` | **`8.10 ms`** `[7.98–8.31]` | **`-12.0%`** |
| First `analyzeText()` median `[min–max]` | `2.58 ms` `[2.57–2.67]` | **`2.55 ms`** `[2.55–2.60]` | `-1.0%` |
| `resetDictionary()` median `[min–max]` | `0.070 ms` `[0.068–0.074]` | **`0.069 ms`** `[0.067–0.075]` | O(1) overlay drop |
| `suggest("ktiap", 5)` cold / warm med | `8.63 ms` / `2.34 ms` | **`8.36 ms`** / `2.49 ms` | `-3.0%` cold |
| WASM linear memory (`arrayBuffers`) | `3.60 MiB` | **`2.22 MiB`** | **`-38.3%`** |
| Process `RSS` / `VmHWM` median | `70.78 MiB` / `70.88 MiB` | **`66.79 MiB`** / **`66.90 MiB`** | **`-3.99 MiB`** |

### Why the Gains Happen

1. **Zero-copy `KKL1` lexicon (`data/lexicon.kkl1` / `lexicon_slim.kkl1`):** Eliminates all 4 duplicate runtime `.dict` parses from v0.1, reducing lexicon load heap allocation from `48.0–124.2 MB` to **`0 B`**.
2. **Zero-copy `KKM1` `i16` quantized models (`data/*.kkm1`):** Replaces headerless `(u64, f32)` `.bin` streams decoded into heap `HashMap`s with 2-level Radix-16 prefix-elided sorted buckets read directly from `.rodata` (`0 B` heap allocation, single-cache-line lookup, `i32` integer inner-loop scoring).
3. **Static `.rodata` CSR automaton + `PACKED_CLASS_EDGES` bitsets (`s8-perf`):** Eliminates per-node `Vec<Gecis>` allocations, jumps straight to matching edges via `u64::trailing_zeros`, uses byte-level UTF-8 pattern matching and zero-allocation Turkish lowercasing (`kucult_cow`), and replaces string hashes with compile-time `MORPHEME_FX`, cutting single-word instructions by **`-44.9%`** and default disambiguation instructions by **`-44.4%`** (combined with `V3Pruned`).
4. **Ablation-pruned `FeatureSchema::V3Pruned` (`s8-j7`) & noise-augmented training (`s8-j1`) + confidence-gated `FlexiblePolicy` (`s8-j2`):** Drops 10 noisy L4/L5 templates and the whole-sentence `AdayBaglami` pre-pass (`-5.18%` instructions), closes mixed-diacritic and 100% ASCII drops by `+1.55–1.67 pp` on `TrMor2018` and `+1.38–1.58 pp` on `UD 2.18` (incl. OOD `IMST`), while keeping clean accuracy intact.
5. **Structured 2nd-order Viterbi UPOS (`s8-upos`):** Decomposes `upos_ozellikleri` into cached token emissions + transitions (`beam = 8`, `i32`/`i64` DP), lifting 4-treebank UD UPOS accuracy from `91.224%` to **`91.389%`** while staying `< 14.5 MiB` RSS.
6. **Zero-dependency CLI (`kokek-cli`) & new core capabilities (`Informal`, `suggest()`):** Adds an 8-subcommand zero-dep CLI (`analyze`, `stem`, `root`, `generate`, `attach`, `restore`, `suggest`, `inspect`), colloquial/social-media normalization (`AnalysisMode::Informal`), and zero-extra-byte weighted Damerau-Levenshtein spellcheck (`Analyzer::suggest()`) directly over `KKL1` + CSR.

---

## 2. Binary Artifact & Storage Footprint (`data/`)

All v0.3 binary artifacts are deterministic, little-endian, IEEE 802.3 CRC-32 checksummed, schema-validated, and tracked in `data/BINARY.sha256` (full), `data/SLIM.sha256` (slim), and `data/MODELLER.sha256` (legacy `f32` `.bin` training sources).

| Artifact | Feature / License | Source / Legacy `.bin` Raw (`gz9`) | `v0.3-arch` Binary Raw (`gz9`) | Raw Delta | Entries / Roots | CRC-32 | Runtime Heap |
|---|---|---:|---:|---:|---:|---|---:|
| `data/lexicon.kkl1` | `default = []` / `Apache-2.0` | `817,143 B` (`246,800 B`) *(text, 64.9–124.2 MB heap)* | **`1,799,760 B`** (`649,629 B`) | Precompiled SoA | `66,770` roots / `68,499` stems | `0x2425d408` | **`0 B`** |
| `data/lexicon_slim.kkl1` | `slim` / `Apache-2.0` | `5` verified dicts *(no `proper-from-corpus`)* | **`1,185,880 B`** (`432,873 B`) | **-34.1%** vs full | `40,080` roots / `42,671` stems | `0xb8e3240a` | **`0 B`** |
| `data/secim.kkm1` (`V3Pruned` + J1) | `default = []` / `MIT` | `1,986,348 B` (`1,914,361 B`) | **`1,459,440 B`** (`1,356,471 B`) | **-26.5%** | `165,529` weights | `0x5b8a5f2b` | **`0 B`** |
| `data/secim_slim.kkm1` (`τ = 1.45`) | `slim` / `MIT` | `1,459,440 B` (`1,356,471 B`) *(full `kkm1`)* | **`627,664 B`** (`525,724 B`) | **-57.0%** vs full `kkm1` | `61,557` weights (`37.2%`) | `0xc563191e` | **`0 B`** |
| `data/lemma.kkm1` | Opt-in `ud` / `CC BY-SA 4.0` | `1,408,632 B` (`1,350,911 B`) | **`1,074,296 B`** (`976,374 B`) | **-23.7%** | `117,386` weights | `0x99ab2f49` | **`0 B`** |
| `data/upos.kkm1` (`Viterbi2` sync) | Opt-in `ud` / `CC BY-SA 4.0` | `2,371,668 B` (`1,689,646 B`) | **`1,624,584 B`** (`1,316,050 B`) | **-31.5%** | `112,055` feats / `197,639` post. | `0x60f5878d` | **`0 B`** |
| **Total 3 Full Models (`*.kkm1` vs `*.bin`)** | — | **`5,766,648 B`** (`4,954,918 B`) | **`4,158,320 B`** (`3,648,895 B`) | **-27.9% raw / -26.4% gz9** | — | — | **`0 B`** |

---

## 3. Quantization Fidelity & Slim (`τ = 1.45`) Locked Evaluation

### 3.1 `i16` `KKM1` vs `f32` `.bin` Fidelity

Linear `i16` quantization with `i32` inner-loop accumulation preserves full-precision argmax across all production models:

| Evaluation Suite / Verifier | Model Pair | Exact Agreement (`KKM1` vs `f32` `.bin`) | Compiler Synthetic Check (`2,000` groups) |
|---|---|---:|---|
| `TrMor2018 <DOC>` locked test (`b % 10 == 9`) | `secim.kkm1` vs `secim.bin` | **32,784 / 32,784 (100.0000%)** *(all cand. 33,198/33,198)* | `top1=2000/2000 (100.00%)`, `pearson_r=0.99999999` |
| `UD 2.18` 4-treebank test (`BOUN`, `IMST`, `Kenet`, `Penn`) | `upos.kkm1` vs `upos.bin` | **49,636 / 49,637 (99.9980%)** *(`+1` correct on Penn, `p=1.0`)* | `top1=2000/2000 (100.00%)`, `pearson_r=0.99999999` |
| `UD 2.18` BOUN + Kenet + Penn test | `lemma.kkm1` vs `lemma.bin` | **40,082 / 40,082 (100.0000%)** | `top1=2000/2000 (100.00%)`, `pearson_r=1.00000000` |
| Slim analysis model (`|w| >= 1.45`) | `secim_slim.kkm1` vs pruned `f32` | — | `top1=2000/2000 (100.00%)`, `pearson_r=1.00000000` |

### 3.2 Final Slim Profile (`τ = 1.45`, `2,192,607 B` WASM) Locked Test & OOD `UD 2.18`

After `Informal` and `suggest()` were wired into WASM (`s8-bindings`), `-80.7 KB` of WASM code/linker optimization plus shifting the pruning threshold from `τ = 1.30` (`67,619` weights) to **`τ = 1.45`** (`61,557` weights) kept `kokek_wasm_slim.wasm` under `2.2 MB` (`2,192,607 B` raw / `1,116,522 B` `gzip -9`). Direct measurement of final `τ = 1.45` against full-parity `v0.3-arch`:

| Suite & Condition | Metric | Full (`lexicon` + `secim`) | Slim (`τ = 1.45`) | Δ (Slim − Full) | Paired McNemar (`b, c, p`) | Δ vs `τ = 1.30` |
|---|---|---:|---:|---:|---|---:|
| `TrMor2018 <DOC>` test (`32,784` tok) — `Strict 0%` | Root / `tam_uyum` / `tam_siki` | `95.827%` / `93.790%` / `90.807%` | `93.393%` / `91.212%` / `88.772%` | `-2.434` / `-2.578` / `-2.035 pp` | Root `b=25, c=823, p=8.04e-208` | `-0.021` / `-0.009` / `-0.006 pp` |
| `TrMor2018 <DOC>` test — `Flex 50%` (seed 42) | Root / `tam_uyum` / Corrupted Surf. | `94.946%` / `92.869%` / `96.295%` | `92.481%` / `90.273%` / `93.663%` | `-2.465` / `-2.596` / `-2.632 pp` | Root `b=78, c=886, p=2.89e-174` | `-0.024` / `-0.003` / `-0.013 pp` |
| `TrMor2018 <DOC>` test — `Flex 100%` | Root / `tam_uyum` / Corrupted Surf. | `94.641%` / `92.567%` / `97.026%` | `92.066%` / `89.870%` / `94.249%` | `-2.574` / `-2.696` / `-2.777 pp` | Root `b=114, c=958, p=9.59e-167` | `-0.043` / `-0.034` / `-0.033 pp` |
| **`UD 2.18` 4-treebank micro** (`49,637` MWT / `40,738` alpha) — `0% Strict` | **Lemma** / Root / UPOS | `93.814%` / `90.726%` / `91.389%` | **`93.804%`** / `89.091%` / `91.339%` | **`-0.010`** / `-1.635` / `-0.050 pp` | **Lemma `b=17, c=21, p=0.6271`** | **`0.000`** / `+0.017` / `-0.002 pp` |
| **`UD 2.18` `IMST` [OOD]** (`9,750` MWT / `7,800` alpha) — `0% Strict` | **Lemma** / Root / UPOS | `95.026%` / `93.654%` / `90.062%` | **`95.000%`** / `92.115%` / `89.979%` | **`-0.026`** / `-1.538` / `-0.082 pp` | **Lemma `b=1, c=3, p=0.6250`** | **`0.000`** / `+0.051` / `0.000 pp` |
| **`UD 2.18` 4-treebank micro** — `0% Flex` | **Lemma** / Surface / UPOS | `93.593%` / `99.750%` / `91.283%` | **`93.618%`** / `99.789%` / `91.230%` | **`+0.025`** / **`+0.039`** / `-0.052 pp` | Lemma `b=31, c=21, p=0.2116` | **`0.000`** / `0.000` / `-0.002 pp` |
| **`UD 2.18` 4-treebank micro** — `50% Flex` (seed 42) | **Lemma** / Root / UPOS | `92.881%` / `89.997%` / `91.075%` | **`92.616%`** / `88.301%` / `91.029%` | **`-0.265`** / `-1.696` / `-0.046 pp` | Lemma `b=47, c=155, p=1.15e-14` | **`+0.007`** / `+0.022` / `-0.002 pp` |
| **`UD 2.18` `IMST` [OOD]** — `50% Flex` (seed 42) | **Lemma** / Root / UPOS | `94.103%` / `93.000%` / `89.713%` | **`93.487%`** / `91.295%` / `89.682%` | **`-0.615`** / `-1.705` / `-0.031 pp` | Lemma `b=3, c=51, p=2.92e-12` | **`0.000`** / `+0.051` / `0.000 pp` |

> **Takeaway:** Raising `τ` from `1.30` to `1.45` costs at most `0.043 pp` on `TrMor2018` (`-0.021 pp` Strict root, `-0.009 pp` Strict `tam_uyum`) and `0.000 pp` / `+0.007 pp` on `UD 2.18` 4-treebank micro lemma; `~95%` of the Full→Slim gap on `TrMor2018` comes from omitting the 26,690 unverified `proper-from-corpus.dict` proper nouns, not from weight pruning.

---

## 4. Zemberek 0.17.1 Golden Candidate Parity (`olc_kume`)

Every slice (`S1`–`S8`, re-verified at the final v0.3 state) passed the hard 100.00% `AnalysisMode::Strict` parity invariant against Zemberek 0.17.1 with zero extra and zero missing analyses across all four primary golden suites, plus exact baseline preservation across all three secondary reference suites:

| Suite | Words | Exact Set Match | Exact % | True Positives | Extra (FP) | Missing (FN) |
|---|---:|---:|---:|---:|---:|---:|
| `veri/kume.tsv` | 163,112 | 163,112 | 100.00% | 269,957 | 0 | 0 |
| `veri/fiil_kume.tsv` | 757,193 | 757,193 | 100.00% | 1,020,261 | 0 | 0 |
| `veri/isim_tur_kume.tsv` | 207,004 | 207,004 | 100.00% | 231,154 | 0 | 0 |
| `veri/fiil_tur_kume.tsv` | 166,391 | 166,391 | 100.00% | 255,575 | 0 | 0 |
| **4-Suite Core Total** | **1,293,700** | **1,293,700** | **100.00%** | **1,776,947** | **0** | **0** |
| `veri/trmor_kume.tsv` *(secondary)* | 77,409 | 77,390 | 99.98% | 110,459 | 16 | 8 |
| `veri/kapali_kume.tsv` *(secondary)* | 88,515 | 88,508 | 99.99% | 11,343 | 0 | 7 |
| `veri/sayi_kume.tsv` *(secondary)* | 23,315 | 23,295 | 99.91% | 5,684 | 5 | 16 |

`perf stat` on `olc_kume veri/kume.tsv` (`taskset -c 5`): **`10,043,656,339 instructions:u`** (`61,575 insn/word`, **`-44.9%`** vs pre-`s8-perf` `18.24B`), `5,963,612,996 cycles:u`, `2,183,273,253 branches:u`, `71,737,025 branch-misses:u`, `1.383 s` elapsed.

---

## 5. Structural Quality, Safety & License Boundary Audit

| Quality Dimension | Baseline | `v0.3-arch` (Final S1–S8 verified) |
|---|---|---|
| Runtime external deps (`kokek-core` & `kokek-cli`) | 0 (monolithic single crate) | **0** in `kokek-core` (`default`, `ud`, `slim`; `serde`/`rayon` opt-in, `proptest` dev-only); **0 external deps** in `kokek-cli` (only `kokek-core`) |
| `unsafe` code policy across workspace | Unenforced (61 prod tokens in `wasm`) | **`#![forbid(unsafe_code)]`** on `kokek-core`, `kokek`, `kokek-compiler`, `kokek-cli`, `kokek-tantivy`, and `kokek-py`; **`#![deny(unsafe_code)]`** on `kokek-wasm` with `unsafe` isolated to `abi.rs` (**7/7 Miri `-Zmiri-strict-provenance`** PASS on `abi::tests`) |
| Production `.unwrap()` / `.expect()` | 3 prod in core, 26 in `python`, 10 in `wasm` (39 total) | **`0`** across `kokek-core` (`default`/`ud`/`slim`), `kokek-compiler`, `kokek-cli` (`--bins` `default`/`ud`/`slim`), `kokek-tantivy`, `kokek-wasm` (`full`/`slim`), and `kokek-py` (`-D clippy::unwrap_used -D clippy::expect_used`) |
| Module architecture in `kokek-core` | 2 monoliths (`src/lib.rs` 2,596 L, `src/secim.rs` 2,214 L) | **0-cycle 12-module DAG** (`types`, `error`, `phonology`, `lexicon`, `automaton`, `tokenize`, `disambig`, `ud`, `generate`, `normalize` [incl. `informal`, `suggest`], `analyze`, `tr`) |
| Thread safety & cloning | `OnceLock` + `thread_local!`; `sozluk_sifirla` reparsed 6 dicts | **`Clone + Send + Sync`** compile-time asserted on `Analyzer` & `AnalyzerBuilder`; O(1) clone and O(1) `reset_dictionary()` |
| Default license boundary | `ud` enabled by default (`CC BY-SA 4.0` mixed in) | Pure permissive **`default = []` (`MIT OR Apache-2.0`)** (`lexicon.kkl1` Apache-2.0 + `secim.kkm1` MIT); `ud` (`CC BY-SA 4.0`) strictly opt-in; rule-based `UdFeats`, `Informal`, `suggest()`, `kokek-cli` all `MIT OR Apache-2.0` |
| Clippy & Rustdoc gates | 6 unique clippy warnings | **0 warnings** across all feature matrices (`default`, `ud`, `slim`, `all-features`), `wasm32` (`no-default-features` + `slim`), and `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` |
| Automated test coverage (final S8) | 66 default / 61 `--no-default-features` | **159/159** workspace default, **167/167** `--features ud`, **67/67** `kokek-core --lib --features slim`, **16/16** `kokek-wasm --lib --features slim`, **13/13** `kokek-cli --features slim`, **79/79** `kokek-core --all-features` (74 unit + 5 `proptest`), **19/19** Python (17 core + 2 `kokek.compat` + 100% `.pyi` AST/runtime sync), **19/19** WASM Node.js (`9` full + `9` slim + `1` isolated `npm pack`), **7/7** Miri (`abi::tests`) |
| Tantivy retrieval smoke (`kokek-tantivy --example kiyas`) | Verified | Clean Turkish: selective **`24/25`** (96.0% R / 100.0% P), two-stage **`25/25`** (100.0% R / 92.6% P); ASCII queries: **`14/14`** (100.0% R / 100.0% P vs Snowball `35.7%`) |

---

## 6. Reproducing These Measurements

```bash
# 1. Verify binary checksums (full + slim + legacy .bin) & zero external runtime deps
./tools/modelleri-egit.sh --verify-only
sha256sum -c data/SLIM.sha256
cargo run --release -p kokek-compiler -- verify --kkl1 data/lexicon_slim.kkl1
cargo run --release -p kokek-compiler -- verify --kkm1 data/secim_slim.kkm1 --kind analysis
cargo tree -p kokek-core --edges normal --depth 1
cargo tree -p kokek-core --edges normal --depth 1 --features slim
cargo tree -p kokek-cli --edges normal --depth 1

# 2. Static quality, safety, wasm32 & test gates (default, ud, slim, all-features, Miri)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --features ud -- -D warnings
cargo clippy -p kokek-core -p kokek-cli -p kokek-wasm --all-targets --features slim -- -D warnings
cargo clippy -p kokek-core -p kokek-compiler -p kokek-tantivy -p kokek-wasm --lib -- -D warnings -D clippy::unwrap_used -D clippy::expect_used
cargo clippy -p kokek-cli --bins -- -D warnings -D clippy::unwrap_used -D clippy::expect_used
cargo clippy --manifest-path python/Cargo.toml --all-targets -- -D warnings -D clippy::unwrap_used -D clippy::expect_used
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo check -p kokek-core --no-default-features --target wasm32-unknown-unknown
cargo check -p kokek-core --no-default-features --features slim --target wasm32-unknown-unknown
cargo test --workspace
cargo test --workspace --features ud
cargo test -p kokek-core --lib --features slim
cargo test -p kokek-wasm --lib --features slim
cargo test -p kokek-cli --features slim
cargo test -p kokek-core --all-features
MIRIFLAGS="-Zmiri-strict-provenance" cargo +nightly miri test -p kokek-wasm --lib abi::tests

# 3. Single-core throughput, hardware counters & suggest() benchmark
cargo build --release --example hiz --features ud
cargo build --release --example bench_v03
cargo build --release --example bench_v03 --features ud
for i in 1 2 3 4 5; do
  taskset -c 5 /usr/bin/time -v target/release/examples/hiz veri/kiyas/cumleler_tam.txt
done
taskset -c 5 perf stat -e instructions:u,cycles:u,branches:u,branch-misses:u \
  target/release/examples/hiz veri/kiyas/cumleler_tam.txt
taskset -c 5 cargo test --release -p kokek-core --lib \
  benchmark_trmor2018_four_categories -- --ignored --nocapture

# 4. Zemberek 0.17.1 4-suite golden parity (1,293,700 words) & Slim τ=1.45 evaluation
cargo build --release -p kokek-train --bin olc_kume
for f in veri/kume.tsv veri/fiil_kume.tsv veri/isim_tur_kume.tsv veri/fiil_tur_kume.tsv; do
  taskset -c 5 target/release/olc_kume "$f"
done
cargo build --release -p kokek-train --features train --bin j2_olc
target/release/j2_olc slim-test-trmor veri/trmor/trmor2018.train \
  data/lexicon.kkl1 data/secim.kkm1 data/lexicon_slim.kkl1 data/secim_slim.kkm1
target/release/j2_olc slim-test-ud \
  data/lexicon.kkl1 data/secim.kkm1 data/lexicon_slim.kkl1 data/secim_slim.kkm1 \
  veri/ud/BOUN-test.conllu veri/ud/IMST-test.conllu veri/ud/Kenet-test.conllu veri/ud/Penn-test.conllu

# 5. Full + Slim WASM build, size gate (< 2.2 MB), Node.js tests, Python & CLI inspect
./tools/wasm.sh
(cd wasm && node --test test_kokek.mjs)
maturin develop --release --manifest-path python/Cargo.toml && pytest python/tests
cargo run --release -p kokek-tantivy --example kiyas
cargo run --release -p kokek-cli -- inspect data/lexicon.kkl1
cargo run --release -p kokek-cli -- inspect data/secim_slim.kkm1
```
