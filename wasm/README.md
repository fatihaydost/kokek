# kokek-wasm

Türkçe morfolojik çözümleyici, metin normalleştirici, bağlamsal deasciifier, bağlamsal yazım denetimi, çift yönlü üretici, dinamik ekleyici, tek geçişli bölütleyici, yapım-koruyan gövdeleyici ve kesin Viterbi belirsizlik giderici `kokek` kütüphanesinin (`0.5.0`) sıfır bağımlılıklı WebAssembly ES modülü (`wasm-bindgen` kullanmaz, düz C ABI). Tarayıcıda ve Node.js (≥ 18) üzerinde dış çalışma zamanı bağımlılığı olmadan çalışır; statik tip bildirimleri (`kokek.d.ts`), tam-eşlik ikili (`kokek_wasm.wasm`: **3.930.098 bayt / ~3,75 MiB ham**, **`gzip -9`: 2.288.426 bayt / ~2,18 MiB**, `0 B` gömülü normalizasyon ağırlığı), hafif profil (`kokek_wasm_slim.wasm`: **2.293.670 bayt / ~2,19 MiB ham**, **`gzip -9`: 1.158.555 bayt / ~1,10 MiB**, `< 2,3 MB`) ve tembel yüklenen `v0.5` normalleştirme modeli (`"./norm.kkn1"` alt yolu: **8.172.936 bayt / ~7,79 MiB ham**, **`gzip -9`: 6.869.288 bayt / ~6,55 MiB**) paket içindedir.

> **API İsimlendirme:** Birincil JS/TS ve JSON arayüzü İngilizce isimler (`Analyzer`, `load`, `analyze`, `analyzeInformal`, `analyzeText`, `root`, `stem`, `searchRoots`, `searchStems`, `roots`, `stems`, `generate`, `attach`, `restoreDiacritics`, `syllabify`, `splitCompound`, `suggest`, `udFeats`, `loadNormalizer`, `unloadNormalizer`, `isNormalizerLoaded`, `deasciify`, `normalize`, `normalizeDetailed`, `checkSpelling`, `suggestInContext`, `NormalizerError`) kullanır; tüm Türkçe metot, seçenek ve özellik erişicileri (`Cozumleyici`, `yukle`, `cozumle`, `cozumleGunluk`, `metin`, `kok`, `govde`, `aramaTerimleri`, `aramaGovdeleri`, `kokler`, `govdeler`, `uret`, `ekle`, `turkcelestir`, `hecele`, `bilesikAyir`, `oner`, `normallestiriciYukle`, `normallestiriciBirak`, `normallestiriciYukluMu`, `normallestir`, `normallestirDetayli`, `yazimDogruMu`, `baglamdaOner`, `{ esnek: true }`, `{ gunluk: true }`) **%100 geriye dönük uyumlu takma ad** olarak korunur.

## Kurulum

### Node.js / Kaynaktan Derleme

> **Not:** `kokek-wasm` henüz npm'de yayınlanmamıştır (`npm install kokek-wasm` yayın sonrası için planlanmaktadır). Şimdilik depo kökünden derlenip doğrudan `./wasm/kokek.js` üzerinden kullanılabilir:

```bash
./tools/wasm.sh
# Yerel tarayıcı vitrini için:
python3 -m http.server -d demo 8080
```

Bu betik `kokek_wasm.wasm`, `kokek_wasm_slim.wasm`, `norm.kkn1` ve lisans/`NOTICE` kopyalarını `wasm/` altında hazırlar. npm yayını sonrası:

```bash
# Planlanan (henüz npm'de yayınlanmadı):
# npm install kokek-wasm
```

### Tarayıcı (Statik Sunucu veya Paketleyici)

`kokek.js` ve `kokek_wasm.wasm` (ve normalleştirici kullanılacaksa `./norm.kkn1`) dosyalarını aynı dizinden sunarak doğrudan ES modülü olarak içe aktarabilirsiniz:

```html
<script type="module">
  import { load } from "./kokek.js";

  const a = await load("./kokek_wasm.wasm");
  console.log(a.stems("Gözlükçüler kulaklığımı onardı."));
  // -> ["gözlükçü", "kulaklık", "onar"]
</script>
```

Node.js ortamında veya `import.meta.url` destekleyen paketleyicilerde `await load()` argümansız çağrıldığında paket içindeki `./kokek_wasm.wasm` ikilisini otomatik yükler. İsteğe bağlı olarak dosya yolu, `URL`, `Response`, `ArrayBuffer`, `Uint8Array` veya `WebAssembly.Module` da verilebilir. Paket `"./norm.kkn1"` alt yolunu `package.json` `"exports"` alanında dışa aktarır.

## Kullanım

*(npm yayımı öncesi depo içinde `import { load, NormalizerError } from "./wasm/kokek.js";` kullanın.)*

```js
import Analyzer, { load, NormalizerError } from "kokek-wasm";

// 1. Yükleme ve başlangıç özel sözlüğü (isteğe bağlı)
const a = await load(undefined, {
  dictionary: "Docker [P:Prop]\nTogg [P:Prop]\nSolva [P:Prop]",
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

// 6. Tek kelime adayları, üretim, yardımcılar ve çalışma zamanında özel sözlük
const cands = a.analyze("kulaklığım");
const asciiCands = a.analyzeAscii("gonlumuzden");
console.log(a.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"])); // ["kitaplarımızdan"]
console.log(a.attach("1923", "da"));                               // "1923'te"
console.log(a.restoreDiacritics("Ogrencilerimiz kitabini okudu.")); // "Öğrencilerimiz kitabını okudu."
console.log(a.syllabify("kitaplarımızdan"));                       // ["ki", "tap", "la", "rı", "mız", "dan"]
console.log(a.splitCompound("zeytinyağından"));                    // ["zeytin", "yağ"]

a.addDictionary("fintek\nlogla [P:Verb]");
console.log(a.analyze("logladık")[0].segmentation); // "logla+dı+k"
a.resetDictionary(); // varsayılan yerleşik sözlüğe döner
```

## v0.5 Tembel Yüklü Normalleştirici, Deasciifier ve Bağlamsal Yazım Denetimi

Tam profil (`kokek_wasm.wasm`) normalizasyon ağırlıklarını gömmez (`0 B` ek yük); `a.loadNormalizer()` çağrılana kadar `./norm.kkn1` indirilmez. Model yüklendiğinde tek geçişli sıfır-ikinci-kopya (`kokek_norm_alloc` → `kokek_norm_load_owned`) aktarımıyla WASM doğrusal belleği (`a.memoryBytes`) **`13.041.664` bayt (`12,44 MiB`)** düzeyinde kalır (`< 40 MiB`). `kokek_wasm_slim.wasm` profilinde normalleştirici derleme dışında bırakılmıştır ve `loadNormalizer()` çağrısı `NormalizerError` (`code: "NORM_UNAVAILABLE_IN_SLIM"`) fırlatır.

```js
import { load, NormalizerError } from "kokek-wasm";

const a = await load();
console.log(a.isNormalizerLoaded()); // false

// 1. Tembel yükleme (argümansız: "./norm.kkn1"; isteğe bağlı URL / yol / Response / Uint8Array + onProgress)
await a.loadNormalizer(undefined, {
  onProgress: ({ loaded, total }) => {
    if (total) console.log(`${Math.round((loaded / total) * 100)}%`);
  },
});
console.log(a.isNormalizerLoaded()); // true
console.log(a.memoryBytes);          // 13041664 (~12.44 MiB)

// 2. Bağlamsal deasciifier ve şapka politikası ("preserve" | "restore" | "strip")
console.log(a.deasciify("iyi aksamlar"));                           // "iyi akşamlar"
console.log(a.deasciify("hikaye ruzgar", { circumflex: "restore" })); // "hikâye rüzgâr"

// 3. Yarı-Markov cümle normalleştirme ve ayrıntılı düzenleme listesi
console.log(a.normalize("tabiki evde kaldım"));                     // "tabii ki evde kaldım"
const detail = a.normalizeDetailed("Çok yardim sever bir insan.");
console.log(detail.text);  // "Çok yardımsever bir insan."
console.log(detail.edits); // [{ sourceStart: 5, sourceEnd: 17, source: "yardim sever", target: "yardımsever", op: "Merge" }]

// 4. Tek kelime ve bağlamsal yazım denetimi
console.log(a.checkSpelling("kitap"));                              // true
console.log(a.checkSpelling("ktiap"));                              // false
console.log(a.suggestInContext(["iyi", "aksamlar"], 1, 3));         // [{ word: "akşamlar", distance: ..., score: ... }]

// 5. Modeli bellekten bırakma (sonraki norm çağrıları NormalizerError("NORM_NOT_LOADED") fırlatır)
a.unloadNormalizer();
try {
  a.deasciify("test");
} catch (err) {
  if (err instanceof NormalizerError) console.log(err.code);        // "NORM_NOT_LOADED"
}
```

