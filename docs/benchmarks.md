# kokek benchmarks (v0.5.0 and historical v0.3)

> **Türkçe:** [olcumler.md](olcumler.md) · **Architecture:** [ARCHITECTURE.md](ARCHITECTURE.md) · **Glossary:** [GLOSSARY.md](GLOSSARY.md)

This page collects current `kokek 0.5.0` verification results and older `v0.3` benchmarks that have not yet been re-run on `v0.5.0`.

## 1. Zemberek 0.20.1 segmentation parity (`v0.5.0`)

The reference is **Zemberek `0.20.1` JAR** with the lexicon pinned at `master` commit `4ff17019` ([ADR-0006](adr/0006-zemberek-0201-parity.md)). The table below was reproduced on `v0.5.0` on 2026-12-06 (`olc_kume`; `tools/altin-veri.sh` generates the `0.20.1` goldens):

| Suite | Words | Exact words | True positives | Extra | Missing |
|---|---:|---:|---:|---:|---:|
| `kapali_kume` | 88,520 | 88,520 | 11,296 | 0 | 0 |
| `kume` (`TrMorphTester`) | 163,112 | 163,017 | 267,267 | 279* | 0 |
| `isim_tur_kume` | 212,183 | 212,183 | 237,330 | 0 | 0 |
| `fiil_tur_kume` | 167,504 | 167,491 | 258,328 | 23* | 0 |
| `fiil_kume` | 717,396 | 717,396 | 1,000,667 | 0 | 0 |
| **5 non-numeric suites total** | **1,348,715** | **1,348,607** | **1,774,888** | **302*** | **0** |
| `sayi_kume` | 23,488 | 23,414 | 5,829 | 34 | 41 |

- **Scope:** This check measures **segmentation-level** parity (sets of `root+surface+...` strings per word). Full analysis-level equivalence (POS, morpheme tags, zero-surface suffixes, secondary POS) is not measured by this suite.
- **The 302 extra pairs (`*`):** All 302 extra entries (299 unique pairs across 107 words) are the Zemberek `RuleBasedAnalyzer` `currentPaths.size() > 30` BFS pruning artefact. Removing that cap in Zemberek causes every one of those pairs to appear in Zemberek's own output.
- **Numeric suite (`sayi_kume`):** The 34 extra entries consist of 22 curly apostrophes (`’`), 6 alphanumeric proper stems (`A46'dan`), 5 `hh:mm` time tokens, and 1 `1.Ligi'ne`; the 41 missing entries are 25 `hh.00'` time forms and 16 `1-2` ranges.
- **Version stability:** All six golden files are byte-identical across Zemberek `0.20.1`, `0.21.0`, and `master` (`8f85a4c8`).

## 2. Text normalization, deasciification, and spellchecking (`kokek-norm`, Run 3 `c3860fe5`)

Measured under a locked zero-leakage protocol (`Intel Core i5-11400H`, single core `taskset -c 5`; 5 independent cold-process medians for `kokek-norm` throughput, startup, and RSS; `CacheConfig::Disabled` on `typos_4000`) on sealed Run 3 `norm.kkn1` (`SHA-256: c3860fe5...`). Speed ratios against Zemberek are omitted because the Zemberek side in the v0.5 run was a single, barely warmed pass rather than a 5-run warmed protocol.

