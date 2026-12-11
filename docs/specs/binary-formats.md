# Binary Formats Specification (`KKL2`, `KKM1` & `KKN1`)

> **Status:** v0.5 Architecture Specification (`KKL2` `version = 2` via [ADR-0005](../adr/0005-kkl2-sparse-attrs-and-multipron.md), `KKM1` `version = 1` via [ADR-0002](../adr/0002-versioned-zero-copy-binary-formats.md), and `KKN1` `version = 1` via [ADR-0007](../adr/0007-kkn1-shared-norm-format-and-dual-decoders.md))  
> **Scope:** Byte-exact, zero-copy, zero-dependency binary storage formats for `kokek-core` (`crates/kokek-core`) and `kokek-norm` (`crates/kokek-norm`), produced offline by `kokek-compiler` (`KKL2`, `KKM1`, `KKN1`) and `kokek-train`.  
> **Lexicon Source:** Pinned Zemberek-NLP commit `4ff1701951f6c145813da2f24da1a758c1028874` (6 `.dict` files, `67,511` non-empty/non-comment entries across `67,561` lines; `locations-tr.dict` excluded).

---

## 1. Design Goals & Non-Negotiable Constraints

1. **Zero runtime crate dependencies:** All decoding, checksum verification, prefix scanning, and quantized lookups in `kokek-core` MUST be implemented in pure `std` Rust with zero external crates (no `rkyv`, `bincode`, `byteorder`, `crc32fast`, `bytemuck`, or `fxhash` dependencies).
2. **Zero `unsafe` in `kokek-core`:** Every multi-byte integer and float MUST be read via safe `from_le_bytes` helpers (`u16::from_le_bytes`, `u32::from_le_bytes`, `u64::from_le_bytes`, `f32::from_le_bytes`). Static embedded images additionally use a safe `#[repr(C, align(8))]` wrapper for hardware alignment optimality, while external `&[u8]` slices work safely at any byte alignment and on any host endianness.
3. **Eliminate all 4× duplicate runtime `.dict` parses:** Today, `kokek` parses embedded `.dict` text up to four independent times at runtime:
   - `src/sozluk.rs::Sozluk::yukle()` — 6 `.dict` files (816,345 B), `108.4 ms` startup, `48.0 MB` RSS (`64.9 MB` `VmHWM`).
   - `src/lib.rs::govde_taban_haritasi()` — invokes `Sozluk::yukle()` a **second** time on first `Analiz::govde()` call (`160.5 ms`, spiking `VmHWM` to `116.9–124.2 MB`).
   - `src/secim.rs::sozluk_kok_turleri()` — re-parses 5 verified `.dict` files on first UD lemma/UPOS call (`OnceLock<HizliMap<u64, u32>>`).
   - `src/bolutleme.rs::kisaltma_tablosu()` — parses `noktali-kisaltmalar.txt` + re-parses `master-dictionary.dict` (368,797 B) on first tokenization (`4.73 ms`), and causes a duplicate copy of `master-dictionary.dict` in `wasm/kokek_wasm.wasm`'s data section.
   
   `KKL1` unifies all four into a single precompiled, zero-copy artifact (`lexicon.kkl1`) with **0 bytes of heap allocation on load** and **100.00% verified bit-exact parity**.
4. **Zero-copy quantized models with drift protection:** `KKM1` replaces raw headerless `(u64, f32)` streams (`src/secim.rs::Model::bayt/baytlardan`) with versioned, CRC-protected, schema-hashed, `i16`-quantized radix-bucketed tables (`secim.kkm1`, `lemma.kkm1`, `upos.kkm1`) with **0 ms static load time**, **0 bytes of heap allocation**, and **100% lossless 64-bit exact key matching**.
5. **Strict license & Cargo feature isolation:** Default `kokek-core` (`default = []`) embeds only `lexicon.kkl1` (Apache-2.0) and `secim.kkm1` (MIT), yielding a pure `MIT OR Apache-2.0` binary. CC BY-SA 4.0 UD models (`lemma.kkm1`, `upos.kkm1`) are strictly gated behind `#[cfg(feature = "ud")]`.
6. **Panic-free validation:** Loading corrupted, truncated, or mismatched bytes MUST return a typed `KokekError` variant — never `.unwrap()`, slice-bounds panic, or integer overflow.

---

## 2. Shared Primitives, Endianness, Checksum & Error Contract

### 2.1 Byte Order & Alignment Safety

- **Endianness:** All integers (`u16`, `u32`, `u64`, `i16`) and IEEE-754 floats (`f32`) are stored in **little-endian** byte order.
- **Section alignment:** Every section in `KKL1` starts at a 4-byte aligned file offset (and total file size is padded to an 8-byte multiple with `0x00` bytes). Every `u64` array in `KKM1` starts at an 8-byte aligned file offset (`135_208` for `Analysis`/`Lemma`, `135_216` for `Upos`).
- **Safe zero-`unsafe` decoding:** `kokek-core` reads fields strictly via bounds-checked helpers backed by `from_le_bytes`:

```rust
#[inline]
fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let b: [u8; 2] = buf.get(off..off.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_le_bytes(b))
}

#[inline]
fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let b: [u8; 4] = buf.get(off..off.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(b))
}

#[inline]
fn read_u64_le(buf: &[u8], off: usize) -> Option<u64> {
    let b: [u8; 8] = buf.get(off..off.checked_add(8)?)?.try_into().ok()?;
    Some(u64::from_le_bytes(b))
}

#[inline]
fn read_i16_le(buf: &[u8], off: usize) -> Option<i16> {
    let b: [u8; 2] = buf.get(off..off.checked_add(2)?)?.try_into().ok()?;
    Some(i16::from_le_bytes(b))
}

#[inline]
fn read_f32_le(buf: &[u8], off: usize) -> Option<f32> {
    let b: [u8; 4] = buf.get(off..off.checked_add(4)?)?.try_into().ok()?;
    Some(f32::from_le_bytes(b))
}
```

- **Proof of alignment & memory safety:**
  1. `from_le_bytes` copies fixed-size `[u8; N]` arrays by value; LLVM compiles this to a single `mov`/`ldr` instruction on little-endian architectures (`x86_64`, `aarch64`, `wasm32`) with zero pointer casts and zero alignment preconditions.
  2. Consequently, passing an arbitrarily aligned `&[u8]` (e.g., from Python `bytes`, network buffers, or `mmap` slices at odd offsets) is 100% sound with **zero `unsafe` blocks**.
  3. For static `include_bytes!` blobs in `.rodata`, `kokek-core` wraps them in a safe alignment helper so every internal 8-byte/4-byte array also sits on a natural hardware boundary (eliminating split-cache-line loads on `wasm32`/`aarch64`):

```rust
#[repr(C, align(8))]
pub struct AlignedBytes<const N: usize>(pub [u8; N]);

impl<const N: usize> AlignedBytes<N> {
    #[inline]
    pub const fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

// Usage in crates/kokek-core/src/lexicon/embedded.rs:
static LEXICON_BYTES: AlignedBytes<{ include_bytes!("../../data/lexicon.kkl1").len() }> =
    AlignedBytes(*include_bytes!("../../data/lexicon.kkl1"));
```

  Because `AlignedBytes` only widens alignment and exposes `&[u8]`, it requires **zero `unsafe`**.

### 2.2 Checksum Algorithm (`IEEE 802.3 CRC-32`)

Both `KKL1` and `KKM1` use standard **IEEE 802.3 CRC-32** (reflected polynomial `0xEDB8_8320`, initial state `0xFFFF_FFFF`, final XOR `0xFFFF_FFFF` — identical to `zlib.crc32`, PNG, and gzip). Implemented in ~20 lines of pure safe Rust with a compile-time `const` 256-entry lookup table (`1 KiB` `.rodata`, zero external crates):

```rust
const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut j = 0;
        while j < 8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
            j += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

pub fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    crc = !crc;
    for &b in bytes {
        crc = CRC32_TABLE[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}
```

- **Two loading tiers:**
  - `from_bytes(bytes: &'a [u8]) -> Result<Self, KokekError>`: Full header, structural bounds, UTF-8 validity (for `KKL1` string pool), and **full CRC-32** verification. Required for all external/user-provided binaries (`~1.4 ms` for 1.72 MiB `KKL1`; `~1.1 ms` for 1.38 MiB `secim.kkm1`).
  - `from_static_verified(bytes: &'static [u8]) -> Result<Self, KokekError>` (`pub(crate)`): Validates magic, version, schema hash, model kind, and section bounds in **O(1) (`< 0.01 ms`)**, skipping the linear CRC-32 and UTF-8 scan in release builds on compile-time `include_bytes!` artifacts (in `#[cfg(debug_assertions)]` and CI unit tests, full CRC-32 and UTF-8 checks still run unconditionally).

### 2.3 Canonical `KokekError` Variants Used by Binary Readers

Aligned 100% with `docs/ARCHITECTURE.md` and `docs/specs/core-engine.md`:

| `KokekError` Variant | Trigger Condition |
|---|---|
| `InvalidMagic { expected: [u8; 4], found: [u8; 4] }` | Header bytes `0..4` do not match `b"KKL1"` or `b"KKM1"`. |
| `UnsupportedVersion { format: &'static str, found: u16, supported: u16 }` | `version != 2` for `KKL2` (`b"KKL1"`) or `version != 1` for `KKM1`. |
| `TruncatedData { format: &'static str, expected_min: usize, actual: usize }` | Slice shorter than header or any declared section `[offset..offset+len]` exceeds `bytes.len()`. |
| `CorruptChecksum { format: &'static str, expected: u32, actual: u32 }` | Computed IEEE CRC-32 does not match header `crc32`. |
| `InvalidLayout { format: &'static str, detail: &'static str }` | Alignment violation, non-zero reserved bytes, non-monotonic offsets, invalid `quant_type`/`pos`/`flags`, non-finite or `<= 0.0` `scale`, invalid UTF-8 in `string_pool`, or out-of-range `root_id`/`stem_id`/`posting_offset`. |
| `SchemaMismatch { model: &'static str, expected: u64, found: u64 }` | `KKM1` header `schema_hash` does not match the compiled feature extractor schema constant. |
| `ModelKindMismatch { expected: u8, found: u8 }` | Loading a `KKM1` file with the wrong constructor (e.g., passing `lemma.kkm1` to `Analysis` or `UposModel`). |
| `InvalidDictionaryLine { line: usize, detail: String }` | Malformed Zemberek `.dict` line passed to `OverlayLexicon::add_dictionary()` (or `kokek-compiler`). |

### 2.4 Canonical `StrRef` & 2-Level Superblock Offset Encoding

Both `KKL1` and `KKM1` use two zero-copy primitives:

1. **`StrRef` — `(offset: u32, len: u16)`:** A 6-byte logical slice descriptor into the UTF-8 `string_pool` arena (`&string_pool[offset as usize .. offset as usize + len as usize]`). Supports string pools up to 4 GiB and strings up to 65,535 bytes (actual `kokek` lexicon pool: `516,295 B`, max string length: `24 B`).
2. **2-Level Monotonic Offset Array (`Offset2L<BLOCK>`):** Stores `N + 1` monotonically non-decreasing `u32` offsets in **~2.02 bytes/entry** (half the size of `[u32; N + 1]`) with O(1) random access and zero decompression:
   - `num_superblocks = (N + BLOCK - 1) / BLOCK` (for `N > 0`, `0` if `N == 0`).
   - `superblocks: [u32; num_superblocks + 1]` — absolute `u32` base offset at index `sb * BLOCK`, with final sentinel `superblocks[num_superblocks] = total_end`.
   - `rel_offsets: [u16; N]` — relative offset `offset[i] - superblocks[i / BLOCK]`.
   - **O(1) range query `(start, end)` for index `i` (`0 <= i < N`):**
     ```rust
     let sb = i / BLOCK;
     let base = read_u32(superblocks, sb);
     let start = base + u32::from(read_u16(rel_offsets, i));
     let end = if (i + 1) % BLOCK != 0 && i + 1 < n {
         base + u32::from(read_u16(rel_offsets, i + 1))
     } else {
         read_u32(superblocks, sb + 1)
     };
     ```
   - `KKL1` uses `BLOCK = 256` (max observed block delta across Zemberek dicts: `301` for `g_rec_start`, `~2,100` for `g_str_off`, `~270` for `a_tgt_start` — all `<< 65,535`).
   - `KKM1` uses `BLOCK = 64` for its `65,536`-bucket radix index (`1,025` superblocks; max observed `rel_offsets` block delta: `201` in `secim`, `146` in `lemma`, `91` in grouped `upos` — `> 300×` headroom below `65,535`).

---

## 3. `KKL2` (`version = 2`) — Zero-Copy Compiled Lexicon Binary Format

Canonical filenames: `lexicon.kkl1` (full 6-dict) and `lexicon_slim.kkl1` (verified 5-dict), generated offline by `crates/kokek-compiler` from pinned Zemberek-NLP commit `4ff1701951f6c145813da2f24da1a758c1028874` (`data/zemberek/*.dict` and `data/zemberek/noktali-kisaltmalar.txt`; `locations-tr.dict` excluded). See [ADR-0005](../adr/0005-kkl2-sparse-attrs-and-multipron.md) for the v1 → v2 rationale.

### 3.1 Exact 208-Byte Header Layout (`version = 2`)

All offsets are relative to byte `0` of the file. Total header size = **208 bytes** (8-byte aligned).

| Byte Offset | Size | Field | Type | Value / Semantics |
|---:|---:|---|---|---|
| `0..4` | 4 | `magic` | `[u8; 4]` | `b"KKL1"` (`0x4B, 0x4B, 0x4C, 0x31`) |
| `4..6` | 2 | `version` | `u16` | `2` (`KKL2`; v1 files fail fast with `UnsupportedVersion { format: "KKL1", found: 1, supported: 2 }`) |
| `6..8` | 2 | `flags` | `u16` | Bit `0`: `FLAG_INCLUDES_CORPUS_PROPER` (`1` for full 6-dict build, `0` for verified-only 5-dict slim build). Bits `1..15`: reserved (`0`). |
| `8..16` | 8 | `lexicon_hash` | `u64` | First 8 bytes (LE `u64`) of SHA-256 over the canonical ordered source input stream (`master-dictionary.dict`, `non-tdk.dict`, `proper.dict`, `person-names.dict`, `abbreviations.dict`, [`proper-from-corpus.dict`], `noktali-kisaltmalar.txt`). |
| `16..20` | 4 | `crc32` | `u32` | IEEE CRC-32 over header bytes `0..16` ‖ header bytes `20..208` ‖ all payload bytes `208..file_len`. |
| `20..24` | 4 | `root_count` | `u32` | Total unique roots `R` (`67_465` full; `40_815` slim). |
| `24..28` | 4 | `verified_root_count` | `u32` | Verified 5-dict root boundary `V` (`40_815`). Roots `0..V` are tier-2 (verified); roots `V..R` are tier-1 (`proper-from-corpus.dict`). |
| `28..32` | 4 | `stem_count` | `u32` | Unique surface stems `S` (`69_065` full; `43_319` slim). |
| `32..36` | 4 | `stem_record_count` | `u32` | Total `StemRecord` entries `G_N` (`74_917` full; `48_254` slim). |
| `36..40` | 4 | `ascii_stem_count` | `u32` | Unique ASCII-folded stem keys `A_K` (`23_983` full; `18_480` slim). |
| `40..44` | 4 | `ascii_target_count` | `u32` | Total target `StemId` entries `A_N` (`24_511` full; `18_888` slim). |
| `44..48` | 4 | `abbr_count` | `u32` | Tokenizer abbreviations count `T_A` (`193`). |
| `48..52` | 4 | `extra_ham_count` | `u32` | Roots with `ham != kok` (`1_441`). |
| `52..56` | 4 | `extra_pron_count` | `u32` | Total pronunciation records in Section 12, including multi-pronunciation alternatives (`2_197` full across `2_119` roots / `75` multi-pron roots; `1_792` slim). |
| `56..60` | 4 | `extra_comp_count` | `u32` | Roots with `bilesik_kok` (`928`). |
| `60..64` | 4 | `extra_vstem_count` | `u32` | Roots with non-`DusmeDegisik` vowel-requiring stem (`4_641`). |
| `64..68` | 4 | `extra_attr_count` | `u32` | Roots with non-empty `ExtRootFlags` in Section 16 (`410` full; `401` slim). |
| `68..72` | 4 | `reserved` | `u32` | Must be `0` (`InvalidLayout` otherwise). |
| `72..208` | 136 | `sections` | `[(u32, u32); 17]` | 17 section descriptors `(offset: u32, byte_len: u32)`, each 4-byte aligned. |

### 3.2 Section Directory & Exact Measured Byte Sizes (Full 6-Dict 2026 Zemberek Lexicon)

Measured directly on `data/zemberek/*` pinned at Zemberek commit `4ff1701951f6c145813da2f24da1a758c1028874`:

| Sec # | Name | File Offset | Byte Length | Alignment | Description |
|---:|---|---:|---:|---:|---|
| 0 | `string_pool` | `208` | `523,928` | 4 | Contiguous UTF-8 arena: first `S` sorted surface stems, followed by deduplicated extra strings (`ham`, `okunus`, `bilesik_kok`, `abbr`). |
| 1 | `g_prefix2` | `524,136` | `5,284` | 4 | `[u32; 1321]` monotonic 2-char Turkish prefix index over `G`. |
| 2 | `g_str_off_2l` | `529,420` | `139,214` | 4 | `Offset2L<256>` mapping `stem_id -> (offset: u32, len: u16)` in `string_pool`. |
| 3 | `g_rec_start_2l` | `668,636` | `139,214` | 4 | `Offset2L<256>` mapping `stem_id -> range` in `g_records`. |
| 4 | `g_records` | `807,852` | `299,668` | 4 | `[u32; 74_917]` bitpacked `StemRecord` (`GovdeRecord`) values. |
| 5 | `a_prefix2` | `1,107,520` | `5,284` | 4 | `[u32; 1321]` monotonic 2-char prefix index over sorted ASCII keys `A`. |
| 6 | `a_tgt_start_2l` | `1,112,804` | `48,346` | 4 | `Offset2L<256>` mapping `ascii_id -> range` in `a_targets`. |
| 7 | `a_targets` | `1,161,152` | `98,044` | 4 | `[u32; 24_511]` target `StemId` indices into `G` (sorted ascending per ASCII key). |
| 8 | `root_stem_id` | `1,259,196` | `269,860` | 4 | `[u32; 67_465]` canonical surface `StemId` of `root.kok`. |
| 9 | `root_flags` | `1,529,056` | `134,930` | 2 | `[u16; 67_465]` bitpacked `RootFlags` (11 `Oznitelik` bits + `zaman` + 4 sparse-extra bits). |
| 10 | `root_pos` | `1,663,988` | `67,465` | 1 | `[u8; 67_465]` canonical POS tag (`1..=19`, matching `secim::tur_no`). |
| 11 | `extra_ham` | `1,731,456` | `17,292` | 4 | `[(root_id: u32, str_off: u32, str_len: u16, pad: u16); 1_441]`, strictly ascending by `root_id`. |
| 12 | `extra_pron` | `1,748,748` | `26,364` | 4 | `[(root_id: u32, str_off: u32, str_len: u16, pad: u16); 2_197]`, stably sorted **non-decreasing** by `root_id` (allows contiguous duplicate `root_id` records for multi-pronunciation roots; queried via `lower_bound` / `equal_range` → `PronIter<'a>`). |
| 13 | `extra_comp` | `1,775,112` | `11,136` | 4 | `[(root_id: u32, str_off: u32, str_len: u16, pad: u16); 928]`, strictly ascending by `root_id`. |
| 14 | `extra_vstem` | `1,786,248` | `37,128` | 4 | `[(root_id: u32, vowel_stem_id: u32); 4_641]`, strictly ascending by `root_id`. |
| 15 | `abbreviations` | `1,823,376` | `1,544` | 4 | `[(str_off: u32, str_len: u16, flags: u8, pad: u8); 193]`, sorted by UTF-8 bytes. |
| 16 | `extra_attrs` | `1,824,920` | `3,280` | 4 | `[(root_id: u32, ext_flags: u16, pad: u16); 410]`, strictly ascending by `root_id`, `pad == 0`, `(ext_flags & !0x3FFF) == 0`. |
| — | *Tail pad (to 8B)* | `1,828,200` | `0` | — | Zero padding (`0` bytes on full; `4` bytes on slim). |
| **Total** | **`lexicon.kkl1`** | **0** | **`1,828,200`** | **8** | **1.74 MiB raw / `655,784 B` (0.63 MiB) gzip-9** (`lexicon_slim.kkl1`: **`1,209,400 B`** raw / **`440,913 B`** gzip-9) |

### 3.3 Record Layouts & Bitpacking

#### 3.3.1 Compact `Kok` (`RootRecord`) — SoA Storage (7 B/root + sparse extras)

Instead of 11 separate `bool`s + `zaman: bool` + four heap `String`/`Option<String>` fields (~128+ B/root with heap overhead in `src/sozluk.rs::Kok`), every root `root_id` (`0..root_count`) is stored across three zero-padding parallel arrays (`root_stem_id`, `root_flags`, `root_pos` = **7 bytes/root**):

- **`root_stem_id[root_id]: u32`**: `StemId` in `G` whose surface string equals `root.kok` (invariant: 100% of roots appear as a surface stem in `G`, verified on all 66,770 roots). Thus `root_kok_str(root_id) == stem_str(root_stem_id[root_id])`.
- **`root_pos[root_id]: u8`**: Canonical POS code matching `src/secim.rs::tur_no` (`1..=19`), so POS bitmasks (`1u32 << pos`) require zero translation table:

| Code | `Pos` Variant | Legacy `Tur` | Code | `Pos` Variant | Legacy `Tur` |
|---:|---|---|---:|---|---|
| `1` | `Pos::Noun` | `Tur::Isim` | `11` | `Pos::Conjunction` | `Tur::Baglac` |
| `2` | `Pos::ProperNoun` | `Tur::OzelIsim` | `12` | `Pos::Interjection` | `Tur::Unlem` |
| `3` | `Pos::Abbreviation` | `Tur::Kisaltma` | `13` | `Pos::Determiner` | `Tur::Belirleyici` |
| `4` | `Pos::Pronoun(Personal)` | `Tur::Zamir(Kisi)` | `14` | `Pos::Duplicator` | `Tur::Ikileme` |
| `5` | `Pos::Verb` | `Tur::Fiil` | `15` | `Pos::Pronoun(Demonstrative)` | `Tur::Zamir(Isaret)` |
| `6` | `Pos::Adjective` | `Tur::Sifat` | `16` | `Pos::Pronoun(Reflexive)` | `Tur::Zamir(Donus)` |
| `7` | `Pos::Numeral` | `Tur::Sayi` | `17` | `Pos::Pronoun(Question)` | `Tur::Zamir(Soru)` |
| `8` | `Pos::Adverb` | `Tur::Zarf` | `18` | `Pos::Pronoun(Quantifier)` | `Tur::Zamir(Miktar)` |
| `9` | `Pos::Postposition` | `Tur::Edat` | `19` | `Pos::Pronoun(Other)` | `Tur::Zamir(Diger)` |
| `10` | `Pos::Question` | `Tur::Soru` | `0, 20..` | *Invalid* (`InvalidLayout`) | — |

