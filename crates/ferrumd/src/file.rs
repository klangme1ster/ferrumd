//! Loading and saving. The rule: never lose or silently change what is on disk.

use std::fs::{self, File, OpenOptions};
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The byte order mark some Windows programs put at the start of a file.
const BOM: &str = "\u{feff}";

/// Size and time of change of a file, `None` if there is none. Comparing it costs next to
/// nothing, unlike comparing the content.
pub type Seen = Option<(u64, SystemTime)>;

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
    Some((metadata.len(), metadata.modified().ok()?))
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
