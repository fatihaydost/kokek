# kokek

Türkçe morfolojik çözümleyici, Rust. Kelimeyi köküne ve eklerine ayırır:

```
kitaplarımızdan → kitap+lar+ımız+dan   (A3pl, P1pl, Abl)
evlerinde       → ev+leri+nde · ev+ler+i+nde
```

Hedef: Zemberek ile uyumlu çıktı, tarayıcıda (WASM) sunucusuz çalışma, ölçülmüş doğruluk.

## Durum (0.4, prototip)

- Kapsam: isim çekimi (çoğul, iyelik, hâl), `-ki` (`evdeki`, `masanınki`, `dünkü`), zamirler
  (`bana`, `seninle`, `kendimde`, `birbirleri`), bileşik isim (`anasınıfında`, `baştaçları`),
  örtük çoğul (`akarları`), ek-fiil (`evdeydim`, `evdeymişçesine`, `kitaplarımızdandır`,
  `bendeyim`), fiil çekimi (çatı, olumsuzluk, zaman, kip, kişi: `okuyamadım`, `okutturdu`,
  `gidiyorum`, `yaparlardı`, `diyor`, `idim`, `değilim`). İsim-fiil, sıfat-fiil, ulaç, sıfat ve
  türetme yok; belirsizlik giderme yok.
- Sözlük: Zemberek'in varsayılan 6 sözlük dosyası (isim, özel isim, kısaltma, zamir).
- Kesme işareti (`Ankara'ya`, `’` dahil) gövde sınırında kabul edilir; şapkalı harf eke düşemez
  (`hâlâ` ≠ `hal+a`, Zemberek issue #111).
- Ölçüm (Zemberek 0.17.1'e karşı):
  - TrMorphTester'ın 163.112 kelimesinin **%100'ünde** kokek'in kapsam içi çözümleme kümesi
    Zemberek'inkiyle birebir aynı (fiil ve ek-fiil dahil 123.541 bölütleme; 0 fazla, 0 eksik).
  - Zamir aday kümesi (103.834 kelime, çoğu olumsuz örnek): %100 aynı.
  - Fiil çekimi: Zemberek üreticisiyle 300 kökten çıkan 2.165.127 kelime, 2.338.738 bölütleme:
    %100 aynı (0 fazla, 0 eksik).
  - Türetmesiz isim alt kümesi (12.871 satır): %100 birebir bölütleme, ~80 bin kelime/sn.

Bu ölçüm Zemberek uyumluluğudur, bağımsız doğruluk değildir: TrMorphTester'ın kendisi Zemberek'le
%98,7 birebir örtüşüyor. Zemberek'ten bilerek ayrıldığımız tek yer #111 (şapka). Zemberek'in tartışmalı bulunan ama
bugün de verdiği çözümlemeler korunur (#123: `arabalar` → `arap+a+lar`, ek-fiille).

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
```

## Lisans

Kod MIT veya Apache-2.0. Sözlük Zemberek-NLP'den, Apache-2.0 (`NOTICE`).
Ölçüm verisi (TrMorphTester, CC BY-SA 4.0) depoya girmez, betikle indirilir.