> **Önemli: ofset birimleri ve `op` büyük/küçük harf sözleşmesi:**
> - `analyzeText()` içindeki `Token.start` / `Token.end` ve `Sentence.start` / `Sentence.end` alanları **Unicode skaler değer (kod noktası)** dizinleridir; JS UTF-16 kod birimi dizini değildir. BMP içindeki Türkçe harfler (`çğİöşü`) JS `String.prototype.slice()` ile örtüşür, ancak `U+FFFF` üstü karakterler (ör. emoji) JS dizelerinde 2 UTF-16 birimi kapladığı için `Array.from(input).slice(tok.start, tok.end).join("")` ile dilimlenmelidir.
> - Buna karşılık `normalizeDetailed()` içindeki `SpanEdit.sourceStart` / `SpanEdit.sourceEnd` alanları **UTF-8 bayt ofsetleridir**. Çok baytlı Türkçe harfler veya emojiler içeren metinleri JS `String.prototype.slice()` ile değil `TextEncoder` / `TextDecoder` ile dilimleyin:
>   ```js
>   const enc = new TextEncoder();
>   const dec = new TextDecoder();
>   const rawBytes = enc.encode(input);
>   const srcSlice = dec.decode(rawBytes.subarray(edit.sourceStart, edit.sourceEnd));
>   // srcSlice === edit.source
>   ```
> - `SpanEdit.op` (ve Türkçe takma ad `SpanEdit.islem`), Rust `serde` ve `kokek-cli` JSON çıktılarıyla birebir aynı **PascalCase** değerlerini döndürür: `"Deascii"`, `"Elongation"`, `"InformalVerb"`, `"Shorthand"`, `"Typo"`, `"Split"`, `"Merge"`, `"ProperCasing"`, `"Apostrophe"`. *(Python `SpanEdit.op` ise kanonik `snake_case` kullanır.)*
> - `NormalizerError.code` değerleri: `"NORM_NOT_LOADED"` (model yüklenmeden çağrı), `"NORM_LOAD_FAILED"` (kayıp dosya, HTTP/ağ hatası, aşırı boyut > 16 MiB, bozuk CRC-32 veya şema uyuşmazlığı), `"NORM_UNAVAILABLE_IN_SLIM"` (slim profilde çağrı).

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
| `a.rootCount` / `a.memoryBytes` | `a.kokSayisi` | Güncel sözlük kök sayısı / WASM doğrusal bellek bayt uzunluğu |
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
| `a.restoreDiacritics(text)` | `a.turkcelestir(metin)` / `a.diyakritikOnar(metin)` | Çekirdek diyakritik onarımı (`kokek-core`, `norm.kkn1` gerektirmez) |
| `a.syllabify(word, { strict? })` | `a.hecele(kelime, { kati? })` | Türkçe heceleme (esnek veya Zemberek-katı) |
| `a.splitCompound(word)` | `a.bilesikAyir(kelime)` | İki katmanlı bileşik sözcük ayrıştırma |
| `a.suggest(word, maxResults?)` | `a.oner(kelime, azami?)` | Çekirdek ağırlıklı Damerau-Levenshtein + Q-klavye yazım önerisi |
| `a.loadNormalizer(source?, { onProgress? })` | `a.normallestiriciYukle(kaynak?, sec?)` | `v0.5` `KKN1` normalleştirme modelini (`./norm.kkn1`) tembel yükler |
| `a.unloadNormalizer()` / `a.isNormalizerLoaded()` | `a.normallestiriciBirak()` / `a.normallestiriciYukluMu()` | `KKN1` modelini bırakır / yüklü durumunu sorgular |
| `a.deasciify(text, opts?)` | — | `v0.5` `KKN1` bağlamsal deasciifier (`circumflex`, `preserveForeign`, `knownWordsOnly`) |
| `a.normalize(text, opts?)` | `a.normallestir(metin, sec?)` | `v0.5` yarı-Markov aralık örgülü cümle normalleştirme |
| `a.normalizeDetailed(text, opts?)` | `a.normallestirDetayli(metin, sec?)` | `NormalizedSentence` (`text`/`metin` + UTF-8 bayt konumlu `edits`/`duzenlemeler`) |
| `a.checkSpelling(word)` | `a.yazimDogruMu(kelime)` | `v0.5` `KKN1` destekli yazım doğrulaması |
| `a.suggestInContext(words, index, maxResults?)` | `a.baglamdaOner(kelimeler, konum, azami?)` | `v0.5` dil modeli + bağlam sıralamalı yazım önerileri (`SpellSuggestion[]`) |

