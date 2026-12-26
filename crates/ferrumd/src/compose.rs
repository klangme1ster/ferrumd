//! What editing in the formatted view does to the Markdown source.
//!
//! Nothing here changes a text: every function looks at the document and the cursor and returns
//! the change to make. The cursor is a place in the source. Markers that are hidden never touch
//! it, because the markers of the element at the cursor are always shown.

use std::ops::Range;

use ferrumd_editor::{next_boundary, next_word, previous_boundary, previous_word, word_at};
use ferrumd_inline::model::Token;
use ferrumd_syntax::{Align, Segment};

use crate::content::{
    Document, Item, ItemKind, Role, Style, Text, line_above, line_before, line_start, to_shown,
    to_source,
};
use crate::view::Position;

/// A replacement in the source and where the cursor goes; `anchor` is the other end of a new
/// selection.
#[derive(Debug, PartialEq)]
pub struct Change {
    pub range: Range<usize>,
    pub insert: String,
    pub cursor: usize,
    pub anchor: Option<usize>,
}

impl Change {
    /// Replaces a range and leaves the cursor `into` bytes behind its start.
    fn new(range: Range<usize>, insert: String, into: usize) -> Change {
        let cursor = range.start + into;
        Change {
            range,
            insert,
            cursor,
            anchor: None,
        }
    }

    /// Only moves the cursor.
    fn go(to: usize) -> Change {
        Change::new(to..to, String::new(), 0)
    }

    /// Whether the text stays the same.
    pub fn is_move(&self) -> bool {
        self.range.is_empty() && self.insert.is_empty()
    }
}

/// Inline formats that can be switched on and off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    Bold,
    Italic,
    Strike,
    Code,
}

impl Format {
    /// What stands on both sides of the text.
    fn marker(self) -> &'static str {
        match self {
            Format::Bold => "**",
            Format::Italic => "*",
            Format::Strike => "~~",
            Format::Code => "`",
        }
    }
}

/// Where the last list marker in `head`, the part of a line before its text, is and how long.
fn list_marker(head: &str) -> Option<(usize, usize)> {
    let bytes = head.as_bytes();
    let (mut at, mut found) = (0, None);
    loop {
        while matches!(bytes.get(at), Some(b' ' | b'\t' | b'>')) {
            at += 1;
        }
        let digits = bytes[at..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let length = match bytes.get(at + digits) {
            Some(b'-' | b'*' | b'+') if digits == 0 => 1,
            Some(b'.' | b')') if (1..=9).contains(&digits) => digits + 1,
            _ => return found,
        };
        if !matches!(bytes.get(at + length), None | Some(b' ' | b'\t')) {
            return found;
        }
        found = Some((at, length));
        at += length;
    }
}

/// What another line of the same container starts with: quote markers stay, list markers become
/// spaces, and anything behind them is left out.
fn container_prefix(head: &str) -> String {
    let mut out = String::new();
    let mut rest = head;
    while let Some(c) = rest.chars().next() {
        if matches!(c, ' ' | '\t' | '>') {
            out.push(c);
            rest = &rest[1..];
        } else if let Some((0, length)) = list_marker(&rest[..rest.find(' ').unwrap_or(rest.len())])
        {
            out.extend(std::iter::repeat_n(' ', length));
            rest = &rest[length..];
        } else {
            break;
        }
    }
    out
}

/// The marker of the next list entry.
fn next_marker(marker: &str) -> String {
    let digits = marker.len() - 1;
    match marker[..digits].parse::<u64>() {
        Ok(number) => format!("{}{}", number + 1, &marker[digits..]),
        Err(_) => marker.to_owned(),
    }
}

/// Whether nothing but quote markers and spaces is in a line.
fn is_blank(line: &str) -> bool {
    line.trim_start_matches(['>', ' ', '\t']).trim().is_empty()
}

/// Where an element is, with its markers and without them.
type Element = [Range<usize>; 2];

/// The innermost element of a format around `range`, with its whole range and its content.
fn enclosing(tokens: &[Token], range: &Range<usize>, format: Format) -> Option<Element> {
    let token = tokens.iter().find(|t| {
        let t = t.range();
        t.start <= range.start && range.end <= t.end
    })?;
    let whole = token.range().start..token.range().end;
    let (children, matches) = match token {
        Token::Strong { children, .. } => (&children[..], format == Format::Bold),
        Token::Em { children, .. } => (&children[..], format == Format::Italic),
        Token::Del { children, .. } => (&children[..], format == Format::Strike),
        Token::Mark { children, .. }
        | Token::Link { children, .. }
        | Token::ReferenceLink { children, .. } => (&children[..], false),
        Token::HtmlTag { children, .. } => (children.as_deref().unwrap_or_default(), false),
        Token::InlineCode { marker, .. } if format == Format::Code => {
            let content = whole.start + marker.len()..whole.end - marker.len();
            return Some([whole, content]);
        }
        _ => return None,
    };
    enclosing(children, range, format).or_else(|| {
        let content = children.first()?.range().start..children.last()?.range().end;
        matches.then_some([whole, content])
    })
}

impl Document {
    /// Whether the cursor can be in an item.
    fn is_editable(&self, item: usize) -> bool {
        self.items[item]
            .texts()
            .iter()
            .any(|t| !t.segments().is_empty())
    }

    /// Whether an item is the content of an HTML block, which can only be changed as source.
    fn is_html(&self, item: usize) -> bool {
        let texts = self.items.get(item).map_or(&[][..], Item::texts);
        matches!(texts, [Text::Html { .. }, ..])
    }

    /// The item with the source position `at`, or the nearest one the cursor can be in.
    pub fn locate(&self, at: usize) -> Option<usize> {
        let after = self.items.partition_point(|item| item.source <= at);
        (0..after)
            .rev()
            .find(|&i| self.is_editable(i))
            .or_else(|| (after..self.items.len()).find(|&i| self.is_editable(i)))
    }

    /// The item and the part of it (a table cell) for a source position.
    fn part_at(&self, at: usize) -> Option<(usize, usize)> {
        let item = self.locate(at)?;
        let starts = |text: &Text| text.extent().is_some_and(|e| e.start <= at);
        let part = self.items[item].texts().iter().rposition(starts);
        Some((item, part.unwrap_or(0)))
    }

    /// The source of a part.
    fn extent(&self, (item, part): (usize, usize)) -> Option<Range<usize>> {
        self.items.get(item)?.texts().get(part)?.extent()
    }

    /// Where a source position is in the shown text. `touch` is where markers are shown.
    pub fn position(&self, at: usize, touch: Option<(usize, usize)>) -> Option<Position> {
        let (item, part) = self.part_at(at)?;
        let shown = self.shown(&self.items[item].texts()[part], touch);
        Some(Position {
            item,
            part,
            offset: to_shown(&shown.pieces, at),
        })
    }

    /// The source position of a place in the shown text, or of the nearest text. Next to a
    /// hidden marker `after` chooses the place behind it.
    pub fn source_of(
        &self,
        at: Position,
        touch: Option<(usize, usize)>,
        after: bool,
    ) -> Option<usize> {
        let item = self.items.get(at.item)?;
        let text = item.texts().get(at.part);
        text.and_then(|t| to_source(&self.shown(t, touch).pieces, at.offset, after))
            .or_else(|| {
                let near = self.locate(item.source)?;
                let extent = self.extent((near, 0))?;
                Some(if near < at.item {
                    extent.end
                } else {
                    extent.start
                })
            })
    }

    /// Whether the text of an item reaches a source position. Spaces behind the text and the
    /// closing `#` of a heading count as well.
    fn is_covered(&self, at: usize) -> bool {
        let Some(extent) = self.part_at(at).and_then(|p| self.extent(p)) else {
            return false;
        };
        let rest = self.source().get(extent.end..at);
        extent.contains(&at)
            || rest.is_some_and(|r| r.bytes().all(|b| matches!(b, b' ' | b'\t' | b'#')))
    }

    /// An item for a cursor in a line that shows no text, the number it gets, and whether it is
    /// an empty paragraph. Markdown itself has no empty paragraphs; other lines are shown as
    /// written.
    pub(crate) fn line_item(&self, cursor: usize) -> Option<(usize, Item, bool)> {
        let line = self.line(cursor);
        let content = &self.source()[line.clone()];
        let blank = is_blank(content);
        let text = content.trim_start_matches(['>', ' ', '\t']);
        // Fences and the rules of a table belong to what is shown.
        let structure = ["```", "~~~", "$$", "|"];
        if self.is_covered(cursor) || structure.iter().any(|s| text.starts_with(s)) {
            return None;
        }
        // Directly below a text a blank line would go on with it, which only makes sense after
        // a line break.
        let above = line_before(self.source(), line.start);
        if blank && !is_blank(above) && !above.ends_with("  ") {
            return None;
        }
        let start = if blank { cursor } else { line.end - text.len() };
        let index = self.items.partition_point(|item| item.source < start);
        let near = index.saturating_sub(1)..(index + 1).min(self.items.len());
        let mut segments = self.items[near]
            .iter()
            .flat_map(Item::texts)
            .flat_map(|t| t.segments());
        if !blank && segments.any(|s| line.start <= s.end && s.start <= line.end) {
            return None;
        }
        let above = index.checked_sub(1).map(|i| &self.items[i]);
        // In a quote or a list the paragraph belongs to it.
        let quoted = content.contains('>');
        let mut bars = above
            .filter(|_| quoted)
            .map_or(Vec::new(), |i| i.bars.clone());
        for bar in &mut bars {
            bar.first = false;
        }
        let indent = match (bars.last(), above) {
            (Some(bar), _) => bar.x + 20.0,
            (None, Some(item)) if !quoted && content.starts_with([' ', '\t']) => item.indent,
            _ => 0.0,
        };
        let segment = Segment {
            start,
            end: if blank { start } else { line.end },
            pad: 0,
        };
        let item = Item {
            kind: ItemKind::Text {
                text: Text::Literal {
                    segments: [segment].into(),
                    style: Style::MUTED,
                },
                role: Role::Body,
            },
            indent,
            bars,
            align: Align::None,
            marker: None,
            gap: if index == 0 { 0.0 } else { 14.0 },
            anchor: None,
            source: start,
        };
        Some((index, item, blank))
    }

    /// The line around a source position, without its line break.
    fn line(&self, at: usize) -> Range<usize> {
        let source = self.source();
        let rest = &source[at..];
        line_start(source, at)..at + rest.find(['\n', '\r']).unwrap_or(rest.len())
    }

    /// The line below the one with `at`; `None` at the end of the text.
    fn line_after(&self, at: usize) -> Option<Range<usize>> {
        let source = self.source();
        let end = self.line(at).end;
        let rest = &source[end..];
        let skip = if rest.starts_with("\r\n") { 2 } else { 1 };
        (end + skip < source.len()).then(|| self.line(end + skip))
    }

    /// Where the state of an item's checkbox is in the source.
    pub fn checkbox(&self, item: usize) -> Option<usize> {
        let marker = self.items.get(item)?.marker.as_deref();
        if !matches!(marker, Some("☐" | "☑")) {
            return None;
        }
        let start = self.extent((item, 0))?.start;
        let line = line_start(self.source(), start);
        let bracket = self.source()[line..start].rfind('[')?;
        Some(line + bracket + 1)
    }
}

/// The document and the cursor for which a change is made up.
pub struct Composer<'a> {
    pub document: &'a Document,
    /// The line break of this file.
    pub newline: &'static str,
    /// The end of the selection that stays, and the cursor.
    pub anchor: usize,
    pub cursor: usize,
}

