//! Thread-local direct-mapped analysis cache keyed by `(lexicon_version, word_bytes)`.

use std::cell::RefCell;
use std::hash::Hasher;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::automaton::Analiz;
use crate::lexicon::FxHasher;

#[cfg(target_arch = "wasm32")]
const ONBELLEK_BOYUTU: usize = 4096;
#[cfg(not(target_arch = "wasm32"))]
const ONBELLEK_BOYUTU: usize = 8192;

#[derive(Default)]
struct OnbellekYuvasi {
    surum: u64,
    karma: u64,
    uzunluk: u8,
    anahtar: [u8; 32],
    adaylar: Vec<Analiz>,
}

thread_local! {
    static KELIME_ONBELLEGI: RefCell<Option<Box<[OnbellekYuvasi]>>> =
        const { RefCell::new(None) };
}

static SONRAKI_SOZLUK_SURUMU: AtomicU64 = AtomicU64::new(2);

#[inline]
pub(crate) fn next_lexicon_version() -> u64 {
    SONRAKI_SOZLUK_SURUMU.fetch_add(1, Ordering::Relaxed)
}

#[inline]
fn onbellek_karmasi(surum: u64, baytlar: &[u8]) -> u64 {
    let mut h = FxHasher::default();
    h.write(&surum.to_le_bytes());
    h.write(baytlar);
    h.finish()
}

/// Looks up `kelime` in the thread-local direct-mapped cache for `surum`, computing and storing
/// on miss for words of length `1..=32` bytes.
#[inline]
pub(crate) fn lookup_or_compute(
    surum: u64,
    kelime: &str,
    compute: impl FnOnce() -> Vec<Analiz>,
) -> Vec<Analiz> {
    let baytlar = kelime.as_bytes();
    if baytlar.is_empty() || baytlar.len() > 32 {
        return compute();
    }
    let karma = onbellek_karmasi(surum, baytlar);
    let idx = (karma as usize) & (ONBELLEK_BOYUTU - 1);
    let bulundu = KELIME_ONBELLEGI.with(|huc| {
        huc.try_borrow().ok().and_then(|opt| {
            let tablo = opt.as_ref()?;
            let y = &tablo[idx];
            (y.surum == surum
                && y.karma == karma
                && y.uzunluk as usize == baytlar.len()
                && &y.anahtar[..baytlar.len()] == baytlar)
                .then(|| y.adaylar.clone())
        })
    });
    if let Some(adaylar) = bulundu {
        return adaylar;
    }
    let sonuc = compute();
    KELIME_ONBELLEGI.with(|huc| {
        if let Ok(mut opt) = huc.try_borrow_mut() {
            let tablo = opt.get_or_insert_with(|| {
                (0..ONBELLEK_BOYUTU)
                    .map(|_| OnbellekYuvasi::default())
                    .collect::<Vec<_>>()
                    .into_boxed_slice()
            });
            let y = &mut tablo[idx];
            y.surum = surum;
            y.karma = karma;
            y.uzunluk = baytlar.len() as u8;
            y.anahtar[..baytlar.len()].copy_from_slice(baytlar);
            y.adaylar.clone_from(&sonuc);
        }
    });
    sonuc
}
