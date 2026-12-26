//! Recognizers for single block constructs. All take text without leading indentation.

use crate::block::{Alert, Align};

/// Space or tab.
fn is_space(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

/// Without spaces and tabs at both ends.
pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t'])
}

/// `(level, content start, content end)` of an ATX heading.
pub(crate) fn atx_heading(text: &str) -> Option<(u8, usize, usize)> {
    let level = text.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) || !text[level..].bytes().next().is_none_or(is_space) {
        return None;
    }
    let start = text.len() - text[level..].trim_start_matches([' ', '\t']).len();
    let mut content = text[start..].trim_end_matches([' ', '\t']);
    let without = content.trim_end_matches('#');
    if without.is_empty() || without.ends_with([' ', '\t']) {
        content = without.trim_end_matches([' ', '\t']);
    }
    Some((level as u8, start, start + content.len()))
}

/// Whether the line is a horizontal rule.
pub(crate) fn thematic_break(text: &str) -> bool {
    let Some(marker @ (b'*' | b'-' | b'_')) = text.bytes().next() else {
        return false;
    };
    let mut count = 0;
    for byte in text.bytes() {
        if byte == marker {
            count += 1;
        } else if !is_space(byte) {
            return false;
        }
    }
    count >= 3
}

/// The heading level of an underline, `=` or `-`.
pub(crate) fn setext_underline(text: &str) -> Option<u8> {
    let marker = text.bytes().next()?;
    let level = match marker {
        b'=' => 1,
        b'-' => 2,
        _ => return None,
    };
    let run = text.trim_end_matches([' ', '\t']);
    run.bytes().all(|b| b == marker).then_some(level)
}

/// `(fence byte, fence length)` of an opening code fence.
pub(crate) fn open_fence(text: &str) -> Option<(u8, usize)> {
    let marker @ (b'`' | b'~') = text.bytes().next()? else {
        return None;
    };
    let length = text.bytes().take_while(|&b| b == marker).count();
    if length < 3 || (marker == b'`' && text[length..].contains('`')) {
        return None;
    }
    Some((marker, length))
}

/// Whether the line ends a code block with this fence.
pub(crate) fn closes_fence(text: &str, marker: u8, length: usize) -> bool {
    let run = text.bytes().take_while(|&b| b == marker).count();
    run >= length && trim(&text[run..]).is_empty()
}

/// The marker of a list item.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ListMarker {
    /// Bytes of the marker itself.
    pub length: usize,
    /// The number, `None` for a bullet.
    pub start: Option<u64>,
    /// The bullet, or the character behind the number.
    pub delimiter: u8,
}

/// Reads a bullet or number at the start.
pub(crate) fn list_marker(text: &str) -> Option<ListMarker> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let delimiter = *text.as_bytes().get(digits)?;
    let start = match (digits, delimiter) {
        (0, b'-' | b'+' | b'*') => None,
        (1..=9, b'.' | b')') => Some(text[..digits].parse().ok()?),
        _ => return None,
    };
    let length = digits + 1;
    text[length..]
        .bytes()
        .next()
        .is_none_or(is_space)
        .then_some(ListMarker {
            length,
            start,
            delimiter,
        })
}

/// How an HTML block ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HtmlEnd {
    /// The line containing one of these (ASCII case-insensitive) is the last one.
    Contains(&'static [&'static str]),
    /// Ends before the next blank line.
    Blank,
}

/// Elements whose content is taken literally up to the closing tag.
const RAW_TAGS: [&str; 4] = ["script", "pre", "style", "textarea"];
/// Elements that start an HTML block wherever a line begins with them.
const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "source",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

