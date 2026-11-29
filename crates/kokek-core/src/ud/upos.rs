//! Feature-gated (`ud`) Universal Dependencies zero-copy UPOS model (`data/upos.kkm1`,
//! CC BY-SA 4.0) and full sentence reading ([`Reading`]).

use std::cell::RefCell;
use std::hash::Hasher;
use std::sync::{Arc, OnceLock};

use crate::automaton::Analysis;
use crate::disambig::context::{
    compute_word_turler_kesimler, son_234_hashes, soru_eki_mi, zamir_sinifi_kucuk,
};
use crate::disambig::features::{
    UposTokenInfo, lemma_static_keys, noktalama_sinifi, sekil, son_harfler, upos_analiz_tam_hizli,
    upos_emisyon_v2_static_keys,
};
use crate::disambig::kkm1::{KKM1_HEADER_SIZE, QuantType};
use crate::disambig::viterbi::{FastAdayOzeti, LemmaCandPre, tekli_static_keys};
use crate::disambig::{Cumle, ModelKind, QuantizedModel, QuantizedUposModel, UPOS_SCHEMA_HASH};
use crate::error::{KokekError, Result};
use crate::lexicon::binutil::AlignedBytes;
use crate::lexicon::{FxHasher, LexiconView, fx};
use crate::phonology::{kucult, sapkali_var_mi, sapkasiz};
use crate::types::{Pos, UposTag};

pub use crate::disambig::{
    UPOS, UPOS_VITERBI_BEAM, UposCumleOzeti, UposModel, compact_ud_feats, ozellikler_lemma,
    upos_anahtar, upos_ozellikleri, upos_ozellikleri_emisyon, upos_ozellikleri_emisyon_v2,
    upos_ozellikleri_gecis1, upos_ozellikleri_gecis1_v2, upos_ozellikleri_gecis2,
    upos_ozellikleri_gecis2_v2, upos_ozellikleri_v2,
};

use super::{
    LemmaDelta, lemma_adaylari_pos_koru, lemma_adaylari_pos_koru_delta, pos_compatible,
    upos_uyumlu_sec,
};

/// Static 8-byte aligned embedded `data/upos.kkm1` image (CC BY-SA 4.0, zero heap allocs).
static EMBEDDED_UPOS_BYTES: AlignedBytes<{ include_bytes!("../../../../data/upos.kkm1").len() }> =
    AlignedBytes(*include_bytes!("../../../../data/upos.kkm1"));

// Compile-time structural guard on the embedded binary image.
const _: () = {
    let b = EMBEDDED_UPOS_BYTES.as_bytes();
    assert!(b.len() >= KKM1_HEADER_SIZE);
    assert!(b[0] == b'K' && b[1] == b'K' && b[2] == b'M' && b[3] == b'1');
    assert!(b[4] == 1 && b[5] == 0);
    assert!(b[6] == ModelKind::Upos as u8);
};

/// Full sentence reading returned by [`crate::Analyzer::disambiguate_full`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Reading {
    /// UPOS-aligned morphological analysis (deepest dictionary root); `None` when unanalyzable.
    pub analysis: Option<Analysis>,
    /// UD-style lexicalized lemma candidate (`root` holds the UD lemma).
    pub lemma: Option<Analysis>,
    /// Universal Dependencies v2 part-of-speech tag.
    pub upos: UposTag,
}

/// Backward-compatible Turkish type alias for [`Reading`].
pub type Okuma = Reading;

/// Fallible zero-copy accessor for the embedded `data/upos.kkm1` model.
pub(crate) fn try_embedded_upos() -> Result<&'static QuantizedUposModel> {
    static EMBEDDED: OnceLock<Result<QuantizedUposModel>> = OnceLock::new();
    let res = EMBEDDED.get_or_init(|| {
        QuantizedUposModel::from_static_verified(EMBEDDED_UPOS_BYTES.as_bytes(), UPOS_SCHEMA_HASH)
    });
    match res {
        Ok(model) => Ok(model),
        Err(_) => match QuantizedUposModel::from_static_verified(
            EMBEDDED_UPOS_BYTES.as_bytes(),
            UPOS_SCHEMA_HASH,
        ) {
            Err(err) => Err(err),
            Ok(_) => Err(KokekError::InvalidLayout {
                format: "KKM1",
                detail: "embedded UPOS model initialization failed",
            }),
        },
    }
}

/// Gömülü sıfır kopyalı UPOS modeli (`data/upos.kkm1`, CC BY-SA 4.0).
#[inline]
pub(crate) fn upos_modeli() -> &'static QuantizedUposModel {
    static EMPTY: OnceLock<QuantizedUposModel> = OnceLock::new();
    match try_embedded_upos() {
        Ok(model) => model,
        Err(_) => EMPTY.get_or_init(QuantizedUposModel::empty),
    }
}

/// Sınırlı (azami 4.096 yuva, 2. görülme kabul politikası + sıfır-klonlu kuyruk lemma depolaması
/// ile tek-geçişli hapax kirletmesiz ve düşük RSS'li) iş-parçacığı yerel UD kelime önbelleği.
/// `(sözlük, overlay, secim/lemma/upos model imzaları)` anahtarı tablo düzeyinde tutulur;
/// `CacheConfig::Disabled` veya `F32` modellerde devreye girmez ve çıktı `cumle_tam_sec_pos_koru`
/// ile %100 bit-birebir aynıdır.
const UD_CACHE_MAX_CAP: usize = 4096;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct UdCacheKey {
    base_lexicon_id: u64,
    overlay_version: u64,
    secim_sig: u64,
    lemma_sig: u64,
    upos_sig: u64,
}

#[derive(Clone, Copy)]
struct UposPairCache {
    kok_idx: u8,
    lemma_idx: u8,
    info: UposTokenInfo,
    scores: [i32; 17],
}

#[derive(Clone, Copy)]
struct UdWordMeta {
    parca: [u64; 4],
    w5: u64,
    buyuk: bool,
    sekil: u8,
    char_len: u8,
    punct_cls: u8,
    propn_tier_duz: u8,
    soru_eki: bool,
    zamir_sinifi: u8,
    sozluk_mask: u32,
    turler_mask: u64,
}

enum CachedLemmaStore {
    /// `adaylar` ile birebir özdeş (0 ek bellek).
    Identical,
    /// `adaylar` + yalnızca yeni türetilen ek adaylar (`adaylar` hiç klonlanmadı).
    AppendOnly(Box<[Analysis]>),
    /// `adaylar` içinde yineleme bulunduğundan tam özel liste.
    Replaced(Box<[Analysis]>),
}

