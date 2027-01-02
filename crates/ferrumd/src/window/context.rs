//! What a tab or a row of the file tree offers: the menu of the right button, and the path that
//! appears when the pointer rests on the name.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::dialog::{Dialog, readable};
use super::menu::{self, OnTarget, Target};
use super::{App, Confirm};
use crate::canvas::{Canvas, Rect};
use crate::chrome::{Action, Pen, ROW_HEIGHT};
use crate::file;
use crate::links;
use crate::tab::{Kind, Mode, identity};

/// How long the pointer has to rest on a name.
const TIP_DELAY: Duration = Duration::from_millis(500);

/// The path of the name under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Tip {
    /// The tab or the row of the tree.
    of: Action,
    due: Instant,
    shown: bool,
}

/// Draws the path below the pointer, without its beginning if it is too long.
pub(super) fn draw_tip(canvas: &mut Canvas, pen: &mut Pen, pointer: (f64, f64), text: &str) {
    let s = pen.scale;
    let (window, pad) = (canvas.width as f32, 8.0 * s);
    let room = (window - 2.0 * pad - 2.0).max(0.0);
    let mut shown = text.to_owned();
    let wanted = pen.width(&shown);
    if wanted > room {
        // All characters count as equally wide, with something to spare.
        let count = text.chars().count();
        let keep = (count as f32 * room / wanted * 0.9) as usize;
        let tail: String = text.chars().skip(count - keep.min(count)).collect();
        shown = format!("…{tail}");
    }
    let width = (pen.width(&shown) + 2.0 * pad).min(window).ceil();
    let height = (ROW_HEIGHT * s).round();
    let below = pointer.1 as f32 + 20.0 * s;
    let y = if below + height > canvas.height as f32 {
        pointer.1 as f32 - height - 4.0 * s
    } else {
        below
    };
    let area = Rect {
        x: (pointer.0 as f32).min(window - width).max(0.0).floor(),
        y: y.max(0.0).floor(),
        width,
        height,
    };
    pen.panel(canvas, area);
    let ink = pen.theme.text;
    pen.text(canvas, &shown, area, pad, ink, false);
}

impl App {
    /// The tab or the row of the file tree under the pointer.
    fn name_under_pointer(&self) -> Option<Action> {
        match self.hits.at(self.pointer.0 as f32, self.pointer.1 as f32)? {
            Action::Tab(index) | Action::Close(index) => Some(Action::Tab(index)),
            row @ Action::File(_) => Some(row),
            _ => None,
        }
    }

    /// What a menu for this part of the window is about.
    fn target_of(&self, action: Action) -> Option<Target> {
        match action {
            Action::Tab(index) => {
                let tab = self.tabs.get(index)?;
                Some(Target::Tab(tab.id, tab.place.clone()))
            }
            Action::File(index) => {
                let entry = self.sidebar.rows().get(index)?;
                let path = entry.path.clone();
                Some(if entry.folder {
                    Target::Folder(path)
                } else {
                    Target::File(path)
                })
            }
            _ => None,
        }
    }

    /// The right button: opens the menu of a tab or of a row of the file tree.
    pub(super) fn right_press(&mut self) {
        self.hide_tip();
        if self.dialog.is_some() {
            return;
        }
        // Like the other menu, it is not yet an answer to a question.
        let named = self.name_under_pointer().and_then(|at| self.target_of(at));
        if let Some(target) = named {
            let at = (self.pointer.0 as f32, self.pointer.1 as f32);
            self.menu = Some(menu::Open::on(&target, at));
            self.target = Some(target);
            self.redraw_later();
        } else if self.menu.is_some_and(|open| open.context.is_some()) {
            self.menu = None;
            self.redraw_later();
        }
    }

