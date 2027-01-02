//! Virtualized layout and painting: only items near the viewport are shaped.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Stretch, Style as FontStyle, SwashCache,
    SwashContent, Weight,
};
use ferrumd_editor::Search;
use ferrumd_syntax::Align;

use crate::canvas::Canvas;
use crate::content::{Document, Item, ItemKind, Role, Span, Style, Text};
use crate::highlight::Ink;
use crate::html::Length;
use crate::images::Images;
use crate::languages::{self, Id, State};
use crate::scroll::{self, MARGIN, Spot, offset_at, spot};
use crate::theme::{LIGHT, Theme};

/// Widest text column in logical pixels.
const COLUMN_WIDTH: f32 = 820.0;
/// Font size of ordinary text in logical pixels.
const BODY_SIZE: f32 = 16.0;
/// Space above and below an image together, in logical pixels.
const IMAGE_SPACE: f32 = 8.0;
/// Font size of text that an image stands for.
const HIDDEN_SIZE: f32 = 0.01;
/// Shaped items kept on each side of the viewport.
const CACHE_MARGIN: usize = 100;

/// Converts a theme color for the text renderer.
pub(crate) fn color(value: u32) -> cosmic_text::Color {
    cosmic_text::Color::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// Font size and line height for a kind of text.
pub(crate) fn metrics(role: Role, scale: f32) -> Metrics {
    let (size, leading) = match role {
        Role::Body => (BODY_SIZE, 1.6),
        Role::Code { .. } => (14.0, 1.45),
        Role::Heading(level) => (
            [30.0, 24.0, 20.0, 17.0, 16.0, 15.0][usize::from(level.clamp(1, 6)) - 1],
            1.3,
        ),
    };
    Metrics::new(size * scale, (size * leading * scale).round())
}

/// Space above and below the text of a code panel; only its ends have any.
fn code_padding(role: Role, scale: f32) -> (f32, f32) {
    let pad = |on: bool| if on { 8.0 * scale } else { 0.0 };
    match role {
        Role::Code { first, last, .. } => (pad(first), pad(last)),
        _ => (0.0, 0.0),
    }
}

/// Whether an item is the first piece of a code block, and the language of it.
fn code_of(item: &Item) -> Option<(bool, Id)> {
    match item.kind {
        ItemKind::Text {
            role: Role::Code {
                first, language, ..
            },
            ..
        } => Some((first, language)),
        _ => None,
    }
}

/// Splits code into parts with colors. A line end belongs to the part before it.
fn code_parts(text: &str, language: Id, mut state: State) -> Vec<(Range<usize>, Ink)> {
    let mut parts: Vec<(Range<usize>, Ink)> = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let content = line.strip_suffix('\n').unwrap_or(line);
        for (range, ink) in languages::spans(language, state, content) {
            parts.push((start + range.start..start + range.end, ink));
        }
        state = languages::advance(language, state, content);
        start += line.len();
        match parts.last_mut() {
            Some((last, _)) => last.end = start,
            None => parts.push((0..start, Ink::Text)),
        }
    }
    parts
}

/// A position in the shown text. Items and parts (table cells) are counted in reading order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub item: usize,
    pub part: usize,
    /// Byte offset in the text of the part.
    pub offset: usize,
}

/// A shaped text within an item: its only one, or a table cell.
struct Part {
    buffer: Buffer,
    /// Offset from the left and top edge of the item's body.
    x: f32,
    y: f32,
    /// Targets of the links; glyph metadata refers to them.
    links: Vec<Rc<str>>,
    /// Images; glyph metadata refers to them as well.
    pictures: Vec<Picture>,
}

/// An image in a text, where the text has a glyph as wide and a line at least as high.
struct Picture {
    address: Rc<str>,
    /// In pixels, as it is shown.
    width: usize,
    height: usize,
}

/// The number of the link and the picture of a glyph.
fn references(metadata: usize) -> (Option<usize>, Option<usize>) {
    let number = |shift: u32| (metadata >> shift & 0xff_ffff).checked_sub(1);
    (number(16), number(40))
}

impl Part {
    /// Byte offset of each buffer line within the part's text.
    fn line_starts(&self) -> Vec<usize> {
        let mut start = 0;
        self.buffer
            .lines
            .iter()
            .map(|line| {
                let this = start;
                start += line.text().len() + 1;
                this
            })
            .collect()
    }

    /// How far the text of the first line is below the top, because an image makes it higher.
    fn lead(&self) -> f32 {
        let first = self.buffer.layout_runs().next();
        first.map_or(0.0, |run| {
            (run.line_height - self.buffer.metrics().line_height) / 2.0
        })
    }

    /// Bytes of text in the part.
    fn length(&self) -> usize {
        let lines = self.buffer.lines.iter();
        lines
            .map(|l| l.text().len() + 1)
            .sum::<usize>()
            .saturating_sub(1)
    }
}

/// The alignment for shaping.
fn line_align(align: Align) -> Option<cosmic_text::Align> {
    match align {
        Align::None | Align::Left => None,
        Align::Center => Some(cosmic_text::Align::Center),
        Align::Right => Some(cosmic_text::Align::Right),
    }
}

/// An item ready to be painted.
struct Shaped {
    parts: Vec<Part>,
    height: f32,
}

/// The cursor while the formatted text is edited, as places in the source.
#[derive(Debug, Clone, Copy)]
struct Writing {
    cursor: usize,
    /// Where markers are shown. That is both ends of the selection, except while the mouse
    /// selects: the text must not move below the pointer then.
    touch: Option<(usize, usize)>,
}

/// The formatted document: layout, scroll position and selection.
pub struct View {
    document: Document,
    /// Set while the text is edited here, otherwise the view is only for reading.
    writing: Option<Writing>,
    /// Horizontal position that moving up and down returns to.
    goal: Option<f32>,
    /// Text being composed by an input method, shown at the cursor.
    preedit: String,
    /// Where the selection started and where it ends now.
    selection: Option<(Position, Position)>,
    /// Exact where `exact` is set, otherwise estimated. Includes the gap above.
    heights: Vec<f32>,
    exact: Vec<bool>,
    /// Shaped items by their number.
    cache: HashMap<usize, Shaped>,
    /// The first piece of the code block that was last colored, and the states in which its
    /// pieces begin, as far as they are known.
    states: (usize, Vec<State>),
    /// Whether code in known languages is colored.
    colors: bool,
    width: f32,
    height: f32,
    scale: f32,
    /// First visible item and the pixels of it that are above the viewport. Anchoring the
    /// position to an item keeps the text still when estimated heights are corrected.
    top: usize,
    offset: f32,
    theme: &'static Theme,
    images: RefCell<Images>,
    /// The column is as wide as the window, for an image on its own.
    pub wide: bool,
}

impl View {
    /// Shows `document` from the start; `resize` must follow before anything is drawn.
    pub fn new(document: Document) -> Self {
        let count = document.items.len();
        View {
            document,
            writing: None,
            goal: None,
            preedit: String::new(),
            selection: None,
            heights: vec![0.0; count],
            exact: vec![false; count],
            cache: HashMap::new(),
            states: (0, Vec::new()),
            colors: false,
            width: 0.0,
            height: 0.0,
            scale: 1.0,
            top: 0,
            offset: 0.0,
            theme: &LIGHT,
            images: RefCell::default(),
            wide: false,
        }
    }

    /// The items of the document.
    fn items(&self) -> &[Item] {
        &self.document.items
    }

    /// Shows new content, keeping the position (for reloading the same file).
    pub fn set_document(&mut self, mut document: Document) {
        document.line_breaks = self.document.line_breaks;
        let top = self.top.min(document.items.len().saturating_sub(1));
        let (width, height, scale, theme, offset) =
            (self.width, self.height, self.scale, self.theme, self.offset);
        let (images, wide, colors) = (self.images.take(), self.wide, self.colors);
        *self = View::new(document);
        self.images = images.into();
        (self.wide, self.colors) = (wide, colors);
        // The images may have changed together with the text.
        self.images.get_mut().forget();
        (self.theme, self.top, self.offset) = (theme, top, offset);
        self.resize(width, height, scale);
    }

