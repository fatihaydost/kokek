import ast
import pathlib
import sqlite3
import threading

import kokek

c = kokek.Cozumleyici()


def test_cozumle_ve_son_tur():
    a = c.cozumle("kitaplarımızdan")
    assert a[0].bolutleme == "kitap+lar+ımız+dan"
    assert a[0].kok == "kitap"
    assert a[0].tur == "Isim"
    assert a[0].son_tur == "Isim"
    assert a[0].ekler == [("A3pl", "lar"), ("P1pl", "ımız"), ("Abl", "dan")]
    assert c.cozumle("qwrtz") == []

    onemli = next(x for x in c.cozumle("önemli") if x.kok == "önem")
    assert onemli.tur == "Isim"
    assert onemli.son_tur == "Sifat"

    temizlesti = next(x for x in c.cozumle("temizleşti") if x.kok == "temiz")
    assert temizlesti.tur == "Sifat"
    assert temizlesti.son_tur == "Fiil"

    okuyanlar = next(x for x in c.cozumle("okuyanlar") if x.kok == "oku" and ("PresPart", "yan") in x.ekler)
    assert okuyanlar.tur == "Fiil"
    assert okuyanlar.son_tur == "Sifat"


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


def test_ozel_sozluk_ve_ascii_esnek_kip():
    assert c.cozumle("Solva") == []
    assert c.cozumle("Veltor") == []
    assert c.cozumle("çörçilokların") == []

    ozel = kokek.Cozumleyici(
        sozluk="Solva [P:Prop]\nVeltor [P:Prop]\nçörçilok\nkökekle [P:Verb]"
    )
    assert ozel.kok_sayisi == c.kok_sayisi + 4
    assert any(a.bolutleme == "solva+dan" for a in ozel.cozumle("Solva'dan"))
    assert any(a.kok == "veltor" and a.tur == "Ozel" for a in ozel.cozumle("Veltor"))
    assert any(a.kok == "solva" and a.tur == "Ozel" for a in ozel.cozumle("Solva"))
    assert any(a.bolutleme == "çörçilok+u" for a in ozel.cozumle("çörçiloğu"))
    assert any(a.bolutleme == "kökekle+di+k" for a in ozel.cozumle("kökekledik"))

    eklenen = ozel.sozluk_ekle("şirketdaş\nçörçilok")
    assert eklenen == 1
    assert any(
        a.bolutleme == "şirketdaş+lar+ımız"
        for a in ozel.cozumle_ascii("sirketdaslarimiz")
    )

    assert any(a.bolutleme == "ışık+tan" for a in c.cozumle_ascii("isiktan"))
    assert any(a.bolutleme == "gönül+ümüz+den" for a in c.cozumle_ascii("gonlumuzden"))

    ascii_metin = (
        "Ogrencilerimiz sirketin e-postasina kisa yanit yazdi, kitabini isikta okudu."
    )
    esnek_sonuc = c.metin(ascii_metin, esnek=True)
    assert len(esnek_sonuc) == 1
    for k in esnek_sonuc[0]:
        assert ascii_metin[k.bas:k.son] == k.metin
    assert [k.kok for k in esnek_sonuc[0]] == [
        "öğrenci",
        "şirket",
        "eposta",
        "kısa",
        "yanıt",
        "yaz",
        None,
        "kitap",
        "ışık",
        "oku",
        None,
    ]
    kelimeler = {k.metin: k for k in esnek_sonuc[0]}
    assert kelimeler["kitabini"].lemma == "kitap"
    assert kelimeler["kisa"].upos == "ADJ"
    assert kelimeler["yazdi"].upos == "VERB"

    toplu_esnek = c.metin_toplu([ascii_metin, "Cok iyi oldu!"], esnek=True)
    assert len(toplu_esnek) == 2
    assert [k.kok for k in toplu_esnek[0][0]] == [k.kok for k in esnek_sonuc[0]]
    assert [k.kok for k in toplu_esnek[1][0]] == ["çok", "iyi", "ol", None]

    gozluk_cumle = c.metin("yeni gozluk aldi.", esnek=True)[0]
    assert gozluk_cumle[1].kok == "gözlük"
    assert gozluk_cumle[1].lemma == "gözlük"
    assert gozluk_cumle[1].upos == "NOUN"

    onlarin_cumle = c.metin("Onlarin kitabini aldi.", esnek=True)[0]
    assert [ek[0] for ek in onlarin_cumle[1].analiz.ekler] == ["P3sg", "Acc"]

    senin_cumle = c.metin("Senin kitabini aldin.", esnek=True)[0]
    assert [ek[0] for ek in senin_cumle[1].analiz.ekler] == ["P2sg", "Acc"]

    artisla_cumle = c.metin("Bu artisla onemli karar alindi.", esnek=True)[0]
    assert artisla_cumle[1].kok == "art"
    assert artisla_cumle[1].lemma == "artış"


