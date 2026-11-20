//! Belirsizlik giderme: cümledeki her kelimenin adaylarından birini seçer.
//!
//! Ortalamalı perceptron (Zemberek'in yaklaşımı): aday, kendi kök/tür/ek özellikleri, kelimenin
//! kendisi, komşu kelimeler, cümledeki kişi/tamlayan ipuçları ve soldaki seçilmiş çözümlemeyle
//! puanlanır; soldan sağa açgözlü seçim. Model `examples/egit.rs` ile TrMor2018'den eğitilir.

use std::cell::OnceCell;
use std::hash::Hasher;
use std::sync::OnceLock;

use crate::Analiz;
use crate::sozluk::{FxHasher, HizliMap, Tur, ZamirTur};

const SOZLUK_DOSYALARI: [&str; 5] = [
    include_str!("../../../data/zemberek/master-dictionary.dict"),
    include_str!("../../../data/zemberek/non-tdk.dict"),
    include_str!("../../../data/zemberek/proper.dict"),
    include_str!("../../../data/zemberek/person-names.dict"),
    include_str!("../../../data/zemberek/abbreviations.dict"),
];

/// Kelimenin yalnızca küçük ASCII harf/rakam ve şapkasız küçük Türkçe harflerden (`çğışöü`)
/// oluşup oluşmadığını UTF-8 baytlarından tek geçişte denetler.
#[inline]
fn sade_kucuk_mu(kelime: &str) -> bool {
    let b = kelime.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let x = b[i];
        if x.is_ascii_lowercase() || x.is_ascii_digit() {
            i += 1;
        } else if i + 1 < b.len()
            && matches!(
                (x, b[i + 1]),
                (0xc3, 0xa7 | 0xb6 | 0xbc) | (0xc4, 0x9f | 0xb1) | (0xc5, 0x9f)
            )
        {
            i += 2;
        } else {
            return false;
        }
    }
    true
}

/// Doğrulanmış sözlük köklerinin şapkasız küçük karmasından sözcük türü bit maskesine eşleme.
/// Yalnız `Cumle::turleri_kur` çağrıldığında tek seferlik kurulur.
fn sozluk_kok_turleri() -> &'static HizliMap<u64, u32> {
    static HARITA: OnceLock<HizliMap<u64, u32>> = OnceLock::new();
    HARITA.get_or_init(|| {
        let mut harita = HizliMap::default();
        harita.reserve(56_000);
        let mut tampon = String::with_capacity(64);
        for dosya in SOZLUK_DOSYALARI {
            for ham_satir in dosya.lines() {
                let s = ham_satir.trim();
                if s.is_empty() || s.starts_with('#') {
                    continue;
                }
                let (kelime, meta) = match s.find('[') {
                    Some(i) => (s[..i].trim(), s[i + 1..].trim_end_matches(']')),
                    None => (s, ""),
                };
                if kelime.is_empty() || kelime.as_bytes().contains(&b' ') {
                    continue;
                }
                let (ana_tur, ikincil) = if let Some(konum) = meta.find("P:") {
                    let kalan = &meta[konum + 2..];
                    let bitis = kalan.find(';').unwrap_or(kalan.len());
                    let deger = kalan[..bitis].trim();
                    match deger.split_once(',') {
                        Some((a, b)) => (a.trim(), b.trim()),
                        None => (deger, ""),
                    }
                } else {
                    ("", "")
                };
                let b0 = kelime.as_bytes()[0];
                let buyuk = if b0.is_ascii() {
                    b0.is_ascii_uppercase()
                } else {
                    kelime.chars().next().is_some_and(char::is_uppercase)
                };
                let tur = match (ana_tur, ikincil) {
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
                    _ => continue,
                };
                let karma = if sade_kucuk_mu(kelime) {
                    let govde = if tur == Tur::Fiil
                        && (kelime.ends_with("mak") || kelime.ends_with("mek"))
                    {
                        &kelime[..kelime.len() - 3]
                    } else {
                        kelime
                    };
                    if govde.is_empty() {
                        continue;
                    }
                    fx(govde)
                } else if kelime.is_ascii() {
                    tampon.clear();
                    for b in kelime.bytes() {
                        match b {
                            b'-' | b'\'' => {}
                            b'I' => tampon.push('ı'),
                            _ => tampon.push(char::from(b.to_ascii_lowercase())),
                        }
                    }
                    if tur == Tur::Fiil && (tampon.ends_with("mak") || tampon.ends_with("mek")) {
                        tampon.truncate(tampon.len() - 3);
                    }
                    if tampon.is_empty() {
                        continue;
                    }
                    fx(&tampon)
                } else {
                    tampon.clear();
                    for c in kelime.chars() {
                        match c {
                            '-' | '\'' | '’' => {}
                            'İ' | 'Î' | 'î' => tampon.push('i'),
                            'I' => tampon.push('ı'),
                            'Â' | 'â' => tampon.push('a'),
                            'Û' | 'û' => tampon.push('u'),
                            'Ç' => tampon.push('ç'),
                            'Ğ' => tampon.push('ğ'),
                            'Ö' => tampon.push('ö'),
                            'Ş' => tampon.push('ş'),
                            'Ü' => tampon.push('ü'),
                            _ if c.is_ascii() => tampon.push(c.to_ascii_lowercase()),
                            _ => {
                                for k in c.to_lowercase() {
                                    tampon.push(crate::ses::sapkasiz_harf(k));
                                }
                            }
                        }
                    }
                    if tur == Tur::Fiil && (tampon.ends_with("mak") || tampon.ends_with("mek")) {
                        tampon.truncate(tampon.len() - 3);
                    }
                    if tampon.is_empty() {
                        continue;
                    }
                    fx(&tampon)
                };
                *harita.entry(karma).or_default() |= 1u32 << tur_no(tur);
            }
        }
        harita
    })
}

/// Özellik ağırlıkları (özellik hash'i → ağırlık).
#[derive(Default)]
pub struct Model {
    pub agirlik: HizliMap<u64, f32>,
}

const M_FIIL_VAR: u16 = 1 << 0;
const M_SADECE_FIIL: u16 = 1 << 1;
const M_ETKEN_FIIL: u16 = 1 << 8;
const M_ISIM_VAR: u16 = 1 << 9;
const M_SIFAT_VAR: u16 = 1 << 10;
const M_EDAT_VAR: u16 = 1 << 11;
const M_TAMLANAN_VAR: u16 = 1 << 12;

/// Cümle içi aday özetleri: kelime başı morfolojik bit maskesi ve alt-cümle yüklem dizini.
struct AdayBaglami {
    maske: Vec<u16>,
    alt_yuklem: Vec<usize>,
}

/// Lemma adayının türev zincirindeki kesim noktası özeti (`ozellikler_lemma` için).
#[derive(Clone, Copy)]
struct KesimOzeti {
    kok_karma: u64,
    kesilen: u64,
    ek_say: u16,
    tur: u8,
    derin_tur: u8,
    kesilen_say: u8,
    kesilen_sinif: u8,
    sozlukte: bool,
}

/// Bir cümlenin seçime hazır hali: küçük harfli kelimeler, büyük harf ve bağlam özetleri.
pub struct Cumle<'a> {
    pub kucuk: Vec<String>,
    pub buyuk: Vec<bool>,
    pub ham: &'a [&'a str],
    /// Kelime başına önceden hesaplanmış hash'ler: tamamı, son 2, 3 ve 4 harf.
    parca: Vec<[u64; 4]>,
    /// Cümlenin yüklem adayı (sondaki harfli kelime; kişisiz soru eki varsa bir solu).
    yuklem: usize,
    /// Sol bağlamdaki kişi/tamlayan zamiri ipucu (alt 4 bit özne, üst 4 bit yakın tamlayan).
    zamir: Vec<u8>,
    /// Kök/çözümleme modeli için tembel hesaplanan cümle içi morfolojik bağlam.
    baglam: OnceCell<AdayBaglami>,
    /// Kelimenin türemiş tür, UD etkin tür ve morfolojik ipucu maskesi; lemma ve UPOS kullanır.
    pub turler: Vec<u64>,
    /// Şapkasız, kesmesiz küçük yazım; lemma özellikleri kullanır.
    pub duz: Vec<String>,
    /// Kelime adaylarının düzleştirilmiş kesim özetleri ve kelime başlangıç dizinleri.
    kesimler: Vec<KesimOzeti>,
    kesim_bas: Vec<u32>,
    ek_sozluk: Option<&'a HizliMap<u64, u32>>,
}

/// Zamir cümle/alt-cümle başında mı ya da küçük harfle mi yazılmış (`Kamu - Sen` elenir).
fn zamir_konumu_uygun(ham: &[&str], buyuk: &[bool], i: usize) -> bool {
    if !buyuk[i] || i == 0 {
        return true;
    }
    let onceki = ham[i - 1];
    matches!(
        onceki,
        "\"" | "'" | "“" | "‘" | "«" | "." | "!" | "?" | ":" | ";"
    ) || (i == 1 && matches!(onceki, "-" | "–" | "—"))
}

