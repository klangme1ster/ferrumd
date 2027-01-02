//! Keeping up with the disk: changes made by other programs, and copies of unsaved texts.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::App;
use super::context::name_of;
use crate::file::{self, Loaded, Look};
use crate::recovery::{Copy, Recovery};
use crate::sidebar::Panel;
use crate::tab::{Foreign, Kind, Mode, Tab};

/// Unsaved changes reach their copy this long after the first of them.
const COPY_DELAY: Duration = Duration::from_secs(2);
/// Writing a large copy takes longer, so it happens less often.
const LARGE_COPY_DELAY: Duration = Duration::from_secs(10);
/// Bytes from which a text counts as large.
const LARGE_TEXT: usize = 1_000_000;
/// How often the shown file is looked at.
const WATCH_INTERVAL: Duration = Duration::from_secs(1);
/// New files are less urgent than changes to the text on screen.
const TREE_INTERVAL: Duration = Duration::from_secs(5);

impl App {
    /// Looks whether another program changed the file of the shown tab. An unchanged text is
    /// loaded again; unsaved changes stay, and saving will ask.
    pub(super) fn check_disk(&mut self) {
        let tab = self.tab_mut();
        let Some(path) = tab.file.clone() else {
            return;
        };
        let (before, found) = (tab.disk.seen, file::look(&path));
        tab.disk.seen = found;
        let Ok(stamp) = file::read_stamp(&path) else {
            return;
        };
        if stamp == tab.disk.stamp {
            tab.foreign = None;
            return;
        }
        // The notice stays until the difference is resolved.
        if stamp.is_none() {
            if tab.foreign != Some(Foreign::Removed) {
                // Some programs move a file aside while they write it anew. What was known about
                // it stays for now, so that the next look comes here again.
                tab.disk.seen = before;
                tab.foreign = Some(Foreign::Removed);
            } else if let (Some(seen), Some(stamp)) = (before, tab.disk.stamp) {
                self.look_for_renamed(seen, stamp);
            }
            return;
        }
        if tab.editor.is_modified() {
            tab.foreign = Some(Foreign::Changed);
            return;
        }
        match crate::load(Some(&path)) {
            Ok(loaded) => {
                self.replace_content(loaded);
                self.say(if self.tab().kind == Kind::Image {
                    "Reloaded: the image changed on disk"
                } else {
                    "Reloaded: the file changed on disk  •  Ctrl+Z restores the old text"
                });
            }
            Err(message) => self.say(message),
        }
    }

    /// The file of the shown tab is gone: follows it if another program only renamed it.
    fn look_for_renamed(&mut self, seen: Look, stamp: u64) {
        let Some(place) = self.tab().place.clone() else {
            return;
        };
        if let Some(new) = file::find_renamed(&place, seen, stamp)
            && self.tab_of(&new).is_none()
        {
            self.tab_mut().foreign = None;
            self.follow_file(&place, &new);
            self.say(format!("The file was renamed to {}", name_of(&new)));
        }
    }

    /// Checks the file of the shown tab if its size or time of change differ from the last
    /// look, which costs next to nothing; true if it did.
    pub(super) fn poll_disk(&mut self) -> bool {
        let tab = self.tab();
        let Some(path) = &tab.file else {
            return false;
        };
        if file::look(path) == tab.disk.seen {
            return false;
        }
        self.check_disk();
        true
    }

    /// Looks at the file when it is time; returns when to look again.
    pub(super) fn tend_watch(&mut self) -> Option<Instant> {
        self.tab().file.as_ref()?;
        if Instant::now() >= self.watch_due {
            if self.poll_disk() {
                self.redraw_later();
            }
            self.watch_due = Instant::now() + WATCH_INTERVAL;
        }
        Some(self.watch_due)
    }

    /// Reads the file tree again if it is on screen and files came or went.
    pub(super) fn tend_tree(&mut self) -> Option<Instant> {
        if !self.sidebar.shows(Panel::Files) {
            return None;
        }
        if Instant::now() >= self.tree_due {
            if self.sidebar.outdated() {
                self.sidebar.refresh();
                self.redraw_later();
            }
            self.tree_due = Instant::now() + TREE_INTERVAL;
        }
        Some(self.tree_due)
    }

    /// Puts the file's content into the shown tab as one step that can be undone.
    pub(super) fn replace_content(&mut self, loaded: Loaded) {
        let tab = self.tab_mut();
        tab.foreign = None;
        if loaded.read_only || tab.disk.read_only {
            tab.take(loaded);
            self.finder.forget_matches();
        } else {
            let top = tab.source.top_line();
            tab.editor.set_text(&loaded.text);
            tab.editor.mark_saved();
            let disk = &mut tab.disk;
            (disk.bom, disk.stamp, disk.seen) = (loaded.bom, loaded.stamp, loaded.seen);
            if self.mode() != Mode::View {
                self.sync();
                self.tab_mut().source.show_line(top);
            }
        }
        if self.mode() != Mode::Source {
            self.tab_mut().refresh_view();
        }
        self.sidebar.headings_of = None;
    }

