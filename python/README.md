# kokek (Python)

Rust tabanlı Türkçe morfolojik çözümleyici, kesin Viterbi belirsizlik giderici, yapım-koruyan gövdeleyici ve tek geçişli bölütleyicinin PyO3 (`abi3`, Python ≥ 3.10) bağlaması. PEP 561 uyumlu statik tip bildirimleri (`__init__.pyi` ve `py.typed`) tekerlek içine gömülüdür (`mypy --strict` temiz).

> **API İsimlendirme:** Birincil Python arayüzü uluslararası geliştirici standartlarına uygun İngilizce isimler (`Analyzer`, `analyze_text`, `root`, `stem`, `search_roots_batch`, `search_stems_batch`) kullanır; önceki sürümlerdeki tüm Türkçe sınıf, metot, özellik ve anahtar kelime argümanları (`Cozumleyici`, `metin`, `kok`, `govde`, `esnek=True` vb.) **%100 geriye dönük uyumlu takma ad** olarak korunur (`kokek.Cozumleyici is kokek.Analyzer`).

## Kurulum

```bash
maturin build --release --manifest-path python/Cargo.toml -o target/wheels
```

## Kullanım

```python
import kokek
from kokek import Analyzer

a = Analyzer(dictionary="Trendyol [P:Prop]\nTogg [P:Prop]\nfintek")
text = "Gözlükçüler kulaklığımı onardı. Ankara'ya 1923'te gittik."

for sent in a.analyze_text(text):
    for tok in sent:
        assert text[tok.start:tok.end] == tok.text
        print(
            tok.text,
            tok.root,
            tok.stem,
            tok.lemma,
            tok.upos,
            tok.analysis.segmentation if tok.analysis else None,
            tok.analysis.derived_pos if tok.analysis else None,
        )
# Gözlükçüler  gözlük  gözlükçü  gözlükçü  NOUN   gözlük+çü+ler  Sifat
# kulaklığımı  kulak   kulaklık  kulaklık  NOUN   kulak+lığ+ım+ı Isim
# onardı       onar    onar      onar      VERB   onar+dı        Fiil
# .            None    None      None      PUNCT  None           None
# Ankara'ya    ankara  ankara    ankara    PROPN  ankara+ya      Ozel
# 1923'te      1923    1923      1923      NUM    1923+te        Sayi
# gittik       git     git       git       VERB   git+ti+k       Fiil
# .            None    None      None      PUNCT  None           None

# Klavye / ASCII hoşgörülü (`flexible=True`) çözümleme:
flex_sents = a.analyze_text("Ogrencilerimiz kitabini isikta okudu.", flexible=True)
ascii_cands = a.analyze_ascii("gonlumuzden")

# Derin sözlük kökü (`root`) vs. yapım-koruyan gövde (`stem`):
assert a.root("kulakligim", flexible=True) == "kulak"
assert a.stem("kulakligim", flexible=True) == "kulaklık"
assert a.root("okuyucular") == "oku"
assert a.stem("okuyucular") == "okuyucu"

# Çalışma zamanında özel sözlük satırı ekleme:
a.add_dictionary("Labra [P:Prop]\nlogla [P:Verb]")

# Tek GIL bırakma geçişiyle toplu çözümleme ve BM25 kök / gövde dizileri:
word_cands = a.analyze_batch(["kitaplarımızdan", "kulaklığım", "1923'te"])
doc_sents = a.analyze_text_batch(["Doğadan ilham aldı.", "Cumhuriyet 1923'te kuruldu."])
bm25_roots = a.search_roots_batch(["Kulaklığını taktı.", "Dockerdan imaj indirdik."])
# -> [['kulak', 'tak'], ['docker', 'imaj', 'indir']]
bm25_stems = a.search_stems_batch(["Kulaklığını taktı.", "Dockerdan imaj indirdik."])
# -> [['kulaklık', 'tak'], ['docker', 'imaj', 'indir']]

kokek.fallback_root("Dockerdan")        # -> "docker"
a.analyze("evlerinde")                  # olası bütün morfolojik çözümlemeler
kokek.sentences("Dr. Ali geldi. Gitti.") # cümle dilimleri
kokek.tokenize("Ankara'ya gittik.")     # karakter konumlu parçalar
```

