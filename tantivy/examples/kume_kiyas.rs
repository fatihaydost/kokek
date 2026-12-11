//! Snowball kök kesicisi ile `kokek-tantivy`'nin iki kipini (`seçimli` ve `iki aşamalı`)
//! TrMorphTester altın kümesi (`veri/altin-0.20.1/kume.tsv`) üzerinde kümeleme duyarlılığı, kesinliği ve
//! Tantivy indeksleme hızı açısından karşılaştırır:
//! `cargo run --release -p kokek-tantivy --example kume_kiyas -- veri/altin-0.20.1/kume.tsv`
//!
//! 1. **Tek köklü kelimeler:** Altındaki bütün Zemberek bölütlemeleri aynı köke inen kelimelerde
//!    aynı kökten gelen kelime çiftleri aynı terimde buluşmalı (duyarlılık), farklı kökten gelenler
//!    buluşmamalıdır (kesinlik). Snowball'ın Türkçe sorunu yanlış birleştirme değil (~%0,7), çekim
//!    ve yumuşamaları kaçırmasıdır (`bal` ile `balık`'ı karıştırmaz; aynı kökteki çiftlerin ~%97'sini
//!    ayrı terimlerde bırakır).
//! 2. **Tüm küme (çok köklü kelimeler dahil) ve Tantivy indeksleme hızı:** Seçimli kip kelime başına
//!    tek kök seçerek dizini dar ve kesin tutar; iki aşamalı kip bütün aday kökleri indeksleyerek
//!    çok anlamlı/sözlükleşmiş kelimelerde bütün altın kök okumalarını kapsar.

use std::collections::HashMap;
use std::time::Instant;

use kokek_tantivy::KokekTokenizer;
use tantivy::schema::{IndexRecordOption, Schema, TextFieldIndexing, TextOptions};
use tantivy::tokenizer::{
    Language, LowerCaser, SimpleTokenizer, Stemmer, TextAnalyzer, TokenStream,
};
use tantivy::{Index, doc};

fn ciftler(n: usize) -> u64 {
    (n as u64) * (n as u64).saturating_sub(1) / 2
}

fn ilk_terim(analizor: &mut TextAnalyzer, kelime: &str) -> String {
    let mut akis = analizor.token_stream(kelime);
    let mut terim = String::new();
    while akis.advance() {
        if !terim.is_empty() {
            terim.push(' ');
        }
        terim.push_str(&akis.token().text);
    }
    terim
}

fn tum_terimler(analizor: &mut TextAnalyzer, kelime: &str) -> Vec<String> {
    let mut akis = analizor.token_stream(kelime);
    let mut v = Vec::new();
    while akis.advance() {
        v.push(akis.token().text.clone());
    }
    v
}

struct TekKokSonuc {
    tam_kok: usize,
    duyarlilik: f64,
    eksik: f64,
    kesinlik: f64,
    farkli_kok: f64,
}

fn tek_kok_hesapla(kok_terim: &HashMap<(String, String), usize>) -> TekKokSonuc {
    let mut kok_say: HashMap<&str, usize> = HashMap::new();
    let mut terim_say: HashMap<&str, usize> = HashMap::new();
    for ((k, t), n) in kok_terim {
        *kok_say.entry(k).or_default() += n;
        *terim_say.entry(t).or_default() += n;
    }
    let ayni_ikisi: u64 = kok_terim.values().map(|&n| ciftler(n)).sum();
    let ayni_kok: u64 = kok_say.values().map(|&n| ciftler(n)).sum();
    let ayni_terim: u64 = terim_say.values().map(|&n| ciftler(n)).sum();
    let tam_kok: usize = kok_terim
        .iter()
        .filter(|((k, t), _)| k == t)
        .map(|(_, n)| n)
        .sum();
    let duyarlilik = 100.0 * ayni_ikisi as f64 / ayni_kok as f64;
    let farkli_kok = if ayni_terim == 0 {
        0.0
    } else {
        100.0 * (ayni_terim - ayni_ikisi) as f64 / ayni_terim as f64
    };
    TekKokSonuc {
        tam_kok,
        duyarlilik,
        eksik: 100.0 - duyarlilik,
        kesinlik: 100.0 - farkli_kok,
        farkli_kok,
    }
}

