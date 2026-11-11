# kokek

Türkçe morfolojik çözümleyici, Rust. Kelimeyi köküne ve eklerine ayırır:

```
kitaplarımızdan → kitap+lar+ımız+dan   (A3pl, P1pl, Abl)
evlerinde       → ev+leri+nde · ev+ler+i+nde
```

Hedef: Zemberek ile uyumlu çıktı, tarayıcıda (WASM) sunucusuz çalışma, ölçülmüş doğruluk.

## Durum (0.5, prototip)

Zemberek 0.17.1'in isim, sıfat, zamir ve fiil morfotaktiğinin birebir aktarımı:

- İsim çekimi (çoğul, iyelik, hâl), `-ki`, zamirler, bileşik isim, örtük çoğul, `su`/`akarsu`.
- Sıfat kökleri; isimden ve sıfattan türetme (`evcik`, `güzellik`, `kalemci`, `evli`, `evsiz`,
  `evimsi`, `yeşilsel`, `temizleşti`, `güzelce`, `sensiz`).
- Ek-fiil (`evdeydim`, `kitaplarımızdandır`, `bendeyim`).
- Fiil çekimi: çatı, olumsuzluk, zaman, kip, kişi (`okuyamadım`, `okutturdu`, `yaparlardı`,
  `diyor`, `idim`, `değilim`).
- Fiilden türetme: isim-fiil (`okumaktan`, `okuyuş`), sıfat-fiil (`okuduğum`, `okuyanlar`,
  `okunabilirlik`), ulaç (`okuyunca`, `okuyarak`, `okudukça`), birleşik fiil (`okuyuverdi`).
