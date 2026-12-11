# kokek

> **Türkçe:** [README.md](README.md) · **Live showcase (when GitHub Pages is enabled):** [fatihaydost.github.io/kokek](https://fatihaydost.github.io/kokek/) (locally: `./tools/wasm.sh && python3 -m http.server -d demo 8080`)

A zero-dependency Turkish morphological analyzer, text normalizer, deasciifier, and spellchecker in Rust (`#![forbid(unsafe_code)]`, zero-copy `KKL2`/`KKM1`/`KKN1` binaries). One core engine backs Rust, CLI, Python, WebAssembly, and Tantivy.

```text
kitaplarımızdan → kitap+lar+ımız+dan   (root: kitap · stem: kitap · A3pl, P1pl, Abl)
kulaklığım      → kulak+lığ+ım         (root: kulak · stem: kulaklık · P1sg)
Kitapları       → kitap+lar+ı          (in sentence: "Kitapları okuyamadım." → A3pl, Acc)
```

## Status

- Version `0.5.0`. Packages are not yet published on crates.io, PyPI, or npm; install from git or source below.
- What exists: morphological analysis (deep `root`, derivation-preserving `stem`, `derived_pos`), bidirectional `generate`/`attach`, syllabification, compound splitting, diacritic restoration, 6 output formats, exact-Viterbi disambiguation, opt-in UD lemma/UPOS (`kokek-ud-data`), and `kokek-norm` (deasciifier, sentence normalizer, contextual spellchecker).
- What is not there: no dependency parser and no named entity recognition (NER).

## Quick start

### Rust (`kokek` and `kokek-norm`)

```toml
[dependencies]
kokek = { git = "https://github.com/fatihaydost/kokek", features = ["norm"] }
# Planned (crates.io): kokek = { version = "0.5", features = ["norm"] }
```

```rust
use kokek::{AnalysisMode, Analyzer, MorphemeId::*, Pos};
use kokek::norm::Normalizer;

fn main() -> kokek::Result<()> {
    let analyzer = Analyzer::new();
    assert_eq!(analyzer.root("kulaklığım"), "kulak");
    assert_eq!(analyzer.stem("kulaklığım"), "kulaklık");
    assert_eq!(analyzer.generate("kitap", Pos::Noun, &[A3pl, P1pl, Abl])?, ["kitaplarımızdan"]);
    assert_eq!(analyzer.with_mode(AnalysisMode::Flexible).root("kitabini"), "kitap");

    let norm = Normalizer::new(&analyzer);
    assert_eq!(norm.deasciify("iyi aksamlar"), "iyi akşamlar");
    assert_eq!(norm.normalize("tabiki evde kaldım"), "tabii ki evde kaldım");
    Ok(())
}
```

See [crates/kokek-norm/README.md](crates/kokek-norm/README.md) for normalization and spelling options, [crates/kokek-ud-data/README.md](crates/kokek-ud-data/README.md) for opt-in UD weights, and `kokek::tr` for Turkish aliases.

### Command line (`kokek-cli`)

```bash
cargo install --git https://github.com/fatihaydost/kokek kokek-cli
# Planned (crates.io): cargo install kokek-cli
kokek analyze "kulaklığım"
kokek normalize -f json "tabiki evde kaldım"
```

All subcommands and flags: [crates/kokek-cli/README.md](crates/kokek-cli/README.md).

### Python (`kokek`)

```bash
# Inside a cloned repo with an active virtualenv (e.g. python3 -m venv .venv && source .venv/bin/activate):
maturin develop --release --manifest-path python/Cargo.toml
# Planned (PyPI): pip install kokek
```

```python
from kokek import Analyzer, Normalizer

a = Analyzer()
assert a.stem("kulakligim", flexible=True) == "kulaklık"
assert Normalizer(analyzer=a).normalize("tabiki evde kaldım") == "tabii ki evde kaldım"
```

Batch API, `kokek.compat` (`zeyrek`/`TurkishStemmer`), BM25, and SQLite FTS5 examples: [python/README.md](python/README.md).

### JavaScript / WebAssembly (`kokek-wasm`)

```bash
./tools/wasm.sh
# Planned (npm): npm install kokek-wasm
```

```js
// ESM (.mjs or `node --input-type=module`)
import { load } from "./wasm/kokek.js";

const a = await load();
console.log(a.stem("kulakligim", { flexible: true })); // "kulaklık"
await a.loadNormalizer();
console.log(a.normalize("tabiki evde kaldım"));        // "tabii ki evde kaldım"
```

Browser setup, offset units, search integrations, and full API: [wasm/README.md](wasm/README.md).

### Tantivy (`kokek-tantivy`)

```toml
[dependencies]
kokek-tantivy = { git = "https://github.com/fatihaydost/kokek" }
tantivy = "0.27"
# Planned (crates.io): kokek-tantivy = "0.5"
```

```rust
let index = tantivy::Index::create_in_ram(schema);
kokek_tantivy::register_stem(&index);
let parser = kokek_tantivy::query_parser_stem_flexible(&index, vec![body]);
```

Full runnable indexing/query example and modes: [tantivy/README.md](tantivy/README.md).

## Repository map

| Directory | Purpose |
|---|---|
| `src/`, `tests/`, `examples/` | Root `kokek` facade crate, integration tests, and runnable/speed examples |
| `crates/kokek-core` | Zero-dependency morphology engine and compiled `KKL2`/`KKM1` binaries |
| `crates/kokek-norm` | Zero-dependency deasciifier, sentence normalizer, and spellchecker (`KKN1`) |
| `crates/kokek-ud-data` | Opt-in (`ud`) `CC-BY-SA-4.0` UD lemma and UPOS model weights |
| `crates/kokek-cli` | Zero-dependency `kokek` command-line binary |
| `crates/kokek-compiler`, `crates/kokek-train` | Offline binary compiler/verifier and model training/evaluation binaries |
| `tantivy/`, `python/`, `wasm/` | Tantivy, PyO3 (`abi3`) Python, and WebAssembly (`kokek.js`/`.d.ts`) bindings |
| `demo/` | Static browser workbench and showcase site for GitHub Pages |
| `docs/` | Architecture, glossary, benchmarks, ADRs, binary specs, and v0.3 history |
| `data/`, `tools/`, `kiyas/` | Raw lexicon/training intermediates ([data](data/README.md)), scripts ([tools](tools/README.md)), and competitor harness ([kiyas](kiyas/README.md)) |

## Accuracy at a glance

| Metric | `v0.5.0` |
|---|---:|
| Zemberek `0.20.1` segmentation parity (5 non-numeric suites) | `0` missing |
| Contextual spellchecking (`typos_4000`, Top-1 CI) | `89.22%` |
| Clean text preservation (`TrMor2018 <DOC>`) | `99.52%` |
| UD 2.18 4-treebank micro lemma (`kokek-ud-data`) | `93.90%` |
| UD 2.18 4-treebank micro UPOS (`kokek-ud-data`) | `91.49%` |
| Slim WASM binary (`kokek_wasm_slim.wasm`) | `2,293,670 B` |

Zemberek parity is segmentation-level across 1,348,715 non-numeric words (`302` extra pairs come from Zemberek's `size() > 30` BFS cap), `typos_4000` is synthetic, and `#Turki$hTweets` results, numeric-suite (`sayi_kume`) diffs, plus all `v0.5.0` and historical `v0.3` tables are in [docs/benchmarks.md](docs/benchmarks.md).

## Documentation

[Documentation index](docs/README.md) · [Architecture](docs/ARCHITECTURE.md) · [Glossary](docs/GLOSSARY.md) · [Benchmarks](docs/benchmarks.md) · [Binary formats](docs/specs/binary-formats.md) · [ADRs](docs/adr/) · [v0.3 history](docs/tarihce/)

## License and data sources

Source code and the default build (`default = []`) are dual-licensed under `MIT OR Apache-2.0` ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)). The lexicon comes from Zemberek-NLP (`4ff17019`, `Apache-2.0`), the disambiguation model from `TrMor2018` (`MIT`), and `norm.kkn1` from `FineWeb-2` (`ODC-By 1.0` §4.3 Produced Work) and `TrMor2018`; the opt-in `kokek-ud-data` (`--features ud`) crate is `CC-BY-SA-4.0`, and `UD_Turkish-IMST` (`CC BY-NC-SA 4.0`) is excluded from all training. Full attribution is in [NOTICE](NOTICE).
