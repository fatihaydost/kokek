# kokek (Python)

Rust tabanlı Türkçe morfolojik çözümleyici, `v0.5` metin normalleştirici, bağlamsal deasciifier, bağlamsal yazım denetimi, kesin Viterbi belirsizlik giderici, yapım-koruyan gövdeleyici ve tek geçişli bölütleyicinin PyO3 (`abi3`, Python ≥ 3.10, `#![forbid(unsafe_code)]`) bağlaması. PEP 561 uyumlu statik tip bildirimleri (`__init__.pyi` ve `py.typed`) tekerlek içine gömülüdür (`mypy --strict` temiz).

> **API İsimlendirme:** Birincil Python arayüzü uluslararası geliştirici standartlarına uygun İngilizce isimler (`Analyzer`, `Normalizer`, `NormalizedSentence`, `SpanEdit`, `SpellSuggestion`, `analyze_text`, `root`, `stem`, `search_roots_batch`, `search_stems_batch`, `deasciify`, `normalize`, `normalize_detailed`, `check_spelling`, `suggest_in_context`) kullanır; önceki sürümlerdeki tüm Türkçe sınıf, metot, özellik ve anahtar kelime argümanları (`Cozumleyici`, `Normallestirici`, `metin`, `kok`, `govde`, `turkcelestir`, `normallestir`, `yazim_kontrol`, `baglamli_oner`, `esnek=True` vb.) **%100 geriye dönük uyumlu takma ad** olarak korunur (`kokek.Cozumleyici is kokek.Analyzer`, `kokek.Normallestirici is kokek.Normalizer`).

## Kurulum

```bash
maturin build --release --manifest-path python/Cargo.toml -o target/wheels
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
# Gözlükçüler  gözlük  gözlükçü  gözlükçü  NOUN   gözlük+çü+ler  Noun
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
a.add_dictionary("Labra [P:Prop]\nlogla [P:Verb]")

# Tek GIL bırakma geçişiyle toplu çözümleme ve BM25 kök / gövde dizileri:
word_cands = a.analyze_batch(["kitaplarımızdan", "kulaklığım", "1923'te"])
doc_sents = a.analyze_text_batch(["Doğadan ilham aldı.", "Cumhuriyet 1923'te kuruldu."])
bm25_roots = a.search_roots_batch(["Kulaklığını taktı.", "Dockerdan imaj indirdik."])
# -> [['kulak', 'tak'], ['docker', 'imaj', 'indir']]
bm25_stems = a.search_stems_batch(["Kulaklığını taktı.", "Dockerdan imaj indirdik."])
# -> [['kulaklık', 'tak'], ['docker', 'imaj', 'indir']]

kokek.fallback_root("Dockerdan")         # -> "docker"
a.analyze("evlerinde")                   # olası bütün morfolojik çözümlemeler
kokek.sentences("Dr. Ali geldi. Gitti.") # cümle dilimleri
kokek.tokenize("Ankara'ya gittik.")      # karakter konumlu parçalar
```

### v0.5 Metin Normalleştirme, Deasciifier ve Bağlamsal Yazım Denetimi