def test_toplu_cozumleme_ve_metin():
    kelimeler = ["kitaplarımızdan", "evlerinde", "1923'te", "qwrtz"]
    toplu_k = c.cozumle_toplu(kelimeler=kelimeler)
    tekil_k = [c.cozumle(k) for k in kelimeler]
    assert len(toplu_k) == len(kelimeler)
    for top, tek in zip(toplu_k, tekil_k):
        assert [(a.bolutleme, a.kok, a.tur, a.son_tur, a.ekler) for a in top] == [
            (a.bolutleme, a.kok, a.tur, a.son_tur, a.ekler) for a in tek
        ]
    assert c.cozumle_toplu([]) == []

    ascii_kelimeler = ["isiktan", "gonlumuzden"]
    toplu_ascii = c.cozumle_toplu(ascii_kelimeler, esnek=True)
    assert any(a.kok == "ışık" for a in toplu_ascii[0])
    assert any(a.kok == "gönül" for a in toplu_ascii[1])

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
            ] == [(k.metin, k.bas, k.bas + len(k.metin), k.tur, k.kok, k.lemma, k.upos) for k in tek_c]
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
    ust_adlar: set[str] = set()
    for dugum in agac.body:
        if isinstance(dugum, (ast.ClassDef, ast.FunctionDef)):
            ust_adlar.add(dugum.name)
        elif isinstance(dugum, ast.AnnAssign) and isinstance(dugum.target, ast.Name):
            ust_adlar.add(dugum.target.id)
        elif isinstance(dugum, ast.Assign):
            for h in dugum.targets:
                if isinstance(h, ast.Name):
                    ust_adlar.add(h.id)

    assert {
        "Analysis",
        "ConlluMwtSpan",
        "ConlluSentence",
        "ConlluToken",
        "Normalizer",
        "NormalizedSentence",
        "Span",
        "SpanEdit",
        "SpellSuggestion",
        "Suggestion",
        "Token",
        "Analyzer",
        "tokenize",
        "sentences",
        "fallback_root",
        "syllabify",
        "syllabify_strict",
        "Analiz",
        "Cozumleyici",
        "Kelime",
        "Normallestirici",
        "Oneri",
        "Parca",
        "baglamli_oner",
        "cumleler",
        "normallestir",
        "parcalar",
        "turkcelestir",
        "yazim_kontrol",
        "yedek_arama_koku",
    } <= ust_adlar
    assert "fallback_root" in kokek.__all__
    assert "yedek_arama_koku" in kokek.__all__
    assert "syllabify" in kokek.__all__
    assert "Suggestion" in kokek.__all__
    assert "Oneri" in kokek.__all__
    assert "ConlluSentence" in kokek.__all__
    assert "ConlluToken" in kokek.__all__
    assert "ConlluMwtSpan" in kokek.__all__
    assert "Normalizer" in kokek.__all__
    assert "NormalizedSentence" in kokek.__all__
    assert "SpanEdit" in kokek.__all__
    assert "SpellSuggestion" in kokek.__all__
    assert "Normallestirici" in kokek.__all__
    assert "turkcelestir" in kokek.__all__
    assert "normallestir" in kokek.__all__
    assert "yazim_kontrol" in kokek.__all__
    assert "baglamli_oner" in kokek.__all__

    oneri_sinif = next(
        d for d in agac.body if isinstance(d, ast.ClassDef) and d.name == "Suggestion"
    )
    oneri_uyeler = {d.name for d in oneri_sinif.body if isinstance(d, ast.FunctionDef)}
    assert {"word", "kelime", "distance", "mesafe", "__repr__"} <= oneri_uyeler

    analiz_sinif = next(
        d for d in agac.body if isinstance(d, ast.ClassDef) and d.name == "Analysis"
    )
    analiz_uyeler = {d.name for d in analiz_sinif.body if isinstance(d, ast.FunctionDef)}
    assert {
        "root",
        "stem",
        "dictionary_form",
        "lemma",
        "pos",
        "derived_pos",
        "morphemes",
        "segmentation",
        "ud_feats",
        "ud_feats_str",
        "format",
        "kok",
        "govde",
        "sozluk",
        "tur",
        "son_tur",
        "ekler",
        "bolutleme",
    } <= analiz_uyeler

    coz_sinif = next(
        d for d in agac.body if isinstance(d, ast.ClassDef) and d.name == "Analyzer"
    )
    metotlar = {d.name for d in coz_sinif.body if isinstance(d, ast.FunctionDef)}
    assert {
        "__init__",
        "mode",
        "root_count",
        "add_dictionary",
        "reset_dictionary",
        "analyze",
        "analyze_ascii",
        "analyze_batch",
        "analyze_text",
        "analyze_text_batch",
        "to_conllu",
        "to_conllu_sentences",
        "root",
        "stem",
        "search_roots",
        "search_roots_batch",
        "search_stems",
        "search_stems_batch",
        "generate",
        "attach",
        "syllabify",
        "split_compound",
        "restore_diacritics",
        "suggest",
        "oner",
        "kok_sayisi",
        "sozluk_ekle",
        "sozluk_sifirla",
        "cozumle",
        "cozumle_ascii",
        "cozumle_toplu",
        "metin",
        "metin_toplu",
        "kok",
        "govde",
        "arama_kokleri",
        "arama_kokleri_toplu",
        "arama_govdeleri",
        "arama_govdeleri_toplu",
    } <= metotlar

    norm_sinif = next(
        d for d in agac.body if isinstance(d, ast.ClassDef) and d.name == "Normalizer"
    )
    norm_metotlar = {d.name for d in norm_sinif.body if isinstance(d, ast.FunctionDef)}
    assert {
        "__init__",
        "deasciify",
        "normalize",
        "normalize_detailed",
        "check_spelling",
        "suggest",
        "suggest_in_context",
        "turkcelestir",
        "normallestir",
        "normallestir_detayli",
        "yazim_kontrol",
        "oner",
        "baglamli_oner",
    } <= norm_metotlar

    span_edit_sinif = next(
        d for d in agac.body if isinstance(d, ast.ClassDef) and d.name == "SpanEdit"
    )
    assert {
        "__init__",
        "source_start",
        "source_end",
        "source",
        "target",
        "op",
        "__eq__",
        "__repr__",
    } <= {d.name for d in span_edit_sinif.body if isinstance(d, ast.FunctionDef)}

    norm_sent_sinif = next(
        d for d in agac.body if isinstance(d, ast.ClassDef) and d.name == "NormalizedSentence"
    )
    assert {"__init__", "text", "edits", "__eq__", "__str__", "__repr__"} <= {
        d.name for d in norm_sent_sinif.body if isinstance(d, ast.FunctionDef)
    }

    spell_sugg_sinif = next(
        d for d in agac.body if isinstance(d, ast.ClassDef) and d.name == "SpellSuggestion"
    )
    assert {"__init__", "word", "kelime", "distance", "mesafe", "score", "puan", "__eq__", "__repr__"} <= {
        d.name for d in spell_sugg_sinif.body if isinstance(d, ast.FunctionDef)
    }


