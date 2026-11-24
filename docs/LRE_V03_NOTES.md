# `kokek` v0.3 Journal Expansion Notes (*Language Resources and Evaluation* — LRE)

> **Boundary Notice:** The SIGTURK 2027 conference manuscript in `makale/sigturk/` is frozen at commit `430af6a` (tag `sigturk-2027-taslak`) and MUST remain untouched. This document records the completed v0.3 systems contributions (Slices S1–S8) and the seven completed Slice S8 empirical experiments for a subsequent journal expansion targeting *Language Resources and Evaluation (LRE)*.

Related specifications and baselines: [`BASELINE.md`](BASELINE.md) · [`V03_BENCHMARKS.md`](V03_BENCHMARKS.md) · [`specs/core-engine.md`](specs/core-engine.md) · [`specs/binary-formats.md`](specs/binary-formats.md) · [`ARCHITECTURE.md`](../ARCHITECTURE.md)

---

## 1. Architectural Contributions Landed in v0.3 (S1–S8)

While the SIGTURK 2027 paper established `kokek`'s Zemberek 0.17.1 morphotactic parity, exact-Viterbi disambiguation, asymmetric ASCII tolerance, and extrinsic IR/RAG/classification evaluation, v0.3 transforms `kokek` from a single-crate prototype into a production-grade, zero-copy, bidirectional Turkish language resource:

### 1.1 `KKL1` Zero-Copy Struct-of-Arrays Lexicon (Eliminating 4× Runtime Re-Parsing)
- **Problem in v0.1 (`430af6a`):** The 6 embedded Zemberek `.dict` files (`816,345 B`) and `noktali-kisaltmalar.txt` (`798 B`) were parsed up to four separate times at runtime (`Sozluk::yukle`, `govde_taban_haritasi`, `sozluk_kok_turleri`, and `kisaltma_tablosu`), inflating `< 1 MB` of text into `64.9–124.2 MB` peak RSS (`VmHWM`) and `~305 ms` cumulative cold start.
- **v0.3 Contribution:** `kokek-compiler` compiles all lexicon sources once offline into a deterministic, IEEE 802.3 CRC-32–verified binary image (`data/lexicon.kkl1`, `1,799,760 B` raw / `649,629 B` `gzip -9`; plus verified-only `data/lexicon_slim.kkl1`, `1,185,880 B` raw / `432,873 B` `gzip -9`) backed by a lexicographically sorted UTF-8 string pool, 1,320-bucket Turkish 2-character prefix index, 2-level superblock stem/ASCII tables, bitpacked `u16` root attributes, and sparse extra tables (`extra_ham`, `extra_pron`, `extra_comp`, `extra_vstem`).
- **Measured Impact:** Cold `Analyzer::new()` drops from `108.4 ms` / `64.9 MB` to **`0.622 ms`** `[0.594–0.655]` (`3.48–3.61 MB` isolated `VmHWM`, **~174× faster**, **~18× lower RSS**); cold `tokenize::sentences()` drops from `4.73 ms` to **`8.1 µs`** (**584× faster**); cold derived `stem("okuyucular")` drops from `160.5 ms` / `116.9 MB` to **`0.8 µs`** / **`4.69 MB`** (**~200,000× faster**, **24.9× lower RSS**). Runtime user dictionaries live in an O(1)-cloneable copy-on-write `Arc<OverlayLexicon>`, making `reset_dictionary()` **~1,980× faster** in Node WASM (`~138 ms` → `0.070 ms`).

### 1.2 `KKM1` `i16` Quantized Zero-Copy Perceptron Models (`0.0000–0.0020%` Drift)
- **Design:** Replaces headerless `(u64, f32)` `.bin` streams (`5,766,648 B` raw across final S8 `secim`/`lemma`/`upos`) with versioned, CRC-32 and `schema_hash`-protected **2-Level Radix-16 Prefix-Elided Sorted Buckets** (`data/secim.kkm1` `1,459,440 B`, `data/lemma.kkm1` `1,074,296 B`, `data/upos.kkm1` `1,624,584 B`; total **`4,158,320 B`** raw / **`3,648,895 B`** `gzip -9`, **-27.9% raw**, **`0 B` runtime heap**). Eliding the 16-bit bucket prefix packs `(lo48, i16)` into a single 8-byte `u64` per entry, while `upos.kkm1` packs per-feature postings for all 17 UD tags with zero heap allocations.
- **Quantization Fidelity:** Because `scale > 0.0` is constant across a model, `i32` accumulation of `i16` weights preserves `argmax` identically without float multiplications in the inner loop. Verification against final `f32` `.bin` models confirms **32,784 / 32,784 (100.0000%)** exact agreement on `TrMor2018 <DOC>` test (`secim.kkm1`), **40,082 / 40,082 (100.0000%)** on `UD 2.18` BOUN+Kenet+Penn (`lemma.kkm1`), and **49,636 / 49,637 (99.9980%)** on `UD 2.18` 4-treebank test (`upos.kkm1`, `+1` correct token on Penn, `p = 1.000`).