impl<'a> Cumle<'a> {
    pub fn new(ham: &'a [&'a str]) -> Self {
        let kucuk: Vec<String> = ham.iter().map(|w| crate::ses::kucult(w)).collect();
        let buyuk: Vec<bool> = ham
            .iter()
            .map(|w| w.chars().next().is_some_and(char::is_uppercase))
            .collect();
        let parca = kucuk
            .iter()
            .map(|w| {
                [
                    fx(w),
                    fx(son_harfler(w, 2)),
                    fx(son_harfler(w, 3)),
                    fx(son_harfler(w, 4)),
                ]
            })
            .collect();
        let mut yuklem = usize::MAX;
        for (i, w) in ham.iter().enumerate().rev() {
            if w.chars().next().is_some_and(char::is_alphanumeric) {
                yuklem = i;
                if i > 0
                    && soru_eki_mi(&kucuk[i])
                    && ham[i - 1].chars().next().is_some_and(char::is_alphanumeric)
                {
                    yuklem = i - 1;
                }
                break;
            }
        }
        let mut zamir = Vec::with_capacity(kucuk.len());
        let (mut ozne, mut tam, mut kalan) = (0u8, 0u8, 0u8);
        for (i, w) in kucuk.iter().enumerate() {
            zamir.push((tam << 4) | ozne);
            match w.as_str() {
                "," | ";" | ":" => {
                    ozne = 0;
                    tam = 0;
                    kalan = 0;
                }
                "ve" | "ama" | "fakat" | "ancak" | "çünkü" | "ki" | "oysa" => {
                    tam = 0;
                    kalan = 0;
                }
                "ben" if zamir_konumu_uygun(ham, &buyuk, i) => ozne = 1,
                "sen" if zamir_konumu_uygun(ham, &buyuk, i) => ozne = 2,
                "biz" if zamir_konumu_uygun(ham, &buyuk, i) => ozne = 4,
                "siz" if zamir_konumu_uygun(ham, &buyuk, i) => ozne = 5,
                "onlar" if zamir_konumu_uygun(ham, &buyuk, i) => ozne = 6,
                "benim" if zamir_konumu_uygun(ham, &buyuk, i) => (tam, kalan) = (1, 3),
                "senin" if zamir_konumu_uygun(ham, &buyuk, i) => (tam, kalan) = (2, 3),
                "onun" if zamir_konumu_uygun(ham, &buyuk, i) => (tam, kalan) = (3, 3),
                "bizim" if zamir_konumu_uygun(ham, &buyuk, i) => (tam, kalan) = (4, 3),
                "sizin" if zamir_konumu_uygun(ham, &buyuk, i) => (tam, kalan) = (5, 3),
                "onların" if zamir_konumu_uygun(ham, &buyuk, i) => (tam, kalan) = (6, 3),
                _ if kalan > 0 && ham[i].chars().next().is_some_and(char::is_alphanumeric) => {
                    kalan -= 1;
                    if kalan == 0 {
                        tam = 0;
                    }
                }
                _ => {}
            }
        }
        Cumle {
            parca,
            kucuk,
            buyuk,
            ham,
            yuklem,
            zamir,
            baglam: OnceCell::new(),
            turler: Vec::new(),
            duz: Vec::new(),
            kesimler: Vec::new(),
            kesim_bas: Vec::new(),
            ek_sozluk: None,
        }
    }

    /// Kök/çözümleme modeli için cümledeki adayların morfolojik bağlam özetini kurar.
    pub fn baglam_kur(&self, adaylar: &[Vec<Analiz>]) {
        let _ = self
            .baglam
            .get_or_init(|| aday_baglami_hesapla(self, adaylar));
    }

    /// Komşu kelimelerin türemiş türlerini ve kesim noktası özetlerini hazırlar
    /// (`ozellikler_lemma` ve `upos_ozellikleri` için).
    pub fn turleri_kur(&mut self, adaylar: &[Vec<Analiz>]) {
        self.turleri_kur_ek(adaylar, None);
    }

    /// Çalışma zamanı sözlüğü (`sozluk_ekle`) kök türleriyle birleştirerek tür ve kesim özetlerini hazırlar.
    pub fn turleri_kur_ek(
        &mut self,
        adaylar: &[Vec<Analiz>],
        ek_sozluk: Option<&'a HizliMap<u64, u32>>,
    ) {
        self.ek_sozluk = ek_sozluk;
        self.duz = self
            .kucuk
            .iter()
            .map(|w| {
                if w.chars()
                    .any(|c| crate::ses::sapkali_mi(c) || matches!(c, '\'' | '’'))
                {
                    crate::ses::sapkasiz(w)
                        .chars()
                        .filter(|c| !matches!(c, '\'' | '’'))
                        .collect()
                } else {
                    w.clone()
                }
            })
            .collect();
        self.turler.clear();
        self.turler.reserve(adaylar.len());
        let toplam_aday: usize = adaylar.iter().map(Vec::len).sum();
        self.kesimler.clear();
        self.kesimler.reserve(toplam_aday);
        self.kesim_bas.clear();
        self.kesim_bas.reserve(adaylar.len() + 1);

        let sozluk = sozluk_kok_turleri();
        let sozluk_oku = |karma: u64| -> u32 {
            sozluk.get(&karma).copied().unwrap_or(0)
                | ek_sozluk
                    .and_then(|ek| ek.get(&karma).copied())
                    .unwrap_or(0)
        };
        for (i, ad) in adaylar.iter().enumerate() {
            self.kesim_bas.push(self.kesimler.len() as u32);
            let duz = self.duz[i].as_str();
            let duz_sozluk = sozluk_oku(fx(duz));
            let mut m = 0u64;
            if self.buyuk[i] && (duz_sozluk & ((1 << 2) | (1 << 3))) != 0 {
                m |= 1u64 << 50;
            }
            for (j, x) in ad.iter().enumerate() {
                let kok_karma = fx(&x.kok);
                let xt = tur_no(x.tur);
                let kok_sozluk = sozluk_oku(kok_karma);
                let aday_sozlukte = (kok_sozluk & (1u32 << xt)) != 0;
                let sonek_uygun = |b: &Analiz| {
                    b.ekler.len() > x.ekler.len()
                        && b.ekler[b.ekler.len() - x.ekler.len()..]
                            .iter()
                            .zip(&x.ekler)
                            .all(|(e1, e2)| e1.kimlik == e2.kimlik)
                };
                let ayni_lemma_kaynak = if ad.len() > 1 {
                    ad.iter().find(|b| b.lemma == x.lemma && sonek_uygun(b))
                } else {
                    None
                };
                let son_sentetik = j + 1 == ad.len()
                    && ad.len() > 1
                    && x.ekler.is_empty()
                    && x.kok == duz
                    && !aday_sozlukte;
                if !son_sentetik {
                    let (_, kst, udt, _, _, cekim) = upos_analiz_ozeti(x);
                    m |= 1u64 << kst;
                    if ayni_lemma_kaynak.is_none() {
                        m |= 1u64 << (20 + udt);
                        if x.ekler.iter().any(|e| e.kimlik == "Pass") {
                            m |= 1u64 << 40;
                        }
                        let turetmesiz = !x
                            .ekler
                            .iter()
                            .any(|e| crate::morfotaktik::turetme_eki(e.kimlik));
                        let ozel_kucuk =
                            !self.buyuk[i] && matches!(x.tur, Tur::OzelIsim | Tur::Kisaltma);
                        if turetmesiz && aday_sozlukte && xt != 5 && !ozel_kucuk {
                            m |= 1u64 << 41;
                        }
                        if (cekim & 2) != 0 && matches!(kst, 1..=3) {
                            m |= 1u64 << 42;
                        }
                        if let Some(son_k) = x.ekler.last().map(|e| e.kimlik) {
                            let hk = hal_kodu(son_k);
                            if hk != 0 {
                                m |= 1u64 << (42 + hk);
                            }
                        }
                        if self.buyuk[i] && (kok_sozluk & ((1 << 2) | (1 << 3))) != 0 {
                            m |= 1u64 << 50;
                        }
                    }
                }

                if ad.len() > 1 {
                    // Adayın kendisinden daha derin olan kaynak analizi bulup kesilen ekleri kaydet.
                    let kaynak = ayni_lemma_kaynak.or_else(|| ad.iter().find(|b| sonek_uygun(b)));
                    let (kesilen, derin_tur, kesilen_say, kesilen_sinif) = match kaynak {
                        Some(b) => {
                            let fark = b.ekler.len() - x.ekler.len();
                            let sinif = b.ekler[..fark]
                                .iter()
                                .fold(0u8, |s, e| s | ek_sinifi(e.kimlik));
                            (
                                fx(b.ekler[fark - 1].kimlik),
                                tur_no(b.tur) as u8,
                                fark.min(4) as u8,
                                sinif,
                            )
                        }
                        None => (EKSIZ, xt as u8, 0, 0),
                    };
                    self.kesimler.push(KesimOzeti {
                        kok_karma,
                        kesilen,
                        ek_say: x.ekler.len().min(u16::MAX as usize) as u16,
                        tur: xt as u8,
                        derin_tur,
                        kesilen_say,
                        kesilen_sinif,
                        sozlukte: aday_sozlukte,
                    });
                }
            }
            self.turler.push(m);
        }
        self.kesim_bas.push(self.kesimler.len() as u32);
    }

    #[inline]
    fn kesim_bul(
        &self,
        i: usize,
        kok_karma: u64,
        ek_say: usize,
        tur: u64,
    ) -> (u64, u64, u64, u64, bool) {
        if let Some(&bas) = self.kesim_bas.get(i) {
            let bitis = self.kesim_bas[i + 1] as usize;
            let ek_u16 = ek_say.min(u16::MAX as usize) as u16;
            let tur_u8 = tur as u8;
            for k in &self.kesimler[bas as usize..bitis] {
                if k.kok_karma == kok_karma && k.ek_say == ek_u16 && k.tur == tur_u8 {
                    return (
                        k.kesilen,
                        u64::from(k.derin_tur),
                        u64::from(k.kesilen_say),
                        u64::from(k.kesilen_sinif),
                        k.sozlukte,
                    );
                }
            }
        }
        let maske = sozluk_kok_turleri().get(&kok_karma).copied().unwrap_or(0)
            | self
                .ek_sozluk
                .and_then(|ek| ek.get(&kok_karma).copied())
                .unwrap_or(0);
        let sozlukte = (maske & (1u32 << tur)) != 0;
        (EKSIZ, tur, 0, 0, sozlukte)
    }
}

fn soru_eki_mi(kucuk: &str) -> bool {
    matches!(
        kucuk,
        "mı" | "mi"
            | "mu"
            | "mü"
            | "mısın"
            | "misin"
            | "musun"
            | "müsün"
            | "mıyım"
            | "miyim"
            | "muyum"
            | "müyüm"
            | "mıyız"
            | "miyiz"
            | "muyuz"
            | "müyüz"
            | "mısınız"
            | "misiniz"
            | "musunuz"
            | "müsünüz"
            | "mıydı"
            | "miydi"
            | "muydu"
            | "müydü"
            | "mıydım"
            | "miydim"
            | "muydum"
            | "müydüm"
            | "mıydın"
            | "miydin"
            | "muydun"
            | "müydün"
    )
}

fn aday_kisi(a: &Analiz, st: u64) -> u8 {
    for e in a.ekler.iter().rev() {
        match e.kimlik {
            "A1sg" => return 1,
            "A2sg" => return 2,
            "A1pl" => return 4,
            "A2pl" => return 5,
            "A3pl" if st == 5 => return 6,
            "A3sg" => return 3,
            _ => {}
        }
    }
    if st == 5 {
        if a.ekler.is_empty() {
            2 // 2. tekil emir (`gel`, `al`, `bak`)
        } else {
            3 // 3. tekil çekimli fiil (`aldı`, `gitti`, `geliyor`)
        }
    } else {
        0
    }
}