struct UdWordEntry {
    adaylar: Arc<Vec<Analysis>>,
    lemma_store: CachedLemmaStore,
    duz: Box<str>,
    meta: UdWordMeta,
    secim_pre: Box<[(FastAdayOzeti, i32)]>,
    lemma_pre: Box<[LemmaCandPre]>,
}

impl UdWordEntry {
    #[inline]
    fn lemma_slices(&self) -> (&[Analysis], &[Analysis]) {
        match &self.lemma_store {
            CachedLemmaStore::Identical => (self.adaylar.as_slice(), &[]),
            CachedLemmaStore::AppendOnly(extra) => (self.adaylar.as_slice(), extra),
            CachedLemmaStore::Replaced(full) => (full, &[]),
        }
    }
}

#[derive(Clone, Copy)]
enum EphLemmaStore {
    Identical,
    AppendOnly(usize, usize),
    Replaced(usize, usize),
}

struct EphemeralUdWord {
    adaylar: Arc<Vec<Analysis>>,
    lemma_store: EphLemmaStore,
    duz_range: (usize, usize),
    meta: UdWordMeta,
    secim_range: (usize, usize),
    lemma_range: (usize, usize),
}

impl EphemeralUdWord {
    #[inline]
    fn lemma_slices<'a>(&'a self, extra_buf: &'a [Analysis]) -> (&'a [Analysis], &'a [Analysis]) {
        match self.lemma_store {
            EphLemmaStore::Identical => (self.adaylar.as_slice(), &[]),
            EphLemmaStore::AppendOnly(s, e) => (self.adaylar.as_slice(), &extra_buf[s..e]),
            EphLemmaStore::Replaced(s, e) => (&extra_buf[s..e], &[]),
        }
    }
}

enum SentEntryRef {
    Cached(Arc<UdWordEntry>),
    Ephemeral(usize),
}

#[derive(Default)]
struct UdCacheSlot {
    karma: u64,
    uzunluk: u8,
    anahtar: [u8; 32],
    entry: Option<Arc<UdWordEntry>>,
    upos_pair: Option<UposPairCache>,
}

impl UdCacheSlot {
    #[inline]
    fn matches(&self, karma: u64, baytlar: &[u8]) -> bool {
        self.entry.is_some()
            && self.karma == karma
            && self.uzunluk as usize == baytlar.len()
            && &self.anahtar[..baytlar.len()] == baytlar
    }

    #[inline]
    fn store(&mut self, karma: u64, baytlar: &[u8], entry: Arc<UdWordEntry>) {
        self.karma = karma;
        self.uzunluk = baytlar.len() as u8;
        self.anahtar[..baytlar.len()].copy_from_slice(baytlar);
        self.entry = Some(entry);
        self.upos_pair = None;
    }
}

struct UdWordTable {
    key: UdCacheKey,
    slots: Box<[UdCacheSlot]>,
}

impl UdWordTable {
    fn new(key: UdCacheKey, cap: usize) -> Self {
        let slots = (0..cap)
            .map(|_| UdCacheSlot::default())
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self { key, slots }
    }

    fn reset(&mut self, key: UdCacheKey) {
        self.key = key;
        for s in self.slots.iter_mut() {
            s.entry = None;
            s.upos_pair = None;
        }
    }
}

#[derive(Default)]
struct UdSentScratch {
    buyuk: Vec<bool>,
    parca: Vec<[u64; 4]>,
    w5: Vec<u64>,
    turler: Vec<u64>,
    sozluk_turleri: Vec<u32>,
    sekiller: Vec<u8>,
    char_len: Vec<u8>,
    zamir: Vec<u8>,
    soru_flags: Vec<bool>,
    zamir_siniflari: Vec<u8>,
    utokens: Vec<UposTokenInfo>,
    static_emit: Vec<[i32; 17]>,
    slot_meta: Vec<(Option<usize>, u64)>,
    kesimler: Vec<crate::disambig::context::KesimOzeti>,
    tmp_lemmas: Vec<Analysis>,
    eph_duz: String,
    eph_secim: Vec<(FastAdayOzeti, i32)>,
    eph_lemma: Vec<LemmaCandPre>,
    eph_extra_lemmas: Vec<Analysis>,
    eph_entries: Vec<EphemeralUdWord>,
    sent_entries: Vec<SentEntryRef>,
}

thread_local! {
    static UD_WORD_CACHE: RefCell<Option<UdWordTable>> = const { RefCell::new(None) };
    static UD_SENT_SCRATCH: RefCell<UdSentScratch> = RefCell::new(UdSentScratch::default());
}

#[inline]
fn upos_uyumlu_sec_ref(
    chosen: &Analysis,
    adaylar: &[Analysis],
    k_idx: usize,
    upos: UposTag,
) -> Analysis {
    if pos_compatible(chosen.derived_pos(), upos) {
        return chosen.clone();
    }
    if let Some(u) = adaylar
        .iter()
        .enumerate()
        .find(|&(j, a)| {
            j != k_idx && a.root == chosen.root && pos_compatible(a.derived_pos(), upos)
        })
        .map(|(_, a)| a)
    {
        return u.clone();
    }
    if pos_compatible(chosen.pos, upos) {
        return chosen.clone();
    }
    adaylar
        .iter()
        .enumerate()
        .find(|&(j, a)| j != k_idx && a.root == chosen.root && pos_compatible(a.pos, upos))
        .map_or_else(|| chosen.clone(), |(_, a)| a.clone())
}

#[inline]
fn ud_cache_hash(key: UdCacheKey, baytlar: &[u8]) -> u64 {
    let mut h = FxHasher::default();
    let mix = key.base_lexicon_id
        ^ key.overlay_version.rotate_left(17)
        ^ key.secim_sig.rotate_left(7)
        ^ key.lemma_sig.rotate_left(23)
        ^ key.upos_sig.rotate_left(41);
    h.write_u64(mix);
    h.write(baytlar);
    h.finish()
}