- **`root_flags[root_id]: u16`** (`RootFlags`):

| Bit | Mask | Constant | Legacy Field / Meaning |
|---:|---|---|---|
| `0` | `0x0001` | `VOICING` | `oz.yumusama` |
| `1` | `0x0002` | `LAST_VOWEL_DROP` | `oz.dusme` |
| `2` | `0x0004` | `DOUBLING` | `oz.ikizlesme` |
| `3` | `0x0008` | `INVERSE_HARMONY` | `oz.ters_uyum` |
| `4` | `0x0010` | `IMPLICIT_PLURAL` | `oz.ortuk_cogul` |
| `5` | `0x0020` | `COMPOUND_P3SG` | `oz.bilesik` |
| `6` | `0x0040` | `AORIST_A` | `oz.aorist_a` |
| `7` | `0x0080` | `AORIST_I` | `oz.aorist_i` |
| `8` | `0x0100` | `PROGRESSIVE_VOWEL_DROP` | `oz.ilerleyen_dusme` |
| `9` | `0x0200` | `PASSIVE_IN` | `oz.edilgen_in` |
| `10` | `0x0400` | `CAUSATIVE_T` | `oz.ettirgen_t` |
| `11` | `0x0800` | `TIME` | `kok.zaman` (`ikincil == "Time"`) |
| `12` | `0x1000` | `HAS_HAM_DIFF` | `1` iff `ham != kok` (entry exists in `extra_ham`; `2.16%` of roots) |
| `13` | `0x2000` | `HAS_PRONUNCIATION` | `1` iff `okunus.is_some()` (entry exists in `extra_pron`; `2.31%` of roots) |
| `14` | `0x4000` | `HAS_COMPOUND_ROOT` | `1` iff `bilesik_kok.is_some()` (entry exists in `extra_comp`; `1.40%` of roots) |
| `15` | `0x8000` | `HAS_VOWEL_STEM` | `1` iff `unlu_govde.is_some()` (entry exists in `extra_vstem`; `7.06%` of roots) |

- **Sparse `ExtRootFlags` (`Section 16: extra_attrs`, `u16` bitset sorted strictly ascending by `root_id`):**
  Records have layout `(root_id: u32, ext_flags: u16, pad: u16)` (`pad == 0`). `O(log k)` binary search (`<= 9` comparisons across `410` entries) returns `ExtRootFlags::EMPTY` when absent.

| Bit | Mask | Constant | Zemberek `.dict` Source |
|---:|---|---|---|
| `0` | `0x0001` | `VULGAR` | `A:Vulgar` |
| `1` | `0x0002` | `LOCALE_EN` | `A:LocaleEn` (English lowercase canonical `kok`/`ham`/`Pr:` + dotless/Turkish non-canonical surface stems) |
| `2` | `0x0004` | `NO_QUOTE` | `A:NoQuote` |
| `3` | `0x0008` | `FAMILY_MEMBER` | `A:FamilyMember` |
| `4` | `0x0010` | `NO_SUFFIX` | `A:NoSuffix` |
| `5` | `0x0020` | `OPT_LAST_VOWEL_DROP` | `A:OptLastVowelDrop` or `Ref:` non-dropped variant of a `LastVowelDrop` root |
| `6` | `0x0040` | `NOUN_CONS_INSERT_N` | `A:NounConsInsert_n` |
| `7` | `0x0080` | `IMPLICIT_P1SG` | `A:ImplicitP1sg` |
| `8` | `0x0100` | `IMPLICIT_P2SG` | `A:ImplicitP2sg` |
| `9` | `0x0200` | `IMPLICIT_DATIVE` | `A:ImplicitDative` |
| `10` | `0x0400` | `RECIPROCAL` | `A:Reciprocal` |
| `11` | `0x0800` | `NON_RECIPROCAL` | `A:NonReciprocal` |
| `12` | `0x1000` | `REFLEXIVE` | `A:Reflexive` |
| `13` | `0x2000` | `INFORMAL_ROOT` | `A:Informal` |
| `14..15` | `0xC000` | *Reserved* | Must be `0` (`InvalidLayout` otherwise) |

- **Multi-pronunciation `equal_range` contract (`Section 12: extra_pron`):**
  Records `(root_id: u32, str_off: u32, str_len: u16, pad: u16)` are stably ordered by `root_id`, preserving dictionary order across contiguous duplicate `root_id` entries (`75` multi-pronunciation roots add `78` extra records = `936 B`). Lookup finds `start = lower_bound(root_id)` (first index with `rid >= root_id`) and advances `end` while `rid == root_id`, returning a zero-allocation stack `PronIter<'a>` (`ExactSizeIterator + FusedIterator`). `root_pronunciation(root_id)` returns `root_pronunciations(root_id).next()` (guaranteed primary reading).

- **Fast-path sparse extra resolution:** For `>92%` of roots, the bit check `(flags & HAS_*) == 0` immediately returns `kok` (for `ham`) or `None` / empty `PronIter` (for `okunus`, `bilesik_kok`, `vowel_stem`) in **1 CPU cycle with zero memory reads**. When the bit is `1`, binary search on the tiny sorted sparse table resolves the `StrRef(u32, u16)` range or `vowel_stem_id: u32`.
- **Root ordering invariant (critical for tie-breaking parity):** `kokek-compiler` deduplicates all 6 dicts in Zemberek's exact order (`[master-dictionary, non-tdk, proper, person-names, abbreviations, proper-from-corpus]`), partitioning into verified roots `0..V` and corpus proper nouns `V..R`. Each partition is **stably sorted** by `(kok.as_bytes(), original_index)`. Stable sorting preserves exact dictionary order among homographs (e.g., `avuç` -> `avc` before `avuc`) while making `root_stem_id` monotonic within each partition (saving `~130 KB` gzip-9).

#### 3.3.2 Compact `StemRecord` (`GovdeRecord`) — Single `u32` (4 Bytes)

Replaces the 48-byte heap-owning `src/sozluk.rs::Govde` struct. The surface string `yuzey` is already the key of `G[stem_id]` and is never duplicated inside `StemRecord`.

```text
Bit:  31   30   29..26          25            24              23..22       21..0
     +---+----+---------------+-------------+---------------+------------+----------------------+
     | 0 | CR | verb_stem (4) | compound(1) | mod_pron (1)  | vowel (2)  | root_id (22 bits)    |
     +---+----+---------------+-------------+---------------+------------+----------------------+
```

| Bits | Width | Field | Encoding |
|---:|---:|---|---|
| `0..22` | 22 | `root_id` | Index into root tables (`0..4,194,303`; actual max `66,769`, `62×` headroom). |
| `22..24` | 2 | `vowel_req` | `0 = None`, `1 = Some(false)` (consonant/word-end), `2 = Some(true)` (vowel required), `3 = invalid`. |
| `24` | 1 | `modified_pronoun` | `g.degisik_zamir` (`ben -> ban`, `sen -> san`, `çoğu -> çok`, etc.). |
| `25` | 1 | `compound_stem` | `g.bilesik_govde` (`baştacı -> baştaç-lar-ı`). |
| `26..30` | 4 | `verb_stem_kind` | `0=Yok`, `1=Kok`, `2=Iyor`, `3=DusmeAsil`, `4=DusmeDegisik`, `5=DeYe`, `6=DiYi`, `7=Imek`, `8=Degil`, `9=UnluDusmus` (`10..15` invalid). |
| `30` | 1 | `is_canonical_root` (`CR`) | `1` iff `stem_str(stem_id) == root_kok_str(root_id)`. |
| `31` | 1 | `reserved` | Must be `0`. |

Within each `stem_id`'s slice `g_records[start..end]`, records are stored in ascending `root_id` order.

### 3.4 Lookup Tables & Algorithms (Unifying All 4 `.dict` Parses)

#### 3.4.1 Monotonic 2-Char Turkish Prefix Index (`g_prefix2`, `a_prefix2`)

Both `G` (surface stems, `68,499` keys) and `A` (ASCII-folded stems, `23,924` keys) are sorted strictly by UTF-8 byte order and indexed by the same deterministic 1,320-bucket monotonic prefix function `prefix2_bucket(s: &str) -> usize` (`[u32; 1321]` = **5,284 bytes**):

- First character `c0` has 32 exact singleton Turkish letter slots (`'a'..='z'`, `'ç'`, `'ö'`, `'ü'`, `'ğ'`, `'ı'`, `'ş'`, in strict Unicode scalar order) × 41 second-character ranks (`0 = length 1`, `1..40 = monotonic Unicode scalar classes covering every Turkish letter and inter-letter gap`), plus 8 coarse single-bucket gaps for non-Turkish initial characters (`32 * 41 + 8 = 1,320` buckets).
- **Mathematical monotonicity guarantee:** Because every multi-sub-bucket slot corresponds to a *single* exact Unicode scalar `c0`, and `rank2(c1)` is non-decreasing with Unicode scalar value `c1`, for all strings `x < y` in UTF-8 byte order, `prefix2_bucket(x) <= prefix2_bucket(y)` holds unconditionally for **all valid UTF-8 strings** (verified exhaustively across all 68,499 stems including punctuation like `"/"`).
- **Single-key lookup `G.get_stem_id(stem: &str) -> Option<u32>`:**
  1. Compute `b = prefix2_bucket(stem)`; read `[lo, hi) = (g_prefix2[b], g_prefix2[b + 1])`.
  2. Binary search `lo..hi` comparing `stem_str(mid).as_bytes()` against `stem.as_bytes()`.
  3. Measured average across all 68,499 stems: **8.36 comparisons** (`~50 ns`, zero hashing, L2-resident).
- **Hot-path prefix scan `G.prefixes_of(word: &str, visitor)` (used by `analyze()`):**
  1. Check 1-char prefix `word[..ch0_len]` in `g_prefix2[prefix2_bucket(c0)]`.
  2. For 2+ char prefixes, jump once into `g_prefix2[prefix2_bucket(word[..ch0+ch1])]` (`lo..hi`).
  3. Advance one UTF-8 character at a time using **exponential galloping** (`+1, +2, +4, ...`) from `lo` followed by binary search on the narrowed window.
  4. **Early termination:** The moment `lo == hi` or `!stem_str(lo).starts_with(prefix)`, the scan stops immediately — no longer stem in Turkish can exist (e.g., `"kitaplarımızdan"` stops at char 6 `"kitapl"` instead of hashing all 15 prefixes!).
  5. Measured on Turkish inflected words: **34.2 comparisons/word average** (`3.11 comparisons/char`), all inside a hot contiguous `~8 KiB` slice of `string_pool`.

#### 3.4.2 ASCII-Folded Stem Table `A[ascii_stem] -> &[StemId]`

- `A` contains only the `23,924` ASCII-folded stems that differ from at least one Turkish surface stem (`ascii_katla(surface) != surface`); pure-ASCII stems are looked up directly in `G`.
- **Zero redundant ASCII strings:** `A` does **not** store the `23,924` ASCII-folded strings in `string_pool` (saving `~175 KiB`). For any `ascii_id` in `0..ascii_stem_count`, let `first_stem = stem_str(a_targets[a_tgt_start(ascii_id)])`. Every target stem in `a_targets[start..end]` folds to the exact same ASCII key, so binary search and galloping prefix scan compare `first_stem` against the ASCII query using a zero-allocation char-by-char `cmp_ascii_folded(tr_str, ascii_query) -> Ordering` (mapping `ç→c, ğ→g, ı→i, ö→o, ş→s, ü→u`).
- Returning `&[u32]` `StemId`s directly eliminates the legacy double hash-lookup in `src/lib.rs:1746` (`ascii_govdeler.get -> govdeler.get`).

