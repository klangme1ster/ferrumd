//! The dialog for opening files and folders and for saving under a name. Its one field holds a
//! path; the list shows the folder of that path, narrowed by the rest of it.

use std::ffi::OsStr;
use std::path::{MAIN_SEPARATOR, Path, PathBuf, is_separator};

use ferrumd_editor::Editor;

use super::{App, Input};
use crate::canvas::{Canvas, Rect};
use crate::chrome::{Action, Hits, Pen, ROW_HEIGHT};
use crate::file::{self, SaveError};
use crate::sidebar::{self, Entry, Listed};
use crate::tab::{Kind, Mode, identity};

/// The entry that gives the choice of the font back to the system.
const DEFAULT_FONT: &str = "Default";

/// What the chosen path is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Purpose {
    OpenFile,
    OpenFolder,
    SaveAs,
    /// Recently used files, narrowed by any part of their path.
    Recent,
    /// Font families for source and code, narrowed the same way.
    CodeFont,
    /// Another name for a file; there is no list.
    Rename,
}

impl Purpose {
    /// Whether the dialog offers a given list instead of folders.
    fn is_choice(self) -> bool {
        matches!(self, Purpose::Recent | Purpose::CodeFont)
    }
}

/// The open dialog.
pub struct Dialog {
    pub purpose: Purpose,
    pub input: Editor,
    /// Relative paths start here.
    base: PathBuf,
    /// The listed folder, whether hidden entries are included, and its content.
    listed: Option<(PathBuf, bool, Vec<Entry>)>,
    /// The rows of the list.
    pub shown: Vec<Entry>,
    pub selected: Option<usize>,
    /// What is offered if `Purpose::is_choice`.
    choices: Vec<PathBuf>,
    /// First visible row.
    first: usize,
    /// Visible rows, as of the last frame.
    rows: usize,
    /// Why the last request did not work.
    pub message: Option<String>,
    /// An existing file that a second request overwrites.
    overwrite: Option<PathBuf>,
    /// The file to rename.
    from: PathBuf,
}

/// The path without the prefix Windows puts before canonical paths.
pub(super) fn readable(path: &Path) -> String {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned(),
    }
}

/// A folder as text that a name can be typed behind.
fn with_separator(folder: &Path) -> String {
    let mut text = readable(folder);
    if !text.ends_with(is_separator) {
        text.push(MAIN_SEPARATOR);
    }
    text
}

impl Dialog {
    /// A dialog that offers `choices` instead of a folder.
    pub fn choose(purpose: Purpose, choices: Vec<PathBuf>) -> Dialog {
        let mut dialog = Dialog::new(purpose, PathBuf::from("."));
        dialog.choices = choices;
        dialog.set_input("");
        dialog
    }

    /// A dialog that starts in the folder `base`.
    pub fn new(purpose: Purpose, base: PathBuf) -> Dialog {
        let mut dialog = Dialog {
            purpose,
            input: Editor::new(String::new()),
            base: identity(&base),
            listed: None,
            shown: Vec::new(),
            selected: None,
            choices: Vec::new(),
            first: 0,
            rows: 10,
            message: None,
            overwrite: None,
            from: PathBuf::new(),
        };
        if !purpose.is_choice() && purpose != Purpose::Rename {
            let start = with_separator(&dialog.base);
            dialog.set_input(&start);
        }
        dialog
    }

    /// Asks for another name for a file. The name is selected up to its extension.
    pub fn rename(from: PathBuf) -> Dialog {
        let text = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
        let (name, stem) = (text(from.file_name()), text(from.file_stem()));
        let mut dialog = Dialog::new(Purpose::Rename, PathBuf::from("."));
        dialog.set_input(&name);
        dialog.input.set_cursor(0, false);
        dialog.input.set_cursor(stem.len().min(name.len()), true);
        dialog.from = from;
        dialog
    }

