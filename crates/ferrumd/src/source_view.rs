//! The source mode: the Markdown text itself, line by line, with a cursor.
//!
//! Only visible lines are shaped. Shaped lines are cached by their content, so typing
//! reshapes just the line that changed.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::ops::Range;

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Shaping, Stretch, SwashCache, Weight};
use ferrumd_editor::{Editor, LineChange};

use crate::canvas::Canvas;
use crate::content::Role;
use crate::highlight::{self, Ink, LineKind};
use crate::languages::{self, Id};
use crate::scroll::{self, MARGIN, offset_at, spot};
use crate::theme::Theme;
use crate::view::{color, metrics, paint_buffer};

/// Widest text column in logical pixels.
const COLUMN_WIDTH: f32 = 900.0;
/// Shaped lines and bytes of their text that are kept. Shaped text takes many times the memory
/// of the text itself, and every key pressed in a long line leaves another version of it.
const CACHE_LINES: usize = 2000;
/// See `CACHE_LINES`. Small in tests, which shape slowly.
const CACHE_BYTES: usize = if cfg!(test) { 20_000 } else { 200_000 };
/// The source looks like the code in the formatted view.
const CODE: Role = Role::Code {
    first: false,
    last: false,
    language: 0,
};

/// Layout and scroll position of the source; the text itself is in the `Editor`.
#[derive(Default)]
pub struct SourceView {
    /// Height of each line, exact where `exact` is set.
    heights: Vec<f32>,
    exact: Vec<bool>,
    /// Shaped lines with the number of the frame that last used them.
    cache: HashMap<(LineKind, String), (Buffer, u64)>,
    /// Bytes of text in `cache`.
    cached: usize,
    /// Number of the current frame.
    frame: u64,
    /// The kind of every line, for coloring.
    kinds: Vec<LineKind>,
    width: f32,
    height: f32,
    scale: f32,
    /// First visible line and the pixels of it that are above the viewport.
    top: usize,
    offset: f32,
    /// Column that vertical movement tries to keep.
    goal: Option<f32>,
    /// Text being composed by an input method, shown at the cursor.
    pub preedit: String,
    /// Matches of a search, sorted.
    pub highlights: Vec<Range<usize>>,
    /// The text is not Markdown. Call `reset` after a change.
    pub plain: bool,
    /// Of a text that is not Markdown.
    language: Id,
    /// Whether code is colored.
    colors: bool,
}

impl SourceView {
    /// Forgets all layout, for another text.
    pub fn reset(&mut self) {
        self.heights.clear();
        self.exact.clear();
        (self.top, self.offset, self.goal) = (0, 0.0, None);
    }

    /// Height of one visual line in pixels.
    fn line_height(&self) -> f32 {
        metrics(CODE, self.scale).line_height
    }

    /// Left edge and width of the text column.
    fn column(&self) -> (f32, f32) {
        scroll::column(self.width, self.scale, COLUMN_WIDTH)
    }

    /// Guesses the height of a line with `length` bytes that has not been shaped.
    fn estimate(&self, length: usize) -> f32 {
        let per_line = (self.column().1 / (8.4 * self.scale)).max(1.0);
        (length as f32 / per_line).ceil().max(1.0) * self.line_height()
    }

    /// Measures everything again, after a change of fonts.
    pub fn refit(&mut self) {
        // No pane has this width, so the next `sync` starts over.
        self.width = -1.0;
    }

    /// Drops the shaped lines, after a change of colors.
    pub fn restyle(&mut self) {
        self.cache.clear();
        self.cached = 0;
    }

    /// Names the language of a text that is not Markdown.
    pub fn set_language(&mut self, language: Id) {
        if self.language != language {
            self.language = language;
            self.kinds.clear();
        }
    }

    /// Whether code in known languages is colored.
    pub fn set_colors(&mut self, colors: bool) {
        if self.colors != colors {
            self.colors = colors;
            self.kinds.clear();
        }
    }

    /// Measures a line again, after its composed text changed.
    pub fn invalidate(&mut self, line: usize) {
        if let Some(exact) = self.exact.get_mut(line) {
            *exact = false;
        }
    }

    /// Lines that Page Up and Page Down move by.
    pub fn page_lines(&self) -> isize {
        ((self.height / self.line_height().max(1.0)) as isize - 1).max(1)
    }

