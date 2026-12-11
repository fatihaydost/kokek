# kokek-cli

Zero-dependency command-line interface (`kokek`) for Turkish morphological analysis, generation, suffix attachment, sentence/token segmentation, contextual deasciification, text normalization, spellchecking, and binary artifact inspection (`KKL1`/`KKL2`/`KKM1`/`KKN1`).

`#![forbid(unsafe_code)]`, pure `MIT OR Apache-2.0` (`default = ["norm"]`; optional `--features ud` for `CC-BY-SA-4.0` UD lemma/UPOS output; `--no-default-features` for morphology-only builds without `kokek-norm`).

## Install

`kokek-cli` is not yet published on crates.io (`cargo install kokek-cli` is planned). Install from git or run inside the repository:

```bash
cargo install --git https://github.com/fatihaydost/kokek kokek-cli
# Morphology only (without `kokek-norm`):
# cargo install --git https://github.com/fatihaydost/kokek kokek-cli --no-default-features
# Or inside a local checkout:
# cargo run --release -p kokek-cli -- analyze "kulaklığım"
```

## Quick Commands

```bash
kokek analyze "kulaklığım"
kokek deasciify "iyi aksamlar"
kokek deasciify --circumflex restore "hikaye ruzgar"
kokek normalize -f json "tabiki evde kaldım"
kokek spell --context "yeni bir ktiap okudum"
kokek inspect crates/kokek-norm/data/norm.kkn1
```

See `kokek --help`, the [main repository README](https://github.com/fatihaydost/kokek), and [benchmarks](https://github.com/fatihaydost/kokek/blob/main/docs/benchmarks.md).
