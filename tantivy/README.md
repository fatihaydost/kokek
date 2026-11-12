# kokek-tantivy

Tantivy 0.27 için Türkçe morfolojik tokenizer ve sorgu ayrıştırıcısı. `kokek` çekirdeğini `default-features = false` ile kullanarak kelimeyi cümle bağlamına göre sözlük köküne indirger; ünsüz yumuşaması (`kitabı` → `kitap`), ünlü düşmesi (`gönlümüzden` → `gönül`), fiil çekimi (`okuyamadı` → `oku`), kesme işareti (`1923'te` → `1923`, `Ankara'ya` → `ankara`) ve klavye/ASCII yazım farklarını tek geçişte çözer.

## Kurulum

```toml
[dependencies]
kokek-tantivy = "0.1.0"
tantivy = "0.27.0"
```

## Arama Kipleri

1. **Seçimli tek kök (`kaydet`, `KokekTokenizer::secimli` — varsayılan):** Metni tek geçişli `kokek::bolutleme::cumle_parcalari` ile böler ve `Cozumleyici::cumle` ile bağlama göre belirsizliği giderilmiş **tek** sözlük kökü üretir (`"Doğadan ilham aldı."` → `doğa`, `"Sabah güneş doğdu."` → `doğ`). Sözlük dışı kesmesiz çekimli kelimelerde (`"Dockerdan"` → `docker`, `"podcastleri"` → `podcast`) yalın teknik terimleri (`"claude"`, `"vscode"`, `"sqlite"`) bozmadan `kokek::yedek_arama_koku` ile yüksek kesinlikli yedek kök üretir. `QueryParser::for_index`, öbek sorguları (`"devlet bakanlığı"`) ve pozisyonsuz (`IndexRecordOption::Basic`) şemalarla doğrudan çalışır.
2. **İki aşamalı tüm kökler (`kaydet_iki_asamali` + `sorgu_ayristirici`, `KokekTokenizer::tum_kokler`):** İndekslemede kelimenin olası bütün sözlük köklerini (sözlük dışı kelimelerde `kokek::yedek_arama_kokleri` adaylarını, ör. `"Toggun"` → `toggun`, `togg`) aynı pozisyonda yazar, sorguda ise tek kök üreten `kokek_sorgu` analizörünü kullanır; çok anlamlı ve sözlükleşmiş türevlerde maksimum duyarlılık sağlar.
3. **Klavye / ASCII `esnek` sorgu (`sorgu_ayristirici_esnek`, `KokekTokenizer::esnek`):** Türkçe harfler olmadan İngilizce klavyeyle yazılmış tek ve çok kelimeli sorguları (`"isiktan"`, `"gonlumuzden"`, `"yeni gozluk"`, `"kitabini"`, `"bakanligin"`) ses uyumu doğrulaması ve Türkçe yüzey bağlam onarımıyla gerçek Türkçe köklerine indirger. Hem seçimli hem iki aşamalı indekslerle birlikte çalışır.

## Kullanım

```rust
use tantivy::collector::TopDocs;
use tantivy::schema::{IndexRecordOption, Schema, STORED, TextFieldIndexing, TextOptions};
use tantivy::{doc, Index};

fn main() -> tantivy::Result<()> {
    let mut sb = Schema::builder();
    let secenek = TextOptions::default().set_stored().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(kokek_tantivy::AD)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let metin = sb.add_text_field("metin", secenek);
    let baslik = sb.add_text_field("baslik", STORED);
    let index = Index::create_in_ram(sb.build());

    // Seçimli tek kök (varsayılan):
    kokek_tantivy::kaydet(&index);
    // İki aşamalı tüm kökler için: `kokek_tantivy::kaydet_iki_asamali(&index);`

    let mut yazar = index.writer(50_000_000)?;
    yazar.add_document(doc!(
        baslik => "Genelge",
        metin => "Parlak ışıktan sonra devlet bakanlığı yeni açıklama yaptı."
    ))?;
    yazar.commit()?;

    // Hem Türkçe hem İngilizce klavyeli (ASCII) sorguları eşleştirir:
    let ayristirici = kokek_tantivy::sorgu_ayristirici_esnek(&index, vec![metin]);
    let okuyucu = index.reader()?;
    let arayici = okuyucu.searcher();

    let sorgu = ayristirici.parse_query("isiktan bakanligin")?;
    let sonuclar = arayici.search(&sorgu, &TopDocs::with_limit(5).order_by_score())?;
    assert_eq!(sonuclar.len(), 1);
    Ok(())
}
```

Özel sözlük (`Togg`, `fintek` vb.) eklemek için `kokek = { version = "0.1.0", default-features = false }` bağımlılığıyla `kaydet_ile` / `kaydet_iki_asamali_ile` kullanılır:

```rust
use std::sync::Arc;
use kokek::Cozumleyici;

let mut cozumleyici = Cozumleyici::new();
cozumleyici.sozluk_ekle("Togg [P:Prop]\nfintek\n");
kokek_tantivy::kaydet_ile(&index, Arc::new(cozumleyici));
```

## Kıyas Örnekleri

- `cargo run --release -p kokek-tantivy --example kiyas`: Tantivy'nin hazır Türkçe Snowball kök kesicisi ile seçimli, iki aşamalı ve ASCII `esnek` kiplerin duyarlılık/kesinlik karşılaştırması.
- `cargo run --release -p kokek-tantivy --example kume_kiyas -- veri/kume.tsv`: TrMorphTester kümesinde tek köklü kelime çiftleri ve indeksleme hızı ölçümü.

## Lisans

`MIT` veya `Apache-2.0` çift lisanslıdır. `kokek-tantivy`, `kokek` bağımlılığını `default-features = false` ile derlediği için CC BY-SA 4.0 lisanslı UD ağırlıklarını (`lemma.bin`, `upos.bin`) içermez; gömülü Zemberek sözlüğü (`Apache-2.0`) ve derin kök seçim modeli (`secim.bin`, `MIT`) ile bütünüyle `MIT OR Apache-2.0` koşullarıyla dağıtılabilir.