### Temel Kavramlar

- **`root` vs. `stem`:**
  - `Token.root` / `a.root(word, flexible=False)`: en derin sözlük kökünü verir (`kulaklığım → kulak`, `okuyucular → oku`); yüksek duyarlılık isteyen geniş arama için uygundur.
  - `Token.stem` / `a.stem(word, flexible=False)`: tüm çekim eklerini soyarken son yapım ekini ve ünsüz geri sertleşmesini (`ğ → k`) korur (`kulaklığım → kulaklık`, `okuyucular → okuyucu`, `kitaplığımız → kitaplık`); türemiş anlamların karışmaması gereken yüksek kesinlikli BM25 araması için önerilir.
  - Tek terimli `a.root(...)` ve `a.stem(...)` metotları sözlük dışı kelimelerde yüksek kesinlikli `fallback_root` üretir (yalnız noktalama/adres/boşlukta `None`).
- **`search_roots` / `search_roots_batch` ve `search_stems` / `search_stems_batch`:** UD/UPOS katmanını çalıştırmadan doğrudan kesin Viterbi seçimi ve `fallback_root` ile kelime/sayı terimlerini **sırasını ve tekrar sıklığını (`TF`) koruyarak** döndürür (toplu kipte ~196 bin, tekil `search_roots` kipinde ~159 bin token/sn tek çekirdek).
- **`lemma` ve `upos`:** `Token.lemma` UD 2.18 tarzı sözlükleşmiş lemmayı, `Token.upos` ise evrensel sözcük türünü (`NOUN`, `VERB`, `ADJ`, `PROPN`, `NUM`, `PUNCT`…) verir.
- **`Analysis.pos` / `Analysis.derived_pos`:** Kökün sözlük türü ve yapım eklerinden sonraki türemiş sözcük türü (`önem+li` → `pos="Isim"`, `derived_pos="Sifat"`).
- **`start`, `end`:** Python karakter dizinleri (`text[tok.start:tok.end] == tok.text`); tek geçişli bayt-karakter imleci ile `O(1)` ek bellekle hesaplanır.
- **İş parçacığı güvenliği:** Tüm çözümleme ve toplu metotlar çalışma sırasında GIL'i bırakır; tek bir `Analyzer` nesnesi iş parçacıkları arasında güvenle paylaşılabilir.

## İngilizce ↔ Türkçe Takma Ad Tablosu

