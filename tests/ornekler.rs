#[cfg(feature = "ud")]
use kokek::tr::{Analiz, tur_uyumlu};
use kokek::tr::{
    AnalizTrExt, Cozumleyici, CozumleyiciTrExt, ParcaTuru, Tur, bolutleme, yedek_arama_kokleri,
    yedek_arama_koku,
};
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
        c().cozumle("hâlâ").iter().all(|a| a.morphemes.is_empty()),
        "şapkalı harf ekte olamaz"
    );
    // #123: isim okumasında arap+a+lar yok. Ek-fiille (Arap'a-lar) Zemberek 0.17.1 de veriyor.
    assert!(
        c().cozumle("arabalar")
            .iter()
            .filter(|a| a.root != "araba")
            .all(|a| a.morphemes.iter().any(|e| e.id.as_str() == "Dat")),
        "#123"
    );
    assert_eq!(c().cozumle("kâğıdı")[0].dictionary_form, "kâğıt");
}

#[test]
fn yanlis_govde_reddedilir() {
    // "Kitap" sözlükte özel isim olarak da var ve özel isim yumuşamaz; cins isim okuması olmamalı.
    let cins = |k: &str| {
        c().cozumle(k)
            .into_iter()
            .filter(|a| a.pos == Tur::Noun)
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
            .all(|a| !matches!(a.pos, Tur::Pronoun(_))),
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
            .all(|a| !matches!(a.pos, Tur::Pronoun(_))),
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
            c().cozumle(k).iter().all(|a| a.pos != Tur::Verb),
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
    // Zemberek 0.20.1: bileşik sıfatın sahte `elyazlar` gövdesi kaldırıldı; `elyazmaları` geçerli.
    assert!(c().cozumle("elyazlar").is_empty());
    var("elyazmaları", "elyazması+lar+ı");
    var("sensiz", "sen+siz");
    var("onlu", "o+nlu");
    var("ashceğiz", "ash+ceğiz"); // [pr:eş]
    // Zemberek 0.20.1: Flynn artık doğru ünsüz sonuyla `flynn+in` alır (`flynnnin` reddedilir).
    assert!(c().cozumle("flynnnin").is_empty());
    var("flynnin", "flynn+in");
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
    // Zemberek 0.20.1: `deyip` geçerli, `diyip` katı kipte reddedilir.
    var("deyip", "de+yip");
    assert!(c().cozumle("diyip").is_empty());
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
            .any(|a| a.pos == Tur::Postposition)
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
        ("mahluka", "mahluk+a"),
        ("doğa", "doğ+a"),
    ] {
        var(k, b);
    }
    // Zemberek 0.20.1 asimetrik şapka: sözlükte şapkasız `mahluk` için şapkalı `mahlûka` katı kipte reddedilir.
    assert!(c().cozumle("mahlûka").is_empty());
    assert!(
        c().cozumle_ascii("mahlûka")
            .iter()
            .any(|a| a.bolutleme() == "mahluk+a")
    );
    // Gövde kesmeden önceki parça değilse ve 3. tekil iyelik yoksa kesme kabul edilmez.
    assert!(c().cozumle("An'kara").is_empty());
    // Yabancı harfli bilinmeyen gövde tahmin edilmez.
    assert!(c().cozumle("Épreville'de").is_empty());
    // Ünlüsü düşmüş gövde yalnız -DA / -DAn ile biter.
    assert!(!c().cozumle("içerler").iter().any(|a| a.root == "içeri"));
}

#[test]
fn cumlede_secim() {
    let k = ["Çocuk", "yüzünü", "yıkadı", "ve", "denizde", "yüzdü"];
    let s = c().cumle(&k);
    let kok: Vec<&str> = s
        .iter()
        .map(|a| a.as_ref().map_or("", |a| a.root.as_str()))
        .collect();
    assert_eq!(kok, ["çocuk", "yüz", "yıka", "ve", "deniz", "yüz"]);
    assert_eq!(s[1].as_ref().unwrap().pos, Tur::Noun);
    assert_eq!(s[5].as_ref().unwrap().pos, Tur::Verb);
    assert!(c().cumle(&["Qwrtz", "."]).iter().all(Option::is_none));
}

