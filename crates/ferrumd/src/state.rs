//! What is remembered between runs: open and recently opened files and the window settings.
//!
//! The file holds one `key value` line per entry. Unknown and damaged lines are ignored.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::theme::Theme;

/// Files that are remembered.
pub const RECENT_LIMIT: usize = 30;

/// Where the window was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Width and height without the frame: in pixels if there is a position, otherwise in points,
    /// which is how systems without positions count.
    pub size: (f64, f64),
    /// The left upper corner on the desktop. Wayland tells no program where its window is.
    pub position: Option<(i32, i32)>,
    /// Size and position are then those from before.
    pub maximized: bool,
}

impl Frame {
    /// Reads `width height maximized` and perhaps `x y`.
    fn parse(value: &str) -> Option<Frame> {
        let mut words = value.split(' ');
        let mut side = || {
            let side: f64 = words.next()?.parse().ok()?;
            (100.0..=16384.0).contains(&side).then_some(side)
        };
        let size = (side()?, side()?);
        let maximized = words.next()?.parse().ok()?;
        let mut coordinate = || words.next()?.parse().ok();
        Some(Frame {
            size,
            position: coordinate().zip(coordinate()),
            maximized,
        })
    }

    /// The form that `parse` reads.
    fn serialize(&self) -> String {
        let (width, height) = self.size;
        let position = self.position.map(|(x, y)| format!(" {x} {y}"));
        let position = position.unwrap_or_default();
        format!("{width} {height} {}{position}", self.maximized)
    }
}

/// Settings are `None` until the user has changed them.
#[derive(Debug, Default, PartialEq)]
pub struct State {
    /// Newest first.
    pub recent: Vec<PathBuf>,
    /// The files that were open, in the order of their tabs, and the one that was shown.
    pub open: Vec<PathBuf>,
    pub shown: Option<PathBuf>,
    /// The folder of the sidebar.
    pub folder: Option<PathBuf>,
    /// Whether the user chose light or dark; without a choice the system decides.
    pub dark: Option<bool>,
    pub light_theme: Option<&'static Theme>,
    pub dark_theme: Option<&'static Theme>,
    pub sidebar: Option<bool>,
    pub sidebar_width: Option<f32>,
    /// Which lists the sidebar shows, and the share of the upper one.
    pub files: Option<bool>,
    pub outline: Option<bool>,
    /// Whether the file list leaves out everything but Markdown and plain text.
    pub documents: Option<bool>,
    pub lists: Option<f32>,
    /// Whether the formatted text shows every line break.
    pub line_breaks: Option<bool>,
    /// Whether source code is colored.
    pub colors: Option<bool>,
    /// Share of the source pane in split mode.
    pub split: Option<f32>,
    /// Text size of the formatted view.
    pub zoom: Option<f32>,
    /// Text size of the source.
    pub source_zoom: Option<f32>,
    pub window: Option<Frame>,
    /// Font family of source and code; without a choice that of the system.
    pub code_font: Option<String>,
}