    /// The path with the typed name, if it can be one.
    fn renamed(&mut self) -> Option<PathBuf> {
        let name = self.input.text();
        // Windows would take a colon for a part of a file.
        let forbidden = |c: char| is_separator(c) || (cfg!(windows) && "<>:\"|?*".contains(c));
        if name.trim().is_empty() || [".", ".."].contains(&name) || name.contains(forbidden) {
            self.message = Some("That cannot be the name of a file".to_owned());
            return None;
        }
        Some(self.from.with_file_name(name))
    }

    /// Replaces the text of the field and puts the cursor behind it.
    fn set_input(&mut self, text: &str) {
        self.input = Editor::new(text.to_owned());
        self.input.set_cursor(text.len(), false);
        self.update();
    }

    /// The typed path, with `~` as the home folder.
    pub fn path(&self) -> PathBuf {
        self.resolve(self.input.text())
    }

    /// See `path`.
    fn resolve(&self, typed: &str) -> PathBuf {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        match (typed.strip_prefix('~'), home) {
            (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(is_separator) => {
                PathBuf::from(home).join(rest.trim_start_matches(is_separator))
            }
            _ => self.base.join(typed),
        }
    }

    /// The folder that is listed and the beginning of a name in it.
    fn split(&self) -> (PathBuf, String) {
        let typed = self.input.text();
        let cut = typed.rfind(is_separator).map_or(0, |i| i + 1);
        let (folder, name) = typed.split_at(cut);
        (self.resolve(folder), name.to_owned())
    }

    /// Call after every change of the field.
    pub fn update(&mut self) {
        if self.purpose == Purpose::Rename {
            self.message = None;
            return;
        }
        if self.purpose.is_choice() {
            let wanted = self.input.text().to_lowercase();
            self.shown = self
                .choices
                .iter()
                .map(|path| Entry {
                    path: path.clone(),
                    name: readable(path),
                    folder: false,
                    depth: 0,
                    open: false,
                })
                .filter(|e| e.name.to_lowercase().contains(&wanted))
                .collect();
            self.selected = (!self.shown.is_empty()).then_some(0);
            self.first = 0;
            self.message = None;
            return;
        }
        let (folder, name) = self.split();
        let hidden = name.starts_with('.');
        let current = self
            .listed
            .as_ref()
            .is_some_and(|(f, h, _)| *f == folder && *h == hidden);
        if !current {
            let mut entries = sidebar::list(&folder, 0, hidden, Listed::All);
            if self.purpose == Purpose::OpenFolder {
                entries.retain(|e| e.folder);
            }
            self.listed = Some((folder.clone(), hidden, entries));
        }
        let wanted = name.to_lowercase();
        let entries = self.listed.iter().flat_map(|(_, _, entries)| entries);
        self.shown = entries
            .filter(|e| e.name.to_lowercase().contains(&wanted))
            .cloned()
            .collect();
        // Names that begin with the typed text come first.
        self.shown
            .sort_by_key(|e| !e.name.to_lowercase().starts_with(&wanted));
        // Enter takes the best match, except where the typed name itself is meant.
        self.selected =
            (!name.is_empty() && self.purpose != Purpose::SaveAs && !self.shown.is_empty())
                .then_some(0);
        if name.is_empty()
            && let Some(parent) = folder.parent()
        {
            self.shown.insert(
                0,
                Entry {
                    path: parent.to_path_buf(),
                    name: "..".to_owned(),
                    folder: true,
                    depth: 0,
                    open: false,
                },
            );
        }
        self.first = 0;
        self.message = None;
        self.overwrite = None;
    }

    /// Moves the selection in the list and keeps it visible.
    pub fn select(&mut self, down: bool) {
        let Some(last) = self.shown.len().checked_sub(1) else {
            return;
        };
        let next = match self.selected {
            None => 0,
            Some(at) if down => (at + 1).min(last),
            Some(at) => at.saturating_sub(1),
        };
        self.selected = Some(next);
        self.first = self
            .first
            .min(next)
            .max((next + 1).saturating_sub(self.rows));
    }

    /// Scrolls the list without changing the selection.
    pub fn scroll(&mut self, rows: isize) {
        let limit = self.shown.len().saturating_sub(self.rows);
        self.first = self.first.saturating_add_signed(rows).min(limit);
    }

    /// Tab: completes the field with the selected or only entry.
    pub fn complete(&mut self) {
        let entry = self
            .selected
            .and_then(|at| self.shown.get(at))
            .or_else(|| (self.shown.len() == 1).then(|| &self.shown[0]));
        let Some(entry) = entry else {
            return;
        };
        let text = if entry.folder {
            with_separator(&entry.path)
        } else {
            readable(&entry.path)
        };
        self.set_input(&text);
    }

    /// Acts on an entry of the list; returns a file or folder to use.
    pub fn pick(&mut self, index: usize) -> Option<PathBuf> {
        let entry = self.shown.get(index)?.clone();
        if entry.folder {
            self.set_input(&with_separator(&entry.path));
            None
        } else if self.purpose == Purpose::SaveAs {
            self.set_input(&readable(&entry.path));
            None
        } else {
            Some(entry.path)
        }
    }

    /// Enter or the button; returns a file or folder to use.
    pub fn submit(&mut self) -> Option<PathBuf> {
        if let Some(at) = self.selected {
            return self.pick(at);
        }
        if self.purpose.is_choice() {
            return None;
        }
        if self.purpose == Purpose::Rename {
            return self.renamed();
        }
        let path = self.path();
        if self.input.text().is_empty() {
            None
        } else if path.is_dir() {
            if self.purpose == Purpose::OpenFolder {
                return Some(path);
            }
            self.set_input(&with_separator(&path));
            None
        } else if self.purpose == Purpose::SaveAs || path.is_file() {
            Some(path)
        } else {
            self.message = Some("There is no such file or folder".to_owned());
            None
        }
    }

    /// Draws the dialog in the middle of the window.
    pub fn draw(&mut self, canvas: &mut Canvas, pen: &mut Pen, hits: &mut Hits, window: Rect) {
        let (theme, s) = (pen.theme, pen.scale);
        // Nothing behind the dialog can be clicked.
        hits.add(window, Action::Nothing);
        let width = (640.0 * s).min(window.width - 20.0 * s).max(0.0);
        let has_list = self.purpose != Purpose::Rename;
        let height = (if has_list { 520.0 } else { 150.0 } * s)
            .min(window.height - 20.0 * s)
            .max(0.0);
        let area = Rect {
            x: ((window.width - width) / 2.0).floor(),
            y: ((window.height - height) / 2.0).floor(),
            width,
            height,
        };
        pen.panel(canvas, area);
        let pad = 12.0 * s;
        let row = (ROW_HEIGHT * s).round();
        let inner = |y: f32, height: f32| Rect {
            x: area.x + pad,
            y,
            width: (width - 2.0 * pad).max(0.0),
            height,
        };
        let (title, accept) = match self.purpose {
            Purpose::OpenFile => ("Open File", "Open"),
            Purpose::OpenFolder => ("Open Folder", "Open Folder"),
            Purpose::SaveAs => ("Save As", "Save"),
            Purpose::Recent => ("Open Recent: type to narrow the list", "Open"),
            Purpose::Rename => ("Rename", "Rename"),
            Purpose::CodeFont => ("Font for Source and Code: type to narrow the list", "Use"),
        };
        let mut y = area.y + pad;
        pen.text(canvas, title, inner(y, row), 0.0, theme.text, true);
        y += row + 4.0 * s;
        let entry = inner(y, row + 4.0 * s);
        pen.field(canvas, hits, entry, &self.input, true, Input::Dialog);
        y += entry.height + 8.0 * s;

        let buttons = area.y + area.height - pad - row;
        let message = buttons - row;
        let list = inner(y, (message - y).max(0.0));
        if has_list {
            canvas.rect(list.x, list.y, list.width, list.height, theme.background);
        }
        self.rows = ((list.height / row) as usize).max(1);
        let visible = self.shown.iter().enumerate().skip(self.first);
        for (index, item) in visible.take(self.rows) {
            let line = Rect {
                y: list.y + (index - self.first) as f32 * row,
                height: row,
                ..list
            };
            if self.selected == Some(index) {
                canvas.rect(line.x, line.y, line.width, line.height, theme.selection);
            }
            if item.folder {
                pen.text(canvas, "▸", line, 8.0 * s, theme.muted, false);
            }
            pen.text(canvas, &item.name, line, 24.0 * s, theme.text, false);
            hits.add(line, Action::Pick(index));
        }
        if let Some(text) = &self.message {
            pen.text(canvas, text, inner(message, row), 0.0, theme.link, false);
        }
        let right = area.x + width - pad;
        let cancel = Rect {
            x: right - 80.0 * s,
            y: buttons,
            width: 80.0 * s,
            height: row,
        };
        let ok = Rect {
            x: cancel.x - 118.0 * s,
            width: 110.0 * s,
            ..cancel
        };
        pen.button(canvas, hits, ok, accept, true, Action::Accept);
        pen.button(canvas, hits, cancel, "Cancel", false, Action::Cancel);
    }
}

impl App {
    /// Opens a dialog in the folder of the shown file, or that of the sidebar.
    pub(super) fn open_dialog(&mut self, purpose: Purpose) {
        let beside = self.tab().file.as_deref().and_then(Path::parent);
        let base = beside
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(|| self.sidebar.root().to_path_buf(), Path::to_path_buf);
        self.menu = None;
        self.finder.focus = None;
        self.dialog = Some(match purpose {
            Purpose::Recent => Dialog::choose(purpose, self.memory.recent.clone()),
            Purpose::CodeFont => {
                let fonts = self.code_fonts().into_iter().map(PathBuf::from);
                let choices = std::iter::once(PathBuf::from(DEFAULT_FONT)).chain(fonts);
                Dialog::choose(purpose, choices.collect())
            }
            _ => Dialog::new(purpose, base),
        });
    }

