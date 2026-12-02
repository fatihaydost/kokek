//! Audited C ABI boundary for `kokek-wasm` — the **ONLY** module in `kokek-wasm` allowed to
//! contain `unsafe` code (`docs/specs/core-engine.md` §5.1).
//!
//! Responsibilities:
//! - Safe pointer and buffer primitives (`alloc_bytes`, `free_bytes`, `read_input`,
//!   `read_utf8_input`, `write_output`, `result_len`) verified under Miri (`abi::tests`).
//! - Poison-safe error reporting (`LAST_ERROR_CODE`, `LAST_ERROR_MSG`) with zero `.unwrap()`.
//! - Thin 1-line Rust 2024 `#[unsafe(no_mangle)] pub extern "C"` shims delegating immediately to
//!   safe `crate::service::*` functions (canonical English primary ABI + backward-compatible
//!   Turkish C ABI aliases).

use std::ptr::NonNull;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use kokek::AnalysisMode;

use crate::service::{self, lock_unpoisoned};

/// Error code: no error occurred on the last call.
pub const ERR_NONE: u32 = 0;
/// Error code: caller passed a null pointer with `len > 0`.
pub const ERR_NULL_POINTER: u32 = 1;
/// Error code: input or allocation byte length exceeded [`MAX_INPUT_BYTES`].
pub const ERR_INPUT_TOO_LONG: u32 = 2;
/// Error code: input bytes were not valid UTF-8.
pub const ERR_INVALID_UTF8: u32 = 3;
/// Error code: morphological engine returned a typed `KokekError` or invalid argument error.
pub const ERR_ANALYZER: u32 = 4;
/// Error code: normalization model (`norm.kkn1`) is not currently loaded.
#[cfg(feature = "norm-engine")]
pub const ERR_NORM_NOT_LOADED: u32 = 5;

/// Maximum accepted single-call UTF-8 input buffer length (4 MiB).
pub const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;
/// Maximum accepted binary `KKN1` normalization model byte length (16 MiB).
#[cfg(feature = "norm-engine")]
pub const MAX_NORM_MODEL_BYTES: usize = 16 * 1024 * 1024;

/// Structured ABI boundary validation error returned by [`read_input`] and [`read_utf8_input`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WasmAbiError {
    NullPointer,
    InputTooLong,
    InvalidUtf8,
}

impl WasmAbiError {
    #[inline]
    pub const fn code(self) -> u32 {
        match self {
            Self::NullPointer => ERR_NULL_POINTER,
            Self::InputTooLong => ERR_INPUT_TOO_LONG,
            Self::InvalidUtf8 => ERR_INVALID_UTF8,
        }
    }

    #[inline]
    pub const fn message(self) -> &'static str {
        match self {
            Self::NullPointer => "null input pointer with non-zero length",
            Self::InputTooLong => "input length exceeds maximum allowed buffer size (4 MiB)",
            Self::InvalidUtf8 => "input buffer is not valid UTF-8",
        }
    }
}

static RESULT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static LAST_ERROR_CODE: AtomicU32 = AtomicU32::new(ERR_NONE);
static LAST_ERROR_MSG: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Clears any recorded error from a previous call (lock-free fast path when already clear).
#[inline]
pub fn clear_error() {
    if LAST_ERROR_CODE.swap(ERR_NONE, Ordering::AcqRel) != ERR_NONE {
        lock_unpoisoned(&LAST_ERROR_MSG).clear();
    }
}

/// Records an error code and human-readable UTF-8 diagnostic message for host inspection.
pub fn set_error(code: u32, message: &str) {
    let mut slot = lock_unpoisoned(&LAST_ERROR_MSG);
    slot.clear();
    slot.extend_from_slice(message.as_bytes());
    LAST_ERROR_CODE.store(code, Ordering::Release);
}

#[inline]
fn set_abi_error(err: WasmAbiError) {
    set_error(err.code(), err.message());
}

/// Returns the last error code (`0` = success).
#[inline]
pub fn last_error_code() -> u32 {
    LAST_ERROR_CODE.load(Ordering::Acquire)
}

/// Returns a pointer to the last UTF-8 error message buffer.
#[inline]
pub fn last_error_ptr() -> *const u8 {
    lock_unpoisoned(&LAST_ERROR_MSG).as_ptr()
}

/// Returns the byte length of the last UTF-8 error message buffer.
#[inline]
pub fn last_error_len() -> usize {
    lock_unpoisoned(&LAST_ERROR_MSG).len()
}

/// Allocates a `len`-byte buffer owned by the host until returned to [`free_bytes`].
///
/// Returns a dangling non-null pointer for `len == 0` (no allocation performed), or a null
/// pointer with `ERR_INPUT_TOO_LONG` recorded when `len > MAX_INPUT_BYTES`.
pub fn alloc_bytes(len: usize) -> *mut u8 {
    clear_error();
    if len == 0 {
        return NonNull::<u8>::dangling().as_ptr();
    }
    if len > MAX_INPUT_BYTES {
        set_abi_error(WasmAbiError::InputTooLong);
        return std::ptr::null_mut();
    }
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Releases a buffer previously returned by [`alloc_bytes`].
///
/// # Safety
/// When `len > 0` and `ptr` is non-null, `(ptr, len)` must have been returned by
/// `alloc_bytes(len)` and not previously freed.
pub unsafe fn free_bytes(ptr: *mut u8, len: usize) {
    if len > 0 && !ptr.is_null() {
        // SAFETY: Caller guarantees `(ptr, len)` came from `alloc_bytes(len)` (capacity = `len`,
        // `u8` has no drop glue so `len = 0` safely releases the exact allocation).
        drop(unsafe { Vec::<u8>::from_raw_parts(ptr, 0, len) });
    }
}

/// Validates and borrows a host input buffer as `&[u8]`.
///
/// Explicitly rejects null pointers with `len > 0` and lengths exceeding [`MAX_INPUT_BYTES`].
///
/// # Safety
/// When `len > 0` and `ptr` is non-null, `ptr..ptr + len` must point to valid, initialized,
/// immutable memory for the duration of `'a`.
pub unsafe fn read_input<'a>(ptr: *const u8, len: usize) -> Result<&'a [u8], WasmAbiError> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(WasmAbiError::NullPointer);
    }
    if len > MAX_INPUT_BYTES {
        return Err(WasmAbiError::InputTooLong);
    }
    // SAFETY: `len > 0`, `len <= MAX_INPUT_BYTES`, `ptr` is non-null, and caller guarantees
    // `ptr..ptr + len` is valid initialized readable memory for `'a`.
    Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// Validates and borrows a host input buffer as a UTF-8 `&str`.
///
/// # Safety
/// Same requirements as [`read_input`].
pub unsafe fn read_utf8_input<'a>(ptr: *const u8, len: usize) -> Result<&'a str, WasmAbiError> {
    let bytes = unsafe { read_input(ptr, len) }?;
    std::str::from_utf8(bytes).map_err(|_| WasmAbiError::InvalidUtf8)
}

/// Stores `bytes` in the shared result buffer and returns its base pointer.
pub fn write_output(bytes: Vec<u8>) -> *const u8 {
    let mut out = lock_unpoisoned(&RESULT);
    *out = bytes;
    out.as_ptr()
}

/// Returns the byte length of the last output stored by [`write_output`].
#[inline]
pub fn result_len() -> usize {
    lock_unpoisoned(&RESULT).len()
}