    /// Sets the folder that addresses of images are relative to.
    pub fn set_folder(&mut self, folder: Option<&Path>) {
        self.images.get_mut().set_folder(folder);
        self.cache.clear();
    }

    /// The document as it is shown.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Takes over a changed text. The layout of what stayed the same is kept. While writing,
    /// `write_at` must follow, because the places of cursor and selection are still old.
    pub fn update(&mut self, text: &str) {
        self.selection = None;
        self.hide_line();
        self.states.1.clear();
        match self.document.update(text) {
            Some((replaced, count)) => {
                self.splice(replaced.clone(), count);
                self.recolor(replaced.start + count);
            }
            None => {
                let count = self.items().len();
                self.cache.clear();
                self.exact = vec![false; count];
                self.heights = (0..count).map(|i| self.estimate(i)).collect();
                self.top = self.top.min(count.saturating_sub(1));
            }
        }
    }

    /// Shapes the rest of a code block again if `index` is inside one: a comment that was opened
    /// before it may reach into it.
    fn recolor(&mut self, index: usize) {
        let rest = self.items()[index.min(self.items().len())..]
            .iter()
            .take_while(|item| {
                code_of(item).is_some_and(|(first, language)| !first && language > 0)
            })
            .count();
        // The height stays, because colors do not change the width of the letters.
        self.cache.retain(|i, _| !(index..index + rest).contains(i));
    }

    /// The language of a piece of code and the state in which it begins.
    fn code_state(&mut self, index: usize) -> (Id, State) {
        let Some((_, language)) = code_of(&self.items()[index]).filter(|_| self.colors) else {
            return (0, 0);
        };
        if language == 0 {
            return (0, 0);
        }
        let is_first = |i: &usize| code_of(&self.items()[*i]).is_none_or(|(first, _)| first);
        let start = (0..=index).rev().find(is_first).unwrap_or(0);
        let (known, mut states) = std::mem::take(&mut self.states);
        if known != start || states.is_empty() {
            states = vec![0];
        }
        while states.len() <= index - start {
            let last = states.len() - 1;
            let mut state = states[last];
            if let ItemKind::Text { text, .. } = &self.items()[start + last].kind {
                for span in self.document.spans(text) {
                    for line in span.text.split('\n') {
                        state = languages::advance(language, state, line);
                    }
                }
            }
            states.push(state);
        }
        let state = states[index - start];
        self.states = (start, states);
        (language, state)
    }

    /// Follows a change of the document in which `count` items took the place of others.
    fn splice(&mut self, replaced: Range<usize>, count: usize) {
        let grown = count as isize - replaced.len() as isize;
        let moved = |index: usize| index.wrapping_add_signed(grown);
        let old = std::mem::take(&mut self.cache);
        self.cache = old
            .into_iter()
            .filter(|(index, _)| !replaced.contains(index))
            .map(|(index, shaped)| {
                let after = index >= replaced.end;
                (if after { moved(index) } else { index }, shaped)
            })
            .collect();
        let fresh = replaced.start..replaced.start + count;
        let heights: Vec<f32> = fresh.clone().map(|i| self.estimate(i)).collect();
        self.heights.splice(replaced.clone(), heights);
        self.exact.splice(replaced.clone(), fresh.map(|_| false));
        if self.top >= replaced.end && self.top > replaced.start {
            self.top = moved(self.top);
        }
        self.top = self.top.min(self.items().len().saturating_sub(1));
    }

    /// Removes what is only shown because the cursor is there.
    fn hide_line(&mut self) {
        if let Some((replaced, count)) = self.document.hide_line() {
            self.splice(replaced, count);
        }
    }

    /// Shapes the item at a source position again when it is needed next.
    fn invalidate(&mut self, at: usize) {
        if let Some(index) = self.document.locate(at) {
            self.cache.remove(&index);
            self.exact[index] = false;
        }
    }

    /// Whether the text is being edited here.
    pub fn is_writing(&self) -> bool {
        self.writing.is_some()
    }

    /// Shows cursor and selection at places in the source, and with `reveal` the markers
    /// there.
    pub fn write_at(&mut self, anchor: usize, cursor: usize, reveal: bool) {
        let touch = match self.writing {
            _ if reveal => Some((anchor, cursor)),
            Some(old) => old.touch,
            None => None,
        };
        self.leave_places();
        self.writing = Some(Writing { cursor, touch });
        if anchor == cursor
            && let Some((replaced, count)) = self.document.show_line(cursor)
        {
            self.splice(replaced, count);
        }
        for at in touch.into_iter().flat_map(|(a, b)| [a, b]).chain([cursor]) {
            self.invalidate(at);
        }
        let place = |at| self.document.position(at, touch);
        self.selection = place(anchor).zip(place(cursor));
    }

    /// Hides what is only shown at the old cursor.
    fn leave_places(&mut self) {
        self.hide_line();
        if let Some(old) = self.writing {
            let limit = self.document.source().len();
            let touch = old.touch.into_iter().flat_map(|(a, b)| [a, b]);
            for at in touch.chain([old.cursor]) {
                self.invalidate(at.min(limit));
            }
        }
    }

    /// Back to reading.
    pub fn stop_writing(&mut self) {
        self.leave_places();
        self.writing = None;
        self.selection = None;
        self.preedit.clear();
    }

    /// Shows text that is still being composed.
    pub fn set_preedit(&mut self, text: String) {
        self.preedit = text;
        if let Some(writing) = self.writing {
            self.invalidate(writing.cursor);
        }
    }

    /// Whether an input method is composing text here.
    pub fn is_composing(&self) -> bool {
        !self.preedit.is_empty()
    }

    /// The source position closest to a point.
    pub fn source_at(&mut self, fonts: &mut FontSystem, x: f32, y: f32) -> Option<usize> {
        let at = self.hit(fonts, x, y)?;
        self.document.source_of(at, self.touch(), false)
    }

    /// The source of the selection: where it started and where it ends now.
    pub fn selected_source(&self) -> Option<(usize, usize)> {
        let (start, end) = self.ordered_selection()?;
        let source = |at, after| self.document.source_of(at, self.touch(), after);
        source(start, true).zip(source(end, false))
    }

    /// Where markers are shown.
    fn touch(&self) -> Option<(usize, usize)> {
        self.writing.and_then(|w| w.touch)
    }

    /// The item and the part with the cursor, and where it is relative to the left edge of the
    /// text column and the top of the item.
    fn cursor_spot(&mut self, fonts: &mut FontSystem) -> Option<(Position, Spot)> {
        let writing = self.writing?;
        let at = self.document.position(writing.cursor, writing.touch)?;
        self.shape(fonts, at.item);
        let part = self.cache[&at.item].parts.get(at.part)?;
        let offset = at.offset + self.preedit.len();
        let starts = part.line_starts();
        let line = starts.partition_point(|&s| s <= offset).saturating_sub(1);
        let found = spot(&part.buffer, line, offset - starts.get(line).unwrap_or(&0));
        let (left, top) = self.part_origin(at.item, 0.0, part);
        // Beside an image the line is higher than its text, which is in the middle.
        let height = found.height.min(part.buffer.metrics().line_height);
        let place = Spot {
            x: left - self.column().0 + found.x,
            y: top + found.y + (found.height - height) / 2.0,
            height,
        };
        Some((at, place))
    }

