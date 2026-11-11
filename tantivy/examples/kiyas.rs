//! Tantivy'nin hazır Türkçe Snowball kök kesicisi ile `kokek-tantivy`'nin iki kipini
//! (`seçimli` ve `iki aşamalı`) aynı küçük derlemde duyarlılık, kesinlik ve indeksleme hızı
//! açısından karşılaştırır:
//! `cargo run --release -p kokek-tantivy --example kiyas`
//!
//! Derlem ve beklenen sonuçlar davranışı göstermek için seçilmiş bir örnektir; genel ölçüt için
//! `kume_kiyas` örneğine bakın. Snowball `bal` ile `balık` kelimelerini birbirine karıştırmaz;
//! asıl kaybı ünsüz yumuşaması, fiil çekimi ve Türkçe `I`/`ı` dönüşümündeki eksik eşleşmedir.

use std::time::Instant;

use kokek_tantivy::KokekTokenizer;
use tantivy::collector::DocSetCollector;
use tantivy::query::QueryParser;
use tantivy::schema::{
    Field, IndexRecordOption, STORED, Schema, TextFieldIndexing, TextOptions, Value,
};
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
    "Doğadan ilham aldı.",
    "Sabah güneş erkenden doğdu.",
    "Bakanlık dün yeni açıklama yaptı.",
    "Bakan kürsüde konuştu.",
    "Çocuk camdan dışarı baktı.",
    "Cumhuriyet 1923'te kuruldu.",
    "Başkan kürsüden indi.",
];

/// Sorgu ve ilgili belge numaraları.
const SORGULAR: &[(&str, &[u64])] = &[
    ("kitap", &[0, 1, 11, 12]),
    ("bal", &[3, 4]),
    ("balık", &[2, 5]),
    ("Ankara", &[6, 7]),
    ("ağaç", &[8, 9]),
    ("göz", &[13]),
    ("okumak", &[11, 12]),
    ("ırmak", &[14, 15]),
    ("doğa", &[16]),
    ("başkanlık", &[22]),
    ("bakanlığın", &[18]),
    ("bakan", &[18, 19]),
    ("bakmak", &[20]),
    ("1923", &[21]),
];

#[derive(Clone, Copy)]
enum Yontem {
    Snowball,
    Secimli,
    IkiAsamali,
}

impl Yontem {
    fn baslik(self) -> &'static str {
        match self {
            Yontem::Snowball => "Snowball",
            Yontem::Secimli => "kokek (seçimli)",
            Yontem::IkiAsamali => "kokek (iki aşamalı)",
        }
    }

    fn analizor_adi(self) -> &'static str {
        match self {
            Yontem::Snowball => "snowball",
            Yontem::Secimli | Yontem::IkiAsamali => kokek_tantivy::AD,
        }
    }

    fn kaydet(self, index: &Index) {
        match self {
            Yontem::Snowball => {
                index.tokenizers().register(
                    "snowball",
                    TextAnalyzer::builder(SimpleTokenizer::default())
                        .filter(LowerCaser)
                        .filter(Stemmer::new(Language::Turkish))
                        .build(),
                );
            }
            Yontem::Secimli => kokek_tantivy::kaydet(index),
            Yontem::IkiAsamali => kokek_tantivy::kaydet_iki_asamali(index),
        }
    }

    fn ayristirici(self, index: &Index, alan: Field) -> QueryParser {
        match self {
            Yontem::Snowball | Yontem::Secimli => QueryParser::for_index(index, vec![alan]),
            Yontem::IkiAsamali => kokek_tantivy::sorgu_ayristirici(index, vec![alan]),
        }
    }
}

fn indeks_kur(yontem: Yontem) -> tantivy::Result<(Index, Field)> {
    let mut sb = Schema::builder();
    let secenek = TextOptions::default().set_stored().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(yontem.analizor_adi())
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let metin = sb.add_text_field("metin", secenek);
    let no = sb.add_u64_field("no", STORED);
    let index = Index::create_in_ram(sb.build());
    yontem.kaydet(&index);
    let mut yazar = index.writer_with_num_threads(1, 15_000_000)?;
    for (i, b) in BELGELER.iter().enumerate() {
        yazar.add_document(doc!(metin => *b, no => i as u64))?;
    }
    yazar.commit()?;
    Ok((index, metin))
}

