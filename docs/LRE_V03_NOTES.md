# `kokek` v0.3 Journal Expansion Notes (*Language Resources and Evaluation* — LRE)

> **Boundary Notice:** The SIGTURK 2027 conference manuscript in `makale/sigturk/` is frozen at commit `430af6a` (tag `sigturk-2027-taslak`) and MUST remain untouched. This document organizes the v0.3 architectural contributions (Slices S1–S7) and the planned Slice S8 empirical experiments for a subsequent journal expansion targeting *Language Resources and Evaluation (LRE)*.

Related specifications and baselines: [`BASELINE.md`](BASELINE.md) · [`V03_BENCHMARKS.md`](V03_BENCHMARKS.md) · [`specs/core-engine.md`](specs/core-engine.md) · [`specs/binary-formats.md`](specs/binary-formats.md) · [`ARCHITECTURE.md`](../ARCHITECTURE.md)

---

## 1. Architectural Contributions Landed in v0.3 (S1–S7)

While the SIGTURK 2027 paper established `kokek`'s Zemberek 0.17.1 morphotactic parity, exact-Viterbi disambiguation, asymmetric ASCII tolerance, and extrinsic IR/RAG/classification evaluation, v0.3 transforms `kokek` from a single-crate prototype into a production-grade, zero-copy, bidirectional Turkish language resource:

### 1.1 `KKL1` Zero-Copy Struct-of-Arrays Lexicon (Eliminating 4× Runtime Re-Parsing)
- **Problem in v0.1 (`430af6a`):** The 6 embedded Zemberek `.dict` files (`816,345 B`) and `noktali-kisaltmalar.txt` (`798 B`) were parsed up to four separate times at runtime (`Sozluk::yukle`, `govde_taban_haritasi`, `sozluk_kok_turleri`, and `kisaltma_tablosu`), inflating `< 1 MB` of text into `64.9–124.2 MB` peak RSS (`VmHWM`) and `~305 ms` cumulative cold start.
- **v0.3 Contribution:** `kokek-compiler` compiles all lexicon sources once offline into a deterministic, IEEE 802.3 CRC-32–verified binary image (`data/lexicon.kkl1`, `1,799,760 B` raw / `649,629 B` `gzip -9`) backed by a lexicographically sorted UTF-8 string pool, 1,320-bucket Turkish 2-character prefix index, 2-level superblock stem/ASCII tables, bitpacked `u16` root attributes, and sparse extra tables (`extra_ham`, `extra_pron`, `extra_comp`, `extra_vstem`).
- **Measured Impact:** Cold `Analyzer::new()` drops from `108.4 ms` / `64.9 MB` to **`0.597–0.628 ms`** / **`3.48–3.61 MB`** (**~174–181× faster**, **~18× lower RSS**); cold `tokenize::sentences()` drops from `4.73 ms` to **`8.1 µs`** (**584× faster**); cold derived `stem("okuyucular")` drops from `160.5 ms` / `116.9 MB` to **`0.8 µs`** / **`4.69 MB`** (**~200,000× faster**, **24.9× lower RSS**). Runtime user dictionaries live in an O(1)-cloneable copy-on-write `Arc<OverlayLexicon>`, making `reset_dictionary()` **~4,300× faster** in WASM (`~138 ms` → `0.032 ms`).

### 1.2 `KKM1` `i16` Quantized Zero-Copy Perceptron Models (`0.0000 pp` Degradation)
- **Design:** Replaces headerless `(u64, f32)` `.bin` streams (`4,823,976 B` raw, `~17 MB` heap RSS) with versioned, CRC-32 and `schema_hash`-protected **2-Level Radix-16 Prefix-Elided Sorted Buckets** (`data/secim.kkm1`, `data/lemma.kkm1`, `data/upos.kkm1`; `3,547,224 B` raw / `3,124,812 B` `gzip -9`, **-26.5% raw**, **`0 B` heap**). Eliding the 16-bit bucket prefix packs `(lo48, i16)` into a single 8-byte `u64` per entry (`99.86%` of `secim.kkm1` buckets fit in a single 64-byte cache line with 100% lossless 64-bit key equality), while `upos.kkm1` exploits the 5-bit tag-ID structure to eliminate 65,800 per-feature heap `Vec` allocations.
- **Quantization Proof & Empirical Fidelity:** Because `scale > 0.0` is constant across a model, `i32` accumulation of `i16` weights preserves `argmax` identically without float multiplications in the inner loop. Independent verification against legacy `f32` `.bin` models confirms **43,795 / 43,795 (100.0000%, 0.0000 pp delta)** exact token-level agreement on `TrMor2018` test and **40,082 / 40,082 (100.0000%, 0.0000 pp delta)** across `UD 2.18` BOUN + Kenet + Penn (`lemma`, `upos`, `secim`).

