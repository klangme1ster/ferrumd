//! Turns the block tree into a flat list of items that can be laid out independently.
//!
//! Items only remember where their text is in the source. Inline Markdown is converted when
//! an item is shaped, so large files cost little more than the part that is looked at.

use std::collections::HashMap;
use std::rc::Rc;

use tbd_inline::features::InlineFeatures;
use tbd_inline::lexer::{ParseOptions, tokenize};
use tbd_inline::markdown_escape::{decode_character_reference, decode_markdown_string};
use tbd_inline::model::Token;
use tbd_inline::profiles::InlineProfile;
use tbd_inline::refs::{Labels, ReferenceDefinitionData, normalize_label};
use tbd_syntax::{Alert, Align, Block, BlockKind, Options, Segment, join, parse};

/// Long code blocks are cut into pieces so that only visible lines get shaped.
const CODE_CHUNK_LINES: usize = 40;
/// Indentation of one list level in logical pixels.
const INDENT: f32 = 28.0;

/// Properties of a piece of text; they can be combined.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style(pub u16);

impl Style {
    /// Strong emphasis, headings and table headers.
    pub const BOLD: Style = Style(1);
    /// Emphasis.
    pub const ITALIC: Style = Style(2);
    /// Deleted text.
    pub const STRIKE: Style = Style(4);
    /// Inserted text; Markdown itself has no marker for it.
    pub const UNDERLINE: Style = Style(8);
    /// Fixed width on a tinted background.
    pub const CODE: Style = Style(16);
    /// Highlighted with a marker color.
    pub const MARK: Style = Style(32);
    /// Text that can be clicked.
    pub const LINK: Style = Style(64);
    /// Subscript, superscript and footnote numbers.
    pub const SMALL: Style = Style(128);
    /// Shown as written because it is not formatted, such as raw HTML.
    pub const MUTED: Style = Style(256);

    /// Whether one of the properties of `other` is set.
    pub fn has(self, other: Style) -> bool {
        self.0 & other.0 != 0
    }

    /// Both sets of properties together.
    pub fn with(self, other: Style) -> Style {
        Style(self.0 | other.0)
    }
}

/// A piece of shown text with one style and one link target.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: Style,
    /// Destination of a link as written, `#…` for places in this document.
    pub link: Option<Rc<str>>,
}

/// What a text is, which decides its size and spacing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Body,
    Heading(u8),
    /// A piece of a literal block; `first` and `last` mark its ends.
    Code {
        first: bool,
        last: bool,
    },
}

/// The text of an item or table cell, converted on demand by [`Document::spans`].
#[derive(Debug, Clone, PartialEq)]
pub enum Text {
    /// Text that is not in the source, such as the title of an alert.
    Plain(Box<str>, Style),
    /// Inline Markdown.
    Inline {
        segments: Box<[Segment]>,
        profile: InlineProfile,
        style: Style,
    },
    /// Shown as written.
    Literal {
        segments: Box<[Segment]>,
        style: Style,
    },
}

impl Text {
    /// Byte length of each shown line, for size estimates without converting.
    pub fn line_lengths(&self) -> impl Iterator<Item = usize> + '_ {
        let (single, separate) = match self {
            Text::Plain(text, _) => (Some(text.len()), &[][..]),
            // Soft line breaks disappear when text is wrapped.
            Text::Inline { segments, .. } => (
                Some(segments.iter().map(|s| s.end - s.start + 1).sum()),
                &[][..],
            ),
            Text::Literal { segments, .. } => (None, &segments[..]),
        };
        single
            .into_iter()
            .chain(separate.iter().map(|s| s.end - s.start))
    }
}

/// What is drawn for an item.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    Text {
        text: Text,
        role: Role,
    },
    Rule,
    Row {
        cells: Vec<Text>,
        aligns: Rc<[Align]>,
        /// Relative column widths, the same for every row of a table.
        weights: Rc<[f32]>,
        header: bool,
    },
}

/// The vertical line left of a quote or alert.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    /// Logical pixels from the left edge of the text column.
    pub x: f32,
    pub alert: Option<Alert>,
    /// Set on the first item of the quote.
    pub first: bool,
}