| Birincil İngilizce API | Türkçe Takma Ad (%100 Uyumlu) | Açıklama |
|---|---|---|
| `Analyzer(dictionary=...)` | `Cozumleyici(sozluk=...)` | Çözümleyici sınıfı (`Cozumleyici is Analyzer`) |
| `Analysis`, `Token`, `Span` | `Analiz`, `Kelime`, `Parca` | Sonuç veri sınıfları |
| `tokenize(text)`, `sentences(text)` | `parcalar(metin)`, `cumleler(metin)` | Tek geçişli parça ve cümle bölütleme |
| `fallback_root(word)` | `yedek_arama_koku(kelime)` | Sözlük dışı (OOV) yüksek kesinlikli ek soyucu |
| `a.root_count`, `a.add_dictionary(...)` | `a.kok_sayisi`, `a.sozluk_ekle(...)` | Sözlük kök sayısı ve çalışma zamanı `.dict` ekleme |
| `a.analyze(w)`, `a.analyze_ascii(w)` | `a.cozumle(w)`, `a.cozumle_ascii(w)` | Tek kelime morfolojik aday listesi |
| `a.analyze_batch(words, flexible=...)` | `a.cozumle_toplu(kelimeler, esnek=...)` | GIL bırakan toplu kelime çözümleme |
| `a.analyze_text(text, flexible=...)` | `a.metin(metin, esnek=...)` | Cümle + parça + Viterbi seçim + UD lemma/UPOS |
| `a.analyze_text_batch(texts, flexible=...)` | `a.metin_toplu(metinler, esnek=...)` | GIL bırakan toplu metin çözümleme |
| `a.root(w, flexible=...)` | `a.kok(w, esnek=...)` | Tek terimli derin arama kökü (`None` noktalama için) |
| `a.stem(w, flexible=...)` | `a.govde(w, esnek=...)` | Tek terimli yapım-koruyan arama gövdesi |
| `a.search_roots(text, flexible=...)` | `a.arama_kokleri(metin, esnek=...)` | TF koruyan bağlamsal derin kök dizisi |
| `a.search_roots_batch(texts, flexible=...)` | `a.arama_kokleri_toplu(metinler, esnek=...)` | Toplu BM25 derin kök dizileme |
| `a.search_stems(text, flexible=...)` | `a.arama_govdeleri(metin, esnek=...)` | TF koruyan bağlamsal yapım-koruyan gövde dizisi |
| `a.search_stems_batch(texts, flexible=...)` | `a.arama_govdeleri_toplu(metinler, esnek=...)` | Toplu BM25 yapım-koruyan gövde dizileme |
| `tok.{text,start,end,kind,root,stem,analysis}` | `k.{metin,bas,son,tur,kok,govde,analiz}` | `Token` / `Kelime` alanları |
| `an.{root,stem,dictionary_form,pos,derived_pos,morphemes,segmentation}` | `an.{kok,govde,lemma,tur,son_tur,ekler,bolutleme}` | `Analysis` / `Analiz` alanları |

## Arama ve RAG Entegrasyonu (`bm25s`, `rank-bm25`, `SQLite FTS5`)

Hibrit RAG boru hatlarında yoğun (dense) vektör aramasının yanına Türkçe çekim eklerine ve ASCII klavye sorgularına dayanıklı seyrek (sparse/BM25) katman eklemek için `search_stems_batch` (yapım-koruyan gövde) veya `search_roots_batch` (derin kök) doğrudan kullanılabilir:

### `bm25s`

```python
import bm25s
from kokek import Analyzer

a = Analyzer()
index = bm25s.BM25()
index.index(a.search_stems_batch(docs))

results, scores = index.retrieve(
    a.search_stems_batch(["kulakligim gozlukculer", "docker isiktan"], flexible=True), k=5
)
```

### `rank-bm25`

```python
from rank_bm25 import BM25Okapi
from kokek import Analyzer

a = Analyzer()
bm25 = BM25Okapi(a.search_roots_batch(docs))
top_docs = bm25.get_top_n(
    a.search_roots("ogrencilerimiz kitabini", flexible=True), docs, n=3
)
```

### `SQLite FTS5` (Sıfır Dış Bağımlılık)

```python
import sqlite3
from kokek import Analyzer

a = Analyzer()
db = sqlite3.connect(":memory:")
db.execute("CREATE VIRTUAL TABLE docs USING fts5(raw, stems, tokenize='unicode61')")
db.executemany(
    "INSERT INTO docs(raw, stems) VALUES (?, ?)",
    [(d, " ".join(a.search_stems(d))) for d in docs],
)
query = " ".join(a.search_stems("kulakligim yeni gozluk", flexible=True))
hits = db.execute(
    "SELECT raw FROM docs WHERE stems MATCH ? ORDER BY bm25(docs)", (query,)
).fetchall()
```

## Doğruluk ve Hız Özeti

