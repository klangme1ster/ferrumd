//! Loading and saving. The rule: never lose or silently change what is on disk.

use std::fs::{self, File, Metadata, OpenOptions};
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The byte order mark some Windows programs put at the start of a file.
const BOM: &str = "\u{feff}";

/// What can be known about a file without reading it. Comparing it costs next to nothing, unlike
/// comparing the content.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    size: u64,
    changed: SystemTime,
    /// Stays when the file is renamed, and differs from that of a copy.
    id: (u64, u64),
}

/// Without the `id`, which some network file systems make up anew each time.
impl PartialEq for Look {
    fn eq(&self, other: &Look) -> bool {
        (self.size, self.changed) == (other.size, other.changed)
    }
}

/// `None` if there is no file.
pub type Seen = Option<Look>;

/// Device and number of the file.
#[cfg(unix)]
fn id(metadata: &Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (metadata.dev(), metadata.ino())
}

/// The time of creation: the number of a file cannot be had without `unsafe`.
#[cfg(windows)]
fn id(metadata: &Metadata) -> (u64, u64) {
    use std::os::windows::fs::MetadataExt;
    (0, metadata.creation_time())
}

/// A file as it was read.
#[derive(Default)]
pub struct Loaded {
    pub text: String,
    /// The file starts with a byte order mark, which is written back.
    pub bom: bool,
    /// Not UTF-8: shown with replacement characters and must not be written.
    pub read_only: bool,
    /// Fingerprint of the bytes on disk, `None` if the file does not exist yet.
    pub stamp: Option<u64>,
    /// Taken before reading, so that a later change is always noticed.
    pub seen: Seen,
}

/// Why a file was not written.
#[derive(Debug)]
pub enum SaveError {
    /// Another program changed the file since it was read.
    Changed,
    Io(io::Error),
}

impl From<io::Error> for SaveError {
    fn from(error: io::Error) -> Self {
        SaveError::Io(error)
    }
}

/// Tells versions of a file apart; not stable between versions of this program.
fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    hasher.finish()
}

/// Looks at a file without reading it.
pub fn look(path: &Path) -> Seen {
    let metadata = fs::metadata(path).ok()?;
    Some(Look {
        size: metadata.len(),
        changed: metadata.modified().ok()?,
        id: id(&metadata),
    })
}

/// The new name of a file that is gone, if it was only renamed within its folder. `seen` and
/// `stamp` are what was known about it. Reads the folder, and a file only if it is the only one
/// that fits.
pub fn find_renamed(path: &Path, seen: Look, stamp: u64) -> Option<PathBuf> {
    let same = |found: Look| found == seen && found.id == seen.id;
    let mut fitting = fs::read_dir(path.parent()?)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && look(path).is_some_and(same));
    let found = fitting.next()?;
    let only = fitting.next().is_none();
    (only && read_stamp(&found).ok()? == Some(stamp) && !path.exists()).then_some(found)
}

/// Gives a file another name in its folder. Never replaces another file.
pub fn rename(from: &Path, to: &Path) -> Result<(), String> {
    // A change of upper and lower case finds the file itself on some systems.
    let itself = || fs::canonicalize(from).ok() == fs::canonicalize(to).ok();
    if fs::symlink_metadata(to).is_ok() && !itself() {
        return Err("There is already a file with that name".to_owned());
    }
    fs::rename(from, to).map_err(|error| format!("Not renamed: {error}"))
}