/// The smallest unit of layout: a paragraph, a table row, a rule or a piece of code.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub kind: ItemKind,
    /// Logical pixels from the left edge of the text column.
    pub indent: f32,
    pub bars: Vec<Bar>,
    /// Bullet, number or checkbox drawn left of the first line.
    pub marker: Option<String>,
    /// Space above the item.
    pub gap: f32,
    /// Name under which `#…` links find this item.
    pub anchor: Option<Box<str>>,
    /// Where the item starts in the source.
    pub source: usize,
}

/// The source of a file and the items made from it.
pub struct Document {
    source: String,
    /// Link definitions of the whole document.
    labels: Labels,
    features: InlineFeatures,
    pub items: Vec<Item>,
}

impl Document {
    /// Converts the Markdown of a text to what is shown.
    pub fn spans(&self, text: &Text) -> Vec<Span> {
        let plain = |text: &str, style| {
            vec![Span {
                text: text.to_owned(),
                style,
                link: None,
            }]
        };
        match text {
            Text::Plain(text, style) => plain(text, *style),
            Text::Literal { segments, style } => plain(&join(segments, &self.source), *style),
            Text::Inline {
                segments,
                profile,
                style,
            } => {
                let options = ParseOptions {
                    profile: *profile,
                    labels: Some(&self.labels),
                    features: self.features.clone(),
                };
                let mut writer = Writer {
                    labels: &self.labels,
                    spans: Vec::new(),
                };
                let tokens = tokenize(&join(segments, &self.source), &options);
                writer.append(&tokens, *style, None);
                writer.spans
            }
        }
    }
}

/// Walks the block tree and collects items; most fields are the state at the current block.
struct Builder<'a> {
    source: &'a str,
    items: Vec<Item>,
    /// How often each heading name has been used.
    slugs: HashMap<String, usize>,
    /// Name for the next item.
    anchor: Option<Box<str>>,
    /// Source position of the block being converted.
    position: usize,
    indent: f32,
    bars: Vec<Bar>,
    /// Marker for the next item.
    marker: Option<String>,
    list_depth: usize,
    /// Inside a list without blank lines between its entries.
    tight: bool,
}

/// Parses `source` and prepares it for display.
pub fn build(source: String) -> Document {
    let mut block = parse(&source, &Options::all());
    let mut labels = Labels::new();
    collect_labels(&block, &mut labels);
    let mut builder = Builder {
        source: &source,
        items: Vec::new(),
        slugs: HashMap::new(),
        anchor: None,
        position: 0,
        indent: 0.0,
        bars: Vec::new(),
        marker: None,
        list_depth: 0,
        tight: false,
    };
    // Each part of the tree is freed once its items exist, so that the two do not add up.
    for child in std::mem::take(&mut block.children) {
        builder.block(&child);
    }
    let mut items = builder.items;
    items.shrink_to_fit();
    Document {
        source,
        labels,
        features: InlineFeatures {
            footnote: true,
            tex_math_gfm: true,
            highlight_syntax: true,
            ..InlineFeatures::default()
        },
        items,
    }
}

/// Gathers all link definitions; the first one of a name counts.
fn collect_labels(block: &Block, labels: &mut Labels) {
    if let BlockKind::LinkReferenceDefinition {
        label,
        destination,
        title,
    } = &block.kind
    {
        labels
            .entry(normalize_label(label))
            .or_insert_with(|| ReferenceDefinitionData {
                href: decode_markdown_string(destination),
                title: decode_markdown_string(title),
            });
    }
    for child in &block.children {
        collect_labels(child, labels);
    }
}

/// Heading text without link targets and emphasis characters, enough to name the heading.
fn strip_markers(heading: &str) -> String {
    let mut out = String::with_capacity(heading.len());
    let mut rest = heading;
    while let Some(at) = rest.find("](") {
        out.push_str(&rest[..at]);
        rest = &rest[at + 2..];
        rest = rest.find(')').map_or("", |end| &rest[end + 1..]);
    }
    out.push_str(rest);
    out.retain(|c| !matches!(c, '*' | '`' | '~'));
    out
}

