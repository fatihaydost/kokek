"""PEP 561 static type declarations for kokek (English primary API + Turkish aliases)."""

from collections.abc import Sequence
from typing import Literal, TypeAlias, final

SpanKind: TypeAlias = Literal["kelime", "sayi", "noktalama", "adres"]
ParcaTuru: TypeAlias = SpanKind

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
        """Original headword spelling in dictionary (e.g. 'kâğıt')."""
        ...

    @property
    def lemma(self) -> str: ...

    @property
    def sozluk(self) -> str: ...

    @property
    def pos(self) -> str:
        """Root part-of-speech tag (e.g. 'Isim', 'Fiil', 'Sifat', 'Ozel')."""
        ...

    @property
    def tur(self) -> str: ...

    @property
    def derived_pos(self) -> str:
        """Part-of-speech tag after derivational suffixes (e.g. 'Sifat' for 'önem+li')."""
        ...

    @property
    def son_tur(self) -> str: ...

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
    def tur(self) -> ParcaTuru: ...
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
    def tur(self) -> ParcaTuru: ...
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
class Analyzer:
    """Thread-safe Turkish morphological analyzer and disambiguator (releases the GIL)."""

    def __init__(
        self,
        dictionary: str | None = None,
        *,
        sozluk: str | None = None,
    ) -> None: ...

    @property
    def root_count(self) -> int: ...

    @property
    def kok_sayisi(self) -> int: ...

    def add_dictionary(self, lines: str) -> int: ...
    def sozluk_ekle(self, satirlar: str) -> int: ...

    def analyze(self, word: str) -> list[Analysis]: ...
    def cozumle(self, kelime: str) -> list[Analysis]: ...

    def analyze_ascii(self, word: str) -> list[Analysis]: ...
    def cozumle_ascii(self, kelime: str) -> list[Analysis]: ...

    def analyze_batch(
        self,
        words: Sequence[str],
        flexible: bool = False,
        *,
        esnek: bool | None = None,
    ) -> list[list[Analysis]]: ...

    def cozumle_toplu(
        self,
        kelimeler: Sequence[str],
        esnek: bool = False,
        *,
        flexible: bool | None = None,
    ) -> list[list[Analysis]]: ...

    def analyze_text(
        self,
        text: str,
        flexible: bool = False,
        *,
        esnek: bool | None = None,
    ) -> list[list[Token]]: ...

    def metin(
        self,
        metin: str,
        esnek: bool = False,
        *,
        flexible: bool | None = None,
    ) -> list[list[Token]]: ...

    def analyze_text_batch(
        self,
        texts: Sequence[str],
        flexible: bool = False,
        *,
        esnek: bool | None = None,
    ) -> list[list[list[Token]]]: ...

    def metin_toplu(
        self,
        metinler: Sequence[str],
        esnek: bool = False,
        *,
        flexible: bool | None = None,
    ) -> list[list[list[Token]]]: ...

    def root(
        self,
        word: str,
        flexible: bool = False,
        *,
        esnek: bool | None = None,
    ) -> str | None: ...

    def kok(
        self,
        kelime: str,
        esnek: bool = False,
        *,
        flexible: bool | None = None,
    ) -> str | None: ...

    def stem(
        self,
        word: str,
        flexible: bool = False,
        *,
        esnek: bool | None = None,
    ) -> str | None: ...

    def govde(
        self,
        kelime: str,
        esnek: bool = False,
        *,
        flexible: bool | None = None,
    ) -> str | None: ...

    def search_roots(
        self,
        text: str,
        flexible: bool = False,
        *,
        esnek: bool | None = None,
    ) -> list[str]: ...

    def arama_kokleri(
        self,
        metin: str,
        esnek: bool = False,
        *,
        flexible: bool | None = None,
    ) -> list[str]: ...

    def search_roots_batch(
        self,
        texts: Sequence[str],
        flexible: bool = False,
        *,
        esnek: bool | None = None,
    ) -> list[list[str]]: ...

    def arama_kokleri_toplu(
        self,
        metinler: Sequence[str],
        esnek: bool = False,
        *,
        flexible: bool | None = None,
    ) -> list[list[str]]: ...

    def search_stems(
        self,
        text: str,
        flexible: bool = False,
        *,
        esnek: bool | None = None,
    ) -> list[str]: ...

    def arama_govdeleri(
        self,
        metin: str,
        esnek: bool = False,
        *,
        flexible: bool | None = None,
    ) -> list[str]: ...

    def search_stems_batch(
        self,
        texts: Sequence[str],
        flexible: bool = False,
        *,
        esnek: bool | None = None,
    ) -> list[list[str]]: ...

    def arama_govdeleri_toplu(
        self,
        metinler: Sequence[str],
        esnek: bool = False,
        *,
        flexible: bool | None = None,
    ) -> list[list[str]]: ...

Cozumleyici: TypeAlias = Analyzer

def tokenize(text: str) -> list[Span]: ...
def parcalar(metin: str) -> list[Parca]: ...
def sentences(text: str) -> list[str]: ...
def cumleler(metin: str) -> list[str]: ...
def fallback_root(word: str) -> str: ...
def yedek_arama_koku(kelime: str) -> str: ...

__all__: list[str]
