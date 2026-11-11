import ast
import pathlib
import threading

import kokek

c = kokek.Cozumleyici()


def test_cozumle():
    a = c.cozumle("kitaplarımızdan")
    assert a[0].bolutleme == "kitap+lar+ımız+dan"
    assert a[0].kok == "kitap"
    assert a[0].tur == "Isim"
    assert a[0].ekler == [("A3pl", "lar"), ("P1pl", "ımız"), ("Abl", "dan")]
    assert c.cozumle("qwrtz") == []


def test_bolutleme():
    assert kokek.cumleler("Dr. Ali geldi. Gitti mi?") == ["Dr. Ali geldi.", "Gitti mi?"]
    p = kokek.parcalar("Şu Ankara'ya.")
    assert [x.metin for x in p] == ["Şu", "Ankara'ya", "."]
    assert (p[1].bas, p[1].son, p[1].tur) == (3, 12, "kelime")
    assert p[2].tur == "noktalama"


def test_metin_konumlar_ve_secim():
    m = "Çocuk yüzünü yıkadı. Ankara'ya 1923'te geldi, Xyzzy gördü."
    s = c.metin(m)
    assert len(s) == 2
    for cumle in s:
        for k in cumle:
            assert m[k.bas:k.son] == k.metin
    assert [k.kok for k in s[0]][:3] == ["çocuk", "yüz", "yıka"]
    w = {k.metin: k for k in s[1]}
    assert w["1923'te"].kok == "1923"
    assert w["Xyzzy"].kok is None and w["Xyzzy"].lemma == "xyzzy"
    assert w[","].kok is None and w[","].lemma is None
    assert c.metin("") == []
    assert [k.upos for k in s[0]][-2:] == ["VERB", "PUNCT"]
    assert w[","].upos == "PUNCT"


def test_cok_baytli_turkce_harf_konum_degismezi():
    m = (
        "  İstanbul'un ılık rüzgârı çağlayanlardan geçti…\n\n"
        "\"Öğrenciler şiirlerini ğ, ş, ü, ö, ç, ı, İ harfleriyle yazdı!\" dedi Dr. Çağrı.\t"
        "Son cümle kâğıt üstünde kaldı   "
    )
    parcalar = kokek.parcalar(m)
    assert len(parcalar) > 20
    onceki_son = 0
    for p in parcalar:
        assert p.bas >= onceki_son
        assert m[p.bas:p.son] == p.metin
        onceki_son = p.son

    cumle_sonuclari = c.metin(m)
    assert len(cumle_sonuclari) == 3
    onceki_kelime_son = 0
    for cumle in cumle_sonuclari:
        for k in cumle:
            assert k.bas >= onceki_kelime_son
            assert m[k.bas:k.son] == k.metin
            onceki_kelime_son = k.son


def test_sayi_adres_ve_noktalama_turleri():
    m = (
        "Cumhuriyet 1923'te kuruldu; 3,5 milyon kişi 5. yılda toplandı... "
        "Ayrıntılar https://ornek.gov.tr/rapor?yil=1923 adresinde, "
        "iletisim@kurum.org.tr ve #Cumhuriyet @arsiv kanallarında paylaşıldı!"
    )
    cumleler = c.metin(m)
    assert len(cumleler) == 2
    hepsi = [k for cumle in cumleler for k in cumle]
    for k in hepsi:
        assert m[k.bas:k.son] == k.metin

    sozluk = {k.metin: k for k in hepsi}
    assert sozluk["1923'te"].tur == "sayi"
    assert sozluk["1923'te"].kok == "1923"
    assert sozluk["3,5"].tur == "sayi"
    assert sozluk["5."].tur == "sayi"

    assert sozluk["https://ornek.gov.tr/rapor?yil=1923"].tur == "adres"
    assert sozluk["iletisim@kurum.org.tr"].tur == "adres"
    assert sozluk["#Cumhuriyet"].tur == "adres"
    assert sozluk["@arsiv"].tur == "adres"

    for isaret in [";", "...", ",", "!"]:
        assert sozluk[isaret].tur == "noktalama"
        assert sozluk[isaret].kok is None
        assert sozluk[isaret].lemma is None
        assert sozluk[isaret].upos == "PUNCT"


def test_toplu_cozumleme_ve_metin():
    kelimeler = ["kitaplarımızdan", "evlerinde", "1923'te", "qwrtz"]
    toplu_k = c.cozumle_toplu(kelimeler=kelimeler)
    tekil_k = [c.cozumle(k) for k in kelimeler]
    assert len(toplu_k) == len(kelimeler)
    for top, tek in zip(toplu_k, tekil_k):
        assert [(a.bolutleme, a.kok, a.tur, a.ekler) for a in top] == [
            (a.bolutleme, a.kok, a.tur, a.ekler) for a in tek
        ]
    assert c.cozumle_toplu([]) == []

    metinler = [
        "Doğadan ilham alan bakanlık, 1923'te kuruldu.",
        "İstanbul'dan İzmir'e 3,5 saatte gittik. Geri döndük!",
        "",
    ]
    toplu_m = c.metin_toplu(metinler=metinler)
    tekil_m = [c.metin(m) for m in metinler]
    assert len(toplu_m) == len(metinler)
    for m, top_belge, tek_belge in zip(metinler, toplu_m, tekil_m):
        assert len(top_belge) == len(tek_belge)
        for top_c, tek_c in zip(top_belge, tek_belge):
            assert [
                (k.metin, k.bas, k.son, k.tur, k.kok, k.lemma, k.upos) for k in top_c
            ] == [(k.metin, k.bas, k.son, k.tur, k.kok, k.lemma, k.upos) for k in tek_c]
            for k in top_c:
                assert m[k.bas:k.son] == k.metin
    assert c.metin_toplu([]) == []


def test_pep561_tip_bildirimleri():
    paket_dizini = pathlib.Path(kokek.__file__).resolve().parent
    py_typed = paket_dizini / "py.typed"
    pyi_dosya = paket_dizini / "__init__.pyi"
    assert py_typed.is_file()
    assert pyi_dosya.is_file()

    agac = ast.parse(pyi_dosya.read_text(encoding="utf-8"))
    ust_adlar = {
        dugum.name
        for dugum in agac.body
        if isinstance(dugum, (ast.ClassDef, ast.FunctionDef))
    }
    assert {"Analiz", "Parca", "Kelime", "Cozumleyici", "parcalar", "cumleler"} <= ust_adlar

    coz_sinif = next(
        d for d in agac.body if isinstance(d, ast.ClassDef) and d.name == "Cozumleyici"
    )
    metotlar = {d.name for d in coz_sinif.body if isinstance(d, ast.FunctionDef)}
    assert {"__init__", "cozumle", "cozumle_toplu", "metin", "metin_toplu"} <= metotlar


def test_is_parcaciklari():
    sonuc = []
    t = [
        threading.Thread(
            target=lambda: sonuc.append(
                c.metin_toplu(["Evlerinde kaldılar.", "Kitaplarımızdan okuduk."])[0][0][0].kok
            )
        )
        for _ in range(8)
    ]
    [x.start() for x in t]
    [x.join() for x in t]
    assert sonuc == ["ev"] * 8
