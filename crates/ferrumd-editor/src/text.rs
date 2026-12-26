//! Lines and cursor units of a text. All positions are UTF-8 byte offsets.

use std::ops::Range;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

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

/// Combining marks and joiners, which belong to the word they are in.
fn extends(c: char) -> bool {
    if c.is_ascii() {
        return false;
    }
    let mut pair = String::from('a');
    pair.push(c);
    pair.graphemes(true).count() == 1
}

/// The end of the cursor unit (grapheme cluster) that starts at `at`.
pub fn next_boundary(text: &str, at: usize) -> usize {
    // With the whole text as one chunk the cursor never asks for more context.
    match GraphemeCursor::new(at, text.len(), true).next_boundary(text, 0) {
        Ok(Some(next)) => next,
        _ => text.len(),
    }
}

/// The start of the cursor unit that ends at `at`.
pub fn previous_boundary(text: &str, at: usize) -> usize {
    match GraphemeCursor::new(at, text.len(), true).prev_boundary(text, 0) {
        Ok(Some(previous)) => previous,
        _ => 0,
    }
}

/// Kinds of characters; words are runs of one kind.
#[derive(PartialEq, Clone, Copy)]
enum Class {
    Space,
    Word,
    Other,
    Break,
}

/// The kind of a character.
fn class(c: char) -> Class {
    match c {
        '\n' | '\r' => Class::Break,
        c if c.is_whitespace() => Class::Space,
        c if c.is_alphanumeric() || c == '_' || extends(c) => Class::Word,
        _ => Class::Other,
    }
}

/// The word, run of punctuation or run of spaces around `at`.
pub fn word_at(text: &str, at: usize) -> Range<usize> {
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
pub fn next_word(text: &str, at: usize) -> usize {
    let rest = text[at..].trim_start_matches(|c| class(c) == Class::Space);
    match rest.chars().next().map(class) {
        None => text.len(),
        Some(Class::Break) => next_boundary(text, text.len() - rest.len()),
        Some(kind) => text.len() - rest.trim_start_matches(|c| class(c) == kind).len(),
    }
}

/// Where Ctrl+Left goes: to the start of the previous word, or over one line break.
pub fn previous_word(text: &str, at: usize) -> usize {
    let rest = text[..at].trim_end_matches(|c| class(c) == Class::Space);
    match rest.chars().next_back().map(class) {
        None => 0,
        Some(Class::Break) => previous_boundary(text, rest.len()),
        Some(kind) => rest.trim_end_matches(|c| class(c) == kind).len(),
    }
}

/// The part in which two texts differ: where it starts, and where it ends in each of them.
/// All three are character boundaries.
pub fn difference(old: &str, new: &str) -> (usize, usize, usize) {
    /// Compared at once, which is much faster than byte by byte.
    const CHUNK: usize = 256;
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let common = a.len().min(b.len());
    let mut start = 0;
    while start + CHUNK <= common && a[start..start + CHUNK] == b[start..start + CHUNK] {
        start += CHUNK;
    }
    while start < common && a[start] == b[start] {
        start += 1;
    }
    while !(old.is_char_boundary(start) && new.is_char_boundary(start)) {
        start -= 1;
    }
    let tail = |same: usize| (a.len() - same, b.len() - same);
    let (mut same, limit) = (0, common - start);
    while same + CHUNK <= limit {
        let (x, y) = tail(same);
        if a[x - CHUNK..x] != b[y - CHUNK..y] {
            break;
        }
        same += CHUNK;
    }
    while same < limit && a[a.len() - same - 1] == b[b.len() - same - 1] {
        same += 1;
    }
    while !(old.is_char_boundary(a.len() - same) && new.is_char_boundary(b.len() - same)) {
        same -= 1;
    }
    let (old_end, new_end) = tail(same);
    (start, old_end, new_end)
}