#### 3.4.3 Root POS Bitmasks (Replacing `src/secim.rs::sozluk_kok_turleri`)

- **Zero extra bytes in `KKL1`.** Given `root: &str`:
  ```rust
  pub fn verified_root_pos_mask(&self, root: &str) -> u32 {
      let Some(stem_id) = self.get_stem_id(root) else { return 0; };
      let mut mask = 0u32;
      for rec in self.stem_records(stem_id) {
          if rec.is_canonical_root() && rec.root_id() < self.verified_root_count {
              mask |= 1u32 << self.root_pos_raw(rec.root_id());
          }
      }
      mask
  }
  ```
- **Verified parity:** Tested across all `68,499` surface stems against `src/secim.rs::sozluk_kok_turleri()` (`35,840` unique hashes across the 5 verified dicts) — **100.00% bit-exact match, 0 discrepancies**. All three call sites in `src/secim.rs` (lines `377`, `385`, and `495` via `1148–1150`) have the `&str` root directly in scope.

#### 3.4.4 Stem-Base Map (Replacing `src/lib.rs::govde_taban_haritasi`)

- **Zero separate hash table in `KKL1` (eliminates the 2nd full `Sozluk::yukle()` and its 160.5 ms / +60 MB RSS spike!).** Given `(root: &str, pos: Pos)`:
  ```rust
  pub fn stem_base(&self, root: &str, pos: u8) -> Option<(Option<&str>, Option<&str>)> {
      let stem_id = self.get_stem_id(root)?;
      for rec in self.stem_records(stem_id) {
          let rid = rec.root_id();
          if rec.is_canonical_root() && self.root_pos_raw(rid) == pos {
              let flags = self.root_flags(rid);
              if (flags & (FLAG_HAS_COMPOUND_ROOT | FLAG_HAS_VOWEL_STEM)) != 0 {
                  return Some((self.compound_root(rid), self.vowel_stem(rid)));
              }
          }
      }
      None
  }
  ```
- **Why this handles homographs (`ad`, `emlak`, `avuç`, etc.) identically:** `g_records` are ordered by ascending `root_id`, and `kokek-compiler` sorts verified roots stably by `(kok, original_dict_index)`. Scanning for the first canonical root with `(flags & (HAS_COMPOUND | HAS_VOWEL_STEM)) != 0` reproduces `src/lib.rs:345-355`'s `.or_insert_with(...)` behavior **100.00% identically across all `66,531` `(kok, tur)` pairs** (verified: `0` mismatches, including all 25 multi-homograph non-mutating-first roots and `avuç`).

#### 3.4.5 Tokenizer Abbreviations (Replacing `src/bolutleme.rs::kisaltma_tablosu`)

- Section 15 (`abbreviations`) stores `193` sorted 8-byte records `(str_off: u32, str_len: u16, flags: u8, pad: u8)` (**1,544 bytes total**):
  - `flags & 0x01`: `ABBR_COLLIDES_WITH_WORD` (`46` entries such as `bul`, `öl`, `kim` computed offline against `master-dictionary.dict` using the exact rules in `src/bolutleme.rs:41-69`).
- Lookup: lowercase candidate into a stack `[u8; 32]` buffer (max abbreviation length is `<= 16` bytes; strings `> 32` bytes return `false` immediately without allocation) and binary search `193` entries (`<= 8` comparisons, `~15 ns`, **0 heap allocations**).

### 3.5 `OverlayLexicon` — Runtime `add_dictionary()` & O(1) Clone / Reset

`CompiledLexicon` is strictly immutable (`&'static CompiledLexicon` or `Arc<CompiledLexicon>`). Runtime user dictionaries (`Analyzer::add_dictionary(&mut self, dict_text: &str) -> Result<usize, KokekError>`) live in a lightweight heap-allocated `OverlayLexicon` layered on top:

```rust
pub struct OverlayLexicon {
    /// Monotonic version ID (from global `NEXT_LEXICON_VERSION: AtomicU64`, starting at 2;
    /// embedded static base uses `base_lexicon_id = 1`) used to invalidate thread-local and
    /// bounded analysis caches in O(1).
    pub version: u64,
    /// Newly added roots; logical root_id = base.root_count() + overlay_idx.
    roots: Vec<OwnedRoot>,
    /// Additional surface stems: stem -> Vec<OverlayStemRecord>.
    stems: HashMap<String, Vec<OverlayStemRecord>, FxBuildHasher>,
    /// Additional ASCII-folded keys: ascii_stem -> Vec<String>.
    ascii_stems: HashMap<String, Vec<String>, FxBuildHasher>,
    /// Verified POS bitmask additions for UD lemma/UPOS lookup.
    root_pos_masks: HashMap<String, u32, FxBuildHasher>,
    /// Additional stem-base entries for Analysis::stem() on runtime-added roots.
    stem_bases: HashMap<(String, u8), (Option<Box<str>>, Option<Box<str>>), FxBuildHasher>,
}
```

Inside `Analyzer`:
```rust
pub struct Analyzer {
    base: LexiconSource,                 // Static(&'static CompiledLexicon) | Owned(Arc<CompiledLexicon>)
    /// `1` for the embedded static `CompiledLexicon`; freshly allocated via
    /// `NEXT_LEXICON_VERSION.fetch_add(1, Ordering::Relaxed)` when `AnalyzerBuilder::with_lexicon_bytes(...)`
    /// loads a custom `KKL1` base, preventing `ThreadLocal` cache collisions across distinct bases.
    base_lexicon_id: u64,
    overlay: Option<Arc<OverlayLexicon>>, // None when no user dictionary is loaded!
    // ... models & cache config
}
```

- **Collision-free cache keying:** `ThreadLocal` analysis caches key entries by `(self.overlay.as_ref().map_or(self.base_lexicon_id, |o| o.version), mode as u8, word_bytes)`. Embedded static analyzers share `base_lexicon_id == 1` (preserving cross-instance cache hits), while any custom `KKL1` loaded via `with_lexicon_bytes(...)` receives a unique `base_lexicon_id >= 2` so its cache entries can never collide with the embedded lexicon or another custom base.
- **Zero-cost fast path (`overlay.is_none()`):** When no custom dictionary is added (99% of workloads), `overlay` is `None` — `Clone` copies one pointer, lookup checks one `Option` branch (predicted not-taken), and memory overhead is **0 bytes**.
- **O(1) `Analyzer::clone()`:** Clones the `&'static` reference (or `Arc`), copies `base_lexicon_id`, and bumps the `Arc<OverlayLexicon>` refcount (no deep copying of 66,770 roots!).
- **O(1) `Analyzer::reset_dictionary(&mut self)`:** Sets `self.overlay = None` (restoring effective cache version to `self.base_lexicon_id`). Fixes WASM `kokek_sozluk_sifirla()` (`wasm/src/lib.rs:109`, which previously reconstructed the entire 66,770-root `Sozluk` in `~138 ms`) down to **`~10 ns`**.
- **Copy-on-write mutation (`add_dictionary`):** Calls `Arc::make_mut` on the overlay (creating one if `None`), parses `.dict` lines using the shared parser, checks deduplication against **both** `base` and `overlay`, inserts new roots/stems/ASCII keys/POS masks/stem-bases, and increments `version` via `NEXT_LEXICON_VERSION.fetch_add(1, Ordering::Relaxed)`.
- **Thread safety (`Send + Sync`):** Both `CompiledLexicon` (immutable byte slice) and `Arc<OverlayLexicon>` (immutable behind `Arc`, CoW on `&mut self`) are unconditionally `Send + Sync` with zero `Mutex` contention during concurrent analysis.
- **Layer priority:** All runtime-added overlay roots are treated as **tier-2 (verified)** in `sozluk_katmani()` (matching `src/lib.rs:926`), and `stem_base` checks `base` first then `overlay`.

### 3.6 `KKL2` (`version = 2`) Performance, Memory & Load-Time Budget

| Metric | Legacy v0.1 | `KKL2` (`lexicon.kkl1` v0.4) | Improvement |
|---|---:|---:|---|
| On-disk / `.rodata` size (raw) | `817,143 B` text (+ `368,797 B` dup in WASM = `1,185,940 B`) | **`1,828,200 B`** (`1.74 MiB`; slim **`1,209,400 B`**) | Pre-indexed zero-copy binary (+`410` `extra_attrs`, `75` multi-pron) |
| Compressed size (`gzip -9`) | `~246,600 B` text (not indexed) | **`655,784 B`** (`0.63 MiB`; slim **`440,913 B`**) | Includes all 4 indices + sparse v2 sections |
| Cold load time (static embedded) | `108.4 ms` (`Sozluk::yukle`) + `160.5 ms` (`govde`) + `4.7 ms` (`bolutleme`) | **`< 0.01 ms`** (`from_static_verified`) | **>10,000× faster** |
| Cold load time (external file w/ CRC-32) | N/A | **`~1.4 ms`** (`1.74 MiB @ ~1.2 GB/s`) | Well under `< 3 ms` target |
| Heap RSS (lexicon only) | `48.0 MB` (`VmHWM` `64.9 MB` -> `124.2 MB` after `govde()`) | **`0 bytes` heap** (`1.74 MiB` `.rodata`/mmap) | **>35× RSS reduction** |
| WASM `sozluk_sifirla()` | `~138 ms` (full re-parse) | **`~10 ns`** (`overlay = None`) | **>10,000,000× faster** |

---

## 4. `KKM1` — Versioned Zero-Copy Quantized Model Format

Canonical filenames:
- `secim.kkm1` (`model_kind = 1`, MIT — always compiled into `kokek-core`)
- `lemma.kkm1` (`model_kind = 2`, CC BY-SA 4.0 — `#[cfg(feature = "ud")]`)
- `upos.kkm1` (`model_kind = 3`, CC BY-SA 4.0 — `#[cfg(feature = "ud")]`)

### 4.1 Exact 32-Byte Common Header (+ 8-Byte `Upos` Sub-Header)

#### Common Header (`0..32`, 8-byte aligned)

| Byte Offset | Size | Field | Type | Value / Semantics |
|---:|---:|---|---|---|
| `0..4` | 4 | `magic` | `[u8; 4]` | `b"KKM1"` (`0x4B, 0x4B, 0x4D, 0x31`) |
| `4..6` | 2 | `version` | `u16` | `1` |
| `6..7` | 1 | `model_kind` | `u8` | `1 = Analysis` (`secim`), `2 = Lemma`, `3 = Upos`. Any other value -> `InvalidLayout`. |
| `7..8` | 1 | `quant_type` | `u8` | `0 = F32` (unquantized fallback/ablation), `1 = I16Linear` (default production). Any other value -> `InvalidLayout`. |
| `8..16` | 8 | `schema_hash` | `u64` | Deterministic FNV-1a-64 hash of the feature extractor schema specification (see §4.2). Mismatch -> `Err(KokekError::SchemaMismatch)`. |
| `16..20` | 4 | `scale` | `f32` | Linear dequantization multiplier: `max_abs / 32767.0` for `I16Linear`; `1.0` for `F32`. Must satisfy `scale.is_finite() && scale > 0.0`. |
| `20..24` | 4 | `entry_count` | `u32` | `Analysis`/`Lemma`: number of feature weights `N`. `Upos`: number of unique feature keys `M` (`k & !31`). |
| `24..28` | 4 | `table_capacity` | `u32` | Number of radix buckets `B = 65_536` (`1 << 16`). Validated `table_capacity == 65_536` in `v1`. |
| `28..32` | 4 | `crc32` | `u32` | IEEE CRC-32 over header bytes `0..28` ‖ all payload bytes `32..file_len`. |

