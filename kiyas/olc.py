"""Rakip kıyası: TrMor2018 (ai-ku, MIT) üstünde kokek, akana-core, Zemberek, zeyrek, zemberek-python.

Ölçütler (yalnız harf tokenları, token ağırlıklı):
- kapsam: en az bir çözümleme veren token oranı
- aday: elle seçilmiş (altın) kök aracın aday kökleri arasında
- seçim: aracın cümle içinde seçtiği kök altın kök (belirsizlik giderme), yalnız test bölümünde
  (`<DOC` belge sırası % 10 == 9, `BOLME=cumle` ile cümle sırası % 10 == 9; bkz. examples/egit.rs)
- hız: tekil kelime listesi, kelime/sn (tek çekirdek, `taskset`), yükleme süresi, en yüksek bellek

Altın kök Oflazer çözümlemesinin kökü; Zemberek sözlüğüyle kök adlandırması her yerde aynı değil
(ör. ödeme/öde), bu fark Zemberek tabanlı bütün araçlara eşit yansır.
Alan dışı: `python3 kiyas/olc.py ud veri/ud/BOUN-test.conllu [...]` UD ağaç bankalarının LEMMA
sütunuyla ölçer (seçim bütün cümlelerde; çok sözcüklü token yüzeyiyle, ilk alt sözcüğün lemmasıyla).
Kullanım: python3 kiyas/olc.py  (önce: cd kiyas && cargo build --release)"""
import atexit, os, re, shutil, subprocess, sys, tempfile, time

KOK = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VERI = os.path.join(KOK, "veri", "kiyas", os.environ.get("KOSU", ""))  # paralel koşu başına ayrı
TRMOR = os.path.join(KOK, "veri", "trmor", "trmor2018.train")
ORNEK_KELIME, ORNEK_CUMLE = 2000, 300
HARF = re.compile(r"^[^\W\d_]+(?:['’][^\W\d_]+)?$")


def norm(k):
    k = k.replace("I", "ı").replace("İ", "i").lower()
    for a, b in (("â", "a"), ("î", "i"), ("û", "u"), ("'", ""), ("’", ""), ("-", "")):
        k = k.replace(a, b)
    return k


def varyant(k):
    k = norm(k)
    return {k, k[:-3]} if k.endswith(("mak", "mek")) and len(k) > 3 else {k}


def oku():
    cumleler, cumle, belge = [], [], -1
    for satir in open(TRMOR, encoding="utf-8"):
        satir = satir.rstrip("\n")
        if satir.startswith(("<CORPUS", "<DOC")):
            assert "handtagged" not in satir.lower(), f"yasaklı veri: {satir}"
            if satir.startswith("<DOC"):
                belge += 1
        elif satir.startswith("<S "):
            cumle = []
        elif satir.startswith("</S>"):
            if cumle:
                cumleler.append((max(belge, 0), cumle))
        elif not satir.startswith("<"):
            p = satir.split("\t")
            altin = norm(p[1].split("+")[0]) if HARF.match(p[0]) and len(p) > 1 else None
            cumle.append((p[0], altin))
    return cumleler


def oku_ud_belgeli(yollar):
    kayitlar = []
    cumle_sira = 0
    son_belge_taban = 0
    for yol in yollar:
        satirlar = open(yol, encoding="utf-8").read().splitlines()
        newdoc_var = any(s.startswith("# newdoc") for s in satirlar)
        aktif_belge = son_belge_taban - 1
        cumle, atla = [], set()
        for satir in [*satirlar, ""]:
            if not satir:
                if cumle:
                    toklar = [(w, norm(l) if l and HARF.match(w) else None) for w, l, _ in cumle]
                    b_id = max(aktif_belge, son_belge_taban) if newdoc_var else (son_belge_taban + cumle_sira)
                    kayitlar.append((b_id, cumle_sira, toklar))
                    cumle_sira += 1
                cumle, atla = [], set()
                continue
            if satir.startswith("#"):
                if newdoc_var and satir.startswith("# newdoc"):
                    aktif_belge += 1
                continue
            p = satir.split("\t")
            if "-" in p[0]:
                a, b = map(int, p[0].split("-"))
                atla.update(str(i) for i in range(a + 1, b + 1))
                cumle.append([p[1], None, a])  # lemma ilk alt sözcükten
                continue
            if "." in p[0] or p[0] in atla:
                continue
            if cumle and cumle[-1][1] is None and cumle[-1][2] == int(p[0]):
                cumle[-1][1] = p[2]
                continue
            cumle.append([p[1], p[2], None])
        son_belge_taban = (kayitlar[-1][0] + 1) if kayitlar else 0
    return kayitlar


