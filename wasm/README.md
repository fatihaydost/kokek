# kokek-wasm

Türkçe morfolojik çözümleyici, üretici, dinamik ekleyici, yazım önericisi, tek geçişli bölütleyici, yapım-koruyan gövdeleyici ve kesin Viterbi belirsizlik giderici `kokek` kütüphanesinin sıfır bağımlılıklı WebAssembly ES modülü (`wasm-bindgen` kullanmaz, düz C ABI). Tarayıcıda ve Node.js (≥ 18) üzerinde dış çalışma zamanı bağımlılığı olmadan çalışır; statik tip bildirimleri (`kokek.d.ts`), tam-eşlik ikili (`kokek_wasm.wasm`: **3.638.252 bayt / ~3,47 MiB ham**, **`gzip -9`: 2.164.318 bayt / ~2,06 MiB**) ve hafif profil (`kokek_wasm_slim.wasm`: **2.192.607 bayt / ~2,09 MiB ham**, **`gzip -9`: 1.116.522 bayt / ~1,06 MiB**) paket içindedir.

> **API İsimlendirme:** Birincil JS/TS ve JSON arayüzü İngilizce isimler (`Analyzer`, `load`, `analyze`, `analyzeInformal`, `analyzeText`, `root`, `stem`, `searchRoots`, `searchStems`, `roots`, `stems`, `generate`, `attach`, `restoreDiacritics`, `syllabify`, `splitCompound`, `suggest`, `udFeats`) kullanır; tüm Türkçe metot, seçenek ve özellik erişicileri (`Cozumleyici`, `yukle`, `cozumle`, `cozumleGunluk`, `metin`, `kok`, `govde`, `aramaTerimleri`, `aramaGovdeleri`, `kokler`, `govdeler`, `uret`, `ekle`, `turkcelestir`, `hecele`, `bilesikAyir`, `oner`, `{ esnek: true }`, `{ gunluk: true }`) **%100 geriye dönük uyumlu takma ad** olarak korunur.

## Kurulum

### Node.js / Paket Yöneticisi

```bash
npm install kokek-wasm
```

Kaynaktan derlemek ve paket dosyalarını hazırlamak için depo kökünde:

```bash
./tools/wasm.sh
```

### Tarayıcı (Statik Sunucu veya Paketleyici)

`kokek.js` ve `kokek_wasm.wasm` dosyalarını aynı dizinden sunarak doğrudan ES modülü olarak içe aktarabilirsiniz:

```html
<script type="module">
  import { load } from "./kokek.js";

  const a = await load("./kokek_wasm.wasm");
  console.log(a.stems("Gözlükçüler kulaklığımı onardı."));
  // -> ["gözlükçü", "kulaklık", "onar"]
</script>
```

Node.js ortamında veya `import.meta.url` destekleyen paketleyicilerde `await load()` argümansız çağrıldığında paket içindeki `./kokek_wasm.wasm` ikilisini otomatik yükler. İsteğe bağlı olarak dosya yolu, `URL`, `Response`, `ArrayBuffer`, `Uint8Array` veya `WebAssembly.Module` da verilebilir.

## Kullanım

```js
import Analyzer, { load } from "kokek-wasm";

// 1. Yükleme ve başlangıç özel sözlüğü (isteğe bağlı)
const a = await load(undefined, {
  dictionary: "Docker [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]",
});

// 2. Cümle/parça bölütleme ve kesin Viterbi belirsizlik giderme
const res = a.analyzeText("Gözlükçüler kulaklığımı onardı, 1923'te kuruldu.");
for (const sent of res.sentences) {
  for (const tok of sent.tokens) {
    console.log(tok.text, tok.kind, tok.selection?.root, tok.selection?.stem, tok.selection?.segmentation);
  }
}

// 3. Klavye / ASCII hoşgörülü (`flexible: true`) çözümleme
const flexRes = a.analyzeText("Ogrencilerimiz kitabini isikta okudu.", { flexible: true });

// 4. Derin kök (`root` / `searchRoots`) vs. yapım-koruyan gövde (`stem` / `searchStems`)
console.log(a.root("kulakligim", { flexible: true })); // "kulak"
console.log(a.stem("kulakligim", { flexible: true })); // "kulaklık"
console.log(a.root("..."));                            // null

// BM25 motorları için terim sıklığı (TF) koruyan diziler:
console.log(a.searchRoots("Kulaklığını takıp kulaklarını kapattı."));
// -> ["kulak", "tak", "kulak", "kapa"]
console.log(a.searchStems("Kulaklığını takıp kulaklarını kapattı."));
// -> ["kulaklık", "tak", "kulak", "kapat"]

// 5. Etiketleme / filtre için tekilleştirilmiş kök ve gövde kümeleri (`roots`, `stems`)
console.log(a.roots("Ogrencilerimiz kitabini isikta okudu.", { flexible: true }));
// -> ["öğrenci", "kitap", "ışık", "oku"]
console.log(a.stems("Gözlükçüler okuyucuların notlarını inceledi."));
// -> ["gözlükçü", "okuyucu", "not", "incele"]

const allRoots = a.roots("Yüzü güldü, kazı alanında çalıştı.", { mode: "all_roots" });
const allStems = a.stems("Gözlükçüler çalıştı.", { mode: "all_stems" });

// 6. Tek kelime adayları ve çalışma zamanında özel sözlük
const cands = a.analyze("kulaklığım");
const asciiCands = a.analyzeAscii("gonlumuzden");

a.addDictionary("fintek\nlogla [P:Verb]");
console.log(a.analyze("logladık")[0].segmentation); // "logla+dı+k"
a.resetDictionary(); // varsayılan yerleşik sözlüğe döner
```