#[allow(clippy::too_many_arguments)]
fn build_upos_token_info(
    adaylar: &[Analysis],
    lemma_base: &[Analysis],
    lemma_extra: &[Analysis],
    duz: &str,
    meta: &UdWordMeta,
    k_opt: Option<usize>,
    l_opt: Option<usize>,
    lex: LexiconView<'_>,
) -> UposTokenInfo {
    let ka = k_opt.and_then(|k| adaylar.get(k));
    let (
        kt,
        kst,
        udt,
        fiilimsi,
        cekim,
        ks_len,
        son_yapim,
        kson,
        kson2,
        kr,
        kd,
        ud_feats,
        kok_sozluk_mask,
        propn_tier,
    ) = match ka {
        Some(a) => {
            let (kt, kst, udt, fl, ck, ks, sy, kson, kson2, kr, kd, uf) = upos_analiz_tam_hizli(a);
            let same_duz = duz == a.root.as_str();
            let ksm = if same_duz {
                meta.sozluk_mask
            } else {
                lex.verified_pos_mask(&a.root)
            };
            let pt = if meta.buyuk {
                if same_duz {
                    meta.propn_tier_duz
                } else {
                    meta.propn_tier_duz
                        .max(lex.root_tier(&a.root, Pos::ProperNoun))
                }
            } else {
                0
            };
            (
                kt, kst, udt, fl, ck, ks, sy, kson, kson2, kr, kd, uf, ksm, pt,
            )
        }
        None => (
            0,
            0,
            0,
            0,
            0,
            7,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            if meta.buyuk { meta.propn_tier_duz } else { 0 },
        ),
    };

    let (lt, lst, ludt, l_ud_feats, lr, lson, l_same_root) = match l_opt.and_then(|l| {
        if l < lemma_base.len() {
            Some(&lemma_base[l])
        } else {
            lemma_extra.get(l - lemma_base.len())
        }
    }) {
        Some(la) => {
            let same_analysis = ka.is_some_and(|k_a| {
                k_a.pos == la.pos
                    && k_a.morphemes.len() == la.morphemes.len()
                    && k_a.root == la.root
                    && k_a
                        .morphemes
                        .iter()
                        .zip(&la.morphemes)
                        .all(|(e1, e2)| e1.id == e2.id)
            });
            if same_analysis {
                (kt, kst, udt, ud_feats, kr, kson, 2u8)
            } else {
                let (lt, lst, ludt, _, _, _, _, lson, _, lr, _, luf) = upos_analiz_tam_hizli(la);
                let same = match ka {
                    Some(k_a) if k_a.root == la.root => 2u8,
                    Some(_) => 1u8,
                    None => 0u8,
                };
                (lt, lst, ludt, luf, lr, lson, same)
            }
        }
        None => (0, 0, 0, 0, 0, 0, 0),
    };

    UposTokenInfo {
        kt,
        kst,
        udt,
        fiilimsi,
        cekim,
        ks: ks_len,
        bi: meta.sekil,
        punct_cls: meta.punct_cls,
        propn_tier,
        lt,
        lst,
        ludt,
        l_same_root,
        ud_feats,
        l_ud_feats,
        sozluk_mask: meta.sozluk_mask,
        kok_sozluk_mask,
        son_yapim,
        kson,
        kson2,
        kr,
        kd,
        lr,
        lson,
    }
}

#[inline]
fn normalize_word_for_ud(
    word: &str,
) -> (String, [u64; 4], u64, bool, u8, u8, u8, bool, u8, String) {
    let kucuk = kucult(word);
    let buyuk = word.chars().next().is_some_and(char::is_uppercase);
    let parca = son_234_hashes(&kucuk);
    let w5 = fx(son_harfler(&kucuk, 5));
    let char_len = if kucuk.is_ascii() {
        kucuk.len().min(255) as u8
    } else {
        kucuk.chars().count().min(255) as u8
    };
    let sek = sekil(word) as u8;
    let punct_cls = if sek == 2 { noktalama_sinifi(word) } else { 0 };
    let soru_eki = soru_eki_mi(&kucuk);
    let zamir_sinifi = zamir_sinifi_kucuk(&kucuk);

    let kucuk_sapkasiz = if sapkali_var_mi(&kucuk) {
        sapkasiz(&kucuk)
    } else {
        kucuk
    };
    let has_apo = kucuk_sapkasiz
        .as_bytes()
        .iter()
        .any(|&b| b == b'\'' || b == 0xE2)
        && kucuk_sapkasiz.chars().any(|c| matches!(c, '\'' | '’'));
    let duz_str = if has_apo {
        kucuk_sapkasiz
            .chars()
            .filter(|c| !matches!(c, '\'' | '’'))
            .collect()
    } else {
        String::new()
    };
    (
        kucuk_sapkasiz,
        parca,
        w5,
        buyuk,
        sek,
        char_len,
        punct_cls,
        soru_eki,
        zamir_sinifi,
        duz_str,
    )
}

