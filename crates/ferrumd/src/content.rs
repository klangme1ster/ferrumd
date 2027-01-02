//! Turns the block tree into a flat list of items that can be laid out independently.
//!
//! Items only remember where their text is in the source. Inline Markdown is converted when
//! an item is shaped, so large files cost little more than the part that is looked at.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use ferrumd_editor::difference;
use ferrumd_inline::features::InlineFeatures;
use ferrumd_inline::lexer::{ParseOptions, tokenize};
use ferrumd_inline::markdown_escape::{decode_character_reference, decode_markdown_string};
use ferrumd_inline::model::Token;
use ferrumd_inline::profiles::InlineProfile;
use ferrumd_inline::refs::{Labels, ReferenceDefinitionData, normalize_label};
use ferrumd_syntax::{Alert, Align, Block, BlockKind, Options, Segment, join, parse};

use crate::html::{self, Kind, Part};
use crate::images;
use crate::languages::{self, Id};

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
    /// Superscript and footnote numbers: small and raised. Subscript has `LOWERED` as well.
    pub const SMALL: Style = Style(128);
    /// Shown as written because it is not formatted, such as raw HTML.
    pub const MUTED: Style = Style(256);
    /// Below the line instead of above it, together with `SMALL`.
    pub const LOWERED: Style = Style(512);
    /// Not drawn, because an image is in its place.
    pub const HIDDEN: Style = Style(1024);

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
    /// The image this text stands for. The text is shown if the image is not.
    pub image: Option<html::Image>,
}

/// Which bytes of a shown text come from which bytes of the source. If both ranges have the
/// same length, they correspond byte by byte; otherwise only their ends do.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub shown: Range<usize>,
    pub source: Range<usize>,
}

/// A text as it is shown, with the way back to the source.
#[derive(Debug, Default)]
pub struct Shown {
    pub spans: Vec<Span>,
    /// In reading order; markers that are not shown leave gaps in the source. Empty for text
    /// that is not in the source.
    pub pieces: Vec<Piece>,
}

impl Shown {
    /// The text without its styles.
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }

    /// Shows text that is still being composed at a place in the text. It is not part of the
    /// source, so the pieces no longer fit afterwards.
    pub fn insert(&mut self, offset: usize, text: &str) {
        let mut start = 0;
        let mut index = 0;
        while let Some(span) = self.spans.get(index)
            && start + span.text.len() < offset
        {
            start += span.text.len();
            index += 1;
        }
        let composed = Span {
            text: text.to_owned(),
            style: Style::UNDERLINE,
            link: None,
            image: None,
        };
        if let Some(span) = self.spans.get_mut(index) {
            let rest = Span {
                text: span.text.split_off(offset - start),
                ..span.clone()
            };
            self.spans.splice(index + 1..index + 1, [composed, rest]);
        } else {
            self.spans.push(composed);
        }
    }
}

/// The place in the source for a place in the shown text. Where hidden markers lie between
/// two characters, `after` chooses the place behind them.
pub fn to_source(pieces: &[Piece], offset: usize, after: bool) -> Option<usize> {
    let index = if after {
        pieces.partition_point(|p| p.shown.end <= offset)
    } else {
        pieces.partition_point(|p| p.shown.end < offset)
    };
    let Some(piece) = pieces.get(index) else {
        return pieces.last().map(|p| p.source.end);
    };
    let into = offset.saturating_sub(piece.shown.start);
    Some(if piece.shown.len() == piece.source.len() {
        piece.source.start + into
    } else if into > 0 && into >= piece.shown.len() {
        piece.source.end
    } else {
        piece.source.start
    })
}

/// The place in the shown text for a place in the source, or the nearest one before it.
pub fn to_shown(pieces: &[Piece], at: usize) -> usize {
    let index = pieces.partition_point(|p| p.source.end < at);
    match pieces.get(index) {
        Some(piece) if piece.source.start <= at => {
            if piece.shown.len() == piece.source.len() {
                piece.shown.start + at - piece.source.start
            } else if at == piece.source.end {
                piece.shown.end
            } else {
                piece.shown.start
            }
        }
        _ => index.checked_sub(1).map_or(0, |i| pieces[i].shown.end),
    }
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
        /// The language it is written in, see `languages`.
        language: Id,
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
    /// HTML with nothing but text and inline elements in it.
    Html {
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
            Text::Inline { segments, .. } | Text::Html { segments, .. } => (
                Some(segments.iter().map(|s| s.end - s.start + 1).sum()),
                &[][..],
            ),
            Text::Literal { segments, .. } => (None, &segments[..]),
        };
        single
            .into_iter()
            .chain(separate.iter().map(|s| s.end - s.start))
    }

    /// The lines of the source this text is made of.
    pub fn segments(&self) -> &[Segment] {
        match self {
            Text::Plain(..) => &[],
            Text::Inline { segments, .. }
            | Text::Literal { segments, .. }
            | Text::Html { segments, .. } => segments,
        }
    }

    /// The source from the first to the last byte of the text; `None` if it is not from there.
    pub fn extent(&self) -> Option<Range<usize>> {
        let segments = self.segments();
        Some(segments.first()?.start..segments.last()?.end)
    }

    /// Follows a change of `delta` bytes in the source before this text.
    fn shift(&mut self, delta: isize) {
        if let Text::Inline { segments, .. }
        | Text::Literal { segments, .. }
        | Text::Html { segments, .. } = self
        {
            for segment in segments {
                segment.start = segment.start.wrapping_add_signed(delta);
                segment.end = segment.end.wrapping_add_signed(delta);
            }
        }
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
    /// How the lines are aligned, except in tables and code.
    pub align: Align,
    /// Bullet, number or checkbox drawn left of the first line.
    pub marker: Option<String>,
    /// Space above the item.
    pub gap: f32,
    /// Name under which `#…` links find this item.
    pub anchor: Option<Box<str>>,
    /// Where the item starts in the source.
    pub source: usize,
}

impl Item {
    /// The texts of the item: its only one, or its table cells.
    pub fn texts(&self) -> &[Text] {
        match &self.kind {
            ItemKind::Text { text, .. } => std::slice::from_ref(text),
            ItemKind::Row { cells, .. } => cells,
            ItemKind::Rule => &[],
        }
    }

    /// Follows a change of `delta` bytes in the source before this item.
    fn shift(&mut self, delta: isize) {
        self.source = self.source.wrapping_add_signed(delta);
        match &mut self.kind {
            ItemKind::Text { text, .. } => text.shift(delta),
            ItemKind::Row { cells, .. } => cells.iter_mut().for_each(|c| c.shift(delta)),
            ItemKind::Rule => {}
        }
    }
}

/// A block that is not inside another one. Parsing can start at any of them.
#[derive(Debug, Clone, PartialEq)]
struct Section {
    /// Where its first line starts.
    start: usize,
    /// Number of its first item.
    item: usize,
    /// It contains link definitions, or opens or closes HTML containers. Both matter for the
    /// rest of the document.
    defines: bool,
    /// It contains HTML blocks.
    html: bool,
    /// The HTML containers it is in.
    context: Option<Rc<Container>>,
}

/// An HTML element such as `<div align="center">` that is still open. Markdown can follow in it.
#[derive(Debug, PartialEq)]
struct Container {
    name: String,
    align: Option<Align>,
    outer: Option<Rc<Container>>,
}

/// The source of a file and the items made from it.
pub struct Document {
    source: String,
    sections: Vec<Section>,
    /// Link definitions of the whole document.
    labels: Labels,
    features: InlineFeatures,
    /// Every line break of a paragraph is shown, not only those Markdown means to be.
    pub line_breaks: bool,
    pub items: Vec<Item>,
    /// The items that are only there because of the cursor.
    extra: Option<Extra>,
}

/// An item for a line that has no text of its own but the cursor in it, or the source of an HTML
/// block.
struct Extra {
    /// Number of the first item.
    index: usize,
    /// Number of items.
    count: usize,
    /// What is shown again when the cursor leaves: a rule, the HTML, or nothing.
    hidden: Vec<Item>,
    /// It is an empty paragraph, not a line shown as written.
    blank: bool,
}

/// Which items were replaced, and by how many.
pub type Replaced = (Range<usize>, usize);

impl Document {
    /// Number of the item that stands for an empty paragraph at the cursor.
    pub fn blank(&self) -> Option<usize> {
        self.extra.as_ref().filter(|e| e.blank).map(|e| e.index)
    }

