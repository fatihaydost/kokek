# `kokek` v0.3 Engineering Benchmarks (Before / After)

Reproducible before/after engineering evaluation comparing the frozen SIGTURK 2027 baseline (`430af6a`, tag `sigturk-2027-taslak`, see [`BASELINE.md`](BASELINE.md)) against the `v0.3-arch` zero-copy refactor (Slices S1–S7, independently verified by `qa-auditor`).

Every number in this report is independently measured and verified against the live `v0.3-arch` tree. No baseline academic evaluation tables in `makale/sigturk/` are modified.

---

## 0. Measurement Environment & Scope

| Property | Value |
|---|---|
| Baseline commit / tag | `430af6a` / `sigturk-2027-taslak` ([`BASELINE.md`](BASELINE.md)) |
| Measured v0.3 branch | `v0.3-arch` (S1–S6 native core/Tantivy at `b6a3b12`; S7 hardened WASM + Python + `kokek.compat` verified in Wave 8) |
| OS / Kernel | Linux 7.3.4-1-cachyos (`x86_64`, PREEMPT_DYNAMIC) |
| CPU / RAM | 11th Gen Intel(R) Core(TM) i5-11400H @ 2.70 GHz / 15 GiB RAM |
| Toolchains | `rustc 1.99.1`, `cargo 1.99.1`, Node.js `v26.13.1`, Python `3.12.16` |

> **Methodology notes:** Startup latencies and memory footprints (`VmHWM` via `/proc/self/status` and `Max RSS` via `/usr/bin/time -v`) are measured across isolated cold-process release runs. Corpus throughput (`examples/hiz`, 40,866 tokens) is reported as the median across repeated release runs.

---

## 1. Before / After Performance & Footprint Summary

| Benchmark / Workload | Baseline (`430af6a`) | `v0.3-arch` (S1–S7) | Improvement |
|---|---:|---:|---:|
| Cold `Analyzer::new()` (`default = []`, `MIT OR Apache-2.0`) | `108.4 ms` / `64.9 MB` `VmHWM` | **`0.597–0.628 ms`** / **`3.48–3.61 MB`** `VmHWM` | **~174–181× faster**, **~18× lower RSS** |
| Cold `tokenize::sentences()` | `4.73 ms` | **`8.1 µs`** | **584× faster** |
| Cold `stem("okuyucular")` (derived word) | `160.5 ms` / `116.9 MB` `VmHWM` | **`0.8 µs`** / **`4.69 MB`** `VmHWM` | **~200,000× faster**, **24.9× lower RSS** |
| Default cold chain (`default = []`, 0 CC BY-SA weights) | *(not isolated in v0.1; `ud` on by default)* | **`0.99–1.08 ms`** / **`6.55–6.63 MB`** `VmHWM` | Sub-millisecond cold start, `< 7 MB` peak RSS |
| Full cold UD chain (`new` → `tok` → `analyze` → `stem` → `disambiguate` → `upos`, `--features ud`) | `~305 ms` / `124.2 MB` `VmHWM` | **`1.13–1.33 ms`** / **`8.72–8.82 MB`** `VmHWM` | **~230–269× faster**, **14.1–14.3× lower RSS** |
| WASM Node.js cold `load()` (S7) | `138.68 ms` (`139.89 MB` RSS) | **`9.62 ms`** (`65.50 MB` RSS)\* | **14.4× faster**, **2.1× lower RSS** |
| WASM Node.js first `analyzeText()` (S7) | `173.80 ms` | **`2.45 ms`**\* | **71× faster** |
| WASM Node.js `resetDictionary()` (S7) | `~138 ms` *(full 6-dict reparse)* | **`0.032 ms`** *(O(1) overlay drop)*\* | **~4,300× faster** |
| Full-parity WASM artifact (`wasm-release`, S7) | `3,549,457 B` raw / `2,377,138 B` `gzip -9` | **`3,604,793 B`** raw / **`2,133,984 B`** `gzip -9`\* | **-10.2% `gzip -9`** (`-243 KB` wire size, `< 2.15 MB`) |
| Corpus throughput (`examples/hiz`, 40,866 tok, `--features ud`) | `73,506 tok/s` (`0.70 s` wall, `72.9 MB` RSS) | **`75,632 tok/s`** med (`0.54 s` wall, `14.2 MB` RSS) | **+2.9% tok/s**, **-22.9% wall**, **5.1× lower RSS** |