### 1.3 Static `.rodata` CSR Automaton & `s8-perf` Hardware-Guided Hot-Path Optimization
- **Design:** Replaces 1,793 lines of imperative `Vec<Gecis>` graph builders with a read-only CSR automaton in `.rodata` (`129` `#[repr(u8)]` states, 8-byte `Edge` records with `first_class[2]` + `min_len`, 222 deduplicated templates, `PronounMask(u64)`), plus `s8-perf`'s 5-stage `perf stat`/`perf record`-driven optimizations: `PACKED_CLASS_EDGES` `u64` bitset edge jumping (`trailing_zeros`), byte-level UTF-8 `eslestir`, zero-allocation Turkish lowercasing (`kucult_cow`), compile-time `MORPHEME_FX: [u64; 82]`, `FastAdayOzeti`, pipelined `RadixIndex::sum_quantized`, and `Arc`-shared thread-local cache reuse.
- **Impact:** Cuts single-word analysis instructions (`olc_kume veri/kume.tsv`) by **`-44.95%`** (`18.24B → 10.04B` `instructions:u`), default `disambiguate` instructions by **`-44.35%`** combined with `V3Pruned` (`1,416.2M → 788.1M`, **`371,983 tok/s`**), and lifts full UD `examples/hiz` (even with 2nd-order Viterbi UPOS enabled) to **`94,103 tok/s`** (`0.43 s` wall, **`-38.6%`** vs baseline `0.70 s`, **`14.05 MiB`** `Max RSS`), while preserving **1,293,700 / 1,293,700 (100.00%, 1,776,947 TP, 0 extra, 0 missing)** Zemberek 0.17.1 `Strict` candidate parity.

### 1.4 Bidirectional `generate()` / `attach()`, Linguistic Primitives & `kokek-cli`
- Separating analysis-only tail pruning (`ANALYZE_REQUIRES_TAIL`) from grammatical guards allows the exact same CSR automaton and phonology engine to power both parsing (`analyze`) and synthesis (`generate(root, pos, morphemes)` + TDK-aware `attach(word, suffix_spec)`), backed by `proptest` UTF-8 panic-freedom, `ExactPolicy ⊆ AsciiPolicy` subset soundness, and **100% bidirectional round-trip consistency**.
- Additional zero-dependency primitives on the same core seam: right-to-left `syllabify()` / `syllabify_strict()`, lexicon-backed `split_compound()`, full-text `restore_diacritics()`, `AnalysisMode::Informal`, and `Analyzer::suggest()`.
- **`crates/kokek-cli` (`s8-cli`):** Zero-external-dependency CLI binary (`kokek`, only `kokek-core`, `#![forbid(unsafe_code)]`, 0 prod `.unwrap()`/`.expect()`, clean `BrokenPipe` exit `0`) exposing 8 subcommands (`analyze`, `stem`, `root`, `generate`, `attach`, `restore`, `suggest`, `inspect`) with `text` / `tsv` / `json` (NDJSON on `stdin`).

### 1.5 Rule-Based `UdFeats`, License Separation & Cross-Channel Hardening
- Deterministic `Analysis::to_ud_feats()` maps `(Pos, &[Morpheme])` into canonical UD v2 `FEATS` under pure `MIT OR Apache-2.0`.
- **Compile-Time License Boundary (`ADR-0001`):** `default = []` embeds only `MIT OR Apache-2.0` code + `Apache-2.0` `lexicon.kkl1` + `MIT` `secim.kkm1`; `CC BY-SA 4.0` UD weights (`lemma.kkm1`, `upos.kkm1`) are strictly opt-in (`features = ["ud"]`). `UD_Turkish-IMST` (`CC BY-NC-SA 4.0`) remains strictly excluded from all training/tuning pipelines.
- **Safety & Bindings:** `#![forbid(unsafe_code)]` on `kokek-core`, `kokek`, `kokek-compiler`, `kokek-cli`, `kokek-tantivy`, and `kokek-py`; `#![deny(unsafe_code)]` on `kokek-wasm` with `unsafe` isolated to `abi.rs` (**7/7 Miri `-Zmiri-strict-provenance`** PASS); **0** production `.unwrap()`/`.expect()` across all crates; full English primary API + Turkish compat aliases across Rust, CLI, Tantivy, Python (`19/19` tests + `kokek.compat` + 100% `.pyi` sync), and WASM (`19/19` Node.js tests covering full, slim, and isolated `npm pack`).

---

## 2. Completed Slice S8 Empirical Results (Experiments 1–7)

All seven experiments defined in [`specs/core-engine.md`](specs/core-engine.md) §4 and [`specs/binary-formats.md`](specs/binary-formats.md) §5.2 have been implemented, tuned strictly on `<DOC>` dev splits, and evaluated on locked test splits while preserving **1,293,700 / 1,293,700 (100.00%, 0 FP, 0 FN)** Zemberek 0.17.1 `Strict` parity and zero data leakage (`handtagged` and `UD_Turkish-IMST` strictly excluded from all training and model selection). Paired two-sided exact McNemar counts are reported as **`b`** (candidate correct, baseline wrong) and **`c`** (baseline correct, candidate wrong).

---

### Experiment 1 (J7): Ablation-Guided Feature Pruning (`FeatureSchema::V3Pruned`)

- **Dev Selection (`TrMor2018 <DOC>` dev, `b % 10 == 8`, `3,329` sentences, `35,547` alpha tokens; 8 epochs, seed `7`, `ESIK = 0.8`):**

