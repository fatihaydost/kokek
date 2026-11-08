"""`uv run ... python kiyas/python_arac.py <zeyrek|zemberek-python> aday|cumle girdi`.
kiyas/src/main.rs ile aynı çıktı. Python portları yavaş olduğu için olc.py bunlara örneklem verir."""
import sys, time

arac, kip, yol = sys.argv[1:4]
t0 = time.perf_counter()
if arac == "zeyrek":
    import zeyrek
    m = zeyrek.MorphAnalyzer()
    m.analyze("ev")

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
else:
    from zemberek import TurkishMorphology
    m = TurkishMorphology.create_with_defaults()
    m.analyze("ev")

    def kokler(w):
        r = []
        for a in m.analyze(w):
            if a.is_unknown():
                continue
            k = a.item.root
            if k not in r:
                r.append(k)
        return r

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
        if arac == "zemberek-python":
            sa = m.analyze_and_disambiguate(s)  # kendi bölütlemesi; olc.py uzunluk tutmazsa atar
            out.append(" ".join("" if x.is_unknown() else x.item.root for x in sa.best_analysis()))
        else:
            out.append(" ".join((kokler(w) or [""])[0] for w in toklar))
sure = time.perf_counter() - t
print("\n".join(out))
print(f"yukleme_ms={yukleme:.0f} sure_s={sure:.3f} kelime={n}", file=sys.stderr)