/// Executes an infallible UTF-8 service call behind full ABI input validation.
///
/// # Safety
/// Same requirements as [`read_input`].
unsafe fn dispatch_utf8(
    ptr: *const u8,
    len: usize,
    fallback_on_err: &'static [u8],
    f: fn(&str) -> String,
) -> *const u8 {
    clear_error();
    match unsafe { read_utf8_input(ptr, len) } {
        Ok(input) => write_output(f(input).into_bytes()),
        Err(err) => {
            set_abi_error(err);
            write_output(fallback_on_err.to_vec())
        }
    }
}

/// Executes a fallible UTF-8 service call, recording engine errors in `LAST_ERROR_*`.
///
/// # Safety
/// Same requirements as [`read_input`].
unsafe fn dispatch_utf8_result(
    ptr: *const u8,
    len: usize,
    fallback_on_err: &'static [u8],
    f: fn(&str) -> Result<String, String>,
) -> *const u8 {
    clear_error();
    match unsafe { read_utf8_input(ptr, len) } {
        Ok(input) => match f(input) {
            Ok(out) => write_output(out.into_bytes()),
            Err(msg) => {
                set_error(ERR_ANALYZER, &msg);
                write_output(fallback_on_err.to_vec())
            }
        },
        Err(err) => {
            set_abi_error(err);
            write_output(fallback_on_err.to_vec())
        }
    }
}

/// Executes `add_dictionary` behind full ABI validation, recording parse errors in `LAST_ERROR_*`.
///
/// # Safety
/// Same requirements as [`read_input`].
unsafe fn dispatch_add_dictionary(ptr: *const u8, len: usize) -> usize {
    clear_error();
    match unsafe { read_utf8_input(ptr, len) } {
        Ok(lines) => match service::add_dictionary(lines) {
            Ok(added) => added,
            Err(msg) => {
                set_error(ERR_ANALYZER, &msg);
                0
            }
        },
        Err(err) => {
            set_abi_error(err);
            0
        }
    }
}

// ============================================================================
// English primary C ABI exports (thin 1-line shims)
// ============================================================================

/// Initializes the embedded analyzer and returns the loaded lexicon root count.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_init() -> usize {
    clear_error();
    service::init()
}

/// Returns the currently loaded lexicon root count (base `KKL1` + overlay).
#[unsafe(no_mangle)]
pub extern "C" fn kokek_root_count() -> usize {
    service::root_count()
}

/// Allocates `len` bytes for host UTF-8 input; release with `kokek_free`.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_alloc(len: usize) -> usize {
    alloc_bytes(len) as usize
}

/// Releases a buffer previously allocated by `kokek_alloc`.
///
/// # Safety
/// `(ptr, len)` must have been returned by `kokek_alloc(len)` and not already freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_free(ptr: usize, len: usize) {
    if len > 0 && ptr != 0 {
        unsafe { free_bytes(ptr as *mut u8, len) };
    }
}

/// Returns the byte length of the last output written into the result buffer.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_result_len() -> usize {
    result_len()
}

/// Returns the error code from the last C ABI call (`0` = no error).
#[unsafe(no_mangle)]
pub extern "C" fn kokek_last_error_code() -> u32 {
    last_error_code()
}

/// Returns a pointer to the UTF-8 diagnostic message for the last error.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_last_error_ptr() -> usize {
    last_error_ptr() as usize
}

/// Returns the byte length of the UTF-8 diagnostic message for the last error.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_last_error_len() -> usize {
    last_error_len()
}

/// Parses and appends Zemberek `.dict` lines into the overlay lexicon; returns added root count.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_add_dictionary(ptr: usize, len: usize) -> usize {
    unsafe { dispatch_add_dictionary(ptr as *const u8, len) }
}

/// O(1) drops all overlay dictionary entries and returns the base lexicon root count.
#[unsafe(no_mangle)]
pub extern "C" fn kokek_reset_dictionary() -> usize {
    clear_error();
    service::reset_dictionary()
}

/// Analyzes a single word in strict mode and writes a JSON candidate array to the result buffer.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_analyze(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8(ptr as *const u8, len, b"[]", service::analyze) }) as usize
}

/// Analyzes a single ASCII/diacritic-folded word and writes a JSON candidate array.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_analyze_ascii(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8(ptr as *const u8, len, b"[]", service::analyze_ascii) }) as usize
}

/// Analyzes a single colloquial/informal word and writes a JSON candidate array.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_analyze_informal(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8(ptr as *const u8, len, b"[]", service::analyze_informal) }) as usize
}

/// Tokenizes and disambiguates raw text (strict mode) and writes JSON `{ "sentences": [...] }`.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_analyze_text(ptr: usize, len: usize) -> usize {
    (unsafe {
        dispatch_utf8(ptr as *const u8, len, b"{\"sentences\":[]}", |text| {
            service::analyze_text(text, AnalysisMode::Strict)
        })
    }) as usize
}

/// Tokenizes and disambiguates raw text (flexible ASCII-tolerant mode) and writes JSON.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_analyze_text_flexible(ptr: usize, len: usize) -> usize {
    (unsafe {
        dispatch_utf8(ptr as *const u8, len, b"{\"sentences\":[]}", |text| {
            service::analyze_text(text, AnalysisMode::Flexible)
        })
    }) as usize
}

/// Tokenizes and disambiguates raw text (informal colloquial mode) and writes JSON.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_analyze_text_informal(ptr: usize, len: usize) -> usize {
    (unsafe {
        dispatch_utf8(ptr as *const u8, len, b"{\"sentences\":[]}", |text| {
            service::analyze_text(text, AnalysisMode::Informal)
        })
    }) as usize
}

/// Writes the single-term deep search root as raw UTF-8 bytes (empty when no word/number token).
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_root(ptr: usize, len: usize) -> usize {
    (unsafe {
        dispatch_utf8(ptr as *const u8, len, b"", |word| {
            service::single_term(word, AnalysisMode::Strict, false)
        })
    }) as usize
}

/// Writes the flexible ASCII-tolerant single-term deep search root as raw UTF-8 bytes.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_root_flexible(ptr: usize, len: usize) -> usize {
    (unsafe {
        dispatch_utf8(ptr as *const u8, len, b"", |word| {
            service::single_term(word, AnalysisMode::Flexible, false)
        })
    }) as usize
}

/// Writes the informal colloquial single-term deep search root as raw UTF-8 bytes.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_root_informal(ptr: usize, len: usize) -> usize {
    (unsafe {
        dispatch_utf8(ptr as *const u8, len, b"", |word| {
            service::single_term(word, AnalysisMode::Informal, false)
        })
    }) as usize
}

/// Writes the single-term derivation-preserving stem as raw UTF-8 bytes.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_stem(ptr: usize, len: usize) -> usize {
    (unsafe {
        dispatch_utf8(ptr as *const u8, len, b"", |word| {
            service::single_term(word, AnalysisMode::Strict, true)
        })
    }) as usize
}

/// Writes the flexible ASCII-tolerant derivation-preserving stem as raw UTF-8 bytes.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_stem_flexible(ptr: usize, len: usize) -> usize {
    (unsafe {
        dispatch_utf8(ptr as *const u8, len, b"", |word| {
            service::single_term(word, AnalysisMode::Flexible, true)
        })
    }) as usize
}

/// Writes the informal colloquial single-term derivation-preserving stem as raw UTF-8 bytes.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_stem_informal(ptr: usize, len: usize) -> usize {
    (unsafe {
        dispatch_utf8(ptr as *const u8, len, b"", |word| {
            service::single_term(word, AnalysisMode::Informal, true)
        })
    }) as usize
}

/// Spelling suggestions for NUL-delimited `<word>[\0<max_results>]` -> JSON `Suggestion[]`.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_suggest(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8_result(ptr as *const u8, len, b"[]", service::suggest) }) as usize
}

