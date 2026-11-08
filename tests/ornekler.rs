use kokek::Cozumleyici;
use std::sync::OnceLock;

fn c() -> &'static Cozumleyici {
    static C: OnceLock<Cozumleyici> = OnceLock::new();
    C.get_or_init(Cozumleyici::new)
}

fn var(kelime: &str, beklenen: &str) {
    let hepsi: Vec<String> = c().cozumle(kelime).iter().map(|a| a.bolutleme()).collect();
    assert!(
        hepsi.iter().any(|s| s == beklenen),
        "{kelime}: {beklenen} yok, bulunanlar {hepsi:?}"
    );
}

#[test]
fn isim_cekimi() {
    var("kitaplarımızdan", "kitap+lar+ımız+dan");
    var("kitabı", "kitap+ı");
    var("kitapta", "kitap+ta");
    var("evlerinde", "ev+leri+nde");
    var("evlerinde", "ev+ler+i+nde");
    var("rengi", "renk+i");
    var("burnum", "burun+um");
    // Zemberek gibi: ikizleşen ünsüz gövdede kalır (hakk-ı), kök sözlükteki haliyle yazılır.
    var("hakkı", "hak+ı");
    var("saatler", "saat+ler");
    var("masaya", "masa+ya");
    var("masanın", "masa+nın");
    var("evimizle", "ev+imiz+le");
    var("ankaraya", "ankara+ya");
    var("hacmi", "hacim+i");
    var("raftinginizden", "rafting+iniz+den");
}

/// Zemberek issue'larından: #40, #44, #183 (kesme işareti), #57, #83 (özel isim yumuşamaz),
/// #111 (şapka), #123 (arabalar), #75, #8 (özel isimler).
#[test]
fn zemberek_issuelari() {
    var("Ankara'ya", "ankara+ya");
    var("ankara’ya", "ankara+ya");
    var("İstanbul'da", "istanbul+da");
    var("Tübitak'a", "tübitak+a");
    var("ABD'ye", "abd+ye");
    var("abdye", "abd+ye");
    var("TBMM'ye", "tbmm+ye");
    var("kitab'a", "kitap+a");
    var("Tokata", "tokat+a");
    var("Dink'e", "dink+e");
    var("arabalar", "araba+lar");
    var("Elazığa", "elazığ+a");
    var("kâğıdı", "kağıt+ı");
    assert!(
        c().cozumle("Ankara'").is_empty(),
        "kesmeden sonra ek olmalı"
    );
    assert!(
        c().cozumle("An'kara").is_empty(),
        "kesme gövde sınırında olmalı"
    );
    // Şapkalı harf ekte olamaz: hâlâ yalnız zarf kökü, hal+a değil.
    var("hâlâ", "hala");
    assert!(
        c().cozumle("hâlâ").iter().all(|a| a.ekler.is_empty()),
        "şapkalı harf ekte olamaz"
    );
    // #123: isim okumasında arap+a+lar yok. Ek-fiille (Arap'a-lar) Zemberek 0.17.1 de veriyor.
    assert!(
        c().cozumle("arabalar")
            .iter()
            .filter(|a| a.kok != "araba")
            .all(|a| a.ekler.iter().any(|e| e.kimlik == "Dat")),
        "#123"
    );
    assert_eq!(c().cozumle("kâğıdı")[0].lemma, "kâğıt");
}

#[test]
fn yanlis_govde_reddedilir() {
    // "Kitap" sözlükte özel isim olarak da var ve özel isim yumuşamaz; cins isim okuması olmamalı.
    let cins = |k: &str| {
        c().cozumle(k)
            .into_iter()
            .filter(|a| a.tur == kokek::sozluk::Tur::Isim)
            .count()
    };
    assert_eq!(cins("kitapı"), 0);
    assert_eq!(cins("kitablar"), 0);
}

/// -ki (Zemberek Rel): bulunma ve ilgi ekinden sonra, zaman isimlerinde; #131 haftaki.
#[test]
fn ki_eki() {
    var("evdeki", "ev+de+ki");
    var("evdekiler", "ev+de+ki+ler");
    var("evdekini", "ev+de+ki+n+i"); // Zemberek: n = P2sg
    var("evdekindeki", "ev+de+ki+n+de+ki");
    var("masanınki", "masa+nın+ki");
    var("masanınkini", "masa+nın+ki+ni");
    var("haftaki", "hafta+ki");
    var("dünkü", "dün+kü");
    var("öteki", "öte+ki");
    assert!(c().cozumle("evdekideki").is_empty(), "notRelRepetition");
}