fn aday_baglami_hesapla(c: &Cumle, adaylar: &[Vec<Analiz>]) -> AdayBaglami {
    let n = adaylar.len();
    let mut maske = vec![0u16; n];
    for (j, ad) in adaylar.iter().enumerate() {
        if ad.is_empty() {
            continue;
        }
        let mut m = M_SADECE_FIIL;
        let mut ortak_kisi: Option<u8> = None;
        for a in ad {
            let (_, st, cek) = aday_ozeti(a);
            if st == 5 {
                m |= M_FIIL_VAR;
                if !a.ekler.iter().any(|e| e.kimlik == "Pass") {
                    m |= M_ETKEN_FIIL;
                }
            } else {
                m &= !M_SADECE_FIIL;
                match st {
                    1..=3 => {
                        m |= M_ISIM_VAR;
                        if matches!(cek & 15, 3 | 6) {
                            m |= M_TAMLANAN_VAR;
                        }
                    }
                    6 | 7 | 13 => m |= M_SIFAT_VAR,
                    9 => m |= M_EDAT_VAR,
                    _ => {}
                }
            }
            let k = aday_kisi(a, st);
            if k != 0 {
                ortak_kisi = match ortak_kisi {
                    None => Some(k),
                    Some(mevcut) if mevcut == k => Some(mevcut),
                    Some(_) => Some(255),
                };
            }
        }
        if let Some(k) = ortak_kisi.filter(|&k| k <= 6) {
            m |= u16::from(k) << 4;
        }
        maske[j] = m;
    }
    // Soru eki kişi taşıyorsa (`onaylıyor musun`) solundaki yükleme kişi bilgisini aktar.
    for j in 1..n {
        if soru_eki_mi(&c.kucuk[j]) {
            let sk = (maske[j] >> 4) & 15;
            if sk != 0 && (maske[j - 1] & M_FIIL_VAR) != 0 {
                maske[j - 1] = (maske[j - 1] & !(15 << 4)) | (sk << 4);
            }
        }
    }
    let mut alt_yuklem = vec![c.yuklem; n];
    let mut aktif = c.yuklem;
    for j in (0..n).rev() {
        let w = c.kucuk[j].as_str();
        if matches!(w, "," | ";" | ":") {
            aktif = usize::MAX;
            continue;
        }
        if aktif == usize::MAX
            && c.ham[j].chars().next().is_some_and(char::is_alphanumeric)
            && !soru_eki_mi(w)
            && ((maske[j] & M_FIIL_VAR) != 0 || ((maske[j] >> 4) & 15) != 0)
        {
            aktif = j;
        }
        if aktif != usize::MAX {
            alt_yuklem[j] = aktif;
        }
    }
    AdayBaglami { maske, alt_yuklem }
}

pub fn tur_adi(t: Tur) -> &'static str {
    match t {
        Tur::Isim => "Isim",
        Tur::OzelIsim => "Ozel",
        Tur::Kisaltma => "Kisa",
        Tur::Zamir(_) => "Zamir",
        Tur::Fiil => "Fiil",
        Tur::Sifat => "Sifat",
        Tur::Sayi => "Sayi",
        Tur::Zarf => "Zarf",
        Tur::Edat => "Edat",
        Tur::Soru => "Soru",
        Tur::Baglac => "Baglac",
        Tur::Unlem => "Unlem",
        Tur::Belirleyici => "Bel",
        Tur::Ikileme => "Ik",
    }
}

const CARPAN: u64 = 0x51_7c_c1_b7_27_22_0a_95;
/// Cümle sınırı ve eksiz aday için ayrılmış parça değerleri.
const BAS: u64 = 0x9e37_79b9_7f4a_7c15;
const SON: u64 = 0xc2b3_e1f7_3a5d_9b01;
const EKSIZ: u64 = 0x7a1f_0c35_d2e4_8b63;

#[inline]
pub(crate) fn fx(s: &str) -> u64 {
    let mut x = FxHasher::default();
    x.write(s.as_bytes());
    x.finish()
}

/// Özellik hash'i: etiket numarası ve önceden hesaplanmış parçalar (dize işi yok).
#[inline]
fn h(etiket: u64, parcalar: &[u64]) -> u64 {
    parcalar.iter().fold(etiket.wrapping_mul(CARPAN), |s, p| {
        (s.rotate_left(5) ^ p).wrapping_mul(CARPAN)
    })
}

pub(crate) fn tur_no(t: Tur) -> u64 {
    match t {
        Tur::Isim => 1,
        Tur::OzelIsim => 2,
        Tur::Kisaltma => 3,
        Tur::Zamir(ZamirTur::Kisi) => 4,
        Tur::Fiil => 5,
        Tur::Sifat => 6,
        Tur::Sayi => 7,
        Tur::Zarf => 8,
        Tur::Edat => 9,
        Tur::Soru => 10,
        Tur::Baglac => 11,
        Tur::Unlem => 12,
        Tur::Belirleyici => 13,
        Tur::Ikileme => 14,
        Tur::Zamir(ZamirTur::Isaret) => 15,
        Tur::Zamir(ZamirTur::Donus) => 16,
        Tur::Zamir(ZamirTur::Soru) => 17,
        Tur::Zamir(ZamirTur::Miktar) => 18,
        Tur::Zamir(ZamirTur::Diger) => 19,
    }
}

fn son_ek(a: &Analiz) -> u64 {
    a.ekler.last().map_or(EKSIZ, |e| fx(e.kimlik))
}

fn son_harfler(s: &str, n: usize) -> &str {
    let k = s.char_indices().rev().nth(n - 1).map_or(0, |(i, _)| i);
    &s[k..]
}

/// Bir yüzey biçiminin küçük harfli kelime (`w`) ve son 3 harf (`w3`) karma çiftini döndürür.
#[inline]
pub fn yuzey_w_w3(yuzey: &str) -> (u64, u64) {
    let k = crate::ses::kucult(yuzey);
    (fx(&k), fx(son_harfler(&k, 3)))
}

/// Adayın ek dizisi hash'i, yapım eklerinden sonraki son sözcük türü ve isim çekim (çoğul+iyelik) kodu.
#[inline]
fn aday_ozeti(a: &Analiz) -> (u64, u64, u64) {
    let mut dizi = 0u64;
    let mut st = a.tur;
    let mut cogul = 0u64;
    let mut iyelik = 0u64;
    let mut onceki = "";
    for e in &a.ekler {
        let k = e.kimlik;
        dizi = (dizi.rotate_left(5) ^ fx(k)).wrapping_mul(CARPAN);
        match k {
            "Become" | "Acquire" | "Caus" | "Pass" | "Able" | "Unable" | "EverSince" | "Repeat"
            | "Almost" | "Hastily" | "Stay" | "Start" => {
                st = Tur::Fiil;
                cogul = 0;
                iyelik = 0;
            }
            "Inf1" | "Inf2" | "Inf3" | "ActOf" | "NotState" | "Ness" | "Dim" | "Agt" => {
                st = Tur::Isim;
                cogul = 0;
                iyelik = 0;
            }
            "With" | "Without" | "FitFor" | "JustLike" | "Related" | "PastPart" | "FutPart"
            | "NarrPart" | "AorPart" | "PresPart" | "FeelLike" => {
                st = Tur::Sifat;
                cogul = 0;
                iyelik = 0;
            }
            "Rel" => {
                st = if onceki == "Gen" && !matches!(a.tur, Tur::Zamir(_)) {
                    Tur::Zamir(ZamirTur::Diger)
                } else {
                    Tur::Sifat
                };
                cogul = 0;
                iyelik = 0;
            }
            "Ly"
            | "While"
            | "When"
            | "SinceDoingSo"
            | "ByDoingSo"
            | "Adamantly"
            | "AfterDoingSo"
            | "WithoutBeingAbleToHaveDoneSo"
            | "AsLongAs"
            | "WithoutHavingDoneSo" => {
                st = Tur::Zarf;
                cogul = 0;
                iyelik = 0;
            }
            "AsIf" => {
                if st != Tur::Sifat {
                    st = Tur::Zarf;
                }
                cogul = 0;
                iyelik = 0;
            }
            "A3pl" if st != Tur::Fiil => {
                if matches!(st, Tur::Sifat | Tur::Sayi | Tur::Edat) {
                    st = Tur::Isim;
                }
                cogul = 1;
            }
            "P1sg" => iyelik = 1,
            "P2sg" => iyelik = 2,
            "P3sg" => iyelik = 3,
            "P1pl" => iyelik = 4,
            "P2pl" => iyelik = 5,
            "P3pl" => iyelik = 6,
            "Acc" | "Dat" | "Loc" | "Abl" | "Gen" | "Ins" | "Equ" => {
                if matches!(st, Tur::Sifat | Tur::Sayi | Tur::Edat) {
                    st = Tur::Isim;
                }
            }
            _ => {}
        }
        onceki = k;
    }
    (dizi, tur_no(st), (cogul << 4) | iyelik)
}

/// Kök ve lemma modellerinin ortak temel özellikleri (`baglam` hücresinden bağımsız).
fn ozellikler_temel(
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) -> (u64, u64, u64, u64) {
    ozellikler_temel_seviye(5, c, i, a, onceki, f)
}

fn ozellikler_temel_seviye(
    seviye: u8,
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) -> (u64, u64, u64, u64) {
    f.clear();
    let [w, _, w3, _] = c.parca[i];
    let t = tur_no(a.tur);
    let r = fx(&a.kok);
    let son = son_ek(a);
    let (dizi, st, cek) = aday_ozeti(a);
    let ilk = u64::from(i == 0);
    let buyuk = u64::from(c.buyuk[i]);
    let ek_say = a.ekler.len().min(6) as u64;
    f.extend([
        h(1, &[t]),
        h(2, &[r]),
        h(3, &[r, t]),
        h(4, &[dizi]),
        h(5, &[t, dizi]),
        h(6, &[son]),
        h(7, &[t, son]),
        h(8, &[t, ek_say]),
        h(9, &[w, r]),
        h(10, &[w, r, t]),
        h(11, &[w, t, st]),
        h(12, &[buyuk, ilk, t]),
        h(13, &[w3, t, son]),
    ]);
    if seviye >= 2 {
        let (p, p2) = i
            .checked_sub(1)
            .map_or((BAS, BAS), |j| (c.parca[j][0], c.parca[j][1]));
        let (n, n3) = c.parca.get(i + 1).map_or((SON, SON), |x| (x[0], x[2]));
        f.extend([
            h(14, &[p, t]),
            h(15, &[p, r]),
            h(16, &[p2, t, son]),
            h(17, &[n, t]),
            h(18, &[n3, t, son]),
        ]);
    }
    if seviye >= 3 {
        let (pt, pson, pr) =
            onceki.map_or((BAS, BAS, BAS), |o| (tur_no(o.tur), son_ek(o), fx(&o.kok)));
        f.extend([h(19, &[pt, t]), h(20, &[pt, pson, t, son]), h(21, &[pr, r])]);
    }
    (son, dizi, st, cek)
}