### 1.3 Static `.rodata` CSR Bidirectional Automaton & `PronounMask(u64)`
- **Design:** Replaces 1,793 lines of imperative `Vec<Gecis>` graph builders (`morfotaktik.rs`) with a read-only Compressed Sparse Row (CSR) automaton in `.rodata` (`129` `#[repr(u8)]` states × 4 B `StateMeta`, 8-byte `Edge` records, 222 deduplicated surface pattern templates, 16-byte `History`) and a 64-bit `PronounMask(u64)` bitmask replacing linear string scans across 34 pronoun roots.
- **Impact:** Removes per-node `havuz` allocations, lifts `examples/hiz` throughput to **`75,632 tok/s`** (`+2.9%` tok/s, `-22.9%` wall time, `5.1×` lower RSS vs baseline), and maintains **1,293,700 / 1,293,700 (100.00%, 1,776,947 TP, 0 extra, 0 missing)** Zemberek 0.17.1 `Strict` candidate parity.

### 1.4 Bidirectional `generate()` / `attach()` & Property-Based Round-Trip Verification
- Separating analysis-only tail pruning (`ANALYZE_REQUIRES_TAIL`) from grammatical guards allows the **exact same CSR automaton and phonology engine** to power both morphological parsing (`analyze`) and surface synthesis (`generate(root, pos, morphemes)` + TDK-aware dynamic suffixing `attach(word, suffix_spec)` covering numerals, abbreviations, proper nouns, common lexicon alternations, and OOV fallbacks).
- **Formalized Verification:** Continuous `proptest` suites verify UTF-8 panic-freedom across all public entrypoints, `ExactPolicy ⊆ AsciiPolicy` subset soundness, and **100% bidirectional round-trip consistency** (`surface ∈ generate(root, pos, m) ⇒ (root, pos, m) ∈ analyze(surface)`).
- Additional deterministic linguistic primitives exposed on the same core seam: zero-copy right-to-left Turkish `syllabify()` / `syllabify_strict()`, two-tier lexicon-backed `split_compound()` (935 Zemberek `extra_comp` compounds + productive noun/adjective fallback), and full-text `restore_diacritics()`.

### 1.5 Rule-Based `UdFeats` & Clean Open-Source License Separation
- **Deterministic `UdFeats`:** `Analysis::to_ud_feats()` maps `(Pos, &[Morpheme])` across derivational inflectional-group boundaries into canonical Universal Dependencies v2 `FEATS` (`Case`, `Number`, `Person`, `Number[psor]`, `Person[psor]`, `Tense`, `Aspect`, `Mood`, `Polarity`, `Voice`, `VerbForm`, `Evident`, `PronType`, `NumType`, `Abbr`, `Reflex`) with zero learned weights under pure `MIT OR Apache-2.0`.
- **Compile-Time License Boundary (`ADR-0001`):** `kokek-core` and root `kokek` default to `default = []` (`MIT OR Apache-2.0` code + `Apache-2.0` `lexicon.kkl1` + `MIT` `secim.kkm1`), physically excluding `CC BY-SA 4.0` UD weights (`lemma.kkm1`, `upos.kkm1`) unless opted in via `features = ["ud"]`. `UD_Turkish-IMST` (`CC BY-NC-SA 4.0`) remains strictly excluded from all training pipelines and serves exclusively as an out-of-domain evaluation benchmark.