| Metric | `kokek-norm` (Run 3) | `Zemberek 0.20.1` | Notes |
|---|---:|---:|---|
| Spellchecker `typos_4000` (ctx, Top-1 / Top-5 CI) | `89.22%` / `95.45%` | `55.75%` / `62.17%` | Isolated: `88.30%` / `95.50%`; category breakdown below |
| Spellchecker median latency (`p50`, uncached) | `476.5 µs` | `181.7 µs` | Isolated: `482.1 µs` |
| Normalizer throughput (`#Turki$hTweets`, fresh `Analyzer`) | `18,522` `[17.9k–18.8k]` tok/s | — | 5-process cold median |
| Deasciifier throughput (`#Turki$hTweets`) | `82,784` `[80.5k–86.1k]` tok/s | — | 5-process cold median |
| Cold startup (`Normalizer::new` / w/ `Analyzer`) | `0.031 ms` (`0.628 ms`) | — | Zero-copy `KKN1` attach |
| Native Peak RSS | `21.16 MiB` | — | 5-process cold median |
| Model size (`norm.kkn1` raw / `gzip -9`) | `8.17 MB` / `6.87 MB` | — | Single shared binary |
| WASM slim size / WASM memory w/ `norm.kkn1` | `2,293,670 B` / `12.44 MiB` | — | Slim `< 2.3 MB`; WASM `< 40 MiB` |
| `TrMor2018 <DOC> b%10==9` clean preservation | `99.52%` (`40,447/40,644`) | — | `53.3k` tok/s; independent 2026-12-06 check: kokek `99.53%` CS vs Zemberek `0.20.1` `96.03%` / `0.21.0` `95.78%` CS |
| `#Turki$hTweets` Deasc `Clean-IV` / `Foreign-keep` (CI) | `99.49%` CS / `95.75%` CI | `99.28%` CS / `89.96%` CI | — |
| `#Turki$hTweets` Norm `Clean-IV` (CS) / `Foreign-keep` (CS / CI) | `99.36%` / `74.19%` / `88.17%` | `99.29%` / `57.59%` / `87.93%` | — |
| `#Turki$hTweets` Norm Pure Deascii (CS / CI) | `93.64%` / `93.68%` | `95.92%` / `96.61%` | `+2.20` pp over standalone Deasciifier |
| `#Turki$hTweets` Deasc Pure Deascii (CS / CI) | `91.39%` / `91.48%` | `96.72%` / `96.86%` | Social-media set (see below) |
| `#Turki$hTweets` Norm `1 - WER` (CS / CI) | `87.33%` / `88.85%` | `91.24%` / `93.09%` | Social-media set (see below) |
| `#Turki$hTweets` Norm `Sent Exact` (CS / CI) | `42.40%` / `47.15%` | `57.55%` / `65.50%` | Social-media set (see below) |

### Spelling per-category breakdown (`typos_4000.tsv`, 2026-12-06, Top-1 / Top-5 CI)

| System | `diacritic` | `edit1` | `qkey` | `edit2` | Overall (Top-1 / Top-5) |
|---|---:|---:|---:|---:|---:|
| `kokek-norm` contextual | `99.2%` | `88.9%` | `96.6%` | `72.2%` | `89.22%` / `95.45%` |
| `kokek-norm` isolated | `99.1%` | `87.7%` | `96.3%` | `70.1%` | `88.30%` / `95.50%` |
| `Zemberek 0.20.1` contextual (`TurkishSpellChecker`) | `51.4%` | `85.5%` | `86.1%` | `0.0%` | `55.75%` / `62.17%` |
| `Zemberek 0.21.0` contextual (`TurkishSpellChecker`) | `51.6%` | `85.8%` | `86.4%` | `0.0%` | `55.95%` / `62.17%` |
| `Zemberek master` (`8f85a4c8`) contextual | `51.6%` | `85.7%` | `86.5%` | `0.0%` | `55.95%` / `62.17%` |
| `Zemberek master` `CompactStemEndingSpellChecker` (no LM) | `86.5%` | `61.4%` | `68.9%` | `0.3%` | `54.27%` / `69.85%` |

About `30` points of the `+33.3` pp headline gap come from the `diacritic` and `edit2` categories, which Zemberek's `TurkishSpellChecker` does not target (`+3.2` pp on `edit1`, `+10.1` pp on `qkey`; Zemberek handles diacritics in its deasciifier/normalizer path, and `CompactStemEndingSpellChecker` reaches `86.5%` on diacritics). In addition, `typos_4000` is a synthetic typo set generated using the same Q-keyboard adjacency table as `kokek`'s cost model.

### Social-media gap and known `v0.5.0` caveats

- `kokek-norm` is trained strictly without leakage on clean Turkish web and news text (`moganai/turkishfineweb2-cleaned` / `FineWeb-2`, `ODC-By 1.0`, and the `TrMor2018` training split) with synthetic noise, and zero `#Turki$hTweets` exposure during training or tuning. Zemberek's v2 normalizer is trained on an undisclosed corpus of ~75K (`0.20.1`) / ~85K (`0.21.0`) real noisy-to-clean parallel sentences (`97,884` / `108,981` 1-to-N rewrite entries). The gap on `#Turki$hTweets` is concentrated in colloquial tags: `accent` (`57.35%` vs `85.12%`), `int` (`46.86%` vs `79.17%`), `unint` (`31.17%` vs `57.31%`), `proper` CS (`38.78%` vs `59.75%`), and `joint` (`0.00%`).
- Lowercase abbreviations absent from `S3` can be over-corrected by `Normalizer` (atomic `abbr` `56.83%` CI, pure `OOV-well_formed-abbr` `68.1%` CI; e.g., `tşk → TSK`, `fbi → FB'i`, `yrd → yerde`). This edge case is tracked for `v0.5.1`.

