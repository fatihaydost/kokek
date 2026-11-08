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


def test_is_parcaciklari():
    sonuc = []
    t = [threading.Thread(target=lambda: sonuc.append(c.cozumle("evlerinde")[0].kok)) for _ in range(8)]
    [x.start() for x in t]
    [x.join() for x in t]
    assert sonuc == ["ev"] * 8
