//! Tab bar, sidebar and status line. Drawing them records what can be clicked.

use std::collections::HashMap;
use std::path::Path;

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use ferrumd_editor::Editor;

use crate::canvas::{Canvas, Rect};
use crate::folder::Row;
use crate::sidebar::{Panel, Sidebar};
use crate::tab::{Kind, Mode, Tab};
use crate::theme::Theme;
use crate::view::{color, paint_buffer};
use crate::window::{Command, Input, Toggle};

/// Height of the tab bar and of each row of the find bar, in logical pixels.
pub const BAR_HEIGHT: f32 = 32.0;
/// Height of the status line.
pub const STATUS_HEIGHT: f32 = 26.0;
/// Width of the sidebar before the user drags its edge.
pub const SIDEBAR_WIDTH: f32 = 240.0;
/// Height of a row in lists and menus.
pub const ROW_HEIGHT: f32 = 24.0;
/// The menu button in the top left corner of the window.
pub const HAMBURGER_WIDTH: f32 = 40.0;
/// Font size of all labels.
const TEXT_SIZE: f32 = 13.5;
/// Longer file names are cut off at this tab width.
const TAB_MAX: f32 = 220.0;
/// Many tabs become this narrow before the bar scrolls.
const TAB_MIN: f32 = 110.0;
/// Width of the buttons that scroll the tab bar.
const ARROW_WIDTH: f32 = 24.0;
/// Shaped labels that are kept.
const CACHE_LIMIT: usize = 1000;

/// What a click on a part of the frame does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    /// Covers what lies below.
    Nothing,
    /// The button that opens and closes the menu.
    Hamburger,
    /// Shows the menu with this number.
    Menu(usize),
    /// A menu entry: its command and position.
    Entry(Command, usize),
    /// A text field with the left edge of its text.
    Field(Input, f32),
    Toggle(Toggle),
    /// Goes to the next match, or the previous one if false.
    Step(bool),
    Replace,
    ReplaceAll,
    CloseFind,
    /// A row of the dialog.
    Pick(usize),
    /// The dialog's button, such as "Open".
    Accept,
    Cancel,
    /// Switches between preview, split and source.
    Show(Mode),
    /// Shows the tab at this position.
    Tab(usize),
    /// Closes the tab at this position.
    Close(usize),
    /// Scrolls the tab bar to the right, or to the left if false.
    ScrollTabs(bool),
    /// Heads of the sidebar's lists, like `Outline` and `Results`.
    Files,
    Outline,
    /// A row of the file tree.
    File(usize),
    /// A row of the outline.
    Heading(usize),
    Results,
    /// A row of the search results.
    Hit(usize),
    /// Ends the search for files by name.
    EndNames,
}

/// The clickable areas of the last frame; later ones lie on top.
#[derive(Default)]
pub struct Hits(pub(crate) Vec<(Rect, Action)>);

impl Hits {
    /// Forgets the areas of the last frame.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Makes `area` do `action`, above everything added before.
    pub fn add(&mut self, area: Rect, action: Action) {
        self.0.push((area, action));
    }

    /// What a click at this point does.
    pub fn at(&self, x: f32, y: f32) -> Option<Action> {
        let found = self.0.iter().rev().find(|(area, _)| area.contains(x, y));
        found.map(|&(_, action)| action)
    }
}

/// Shaped single-line labels.
#[derive(Default)]
pub struct Labels(HashMap<(String, u32, u32, bool), Buffer>);

/// Everything needed to draw text of the frame.
pub struct Pen<'a> {
    pub fonts: &'a mut FontSystem,
    pub swash: &'a mut SwashCache,
    pub labels: &'a mut Labels,
    pub theme: &'static Theme,
    /// Physical pixels per logical pixel.
    pub scale: f32,
}