/// Zamirler: #164 seninle, #171 kendimle, #172 kendimde, #188 bendeki, #24 hepimiz, #23 birbirleri.
#[test]
fn zamirler() {
    var("bana", "ben+a");
    var("sana", "sen+a");
    var("benim", "ben+im");
    var("benimle", "ben+imle");
    var("seninle", "sen+inle");
    var("onunla", "o+nunla");
    var("onlar", "o+nlar");
    var("bunu", "bu+nu");
    var("kendim", "kendi+m");
    var("kendimle", "kendi+m+le");
    var("kendimde", "kendi+m+de");
    var("kendisine", "kendi+si+ne");
    var("bendeki", "ben+de+ki");
    var("hepimiz", "hep+imiz");
    var("birbirleri", "birbiri+leri");
    var("nereye", "nere+ye");
    var("neyim", "ne+yim");
    assert!(
        c().cozumle("bene")
            .iter()
            .all(|a| !matches!(a.tur, kokek::sozluk::Tur::Zamir(_))),
        "ben + e yok, bana olur"
    );
}

/// Bileşik isim (#55) ve örtük çoğul (#141).
#[test]
fn bilesik_ve_ortuk_cogul() {
    var("anasınıfında", "anasınıfı+nda");
    var("baştaçları", "baştacı+lar+ı");
    var("akarları", "akarlar+ı");
    assert!(
        c().cozumle("akarlarlar").is_empty(),
        "örtük çoğul -lAr almaz"
    );
}

/// Ek-fiil (Zemberek nVerb_S / pvVerbRoot_S).
#[test]
fn ek_fiil() {
    var("evdeydim", "ev+de+ydi+m");
    var("evdeyim", "ev+de+yim");
    var("evdeyimdir", "ev+de+yim+dir");
    var("evdedir", "ev+de+dir");
    var("evdeler", "ev+de+ler");
    var("evdeydiler", "ev+de+ydi+ler");
    var("evdeymişsem", "ev+de+ymiş+se+m");
    var("evdeyken", "ev+de+yken");
    var("evdeymişçesine", "ev+de+ymiş+çesine");
    var("evdeymişimcesine", "ev+de+ymiş+im+cesine");
    var("kitaplarımızdandır", "kitap+lar+ımız+dan+dır");
    var("bendeyim", "ben+de+yim");
    var("bendim", "ben+di+m");
    var("sendin", "sen+di+n");
    var("herkesdi", "herkes+di"); // zamirde -ydI benzeşmez
    var("Mardindeydik", "mardin+de+ydi+k");
    let yok = |k: &str| assert!(c().cozumle(k).is_empty(), "{k} çözülmemeli");
    yok("evimim"); // P1sg + A1sg
    yok("evlerler"); // çoğul + A3pl
    yok("evdeydimdir"); // geçmişten sonra -DIr yok
    assert!(
        c().cozumle("bizdim")
            .iter()
            .all(|a| !matches!(a.tur, kokek::sozluk::Tur::Zamir(_))),
        "biz + A1sg yok"
    );
}

/// Fiil çekimi (Zemberek connectVerbs, connectImek).
#[test]
fn fiil_cekimi() {
    var("okudum", "oku+du+m");
    var("okuyorum", "oku+uyor+um"); // kök sözlükteki haliyle, ek yüzeyi gövdeden sonra
    var("okumuyorum", "oku+m+uyor+um");
    var("okuyacağım", "oku+yacağ+ım");
    var("okuyacaktı", "oku+yacak+tı");
    var("okurum", "oku+r+um");
    var("okumam", "oku+ma+m");
    var("okumaz", "oku+ma+z");
    var("okumayız", "oku+ma+yız");
    var("okuyabilirim", "oku+yabil+ir+im");
    var("okuyamadım", "oku+yama+dı+m");
    var("okutturdu", "oku+t+tur+du");
    var("yazıldı", "yaz+ıl+dı");
    var("gidiyorum", "git+iyor+um");
    var("kavruldu", "kavur+ul+du");
    var("arıyor", "ara+ıyor");
    var("diyor", "de+yor");
    var("yiyecek", "ye+yecek");
    var("yesene", "ye+sene");
    var("yaparlardı", "yap+ar+lar+dı");
    var("geldimse", "gel+di+m+se");
    var("okumuşçasına", "oku+muş+çasına");
    var("okuyorken", "oku+uyor+ken");
    var("gelseydim", "gel+se+ydi+m");
    var("gelelim", "gel+e+lim");
    var("yapmaktayım", "yap+makta+yım");
    var("idim", "i+di+m");
    var("değilim", "değil+im");
    var("değil", "değil");
    let yok = |k: &str| {
        assert!(
            c().cozumle(k)
                .iter()
                .all(|a| a.tur != kokek::sozluk::Tur::Fiil),
            "{k}: fiil okuması olmamalı"
        )
    };
    yok("gitiyor"); // yumuşama ünlüden önce zorunlu
    yok("okuiyor");
    yok("yapacakım"); // ~k: ünlüden önce ğ
    yok("geldiydimdir");
}