def oku_ud(yollar):
    return [c for _, _, c in oku_ud_belgeli(yollar)]


def ikili_bul(varsayilan):
    ctd = os.environ.get("CARGO_TARGET_DIR")
    if ctd:
        aday = os.path.join(ctd, "release", os.path.basename(varsayilan))
        if os.path.exists(aday):
            return aday
    return varsayilan


KIYAS_BIN = ikili_bul("kiyas/target/release/kiyas")
ONBELLEK_DIZIN = os.path.expanduser(
    os.environ.get("KOKEK_DENEY_ONBELLEK") or "~/.cache/kokek-deney"
)
Z018_DIR = os.path.join(ONBELLEK_DIZIN, "zemberek-0.18.0")
_ZEMBEREK_SINIF_CACHE = {}
_ZEMBEREK_ARACLAR = {
    "Zemberek 0.17.1 (Java)": ("0.17.1", False),
    "Zemberek 0.17.1 (Önbellekli)": ("0.17.1", True),
    "Zemberek 0.18.0 (Java)": ("0.18.0", False),
    "Zemberek 0.18.0 (Önbellekli)": ("0.18.0", True),
}


def zemberek_jar_cp(surum):
    if surum == "0.17.1":
        return os.path.join(KOK, "veri", "lib", "*")
    if surum == "0.18.0":
        return os.path.join(Z018_DIR, "*")
    raise ValueError(f"bilinmeyen Zemberek sürümü: {surum}")


def zemberek_derle(surum, sinif_adi="Zemberek", hedef_dizin=None):
    """`kiyas/<sinif_adi>.java` dosyasını ilgili Zemberek sürümü için ayrı dizine `javac` ile derler."""
    jar_cp = zemberek_jar_cp(surum)
    if hedef_dizin is None:
        anahtar = (surum, sinif_adi)
        if anahtar in _ZEMBEREK_SINIF_CACHE:
            return _ZEMBEREK_SINIF_CACHE[anahtar]
        sinif_dizini = tempfile.mkdtemp(prefix=f"kokek-zemberek-{surum}-{sinif_adi}-")
        atexit.register(shutil.rmtree, sinif_dizini, True)
    else:
        sinif_dizini = hedef_dizin
        os.makedirs(sinif_dizini, exist_ok=True)
    kaynak = os.path.join(KOK, "kiyas", f"{sinif_adi}.java")
    subprocess.run(
        ["javac", "-cp", jar_cp, "-d", sinif_dizini, kaynak],
        cwd=KOK,
        check=True,
    )
    cp = f"{sinif_dizini}:{jar_cp}"
    if hedef_dizin is None:
        _ZEMBEREK_SINIF_CACHE[(surum, sinif_adi)] = (sinif_dizini, cp)
    return sinif_dizini, cp


def zemberek_komutu(
    surum,
    kip,
    girdi,
    *,
    onbellekli=False,
    heap="-Xmx2g",
    kaynak_baslatici=False,
    sinif_dizini=None,
):
    """Önceden derlenmiş sınıf (`javac`) veya eski kaynak-başlatıcı (`Zemberek.java`) komutu döndürür."""
    ek = ["cached"] if onbellekli else []
    if kaynak_baslatici:
        return ["java", heap, "-cp", zemberek_jar_cp(surum), "kiyas/Zemberek.java", kip, girdi, *ek]
    if sinif_dizini is not None:
        cp = f"{sinif_dizini}:{zemberek_jar_cp(surum)}"
    else:
        _, cp = zemberek_derle(surum, "Zemberek")
    return ["java", heap, "-cp", cp, "Zemberek", kip, girdi, *ek]

