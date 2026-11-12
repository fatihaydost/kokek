# kokek-wasm

Türkçe morfolojik çözümleyici, bölütleyici ve bağlamsal belirsizlik giderici `kokek` kütüphanesinin sıfır bağımlılıklı WebAssembly ES modülü. Tarayıcıda ve Node.js (≥ 18) üzerinde dış çalışma zamanı bağımlılığı olmadan çalışır; statik tip bildirimleri (`kokek.d.ts`) ve derlenmiş WASM ikilisi (`kokek_wasm.wasm`) paket içindedir.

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
  import { yukle } from "./kokek.js";

  const c = await yukle("./kokek_wasm.wasm");
  console.log(c.kokler("Kitaplarımızdan okuduk."));
</script>
```

Node.js ortamında veya `import.meta.url` destekleyen paketleyicilerde `await yukle()` argümansız çağrıldığında paket içindeki `./kokek_wasm.wasm` ikilisini otomatik yükler. İsteğe bağlı olarak dosya yolu, `URL`, `Response`, `ArrayBuffer`, `Uint8Array` veya `WebAssembly.Module` da verilebilir.

## Kullanım

```js
import Cozumleyici, { yukle } from "kokek-wasm";

// 1. Yükleme ve başlangıç özel sözlüğü (isteğe bağlı)
const c = await yukle(undefined, {
  sozluk: "Docker [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]",
});

// 2. Cümle/parça bölütleme ve bağlamsal belirsizlik giderme
const sonuc = c.metin("Doğadan ilham alan bakanlık, 1923'te kuruldu.");
for (const cumle of sonuc.cumleler) {
  for (const parca of cumle.parcalar) {
    console.log(parca.metin, parca.tur, parca.secim?.bolutleme);
  }
}

// 3. Klavye / ASCII hoşgörülü (`esnek: true`) çözümleme
const esnekSonuc = c.metin("Ogrencilerimiz kitabini isikta okudu.", { esnek: true });

// 4. Arama indeksi için tekilleştirilmiş kök çıkarma (`kokler`)
const secimli = c.kokler("Ogrencilerimiz kitabini isikta okudu.", { esnek: true });
// -> ["öğrenci", "kitap", "ışık", "oku"]

const tumKokler = c.kokler("Yüzü güldü, kazı alanında çalıştı.", {
  kip: "tum_kokler",
});
// Konumsal çağrı biçimi de desteklenir:
// c.kokler(girdi, "secimli", { esnek: true })

// 5. Tek kelime adayları ve çalışma zamanında özel sözlük
const adaylar = c.cozumle("kitaplarımızdan");
const asciiAdaylar = c.cozumleAscii("gonlumuzden");

c.sozlukEkle("fintek\nlogla [P:Verb]");
console.log(c.cozumle("logladık")[0].bolutleme); // "logla+dı+k"
c.sozlukSifirla(); // varsayılan yerleşik sözlüğe döner
```

## API Özeti

- `await yukle(kaynak?, { sozluk? })` / `await Cozumleyici.yukle(kaynak?, { sozluk? })`: WASM ikilisini, Zemberek tabanlı sözlüğü ve bağlamsal seçim modelini hazırlar.
- `c.metin(girdi, { esnek? })` / `c.metinToplu(metinler, { esnek? })`: Metni karakter konumlu (`bas`, `son`) cümle ve parçalara ayırır; her parça için seçilen okumayı (`secim`), olası tüm çözümlemeleri (`adaylar`) ve sözlük dışı kelimeler için yedek arama köklerini (`yedek_kok`, `yedek_kokler`) döndürür.
- `c.kokler(girdi, { kip?, esnek? })` / `c.kokler(girdi, kip?, { esnek? })`: Metindeki kelime ve sayı parçalarından tekilleştirilmiş arama köklerini çıkarır (`"secimli"` varsayılan bağlamsal tek kök + yüksek kesinlikli OOV ek soyma; `"tum_kokler"` tüm morfolojik ve OOV kök adayları).
- `c.cozumle(kelime)` / `c.cozumleAscii(kelime)` / `c.cozumleToplu(kelimeler, { esnek? })`: Tekil kelimelerin olası morfolojik çözümlemelerini (`bolutleme`, `kok`, `lemma`, `tur`, `son_tur`, `ekler`) döndürür.
- `c.sozlukEkle(satirlar)` / `c.sozlukSifirla()` / `c.kokSayisi`: Zemberek `.dict` biçiminde çalışma zamanı kökleri ekler, sıfırlar ve toplam kök sayısını verir.

## Lisans

`MIT OR Apache-2.0`.

`kokek-wasm` derlemesi `default-features = false` ile üretilir; CC BY-SA 4.0 lisanslı UD ağırlıklarını (`lemma.bin`, `upos.bin`) içermez. İkiliye yalnızca `MIT OR Apache-2.0` lisanslı kaynak kodu, `Apache-2.0` lisanslı Zemberek-NLP sözlük verisi ve `MIT` lisanslı TrMor2018 derin kök seçim modeli (`secim.bin`) gömülüdür. Ayrıntılı kaynak bildirimleri için paket içindeki `LICENSE-MIT`, `LICENSE-APACHE` ve `NOTICE` dosyalarına bakınız.
