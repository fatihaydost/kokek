/**
 * TypeScript type declarations for kokek WebAssembly ES module.
 * Primary API is English (`Analyzer`, `load`, `Analysis`, `Token`, `Sentence`, `TextResult`,
 * `Suggestion`, `AnalysisMode`); all Turkish names (`Cozumleyici`, `yukle`, `Analiz`, `Parca`,
 * `Cumle`, `MetinSonucu`, `Oneri`) are preserved as 100% backward-compatible aliases.
 * License: MIT OR Apache-2.0
 */

/** Orthographic analysis mode for single-word, batch, and text analysis. */
export type AnalysisMode = "strict" | "flexible" | "informal";

/** Morphological output style for `Analyzer.formatAnalysis`. */
export type MorphStyle =
  | "zemberek"
  | "oflazer"
  | "oflazer94"
  | "oflazer-sak"
  | "oflazer-starlang"
  | "apertium"
  | "unimorph"
  | "leipzig";

/** Multi-word token (`i-j`) splitting mode for `Analyzer.toConllu`. */
export type MwtSplitMode = "copula-and-ki" | "copula-only" | "none";

/** A single spelling suggestion returned by `Analyzer.suggest` / `Cozumleyici.oner`. */
export interface Suggestion {
  /** Suggested Turkish word preserving input casing and apostrophe style. */
  readonly word: string;
  /** Non-enumerable Turkish alias for `word`. */
  readonly kelime: string;
  /** Weighted Damerau-Levenshtein edit distance (`0` for valid words). */
  readonly distance: number;
  /** Non-enumerable Turkish alias for `distance`. */
  readonly mesafe: number;
}

export type Oneri = Suggestion;

/** Canonical English lexical part-of-speech tags (14 variants). */
export type PosTag =
  | "Noun"
  | "ProperNoun"
  | "Abbreviation"
  | "Pronoun"
  | "Verb"
  | "Adjective"
  | "Numeral"
  | "Adverb"
  | "Postposition"
  | "Question"
  | "Conjunction"
  | "Interjection"
  | "Determiner"
  | "Duplicator";

/** Backward-compatible Turkish part-of-speech tags exposed by `Analysis.tur` / `son_tur`. */
export type TrPosTag =
  | "Isim"
  | "OzelIsim"
  | "Kisaltma"
  | "Zamir"
  | "Fiil"
  | "Sifat"
  | "Sayi"
  | "Zarf"
  | "Edat"
  | "Soru"
  | "Baglac"
  | "Unlem"
  | "Belirleyici"
  | "Ikileme";

/** A morpheme ID and its surface realization in the word. */
export interface Morpheme {
  readonly id: string;
  readonly surface: string;
  readonly kimlik: string;
  readonly yuzey: string;
}

export type Ek = Morpheme;

/** A single morphological analysis candidate. */
export interface Analysis {
  /** Root + morpheme segmentation string (e.g. 'kitap+lar+ımız+dan'). */
  readonly segmentation: string;
  readonly bolutleme: string;
  /** Deep dictionary root without circumflex (e.g. 'kulak'). */
  readonly root: string;
  readonly kok: string;
  /** Derivation-preserving stem without inflectional suffixes (e.g. 'kulaklık'). */
  readonly stem: string;
  readonly govde: string;
  /** Original headword spelling in dictionary (e.g. 'kâğıt'). */
  readonly dictionaryForm: string;
  readonly lemma: string;
  /** Canonical English root part-of-speech ('Noun', 'Verb', 'Adjective', 'ProperNoun', ...). */
  readonly pos: PosTag;
  /** Backward-compatible Turkish root part-of-speech ('Isim', 'Fiil', 'Sifat', 'OzelIsim', ...). */
  readonly tur: TrPosTag;
  /** Canonical English derived part-of-speech after derivational suffixes (e.g. 'Adjective' for 'önem+li'). */
  readonly derivedPos: PosTag;
  /** Backward-compatible Turkish derived part-of-speech ('Sifat' for 'önem+li'). */
  readonly son_tur: TrPosTag;
  /** Chain of morphemes attached to the root. */
  readonly morphemes: readonly Morpheme[];
  readonly ekler: readonly Ek[];
  /** Deterministic Universal Dependencies v2 morphological features as a key-value map. */
  readonly udFeats: Readonly<Record<string, string>>;
  /** Canonical UD v2 `FEATS` string (e.g. `'Case=Abl|Number=Plur|...'`, or `'_'` when empty). */
  readonly udFeatsStr: string;
}