    /// Adds an item if the cursor is in a line that shows no text otherwise: a blank one, a
    /// rule or a link definition. An HTML block is shown as source while the cursor is in it.
    pub fn show_line(&mut self, cursor: usize) -> Option<Replaced> {
        if let Some((replaced, items)) = self.html_source(cursor) {
            return Some(self.show_extra(replaced, items, false));
        }
        let (index, item, blank) = self.line_item(cursor)?;
        let is_rule = |i: &Item| matches!(i.kind, ItemKind::Rule) && i.source == item.source;
        let rule = self.items.get(index).is_some_and(is_rule);
        let end = index + usize::from(rule);
        Some(self.show_extra(index..end, vec![item], blank))
    }

    /// Puts items in the place of others until `hide_line`.
    fn show_extra(&mut self, replaced: Range<usize>, items: Vec<Item>, blank: bool) -> Replaced {
        let (index, count) = (replaced.start, items.len());
        self.extra = Some(Extra {
            index,
            count,
            hidden: self.items.splice(replaced.clone(), items).collect(),
            blank,
        });
        (replaced, count)
    }

    /// Takes back what `show_line` did.
    pub fn hide_line(&mut self) -> Option<Replaced> {
        let Extra {
            index,
            count: shown,
            hidden,
            ..
        } = self.extra.take()?;
        let count = hidden.len();
        self.items.splice(index..index + shown, hidden);
        Some((index..index + shown, count))
    }

    /// If the cursor is in an HTML block that is not shown as source: the items of the section
    /// around it, and those with the source instead.
    fn html_source(&self, cursor: usize) -> Option<(Range<usize>, Vec<Item>)> {
        let after = self.sections.partition_point(|s| s.start <= cursor);
        let section = self.sections.get(after.checked_sub(1)?)?;
        if !section.html {
            return None;
        }
        let next = self.sections.get(after);
        let part = &self.source[section.start..next.map_or(self.source.len(), |s| s.start)];
        let options = Options {
            front_matter: section.start == 0,
            ..Options::all()
        };
        let replaced = section.item..next.map_or(self.items.len(), |s| s.item);
        let mut builder = Builder::new(part, replaced.start, section.context.clone());
        builder.cursor = Some(cursor - section.start);
        for block in &parse(part, &options).children {
            builder.block(block);
        }
        if !builder.unfolded {
            return None;
        }
        let mut items = builder.items;
        for item in &mut items {
            item.shift(section.start as isize);
            // Headings around the block keep their names.
            let old = &self.items[replaced.clone()];
            let same = old.iter().find(|old| old.source == item.source);
            item.anchor = same.and_then(|old| old.anchor.clone());
        }
        Some((replaced, items))
    }

    /// The Markdown text.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Converts the Markdown of a text to what is shown.
    pub fn spans(&self, text: &Text) -> Vec<Span> {
        self.shown(text, None).spans
    }

    /// Converts the Markdown of a text and keeps the way back to the source. The markers of
    /// elements at one of the source positions `touch` (both ends of the selection) are shown.
    pub fn shown(&self, text: &Text, touch: Option<(usize, usize)>) -> Shown {
        let whole = |content: String, style| {
            let shown = 0..content.len();
            Shown {
                pieces: vec![Piece {
                    source: shown.clone(),
                    shown,
                }],
                spans: vec![Span {
                    text: content,
                    style,
                    link: None,
                    image: None,
                }],
            }
        };
        let mut segments = Cow::Borrowed(text.segments());
        let writer = |joined| Writer {
            labels: &self.labels,
            source: joined,
            touch: (None, None),
            line_breaks: self.line_breaks,
            shown: Shown::default(),
            length: 0,
        };
        let mut shown = match text {
            Text::Plain(text, style) => {
                return Shown {
                    pieces: Vec::new(),
                    ..whole(text.to_string(), *style)
                };
            }
            Text::Literal { segments, style } => {
                whole(join(segments, &self.source).into_owned(), *style)
            }
            Text::Inline { profile, style, .. } => {
                // Spaces at the end are not part of a paragraph, but have to appear while
                // they are typed.
                if let (Some((_, cursor)), Some(last)) = (touch, segments.last().copied())
                    && let Some(rest) = self.source.get(last.end..cursor)
                    && !rest.is_empty()
                    && rest.bytes().all(|b| matches!(b, b' ' | b'\t' | b'#'))
                    && let Some(last) = segments.to_mut().last_mut()
                {
                    last.end = cursor;
                }
                let options = ParseOptions {
                    profile: *profile,
                    labels: Some(&self.labels),
                    features: self.features.clone(),
                };
                let joined = join(&segments, &self.source);
                let touch = touch.map(|(a, b)| (to_joined(&segments, a), to_joined(&segments, b)));
                let mut writer = writer(&joined);
                writer.touch = touch.unwrap_or_default();
                writer.append(&tokenize(&joined, &options), *style, None);
                writer.shown
            }
            Text::Html { segments, style } => {
                let joined = join(segments, &self.source);
                let mut writer = writer(&joined);
                writer.html(*style);
                writer.shown
            }
        };
        shown.pieces = from_joined(&segments, &shown.pieces);
        // An empty text still has a place in the source.
        if shown.pieces.is_empty()
            && let Some(first) = segments.first()
        {
            shown.pieces.push(Piece {
                shown: 0..0,
                source: first.start..first.start,
            });
        }
        shown
    }

    /// Looks for elements in a text with `find`, which gets its tokens and the place of the
    /// source range `part`. The ranges it returns are changed to places in the source.
    pub fn token_ranges<const N: usize>(
        &self,
        text: &Text,
        part: &Range<usize>,
        find: impl FnOnce(&[Token], &Range<usize>) -> Option<[Range<usize>; N]>,
    ) -> Option<[Range<usize>; N]> {
        let Text::Inline { profile, .. } = text else {
            return None;
        };
        let segments = text.segments();
        let joined = join(segments, &self.source);
        let place = to_joined(segments, part.start)?..to_joined(segments, part.end)?;
        let options = ParseOptions {
            profile: *profile,
            labels: Some(&self.labels),
            features: self.features.clone(),
        };
        let found = find(&tokenize(&joined, &options), &place)?;
        Some(found.map(|range| {
            let piece = Piece {
                shown: range.clone(),
                source: range,
            };
            let pieces = from_joined(segments, &[piece]);
            let ends = pieces.first().zip(pieces.last());
            ends.map_or(0..0, |(a, b)| a.source.start..b.source.end)
        }))
    }

    /// Takes over a changed text. Only the sections around the change are parsed again.
    /// Returns which items were replaced and how many there are instead, `None` if everything
    /// is new. What `show_line` added must be hidden before.
    pub fn update(&mut self, text: &str) -> Option<(Range<usize>, usize)> {
        let update = self.update_part(text);
        if update.is_none() {
            *self = Document {
                line_breaks: self.line_breaks,
                ..build(text.to_owned())
            };
        }
        update
    }

