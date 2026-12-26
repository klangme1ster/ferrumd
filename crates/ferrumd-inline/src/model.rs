// Ported from marktext/marktext@a520bef packages/muya/src/inline/model/types.ts (MIT).

use std::collections::BTreeMap;

use crate::offsets;
use serde::{Deserialize, Serialize};

/// UTF-8 byte offsets of a token in the parsed text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenRange {
    pub start: usize,
    pub end: usize,
}

/// A part of a token that a search has found; kept for the format of upstream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Highlight {
    pub start: usize,
    pub end: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
}

/// The backslashes before the two closing markers of a link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backlash2 {
    pub first: String,
    pub second: String,
}

/// The attributes of an image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageAttrs {
    pub src: String,
    pub title: String,
    pub alt: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, String>,
}

/// The attributes of an image with a link definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AltAttrs {
    pub alt: String,
}

/// A piece of inline Markdown. Together the tokens cover the whole text; the names and fields
/// follow upstream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
#[serde(rename_all_fields = "camelCase")]
pub enum Token {
    #[serde(rename = "header")]
    Header {
        marker: String,
        content: String,
        backlash: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "hr")]
    Hr {
        marker: String,
        content: String,
        backlash: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "code_fence")]
    CodeFence {
        marker: String,
        content: String,
        backlash: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "multiple_math")]
    MultipleMath {
        marker: String,
        content: String,
        backlash: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "reference_definition")]
    ReferenceDefinition {
        left_bracket: String,
        label: String,
        backlash: String,
        right_bracket: String,
        left_href_marker: String,
        href: String,
        right_href_marker: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left_title_space: Option<String>,
        title_marker: String,
        title: String,
        right_title_space: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "text")]
    Text {
        content: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "backlash")]
    Backlash {
        marker: String,
        content: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "strong")]
    Strong {
        marker: String,
        children: Vec<Token>,
        backlash: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "em")]
    Em {
        marker: String,
        children: Vec<Token>,
        backlash: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "inline_code")]
    InlineCode {
        marker: String,
        content: String,
        backlash: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content_range: Option<TokenRange>,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "emoji")]
    Emoji {
        marker: String,
        content: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backlash: Option<String>,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "inline_math")]
    InlineMath {
        marker: String,
        content: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backlash: Option<String>,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "del")]
    Del {
        marker: String,
        children: Vec<Token>,
        backlash: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "mark")]
    Mark {
        marker: String,
        children: Vec<Token>,
        backlash: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "inline_diff")]
    InlineDiff {
        marker: String,
        content: String,
        backlash: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "super_sub_script")]
    SuperSubScript {
        marker: String,
        content: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "footnote_identifier")]
    FootnoteIdentifier {
        marker: String,
        content: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "image")]
    Image {
        marker: String,
        src_and_title: String,
        attrs: ImageAttrs,
        src: String,
        title: String,
        alt: String,
        backlash: Backlash2,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "link")]
    Link {
        marker: String,
        href_and_title: String,
        href: String,
        title: String,
        anchor: String,
        children: Vec<Token>,
        backlash: Backlash2,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "reference_link")]
    ReferenceLink {
        is_full_link: bool,
        anchor: String,
        backlash: Backlash2,
        label: String,
        children: Vec<Token>,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "reference_image")]
    ReferenceImage {
        attrs: AltAttrs,
        is_full_link: bool,
        alt: String,
        backlash: Backlash2,
        label: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "html_escape")]
    HtmlEscape {
        escape_character: String,
        content: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "auto_link_extension")]
    AutoLinkExtension {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        www: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        email: Option<String>,
        link_type: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "auto_link")]
    AutoLink {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        href: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        email: Option<String>,
        is_link: bool,
        marker: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "html_tag")]
    HtmlTag {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        tag: String,
        open_tag: String,
        attrs: BTreeMap<String, Option<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        close_tag: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        children: Option<Vec<Token>>,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "soft_line_break")]
    SoftLineBreak {
        line_break: String,
        is_at_end: bool,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "hard_line_break")]
    HardLineBreak {
        marker: String,
        line_break: String,
        leading_spaces: String,
        is_at_end: bool,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
    #[serde(rename = "tail_header")]
    TailHeader {
        marker: String,
        raw: String,
        range: TokenRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlights: Option<Vec<Highlight>>,
    },
}