    /// Colors the changed lines on their own where no other line depends on them; false if
    /// all lines have to be looked at again.
    fn update_kinds(&mut self, editor: &Editor, changes: &[LineChange]) -> bool {
        if self.plain {
            if self.language == 0 || !self.colors {
                self.kinds.clear();
                self.kinds.resize(editor.line_count(), LineKind::Plain);
            } else {
                self.update_states(editor, changes);
            }
            return true;
        }
        for &LineChange {
            first,
            removed,
            inserted,
        } in changes
        {
            // Later changes can move lines, which only a full pass handles.
            if changes.len() > 1 || first == 0 || first + removed > self.kinds.len() {
                return false;
            }
            let old = &self.kinds[first..first + removed];
            let new: Vec<LineKind> = (first..first + inserted)
                .map(|i| highlight::line_kind(editor.line(i)))
                .collect();
            // Code and front matter reach across lines, and so do their fences.
            let simple = |kind: &LineKind| {
                matches!(kind, LineKind::Text | LineKind::Heading | LineKind::Quote)
            };
            if !old.iter().chain(&new).all(simple) {
                return false;
            }
            self.kinds.splice(first..first + removed, new);
        }
        self.kinds.len() == editor.line_count()
    }

    /// Follows comments and strings from the first changed line on, as far as they reach.
    fn update_states(&mut self, editor: &Editor, changes: &[LineChange]) {
        let count = editor.line_count();
        // The lines that have to be looked at in any case.
        let (mut start, mut end) = (usize::MAX, 0);
        for &LineChange {
            first,
            removed,
            inserted,
        } in changes
        {
            if first + removed > self.kinds.len() {
                self.kinds.clear();
                break;
            }
            let new = std::iter::repeat_n(LineKind::Plain, inserted);
            self.kinds.splice(first..first + removed, new);
            start = start.min(first);
            end = end.max(first + removed) + inserted - removed;
        }
        if self.kinds.len() != count {
            self.kinds.clear();
            self.kinds.resize(count, LineKind::Plain);
            (start, end) = (0, count);
        }
        let language = self.language;
        let mut state = match start.checked_sub(1).and_then(|line| self.kinds.get(line)) {
            Some(&LineKind::Lang(_, state)) => {
                languages::advance(language, state, editor.line(start - 1))
            }
            _ => 0,
        };
        for line in start..count {
            let kind = LineKind::Lang(language, state);
            if line >= end && self.kinds[line] == kind {
                break;
            }
            self.kinds[line] = kind;
            state = languages::advance(language, state, editor.line(line));
        }
    }

    /// Takes over size and text changes; must be called before the other methods.
    pub fn sync(&mut self, editor: &mut Editor, width: f32, height: f32, scale: f32) {
        let reflow = width != self.width || scale != self.scale;
        (self.width, self.height, self.scale) = (width, height, scale);
        if reflow {
            self.restyle();
        }
        let changes = editor.take_changes();
        if self.heights.is_empty() {
            self.kinds.clear();
        }
        if !self.update_kinds(editor, &changes) || self.kinds.is_empty() {
            let lines = (0..editor.line_count()).map(|i| editor.line(i));
            self.kinds = highlight::line_kinds(lines, self.colors);
        }
        if reflow || self.heights.is_empty() {
            self.heights = (0..editor.line_count())
                .map(|i| self.estimate(editor.line_range(i).len()))
                .collect();
            self.exact = vec![false; self.heights.len()];
        } else {
            for LineChange {
                first,
                removed,
                inserted,
            } in changes
            {
                let height = self.line_height();
                self.heights.splice(
                    first..first + removed,
                    std::iter::repeat_n(height, inserted),
                );
                self.exact
                    .splice(first..first + removed, std::iter::repeat_n(false, inserted));
            }
        }
        self.top = self.top.min(self.heights.len().saturating_sub(1));
    }

