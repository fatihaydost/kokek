"""Tests for 1-line drop-in compatibility adapters (`kokek.compat.zeyrek` and `kokek.compat.turkish_stemmer`)."""

from kokek.compat import MorphAnalyzer, Parse, TurkishStemmer, turkish_stemmer, zeyrek


def test_zeyrek_compat_analyze_and_lemmatize():
    assert zeyrek.MorphAnalyzer is MorphAnalyzer
    assert zeyrek.Parse is Parse

    analyzer = zeyrek.MorphAnalyzer()

    parses = analyzer.analyze("kitaplarımızdan")
    assert len(parses) == 1
    assert len(parses[0]) >= 1
    first = parses[0][0]
    assert isinstance(first, zeyrek.Parse)
    assert first.word == "kitaplarımızdan"
    assert first.lemma == "kitap"
    assert first.pos == "Noun"
    assert first.morphemes == ["A3pl", "P1pl", "Abl"]
    assert "kitap+lar+ımız+dan" in first.formatted

    # Multi-word sentence + punctuation filtering + verb infinitive lemma
    sent_parses = analyzer.analyze("Kitaplarımızdan geliyoruz.")
    assert len(sent_parses) == 2
    assert any(p.lemma == "gelmek" and p.pos == "Verb" for p in sent_parses[1])

    # Unknown word yields Unk sentinel parse matching zeyrek convention
    unk = analyzer.analyze("qwrtzxyz")
    assert len(unk) == 1
    assert unk[0][0].lemma == "Unk"
    assert unk[0][0].pos == "Unk"
    assert unk[0][0].morphemes == []

    # Empty / punctuation-only inputs
    assert analyzer.analyze("") == []
    assert analyzer.analyze("...") == []

    # Lemmatize returns deduplicated (word, [lemmas...]) tuples
    lemmas = analyzer.lemmatize("Kitaplarımızdan okuduk, qwrtzxyz!")
    assert len(lemmas) == 3
    assert lemmas[0] == ("Kitaplarımızdan", ["kitap"])
    assert lemmas[1][0] == "okuduk"
    assert "okumak" in lemmas[1][1]
    assert lemmas[2] == ("qwrtzxyz", ["qwrtzxyz"])

    # Flexible ASCII mode support
    flex = zeyrek.MorphAnalyzer(mode="flexible")
    flex_lemmas = flex.lemmatize("isiktan")
    assert "ışık" in flex_lemmas[0][1]


def test_turkish_stemmer_compat():
    assert turkish_stemmer.TurkishStemmer is TurkishStemmer

    stemmer = TurkishStemmer()
    assert stemmer.stem("kitaplarımızdan") == "kitap"
    assert stemmer.stem("okuyucular") == "oku"
    assert stemmer.stem("başkanlıktan") == "başkan"
    assert stemmer.stem("kulaklığım") == "kulak"
    assert stemmer.stem("Dockerdan") == "docker"
    assert stemmer.stem("") == ""
    assert stemmer.stem("...") == "..."

    # snowballstemmer-style API (`stemWord` / `stemWords`)
    assert stemmer.stemWord("kitaplarımızdan") == "kitap"
    assert stemmer.stemWords(["kitaplarımızdan", "evlerinde", "geliyoruz"]) == [
        "kitap",
        "ev",
        "gel",
    ]

    # Derivation-preserving mode (`preserve_derivations=True`)
    deriv_stemmer = TurkishStemmer(preserve_derivations=True)
    assert deriv_stemmer.stem("gözlüğüm") == "gözlük"
    assert deriv_stemmer.stem("başkanlıktan") == "başkanlık"
    assert deriv_stemmer.stem("okuyucular") == "okuyucu"

    # Flexible ASCII mode
    flex_stemmer = TurkishStemmer(mode="flexible", preserve_derivations=True)
    assert flex_stemmer.stem("gozlugum") == "gözlük"
    assert flex_stemmer.stemWords(["isiktan", "baskanligin"]) == ["ışık", "başkanlık"]