impl Token {
    /// The token as it was written.
    pub fn raw(&self) -> &str {
        match self {
            Self::Header { raw, .. }
            | Self::Hr { raw, .. }
            | Self::CodeFence { raw, .. }
            | Self::MultipleMath { raw, .. }
            | Self::ReferenceDefinition { raw, .. }
            | Self::Text { raw, .. }
            | Self::Backlash { raw, .. }
            | Self::Strong { raw, .. }
            | Self::Em { raw, .. }
            | Self::InlineCode { raw, .. }
            | Self::Emoji { raw, .. }
            | Self::InlineMath { raw, .. }
            | Self::Del { raw, .. }
            | Self::Mark { raw, .. }
            | Self::InlineDiff { raw, .. }
            | Self::SuperSubScript { raw, .. }
            | Self::FootnoteIdentifier { raw, .. }
            | Self::Image { raw, .. }
            | Self::Link { raw, .. }
            | Self::ReferenceLink { raw, .. }
            | Self::ReferenceImage { raw, .. }
            | Self::HtmlEscape { raw, .. }
            | Self::AutoLinkExtension { raw, .. }
            | Self::AutoLink { raw, .. }
            | Self::HtmlTag { raw, .. }
            | Self::SoftLineBreak { raw, .. }
            | Self::HardLineBreak { raw, .. }
            | Self::TailHeader { raw, .. } => raw,
        }
    }

    /// Where the token is in the text.
    pub fn range(&self) -> TokenRange {
        match self {
            Self::Header { range, .. }
            | Self::Hr { range, .. }
            | Self::CodeFence { range, .. }
            | Self::MultipleMath { range, .. }
            | Self::ReferenceDefinition { range, .. }
            | Self::Text { range, .. }
            | Self::Backlash { range, .. }
            | Self::Strong { range, .. }
            | Self::Em { range, .. }
            | Self::InlineCode { range, .. }
            | Self::Emoji { range, .. }
            | Self::InlineMath { range, .. }
            | Self::Del { range, .. }
            | Self::Mark { range, .. }
            | Self::InlineDiff { range, .. }
            | Self::SuperSubScript { range, .. }
            | Self::FootnoteIdentifier { range, .. }
            | Self::Image { range, .. }
            | Self::Link { range, .. }
            | Self::ReferenceLink { range, .. }
            | Self::ReferenceImage { range, .. }
            | Self::HtmlEscape { range, .. }
            | Self::AutoLinkExtension { range, .. }
            | Self::AutoLink { range, .. }
            | Self::HtmlTag { range, .. }
            | Self::SoftLineBreak { range, .. }
            | Self::HardLineBreak { range, .. }
            | Self::TailHeader { range, .. } => *range,
        }
    }

    /// Where the token is in the text, to change it.
    pub fn range_mut(&mut self) -> &mut TokenRange {
        match self {
            Self::Header { range, .. }
            | Self::Hr { range, .. }
            | Self::CodeFence { range, .. }
            | Self::MultipleMath { range, .. }
            | Self::ReferenceDefinition { range, .. }
            | Self::Text { range, .. }
            | Self::Backlash { range, .. }
            | Self::Strong { range, .. }
            | Self::Em { range, .. }
            | Self::InlineCode { range, .. }
            | Self::Emoji { range, .. }
            | Self::InlineMath { range, .. }
            | Self::Del { range, .. }
            | Self::Mark { range, .. }
            | Self::InlineDiff { range, .. }
            | Self::SuperSubScript { range, .. }
            | Self::FootnoteIdentifier { range, .. }
            | Self::Image { range, .. }
            | Self::Link { range, .. }
            | Self::ReferenceLink { range, .. }
            | Self::ReferenceImage { range, .. }
            | Self::HtmlEscape { range, .. }
            | Self::AutoLinkExtension { range, .. }
            | Self::AutoLink { range, .. }
            | Self::HtmlTag { range, .. }
            | Self::SoftLineBreak { range, .. }
            | Self::HardLineBreak { range, .. }
            | Self::TailHeader { range, .. } => range,
        }
    }

    /// The tokens inside this one, for those that can have any.
    pub fn children(&self) -> Option<&[Token]> {
        match self {
            Self::Strong { children, .. }
            | Self::Em { children, .. }
            | Self::Del { children, .. }
            | Self::Mark { children, .. }
            | Self::Link { children, .. }
            | Self::ReferenceLink { children, .. } => Some(children),
            Self::HtmlTag {
                children: Some(c), ..
            } => Some(c),
            _ => None,
        }
    }

    /// The tokens inside this one, to change them.
    pub fn children_mut(&mut self) -> Option<&mut Vec<Token>> {
        match self {
            Self::Strong { children, .. }
            | Self::Em { children, .. }
            | Self::Del { children, .. }
            | Self::Mark { children, .. }
            | Self::Link { children, .. }
            | Self::ReferenceLink { children, .. } => Some(children),
            Self::HtmlTag {
                children: Some(c), ..
            } => Some(c),
            _ => None,
        }
    }

    /// Reads a token of the reference files, whose offsets count UTF-16 units.
    pub fn from_golden_json(value: &serde_json::Value, text: &str) -> Result<Token, String> {
        let mut token: Token = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        convert_ranges_in_token(&mut token, text)?;
        Ok(token)
    }

