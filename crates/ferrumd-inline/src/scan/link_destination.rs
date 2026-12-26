// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/linkDestination.ts (MIT).
use crate::markdown_escape::{decode_markdown_string, is_punctuation_escape};

/// Destination and title of an inline link.
#[derive(Debug, Clone)]
pub struct LinkTail {
    pub src: String,
    pub title: String,
    /// UTF-8 byte offset of the closing `)`, excluded from the destination/title source.
    pub length: usize,
}

/// Deepest nesting of parentheses in a destination, as in the CommonMark reference
/// implementation. Upstream has no limit, which makes the time for many unclosed links grow
/// with the square of their number.
const MAX_PARENTHESES: usize = 32;

/// Characters that end a destination without angle brackets.
fn is_control_or_space(b: u8) -> bool {
    b <= 0x20 || b == 0x7F
}

/// Skips white space with at most one line break; `None` if there are more.
fn skip_spaces(text: &str, mut index: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut line_endings = 0;
    while index < bytes.len() {
        let b = bytes[index];
        if b == b' ' || b == b'\t' || b == b'\n' || b == b'\r' {
            if b == b'\n' || b == b'\r' {
                line_endings += 1;
                if line_endings > 1 {
                    return None;
                }
                if b == b'\r' && index + 1 < bytes.len() && bytes[index + 1] == b'\n' {
                    index += 2;
                    continue;
                }
            }
            index += 1;
        } else {
            break;
        }
    }
    Some(index)
}

/// The `>` that ends the destination starting at `start`.
fn find_angle_destination_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() {
        if is_punctuation_escape(text, i) {
            i += 2;
            continue;
        }
        let b = bytes[i];
        if b == b'<' || b == b'\n' || b == b'\r' {
            return None;
        }
        if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The end of a destination without angle brackets; `None` if its parentheses do not match.
fn find_bare_destination_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        if is_punctuation_escape(text, i) {
            i += 2;
            continue;
        }
        let b = bytes[i];
        if is_control_or_space(b) {
            break;
        }
        if b == b')' && depth == 0 {
            break;
        }
        if b == b'(' {
            depth += 1;
            if depth > MAX_PARENTHESES {
                return None;
            }
        } else if b == b')' {
            depth -= 1;
        }
        i += 1;
    }
    if depth == 0 { Some(i) } else { None }
}

/// Whether the line break at `start` is followed by an empty line.
fn is_blank_line(text: &str, start: usize) -> bool {
    let bytes = text.as_bytes();
    let mut i = start;
    if i < bytes.len() && bytes[i] == b'\r' {
        i += 1;
        if i < bytes.len() && bytes[i] == b'\n' {
            i += 1;
        }
    } else if i < bytes.len() && bytes[i] == b'\n' {
        i += 1;
    } else {
        return false;
    }
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i < bytes.len() && (bytes[i] == b'\r' || bytes[i] == b'\n') {
        return true;
    }
    false
}