impl Composer<'_> {
    /// The Markdown text.
    fn source(&self) -> &str {
        self.document.source()
    }

    /// Where markers are shown.
    fn touch(&self) -> Option<(usize, usize)> {
        Some((self.anchor, self.cursor))
    }

    /// The item with the cursor, its part and the source of that.
    fn here(&self) -> Option<(usize, usize, Range<usize>)> {
        let (item, part) = self.document.part_at(self.cursor)?;
        Some((item, part, self.document.extent((item, part))?))
    }

    /// The source position nearest to the cursor that is shown.
    pub fn snapped(&self) -> usize {
        if self.document.is_covered(self.cursor) {
            return self.cursor;
        }
        let place = self.document.position(self.cursor, None);
        place
            .and_then(|p| self.document.source_of(p, None, false))
            .unwrap_or(self.cursor)
    }

    /// The next character's or word's place in reading order, across items. `None` at the ends.
    pub fn step(&self, forward: bool, word: bool) -> Option<usize> {
        let at = self.document.position(self.cursor, self.touch())?;
        let text = &self.document.items[at.item].texts()[at.part];
        let shown = self.document.shown(text, self.touch());
        let content = shown.text();
        let mut offset = at.offset;
        while offset != if forward { content.len() } else { 0 } {
            offset = match (forward, word) {
                (true, false) => next_boundary(&content, offset),
                (false, false) => previous_boundary(&content, offset),
                (true, true) => next_word(&content, offset),
                (false, true) => previous_word(&content, offset),
            };
            let to = to_source(&shown.pieces, offset, !forward)?;
            let moved = if forward {
                to > self.cursor
            } else {
                to < self.cursor
            };
            if moved {
                return Some(to);
            }
        }
        self.neighbor((at.item, at.part), forward)
    }

    /// The near end of the next or previous part.
    fn neighbor(&self, from: (usize, usize), forward: bool) -> Option<usize> {
        let count = |item: usize| self.document.items[item].texts().len();
        let (mut item, mut part) = from;
        loop {
            if forward {
                part += 1;
                while part >= count(item) {
                    (item, part) = (item + 1, 0);
                    if item >= self.document.items.len() {
                        return None;
                    }
                }
            } else {
                while part == 0 {
                    item = item.checked_sub(1)?;
                    part = count(item);
                }
                part -= 1;
            }
            if let Some(extent) = self.document.extent((item, part)) {
                return Some(if forward { extent.start } else { extent.end });
            }
        }
    }

    /// The start of the line with `at` up to the text of the item there.
    fn head(&self, at: usize, item: usize) -> &str {
        let line = self.document.line(at);
        let segments = self.document.items[item].texts().iter();
        let start = segments
            .flat_map(|t| t.segments())
            .find(|s| line.start <= s.start && s.start <= line.end)
            .map_or(at, |s| s.start);
        &self.source()[line.start..start]
    }

    /// Whether the line above the one that starts at `line` has text.
    fn text_above(&self, line: usize) -> bool {
        line > 0 && !is_blank(line_before(self.source(), line))
    }

    /// Whether the line below the one with `at` has text.
    fn text_below(&self, at: usize) -> bool {
        let below = self.document.line_after(at);
        below.is_some_and(|line| !is_blank(&self.source()[line]))
    }

    /// The list marker of an item: where its line starts and where the marker is in it.
    fn entry(&self, item: usize) -> Option<(usize, Range<usize>)> {
        self.document.items[item].marker.as_ref()?;
        let start = self.document.extent((item, 0))?.start;
        let (at, length) = list_marker(self.head(start, item))?;
        let line = line_start(self.source(), start);
        Some((line, line + at..line + at + length))
    }

    /// Enter: a new paragraph, list entry, line of code or table row.
    pub fn enter(&self) -> Option<Change> {
        let (item, _, extent) = self.here()?;
        let line = self.document.line(self.cursor);
        if self.document.blank() == Some(item) {
            // An empty paragraph leaves its quote or list. Elsewhere there already is one.
            return Some(Change::new(line, String::new(), 0));
        }
        match &self.document.items[item].kind {
            ItemKind::Row { cells, .. } => self.next_row(item, cells.len()),
            ItemKind::Text {
                role: Role::Code { .. },
                ..
            } => {
                let head = self.head(self.cursor, item);
                let text = &self.source()[line.start + head.len()..self.cursor.max(extent.start)];
                let spaces = text.len() - text.trim_start_matches([' ', '\t']).len();
                let insert = format!("{}{head}{}", self.newline, &text[..spaces]);
                let into = insert.len();
                Some(Change::new(self.cursor..self.cursor, insert, into))
            }
            ItemKind::Rule => None,
            ItemKind::Text { .. } => Some(match self.entry(item) {
                Some((line, marker)) => self.next_entry(item, line, marker, extent),
                None => self
                    .new_table(&extent)
                    .unwrap_or_else(|| self.split_paragraph(item, extent)),
            }),
        }
    }

    /// The text behind the cursor without the spaces or the line break there.
    fn tail(&self, item: usize, extent: &Range<usize>) -> usize {
        let source = self.source();
        let spaces = |at: usize| {
            let rest = &source[at..extent.end.max(at)];
            at + rest.len() - rest.trim_start_matches([' ', '\t']).len()
        };
        let at = spaces(self.cursor);
        if at < extent.end && source[at..].starts_with(['\n', '\r']) {
            let segments = self.document.items[item].texts()[0].segments();
            return segments
                .iter()
                .map(|s| s.start)
                .find(|&s| s > at)
                .unwrap_or(at);
        }
        at
    }

    /// The cursor's place without the spaces before it.
    fn trimmed(&self, extent: &Range<usize>) -> usize {
        let before = &self.source()[extent.start..self.cursor.max(extent.start)];
        extent.start + before.trim_end_matches([' ', '\t']).len()
    }

    /// Enter in a paragraph or heading.
    fn split_paragraph(&self, item: usize, extent: Range<usize>) -> Change {
        let nl = self.newline;
        let line = self.document.line(self.cursor);
        let prefix = container_prefix(self.head(self.cursor, item));
        let blank = prefix.trim_end();
        if self.cursor <= extent.start && !extent.is_empty() {
            // At the start the empty paragraph goes above, with the cursor in it.
            let above = if self.text_above(line.start) {
                format!("{blank}{nl}")
            } else {
                String::new()
            };
            let into = above.len() + prefix.len();
            let insert = format!("{above}{prefix}{nl}{blank}{nl}");
            return Change::new(line.start..line.start, insert, into);
        }
        let insert = format!("{nl}{blank}{nl}{prefix}");
        let into = insert.len();
        let tail = self.tail(item, &extent);
        if tail < extent.end {
            return Change::new(self.trimmed(&extent)..tail, insert, into);
        }
        // Text that follows directly must not become part of the new paragraph.
        let below = if self.text_below(self.cursor) {
            format!("{nl}{blank}")
        } else {
            String::new()
        };
        Change::new(line.end..line.end, insert + &below, into)
    }

    /// Enter in a list entry: the next one, or out of the list if this one is empty.
    fn next_entry(
        &self,
        item: usize,
        line: usize,
        marker: Range<usize>,
        extent: Range<usize>,
    ) -> Change {
        let nl = self.newline;
        let source = self.source();
        let outer = container_prefix(&source[line..marker.start]);
        let text = &source[extent.clone()];
        let end = self.document.line(extent.end).end;
        if matches!(text.trim(), "" | "[ ]" | "[x]" | "[X]") {
            if let Some(change) = self.indent(true) {
                return change;
            }
            let blank = outer.trim_end();
            let above = if self.text_above(line) {
                format!("{blank}{nl}")
            } else {
                String::new()
            };
            let into = above.len() + outer.len();
            let below = if self.text_below(line) {
                format!("{nl}{blank}")
            } else {
                String::new()
            };
            return Change::new(line..end, format!("{above}{outer}{below}"), into);
        }
        let task = self.document.checkbox(item).map_or("", |_| "[ ] ");
        let next = next_marker(&source[marker]);
        let insert = format!("{nl}{outer}{next} {task}");
        let into = insert.len();
        let tail = self.tail(item, &extent);
        let from = if tail < extent.end {
            self.trimmed(&extent)
        } else {
            self.cursor
        };
        Change::new(from..tail.max(self.cursor), insert, into)
    }

    /// Enter behind a line like `| a | b |` that is not a table yet.
    fn new_table(&self, extent: &Range<usize>) -> Option<Change> {
        let text = self.source()[extent.clone()].trim();
        let inner = text.strip_prefix('|')?.strip_suffix('|')?;
        if self.cursor < extent.end || inner.is_empty() || text.contains(['\n', '\r']) {
            return None;
        }
        let columns = inner.replace("\\|", "").matches('|').count() + 1;
        let line = self.document.line(self.cursor);
        let nl = self.newline;
        let prefix = container_prefix(&self.source()[line.start..extent.start]);
        let rule = " --- |".repeat(columns);
        let head = format!("{nl}{prefix}|{rule}{nl}{prefix}| ");
        let into = head.len();
        let row = format!("{head} |{}", "  |".repeat(columns - 1));
        Some(Change::new(line.end..line.end, row, into))
    }

    /// Enter in a table: the cell below, in a new row if this is the last one.
    fn next_row(&self, item: usize, columns: usize) -> Option<Change> {
        let (_, part, _) = self.here()?;
        let items = &self.document.items;
        let weights = |i: usize| match &items.get(i)?.kind {
            ItemKind::Row { weights, .. } => Some(weights.clone()),
            _ => None,
        };
        let same = weights(item + 1)
            .zip(weights(item))
            .is_some_and(|(a, b)| std::rc::Rc::ptr_eq(&a, &b));
        if same && let Some(extent) = self.document.extent((item + 1, part)) {
            return Some(Change::go(extent.end));
        }
        // Under the header of a table without rows there still is the line with the rules.
        let mut line = self.document.line(self.cursor);
        if let ItemKind::Row { header: true, .. } = items[item].kind {
            line = self.document.line_after(self.cursor)?;
        }
        let head = &self.source()[line.start..];
        let prefix = container_prefix(&head[..head.find('|').unwrap_or(0)]);
        let start = format!("{}{prefix}| ", self.newline);
        let into = start.len();
        let row = format!("{start} |{}", "  |".repeat(columns - 1));
        Some(Change::new(line.end..line.end, row, into))
    }

    /// A new paragraph above or below the whole text, for the keys that lead out of a table or
    /// code block there. `None` if a paragraph is there already.
    pub fn beyond(&self, below: bool) -> Option<Change> {
        let items = &self.document.items;
        let edge = if below { items.last() } else { items.first() }?;
        let source = self.source();
        let is_text = |role: &Role| !matches!(role, Role::Code { .. });
        let edge_index = if below { items.len() - 1 } else { 0 };
        if matches!(&edge.kind, ItemKind::Text { role, .. } if is_text(role))
            && !self.document.is_html(edge_index)
        {
            return None;
        }
        let nl = self.newline;
        if below {
            let missing = if source.ends_with(['\n', '\r']) { 1 } else { 2 };
            let insert = nl.repeat(missing);
            let into = insert.len();
            return Some(Change::new(source.len()..source.len(), insert, into));
        }
        // Front matter has to stay at the start.
        (edge.source == 0).then(|| Change::new(0..0, nl.repeat(2), 0))
    }

    /// Shift+Enter: a new line in the same paragraph.
    pub fn line_break(&self) -> Option<Change> {
        let (item, _, _) = self.here()?;
        match &self.document.items[item].kind {
            ItemKind::Row { .. } => {
                let end = "<br>".len();
                Some(Change::new(self.cursor..self.cursor, "<br>".into(), end))
            }
            ItemKind::Text {
                role: Role::Body, ..
            } => {
                let prefix = container_prefix(self.head(self.cursor, item));
                let insert = format!("  {}{prefix}", self.newline);
                let into = insert.len();
                Some(Change::new(self.cursor..self.cursor, insert, into))
            }
            _ => self.enter(),
        }
    }

    /// Backspace without a selection.
    pub fn backspace(&self, word: bool) -> Option<Change> {
        let (item, _, extent) = self.here()?;
        if self.cursor <= extent.start {
            return self.backspace_at_start(item, extent);
        }
        let start = self.step(false, word)?.max(extent.start);
        Some(Change::new(start..self.cursor, String::new(), 0))
    }

    /// Backspace at the start of a text: first the block loses what makes it special, then it
    /// joins the text above.
    fn backspace_at_start(&self, item: usize, extent: Range<usize>) -> Option<Change> {
        let items = &self.document.items;
        let source = self.source();
        let this = &items[item];
        match this.kind {
            ItemKind::Text {
                role: Role::Code { first: true, .. },
                ..
            } if source[extent.clone()].trim().is_empty() => return self.remove_code(&extent),
            ItemKind::Row { .. }
            | ItemKind::Text {
                role: Role::Code { .. },
                ..
            } => {
                return self
                    .neighbor(self.document.part_at(self.cursor)?, false)
                    .map(Change::go);
            }
            _ => {}
        }
        let line = self.document.line(extent.start);
        let head = self.head(extent.start, item);
        if let Some((_, marker)) = self.entry(item) {
            if let Some(change) = self.indent(true) {
                return Some(change);
            }
            let outer = container_prefix(&source[line.start..marker.start]);
            return Some(self.stand_alone(&extent, &outer, &source[extent.clone()]));
        }
        let hashes = head.trim_end_matches([' ', '\t']);
        if matches!(
            this.kind,
            ItemKind::Text {
                role: Role::Heading(_),
                ..
            }
        ) && hashes.ends_with('#')
        {
            let start = line.start + hashes.trim_end_matches('#').len();
            return Some(Change::new(start..extent.start, String::new(), 0));
        }
        let above = item.checked_sub(1);
        let is_blank_item = self.document.blank() == Some(item);
        if let Some(quote) = head.rfind('>')
            && (is_blank_item || this.bars.last().is_some_and(|b| b.first))
        {
            let inner: Vec<_> = this.texts()[0]
                .segments()
                .iter()
                .map(|s| &source[s.start..s.end])
                .collect();
            let outer = container_prefix(&head[..quote]);
            let text = inner.join(&format!("{}{outer}", self.newline));
            return Some(self.stand_alone(&extent, &outer, &text));
        }
        let above = above?;
        if !self.document.is_editable(above) {
            // A rule or the title of an alert.
            let start = items[above].source;
            return Some(Change::new(start..extent.start, String::new(), 0));
        }
        let end = self.neighbor((item, 0), false)?;
        if self.document.is_html(above) {
            if !is_blank_item {
                return Some(Change::go(end));
            }
            // The empty paragraph goes away with the line break in front of it.
            let start = line_above(source, line.start).end;
            let mut change = Change::new(start..line.end, String::new(), 0);
            change.cursor = end;
            return Some(change);
        }
        match items[above].kind {
            ItemKind::Text {
                role: Role::Body | Role::Heading(_),
                ..
            } => Some(Change::new(end..extent.start, String::new(), 0)),
            // Nothing can join a table or code. Only an empty line goes away.
            _ if is_blank_item => {
                let end = self.document.line(end).end;
                let end = match items[above].kind {
                    // The closing fence or the line with the rules is below the text.
                    ItemKind::Text { .. } | ItemKind::Row { header: true, .. } => {
                        self.document.line_after(end).map_or(end, |l| l.end)
                    }
                    _ => end,
                };
                let mut change = Change::new(end.min(line.start)..line.end, String::new(), 0);
                change.cursor = self.neighbor((item, 0), false)?;
                Some(change)
            }
            _ => Some(Change::go(end)),
        }
    }

    /// Puts `text` in place of the lines of `extent`, as a paragraph of its own with the cursor
    /// at its start.
    fn stand_alone(&self, extent: &Range<usize>, prefix: &str, text: &str) -> Change {
        let nl = self.newline;
        let lines = line_start(self.source(), extent.start)..self.document.line(extent.end).end;
        let blank = prefix.trim_end();
        let above = if self.text_above(lines.start) {
            format!("{blank}{nl}")
        } else {
            String::new()
        };
        let below = if self.text_below(extent.end) {
            format!("{nl}{blank}")
        } else {
            String::new()
        };
        let into = above.len() + prefix.len();
        Change::new(lines, format!("{above}{prefix}{text}{below}"), into)
    }

    /// Removes a code block without text, fences included.
    fn remove_code(&self, extent: &Range<usize>) -> Option<Change> {
        let source = self.source();
        let is_fence = |line: &str| {
            let line = line.trim_start_matches(['>', ' ', '\t']);
            ["```", "~~~", "$$"].iter().any(|f| line.starts_with(f))
        };
        let first = line_start(source, extent.start);
        let above = line_before(source, first);
        if first == 0 || !is_fence(above) {
            return None;
        }
        let start = line_above(source, first).start;
        let below = self.document.line_after(extent.end);
        let end = below
            .filter(|line| is_fence(&source[line.clone()]))
            .map_or(self.document.line(extent.end).end, |line| line.end);
        let prefix = container_prefix(above);
        let into = prefix.len();
        Some(Change::new(start..end, prefix, into))
    }

    /// Delete without a selection.
    pub fn delete(&self, word: bool) -> Option<Change> {
        let (item, _, extent) = self.here()?;
        if self.cursor < extent.end {
            let end = self.step(true, word)?.min(extent.end);
            return Some(Change::new(self.cursor..end, String::new(), 0));
        }
        let plain = |item: usize| {
            matches!(
                self.document.items.get(item).map(|i| &i.kind),
                Some(ItemKind::Text {
                    role: Role::Body | Role::Heading(_),
                    ..
                })
            ) && !self.document.is_html(item)
        };
        let next = self.document.items.get(item + 1)?;
        if !plain(item) {
            return None;
        }
        if matches!(next.kind, ItemKind::Rule) {
            let end = self.document.line(next.source).end;
            return Some(Change::new(self.cursor..end, String::new(), 0));
        }
        let start = self.document.extent((item + 1, 0))?.start;
        plain(item + 1).then(|| Change::new(self.cursor..start, String::new(), 0))
    }

    /// The items of the table or code block an item is part of; `None` for other items.
    fn structure(&self, item: usize) -> Option<Range<usize>> {
        let items = &self.document.items;
        let joined =
            |upper: usize| match (&items[upper].kind, items.get(upper + 1).map(|i| &i.kind)) {
                (ItemKind::Row { weights: a, .. }, Some(ItemKind::Row { weights: b, .. })) => {
                    std::rc::Rc::ptr_eq(a, b)
                }
                (
                    ItemKind::Text {
                        role: Role::Code { last: false, .. },
                        ..
                    },
                    _,
                ) => true,
                _ => false,
            };
        match items[item].kind {
            ItemKind::Row { .. }
            | ItemKind::Text {
                role: Role::Code { .. },
                ..
            } => {
                let (mut start, mut end) = (item, item);
                while start > 0 && joined(start - 1) {
                    start -= 1;
                }
                while end + 1 < items.len() && joined(end) {
                    end += 1;
                }
                Some(start..end + 1)
            }
            _ if self.document.is_html(item) => Some(item..item + 1),
            _ => None,
        }
    }

    /// Replaces the selection by `insert`. A table or code block that is selected only in part
    /// keeps its structure and loses the selected text.
    pub fn replace_selection(&self, insert: &str) -> Option<Change> {
        let (start, end) = (self.anchor.min(self.cursor), self.anchor.max(self.cursor));
        let whole = || Some(Change::new(start..end, insert.to_owned(), insert.len()));
        let (first, last) = (self.document.part_at(start)?, self.document.part_at(end)?);
        if first == last {
            return whole();
        }
        let (above, below) = (self.structure(first.0), self.structure(last.0));
        let is_code = matches!(self.document.items[first.0].kind, ItemKind::Text { .. });
        if (above.is_none() && below.is_none()) || (above == below && is_code) {
            return whole();
        }
        let mut cuts: Vec<Range<usize>> = Vec::new();
        let mut contents = |items: Range<usize>| {
            let texts = self.document.items[items].iter().flat_map(Item::texts);
            for segment in texts.flat_map(|t| t.segments()) {
                let cut = segment.start.max(start)..segment.end.min(end);
                if cut.start < cut.end {
                    cuts.push(cut);
                }
            }
        };
        let from = above.as_ref().map_or(first.0, |s| s.end);
        let to = below.as_ref().map_or(last.0 + 1, |s| s.start);
        if let Some(above) = &above {
            contents(first.0..above.end.min(last.0 + 1));
        }
        if let Some(below) = &below
            && above != Some(below.clone())
        {
            contents(below.start.max(first.0)..last.0 + 1);
        }
        if from < to {
            let items = &self.document.items;
            let begin = start.max(if above.is_some() {
                items[from].source
            } else {
                0
            });
            let finish = match &below {
                Some(_) => (from..to).rev().find_map(|i| {
                    let parts = items[i].texts().len();
                    self.document.extent((i, parts.checked_sub(1)?))
                }),
                None => Some(start..end),
            };
            let finish = finish.map_or(begin, |e| e.end.min(end));
            if begin < finish {
                cuts.push(begin..finish);
            }
        }
        cuts.sort_by_key(|c| c.start);
        let mut out = insert.to_owned();
        let mut at = start;
        for cut in cuts {
            out.push_str(&self.source()[at..cut.start.max(at)]);
            at = at.max(cut.end);
        }
        out.push_str(&self.source()[at..end]);
        Some(Change::new(start..end, out, insert.len()))
    }

    /// What typing or pasting `input` means at the cursor.
    pub fn insert(&self, input: &str) -> Option<Change> {
        let (item, _, extent) = self.here()?;
        let selected = self.anchor != self.cursor;
        let line = self.document.line(self.cursor);
        let mut text = input.replace("\r\n", "\n").replace('\r', "\n");
        match &self.document.items[item].kind {
            ItemKind::Row { .. } => {
                // A cell is one line, and a bar would start the next cell.
                text = text.trim_end_matches('\n').replace('\n', " ");
                text = text.replace("\\|", "|").replace('|', "\\|");
            }
            ItemKind::Rule => return None,
            ItemKind::Text { role, .. } => {
                let is_code = matches!(role, Role::Code { .. });
                let before = &self.source()[line.start..self.cursor];
                // Markdown drops spaces at the start of a paragraph.
                if !selected
                    && !is_code
                    && self.cursor <= extent.start
                    && text.trim_matches(' ').is_empty()
                    && (before.is_empty() || before.ends_with([' ', '\t', '>']))
                {
                    return Some(Change::go(self.cursor));
                }
                let prefix = container_prefix(self.head(self.cursor, item));
                // An open fence would turn all the text below into code.
                let opened = before
                    .strip_prefix(prefix.as_str())
                    .map(|b| format!("{b}{text}"));
                if let Some(fence @ ("```" | "~~~" | "$$")) = opened.as_deref()
                    && !selected
                    && !is_code
                    && self.cursor == line.end
                {
                    let nl = self.newline;
                    let insert = format!("{text}{nl}{prefix}{nl}{prefix}{fence}");
                    let into = text.len() + nl.len() + prefix.len();
                    return Some(Change::new(self.cursor..self.cursor, insert, into));
                }
                if text.contains('\n') {
                    text = text.replace('\n', &format!("{}{prefix}", self.newline));
                }
            }
        }
        if !selected
            && extent.is_empty()
            && let Some(change) = self.close_gap(item, &text)
        {
            return Some(change);
        }
        self.replace_selection(&text)
    }

    /// Types the first text of a nested list entry and removes the blank line that `indent`
    /// put above it.
    fn close_gap(&self, item: usize, text: &str) -> Option<Change> {
        let source = self.source();
        let (line, marker) = self.entry(item)?;
        let start = line_above(source, line).start;
        let parent = line_before(source, start);
        let (depth, _) = list_marker(parent)?;
        if !source[start..line].trim().is_empty() || depth >= marker.start - line {
            return None;
        }
        let insert = format!("{}{text}", &source[line..self.cursor]);
        let into = insert.len();
        Some(Change::new(start..self.cursor, insert, into))
    }

    /// Tab and Shift+Tab: the next or previous table cell, or the level of a list entry.
    pub fn tab(&self, back: bool) -> Option<Change> {
        let (item, part, _) = self.here()?;
        let count = self.document.items[item].texts().len();
        match self.document.items[item].kind {
            ItemKind::Row { .. } => {
                let last = part + 1 == count;
                let is_row = |i: usize| self.structure(item).is_some_and(|s| s.contains(&i));
                if !back && last && !is_row(item + 1) {
                    return self.next_row(item, count);
                }
                if back && part == 0 && !(item > 0 && is_row(item - 1)) {
                    return None;
                }
                let to = self.neighbor((item, part), !back)?;
                let cell = self.document.part_at(to)?;
                Some(Change::go(self.document.extent(cell)?.end))
            }
            ItemKind::Text {
                role: Role::Code { .. },
                ..
            } if !back => self.insert("    "),
            _ => self.indent(back),
        }
    }

    /// Moves a list entry with everything below it one level in or out.
    fn indent(&self, outdent: bool) -> Option<Change> {
        let source = self.source();
        let (item, _, _) = self.here()?;
        let (first, marker) = self.entry(item)?;
        let spaces = |line: &str| line.len() - line.trim_start_matches(' ').len();
        let level = marker.start - first;
        // Entries in quotes, behind tabs or directly in another entry stay where they are.
        if spaces(&source[first..marker.end]) != level {
            return None;
        }
        // The entry above that this one belongs to, or belongs beside.
        let mut at = first;
        let (target, number) = loop {
            if at == 0 {
                return None;
            }
            let above = line_above(source, at);
            let line = &source[above.clone()];
            at = above.start;
            let depth = spaces(line);
            if line.trim().is_empty() || depth > level || (outdent && depth == level) {
                continue;
            }
            let found = list_marker(line).filter(|m| m.0 >= depth);
            match found {
                Some((_, length)) if outdent => {
                    break (depth, next_marker(&line[depth..depth + length]));
                }
                Some((_, length)) if depth == level => break (level + length + 1, "1".to_owned()),
                _ if outdent => {}
                _ => return None,
            }
        };
        // An empty entry directly below a text would turn that into a heading, so there is a
        // blank line between them until something is typed; see `insert`.
        let is_empty = source[marker.end..self.document.line(first).end]
            .trim()
            .is_empty();
        let above = line_before(source, first);
        let direct = !above.trim().is_empty() && spaces(above) == level;
        let gap = if !outdent && is_empty && direct {
            self.newline
        } else {
            ""
        };
        let begin = if outdent && is_empty && above.trim().is_empty() {
            line_above(source, first).start
        } else {
            first
        };
        let mut lines = vec![first];
        let mut end = self.document.line(first).end;
        let mut below = self.document.line_after(first);
        while let Some(line) = below {
            let text = &source[line.clone()];
            if !text.trim().is_empty() {
                if spaces(text) <= level {
                    break;
                }
                end = line.end;
            }
            lines.push(line.start);
            below = self.document.line_after(line.start);
        }
        lines.retain(|&l| l < end);
        let mut out = gap.to_owned();
        let mut cursor = 0;
        for (index, &start) in lines.iter().enumerate() {
            let line = self.document.line(start);
            let mut from = start;
            if !source[line.clone()].trim().is_empty() {
                let depth = spaces(&source[line.clone()]);
                out.extend(std::iter::repeat_n(
                    ' ',
                    (depth + target).saturating_sub(level),
                ));
                from = start + depth;
            }
            let old = &source[marker.clone()];
            // A numbered list starts with 1, otherwise it could not start below a text.
            if index == 0 && old.len() > 1 {
                let digits: String = number.chars().take_while(char::is_ascii_digit).collect();
                out.push_str(if digits.is_empty() { "1" } else { &digits });
                from = marker.end - 1;
            }
            if self.cursor >= from {
                cursor = out.len() + self.cursor - from;
            }
            let next = lines.get(index + 1).copied().unwrap_or(end);
            out.push_str(&source[from..next]);
        }
        Some(Change::new(begin..end, out, cursor))
    }

    /// Switches a format on or off for the selection, or for the word at the cursor.
    pub fn format(&self, format: Format) -> Option<Change> {
        let source = self.source();
        let marker = format.marker();
        let (mut start, mut end) = (self.anchor.min(self.cursor), self.anchor.max(self.cursor));
        let caret = start == end;
        let (_, _, here) = self.here()?;
        if caret {
            let line = self.document.line(start);
            let word = word_at(&source[..here.end.max(start)], start);
            if source[word.clone()].contains(char::is_alphanumeric) && word.start >= here.start {
                (start, end) = (word.start, word.end);
            } else if source[line].trim_start_matches(['>', ' ', '\t']).is_empty() {
                // Markers alone in a line would be a rule.
                return None;
            }
        }
        let (first, last) = (self.document.part_at(start)?, self.document.part_at(end)?);
        let mut edits: Vec<(Range<usize>, Option<Element>)> = Vec::new();
        for item in first.0..=last.0 {
            for text in self.document.items[item].texts() {
                let (Text::Inline { .. }, Some(extent)) = (text, text.extent()) else {
                    continue;
                };
                let part = if caret {
                    start..end
                } else {
                    start.max(extent.start)..end.min(extent.end)
                };
                if part.start > part.end || (part.is_empty() && !caret) {
                    continue;
                }
                // Markers beside spaces have no effect.
                let content = &source[part.clone()];
                let left = content.len() - content.trim_start().len();
                let part = if content.trim().is_empty() {
                    part
                } else {
                    part.start + left..part.start + left + content.trim().len()
                };
                let found = self.document.token_ranges(text, &part, |tokens, range| {
                    enclosing(tokens, range, format)
                });
                edits.push((part, found));
            }
        }
        let remove = edits.first()?.1.is_some();
        // The whole change as one replacement, following both ends of the selection.
        let begin = edits
            .iter()
            .map(|(p, f)| f.as_ref().map_or(p.start, |f| f[0].start))
            .min()?;
        let finish = edits
            .iter()
            .map(|(p, f)| f.as_ref().map_or(p.end, |f| f[0].end))
            .max()?;
        let mut out = String::new();
        let mut at = begin;
        let mut ends = (None, 0);
        let anchor = if caret { self.cursor } else { start };
        let mut copy = |out: &mut String, at: &mut usize, to: usize| {
            if *at <= anchor && anchor <= to {
                ends.0 = ends.0.or(Some(begin + out.len() + anchor - *at));
            }
            out.push_str(&source[*at..to.max(*at)]);
            *at = to.max(*at);
            ends.1 = begin + out.len();
        };
        for (part, found) in edits {
            match (remove, found) {
                (true, Some([whole, content])) => {
                    copy(&mut out, &mut at, whole.start);
                    at = content.start;
                    copy(&mut out, &mut at, content.end);
                    at = whole.end;
                }
                (false, None) => {
                    if part.start > at {
                        copy(&mut out, &mut at, part.start);
                    }
                    out.push_str(marker);
                    copy(&mut out, &mut at, part.end);
                    out.push_str(marker);
                }
                _ => {}
            }
        }
        let limit = begin + out.len();
        let from = ends.0.unwrap_or(begin).min(limit);
        Some(Change {
            range: begin..finish,
            insert: out,
            cursor: if caret { from } else { ends.1 },
            anchor: (!caret).then_some(from),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::build;

    /// Runs `change` on a text in which `¦` is the cursor and an optional `‹` the other end of
    /// the selection, and returns the new text in the same form.
    fn after(text: &str, change: impl Fn(&Composer) -> Option<Change>) -> String {
        let mut source = text.replace('‹', "");
        let cursor = source.find('¦').expect("cursor");
        source = source.replace('¦', "");
        let mut anchor = cursor;
        if let Some(at) = text.find('‹') {
            anchor = at
                - if text[..at].contains('¦') {
                    '¦'.len_utf8()
                } else {
                    0
                };
        }
        let mut document = build(source.clone());
        // As in the view.
        if anchor == cursor {
            document.show_line(cursor);
        }
        let composer = Composer {
            document: &document,
            newline: if text.contains('\r') { "\r\n" } else { "\n" },
            anchor,
            cursor,
        };
        let Some(change) = change(&composer) else {
            return "-".to_owned();
        };
        source.replace_range(change.range, &change.insert);
        source.insert(change.cursor, '¦');
        if let Some(at) = change.anchor {
            source.insert(at, '‹');
        }
        source
    }

    fn check(cases: &[(&str, &str)], change: impl Fn(&Composer) -> Option<Change>) {
        for (before, _) in cases.iter().filter(|(b, _)| b.contains('\n')) {
            // With Windows line breaks the same happens, and no other breaks come in.
            let windows = after(&before.replace('\n', "\r\n"), &change);
            assert_eq!(windows.replace("\r\n", "\n"), after(before, &change));
            assert_eq!(
                windows.matches('\n').count(),
                windows.matches("\r\n").count()
            );
        }
        let wrong: Vec<String> = cases
            .iter()
            .map(|(before, expected)| (before, expected, after(before, &change)))
            .filter(|(_, expected, found)| *expected != found)
            .map(|(before, expected, found)| format!("{before:?}: {found:?}, not {expected:?}"))
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn enter_makes_a_new_block() {
        check(
            &[
                ("one¦", "one\n\n¦"),
                ("one¦\n", "one\n\n¦\n"),
                ("one¦\n\ntwo\n", "one\n\n¦\n\ntwo\n"),
                ("one ¦two\n", "one\n\n¦two\n"),
                ("one¦\ntwo\n", "one\n\n¦two\n"),
                ("¦one\n", "¦\n\none\n"),
                ("# T¦\ntext\n", "# T\n\n¦\n\ntext\n"),
                ("# T¦ #\n", "# T #\n\n¦\n"),
                ("# T\n¦text\n", "# T\n\n¦\n\ntext\n"),
                ("> one¦\n", "> one\n>\n> ¦\n"),
                ("> one\n>\n> ¦\n", "> one\n>\n¦\n"),
                // Lists go on, and end at an empty entry.
                ("- a¦\n", "- a\n- ¦\n"),
                ("9. a¦b\n", "9. a\n10. ¦b\n"),
                ("- [x] a¦\n", "- [x] a\n- [ ] ¦\n"),
                ("> - a¦\n", "> - a\n> - ¦\n"),
                ("- a\n- ¦\n", "- a\n\n¦\n"),
                ("- a\n- ¦\n- c\n", "- a\n\n¦\n\n- c\n"),
                ("- a\n- [ ] ¦\n", "- a\n\n¦\n"),
                ("- a\n  - b\n  - ¦\n", "- a\n  - b\n- ¦\n"),
                ("- a\n\n  - ¦\n", "- a\n- ¦\n"),
                // A second paragraph in an entry stays there.
                ("- a\n\n  b¦\n", "- a\n\n  b\n\n  ¦\n"),
                ("```\n  a¦\n```\n", "```\n  a\n  ¦\n```\n"),
                ("| a | b |¦", "| a | b |\n| --- | --- |\n| ¦ |  |"),
                (
                    "|a|b|\n|-|-|\n|c¦|d|\n|e|f|\n",
                    "|a|b|\n|-|-|\n|c|d|\n|e¦|f|\n",
                ),
                ("|a|b|\n|-|-|\n|c¦|d|\n", "|a|b|\n|-|-|\n|c|d|\n| ¦ |  |\n"),
                ("|a¦|b|\n|-|-|\n", "|a|b|\n|-|-|\n| ¦ |  |\n"),
            ],
            |c| c.enter(),
        );
        check(
            &[
                ("> a¦b\n", "> a  \n> ¦b\n"),
                ("- a¦\n", "- a  \n  ¦\n"),
                ("|a¦|\n|-|\n", "|a<br>¦|\n|-|\n"),
            ],
            |c| c.line_break(),
        );
    }

    #[test]
    fn a_paragraph_can_be_added_beyond_a_table_or_code() {
        check(
            &[
                ("|a¦|\n|-|\n", "|a|\n|-|\n\n¦"),
                ("```\na¦\n```", "```\na\n```\n\n¦"),
                ("a¦\n", "-"),
            ],
            |c| c.beyond(true),
        );
        check(
            &[
                ("|a¦|\n|-|\n", "¦\n\n|a|\n|-|\n"),
                ("---\na¦: b\n---\n", "-"),
            ],
            |c| c.beyond(false),
        );
    }

    #[test]
    fn backspace_joins_blocks_and_removes_their_markers() {
        check(
            &[
                ("ab¦", "a¦"),
                ("a**b**¦", "a**b*¦"),
                ("one\n\n¦two\n", "one¦two\n"),
                ("one\n\n¦\n\ntwo\n", "one¦\n\ntwo\n"),
                ("> a\n> ¦b\n", "> a¦b\n"),
                ("## ¦T\n", "¦T\n"),
                ("- ¦a\n", "¦a\n"),
                ("- a\n- ¦b\n- c\n", "- a\n\n¦b\n\n- c\n"),
                ("- a\n  - ¦b\n", "- a\n- ¦b\n"),
                ("- [ ] ¦a\n", "¦a\n"),
                ("> ¦a\n> b\n", "¦a\nb\n"),
                ("> a\n>\n> ¦\n", "> a\n>\n¦\n"),
                ("a\n\n---\n\n¦b\n", "a\n\n¦b\n"),
                ("|a|\n|-|\n\n¦b\n", "|a¦|\n|-|\n\nb\n"),
                ("|a|\n|-|\n\n¦\n", "|a¦|\n|-|\n"),
                ("```\na\n```\n\n¦\n", "```\na¦\n```\n"),
                ("x\n\n```\n¦\n```\n", "x\n\n¦\n"),
                ("¦a", "-"),
            ],
            |c| c.backspace(false),
        );
        check(
            &[("one two¦", "one ¦"), ("one\n\n¦two\n", "one¦two\n")],
            |c| c.backspace(true),
        );
        check(
            &[
                ("¦ab", "¦b"),
                ("a¦\n\n- b\n", "a¦b\n"),
                ("a¦\n\n---\n", "a¦\n"),
                ("a¦\n\n|b|\n|-|\n", "-"),
            ],
            |c| c.delete(false),
        );
    }

    fn typed(input: &str) -> impl Fn(&Composer) -> Option<Change> {
        move |c| c.insert(input)
    }

    #[test]
    fn typing_keeps_the_structure() {
        check(&[("|a¦|\n|-|\n", "|a\\|b¦|\n|-|\n")], typed("|b"));
        check(&[("|a¦|\n|-|\n", "|ax y¦|\n|-|\n")], typed("x\ny\n"));
        check(&[("> a¦\n", "> ax\n> y¦\n")], typed("x\ny"));
        check(&[("- a\n\n  - ¦\n", "- a\n  - x¦\n")], typed("x"));
        check(
            &[("a\n\n``¦\n\nb\n", "a\n\n```\n¦\n```\n\nb\n")],
            typed("`"),
        );
        check(
            &[
                ("a\n\n¦\n", "a\n\n¦\n"),
                ("-¦\n", "- ¦\n"),
                ("a¦\n", "a ¦\n"),
            ],
            typed(" "),
        );
    }

    #[test]
    fn deleting_a_selection_spares_tables_and_code() {
        check(
            &[
                ("a‹b\n\n# c¦d\n", "a¦d\n"),
                (
                    "a‹b\n\n|x|y|\n|-|-|\n|z¦w|v|\n",
                    "a¦\n\n|||\n|-|-|\n|w|v|\n",
                ),
                (
                    "|x‹y|y|\n|-|-|\n|z|v|\n\nab¦c\n",
                    "|x¦||\n|-|-|\n|||\n\nc\n",
                ),
                ("|a‹b|c¦d|\n|-|-|\n", "|a¦|d|\n|-|-|\n"),
                ("a‹b\n\n```\nx\n```\n\nc¦d\n", "a¦d\n"),
                ("a‹b\n\n```\nx¦y\n```\n", "a¦\n\n```\ny\n```\n"),
                ("```\na‹b\nc¦d\n```\n", "```\na¦d\n```\n"),
            ],
            |c| c.replace_selection(""),
        );
    }

    #[test]
    fn lines_without_text_are_shown_while_the_cursor_is_there() {
        for (text, cursor, shown) in [
            ("a\n\n***\n\nb\n", 6, "***"),
            ("> ---\n", 5, "---"),
            ("[x]: u\n\n[x]\n", 3, "[x]: u"),
            ("> [!NOTE]\n> b\n", 9, "[!NOTE]"),
            ("a\n\n\n\nb\n", 3, ""),
        ] {
            let mut document = build(text.to_owned());
            let before = document.items.clone();
            assert!(document.show_line(cursor).is_some(), "{text:?}");
            let at = document.position(cursor, None).expect("place");
            let item = &document.items[at.item].texts()[0];
            assert_eq!(document.shown(item, None).text(), shown);
            assert_eq!(document.source_of(at, None, false), Some(cursor));
            document.hide_line();
            assert_eq!(document.items, before);
        }
        // Everything else has its text already.
        for (text, cursor) in [
            ("- a\n", 0),
            ("# a\n", 1),
            ("|a|\n|-|\n", 5),
            ("```\nx\n```\n", 1),
        ] {
            assert!(
                build(text.to_owned()).show_line(cursor).is_none(),
                "{text:?}"
            );
        }
        check(&[("***¦", "***\n\n¦")], |c| c.enter());
    }

    #[test]
    fn html_is_only_changed_as_source() {
        check(
            &[
                // Texts beside it do not join it.
                ("<p>a</p>\n\n¦b\n", "<p>a¦</p>\n\nb\n"),
                ("<p>a</p>\n\n¦\n\nb\n", "<p>a¦</p>\n\n\nb\n"),
                ("<p>a¦</p>\n", "<p>¦</p>\n"),
            ],
            |c| c.backspace(false),
        );
        check(&[("a¦\n\n<p>b</p>\n", "-")], |c| c.delete(false));
        check(&[("<p>a¦</p>\n", "<p>a\n¦</p>\n")], |c| c.enter());
        check(&[("‹a\n\n<p>bc¦d</p>\n", "x¦\n\n<p>d</p>\n")], |c| {
            c.insert("x")
        });
        check(&[("<p>a¦</p>\n", "<p>a</p>\n\n¦")], |c| c.beyond(true));
    }

    #[test]
    fn lists_change_their_level() {
        check(
            &[
                ("- a\n- b¦\n  c\n- d\n", "- a\n  - b¦\n    c\n- d\n"),
                ("1. a\n2. b¦\n", "1. a\n   1. b¦\n"),
                ("- a¦\n", "-"),
                ("- a\n- ¦\n", "- a\n\n  - ¦\n"),
                ("|a¦|b|\n|-|-|\n", "|a|b¦|\n|-|-|\n"),
                ("|a|b¦|\n|-|-|\n", "|a|b|\n|-|-|\n| ¦ |  |\n"),
            ],
            |c| c.tab(false),
        );
        check(
            &[
                ("1. a\n   1. b¦\n", "1. a\n2. b¦\n"),
                ("- a\n  - b\n    - c¦\n", "- a\n  - b\n  - c¦\n"),
                ("- a\n  - ¦b\n    - c\n", "- a\n- ¦b\n  - c\n"),
                ("|a|b¦|\n|-|-|\n", "|a¦|b|\n|-|-|\n"),
            ],
            |c| c.tab(true),
        );
    }

    #[test]
    fn formats_are_switched_on_and_off() {
        check(
            &[
                ("one t¦wo", "one **t¦wo**"),
                ("one **t¦wo**", "one t¦wo"),
                ("**one t¦wo**", "one t¦wo"),
                ("‹one ¦two", "**‹one¦** two"),
                ("a ‹b\n\nc¦ d", "a **‹b**\n\n**c¦** d"),
                ("*o¦ne*", "***o¦ne***"),
                ("***o¦ne***", "*o¦ne*"),
                ("a ¦", "a **¦**"),
                ("a\n\n¦", "-"),
                ("> one\n> t¦wo", "> one\n> **t¦wo**"),
            ],
            |c| c.format(Format::Bold),
        );
        check(&[("`a b¦`", "a b¦"), ("a¦", "`a¦`")], |c| {
            c.format(Format::Code)
        });
    }

    #[test]
    fn stepping_visits_every_shown_character() {
        let text = "a **b** &amp; c\n> d\n> e\n\n---\n\n|x||\n|-|-|\n- \n- [ ] f\n\n```\ng\n```\n";
        let document = build(text.to_owned());
        let walk = |mut at: usize, forward| {
            let mut places = vec![at];
            loop {
                let composer = Composer {
                    document: &document,
                    newline: "\n",
                    anchor: at,
                    cursor: at,
                };
                let Some(next) = composer.step(forward, false) else {
                    break places;
                };
                assert!(if forward { next > at } else { next < at });
                at = next;
                places.push(at);
            }
        };
        let forward = walk(0, true);
        let mut back = walk(*forward.last().expect("steps"), false);
        back.reverse();
        assert_eq!(forward, back);
        // Through the markers of the bold text and the entity, but not through "> ".
        assert!(forward.starts_with(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]));
        assert!(!forward.contains(&(text.find("> e").expect("quote") + 1)));
        assert_eq!(forward.last(), text.find("g\n").map(|g| g + 1).as_ref());
    }
}
