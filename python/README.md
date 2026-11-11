# kokek (Python)

Rust tabanlı Türkçe morfolojik çözümleyici, bağlamsal belirsizlik giderici ve bölütleyicinin PyO3 (`abi3`, Python ≥ 3.10) bağlaması. PEP 561 uyumlu statik tip bildirimleri (`__init__.pyi` ve `py.typed`) tekerlek içine gömülüdür.

## Kurulum

```bash
cd python && uvx maturin build --release -o ../target/wheels
```

## Kullanım

```python
import kokek

c = kokek.Cozumleyici()
metin = "Kitapları okuyamadım. Ankara'ya 1923'te gittik."
for cumle in c.metin(metin):
    for k in cumle:
        assert metin[k.bas:k.son] == k.metin
        print(k.metin, k.kok, k.lemma, k.upos, k.analiz.bolutleme if k.analiz else None)

# Tek GIL bırakma geçişiyle toplu çözümleme:
kelime_adaylari = c.cozumle_toplu(["kitaplarımızdan", "evlerinde", "1923'te"])
belge_sonuclari = c.metin_toplu(["Doğadan ilham aldı.", "Cumhuriyet 1923'te kuruldu."])

c.cozumle("evlerinde")                  # olası bütün çözümlemeler
kokek.cumleler("Dr. Ali geldi. Gitti.") # cümle dilimleri
kokek.parcalar("Ankara'ya gittik.")     # karakter konumlu parçalar
```

- `kok`: En derin sözlük kökü (Türkçe arama indeksleme için; çözülemeyen kelime ve noktalamada `None`).
- `lemma`: UD tarzı sözlükleşmiş biçim (`tarafından`, `artış`, `mi`; bilinmeyen kelimede küçültülmüş gövde, noktalamada `None`).
- `upos`: UD evrensel sözcük türü (`NOUN`, `VERB`, `ADJ`, `PUNCT`…).
- `bas`, `son`: Python karakter dizinleri (`metin[k.bas:k.son] == k.metin`); `BaytKarakterImleci` ile tek geçişte ve `O(1)` ek bellekle hesaplanır.
- `cozumle_toplu` / `metin_toplu`: Girdi dizisini tek seferde alıp tüm topluluğu tek `py.detach` geçişinde işler; korpus ve çok iş parçacıklı iş yükleri için önerilir.
- Çalışma sırasında GIL bırakılır; tek bir `Cozumleyici` nesnesi iş parçacıkları arasında güvenle paylaşılabilir.

## Lisans ve Gömülü Modeller

- **Kod:** `MIT` veya `Apache-2.0`.
- **Sözlük ve kısaltmalar (`data/zemberek/*`):** Zemberek-NLP, `Apache-2.0`.
- **Derin kök seçim modeli (`data/secim.bin`):** TrMor2018 eğitim kümesinden eğitilmiştir, `MIT`.
- **Gömülü UD modelleri (`data/lemma.bin`, `data/upos.bin`):** Universal Dependencies `UD_Turkish-BOUN`, `UD_Turkish-Kenet` ve `UD_Turkish-Penn` ağaç bankalarından eğitilmiştir; bu ağırlıklar **CC BY-SA 4.0** koşullarıyla dağıtılır. Tam kaynak ve lisans bildirimleri için depo kökündeki `NOTICE` dosyasına bakınız.
