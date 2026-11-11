# kokek (Python)

Rust tabanlı Türkçe morfolojik çözümleyici, bağlamsal belirsizlik giderici ve bölütleyicinin PyO3 (`abi3`, Python ≥ 3.10) bağlaması. PEP 561 uyumlu statik tip bildirimleri (`__init__.pyi` ve `py.typed`) tekerlek içine gömülüdür.

## Kurulum

```bash
maturin build --release --manifest-path python/Cargo.toml -o target/wheels
```

## Kullanım

```python
import kokek

c = kokek.Cozumleyici(sozluk="Trendyol [P:Prop]\nTogg [P:Prop]\nfintek")
metin = "Kitapları okuyamadım. Ankara'ya 1923'te gittik."
for cumle in c.metin(metin):
    for k in cumle:
        assert metin[k.bas:k.son] == k.metin
        print(
            k.metin,
            k.kok,
            k.lemma,
            k.upos,
            k.analiz.bolutleme if k.analiz else None,
            k.analiz.ekler if k.analiz else None,
            k.analiz.son_tur if k.analiz else None,
        )
# Kitapları   kitap   kitap   NOUN  kitap+lar+ı       [('A3pl', 'lar'), ('Acc', 'ı')]                   Isim
# okuyamadım  oku     oku     VERB  oku+yama+dı+m     [('Unable', 'yama'), ('Past', 'dı'), ('A1sg', 'm')] Fiil
# .           None    None    PUNCT None              None                                              None
# Ankara'ya   ankara  ankara  PROPN ankara+ya         [('Dat', 'ya')]                                   Ozel
# 1923'te     1923    1923    NUM   1923+te           [('Loc', 'te')]                                   Sayi
# gittik      git     git     VERB  git+ti+k          [('Past', 'ti'), ('A1pl', 'k')]                   Fiil
# .           None    None    PUNCT None              None                                              None

# Klavye / ASCII hoşgörülü (`esnek=True`) çözümleme:
esnek_cumleler = c.metin("Ogrencilerimiz kitabini isikta okudu.", esnek=True)
ascii_adaylar = c.cozumle_ascii("gonlumuzden")

# Çalışma zamanında özel sözlük satırı ekleme:
c.sozluk_ekle("Labra [P:Prop]\nlogla [P:Verb]")

# Tek GIL bırakma geçişiyle toplu çözümleme:
kelime_adaylari = c.cozumle_toplu(["kitaplarımızdan", "evlerinde", "1923'te"])
belge_sonuclari = c.metin_toplu(["Doğadan ilham aldı.", "Cumhuriyet 1923'te kuruldu."])

c.cozumle("evlerinde")                  # olası bütün çözümlemeler
kokek.cumleler("Dr. Ali geldi. Gitti.") # cümle dilimleri
kokek.parcalar("Ankara'ya gittik.")     # karakter konumlu parçalar
```

- `kok`: En derin sözlük kökü (Türkçe arama indeksleme için; çözülemeyen kelime ve noktalamada `None`).
- `lemma`: UD tarzı sözlükleşmiş biçim (`tarafından`, `artış`, `açıklama`, soru ekinde `mi`; bilinmeyen kelimede küçültülmüş gövde, noktalamada `None`).
- `upos`: UD evrensel sözcük türü (`NOUN`, `VERB`, `ADJ`, `PROPN`, `NUM`, `PUNCT`…).
- `Analiz.tur` / `Analiz.son_tur`: Kökün sözlük türü ve yapım eklerinden sonraki türemiş sözcük türü (`önem+li` → `tur="Isim"`, `son_tur="Sifat"`).
- `sozluk` / `sozluk_ekle` / `kok_sayisi`: Zemberek `.dict` biçiminde özel kökler (`"Trendyol [P:Prop]"`, `"Togg [P:Prop]"`, `"fintek"`, `"logla [P:Verb]"`) ekler ve güncel sözlük büyüklüğünü verir.
- `cozumle_ascii` / `esnek=True`: Türkçe harflerin ASCII karşılıklarıyla yazıldığı girdileri (`"isikta"`, `"kitabini"`) morfotaktik ses uyumu doğrulamasıyla çözümler.
- `bas`, `son`: Python karakter dizinleri (`metin[k.bas:k.son] == k.metin`); tek geçişli `cumle_parcalari` + `BaytKarakterImleci` ile `O(1)` ek bellekle hesaplanır.
- `cozumle_toplu` / `metin_toplu`: Girdi dizisini tek seferde alıp tüm topluluğu tek `py.detach` geçişinde işler; korpus ve çok iş parçacıklı iş yükleri için önerilir.
- Çalışma sırasında GIL bırakılır; tek bir `Cozumleyici` nesnesi iş parçacıkları arasında güvenle paylaşılabilir.

## Doğruluk Özeti

- **Derin kök ve tam çözümleme (`data/secim.bin`):** TrMor2018 belge bölmesinde (`<DOC>` `% 10 == 9`) kök **`%95,81`**, tam çözümleme **`%93,55`**; cümle bölmesinde kök **`%96,81`**, tam çözümleme **`%94,40`**.
- **UD Lemma (`data/lemma.bin`):** Ağırlıklı toplam **`%93,90`** / 4-küme ortalaması **`%94,08`** (BOUN `%93,91`, bağımsız IMST `%95,12`, Kenet `%93,15`, Penn `%94,13`).
- **UD UPOS (`data/upos.bin`):** Ağırlıklı toplam CoNLL-U **`%91,00`** / MWT yüzey **`%91,28`** (BOUN `%89,48`, bağımsız IMST `%88,66`, Kenet `%92,02`, Penn `%93,40`).

## Lisans ve Gömülü Modeller

- **Kod:** `MIT` veya `Apache-2.0`.
- **Sözlük ve kısaltmalar (`data/zemberek/*`):** Zemberek-NLP, `Apache-2.0`.
- **Derin kök seçim modeli (`data/secim.bin`, ~800 KB):** TrMor2018 eğitim kümesinden eğitilmiştir, `MIT`.
- **Gömülü UD modelleri (`data/lemma.bin` ~1,66 MB, `data/upos.bin` ~2,25 MB):** Universal Dependencies `UD_Turkish-BOUN`, `UD_Turkish-Kenet` ve `UD_Turkish-Penn` ağaç bankalarından eğitilmiştir (`UD_Turkish-IMST` eğitime dahil edilmemiştir); bu ağırlıklar **CC BY-SA 4.0** koşullarıyla dağıtılır. Tam kaynak ve lisans bildirimleri için depo kökündeki `NOTICE` dosyasına bakınız.