    /// See `update`; `None` if the change can matter for the whole document.
    fn update_part(&mut self, text: &str) -> Option<(Range<usize>, usize)> {
        let (start, old_end, new_end) = difference(&self.source, text);
        if start == old_end && start == new_end {
            return Some((0..0, 0));
        }
        let delta = new_end as isize - old_end as isize;
        let sections = &self.sections;
        // From the last section that starts on an earlier line. Whether a line starts a
        // section can depend on the next one, so go on up to a blank line.
        let line = line_start(&self.source, start);
        let mut first = sections
            .partition_point(|s| s.start < line)
            .saturating_sub(1);
        while first > 0
            && !line_before(&self.source, sections[first].start)
                .trim()
                .is_empty()
        {
            first -= 1;
        }
        let from = if first == 0 { 0 } else { sections[first].start };
        // Up to where an old section starts at the same place again.
        let options = Options {
            front_matter: from == 0,
            ..Options::all()
        };
        let mut next = sections.partition_point(|s| s.start <= old_end);
        let mut ahead = 1;
        let mut blocks = loop {
            let stop = sections
                .get(next + ahead)
                .map_or(text.len(), |s| s.start.wrapping_add_signed(delta));
            let part = &text[from..stop];
            let mut blocks = parse(part, &options).children;
            let Some(section) = sections.get(next) else {
                break blocks;
            };
            let same = section.start.wrapping_add_signed(delta) - from;
            let found = blocks
                .iter()
                .position(|b| line_start(part, b.span.start) == same);
            if let Some(found) = found {
                blocks.truncate(found);
                break blocks;
            }
            next = (next + ahead).min(sections.len());
            ahead *= 2;
        };
        if sections[first..next].iter().any(|s| s.defines) {
            return None;
        }

        let item = |section: usize| {
            let section = sections.get(section);
            section.map_or(self.items.len(), |s| s.item)
        };
        let replaced = item(first)..item(next);
        let part = &text[from..];
        let context = sections.get(first).and_then(|s| s.context.clone());
        let (mut items, mut fresh) = convert(part, &mut blocks, replaced.start, context);
        // The first item of a document has no space above it.
        let first_changes = replaced.start == 0 && (replaced.is_empty() || items.is_empty());
        if fresh.iter().any(|s| s.defines) || first_changes {
            return None;
        }
        for item in &mut items {
            item.shift(from as isize);
        }
        for section in &mut fresh {
            section.start += from;
        }
        let count = items.len();
        let grown = count as isize - replaced.len() as isize;
        for section in &mut self.sections[next..] {
            section.start = section.start.wrapping_add_signed(delta);
            section.item = section.item.wrapping_add_signed(grown);
        }
        if delta != 0 {
            for item in &mut self.items[replaced.end..] {
                item.shift(delta);
            }
        }
        self.sections.splice(first..next, fresh);
        self.source.clear();
        self.source.push_str(text);
        let is_heading = |item: &Item| {
            matches!(
                item.kind,
                ItemKind::Text {
                    role: Role::Heading(_),
                    ..
                }
            )
        };
        let old = self.items.splice(replaced.clone(), items);
        let headings = old.filter(is_heading).count() > 0;
        if headings
            || self.items[replaced.start..replaced.start + count]
                .iter()
                .any(is_heading)
        {
            self.name_headings();
        }
        Some((replaced, count))
    }

    /// Gives every heading the name GitHub gives it, unique within the document.
    fn name_headings(&mut self) {
        // How often each name has been used.
        let mut used: HashMap<String, usize> = HashMap::new();
        for item in &mut self.items {
            let ItemKind::Text {
                text,
                role: Role::Heading(_),
            } = &item.kind
            else {
                continue;
            };
            let source = join(text.segments(), &self.source);
            let heading = match text {
                Text::Html { .. } => html::plain(&source),
                _ => strip_markers(&source),
            };
            let base = slug(&decode_markdown_string(&heading));
            let used = used.entry(base.clone()).or_insert(0);
            let name = match *used {
                0 => base,
                n => format!("{base}-{n}"),
            };
            *used += 1;
            item.anchor = Some(name.into());
        }
    }
}

/// Where the line with the byte `at` starts.
pub fn line_start(text: &str, at: usize) -> usize {
    let bytes = &text.as_bytes()[..at];
    let end = bytes.iter().rposition(|b| matches!(b, b'\n' | b'\r'));
    end.map_or(0, |i| i + 1)
}

/// The line in front of the one that starts at `at`, empty if there is none.
pub fn line_above(text: &str, at: usize) -> Range<usize> {
    let before = &text[..at];
    let before = before.strip_suffix('\n').unwrap_or(before);
    let before = before.strip_suffix('\r').unwrap_or(before);
    line_start(before, before.len())..before.len()
}

/// The text of the line in front of the one that starts at `at`.
pub fn line_before(text: &str, at: usize) -> &str {
    &text[line_above(text, at)]
}

/// The place of a source position in the joined lines, `None` outside of them.
fn to_joined(segments: &[Segment], at: usize) -> Option<usize> {
    let mut start = 0;
    for segment in segments {
        let text = start + usize::from(segment.pad);
        if (segment.start..=segment.end).contains(&at) {
            return Some(text + at - segment.start);
        }
        start = text + segment.end - segment.start + 1;
    }
    None
}

/// Changes pieces that refer to the joined lines so that they refer to the source itself.
fn from_joined(segments: &[Segment], pieces: &[Piece]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
    let mut add = |shown: Range<usize>, source: Range<usize>| match out.last_mut() {
        Some(last)
            if last.shown.end == shown.start
                && last.source.end == source.start
                && last.shown.len() == last.source.len()
                && shown.len() == source.len() =>
        {
            last.shown.end = shown.end;
            last.source.end = source.end;
        }
        _ => out.push(Piece { shown, source }),
    };
    // The current segment and where its line starts and ends in the joined lines.
    let mut index = 0;
    let mut line = segments.first().map_or(0..0, |s| 0..joined_length(s));
    for piece in pieces {
        let exact = piece.shown.len() == piece.source.len();
        let mut at = piece.source.start;
        let mut whole: Option<Range<usize>> = None;
        while let Some(segment) = segments.get(index) {
            if at > line.end {
                index += 1;
                let length = segments.get(index).map_or(0, joined_length);
                line = line.end + 1..line.end + 1 + length;
                continue;
            }
            let text = line.start + usize::from(segment.pad);
            // The rest of the line, or its line break together with all that is left out of
            // the text up to the next line.
            let (to, source) = if at < text {
                (piece.source.end.min(text), segment.start..segment.start)
            } else if at < line.end || piece.source.is_empty() {
                let to = piece.source.end.min(line.end);
                let start = segment.start + at - text;
                (to, start..start + to - at)
            } else {
                let next = segments.get(index + 1);
                (at + 1, segment.end..next.map_or(segment.end, |n| n.start))
            };
            if exact {
                let shown = piece.shown.start + at - piece.source.start;
                add(shown..shown + to - at, source.clone());
            }
            whole = Some(whole.map_or(source.start, |w| w.start)..source.end);
            at = to;
            if at >= piece.source.end {
                break;
            }
        }
        if let (false, Some(source)) = (exact, whole) {
            add(piece.shown.clone(), source);
        }
    }
    out
}

/// Bytes of a segment in the joined lines, without the line break.
fn joined_length(segment: &Segment) -> usize {
    usize::from(segment.pad) + segment.end - segment.start
}

/// Walks the block tree and collects items; most fields are the state at the current block.
struct Builder<'a> {
    source: &'a str,
    items: Vec<Item>,
    /// Items of the document before the first one here.
    before: usize,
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
    /// The innermost open HTML container.
    context: Option<Rc<Container>>,
    /// An HTML block with this position in it is shown as source.
    cursor: Option<usize>,
    /// Set if that made a difference.
    unfolded: bool,
}

/// The state around an open HTML element, which its end brings back.
struct Frame {
    name: String,
    indent: f32,
    bars: usize,
    list_depth: usize,
    tight: bool,
    context: Option<Rc<Container>>,
    role: Role,
    style: Style,
    /// The number of the next entry, in ordered lists.
    number: Option<u64>,
}

/// Converts blocks that are not inside others to items; `before` counts those in front of
/// them. Each block is freed once its items exist, so that the two do not add up.
fn convert(
    source: &str,
    blocks: &mut Vec<Block>,
    before: usize,
    context: Option<Rc<Container>>,
) -> (Vec<Item>, Vec<Section>) {
    let mut builder = Builder::new(source, before, context);
    let mut sections = Vec::with_capacity(blocks.len());
    for block in std::mem::take(blocks) {
        let mut section = Section {
            start: line_start(source, block.span.start),
            item: before + builder.items.len(),
            defines: contains(&block, &|kind| {
                matches!(kind, BlockKind::LinkReferenceDefinition { .. })
            }),
            html: contains(&block, &|kind| *kind == BlockKind::HtmlBlock),
            context: builder.context.clone(),
        };
        builder.block(&block);
        section.defines |= section.context != builder.context;
        sections.push(section);
    }
    (builder.items, sections)
}

/// Whether a block or one inside it is of a kind.
fn contains(block: &Block, wanted: &dyn Fn(&BlockKind) -> bool) -> bool {
    wanted(&block.kind) || block.children.iter().any(|b| contains(b, wanted))
}

/// Parses `source` and prepares it for display.
pub fn build(source: String) -> Document {
    let mut block = parse(&source, &Options::all());
    let mut labels = Labels::new();
    collect_labels(&block, &mut labels);
    let (mut items, sections) = convert(&source, &mut block.children, 0, None);
    items.shrink_to_fit();
    let mut document = Document {
        source,
        sections,
        labels,
        features: InlineFeatures {
            footnote: true,
            tex_math_gfm: true,
            highlight_syntax: true,
            ..InlineFeatures::default()
        },
        line_breaks: false,
        items,
        extra: None,
    };
    document.name_headings();
    document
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

/// The name GitHub derives from the text of a heading.
fn slug(heading: &str) -> String {
    heading
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c => c.is_alphanumeric().then_some(c),
        })
        .collect()
}

