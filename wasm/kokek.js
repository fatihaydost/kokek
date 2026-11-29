/**
 * kokek WebAssembly ES module wrapper (zero dependencies, Browser + Node.js compatible).
 * Primary API is English (`Analyzer`, `load`, `analyze`, `analyzeInformal`, `analyzeText`,
 * `formatAnalysis`, `toConllu`, `root`, `stem`, `searchRoots`, `searchStems`, `generate`,
 * `attach`, `restoreDiacritics`, `syllabify`, `splitCompound`, `suggest`); all Turkish names
 * (`Cozumleyici`, `yukle`, `cozumle`, `cozumleGunluk`, `metin`, `kok`, `govde`, `aramaKokleri`,
 * `aramaGovdeleri`, `aramaTerimleri`, `kokler`, `uret`, `ekle`, `turkcelestir`, `hecele`,
 * `bilesikAyir`, `oner`) are 100% backward-compatible aliases.
 * License: MIT OR Apache-2.0
 */

const encoder = new TextEncoder();
const decoder = new TextDecoder();

const POS_EN_TO_TR = Object.freeze({
  Noun: "Isim",
  ProperNoun: "OzelIsim",
  Abbreviation: "Kisaltma",
  Pronoun: "Zamir",
  Verb: "Fiil",
  Adjective: "Sifat",
  Numeral: "Sayi",
  Adverb: "Zarf",
  Postposition: "Edat",
  Question: "Soru",
  Conjunction: "Baglac",
  Interjection: "Unlem",
  Determiner: "Belirleyici",
  Duplicator: "Ikileme",
});

const KIND_EN_TO_TR = Object.freeze({
  word: "kelime",
  number: "sayi",
  punctuation: "noktalama",
  address: "adres",
});

const MORPHEME_TR_GETTERS = {
  kimlik: { get() { return this.id; } },
  yuzey: { get() { return this.surface; } },
};

const ANALYSIS_TR_GETTERS = {
  bolutleme: { get() { return this.segmentation; } },
  kok: { get() { return this.root; } },
  govde: { get() { return this.stem; } },
  lemma: { get() { return this.dictionaryForm; } },
  tur: { get() { return POS_EN_TO_TR[this.pos] ?? this.pos; } },
  son_tur: { get() { return POS_EN_TO_TR[this.derivedPos] ?? this.derivedPos; } },
  ekler: { get() { return this.morphemes; } },
};

const TOKEN_TR_GETTERS = {
  metin: { get() { return this.text; } },
  bas: { get() { return this.start; } },
  son: { get() { return this.end; } },
  tur: { get() { return KIND_EN_TO_TR[this.kind] ?? this.kind; } },
  secim: { get() { return this.selection; } },
  adaylar: { get() { return this.candidates; } },
  yedek_kok: { get() { return this.fallbackRoot; } },
  yedek_kokler: { get() { return this.fallbackRoots; } },
};

const SENTENCE_TR_GETTERS = {
  metin: { get() { return this.text; } },
  bas: { get() { return this.start; } },
  son: { get() { return this.end; } },
  parcalar: { get() { return this.tokens; } },
};

const TEXT_RESULT_TR_GETTERS = {
  cumleler: { get() { return this.sentences; } },
};

const SUGGESTION_TR_GETTERS = {
  kelime: { get() { return this.word; } },
  mesafe: { get() { return this.distance; } },
};

function decorateSuggestion(s) {
  if (!s) return s;
  return Object.defineProperties(s, SUGGESTION_TR_GETTERS);
}

function decorateSuggestionList(list) {
  if (Array.isArray(list)) {
    for (const s of list) decorateSuggestion(s);
  }
  return list;
}

function decorateAnalysis(a) {
  if (!a) return a;
  if (Array.isArray(a.morphemes)) {
    for (const m of a.morphemes) {
      Object.defineProperties(m, MORPHEME_TR_GETTERS);
    }
  }
  return Object.defineProperties(a, ANALYSIS_TR_GETTERS);
}

