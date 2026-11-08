"""Rakip kıyası: TrMor2018 (ai-ku, MIT) üstünde kokek, akana-core, Zemberek, zeyrek, zemberek-python.

Ölçütler (yalnız harf tokenları, token ağırlıklı):
- kapsam: en az bir çözümleme veren token oranı
- aday: elle seçilmiş (altın) kök aracın aday kökleri arasında
- seçim: aracın cümle içinde seçtiği kök altın kök (belirsizlik giderme), yalnız test bölümünde
  (cümle sırası % 10 == 9; kokek'in modeli kalan cümlelerden eğitildi, bkz. examples/egit.rs)
- hız: tekil kelime listesi, kelime/sn (tek çekirdek, `taskset`), yükleme süresi, en yüksek bellek

Altın kök Oflazer çözümlemesinin kökü; Zemberek sözlüğüyle kök adlandırması her yerde aynı değil
(ör. ödeme/öde), bu fark Zemberek tabanlı bütün araçlara eşit yansır.
Alan dışı: `python3 kiyas/olc.py ud veri/ud/BOUN-test.conllu [...]` UD ağaç bankalarının LEMMA
sütunuyla ölçer (seçim bütün cümlelerde; çok sözcüklü token yüzeyiyle, ilk alt sözcüğün lemmasıyla).
Kullanım: python3 kiyas/olc.py  (önce: cd kiyas && cargo build --release)"""
import os, re, subprocess, sys, time

KOK = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VERI = os.path.join(KOK, "veri", "kiyas")
TRMOR = os.path.join(KOK, "veri", "trmor", "trmor2018.train")
ORNEK_KELIME, ORNEK_CUMLE = 5000, 300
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
    cumleler, cumle = [], []
    for satir in open(TRMOR, encoding="utf-8"):
        satir = satir.rstrip("\n")
        if satir.startswith("<S "):
            cumle = []
        elif satir.startswith("</S>"):
            if cumle:
                cumleler.append(cumle)
        elif not satir.startswith("<"):
            p = satir.split("\t")
            altin = norm(p[1].split("+")[0]) if HARF.match(p[0]) and len(p) > 1 else None
            cumle.append((p[0], altin))
    return cumleler


def oku_ud(yollar):
    cumleler = []
    for yol in yollar:
        cumle, atla = [], set()
        for satir in open(yol, encoding="utf-8"):
            satir = satir.rstrip("\n")
            if not satir:
                if cumle:
                    cumleler.append(cumle)
                cumle, atla = [], set()
                continue
            if satir.startswith("#"):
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
        if cumle:
            cumleler.append(cumle)
    return [[(w, norm(l) if l and HARF.match(w) else None) for w, l, _ in c] for c in cumleler]


ARACLAR = {
    "kokek": ["kiyas/target/release/kiyas", "{kip}", "kokek", "{girdi}"],
    "kokek (lemma)": ["kiyas/target/release/kiyas", "{kip}", "kokek-lemma", "{girdi}"],
    "akana-core 0.10": ["kiyas/target/release/kiyas", "{kip}", "akana", "{girdi}"],
    "Zemberek 0.17.1 (Java)": ["java", "-Xmx2g", "-cp", "veri/lib/*", "kiyas/Zemberek.java", "{kip}", "{girdi}"],
    "zemberek-python": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "zemberek-python",
                        "--with", "setuptools<81", "python", "-I", "kiyas/python_arac.py", "zemberek-python",
                        "{kip}", "{girdi}"],
    "zeyrek": ["uv", "run", "-q", "--no-project", "--python", "3.11", "--with", "zeyrek", "python", "-I",
               "kiyas/python_arac.py", "zeyrek", "{kip}", "{girdi}"],
}
PYTHON = {"zemberek-python", "zeyrek"}


def calistir(arac, kip, girdi):
    komut = ["/usr/bin/time", "-f", "BELLEK_KB=%M", "taskset", "-c", "3"]
    komut += [x.format(kip=kip, girdi=girdi) for x in ARACLAR[arac]]
    env = dict(os.environ, NLTK_DATA=os.path.join(KOK, "veri", "nltk"))
    r = subprocess.run(komut, cwd=KOK, capture_output=True, text=True, env=env)
    olcu = dict(re.findall(r"(\w+)=([\d.]+)", r.stderr))
    if "sure_s" not in olcu:
        sys.exit(f"{arac} {kip} başarısız:\n{r.stderr[-2000:]}")
    return r.stdout.splitlines(), {k: float(v) for k, v in olcu.items()}


def main():
    os.makedirs(VERI, exist_ok=True)
    ud = len(sys.argv) > 2 and sys.argv[1] == "ud"
    cumleler = oku_ud(sys.argv[2:]) if ud else oku()
    tekil = list(dict.fromkeys(w for c in cumleler for w, a in c if a))
    sayac = {}
    for c in cumleler:
        for w, a in c:
            if a:
                sayac[(w, a)] = sayac.get((w, a), 0) + 1
    dosyalar = {}
    test = cumleler if ud else [c for i, c in enumerate(cumleler) if i % 10 == 9]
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
    for arac in ARACLAR:
        ad = "ornek" if arac in PYTHON else "tam"
        kf, sf, kelimeler, cl = dosyalar[ad]
        print(f"... {arac}", file=sys.stderr)
        cikti, o = calistir(arac, "aday", kf)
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
        dogru = say = 0
        for c, secim in zip(cl, cikti_s):
            secim = secim.split(" ")
            if len(secim) != len(c):
                continue  # aracın kendi bölütlemesi tutmadı
            for (w, a), k in zip(c, secim):
                if a:
                    say += 1
                    dogru += a in varyant(k) if k else 0
        satirlar.append((arac, ad, o, toplam, kapsam, aday, dogru, say, len(kelimeler), o_s))
    print("| Araç | Veri | Kapsam | Aday içinde | Seçim (test) | Hız (kelime/sn) | Cümle hızı (token/sn) | Yükleme | Bellek |")
    print("|---|---|---|---|---|---|---|---|---|")
    for arac, ad, o, toplam, kapsam, aday, dogru, say, nk, o_s in satirlar:
        print(f"| {arac} | {'örneklem' if ad == 'ornek' else 'tam'} | %{100*kapsam/toplam:.2f} | "
              f"%{100*aday/toplam:.2f} | %{100*dogru/max(say,1):.2f} ({say} token) | "
              f"{nk/o['sure_s']:,.0f} | {o_s['kelime']/o_s['sure_s']:,.0f} | {o['yukleme_ms']:,.0f} ms | {o['BELLEK_KB']/1024:,.0f} MB |")


if __name__ == "__main__":
    main()