    /// The shaped line, from the cache if possible.
    fn buffer(
        &mut self,
        fonts: &mut FontSystem,
        line: usize,
        text: &str,
        theme: &Theme,
    ) -> &Buffer {
        let kind = self.kinds.get(line).copied().unwrap_or(LineKind::Text);
        let (size, width, frame) = (metrics(CODE, self.scale), self.column().1, self.frame);
        let entry = match self.cache.entry((kind, text.to_owned())) {
            Entry::Occupied(entry) => {
                let (buffer, used) = entry.into_mut();
                *used = frame;
                return buffer;
            }
            Entry::Vacant(entry) => entry,
        };
        let attrs = |ink: Ink| {
            let attrs = Attrs::new()
                .family(Family::Monospace)
                .color(color(ink.color(theme)));
            if kind == LineKind::Heading {
                attrs.weight(Weight::BOLD)
            } else {
                attrs
            }
        };
        let spans: Vec<(&str, Attrs)> = highlight::spans(text, kind)
            .into_iter()
            .map(|(range, ink)| (&text[range], attrs(ink)))
            .collect();
        let mut buffer = Buffer::new_empty(size);
        buffer.set_tab_width(4);
        buffer.set_size(Some(width), None);
        // Default attributes that no span uses, or cosmic-text drops span styles on its
        // fast path for ASCII words. See docs/known-issues.md.
        let unused = attrs(Ink::Text).stretch(Stretch::UltraCondensed);
        buffer.set_rich_text(spans, &unused, Shaping::Advanced, None);
        buffer.shape_until_scroll(fonts, false);
        self.cached += text.len();
        &entry.insert((buffer, frame)).0
    }

    /// Drops the lines the last frame did not use once there are too many.
    fn trim_cache(&mut self) {
        if self.cache.len() > CACHE_LINES || self.cached > CACHE_BYTES {
            let frame = self.frame;
            self.cache.retain(|_, (_, used)| *used == frame);
            self.cached = self.cache.keys().map(|(_, text)| text.len()).sum();
        }
    }

    /// The shown text of a line (with composed text) and the cursor position in it.
    fn shown(&self, editor: &Editor, line: usize) -> (String, Option<usize>) {
        let range = editor.line_range(line);
        let mut text = editor.line(line).to_owned();
        let cursor = (editor.line_of(editor.cursor()) == line)
            .then(|| editor.cursor().min(range.end) - range.start);
        if let Some(at) = cursor {
            text.insert_str(at, &self.preedit);
        }
        (text, cursor.map(|at| at + self.preedit.len()))
    }

    /// The exact height of a line, which is shaped for it if necessary.
    fn height_of(
        &mut self,
        fonts: &mut FontSystem,
        editor: &Editor,
        line: usize,
        theme: &Theme,
    ) -> f32 {
        if !self.exact[line] {
            let (text, _) = self.shown(editor, line);
            let buffer = self.buffer(fonts, line, &text, theme);
            let height = buffer
                .layout_runs()
                .last()
                .map_or(buffer.metrics().line_height, |r| r.line_top + r.line_height);
            self.heights[line] = height;
            self.exact[line] = true;
        }
        self.heights[line]
    }

    /// Space above the first and below the last line.
    fn padding(&self) -> f32 {
        MARGIN / 2.0 * self.scale
    }

    /// Keeps the position inside the text.
    fn clamp(&mut self, fonts: &mut FontSystem, editor: &Editor, theme: &Theme) {
        let (count, height, padding) = (self.heights.len(), self.height, self.padding());
        let at = (self.top, self.offset);
        (self.top, self.offset) = scroll::settle(at, count, height, padding, |line| {
            self.height_of(fonts, editor, line, theme)
        });
    }

    /// Scrolls by `delta` pixels (positive is down) and stays inside the text.
    pub fn scroll(&mut self, fonts: &mut FontSystem, editor: &Editor, theme: &Theme, delta: f32) {
        self.offset += delta;
        self.clamp(fonts, editor, theme);
    }

    /// Scrolls to the relative position `fraction` of the text.
    pub fn jump(&mut self, fonts: &mut FontSystem, editor: &Editor, theme: &Theme, fraction: f32) {
        (self.top, self.offset) = scroll::jump(&self.heights, self.height, fraction);
        self.clamp(fonts, editor, theme);
    }

    /// Whether `x` is on the scrollbar.
    pub fn on_scrollbar(&self, x: f32) -> bool {
        scroll::on_scrollbar(x, self.width, self.scale)
    }