/// Forward morphological generation for NUL-delimited `<root>\0<pos>\0<morphemes>` -> JSON array.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_generate(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8_result(ptr as *const u8, len, b"[]", service::generate) }) as usize
}

/// Smart Turkish suffixer for NUL-delimited `<word>\0<suffix>[\0<apostrophe>[\0<pos>]]` -> UTF-8.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_attach(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8_result(ptr as *const u8, len, b"", service::attach) }) as usize
}

/// Restores missing Turkish diacritics across raw UTF-8 text -> raw UTF-8 text.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_restore_diacritics(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8(ptr as *const u8, len, b"", service::restore_diacritics) }) as usize
}

/// Splits a word into Turkish syllables (lenient) -> JSON string array.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_syllabify(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8(ptr as *const u8, len, b"[]", service::syllabify) }) as usize
}

/// Splits a word into strict Zemberek-compatible Turkish syllables -> JSON string array or `null`.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_syllabify_strict(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8(ptr as *const u8, len, b"null", service::syllabify_strict) }) as usize
}

/// Splits a Turkish compound word into constituent roots -> JSON string array or `null`.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_split_compound(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8(ptr as *const u8, len, b"null", service::split_compound) }) as usize
}

/// Formats all analyses of a word for NUL-delimited `<word>[\0<style>[\0<mode>]]` -> JSON `string[]`.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_format_analysis(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8_result(ptr as *const u8, len, b"[]", service::format_analysis) })
        as usize
}

/// Projects text to UD v2 CoNLL-U for NUL-delimited `<text>[\0<mwt>[\0<mode>]]` -> raw UTF-8 text.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_to_conllu(ptr: usize, len: usize) -> usize {
    (unsafe { dispatch_utf8_result(ptr as *const u8, len, b"", service::to_conllu) }) as usize
}

// ============================================================================
// Opt-in lazy-loaded normalization C ABI exports (`--features norm-engine`)
// ============================================================================

#[cfg(feature = "norm-engine")]
const NORM_NOT_LOADED_MSG: &str = "normalization model is not loaded; call loadNormalizer() first";

#[cfg(feature = "norm-engine")]
#[inline]
fn set_norm_service_error(err: service::NormServiceError) {
    match err {
        service::NormServiceError::NotLoaded => set_error(ERR_NORM_NOT_LOADED, NORM_NOT_LOADED_MSG),
        service::NormServiceError::Engine(msg) => set_error(ERR_ANALYZER, &msg),
    }
}

/// Allocates a zero-initialized exact-length buffer (`1..=MAX_NORM_MODEL_BYTES`) for direct host
/// write of a `KKN1` normalization image.
///
/// Ownership transfers to [`kokek_norm_load_owned`], or must be released via
/// [`kokek_norm_free_alloc`] if loading is aborted prior to transfer. Returns null and sets
/// `kokek_last_error_*` when `len == 0` or `len > MAX_NORM_MODEL_BYTES`.
#[cfg(feature = "norm-engine")]
#[unsafe(no_mangle)]
pub extern "C" fn kokek_norm_alloc(len: usize) -> *mut u8 {
    clear_error();
    if len == 0 {
        set_error(ERR_ANALYZER, "norm model buffer length must be non-zero");
        return std::ptr::null_mut();
    }
    if len > MAX_NORM_MODEL_BYTES {
        set_error(
            ERR_INPUT_TOO_LONG,
            "norm model length exceeds maximum allowed size (16 MiB)",
        );
        return std::ptr::null_mut();
    }
    let boxed: Box<[u8]> = vec![0u8; len].into_boxed_slice();
    Box::into_raw(boxed) as *mut u8
}

/// Releases an unconsumed buffer previously returned by [`kokek_norm_alloc`] on abort paths.
///
/// # Safety
/// When `ptr` is non-null and `1 <= len <= MAX_NORM_MODEL_BYTES`, `(ptr, len)` must have been
/// returned by `kokek_norm_alloc(len)` and not already freed or transferred to
/// `kokek_norm_load_owned`.
#[cfg(feature = "norm-engine")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_norm_free_alloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 && len <= MAX_NORM_MODEL_BYTES {
        let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, len);
        // SAFETY: Caller guarantees `(ptr, len)` was created by `kokek_norm_alloc(len)` via
        // `Box::<[u8]>::into_raw` and has not been reclaimed or freed.
        drop(unsafe { Box::from_raw(slice_ptr) });
    }
}

/// Reclaims direct ownership of a `KKN1` image buffer allocated via [`kokek_norm_alloc`], runs
/// full magic/version/layout/schema/CRC-32 validation, and installs the model with zero extra
/// copy at the ABI boundary.
///
/// Returns `0` on success or a negative error code on failure (always freeing `ptr` once
/// reclaimed, preserving any previously loaded valid model on validation failure, and populating
/// `kokek_last_error_*`).
///
/// # Safety
/// When `ptr` is non-null and `1 <= len <= MAX_NORM_MODEL_BYTES`, `(ptr, len)` must have been
/// returned by `kokek_norm_alloc(len)` and not already freed or transferred.
#[cfg(feature = "norm-engine")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_norm_load_owned(ptr: *mut u8, len: usize) -> i32 {
    clear_error();
    if len == 0 {
        set_error(ERR_ANALYZER, "norm model buffer length must be non-zero");
        return -(ERR_ANALYZER as i32);
    }
    if ptr.is_null() {
        set_abi_error(WasmAbiError::NullPointer);
        return -(ERR_NULL_POINTER as i32);
    }
    if len > MAX_NORM_MODEL_BYTES {
        set_error(
            ERR_INPUT_TOO_LONG,
            "norm model length exceeds maximum allowed size (16 MiB)",
        );
        return -(ERR_INPUT_TOO_LONG as i32);
    }
    let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, len);
    // SAFETY: `ptr` is non-null, `1 <= len <= MAX_NORM_MODEL_BYTES`, and caller guarantees
    // `(ptr, len)` came from `kokek_norm_alloc(len)` via `Box::<[u8]>::into_raw`.
    let buf: Vec<u8> = unsafe { Box::from_raw(slice_ptr) }.into_vec();
    match service::norm_load_owned(buf) {
        Ok(()) => 0,
        Err(msg) => {
            set_error(ERR_ANALYZER, &msg);
            -(ERR_ANALYZER as i32)
        }
    }
}

/// Unloads and drops the currently loaded `KKN1` normalization model (idempotent no-op if unloaded).
#[cfg(feature = "norm-engine")]
#[unsafe(no_mangle)]
pub extern "C" fn kokek_norm_unload() {
    clear_error();
    service::norm_unload();
}

/// Returns `1` if a validated `KKN1` normalization model is loaded, or `0` otherwise.
#[cfg(feature = "norm-engine")]
#[unsafe(no_mangle)]
pub extern "C" fn kokek_norm_is_loaded() -> u32 {
    u32::from(service::norm_is_loaded())
}

/// Restores missing Turkish diacritics using the lazily loaded `KKN1` model -> raw UTF-8 text.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[cfg(feature = "norm-engine")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_norm_deasciify(ptr: *const u8, len: usize, flags: u32) -> *const u8 {
    clear_error();
    match unsafe { read_utf8_input(ptr, len) } {
        Ok(input) => match service::norm_deasciify(input, flags) {
            Ok(out) => write_output(out.into_bytes()),
            Err(err) => {
                set_norm_service_error(err);
                write_output(Vec::new())
            }
        },
        Err(err) => {
            set_abi_error(err);
            write_output(Vec::new())
        }
    }
}

