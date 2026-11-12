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

# Tek GIL bırakma geçişiyle toplu çözümleme ve BM25 kök dizileri:
kelime_adaylari = c.cozumle_toplu(["kitaplarımızdan", "evlerinde", "1923'te"])
belge_sonuclari = c.metin_toplu(["Doğadan ilham aldı.", "Cumhuriyet 1923'te kuruldu."])
bm25_kokleri = c.arama_kokleri_toplu(["Kitap aldı, kitabı okudu.", "Dockerdan imaj indirdik."])
# -> [['kitap', 'al', 'kitap', 'oku'], ['docker', 'imaj', 'indir']]

c.kok("isiktan", esnek=True)            # -> "ışık" (noktalamada None)
kokek.yedek_arama_koku("Dockerdan")     # -> "docker"
c.cozumle("evlerinde")                  # olası bütün çözümlemeler
kokek.cumleler("Dr. Ali geldi. Gitti.") # cümle dilimleri
kokek.parcalar("Ankara'ya gittik.")     # karakter konumlu parçalar
```

- `kok`: `Kelime.kok` alanı en derin sözlük kökünü verir (çözülemeyen kelimede ve noktalamada `None`). `c.kok(kelime, esnek=False)` metodu ise tek terimli arama kancaları için sözlük dışı kelimede yüksek kesinlikli `yedek_arama_koku` üretir (yalnız noktalama/adres/boşlukta `None`).
- `arama_kokleri` / `arama_kokleri_toplu`: UD/UPOS katmanını çalıştırmadan doğrudan `cumle` / `cumle_esnek` ve `yedek_arama_koku` ile kelime/sayı köklerini **sırasını ve tekrar sıklığını (`TF`) koruyarak** döndürür; BM25 ve FTS indeksleme için en hızlı yoldur.
- `yedek_arama_koku`: Sözlük dışı teknik ve özel isimlerde kesme işaretini veya yüksek kesinlikli Türkçe çekim eki zincirlerini soyar (`"Dockerdan"` → `"docker"`, `"claude"` → `"claude"`).
- `lemma`: UD tarzı sözlükleşmiş biçim (`tarafından`, `artış`, `açıklama`, soru ekinde `mi`; bilinmeyen kelimede küçültülmüş gövde, noktalamada `None`).
- `upos`: UD evrensel sözcük türü (`NOUN`, `VERB`, `ADJ`, `PROPN`, `NUM`, `PUNCT`…).
- `Analiz.tur` / `Analiz.son_tur`: Kökün sözlük türü ve yapım eklerinden sonraki türemiş sözcük türü (`önem+li` → `tur="Isim"`, `son_tur="Sifat"`).
- `sozluk` / `sozluk_ekle` / `kok_sayisi`: Zemberek `.dict` biçiminde özel kökler (`"Trendyol [P:Prop]"`, `"Togg [P:Prop]"`, `"fintek"`, `"logla [P:Verb]"`) ekler ve güncel sözlük büyüklüğünü verir.
- `cozumle_ascii` / `esnek=True`: Türkçe harflerin ASCII karşılıklarıyla yazıldığı girdileri (`"isikta"`, `"kitabini"`) morfotaktik ses uyumu doğrulamasıyla çözümler.
- `bas`, `son`: Python karakter dizinleri (`metin[k.bas:k.son] == k.metin`); tek geçişli `cumle_parcalari` + `BaytKarakterImleci` ile `O(1)` ek bellekle hesaplanır.
- `cozumle_toplu` / `metin_toplu` / `arama_kokleri_toplu`: Girdi dizisini tek seferde alıp tüm topluluğu tek `py.detach` geçişinde işler; korpus ve çok iş parçacıklı iş yükleri için önerilir.
- Çalışma sırasında GIL bırakılır; tek bir `Cozumleyici` nesnesi iş parçacıkları arasında güvenle paylaşılabilir.

## Arama ve RAG Entegrasyonu (`bm25s`, `rank-bm25`, `SQLite FTS5`)

Hibrit RAG boru hatlarında yoğun (dense) vektör aramasının yanına Türkçe çekim eklerine ve ASCII klavye sorgularına dayanıklı seyrek (sparse/BM25) katman eklemek için `arama_kokleri_toplu` doğrudan kullanılabilir:

### `bm25s`

```python
import bm25s
import kokek

c = kokek.Cozumleyici()
indeks = bm25s.BM25()
indeks.index(c.arama_kokleri_toplu(belgeler))

sonuclar, puanlar = indeks.retrieve(
    c.arama_kokleri_toplu(["yeni gozluk", "docker isiktan"], esnek=True), k=5
)
```

### `rank-bm25`

```python
from rank_bm25 import BM25Okapi
import kokek

c = kokek.Cozumleyici()
bm25 = BM25Okapi(c.arama_kokleri_toplu(belgeler))
en_iyiler = bm25.get_top_n(
    c.arama_kokleri("ogrencilerimiz kitabini", esnek=True), belgeler, n=3
)
```

### `SQLite FTS5` (Sıfır Dış Bağımlılık)

```python
import sqlite3
import kokek

c = kokek.Cozumleyici()
vt = sqlite3.connect(":memory:")
vt.execute("CREATE VIRTUAL TABLE belgeler USING fts5(ozgun, kokler, tokenize='unicode61')")
vt.executemany(
    "INSERT INTO belgeler(ozgun, kokler) VALUES (?, ?)",
    [(b, " ".join(c.arama_kokleri(b))) for b in belgeler],
)
sorgu = " ".join(c.arama_kokleri("yeni gozluk isiktan", esnek=True))
eslesenler = vt.execute(
    "SELECT ozgun FROM belgeler WHERE kokler MATCH ? ORDER BY bm25(belgeler)", (sorgu,)
).fetchall()
```

## Doğruluk Özeti

- **Derin kök ve tam çözümleme (`data/secim.bin`):** TrMor2018 belge bölmesinde (`<DOC>` `% 10 == 9`) kök **`%95,81`**, tam çözümleme **`%93,55`**; cümle bölmesinde kök **`%96,81`**, tam çözümleme **`%94,40`**.
- **UD Lemma (`data/lemma.bin`):** Ağırlıklı toplam **`%93,90`** / 4-küme ortalaması **`%94,08`** (BOUN `%93,91`, bağımsız IMST `%95,12`, Kenet `%93,15`, Penn `%94,13`).
- **UD UPOS (`data/upos.bin`):** Ağırlıklı toplam CoNLL-U **`%91,00`** / MWT yüzey **`%91,28`** (BOUN `%89,48`, bağımsız IMST `%88,66`, Kenet `%92,02`, Penn `%93,40`).

## Lisans ve Gömülü Modeller

- **Kod:** `MIT` veya `Apache-2.0`.
- **Sözlük ve kısaltmalar (`data/zemberek/*`):** Zemberek-NLP, `Apache-2.0`.
- **Derin kök seçim modeli (`data/secim.bin`, ~800 KB):** TrMor2018 eğitim kümesinden eğitilmiştir, `MIT`.
- **Gömülü UD modelleri (`data/lemma.bin` ~1,66 MB, `data/upos.bin` ~2,25 MB):** Universal Dependencies `UD_Turkish-BOUN`, `UD_Turkish-Kenet` ve `UD_Turkish-Penn` ağaç bankalarından eğitilmiştir (`UD_Turkish-IMST` eğitime dahil edilmemiştir); bu ağırlıklar **CC BY-SA 4.0** koşullarıyla dağıtılır. Tam kaynak ve lisans bildirimleri için depo kökündeki `NOTICE` dosyasına bakınız.
