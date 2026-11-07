# kokek

Türkçe morfolojik çözümleyici, Rust. Kelimeyi köküne ve eklerine ayırır:

```
kitaplarımızdan → kitap+lar+ımız+dan   (A3pl, P1pl, Abl)
evlerinde       → ev+leri+nde · ev+ler+i+nde
```

Hedef: Zemberek ile uyumlu çıktı, tarayıcıda (WASM) sunucusuz çalışma, ölçülmüş doğruluk.

## Durum (0.3, prototip)

- Kapsam: isim çekimi (çoğul, iyelik, hâl), `-ki` (`evdeki`, `masanınki`, `dünkü`), zamirler
  (`bana`, `seninle`, `kendimde`, `birbirleri`), bileşik isim (`anasınıfında`, `baştaçları`),
  örtük çoğul (`akarları`), ek-fiil (`evdeydim`, `evdeymişçesine`, `kitaplarımızdandır`,
  `bendeyim`). Fiil çekimi, sıfat ve türetme yok; belirsizlik giderme yok.
- Sözlük: Zemberek'in varsayılan 6 sözlük dosyası (isim, özel isim, kısaltma, zamir).
- Kesme işareti (`Ankara'ya`, `’` dahil) gövde sınırında kabul edilir; şapkalı harf eke düşemez
  (`hâlâ` ≠ `hal+a`, Zemberek issue #111).
- Ölçüm (Zemberek 0.17.1'e karşı):
  - TrMorphTester'ın 163.112 kelimesinin **%100'ünde** kokek'in kapsam içi çözümleme kümesi
    Zemberek'inkiyle birebir aynı (ek-fiil dahil 86.078 bölütleme; 0 fazla, 0 eksik).
  - Zamir aday kümesi (103.834 kelime, çoğu olumsuz örnek): %100 aynı.
  - Türetmesiz isim alt kümesi (12.871 satır): %100 birebir bölütleme, ~115 bin kelime/sn.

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
```

## Lisans

Kod MIT veya Apache-2.0. Sözlük Zemberek-NLP'den, Apache-2.0 (`NOTICE`).
Ölçüm verisi (TrMorphTester, CC BY-SA 4.0) depoya girmez, betikle indirilir.