/// The marker of an unordered list, by its level from 1.
fn bullet(level: usize) -> String {
    ["•", "◦", "▪"][level.saturating_sub(1) % 3].to_owned()
}

/// The end of the line in which a block without text starts: where its text would be.
fn empty_text(source: &str, block: &Block) -> Segment {
    let rest = &source[block.span.start..];
    let end = block.span.start + rest.find(['\n', '\r']).unwrap_or(rest.len());
    Segment {
        start: end,
        end,
        pad: 0,
    }
}

impl<'a> Builder<'a> {
    /// A builder without items; see the fields.
    fn new(source: &'a str, before: usize, context: Option<Rc<Container>>) -> Self {
        Builder {
            source,
            items: Vec::new(),
            before,
            anchor: None,
            position: 0,
            indent: 0.0,
            bars: Vec::new(),
            marker: None,
            list_depth: 0,
            tight: false,
            context,
            cursor: None,
            unfolded: false,
        }
    }

    /// Adds an item with the current indentation, bars, marker and anchor.
    fn push(&mut self, kind: ItemKind, gap: f32) {
        let first = self.before + self.items.len() == 0;
        let gap = if first { 0.0 } else { gap };
        let mut context = self.context.as_deref();
        while let Some(outer) = context.filter(|c| c.align.is_none()) {
            context = outer.outer.as_deref();
        }
        // Text beside a marker stays there.
        let align = context
            .and_then(|c| c.align)
            .filter(|_| self.marker.is_none() && self.list_depth == 0);
        self.items.push(Item {
            kind,
            align: align.unwrap_or(Align::None),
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

    /// Adds text that is shown as written, in pieces that can be laid out one by one.
    fn literal(&mut self, segments: &[Segment], style: Style, language: Id, gap: f32) {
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
            let role = Role::Code {
                first,
                last,
                language,
            };
            self.text(text, role, gap);
            (gap, first) = (0.0, false);
            if last {
                break;
            }
        }
    }

    /// Converts the blocks inside `block`.
    fn children(&mut self, block: &Block) {
        // HTML that is opened inside a quote or list ends with it.
        let context = self.context.clone();
        for child in &block.children {
            self.block(child);
        }
        self.context = context;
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
                // Not where the line with the kind of an alert is.
                self.position = block.text.first().map_or(self.position, |s| s.start);
                self.text(inline(Style::default()), Role::Body, self.gap());
            }
            BlockKind::Heading { level, .. } => {
                self.text(inline(Style::BOLD), Role::Heading(*level), 26.0);
            }
            BlockKind::ThematicBreak => self.push(ItemKind::Rule, 18.0),
            BlockKind::CodeBlock { info, .. } => {
                let info = self.source.get(info.clone()).unwrap_or_default();
                let language = languages::of_info(info);
                self.literal(&block.text, Style::default(), language, self.gap());
            }
            BlockKind::MathBlock => self.literal(&block.text, Style::MUTED, 0, self.gap()),
            BlockKind::HtmlBlock => self.html(block),
            BlockKind::FrontMatter => self.literal(&block.text, Style::MUTED, 0, 0.0),
            BlockKind::BlockQuote { alert } => self.quote(block, *alert),
            BlockKind::List { start, tight, .. } => self.list(block, *start, *tight),
            BlockKind::FootnoteDefinition { label } => {
                self.marker = Some(format!("{label}."));
                self.anchor = Some(format!("fn-{label}").into());
                self.indent += INDENT;
                self.children(block);
                self.finish_marker(block);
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

    /// A list item or footnote without any content still shows its marker.
    fn finish_marker(&mut self, block: &Block) {
        if self.marker.is_some() {
            self.position = block.span.start;
            let empty = Text::Inline {
                segments: [empty_text(self.source, block)].into(),
                profile: InlineProfile::Inline,
                style: Style::default(),
            };
            self.text(empty, Role::Body, self.gap());
        }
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
                (None, None) => bullet(self.list_depth),
            });
            let before = self.items.len();
            self.children(item);
            self.finish_marker(item);
            // A tight list still keeps its distance from the text above it.
            if index == 0
                && self.list_depth == 1
                && self.before + before > 0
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

/// The part `range` of the joined lines of `segments`, without lines that are left out entirely.
fn cut(segments: &[Segment], range: &Range<usize>) -> Box<[Segment]> {
    let mut out = Vec::new();
    let mut start = 0;
    for segment in segments {
        let pad = usize::from(segment.pad);
        let end = start + joined_length(segment);
        if start <= range.end && range.start <= end {
            let from = range.start.max(start) - start;
            let to = range.end.min(end) - start;
            out.push(Segment {
                start: segment.start + from.saturating_sub(pad),
                end: segment.start + to.saturating_sub(pad),
                pad: pad.min(to).saturating_sub(from) as u8,
            });
        }
        start = end + 1;
    }
    out.into()
}

/// The pieces of an HTML block with their places in the joined lines.
type Parts<'a> = [(Range<usize>, Part<'a>)];

/// HTML blocks.
impl Builder<'_> {
    /// Converts an HTML block to what a browser would show, or to its source if it is not simple
    /// enough or the cursor is in it.
    fn html(&mut self, block: &Block) {
        let text = join(&block.text, self.source);
        let count = self.items.len();
        let (indent, bars, depth, tight) =
            (self.indent, self.bars.clone(), self.list_depth, self.tight);
        let (marker, context) = (self.marker.clone(), self.context.clone());
        let done = html::read(&text).and_then(|parts| self.html_blocks(&text, &parts, &block.text));
        let ends = block.text.first().zip(block.text.last());
        let inside = |at: usize| ends.is_some_and(|(a, b)| (a.start..=b.end).contains(&at));
        let unfold = self.cursor.is_some_and(inside);
        if done.is_some() && !unfold {
            return;
        }
        self.items.truncate(count);
        (self.indent, self.bars, self.list_depth, self.tight) = (indent, bars, depth, tight);
        self.marker = marker;
        if done.is_some() {
            // What follows stays as it is.
            self.unfolded = true;
        } else {
            self.context = context;
        }
        self.position = block.span.start;
        self.literal(&block.text, Style::MUTED, 0, self.gap());
    }

    /// Leaves a container, if it is open.
    fn leave(&mut self, name: &str) {
        let mut inner = self.context.clone();
        while let Some(container) = inner {
            if container.name == name {
                self.context = container.outer.clone();
                return;
            }
            inner = container.outer.clone();
        }
    }

    /// Enters a container.
    fn enter(&mut self, name: &str, align: Option<Align>) {
        self.context = Some(Rc::new(Container {
            name: name.to_owned(),
            align,
            outer: self.context.take(),
        }));
    }

    /// Adds the inline content `run` as an item.
    fn html_text(
        &mut self,
        segments: &[Segment],
        run: &Range<usize>,
        (role, style): (Role, Style),
        gap: f32,
    ) {
        let segments = cut(segments, run);
        self.position = segments.first().map_or(self.position, |s| s.start);
        self.text(Text::Html { segments, style }, role, gap);
    }

