use std::collections::{BTreeMap, HashSet};

use crate::markdown_escape::decode_character_reference;

/// Attributes that are kept; all others are dropped, among them all event handlers.
pub const WHITELIST_ATTRIBUTES: &[&str] = &[
    "align",
    "alt",
    "checked",
    "class",
    "color",
    "dir",
    "disabled",
    "for",
    "height",
    "hidden",
    "href",
    "id",
    "lang",
    "lazyload",
    "rel",
    "spellcheck",
    "src",
    "srcset",
    "start",
    "style",
    "target",
    "title",
    "type",
    "value",
    "width",
    "data-align",
];

/// A plain number, or nothing.
fn valid_width_and_height(value: &str) -> String {
    if !value.chars().all(|c| c.is_ascii_digit()) {
        return String::new();
    }
    match value.parse::<u32>() {
        Ok(num) => num.to_string(),
        Err(_) => String::new(),
    }
}

/// Resolves character references in a value.
pub fn decode_html_attribute(value: &str) -> String {
    // Decodes &#N;, &#xH;, and named &name; (WITH semicolon) references via
    // crate::markdown_escape::decode_character_reference, leaving everything else untouched.
    // Legacy semicolon-less named references are not decoded (known deviation).
    let mut out = String::new();
    let bytes = value.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'#' {
                let hex = i + 2 < bytes.len() && (bytes[i + 2] == b'x' || bytes[i + 2] == b'X');
                let start = if hex { i + 3 } else { i + 2 };
                let mut end = start;
                while end < bytes.len()
                    && (bytes[end].is_ascii_digit() || (hex && bytes[end].is_ascii_hexdigit()))
                {
                    end += 1;
                }
                if end < bytes.len() && bytes[end] == b';' {
                    let ref_str = &value[i..=end];
                    out.push_str(&decode_character_reference(ref_str));
                    i = end + 1;
                    continue;
                }
            } else {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != b';' && !bytes[end].is_ascii_whitespace() {
                    end += 1;
                }
                if end < bytes.len() && bytes[end] == b';' {
                    let ref_str = &value[i..=end];
                    out.push_str(&decode_character_reference(ref_str));
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// The permitted attributes of a tag.
pub fn get_attributes(html: &str) -> BTreeMap<String, String> {
    if !html.starts_with('<') {
        return BTreeMap::new();
    }

    let mut attrs = BTreeMap::new();
    let bytes = html.as_bytes();

    // Determine tag name to set defaults for <img>
    let mut i = 1;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') {
        i += 1;
    }
    let tag_name = &html[1..i].to_lowercase();
    if tag_name == "img" {
        attrs.insert("title".to_string(), String::new());
        attrs.insert("src".to_string(), String::new());
        attrs.insert("alt".to_string(), String::new());
    }

    let mut seen = HashSet::new();

    // Scan for attributes
    while i < bytes.len() {
        // Skip whitespace [ \t\r\n]+
        let ws_start = i;
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        }
        if i == ws_start {
            break;
        }

        // Read NAME: [A-Za-z_:][A-Za-z0-9_.:-]*
        let name_start = i;
        if i >= bytes.len() || !(bytes[i].is_ascii_alphabetic() || bytes[i] == b':') {
            break;
        }
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b'.' | b':' | b'-'))
        {
            i += 1;
        }
        let name = &html[name_start..i];
        let name_lower = name.to_lowercase();

        // Skip whitespace around '='
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        }

        if i < bytes.len() && bytes[i] == b'=' {
            i += 1; // skip '='
            while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }

            let raw_value: &str;
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let value_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                raw_value = &html[value_start..i];
                if i < bytes.len() {
                    i += 1; // skip closing quote
                }
            } else {
                let value_start = i;
                while i < bytes.len()
                    && !matches!(
                        bytes[i],
                        b' ' | b'\t' | b'\r' | b'\n' | b'"' | b'\'' | b'=' | b'<' | b'>' | b'`'
                    )
                {
                    i += 1;
                }
                raw_value = &html[value_start..i];
            }
            if WHITELIST_ATTRIBUTES.contains(&name_lower.as_str())
                && seen.insert(name_lower.clone())
            {
                let decoded = decode_html_attribute(raw_value);
                let value = if name_lower == "width" || name_lower == "height" {
                    valid_width_and_height(&decoded)
                } else {
                    decoded
                };
                attrs.insert(name_lower, value);
            }
        } else {
            // Attribute without value
            if WHITELIST_ATTRIBUTES.contains(&name_lower.as_str())
                && seen.insert(name_lower.clone())
            {
                attrs.insert(name_lower, String::new());
            }
        }
    }

    attrs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_attributes_basic_img() {
        let attrs = get_attributes(r#"<img src="a.png" alt='x' title=t>"#);
        assert_eq!(attrs.get("src"), Some(&"a.png".to_string()));
        assert_eq!(attrs.get("alt"), Some(&"x".to_string()));
        assert_eq!(attrs.get("title"), Some(&"t".to_string()));
    }

    #[test]
    fn html_attributes_unknown_ignored() {
        let attrs = get_attributes(r#"<div unknown="val">"#);
        assert!(!attrs.contains_key("unknown"));
    }

    #[test]
    fn html_attributes_duplicate_class_first_wins() {
        let attrs = get_attributes(r#"<div class="first" class="second">"#);
        assert_eq!(attrs.get("class"), Some(&"first".to_string()));
    }

    #[test]
    fn html_attributes_width_valid() {
        let attrs = get_attributes(r#"<img width="012">"#);
        assert_eq!(attrs.get("width"), Some(&"12".to_string()));
    }

    #[test]
    fn html_attributes_width_invalid() {
        let attrs1 = get_attributes(r#"<img width="-1">"#);
        // Upstream stores an empty string for an invalid width/height (validWidthAndHeight).
        assert_eq!(attrs1.get("width"), Some(&String::new()));
        let attrs2 = get_attributes(r#"<img width="1px">"#);
        assert_eq!(attrs2.get("width"), Some(&String::new()));
    }

    #[test]
    fn html_attributes_html_decode() {
        let attrs = get_attributes(r#"<a href="&quot;x&amp;y">"#);
        assert_eq!(attrs.get("href"), Some(&r#""x&y"#.to_string()));
    }

    #[test]
    fn html_attributes_uppercase_tag() {
        let attrs = get_attributes(r#"<TD TITLE="a" width="012">"#);
        assert_eq!(attrs.get("title"), Some(&"a".to_string()));
        assert_eq!(attrs.get("width"), Some(&"12".to_string()));
    }

    #[test]
    fn html_attributes_img_defaults() {
        let attrs = get_attributes(r#"<img>"#);
        assert_eq!(attrs.get("title"), Some(&"".to_string()));
        assert_eq!(attrs.get("src"), Some(&"".to_string()));
        assert_eq!(attrs.get("alt"), Some(&"".to_string()));
    }

    #[test]
    fn html_attributes_no_attrs() {
        let attrs = get_attributes(r#"<b>"#);
        assert!(attrs.is_empty());
    }
}