#[allow(clippy::too_many_arguments)]
fn compute_ud_word_entry(
    word: &str,
    adaylar: Arc<Vec<Analysis>>,
    lex: LexiconView<'_>,
    analysis_model: &QuantizedModel,
    lemma_model: &QuantizedModel,
    kesimler: &mut Vec<crate::disambig::context::KesimOzeti>,
    tmp_lemmas: &mut Vec<Analysis>,
) -> UdWordEntry {
    let (
        kucuk_sapkasiz,
        parca,
        w5,
        buyuk,
        sek,
        char_len,
        punct_cls,
        soru_eki,
        zamir_sinifi,
        duz_apo,
    ) = normalize_word_for_ud(word);
    let duz_slice: &str = if duz_apo.is_empty() {
        &kucuk_sapkasiz
    } else {
        &duz_apo
    };

    tmp_lemmas.clear();
    let delta =
        lemma_adaylari_pos_koru_delta(word, &kucuk_sapkasiz, duz_slice, &adaylar, tmp_lemmas);
    let (lemma_base, lemma_extra): (&[Analysis], &[Analysis]) = match delta {
        LemmaDelta::Identical => (adaylar.as_slice(), &[]),
        LemmaDelta::AppendOnly => (adaylar.as_slice(), tmp_lemmas.as_slice()),
        LemmaDelta::Replaced => (tmp_lemmas.as_slice(), &[]),
    };

    kesimler.clear();
    let (sozluk_mask, turler_mask) = compute_word_turler_kesimler(
        duz_slice,
        buyuk,
        lemma_base,
        lemma_extra,
        Some(lex),
        None,
        kesimler,
    );

    let propn_tier_duz = if buyuk {
        lex.root_tier(duz_slice, Pos::ProperNoun)
    } else {
        0
    };

    let compute_secim_static = adaylar.len() > 1;
    let secim_pre: Box<[(FastAdayOzeti, i32)]> = if adaylar.is_empty() {
        Box::new([])
    } else {
        adaylar
            .iter()
            .map(|a| {
                let oz = FastAdayOzeti::cikar(a);
                let sq = if compute_secim_static {
                    let keys = tekli_static_keys(parca[0], parca[2], &oz);
                    analysis_model.sum_quantized_i16(&keys)
                } else {
                    0
                };
                (oz, sq)
            })
            .collect()
    };

    let lemma_total = lemma_base.len() + lemma_extra.len();
    let lemma_pre: Box<[LemmaCandPre]> = if lemma_total > 1 {
        let bt = turler_mask & 0xfffff;
        let kc = usize::from(char_len);
        lemma_base
            .iter()
            .chain(lemma_extra.iter())
            .enumerate()
            .map(|(j, a)| {
                let kes = kesimler[j];
                let (keys, t, r, son, k) = lemma_static_keys(
                    parca,
                    bt,
                    kc,
                    duz_slice,
                    a,
                    kes.kesilen,
                    u64::from(kes.derin_tur),
                    u64::from(kes.kesilen_say),
                    u64::from(kes.kesilen_sinif),
                    kes.sozlukte,
                );
                let static_q = lemma_model.sum_quantized_i16(&keys);
                LemmaCandPre {
                    t,
                    k,
                    r,
                    son,
                    static_q,
                }
            })
            .collect()
    } else {
        Box::new([])
    };

    let lemma_store = match delta {
        LemmaDelta::Identical => CachedLemmaStore::Identical,
        LemmaDelta::AppendOnly => {
            CachedLemmaStore::AppendOnly(tmp_lemmas.drain(..).collect::<Box<[Analysis]>>())
        }
        LemmaDelta::Replaced => {
            CachedLemmaStore::Replaced(tmp_lemmas.drain(..).collect::<Box<[Analysis]>>())
        }
    };

    let duz_owned = if duz_apo.is_empty() {
        kucuk_sapkasiz
    } else {
        duz_apo
    };

    UdWordEntry {
        adaylar,
        lemma_store,
        duz: duz_owned.into_boxed_str(),
        meta: UdWordMeta {
            parca,
            w5,
            buyuk,
            sekil: sek,
            char_len,
            punct_cls,
            propn_tier_duz,
            soru_eki,
            zamir_sinifi,
            sozluk_mask,
            turler_mask,
        },
        secim_pre,
        lemma_pre,
    }
}

/// İlk görülme (hapax) kelimeler için sıfır `Arc` / sıfır `Box` / sıfır `adaylar` klonlu geçici
/// kayıt üretir; tüm ara tamponlar `scratch` içinde cümleler arası yeniden kullanılır.
fn push_ephemeral_ud_word(
    word: &str,
    adaylar: Arc<Vec<Analysis>>,
    lex: LexiconView<'_>,
    analysis_model: &QuantizedModel,
    lemma_model: &QuantizedModel,
    scratch: &mut UdSentScratch,
) -> usize {
    let (
        kucuk_sapkasiz,
        parca,
        w5,
        buyuk,
        sek,
        char_len,
        punct_cls,
        soru_eki,
        zamir_sinifi,
        duz_apo,
    ) = normalize_word_for_ud(word);
    let duz_slice: &str = if duz_apo.is_empty() {
        &kucuk_sapkasiz
    } else {
        &duz_apo
    };

    let extra_start = scratch.eph_extra_lemmas.len();
    let delta = lemma_adaylari_pos_koru_delta(
        word,
        &kucuk_sapkasiz,
        duz_slice,
        &adaylar,
        &mut scratch.eph_extra_lemmas,
    );
    let extra_end = scratch.eph_extra_lemmas.len();
    let lemma_store = match delta {
        LemmaDelta::Identical => EphLemmaStore::Identical,
        LemmaDelta::AppendOnly => EphLemmaStore::AppendOnly(extra_start, extra_end),
        LemmaDelta::Replaced => EphLemmaStore::Replaced(extra_start, extra_end),
    };
    let (lemma_base, lemma_extra): (&[Analysis], &[Analysis]) = match lemma_store {
        EphLemmaStore::Identical => (adaylar.as_slice(), &[]),
        EphLemmaStore::AppendOnly(s, e) => (adaylar.as_slice(), &scratch.eph_extra_lemmas[s..e]),
        EphLemmaStore::Replaced(s, e) => (&scratch.eph_extra_lemmas[s..e], &[]),
    };

    scratch.kesimler.clear();
    let (sozluk_mask, turler_mask) = compute_word_turler_kesimler(
        duz_slice,
        buyuk,
        lemma_base,
        lemma_extra,
        Some(lex),
        None,
        &mut scratch.kesimler,
    );

    let propn_tier_duz = if buyuk {
        lex.root_tier(duz_slice, Pos::ProperNoun)
    } else {
        0
    };

    let duz_start = scratch.eph_duz.len();
    scratch.eph_duz.push_str(duz_slice);
    let duz_end = scratch.eph_duz.len();

    let secim_start = scratch.eph_secim.len();
    let compute_secim_static = adaylar.len() > 1;
    for a in adaylar.iter() {
        let oz = FastAdayOzeti::cikar(a);
        let sq = if compute_secim_static {
            let keys = tekli_static_keys(parca[0], parca[2], &oz);
            analysis_model.sum_quantized_i16(&keys)
        } else {
            0
        };
        scratch.eph_secim.push((oz, sq));
    }
    let secim_end = scratch.eph_secim.len();

    let lemma_start = scratch.eph_lemma.len();
    if lemma_base.len() + lemma_extra.len() > 1 {
        let bt = turler_mask & 0xfffff;
        let kc = usize::from(char_len);
        for (j, a) in lemma_base.iter().chain(lemma_extra.iter()).enumerate() {
            let kes = scratch.kesimler[j];
            let (keys, t, r, son, k) = lemma_static_keys(
                parca,
                bt,
                kc,
                duz_slice,
                a,
                kes.kesilen,
                u64::from(kes.derin_tur),
                u64::from(kes.kesilen_say),
                u64::from(kes.kesilen_sinif),
                kes.sozlukte,
            );
            let static_q = lemma_model.sum_quantized_i16(&keys);
            scratch.eph_lemma.push(LemmaCandPre {
                t,
                k,
                r,
                son,
                static_q,
            });
        }
    }
    let lemma_end = scratch.eph_lemma.len();

    let idx = scratch.eph_entries.len();
    scratch.eph_entries.push(EphemeralUdWord {
        adaylar,
        lemma_store,
        duz_range: (duz_start, duz_end),
        meta: UdWordMeta {
            parca,
            w5,
            buyuk,
            sekil: sek,
            char_len,
            punct_cls,
            propn_tier_duz,
            soru_eki,
            zamir_sinifi,
            sozluk_mask,
            turler_mask,
        },
        secim_range: (secim_start, secim_end),
        lemma_range: (lemma_start, lemma_end),
    });
    idx
}