/// The position behind the quote that ends the title starting at `start`.
fn find_title_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let closer_byte = match bytes[start] {
        b'"' => Some(b'"'),
        b'\'' => Some(b'\''),
        b'(' => Some(b')'),
        _ => None,
    }?;

    let mut i = start + 1;
    while i < bytes.len() {
        if is_punctuation_escape(text, i) {
            i += 2;
            continue;
        }
        let b = bytes[i];
        if (b == b'\n' || b == b'\r') && is_blank_line(text, i) {
            return None;
        }
        if b == b'(' && closer_byte == b')' {
            return None;
        }
        if b == closer_byte {
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

/// Reads what follows `](`, up to the closing parenthesis.
pub fn parse_src_and_title(text: &str) -> Option<LinkTail> {
    let start = skip_spaces(text, 0)?;
    let bytes = text.as_bytes();

    if start >= bytes.len() {
        return None;
    }

    let (src, mut index) = if bytes[start] == b'<' {
        let end = find_angle_destination_end(text, start)?;
        (&text[start + 1..end], end + 1)
    } else {
        let end = find_bare_destination_end(text, start)?;
        (&text[start..end], end)
    };

    let mut title = String::new();
    let title_start = skip_spaces(text, index)?;
    if title_start < bytes.len() && bytes[title_start] != b')' {
        if title_start == index {
            return None;
        }
        let title_end = find_title_end(text, title_start)?;
        title = decode_markdown_string(&text[title_start + 1..title_end - 1]);
        index = skip_spaces(text, title_end)?;
    } else {
        index = title_start;
    }

    if index >= bytes.len() || bytes[index] != b')' {
        return None;
    }

    Some(LinkTail {
        src: decode_markdown_string(src),
        title,
        length: index,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nesting_of_parentheses_is_limited() {
        let nested = |depth: usize| format!("{}{})", "(".repeat(depth), ")".repeat(depth));
        assert!(parse_src_and_title(&nested(32)).is_some());
        assert!(parse_src_and_title(&nested(33)).is_none());
    }

    #[test]
    fn link_destination_basic_url_title() {
        let tail = parse_src_and_title("/url \"title\")").expect("valid link tail");
        assert_eq!(tail.src, "/url");
        assert_eq!(tail.title, "title");
        assert_eq!(tail.length, 12);
    }

    #[test]
    fn link_destination_single_quote_title() {
        let tail = parse_src_and_title("/url 'title')").expect("valid link tail");
        assert_eq!(tail.src, "/url");
        assert_eq!(tail.title, "title");
        assert_eq!(tail.length, 12);
    }

    #[test]
    fn link_destination_paren_title() {
        let tail = parse_src_and_title("/url (title))").expect("valid link tail");
        assert_eq!(tail.src, "/url");
        assert_eq!(tail.title, "title");
        assert_eq!(tail.length, 12);
    }

    #[test]
    fn link_destination_angle_basic() {
        let tail = parse_src_and_title("<b)c>)").expect("valid link tail");
        assert_eq!(tail.src, "b)c");
        assert_eq!(tail.title, "");
        assert_eq!(tail.length, 5);
    }

    #[test]
    fn link_destination_angle_nested_parens() {
        let tail = parse_src_and_title("<foo(and(bar)>)").expect("valid link tail");
        assert_eq!(tail.src, "foo(and(bar)");
        assert_eq!(tail.title, "");
        assert_eq!(tail.length, 14);
    }

    #[test]
    fn link_destination_space_in_bare_dest() {
        assert!(parse_src_and_title("/my uri)").is_none());
    }

    #[test]
    fn link_destination_angle_with_space() {
        let tail = parse_src_and_title("</my uri>)").expect("valid link tail");
        assert_eq!(tail.src, "/my uri");
        assert_eq!(tail.title, "");
        assert_eq!(tail.length, 9);
    }

    #[test]
    fn link_destination_balanced_parens() {
        let tail = parse_src_and_title("foo(and(bar)))").expect("valid link tail");
        assert_eq!(tail.src, "foo(and(bar))");
        assert_eq!(tail.title, "");
        assert_eq!(tail.length, 13);
    }

    #[test]
    fn link_destination_escaped_parens() {
        let tail = parse_src_and_title("foo\\(and\\(bar\\))").expect("valid link tail");
        assert_eq!(tail.src, "foo(and(bar)");
        assert_eq!(tail.title, "");
        assert_eq!(tail.length, 15);
    }

    #[test]
    fn link_destination_empty() {
        let tail = parse_src_and_title(")").expect("valid link tail");
        assert_eq!(tail.src, "");
        assert_eq!(tail.title, "");
        assert_eq!(tail.length, 0);
    }

    #[test]
    fn link_destination_empty_angle() {
        let tail = parse_src_and_title("<>)").expect("valid link tail");
        assert_eq!(tail.src, "");
        assert_eq!(tail.title, "");
        assert_eq!(tail.length, 2);
    }

    #[test]
    fn link_destination_no_space_before_title() {
        // No space before the quote: the quote is part of the bare destination (upstream comment).
        let Some(tail) = parse_src_and_title("/url\"title\")") else {
            panic!("expected a bare destination");
        };
        assert_eq!(tail.src, "/url\"title\"");
        assert_eq!(tail.title, "");
    }

    #[test]
    fn link_destination_unterminated_title() {
        assert!(parse_src_and_title("/url \"title").is_none());
    }

    #[test]
    fn link_destination_newline_between_dest_title() {
        let tail = parse_src_and_title("/url\n\"title\")").expect("valid link tail");
        assert_eq!(tail.src, "/url");
        assert_eq!(tail.title, "title");
        assert_eq!(tail.length, 12);
    }

    #[test]
    fn link_destination_non_ascii() {
        let tail = parse_src_and_title("/ü \"tïtle\")").expect("valid link tail");
        assert_eq!(tail.src, "/ü");
        assert_eq!(tail.title, "tïtle");
        // UTF-8 byte offset of the closing `)`.
        assert_eq!(tail.length, 12);
    }
}
