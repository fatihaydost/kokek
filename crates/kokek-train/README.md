# Çevrimdışı eğitim ve değerlendirme araçları (`crates/kokek-train`)

Yayımlanmayan (`publish = false`) çevrimdışı eğitim, altın küme doğrulama ve deney ikilileri.

## Yeniden üretilebilir model hattı ve temel doğrulama

| İkili | Özellikler | Amaç |
|---|---|---|
| `egit` | `--features train` | `data/secim.bin` (`TrMor2018`) ve `data/lemma.bin` (`UD`) eğitimi (`tools/modelleri-egit.sh` çağırır) |
| `egit_upos` | `--features train` | `data/upos.bin` (`UD`) eğitimi (`tools/modelleri-egit.sh` çağırır) |
| `egit_norm` | `--features train-offline` | `crates/kokek-norm/data/norm.kkn1` eğitimi ve derlemesi (`tools/norm-egit.sh` çağırır) |
| `olc_kume` | varsayılan | Zemberek `0.20.1` altın kümelerinde (`veri/altin-0.20.1/*.tsv`) bölütleme düzeyi eşlik doğrulaması |
| `olc` | `--features ud` | Üç sütunlu TSV, `TrMor2018` veya UD CoNLL-U tek dosya doğruluk ölçümü |
| `norm_olc` | `--features train` | `kokek-norm` kilitli değerlendirme ve `typos_4000` üreticisi (`tools/zemberek-norm-olcum.sh` çağırır) |
| `prob` | varsayılan | Komut satırından verilen kelimelerin bütün çözümlemelerini yazdıran hızlı inceleme aracı |

## Tek-atış değerlendirme

- `tek_atis_olc` (`--features ud`): `TrMor2018` ve `UD 2.18` tek-atış değerlendirmesi (`v0.5.0` UD 2.18 tablosunu üretir).

Makale deneyleri için yazılmış tek seferlik ikililer (özellik ablasyonu, eşik taraması, tohum kararlılığı) bu depoda değildir; makale deney deposunda tutulur.