def test_ingilizce_birincil_api_ve_govde_kipi():
    assert kokek.Cozumleyici is kokek.Analyzer
    assert kokek.Analiz is kokek.Analysis
    assert kokek.Kelime is kokek.Token
    assert kokek.Parca is kokek.Span

    analyzer = kokek.Analyzer(dictionary="Solva [P:Prop]\nkökekle [P:Verb]")
    assert analyzer.root_count == analyzer.kok_sayisi == c.root_count + 2
    assert analyzer.add_dictionary("çörçilok") == 1

    spans = kokek.tokenize("1. Dünya Savaşı bitti. Yeni dönem başladı.")
    assert kokek.sentences("1. Dünya Savaşı bitti. Yeni dönem başladı.") == [
        "1. Dünya Savaşı bitti.",
        "Yeni dönem başladı.",
    ]
    assert spans[0].text == "1." and spans[0].kind == "number" and spans[0].tur == "sayi"
    assert kokek.fallback_root("Angular'da") == "angular"
    assert kokek.fallback_root("Docker'la") == "docker"

    analyses = analyzer.analyze("gözlüğüm")
    gozluk = next(a for a in analyses if a.root == "göz" and ("P1sg", "üm") in a.morphemes)
    assert gozluk.stem == gozluk.govde == "gözlük"
    assert gozluk.pos == "Noun" and gozluk.derived_pos == "Noun"
    assert gozluk.tur == "Isim" and gozluk.son_tur == "Isim"
    assert gozluk.segmentation == "göz+lüğ+üm"
    assert gozluk.morphemes == [("Ness", "lüğ"), ("P1sg", "üm")]

    for kelime, beklenen_kok, beklenen_govde in [
        ("başkanlıktan", "başkan", "başkanlık"),
        ("kulaklığım", "kulak", "kulaklık"),
        ("okuyucular", "oku", "okuyucu"),
        ("önemlidir", "önem", "önemli"),
        ("temizleşti", "temiz", "temizleş"),
        ("gözlükler", "gözlük", "gözlük"),
        ("bakanlığın", "bakanlık", "bakanlık"),
        ("vatandaşlarımız", "vatandaş", "vatandaş"),
        ("kitaplarımızdan", "kitap", "kitap"),
        ("okuyamadım", "oku", "oku"),
    ]:
        assert analyzer.root(kelime) == beklenen_kok
        assert analyzer.stem(kelime) == beklenen_govde
        assert analyzer.govde(kelime) == beklenen_govde

    assert analyzer.stem("gozlugum", flexible=True) == "gözlük"
    assert analyzer.govde("baskanligin", esnek=True) == "başkanlık"
    assert analyzer.stem("Turkiye'den", flexible=True) == "türkiye"
    assert analyzer.stem("Istanbul'dan", flexible=True) == "istanbul"
    assert analyzer.stem("2023'un", flexible=True) == "2023"
    assert analyzer.stem("...") is None

    cumle = analyzer.analyze_text("Kulaklığımı başkanlıktan aldım.")[0]
    assert [(t.text, t.root, t.stem, t.lemma, t.upos) for t in cumle[:3]] == [
        ("Kulaklığımı", "kulak", "kulaklık", "kulaklık", "NOUN"),
        ("başkanlıktan", "başkan", "başkanlık", "başkanlık", "NOUN"),
        ("aldım", "al", "al", "al", "VERB"),
    ]
    assert cumle[0].analysis is not None and cumle[0].analysis.stem == "kulaklık"

    assert analyzer.search_roots("Yeni kulaklıklar başkanlıktan geldi.") == [
        "yeni",
        "kulak",
        "başkan",
        "gel",
    ]
    assert analyzer.search_stems("Yeni kulaklıklar başkanlıktan geldi.") == [
        "yeni",
        "kulaklık",
        "başkanlık",
        "gel",
    ]
    assert analyzer.arama_govdeleri("yeni kulakliklar baskanliktan geldi.", esnek=True) == [
        "yeni",
        "kulaklık",
        "başkanlık",
        "gel",
    ]
    belgeler = ["Kulaklığım masada.", "Başkanlığın kararı."]
    assert analyzer.search_stems_batch(belgeler) == [
        ["kulaklık", "masa"],
        ["başkanlık", "karar"],
    ]
    assert analyzer.arama_govdeleri_toplu(metinler=belgeler) == [
        ["kulaklık", "masa"],
        ["başkanlık", "karar"],
    ]


def test_arama_kokleri_ve_tek_terim_kok():
    assert c.kok("kitaplarımızdan") == "kitap"
    assert c.kok("Dockerdan") == "docker"
    assert c.kok("claude") == "claude"
    assert c.kok("1923'te") == "1923"
    assert c.kok("isiktan", esnek=True) == "ışık"
    assert c.kok("gonlumuzden", esnek=True) == "gönül"
    assert c.kok("...") is None
    assert c.kok("") is None
    assert c.kok("   ") is None
    assert c.kok("https://ornek.tr") is None
    assert c.kok("iletisim@ornek.tr", esnek=True) is None

    assert kokek.yedek_arama_koku("Dockerdan") == "docker"
    assert kokek.yedek_arama_koku("Docker'dan") == "docker"
    assert kokek.yedek_arama_koku("podcastleri") == "podcast"
    assert kokek.yedek_arama_koku("claude") == "claude"

    # BM25 terim sıklığı (TF) korunumu ve OOV yedek kökü; metin() içindeki Kelime.kok OOV'de None kalır
    assert c.metin("Dockerdan indirdik.")[0][0].kok is None
    assert c.arama_kokleri("Kitap aldı, kitabı okudu.") == ["kitap", "al", "kitap", "oku"]
    assert c.arama_kokleri("yeni gozluk aldi.", esnek=True) == ["yeni", "gözlük", "al"]
    assert c.arama_kokleri("Dockerdan 2 konteyner https://ornek.tr...") == [
        "docker",
        "2",
        "konteyner",
    ]
    assert c.arama_kokleri("") == []
    assert c.arama_kokleri("...") == []

    kulliyat = (
        "Kitap aldı, kitabı okudu.",
        "Dockerdan konteyner indirdik.",
        "",
    )
    assert c.arama_kokleri_toplu(kulliyat) == [c.arama_kokleri(b) for b in kulliyat]
    ascii_sorgular = ["isiktan", "yeni gozluk aldi."]
    assert c.arama_kokleri_toplu(ascii_sorgular, esnek=True) == [
        c.arama_kokleri(s, esnek=True) for s in ascii_sorgular
    ]
    assert c.arama_kokleri_toplu([]) == []


def test_sqlite_fts5_tam_metin_arama():
    belgeler = [
        (1, "Kitap aldı, kitabı okudu ve kitapları rafa dizdi."),
        (2, "Kitap kulübünde çay içildi ve uzun sohbet edildi."),
        (3, "Akşam karanlığında ışıklarımızdan süzülen parıltı odayı aydınlattı."),
        (4, "Yeni gözlüklerini çalışma masasının üstüne bıraktı."),
        (5, "Dockerdan konteyner imajı indirdik, claude aracını kurduk."),
    ]

    vt = sqlite3.connect(":memory:")
    try:
        vt.execute(
            "CREATE VIRTUAL TABLE arama USING fts5(kimlik UNINDEXED, ozgun, kokler, tokenize='unicode61')"
        )
        vt.executemany(
            "INSERT INTO arama(kimlik, ozgun, kokler) VALUES (?, ?, ?)",
            [(kimlik, metin, " ".join(c.arama_kokleri(metin))) for kimlik, metin in belgeler],
        )

        def fts_ara(sorgu: str) -> list[int]:
            ifade = " ".join(c.arama_kokleri(sorgu, esnek=True))
            if not ifade:
                return []
            satirlar = vt.execute(
                "SELECT kimlik FROM arama WHERE kokler MATCH ? ORDER BY bm25(arama)",
                (ifade,),
            ).fetchall()
            return [int(s[0]) for s in satirlar]

        assert fts_ara("isiktan") == [3]
        assert fts_ara("yeni gozluk") == [4]
        assert fts_ara("docker") == [5]
        assert fts_ara("claude") == [5]
        assert fts_ara("kitaplarimizdan") == [1, 2]
        assert fts_ara("...") == []
    finally:
        vt.close()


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


