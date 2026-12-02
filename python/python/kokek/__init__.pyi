"""PEP 561 static type declarations for kokek (English primary API + Turkish compat aliases)."""

from collections.abc import Sequence
from os import PathLike
from typing import Literal, TypeAlias, final

AnalysisMode: TypeAlias = Literal["strict", "flexible", "informal"]
ApostrophePolicy: TypeAlias = Literal["auto", "always", "never"]
CircumflexPolicy: TypeAlias = Literal["preserve", "restore", "strip"]
SpanOp: TypeAlias = Literal[
    "deascii",
    "elongation",
    "informal_verb",
    "shorthand",
    "typo",
    "split",
    "merge",
    "proper_casing",
    "apostrophe",
]
SpanOpPascal: TypeAlias = Literal[
    "Deascii",
    "Elongation",
    "InformalVerb",
    "Shorthand",
    "Typo",
    "Split",
    "Merge",
    "ProperCasing",
    "Apostrophe",
]
MorphStyle: TypeAlias = Literal[
    "zemberek",
    "oflazer",
    "oflazer94",
    "oflazer-sak",
    "oflazer-starlang",
    "apertium",
    "unimorph",
    "leipzig",
    "conllu",
]
MwtSplitMode: TypeAlias = Literal["copula-and-ki", "copula-only", "none"]

SpanKind: TypeAlias = Literal["word", "number", "punctuation", "address"]
TrSpanKind: TypeAlias = Literal["kelime", "sayi", "noktalama", "adres"]
ParcaTuru: TypeAlias = TrSpanKind

PosTag: TypeAlias = Literal[
    "Noun",
    "ProperNoun",
    "Abbreviation",
    "Pronoun",
    "Verb",
    "Adjective",
    "Numeral",
    "Adverb",
    "Postposition",
    "Question",
    "Conjunction",
    "Interjection",
    "Determiner",
    "Duplicator",
]
TrPosTag: TypeAlias = Literal[
    "Isim",
    "Ozel",
    "Kisa",
    "Zamir",
    "Fiil",
    "Sifat",
    "Sayi",
    "Zarf",
    "Edat",
    "Soru",
    "Baglac",
    "Unlem",
    "Bel",
    "Ik",
]

@final
class Analysis:
    """A single morphological analysis of a Turkish word."""

    @property
    def root(self) -> str:
        """Deep dictionary root without circumflex (e.g. 'göz', 'kağıt')."""
        ...

    @property
    def kok(self) -> str: ...

    @property
    def stem(self) -> str:
        """Derivation-preserving stem without inflectional suffixes (e.g. 'gözlük', 'bakanlık')."""
        ...

    @property
    def govde(self) -> str: ...

    @property
    def dictionary_form(self) -> str:
        """Original headword spelling in dictionary (e.g. 'kâğıt', 'gelmek')."""
        ...

    @property
    def lemma(self) -> str: ...

    @property
    def sozluk(self) -> str: ...

    @property
    def pos(self) -> PosTag:
        """Canonical English root part-of-speech tag (e.g. 'Noun', 'Verb', 'Adjective', 'ProperNoun')."""
        ...

    @property
    def tur(self) -> TrPosTag:
        """Legacy Turkish root part-of-speech tag (e.g. 'Isim', 'Fiil', 'Sifat', 'Ozel')."""
        ...

    @property
    def derived_pos(self) -> PosTag:
        """Canonical English part-of-speech tag after derivational suffixes (e.g. 'Adjective' for 'önem+li')."""
        ...

    @property
    def son_tur(self) -> TrPosTag:
        """Legacy Turkish part-of-speech tag after derivational suffixes (e.g. 'Sifat' for 'önem+li')."""
        ...

    @property
    def morphemes(self) -> list[tuple[str, str]]:
        """List of (morpheme_id, surface_form) pairs."""
        ...

    @property
    def ekler(self) -> list[tuple[str, str]]: ...

    @property
    def segmentation(self) -> str:
        """Root + morpheme segmentation string (e.g. 'kitap+lar+ımız+dan')."""
        ...

    @property
    def bolutleme(self) -> str: ...

    @property
    def ud_feats(self) -> dict[str, str]:
        """Deterministic Universal Dependencies v2 morphological features in canonical key order."""
        ...

    @property
    def ud_feats_str(self) -> str:
        """Canonical UD v2 feature string (e.g. 'Case=Abl|Number=Plur|Number[psor]=Plur|Person=3|Person[psor]=1' or '_')."""
        ...

    def format(self, style: MorphStyle = "zemberek") -> str:
        """Formats this analysis in the target Turkish NLP notation ('zemberek', 'oflazer', 'oflazer94', 'oflazer-sak', 'oflazer-starlang', 'apertium', 'unimorph', 'leipzig', or 'conllu')."""
        ...

    def __repr__(self) -> str: ...