    /// Screen position and height of the cursor, if it is in the viewport.
    pub fn caret(&mut self, fonts: &mut FontSystem) -> Option<(f32, f32, f32)> {
        let (at, spot) = self.cursor_spot(fonts)?;
        let placed = self.place(fonts);
        let &(_, y) = placed.iter().find(|&&(index, _)| index == at.item)?;
        let y = y + spot.y;
        (y + spot.height > 0.0 && y < self.height)
            .then(|| (self.column().0 + spot.x, y, spot.height))
    }

    /// Scrolls as little as needed to make the cursor visible.
    pub fn reveal_cursor(&mut self, fonts: &mut FontSystem) {
        let Some((at, spot)) = self.cursor_spot(fonts) else {
            return;
        };
        let placed = self.place(fonts);
        let edge = (self.padding() / 2.0).min(self.height / 4.0);
        match placed.iter().find(|&&(index, _)| index == at.item) {
            Some(&(_, y)) => {
                let y = y + spot.y;
                let below = y + spot.height + edge - self.height;
                if y < edge {
                    self.offset += y - edge;
                } else if below > 0.0 {
                    self.offset += below;
                }
            }
            None if at.item < self.top => (self.top, self.offset) = (at.item, spot.y),
            None => {
                let rest = self.height - spot.height - edge - self.padding();
                (self.top, self.offset) = (at.item, spot.y - rest);
            }
        }
        self.clamp(fonts);
    }

    /// Forgets the horizontal position that moving up and down returns to.
    pub fn forget_column(&mut self) {
        self.goal = None;
    }

    /// The source position a visual line above or below the cursor. `None` at the ends.
    pub fn line_step(&mut self, fonts: &mut FontSystem, down: bool) -> Option<usize> {
        let (at, from) = self.cursor_spot(fonts)?;
        let goal = *self.goal.get_or_insert(from.x);
        let column = self.column().0;
        let inside = |view: &View, item: usize, part: usize| {
            let part = &view.cache[&item].parts[part];
            let (left, top) = view.part_origin(item, 0.0, part);
            (left - column, top)
        };
        let (left, top) = inside(self, at.item, at.part);
        let part = &self.cache[&at.item].parts[at.part];
        let lines: Vec<f32> = part.buffer.layout_runs().map(|r| r.line_top).collect();
        let current = lines.partition_point(|&line| line <= from.y - top + 0.5);
        let next = if down {
            lines.get(current)
        } else {
            current.checked_sub(2).and_then(|i| lines.get(i))
        };
        let (item, part, x, y) = match next {
            Some(&line) => (at.item, at.part, goal - left, line + 1.0),
            None => {
                let count = self.items().len();
                let mut item = at.item;
                loop {
                    item = if down { item + 1 } else { item.checked_sub(1)? };
                    if item >= count {
                        return None;
                    }
                    let texts = self.items()[item].texts();
                    if texts.iter().any(|t| t.extent().is_some()) {
                        break;
                    }
                }
                self.shape(fonts, item);
                let parts = 0..self.cache[&item].parts.len();
                let is_row = |i: usize| matches!(self.items()[i].kind, ItemKind::Row { .. });
                let part = if is_row(at.item) && is_row(item) && parts.contains(&at.part) {
                    at.part
                } else {
                    let left_of = |&p: &usize| inside(self, item, p).0 <= goal;
                    parts.rev().find(left_of).unwrap_or(0)
                };
                let runs = self.cache[&item].parts[part].buffer.layout_runs();
                let y = if down {
                    0.0
                } else {
                    runs.last().map_or(0.0, |r| r.line_top)
                };
                (item, part, goal - inside(self, item, part).0, y + 1.0)
            }
        };
        self.source_near(item, part, x, y)
    }

    /// The source of a point relative to a shaped part.
    fn source_near(&self, item: usize, number: usize, x: f32, y: f32) -> Option<usize> {
        let part = &self.cache[&item].parts[number];
        let (line, offset) = offset_at(&part.buffer, x, y);
        let to = Position {
            item,
            part: number,
            offset: part.line_starts().get(line).unwrap_or(&0) + offset,
        };
        self.document.source_of(to, self.touch(), false)
    }

    /// The source position at an end of the cursor's visual line.
    pub fn line_end(&mut self, fonts: &mut FontSystem, to_end: bool) -> Option<usize> {
        let (at, spot) = self.cursor_spot(fonts)?;
        let part = &self.cache[&at.item].parts[at.part];
        let (_, top) = self.part_origin(at.item, 0.0, part);
        let x = if to_end { f32::MAX } else { f32::MIN };
        self.source_near(at.item, at.part, x, spot.y - top + 1.0)
    }

    /// Whether a height is below the last item.
    pub fn is_below(&mut self, fonts: &mut FontSystem, y: f32) -> bool {
        let count = self.items().len();
        let placed = self.place(fonts);
        let last = placed.last().filter(|&&(index, _)| index + 1 == count);
        last.is_none_or(|&(index, top)| y >= top + self.heights[index])
            && (last.is_some() || count == 0)
    }

    /// The state in the source of the checkbox under a point.
    pub fn checkbox_at(&mut self, fonts: &mut FontSystem, x: f32, y: f32) -> Option<usize> {
        let (index, top) = self.item_at(fonts, y)?;
        let part = self.cache[&index].parts.first()?;
        let (left, above) = self.part_origin(index, top, part);
        let above = above + part.lead();
        let line = part.buffer.metrics().line_height;
        let near = x >= left - 28.0 * self.scale && x < left && y >= above && y < above + line;
        near.then(|| self.document.checkbox(index)).flatten()
    }

