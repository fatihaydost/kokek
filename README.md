# kokek

> **English:** Zero-dependency Turkish morphological analyzer, tokenizer, and contextual disambiguator
> for Rust, Tantivy, Python, and WebAssembly — **[README.en.md](README.en.md)** · **Canlı Vitrin / Live Demo:** **[fatihaydost.github.io/kokek](https://fatihaydost.github.io/kokek/)**

Türkçe morfolojik çözümleyici, bölütleyici ve bağlamsal belirsizlik giderici (Rust, Python, WASM, Tantivy). Kelimeyi köküne ve eklerine ayırır:

```
kitaplarımızdan → kitap+lar+ımız+dan   (A3pl, P1pl, Abl)
Kitapları       → kitap+lar+ı          (cümlede: "Kitapları okuyamadım." → A3pl, Acc)
```

Hedef: Zemberek 0.17.1 morfotaktiğiyle uyumlu aday üretimi, ölçülmüş bağlamsal seçim, tarayıcıda (WASM) sunucusuz çalışma ve Türkçe tam metin arama için yüksek duyarlılık/kesinlik.

## Özellikler ve Durum

Zemberek 0.17.1'in isim, sıfat, zamir, fiil ve kapalı sınıf morfotaktiğinin aktarımı:

- **İsim, sıfat ve zamir çekimi:** çoğul, iyelik, hâl, `-ki`, zamirler, bileşik isim, örtük çoğul, `su`/`akarsu`.
- **Yapım ekleri ve türemiş sözcük türü (`Analiz::son_tur`):** isimden/sıfattan/fiilden türetme (`evcik`, `güzellik`, `kalemci`, `önemli`, `temizleşti`, `okuyanlar`, `okunabilirlik`, `okuyunca`); `son_tur()` tüm yapım zincirini izleyerek türemiş son türü (`önem+li`: `Isim → Sifat`) hesaplar.
- **Fiil çekimi ve ek-fiil:** çatı, olumsuzluk, yeterlik/tezlik/sürerlik, zaman, kip, kişi (`okuyamadım`, `okutturdu`, `yaparlardı`, `diyor`, `evdeydim`, `kitaplarımızdandır`, `değilim`).
- **Kesme işareti, kısaltma ve rakamlı sözcükler:** `Ankara'ya`, `ABD'ye`, `T.C.'nin`, `Co.'nun`, `1923'te`, `5.`, `5.'si`, `3,5'i`, `%50'si`, şapka kuralı (#111, `hâlâ` ≠ `hal+a`).
- **Klavye / ASCII hoşgörüsü (`cozumle_ascii`, `cumle_esnek`):** Türkçe harflerin ASCII karşılıklarıyla yazıldığı girdileri (`"isiktan"` → `ışık+tan`, `"gonlumuzden"` → `gönül+ümüz+den`, `"kitabini"` → `kitap+ı+nı`) $2^k$ dallanma yapmadan `ascii_govdeler` tablosu ve gerçek ses uyumu doğrulamasıyla çözümler.
- **Çalışma zamanı özel sözlük (`sozluk_ekle`):** Zemberek `.dict` biçimindeki kullanıcı satırlarını (`"Trendyol [P:Prop]"`, `"Togg [P:Prop]"`, `"fintek"`, `"logla [P:Verb]"`) yumuşama, ünlü düşmesi ve ASCII gövde tablolarıyla birlikte çalışma zamanında sözlüğe ekler.
- **Tek geçişli bölütleme (`bolutleme::cumle_parcalari`, `parcalar`, `cumleler`):** kısaltma çakışmaları (`Dr.`, `Prof.`, `bul.`), URL, e-posta, etiket ve sayı biçimlerini koruyarak metni tek geçişte bayt konumlu cümle ve parçalara ayırır.
- **Bağlamsal seçim ve UD etiketleme:** `Cozumleyici::cumle` ve `cumle_esnek` tam morfolojik okumayı (kök + tür + ek zinciri) seçer; `ud` özelliği açıkken `cumle_lemma`, `cumle_upos` ve `cumle_tam` UD tarzı lemmayı, evrensel sözcük türünü ve UPOS uyumlu okumayı birlikte verir.
- **İsteğe bağlı `ud` Cargo özelliği (`--no-default-features`):** varsayılan `ud` özelliği kapatıldığında CC BY-SA 4.0 lisanslı `lemma.bin` ve `upos.bin` ikiliye dahil edilmez; çekirdek, `kokek-tantivy` ve `kokek-wasm` %100 `MIT OR Apache-2.0` kalır.
- **Bağlamalar ve canlı vitrin:**
  - **Tantivy (`tantivy/`):** seçimli tek kök, iki aşamalı tüm kökler ve Türkçe klavyesiz ASCII `esnek` sorgu kipleri.
  - **Python (`python/`):** PyO3 (`abi3`, Python ≥ 3.10), PEP 561 `.pyi` tip bildirimleri, GIL bırakan toplu API (`cozumle_toplu`, `metin_toplu`), BM25/FTS5 arama köprüleri (`arama_kokleri`, `arama_kokleri_toplu`, `kok`), `esnek=True` ve `sozluk_ekle`.
  - **WASM ve Tarayıcı (`wasm/`, `demo/`):** bağımlılıksız C ABI + sıfır bağımlılıklı ES/TS modülü (`wasm/kokek.js`, `wasm/kokek.d.ts`; `aramaTerimleri`, `kok`, `kokler`; `demo/kokek_wasm.wasm`: **2.324.515 bayt / ~2,22 MB**, **gzip 1.263.618 bayt / ~1,21 MB**), [canlı laboratuvar vitrini](https://fatihaydost.github.io/kokek/) (`demo/index.html`).

Ölçüm (kelime başına çözümleme kümesi, Zemberek 0.17.1'e karşı; `tools/altin-veri.sh`):

| Küme | Kelime | Bölütleme | Fazla | Eksik |
|---|---|---|---|---|
| TrMorphTester (HF) | 163.112 | 269.957 | 0 | 0 |
| Fiil çekimi (Zemberek üreticisi, 100 kök) | 757.193 | 1.020.261 | 0 | 0 |
| İsim/sıfat türetme (üretici, 1000 kök) | 207.004 | 231.154 | 0 | 0 |
| Fiilden türetme (üretici, 200 kök) | 166.391 | 255.575 | 0 | 0 |
| Kapalı sınıflar (sözlük kökü + ek kalıpları, `tools/kapali_aday.py`) | 88.515 | 11.350 | 0 | 7 (#111 şapka) |
| TrMor2018'in tekil kelimeleri (gerçek metin) | 77.409 | 110.467 | 16 | 8 |
| Rakamlı sözcükler (sayı × ek, `tools/sayi_aday.py`; derlem tokenları) | 23.315 | 5.700 | 5 | 15 |

Gerçek metin kümesinde kalan farklar: tek harf + kesme (`O'nu`, `Z'ye`; Zemberek'in bölütleyicisi bunları çözmüyor), sözlükte olmayan şapkalı özel ad (`Mevlânâ'nın`), #111.

Daha büyük üretim kümelerinde (2,17M fiil, 620k isim, 482k fiil türetme) de %100; tek istisna Zemberek'in kendi üretici/çözümleyici tutarsızlığı (`âdemelma…`, 184 bölütleme: üretici üretiyor, çözümleyici çözemiyor). Hız: TrMorphTester'ın 163 bin kelimesinde kelime başına ~137 bin işlemci komutu (`perf stat -e instructions:u`, sözlük yükleme hariç); akana-core 0.10'un `TurkishMorphology::analyze`'ı aynı kümede ~151 bin.

Bu ölçüm Zemberek uyumluluğudur, bağımsız doğruluk değildir. Zemberek'ten bilerek ayrıldığımız tek yer #111 (şapka); 0.17.1'in verdiği çözümlemeler korunur (#123 `arap+a+lar`, `dimeli`). Kaynak `master` ile 0.17.1 ayrıştığında 0.17.1 izlenir (`beğen+ir+liğ+im`).

## Kullanım (Rust)

```rust
let mut c = kokek::Cozumleyici::new();
c.sozluk_ekle("Togg [P:Prop]\nfintek\nlogla [P:Verb]");

for a in c.cozumle("önemli") {
    println!("{} ({:?} -> {:?})", a.bolutleme(), a.tur, a.son_tur());
}

// ASCII / İngilizce klavye hoşgörülü çözümleme:
let esnek = c.cumle_esnek(&["Ogrencilerimiz", "kitabini", "isikta", "okudu", "."]);
assert_eq!(esnek[1].as_ref().unwrap().kok, "kitap");
```

UD modelleri olmadan saf `MIT OR Apache-2.0` bağımlılığı olarak eklemek için:

```toml
[dependencies]
kokek = { version = "0.1", default-features = false }
```

## Ölçüm

```bash
tools/altin-veri.sh                                   # veri/isim.tsv, veri/kume.tsv (java, uv gerekir)
cargo run --release --example olc -- veri/isim.tsv
cargo run --release --example olc_kume -- veri/kume.tsv
cargo run --release --example olc_kume -- veri/fiil_kume.tsv
cargo run --release --example olc_kume -- veri/isim_tur_kume.tsv
cargo run --release --example olc_kume -- veri/fiil_tur_kume.tsv
```

## Lisans

- **Kod:** `MIT` veya `Apache-2.0`.
- **Sözlük ve kısaltmalar (`data/zemberek/*`):** Zemberek-NLP'den, `Apache-2.0` (`NOTICE`).
- **Derin kök ve morfolojik seçim modeli (`data/secim.bin`, ~800 KB):** TrMor2018 eğitim kümesinden, `MIT` (`NOTICE`).
- **UD modelleri (`data/lemma.bin` ~1,66 MB, `data/upos.bin` ~2,25 MB):** `UD_Turkish-BOUN`, `UD_Turkish-Kenet` ve `UD_Turkish-Penn` ağaç bankalarından eğitilmiştir; **CC BY-SA 4.0** koşullarıyla dağıtılır (`NOTICE`). `default-features = false` ile derlenen `kokek`, `kokek-tantivy` ve `kokek-wasm` ikilileri yalnız `secim.bin` modelini gömer; Python tekerleği UD modellerini de içerir.
- Ölçüm verisi (TrMorphTester, CC BY-SA 4.0) depoya girmez, betikle indirilir.

## Tantivy (`kokek-tantivy`)

`kokek-tantivy` (`tantivy/`, `default-features = false` ile %100 `MIT OR Apache-2.0`), Tantivy 0.27 için üç arama kipi sunar:

1. **Seçimli tek kök (`kaydet`, varsayılan):** metni tek geçişli `cumle_parcalari` ile böler ve `Cozumleyici::cumle` ile bağlama göre belirsizliği giderilmiş **tek** kök yazar; sözlük dışı kesmesiz çekimli kelimelerde (`"Dockerdan"` → `docker`, `"podcastleri"` → `podcast`) yalın teknik terimleri (`"claude"`, `"vscode"`, `"sqlite"`) bozmadan `yedek_arama_koku` ile yüksek kesinlikli yedek kök üretir; `QueryParser::for_index` ve öbek sorgularıyla doğrudan çalışır.
2. **İki aşamalı tüm kökler (`kaydet_iki_asamali` + `sorgu_ayristirici`):** indekse kelimenin olası tüm köklerini (sözlük dışılarda `yedek_arama_kokleri` adaylarını) aynı pozisyonda yazar, sorguda tek kök arar (%100 duyarlılık).
3. **Klavye / ASCII esnek sorgu (`sorgu_ayristirici_esnek`):** İngilizce klavyeyle yazılmış tek ve çok kelimeli sorguları (`"isiktan"`, `"gonlumuzden"`, `"yeni gozluk"`, `"kitabini"`, `"bakanligin"`) ses uyumu doğrulaması ve Türkçe yüzey bağlam onarımıyla gerçek Türkçe köklerine indirger; `kaydet_ile` / `kaydet_iki_asamali_ile` ile özel sözlük (`sozluk_ekle`) destekler.

```rust
kokek_tantivy::kaydet(&index); // şemada .set_tokenizer(kokek_tantivy::AD)
let ayristirici = kokek_tantivy::sorgu_ayristirici_esnek(&index, vec![metin_alani]);
```

Tantivy'nin hazır Türkçe Snowball kök kesicisiyle kıyas:

- `cargo run --release -p kokek-tantivy --example kiyas`:
  - **Standart Türkçe sorgular:** Snowball **17/25** (%68,0 duyarlılık, %94,4 kesinlik; fiil çekimleri `okumak` ↛ `okuyamadı` ve büyük `Irmak` → `irmak` kaçırılır; Snowball `bal`/`balık`'ı ayırır) · `kokek (seçimli)` **24/25 (%96,0 duyarlılık, %100,0 kesinlik)** · `kokek (iki aşamalı)` **25/25 (%100,0 duyarlılık, %92,6 kesinlik)**.
  - **Türkçe klavyesiz ASCII sorgular (`isiktan`, `gonlumuzden`, `ogrencilerin`, `sirketine`, `kitabini`, `okuyamadim`, `agactan`, `dogadan`, `bakanligin`):** Snowball **5/14 (%35,7)** · `kokek (seçimli + esnek)` **14/14 (%100,0 duyarlılık, %100,0 kesinlik)** · `kokek (iki aşamalı + esnek)` **14/14 (%100,0 duyarlılık, %100,0 kesinlik)**.
- `cargo run --release -p kokek-tantivy --example kume_kiyas -- veri/kume.tsv`: TrMorphTester (`163.078` kelime; `136.517` tek köklü kelime). Aynı Zemberek kökündeki kelime çiftlerinin yalnız **%3,0**'ını Snowball aynı terime indirir; aynı terime indirdiği çiftlerin %0,7'si farklı kökten (%99,3 kesinlik). Yani Snowball'ın Türkçe sorunu yanlış birleştirme değil, eşleşmelerin ~%97'sini kaçırmaktır. `kokek` tek köklü çiftlerde **%100,0 / %100,0**; tüm kümede altın kök kapsama `seçimli` **%85,4** (~50 bin kel/sn), `iki aşamalı` **%100,0** (~57 bin kel/sn).

## Bağlamsal Seçim ve Rakip Kıyası

`python3 kiyas/olc.py` (önce `cd kiyas && cargo build --release`; Python araçları `uv` ile kurulur).
TrMor2018 (ai-ku, MIT; Oflazer çözümlemeleri): 34.673 cümle, 379.525 harf tokenı, 77.409 tekil kelime.

- **Birincil belge bölmesi (`<DOC>` sırası `% 10 == 9`, `32.784` kelime — belge içi bağlam sızıntısı yok):**
  `kokek` seçilen kök doğruluğu **`%95,81`**, tam morfolojik çözümleme (kök + tür + tüm ek zinciri) **`%93,55`**.
- **Cümle bölmesi (`BOLME=cumle`, cümle sırası `% 10 == 9`, `37.720` kelime):**
  `kokek` seçilen kök doğruluğu **`%96,81`**, tam morfolojik çözümleme **`%94,40`**.

Aşağıdaki rakip tablosu cümle bölmesinde (`% 10 == 9`, `37.720` token) ölçülmüştür; hız ve bellek sütunları 08.11.2026 tek çekirdek (`taskset`) koşusundandır, `kokek` doğruluk sütunu güncel `secim.bin` modelini yansıtır:

| Araç | Kapsam | Doğru kök adaylarda | Seçilen kök doğru (cümle testi) | Kelime/sn | Cümlede token/sn | Yükleme | Bellek |
|---|---|---|---|---|---|---|---|
| **kokek** | %98,89 | %97,09 | **%96,81** (`<DOC>` testi: **%95,81**) | **87.271** | **~60-105 bin** | 94 ms | 58 MB |
| Zemberek 0.17.1 (Java) | %98,89 | %97,09 | %93,96 | 47.345 | 21.267 | 1.313 ms | 251 MB |
| akana-core 0.10 | %98,88 | %96,92 | %92,89 | 59.775 | 76.503 | 69 ms | 54 MB |
| zeyrek (örneklem) | %98,45 | %97,07 | %86,72 | 663 | 981 | 1.812 ms | 149 MB |
| zemberek-python (örneklem) | %99,79 | %99,48 | ölçülemedi | 1.291 | 256 | 5.264 ms | 198 MB |

- **Seçim modeli (`data/secim.bin`, ~800 KB, MIT):** TrMor2018'in belge bazlı eğitim bölümünden (`<DOC>` `% 10 < 8`; `handtagged` derlemi kesin kilitle dışarıda) tam morfolojik okuma (kök, sözcük türü ve ek dizisi) hedefiyle eğitilmiş ortalamalı perceptrondur (`"Kitapları okuyamadım."` → `kitap+lar+ı` `A3pl+Acc`, `"Ali kitabını aldı."` → `P3sg+Acc`, `"Sen kitabını aldın."` → `P2sg+Acc`). akana ve Zemberek bu veriyle eğitilmedi, kendi modelleriyle gelir; TrMor testinde alan avantajı `kokek`'tedir.
- **UD Lemma modeli (`data/lemma.bin`, ~1,66 MB, CC BY-SA 4.0):** `cumle` en derin sözlük kökünü (arama için), `cumle_lemma` ise UD tarzı sözlükleşmiş lemmayı (`tarafından`, `artış`, `açıklama`, soru ekinde `mi`; bilinmeyen kelimede kelimenin kendisi) verir. Model yalnız `UD_Turkish-BOUN`, `Kenet` ve `Penn` eğitim/geliştirme bölümlerinden, türev kesim noktası ve `Analiz::son_tur` özellikleriyle eğitilmiştir (`IMST` ve `handtagged` veri kesin `assert!` kilidiyle eğitimin dışındadır; **IMST bağımsız ağaç bankasıdır**).
- **UD test bölümleri (`40.738` kelime, LEMMA sütunu; `python3 kiyas/olc.py ud veri/ud/<ad>-test.conllu`):**

  | Seçilen lemma doğru | BOUN | IMST (eğitimde yok) | Kenet | Penn | Ağırlıklı toplam / 4-küme ort. |
  |---|---|---|---|---|---|
  | **kokek (lemma)** | **%93,91** | **%95,12** | **%93,15** | **%94,13** | **%93,90** / **%94,08** |
  | kokek (derin kök, TrMor modeli) | %92,13 | %93,58 | %89,40 | %88,28 | — |
  | akana-core 0.10 | %91,22 | %93,58 | %90,34 | %91,68 | — |
  | Zemberek 0.17.1 | %91,92 | %93,10 | %89,84 | %88,05 | — |

  Derin kök modeli UD'de Zemberek'le başa baştır: fark lemma uzlaşımından kaynaklanır (UD `tarafından`/`içinde`, derin kök `taraf`/`iç`). BOUN/Kenet/Penn için alan avantajı vardır; IMST bağımsızdır.
- Tavan: TrMor testinde doğru kök adaylar arasında %97,01; kalan fark çoğunlukla Oflazer ve Zemberek kök adlandırma uzlaşımıdır (Oflazer `uygulama`, `yönetici`; Zemberek `uygula`, `yönet`).

### Bütün araçlar, aynı 300 cümlelik örneklem (08.11.2026)

Sinirsel ve Python araçları yavaş olduğu için her veri setinin test bölümünden ilk 300 cümlede ölçülmüş referans tablosu (`HEPSI_ORNEK=1 python3 kiyas/olc.py ...`; UD'de lemma, TrMor'da Oflazer kökü):

| Araç | BOUN | IMST | Kenet | Penn | UD toplam (10.101 token) | TrMor (2.334 token) |
|---|---|---|---|---|---|---|
| **kokek (lemma, 08.11)** | **%94,40** | **%94,97** | **%92,41** | **%92,41** | **%93,57** | %91,35 |
| kokek (derin kök, 08.11) | %91,73 | %92,72 | %88,68 | %88,38 | %90,42 | %96,40 |
| VNLP 0.2.4 (`evaluate=True`) | %91,82 | %92,45 | %89,55 | %91,40 | %91,27 | **%97,43** |
| akana-core 0.10 | %90,78 | %93,14 | %89,77 | %90,39 | %90,94 | %93,14 |
| Zemberek 0.17.1 | %91,43 | %92,77 | %89,44 | %87,88 | %90,43 | %94,56 |
| zemberek-python | %91,40 | %92,72 | %89,44 | %87,88 | %90,41 | %94,52 |
| Stanza 1.15 (IMST modeli) | %90,81 | %92,77 | %87,07 | %85,41 | %89,08 | %88,39 |
| zeyrek | %83,65 | %87,41 | %83,72 | %80,97 | %83,90 | %87,15 |
| Trankit 1.1 (IMST modeli) | %79,22 | %90,85 | %75,94 | %76,40 | %80,26 | %77,55 |
| spaCy tr_core_news_md | %81,82 | %77,30 | %77,33 | %80,24 | %79,32 | %78,45 |
| lemmaturk 0.1 | %77,56 | %80,23 | %79,36 | %70,91 | %77,17 | %75,32 |
| trnlp 0.2.3 | %74,98 | %77,53 | %78,53 | %71,13 | %75,63 | %76,09 |

- Eğitim kapsamı: `kokek` lemma modeli BOUN/Kenet/Penn eğitim ve geliştirme bölümlerini, derin kök modeli TrMor eğitim bölümünü gördü; IMST eğitime girmedi. Stanza ve Trankit IMST ile eğitilmiştir. VNLP TrMor ile eğitilmiştir (bölümü farklı olabileceği için TrMor sayısında sızıntı olabilir).
- Snowball kök kesicidir, lemma üretmez; bu ölçütte %55-58 (aramadaki kıyas için bkz. Tantivy).
- Cümlede token/sn (paralel koşu, kabaca): VNLP ~8, Stanza ~30, spaCy ~225, Trankit ~130.

## Bölütleme

`python3 kiyas/bolut_olc.py veri/ud/<ad>-test.conllu` (önce `cargo build --release --example bolut`):
UD test bölümlerinde kelime sınırı ve cümle sonu F1.

| F1 | BOUN kelime / cümle | IMST kelime / cümle | Kenet kelime / cümle | Penn kelime / cümle |
|---|---|---|---|---|
| **kokek** | **%98,99 / %92,82** | **%99,41 / %98,55** | **%100,00 / %97,28** | **%98,16 / %90,46** |
| Zemberek 0.17.1 | %98,94 / %90,82 | %99,32 / %97,04 | %100,00 / %97,10 | %97,95 / %90,42 |
| akana-core 0.10 | %98,38 / %89,51 | %97,07 / %96,01 | %100,00 / %97,10 | %97,14 / %88,23 |

Kısaltma listesi Zemberek'in TDK kısaltmalarından alınmıştır; küçük harfle gerçek Türkçe kelime ya da emir fiiliyle çakışan kısaltmalar (`bul.`, `öl.`, `kim.`) cümle sonunda yanlış birleştirme yapmaz, noktalı kısaltma + kesme + ek biçimleri (`Co.'nun`, `Prof.'un`, `T.C.'nin`, `5.'si`) tek parça olarak korunur. Kurallar yazılırken UD test bölümlerindeki tireli ve kurumsal örneklere bakıldığı için `kokek` bu tabloda küçük bir kural avantajına sahiptir.

## Python

```bash
maturin build --release --manifest-path python/Cargo.toml -o target/wheels
```

API, arama/RAG örnekleri (`bm25s`, `rank-bm25`, `SQLite FTS5`) ve lisans ayrıntıları için bkz. [python/README.md](python/README.md). Tekerlek PEP 561 tip bildirimlerini (`__init__.pyi`, `py.typed`), türemiş sözcük türünü (`Analiz.son_tur`), özel sözlük yüklemeyi (`Cozumleyici(sozluk=...)`, `sozluk_ekle`), klavye/ASCII hoşgörüsünü (`cozumle_ascii`, `esnek=True`), tek GIL bırakma geçişli toplu metotları (`cozumle_toplu`, `metin_toplu`) ve UD/UPOS katmanı olmadan terim sıklığını (`TF`) koruyan hızlı arama/BM25 yardımcılarını (`arama_kokleri`, `arama_kokleri_toplu`, `kok`, `yedek_arama_koku`) içerir; karakter konumları (`bas`, `son`) tek geçişli `cumle_parcalari` + `BaytKarakterImleci` ile `O(1)` ek bellekle hesaplanır (`metin[k.bas:k.son] == k.metin`). Pakete gömülü `lemma.bin` ve `upos.bin` ağırlıkları CC BY-SA 4.0 lisanslıdır (`NOTICE`).
TrMor kelime listesinde tek çekirdek Python hızı (`kiyas/python_hiz.py`): tek kelime ~93 bin/sn (akana 0.9.1: 51 bin); tam `cumle_tam` hattında (`examples/hiz`) ~50 bin token/sn.

## Tarayıcı ve Node.js (WASM)

Canlı tarayıcı laboratuvarı: **[https://fatihaydost.github.io/kokek/](https://fatihaydost.github.io/kokek/)** (veya yerelde çalıştırmak için):

```bash
./tools/wasm.sh
python3 -m http.server -d demo 8080
```

```js
import { yukle } from "./wasm/kokek.js";

const c = await yukle(undefined, { sozluk: "Trendyol [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]" });
console.log(c.metin("Ogrencilerimiz kitabini isikta okudu.", { esnek: true }));
console.log(c.aramaTerimleri("Kitap aldı, kitabı okudu.")); // BM25 için TF koruyan kök dizisi
console.log(c.kok("isiktan", { esnek: true }));             // tek terimli hızlı kök ("ışık")
console.log(c.kokler("Doğadan ilham alan bakanlık, 1923'te kuruldu."));
```

`kokek-wasm` (`wasm/`, ayrıntılar ve `MiniSearch` / `Orama` / `FlexSearch` kancaları için bkz. [wasm/README.md](wasm/README.md)), `default-features = false` ile derlenerek UD modellerini dışarıda bırakır ve `wasm-bindgen` kullanmadan düz C ABI ile sıfır bağımlılıklı ES modül sarmalayıcısı (`wasm/kokek.js`, `wasm/kokek.d.ts`, `wasm/package.json` — %100 `MIT OR Apache-2.0`; `demo/kokek_wasm.wasm`: **2.324.515 bayt / ~2,22 MB**, **gzip 1.263.618 bayt / ~1,21 MB**) sunar: `ayir(n)` ile ayrılan UTF-8 belleği `kokek_metin` / `kokek_metin_esnek` (tek geçişli cümle/parça bölütleme, bağlamsal `secim` ve tüm `adaylar`), `kokek_cozumle` / `kokek_cozumle_ascii` (tek kelime aday dizisi), `kokek_kok` / `kokek_kok_esnek` (JSON ayrıştırmasız ham UTF-8 tek-terim arama kökü) veya `kokek_sozluk_ekle` / `kokek_sozluk_sifirla` (özel sözlük) ile işler, çıktının uzunluğunu `sonuc_uzunluk()` ile verir ve girdi belleğini `birak(ptr, len)` ile serbest bırakır.

## UPOS

Tam UD test bölümlerinde (`50.114` CoNLL-U tokenı / `49.637` MWT yüzey tokenı) güncel `data/upos.bin` (~2,25 MB, CC BY-SA 4.0) doğruluğu:

| Ölçüt | BOUN | IMST (eğitimde yok) | Kenet | Penn | Ağırlıklı toplam |
|---|---|---|---|---|---|
| **kokek (CoNLL-U tokenları)** | **%89,48** | **%88,66** | **%92,02** | **%93,40** | **%91,00** |
| **kokek (MWT yüzey tokenları)** | **%89,73** | **%89,65** | **%92,02** | **%93,40** | **%91,28** |

Sinirsel ve Python araçlarıyla ortak ilk 300 cümlelik örneklem kıyası (`python3 kiyas/upos_olc.py veri/ud/<ad>-test.conllu`, noktalama dahil `12.296` token, tek çekirdek):

| Araç | BOUN | IMST | Kenet | Penn | Toplam (12.296 token) | Token/sn |
|---|---|---|---|---|---|---|
| **kokek** | **%89,56** | %90,42 | **%91,71** | **%92,55** | **~%91,0** | ~50-68 bin |
| Stanza 1.15 | %87,09 | %92,51 | %85,47 | %85,73 | %87,56 | ~50-80 |
| Trankit 1.1 | %85,06 | **%94,67** | %82,97 | %83,06 | %86,18 | ~50-70 |
| VNLP 0.2.4 | %85,17 | %90,94 | %84,43 | %82,88 | %85,74 | ~5 |
| spaCy tr_core_news_md | %85,94 | %90,09 | %83,57 | %82,21 | %85,42 | ~230-310 |
| akana-core 0.10 | %78,65 | %81,10 | %83,00 | %78,54 | %80,28 | ~55-70 bin |
| Zemberek 0.17.1 | %79,02 | %80,25 | %82,46 | %76,43 | %79,60 | ~5-7 bin |

- **Eğitim kapsamı belirleyicidir:** `kokek` BOUN, Kenet ve Penn'in eğitim/geliştirme bölümlerini gördü; `IMST` ve `handtagged` veriyi görmedi (`IMST` satırı tamamen bağımsızdır). Stanza ve Trankit IMST modelidir; spaCy'nin kaynağı BOUN'dur; VNLP dört ağaç bankasının eğitim bölümlerinden eğitilmiştir.
- Zemberek ve akana UD etiketi üretmez; satırları kendi türlerinden yaklaşık eşlemedir (`SCONJ`, `SYM` ve çoğu `AUX` hiç üretilmez).
- Trankit `posdep` bağımlılık ayrıştırmayı da birlikte çalıştırır; hızı buna göre okunmalıdır.
- `cumle_tam` içinde `Analiz::son_tur()` türemiş sözcük türü ve sözlük kök doğrulaması kullanıldığından seçilen okuma UPOS etiketiyle hizalanır (`"Önemli bir karar aldı."` → `önem+li`, `tur = Isim`, `son_tur = Sifat`, `lemma = önemli`, `upos = ADJ`; `"Oda temizleşti."` → `temiz+leş+ti`, `tur = Sifat`, `son_tur = Fiil`, `lemma = temizleş`, `upos = VERB`).