| Candidate Schema | `AdayBaglami` Pre-pass | Pruned Weights | `secim.kkm1` Raw (`gz9`) | Dev Root | Dev `tam_uyum` (`Δ`) | Dev `tam_siki` (`Δ`) | McNemar vs `V2Full` (`tam_uyum`) |
|---|---|---:|---:|---:|---:|---:|---|
| `V2Full` *(baseline L5)* | Yes | 163,996 | `1,447,176 B` (`1,347,465 B`) | 96.3541% | 94.2555% *(base)* | 91.0822% *(base)* | baseline |
| `L3` | **No** | 154,591 | `1,371,936 B` (`1,270,385 B`) | 96.3485% | 94.3736% (`+0.118 pp`) | 91.1835% (`+0.101 pp`) | `b=194, c=152, p=2.74e-2` |
| **`L3 + h(63,64)` (`V3Pruned`)** | **No** | **154,523** | **`1,371,392 B`** (`1,268,654 B`) | **96.3597%** | **94.4187% (`+0.163 pp`)** | **91.2370% (`+0.155 pp`)** | **`b=211, c=153, p=2.76e-3`** |
| `L3 + h(63,64,65)` | No | 154,435 | `1,370,688 B` (`1,269,066 B`) | 96.3823% | 94.3624% (`+0.107 pp`) | 91.1835% (`+0.101 pp`) | `b=204, c=166, p=5.43e-2` |
| `L3 + h(63,64) + h(58)` | No | 155,367 | `1,378,144 B` (`1,277,440 B`) | 96.3766% | 94.3933% (`+0.138 pp`) | 91.2201% (`+0.138 pp`) | `b=193, c=144, p=8.83e-3` |

- **Locked Decision & Schema Versioning:** `V3Pruned = L3 + h(63,64)` (31 active + 2 conditional templates; drops 10 noisy L4/L5 templates `h(54,58,59,65..69,94)` and eliminates `AdayBaglami`). `ANALYSIS_SCHEMA_HASH` advances from `V2Full` (`0x02f23d35a1c37bea`) to `V3Pruned` (`0x6cdd901184e25b28`), with `KokekError::SchemaMismatch` drift rejection verified in unit & round-trip tests.
- **Locked Test (`TrMor2018 <DOC>` test, `b % 10 == 9`, `2,905` sentences, `32,784` alpha tokens, at `s8-j7` `eeb7c11`):**
  - Root: `95.8547%` → `95.8303%` (`-0.0244 pp`, `b=43, c=51, p=0.4705`, n.s.)
  - **Compatible Full (`tam_uyum`):** `93.6158%` → **`93.7286%`** (**`+0.1129 pp`**, `b=182, c=145`, **`p = 0.0463`**)
  - **Strict Full (`tam_siki`):** `90.6174%` → **`90.7363%`** (**`+0.1190 pp`**, `b=174, c=135`, **`p = 0.0305`**)
  - `i16` quantization exact agreement: **`32,784 / 32,784` (100.0000%)**.
  - **Efficiency impact:** `-9,929` weights (`-6.04%`), `-79.4 KB` raw (`-5.47%`) / `-85.2 KB` `gzip -9` (`-6.29%`) on clean `secim.kkm1`, and **`-5.18%` `instructions:u`** (`830.3M → 787.3M`) with **`-9.10%` branch-misses** on `bench_v03 --only disambig`. Un-retrained `UD 2.18` UPOS side-effect was `-0.028 pp` (`p = 0.2065`, n.s.), subsequently recovered and surpassed in Experiment 3.

---

### Experiment 2 (J2): Word-Level Confidence-Gated Asymmetric Tolerance (`FlexiblePolicy`)

- **Design (`crates/kokek-core/src/analyze/flexible.rs`):** Replaces the binary sentence gate (`cumle_turkce_harfli`) with continuous token diacritic density $\rho = \text{tr\_tokens} / \max(1, \text{potential\_tokens})$, Pass-0 strict-failure evidence (`kanit_var`), unigram margin gate $s_{\text{ascii}}^* - s_{\text{exact}}^* > \tau(\rho)$, and two wordlist-free structural guards discovered on dev (preventing verified proper-noun overwrite and un-evidenced open→closed-class overwrite such as `su → şu`). Selected on `<DOC>` dev: `FlexiblePolicy::DEFAULT = { rho_clean: 0.65, delta: 2.0, tau_0: 12.0, tau_slope: 40.0, tau_evidence: 0.0, evidence_overrides_clean: true }`.
- **Locked Test (`TrMor2018 <DOC>` test, `32,784` alpha tokens) & `UD 2.18` (`49,637` MWT / `40,738` alpha tokens; `25%`/`50%` averaged over 5 seeds `[42..=46]`, `s8-j2` `1abf70a`, clean `V3Pruned` model):**

| Evaluation Suite & Noise Regime | Primary Metric (Legacy Binary → J2) | Δ (pp) | Corrupted Surface (Legacy → J2) | Paired McNemar (seed 42) |
|---|---|---:|---:|---|
| `TrMor2018 <DOC>` test — `0%` clean | Root `95.733% → 95.733%` / `tam_uyum` `93.564% → 93.564%` | **`+0.0000`** / **`+0.0000`** | — *(0 regressions)* | `b=0, c=0, p=1.0000` |
| `TrMor2018 <DOC>` test — `25%` mixed (5 seeds) | Root `94.483% → 94.733%` / `tam_uyum` `92.334% → 92.598%` | **`+0.2501`** / **`+0.2635`** | `88.39% → 92.42%` (**`+4.03 pp`**) | Root `b=140, c=68, p=6.67e-7` |
| `TrMor2018 <DOC>` test — `50%` mixed (5 seeds) | Root `93.343% → 94.072%` / `tam_uyum` `91.207% → 91.936%` | **`+0.7284`** / **`+0.7290`** | `88.84% → 93.15%` (**`+4.30 pp`**) | Root `b=323, c=81, p=2.64e-35` |
| `TrMor2018 <DOC>` test — `100%` ASCII | Root `92.966% → 92.975%` / `tam_uyum` `90.840% → 90.858%` | `+0.0092` / `+0.0183` | `94.20% → 93.91%` | Root `b=39, c=36, p=0.8176` |
| `UD 2.18` 4-treebank micro — `0%` clean | Lemma `93.613% → 93.615%` / UPOS `91.257% → 91.250%` | **`+0.002`** / `-0.006` | — | Lemma `b=4, c=3, p=1.0000` |
| `UD 2.18` 4-treebank micro — `25%` mixed (5 seeds) | Lemma `92.499% → 92.732%` / UPOS `90.953% → 91.041%` | **`+0.232`** / **`+0.088`** | Surface `+0.241 pp` | Lemma `b=161, c=78, p=8.48e-8` |
| `UD 2.18` 4-treebank micro — `50%` mixed (5 seeds) | Lemma `91.452% → 92.097%` / UPOS `90.728% → 90.939%` | **`+0.645`** / **`+0.210`** | Surface `+0.678 pp` | Lemma `b=357, c=97, p=5.17e-36` |
| **`UD 2.18` `IMST` [OOD]** — `50%` mixed (5 seeds) | Lemma `92.777% → 93.341%` / UPOS `89.532% → 89.672%` | **`+0.564`** / **`+0.139`** | `90.98% → 93.23%` (**`+2.25 pp`**) | Lemma `b=46, c=13, p=1.92e-5` |
| `UD 2.18` 4-treebank micro — `100%` ASCII | Lemma `91.097% → 91.202%` / UPOS `90.876% → 90.884%` | **`+0.106`** / `+0.008` | Surface `+0.106 pp` | Lemma `b=80, c=37, p=8.72e-5` |