Analiz: TypeAlias = Analysis

@final
class Span:
    """Character-indexed word, number, punctuation, or URL/handle span."""

    @property
    def text(self) -> str: ...
    @property
    def metin(self) -> str: ...
    @property
    def start(self) -> int: ...
    @property
    def bas(self) -> int: ...
    @property
    def end(self) -> int: ...
    @property
    def son(self) -> int: ...
    @property
    def kind(self) -> SpanKind: ...
    @property
    def tur(self) -> TrSpanKind: ...
    def __repr__(self) -> str: ...

Parca: TypeAlias = Span

@final
class Token:
    """Contextually disambiguated sentence token with root, stem, UD lemma, and UPOS."""

    @property
    def text(self) -> str: ...
    @property
    def metin(self) -> str: ...
    @property
    def start(self) -> int: ...
    @property
    def bas(self) -> int: ...
    @property
    def end(self) -> int: ...
    @property
    def son(self) -> int: ...
    @property
    def kind(self) -> SpanKind: ...
    @property
    def tur(self) -> TrSpanKind: ...
    @property
    def root(self) -> str | None: ...
    @property
    def kok(self) -> str | None: ...
    @property
    def stem(self) -> str | None: ...
    @property
    def govde(self) -> str | None: ...
    @property
    def lemma(self) -> str | None: ...
    @property
    def upos(self) -> str: ...
    @property
    def analysis(self) -> Analysis | None: ...
    @property
    def analiz(self) -> Analysis | None: ...
    def __repr__(self) -> str: ...

Kelime: TypeAlias = Token

@final
class Suggestion:
    """A ranked spelling suggestion returned by `Analyzer.suggest` / `Cozumleyici.oner`."""

    @property
    def word(self) -> str: ...
    @property
    def kelime(self) -> str: ...
    @property
    def distance(self) -> float: ...
    @property
    def mesafe(self) -> float: ...
    def __repr__(self) -> str: ...

Oneri: TypeAlias = Suggestion

@final
class ConlluMwtSpan:
    """Multi-Word Token (`start-end`) range header in Universal Dependencies v2 CoNLL-U format."""

    @property
    def start(self) -> int: ...
    @property
    def end(self) -> int: ...
    @property
    def form(self) -> str: ...
    @property
    def misc(self) -> str | None: ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

@final
class ConlluToken:
    """Single syntactic word row (`1..=N`) in 10-column Universal Dependencies v2 CoNLL-U format."""

    @property
    def id(self) -> int: ...
    @property
    def form(self) -> str: ...
    @property
    def lemma(self) -> str: ...
    @property
    def upos(self) -> str: ...
    @property
    def xpos(self) -> str: ...
    @property
    def feats(self) -> dict[str, str]: ...
    @property
    def feats_str(self) -> str: ...
    @property
    def head(self) -> int | None: ...
    @property
    def deprel(self) -> str | None: ...
    @property
    def deps(self) -> str | None: ...
    @property
    def misc(self) -> str | None: ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

