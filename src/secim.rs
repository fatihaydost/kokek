//! Belirsizlik giderme: cümledeki her kelimenin adaylarından birini seçer.
//!
//! Ortalamalı perceptron (Zemberek'in yaklaşımı): aday, kendi kök/tür/ek özellikleri, kelimenin
//! kendisi, komşu kelimeler, cümledeki kişi/tamlayan ipuçları ve soldaki seçilmiş çözümlemeyle
//! puanlanır; soldan sağa açgözlü seçim. Model `examples/egit.rs` ile TrMor2018'den eğitilir.

use std::cell::OnceCell;
use std::hash::Hasher;

use crate::Analiz;
use crate::sozluk::{FxHasher, HizliMap, Tur, ZamirTur};

/// Özellik ağırlıkları (özellik hash'i → ağırlık).
#[derive(Default)]
pub struct Model {
    pub agirlik: HizliMap<u64, f32>,
}

const M_FIIL_VAR: u16 = 1 << 0;
const M_SADECE_FIIL: u16 = 1 << 1;
const M_ETKEN_FIIL: u16 = 1 << 8;

/// Cümle içi aday özetleri: kelime başı morfolojik bit maskesi ve alt-cümle yüklem dizini.
struct AdayBaglami {
    maske: Vec<u16>,
    alt_yuklem: Vec<usize>,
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
    /// Kelimenin aday türleri kümesi (bit maskesi); lemma ve UPOS özellikleri kullanır.
    pub turler: Vec<u64>,
    /// Şapkasız, kesmesiz küçük yazım; lemma özellikleri kullanır.
    pub duz: Vec<String>,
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
        }
    }

    /// Kök/çözümleme modeli için cümledeki adayların morfolojik bağlam özetini kurar.
    pub fn baglam_kur(&self, adaylar: &[Vec<Analiz>]) {
        let _ = self
            .baglam
            .get_or_init(|| aday_baglami_hesapla(self, adaylar));
    }

    /// Komşu kelimelerin aday türlerini hazırlar (`ozellikler_lemma` ve `upos_ozellikleri` için).
    pub fn turleri_kur(&mut self, adaylar: &[Vec<Analiz>]) {
        self.duz = self
            .kucuk
            .iter()
            .map(|w| {
                crate::ses::sapkasiz(w)
                    .chars()
                    .filter(|c| !matches!(c, '\'' | '’'))
                    .collect()
            })
            .collect();
        self.turler = adaylar
            .iter()
            .map(|a| {
                a.iter().fold(0, |m, x| {
                    let (_, st, _) = aday_ozeti(x);
                    m | (1u64 << tur_no(x.tur)) | (1u64 << st)
                })
            })
            .collect();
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
            let (_, st, _) = aday_ozeti(a);
            if st == 5 {
                m |= M_FIIL_VAR;
                if !a.ekler.iter().any(|e| e.kimlik == "Pass") {
                    m |= M_ETKEN_FIIL;
                }
            } else {
                m &= !M_SADECE_FIIL;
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
fn fx(s: &str) -> u64 {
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

fn tur_no(t: Tur) -> u64 {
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
            "With" | "Without" | "JustLike" | "Related" | "PastPart" | "FutPart" | "NarrPart"
            | "AorPart" | "PresPart" | "FeelLike" => {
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
    f.clear();
    let [w, _, w3, _] = c.parca[i];
    let t = tur_no(a.tur);
    let r = fx(&a.kok);
    let son = son_ek(a);
    let (dizi, st, cek) = aday_ozeti(a);
    let ilk = u64::from(i == 0);
    let buyuk = u64::from(c.buyuk[i]);
    let (p, p2) = i
        .checked_sub(1)
        .map_or((BAS, BAS), |j| (c.parca[j][0], c.parca[j][1]));
    let (n, n3) = c.parca.get(i + 1).map_or((SON, SON), |x| (x[0], x[2]));
    let (pt, pson, pr) = onceki.map_or((BAS, BAS, BAS), |o| (tur_no(o.tur), son_ek(o), fx(&o.kok)));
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
        h(14, &[p, t]),
        h(15, &[p, r]),
        h(16, &[p2, t, son]),
        h(17, &[n, t]),
        h(18, &[n3, t, son]),
        h(19, &[pt, t]),
        h(20, &[pt, pson, t, son]),
        h(21, &[pr, r]),
    ]);
    (son, dizi, st, cek)
}

/// `i`. kelimenin `a` adayının özellikleri; `onceki` soldaki seçilmiş çözümleme.
pub fn ozellikler(c: &Cumle, i: usize, a: &Analiz, onceki: Option<&Analiz>, f: &mut Vec<u64>) {
    let (son, _, st, cek) = ozellikler_temel(c, i, a, onceki, f);
    let ilk = u64::from(i == 0);
    let buyuk = u64::from(c.buyuk[i]);
    let p2 = i.checked_sub(1).map_or(BAS, |j| c.parca[j][1]);
    let n2 = c.parca.get(i + 1).map_or(SON, |x| x[1]);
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
    let zb = c.zamir[i];
    let (tam, oz) = (u64::from(zb >> 4), u64::from(zb & 15));
    let (cogul, iyelik) = (cek >> 4, cek & 15);

    let (sonraki_fiil, yuklem_mi, ykisi, yetken) = if let Some(bg) = c.baglam.get() {
        let sf = bg.maske.get(i + 1).map_or(0u64, |&m| {
            if (m & M_SADECE_FIIL) != 0 && (m & M_ETKEN_FIIL) != 0 {
                2
            } else if (m & M_FIIL_VAR) != 0 {
                1
            } else {
                0
            }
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
        (sf, ymi, yk, ye)
    } else {
        (0, u64::from(i == c.yuklem), 0, 0)
    };

    f.extend([
        h(51, &[st, cek, son]),
        h(52, &[buyuk, ilk, st, cek, son]),
        h(53, &[onceki_tamlayan, st, cek, son]),
        h(54, &[sonraki_fiil, onceki_tamlayan, st, cek, son]),
        h(55, &[p2, st, cek, son]),
        h(56, &[n2, st, cek, son]),
        h(57, &[pst, pson, pcek, st, cek, son]),
        h(58, &[yuklem_mi, st, son]),
        h(59, &[ykisi, yetken, onceki_tamlayan, cek, son]),
    ]);
    if iyelik != 0 {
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

/// Lemma adayının türü: kelimenin kendisi, sözlük kökü ya da türev öneki.
fn aday_turu(duz: &str, a: &Analiz) -> u64 {
    if a.kok == duz {
        if a.ekler.is_empty() { 1 } else { 2 }
    } else if a
        .kok
        .chars()
        .eq(a.lemma.chars().map(crate::ses::sapkasiz_harf))
    {
        3
    } else {
        4
    }
}

/// Lemma modeli: kök özellikleri + aday türü, kesilen türev soneki ve ilk kalan ek.
pub fn ozellikler_lemma(
    c: &Cumle,
    i: usize,
    a: &Analiz,
    onceki: Option<&Analiz>,
    f: &mut Vec<u64>,
) {
    let (son, dizi, st, _) = ozellikler_temel(c, i, a, onceki, f);
    let [w, w2, _, w4] = c.parca[i];
    let k = aday_turu(&c.duz[i], a);
    let t = tur_no(a.tur);
    let r = fx(&a.kok);
    let ilk_ek = a.ekler.first().map_or(EKSIZ, |e| fx(e.kimlik));
    let rk2 = fx(son_harfler(&a.kok, 2));
    let rk3 = fx(son_harfler(&a.kok, 3));
    let nt = c.turler.get(i + 1).copied().unwrap_or(SON);
    let pt = i.checked_sub(1).map_or(BAS, |j| c.turler[j]);
    let bt = c.turler[i];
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
        h(38, &[k, nt]),
        h(39, &[k, pt]),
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
    ]);
}

/// UD evrensel sözcük türleri.
pub const UPOS: [&str; 17] = [
    "ADJ", "ADP", "ADV", "AUX", "CCONJ", "DET", "INTJ", "NOUN", "NUM", "PART", "PRON", "PROPN",
    "PUNCT", "SCONJ", "SYM", "VERB", "X",
];

/// Kelimenin biçimi: rakam, noktalama, büyük harf, küçük harf.
fn sekil(w: &str) -> u64 {
    let mut h = w.chars();
    match h.next() {
        Some(c) if c.is_ascii_digit() => 1,
        Some(c) if !c.is_alphanumeric() => 2,
        Some(c) if c.is_uppercase() => {
            if h.all(|x| !x.is_lowercase()) {
                3
            } else {
                4
            }
        }
        _ => 5,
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
    let m = c.turler[i];
    let ilk = u64::from(i == 0);
    let (p, p3, pm) = i.checked_sub(1).map_or((BAS, BAS, BAS), |j| {
        (c.parca[j][0], c.parca[j][2], c.turler[j])
    });
    let (n, n3, nm) = c
        .parca
        .get(i + 1)
        .map_or((SON, SON, SON), |x| (x[0], x[2], c.turler[i + 1]));
    let (kt, kst, kson, kr, kd, ks) = kok.map_or((0, 0, 0, 0, 0, 7), |a| {
        let (d, st, _) = aday_ozeti(a);
        (
            tur_no(a.tur),
            st,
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
        h(108, &[m]),
        h(109, &[kt]),
        h(110, &[kson]),
        h(111, &[kr]),
        h(112, &[kd]),
        h(113, &[ks, kt]),
        h(114, &[kt, kson]),
        h(115, &[m, kson]),
        h(116, &[m, w3]),
        h(117, &[p]),
        h(118, &[p3]),
        h(119, &[pm]),
        h(120, &[n]),
        h(121, &[n3]),
        h(122, &[nm]),
        h(123, &[t1]),
        h(124, &[t1, t2]),
        h(125, &[t1, w]),
        h(126, &[t1, w3]),
        h(127, &[t1, m]),
        h(128, &[t1, kson]),
        h(129, &[m, nm]),
        h(130, &[w, n]),
        h(131, &[p, w]),
        h(132, &[kst]),
        h(133, &[kst, kson]),
        h(134, &[t1, kst]),
        h(135, &[kst, nm]),
        h(136, &[kst, w3]),
        h(137, &[kst, pm]),
        h(138, &[bi, ilk, kt, kst]),
    ]);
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
#[derive(Default)]
pub struct Egitici {
    pub w: HizliMap<u64, f32>,
    pub u: HizliMap<u64, f32>,
    pub c: f32,
}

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

impl Model {
    pub fn skor(&self, f: &[u64]) -> f32 {
        f.iter()
            .map(|k| self.agirlik.get(k).copied().unwrap_or(0.0))
            .sum()
    }

    /// Her kelime için seçilen adayın sırası (adayı yoksa `None`).
    pub fn sec(&self, c: &Cumle, adaylar: &[Vec<Analiz>]) -> Vec<Option<usize>> {
        if adaylar.iter().any(|a| a.len() > 1) {
            c.baglam_kur(adaylar);
        }
        self.sec_ile(c, adaylar, ozellikler)
    }

    /// Verilen özellik çıkarıcıyla soldan sağa açgözlü seçim.
    pub fn sec_ile(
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
    }
}
