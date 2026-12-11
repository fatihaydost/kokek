---
status: superseded
superseded-by: 0006-zemberek-0201-parity.md
---

# 0003: Bidirectional Data-Driven Automaton and Strict Parity Guarantee

> **Note:** The Zemberek `0.17.1` parity target in this ADR was superseded in v0.4 by [ADR-0006](0006-zemberek-0201-parity.md) (Zemberek `0.20.1` segmentation-level parity). The single data-driven bidirectional CSR automaton and `AnalysisMode` isolation decisions remain active.

Replace the imperative morphotactic match functions in `src/morfotaktik.rs` with a single static, data-driven state/transition table and shared condition evaluator in `kokek-core::automaton` powering both analysis and surface generation, while isolating `Strict`, `Flexible`, and `Informal` behind `AnalysisMode` so `Strict` permanently preserves 100.00% Zemberek 0.17.1 candidate parity across all 1,293,700 golden words.

## Context

In v0.1, `src/morfotaktik.rs` (1,793 lines) encodes transitions imperatively in two large functions (`gecisler` and `fiil_gecisleri`) that only run forward during analysis, and `src/lib.rs` (2,596 lines) duplicates recursive graph search across `coz`/`ara` and `coz_ascii`/`ara_ascii`. Adding morphological generation (`generate`, `attach`) or noisy/colloquial Turkish support without restructuring would either duplicate the morphotactic rules—causing inevitable drift—or risk regressing exact Zemberek 0.17.1 candidate parity (`0` extra, `0` missing across 1,293,700 words: `kume.tsv` 163,112 + `fiil_kume.tsv` 757,193 + `isim_tur_kume.tsv` 207,004 + `fiil_tur_kume.tsv` 166,391).

## Decision

1. **Single data-driven transition table (`automaton`):** Express states, outgoing transitions, suffix archiphoneme templates, and root/history predicates as compact static data evaluated by one shared condition engine.
2. **Unified bidirectional engine:**
   - `analyze` traverses the table using a zero-cost `MatchPolicy` trait (`ExactPolicy` vs `AsciiPolicy`), eliminating the `coz`/`ara` vs `coz_ascii`/`ara_ascii` duplication via monomorphization.
   - `generate(root, pos, morphemes)` and `attach(word, suffix_spec)` walk the exact same transition table and `phonology` template realization engine, verified by round-trip property tests (`analyze(generate(...))` recovers the target morpheme chain).
3. **Orthographic mode isolation (`AnalysisMode`):**
   - `AnalysisMode::Strict`: exact orthography; permanently locked to 100.00% Zemberek 0.17.1 `CandidateParity` (`0` extra, `0` missing on all 1,293,700 primary golden words, plus zero regression against [docs/tarihce/BASELINE.md](../tarihce/BASELINE.md) on the secondary closed-class, numeral, and TrMor suites).
   - `AnalysisMode::Flexible`: diacritic-tolerant ASCII folding and confidence-gated restoration layered without mutating `Strict` transitions.
   - `AnalysisMode::Informal`: opt-in colloquial/social-media normalization (`yapcam`, `geliyom`, elongations) layered above `Flexible` so `Strict` candidate sets never change.

## Considered Options

- **Maintain a separate rule table for `generate` / `attach`:** Faster initially, but duplicates Turkish morphotactic exceptions (pronouns, `su`, `de`/`ye`, `CompoundP3sg`, `InverseHarmony`, verb aorist/causative/passive rules) and guarantees divergence over time.
- **Embed informal/colloquial transitions directly into the core morphotactic graph:** Simplifies single-pass lookup, but pollutes `Strict` candidate sets and breaks Zemberek 0.17.1 golden parity and SIGTURK benchmark reproducibility.

## Consequences

- Bug fixes in phonology or morphotactics automatically fix exact analysis, ASCII-flexible analysis, and surface generation in one place (high locality).
- Every v0.3 strangler-fig implementation slice (S1→S8) must pass the full 1,293,700-word Zemberek golden parity check with `0` extra and `0` missing analyses before landing.
- See [core-engine.md](../specs/core-engine.md) for the transition table schema, `MatchPolicy` trait, and `generate`/`attach` contracts.