@final
class ConlluSentence:
    """Lossless Universal Dependencies v2 CoNLL-U sentence record."""

    @property
    def sent_id(self) -> str | None: ...
    @property
    def text(self) -> str: ...
    @property
    def comments(self) -> list[str]: ...
    @property
    def mwt_spans(self) -> list[ConlluMwtSpan]: ...
    @property
    def tokens(self) -> list[ConlluToken]: ...
    def to_conllu(self) -> str: ...
    @staticmethod
    def parse_all(input: str) -> list[ConlluSentence]: ...
    def with_dependencies(
        self,
        heads: Sequence[int],
        deprels: Sequence[str],
    ) -> ConlluSentence: ...
    def __eq__(self, other: object) -> bool: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...

@final
class Analyzer:
    """Thread-safe Turkish morphological analyzer, generator, and disambiguator (releases the GIL)."""

    def __init__(
        self,
        dictionary: str | None = None,
        *,
        mode: AnalysisMode = "strict",
        sozluk: str | None = None,
    ) -> None: ...

    @property
    def mode(self) -> AnalysisMode: ...

    @property
    def root_count(self) -> int: ...

    @property
    def kok_sayisi(self) -> int: ...

    def add_dictionary(self, lines: str) -> int: ...
    def sozluk_ekle(self, satirlar: str) -> int: ...

    def reset_dictionary(self) -> None: ...
    def sozluk_sifirla(self) -> None: ...

    def analyze(self, word: str, *, mode: AnalysisMode | None = None) -> list[Analysis]: ...
    def cozumle(self, kelime: str, *, mode: AnalysisMode | None = None) -> list[Analysis]: ...

    def analyze_ascii(self, word: str) -> list[Analysis]: ...
    def cozumle_ascii(self, kelime: str) -> list[Analysis]: ...

    def analyze_batch(
        self,
        words: Sequence[str],
        flexible: bool | None = None,
        *,
        mode: AnalysisMode | None = None,
        esnek: bool | None = None,
    ) -> list[list[Analysis]]: ...

    def cozumle_toplu(
        self,
        kelimeler: Sequence[str],
        esnek: bool | None = None,
        *,
        flexible: bool | None = None,
        mode: AnalysisMode | None = None,
    ) -> list[list[Analysis]]: ...

    def analyze_text(
        self,
        text: str,
        flexible: bool | None = None,
        *,
        mode: AnalysisMode | None = None,
        esnek: bool | None = None,
    ) -> list[list[Token]]: ...

    def metin(
        self,
        metin: str,
        esnek: bool | None = None,
        *,
        flexible: bool | None = None,
        mode: AnalysisMode | None = None,
    ) -> list[list[Token]]: ...

    def analyze_text_batch(
        self,
        texts: Sequence[str],
        flexible: bool | None = None,
        *,
        mode: AnalysisMode | None = None,
        esnek: bool | None = None,
    ) -> list[list[list[Token]]]: ...

    def metin_toplu(
        self,
        metinler: Sequence[str],
        esnek: bool | None = None,
        *,
        flexible: bool | None = None,
        mode: AnalysisMode | None = None,
    ) -> list[list[list[Token]]]: ...

    def to_conllu(
        self,
        text: str,
        mwt: MwtSplitMode = "copula-and-ki",
        *,
        mode: AnalysisMode | None = None,
    ) -> str: ...

    def to_conllu_sentences(
        self,
        text: str,
        mwt: MwtSplitMode = "copula-and-ki",
        *,
        mode: AnalysisMode | None = None,
    ) -> list[ConlluSentence]: ...

    def root(
        self,
        word: str,
        flexible: bool | None = None,
        *,
        mode: AnalysisMode | None = None,
        esnek: bool | None = None,
    ) -> str | None: ...

    def kok(
        self,
        kelime: str,
        esnek: bool | None = None,
        *,
        flexible: bool | None = None,
        mode: AnalysisMode | None = None,
    ) -> str | None: ...

    def stem(
        self,
        word: str,
        flexible: bool | None = None,
        *,
        mode: AnalysisMode | None = None,
        esnek: bool | None = None,
    ) -> str | None: ...

    def govde(
        self,
        kelime: str,
        esnek: bool | None = None,
        *,
        flexible: bool | None = None,
        mode: AnalysisMode | None = None,
    ) -> str | None: ...

    def search_roots(
        self,
        text: str,
        flexible: bool | None = None,
        *,
        mode: AnalysisMode | None = None,
        esnek: bool | None = None,
    ) -> list[str]: ...

    def arama_kokleri(
        self,
        metin: str,
        esnek: bool | None = None,
        *,
        flexible: bool | None = None,
        mode: AnalysisMode | None = None,
    ) -> list[str]: ...

    def search_roots_batch(
        self,
        texts: Sequence[str],
        flexible: bool | None = None,
        *,
        mode: AnalysisMode | None = None,
        esnek: bool | None = None,
    ) -> list[list[str]]: ...

    def arama_kokleri_toplu(
        self,
        metinler: Sequence[str],
        esnek: bool | None = None,
        *,
        flexible: bool | None = None,
        mode: AnalysisMode | None = None,
    ) -> list[list[str]]: ...

    def search_stems(
        self,
        text: str,
        flexible: bool | None = None,
        *,
        mode: AnalysisMode | None = None,
        esnek: bool | None = None,
    ) -> list[str]: ...

    def arama_govdeleri(
        self,
        metin: str,
        esnek: bool | None = None,
        *,
        flexible: bool | None = None,
        mode: AnalysisMode | None = None,
    ) -> list[str]: ...

    def search_stems_batch(
        self,
        texts: Sequence[str],
        flexible: bool | None = None,
        *,
        mode: AnalysisMode | None = None,
        esnek: bool | None = None,
    ) -> list[list[str]]: ...

    def arama_govdeleri_toplu(
        self,
        metinler: Sequence[str],
        esnek: bool | None = None,
        *,
        flexible: bool | None = None,
        mode: AnalysisMode | None = None,
    ) -> list[list[str]]: ...

    def generate(
        self,
        root: str,
        pos: PosTag | str,
        morphemes: Sequence[str],
    ) -> list[str]: ...

    def attach(
        self,
        word: str,
        suffix: str | Sequence[str],
        *,
        apostrophe: ApostrophePolicy = "auto",
        pos: PosTag | str | None = None,
    ) -> str: ...

    def syllabify(self, word: str) -> list[str]: ...

    def split_compound(self, word: str) -> list[str] | None: ...

    def restore_diacritics(self, text: str) -> str: ...

    def suggest(self, word: str, max_results: int = 5) -> list[Suggestion]: ...
    def oner(self, kelime: str, azami: int = 5) -> list[Oneri]: ...