*\*Final S7 hardened WASM artifact (`[profile.wasm-release]`: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = "symbols"`) includes all new v0.3 exports (`generate`, `attach`, `restoreDiacritics`, `syllabify`, `splitCompound`, `udFeats`), structured error ABI (`kokek_last_error_*`), and all 29 legacy Turkish C ABI aliases (`3,604,793 B` raw / `2,133,984 B` `gzip -9`, `-10.2%` vs baseline `2,377,138 B`; prior to adding the new S7 exports at S6 `b6a3b12`, the binary was `3,513,903 B` raw / `2,102,129 B` `gzip -9` [`-11.5%`] with Node.js cold `load()` `9.09 ms`, first `analyzeText()` `1.76 ms`, `resetDictionary()` `0.035 ms`, RSS `66.02 MB`). The `< 2.2 MB` raw WASM-slim profile (`FLAG_INCLUDES_CORPUS_PROPER = 0` + J7/pruned `secim.kkm1`) is planned for Slice S8 (see [`specs/binary-formats.md`](specs/binary-formats.md) §5.2).*

### Why the Gains Happen

1. **Zero-copy `KKL1` lexicon (`data/lexicon.kkl1`):** Eliminates all 4 duplicate runtime `.dict` parses from v0.1 (`Sozluk::yukle`, `govde_taban_haritasi`, `sozluk_kok_turleri`, and `kisaltma_tablosu`), reducing lexicon load heap allocation from `48.0–124.2 MB` to **`0 B`**.
2. **Zero-copy `KKM1` `i16` quantized models (`data/*.kkm1`):** Replaces headerless `(u64, f32)` `.bin` streams decoded into heap `HashMap`s with 2-level Radix-16 prefix-elided sorted buckets read directly from `.rodata` (`0 B` heap allocation, single-cache-line lookup, `i32` integer inner-loop scoring).
3. **Static `.rodata` CSR automaton + `PronounMask(u64)`:** Eliminates per-node `Vec<Gecis>` allocations (`havuz`) and linear string scans across 34 pronoun roots, lifting steady-state corpus throughput (`+2.9%` tok/s, `-22.9%` wall time) while shrinking WASM code size.
4. **O(1) copy-on-write `OverlayLexicon`:** `Analyzer::clone()` increments refcounts only, and `reset_dictionary()` drops `Option<Arc<OverlayLexicon>>` in `32 µs` in Node WASM instead of reparsing 816 KB of `.dict` text (`~138 ms`).

---

## 2. Binary Artifact & Storage Footprint (`data/`)

All v0.3 binary artifacts are deterministic, little-endian, IEEE 802.3 CRC-32 checksummed, schema-validated, and tracked in `data/BINARY.sha256` (while legacy `data/*.bin` and `data/MODELLER.sha256` remain intact for baseline traceability).

| Artifact | Feature / License | Baseline (`430af6a`) Raw / `gzip -9` | `v0.3-arch` Raw / `gzip -9` | Raw Delta | Runtime Heap |
|---|---|---:|---:|---:|---:|
| Lexicon (`data/lexicon.kkl1` vs 6 `.dict` + `noktali-kisaltmalar.txt`) | Always (`default = []`) / `Apache-2.0` | `817,143 B` / `246,800 B` *(text, parsed 4× into `64.9–124.2 MB` heap)* | **`1,799,760 B`** / **`649,629 B`** | Precompiled SoA | **`0 B`** |
| Analysis disambiguator (`data/secim.kkm1` vs `secim.bin`) | Always (`default = []`) / `MIT` | `1,973,424 B` / `1,893,618 B` | **`1,450,824 B`** / **`1,353,799 B`** | **-26.5%** | **`0 B`** |
| UD lemma selector (`data/lemma.kkm1` vs `lemma.bin`) | Opt-in `ud` / `CC BY-SA 4.0` | `1,408,632 B` / `1,343,638 B` | **`1,074,296 B`** / **`976,374 B`** | **-23.7%** | **`0 B`** |
| UD UPOS tagger (`data/upos.kkm1` vs `upos.bin`) | Opt-in `ud` / `CC BY-SA 4.0` | `1,441,920 B` / `1,024,547 B` | **`1,022,104 B`** / **`794,639 B`** | **-29.1%** | **`0 B`** |
| **Total 3 Perceptron Models (`*.kkm1` vs `*.bin`)** | — | **`4,823,976 B`** / **`4,261,803 B`** | **`3,547,224 B`** / **`3,124,812 B`** | **-26.5% raw** / **-26.7% gz9** | **`0 B`** |

---

## 3. Quantization Fidelity (`i16` `KKM1` vs Legacy `f32` `.bin`)

Linear `i16` quantization with `i32` inner-loop accumulation introduces **zero prediction drift** across both benchmark suites:

| Evaluation Suite | Models Verified | Exact Token Match (`KKM1` vs legacy `f32` `.bin`) | Delta |
|---|---|---:|---:|
| `TrMor2018` `<DOC>` test | `secim.kkm1` | **43,795 / 43,795 (100.0000%)** | **0.0000 pp** |
| `UD 2.18` BOUN + Kenet + Penn test | `lemma.kkm1`, `upos.kkm1`, `secim.kkm1` | **40,082 / 40,082 (100.0000%)** | **0.0000 pp** |

---

## 4. Zemberek 0.17.1 Golden Candidate Parity (`olc_kume`)

Every slice (`S1`–`S6`) passed the hard 100.00% `AnalysisMode::Strict` parity invariant against Zemberek 0.17.1 with zero extra and zero missing analyses across all four primary golden suites, plus exact baseline preservation across all three secondary reference suites:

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

---

## 5. Structural Quality, Safety & License Boundary Audit

| Quality Dimension | Baseline (`430af6a`) | `v0.3-arch` (S7 verified in Wave 8) |
|---|---|---|
| Runtime external deps in `kokek-core` (`default` & `ud`) | 0 (monolithic single crate) | **0** (`serde` and `rayon` strictly opt-in; `proptest` dev-only) |
| `unsafe` code policy across workspace | Unenforced (61 prod tokens in `wasm`) | **`#![forbid(unsafe_code)]`** on `kokek-core`, `kokek`, `kokek-compiler`, `kokek-tantivy`, and `kokek-python`; **`#![deny(unsafe_code)]`** on `kokek-wasm` with `unsafe` isolated to `abi.rs` (**6/6 Miri `-Zmiri-strict-provenance`** PASS on `abi::tests`) |
| Production `.unwrap()` / `.expect()` | 3 prod in core, 26 in `python`, 10 in `wasm` (39 total) | **`0`** across `kokek-core`, `kokek-compiler`, `kokek-tantivy`, `kokek-python`, and `kokek-wasm` (`-D clippy::unwrap_used -D clippy::expect_used`) |
| Module architecture in `kokek-core` | 2 monoliths (`src/lib.rs` 2,596 L, `src/secim.rs` 2,214 L) | **0-cycle 12-module DAG** (`types`, `error`, `phonology`, `lexicon`, `automaton`, `tokenize`, `disambig`, `ud`, `generate`, `normalize`, `analyze`, `tr`) |
| Thread safety & cloning | `OnceLock` + `thread_local!`; `sozluk_sifirla` reparsed 6 dicts | **`Clone + Send + Sync`** compile-time asserted on `Analyzer` & `AnalyzerBuilder`; O(1) clone and O(1) `reset_dictionary()` |
| Default license boundary | `ud` enabled by default (`CC BY-SA 4.0` mixed in) | Pure permissive **`default = []` (`MIT OR Apache-2.0`)**; `ud` (`CC BY-SA 4.0`) strictly opt-in; rule-based `UdFeats` always `MIT OR Apache-2.0` |
| Clippy & Rustdoc gates | 6 unique clippy warnings | **0 warnings** (`clippy -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`) |
| Automated test coverage (S7) | 66 default / 61 `--no-default-features` | **121/121** workspace default, **127/127** `--features ud`, **82/82** `--all-features` (incl. 5 `proptest` round-trip/panic-freedom suites), **17/17** Python (15 core + 2 `kokek.compat`), **8/8** WASM Node.js, **6/6** Miri (`abi::tests`) |

---

## 6. Reproducing These Measurements

```bash
# 1. Verify binary checksums & zero runtime deps
sha256sum -c data/BINARY.sha256
cargo tree -p kokek-core --edges normal --depth 1

# 2. Static quality, safety & test gates (permissive default + opt-in ud + all-features)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p kokek-core --lib -- -D warnings -D clippy::unwrap_used -D clippy::expect_used
cargo test --workspace
cargo test --workspace --features ud
cargo test -p kokek-core -p kokek --all-features

# 3. Corpus throughput & peak RSS (40,866 tokens, --features ud)
cargo build --release --example hiz --features ud
/usr/bin/time -v target/release/examples/hiz veri/kiyas/cumleler_tam.txt

# 4. Zemberek 0.17.1 4-suite golden parity (1,293,700 words)
cargo build --release -p kokek-train --bin olc_kume
for f in veri/kume.tsv veri/fiil_kume.tsv veri/isim_tur_kume.tsv veri/fiil_tur_kume.tsv; do
  target/release/olc_kume "$f"
done

# 5. Full-parity WASM build, size check & Node.js tests
./tools/wasm.sh
ls -l wasm/kokek_wasm.wasm && gzip -9 -c wasm/kokek_wasm.wasm | wc -c
(cd wasm && node test_kokek.mjs)
```