#[cfg(feature = "ud")]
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
        .map(|a| a.map_or_else(String::new, |a| a.root))
        .collect();
    assert_eq!(l[0], "rapor");
    assert_eq!(l[4], "artış");
    assert_eq!(l[6], "mi");
    assert_eq!(l[7], "xyzzy");
    // Derin kök ayrı API'de kalır.
    assert_eq!(c().cumle(&k)[2].as_ref().unwrap().root, "taraf");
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
        ("5.'si", "5.+si"),
        ("1.'lik", "1.+lik"),
        ("2.’ye", "2.+ye"),
        ("3,5'i", "3,5+i"),
        ("%50'si", "%50+si"),
    ] {
        var(k, b);
    }
    assert!(c().cozumle("1923").iter().all(|a| a.root == "1923"));
    assert!(!c().cozumle("1923").is_empty());
    assert!(c().cozumle("10:30da").is_empty());
    assert!(c().cozumle("Q7Z").is_empty());
}

#[cfg(feature = "ud")]
#[test]
fn cumle_tam_tutarli() {
    let k = ["Çocuk", "yüzünü", "yıkadı", "artışla", ".", "Xyzzy"];
    let (a, b) = (c().cumle(&k), c().cumle_lemma(&k));
    let t = c().cumle_tam(&k);
    let kok = |x: &Option<Analiz>| x.as_ref().map(|a| a.root.clone());
    assert_eq!(
        t.iter().map(|x| kok(&x.analysis)).collect::<Vec<_>>(),
        a.iter().map(kok).collect::<Vec<_>>()
    );
    assert_eq!(t.iter().map(|x| x.lemma.clone()).collect::<Vec<_>>(), b);
    assert_eq!(t[2].upos.as_str(), "VERB");
    assert_eq!(t[4].upos.as_str(), "PUNCT");
    // Okuma UPOS'la uyumlu seçilir: "kısa yol"daki kısa sıfat.
    let s = c().cumle_tam(&["kısa", "bir", "yol", "seçti", "."]);
    assert_eq!(s[0].upos.as_str(), "ADJ");
    assert_eq!(s[0].analysis.as_ref().unwrap().pos, Tur::Adjective);
}

#[test]
fn yigin_ve_uzunluk_siniri() {
    // Sözlüğü ana iş parçacığında ısıtıp 1 MB yığında patolojik girdileri sına (WASM yığın sınırı).
    let _ = c();
    let kol = std::thread::Builder::new()
        .name("dar_yigin".into())
        .stack_size(1024 * 1024)
        .spawn(|| {
            let asiri_ettirgen = format!("okut{}", "turt".repeat(1000));
            assert!(c().cozumle(&asiri_ettirgen).is_empty());

            // 256 bayt altında kalıp derin ettirgen döngüsü tetikleyen girdi (ek derinliği sınırı).
            let orta_ettirgen = format!("okut{}", "turt".repeat(50));
            assert!(orta_ettirgen.len() <= 256);
            assert!(c().cozumle(&orta_ettirgen).is_empty());

            let asiri_isim = format!("evdeki{}", "ler".repeat(80));
            assert!(c().cozumle(&asiri_isim).is_empty());

            let uzun_harf = "a".repeat(5000);
            assert!(c().cozumle(&uzun_harf).is_empty());

            let uzun_sayi = format!("{}'de", "1".repeat(5000));
            assert!(c().cozumle(&uzun_sayi).is_empty());

            let s = c().cumle(&[&asiri_ettirgen, "kitaplarımızdan"]);
            assert!(s[0].is_none());
            assert_eq!(s[1].as_ref().unwrap().root, "kitap");
        })
        .expect("iş parçacığı açılamadı");
    kol.join().expect("1 MB yığında çökme olmamalı");
}