    /// Takes over the size of the pane; a new width or scale means a new layout.
    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        self.height = height;
        let reflow = width != self.width || scale != self.scale;
        let unshaped = self.heights.first() == Some(&0.0);
        self.width = width;
        self.scale = scale;
        if reflow || unshaped {
            self.cache.clear();
            self.exact.fill(false);
            for index in 0..self.items().len() {
                self.heights[index] = self.estimate(index);
            }
        }
    }

    /// Measures everything again, after a change of fonts.
    pub fn refit(&mut self) {
        // No pane has this width, so the next `resize` starts over.
        self.width = -1.0;
    }

    /// Left edge and width of the text column.
    fn column(&self) -> (f32, f32) {
        let limit = if self.wide { f32::MAX } else { COLUMN_WIDTH };
        scroll::column(self.width, self.scale, limit)
    }

    /// The width that is left for an item after its indentation.
    fn item_width(&self, item: &Item) -> f32 {
        (self.column().1 - item.indent * self.scale).max(50.0)
    }

    /// Guesses the height of an item that has not been shaped, from its length.
    fn estimate(&self, index: usize) -> f32 {
        let item = &self.items()[index];
        let gap = item.gap * self.scale;
        match &item.kind {
            ItemKind::Rule => gap + 2.0 * self.scale,
            ItemKind::Row { .. } => gap + BODY_SIZE * 2.2 * self.scale,
            ItemKind::Text { text, role } => {
                let metrics = metrics(*role, self.scale);
                let per_line = (self.item_width(item) / (metrics.font_size * 0.5)).max(1.0);
                let lines: f32 = text
                    .line_lengths()
                    .map(|length| (length as f32 / per_line).ceil().max(1.0))
                    .sum();
                gap + lines.max(1.0) * metrics.line_height
            }
        }
    }

    /// Shapes a text. Also returns the link targets and pictures its glyphs refer to.
    fn buffer(
        &self,
        fonts: &mut FontSystem,
        spans: &[Span],
        role: Role,
        width: f32,
        align: Option<cosmic_text::Align>,
        (language, state): (Id, State),
    ) -> (Buffer, Vec<Rc<str>>, Vec<Picture>) {
        let theme = self.theme();
        let base = metrics(role, self.scale);
        let attrs = |style: Style, link: usize| {
            let mono = matches!(role, Role::Code { .. }) || style.has(Style::CODE);
            let mut attrs = Attrs::new()
                .family(if mono {
                    Family::Monospace
                } else {
                    Family::SansSerif
                })
                .color(color(if style.has(Style::LINK) {
                    theme.link
                } else if style.has(Style::MUTED) {
                    theme.muted
                } else {
                    theme.text
                }))
                .metadata(usize::from(style.0) | link << 16);
            if style.has(Style::BOLD) {
                attrs = attrs.weight(Weight::BOLD);
            }
            if style.has(Style::ITALIC) {
                attrs = attrs.style(FontStyle::Italic);
            }
            if style.has(Style::SMALL) {
                attrs = attrs.metrics(Metrics::new(base.font_size * 0.75, base.line_height));
            }
            attrs
        };
        let mut buffer = Buffer::new_empty(base);
        buffer.set_tab_width(4);
        buffer.set_size(Some(width), None);
        // Workaround for cosmic-text: text in the default attributes is not recorded as a span,
        // and the fast path for ASCII words then gives "**a**," a bold comma. A default that no
        // real span uses forces every span to be recorded. See docs/known-issues.md.
        let unused = attrs(Style::default(), 0).stretch(Stretch::UltraCondensed);
        let mut links: Vec<Rc<str>> = Vec::new();
        let mut pictures = Vec::new();
        let mut rich: Vec<(&str, Attrs)> = spans
            .iter()
            .flat_map(|span| {
                // Link 0 means none.
                let link = span.link.as_ref().map_or(0, |target| {
                    if links.last() != Some(target) {
                        links.push(target.clone());
                    }
                    links.len()
                });
                let text = span.text.as_str();
                let attrs = attrs(span.style, link);
                let Some(picture) = self.picture(span, width) else {
                    return [(text, attrs), ("", unused.clone())];
                };
                // The text that stands for the image keeps its place, but is too small to see.
                // Its first character is as wide as the image, and its line as high.
                let line = picture.height as f32 + IMAGE_SPACE * self.scale;
                let first = text.chars().next().map_or(0, char::len_utf8);
                let wide = picture.width as f32 / HIDDEN_SIZE;
                pictures.push(picture);
                let style = usize::from(Style::HIDDEN.0) | link << 16;
                let rest = attrs
                    .metrics(Metrics::new(HIDDEN_SIZE, line))
                    .metadata(style);
                let hidden = rest.clone().metadata(style | pictures.len() << 40);
                [
                    (&text[..first], hidden.letter_spacing(wide)),
                    (&text[first..], rest),
                ]
            })
            .filter(|(text, _)| !text.is_empty())
            .collect();
        if let ([(text, plain)], true) = (&rich[..], language > 0) {
            let (text, plain) = (*text, plain.clone());
            rich = code_parts(text, language, state)
                .into_iter()
                .map(|(range, ink)| (&text[range], plain.clone().color(color(ink.color(theme)))))
                .collect();
        }
        buffer.set_rich_text(rich, &unused, Shaping::Advanced, align);
        buffer.shape_until_scroll(fonts, false);
        (buffer, links, pictures)
    }

    /// The image a span stands for, no wider than the text, if it can be shown.
    fn picture(&self, span: &Span, limit: f32) -> Option<Picture> {
        let image = span.image.as_ref()?;
        let (width, height) = self.images.borrow_mut().size(&image.address)?;
        let (width, height) = (width as f32 * self.scale, height as f32 * self.scale);
        let pixels = |length| match length {
            Length::Pixels(pixels) => pixels * self.scale,
            Length::Share(share) => share * limit,
        };
        // One given side alone keeps the shape of the image.
        let (width, height) = match (image.width.map(pixels), image.height.map(pixels)) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, height * w / width),
            (None, Some(h)) => (width * h / height, h),
            (None, None) => (width, height),
        };
        // Some room is left for the hidden text behind the image.
        let shrink = ((limit - 2.0) / width).min(1.0);
        Some(Picture {
            address: image.address.clone(),
            width: (width * shrink).round().max(1.0) as usize,
            height: (height * shrink).round().max(1.0) as usize,
        })
    }

    /// Makes sure an item is in the cache, and its height exact.
    fn shape(&mut self, fonts: &mut FontSystem, index: usize) {
        if self.cache.contains_key(&index) {
            return;
        }
        let code = self.code_state(index);
        let item = &self.items()[index];
        let width = self.item_width(item);
        let s = self.scale;
        // Text being composed is shown at the cursor.
        let composed = (self.writing.filter(|_| self.is_composing()))
            .and_then(|w| self.document.position(w.cursor, w.touch))
            .filter(|at| at.item == index);
        let spans = |part: usize, text: &Text| {
            let mut shown = self.document.shown(text, self.touch());
            if let Some(at) = composed.filter(|at| at.part == part) {
                shown.insert(at.offset, &self.preedit);
            }
            shown.spans
        };
        let text_height = |buffer: &Buffer| {
            buffer
                .layout_runs()
                .last()
                .map_or(buffer.metrics().line_height, |r| r.line_top + r.line_height)
        };
        let (parts, body) = match &item.kind {
            ItemKind::Rule => (Vec::new(), 2.0 * s),
            ItemKind::Text { text, role } => {
                let padding = if matches!(role, Role::Code { .. }) {
                    12.0 * s
                } else {
                    0.0
                };
                let spans = spans(0, text);
                let align = match role {
                    Role::Code { .. } => None,
                    _ => line_align(item.align),
                };
                let (buffer, links, pictures) =
                    self.buffer(fonts, &spans, *role, width - 2.0 * padding, align, code);
                let (above, below) = code_padding(*role, s);
                let height = text_height(&buffer) + above + below;
                let part = Part {
                    buffer,
                    x: padding,
                    y: above,
                    links,
                    pictures,
                };
                (vec![part], height)
            }
            ItemKind::Row {
                cells,
                aligns,
                weights,
                ..
            } => {
                let total: f32 = weights.iter().sum();
                let mut x = 0.0;
                let mut parts = Vec::new();
                let mut height = 0.0f32;
                for ((cell, align), weight) in cells.iter().zip(aligns.iter()).zip(weights.iter()) {
                    let column = width * weight / total.max(1.0);
                    let inner = (column - 16.0 * s).max(10.0);
                    let spans = spans(parts.len(), cell);
                    let (buffer, links, pictures) =
                        self.buffer(fonts, &spans, Role::Body, inner, line_align(*align), code);
                    height = height.max(text_height(&buffer));
                    parts.push(Part {
                        buffer,
                        x: x + 8.0 * s,
                        y: 4.0 * s,
                        links,
                        pictures,
                    });
                    x += column;
                }
                (parts, height + 8.0 * s)
            }
        };
        let height = item.gap * s + body;
        self.heights[index] = height;
        self.exact[index] = true;
        self.cache.insert(index, Shaped { parts, height });
    }

    /// The exact height of an item, which is shaped for it if necessary.
    fn height_of(&mut self, fonts: &mut FontSystem, index: usize) -> f32 {
        if !self.exact[index] {
            self.shape(fonts, index);
        }
        self.heights[index]
    }

    /// Space above the first and below the last item.
    fn padding(&self) -> f32 {
        MARGIN * self.scale
    }

    /// Scrolls by `delta` pixels (positive is down) and stays inside the document.
    pub fn scroll(&mut self, fonts: &mut FontSystem, delta: f32) {
        self.offset += delta;
        self.clamp(fonts);
    }

    /// Keeps the position inside the document.
    fn clamp(&mut self, fonts: &mut FontSystem) {
        let (count, height, padding) = (self.items().len(), self.height, self.padding());
        let at = (self.top, self.offset);
        (self.top, self.offset) =
            scroll::settle(at, count, height, padding, |i| self.height_of(fonts, i));
    }

    /// Pixels that Page Up and Page Down move by.
    pub fn page(&self) -> f32 {
        self.height * 0.9
    }

    /// Scrolls to the start.
    pub fn home(&mut self) {
        (self.top, self.offset) = (0, 0.0);
    }

    /// Scrolls to the end.
    pub fn end(&mut self, fonts: &mut FontSystem) {
        if let Some(last) = self.items().len().checked_sub(1) {
            (self.top, self.offset) = (last, self.height_of(fonts, last));
            self.clamp(fonts);
        }
    }

    /// Jumps to the relative position `fraction` (0 to 1) of the document.
    pub fn jump(&mut self, fonts: &mut FontSystem, fraction: f32) {
        (self.top, self.offset) = scroll::jump(&self.heights, self.height, fraction);
        self.clamp(fonts);
    }

    /// Whether `x` is on the scrollbar.
    pub fn on_scrollbar(&self, x: f32) -> bool {
        scroll::on_scrollbar(x, self.width, self.scale)
    }

    /// The colors in use, also for the other parts of the window.
    pub fn theme(&self) -> &'static Theme {
        self.theme
    }

    /// Chooses the theme.
    pub fn set_theme(&mut self, theme: &'static Theme) {
        if self.theme != theme {
            self.theme = theme;
            // Text colors are baked into the shaped buffers.
            self.cache.clear();
        }
    }

    /// Shows every line break of a paragraph, or only those Markdown means to be.
    pub fn set_line_breaks(&mut self, shown: bool) {
        if self.document.line_breaks != shown {
            self.document.line_breaks = shown;
            self.selection = None;
            self.cache.clear();
            self.exact.fill(false);
        }
    }

    /// Whether code in known languages is colored.
    pub fn set_colors(&mut self, colors: bool) {
        if self.colors != colors {
            self.colors = colors;
            self.cache.clear();
        }
    }

    /// How many shaped glyphs have a color.
    #[cfg(test)]
    pub fn glyphs_in(&self, wanted: cosmic_text::Color) -> usize {
        let parts = self.cache.values().flat_map(|shaped| &shaped.parts);
        parts
            .flat_map(|part| part.buffer.layout_runs())
            .flat_map(|run| run.glyphs)
            .filter(|glyph| glyph.color_opt == Some(wanted))
            .count()
    }

    /// Frees the shaped text, for a document that is not shown.
    pub fn release(&mut self) {
        self.images.get_mut().release();
        self.cache.clear();
    }

    /// Selects the next or previous match after the selection, around the ends, and scrolls
    /// to it. Text is converted only as far as the search goes; false if nothing matches.
    pub fn find(&mut self, fonts: &mut FontSystem, search: &Search, forward: bool) -> bool {
        let count = self.items().len();
        let Some(last) = count.checked_sub(1) else {
            return false;
        };
        let from = match self.ordered_selection() {
            Some((start, end)) => {
                if forward {
                    end
                } else {
                    start
                }
            }
            None => Position {
                item: self.top,
                part: 0,
                offset: 0,
            },
        };
        let from_item = from.item.min(last);
        // One step more than there are items: the first one again, before the position.
        for step in 0..=count {
            let item = if forward {
                (from_item + step) % count
            } else {
                (from_item + count - step % count) % count
            };
            let mut matches = Vec::new();
            for (part, text) in self.texts(item).iter().enumerate() {
                for found in search.find_all(text, usize::MAX).0 {
                    // Nothing can be shown for a match without text, as of `x*`.
                    if !found.is_empty() {
                        matches.push((part, found));
                    }
                }
            }
            let ahead = |(part, found): &(usize, Range<usize>)| {
                let at = (*part, found.start);
                if forward {
                    step > 0 || at >= (from.part, from.offset)
                } else {
                    step > 0 || at < (from.part, from.offset)
                }
            };
            let next = if forward {
                matches.into_iter().find(ahead)
            } else {
                matches.into_iter().rev().find(ahead)
            };
            if let Some((part, found)) = next {
                let at = |offset| Position { item, part, offset };
                self.selection = Some((at(found.start), at(found.end)));
                self.reveal(fonts, at(found.start));
                return true;
            }
        }
        false
    }

    /// Scrolls to put a position in the upper third, unless it is visible.
    fn reveal(&mut self, fonts: &mut FontSystem, at: Position) {
        let placed = self.place(fonts);
        self.shape(fonts, at.item);
        let within = self.cache[&at.item].parts.get(at.part).map_or(0.0, |part| {
            let starts = part.line_starts();
            let runs = part.buffer.layout_runs();
            let line = runs
                .filter(|run| {
                    let start = run.glyphs.first().map_or(0, |g| g.start);
                    starts[run.line_i] + start <= at.offset
                })
                .last()
                .map_or(0.0, |run| run.line_top);
            self.items()[at.item].gap * self.scale + part.y + line
        });
        let shown = placed.iter().any(|&(index, y)| {
            index == at.item && y + within >= 0.0 && y + within + 2.0 * BODY_SIZE < self.height
        });
        if !shown {
            (self.top, self.offset) = (at.item, within - self.height / 3.0);
            self.clamp(fonts);
        }
    }

    /// Level, shown text and source position of every heading.
    pub fn headings(&self) -> Vec<(u8, String, usize)> {
        let heading = |(index, item): (usize, &Item)| match item.kind {
            ItemKind::Text {
                role: Role::Heading(level),
                ..
            } => {
                let text = self.texts(index).concat().replace('\n', " ");
                Some((level, text, item.source))
            }
            _ => None,
        };
        self.items()
            .iter()
            .enumerate()
            .filter_map(heading)
            .collect()
    }

    /// Scrolls so that the source position `at` is `lead` pixels below the first line of the
    /// viewport, as far as that is possible.
    pub fn follow_source(&mut self, fonts: &mut FontSystem, at: usize, lead: f32) {
        let after = self.items().partition_point(|item| item.source <= at);
        let index = after.saturating_sub(1);
        let Some(item) = self.items().get(index) else {
            return;
        };
        let (start, gap) = (item.source, item.gap * self.scale);
        let end = self.items().get(after).map_or(start, |next| next.source);
        // How far into the item the position is, judged by its share of the source.
        let part = if end > start {
            (at.saturating_sub(start) as f32 / (end - start) as f32).min(1.0)
        } else {
            0.0
        };
        let height = self.height_of(fonts, index);
        (self.top, self.offset) = (index, gap + part * (height - gap) - lead);
        self.clamp(fonts);
    }

    /// The items in the viewport and the y coordinate of each, shaped.
    fn place(&mut self, fonts: &mut FontSystem) -> Vec<(usize, f32)> {
        self.clamp(fonts);
        let mut y = self.padding() - self.offset;
        let mut index = self.top;
        // Items above the anchor can reach into the top padding.
        while index > 0 && y > 0.0 {
            index -= 1;
            y -= self.height_of(fonts, index);
        }
        let mut placed = Vec::new();
        while index < self.items().len() && y < self.height {
            self.shape(fonts, index);
            placed.push((index, y));
            y += self.cache[&index].height;
            index += 1;
        }
        placed
    }

    /// See `place`. Also takes over finished images and asks for those that are missing.
    fn place_images(&mut self, fonts: &mut FontSystem) -> Vec<(usize, f32)> {
        if self.images.get_mut().collect() {
            self.cache.clear();
        }
        let placed = self.place(fonts);
        for (index, _) in &placed {
            for picture in self.cache[index].parts.iter().flat_map(|p| &p.pictures) {
                let images = self.images.get_mut();
                images.prepare(&picture.address, picture.width, picture.height);
            }
        }
        // Without a window they are ready at once.
        if self.images.get_mut().collect() {
            self.cache.clear();
            return self.place(fonts);
        }
        placed
    }

    /// Paints the visible items and drops shaped text that is far away.
    pub fn draw(&mut self, fonts: &mut FontSystem, swash: &mut SwashCache, canvas: &mut Canvas) {
        let theme = self.theme();
        canvas.clear(theme.background);
        let placed = self.place_images(fonts);
        let (left, column) = self.column();
        let selected = self.ordered_selection();
        let caret = self.caret(fonts);
        let cursor = self.writing.and_then(|w| self.document.locate(w.cursor));
        let images = self.images.borrow();
        for &(index, y) in &placed {
            let painter = Painter {
                theme,
                item: &self.document.items[index],
                shaped: &self.cache[&index],
                origin: (left, y),
                column,
                scale: self.scale,
                selected: selected.map(|range| (index, range)),
                active: cursor == Some(index),
                images: &images,
            };
            painter.paint(canvas, fonts, swash);
        }
        drop(images);
        self.images.get_mut().tidy();
        if let Some((x, y, height)) = caret {
            let s = self.scale;
            let bar = (2.0 * s).round().max(1.0);
            // Lines are higher than their text, which has the cursor beside it.
            let inset = (height * 0.12).round();
            canvas.rect(
                x - bar / 2.0,
                y + inset,
                bar,
                height - 2.0 * inset,
                theme.text,
            );
        }
        if let (Some(&(first, _)), Some(&(last, _))) = (placed.first(), placed.last()) {
            let keep = first.saturating_sub(CACHE_MARGIN)..=last + CACHE_MARGIN;
            self.cache.retain(|i, _| keep.contains(i));
        }
        scroll::draw_scrollbar(
            canvas,
            theme,
            &self.heights,
            (self.top, self.offset),
            (self.width, self.height),
            self.padding(),
            self.scale,
        );
    }

    /// The item at height `y`, or the nearest one, with its y coordinate.
    fn item_at(&mut self, fonts: &mut FontSystem, y: f32) -> Option<(usize, f32)> {
        let placed = self.place(fonts);
        let after = placed.iter().take_while(|&&(_, top)| top <= y).count();
        placed.get(after.saturating_sub(1)).copied()
    }

    /// Top left corner of a part on screen.
    fn part_origin(&self, index: usize, y: f32, part: &Part) -> (f32, f32) {
        let item = &self.items()[index];
        let x = self.column().0 + item.indent * self.scale + part.x;
        (x, y + item.gap * self.scale + part.y)
    }

    /// The text position closest to a point.
    pub fn hit(&mut self, fonts: &mut FontSystem, x: f32, y: f32) -> Option<Position> {
        let (item, top) = self.item_at(fonts, y)?;
        let parts = &self.cache[&item].parts;
        let Some(first) = parts.first() else {
            return Some(Position {
                item,
                part: 0,
                offset: 0,
            });
        };
        let part = parts
            .iter()
            .rposition(|p| self.part_origin(item, top, p).0 <= x)
            .unwrap_or(0);
        let found = parts.get(part).unwrap_or(first);
        let (left, above) = self.part_origin(item, top, found);
        let below = found
            .buffer
            .layout_runs()
            .last()
            .map_or(0.0, |r| r.line_top + r.line_height);
        let offset = if y < above {
            0
        } else if y >= above + below {
            found.length()
        } else {
            found
                .buffer
                .hit(x - left, y - above)
                .map_or(0, |c| found.line_starts()[c.line] + c.index)
        };
        Some(Position { item, part, offset })
    }

    /// The target of the link under a point.
    pub fn link_at(&mut self, fonts: &mut FontSystem, x: f32, y: f32) -> Option<Rc<str>> {
        let (item, top) = self.item_at(fonts, y)?;
        for part in &self.cache[&item].parts {
            let (left, above) = self.part_origin(item, top, part);
            for run in part.buffer.layout_runs() {
                let line = above + run.line_top;
                if y < line || y >= line + run.line_height {
                    continue;
                }
                let glyph = run
                    .glyphs
                    .iter()
                    .find(|g| x >= left + g.x && x < left + g.x + g.w);
                if let Some(glyph) = glyph {
                    return references(glyph.metadata)
                        .0
                        .and_then(|i| part.links.get(i).cloned());
                }
            }
        }
        None
    }

    /// Start and end of the selection in reading order; `None` if it is empty.
    fn ordered_selection(&self) -> Option<(Position, Position)> {
        let (a, b) = self.selection?;
        (a != b).then(|| (a.min(b), a.max(b)))
    }

    /// Begins a selection where the button was pressed.
    pub fn start_selection(&mut self, at: Position) {
        self.selection = Some((at, at));
    }

    /// Moves the end of the selection.
    pub fn extend_selection(&mut self, to: Position) {
        let anchor = self.selection.map_or(to, |(anchor, _)| anchor);
        self.selection = Some((anchor, to));
    }

    /// Selects nothing.
    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    /// The texts of the parts of an item, without shaping it.
    fn texts(&self, index: usize) -> Vec<String> {
        let join = |spans: Vec<Span>| spans.into_iter().map(|s| s.text).collect::<String>();
        match &self.items()[index].kind {
            ItemKind::Text { text, .. } => vec![join(self.document.spans(text))],
            ItemKind::Row { cells, .. } => {
                cells.iter().map(|c| join(self.document.spans(c))).collect()
            }
            ItemKind::Rule => Vec::new(),
        }
    }

    /// Selects the whole document.
    pub fn select_all(&mut self) {
        let Some(last) = self.items().len().checked_sub(1) else {
            return;
        };
        let texts = self.texts(last);
        let start = Position {
            item: 0,
            part: 0,
            offset: 0,
        };
        let end = Position {
            item: last,
            part: texts.len().saturating_sub(1),
            offset: texts.last().map_or(0, String::len),
        };
        self.selection = Some((start, end));
    }

    /// Selects the word around `at` (a double click).
    pub fn select_word(&mut self, at: Position) {
        let Some(text) = self.texts(at.item).into_iter().nth(at.part) else {
            return;
        };
        let offset = at.offset.min(text.len());
        let Some(before) = text.get(..offset) else {
            return;
        };
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let start = before.trim_end_matches(word).len();
        let end = text.len() - text[offset..].trim_start_matches(word).len();
        self.selection = Some((
            Position {
                offset: start,
                ..at
            },
            Position { offset: end, ..at },
        ));
    }

    /// The selected text as it is shown, without Markdown markers.
    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.ordered_selection()?;
        let mut out = String::new();
        for index in start.item..=end.item {
            let item = &self.items()[index];
            if index > start.item {
                out.push('\n');
                if item.gap >= 14.0 {
                    out.push('\n');
                }
                if let Some(marker) = &item.marker {
                    out.push_str(marker);
                    out.push(' ');
                }
            }
            for (part, text) in self.texts(index).iter().enumerate() {
                let here = |offset| Position {
                    item: index,
                    part,
                    offset,
                };
                if here(text.len()) < start || here(0) > end {
                    continue;
                }
                if part > 0 && here(0) > start {
                    out.push('\t');
                }
                let from = if here(0) < start { start.offset } else { 0 };
                let to = if here(text.len()) > end {
                    end.offset
                } else {
                    text.len()
                };
                out.push_str(text.get(from..to).unwrap_or(""));
            }
        }
        Some(out)
    }

    /// Scrolls to the item named `anchor`; false if there is none.
    pub fn go_to(&mut self, fonts: &mut FontSystem, anchor: &str) -> bool {
        let found = self
            .items()
            .iter()
            .position(|i| i.anchor.as_deref() == Some(anchor));
        if let Some(index) = found {
            (self.top, self.offset) = (index, 0.0);
            self.clamp(fonts);
        }
        found.is_some()
    }

    /// The source position of the first visible item.
    pub fn top_source(&self) -> usize {
        self.items().get(self.top).map_or(0, |item| item.source)
    }

    /// Scrolls to the item that shows the source position `at`.
    pub fn show_source(&mut self, at: usize) {
        let after = self.items().partition_point(|item| item.source <= at);
        (self.top, self.offset) = (after.saturating_sub(1), 0.0);
    }

    /// Position in the document, to come back to after following a link.
    pub fn place_marker(&self) -> (usize, f32) {
        (self.top, self.offset)
    }

    /// Returns to a position from `place_marker`.
    pub fn restore(&mut self, fonts: &mut FontSystem, (top, offset): (usize, f32)) {
        (self.top, self.offset) = (top.min(self.items().len().saturating_sub(1)), offset);
        self.clamp(fonts);
    }
}

