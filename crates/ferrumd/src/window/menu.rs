//! The menus: what they contain, and drawing them.

use super::Command;
use crate::canvas::{Canvas, Rect};
use crate::chrome::{Action, Hits, Pen, ROW_HEIGHT};
use crate::compose::Format;
use crate::keys;
use crate::theme::{self, Theme};

/// Name, shortcut and command; `None` is a separator.
type Entry = Option<(&'static str, &'static str, Command)>;

/// The entry that shows a theme.
const fn choose(theme: &'static Theme) -> Entry {
    Some((theme.name, "", Command::UseTheme(theme)))
}

/// All menus from top to bottom. The shortcuts are only shown here; `App::shortcut` and the key
/// handlers implement them.
pub const MENUS: [(&str, &[Entry]); 6] = [
    (
        "File",
        &[
            Some(("New", "Ctrl+N", Command::New)),
            Some(("Open File…", "Ctrl+O", Command::OpenFile)),
            Some(("Open Folder…", "Ctrl+Shift+O", Command::OpenFolder)),
            Some(("Open Recent…", "Ctrl+R", Command::OpenRecent)),
            None,
            Some(("Save", "Ctrl+S", Command::Save)),
            Some(("Save As…", "Ctrl+Shift+S", Command::SaveAs)),
            Some(("Reload", "F5", Command::Reload)),
            None,
            Some(("Close Tab", "Ctrl+W", Command::CloseTab)),
            Some(("Quit", "Ctrl+Q", Command::Quit)),
        ],
    ),
    (
        "Edit",
        &[
            Some(("Undo", "Ctrl+Z", Command::Undo)),
            Some(("Redo", "Ctrl+Y", Command::Redo)),
            None,
            Some(("Cut", "Ctrl+X", Command::Cut)),
            Some(("Copy", "Ctrl+C", Command::Copy)),
            Some(("Copy as Plain Text", "Ctrl+Shift+C", Command::CopyPlain)),
            Some(("Paste", "Ctrl+V", Command::Paste)),
            Some(("Select All", "Ctrl+A", Command::SelectAll)),
            None,
            Some(("Find…", "Ctrl+F", Command::Find)),
            Some(("Replace…", "Ctrl+H", Command::Replace)),
            Some(("Find Next", "F3", Command::FindNext)),
            Some(("Find Previous", "Shift+F3", Command::FindPrevious)),
            Some(("Find in Folder…", "Ctrl+Shift+F", Command::FindInFolder)),
        ],
    ),
    (
        "Format",
        &[
            Some(("Bold", "Ctrl+B", Command::Format(Format::Bold))),
            Some(("Italic", "Ctrl+I", Command::Format(Format::Italic))),
            Some(("Strikethrough", "", Command::Format(Format::Strike))),
            Some(("Code", "Ctrl+`", Command::Format(Format::Code))),
        ],
    ),
    (
        "View",
        &[
            Some(("Preview", "Ctrl+E", Command::Preview)),
            Some(("Split", "Ctrl+P", Command::Split)),
            Some(("Source", "", Command::Source)),
            None,
            Some(("Sidebar", "Ctrl+J", Command::Sidebar)),
            Some(("Files", "", Command::Files)),
            Some(("Outline", "", Command::Outline)),
            None,
            Some(("Zoom In", "Ctrl++", Command::ZoomIn)),
            Some(("Zoom Out", "Ctrl+-", Command::ZoomOut)),
            Some(("Actual Size", "Ctrl+0", Command::ZoomReset)),
            Some(("Source Font…", "", Command::CodeFont)),
        ],
    ),
    (
        "Theme",
        &[
            Some(("Dark Mode", "Ctrl+D", Command::Theme)),
            None,
            choose(&theme::LIGHT),
            choose(&theme::AYU_LIGHT),
            choose(&theme::LIGHT_MODERN),
            choose(&theme::ONE_LIGHT),
            choose(&theme::SOLARIZED_LIGHT),
            None,
            choose(&theme::DARK),
            choose(&theme::AYU_DARK),
            choose(&theme::AYU_MIRAGE),
            choose(&theme::DARK_MODERN),
            choose(&theme::ONE_DARK),
            choose(&theme::SOLARIZED_DARK),
        ],
    ),
    (
        "Help",
        &[
            Some(("Keys and How It Works", "F1", Command::Help)),
            Some(("Debug Report", "", Command::Report)),
        ],
    ),
];

