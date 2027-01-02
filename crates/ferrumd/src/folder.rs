//! Searching all text files below a folder.

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ferrumd_editor::Search;

use crate::sidebar::Listed;

/// The search runs while the window waits, so it gives up in time.
const TIME_LIMIT: Duration = Duration::from_secs(2);
/// Files that are looked at.
const FILE_LIMIT: usize = 5000;
/// Hits that are listed.
const HIT_LIMIT: usize = 1000;
/// Larger files are left out.
const SIZE_LIMIT: u64 = 4_000_000;
/// Folders with build output and downloaded code.
pub const SKIPPED: [&str; 2] = ["target", "node_modules"];
/// Characters shown before a match.
const PREVIEW_BEFORE: usize = 10;
/// Characters shown altogether.
const PREVIEW_LENGTH: usize = 120;

/// A line of the result list.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// Heads the hits of a file, named relative to the searched folder.
    File(String),
    Hit {
        path: PathBuf,
        /// Counted from one.
        line: usize,
        /// Bytes of the match in the text that was searched.
        range: Range<usize>,
        preview: String,
    },
}

/// What a search through a folder found.
#[derive(Debug, Default)]
pub struct Results {
    pub rows: Vec<Row>,
    pub hits: usize,
    pub files: usize,
    /// A limit ended the search early.
    pub incomplete: bool,
}

impl Results {
    /// The numbers of hits and files for the find bar.
    pub fn summary(&self) -> String {
        let more = if self.incomplete { "+" } else { "" };
        format!("{}{more} hits in {} files", self.hits, self.files)
    }

    /// Adds the matches in one file.
    fn add(&mut self, search: &Search, path: &Path, name: String, text: &str) {
        let (found, total) = search.find_all(text, HIT_LIMIT - self.hits);
        self.incomplete |= total > found.len();
        if found.is_empty() {
            return;
        }
        self.files += 1;
        self.hits += found.len();
        self.rows.push(Row::File(name));
        let (mut line, mut counted) = (1, 0);
        for range in found {
            line += text.as_bytes()[counted..range.start]
                .iter()
                .filter(|&&b| b == b'\n')
                .count();
            counted = range.start;
            let start = text[..range.start].rfind('\n').map_or(0, |i| i + 1);
            // Long lines are shown from shortly before the match.
            let from = text[start..range.start]
                .char_indices()
                .rev()
                .nth(PREVIEW_BEFORE - 1)
                .map_or(start, |(i, _)| start + i);
            let preview: String = text[from..]
                .chars()
                .take_while(|&c| c != '\n' && c != '\r')
                .take(PREVIEW_LENGTH)
                .collect();
            self.rows.push(Row::Hit {
                path: path.to_path_buf(),
                line,
                range,
                preview: preview.trim_start().to_owned(),
            });
        }
    }
}

/// `open` gives the text of files that are being edited, which counts instead of the disk.
pub fn search<'a>(
    root: &Path,
    search: &Search,
    listed: Listed,
    open: impl Fn(&Path) -> Option<&'a str>,
) -> Results {
    let started = Instant::now();
    let mut results = Results::default();
    let mut folders = vec![root.to_path_buf()];
    let mut seen = 0;
    while let Some(folder) = folders.pop() {
        let Ok(found) = fs::read_dir(&folder) else {
            continue;
        };
        let mut entries: Vec<_> = found.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        let mut below = Vec::new();
        for entry in entries {
            if started.elapsed() > TIME_LIMIT || seen >= FILE_LIMIT || results.hits >= HIT_LIMIT {
                results.incomplete = true;
                return results;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            // Symbolic links to folders are not followed: they can form loops.
            if kind.is_dir() {
                if !SKIPPED.contains(&name.as_str()) {
                    below.push(path);
                }
                continue;
            }
            if !listed.searches(&path) {
                continue;
            }
            seen += 1;
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let relative = relative.to_string_lossy().into_owned();
            if let Some(text) = open(&path) {
                results.add(search, &path, relative, text);
            } else if fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= SIZE_LIMIT)
                && let Ok(text) = fs::read_to_string(&path)
            {
                results.add(search, &path, relative, &text);
            }
        }
        // The stack hands out the last one first.
        folders.extend(below.into_iter().rev());
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_lines_in_text_files_below_the_folder() {
        let root = std::env::temp_dir().join(format!("ferrumd-search-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in ["sub", "target", ".git"] {
            fs::create_dir_all(root.join(folder)).expect("folder");
        }
        fs::write(root.join("a.md"), "x\r\nfind me\r\n").expect("write");
        fs::write(root.join("sub/b.txt"), format!("{}find", "é ".repeat(100))).expect("write");
        for skipped in ["target/c.md", ".git/d.md", "e.bin"] {
            fs::write(root.join(skipped), "find").expect("write");
        }
        let pattern = Search::new("find", false, false, false).expect("pattern");
        let results = search(&root, &pattern, Listed::All, |_| None);
        assert_eq!(
            (results.hits, results.files, results.incomplete),
            (2, 2, false)
        );
        assert_eq!(results.rows[0], Row::File("a.md".to_owned()));
        let Row::Hit {
            line,
            range,
            preview,
            ..
        } = &results.rows[1]
        else {
            panic!("hit expected")
        };
        assert_eq!(
            (*line, range.clone(), preview.as_str()),
            (2, 3..7, "find me")
        );
        let Row::Hit { preview, .. } = &results.rows[3] else {
            panic!("hit expected")
        };
        assert!(preview.ends_with("find") && preview.chars().count() <= 30);

        // The text of an open file replaces what is on disk.
        let edited = search(&root, &pattern, Listed::All, |p| {
            p.ends_with("a.md").then_some("nothing")
        });
        assert_eq!(edited.hits, 1);
    }
}
