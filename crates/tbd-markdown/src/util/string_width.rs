// Ported from marktext/marktext@a520bef packages/muya/src/utils/stringWidth.ts (MIT).

/// Inclusive East Asian Width ranges; JavaScript property escapes do not expose this Unicode property.
const WIDE_RANGES: &[(u32, u32)] = &[
    (0x1100, 0x115F),   // Hangul Jamo
    (0x2E80, 0x303E),   // CJK Radicals .. Kangxi Radicals .. CJK symbols
    (0x3041, 0x33FF),   // Hiragana, Katakana, CJK symbols and punctuation
    (0x3400, 0x4DBF),   // CJK Unified Ideographs Extension A
    (0x4E00, 0x9FFF),   // CJK Unified Ideographs
    (0xA000, 0xA4CF),   // Yi Syllables / Radicals
    (0xAC00, 0xD7A3),   // Hangul Syllables
    (0xF900, 0xFAFF),   // CJK Compatibility Ideographs
    (0xFE10, 0xFE19),   // Vertical forms
    (0xFE30, 0xFE6F),   // CJK Compatibility Forms / Small Form Variants
    (0xFF00, 0xFF60),   // Fullwidth Forms
    (0xFFE0, 0xFFE6),   // Fullwidth signs
    (0x1F300, 0x1F64F), // Emoticons / Misc symbols and pictographs
    (0x1F900, 0x1F9FF), // Supplemental symbols and pictographs
    (0x20000, 0x3FFFD), // CJK Unified Ideographs Extension B and beyond
];

/// Approximation of \p{Mn}|\p{Me} combining marks. Sorted ranges for binary search.
const COMBINING: &[(u32, u32)] = &[
    (0x0300, 0x036F),   // Combining Diacritical Marks
    (0x0483, 0x0489),   // Combining Cyrillic accents
    (0x0591, 0x05BD),   // Hebrew accents
    (0x05BF, 0x05BF),   // Hebrew accent Rafe
    (0x05C1, 0x05C2),   // Hebrew accents
    (0x05C4, 0x05C5),   // Hebrew accents
    (0x05C7, 0x05C7),   // Hebrew accent Shin dot
    (0x0610, 0x061A),   // Arabic sign Sallallahoualayhisallamwasallam .. Arabic sign Sukun
    (0x064B, 0x065F),   // Arabic fathatan .. Arabic kasratan
    (0x0670, 0x0670),   // Arabic letter superscript Alef
    (0x06D6, 0x06DC),   // Arabic small high Ligature Sad With Lam .. Arabic small high Seen
    (0x06DF, 0x06E4),   // Arabic small high Round Zero .. Arabic small high Madta
    (0x06E7, 0x06E8),   // Arabic small high Yeh .. Arabic small high Noon
    (0x06EA, 0x06ED),   // Arabic empty centre low stop .. Arabic small low Meem
    (0x0900, 0x0902),   // Bengali SIDDHANTA .. Bengha ANUSVARA
    (0x093A, 0x093A),   // Bengha VOWEL SIGN OE
    (0x093C, 0x093C),   // Bengha ANUSVARA
    (0x0941, 0x0948),   // Bengha VOWEL SIGN U .. Bengha VOWEL SIGN E
    (0x094D, 0x094D),   // Bengha SIGN VIRAMA
    (0x0E31, 0x0E31),   // Thai character Mai Han-akat
    (0x0E34, 0x0E3A),   // Thai character Sara I .. Thai character Phinthu
    (0x0E47, 0x0E4E),   // Thai character Maitaikhu .. Thai character Yamakkan
    (0x1AB0, 0x1AFF),   // Combining Diacritical Marks Extended
    (0x1DC0, 0x1DFF),   // Combining Diacritical Marks Supplement
    (0x20D0, 0x20F0),   // Combining Diacritical Marks for Symbols
    (0xFE00, 0xFE0F),   // Variation Selectors-1
    (0xFE20, 0xFE2F),   // Combining Half Marks
    (0xE0100, 0xE01EF), // Variation Selectors Supplement
];

fn is_zero_width(code_point: u32) -> bool {
    code_point == 0x200B || (0x200C..=0x200F).contains(&code_point) || code_point == 0xFEFF
}

fn is_wide(code_point: u32) -> bool {
    WIDE_RANGES
        .iter()
        .any(|&(start, end)| code_point >= start && code_point <= end)
}

fn is_combining(code_point: u32) -> bool {
    COMBINING
        .binary_search_by(|&(start, end)| {
            if code_point < start {
                std::cmp::Ordering::Greater
            } else if code_point > end {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// Monospace columns: combining/zero-width characters count 0, wide/fullwidth count 2, others 1.
/// This is an approximation for table alignment, not browser text measurement.
pub fn string_width(s: &str) -> usize {
    let mut width = 0;
    for c in s.chars() {
        let cp = c as u32;
        if is_zero_width(cp) || is_combining(cp) {
            continue;
        }
        width += if is_wide(cp) { 2 } else { 1 };
    }
    width
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_width_chinese() {
        assert_eq!(string_width("中文"), 4);
    }

    #[test]
    fn string_width_combining() {
        assert_eq!(string_width("e\u{301}"), 1);
    }

    #[test]
    fn string_width_zero_width() {
        assert_eq!(string_width("\u{200B}"), 0);
    }

    #[test]
    fn string_width_emoji() {
        assert_eq!(string_width("😀"), 2);
    }

    #[test]
    fn string_width_ascii() {
        assert_eq!(string_width("abc"), 3);
    }

    #[test]
    fn string_width_empty() {
        assert_eq!(string_width(""), 0);
    }
}
