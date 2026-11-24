//! Tekrarlanabilir v0.3 benchmark aracı (0 dış bağımlılık).
//!
//! Kullanım:
//! - `cargo run --release --example bench_v03` (varsayılan `default = []`)
//! - `cargo run --release --features ud --example bench_v03` (`ud` özellikli)
//! - `bench_v03 --only disambig [dosya]` (yalnız `disambiguate` akışı, `perf stat` için)
//! - `bench_v03 --only analyze_text [dosya]` (yalnız `analyze_text` akışı, `perf stat` için)
//! - `bench_v03 --dump-disambig <dosya>` (`disambiguate` çıktılarını stdout'a döker)

use std::io::Write;
use std::time::{Duration, Instant};

use kokek::{Analyzer, MorphemeId, Pos, sentences, tokenize};

const VARSAYILAN_CUMLELER: &str = "\
Türkiye'nin dört bir yanından gelen öğrencilerimiz yeni projelerini sundu.
Kitaplarımızdan seçtiğimiz örnekleri büyük bir dikkatle inceledik.
Gözlüklerimi masanın üzerinde unutmuşum, hemen geri dönmem gerekiyor.
TBMM'ye sunulan yasa tasarısı komisyonda uzun süre tartışıldı.
1923'te kurulan Cumhuriyet, çağdaş eğitim kurumlarını hızla yaygınlaştırdı.
Bakanlıktan yapılan açıklamada başvuruların yarın başlayacağı bildirildi.
Eskimiş ayakkabıları tamir ettirip tekrar giymeye başladı.
Okuyamadığım satırları arkadaşlarıma sorarak anlamaya çalıştım.
";

const VARSAYILAN_DIACRITICS: &str = "\
Ogrencilerimiz sirketin e-postasina kisa bir yanit yazdi.
Turkiye'den yeni gozluk ve kulaklik aldi, cok begendi.
1923'un onemi ve cumhuriyetin kazanimlari uzerine konustular.
Is sagligi ve guvenligi kurallari her calisan icin baglayicidir.
Yeni urun fiyatlari gecen yila gore belirgin bicimde artti.
";

fn vm_hwm_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let num = rest.split_whitespace().next()?;
            return num.parse::<u64>().ok();
        }
    }
    None
}

fn ozet_yaz(ad: &str, adet: usize, birim: &str, sureler: &mut [Duration]) {
    sureler.sort_unstable();
    let min = sureler[0].as_secs_f64();
    let med = sureler[sureler.len() / 2].as_secs_f64();
    let max = sureler[sureler.len() - 1].as_secs_f64();
    let hiz = if med > 0.0 { adet as f64 / med } else { 0.0 };
    println!(
        "{ad:<24} | medyan {:8.3} ms [min {:8.3}, maks {:8.3}] | {:>10.0} {birim}/sn (n={adet})",
        med * 1000.0,
        min * 1000.0,
        max * 1000.0,
        hiz
    );
}

fn cumle_metni_yukle(yol: Option<&str>) -> String {
    if let Some(p) = yol
        && let Ok(s) = std::fs::read_to_string(p)
    {
        return s;
    }
    if let Ok(s) = std::fs::read_to_string("veri/kiyas/cumleler_tam.txt") {
        return s;
    }
    VARSAYILAN_CUMLELER.repeat(64)
}

fn kelime_listesi_yukle(cumle_metni: &str) -> Vec<String> {
    if let Ok(s) = std::fs::read_to_string("veri/kiyas/kelimeler_tam.txt") {
        let v: Vec<String> = s
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        if !v.is_empty() {
            return v;
        }
    }
    let mut kelimeler = Vec::new();
    for line in cumle_metni.lines() {
        for sp in tokenize(line) {
            kelimeler.push(sp.text.to_owned());
        }
    }
    kelimeler
}

fn cumleleri_bol(metin: &str) -> Vec<Vec<String>> {
    let mut cumleler = Vec::new();
    for line in metin.lines() {
        for c in sentences(line) {
            let p = tokenize(c);
            if !p.is_empty() {
                cumleler.push(p.into_iter().map(|s| s.text.to_owned()).collect());
            }
        }
    }
    cumleler
}