fn indeksleme_hizi_olc(
    belgeler: &[String],
    toplam_kelime: usize,
    kaydet_fn: impl FnOnce(&Index) -> &'static str,
) -> (f64, f64) {
    let mut sb = Schema::builder();
    let gecici = Index::create_in_ram(Schema::builder().build());
    let ad = kaydet_fn(&gecici);
    let secenek = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(ad)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let metin_alani = sb.add_text_field("metin", secenek);
    let index = Index::create_in_ram(sb.build());
    if let Some(t) = gecici.tokenizers().get(ad) {
        index.tokenizers().register(ad, t);
    }

    let baslangic = Instant::now();
    let mut yazar = index
        .writer_with_num_threads(1, 50_000_000)
        .expect("indeks yazıcısı");
    for b in belgeler {
        yazar
            .add_document(doc!(metin_alani => b.as_str()))
            .expect("belge ekleme");
    }
    yazar.commit().expect("indeks kaydı");
    let saniye = baslangic.elapsed().as_secs_f64();
    (toplam_kelime as f64 / saniye, saniye * 1000.0)
}

fn main() {
    let yol = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "veri/altin-0.20.1/kume.tsv".to_string());
    let metin = std::fs::read_to_string(&yol)
        .unwrap_or_else(|e| panic!("{yol} okunamadı: {e} (kullanım: kume_kiyas [kume.tsv])"));

    // Sözlüğü hız ölçümünden önce ısıt.
    let _ = KokekTokenizer::default();

    let mut snowball = TextAnalyzer::builder(SimpleTokenizer::default())
        .filter(LowerCaser)
        .filter(Stemmer::new(Language::Turkish))
        .build();
    let mut kokek_secimli = TextAnalyzer::from(KokekTokenizer::disambiguated());
    let mut kokek_tum = TextAnalyzer::from(KokekTokenizer::all_roots());

    let mut sb_kok_terim: HashMap<(String, String), usize> = HashMap::new();
    let mut sec_kok_terim: HashMap<(String, String), usize> = HashMap::new();
    let mut tum_kok_terim: HashMap<(String, String), usize> = HashMap::new();
    let mut sb_ornek: HashMap<String, Vec<(String, String)>> = HashMap::new();

    let mut tek_koklu_kelime = 0usize;
    let mut tekil_kokler: HashMap<String, usize> = HashMap::new();

    let mut tum_kelime_sayisi = 0usize;
    let mut cok_koklu_kelime = 0usize;
    let mut toplam_altin_kok = 0usize;
    let mut kapsanan_altin = [0usize; 3];
    let mut uretilen_terim = [0usize; 3];
    let mut tum_kelimeler: Vec<&str> = Vec::new();

    for satir in metin.lines() {
        let Some((kelime, alt)) = satir.split_once('\t') else {
            continue;
        };
        let mut altin_kokler: Vec<&str> = alt
            .split(" ;; ")
            .filter(|s| !s.is_empty())
            .map(|b| b.split('+').next().unwrap_or(b))
            .collect();
        if altin_kokler.is_empty() {
            continue;
        }
        altin_kokler.sort_unstable();
        altin_kokler.dedup();

        tum_kelime_sayisi += 1;
        tum_kelimeler.push(kelime);
        toplam_altin_kok += altin_kokler.len();
        if altin_kokler.len() > 1 {
            cok_koklu_kelime += 1;
        }

        let sb_t = ilk_terim(&mut snowball, kelime);
        let sec_t = ilk_terim(&mut kokek_secimli, kelime);
        let tum_t = tum_terimler(&mut kokek_tum, kelime);

        uretilen_terim[0] += 1;
        uretilen_terim[1] += 1;
        uretilen_terim[2] += tum_t.len();

        for &ak in &altin_kokler {
            if sb_t == ak {
                kapsanan_altin[0] += 1;
            }
            if sec_t == ak {
                kapsanan_altin[1] += 1;
            }
            if tum_t.iter().any(|x| x == ak) {
                kapsanan_altin[2] += 1;
            }
        }

        if altin_kokler.len() == 1 {
            let kok = altin_kokler[0];
            tek_koklu_kelime += 1;
            *tekil_kokler.entry(kok.to_string()).or_default() += 1;

            let o = sb_ornek.entry(sb_t.clone()).or_default();
            if o.len() < 50 {
                o.push((kelime.to_string(), kok.to_string()));
            }
            *sb_kok_terim.entry((kok.to_string(), sb_t)).or_default() += 1;
            *sec_kok_terim.entry((kok.to_string(), sec_t)).or_default() += 1;
            let tum_birlestirilmis = tum_t.join(" ");
            *tum_kok_terim
                .entry((kok.to_string(), tum_birlestirilmis))
                .or_default() += 1;
        }
    }

    let sb_sonuc = tek_kok_hesapla(&sb_kok_terim);
    let sec_sonuc = tek_kok_hesapla(&sec_kok_terim);
    let tum_sonuc = tek_kok_hesapla(&tum_kok_terim);

    println!(
        "=== 1. Tek Köklü Kelimelerde Çift Eşleşmesi ({tek_koklu_kelime} kelime, {} kök) ===",
        tekil_kokler.len()
    );
    println!(
        "| Yöntem | Terim = Kök | Çift Duyarlılığı | Eksik Eşleşme | Çift Kesinliği | Farklı Kök |"
    );
    println!("|---|---|---|---|---|---|");
    for (ad, s) in [
        ("Snowball", &sb_sonuc),
        ("kokek (seçimli)", &sec_sonuc),
        ("kokek (iki aşamalı)", &tum_sonuc),
    ] {
        println!(
            "| {ad} | {} (%{:.1}) | %{:.1} | %{:.1} | %{:.1} | %{:.1} |",
            s.tam_kok,
            100.0 * s.tam_kok as f64 / tek_koklu_kelime as f64,
            s.duyarlilik,
            s.eksik,
            s.kesinlik,
            s.farkli_kok,
        );
    }

    println!("\nSnowball'da en kalabalık karışık terim örnekleri:");
    let mut sb_terim_say: HashMap<&str, usize> = HashMap::new();
    for ((_, t), n) in &sb_kok_terim {
        *sb_terim_say.entry(t).or_default() += n;
    }
    let mut karisik: Vec<(&str, usize)> = sb_terim_say
        .into_iter()
        .filter(|(t, _)| sb_ornek[*t].iter().any(|(_, k)| *k != sb_ornek[*t][0].1))
        .collect();
    karisik.sort_by_key(|a| std::cmp::Reverse(a.1));
    for (t, n) in karisik.iter().take(6) {
        let mut kokler: Vec<&str> = sb_ornek[*t].iter().map(|(_, k)| k.as_str()).collect();
        kokler.sort_unstable();
        kokler.dedup();
        println!(
            "  {t:>10} ← {n} kelime, kökler: {}",
            kokler
                .iter()
                .take(6)
                .copied()
                .collect::<Vec<_>>()
                .join(", ")
        );
    }

    // Tantivy indeksleme hızı için kelimeleri 16'şar kelimelik cümle/belge dilimlerine böl.
    let belgeler: Vec<String> = tum_kelimeler
        .chunks(16)
        .map(|kume| {
            let mut s = kume.join(" ");
            s.push('.');
            s
        })
        .collect();

    let (sb_hiz, sb_ms) = indeksleme_hizi_olc(&belgeler, tum_kelime_sayisi, |index| {
        index.tokenizers().register(
            "snowball",
            TextAnalyzer::builder(SimpleTokenizer::default())
                .filter(LowerCaser)
                .filter(Stemmer::new(Language::Turkish))
                .build(),
        );
        "snowball"
    });
    let (sec_hiz, sec_ms) = indeksleme_hizi_olc(&belgeler, tum_kelime_sayisi, |index| {
        kokek_tantivy::register(index);
        kokek_tantivy::TOKENIZER_NAME
    });
    let (iki_hiz, iki_ms) = indeksleme_hizi_olc(&belgeler, tum_kelime_sayisi, |index| {
        kokek_tantivy::register_two_stage(index);
        kokek_tantivy::TOKENIZER_NAME
    });

    println!(
        "\n=== 2. Tüm Küme ({tum_kelime_sayisi} kelime, {cok_koklu_kelime} çok köklü) ve Tantivy İndeksleme Hızı ==="
    );
    println!(
        "| Yöntem | Altın Kök Kapsama | Ortalama Terim/Kelime | Tantivy İndeksleme (kelime/sn) | Süre (ms) |"
    );
    println!("|---|---|---|---|---|");
    for (i, (ad, hiz, ms)) in [
        ("Snowball", sb_hiz, sb_ms),
        ("kokek (seçimli)", sec_hiz, sec_ms),
        ("kokek (iki aşamalı)", iki_hiz, iki_ms),
    ]
    .into_iter()
    .enumerate()
    {
        println!(
            "| {ad} | {}/{toplam_altin_kok} (%{:.1}) | {:.2} | {hiz:.0} | {ms:.0} |",
            kapsanan_altin[i],
            100.0 * kapsanan_altin[i] as f64 / toplam_altin_kok as f64,
            uretilen_terim[i] as f64 / tum_kelime_sayisi as f64,
        );
    }
}