/// Normalizes Turkish text using the lazily loaded `KKN1` model -> raw UTF-8 text or canonical
/// JSON `{ "text": "...", "edits": [...] }` when `flags & (1 << 8) != 0`.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[cfg(feature = "norm-engine")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_norm_normalize(ptr: *const u8, len: usize, flags: u32) -> *const u8 {
    clear_error();
    let detailed = (flags & service::NORM_FLAG_DETAILED_JSON) != 0;
    let fallback: &'static [u8] = if detailed {
        b"{\"text\":\"\",\"edits\":[]}"
    } else {
        b""
    };
    match unsafe { read_utf8_input(ptr, len) } {
        Ok(input) => match service::norm_normalize(input, flags) {
            Ok(out) => write_output(out.into_bytes()),
            Err(err) => {
                set_norm_service_error(err);
                write_output(fallback.to_vec())
            }
        },
        Err(err) => {
            set_abi_error(err);
            write_output(fallback.to_vec())
        }
    }
}

/// Checks whether a UTF-8 word is orthographically valid (`1` valid, `0` invalid, `< 0` error).
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[cfg(feature = "norm-engine")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_norm_check_spelling(ptr: *const u8, len: usize) -> i32 {
    clear_error();
    match unsafe { read_utf8_input(ptr, len) } {
        Ok(word) => match service::norm_check_spelling(word) {
            Ok(valid) => i32::from(valid),
            Err(err) => {
                let code = match &err {
                    service::NormServiceError::NotLoaded => ERR_NORM_NOT_LOADED,
                    service::NormServiceError::Engine(_) => ERR_ANALYZER,
                };
                set_norm_service_error(err);
                -(code as i32)
            }
        },
        Err(err) => {
            let code = err.code();
            set_abi_error(err);
            -(code as i32)
        }
    }
}

/// Returns LM + context-ranked spelling suggestions as JSON `SpellSuggestion[]` for a
/// NUL-delimited UTF-8 word array targeting `words[index]`.
///
/// # Safety
/// When `len > 0`, `ptr..ptr + len` must be valid readable UTF-8 memory.
#[cfg(feature = "norm-engine")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_norm_spell_suggest_context(
    ptr: *const u8,
    len: usize,
    index: usize,
    max_results: usize,
) -> *const u8 {
    clear_error();
    match unsafe { read_utf8_input(ptr, len) } {
        Ok(payload) => match service::norm_spell_suggest_context(payload, index, max_results) {
            Ok(out) => write_output(out.into_bytes()),
            Err(err) => {
                set_norm_service_error(err);
                write_output(b"[]".to_vec())
            }
        },
        Err(err) => {
            set_abi_error(err);
            write_output(b"[]".to_vec())
        }
    }
}

// ============================================================================
// Backward-compatible Turkish C ABI aliases (thin 1-line delegations)
// ============================================================================

/// Backward-compatible Turkish alias for [`kokek_init`].
#[unsafe(no_mangle)]
pub extern "C" fn hazirla() -> usize {
    kokek_init()
}

/// Backward-compatible Turkish alias for [`kokek_init`].
#[unsafe(no_mangle)]
pub extern "C" fn kokek_hazirla() -> usize {
    kokek_init()
}

/// Backward-compatible Turkish alias for [`kokek_root_count`].
#[unsafe(no_mangle)]
pub extern "C" fn kokek_kok_sayisi() -> usize {
    kokek_root_count()
}

/// Backward-compatible Turkish alias for [`alloc_bytes`].
#[unsafe(no_mangle)]
pub extern "C" fn ayir(n: usize) -> *mut u8 {
    alloc_bytes(n)
}

/// Backward-compatible Turkish alias for [`kokek_alloc`].
#[unsafe(no_mangle)]
pub extern "C" fn kokek_ayir(n: usize) -> usize {
    kokek_alloc(n)
}

/// Backward-compatible Turkish alias for [`free_bytes`].
///
/// # Safety
/// Same requirements as [`free_bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn birak(p: *mut u8, n: usize) {
    unsafe { free_bytes(p, n) };
}

/// Backward-compatible Turkish alias for [`kokek_free`].
///
/// # Safety
/// Same requirements as [`kokek_free`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_birak(ptr: usize, len: usize) {
    unsafe { kokek_free(ptr, len) };
}

/// Backward-compatible Turkish alias for [`kokek_add_dictionary`].
///
/// # Safety
/// Same requirements as [`read_input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sozluk_ekle(p: *const u8, len: usize) -> usize {
    unsafe { dispatch_add_dictionary(p, len) }
}

/// Backward-compatible Turkish alias for [`kokek_add_dictionary`].
///
/// # Safety
/// Same requirements as [`kokek_add_dictionary`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_sozluk_ekle(ptr: usize, len: usize) -> usize {
    unsafe { kokek_add_dictionary(ptr, len) }
}

/// Backward-compatible Turkish alias for [`kokek_reset_dictionary`].
#[unsafe(no_mangle)]
pub extern "C" fn sozluk_sifirla() -> usize {
    kokek_reset_dictionary()
}

/// Backward-compatible Turkish alias for [`kokek_reset_dictionary`].
#[unsafe(no_mangle)]
pub extern "C" fn kokek_sozluk_sifirla() -> usize {
    kokek_reset_dictionary()
}

/// Backward-compatible Turkish alias for [`kokek_analyze`].
///
/// # Safety
/// Same requirements as [`read_input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cozumle(p: *const u8, len: usize) -> *const u8 {
    unsafe { dispatch_utf8(p, len, b"[]", service::analyze) }
}

/// Backward-compatible Turkish alias for [`kokek_analyze`].
///
/// # Safety
/// Same requirements as [`kokek_analyze`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_cozumle(ptr: usize, len: usize) -> usize {
    unsafe { kokek_analyze(ptr, len) }
}

/// Backward-compatible Turkish alias for [`kokek_analyze_ascii`].
///
/// # Safety
/// Same requirements as [`read_input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cozumle_ascii(p: *const u8, len: usize) -> *const u8 {
    unsafe { dispatch_utf8(p, len, b"[]", service::analyze_ascii) }
}

/// Backward-compatible Turkish alias for [`kokek_analyze_ascii`].
///
/// # Safety
/// Same requirements as [`kokek_analyze_ascii`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_cozumle_ascii(ptr: usize, len: usize) -> usize {
    unsafe { kokek_analyze_ascii(ptr, len) }
}

/// Backward-compatible Turkish alias for [`kokek_root`].
///
/// # Safety
/// Same requirements as [`read_input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kok(p: *const u8, len: usize) -> *const u8 {
    unsafe {
        dispatch_utf8(p, len, b"", |w| {
            service::single_term(w, AnalysisMode::Strict, false)
        })
    }
}

/// Backward-compatible Turkish alias for [`kokek_root`].
///
/// # Safety
/// Same requirements as [`kokek_root`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_kok(ptr: usize, len: usize) -> usize {
    unsafe { kokek_root(ptr, len) }
}

/// Backward-compatible Turkish alias for [`kokek_root_flexible`].
///
/// # Safety
/// Same requirements as [`read_input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kok_esnek(p: *const u8, len: usize) -> *const u8 {
    unsafe {
        dispatch_utf8(p, len, b"", |w| {
            service::single_term(w, AnalysisMode::Flexible, false)
        })
    }
}

/// Backward-compatible Turkish alias for [`kokek_root_flexible`].
///
/// # Safety
/// Same requirements as [`kokek_root_flexible`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_kok_esnek(ptr: usize, len: usize) -> usize {
    unsafe { kokek_root_flexible(ptr, len) }
}