export type Analiz = Analysis;

/** Canonical English token span kinds produced by the tokenizer. */
export type SpanKind = "word" | "number" | "punctuation" | "address";
/** Backward-compatible Turkish token span kinds exposed by `Token.tur`. */
export type TrSpanKind = "kelime" | "sayi" | "noktalama" | "adres";
export type ParcaTuru = TrSpanKind;

/** A single sentence token with contextual selection and candidate analyses. */
export interface Token {
  readonly text: string;
  readonly metin: string;
  /** Inclusive start offset in Unicode scalar values (code points), not JS UTF-16 code units. */
  readonly start: number;
  readonly bas: number;
  /** Exclusive end offset in Unicode scalar values (code points), not JS UTF-16 code units. */
  readonly end: number;
  readonly son: number;
  readonly kind: SpanKind;
  readonly tur: TrSpanKind;
  readonly selection: Analysis | null;
  readonly secim: Analiz | null;
  readonly candidates: readonly Analysis[];
  readonly adaylar: readonly Analiz[];
  readonly fallbackRoot: string | null;
  readonly yedek_kok: string | null;
  readonly fallbackRoots: readonly string[];
  readonly yedek_kokler: readonly string[];
}

export type Parca = Token;

/** A segmented sentence and its tokens. */
export interface Sentence {
  readonly text: string;
  readonly metin: string;
  /** Inclusive start offset in Unicode scalar values (code points), not JS UTF-16 code units. */
  readonly start: number;
  readonly bas: number;
  /** Exclusive end offset in Unicode scalar values (code points), not JS UTF-16 code units. */
  readonly end: number;
  readonly son: number;
  readonly tokens: readonly Token[];
  readonly parcalar: readonly Parca[];
}

export type Cumle = Sentence;

/** Output of `Analyzer.analyzeText` / `Cozumleyici.metin`. */
export interface TextResult {
  readonly sentences: readonly Sentence[];
  readonly cumleler: readonly Cumle[];
}

export type MetinSonucu = TextResult;

/** Analysis mode flag options shared with `roots()` / `stems()` (excludes `mode` which selects search mode there). */
export interface AnalysisFlagOptions {
  /** Explicit orthographic analysis mode (`"strict"`, `"flexible"`, or `"informal"`). */
  readonly analysisMode?: AnalysisMode;
  /** Tolerates ASCII/keyboard-folded Turkish input (`default: false`). */
  readonly flexible?: boolean;
  readonly esnek?: boolean;
  /** Enables colloquial/social-media Turkish normalization (`default: false`). */
  readonly informal?: boolean;
  readonly gunluk?: boolean;
}

/** Options for word, text, and batch analysis (`boolean` is also accepted as shorthand for `flexible`). */
export interface TextOptions extends AnalysisFlagOptions {
  /** Orthographic analysis mode (`"strict"`, `"flexible"`, or `"informal"`). */
  readonly mode?: AnalysisMode;
}

export type AnalysisOptions = TextOptions;
export type MetinSecenekleri = TextOptions;

/** Apostrophe insertion policy for `Analyzer.attach` / `Cozumleyici.ekle`. */
export type ApostrophePolicy = "auto" | "always" | "never";

/** Options for `Analyzer.attach` / `Cozumleyici.ekle`. */
export interface AttachOptions {
  readonly apostrophe?: ApostrophePolicy;
  readonly kesme?: ApostrophePolicy;
  readonly pos?: PosTag | (string & {});
  readonly tur?: PosTag | TrPosTag | (string & {});
}

export type EkleSecenekleri = AttachOptions;

/** Options for `Analyzer.syllabify` / `Cozumleyici.hecele`. */
export interface SyllabifyOptions {
  /** Enforce strict Zemberek syllabification rules (returns `null` for consonant clusters like `"tren"`). */
  readonly strict?: boolean;
  readonly kati?: boolean;
}

export type HeceleSecenekleri = SyllabifyOptions;

/** Options for loading the WASM analyzer. */
export interface LoadOptions {
  /** Custom Zemberek `.dict` lines added to the dictionary at startup. */
  readonly dictionary?: string;
  readonly sozluk?: string;
}

export type YuklemeSecenekleri = LoadOptions;

/** Search root extraction mode. */
export type SearchMode = "selective" | "all_roots" | "secimli" | "tum_kokler";
export type AramaKipi = "secimli" | "tum_kokler";

