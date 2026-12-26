// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/brackets.ts (MIT).
use std::cell::OnceCell;
use std::collections::HashMap;

use crate::features::InlineFeatures;
use crate::markdown_escape::is_punctuation_escape;
use crate::refs::{Labels, normalize_label};
use crate::rules;
use crate::scan::atomic_extension::atomic_extension_length;
use crate::scan::code_span::{CodeSpanReader, CodeSpanScanner};
use crate::scan::link_destination::{LinkTail, parse_src_and_title};
use crate::scan::match_at::match_at;

/// What a pair of brackets is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BracketKind {
    Image,
    Link,
    ReferenceImage,
    ReferenceLink,
}

/// The destination: written out, or the label of a definition.
#[derive(Debug, Clone)]
pub enum BracketDetail {
    Inline {
        src_and_title: String,
        tail: LinkTail,
    },
    Reference {
        label: String,
        /// The label stands in brackets of its own, as in `[text][label]`.
        is_full_link: bool,
    },
}

/// A complete link or image.
#[derive(Debug, Clone)]
pub struct BracketMatch {
    pub kind: BracketKind,
    pub raw: String,
    pub description: String,
    pub alt: String,
    /// Backslashes before the closing bracket of the text.
    pub backlash_first: String,
    /// Backslashes before the end of the destination or label.
    pub backlash_second: String,
    pub detail: BracketDetail,
}

/// A `[` or `![` that waits for its `]`.
#[derive(Debug)]
struct Opener {
    /// Position of the first character, the `!` of an image.
    index: usize,
    /// Position of the text.
    start: usize,
    image: bool,
    /// False if a link inside it was found.
    active: bool,
}

/// The end of something whose brackets do not count, such as a code span.
#[derive(Debug, Clone)]
struct ProtectedEnd {
    end: usize,
    /// It is a tag, whose content counts again.
    html: bool,
}

/// Splits off the backslashes at the end.
fn split_backslashes(s: &str) -> (&str, &str) {
    let bytes = s.as_bytes();
    let mut i = bytes.len();
    while i > 0 && bytes[i - 1] == b'\\' {
        i -= 1;
    }
    (&s[..i], &s[i..])
}

/// Byte length of the longest prefix matching `(?:\\.|[^\[\]\\])*` (JS `.` excludes line terminators).
fn label_len(s: &str) -> usize {
    let mut chars = s.char_indices().peekable();
    let mut end = 0;
    while let Some((i, c)) = chars.next() {
        match c {
            '[' | ']' => break,
            '\\' => match chars.peek() {
                Some(&(_, n)) if !matches!(n, '\n' | '\r' | '\u{2028}' | '\u{2029}') => {
                    chars.next();
                    end = i + 1 + n.len_utf8();
                }
                _ => break,
            },
            _ => end = i + c.len_utf8(),
        }
    }
    end
}

