"""Kapalı sınıf kökleri için aday kelime listesi: kök + ek kalıpları (bütün uyum biçimleriyle).
Adayların çoğu geçersizdir; hangisinin geçerli olduğuna Zemberek (tools/Altin.java) karar verir.
Kullanım: python3 tools/kapali_aday.py > veri/altin-0.20.1/kapali_kelimeler.txt"""
import glob, itertools, re

EKLI = {"Num", "Postp", "Ques", "Det"}
ESIZ = {"Adv", "Conj", "Interj", "Dup"}
# A: a/e, I: ı/i/u/ü, D: d/t, C: c/ç; y kaynaştırması kalıpta yazılı.
KALIPLAR = """lAr lArI sI I yI yA A nA dA ndA dAn ndAn lA ylA In nIn cA ydI ymIş yIm sIn yIz sInIz
DIr ydIm ydIn ydIk ydInIz ydIlAr ymIşIm ymIşsIn ymIşIz ymIşlAr ysA lIk lIğI lIğA msI ImsI m n mIz nIz
mA mE lArA lArdA lArdAn lArI lArIn sInA sIndA sIndAn sInI sInIn ydIysA DIrlAr lArDIr yken CA ncI
şAr ncIsI ncIyA ncIdA lIktA ydIlAr ymIşsInIz DIm DIn""".split()
SECENEK = {"A": "ae", "I": "ıiuü", "D": "dt", "C": "cç"}

def acilim(kalip):
    parcalar = [SECENEK.get(c, c) for c in kalip]
    return {"".join(p) for p in itertools.product(*parcalar)}

kokler = {}
for yol in sorted(glob.glob("data/zemberek/*.dict")):
    for satir in open(yol, encoding="utf-8"):
        m = re.match(r"^(\S+)\s*\[P:\s*(\w+)", satir)
        if m and m.group(2) in EKLI | ESIZ:
            kok = m.group(1).lower()
            kokler[kok] = kokler.get(kok, set()) | {m.group(2)}

ekler = set().union(*(acilim(k) for k in KALIPLAR))
cikti = set()
for kok, turler in kokler.items():
    cikti.add(kok)
    if turler & EKLI or kok in ("öyle", "böyle", "şöyle"):
        cikti.update(kok + e for e in ekler)
    else:
        cikti.update(kok + e for e in ("lAr", "yA", "dA", "ydI"))  # olumsuz örnek
cikti = {c.replace("A", "a").replace("I", "ı").replace("D", "d").replace("C", "c") for c in cikti}
print("\n".join(sorted(cikti)))