## 3. UD 2.18 UPOS and lemma (`v0.5.0`, 2026-12-06)

Full UD 2.18 test splits (`49,637` MWT surface UPOS tokens, `40,738` alphabetic lemma tokens; `tek_atis_olc ud`) on current `v0.5.0` weights (`crates/kokek-ud-data/data/{lemma,upos}.kkm1`; trained only on `BOUN`, `Kenet`, and `Penn` train/dev, with `UD_Turkish-IMST` completely unseen), alongside treebank-matched in-domain `Stanza 1.15.0` packages:

| Metric / System | BOUN | IMST *(unseen by kokek)* | Kenet | Penn | 4-set micro |
|---|---:|---:|---:|---:|---:|
| **UPOS:** `kokek 0.5.0` (`upos.kkm1`) | `89.66%` | `89.72%` | `92.33%` | `93.91%` | `91.49%` |
| **UPOS:** `Stanza 1.15.0` *(matched packages, in-domain)* | `93.09%` | `93.15%` | `92.22%` | `94.19%` | `93.01%` |
| **Lemma:** `kokek 0.5.0` (`lemma.kkm1`) | `93.98%` | `95.18%` | `93.07%` | `94.12%` | `93.90%` |
| **Lemma:** `Stanza 1.15.0` *(matched packages, in-domain)* | `93.80%` | `93.28%` | `92.24%` | `93.31%` | `93.02%` |

The table above evaluates at the surface-token level (`kiyas/upos_olc.py`). Under the official CoNLL 2018 syntactic-word end-to-end protocol on raw `BOUN` test text (measured 2026-12-06), `kokek 0.5.0` achieves Words `96.15`, UPOS `86.91` (aligned `90.39`), UFeats `84.21` (aligned `87.58`), and Lemmas `88.73` (aligned `92.29`). On the same protocol, `Zemberek 0.21.0`'s native UD formatter scores Words `96.38`, UPOS `87.57` (aligned `90.86`; `90.20%` on gold words), UFeats `83.09`, and Lemmas `88.64`, while `Stanza 1.15.0` (`boun_nocharlm`) scores Words `96.25`, UPOS `89.97` (aligned `93.47`), UFeats `82.75`, and Lemmas `90.39`.

## 4. Tantivy verification example (`v0.5.0`)

`cargo run --release -p kokek-tantivy --example kiyas` (verified on `v0.5.0`):

- Standard Turkish (`25` queries): Snowball `17/25` (`68.0%` recall, `94.4%` precision), `kokek` single-root `24/25` (`96.0%` / `100.0%`), `kokek` two-stage `25/25` (`100.0%` / `92.6%`).
- ASCII queries (`14` queries): Snowball `5/14` (`35.7%`), `kokek` flexible `14/14` (`100.0%` / `100.0%`).

## 5. Packages, binary sizes, and licensing (`v0.5.0`)

| Package | Version | License | Runtime dependencies / Notes |
|---|---:|---|---|
| `kokek-core` | `0.5.0` | `MIT OR Apache-2.0` | `0` external deps, `#![forbid(unsafe_code)]`, `lexicon.kkl1` (`KKL2`) + `secim.kkm1` |
| `kokek-ud-data` | `0.5.0` | `CC-BY-SA-4.0` | `0` deps, `#![forbid(unsafe_code)]`, opt-in (`ud`) `lemma.kkm1` + `upos.kkm1` |
| `kokek-norm` | `0.5.0` | `MIT OR Apache-2.0` | `kokek-core` only (`0` external deps), `#![forbid(unsafe_code)]`, `norm.kkn1` (`ODC-By 1.0` Produced Work) |
| `kokek` | `0.5.0` | `MIT OR Apache-2.0` | Root facade crate (`default = []`; optional `norm`, `ud`, `slim`, `serde`, `rayon`) |
| `kokek-cli` | `0.5.0` | `MIT OR Apache-2.0` | `0` external deps (`kokek-core` + default `kokek-norm`), `#![forbid(unsafe_code)]` |
| `kokek-tantivy` | `0.5.0` | `MIT OR Apache-2.0` | `kokek` + `tantivy 0.27`, `#![forbid(unsafe_code)]` |
| `kokek-wasm` | `0.5.0` | `MIT OR Apache-2.0` | `0` JS deps; full `3,930,098 B` (`2,288,426 B` gz9), slim `2,293,670 B` (`1,158,555 B` gz9); lazy `norm.kkn1` (`12.44 MiB` linear memory) |
| `kokek` (Python) | `0.5.0` | `(MIT OR Apache-2.0) AND CC-BY-SA-4.0` | PyO3 `abi3` (Python ≥ 3.10), bundles `ud` + `kokek-norm`, PEP 561 `.pyi` |