#### `Upos` Sub-Header (`32..40`, present ONLY when `model_kind == 3`, 8-byte aligned)

| Byte Offset | Size | Field | Type | Value / Semantics |
|---:|---:|---|---|---|
| `32..36` | 4 | `posting_count` | `u32` | Total `(tag, weight)` pairs `P` (v0.4 `309,679` across `110,000` unique feature keys; `1,944,264 B`). Must satisfy `posting_count <= 0x001F_FFFF` (`2,097,151`, fits 21-bit offset). |
| `36..37` | 1 | `num_tags` | `u8` | Number of UPOS classes (`17`). Must satisfy `1..=32`. |
| `37..40` | 3 | `reserved` | `[u8; 3]` | Must be `[0, 0, 0]`. |

### 4.2 Deterministic `schema_hash` Derivation (Feature/Model Drift Guard)

Today, changing a feature template in `src/secim.rs` silently loads stale weights from `data/*.bin` with zero error, silently degrading accuracy. In `KKM1`, each model kind defines a compile-time `const fn` FNV-1a-64 hash over a canonical ASCII schema descriptor listing:
1. Format domain (`"kokek:kkm1:analysis"` / `"kokek:kkm1:lemma"` / `"kokek:kkm1:upos"`),
2. Hash constants (`CARPAN=0x517cc1b727220a95`, `BAS=0x9e3779b97f4a7c15`, `SON=0xc2b3e1f73a5d9b01`, `EKSIZ=0x7a1f0c35d2e48b63`),
3. Canonical POS numbering version (`pos_v1:1..=19`) and `UPOS` tag ordering (`upos_v1:17` for `Upos`),
4. Sorted list of active feature template IDs & arities (e.g., for `Analysis`: `t1..t21,t51..t59,t63..t69,t90..t94`; updated automatically whenever J7 prunes templates or new templates are added).

```rust
pub const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    h
}

pub const ANALYSIS_SCHEMA_HASH: u64 = fnv1a_64(
    b"kokek:kkm1:analysis:v1|fx=517cc1b727220a95|pos=1..19|tpl=1..21,51..59,63..69,90..94"
);
pub const LEMMA_SCHEMA_HASH: u64 = fnv1a_64(
    b"kokek:kkm1:lemma:v1|fx=517cc1b727220a95|pos=1..19|tpl=1..21,31..49,70..84"
);
pub const UPOS_SCHEMA_HASH_V1: u64 = fnv1a_64(
    b"kokek:kkm1:upos:v1|fx=517cc1b727220a95|pos=1..19|upos=17|tpl=100..163"
);
pub const UPOS_SCHEMA_HASH: u64 = fnv1a_64(
    b"kokek:kkm1:upos:v2c|fx=517cc1b727220a95|pos=1..19|upos=17|pool=3|stat=53|ctx=40|tpl=100..246"
); // 0x4eddcc8fe36e7009 (v0.4 Pool-3 5-fold OOF chosen_lemma + compact UdFeats + 53 static + 40 context)
```

Both `kokek-train` (when writing `KKM1`) and `kokek-core` (when loading `KKM1`) import these exact constants from `kokek-core`. Any mismatch returns `Err(KokekError::SchemaMismatch { model, expected, found })`.

### 4.3 Empirical `i16` Linear Quantization Verification

Measured directly on the actual trained weight files at the v0.1 baseline (`data/secim.bin`, `data/lemma.bin`, `data/upos.bin`) using symmetric linear `i16` quantization:

$$s = \frac{\max_i |w_i|}{32767.0}, \qquad q_i = \operatorname{clamp}\!\left(\operatorname{round}\!\left(\frac{w_i}{s}\right),\, -32767,\, +32767\right), \qquad \hat{w}_i = q_i \cdot s$$

| Metric | `secim.bin` (`Analysis`) | `lemma.bin` (`Lemma`) | `upos.bin` (`Upos`) |
|---|---:|---:|---:|
| Entries `N` | `164,452` | `117,386` | `120,160` (`65,800` unique feats) |
| Current raw size (`12 B/entry`) | `1,973,424 B` | `1,408,632 B` | `1,441,920 B` |
| Current `gzip -9` size | `1,893,618 B` | `1,343,638 B` | `1,024,547 B` |
| `min(w)` / `max(w)` | `-29.736700` / `+29.491543` | `-36.432522` / `+28.600245` | `-46.560173` / `+57.878716` |
| `max |w|` | `29.736700` | `36.432522` | `57.878716` |
| `|w|` quantiles: `p50` / `p90` / `p99` / `p99.9` | `1.049` / `3.260` / `8.177` / `15.442` | `2.624` / `4.315` / `8.008` / `12.611` | `3.802` / `6.584` / `12.339` / `21.308` |
| Linear scale `s = max_abs / 32767` | `9.075198e-4` | `1.111866e-3` | `1.766372e-3` |
| Theoretical max error `s / 2` | `4.537599e-4` | `5.559331e-4` | `8.831861e-4` |
| **Measured `max |w - dequant(w)|`** | **`4.537561e-4`** | **`5.559222e-4`** | **`8.831683e-4`** |
| Measured mean abs error / RMSE | `2.278e-4` / `2.625e-4` | `2.786e-4` / `3.216e-4` | `4.423e-4` / `5.105e-4` |
| Weights collapsed to `q == 0` | **`0` (`0.00%`)** | **`0` (`0.00%`)** | **`0` (`0.00%`)** |
| 40-feature sum drift (10k Monte Carlo): RMS / `p99` / max | `0.00167` / `0.00429` / `0.00581` | `0.00205` / `0.00519` / `0.00840` | `0.00327` / `0.00848` / `0.01330` |

**Conclusion:** Linear `i16` quantization introduces a per-weight error `< 9e-4` and a 40-feature candidate score RMS perturbation of `0.0017–0.0033` — roughly **3 orders of magnitude smaller** than median single-feature weights (`1.05–3.80`) — with **zero** weights collapsing to zero across all `401,998` weights. Moreover, because Viterbi/perceptron candidate scoring sums `q_i` in integer `i32` (or `f32`) and multiplies by `scale` only when combining with external `f32` bonuses (e.g., `DELTA_ASCII = 0.75`), integer inner loops are even faster and fully deterministic across platforms. `QuantType::F32` remains supported in `KKM1` for exact bit-for-bit ablation comparisons.

### 4.4 Lookup Structure Trade-Off Analysis & Winner Selection

We benchmarked four zero-copy, zero-dep lookup layouts directly on `data/secim.bin` (`N = 164,452`, sparse perceptron where `~70–85%` of runtime queries are misses):

| Candidate Layout (all `I16Linear`, 0 ms load, 0 B heap) | `secim` Raw Size | `secim` `gzip -9` | Avg Probes (Hit / Miss) | Max Probes / Bucket | Est. Lookup Latency | Lossless 64-bit? | Verdict |
|---|---:|---:|---:|---:|---:|---|---|
| **(a1) Open-Addr Robin Hood (pow2 `cap=262,144`, load 0.627, 10 B/slot)** | `2,621,440 B` (**+32.8%**) | `1,740,462 B` | `1.87` / `2.17` | `13` | `~15–20 ns` | Yes | **Rejected:** +648 KB raw bloat violates WASM budget |
| **(a2) Open-Addr Robin Hood (Lemire fastrange, load 0.80, 10 B/slot)** | `2,055,660 B` (**+4.2%**) | `1,636,788 B` | `3.00` / `3.40` | `20` | `~20–30 ns` | Yes | **Rejected:** Still bigger than legacy `secim.bin`; slower on misses |
| **(b) Sorted Split `[u64; N]` + `[i16; N]` (binary / Eytzinger)** | `1,644,520 B` (-16.7%) | `1,564,296 B` | `17.3` / `17.3` | `18` | `~90–160 ns` | Yes | **Rejected:** 17-step binary search stalls Viterbi inner loop (5× slower) |
| **(c) CHD/PTHash MPH + full `u64` + `i16` (~10.35 B/key)** | `~1,702,078 B` (-13.7%) | `~1,630 KB` | `1` / `1` (+hash) | `1` | `~20–30 ns` | Yes | **Rejected:** Larger than (d) + complex offline MPH solver |
| **(d) WINNER: 2-Level Radix-16 Prefix-Elided Sorted Buckets** | **`1,450,824 B` (-26.5%)** | **`1,356,065 B` (-28.4%)** | **`2.26` / `2.51` (1 cache line!)** | **`16` (`99.86% <= 8`)** | **`~15–25 ns`** | **Yes (100%)** | **SELECTED** |

**Why (d) wins on EVERY single axis simultaneously:**
1. **Smallest raw AND gzip size:** Because the top 16 bits of each `u64` key (`k >> 48`) select the bucket, those 16 bits are **elided** from every entry, leaving exactly 48 key bits + 16 weight bits = **one 8-byte `u64` per entry** (`(lo48 << 16) | (q as u16)`) — **zero false positives, 100% lossless 64-bit key equality**, and **26.5% smaller raw** than legacy `secim.bin`!
2. **Cache-line-optimal O(1) lookup:** The 2-level index (`135 KiB`) sits hot in L2 cache. In `secim.kkm1`, **88.94%** of buckets have `<= 4` entries (`<= 32 B`) and **99.86%** have `<= 8` entries (`<= 64 B` — **one single cache line**). In `lemma.kkm1`, **99.99%** fit in one cache line (max 10). Scanning 2–3 contiguous `u64`s in one cache line takes **~15–25 ns** (beating even Robin Hood at 80% load!).
3. **Trivial offline build & zero-dep safe runtime:** Offline construction is just bucket sort + prefix sum (~25 lines of Rust in `kokek-train`), and runtime lookup is ~15 lines of safe `from_le_bytes` Rust.

### 4.5 Byte-Exact `KKM1` Payload Layouts

#### 4.5.1 Scalar Models (`model_kind = 1` Analysis, `model_kind = 2` Lemma)

| Section | Byte Offset | Size (Bytes) | Alignment | Contents |
|---|---:|---:|---:|---|
| `header` | `0` | `32` | 8 | Common 32-byte `KKM1` header (`table_capacity = 65_536`). |
| `superblocks` | `32` | `4,100` | 4 | `[u32; 1025]`; `superblocks[sb]` = start entry index of bucket `sb * 64`; `superblocks[1024] == entry_count`. |
| `pad4` | `4,132` | `4` | 4 | Zero padding (`0x00 * 4`) so `entries` starts at 8-byte aligned offset `135_208`. |
| `rel_offsets` | `4,136` | `131,072` | 2 | `[u16; 65_536]`; `rel_offsets[b]` = entry offset relative to `superblocks[b >> 6]`. |
| `entries` (`I16Linear`) | `135,208` | `entry_count * 8` | 8 | `[u64; entry_count]` packed as `((k & 0xFFFF_FFFF_FFFF) << 16) \| u64::from(q as u16)`, sorted ascending by `lo48` within each bucket. |
| `entries` (`F32`, optional) | `135,208` | `entry_count * 8` | 8 | `[u64; entry_count]` packed as `(k & 0xFFFF_FFFF_FFFF) << 16` (low 16 bits zero). |
| `weights_f32` (`F32` only) | `135,208 + N*8` | `entry_count * 4` | 4 | `[f32; entry_count]` aligned to 4 bytes (+ optional 4B zero tail pad for 8B total size). |

