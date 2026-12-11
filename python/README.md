# kokek (Python)

Rust tabanlı Türkçe morfolojik çözümleyici, `v0.5` metin normalleştirici, bağlamsal deasciifier, bağlamsal yazım denetimi, kesin Viterbi belirsizlik giderici, yapım-koruyan gövdeleyici ve tek geçişli bölütleyicinin PyO3 (`abi3`, Python ≥ 3.10, `#![forbid(unsafe_code)]`) bağlaması. PEP 561 uyumlu statik tip bildirimleri (`__init__.pyi` ve `py.typed`) tekerlek içine gömülüdür (`mypy --strict` temiz).

> **API İsimlendirme:** Birincil Python arayüzü uluslararası geliştirici standartlarına uygun İngilizce isimler (`Analyzer`, `Normalizer`, `NormalizedSentence`, `SpanEdit`, `SpellSuggestion`, `analyze_text`, `root`, `stem`, `search_roots_batch`, `search_stems_batch`, `deasciify`, `normalize`, `normalize_detailed`, `check_spelling`, `suggest_in_context`) kullanır; önceki sürümlerdeki tüm Türkçe sınıf, metot, özellik ve anahtar kelime argümanları (`Cozumleyici`, `Normallestirici`, `metin`, `kok`, `govde`, `turkcelestir`, `normallestir`, `yazim_kontrol`, `baglamli_oner`, `esnek=True` vb.) **%100 geriye dönük uyumlu takma ad** olarak korunur (`kokek.Cozumleyici is kokek.Analyzer`, `kokek.Normallestirici is kokek.Normalizer`).

## Kurulum

> **Not:** `kokek` Python paketi henüz PyPI'da yayınlanmamıştır (`pip install kokek` yayın sonrası için planlanmaktadır). Şimdilik doğrudan kaynaktan `maturin` ile kurulabilir:

```bash
# Geliştirme kurulumu (aktif sanal ortamda):
maturin develop --release --manifest-path python/Cargo.toml

# Tekerlek üretip kurmak için:
maturin build --release --manifest-path python/Cargo.toml -o target/wheels
pip install target/wheels/kokek-*.whl

# Planlanan (PyPI yayımı sonrası):
# pip install kokek
```

## Kullanım

### Morfolojik Çözümleme, Kök/Gövde ve Toplu Arama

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
# Gözlükçüler  göz     gözlükçü  gözlükçü  NOUN   göz+lük+çü+ler Adjective
# kulaklığımı  kulak   kulaklık  kulaklık  NOUN   kulak+lığ+ım+ı Noun
# onardı       onar    onar      onar      VERB   onar+dı        Verb
# .            None    None      None      PUNCT  None           None
# Ankara'ya    ankara  ankara    ankara    PROPN  ankara+ya      ProperNoun
# 1923'te      1923    1923      1923      NUM    1923+te        Numeral
# gittik       git     git       git       VERB   git+ti+k       Verb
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
a.add_dictionary("Solva [P:Prop]\nlogla [P:Verb]")

# Tek GIL bırakma geçişiyle toplu çözümleme ve BM25 kök / gövde dizileri:
word_cands = a.analyze_batch(["kitaplarımızdan", "kulaklığım", "1923'te"])
doc_sents = a.analyze_text_batch(["Doğadan ilham aldı.", "Cumhuriyet 1923'te kuruldu."])
bm25_roots = a.search_roots_batch(["Kulaklığını taktı.", "Dockerdan imaj indirdik."])
# -> [['kulak', 'tak'], ['docker', 'imaj', 'in']]   (derin kök; gövde için search_stems_batch)
bm25_stems = a.search_stems_batch(["Kulaklığını taktı.", "Dockerdan imaj indirdik."])
# -> [['kulaklık', 'tak'], ['docker', 'imaj', 'indir']]

kokek.fallback_root("Dockerdan")         # -> "docker"
a.analyze("evlerinde")                   # olası bütün morfolojik çözümlemeler
kokek.sentences("Dr. Ali geldi. Gitti.") # cümle dilimleri
kokek.tokenize("Ankara'ya gittik.")      # karakter konumlu parçalar

# Çift yönlü üretim, ek bağlama ve dil yardımcıları:
assert a.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"]) == ["kitaplarımızdan"]
assert a.attach("1923", "da") == "1923'te"
assert a.syllabify("kitaplarımızdan") == ["ki", "tap", "la", "rı", "mız", "dan"]
assert a.split_compound("zeytinyağından") == ["zeytin", "yağ"]
assert a.restore_diacritics("Ogrencilerimiz kitabini okudu.") == "Öğrencilerimiz kitabını okudu."
```

### `zeyrek` ve `TurkishStemmer` için tek satırlık geçiş (`kokek.compat`)

```python
from kokek.compat import zeyrek
from kokek.compat.turkish_stemmer import TurkishStemmer

