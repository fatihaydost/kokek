//! Tantivy'nin hazır Türkçe Snowball kök kesicisi ile `kokek-tantivy`'nin kiplerini
//! (`seçimli`, `iki aşamalı` ve ASCII klavye hoşgörülü `esnek` sorgu) hem Türkçe hem de
//! Türkçe klavyesiz (ASCII) sorgularda duyarlılık, kesinlik ve indeksleme hızı açısından kıyaslar:
//! `cargo run --release -p kokek-tantivy --example kiyas`
//!
//! Derlem ve beklenen sonuçlar davranışı göstermek için seçilmiş bir örnektir; genel ölçüt için
//! `kume_kiyas` örneğine bakın. Snowball `bal` ile `balık` kelimelerini birbirine karıştırmaz;
//! asıl kaybı ünsüz yumuşaması, fiil çekimi, Türkçe `I`/`ı` dönüşümü ve ASCII klavye sorgularındaki
//! eksik eşleşmedir.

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
    "Parlak ışıktan gözlerimiz kamaştı.",
    "Gönlümüzden geçen dilek gerçek oldu.",
    "Yeni şirketine dün başladı.",
];

/// Standart Türkçe sorgular ve ilgili belge numaraları.
const SORGULAR: &[(&str, &[u64])] = &[
    ("kitap", &[0, 1, 11, 12]),
    ("bal", &[3, 4]),
    ("balık", &[2, 5]),
    ("Ankara", &[6, 7]),
    ("ağaç", &[8, 9]),
    ("göz", &[13, 23]),
    ("okumak", &[11, 12]),
    ("ırmak", &[14, 15]),
    ("doğa", &[16]),
    ("başkanlık", &[22]),
    ("bakanlığın", &[18]),
    ("bakan", &[18, 19]),
    ("bakmak", &[20]),
    ("1923", &[21]),
];

/// İngilizce klavyeyle (Türkçe harfsiz ASCII) yazılmış gerçek kullanıcı sorguları.
const ASCII_SORGULAR: &[(&str, &[u64])] = &[
    ("isiktan", &[23]),
    ("gonlumuzden", &[24]),
    ("ogrencilerin", &[10]),
    ("sirketine", &[25]),
    ("kitabini", &[0, 1, 11, 12]),
    ("okuyamadim", &[11, 12]),
    ("agactan", &[8, 9]),
    ("dogadan", &[16]),
    ("bakanligin", &[18]),
];

#[derive(Clone, Copy)]
enum Yontem {
    Snowball,
    Secimli,
    SecimliEsnek,
    IkiAsamali,
    IkiAsamaliEsnek,
}

