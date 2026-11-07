# kokek

Türkçe morfolojik çözümleyici, Rust. Kelimeyi köküne ve eklerine ayırır:

```
kitaplarımızdan → kitap+lar+ımız+dan   (A3pl, P1pl, Abl)
evlerinde       → ev+leri+nde · ev+ler+i+nde
```

Hedef: Zemberek ile uyumlu çıktı, tarayıcıda (WASM) sunucusuz çalışma, ölçülmüş doğruluk.

## Durum (0.1, prototip)

- Kapsam: isim çekimi (çoğul, iyelik, hâl). Ek-fiil, fiil çekimi, türetme ve belirsizlik giderme yok.
- Sözlük: Zemberek'in 7 sözlük dosyası, 83.578 isim, özel isim ve kısaltma kökü (okunuştan uyum: `ABD'ye`).
- Kesme işareti (`Ankara'ya`, `’` dahil) gövde sınırında kabul edilir; şapkalı harf eke düşemez (`hâlâ` ≠ `hal+a`).
- Ölçüm: TrMorphTester'ın Zemberek'in türetmesiz isim olarak çözdüğü 12.871 satırında
  birebir bölütleme **%99,8** (12.851), kapsam %99,9, ~100 bin kelime/sn (tek çekirdek, release).
  Kalan 20 satır çoğunlukla bileşik isim (`köpekbalığı`), henüz yok.

Bu ölçüm Zemberek uyumluluğudur, bağımsız doğruluk değildir: TrMorphTester'ın kendisi Zemberek'le
%98,7 birebir örtüşüyor.

## Kullanım

```rust
let c = kokek::Cozumleyici::new();
for a in c.cozumle("kitaplarımızdan") {
    println!("{}", a.bolutleme());
}
```

## Ölçüm

```bash
tools/altin-veri.sh                                   # veri/isim.tsv üretir (java, uv gerekir)
cargo run --release --example olc -- veri/isim.tsv
```

## Lisans

Kod MIT veya Apache-2.0. Sözlük Zemberek-NLP'den, Apache-2.0 (`NOTICE`).
Ölçüm verisi (TrMorphTester, CC BY-SA 4.0) depoya girmez, betikle indirilir.
