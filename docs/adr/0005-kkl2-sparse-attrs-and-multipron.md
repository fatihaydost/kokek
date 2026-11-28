---
status: accepted
---

# 0005: `KKL2` (`version = 2`) Sparse Extended Attributes & Multi-Pronunciation

Extend the zero-copy compiled lexicon binary format introduced in [ADR-0002](0002-versioned-zero-copy-binary-formats.md) from `KKL1` (`version = 1`, 192-byte header, 16 sections) to **`KKL2`** (`magic = b"KKL1"`, `version = 2`, **208-byte header**, **17 sections**) to support the 2026 Zemberek dictionaries (pinned at commit `4ff1701951f6c145813da2f24da1a758c1028874`), sparse extended lexical attributes (`ExtRootFlags`), and multiple phonetic pronunciations per root (`PronIter<'a>`) with **0 bytes of runtime heap allocation** and **`#![forbid(unsafe_code)]`**.

## Context

In [ADR-0002](0002-versioned-zero-copy-binary-formats.md), `KKL1` v1 packed every per-root attribute into `root_flags: [u16; root_count]` (`bits 0..=15` completely occupied: 11 morphophonemic `Oznitelik` bits, `TIME`, and 4 sparse-table presence bits) and required strictly ascending unique `root_id` entries in Section 12 (`extra_pron`).

Upgrading `data/zemberek/*.dict` from Zemberek `0.17.1` (`66,865` lines) to Zemberek `master` commit `4ff1701951f6c145813da2f24da1a758c1028874` (`0.20.1` + `#428`/`#430`, 6 `.dict` files, `67,511` non-empty/non-comment dictionary entries across `67,561` lines; `locations-tr.dict` remains excluded) introduces two requirements `KKL1` v1 cannot represent:

1. **Extended lexical attributes:** `Vulgar` (`44` entries), `LocaleEn` (`72`), `NoQuote` (`98`), `FamilyMember` (`32`), `NoSuffix` (`25`), `NounConsInsert_n` (`54`), `ImplicitP1sg` (`16`), `ImplicitP2sg` (`16`), `ImplicitDative` (`8`), `Reciprocal` (`48`), `NonReciprocal` (`1`), `Reflexive` (`4`), `Informal` (`18`), and optional non-dropped `LastVowelDrop` variants (`6` `Ref:` entries: `atıf`, `avuç`, `mühür`, `omuz`, `zehir`, `fuhuş`). Only `410` roots out of `67,465` (`0.61%`) carry any extended attribute.
2. **Multiple phonetic pronunciations per root:** `75` dictionary entries (`72` with 2 readings, `3` with 3 readings: `CIA`, `AI`, `VOA`, plus `OpenAI [Pr:opınayi,opıneyay; A:LocaleEn]`, etc.) specify comma-separated `Pr:` readings that drive vowel and consonant harmony.

At the same time, `kokek_wasm_slim.wasm` must remain under `2,300,000 B` raw with `0` external dependencies and `0 B` heap allocation on load.

## Decision

1. **Keep magic `b"KKL1"` and bump `version: u16` from `1` to `2` (`KKL2`):**
   - Readers inspect `magic` (`0..4`) and `version` (`4..6`) before checking the full 208-byte header size, so both v1 readers loading v2 files and v2 readers loading v1 files (even bare 192-byte v1 headers) fail fast with `KokekError::UnsupportedVersion`. There is no dead dual-version decoder code.

2. **Expand the header from 192 bytes to 208 bytes (8-byte aligned):**
   - Bytes `0..64` are unchanged from v1.
   - Bytes `64..68`: `extra_attr_count: u32`.
   - Bytes `68..72`: `reserved: u32` (must be `0`; validated on load → `InvalidLayout`).
   - Bytes `72..208`: `sections: [(u32, u32); 17]` (`17 × 8 = 136 B`), adding Section `16` (`SEC_EXTRA_ATTRS`).

3. **Store `ExtRootFlags(u16)` in sparse sorted Section 16 (`extra_attrs`):**
   - Record layout: `[(root_id: u32, ext_flags: u16, pad: u16); extra_attr_count]`, sorted strictly ascending by `root_id`, `pad == 0`, `(ext_flags & !0x3FFF) == 0` (`bits 0..=13` defined, `bits 14..=15` reserved `0`).
   - Lookup uses `O(log k)` binary search (`<= 9` comparisons over `410` entries = `3,280 B` raw in L1 cache, `0 B` heap).
   - Bit assignments: `0: VULGAR`, `1: LOCALE_EN`, `2: NO_QUOTE`, `3: FAMILY_MEMBER`, `4: NO_SUFFIX`, `5: OPT_LAST_VOWEL_DROP`, `6: NOUN_CONS_INSERT_N`, `7: IMPLICIT_P1SG`, `8: IMPLICIT_P2SG`, `9: IMPLICIT_DATIVE`, `10: RECIPROCAL`, `11: NON_RECIPROCAL`, `12: REFLEXIVE`, `13: INFORMAL_ROOT`.

