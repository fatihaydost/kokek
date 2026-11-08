"""`uv run ... python kiyas/python_arac.py <araç> aday|cumle girdi`: kiyas/src/main.rs ile aynı çıktı.

Araçlar: zeyrek, zemberek-python (Zemberek portları), stanza (UD IMST, sinirsel lemmatizer),
spacy (turkish-nlp-suite tr_core_news_md), snowball (arama motorlarının kök kesicisi).
Python araçları yavaş olduğu için olc.py bunlara örneklem verir."""
import sys, time

arac, kip, yol = sys.argv[1:4]
# Kütüphanelerin stdout'a bastığı mesajlar (Trankit, Zemberek günlükleri) sonuç satırlarını kaydırmasın.
_sonuc = sys.stdout
sys.stdout = sys.stderr
t0 = time.perf_counter()
cumle = None  # cümle → seçilen kökler; yoksa her kelimede ilk aday

if arac == "zeyrek":
    import zeyrek
    m = zeyrek.MorphAnalyzer()

    def kokler(w):
        r = []
        for grup in m.analyze(w):
            for p in grup:
                k = p.lemma
                if p.pos == "Verb" and k.endswith(("mak", "mek")):
                    k = k[:-3]
                if k not in r and k != "Unk":
                    r.append(k)
        return r

elif arac == "zemberek-python":
    from zemberek import TurkishMorphology
    m = TurkishMorphology.create_with_defaults()

    def kokler(w):
        r = []
        for a in m.analyze(w):
            if not a.is_unknown() and a.item.root not in r:
                r.append(a.item.root)
        return r

    def cumle(toklar):
        # Zemberek: kelime çözümlemeleri + cümle içi seçim (kendi bölütlemesi olmadan).
        sa = m.disambiguate(" ".join(toklar), [m.analyze(w) for w in toklar])
        return ["" if x.is_unknown() else x.item.root for x in sa.best_analysis()]

elif arac == "stanza":
    import stanza
    stanza.download("tr", processors="tokenize,pos,lemma", verbose=False)
    nlp = stanza.Pipeline("tr", processors="tokenize,pos,lemma", tokenize_pretokenized=True,
                          use_gpu=False, verbose=False)

    def cumle(toklar):
        return [w.lemma or "" for w in nlp([toklar]).sentences[0].words]

    def kokler(w):
        return [l for l in cumle([w]) if l]

elif arac == "spacy":
    import spacy
    from spacy.tokens import Doc
    nlp = spacy.load("tr_core_news_md")

    def cumle(toklar):
        return [t.lemma_ for t in nlp(Doc(nlp.vocab, words=toklar))]

    def kokler(w):
        return [l for l in cumle([w]) if l]

elif arac == "snowball":
    import snowballstemmer
    st = snowballstemmer.stemmer("turkish")

    def kokler(w):
        return [st.stemWord(w.replace("I", "ı").replace("İ", "i").lower())]

elif arac == "vnlp":
    # AGPL; yalnız yerel ölçüm. evaluate=True: test setleri görülmemiş ağırlıklar.
    import vnlp.stemmer_morph_analyzer.stemmer_morph_analyzer as vm
    from vnlp import StemmerAnalyzer
    vm.TreebankWordTokenize = lambda s: s.split(" ")  # bizim tokenlarımızla
    sa = StemmerAnalyzer(evaluate=True)

    def kokler(w):
        r = []
        for a in sa.candidate_generator.get_analysis_candidates(w):
            if a[0] not in r and a[0] != w + "_Unknown":
                r.append(a[0])
        return r

    def cumle(toklar):
        return [x.split("+")[0] for x in sa.predict(" ".join(toklar))]

elif arac == "trankit":
    import trankit
    p = trankit.Pipeline("turkish", gpu=False, cache_dir="veri/trankit")

    def cumle(toklar):
        out = []
        for t in p.lemmatize([toklar])["sentences"][0]["tokens"]:
            out.append(t.get("lemma") or (t.get("expanded") or [{}])[0].get("lemma", ""))
        return out

    def kokler(w):
        return [l for l in cumle([w]) if l]

elif arac == "trnlp":
    from trnlp import TrnlpWord
    o = TrnlpWord()

    def kokler(w):
        try:
            o.setword(w)
        except Exception:  # trnlp bazı kelimelerde çöküyor; çözümsüz say
            return []
        tek = str(o).split("(")[0] if o.get_inf else ""
        r = [tek] if tek else []
        for a in o.get_inf:
            if a["base"] not in r:
                r.append(a["base"])
        return r

elif arac == "lemmaturk":
    from lemmaturk import Lemmatizer
    lt = Lemmatizer()

    def kokler(w):
        return [lt.lemmatize(w)]

else:
    sys.exit(f"bilinmeyen araç {arac}")

kokler("ev")
yukleme = (time.perf_counter() - t0) * 1e3
satirlar = open(yol, encoding="utf-8").read().splitlines()
out, n = [], 0
t = time.perf_counter()
for s in satirlar:
    if kip == "aday":
        n += 1
        out.append(f"{s}\t{','.join(kokler(s))}")
    else:
        toklar = s.split(" ")
        n += len(toklar)
        secim = cumle(toklar) if cumle else [(kokler(w) or [""])[0] for w in toklar]
        out.append(" ".join(x.replace(" ", "") for x in secim))
sure = time.perf_counter() - t
_sonuc.write("\n".join(out) + "\n")
_sonuc.flush()
print(f"yukleme_ms={yukleme:.0f} sure_s={sure:.3f} kelime={n}", file=sys.stderr)
