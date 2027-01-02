//! Coloring of the Markdown source. It works line by line, with just enough context to know
//! code blocks and front matter, and does not have to agree with the parser in every corner.

use std::ops::Range;

/// What a line is as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineKind {
    Text,
    Heading,
    Code,
    Quote,
    /// Front matter.
    Meta,
    /// In a file that is not Markdown.
    Plain,
}

/// Colors by meaning; the theme gives the values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ink {
    Text,
    /// Headings, list markers and link texts.
    Accent,
    Code,
    /// Markers and link targets.
    Muted,
}

/// The fence that opens or closes a code block, and what follows it.
fn fence(line: &str) -> Option<(u8, usize, &str)> {
    let line = line.trim_start();
    let mark = line.bytes().next().filter(|&b| b == b'`' || b == b'~')?;
    let length = line.bytes().take_while(|&b| b == mark).count();
    (length >= 3).then(|| (mark, length, &line[length..]))
}

/// The kind of a line outside code blocks and front matter; a fence counts as code.
pub fn line_kind(line: &str) -> LineKind {
    if let Some((mark, _, rest)) = fence(line)
        && !(mark == b'`' && rest.contains('`'))
    {
        return LineKind::Code;
    }
    let start = line.trim_start();
    let level = start.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&level) && matches!(start.as_bytes().get(level), None | Some(b' ')) {
        LineKind::Heading
    } else if start.starts_with('>') {
        LineKind::Quote
    } else {
        LineKind::Text
    }
}

/// The kind of every line of a text, following fences and front matter across lines.
pub fn line_kinds<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<LineKind> {
    let mut open: Option<(u8, usize)> = None;
    let mut front = false;
    lines
        .enumerate()
        .map(|(number, line)| {
            if number == 0 && line == "---" {
                front = true;
                return LineKind::Meta;
            }
            if front {
                front = line != "---" && line != "...";
                return LineKind::Meta;
            }
            if let Some((mark, length)) = open {
                let closes = fence(line)
                    .is_some_and(|(m, l, rest)| m == mark && l >= length && rest.trim() == "");
                if closes {
                    open = None;
                }
                return LineKind::Code;
            }
            let kind = line_kind(line);
            if kind == LineKind::Code {
                open = fence(line).map(|(mark, length, _)| (mark, length));
            }
            kind
        })
        .collect()
}

/// The length of a list marker with its indentation and task box.
fn marker(line: &str) -> usize {
    let rest = line.trim_start();
    let indent = line.len() - rest.len();
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let mut length = match rest.as_bytes().get(digits) {
        Some(b'-' | b'*' | b'+') if digits == 0 => 1,
        Some(b'.' | b')') if (1..=9).contains(&digits) => digits + 1,
        _ => return 0,
    };
    if !rest[length..].starts_with(' ') {
        return 0;
    }
    if ["[ ]", "[x]", "[X]"]
        .iter()
        .any(|task| rest[length + 1..].starts_with(task))
    {
        length += 4;
    }
    indent + length
}

/// Splits a line into colored parts that cover all of it.
pub fn spans(line: &str, kind: LineKind) -> Vec<(Range<usize>, Ink)> {
    let whole = |ink| vec![(0..line.len(), ink)];
    match kind {
        LineKind::Heading => return whole(Ink::Accent),
        LineKind::Code => return whole(Ink::Code),
        LineKind::Quote | LineKind::Meta => return whole(Ink::Muted),
        LineKind::Plain => return whole(Ink::Text),
        LineKind::Text => {}
    }
    let mut special: Vec<(Range<usize>, Ink)> = Vec::new();
    let start = marker(line);
    if start > 0 {
        special.push((0..start, Ink::Accent));
    }
    let bytes = line.as_bytes();
    let mut at = start;
    // Where the text of a possible link began.
    let mut bracket = None;
    // Searching the rest of a long line again for every bracket would take ages.
    let last_close = line.rfind(')').unwrap_or(0);
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 1,
            b'`' => {
                let run = bytes[at..].iter().take_while(|&&b| b == b'`').count();
                let ticks = &line[at..at + run];
                if let Some(close) = line[at + run..].find(ticks) {
                    let end = at + 2 * run + close;
                    special.push((at..end, Ink::Code));
                    at = end;
                    continue;
                }
                at += run - 1;
            }
            b'[' => bracket = Some(at),
            b']' if bytes.get(at + 1) == Some(&b'(') && at < last_close => {
                if let (Some(open), Some(close)) = (bracket, line[at..].find(')')) {
                    special.push((open..at + 1, Ink::Accent));
                    special.push((at + 1..at + close + 1, Ink::Muted));
                    at += close + 1;
                    bracket = None;
                    continue;
                }
            }
            b'|' => special.push((at..at + 1, Ink::Muted)),
            _ => {}
        }
        at += 1;
    }
    // Fill the gaps; parts found inside a link text give way to it.
    special.sort_by_key(|(range, _)| range.start);
    let mut out = Vec::new();
    let mut done = 0;
    for (range, ink) in special {
        if range.start < done {
            continue;
        }
        if range.start > done {
            out.push((done..range.start, Ink::Text));
        }
        done = range.end;
        out.push((range, ink));
    }
    if done < line.len() || out.is_empty() {
        out.push((done..line.len(), Ink::Text));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use LineKind::{Code, Heading, Meta, Quote, Text};

    #[test]
    fn code_blocks_and_front_matter_are_followed_across_lines() {
        let source = "---\ntitle: x\n---\n# H\n````\n```\n# no\n````\n> q\n#no\n~~~\nopen";
        assert_eq!(
            line_kinds(source.lines()),
            [
                Meta, Meta, Meta, Heading, Code, Code, Code, Code, Quote, Text, Code, Code
            ]
        );
    }

    #[test]
    fn spans_cover_the_line_exactly() {
        for line in [
            "",
            "- [x] a `b` [c](d) | é",
            "12. ``a`b`` [`x`](y)",
            "\\` not code ` [open](",
            "漢字 ](x) `",
        ] {
            let mut end = 0;
            for (range, _) in spans(line, Text) {
                assert_eq!(range.start, end, "{line:?}");
                assert!(line.get(range.clone()).is_some(), "{line:?}");
                end = range.end;
            }
            assert_eq!(end, line.len(), "{line:?}");
        }
        let inks: Vec<Ink> = spans("- `a` [b](c)", Text).iter().map(|s| s.1).collect();
        use Ink::{Accent, Muted};
        assert_eq!(
            inks,
            [Accent, Ink::Text, Ink::Code, Ink::Text, Accent, Muted]
        );
    }
}