    /// Whether a copy is missing, outdated or no longer wanted.
    fn copies_outdated(&self) -> (bool, bool) {
        let Some(recovery) = &self.recovery else {
            return (false, false);
        };
        let missing = self.tabs.iter().any(|t| {
            t.editor.is_modified() && recovery.revision_of(t.id) != Some(t.editor.revision())
        });
        let stale = recovery.tabs().any(|id| {
            !self
                .tabs
                .iter()
                .any(|t| t.id == id && t.editor.is_modified())
        });
        (missing, stale)
    }

    /// Writes and removes copies so that they match the unsaved texts.
    pub(super) fn write_copies(&mut self) {
        self.copy_due = None;
        let Some(recovery) = &mut self.recovery else {
            return;
        };
        let unwanted: Vec<u64> = recovery
            .tabs()
            .filter(|&id| {
                !self
                    .tabs
                    .iter()
                    .any(|t| t.id == id && t.editor.is_modified())
            })
            .collect();
        for id in unwanted {
            recovery.remove(id);
        }
        let mut failed = None;
        for tab in &self.tabs {
            let revision = tab.editor.revision();
            if !tab.editor.is_modified() || recovery.revision_of(tab.id) == Some(revision) {
                continue;
            }
            let copy = Copy {
                file: tab.place.clone(),
                stamp: tab.disk.stamp,
                bom: tab.disk.bom,
                text: tab.editor.text().to_owned(),
            };
            if let Err(error) = recovery.write(tab.id, revision, &copy) {
                failed = Some(error);
            }
        }
        if let Some(error) = failed {
            // Trying again after every key would only repeat the message.
            self.recovery = None;
            self.say(format!("Unsaved texts are no longer backed up: {error}"));
        }
    }

    /// Writes copies when they are due; returns when to look again.
    pub(super) fn tend_copies(&mut self) -> Option<Instant> {
        let (missing, stale) = self.copies_outdated();
        if stale {
            self.write_copies();
        } else if missing {
            let large = self.tabs.iter().any(|t| t.editor.text().len() > LARGE_TEXT);
            let delay = if large { LARGE_COPY_DELAY } else { COPY_DELAY };
            match self.copy_due {
                Some(due) if Instant::now() >= due => self.write_copies(),
                Some(_) => {}
                // Not pushed back by further typing.
                None => self.copy_due = Some(Instant::now() + delay),
            }
        } else {
            self.copy_due = None;
        }
        self.copy_due
    }

    /// Opens the texts that an instance which ended unexpectedly had not saved.
    pub(super) fn recover(&mut self, root: PathBuf) {
        let recovery = Recovery::new(root);
        let orphans = recovery.orphans();
        self.recovery = Some(recovery);
        let mut restored = 0;
        let mut done = Vec::new();
        for orphan in orphans {
            for copy in &orphan.copies {
                restored += usize::from(self.restore(copy));
            }
            done.push(orphan);
        }
        // The old copies go only once the new ones exist.
        self.write_copies();
        if self.recovery.is_some() {
            for orphan in done {
                orphan.remove();
            }
        }
        if restored > 0 {
            self.say(format!(
                "Restored unsaved changes in {restored} file(s)  •  Ctrl+S saves, Ctrl+Z undoes"
            ));
        }
    }

    /// Puts an unsaved text into a tab; false if the file already has that content.
    fn restore(&mut self, copy: &Copy) -> bool {
        let existing = copy.file.as_deref().filter(|p| p.exists());
        let usable = existing.is_some_and(|path| self.open_file(path.to_path_buf()))
            && !self.tab().disk.read_only
            && !self.tab().editor.is_modified();
        // A file that is gone or cannot be used any more, a text without a name, or a second
        // copy of one file. The copy is deleted after this, so its text must end up in a tab.
        if !usable {
            let file = copy.file.clone().filter(|_| existing.is_none());
            self.add_tab(Tab::new(self.next_id, file, Loaded::default()));
        }
        let tab = self.tab_mut();
        if tab.editor.text() == copy.text {
            return false;
        }
        tab.editor.set_text(&copy.text);
        tab.editor.set_cursor(0, false);
        // Saving compares with the version the changes were made to.
        (tab.disk.stamp, tab.disk.bom) = (copy.stamp, copy.bom);
        self.check_disk();
        if self.mode() != Mode::Source {
            self.tab_mut().refresh_view();
        }
        true
    }
}
