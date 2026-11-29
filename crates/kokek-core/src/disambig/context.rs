//! Sentence-level contextual summaries (`Cumle`, `AdayBaglami`, `KonumBaglami`, `KesimOzeti`).

use std::cell::OnceCell;

use crate::automaton::{Analysis, MorphemeId};
use crate::lexicon::{CompiledLexicon, HizliMap, LexiconView, Pos, PronounKind, fx, tur_no};
use crate::phonology::{kucult, sapkali_var_mi, sapkasiz};

use super::features::{BAS, EKSIZ, SON, sekil, upos_turler_ozeti};

pub(super) const M_FIIL_VAR: u16 = 1 << 0;
pub(super) const M_SADECE_FIIL: u16 = 1 << 1;
pub(super) const M_ETKEN_FIIL: u16 = 1 << 8;
const M_ISIM_VAR: u16 = 1 << 9;
const M_SIFAT_VAR: u16 = 1 << 10;
const M_EDAT_VAR: u16 = 1 << 11;
const M_TAMLANAN_VAR: u16 = 1 << 12;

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
    /// `KKL2` sözlük POS-belirsizlik bit maskesi (`verified_pos_mask(duz)`); UPOS v2 kullanır.
    pub sozluk_turleri: Vec<u32>,
    /// Önceden hesaplanmış yüzey biçim kodları (`sekil(ham[i])`); UPOS v2 kullanır.
    pub(super) sekiller: Vec<u8>,
    /// Önceden hesaplanmış küçük-harf karakter uzunlukları (`min(255)`); lemma ve UPOS kullanır.
    pub(super) char_len: Vec<u8>,
    /// Şapkasız, kesmesiz küçük yazım; lemma özellikleri kullanır.
    pub duz: Vec<String>,
    /// Kelime adaylarının düzleştirilmiş kesim özetleri ve kelime başlangıç dizinleri.
    kesimler: Vec<KesimOzeti>,
    kesim_bas: Vec<u32>,
    ek_sozluk: Option<&'a HizliMap<u64, u32>>,
    lexicon: Option<LexiconView<'a>>,
}

/// Konum `i` için adaya veya önceki kelimeye bağlı olmayan cümle içi bağlam sabitleri
/// (`FeatureSchema::V3Pruned`: `AdayBaglami` gerektirmez).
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
        let tam = u64::from(c.zamir[i] >> 4);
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

/// Tek ters geçişte son 2, 3 ve 4 harfin bayt başlangıçlarını çıkarır (`son_harfler` eşdeğeri).
#[inline]
fn son_234_hashes(w: &str) -> [u64; 4] {
    let mut b2 = 0usize;
    let mut b3 = 0usize;
    let mut b4 = 0usize;
    let mut seen = 0usize;
    for (idx, _) in w.char_indices().rev() {
        seen += 1;
        match seen {
            2 => b2 = idx,
            3 => b3 = idx,
            4 => {
                b4 = idx;
                break;
            }
            _ => {}
        }
    }
    [fx(w), fx(&w[b2..]), fx(&w[b3..]), fx(&w[b4..])]
}

#[inline(always)]
pub(super) fn ek_sinifi_id(id: MorphemeId) -> u8 {
    use MorphemeId::*;
    match id {
        Become | Acquire => 1 << 0,
        Caus => 1 << 1,
        Pass => 1 << 2,
        Ness | Dim | With | Without | Rel | Related | FitFor | JustLike | Agt | Ly | AsIf => 1 << 3,
        Inf1
        | Inf2
        | Inf3
        | ActOf
        | NotState
        | PastPart
        | FutPart
        | NarrPart
        | PresPart
        | AorPart
        | FeelLike
        | ByDoingSo
        | AfterDoingSo
        | When
        | While
        | SinceDoingSo
        | WithoutHavingDoneSo
        | WithoutBeingAbleToHaveDoneSo
        | AsLongAs
        | Adamantly => 1 << 4,
        Ord | Dist => 1 << 5,
        Able | Unable | Neg | EverSince | Repeat | Almost | Hastily | Stay | Start => 1 << 6,
        _ => 1 << 7,
    }
}

