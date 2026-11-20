//! Kök sözlüğü: Zemberek `.dict` dosyalarından isim kökleri ve gövde biçimleri.
//!
//! Biçim: `kelime [P:Noun, Prop; A:Voicing, LastVowelDrop]`. Öznitelik çıkarımı Zemberek'in
//! `TurkishDictionaryLoader.inferMorphemicAttributes` kuralıyla aynıdır.

use crate::ses::{ascii_katla, kucult, sapkasiz, unlu_mu};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Kısa anahtarlar için hızlı, kriptografik olmayan hash (rustc'nin FxHash'i). Sözlük
/// anahtarları dışarıdan seçilmediği için SipHash'in saldırı direncine gerek yok.
#[derive(Default)]
pub struct FxHasher(u64);

impl Hasher for FxHasher {
    fn write(&mut self, bytes: &[u8]) {
        let (parcalar, artan) = bytes.as_chunks::<8>();
        for p in parcalar {
            self.ekle(u64::from_le_bytes(*p));
        }
        for &b in artan {
            self.ekle(b as u64);
        }
    }

    fn write_u8(&mut self, b: u8) {
        self.ekle(b as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

impl FxHasher {
    fn ekle(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

pub type HizliMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;

// Zemberek `TurkishDictionaryLoader.DEFAULT_DICTIONARY_RESOURCES` ile aynı liste.
const DOSYALAR: [&str; 6] = [
    include_str!("../../../data/zemberek/master-dictionary.dict"),
    include_str!("../../../data/zemberek/non-tdk.dict"),
    include_str!("../../../data/zemberek/proper.dict"),
    include_str!("../../../data/zemberek/person-names.dict"),
    include_str!("../../../data/zemberek/proper-from-corpus.dict"),
    include_str!("../../../data/zemberek/abbreviations.dict"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tur {
    Isim,
    OzelIsim,
    Kisaltma,
    Zamir(ZamirTur),
    Fiil,
    Sifat,
    // Kapalı sınıflar (Zemberek Numeral, Adverb, PostPositive, Question, Conjunction,
    // Interjection, Determiner, Duplicator).
    Sayi,
    Zarf,
    Edat,
    Soru,
    Baglac,
    Unlem,
    Belirleyici,
    Ikileme,
}

/// Fiil gövdesinin başlangıç durumu (Zemberek kök durumları).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FiilGovde {
    /// Fiil değil.
    #[default]
    Yok,
    /// verbRoot_S.
    Kok,
    /// `-Iyor` önünde ünlüsü düşen gövde (ara → ar-ıyor), verbRoot_VowelDrop_S.
    Iyor,
    /// kavur: edilgen hariç her şey (verbLastVowelDropUnmodRoot_S).
    DusmeAsil,
    /// kavr: yalnız edilgen `-Il` (verbLastVowelDropModRoot_S).
    DusmeDegisik,
    /// de / ye ve di / yi (vDeYeRoot_S).
    DeYe,
    DiYi,
    /// imek: i-di, i-miş, i-se.
    Imek,
    /// değil: ek-fiil gibi çekilir.
    Degil,
    /// Fiil değil: son ünlüsü düşmüş özel gövde (içer-de, bur-dan; Zemberek
    /// nounLastVowelDropRoot_S), yalnız -lAr, -DA, -DAn.
    UnluDusmus,
}

/// Zemberek'in zamir alt türleri; belirsiz olanlar (âlem, başkası) `Miktar` sayılır, Zemberek de öyle yapar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZamirTur {
    Kisi,
    Isaret,
    Miktar,
    Soru,
    Donus,
    /// Alt türü yazılmamış zamir (beriki, falan): Zemberek'te miktar durumundan başlar ama
    /// kök koşullarına girmez (kimliği `beriki_Pron`, koşullar `beriki_Pron_Quant` arar).
    Diger,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Oznitelik {
    pub yumusama: bool,
    pub dusme: bool,
    pub ikizlesme: bool,
    pub ters_uyum: bool,
    /// Örtük çoğul (hayvanat, akarlar): `-lAr` almaz, çoğul gibi çekilir.
    pub ortuk_cogul: bool,
    /// Bileşik isim, 3. kişi iyeliği içinde (anasınıfı): haller n'li gelir.
    pub bilesik: bool,
    // Fiil öznitelikleri (Zemberek inferMorphemicAttributes, Verb).
    pub aorist_a: bool,
    pub aorist_i: bool,
    /// Ünlüyle biten fiil: `-Iyor` önünde ünlü düşer.
    pub ilerleyen_dusme: bool,
    /// Edilgen `-In` (ünlüyle ya da l ile biten fiil).
    pub edilgen_in: bool,
    /// Ettirgen `-t` (ünlüyle, ya da çok heceli ve l/r ile biten fiil).
    pub ettirgen_t: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Kok {
    /// Şapkasız küçük harf kök; bölütlemede bu yazılır.
    pub kok: String,
    /// Sözlükteki yazım, küçük harf, şapkalar korunur (kâğıt).
    pub ham: String,
    /// Uyum için okunuş (ABD → abede, Renault → reno); yoksa kök.
    pub okunus: Option<String>,
    pub tur: Tur,
    pub oz: Oznitelik,
    /// Zaman ismi (dün, hafta): yalın halde `-ki` alır (dünkü, haftaki).
    pub zaman: bool,
    /// Bileşik ismin parçaları birleşik (`Roots:baş-taç` → baştaç).
    pub bilesik_kok: Option<String>,
}

/// Bir kökün yüzeyde görünen gövdesi.
#[derive(Clone, Debug)]
pub struct Govde {
    pub kok: usize,
    pub yuzey: String,
    /// `Some(true)`: ardından ünlüyle başlayan ek gelmeli (kitab-ı).
    /// `Some(false)`: ünsüzle başlayan ek gelmeli ya da kelime bitmeli (kitap-lar).
    pub unlu_ister: Option<bool>,
    /// Zamirin özel gövdesi (ben → ban-a, birbiri → birbir-leri); kendi geçişleriyle başlar.
    pub degisik_zamir: bool,
    /// Bileşik ismin iyeliksiz gövdesi (baştacı → baştaç-lar-ı); yalnız `-lAr` ile sürer.
    pub bilesik_govde: bool,
    pub fiil: FiilGovde,
}

pub struct Sozluk {
    pub kokler: Vec<Kok>,
    pub govdeler: HizliMap<String, Vec<Govde>>,
    /// Türkçe özel harf içeren gövdeler için ASCII katlanmış anahtardan (`"gonl"`, `"isik"`)
    /// gerçek Türkçe gövde anahtarlarına eşleme (saf ASCII gövdeler `govdeler`'de doğrudan aranır).
    pub ascii_govdeler: HizliMap<String, Vec<String>>,
    /// Çalışma zamanında `ekle` ile eklenen köklerin şapkasız karmasından sözcük türü bit maskesine eşleme.
    pub ek_kok_turleri: HizliMap<u64, u32>,
    /// Gürültülü web derlemi (`proper-from-corpus.dict`) köklerinin `kokler` içindeki dizin aralığı.
    pub derlem_ozel_araligi: std::ops::Range<usize>,
}

/// Zemberek `TurkishAlphabet.stopConsonants`: kendiliğinden yumuşayan son harfler.
fn sert_durak(c: char) -> bool {
    matches!(c, 'ç' | 'k' | 'p' | 't')
}

/// Zemberek `TurkishSyllableExtractor.STRICT`: sondan hece hece ayırır; ayrılamazsa `false`
/// (iki ünsüzle biten `kart`, başı iki ünsüz `tren`, `url`).
fn hecelenir(k: &str) -> bool {
    let h: Vec<char> = k.chars().collect();
    let u = |i: usize| unlu_mu(h[i]);
    let mut son = h.len();
    while son > 0 {
        let n = if u(son - 1) {
            if son == 1 || u(son - 2) {
                1
            } else if son == 2 {
                2
            } else if !u(son - 3) && son == 3 {
                3
            } else {
                2
            }
        } else if son == 1 {
            return false;
        } else if u(son - 2) {
            if son == 2 || u(son - 3) {
                2
            } else if son == 3 || u(son - 4) {
                3
            } else if son == 4 {
                return false;
            } else {
                3
            }
        } else {
            // STRICT: iki ünsüzle biten hece yok.
            return false;
        };
        son -= n;
    }
    true
}

/// Satırı çözer; isim değilse `None`.
/// Sözlükte olmayan kelime için geçici özel isim kökü (Zemberek `tryWordWithApostrophe`):
/// okunuşunda ünlü yoksa harf harf okunur (FP → fepe).
pub fn ozel_isim(on: &str) -> Option<Kok> {
    let on: String = on.chars().filter(|&c| c != '.').collect();
    // Zemberek yabancı harfli (é, á, ñ) gövdeyi tahmin etmez.
    if !on
        .chars()
        .all(|c| c.is_ascii_lowercase() || "çğıöşüâîû".contains(c))
    {
        return None;
    }
    satir(&format!("{on} [P:Noun,Prop]"))
}

/// Sözlükte bulunmayan noktalı kısaltma için geçici kısaltma kökü (`Corp.'un` → `corp+un`,
/// `Ltd.'nin` → `ltd+nin`). Ünlü içeriyorsa yazıldığı gibi, içermiyorsa harf harf okunur.
pub fn kisaltma(on: &str, ters_uyum: bool) -> Option<Kok> {
    let mut k = ozel_isim(on)?;
    k.tur = Tur::Kisaltma;
    k.oz.ters_uyum = ters_uyum;
    if !k.kok.chars().any(unlu_mu) {
        k.okunus = Some(kisaltma_okunusu(&k.kok));
    }
    Some(k)
}

fn satir(s: &str) -> Option<Kok> {
    let s = s.trim();
    if s.is_empty() || s.starts_with('#') {
        return None;
    }
    let (kelime, meta) = match s.find('[') {
        Some(i) => (s[..i].trim(), s[i + 1..].trim_end_matches(']')),
        None => (s, ""),
    };
    if kelime.contains(' ') || kelime.is_empty() {
        return None;
    }
    let mut pos = "";
    let mut ikincil = "";
    let mut oz_listesi: Vec<&str> = Vec::new();
    let mut okunus: Option<String> = None;
    let mut parcalar: Option<String> = None;
    for parca in meta.split(';') {
        let Some((k, v)) = parca.split_once(':') else {
            continue;
        };
        let degerler: Vec<&str> = v.split(',').map(str::trim).collect();
        // Zemberek anahtarları büyük-küçük harf duyarsız okur (`Ash [pr:eş]`).
        match k.trim().to_ascii_lowercase().as_str() {
            "p" => {
                pos = degerler.first().copied().unwrap_or("");
                ikincil = degerler.get(1).copied().unwrap_or("");
            }
            "a" => oz_listesi = degerler,
            "pr" => okunus = Some(kucult(v.trim())),
            "roots" => parcalar = Some(kucult(v.trim()).replace('-', "")),
            _ => {}
        }
    }
    let buyuk = kelime.chars().next().is_some_and(char::is_uppercase);
    let tur = match (pos, ikincil) {
        ("Pron", "Pers") => Tur::Zamir(ZamirTur::Kisi),
        ("Pron", "Demons") => Tur::Zamir(ZamirTur::Isaret),
        ("Pron", "Ques") => Tur::Zamir(ZamirTur::Soru),
        ("Pron", "Reflex") => Tur::Zamir(ZamirTur::Donus),
        ("Pron", "Quant") => Tur::Zamir(ZamirTur::Miktar),
        ("Pron", _) => Tur::Zamir(ZamirTur::Diger),
        ("Noun", "Prop") | ("Prop", _) => Tur::OzelIsim,
        ("Noun", "Abbrv") | ("Abbrv", _) => Tur::Kisaltma,
        ("Noun", _) => Tur::Isim,
        ("Adj", _) => Tur::Sifat,
        ("Num", _) => Tur::Sayi,
        ("Adv", _) => Tur::Zarf,
        ("Postp", _) => Tur::Edat,
        ("Ques", _) => Tur::Soru,
        ("Conj", _) => Tur::Baglac,
        ("Interj", _) => Tur::Unlem,
        ("Det", _) => Tur::Belirleyici,
        ("Dup", _) => Tur::Ikileme,
        ("", _) if buyuk => Tur::OzelIsim,
        ("Verb", _) => Tur::Fiil,
        ("", _) if kelime.ends_with("mak") || kelime.ends_with("mek") => Tur::Fiil,
        ("", _) => Tur::Isim,
        _ => return None,
    };
    // Zemberek generateRoot: tire ve kesme silinir (e-posta → eposta).
    let ham: String = kucult(kelime)
        .chars()
        .filter(|&c| c != '-' && c != '\'' && c != '’')
        .collect();
    // Zemberek generateRoot: fiilde -mak/-mek atılır.
    let ham = if tur == Tur::Fiil && (ham.ends_with("mak") || ham.ends_with("mek")) {
        ham[..ham.len() - 3].to_string()
    } else {
        ham
    };
    let kok = sapkasiz(&ham);
    if kok.is_empty() {
        return None;
    }
    // Zemberek getItem: okunuşu yazılmamış kısaltma tahminle, ünlüsüz kelime harf harf okunur
    // (Flynn → feleyenene).
    if okunus.is_none() && (tur == Tur::Kisaltma || !kok.chars().any(unlu_mu)) {
        okunus = Some(kisaltma_okunusu(&kok));
    }
    let var = |a: &str| oz_listesi.contains(&a);
    let mut oz = Oznitelik {
        yumusama: var("Voicing"),
        dusme: var("LastVowelDrop"),
        ikizlesme: var("Doubling"),
        ters_uyum: var("InverseHarmony"),
        ortuk_cogul: var("ImplicitPlural"),
        bilesik: var("CompoundP3sg"),
        ..Oznitelik::default()
    };
    // Zemberek çıkarımı: çok heceli, süreksiz ünsüzle biten cins isimler yumuşar.
    let unlu_sayisi = kok.chars().filter(|&c| unlu_mu(c)).count();
    let son = kok.chars().last()?;
    // Zemberek: Noun, Adjective, Duplicator için.
    let ad_sifat = matches!(tur, Tur::Isim | Tur::Sifat);
    if ad_sifat && unlu_sayisi > 1 && sert_durak(son) && !var("NoVoicing") && !oz.ters_uyum {
        oz.yumusama = true;
    }
    // Zemberek: Noun (özel isim hariç; kısaltma dahil), Adjective, Duplicator.
    let nk_og = matches!(tur, Tur::Isim | Tur::Sifat | Tur::Kisaltma | Tur::Ikileme);
    if nk_og && (kok.ends_with("nk") || kok.ends_with("og")) && !var("NoVoicing") {
        oz.yumusama = true;
    }
    if tur == Tur::Fiil {
        let unlu_son = unlu_mu(son);
        oz.aorist_a = var("Aorist_A");
        oz.aorist_i = var("Aorist_I");
        if unlu_son {
            oz.ilerleyen_dusme = true;
            oz.edilgen_in = true;
        }
        if unlu_sayisi > 1 && !oz.aorist_a {
            oz.aorist_i = true;
        }
        if unlu_sayisi == 1 && !oz.aorist_i {
            oz.aorist_a = true;
        }
        if son == 'l' {
            oz.edilgen_in = true;
        }
        if unlu_son || (matches!(son, 'l' | 'r') && unlu_sayisi > 1) {
            oz.ettirgen_t = true;
        }
    }
    let bilesik_kok = parcalar.filter(|_| oz.bilesik).map(|p| sapkasiz(&p));
    Some(Kok {
        kok,
        ham,
        okunus,
        tur,
        oz,
        zaman: ikincil == "Time",
        bilesik_kok,
    })
}

/// Zemberek `PronunciationGuesser.guessForAbbreviation`: hecelenemeyen, kısa ya da iki ünsüzle
/// başlayan kısaltma harf harf okunur (TBMM → tebememe, Url → urele), gerisi yazıldığı gibi (Tübitak).
fn kisaltma_okunusu(k: &str) -> String {
    let h: Vec<char> = k.chars().collect();
    let harf_harf = !hecelenir(k) || h.len() < 3 || (!unlu_mu(h[0]) && !unlu_mu(h[1]));
    if !harf_harf {
        return k.replace('w', "v").replace('q', "k").replace('x', "ks");
    }
    h.iter()
        .enumerate()
        .map(|(i, &c)| match c {
            // Zemberek: kısaltmaların çoğu sondaki k'yı "ka" okur (AK → aka, BJK → bejeka).
            'k' if i == h.len() - 1 => "ka".to_string(),
            'b' => "be".to_string(),
            'c' => "ce".to_string(),
            'ç' => "çe".to_string(),
            'd' => "de".to_string(),
            'f' => "fe".to_string(),
            'g' => "ge".to_string(),
            'ğ' => "yumuşakge".to_string(),
            'h' => "he".to_string(),
            'j' => "je".to_string(),
            'k' => "ke".to_string(),
            'l' => "le".to_string(),
            'm' => "me".to_string(),
            'n' => "ne".to_string(),
            'p' => "pe".to_string(),
            'r' => "re".to_string(),
            's' => "se".to_string(),
            'ş' => "şe".to_string(),
            't' => "te".to_string(),
            'v' => "ve".to_string(),
            'y' => "ye".to_string(),
            'z' => "ze".to_string(),
            'w' => "dabılyu".to_string(),
            'q' => "kü".to_string(),
            'x' => "iks".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// Zemberek `specialRoots` içindeki son ünlüsü düşen kökler.
fn son_unlu_duser(k: &Kok) -> bool {
    matches!(
        (k.kok.as_str(), k.tur),
        ("içeri", Tur::Isim | Tur::Sifat)
            | ("dışarı", Tur::Isim | Tur::Sifat | Tur::Edat)
            | ("yukarı", Tur::Isim | Tur::Sifat)
            | ("ileri", Tur::Isim)
            | ("şura" | "bura" | "ora", Tur::Isim)
    )
}

/// Fiilin gövdeleri: (yüzey, ünlü ister mi, başlangıç). Zemberek `handleSpecialRoots` ve
/// `generateModifiedRootNodes` (Voicing, LastVowelDrop, ProgressiveVowelDrop).
fn fiil_govdeleri(k: &Kok) -> Vec<(String, Option<bool>, FiilGovde)> {
    match k.kok.as_str() {
        "de" | "ye" => {
            let d = if k.kok == "de" { "di" } else { "yi" };
            return vec![
                (k.kok.clone(), None, FiilGovde::DeYe),
                (d.to_string(), None, FiilGovde::DiYi),
            ];
        }
        "i" => return vec![(k.kok.clone(), None, FiilGovde::Imek)],
        "değil" => return vec![(k.kok.clone(), None, FiilGovde::Degil)],
        _ => {}
    }
    let oz = &k.oz;
    let asil_tur = if oz.dusme {
        FiilGovde::DusmeAsil
    } else {
        FiilGovde::Kok
    };
    let mut v = vec![(
        k.kok.clone(),
        if oz.yumusama { Some(false) } else { None },
        asil_tur,
    )];
    let mut h: Vec<char> = k.kok.chars().collect();
    let n = h.len();
    if oz.yumusama {
        let onceki = if n >= 2 { h[n - 2] } else { ' ' };
        h[n - 1] = match h[n - 1] {
            'p' => 'b',
            'ç' => 'c',
            't' => 'd',
            'k' if onceki == 'n' => 'g',
            'k' | 'g' => 'ğ',
            c => c,
        };
        v.push((h.iter().collect(), Some(true), FiilGovde::Kok));
    } else if oz.dusme && n >= 2 && !unlu_mu(h[n - 1]) {
        h.remove(n - 2);
        v.push((h.iter().collect(), Some(true), FiilGovde::DusmeDegisik));
    } else if oz.ilerleyen_dusme && n > 1 {
        h.pop();
        v.push((h.iter().collect(), None, FiilGovde::Iyor));
    }
    v
}

/// Ünlüyle başlayan ekten önceki gövde (kitap → kitab, burun → burn, hak → hakk).
fn degisik_govde(kok: &str, oz: &Oznitelik) -> Option<String> {
    if !(oz.yumusama || oz.dusme || oz.ikizlesme) {
        return None;
    }
    let mut h: Vec<char> = kok.chars().collect();
    if oz.yumusama {
        let n = h.len();
        let onceki = if n >= 2 { h[n - 2] } else { ' ' };
        h[n - 1] = match h[n - 1] {
            'p' => 'b',
            'ç' => 'c',
            't' => 'd',
            'k' if onceki == 'n' => 'g',
            // rafting → raftingi: ng değişmez.
            'g' if onceki == 'n' => 'g',
            'k' | 'g' => 'ğ',
            c => c,
        };
    }
    if oz.dusme {
        let i = h.iter().rposition(|&c| unlu_mu(c))?;
        h.remove(i);
    }
    if oz.ikizlesme {
        let son = *h.last()?;
        h.push(son);
    }
    Some(h.into_iter().collect())
}

impl Sozluk {
    pub fn yukle() -> Sozluk {
        let mut sozluk = Sozluk {
            kokler: Vec::new(),
            govdeler: HizliMap::default(),
            ascii_govdeler: HizliMap::default(),
            ek_kok_turleri: HizliMap::default(),
            derlem_ozel_araligi: 0..0,
        };
        let mut gorulen = std::collections::HashSet::new();
        // `proper-from-corpus.dict` (DOSYALAR[4]) gürültülü ASCII yazımlar içerdiğinden en son yüklenir
        // ki doğrulanmış sözlüklerle ortak olan kökler doğrulanmış aralıkta kalsın.
        for &dosya_idx in &[0usize, 1, 2, 3, 5, 4] {
            if dosya_idx == 4 {
                sozluk.derlem_ozel_araligi.start = sozluk.kokler.len();
            }
            for k in DOSYALAR[dosya_idx].lines().filter_map(satir) {
                if gorulen.insert(k.clone()) {
                    sozluk.kok_yerlestir(k);
                }
            }
            if dosya_idx == 4 {
                sozluk.derlem_ozel_araligi.end = sozluk.kokler.len();
            }
        }
        sozluk
    }

    /// Zemberek `.dict` biçimindeki satırları sözlüğe ekler; yeni eklenen kök sayısını döndürür.
    pub fn ekle(&mut self, satirlar: &str) -> usize {
        let mut eklenen = 0usize;
        for k in satirlar.lines().filter_map(satir) {
            let zaten_var = self
                .govdeler
                .get(&k.kok)
                .is_some_and(|gs| gs.iter().any(|g| self.kokler[g.kok] == k));
            if !zaten_var {
                let karma = crate::secim::fx(&k.kok);
                let bit = 1u32 << crate::secim::tur_no(k.tur);
                *self.ek_kok_turleri.entry(karma).or_insert(0) |= bit;
                self.kok_yerlestir(k);
                eklenen += 1;
            }
        }
        eklenen
    }

    fn govde_kaydet(&mut self, g: Govde) {
        let giris = self.govdeler.entry(g.yuzey.clone());
        let yeni_anahtar = matches!(giris, std::collections::hash_map::Entry::Vacant(_));
        if yeni_anahtar {
            let ascii = ascii_katla(&g.yuzey);
            if ascii != g.yuzey {
                self.ascii_govdeler
                    .entry(ascii)
                    .or_default()
                    .push(g.yuzey.clone());
            }
        }
        giris.or_default().push(g);
    }

    fn kok_yerlestir(&mut self, k: Kok) {
        let i = self.kokler.len();
        if k.tur == Tur::Fiil {
            for (yuzey, unlu_ister, fiil) in fiil_govdeleri(&k) {
                self.govde_kaydet(Govde {
                    kok: i,
                    yuzey,
                    unlu_ister,
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil,
                });
            }
            self.kokler.push(k);
            return;
        }
        // Zemberek handleSpecialRoots: içeri_Noun, bura_Noun… ikinci gövde, ünsüz ister.
        if son_unlu_duser(&k) {
            let y: String = k.kok.chars().take(k.kok.chars().count() - 1).collect();
            self.govde_kaydet(Govde {
                kok: i,
                yuzey: y,
                unlu_ister: Some(false),
                degisik_zamir: false,
                bilesik_govde: false,
                fiil: FiilGovde::UnluDusmus,
            });
        }
        match degisik_govde(&k.kok, &k.oz) {
            Some(d) => {
                self.govde_kaydet(Govde {
                    kok: i,
                    yuzey: k.kok.clone(),
                    unlu_ister: Some(false),
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::Yok,
                });
                self.govde_kaydet(Govde {
                    kok: i,
                    yuzey: d,
                    unlu_ister: Some(true),
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::Yok,
                });
            }
            None => self.govde_kaydet(Govde {
                kok: i,
                yuzey: k.kok.clone(),
                unlu_ister: None,
                degisik_zamir: false,
                bilesik_govde: false,
                fiil: FiilGovde::Yok,
            }),
        }
        // Zemberek `StemTransitionsBase.handleSpecialRoots`.
        let ozel = match (k.tur, k.kok.as_str()) {
            (Tur::Zamir(ZamirTur::Kisi), "ben") => Some("ban"),
            (Tur::Zamir(ZamirTur::Kisi), "sen") => Some("san"),
            (Tur::Zamir(ZamirTur::Miktar), "birbiri") => Some("birbir"),
            (Tur::Zamir(ZamirTur::Miktar), "çoğu") => Some("çok"),
            (Tur::Zamir(ZamirTur::Miktar), "öbürü") => Some("öbür"),
            (Tur::Zamir(ZamirTur::Miktar), "birçoğu") => Some("birçok"),
            _ => None,
        };
        // Zemberek: bileşik isme iyeliksiz sahte kök (atkuyruğu → atkuyruk), yumuşamasız.
        if let (Some(b), Tur::Isim | Tur::OzelIsim | Tur::Sifat) = (&k.bilesik_kok, k.tur) {
            self.govde_kaydet(Govde {
                kok: i,
                yuzey: b.clone(),
                unlu_ister: None,
                degisik_zamir: false,
                bilesik_govde: true,
                fiil: FiilGovde::Yok,
            });
        }
        if let Some(o) = ozel {
            self.govde_kaydet(Govde {
                kok: i,
                yuzey: o.to_string(),
                unlu_ister: None,
                degisik_zamir: true,
                bilesik_govde: false,
                fiil: FiilGovde::Yok,
            });
        }
        self.kokler.push(k);
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn govde_kurallari() {
        let oz = |y, d, i| Oznitelik {
            yumusama: y,
            dusme: d,
            ikizlesme: i,
            ters_uyum: false,
            ortuk_cogul: false,
            bilesik: false,
            ..Oznitelik::default()
        };
        assert_eq!(
            degisik_govde("kitap", &oz(true, false, false)).as_deref(),
            Some("kitab")
        );
        assert_eq!(
            degisik_govde("renk", &oz(true, false, false)).as_deref(),
            Some("reng")
        );
        assert_eq!(
            degisik_govde("burun", &oz(false, true, false)).as_deref(),
            Some("burn")
        );
        assert_eq!(
            degisik_govde("hak", &oz(false, false, true)).as_deref(),
            Some("hakk")
        );
    }

    #[test]
    fn satir_cozumu() {
        let k = satir("kitap").unwrap();
        assert!(k.oz.yumusama);
        let f = satir("kanıtlamak").unwrap();
        assert_eq!((f.tur, f.kok.as_str()), (Tur::Fiil, "kanıtla"));
        assert!(f.oz.ilerleyen_dusme && f.oz.aorist_i && f.oz.ettirgen_t);
        assert!(satir("gitmek [A:Voicing]").unwrap().oz.aorist_a);
        assert!(!satir("riayet [A:NoVoicing]").unwrap().oz.yumusama);
        assert_eq!(satir("Abad [P: Noun,Prop]").unwrap().tur, Tur::OzelIsim);
    }
}

#[cfg(test)]
mod hece_testleri {
    use super::*;

    #[test]
    fn hece_ve_kisaltma() {
        assert!(hecelenir("kitap"));
        assert!(hecelenir("tübitak"));
        assert!(!hecelenir("kart"));
        assert!(!hecelenir("url"));
        assert!(!hecelenir("tren"));
        assert_eq!(kisaltma_okunusu("url"), "urele");
        assert_eq!(kisaltma_okunusu("tübitak"), "tübitak");
        assert_eq!(kisaltma_okunusu("tbmm"), "tebememe");
    }
}