    /// The first visible line.
    pub fn top_line(&self) -> usize {
        self.top
    }

    /// Where the top line starts relative to the first line of the viewport (zero or less).
    pub fn top_lead(&self) -> f32 {
        -self.offset
    }

    /// The height of the cursor line's position below the first line of the viewport.
    pub fn lead_of(&self, caret_y: f32) -> f32 {
        caret_y - self.padding()
    }

    /// Scrolled as far down as possible, and not merely because the text is short.
    pub fn at_bottom(&self) -> bool {
        let below: f32 = self.heights[self.top..].iter().sum();
        (self.top > 0 || self.offset > 0.0)
            && below - self.offset + 2.0 * self.padding() <= self.height + 1.0
    }

    /// Puts a line at the top of the viewport.
    pub fn show_line(&mut self, line: usize) {
        (self.top, self.offset) = (line.min(self.heights.len().saturating_sub(1)), 0.0);
    }

    /// Screen rectangle of the cursor if its line is in or near the viewport.
    pub fn caret(
        &mut self,
        fonts: &mut FontSystem,
        editor: &Editor,
        theme: &Theme,
    ) -> Option<(f32, f32, f32)> {
        let target = editor.line_of(editor.cursor());
        let mut y = self.padding() - self.offset;
        if target < self.top {
            return None;
        }
        for line in self.top..target {
            y += self.height_of(fonts, editor, line, theme);
            if y > self.height {
                return None;
            }
        }
        let (text, cursor) = self.shown(editor, target);
        let left = self.column().0;
        let spot = spot(self.buffer(fonts, target, &text, theme), 0, cursor?);
        Some((left + spot.x, y + spot.y, spot.height))
    }

    /// Scrolls as little as needed to make the cursor visible.
    pub fn reveal_cursor(&mut self, fonts: &mut FontSystem, editor: &Editor, theme: &Theme) {
        let target = editor.line_of(editor.cursor());
        let (text, cursor) = self.shown(editor, target);
        let spot = spot(
            self.buffer(fonts, target, &text, theme),
            0,
            cursor.unwrap_or(0),
        );
        let padding = self.padding();
        let above = target < self.top || (target == self.top && spot.y + padding < self.offset);
        if above {
            (self.top, self.offset) = (target, spot.y);
        } else {
            match self.caret(fonts, editor, theme) {
                Some((_, y, height)) if y + height <= self.height - padding => {}
                Some((_, y, height)) => self.offset += y + height - self.height + padding,
                // Far below: put the line at the bottom.
                None => {
                    (self.top, self.offset) = (target, spot.y + spot.height + padding - self.height)
                }
            }
        }
        self.clamp(fonts, editor, theme);
    }

    /// The position in the text closest to a point.
    pub fn hit(
        &mut self,
        fonts: &mut FontSystem,
        editor: &Editor,
        theme: &Theme,
        x: f32,
        y: f32,
    ) -> usize {
        self.clamp(fonts, editor, theme);
        let mut top = self.padding() - self.offset;
        let mut line = self.top;
        while line > 0 && y < top {
            line -= 1;
            top -= self.height_of(fonts, editor, line, theme);
        }
        while line + 1 < self.heights.len() {
            let height = self.height_of(fonts, editor, line, theme);
            if y < top + height {
                break;
            }
            top += height;
            line += 1;
        }
        let left = self.column().0;
        let range = editor.line_range(line);
        let text = editor.line(line).to_owned();
        let buffer = self.buffer(fonts, line, &text, theme);
        range.start
            + offset_at(buffer, x - left, (y - top).max(0.0))
                .1
                .min(range.len())
    }

    /// Forgets the remembered column; call after every horizontal movement or edit.
    pub fn forget_column(&mut self) {
        self.goal = None;
    }