/** Stem extraction mode. */
export type StemSearchMode =
  | "selective"
  | "all_stems"
  | "all_roots"
  | "secimli"
  | "tum_govdeler"
  | "tum_kokler";
export type GovdeAramaKipi = StemSearchMode;

/** Single-object options for `Analyzer.roots` / `Cozumleyici.kokler`. */
export interface RootsOptions extends AnalysisFlagOptions {
  readonly mode?: SearchMode;
  readonly kip?: SearchMode;
}

export type KoklerSecenekleri = RootsOptions;

/** Single-object options for `Analyzer.stems` / `Cozumleyici.govdeler`. */
export interface StemsOptions extends AnalysisFlagOptions {
  readonly mode?: StemSearchMode;
  readonly kip?: StemSearchMode;
}

export type GovdelerSecenekleri = StemsOptions;

/** Binary source types accepted by `load` / `Analyzer.load`. */
export type WasmSource =
  | string
  | URL
  | ArrayBuffer
  | ArrayBufferView
  | Response
  | PromiseLike<Response>
  | WebAssembly.Module;

export type WasmKaynagi = WasmSource;

/** Machine-readable error codes emitted by {@link NormalizerError}. */
export type NormalizerErrorCode = "NORM_UNAVAILABLE" | "NORM_NOT_LOADED" | "NORM_LOAD_FAILED";

/** Typed error thrown when normalizer calls run on `slim`, before `loadNormalizer()`, or on invalid `KKN1` payloads. */
export declare class NormalizerError extends Error {
  readonly code: NormalizerErrorCode;
  constructor(message: string, code: NormalizerErrorCode);
}

/** Policy controlling Turkish circumflex (`â`, `î`, `û`) restoration. */
export type CircumflexPolicy = "preserve" | "restore" | "strip";

/** Binary source types accepted by `Analyzer.loadNormalizer`. */
export type NormModelSource =
  | string
  | URL
  | ArrayBuffer
  | ArrayBufferView
  | Response
  | PromiseLike<Response>;

/** Download progress event emitted during `Analyzer.loadNormalizer`. */
export interface NormLoadProgress {
  readonly loaded: number;
  readonly total: number | null;
}

/** Options for `Analyzer.loadNormalizer`. */
export interface LoadNormalizerOptions {
  readonly onProgress?: (progress: NormLoadProgress) => void;
}

/** Options for `Analyzer.deasciify`. */
export interface DeasciifyOptions {
  /** Circumflex policy (`default: "preserve"`). */
  readonly circumflex?: CircumflexPolicy;
  /** Preserve foreign/loan words and canonical brands (`default: true`). */
  readonly preserveForeign?: boolean;
  /** Restrict deasciification to lexicon-backed words only (`default: false`). */
  readonly knownWordsOnly?: boolean;
}

/** Options for `Analyzer.normalize` and `Analyzer.normalizeDetailed`. */
export interface NormalizeOptions {
  /** Circumflex policy (`default: "preserve"`). */
  readonly circumflex?: CircumflexPolicy;
  /** Restore proper-noun & brand casing (`default: true`). */
  readonly restoreCasing?: boolean;
  /** Restore Turkish apostrophes on proper nouns & brands (`default: true`). */
  readonly restoreApostrophe?: boolean;
  /** Enable Semi-Markov splits and compound merges (`default: true`). */
  readonly splitAndMerge?: boolean;
  /** Expand elongations, spoken verbs, and vowel-drop shorthands (`default: true`). */
  readonly expandInformal?: boolean;
  /** Fix OOV spelling typos (`default: true`). */
  readonly fixTypos?: boolean;
  /** Preserve foreign/loan words and canonical brands (`default: true`). */
  readonly preserveForeign?: boolean;
}

/** Atomic edit operation emitted in {@link SpanEdit}. */
export type SpanOp =
  | "Deascii"
  | "Elongation"
  | "InformalVerb"
  | "Shorthand"
  | "Typo"
  | "Split"
  | "Merge"
  | "ProperCasing"
  | "Apostrophe";

/** Single non-identity edit applied to a UTF-8 byte span of the input string. */
export interface SpanEdit {
  /** Inclusive UTF-8 byte start offset in the input string. */
  readonly sourceStart: number;
  /** Exclusive UTF-8 byte end offset in the input string. */
  readonly sourceEnd: number;
  readonly source: string;
  readonly target: string;
  readonly op: SpanOp;
  readonly kaynakBas: number;
  readonly kaynakSon: number;
  readonly kaynak: string;
  readonly hedef: string;
  readonly islem: SpanOp;
}