/// `i`. kelimenin `a` adayının özellikleri; `onceki` soldaki seçilmiş çözümleme.
pub fn ozellikler(c: &Cumle, i: usize, a: &Analiz, onceki: Option<&Analiz>, f: &mut Vec<u64>) {
    ozellikler_seviye(5, c, i, a, onceki, f);
}

/// Özellik grubu ablasyonu için kademeli özellik çıkarımı (`seviye` 1..=5).
#[cfg(feature = "train-hooks")]
#[doc(hidden)]
pub fn ozellikler_ablasyon(
    seviye: u8,
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) {
    ozellikler_seviye(seviye, c, i, a, onceki, f);
}

#[inline(always)]
fn ozellikler_seviye(
    seviye: u8,
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) {
    let (son, _, st, cek) = ozellikler_temel_seviye(seviye, c, i, a, onceki, f);
    let ilk = u64::from(i == 0);
    let buyuk = u64::from(c.buyuk[i]);
    f.extend([h(51, &[st, cek, son]), h(52, &[buyuk, ilk, st, cek, son])]);
    if seviye < 2 {
        return;
    }
    let p2 = i.checked_sub(1).map_or(BAS, |j| c.parca[j][1]);
    let n2 = c.parca.get(i + 1).map_or(SON, |x| x[1]);
    f.extend([h(55, &[p2, st, cek, son]), h(56, &[n2, st, cek, son])]);
    if seviye < 3 {
        return;
    }
    let (pst, pson, pcek) = onceki.map_or((BAS, BAS, BAS), |o| {
        let (_, ost, ocek) = aday_ozeti(o);
        (ost, son_ek(o), ocek)
    });
    let onceki_tamlayan = onceki.map_or(0u64, |o| {
        let (_, ost, ocek) = aday_ozeti(o);
        let son_k = o.ekler.last().map_or("", |e| e.kimlik);
        if son_k == "Gen" && !matches!(o.kok.as_str(), "ben" | "sen" | "biz" | "siz") {
            2
        } else if matches!(o.tur, Tur::Isim | Tur::OzelIsim | Tur::Kisaltma)
            && matches!(ost, 1..=3)
            && !matches!(ocek & 15, 1 | 2 | 4 | 5)
            && !matches!(son_k, "Acc" | "Dat" | "Loc" | "Abl" | "Gen" | "Ins" | "Equ")
        {
            1
        } else {
            0
        }
    });
    f.extend([
        h(53, &[onceki_tamlayan, st, cek, son]),
        h(57, &[pst, pson, pcek, st, cek, son]),
        h(90, &[pst, st]),
        h(91, &[pson, st]),
        h(92, &[pst, cek, son]),
        h(93, &[pson, cek]),
    ]);
    if seviye < 4 {
        return;
    }
    let (sonraki_fiil, sag_ipucu, yuklem_mi, ykisi, yetken) = if let Some(bg) = c.baglam.get() {
        let (sf, si) = bg.maske.get(i + 1).map_or((0u64, 0u64), |&m| {
            let f_durum = if (m & M_SADECE_FIIL) != 0 && (m & M_ETKEN_FIIL) != 0 {
                2
            } else if (m & M_FIIL_VAR) != 0 {
                1
            } else {
                0
            };
            (f_durum, u64::from((m >> 9) & 15))
        });
        let ky = bg.alt_yuklem[i];
        let ymi = u64::from(i == ky || i == c.yuklem);
        let (yk, ye) = if ky < bg.maske.len() && ky != i {
            let ym = bg.maske[ky];
            (
                u64::from((ym >> 4) & 15),
                u64::from((ym & M_ETKEN_FIIL) != 0),
            )
        } else {
            (0, 0)
        };
        (sf, si, ymi, yk, ye)
    } else {
        (0, 0, u64::from(i == c.yuklem), 0, 0)
    };
    let son_yapim = a
        .ekler
        .iter()
        .rev()
        .find(|e| crate::morfotaktik::turetme_eki(e.kimlik))
        .map_or(EKSIZ, |e| fx(e.kimlik));
    f.extend([
        h(54, &[sonraki_fiil, onceki_tamlayan, st, cek, son]),
        h(58, &[yuklem_mi, st, son]),
        h(59, &[ykisi, yetken, onceki_tamlayan, cek, son]),
        h(68, &[sag_ipucu, st, cek, son]),
        h(69, &[sag_ipucu, tur_no(a.tur), son_yapim]),
    ]);
    if seviye < 5 {
        return;
    }
    let zb = c.zamir[i];
    let (tam, oz) = (u64::from(zb >> 4), u64::from(zb & 15));
    let (cogul, iyelik) = (cek >> 4, cek & 15);
    if iyelik != 0 {
        f.push(h(94, &[tam, oz, ykisi, onceki_tamlayan, iyelik]));
        if tam != 0 {
            f.push(h(63, &[tam, iyelik]));
            f.push(h(64, &[tam, cogul, iyelik]));
        }
        if oz != 0 {
            f.push(h(65, &[oz, onceki_tamlayan, iyelik]));
            f.push(h(66, &[oz, ykisi, onceki_tamlayan, iyelik]));
        }
        if ykisi != 0 {
            f.push(h(67, &[ykisi, onceki_tamlayan, iyelik]));
        }
    }
}

/// Lemma adayının türü: sözlükteki eksiz kelime, en derin kök, sözlükleşmiş ya da üretken türev.
fn aday_turu(duz: &str, a: &Analiz, sozlukte_bu_tur: bool) -> u64 {
    if a.kok == duz {
        if !a.ekler.is_empty() {
            2
        } else if sozlukte_bu_tur {
            1
        } else {
            5
        }
    } else if a
        .kok
        .chars()
        .eq(a.lemma.chars().map(crate::ses::sapkasiz_harf))
    {
        3
    } else if sozlukte_bu_tur {
        6
    } else {
        4
    }
}

/// Lemma kesim noktası için ek sınıfı bit maskesi.
#[inline]
fn ek_sinifi(kimlik: &str) -> u8 {
    match kimlik {
        "Become" | "Acquire" => 1 << 0,
        "Caus" => 1 << 1,
        "Pass" => 1 << 2,
        "Ness" | "Dim" | "With" | "Without" | "Rel" | "Related" | "FitFor" | "JustLike" | "Agt"
        | "Ly" | "AsIf" => 1 << 3,
        "Inf1"
        | "Inf2"
        | "Inf3"
        | "ActOf"
        | "NotState"
        | "PastPart"
        | "FutPart"
        | "NarrPart"
        | "PresPart"
        | "AorPart"
        | "FeelLike"
        | "ByDoingSo"
        | "AfterDoingSo"
        | "When"
        | "While"
        | "SinceDoingSo"
        | "WithoutHavingDoneSo"
        | "WithoutBeingAbleToHaveDoneSo"
        | "AsLongAs"
        | "Adamantly" => 1 << 4,
        "Ord" | "Dist" => 1 << 5,
        "Able" | "Unable" | "Neg" | "EverSince" | "Repeat" | "Almost" | "Hastily" | "Stay"
        | "Start" => 1 << 6,
        _ => 1 << 7,
    }
}

/// Hal ekinin bit sırası (`1..=7`); hal eki değilse `0`.
#[inline]
fn hal_kodu(kimlik: &str) -> u64 {
    match kimlik {
        "Dat" => 1,
        "Abl" => 2,
        "Ins" => 3,
        "Gen" => 4,
        "Loc" => 5,
        "Acc" => 6,
        "Equ" => 7,
        _ => 0,
    }
}

/// Fiilimsi ekinin sınıfı: `1` `-mAk`, `2` `-mA`, `3` diğer isim-fiiller, `4` sıfat-fiil, `5` zarf-fiil.
#[inline]
fn fiilimsi_sinifi(kimlik: &str) -> u64 {
    match kimlik {
        "Inf1" => 1,
        "Inf2" => 2,
        "Inf3" | "ActOf" | "NotState" => 3,
        "PastPart" | "FutPart" | "NarrPart" | "PresPart" | "AorPart" | "FeelLike" => 4,
        "ByDoingSo"
        | "AfterDoingSo"
        | "When"
        | "While"
        | "SinceDoingSo"
        | "WithoutHavingDoneSo"
        | "WithoutBeingAbleToHaveDoneSo"
        | "AsLongAs"
        | "Adamantly" => 5,
        _ => 0,
    }
}

/// Analizden kök türü, `son_tur()`, UD etkin tür, son yapım eki, fiilimsi sınıfı ve çekim özeti çıkarır.
#[inline]
fn upos_analiz_ozeti(a: &Analiz) -> (u64, u64, u64, u64, u64, u64) {
    let kt = tur_no(a.tur);
    let kst = tur_no(a.son_tur());
    let mut son_yapim = EKSIZ;
    let mut fiilimsi = 0u64;
    let mut cekim = 0u64;
    let mut guncel_fiil = a.tur == Tur::Fiil;
    for e in &a.ekler {
        let k = e.kimlik;
        if crate::morfotaktik::turetme_eki(k) {
            son_yapim = fx(k);
            fiilimsi = fiilimsi_sinifi(k);
            cekim = 0;
            guncel_fiil = matches!(
                k,
                "Become"
                    | "Acquire"
                    | "Caus"
                    | "Pass"
                    | "Able"
                    | "Unable"
                    | "EverSince"
                    | "Repeat"
                    | "Almost"
                    | "Hastily"
                    | "Stay"
                    | "Start"
            );
        } else {
            match k {
                "A3pl" if !guncel_fiil => cekim |= 1,
                "P1sg" | "P2sg" | "P3sg" | "P1pl" | "P2pl" | "P3pl" => cekim |= 2,
                "Acc" | "Dat" | "Loc" | "Abl" | "Gen" | "Ins" | "Equ" => cekim |= 4,
                "Cop" => cekim |= 8,
                "Past" | "Narr" | "Cond" if !guncel_fiil => cekim |= 8,
                _ => {}
            }
        }
    }
    let udt = if fiilimsi != 0 {
        tur_no(Tur::Fiil)
    } else if kst == tur_no(Tur::Sifat) && (cekim & 7) != 0 {
        tur_no(Tur::Isim)
    } else {
        kst
    };
    (kt, kst, udt, son_yapim, fiilimsi, cekim)
}

