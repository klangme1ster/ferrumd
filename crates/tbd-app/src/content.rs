//! Turns the block tree into a flat list of items that can be laid out independently.

use tbd_inline::features::InlineFeatures;
use tbd_inline::lexer::{ParseOptions, tokenize};
use tbd_inline::markdown_escape::{decode_character_reference, decode_markdown_string};
use tbd_inline::model::Token;
use tbd_inline::profiles::InlineProfile;
use tbd_inline::refs::{Labels, ReferenceDefinitionData, normalize_label};
use tbd_syntax::{Alert, Align, Block, BlockKind, Options, parse};

/// Long code blocks are cut into pieces so that only visible lines get shaped.
const CODE_CHUNK_LINES: usize = 40;
const INDENT: f32 = 28.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style(pub u16);

impl Style {
    pub const BOLD: Style = Style(1);
    pub const ITALIC: Style = Style(2);
    pub const STRIKE: Style = Style(4);
    pub const UNDERLINE: Style = Style(8);
    pub const CODE: Style = Style(16);
    pub const MARK: Style = Style(32);
    pub const LINK: Style = Style(64);
    pub const SMALL: Style = Style(128);
    pub const MUTED: Style = Style(256);

    pub fn has(self, other: Style) -> bool {
        self.0 & other.0 != 0
    }

    pub fn with(self, other: Style) -> Style {
        Style(self.0 | other.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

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

#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    Text {
        spans: Vec<Span>,
        role: Role,
    },
    Rule,
    Row {
        cells: Vec<Vec<Span>>,
        aligns: Vec<Align>,
        /// Relative column widths, the same for every row of a table.
        weights: Vec<f32>,
        header: bool,
    },
}

/// The vertical line left of a quote or alert.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub x: f32,
    pub alert: Option<Alert>,
    /// Set on the first item of the quote.
    pub first: bool,
}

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
}

struct Builder<'a> {
    source: &'a str,
    labels: Labels,
    features: InlineFeatures,
    items: Vec<Item>,
    indent: f32,
    bars: Vec<Bar>,
    marker: Option<String>,
    list_depth: usize,
    tight: bool,
}

pub fn build(source: &str) -> Vec<Item> {
    let document = parse(source, &Options::all());
    let mut labels = Labels::new();
    collect_labels(&document, &mut labels);
    let mut builder = Builder {
        source,
        labels,
        features: InlineFeatures {
            footnote: true,
            tex_math_gfm: true,
            highlight_syntax: true,
            ..InlineFeatures::default()
        },
        items: Vec::new(),
        indent: 0.0,
        bars: Vec::new(),
        marker: None,
        list_depth: 0,
        tight: false,
    };
    builder.block(&document);
    builder.items
}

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