- **Diagnostic Finding Motivating J1:** Under clean-only training, morphologically identical homographs (`is`/`iş`, `basina`/`başına`, `kisi`/`kişi`, `kasigi`/`kaşığı`) never compete during training, leaving `100%` ASCII essentially flat under inference gating alone (`+0.009 pp` TrMor) and directly motivating Experiment 3.

---

### Experiment 3 (J1): Noise-Augmented Structured Perceptron Training & Final Model Sync

- **Dev Grid & Recipe Selection (`15` candidates on `<DOC>` dev):** Selected **`m2_d2`** (`--noise-mix 0.80,0.10,0.10 --noise-delta 2.0 --noise-seed 20260801 --noise-mode rotate`, `FeatureSchema::V3Pruned`, 8 epochs, `ESIK = 0.8`; `165,529` pruned weights, `1,459,440 B` raw `secim.kkm1`), applied **exclusively** to `<DOC>` training folds (`b % 10 < 8`; gold alignment `59,712 / 59,878 = 99.723%`). `rotate` outperformed `fixed` by `+0.123 pp` at 50% and `+0.169 pp` at 100%, and `delta = 2.0` aligned training margin with `FlexiblePolicy::DEFAULT.delta = 2.0`. `m2_d2` was the sole candidate passing 100% of core linguistic unit tests without clean regression while advancing `upos.kkm1` to a new overall high after re-synchronization (`BOUN+Kenet+Penn train+dev`, `IMST` excluded).
- **Complete 3-Way Decomposition on Locked Test (`TrMor2018 <DOC>` test `32,784` tok & `UD 2.18` `49,637` MWT / `40,738` alpha; `25%`/`50%` 5 seeds `[42..=46]`):**

| Suite & Noise | Metric | Legacy + Clean (`s8-j7`) | J2 + Clean (`s8-j2`) | **J2 + J1 (`s8-j1`, Final)** | Δ (J1 − J2) | Total Δ (J1 − Legacy) | Paired McNemar (`J1 vs J2`) |
|---|---|---:|---:|---:|---:|---:|---|
| `TrMor <DOC>` `Strict 0%` | Root / `tam_uyum` / `tam_siki` | `95.827` / `93.713` / `90.721%` | `95.827` / `93.713` / `90.721%` | **`95.827` / `93.790` / `90.807%`** | `0.000` / **`+0.076`** / **`+0.085 pp`** | `0.000` / **`+0.076`** / **`+0.085 pp`** | `tam`: `b=127, c=102, p=0.113` |
| `TrMor <DOC>` `Flex 0%` | Root / `tam_uyum` / `tam_siki` | `95.733` / `93.564` / `90.624%` | `95.733` / `93.564` / `90.624%` | **`95.751` / `93.655` / `90.727%`** | **`+0.018`** / **`+0.092`** / **`+0.104 pp`** | **`+0.018`** / **`+0.092`** / **`+0.104 pp`** | `tam_siki`: `b=129, c=95, p=0.0272` |
| `TrMor <DOC>` `Flex 25%` (5s) | Root / Corrupted Surf. | `94.483%` / `88.39%` | `94.733%` / `92.42%` | **`95.185%`** / **`95.14%`** | **`+0.451`** / **`+2.72 pp`** | **`+0.702`** / **`+6.75 pp`** | Root `b=200, c=60, p=8.95e-19` |
| `TrMor <DOC>` `Flex 50%` (5s) | Root / Corrupted Surf. | `93.343%` / `88.84%` | `94.072%` / `93.15%` | **`94.895%`** / **`96.02%`** | **`+0.823`** / **`+2.88 pp`** | **`+1.551`** / **`+7.18 pp`** | Root `b=357, c=70, p=2.02e-47` |
| `TrMor <DOC>` `Flex 100%` | Root / Corrupted Surf. | `92.966%` / `94.20%` | `92.975%` / `93.91%` | **`94.641%`** / **`97.03%`** | **`+1.665`** / **`+3.12 pp`** | **`+1.675`** / **`+2.83 pp`** | Root `b=626, c=80, p=7.27e-106` |
| `UD 2.18` 4-tb `Flex 0%` | Lemma / UPOS | `93.613%` / `91.257%` | `93.615%` / `91.250%` | `93.593%` / **`91.283%`** | `-0.022` / **`+0.032 pp`** | `-0.020` / **`+0.026 pp`** | UPOS `b=339, c=323, p=0.560` |
| `UD 2.18` 4-tb `Flex 25%` (5s) | Lemma / UPOS | `92.499%` / `90.953%` | `92.732%` / `91.041%` | **`93.102%`** / **`91.149%`** | **`+0.371`** / **`+0.108 pp`** | **`+0.603`** / **`+0.197 pp`** | Lem `p=5.53e-28`, UPOS `p=0.0384` |
| `UD 2.18` 4-tb `Flex 50%` (5s) | Lemma / UPOS | `91.452%` / `90.728%` | `92.097%` / `90.939%` | **`92.832%`** / **`91.065%`** | **`+0.735`** / **`+0.127 pp`** | **`+1.380`** / **`+0.337 pp`** | Lem `p=4.82e-57`, UPOS `p=0.0092` |
| **`UD 2.18` `IMST` [OOD]** `Flex 50%` | Lemma / Corrupted Surf. | `92.777%` / `90.98%` | `93.341%` / `93.23%` | **`94.085%`** / **`95.98%`** | **`+0.744`** / **`+2.75 pp`** | **`+1.308`** / **`+5.00 pp`** | Lem `b=63, c=8, p=1.03e-11` |
| `UD 2.18` 4-tb `Flex 100%` | Lemma / UPOS | `91.097%` / `90.876%` | `91.202%` / `90.884%` | **`92.675%`** / **`91.103%`** | **`+1.473`** / **`+0.220 pp`** | **`+1.578`** / **`+0.228 pp`** | Lem `p=9.70e-130`, UPOS `p=1.16e-4` |
| **`UD 2.18` `IMST` [OOD]** `Flex 100%` | Lemma / Corrupted Surf. | `92.385%` / `94.67%` | `92.500%` / `94.42%` | **`93.936%`** / **`97.42%`** | **`+1.436`** / **`+3.00 pp`** | **`+1.551`** / **`+2.75 pp`** | Lem `b=123, c=11, p=4.14e-25` |