/// Sıfat kökleri ve isimden/sıfattan türetme (Zemberek connectAdjectiveStates, nom_ST türetmeleri).
#[test]
fn isim_sifat_turetme() {
    var("evcik", "ev+cik");
    var("kitapçık", "kitap+çık");
    var("güzellik", "güzel+lik");
    var("evli", "ev+li");
    var("evsiz", "ev+siz");
    var("kalemci", "kalem+ci");
    var("evimsi", "ev+imsi");
    var("masamsı", "masa+msı");
    var("yeşilsel", "yeşil+sel");
    var("temizleşti", "temiz+leş+ti");
    var("güzelce", "güzel+ce");
    var("yeşili", "yeşil+i"); // sıfat → isim
    var("ulusalcı", "ulu+sal+cı");
    var("elyazlar", "elyazması+lar"); // bileşik sıfatın sahte gövdesi
    var("sensiz", "sen+siz");
    var("onlu", "o+nlu");
    var("ashceğiz", "ash+ceğiz"); // [pr:eş]
    var("flynnnin", "flynn+nin"); // ünlüsüz: harf harf okunur
    var("yeşillerince", "yeşil+ler+i+nce");
    let yok = |k: &str, s: &str| {
        assert!(
            c().cozumle(k).iter().all(|a| a.bolutleme() != s),
            "{k}: {s} olmamalı"
        )
    };
    yok("ulusalcılık", "ulu+sal+cı+lık"); // emptyAdjNounSeq
    yok("narvensiniz", "narven+si+niz"); // -msI'dan sonra 2. kişi yok
    yok("ayçiçek", "ayçiçeği"); // bileşik gövde tek başına bitmez
}

/// Fiilden türetme: isim-fiil, sıfat-fiil, ulaç, birleşik fiil (Zemberek connectVerbs).
#[test]
fn fiilden_turetme() {
    var("okumak", "oku+mak");
    var("okumaktan", "oku+mak+tan");
    var("okumaktaki", "oku+mak+ta+ki");
    var("okuyuş", "oku+yuş");
    var("okuyucu", "oku+yucu");
    var("okumaca", "oku+maca");
    var("okuduğum", "oku+duğ+um");
    var("okuyacağı", "oku+yacağ+ı");
    var("okumuşlar", "oku+muş+lar");
    var("okunabilirlik", "oku+n+abil+ir+lik");
    var("beğenirliğim", "beğen+ir+liğ+im"); // 0.17.1: lI!ğ
    var("okuyanlar", "oku+yan+lar");
    var("okumazlık", "oku+mazlık");
    var("okuyunca", "oku+yunca");
    var("okuyuncaya", "oku+yunca+ya");
    var("okuyarak", "oku+yarak");
    var("okuyup", "oku+yup");
    var("diyip", "de+yip"); // dar gövde
    var("okuyamadan", "oku+yamadan");
    var("okudukça", "oku+dukça");
    var("okumaksızın", "oku+maksızın");
    var("okuyuverdi", "oku+yuver+di");
    var("susturuculaştırdı", "sustur+ucu+laş+tır+dı");
    var("yapabildiğince", "yap+abil+diğ+in+ce");
    var("sucusundan", "su+cu+su+ndan"); // su yalnız kökte özel
    var("suyun", "su+yun");
}

#[test]
fn kapali_siniflar() {
    for (k, b) in [
        ("ve", "ve"),
        ("ikisi", "iki+si"),
        ("ikinci", "ikinci"),
        ("kırklanamayıverebilmem", "kırk+lan+ama+yıver+ebil+me+m"),
        ("gibiydi", "gibi+ydi"),
        ("gibime", "gibi+m+e"),
        ("sonrasında", "sonra+sı+nda"),
        ("mıydınız", "mı+ydı+nız"),
        ("mıymıştır", "mı+ymış+tır"),
        ("mıdırlar", "mı+dır+lar"),
        ("öyleydi", "öyle+ydi"),
    ] {
        var(k, b);
    }
    // Geçmişten sonra -DIr yok; gibi dışındaki edat iyelik almaz.
    assert!(c().cozumle("mıydımdır").is_empty());
    assert!(
        !c().cozumle("sonram")
            .iter()
            .any(|a| a.tur == kokek::sozluk::Tur::Edat)
    );
}

