//! What a clicked link may do. Documents are untrusted: only web and mail addresses leave the
//! viewer, and of local files only text documents are opened, inside the viewer.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::sidebar::is_text;

/// Where a link leads.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// A place in the current document.
    Anchor(String),
    /// Handed to the desktop (browser, mail program).
    External(String),
    /// A text file, opened in a tab.
    Document {
        path: PathBuf,
        anchor: Option<String>,
    },
    /// Anything that could start a program or contact a server unasked.
    Refused,
}

/// Resolves `%20` and the like; what is no valid escape stays as it is.
pub fn percent_decode(text: &str) -> String {
    String::from_utf8_lossy(&percent_bytes(text)).into_owned()
}

/// Like `percent_decode`, for names of files that need not be UTF-8.
pub fn percent_bytes(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let escaped = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(value) => {
                bytes.push(value);
                rest = &tail[2..];
            }
            None => {
                bytes.push(byte);
                rest = tail;
            }
        }
    }
    bytes
}

/// `current` is the file the link is in.
pub fn classify(link: &str, current: Option<&Path>) -> Target {
    if let Some(anchor) = link.strip_prefix('#') {
        return Target::Anchor(percent_decode(anchor));
    }
    let lower = link.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
    {
        return if link.chars().any(char::is_control) {
            Target::Refused
        } else {
            Target::External(link.to_owned())
        };
    }
    let (path, anchor) = match link.split_once('#') {
        Some((path, anchor)) => (path, Some(percent_decode(anchor))),
        None => (link, None),
    };
    let path = percent_decode(path);
    // Other schemes, and network paths that would contact a server just by being opened.
    if path.contains(':') || path.replace('\\', "/").starts_with("//") {
        return Target::Refused;
    }
    let text_document = is_text(Path::new(&path));
    match current.and_then(Path::parent) {
        Some(folder) if text_document => Target::Document {
            path: folder.join(path),
            anchor,
        },
        _ => Target::Refused,
    }
}

/// Opens a web or mail address with the desktop's default program, without a shell.
pub fn open_external(address: &str) -> std::io::Result<()> {
    let mut command = if cfg!(target_os = "windows") {
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    let mut child = command.arg(address).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Shows a file or folder in the file manager; `path` without the prefix of canonical paths.
pub fn show_in_folder(path: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("explorer");
        // The Explorer wants the quotes behind the comma; no name contains one.
        command.raw_arg(format!("/select,\"{path}\""));
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = Command::new("open");
        command.arg("-R").arg(path);
        command
    };
    // There is no common way to select the file as well.
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut command = {
        let mut command = Command::new("xdg-open");
        command.arg(Path::new(path).parent().unwrap_or(Path::new("/")));
        command
    };
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_harmless_targets_are_followed() {
        let here = Some(Path::new("/docs/a.md"));
        assert_eq!(classify("#x%20y", here), Target::Anchor("x y".to_owned()));
        assert_eq!(
            classify("HTTPS://e.de/?q=1&r=2", here),
            Target::External("HTTPS://e.de/?q=1&r=2".to_owned())
        );
        assert_eq!(
            classify("sub/b%20c.MD#top", here),
            Target::Document {
                path: PathBuf::from("/docs/sub/b c.MD"),
                anchor: Some("top".to_owned()),
            }
        );
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "run.sh",
            "app.desktop",
            "//server/share/a.md",
            "\\\\server\\share\\a.md",
            "%5C%5Cserver%5Ca.md",
        ] {
            assert_eq!(classify(bad, here), Target::Refused, "{bad}");
        }
    }
}
