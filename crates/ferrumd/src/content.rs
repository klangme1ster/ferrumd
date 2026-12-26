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

use crate::images;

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
    /// The address of the image this text stands for. It is shown if the image is not.
    pub image: Option<Rc<str>>,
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

    /// The lines of the source this text is made of.
    pub fn segments(&self) -> &[Segment] {
        match self {
            Text::Plain(..) => &[],
            Text::Inline { segments, .. } | Text::Literal { segments, .. } => segments,
        }
    }

    /// The source from the first to the last byte of the text; `None` if it is not from there.
    pub fn extent(&self) -> Option<Range<usize>> {
        let segments = self.segments();
        Some(segments.first()?.start..segments.last()?.end)
    }

    /// Follows a change of `delta` bytes in the source before this text.
    fn shift(&mut self, delta: isize) {
        if let Text::Inline { segments, .. } | Text::Literal { segments, .. } = self {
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
    /// It contains link definitions, which matter for the whole document.
    defines: bool,
}

/// The source of a file and the items made from it.
pub struct Document {
    source: String,
    sections: Vec<Section>,
    /// Link definitions of the whole document.
    labels: Labels,
    features: InlineFeatures,
    pub items: Vec<Item>,
    /// The item that is only there because of the cursor.
    extra: Option<Extra>,
}

/// An item for a line that has no text of its own but the cursor in it.
struct Extra {
    /// Number of the item.
    index: usize,
    /// The rule that is shown again when the cursor leaves; `None` if the item is an addition.
    rule: Option<Item>,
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
    /// rule or a link definition.
    pub fn show_line(&mut self, cursor: usize) -> Option<Replaced> {
        let (index, item, blank) = self.line_item(cursor)?;
        let is_rule = |i: &Item| matches!(i.kind, ItemKind::Rule) && i.source == item.source;
        let rule = self.items.get(index).is_some_and(is_rule);
        let end = index + usize::from(rule);
        let rule = self.items.splice(index..end, [item]).next();
        self.extra = Some(Extra { index, rule, blank });
        Some((index..end, 1))
    }

    /// Takes back what `show_line` did.
    pub fn hide_line(&mut self) -> Option<Replaced> {
        let Extra { index, rule, .. } = self.extra.take()?;
        let count = usize::from(rule.is_some());
        self.items.splice(index..index + 1, rule);
        Some((index..index + 1, count))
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
                let mut writer = Writer {
                    labels: &self.labels,
                    source: &joined,
                    touch: touch.unwrap_or_default(),
                    shown: Shown::default(),
                    length: 0,
                };
                writer.append(&tokenize(&joined, &options), *style, None);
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
            *self = build(text.to_owned());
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
        let (mut items, mut fresh) = convert(part, &mut blocks, replaced.start);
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
            let heading = strip_markers(&join(text.segments(), &self.source));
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
}

/// Converts blocks that are not inside others to items; `before` counts those in front of
/// them. Each block is freed once its items exist, so that the two do not add up.
fn convert(source: &str, blocks: &mut Vec<Block>, before: usize) -> (Vec<Item>, Vec<Section>) {
    let mut builder = Builder {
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
    };
    let mut sections = Vec::with_capacity(blocks.len());
    for block in std::mem::take(blocks) {
        sections.push(Section {
            start: line_start(source, block.span.start),
            item: before + builder.items.len(),
            defines: defines(&block),
        });
        builder.block(&block);
    }
    (builder.items, sections)
}

/// Whether there are link definitions in a block.
fn defines(block: &Block) -> bool {
    matches!(block.kind, BlockKind::LinkReferenceDefinition { .. })
        || block.children.iter().any(defines)
}

/// Parses `source` and prepares it for display.
pub fn build(source: String) -> Document {
    let mut block = parse(&source, &Options::all());
    let mut labels = Labels::new();
    collect_labels(&block, &mut labels);
    let (mut items, sections) = convert(&source, &mut block.children, 0);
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

impl Builder<'_> {
    /// Adds an item with the current indentation, bars, marker and anchor.
    fn push(&mut self, kind: ItemKind, gap: f32) {
        let first = self.before + self.items.len() == 0;
        let gap = if first { 0.0 } else { gap };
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
                // Not where the line with the kind of an alert is.
                self.position = block.text.first().map_or(self.position, |s| s.start);
                self.text(inline(Style::default()), Role::Body, self.gap());
            }
            BlockKind::Heading { level, .. } => {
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
                (None, None) => ["•", "◦", "▪"][(self.list_depth - 1) % 3].to_owned(),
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

/// The style an HTML element gives its content.
fn html_style(tag: &str) -> Style {
    match tag.to_ascii_lowercase().as_str() {
        "b" | "strong" => Style::BOLD,
        "i" | "em" => Style::ITALIC,
        "u" | "ins" => Style::UNDERLINE,
        "s" | "del" | "strike" => Style::STRIKE,
        "code" | "kbd" => Style::CODE,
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
        image: Option<Rc<str>>,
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
        address: Option<Rc<str>>,
        style: Style,
        link: Option<&Rc<str>>,
    ) {
        let style = style.with(Style::MUTED);
        let address = address.filter(|address| images::is_local(address));
        if !self.touches(&range) {
            self.add(&format!("🖼 {alt}"), style, link, address, range);
            return;
        }
        self.raw(style, link, range.clone());
        if address.is_some() {
            self.add("🖼", style, link, address, range.end..range.end);
        }
    }

    /// Appends the visible text of `tokens`. Markdown markers are left out unless the cursor is
    /// at their element.
    fn append(&mut self, tokens: &[Token], style: Style, link: Option<&Rc<str>>) {
        for token in tokens {
            let range = token.range();
            let range = range.start..range.end;
            match token {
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
                    let address = decode_markdown_string(src).into();
                    self.image(range, alt, Some(address), style, link);
                }
                Token::ReferenceImage { alt, label, .. } => {
                    self.image(range, alt, self.reference(label), style, link);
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
                Token::SoftLineBreak { .. } => self.push(" ", style, link, range),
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

    const FRAGMENTS: [&str; 34] = [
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
            let document = build(text.clone());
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