/** Detailed normalization output returned by `Analyzer.normalizeDetailed`. */
export interface NormalizedSentence {
  readonly text: string;
  readonly edits: readonly SpanEdit[];
  readonly metin: string;
  readonly duzenlemeler: readonly SpanEdit[];
}

/** LM + context-ranked spelling suggestion returned by `Analyzer.suggestInContext`. */
export interface SpellSuggestion {
  readonly word: string;
  readonly distance: number;
  readonly score: number;
  readonly kelime: string;
  readonly mesafe: number;
  readonly puan: number;
}

/** Turkish morphological analyzer running in browsers and Node.js via WebAssembly. */
export declare class Analyzer {
  private constructor();

  static load(source?: WasmSource, options?: LoadOptions): Promise<Analyzer>;
  static yukle(kaynak?: WasmKaynagi, secenekler?: YuklemeSecenekleri): Promise<Analyzer>;

  readonly rootCount: number;
  readonly kokSayisi: number;
  /** Current WebAssembly linear memory byte length (`memory.buffer.byteLength`). */
  readonly memoryBytes: number;

  addDictionary(lines: string): number;
  sozlukEkle(satirlar: string): number;

  resetDictionary(): number;
  sozlukSifirla(): number;

  analyze(word: string, options?: TextOptions | boolean): Analysis[];
  cozumle(kelime: string, secenekler?: MetinSecenekleri | boolean): Analiz[];

  analyzeAscii(word: string): Analysis[];
  cozumleAscii(kelime: string): Analiz[];

  analyzeInformal(word: string): Analysis[];
  cozumleGunluk(kelime: string): Analiz[];

  analyzeBatch(words: Iterable<string>, options?: TextOptions | boolean): Analysis[][];
  cozumleToplu(kelimeler: Iterable<string>, secenekler?: MetinSecenekleri | boolean): Analiz[][];

  analyzeText(input: string, options?: TextOptions | boolean): TextResult;
  metin(girdi: string, secenekler?: MetinSecenekleri | boolean): MetinSonucu;
  metinCozumle(girdi: string, secenekler?: MetinSecenekleri | boolean): MetinSonucu;

  analyzeTextBatch(texts: Iterable<string>, options?: TextOptions | boolean): TextResult[];
  metinToplu(metinler: Iterable<string>, secenekler?: MetinSecenekleri | boolean): MetinSonucu[];

  /** Formats all morphological analyses of `word` in the requested `style` (`default: "zemberek"`). */
  formatAnalysis(word: string, style?: MorphStyle, mode?: AnalysisMode): string[];

  /** Projects raw Turkish `text` into 10-column Universal Dependencies v2 CoNLL-U text (`default: "copula-and-ki"`). */
  toConllu(text: string, mwt?: MwtSplitMode, mode?: AnalysisMode): string;

  root(word: string, options?: TextOptions | boolean): string | null;
  kok(kelime: string, secenekler?: MetinSecenekleri | boolean): string | null;

  stem(word: string, options?: TextOptions | boolean): string | null;
  govde(kelime: string, secenekler?: MetinSecenekleri | boolean): string | null;

  /** Returns up to `maxResults` ranked spelling suggestions (`suggest("ktiap")` -> `[{ word: "kitap", distance: 0.8 }, ...]`). */
  suggest(word: string, maxResults?: number): Suggestion[];
  oner(kelime: string, azami?: number): Oneri[];

  /** Forward morphological generation (`generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"])` -> `["kitaplarımızdan"]`). */
  generate(
    root: string,
    pos: PosTag | TrPosTag | (string & {}),
    morphemes?: Iterable<string> | string,
  ): string[];
  uret(
    kok: string,
    tur: PosTag | TrPosTag | (string & {}),
    ekler?: Iterable<string> | string,
  ): string[];

  /** Smart Turkish dynamic suffixer (`attach("1923", "Loc")` -> `"1923'te"`, `attach("TBMM", "Dat")` -> `"TBMM'ye"`). */
  attach(word: string, suffix: string | Iterable<string>, options?: AttachOptions): string;
  ekle(kelime: string, ek: string | Iterable<string>, secenekler?: EkleSecenekleri): string;

  /** Restores missing Turkish diacritics across text preserving casing, apostrophes, and punctuation. */
  restoreDiacritics(text: string): string;
  diyakritikOnar(metin: string): string;
  turkcelestir(metin: string): string;