function decorateAnalysisList(list) {
  if (Array.isArray(list)) {
    for (const a of list) decorateAnalysis(a);
  }
  return list;
}

function decorateTextResult(result) {
  if (!result || !Array.isArray(result.sentences)) return result;
  for (const sentence of result.sentences) {
    if (Array.isArray(sentence.tokens)) {
      for (const token of sentence.tokens) {
        if (token.selection) decorateAnalysis(token.selection);
        decorateAnalysisList(token.candidates);
        Object.defineProperties(token, TOKEN_TR_GETTERS);
      }
    }
    Object.defineProperties(sentence, SENTENCE_TR_GETTERS);
  }
  return Object.defineProperties(result, TEXT_RESULT_TR_GETTERS);
}

function isNodeEnv() {
  return typeof process !== "undefined" && Boolean(process.versions && process.versions.node);
}

function isNetworkUrl(value) {
  return /^(https?:|blob:|data:)/i.test(value);
}

async function instantiateWasm(source) {
  if (source instanceof WebAssembly.Module) {
    return WebAssembly.instantiate(source, {});
  }

  if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) {
    const view = ArrayBuffer.isView(source)
      ? new Uint8Array(source.buffer, source.byteOffset, source.byteLength)
      : source;
    const result = await WebAssembly.instantiate(view, {});
    return result.instance;
  }

  if (
    source &&
    typeof source === "object" &&
    (typeof source.arrayBuffer === "function" || typeof source.then === "function")
  ) {
    const resolved = typeof source.then === "function" ? await source : source;
    if (resolved && typeof resolved.arrayBuffer === "function") {
      if ("ok" in resolved && !resolved.ok) {
        throw new Error(`kokek WASM failed to load (HTTP ${resolved.status})`);
      }
      const buf = await resolved.arrayBuffer();
      const { instance } = await WebAssembly.instantiate(buf, {});
      return instance;
    }
  }

  if (source === undefined || source === null) {
    const pkgUrl = new URL("./kokek_wasm.wasm", import.meta.url);
    if (isNodeEnv() && pkgUrl.protocol === "file:") {
      const { readFile } = await import("node:fs/promises");
      try {
        const bytes = await readFile(pkgUrl);
        const { instance } = await WebAssembly.instantiate(bytes, {});
        return instance;
      } catch (firstErr) {
        if (firstErr && firstErr.code === "ENOENT") {
          const demoUrl = new URL("../demo/kokek_wasm.wasm", import.meta.url);
          const bytes = await readFile(demoUrl);
          const { instance } = await WebAssembly.instantiate(bytes, {});
          return instance;
        }
        throw firstErr;
      }
    }
    const response = await fetch(pkgUrl);
    if (!response.ok) {
      throw new Error(`kokek WASM failed to load (HTTP ${response.status})`);
    }
    const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), {});
    return instance;
  }

  if (source instanceof URL) {
    if (isNodeEnv() && source.protocol === "file:") {
      const { readFile } = await import("node:fs/promises");
      const bytes = await readFile(source);
      const { instance } = await WebAssembly.instantiate(bytes, {});
      return instance;
    }
    const response = await fetch(source);
    if (!response.ok) {
      throw new Error(`kokek WASM failed to load (HTTP ${response.status})`);
    }
    const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), {});
    return instance;
  }

  if (typeof source === "string") {
    if (isNodeEnv() && !isNetworkUrl(source)) {
      const { readFile } = await import("node:fs/promises");
      const target = source.startsWith("file://") ? new URL(source) : source;
      const bytes = await readFile(target);
      const { instance } = await WebAssembly.instantiate(bytes, {});
      return instance;
    }
    const response = await fetch(source);
    if (!response.ok) {
      throw new Error(`kokek WASM failed to load (HTTP ${response.status})`);
    }
    const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), {});
    return instance;
  }

  throw new TypeError(
    "Unsupported WASM source: expected path, URL, Response, ArrayBuffer, Uint8Array, or WebAssembly.Module."
  );
}