#[inline(always)]
fn hal_kodu_id(id: MorphemeId) -> u64 {
    use MorphemeId::*;
    match id {
        Dat => 1,
        Abl => 2,
        Ins => 3,
        Gen => 4,
        Loc => 5,
        Acc => 6,
        Equ => 7,
        _ => 0,
    }
}

/// `aday_ozeti` ile birebir aynı `(st, cek)` hesabı — kullanılmayan `dizi` karması olmadan.
#[inline]
fn aday_st_cek(a: &Analysis) -> (u64, u64) {
    use MorphemeId::*;
    let mut st = a.pos;
    let mut cogul = 0u64;
    let mut iyelik = 0u64;
    let mut onceki = Zero;
    for e in &a.morphemes {
        let id = e.id;
        match id {
            Become | Acquire | Caus | Pass | Able | Unable | EverSince | Repeat | Almost
            | Hastily | Stay | Start => {
                st = Pos::Verb;
                cogul = 0;
                iyelik = 0;
            }
            Inf1 | Inf2 | Inf3 | ActOf | NotState | Ness | Dim | Agt => {
                st = Pos::Noun;
                cogul = 0;
                iyelik = 0;
            }
            With | Without | FitFor | JustLike | Related | PastPart | FutPart | NarrPart
            | AorPart | PresPart | FeelLike => {
                st = Pos::Adjective;
                cogul = 0;
                iyelik = 0;
            }
            Rel => {
                st = if onceki == Gen && !matches!(a.pos, Pos::Pronoun(_)) {
                    Pos::Pronoun(PronounKind::Other)
                } else {
                    Pos::Adjective
                };
                cogul = 0;
                iyelik = 0;
            }
            Ly
            | While
            | When
            | SinceDoingSo
            | ByDoingSo
            | Adamantly
            | AfterDoingSo
            | WithoutBeingAbleToHaveDoneSo
            | AsLongAs
            | WithoutHavingDoneSo => {
                st = Pos::Adverb;
                cogul = 0;
                iyelik = 0;
            }
            AsIf => {
                if st != Pos::Adjective {
                    st = Pos::Adverb;
                }
                cogul = 0;
                iyelik = 0;
            }
            A3pl if st != Pos::Verb => {
                if matches!(st, Pos::Adjective | Pos::Numeral | Pos::Postposition) {
                    st = Pos::Noun;
                }
                cogul = 1;
            }
            P1sg => iyelik = 1,
            P2sg => iyelik = 2,
            P3sg => iyelik = 3,
            P1pl => iyelik = 4,
            P2pl => iyelik = 5,
            P3pl => iyelik = 6,
            Acc | Dat | Loc | Abl | Gen | Ins | Equ => {
                if matches!(st, Pos::Adjective | Pos::Numeral | Pos::Postposition) {
                    st = Pos::Noun;
                }
            }
            _ => {}
        }
        onceki = id;
    }
    (tur_no(st), (cogul << 4) | iyelik)
}