    /// The dialog has chosen `path`.
    pub(super) fn dialog_done(&mut self, path: PathBuf) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        match dialog.purpose {
            Purpose::OpenFile | Purpose::Recent => {
                if !self.open_file(path) {
                    dialog.message = self.message.take();
                    self.dialog = Some(dialog);
                }
            }
            Purpose::OpenFolder => self.show_folder(&path),
            Purpose::CodeFont => {
                let name = path.to_string_lossy().into_owned();
                self.memory.code_font = (name != DEFAULT_FONT).then_some(name);
                self.apply_code_font();
            }
            Purpose::Rename => {
                if let Err(message) = self.rename_file(&dialog.from, &path) {
                    dialog.message = Some(message);
                    self.dialog = Some(dialog);
                }
            }
            Purpose::SaveAs => {
                if let Err(message) = self.save_as(&path, dialog.overwrite.as_ref()) {
                    dialog.overwrite = Some(path);
                    dialog.message = Some(message);
                    self.dialog = Some(dialog);
                }
            }
        }
    }

    /// Gives the current text a file name. An existing file is only replaced when `agreed`
    /// names it, which the message of the error asks for.
    pub(super) fn save_as(&mut self, path: &Path, agreed: Option<&PathBuf>) -> Result<(), String> {
        if self.tab_of(path).is_some_and(|index| index != self.active) {
            return Err("That file is open in another tab".to_owned());
        }
        let tab = &mut self.tabs[self.active];
        if tab.kind == Kind::Image {
            return Err(tab.read_only_reason().to_owned());
        }
        if tab.disk.read_only {
            return Err("Not saved: the text is not valid UTF-8".to_owned());
        }
        let force = agreed.is_some_and(|agreed| agreed == path);
        if !force && path.exists() {
            return Err("The file exists. Save again to overwrite it.".to_owned());
        }
        match file::save(path, tab.editor.text(), tab.disk.bom, None, force) {
            Ok(stamp) => {
                tab.set_file(path.to_path_buf());
                tab.saved(stamp);
                // Another name can make it a file of another kind.
                if self.mode() != Mode::Source {
                    self.tab_mut().refresh_view();
                }
                self.remember(path);
                self.sidebar.refresh();
                self.say("Saved");
                Ok(())
            }
            Err(SaveError::Changed) => {
                Err("The file exists. Save again to overwrite it.".to_owned())
            }
            Err(SaveError::Io(error)) => Err(format!("Not saved: {error}")),
        }
    }
}
