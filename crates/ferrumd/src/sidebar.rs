//! The left panel: the files below a folder, or the headings of the current document.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::canvas::Rect;
use crate::folder::Results;
use crate::languages;
use crate::names::Names;

/// More entries of one folder than this are not listed.
const FOLDER_LIMIT: usize = 2000;
/// Files that are formatted.
const MARKDOWN: [&str; 9] = [
    "md", "markdown", "mdown", "mkd", "mkdn", "mdwn", "mdx", "qmd", "rmd",
];

/// A file or folder in the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub folder: bool,
    pub depth: usize,
    /// A folder whose content is listed below it.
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

/// The content and state of the left panel; `chrome::sidebar` draws it.
pub struct Sidebar {
    pub visible: bool,
    /// The upper list, or the only one.
    pub panel: Panel,
    /// Whether the outline is shown below another list.
    pub outline: bool,
    /// Share of the upper list if there are two.
    pub share: f32,
    /// Hits of the last search through the folder.
    pub results: Option<Results>,
    root: PathBuf,
    /// Time of change of each folder when it was listed.
    listed: HashMap<PathBuf, Option<SystemTime>>,
    /// The visible part of the tree from top to bottom; folders are read when opened.
    pub entries: Vec<Entry>,
    /// Call `refresh` after a change.
    pub shown: Listed,
    /// The search for files by their name.
    pub names: Names,
    /// Scroll position in pixels, for each list.
    pub scroll: [f32; 3],
    /// Level, text and source position of the headings.
    pub headings: Vec<(u8, String, usize)>,
    /// Tab and text revision the headings were taken from.
    pub headings_of: Option<(u64, u64)>,
}

/// Code and other texts that are worth a quick look.
const CODE: [&str; 81] = [
    "ahk",
    "asm",
    "awk",
    "bas",
    "bat",
    "bib",
    "c",
    "cc",
    "cfg",
    "cmake",
    "cmd",
    "conf",
    "cpp",
    "cs",
    "css",
    "csv",
    "cxx",
    "dart",
    "diff",
    "env",
    "fs",
    "go",
    "gradle",
    "h",
    "hpp",
    "hs",
    "htm",
    "html",
    "ini",
    "ino",
    "java",
    "jl",
    "js",
    "json",
    "json5",
    "jsonc",
    "jsonl",
    "jsx",
    "kt",
    "kts",
    "less",
    "log",
    "lua",
    "m",
    "mjs",
    "nix",
    "patch",
    "php",
    "pl",
    "properties",
    "ps1",
    "psd1",
    "psm1",
    "py",
    "pyi",
    "r",
    "rb",
    "reg",
    "rs",
    "rst",
    "sass",
    "scala",
    "scss",
    "service",
    "sh",
    "sql",
    "srt",
    "swift",
    "tcl",
    "tex",
    "toml",
    "ts",
    "tsv",
    "tsx",
    "vb",
    "vbs",
    "vue",
    "xml",
    "yaml",
    "yml",
    "zig",
];
/// Names of such files without an extension.
const NAMES: [&str; 6] = [
    "makefile",
    "dockerfile",
    "license",
    "readme",
    "changelog",
    "authors",
];

/// Images that can be shown.
const IMAGES: [&str; 4] = ["png", "jpg", "jpeg", "svg"];

/// Which files the tree and the searches show besides folders.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Listed {
    /// Everything that can be shown.
    #[default]
    All,
    /// Markdown and plain text.
    Documents,
}

impl Listed {
    /// Whether a file is shown.
    pub fn shows(self, path: &Path) -> bool {
        self.searches(path) || (self == Listed::All && is_image(path))
    }

    /// Whether the text in a file is searched.
    pub fn searches(self, path: &Path) -> bool {
        is_text(path) || (self == Listed::All && is_code(path))
    }
}

/// Whether the extension of the name is one of these.
fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

/// Whether the name is one of a Markdown file.
pub fn is_markdown(path: &Path) -> bool {
    has_extension(path, &MARKDOWN)
}

/// Whether the name is one of an image that can be shown.
pub fn is_image(path: &Path) -> bool {
    has_extension(path, &IMAGES)
}

/// Whether the name is one of code or another text that is no document.
fn is_code(path: &Path) -> bool {
    let plain = |name: &str| NAMES.iter().any(|known| name.eq_ignore_ascii_case(known));
    has_extension(path, &CODE)
        || path.file_name().and_then(|n| n.to_str()).is_some_and(plain)
        || languages::of_file(path) > 0
}

/// Whether the name is one of a text document. Only these are opened by links.
pub fn is_text(path: &Path) -> bool {
    is_markdown(path) || has_extension(path, &["txt"])
}