impl Builder<'_> {
    fn push(&mut self, kind: ItemKind, gap: f32) {
        let gap = if self.items.is_empty() { 0.0 } else { gap };
        self.items.push(Item {
            kind,
            indent: self.indent,
            bars: self.bars.clone(),
            marker: self.marker.take(),
            gap,
        });
        for bar in &mut self.bars {
            bar.first = false;
        }
    }

    fn gap(&self) -> f32 {
        if self.tight { 4.0 } else { 14.0 }
    }

    fn text(&mut self, spans: Vec<Span>, role: Role, gap: f32) {
        self.push(ItemKind::Text { spans, role }, gap);
    }

    fn inline(&self, text: &str, profile: InlineProfile, style: Style) -> Vec<Span> {
        let options = ParseOptions {
            profile,
            labels: Some(&self.labels),
            features: self.features.clone(),
        };
        let mut spans = Vec::new();
        append(&mut spans, &tokenize(text, &options), style);
        spans
    }

    fn literal(&mut self, text: &str, style: Style, gap: f32) {
        let mut lines = text.split('\n').peekable();
        let (mut gap, mut first) = (gap, true);
        loop {
            let chunk: Vec<&str> = lines.by_ref().take(CODE_CHUNK_LINES).collect();
            let spans = vec![Span {
                text: chunk.join("\n"),
                style,
            }];
            let last = lines.peek().is_none();
            self.text(spans, Role::Code { first, last }, gap);
            (gap, first) = (0.0, false);
            if last {
                break;
            }
        }
    }

    fn children(&mut self, block: &Block) {
        for child in &block.children {
            self.block(child);
        }
    }

    fn block(&mut self, block: &Block) {
        let content = block.content(self.source);
        match &block.kind {
            BlockKind::Document => self.children(block),
            BlockKind::Paragraph => {
                let spans = self.inline(&content, InlineProfile::Inline, Style::default());
                self.text(spans, Role::Body, self.gap());
            }
            BlockKind::Heading { level, .. } => {
                let spans = self.inline(&content, InlineProfile::Inline, Style::BOLD);
                self.text(spans, Role::Heading(*level), 26.0);
            }
            BlockKind::ThematicBreak => self.push(ItemKind::Rule, 18.0),
            BlockKind::CodeBlock { .. } => self.literal(&content, Style::default(), self.gap()),
            BlockKind::MathBlock | BlockKind::HtmlBlock => {
                self.literal(&content, Style::MUTED, self.gap());
            }
            BlockKind::FrontMatter => self.literal(&content, Style::MUTED, 0.0),
            BlockKind::BlockQuote { alert } => self.quote(block, *alert),
            BlockKind::List { start, tight, .. } => self.list(block, *start, *tight),
            BlockKind::FootnoteDefinition { label } => {
                self.marker = Some(format!("{label}."));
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

    fn quote(&mut self, block: &Block, alert: Option<Alert>) {
        self.bars.push(Bar {
            x: self.indent,
            alert,
            first: true,
        });
        self.indent += 20.0;
        if let Some(alert) = alert {
            let title = vec![Span {
                text: format!("{alert:?}"),
                style: Style::BOLD,
            }];
            self.text(title, Role::Body, self.gap());
        }
        let tight = std::mem::replace(&mut self.tight, false);
        self.children(block);
        self.tight = tight;
        self.indent -= 20.0;
        self.bars.pop();
    }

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
                self.text(Vec::new(), Role::Body, self.gap());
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

    fn table(&mut self, table: &Block, aligns: &[Align]) {
        let mut longest = vec![3usize; aligns.len()];
        let rows: Vec<(bool, Vec<Vec<Span>>)> = table
            .children
            .iter()
            .map(|row| {
                let header = row.kind == BlockKind::TableRow { header: true };
                let style = if header {
                    Style::BOLD
                } else {
                    Style::default()
                };
                let cells: Vec<Vec<Span>> = row
                    .children
                    .iter()
                    .map(|c| self.inline(&c.content(self.source), InlineProfile::TableCell, style))
                    .collect();
                for (width, cell) in longest.iter_mut().zip(&cells) {
                    let length = cell.iter().map(|s| s.text.chars().count()).sum();
                    *width = (*width).max(length);
                }
                (header, cells)
            })
            .collect();
        let weights: Vec<f32> = longest.iter().map(|&n| n.min(40) as f32).collect();
        let mut gap = self.gap();
        for (header, cells) in rows {
            let kind = ItemKind::Row {
                cells,
                aligns: aligns.to_vec(),
                weights: weights.clone(),
                header,
            };
            self.push(kind, gap);
            gap = 0.0;
        }
    }
}

fn push_span(spans: &mut Vec<Span>, text: &str, style: Style) {
    if text.is_empty() {
        return;
    }
    match spans.last_mut() {
        Some(last) if last.style == style => last.text.push_str(text),
        _ => spans.push(Span {
            text: text.to_owned(),
            style,
        }),
    }
}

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

/// Appends the visible text of `tokens`; Markdown markers are left out.
fn append(spans: &mut Vec<Span>, tokens: &[Token], style: Style) {
    for token in tokens {
        match token {
            Token::Text { content, .. } => push_span(spans, &content.replace('\n', " "), style),
            Token::Strong { children, .. } => append(spans, children, style.with(Style::BOLD)),
            Token::Em { children, .. } => append(spans, children, style.with(Style::ITALIC)),
            Token::Del { children, .. } => append(spans, children, style.with(Style::STRIKE)),
            Token::Mark { children, .. } => append(spans, children, style.with(Style::MARK)),
            Token::InlineCode { content, .. } => {
                let code = content.replace('\n', " ");
                let trimmed = code
                    .strip_prefix(' ')
                    .and_then(|c| c.strip_suffix(' '))
                    .filter(|c| !c.trim().is_empty());
                push_span(spans, trimmed.unwrap_or(&code), style.with(Style::CODE));
            }
            Token::InlineMath { content, .. } => {
                push_span(spans, content, style.with(Style::CODE));
            }
            Token::InlineDiff { content, .. } => push_span(spans, content, style),
            Token::Emoji { raw, .. } => push_span(spans, raw, style),
            Token::SuperSubScript { content, .. } => {
                push_span(spans, content, style.with(Style::SMALL));
            }
            Token::FootnoteIdentifier { content, .. } => {
                let text = format!("[{content}]");
                push_span(spans, &text, style.with(Style::SMALL).with(Style::LINK));
            }
            Token::Link {
                children, anchor, ..
            }
            | Token::ReferenceLink {
                children, anchor, ..
            } => {
                let style = style.with(Style::LINK);
                if children.is_empty() {
                    push_span(spans, anchor, style);
                } else {
                    append(spans, children, style);
                }
            }
            Token::Image { alt, .. } | Token::ReferenceImage { alt, .. } => {
                push_span(spans, &format!("🖼 {alt}"), style.with(Style::MUTED));
            }
            Token::HtmlEscape { raw, .. } => {
                push_span(spans, &decode_character_reference(raw), style);
            }
            Token::AutoLinkExtension { raw, .. } => {
                push_span(spans, raw, style.with(Style::LINK));
            }
            Token::AutoLink { raw, .. } => {
                let address = raw.trim_start_matches('<').trim_end_matches('>');
                push_span(spans, address, style.with(Style::LINK));
            }
            Token::HtmlTag {
                tag, children, raw, ..
            } => match children {
                Some(children) => append(spans, children, style.with(html_style(tag))),
                None if tag.eq_ignore_ascii_case("br") => push_span(spans, "\n", style),
                None if raw.starts_with("<!--") => {}
                None => push_span(spans, raw, style.with(Style::MUTED)),
            },
            Token::SoftLineBreak { .. } => push_span(spans, " ", style),
            Token::HardLineBreak { .. } => push_span(spans, "\n", style),
            // The escaped character itself follows as text.
            Token::Backlash { .. } | Token::TailHeader { .. } => {}
            Token::Header { raw, .. }
            | Token::Hr { raw, .. }
            | Token::CodeFence { raw, .. }
            | Token::MultipleMath { raw, .. }
            | Token::ReferenceDefinition { raw, .. } => push_span(spans, raw, style),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(item: &Item) -> Vec<(&str, Style)> {
        match &item.kind {
            ItemKind::Text { spans, .. } => {
                spans.iter().map(|s| (s.text.as_str(), s.style)).collect()
            }
            _ => Vec::new(),
        }
    }

    #[test]
    fn markers_are_hidden() {
        let items = build("a **b** `c` \\* d\ne [f][x]\n\n[x]: /url\n");
        assert_eq!(items.len(), 1);
        let plain = Style::default();
        assert_eq!(
            spans(&items[0]),
            [
                ("a ", plain),
                ("b", Style::BOLD),
                (" ", plain),
                ("c", Style::CODE),
                (" * d e ", plain),
                ("f", Style::LINK),
            ]
        );
    }

    #[test]
    fn punctuation_after_emphasis_is_plain() {
        let items = build("**b**, *i*.\n");
        let plain = Style::default();
        assert_eq!(
            spans(&items[0]),
            [
                ("b", Style::BOLD),
                (", ", plain),
                ("i", Style::ITALIC),
                (".", plain)
            ]
        );
    }

    #[test]
    fn list_markers_and_indent() {
        let items = build("3. a\n4. b\n   - [x] c\n");
        let markers: Vec<_> = items.iter().filter_map(|i| i.marker.as_deref()).collect();
        assert_eq!(markers, ["3.", "4.", "☑"]);
        assert!(items[2].indent > items[1].indent);
    }

    #[test]
    fn long_code_is_split_without_losing_lines() {
        let source = format!("```\n{}```\n", "x\n".repeat(100));
        let items = build(&source);
        assert_eq!(items.len(), 3);
        let lines: usize = items
            .iter()
            .map(|i| spans(i)[0].0.split('\n').count())
            .sum();
        assert_eq!(lines, 100);
    }
}