impl Pen<'_> {
    /// The shaped text and its width, from the cache if possible.
    fn label(&mut self, text: &str, ink: u32, bold: bool) -> (&Buffer, f32) {
        if self.labels.0.len() > CACHE_LIMIT {
            self.labels.0.clear();
        }
        let size = TEXT_SIZE * self.scale;
        let key = (text.to_owned(), ink, size.to_bits(), bold);
        let fonts = &mut *self.fonts;
        let buffer = self.labels.0.entry(key).or_insert_with(|| {
            let mut buffer = Buffer::new_empty(Metrics::new(size, (size * 1.4).round()));
            let mut attrs = Attrs::new().family(Family::SansSerif).color(color(ink));
            if bold {
                attrs = attrs.weight(Weight::BOLD);
            }
            buffer.set_text(text, &attrs, Shaping::Advanced, None);
            buffer.shape_until_scroll(fonts, false);
            buffer
        });
        let width = buffer.layout_runs().next().map_or(0.0, |r| r.line_w);
        (buffer, width)
    }

    /// The byte of a one-line text closest to `x` pixels from its start.
    pub fn index_at(&mut self, text: &str, x: f32) -> usize {
        let ink = self.theme.text;
        let (buffer, _) = self.label(text, ink, false);
        let middle = buffer.metrics().line_height / 2.0;
        buffer.hit(x, middle).map_or(0, |c| c.index)
    }

    /// A raised box, for menus and dialogs.
    pub fn panel(&mut self, canvas: &mut Canvas, area: Rect) {
        let theme = self.theme;
        canvas.rect(area.x, area.y, area.width, area.height, theme.muted);
        canvas.rect(
            area.x + 1.0,
            area.y + 1.0,
            area.width - 2.0,
            area.height - 2.0,
            theme.panel,
        );
    }

    /// A button with centered text.
    pub fn button(
        &mut self,
        canvas: &mut Canvas,
        hits: &mut Hits,
        area: Rect,
        text: &str,
        active: bool,
        action: Action,
    ) {
        let theme = self.theme;
        if active {
            canvas.rect(area.x, area.y, area.width, area.height, theme.background);
        }
        let indent = ((area.width - self.width(text)) / 2.0).max(0.0);
        let ink = if active { theme.text } else { theme.muted };
        self.text(canvas, text, area, indent, ink, false);
        hits.add(area, action);
    }

    /// A one-line text field showing the text, selection and cursor of `editor`.
    pub fn field(
        &mut self,
        canvas: &mut Canvas,
        hits: &mut Hits,
        area: Rect,
        editor: &Editor,
        focused: bool,
        input: Input,
    ) {
        let (theme, s) = (self.theme, self.scale);
        let frame = if focused { theme.link } else { theme.line };
        canvas.rect(area.x, area.y, area.width, area.height, frame);
        let inside = Rect {
            x: area.x + 1.0,
            y: area.y + 1.0,
            width: area.width - 2.0,
            height: area.height - 2.0,
        };
        canvas.rect(
            inside.x,
            inside.y,
            inside.width,
            inside.height,
            theme.background,
        );
        let text = editor.text();
        let pad = 6.0 * s;
        let caret = self.width(&text[..editor.cursor()]);
        // Long texts move so that the cursor stays inside.
        let indent = pad.min(inside.width - pad - caret);
        if focused {
            let selection = editor.selection();
            let from = self.width(&text[..selection.start]);
            let to = self.width(&text[..selection.end]);
            let mut pane = canvas.pane(inside);
            pane.rect(
                indent + from,
                3.0 * s,
                to - from,
                inside.height - 6.0 * s,
                theme.selection,
            );
        }
        self.text(canvas, text, inside, indent, theme.text, false);
        if focused {
            let mut pane = canvas.pane(inside);
            let bar = (1.5 * s).round().max(1.0);
            pane.rect(
                indent + caret,
                3.0 * s,
                bar,
                inside.height - 6.0 * s,
                theme.text,
            );
        }
        hits.add(area, Action::Field(input, inside.x + indent));
    }

    /// The width of a normal label in pixels.
    pub fn width(&mut self, text: &str) -> f32 {
        self.label(text, self.theme.text, false).1
    }

    /// Draws `text` vertically centered in `area`, starting `indent` from its left edge and
    /// cut off at its right edge.
    pub fn text(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        area: Rect,
        indent: f32,
        ink: u32,
        bold: bool,
    ) {
        let mut pane = canvas.pane(area);
        let (theme, scale) = (self.theme, self.scale);
        self.label(text, ink, bold);
        let size = TEXT_SIZE * scale;
        let key = (text.to_owned(), ink, size.to_bits(), bold);
        let Some(buffer) = self.labels.0.get(&key) else {
            return;
        };
        let y = ((area.height - buffer.metrics().line_height) / 2.0).round();
        paint_buffer(
            &mut pane,
            self.fonts,
            self.swash,
            theme,
            buffer,
            (indent, y),
            scale,
            false,
        );
    }
}

/// How far the tab bar is scrolled.
#[derive(Default)]
pub struct TabStrip {
    /// In pixels; brought within limits when drawn.
    pub offset: f32,
    /// Width of the visible part, as of the last frame.
    pub room: f32,
    /// Shown tab, number of tabs and room for which the shown tab was last scrolled to. The
    /// user may scroll it away afterwards.
    settled: Option<(usize, usize, u32)>,
}