def test_v03_english_literals_and_tr_compat():
    text = "Ankara'ya 1923'te https://ornek.tr adresinden geldi!"
    spans = kokek.tokenize(text)
    by_text = {s.text: s for s in spans}
    assert by_text["Ankara'ya"].kind == "word" and by_text["Ankara'ya"].tur == "kelime"
    assert by_text["1923'te"].kind == "number" and by_text["1923'te"].tur == "sayi"
    assert by_text["https://ornek.tr"].kind == "address" and by_text["https://ornek.tr"].tur == "adres"
    assert by_text["!"].kind == "punctuation" and by_text["!"].tur == "noktalama"

    toks = {t.text: t for t in c.analyze_text(text)[0]}
    assert toks["Ankara'ya"].kind == "word" and toks["Ankara'ya"].tur == "kelime"
    assert toks["1923'te"].kind == "number" and toks["1923'te"].tur == "sayi"
    assert toks["https://ornek.tr"].kind == "address" and toks["https://ornek.tr"].tur == "adres"
    assert toks["!"].kind == "punctuation" and toks["!"].tur == "noktalama"

    onemli = next(a for a in c.analyze("önemli") if a.root == "önem")
    assert onemli.pos == "Noun" and onemli.derived_pos == "Adjective"
    assert onemli.tur == "Isim" and onemli.son_tur == "Sifat"

    ankara = next(a for a in c.analyze("Ankara'ya") if a.root == "ankara")
    assert ankara.pos == "ProperNoun" and ankara.tur == "Ozel"

    geldi = next(a for a in c.analyze("geldi") if a.root == "gel")
    assert geldi.pos == "Verb" and geldi.tur == "Fiil"
    assert geldi.ud_feats["Tense"] == "Past"
    assert geldi.ud_feats["Polarity"] == "Pos"
    assert "Tense=Past" in geldi.ud_feats_str

    kitap = c.analyze("kitaplarımızdan")[0]
    assert kitap.ud_feats == {
        "Case": "Abl",
        "Number": "Plur",
        "Number[psor]": "Plur",
        "Person": "3",
        "Person[psor]": "1",
    }
    assert kitap.ud_feats_str == "Case=Abl|Number=Plur|Number[psor]=Plur|Person=3|Person[psor]=1"


def test_v03_generate_attach_helpers_mode_and_reset():
    strict = kokek.Analyzer()
    flex = kokek.Analyzer(mode="flexible")
    assert strict.mode == "strict"
    assert flex.mode == "flexible"
    assert any(a.root == "ışık" for a in flex.analyze("isiktan"))
    assert flex.root("baskanliktan") == "başkan"
    assert flex.stem("baskanliktan") == "başkanlık"
    assert flex.stem("gozlugum") == "gözlük"
    assert strict.analyze("isiktan", mode="flexible") != []

    # Bidirectional morphological generation
    assert strict.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"]) == ["kitaplarımızdan"]
    assert strict.generate("kitap", "Noun", ["Acc"]) == ["kitabı"]
    assert strict.generate("git", "Verb", ["Prog1", "A1sg"]) == ["gidiyorum"]
    assert strict.generate("ben", "Pronoun", ["Dat"]) == ["bana"]
    assert strict.generate("kendi", "Pronoun", ["P1sg"]) == ["kendim"]

    # Smart Turkish dynamic suffixing (`attach`)
    assert strict.attach("1923", "Loc") == "1923'te"
    assert strict.attach("TBMM", "Dat") == "TBMM'ye"
    assert strict.attach("kitap", "A3pl+P1pl+Abl") == "kitaplarımızdan"
    assert strict.attach("kitap", ["A3pl", "P1pl", "Abl"]) == "kitaplarımızdan"
    assert strict.attach("Ankara", "da") == "Ankara'da"
    assert strict.attach("Ankara", "da", apostrophe="never") == "Ankarada"
    assert strict.attach("ev", "Loc", apostrophe="always") == "ev'de"
    assert strict.attach("Van", "Loc", pos="ProperNoun") == "Van'da"

    # Syllabification, compound splitting, diacritic restoration
    assert kokek.syllabify("kitaplarımızdan") == ["ki", "tap", "la", "rı", "mız", "dan"]
    assert strict.syllabify("kitaplarımızdan") == ["ki", "tap", "la", "rı", "mız", "dan"]
    assert kokek.syllabify_strict("kitap") == ["ki", "tap"]
    assert strict.split_compound("zeytinyağından") == ["zeytin", "yağ"]
    assert strict.split_compound("bilgisayar") == ["bilgi", "sayar"]
    assert strict.split_compound("kitap") is None
    restored = strict.restore_diacritics("Ogrenciler kitabini isikta okudu.")
    assert "Öğrenciler" in restored and "ışıkta" in restored

    # O(1) dictionary overlay reset
    custom = kokek.Analyzer(dictionary="çörçilok\nSolva [P:Prop]")
    base_count = strict.root_count
    assert custom.root_count == base_count + 2
    assert custom.analyze("çörçiloğu") != []
    custom.reset_dictionary()
    assert custom.root_count == base_count
    assert custom.analyze("çörçiloğu") == []


def test_v03_error_mapping_value_errors():
    def expect_value_error(fn):
        try:
            fn()
        except ValueError:
            return
        raise AssertionError("expected ValueError")

    expect_value_error(lambda: kokek.Analyzer(mode="bogus"))
    expect_value_error(lambda: kokek.Analyzer(dictionary="foo", sozluk="bar"))
    expect_value_error(lambda: kokek.Analyzer(dictionary="broken [P:NoSuchPos]"))
    expect_value_error(lambda: c.add_dictionary("broken [unclosed"))
    expect_value_error(lambda: c.analyze("kitap", mode="bogus"))
    expect_value_error(lambda: c.analyze_text("kitap", flexible=True, mode="strict"))
    expect_value_error(lambda: c.analyze_text("kitap", flexible=True, esnek=False))
    expect_value_error(lambda: c.generate("qwrtzxyz", "Noun", ["Loc"]))
    expect_value_error(lambda: c.generate("kitap", "NoSuchPos", ["Loc"]))
    expect_value_error(lambda: c.generate("kitap", "Noun", ["NoSuchMorpheme"]))
    expect_value_error(lambda: c.generate("kitap", "Noun", ["Prog1"]))
    expect_value_error(lambda: c.attach("kitap", "NoSuchSuffix"))
    expect_value_error(lambda: c.attach("kitap", "Loc", apostrophe="maybe"))
    expect_value_error(lambda: c.attach("kitap", "Loc", pos="NoSuchPos"))


