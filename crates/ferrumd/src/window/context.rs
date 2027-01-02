//! What a tab or a row of the file tree offers: the menu of the right button, and the path that
//! appears when the pointer rests on the name.

use std::time::{Duration, Instant};

use super::dialog::readable;
use super::menu::{self, OnTarget, Target};
use super::{App, Confirm};
use crate::canvas::{Canvas, Rect};
use crate::chrome::{Action, Pen, ROW_HEIGHT};
use crate::links;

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
                let entry = self.sidebar.entries.get(index)?;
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

/// The name of the target, or all of its path, as other programs write it.
fn copied(target: &Target, whole: bool) -> Option<String> {
    let path = target.path()?;
    if whole {
        return Some(readable(path));
    }
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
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
