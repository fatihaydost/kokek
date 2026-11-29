# kokek

Turkish morphological analysis, generation, contextual disambiguation, and search-oriented stemming across Rust, Tantivy, Python, and WebAssembly. This glossary establishes the canonical domain vocabulary shared across code, documentation, and bindings.

## Language

### Morphological Forms

**Surface**:
The raw, unsegmented Turkish word form as written in input text (e.g., `kulaklığım`, `kitaplarımızdan`, `kitabini`).
_Avoid_: Raw word, input string, token text, `yüzey`

**Root**:
The deepest dictionary base of a word, lowercased and stripped of circumflex accents (e.g., `kulak` for `kulaklığım`, `kağıt` for `kâğıdı`).
_Avoid_: Base, lexeme, deep stem, `kök`

**Stem**:
A derivation-preserving lexical form obtained by stripping inflectional morphemes while retaining lexical derivational morphemes in canonical spelling (e.g., `kulaklık` for `kulaklığım`, `okuyucu` for `okuyucular`).
_Avoid_: Shallow root, search root, `gövde`

**DictionaryForm**:
The canonical headword spelling recorded in the lexicon, preserving circumflex accents (e.g., `kâğıt`, `rüzgâr`).
_Avoid_: Headword, citation form, `ham`, `sözlük` (do not conflate with `Lemma`)

**Lemma**:
A contextually chosen Universal Dependencies lexicalized base form, which may stop at a lexicalized derivation rather than the deepest `Root` (e.g., `tarafından`, `açıklama`, `kapat`).
_Avoid_: Dictionary form, root, stem

**Morpheme**:
A single grammatical or derivational unit attached to a root, pairing a canonical morpheme tag with its realized surface segment (e.g., `A3pl`/`lar`, `P1pl`/`ımız`, `Abl`/`dan`).
_Avoid_: Suffix, affix, tag, `ek`

**DerivedPos**:
The effective part of speech of a word after applying all derivational morphemes in an analysis, distinct from the root's lexical part of speech (e.g., `Adjective` for `önem+li`, whose root is `Noun`).
_Avoid_: Final POS, surface POS, `son_tur`

**UdFeats**:
The standardized set of Universal Dependencies morphological feature-value pairs (such as case, number, person, tense, and polarity) mapped deterministically from an analysis's root part of speech and morpheme chain.
_Avoid_: Morph features, tag string, feature list

### Analysis Outputs & Modes

**Analysis**:
A single complete morphological reading of a word, combining its `Root`, `DictionaryForm`, lexical part of speech, and ordered chain of `Morpheme`s.
_Avoid_: Parse, candidate reading, `analiz`

**Span**:
A contiguous slice of input text classified by syntactic role—word, number, punctuation, or address—prior to morphological disambiguation.
_Avoid_: Piece, chunk, raw token, `parça`

**Token**:
A contextually disambiguated sentence unit pairing a `Span` with its selected `Analysis`, `Root`, `Stem`, and optional Universal Dependencies `Lemma` and part of speech.
_Avoid_: Word object, reading, `kelime`, `okuma`

**AnalysisMode**:
The orthographic strictness policy governing how input text is interpreted during analysis, comprising three levels: `Strict`, `Flexible`, and `Informal`.
_Avoid_: Mode, profile, dialect flag, `kip`

**Strict**:
The exact-orthography `AnalysisMode` requiring standard Turkish spelling (including asymmetric circumflex matching) and guaranteeing `CandidateParity` with Zemberek 0.20.1.
_Avoid_: Exact mode, normal mode, default-only

**Flexible**:
The diacritic-tolerant `AnalysisMode` that resolves ASCII-folded or English-keyboard Turkish input (e.g., `isiktan` → `ışık`, `gonlumuzden` → `gönül`) under full Turkish phonological harmony without regressing properly spelled Turkish text or synthesizing non-identity rewrites to `Vulgar` roots.
_Avoid_: Fuzzy mode, ASCII mode, loose mode, `esnek`

**Informal**:
The opt-in colloquial `AnalysisMode` layered above `Flexible` to handle everyday spoken contractions and social-media elongations (e.g., `yapcam`, `geliyom`, `çooook`) while leaving `Strict` behavior untouched.
_Avoid_: Slang mode, noisy mode, social mode

**CandidateParity**:
Exact morphotactic candidate-set equality (zero extra and zero missing analyses) between `kokek` in `Strict` mode and the Zemberek 0.20.1 reference suites across inflected and derived Turkish word forms, modulo the auditable 8-entry `#428/#430` dictionary allowlist documented in ADR-0006.
_Avoid_: Approximate match, compatibility score, recall parity

**OutputFormat**:
A lossless rendering format that serializes a `kokek` `Analysis` into a standard Turkish NLP notation (`Zemberek`, `Oflazer` dialects, `Apertium`, `UniMorph`, `Leipzig` interlinear glossing, or `UD` CoNLL-U).
_Avoid_: Formatter string, export template, print style

**ConlluSentence**:
A lossless Universal Dependencies v2 CoNLL-U sentence representation preserving document/sentence metadata comments, multi-word token (`MWT`) ranges, empty nodes, and all ten tab-separated columns (`ID` through `MISC`) across parse and render round-trips.
_Avoid_: UD block, TSV lines, treebank record

### Lexicon & Model Artifacts

**LexicalAttribute**:
A per-root morphophonemic or extended lexical flag stored in `KKL2` (core `Oznitelik` flags or sparse Section 16 `ExtRootFlags`, such as `Vulgar`, `LocaleEn`, `NoQuote`, `FamilyMember`, `ImplicitP1sg`, `ImplicitP2sg`, `ImplicitDative`, `OptLastVowelDrop`) governing inflection, apostrophe insertion, and normalization policy.
_Avoid_: Root tag, dict flag, extra bit, `öznitelik`

**Pronunciation**:
A phonetic reading attached to a lexicon root (primary plus optional comma-separated alternatives stored in `KKL2` Section 12 and iterated via zero-allocation `PronIter`) that drives Turkish vowel and consonant harmony for abbreviations, acronyms, loanwords, and foreign proper nouns (e.g., `OpenAI` → `opınayi`, `opıneyay`).
_Avoid_: Reading string, phonetic spelling, `okunuş`

**CompiledLexicon**:
The immutable, prebuilt baseline Turkish lexicon—covering roots, surface stems, morphophonemic attributes, compounds, pronunciations, and tokenizer abbreviations—shared across analyzers.
_Avoid_: Dictionary file, static dict, `sozluk`

**OverlayLexicon**:
A lightweight, per-analyzer runtime lexical layer holding user-supplied domain entries (such as brands, proper nouns, or technical verbs) evaluated alongside the immutable `CompiledLexicon`.
_Avoid_: Custom dictionary, mutable lexicon, user dict, `ek_sozluk`

**QuantizedModel**:
A compact, version-validated disambiguation or tagging weight model whose learned parameters are stored in reduced precision for fast startup and small memory footprint across native and browser targets.
_Avoid_: Weights file, perceptron map, binary blob, `model`
