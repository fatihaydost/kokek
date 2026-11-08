//! Snowball (Tantivy'nin hazır Türkçe kök kesicisi) ile kokek'i aynı küçük derlemde kıyaslar:
//! `cargo run --release -p kokek-tantivy --example kiyas`.
//! Derlem ve beklenen sonuçlar elle yazılmış bir örnektir; ölçüt değildir.

use tantivy::collector::DocSetCollector;
use tantivy::query::QueryParser;
use tantivy::schema::{IndexRecordOption, STORED, Schema, TextFieldIndexing, TextOptions, Value};
use tantivy::tokenizer::{Language, LowerCaser, SimpleTokenizer, Stemmer, TextAnalyzer};
use tantivy::{Index, TantivyDocument, doc};

const BELGELER: &[&str] = &[
    "Kitaplarımızdan birini kütüphaneye bıraktık.",
    "Yeni kitabı dün aldım.",
    "Balıklar ağa takıldı.",
    "Kahvaltıda bal ve tereyağı vardı.",
    "Balları kavanozlara doldurduk.",
    "Taze balıkları pazardan aldık.",
    "Ankara'ya trenle gittik.",
    "Ankara'dan dönerken yağmur yağdı.",
    "Ağacın yaprakları sarardı.",
    "Ağaçlar budandı.",
    "Okuldaki öğrenciler sınava girdi.",
    "Kitap okumayı sever.",
    "Çocuk kitabını okuyamadı.",
    "Gözlerimiz yoruldu.",
    "Irmak taştı, köprüyü su bastı.",
    "Irmağın kenarında oturduk.",
];

/// Sorgu ve elle işaretlenmiş ilgili belgeler.
const SORGULAR: &[(&str, &[u64])] = &[
    ("kitap", &[0, 1, 11, 12]),
    ("bal", &[3, 4]),
    ("balık", &[2, 5]),
    ("Ankara", &[6, 7]),
    ("ağaç", &[8, 9]),
    ("göz", &[13]),
    ("okumak", &[11, 12]),
    ("ırmak", &[14, 15]),
];

fn indeks(analizor: &str) -> tantivy::Result<(Index, tantivy::schema::Field)> {
    let mut sb = Schema::builder();
    let secenek = TextOptions::default().set_stored().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(analizor)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let metin = sb.add_text_field("metin", secenek);
    let no = sb.add_u64_field("no", STORED);
    let index = Index::create_in_ram(sb.build());
    index.tokenizers().register(
        "snowball",
        TextAnalyzer::builder(SimpleTokenizer::default())
            .filter(LowerCaser)
            .filter(Stemmer::new(Language::Turkish))
            .build(),
    );
    kokek_tantivy::kaydet(&index);
    let mut yazar = index.writer(15_000_000)?;
    for (i, b) in BELGELER.iter().enumerate() {
        yazar.add_document(doc!(metin => *b, no => i as u64))?;
    }
    yazar.commit()?;
    let _ = no;
    Ok((index, metin))
}

fn main() -> tantivy::Result<()> {
    let mut toplam = [(0, 0, 0); 2];
    println!("| Sorgu | İlgili | Snowball bulunan | kokek bulunan |");
    println!("|---|---|---|---|");
    let indeksler = [indeks("snowball")?, indeks(kokek_tantivy::AD)?];
    let mut satirlar: Vec<[String; 2]> = vec![Default::default(); SORGULAR.len()];
    for (k, (index, alan)) in indeksler.iter().enumerate() {
        let okuyucu = index.reader()?;
        let arayici = okuyucu.searcher();
        let no = index.schema().get_field("no")?;
        let ayristirici = QueryParser::for_index(index, vec![*alan]);
        for (s, (sorgu, ilgili)) in SORGULAR.iter().enumerate() {
            let q = ayristirici.parse_query(sorgu).expect("sorgu");
            let mut bulunan: Vec<u64> = arayici
                .search(&q, &DocSetCollector)?
                .into_iter()
                .map(|a| {
                    let d: TantivyDocument = arayici.doc(a).expect("belge");
                    d.get_first(no).and_then(|v| v.as_u64()).expect("no")
                })
                .collect();
            bulunan.sort();
            let dogru = bulunan.iter().filter(|b| ilgili.contains(b)).count();
            toplam[k].0 += dogru;
            toplam[k].1 += bulunan.len() - dogru;
            toplam[k].2 += ilgili.len() - dogru;
            satirlar[s][k] = bulunan
                .iter()
                .map(|b| {
                    if ilgili.contains(b) {
                        b.to_string()
                    } else {
                        format!("~~{b}~~")
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
        }
    }
    for (s, (sorgu, ilgili)) in SORGULAR.iter().enumerate() {
        let i: Vec<String> = ilgili.iter().map(u64::to_string).collect();
        println!(
            "| {sorgu} | {} | {} | {} |",
            i.join(" "),
            satirlar[s][0],
            satirlar[s][1]
        );
    }
    let ilgili: usize = SORGULAR.iter().map(|(_, i)| i.len()).sum();
    for (ad, (d, f, _)) in ["Snowball", "kokek"].iter().zip(toplam) {
        println!("{ad}: {d}/{ilgili} ilgili bulundu, {f} yanlış eşleşme");
    }
    Ok(())
}