/// Everything needed to paint one item.
struct Painter<'a> {
    theme: &'a Theme,
    item: &'a Item,
    shaped: &'a Shaped,
    /// Left edge of the text column and top of the item.
    origin: (f32, f32),
    column: f32,
    scale: f32,
    /// The item's number and the selected range, if there is a selection.
    selected: Option<(usize, (Position, Position))>,
    /// The cursor is in this item.
    active: bool,
    images: &'a Images,
}

impl Painter<'_> {
    /// Paints bars, background, selection, text and marker, in this order.
    fn paint(&self, canvas: &mut Canvas, fonts: &mut FontSystem, swash: &mut SwashCache) {
        let (theme, item, shaped, s) = (self.theme, self.item, self.shaped, self.scale);
        let ((left, y), column) = (self.origin, self.column);
        let x = left + item.indent * s;
        let width = (column - item.indent * s).max(50.0);
        let top = y + item.gap * s;
        let body = shaped.height - item.gap * s;

        for bar in &item.bars {
            let color = bar.alert.map_or(theme.line, |alert| theme.alert(alert));
            // A bar that starts here does not reach into the space above.
            let from = if bar.first { top } else { y };
            canvas.rect(
                left + bar.x * s,
                from,
                4.0 * s,
                y + shaped.height - from,
                color,
            );
        }

        match &item.kind {
            ItemKind::Rule => canvas.rect(x, top, width, 2.0 * s, theme.line),
            ItemKind::Text { role, .. } => {
                if matches!(role, Role::Code { .. }) {
                    // Chunks of one code block have no gap, so their panels join.
                    canvas.rect(x, top, width, body, theme.panel);
                }
                if *role == Role::Heading(1) || *role == Role::Heading(2) {
                    canvas.rect(x, top + body + 2.0 * s, width, 1.0, theme.line);
                }
            }
            ItemKind::Row { header, .. } => {
                if *header {
                    canvas.rect(x, top, width, body, theme.panel);
                    canvas.rect(x, top, width, 1.0, theme.line);
                }
                canvas.rect(x, top + body - 1.0, width, 1.0, theme.line);
            }
        }

        let inset = match &item.kind {
            ItemKind::Text { role, .. } => code_padding(*role, s).0,
            ItemKind::Row { .. } => 4.0 * s,
            ItemKind::Rule => 0.0,
        };
        for (number, part) in shaped.parts.iter().enumerate() {
            let origin = (x + part.x, top + part.y);
            paint_buffer(canvas, fonts, swash, theme, &part.buffer, origin, s, true);
            if let Some((index, (start, end))) = self.selected {
                let here = |offset| Position {
                    item: index,
                    part: number,
                    offset,
                };
                if here(part.length()) >= start && here(0) <= end {
                    let from = if here(0) < start { start.offset } else { 0 };
                    let to = if here(part.length()) > end {
                        end.offset
                    } else {
                        part.length()
                    };
                    paint_selection(canvas, theme, part, origin, from..to);
                }
            }
            self.paint_pictures(canvas, part, origin);
            paint_buffer(canvas, fonts, swash, theme, &part.buffer, origin, s, false);
        }

        // The level of a heading is shown beside it while the cursor is there.
        let level = match item.kind {
            ItemKind::Text {
                role: Role::Heading(level),
                ..
            } if self.active && item.marker.is_none() => Some(format!("H{level}")),
            _ => None,
        };
        if let Some(marker) = level.as_ref().or(item.marker.as_ref()) {
            let mut buffer = Buffer::new_empty(metrics(Role::Body, s));
            let attrs = Attrs::new()
                .family(Family::SansSerif)
                .color(color(theme.muted));
            buffer.set_text(marker, &attrs, Shaping::Advanced, None);
            buffer.shape_until_scroll(fonts, false);
            let marker_width = buffer.layout_runs().next().map_or(0.0, |r| r.line_w);
            let lead = shaped.parts.first().map_or(0.0, Part::lead);
            let origin = (x - marker_width - 8.0 * s, top + inset + lead);
            paint_buffer(canvas, fonts, swash, theme, &buffer, origin, s, false);
        }
    }
}

