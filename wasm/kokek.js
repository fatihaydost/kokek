/**
 * kokek WebAssembly ES module wrapper (zero dependencies, Browser + Node.js compatible).
 * Primary API is English (`Analyzer`, `load`, `analyze`, `analyzeText`, `root`, `stem`,
 * `searchRoots`, `searchStems`); all Turkish names (`Cozumleyici`, `yukle`, `cozumle`, `metin`,
 * `kok`, `govde`, `aramaKokleri`, `aramaGovdeleri`, `aramaTerimleri`, `kokler`) are 100%
 * backward-compatible aliases.
 * License: MIT OR Apache-2.0
 */

const kodlayici = new TextEncoder();
const cozucu = new TextDecoder();

const EK_GETTERS = {
  id: { get() { return this.kimlik; } },
  surface: { get() { return this.yuzey; } },
};

const ANALIZ_GETTERS = {
  segmentation: { get() { return this.bolutleme; } },
  root: { get() { return this.kok; } },
  stem: { get() { return this.govde; } },
  dictionaryForm: { get() { return this.lemma; } },
  pos: { get() { return this.tur; } },
  derivedPos: { get() { return this.son_tur; } },
  morphemes: { get() { return this.ekler; } },
};

const PARCA_GETTERS = {
  text: { get() { return this.metin; } },
  start: { get() { return this.bas; } },
  end: { get() { return this.son; } },
  kind: { get() { return this.tur; } },
  selection: { get() { return this.secim; } },
  candidates: { get() { return this.adaylar; } },
  fallbackRoot: { get() { return this.yedek_kok; } },
  fallbackRoots: { get() { return this.yedek_kokler; } },
};

const CUMLE_GETTERS = {
  text: { get() { return this.metin; } },
  start: { get() { return this.bas; } },
  end: { get() { return this.son; } },
  tokens: { get() { return this.parcalar; } },
};

const METIN_SONUCU_GETTERS = {
  sentences: { get() { return this.cumleler; } },
};

function analizSusle(a) {
  if (!a) return a;
  if (Array.isArray(a.ekler)) {
    for (const ek of a.ekler) {
      Object.defineProperties(ek, EK_GETTERS);
    }
  }
  return Object.defineProperties(a, ANALIZ_GETTERS);
}

function analizDizisiSusle(dizi) {
  if (Array.isArray(dizi)) {
    for (const a of dizi) analizSusle(a);
  }
  return dizi;
}

function metinSonucuSusle(sonuc) {
  if (!sonuc || !Array.isArray(sonuc.cumleler)) return sonuc;
  for (const cumle of sonuc.cumleler) {
    if (Array.isArray(cumle.parcalar)) {
      for (const parca of cumle.parcalar) {
        if (parca.secim) analizSusle(parca.secim);
        analizDizisiSusle(parca.adaylar);
        Object.defineProperties(parca, PARCA_GETTERS);
      }
    }
    Object.defineProperties(cumle, CUMLE_GETTERS);
  }
  return Object.defineProperties(sonuc, METIN_SONUCU_GETTERS);
}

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

function esnekMi(secenekler) {
  if (typeof secenekler === "boolean") return secenekler;
  return Boolean(secenekler && (secenekler.flexible || secenekler.esnek));
}

export class Analyzer {
  #ihrac;
  #kokSayisi;

  constructor(ihrac, kokSayisi) {
    if (!ihrac || typeof ihrac.kokek_metin !== "function") {
      throw new Error("Analyzer doğrudan new ile değil, await Analyzer.load() / Cozumleyici.yukle() ile oluşturulmalıdır.");
    }
    this.#ihrac = ihrac;
    this.#kokSayisi = kokSayisi;
  }

  static async load(source, options) {
    const ornek = await wasmOrnegiKur(source);
    const ihrac = ornek.exports;
    const kokSayisi = ihrac.kokek_hazirla ? ihrac.kokek_hazirla() : ihrac.hazirla();
    const coz = new Analyzer(ihrac, kokSayisi);
    const ozelSozluk = options && (options.dictionary ?? options.sozluk);
    if (typeof ozelSozluk === "string" && ozelSozluk.length > 0) {
      coz.addDictionary(ozelSozluk);
    }
    return coz;
  }

  static async yukle(kaynak, secenekler) {
    return Analyzer.load(kaynak, secenekler);
  }

  get rootCount() {
    return this.#kokSayisi;
  }

  get kokSayisi() {
    return this.#kokSayisi;
  }

  #utf8IleCagir(islev, girdi) {
    const dizge = String(girdi);
    const baytlar = kodlayici.encode(dizge);
    const uzunluk = baytlar.length;
    const ayir = this.#ihrac.kokek_ayir || this.#ihrac.ayir;
    const birak = this.#ihrac.kokek_birak || this.#ihrac.birak;

