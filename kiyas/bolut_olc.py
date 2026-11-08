"""Bölütleyici kıyası: UD test bölümlerinde kelime ve cümle sınırları.
Kelime: her cümlenin `# text` satırı bölünür, altın parçalarla (çok sözcüklü token yüzeyi) karşılaştırılır.
Cümle: bütün `# text` satırları boşlukla birleşip bölünür, cümle sonları karşılaştırılır (boşluksuz
karakter sayısı konumu). Ölçüt kesinlik, duyarlılık, F1.
Kullanım: python3 kiyas/bolut_olc.py veri/ud/BOUN-test.conllu ..."""
import os, subprocess, sys, tempfile

KOK = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ARAC = {
    "kokek": ["target/release/examples/bolut"],
    "akana-core 0.10": ["kiyas/target/release/akana_bolut"],
    "Zemberek 0.17.1": ["java", "-cp", "veri/lib/*", "kiyas/ZemberekBolut.java"],
}


def oku(yol):
    cumleler = []
    metin, toklar, son_mwt = None, [], 0
    for s in open(yol, encoding="utf-8"):
        s = s.rstrip("\n")
        if s.startswith("# text = "):
            metin = s[9:]
        elif not s:
            if metin is not None and toklar:
                cumleler.append((metin, toklar))
            metin, toklar, son_mwt = None, [], 0
        elif not s.startswith("#"):
            p = s.split("\t")
            if "-" in p[0]:
                son_mwt = int(p[0].split("-")[1])
                toklar.append(p[1])
            elif "." not in p[0] and int(p[0]) > son_mwt:
                toklar.append(p[1])
    return cumleler


def araliklar(metin, toklar):
    """Parçaların boşluksuz karakter aralıkları; hizalanamazsa None."""
    duz = "".join(metin.split())
    r, i = set(), 0
    for t in toklar:
        t = "".join(t.split())
        if not duz.startswith(t, i):
            return None
        r.add((i, i + len(t)))
        i += len(t)
    return r if i == len(duz) else None


def prf(d, a, b):
    k, s = d / max(a, 1), d / max(b, 1)
    return k, s, 2 * k * s / max(k + s, 1e-9)


def main():
    for yol in sys.argv[1:]:
        c = oku(os.path.join(KOK, yol))
        print(f"## {os.path.basename(yol)}: {len(c)} cümle")
        with tempfile.TemporaryDirectory() as d:
            ft, fm = os.path.join(d, "t"), os.path.join(d, "m")
            open(ft, "w", encoding="utf-8").write("\n".join(x[0] for x in c) + "\n")
            open(fm, "w", encoding="utf-8").write(" ".join(x[0] for x in c))
            for ad, kmt in ARAC.items():
                o = subprocess.run(kmt + ["tok", ft], cwd=KOK, capture_output=True, text=True).stdout.splitlines()
                o = [x for x in o if not x.startswith(("I|", "W|"))]
                dg = ta = al = atla = 0
                for (m, g), s in zip(c, o):
                    ag, ab = araliklar(m, g), araliklar(m, s.split("\t"))
                    if ag is None or ab is None:
                        atla += 1
                        continue
                    dg += len(ag & ab); ta += len(ab); al += len(ag)
                k = prf(dg, ta, al)
                o = subprocess.run(kmt + ["cumle", fm], cwd=KOK, capture_output=True, text=True).stdout.splitlines()
                o = [x for x in o if x.strip() and not x.startswith(("I|", "W|"))]
                say = lambda l: {sum(n for n in u[:i + 1]) for u in [[len("".join(x.split())) for x in l]] for i in range(len(l))}
                ag, ab = say([x[0] for x in c]), say(o)
                ck = prf(len(ag & ab), len(ab), len(ag))
                print(f"| {ad} | kelime F1 %{100*k[2]:.2f} (K %{100*k[0]:.2f} D %{100*k[1]:.2f}, {atla} atlandı) | "
                      f"cümle F1 %{100*ck[2]:.2f} (K %{100*ck[0]:.2f} D %{100*ck[1]:.2f}) |")


if __name__ == "__main__":
    main()
