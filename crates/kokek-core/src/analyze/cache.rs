//! Configurable word-analysis cache (`CacheConfig`) keyed by
//! `(base_lexicon_id, overlay_version, mode_tag, word_bytes)`.

use std::cell::RefCell;
use std::hash::Hasher;
use std::sync::{Arc, RwLock};

use crate::automaton::Analysis;
use crate::lexicon::FxHasher;

const MIN_CACHE_CAP: usize = 16;
const MAX_CACHE_CAP: usize = 1 << 20;

/// Word-analysis cache policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CacheConfig {
    /// No caching (deterministic zero per-word cache memory).
    Disabled,
    /// Direct-mapped per-thread cache with power-of-two capacity (default: 8192 native, 4096 wasm32).
    ThreadLocal(usize),
    /// Shared bounded cache owned by the analyzer (power-of-two capacity, thread-safe).
    Bounded(usize),
}

impl Default for CacheConfig {
    fn default() -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            Self::ThreadLocal(4096)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Self::ThreadLocal(8192)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CacheKey {
    pub(crate) base_lexicon_id: u64,
    pub(crate) overlay_version: u64,
    pub(crate) mode_tag: u8,
}

#[derive(Default)]
struct OnbellekYuvasi {
    base_lexicon_id: u64,
    overlay_version: u64,
    mode_tag: u8,
    karma: u64,
    uzunluk: u8,
    anahtar: [u8; 32],
    adaylar: Option<Arc<Vec<Analysis>>>,
}

impl OnbellekYuvasi {
    #[inline]
    fn matches(&self, key: CacheKey, karma: u64, baytlar: &[u8]) -> bool {
        self.adaylar.is_some()
            && self.base_lexicon_id == key.base_lexicon_id
            && self.overlay_version == key.overlay_version
            && self.mode_tag == key.mode_tag
            && self.karma == karma
            && self.uzunluk as usize == baytlar.len()
            && &self.anahtar[..baytlar.len()] == baytlar
    }

    #[inline]
    fn store_arc(&mut self, key: CacheKey, karma: u64, baytlar: &[u8], sonuc: Arc<Vec<Analysis>>) {
        self.base_lexicon_id = key.base_lexicon_id;
        self.overlay_version = key.overlay_version;
        self.mode_tag = key.mode_tag;
        self.karma = karma;
        self.uzunluk = baytlar.len() as u8;
        self.anahtar[..baytlar.len()].copy_from_slice(baytlar);
        self.adaylar = Some(sonuc);
    }

    #[inline]
    fn store_slice(&mut self, key: CacheKey, karma: u64, baytlar: &[u8], sonuc: &[Analysis]) {
        self.base_lexicon_id = key.base_lexicon_id;
        self.overlay_version = key.overlay_version;
        self.mode_tag = key.mode_tag;
        self.karma = karma;
        self.uzunluk = baytlar.len() as u8;
        self.anahtar[..baytlar.len()].copy_from_slice(baytlar);
        if let Some(arc) = self.adaylar.as_mut()
            && let Some(v) = Arc::get_mut(arc)
        {
            v.clear();
            v.extend_from_slice(sonuc);
            return;
        }
        self.adaylar = Some(Arc::new(sonuc.to_vec()));
    }
}

thread_local! {
    static KELIME_ONBELLEGI: RefCell<Option<Box<[OnbellekYuvasi]>>> =
        const { RefCell::new(None) };
}

pub(crate) struct BoundedCache {
    cap: usize,
    slots: RwLock<Box<[OnbellekYuvasi]>>,
}

impl BoundedCache {
    fn new(cap: usize) -> Self {
        let slots = (0..cap)
            .map(|_| OnbellekYuvasi::default())
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            cap,
            slots: RwLock::new(slots),
        }
    }