fn hiz_olc(yontem: Yontem, tekrar: usize) -> tantivy::Result<(f64, f64)> {
    let mut sb = Schema::builder();
    let secenek = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(yontem.analizor_adi())
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let metin = sb.add_text_field("metin", secenek);
    let index = Index::create_in_ram(sb.build());
    yontem.kaydet(&index);

    let belge_kelime: usize = BELGELER
        .iter()
        .map(|b| {
            kokek::bolutleme::parcalar(b)
                .iter()
                .filter(|p| {
                    matches!(
                        p.tur,
                        kokek::bolutleme::ParcaTuru::Kelime | kokek::bolutleme::ParcaTuru::Sayi
                    )
                })
                .count()
        })
        .sum();

    let baslangic = Instant::now();
    let mut yazar = index.writer_with_num_threads(1, 15_000_000)?;
    for _ in 0..tekrar {
        for b in BELGELER {
            yazar.add_document(doc!(metin => *b))?;
        }
    }
    yazar.commit()?;
    let saniye = baslangic.elapsed().as_secs_f64();
    let toplam_belge = (BELGELER.len() * tekrar) as f64;
    let toplam_kelime = (belge_kelime * tekrar) as f64;
    Ok((toplam_belge / saniye, toplam_kelime / saniye))
}

fn main() -> tantivy::Result<()> {
    // Sözlüğü hız ölçümünden önce tek sefer yükle.
    let _ = KokekTokenizer::default();

    let yontemler = [Yontem::Snowball, Yontem::Secimli, Yontem::IkiAsamali];
    let mut toplam = [(0usize, 0usize, 0usize); 3];
    let mut satirlar: Vec<[String; 3]> = vec![Default::default(); SORGULAR.len()];

    for (k, &yontem) in yontemler.iter().enumerate() {
        let (index, alan) = indeks_kur(yontem)?;
        let okuyucu = index.reader()?;
        let arayici = okuyucu.searcher();
        let no = index.schema().get_field("no")?;
        let ayristirici = yontem.ayristirici(&index, alan);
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
            bulunan.sort_unstable();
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

    println!(
        "| Sorgu | İlgili | {} | {} | {} |",
        yontemler[0].baslik(),
        yontemler[1].baslik(),
        yontemler[2].baslik()
    );
    println!("|---|---|---|---|---|");
    for (s, (sorgu, ilgili)) in SORGULAR.iter().enumerate() {
        let i: Vec<String> = ilgili.iter().map(u64::to_string).collect();
        println!(
            "| {sorgu} | {} | {} | {} | {} |",
            i.join(" "),
            satirlar[s][0],
            satirlar[s][1],
            satirlar[s][2],
        );
    }

    println!();
    let toplam_ilgili: usize = SORGULAR.iter().map(|(_, i)| i.len()).sum();
    let tekrar = 500;
    println!("| Yöntem | Bulunan | Yanlış | Duyarlılık | Kesinlik | İndeksleme (belge/sn) | İndeksleme (kelime/sn) |");
    println!("|---|---|---|---|---|---|---|");
    for (&yontem, (dogru, yanlis, _)) in yontemler.iter().zip(toplam) {
        let duyarlilik = 100.0 * dogru as f64 / toplam_ilgili as f64;
        let secilen = dogru + yanlis;
        let kesinlik = if secilen == 0 {
            100.0
        } else {
            100.0 * dogru as f64 / secilen as f64
        };
        let (belge_sn, kelime_sn) = hiz_olc(yontem, tekrar)?;
        println!(
            "| {} | {dogru}/{toplam_ilgili} | {yanlis} | %{duyarlilik:.1} | %{kesinlik:.1} | {belge_sn:.0} | {kelime_sn:.0} |",
            yontem.baslik()
        );
    }
    Ok(())
}