/// Önbellekli sıfır-klonlu tam UD okuma (`secim → lemma → upos` kaskadı, `I16Linear` + `ThreadLocal`).
/// 2. görülme kabul politikası ile tek-geçişli (hapax) kelimeler önbelleği kirletmez ve sıfır
/// `Arc`/`Box` ayırmasıyla geçici tamponlarda işlenir; çıktı `cumle_tam_sec_pos_koru` ile %100
/// bit-birebir aynıdır.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cumle_tam_sec_pos_koru_cached(
    kelimeler: &[&str],
    base_lexicon_id: u64,
    overlay_version: u64,
    tl_cap: usize,
    lex: LexiconView<'_>,
    analysis_model: &QuantizedModel,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
    mut analyze_shared_with_hit: impl FnMut(&str) -> (Arc<Vec<Analysis>>, bool),
) -> Vec<Reading> {
    let n = kelimeler.len();
    if n == 0 {
        return Vec::new();
    }
    if analysis_model.header().quant_type != QuantType::I16Linear
        || lemma_model.header().quant_type != QuantType::I16Linear
        || upos_model.header().quant_type != QuantType::I16Linear
    {
        let adaylar: Vec<Vec<Analysis>> = kelimeler
            .iter()
            .map(|w| analyze_shared_with_hit(w).0.as_ref().clone())
            .collect();
        return cumle_tam_sec_pos_koru(
            kelimeler,
            adaylar,
            lex,
            analysis_model,
            lemma_model,
            upos_model,
        );
    }

    let cap = tl_cap
        .clamp(16, UD_CACHE_MAX_CAP)
        .next_power_of_two()
        .min(UD_CACHE_MAX_CAP);
    let mask = cap - 1;
    let key = UdCacheKey {
        base_lexicon_id,
        overlay_version,
        secim_sig: analysis_model.model_signature(),
        lemma_sig: lemma_model.model_signature(),
        upos_sig: upos_model.model_signature(),
    };

    let mut scratch = UD_SENT_SCRATCH.with(|s| {
        s.try_borrow_mut()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    });
    scratch.slot_meta.clear();
    scratch.slot_meta.reserve(n);
    scratch.eph_duz.clear();
    scratch.eph_secim.clear();
    scratch.eph_lemma.clear();
    scratch.eph_extra_lemmas.clear();
    scratch.eph_entries.clear();
    scratch.sent_entries.clear();
    scratch.sent_entries.reserve(n);

    UD_WORD_CACHE.with(|huc| {
        if let Ok(mut opt) = huc.try_borrow_mut() {
            if opt.as_ref().is_none_or(|t| t.slots.len() < cap) {
                *opt = Some(UdWordTable::new(key, cap));
            } else if let Some(t) = opt.as_mut()
                && t.key != key
            {
                t.reset(key);
            }
            if let Some(table) = opt.as_mut() {
                let tablo = &mut table.slots;
                for &w in kelimeler {
                    let baytlar = w.as_bytes();
                    if baytlar.is_empty() || baytlar.len() > 32 {
                        let (ad, _) = analyze_shared_with_hit(w);
                        let eidx = push_ephemeral_ud_word(
                            w,
                            ad,
                            lex,
                            analysis_model,
                            lemma_model,
                            &mut scratch,
                        );
                        scratch.sent_entries.push(SentEntryRef::Ephemeral(eidx));
                        scratch.slot_meta.push((None, 0));
                        continue;
                    }
                    let karma = ud_cache_hash(key, baytlar);
                    let idx = (karma as usize) & mask;
                    if let Some(slot) = tablo.get(idx)
                        && slot.matches(karma, baytlar)
                        && let Some(ref e) = slot.entry
                    {
                        scratch
                            .sent_entries
                            .push(SentEntryRef::Cached(Arc::clone(e)));
                        scratch.slot_meta.push((Some(idx), karma));
                        continue;
                    }
                    let (ad, seen_before) = analyze_shared_with_hit(w);
                    if seen_before {
                        let built = Arc::new(compute_ud_word_entry(
                            w,
                            ad,
                            lex,
                            analysis_model,
                            lemma_model,
                            &mut scratch.kesimler,
                            &mut scratch.tmp_lemmas,
                        ));
                        if let Some(slot) = tablo.get_mut(idx) {
                            slot.store(karma, baytlar, Arc::clone(&built));
                        }
                        scratch.sent_entries.push(SentEntryRef::Cached(built));
                        scratch.slot_meta.push((Some(idx), karma));
                    } else {
                        let eidx = push_ephemeral_ud_word(
                            w,
                            ad,
                            lex,
                            analysis_model,
                            lemma_model,
                            &mut scratch,
                        );
                        scratch.sent_entries.push(SentEntryRef::Ephemeral(eidx));
                        scratch.slot_meta.push((None, 0));
                    }
                }
            }
        }
    });

    if scratch.sent_entries.len() != n {
        scratch.sent_entries.clear();
        scratch.slot_meta.clear();
        scratch.eph_duz.clear();
        scratch.eph_secim.clear();
        scratch.eph_lemma.clear();
        scratch.eph_extra_lemmas.clear();
        scratch.eph_entries.clear();
        for &w in kelimeler {
            let (ad, _) = analyze_shared_with_hit(w);
            let eidx =
                push_ephemeral_ud_word(w, ad, lex, analysis_model, lemma_model, &mut scratch);
            scratch.sent_entries.push(SentEntryRef::Ephemeral(eidx));
            scratch.slot_meta.push((None, 0));
        }
    }

    scratch.buyuk.clear();
    scratch.parca.clear();
    scratch.w5.clear();
    scratch.turler.clear();
    scratch.sozluk_turleri.clear();
    scratch.sekiller.clear();
    scratch.char_len.clear();
    scratch.soru_flags.clear();
    scratch.zamir_siniflari.clear();

    let mut duz_refs: Vec<&str> = Vec::with_capacity(n);
    let mut secim_slices: Vec<&[(FastAdayOzeti, i32)]> = Vec::with_capacity(n);
    let mut lemma_slices: Vec<(&[Analysis], &[Analysis])> = Vec::with_capacity(n);
    let mut lemma_pre_slices: Vec<&[LemmaCandPre]> = Vec::with_capacity(n);

    for entry_ref in &scratch.sent_entries {
        match entry_ref {
            SentEntryRef::Cached(e) => {
                let m = &e.meta;
                scratch.buyuk.push(m.buyuk);
                scratch.parca.push(m.parca);
                scratch.w5.push(m.w5);
                scratch.turler.push(m.turler_mask);
                scratch.sozluk_turleri.push(m.sozluk_mask);
                scratch.sekiller.push(m.sekil);
                scratch.char_len.push(m.char_len);
                duz_refs.push(&e.duz);
                scratch.soru_flags.push(m.soru_eki);
                scratch.zamir_siniflari.push(m.zamir_sinifi);
                secim_slices.push(&e.secim_pre);
                lemma_slices.push(e.lemma_slices());
                lemma_pre_slices.push(&e.lemma_pre);
            }
            SentEntryRef::Ephemeral(eidx) => {
                let e = &scratch.eph_entries[*eidx];
                let m = &e.meta;
                scratch.buyuk.push(m.buyuk);
                scratch.parca.push(m.parca);
                scratch.w5.push(m.w5);
                scratch.turler.push(m.turler_mask);
                scratch.sozluk_turleri.push(m.sozluk_mask);
                scratch.sekiller.push(m.sekil);
                scratch.char_len.push(m.char_len);
                duz_refs.push(&scratch.eph_duz[e.duz_range.0..e.duz_range.1]);
                scratch.soru_flags.push(m.soru_eki);
                scratch.zamir_siniflari.push(m.zamir_sinifi);
                secim_slices.push(&scratch.eph_secim[e.secim_range.0..e.secim_range.1]);
                lemma_slices.push(e.lemma_slices(&scratch.eph_extra_lemmas));
                lemma_pre_slices.push(&scratch.eph_lemma[e.lemma_range.0..e.lemma_range.1]);
            }
        }
    }

    let c_shared = Cumle::from_ud_cached(
        kelimeler,
        std::mem::take(&mut scratch.buyuk),
        std::mem::take(&mut scratch.parca),
        std::mem::take(&mut scratch.w5),
        std::mem::take(&mut scratch.turler),
        std::mem::take(&mut scratch.sozluk_turleri),
        std::mem::take(&mut scratch.sekiller),
        std::mem::take(&mut scratch.char_len),
        duz_refs,
        std::mem::take(&mut scratch.zamir),
        &scratch.soru_flags,
        &scratch.zamir_siniflari,
        lex,
    );

    let ks = analysis_model.sec_viterbi_precomputed(&c_shared, &secim_slices);
    let ls = lemma_model.sec_lemma_precomputed(&c_shared, &lemma_slices, &lemma_pre_slices);

    // Tek `RefCell` ödüncünde hem `UposTokenInfo` hem durağan emisyon `[i32; 17]` vektörünü
    // önbellekten oku (isabetsizlikte yalnız seçilen `(ks[i], ls[i])` için hesapla ve kaydet).
    let ureader = upos_model.as_reader();
    scratch.utokens.clear();
    scratch.static_emit.clear();
    scratch.utokens.reserve(n);
    scratch.static_emit.reserve(n);

    UD_WORD_CACHE.with(|huc| {
        let mut guard = huc.try_borrow_mut().ok();
        let mut tablo_opt = guard
            .as_deref_mut()
            .and_then(Option::as_mut)
            .filter(|t| t.key == key)
            .map(|t| &mut t.slots);
        for i in 0..n {
            let k_tag = ks[i].map_or(u8::MAX, |k| k.min(254) as u8);
            let l_tag = ls[i].map_or(u8::MAX, |l| l.min(254) as u8);
            let (slot_idx_opt, karma) = scratch.slot_meta[i];
            let baytlar = kelimeler[i].as_bytes();
            if let (Some(tablo), Some(sidx)) = (tablo_opt.as_deref(), slot_idx_opt)
                && k_tag != 254
                && l_tag != 254
                && let Some(slot) = tablo.get(sidx)
                && slot.matches(karma, baytlar)
                && let Some(pair) = slot.upos_pair
                && pair.kok_idx == k_tag
                && pair.lemma_idx == l_tag
            {
                scratch.utokens.push(pair.info);
                scratch.static_emit.push(pair.scores);
                continue;
            }
            let (meta, info) = match &scratch.sent_entries[i] {
                SentEntryRef::Cached(e) => {
                    let (lb, le) = e.lemma_slices();
                    (
                        e.meta,
                        build_upos_token_info(
                            &e.adaylar, lb, le, &e.duz, &e.meta, ks[i], ls[i], lex,
                        ),
                    )
                }
                SentEntryRef::Ephemeral(eidx) => {
                    let e = &scratch.eph_entries[*eidx];
                    let (lb, le) = e.lemma_slices(&scratch.eph_extra_lemmas);
                    (
                        e.meta,
                        build_upos_token_info(
                            &e.adaylar,
                            lb,
                            le,
                            &scratch.eph_duz[e.duz_range.0..e.duz_range.1],
                            &e.meta,
                            ks[i],
                            ls[i],
                            lex,
                        ),
                    )
                }
            };
            let keys = upos_emisyon_v2_static_keys(
                meta.parca,
                meta.w5,
                meta.turler_mask,
                u64::from(meta.char_len.min(12)),
                &info,
            );
            let mut tmp = [0i32; 32];
            ureader.accumulate_i32_slice_32(&keys, &mut tmp);
            let mut sc = [0i32; 17];
            sc.copy_from_slice(&tmp[..17]);
            if let (Some(tablo), Some(sidx)) = (tablo_opt.as_deref_mut(), slot_idx_opt)
                && k_tag != 254
                && l_tag != 254
                && let Some(slot) = tablo.get_mut(sidx)
                && slot.matches(karma, baytlar)
            {
                slot.upos_pair = Some(UposPairCache {
                    kok_idx: k_tag,
                    lemma_idx: l_tag,
                    info,
                    scores: sc,
                });
            }
            scratch.utokens.push(info);
            scratch.static_emit.push(sc);
        }
    });

    let oz = UposCumleOzeti::from_tokens(std::mem::take(&mut scratch.utokens));
    let up = upos_model.sec_viterbi2_i16_precomputed(&c_shared, &oz, &scratch.static_emit);

    let (buyuk, parca, w5, turler, sozluk_turleri, sekiller, char_len, zamir) =
        c_shared.into_ud_buffers();
    scratch.buyuk = buyuk;
    scratch.parca = parca;
    scratch.w5 = w5;
    scratch.turler = turler;
    scratch.sozluk_turleri = sozluk_turleri;
    scratch.sekiller = sekiller;
    scratch.char_len = char_len;
    scratch.zamir = zamir;
    scratch.utokens = oz.tokens;

    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let upos = UposTag::from_index(up[i]).unwrap_or(UposTag::X);
        let (analysis, lemma) = match &scratch.sent_entries[i] {
            SentEntryRef::Cached(e) => {
                let analysis = ks[i].and_then(|k| {
                    let chosen = e.adaylar.get(k)?;
                    Some(upos_uyumlu_sec_ref(chosen, &e.adaylar, k, upos))
                });
                let (lb, le) = e.lemma_slices();
                let lemma = ls[i].and_then(|s| {
                    if s < lb.len() {
                        Some(lb[s].clone())
                    } else {
                        le.get(s - lb.len()).cloned()
                    }
                });
                (analysis, lemma)
            }
            SentEntryRef::Ephemeral(eidx) => {
                let e = &scratch.eph_entries[*eidx];
                let analysis = ks[i].and_then(|k| {
                    let chosen = e.adaylar.get(k)?;
                    Some(upos_uyumlu_sec_ref(chosen, &e.adaylar, k, upos))
                });
                let (lb, le) = e.lemma_slices(&scratch.eph_extra_lemmas);
                let lemma = ls[i].and_then(|s| {
                    if s < lb.len() {
                        Some(lb[s].clone())
                    } else {
                        le.get(s - lb.len()).cloned()
                    }
                });
                (analysis, lemma)
            }
        };
        out.push(Reading {
            analysis,
            lemma,
            upos,
        });
    }

    scratch.sent_entries.clear();
    scratch.eph_entries.clear();
    scratch.eph_extra_lemmas.clear();
    UD_SENT_SCRATCH.with(|s| {
        if let Ok(mut g) = s.try_borrow_mut() {
            *g = scratch;
        }
    });
    out
}

