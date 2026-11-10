// Ported from marktext/marktext@a520bef packages/muya/src/state/referenceDefinitions.ts (MIT).
use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

use tbd_model::State;

use crate::markdown_escape::decode_markdown_string;
use crate::rules::REFERENCE_DEFINITION;

static CASE_FOLDING: LazyLock<HashMap<char, String>> = LazyLock::new(|| {
    let json_str = include_str!("../data/case_folding.json");
    let parsed: serde_json::Value = match serde_json::from_str(json_str) {
        Ok(v) => v,
        Err(_) => return HashMap::new(),
    };
    let mappings = match parsed.get("mappings").and_then(|v| v.as_object()) {
        Some(m) => m,
        None => return HashMap::new(),
    };
    let mut map = HashMap::new();
    for (k, v) in mappings {
        if let Some(s) = v.as_str()
            && let Some(key_char) = k.chars().next()
        {
            map.insert(key_char, s.to_string());
        }
    }
    map
});

static COLLAPSE_WHITESPACE_RE: LazyLock<Regex> = LazyLock::new(|| {
    match RegexBuilder::new(r"[\t\n\r\f\p{Zs}]+")
        .unicode(true)
        .build()
    {
        Ok(r) => r,
        Err(e) => panic!("Failed to compile collapse whitespace regex: {}", e),
    }
});

static TRIM_SPACES_RE: LazyLock<Regex> =
    LazyLock::new(|| match RegexBuilder::new(r"^ | $").build() {
        Ok(r) => r,
        Err(e) => panic!("Failed to compile trim spaces regex: {}", e),
    });

pub fn normalize_label(label: &str) -> String {
    let collapsed = COLLAPSE_WHITESPACE_RE.replace_all(label, " ");
    let trimmed = TRIM_SPACES_RE.replace_all(&collapsed, "");
    let mut result = String::with_capacity(trimmed.len());
    for c in trimmed.chars() {
        if let Some(mapped) = CASE_FOLDING.get(&c) {
            result.push_str(mapped);
        } else {
            for ch in c.to_lowercase() {
                result.push(ch);
            }
        }
    }
    result
}

pub type Labels = HashMap<String, ReferenceDefinitionData>;

#[derive(Debug, Clone)]
pub struct ReferenceDefinitionData {
    pub href: String,
    pub title: String,
}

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

pub fn get_reference_definition(text: &str) -> Option<(String, ReferenceDefinitionData)> {
    let parsed = parse_reference_definition(text)?;
    let label = normalize_label(&format!("{}{}", parsed.label, parsed.backlash));
    Some((
        label,
        ReferenceDefinitionData {
            href: decode_markdown_string(&parsed.href),
            title: decode_markdown_string(&parsed.title),
        },
    ))
}

pub fn collect_labels(states: &[State]) -> Labels {
    let mut labels = Labels::new();
    let mut stack = vec![states.iter()];

    while let Some(iter) = stack.last_mut() {
        if let Some(state) = iter.next() {
            if state.is_leaf() {
                if let State::Paragraph(p) = state
                    && let Some((label, data)) = get_reference_definition(&p.text)
                {
                    labels.entry(label).or_insert(data);
                }
            } else if let Some(children) = state.children() {
                stack.push(children.iter());
            }
        } else {
            stack.pop();
        }
    }
    labels
}

pub struct ReferenceDefinitionIndex {
    revision: Option<u64>,
    labels: Labels,
}

impl ReferenceDefinitionIndex {
    pub fn new() -> Self {
        Self {
            revision: None,
            labels: Labels::new(),
        }
    }

    pub fn collect(&mut self, states: &[State], revision: u64) -> &Labels {
        if self.revision == Some(revision) {
            return &self.labels;
        }
        self.labels = collect_labels(states);
        self.revision = Some(revision);
        &self.labels
    }
}

impl Default for ReferenceDefinitionIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tbd_model::state::{BlockQuoteState, ParagraphState};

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

    #[test]
    fn refs_collect_labels_first_wins() {
        let states = vec![
            State::Paragraph(ParagraphState {
                text: "[a]: /url1".to_string(),
            }),
            State::Paragraph(ParagraphState {
                text: "[a]: /url2".to_string(),
            }),
        ];
        let labels = collect_labels(&states);
        if let Some(data) = labels.get("a") {
            assert_eq!(data.href, "/url1");
        } else {
            panic!("Expected label 'a' in collected labels");
        }
    }

    #[test]
    fn refs_collect_labels_nested() {
        let states = vec![State::BlockQuote(BlockQuoteState {
            meta: None,
            children: vec![State::Paragraph(ParagraphState {
                text: "[a]: /nested".to_string(),
            })],
        })];
        let labels = collect_labels(&states);
        if let Some(data) = labels.get("a") {
            assert_eq!(data.href, "/nested");
        } else {
            panic!("Expected label 'a' in collected labels");
        }
    }

    #[test]
    fn refs_index_cache() {
        let mut idx = ReferenceDefinitionIndex::new();
        let states1 = vec![State::Paragraph(ParagraphState {
            text: "[x]: /url".to_string(),
        })];
        let labels1 = idx.collect(&states1, 1).clone();

        let states2 = vec![State::Paragraph(ParagraphState {
            text: "[y]: /other".to_string(),
        })];
        let labels2 = idx.collect(&states2, 1);
        // Same revision: the cached labels are returned, the new states are ignored.
        assert_eq!(labels1.len(), labels2.len());
        assert!(labels2.contains_key("x"));
        assert!(!labels2.contains_key("y"));
    }
}