/// Where the state is stored for this user.
pub fn default_path() -> Option<PathBuf> {
    let folder = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let base = if cfg!(windows) {
        PathBuf::from(folder("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(folder("HOME")?).join("Library/Application Support")
    } else {
        folder("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(folder("HOME")?).join(".local/state")))?
    };
    Some(base.join("ferrumd").join("state"))
}

impl State {
    /// Reads the content of the state file.
    pub fn parse(content: &str) -> State {
        let mut state = State::default();
        // Out of range values are treated like damage.
        let number = |v: &str, low: f32, high: f32| {
            let v: f32 = v.parse().ok()?;
            (low..=high).contains(&v).then_some(v)
        };
        for line in content.lines() {
            let Some((key, value)) = line.split_once(' ') else {
                continue;
            };
            match key {
                "recent" if state.recent.len() < RECENT_LIMIT => {
                    state.recent.push(PathBuf::from(value));
                }
                "open" => state.open.push(PathBuf::from(value)),
                "shown" => state.shown = Some(PathBuf::from(value)),
                "folder" => state.folder = Some(PathBuf::from(value)),
                "dark" => state.dark = value.parse().ok(),
                "light_theme" => state.light_theme = Theme::find(value).filter(|t| !t.dark),
                "dark_theme" => state.dark_theme = Theme::find(value).filter(|t| t.dark),
                "sidebar" => state.sidebar = value.parse().ok(),
                "sidebar_width" => state.sidebar_width = number(value, 140.0, 600.0),
                "files" => state.files = value.parse().ok(),
                "documents" => state.documents = value.parse().ok(),
                "line_breaks" => state.line_breaks = value.parse().ok(),
                "colors" => state.colors = value.parse().ok(),
                "outline" => state.outline = value.parse().ok(),
                "lists" => state.lists = number(value, 0.15, 0.85),
                "code_font" => state.code_font = Some(value.to_owned()),
                "source_zoom" => state.source_zoom = number(value, 0.5, 3.0),
                "window" => state.window = Frame::parse(value),
                "split" => state.split = number(value, 0.15, 0.85),
                "zoom" => state.zoom = number(value, 0.5, 3.0),
                _ => {}
            }
        }
        state
    }

    /// The content of the state file.
    fn serialize(&self) -> String {
        let mut out = String::new();
        let mut line = |key: &str, value: String| {
            out.push_str(key);
            out.push(' ');
            out.push_str(&value);
            out.push('\n');
        };
        let recent = self.recent.iter().map(|path| ("recent", path));
        let open = self.open.iter().map(|path| ("open", path));
        let shown = self.shown.iter().map(|path| ("shown", path));
        let folder = self.folder.iter().map(|path| ("folder", path));
        for (key, path) in recent.chain(open).chain(shown).chain(folder) {
            // A name that does not fit on a line is not remembered.
            if let Some(path) = path.to_str().filter(|p| !p.contains(['\n', '\r'])) {
                line(key, path.to_owned());
            }
        }
        if let Some(dark) = self.dark {
            line("dark", dark.to_string());
        }
        for (key, theme) in [
            ("light_theme", self.light_theme),
            ("dark_theme", self.dark_theme),
        ] {
            if let Some(theme) = theme {
                line(key, theme.name.to_owned());
            }
        }
        for (key, value) in [
            ("sidebar", self.sidebar),
            ("files", self.files),
            ("outline", self.outline),
            ("documents", self.documents),
            ("line_breaks", self.line_breaks),
            ("colors", self.colors),
        ] {
            if let Some(value) = value {
                line(key, value.to_string());
            }
        }
        if let Some(window) = &self.window {
            line("window", window.serialize());
        }
        if let Some(font) = &self.code_font {
            line("code_font", font.clone());
        }
        for (key, value) in [
            ("sidebar_width", self.sidebar_width),
            ("split", self.split),
            ("lists", self.lists),
            ("zoom", self.zoom),
            ("source_zoom", self.source_zoom),
        ] {
            if let Some(value) = value {
                line(key, value.to_string());
            }
        }
        out
    }

    /// An unreadable file counts as empty.
    pub fn load(path: &Path) -> State {
        fs::read_to_string(path).map_or_else(|_| State::default(), |c| State::parse(&c))
    }

    /// Replaces the state file as a whole, so that it is never half written.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temporary, self.serialize())?;
        fs::rename(&temporary, path)
    }

    /// Puts a file at the top of the recent ones.
    pub fn remember(&mut self, file: PathBuf) {
        self.recent.retain(|known| *known != file);
        self.recent.insert(0, file);
        self.recent.truncate(RECENT_LIMIT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_survives_saving_and_tolerates_damage() {
        let folder = std::env::temp_dir().join(format!("ferrumd-state-{}", std::process::id()));
        let path = folder.join("ferrumd/state");
        let mut state = State {
            dark: Some(true),
            light_theme: Theme::find("One Light"),
            dark_theme: Theme::find("Ayu Mirage"),
            split: Some(0.3),
            outline: Some(false),
            documents: Some(true),
            line_breaks: Some(true),
            colors: Some(false),
            open: vec!["/c.md".into(), "/a b.md".into()],
            shown: Some("/a b.md".into()),
            folder: Some("/some folder".into()),
            code_font: Some("DejaVu Sans Mono".to_owned()),
            ..State::default()
        };
        for name in ["/a b.md", "/c.md", "/a b.md"] {
            state.remember(name.into());
        }
        assert_eq!(
            state.recent,
            [PathBuf::from("/a b.md"), PathBuf::from("/c.md")]
        );
        let window = Frame {
            size: (1000.5, 800.0),
            position: None,
            maximized: true,
        };
        let placed = Frame {
            position: Some((-1200, 40)),
            ..window
        };
        for window in [window, placed] {
            state.window = Some(window);
            state.save(&path).expect("save");
            assert_eq!(State::load(&path), state);
        }
        for wrong in ["", "800", "800 600", "9 600 false", "NaN 600 false"] {
            assert_eq!(Frame::parse(wrong), None, "{wrong}");
        }
        let damaged = State::parse("zoom 99\nsplit x\nnonsense\nsidebar true");
        assert_eq!(damaged.sidebar, Some(true));
        // A file of an older version knows only light and dark.
        let old = State::parse("dark true\nlight_theme Dark\ndark_theme gone");
        assert_eq!(old.dark, Some(true));
        assert_eq!((old.light_theme, old.dark_theme), (None, None));
        assert_eq!((damaged.zoom, damaged.split), (None, None));
    }
}