ARACLAR = {
    "kokek": [KIYAS_BIN, "{kip}", "kokek", "{girdi}"],
    "kokek (önbelleksiz)": [KIYAS_BIN, "{kip}", "kokek-onbelleksiz", "{girdi}"],
    "kokek (acgozlu)": [KIYAS_BIN, "{kip}", "kokek-acgozlu", "{girdi}"],
    "kokek (lemma)": [KIYAS_BIN, "{kip}", "kokek-lemma", "{girdi}"],
    "kokek (UD zero-shot)": [KIYAS_BIN, "{kip}", "kokek-ud-kok", "{girdi}"],
    "kokek (UD zero-shot, önbelleksiz)": [KIYAS_BIN, "{kip}", "kokek-ud-kok-onbelleksiz", "{girdi}"],
    "akana-core 0.12": [KIYAS_BIN, "{kip}", "akana", "{girdi}"],
    "Zemberek 0.17.1 (Java)": ["java", "-Xmx2g", "-cp", "veri/lib/*", "kiyas/Zemberek.java", "{kip}", "{girdi}"],
    "Zemberek 0.17.1 (Önbellekli)": ["java", "-Xmx2g", "-cp", "veri/lib/*", "kiyas/Zemberek.java", "{kip}", "{girdi}", "cached"],
    **({"Zemberek 0.18.0 (Java)": ["java", "-Xmx2g", "-cp", f"{Z018_DIR}/*", "kiyas/Zemberek.java", "{kip}", "{girdi}"],
        "Zemberek 0.18.0 (Önbellekli)": ["java", "-Xmx2g", "-cp", f"{Z018_DIR}/*", "kiyas/Zemberek.java", "{kip}", "{girdi}", "cached"]}
       if os.path.isdir(Z018_DIR) else {}),
    "zemberek-python": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "zemberek-python==0.2.3",
                        "--with", "antlr4-python3-runtime==4.8", "--with", "setuptools<81", "python", "-I", "kiyas/python_arac.py", "zemberek-python",
                        "{kip}", "{girdi}"],
    "zeyrek": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "zeyrek==0.1.3", "python", "-I",
               "kiyas/python_arac.py", "zeyrek", "{kip}", "{girdi}"],
    "Stanza 1.15 (UD IMST)": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "stanza==1.15.0", "--with", "torch==2.15.0", "--with", "numpy==2.4.6", "--with", "huggingface-hub==2.4.0", "python", "-I",
                              "kiyas/python_arac.py", "stanza", "{kip}", "{girdi}"],
    "spaCy tr_core_news_md": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "spacy==3.8.18",
                              "--with", "https://huggingface.co/turkish-nlp-suite/tr_core_news_md/resolve/main/"
                              "tr_core_news_md-1.0-py3-none-any.whl", "python", "-I", "kiyas/python_arac.py",
                              "spacy", "{kip}", "{girdi}"],
    "Snowball (kök kesici)": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "snowballstemmer==3.1.1",
                              "python", "-I", "kiyas/python_arac.py", "snowball", "{kip}", "{girdi}"],
    "VNLP 0.2.4 (evaluate)": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "vngrs-nlp==0.2.4",
                              "python", "-I", "kiyas/python_arac.py", "vnlp", "{kip}", "{girdi}"],
    "Trankit 1.1 (UD IMST)": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "trankit==1.1.2", "--with", "torch==2.0.1", "--with", "transformers==4.39.3", "--with", "tokenizers==0.15.2", "--with", "huggingface_hub==0.25.2", "--with", "numpy==1.26.4",
                              "python", "-I", "kiyas/python_arac.py", "trankit", "{kip}", "{girdi}"],
    "trnlp 0.2.3": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "trnlp==0.2.3a0", "python", "-I",
                    "kiyas/python_arac.py", "trnlp", "{kip}", "{girdi}"],
    "lemmaturk 0.1": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "lemmaturk==0.1.0", "python", "-I",
                      "kiyas/python_arac.py", "lemmaturk", "{kip}", "{girdi}"],
}
PYTHON = {"VNLP 0.2.4 (evaluate)", "Trankit 1.1 (UD IMST)", "trnlp 0.2.3", "lemmaturk 0.1","zemberek-python", "zeyrek", "Stanza 1.15 (UD IMST)", "spaCy tr_core_news_md"}


