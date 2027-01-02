//! One open file: its text, its two presentations and what is known about the disk.

use std::fs;
use std::path::{Path, PathBuf};

use ferrumd_editor::Editor;

use crate::content;
use crate::file;
use crate::file::{Loaded, Seen};
use crate::keys;
use crate::languages;
use crate::sidebar::{is_image, is_markdown};
use crate::source_view::SourceView;
use crate::view::View;

/// What is shown of the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// The formatted text.
    View,
    /// The Markdown text.
    Source,
    /// Source on the left, the formatted view of it on the right.
    Split,
}

/// How the text of a file is read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Markdown,
    /// Shown as it is written, only as source.
    Text,
    /// Only to be looked at. Its text is the Markdown that shows it.
    Image,
}

impl Kind {
    /// By the name of the file.
    fn of(file: &Path) -> Kind {
        if is_markdown(file) {
            Kind::Markdown
        } else if is_image(file) {
            Kind::Image
        } else {
            Kind::Text
        }
    }
}

/// What another program did to the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Foreign {
    Changed,
    Removed,
}

impl Foreign {
    /// The text for the status line, with what the user can do.
    pub fn notice(self) -> &'static str {
        match self {
            Foreign::Changed => "⚠ Changed on disk: F5 loads it, Ctrl+S twice overwrites it",
            Foreign::Removed => "⚠ The file was deleted or moved: Ctrl+S twice writes it again",
        }
    }
}

/// What is known about the file on disk.
pub struct Disk {
    pub bom: bool,
    pub read_only: bool,
    /// Fingerprint of the content the text is based on.
    pub stamp: Option<u64>,
    /// Size and time of change when the file was last compared.
    pub seen: Seen,
}

/// An open file, or a new text that has none yet.
pub struct Tab {
    /// Tells tabs apart even when their positions change.
    pub id: u64,
    /// Where the text is saved; change it with `set_file`.
    pub file: Option<PathBuf>,
    /// Follows from the name of the file; a text without one is Markdown.
    pub kind: Kind,
    /// The identity of `file`, kept because finding it asks the disk.
    pub place: Option<PathBuf>,
    pub editor: Editor,
    pub source: SourceView,
    /// The formatted view, built from the editor's text at `view_revision`.
    pub view: View,
    pub view_revision: u64,
    /// View position when it was last entered from the source.
    pub view_mark: Option<(usize, f32)>,
    pub disk: Disk,
    /// The start screen rather than an empty new text.
    pub welcome: bool,
    /// The help of the program, which has no file and cannot be changed.
    pub help: bool,
    /// The file was open in the last run and is only read when the tab is shown.
    pub waiting: bool,
    /// When the tab was last used, as a number that grows; 0 if it was not used yet.
    pub used: u64,
    /// Another program changed or removed the file and this text does not reflect it.
    pub foreign: Option<Foreign>,
}