impl<'a> Cumle<'a> {
    pub fn new(ham: &'a [&'a str]) -> Self {
        let kucuk: Vec<String> = ham.iter().map(|w| kucult(w)).collect();
        let buyuk: Vec<bool> = ham
            .iter()
            .map(|w| w.chars().next().is_some_and(char::is_uppercase))
            .collect();
        let parca: Vec<[u64; 4]> = kucuk.iter().map(|w| son_234_hashes(w)).collect();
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
            sozluk_turleri: Vec::new(),
            sekiller: Vec::new(),
            char_len: Vec::new(),
            duz: Vec::new(),
            kesimler: Vec::new(),
            kesim_bas: Vec::new(),
            ek_sozluk: None,
            lexicon: None,
        }
    }

    /// Kök/çözümleme modeli için cümledeki adayların morfolojik bağlam özetini kurar.
    pub fn baglam_kur(&self, adaylar: &[Vec<Analysis>]) {
        self.baglam_kur_slice(adaylar);
    }

    /// Genel dilim tabanlı morfolojik bağlam özeti (`&[Vec<Analysis>]` veya `&[Arc<[Analysis]>]`).
    pub(crate) fn baglam_kur_slice<A: AsRef<[Analysis]>>(&self, adaylar: &[A]) {
        let _ = self
            .baglam
            .get_or_init(|| aday_baglami_hesapla(self, adaylar));
    }

    /// Komşu kelimelerin türemiş türlerini ve kesim noktası özetlerini hazırlar
    /// (`ozellikler_lemma` ve `upos_ozellikleri` için).
    pub fn turleri_kur(&mut self, adaylar: &[Vec<Analysis>]) {
        self.turleri_kur_ic(
            adaylar,
            Some(LexiconView::new(CompiledLexicon::embedded(), None)),
            None,
        );
    }

    /// Çalışma zamanı sözlüğü (`sozluk_ekle`) kök türleriyle birleştirerek tür ve kesim özetlerini hazırlar.
    pub fn turleri_kur_ek(
        &mut self,
        adaylar: &[Vec<Analysis>],
        ek_sozluk: Option<&'a HizliMap<u64, u32>>,
    ) {
        self.turleri_kur_ic(
            adaylar,
            Some(LexiconView::new(CompiledLexicon::embedded(), None)),
            ek_sozluk,
        );
    }

    /// Derlenmiş `KKL1` sözlüğü + isteğe bağlı `OverlayLexicon` görünümüyle tür ve kesim özetlerini hazırlar.
    #[cfg(feature = "ud")]
    pub(crate) fn turleri_kur_sozluk(&mut self, adaylar: &[Vec<Analysis>], lex: LexiconView<'a>) {
        self.turleri_kur_ic(adaylar, Some(lex), None);
    }

    #[inline]
    pub(super) fn verified_pos_mask(&self, root: &str, karma: u64) -> u32 {
        let base_mask = match self.lexicon {
            Some(lex) => lex.verified_pos_mask(root),
            None => CompiledLexicon::embedded().verified_pos_mask(root),
        };
        base_mask
            | self
                .ek_sozluk
                .and_then(|ek| ek.get(&karma).copied())
                .unwrap_or(0)
    }

    /// `KKL2` özel ad güven katmanı (`2`: doğrulanmış sözlük, `1`: derlem özel adları, `0`: yok).
    #[inline]
    pub(super) fn propn_tier(&self, root: &str) -> u8 {
        match self.lexicon {
            Some(lex) => lex.root_tier(root, Pos::ProperNoun),
            None => CompiledLexicon::embedded().root_tier(root, Pos::ProperNoun),
        }
    }

    fn turleri_kur_ic(
        &mut self,
        adaylar: &[Vec<Analysis>],
        lexicon: Option<LexiconView<'a>>,
        ek_sozluk: Option<&'a HizliMap<u64, u32>>,
    ) {
        self.lexicon = lexicon;
        self.ek_sozluk = ek_sozluk;
        let n = self.kucuk.len();
        self.duz.clear();
        self.duz.reserve(n);
        self.sekiller.clear();
        self.sekiller.reserve(n);
        self.char_len.clear();
        self.char_len.reserve(n);
        for (w, h_raw) in self.kucuk.iter().zip(self.ham.iter()) {
            let clen = if w.is_ascii() {
                w.len().min(255) as u8
            } else {
                w.chars().count().min(255) as u8
            };
            self.char_len.push(clen);
            self.sekiller.push(sekil(h_raw) as u8);
            let has_apo = w.as_bytes().iter().any(|&b| b == b'\'' || b == 0xE2)
                && w.chars().any(|c| matches!(c, '\'' | '’'));
            let has_sapka = sapkali_var_mi(w);
            if has_sapka || has_apo {
                let s = if has_sapka { sapkasiz(w) } else { w.clone() };
                if has_apo {
                    self.duz
                        .push(s.chars().filter(|c| !matches!(c, '\'' | '’')).collect());
                } else {
                    self.duz.push(s);
                }
            } else {
                self.duz.push(w.clone());
            }
        }
        self.turler.clear();
        self.turler.reserve(adaylar.len());
        self.sozluk_turleri.clear();
        self.sozluk_turleri.reserve(adaylar.len());
        let toplam_aday: usize = adaylar.iter().map(Vec::len).sum();
        self.kesimler.clear();
        self.kesimler.reserve(toplam_aday);
        self.kesim_bas.clear();
        self.kesim_bas.reserve(adaylar.len() + 1);

        let sozluk_oku = |kok: &str, karma: Option<u64>| -> u32 {
            let base_mask = match lexicon {
                Some(lex) => lex.verified_pos_mask(kok),
                None => CompiledLexicon::embedded().verified_pos_mask(kok),
            };
            match ek_sozluk {
                Some(ek) => {
                    base_mask
                        | ek.get(&karma.unwrap_or_else(|| fx(kok)))
                            .copied()
                            .unwrap_or(0)
                }
                None => base_mask,
            }
        };
        for (i, ad) in adaylar.iter().enumerate() {
            self.kesim_bas.push(self.kesimler.len() as u32);
            let duz = self.duz[i].as_str();
            let duz_mask = sozluk_oku(duz, None);
            self.sozluk_turleri.push(duz_mask);
            let mut m = 0u64;
            if self.buyuk[i] && (duz_mask & ((1 << 2) | (1 << 3))) != 0 {
                m |= 1u64 << 50;
            }
            let mut son_kok: Option<(&str, u32)> = None;
            let coklu = ad.len() > 1;
            for (j, x) in ad.iter().enumerate() {
                let kok_karma = if coklu || ek_sozluk.is_some() {
                    fx(&x.root)
                } else {
                    0
                };
                let xt = tur_no(x.pos);
                let kok_sozluk = if let Some((pk, pm)) = son_kok
                    && pk == x.root.as_str()
                {
                    pm
                } else if x.root == duz {
                    son_kok = Some((x.root.as_str(), duz_mask));
                    duz_mask
                } else {
                    let mask = sozluk_oku(&x.root, Some(kok_karma));
                    son_kok = Some((x.root.as_str(), mask));
                    mask
                };
                let aday_sozlukte = (kok_sozluk & (1u32 << xt)) != 0;
                let mut ayni_lemma_kaynak: Option<&Analysis> = None;
                let mut herhangi_kaynak: Option<&Analysis> = None;
                if coklu {
                    let x_len = x.morphemes.len();
                    for b in ad {
                        let b_len = b.morphemes.len();
                        if b_len > x_len
                            && b.morphemes[b_len - x_len..]
                                .iter()
                                .zip(&x.morphemes)
                                .all(|(e1, e2)| e1.id == e2.id)
                        {
                            if herhangi_kaynak.is_none() {
                                herhangi_kaynak = Some(b);
                            }
                            if b.dictionary_form == x.dictionary_form {
                                ayni_lemma_kaynak = Some(b);
                                break;
                            }
                        }
                    }
                }
                let son_sentetik = j + 1 == ad.len()
                    && coklu
                    && x.morphemes.is_empty()
                    && x.root == duz
                    && !aday_sozlukte;
                if !son_sentetik {
                    let (kst, udt, cekim, has_pass, has_deriv) = upos_turler_ozeti(x);
                    m |= 1u64 << kst;
                    if ayni_lemma_kaynak.is_none() {
                        m |= 1u64 << (20 + udt);
                        if has_pass {
                            m |= 1u64 << 40;
                        }
                        let ozel_kucuk =
                            !self.buyuk[i] && matches!(x.pos, Pos::ProperNoun | Pos::Abbreviation);
                        if !has_deriv && aday_sozlukte && xt != 5 && !ozel_kucuk {
                            m |= 1u64 << 41;
                        }
                        if (cekim & 2) != 0 && matches!(kst, 1..=3) {
                            m |= 1u64 << 42;
                        }
                        if let Some(son_id) = x.morphemes.last().map(|e| e.id) {
                            let hk = hal_kodu_id(son_id);
                            if hk != 0 {
                                m |= 1u64 << (42 + hk);
                            }
                        }
                        if self.buyuk[i] && (kok_sozluk & ((1 << 2) | (1 << 3))) != 0 {
                            m |= 1u64 << 50;
                        }
                    }
                }

                if coklu {
                    // Adayın kendisinden daha derin olan kaynak analizi bulup kesilen ekleri kaydet.
                    let kaynak = ayni_lemma_kaynak.or(herhangi_kaynak);
                    let (kesilen, derin_tur, kesilen_say, kesilen_sinif) = match kaynak {
                        Some(b) => {
                            let fark = b.morphemes.len() - x.morphemes.len();
                            let sinif = b.morphemes[..fark]
                                .iter()
                                .fold(0u8, |s, e| s | ek_sinifi_id(e.id));
                            (
                                b.morphemes[fark - 1].id.fx_hash(),
                                tur_no(b.pos) as u8,
                                fark.min(4) as u8,
                                sinif,
                            )
                        }
                        None => (EKSIZ, xt as u8, 0, 0),
                    };
                    self.kesimler.push(KesimOzeti {
                        kok_karma,
                        kesilen,
                        ek_say: x.morphemes.len().min(u16::MAX as usize) as u16,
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
        kok: &str,
        kok_karma: u64,
        ek_say: usize,
        tur: u64,
    ) -> (u64, u64, u64, u64, bool) {
        self.kesim_bul_hizli(i, None, kok, kok_karma, ek_say, tur)
    }

    /// O(1) aday dizini ipucu (`hint_j`) ile kesim noktası özeti araması; uyuşmazsa doğrusal
    /// taramaya düşerek `kesim_bul` ile bit-birebir sonucu garanti eder.
    #[inline]
    pub(super) fn kesim_bul_hizli(
        &self,
        i: usize,
        hint_j: Option<usize>,
        kok: &str,
        kok_karma: u64,
        ek_say: usize,
        tur: u64,
    ) -> (u64, u64, u64, u64, bool) {
        if let Some(&bas) = self.kesim_bas.get(i)
            && let Some(&bitis) = self.kesim_bas.get(i + 1)
        {
            let ek_u16 = ek_say.min(u16::MAX as usize) as u16;
            let tur_u8 = tur as u8;
            if let Some(dilim) = self.kesimler.get(bas as usize..bitis as usize) {
                if let Some(j) = hint_j
                    && let Some(k) = dilim.get(j)
                    && k.kok_karma == kok_karma
                    && k.ek_say == ek_u16
                    && k.tur == tur_u8
                {
                    return (
                        k.kesilen,
                        u64::from(k.derin_tur),
                        u64::from(k.kesilen_say),
                        u64::from(k.kesilen_sinif),
                        k.sozlukte,
                    );
                }
                for k in dilim {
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
        }
        let maske = self.verified_pos_mask(kok, kok_karma);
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

fn aday_kisi(a: &Analysis, st: u64) -> u8 {
    for e in a.morphemes.iter().rev() {
        match e.id {
            MorphemeId::A1sg => return 1,
            MorphemeId::A2sg => return 2,
            MorphemeId::A1pl => return 4,
            MorphemeId::A2pl => return 5,
            MorphemeId::A3pl if st == 5 => return 6,
            MorphemeId::A3sg => return 3,
            _ => {}
        }
    }
    if st == 5 {
        if a.morphemes.is_empty() {
            2 // 2. tekil emir (`gel`, `al`, `bak`)
        } else {
            3 // 3. tekil çekimli fiil (`aldı`, `gitti`, `geliyor`)
        }
    } else {
        0
    }
}

fn aday_baglami_hesapla<A: AsRef<[Analysis]>>(c: &Cumle, adaylar: &[A]) -> AdayBaglami {
    let n = adaylar.len();
    let mut maske = vec![0u16; n];
    for (j, ad_ref) in adaylar.iter().enumerate() {
        let ad = ad_ref.as_ref();
        if ad.is_empty() {
            continue;
        }
        let mut m = M_SADECE_FIIL;
        let mut ortak_kisi: Option<u8> = None;
        for a in ad {
            let (st, cek) = aday_st_cek(a);
            if st == 5 {
                m |= M_FIIL_VAR;
                if !a.morphemes.iter().any(|e| e.id == MorphemeId::Pass) {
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