### 1.6 Safety Hardening, English Primary API & `kokek.compat` Migration Path
- `kokek-core` has **0 external runtime dependencies**, `#![forbid(unsafe_code)]`, **0 production `.unwrap()`/`.expect()`**, a **0-cycle 12-module DAG**, and compile-time asserted `Clone + Send + Sync`.
- All bindings standardize on an English primary API (`Analyzer`, `Pos`, `SpanKind`, `MorphemeId`, `UdFeats`) with zero-overhead Turkish compatibility (`kokek::tr`, `kokek_tantivy::tr`, Python/WASM legacy getters).
- In Python, `kokek.compat` provides 1-line drop-in adapters (`kokek.compat.zeyrek` and `kokek.compat.turkish_stemmer`) so existing Turkish NLP codebases can benchmark or migrate without rewriting call sites; in WASM, all `unsafe` C ABI pointer handling is isolated to one `miri`-testable `abi.rs` module.

---

## 2. Planned Slice S8 Empirical Experiments for LRE

The LRE journal article will pair the v0.3 systems contributions above with **seven empirical experiments** (Slice S8, specified in [`specs/core-engine.md`](specs/core-engine.md) §4 and [`specs/binary-formats.md`](specs/binary-formats.md) §5.2). All experiments preserve 100.00% `AnalysisMode::Strict` Zemberek 0.17.1 parity (`1,293,700 / 1,293,700`), strict `<DOC>` document separation on `TrMor2018`, out-of-domain isolation of `UD_Turkish-IMST`, and paired McNemar / Holm-Bonferroni significance testing.

### Experiment 1 (J7): Ablation-Guided Feature Pruning (`FeatureSchema::V3Pruned`)
- **Motivation (existing ablation evidence in `core-engine.md` §4.1, `TrMor2018 <DOC>` 32,784 tokens):**

| Ablation Level | Feature Group | Pruned Weights | Root Acc | Compat Full | Strict Full |
|---|---|---:|---:|---:|---:|
| (a) L1 | Unigram morph + lexical (greedy) | 48,123 | 96.01% | 93.48% | 90.45% |
| (b) L2 | + Neighbor surface bigrams (greedy) | 103,462 | 95.87% | 93.76% | 90.75% |
| **(c) L3** | **+ First-order Viterbi transitions** | **149,997** | **95.85%** | **93.78%** | **90.78%** |
| (d) L4 | + Clause-final predicate & lookahead (`h(54,58,59,68,69)`) | 163,546 | 95.86% | 93.70% | 90.69% |
| (e) L5 | + Pronoun & possessive agreement (`h(63..67,94)`) | 164,452 | 95.85% | 93.62% | 90.62% |

  Adding L4 + L5 adds **+14,455 weights (+9.6%)** and requires a whole-sentence `AdayBaglami` pre-pass while **degrading** Compatible Full and Strict Full by **-0.16 pp**.
- **Hypothesis (H1):** Starting from L3 (`h(1..21, 51..53, 55..57, 90..93)`), dropping noisy L4/L5 templates (`h(54,58,59,68,69,94)`) and selectively admitting only dev-verified high-precision templates (e.g., direct possessive agreement `h(63,64)`) improves or matches full morphological accuracy, reduces `secim.kkm1` size, and eliminates the `AdayBaglami` pre-pass.
- **Protocol:** Train `FeatureSchema::V3Pruned` in `kokek-train` on `TrMor2018 <DOC>` train, select templates strictly on `<DOC>` dev via paired McNemar, verify `schema_hash` mismatch rejection (`KokekError::SchemaMismatch`), and report final test accuracy, latency, and `secim.kkm1` bytes.

### Experiment 2 (J2): Word-Level Confidence-Gated Asymmetric Tolerance (`0% / 25% / 50% / 100%` ASCII Noise)
- **Motivation:** In v0.1–v0.3 S6, `esnek_cumle_coz` uses a binary sentence-level gate (`cumle_turkce_harfli` = true if *any* character in the sentence has `ç/ğ/ı/İ/ö/ş/ü`). On 50% half-diacriticized Turkish sentences, the gate fires almost everywhere and suppresses ASCII restoration whenever a rare exact homograph exists (`is` blocking `iş`, `oldu` blocking `öldü`, `urun` blocking `ürün`, `acik` blocking `açık`). In `ascii_ayni_kosul.json`, `kokek` UD zero-shot drops from `92.90%` (clean) to `90.72%` at 50% noise (**-2.18 pp**, nearly as large as the 100% ASCII drop to `90.27%` / **-2.63 pp**).
- **Hypothesis (H2):** Replacing the binary gate with continuous sentence diacritic density $\rho \in [0, 1]$, a unigram margin test $s_{\text{ascii}}^* - s_{\text{exact}}^* > \tau(\rho)$ for ASCII-foldable tokens when $0 < \rho < \rho_{\text{clean}}$ (default $\rho_{\text{clean}} = 0.85$), and a density-scaled clean prior $\Delta(\rho) = \Delta_0 + \alpha \cdot \rho$ substantially closes the 25% and 50% mixed-noise drop while keeping 0% clean-Turkish accuracy unchanged.
- **Protocol:** Tune $(\rho_{\text{clean}}, \tau(\rho), \alpha)$ strictly on dev; evaluate across **0%, 25%, 50%, and 100%** word-level ASCII noise on `TrMor2018 <DOC>` (in-domain and `UD zero-shot`) and `UD 2.18` (BOUN, IMST, Kenet, Penn) against legacy `kokek` binary-gate, `Zemberek 0.18.0 + GPA Deasciifier`, `Zemberek 0.18.0 ignoreDiacritics`, and `akana-core + Deasciifier` with paired McNemar + Holm correction.