/// Folders first, then files, both by name. Hidden entries only if `hidden`.
pub fn list(folder: &Path, depth: usize, hidden: bool, listed: Listed) -> Vec<Entry> {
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
            let wanted = (hidden || !name.starts_with('.')) && (folder || listed.shows(&path));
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

/// A folder's time of change moves when entries are added, removed or renamed.
fn changed_at(folder: &Path) -> Option<SystemTime> {
    fs::metadata(folder).and_then(|m| m.modified()).ok()
}

impl Default for Sidebar {
    fn default() -> Self {
        Sidebar {
            visible: false,
            panel: Panel::Files,
            outline: true,
            share: 0.55,
            results: None,
            root: PathBuf::new(),
            listed: HashMap::new(),
            entries: Vec::new(),
            shown: Listed::All,
            names: Names::default(),
            scroll: [0.0; 3],
            headings: Vec::new(),
            headings_of: None,
        }
    }
}

impl Sidebar {
    /// The visible lists and their places within `area`, from top to bottom.
    pub fn lists(&self, area: Rect) -> Vec<(Panel, Rect)> {
        if !self.outline || self.panel == Panel::Outline {
            return vec![(self.panel, area)];
        }
        let height = (area.height * self.share).floor();
        let upper = Rect { height, ..area };
        let lower = Rect {
            y: area.y + height,
            height: area.height - height,
            ..area
        };
        vec![(self.panel, upper), (Panel::Outline, lower)]
    }

    /// Whether a list is on screen.
    pub fn shows(&self, panel: Panel) -> bool {
        self.visible && (self.panel == panel || (panel == Panel::Outline && self.outline))
    }

    /// A click on the head of a list shows it, or hides it unless it is the only one.
    pub fn switch(&mut self, panel: Panel) {
        match (panel, self.panel) {
            (Panel::Outline, Panel::Outline) => {}
            (Panel::Outline, _) => self.outline = !self.outline,
            (_, shown) if shown != panel => {
                // The outline makes room but stays.
                self.outline |= shown == Panel::Outline;
                self.panel = panel;
            }
            _ if self.outline => self.panel = Panel::Outline,
            _ => {}
        }
    }

    /// Lists a folder and notes when that was.
    fn read(&mut self, folder: &Path, depth: usize) -> Vec<Entry> {
        // Looked at first, so that a change during the listing is noticed later.
        self.listed.insert(folder.to_path_buf(), changed_at(folder));
        list(folder, depth, false, self.shown)
    }

    /// Whether entries came or went in a folder that is shown open. Costs one look per
    /// folder; closed folders are not touched.
    pub fn outdated(&self) -> bool {
        let open = self.entries.iter().filter(|e| e.open).map(|e| &e.path);
        std::iter::once(&self.root)
            .chain(open)
            .any(|folder| self.listed.get(folder) != Some(&changed_at(folder)))
    }

    /// What the file list shows: the tree, or the files found by name.
    pub fn rows(&self) -> &[Entry] {
        if self.names.active() {
            &self.names.found
        } else {
            &self.entries
        }
    }

    /// The folder at the top of the tree.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Shows another folder.
    pub fn set_root(&mut self, root: PathBuf) {
        self.listed.clear();
        self.entries = self.read(&root, 0);
        self.root = root;
        self.names = Names::default();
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
            let inside = self.read(&path, depth + 1);
            self.entries.splice(after..after, inside);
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
        self.listed.clear();
        let root = self.root.clone();
        self.names.refresh(&root, self.shown);
        self.entries = self.read(&root, 0);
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
        let root = std::env::temp_dir().join(format!("ferrumd-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("sub/deeper")).expect("folders");
        fs::create_dir_all(root.join(".git")).expect("hidden");
        for file in [
            "b.md",
            "A.txt",
            "image.png",
            "image.raw",
            "sub/c.MD",
            "sub/deeper/d.md",
        ] {
            fs::write(root.join(file), "x").expect("file");
        }
        let mut sidebar = Sidebar::default();
        sidebar.set_root(root.clone());
        let names = |s: &Sidebar| s.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&sidebar), ["sub", "A.txt", "b.md", "image.png"]);
        sidebar.toggle(0);
        sidebar.toggle(1);
        let all = [
            "sub",
            "deeper",
            "d.md",
            "c.MD",
            "A.txt",
            "b.md",
            "image.png",
        ];
        assert_eq!(names(&sidebar), all);
        fs::write(root.join("e.md"), "x").expect("file");
        sidebar.refresh();
        assert_eq!(names(&sidebar).len(), all.len() + 1);
        sidebar.toggle(0);
        assert_eq!(
            names(&sidebar),
            ["sub", "A.txt", "b.md", "e.md", "image.png"]
        );
    }

    #[test]
    fn new_and_removed_files_are_noticed_in_open_folders_only() {
        let root = std::env::temp_dir().join(format!("ferrumd-outdated-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("sub")).expect("folder");
        let mut sidebar = Sidebar::default();
        sidebar.set_root(root.clone());
        // File systems note the time only every few milliseconds.
        let pause = || std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(!sidebar.outdated());
        pause();
        fs::write(root.join("sub/a.md"), "x").expect("write");
        assert!(!sidebar.outdated(), "a closed folder");
        sidebar.toggle(0);
        assert!(!sidebar.outdated());
        pause();
        fs::write(root.join("sub/b.md"), "x").expect("write");
        assert!(sidebar.outdated());
        sidebar.refresh();
        assert_eq!(sidebar.entries.len(), 3);
        pause();
        fs::remove_file(root.join("sub/a.md")).expect("remove");
        assert!(sidebar.outdated());
    }
}