  /** Splits a Turkish word into syllables (pass `{ strict: true }` for strict Zemberek rules). */
  syllabify(
    word: string,
    options?: false | { readonly strict?: false; readonly kati?: false },
  ): string[];
  syllabify(
    word: string,
    options: true | { readonly strict: true } | { readonly kati: true },
  ): string[] | null;
  syllabify(word: string, options?: SyllabifyOptions | boolean): string[] | null;
  hecele(
    kelime: string,
    secenekler?: false | { readonly strict?: false; readonly kati?: false },
  ): string[];
  hecele(
    kelime: string,
    secenekler: true | { readonly strict: true } | { readonly kati: true },
  ): string[] | null;
  hecele(kelime: string, secenekler?: HeceleSecenekleri | boolean): string[] | null;

  /** Splits a Turkish compound word into its constituent roots (`"zeytinyağından"` -> `["zeytin", "yağ"]`), or `null`. */
  splitCompound(word: string): string[] | null;
  bilesikAyir(kelime: string): string[] | null;

  searchRoots(input: string, options?: TextOptions | boolean): string[];
  searchTerms(input: string, options?: TextOptions | boolean): string[];
  aramaKokleri(girdi: string, secenekler?: MetinSecenekleri | boolean): string[];
  aramaTerimleri(girdi: string, secenekler?: MetinSecenekleri | boolean): string[];

  searchStems(input: string, options?: TextOptions | boolean): string[];
  aramaGovdeleri(girdi: string, secenekler?: MetinSecenekleri | boolean): string[];

  roots(input: string, options?: RootsOptions): string[];
  roots(input: string, mode?: SearchMode, options?: TextOptions | boolean): string[];
  kokler(girdi: string, secenekler?: KoklerSecenekleri): string[];
  kokler(girdi: string, kip?: SearchMode, secenekler?: MetinSecenekleri | boolean): string[];

  stems(input: string, options?: StemsOptions): string[];
  stems(input: string, mode?: StemSearchMode, options?: TextOptions | boolean): string[];
  govdeler(girdi: string, secenekler?: GovdelerSecenekleri): string[];
  govdeler(girdi: string, kip?: StemSearchMode, secenekler?: MetinSecenekleri | boolean): string[];

  /** Returns `true` if a validated `KKN1` normalization model is currently loaded (always `false` on `slim`). */
  isNormalizerLoaded(): boolean;
  normallestiriciYukluMu(): boolean;

  /** Lazily loads and validates a `KKN1` normalization model (`default: "./norm.kkn1"`). Throws {@link NormalizerError} on `slim` or invalid images. */
  loadNormalizer(source?: NormModelSource, options?: LoadNormalizerOptions): Promise<void>;
  normallestiriciYukle(kaynak?: NormModelSource, secenekler?: LoadNormalizerOptions): Promise<void>;

  /** Unloads the active `KKN1` normalization model (idempotent). */
  unloadNormalizer(): void;
  normallestiriciBirak(): void;

  /** Contextual Turkish deasciification backed by the lazily loaded `KKN1` model. */
  deasciify(text: string, opts?: DeasciifyOptions): string;

  /** Full Semi-Markov sentence normalization backed by the lazily loaded `KKN1` model. */
  normalize(text: string, opts?: NormalizeOptions): string;
  normallestir(metin: string, secenekler?: NormalizeOptions): string;

  /** Full Semi-Markov sentence normalization returning both rewritten text and UTF-8 byte-offset {@link SpanEdit}s. */
  normalizeDetailed(text: string, opts?: NormalizeOptions): NormalizedSentence;
  normallestirDetayli(metin: string, secenekler?: NormalizeOptions): NormalizedSentence;

  /** Orthographic spell check using morphology + `KKN1` lexicon/brands/foreign-keep sets. */
  checkSpelling(word: string): boolean;
  yazimDogruMu(kelime: string): boolean;

  /** LM + bigram context-ranked spelling suggestions for `words[index]`. */
  suggestInContext(words: Iterable<string>, index: number, maxResults?: number): SpellSuggestion[];
  baglamdaOner(kelimeler: Iterable<string>, konum: number, azami?: number): SpellSuggestion[];
}

export { Analyzer as Cozumleyici };

export declare function load(
  source?: WasmSource,
  options?: LoadOptions,
): Promise<Analyzer>;

export declare function yukle(
  kaynak?: WasmKaynagi,
  secenekler?: YuklemeSecenekleri,
): Promise<Analyzer>;

export default Analyzer;