Cozumleyici: TypeAlias = Analyzer

@final
class SpanEdit:
    """Single non-identity edit applied to a Python character-indexed span of the input text."""

    def __init__(
        self,
        source_start: int,
        source_end: int,
        source: str,
        target: str,
        op: SpanOp | SpanOpPascal,
    ) -> None: ...
    @property
    def source_start(self) -> int:
        """Inclusive Python character start index into the original input string."""
        ...
    @property
    def source_end(self) -> int:
        """Exclusive Python character end index into the original input string."""
        ...
    @property
    def source(self) -> str: ...
    @property
    def target(self) -> str: ...
    @property
    def op(self) -> SpanOp: ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

@final
class NormalizedSentence:
    """Detailed normalization output pairing rewritten text with ordered non-identity edits."""

    def __init__(self, text: str, edits: Sequence[SpanEdit]) -> None: ...
    @property
    def text(self) -> str: ...
    @property
    def edits(self) -> list[SpanEdit]: ...
    def __eq__(self, other: object) -> bool: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...

@final
class SpellSuggestion:
    """LM and context-ranked spelling suggestion returned by `Normalizer.suggest` / `suggest_in_context`."""

    def __init__(self, word: str, distance: float, score: float) -> None: ...
    @property
    def word(self) -> str: ...
    @property
    def kelime(self) -> str: ...
    @property
    def distance(self) -> float: ...
    @property
    def mesafe(self) -> float: ...
    @property
    def score(self) -> float: ...
    @property
    def puan(self) -> float: ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