/// Reads what follows the `]` at `end`; `None` if the brackets are only text.
fn read_tail(source: &str, opener: &Opener, end: usize, labels: &Labels) -> Option<BracketMatch> {
    let next_byte = source.as_bytes().get(end + 1);
    if next_byte != Some(&b'(') && labels.is_empty() {
        return None;
    }

    let description = &source[opener.start..end];
    let (alt, backlash_first) = split_backslashes(description);

    if next_byte == Some(&b'(') {
        let rest = &source[end + 2..];
        if let Some(tail) = parse_src_and_title(rest)
            && rest.as_bytes().get(tail.length) == Some(&b')')
        {
            let src_and_title_slice = &rest[..tail.length];
            let (src_and_title, backlash_second) = split_backslashes(src_and_title_slice);
            let raw_len = end + 3 + tail.length;
            return Some(BracketMatch {
                kind: if opener.image {
                    BracketKind::Image
                } else {
                    BracketKind::Link
                },
                raw: source[opener.index..raw_len].to_string(),
                description: description.to_string(),
                alt: alt.to_string(),
                backlash_first: backlash_first.to_string(),
                backlash_second: backlash_second.to_string(),
                detail: BracketDetail::Inline {
                    src_and_title: src_and_title.to_string(),
                    tail,
                },
            });
        }
    }

    let rest = &source[end + 1..];
    let reference_label = rest.strip_prefix('[').and_then(|inner| {
        let n = label_len(inner);
        inner[n..].starts_with(']').then(|| &inner[..n])
    });
    let label = reference_label.unwrap_or(description);

    let units = label.encode_utf16().count();
    if !(1..=999).contains(&units)
        || label_len(label) != label.len()
        || !labels.contains_key(&normalize_label(label))
    {
        return None;
    }

    let raw_len = end + 1 + reference_label.map_or(0, |l| l.len() + 2);
    Some(BracketMatch {
        kind: if opener.image {
            BracketKind::ReferenceImage
        } else {
            BracketKind::ReferenceLink
        },
        raw: source[opener.index..raw_len].to_string(),
        description: description.to_string(),
        alt: alt.to_string(),
        backlash_first: backlash_first.to_string(),
        backlash_second: String::new(),
        detail: BracketDetail::Reference {
            label: label.to_string(),
            is_full_link: reference_label.is_some(),
        },
    })
}

/// Finds links and images once for the whole source.
pub struct BracketScanner<'s> {
    /// Links and images by their absolute start.
    matches: HashMap<usize, BracketMatch>,
    /// Absolute position of each closing bracket and the end of its link.
    tails: HashMap<usize, usize>,
    source: &'s str,
    /// Built once; scanning for backticks again at every position would take ages.
    code_spans: OnceCell<CodeSpanScanner<'s>>,
    features: InlineFeatures,
    offset: usize,
}

impl<'s> BracketScanner<'s> {
    /// Scans the whole source. `offset` is its position in the block.
    pub fn new(
        source: &'s str,
        labels: &Labels,
        code_spans: &dyn CodeSpanReader,
        features: &InlineFeatures,
        offset: usize,
    ) -> Self {
        let mut scanner = BracketScanner {
            matches: HashMap::new(),
            tails: HashMap::new(),
            source,
            code_spans: OnceCell::new(),
            features: features.clone(),
            offset,
        };

        let mut openers: Vec<Opener> = Vec::new();
        let len = scanner.source.len();
        let mut i = 0;
        while i < len {
            let prot = read_protected_local(scanner.source, i, code_spans, features, offset);
            if prot.end > i {
                i = prot.end;
                continue;
            }
            let bytes = scanner.source.as_bytes();
            let char_byte = bytes[i];
            if char_byte == b'[' || (char_byte == b'!' && bytes.get(i + 1) == Some(&b'[')) {
                let image = char_byte == b'!';
                openers.push(Opener {
                    index: i,
                    start: i + if image { 2 } else { 1 },
                    image,
                    active: true,
                });
                if image {
                    i += 1;
                }
            } else if char_byte == b']' {
                let opener = openers.pop();
                if let Some(opener) = opener.filter(|o| o.active)
                    && let Some(m) = read_tail(scanner.source, &opener, i, labels)
                {
                    let raw_len = m.raw.len();
                    scanner.matches.insert(opener.index + offset, m);
                    scanner
                        .tails
                        .insert(i + offset, opener.index + raw_len + offset);
                    i = opener.index + raw_len - 1;
                    if !opener.image {
                        Self::deactivate_links(&mut openers);
                    }
                }
            }
            i += 1;
        }
        scanner
    }

    /// A scanner with the default features.
    pub fn with_defaults(source: &'s str, labels: &Labels) -> Self {
        let code_spans = CodeSpanScanner::new(source);
        BracketScanner::new(source, labels, &code_spans, &InlineFeatures::default(), 0)
    }

    /// The link or image that starts at `index` and does not go beyond `end`.
    pub fn read(&self, index: usize, end: usize) -> Option<&BracketMatch> {
        let match_ = self.matches.get(&index)?;
        if index + match_.raw.len() <= end {
            Some(match_)
        } else {
            None
        }
    }