/// Ortak Havuz-3 bağlamı (`c_shared`) üzerinden `secim → lemma → upos` kaskadıyla normal
/// (`Strict`) tam cümle okuması; tek `Cumle` + tek `lemma_adaylari_pos_koru` kurar,
/// `Reading.lemma` alanını UPOS hizalamasıyla değiştirmez.
pub(crate) fn cumle_tam_sec_pos_koru(
    kelimeler: &[&str],
    adaylar: Vec<Vec<Analysis>>,
    lex: LexiconView<'_>,
    analysis_model: &QuantizedModel,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
) -> Vec<Reading> {
    if kelimeler.is_empty() {
        return Vec::new();
    }
    let lemma_pos: Vec<Vec<Analysis>> = kelimeler
        .iter()
        .zip(&adaylar)
        .map(|(w, a)| lemma_adaylari_pos_koru(w, a))
        .collect();
    let mut c_shared = Cumle::new(kelimeler);
    c_shared.turleri_kur_sozluk(&lemma_pos, lex);

    let ks = analysis_model.sec(&c_shared, &adaylar);
    let ls = lemma_model.sec_lemma_fast(&c_shared, &lemma_pos);
    let up = upos_model.sec_with_lemma_indexed(&c_shared, &adaylar, &ks, &lemma_pos, &ls);

    adaylar
        .into_iter()
        .zip(ks)
        .zip(lemma_pos.into_iter().zip(ls))
        .zip(up)
        .map(|(((mut ad, k_idx), (mut l, l_idx)), y)| {
            let upos = UposTag::from_index(y).unwrap_or(UposTag::X);
            let analysis = k_idx.and_then(|k| {
                if k >= ad.len() {
                    return None;
                }
                if pos_compatible(ad[k].derived_pos(), upos) {
                    Some(ad.swap_remove(k))
                } else {
                    let chosen = ad.remove(k);
                    Some(upos_uyumlu_sec(chosen, ad, upos))
                }
            });
            Reading {
                analysis,
                lemma: l_idx.and_then(|s| (s < l.len()).then(|| l.swap_remove(s))),
                upos,
            }
        })
        .collect()
}

