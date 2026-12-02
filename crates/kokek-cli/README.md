# kokek-cli

Zero-dependency command-line interface (`kokek`) for Turkish morphological analysis, generation, suffix attachment, sentence/token segmentation, contextual deasciification, text normalization, spellchecking, and binary artifact inspection (`KKL1`/`KKL2`/`KKM1`/`KKN1`).

`#![forbid(unsafe_code)]`, pure `MIT OR Apache-2.0` (`default = ["norm"]`; optional `--features ud` for `CC-BY-SA-4.0` UD lemma/UPOS output; `--no-default-features` for morphology-only builds without `kokek-norm`).

## Install

```bash
cargo install kokek-cli
```

## Quick Commands

```bash
kokek analyze "kulaklığım"
kokek deasciify "iyi aksamlar, gozlukculer kulakligimi onardi"
kokek normalize -f json "tabiki bugun umraniyede kahve ictim"
kokek spell --context "iyi aksamlar"
kokek inspect crates/kokek-norm/data/norm.kkn1
```

See `kokek --help` and the [main repository README](https://github.com/fatihaydost/kokek) for all subcommands, options, and benchmarks.
