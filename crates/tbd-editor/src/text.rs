//! Lines and cursor units of a text. All positions are UTF-8 byte offsets.

use std::ops::Range;

/// Start offsets of the lines of `text`; a line ends at `\n`, `\r\n` or `\r`.
pub(crate) fn line_starts(text: &str, from: usize, to: usize, starts: &mut Vec<usize>) {
    let bytes = text.as_bytes();
    for at in from..to {
        let ends_line = match bytes[at] {
            b'\n' => true,
            b'\r' => bytes.get(at + 1) != Some(&b'\n'),
            _ => false,
        };
        if ends_line {
            starts.push(at + 1);
        }
    }
}

/// Characters that stay with the character before them. This approximates grapheme clusters
/// for combining marks and emoji sequences without a Unicode segmentation library.
fn extends(c: char) -> bool {
    matches!(u32::from(c),
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x0610..=0x061A
        | 0x064B..=0x065F | 0x0900..=0x0903 | 0x093A..=0x093C | 0x093E..=0x094F
        | 0x0951..=0x0957 | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E
        | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200C..=0x200D | 0x20D0..=0x20FF
        | 0x3099..=0x309A | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F
        | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F | 0xE0100..=0xE01EF)
}

fn regional_indicator(c: char) -> bool {
    matches!(u32::from(c), 0x1F1E6..=0x1F1FF)
}

/// The end of the cursor unit that starts at `at`.
pub(crate) fn next_boundary(text: &str, at: usize) -> usize {
    let rest = &text[at..];
    if rest.starts_with("\r\n") {
        return at + 2;
    }
    let mut chars = rest.char_indices().peekable();
    let Some((_, first)) = chars.next() else {
        return at;
    };
    if first == '\n' || first == '\r' {
        return at + 1;
    }
    let mut previous = first;
    let mut flag_open = regional_indicator(first);
    while let Some(&(offset, c)) = chars.peek() {
        let joined = extends(c) || previous == '\u{200D}' || (flag_open && regional_indicator(c));
        if !joined {
            return at + offset;
        }
        flag_open = false;
        previous = c;
        chars.next();
    }
    text.len()
}

/// The start of the cursor unit that ends at `at`.
pub(crate) fn previous_boundary(text: &str, at: usize) -> usize {
    if text[..at].ends_with("\r\n") {
        return at - 2;
    }
    // Walk forward from the start of the line so that pairs like flags stay aligned.
    let mut unit = text[..at].rfind(['\n', '\r']).map_or(0, |i| i + 1);
    if unit == at {
        return at.saturating_sub(1);
    }
    loop {
        let next = next_boundary(text, unit);
        if next >= at {
            return unit;
        }
        unit = next;
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Class {
    Space,
    Word,
    Other,
    Break,
}

fn class(c: char) -> Class {
    match c {
        '\n' | '\r' => Class::Break,
        c if c.is_whitespace() => Class::Space,
        c if c.is_alphanumeric() || c == '_' || extends(c) => Class::Word,
        _ => Class::Other,
    }
}

/// The word, run of punctuation or run of spaces around `at`.
pub(crate) fn word_at(text: &str, at: usize) -> Range<usize> {
    let wanted = text[at..]
        .chars()
        .next()
        .map(class)
        .filter(|&c| c != Class::Break && c != Class::Space)
        .or_else(|| text[..at].chars().next_back().map(class));
    let Some(wanted) = wanted.filter(|&c| c != Class::Break) else {
        return at..at;
    };
    let start = text[..at].trim_end_matches(|c| class(c) == wanted).len();
    let end = text.len() - text[at..].trim_start_matches(|c| class(c) == wanted).len();
    start..end
}

/// Where Ctrl+Right goes: behind the next word, or over one line break.
pub(crate) fn next_word(text: &str, at: usize) -> usize {
    let rest = text[at..].trim_start_matches(|c| class(c) == Class::Space);
    match rest.chars().next().map(class) {
        None => text.len(),
        Some(Class::Break) => next_boundary(text, text.len() - rest.len()),
        Some(kind) => text.len() - rest.trim_start_matches(|c| class(c) == kind).len(),
    }
}

/// Where Ctrl+Left goes: to the start of the previous word, or over one line break.
pub(crate) fn previous_word(text: &str, at: usize) -> usize {
    let rest = text[..at].trim_end_matches(|c| class(c) == Class::Space);
    match rest.chars().next_back().map(class) {
        None => 0,
        Some(Class::Break) => previous_boundary(text, rest.len()),
        Some(kind) => rest.trim_end_matches(|c| class(c) == kind).len(),
    }
}