    /// Writes a token in the format of the reference files.
    pub fn to_golden_json(&self, text: &str) -> serde_json::Value {
        let val = match serde_json::to_value(self) {
            Ok(v) => v,
            Err(_) => return serde_json::json!({}),
        };
        let mut res = val.as_object().cloned().unwrap_or_default();

        let r8 = self.range();
        let r16 = offsets::range8_to_range16(text, r8.start..r8.end).unwrap_or(r8.start..r8.end);

        res.insert(
            "range".into(),
            serde_json::json!({ "start": r16.start, "end": r16.end }),
        );
        res.insert(
            "range16".into(),
            serde_json::json!({ "start": r16.start, "end": r16.end }),
        );

        match self {
            Self::Strong { children, .. }
            | Self::Em { children, .. }
            | Self::Del { children, .. }
            | Self::Mark { children, .. }
            | Self::Link { children, .. }
            | Self::ReferenceLink { children, .. } => {
                let mut json_children = Vec::new();
                for child in children {
                    json_children.push(child.to_golden_json(text));
                }
                res.insert("children".into(), serde_json::Value::Array(json_children));
            }
            Self::HtmlTag {
                children: Some(children),
                ..
            } => {
                let mut json_children = Vec::new();
                for child in children {
                    json_children.push(child.to_golden_json(text));
                }
                res.insert("children".into(), serde_json::Value::Array(json_children));
            }
            _ => {}
        }

        if let Token::InlineCode {
            content_range: Some(cr),
            ..
        } = self
        {
            let cr16 =
                offsets::range8_to_range16(text, cr.start..cr.end).unwrap_or(cr.start..cr.end);
            res.insert(
                "contentRange".into(),
                serde_json::json!({ "start": cr16.start, "end": cr16.end }),
            );
        }

        serde_json::Value::Object(res)
    }
}

/// Converts all offsets of a token from UTF-16 units to bytes.
fn convert_ranges_in_token(token: &mut Token, text: &str) -> Result<(), String> {
    let r = token.range();
    let utf8_range = offsets::range16_to_range8(text, r.start..r.end).map_err(|e| e.to_string())?;
    *token.range_mut() = TokenRange {
        start: utf8_range.start,
        end: utf8_range.end,
    };

    if let Some(children) = token.children_mut() {
        for child in children.iter_mut() {
            convert_ranges_in_token(child, text)?;
        }
    }

    if let Token::InlineCode {
        content_range: Some(cr),
        ..
    } = token
    {
        let utf8_cr =
            offsets::range16_to_range8(text, cr.start..cr.end).map_err(|e| e.to_string())?;
        *cr = TokenRange {
            start: utf8_cr.start,
            end: utf8_cr.end,
        };
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_text_token_roundtrip() {
        let text = "é😀x";
        let json = serde_json::json!({
            "type": "text",
            "content": "x",
            "raw": "x",
            "range": { "start": 3, "end": 4 },
            "range16": { "start": 3, "end": 4 }
        });
        let token = Token::from_golden_json(&json, text).expect("parse");
        assert_eq!(token.range(), TokenRange { start: 6, end: 7 });
        let out = token.to_golden_json(text);
        assert_eq!(out, json);
    }

    #[test]
    fn model_strong_with_child() {
        let text = "**b**";
        let json = serde_json::json!({
            "type": "strong",
            "marker": "**",
            "children": [{
                "type": "text",
                "content": "b",
                "raw": "b",
                "range": { "start": 2, "end": 3 },
                "range16": { "start": 2, "end": 3 }
            }],
            "backlash": "**",
            "raw": "**b**",
            "range": { "start": 0, "end": 5 },
            "range16": { "start": 0, "end": 5 }
        });
        let token = Token::from_golden_json(&json, text).expect("parse");
        assert_eq!(token.children().map(<[Token]>::len), Some(1));
        let out = token.to_golden_json(text);
        assert_eq!(out, json);
    }

    #[test]
    fn model_html_tag_null_attrs() {
        let json = serde_json::json!({
            "type": "html_tag",
            "tag": "a",
            "openTag": "<a",
            "attrs": {"href": null},
            "raw": "<a>",
            "range": { "start": 0, "end": 3 },
            "range16": { "start": 0, "end": 3 }
        });
        let token = Token::from_golden_json(&json, "<a>").expect("parse");
        if let Token::HtmlTag { attrs: a, .. } = &token {
            assert_eq!(a.get("href"), Some(&None));
        } else {
            panic!("Expected HtmlTag");
        }
        let out = token.to_golden_json("<a>");
        if let Some(obj) = out.as_object()
            && let Some(attrs_val) = obj.get("attrs")
        {
            assert_eq!(attrs_val.get("href"), Some(&serde_json::Value::Null));
        }
    }

    #[test]
    fn model_optional_fields_absent() {
        let json = serde_json::json!({
            "type": "text",
            "content": "a",
            "raw": "a",
            "range": { "start": 0, "end": 1 }
        });
        let token = Token::from_golden_json(&json, "a").expect("parse");
        let out = token.to_golden_json("a");
        let Some(obj) = out.as_object() else {
            panic!("Expected object")
        };
        assert!(obj.get("highlights").is_none());
    }
}
