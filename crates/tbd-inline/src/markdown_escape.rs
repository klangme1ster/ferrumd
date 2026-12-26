// Ported from marktext/marktext@a520bef packages/muya/src/utils/markdownEscape.ts (MIT).
use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

/// Named character references and their characters.
static HTML_ENTITIES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let json_str = include_str!("../data/html5_entities.json");
    let parsed: serde_json::Value = match serde_json::from_str(json_str) {
        Ok(v) => v,
        Err(_) => return HashMap::new(),
    };
    let entities = match parsed.get("entities").and_then(|v| v.as_object()) {
        Some(e) => e,
        None => return HashMap::new(),
    };
    let mut map = HashMap::with_capacity(entities.len());
    for (k, v) in entities {
        if let Some(s) = v.as_str() {
            map.insert(k.clone(), s.to_string());
        }
    }
    map
});

/// A backslash escape or a character reference.
static MARKDOWN_ESCAPE_RE: LazyLock<Regex> = LazyLock::new(|| {
    match RegexBuilder::new(&format!(
        r"\\({})|{}",
        crate::rules::ASCII_PUNCTUATION,
        crate::rules::CHARACTER_REFERENCE
    ))
    .case_insensitive(true)
    .build()
    {
        Ok(r) => r,
        Err(e) => panic!("Failed to compile markdown escape regex: {}", e),
    }
});

/// The character of a reference such as `&amp;` or `&#38;`; unknown ones stay as they are.
pub fn decode_character_reference(reference: &str) -> String {
    if reference.len() < 3 || reference.as_bytes().get(1) != Some(&b'#') {
        let name = &reference[1..reference.len().saturating_sub(1)];
        HTML_ENTITIES
            .get(name)
            .cloned()
            .unwrap_or_else(|| reference.to_string())
    } else {
        let hex = reference.as_bytes()[2] == b'x' || reference.as_bytes()[2] == b'X';
        let num_str = &reference[if hex { 3 } else { 2 }..reference.len().saturating_sub(1)];
        let code = u32::from_str_radix(num_str, if hex { 16 } else { 10 }).unwrap_or(0);

        if code == 0 || code > 0x10FFFF || (0xD800..=0xDFFF).contains(&code) {
            '\u{FFFD}'.to_string()
        } else {
            char::from_u32(code).map_or('\u{FFFD}'.to_string(), |c| c.to_string())
        }
    }
}

/// Resolves backslash escapes and character references.
pub fn decode_markdown_string(text: &str) -> String {
    MARKDOWN_ESCAPE_RE
        .replace_all(text, |caps: &regex::Captures<'_>| {
            if let Some(punct) = caps.get(1) {
                punct.as_str().to_string()
            } else {
                match caps.get(0) {
                    Some(m) => decode_character_reference(m.as_str()),
                    None => String::new(),
                }
            }
        })
        .into_owned()
}

/// Escapes what would end an attribute in HTML.
pub fn escape_link_attribute(text: &str) -> String {
    let re = match Regex::new(r"[\\&<>\p{Cc}]") {
        Ok(r) => r,
        Err(e) => panic!("Failed to compile escape link attribute regex: {}", e),
    };
    re.replace_all(text, |caps: &regex::Captures<'_>| match caps.get(0) {
        Some(m) => {
            let c = match m.as_str().chars().next() {
                Some(c) => c,
                None => return String::new(),
            };
            if c.is_control() {
                format!("&#{};", c as u32)
            } else {
                format!("\\{}", c)
            }
        }
        None => String::new(),
    })
    .into_owned()
}

/// Escapes a title so that it can be written in a link.
pub fn encode_link_title(title: &str) -> String {
    escape_link_attribute(title).replace('"', "\\\"")
}

/// Characters that a backslash can escape.
fn is_ascii_punctuation(c: char) -> bool {
    matches!(
        c,
        '!' | '"'
            | '#'
            | '$'
            | '%'
            | '&'
            | '\''
            | '('
            | ')'
            | '*'
            | '+'
            | ','
            | '-'
            | '.'
            | '/'
            | ':'
            | ';'
            | '<'
            | '='
            | '>'
            | '?'
            | '@'
            | '['
            | '\\'
            | ']'
            | '^'
            | '_'
            | '`'
            | '{'
            | '|'
            | '}'
            | '~'
    )
}

/// Whether an escape sequence starts at `index`.
pub fn is_punctuation_escape(text: &str, index: usize) -> bool {
    text.as_bytes().get(index) == Some(&b'\\')
        && text
            .get(index + 1..)
            .and_then(|rest| rest.chars().next())
            .is_some_and(is_ascii_punctuation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_escape_decode_named() {
        assert_eq!(decode_character_reference("&amp;"), "&");
        assert_eq!(decode_character_reference("&Dcaron;"), "Ď");
    }

    #[test]
    fn markdown_escape_decode_numeric() {
        assert_eq!(decode_character_reference("&#35;"), "#");
        assert_eq!(decode_character_reference("&#x22;"), "\"");
    }

    #[test]
    fn markdown_escape_decode_invalid() {
        assert_eq!(decode_character_reference("&#0;"), "\u{FFFD}");
        assert_eq!(decode_character_reference("&bogus;"), "&bogus;");
    }

    #[test]
    fn markdown_escape_decode_markdown_string() {
        assert_eq!(decode_markdown_string("\\*"), "*");
        assert_eq!(decode_markdown_string("\\a"), "\\a");
        assert_eq!(decode_markdown_string("\\&amp;"), "&amp;");
    }

    #[test]
    fn markdown_escape_escape_link_attribute() {
        let res = escape_link_attribute(r#"foo & bar < baz > \ qux"#);
        assert_eq!(res, r#"foo \& bar \< baz \> \\ qux"#);
    }

    #[test]
    fn markdown_escape_encode_link_title() {
        let res = encode_link_title(r#"foo " bar"#);
        assert_eq!(res, r#"foo \" bar"#);
    }

    #[test]
    fn markdown_escape_is_punctuation_escape() {
        assert!(is_punctuation_escape("\\*", 0));
        assert!(!is_punctuation_escape("\\a", 0));
        assert!(!is_punctuation_escape("a\\*", 0));
    }

    #[test]
    fn markdown_escape_escape_control_chars() {
        let res = escape_link_attribute("\n");
        assert_eq!(res, "&#10;");
    }
}
