/**
 * kokek WebAssembly ES modül sarmalayıcısı (sıfır bağımlılık, Tarayıcı + Node.js uyumlu).
 * Lisans: MIT OR Apache-2.0
 */

const kodlayici = new TextEncoder();
const cozucu = new TextDecoder();

function nodeOrtamiMi() {
  return typeof process !== "undefined" && Boolean(process.versions && process.versions.node);
}

function agAdresiMi(deger) {
  return /^(https?:|blob:|data:)/i.test(deger);
}

async function wasmOrnegiKur(kaynak) {
  if (kaynak instanceof WebAssembly.Module) {
    return WebAssembly.instantiate(kaynak, {});
  }

  if (kaynak instanceof ArrayBuffer || ArrayBuffer.isView(kaynak)) {
    const gorunum = ArrayBuffer.isView(kaynak)
      ? new Uint8Array(kaynak.buffer, kaynak.byteOffset, kaynak.byteLength)
      : kaynak;
    const sonuc = await WebAssembly.instantiate(gorunum, {});
    return sonuc.instance;
  }

  if (
    kaynak &&
    typeof kaynak === "object" &&
    (typeof kaynak.arrayBuffer === "function" || typeof kaynak.then === "function")
  ) {
    const cozulmus = typeof kaynak.then === "function" ? await kaynak : kaynak;
    if (cozulmus && typeof cozulmus.arrayBuffer === "function") {
      if ("ok" in cozulmus && !cozulmus.ok) {
        throw new Error(`kokek WASM yüklenemedi (HTTP ${cozulmus.status})`);
      }
      const tampon = await cozulmus.arrayBuffer();
      const { instance } = await WebAssembly.instantiate(tampon, {});
      return instance;
    }
  }

  if (kaynak === undefined || kaynak === null) {
    const paketIciUrl = new URL("./kokek_wasm.wasm", import.meta.url);
    if (nodeOrtamiMi() && paketIciUrl.protocol === "file:") {
      const { readFile } = await import("node:fs/promises");
      try {
        const baytlar = await readFile(paketIciUrl);
        const { instance } = await WebAssembly.instantiate(baytlar, {});
        return instance;
      } catch (ilkHata) {
        if (ilkHata && ilkHata.code === "ENOENT") {
          const demoUrl = new URL("../demo/kokek_wasm.wasm", import.meta.url);
          const baytlar = await readFile(demoUrl);
          const { instance } = await WebAssembly.instantiate(baytlar, {});
          return instance;
        }
        throw ilkHata;
      }
    }
    const yanit = await fetch(paketIciUrl);
    if (!yanit.ok) {
      throw new Error(`kokek WASM yüklenemedi (HTTP ${yanit.status})`);
    }
    const { instance } = await WebAssembly.instantiate(await yanit.arrayBuffer(), {});
    return instance;
  }

  if (kaynak instanceof URL) {
    if (nodeOrtamiMi() && kaynak.protocol === "file:") {
      const { readFile } = await import("node:fs/promises");
      const baytlar = await readFile(kaynak);
      const { instance } = await WebAssembly.instantiate(baytlar, {});
      return instance;
    }
    const yanit = await fetch(kaynak);
    if (!yanit.ok) {
      throw new Error(`kokek WASM yüklenemedi (HTTP ${yanit.status})`);
    }
    const { instance } = await WebAssembly.instantiate(await yanit.arrayBuffer(), {});
    return instance;
  }

  if (typeof kaynak === "string") {
    if (nodeOrtamiMi() && !agAdresiMi(kaynak)) {
      const { readFile } = await import("node:fs/promises");
      const hedef = kaynak.startsWith("file://") ? new URL(kaynak) : kaynak;
      const baytlar = await readFile(hedef);
      const { instance } = await WebAssembly.instantiate(baytlar, {});
      return instance;
    }
    const yanit = await fetch(kaynak);
    if (!yanit.ok) {
      throw new Error(`kokek WASM yüklenemedi (HTTP ${yanit.status})`);
    }
    const { instance } = await WebAssembly.instantiate(await yanit.arrayBuffer(), {});
    return instance;
  }

  throw new TypeError("Desteklenmeyen WASM kaynağı: yol, URL, Response, ArrayBuffer, Uint8Array veya WebAssembly.Module bekleniyor.");
}

