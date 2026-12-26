//! Reads the simple HTML that is common in Markdown files.
//!
//! This is no HTML parser: it knows a fixed set of harmless elements. A block with anything else
//! is not taken apart at all and stays visible as source.

use std::ops::Range;
use std::rc::Rc;

use ferrumd_inline::markdown_escape::decode_character_reference;
use ferrumd_inline::scan::html_attributes::decode_html_attribute;
use ferrumd_syntax::Align;

/// Elements within a line.
const INLINE: [&str; 34] = [
    "a", "abbr", "b", "bdi", "big", "br", "cite", "code", "del", "dfn", "em", "font", "i", "img",
    "ins", "kbd", "mark", "nobr", "picture", "q", "s", "samp", "small", "source", "span", "strike",
    "strong", "sub", "sup", "time", "tt", "u", "var", "wbr",
];
/// Elements that only separate their content from the rest, and may align it.
const CONTAINERS: [&str; 18] = [
    "address",
    "article",
    "aside",
    "center",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "figcaption",
    "figure",
    "footer",
    "header",
    "hgroup",
    "main",
    "nav",
    "p",
    "section",
];
/// Elements that are shown in a way of their own.
const STRUCTURE: [&str; 22] = [
    "blockquote",
    "col",
    "colgroup",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "li",
    "ol",
    "pre",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];
/// Longest character reference that is looked for.
const REFERENCE_LIMIT: usize = 40;

/// What a piece of HTML is.
#[derive(Debug, Clone, PartialEq)]
pub enum Part<'a> {
    Text,
    Comment,
    /// A start tag: its name in lower case, and as written.
    Open(String, &'a str),
    /// The name of an end tag.
    Close(String),
    /// Declarations and unfinished tags.
    Other,
}

/// The kinds of elements, see `INLINE` and the lists after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Inline,
    Container,
    Structure,
    Unknown,
}

/// The kind of the element with this name.
pub fn kind(name: &str) -> Kind {
    if INLINE.contains(&name) {
        Kind::Inline
    } else if CONTAINERS.contains(&name) {
        Kind::Container
    } else if STRUCTURE.contains(&name) {
        Kind::Structure
    } else {
        Kind::Unknown
    }
}

/// The end of a tag that starts at the start of `rest`, behind its `>`. Values in quotes can
/// contain a `>`.
fn tag_end(rest: &str) -> Option<usize> {
    let mut quote = None;
    let mut before = b' ';
    for (at, byte) in rest.bytes().enumerate() {
        match (quote, byte) {
            (Some(open), _) if open == byte => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') if before == b'=' => quote = Some(byte),
            (None, b'>') => return Some(at + 1),
            _ => {}
        }
        if !byte.is_ascii_whitespace() {
            before = byte;
        }
    }
    None
}

/// Divides HTML into pieces without gaps.
pub fn scan(text: &str) -> Vec<(Range<usize>, Part<'_>)> {
    let mut parts = Vec::new();
    // Text up to here has been dealt with; from here to `at` it is plain.
    let (mut plain, mut at) = (0, 0);
    while let Some(found) = text[at..].find('<') {
        let start = at + found;
        let rest = &text[start..];
        let (length, part) = if rest.starts_with("<!--") {
            (rest.find("-->").map(|end| end + 3), Part::Comment)
        } else {
            let closing = rest.starts_with("</");
            let name: String = rest[1 + usize::from(closing)..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .map(|c| c.to_ascii_lowercase())
                .collect();
            if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                if rest.starts_with("<!") || rest.starts_with("<?") {
                    (Some(rest.len()), Part::Other)
                } else {
                    // Just a sign.
                    at = start + 1;
                    continue;
                }
            } else {
                let end = tag_end(rest);
                let part = match (end, closing) {
                    (None, _) => Part::Other,
                    (_, true) => Part::Close(name),
                    (Some(end), false) => Part::Open(name, &rest[..end]),
                };
                (end, part)
            }
        };
        if plain < start {
            parts.push((plain..start, Part::Text));
        }
        at = start + length.unwrap_or(rest.len());
        plain = at;
        parts.push((start..at, part));
    }
    if plain < text.len() {
        parts.push((plain..text.len(), Part::Text));
    }
    parts
}

/// The pieces of an HTML block; `None` if there is something in it that cannot be shown.
pub fn read(text: &str) -> Option<Vec<(Range<usize>, Part<'_>)>> {
    let parts = scan(text);
    let known = parts.iter().all(|(_, part)| match part {
        Part::Open(name, _) | Part::Close(name) => kind(name) != Kind::Unknown,
        Part::Other => false,
        Part::Text | Part::Comment => true,
    });
    known.then_some(parts)
}

