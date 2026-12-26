use std::fmt;
use std::ops::Range;

/// Why an offset could not be converted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffsetError {
    OutOfBounds,
    NotCharBoundary,
    SplitsSurrogatePair,
    InvalidRange,
}

impl fmt::Display for OffsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OffsetError::OutOfBounds => write!(f, "Offset is out of bounds"),
            OffsetError::NotCharBoundary => {
                write!(f, "UTF-8 offset is not on a character boundary")
            }
            OffsetError::SplitsSurrogatePair => write!(f, "UTF-16 offset splits a surrogate pair"),
            OffsetError::InvalidRange => write!(f, "Range start is greater than end"),
        }
    }
}

impl std::error::Error for OffsetError {}

/// Converts an offset counted in UTF-16 units to bytes.
pub fn utf16_to_utf8(s: &str, off16: usize) -> Result<usize, OffsetError> {
    let mut current_off16 = 0;
    for (i, c) in s.char_indices() {
        let len = c.len_utf16();
        if current_off16 == off16 {
            return Ok(i);
        }
        if current_off16 < off16 && off16 < current_off16 + len {
            return Err(OffsetError::SplitsSurrogatePair);
        }
        current_off16 += len;
    }
    if current_off16 == off16 {
        Ok(s.len())
    } else {
        Err(OffsetError::OutOfBounds)
    }
}

/// Converts an offset counted in bytes to UTF-16 units.
pub fn utf8_to_utf16(s: &str, off8: usize) -> Result<usize, OffsetError> {
    let mut current_off16 = 0;
    for (i, c) in s.char_indices() {
        if i == off8 {
            return Ok(current_off16);
        }
        if i > off8 {
            return Err(OffsetError::NotCharBoundary);
        }
        current_off16 += c.len_utf16();
    }
    if off8 == s.len() {
        Ok(current_off16)
    } else {
        Err(OffsetError::NotCharBoundary)
    }
}

/// Converts a range counted in UTF-16 units to bytes.
pub fn range16_to_range8(s: &str, r: Range<usize>) -> Result<Range<usize>, OffsetError> {
    if r.start > r.end {
        return Err(OffsetError::InvalidRange);
    }
    let start = utf16_to_utf8(s, r.start)?;
    let end = utf16_to_utf8(s, r.end)?;
    Ok(start..end)
}

/// Converts a range counted in bytes to UTF-16 units.
pub fn range8_to_range16(s: &str, r: Range<usize>) -> Result<Range<usize>, OffsetError> {
    if r.start > r.end {
        return Err(OffsetError::InvalidRange);
    }
    let start = utf8_to_utf16(s, r.start)?;
    let end = utf8_to_utf16(s, r.end)?;
    Ok(start..end)
}

/// Converts many offsets of one text without counting from its start each time.
pub struct Utf16Index<'a> {
    s: &'a str,
    /// Pairs of byte and UTF-16 offset.
    checkpoints: Vec<(usize, usize)>,
}

impl<'a> Utf16Index<'a> {
    /// Notes the offsets of every 64th character.
    pub fn new(s: &'a str) -> Self {
        let mut checkpoints = Vec::new();
        checkpoints.push((0, 0));
        let mut char_count = 0;
        let mut current_utf16 = 0;
        for (i, c) in s.char_indices() {
            char_count += 1;
            current_utf16 += c.len_utf16();
            if char_count % 64 == 0 {
                checkpoints.push((i + c.len_utf8(), current_utf16));
            }
        }
        Self { s, checkpoints }
    }

    /// Like the function of the same name.
    pub fn utf16_to_utf8(&self, off16: usize) -> Result<usize, OffsetError> {
        let idx = self.checkpoints.partition_point(|&(_, u16)| u16 <= off16);
        let (base_utf8, base_utf16) = if idx == 0 {
            (0, 0)
        } else {
            self.checkpoints[idx - 1]
        };

        let mut current_utf16 = base_utf16;
        for (i, c) in self.s[base_utf8..].char_indices() {
            let len = c.len_utf16();
            if current_utf16 == off16 {
                return Ok(base_utf8 + i);
            }
            if current_utf16 < off16 && off16 < current_utf16 + len {
                return Err(OffsetError::SplitsSurrogatePair);
            }
            current_utf16 += len;
        }
        if current_utf16 == off16 {
            Ok(self.s.len())
        } else {
            Err(OffsetError::OutOfBounds)
        }
    }