#[test]
fn turemis_son_tur() {
    let onemli = c()
        .cozumle("Önemli")
        .into_iter()
        .find(|a| a.root == "önem")
        .expect("önem+li bulunmalı");
    assert_eq!(onemli.pos, Tur::Noun);
    assert_eq!(onemli.son_tur(), Tur::Adjective);

    let eskimis = c().cozumle("eskimiş");
    assert!(
        eskimis.iter().any(
            |a| a.morphemes.iter().any(|e| e.id.as_str() == "Narr") && a.son_tur() == Tur::Verb
        )
    );
    assert!(eskimis.iter().any(|a| {
        a.morphemes.iter().any(|e| e.id.as_str() == "NarrPart") && a.son_tur() == Tur::Adjective
    }));

    let son_turler = |kelime: &str, bolut: &str| -> Tur {
        c().cozumle(kelime)
            .into_iter()
            .find(|a| a.bolutleme() == bolut)
            .unwrap_or_else(|| panic!("{kelime}: {bolut} bulunamadı"))
            .son_tur()
    };
    assert_eq!(son_turler("okumaktan", "oku+mak+tan"), Tur::Noun);
    assert_eq!(son_turler("güzellikler", "güzel+lik+ler"), Tur::Noun);
    assert_eq!(son_turler("okunabilirlik", "oku+n+abil+ir+lik"), Tur::Noun);
    assert_eq!(son_turler("temizleşti", "temiz+leş+ti"), Tur::Verb);
    assert_eq!(son_turler("evdeki", "ev+de+ki"), Tur::Adjective);
    assert_eq!(son_turler("evsiz", "ev+siz"), Tur::Adjective);
    assert_eq!(son_turler("güzelce", "güzel+ce"), Tur::Adverb);
    assert_eq!(son_turler("okuyarak", "oku+yarak"), Tur::Adverb);
    assert_eq!(son_turler("evdeyken", "ev+de+yken"), Tur::Adverb);
}

#[cfg(feature = "ud")]
#[test]
fn upos_son_tur_uyumu() {
    let c1 = c().cumle_tam(&["Eskimiş", "ayakkabıyı", "attı", "."]);
    let a0 = c1[0].analysis.as_ref().expect("Eskimiş çözülmeli");
    assert!(
        tur_uyumlu(a0.son_tur(), c1[0].upos.as_str()),
        "seçilen analizin son_tur değeri UPOS ({}) ile uyumlu olmalı: {a0:?}",
        c1[0].upos
    );
    if c1[0].upos == kokek::UposTag::Adj {
        assert!(a0.morphemes.iter().any(|e| e.id.as_str() == "NarrPart"));
    }

    let c2 = c().cumle_tam(&["Önemli", "bir", "karar", "aldı", "."]);
    assert_eq!(c2[0].upos, kokek::UposTag::Adj);
    let b0 = c2[0].analysis.as_ref().expect("Önemli çözülmeli");
    assert_eq!(b0.pos, Tur::Noun);
    assert_eq!(b0.son_tur(), Tur::Adjective);
}

