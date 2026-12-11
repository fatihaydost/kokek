---
status: accepted
---

# 0006: Zemberek 0.20.1 Morphotactic Parity, Asymmetric Circumflex, and `Vulgar` Filtering

Upgrade `kokek-core`'s morphotactic automaton (`130` states), `ExactPolicy` matching rules, multi-pronunciation / `LocaleEn` handling, runtime alphanumeric/domain stem support, and `ExtRootFlags::VULGAR` suppression policy from Zemberek `0.17.1` ([ADR-0003](0003-bidirectional-automaton-and-strict-parity.md)) to **Zemberek `0.20.1`** (dictionary pinned at `master` commit `4ff1701951f6c145813da2f24da1a758c1028874`, [ADR-0005](0005-kkl2-sparse-attrs-and-multipron.md)), preserving `0` external runtime dependencies, `#![forbid(unsafe_code)]`, and `0` production `.unwrap()`/`.expect()` calls.

## Context

Between Zemberek `0.17.1` (2020) and `0.20.1` (2026-11-26), Zemberek updated both its lexicon (`KKL2` v2 in ADR-0005) and its morphotactics/analyzer behavior:

1. **Post-`0.17.1` morphotactic changes:** `deyip`/`yiyip` (`diyip` rejected), copula person guards for `FeelLike`/`Inf2`/`Inf3`/`FutPart`/`PastPart` allowing `Abl`/`Loc`/`Ins` (`yapmadadır`, `bakıştadır`, `erişteydiniz`, `kaplamalardaydın`, while rejecting bare `FeelLike` + copula person), `nCopBeforeA3pl` person guards (`radyolojilerdedirler` rejected), `nA3pl_ST` after `nPresent_S` taking `Past`/`Narr`/`Cond`/`While` (`naralarmış`), negative `AorPart` + `Abl` (`gelmezden`), question pronoun `P2pl` (`kiminiz`), `Abbreviation` allowing `P3sg`/`P3pl`/`Ness`/`With`/`Without` (`ABD'li`, `ABD'siz`, `ABD'lik`) without voiced stems (`Ank` ≠ `angın`), `FamilyMember` / `ImplicitP1sg` / `ImplicitP2sg` / `ImplicitDative` (`annemler`, `annemleri`, `annemlerim` rejected, `anneannenlerceğizlikdeki`), post-derivation `CompoundP3sg` enforcement on `ProperNoun`, `OPT_LAST_VOWEL_DROP` non-dropped stem constraints (`atıfı`/`atfı`, `avucu`/`avcu`, `mühürü`/`mührü`, `omuzu`/`omzu`, `zehiri`/`zehri`, `fuhuşu`/`fuhşu`), and foreign final-consonant harmony (`x -> s`, `q -> k`, `w -> v`).
2. **Asymmetric circumflex matching:** Zemberek `0.20.1`'s `RuleBasedAnalyzer.matchesCircumflex` enforces that circumflexes explicitly typed in input (`â`/`î`/`û`) must match the dictionary headword's circumflexes at the same character index (`hâlâ` → ONLY `hâlâ:Adv`; `kâr` → ONLY `kâr:Noun`), while plain input continues to match circumflexed headwords (`hala` → `hâlâ:Adv` + `hal+a` + `hala:Noun`; `kağıt` → `kâğıt`).
3. **Multi-pronunciation, `LocaleEn`, `NoQuote`, multi-apostrophe, and runtime proper stems:** Modern dictionary entries carry comma-separated `Pr:` readings (`OpenAI`, `Binance`, `CIA`, `Zelenskiy`), `LocaleEn` casing (`OpenAI`, `Icardi`, `LinkedIn`), `NoQuote` (`Arap`, `Atatürkçü`), internal apostrophes (`Kur'an'da`), and productive alphanumeric/domain stems (`3G'ye`, `4.5G'ye`, `F-16'lar`, `COVID-19'a`, `meb.gov.tr'den`, `google.com'da`, `t.co'dan`).
4. **Profanity hygiene (`ExtRootFlags::VULGAR`):** `Strict` analysis must never drop exact dictionary inputs (`orospu`, `sik`, `puşt`, `göt`), whereas spelling suggestions (`suggest()`) and diacritic restoration (`Flexible` / `restore_diacritics()`) must never synthesize profanity from typos or ASCII homographs when clean twins exist (`sik` → `sık`/`şık`, `sokuk` → `sökük`, `pust` ↛ `puşt`, `orosp` ↛ `orospu`).

## Decision

