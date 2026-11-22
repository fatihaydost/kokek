//! Stack-allocated 24-byte UTF-8 string buffer for zero-heap suffix matching.

/// Stack-allocated UTF-8 buffer (max Turkish suffix surface is <= 18 bytes; 24 bytes has headroom).
/// Guarantees valid UTF-8 by construction without `unsafe` or `.unwrap()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InlineStr24 {
    buf: [u8; 24],
    len: u8,
}

impl InlineStr24 {
    pub const EMPTY: Self = Self {
        buf: [0; 24],
        len: 0,
    };

    #[inline]
    pub fn push(&mut self, c: char) -> bool {
        let need = c.len_utf8();
        let cur = self.len as usize;
        if cur + need > self.buf.len() {
            return false;
        }
        c.encode_utf8(&mut self.buf[cur..]);
        self.len = (cur + need) as u8;
        true
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        // Every byte was written by `char::encode_utf8`; fallback avoids `.unwrap()` and `unsafe`.
        std::str::from_utf8(self.as_bytes()).unwrap_or("")
    }

    #[inline]
    pub(crate) const fn into_raw(self) -> ([u8; 24], u8) {
        (self.buf, self.len)
    }
}

#[cfg(test)]
mod tests {
    use super::InlineStr24;

    #[test]
    fn push_and_read_turkish_utf8() {
        let mut s = InlineStr24::EMPTY;
        assert!(s.is_empty());
        assert_eq!(s.as_str(), "");
        for c in "larımızdan".chars() {
            assert!(s.push(c));
        }
        assert_eq!(s.as_str(), "larımızdan");
        assert_eq!(s.len(), "larımızdan".len());
        assert!(!s.is_empty());
    }

    #[test]
    fn rejects_overflow_without_panicking() {
        let mut s = InlineStr24::EMPTY;
        for _ in 0..12 {
            assert!(s.push('ğ')); // 12 * 2 = 24 bytes
        }
        assert_eq!(s.len(), 24);
        assert!(!s.push('a'));
        assert!(!s.push('ğ'));
        assert_eq!(s.as_str(), "ğğğğğğğğğğğğ");
    }
}
