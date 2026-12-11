# Belgeler (`docs/`)

`kokek` mimari, terim, ölçüm, ikili biçim ve tasarım kararı belgeleri dizini.

## Güncel belgeler (`v0.5.0`)

| Belge | İçerik |
|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | Çalışma alanı topolojisi, çekirdek modül sınırları, eşzamanlılık ve lisans ayrımı |
| [GLOSSARY.md](GLOSSARY.md) | Kanonik alan terimleri (`Root`, `Stem`, `Lemma`, `SpanOp` vb.) ve kullanılmayacak eşanlamlılar |
| [olcumler.md](olcumler.md) | `v0.5.0` doğrulama tabloları (Zemberek `0.20.1`, `kokek-norm`, UD 2.18, Tantivy, ikili boyutlar) ve tarihsel `v0.3` ölçümleri (Türkçe) |
| [benchmarks.md](benchmarks.md) | `olcumler.md` belgesinin İngilizce sürümü |
| [specs/binary-formats.md](specs/binary-formats.md) | `KKL2`, `KKM1` ve `KKN1` sıfır kopyalı ikili biçimlerinin bayt düzeyinde belirtimi |
| [specs/core-engine.md](specs/core-engine.md) | Çekirdek motor tasarım belirtimi (`v0.3` tabanlı; `v0.4`/`v0.5` güncellemeleri ADR-0005–0007'de) |

## Mimari karar kayıtları (`adr/`)

| ADR | Konu |
|---|---|
| [0001-workspace-and-zero-dep-core.md](adr/0001-workspace-and-zero-dep-core.md) | Çok kasalı çalışma alanı ve sıfır dış bağımlılıklı çekirdek |
| [0002-versioned-zero-copy-binary-formats.md](adr/0002-versioned-zero-copy-binary-formats.md) | Sürümlü, CRC-32 korumalı sıfır kopyalı `KKL1`/`KKM1` biçimleri |
| [0003-bidirectional-automaton-and-strict-parity.md](adr/0003-bidirectional-automaton-and-strict-parity.md) | Çift yönlü CSR otomatı ve `AnalysisMode` ayrımı (eşlik hedefi ADR-0006 ile güncellendi) |
| [0004-english-primary-api-and-compat.md](adr/0004-english-primary-api-and-compat.md) | İngilizce birincil API, Türkçe takma adlar ve geçiş katmanları |
| [0005-kkl2-sparse-attrs-and-multipron.md](adr/0005-kkl2-sparse-attrs-and-multipron.md) | `KKL2` seyrek öznitelikler ve çoklu okunuş desteği |
| [0006-zemberek-0201-parity.md](adr/0006-zemberek-0201-parity.md) | Zemberek `0.20.1` bölütleme uyumu, asimetrik şapka ve `Vulgar` süzgeci |
| [0007-kkn1-shared-norm-format-and-dual-decoders.md](adr/0007-kkn1-shared-norm-format-and-dual-decoders.md) | `KKN1` ortak normalleştirme biçimi ve çift çözücü mimarisi |

## Tarihçe (`tarihce/`)

Eski sürümlere ait ölçümlerdir; güncel `v0.5.0` değerleri için [olcumler.md](olcumler.md) / [benchmarks.md](benchmarks.md) dosyalarına bakın.

| Belge | İçerik |
|---|---|
| [tarihce/BASELINE.md](tarihce/BASELINE.md) | `v0.1` yeniden yapılandırma öncesi ölçüm tabanı (tarihsel) |
| [tarihce/V03_BENCHMARKS.md](tarihce/V03_BENCHMARKS.md) | `v0.1 → v0.3` öncesi/sonrası mühendislik ölçümleri (tarihsel) |
