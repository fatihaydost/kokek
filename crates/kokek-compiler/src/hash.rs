//! Zero-dependency cryptographic and checksum primitives:
//! - IEEE 802.3 CRC-32 (`0xEDB8_8320`) for `KKL1` and `KKM1` payload integrity.
//! - FIPS 180-4 SHA-256 for deterministic `lexicon_hash` and artifact digests.
//! - FNV-1a-64 for deterministic `KKM1` `schema_hash` constants.
//! - `FxHasher` matching `kokek-core` for legacy hash parity verification.

/// Compile-time 256-entry lookup table for IEEE 802.3 CRC-32 (`0xEDB8_8320`).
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

/// Incrementally updates an IEEE 802.3 CRC-32 checksum (pass `0` initially).
#[inline]
pub fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    crc = !crc;
    for &b in bytes {
        crc = CRC32_TABLE[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// Computes the IEEE 802.3 CRC-32 checksum over a slice.
#[inline]
pub fn crc32(bytes: &[u8]) -> u32 {
    crc32_update(0, bytes)
}

/// Deterministic `const fn` FNV-1a-64 hash used for `KKM1` feature schema hashes.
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

/// Legacy `schema_hash` for `FeatureSchema::V2Full` (`L5`, kept for drift-rejection tests).
pub const ANALYSIS_SCHEMA_HASH_V2: u64 = fnv1a_64(
    b"kokek:kkm1:analysis:v1|fx=517cc1b727220a95|pos=1..19|tpl=1..21,51..59,63..69,90..94",
);

/// Canonical `schema_hash` for `secim.kkm1` (`model_kind = 1`, Analysis, `FeatureSchema::V3Pruned`).
pub const ANALYSIS_SCHEMA_HASH: u64 = fnv1a_64(
    b"kokek:kkm1:analysis:v3|fx=517cc1b727220a95|pos=1..19|tpl=1..21,51..53,55..57,63..64,90..93",
);

/// Canonical `schema_hash` for `lemma.kkm1` (`model_kind = 2`, Lemma).
pub const LEMMA_SCHEMA_HASH: u64 =
    fnv1a_64(b"kokek:kkm1:lemma:v1|fx=517cc1b727220a95|pos=1..19|tpl=1..21,31..49,70..84");

/// Legacy `schema_hash` for `upos.kkm1` v1 (kept for drift-rejection tests).
pub const UPOS_SCHEMA_HASH_V1: u64 =
    fnv1a_64(b"kokek:kkm1:upos:v1|fx=517cc1b727220a95|pos=1..19|upos=17|tpl=100..163");

/// Canonical `schema_hash` for `upos.kkm1` (`model_kind = 3`, Upos v2 compact: 53 static + 40 context).
pub const UPOS_SCHEMA_HASH: u64 = fnv1a_64(
    b"kokek:kkm1:upos:v2c|fx=517cc1b727220a95|pos=1..19|upos=17|pool=3|stat=53|ctx=40|tpl=100..246",
);

/// Streaming FIPS 180-4 SHA-256 implementation (pure safe Rust, zero dependencies).
#[derive(Clone)]
pub struct Sha256 {
    state: [u32; 8],
    block: [u8; 64],
    block_len: usize,
    total_len: u64,
}

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09_e667,
                0xbb67_ae85,
                0x3c6e_f372,
                0xa54f_f53a,
                0x510e_527f,
                0x9b05_688c,
                0x1f83_d9ab,
                0x5be0_cd19,
            ],
            block: [0u8; 64],
            block_len: 0,
            total_len: 0,
        }
    }

    pub fn update(&mut self, mut input: &[u8]) {
        self.total_len = self.total_len.wrapping_add(input.len() as u64);
        if self.block_len > 0 {
            let take = (64 - self.block_len).min(input.len());
            self.block[self.block_len..self.block_len + take].copy_from_slice(&input[..take]);
            self.block_len += take;
            input = &input[take..];
            if self.block_len == 64 {
                let blk = self.block;
                self.compress(&blk);
                self.block_len = 0;
            }
        }
        let (chunks, rem) = input.as_chunks::<64>();
        for chunk in chunks {
            self.compress(chunk);
        }
        if !rem.is_empty() {
            self.block[..rem.len()].copy_from_slice(rem);
            self.block_len = rem.len();
        }
    }

    pub fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.block[self.block_len] = 0x80;
        self.block_len += 1;
        if self.block_len > 56 {
            self.block[self.block_len..].fill(0);
            let blk = self.block;
            self.compress(&blk);
            self.block_len = 0;
        }
        self.block[self.block_len..56].fill(0);
        self.block[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let blk = self.block;
        self.compress(&blk);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*chunk);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

/// Computes SHA-256 over a single byte slice.
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize()
}

/// Formats a 32-byte SHA-256 digest as lowercase hex.
pub fn hex_sha256(digest: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(64);
    for &b in digest {
        s.push(char::from(HEX[(b >> 4) as usize]));
        s.push(char::from(HEX[(b & 0x0F) as usize]));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_ieee_standard_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0x0000_0000);
        let split = crc32_update(crc32_update(0, b"1234"), b"56789");
        assert_eq!(split, 0xCBF4_3926);
    }

    #[test]
    fn sha256_fips_180_4_vectors() {
        assert_eq!(
            hex_sha256(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex_sha256(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let mut h = Sha256::new();
        h.update(b"abcdbcdecdefdefgefghfghighij");
        h.update(b"hijkijkljklmklmnlmnomnopnopq");
        assert_eq!(
            hex_sha256(&h.finalize()),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn schema_hashes_are_distinct_and_nonzero() {
        assert_ne!(ANALYSIS_SCHEMA_HASH, 0);
        assert_ne!(ANALYSIS_SCHEMA_HASH_V2, 0);
        assert_ne!(LEMMA_SCHEMA_HASH, 0);
        assert_ne!(UPOS_SCHEMA_HASH, 0);
        assert_ne!(ANALYSIS_SCHEMA_HASH, ANALYSIS_SCHEMA_HASH_V2);
        assert_ne!(ANALYSIS_SCHEMA_HASH, LEMMA_SCHEMA_HASH);
        assert_ne!(ANALYSIS_SCHEMA_HASH, UPOS_SCHEMA_HASH);
        assert_ne!(LEMMA_SCHEMA_HASH, UPOS_SCHEMA_HASH);
    }
}
