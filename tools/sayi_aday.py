"""Rakamlı sözcük adayları: sayı × ek (kesmeli, kesmesiz) + derlemlerdeki rakamlı tokenlar.
Geçerliliğe Zemberek karar verir (tools/Altin.java). Kullanım: python3 tools/sayi_aday.py > veri/altin-0.20.1/sayi_kelimeler.txt"""
import glob, re

SAYI = [str(i) for i in range(0, 121)] + "200 300 450 1000 1500 1923 2000 2023 10000 100000 1000000 2500000 1000000000".split()
SAYI += ["1.", "2.", "3.", "4.", "5.", "9.", "10.", "20.", "100.", "1000.", "3,5", "1.5", "1-2", "1/2", "%50", "%7", "10:30", "12.05.2020"]
EK = """te de ta da nin nın nun nün in ın un ün e a ye ya den dan ten tan yi yı yu yü i ı u ü lik lık luk lük li lı lu lü
ler lar lerde larda deki daki teki taki yle yla le la dir dır dur dür tir tır tur tür si sı su sü inci ıncı uncu üncü
er ar şer şar nci ncı ncu ncü""".split()
out = set()
for s in SAYI:
    out.add(s)
    for e in EK:
        out.add(f"{s}'{e}")
        out.add(f"{s}{e}")
for y in glob.glob("veri/ud/*-test.conllu"):
    for l in open(y, encoding="utf-8"):
        p = l.split("\t")
        if len(p) > 2 and re.search(r"\d", p[1]) and " " not in p[1]:
            out.add(p[1])
for l in open("veri/trmor/trmor2018.train", encoding="utf-8"):
    w = l.split("\t")[0]
    if not w.startswith("<") and re.search(r"\d", w):
        out.add(w.strip())
print("\n".join(sorted(out)))