**Safe zero-copy lookup (`I16Linear`, ~15 lines of pure safe Rust):**

```rust
const SUPERBLOCKS_OFF: usize = 32;
const REL_OFFSETS_OFF: usize = 4_136;
const ENTRIES_OFF: usize = 135_208;

#[inline]
pub fn get_quantized(&self, key: u64) -> i16 {
    let b = (key >> 48) as usize;
    let sb = b >> 6;
    let base = read_u32_le(self.bytes, SUPERBLOCKS_OFF + sb * 4).unwrap_or(0);
    let start = base + u32::from(read_u16_le(self.bytes, REL_OFFSETS_OFF + b * 2).unwrap_or(0));
    let end = if (b & 63) != 63 {
        base + u32::from(read_u16_le(self.bytes, REL_OFFSETS_OFF + (b + 1) * 2).unwrap_or(0))
    } else {
        read_u32_le(self.bytes, SUPERBLOCKS_OFF + (sb + 1) * 4).unwrap_or(0)
    };
    let target_hi = key << 16; // lo48 shifted into bits 63..16
    for idx in start as usize..end as usize {
        let entry = read_u64_le(self.bytes, ENTRIES_OFF + idx * 8).unwrap_or(0);
        let entry_hi = entry & !0xFFFF;
        if entry_hi == target_hi {
            return (entry & 0xFFFF) as u16 as i16;
        }
        if entry_hi > target_hi {
            break; // sorted early exit
        }
    }
    0
}

#[inline]
pub fn get(&self, key: u64) -> f32 {
    f32::from(self.get_quantized(key)) * self.scale
}
```
*(In `from_bytes`, validation proves `bytes.len() == expected_padded_len` and `superblocks[sb] + rel_offsets[b] <= entry_count` monotonically across all 65,536 buckets, so every `read_*_le` call is guaranteed in-bounds, panic-free, zero-`unsafe`, and zero-`.unwrap()`.)*

#### 4.5.2 Grouped `UposModel` Layout (`model_kind = 3`, `upos.kkm1`)

In `src/secim.rs:1400`, UPOS feature keys have the form `(feat_hash & !31) | tag_id` where `tag_id` ∈ `0..17` (5 bits). Therefore, **the bottom 5 bits of every grouped feature key `feat = f & !31` are always zero**.

`UposModel` exploits this exact invariant to replace `HizliMap<u64, Vec<(u8, f32)>>` (which allocates 65,800 separate heap `Vec`s at runtime!) with a single flat zero-copy structure:

- Top 16 bits (`feat >> 48`): radix bucket `0..65,536` (average **1.004 features/bucket**, max **8**!).
- Middle 43 bits (`(feat >> 5) & 0x07FF_FFFF_FFFF`): **lossless remaining feature bits** (`16 + 43 + 5 zeros = all 64 bits`!).
- Bottom 21 bits of each `u64` feature entry: `posting_offset` into the flat contiguous postings arrays (supports up to `2,097,151` pairs — `17.4×` current `120,160` pairs!).
- A final sentinel entry `entries[entry_count] = posting_count as u64` gives `posting_end = (entries[idx + 1] & 0x1F_FFFF) as usize` with zero explicit `len` field!

| Section | Byte Offset | Size (Bytes) | Alignment | Contents |
|---|---:|---:|---:|---|
| `header` | `0` | `32` | 8 | Common `KKM1` header (`model_kind = 3`, `entry_count = M = 65_800`, `table_capacity = 65_536`). |
| `upos_subheader` | `32` | `8` | 8 | `posting_count: u32` (`120_160`), `num_tags: u8` (`17`), `reserved: [u8; 3]`. |
| `superblocks` | `40` | `4,100` | 4 | `[u32; 1025]`; `superblocks[1024] == M`. |
| `pad4` | `4,140` | `4` | 4 | Zero padding (`0x00 * 4`) so `entries` starts at 8-byte aligned offset `135_216`. |
| `rel_offsets` | `4,144` | `131,072` | 2 | `[u16; 65_536]`. |
| `entries` | `135,216` | `(M + 1) * 8` | 8 | `[u64; M + 1]` packed as `(((feat >> 5) & 0x07FF_FFFF_FFFF) << 21) \| posting_offset`, sorted ascending by `lo43` per bucket; `entries[M] = P`. |
| `weights` (`I16Linear`) | `135,216 + (M+1)*8` | `P * 2` | 2 | `[i16; P]` quantized weights (`weights` placed before `tags` for natural alignment!). (`[f32; P]` if `quant_type == 0`.) |
| `tags` | `after weights` | `P` | 1 | `[u8; P]` UPOS tag indices (`0..num_tags`), sorted ascending per feature. |
| `tail_pad` | `after tags` | `0..7` | — | Zero padding to 8-byte file multiple. |

**Single-lookup UPOS scoring loop (zero heap allocations):**
For each feature `f` in `upos_ozellikleri`:
1. Look up `feat = f & !31` via `b = (feat >> 48) as usize`, scan avg `1.004` `u64` entries comparing `entry >> 21 == ((feat >> 5) & 0x07FF_FFFF_FFFF)`.
2. On hit at `idx`, read `p_start = (entry & 0x1F_FFFF) as usize`, `p_end = (entries[idx + 1] & 0x1F_FFFF) as usize`.
3. Loop `p in p_start..p_end` (avg `1.83` iterations, max `14`): `scores[tags[p] as usize] += i32::from(weights[p])` (accumulating in integer `i32` without any float multiply — since `scale > 0.0`, `argmax` over `i32` is mathematically identical to `argmax` over `f32`!).

### 4.6 Exact `KKM1` Size & Memory Summary

| Artifact | License / Feature | Current `.bin` Raw / `gz9` | `KKM1` (`I16Linear`) Raw / `gz9` | Raw Delta | Legacy Heap RSS | `KKM1` Heap |
|---|---|---:|---:|---:|---:|---:|
| `secim.kkm1` | MIT / always | `1,973,424` / `1,893,618` | **`1,450,824`** / **`1,356,065`** | **-26.5%** | `~6.0 MB` | **`0 B`** |
| `lemma.kkm1` | CC BY-SA 4.0 / `ud` | `1,408,632` / `1,343,638` | **`1,074,296`** / **`977,370`** | **-23.7%** | `~4.5 MB` | **`0 B`** |
| `upos.kkm1` | CC BY-SA 4.0 / `ud` | `1,441,920` / `1,024,547` | **`1,022,104`** / **`791,985`** | **-29.1%** | `~6.5 MB` | **`0 B`** |
| **All 3 models** | — | **`4,823,976`** / **`4,261,803`** | **`3,547,224`** / **`3,125,420`** | **-26.5%** | **`~17 MB`** | **`0 B`** |

---

## 5. `KKN1` — Versioned Zero-Copy Normalization Model Format (`kokek-norm`)

`KKN1` (`crates/kokek-norm/data/norm.kkn1`, [ADR-0007](../adr/0007-kkn1-shared-norm-format-and-dual-decoders.md)) packs all eight statistical and lexical normalization tables (`S0..S7`) shared by the character-level deasciifier and span-lattice normalizer into one 8-byte aligned, IEEE CRC-32 checksummed, schema-hashed binary artifact decoded with `#![forbid(unsafe_code)]` and `0` external runtime dependencies.

### 5.1 Exact 256-Byte Header Layout (`0..256`, 8-byte aligned)

| Offset | Size | Type | Field | Invariant / Semantics |
|---:|---:|---|---|---|
| `0` | 4 | `[u8; 4]` | `magic` | `*b"KKN1"` |
| `4` | 2 | `u16` | `version` | `1` (`KKN1_VERSION`) |
| `6` | 2 | `u16` | `flags` | Bit `0` = `FLAG_BOOTSTRAP` (`0x0001`, deterministic bootstrap weights); bits `1..=15` must be `0` |
| `8` | 4 | `u32` | `crc32` | IEEE 802.3 CRC-32 over `&bytes[0..8]` + `&bytes[12..]` |
| `12` | 4 | `u32` | `total_bytes` | Exact file byte length (`== bytes.len()`, `>= 256`, multiple of `8`) |
| `16` | 8 | `u64` | `char_schema_hash` | Must equal `CHAR_SCHEMA_HASH` (else `SchemaMismatch`) |
| `24` | 8 | `u64` | `deasc_schema_hash` | Must equal `DEASC_SCHEMA_HASH` (else `SchemaMismatch`) |
| `32` | 8 | `u64` | `norm_schema_hash` | Must equal `NORM_SCHEMA_HASH` (else `SchemaMismatch`) |
| `40` | 4 | `f32` | `uni_logp_min` | Minimum unigram `log10(P)` mapped to `logp_u8 = 0` (finite) |
| `44` | 4 | `f32` | `uni_logp_max` | Maximum unigram `log10(P)` mapped to `logp_u8 = 255` (finite, `>= uni_logp_min`) |
| `48` | 4 | `f32` | `bi_scale` | `S1` bigram `i16` dequantization scale (finite, `> 0.0`) |
| `52` | 4 | `f32` | `bi_missing_penalty` | Backoff score returned by `bigram_lift()` on miss (finite) |
| `56` | 4 | `f32` | `char_scale` | `S2` char-harmony sparse `i16` dequantization scale (finite, `> 0.0`) |
| `60` | 4 | `f32` | `deasc_scale` | `S4` deasciifier sparse `i16` dequantization scale (finite, `> 0.0`) |
| `64` | 4 | `f32` | `norm_scale` | `S7` normalizer sparse `i16` dequantization scale (finite, `> 0.0`) |
| `68` | 4 | `u32` | `unigram_count` | Entry count in `S0` |
| `72` | 4 | `u32` | `bigram_count` | Entry count in `S1` |
| `76` | 4 | `u32` | `char_weight_count` | Sparse weight count in `S2` |
| `80` | 4 | `u32` | `foreign_keep_count` | Entry count in `S3` foreign-keep set |
| `84` | 4 | `u32` | `brand_count` | Entry count in `S3` canonical brand map |
| `88` | 4 | `u32` | `deasc_dense_count` | Dense `f32` weight count in `S4` |
| `92` | 4 | `u32` | `deasc_sparse_count` | Sparse `i16` weight count in `S4` |
| `96` | 4 | `u32` | `skeleton_count` | Distinct skeleton count in `S5` |
| `100` | 4 | `u32` | `skeleton_target_count` | Total target words across all skeletons in `S5` |
| `104` | 4 | `u32` | `split_count` | Entry count in `S6` split map |
| `108` | 4 | `u32` | `merge_count` | Entry count in `S6` merge map |
| `112` | 4 | `u32` | `norm_dense_count` | Dense `f32` weight count in `S7` |
| `116` | 4 | `u32` | `norm_sparse_count` | Sparse `i16` weight count in `S7` |
| `120` | 4 | `u32` | `section_count` | Must equal `8` (`S0..S7` active) |
| `124` | 36 | `[u8; 36]` | `reserved` | Must be all `0x00` |
| `160` | 96 | `[(u32, u32); 12]` | `sections` | 12 `(offset, len)` slots: `0..8` active (`offset >= 256`, `offset % 8 == 0`, `len % 8 == 0`, non-overlapping, `offset + len <= total_bytes`); slots `8..12` must be `(0, 0)` |

### 5.2 Deterministic Schema Hashes & Key Hashing Primitives

Three independent 64-bit FNV-1a domain constants guard against feature-extractor drift:

```rust
pub const CHAR_SCHEMA_HASH: u64 =
    fnv1a_64(b"kokek:kkn1:char-harmony:v1|states=8|trans=64|hash=fnv1a64|quant=i16");
pub const DEASC_SCHEMA_HASH: u64 = fnv1a_64(
    b"kokek:kkn1:deasc-perceptron:v2|dim=23|root_uni=1|secim=1|hash=fnv1a64|quant=i16+f32dense",
);
pub const NORM_SCHEMA_HASH: u64 =
    fnv1a_64(b"kokek:kkn1:norm-lattice:v2|dim=28|s4_sync=1|hash=fnv1a64|quant=i16+f32dense");
```

All radix and skeleton hash keys finish with the bijective MurmurHash3 64-bit finalizer `mix64`:

```rust
pub const fn mix64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    x
}
```

- **S0 unigram key:** `mix64(fnv1a_64("KNU1\0" || lower_word))`
- **S1 bigram key:** `mix64(fnv1a_64("KNB1\0" || prev_lower || "\0" || curr_lower))`
- **S5 skeleton key:** `mix64(fnv1a_64("KNS1\0" || skeleton_ascii))`
- **S2 / S4 / S7 sparse feature key:** `mix64(feat_hash)`

### 5.3 Shared 2-Level Adaptive `RadixTable` (`S0`, `S1`, `S2`, `S4`, `S7`)

Every hash-indexed table begins on an 8-byte boundary with a 16-byte sub-header, generalizing `KKM1`'s 2-level Radix-16 layout (`§4.5`) across `radix_bits ∈ 0..=16`:

| Offset (rel) | Size | Field | Invariant |
|---:|---:|---|---|
| `0` | 4 | `entry_count: u32` (`N`) | Must match header count for this section |
| `4` | 1 | `radix_bits: u8` (`B`) | `0..=16` (`num_buckets = 1 << B`; auto-chosen by encoder, `16` when `N > 32,768`) |
| `5` | 1 | `sb_shift: u8` | `6` when `B >= 6`, else `B` (`sb_span = 1 << sb_shift`, `num_sb = num_buckets >> sb_shift`) |
| `6` | 10 | `reserved: [u8; 10]` | Must be all `0x00` |
| `16` | `(num_sb + 1) * 4` | `superblocks: [u32]` | Monotonic; `superblocks[0] == 0`, `superblocks[num_sb] == N`; zero-padded to 8 B |
| `rel_off` | `num_buckets * 2` | `rel_offsets: [u16]` | Monotonic per superblock; `rel_offsets[sb * sb_span] == 0`; zero-padded to 8 B |
| `entries_off` | `N * 8` | `entries: [u64; N]` | Strictly ascending by `entry & tag_mask` within every bucket |

Bucket lookup selects `b = if B == 0 { 0 } else { (h >> (64 - B)) as usize }` and probes `target_hi = (h << B) & !payload_mask` linearly inside the sorted bucket `[start..end)` with immediate early exit once `entry >= target_hi`. At `B = 16`, this reproduces `KKM1`'s exact `1,024 × 64` superblock table and full 64-bit lossless keys (`16 + 48` bits).

### 5.4 Section-by-Section Layouts (`S0..S7`)

- **`S0` (`SEC_UNIGRAM = 0`) — Unigram LM + `CasingRole`:**
  - Single `RadixTable` (`payload_mask = 0x00FF_FFFF`, 40-bit tag + 24-bit payload).
  - Entry bits: `[63..24] = tag40`, `[23..16] = logp_u8`, `[15..0] = CasingRole(u16)`.
  - Dequantized log-probability: `uni_logp_min + (logp_u8 as f32 / 255.0) * (uni_logp_max - uni_logp_min)`.
  - `CasingRole(u16)` bitfields: `0..4 = lower_bucket`, `4..8 = title_bucket`, `8..12 = upper_bucket`, `12 = FLAG_FOREIGN_KEEP`, `13 = FLAG_APOSTROPHE_PROPER`, `14 = FLAG_STOPWORD`, `15 = FLAG_ASCII_CLEAN`.
- **`S1` (`SEC_BIGRAM = 1`) — Pruned Bigram Lift:**
  - Single `RadixTable` (`payload_mask = 0xFFFF`, 48-bit tag + `kn_lift_i16`).
  - Hit returns `(q as i16 as f32) * bi_scale`; miss returns `bi_missing_penalty`.
- **`S2` (`SEC_CHAR_HARMONY = 2`) — Char-Harmony Viterbi:**
  - `0..256`: `[f32; 64]` row-major `8 × 8` transition matrix (`prev_state * 8 + curr_state`, all finite).
  - `256..`: `RadixTable` (`payload_mask = 0xFFFF`, `mix64(feat_hash)` → `q_i16 * char_scale`, `0.0` on miss).
- **`S3` (`SEC_FOREIGN_BRAND = 3`) — Foreign-Keep Set & Canonical Brand Map:**
  - 24-byte sub-header: `(foreign_count, brand_count, foreign_pool_len, brand_key_pool_len, brand_val_pool_len, reserved=0): [u32; 6]`.
  - Followed by `foreign_offs: [u32; foreign_count + 1]`, `brand_key_offs: [u32; brand_count + 1]`, `brand_val_offs: [u32; brand_count + 1]`, contiguous valid UTF-8 `foreign_pool`, `brand_key_pool`, `brand_val_pool`, zero-padded to 8 B. Both `foreign_pool` and `brand_key_pool` entries are strictly ascending in UTF-8 byte order for zero-heap `O(log N)` binary search.
- **`S4` (`SEC_DEASC_PERCEPTRON = 4`) — Deasciifier Perceptron:**
  - 8-byte sub-header: `(dense_count: u32, reserved: u32 = 0)`.
  - Followed by `dense: [f32; dense_count]` (all finite), zero-padded to 8 B, then `RadixTable` (`payload_mask = 0xFFFF`, `mix64(feat_hash)` → `q_i16 * deasc_scale`, `0.0` on miss).
- **`S5` (`SEC_CONSONANT_SKELETON = 5`) — Consonant-Skeleton Index:**
  - 16-byte sub-header: `(skeleton_count: u32, target_count: u32, pool_len: u32, reserved: u32 = 0)`.
  - Followed by strictly ascending `keys: [u64; skeleton_count]` (`hash_skeleton(ascii)`), monotonic `target_starts: [u32; skeleton_count + 1]` (`1 <= span <= 4` targets per skeleton), monotonic `target_str_offs: [u32; target_count + 1]`, valid UTF-8 `pool: [u8; pool_len]`, zero-padded to 8 B. Lookup binary-searches `keys` and returns a zero-heap `SkeletonIter<'a>`.
- **`S6` (`SEC_SPLIT_MERGE = 6`) — Split & Merge Sorted Maps:**
  - 32-byte sub-header: `(split_count, merge_count, split_key_pool_len, split_val_pool_len, merge_key_pool_len, merge_val_pool_len): [u32; 6]` + `reserved: u64 = 0`.
  - Followed by `split_key_offs: [u32; split_count + 1]`, `split_val_offs: [u32; split_count + 1]`, `merge_key_offs: [u32; merge_count + 1]`, `merge_val_offs: [u32; merge_count + 1]`, and the four contiguous valid UTF-8 pools, zero-padded to 8 B. `merge_key_pool` stores canonical `"left\0right"` keys (exactly one `0x00` byte each), compared without heap allocation via chained byte iteration.
- **`S7` (`SEC_NORM_PERCEPTRON = 7`) — Span-Lattice Normalizer Perceptron:**
  - Identical layout to `S4`: 8-byte sub-header `(dense_count, 0)` + `dense: [f32; dense_count]` + 8 B pad + `RadixTable` (`mix64(feat_hash)` → `q_i16 * norm_scale`).

### 5.5 Embedded Fast-Path vs External Validation Semantics

- **`NormalizationModel::embedded()` (`#[cfg(feature = "embedded-model")]`):** Wraps `include_bytes!("../data/norm.kkn1")` inside `#[repr(C, align(8))] AlignedBytes` with compile-time `const` checks on magic, version, `total_bytes`, and all 3 schema hashes. Release builds attach in `O(1)` (`< 1 ms`); debug builds (`#[cfg(debug_assertions)]`) run the full IEEE CRC-32 and structural walk. With `default-features = false`, zero model bytes are embedded.
- **`from_static`, `from_vec`, `from_file` (non-`wasm32`):** Always execute full header, schema-hash, section-directory, IEEE CRC-32, and S0..S7 internal validation.

---

## 6. Validation Rules & Defensive Decoding Checklist

Every `from_bytes` implementation MUST validate all invariants up front so runtime lookups cannot panic:

### `KKL2::from_bytes(bytes)` (`magic = b"KKL1"`, `version = 2`)
1. `bytes.len() >= 8` -> else `TruncatedData`.
2. `bytes[0..4] == *b"KKL1"` -> else `InvalidMagic`.
3. `version == 2` -> else `UnsupportedVersion { format: "KKL1", found: version, supported: 2 }` (checked before 208-byte length so even a bare 192-byte v1 header reports `UnsupportedVersion`).
4. `bytes.len() >= 208` -> else `TruncatedData`.
5. `(flags & !0x0001) == 0` -> else `InvalidLayout("unknown KKL1 flags")`.
6. Compute IEEE CRC-32 over `&bytes[0..16]` + `&bytes[20..]` and verify `== crc32` -> else `CorruptChecksum`.
7. Verify `reserved == 0` (`bytes[68..72]`), `verified_root_count <= root_count`, `root_count <= 0x3F_FFFF` (22-bit `root_id` limit), and `stem_count > 0`.
8. For all 17 section descriptors `(off, len)` at `bytes[72..208]`: check `off >= 208`, `off % 4 == 0`, `off.checked_add(len) <= Some(bytes.len())`, and exact expected byte length for each fixed/2-level section (`g_prefix2 == 1321 * 4`, `root_flags == root_count * 2`, `extra_ham == extra_ham_count * 12`, `extra_pron == extra_pron_count * 12`, `extra_attrs == extra_attr_count * 8`, etc.) -> else `TruncatedData` or `InvalidLayout`.
9. Validate `std::str::from_utf8(string_pool)` -> else `InvalidLayout("invalid UTF-8 in string_pool")`.
10. Verify `g_prefix2[1320] == stem_count`, `a_prefix2[1320] == ascii_stem_count`, monotonic `g_prefix2`/`a_prefix2`, `rel_offsets[sb * 256] == 0` for every superblock `sb` in each `Offset2L<256>` section, and final sentinels (`g_str_off_2l` end `<= string_pool.len()`, `g_rec_start_2l` end `== stem_record_count`, `a_tgt_start_2l` end `== ascii_target_count`).
11. Full bounds & ordering checks: every `root_pos` in `1..=19`, every `root_stem_id < stem_count`, every `a_targets[i] < stem_count`, every `g_records[i]` has `root_id < root_count`, `vowel_req != 3`, `verb_stem_kind <= 9`, `bit 31 == 0`; `extra_ham` / `extra_comp` / `extra_vstem` / `extra_attrs` strictly ascending by `root_id < root_count` with `pad == 0`; `extra_attrs` satisfies `(ext_flags & !0x3FFF) == 0`; `extra_pron` monotonically non-decreasing by `root_id < root_count` with `pad == 0`; and every sparse `extra_*` / `abbreviations` `StrRef` lies within `string_pool` on valid UTF-8 char boundaries (`string_pool.is_char_boundary(off)` and `is_char_boundary(off + len)`).