- Kesme işareti (`Ankara'ya`), kısaltma okunuşu (`ABD'ye`), şapka (#111, `hâlâ` ≠ `hal+a`).
- Tarayıcı: `tools/wasm.sh` ile WASM (`default-features = false`, %100 MIT/Apache-2.0; C ABI:
  `kokek_metin`, `kokek_metin_esnek`, `kokek_cozumle`, `kokek_cozumle_ascii`, `kokek_sozluk_ekle`,
  ~1,60 MB, gzip ~632 KB), canlı vitrin `demo/index.html` (cümle/parça görünümü, aday çözümlemeler
  paneli, klavye/ASCII hoşgörüsü, özel sözlük ve arama indeksi terimleri).
- Kapalı sınıflar: sayı (`ikisi`, `kırklanamayıverebilmem`), zarf, edat (`gibiydi`, `gibime`,
  `sonrasında`), soru eki (`mıydınız`, `mıdırlar`), bağlaç, ünlem, belirleyici, ikileme.
- Belirsizlik giderme: `Cozumleyici::cumle` ve ASCII hoşgörülü `cumle_esnek` cümledeki her kelimenin
  en olası okumasını (derin kök) seçer; `cumle_lemma` UD tarzı lemmayı.
- Özel sözlük ve ASCII hoşgörüsü: `Cozumleyici::sozluk_ekle` çalışma zamanında Zemberek `.dict`
  satırlarını ekler; `Cozumleyici::cozumle_ascii` Türkçe harflerin ASCII karşılıklarıyla yazıldığı
  girdileri ses uyumu doğrulamasıyla çözümler.
- Rakamlı sözcükler (`1923'te`, `5.`, `3,5'i`, `%50'si`).
- Bölütleme: `bolutleme::parcalar`, `bolutleme::cumleler`, tek geçişli `bolutleme::cumle_parcalari`
  (kısaltma, URL, e-posta, sayı biçimleri).
- UPOS etiketleme ve okuma seçimi: `Cozumleyici::cumle_tam` kök, lemma, UPOS ve UPOS'la uyumlu okumayı birlikte verir.
- Python: `python/` (PyO3, abi3 ≥ 3.10).

Ölçüm (kelime başına çözümleme kümesi, Zemberek 0.17.1'e karşı; `tools/altin-veri.sh`):

| Küme | Kelime | Bölütleme | Fazla | Eksik |
|---|---|---|---|---|
| TrMorphTester (HF) | 163.112 | 269.957 | 0 | 0 |
| Fiil çekimi (Zemberek üreticisi, 100 kök) | 757.193 | 1.020.261 | 0 | 0 |
| İsim/sıfat türetme (üretici, 1000 kök) | 207.004 | 231.154 | 0 | 0 |
| Fiilden türetme (üretici, 200 kök) | 166.391 | 255.575 | 0 | 0 |
| Kapalı sınıflar (sözlük kökü + ek kalıpları, `tools/kapali_aday.py`) | 88.515 | 11.350 | 0 | 7 (#111 şapka) |
| TrMor2018'in tekil kelimeleri (gerçek metin) | 77.409 | 110.467 | 18 | 6 |
| Rakamlı sözcükler (sayı × ek, `tools/sayi_aday.py`; derlem tokenları) | 23.315 | 5.700 | 5 | 16 |

Gerçek metin kümesinde kalanlar: tek harf + kesme (`O'nu`, `Z'ye`; Zemberek'in bölütleyicisi
bunları çözmüyor), sözlükte olmayan şapkalı özel ad (`Mevlânâ'nın`), #111.

Daha büyük üretim kümelerinde (2,17M fiil, 620k isim, 482k fiil türetme) de %100; tek istisna
Zemberek'in kendi üretici/çözümleyici tutarsızlığı (`âdemelma…`, 184 bölütleme: üretici üretiyor,
çözümleyici çözemiyor). Hız: TrMorphTester'ın 163 bin kelimesinde kelime başına ~137 bin işlemci komutu (`perf stat -e
instructions:u`, sözlük yükleme hariç); akana-core 0.10'un `TurkishMorphology::analyze`'ı aynı kümede
~151 bin. Komut sayısı makine yükünden bağımsız olduğu için kıyas onunla yapıldı; duvar saati
yüklü makinede ölçüldü ve aynı turda kokek 1,2-1,7 kat önde çıktı (tek çekirdek, release).

Bu ölçüm Zemberek uyumluluğudur, bağımsız doğruluk değildir. Zemberek'ten bilerek ayrıldığımız tek
yer #111 (şapka); tartışmalı ama 0.17.1'in verdiği çözümlemeler korunur (#123 `arap+a+lar`,
`dimeli`). Kaynak `master` ile 0.17.1 ayrıştığında 0.17.1 izlenir (`beğen+ir+liğ+im`).

## Kullanım

```rust
let c = kokek::Cozumleyici::new();
for a in c.cozumle("kitaplarımızdan") {
    println!("{}", a.bolutleme());
}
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

- **Kod:** MIT veya Apache-2.0.
- **Sözlük ve kısaltmalar (`data/zemberek/*`):** Zemberek-NLP'den, Apache-2.0 (`NOTICE`).
- **Derin kök seçim modeli (`data/secim.bin`):** TrMor2018 eğitim kümesinden, MIT (`NOTICE`).
- **UD modelleri (`data/lemma.bin`, `data/upos.bin`):** UD_Turkish-BOUN, Kenet ve Penn ağaç
  bankalarından eğitilmiştir; **CC BY-SA 4.0** koşullarıyla dağıtılır (`NOTICE`). WASM ikilisi yalnız
  `secim.bin` modelini gömer; Python paketi UD modellerini de içerir.
- Ölçüm verisi (TrMorphTester, CC BY-SA 4.0) depoya girmez, betikle indirilir.

## Tantivy

`kokek-tantivy` (`tantivy/`), Tantivy 0.27 için tokenizer: her kelimenin olası bütün kökleri aynı
pozisyonda terim olur (`kitaplarımızdan` → `kitap`), çözülemeyen kelime küçük harfle kalır.

```rust
kokek_tantivy::kaydet(&index);            // şemada .set_tokenizer(kokek_tantivy::AD)
```

Tantivy'nin hazır Türkçe Snowball kök kesicisiyle kıyas:

- `cargo run --release -p kokek-tantivy --example kiyas`: elle yazılmış 16 cümle, 8 sorgu. Snowball
  17 ilgili belgeden 13'ünü bulur; fiil çekimlerini (`okumak` ↛ `okuyamadı`) ve büyük `I`'yı
  (`Irmak` → `irmak`) kaçırır. kokek 17/17. İkisinde de yanlış eşleşme yok; Snowball `bal`/`balık`'ı ayırıyor.
- `cargo run --release -p kokek-tantivy --example kume_kiyas -- veri/kume.tsv`: TrMorphTester'ın tek
  köklü 136.517 kelimesi. Aynı Zemberek kökündeki kelime çiftlerinin yalnız %3'ünü Snowball aynı terime
  indiriyor; aynı terime indirdiği çiftlerin %0,7'si farklı kökten. Yani Snowball'ın sorunu yanlış
  eşleşme değil, eşleşmeyi kaçırmak. Ölçüt Zemberek kökü olduğu için kokek'e sıfır hata düşer;
  türetmeler de köke iner (`güzellik` → `güzel`), bu bir tasarım seçimidir.

Bedeli: belirsiz kelime bütün köklerine eşleşir (`yüzü` hem `yüz` hem `yüzmek` sorgusunda çıkar).

## Rakip kıyası

`python3 kiyas/olc.py` (önce `cd kiyas && cargo build --release`; Python araçları `uv` ile kurulur).
TrMor2018 (ai-ku, MIT; Oflazer çözümlemeleri): 34.673 cümle, 379.525 harf tokenı, 77.409 tekil kelime.
Ölçütler token ağırlıklı. Kapsam ve aday bütün veride; seçim yalnız test bölümünde (cümle sırası
% 10 == 9, 37.720 token). Hız tek çekirdekte (`taskset`), yük ortalaması ~3 (08.11.2026).

| Araç | Kapsam | Doğru kök adaylarda | Seçilen kök doğru (test) | Kelime/sn | Cümlede token/sn | Yükleme | Bellek |
|---|---|---|---|---|---|---|---|
| **kokek** | %98,89 | %97,09 | **%96,46** | **87.271** | **105.060** | 94 ms | 58 MB |
| akana-core 0.10 | %98,88 | %96,92 | %92,89 | 59.775 | 76.503 | 69 ms | 54 MB |
| Zemberek 0.17.1 (Java) | %98,89 | %97,09 | %93,96 | 47.345 | 21.267 | 1.313 ms | 251 MB |
| zeyrek (örneklem) | %98,45 | %97,07 | %86,72 | 663 | 981 | 1.812 ms | 149 MB |
| zemberek-python (örneklem) | %99,79 | %99,48 | ölçülemedi | 1.291 | 256 | 5.264 ms | 198 MB |

- Seçim: kokek'in modeli (`data/secim.bin`, ortalamalı perceptron, 16,5 bin özellik, 198 KB)
  TrMor2018'in eğitim bölümünden eğitildi (`cargo run --release --example egit --
  veri/trmor/trmor2018.train`); akana ve Zemberek bu veriyle eğitilmedi, kendi verileriyle geliyor.
  Karşılaştırma aynı test cümlelerinde ama alan avantajı kokek'te.
- İki seçim modeli var: `cumle` en derin sözlük kökünü (Oflazer/Zemberek uzlaşımı, arama için),
  `cumle_lemma` UD tarzı lemmayı verir (sözlükleşmiş biçim `tarafından`, türev öneki `artış`,
  soru eki `mi`; bilinmeyen kelimede kelimenin kendisi). Lemma modeli `data/lemma.bin` (871 KB) UD BOUN,
  Kenet ve Penn eğitim ve geliştirme bölümlerinden, ağaç bankası başına alan uyarlamasıyla eğitildi
  (`ALAN=1 ESIK=2`, CC BY-SA 4.0, bkz. NOTICE); IMST eğitime girmedi. Ağaç bankalarının lemma uzlaşımı
  çeliştiği için (BOUN yalnız kendisiyle %96,3, üçüyle %94,6) bu ölçütte tavanın altında kalır.
- UD test bölümleri (LEMMA sütunu; `python3 kiyas/olc.py ud veri/ud/<ad>-test.conllu`):

  | Seçilen lemma doğru | BOUN | IMST (eğitimde yok) | Kenet | Penn |
  |---|---|---|---|---|
  | **kokek (lemma)** | **%93,93** | **%95,03** | **%92,61** | **%94,01** |
  | kokek (derin kök, TrMor modeli) | %92,13 | %93,58 | %89,40 | %88,28 |
  | akana-core 0.10 | %91,22 | %93,58 | %90,34 | %91,68 |
  | Zemberek 0.17.1 | %91,92 | %93,10 | %89,84 | %88,05 |

  Derin kök modeli UD'de Zemberek'le başa baş: fark lemma uzlaşımından (UD `tarafından`/`içinde`,
  derin kök `taraf`/`iç`). Lemma modeli TrMor'da %90,29'a düşer (orada uzlaşım derin kök).
  BOUN/Kenet/Penn için alan avantajı var; IMST bağımsız ağaç bankasıdır.
- Tavan: doğru kök adaylar arasında %97,01 (test); kalan fark çoğunlukla adlandırma uzlaşımı
  (Oflazer `uygulama`, `yönetici`; Zemberek `uygula`, `yönet`).
- Model yalnız kök doğruluğuyla eğitildi; aynı kökün okumaları arasında (`kısa` isim mi sıfat mı)
  seçim eğitilmedi.
- Kelime başına işlemci komutu (aday kipi): kokek ~74 bin, akana ~83 bin.
- Altın kök Oflazer'in adlandırmasıdır; Zemberek tabanlı bütün araçlar aynı farkı taşır.
- zemberek-python cümle kipinde metni kendisi böldüğü için token eşleşmesi tutmadı.

### Bütün araçlar, aynı cümleler

Sinirsel ve Python araçları yavaş olduğu için her veri setinin test bölümünden ilk 300 cümlede
ölçüldü; hızlı araçlar da aynı cümlelerde (`HEPSI_ORNEK=1 python3 kiyas/olc.py ...`). Seçilen
kök/lemma doğruluğu; UD'de lemma, TrMor'da Oflazer kökü (08.11.2026):

| Araç | BOUN | IMST | Kenet | Penn | UD toplam (10.101 token) | TrMor (2.334 token) |
|---|---|---|---|---|---|---|
| **kokek (lemma)** | **%94,40** | **%94,97** | **%92,41** | **%92,41** | **%93,57** | %91,35 |
| kokek (derin kök) | %91,73 | %92,72 | %88,68 | %88,38 | %90,42 | %96,40 |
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

- Eğitim avantajı: lemma modeli BOUN/Kenet/Penn eğitim ve geliştirme bölümlerini, derin kök modeli TrMor'u gördü.
  IMST lemma modelinin eğitiminde yok. Stanza ve Trankit IMST ile eğitilmiştir. VNLP TrMor ile
  eğitilmiştir; bölümü bizimkinden farklı olabileceği için TrMor sayısında sızıntı olabilir.
- Snowball kök kesicidir, lemma üretmez; bu ölçütte %55-58 (aramadaki kıyas için bkz. Tantivy).
- Cümlede token/sn (paralel koşu, kabaca): VNLP ~8, Stanza ~30, spaCy ~225, Trankit ~130.
- Kurulum notları: Trankit `transformers<4.40`, `huggingface_hub<0.26`, `numpy<2` ister, modeli
  `uonlp/trankit` yansısından alınır; VNLP AGPL, trnlp GPL (yalnız ölçüm, kod alınmadı).

## Bölütleme

`python3 kiyas/bolut_olc.py veri/ud/<ad>-test.conllu` (önce `cargo build --release --example bolut`):
UD test bölümlerinde kelime sınırı ve cümle sonu F1 (08.11.2026).

| F1 | BOUN kelime / cümle | IMST kelime / cümle | Kenet kelime / cümle | Penn kelime / cümle |
|---|---|---|---|---|
| **kokek** | %98,99 / %92,82 | %99,41 / %98,55 | %100 / %97,28 | %97,85 / %90,46 |
| Zemberek 0.17.1 | %98,94 / %90,82 | %99,32 / %97,04 | %100 / %97,10 | %97,95 / %90,42 |
| akana-core 0.10 | %98,38 / %89,51 | %97,07 / %96,01 | %100 / %97,10 | %97,14 / %88,23 |

Kısaltma listesi Zemberek'in TDK kısaltmalarından. Kurallar yazılırken UD test bölümlerindeki
rakamlı ve tireli tokenlara bakıldı (`Prudential-Bache`, `P&G`, `Corp.`, `Inc.`, `Co.` bu yüzden
kurala ve listeye girdi), yani kokek bu tabloda küçük bir avantaja sahip. Cümlesi noktalamasız
biten UD örneklerinde sınır kurtarılamadığı için duyarlılık her araçta sınırlı.

## Python

```bash
cd python && uvx maturin build --release -o ../target/wheels
```

API ve lisans ayrıntıları için bkz. `python/README.md`. Tekerlek PEP 561 tip bildirimlerini
(`__init__.pyi`, `py.typed`), türemiş sözcük türünü (`Analiz.son_tur`), özel sözlük yüklemeyi
(`Cozumleyici(sozluk=...)`, `sozluk_ekle`), klavye/ASCII hoşgörüsünü (`cozumle_ascii`, `esnek=True`)
ve tek GIL bırakma geçişli toplu metotları (`cozumle_toplu`, `metin_toplu`) içerir; karakter
konumları (`bas`, `son`) tek geçişli `cumle_parcalari` + `BaytKarakterImleci` ile `O(1)` ek bellekle
hesaplanır (`metin[k.bas:k.son] == k.metin`). Pakete gömülü `lemma.bin` ve `upos.bin` ağırlıkları
CC BY-SA 4.0 lisanslıdır (`NOTICE`).
TrMor kelime listesinde, tek çekirdek, Python'dan (`kiyas/python_hiz.py`):
tek kelime ~93 bin/sn (akana 0.9.1: 51 bin). Cümlede `metin()` için ölçüm `cargo run --release --example
hiz`: token başına ~63 bin işlemci komutu (bölütleme, kök ve lemma seçimi birlikte); akana `Disambiguator`
sakin makinede ~75 bin token/sn (hazır bölünmüş cümle, tek seçim).

## Tarayıcı ve Node.js (WASM)

```bash
./tools/wasm.sh
python3 -m http.server -d demo 8080
```

```js
import { yukle } from "./wasm/kokek.js";

const c = await yukle(undefined, { sozluk: "Trendyol [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]" });
console.log(c.metin("Ogrencilerimiz kitabini isikta okudu.", { esnek: true }));
console.log(c.kokler("Doğadan ilham alan bakanlık, 1923'te kuruldu."));
```

`kokek-wasm` (`wasm/`), `default-features = false` ile derlenerek UD modellerini dışarıda bırakır ve
`wasm-bindgen` kullanmadan düz C ABI ile sıfır bağımlılıklı ES modül sarmalayıcısı (`wasm/kokek.js`,
`wasm/kokek.d.ts`, `wasm/package.json` — %100 MIT OR Apache-2.0) sunar: `ayir(n)` ile ayrılan UTF-8
belleği `kokek_metin` / `kokek_metin_esnek` (tek geçişli cümle/parça bölütleme, bağlamsal `secim` ve
tüm `adaylar`), `kokek_cozumle` / `kokek_cozumle_ascii` (tek kelime aday dizisi) veya
`kokek_sozluk_ekle` (özel sözlük satırları) ile işler, JSON çıktısının uzunluğunu `sonuc_uzunluk()`
ile verir ve girdi belleğini `birak(ptr, len)` ile serbest bırakır.

## UPOS

`python3 kiyas/upos_olc.py veri/ud/<ad>-test.conllu` (önce `cargo build --release --examples` ve
`cd kiyas && cargo build --release`). Her ağaç bankasının test bölümünün ilk 300 cümlesi, noktalama
dahil bütün tokenlar, tek çekirdek (08.11.2026).

| Araç | BOUN | IMST | Kenet | Penn | Toplam (12.296 token) | Token/sn |
|---|---|---|---|---|---|---|
| **kokek** | **%89,72** | %89,68 | **%91,71** | **%92,55** | **%90,84** | ~55-68 bin |
| Stanza 1.15 | %87,09 | %92,51 | %85,47 | %85,73 | %87,56 | ~50-80 |
| Trankit 1.1 | %85,06 | **%94,67** | %82,97 | %83,06 | %86,18 | ~50-70 |
| VNLP 0.2.4 | %85,17 | %90,94 | %84,43 | %82,88 | %85,74 | ~5 |
| spaCy tr_core_news_md | %85,94 | %90,09 | %83,57 | %82,21 | %85,42 | ~230-310 |
| akana-core 0.10 | %78,65 | %81,10 | %83,00 | %78,54 | %80,28 | ~55-70 bin |
| Zemberek 0.17.1 | %79,02 | %80,25 | %82,46 | %76,43 | %79,60 | ~5-7 bin |

Tam test bölümünde kokek: BOUN %89,86, IMST %89,31, Kenet %91,63, Penn %93,33.

- **Eğitim avantajı belirleyici:** kokek BOUN, Kenet ve Penn'in eğitim/geliştirme bölümlerini gördü,
  IMST'yi görmedi. Stanza ve Trankit IMST modeli; spaCy'nin kaynağı BOUN; VNLP dört ağaç bankasının
  eğitim bölümlerinden eğitildi. Herkes kendi eğitim ağaç bankasında güçlü. kokek'in IMST satırı
  bağımsızdır; Stanza ve Trankit'te bağımsız satırlar BOUN, Kenet ve Penn'dir.
- Zemberek ve akana UD etiketi üretmiyor; satırları kendi türlerinden yaklaşık eşlemedir (SCONJ, SYM
  ve çoğu AUX hiç üretilmez), gerçek kaliteleri bu sayılardan yüksek olabilir.
- Trankit `posdep` bağımlılık ayrıştırmayı da yapar; hızı buna göre okunmalı.
- `cumle_tam`'in seçtiği okumanın türü UPOS altınıyla uyumu: BOUN %75,80 → %85,70, IMST %77,79 →
  %86,29, Kenet %77,83 → %88,62, Penn %77,55 → %88,32 (`cumle`'nin ilk okumasına karşı).
- Model `data/upos.bin` (874 KB, CC BY-SA 4.0): `ALAN=1 ESIK=3 CIKTI=data/upos.bin cargo run --release
  --example egit_upos -- <train,dev> <dev> 10`.
