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
- Yok: rakamla yazılmış sayılar (`1923'te`), belirsizlik giderme.

Ölçüm (kelime başına çözümleme kümesi, Zemberek 0.17.1'e karşı; `tools/altin-veri.sh`):

| Küme | Kelime | Bölütleme | Fazla | Eksik |
|---|---|---|---|---|
| TrMorphTester (HF) | 163.112 | 269.957 | 0 | 0 |
| Fiil çekimi (Zemberek üreticisi, 100 kök) | 757.193 | 1.020.261 | 0 | 0 |
| İsim/sıfat türetme (üretici, 1000 kök) | 207.004 | 231.154 | 0 | 0 |
| Fiilden türetme (üretici, 200 kök) | 166.391 | 255.575 | 0 | 0 |
| Kapalı sınıflar (sözlük kökü + ek kalıpları, `tools/kapali_aday.py`) | 88.515 | 11.350 | 0 | 18 (#111 şapka) |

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