- **Additive Synergy & Error Audit:** J2 and J1 are strongly complementary—J2 recovers half-diacriticized context (`+0.728 pp` at 50%), while J1 adds homograph discrimination across both 50% (`+0.823 pp`) and 100% ASCII (`+1.665 pp`), resolving morphologically identical pairs (`basina→başına +24/24`, `kisi→kişi +20/22`, `kasigi→kaşığı +18/18`, `hukumet→hükümet +17/17`, `unlu→ünlü +13/13`, `yasiyor→yaşıyor +12/12`, `is→iş +9/17`). New false rewrites on uncorrupted exact tokens inside noisy sentences remain **`15 / 32,784` (`0.046%`)**, while clean `0%` `Flex` surface accuracy improves by `+0.0122 pp` (`b=5, c=1`) and `IMST [OOD] 0%` suffers `0.000 pp` lemma/surface regression.

---

### Experiment 4: `AnalysisMode::Informal` Colloquial & Social-Media Layer

- **Architecture (`crates/kokek-core/src/normalize/informal.rs`, `0` external deps, `0` extra binary bytes):** Opt-in pipeline structurally isolated from `Strict` and `Flexible` (`mode_tag = 2`), combining: (1) case-preserving elongation collapse ($\ge 3$ repeats, capped at 4 groups / $\le 16$ candidates, preserving double letters `saat`/`teşekkür`/`madde` and Roman numerals); (2) lexicon+CSR-validated spoken Turkish verb contraction expansion (`133` `-AcAk` rules, `35` `-Iyor` `-r`-drop rules, `21` fused question-clitic rules); (3) static colloquial/fused dictionaries (`116` single-token + `106` multi-word + `22` productive stem misspellings + `10` fused `*şey*` prefixes); and (4) candidate-union scoring (`-8.0` informal penalty) with strict protection for `#hashtags`, `@mentions`, URLs, emails, official uppercase abbreviations, and `OverlayLexicon` domain terms.
- **Colloquial / Social-Media Evaluation (`informal_olc social`: `18` sentences, `115` input tokens, `126` gold roots, `128` gold surface tokens):**

| Mode | OOV Rate | Deep Root Recovery | Surface Token Accuracy | Exact Full Sentence |
|---|---:|---:|---:|---:|
| `Strict` | 57 / 115 (49.57%) | 44 / 126 (34.92%) | 46 / 128 (35.94%) | 0 / 18 |
| `Flexible` | 54 / 115 (46.96%) | 45 / 126 (35.71%) | 47 / 128 (36.72%) | 0 / 18 |
| **`Informal`** | **0 / 126 (0.00%)** | **126 / 126 (100.00%)** | **128 / 128 (100.00%)** | **18 / 18** |

- **Clean Formal Text Regression Audit (`TrMor2018 <DOC>` locked test, `32,784` alpha tokens, `informal_olc trmor`):**
  - `Strict`: Root `95.83%`, `tam_uyum` `93.79%`, OOV `458` (`1.40%`), surface edits `0`.
  - `Flexible`: Root `95.75%`, `tam_uyum` `93.66%`, OOV `431` (`1.31%`), surface edits `80` (`0.244%`).
  - **`Informal`:** Root **`95.70%`** (`-0.0549 pp` vs `Flexible`), `tam_uyum` `93.60%`, OOV **`422`** (`1.29%`, `-9` OOVs), surface edits `107` (`+27 / 32,784 = +0.082%` over `Flexible`).
  - Manual audit of all 27 extra edits on clean `TrMor2018`: **9 genuine colloquial/elongation OOV recoveries** (`caaart→cart`, `Amaaaan→aman`, `Ancaaak→ancak`, `mutsuzummm→mutsuz`, `taksittte→taksit`, `çüşşş→çüş`, `bi→bir`, `süpriz→sürpriz`), **18 intentional TDK two-word splits** (`herşey→her şey`, `birşey→bir şey`, `peşpeşe→peş peşe`, `sağolsun→sağ olsun`, scored as mismatches only because raw TrMor web gold keeps them fused), and **`0` false rewrites** on formal homographs or proper nouns.

