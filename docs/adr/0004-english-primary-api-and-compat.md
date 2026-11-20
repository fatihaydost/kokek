---
status: accepted
---

# 0004: English-Primary Public API with Turkish Aliases and Migration Adapters

Adopt idiomatic English as the primary public API across **every** crate and binding (`kokek-core`, `kokek-tantivy`, `kokek-python`, `kokek-wasm`, `kokek-cli`), eliminate leaked Turkish enum strings from English surfaces, retain zero-cost Turkish compatibility aliases in `pub mod tr` (and binding aliases), and ship 1-line Python compatibility adapters for `zeyrek` and `TurkishStemmer`.

## Context

In v0.1 (`430af6a`), Python (`python/src/lib.rs`, `__init__.pyi`) and WASM (`wasm/kokek.js`, `kokek.d.ts`) already adopted English primary names while Rust core (`src/lib.rs`) and Tantivy (`tantivy/src/lib.rs`) stayed Turkish-only (`Cozumleyici`, `Analiz`, `Tur`, `ParcaTuru`, `Kip`, `kaydet`). This split forced every binding to translate concepts manually, duplicated `#[pymethods]` wrappers in `python/src/lib.rs`, and leaked raw Turkish literals (`"kelime"`, `"sayi"`, `"noktalama"`, `"adres"`, `"Isim"`, `"Fiil"`, `"Sifat"`, `"Ozel"`) into English `.pyi` and `.d.ts` types. Meanwhile, many Turkish Python NLP projects still import `zeyrek` or `TurkishStemmer` and benefit from zero-friction drop-in migration.

## Decision

1. **Unified English primary surface:** Standardize all crates and bindings on the canonical vocabulary in [GLOSSARY.md](../../GLOSSARY.md): `Analyzer`, `AnalyzerBuilder`, `Analysis`, `Morpheme`, `Token`, `Span`, `SpanKind` (`Word`, `Number`, `Punctuation`, `Address`), `Pos`, `AnalysisMode` (`Strict`, `Flexible`, `Informal`), `CacheConfig`, `UdFeats`, and `UposTag`.
2. **No leaked Turkish literals on English surfaces:** `SpanKind` serializes as `"word" | "number" | "punctuation" | "address"` and `Pos` uses English names (`"Noun"`, `"Verb"`, `"Adjective"`, `"ProperNoun"`, etc.) in English Python/WASM/JSON APIs.
3. **Zero-overhead Turkish compatibility layer:**
   - Rust (`kokek-core::tr` and root `kokek` façade): re-export type aliases (`Cozumleyici`, `Analiz`, `Ek`, `Tur`, `Parca`, `ParcaTuru`, `Okuma`) and thin delegating helpers without duplicating engine logic.
   - `kokek-tantivy`: English primary registration (`register`, `TokenizerMode`, `QueryParser` helpers) with thin Turkish aliases (`kaydet`, `Kip`, `sorgu_ayristirici`).
   - Python & WASM: retain existing Turkish aliases as thin delegations rather than duplicated method bodies.
4. **Python migration adapters (`kokek.compat`):** Provide lightweight, 1-line drop-in compatibility shims for `zeyrek.MorphAnalyzer` and `TurkishStemmer.TurkishStemmer` in pure Python backed by `kokek.Analyzer`, allowing legacy pipelines to switch imports without rewriting business logic.

## Considered Options

- **Keep Rust/Tantivy Turkish-only and translate only in Python/WASM:** Perpetuates two incompatible mental models across the repo, leaks Turkish `Debug`/string tags into bindings, and creates friction for non-Turkish Rust and search-engine users.
- **Remove Turkish aliases completely in v0.3:** Breaks existing Turkish-language scripts, documentation, and v0.1 users unnecessarily when thin aliases have zero runtime cost.

## Consequences

- Every crate, spec, type stub (`.pyi`, `.d.ts`), and CLI flag speaks one consistent domain language.
- Changing serialized `SpanKind` (`"kelime"` → `"word"`) and `Pos` (`"Isim"` → `"Noun"`) values in English JSON/Python APIs is a documented v0.3 breaking change; legacy WASM C ABI endpoints remain backward-compatible until deprecated.
- `kokek.compat` lowers adoption friction for existing `zeyrek` and `TurkishStemmer` users without polluting `kokek-core`.