    /// Runs an entry of the context menu.
    pub(super) fn on_target(&mut self, what: OnTarget, previous: Option<Confirm>) {
        let Some(target) = self.target.take() else {
            return;
        };
        match what {
            OnTarget::Open => {
                if let Some(path) = target.path() {
                    self.open_file(path.to_path_buf());
                }
            }
            OnTarget::CopyName | OnTarget::CopyPath => {
                if let Some(text) = copied(&target, what == OnTarget::CopyPath)
                    && self.fill_clipboard(text.clone())
                {
                    self.say(format!("Copied: {text}"));
                }
            }
            OnTarget::ShowInFolder => {
                let Some(path) = target.path() else {
                    return;
                };
                if !path.exists() {
                    self.say("That file does not exist any more");
                } else if let Err(error) = links::show_in_folder(&readable(path)) {
                    self.say(format!("No file manager: {error}"));
                }
            }
            OnTarget::Rename => {
                // The name a tab was opened with: of a symbolic link that is the link.
                let path = match &target {
                    Target::Tab(id, _) => {
                        let tab = self.tabs.iter().find(|tab| tab.id == *id);
                        tab.and_then(|tab| tab.file.clone())
                    }
                    _ => target.path().map(Path::to_path_buf),
                };
                if let Some(path) = path {
                    self.finder.focus = None;
                    self.dialog = Some(Dialog::rename(path));
                }
            }
            OnTarget::NewWindow => {
                let open = match &target {
                    Target::Tab(id, _) => self.tabs.iter().position(|tab| tab.id == *id),
                    _ => target.path().and_then(|path| self.tab_of(path)),
                };
                // Beside this window, so that both can be seen.
                let at = self.desktop_position((60.0, 60.0));
                match (open, target.path()) {
                    (Some(index), _) => self.move_to_window(index, at),
                    (None, Some(path)) => {
                        self.start_window(path, at);
                    }
                    (None, None) => {}
                }
            }
            OnTarget::Close | OnTarget::CloseOthers => {
                let Target::Tab(id, _) = target else {
                    return;
                };
                let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
                    return;
                };
                if what == OnTarget::Close {
                    self.close(index, previous);
                } else {
                    self.close_others(index);
                }
            }
        }
    }

    /// Gives a file the name the user chose.
    pub(super) fn rename_file(&mut self, from: &Path, to: &Path) -> Result<(), String> {
        if from == to {
            return Ok(());
        }
        let place = identity(from);
        // It may be the same file in other letters, or one that is gone but still shown.
        if self
            .tab_of(to)
            .is_some_and(|index| self.tabs[index].place.as_ref() != Some(&place))
        {
            return Err("That file is open in another tab".to_owned());
        }
        file::rename(from, to)?;
        self.follow_file(&place, to);
        self.sidebar.refresh();
        self.say(format!("Renamed to {}", name_of(to)));
        Ok(())
    }

    /// A file has another name now: its tab keeps text and undo history and follows it.
    /// `place` is its old identity.
    pub(super) fn follow_file(&mut self, place: &Path, to: &Path) {
        let new = identity(to);
        for recent in &mut self.memory.recent {
            if recent == place {
                recent.clone_from(&new);
            }
        }
        let found = self
            .tabs
            .iter()
            .position(|t| t.place.as_deref() == Some(place));
        if let Some(index) = found {
            let tab = &mut self.tabs[index];
            let was = tab.kind;
            tab.set_file(to.to_path_buf());
            // The text that shows an image names it.
            if [was, tab.kind].contains(&Kind::Image)
                && !tab.waiting
                && !tab.editor.is_modified()
                && let Ok(loaded) = crate::load(tab.file.as_ref())
            {
                tab.take(loaded);
            }
            if !tab.waiting {
                tab.disk.seen = file::look(to);
            }
            let id = tab.id;
            // The copy of an unsaved text names the file.
            if let Some(recovery) = &mut self.recovery {
                recovery.remove(id);
                self.write_copies();
            }
            // Another name can make it a file of another kind.
            if index == self.active && self.mode() != Mode::Source {
                self.tab_mut().refresh_view();
            }
            self.sidebar.headings_of = None;
        }
        self.store_memory();
    }

    /// Moves the shown tab to where the pointer is in the bar.
    pub(super) fn drag_tab(&mut self) {
        if self.is_outside() {
            return self.say("Release the tab to open it in a new window");
        }
        self.message = None;
        let x = self.pointer.0 as f32;
        let areas = self
            .hits
            .0
            .iter()
            .filter_map(|&(area, action)| match action {
                Action::Tab(index) => Some((index, area)),
                _ => None,
            });
        let areas: Vec<(usize, Rect)> = areas.collect();
        let Some(&(_, own)) = areas.iter().find(|(index, _)| *index == self.active) else {
            return;
        };
        // Only if the pointer is on the tab afterwards too, or a wide neighbour would jump back.
        let wanted = areas.iter().find(|&&(index, area)| {
            let inside = x >= area.x && x < area.x + area.width;
            inside
                && if index > self.active {
                    x >= area.x + area.width - own.width
                } else {
                    x < area.x + own.width
                }
        });
        if let Some(&(index, _)) = wanted
            && index != self.active
        {
            let tab = self.tabs.remove(self.active);
            self.tabs.insert(index, tab);
            self.active = index;
            // The places of the last frame no longer hold.
            self.hits.clear();
            self.redraw_later();
        }
    }

    /// Whether the pointer is clearly outside the window. Its title bar does not count.
    fn is_outside(&self) -> bool {
        let edge = 48.0 * f64::from(self.scale_factor);
        let ((x, y), (width, height)) = (self.pointer, self.size);
        let beyond = |at: f64, size: u32| at < -edge || at > f64::from(size) + edge;
        beyond(x, width) || beyond(y, height)
    }

    /// The dragged tab was released: outside the window it gets one of its own.
    pub(super) fn drop_tab(&mut self) {
        if self.is_outside() {
            let at = self.desktop_position(self.pointer);
            self.move_to_window(self.active, at);
            self.redraw_later();
        }
    }

    /// The place on the desktop of a point of the window. Wayland does not tell it.
    fn desktop_position(&self, (x, y): (f64, f64)) -> Option<(i32, i32)> {
        let corner = self.screen.as_ref()?.window.outer_position().ok()?;
        Some((corner.x + x as i32, corner.y + y as i32))
    }

    /// Opens the file of a tab in a window of its own and closes the tab here.
    fn move_to_window(&mut self, index: usize, at: Option<(i32, i32)>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let file = tab.place.clone().filter(|place| place.is_file());
        let Some(file) = file.filter(|_| !tab.editor.is_modified()) else {
            self.activate(index);
            return self.say("Save the text first: a new window opens its file");
        };
        if self.tabs.len() == 1 {
            return self.say("This tab already has a window of its own");
        }
        if self.start_window(&file, at) {
            self.close(index, None);
        }
    }

    /// Starts the program once more with a file; false if that did not work.
    fn start_window(&mut self, file: &Path, at: Option<(i32, i32)>) -> bool {
        // The other window reads the settings as they are now.
        self.store_memory();
        // In tests this program is the test.
        if cfg!(test) {
            return true;
        }
        let started = std::env::current_exe().and_then(|program| {
            let mut command = Command::new(program);
            if let Some((x, y)) = at {
                command.arg("--at").arg(format!("{x},{y}"));
            }
            command.arg(file).stdin(Stdio::null()).spawn()
        });
        match started {
            Ok(mut child) => {
                // Only Unix needs somebody to notice its end.
                std::thread::spawn(move || child.wait());
                true
            }
            Err(error) => {
                self.say(format!("No new window: {error}"));
                false
            }
        }
    }

    /// Closes all tabs but one. Those with unsaved changes stay.
    fn close_others(&mut self, index: usize) {
        self.activate(index);
        let id = self.tab().id;
        self.tabs
            .retain(|tab| tab.id == id || tab.editor.is_modified());
        self.active = self.tabs.iter().position(|t| t.id == id).unwrap_or(0);
        if self.tabs.len() > 1 {
            self.say("Tabs with unsaved changes stay open");
        }
    }

    /// The pointer moved without a pressed button.
    pub(super) fn hover_name(&mut self) {
        let free = self.menu.is_none() && self.dialog.is_none();
        let of = self.name_under_pointer().filter(|_| free);
        if of == self.tip.map(|tip| tip.of) {
            return;
        }
        self.hide_tip();
        self.tip = of.map(|of| Tip {
            of,
            due: Instant::now() + TIP_DELAY,
            shown: false,
        });
    }

    /// Takes the path away, until the pointer goes to another name.
    pub(super) fn hide_tip(&mut self) {
        if self.tip.take().is_some_and(|tip| tip.shown) {
            self.redraw_later();
        }
    }

    /// Shows the path when it is time; returns when to look again.
    pub(super) fn tend_tip(&mut self) -> Option<Instant> {
        let tip = self.tip.as_mut().filter(|tip| !tip.shown)?;
        if Instant::now() < tip.due {
            return Some(tip.due);
        }
        tip.shown = true;
        self.redraw_later();
        None
    }

    /// The path to show now.
    pub(super) fn tip_text(&self) -> Option<String> {
        let tip = self.tip.filter(|tip| tip.shown)?;
        self.target_of(tip.of)?.path().map(readable)
    }
}

/// The last part of a path.
pub(super) fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// The name of the target, or all of its path, as other programs write it.
fn copied(target: &Target, whole: bool) -> Option<String> {
    let path = target.path()?;
    Some(if whole { readable(path) } else { name_of(path) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_copied_as_other_programs_write_them() {
        let target = |path: &str| Target::File(path.into());
        for (path, whole) in [
            ("/a b/c.md", "/a b/c.md"),
            (r"\\?\C:\a\c.md", r"C:\a\c.md"),
            (r"\\?\UNC\nas\a\c.md", r"\\nas\a\c.md"),
        ] {
            assert_eq!(copied(&target(path), true).as_deref(), Some(whole));
        }
        let name = copied(&target("/a b/c d.md"), false);
        assert_eq!(name.as_deref(), Some("c d.md"));
        assert_eq!(copied(&Target::Tab(1, None), true), None);
    }
}