---

### Experiment 5: Pure-Rust Zero-Extra-Byte Spellcheck (`Analyzer::suggest()`)

- **Architecture (`crates/kokek-core/src/normalize/suggest.rs`, `0` external deps, `0 B` extra binary):** 3-tier engine over existing `KKL1` + CSR + `OverlayLexicon`: Tier 0 Tier-2 verified fast-path (`d = 0.0`) + DoS length/symbol caps; Tier A full-word diacritic restoration (`0.25`/`0.50` capped at `0.75`); Tier B integer-scaled weighted Damerau-Levenshtein (`0.25` diacritic, `0.50` consonant softening `p/b,t/d,k/g,k/ğ`, `0.60` Turkish Q-keyboard neighbor, `0.80` transposition, `1.00` standard edit, max `2.00`) using fast 1-edit probes + virtual-trie LCP incremental DP with exponential galloping (`gallop_skip_prefix`) over `KKL1`'s sorted stem table + continuous-DP fuzzy CSR suffix expansion.
- **Locked `TrMor2018 <DOC>` Test Synthetic Typo Benchmark (`b % 10 == 9`, `12,965` unique Tier-2 pool, deterministic seed `20261124`, `N = 1,000` per category, `CacheConfig::Disabled`, quiet single core `taskset -c 5`):**

| Typo Category (`N = 1,000` each) | Top-1 Accuracy | Top-5 Accuracy | p50 Latency | p95 Latency | Mean Latency |
|---|---:|---:|---:|---:|---:|
| 1. Diacritic drop (100% ASCII) | **95.20%** (952/1,000) | **100.00%** (1,000/1,000) | **257.6 µs** | 509.8 µs | 284.4 µs |
| 2. 1-edit (del / ins / trans / sub) | **64.10%** (641/1,000) | **92.70%** (927/1,000) | **466.3 µs** | 1,216.5 µs | 551.3 µs |
| 3. Turkish Q-keyboard neighbor sub | **91.60%** (916/1,000) | **100.00%** (1,000/1,000) | **277.7 µs** | 595.3 µs | 312.2 µs |
| 4. 2-edit (root + inflection) | **42.40%** (424/1,000) | **69.90%** (699/1,000) | **2,644.3 µs** | 6,573.6 µs | 2,946.1 µs |
| **Overall (`N = 4,000`, uncached)** | **73.33%** (2,933/4,000) | **90.65%** (3,626/4,000) | **383.0 µs (`0.383 ms`)** | **4,463.1 µs** | **1,023.5 µs** |

- In Node.js WASM (`taskset -c 5`, 5 independent processes), `suggest("ktiap", 5)` returns `kitap` (`distance: 0.80`) in **`2.34 ms`** warm median (`8.63 ms` cold) in full WASM and **`2.49 ms`** warm (`8.36 ms` cold) in slim WASM.

---

### Experiment 6: Structured 2nd-Order Viterbi UPOS Decoder (`ud/upos.rs`)

- **Design (`s8-upos` `f19e4c1`, synchronized with J1 in `s8-j1` `00a9fd8`):** Decomposes `upos_ozellikleri` into token emissions (`emisyon`), 1st-order transitions (`gecis1`, 8 templates), and 2nd-order transitions (`gecis2`, 2 templates) without altering `UPOS_SCHEMA_HASH` (`0xdd615c1a7890ea80`). `sec_viterbi2(beam = 8)` caches unique `prev1` transitions, running **+24% faster** than exact `17 × 17` 1st-order Viterbi (`315k` vs `254k tok/s` standalone UPOS) with **zero search loss** across `beam ∈ {4, 8, 16}` (`33,865 / 36,571 = 92.601%` identically on UD dev).
- **Dev Selection (`BOUN+Kenet+Penn` dev, `36,571` MWT tokens, `ESIK = 3.0`, `IMST` excluded):** Greedy `92.478%` → 1st-order Viterbi `92.598%` (`+0.120 pp`, `p = 0.0583`) → **2nd-order `beam = 8` Viterbi `92.601%`** (`+0.123 pp`, `b=273, c=228, p = 0.0492`; decode-only Viterbi on greedy weights gave `-0.049 pp`, confirming that structured Viterbi perceptron training is essential).
- **Locked `UD 2.18` 4-Treebank Test (`49,637` MWT tokens, `IMST` strictly out-of-domain):**

| Test Treebank | MWT Tokens | S7 Greedy (`1623b5b`) | S8 `Viterbi2` (`s8-upos`) | **Final `Viterbi2` + J1 Sync (`s8-j1`)** | Δ (`s8-upos` vs Greedy) | Total Δ (Final vs Greedy) |
|---|---:|---:|---:|---:|---:|---:|
| `BOUN-test.conllu` | 12,015 | 89.530% (10,757) | 89.671% (10,774) | **89.788%** (10,788) | `+0.141 pp` (`p=0.252`) | **`+0.258 pp`** (+31) |
| **`IMST-test.conllu` [OOD]** | 9,750 | 89.938% (8,769) | **90.144%** (8,789) | **90.062%** (8,781) | **`+0.205 pp`** (`p=0.085`) | **`+0.123 pp`** (+12) |
| `Kenet-test.conllu` | 17,817 | 91.918% (16,377) | **92.030%** (16,397) | 91.929% (16,379) | `+0.112 pp` (`p=0.228`) | `+0.011 pp` (+2) |
| `Penn-test.conllu` | 10,055 | 93.267% (9,378) | 93.406% (9,392) | **93.635%** (9,415) | `+0.139 pp` (`p=0.285`) | **`+0.368 pp`** (+37) |
| **4-Treebank Micro Total** | **49,637** | **91.224%** (45,281) | **91.367%** (45,352) | **91.389%** (45,363) | **`+0.143 pp`** (`b=392,c=321, p=0.00871`) | **`+0.165 pp`** (+82) |

