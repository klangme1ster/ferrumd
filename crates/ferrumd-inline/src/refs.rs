// Ported from marktext/marktext@a520bef packages/muya/src/state/referenceDefinitions.ts (MIT).
use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

use crate::case_folding::CASE_FOLDING;
use crate::rules::REFERENCE_DEFINITION;

/// Runs of white space.
static COLLAPSE_WHITESPACE_RE: LazyLock<Regex> = LazyLock::new(|| {
    match RegexBuilder::new(r"[\t\n\r\f\p{Zs}]+")
        .unicode(true)
        .build()
    {
        Ok(r) => r,
        Err(e) => panic!("Failed to compile collapse whitespace regex: {}", e),
    }
});

/// A space at either end.
static TRIM_SPACES_RE: LazyLock<Regex> =
    LazyLock::new(|| match RegexBuilder::new(r"^ | $").build() {
        Ok(r) => r,
        Err(e) => panic!("Failed to compile trim spaces regex: {}", e),
    });

/// The form in which two spellings of a label are equal.
pub fn normalize_label(label: &str) -> String {
    let collapsed = COLLAPSE_WHITESPACE_RE.replace_all(label, " ");
    let trimmed = TRIM_SPACES_RE.replace_all(&collapsed, "");
    let mut result = String::with_capacity(trimmed.len());
    for c in trimmed.chars() {
        if let Ok(at) = CASE_FOLDING.binary_search_by_key(&c, |&(from, _)| from) {
            result.push_str(CASE_FOLDING[at].1);
        } else {
            for ch in c.to_lowercase() {
                result.push(ch);
            }
        }
    }
    result
}

/// Link definitions by their normalized label.
pub type Labels = HashMap<String, ReferenceDefinitionData>;

/// Where a link definition leads.
#[derive(Debug, Clone)]
pub struct ReferenceDefinitionData {
    pub href: String,
    pub title: String,
}

/// The parts of a link definition as they were written.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedReferenceDefinition {
    pub raw: String,
    pub left_bracket: String,
    pub label: String,
    pub backlash: String,
    pub right_bracket: String,
    pub left_href_marker: String,
    pub href: String,
    pub right_href_marker: String,
    pub left_title_space: Option<String>,
    pub title_marker: String,
    pub title: String,
    pub right_title_space: String,
}

/// Splits a line that is a link definition.
pub fn parse_reference_definition(text: &str) -> Option<ParsedReferenceDefinition> {
    let caps = REFERENCE_DEFINITION.captures(text)?;
    let get = |i: usize| {
        caps.get(i)
            .and_then(|g| *g)
            .map_or("", |(s, e)| &text[s..e])
            .to_string()
    };
    Some(ParsedReferenceDefinition {
        raw: get(0),
        left_bracket: get(1),
        label: get(2),
        backlash: get(3),
        right_bracket: get(4),
        left_href_marker: get(5),
        href: get(6),
        right_href_marker: get(7),
        left_title_space: caps
            .get(8)
            .and_then(|g| *g)
            .map(|(s, e)| text[s..e].to_string()),
        title_marker: get(9),
        title: get(10),
        right_title_space: get(11),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refs_normalize_label_basic() {
        assert_eq!(normalize_label("  Foo   BAR "), "foo bar");
    }

    #[test]
    fn refs_normalize_label_special_chars() {
        assert_eq!(normalize_label("ß"), "ss");
        assert_eq!(normalize_label("ẞ"), "ss");
        assert_eq!(normalize_label("É"), "é");
    }

    #[test]
    fn refs_normalize_label_whitespace() {
        assert_eq!(normalize_label("a\tb"), "a b");
        assert_eq!(normalize_label("c\nd"), "c d");
    }

    #[test]
    fn refs_parse_reference_definition() {
        if let Some(res) = parse_reference_definition("[foo]: /url \"title\"") {
            assert_eq!(res.label, "foo");
            assert_eq!(res.href, "/url");
            assert_eq!(res.title, "title");
            assert_eq!(res.left_title_space, Some(" ".to_string()));
        } else {
            panic!("Expected valid reference definition");
        }

        if let Some(res2) = parse_reference_definition("[foo]: /url") {
            assert_eq!(res2.left_title_space, None);
        } else {
            panic!("Expected valid reference definition");
        }
    }

    #[test]
    fn refs_parse_reference_definition_none() {
        assert!(parse_reference_definition("not a definition").is_none());
    }
}