#[test]
fn bolutleme_cozumleyici_hizalamasi() {
    use bolutleme::{cumle_parcalari, parcalar};

    // Kesmeli sıra sayıları uçtan uca tek Sayi parçası olarak bölünüp çözümlenir.
    let p = parcalar("Yarışta 5.'si ve 1.'lik ödülü 2.’ye verildi.");
    let sira: Vec<&str> = p
        .iter()
        .filter(|x| x.kind == ParcaTuru::Number)
        .map(|x| x.text)
        .collect();
    assert_eq!(sira, ["5.'si", "1.'lik", "2.’ye"]);
    var("5.'si", "5.+si");
    var("1.'lik", "1.+lik");
    var("2.’ye", "2.+ye");

    // Tireli kelimeler sözlükteki tiresiz köklerle ve geçici özel isimlerle eşleşir.
    var("e-posta", "eposta");
    var("e-postalar", "eposta+lar");
    var("e-postalarımızdan", "eposta+lar+ımız+dan");
    var("sıfat-fiiller", "sıfatfiil+ler");
    var("Hint-Avrupa'dan", "hintavrupa+dan");
    var("check-up'ta", "checkup+ta");

    // Noktalama dışındaki her parçada lemma_adaylari boş dönmez; salt noktalamada boş kalır.
    for dolu in [
        "e-posta",
        "e-postalar",
        "check-up'ı",
        "prime-time",
        "@ali",
        "#gündem",
        "P&G",
        "P&G'nin",
        "https://ornek.tr/yol?a=1",
        "10:30",
        "1923'te",
        "5.'si",
    ] {
        let adaylar = c().lemma_adaylari(dolu);
        assert!(
            !adaylar.is_empty(),
            "{dolu} için lemma_adaylari boş kalmamalı"
        );
    }
    for nokta in [".", ",", "...", "—", "!", "?", "(", ")"] {
        assert!(
            c().lemma_adaylari(nokta).is_empty(),
            "{nokta} salt noktalama iken boş kalmalı"
        );
    }

    // Tek harfli kesmeli özel isim yedeği sözlükteki Sifat/Zamir okumalarını sızdırmaz.
    let onu = c().cozumle("O'nu");
    assert!(!onu.is_empty());
    assert!(
        onu.iter().all(|a| a.pos == Tur::ProperNoun),
        "O'nu yalnız OzelIsim üretmeli: {onu:?}"
    );
    assert!(!onu.iter().any(|a| a.bolutleme() == "o+nu"));
    var("A'dan", "a+dan");
    var("Z'ye", "z+ye");

    // Tek geçişli cumle_parcalari ile çözümleyici birlikte çalışır.
    let cp = cumle_parcalari("E-postalar ulaştı. 5.'si seçildi.");
    assert_eq!(cp.len(), 2);
    let kelimeler: Vec<&str> = cp[0].1.iter().map(|x| x.text).collect();
    let secilen = c().cumle(&kelimeler);
    assert_eq!(secilen[0].as_ref().unwrap().root, "eposta");
}

