"""Drop-in compatibility adapter for ``TurkishStemmer`` and ``snowballstemmer`` backed by ``kokek``.

Migration requires changing a single import line::

    from kokek.compat.turkish_stemmer import TurkishStemmer

    stemmer = TurkishStemmer()
    assert stemmer.stem("kitaplarımızdan") == "kitap"
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import Literal

import kokek

AnalysisMode = Literal["strict", "flexible", "informal"]


class TurkishStemmer:
    """Drop-in replacement for ``TurkishStemmer.TurkishStemmer`` and ``snowballstemmer``."""

    def __init__(
        self,
        *,
        mode: AnalysisMode = "strict",
        preserve_derivations: bool = False,
    ) -> None:
        self._analyzer = kokek.Analyzer(mode=mode)
        self._preserve_derivations = preserve_derivations

    def stem(self, word: str) -> str:
        """Return the root (or derivation-preserving stem) of ``word``."""
        if not word:
            return ""
        if self._preserve_derivations:
            result = self._analyzer.stem(word)
        else:
            result = self._analyzer.root(word)
        return result if result is not None else word

    def stemWord(self, word: str) -> str:
        """Alias for ``stem`` matching ``snowballstemmer.stemmer('turkish')``."""
        return self.stem(word)

    def stemWords(self, words: Sequence[str]) -> list[str]:
        """Batch-stem a sequence of words matching ``snowballstemmer``."""
        return [self.stem(w) for w in words]


__all__ = ["TurkishStemmer"]