impl Yontem {
    fn baslik(self) -> &'static str {
        match self {
            Yontem::Snowball => "Snowball",
            Yontem::Secimli => "kokek (seçimli)",
            Yontem::SecimliEsnek => "kokek (seçimli + esnek)",
            Yontem::IkiAsamali => "kokek (iki aşamalı)",
            Yontem::IkiAsamaliEsnek => "kokek (iki aşamalı + esnek)",
        }
    }

    fn analizor_adi(self) -> &'static str {
        match self {
            Yontem::Snowball => "snowball",
            Yontem::Secimli
            | Yontem::SecimliEsnek
            | Yontem::IkiAsamali
            | Yontem::IkiAsamaliEsnek => kokek_tantivy::AD,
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
            Yontem::Secimli | Yontem::SecimliEsnek => kokek_tantivy::kaydet(index),
            Yontem::IkiAsamali | Yontem::IkiAsamaliEsnek => {
                kokek_tantivy::kaydet_iki_asamali(index);
            }
        }
    }

    fn ayristirici(self, index: &Index, alan: Field) -> QueryParser {
        match self {
            Yontem::Snowball | Yontem::Secimli => QueryParser::for_index(index, vec![alan]),
            Yontem::SecimliEsnek | Yontem::IkiAsamaliEsnek => {
                kokek_tantivy::sorgu_ayristirici_esnek(index, vec![alan])
            }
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

struct Degerlendirme {
    toplam: Vec<(usize, usize)>,
    satirlar: Vec<Vec<String>>,
}

fn tablo_degerlendir(
    yontemler: &[Yontem],
    sorgular: &[(&str, &[u64])],
) -> tantivy::Result<Degerlendirme> {
    let mut toplam = vec![(0usize, 0usize); yontemler.len()];
    let mut satirlar = vec![vec![String::new(); yontemler.len()]; sorgular.len()];

    for (k, &yontem) in yontemler.iter().enumerate() {
        let (index, alan) = indeks_kur(yontem)?;
        let okuyucu = index.reader()?;
        let arayici = okuyucu.searcher();
        let no = index.schema().get_field("no")?;
        let ayristirici = yontem.ayristirici(&index, alan);
        for (s, (sorgu, ilgili)) in sorgular.iter().enumerate() {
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
    Ok(Degerlendirme { toplam, satirlar })
}

fn tablo_yazdir(
    baslik: &str,
    yontemler: &[Yontem],
    sorgular: &[(&str, &[u64])],
    satirlar: &[Vec<String>],
) {
    println!("=== {baslik} ===");
    let sutunlar: Vec<&str> = yontemler.iter().map(|y| y.baslik()).collect();
    println!("| Sorgu | İlgili | {} |", sutunlar.join(" | "));
    let ayrac = vec!["---"; yontemler.len() + 2].join("|");
    println!("|{ayrac}|");
    for (s, (sorgu, ilgili)) in sorgular.iter().enumerate() {
        let i: Vec<String> = ilgili.iter().map(u64::to_string).collect();
        println!(
            "| {sorgu} | {} | {} |",
            i.join(" "),
            satirlar[s].join(" | ")
        );
    }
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

    let tr_yontemler = [Yontem::Snowball, Yontem::Secimli, Yontem::IkiAsamali];
    let tr_deger = tablo_degerlendir(&tr_yontemler, SORGULAR)?;
    tablo_yazdir(
        "1. Standart Türkçe Sorgular",
        &tr_yontemler,
        SORGULAR,
        &tr_deger.satirlar,
    );

    println!();
    let tr_ilgili: usize = SORGULAR.iter().map(|(_, i)| i.len()).sum();
    let tekrar = 500;
    println!(
        "| Yöntem | Bulunan | Yanlış | Duyarlılık | Kesinlik | İndeksleme (belge/sn) | İndeksleme (kelime/sn) |"
    );
    println!("|---|---|---|---|---|---|---|");
    for (&yontem, (dogru, yanlis)) in tr_yontemler.iter().zip(tr_deger.toplam) {
        let duyarlilik = 100.0 * dogru as f64 / tr_ilgili as f64;
        let secilen = dogru + yanlis;
        let kesinlik = if secilen == 0 {
            100.0
        } else {
            100.0 * dogru as f64 / secilen as f64
        };
        let (belge_sn, kelime_sn) = hiz_olc(yontem, tekrar)?;
        println!(
            "| {} | {dogru}/{tr_ilgili} | {yanlis} | %{duyarlilik:.1} | %{kesinlik:.1} | {belge_sn:.0} | {kelime_sn:.0} |",
            yontem.baslik()
        );
    }

    println!();
    let ascii_yontemler = [
        Yontem::Snowball,
        Yontem::Secimli,
        Yontem::SecimliEsnek,
        Yontem::IkiAsamaliEsnek,
    ];
    let ascii_deger = tablo_degerlendir(&ascii_yontemler, ASCII_SORGULAR)?;
    tablo_yazdir(
        "2. Türkçe Klavyesiz (ASCII) Sorgular",
        &ascii_yontemler,
        ASCII_SORGULAR,
        &ascii_deger.satirlar,
    );

    println!();
    let ascii_ilgili: usize = ASCII_SORGULAR.iter().map(|(_, i)| i.len()).sum();
    println!("| Yöntem | Bulunan | Yanlış | Duyarlılık | Kesinlik |");
    println!("|---|---|---|---|---|");
    for (&yontem, (dogru, yanlis)) in ascii_yontemler.iter().zip(ascii_deger.toplam) {
        let duyarlilik = 100.0 * dogru as f64 / ascii_ilgili as f64;
        let secilen = dogru + yanlis;
        let kesinlik = if secilen == 0 {
            100.0
        } else {
            100.0 * dogru as f64 / secilen as f64
        };
        println!(
            "| {} | {dogru}/{ascii_ilgili} | {yanlis} | %{duyarlilik:.1} | %{kesinlik:.1} |",
            yontem.baslik()
        );
    }
    Ok(())
}