#[test]
fn ascii_ve_esnek_cozumleme() {
    let ascii_var = |kelime: &str, beklenen: &str| {
        let a = c().cozumle_ascii(kelime);
        assert!(
            a.iter().any(|x| x.bolutleme() == beklenen),
            "{kelime}: beklenen `{beklenen}` yok; bulunan: {:?}",
            a.iter().map(|x| x.bolutleme()).collect::<Vec<_>>()
        );
    };

    for (kelime, beklenen) in [
        ("isiktan", "ışık+tan"),
        ("gonlumuzden", "gönül+ümüz+den"),
        ("ogrencilerin", "öğrenci+ler+in"),
        ("sirketine", "şirket+i+ne"),
        ("agactan", "ağaç+tan"),
        ("okuyamadim", "oku+yama+dı+m"),
        ("kitabini", "kitap+ı+nı"),
        ("ISIKTAN", "ışık+tan"),
        ("SIRKETINE", "şirket+i+ne"),
        ("Turkiye'den", "türkiye+den"),
        ("e-postalarimizdan", "eposta+lar+ımız+dan"),
        // 15 belirsiz harfli gerçek Türkçe kelimelerde (2^15 = 32.768 dal yerine O(1) gövde + ek)
        // patlama olmadan anında çözümlenir.
        (
            "gecersizlestirttirilebileceklermiscesine",
            "geçersiz+leş+tir+t+tir+il+ebil+ecek+ler+miş+çesine",
        ),
        (
            "yogunlastirttirilmayabiliyormussunuz",
            "yoğun+laş+tır+t+tır+ıl+ma+yabil+iyor+muş+sunuz",
        ),
    ] {
        ascii_var(kelime, beklenen);
    }

    // Açıkça yazılmış Türkçe harf yanlış gövdeye esnetilmez ("ışık" içindeki 'ş', 's' köküne gitmez).
    assert!(
        !c().cozumle_ascii("ışıktan")
            .iter()
            .any(|a| a.root.contains('s'))
    );

    // cumle_esnek: "kitabini"/"kitabi"/"aldi"/"kisa" zayıf şapkalı/özel-isim tuzakları yerine gerçek kökleri seçer.
    let tek = c().cumle_esnek(&["kitabini"]);
    assert_eq!(tek[0].as_ref().unwrap().root, "kitap");

    let cumle_kitap = c().cumle_esnek(&["Ali", "kisa", "kitabini", "aldi", "."]);
    let kok_kitap: Vec<&str> = cumle_kitap
        .iter()
        .map(|x| x.as_ref().map_or("", |a| a.root.as_str()))
        .collect();
    assert_eq!(kok_kitap, ["ali", "kısa", "kitap", "al", ""]);

    let cumle_belirtme = c().cumle_esnek(&["Bu", "kitabi", "okudum", "."]);
    assert_eq!(cumle_belirtme[1].as_ref().unwrap().root, "kitap");

    let esnek = c().cumle_esnek(&[
        "Ogrencilerin",
        "gonlumuzden",
        "sirketine",
        "kitabini",
        "agactan",
        "isiktan",
        "okuyamadim",
        ".",
    ]);
    let kokler: Vec<&str> = esnek
        .iter()
        .map(|x| x.as_ref().map_or("", |a| a.root.as_str()))
        .collect();
    assert_eq!(
        kokler,
        [
            "öğrenci",
            "gönül",
            "şirket",
            "kitap",
            "ağaç",
            "ışık",
            "oku",
            ""
        ]
    );

    // Normal Türkçe ve ASCII cümlelerdeki gerçek ASCII kelimeler ("oldu", "onun", "bu", "kolu") bozulmaz.
    let normal = c().cumle_esnek(&["Çok", "iyi", "oldu", "."]);
    assert_eq!(normal[2].as_ref().unwrap().root, "ol");
    let ascii_normal = c().cumle_esnek(&["Cok", "iyi", "oldu", "."]);
    assert_eq!(ascii_normal[0].as_ref().unwrap().root, "çok");
    assert_eq!(ascii_normal[2].as_ref().unwrap().root, "ol");
    let normal2 = c().cumle_esnek(&["Onun", "bu", "işi", "zor", "."]);
    assert_eq!(normal2[0].as_ref().unwrap().root, "o");
    assert_eq!(normal2[1].as_ref().unwrap().root, "bu");
    let normal3 = c().cumle_esnek(&["Çocuğun", "kolu", "ağrıdı", "."]);
    assert_eq!(normal3[1].as_ref().unwrap().root, "kol");

    // Türkçe yüzey bağlam onarımı (#5): sözlükleşmiş kök ve tamlayan/bağlaç ipuçları korunur.
    let gozluk_tr = c().cumle(&["yeni", "gözlük", "aldı", "."]);
    let gozluk_ascii = c().cumle_esnek(&["yeni", "gozluk", "aldi", "."]);
    assert_eq!(gozluk_tr[1].as_ref().unwrap().root, "gözlük");
    assert_eq!(gozluk_ascii[1].as_ref().unwrap().root, "gözlük");

    let onlarin = c().cumle_esnek(&["Onlarin", "kitabini", "aldi", "."]);
    let onlarin_ekler: Vec<&str> = onlarin[1]
        .as_ref()
        .unwrap()
        .morphemes
        .iter()
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(onlarin_ekler, ["P3sg", "Acc"]);

    let senin = c().cumle_esnek(&["Senin", "kitabini", "aldin", "."]);
    let senin_ekler: Vec<&str> = senin[1]
        .as_ref()
        .unwrap()
        .morphemes
        .iter()
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(senin_ekler, ["P2sg", "Acc"]);

    // "cunku" → "çünkü" onarımı tamlayan ipucunu alt-cümle sınırında sıfırlar.
    let cunku = c().cumle_esnek(&["Senin", "kararindi", "cunku", "kitabini", "aldi", "."]);
    let cunku_ekler: Vec<&str> = cunku[3]
        .as_ref()
        .unwrap()
        .morphemes
        .iter()
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(cunku_ekler, ["P3sg", "Acc"]);

    // 1 MB yığında cozumle_ascii patolojik girdilerde çökmez.
    let kol = std::thread::Builder::new()
        .name("dar_yigin_ascii".into())
        .stack_size(1024 * 1024)
        .spawn(|| {
            let asiri = format!("okut{}", "turt".repeat(1000));
            assert!(c().cozumle_ascii(&asiri).is_empty());
            let orta = format!("cozumle{}", "turt".repeat(50));
            assert!(orta.len() <= 256);
            assert!(c().cozumle_ascii(&orta).is_empty());
        })
        .expect("iş parçacığı açılamadı");
    kol.join().expect("1 MB yığında cozumle_ascii çökmemeli");
}