    fn lookup_or_compute_arc_with_hit(
        &self,
        key: CacheKey,
        karma: u64,
        baytlar: &[u8],
        compute: impl FnOnce() -> Vec<Analysis>,
    ) -> (Arc<Vec<Analysis>>, bool) {
        let idx = (karma as usize) & (self.cap - 1);
        {
            let tablo = self.slots.read().unwrap_or_else(|e| e.into_inner());
            if let Some(y) = tablo.get(idx)
                && y.matches(key, karma, baytlar)
                && let Some(ref arc) = y.adaylar
            {
                return (Arc::clone(arc), true);
            }
        }
        let sonuc = Arc::new(compute());
        {
            let mut tablo = self.slots.write().unwrap_or_else(|e| e.into_inner());
            if let Some(y) = tablo.get_mut(idx) {
                y.store_arc(key, karma, baytlar, Arc::clone(&sonuc));
            }
        }
        (sonuc, false)
    }

    fn lookup_or_compute(
        &self,
        key: CacheKey,
        karma: u64,
        baytlar: &[u8],
        compute: impl FnOnce() -> Vec<Analysis>,
    ) -> Vec<Analysis> {
        let idx = (karma as usize) & (self.cap - 1);
        {
            let tablo = self.slots.read().unwrap_or_else(|e| e.into_inner());
            if let Some(y) = tablo.get(idx)
                && y.matches(key, karma, baytlar)
                && let Some(ref arc) = y.adaylar
            {
                return arc.as_ref().clone();
            }
        }
        let sonuc = compute();
        {
            let mut tablo = self.slots.write().unwrap_or_else(|e| e.into_inner());
            if let Some(y) = tablo.get_mut(idx) {
                y.store_slice(key, karma, baytlar, &sonuc);
            }
        }
        sonuc
    }
}

#[derive(Clone)]
pub(crate) enum CacheHandle {
    Disabled,
    ThreadLocal {
        cap: usize,
        requested: usize,
    },
    Bounded {
        inner: Arc<BoundedCache>,
        requested: usize,
    },
}

#[inline]
fn normalize_capacity(cap: usize) -> Option<usize> {
    if cap == 0 {
        return None;
    }
    let clamped = cap.clamp(MIN_CACHE_CAP, MAX_CACHE_CAP);
    Some(clamped.next_power_of_two().min(MAX_CACHE_CAP))
}

#[inline]
fn onbellek_karmasi(key: CacheKey, baytlar: &[u8]) -> u64 {
    let mut h = FxHasher::default();
    let tag_mix = key.base_lexicon_id
        ^ key.overlay_version.rotate_left(17)
        ^ u64::from(key.mode_tag).rotate_left(56);
    h.write_u64(tag_mix);
    h.write(baytlar);
    h.finish()
}

impl CacheHandle {
    pub(crate) fn from_config(config: CacheConfig) -> Self {
        match config {
            CacheConfig::Disabled => Self::Disabled,
            CacheConfig::ThreadLocal(requested) => match normalize_capacity(requested) {
                Some(cap) => Self::ThreadLocal { cap, requested },
                None => Self::Disabled,
            },
            CacheConfig::Bounded(requested) => match normalize_capacity(requested) {
                Some(cap) => Self::Bounded {
                    inner: Arc::new(BoundedCache::new(cap)),
                    requested,
                },
                None => Self::Disabled,
            },
        }
    }

    #[inline]
    pub(crate) fn config(&self) -> CacheConfig {
        match self {
            Self::Disabled => CacheConfig::Disabled,
            Self::ThreadLocal { requested, .. } => CacheConfig::ThreadLocal(*requested),
            Self::Bounded { requested, .. } => CacheConfig::Bounded(*requested),
        }
    }

    #[cfg(feature = "ud")]
    #[inline]
    pub(crate) fn thread_local_cap(&self) -> Option<usize> {
        match self {
            Self::ThreadLocal { cap, .. } => Some(*cap),
            _ => None,
        }
    }