impl Builder<'_> {
    /// Adds an item with the current indentation, bars, marker and anchor.
    fn push(&mut self, kind: ItemKind, gap: f32) {
        let gap = if self.items.is_empty() { 0.0 } else { gap };
        self.items.push(Item {
            kind,
            indent: self.indent,
            bars: self.bars.clone(),
            marker: self.marker.take(),
            gap,
            anchor: self.anchor.take(),
            source: self.position,
        });
        for bar in &mut self.bars {
            bar.first = false;
        }
    }

    /// Space between two blocks, smaller within a tight list.
    fn gap(&self) -> f32 {
        if self.tight { 4.0 } else { 14.0 }
    }

    /// Adds a text item.
    fn text(&mut self, text: Text, role: Role, gap: f32) {
        self.push(ItemKind::Text { text, role }, gap);
    }

    /// The name GitHub gives a heading, unique within the document.
    fn slug(&mut self, heading: &str) -> Box<str> {
        let base: String = heading
            .chars()
            .flat_map(char::to_lowercase)
            .filter_map(|c| match c {
                ' ' => Some('-'),
                '-' | '_' => Some(c),
                c => c.is_alphanumeric().then_some(c),
            })
            .collect();
        let used = self.slugs.entry(base.clone()).or_insert(0);
        let slug = match *used {
            0 => base,
            n => format!("{base}-{n}"),
        };
        *used += 1;
        slug.into()
    }

    /// Adds text that is shown as written, in pieces that can be laid out one by one.
    fn literal(&mut self, segments: &[Segment], style: Style, gap: f32) {
        let mut chunks = segments.chunks(CODE_CHUNK_LINES).peekable();
        let (mut gap, mut first) = (gap, true);
        loop {
            let chunk = chunks.next().unwrap_or_default();
            if let Some(line) = chunk.first() {
                self.position = line.start;
            }
            let last = chunks.peek().is_none();
            let text = Text::Literal {
                segments: chunk.into(),
                style,
            };
            self.text(text, Role::Code { first, last }, gap);
            (gap, first) = (0.0, false);
            if last {
                break;
            }
        }
    }

    /// Converts the blocks inside `block`.
    fn children(&mut self, block: &Block) {
        for child in &block.children {
            self.block(child);
        }
    }

    /// Converts one block with everything in it.
    fn block(&mut self, block: &Block) {
        self.position = block.span.start;
        let inline = |style| Text::Inline {
            segments: block.text.as_slice().into(),
            profile: InlineProfile::Inline,
            style,
        };
        match &block.kind {
            BlockKind::Document => self.children(block),
            BlockKind::Paragraph => {
                self.text(inline(Style::default()), Role::Body, self.gap());
            }
            BlockKind::Heading { level, .. } => {
                let content = block.content(self.source);
                self.anchor = Some(self.slug(&decode_markdown_string(&strip_markers(&content))));
                self.text(inline(Style::BOLD), Role::Heading(*level), 26.0);
            }
            BlockKind::ThematicBreak => self.push(ItemKind::Rule, 18.0),
            BlockKind::CodeBlock { .. } => {
                self.literal(&block.text, Style::default(), self.gap());
            }
            BlockKind::MathBlock | BlockKind::HtmlBlock => {
                self.literal(&block.text, Style::MUTED, self.gap());
            }
            BlockKind::FrontMatter => self.literal(&block.text, Style::MUTED, 0.0),
            BlockKind::BlockQuote { alert } => self.quote(block, *alert),
            BlockKind::List { start, tight, .. } => self.list(block, *start, *tight),
            BlockKind::FootnoteDefinition { label } => {
                self.marker = Some(format!("{label}."));
                self.anchor = Some(format!("fn-{label}").into());
                self.indent += INDENT;
                self.children(block);
                self.indent -= INDENT;
            }
            BlockKind::Table { aligns } => self.table(block, aligns),
            // Rows, cells and items are handled by their parents; definitions are invisible.
            BlockKind::ListItem { .. }
            | BlockKind::TableRow { .. }
            | BlockKind::TableCell
            | BlockKind::LinkReferenceDefinition { .. } => {}
        }
    }

    /// Converts a quote or alert; its bar runs beside all its items.
    fn quote(&mut self, block: &Block, alert: Option<Alert>) {
        self.bars.push(Bar {
            x: self.indent,
            alert,
            first: true,
        });
        self.indent += 20.0;
        if let Some(alert) = alert {
            let title = Text::Plain(format!("{alert:?}").into(), Style::BOLD);
            self.text(title, Role::Body, self.gap());
        }
        let tight = std::mem::replace(&mut self.tight, false);
        self.children(block);
        self.tight = tight;
        self.indent -= 20.0;
        self.bars.pop();
    }

    /// Converts a list; each marker goes to the first item of its list entry.
    fn list(&mut self, list: &Block, start: Option<u64>, tight: bool) {
        let outer = std::mem::replace(&mut self.tight, tight);
        self.indent += INDENT;
        self.list_depth += 1;
        for (index, item) in list.children.iter().enumerate() {
            let BlockKind::ListItem { task } = item.kind else {
                continue;
            };
            self.marker = Some(match (task, start) {
                (Some(true), _) => "☑".to_owned(),
                (Some(false), _) => "☐".to_owned(),
                (None, Some(first)) => format!("{}.", first + index as u64),
                (None, None) => ["•", "◦", "▪"][(self.list_depth - 1) % 3].to_owned(),
            });
            let before = self.items.len();
            self.children(item);
            // An item without any content still shows its marker.
            if self.marker.is_some() {
                let empty = Text::Plain("".into(), Style::default());
                self.text(empty, Role::Body, self.gap());
            }
            // A tight list still keeps its distance from the text above it.
            if index == 0
                && self.list_depth == 1
                && before > 0
                && let Some(first) = self.items.get_mut(before)
            {
                first.gap = first.gap.max(14.0);
            }
        }
        self.list_depth -= 1;
        self.indent -= INDENT;
        self.tight = outer;
    }

    /// Converts a table to one item per row. The longest cell of a column gives its width.
    fn table(&mut self, table: &Block, aligns: &[Align]) {
        let mut longest = vec![3usize; aligns.len()];
        let rows: Vec<(bool, Vec<Text>)> = table
            .children
            .iter()
            .map(|row| {
                let header = row.kind == BlockKind::TableRow { header: true };
                let style = if header {
                    Style::BOLD
                } else {
                    Style::default()
                };
                for (width, cell) in longest.iter_mut().zip(&row.children) {
                    *width = (*width).max(cell.content(self.source).chars().count());
                }
                let cells = row
                    .children
                    .iter()
                    .map(|cell| Text::Inline {
                        segments: cell.text.as_slice().into(),
                        profile: InlineProfile::TableCell,
                        style,
                    })
                    .collect();
                (header, cells)
            })
            .collect();
        let weights: Rc<[f32]> = longest.iter().map(|&n| n.min(40) as f32).collect();
        let aligns: Rc<[Align]> = aligns.into();
        let mut gap = self.gap();
        for (row, (header, cells)) in table.children.iter().zip(rows) {
            self.position = row.span.start;
            let kind = ItemKind::Row {
                cells,
                aligns: aligns.clone(),
                weights: weights.clone(),
                header,
            };
            self.push(kind, gap);
            gap = 0.0;
        }
    }
}