    /// Moves the cursor by visual lines.
    pub fn move_vertical(
        &mut self,
        fonts: &mut FontSystem,
        editor: &mut Editor,
        theme: &Theme,
        steps: isize,
        extend: bool,
    ) {
        let mut line = editor.line_of(editor.cursor());
        let mut text = editor.line(line).to_owned();
        let at = editor.cursor() - editor.line_range(line).start;
        let buffer = self.buffer(fonts, line, &text, theme);
        let start = spot(buffer, 0, at);
        let x = *self.goal.get_or_insert(start.x);
        let height = start.height;
        let mut y = start.y;
        for _ in 0..steps.unsigned_abs() {
            let bottom = self
                .buffer(fonts, line, &text, theme)
                .layout_runs()
                .last()
                .map_or(0.0, |r| r.line_top);
            if steps < 0 && y >= height {
                y -= height;
            } else if steps > 0 && y < bottom {
                y += height;
            } else if steps < 0 && line > 0 {
                line -= 1;
                text = editor.line(line).to_owned();
                y = self
                    .buffer(fonts, line, &text, theme)
                    .layout_runs()
                    .last()
                    .map_or(0.0, |r| r.line_top);
            } else if steps > 0 && line + 1 < editor.line_count() {
                line += 1;
                text = editor.line(line).to_owned();
                y = 0.0;
            } else {
                // Beyond the first or last line: go to the very start or end.
                let to = if steps < 0 { 0 } else { editor.text().len() };
                editor.set_cursor(to, extend);
                return;
            }
        }
        let range = editor.line_range(line);
        let (_, offset) = offset_at(self.buffer(fonts, line, &text, theme), x, y + 1.0);
        editor.set_cursor(range.start + offset.min(range.len()), extend);
    }

    /// Home and End: the ends of the visual line.
    pub fn move_in_line(
        &mut self,
        fonts: &mut FontSystem,
        editor: &mut Editor,
        theme: &Theme,
        to_end: bool,
        extend: bool,
    ) {
        let line = editor.line_of(editor.cursor());
        let range = editor.line_range(line);
        let text = editor.line(line).to_owned();
        let buffer = self.buffer(fonts, line, &text, theme);
        let y = spot(buffer, 0, editor.cursor() - range.start).y;
        let x = if to_end { f32::MAX } else { -1.0 };
        let (_, offset) = offset_at(buffer, x, y + 1.0);
        editor.set_cursor(range.start + offset.min(range.len()), extend);
        self.goal = None;
    }