    /// Adds items for the pieces of an HTML block. `None` if it cannot be shown; the caller has
    /// to clean up then.
    fn html_blocks(&mut self, text: &str, parts: &Parts, segments: &[Segment]) -> Option<()> {
        let mut frames: Vec<Frame> = Vec::new();
        // Inline content that is not an item yet, and whether there is anything to see in it.
        let (mut run, mut visible) = (None::<Range<usize>>, false);
        let (mut role, mut style) = (Role::Body, Style::default());
        // The next item is the first one of a list.
        let mut list_starts = false;
        let mut index = 0;
        while let Some((range, part)) = parts.get(index) {
            index += 1;
            let is_block = match part {
                Part::Open(name, _) | Part::Close(name) => html::kind(name) != Kind::Inline,
                _ => false,
            };
            if !is_block {
                let blank = match part {
                    Part::Text => text[range.clone()].trim().is_empty(),
                    Part::Open(name, _) => name != "img",
                    _ => true,
                };
                visible |= !blank;
                let begins = !matches!(part, Part::Text | Part::Comment) || !blank;
                match &mut run {
                    Some(run) => run.end = range.end,
                    None if begins => run = Some(range.clone()),
                    None => {}
                }
                continue;
            }
            if let Some(run) = run.take()
                && std::mem::take(&mut visible)
            {
                let gap = match role {
                    Role::Heading(_) => 26.0,
                    _ if std::mem::take(&mut list_starts) => 14.0,
                    _ => self.gap(),
                };
                self.html_text(segments, &run, (role, style), gap);
            }
            match part {
                Part::Open(name, tag) => {
                    // A paragraph ends where the next block starts.
                    if self.context.as_ref().is_some_and(|c| c.name == "p") {
                        self.leave("p");
                    }
                    let align = html::align(name, tag);
                    if html::kind(name) == Kind::Container {
                        self.enter(name, align);
                        continue;
                    }
                    if name == "li" && frames.last().is_some_and(|f| f.name == "li") {
                        self.close_frame(&mut frames, "li", &mut role, &mut style)?;
                    }
                    let number = html::attribute(tag, "start").and_then(|n| n.parse().ok());
                    let frame = Frame {
                        name: name.clone(),
                        indent: self.indent,
                        bars: self.bars.len(),
                        list_depth: self.list_depth,
                        tight: self.tight,
                        context: self.context.clone(),
                        role,
                        style,
                        number: (name == "ol").then_some(number.unwrap_or(1)),
                    };
                    match name.as_str() {
                        "hr" => {
                            self.position = cut(segments, range).first()?.start;
                            self.push(ItemKind::Rule, 18.0);
                            continue;
                        }
                        "table" | "pre" => {
                            let length = parts[index..]
                                .iter()
                                .position(|(_, p)| matches!(p, Part::Close(n) if n == name))?;
                            let inner = &parts[index..index + length];
                            index += length + 1;
                            if name == "table" {
                                self.html_table(text, inner, segments)?;
                            } else {
                                self.html_code(text, inner, segments)?;
                            }
                            continue;
                        }
                        "ul" | "ol" => {
                            list_starts = self.list_depth == 0;
                            self.list_depth += 1;
                            self.indent += INDENT;
                            self.tight = true;
                        }
                        "li" => {
                            let list = frames.last_mut()?;
                            self.marker = Some(match (&mut list.number, list.name.as_str()) {
                                (Some(number), _) => {
                                    *number = number.saturating_add(1);
                                    format!("{}.", *number - 1)
                                }
                                (None, "ul") => bullet(self.list_depth),
                                _ => return None,
                            });
                        }
                        "blockquote" => {
                            self.bars.push(Bar {
                                x: self.indent,
                                alert: None,
                                first: true,
                            });
                            self.indent += 20.0;
                            self.tight = false;
                        }
                        "summary" => {
                            self.marker = Some("▾".to_owned());
                            self.indent += 20.0;
                            style = style.with(Style::BOLD);
                        }
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                            role = Role::Heading(name.as_bytes()[1] - b'0');
                            style = style.with(Style::BOLD);
                            self.enter(name, align);
                        }
                        // Parts of tables outside of one.
                        _ => return None,
                    }
                    frames.push(frame);
                }
                Part::Close(name) if html::kind(name) == Kind::Container => self.leave(name),
                Part::Close(name) => {
                    self.close_frame(&mut frames, name, &mut role, &mut style)?;
                }
                _ => {}
            }
        }
        if let Some(run) = run.filter(|_| visible) {
            self.html_text(segments, &run, (role, style), self.gap());
        }
        // Markdown that follows is a paragraph of its own. Other elements have to be complete.
        while self.context.as_ref().is_some_and(|c| c.name == "p") {
            self.leave("p");
        }
        frames.is_empty().then_some(())
    }

    /// Goes back to the state around an element; `None` if it is not open.
    fn close_frame(
        &mut self,
        frames: &mut Vec<Frame>,
        name: &str,
        role: &mut Role,
        style: &mut Style,
    ) -> Option<()> {
        let index = frames.iter().rposition(|f| f.name == name)?;
        let frame = frames.drain(index..).next()?;
        (self.indent, self.list_depth, self.tight) = (frame.indent, frame.list_depth, frame.tight);
        self.bars.truncate(frame.bars);
        self.context = frame.context;
        (*role, *style) = (frame.role, frame.style);
        // An entry without content is not shown.
        self.marker = None;
        Some(())
    }

    /// Adds the content of `<pre>`, if there are no tags and references in it.
    fn html_code(&mut self, text: &str, parts: &Parts, segments: &[Segment]) -> Option<()> {
        let is_wrapper =
            |part: &Part| matches!(part, Part::Open(n, _) | Part::Close(n) if n == "code");
        let mut texts = parts.iter().filter(|(_, part)| !is_wrapper(part));
        let (range, part) = texts.next()?;
        if *part != Part::Text || texts.next().is_some() || text[range.clone()].contains('&') {
            return None;
        }
        // Line breaks beside the tags do not count.
        let content = &text[range.clone()];
        let start = range.start + usize::from(content.starts_with('\n'));
        let end = range.end - usize::from(content.ends_with('\n') && start < range.end);
        self.literal(
            &cut(segments, &(start..end)),
            Style::default(),
            0,
            self.gap(),
        );
        Some(())
    }

    /// Adds the rows of a table. Its cells may only have inline content and paragraphs.
    fn html_table(&mut self, text: &str, parts: &Parts, segments: &[Segment]) -> Option<()> {
        /// A cell while its end is not known.
        struct Cell {
            range: Range<usize>,
            align: Align,
            header: bool,
            /// Characters it needs, roughly.
            width: f32,
        }
        let mut rows: Vec<(Option<Align>, Vec<Cell>)> = Vec::new();
        let mut inside = false;
        for (range, part) in parts {
            match part {
                Part::Open(name, tag) => match (name.as_str(), html::kind(name)) {
                    ("tr", _) => {
                        inside = false;
                        rows.push((html::align(name, tag), Vec::new()));
                    }
                    ("td" | "th", _) => {
                        let merged = |name| html::attribute(tag, name).is_some_and(|n| n != "1");
                        if merged("colspan") || merged("rowspan") {
                            return None;
                        }
                        let header = name == "th";
                        let (row, cells) = rows.last_mut()?;
                        let own = html::align(name, tag).or(*row);
                        cells.push(Cell {
                            range: range.end..range.end,
                            align: own.unwrap_or(if header { Align::Center } else { Align::None }),
                            header,
                            width: 0.0,
                        });
                        inside = true;
                        continue;
                    }
                    ("thead" | "tbody" | "tfoot" | "colgroup" | "col", _) => inside = false,
                    (_, Kind::Structure) => return None,
                    _ => {
                        let cell = rows.last_mut().filter(|_| inside)?.1.last_mut()?;
                        if let Some(align) = html::align(name, tag)
                            && html::kind(name) == Kind::Container
                        {
                            cell.align = align;
                        }
                        if name == "img" {
                            cell.width += match html::image(tag).and_then(|(i, _)| i.width) {
                                Some(html::Length::Pixels(pixels)) => pixels / 8.0,
                                _ => 20.0,
                            };
                        }
                    }
                },
                Part::Close(name) if html::kind(name) == Kind::Structure => inside = false,
                Part::Text => {
                    let length = text[range.clone()].trim().chars().count();
                    match rows.last_mut().filter(|_| inside) {
                        Some((_, cells)) => cells.last_mut()?.width += length as f32,
                        None if length > 0 => return None,
                        None => {}
                    }
                }
                _ => {}
            }
            if inside && let Some(cell) = rows.last_mut().and_then(|(_, cells)| cells.last_mut()) {
                cell.range.end = range.end;
            }
        }
        rows.retain(|(_, cells)| !cells.is_empty());
        let columns = rows.iter().map(|(_, cells)| cells.len()).max()?;
        let mut weights = vec![3.0f32; columns];
        for (weight, cell) in rows.iter().flat_map(|(_, cells)| (0..).zip(cells)) {
            let weight: &mut f32 = &mut weights[weight];
            *weight = weight.max(cell.width.min(40.0));
        }
        let weights: Rc<[f32]> = weights.into();
        let mut gap = self.gap();
        for (_, cells) in rows {
            let aligns = cells.iter().map(|c| c.align).collect();
            let header = cells.iter().all(|c| c.header);
            let cells: Vec<Text> = cells
                .iter()
                .map(|cell| Text::Html {
                    segments: cut(segments, &cell.range),
                    style: if cell.header {
                        Style::BOLD
                    } else {
                        Style::default()
                    },
                })
                .collect();
            let start = cells.first().and_then(Text::extent)?.start;
            self.position = start;
            let kind = ItemKind::Row {
                cells,
                aligns,
                weights: weights.clone(),
                header,
            };
            self.push(kind, gap);
            gap = 0.0;
        }
        Some(())
    }
}

