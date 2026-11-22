"""1-line drop-in compatibility adapters for ``zeyrek`` and ``TurkishStemmer``."""

from . import turkish_stemmer, zeyrek
from .turkish_stemmer import TurkishStemmer
from .zeyrek import MorphAnalyzer, Parse

__all__ = [
    "zeyrek",
    "turkish_stemmer",
    "MorphAnalyzer",
    "Parse",
    "TurkishStemmer",
]
