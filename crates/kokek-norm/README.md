# kokek-norm

Zero-dependency Turkish text normalization, contextual deasciification, and LM + context-ranked spellchecking built on `kokek-core` (`#![forbid(unsafe_code)]`, pure `MIT OR Apache-2.0`).

- **Zero external runtime dependencies:** depends only on `kokek-core`.
- **Single zero-copy `KKN1` artifact (`norm.kkn1`):** `8.17 MB` raw (`6.87 MB` `gzip -9`), `0.031 ms` cold `Normalizer::new` attach, `21.16 MiB` native Peak RSS.
- **No embedded model option:** pass `default-features = false` (e.g., for `wasm32-unknown-unknown`) and load `norm.kkn1` at runtime via `NormalizationModel::from_vec` or `NormalizationModel::from_file`.

## Usage

```rust
use kokek_core::Analyzer;
use kokek_norm::{NormalizeOptions, Normalizer};

let analyzer = Analyzer::new();
let norm = Normalizer::new(&analyzer);

assert_eq!(norm.deasciify("iyi aksamlar"), "iyi akşamlar");
assert_eq!(norm.normalize("tabiki evde kaldım"), "tabii ki evde kaldım");

let detailed = norm.normalize_detailed("tabiki evde kaldım", NormalizeOptions::default());
assert_eq!(detailed.edits.len(), 1);
assert!(!norm.check_spelling("ktiap"));
assert_eq!(norm.suggest("ktiap", 3)[0].word, "kitap");
```

Turkish compatibility aliases live in `kokek_norm::tr`. For full benchmarks, methodology, and documented social-media caveats, see the [main repository README](https://github.com/fatihaydost/kokek).

## License & Data Attribution

Source code and the compiled statistical weights in `data/norm.kkn1` are dual-licensed under `MIT OR Apache-2.0`. The statistical weights in `norm.kkn1` are a Produced Work (ODC-By 1.0 §4.3) derived from Turkish web text in **FineWeb-2** (`HuggingFaceFW/fineweb-2`, `moganai/turkishfineweb2-cleaned`, Common Crawl, `ODC-By 1.0`) and `TrMor2018` (`MIT`). See [`NOTICE`](https://github.com/fatihaydost/kokek/blob/main/NOTICE).