/// Returns the end condition and whether the block may interrupt a paragraph.
pub(crate) fn html_block(text: &str) -> Option<(HtmlEnd, bool)> {
    let rest = text.strip_prefix('<')?;
    let name_of = |s: &str| -> String {
        s.bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
            .map(|b| b.to_ascii_lowercase() as char)
            .collect()
    };
    if rest.starts_with("!--") {
        return Some((HtmlEnd::Contains(&["-->"]), true));
    }
    if rest.starts_with('?') {
        return Some((HtmlEnd::Contains(&["?>"]), true));
    }
    if rest.starts_with("![CDATA[") {
        return Some((HtmlEnd::Contains(&["]]>"]), true));
    }
    if rest.starts_with('!') && rest.as_bytes().get(1).is_some_and(u8::is_ascii_alphabetic) {
        return Some((HtmlEnd::Contains(&[">"]), true));
    }
    let closing = rest.starts_with('/');
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let name = name_of(rest);
    let after = &rest[name.len()..];
    let boundary = after
        .bytes()
        .next()
        .is_none_or(|b| is_space(b) || b == b'>');
    if !closing && boundary && RAW_TAGS.contains(&name.as_str()) {
        let end = &["</script>", "</pre>", "</style>", "</textarea>"];
        return Some((HtmlEnd::Contains(end), true));
    }
    if (boundary || after.starts_with("/>")) && BLOCK_TAGS.contains(&name.as_str()) {
        return Some((HtmlEnd::Blank, true));
    }
    if complete_tag(after, closing, &name) && !RAW_TAGS.contains(&name.as_str()) {
        return Some((HtmlEnd::Blank, false));
    }
    None
}

/// Whether `after` (the text following the tag name) completes a tag and nothing else follows.
fn complete_tag(after: &str, closing: bool, name: &str) -> bool {
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return false;
    }
    let bytes = after.as_bytes();
    let mut i = 0;
    let skip_space = |mut i: usize| {
        while bytes.get(i).copied().is_some_and(is_space) {
            i += 1;
        }
        i
    };
    loop {
        let next = skip_space(i);
        let spaced = next > i;
        i = next;
        match bytes.get(i) {
            Some(b'>') => return trim(&after[i + 1..]).is_empty(),
            Some(b'/') if !closing && bytes.get(i + 1) == Some(&b'>') => {
                return trim(&after[i + 2..]).is_empty();
            }
            Some(&b)
                if spaced && !closing && (b.is_ascii_alphabetic() || b == b'_' || b == b':') =>
            {
                while bytes
                    .get(i)
                    .is_some_and(|&b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
                {
                    i += 1;
                }
                let equals = skip_space(i);
                if bytes.get(equals) != Some(&b'=') {
                    continue;
                }
                i = skip_space(equals + 1);
                match bytes.get(i) {
                    Some(&quote @ (b'"' | b'\'')) => {
                        let Some(close) = bytes[i + 1..].iter().position(|&b| b == quote) else {
                            return false;
                        };
                        i += close + 2;
                    }
                    _ => {
                        let start = i;
                        while bytes
                            .get(i)
                            .is_some_and(|&b| !is_space(b) && !b"\"'=<>`".contains(&b))
                        {
                            i += 1;
                        }
                        if i == start {
                            return false;
                        }
                    }
                }
            }
            _ => return false,
        }
    }
}

/// Byte ranges of the cells of a table row, surrounding whitespace removed.
pub(crate) fn table_cells(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut end = text.trim_end_matches([' ', '\t']).len();
    while start < end && is_space(bytes[start]) {
        start += 1;
    }
    if start < end && bytes[start] == b'|' {
        start += 1;
    }
    let escaped = |at: usize| {
        bytes[..at]
            .iter()
            .rev()
            .take_while(|&&b| b == b'\\')
            .count()
            % 2
            == 1
    };
    if end > start && bytes[end - 1] == b'|' && !escaped(end - 1) {
        end -= 1;
    }
    let mut cells = Vec::new();
    let mut cell = start;
    for at in start..=end {
        if at == end || (bytes[at] == b'|' && !escaped(at)) {
            let (mut a, mut b) = (cell, at);
            while a < b && is_space(bytes[a]) {
                a += 1;
            }
            while b > a && is_space(bytes[b - 1]) {
                b -= 1;
            }
            cells.push((a, b));
            cell = at + 1;
        }
    }
    cells
}

/// The alignments of a table's second line; `None` if it is something else.
pub(crate) fn table_delimiter(text: &str) -> Option<Vec<Align>> {
    if !text.contains('-') || !text.bytes().all(|b| b"|-: \t".contains(&b)) {
        return None;
    }
    table_cells(text)
        .into_iter()
        .map(|(start, end)| {
            let cell = &text[start..end];
            let left = cell.starts_with(':');
            let right = cell.ends_with(':');
            let dashes = cell.strip_prefix(':').unwrap_or(cell);
            let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
            if dashes.is_empty() || !dashes.bytes().all(|b| b == b'-') {
                return None;
            }
            Some(match (left, right) {
                (true, true) => Align::Center,
                (true, false) => Align::Left,
                (false, true) => Align::Right,
                (false, false) => Align::None,
            })
        })
        .collect()
}