/// Backward-compatible Turkish alias for [`kokek_stem`].
///
/// # Safety
/// Same requirements as [`read_input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn govde(p: *const u8, len: usize) -> *const u8 {
    unsafe {
        dispatch_utf8(p, len, b"", |w| {
            service::single_term(w, AnalysisMode::Strict, true)
        })
    }
}

/// Backward-compatible Turkish alias for [`kokek_stem`].
///
/// # Safety
/// Same requirements as [`kokek_stem`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_govde(ptr: usize, len: usize) -> usize {
    unsafe { kokek_stem(ptr, len) }
}

/// Backward-compatible Turkish alias for [`kokek_stem_flexible`].
///
/// # Safety
/// Same requirements as [`read_input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn govde_esnek(p: *const u8, len: usize) -> *const u8 {
    unsafe {
        dispatch_utf8(p, len, b"", |w| {
            service::single_term(w, AnalysisMode::Flexible, true)
        })
    }
}

/// Backward-compatible Turkish alias for [`kokek_stem_flexible`].
///
/// # Safety
/// Same requirements as [`kokek_stem_flexible`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_govde_esnek(ptr: usize, len: usize) -> usize {
    unsafe { kokek_stem_flexible(ptr, len) }
}

/// Backward-compatible Turkish alias for [`kokek_analyze_text`].
///
/// # Safety
/// Same requirements as [`read_input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn metin(p: *const u8, len: usize) -> *const u8 {
    unsafe {
        dispatch_utf8(p, len, b"{\"sentences\":[]}", |text| {
            service::analyze_text(text, AnalysisMode::Strict)
        })
    }
}

/// Backward-compatible Turkish alias for [`kokek_analyze_text`].
///
/// # Safety
/// Same requirements as [`kokek_analyze_text`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_metin(ptr: usize, len: usize) -> usize {
    unsafe { kokek_analyze_text(ptr, len) }
}

/// Backward-compatible Turkish alias for [`kokek_analyze_text_flexible`].
///
/// # Safety
/// Same requirements as [`read_input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn metin_esnek(p: *const u8, len: usize) -> *const u8 {
    unsafe {
        dispatch_utf8(p, len, b"{\"sentences\":[]}", |text| {
            service::analyze_text(text, AnalysisMode::Flexible)
        })
    }
}

/// Backward-compatible Turkish alias for [`kokek_analyze_text_flexible`].
///
/// # Safety
/// Same requirements as [`kokek_analyze_text_flexible`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kokek_metin_esnek(ptr: usize, len: usize) -> usize {
    unsafe { kokek_analyze_text_flexible(ptr, len) }
}

/// Backward-compatible Turkish alias for [`kokek_result_len`].
#[unsafe(no_mangle)]
pub extern "C" fn sonuc_uzunluk() -> usize {
    kokek_result_len()
}

/// Backward-compatible Turkish alias for [`kokek_result_len`].
#[unsafe(no_mangle)]
pub extern "C" fn kokek_sonuc_uzunluk() -> usize {
    kokek_result_len()
}

#[cfg(test)]
mod tests {
    use super::*;

    static ABI_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn alloc_write_read_free_roundtrip() {
        let _guard = lock_unpoisoned(&ABI_LOCK);
        let payload = "kitaplarımızdan".as_bytes();
        let ptr = alloc_bytes(payload.len());
        assert!(!ptr.is_null());
        assert_eq!(last_error_code(), ERR_NONE);
        unsafe {
            std::ptr::copy_nonoverlapping(payload.as_ptr(), ptr, payload.len());
            let slice = read_input(ptr, payload.len()).unwrap();
            assert_eq!(slice, payload);
            let text = read_utf8_input(ptr, payload.len()).unwrap();
            assert_eq!(text, "kitaplarımızdan");
            free_bytes(ptr, payload.len());
        }
    }

    #[test]
    fn zero_len_alloc_free_and_read_are_safe() {
        let _guard = lock_unpoisoned(&ABI_LOCK);
        let ptr = alloc_bytes(0);
        assert!(!ptr.is_null());
        unsafe {
            assert_eq!(read_input(std::ptr::null(), 0), Ok(&[][..]));
            assert_eq!(read_utf8_input(std::ptr::null(), 0), Ok(""));
            assert_eq!(read_input(ptr, 0), Ok(&[][..]));
            free_bytes(ptr, 0);
            free_bytes(std::ptr::null_mut(), 0);
            free_bytes(std::ptr::null_mut(), 64);
        }
    }

    #[test]
    fn read_input_rejects_null_and_oversized_buffers() {
        let _guard = lock_unpoisoned(&ABI_LOCK);
        let byte: u8 = b'a';
        unsafe {
            assert_eq!(
                read_input(std::ptr::null(), 5),
                Err(WasmAbiError::NullPointer)
            );
            assert_eq!(
                read_utf8_input(std::ptr::null(), 1),
                Err(WasmAbiError::NullPointer)
            );
            assert_eq!(
                read_input(&raw const byte, MAX_INPUT_BYTES + 1),
                Err(WasmAbiError::InputTooLong)
            );
            assert_eq!(
                read_utf8_input(&raw const byte, MAX_INPUT_BYTES + 1),
                Err(WasmAbiError::InputTooLong)
            );
        }

        let too_big = alloc_bytes(MAX_INPUT_BYTES + 1);
        assert!(too_big.is_null());
        assert_eq!(last_error_code(), ERR_INPUT_TOO_LONG);
        assert!(last_error_len() > 0);
        clear_error();
        assert_eq!(last_error_code(), ERR_NONE);
        assert_eq!(last_error_len(), 0);
    }

    #[test]
    fn read_utf8_input_rejects_invalid_utf8() {
        let _guard = lock_unpoisoned(&ABI_LOCK);
        let invalid = [0xffu8, 0xfeu8, 0x80u8];
        let ptr = alloc_bytes(invalid.len());
        assert!(!ptr.is_null());
        unsafe {
            std::ptr::copy_nonoverlapping(invalid.as_ptr(), ptr, invalid.len());
            assert_eq!(
                read_utf8_input(ptr, invalid.len()),
                Err(WasmAbiError::InvalidUtf8)
            );
            free_bytes(ptr, invalid.len());
        }
    }

