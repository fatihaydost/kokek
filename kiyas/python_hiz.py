"""Python'dan hız: kokek ve akana (PyPI), tek çekirdek. `python kiyas/python_hiz.py <arac> kelimeler cumleler`"""
import sys, time

arac, kf, cf = sys.argv[1:4]
kel = open(kf, encoding="utf-8").read().splitlines()
cum = open(cf, encoding="utf-8").read().splitlines()
t = time.perf_counter()
if arac == "kokek":
    import kokek
    c = kokek.Analyzer() if hasattr(kokek, "Analyzer") else kokek.Cozumleyici()
    kelime = getattr(c, "analyze", None) or c.cozumle
    cumle = getattr(c, "analyze_text", None) or c.metin
else:
    import akana
    m = akana.Morphology()
    d = akana.Disambiguator()
    kelime = m.analyze
    cumle = lambda s: d.disambiguate(s.split(" "))
kelime("ev"), cumle("ev geldi")
y = time.perf_counter() - t
t = time.perf_counter()
for w in kel:
    kelime(w)
a = time.perf_counter() - t
t = time.perf_counter()
n = 0
for s in cum:
    cumle(s)
    n += s.count(" ") + 1
b = time.perf_counter() - t
print(f"{arac}: yükleme {1e3*y:.0f} ms · {len(kel)/a:,.0f} kelime/sn · cümle {n/b:,.0f} token/sn")