def test_v03_informal_mode():
    strict = kokek.Analyzer()
    flex = kokek.Analyzer(mode="flexible")
    inf = kokek.Analyzer(mode="informal")
    assert inf.mode == "informal"

    # Strict & Flexible isolation
    for w in ("yapcam", "geliyom", "çooook", "tmm", "deil"):
        assert strict.analyze(w) == []
        assert flex.analyze(w) == []
        assert inf.analyze(w) != []
        assert strict.analyze(w, mode="informal") != []
        assert strict.cozumle(w, mode="informal") != []
    assert not any(a.root == "git" and a.pos == "Verb" for a in strict.analyze("gidicem"))
    assert not any(a.root == "selam" for a in strict.analyze("slm"))

    assert any(a.root == "git" and a.pos == "Verb" for a in inf.analyze("gidicem"))
    assert any(a.root == "gel" and a.pos == "Verb" for a in inf.analyze("geliyom"))
    assert any(a.root == "çok" for a in inf.analyze("çooook"))
    assert any(a.root == "şey" for a in inf.analyze("herşey"))
    assert any(a.root == "selam" for a in inf.analyze("slm"))

    # Formal homograph & protected social-media token preservation
    assert any(a.root == "kitap" and a.pos == "Noun" for a in inf.analyze("kitap"))
    assert any(a.root == "git" and a.pos == "Verb" for a in inf.analyze("giderim"))
    assert inf.analyze("#gidicem") == []
    assert inf.analyze("@kullanici") == []
    assert inf.root("#gidicem") is None
    assert inf.stem("@kullanici") is None

    # root / stem / search_roots / search_stems with mode="informal"
    assert strict.root("gidicem", mode="informal") == "git"
    assert strict.stem("geliyom", mode="informal") == "gel"
    assert inf.root("çooook") == "çok"
    assert inf.stem("slm") == "selam"
    assert strict.search_roots("herşey çok güzeeeel olcak", mode="informal") == [
        "her",
        "şey",
        "çok",
        "güzel",
        "ol",
    ]
    assert strict.search_stems("teşekküüürler, herşey güzeeeel olcak", mode="informal") == [
        "teşekkür",
        "her",
        "şey",
        "güzel",
        "ol",
    ]

    # analyze_text (multi-word expansion + char offset bounds + UD lemma/UPOS)
    text = "Herşey çok güzeeeel olcak #gidicem @kullanici!"
    sents = strict.analyze_text(text, mode="informal")
    assert len(sents) == 1
    toks = sents[0]
    assert [t.text for t in toks] == ["Her", "şey", "çok", "güzeeeel", "olcak", "#gidicem", "@kullanici", "!"]
    assert toks[0].root == "her"
    assert toks[1].root == "şey"
    assert (toks[0].start, toks[0].end) == (toks[1].start, toks[1].end)
    assert text[toks[0].start : toks[0].end] == "Herşey"
    assert toks[3].root == "güzel"
    assert toks[4].root == "ol" and toks[4].upos == "VERB"
    assert toks[5].kind == "address" and toks[5].analysis is None
    assert toks[6].kind == "address" and toks[6].analysis is None
    for t in toks:
        assert 0 <= t.start <= t.end <= len(text)

    # Informal surface restoration
    assert inf.restore_diacritics("Herşey çok güzeeeel olcak!") == "Her şey çok güzel olacak!"
    assert inf.restore_diacritics("Elektrik direği devrildi.") == "Elektrik direği devrildi."


