"""UPOS doğruluğu kıyası: UD ağaç bankalarında kokek ve rakipler (`kiyas/upos_arac.py`, `ZemberekUpos.java`,
`akana_upos`). Her dosyanın ilk 300 cümlesi, noktalama dahil bütün tokenlar. Çok sözcüklü token aralık
satırının yüzeyiyle, altın UPOS ilk alt sözcükten. Zemberek ve akana eşlemesi yaklaşıktır.
Kullanım: python3 kiyas/upos_olc.py veri/ud/BOUN-test.conllu ... (önce: cd kiyas && cargo build --release)
Ortam: ARAC=stanza,kokek (virgüllü, araç adında geçen parça), CEKIRDEK=5."""
import os, re, subprocess, sys, tempfile

KOK = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SINIR = 300


def uv(arac, *paketler):
    komut = ["uv", "run", "-q", "--no-project", "--python", "3.11"]
    for p in paketler:
        komut += ["--with", p]
    return komut + ["python", "-I", "kiyas/upos_arac.py", arac, "{girdi}"]


Z018_DIR = os.path.expanduser("~/.cache/kokek-deney/zemberek-0.18.0")


def ikili_bul(varsayilan):
    ctd = os.environ.get("CARGO_TARGET_DIR")
    if ctd:
        for alt in (os.path.join(ctd, "release", "examples", os.path.basename(varsayilan)),
                    os.path.join(ctd, "release", os.path.basename(varsayilan))):
            if os.path.exists(alt):
                return alt
    return varsayilan


ARACLAR = {
    "kokek": [ikili_bul("target/release/examples/upos_cikti"), "{girdi}"],
    "akana-core 0.11": [ikili_bul("kiyas/target/release/akana_upos"), "{girdi}"],
    "Zemberek 0.17.1 (Java)": ["java", "-Xmx2g", "-cp", "veri/lib/*", "kiyas/ZemberekUpos.java", "{girdi}"],
    **({"Zemberek 0.18.0 (Java)": ["java", "-Xmx2g", "-cp", f"{Z018_DIR}/*", "kiyas/ZemberekUpos.java", "{girdi}"]}
       if os.path.isdir(Z018_DIR) else {}),
    "Stanza 1.15 (UD IMST)": uv("stanza", "stanza==1.15.0", "torch==2.15.0", "numpy==2.4.6", "huggingface-hub==2.4.0"),
    "spaCy tr_core_news_md": uv("spacy", "spacy==3.8.18",
                                "https://huggingface.co/turkish-nlp-suite/tr_core_news_md/resolve/main/"
                                "tr_core_news_md-1.0-py3-none-any.whl"),
    "VNLP 0.2.4 (evaluate)": uv("vnlp", "vngrs-nlp==0.2.4"),
    "Trankit 1.1 (UD IMST)": uv("trankit", "trankit==1.1.2", "torch==2.0.1", "transformers==4.39.3", "tokenizers==0.15.2",
                                 "huggingface_hub==0.25.2", "numpy==1.26.4"),
}


def oku(satirlar, sinir=SINIR):
    """CoNLL-U satırlarından [[yüzey, upos], ...] cümleleri."""
    cumleler, cumle, son = [], [], 0
    for s in [*satirlar, ""]:
        s = s.rstrip("\n")
        if not s:
            if cumle:
                cumleler.append(cumle)
            cumle, son = [], 0
            if len(cumleler) == sinir:
                break
        elif not s.startswith("#"):
            p = s.split("\t")
            if "-" in p[0]:
                son = int(p[0].split("-")[1])
                cumle.append([p[1], None])
            elif "." in p[0]:
                continue
            elif int(p[0]) > son:
                cumle.append([p[1], p[3]])
            elif cumle[-1][1] is None:
                cumle[-1][1] = p[3]
    return cumleler


assert oku(["# x", "1-2\tevde\t_\t_", "1\tev\tev\tNOUN", "2\tde\tde\tAUX", "3\tiyi\tiyi\tADJ", "3.1\ty\ty\tX", "", "1\ta\ta\tX"]) \
    == [[["evde", "NOUN"], ["iyi", "ADJ"]], [["a", "X"]]]


def calistir(arac, girdi):
    komut = ["taskset", "-c", os.environ.get("CEKIRDEK", "5")] + [x.format(girdi=girdi) for x in ARACLAR[arac]]
    # spaCy model tekerleğinin adı (1.0) içindeki sürümle (3.4.2) tutmuyor.
    env = dict(os.environ, UV_SKIP_WHEEL_FILENAME_CHECK="1")
    r = subprocess.run(komut, cwd=KOK, capture_output=True, text=True, env=env)
    olcu = dict(re.findall(r"(sure_s|kelime)=([\d.]+)", r.stderr))
    if r.returncode or "sure_s" not in olcu:
        print(f"{arac} başarısız:\n{r.stderr[-2000:]}", file=sys.stderr)
        return None, None
    return r.stdout.splitlines(), {k: float(v) for k, v in olcu.items()}


def main():
    secili = os.environ.get("ARAC")
    araclar = [a for a in ARACLAR
               if not secili or any(s.lower() in a.lower() for s in secili.split(","))]
    satirlar, olculemeyen = [], []
    for yol in sys.argv[1:]:
        veri = os.path.basename(yol).removesuffix(".conllu").removesuffix("-test")
        cumleler = oku(open(os.path.join(KOK, yol), encoding="utf-8"))
        with tempfile.TemporaryDirectory() as d:
            girdi = os.path.join(d, "girdi.txt")
            with open(girdi, "w", encoding="utf-8") as f:
                # Çıktı boşlukla bölünüyor; token içindeki boşluk satırı kaydırmasın.
                f.write("\n".join(" ".join("".join(w.split()) or "_" for w, _ in c) for c in cumleler) + "\n")
            for arac in araclar:
                print(f"... {veri}: {arac}", file=sys.stderr)
                cikti, o = calistir(arac, girdi)
                if cikti is None or len(cikti) != len(cumleler):
                    if cikti is not None:
                        print(f"{arac}: {len(cikti)} satır, beklenen {len(cumleler)}", file=sys.stderr)
                    olculemeyen.append(f"{arac} / {veri}")
                    continue
                dogru = say = atlanan = 0
                for c, etiket in zip(cumleler, cikti):
                    etiket = etiket.split(" ")
                    if len(etiket) != len(c):
                        atlanan += 1
                        continue
                    say += len(c)
                    dogru += sum(a == e for (_, a), e in zip(c, etiket))
                satirlar.append(f"| {arac} | {veri} | %{100*dogru/max(say,1):.2f} | {say} | "
                                f"{o['kelime']/o['sure_s']:,.0f} | {atlanan} |")
    print("| Araç | Veri | Doğruluk | Token | Token/sn | Atlanan cümle |")
    print("|---|---|---|---|---|---|")
    print("\n".join(satirlar))
    if olculemeyen:
        print(f"\nÖlçülemeyen: {', '.join(olculemeyen)}")


if __name__ == "__main__":
    main()