JSON çıktı nesnelerinde birincil alanlar İngilizce (`sentences`, `tokens`, `selection`, `candidates`, `fallbackRoot`, `fallbackRoots`, `segmentation`, `root`, `stem`, `dictionaryForm`, `pos`, `derivedPos`, `morphemes`, `id`, `surface`, `udFeats`, `udFeatsStr`, `text`, `edits`, `sourceStart`, `sourceEnd`, `source`, `target`, `op`, `word`, `distance`, `score`) olup Türkçe geriye dönük özellik erişicileri (`cumleler`, `parcalar`, `secim`, `adaylar`, `yedek_kok`, `yedek_kokler`, `bolutleme`, `kok`, `govde`, `lemma`, `tur`, `son_tur`, `ekler`, `kimlik`, `yuzey`, `metin`, `duzenlemeler`, `kaynakBas`, `kaynakSon`, `kaynak`, `hedef`, `islem`, `kelime`, `mesafe`, `puan`) aynı anda mevcuttur.

## Lisans

`MIT OR Apache-2.0`.

`kokek-wasm` derlemesi `default-features = false` ile üretilir; CC BY-SA 4.0 lisanslı UD ağırlıklarını (`lemma.kkm1`, `upos.kkm1`) içermez. Paket içinde yalnızca aşağıdakiler yer alır:

- **Kaynak kodu ve JS/WASM sarmalayıcı (`wasm/src/*`, `kokek.js`, `kokek.d.ts`):** `MIT OR Apache-2.0`.
- **Sıfır kopyalı sözlük (`crates/kokek-core/data/lexicon.kkl1` / `lexicon_slim.kkl1`):** Zemberek-NLP, `Apache-2.0`.
- **Belirsizlik giderme modeli (`crates/kokek-core/data/secim.kkm1` / `secim_slim.kkm1`):** `TrMor2018`, `MIT`.
- **Tembel yüklenen normalleştirme modeli (`./norm.kkn1`, `8,17 MB` ham / `6,87 MB` `gzip -9`):** `FineWeb-2` (`moganai/turkishfineweb2-cleaned`, `ODC-By 1.0`) ve `TrMor2018` (`MIT`) üzerinden eğitilmiş istatistiksel ağırlıklar; **ODC-By 1.0 §4.3 Üretilmiş Eser (Produced Work)** niteliğiyle `MIT OR Apache-2.0` lisansıyla dağıtılır.

Ayrıntılı kaynak bildirimleri için paket içindeki `LICENSE-MIT`, `LICENSE-APACHE` ve `NOTICE` dosyalarına bakınız.