## Arama Motoru Entegrasyonları (MiniSearch, Orama, FlexSearch)

BM25 tabanlı arama motorları terim tekrar sıklığını (`TF`) kullandığı için belge ve sorgu bölütlemesinde `a.searchStems()` (yapım-koruyan gövde, yüksek kesinlik) veya `a.searchRoots()` (derin kök, yüksek duyarlılık), tek kelimelik terim işleme kancalarında ise JSON ayrıştırma yükü olmayan `a.stem()` / `a.root()` kullanılmalıdır.

### MiniSearch (Bağlamsal `tokenize` + ASCII Esnek Sorgu)

```js
import MiniSearch from "minisearch";
import { load } from "kokek-wasm";

const a = await load();
const miniSearch = new MiniSearch({
  fields: ["title", "body"],
  storeFields: ["title"],
  tokenize: (text) => a.searchStems(text),
  searchOptions: { tokenize: (query) => a.searchStems(query, { flexible: true }) },
});
miniSearch.addAll(documents);
const hits = miniSearch.search("kulakligim yeni gozluk");
```

### MiniSearch (Tek Terimli `processTerm` Kancası)

```js
// MiniSearch'ün kendi bölütleyicisini koruyup yalnız gövde/kök indirgeme eklemek için:
const miniSearch = new MiniSearch({
  fields: ["title", "body"],
  processTerm: (term) => a.stem(term),
  searchOptions: { processTerm: (term) => a.stem(term, { flexible: true }) },
});
```

### Orama

```js
import { create, insertMultiple, search } from "@orama/orama";
import { load } from "kokek-wasm";

const a = await load();
const db = await create({
  schema: { title: "string", body: "string" },
  components: {
    tokenizer: {
      language: "turkish",
      normalizationCache: new Map(),
      tokenize: (text) => a.searchStems(text, { flexible: true }),
    },
  },
});
await insertMultiple(db, documents);
const hits = await search(db, { term: "ogrencilerimiz kitabini" });
```

### FlexSearch

```js
import { Index } from "flexsearch";
import { load } from "kokek-wasm";

const a = await load();
const index = new Index({
  encode: (text) => a.searchRoots(text, { flexible: true }),
});
documents.forEach((d) => index.add(d.id, `${d.title} ${d.body}`));
const matchedIds = index.search("gonlumuzden docker");
```

## İngilizce ↔ Türkçe Takma Ad Tablosu