/// The style an HTML element gives its content.
fn html_style(tag: &str) -> Style {
    match tag.to_ascii_lowercase().as_str() {
        "b" | "strong" => Style::BOLD,
        "i" | "em" | "cite" | "dfn" | "var" => Style::ITALIC,
        "u" | "ins" => Style::UNDERLINE,
        "s" | "del" | "strike" => Style::STRIKE,
        "code" | "kbd" | "samp" | "tt" => Style::CODE,
        "mark" => Style::MARK,
        "sup" => Style::SMALL,
        "sub" => Style::SMALL.with(Style::LOWERED),
        "a" => Style::LINK,
        _ => Style::default(),
    }
}

/// Turns inline tokens into spans.
struct Writer<'a> {
    labels: &'a Labels,
    /// The text the tokens were made from.
    source: &'a str,
    /// Places in it at which markers are shown.
    touch: (Option<usize>, Option<usize>),
    /// See `Document::line_breaks`.
    line_breaks: bool,
    shown: Shown,
    /// Bytes written so far.
    length: usize,
}

impl Writer<'_> {
    /// Adds text that stands for the bytes `from` of the source, joining it with the last span
    /// if both look the same.
    fn push(&mut self, text: &str, style: Style, link: Option<&Rc<str>>, from: Range<usize>) {
        self.add(text, style, link, None, from);
    }

    /// See `push`; with `image`, the text stands for the image at this address.
    fn add(
        &mut self,
        text: &str,
        style: Style,
        link: Option<&Rc<str>>,
        image: Option<html::Image>,
        from: Range<usize>,
    ) {
        if text.is_empty() {
            return;
        }
        self.shown.pieces.push(Piece {
            shown: self.length..self.length + text.len(),
            source: from,
        });
        self.length += text.len();
        match self.shown.spans.last_mut() {
            Some(last)
                if last.style == style
                    && last.link.as_ref() == link
                    && last.image.is_none()
                    && image.is_none() =>
            {
                last.text.push_str(text);
            }
            _ => self.shown.spans.push(Span {
                text: text.to_owned(),
                style,
                link: link.cloned(),
                image,
            }),
        }
    }

    /// Adds a part of the source as it is written.
    fn raw(&mut self, style: Style, link: Option<&Rc<str>>, from: Range<usize>) {
        let source = self.source;
        self.push(&source[from.clone()], style, link, from);
    }

    /// Whether the cursor is in or beside a part of the source.
    fn touches(&self, range: &Range<usize>) -> bool {
        let inside =
            |at: Option<usize>| at.is_some_and(|at| (range.start..=range.end).contains(&at));
        inside(self.touch.0) || inside(self.touch.1)
    }

    /// The target of a link definition.
    fn reference(&self, label: &str) -> Option<Rc<str>> {
        let found = self.labels.get(&normalize_label(label))?;
        Some(found.href.as_str().into())
    }

    /// Adds the content of an element, with its markers if the cursor is there.
    fn element(
        &mut self,
        range: Range<usize>,
        children: &[Token],
        style: Style,
        link: Option<&Rc<str>>,
    ) {
        let (Some(first), Some(last)) = (children.first(), children.last()) else {
            if self.touches(&range) {
                self.raw(style.with(Style::MUTED), link, range);
            }
            return;
        };
        let shown = self.touches(&range);
        let content = first.range().start..last.range().end;
        if shown {
            self.raw(Style::MUTED, None, range.start..content.start);
        }
        self.append(children, style, link);
        if shown {
            self.raw(Style::MUTED, None, content.end..range.end);
        }
    }

    /// Adds the text of a link, or its address if it has none.
    fn link_text(
        &mut self,
        range: Range<usize>,
        children: &[Token],
        anchor: &str,
        style: Style,
        target: &Rc<str>,
    ) {
        let style = style.with(Style::LINK);
        if children.is_empty() && !self.touches(&range) {
            self.push(anchor, style, Some(target), range);
        } else {
            self.element(range, children, style, Some(target));
        }
    }

    /// Adds an element without inner structure: `content` with `style`, or everything as it is
    /// written if the cursor is there. `markers` are the bytes before and behind the content.
    fn atom(
        &mut self,
        range: Range<usize>,
        markers: (usize, usize),
        content: &str,
        style: Style,
        link: Option<&Rc<str>>,
    ) {
        let inner = range.start + markers.0..range.end.saturating_sub(markers.1);
        if self.touches(&range) {
            self.raw(Style::MUTED, None, range.start..inner.start);
            self.raw(style, link, inner.start..inner.end);
            self.raw(Style::MUTED, None, inner.end..range.end);
        } else if content.len() == inner.len() {
            self.push(content, style, link, inner);
        } else {
            self.push(content, style, link, range);
        }
    }

    /// Adds an image as its description, behind its source if the cursor is there.
    fn image(
        &mut self,
        range: Range<usize>,
        alt: &str,
        image: Option<html::Image>,
        style: Style,
        link: Option<&Rc<str>>,
    ) {
        let style = style.with(Style::MUTED);
        let image = image.filter(|image| images::is_local(&image.address));
        if !self.touches(&range) {
            self.add(&format!("🖼 {alt}"), style, link, image, range);
            return;
        }
        self.raw(style, link, range.clone());
        if image.is_some() {
            self.add("🖼", style, link, image, range.end..range.end);
        }
    }

    /// Appends the visible text of the source, which is HTML without blocks. As usual there, all
    /// spaces and line breaks in a row count as one space.
    fn html(&mut self, base: Style) {
        let source = self.source;
        // The open elements with the style and link around them.
        let mut open: Vec<(String, Style, Option<Rc<str>>)> = Vec::new();
        let (mut style, mut link) = (base, None);
        // A space and line breaks that are only shown if something follows.
        type Space = (Range<usize>, Style, Option<Rc<str>>);
        let mut space: Option<Space> = None;
        let mut breaks: Vec<usize> = Vec::new();
        let mut line_is_empty = true;
        for (range, part) in html::scan(source) {
            match part {
                Part::Text | Part::Other => {
                    let mut at = range.start;
                    while at < range.end {
                        let rest = &source[at..range.end];
                        let word = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
                        if word.len() < rest.len() {
                            let end = range.end - word.len();
                            // It looks like the text it was written in.
                            space.get_or_insert_with(|| (at..end, style, link.clone()));
                            at = end;
                            continue;
                        }
                        let space = space.take().filter(|_| !line_is_empty);
                        self.spaces(&mut breaks, space);
                        line_is_empty = false;
                        if let Some((length, meaning)) = html::reference(rest) {
                            self.push(&meaning, style, link.as_ref(), at..at + length);
                            at += length;
                            continue;
                        }
                        let first = rest.chars().next().map_or(0, char::len_utf8);
                        let end = rest[first..]
                            .find(|c: char| c.is_ascii_whitespace() || c == '&')
                            .map_or(rest.len(), |end| first + end);
                        self.push(&rest[..end], style, link.as_ref(), at..at + end);
                        at += end;
                    }
                }
                Part::Open(name, _) if name == "br" => {
                    breaks.push(range.end);
                    (space, line_is_empty) = (None, true);
                }
                Part::Open(name, tag) if name == "img" => {
                    if let Some((image, alt)) = html::image(tag) {
                        let space = space.take().filter(|_| !line_is_empty);
                        self.spaces(&mut breaks, space);
                        line_is_empty = false;
                        self.image(range, &alt, Some(image), style, link.as_ref());
                    }
                }
                Part::Open(name, tag) if html::kind(&name) == Kind::Inline => {
                    if matches!(name.as_str(), "source" | "wbr") {
                        continue;
                    }
                    let target = (name == "a")
                        .then(|| html::attribute(tag, "href"))
                        .flatten();
                    let around = (style, link.clone());
                    // Without an address it is only a target for links.
                    if name != "a" || target.is_some() {
                        style = style.with(html_style(&name));
                    }
                    link = target.map(Into::into).or(link);
                    open.push((name, around.0, around.1));
                }
                Part::Close(name) if html::kind(&name) == Kind::Inline => {
                    if let Some(index) = open.iter().rposition(|(n, ..)| *n == name) {
                        (_, style, link) = open.swap_remove(index);
                        open.truncate(index);
                    }
                }
                // Paragraphs in a table cell.
                Part::Open(..) | Part::Close(_) if !line_is_empty => {
                    breaks.push(range.end);
                    (space, line_is_empty) = (None, true);
                }
                Part::Open(..) | Part::Close(_) | Part::Comment => {}
            }
        }
    }

    /// Adds the line breaks in front of a word in HTML, and one space for all the space there.
    fn spaces(
        &mut self,
        breaks: &mut Vec<usize>,
        space: Option<(Range<usize>, Style, Option<Rc<str>>)>,
    ) {
        for at in breaks.drain(..) {
            self.push("\n", Style::default(), None, at..at);
        }
        if let Some((space, style, link)) = space {
            // Only what looks the same corresponds byte by byte.
            let is_tab = self.source[space.clone()] == *"\t";
            let from = if is_tab { space.end } else { space.start }..space.end;
            self.push(" ", style, link.as_ref(), from);
        }
    }

    /// Appends the visible text of `tokens`. Markdown markers are left out unless the cursor is
    /// at their element.
    fn append(&mut self, tokens: &[Token], style: Style, link: Option<&Rc<str>>) {
        for token in tokens {
            let range = token.range();
            let range = range.start..range.end;
            match token {
                Token::Text { content, .. } if self.line_breaks => {
                    self.push(content, style, link, range);
                }
                Token::Text { content, .. } => {
                    self.push(&content.replace('\n', " "), style, link, range);
                }
                Token::Strong { children, .. } => {
                    self.element(range, children, style.with(Style::BOLD), link);
                }
                Token::Em { children, .. } => {
                    self.element(range, children, style.with(Style::ITALIC), link);
                }
                Token::Del { children, .. } => {
                    self.element(range, children, style.with(Style::STRIKE), link);
                }
                Token::Mark { children, .. } => {
                    self.element(range, children, style.with(Style::MARK), link);
                }
                Token::InlineCode {
                    marker, content, ..
                } => {
                    let code = content.replace('\n', " ");
                    let trimmed = code
                        .strip_prefix(' ')
                        .and_then(|c| c.strip_suffix(' '))
                        .filter(|c| !c.trim().is_empty());
                    let shown = trimmed.unwrap_or(&code);
                    let spaces = range.len().saturating_sub(shown.len() + 2 * marker.len());
                    let edge = marker.len() + spaces / 2;
                    self.atom(range, (edge, edge), shown, style.with(Style::CODE), link);
                }
                Token::InlineMath {
                    content, marker, ..
                } => {
                    let edge = marker.len();
                    self.atom(range, (edge, edge), content, style.with(Style::CODE), link);
                }
                Token::InlineDiff { content, .. } => {
                    self.atom(range, (0, 0), content, style, link);
                }
                Token::Emoji { raw, .. } => self.push(raw, style, link, range),
                Token::SuperSubScript {
                    content, marker, ..
                } => {
                    let edge = marker.len();
                    let mut style = style.with(Style::SMALL);
                    if marker == "~" {
                        style = style.with(Style::LOWERED);
                    }
                    self.atom(range, (edge, edge), content, style, link);
                }
                Token::FootnoteIdentifier { content, .. } => {
                    let target: Rc<str> = format!("#fn-{content}").into();
                    let style = style.with(Style::SMALL).with(Style::LINK);
                    self.atom(range, (0, 0), &format!("[{content}]"), style, Some(&target));
                }
                Token::Link {
                    children,
                    anchor,
                    href,
                    ..
                } => {
                    let target: Rc<str> = decode_markdown_string(href).into();
                    self.link_text(range, children, anchor, style, &target);
                }
                Token::ReferenceLink {
                    children,
                    anchor,
                    label,
                    ..
                } => match self.reference(label) {
                    Some(target) => self.link_text(range, children, anchor, style, &target),
                    None => self.element(range, children, style, link),
                },
                Token::Image { alt, src, .. } => {
                    let image = html::Image::new(decode_markdown_string(src));
                    self.image(range, alt, Some(image), style, link);
                }
                Token::ReferenceImage { alt, label, .. } => {
                    let image = self.reference(label).map(html::Image::new);
                    self.image(range, alt, image, style, link);
                }
                Token::HtmlEscape { raw, .. } => {
                    self.atom(range, (0, 0), &decode_character_reference(raw), style, link);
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
                    self.push(raw, style.with(Style::LINK), Some(&target), range);
                }
                Token::AutoLink { raw, email, .. } => {
                    let address = raw.trim_start_matches('<').trim_end_matches('>');
                    let target: Rc<str> = if email.is_some() {
                        format!("mailto:{address}").into()
                    } else {
                        address.into()
                    };
                    self.atom(
                        range,
                        (1, 1),
                        address,
                        style.with(Style::LINK),
                        Some(&target),
                    );
                }
                Token::HtmlTag { tag, .. } if tag.eq_ignore_ascii_case("br") => {
                    if self.touches(&range) {
                        self.raw(Style::MUTED, None, range.clone());
                    }
                    self.push("\n", style, link, range.end..range.end);
                }
                Token::HtmlTag { tag, raw, .. } if tag.eq_ignore_ascii_case("img") => {
                    if let Some((image, alt)) = html::image(raw) {
                        self.image(range, &alt, Some(image), style, link);
                    }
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
                    self.element(range, children, style, target.as_ref().or(link));
                }
                Token::SoftLineBreak { .. } => {
                    let shown = if self.line_breaks { "\n" } else { " " };
                    self.push(shown, style, link, range);
                }
                Token::HardLineBreak { .. } => self.atom(range, (0, 0), "\n", style, link),
                // The escaped character itself follows as text.
                Token::Backlash { .. } => {
                    if self.touches(&(range.start..range.end + 1)) {
                        self.raw(Style::MUTED, None, range);
                    }
                }
                Token::TailHeader { .. } => {}
                Token::Header { raw, .. }
                | Token::Hr { raw, .. }
                | Token::CodeFence { raw, .. }
                | Token::MultipleMath { raw, .. }
                | Token::ReferenceDefinition { raw, .. } => self.push(raw, style, link, range),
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

    /// The items as lines: role or marker, alignment, and text with cells divided by bars.
    fn outline(source: &str) -> Vec<String> {
        let document = build(source.to_owned());
        let line = |item: &Item| {
            let kind = match &item.kind {
                ItemKind::Rule => "rule".to_owned(),
                ItemKind::Row { header, .. } => if *header { "head" } else { "row" }.to_owned(),
                ItemKind::Text { role, .. } => match role {
                    Role::Body => item.marker.clone().unwrap_or_default(),
                    Role::Heading(level) => format!("h{level}"),
                    Role::Code { .. } => "code".to_owned(),
                },
            };
            let align = match item.align {
                Align::Center => "^",
                Align::Right => ">",
                _ => "",
            };
            let texts = item.texts().iter();
            let texts: Vec<String> = texts.map(|t| document.shown(t, None).text()).collect();
            format!("{kind}{align} {}", texts.join("|"))
        };
        document.items.iter().map(line).collect()
    }

    #[test]
    fn simple_html_blocks_are_shown() {
        for (source, expected) in [
            (
                "<p align=\"center\">\n  <b>A</b>  &amp;\n  c<br>\n  d *e*\n</p>\n",
                &["^ A & c\nd *e*"][..],
            ),
            // Markdown inside of HTML, as in many READMEs.
            (
                "<div align=center>\n\n# T\n\nx\n\n- y\n\n</div>\n\nz\n",
                &["h1^ T", "^ x", "• y", " z"],
            ),
            ("<p align=center>a\n\nb\n", &["^ a", " b"]),
            ("> <div align=center>\n\nb\n", &[" b"]),
            (
                "<h2 align='right'>H <i>i</i></h2>\n<hr>\n",
                &["h2> H i", "rule "],
            ),
            (
                "<ul>\n<li>a\n<li>b<ol start=3><li>c</li><li></li></ol></li>\n</ul>\n",
                &["• a", "• b", "3. c"],
            ),
            (
                "<details>\n<summary>S</summary>\n\nm\n\n</details>\n",
                &["▾ S", " m"],
            ),
            (
                "<table><tr><th>a</th><th>b</th></tr>\n<tr><td><p>c</p><p>d</p></td><td/></tr></table>\n",
                &["head a|b", "row c\nd|"],
            ),
            ("<pre><code>a  b\n c</code></pre>\n", &["code a  b\n c"]),
            ("<!-- nothing -->\n\na\n", &[" a"]),
            // What cannot be shown well stays source.
            (
                "<video src=x>\n</video>\n",
                &["code <video src=x>\n</video>"],
            ),
            ("<ul><li>a\n\n</ul>\n", &["code <ul><li>a", "code </ul>"]),
            (
                "<table><tr><td colspan=2>a</table>\n",
                &["code <table><tr><td colspan=2>a</table>"],
            ),
            ("<pre>a <b>b</b></pre>\n", &["code <pre>a <b>b</b></pre>"]),
        ] {
            assert_eq!(outline(source), expected, "{source}");
        }
    }

    #[test]
    fn spaces_in_html_belong_to_the_text_around_them() {
        let document = build("<p>a\n <a href=u>b</a> <b>c </b></p>\n".to_owned());
        let plain = Style::default();
        assert_eq!(
            spans(&document, 0),
            owned(&[
                ("a ", plain),
                ("b", Style::LINK),
                (" ", plain),
                ("c", Style::BOLD)
            ])
        );
    }

    #[test]
    fn html_images_keep_their_size_and_link() {
        for source in [
            "<a href=\"u\"><img src=\"i.png\" width=\"50%\" alt=\"x\"></a>\n",
            "a <a href=\"u\"><img src=\"i.png\" width=\"50%\" alt=\"x\"></a>\n",
        ] {
            let document = build(source.to_owned());
            let spans = document.spans(&document.items[0].texts()[0]);
            let image = spans.iter().find(|s| s.image.is_some()).expect("image");
            assert_eq!(
                (image.text.as_str(), image.link.as_deref()),
                ("🖼 x", Some("u"))
            );
            let width = image.image.as_ref().and_then(|i| i.width);
            assert_eq!(width, Some(html::Length::Share(0.5)));
        }
    }

    #[test]
    fn html_is_shown_as_source_while_the_cursor_is_in_it() {
        let source = "# a\n\n<div>\n<b>x</b>\n</div>\n\n<div>\n\nb\n";
        let mut document = build(source.to_owned());
        let before = document.items.clone();
        assert_eq!(before.len(), 3);
        for (at, shown, count) in [(9, "<div>\n<b>x</b>\n</div>", 3), (31, "<div>", 4)] {
            assert!(document.show_line(at).is_some());
            assert_eq!(document.items.len(), count);
            let place = document.position(at, None).expect("place");
            let text = &document.items[place.item].texts()[0];
            assert_eq!(document.shown(text, None).text(), shown);
            assert_eq!(document.source_of(place, None, false), Some(at));
            document.hide_line();
            assert_eq!(document.items, before);
        }
        // What is shown as source anyway stays the same.
        let mut document = build("<video>\n".to_owned());
        assert!(document.show_line(3).is_none());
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
    /// Numbers that look random but are the same in every run.
    struct Numbers(u64);

    impl Numbers {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % limit as u64) as usize
        }
    }

    const FRAGMENTS: [&str; 48] = [
        "text",
        "\n",
        "\n\n",
        " ",
        "# ",
        "- ",
        "1. ",
        "> ",
        "```\n",
        "    ",
        "|a|b|\n",
        "|-|-|\n",
        "---\n",
        "===\n",
        "[x]: u\n",
        "[x]",
        "**b**",
        "`c`",
        "<div>\n",
        "$$\n",
        "[^1]: n\n",
        "\t",
        "\r\n",
        "ä",
        "> [!TIP]\n",
        "- [ ] ",
        "<!--",
        "-->",
        "\\",
        "&amp;",
        "<br>",
        "  \n",
        "*",
        "~~~\n",
        "</div>\n",
        "<div align=\"center\">\n",
        "\n<p align=right>a <b>b</b>",
        "</p>\n",
        "<h2>x</h2>\n",
        "\n<ul><li>",
        "</li>",
        "</ul>\n",
        "<table><tr><td>",
        "</td></tr></table>\n",
        "<img src=i.png width=9>",
        "<details><summary>s",
        "</summary>\n",
        "</details>\n",
    ];

    #[test]
    fn updating_a_part_equals_building_everything() {
        let mut numbers = Numbers(0x1234_5678_9abc_def1);
        let mut partial = 0;
        for _ in 0..400 {
            let mut text: String = (0..numbers.below(40))
                .map(|_| FRAGMENTS[numbers.below(FRAGMENTS.len())])
                .collect();
            let mut document = build(text.clone());
            for _ in 0..12 {
                let place = |numbers: &mut Numbers| {
                    let mut at = numbers.below(text.len() + 1);
                    while !text.is_char_boundary(at) {
                        at -= 1;
                    }
                    at
                };
                let start = place(&mut numbers);
                let end = match numbers.below(3) {
                    0 => place(&mut numbers).max(start),
                    _ => start,
                };
                let insert = FRAGMENTS[numbers.below(FRAGMENTS.len())];
                let before = text.clone();
                text.replace_range(start..end, insert);
                let old = document.items.len();
                if let Some((replaced, count)) = document.update(&text) {
                    partial += 1;
                    assert_eq!(document.items.len(), old - replaced.len() + count);
                }
                let whole = build(text.clone());
                assert_eq!(document.source, whole.source);
                assert_eq!(document.items, whole.items, "{before:?} -> {text:?}");
                assert_eq!(document.sections, whole.sections, "{before:?} -> {text:?}");
            }
        }
        assert!(partial > 1000, "{partial}");
    }

    #[test]
    fn every_shown_byte_leads_back_to_the_source() {
        let mut numbers = Numbers(0x9876_5432_1abc_def1);
        for _ in 0..1500 {
            let text: String = (0..numbers.below(25))
                .map(|_| FRAGMENTS[numbers.below(FRAGMENTS.len())])
                .collect();
            let mut document = build(text.clone());
            document.line_breaks = numbers.below(2) == 0;
            let cursor = numbers.below(text.len() + 1);
            for text_part in document.items.iter().flat_map(Item::texts) {
                for touch in [None, Some((cursor, cursor))] {
                    let shown = document.shown(text_part, touch);
                    let content = shown.text();
                    let mut end = (0, 0);
                    for piece in &shown.pieces {
                        assert_eq!(piece.shown.start, end.0, "{text:?}");
                        assert!(piece.source.start >= end.1, "{text:?} {:?}", shown.pieces);
                        end = (piece.shown.end, piece.source.end);
                        if piece.shown.len() == piece.source.len() {
                            let as_shown = text[piece.source.clone()].replace(['\n', '\r'], " ");
                            let expected = content[piece.shown.clone()].replace('\n', " ");
                            assert_eq!(as_shown, expected, "{text:?}");
                        }
                    }
                    if text_part.extent().is_some() {
                        assert_eq!(end.0, content.len(), "{text:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn line_breaks_are_kept_if_wanted() {
        let source = "one\n  two  \nthree\\\nfour *a\nb* `c\nd`\n\n- x\n  y\n";
        let mut document = build(source.to_owned());
        let text = |document: &Document, item: usize| {
            document
                .shown(&document.items[item].texts()[0], None)
                .text()
        };
        assert_eq!(text(&document, 0), "one two\nthree\nfour a b c d");
        document.line_breaks = true;
        assert_eq!(text(&document, 0), "one\ntwo\nthree\nfour a\nb c d");
        assert_eq!(text(&document, 1), "x\ny");
        // Also after a change that makes everything new.
        document.update(&format!("{source}\n[l]: /u\n"));
        document.update("a\nb\n");
        assert_eq!(text(&document, 0), "a\nb");
    }

    #[test]
    fn markers_appear_where_the_cursor_is() {
        let source = "a **b *c*** `d` [e](f)\n";
        let document = build(source.to_owned());
        let shown = |at: usize| document.shown(&document.items[0].texts()[0], Some((at, at)));
        assert_eq!(shown(0).text(), "a b c d e");
        assert_eq!(shown(2).text(), "a **b c** d e");
        assert_eq!(shown(7).text(), "a **b *c*** d e");
        assert_eq!(shown(14).text(), "a b c `d` e");
        assert_eq!(shown(22).text(), "a b c d [e](f)");
        // From the end of "b " in front of the hidden marker of "c", and behind it.
        let pieces = document.shown(&document.items[0].texts()[0], None).pieces;
        assert_eq!(to_source(&pieces, 4, false), Some(6));
        assert_eq!(to_source(&pieces, 4, true), Some(7));
        assert_eq!(to_shown(&pieces, 7), 4);
    }
}
