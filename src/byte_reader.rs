//! Little-endian byte readers shared by the two parsing stages.
//!
//! Allegro BRD stores all multi-byte integers little-endian. Both the
//! object-table scan (stage 1) and field extraction (stage 2) read the same
//! buffer layout, so the primitives live here once instead of being copied.

/// Read one byte.
#[inline]
pub fn u8_at(b: &[u8], o: usize) -> u8 {
    b[o]
}

/// Read a little-endian u16.
#[inline]
pub fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

/// Read a little-endian u32.
#[inline]
pub fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Read a little-endian i32.
#[inline]
pub fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Round a length up to a 4-byte word boundary (matches C++ `round_to_word`).
#[inline]
pub fn round_to_word(len: u32) -> usize {
    // `next_multiple_of(4)` rounds up to the next multiple of 4 (already-multiple
    // values are returned unchanged), matching the C++ `round_to_word`.
    // On 64-bit `usize` this cannot overflow for any u32; callers that add a
    // fixed header validate the resulting step with checked arithmetic.
    (len as usize).next_multiple_of(4)
}

/// Decode a BRD text string. Allegro stores Latin-1/CP1252 bytes; prefer valid
/// UTF-8 when present, otherwise map each high byte to its Latin-1 code point
/// (e.g. 0xB5 -> 'µ') instead of emitting U+FFFD via `from_utf8_lossy`.
pub fn decode_brd_text(raw: &[u8]) -> String {
    match std::str::from_utf8(raw) {
        Ok(s) => s.to_owned(),
        Err(_) => raw.iter().map(|&b| b as char).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn little_endian_reads() {
        let b = [0x78, 0x56, 0x34, 0x12, 0xFF];
        assert_eq!(u16_at(&b, 0), 0x5678);
        assert_eq!(u32_at(&b, 0), 0x12345678);
        assert_eq!(i32_at(&b, 0), 0x12345678);
        assert_eq!(u8_at(&b, 4), 0xFF);
    }

    #[test]
    fn round_to_word_boundaries() {
        assert_eq!(round_to_word(0), 0);
        assert_eq!(round_to_word(1), 4);
        assert_eq!(round_to_word(4), 4);
        assert_eq!(round_to_word(5), 8);
    }

    #[test]
    fn latin1_fallback_keeps_micro_sign() {
        assert_eq!(decode_brd_text(&[0x41, 0xB5]), "Aµ");
        assert_eq!(decode_brd_text("ok".as_bytes()), "ok");
    }
}