#[test]
fn kullanici_sozlugu_ekleme() {
    fn gonderilebilir_paylasilabilir<T: Send + Sync>() {}
    gonderilebilir_paylasilabilir::<Cozumleyici>();

    let mut ozel = Cozumleyici::new();
    // Sözlükte bulunmayan kesmesiz kelimeler ekleme öncesi çözülemez.
    assert!(ozel.cozumle("Groq").is_empty());
    assert!(ozel.cozumle("kripteklerin").is_empty());
    assert!(ozel.cozumle("forgladı").is_empty());

    let onceki_sayi = ozel.kok_sayisi();
    // Trendyol yerleşik sözlükte zaten bulunduğundan yinelenmez; kalan 5 yeni kök eklenir.
    let eklenen = ozel.sozluk_ekle(
        "# Kullanıcı sözlüğü\n\
         Trendyol [P:Prop]\n\
         Groq [P:Prop]\n\
         Hepsipay [P:Prop]\n\
         kriptek\n\
         forgla [P:Verb]\n\
         şirketdaş\n",
    );
    assert_eq!(eklenen, 5);
    assert_eq!(ozel.kok_sayisi(), onceki_sayi + 5);
    // Aynı satırları tekrar eklemek yinelenen kök üretmez.
    assert_eq!(
        ozel.sozluk_ekle("Trendyol [P:Prop]\nGroq [P:Prop]\nkriptek\n"),
        0
    );

    let ozel_var = |kelime: &str, beklenen: &str| {
        let a = ozel.cozumle(kelime);
        assert!(
            a.iter().any(|x| x.bolutleme() == beklenen),
            "{kelime}: beklenen `{beklenen}` yok; bulunan: {:?}",
            a.iter().map(|x| x.bolutleme()).collect::<Vec<_>>()
        );
    };
    ozel_var("Trendyol'dan", "trendyol+dan");
    ozel_var("Groq", "groq");
    ozel_var("Groq'un", "groq+un");
    ozel_var("Hepsipay'dan", "hepsipay+dan");
    ozel_var("kripteklerin", "kriptek+ler+in");
    ozel_var("kripteği", "kriptek+i");
    ozel_var("forgladı", "forgla+dı");
    ozel_var("forgluyor", "forgla+uyor");

    // Eklenen kökler ascii_govdeler tablosuna da girer.
    assert!(
        ozel.cozumle_ascii("sirketdaslarimiz")
            .iter()
            .any(|a| a.bolutleme() == "şirketdaş+lar+ımız")
    );
}

