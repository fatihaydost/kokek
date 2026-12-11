# kokek-ud-data

Precompiled, 8-byte aligned Universal Dependencies Turkish `KKM1` model weights (`lemma.kkm1` and `upos.kkm1`) for [`kokek`](https://github.com/fatihaydost/kokek) (`#![forbid(unsafe_code)]`, zero runtime dependencies).

This crate isolates the `CC-BY-SA-4.0` UD weights from `kokek-core`'s pure `MIT OR Apache-2.0` default package. Enable it through the opt-in `ud` Cargo feature on `kokek` or `kokek-core`:

```toml
# From git (crates.io release planned):
[dependencies]
kokek = { git = "https://github.com/fatihaydost/kokek", features = ["ud"] }
```

## License & Attribution (`CC-BY-SA-4.0`)

`lemma.kkm1` and `upos.kkm1` were trained exclusively on the train and dev splits of:

- [UD_Turkish-BOUN](https://github.com/UniversalDependencies/UD_Turkish-BOUN) (`CC-BY-SA-4.0`)
- [UD_Turkish-Kenet](https://github.com/UniversalDependencies/UD_Turkish-Kenet) (`CC-BY-SA-4.0`)
- [UD_Turkish-Penn](https://github.com/UniversalDependencies/UD_Turkish-Penn) (`CC-BY-SA-4.0`)

`UD_Turkish-IMST` (`CC-BY-NC-SA-4.0`) is strictly excluded from training and distribution. This crate is licensed under **`CC-BY-SA-4.0`**. See the repository [`NOTICE`](https://github.com/fatihaydost/kokek/blob/main/NOTICE) for full attribution details.
