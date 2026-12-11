# kokek

> **English:** [README.en.md](README.en.md) · **Canlı vitrin (GitHub Pages açıldığında):** [fatihaydost.github.io/kokek](https://fatihaydost.github.io/kokek/) (yerelde: `./tools/wasm.sh && python3 -m http.server -d demo 8080`)

Rust ile yazılmış, dış çalışma zamanı bağımlılığı olmayan Türkçe morfolojik çözümleyici, metin normalleştirici, deasciifier ve yazım denetimi kütüphanesi (`#![forbid(unsafe_code)]`, sıfır kopyalı `KKL2`/`KKM1`/`KKN1` ikilileri). Rust, CLI, Python, WebAssembly ve Tantivy kanallarını tek çekirdekten besler.

```text
kitaplarımızdan → kitap+lar+ımız+dan   (kök: kitap · gövde: kitap · A3pl, P1pl, Abl)
kulaklığım      → kulak+lığ+ım         (kök: kulak · gövde: kulaklık · P1sg)
Kitapları       → kitap+lar+ı          (cümlede: "Kitapları okuyamadım." → A3pl, Acc)
```

## Durum

- Sürüm `0.5.0`. Paketler henüz crates.io, PyPI veya npm üzerinde yayımlanmadı; aşağıdaki git ve kaynak kurulumları doğrudan çalışır.
- Neler var: morfolojik çözümleme (derin `root`, yapım-koruyan `stem`, `derived_pos`), çift yönlü üretim (`generate`/`attach`), heceleme, bileşik ayırma, diyakritik onarımı, 6 çıktı biçimi, kesin Viterbi belirsizlik giderme, isteğe bağlı UD lemma/UPOS (`kokek-ud-data`) ve `kokek-norm` (deasciifier, cümle normalleştirme, bağlamsal yazım denetimi).
- Neler yok: bağımlılık ayrıştırma (dependency parsing) ve varlık ismi tanıma (NER) bu sürümde yok.

## Hızlı başlangıç

### Rust (`kokek` ve `kokek-norm`)

```toml
[dependencies]
kokek = { git = "https://github.com/fatihaydost/kokek", features = ["norm"] }
# Planlanan (crates.io): kokek = { version = "0.5", features = ["norm"] }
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

Normalleştirme ve yazım denetimi API'si için [crates/kokek-norm/README.md](crates/kokek-norm/README.md), isteğe bağlı UD ağırlıkları için [crates/kokek-ud-data/README.md](crates/kokek-ud-data/README.md), Türkçe takma adlar için `kokek::tr`.

### Komut satırı (`kokek-cli`)

```bash
cargo install --git https://github.com/fatihaydost/kokek kokek-cli
# Planlanan (crates.io): cargo install kokek-cli
kokek analyze "kulaklığım"
kokek normalize -f json "tabiki evde kaldım"
```

Tüm alt komutlar ve bayraklar: [crates/kokek-cli/README.md](crates/kokek-cli/README.md).

### Python (`kokek`)

```bash
# Klonlanmış depoda etkin bir sanal ortamda (ör. python3 -m venv .venv && source .venv/bin/activate):
maturin develop --release --manifest-path python/Cargo.toml
# Planlanan (PyPI): pip install kokek
```

```python
from kokek import Analyzer, Normalizer

a = Analyzer()
assert a.stem("kulakligim", flexible=True) == "kulaklık"
assert Normalizer(analyzer=a).normalize("tabiki evde kaldım") == "tabii ki evde kaldım"
```

Toplu API, `kokek.compat` (`zeyrek`/`TurkishStemmer`), BM25 ve SQLite FTS5 örnekleri: [python/README.md](python/README.md).

### JavaScript / WebAssembly (`kokek-wasm`)

```bash
./tools/wasm.sh
# Planlanan (npm): npm install kokek-wasm
```

```js
// ESM (.mjs veya `node --input-type=module`)
import { load } from "./wasm/kokek.js";

const a = await load();
console.log(a.stem("kulakligim", { flexible: true })); // "kulaklık"
await a.loadNormalizer();
console.log(a.normalize("tabiki evde kaldım"));        // "tabii ki evde kaldım"
```

Tarayıcı kurulumu, ofset birimleri, arama entegrasyonları ve tam API: [wasm/README.md](wasm/README.md).

### Tantivy (`kokek-tantivy`)

```toml
[dependencies]
kokek-tantivy = { git = "https://github.com/fatihaydost/kokek" }
tantivy = "0.27"
# Planlanan (crates.io): kokek-tantivy = "0.5"
```

```rust
let index = tantivy::Index::create_in_ram(schema);
kokek_tantivy::register_stem(&index);
let parser = kokek_tantivy::query_parser_stem_flexible(&index, vec![body]);
```

Çalışan tam indeksleme/sorgu örneği ve kipler: [tantivy/README.md](tantivy/README.md).

## Depo haritası

| Dizin | İçerik |
|---|---|
| `src/`, `tests/`, `examples/` | Kök `kokek` cephe kasası, tümleştirme testleri ve kullanım/hız örnekleri |
| `crates/kokek-core` | Sıfır bağımlılıklı morfoloji çekirdeği ve derlenmiş `KKL2`/`KKM1` verileri |
| `crates/kokek-norm` | Sıfır bağımlılıklı deasciifier, cümle normalleştirici, yazım denetimi (`KKN1`) |
| `crates/kokek-ud-data` | İsteğe bağlı (`ud`) `CC-BY-SA-4.0` UD lemma ve UPOS ağırlıkları |
| `crates/kokek-cli` | Sıfır bağımlılıklı `kokek` komut satırı aracı |
| `crates/kokek-compiler`, `crates/kokek-train` | Çevrimdışı ikili derleyici/doğrulayıcı ve model eğitim/değerlendirme ikilileri |
| `tantivy/`, `python/`, `wasm/` | Tantivy, PyO3 (`abi3`) Python ve WebAssembly (`kokek.js`/`.d.ts`) bağlayıcıları |
| `demo/` | GitHub Pages üzerinde çalışan tarayıcı tezgâhı ve statik vitrin |
| `docs/` | Mimari, sözlükçe, ölçüm tabloları, ADR'ler, ikili belirtimler ve v0.3 tarihçesi |
| `data/`, `tools/`, `kiyas/` | Ham sözlük/eğitim ara dosyaları ([data](data/README.md)), betikler ([tools](tools/README.md)) ve rakip kıyası ([kiyas](kiyas/README.md)) |

## Doğruluk özeti

| Ölçüt | `v0.5.0` |
|---|---:|
| Zemberek `0.20.1` bölütleme uyumu (sayı dışı 5 küme) | `0` eksik |
| Bağlamsal yazım denetimi (`typos_4000`, Top-1 CI) | `%89,22` |
| Temiz metin koruma (`TrMor2018 <DOC>`) | `%99,52` |
| UD 2.18 4-küme mikro lemma (`kokek-ud-data`) | `%93,90` |
| UD 2.18 4-küme mikro UPOS (`kokek-ud-data`) | `%91,49` |
| Hafif WASM ikilisi (`kokek_wasm_slim.wasm`) | `2.293.670 B` |

Zemberek uyumu 1.348.715 sayı dışı kelimede bölütleme kümesi düzeyindedir (`302` fazla çift Zemberek'in `size() > 30` BFS sınırından gelir), `typos_4000` sentetiktir; `#Turki$hTweets` sonuçları, `sayi_kume` farkları, tüm `v0.5.0` ve tarihsel `v0.3` tabloları [docs/olcumler.md](docs/olcumler.md) belgesindedir.

## Belgeler

[Belgeler dizini](docs/README.md) · [Mimari](docs/ARCHITECTURE.md) · [Sözlükçe](docs/GLOSSARY.md) · [Ölçümler](docs/olcumler.md) · [İkili biçimler](docs/specs/binary-formats.md) · [ADR'ler](docs/adr/) · [v0.3 tarihçesi](docs/tarihce/)

## Lisans ve veri kaynakları

Kaynak kodu ve varsayılan çekirdek derlemesi (`default = []`) `MIT OR Apache-2.0` lisanslıdır ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)). Sözlük Zemberek-NLP (`4ff17019`, `Apache-2.0`), derin kök seçim modeli `TrMor2018` (`MIT`), `norm.kkn1` ağırlıkları ise `FineWeb-2` (`ODC-By 1.0` §4.3 Üretilmiş Eser) ve `TrMor2018` üzerinden üretilmiştir; isteğe bağlı `kokek-ud-data` (`--features ud`) kasası `CC-BY-SA-4.0` lisanslıdır ve `UD_Turkish-IMST` (`CC BY-NC-SA 4.0`) hiçbir eğitime girmez. Tam atıf listesi [NOTICE](NOTICE) dosyasındadır.