/// The path in a form in which two names of one file are equal. For a file that does not
/// exist that is only its absolute path.
pub fn identity(path: &Path) -> PathBuf {
    fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

impl Tab {
    /// `id` must not have been used before.
    pub fn new(id: u64, file: Option<PathBuf>, loaded: Loaded) -> Tab {
        let mut tab = Tab {
            id,
            file: None,
            kind: Kind::Markdown,
            place: None,
            editor: Editor::new(String::new()),
            source: SourceView::default(),
            view: View::new(content::build(String::new())),
            view_revision: 0,
            view_mark: None,
            disk: Disk {
                bom: false,
                read_only: false,
                stamp: None,
                seen: None,
            },
            welcome: false,
            help: false,
            waiting: false,
            used: 0,
            foreign: None,
        };
        if let Some(file) = file {
            tab.set_file(file);
        }
        tab.take(loaded);
        tab
    }

    /// A tab with the start screen.
    pub fn welcome(id: u64) -> Tab {
        let mut tab = Tab::new(id, None, crate::start_screen());
        tab.welcome = true;
        tab
    }

    /// A tab with the help of the program.
    pub fn help(id: u64) -> Tab {
        let version = env!("CARGO_PKG_VERSION");
        let text = keys::shown(include_str!("../assets/help.md"));
        let loaded = Loaded {
            text: format!("# FerruMD {version}\n\n{text}"),
            read_only: true,
            ..Loaded::default()
        };
        let mut tab = Tab::new(id, None, loaded);
        tab.help = true;
        tab
    }

    /// A tab for a file that is read when it is first shown. `place` is its identity.
    pub fn waiting(id: u64, place: PathBuf) -> Tab {
        let mut tab = Tab::new(id, None, Loaded::default());
        tab.view.set_folder(place.parent());
        tab.set_kind(&place);
        tab.file = Some(place.clone());
        tab.place = Some(place);
        tab.waiting = true;
        tab
    }

    /// Why the text cannot be changed, if it is read-only.
    pub fn read_only_reason(&self) -> &'static str {
        if self.help {
            "The help cannot be changed"
        } else if self.kind == Kind::Image {
            "Images can only be looked at"
        } else if self.waiting {
            "The file could not be read"
        } else {
            "Not valid UTF-8: read-only"
        }
    }

    /// What the user should know about a text that cannot be changed, if it is no surprise.
    pub fn warning(&self) -> Option<&'static str> {
        let expected = self.help || self.kind == Kind::Image;
        (self.disk.read_only && !expected).then(|| self.read_only_reason())
    }

    /// Names the file the text belongs to. Call it again once a new file exists.
    pub fn set_file(&mut self, file: PathBuf) {
        self.view.set_folder(file.parent());
        self.set_kind(&file);
        self.place = Some(identity(&file));
        self.file = Some(file);
    }

    /// Reads the text in the way that fits the name of the file from now on.
    fn set_kind(&mut self, file: &Path) {
        let kind = Kind::of(file);
        if kind == Kind::Text {
            self.source.set_language(languages::of_file(file));
        }
        if kind == self.kind {
            return;
        }
        self.kind = kind;
        self.view.wide = kind == Kind::Image;
        self.source.plain = kind == Kind::Text;
        self.source.reset();
        if kind == Kind::Text {
            self.view.set_document(content::build(String::new()));
        }
        // No text has this revision, so that the view is built when it is needed.
        self.view_revision = u64::MAX;
        self.view_mark = None;
    }

    /// Replaces the text with `loaded`, discarding the undo history.
    pub fn take(&mut self, loaded: Loaded) {
        self.disk = Disk {
            bom: loaded.bom,
            read_only: loaded.read_only,
            stamp: loaded.stamp,
            seen: loaded.seen,
        };
        if self.kind != Kind::Text {
            self.view.set_document(content::build(loaded.text.clone()));
        }
        self.editor = Editor::new(loaded.text);
        self.view_revision = 0;
        self.view_mark = None;
        self.foreign = None;
        self.waiting = false;
        self.source.reset();
    }

    /// Notes that the text was written to the file.
    pub fn saved(&mut self, stamp: u64) {
        self.disk.stamp = Some(stamp);
        self.disk.seen = self.file.as_deref().and_then(file::look);
        self.foreign = None;
        self.editor.mark_saved();
    }

    /// Whether the view shows an older text than the editor has. That of a plain text stays empty.
    pub fn view_is_stale(&self) -> bool {
        self.kind != Kind::Text && self.view_revision != self.editor.revision()
    }

    /// Formats the text again if it changed.
    pub fn refresh_view(&mut self) {
        if self.view_is_stale() {
            self.view.update(self.editor.text());
            self.view_revision = self.editor.revision();
            if self.view.is_writing() {
                let (anchor, cursor) = (self.editor.anchor(), self.editor.cursor());
                self.view.write_at(anchor, cursor, true);
            }
        }
    }

    /// The name for the tab and the window title.
    pub fn name(&self) -> String {
        self.file
            .as_ref()
            .and_then(|path| path.file_name())
            .map_or_else(
                || match self {
                    _ if self.help => "Help".to_owned(),
                    _ if self.welcome => "Welcome".to_owned(),
                    _ => "untitled".to_owned(),
                },
                |n| n.to_string_lossy().into_owned(),
            )
    }

    /// The start screen, which gives way to the first file that is opened.
    pub fn is_placeholder(&self) -> bool {
        self.file.is_none() && !self.editor.is_modified()
    }

    /// Frees the layout while another tab is shown.
    pub fn release(&mut self) {
        self.view.release();
        self.source.restyle();
    }
}