#[test]
fn lemma_adaylari_turemis_tur_ve_ud_tavani() {
    // Yapım eki kesim noktalarında adayın türü en derin kökte kalmaz, türemiş türe güncellenir.
    let onemli = c().lemma_adaylari("önemli");
    let onem_adayi = onemli.iter().find(|a| a.root == "önem").unwrap();
    let onemli_adayi = onemli.iter().find(|a| a.root == "önemli").unwrap();
    assert_eq!(onem_adayi.pos, Tur::Noun);
    assert_eq!(onemli_adayi.pos, Tur::Adjective);

    let artisla = c().lemma_adaylari("artışla");
    assert_eq!(
        artisla.iter().find(|a| a.root == "art").unwrap().pos,
        Tur::Verb
    );
    assert_eq!(
        artisla.iter().find(|a| a.root == "artış").unwrap().pos,
        Tur::Noun
    );

    let hazirlanan = c().lemma_adaylari("hazırlanan");
    assert_eq!(
        hazirlanan.iter().find(|a| a.root == "hazır").unwrap().pos,
        Tur::Adjective
    );
    assert_eq!(
        hazirlanan.iter().find(|a| a.root == "hazırla").unwrap().pos,
        Tur::Verb
    );
    assert_eq!(
        hazirlanan
            .iter()
            .find(|a| a.root == "hazırlan")
            .unwrap()
            .pos,
        Tur::Verb
    );
    assert_eq!(
        hazirlanan
            .iter()
            .find(|a| a.root == "hazırlanan")
            .unwrap()
            .pos,
        Tur::Adjective
    );

    // UD sıra/üleştirme sayıları ve camii/sanayii/bayii yalnızca lemma_adaylari'na eklenir;
    // normal cozumle() Zemberek 0.17.1 uyumunu korur.
    for (kelime, beklenen_lemma) in [
        ("ikinci", "iki"),
        ("ikincisi", "iki"),
        ("üçüncü", "üç"),
        ("dördüncü", "dört"),
        ("birer", "bir"),
        ("ikişer", "iki"),
        ("sanayiine", "sanayi"),
        ("sanayiinde", "sanayi"),
        ("Camii'nin", "cami"),
        ("bayii", "bayi"),
    ] {
        assert!(
            c().lemma_adaylari(kelime)
                .iter()
                .any(|a| a.root == beklenen_lemma),
            "{kelime}: lemma_adaylari içinde `{beklenen_lemma}` olmalı"
        );
    }
    assert!(!c().cozumle("ikinci").iter().any(|a| a.root == "iki"));
    assert!(!c().cozumle("birer").iter().any(|a| a.root == "bir"));
    assert!(!c().cozumle("sanayiine").iter().any(|a| a.root == "sanayi"));
}

#[test]
fn kisaltma_cakisma_ve_kesmeli_kisaltma_cozumleme() {
    use bolutleme::{cumle_parcalari, parcalar};

    // "Onu bul. Sonra ara." iki ayrı cümleye bölünür ve "bul" normal fiil olarak çözümlenir.
    let cp = cumle_parcalari("Onu bul. Sonra ara.");
    assert_eq!(cp.len(), 2);
    assert_eq!(cp[0].0, "Onu bul.");
    assert_eq!(cp[1].0, "Sonra ara.");
    assert!(c().cozumle(cp[0].1[1].text).iter().any(|a| a.root == "bul"));

    // Noktalı kısaltma + kesme işareti + ek tek Kelime parçası olur ve kesmeli kısaltma olarak çözülür.
    for (kelime, beklenen) in [
        ("Co.'nun", "co+nun"),
        ("Corp.'un", "corp+un"),
        ("Prof.'un", "prof+un"),
        ("Prof.'ün", "prof+ün"),
        ("Dr.'un", "dr+un"),
        ("Ltd.'nin", "ltd+nin"),
        ("Inc.'den", "ınc+den"),
        ("A.B.D.'de", "abd+de"),
        ("T.C.'nin", "tc+nin"),
    ] {
        let p = parcalar(kelime);
        assert_eq!(p.len(), 1, "{kelime} tek parça olmalı: {p:?}");
        assert_eq!(p[0].kind, ParcaTuru::Word);
        var(kelime, beklenen);
    }
}