function fallbackSearchStem(text) {
  const stripped = text.replace(/['’].*$/, "");
  return (stripped || text)
    .toLocaleLowerCase("tr-TR")
    .replace(/â/g, "a")
    .replace(/î/g, "i")
    .replace(/û/g, "u");
}

const VALID_ANALYSIS_MODES = new Set(["strict", "flexible", "informal"]);

function resolveAnalysisMode(options, allowModeKey = true) {
  if (options === undefined || options === null) return "strict";
  if (typeof options === "boolean") return options ? "flexible" : "strict";
  if (typeof options !== "object" || Array.isArray(options)) {
    throw new RangeError(
      `Invalid analysis options: expected boolean or options object, got ${typeof options}.`
    );
  }

  const rawMode = allowModeKey ? options.mode : undefined;
  const rawAnalysisMode = options.analysisMode;

  if (rawMode !== undefined && !VALID_ANALYSIS_MODES.has(rawMode)) {
    throw new RangeError(
      `Invalid analysis mode: "${rawMode}". Expected "strict", "flexible", or "informal".`
    );
  }
  if (rawAnalysisMode !== undefined && !VALID_ANALYSIS_MODES.has(rawAnalysisMode)) {
    throw new RangeError(
      `Invalid analysisMode: "${rawAnalysisMode}". Expected "strict", "flexible", or "informal".`
    );
  }
  if (rawMode !== undefined && rawAnalysisMode !== undefined && rawMode !== rawAnalysisMode) {
    throw new RangeError(
      `Conflicting options: mode="${rawMode}" and analysisMode="${rawAnalysisMode}".`
    );
  }
  const explicitMode = rawMode ?? rawAnalysisMode;

  const hasFlex = options.flexible !== undefined;
  const hasEsnek = options.esnek !== undefined;
  if (hasFlex && hasEsnek && Boolean(options.flexible) !== Boolean(options.esnek)) {
    throw new RangeError("Conflicting options: 'flexible' and 'esnek' disagree.");
  }
  const flexVal = hasFlex ? Boolean(options.flexible) : hasEsnek ? Boolean(options.esnek) : undefined;

  const hasInf = options.informal !== undefined;
  const hasGunluk = options.gunluk !== undefined;
  if (hasInf && hasGunluk && Boolean(options.informal) !== Boolean(options.gunluk)) {
    throw new RangeError("Conflicting options: 'informal' and 'gunluk' disagree.");
  }
  const infVal = hasInf ? Boolean(options.informal) : hasGunluk ? Boolean(options.gunluk) : undefined;

  if (flexVal === true && infVal === true) {
    throw new RangeError("Conflicting options: 'flexible' and 'informal' cannot both be true.");
  }

  if (explicitMode !== undefined) {
    if (flexVal === true && explicitMode !== "flexible") {
      throw new RangeError(`Conflicting options: flexible=true cannot be combined with mode="${explicitMode}".`);
    }
    if (flexVal === false && explicitMode === "flexible") {
      throw new RangeError('Conflicting options: flexible=false cannot be combined with mode="flexible".');
    }
    if (infVal === true && explicitMode !== "informal") {
      throw new RangeError(`Conflicting options: informal=true cannot be combined with mode="${explicitMode}".`);
    }
    if (infVal === false && explicitMode === "informal") {
      throw new RangeError('Conflicting options: informal=false cannot be combined with mode="informal".');
    }
    return explicitMode;
  }

  if (infVal === true) return "informal";
  if (flexVal === true) return "flexible";
  return "strict";
}

function isStrictSyllabify(options) {
  if (typeof options === "boolean") return options;
  return Boolean(options && (options.strict || options.kati));
}

export class Analyzer {
  #exports;
  #rootCount;

  constructor(exports, rootCount) {
    if (
      !exports ||
      (typeof exports.kokek_analyze_text !== "function" &&
        typeof exports.kokek_metin !== "function")
    ) {
      throw new Error(
        "Analyzer must be constructed via await Analyzer.load() / Cozumleyici.yukle()."
      );
    }
    this.#exports = exports;
    this.#rootCount = rootCount;
  }

  static async load(source, options) {
    const instance = await instantiateWasm(source);
    const exports = instance.exports;
    const initFn = exports.kokek_init || exports.kokek_hazirla || exports.hazirla;
    const rootCount = initFn() >>> 0;
    const analyzer = new Analyzer(exports, rootCount);
    const customDict = options && (options.dictionary ?? options.sozluk);
    if (typeof customDict === "string" && customDict.length > 0) {
      analyzer.addDictionary(customDict);
    }
    return analyzer;
  }

  static async yukle(kaynak, secenekler) {
    return Analyzer.load(kaynak, secenekler);
  }

  get rootCount() {
    return this.#rootCount;
  }

  get kokSayisi() {
    return this.#rootCount;
  }

  #throwIfLastError() {
    const codeFn = this.#exports.kokek_last_error_code;
    if (typeof codeFn !== "function") return;
    const code = codeFn() >>> 0;
    if (code === 0) return;
    const ptr = this.#exports.kokek_last_error_ptr() >>> 0;
    const len = this.#exports.kokek_last_error_len() >>> 0;
    const message =
      len > 0
        ? decoder.decode(new Uint8Array(this.#exports.memory.buffer, ptr, len))
        : `kokek WASM error code ${code}`;
    throw new Error(message);
  }

  #withUtf8(fn, input) {
    const str = String(input);
    const bytes = encoder.encode(str);
    const len = bytes.length;
    const alloc = this.#exports.kokek_alloc || this.#exports.kokek_ayir || this.#exports.ayir;
    const free = this.#exports.kokek_free || this.#exports.kokek_birak || this.#exports.birak;

    const ptr = len > 0 ? alloc(len) >>> 0 : 0;
    if (len > 0 && ptr === 0) {
      this.#throwIfLastError();
      throw new RangeError(`kokek WASM allocation failed for ${len} bytes`);
    }
    try {
      if (len > 0) {
        new Uint8Array(this.#exports.memory.buffer, ptr, len).set(bytes);
      }
      return fn(ptr, len);
    } finally {
      if (len > 0) {
        free(ptr, len);
      }
    }
  }

  #resultLen() {
    const fn =
      this.#exports.kokek_result_len ||
      this.#exports.kokek_sonuc_uzunluk ||
      this.#exports.sonuc_uzunluk;
    return fn() >>> 0;
  }

  #jsonCall(fn, input) {
    const resultPtr = this.#withUtf8(fn, input) >>> 0;
    this.#throwIfLastError();
    const byteLen = this.#resultLen();
    const jsonText = decoder.decode(new Uint8Array(this.#exports.memory.buffer, resultPtr, byteLen));
    return JSON.parse(jsonText);
  }

  #rawStringCall(fn, input) {
    const resultPtr = this.#withUtf8(fn, input) >>> 0;
    this.#throwIfLastError();
    const byteLen = this.#resultLen();
    if (byteLen === 0) return "";
    return decoder.decode(new Uint8Array(this.#exports.memory.buffer, resultPtr, byteLen));
  }

  #singleTermCall(fn, word) {
    if (word === null || word === undefined) return null;
    const result = this.#rawStringCall(fn, word);
    return result.length === 0 ? null : result;
  }

  addDictionary(lines) {
    const fn = this.#exports.kokek_add_dictionary || this.#exports.kokek_sozluk_ekle;
    const added = this.#withUtf8(fn, lines) >>> 0;
    this.#throwIfLastError();
    const countFn = this.#exports.kokek_root_count || this.#exports.kokek_kok_sayisi;
    this.#rootCount = countFn ? countFn() >>> 0 : this.#rootCount + added;
    return added;
  }

  sozlukEkle(satirlar) {
    return this.addDictionary(satirlar);
  }

  resetDictionary() {
    const fn =
      this.#exports.kokek_reset_dictionary ||
      this.#exports.kokek_sozluk_sifirla ||
      this.#exports.sozluk_sifirla;
    this.#rootCount = fn() >>> 0;
    return this.#rootCount;
  }

  sozlukSifirla() {
    return this.resetDictionary();
  }

  analyze(word, options) {
    const mode = resolveAnalysisMode(options);
    if (mode === "flexible") return this.analyzeAscii(word);
    if (mode === "informal") return this.analyzeInformal(word);
    const fn = this.#exports.kokek_analyze || this.#exports.kokek_cozumle;
    return decorateAnalysisList(this.#jsonCall(fn, word));
  }

  cozumle(kelime, secenekler) {
    return this.analyze(kelime, secenekler);
  }

  analyzeAscii(word) {
    const fn = this.#exports.kokek_analyze_ascii || this.#exports.kokek_cozumle_ascii;
    return decorateAnalysisList(this.#jsonCall(fn, word));
  }

  cozumleAscii(kelime) {
    return this.analyzeAscii(kelime);
  }

  analyzeInformal(word) {
    return decorateAnalysisList(this.#jsonCall(this.#exports.kokek_analyze_informal, word));
  }

  cozumleGunluk(kelime) {
    return this.analyzeInformal(kelime);
  }

  analyzeBatch(words, options) {
    const mode = resolveAnalysisMode(options);
    const out = [];
    for (const word of words) {
      if (mode === "informal") out.push(this.analyzeInformal(word));
      else if (mode === "flexible") out.push(this.analyzeAscii(word));
      else out.push(this.analyze(word));
    }
    return out;
  }

  cozumleToplu(kelimeler, secenekler) {
    return this.analyzeBatch(kelimeler, secenekler);
  }

  analyzeText(input, options) {
    const mode = resolveAnalysisMode(options);
    const fn =
      mode === "informal"
        ? this.#exports.kokek_analyze_text_informal
        : mode === "flexible"
          ? this.#exports.kokek_analyze_text_flexible || this.#exports.kokek_metin_esnek
          : this.#exports.kokek_analyze_text || this.#exports.kokek_metin;
    return decorateTextResult(this.#jsonCall(fn, input));
  }

  metin(girdi, secenekler) {
    return this.analyzeText(girdi, secenekler);
  }

  metinCozumle(girdi, secenekler) {
    return this.analyzeText(girdi, secenekler);
  }

  analyzeTextBatch(texts, options) {
    const mode = resolveAnalysisMode(options);
    const modeOpt = { mode };
    const out = [];
    for (const text of texts) {
      out.push(this.analyzeText(text, modeOpt));
    }
    return out;
  }

  formatAnalysis(word, style = "zemberek", mode = "strict") {
    const activeStyle = style === undefined || style === null ? "zemberek" : String(style);
    const activeMode = mode === undefined || mode === null ? "strict" : String(mode);
    const payload = `${String(word)}\0${activeStyle}\0${activeMode}`;
    return this.#jsonCall(this.#exports.kokek_format_analysis, payload);
  }

  toConllu(text, mwt = "copula-and-ki", mode = "strict") {
    const activeMwt = mwt === undefined || mwt === null ? "copula-and-ki" : String(mwt);
    const activeMode = mode === undefined || mode === null ? "strict" : String(mode);
    const payload = `${String(text)}\0${activeMwt}\0${activeMode}`;
    return this.#rawStringCall(this.#exports.kokek_to_conllu, payload);
  }

  metinToplu(metinler, secenekler) {
    return this.analyzeTextBatch(metinler, secenekler);
  }

  root(word, options) {
    const mode = resolveAnalysisMode(options);
    const fn =
      mode === "informal"
        ? this.#exports.kokek_root_informal
        : mode === "flexible"
          ? this.#exports.kokek_root_flexible || this.#exports.kokek_kok_esnek || this.#exports.kok_esnek
          : this.#exports.kokek_root || this.#exports.kokek_kok || this.#exports.kok;
    return this.#singleTermCall(fn, word);
  }

  kok(kelime, secenekler) {
    return this.root(kelime, secenekler);
  }

  stem(word, options) {
    const mode = resolveAnalysisMode(options);
    const fn =
      mode === "informal"
        ? this.#exports.kokek_stem_informal
        : mode === "flexible"
          ? this.#exports.kokek_stem_flexible ||
            this.#exports.kokek_govde_esnek ||
            this.#exports.govde_esnek
          : this.#exports.kokek_stem || this.#exports.kokek_govde || this.#exports.govde;
    return this.#singleTermCall(fn, word);
  }

  govde(kelime, secenekler) {
    return this.stem(kelime, secenekler);
  }

  suggest(word, maxResults = 5) {
    const limit = maxResults === undefined || maxResults === null ? 5 : maxResults;
    if (typeof limit !== "number" || !Number.isInteger(limit) || limit < 0) {
      throw new RangeError(
        `Invalid maxResults: ${maxResults}. Expected a non-negative integer.`
      );
    }
    const payload = `${String(word)}\0${limit}`;
    return decorateSuggestionList(this.#jsonCall(this.#exports.kokek_suggest, payload));
  }

  oner(kelime, azami = 5) {
    return this.suggest(kelime, azami);
  }

  generate(root, pos, morphemes = []) {
    const morphList =
      typeof morphemes === "string"
        ? morphemes
        : Array.isArray(morphemes)
          ? morphemes.join(",")
          : Array.from(morphemes ?? []).join(",");
    const payload = `${String(root)}\0${String(pos)}\0${morphList}`;
    return this.#jsonCall(this.#exports.kokek_generate, payload);
  }

  uret(kok, tur, ekler = []) {
    return this.generate(kok, tur, ekler);
  }

  attach(word, suffix, options) {
    const suffixSpec =
      typeof suffix === "string"
        ? suffix
        : Array.isArray(suffix)
          ? suffix.join("+")
          : Array.from(suffix ?? []).join("+");
    const apostrophe = (options && (options.apostrophe ?? options.kesme)) ?? "";
    const posHint = (options && (options.pos ?? options.tur)) ?? "";
    const payload = `${String(word)}\0${suffixSpec}\0${String(apostrophe)}\0${String(posHint)}`;
    return this.#rawStringCall(this.#exports.kokek_attach, payload);
  }

  ekle(kelime, ek, secenekler) {
    return this.attach(kelime, ek, secenekler);
  }

  restoreDiacritics(text) {
    return this.#rawStringCall(this.#exports.kokek_restore_diacritics, text);
  }

  diyakritikOnar(metin) {
    return this.restoreDiacritics(metin);
  }

  turkcelestir(metin) {
    return this.restoreDiacritics(metin);
  }

  syllabify(word, options) {
    const fn = isStrictSyllabify(options)
      ? this.#exports.kokek_syllabify_strict
      : this.#exports.kokek_syllabify;
    return this.#jsonCall(fn, word);
  }

  hecele(kelime, secenekler) {
    return this.syllabify(kelime, secenekler);
  }

  splitCompound(word) {
    return this.#jsonCall(this.#exports.kokek_split_compound, word);
  }

  bilesikAyir(kelime) {
    return this.splitCompound(kelime);
  }

  searchRoots(input, options) {
    const { sentences } = this.analyzeText(input, options);
    const terms = [];
    for (const sentence of sentences) {
      for (const token of sentence.tokens) {
        if (token.kind !== "word" && token.kind !== "number") continue;
        terms.push(
          token.selection
            ? token.selection.root
            : token.fallbackRoot || fallbackSearchStem(token.text)
        );
      }
    }
    return terms;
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
    const { sentences } = this.analyzeText(input, options);
    const terms = [];
    for (const sentence of sentences) {
      for (const token of sentence.tokens) {
        if (token.kind !== "word" && token.kind !== "number") continue;
        terms.push(
          token.selection
            ? token.selection.stem
            : token.fallbackRoot || fallbackSearchStem(token.text)
        );
      }
    }
    return terms;
  }

  aramaGovdeleri(girdi, secenekler) {
    return this.searchStems(girdi, secenekler);
  }

  roots(input, mode = "selective", options) {
    let activeMode = mode;
    let activeOptions = options;
    let singleObject = false;
    if (typeof mode === "object" && mode !== null && !Array.isArray(mode)) {
      singleObject = true;
      activeOptions = mode;
      activeMode = mode.mode ?? mode.kip ?? "selective";
    }
    const isSelective = activeMode === "selective" || activeMode === "secimli";
    const isAll = activeMode === "all_roots" || activeMode === "tum_kokler";
    if (!isSelective && !isAll) {
      throw new RangeError(
        `Invalid search mode: "${activeMode}". Expected "selective"/"secimli" or "all_roots"/"tum_kokler".`
      );
    }
    const analysisMode = resolveAnalysisMode(activeOptions, !singleObject);
    const { sentences } = this.analyzeText(input, { mode: analysisMode });
    const set = new Set();
    for (const sentence of sentences) {
      for (const token of sentence.tokens) {
        if (token.kind !== "word" && token.kind !== "number") continue;
        if (isSelective) {
          set.add(
            token.selection
              ? token.selection.root
              : token.fallbackRoot || fallbackSearchStem(token.text)
          );
        } else if (token.candidates.length > 0) {
          for (const candidate of token.candidates) {
            set.add(candidate.root);
          }
        } else if (Array.isArray(token.fallbackRoots) && token.fallbackRoots.length > 0) {
          for (const fallback of token.fallbackRoots) {
            set.add(fallback);
          }
        } else {
          set.add(token.fallbackRoot || fallbackSearchStem(token.text));
        }
      }
    }
    return [...set];
  }

  kokler(girdi, kip = "secimli", secenekler) {
    return this.roots(girdi, kip, secenekler);
  }

  stems(input, mode = "selective", options) {
    let activeMode = mode;
    let activeOptions = options;
    let singleObject = false;
    if (typeof mode === "object" && mode !== null && !Array.isArray(mode)) {
      singleObject = true;
      activeOptions = mode;
      activeMode = mode.mode ?? mode.kip ?? "selective";
    }
    const isSelective = activeMode === "selective" || activeMode === "secimli";
    const isAll =
      activeMode === "all_stems" ||
      activeMode === "tum_govdeler" ||
      activeMode === "all_roots" ||
      activeMode === "tum_kokler";
    if (!isSelective && !isAll) {
      throw new RangeError(
        `Invalid stem mode: "${activeMode}". Expected "selective"/"secimli" or "all_stems"/"tum_govdeler".`
      );
    }
    const analysisMode = resolveAnalysisMode(activeOptions, !singleObject);
    const { sentences } = this.analyzeText(input, { mode: analysisMode });
    const set = new Set();
    for (const sentence of sentences) {
      for (const token of sentence.tokens) {
        if (token.kind !== "word" && token.kind !== "number") continue;
        if (isSelective) {
          set.add(
            token.selection
              ? token.selection.stem
              : token.fallbackRoot || fallbackSearchStem(token.text)
          );
        } else if (token.candidates.length > 0) {
          for (const candidate of token.candidates) {
            set.add(candidate.stem);
          }
        } else if (Array.isArray(token.fallbackRoots) && token.fallbackRoots.length > 0) {
          for (const fallback of token.fallbackRoots) {
            set.add(fallback);
          }
        } else {
          set.add(token.fallbackRoot || fallbackSearchStem(token.text));
        }
      }
    }
    return [...set];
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
