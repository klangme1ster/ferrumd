// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/rawHtml.ts (MIT).

use crate::scan::match_at::match_at;
use std::collections::{HashMap, HashSet};

/// Elements that have no closing tag.
pub const VOID_HTML_TAGS: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "command", "embed", "frame", "hr", "image",
    "img", "input", "isindex", "keygen", "link", "menuitem", "meta", "nextid", "param", "source",
    "track", "wbr",
]; // Note: list written from memory, must be checked against html-tags package

/// The kinds of raw HTML in CommonMark.
#[derive(Debug, Clone, PartialEq)]
pub enum HtmlKind {
    Tag,
    ClosingTag,
    Comment,
    ProcessingInstruction,
    Declaration,
    Cdata,
}

impl HtmlKind {
    /// The name upstream uses.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Tag => "tag",
            Self::ClosingTag => "closing-tag",
            Self::Comment => "comment",
            Self::ProcessingInstruction => "processing-instruction",
            Self::Declaration => "declaration",
            Self::Cdata => "cdata",
        }
    }
}

/// A tag, with its content if there is a closing one.
pub struct HtmlMatch {
    pub raw: String,
    pub tag: String,
    pub kind: HtmlKind,
    pub open_tag: String,
    pub close_tag: Option<String>,
    pub content: Option<String>,
}

/// Where a closing tag is.
#[derive(Debug, Clone, Copy)]
struct HtmlClose {
    start: usize,
    end: usize,
}

/// The name of an opening or closing tag in lower case.
fn tag_name(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'<' {
        return None;
    }
    let start = if bytes[1] == b'/' { 2 } else { 1 };
    if start >= bytes.len() {
        return None;
    }
    if !bytes[start].is_ascii_alphabetic() {
        return None;
    }
    let mut i = start;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') {
        i += 1;
    }
    if i == start {
        return None;
    }
    Some(raw[start..i].to_lowercase())
}

/// Finds tags and their partners.
pub struct HtmlTagScanner<'a> {
    _source: &'a str,
    _protected_end: Box<dyn Fn(usize) -> usize + 'a>,
    _closers: HashMap<usize, HtmlClose>,
    _indexed_openers: HashSet<usize>,
}

impl<'a> HtmlTagScanner<'a> {
    /// `protected_end` gives the end of elements whose tags do not count.
    pub fn new(source: &'a str, protected_end: Box<dyn Fn(usize) -> usize + 'a>) -> Self {
        Self {
            _source: source,
            _protected_end: protected_end,
            _closers: HashMap::new(),
            _indexed_openers: HashSet::new(),
        }
    }

    /// The tag at `index`; a partner beyond `end` does not count.
    pub fn read(&mut self, index: usize, end: usize) -> Option<HtmlMatch> {
        let m = match_at(&crate::rules::RAW_HTML_TOKEN, self._source, index)?;
        let raw_len = m.len()?;
        if index + raw_len > end {
            return None;
        }
        let open_tag = m.group(0, self._source)?.to_string();
        let name = tag_name(&open_tag);
        match name {
            Some(name) => {
                let kind = if open_tag.starts_with("</") {
                    HtmlKind::ClosingTag
                } else {
                    HtmlKind::Tag
                };
                let mut close: Option<HtmlClose> = None;
                if kind == HtmlKind::Tag
                    && !VOID_HTML_TAGS.contains(&name.as_str())
                    && !open_tag.ends_with("/>")
                {
                    if !self._indexed_openers.contains(&index) {
                        self.index_closers(index, end);
                    }
                    close = self._closers.get(&index).cloned();
                    if let Some(c) = &close
                        && c.end > end
                    {
                        close = None;
                    }
                }
                let raw_str = if let Some(c) = &close {
                    self._source[index..c.end].to_string()
                } else {
                    open_tag.clone()
                };
                let close_tag_str = close
                    .as_ref()
                    .map(|c| self._source[c.start..c.end].to_string());
                let content_str = close
                    .as_ref()
                    .map(|c| self._source[index + open_tag.len()..c.start].to_string());

                Some(HtmlMatch {
                    raw: raw_str,
                    tag: name,
                    kind,
                    open_tag,
                    close_tag: close_tag_str,
                    content: content_str,
                })
            }
            None => {
                let kind = if open_tag.starts_with("<!--") {
                    HtmlKind::Comment
                } else if open_tag.starts_with("<?") {
                    HtmlKind::ProcessingInstruction
                } else if open_tag.starts_with("<![CDATA[") {
                    HtmlKind::Cdata
                } else {
                    HtmlKind::Declaration
                };
                Some(HtmlMatch {
                    raw: open_tag.clone(),
                    tag: "<!---->".to_string(),
                    kind,
                    open_tag,
                    close_tag: None,
                    content: None,
                })
            }
        }
    }