/// Ortak Havuz-3 bağlamı (`c_shared`) üzerinden esnek tam cümle okuması (`secim → lemma → upos`).
pub(crate) fn cumle_tam_esnek_sec_pos_koru(
    dilimler: &[&str],
    adaylar: &[Vec<Analysis>],
    ks: &[Option<usize>],
    uyumlu_adaylar: Vec<Vec<Analysis>>,
    lex: LexiconView<'_>,
    lemma_model: &QuantizedModel,
    upos_model: &QuantizedUposModel,
) -> Vec<Reading> {
    if dilimler.is_empty() {
        return Vec::new();
    }
    let lemma_pos: Vec<Vec<Analysis>> = dilimler
        .iter()
        .zip(&uyumlu_adaylar)
        .map(|(w, a)| lemma_adaylari_pos_koru(w, a))
        .collect();
    let mut c_shared = Cumle::new(dilimler);
    c_shared.turleri_kur_sozluk(&lemma_pos, lex);

    let ls = lemma_model.sec_lemma_fast(&c_shared, &lemma_pos);
    let up = upos_model.sec_with_lemma_indexed(&c_shared, adaylar, ks, &lemma_pos, &ls);

    adaylar
        .iter()
        .zip(ks)
        .zip(uyumlu_adaylar)
        .zip(lemma_pos.into_iter().zip(ls))
        .zip(up)
        .map(|((((a, &k_idx), ad), (mut l, l_idx)), y)| {
            let upos = UposTag::from_index(y).unwrap_or(UposTag::X);
            let analysis = k_idx.and_then(|k| a.get(k)).map(|chosen| {
                if pos_compatible(chosen.derived_pos(), upos) {
                    chosen.clone()
                } else {
                    upos_uyumlu_sec(chosen.clone(), ad, upos)
                }
            });
            Reading {
                analysis,
                lemma: l_idx.and_then(|s| (s < l.len()).then(|| l.swap_remove(s))),
                upos,
            }
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::borrow::Cow;

    use super::*;
    use crate::disambig::kkm1::{KKM1_UPOS_ENTRIES_OFF, UPOS_SCHEMA_HASH_V1};
    use crate::lexicon::binutil::crc32_update;
    use crate::{AnalysisMode, Analyzer, tokenize};

    #[test]
    fn disambiguate_full_degenerate_sentences_zero_panic() {
        let strict = Analyzer::new();
        let flex = strict.with_mode(AnalysisMode::Flexible);

        // Direct empty and edge token slices through disambiguate_full.
        assert!(strict.disambiguate_full(&[]).is_empty());
        assert!(flex.disambiguate_full(&[]).is_empty());

        for tokens in [
            &[""][..],
            &["..."][..],
            &["Gel", "."][..],
            &["https://a.tr", "🚀"][..],
        ] {
            let r_s = strict.disambiguate_full(tokens);
            assert_eq!(r_s.len(), tokens.len(), "strict len mismatch: {tokens:?}");
            let r_f = flex.disambiguate_full(tokens);
            assert_eq!(r_f.len(), tokens.len(), "flex len mismatch: {tokens:?}");
        }

        // Full text tokenization + disambiguate_full pipeline on degenerate strings.
        for text in ["", "...", "Gel.", "https://a.tr 🚀"] {
            let spans = tokenize(text);
            let sents = strict.analyze_text(text);
            let total_tokens: usize = sents.iter().map(Vec::len).sum();
            assert_eq!(
                total_tokens,
                spans.len(),
                "analyze_text token count mismatch for {text:?}"
            );
            let sents_flex = flex.analyze_text(text);
            let total_flex: usize = sents_flex.iter().map(Vec::len).sum();
            assert_eq!(
                total_flex,
                spans.len(),
                "flexible analyze_text token count mismatch for {text:?}"
            );
        }
    }

    #[test]
    fn upos_v2_schema_hash_rejects_v1_weights() {
        assert_ne!(
            UPOS_SCHEMA_HASH, UPOS_SCHEMA_HASH_V1,
            "UPOS_SCHEMA_HASH must be bumped to v2"
        );
        // Take the embedded v2 KKM1 image, stamp v1 schema hash with a valid CRC-32,
        // and confirm QuantizedUposModel::from_cow rejects it with SchemaMismatch.
        let mut v1_bytes = EMBEDDED_UPOS_BYTES.as_bytes().to_vec();
        assert!(v1_bytes.len() >= KKM1_UPOS_ENTRIES_OFF);
        v1_bytes[8..16].copy_from_slice(&UPOS_SCHEMA_HASH_V1.to_le_bytes());
        let crc = crc32_update(crc32_update(0, &v1_bytes[0..28]), &v1_bytes[32..]);
        v1_bytes[28..32].copy_from_slice(&crc.to_le_bytes());

        let err = QuantizedUposModel::from_cow(Cow::Owned(v1_bytes), UPOS_SCHEMA_HASH)
            .err()
            .expect("v1 schema hash must be rejected");
        assert!(
            matches!(
                err,
                KokekError::SchemaMismatch {
                    model: "upos",
                    expected,
                    found,
                } if expected == UPOS_SCHEMA_HASH && found == UPOS_SCHEMA_HASH_V1
            ),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn reading_lemma_preserved_under_upos_projection() {
        let c = Analyzer::new();
        let sentences: &[&[&str]] = &[
            &["Yardım", "etti", "."],
            &["Hazır", "oldu", "."],
            &["Eskimiş", "ayakkabıyı", "attı", "."],
            &["Yapılan", "açıklama", "önemli", "oldu", "."],
            &["Bu", "ev", "güzel", "değil", "."],
        ];
        for words in sentences {
            let full = c.disambiguate_full(words);
            let lemmas = c.disambiguate_lemma(words);
            assert_eq!(full.len(), lemmas.len());
            for (i, (r, l)) in full.iter().zip(&lemmas).enumerate() {
                assert_eq!(
                    r.lemma, *l,
                    "Reading.lemma must not be overwritten by UPOS ({:?}) at {words:?}[{i}]",
                    r.upos
                );
            }
        }
    }

    #[test]
    fn cached_vs_disabled_disambiguate_full_exact_parity() {
        let cached = Analyzer::new();
        let uncached = Analyzer::builder()
            .cache(crate::CacheConfig::Disabled)
            .build()
            .expect("uncached analyzer");
        let sentences: &[&[&str]] = &[
            &[
                "Türkiye'nin",
                "dört",
                "bir",
                "yanından",
                "gelen",
                "öğrencilerimiz",
                "yeni",
                "projelerini",
                "sundu",
                ".",
            ],
            &[
                "Birinci",
                "sıradaki",
                "camii",
                "ve",
                "sanayii",
                "yapıları",
                "görüldü",
                "mü",
                "?",
            ],
            &[
                "Gözlüklerimizden",
                "bakanlıktan",
                "yapılmayacakmış",
                "evdekiler",
                "dünkü",
                "kararlar",
                ".",
            ],
            &[
                "Ankara",
                "Büyükşehir",
                "Belediyesi",
                "1923'te",
                "kuruldu",
                ",",
                "çok",
                "güzel",
                "oldu",
                ".",
            ],
            &[
                "Muvaffakiyetsizleştiricileştiriveremeyebileceklerimizdenmişsinizcesine",
                "konuştu",
                ".",
            ],
            &[
                "Türkiye'nin",
                "yeni",
                "projelerini",
                "gözlüklerimizden",
                "bakanlıktan",
                "sundu",
                ".",
            ],
            &[
                "Birinci",
                "camii",
                "görüldü",
                "mü",
                "?",
                "Çok",
                "güzel",
                "oldu",
                ".",
            ],
        ];
        // İki geçiş: 1. geçiş hapax/ephemeral yolunu, 2. geçiş 2. görülme önbellek kabul + isabet yolunu sınar.
        for pass in 0..2 {
            for words in sentences {
                let r_cached = cached.disambiguate_full(words);
                let r_uncached = uncached.disambiguate_full(words);
                assert_eq!(
                    r_cached, r_uncached,
                    "cached vs uncached parity mismatch on pass {pass} for {words:?}"
                );
            }
        }
    }
}
