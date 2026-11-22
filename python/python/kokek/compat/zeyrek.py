"""Drop-in compatibility adapter for ``zeyrek.MorphAnalyzer`` backed by ``kokek``.

Migration requires changing a single import line::

    from kokek.compat import zeyrek

    analyzer = zeyrek.MorphAnalyzer()
    parses = analyzer.analyze("kitaplarımızdan")
    lemmas = analyzer.lemmatize("Kitaplarımızdan okuduk.")
"""

from __future__ import annotations

from typing import Literal, NamedTuple

import kokek

AnalysisMode = Literal["strict", "flexible", "informal"]

_BACK_VOWELS = frozenset("aıouâûAIOUÂÛ")
_FRONT_VOWELS = frozenset("eiöüîEİÖÜÎ")


def _zeyrek_lemma(analysis: kokek.Analysis) -> str:
    """Format a kokek ``Analysis`` lemma matching ``zeyrek`` (infinitive ``-mak/-mek`` for verbs)."""
    form = analysis.dictionary_form
    if analysis.pos != "Verb" or form in ("değil", "i") or form.endswith(("mak", "mek")):
        return form
    for ch in reversed(form):
        if ch in _BACK_VOWELS:
            return f"{form}mak"
        if ch in _FRONT_VOWELS:
            return f"{form}mek"
    return form


class Parse(NamedTuple):
    """Zeyrek-compatible morphological parse tuple."""

    word: str
    lemma: str
    pos: str
    morphemes: list[str]
    formatted: str


class MorphAnalyzer:
    """Drop-in replacement for ``zeyrek.MorphAnalyzer`` powered by ``kokek.Analyzer``."""

    def __init__(self, *, mode: AnalysisMode = "strict") -> None:
        self._analyzer = kokek.Analyzer(mode=mode)

    def analyze(self, text: str) -> list[list[Parse]]:
        """Analyze every word/number token in ``text``, returning candidate ``Parse`` lists."""
        spans = kokek.tokenize(text)
        words = [s.text for s in spans if s.kind in ("word", "number")]
        if not words:
            return []
        analyses_batch = self._analyzer.analyze_batch(words)
        results: list[list[Parse]] = []
        for word, analyses in zip(words, analyses_batch):
            if analyses:
                parses = [
                    Parse(
                        word=word,
                        lemma=(lemma := _zeyrek_lemma(a)),
                        pos=a.pos,
                        morphemes=[m_id for m_id, _ in a.morphemes],
                        formatted=f"[{lemma}:{a.pos}] {a.segmentation}",
                    )
                    for a in analyses
                ]
            else:
                parses = [
                    Parse(
                        word=word,
                        lemma="Unk",
                        pos="Unk",
                        morphemes=[],
                        formatted=f"[{word}:Unk] {word}",
                    )
                ]
            results.append(parses)
        return results

    def lemmatize(self, text: str) -> list[tuple[str, list[str]]]:
        """Return ``(word, unique_lemmas)`` pairs matching ``zeyrek.MorphAnalyzer.lemmatize``."""
        spans = kokek.tokenize(text)
        words = [s.text for s in spans if s.kind in ("word", "number")]
        if not words:
            return []
        analyses_batch = self._analyzer.analyze_batch(words)
        results: list[tuple[str, list[str]]] = []
        for word, analyses in zip(words, analyses_batch):
            seen: set[str] = set()
            lemmas: list[str] = []
            for a in analyses:
                lemma = _zeyrek_lemma(a)
                if lemma not in seen:
                    seen.add(lemma)
                    lemmas.append(lemma)
            if not lemmas:
                lemmas.append(word)
            results.append((word, lemmas))
        return results


__all__ = ["Parse", "MorphAnalyzer"]