```python
import kokek
from kokek import Analyzer, Normalizer, NormalizedSentence, SpanEdit, SpellSuggestion

# Varsayılan gömülü KKN1 modeliyle (`Analyzer` özel sözlüğünü paylaşabilir; isteğe bağlı `model_path=...`):
a = Analyzer(dictionary="Labra [P:Prop]")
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
- **`search_roots` / `search_roots_batch` ve `search_stems` / `search_stems_batch`:** UD/UPOS katmanını çalıştırmadan doğrudan kesin Viterbi seçimi ve `fallback_root` ile kelime/sayı terimlerini **sırasını ve tekrar sıklığını (`TF`) koruyarak** döndürür (toplu kipte ~196 bin, tekil `search_roots` kipinde ~159 bin token/sn tek çekirdek).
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

- **v0.5 Normalleştirme, Deasciifier ve Yazım Denetimi (`crates/kokek-norm/data/norm.kkn1`):** `typos_4000` bağlamlı yazım denetiminde Top-1 **`%89,22`** / Top-5 **`%95,45`** (`Zemberek 0.20.1`: `%55,75` / `%62,18`, `+33,47` puan), `TrMor2018 <DOC> b%10==9` resmî metin korumada **`%99,52`**, tek çekirdek `taskset -c 5` hızında normalleştirici **`18,5 bin` tok/sn** (`7,4×` Zemberek) ve deasciifier **`82,8 bin` tok/sn** (`5,4×` Zemberek).
- **Derin kök ve tam çözümleme (`crates/kokek-core/data/secim.kkm1`, kesin Viterbi):** `TrMor2018` sızıntısız belge bölmesinde (`<DOC>` `% 10 == 9`, `32.784` kelime) kök **`%95,87`** (açgözlü `%95,85`), LCS uyumlu tam morfolojik okuma **`%93,63`** (sıkı tam etiket zinciri **`%90,63`**); yeniden eğitilmiş cümle bölmesinde (`sent mod 10 = 9`, `37.720` kelime) kök **`%96,51`** (`%94,36` uyumlu tam / `%91,52` sıkı); alan-dışı `UD zero-shot` `%93,01`.
- **UD 2.18 Lemma (`crates/kokek-ud-data/data/lemma.kkm1`, `40.738` token):** Ağırlıklı toplam **`%93,90`** / 4-küme ortalaması **`%94,08`** (BOUN `%93,91`, bağımsız IMST **`%95,12`**, Kenet `%93,15`, Penn `%94,13`; ağaç bankası eşleşen alan-içi `Stanza 1.15.0` `%93,02`'nin `+0,88` puan, tek `imst` paketli `Stanza` `%89,54`'ün `+4,36` puan önünde).
- **UD 2.18 UPOS (`crates/kokek-ud-data/data/upos.kkm1`, `49.637` MWT yüzey tokenı):** Ağırlıklı toplam **`%91,36`** (BOUN `%89,80`, bağımsız IMST **`%90,09`**, Kenet `%91,86`, Penn `%93,57`). Her ağaç bankasının kendi UD 2.18 eğitim kümesiyle eğitilmiş eşleşen `Stanza 1.15.0` paketleri UPOS'ta **`%93,01`** ile `kokek`'in **`+1,65` puan önündedir** (`BOUN` `%93,09`, `IMST` `%93,15`, `Kenet` `%92,22`, `Penn` `%94,19`; tek `imst` paketiyle çalıştırıldığında `Stanza` `%87,91`).
- **Tek çekirdek hız protokolü (`i5-11400H` `taskset -c 5`):** 5 bağımsız süreç ($\ge 2{,}0$ sn/koşu) Rust çekirdek protokolünde `TrMor2018` (`460.669` token) cümle akışı **`166.970` `[164.760–167.455]` token/sn** (`cumle_acgozlu` **`178.485`** tok/sn; JIT ısınmış `Zemberek 0.18.0`: önbelleksiz `59.121` / önbellekli `72.845` tok/sn → **`2,82×` / `2,29×`**), tam UD 2.18 `cumle_tam` **`75.500` `[68.342–77.004]` token/sn** (`+esnek`: `68.738` tok/sn; 1-CPU `Stanza 1.15.0`: `406,5` tok/sn → **`185,7×`**, `Trankit 1.1`: `142,0` tok/sn → **`531,7×`**). GIL bırakan PyO3 sarmalayıcı tek koşu referansında (`TrMor2018 <DOC>`) `search_roots_batch` `195.744` tok/sn, `search_stems_batch` `196.077` tok/sn, `search_roots` `159.461` tok/sn, tam UD+UPOS `analyze_text` `94.497` tok/sn, tek kelime `analyze` `79.350` kel/sn.

## Lisans ve Gömülü Modeller

Bu Python paketi (`(MIT OR Apache-2.0) AND CC-BY-SA-4.0`) dağıtım arşivlerinde (`.whl` ve `.tar.gz`) `LICENSE-MIT`, `LICENSE-APACHE`, `LICENSE-CC-BY-SA-4.0` ve `NOTICE` dosyalarını birlikte taşır:

- **Kod:** `MIT` veya `Apache-2.0`.
- **Sözlük ve kısaltmalar (`crates/kokek-core/data/lexicon.kkl1`, `data/zemberek/*`):** Zemberek-NLP, `Apache-2.0`.
- **Bağlamsal Viterbi seçim modeli (`crates/kokek-core/data/secim.kkm1`):** `TrMor2018` belge eğitim kümesinden eğitilmiştir, `MIT`.
- **Normalleştirme, deasciifier ve imla modeli (`crates/kokek-norm/data/norm.kkn1`, `8,17 MB` ham / `6,87 MB` `gzip -9`):** `FineWeb-2` (`moganai/turkishfineweb2-cleaned`, `ODC-By 1.0`) ve `TrMor2018` (`MIT`) üzerinden eğitilmiş istatistiksel ağırlıklar; **ODC-By 1.0 §4.3 Üretilmiş Eser (Produced Work)** niteliğiyle `MIT OR Apache-2.0` lisansıyla dağıtılır.
- **Gömülü UD modelleri (`crates/kokek-ud-data/data/lemma.kkm1`, `crates/kokek-ud-data/data/upos.kkm1`):** Universal Dependencies `UD_Turkish-BOUN`, `UD_Turkish-Kenet` ve `UD_Turkish-Penn` ağaç bankalarından eğitilmiştir (`UD_Turkish-IMST`, `CC BY-NC-SA 3.0` lisansı nedeniyle eğitime dâhil edilmemiştir); bu ağırlıklar **CC BY-SA 4.0** koşullarıyla dağıtılır. Tam kaynak ve lisans bildirimleri için paket içindeki `NOTICE` dosyasına bakınız.