def calistir(arac, kip, girdi, cekirdek=None, kaynak_baslatici=None):
    if cekirdek is None:
        cekirdek = os.environ.get("CEKIRDEK", "3")  # paralel koşularda her veri seti ayrı çekirdekte
    komut = ["/usr/bin/time", "-f", "BELLEK_KB=%M"]
    if cekirdek:
        komut += ["taskset", "-c", str(cekirdek)]
    if arac in _ZEMBEREK_ARACLAR:
        surum, onb = _ZEMBEREK_ARACLAR[arac]
        kb = (
            os.environ.get("ZEMBEREK_KAYNAK_BASLATICI") == "1"
            if kaynak_baslatici is None
            else bool(kaynak_baslatici)
        )
        heap = os.environ.get("ZEMBEREK_HEAP", "-Xmx2g")
        komut += zemberek_komutu(surum, kip, girdi, onbellekli=onb, heap=heap, kaynak_baslatici=kb)
    else:
        komut += [x.format(kip=kip, girdi=girdi) for x in ARACLAR[arac]]
    # spaCy model tekerleğinin adı (1.0) içindeki sürümle (3.4.2) tutmuyor.
    env = dict(os.environ, NLTK_DATA=os.path.join(KOK, "veri", "nltk"), UV_SKIP_WHEEL_FILENAME_CHECK="1")
    r = subprocess.run(komut, cwd=KOK, capture_output=True, text=True, env=env)
    olcu = dict(re.findall(r"(\w+)=([\d.]+)", r.stderr))
    if "sure_s" not in olcu:
        print(f"{arac} {kip} başarısız:\n{r.stderr[-2000:]}", file=sys.stderr)
        return None, None
    return r.stdout.splitlines(), {k: float(v) for k, v in olcu.items()}


ARAC_SLUG = {
    "kokek": "kokek",
    "kokek (önbelleksiz)": "kokek_onbelleksiz",
    "kokek (acgozlu)": "kokek_acgozlu",
    "kokek (lemma)": "kokek_lemma",
    "kokek (UD zero-shot)": "kokek_ud_zeroshot",
    "kokek (UD zero-shot, önbelleksiz)": "kokek_ud_zeroshot_onbelleksiz",
    "akana-core 0.12": "akana",
    "Zemberek 0.17.1 (Java)": "zemberek_017",
    "Zemberek 0.17.1 (Önbellekli)": "zemberek_017_cached",
    "Zemberek 0.18.0 (Java)": "zemberek_018",
    "Zemberek 0.18.0 (Önbellekli)": "zemberek_018_cached",
}