impl TabStrip {
    /// Keeps the offset within `total` pixels of tabs, and scrolls to the shown tab, which
    /// covers `from..to`, after another one was chosen.
    fn settle(&mut self, room: f32, total: f32, key: (usize, usize), (from, to): (f32, f32)) {
        let key = Some((key.0, key.1, room.to_bits()));
        if self.settled != key {
            self.settled = key;
            self.offset = self.offset.max(to - room).min(from);
        }
        self.room = room;
        self.offset = self.offset.min(total - room).max(0.0).round();
    }
}

/// The bar above the text: one tab per file and the three modes. `inset` is left free.
#[allow(clippy::too_many_arguments)]
pub fn tab_bar(
    canvas: &mut Canvas,
    pen: &mut Pen,
    hits: &mut Hits,
    bar: Rect,
    tabs: &[Tab],
    active: usize,
    mode: Mode,
    inset: f32,
    strip: &mut TabStrip,
) {
    let (theme, s) = (pen.theme, pen.scale);
    canvas.rect(bar.x, bar.y, bar.width, bar.height, theme.panel);
    canvas.rect(bar.x, bar.y + bar.height - 1.0, bar.width, 1.0, theme.line);
    let inner = |x: f32, width: f32| Rect {
        x,
        y: bar.y,
        width,
        height: bar.height - 1.0,
    };

    let left = bar.x + inset;

    let modes = [
        ("Preview", Mode::View),
        ("Split", Mode::Split),
        ("Source", Mode::Source),
    ];
    // Other files have only one mode.
    let markdown = tabs
        .get(active)
        .is_some_and(|tab| tab.kind == Kind::Markdown);
    let modes = if markdown { &modes[..] } else { &[] };
    let mode_width = 66.0 * s;
    let modes_left = bar.x + bar.width - mode_width * modes.len() as f32;
    for (number, &(name, wanted)) in modes.iter().enumerate() {
        let area = inner(modes_left + number as f32 * mode_width, mode_width);
        let action = Action::Show(wanted);
        pen.button(canvas, hits, area, name, mode == wanted, action);
    }

    let room = (modes_left - left - 8.0 * s).max(0.0);
    let close = 24.0 * s;
    let labels: Vec<(String, f32)> = tabs
        .iter()
        .map(|tab| {
            let mark = if tab.editor.is_modified() { "• " } else { "" };
            let warning = if tab.foreign.is_some() { "⚠ " } else { "" };
            let label = format!("{warning}{mark}{}", tab.name());
            let width = (pen.width(&label) + 14.0 * s + close).min(TAB_MAX * s);
            (label, width)
        })
        .collect();
    let wanted: f32 = labels.iter().map(|(_, width)| width).sum();
    // Too many tabs share the room, down to a width that still shows a part of the name.
    let most = if wanted > room {
        (room / tabs.len().max(1) as f32).max(TAB_MIN * s)
    } else {
        f32::INFINITY
    };
    // Left edges and widths of the tabs, from the start of the first one.
    let mut total = 0.0;
    let places: Vec<(f32, f32)> = labels
        .iter()
        .map(|(_, width)| {
            let place = (total, width.min(most).floor());
            total += place.1;
            place
        })
        .collect();
    let arrow = (ARROW_WIDTH * s).round();
    let visible = if total > room {
        (room - 2.0 * arrow).max(0.0).floor()
    } else {
        room
    };
    let shown = places.get(active).map_or((0.0, 0.0), |&(x, w)| (x, x + w));
    strip.settle(visible, total, (active, tabs.len()), shown);
    if total > room {
        let arrows = [("‹", false, 0.0), ("›", true, arrow)];
        for (sign, forward, at) in arrows {
            let area = inner(left + visible + at, arrow);
            let action = Action::ScrollTabs(forward);
            pen.button(canvas, hits, area, sign, false, action);
        }
    }

    // The part of the bar between `from` and `to`, cut off at the ends of the visible part.
    let clip = |from: f32, to: f32| {
        let (from, to) = (from.max(0.0), to.min(visible));
        inner(left + from, (to - from).max(0.0))
    };
    for (index, ((label, _), (at, width))) in labels.iter().zip(places).enumerate() {
        let x = at - strip.offset;
        if x + width <= 0.0 || x >= visible {
            continue;
        }
        let area = clip(x, x + width);
        if index == active {
            canvas.rect(area.x, area.y, area.width, bar.height, theme.background);
            canvas.rect(area.x, area.y, area.width, 2.0 * s, theme.link);
        }
        let ink = if index == active {
            theme.text
        } else {
            theme.muted
        };
        hits.add(area, Action::Tab(index));
        // A very narrow tab has no room for a close button; middle click still works.
        let button = x + width - close;
        if width > 2.0 * close {
            let cross = clip(button, x + width);
            let indent = (close - pen.width("×")) / 2.0 + button.min(0.0);
            pen.text(canvas, "×", cross, indent, theme.muted, false);
            hits.add(cross, Action::Close(index));
        }
        let title = clip(x, button);
        pen.text(canvas, label, title, 10.0 * s + x.min(0.0), ink, false);
        let edge = clip(x + width - 1.0, x + width);
        canvas.rect(edge.x, edge.y, edge.width, edge.height, theme.line);
    }
}