z = zeyrek.MorphAnalyzer()
parses = z.analyze("Kitaplarımızdan okuduk.")
stemmer = TurkishStemmer()
assert stemmer.stem("kitaplarımızdan") == "kitap"
```

### v0.5 Metin Normalleştirme, Deasciifier ve Bağlamsal Yazım Denetimi

```python
import kokek
from kokek import Analyzer, Normalizer, NormalizedSentence, SpanEdit, SpellSuggestion

# Varsayılan gömülü KKN1 modeliyle (`Analyzer` özel sözlüğünü paylaşabilir; isteğe bağlı `model_path=...`):
a = Analyzer(dictionary="Solva [P:Prop]")
norm = Normalizer(analyzer=a)

# 1. Bağlamsal deasciifier ve şapka politikası ("preserve" | "restore" | "strip"):
assert norm.deasciify("iyi aksamlar") == "iyi akşamlar"
assert norm.deasciify("hikaye ruzgar", circumflex="restore") == "hikâye rüzgâr"
assert norm.deasciify("kâğıt", circumflex="strip") == "kağıt"

# 2. Yarı-Markov aralık örgülü cümle normalleştirme ve Unicode karakter dizinli SpanEdit:
assert norm.normalize("tabiki evde kaldım") == "tabii ki evde kaldım"
res: NormalizedSentence = norm.normalize_detailed("Şehirde 🚀 tabiki yardım sever")
for edit in res.edits:
    assert res_slice := "Şehirde 🚀 tabiki yardım sever"[edit.source_start:edit.source_end]
    assert res_slice == edit.source
assert [e.op for e in res.edits] == ["split", "merge"]

# 3. Tek kelime ve bağlamsal yazım denetimi (`SpellSuggestion`: word/kelime, distance/mesafe, score/puan):
assert norm.check_spelling("kitap") is True
assert norm.check_spelling("ktiap") is False
suggs: list[SpellSuggestion] = norm.suggest("ktiap", max_results=3)
assert suggs[0].word == suggs[0].kelime == "kitap"
assert suggs[0].score == suggs[0].puan
ctx = norm.suggest_in_context(["iyi", "aksamlar"], 1, max_results=3)
assert ctx[0].word == "akşamlar"