    const ptr = uzunluk > 0 ? ayir(uzunluk) : 0;
    try {
      if (uzunluk > 0) {
        new Uint8Array(this.#ihrac.memory.buffer, ptr, uzunluk).set(baytlar);
      }
      return islev(ptr, uzunluk);
    } finally {
      if (uzunluk > 0) {
        birak(ptr, uzunluk);
      }
    }
  }

  #jsonCagri(islev, girdi) {
    const sonucUzunluk = this.#ihrac.kokek_sonuc_uzunluk || this.#ihrac.sonuc_uzunluk;
    const sonucPtr = this.#utf8IleCagir(islev, girdi);
    const ciktiBayt = sonucUzunluk();
    const jsonMetni = cozucu.decode(new Uint8Array(this.#ihrac.memory.buffer, sonucPtr, ciktiBayt));
    return JSON.parse(jsonMetni);
  }

  #tekTerimCagri(islev, kelime) {
    if (kelime === null || kelime === undefined) return null;
    const sonucUzunluk = this.#ihrac.kokek_sonuc_uzunluk || this.#ihrac.sonuc_uzunluk;
    const sonucPtr = this.#utf8IleCagir(islev, kelime) >>> 0;
    const ciktiBayt = sonucUzunluk() >>> 0;
    if (ciktiBayt === 0) return null;
    return cozucu.decode(new Uint8Array(this.#ihrac.memory.buffer, sonucPtr, ciktiBayt));
  }

  addDictionary(lines) {
    const eklenen = this.#utf8IleCagir(this.#ihrac.kokek_sozluk_ekle, lines) >>> 0;
    this.#kokSayisi = this.#ihrac.kokek_kok_sayisi
      ? this.#ihrac.kokek_kok_sayisi() >>> 0
      : this.#kokSayisi + eklenen;
    return eklenen;
  }

  sozlukEkle(satirlar) {
    return this.addDictionary(satirlar);
  }

  resetDictionary() {
    const sifirla = this.#ihrac.kokek_sozluk_sifirla || this.#ihrac.sozluk_sifirla;
    this.#kokSayisi = sifirla() >>> 0;
    return this.#kokSayisi;
  }

  sozlukSifirla() {
    return this.resetDictionary();
  }

  analyze(word) {
    return analizDizisiSusle(this.#jsonCagri(this.#ihrac.kokek_cozumle, word));
  }

  cozumle(kelime) {
    return this.analyze(kelime);
  }

  analyzeAscii(word) {
    return analizDizisiSusle(this.#jsonCagri(this.#ihrac.kokek_cozumle_ascii, word));
  }

  cozumleAscii(kelime) {
    return this.analyzeAscii(kelime);
  }

  analyzeBatch(words, options) {
    const esnek = esnekMi(options);
    const sonuc = [];
    for (const kelime of words) {
      sonuc.push(esnek ? this.analyzeAscii(kelime) : this.analyze(kelime));
    }
    return sonuc;
  }

  cozumleToplu(kelimeler, secenekler) {
    return this.analyzeBatch(kelimeler, secenekler);
  }

  analyzeText(input, options) {
    const islev = esnekMi(options)
      ? this.#ihrac.kokek_metin_esnek
      : this.#ihrac.kokek_metin;
    return metinSonucuSusle(this.#jsonCagri(islev, input));
  }

  metin(girdi, secenekler) {
    return this.analyzeText(girdi, secenekler);
  }

  metinCozumle(girdi, secenekler) {
    return this.analyzeText(girdi, secenekler);
  }

  analyzeTextBatch(texts, options) {
    const sonuc = [];
    for (const m of texts) {
      sonuc.push(this.analyzeText(m, options));
    }
    return sonuc;
  }

  metinToplu(metinler, secenekler) {
    return this.analyzeTextBatch(metinler, secenekler);
  }

  root(word, options) {
    const islev = esnekMi(options)
      ? this.#ihrac.kokek_kok_esnek || this.#ihrac.kok_esnek
      : this.#ihrac.kokek_kok || this.#ihrac.kok;
    return this.#tekTerimCagri(islev, word);
  }

  kok(kelime, secenekler) {
    return this.root(kelime, secenekler);
  }

  stem(word, options) {
    const islev = esnekMi(options)
      ? this.#ihrac.kokek_govde_esnek || this.#ihrac.govde_esnek
      : this.#ihrac.kokek_govde || this.#ihrac.govde;
    return this.#tekTerimCagri(islev, word);
  }

  govde(kelime, secenekler) {
    return this.stem(kelime, secenekler);
  }

  searchRoots(input, options) {
    const { cumleler } = this.analyzeText(input, options);
    const terimler = [];
    for (const cumle of cumleler) {
      for (const parca of cumle.parcalar) {
        if (parca.tur !== "kelime" && parca.tur !== "sayi") continue;
        terimler.push(
          parca.secim
            ? parca.secim.kok
            : parca.yedek_kok || yedekAramaGovdesi(parca.metin)
        );
      }
    }
    return terimler;
  }

  searchTerms(input, options) {
    return this.searchRoots(input, options);
  }

  aramaKokleri(girdi, secenekler) {
    return this.searchRoots(girdi, secenekler);
  }

  aramaTerimleri(girdi, secenekler) {
    return this.searchRoots(girdi, secenekler);
  }

  searchStems(input, options) {
    const { cumleler } = this.analyzeText(input, options);
    const terimler = [];
    for (const cumle of cumleler) {
      for (const parca of cumle.parcalar) {
        if (parca.tur !== "kelime" && parca.tur !== "sayi") continue;
        terimler.push(
          parca.secim
            ? parca.secim.govde
            : parca.yedek_kok || yedekAramaGovdesi(parca.metin)
        );
      }
    }
    return terimler;
  }

  aramaGovdeleri(girdi, secenekler) {
    return this.searchStems(girdi, secenekler);
  }

  roots(input, mode = "secimli", options) {
    let etkinKip = mode;
    let etkinSecenekler = options;
    if (typeof mode === "object" && mode !== null && !Array.isArray(mode)) {
      etkinSecenekler = mode;
      etkinKip = mode.mode ?? mode.kip ?? "secimli";
    }
    const secimliMi = etkinKip === "secimli" || etkinKip === "selective";
    const tumuMu = etkinKip === "tum_kokler" || etkinKip === "all_roots";
    if (!secimliMi && !tumuMu) {
      throw new RangeError(
        `Geçersiz arama kipi: "${etkinKip}". "selective"/"secimli" veya "all_roots"/"tum_kokler" bekleniyor.`
      );
    }
    const { cumleler } = this.analyzeText(input, etkinSecenekler);
    const kume = new Set();
    for (const cumle of cumleler) {
      for (const parca of cumle.parcalar) {
        if (parca.tur !== "kelime" && parca.tur !== "sayi") continue;
        if (secimliMi) {
          kume.add(
            parca.secim
              ? parca.secim.kok
              : parca.yedek_kok || yedekAramaGovdesi(parca.metin)
          );
        } else if (parca.adaylar.length > 0) {
          for (const aday of parca.adaylar) {
            kume.add(aday.kok);
          }
        } else if (Array.isArray(parca.yedek_kokler) && parca.yedek_kokler.length > 0) {
          for (const yedek of parca.yedek_kokler) {
            kume.add(yedek);
          }
        } else {
          kume.add(parca.yedek_kok || yedekAramaGovdesi(parca.metin));
        }
      }
    }
    return [...kume];
  }

  kokler(girdi, kip = "secimli", secenekler) {
    return this.roots(girdi, kip, secenekler);
  }

  stems(input, mode = "secimli", options) {
    let etkinKip = mode;
    let etkinSecenekler = options;
    if (typeof mode === "object" && mode !== null && !Array.isArray(mode)) {
      etkinSecenekler = mode;
      etkinKip = mode.mode ?? mode.kip ?? "secimli";
    }
    const secimliMi = etkinKip === "secimli" || etkinKip === "selective";
    const tumuMu =
      etkinKip === "tum_govdeler" ||
      etkinKip === "all_stems" ||
      etkinKip === "tum_kokler" ||
      etkinKip === "all_roots";
    if (!secimliMi && !tumuMu) {
      throw new RangeError(
        `Geçersiz gövde kipi: "${etkinKip}". "selective"/"secimli" veya "all_stems"/"tum_govdeler" bekleniyor.`
      );
    }
    const { cumleler } = this.analyzeText(input, etkinSecenekler);
    const kume = new Set();
    for (const cumle of cumleler) {
      for (const parca of cumle.parcalar) {
        if (parca.tur !== "kelime" && parca.tur !== "sayi") continue;
        if (secimliMi) {
          kume.add(
            parca.secim
              ? parca.secim.govde
              : parca.yedek_kok || yedekAramaGovdesi(parca.metin)
          );
        } else if (parca.adaylar.length > 0) {
          for (const aday of parca.adaylar) {
            kume.add(aday.govde);
          }
        } else if (Array.isArray(parca.yedek_kokler) && parca.yedek_kokler.length > 0) {
          for (const yedek of parca.yedek_kokler) {
            kume.add(yedek);
          }
        } else {
          kume.add(parca.yedek_kok || yedekAramaGovdesi(parca.metin));
        }
      }
    }
    return [...kume];
  }

  govdeler(girdi, kip = "secimli", secenekler) {
    return this.stems(girdi, kip, secenekler);
  }
}

export const Cozumleyici = Analyzer;

export async function load(source, options) {
  return Analyzer.load(source, options);
}

export const yukle = load;

export default Analyzer;