    /// Like the function of the same name.
    pub fn utf8_to_utf16(&self, off8: usize) -> Result<usize, OffsetError> {
        let idx = self.checkpoints.partition_point(|&(u8, _)| u8 <= off8);
        let (base_utf8, base_utf16) = if idx == 0 {
            (0, 0)
        } else {
            self.checkpoints[idx - 1]
        };

        let mut current_utf16 = base_utf16;
        for (i, c) in self.s[base_utf8..].char_indices() {
            if base_utf8 + i == off8 {
                return Ok(current_utf16);
            }
            if base_utf8 + i > off8 {
                return Err(OffsetError::NotCharBoundary);
            }
            current_utf16 += c.len_utf16();
        }
        if off8 == self.s.len() {
            Ok(current_utf16)
        } else {
            Err(OffsetError::NotCharBoundary)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn test_empty_string() {
        assert_eq!(utf16_to_utf8("", 0), Ok(0));
        assert_eq!(utf8_to_utf16("", 0), Ok(0));
        assert_eq!(utf16_to_utf8("", 1), Err(OffsetError::OutOfBounds));
        assert_eq!(utf8_to_utf16("", 1), Err(OffsetError::NotCharBoundary));
    }

    #[test]
    fn test_ascii() {
        let s = "abc";
        assert_eq!(utf16_to_utf8(s, 0), Ok(0));
        assert_eq!(utf16_to_utf8(s, 1), Ok(1));
        assert_eq!(utf16_to_utf8(s, 3), Ok(3));
        assert_eq!(utf8_to_utf16(s, 0), Ok(0));
        assert_eq!(utf8_to_utf16(s, 2), Ok(2));
        assert_eq!(utf8_to_utf16(s, 3), Ok(3));
    }

    #[test]
    fn test_multibyte_chars() {
        let s = "ä";
        assert_eq!(utf16_to_utf8(s, 0), Ok(0));
        assert_eq!(utf16_to_utf8(s, 1), Ok(2));
        assert_eq!(utf8_to_utf16(s, 0), Ok(0));
        assert_eq!(utf8_to_utf16(s, 2), Ok(1));

        let s = "中";
        assert_eq!(utf16_to_utf8(s, 0), Ok(0));
        assert_eq!(utf16_to_utf8(s, 1), Ok(3));
        assert_eq!(utf8_to_utf16(s, 0), Ok(0));
        assert_eq!(utf8_to_utf16(s, 3), Ok(1));
    }

    #[test]
    fn test_surrogate_pair() {
        let s = "😀";
        assert_eq!(utf16_to_utf8(s, 0), Ok(0));
        assert_eq!(utf16_to_utf8(s, 2), Ok(4));
        assert_eq!(utf16_to_utf8(s, 1), Err(OffsetError::SplitsSurrogatePair));

        assert_eq!(utf8_to_utf16(s, 0), Ok(0));
        assert_eq!(utf8_to_utf16(s, 4), Ok(2));
        for off in 1..=3 {
            assert_eq!(utf8_to_utf16(s, off), Err(OffsetError::NotCharBoundary));
        }
    }

    #[test]
    fn test_combining() {
        let s = "e\u{301}";
        assert_eq!(utf16_to_utf8(s, 0), Ok(0));
        assert_eq!(utf16_to_utf8(s, 1), Ok(1));
        assert_eq!(utf16_to_utf8(s, 2), Ok(3));

        assert_eq!(utf8_to_utf16(s, 0), Ok(0));
        assert_eq!(utf8_to_utf16(s, 1), Ok(1));
        assert_eq!(utf8_to_utf16(s, 3), Ok(2));
    }

    #[test]
    fn test_out_of_bounds() {
        let s = "abc";
        assert_eq!(utf16_to_utf8(s, 4), Err(OffsetError::OutOfBounds));
        assert_eq!(utf8_to_utf16(s, 4), Err(OffsetError::NotCharBoundary));
    }

    #[test]
    fn test_invalid_range() {
        let s = "abc";
        let (start, end) = (2usize, 1usize);
        assert_eq!(
            range16_to_range8(s, start..end),
            Err(OffsetError::InvalidRange)
        );
        assert_eq!(
            range8_to_range16(s, start..end),
            Err(OffsetError::InvalidRange)
        );
    }

    #[test]
    fn test_range_valid_end() {
        let s = "abc";
        assert_eq!(range16_to_range8(s, 0..3), Ok(0..3));
        assert_eq!(range8_to_range16(s, 0..3), Ok(0..3));
    }

    #[test]
    fn test_long_string_with_checkpoints() {
        let s: String = (0..70)
            .map(|i| if i % 2 == 0 { 'a' } else { '😀' })
            .collect();
        let idx = Utf16Index::new(&s);
        assert!(idx.checkpoints.len() > 1);

        for u8_off in 0..=s.len() {
            let naive_res = utf8_to_utf16(&s, u8_off);
            let idx_res = idx.utf8_to_utf16(u8_off);
            assert_eq!(naive_res, idx_res);
        }

        let max_u16 = utf8_to_utf16(&s, s.len()).expect("end offset");
        for u16_off in 0..=max_u16 {
            let naive_res = utf16_to_utf8(&s, u16_off);
            let idx_res = idx.utf16_to_utf8(u16_off);
            assert_eq!(naive_res, idx_res);
        }
    }

    proptest! {
        #[test]
        fn roundtrip(s in any::<String>()) {
            for b in 0..=s.len() {
                if let Ok(u16) = utf8_to_utf16(&s, b) {
                    prop_assert_eq!(utf16_to_utf8(&s, u16), Ok(b));
                }
            }
        }

        #[test]
        fn index_agreement(s in any::<String>()) {
            let idx = Utf16Index::new(&s);
            let max_u8 = s.len();
            let max_u16 = utf8_to_utf16(&s, max_u8).expect("end offset");

            for u8_off in 0..=s.len() + 1 {
                let naive_res = utf8_to_utf16(&s, u8_off);
                let idx_res = idx.utf8_to_utf16(u8_off);
                prop_assert_eq!(naive_res, idx_res);
            }

            for u16_off in 0..=max_u16 + 1 {
                let naive_res = utf16_to_utf8(&s, u16_off);
                let idx_res = idx.utf16_to_utf8(u16_off);
                prop_assert_eq!(naive_res, idx_res);
            }
        }
    }
}
