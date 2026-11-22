//! Sentence-level contextual summaries (`Cumle`, `AdayBaglami`, `KonumBaglami`, `KesimOzeti`).

use std::cell::OnceCell;
use std::sync::OnceLock;

use crate::automaton::{Analiz, turetme_eki};
use crate::lexicon::{HizliMap, Tur, ZamirTur, fx, tur_no};
use crate::phonology::{kucult, sapkali_mi, sapkasiz, sapkasiz_harf};

use super::features::{
    BAS, EKSIZ, SON, aday_ozeti, ek_sinifi, hal_kodu, son_harfler, upos_analiz_ozeti,
};

const SOZLUK_DOSYALARI: [&str; 5] = [
    include_str!("../../../../data/zemberek/master-dictionary.dict"),
    include_str!("../../../../data/zemberek/non-tdk.dict"),
    include_str!("../../../../data/zemberek/proper.dict"),
    include_str!("../../../../data/zemberek/person-names.dict"),
    include_str!("../../../../data/zemberek/abbreviations.dict"),
];

pub(super) const M_FIIL_VAR: u16 = 1 << 0;
pub(super) const M_SADECE_FIIL: u16 = 1 << 1;
pub(super) const M_ETKEN_FIIL: u16 = 1 << 8;
const M_ISIM_VAR: u16 = 1 << 9;
const M_SIFAT_VAR: u16 = 1 << 10;
const M_EDAT_VAR: u16 = 1 << 11;
const M_TAMLANAN_VAR: u16 = 1 << 12;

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
                                    tampon.push(sapkasiz_harf(k));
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

/// Cümle içi aday özetleri: kelime başı morfolojik bit maskesi ve alt-cümle yüklem dizini.
pub(super) struct AdayBaglami {
    pub(super) maske: Vec<u16>,
    pub(super) alt_yuklem: Vec<usize>,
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
    pub(super) parca: Vec<[u64; 4]>,
    /// Cümlenin yüklem adayı (sondaki harfli kelime; kişisiz soru eki varsa bir solu).
    pub(super) yuklem: usize,
    /// Sol bağlamdaki kişi/tamlayan zamiri ipucu (alt 4 bit özne, üst 4 bit yakın tamlayan).
    pub(super) zamir: Vec<u8>,
    /// Kök/çözümleme modeli için tembel hesaplanan cümle içi morfolojik bağlam.
    pub(super) baglam: OnceCell<AdayBaglami>,
    /// Kelimenin türemiş tür, UD etkin tür ve morfolojik ipucu maskesi; lemma ve UPOS kullanır.
    pub turler: Vec<u64>,
    /// Şapkasız, kesmesiz küçük yazım; lemma özellikleri kullanır.
    pub duz: Vec<String>,
    /// Kelime adaylarının düzleştirilmiş kesim özetleri ve kelime başlangıç dizinleri.
    kesimler: Vec<KesimOzeti>,
    kesim_bas: Vec<u32>,
    ek_sozluk: Option<&'a HizliMap<u64, u32>>,
}

/// Konum `i` için adaya veya önceki kelimeye bağlı olmayan cümle içi bağlam sabitleri.
#[derive(Clone, Copy)]
pub(super) struct KonumBaglami {
    pub(super) w: u64,
    pub(super) w3: u64,
    pub(super) ilk: u64,
    pub(super) buyuk: u64,
    pub(super) p: u64,
    pub(super) p2: u64,
    pub(super) n: u64,
    pub(super) n2: u64,
    pub(super) n3: u64,
    pub(super) tam: u64,
    pub(super) oz: u64,
    pub(super) sonraki_fiil: u64,
    pub(super) sag_ipucu: u64,
    pub(super) yuklem_mi: u64,
    pub(super) ykisi: u64,
    pub(super) yetken: u64,
}

impl KonumBaglami {
    #[inline]
    pub(super) fn cikar(c: &Cumle, i: usize) -> Self {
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
        let kucuk: Vec<String> = ham.iter().map(|w| kucult(w)).collect();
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
                if w.chars().any(|c| sapkali_mi(c) || matches!(c, '\'' | '’')) {
                    sapkasiz(w)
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
                        let turetmesiz = !x.ekler.iter().any(|e| turetme_eki(e.kimlik));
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
    pub(super) fn kesim_bul(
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