Binary artifact sizes:
- `crates/kokek-core/data/lexicon.kkl1`: `1,828,200 B` (`1.83 MB`, `67,465` roots); `lexicon_slim.kkl1`: `1,209,400 B` (`1.21 MB`).
- `crates/kokek-core/data/secim.kkm1`: `1,464,208 B` (`1.46 MB`); `secim_slim.kkm1`: `627,856 B`; intermediate training file `data/secim.bin`: `1,993,500 B` (`1.99 MB`).
- `crates/kokek-norm/data/norm.kkn1`: `8,172,936 B` (`8.17 MB` raw, `6,869,288 B` / `6.87 MB` `gzip -9`).
- `crates/kokek-ud-data/data/lemma.kkm1`: `620,768 B` (`0.62 MB`; `data/lemma.bin` `728,340 B` / `0.73 MB`); `upos.kkm1`: `1,944,264 B` (`1.94 MB`; `data/upos.bin` `3,716,148 B` / `3.72 MB`).

## 6. Historical measurements (`v0.3`, November 2026)

The core accuracy, throughput, memory, and extrinsic retrieval/classification tables below predate the `v0.4` model retraining (2026-11-29) and have not been re-measured on `v0.5.0`. Every figure and competitor version comes from the archived result files in the separate paper experiment repository and [tarihce/V03_BENCHMARKS.md](tarihce/V03_BENCHMARKS.md).

### TrMor2018 disambiguation, speed, and memory (v0.3)

Single core (`Intel Core i5-11400H`, `taskset -c 5`). Accuracy on `<DOC> b%10==9` (`32,784` words, `2,905` sentences); throughput and load times on the full `TrMor2018` corpus (`34,673` sentences, `460,669` tokens; 5 independent cold processes, median `[min–max]`, ≥ `2.0` s/run). Speed ratios are shown only where both tools have disjoint 5-run ranges.

| Tool | Coverage | Selected root (`<DOC>`) | Tokens/sec *(5-run median `[min–max]`)* | Speed ratio | Load | RSS (speed / eval) |
|---|---:|---:|---:|---:|---:|---:|
| `kokek` (Viterbi, in-domain `secim`) | `98.88%` | `95.83%` (`93.79%` aligned / `90.81%` strict) | `346,628` `[321,921–362,446]` | baseline | `1.0 ms` | `17.5 MB` / `16 MB` |
| `kokek` (greedy) | `98.88%` | `95.84%` | `368,535` `[338,727–390,729]` | — | `1.0 ms` | `17.5 MB` / `16 MB` |
| `kokek` (UD zero-shot, out-of-domain) | `98.88%` | `92.99%` | `268,612` `[246,347–271,942]` | — | `3.0 ms` | `17.8 MB` / `16 MB` |
| `akana-core 0.12` (Rust) | `98.88%` | `92.93%` | `97,208` `[95,614–98,287]` | `3.57×` | `57.0 ms` | `55.2 MB` / `54 MB` |
| `Zemberek 0.17.1` (Java, uncached / cached) | `98.89%` | `93.61%` | `30,206` `[29,736–31,112]` / `34,754` `[33,547–34,810]` | `11.48×` / `9.97×` | `983 / 1,141 ms` | `290.5 / 312.5 MB` |
| `Zemberek 0.18.0` (Java, uncached / cached) | `98.90%` | `92.65%` | `63,071` `[60,935–70,905]` / `78,212` `[76,333–96,274]` | `5.50×` / `4.43×` | `1,121 / 1,165 ms` | `452.2 / 520.7 MB` |