#[test]
fn yedek_arama_koku_ve_kokleri_garantileri() {
    // Zemberek 0.20.1 uyumu: standart cozumle() ve cumle() sözlük dışı kesmesiz kelimeleri çözmez.
    assert!(c().cozumle("Dockerdan").is_empty());
    assert!(c().cozumle("kubernetesten").is_empty());
    assert!(c().cumle(&["Dockerdan"])[0].is_none());

    // Kesmeli ve kesmesiz yüksek kesinlikli OOV çekim soyma.
    for (kelime, beklenen) in [
        ("Docker'dan", "docker"),
        ("Togg’un", "togg"),
        ("'dan", "'dan"),
        ("Dockerdan", "docker"),
        ("podcastleri", "podcast"),
        ("finteklerin", "fintek"),
        ("kubernetesten", "kubernetes"),
        ("youtubedaki", "youtube"),
        ("podcastlerimizden", "podcast"),
        ("podcastlerinden", "podcast"),
        ("Dockerın", "docker"),
        ("Teslayı", "tesla"),
        // Kalan gövde < 4 harf veya ünlüsüz ise soyulmaz.
        ("awsden", "awsden"),
        ("grpcden", "grpcden"),
    ] {
        assert_eq!(
            yedek_arama_koku(kelime),
            beklenen,
            "{kelime} yedek_arama_koku hatalı"
        );
    }

    // Negatif kural: yalın teknik/yabancı kelimeler tek köklü yedekte asla bozulmaz.
    for yalin in [
        "claude", "vscode", "sqlite", "kotlin", "linkedin", "grafana", "tesla", "ubuntu", "apache",
        "supabase",
    ] {
        assert_eq!(yedek_arama_koku(yalin), yalin, "{yalin} bozulmamalı");
        assert_eq!(
            yedek_arama_kokleri(yalin).first().map(String::as_str),
            Some(yalin),
            "{yalin} çoklu yedekte ilk eleman olarak korunmalı"
        );
    }

    // İki aşamalı çoklu yedek kökler.
    assert_eq!(yedek_arama_kokleri("Docker'dan"), vec!["docker"]);
    assert_eq!(
        yedek_arama_kokleri("Dockerdan"),
        vec!["dockerdan", "docker"]
    );
    assert_eq!(yedek_arama_kokleri("Toggun"), vec!["toggun", "togg"]);
    assert_eq!(yedek_arama_kokleri("Claudeda"), vec!["claudeda", "claude"]);
    let kotlinde = yedek_arama_kokleri("Kotlinde");
    assert_eq!(kotlinde[0], "kotlinde");
    assert!(kotlinde.iter().any(|k| k == "kotlin"), "{kotlinde:?}");
}

#[cfg(feature = "ud")]
#[test]
fn cumle_tam_esnek_yuzey_ve_lemma_uyumu() {
    let gozluk = c().cumle_tam_esnek(&["yeni", "gozluk", "aldi", "."]);
    assert_eq!(gozluk[1].analysis.as_ref().unwrap().root, "gözlük");
    assert_eq!(gozluk[1].lemma.as_ref().unwrap().root, "gözlük");
    assert_eq!(gozluk[1].upos, kokek::UposTag::Noun);
    assert_eq!(gozluk[2].upos, kokek::UposTag::Verb);

    let onlarin = c().cumle_tam_esnek(&["Onlarin", "kitabini", "aldi", "."]);
    let onlarin_ekler: Vec<&str> = onlarin[1]
        .analysis
        .as_ref()
        .unwrap()
        .morphemes
        .iter()
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(onlarin_ekler, ["P3sg", "Acc"]);
    assert_eq!(onlarin[1].lemma.as_ref().unwrap().root, "kitap");

    let senin = c().cumle_tam_esnek(&["Senin", "kitabini", "aldin", "."]);
    let senin_ekler: Vec<&str> = senin[1]
        .analysis
        .as_ref()
        .unwrap()
        .morphemes
        .iter()
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(senin_ekler, ["P2sg", "Acc"]);

    let turev = c().cumle_tam_esnek(&["Bu", "artisla", "onemli", "karar", "alindi", "."]);
    assert_eq!(turev[1].analysis.as_ref().unwrap().root, "art");
    assert_eq!(turev[1].lemma.as_ref().unwrap().root, "artış");
    assert_eq!(turev[2].upos, kokek::UposTag::Adj);
}

#[test]
#[allow(deprecated)]
fn kokek_root_facade_deprecated_compat_aliases() {
    let a: kokek::Cozumleyici = kokek::Cozumleyici::new();
    let parses: Vec<kokek::Analiz> = a.cozumle("kitaplarımızdan");
    assert!(!parses.is_empty());
    let _: &[kokek::Ek] = &parses[0].morphemes;
    let _: kokek::EkId = parses[0].morphemes[0].id;
    assert_eq!(kokek::yedek_arama_koku("Docker'dan"), "docker");
    assert_eq!(kokek::yedek_arama_kokleri("Docker'dan"), vec!["docker"]);
    assert!(kokek::tur_uyumlu(kokek::Pos::Noun, "NOUN"));
    assert_eq!(kokek::bolutleme::parcalar("ev").len(), 1);
}