4. **Store multiple pronunciations as contiguous records in Section 12 (`extra_pron`):**
   - Preserve the exact 12-byte record layout `(root_id: u32, str_off: u32, str_len: u16, pad: u16)`, stably sorted by `root_id` in dictionary order, relaxing uniqueness to **monotonically non-decreasing `root_id`** (`rid < prev_rid` is rejected with `InvalidLayout`, `rid == prev_rid` is allowed).
   - Lookup uses `lower_bound` (`partition_point` for `rid < root_id`) + contiguous scan while `rid == root_id`, exposed as a zero-allocation stack iterator `PronIter<'a>` (`ExactSizeIterator + FusedIterator`). `root_pronunciation(root_id)` returns `root_pronunciations(root_id).next()` so it deterministically yields the primary reading.
   - `75` multi-pronunciation roots add `78` extra records = **`936 B` raw**.

5. **Unified `LexiconView` & `OverlayLexicon` seam + `LocaleEn` canonicalization:**
   - Both `CompiledLexicon` (`KKL2` v2) and `OverlayLexicon` expose identical `root_ext_flags(root_id) -> ExtRootFlags`, `root_pronunciations(root_id) -> PronIter<'_>`, and `is_vulgar(root_id) -> bool` methods, unified behind `LexiconView` using logical `root_id` (`0..base.root_count()` in `base`, `base.root_count()..` in `overlay`).
   - Entries carrying `A:LocaleEn` are lowercased with English casing (`I -> i`, `İ -> i`) for canonical `kok`/`ham`/`Pr:` (e.g., `OpenAI` → `kok = "openai"`, `CIA` → `kok = "cia"`, `Icardi` → `kok = "icardi"`) and emit Zemberek's Turkish-lowercased and dotless non-canonical surface stems (`openaı`, `cıa`, `ıcardi`, `ıcardı`) so Turkish-locale input lookup resolves cleanly.

## Considered Options

- **Widen `root_flags` from `[u16; R]` to `[u32; R]`:** Costs `+134,930 B` raw on full `lexicon.kkl1` and `+81,630 B` raw on `lexicon_slim.kkl1` for attributes carried by `< 0.65%` of roots, jeopardizing the `< 2.3 MB` WASM-slim budget. Sparse Section 16 costs **`3,280 B`** full / **`3,208 B`** slim (**41× smaller**).
- **Separate `extra_alt_pron` section or length-prefixed packed pronunciation strings:** Splits pronunciation lookup across two tables or requires string parsing on lookup. Allowing contiguous duplicate `root_id`s in Section 12 reuses the existing 12-byte record layout, costs only `936 B`, and yields zero-allocation `&str` slices via `lower_bound`.
- **Keep dual v1 + v2 reader code in `kokek-core`:** Adds branch complexity and binary bloat for an internal build artifact that is always compiled alongside `kokek-core` from `data/zemberek/*.dict`. Failing fast with `UnsupportedVersion` keeps the runtime decoder minimal and auditable.

## Consequences

- **Measured footprint (`data/zemberek/*.dict` @ `4ff17019`):**
  - `data/lexicon.kkl1` (full 6-dict, `67,465` roots / `40,815` verified / `69,065` stems / `410` `extra_attrs` / `2,197` `extra_pron` records covering `75` multi-pron roots): **`1,828,200 B`** raw / **`655,784 B`** `gzip -9` (`+28,440 B` raw vs v1, of which Section 16 is `3,280 B` and extra multi-pron records are `936 B`).
  - `data/lexicon_slim.kkl1` (verified 5-dict, `40,815` roots / `43,319` stems / `401` `extra_attrs` / `1,792` `extra_pron` records): **`1,209,400 B`** raw / **`440,913 B`** `gzip -9` (`+23,520 B` raw vs v1).
- `0 B` heap allocation on load, `#![forbid(unsafe_code)]`, and `0` external runtime dependencies are preserved unconditionally.
- External v1 `.kkl1` images must be recompiled with `kokek-compiler` v0.4 (`version = 2`); loading a v1 image fails cleanly with `KokekError::UnsupportedVersion { format: "KKL1", found: 1, supported: 2 }`.
- Full byte-exact layouts and validation rules are documented in [binary-formats.md](../specs/binary-formats.md) §3 and §6.