/// The text without tags and comments.
pub fn plain(text: &str) -> String {
    let texts = scan(text).into_iter().filter(|(_, p)| *p == Part::Text);
    let all: String = texts.map(|(range, _)| &text[range]).collect();
    all.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The value of an attribute in a start tag, empty if it has none.
pub fn attribute(tag: &str, wanted: &str) -> Option<String> {
    let mut rest = tag.trim_start_matches('<');
    rest = rest.trim_end_matches('>').trim_end_matches('/');
    rest = &rest[rest.find(|c: char| c.is_ascii_whitespace())?..];
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        if rest.is_empty() {
            return None;
        }
        let end = rest
            .find(|c: char| c.is_ascii_whitespace() || c == '=')
            .unwrap_or(rest.len());
        let name = &rest[..end];
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(behind) = rest.strip_prefix('=') {
            let behind = behind.trim_start();
            let quote = behind.chars().next().filter(|c| matches!(c, '"' | '\''));
            let (start, end) = match quote {
                Some(quote) => (1, behind[1..].find(quote).map(|end| end + 1)),
                None => (0, behind.find(|c: char| c.is_ascii_whitespace())),
            };
            let end = end.unwrap_or(behind.len());
            value = &behind[start..end];
            rest = &behind[(end + start).min(behind.len())..];
        }
        if name.eq_ignore_ascii_case(wanted) {
            return Some(decode_html_attribute(value));
        }
    }
}

/// How a start tag aligns its content, if it says so.
pub fn align(name: &str, tag: &str) -> Option<Align> {
    if name == "center" {
        return Some(Align::Center);
    }
    match attribute(tag, "align")?.to_ascii_lowercase().as_str() {
        "center" | "middle" => Some(Align::Center),
        "right" => Some(Align::Right),
        "left" => Some(Align::Left),
        _ => None,
    }
}

/// A width or height that the author wants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    /// Logical pixels.
    Pixels(f32),
    /// Share of the width of the text.
    Share(f32),
}

/// Reads a length such as `96`, `96px` or `50%`.
fn length(value: &str) -> Option<Length> {
    let value = value.trim();
    let number = |v: &str| {
        let number: f32 = v.trim().parse().ok()?;
        (number > 0.0 && number < 100_000.0).then_some(number)
    };
    if let Some(percent) = value.strip_suffix('%') {
        return Some(Length::Share(number(percent)? / 100.0));
    }
    number(value.strip_suffix("px").unwrap_or(value)).map(Length::Pixels)
}

/// An image in the text.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub address: Rc<str>,
    /// The size the author wants; without it that of the file counts.
    pub width: Option<Length>,
    pub height: Option<Length>,
}

impl Image {
    /// An image in its own size.
    pub fn new(address: impl Into<Rc<str>>) -> Image {
        Image {
            address: address.into(),
            width: None,
            height: None,
        }
    }
}

/// The image of an `<img>` tag, and its description.
pub fn image(tag: &str) -> Option<(Image, String)> {
    let image = Image {
        width: attribute(tag, "width").and_then(|v| length(&v)),
        height: attribute(tag, "height").and_then(|v| length(&v)),
        ..Image::new(attribute(tag, "src")?)
    };
    Some((image, attribute(tag, "alt").unwrap_or_default()))
}

/// The character reference at the start of `text`, such as `&amp;`: its length and meaning.
pub fn reference(text: &str) -> Option<(usize, String)> {
    let inside = text.strip_prefix('&')?;
    let length = inside
        .bytes()
        .take(REFERENCE_LIMIT)
        .position(|b| !(b.is_ascii_alphanumeric() || b == b'#'))?;
    if length == 0 || inside.as_bytes()[length] != b';' {
        return None;
    }
    let raw = &text[..length + 2];
    let meaning = decode_character_reference(raw);
    (meaning != raw).then_some((raw.len(), meaning))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_is_divided_into_pieces() {
        let text = "a < b <!-- <p> --><IMG alt='1 > 0' src=x.png/>c</a >";
        let parts: Vec<_> = scan(text)
            .into_iter()
            .map(|(range, part)| (&text[range], part))
            .collect();
        let tag = "<IMG alt='1 > 0' src=x.png/>";
        assert_eq!(
            parts,
            [
                ("a < b ", Part::Text),
                ("<!-- <p> -->", Part::Comment),
                (tag, Part::Open("img".to_owned(), tag)),
                ("c", Part::Text),
                ("</a >", Part::Close("a".to_owned())),
            ]
        );
        assert_eq!(attribute(tag, "alt").as_deref(), Some("1 > 0"));
        for strange in [
            "<div",
            "<?php",
            "<!DOCTYPE html>",
            "<iframe>",
            "<a b='>",
            "<!-- x",
        ] {
            let unknown = read(strange).is_none();
            assert_eq!(unknown, strange != "<!-- x", "{strange}");
        }
    }

    #[test]
    fn attributes_and_lengths_are_read() {
        let tag = r#"<img hidden  SRC = "a&amp;b.png" width=50% height='20px' alt="" x=/>"#;
        let (image, alt) = image(tag).expect("image");
        assert_eq!((&*image.address, alt.as_str()), ("a&b.png", ""));
        assert_eq!(image.width, Some(Length::Share(0.5)));
        assert_eq!(image.height, Some(Length::Pixels(20.0)));
        assert_eq!(attribute(tag, "hidden").as_deref(), Some(""));
        assert_eq!(attribute(tag, "missing"), None);
        assert_eq!(attribute("<br>", "src"), None);
        assert_eq!(length("-3"), None);
        assert_eq!(length("auto"), None);
        assert_eq!(align("p", "<p align=Center>"), Some(Align::Center));
        assert_eq!(reference("&lt;x"), Some((4, "<".to_owned())));
        assert_eq!(reference("& x;"), None);
        assert_eq!(reference("&nonsense;"), None);
    }
}