/// The open menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Open {
    pub menu: usize,
    /// Entry chosen with the keyboard or under the pointer.
    pub selected: Option<usize>,
}

impl Open {
    /// The command of the selected entry.
    pub fn command(&self) -> Option<Command> {
        let (_, entries) = MENUS.get(self.menu)?;
        entries.get(self.selected?)?.map(|(_, _, command)| command)
    }

    /// Moves to the next or previous entry, over separators.
    pub fn step(&mut self, down: bool) {
        let Some((_, entries)) = MENUS.get(self.menu) else {
            return;
        };
        let count = entries.len();
        let mut at = self.selected.unwrap_or(if down { count - 1 } else { 0 });
        for _ in 0..count {
            at = if down {
                (at + 1) % count
            } else {
                (at + count - 1) % count
            };
            if entries[at].is_some() {
                break;
            }
        }
        self.selected = Some(at);
    }
}

/// Draws the open menu with its top left corner at `(x, y)`: the sections in a column and
/// the entries of the chosen one beside it.
pub fn draw(
    canvas: &mut Canvas,
    pen: &mut Pen,
    hits: &mut Hits,
    open: Open,
    (x, y): (f32, f32),
    checked: &[Command],
) {
    let Some((_, entries)) = MENUS.get(open.menu) else {
        return;
    };
    let (theme, s) = (pen.theme, pen.scale);
    let row = (ROW_HEIGHT * s).round();
    let separator = (9.0 * s).round();
    let sections = 100.0 * s;
    let head = Rect {
        x,
        y,
        width: sections,
        height: row * MENUS.len() as f32 + 8.0 * s,
    };
    pen.panel(canvas, head);
    hits.add(head, Action::Nothing);
    for (number, (name, _)) in MENUS.iter().enumerate() {
        let line = Rect {
            x: x + 1.0,
            y: y + 4.0 * s + number as f32 * row,
            width: sections - 2.0,
            height: row,
        };
        if open.menu == number {
            canvas.rect(line.x, line.y, line.width, line.height, theme.selection);
        }
        pen.text(canvas, name, line, 12.0 * s, theme.text, false);
        pen.text(canvas, "▸", line, line.width - 16.0 * s, theme.muted, false);
        hits.add(line, Action::Menu(number));
    }
    let x = x + sections;
    let width = 270.0 * s;
    let height: f32 = entries
        .iter()
        .map(|e| if e.is_some() { row } else { separator })
        .sum::<f32>()
        + 8.0 * s;
    let area = Rect {
        x,
        y,
        width,
        height,
    };
    pen.panel(canvas, area);
    // Clicks between the entries must not reach what lies behind.
    hits.add(area, Action::Nothing);
    let mut top = y + 4.0 * s;
    for (index, entry) in entries.iter().enumerate() {
        let Some((name, shortcut, command)) = *entry else {
            canvas.rect(
                x + 8.0 * s,
                top + separator / 2.0,
                width - 16.0 * s,
                1.0,
                theme.line,
            );
            top += separator;
            continue;
        };
        let line = Rect {
            x: x + 1.0,
            y: top,
            width: width - 2.0,
            height: row,
        };
        if open.selected == Some(index) {
            canvas.rect(line.x, line.y, line.width, line.height, theme.selection);
        }
        if checked.contains(&command) {
            pen.text(canvas, "✓", line, 8.0 * s, theme.text, false);
        }
        pen.text(canvas, name, line, 28.0 * s, theme.text, false);
        let shortcut = &keys::shown(shortcut);
        let indent = line.width - pen.width(shortcut) - 12.0 * s;
        pen.text(canvas, shortcut, line, indent, theme.muted, false);
        hits.add(line, Action::Entry(command, index));
        top += row;
    }
}