1. **Port all Zemberek `0.20.1` morphotactic rules directly into the static CSR automaton (`automaton/{state,guards,table}.rs`):**
   - Expand `STATE_COUNT` from `129` to `130` by adding `Durum::NA3plPres` (for `nPresent_S`/`pvPresent_S -> nA3pl_ST`/`pvA3pl_ST -> dI/mIş/sA/ken/dIr`) and add `I_FEELLIKE = 1 << 20` + `META_AORPART_NEG` inside `History` while keeping `size_of::<History>() == 16`, `size_of::<Edge>() == 8`, and `size_of::<StateMeta>() == 4`.
   - Enforce `FamilyMember`, `ImplicitP1sg`, `ImplicitP2sg`, `ImplicitDative`, `Abbreviation` (`P3sg`/`P3pl`/`Ness`/`With`/`Without`), `deyip`/`yiyip`, `gelmezden`, `kiminiz`, `NKopA3pl`, and post-derivation `CompoundP3sg` directly via compile-time `GuardId` predicates.

2. **Asymmetric circumflex matching in `ExactPolicy` (`analyze/{policy,search}.rs`):**
   - `ExactPolicy::STRICT_CIRCUMFLEX = true`: when input contains `â`/`î`/`û` (`son_sapka.is_some()`, ~0.2% of words), require `ham.chars().nth(i) == Some(c)` for every circumflex character `(i, c)` in the lowercased input. Zero overhead on plain inputs.
   - `AsciiPolicy::STRICT_CIRCUMFLEX = false`: `Flexible` mode keeps symmetric circumflex folding.
   - Gate the `21` hyphen-only dictionary lemmas (`e-posta`, `stand-by`, `bağ-fiil`, etc.) under `ExactPolicy` so unhyphenated `eposta` is rejected while hyphenated `e-postalarımızdan` continues to resolve via `harf_arasi_tiresiz`.

3. **Multi-pronunciation branching, `LocaleEn`, `NoQuote`, multi-apostrophe, and runtime `Pos::ProperNoun` stems:**
   - Branch over `lex.root_pronunciations(rid)` (`PronIter<'_>`, `0` heap) in both `analyze/search.rs` and `generate/inflect.rs`, deduplicating identical `(root, pos, dictionary_form, morphemes)` outputs and skipping alternative pronunciations on bare unsuffixed forms (matching Zemberek `CannotTerminate`).
   - Support `LocaleEn` ASCII-`I` resolution in `generate/{inflect,attach}.rs` while preserving ALL-CAPS Turkish acronym behavior (`API'ya` vs `APİ'ye`). Honor `ExtRootFlags::NO_QUOTE` in `attach(..., ApostrophePolicy::Auto)` (`Arapa`, `Atatürkçüde`).
   - Split apostrophes at the last apostrophe (`rfind`, `Kur'an'da` → `kuran+da`).
   - Analyze runtime alphanumeric (`3G'ye`, `4.5G'ye`, `F-16'lar`, `COVID-19'a`) and domain (`meb.gov.tr'den`, `google.com'da`, `t.co'dan`) stems into existing `Pos::ProperNoun` (keeping `Pos` 14 variants / `pos=1..19` and `tokenize` `SpanKind::Address` unchanged, and rejecting URLs containing `:`/`/`/`@`/`?`/`#`).

4. **`ExtRootFlags::VULGAR` suppression policy (`analyze/{mod,flexible}.rs`, `normalize/suggest.rs`):**
   - `Strict` `analyze()` is untouched: exact vulgar inputs (`orospu`, `sik`, `puşt`, `göt`) return their full dictionary analyses.
   - `Flexible` / `restore_diacritics()` suppresses non-identity rewrites to `VULGAR` roots (`pust` ↛ `puşt`, `got` ↛ `göt`, `surtuk` ↛ `sürtük`), prefers clean Tier-2 ASCII twins when all strict parses are `VULGAR` (`sik` → `sık`/`şık`), and preserves exact vulgar inputs with no clean twin (`orospu` → `orospu`).
   - `suggest()` filters `ExtRootFlags::VULGAR` stems/analyses across all layers (`best_analysis_meta`, `probe_ascii_variant`, `expand_stems`, Tier-1 fallback) and defers vulgar-only ASCII homographs with clean twins (`sik` → `sık`/`şık`) to Layer A while keeping exact identity for twinless vulgar words (`orospu` → `orospu`).

5. **Explicit 8-entry `#428/#430` dictionary allowlist in `olc_kume.rs`:**
   - Because `data/zemberek/*.dict` is pinned at Zemberek `master` `4ff17019` (post-`0.20.1` PRs `#428` and `#430`), `crates/kokek-train/src/bin/olc_kume.rs` maintains an explicit, auditable 8-entry allowlist and reports hit counts on every run:
     - Added in `4ff17019` (allowed FP vs `0.20.1` JAR): `+Ali [Noun,Prop]`, `+Fethi [Noun,Prop]`
     - Removed in `4ff17019` (allowed FN vs `0.20.1` JAR): `-şimdikiler`, `-Hasiktir`, `-Hassiktir`, `-Siker`, `-Sikik`, `-Ssik`