    /// Paints the visible lines with matches, selection and cursor.
    pub fn draw(
        &mut self,
        fonts: &mut FontSystem,
        swash: &mut SwashCache,
        canvas: &mut Canvas,
        theme: &Theme,
        editor: &Editor,
    ) {
        self.frame += 1;
        self.clamp(fonts, editor, theme);
        let (left, width) = self.column();
        let s = self.scale;
        let selection = editor.selection();
        let preedit = self.preedit.len();
        let highlights = std::mem::take(&mut self.highlights);
        let mut y = self.padding() - self.offset;
        let mut line = self.top;
        while line > 0 && y > 0.0 {
            line -= 1;
            y -= self.height_of(fonts, editor, line, theme);
        }
        while line < self.heights.len() && y < self.height {
            let height = self.height_of(fonts, editor, line, theme);
            let range = editor.line_range(line);
            let (text, cursor) = self.shown(editor, line);
            let buffer = self.buffer(fonts, line, &text, theme);
            let first = highlights.partition_point(|m| m.end <= range.start);
            for found in highlights[first..]
                .iter()
                .take_while(|m| m.start < range.end)
            {
                paint_range(canvas, theme.mark, buffer, (left, y), found, &range, width);
            }
            if !selection.is_empty() {
                let color = theme.selection;
                paint_range(canvas, color, buffer, (left, y), &selection, &range, width);
            }
            paint_buffer(canvas, fonts, swash, theme, buffer, (left, y), s, false);
            if let Some(cursor) = cursor {
                let caret = spot(buffer, 0, cursor);
                if preedit > 0 {
                    let start = spot(buffer, 0, cursor - preedit);
                    let under = (caret.x - start.x).max(0.0);
                    canvas.rect(
                        left + start.x,
                        y + start.y + start.height - 2.0 * s,
                        under,
                        s,
                        theme.text,
                    );
                }
                let bar = (2.0 * s).round().max(1.0);
                canvas.rect(
                    left + caret.x - bar / 2.0,
                    y + caret.y + 2.0 * s,
                    bar,
                    caret.height - 4.0 * s,
                    theme.text,
                );
            }
            y += height;
            line += 1;
        }
        self.highlights = highlights;
        self.trim_cache();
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
}

/// Fills the background of the part of `selection` that is in this line.
fn paint_range(
    canvas: &mut Canvas,
    fill: u32,
    buffer: &Buffer,
    (x, y): (f32, f32),
    selection: &Range<usize>,
    line: &Range<usize>,
    width: f32,
) {
    for run in buffer.layout_runs() {
        for glyph in run.glyphs {
            if selection.contains(&(line.start + glyph.start)) {
                let (left, top) = (x + glyph.x, y + run.line_top);
                canvas.rect(left, top, glyph.w.ceil(), run.line_height, fill);
            }
        }
    }
    // A selected line break is shown as a short block behind the line.
    if selection.start <= line.end && selection.end > line.end {
        let end = spot(buffer, 0, line.len());
        let left = x + end.x.min(width);
        canvas.rect(left, y + end.y, end.height * 0.35, end.height, fill);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::LIGHT;

    fn setup(text: &str) -> (FontSystem, Editor, SourceView) {
        let mut editor = Editor::new(text.to_owned());
        let mut view = SourceView::default();
        view.sync(&mut editor, 400.0, 300.0, 1.0);
        (FontSystem::new(), editor, view)
    }

    #[test]
    fn vertical_movement_keeps_the_column_across_short_lines() {
        let (mut fonts, mut editor, mut view) = setup("abcdefgh\nab\nabcdefgh");
        editor.set_cursor(6, false);
        view.move_vertical(&mut fonts, &mut editor, &LIGHT, 1, false);
        assert_eq!(editor.cursor(), 11);
        view.move_vertical(&mut fonts, &mut editor, &LIGHT, 1, false);
        assert_eq!(editor.cursor(), 18);
        view.move_vertical(&mut fonts, &mut editor, &LIGHT, 5, false);
        assert_eq!(editor.cursor(), editor.text().len());
    }

    #[test]
    fn wrapped_lines_are_walked_visually() {
        let (mut fonts, mut editor, mut view) = setup(&"word ".repeat(40));
        view.move_vertical(&mut fonts, &mut editor, &LIGHT, 1, false);
        let second = editor.cursor();
        assert!(second > 0 && second < 100);
        view.move_in_line(&mut fonts, &mut editor, &LIGHT, true, false);
        assert!(editor.cursor() > second && editor.cursor() < 200);
        view.move_in_line(&mut fonts, &mut editor, &LIGHT, false, false);
        assert_eq!(editor.cursor(), second);
    }

    #[test]
    fn cursor_is_revealed_and_clicks_find_it() {
        let (mut fonts, mut editor, mut view) = setup(&"line\n".repeat(500));
        editor.set_cursor(5 * 400 + 2, false);
        view.reveal_cursor(&mut fonts, &editor, &LIGHT);
        let (x, y, height) = view.caret(&mut fonts, &editor, &LIGHT).expect("visible");
        assert!(y >= 0.0 && y + height <= 300.0);
        let hit = view.hit(&mut fonts, &editor, &LIGHT, x + 1.0, y + height / 2.0);
        assert_eq!(hit, editor.cursor());
        editor.set_cursor(0, false);
        view.reveal_cursor(&mut fonts, &editor, &LIGHT);
        assert_eq!(view.top_line(), 0);
    }

    #[test]
    fn typing_in_a_long_line_does_not_pile_up_versions_of_it() {
        let (mut fonts, mut editor, mut view) = setup(&"word ".repeat(600));
        let mut swash = SwashCache::new();
        let mut pixels = vec![0; 400 * 300];
        for _ in 0..12 {
            editor.type_text("x");
            view.sync(&mut editor, 400.0, 300.0, 1.0);
            let mut canvas = Canvas::new(&mut pixels, 400, 300);
            view.draw(&mut fonts, &mut swash, &mut canvas, &LIGHT, &editor);
        }
        let held: usize = view.cache.keys().map(|(_, text)| text.len()).sum();
        assert!(held <= CACHE_BYTES + 3_100, "{held}");
        assert_eq!(held, view.cached);
    }

    /// `cargo test --release -p ferrumd keystroke -- --ignored --nocapture`
    #[test]
    #[ignore = "measurement, not a check"]
    fn keystroke_time() {
        for size in [10_000, 1_000_000, 10_000_000] {
            let unit = "Some ordinary *Markdown* text on one line of a paragraph.\n";
            let (mut fonts, mut editor, mut view) = setup(&unit.repeat(size / unit.len()));
            let mut swash = SwashCache::new();
            let (mut pixels, width, height) = (vec![0; 1000 * 800], 1000, 800);
            view.sync(&mut editor, 1000.0, 800.0, 1.0);
            editor.set_cursor(editor.text().len() / 2, false);
            view.reveal_cursor(&mut fonts, &editor, &LIGHT);
            let mut times = Vec::new();
            for _ in 0..60 {
                let started = std::time::Instant::now();
                editor.type_text("x");
                view.sync(&mut editor, 1000.0, 800.0, 1.0);
                view.reveal_cursor(&mut fonts, &editor, &LIGHT);
                let mut canvas = Canvas::new(&mut pixels, width, height);
                canvas.clear(LIGHT.background);
                view.draw(&mut fonts, &mut swash, &mut canvas, &LIGHT, &editor);
                times.push(started.elapsed());
            }
            times.sort();
            println!(
                "{:>5} KB: median {:?}, worst {:?}",
                size / 1000,
                times[30],
                times[59]
            );
        }
    }

    #[test]
    fn edits_keep_the_line_heights_in_step() {
        let (mut fonts, mut editor, mut view) = setup("a\nb\nc");
        editor.set_cursor(1, false);
        editor.paste("\nx\ny");
        view.sync(&mut editor, 400.0, 300.0, 1.0);
        assert_eq!(view.heights.len(), 5);
        view.reveal_cursor(&mut fonts, &editor, &LIGHT);
        editor.undo();
        view.sync(&mut editor, 400.0, 300.0, 1.0);
        assert_eq!(view.heights.len(), 3);
    }

    #[test]
    fn colors_after_edits_match_a_fresh_pass() {
        let mut editor = Editor::new("text\n# head\n\n```\ncode\n```\n> q\nend".to_owned());
        let mut view = SourceView::default();
        view.set_colors(true);
        view.sync(&mut editor, 400.0, 300.0, 1.0);
        // Ordinary typing, a new fence, typing inside the block, undoing the fence.
        type Change = fn(&mut Editor);
        let changes: [Change; 5] = [
            |e| e.set_cursor(5, false),
            |e| e.type_text("x"),
            |e| e.paste("```\n"),
            |e| e.type_text("y"),
            Editor::undo,
        ];
        for change in changes {
            change(&mut editor);
            view.sync(&mut editor, 400.0, 300.0, 1.0);
            let fresh =
                highlight::line_kinds((0..editor.line_count()).map(|i| editor.line(i)), true);
            assert_eq!(view.kinds, fresh, "{:?}", editor.text());
        }
    }

    #[test]
    fn states_after_edits_match_a_fresh_pass() {
        let text = "a\n/* b\nc */ d\ne\n\"f\"\n".repeat(3);
        let mut editor = Editor::new(text);
        let mut view = SourceView {
            plain: true,
            ..SourceView::default()
        };
        view.set_language(languages::of_info("rust"));
        view.set_colors(true);
        view.sync(&mut editor, 400.0, 300.0, 1.0);
        let mut seed = 3u32;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % below
        };
        for round in 0..600 {
            for _ in 0..=next(3) {
                editor.set_cursor(next(editor.text().len() + 1), false);
                match next(5) {
                    0 => editor.paste("/*"),
                    1 => editor.paste("*/\n\n"),
                    2 => editor.paste("\""),
                    3 => editor.undo(),
                    _ => {
                        editor.set_cursor(next(editor.text().len() + 1), true);
                        editor.paste("x");
                        editor.paste("a\n/* b\nc\n*/ \"d");
                    }
                }
            }
            view.sync(&mut editor, 400.0, 300.0, 1.0);
            let mut state = 0;
            for line in 0..editor.line_count() {
                let kind = LineKind::Lang(view.language, state);
                assert_eq!(
                    view.kinds[line],
                    kind,
                    "{round}: {line} {:?}",
                    editor.text()
                );
                state = languages::advance(view.language, state, editor.line(line));
            }
            assert_eq!(view.kinds.len(), editor.line_count());
        }
    }
}