/// The fingerprint of the file's current content, `None` if it does not exist.
pub fn read_stamp(path: &Path) -> io::Result<Option<u64>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(fingerprint(&bytes))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// A file that does not exist loads as empty, so that it can be created.
pub fn load(path: &Path) -> Result<Loaded, String> {
    let seen = look(path);
    let (bytes, stamp) = match fs::read(path) {
        Ok(bytes) => {
            let stamp = Some(fingerprint(&bytes));
            (bytes, stamp)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => (Vec::new(), None),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let (mut text, read_only) = match String::from_utf8(bytes) {
        Ok(text) => (text, false),
        Err(error) => (String::from_utf8_lossy(error.as_bytes()).into_owned(), true),
    };
    let bom = text.starts_with(BOM);
    if bom {
        text.drain(..BOM.len());
    }
    Ok(Loaded {
        text,
        bom,
        read_only,
        stamp,
        seen,
    })
}

/// An image as a Markdown text that shows it; the text cannot be changed.
pub fn load_image(path: &Path) -> Result<Loaded, String> {
    let seen = look(path);
    let stamp = read_stamp(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Nothing in the name may look like Markdown.
    let address: String = name
        .bytes()
        .map(|byte| match byte {
            b'.' | b'-' | b'_' => char::from(byte).to_string(),
            _ if byte.is_ascii_alphanumeric() => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect();
    Ok(Loaded {
        text: format!("![]({address})\n"),
        read_only: true,
        stamp,
        seen,
        ..Loaded::default()
    })
}

/// A name next to `path` that does not exist yet.
fn temporary(path: &Path) -> io::Result<(PathBuf, File)> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    for attempt in 0..100 {
        let candidate =
            path.with_file_name(format!(".{name}.{}.{attempt}.tmp", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        match options.open(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Writes a complete new file and then puts it in place, so that the old content survives
/// any failure. `expected` is the stamp of the version that was edited; with `force` the
/// file is written even if it changed. Returns the new stamp.
pub fn save(
    path: &Path,
    text: &str,
    bom: bool,
    expected: Option<u64>,
    force: bool,
) -> Result<u64, SaveError> {
    if !force && read_stamp(path)? != expected {
        return Err(SaveError::Changed);
    }
    // Replace the file a symbolic link points to, not the link.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut bytes = Vec::with_capacity(text.len() + BOM.len());
    if bom {
        bytes.extend_from_slice(BOM.as_bytes());
    }
    bytes.extend_from_slice(text.as_bytes());

    let (temporary, mut file) = temporary(&target)?;
    let written = (|| {
        // Permissions first: the content must never be readable by more users than before.
        if let Ok(metadata) = fs::metadata(&target) {
            if metadata.permissions().readonly() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "the file is write-protected",
                ));
            }
            file.set_permissions(metadata.permissions())?;
        }
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, &target)
    })();
    if let Err(error) = written {
        let _ = fs::remove_file(&temporary);
        return Err(error.into());
    }
    // Make the rename itself durable; not possible on Windows.
    #[cfg(unix)]
    if let Some(folder) = target.parent()
        && let Ok(folder) = File::open(folder)
    {
        let _ = folder.sync_all();
    }
    Ok(fingerprint(&bytes))
}

/// Whether a file starts like something other than a text, such as an image or a program: those
/// contain zero bytes. False if it cannot be read, which opening it reports better.
pub fn is_binary(path: &Path) -> bool {
    let mut head = Vec::new();
    let read = File::open(path).and_then(|file| file.take(4096).read_to_end(&mut head));
    read.is_ok() && head.contains(&0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("ferrumd-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp folder");
        path
    }

    #[test]
    fn bytes_survive_load_and_save() {
        let folder = folder("bytes");
        let path = folder.join("a.md");
        let original = "\u{feff}a \r\nb\n\tc  ".as_bytes();
        fs::write(&path, original).expect("write");
        let loaded = load(&path).expect("load");
        assert!(loaded.bom && !loaded.read_only);
        save(&path, &loaded.text, loaded.bom, loaded.stamp, false).expect("save");
        assert_eq!(fs::read(&path).expect("read"), original);
        // No temporary file is left behind.
        assert_eq!(fs::read_dir(&folder).expect("list").count(), 1);
    }

    #[test]
    fn foreign_changes_are_not_overwritten_silently() {
        let folder = folder("changed");
        let path = folder.join("a.md");
        let loaded = load(&path).expect("new file");
        assert_eq!(loaded.stamp, None);
        let stamp = save(&path, "mine", false, None, false).expect("create");
        fs::write(&path, "theirs").expect("write");
        let refused = save(&path, "mine again", false, Some(stamp), false);
        assert!(matches!(refused, Err(SaveError::Changed)));
        assert_eq!(fs::read_to_string(&path).expect("read"), "theirs");
        save(&path, "mine again", false, Some(stamp), true).expect("forced");
        assert_eq!(fs::read_to_string(&path).expect("read"), "mine again");
    }

    #[test]
    fn invalid_utf8_is_read_only() {
        let path = folder("latin1").join("a.md");
        fs::write(&path, b"gr\xfcn").expect("write");
        assert!(load(&path).expect("load").read_only);
    }

    #[test]
    fn a_renamed_file_is_told_from_a_copy() {
        let folder = folder("renamed");
        let (old, new) = (folder.join("old.md"), folder.join("new.md"));
        fs::write(&old, "text").expect("write");
        let loaded = load(&old).expect("load");
        let find = || {
            find_renamed(
                &old,
                loaded.seen.expect("seen"),
                loaded.stamp.expect("stamp"),
            )
        };
        // Files made at the same moment cannot be told apart on Windows.
        std::thread::sleep(std::time::Duration::from_millis(50));
        fs::copy(&old, folder.join("copy.md")).expect("copy");
        rename(&old, &new).expect("rename");
        assert_eq!(find(), Some(new.clone()));
        // Changed since, or only the copy is left.
        fs::write(&new, "other").expect("write");
        assert_eq!(find(), None);
        fs::remove_file(&new).expect("remove");
        assert_eq!(find(), None);
    }

    #[test]
    fn renaming_replaces_no_file() {
        let folder = folder("rename");
        let (a, b) = (folder.join("a.md"), folder.join("b.md"));
        fs::write(&a, "a").expect("write");
        fs::write(&b, "b").expect("write");
        assert!(rename(&a, &b).is_err());
        assert_eq!(fs::read_to_string(&b).expect("read"), "b");
        rename(&a, &folder.join("A.md")).expect("change of case");
        let names = fs::read_dir(&folder).expect("list").flatten();
        let mut names: Vec<_> = names.map(|e| e.file_name()).collect();
        names.sort();
        assert_eq!(names, ["A.md", "b.md"]);
    }

    #[cfg(unix)]
    #[test]
    fn links_and_permissions_stay() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let folder = folder("links");
        let (real, link) = (folder.join("real.md"), folder.join("link.md"));
        fs::write(&real, "old").expect("write");
        fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).expect("mode");
        symlink(&real, &link).expect("link");
        let loaded = load(&link).expect("load");
        save(&link, "new", false, loaded.stamp, false).expect("save");
        assert!(fs::symlink_metadata(&link).expect("meta").is_symlink());
        assert_eq!(fs::read_to_string(&real).expect("read"), "new");
        let mode = fs::metadata(&real).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
