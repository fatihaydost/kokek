# Ham sözlük ve eğitim ara dosyaları (`data/`)

Çalışma zamanı kasaları (`kokek-core`, `kokek-ud-data`, `kokek-norm`) bu dizini doğrudan gömmez; kendi `crates/*/data/` dizinlerindeki derlenmiş sıfır kopyalı ikilileri (`.kkl1`, `.kkm1`, `.kkn1`) kullanır. Bu dizin o ikililerin kaynaklarını ve doğrulama referanslarını tutar.

| Yol | Rol | Neden depoda? |
|---|---|---|
| `zemberek/*.dict`, `zemberek/noktali-kisaltmalar.txt`, `zemberek/LICENSE` | Zemberek-NLP (`4ff17019`, `Apache-2.0`) kaynak sözlük dosyaları (`67.511` kayıt; `locations-tr.dict` hariç) | `kokek-compiler` bunlardan `lexicon.kkl1` / `lexicon_slim.kkl1` (`KKL2`) üretir; `tools/kapali_aday.py` de buradan okur |
| `secim.bin` (`1,99 MB`) | `TrMor2018` (`MIT`) ile eğitilmiş nicemlenmemiş (`f32`) derin kök seçim modeli | `./tools/modelleri-egit.sh --verify-only` (CI) ve `--compile-only` nicemleme doğruluğunu (`--verify-accuracy`) bununla sınar |
| `lemma.bin` (`0,73 MB`) | UD (`BOUN`, `Kenet`, `Penn`; `CC-BY-SA-4.0`) nicemlenmemiş (`f32`) lemma modeli | `--verify-only` (CI) ve `--compile-only` için referans; tam lisans: [LICENSE-CC-BY-SA-4.0](../crates/kokek-ud-data/LICENSE-CC-BY-SA-4.0) |
| `upos.bin` (`3,72 MB`) | UD (`BOUN`, `Kenet`, `Penn`; `CC-BY-SA-4.0`) nicemlenmemiş (`f32`) UPOS modeli | `--verify-only` (CI) ve `--compile-only` için referans; tam lisans: [LICENSE-CC-BY-SA-4.0](../crates/kokek-ud-data/LICENSE-CC-BY-SA-4.0) |
| `MODELLER.sha256` | `secim.bin`, `lemma.bin` ve `upos.bin` SHA-256 özetleri | `./tools/modelleri-egit.sh --verify-only` tarafından doğrulanır |

> **Lisans notu:** Kök `data/lemma.bin` ve `data/upos.bin` eğitim ara dosyaları UD ağaç bankalarından türetildiği için **CC BY-SA 4.0** kapsamındadır ([crates/kokek-ud-data/LICENSE-CC-BY-SA-4.0](../crates/kokek-ud-data/LICENSE-CC-BY-SA-4.0), [NOTICE](../NOTICE)); çalışma zamanı kasalarının varsayılan `MIT OR Apache-2.0` paketlerine dâhil edilmezler.

İkilileri değiştirmeden bütünlük doğrulaması için:

```bash
./tools/modelleri-egit.sh --verify-only
```