/// Lemma modeli: kök özellikleri + aday türü, kesim noktası, türemiş tür ve komşu bağlamı.
pub fn ozellikler_lemma(
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) {
    let (son, dizi, _, _) = ozellikler_temel(c, i, a, onceki, f);
    let [w, w2, _, w4] = c.parca[i];
    let t = tur_no(a.tur);
    let st = tur_no(a.son_tur());
    let r = fx(&a.kok);
    let (kesilen, derin_tur, kesilen_say, kesilen_sinif, sozlukte_bu_tur) =
        c.kesim_bul(i, r, a.ekler.len(), t);
    let k = aday_turu(&c.duz[i], a, sozlukte_bu_tur);
    let ilk_ek = a.ekler.first().map_or(EKSIZ, |e| fx(e.kimlik));
    let kalan_sinif = u64::from(a.ekler.iter().fold(0u8, |s, e| s | ek_sinifi(e.kimlik)));
    let rk2 = fx(son_harfler(&a.kok, 2));
    let rk3 = fx(son_harfler(&a.kok, 3));
    let (_, nt_st, nt_tamlanan, nt_edilgen) = c.turler.get(i + 1).map_or((SON, SON, 0, 0), |&x| {
        (x, x & 0xfffff, (x >> 42) & 1, (x >> 40) & 1)
    });
    let (_, pt_st, pt_hal) = i.checked_sub(1).map_or((BAS, BAS, 0), |j| {
        let x = c.turler[j];
        (x, x & 0xfffff, (x >> 43) & 0x7f)
    });
    let bt = c.turler[i] & 0xfffff;
    let pson = onceki.map_or(BAS, son_ek);
    let p = i.checked_sub(1).map_or(BAS, |j| c.parca[j][0]);
    let n = c.parca.get(i + 1).map_or(SON, |x| x[0]);
    let uz = c.kucuk[i]
        .chars()
        .count()
        .saturating_sub(a.kok.chars().count())
        .min(8) as u64;
    f.extend([
        h(31, &[k]),
        h(32, &[k, t]),
        h(33, &[k, son]),
        h(34, &[k, uz]),
        h(35, &[k, r]),
        h(36, &[k, w]),
        h(37, &[k, bt]),
        h(38, &[k, nt_st]),
        h(39, &[k, pt_st]),
        h(40, &[k, pson]),
        h(41, &[k, p]),
        h(42, &[k, n]),
        h(43, &[k, w2]),
        h(44, &[k, w4, t]),
        h(45, &[k, ilk_ek]),
        h(46, &[k, st, ilk_ek]),
        h(47, &[k, rk2, ilk_ek]),
        h(48, &[k, rk3, t]),
        h(49, &[w, t, dizi]),
        h(70, &[k, kesilen]),
        h(71, &[k, kesilen, ilk_ek]),
        h(72, &[k, derin_tur, t, kesilen]),
        h(73, &[k, kesilen_say, t, st]),
        h(74, &[r, kesilen, ilk_ek]),
        h(75, &[r, nt_st]),
        h(76, &[t, nt_st, nt_tamlanan]),
        h(77, &[k, w, nt_edilgen]),
        h(78, &[k, w, pt_hal]),
        h(79, &[k, rk2, kesilen]),
        h(80, &[k, kesilen_sinif, kalan_sinif]),
        h(81, &[t, kesilen_sinif, kalan_sinif]),
        h(82, &[r, n]),
        h(83, &[r, p]),
        h(84, &[k, u64::from(sozlukte_bu_tur), kesilen, ilk_ek]),
    ]);
}

/// UD evrensel sözcük türleri.
pub const UPOS: [&str; 17] = [
    "ADJ", "ADP", "ADV", "AUX", "CCONJ", "DET", "INTJ", "NOUN", "NUM", "PART", "PRON", "PROPN",
    "PUNCT", "SCONJ", "SYM", "VERB", "X",
];

/// Kelimenin biçimi: rakam, noktalama, büyük harf, kesme işareti ve küçük harf.
fn sekil(w: &str) -> u64 {
    let ic = w.trim_start_matches(['"', '\'', '“', '‘', '«', '(', '[']);
    let bak = if ic.chars().any(char::is_alphanumeric) {
        ic
    } else {
        w
    };
    let kesmeli = bak.bytes().any(|b| b == b'\'') || bak.contains('’');
    let mut harfler = bak.chars();
    match harfler.next() {
        Some(c) if c.is_ascii_digit() => {
            if kesmeli {
                6
            } else if bak.ends_with('.') {
                7
            } else {
                1
            }
        }
        Some(c) if !c.is_alphanumeric() => {
            if bak.bytes().any(|b| b.is_ascii_digit()) {
                8
            } else {
                2
            }
        }
        Some(c) if c.is_uppercase() => {
            let tum_buyuk = harfler
                .filter(|x| x.is_alphabetic())
                .all(|x| !x.is_lowercase());
            match (tum_buyuk, kesmeli) {
                (true, false) => 3,
                (true, true) => 9,
                (false, false) => 4,
                (false, true) => 10,
            }
        }
        _ => {
            if kesmeli {
                11
            } else {
                5
            }
        }
    }
}

/// UPOS etiketleyici özellikleri (etiketten bağımsız; `upos_anahtar` etiketle birleştirir).
/// `kok`: kök modelinin seçtiği çözümleme; `t1`, `t2`: soldaki iki etiket.
pub fn upos_ozellikleri(
    c: &Cumle,
    i: usize,
    kok: Option<&Analiz>,
    t1: u64,
    t2: u64,
    f: &mut Vec<u64>,
) {
    f.clear();
    let [w, w2, w3, w4] = c.parca[i];
    let bi = sekil(c.ham[i]);
    let ham_m = c.turler[i];
    let m_st = ham_m & 0xfffff;
    let m_ud = (ham_m >> 20) & 0xfffff;
    let m_sozluk = (ham_m >> 41) & 1;
    let m_ozel = (ham_m >> 50) & 1;
    let ilk = u64::from(i == 0);
    let (p, p3, pm_st, pm_ud, pm_hal) = i.checked_sub(1).map_or((BAS, BAS, BAS, BAS, 0), |j| {
        let x = c.turler[j];
        (
            c.parca[j][0],
            c.parca[j][2],
            x & 0xfffff,
            (x >> 20) & 0xfffff,
            (x >> 43) & 0x7f,
        )
    });
    let (n, n3, nbi, nm_st, nm_ud, nm_tamlanan, nm_edilgen) =
        c.parca
            .get(i + 1)
            .map_or((SON, SON, SON, SON, SON, 0, 0), |x| {
                let y = c.turler[i + 1];
                (
                    x[0],
                    x[2],
                    sekil(c.ham[i + 1]),
                    y & 0xfffff,
                    (y >> 20) & 0xfffff,
                    (y >> 42) & 1,
                    (y >> 40) & 1,
                )
            });
    let (kt, kst, udt, son_yapim, fiilimsi, cekim, kson, kr, kd, ks) =
        kok.map_or((0, 0, 0, 0, 0, 0, 0, 0, 0, 7), |a| {
            let (d, _, _) = aday_ozeti(a);
            let (kt, kst, udt, sy, fl, ck) = upos_analiz_ozeti(a);
            (
                kt,
                kst,
                udt,
                sy,
                fl,
                ck,
                son_ek(a),
                fx(&a.kok),
                d,
                a.ekler.len().min(6) as u64,
            )
        });
    let uz = c.kucuk[i].chars().count().min(12) as u64;
    f.extend([
        h(100, &[]),
        h(101, &[w]),
        h(102, &[w2]),
        h(103, &[w3]),
        h(104, &[w4]),
        h(105, &[bi]),
        h(106, &[bi, ilk]),
        h(107, &[uz]),
        h(108, &[m_st]),
        h(109, &[kt]),
        h(110, &[kson]),
        h(111, &[kr]),
        h(112, &[kd]),
        h(113, &[ks, kst]),
        h(114, &[kt, kst, son_yapim]),
        h(115, &[m_st, kson]),
        h(116, &[m_st, w3]),
        h(117, &[p]),
        h(118, &[p3]),
        h(119, &[pm_st]),
        h(120, &[n]),
        h(121, &[n3]),
        h(122, &[nm_st]),
        h(123, &[t1]),
        h(124, &[t1, t2]),
        h(125, &[t1, w]),
        h(126, &[t1, w3]),
        h(127, &[t1, m_st]),
        h(128, &[t1, kson]),
        h(129, &[m_st, nm_st]),
        h(130, &[w, n]),
        h(131, &[p, w]),
        h(132, &[kst]),
        h(133, &[kst, kson]),
        h(134, &[t1, kst]),
        h(135, &[kst, nm_st]),
        h(136, &[kst, w3]),
        h(137, &[kst, pm_st]),
        h(138, &[bi, ilk, kt, kst]),
        h(139, &[m_ud]),
        h(140, &[udt]),
        h(141, &[udt, son_yapim, cekim]),
        h(142, &[udt, m_sozluk, son_yapim]),
        h(143, &[fiilimsi, m_sozluk, cekim]),
        h(144, &[kst, cekim, kson]),
        h(145, &[t1, udt]),
        h(146, &[udt, nm_ud]),
        h(147, &[pm_ud, udt]),
        h(148, &[fiilimsi, kson, nm_ud]),
        h(149, &[t1, t2, udt]),
        h(150, &[kst, pm_hal]),
        h(151, &[udt, nm_st, nm_tamlanan]),
        h(152, &[bi, ilk, udt, m_sozluk]),
        h(153, &[bi, ilk, m_ozel, m_st]),
        h(154, &[m_ozel, kson]),
        h(155, &[udt, nm_edilgen]),
        h(156, &[kt, kson]),
        h(157, &[t1, bi, ilk]),
        h(158, &[bi, ilk, nbi]),
        h(159, &[kr, kst, son_yapim, cekim]),
    ]);
    if fiilimsi == 0 {
        f.extend([
            h(160, &[w, nm_ud]),
            h(161, &[w, pm_ud]),
            h(162, &[w, pm_hal]),
            h(163, &[w, nm_edilgen]),
        ]);
    }
}

/// Özellik + etiket → ağırlık anahtarı: alt 5 bit etiket, üst bitler özellik.
#[inline]
pub fn upos_anahtar(f: u64, etiket: usize) -> u64 {
    (f & !31) | etiket as u64
}

/// UPOS modeli: özellik başına (etiket, ağırlık) listesi; her özellik tek aramayla okunur.
#[derive(Default)]
pub struct UposModel(HizliMap<u64, Vec<(u8, f32)>>);

impl UposModel {
    pub fn modelden(m: &Model) -> Self {
        let mut v = HizliMap::<u64, Vec<(u8, f32)>>::default();
        v.reserve(m.agirlik.len() / 2);
        for (&k, &w) in &m.agirlik {
            v.entry(k & !31).or_default().push(((k & 31) as u8, w));
        }
        UposModel(v)
    }