fn calistir_only_disambig(metin: &str) {
    let c = Analyzer::new();
    let t = Instant::now();
    let mut n = 0usize;
    let mut secili = 0usize;
    for s in metin.lines() {
        for cumle in sentences(s) {
            let p = tokenize(cumle);
            let k: Vec<&str> = p.iter().map(|x| x.text).collect();
            n += k.len();
            let r = c.disambiguate(&k);
            secili += r.iter().filter(|x| x.is_some()).count();
        }
    }
    let d = t.elapsed().as_secs_f64();
    eprintln!(
        "disambiguate: {n} token ({secili} çözüldü) · {:.0} token/sn ({:.3} ms)",
        n as f64 / d,
        d * 1000.0
    );
}

fn calistir_only_analyze_text(metin: &str) {
    let c = Analyzer::new();
    let t = Instant::now();
    let mut n = 0usize;
    for s in metin.lines() {
        for cumle in c.analyze_text(s) {
            n += cumle.len();
        }
    }
    let d = t.elapsed().as_secs_f64();
    eprintln!(
        "analyze_text: {n} token · {:.0} token/sn ({:.3} ms)",
        n as f64 / d,
        d * 1000.0
    );
}

fn calistir_dump_disambig(metin: &str) {
    let c = Analyzer::new();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for s in metin.lines() {
        for cumle in sentences(s) {
            let p = tokenize(cumle);
            let k: Vec<&str> = p.iter().map(|x| x.text).collect();
            let r = c.disambiguate(&k);
            for (w, a) in k.iter().zip(r) {
                let _ = writeln!(out, "{w}\t{:?}", a.map(|x| x.segmentation()));
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(cmd) = args.get(1).map(String::as_str) {
        match cmd {
            "--only" => {
                let hedef = args.get(2).map(String::as_str).unwrap_or("disambig");
                let metin = cumle_metni_yukle(args.get(3).map(String::as_str));
                match hedef {
                    "disambig" => calistir_only_disambig(&metin),
                    "analyze_text" => calistir_only_analyze_text(&metin),
                    other => {
                        eprintln!("bilinmeyen hedef: {other} (disambig | analyze_text)");
                        std::process::exit(2);
                    }
                }
                return;
            }
            "--dump-disambig" => {
                let metin = cumle_metni_yukle(args.get(2).map(String::as_str));
                calistir_dump_disambig(&metin);
                return;
            }
            _ => {}
        }
    }

    let ozellik_etiketi = if cfg!(feature = "ud") {
        "features=ud"
    } else {
        "default (0-dep)"
    };
    println!("=== kokek bench_v03 ({ozellik_etiketi}) ===");

    // 1. Soğuk Analyzer::new()
    let t0 = Instant::now();
    let analyzer = Analyzer::new();
    let soguk_ilk = t0.elapsed();
    let mut new_sureler = [Duration::ZERO; 5];
    new_sureler[0] = soguk_ilk;
    for slot in new_sureler.iter_mut().skip(1) {
        let t = Instant::now();
        let a = std::hint::black_box(Analyzer::new());
        *slot = t.elapsed();
        drop(a);
    }
    println!(
        "Analyzer::new() ilk      | {:8.4} ms",
        soguk_ilk.as_secs_f64() * 1000.0
    );
    ozet_yaz("Analyzer::new() (x5)", 1, "init", &mut new_sureler);

    let cumle_metni = cumle_metni_yukle(args.get(1).map(String::as_str));
    let cumleler = cumleleri_bol(&cumle_metni);
    let toplam_token: usize = cumleler.iter().map(Vec::len).sum();
    let kelimeler = kelime_listesi_yukle(&cumle_metni);

    // 2. analyze (tekil kelime akışı)
    let mut sureler = [Duration::ZERO; 5];
    for slot in &mut sureler {
        let t = Instant::now();
        let mut toplam_aday = 0usize;
        for w in &kelimeler {
            toplam_aday += analyzer.analyze(w).len();
        }
        std::hint::black_box(toplam_aday);
        *slot = t.elapsed();
    }
    ozet_yaz("analyze", kelimeler.len(), "kelime", &mut sureler);

    // 3. disambiguate (önceden bölütlenmiş cümleler)
    for slot in &mut sureler {
        let t = Instant::now();
        let mut say = 0usize;
        for cumle in &cumleler {
            let dilim: Vec<&str> = cumle.iter().map(String::as_str).collect();
            say += analyzer.disambiguate(&dilim).len();
        }
        std::hint::black_box(say);
        *slot = t.elapsed();
    }
    ozet_yaz("disambiguate", toplam_token, "tok", &mut sureler);

    // 4. analyze_text (ham metin -> cümle/token/disambiguate [+ ud lemma/upos])
    let analyze_text_ad = if cfg!(feature = "ud") {
        "analyze_text (ud)"
    } else {
        "analyze_text (default)"
    };
    for slot in &mut sureler {
        let t = Instant::now();
        let mut say = 0usize;
        for line in cumle_metni.lines() {
            for c in analyzer.analyze_text(line) {
                say += c.len();
            }
        }
        std::hint::black_box(say);
        *slot = t.elapsed();
    }
    ozet_yaz(analyze_text_ad, toplam_token, "tok", &mut sureler);

    // 5. stem
    let stem_kelimeler = &kelimeler[..kelimeler.len().min(10_000)];
    for slot in &mut sureler {
        let t = Instant::now();
        let mut bayt = 0usize;
        for w in stem_kelimeler {
            bayt += analyzer.stem(w).len();
        }
        std::hint::black_box(bayt);
        *slot = t.elapsed();
    }
    ozet_yaz("stem", stem_kelimeler.len(), "kelime", &mut sureler);

    // 6. generate
    let gen_senaryolar: &[(&str, Pos, &[MorphemeId])] = &[
        (
            "kitap",
            Pos::Noun,
            &[MorphemeId::A3pl, MorphemeId::P1pl, MorphemeId::Abl],
        ),
        (
            "gel",
            Pos::Verb,
            &[MorphemeId::Neg, MorphemeId::Prog1, MorphemeId::A1sg],
        ),
        (
            "göz",
            Pos::Noun,
            &[MorphemeId::Ness, MorphemeId::A3pl, MorphemeId::Acc],
        ),
        (
            "oku",
            Pos::Verb,
            &[
                MorphemeId::Pass,
                MorphemeId::Able,
                MorphemeId::Fut,
                MorphemeId::A3pl,
            ],
        ),
        ("su", Pos::Noun, &[MorphemeId::P3sg, MorphemeId::Gen]),
        (
            "masa",
            Pos::Noun,
            &[MorphemeId::Loc, MorphemeId::Rel, MorphemeId::A3pl],
        ),
    ];
    let gen_tur = 500usize;
    let gen_adet = gen_senaryolar.len() * gen_tur;
    for slot in &mut sureler {
        let t = Instant::now();
        let mut say = 0usize;
        for _ in 0..gen_tur {
            for &(kok, pos, ekler) in gen_senaryolar {
                if let Ok(formlar) = analyzer.generate(kok, pos, ekler) {
                    say += formlar.len();
                }
            }
        }
        std::hint::black_box(say);
        *slot = t.elapsed();
    }
    ozet_yaz("generate", gen_adet, "form", &mut sureler);

    // 7. restore_diacritics
    let diac_metin = VARSAYILAN_DIACRITICS.repeat(20);
    let diac_tok: usize = diac_metin.lines().map(|l| tokenize(l).len()).sum();
    for slot in &mut sureler {
        let t = Instant::now();
        let out = analyzer.restore_diacritics(&diac_metin);
        std::hint::black_box(out.len());
        *slot = t.elapsed();
    }
    ozet_yaz("restore_diacritics", diac_tok, "tok", &mut sureler);

    if let Some(hwm) = vm_hwm_kb() {
        println!("VmHWM: {hwm} KiB ({:.2} MiB)", hwm as f64 / 1024.0);
    }
}