- **Footprint & Speed:** `data/upos.kkm1` is `1,624,584 B` raw / `1,316,050 B` `gzip -9` (`-31.5%` vs `upos.bin`, `0 B` runtime heap, `99.9980%` `i16` exact agreement), and end-to-end `examples/hiz --features ud` runs at **`94,103 tok/s`** (`0.43 s` wall, **`14.05 MiB`** `Max RSS`).

---

### Experiment 7: WASM-Slim Profile (`< 2.2 MB` Raw) Accuracy–Size Pareto Study (`τ = 1.30 → τ = 1.45`)

- **Orthogonal Levers (same `KKL1`/`KKM1` zero-copy runtime readers):**
  1. Verified-only lexicon `data/lexicon_slim.kkl1` (`FLAG_INCLUDES_CORPUS_PROPER = 0`, omitting `26,690` noisy `proper-from-corpus.dict` entries): `1,799,760 B → 1,185,880 B` (`-613.9 KB`, `-34.11%`).
  2. Magnitude-pruned `data/secim_slim.kkm1` (`|w| >= τ`): `1,459,440 B → 676,160 B` at `τ = 1.30` (`67,619` w) and **`627,664 B`** at final **`τ = 1.45`** (`61,557` w, `-57.0%` raw / `-61.2%` `gzip -9`).
- **2×2 Factorial Decomposition on `TrMor2018 <DOC>` Dev (`35,547` alpha tokens):**

| Configuration | Dev `Strict 0%` Root (`Δ`) | Dev `Strict 0%` `tam_uyum` (`Δ`) | Dev `Flex 50%` Root (`Δ`) | Dev `Flex 100%` Root (`Δ`) |
|---|---:|---:|---:|---:|
| Full 6-dict + Full `secim` (`165,529` w) | `96.3851%` *(base)* | `94.4187%` *(base)* | `95.5664%` *(base)* | `95.3808%` *(base)* |
| Full 6-dict + Pruned `secim` (`τ = 1.30`, `67,619` w) | `96.3119%` (`-0.0731 pp`) | `94.2808%` (`-0.1378 pp`) | `95.4230%` (`-0.1435 pp`) | `95.1191%` (`-0.2616 pp`) |
| Slim 5-dict + Full `secim` (`165,529` w) | `94.1345%` (`-2.2505 pp`) | `92.0697%` (`-2.3490 pp`) | `93.4059%` (`-2.1605 pp`) | `93.2371%` (`-2.1436 pp`) |
| Slim 5-dict + Pruned `secim` (`τ = 1.30`, `67,619` w) | `94.0586%` (`-2.3265 pp`) | `91.9290%` (`-2.4897 pp`) | `93.2709%` (`-2.2956 pp`) | `93.0036%` (`-2.3771 pp`) |
| **Slim 5-dict + Pruned `secim` (Final `τ = 1.45`, `61,557` w)** | **`94.0417%`** (`-2.3434 pp`) | **`91.9290%`** (`-2.4897 pp`) | **`93.2568%`** (`-2.3096 pp`) | **`92.9614%`** (`-2.4194 pp`) |