    /// Soldan sağa UPOS seçimi; `kok` kök modelinin seçimleri, `c.turler` hazır olmalı.
    pub fn sec(&self, c: &Cumle, kok: &[Option<Analiz>]) -> Vec<usize> {
        let (mut t1, mut t2) = (BAS, BAS);
        let mut f = Vec::new();
        let mut v = Vec::with_capacity(kok.len());
        for (i, a) in kok.iter().enumerate() {
            upos_ozellikleri(c, i, a.as_ref(), t1, t2, &mut f);
            let mut s = [0f32; UPOS.len()];
            for k in &f {
                for &(y, w) in self.0.get(&(k & !31)).map_or(&[][..], Vec::as_slice) {
                    s[y as usize] += w;
                }
            }
            let en = (0..UPOS.len()).fold(0, |e, y| if s[y] > s[e] { y } else { e });
            v.push(en);
            (t1, t2) = (en as u64 + 1, t1);
        }
        v
    }
}

/// Ortalamalı perceptron eğiticisi: w ağırlık, u adım ağırlıklı toplam; ortalama = w - u / c.
#[cfg(feature = "train-hooks")]
#[derive(Default)]
pub struct Egitici {
    pub w: HizliMap<u64, f32>,
    pub u: HizliMap<u64, f32>,
    pub c: f32,
}

#[cfg(feature = "train-hooks")]
impl Egitici {
    pub fn guncelle(&mut self, f: impl IntoIterator<Item = u64>, d: f32) {
        for k in f {
            *self.w.entry(k).or_default() += d;
            *self.u.entry(k).or_default() += self.c * d;
        }
    }

    pub fn model(&self) -> Model {
        let mut m = Model::default();
        for (k, w) in &self.w {
            let a = w - self.u[k] / self.c.max(1.0);
            if a != 0.0 {
                m.agirlik.insert(*k, a);
            }
        }
        m
    }
}

/// Özellik çıkarıcı imzası.
pub type OzellikFn = fn(&Cumle, usize, &Analiz, Option<&Analiz>, &mut Vec<u64>);

/// Seçim modelinde bir adayın hem tekli hem geçiş puanlamasında kullanılan önceden hesaplanmış özeti.
#[derive(Clone, Copy)]
struct SecimAdayOzeti {
    t: u64,
    r: u64,
    son: u64,
    dizi: u64,
    st: u64,
    cek: u64,
    ek_say: u64,
    son_yapim: u64,
    tamlayan: u64,
}

impl SecimAdayOzeti {
    #[inline]
    fn cikar(a: &Analiz) -> Self {
        let t = tur_no(a.tur);
        let r = fx(&a.kok);
        let son = son_ek(a);
        let (dizi, st, cek) = aday_ozeti(a);
        let ek_say = a.ekler.len().min(6) as u64;
        let son_yapim = a
            .ekler
            .iter()
            .rev()
            .find(|e| crate::morfotaktik::turetme_eki(e.kimlik))
            .map_or(EKSIZ, |e| fx(e.kimlik));
        let son_k = a.ekler.last().map_or("", |e| e.kimlik);
        let tamlayan = if son_k == "Gen" && !matches!(a.kok.as_str(), "ben" | "sen" | "biz" | "siz")
        {
            2
        } else if matches!(a.tur, Tur::Isim | Tur::OzelIsim | Tur::Kisaltma)
            && matches!(st, 1..=3)
            && !matches!(cek & 15, 1 | 2 | 4 | 5)
            && !matches!(son_k, "Acc" | "Dat" | "Loc" | "Abl" | "Gen" | "Ins" | "Equ")
        {
            1
        } else {
            0
        };
        SecimAdayOzeti {
            t,
            r,
            son,
            dizi,
            st,
            cek,
            ek_say,
            son_yapim,
            tamlayan,
        }
    }
}

/// Konum `i` için adaya veya önceki kelimeye bağlı olmayan cümle içi bağlam sabitleri.
#[derive(Clone, Copy)]
struct KonumBaglami {
    w: u64,
    w3: u64,
    ilk: u64,
    buyuk: u64,
    p: u64,
    p2: u64,
    n: u64,
    n2: u64,
    n3: u64,
    tam: u64,
    oz: u64,
    sonraki_fiil: u64,
    sag_ipucu: u64,
    yuklem_mi: u64,
    ykisi: u64,
    yetken: u64,
}

impl KonumBaglami {
    #[inline]
    fn cikar(c: &Cumle, i: usize) -> Self {
        let [w, _, w3, _] = c.parca[i];
        let ilk = u64::from(i == 0);
        let buyuk = u64::from(c.buyuk[i]);
        let (p, p2) = i
            .checked_sub(1)
            .map_or((BAS, BAS), |j| (c.parca[j][0], c.parca[j][1]));
        let (n, n2, n3) = c
            .parca
            .get(i + 1)
            .map_or((SON, SON, SON), |x| (x[0], x[1], x[2]));
        let zb = c.zamir[i];
        let (tam, oz) = (u64::from(zb >> 4), u64::from(zb & 15));
        let (sonraki_fiil, sag_ipucu, yuklem_mi, ykisi, yetken) = if let Some(bg) = c.baglam.get() {
            let (sf, si) = bg.maske.get(i + 1).map_or((0u64, 0u64), |&m| {
                let f_durum = if (m & M_SADECE_FIIL) != 0 && (m & M_ETKEN_FIIL) != 0 {
                    2
                } else if (m & M_FIIL_VAR) != 0 {
                    1
                } else {
                    0
                };
                (f_durum, u64::from((m >> 9) & 15))
            });
            let ky = bg.alt_yuklem[i];
            let ymi = u64::from(i == ky || i == c.yuklem);
            let (yk, ye) = if ky < bg.maske.len() && ky != i {
                let ym = bg.maske[ky];
                (
                    u64::from((ym >> 4) & 15),
                    u64::from((ym & M_ETKEN_FIIL) != 0),
                )
            } else {
                (0, 0)
            };
            (sf, si, ymi, yk, ye)
        } else {
            (0, 0, u64::from(i == c.yuklem), 0, 0)
        };
        KonumBaglami {
            w,
            w3,
            ilk,
            buyuk,
            p,
            p2,
            n,
            n2,
            n3,
            tam,
            oz,
            sonraki_fiil,
            sag_ipucu,
            yuklem_mi,
            ykisi,
            yetken,
        }
    }
}

impl Model {
    #[inline]
    fn agirlik_oku(&self, anahtar: u64) -> f32 {
        self.agirlik.get(&anahtar).copied().unwrap_or(0.0)
    }

    pub fn skor(&self, f: &[u64]) -> f32 {
        f.iter().map(|&k| self.agirlik_oku(k)).sum()
    }

    /// Önceki kelimeden bağımsız (tekli) `ozellikler` puanı.
    #[inline]
    fn tekli_skor(&self, kb: &KonumBaglami, w: u64, w3: u64, a: &SecimAdayOzeti) -> f32 {
        let (t, r, son, dizi, st, cek) = (a.t, a.r, a.son, a.dizi, a.st, a.cek);
        let mut s = self.agirlik_oku(h(1, &[t]))
            + self.agirlik_oku(h(2, &[r]))
            + self.agirlik_oku(h(3, &[r, t]))
            + self.agirlik_oku(h(4, &[dizi]))
            + self.agirlik_oku(h(5, &[t, dizi]))
            + self.agirlik_oku(h(6, &[son]))
            + self.agirlik_oku(h(7, &[t, son]))
            + self.agirlik_oku(h(8, &[t, a.ek_say]))
            + self.agirlik_oku(h(9, &[w, r]))
            + self.agirlik_oku(h(10, &[w, r, t]))
            + self.agirlik_oku(h(11, &[w, t, st]))
            + self.agirlik_oku(h(12, &[kb.buyuk, kb.ilk, t]))
            + self.agirlik_oku(h(13, &[w3, t, son]))
            + self.agirlik_oku(h(14, &[kb.p, t]))
            + self.agirlik_oku(h(15, &[kb.p, r]))
            + self.agirlik_oku(h(16, &[kb.p2, t, son]))
            + self.agirlik_oku(h(17, &[kb.n, t]))
            + self.agirlik_oku(h(18, &[kb.n3, t, son]))
            + self.agirlik_oku(h(51, &[st, cek, son]))
            + self.agirlik_oku(h(52, &[kb.buyuk, kb.ilk, st, cek, son]))
            + self.agirlik_oku(h(55, &[kb.p2, st, cek, son]))
            + self.agirlik_oku(h(56, &[kb.n2, st, cek, son]))
            + self.agirlik_oku(h(58, &[kb.yuklem_mi, st, son]))
            + self.agirlik_oku(h(68, &[kb.sag_ipucu, st, cek, son]))
            + self.agirlik_oku(h(69, &[kb.sag_ipucu, t, a.son_yapim]));
        let (cogul, iyelik) = (cek >> 4, cek & 15);
        if iyelik != 0 && kb.tam != 0 {
            s += self.agirlik_oku(h(63, &[kb.tam, iyelik]))
                + self.agirlik_oku(h(64, &[kb.tam, cogul, iyelik]));
        }
        s
    }

    /// Yalnız önceki adaya (`onceki`) bağlı `ozellikler` geçiş puanı.
    #[inline]
    fn gecis_skor(
        &self,
        kb: &KonumBaglami,
        a: &SecimAdayOzeti,
        onceki: Option<&SecimAdayOzeti>,
    ) -> f32 {
        let (pt, pson, pr, pst, pcek, ptam) = onceki.map_or((BAS, BAS, BAS, BAS, BAS, 0), |o| {
            (o.t, o.son, o.r, o.st, o.cek, o.tamlayan)
        });
        let (t, r, son, st, cek) = (a.t, a.r, a.son, a.st, a.cek);
        let mut s = self.agirlik_oku(h(19, &[pt, t]))
            + self.agirlik_oku(h(20, &[pt, pson, t, son]))
            + self.agirlik_oku(h(21, &[pr, r]))
            + self.agirlik_oku(h(53, &[ptam, st, cek, son]))
            + self.agirlik_oku(h(54, &[kb.sonraki_fiil, ptam, st, cek, son]))
            + self.agirlik_oku(h(57, &[pst, pson, pcek, st, cek, son]))
            + self.agirlik_oku(h(59, &[kb.ykisi, kb.yetken, ptam, cek, son]))
            + self.agirlik_oku(h(90, &[pst, st]))
            + self.agirlik_oku(h(91, &[pson, st]))
            + self.agirlik_oku(h(92, &[pst, cek, son]))
            + self.agirlik_oku(h(93, &[pson, cek]));
        let iyelik = cek & 15;
        if iyelik != 0 {
            s += self.agirlik_oku(h(94, &[kb.tam, kb.oz, kb.ykisi, ptam, iyelik]));
            if kb.oz != 0 {
                s += self.agirlik_oku(h(65, &[kb.oz, ptam, iyelik]))
                    + self.agirlik_oku(h(66, &[kb.oz, kb.ykisi, ptam, iyelik]));
            }
            if kb.ykisi != 0 {
                s += self.agirlik_oku(h(67, &[kb.ykisi, ptam, iyelik]));
            }
        }
        s
    }