/// The part of the sidebar below its heads.
pub fn below_heads(area: Rect, scale: f32) -> Rect {
    let header = (BAR_HEIGHT * scale).round().min(area.height);
    Rect {
        y: area.y + header,
        height: area.height - header,
        ..area
    }
}

/// The sidebar with one or two lists below each other. `current` is the identity of the shown file.
pub fn sidebar(
    canvas: &mut Canvas,
    pen: &mut Pen,
    hits: &mut Hits,
    area: Rect,
    sidebar: &mut Sidebar,
    current: Option<&Path>,
    typing: bool,
) {
    let (theme, s) = (pen.theme, pen.scale);
    canvas.rect(area.x, area.y, area.width, area.height, theme.panel);
    let header = (BAR_HEIGHT * s).round().min(area.height);
    let lists = sidebar.lists(below_heads(area, s));
    for &(panel, list) in &lists {
        let list = if panel == Panel::Files {
            names_field(canvas, pen, hits, list, sidebar, typing)
        } else {
            list
        };
        side_list(canvas, pen, hits, list, panel, sidebar, current);
    }
    if let [_, (_, lower)] = lists[..] {
        canvas.rect(lower.x, lower.y - 1.0, lower.width, 1.0, theme.line);
    }

    let inset = (HAMBURGER_WIDTH * s).round();
    canvas.rect(area.x, area.y, area.width, header, theme.panel);
    let mut heads = vec![
        ("Files", Panel::Files, Action::Files),
        ("Outline", Panel::Outline, Action::Outline),
    ];
    if sidebar.results.is_some() {
        heads.push(("Results", Panel::Results, Action::Results));
    }
    let width = ((area.width - inset) / heads.len() as f32).floor().max(0.0);
    for (number, (name, shows, action)) in heads.into_iter().enumerate() {
        let tab = Rect {
            x: area.x + inset + number as f32 * width,
            y: area.y,
            width,
            height: header,
        };
        let active = lists.iter().any(|(panel, _)| *panel == shows);
        pen.button(canvas, hits, tab, name, active, action);
    }
    canvas.rect(
        area.x + area.width - 1.0,
        area.y,
        1.0,
        area.height,
        theme.line,
    );
}

/// The field above the file tree. Returns what is left for the list.
fn names_field(
    canvas: &mut Canvas,
    pen: &mut Pen,
    hits: &mut Hits,
    list: Rect,
    sidebar: &Sidebar,
    typing: bool,
) -> Rect {
    let (theme, s) = (pen.theme, pen.scale);
    let pad = (6.0 * s).round();
    let row = (ROW_HEIGHT * s).round();
    let used = row + 2.0 * pad;
    if list.height < used + row {
        return list;
    }
    let names = &sidebar.names;
    let close = if names.active() { row } else { 0.0 };
    let field = Rect {
        x: list.x + pad,
        y: list.y + pad,
        width: (list.width - 2.0 * pad - close).max(0.0),
        height: row,
    };
    pen.field(canvas, hits, field, &names.input, typing, Input::Names);
    if names.active() {
        let button = Rect {
            x: field.x + field.width,
            width: close,
            ..field
        };
        pen.button(canvas, hits, button, "×", false, Action::EndNames);
    } else if !typing {
        pen.text(canvas, "Find file", field, 8.0 * s, theme.muted, false);
    }
    Rect {
        y: list.y + used,
        height: list.height - used,
        ..list
    }
}