### Experiment 3 (J1): Noise-Augmented Structured Perceptron Training
- **Motivation:** `secim.kkm1` is trained purely on clean orthography, creating distribution shift on lexical/surface features `h(9..18)` under ASCII noise.
- **Hypothesis (H3):** Training with deterministic multi-regime noise augmentation (`--noise-mix 0.70,0.15,0.15`: 70% clean, 15% 50%-word-stripped, 15% 100%-ASCII on training folds only, generating candidate pools in `Flexible` mode and aligning gold tags against restored `(root, pos, morphemes)`) significantly improves 50% and 100% ASCII disambiguation while maintaining $\Delta_{\text{clean}} \ge -0.05\text{ pp}$ on clean `TrMor2018` dev/test.
- **Protocol:** Compare clean-only vs noise-mixed `secim.kkm1` across 0%/25%/50%/100% noise (with and without J2) to isolate the additive vs synergistic contributions of inference gating (J2) and training augmentation (J1).

### Experiment 4: `AnalysisMode::Informal` Social-Media & Colloquial Evaluation
- **Design (`core-engine.md` §4.4):** Opt-in colloquial layer ahead of `Flexible` combining:
  1. Letter elongation collapse ($\ge 3$ repeats: `çooook` → `çok`, `güzeeeel` → `güzel`),
  2. Spoken Turkish verb contraction expansion (`-AcAk` contractions `yapcam` → `yapacağım`, `-Iyor` `-r`-drop `geliyom` → `geliyorum`, negated `yapmıcam` → `yapmayacağım`),
  3. ~120 curated colloquial/fused forms (`deil` → `değil`, `herşey` → `her şey`, `saol` → `sağ ol`),
  4. Candidate-union scoring with an informal prior penalty so valid formal homographs (`"bi"` in technical text) are preserved.
- **Hypothesis (H4):** `AnalysisMode::Informal` substantially improves root/stem recovery and OOV reduction on Turkish social-media / conversational corpora without breaking `Strict` 1,293,700-word Zemberek parity (structurally isolated) and with minimal clean-text false rewrites.
- **Protocol:** Evaluate `Strict` vs `Flexible` vs `Informal` on (a) clean `TrMor2018 <DOC>` (measuring clean regression rate), (b) Turkish social-media / colloquial normalization benchmarks (e.g., IWT / social-media dev/test splits), and (c) downstream noisy-query IR retrieval.

### Experiment 5: Pure-Rust WASM-Safe Spellcheck (`Analyzer::suggest()`)
- **Design (`core-engine.md` §4.5):** Zero external deps and **0 extra binary bytes**: Tier A diacritic-only restoration (`0.25`/diacritic via `Flexible` + `analiz_yuzeyi`), followed by Tier B weighted Damerau-Levenshtein (Turkish Q-keyboard neighbor cost `0.6`, diacritic swap `0.25`, standard edit `1.0`, max cost `2.0`) over `KKL1`'s existing 1,320-bucket `g_prefix2`/`a_prefix2` sorted stem index + automaton suffix re-attachment.
- **Hypothesis (H5):** Exploiting `KKL1`'s prefix-indexed stem table and `< 5 µs` automaton check delivers competitive top-1 / top-5 Turkish spelling correction at `< 1 ms`/misspelled word in native Rust and browser WASM with zero additional binary footprint.
- **Protocol:** Measure top-1 / top-5 suggestion accuracy, latency per misspelled word (native + Node/browser WASM), and RSS against Zemberek's `TurkishSpellChecker` on synthetic and real-world Turkish typo benchmarks.