def main():
    os.makedirs(VERI, exist_ok=True)
    ud = len(sys.argv) > 2 and sys.argv[1] == "ud"
    if ud:
        kayitli = oku_ud_belgeli(sys.argv[2:])
        cumleler = [c for _, _, c in kayitli]
        test_kayitli = kayitli
    else:
        belgeli = oku()
        cumleler = [c for _, c in belgeli]
        if os.environ.get("BOLME") == "cumle":
            test_kayitli = [(b, i, c) for i, (b, c) in enumerate(belgeli) if i % 10 == 9]
        else:
            test_kayitli = [(b, i, c) for i, (b, c) in enumerate(belgeli) if b % 10 == 9]
    test = [c for _, _, c in test_kayitli]
    tekil = list(dict.fromkeys(w for c in cumleler for w, a in c if a))
    sayac = {}
    for c in cumleler:
        for w, a in c:
            if a:
                sayac[(w, a)] = sayac.get((w, a), 0) + 1
    dosyalar = {}
    for ad, kelimeler, cl in (("tam", tekil, test), ("ornek", tekil[:ORNEK_KELIME], test[:ORNEK_CUMLE])):
        k = os.path.join(VERI, f"kelimeler_{ad}.txt")
        s = os.path.join(VERI, f"cumleler_{ad}.txt")
        open(k, "w", encoding="utf-8").write("\n".join(kelimeler) + "\n")
        open(s, "w", encoding="utf-8").write("\n".join(" ".join(w for w, _ in c) for c in cl) + "\n")
        dosyalar[ad] = (k, s, kelimeler, cl)
    yuk = os.getloadavg()[0]
    print(f"{'UD ' + ' '.join(os.path.basename(y) for y in sys.argv[2:]) if ud else 'TrMor2018'}: {len(cumleler)} cümle, {sum(sayac.values())} harf tokenı, {len(tekil)} tekil kelime; "
          f"yük ortalaması {yuk:.1f}\n", file=sys.stderr)
    satirlar = []
    vektor_npz = os.environ.get("VEKTOR_NPZ")
    vektor_onek = os.environ.get("VEKTOR_ONEK", "d1")
    tam_belge_ids = [b for b, _, c in test_kayitli for _, a in c if a]
    tam_cumle_ids = [ci for _, ci, c in test_kayitli for _, a in c if a]
    arac_vektorleri = {}
    secili = os.environ.get("ARAC")  # virgülle ayrılmış araç adları; yoksa hepsi
    for arac in ARACLAR:
        if secili and arac not in secili.split(","):
            continue
        # HEPSI_ORNEK=1: hızlı araçlar da Python araçlarıyla aynı cümlelerde ölçülür.
        ad = "ornek" if arac in PYTHON or os.environ.get("HEPSI_ORNEK") else "tam"
        kf, sf, kelimeler, cl = dosyalar[ad]
        print(f"... {arac}", file=sys.stderr)
        cikti, o = calistir(arac, "aday", kf)
        if cikti is None:
            continue
        adaylar = {}
        for satir in cikti:
            w, _, r = satir.partition("\t")
            adaylar[w] = set().union(*(varyant(x) for x in r.split(",") if x)) if r else set()
        # Token ağırlıklı kapsam ve aday doğruluğu (aracın gördüğü kelimelerle).
        kel = set(kelimeler)
        toplam = kapsam = aday = 0
        for (w, a), n in sayac.items():
            if w in kel:
                toplam += n
                kapsam += n * bool(adaylar.get(w))
                aday += n * (a in adaylar.get(w, ()))
        cikti_s, o_s = calistir(arac, "cumle", sf)
        if cikti_s is None:
            continue
        dogru = say = 0
        ikili = []
        for idx_c, c in enumerate(cl):
            secim_satir = cikti_s[idx_c] if idx_c < len(cikti_s) else ""
            secim = secim_satir.split(" ") if secim_satir else []
            if len(secim) != len(c):
                ikili.extend(0 for _, a in c if a)
                continue  # aracın kendi bölütlemesi tutmadı
            for (w, a), k in zip(c, secim):
                if a:
                    say += 1
                    ok = 1 if (k and a in varyant(k)) else 0
                    dogru += ok
                    ikili.append(ok)
        if ad == "tam" and vektor_npz:
            slug = ARAC_SLUG.get(arac, re.sub(r"[^a-z0-9]+", "_", arac.lower()).strip("_"))
            assert len(ikili) == len(tam_cumle_ids), f"{arac}: {len(ikili)} != {len(tam_cumle_ids)}"
            arac_vektorleri[f"{vektor_onek}__{slug}"] = ikili
        satirlar.append((arac, ad, o, toplam, kapsam, aday, dogru, say, len(kelimeler), o_s))
    if vektor_npz and arac_vektorleri:
        import numpy as np
        os.makedirs(os.path.dirname(os.path.abspath(vektor_npz)), exist_ok=True)
        np.savez_compressed(
            vektor_npz,
            **{
                f"{vektor_onek}__belge_id": np.asarray(tam_belge_ids, dtype=np.int32),
                f"{vektor_onek}__cumle_id": np.asarray(tam_cumle_ids, dtype=np.int32),
                **{k: np.asarray(v, dtype=np.uint8) for k, v in arac_vektorleri.items()},
            },
        )
    print("| Araç | Veri | Kapsam | Aday içinde | Seçim (test) | Hız (kelime/sn) | Cümle hızı (token/sn) | Yükleme | Bellek |")
    print("|---|---|---|---|---|---|---|---|---|")
    for arac, ad, o, toplam, kapsam, aday, dogru, say, nk, o_s in satirlar:
        print(f"| {arac} | {'örneklem' if ad == 'ornek' else 'tam'} | %{100*kapsam/toplam:.2f} | "
              f"%{100*aday/toplam:.2f} | %{100*dogru/max(say,1):.2f} ({say} token) | "
              f"{nk/o['sure_s']:,.0f} | {o_s['kelime']/o_s['sure_s']:,.0f} | {o['yukleme_ms']:,.0f} ms | {o['BELLEK_KB']/1024:,.0f} MB |")


if __name__ == "__main__":
    main()