function yedekAramaGovdesi(metin) {
  const kesmesiz = metin.replace(/['’].*$/, "");
  return (kesmesiz || metin)
    .toLocaleLowerCase("tr-TR")
    .replace(/â/g, "a")
    .replace(/î/g, "i")
    .replace(/û/g, "u");
}

export class Cozumleyici {
  #ihrac;
  #kokSayisi;

  constructor(ihrac, kokSayisi) {
    if (!ihrac || typeof ihrac.kokek_metin !== "function") {
      throw new Error("Cozumleyici doğrudan new ile değil, await Cozumleyici.yukle() ile oluşturulmalıdır.");
    }
    this.#ihrac = ihrac;
    this.#kokSayisi = kokSayisi;
  }

  static async yukle(kaynak) {
    const ornek = await wasmOrnegiKur(kaynak);
    const ihrac = ornek.exports;
    const kokSayisi = ihrac.kokek_hazirla ? ihrac.kokek_hazirla() : ihrac.hazirla();
    return new Cozumleyici(ihrac, kokSayisi);
  }

  get kokSayisi() {
    return this.#kokSayisi;
  }

  #jsonCagri(islev, girdi) {
    const dizge = String(girdi);
    const baytlar = kodlayici.encode(dizge);
    const uzunluk = baytlar.length;
    const ayir = this.#ihrac.kokek_ayir || this.#ihrac.ayir;
    const birak = this.#ihrac.kokek_birak || this.#ihrac.birak;
    const sonucUzunluk = this.#ihrac.kokek_sonuc_uzunluk || this.#ihrac.sonuc_uzunluk;

    const ptr = uzunluk > 0 ? ayir(uzunluk) : 0;
    try {
      if (uzunluk > 0) {
        new Uint8Array(this.#ihrac.memory.buffer, ptr, uzunluk).set(baytlar);
      }
      const sonucPtr = islev(ptr, uzunluk);
      const ciktiBayt = sonucUzunluk();
      const jsonMetni = cozucu.decode(new Uint8Array(this.#ihrac.memory.buffer, sonucPtr, ciktiBayt));
      return JSON.parse(jsonMetni);
    } finally {
      if (uzunluk > 0) {
        birak(ptr, uzunluk);
      }
    }
  }

  cozumle(kelime) {
    return this.#jsonCagri(this.#ihrac.kokek_cozumle, kelime);
  }

  cozumleToplu(kelimeler) {
    const sonuc = [];
    for (const kelime of kelimeler) {
      sonuc.push(this.cozumle(kelime));
    }
    return sonuc;
  }

  metin(girdi) {
    return this.#jsonCagri(this.#ihrac.kokek_metin, girdi);
  }

  metinToplu(metinler) {
    const sonuc = [];
    for (const m of metinler) {
      sonuc.push(this.metin(m));
    }
    return sonuc;
  }

  kokler(girdi, kip = "secimli") {
    if (kip !== "secimli" && kip !== "tum_kokler") {
      throw new RangeError(`Geçersiz arama kipi: "${kip}". "secimli" veya "tum_kokler" bekleniyor.`);
    }
    const { cumleler } = this.metin(girdi);
    const kume = new Set();
    for (const cumle of cumleler) {
      for (const parca of cumle.parcalar) {
        if (parca.tur !== "kelime" && parca.tur !== "sayi") continue;
        if (kip === "secimli") {
          kume.add(parca.secim ? parca.secim.kok : yedekAramaGovdesi(parca.metin));
        } else if (parca.adaylar.length > 0) {
          for (const aday of parca.adaylar) {
            kume.add(aday.kok);
          }
        } else {
          kume.add(yedekAramaGovdesi(parca.metin));
        }
      }
    }
    return [...kume];
  }
}

export async function yukle(kaynak) {
  return Cozumleyici.yukle(kaynak);
}

export default Cozumleyici;