#[test]
fn kesme_ve_ozel_govdeler() {
    for (k, b) in [
        ("Mordasov'dakiler", "mordasov+da+ki+ler"),
        ("Bankası'nın", "banka+sı+nın"),
        ("BJK'nın", "bjk+nın"),
        ("PKK'lı", "pkk+lı"),
        ("içerdekiler", "içeri+de+ki+ler"),
        ("burdan", "bura+dan"),
        ("mahlûka", "mahluk+a"),
        ("doğa", "dog+a"),
    ] {
        var(k, b);
    }
    // Gövde kesmeden önceki parça değilse ve 3. tekil iyelik yoksa kesme kabul edilmez.
    assert!(c().cozumle("An'kara").is_empty());
    // Yabancı harfli bilinmeyen gövde tahmin edilmez.
    assert!(c().cozumle("Épreville'de").is_empty());
    // Ünlüsü düşmüş gövde yalnız -DA / -DAn ile biter.
    assert!(!c().cozumle("içerler").iter().any(|a| a.kok == "içeri"));
}

#[test]
fn cumlede_secim() {
    let k = ["Çocuk", "yüzünü", "yıkadı", "ve", "denizde", "yüzdü"];
    let s = c().cumle(&k);
    let kok: Vec<&str> = s
        .iter()
        .map(|a| a.as_ref().map_or("", |a| a.kok.as_str()))
        .collect();
    assert_eq!(kok, ["çocuk", "yüz", "yıka", "ve", "deniz", "yüz"]);
    assert_eq!(s[1].as_ref().unwrap().tur, kokek::sozluk::Tur::Isim);
    assert_eq!(s[5].as_ref().unwrap().tur, kokek::sozluk::Tur::Fiil);
    assert!(c().cumle(&["Qwrtz", "."]).iter().all(Option::is_none));
}

#[test]
fn cumlede_lemma() {
    let k = [
        "Raporu",
        "bakanlık",
        "tarafından",
        "hazırlanan",
        "artışla",
        "önemli",
        "mıydı",
        "Xyzzy",
    ];
    let l: Vec<String> = c()
        .cumle_lemma(&k)
        .into_iter()
        .map(|a| a.map_or_else(String::new, |a| a.kok))
        .collect();
    assert_eq!(l[0], "rapor");
    assert_eq!(l[4], "artış");
    assert_eq!(l[6], "mi");
    assert_eq!(l[7], "xyzzy");
    // Derin kök ayrı API'de kalır.
    assert_eq!(c().cumle(&k)[2].as_ref().unwrap().kok, "taraf");
}

#[test]
fn rakamli_sozcukler() {
    for (k, b) in [
        ("1923'te", "1923+te"),
        ("2023'ün", "2023+ün"),
        ("100'e", "100+e"),
        ("4'e", "4+e"),
        ("1000'e", "1000+e"),
        ("5.", "5."),
        ("3,5'i", "3,5+i"),
        ("%50'si", "%50+si"),
    ] {
        var(k, b);
    }
    assert!(c().cozumle("1923").iter().all(|a| a.kok == "1923"));
    assert!(!c().cozumle("1923").is_empty());
    assert!(c().cozumle("10:30da").is_empty());
    assert!(c().cozumle("Q7Z").is_empty());
}

#[test]
fn cumle_tam_tutarli() {
    let k = ["Çocuk", "yüzünü", "yıkadı", "artışla", ".", "Xyzzy"];
    let (a, b) = (c().cumle(&k), c().cumle_lemma(&k));
    let t = c().cumle_tam(&k);
    let kok = |x: &Option<kokek::Analiz>| x.as_ref().map(|a| a.kok.clone());
    assert_eq!(
        t.iter().map(|x| kok(&x.analiz)).collect::<Vec<_>>(),
        a.iter().map(kok).collect::<Vec<_>>()
    );
    assert_eq!(t.iter().map(|x| x.lemma.clone()).collect::<Vec<_>>(), b);
    assert_eq!(t[2].upos, "VERB");
    assert_eq!(t[4].upos, "PUNCT");
    // Okuma UPOS'la uyumlu seçilir: "kısa yol"daki kısa sıfat.
    let s = c().cumle_tam(&["kısa", "bir", "yol", "seçti", "."]);
    assert_eq!(s[0].upos, "ADJ");
    assert_eq!(s[0].analiz.as_ref().unwrap().tur, kokek::sozluk::Tur::Sifat);
}
