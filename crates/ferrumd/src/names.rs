//! Finding files by a part of their name. The names below the folder are read in another thread
//! when the field above the tree is first used, and forgotten when the search ends.

use std::cmp::Reverse;
use std::fs;
use std::path::{MAIN_SEPARATOR, Path, PathBuf, is_separator};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use ferrumd_editor::Editor;

use crate::folder::SKIPPED;
use crate::images;
use crate::sidebar::{Entry, Listed};

/// Names that are kept.
const NAME_LIMIT: usize = 50_000;
/// A slow network drive must not keep the thread busy for ever.
const TIME_LIMIT: Duration = Duration::from_secs(30);
/// Files that are listed.
const FOUND_LIMIT: usize = 500;

/// A file below the folder.
struct Name {
    path: PathBuf,
    /// Relative to the folder, in small letters.
    lower: String,
    /// Where the name of the file begins in `lower`.
    at: usize,
}

/// The search by name above the file tree.
pub struct Names {
    pub input: Editor,
    /// Best first; only meaningful while `active`.
    pub found: Vec<Entry>,
    /// The row that Enter opens.
    pub selected: usize,
    /// The list has to scroll to the selected row.
    pub follow: bool,
    known: Vec<Name>,
    /// Gives the names once they are read.
    reading: Option<Receiver<Vec<Name>>>,
    /// Ends the thread early.
    stop: Arc<AtomicBool>,
    /// Whether `known` belongs to the folder.
    started: bool,
}

impl Default for Names {
    fn default() -> Self {
        Names {
            input: Editor::new(String::new()),
            found: Vec::new(),
            selected: 0,
            follow: false,
            known: Vec::new(),
            reading: None,
            stop: Arc::default(),
            started: false,
        }
    }
}

impl Drop for Names {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Reads the names of all files to show below `root`.
fn read(root: &Path, listed: Listed, stop: &AtomicBool) -> Vec<Name> {
    let started = Instant::now();
    let mut names = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            if stop.load(Ordering::Relaxed)
                || names.len() >= NAME_LIMIT
                || started.elapsed() > TIME_LIMIT
            {
                return names;
            }
            let (name, path) = (entry.file_name(), entry.path());
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            // Symbolic links to folders are not followed: they can form loops.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                if !SKIPPED.contains(&&*name) {
                    folders.push(path);
                }
            } else if listed.shows(&path) {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                let lower = relative.to_string_lossy().to_lowercase();
                let at = lower.rfind(is_separator).map_or(0, |at| at + 1);
                names.push(Name { path, lower, at });
            }
        }
    }
    names
}

impl Names {
    /// Whether the files found are shown instead of the tree.
    pub fn active(&self) -> bool {
        !self.input.text().is_empty()
    }

    /// Whether names are still to come.
    pub fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Reads the names unless they are known.
    pub fn start(&mut self, root: &Path, listed: Listed) {
        if !self.started {
            self.reload(root, listed);
        }
    }

    /// Reads the names again; the old ones are used meanwhile.
    fn reload(&mut self, root: &Path, listed: Listed) {
        self.stop.store(true, Ordering::Relaxed);
        self.stop = Arc::default();
        self.started = true;
        let (sender, receiver) = mpsc::channel();
        let (root, stop) = (root.to_path_buf(), self.stop.clone());
        let work = move || {
            // Nobody listens any more if the search has ended.
            let _ = sender.send(read(&root, listed, &stop));
            images::wake();
        };
        self.reading = Some(receiver);
        if images::can_wake() {
            std::thread::spawn(work);
        } else {
            work();
            self.collect();
        }
    }

    /// Files came or went.
    pub fn refresh(&mut self, root: &Path, listed: Listed) {
        if self.started {
            self.reload(root, listed);
        }
    }

    /// Takes over what the thread has read.
    pub fn collect(&mut self) {
        let Some(reading) = &self.reading else {
            return;
        };
        match reading.try_recv() {
            Ok(names) => self.known = names,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {}
        }
        self.reading = None;
        let selected = self.selected;
        self.search();
        self.selected = selected.min(self.found.len().saturating_sub(1));
    }

    /// Looks for the typed text. Call it after every change of the field.
    pub fn search(&mut self) {
        (self.selected, self.follow) = (0, true);
        self.found.clear();
        let wanted: String = self
            .input
            .text()
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| if is_separator(c) { MAIN_SEPARATOR } else { c })
            .collect();
        if wanted.is_empty() {
            return;
        }
        // With a separator it is a part of the path.
        let in_path = wanted.contains(MAIN_SEPARATOR);
        let fits = |name: &&Name| {
            let part = if in_path { 0 } else { name.at };
            name.lower[part..].contains(&wanted)
        };
        let mut fitting: Vec<&Name> = self.known.iter().filter(fits).collect();
        fitting.sort_by_cached_key(|name| {
            let own = &name.lower[name.at..];
            (Reverse(own.starts_with(&wanted)), own.len(), &name.lower)
        });
        self.found = fitting
            .into_iter()
            .take(FOUND_LIMIT)
            .map(|name| Entry {
                path: name.path.clone(),
                name: name
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                folder: false,
                depth: 0,
                open: false,
            })
            .collect();
    }

    /// Chooses the next or previous file.
    pub fn select(&mut self, down: bool) {
        self.follow = true;
        let last = self.found.len().saturating_sub(1);
        self.selected = if down {
            (self.selected + 1).min(last)
        } else {
            self.selected.saturating_sub(1)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_found_by_a_part_of_their_name() {
        let root = std::env::temp_dir().join(format!("ferrumd-names-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in ["docs/adr", "target", ".git"] {
            fs::create_dir_all(root.join(folder)).expect("folder");
        }
        for file in [
            "Plan.md",
            "docs/my plan.md",
            "docs/adr/planning.txt",
            "docs/other.md",
            "docs/plan.exe",
            "target/plan.md",
            ".git/plan.md",
        ] {
            fs::write(root.join(file), "x").expect("write");
        }
        let mut names = Names::default();
        let mut find = |text: &str| {
            names.input = Editor::new(text.to_owned());
            names.start(&root, Listed::All);
            names.search();
            let found: Vec<String> = names.found.iter().map(|e| e.name.clone()).collect();
            found.join(", ")
        };
        // Those that begin with it come first.
        assert_eq!(find("PLAN"), "Plan.md, planning.txt, my plan.md");
        assert_eq!(find("adr/pl"), "planning.txt");
        assert_eq!(find("docs"), "");
        assert_eq!(find(" "), "");
    }
}