    /// Her kelime için seçilen adayın sırası (Exact Viterbi dizi çözümlemesi; adayı yoksa `None`).
    pub fn sec(&self, c: &Cumle, adaylar: &[Vec<Analiz>]) -> Vec<Option<usize>> {
        self.sec_viterbi(c, adaylar)
    }

    /// `ozellikler` için tekli/geçiş ayrışımlı hızlı Exact Viterbi dizi çözümlemesi.
    pub fn sec_viterbi(&self, c: &Cumle, adaylar: &[Vec<Analiz>]) -> Vec<Option<usize>> {
        self.sec_viterbi_ic(c, adaylar, None, None)
    }

    /// Aday başına onarılmış Türkçe yüzey (`w`, `w3`) ve isteğe bağlı ek puan önyargısıyla
    /// Exact Viterbi dizi çözümlemesi (`cumle_esnek` / `cumle_tam_esnek` için).
    pub fn sec_aday_yuzeyli(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analiz>],
        aday_w_w3: &[Vec<(u64, u64)>],
        aday_ek_puan: Option<&[Vec<f32>]>,
    ) -> Vec<Option<usize>> {
        self.sec_viterbi_ic(c, adaylar, Some(aday_w_w3), aday_ek_puan)
    }

    fn sec_viterbi_ic(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analiz>],
        aday_w_w3: Option<&[Vec<(u64, u64)>]>,
        aday_ek_puan: Option<&[Vec<f32>]>,
    ) -> Vec<Option<usize>> {
        let n = adaylar.len();
        if n == 0 {
            return Vec::new();
        }
        if !adaylar.iter().any(|a| a.len() > 1) {
            return adaylar
                .iter()
                .map(|a| (!a.is_empty()).then_some(0))
                .collect();
        }
        c.baglam_kur(adaylar);

        let mut secim = vec![None; n];
        let mut geri_iz: Vec<Vec<usize>> = Vec::with_capacity(n);
        let mut dp_onceki: Vec<f32> = Vec::new();
        let mut dp_simdi: Vec<f32> = Vec::new();
        let mut oz_onceki: Vec<SecimAdayOzeti> = Vec::new();
        let mut oz_simdi: Vec<SecimAdayOzeti> = Vec::new();
        let mut zincir_bas: Option<usize> = None;

        let geri_coz = |bitis: usize,
                        bas: usize,
                        dp: &[f32],
                        izler: &[Vec<usize>],
                        cikti: &mut [Option<usize>]| {
            let mut en_k = 0usize;
            let mut en_s = dp[0];
            for (k, &s) in dp.iter().enumerate().skip(1) {
                if s > en_s {
                    en_s = s;
                    en_k = k;
                }
            }
            let mut k = en_k;
            for j in (bas..bitis).rev() {
                cikti[j] = Some(k);
                if j > bas {
                    k = izler[j][k];
                }
            }
        };

        for (i, aday) in adaylar.iter().enumerate() {
            let k_say = aday.len();
            if k_say == 0 {
                if let Some(bas) = zincir_bas.take() {
                    geri_coz(i, bas, &dp_onceki, &geri_iz, &mut secim);
                }
                dp_onceki.clear();
                oz_onceki.clear();
                geri_iz.push(Vec::new());
                continue;
            }

            let m = dp_onceki.len();
            if zincir_bas.is_none() {
                zincir_bas = Some(i);
            }

            // Darboğaz: önceki konum en fazla 1 adaylı ve bu konum 1 adaylıysa dallanma yok;
            // yalnız sonraki konum çok adaylıysa bu tek adayın özeti gerekecek.
            if m <= 1 && k_say == 1 {
                geri_iz.push(vec![0]);
                dp_onceki.clear();
                dp_onceki.push(0.0);
                oz_onceki.clear();
                if adaylar.get(i + 1).is_some_and(|sonraki| sonraki.len() > 1) {
                    oz_onceki.push(SecimAdayOzeti::cikar(&aday[0]));
                }
                continue;
            }

            let kb = KonumBaglami::cikar(c, i);
            let w_satir = aday_w_w3.and_then(|t| t.get(i)).map(Vec::as_slice);
            let ek_satir = aday_ek_puan.and_then(|t| t.get(i)).map(Vec::as_slice);
            let aday_w = |j: usize| -> (u64, u64) {
                w_satir
                    .and_then(|v| v.get(j))
                    .copied()
                    .unwrap_or((kb.w, kb.w3))
            };
            let aday_ek =
                |j: usize| -> f32 { ek_satir.and_then(|v| v.get(j)).copied().unwrap_or(0.0) };

            oz_simdi.clear();
            oz_simdi.extend(aday.iter().map(SecimAdayOzeti::cikar));
            dp_simdi.clear();
            dp_simdi.reserve(k_say);

            if m == 0 {
                geri_iz.push(vec![0; k_say]);
                for (j, a_oz) in oz_simdi.iter().enumerate() {
                    let (w, w3) = aday_w(j);
                    dp_simdi.push(
                        self.tekli_skor(&kb, w, w3, a_oz)
                            + aday_ek(j)
                            + self.gecis_skor(&kb, a_oz, None),
                    );
                }
            } else if m == 1 {
                if oz_onceki.is_empty() {
                    oz_onceki.push(SecimAdayOzeti::cikar(&adaylar[i - 1][0]));
                }
                let p_oz = &oz_onceki[0];
                let taban = dp_onceki[0];
                geri_iz.push(vec![0; k_say]);
                for (j, a_oz) in oz_simdi.iter().enumerate() {
                    let (w, w3) = aday_w(j);
                    dp_simdi.push(
                        taban
                            + self.tekli_skor(&kb, w, w3, a_oz)
                            + aday_ek(j)
                            + self.gecis_skor(&kb, a_oz, Some(p_oz)),
                    );
                }
            } else if k_say == 1 {
                let a_oz = &oz_simdi[0];
                let mut en_p = 0usize;
                let mut en_s = f32::NEG_INFINITY;
                for (p, &p_skor) in dp_onceki.iter().enumerate() {
                    let s = p_skor + self.gecis_skor(&kb, a_oz, Some(&oz_onceki[p]));
                    if s > en_s {
                        en_s = s;
                        en_p = p;
                    }
                }
                geri_iz.push(vec![en_p]);
                // Tek düğüm darboğazından sonra göreli fark sıfırlanır.
                dp_simdi.push(0.0);
            } else {
                let mut iz = Vec::with_capacity(k_say);
                for (j, a_oz) in oz_simdi.iter().enumerate() {
                    let (w, w3) = aday_w(j);
                    let tekli = self.tekli_skor(&kb, w, w3, a_oz) + aday_ek(j);
                    let mut en_p = 0usize;
                    let mut en_s = f32::NEG_INFINITY;
                    for (p, &p_skor) in dp_onceki.iter().enumerate() {
                        let s = p_skor + self.gecis_skor(&kb, a_oz, Some(&oz_onceki[p]));
                        if s > en_s {
                            en_s = s;
                            en_p = p;
                        }
                    }
                    iz.push(en_p);
                    dp_simdi.push(tekli + en_s);
                }
                geri_iz.push(iz);
            }

            std::mem::swap(&mut dp_onceki, &mut dp_simdi);
            std::mem::swap(&mut oz_onceki, &mut oz_simdi);
        }

        if let Some(bas) = zincir_bas {
            geri_coz(n, bas, &dp_onceki, &geri_iz, &mut secim);
        }
        secim
    }

    /// Karşılaştırma ve ablasyon için soldan sağa açgözlü (greedy) seçim.
    pub fn sec_acgozlu(&self, c: &Cumle, adaylar: &[Vec<Analiz>]) -> Vec<Option<usize>> {
        if adaylar.iter().any(|a| a.len() > 1) {
            c.baglam_kur(adaylar);
        }
        self.sec_acgozlu_ile(c, adaylar, ozellikler)
    }

    /// Verilen özellik çıkarıcıyla Exact Viterbi dizi çözümlemesi.
    pub fn sec_viterbi_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analiz>],
        ozellik: OzellikFn,
    ) -> Vec<Option<usize>> {
        let n = adaylar.len();
        if n == 0 {
            return Vec::new();
        }
        if !adaylar.iter().any(|a| a.len() > 1) {
            return adaylar
                .iter()
                .map(|a| (!a.is_empty()).then_some(0))
                .collect();
        }
        let mut secim = vec![None; n];
        let mut geri_iz: Vec<Vec<usize>> = Vec::with_capacity(n);
        let mut dp_onceki: Vec<f32> = Vec::new();
        let mut dp_simdi: Vec<f32> = Vec::new();
        let mut f = Vec::new();
        let mut zincir_bas: Option<usize> = None;

        let geri_coz = |bitis: usize,
                        bas: usize,
                        dp: &[f32],
                        izler: &[Vec<usize>],
                        cikti: &mut [Option<usize>]| {
            let mut en_k = 0usize;
            let mut en_s = dp[0];
            for (k, &s) in dp.iter().enumerate().skip(1) {
                if s > en_s {
                    en_s = s;
                    en_k = k;
                }
            }
            let mut k = en_k;
            for j in (bas..bitis).rev() {
                cikti[j] = Some(k);
                if j > bas {
                    k = izler[j][k];
                }
            }
        };

        for (i, aday) in adaylar.iter().enumerate() {
            let k_say = aday.len();
            if k_say == 0 {
                if let Some(bas) = zincir_bas.take() {
                    geri_coz(i, bas, &dp_onceki, &geri_iz, &mut secim);
                }
                dp_onceki.clear();
                geri_iz.push(Vec::new());
                continue;
            }
            let m = dp_onceki.len();
            if zincir_bas.is_none() {
                zincir_bas = Some(i);
            }
            if m <= 1 && k_say == 1 {
                geri_iz.push(vec![0]);
                dp_onceki.clear();
                dp_onceki.push(0.0);
                continue;
            }
            dp_simdi.clear();
            dp_simdi.reserve(k_say);
            if m == 0 {
                geri_iz.push(vec![0; k_say]);
                for a in aday {
                    ozellik(c, i, a, None, &mut f);
                    dp_simdi.push(self.skor(&f));
                }
            } else if m == 1 {
                let onceki = Some(&adaylar[i - 1][0]);
                let taban = dp_onceki[0];
                geri_iz.push(vec![0; k_say]);
                for a in aday {
                    ozellik(c, i, a, onceki, &mut f);
                    dp_simdi.push(taban + self.skor(&f));
                }
            } else {
                let mut iz = Vec::with_capacity(k_say);
                for a in aday {
                    let mut en_p = 0usize;
                    let mut en_s = f32::NEG_INFINITY;
                    for (p, &p_skor) in dp_onceki.iter().enumerate() {
                        ozellik(c, i, a, Some(&adaylar[i - 1][p]), &mut f);
                        let s = p_skor + self.skor(&f);
                        if s > en_s {
                            en_s = s;
                            en_p = p;
                        }
                    }
                    iz.push(en_p);
                    dp_simdi.push(if k_say == 1 { 0.0 } else { en_s });
                }
                geri_iz.push(iz);
            }
            std::mem::swap(&mut dp_onceki, &mut dp_simdi);
        }

        if let Some(bas) = zincir_bas {
            geri_coz(n, bas, &dp_onceki, &geri_iz, &mut secim);
        }
        secim
    }

    /// Verilen özellik çıkarıcıyla seçim (geriye dönük uyumluluk: soldan sağa açgözlü seçim).
    pub fn sec_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analiz>],
        ozellik: OzellikFn,
    ) -> Vec<Option<usize>> {
        self.sec_acgozlu_ile(c, adaylar, ozellik)
    }

    /// Verilen özellik çıkarıcıyla soldan sağa açgözlü seçim.
    pub fn sec_acgozlu_ile(
        &self,
        c: &Cumle,
        adaylar: &[Vec<Analiz>],
        ozellik: OzellikFn,
    ) -> Vec<Option<usize>> {
        let mut secim: Vec<Option<usize>> = Vec::with_capacity(adaylar.len());
        let mut f = Vec::new();
        for (i, aday) in adaylar.iter().enumerate() {
            if aday.len() == 1 {
                secim.push(Some(0));
                continue;
            }
            let onceki = i
                .checked_sub(1)
                .and_then(|j| secim[j].map(|s| &adaylar[j][s]));
            let mut en: Option<(usize, f32)> = None;
            for (k, a) in aday.iter().enumerate() {
                ozellik(c, i, a, onceki, &mut f);
                let s = self.skor(&f);
                if en.is_none_or(|(_, e)| s > e) {
                    en = Some((k, s));
                }
            }
            secim.push(en.map(|(k, _)| k));
        }
        secim
    }

    /// İkili biçim: (u64 özellik, f32 ağırlık) çiftleri, küçük uçlu.
    #[cfg(feature = "train-hooks")]
    pub fn bayt(&self) -> Vec<u8> {
        let mut v: Vec<(u64, f32)> = self.agirlik.iter().map(|(k, w)| (*k, *w)).collect();
        v.sort_by_key(|x| x.0);
        let mut b = Vec::with_capacity(v.len() * 12);
        for (k, w) in v {
            b.extend(k.to_le_bytes());
            b.extend(w.to_le_bytes());
        }
        b
    }

    pub fn baytlardan(b: &[u8]) -> Model {
        let mut agirlik = HizliMap::default();
        agirlik.reserve(b.len() / 12);
        for p in b.as_chunks::<12>().0 {
            let (k, w) = p.split_at(8);
            let k = u64::from_le_bytes(k.try_into().unwrap());
            let w = f32::from_le_bytes(w.try_into().unwrap());
            agirlik.insert(k, w);
        }
        Model { agirlik }
    }
}