/// `(label, bytes consumed)` of a footnote definition marker `[^label]:`.
pub(crate) fn footnote_marker(text: &str) -> Option<(&str, usize)> {
    let rest = text.strip_prefix("[^")?;
    let close = rest.find(']')?;
    let label = &rest[..close];
    if label.is_empty() || label.contains([' ', '\t', '[']) || !rest[close + 1..].starts_with(':') {
        return None;
    }
    Some((label, close + 4))
}

/// The kind of alert that a line like `[!NOTE]` announces.
pub(crate) fn alert_marker(line: &str) -> Option<Alert> {
    let name = trim(line).strip_prefix("[!")?.strip_suffix(']')?;
    [
        ("note", Alert::Note),
        ("tip", Alert::Tip),
        ("important", Alert::Important),
        ("warning", Alert::Warning),
        ("caution", Alert::Caution),
    ]
    .into_iter()
    .find_map(|(key, alert)| name.eq_ignore_ascii_case(key).then_some(alert))
}

/// A link definition at the start of a text.
pub(crate) struct ReferenceDefinition<'a> {
    pub label: &'a str,
    pub destination: &'a str,
    pub title: &'a str,
    /// Bytes consumed, including the newline that ends the definition.
    pub length: usize,
}

/// Parses a link reference definition at the start of `text` (lines joined by `\n`).
pub(crate) fn reference_definition(text: &str) -> Option<ReferenceDefinition<'_>> {
    let bytes = text.as_bytes();
    if bytes.first() != Some(&b'[') {
        return None;
    }
    let mut i = 1;
    loop {
        match bytes.get(i)? {
            b']' => break,
            b'[' => return None,
            b'\\' => i += 2,
            _ => i += 1,
        }
        if i > 1000 {
            return None;
        }
    }
    let label = &text[1..i];
    if label.trim().is_empty() || bytes.get(i + 1) != Some(&b':') {
        return None;
    }
    // Skips spaces, tabs and at most one newline.
    let skip = |mut i: usize| {
        let mut newline = false;
        while let Some(&b) = bytes.get(i) {
            if b == b'\n' && !newline {
                newline = true;
            } else if !is_space(b) {
                break;
            }
            i += 1;
        }
        i
    };
    i = skip(i + 2);
    let destination;
    if bytes.get(i) == Some(&b'<') {
        let start = i + 1;
        i = start;
        loop {
            match bytes.get(i)? {
                b'>' => break,
                b'<' | b'\n' => return None,
                b'\\' => i += 2,
                _ => i += 1,
            }
        }
        destination = &text[start..i];
        i += 1;
    } else {
        let start = i;
        let mut depth = 0i32;
        while let Some(&b) = bytes.get(i) {
            match b {
                b'\\' if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 1,
                b'(' => depth += 1,
                b')' if depth == 0 => break,
                b')' => depth -= 1,
                _ if b <= b' ' => break,
                _ => {}
            }
            i += 1;
        }
        if i == start || depth != 0 {
            return None;
        }
        destination = &text[start..i];
    }
    // The end of the definition if the rest of the line at `i` is blank.
    let line_end = |mut i: usize| {
        while bytes.get(i).copied().is_some_and(is_space) {
            i += 1;
        }
        match bytes.get(i) {
            None => Some(i),
            Some(b'\n') => Some(i + 1),
            _ => None,
        }
    };
    let without_title = line_end(i);
    let title_start = skip(i);
    if title_start > i
        && let Some(&open @ (b'"' | b'\'' | b'(')) = bytes.get(title_start)
    {
        let close = if open == b'(' { b')' } else { open };
        let mut j = title_start + 1;
        while let Some(&b) = bytes.get(j) {
            if b == close {
                if let Some(length) = line_end(j + 1) {
                    return Some(ReferenceDefinition {
                        label,
                        destination,
                        title: &text[title_start + 1..j],
                        length,
                    });
                }
                break;
            }
            j += if b == b'\\' { 2 } else { 1 };
        }
    }
    without_title.map(|length| ReferenceDefinition {
        label,
        destination,
        title: "",
        length,
    })
}
