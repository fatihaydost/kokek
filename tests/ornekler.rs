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
    assert!(c().cozumle("hâlâ").is_empty(), "şapkalı harf ekte olamaz");
    assert!(
        c().cozumle("arabalar").iter().all(|a| a.kok == "araba"),
        "#123: arap+a+lar olmamalı"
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