#[cfg(test)]
mod testler {
    use crate::Cozumleyici;
    use crate::sozluk::Tur;

    fn ek_dizisi(a: &crate::Analiz) -> Vec<&'static str> {
        a.ekler.iter().map(|e| e.kimlik).collect()
    }

    #[test]
    fn ayni_koklu_ek_ve_baglam_secimi() {
        let c = Cozumleyici::new();

        let s = c.cumle(&["Ali", "kitabını", "aldı", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.kok, "kitap");
        assert_eq!(a.tur, Tur::Isim);
        assert_eq!(ek_dizisi(a), vec!["P3sg", "Acc"]);

        let s = c.cumle(&["Sen", "kitabını", "aldın", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.kok, "kitap");
        assert_eq!(a.tur, Tur::Isim);
        assert_eq!(ek_dizisi(a), vec!["P2sg", "Acc"]);

        let s = c.cumle(&["Senin", "kitabını", "okudum", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.kok, "kitap");
        assert_eq!(ek_dizisi(a), vec!["P2sg", "Acc"]);

        let s = c.cumle(&["Çocuk", "evine", "gitti", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.kok, "ev");
        assert_eq!(a.tur, Tur::Isim);
        assert_eq!(ek_dizisi(a), vec!["P3sg", "Dat"]);

        let s = c.cumle(&["Sen", "evine", "gittin", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.kok, "ev");
        assert_eq!(ek_dizisi(a), vec!["P2sg", "Dat"]);

        let s = c.cumle(&["Kitapları", "okuyamadım", "."]);
        let a = s[0].as_ref().unwrap();
        assert_eq!(a.kok, "kitap");
        assert_eq!(a.tur, Tur::Isim);
        assert_eq!(ek_dizisi(a), vec!["A3pl", "Acc"]);

        let s = c.cumle(&["Ders", "kitapları", "masada", "."]);
        let a = s[1].as_ref().unwrap();
        assert_eq!(a.kok, "kitap");
        assert_eq!(ek_dizisi(a), vec!["A3pl", "P3sg"]);

        let s = c.cumle(&["Sen", "devlet", "kurallarına", "uymalısın", "."]);
        let a = s[2].as_ref().unwrap();
        assert_eq!(a.kok, "kural");
        assert_eq!(ek_dizisi(a), vec!["A3pl", "P3sg", "Dat"]);

        let s = c.cumle(&["Sen", "Ali'nin", "kitabını", "aldın", "."]);
        let a = s[2].as_ref().unwrap();
        assert_eq!(a.kok, "kitap");
        assert_eq!(ek_dizisi(a), vec!["P3sg", "Acc"]);

        let s = c.cumle(&["Yüzü", "güldü", "."]);
        let a = s[0].as_ref().unwrap();
        assert_eq!(a.kok, "yüz");
        assert_eq!(a.tur, Tur::Isim);
        assert_eq!(ek_dizisi(a), vec!["P3sg"]);

        let s = c.cumle(&["Kazı", "başladı", "."]);
        let a = s[0].as_ref().unwrap();
        assert_eq!(a.kok, "kazı");
        assert_eq!(a.tur, Tur::Isim);
        assert!(a.ekler.is_empty());

        let s = c.cumle(&["Gelen", "adam", "gelecek", "hafta", "gidecek", "."]);
        assert_eq!(ek_dizisi(s[0].as_ref().unwrap()), vec!["PresPart"]);
        assert_eq!(ek_dizisi(s[2].as_ref().unwrap()), vec!["FutPart"]);
        assert_eq!(ek_dizisi(s[4].as_ref().unwrap()), vec!["Fut"]);

        let s = c.cumle(&["Eskimiş", "ayakkabıyı", "attı", "."]);
        assert_eq!(s[0].as_ref().unwrap().kok, "eski");

        let s = c.cumle(&["Önemli", "bir", "karar", "aldı", "."]);
        let a = s[0].as_ref().unwrap();
        assert_eq!(a.kok, "önem");
        assert_eq!(a.son_tur(), Tur::Sifat);
    }

    #[cfg(feature = "ud")]
    #[test]
    fn turemis_tur_upos_ve_lemma_kesimi() {
        let c = Cozumleyici::new();

        let u = c.cumle_upos(&[
            "Kısa",
            "vadeli",
            "anlaşma",
            "önemli",
            "satış",
            "sağladı",
            ".",
        ]);
        assert_eq!(u[1], "ADJ");
        assert_eq!(u[2], "NOUN");
        assert_eq!(u[3], "ADJ");
        assert_eq!(u[4], "NOUN");
        assert_eq!(u[5], "VERB");

        let u2 = c.cumle_upos(&["Evlenmek", "ve", "konuşmaya", "başlamak", "istedi", "."]);
        assert_eq!(u2[0], "VERB");
        assert_eq!(u2[2], "VERB");
        assert_eq!(u2[3], "VERB");

        let l = c.cumle_lemma(&[
            "Mahkeme",
            "tarafından",
            "kapıları",
            "kapatmak",
            "kararlaştırıldı",
            ".",
        ]);
        assert_eq!(l[1].as_ref().unwrap().kok, "tarafından");
        assert_eq!(l[3].as_ref().unwrap().kok, "kapat");

        let l2 = c.cumle_lemma(&["Yapılan", "açıklama", "raporda", "belirtildi", "."]);
        assert_eq!(l2[1].as_ref().unwrap().kok, "açıklama");
        assert_eq!(l2[3].as_ref().unwrap().kok, "belirt");
    }

    #[test]
    fn viterbi_hizli_ve_genel_esdegerligi() {
        let c = Cozumleyici::new();
        let m = crate::secim_modeli();
        let cumleler: &[&[&str]] = &[
            &["Ali", "kitabını", "aldı", "."],
            &["Sen", "kitabını", "aldın", "."],
            &["Gelen", "adam", "gelecek", "hafta", "gidecek", "."],
            &["Yüzü", "güldü", ",", "kazı", "başladı", "."],
            &["Ders", "kitapları", "masada", "kaldı", "."],
            &[
                "Bakanlığın",
                "aldığı",
                "kararlar",
                "yarın",
                "yürürlüğe",
                "girecek",
                ".",
            ],
            &[
                "Bilinmeyenxyz",
                "kelimesinden",
                "sonra",
                "evine",
                "gittin",
                ".",
            ],
        ];
        for kelimeler in cumleler {
            let adaylar: Vec<Vec<crate::Analiz>> = kelimeler.iter().map(|w| c.cozumle(w)).collect();
            let cu = super::Cumle::new(kelimeler);
            cu.baglam_kur(&adaylar);
            let hizli = m.sec_viterbi(&cu, &adaylar);
            let genel = m.sec_viterbi_ile(&cu, &adaylar, super::ozellikler);
            assert_eq!(hizli, genel, "Viterbi eşdeğerliği bozuldu: {kelimeler:?}");
        }
    }
}
