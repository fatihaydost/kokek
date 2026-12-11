# kokek-tantivy

Tantivy 0.27 için Türkçe morfolojik tokenizer ve sorgu ayrıştırıcısı (`#![forbid(unsafe_code)]`, `MIT OR Apache-2.0`). `kokek` çekirdeğini `default-features = false` ile kullanır; ünsüz yumuşaması (`kitabı` → `kitap`), ünlü düşmesi (`gönlümüzden` → `gönül`), fiil çekimi (`okuyamadı` → `oku`), kesme işareti (`1923'te` → `1923`, `Ankara'ya` → `ankara`) ve klavye/ASCII yazım farklarını tek geçişte çözer.

## Kurulum

`kokek-tantivy` henüz crates.io'da yayımlanmadı (`kokek-tantivy = "0.5"` yayım sonrası için planlanmaktadır). Şimdilik git bağımlılığıyla eklenebilir:

```toml
[dependencies]
kokek-tantivy = { git = "https://github.com/fatihaydost/kokek" }
tantivy = "0.27"
# Planlanan (crates.io yayımı sonrası): kokek-tantivy = "0.5"
```

## Arama kipleri

Birincil API İngilizcedir; Türkçe takma adlar (`kokek_tantivy::tr` ve `kaydet`, `kaydet_iki_asamali`, `sorgu_ayristirici_esnek`, `AD`) geriye dönük uyumluluk için korunur.

1. **Seçimli tek gövde / tek kök (`register_stem` / `register`):** Metni tek geçişte böler ve bağlama göre belirsizliği giderilmiş tek yapım-koruyan gövde (`kulaklığım → kulaklık`) veya en derin sözlük kökü (`kulaklığım → kulak`) üretir. Sözlük dışı çekimli kelimelerde (`Dockerdan → docker`) yalın teknik terimleri (`claude`, `vscode`, `sqlite`) bozmadan `fallback_root` kullanır.
2. **İki aşamalı tüm adaylar (`register_two_stage` / `register_stem_two_stage` + `query_parser`):** İndekslemede olası tüm kök/gövde adaylarını aynı konuma yazar, sorguda tek aday üretir; çok anlamlı kelimelerde en yüksek duyarlılığı verir.
3. **ASCII / İngilizce klavye hoşgörüsü (`query_parser_stem_flexible` / `query_parser_flexible`):** Türkçe harfsiz sorguları (`isiktan kulakligim`) ses uyumu doğrulamasıyla Türkçe kök/gövdelerle eşleştirir.

## Kullanım

```rust
use tantivy::collector::TopDocs;
use tantivy::schema::{IndexRecordOption, Schema, STORED, TextFieldIndexing, TextOptions};
use tantivy::{Index, doc};

fn main() -> tantivy::Result<()> {
    let mut sb = Schema::builder();
    let opts = TextOptions::default().set_stored().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(kokek_tantivy::TOKENIZER_NAME)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let body = sb.add_text_field("body", opts);
    let title = sb.add_text_field("title", STORED);
    let index = Index::create_in_ram(sb.build());

    kokek_tantivy::register_stem(&index); // Derin kök için: register(&index)

    let mut writer = index.writer(50_000_000)?;
    writer.add_document(doc!(
        title => "Not",
        body => "Parlak ışıktan sonra gözlükçüler kablosuz kulaklığımı onardı."
    ))?;
    writer.commit()?;

    let parser = kokek_tantivy::query_parser_stem_flexible(&index, vec![body]);
    let searcher = index.reader()?.searcher();
    let query = parser.parse_query("isiktan kulakligim")?;
    let hits = searcher.search(&query, &TopDocs::with_limit(5).order_by_score())?;
    assert_eq!(hits.len(), 1);
    Ok(())
}
```

Özel sözlük (`Togg`, `fintek` vb.) eklemek için `kokek = { git = "https://github.com/fatihaydost/kokek", default-features = false }` bağımlılığıyla `register_with` / `register_stem_with` kullanılabilir:

```rust
use kokek::Analyzer;

let mut analyzer = Analyzer::new();
analyzer.add_dictionary("Togg [P:Prop]\nfintek\n")?;
kokek_tantivy::register_stem_with(&index, analyzer);
```

## Kıyas örnekleri

- `cargo run --release -p kokek-tantivy --example kiyas` (`v0.5.0` üzerinde doğrulandı):
  - Standart Türkçe (`25` sorgu): Snowball `17/25` (`%68,0` duyarlılık, `%94,4` kesinlik), `kokek` seçimli `24/25` (`%96,0` / `%100,0`), `kokek` iki aşamalı `25/25` (`%100,0` / `%92,6`).
  - ASCII sorgular (`14` sorgu): Snowball `5/14` (`%35,7`), `kokek` esnek `14/14` (`%100,0` / `%100,0`).
- `cargo run --release -p kokek-tantivy --example kume_kiyas -- veri/altin-0.20.1/kume.tsv`: TrMorphTester kümesinde tek köklü kelime çiftleri ve indeksleme hızı ölçümü (önce `./tools/altin-veri.sh` ile `veri/altin-0.20.1/kume.tsv` üretilmelidir).

Ayrıntılı ölçümler için [docs/olcumler.md](https://github.com/fatihaydost/kokek/blob/main/docs/olcumler.md) belgesine bakın.

## Lisans

`MIT OR Apache-2.0`. `kokek-tantivy`, `kokek` bağımlılığını `default-features = false` ile derlediği için `CC-BY-SA-4.0` lisanslı UD ağırlıklarını (`lemma.kkm1`, `upos.kkm1`) içermez; yalnızca Zemberek sözlüğü (`lexicon.kkl1`, `Apache-2.0`) ve derin kök seçim modeli (`secim.kkm1`, `MIT`) ile dağıtılır. Bkz. `NOTICE`.