@final
class Normalizer:
    """Thread-safe Turkish deasciifier, Semi-Markov sentence normalizer, and contextual spellchecker (releases the GIL)."""

    def __init__(
        self,
        analyzer: Analyzer | None = None,
        model_path: str | PathLike[str] | None = None,
    ) -> None: ...

    def deasciify(
        self,
        text: str,
        circumflex: CircumflexPolicy = "preserve",
        preserve_foreign: bool = True,
        known_words_only: bool = False,
    ) -> str: ...

    def turkcelestir(
        self,
        text: str,
        circumflex: CircumflexPolicy = "preserve",
        preserve_foreign: bool = True,
        known_words_only: bool = False,
    ) -> str: ...

    def normalize(
        self,
        text: str,
        circumflex: CircumflexPolicy = "preserve",
        restore_casing: bool = True,
        restore_apostrophe: bool = True,
        split_and_merge: bool = True,
        expand_informal: bool = True,
        fix_typos: bool = True,
        preserve_foreign: bool = True,
    ) -> str: ...

    def normallestir(
        self,
        text: str,
        circumflex: CircumflexPolicy = "preserve",
        restore_casing: bool = True,
        restore_apostrophe: bool = True,
        split_and_merge: bool = True,
        expand_informal: bool = True,
        fix_typos: bool = True,
        preserve_foreign: bool = True,
    ) -> str: ...

    def normalize_detailed(
        self,
        text: str,
        circumflex: CircumflexPolicy = "preserve",
        restore_casing: bool = True,
        restore_apostrophe: bool = True,
        split_and_merge: bool = True,
        expand_informal: bool = True,
        fix_typos: bool = True,
        preserve_foreign: bool = True,
    ) -> NormalizedSentence: ...

    def normallestir_detayli(
        self,
        text: str,
        circumflex: CircumflexPolicy = "preserve",
        restore_casing: bool = True,
        restore_apostrophe: bool = True,
        split_and_merge: bool = True,
        expand_informal: bool = True,
        fix_typos: bool = True,
        preserve_foreign: bool = True,
    ) -> NormalizedSentence: ...

    def check_spelling(self, word: str) -> bool: ...
    def yazim_kontrol(self, word: str) -> bool: ...

    def suggest(self, word: str, max_results: int = 5) -> list[SpellSuggestion]: ...
    def oner(self, kelime: str, azami: int = 5) -> list[SpellSuggestion]: ...

    def suggest_in_context(
        self,
        words: Sequence[str],
        index: int,
        max_results: int = 5,
    ) -> list[SpellSuggestion]: ...

    def baglamli_oner(
        self,
        words: Sequence[str],
        index: int,
        max_results: int = 5,
    ) -> list[SpellSuggestion]: ...

    def __repr__(self) -> str: ...

Normallestirici: TypeAlias = Normalizer

def tokenize(text: str) -> list[Span]: ...
def parcalar(metin: str) -> list[Parca]: ...
def sentences(text: str) -> list[str]: ...
def cumleler(metin: str) -> list[str]: ...
def fallback_root(word: str) -> str: ...
def yedek_arama_koku(kelime: str) -> str: ...
def syllabify(word: str) -> list[str]: ...
def syllabify_strict(word: str) -> list[str] | None: ...
def turkcelestir(
    text: str,
    circumflex: CircumflexPolicy = "preserve",
    preserve_foreign: bool = True,
    known_words_only: bool = False,
) -> str: ...
def normallestir(
    text: str,
    circumflex: CircumflexPolicy = "preserve",
    restore_casing: bool = True,
    restore_apostrophe: bool = True,
    split_and_merge: bool = True,
    expand_informal: bool = True,
    fix_typos: bool = True,
    preserve_foreign: bool = True,
) -> str: ...
def yazim_kontrol(word: str) -> bool: ...
def baglamli_oner(
    words: Sequence[str],
    index: int,
    max_results: int = 5,
) -> list[SpellSuggestion]: ...

__all__: list[str]
