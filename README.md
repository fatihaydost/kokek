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
- Tarayıcı: `tools/wasm.sh` ile WASM (bağımlılıksız C ABI, ~980 KB, gzip ~300 KB), demo `demo/index.html`.
- Kapalı sınıflar: sayı (`ikisi`, `kırklanamayıverebilmem`), zarf, edat (`gibiydi`, `gibime`,
  `sonrasında`), soru eki (`mıydınız`, `mıdırlar`), bağlaç, ünlem, belirleyici, ikileme.
- Belirsizlik giderme: `Cozumleyici::cumle` cümledeki her kelimenin en olası okumasını (derin kök)
  seçer; `cumle_lemma` UD tarzı lemmayı.
- Yok: rakamla yazılmış sayılar (`1923'te`).

Ölçüm (kelime başına çözümleme kümesi, Zemberek 0.17.1'e karşı; `tools/altin-veri.sh`):

| Küme | Kelime | Bölütleme | Fazla | Eksik |
|---|---|---|---|---|
| TrMorphTester (HF) | 163.112 | 269.957 | 0 | 0 |
| Fiil çekimi (Zemberek üreticisi, 100 kök) | 757.193 | 1.020.261 | 0 | 0 |
| İsim/sıfat türetme (üretici, 1000 kök) | 207.004 | 231.154 | 0 | 0 |
| Fiilden türetme (üretici, 200 kök) | 166.391 | 255.575 | 0 | 0 |
| Kapalı sınıflar (sözlük kökü + ek kalıpları, `tools/kapali_aday.py`) | 88.515 | 11.350 | 0 | 7 (#111 şapka) |
| TrMor2018'in tekil kelimeleri (gerçek metin) | 77.409 | 110.467 | 18 | 6 |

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

Kod MIT veya Apache-2.0. Sözlük Zemberek-NLP'den, Apache-2.0 (`NOTICE`).
Ölçüm verisi (TrMorphTester, CC BY-SA 4.0) depoya girmez, betikle indirilir.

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
  soru eki `mi`; bilinmeyen kelimede kelimenin kendisi). Lemma modeli `data/lemma.bin` UD BOUN,
  Kenet ve Penn eğitim bölümlerinden eğitildi (CC BY-SA 4.0, bkz. NOTICE); IMST eğitime girmedi.
- UD test bölümleri (LEMMA sütunu; `python3 kiyas/olc.py ud veri/ud/<ad>-test.conllu`):

  | Seçilen lemma doğru | BOUN | IMST (eğitimde yok) | Kenet | Penn |
  |---|---|---|---|---|
  | **kokek (lemma)** | **%92,98** | **%94,36** | **%92,74** | **%94,12** |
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