- **Transparent Threshold Evolution (`τ = 1.30 → τ = 1.45`):** Initial `s8-wasm-slim` locked `τ = 1.30` at `2,189,090 B` raw (`1,142,664 B` `gzip -9`). Adding `Informal` and `suggest()` to WASM in `s8-bindings` increased code size by `+132.7 KB` (`2,321,783 B` at `τ = 1.30`). Removing `core::fmt::float`/`format!`/`KokekError::Display` and enabling `-C link-arg=--compress-relocations -C panic=abort -C opt-level=z -C lto=fat` saved **`-80.7 KB`** of code, allowing **`τ = 1.45`** (still below the `τ >= 1.50` threshold where possessive `Sen evine` regresses) to deliver **`2,192,607 B` raw** (`< 2.2 MB`, `-39.73%` vs full) and **`1,116,522 B` `gzip -9`** (`-48.41%` vs full, even smaller than `τ = 1.30`'s `1,142,664 B`).
- **Final Locked Test (`τ = 1.45`, measured directly at `f1cfb00`):**
  - **`TrMor2018 <DOC>` test (`32,784` tok):**
    - `Strict 0%`: Root `93.3931%` (`-2.4341 pp`, `b=25, c=823, p=8.04e-208`), `tam_uyum` `91.2122%` (`-2.5775 pp`), `tam_siki` `88.7720%` (`-2.0345 pp`) — within `0.006–0.021 pp` of `τ = 1.30`.
    - `Flex 50%` (seed 42): Root `92.4811%` (`-2.4646 pp`), `tam_uyum` `90.2727%` (`-2.5958 pp`), `tam_siki` `87.9179%` (`-2.1657 pp`, `±0.0000 pp` vs `τ = 1.30`), Corrupted Surface `93.6633%` (`-2.6316 pp`).
    - `Flex 100%`: Root `92.0663%` (`-2.5744 pp`), `tam_uyum` `89.8701%` (`-2.6964 pp`), Corrupted Surface `94.2489%` (`-2.7770 pp`) — within `0.031–0.043 pp` of `τ = 1.30`.
  - **`UD 2.18` 4-Treebank Test (`49,637` MWT / `40,738` alpha, incl. OOD `IMST`):**
    - `0% Strict` 4-treebank micro: **Lemma `93.814% → 93.804%` (`-0.010 pp`, `b=17, c=21, p=0.6271`, identical to `τ = 1.30`)**, Root `90.726% → 89.091%` (`-1.635 pp`), UPOS `91.389% → 91.339%` (`-0.050 pp`). On **OOD `IMST`**: Lemma `95.026% → 95.000%` (`-0.026 pp`, `p=0.6250`), UPOS `90.062% → 89.979%` (`-0.082 pp`).
    - `0% Flex` 4-treebank micro: **Lemma `93.593% → 93.618%` (`+0.025 pp`, `p=0.2116`)**, Surface `99.750% → 99.789%` (`+0.039 pp`, `b=16, c=0, p=3.05e-5`), UPOS `91.283% → 91.230%` (`-0.052 pp`).
    - `50% Flex` (seed 42) 4-treebank micro: **Lemma `92.881% → 92.616%` (`-0.265 pp`, `b=47, c=155, p=1.15e-14`, `+0.007 pp` above `τ = 1.30`)**, UPOS `91.075% → 91.029%` (`-0.046 pp`). On **OOD `IMST`**: Lemma `94.103% → 93.487%` (`-0.615 pp`, `p=2.92e-12`), UPOS `89.713% → 89.682%` (`-0.031 pp`).
  - **Browser/Node.js Footprint (5× `taskset -c 5`):** `load()` `8.10 ms` (`-12.0%` vs full `9.21 ms`), WASM linear memory (`arrayBuffers`) `2.22 MiB` (`-38.3%` vs full `3.60 MiB`), process `VmHWM` `66.90 MiB` (`-3.99 MiB` vs full `70.88 MiB`).

---

## 3. LRE Paper Organization, Reproducibility & Final SHA-256 Artifact Registry

1. **Frozen Conference Baseline:** `makale/sigturk/` stays frozen at `430af6a` (`sigturk-2027-taslak`). All LRE tables, scripts, and figures will cite the exact `v0.3-arch` binary digests below.
2. **Zero Data Leakage & Statistical Rigor:** `UD_Turkish-IMST` (`CC BY-NC-SA 4.0`) and `handtagged` remained strictly locked out of every training and tuning run across S1–S8. All performance claims use 5-process single-core `taskset -c 5` medians `[min–max]` + `perf stat` counters, and all accuracy comparisons report exact paired McNemar `(b, c, p)`.
3. **Final Artifact SHA-256 Registry (`data/{BINARY,MODELLER,SLIM}.sha256`, verified at `f1cfb00`):**

| File | Manifest | Raw Bytes | `gzip -9` Bytes | CRC-32 | SHA-256 |
|---|---|---:|---:|---|---|
| `data/lexicon.kkl1` | `BINARY.sha256` | `1,799,760` | `649,629` | `0x2425d408` | `b7f23e7b4179ca1bf1d188b082cdf8d542b25bec41038753d79cdcb087383a27` |
| `data/secim.kkm1` | `BINARY.sha256` | `1,459,440` | `1,356,471` | `0x5b8a5f2b` | `718a3923b7d18e8097174b320fc83302151dd1c9449a78406212aaf765f2e7b2` |
| `data/lemma.kkm1` | `BINARY.sha256` | `1,074,296` | `976,374` | `0x99ab2f49` | `7aeb6701500e3107b7e4e65b257f5beeb73ed8f89e8912febbcd6efc02977c74` |
| `data/upos.kkm1` | `BINARY.sha256` | `1,624,584` | `1,316,050` | `0x60f5878d` | `1ac9bb3e28ead91d062618449772423a44f5073c9a0bd60dd72d953d0520c5c2` |
| `data/lexicon_slim.kkl1` | `SLIM.sha256` | `1,185,880` | `432,873` | `0xb8e3240a` | `9517fdb57c4a19aec10ac8a58c24bc8d0b773e28e9a050661aacb8fa00adfa38` |
| `data/secim_slim.kkm1` | `SLIM.sha256` | `627,664` | `525,724` | `0xc563191e` | `873869b7e72c91b3a3cf025f10fa8f1406ead1fbccb6a6e60394b53b28bce8bf` |
| `data/secim.bin` | `MODELLER.sha256` | `1,986,348` | `1,914,361` | — | `527782b11a2deb92644a4767fee22495b78d94b76fd8b20a92cddbb87787a231` |
| `data/lemma.bin` | `MODELLER.sha256` | `1,408,632` | `1,350,911` | — | `42a2bd61f60a1c7c9ada540f838e21a4e71ec20b0540a3854ca7a0b23dd7fd25` |
| `data/upos.bin` | `MODELLER.sha256` | `2,371,668` | `1,689,646` | — | `0ababdc7b1648c02ab753cd61f7135be7dd34b0a7444dfd702fdc74c6ef2817e` |

4. **Remaining LRE Manuscript Items (Deferred to Paper-Writing Phase):** External competitor re-runs under matched J2/J1 noise splits (`Zemberek 0.18.0 + GPA Deasciifier`, `akana-core`, `Stanza 1.15.0`, Zemberek `TurkishSpellChecker` on the 4,000-query typo set), public Turkish social-media corpora (e.g., IWT), and extrinsic IR `nDCG@10` evaluation (`TQuAD-2` / `SciFact-TR` / `NFCorpus-TR`) for `WASM-Slim` and `Informal` remain external benchmarking tasks for the journal drafting phase and are explicitly not claimed here.