### `KKM1::from_bytes(bytes, expected_kind, expected_schema)`
1. `bytes.len() >= 32` -> else `TruncatedData`.
2. `bytes[0..4] == *b"KKM1"` -> else `InvalidMagic`.
3. `version == 1` -> else `UnsupportedVersion`.
4. `model_kind == expected_kind` -> else `ModelKindMismatch`.
5. `quant_type <= 1` -> else `InvalidLayout("unsupported quant_type")`.
6. `schema_hash == expected_schema` -> else `SchemaMismatch`.
7. `scale.is_finite() && scale > 0.0` -> else `InvalidLayout("invalid scale")`.
8. `table_capacity == 65_536` -> else `InvalidLayout("unsupported table_capacity")`.
9. Compute IEEE CRC-32 over `&bytes[0..28]` + `&bytes[32..]` and verify `== crc32` -> else `CorruptChecksum`.
10. Compute exact expected total byte length `expected_len` (padded up to an 8-byte multiple -> `expected_padded_len`) from `model_kind`, `quant_type`, `entry_count`, and (for `Upos`) `posting_count` & `num_tags` (`1..=32`, `posting_count <= 0x1F_FFFF`, `reserved == [0, 0, 0]`); verify `bytes.len() >= expected_padded_len` (else `TruncatedData`), `bytes.len() == expected_padded_len` (else `InvalidLayout("trailing bytes")`), and any tail pad bytes `bytes[expected_len..expected_padded_len]` are all `0x00`.
11. Validate `superblocks[0] == 0`, `superblocks[1024] == entry_count`, `pad4 == [0, 0, 0, 0]`, `rel_offsets[sb * 64] == 0` for all `sb in 0..1024`, non-decreasing bucket boundaries across all 65,536 buckets, and:
    - For `F32` (`quant_type == 0`) scalar models (`Analysis`/`Lemma`): verify `(entries[i] & 0xFFFF) == 0` and `weights_f32[i].is_finite()` for all `i in 0..entry_count`.
    - For `Upos` (`model_kind == 3`): verify `entries[M] == posting_count`, monotonic `posting_offset <= posting_count`, every `tags[p] < num_tags`, and (when `quant_type == 0`) `weights_f32[p].is_finite()` for all `p in 0..posting_count`.

### `KKN1` (`NormalizationModel::from_static` / `from_vec` / `from_file` & `verify_kkn1_bytes`)
1. `bytes.len() >= 8` -> else `TruncatedData`.
2. `bytes[0..4] == *b"KKN1"` -> else `InvalidMagic`.
3. `version == 1` -> else `UnsupportedVersion { format: "KKN1", found: version, supported: 1 }`.
4. `bytes.len() >= 256` -> else `TruncatedData`.
5. `total_bytes`: if `total_bytes as usize > bytes.len()` -> `TruncatedData`; if `total_bytes < 256 || total_bytes % 8 != 0 || total_bytes as usize != bytes.len()` -> `InvalidLayout`.
6. Verify all three 64-bit schema hashes (`char_schema_hash == CHAR_SCHEMA_HASH`, `deasc_schema_hash == DEASC_SCHEMA_HASH`, `norm_schema_hash == NORM_SCHEMA_HASH`) -> else `SchemaMismatch`.
7. Verify `(flags & !0x0001) == 0`, finite `uni_logp_min <= uni_logp_max`, finite `bi_missing_penalty`, finite positive `bi_scale`/`char_scale`/`deasc_scale`/`norm_scale`, `section_count == 8`, and `reserved[124..160]` all `0x00` -> else `InvalidLayout`.
8. For section slots `0..8`: verify `off >= 256`, `off % 8 == 0`, `len % 8 == 0`, non-overlapping ascending `off >= prev_end`, and `off.checked_add(len) <= Some(bytes.len())`; for unused slots `8..12`: verify `(off, len) == (0, 0)` -> else `InvalidLayout`.
9. Compute IEEE CRC-32 over `&bytes[0..8]` + `&bytes[12..]` and verify `== crc32` -> else `CorruptChecksum`.
10. Validate all internal invariants of `S0..S7`: every `RadixTable` (`radix_bits <= 16`, `sb_shift == min(radix_bits, 6)`, zero reserved/pad bytes, monotonic superblocks/rel-offsets, strictly ascending bucket tags), finite `[f32; 64]` transitions and dense perceptron vectors, valid UTF-8 pools with char-boundary monotonic offsets and strictly ascending sorted keys (`S3`, `S6`), exactly one `0x00` separator per `S6` merge key, and strictly ascending `S5` keys with `1..=4` targets per skeleton.

---

## 7. End-to-End Footprint, RSS & WASM Size Analysis

### 7.1 Native Process RSS & Startup Budget

| Configuration | Legacy v0.1 | v0.3 (`KKL1` + `KKM1`) | v0.3 Target |
|---|---:|---:|---:|
| Default (`--no-default-features` / MIT+Apache-2.0): `lexicon.kkl1` + `secim.kkm1` | `108.4 ms` init + `160.5 ms` `govde()`; `VmHWM` `64.9 -> 124.2 MB` | **`< 0.1 ms`** static (`~2.5 ms` w/ CRC); **`~6–9 MB` RSS** (`3.10 MiB` `.rodata` + `~2.5 MiB` runtime/binary + `~1.5 MiB` thread-local cache) | `< 5 ms`, `< 18 MB` RSS (**PASS**) |
| Full (`--features ud`): adds `lemma.kkm1` + `upos.kkm1` | `+19.9 ms`, `VmHWM` `72.4 -> 130+ MB` | **`< 0.1 ms`** static; **`~9–12 MB` RSS** (`+2.00 MiB` `.rodata`, `0 B` heap) | `< 5 ms`, `< 18 MB` RSS (**PASS**) |
| Optional `kokek-norm` (`norm.kkn1`, v0.5 Run 3) | N/A | **`0.031 ms`** release attach (`8,172,936 B` raw / `6,869,288 B` gz9 `.rodata`; `21.16 MiB` Peak RSS; `0 B` embedded when `default-features = false`) | `< 1 ms` release attach (**PASS**) |

### 7.2 WASM Binary Size Analysis & `< 2.3 MB raw` Hard Gate (`v0.4+`)

At the v0.1 baseline, `wasm/kokek_wasm.wasm` (built with `default-features = false`, i.e., NO `lemma`/`upos`) was `3,549,457 B` raw (`2,377,138 B` gzip-9).

In **v0.4 (`KKL2` + `0.20.1` morphotactics + unified `kokek-core::format` exposed identically on full and slim WASM)**, Fatih approved raising the `tools/wasm.sh` slim hard ceiling from `< 2.2 MB` (`v0.3-arch`, preserved on its frozen branch) to **`< 2,300,000 B` (`< 2.3 MB`) raw** so `secim_slim.kkm1` preserves full `τ = 1.45` accuracy and slim keeps full `formatAnalysis` + `toConllu` API parity:
- **Full WASM (`wasm/kokek_wasm.wasm`, v0.5.0 with lazy `norm-engine`):** `3,930,098 B` raw / `2,288,426 B` gzip-9 (`lexicon.kkl1` `1,828,200 B` + `secim.kkm1` `1,464,208 B` + code; `0 B` embedded `norm.kkn1`; v0.4 without `norm-engine` was `3,748,184 B` / `2,215,932 B`).
- **Slim WASM (`wasm/kokek_wasm_slim.wasm`, v0.5.0):** **`2,293,670 B` raw (`< 2,300,000 B` hard gate) / `1,158,555 B` gzip-9** (`lexicon_slim.kkl1` `1,209,400 B` [5 verified Zemberek dicts = `40,815` roots / `43,319` stems] + `secim_slim.kkm1` `627,856 B` [`τ = 1.45`, `61,581` entries] + shared `kokek-core` + `format` code; v0.4 was `2,293,075 B` / `1,159,356 B`).
- **`kokek-norm` isolation:** `norm.kkn1` lives strictly inside the opt-in `kokek-norm` crate (`default = ["embedded-model"]`, `--no-default-features` embeds `0 B`) and adds `0 B` to `kokek-core` and `wasm/kokek_wasm_slim.wasm`.

---

## 8. License & Cargo Feature Isolation Matrix

| Artifact | Producer Crate | Source Data & License | Runtime Feature Gate | Linked in `kokek-core` `--no-default-features` / WASM-slim? |
|---|---|---|---|---|
| `crates/kokek-core/data/lexicon.kkl1` | `crates/kokek-compiler` | `data/zemberek/*.dict` + `noktali-kisaltmalar.txt` (**Apache-2.0**) | Always enabled in `kokek-core` (`default = []`) | **Yes** (Apache-2.0 compatible with `MIT OR Apache-2.0`) |
| `crates/kokek-core/data/secim.kkm1` | `crates/kokek-train` | TrMor2018 training split (**MIT**) | Always enabled in `kokek-core` (`default = []`) | **Yes** (MIT) |
| `crates/kokek-ud-data/data/lemma.kkm1` | `crates/kokek-train` | UD Turkish BOUN + Kenet + Penn (**CC BY-SA 4.0**; IMST CC BY-NC-SA 4.0 strictly excluded) | `kokek-core` `#[cfg(feature = "ud")]` | **No** (physically absent from binary) |
| `crates/kokek-ud-data/data/upos.kkm1` | `crates/kokek-train` | UD Turkish BOUN + Kenet + Penn (**CC BY-SA 4.0**; IMST CC BY-NC-SA 4.0 strictly excluded) | `kokek-core` `#[cfg(feature = "ud")]` | **No** (physically absent from binary) |
| `crates/kokek-norm/data/norm.kkn1` | `crates/kokek-compiler` (`build-norm`) | Run 3 trained weights (`FineWeb-2` `ODC-By 1.0` Produced Work + `TrMor2018` `MIT`; `8,172,936 B` raw, SHA-256 `c3860fe5...` in `crates/kokek-norm/data/NORM.sha256`, distributed under `MIT OR Apache-2.0`) | `kokek-norm` `#[cfg(feature = "embedded-model")]` (default on; `0 B` when `default-features = false`) | **No** (separate opt-in `kokek-norm` crate) |

### Isolation & Reproducibility Guarantees
1. **Compile-time exclusion:** The `include_bytes!` declarations for `lemma.kkm1` and `upos.kkm1` live exclusively inside the separate `crates/kokek-ud-data/src/lib.rs` crate (`license = "CC-BY-SA-4.0"`), pulled in by `kokek-core` only when `#[cfg(feature = "ud")]` is enabled. When `ud` is disabled, neither file is compiled or packaged, keeping default binaries 100% free of CC BY-SA 4.0 weights.
2. **Independent artifacts, never bundled together:** `lexicon.kkl1` (Apache-2.0), `secim.kkm1` (MIT), `lemma.kkm1`/`upos.kkm1` (CC BY-SA 4.0), and `norm.kkn1` (MIT OR Apache-2.0 / ODC-By 1.0 Produced Work) are stored and checksummed separately (`crates/kokek-core/data/BINARY.sha256`, `SLIM.sha256`, `crates/kokek-ud-data/data/UD.sha256`, `crates/kokek-norm/data/NORM.sha256`, plus intermediate `data/MODELLER.sha256`) so downstream users can strip or replace any layer independently without touching licenses.
3. **Offline build reproducibility:** `kokek-compiler` and `kokek-train` emit deterministic little-endian bytes (sorted keys, zeroed padding, no timestamps or random hash seeds), ensuring identical SHA-256 digests across Linux, macOS, and Windows builds.
4. **Offline-only training/compilation crates:** Neither `kokek-compiler` nor `kokek-train` is a runtime dependency of `kokek-core`, `kokek-wasm`, `kokek-python`, or `kokek-tantivy`.