- `kokek` is trained on `TrMor2018 <DOC> b%10<8` and therefore holds an in-domain advantage; running the same analyzer with UD weights (`kokek UD zero-shot`) scores `92.99%`.
- Hardware counters (`perf stat -e instructions:u`, `taskset -c 5`, net of load): on `163,112` `TrMorphTester` words, `kokek` executes `56,323` instructions/word (`IPC = 1.76`) vs `akana-core 0.12` at `153,038` (`IPC = 1.48`); on `TrMor2018 <DOC>` sentences, `kokek` executes `18,145` instructions/token (`IPC = 1.38`).
- Cold startup ([tarihce/V03_BENCHMARKS.md](tarihce/V03_BENCHMARKS.md)): `Analyzer::new()` (`default = []`) takes `0.622 ms` `[0.594–0.655]` (`3.48–3.61 MB` isolated `VmHWM`), full cold UD chain `1.13–1.33 ms` (`8.72–8.82 MB`), and `examples/hiz` (`--features ud`, `40,866` tokens) runs at `94,103` `[82,410–96,531]` tok/s (`14.05 MiB` RSS).

### Flexible ASCII tolerance (v0.3)

`TrMor2018 <DOC>` (`32,784` tokens) and `TrMorphTester k ≥ 7` (`39,325` words):

- `TrMor2018 <DOC>` clean → `100% ASCII`: `kokek (+flexible)` goes from `95.75%` (`0.14%` clean root corruption) to `94.64%` (`93.04%` on diacritic-bearing tokens, `86.67%` on `k ≥ 7`). Baselines: `Zemberek 0.18.0 + GPA Deasciifier` `91.68% → 91.64%`, `akana-core 0.12 + Deasciifier` `92.76% → 91.20%`; without tolerance, `kokek` scores `51.65%` and `Zemberek 0.18.0` `50.37%`.
- `TrMorphTester k ≥ 7`: `kokek` keeps `100.0%` candidate coverage (`kok_esnek` `19.98 µs`, `cozumle_ascii` `3.60 µs`), whereas `akana-core 0.12 + Deasciifier` drops to `51.42%` (`13.36%` at `k ≥ 10`) at `488.59 µs`, and `Zemberek 0.18.0 ignoreDiacritics` runs at `39.67 / 45.24 µs`.

### UD 2.18 speed, neural comparison, and segmentation F1 (v0.3)