6. **Documented non-emulation of Zemberek `0.20.1`'s BFS frontier-size artifact (`currentPaths.size() > 30`):**
   - In Zemberek `0.17.1` / `0.18.0`, `RuleBasedAnalyzer.search` accidentally called `if (currentPaths.size() > 30) pruneCyclicPaths(...)` *before* its `while` loop (a dead no-op). Zemberek `0.20.1` moved `if (currentPaths.size() > 30) pruneCyclicPathsInPlace(currentPaths)` (`hasExcessiveCycle`: `> 3` visits to any `MorphemeState.id`) *inside* the `while` loop.
   - Because this cutoff depends on the live Java BFS queue crossing `30` paths rather than Turkish grammar, Zemberek `0.20.1` still accepts **`64,914`** words with `> 3` visits to `noun_S`/`verbRoot_S` (e.g., `bireyciliklerindekileri` → `16` parses, `kötülükçülüklerindekilerden` → `4` parses, `acıktırtaduruyor` → `1` parse), yet returns **`0` parses** for `107` equally valid Turkish words whose unrelated prefix homographs or case-branching briefly pushed the BFS frontier over `30` (e.g., `bireyciliklerindekilerin`, `kültürcülüklerindekilerin`, `pastahaneciliklerindekilerin`, `arındırtabilmiş`, `alacala+n+abil+edur+uyor`).
   - Disabling `pruneCyclicPathsInPlace` on those `107` words in `zemberek-morphology-0.20.1.jar` confirms **`299/299` unique `(word, seg)` pairs are valid `0.20.1` cyclic morphotactic parses (`notInUnpruned = 0`, `inUnprunedButNotCycle = 0`)**.
   - `kokek-core` deliberately preserves all `107` valid Turkish words rather than breaking valid morphology to imitate a Java BFS queue-size heuristic, and does **not** hide them inside `olc_kume`'s 8-entry allowlist.

7. **Documented numeral/alphanumeric edge delta on `sayi_kume.tsv` (`34 FP / 41 FN` on `23,488` words):**
   - Alongside the `0`-FN non-numeral suites, `sayi_kume.tsv` exhibits `34` FP and `41` FN (`23,414/23,488 = 99.7%` exact words; `v0.3`: `5 FP / 16 FN`).
   - The `34` FP break down as `22` curly-apostrophe tokens (`16’da`, `1990’da`, where Zemberek's `analyze(String)` does not split `’`), `6` runtime alphanumeric `Pos::ProperNoun` tokens (`A46'dan`, `H7'ye`), `5` `hh:mm` time tokens (`9:30`), and `1` `1.Ligi'ne`. The `41` FN break down as `25` `hh.00'` time forms (`01.00'de`) and `16` `1-2` range forms (`1-2de`). Both FP and FN counts remain outside the `olc_kume` allowlist and are reported openly.

## Consequences

- **Measured Zemberek `0.20.1` golden suite parity (`olc_kume`, `0` `#428/#430` allowlist hits on these suites):**

| Suite | Words | Exact Words | Correct | FP (Fazla) | FN (Eksik) | Notes |
|---|---:|---:|---:|---:|---:|---|
| `fiil_kume.tsv` | `717,396` | `717,396` (`100.0%`) | `1,000,667` | **`0`** | **`0`** | `100.00%` exact |
| `isim_tur_kume.tsv` | `212,183` | `212,183` (`100.0%`) | `237,330` | **`0`** | **`0`** | `100.00%` exact |
| `kapali_kume.tsv` | `88,520` | `88,520` (`100.0%`) | `11,296` | **`0`** | **`0`** | `100.00%` exact |
| `kume.tsv` | `163,112` | `163,017` (`99.9%`) | `267,267` | `279`* | **`0`** | *100% (`94` words) proven Zemberek `size>30` BFS artifact |
| `fiil_tur_kume.tsv` | `167,504` | `167,491` (`100.0%`) | `258,328` | `23`* | **`0`** | *100% (`13` words) proven Zemberek `size>30` BFS artifact |
| `sayi_kume.tsv` | `23,488` | `23,414` (`99.7%`) | `5,829` | `34` | `41` | `34` FP (`22` curly `’`, `6` alnum, `5` `hh:mm`, `1` `1.Ligi'ne`) + `41` FN (`25` `hh.00'`, `16` `1-2`) |

- Across all **`1,348,715`** non-numeral golden words (`kume` + `fiil_kume` + `isim_tur_kume` + `fiil_tur_kume` + `kapali_kume`), `kokek-core` achieves **`100.00%` segmentation-level recall (`0` FN)** and **`100.00%` non-artifact segmentation-level precision** (full analysis metadata such as POS, morpheme tags, zero-surface suffixes, and secondary POS is not measured by `olc_kume`).
- `Strict` speed on the 99.8% non-circumflex, single-pronunciation hot path remains zero-heap and unchanged; `0` external dependencies, `#![forbid(unsafe_code)]`, and `0` production `.unwrap()`/`.expect()` invariants hold unconditionally.