### Experiment 6: Structured Viterbi UPOS Decoder (`ud/upos.rs`)
- **Motivation:** In the frozen SIGTURK 2027 evaluation, `kokek`'s greedy left-to-right `UposModel::sec` achieved `91.36%` 4-treebank micro UPOS vs `93.01%` for treebank-matched neural `Stanza 1.15.0` (`-1.65 pp`), despite `upos_ozellikleri` already computing previous-tag transition features `t1` (`h(123, 125..128, 134, 145, 157)`) and `(t1, t2)` (`h(124, 149)`).
- **Hypothesis (H6):** Decomposing `upos_ozellikleri` into token emissions (`emit[i][0..17]`) + exact 1st-order (`17×17`) or beam-pruned 2nd-order (`beam = 8`) Viterbi transitions—paired with structured Viterbi perceptron training in `egit_upos`—recovers a meaningful share of the `-1.65 pp` UPOS gap against neural taggers while preserving zero-copy `upos.kkm1` `i32` speed and `< 15 MB` RSS.
- **Protocol:** Evaluate on full `UD 2.18` test splits (`49,637` MWT tokens: `BOUN`, out-of-domain `IMST`, `Kenet`, `Penn`) with paired McNemar vs greedy `upos.kkm1` and matched `Stanza 1.15.0`, plus 5-process single-core `taskset -c 5` throughput.

### Experiment 7: WASM-Slim Profile (`< 2.2 MB` Raw) Accuracy–Size Pareto Study
- **Design (`binary-formats.md` §5.2):** Using the **exact same `KKL1` and `KKM1` runtime readers**, evaluate two orthogonal, format-compatible size levers:
  1. `KKL1` verified-only profile (`FLAG_INCLUDES_CORPUS_PROPER = 0`), omitting `26,690` noisy `proper-from-corpus.dict` entries (`1,799,760 B` → `~1,120,000 B` raw / `~425 KB` `gzip -9`),
  2. J7 + magnitude-pruned `secim.kkm1` (`164,452` → `~75,000–85,000` weights; `1,450,824 B` → `~780 KB` raw).
- **Hypothesis (H7):** Combining both levers brings the full self-contained browser WASM bundle below **`2.2 MB` raw** (`~2.18 MB` raw / `~1.25 MB` `gzip -9`, vs `3.60 MB` raw / `2.13 MB` `gzip -9` full-parity S7) with minimal accuracy loss on standard text and IR benchmarks.
- **Protocol:** Sweep pruning thresholds $\tau \in \{0, 0.05, 0.1, 0.2, \dots\}$ × `{full 6-dict, verified 5-dict}` and plot the Pareto frontier of raw/`gzip -9` WASM size vs `TrMor2018 <DOC>` root/full accuracy, `UD 2.18` lemma accuracy, and `TQuAD-2`/`SciFact-TR`/`NFCorpus-TR` BM25 `nDCG@10`.

---

## 3. LRE Paper Organization & Reproducibility Discipline

1. **Frozen Conference Baseline:** `makale/sigturk/` stays frozen at `430af6a` (`sigturk-2027-taslak`). All LRE tables, plots, and experiment scripts will be versioned separately under `v0.3+` referencing exact `data/BINARY.sha256` and `data/MODELLER.sha256` digests.
2. **Statistical Rigor:** Every new model/inference comparison (J7, J2, J1, Informal, Viterbi UPOS, WASM-slim) reports 5-process single-core `taskset -c 5` median `[min–max]` throughput, cold latency / peak `VmHWM` RSS, and paired exact McNemar (or document-clustered bootstrap / TOST where applicable) with Holm-Bonferroni family-wise correction.
3. **Zero Data Leakage:** `UD_Turkish-IMST` (`CC BY-NC-SA 4.0`) and `handtagged` remain locked out of all training runs; all hyperparameter tuning (J7 feature selection, J2 thresholds, J1 noise mix, WASM-slim pruning threshold $\tau$) uses `<DOC>` dev splits exclusively.
