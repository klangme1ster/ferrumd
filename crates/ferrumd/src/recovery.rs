//! Copies of unsaved texts, so that they survive a crash or a killed session. The files the
//! user works on are only written when the user saves.
//!
//! Every running instance has its own folder with a lock file it holds. A folder whose lock
//! is free belongs to an instance that ended without cleaning up.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// First line of every copy; the number is the version of the format.
const HEADER: &str = "ferrumd-recovery 1";
/// Name of the lock file in each folder.
const LOCK: &str = "lock";

/// An unsaved text as it was found.
#[derive(Debug, PartialEq)]
pub struct Copy {
    /// `None` for a text that never had a name.
    pub file: Option<PathBuf>,
    /// Stamp of the file version that was edited.
    pub stamp: Option<u64>,
    pub bom: bool,
    pub text: String,
}

impl Copy {
    /// Four lines about the text, then the text itself.
    fn serialize(&self) -> Vec<u8> {
        let stamp = self.stamp.map_or_else(|| "-".to_owned(), |s| s.to_string());
        let file = self
            .file
            .as_deref()
            .and_then(Path::to_str)
            .filter(|p| !p.contains(['\n', '\r']))
            .unwrap_or_default();
        let head = format!("{HEADER}\n{stamp}\n{}\n{file}\n", self.bom);
        [head.as_bytes(), self.text.as_bytes()].concat()
    }

    /// The reverse of `serialize`; `None` if the format is unknown.
    fn parse(content: &str) -> Option<Copy> {
        let mut parts = content.splitn(5, '\n');
        if parts.next()? != HEADER {
            return None;
        }
        let stamp = parts.next()?.parse().ok();
        let bom = parts.next()?.parse().ok()?;
        let file = parts.next()?;
        Some(Copy {
            file: (!file.is_empty()).then(|| file.into()),
            stamp,
            bom,
            text: parts.next()?.to_owned(),
        })
    }
}

/// The copies an ended instance left behind. Keeps them locked until they are dropped.
pub struct Orphan {
    folder: PathBuf,
    /// Held so that no other instance recovers the same texts.
    lock: File,
    pub copies: Vec<Copy>,
}

impl Orphan {
    /// Deletes the folder, after its texts are safe elsewhere.
    pub fn remove(self) {
        drop(self.lock);
        let _ = fs::remove_dir_all(self.folder);
    }
}

/// The copies of this instance.
pub struct Recovery {
    root: PathBuf,
    /// Own folder and lock, created with the first copy.
    session: Option<(PathBuf, File)>,
    /// Text revision of the copy of each tab.
    written: HashMap<u64, u64>,
}

/// The texts may be private: only the user can read them.
fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

/// Creates a folder with its parents that only the user can enter.
fn create_folder(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

impl Recovery {
    /// `root` holds one folder per running instance. Nothing is created before the first copy.
    pub fn new(root: PathBuf) -> Recovery {
        Recovery {
            root,
            session: None,
            written: HashMap::new(),
        }
    }

    /// The folder of this instance, created and locked on the first call.
    fn folder(&mut self) -> io::Result<PathBuf> {
        if let Some((folder, _)) = &self.session {
            return Ok(folder.clone());
        }
        let time = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let folder = self.root.join(format!("{}-{time}", std::process::id()));
        create_folder(&folder)?;
        let lock = private(OpenOptions::new().write(true).create(true).truncate(false))
            .open(folder.join(LOCK))?;
        lock.try_lock().map_err(io::Error::from)?;
        self.session = Some((folder.clone(), lock));
        Ok(folder)
    }

    /// The text revision that was last copied for a tab.
    pub fn revision_of(&self, tab: u64) -> Option<u64> {
        self.written.get(&tab).copied()
    }

    /// The tabs that have a copy.
    pub fn tabs(&self) -> impl Iterator<Item = u64> + '_ {
        self.written.keys().copied()
    }

    /// Writes the copy of a tab. An older copy stays intact until the new one is complete.
    pub fn write(&mut self, tab: u64, revision: u64, copy: &Copy) -> io::Result<()> {
        let folder = self.folder()?;
        let (target, temporary) = (folder.join(format!("{tab}")), folder.join("new"));
        let mut file =
            private(OpenOptions::new().write(true).create(true).truncate(true)).open(&temporary)?;
        file.write_all(&copy.serialize())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, target)?;
        self.written.insert(tab, revision);
        Ok(())
    }

    /// Deletes the copy of a tab, after saving or closing it.
    pub fn remove(&mut self, tab: u64) {
        if self.written.remove(&tab).is_some()
            && let Some((folder, _)) = &self.session
        {
            let _ = fs::remove_file(folder.join(format!("{tab}")));
        }
    }

    /// The program ends as the user wants it: nothing is to be recovered.
    pub fn discard(&mut self) {
        if let Some((folder, lock)) = self.session.take() {
            drop(lock);
            let _ = fs::remove_dir_all(folder);
        }
        self.written.clear();
    }

    /// Finds the copies of all instances that are no longer running.
    pub fn orphans(&self) -> Vec<Orphan> {
        let Ok(folders) = fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let own = self.session.as_ref().map(|(folder, _)| folder.as_path());
        let mut orphans = Vec::new();
        for folder in folders.flatten().map(|e| e.path()) {
            if Some(folder.as_path()) == own || !folder.is_dir() {
                continue;
            }
            let Ok(lock) = OpenOptions::new().write(true).open(folder.join(LOCK)) else {
                continue;
            };
            if lock.try_lock().is_err() {
                continue;
            }
            let Ok(files) = fs::read_dir(&folder) else {
                continue;
            };
            let mut names: Vec<PathBuf> = files.flatten().map(|e| e.path()).collect();
            names.sort();
            let copies = names
                .iter()
                // Named after tabs; a half written one is called differently.
                .filter(|p| {
                    let name = p.file_name().and_then(|n| n.to_str());
                    name.is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
                })
                .filter_map(|p| Copy::parse(&fs::read_to_string(p).ok()?))
                .collect();
            orphans.push(Orphan {
                folder,
                lock,
                copies,
            });
        }
        orphans
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_copies_of_ended_instances_are_offered() {
        let root = std::env::temp_dir().join(format!("ferrumd-recovery-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let copy = Copy {
            file: Some("/a b.md".into()),
            stamp: Some(7),
            bom: true,
            text: "one\r\n\ntwo".to_owned(),
        };
        let mut running = Recovery::new(root.clone());
        running.write(3, 1, &copy).expect("write");
        let other = Recovery::new(root.clone());
        assert!(other.orphans().is_empty());

        // Ending without cleaning up releases the lock.
        drop(running);
        let mut found = other.orphans();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].copies, [copy]);
        found.remove(0).remove();
        assert!(other.orphans().is_empty());
    }
}
