//! The left panel: the files below a folder, or the headings of the current document.

use std::fs;
use std::path::{Path, PathBuf};

use crate::folder::Results;

/// More entries of one folder than this are not listed.
const FOLDER_LIMIT: usize = 2000;
const EXTENSIONS: [&str; 5] = ["md", "markdown", "mdown", "mkd", "txt"];

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub folder: bool,
    pub depth: usize,
    pub open: bool,
}

/// What the sidebar lists.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Panel {
    #[default]
    Files,
    Outline,
    Results,
}

#[derive(Default)]
pub struct Sidebar {
    pub visible: bool,
    pub panel: Panel,
    /// Hits of the last search through the folder.
    pub results: Option<Results>,
    root: PathBuf,
    /// The visible part of the tree from top to bottom; folders are read when opened.
    pub entries: Vec<Entry>,
    /// Scroll position in pixels, for each list.
    pub scroll: [f32; 3],
    /// Level, text and source position of the headings.
    pub headings: Vec<(u8, String, usize)>,
    /// Tab and text revision the headings were taken from.
    pub headings_of: Option<(u64, u64)>,
}

pub fn is_text(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

/// Folders first, then text files, both by name. Hidden entries only if `hidden`.
pub fn list(folder: &Path, depth: usize, hidden: bool) -> Vec<Entry> {
    let Ok(found) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = found
        .flatten()
        .filter_map(|item| {
            let name = item.file_name().to_string_lossy().into_owned();
            let path = item.path();
            // Follows symbolic links; loops are harmless as folders are only read on demand.
            let folder = path.is_dir();
            let wanted = (hidden || !name.starts_with('.')) && (folder || is_text(&path));
            wanted.then_some(Entry {
                path,
                name,
                folder,
                depth,
                open: false,
            })
        })
        .take(FOLDER_LIMIT)
        .collect();
    entries.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase()));
    entries
}

impl Sidebar {
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn set_root(&mut self, root: PathBuf) {
        self.entries = list(&root, 0, false);
        self.root = root;
        self.scroll[0] = 0.0;
    }

    /// Opens or closes the folder at `index`.
    pub fn toggle(&mut self, index: usize) {
        let Some(entry) = self.entries.get_mut(index) else {
            return;
        };
        if !entry.folder {
            return;
        }
        entry.open = !entry.open;
        let (path, depth, open) = (entry.path.clone(), entry.depth, entry.open);
        let after = index + 1;
        if open {
            self.entries
                .splice(after..after, list(&path, depth + 1, false));
        } else {
            let inside = self.entries[after..]
                .iter()
                .take_while(|e| e.depth > depth)
                .count();
            self.entries.drain(after..after + inside);
        }
    }

    /// Reads the folders again, keeping the open ones open.
    pub fn refresh(&mut self) {
        let open: Vec<PathBuf> = self
            .entries
            .iter()
            .filter(|e| e.open)
            .map(|e| e.path.clone())
            .collect();
        self.entries = list(&self.root, 0, false);
        let mut index = 0;
        while index < self.entries.len() {
            if open.contains(&self.entries[index].path) {
                self.toggle(index);
            }
            index += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_open_and_close_and_stay_open() {
        let root = std::env::temp_dir().join(format!("tbd-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("sub/deeper")).expect("folders");
        fs::create_dir_all(root.join(".git")).expect("hidden");
        for file in ["b.md", "A.txt", "image.png", "sub/c.MD", "sub/deeper/d.md"] {
            fs::write(root.join(file), "x").expect("file");
        }
        let mut sidebar = Sidebar::default();
        sidebar.set_root(root.clone());
        let names = |s: &Sidebar| s.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&sidebar), ["sub", "A.txt", "b.md"]);
        sidebar.toggle(0);
        sidebar.toggle(1);
        let all = ["sub", "deeper", "d.md", "c.MD", "A.txt", "b.md"];
        assert_eq!(names(&sidebar), all);
        fs::write(root.join("e.md"), "x").expect("file");
        sidebar.refresh();
        assert_eq!(names(&sidebar).len(), all.len() + 1);
        sidebar.toggle(0);
        assert_eq!(names(&sidebar), ["sub", "A.txt", "b.md", "e.md"]);
    }
}