- **Single-core throughput (`UD test × 8`, 5-process median `[min–max]`):** `kokek cumle_tam` `87,329` `[80,132–90,995]` tok/s, `kokek cumle_tam +flexible` `68,560` `[66,932–69,289]`, `akana-core 0.12` (root selection) `95,410` `[93,655–99,823]`, `Zemberek 0.18.0` `82,062` / cached `129,728`, `Zemberek 0.17.1` `31,503` / `35,959`, `Stanza 1.15.0` (`imst`, 1 CPU) `388.5` `[377.3–402.5]` (`224.8×`, `2,070.5 MB` RSS), `Trankit 1.1` (1 CPU, IMST only) `133.5` `[132.0–134.8]` (`654.2×`, `2,635.6 MB` RSS). Single-run `RTX 3050` GPU runs: `Stanza 1.15.0` `3,413.3` tok/s (clean, `1,693.9 MB`), `Trankit 1.1` `3,809.6` tok/s (`2,527.4 MB`; no speedup ratio printed for single runs).
- **Rule-based UD 2.18 lemma (`40,738` tokens, BOUN / IMST / Kenet / Penn, 4-set micro):** `kokek` (v0.3 lemma) `93.88 / 95.03 / 93.07 / 93.96` (`93.82%`), `akana-core 0.12` `91.22 / 93.58 / 90.34 / 91.68` (`91.44%`), `Zemberek 0.18.0` `91.48 / 93.77 / 90.48 / 88.61` (`90.98%`), `Zemberek 0.17.1` `91.92 / 93.10 / 89.84 / 88.05` (`90.61%`). *(Current `v0.5.0` UD lemma/UPOS numbers are in Section 3 above; the old v0.3 mapped-POS comparison for `Zemberek 0.17.1/0.18.0` predates `Zemberek 0.21.0`'s native UD formatter.)*
- **Segmentation F1 (Token / Sentence):**

| Tool | BOUN | IMST | Kenet | Penn |
|---|---:|---:|---:|---:|
| `kokek` | `98.96% / 92.96%` | `99.41% / 98.55%` | `100.00% / 97.28%` | `98.21% / 90.61%` |
| `Zemberek 0.18.0` | `98.94% / 90.98%` | `99.32% / 96.82%` | `100.00% / 97.10%` | `97.89% / 90.60%` |
| `Zemberek 0.17.1` | `98.94% / 90.82%` | `99.32% / 97.04%` | `100.00% / 97.10%` | `97.95% / 90.42%` |
| `akana-core 0.12` | `98.38% / 89.51%` | `97.07% / 96.01%` | `100.00% / 97.10%` | `97.14% / 88.23%` |

### Tantivy indexing, BM25 IR, hybrid RAG, and classification (v0.3)

- **Tantivy `163k` lexicon comparison (`TrMorphTester` `163,078` words, 5-run median `[min–max]`):** Turkish Snowball conflates only `3.0%` of same-root word pairs (`99.3%` precision, `97.0%` under-stemming; `462,587` `[421,446–517,005]` words/s). `kokek` achieves `100.0% / 100.0%` on single-root pairs and `85.4%` (`88,365` `[86,422–99,738]` words/s, selective) / `100.0%` (`117,965` `[104,380–121,399]` words/s, two-stage) gold root coverage across all words.
- **Tantivy news indexing (`TTC-4900 × 2`, `9,800` articles, `2,633,242` words, 5-process median `[min–max]`):** `kokek` two-stage `526,396` `[514,436–552,889]` words/s (`1,959` docs/s), selective `309,950` `[305,988–316,808]` words/s (`1,154` docs/s), `Snowball` `1,219,828` `[1,182,257–1,223,228]` words/s (`4,539` docs/s).
- **BM25 retrieval (3 sets / `3,132` queries: `TQuAD-2`, `SciFact-TR`, `NFCorpus-TR`, `nDCG@10`):** On clean queries, `Prefix-5 + ASCII-Fold` (`58.43`) and `Prefix-5` (`58.38`) lead 3-set macro while `kokek Stem` (`78.89`, `TQuAD-2` `88.01`) and `kokek Deep Root` (`78.87`) lead `3,132`-query micro (top group statistically indistinguishable, $p_{\mathrm{Holm}} \ge 0.83$; `Snowball` `56.49 / 77.25`; `Surface` `51.92 / 72.41`). On `100% ASCII` queries, `Prefix-5 + ASCII-Fold` (`58.43 / 78.42`) leads, while `kokek (+flexible)` recovers `56.47–56.68` macro / `77.00–77.07` micro while preserving dictionary roots/stems (the `akana` baseline in this result file is recorded as `akana 0.11.0`: `56.55 / 77.13`).
- **Hybrid RAG (`RRF`, $k = 60$, `3,132` queries):** Dense-only `multilingual-e5-small` scores `55.74 / 47.19` macro (`73.48 / 64.10` micro) vs `RRF + kokek Stem +flexible` at `60.68 / 56.90` macro (`78.98 / 74.89` micro; `Prefix-5 + ASCII-Fold` `61.63 / 57.64` macro, `79.29 / 75.35` micro). Dense-only `BAAI/bge-m3` scores `57.19 / 52.11` macro (`75.61 / 71.10` micro) vs `RRF + kokek Stem +flexible` at `61.12 / 59.30` macro (`79.80 / 77.98` micro), significantly outperforming `RRF + Surface + ASCII-Fold` (`59.06 / 57.72` macro, `77.95 / 76.77` micro) on both clean and `100% ASCII` queries.
- **Text classification (`TTC-4900` 5×5 CV):** `kokek Deep Root` reduces vocabulary from `107,705` to `30,790` (`-71.41%`, Heaps $\beta = 0.5357$), reaching `92.05%` `LinearSVM` F1 clean and `92.03% → 91.85%` (`100% ASCII`) with `+flexible` (`BPE 16k` `91.73% → 85.41%`; `Snowball` `91.90% → 90.36%`; the `akana` row in this result file is recorded as `akana 0.11.0`: `92.05%`, `+Deasciifier` `91.99% → 91.80%`).

## 7. Verification and reproduction

Evaluation corpora are not tracked in the repository. To verify binary integrity and regenerate golden suites:

```bash
./tools/modelleri-egit.sh --verify-only   # Verify KKL2 and KKM1 SHA-256 checksums
./tools/norm-egit.sh --verify-only        # Verify KKN1 SHA-256 checksum
./tools/veri-indir.sh                     # Fetch veri/{trmor,ud} and benchmark corpora
./tools/altin-veri.sh                     # Generate Zemberek 0.20.1 goldens -> veri/altin-0.20.1/
cargo run --release -p kokek-train --bin olc_kume -- veri/altin-0.20.1/kume.tsv
```

See [kiyas/README.md](../kiyas/README.md) for competitor harnesses and [tarihce/V03_BENCHMARKS.md](tarihce/V03_BENCHMARKS.md) for the historical `v0.3` before/after engineering report.