- **Derin kök ve tam çözümleme (`data/secim.bin`, kesin Viterbi):** `TrMor2018` sızıntısız belge bölmesinde (`<DOC>` `% 10 == 9`, `32.784` kelime) kök **`%95,87`** (açgözlü `%95,85`), LCS uyumlu tam morfolojik okuma **`%93,63`** (sıkı tam etiket zinciri **`%90,63`**); yeniden eğitilmiş cümle bölmesinde (`sent mod 10 = 9`, `37.720` kelime) kök **`%96,51`** (`%94,36` uyumlu tam / `%91,52` sıkı); alan-dışı `UD zero-shot` `%93,01`.
- **UD 2.18 Lemma (`data/lemma.bin`, `40.738` token):** Ağırlıklı toplam **`%93,90`** / 4-küme ortalaması **`%94,08`** (BOUN `%93,91`, bağımsız IMST **`%95,12`**, Kenet `%93,15`, Penn `%94,13`; ağaç bankası eşleşen alan-içi `Stanza 1.15.0` `%93,02`'nin `+0,88` puan, tek `imst` paketli `Stanza` `%89,54`'ün `+4,36` puan önünde).
- **UD 2.18 UPOS (`data/upos.bin`, `49.637` MWT yüzey tokenı):** Ağırlıklı toplam **`%91,36`** (BOUN `%89,80`, bağımsız IMST **`%90,09`**, Kenet `%91,86`, Penn `%93,57`). Her ağaç bankasının kendi UD 2.18 eğitim kümesiyle eğitilmiş eşleşen `Stanza 1.15.0` paketleri UPOS'ta **`%93,01`** ile `kokek`'in **`+1,65` puan önündedir** (`BOUN` `%93,09`, `IMST` `%93,15`, `Kenet` `%92,22`, `Penn` `%94,19`; tek `imst` paketiyle çalıştırıldığında `Stanza` `%87,91`).
- **Tek çekirdek hız protokolü (`i5-11400H` `taskset -c 5`):** 5 bağımsız süreç ($\ge 2{,}0$ sn/koşu) Rust çekirdek protokolünde `TrMor2018` (`460.669` token) cümle akışı **`166.970` `[164.760–167.455]` token/sn** (`cumle_acgozlu` **`178.485`** tok/sn, `67,3 MB` RSS; JIT ısınmış `Zemberek 0.18.0`: önbelleksiz `59.121` / önbellekli `72.845` tok/sn → **`2,82×` / `2,29×`**), tam UD 2.18 `cumle_tam` **`75.500` `[68.342–77.004]` token/sn** (`+esnek`: `68.738` tok/sn; 1-CPU `Stanza 1.15.0`: `406,5` tok/sn → **`185,7×`**, `Trankit 1.1`: `142,0` tok/sn → **`531,7×`**). GIL bırakan PyO3 sarmalayıcı tek koşu referansında (`TrMor2018 <DOC>`) `search_roots_batch` `195.744` tok/sn, `search_stems_batch` `196.077` tok/sn, `search_roots` `159.461` tok/sn, tam UD+UPOS `analyze_text` `94.497` tok/sn, tek kelime `analyze` `79.350` kel/sn (`106,8 ms` yükleme; `akana 0.11.0`: `57.015` kel/sn, `85.363` tok/sn, `60,4 ms`).

## Lisans ve Gömülü Modeller

- **Kod:** `MIT` veya `Apache-2.0`.
- **Sözlük ve kısaltmalar (`data/zemberek/*`):** Zemberek-NLP, `Apache-2.0`.
- **Bağlamsal Viterbi seçim modeli (`data/secim.bin`, ~1,99 MB):** `TrMor2018` belge eğitim kümesinden eğitilmiştir, `MIT`.
- **Gömülü UD modelleri (`data/lemma.bin` ~1,66 MB, `data/upos.bin` ~1,49 MB):** Universal Dependencies `UD_Turkish-BOUN`, `UD_Turkish-Kenet` ve `UD_Turkish-Penn` ağaç bankalarından eğitilmiştir (`UD_Turkish-IMST` eğitime dahil edilmemiştir); bu ağırlıklar **CC BY-SA 4.0** koşullarıyla dağıtılır. Tam kaynak ve lisans bildirimleri için depo kökündeki `NOTICE` dosyasına bakınız.