/// One list of the sidebar.
fn side_list(
    canvas: &mut Canvas,
    pen: &mut Pen,
    hits: &mut Hits,
    list: Rect,
    panel: Panel,
    sidebar: &mut Sidebar,
    current: Option<&Path>,
) {
    let (theme, s) = (pen.theme, pen.scale);
    let row = (ROW_HEIGHT * s).round();
    let count = match panel {
        Panel::Files => sidebar.rows().len(),
        Panel::Outline => sidebar.headings.len(),
        Panel::Results => sidebar.results.as_ref().map_or(0, |r| r.rows.len()),
    };
    let searching = panel == Panel::Files && sidebar.names.active();
    let empty = match panel {
        Panel::Outline => Some("No headings"),
        Panel::Files if sidebar.names.is_reading() => Some("Reading the names…"),
        Panel::Files if searching => Some("No such file"),
        _ => None,
    };
    if let Some(empty) = empty.filter(|_| count == 0) {
        let line = Rect {
            height: row.min(list.height),
            ..list
        };
        pen.text(canvas, empty, line, 10.0 * s, theme.muted, false);
    }
    let slot = panel as usize;
    if searching {
        // The chosen file stays in view.
        let at = sidebar.names.selected as f32 * row;
        if sidebar.names.follow {
            sidebar.scroll[slot] = sidebar.scroll[slot].min(at).max(at + row - list.height);
            sidebar.names.follow = false;
        }
    }
    let limit = (count as f32 * row - list.height + row).max(0.0);
    sidebar.scroll[slot] = sidebar.scroll[slot].clamp(0.0, limit);
    let scroll = sidebar.scroll[slot].round();

    let first = (scroll / row) as usize;
    let visible = (list.height / row) as usize + 2;
    let mut pane = canvas.pane(list);
    for index in (first..count).take(visible) {
        let y = index as f32 * row - scroll;
        let line = Rect {
            x: 0.0,
            y,
            width: (list.width - 1.0).max(0.0),
            height: row,
        };
        // A row can reach beyond the list; the click area must not.
        let shown = Rect {
            x: list.x,
            y: list.y + y.max(0.0),
            width: line.width,
            height: (row + y.min(0.0)).min(list.height - y.max(0.0)).max(0.0),
        };
        match panel {
            Panel::Outline => {
                let (level, text, _) = &sidebar.headings[index];
                let indent = 10.0 * s + f32::from(level.saturating_sub(1)) * 14.0 * s;
                pen.text(&mut pane, text, line, indent, theme.text, *level == 1);
                hits.0.push((shown, Action::Heading(index)));
            }
            Panel::Files => {
                let entry = &sidebar.rows()[index];
                let marked = if searching {
                    index == sidebar.names.selected
                } else {
                    !entry.folder && current == Some(entry.path.as_path())
                };
                if marked {
                    pane.rect(0.0, y, line.width, row, theme.selection);
                }
                if searching {
                    // The folder behind the name, as far as there is room.
                    let inside = entry.path.strip_prefix(sidebar.root()).ok();
                    let folder = inside.and_then(Path::parent).unwrap_or(Path::new(""));
                    let behind = 10.0 * s + pen.width(&entry.name) + 10.0 * s;
                    let folder = folder.to_string_lossy();
                    pen.text(&mut pane, &entry.name, line, 10.0 * s, theme.text, false);
                    pen.text(&mut pane, &folder, line, behind, theme.muted, false);
                    hits.0.push((shown, Action::File(index)));
                    continue;
                }
                let indent = 10.0 * s + entry.depth as f32 * 14.0 * s;
                if entry.folder {
                    let arrow = if entry.open { "▾" } else { "▸" };
                    pen.text(&mut pane, arrow, line, indent, theme.muted, false);
                }
                let name = indent + 14.0 * s;
                pen.text(&mut pane, &entry.name, line, name, theme.text, false);
                hits.0.push((shown, Action::File(index)));
            }
            Panel::Results => match sidebar.results.as_ref().and_then(|r| r.rows.get(index)) {
                Some(Row::File(name)) => {
                    pen.text(&mut pane, name, line, 8.0 * s, theme.text, true);
                }
                Some(Row::Hit {
                    line: number,
                    preview,
                    ..
                }) => {
                    let text = format!("{number}: {preview}");
                    pen.text(&mut pane, &text, line, 18.0 * s, theme.muted, false);
                    hits.0.push((shown, Action::Hit(index)));
                }
                None => {}
            },
        }
    }
}

/// The line at the bottom of the window.
pub fn status_line(canvas: &mut Canvas, pen: &mut Pen, area: Rect, text: &str) {
    let theme = pen.theme;
    canvas.rect(area.x, area.y, area.width, area.height, theme.panel);
    canvas.rect(area.x, area.y, area.width, 1.0, theme.line);
    pen.text(canvas, text, area, 12.0 * pen.scale, theme.muted, false);
}