| Birincil İngilizce API | Türkçe Takma Ad (%100 Uyumlu) | Açıklama |
|---|---|---|
| `load(source?, { dictionary? })` | `yukle(kaynak?, { sozluk? })` | WASM ikilisini ve sözlüğü yükler |
| `Analyzer` / `Analyzer.load(...)` | `Cozumleyici` / `Cozumleyici.yukle(...)` | Çözümleyici sınıfı (`Cozumleyici === Analyzer`) |
| `a.rootCount` | `a.kokSayisi` | Güncel sözlük kök sayısı |
| `a.addDictionary(lines)` / `a.resetDictionary()` | `a.sozlukEkle(satirlar)` / `a.sozlukSifirla()` | Çalışma zamanı `.dict` sözlük yönetimi |
| `a.analyze(w, opts?)` / `a.analyzeAscii(w)` / `a.analyzeInformal(w)` | `a.cozumle(w, sec?)` / `a.cozumleAscii(w)` / `a.cozumleGunluk(w)` | Tek kelime morfolojik çözümleme adayları (`"strict"` / `"flexible"` / `"informal"`) |
| `a.analyzeBatch(words, opts?)` | `a.cozumleToplu(kelimeler, sec?)` | Toplu kelime çözümleme |
| `a.analyzeText(text, opts?)` | `a.metin(metin, sec?)` / `a.metinCozumle(...)` | Cümle/parça bölütleme + kesin Viterbi seçimi |
| `a.analyzeTextBatch(texts, opts?)` | `a.metinToplu(metinler, sec?)` | Toplu metin çözümleme |
| `a.root(w, opts?)` | `a.kok(w, sec?)` | JSON ayrıştırmasız ham UTF-8 tek-terim derin kök |
| `a.stem(w, opts?)` | `a.govde(w, sec?)` | JSON ayrıştırmasız ham UTF-8 tek-terim gövde |
| `a.searchRoots(text, opts?)` / `a.searchTerms(...)` | `a.aramaKokleri(...)` / `a.aramaTerimleri(...)` | TF koruyan BM25 derin kök dizisi |
| `a.searchStems(text, opts?)` | `a.aramaGovdeleri(metin, sec?)` | TF koruyan BM25 yapım-koruyan gövde dizisi |
| `a.roots(text, { mode?, analysisMode?, flexible?, informal? })` | `a.kokler(metin, { kip?, analysisMode?, esnek?, gunluk? })` | Tekilleştirilmiş (`Set`) kök dizisi (`"selective"` / `"all_roots"`) |
| `a.stems(text, { mode?, analysisMode?, flexible?, informal? })` | `a.govdeler(metin, { kip?, analysisMode?, esnek?, gunluk? })` | Tekilleştirilmiş (`Set`) gövde dizisi (`"selective"` / `"all_stems"`) |
| `a.generate(root, pos, morphemes)` | `a.uret(kok, tur, ekler)` | Çift yönlü morfolojik çekim/türetim üretimi |
| `a.attach(word, suffix, options?)` | `a.ekle(kelime, ek, secenekler?)` | Sayı/kısaltma/özel ad/ortak sözcük dinamik ekleyici |
| `a.restoreDiacritics(text)` | `a.turkcelestir(metin)` / `a.diyakritikOnar(metin)` | Bağlamsal Türkçe diyakritik onarımı |
| `a.syllabify(word, { strict? })` | `a.hecele(kelime, { kati? })` | Türkçe heceleme (esnek veya Zemberek-katı) |
| `a.splitCompound(word)` | `a.bilesikAyir(kelime)` | İki katmanlı bileşik sözcük ayrıştırma |
| `a.suggest(word, maxResults?)` | `a.oner(kelime, azami?)` | Ağırlıklı Damerau-Levenshtein + Q-klavye Türkçe yazım önerisi |

JSON çıktı nesnelerinde birincil alanlar İngilizce (`sentences`, `tokens`, `selection`, `candidates`, `fallbackRoot`, `fallbackRoots`, `segmentation`, `root`, `stem`, `dictionaryForm`, `pos`, `derivedPos`, `morphemes`, `id`, `surface`, `udFeats`, `udFeatsStr`) olup Türkçe geriye dönük özellik erişicileri (`cumleler`, `parcalar`, `secim`, `adaylar`, `yedek_kok`, `yedek_kokler`, `bolutleme`, `kok`, `govde`, `lemma`, `tur`, `son_tur`, `ekler`, `kimlik`, `yuzey`) aynı anda mevcuttur.

## Lisans

`MIT OR Apache-2.0`.

`kokek-wasm` derlemesi `default-features = false` ile üretilir; CC BY-SA 4.0 lisanslı UD ağırlıklarını (`lemma.kkm1`, `upos.kkm1`) içermez. İkiliye yalnızca `MIT OR Apache-2.0` lisanslı kaynak kodu, `Apache-2.0` lisanslı sıfır-kopyalı Zemberek-NLP sözlüğü (`lexicon.kkl1`) ve `MIT` lisanslı `i16` nicelemeli `TrMor2018` kesin Viterbi seçim modeli (`secim.kkm1`) gömülüdür. Ayrıntılı kaynak bildirimleri için paket içindeki `LICENSE-MIT`, `LICENSE-APACHE` ve `NOTICE` dosyalarına bakınız.