impl Painter<'_> {
    /// Draws the images of a part, and empty areas for those that are still being decoded.
    fn paint_pictures(&self, canvas: &mut Canvas, part: &Part, (x, y): (f32, f32)) {
        if part.pictures.is_empty() {
            return;
        }
        for run in part.buffer.layout_runs() {
            for glyph in run.glyphs {
                let number = references(glyph.metadata).1;
                let Some(picture) = number.and_then(|i| part.pictures.get(i)) else {
                    continue;
                };
                let (width, height) = (picture.width, picture.height);
                let left = (x + glyph.x).round();
                let top = (y + run.line_top + (run.line_height - height as f32) / 2.0).round();
                if top > canvas.height as f32 || top + (height as f32) < 0.0 {
                    continue;
                }
                match self.images.bitmap(&picture.address, (width, height)) {
                    Some(bitmap) => {
                        canvas.image(left as i32, top as i32, (width, height), bitmap);
                    }
                    None => {
                        let color = self.theme.panel;
                        canvas.rect(left, top, width as f32, height as f32, color);
                    }
                }
            }
        }
    }
}

/// Fills the background of the selected bytes of a part.
fn paint_selection(
    canvas: &mut Canvas,
    theme: &Theme,
    part: &Part,
    (x, y): (f32, f32),
    selected: std::ops::Range<usize>,
) {
    let starts = part.line_starts();
    for run in part.buffer.layout_runs() {
        for glyph in run.glyphs {
            if selected.contains(&(starts[run.line_i] + glyph.start)) {
                let top = y + run.line_top;
                let (left, width) = (x + glyph.x, glyph.w.ceil());
                canvas.rect(left, top, width, run.line_height, theme.selection);
            }
        }
    }
}