def test_v03_suggest():
    assert kokek.Oneri is kokek.Suggestion

    # Valid word fast path (`distance == 0.0`) + Suggestion/Oneri fields & repr
    ok = c.suggest("kitap")
    assert len(ok) == 1
    assert isinstance(ok[0], kokek.Suggestion)
    assert ok[0].word == ok[0].kelime == "kitap"
    assert ok[0].distance == ok[0].mesafe == 0.0
    assert "kitap" in repr(ok[0])

    # Diacritic restoration
    goz = c.suggest("gozlugum")
    assert goz[0].word == "gözlüğüm" and 0.0 < goz[0].distance <= 0.75
    ist = c.suggest("Istanbul'dan")
    assert ist[0].word == "İstanbul'dan"

    # 1-edit (transposition, deletion, insertion)
    assert c.suggest("ktiap")[0].word == "kitap"
    assert c.suggest("bilgisayr")[0].word == "bilgisayar"
    assert c.suggest("kitapp")[0].word == "kitap"

    # Q-keyboard neighbor
    assert c.suggest("türkiyr")[0].word == "türkiye"
    assert c.suggest("geluyprum")[0].word == "geliyorum"

    # 2-edit
    assert c.suggest("ögretmn")[0].word == "öğretmen"
    kitab = c.suggest("kıtab", 5)
    assert any(s.word == "kitap" for s in kitab[:2])

    # Casing & apostrophe preservation
    assert c.suggest("Kitablar")[0].word == "Kitaplar"
    assert c.suggest("TURKIYR")[0].word == "TÜRKİYE"
    ank = c.suggest("Ankra'dan", 5)
    assert any(s.word == "Ankara'dan" for s in ank[:2])
    assert c.suggest("1923'ta")[0].word == "1923'te"

    # Turkish alias `oner()` & `max_results` bounds
    oner_res = c.oner("ktiap", 3)
    assert len(oner_res) <= 3 and oner_res[0].kelime == "kitap"
    assert c.suggest("ktiap", 0) == []
    assert c.oner("kitap", 0) == []
    assert c.suggest("") == []
    assert c.suggest("...") == []

    # Custom overlay dictionary suggestions
    ozel = kokek.Analyzer(dictionary="Solva [P:Prop]\nçörçilok")
    assert ozel.suggest("Solva")[0].distance == 0.0
    assert ozel.suggest("Solvaa")[0].word == "Solva"
    assert ozel.suggest("çörçilk")[0].word == "çörçilok"
    assert ozel.suggest("çörçiloklrdan")[0].word == "çörçiloklardan"

    # Multithreaded GIL-release safety
    results: list[tuple[str, str]] = []
    lock = threading.Lock()

    def worker():
        s1 = c.suggest("ktiap", 5)[0].word
        s2 = c.oner("gozlugum", 5)[0].kelime
        with lock:
            results.append((s1, s2))

    threads = [threading.Thread(target=worker) for _ in range(8)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    assert results == [("kitap", "gözlüğüm")] * 8


def test_v04_analysis_format_styles() -> None:
    kitap = next(a for a in c.analyze("kitaplarımızdan") if a.root == "kitap" and a.pos == "Noun")
    assert kitap.format() == "[kitap:Noun] kitap:Noun+lar:A3pl+ımız:P1pl+dan:Abl"
    assert kitap.format("zemberek") == "[kitap:Noun] kitap:Noun+lar:A3pl+ımız:P1pl+dan:Abl"
    assert kitap.format("oflazer") == "kitap+Noun+A3pl+P1pl+Abl"
    assert kitap.format("oflazer94") == "kitap+Noun+A3pl+P1pl+Abl"
    assert kitap.format("oflazer-sak") == "kitap+Noun+A3pl+P1pl+Abl"
    assert kitap.format("oflazer-starlang") == "kitap+NOUN+A3PL+P1PL+ABL"
    assert kitap.format("apertium") == "kitap<n><pl><px1pl><abl>"
    assert kitap.format("unimorph") == "kitap\tkitaplarımızdan\tN;ABL;PL;PSS1P"
    assert kitap.format("leipzig") == "kitap-lar-ımız-dan\tkitap-PL-POSS.1PL-ABL"

    gelm = next(a for a in c.analyze("gelmeyecekmiş") if a.root == "gel" and a.pos == "Verb")
    assert gelm.format("oflazer") == "gel+Verb+Neg+Fut^DB+Verb+Zero+Narr+A3sg"
    assert gelm.format("oflazer-sak") == "gel+Verb+Neg+Fut+Narr+A3sg"

    # Surface casing preservation across analyze, analyze_batch, and analyze_text
    openai1 = next(a for a in c.analyze("OpenAI'nin") if a.pos == "ProperNoun")
    openai2 = next(a for a in c.analyze("OpenAI'ın") if a.pos == "ProperNoun")
    assert openai1.format("oflazer") == "OpenAI+Noun+Prop+A3sg+Pnon+Gen"
    assert openai2.format("oflazer") == "OpenAI+Noun+Prop+A3sg+Pnon+Gen"

    tbmm = next(a for a in c.analyze_batch(["TBMM'de"])[0] if a.pos == "Abbreviation")
    assert tbmm.format("oflazer") == "TBMM+Noun+Prop+A3sg+Pnon+Loc"

    tok_ankara = c.analyze_text("Ankara'ya geldi.")[0][0]
    assert tok_ankara.analysis is not None
    assert tok_ankara.analysis.format("oflazer") == "Ankara+Noun+Prop+A3sg+Pnon+Dat"

    # Invalid style -> ValueError
    for bad_style in ("bogus", "", "xml"):
        try:
            kitap.format(bad_style)  # type: ignore[arg-type]
        except ValueError:
            pass
        else:
            raise AssertionError(f"expected ValueError for style={bad_style!r}")


def test_v04_conllu_and_sentences_dataclasses() -> None:
    raw_conllu = c.to_conllu("Evdeki kitaplar başlıyorlarmış.")
    assert "# sent_id = 1\n" in raw_conllu
    assert "# text = Evdeki kitaplar başlıyorlarmış.\n" in raw_conllu
    assert "1-2\tEvdeki\t" in raw_conllu
    assert "4-5\tbaşlıyorlarmış\t" in raw_conllu

    sents = c.to_conllu_sentences("Evdeki kitaplar başlıyorlarmış.")
    assert len(sents) == 1
    s0 = sents[0]
    assert isinstance(s0, kokek.ConlluSentence)
    assert s0.sent_id == "1"
    assert s0.text == "Evdeki kitaplar başlıyorlarmış."
    assert s0.comments == []
    assert s0.to_conllu() == raw_conllu

    assert len(s0.mwt_spans) == 2
    mwt0 = s0.mwt_spans[0]
    assert isinstance(mwt0, kokek.ConlluMwtSpan)
    assert mwt0.start == 1 and mwt0.end == 2
    assert mwt0.form == "Evdeki"
    assert mwt0.misc is None

    assert [t.id for t in s0.tokens] == [1, 2, 3, 4, 5, 6]
    assert [t.form for t in s0.tokens] == ["Evde", "ki", "kitaplar", "başlıyorlar", "mış", "."]
    t0 = s0.tokens[0]
    assert isinstance(t0, kokek.ConlluToken)
    assert t0.lemma == "ev"
    assert t0.upos == "NOUN"
    assert t0.xpos != ""
    assert t0.feats.get("Case") == "Loc"
    assert "Case=Loc" in t0.feats_str
    assert t0.head is None
    assert t0.deprel is None
    assert t0.deps is None
    assert s0.tokens[-2].misc == "SpaceAfter=No" or s0.mwt_spans[-1].misc == "SpaceAfter=No"

    # MWT split modes ("copula-only", "none")
    sents_cop = c.to_conllu_sentences("Evdeki kitaplar başlıyorlarmış.", mwt="copula-only")
    assert len(sents_cop[0].mwt_spans) == 1
    assert sents_cop[0].mwt_spans[0].form == "başlıyorlarmış"

    sents_none = c.to_conllu_sentences("Evdeki kitaplar başlıyorlarmış.", "none")
    assert sents_none[0].mwt_spans == []
    assert [t.form for t in sents_none[0].tokens] == [
        "Evdeki",
        "kitaplar",
        "başlıyorlarmış",
        ".",
    ]

    # Round-trip parse_all preserving comments, deps, arbitrary feats, and with_dependencies
    fixture = (
        "# newdoc id = doc-1\n"
        "# sent_id = s42\n"
        "# text = Geldi.\n"
        "1\tGeldi\tgel\tVERB\tVerb\tAspect=Perf|Number=Sing|Person=3|Polarity=Pos|Polite=Infm|Tense=Past\t0\troot\t0:root\tSpaceAfter=No\n"
        "2\t.\t.\tPUNCT\tPunc\t_\t1\tpunct\t1:punct\t_\n\n"
    )
    parsed = kokek.ConlluSentence.parse_all(fixture)
    assert len(parsed) == 1
    ps = parsed[0]
    assert ps.comments == ["# newdoc id = doc-1"]
    assert ps.sent_id == "s42"
    assert ps.tokens[0].feats["Polite"] == "Infm"
    assert ps.tokens[0].head == 0
    assert ps.tokens[0].deprel == "root"
    assert ps.tokens[0].deps == "0:root"
    assert ps.tokens[0].misc == "SpaceAfter=No"
    assert kokek.ConlluSentence.parse_all(ps.to_conllu()) == [ps]

    attached = sents_none[0].with_dependencies([2, 3, 0, 3], ["amod", "nsubj", "root", "punct"])
    assert [t.head for t in attached.tokens] == [2, 3, 0, 3]
    assert [t.deprel for t in attached.tokens] == ["amod", "nsubj", "root", "punct"]

    # Degenerate inputs (empty, punctuation, emoji/URL)
    assert c.to_conllu("") == ""
    assert c.to_conllu_sentences("") == []
    deg = c.to_conllu_sentences("https://a.tr 🚀")
    assert len(deg) == 1 and [t.id for t in deg[0].tokens] == [1, 2]

    # Invalid mwt / malformed CoNLL-U / mismatched dependencies -> ValueError
    for bad_fn in (
        lambda: c.to_conllu("Evdeki.", mwt="bogus"),  # type: ignore[arg-type]
        lambda: c.to_conllu_sentences("Evdeki.", mwt=""),  # type: ignore[arg-type]
        lambda: kokek.ConlluSentence.parse_all("1\tbad\trow\n"),
        lambda: sents_none[0].with_dependencies([0], ["root"]),
    ):
        try:
            bad_fn()
        except ValueError:
            pass
        else:
            raise AssertionError("expected ValueError")


def _splice_char_edits(text: str, edits: "list[kokek.SpanEdit]") -> str:
    out: list[str] = []
    cursor = 0
    for e in edits:
        assert 0 <= cursor <= e.source_start <= e.source_end <= len(text)
        assert text[e.source_start : e.source_end] == e.source
        assert e.source != e.target
        out.append(text[cursor : e.source_start])
        out.append(e.target)
        cursor = e.source_end
    out.append(text[cursor:])
    return "".join(out)


def test_v05_normalizer_constructors_and_model_loading(tmp_path: pathlib.Path) -> None:
    from kokek import (
        NormalizedSentence,
        Normalizer,
        Normallestirici,
        SpanEdit,
        SpellSuggestion,
    )

    assert Normallestirici is Normalizer

    # Default offline embedded model load
    norm = Normalizer()
    assert norm.deasciify("iyi aksamlar") == "iyi akşamlar"

    # Shared Analyzer instance (custom overlay + live add_dictionary visibility)
    custom_analyzer = kokek.Analyzer(dictionary="çörçilok")
    shared_norm = Normalizer(analyzer=custom_analyzer)
    assert shared_norm.check_spelling("çörçilok")
    assert not norm.check_spelling("çörçilok")
    custom_analyzer.add_dictionary("denemelerce")
    assert shared_norm.check_spelling("denemelerce")

    # Explicit model_path load (both str and pathlib.Path) from KKN1 file
    repo_root = pathlib.Path(__file__).resolve().parents[2]
    kkn1_path = repo_root / "crates" / "kokek-norm" / "data" / "norm.kkn1"
    assert kkn1_path.is_file()

    from_str = Normalizer(model_path=str(kkn1_path))
    from_path = Normalizer(analyzer=c, model_path=kkn1_path)
    assert from_str.deasciify("iyi aksamlar") == "iyi akşamlar"
    assert from_path.normalize("tabiki evde kaldım") == "tabii ki evde kaldım"

    # Missing model_path -> FileNotFoundError (subclass of OSError)
    missing = tmp_path / "does_not_exist.kkn1"
    try:
        Normalizer(model_path=missing)
    except FileNotFoundError as exc:
        assert isinstance(exc, OSError)
    else:
        raise AssertionError("expected FileNotFoundError for missing model_path")

    # Corrupt / truncated / bad-magic KKN1 payloads -> ValueError
    empty_file = tmp_path / "empty.kkn1"
    empty_file.write_bytes(b"")
    bad_magic = tmp_path / "bad_magic.kkn1"
    bad_magic.write_bytes(b"NOPE" + b"\x00" * 300)
    corrupt_crc = tmp_path / "corrupt_crc.kkn1"
    raw = bytearray(kkn1_path.read_bytes())
    raw[-1] ^= 0xFF
    corrupt_crc.write_bytes(bytes(raw))

    for bad_file in (empty_file, bad_magic, corrupt_crc):
        try:
            Normalizer(model_path=bad_file)
        except ValueError:
            pass
        else:
            raise AssertionError(f"expected ValueError for corrupt model {bad_file.name}")

    # Direct dataclass construction & equality (snake_case canonical + PascalCase accepted)
    e1 = SpanEdit(0, 5, "ktiap", "kitap", "typo")
    e2 = SpanEdit(0, 5, "ktiap", "kitap", "Typo")
    assert e1 == e2
    assert e2.op == "typo"
    assert "typo" in repr(e1)
    for pascal, canonical in [
        ("Deascii", "deascii"),
        ("Elongation", "elongation"),
        ("InformalVerb", "informal_verb"),
        ("Shorthand", "shorthand"),
        ("Typo", "typo"),
        ("Split", "split"),
        ("Merge", "merge"),
        ("ProperCasing", "proper_casing"),
        ("Apostrophe", "apostrophe"),
    ]:
        e_pascal = SpanEdit(0, 1, "a", "b", pascal)  # type: ignore[arg-type]
        e_snake = SpanEdit(0, 1, "a", "b", canonical)  # type: ignore[arg-type]
        assert e_pascal == e_snake
        assert e_pascal.op == canonical
    ns = NormalizedSentence("kitap", [e1])
    assert ns.text == "kitap"
    assert ns.edits == [e1]
    assert str(ns) == "kitap"
    assert "kitap" in repr(ns)
    ss = SpellSuggestion("kitap", 0.5, 1.25)
    assert ss == SpellSuggestion("kitap", 0.5, 1.25)
    assert ss.word == ss.kelime == "kitap"
    assert ss.distance == ss.mesafe == 0.5
    assert ss.score == ss.puan == 1.25
    assert "kitap" in repr(ss)

    # Invalid SpanEdit op -> ValueError
    try:
        SpanEdit(0, 1, "a", "b", "bogus")  # type: ignore[arg-type]
    except ValueError:
        pass
    else:
        raise AssertionError("expected ValueError for invalid SpanEdit op")


def test_v05_normalizer_deasciify_and_options() -> None:
    from kokek import Normalizer

    norm = Normalizer(analyzer=c)
    assert norm.deasciify("") == ""
    assert norm.deasciify("iyi aksamlar") == "iyi akşamlar"
    assert norm.deasciify("Ogrenciler kitabini isikta okudu.") == "Öğrenciler kitabını ışıkta okudu."

    # Circumflex policies: preserve, restore, strip
    assert norm.deasciify("kâğıt", circumflex="preserve") == "kâğıt"
    assert norm.deasciify("ruzgar", circumflex="restore") == "rüzgâr"
    assert norm.deasciify("kağıt", circumflex="restore") == "kâğıt"
    assert norm.deasciify("kâğıt", circumflex="strip") == "kağıt"

    # Foreign-keep & known_words_only flags
    assert norm.deasciify("OpenAI ve Python", preserve_foreign=True) == "OpenAI ve Python"
    assert norm.deasciify("iyi aksamlar", known_words_only=True) == "iyi akşamlar"

    # Invalid circumflex policy -> ValueError
    for bad in ("bogus", "", "auto"):
        try:
            norm.deasciify("kagit", circumflex=bad)  # type: ignore[arg-type]
        except ValueError:
            pass
        else:
            raise AssertionError(f"expected ValueError for circumflex={bad!r}")


def test_v05_normalizer_normalize_detailed_and_char_offsets() -> None:
    from kokek import NormalizedSentence, Normalizer, SpanEdit

    norm = Normalizer(analyzer=c)

    # Multi-op normalization & option toggles
    assert norm.normalize("tabiki evde kaldım") == "tabii ki evde kaldım"
    assert norm.normalize("yardım sever") == "yardımsever"
    assert norm.normalize("çooook geliyom") == "çok geliyorum"
    assert norm.normalize("ktiap okudum") == "kitap okudum"
    assert norm.normalize("ktiap okudum", fix_typos=False) == "ktiap okudum"
    assert norm.normalize("yardım sever", split_and_merge=False) == "yardım sever"
    assert norm.normalize("çooook", expand_informal=False, fix_typos=False) == "çooook"
    assert norm.normalize("kagit", circumflex="restore") == "kâğıt"
    assert norm.normalize("kâğıt", circumflex="strip") == "kağıt"
    assert norm.normalize("openai", restore_casing=False, restore_apostrophe=False) == "openai"

    # Unchanged input emits zero edits
    clean = norm.normalize_detailed("evde kaldım")
    assert isinstance(clean, NormalizedSentence)
    assert clean.text == "evde kaldım"
    assert clean.edits == []

    # Empty / whitespace inputs
    assert norm.normalize_detailed("").edits == []
    assert norm.normalize_detailed("   \n\t  ").text == "   \n\t  "

    # Multi-byte Turkish characters + 4-byte emoji verify Python char-index splice-equivalence
    samples = [
        "Şehirde 🚀 iyi aksamlar! tabiki yardım sever çooook geliyom ktiap",
        "Öğrenci ğşüöçıİ tabiki evde kaldım, çooook güzel!",
        "iyi aksamlar #turkce https://ornek.tr/yol @kullanici :D tabiki",
    ]
    for text in samples:
        res = norm.normalize_detailed(text)
        assert isinstance(res, NormalizedSentence)
        for edit in res.edits:
            assert isinstance(edit, SpanEdit)
        assert _splice_char_edits(text, res.edits) == res.text
        assert (len(res.edits) == 0) == (res.text == text)

    # Verify specific SpanOp tags on multi-byte text with leading multi-byte prefix
    prefix_text = "Şehir 🚀 tabiki yardım sever çooook geliyom ktiap"
    det = norm.normalize_detailed(prefix_text)
    assert _splice_char_edits(prefix_text, det.edits) == det.text
    ops = {e.op for e in det.edits}
    assert {"split", "merge", "elongation", "informal_verb", "typo"} <= ops

    # Invalid circumflex policy on normalize / normalize_detailed -> ValueError
    for fn in (
        lambda: norm.normalize("kagit", circumflex="invalid"),  # type: ignore[arg-type]
        lambda: norm.normalize_detailed("kagit", circumflex="invalid"),  # type: ignore[arg-type]
    ):
        try:
            fn()
        except ValueError:
            pass
        else:
            raise AssertionError("expected ValueError for invalid circumflex")


def test_v05_normalizer_spelling_and_context() -> None:
    from kokek import Normalizer, SpellSuggestion

    norm = Normalizer(analyzer=c)

    # check_spelling
    assert norm.check_spelling("kitap")
    assert norm.check_spelling("Türkçede")
    assert norm.check_spelling("2026")
    assert not norm.check_spelling("ktiap")
    assert not norm.check_spelling("")
    assert not norm.check_spelling("   ")

    # Isolated suggest
    suggs = norm.suggest("ktiap", max_results=5)
    assert 1 <= len(suggs) <= 5
    assert isinstance(suggs[0], SpellSuggestion)
    assert suggs[0].word == "kitap"
    assert suggs[0].distance >= 0.0
    for i in range(len(suggs) - 1):
        assert suggs[i].score >= suggs[i + 1].score
    assert norm.suggest("ktiap", 0) == []

    # Contextual suggest_in_context
    ctx = norm.suggest_in_context(["ktiap", "okudum"], 0, max_results=5)
    assert len(ctx) >= 1
    assert ctx[0].word == "kitap"
    assert norm.suggest_in_context(["kitap", "okudum"], 99, 5) == []
    assert norm.suggest_in_context([], 0, 5) == []

    # Multithreaded GIL-release safety
    results: list[tuple[str, str, bool]] = []
    lock = threading.Lock()

    def worker() -> None:
        d = norm.deasciify("iyi aksamlar")
        n = norm.normalize("tabiki evde kaldım")
        s = norm.check_spelling("kitap")
        with lock:
            results.append((d, n, s))

    threads = [threading.Thread(target=worker) for _ in range(8)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    assert results == [("iyi akşamlar", "tabii ki evde kaldım", True)] * 8


def test_v05_normalizer_turkish_aliases() -> None:
    from kokek import (
        Normalizer,
        Normallestirici,
        baglamli_oner,
        normallestir,
        turkcelestir,
        yazim_kontrol,
    )

    assert Normallestirici is Normalizer
    tr_norm = Normallestirici(analyzer=c)

    # Method-level Turkish aliases
    assert tr_norm.turkcelestir("iyi aksamlar") == "iyi akşamlar"
    assert tr_norm.turkcelestir("ruzgar", circumflex="restore") == "rüzgâr"
    assert tr_norm.normallestir("tabiki evde kaldım") == "tabii ki evde kaldım"
    det = tr_norm.normallestir_detayli("tabiki evde kaldım")
    assert det.text == "tabii ki evde kaldım"
    assert len(det.edits) == 1 and det.edits[0].op == "split"
    assert tr_norm.yazim_kontrol("kitap") is True
    assert tr_norm.yazim_kontrol("ktiap") is False
    tr_suggs = tr_norm.oner(kelime="ktiap", azami=3)
    assert 1 <= len(tr_suggs) <= 3
    assert tr_suggs[0].kelime == "kitap"
    assert tr_suggs[0].puan == tr_suggs[0].score
    assert tr_norm.baglamli_oner(["ktiap", "okudum"], 0, 3)[0].kelime == "kitap"

    # Module-level Turkish convenience aliases
    assert turkcelestir("iyi aksamlar") == "iyi akşamlar"
    assert turkcelestir("ruzgar", circumflex="restore") == "rüzgâr"
    assert normallestir("tabiki evde kaldım") == "tabii ki evde kaldım"
    assert yazim_kontrol("kitap") is True
    assert yazim_kontrol("ktiap") is False
    assert baglamli_oner(["ktiap", "okudum"], 0, 3)[0].word == "kitap"