# 4. Modül düzeyinde Türkçe kolaylık işlevleri (paylaşılan varsayılan Normalizer üzerinden):
assert kokek.turkcelestir("iyi aksamlar") == "iyi akşamlar"
assert kokek.normallestir("tabiki evde kaldım") == "tabii ki evde kaldım"
assert kokek.yazim_kontrol("kitap") is True
assert kokek.baglamli_oner(["iyi", "aksamlar"], 1, 3)[0].kelime == "akşamlar"
```

> **`SpanEdit` dizinleme ve `op` büyük/küçük harf sözleşmesi:**
> - Python `SpanEdit.source_start` ve `SpanEdit.source_end` alanları **Unicode karakter dizinleridir** (`text[e.source_start:e.source_end] == e.source`; Rust/CLI/WASM ise UTF-8 bayt ofseti döndürür).
> - Python `SpanEdit.op` özelliği kanonik **`snake_case`** değerler döndürür: `"deascii"`, `"elongation"`, `"informal_verb"`, `"shorthand"`, `"typo"`, `"split"`, `"merge"`, `"proper_casing"`, `"apostrophe"`. Rust `serde`, `kokek-cli` JSON ve `kokek-wasm` JSON çıktıları ise PascalCase (`"Deascii"`, `"InformalVerb"`, `"ProperCasing"`, …) üretir; bu kanallar arası veri aktarımı için Python `SpanEdit(...)` kurucusu hem `snake_case` hem de PascalCase değerleri kabul edip kanonik `snake_case` biçimine normalleştirir.

### Temel Kavramlar

- **`root` vs. `stem`:**
  - `Token.root` / `a.root(word, flexible=False)`: en derin sözlük kökünü verir (`kulaklığım → kulak`, `okuyucular → oku`); yüksek duyarlılık isteyen geniş arama için uygundur.
  - `Token.stem` / `a.stem(word, flexible=False)`: tüm çekim eklerini soyarken son yapım ekini ve ünsüz geri sertleşmesini (`ğ → k`) korur (`kulaklığım → kulaklık`, `okuyucular → okuyucu`, `kitaplığımız → kitaplık`); türemiş anlamların karışmaması gereken yüksek kesinlikli BM25 araması için önerilir.
  - Tek terimli `a.root(...)` ve `a.stem(...)` metotları sözlük dışı kelimelerde yüksek kesinlikli `fallback_root` üretir (yalnız noktalama/adres/boşlukta `None`).
- **`search_roots` / `search_roots_batch` ve `search_stems` / `search_stems_batch`:** UD/UPOS katmanını çalıştırmadan doğrudan kesin Viterbi seçimi ve `fallback_root` ile kelime/sayı terimlerini **sırasını ve tekrar sıklığını (`TF`) koruyarak** döndürür.
- **`lemma` ve `upos`:** `Token.lemma` UD 2.18 tarzı sözlükleşmiş lemmayı, `Token.upos` ise evrensel sözcük türünü (`NOUN`, `VERB`, `ADJ`, `PROPN`, `NUM`, `PUNCT`…) verir.
- **`Analysis.pos` / `Analysis.derived_pos`:** Kökün sözlük türü ve yapım eklerinden sonraki türemiş sözcük türü İngilizce standart adlarla döndürülür (`önem+li` → `pos="Noun"`, `derived_pos="Adjective"`; Türkçe geriye dönük erişiciler `tur="Isim"`, `son_tur="Sifat"`).
- **`start`, `end`:** Python karakter dizinleri (`text[tok.start:tok.end] == tok.text`); tek geçişli bayt-karakter imleci ile `O(1)` ek bellekle hesaplanır.
- **İş parçacığı güvenliği:** Tüm çözümleme, normalleştirme ve toplu metotlar çalışma sırasında GIL'i bırakır; tek bir `Analyzer` / `Normalizer` nesnesi iş parçacıkları arasında güvenle paylaşılabilir.

## İngilizce ↔ Türkçe Takma Ad Tablosu

| Birincil İngilizce API | Türkçe Takma Ad (%100 Uyumlu) | Açıklama |
|---|---|---|
| `Analyzer(dictionary=...)` | `Cozumleyici(sozluk=...)` | Çözümleyici sınıfı (`Cozumleyici is Analyzer`) |
| `Normalizer(analyzer=..., model_path=...)` | `Normallestirici(...)` | Normalleştirici sınıfı (`Normallestirici is Normalizer`) |
| `Analysis`, `Token`, `Span`, `Suggestion` | `Analiz`, `Kelime`, `Parca`, `Oneri` | Morfolojik sonuç veri sınıfları |
| `NormalizedSentence`, `SpanEdit`, `SpellSuggestion` | — | `v0.5` normalleştirme ve yazım önerisi veri sınıfları |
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
| `n.deasciify(text, ...)` | `n.turkcelestir(...)` / `kokek.turkcelestir(...)` | `v0.5` bağlamsal Türkçe diyakritik onarımı |
| `n.normalize(text, ...)` | `n.normallestir(...)` / `kokek.normallestir(...)` | `v0.5` tam cümle normalleştirme |
| `n.normalize_detailed(text, ...)` | `n.normallestir_detayli(...)` | `NormalizedSentence` (metin + karakter konumlu `SpanEdit` listesi) |
| `n.check_spelling(word)` | `n.yazim_kontrol(word)` / `kokek.yazim_kontrol(word)` | `v0.5` yazım doğrulaması |
| `n.suggest(word, max_results=5)` | `n.oner(kelime, azami=5)` | `v0.5` dil modeli sıralamalı tek kelime yazım önerisi |
| `n.suggest_in_context(words, index, max_results=5)` | `n.baglamli_oner(...)` / `kokek.baglamli_oner(...)` | `v0.5` bağlam + dil modeli sıralamalı yazım önerisi |
| `tok.{text,start,end,kind,root,stem,analysis}` | `k.{metin,bas,son,tur,kok,govde,analiz}` | `Token` / `Kelime` alanları |
| `an.{root,stem,dictionary_form,pos,derived_pos,morphemes,segmentation}` | `an.{kok,govde,lemma,tur,son_tur,ekler,bolutleme}` | `Analysis` / `Analiz` alanları |
| `ss.{word,distance,score}` | `ss.{kelime,mesafe,puan}` | `SpellSuggestion` alanları |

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

- **v0.5 Normalleştirme, Deasciifier ve Yazım Denetimi (`crates/kokek-norm/data/norm.kkn1`, Run 3 `c3860fe5`):** Sentetik `typos_4000` bağlamlı yazım denetiminde Top-1 **`%89,22`** / Top-5 **`%95,45`** (`Zemberek 0.20.1`: `%55,75` / `%62,17`, `0.21.0`/master: `%55,95` / `%62,17`; farkın yaklaşık 30 puanı `TurkishSpellChecker`'ın hedeflemediği `diacritic` ve `edit2` kategorilerinden gelir). Temiz `TrMor2018 <DOC> b%10==9` metin korumada **`%99,52`** (`40.447 / 40.644`). Tek çekirdek `taskset -c 5` beş soğuk süreç medyanında `#Turki$hTweets` üzerinde normalleştirici **`18.522` `[17,9 bin–18,8 bin]` tok/sn** ve deasciifier **`82.784` `[80,5 bin–86,1 bin]` tok/sn** akış hızı verir (ayrıntılar için [docs/olcumler.md](https://github.com/fatihaydost/kokek/blob/main/docs/olcumler.md)).
- **v0.5 UD 2.18 Lemma ve UPOS (`crates/kokek-ud-data/data/lemma.kkm1`, `upos.kkm1`):** 2026-12-06 yeniden ölçümünde UD 2.18 test kümelerinde (`BOUN`, bağımsız `IMST`, `Kenet`, `Penn`) mikro lemma **`%93,90`** (`BOUN %93,98`, `IMST %95,18`, `Kenet %93,07`, `Penn %94,12`) ve mikro UPOS **`%91,49`** (`BOUN %89,66`, `IMST %89,72`, `Kenet %92,33`, `Penn %93,91`). Uçtan uca BOUN test değerlendirmesinde `kokek` UPOS (`%86,91` F1 / `%90,39` hizalı) `Stanza 1.15.0` (`%89,97` / `%93,47`) ile karşılaştırılmıştır.
- **Zemberek 0.20.1 bölütleme uyumu (`crates/kokek-core/data/lexicon.kkl1`):** `1.348.715` sayı dışı kelimede `0` eksik (`%100` geri kazanım) ve `302` fazla çözümleme (tamamı Zemberek'in `size() > 30` BFS budama izi; ayrıntılar [ADR-0006](https://github.com/fatihaydost/kokek/blob/main/docs/adr/0006-zemberek-0201-parity.md) ve [docs/olcumler.md](https://github.com/fatihaydost/kokek/blob/main/docs/olcumler.md)).
- **Tarihsel çekirdek ölçümü (v0.3, Kasım 2026; ayrıntı [docs/olcumler.md](https://github.com/fatihaydost/kokek/blob/main/docs/olcumler.md)):** `TrMor2018 <DOC>` sızıntısız belge bölmesinde derin kök **`%95,83`** (`UD zero-shot` `%92,99`; `akana-core 0.12` `%92,93`, `Zemberek 0.18.0` `%92,65`, `Zemberek 0.17.1` `%93,61`) ve tek çekirdek `taskset -c 5` beş bağımsız süreç medyanında **`346.628` `[321.921–362.446]` tok/sn** (`1,0 ms` yükleme, `17,5 MB` tepe RSS). Bu hız değerleri `v0.3` Rust çekirdek mimarisine aittir ve `v0.5.0` / PyO3 katmanı için yeniden koşulmamıştır.

## Lisans ve Gömülü Modeller

Bu Python paketi (`(MIT OR Apache-2.0) AND CC-BY-SA-4.0`) dağıtım arşivlerinde (`.whl` ve `.tar.gz`) `LICENSE-MIT`, `LICENSE-APACHE`, `LICENSE-CC-BY-SA-4.0` ve `NOTICE` dosyalarını birlikte taşır:

- **Kod:** `MIT` veya `Apache-2.0`.
- **Sözlük ve kısaltmalar (`crates/kokek-core/data/lexicon.kkl1`, `data/zemberek/*`):** Zemberek-NLP, `Apache-2.0`.
- **Bağlamsal Viterbi seçim modeli (`crates/kokek-core/data/secim.kkm1`):** `TrMor2018` belge eğitim kümesinden eğitilmiştir, `MIT`.
- **Normalleştirme, deasciifier ve imla modeli (`crates/kokek-norm/data/norm.kkn1`, `8,17 MB` ham / `6,87 MB` `gzip -9`):** `FineWeb-2` (`moganai/turkishfineweb2-cleaned`, `ODC-By 1.0`) ve `TrMor2018` (`MIT`) üzerinden eğitilmiş istatistiksel ağırlıklar; **ODC-By 1.0 §4.3 Üretilmiş Eser (Produced Work)** niteliğiyle `MIT OR Apache-2.0` lisansıyla dağıtılır.
- **Gömülü UD modelleri (`crates/kokek-ud-data/data/lemma.kkm1`, `crates/kokek-ud-data/data/upos.kkm1`):** Universal Dependencies `UD_Turkish-BOUN`, `UD_Turkish-Kenet` ve `UD_Turkish-Penn` ağaç bankalarından eğitilmiştir (`UD_Turkish-IMST`, `CC BY-NC-SA 4.0` lisansı nedeniyle eğitime dâhil edilmemiştir); bu ağırlıklar **CC BY-SA 4.0** koşullarıyla dağıtılır. Tam kaynak ve lisans bildirimleri için paket içindeki `NOTICE` dosyasına bakınız.
