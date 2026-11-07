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
    var("Salihe", "salih+e");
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