    /// Pairs all tags from `index` on in one pass.
    fn index_closers(&mut self, mut index: usize, end: usize) {
        let mut openers: HashMap<String, Vec<usize>> = HashMap::new();
        let src = self._source;
        while index < end {
            let protected_end = (self._protected_end)(index);
            if protected_end > index {
                index = protected_end;
                continue;
            }
            let m = if src.as_bytes().get(index) == Some(&b'<') {
                match_at(&crate::rules::RAW_HTML_TOKEN, src, index)
            } else {
                None
            };
            let m_len = m.as_ref().and_then(|m| m.len());
            if m.is_none() || m_len.is_none_or(|l| index + l > end) {
                index += 1;
                continue;
            }
            let raw = match m {
                Some(m) => match m.group(0, src) {
                    Some(g) => g,
                    None => continue,
                },
                None => continue,
            };
            let name = tag_name(raw);
            if let Some(name) = name
                && !VOID_HTML_TAGS.contains(&name.as_str())
            {
                let stack = openers.entry(name).or_default();
                if raw.starts_with("</") {
                    if let Some(opener) = stack.pop() {
                        self._closers.insert(
                            opener,
                            HtmlClose {
                                start: index,
                                end: index + raw.len(),
                            },
                        );
                    }
                } else if !raw.ends_with("/>") {
                    self._indexed_openers.insert(index);
                    stack.push(index);
                }
            }
            index += raw.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_name_basic() {
        assert_eq!(tag_name("<a>"), Some("a".to_string()));
        assert_eq!(tag_name("</DIV>"), Some("div".to_string()));
        assert_eq!(tag_name("<br/>"), Some("br".to_string()));
        assert_eq!(tag_name("<foo-bar>"), Some("foo-bar".to_string()));
        assert_eq!(tag_name("<123>"), None);
        assert_eq!(tag_name("< >"), None);
    }

    #[test]
    fn raw_html_invalid_syntax_returns_none() {
        let mut scanner = HtmlTagScanner::new("", Box::new(|_| 0));
        let sources = vec!["< a>", r#"<a h*#ref="hi">"#, "<bar/ >", "<a\n\nhref=\"x\">"];
        for src in sources {
            assert!(
                scanner.read(0, src.len()).is_none(),
                "Expected None for: {}",
                src
            );
        }
    }

    #[test]
    fn raw_html_kinds() {
        let cases = [
            ("</a>", HtmlKind::ClosingTag),
            ("<!-->", HtmlKind::Comment),
            ("<!--->", HtmlKind::Comment),
            ("<?php echo $a; ?>", HtmlKind::ProcessingInstruction),
            ("<!ELEMENT br EMPTY>", HtmlKind::Declaration),
            ("<![CDATA[>&<]]>", HtmlKind::Cdata),
        ];
        for (src, kind) in cases {
            let mut scanner = HtmlTagScanner::new(src, Box::new(|_| 0));
            let Some(m) = scanner.read(0, src.len()) else {
                panic!("{src:?} should match");
            };
            assert_eq!(m.kind, kind, "{src:?}");
            assert_eq!(m.raw, src);
        }
    }

    #[test]
    fn raw_html_paired_tag() {
        let mut scanner = HtmlTagScanner::new("<b>x</b>", Box::new(|_| 0));
        let m = scanner.read(0, 8).expect("paired tag should match");
        assert_eq!(m.kind, HtmlKind::Tag);
        assert_eq!(m.tag, "b");
        assert_eq!(m.close_tag, Some("</b>".to_string()));
        assert_eq!(m.content, Some("x".to_string()));
    }

    #[test]
    fn raw_html_void_tag_no_closer() {
        let mut scanner = HtmlTagScanner::new("<br>", Box::new(|_| 0));
        let m = scanner.read(0, 4).expect("void tag should match");
        assert_eq!(m.kind, HtmlKind::Tag);
        assert_eq!(m.tag, "br");
        assert!(m.close_tag.is_none());
    }
}