/// The style an HTML element gives its content.
fn html_style(tag: &str) -> Style {
    match tag.to_ascii_lowercase().as_str() {
        "b" | "strong" => Style::BOLD,
        "i" | "em" => Style::ITALIC,
        "u" | "ins" => Style::UNDERLINE,
        "s" | "del" | "strike" => Style::STRIKE,
        "code" | "kbd" => Style::CODE,
        "mark" => Style::MARK,
        "sub" | "sup" => Style::SMALL,
        "a" => Style::LINK,
        _ => Style::default(),
    }
}

/// Turns inline tokens into spans.
struct Writer<'a> {
    labels: &'a Labels,
    spans: Vec<Span>,
}

impl Writer<'_> {
    /// Adds text, joining it with the last span if both look the same.
    fn push(&mut self, text: &str, style: Style, link: Option<&Rc<str>>) {
        if text.is_empty() {
            return;
        }
        match self.spans.last_mut() {
            Some(last) if last.style == style && last.link.as_ref() == link => {
                last.text.push_str(text);
            }
            _ => self.spans.push(Span {
                text: text.to_owned(),
                style,
                link: link.cloned(),
            }),
        }
    }

    /// The target of a link definition.
    fn reference(&self, label: &str) -> Option<Rc<str>> {
        let found = self.labels.get(&normalize_label(label))?;
        Some(found.href.as_str().into())
    }

    /// Adds the text of a link, or its address if it has none.
    fn link_text(&mut self, children: &[Token], anchor: &str, style: Style, target: &Rc<str>) {
        let style = style.with(Style::LINK);
        if children.is_empty() {
            self.push(anchor, style, Some(target));
        } else {
            self.append(children, style, Some(target));
        }
    }

    /// Appends the visible text of `tokens`; Markdown markers are left out.
    fn append(&mut self, tokens: &[Token], style: Style, link: Option<&Rc<str>>) {
        for token in tokens {
            match token {
                Token::Text { content, .. } => {
                    self.push(&content.replace('\n', " "), style, link);
                }
                Token::Strong { children, .. } => {
                    self.append(children, style.with(Style::BOLD), link);
                }
                Token::Em { children, .. } => {
                    self.append(children, style.with(Style::ITALIC), link);
                }
                Token::Del { children, .. } => {
                    self.append(children, style.with(Style::STRIKE), link);
                }
                Token::Mark { children, .. } => {
                    self.append(children, style.with(Style::MARK), link);
                }
                Token::InlineCode { content, .. } => {
                    let code = content.replace('\n', " ");
                    let trimmed = code
                        .strip_prefix(' ')
                        .and_then(|c| c.strip_suffix(' '))
                        .filter(|c| !c.trim().is_empty());
                    self.push(trimmed.unwrap_or(&code), style.with(Style::CODE), link);
                }
                Token::InlineMath { content, .. } => {
                    self.push(content, style.with(Style::CODE), link);
                }
                Token::InlineDiff { content, .. } => self.push(content, style, link),
                Token::Emoji { raw, .. } => self.push(raw, style, link),
                Token::SuperSubScript { content, .. } => {
                    self.push(content, style.with(Style::SMALL), link);
                }
                Token::FootnoteIdentifier { content, .. } => {
                    let target: Rc<str> = format!("#fn-{content}").into();
                    let style = style.with(Style::SMALL).with(Style::LINK);
                    self.push(&format!("[{content}]"), style, Some(&target));
                }
                Token::Link {
                    children,
                    anchor,
                    href,
                    ..
                } => {
                    let target: Rc<str> = decode_markdown_string(href).into();
                    self.link_text(children, anchor, style, &target);
                }
                Token::ReferenceLink {
                    children,
                    anchor,
                    label,
                    ..
                } => match self.reference(label) {
                    Some(target) => self.link_text(children, anchor, style, &target),
                    None => self.append(children, style, link),
                },
                Token::Image { alt, .. } | Token::ReferenceImage { alt, .. } => {
                    self.push(&format!("🖼 {alt}"), style.with(Style::MUTED), link);
                }
                Token::HtmlEscape { raw, .. } => {
                    self.push(&decode_character_reference(raw), style, link);
                }
                Token::AutoLinkExtension {
                    raw, www, email, ..
                } => {
                    let target: Rc<str> = if www.is_some() {
                        format!("http://{raw}").into()
                    } else if email.is_some() {
                        format!("mailto:{raw}").into()
                    } else {
                        raw.as_str().into()
                    };
                    self.push(raw, style.with(Style::LINK), Some(&target));
                }
                Token::AutoLink { raw, email, .. } => {
                    let address = raw.trim_start_matches('<').trim_end_matches('>');
                    let target: Rc<str> = if email.is_some() {
                        format!("mailto:{address}").into()
                    } else {
                        address.into()
                    };
                    self.push(address, style.with(Style::LINK), Some(&target));
                }
                Token::HtmlTag { tag, .. } if tag.eq_ignore_ascii_case("br") => {
                    self.push("\n", style, link);
                }
                // Comments and tags without a partner have no children and stay invisible.
                Token::HtmlTag {
                    tag,
                    children,
                    attrs,
                    ..
                } => {
                    let target: Option<Rc<str>> = attrs
                        .get("href")
                        .and_then(Option::as_deref)
                        .filter(|_| tag.eq_ignore_ascii_case("a"))
                        .map(Into::into);
                    let children = children.as_deref().unwrap_or_default();
                    let style = style.with(html_style(tag));
                    self.append(children, style, target.as_ref().or(link));
                }
                Token::SoftLineBreak { .. } => self.push(" ", style, link),
                Token::HardLineBreak { .. } => self.push("\n", style, link),
                // The escaped character itself follows as text.
                Token::Backlash { .. } | Token::TailHeader { .. } => {}
                Token::Header { raw, .. }
                | Token::Hr { raw, .. }
                | Token::CodeFence { raw, .. }
                | Token::MultipleMath { raw, .. }
                | Token::ReferenceDefinition { raw, .. } => self.push(raw, style, link),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(document: &Document, index: usize) -> Vec<(String, Style)> {
        match &document.items[index].kind {
            ItemKind::Text { text, .. } => document
                .spans(text)
                .into_iter()
                .map(|s| (s.text, s.style))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn owned(spans: &[(&str, Style)]) -> Vec<(String, Style)> {
        spans.iter().map(|&(t, s)| (t.to_owned(), s)).collect()
    }

    #[test]
    fn markers_are_hidden() {
        let document = build("a **b** `c` \\* d\ne [f][x]\n\n[x]: /url\n".to_owned());
        assert_eq!(document.items.len(), 1);
        let plain = Style::default();
        assert_eq!(
            spans(&document, 0),
            owned(&[
                ("a ", plain),
                ("b", Style::BOLD),
                (" ", plain),
                ("c", Style::CODE),
                (" * d e ", plain),
                ("f", Style::LINK),
            ])
        );
    }

    #[test]
    fn every_inline_element_has_its_style() {
        let plain = Style::default();
        for (source, text, style) in [
            ("~~gone~~", "gone", Style::STRIKE),
            ("==seen==", "seen", Style::MARK),
            ("$a^2$", "a^2", Style::CODE),
            ("***both***", "both", Style::BOLD.with(Style::ITALIC)),
            ("`` a`b ``", "a`b", Style::CODE),
            ("&amp;", "&", plain),
            ("x<!-- no -->", "x", plain),
            ("<kbd>F5</kbd>", "F5", Style::CODE),
            ("<U>under</U>", "under", Style::UNDERLINE),
            ("![alt](i.png)", "🖼 alt", Style::MUTED),
            ("https://a.de", "https://a.de", Style::LINK),
            ("<https://a.de>", "https://a.de", Style::LINK),
            ("<a href=\"b.md\">b</a>", "b", Style::LINK),
        ] {
            // In a table cell nothing at the start of a line has a special meaning.
            let document = build(format!("| {source} |\n|---|\n"));
            let ItemKind::Row { cells, .. } = &document.items[0].kind else {
                panic!("table expected");
            };
            let shown = document.spans(&cells[0]);
            assert_eq!(shown.len(), 1, "{source}");
            // The header row is bold.
            let expected = (text, style.with(Style::BOLD));
            assert_eq!(
                (shown[0].text.as_str(), shown[0].style),
                expected,
                "{source}"
            );
            let is_link = style.has(Style::LINK);
            assert_eq!(shown[0].link.is_some(), is_link, "{source}");
        }
        let document = build("a<br>b  \nc\nd\n".to_owned());
        assert_eq!(spans(&document, 0), owned(&[("a\nb\nc d", plain)]));
    }

    #[test]
    fn punctuation_after_emphasis_is_plain() {
        let document = build("**b**, *i*.\n".to_owned());
        let plain = Style::default();
        assert_eq!(
            spans(&document, 0),
            owned(&[
                ("b", Style::BOLD),
                (", ", plain),
                ("i", Style::ITALIC),
                (".", plain),
            ])
        );
    }

    #[test]
    fn list_markers_and_indent() {
        let items = build("3. a\n4. b\n   - [x] c\n".to_owned()).items;
        let markers: Vec<_> = items.iter().filter_map(|i| i.marker.as_deref()).collect();
        assert_eq!(markers, ["3.", "4.", "☑"]);
        assert!(items[2].indent > items[1].indent);
    }

    #[test]
    fn long_code_is_split_without_losing_lines() {
        let document = build(format!("```\n{}```\n", "x\n".repeat(100)));
        assert_eq!(document.items.len(), 3);
        let lines: usize = (0..3)
            .map(|i| spans(&document, i)[0].0.split('\n').count())
            .sum();
        assert_eq!(lines, 100);
    }

    #[test]
    fn links_and_heading_names() {
        let source = "# A *b* [c](d)!\n# A b c\n\n[x](u) <a@b.de> www.e.de note[^1]\n\n[^1]: n\n";
        let document = build(source.to_owned());
        let anchors: Vec<_> = document
            .items
            .iter()
            .filter_map(|i| i.anchor.as_deref())
            .collect();
        assert_eq!(anchors, ["a-b-c", "a-b-c-1", "fn-1"]);
        let ItemKind::Text { text, .. } = &document.items[2].kind else {
            panic!("not text");
        };
        let links: Vec<_> = document
            .spans(text)
            .into_iter()
            .filter_map(|s| s.link.map(|l| l.to_string()))
            .collect();
        assert_eq!(links, ["u", "mailto:a@b.de", "http://www.e.de", "#fn-1"]);
    }
}