/// How far text is moved down from the line; superscript is moved up.
fn shift(style: Style, font_size: f32) -> f32 {
    if !style.has(Style::SMALL) {
        0.0
    } else if style.has(Style::LOWERED) {
        font_size * 0.2
    } else {
        font_size * -0.45
    }
}

/// Draws the highlight and code backgrounds (`backgrounds`) or the glyphs of a buffer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_buffer(
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    swash: &mut SwashCache,
    theme: &Theme,
    buffer: &Buffer,
    (x, y): (f32, f32),
    s: f32,
    backgrounds: bool,
) {
    for run in buffer.layout_runs() {
        let line_top = y + run.line_top;
        if line_top > canvas.height as f32 || line_top + run.line_height < 0.0 {
            continue;
        }
        let baseline = y + run.line_y;
        for glyph in run.glyphs {
            let style = Style(glyph.metadata as u16);
            if !backgrounds {
                break;
            }
            let baseline = baseline + shift(style, glyph.font_size);
            if style.has(Style::MARK) || style.has(Style::CODE) {
                let fill = if style.has(Style::MARK) {
                    theme.mark
                } else {
                    theme.panel
                };
                let height = glyph.font_size * 1.35;
                let top = baseline - glyph.font_size * 1.02;
                canvas.rect(x + glyph.x, top, glyph.w.ceil(), height, fill);
            }
        }
        for glyph in run.glyphs {
            if backgrounds {
                break;
            }
            let style = Style(glyph.metadata as u16);
            if style.has(Style::HIDDEN) {
                continue;
            }
            let baseline = baseline + shift(style, glyph.font_size);
            let physical = glyph.physical((x, baseline), 1.0);
            let text_color = glyph.color_opt.map_or(theme.text, |c| {
                u32::from(c.r()) << 16 | u32::from(c.g()) << 8 | u32::from(c.b())
            });
            if let Some(image) = swash.get_image(fonts, physical.cache_key) {
                let left = physical.x + image.placement.left;
                let top = physical.y - image.placement.top;
                let width = image.placement.width as i32;
                if width > 0 {
                    let channels = match image.content {
                        SwashContent::Mask => 1,
                        SwashContent::Color | SwashContent::SubpixelMask => 4,
                    };
                    for (i, p) in image.data.chunks_exact(channels).enumerate() {
                        let (px, py) = (left + i as i32 % width, top + i as i32 / width);
                        match image.content {
                            SwashContent::Mask => canvas.blend(px, py, text_color, p[0]),
                            SwashContent::SubpixelMask => canvas.blend(px, py, text_color, p[1]),
                            SwashContent::Color => {
                                let rgb =
                                    u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]);
                                canvas.blend(px, py, rgb, p[3]);
                            }
                        }
                    }
                }
            }
            let thickness = s.max(1.0).round();
            if style.has(Style::STRIKE) {
                let middle = baseline - glyph.font_size * 0.3;
                canvas.rect(x + glyph.x, middle, glyph.w.ceil(), thickness, text_color);
            }
            if style.has(Style::UNDERLINE) || style.has(Style::LINK) {
                let below = baseline + 2.0 * s;
                canvas.rect(x + glyph.x, below, glyph.w.ceil(), thickness, text_color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::build;

    fn render(view: &mut View, fonts: &mut FontSystem) -> Vec<u32> {
        let (width, height) = (600, 400);
        view.resize(width as f32, height as f32, 1.0);
        let mut pixels = vec![0; width * height];
        let mut canvas = Canvas::new(&mut pixels, width, height);
        view.draw(fonts, &mut SwashCache::new(), &mut canvas);
        pixels
    }

    #[test]
    fn draws_and_scrolls_within_the_document() {
        let mut fonts = FontSystem::new();
        let source = "# Title\n\ntext\n\n".repeat(2000);
        let mut view = View::new(build(source));
        let first = render(&mut view, &mut fonts);
        assert!(first.iter().any(|&p| p != LIGHT.background));
        // Only the neighbourhood of the viewport is shaped.
        assert!(view.cache.len() < 2 * CACHE_MARGIN);

        view.scroll(&mut fonts, -500.0);
        assert_eq!((view.top, view.offset), (0, 0.0));

        view.end(&mut fonts);
        let end = (view.top, view.offset);
        assert!(end.0 > 3900);
        view.scroll(&mut fonts, 10_000.0);
        assert_eq!((view.top, view.offset), end);

        view.home();
        assert_eq!(render(&mut view, &mut fonts), first);
    }

    #[test]
    fn punctuation_after_bold_is_not_bold() {
        let mut fonts = FontSystem::new();
        let mut view = View::new(build("**a**, b".to_owned()));
        render(&mut view, &mut fonts);
        let weights: Vec<Weight> = view.cache[&0].parts[0]
            .buffer
            .layout_runs()
            .flat_map(|run| run.glyphs.iter().map(|g| g.font_weight))
            .collect();
        assert_eq!(weights[..2], [Weight::BOLD, Weight::NORMAL]);
    }

    #[test]
    fn selection_copies_shown_text() {
        let mut fonts = FontSystem::new();
        let source = "# Head\n\n- **one** two\n\n| a | b |\n|---|---|\n| c | d |\n";
        let mut view = View::new(build(source.to_owned()));
        render(&mut view, &mut fonts);
        assert_eq!(view.selected_text(), None);
        view.select_all();
        assert_eq!(
            view.selected_text().as_deref(),
            Some("Head\n\n• one two\n\na\tb\nc\td")
        );
        view.select_word(Position {
            item: 1,
            part: 0,
            offset: 5,
        });
        assert_eq!(view.selected_text().as_deref(), Some("two"));
        let highlighted = render(&mut view, &mut fonts);
        assert!(highlighted.contains(&LIGHT.selection));
    }

    #[test]
    fn a_click_finds_text_and_links() {
        let mut fonts = FontSystem::new();
        let mut view = View::new(build("[link](https://e.de) rest\n".to_owned()));
        render(&mut view, &mut fonts);
        let (left, _) = view.column();
        let line = MARGIN + 10.0;
        let link = view.link_at(&mut fonts, left + 5.0, line);
        assert_eq!(link.as_deref(), Some("https://e.de"));
        assert_eq!(view.link_at(&mut fonts, left + 300.0, line), None);
        let start = view.hit(&mut fonts, 0.0, line).map(|p| p.offset);
        let end = view.hit(&mut fonts, 599.0, 399.0).map(|p| p.offset);
        assert_eq!((start, end), (Some(0), Some("link rest".len())));
    }

    #[test]
    fn empty_document() {
        let mut fonts = FontSystem::new();
        let mut view = View::new(build(String::new()));
        view.end(&mut fonts);
        view.jump(&mut fonts, 0.5);
        assert!(
            render(&mut view, &mut fonts)
                .iter()
                .all(|&p| p == LIGHT.background)
        );
    }

    #[test]
    fn images_take_their_place_in_the_text() {
        let folder = std::env::temp_dir().join(format!("ferrumd-view-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        crate::images::tests::write_png(&folder.join("a.png"), 100, 60);
        crate::images::tests::write_png(&folder.join("wide.png"), 4000, 400);
        let mut fonts = FontSystem::new();
        let mut swash = SwashCache::new();
        let source = "before ![some words](a.png) after\n\n![](wide.png)\n\n![gone](b.png)\n";
        let mut view = View::new(build(source.to_owned()));
        view.set_folder(Some(&folder));
        view.resize(400.0, 400.0, 1.0);
        let mut pixels = vec![0; 400 * 400];
        view.draw(
            &mut fonts,
            &mut swash,
            &mut Canvas::new(&mut pixels, 400, 400),
        );
        let red = |y: usize| pixels[y * 400..][..400].iter().filter(|&&p| p == 0xff_0000);
        let rows: Vec<usize> = (0..400)
            .map(|y| red(y).count())
            .filter(|&n| n > 0)
            .collect();
        // Half of each image is red; the wide one is shrunk to the column of 336 pixels.
        assert_eq!(rows.iter().filter(|&&n| n == 50).count(), 60);
        assert!(rows.iter().any(|&n| (160..=168).contains(&n)));
        assert_eq!(rows.len(), 60 + view.cache[&1].parts[0].pictures[0].height);
        assert_eq!(view.cache[&1].parts[0].pictures[0].height, 33);
        assert!(view.cache[&2].parts[0].pictures.is_empty());
        // The description keeps its place in the text, so that it can be found and copied.
        assert_eq!(view.texts(0), ["before 🖼 some words after"]);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn superscript_is_above_and_subscript_below_the_line() {
        let ink = |source: &str| {
            let mut fonts = FontSystem::new();
            let mut view = View::new(build(source.to_owned()));
            view.resize(400.0, 100.0, 1.0);
            let mut pixels = vec![0; 400 * 100];
            let mut canvas = Canvas::new(&mut pixels, 400, 100);
            view.draw(&mut fonts, &mut SwashCache::new(), &mut canvas);
            let first = pixels.iter().position(|&p| p != LIGHT.background);
            first.expect("ink") / 400
        };
        let (raised, lowered) = (ink("<sup>x</sup>"), ink("<sub>x</sub>"));
        assert_eq!((ink("^x^"), ink("~x~")), (raised, lowered));
        assert!(raised + 5 < lowered, "{raised} {lowered}");
    }
}