    #[test]
    fn write_output_and_error_dispatch_lifecycle() {
        let _guard = lock_unpoisoned(&ABI_LOCK);

        let p = write_output(b"{\"ok\":true}".to_vec());
        assert_eq!(result_len(), 11);
        unsafe {
            let bytes = std::slice::from_raw_parts(p, result_len());
            assert_eq!(bytes, b"{\"ok\":true}");
        }

        // Empty output still yields a valid non-null dangling pointer for length 0.
        let empty_p = write_output(Vec::new());
        assert_eq!(result_len(), 0);
        unsafe {
            let bytes = std::slice::from_raw_parts(empty_p, result_len());
            assert!(bytes.is_empty());
        }

        // Null pointer with len > 0 through dispatch_utf8 must NOT trigger UB and must set ERR_NULL_POINTER.
        let err_p = unsafe { dispatch_utf8(std::ptr::null(), 5, b"[]", |s| s.to_string()) };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        assert!(last_error_len() > 0);
        unsafe {
            let out = std::slice::from_raw_parts(err_p, result_len());
            assert_eq!(out, b"[]");
            let msg = std::str::from_utf8(std::slice::from_raw_parts(
                last_error_ptr(),
                last_error_len(),
            ))
            .unwrap();
            assert!(msg.contains("null"), "{msg}");
        }

        // Subsequent valid call resets LAST_ERROR_CODE back to ERR_NONE.
        let ok_in = b"merhaba";
        let ok_p = unsafe { dispatch_utf8(ok_in.as_ptr(), ok_in.len(), b"", |s| s.to_uppercase()) };
        assert_eq!(last_error_code(), ERR_NONE);
        assert_eq!(last_error_len(), 0);
        unsafe {
            let out = std::slice::from_raw_parts(ok_p, result_len());
            assert_eq!(out, b"MERHABA");
        }

        // Fallible dispatch records ERR_ANALYZER cleanly.
        let fail_p = unsafe {
            dispatch_utf8_result(ok_in.as_ptr(), ok_in.len(), b"[]", |_| {
                Err("bad morpheme".to_string())
            })
        };
        assert_eq!(last_error_code(), ERR_ANALYZER);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(fail_p, result_len()), b"[]");
            let msg = std::str::from_utf8(std::slice::from_raw_parts(
                last_error_ptr(),
                last_error_len(),
            ))
            .unwrap();
            assert_eq!(msg, "bad morpheme");
        }
        clear_error();
    }

    #[test]
    fn c_abi_shims_and_poison_recovery_are_sound() {
        let _guard = lock_unpoisoned(&ABI_LOCK);

        // Typed `*mut u8` Turkish C ABI alloc/free round-trip
        let p_tr = ayir(16);
        assert!(!p_tr.is_null());
        unsafe {
            std::ptr::write_bytes(p_tr, b'x', 16);
            assert_eq!(read_utf8_input(p_tr, 16), Ok("xxxxxxxxxxxxxxxx"));
            birak(p_tr, 16);
        }

        // Zero-length `usize` English C ABI alloc/free shims (full non-zero WASM `usize` ABI
        // round-trips are covered under `wasm32` in `wasm/test_kokek.mjs`).
        let zero_addr = kokek_alloc(0);
        assert_ne!(zero_addr, 0);
        unsafe {
            kokek_free(zero_addr, 0);
            kokek_free(0, 0);
        }

        // Result-length and error-inspection C ABI shims
        let _ = write_output(b"abc".to_vec());
        assert_eq!(kokek_result_len(), 3);
        assert_eq!(sonuc_uzunluk(), 3);
        assert_eq!(kokek_sonuc_uzunluk(), 3);

        // `dispatch_add_dictionary` rejects null pointer & invalid UTF-8 without touching Analyzer
        assert_eq!(unsafe { dispatch_add_dictionary(std::ptr::null(), 4) }, 0);
        assert_eq!(kokek_last_error_code(), ERR_NULL_POINTER);
        assert_ne!(kokek_last_error_ptr(), 0);
        assert!(kokek_last_error_len() > 0);

        let bad_utf8 = [0xc0u8, 0xaf];
        assert_eq!(
            unsafe { dispatch_add_dictionary(bad_utf8.as_ptr(), bad_utf8.len()) },
            0
        );
        assert_eq!(kokek_last_error_code(), ERR_INVALID_UTF8);
        clear_error();
        assert_eq!(kokek_last_error_code(), ERR_NONE);

        // Poisoned Mutex recovery via `lock_unpoisoned` never panics
        let poisoned = Mutex::new(41u32);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut g = lock_unpoisoned(&poisoned);
            *g = 42;
            panic!("intentional poison");
        }));
        assert!(poisoned.is_poisoned());
        assert_eq!(*lock_unpoisoned(&poisoned), 42);
    }

    #[test]
    fn informal_and_suggest_abi_error_boundaries() {
        let _guard = lock_unpoisoned(&ABI_LOCK);

        // Null pointer with non-zero length through `dispatch_utf8` / `dispatch_utf8_result` for
        // informal & suggest services -> ERR_NULL_POINTER without touching `Analyzer` (full
        // `wasm32` `usize` shim round-trips are verified in `wasm/test_kokek.mjs`).
        let p_inf = unsafe { dispatch_utf8(std::ptr::null(), 5, b"[]", service::analyze_informal) };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_inf, result_len()), b"[]");
        }

        let p_text = unsafe {
            dispatch_utf8(std::ptr::null(), 5, b"{\"sentences\":[]}", |text| {
                service::analyze_text(text, AnalysisMode::Informal)
            })
        };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        unsafe {
            assert_eq!(
                std::slice::from_raw_parts(p_text, result_len()),
                b"{\"sentences\":[]}"
            );
        }

        let p_root = unsafe {
            dispatch_utf8(std::ptr::null(), 5, b"", |word| {
                service::single_term(word, AnalysisMode::Informal, false)
            })
        };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_root, result_len()), b"");
        }

        let p_stem = unsafe {
            dispatch_utf8(std::ptr::null(), 5, b"", |word| {
                service::single_term(word, AnalysisMode::Informal, true)
            })
        };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_stem, result_len()), b"");
        }

        let p_sug = unsafe { dispatch_utf8_result(std::ptr::null(), 5, b"[]", service::suggest) };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_sug, result_len()), b"[]");
        }

        // Invalid `max_results` and malformed payloads through `dispatch_utf8_result(..., service::suggest)`
        // fail cleanly with `ERR_ANALYZER` before ever touching the global Analyzer.
        for bad_payload in [
            b"ktiap\x00abc".as_slice(),
            b"ktiap\x00-1".as_slice(),
            b"ktiap\x001.5".as_slice(),
            b"ktiap\x005\x00extra".as_slice(),
        ] {
            let out_p = unsafe {
                dispatch_utf8_result(
                    bad_payload.as_ptr(),
                    bad_payload.len(),
                    b"[]",
                    service::suggest,
                )
            };
            assert_eq!(last_error_code(), ERR_ANALYZER);
            unsafe {
                assert_eq!(std::slice::from_raw_parts(out_p, result_len()), b"[]");
            }
            assert!(last_error_len() > 0);
        }

        // Invalid UTF-8 and oversized length for `suggest` dispatch.
        let bad_utf8 = [0xffu8, 0xfeu8];
        let _ = unsafe {
            dispatch_utf8_result(bad_utf8.as_ptr(), bad_utf8.len(), b"[]", service::suggest)
        };
        assert_eq!(last_error_code(), ERR_INVALID_UTF8);

        let byte = b'a';
        let _ = unsafe {
            dispatch_utf8_result(
                &raw const byte,
                MAX_INPUT_BYTES + 1,
                b"[]",
                service::suggest,
            )
        };
        assert_eq!(last_error_code(), ERR_INPUT_TOO_LONG);
        clear_error();
        assert_eq!(last_error_code(), ERR_NONE);
    }

    #[test]
    fn format_analysis_and_to_conllu_abi_boundaries() {
        let _guard = lock_unpoisoned(&ABI_LOCK);

        // Null pointer with non-zero length -> ERR_NULL_POINTER with clean fallbacks.
        let p_fmt =
            unsafe { dispatch_utf8_result(std::ptr::null(), 5, b"[]", service::format_analysis) };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_fmt, result_len()), b"[]");
        }

        let p_conllu =
            unsafe { dispatch_utf8_result(std::ptr::null(), 5, b"", service::to_conllu) };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_conllu, result_len()), b"");
        }

        // Empty payloads pass through alloc/read/dispatch/free with zero leaks under Miri.
        for (payload, f, expected) in [
            (
                b"".as_slice(),
                service::format_analysis as fn(&str) -> Result<String, String>,
                b"[]".as_slice(),
            ),
            (
                b"\x00oflazer\x00strict".as_slice(),
                service::format_analysis as fn(&str) -> Result<String, String>,
                b"[]".as_slice(),
            ),
            (
                b"".as_slice(),
                service::to_conllu as fn(&str) -> Result<String, String>,
                b"".as_slice(),
            ),
            (
                b"\x00copula-and-ki\x00strict".as_slice(),
                service::to_conllu as fn(&str) -> Result<String, String>,
                b"".as_slice(),
            ),
        ] {
            let ptr = alloc_bytes(payload.len());
            assert!(!ptr.is_null());
            unsafe {
                if !payload.is_empty() {
                    std::ptr::copy_nonoverlapping(payload.as_ptr(), ptr, payload.len());
                }
                let out_p = dispatch_utf8_result(ptr, payload.len(), expected, f);
                assert_eq!(last_error_code(), ERR_NONE);
                assert_eq!(std::slice::from_raw_parts(out_p, result_len()), expected);
                free_bytes(ptr, payload.len());
            }
        }

        // Multibyte Turkish UTF-8 buffer round-trip through alloc/read/free.
        let utf8_payload = "kitaplarımızdan\0oflazer\0strict".as_bytes();
        let ptr = alloc_bytes(utf8_payload.len());
        assert!(!ptr.is_null());
        unsafe {
            std::ptr::copy_nonoverlapping(utf8_payload.as_ptr(), ptr, utf8_payload.len());
            assert_eq!(
                read_utf8_input(ptr, utf8_payload.len()),
                Ok("kitaplarımızdan\0oflazer\0strict")
            );
            free_bytes(ptr, utf8_payload.len());
        }

        // Invalid style / mode / arity payloads fail with ERR_ANALYZER before loading Analyzer.
        for bad_fmt in [
            b"kitap\x00bogus".as_slice(),
            b"kitap\x00\x00strict".as_slice(),
            b"kitap\x00oflazer\x00bogus".as_slice(),
            b"kitap\x00oflazer\x00strict\x00extra".as_slice(),
        ] {
            let out_p = unsafe {
                dispatch_utf8_result(
                    bad_fmt.as_ptr(),
                    bad_fmt.len(),
                    b"[]",
                    service::format_analysis,
                )
            };
            assert_eq!(last_error_code(), ERR_ANALYZER);
            assert!(last_error_len() > 0);
            unsafe {
                assert_eq!(std::slice::from_raw_parts(out_p, result_len()), b"[]");
            }
        }

        for bad_conllu in [
            b"Evdeki.\x00bogus".as_slice(),
            b"Evdeki.\x00\x00strict".as_slice(),
            b"Evdeki.\x00none\x00bogus".as_slice(),
            b"Evdeki.\x00none\x00strict\x00extra".as_slice(),
        ] {
            let out_p = unsafe {
                dispatch_utf8_result(
                    bad_conllu.as_ptr(),
                    bad_conllu.len(),
                    b"",
                    service::to_conllu,
                )
            };
            assert_eq!(last_error_code(), ERR_ANALYZER);
            assert!(last_error_len() > 0);
            unsafe {
                assert_eq!(std::slice::from_raw_parts(out_p, result_len()), b"");
            }
        }

        // Invalid UTF-8 and oversized length for both dispatches.
        let bad_utf8 = [0xffu8, 0xfeu8];
        let _ = unsafe {
            dispatch_utf8_result(
                bad_utf8.as_ptr(),
                bad_utf8.len(),
                b"[]",
                service::format_analysis,
            )
        };
        assert_eq!(last_error_code(), ERR_INVALID_UTF8);

        let _ = unsafe {
            dispatch_utf8_result(bad_utf8.as_ptr(), bad_utf8.len(), b"", service::to_conllu)
        };
        assert_eq!(last_error_code(), ERR_INVALID_UTF8);

        let byte = b'a';
        let _ = unsafe {
            dispatch_utf8_result(
                &raw const byte,
                MAX_INPUT_BYTES + 1,
                b"[]",
                service::format_analysis,
            )
        };
        assert_eq!(last_error_code(), ERR_INPUT_TOO_LONG);

        let _ = unsafe {
            dispatch_utf8_result(
                &raw const byte,
                MAX_INPUT_BYTES + 1,
                b"",
                service::to_conllu,
            )
        };
        assert_eq!(last_error_code(), ERR_INPUT_TOO_LONG);
        clear_error();
        assert_eq!(last_error_code(), ERR_NONE);
    }

    #[cfg(feature = "norm-engine")]
    fn build_minimal_valid_kkn1() -> Vec<u8> {
        use kokek_norm::{CHAR_SCHEMA_HASH, DEASC_SCHEMA_HASH, KKN1_HEADER_LEN, NORM_SCHEMA_HASH};

        const SEC_LENS: [usize; 8] = [32, 32, 288, 40, 40, 24, 48, 40];
        let payload_len: usize = SEC_LENS.iter().sum();
        let total_len = KKN1_HEADER_LEN + payload_len;
        let mut buf = vec![0u8; total_len];

        buf[0..4].copy_from_slice(b"KKN1");
        buf[4..6].copy_from_slice(&1u16.to_le_bytes());
        buf[6..8].copy_from_slice(&1u16.to_le_bytes()); // FLAG_BOOTSTRAP
        buf[12..16].copy_from_slice(&(total_len as u32).to_le_bytes());
        buf[16..24].copy_from_slice(&CHAR_SCHEMA_HASH.to_le_bytes());
        buf[24..32].copy_from_slice(&DEASC_SCHEMA_HASH.to_le_bytes());
        buf[32..40].copy_from_slice(&NORM_SCHEMA_HASH.to_le_bytes());
        buf[40..44].copy_from_slice(&(-12.0f32).to_le_bytes());
        buf[44..48].copy_from_slice(&0.0f32.to_le_bytes());
        buf[48..52].copy_from_slice(&1.0f32.to_le_bytes()); // bi_scale
        buf[52..56].copy_from_slice(&(-1.5f32).to_le_bytes()); // bi_missing_penalty
        buf[56..60].copy_from_slice(&1.0f32.to_le_bytes()); // char_scale
        buf[60..64].copy_from_slice(&1.0f32.to_le_bytes()); // deasc_scale
        buf[64..68].copy_from_slice(&1.0f32.to_le_bytes()); // norm_scale
        buf[120..124].copy_from_slice(&8u32.to_le_bytes()); // section_count

        let mut off = KKN1_HEADER_LEN;
        for (i, &len) in SEC_LENS.iter().enumerate() {
            let slot = 160 + i * 8;
            buf[slot..slot + 4].copy_from_slice(&(off as u32).to_le_bytes());
            buf[slot + 4..slot + 8].copy_from_slice(&(len as u32).to_le_bytes());
            off += len;
        }

        // Compute IEEE CRC-32 over buf[0..8] || buf[12..]
        let mut crc = 0xFFFF_FFFFu32;
        for &b in buf[0..8].iter().chain(buf[12..].iter()) {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if (crc & 1) != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        crc = !crc;
        buf[8..12].copy_from_slice(&crc.to_le_bytes());
        buf
    }

    #[cfg(feature = "norm-engine")]
    #[test]
    fn norm_alloc_limits_and_abort_free_are_sound() {
        let _guard = lock_unpoisoned(&ABI_LOCK);

        // Existing `alloc_bytes` must still reject > MAX_INPUT_BYTES (4 MiB).
        assert!(alloc_bytes(MAX_INPUT_BYTES + 1).is_null());
        assert_eq!(last_error_code(), ERR_INPUT_TOO_LONG);

        // `kokek_norm_alloc` rejects 0 and MAX_NORM_MODEL_BYTES + 1 (16 MiB + 1).
        assert!(kokek_norm_alloc(0).is_null());
        assert_ne!(last_error_code(), ERR_NONE);
        assert!(kokek_norm_alloc(MAX_NORM_MODEL_BYTES + 1).is_null());
        assert_eq!(last_error_code(), ERR_INPUT_TOO_LONG);

        // Safe abort path: allocate + free without loading -> zero leaks.
        let p = kokek_norm_alloc(64);
        assert!(!p.is_null());
        assert_eq!(last_error_code(), ERR_NONE);
        unsafe {
            std::ptr::write_bytes(p, 0xAB, 64);
            kokek_norm_free_alloc(p, 64);
            // Null / zero free are harmless no-ops.
            kokek_norm_free_alloc(std::ptr::null_mut(), 64);
            kokek_norm_free_alloc(std::ptr::null_mut(), 0);
        }
        clear_error();
    }

    #[cfg(feature = "norm-engine")]
    #[test]
    fn norm_owned_load_corrupt_crc_lifecycle_and_reload() {
        let _guard = lock_unpoisoned(&ABI_LOCK);
        kokek_norm_unload();
        assert_eq!(kokek_norm_is_loaded(), 0);

        // Calling operations while unloaded reports ERR_NORM_NOT_LOADED cleanly.
        let empty: [u8; 0] = [];
        let p_deasc = unsafe { kokek_norm_deasciify(empty.as_ptr(), 0, 0) };
        assert_eq!(last_error_code(), ERR_NORM_NOT_LOADED);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_deasc, result_len()), b"");
        }
        let p_norm = unsafe { kokek_norm_normalize(empty.as_ptr(), 0, 0) };
        assert_eq!(last_error_code(), ERR_NORM_NOT_LOADED);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_norm, result_len()), b"");
        }
        assert!(unsafe { kokek_norm_check_spelling(empty.as_ptr(), 0) } < 0);
        assert_eq!(last_error_code(), ERR_NORM_NOT_LOADED);
        let p_sug = unsafe { kokek_norm_spell_suggest_context(empty.as_ptr(), 0, 0, 5) };
        assert_eq!(last_error_code(), ERR_NORM_NOT_LOADED);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_sug, result_len()), b"[]");
        }

        // Null / zero / oversized arguments to `kokek_norm_load_owned` fail cleanly without UB.
        assert!(unsafe { kokek_norm_load_owned(std::ptr::null_mut(), 16) } < 0);
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        assert!(unsafe { kokek_norm_load_owned(std::ptr::null_mut(), 0) } < 0);
        assert_ne!(last_error_code(), ERR_NONE);
        let mut dummy = 0u8;
        assert!(unsafe { kokek_norm_load_owned(&raw mut dummy, MAX_NORM_MODEL_BYTES + 1) } < 0);
        assert_eq!(last_error_code(), ERR_INPUT_TOO_LONG);

        // Corrupted CRC buffer is reclaimed & dropped cleanly (zero leaks!) and model stays unloaded.
        let valid = build_minimal_valid_kkn1();
        let mut corrupt = valid.clone();
        let last_idx = corrupt.len() - 1;
        corrupt[last_idx] ^= 0xFF;
        let bad_ptr = kokek_norm_alloc(corrupt.len());
        assert!(!bad_ptr.is_null());
        unsafe {
            std::ptr::copy_nonoverlapping(corrupt.as_ptr(), bad_ptr, corrupt.len());
            assert!(kokek_norm_load_owned(bad_ptr, corrupt.len()) < 0);
        }
        assert_eq!(last_error_code(), ERR_ANALYZER);
        assert!(last_error_len() > 0);
        assert_eq!(kokek_norm_is_loaded(), 0);

        // Valid load -> operations -> corrupted reload preserves valid model -> unload -> reload.
        let ok_ptr = kokek_norm_alloc(valid.len());
        assert!(!ok_ptr.is_null());
        unsafe {
            std::ptr::copy_nonoverlapping(valid.as_ptr(), ok_ptr, valid.len());
            assert_eq!(kokek_norm_load_owned(ok_ptr, valid.len()), 0);
        }
        assert_eq!(last_error_code(), ERR_NONE);
        assert_eq!(kokek_norm_is_loaded(), 1);

        // Corrupted reload MUST NOT clobber previously loaded valid model and must not leak!
        let bad_ptr2 = kokek_norm_alloc(corrupt.len());
        assert!(!bad_ptr2.is_null());
        unsafe {
            std::ptr::copy_nonoverlapping(corrupt.as_ptr(), bad_ptr2, corrupt.len());
            assert!(kokek_norm_load_owned(bad_ptr2, corrupt.len()) < 0);
        }
        assert_eq!(last_error_code(), ERR_ANALYZER);
        assert_eq!(kokek_norm_is_loaded(), 1);

        // Valid loaded calls on empty/fast-path inputs exercise full ABI paths under Miri.
        let p_d = unsafe { kokek_norm_deasciify(empty.as_ptr(), 0, 0) };
        assert_eq!(last_error_code(), ERR_NONE);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_d, result_len()), b"");
        }

        let p_n = unsafe { kokek_norm_normalize(empty.as_ptr(), 0, 0) };
        assert_eq!(last_error_code(), ERR_NONE);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_n, result_len()), b"");
        }

        let p_nd = unsafe { kokek_norm_normalize(empty.as_ptr(), 0, 1 << 8) };
        assert_eq!(last_error_code(), ERR_NONE);
        unsafe {
            assert_eq!(
                std::slice::from_raw_parts(p_nd, result_len()),
                b"{\"text\":\"\",\"edits\":[]}"
            );
        }

        assert_eq!(unsafe { kokek_norm_check_spelling(empty.as_ptr(), 0) }, 0);
        assert_eq!(last_error_code(), ERR_NONE);

        let p_sc = unsafe { kokek_norm_spell_suggest_context(empty.as_ptr(), 0, 0, 5) };
        assert_eq!(last_error_code(), ERR_NONE);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(p_sc, result_len()), b"[]");
        }

        // Invalid flags & null-pointer boundaries while loaded.
        let _ = unsafe { kokek_norm_deasciify(empty.as_ptr(), 0, 0xFFFF) };
        assert_eq!(last_error_code(), ERR_ANALYZER);
        let _ = unsafe { kokek_norm_normalize(empty.as_ptr(), 0, 0xFFFF) };
        assert_eq!(last_error_code(), ERR_ANALYZER);
        let _ = unsafe { kokek_norm_deasciify(std::ptr::null(), 4, 0) };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        let _ = unsafe { kokek_norm_normalize(std::ptr::null(), 4, 0) };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        assert!(unsafe { kokek_norm_check_spelling(std::ptr::null(), 4) } < 0);
        assert_eq!(last_error_code(), ERR_NULL_POINTER);
        let _ = unsafe { kokek_norm_spell_suggest_context(std::ptr::null(), 4, 0, 5) };
        assert_eq!(last_error_code(), ERR_NULL_POINTER);

        // Unload -> verify unloaded -> reload cleanly -> unload (zero leaks at exit).
        kokek_norm_unload();
        assert_eq!(kokek_norm_is_loaded(), 0);
        let reload_ptr = kokek_norm_alloc(valid.len());
        assert!(!reload_ptr.is_null());
        unsafe {
            std::ptr::copy_nonoverlapping(valid.as_ptr(), reload_ptr, valid.len());
            assert_eq!(kokek_norm_load_owned(reload_ptr, valid.len()), 0);
        }
        assert_eq!(kokek_norm_is_loaded(), 1);
        kokek_norm_unload();
        assert_eq!(kokek_norm_is_loaded(), 0);
        clear_error();
    }
}