    /// The end of the link, code span or similar at `index`, or `index` itself.
    pub fn protected_end(&self, index: usize) -> usize {
        if let Some(bracket) = self.matches.get(&index) {
            return index + bracket.raw.len();
        }
        if let Some(&tail) = self.tails.get(&index) {
            return tail;
        }
        let prot = self.read_protected(index);
        if prot.html { index } else { prot.end }
    }

    /// A link cannot contain another one: openers around a finished link no longer count.
    fn deactivate_links(openers: &mut [Opener]) {
        for opener in openers.iter_mut().rev() {
            if !opener.active {
                break;
            }
            if !opener.image {
                opener.active = false;
            }
        }
    }

    /// See `read_protected_local`; `index` is a position in the block.
    fn read_protected(&self, index: usize) -> ProtectedEnd {
        let local = index.saturating_sub(self.offset);
        let code_spans = self
            .code_spans
            .get_or_init(|| CodeSpanScanner::new(self.source));
        let m = read_protected_local(self.source, local, code_spans, &self.features, self.offset);
        ProtectedEnd {
            end: m.end + self.offset,
            html: m.html,
        }
    }
}

/// Finds an element at `local` that takes precedence over brackets.
fn read_protected_local(
    source: &str,
    local: usize,
    code_spans: &dyn CodeSpanReader,
    features: &InlineFeatures,
    offset: usize,
) -> ProtectedEnd {
    if local >= source.len() {
        return ProtectedEnd {
            end: local,
            html: false,
        };
    }
    let ext_len = atomic_extension_length(source, local, features, offset);
    if ext_len > 0 {
        return ProtectedEnd {
            end: local + ext_len,
            html: false,
        };
    }
    if is_punctuation_escape(source, local) {
        return ProtectedEnd {
            end: local + 2,
            html: false,
        };
    }
    let byte = source.as_bytes().get(local).copied();
    if byte == Some(b'`') {
        let end = code_spans.read(local).map_or(local, |span| span.end);
        return ProtectedEnd { end, html: false };
    }
    if byte == Some(b'<') {
        if let Some(m) = match_at(&rules::AUTO_LINK, source, local) {
            return ProtectedEnd {
                end: m.end().unwrap_or(local),
                html: false,
            };
        }
        if let Some(m) = match_at(&rules::RAW_HTML_TOKEN, source, local) {
            return ProtectedEnd {
                end: m.end().unwrap_or(local),
                html: true,
            };
        }
    }
    ProtectedEnd {
        end: local,
        html: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refs::ReferenceDefinitionData;

    fn make_labels() -> Labels {
        let mut labels = Labels::new();
        labels.insert(
            "ref".to_string(),
            ReferenceDefinitionData {
                href: "/target".to_string(),
                title: "".to_string(),
            },
        );
        labels
    }

    #[test]
    fn brackets_inline_link() {
        let source = "[a](/url)";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        let Some(m) = scanner.read(0, usize::MAX) else {
            panic!("should match");
        };
        assert_eq!(m.kind, BracketKind::Link);
        assert_eq!(m.raw, source);
        if let BracketDetail::Inline { tail, .. } = &m.detail {
            assert_eq!(tail.src, "/url");
        } else {
            panic!("expected Inline detail");
        }
    }

    #[test]
    fn brackets_inline_image() {
        let source = "![a](/url \"t\")";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        let Some(m) = scanner.read(0, usize::MAX) else {
            panic!("should match");
        };
        assert_eq!(m.kind, BracketKind::Image);
    }

    #[test]
    fn brackets_reference_link_full() {
        let source = "[a][ref]";
        let labels = make_labels();
        let scanner = BracketScanner::with_defaults(source, &labels);
        let Some(m) = scanner.read(0, usize::MAX) else {
            panic!("should match");
        };
        assert_eq!(m.kind, BracketKind::ReferenceLink);
        if let BracketDetail::Reference { is_full_link, .. } = &m.detail {
            assert!(*is_full_link);
        } else {
            panic!("expected Reference detail");
        }
    }

    #[test]
    fn brackets_reference_link_collapsed() {
        let source = "[ref]";
        let labels = make_labels();
        let scanner = BracketScanner::with_defaults(source, &labels);
        let Some(m) = scanner.read(0, usize::MAX) else {
            panic!("should match");
        };
        assert_eq!(m.kind, BracketKind::ReferenceLink);
        if let BracketDetail::Reference { is_full_link, .. } = &m.detail {
            assert!(!*is_full_link);
        } else {
            panic!("expected Reference detail");
        }
    }

    #[test]
    fn brackets_reference_no_labels() {
        let source = "[ref]";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        assert!(scanner.read(0, usize::MAX).is_none());
    }

    #[test]
    fn brackets_reference_image() {
        let source = "![img][ref]";
        let labels = make_labels();
        let scanner = BracketScanner::with_defaults(source, &labels);
        let Some(m) = scanner.read(0, usize::MAX) else {
            panic!("should match");
        };
        assert_eq!(m.kind, BracketKind::ReferenceImage);
    }

    #[test]
    fn brackets_deeply_nested_unmatched() {
        let source = format!("{}text{}", "[", "]".repeat(20000));
        let labels = Labels::new();
        let _scanner = BracketScanner::with_defaults(&source, &labels);
        assert!(_scanner.read(0, usize::MAX).is_none());
    }

    #[test]
    fn brackets_brackets_in_destination() {
        let source = "[outer [inner](/url[)](/outer)";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        let Some(m) = scanner.read(7, usize::MAX) else {
            panic!("should match inner");
        };
        assert_eq!(m.kind, BracketKind::Link);
        if let BracketDetail::Inline { tail, .. } = &m.detail {
            assert_eq!(tail.src, "/url[");
        } else {
            panic!("expected Inline detail");
        }
        assert!(scanner.read(0, usize::MAX).is_none());
    }

    #[test]
    fn brackets_escaped_backslashes() {
        let source = "[label\\\\](/url\\\\)";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        let Some(m) = scanner.read(0, usize::MAX) else {
            panic!("should match");
        };
        assert_eq!(m.kind, BracketKind::Link);
        assert_eq!(m.backlash_first, "\\\\");
        if let BracketDetail::Inline { .. } = &m.detail {
            assert_eq!(m.backlash_second, "\\\\");
        } else {
            panic!("expected Inline detail");
        }
    }

    #[test]
    fn brackets_link_in_code_span() {
        let source = "`[a](/u)`";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        assert!(scanner.read(0, usize::MAX).is_none());
    }

    #[test]
    fn brackets_escaped_bracket() {
        let source = "\\[a](/u)";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        assert!(scanner.read(0, usize::MAX).is_none());
    }

    #[test]
    fn brackets_read_with_end() {
        let source = "[a](/url)";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        assert!(scanner.read(0, 5).is_none());
        assert!(scanner.read(0, 10).is_some());
    }

    #[test]
    fn brackets_link_deactivates_earlier_links() {
        let source = "[a [b](/u) c](/v)";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        assert!(scanner.read(3, usize::MAX).is_some());
        assert!(scanner.read(0, usize::MAX).is_none());
    }

    #[test]
    fn brackets_image_opener_stays_eligible() {
        let source = "![a [b](/u)](/v)";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        assert!(scanner.read(4, usize::MAX).is_some());
        assert!(scanner.read(0, usize::MAX).is_some());
    }

    #[test]
    fn brackets_non_ascii() {
        let source = "[é😀](/ü)";
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(source, &labels);
        let Some(m) = scanner.read(0, usize::MAX) else {
            panic!("should match");
        };
        assert_eq!(m.kind, BracketKind::Link);
        assert_eq!(m.raw, source);
    }
}