    /// Zero-clone cache lookup returning `(Arc<Vec<Analysis>>, was_cache_hit)`.
    #[inline]
    pub(crate) fn lookup_or_compute_arc_with_hit(
        &self,
        key: CacheKey,
        kelime: &str,
        compute: impl FnOnce() -> Vec<Analysis>,
    ) -> (Arc<Vec<Analysis>>, bool) {
        let baytlar = kelime.as_bytes();
        if baytlar.is_empty() || baytlar.len() > 32 {
            return (Arc::new(compute()), false);
        }
        match self {
            Self::Disabled => (Arc::new(compute()), false),
            Self::ThreadLocal { cap, .. } => {
                let cap = *cap;
                let karma = onbellek_karmasi(key, baytlar);
                let idx = (karma as usize) & (cap - 1);
                let bulundu = KELIME_ONBELLEGI.with(|huc| {
                    huc.try_borrow().ok().and_then(|opt| {
                        let tablo = opt.as_ref()?;
                        let y = tablo.get(idx)?;
                        if y.matches(key, karma, baytlar) {
                            y.adaylar.as_ref().map(Arc::clone)
                        } else {
                            None
                        }
                    })
                });
                if let Some(adaylar) = bulundu {
                    return (adaylar, true);
                }
                let sonuc = Arc::new(compute());
                KELIME_ONBELLEGI.with(|huc| {
                    if let Ok(mut opt) = huc.try_borrow_mut() {
                        let needs_grow = opt.as_ref().is_none_or(|t| t.len() < cap);
                        if needs_grow {
                            let new_slots = (0..cap)
                                .map(|_| OnbellekYuvasi::default())
                                .collect::<Vec<_>>()
                                .into_boxed_slice();
                            *opt = Some(new_slots);
                        }
                        if let Some(tablo) = opt.as_mut()
                            && let Some(y) = tablo.get_mut(idx)
                        {
                            y.store_arc(key, karma, baytlar, Arc::clone(&sonuc));
                        }
                    }
                });
                (sonuc, false)
            }
            Self::Bounded { inner, .. } => {
                let karma = onbellek_karmasi(key, baytlar);
                inner.lookup_or_compute_arc_with_hit(key, karma, baytlar, compute)
            }
        }
    }

    /// Zero-clone cache lookup returning shared `Arc<Vec<Analysis>>` (used by sentence disambiguators
    /// and stem/root helpers so non-winning candidates are never deep-cloned on cache hits).
    #[inline]
    pub(crate) fn lookup_or_compute_arc(
        &self,
        key: CacheKey,
        kelime: &str,
        compute: impl FnOnce() -> Vec<Analysis>,
    ) -> Arc<Vec<Analysis>> {
        self.lookup_or_compute_arc_with_hit(key, kelime, compute).0
    }

    #[inline]
    pub(crate) fn lookup_or_compute(
        &self,
        key: CacheKey,
        kelime: &str,
        compute: impl FnOnce() -> Vec<Analysis>,
    ) -> Vec<Analysis> {
        let baytlar = kelime.as_bytes();
        if baytlar.is_empty() || baytlar.len() > 32 {
            return compute();
        }
        match self {
            Self::Disabled => compute(),
            Self::ThreadLocal { cap, .. } => {
                let cap = *cap;
                let karma = onbellek_karmasi(key, baytlar);
                let idx = (karma as usize) & (cap - 1);
                let bulundu = KELIME_ONBELLEGI.with(|huc| {
                    huc.try_borrow().ok().and_then(|opt| {
                        let tablo = opt.as_ref()?;
                        let y = tablo.get(idx)?;
                        if y.matches(key, karma, baytlar) {
                            y.adaylar.as_deref().cloned()
                        } else {
                            None
                        }
                    })
                });
                if let Some(adaylar) = bulundu {
                    return adaylar;
                }
                let sonuc = compute();
                KELIME_ONBELLEGI.with(|huc| {
                    if let Ok(mut opt) = huc.try_borrow_mut() {
                        let needs_grow = opt.as_ref().is_none_or(|t| t.len() < cap);
                        if needs_grow {
                            let new_slots = (0..cap)
                                .map(|_| OnbellekYuvasi::default())
                                .collect::<Vec<_>>()
                                .into_boxed_slice();
                            *opt = Some(new_slots);
                        }
                        if let Some(tablo) = opt.as_mut()
                            && let Some(y) = tablo.get_mut(idx)
                        {
                            y.store_slice(key, karma, baytlar, &sonuc);
                        }
                    }
                });
                sonuc
            }
            Self::Bounded { inner, .. } => {
                let karma = onbellek_karmasi(key, baytlar);
                inner.lookup_or_compute(key, karma, baytlar, compute)
            }
        }
    }
}
