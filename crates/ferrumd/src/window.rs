//! The window: input, layout and presentation.
//!
//! [`App`] holds the whole state of the program. Input changes it, `render` draws it, and
//! nothing is drawn unless something happened. Without input the program wakes up only to look
//! whether the shown file or the file tree changed, so that it uses next to no CPU.
//!
//! The submodules extend `App` by one topic each: menus, dialogs, finding, and keeping up with
//! the disk.

mod context;
mod dialog;
mod finding;
mod menu;
mod safety;
#[cfg(test)]
mod tests;
mod writing;

use std::cmp::Reverse;
use std::error::Error;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cosmic_text::{Family, FontSystem, SwashCache};
use ferrumd_editor::Editor;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize, Size};
use winit::error::EventLoopError;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
#[cfg(target_os = "linux")]
use winit::event_loop::EventLoopProxy;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Theme as SystemTheme, Window, WindowAttributes, WindowId};

use crate::canvas::{Canvas, Rect};
use crate::chrome::{self, Action, Hits, Labels, Pen};
use crate::compose::Format;
#[cfg(target_os = "linux")]
use crate::drops::Drops;
use crate::file::{self, Loaded, SaveError};
use crate::icon;
use crate::images;
use crate::keys::{self, Held};
use crate::languages;
use crate::links::{self, Target};
use crate::recovery::Recovery;
use crate::report::{self, Log, Work};
use crate::sidebar::{Listed, Panel, Sidebar, is_image};
use crate::state::{self, Frame, State};
use crate::tab::{Kind, Mode, Tab, identity};
use crate::theme::{DARK, LIGHT, Theme};
use crate::{Args, DEFAULT_SIZE, load};

use self::context::Tip;
use self::dialog::{Dialog, Purpose};
use self::finding::FindBar;
pub use self::finding::Toggle;
use self::menu::{MENUS, OnTarget};

/// Longest time between the two clicks of a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Pointer movement that turns a click into a drag.
const DRAG_DISTANCE: f64 = 4.0;
/// Texts up to this size are formatted again with every change in split mode.
const LIVE_PREVIEW_LIMIT: usize = 2_000_000;
/// Longer texts are formatted again after this pause.
const PREVIEW_PAUSE: Duration = Duration::from_millis(250);

/// What holding the left button does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    None,
    Scrollbar(Pane),
    /// Pressed on the formatted text; still a click if it does not move.
    Pressed(f64, f64),
    Selecting(Pane),
    /// The line between the two panes of the split view.
    Divider,
    /// The right edge of the sidebar.
    SidebarEdge,
    /// The line between the two lists of the sidebar.
    ListEdge,
    /// In a text field whose text begins at this x.
    Field(Input, f32),
    /// The shown tab, pressed at this place, and whether it was moved from there.
    Tab(f64, f64, bool),
}

/// Pixels that one step of the wheel scrolls at normal text size.
const WHEEL_LINE: f32 = 56.0;

/// An action that loses or overwrites something and needs to be asked for twice.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Confirm {
    Quit,
    Close,
    Reload,
    Overwrite,
}

/// Where the parts of the window are.
struct Layout {
    sidebar: Option<Rect>,
    bar: Rect,
    source: Option<Rect>,
    divider: Option<Rect>,
    view: Option<Rect>,
    status: Rect,
    find: Rect,
}

/// The note of the last crash, beside the settings.
const CRASH: &str = "crash";

/// Everything the menus and shortcuts can do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    New,
    OpenFile,
    OpenFolder,
    OpenRecent,
    Save,
    SaveAs,
    Reload,
    CloseTab,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    /// Copies the selected text as it is shown, without Markdown markers.
    CopyPlain,
    Format(Format),
    SelectAll,
    Find,
    Replace,
    FindNext,
    FindPrevious,
    FindInFolder,
    /// By a part of its name.
    FindFile,
    Preview,
    Split,
    Source,
    /// Shows every line break of a paragraph, or only those Markdown means to be.
    LineBreaks,
    SyntaxColors,
    Sidebar,
    Files,
    Outline,
    /// Leaves code and images out of the file list, or shows them again.
    Documents,
    /// Switches between the light and the dark theme.
    Theme,
    UseTheme(&'static Theme),
    ZoomIn,
    ZoomOut,
    ZoomReset,
    /// Asks for the font of source and code.
    CodeFont,
    Help,
    /// An entry of a context menu.
    Target(OnTarget),
    /// Opens a text with measurements, for users who help to improve the program.
    Report,
}

/// A one-line text field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Dialog,
    Find,
    Replace,
    /// Above the file tree.
    Names,
}

/// The two presentations of a text, which split mode shows side by side.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pane {
    Source,
    View,
}

/// Puts `theme` in the place of the light or the dark one of `themes`.
fn pair(theme: &'static Theme, mut themes: [&'static Theme; 2]) -> [&'static Theme; 2] {
    themes[usize::from(theme.dark)] = theme;
    themes
}

/// The window and the memory that is shown in it.
struct Screen {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

/// Where a link was followed: the tab, its file in case the tab is closed, and the position.
struct Place {
    tab: u64,
    file: Option<PathBuf>,
    /// From `View::place_marker`.
    position: (usize, f32),
}

/// The program: all open files, the parts of the window and what the user is doing.
pub struct App {
    started: Instant,
    args: Args,
    /// Never empty.
    tabs: Vec<Tab>,
    /// Position of the shown tab.
    active: usize,
    /// Identifies the next tab; numbers are never used twice.
    next_id: u64,
    mode: Mode,
    /// The pane that was clicked last; matters in split mode.
    focus: Pane,
    sidebar: Sidebar,
    menu: Option<menu::Open>,
    /// What the last context menu was opened for.
    target: Option<menu::Target>,
    /// The path that appears when the pointer rests on a name.
    tip: Option<Tip>,
    dialog: Option<Dialog>,
    finder: FindBar,
    /// Set when the program should end.
    exit: bool,
    /// Recently used files and the settings, and where they are kept between runs. Nothing
    /// is stored without a path, as in tests and for screenshots.
    memory: State,
    memory_path: Option<PathBuf>,
    /// Whether the open files and the folder are remembered for the next start. Not if the command
    /// line named what to open: that must not replace what the user had open before.
    session: bool,
    /// Copies of unsaved texts; not kept in tests and for screenshots.
    recovery: Option<Recovery>,
    /// When the unsaved texts are copied next.
    copy_due: Option<Instant>,
    /// When to look at the shown file and at the file tree again.
    watch_due: Instant,
    tree_due: Instant,
    /// Whether the dark one of `themes` is shown.
    dark: bool,
    /// The light and the dark theme between which `toggle_theme` switches.
    themes: [&'static Theme; 2],
    /// What can be clicked in the last frame.
    hits: Hits,
    /// Shaped texts of the frame around the document.
    labels: Labels,
    /// Shown in the status line until the next input.
    message: Option<String>,
    /// What the user was just asked to confirm; any other input withdraws it.
    confirm: Option<Confirm>,
    fonts: FontSystem,
    swash: SwashCache,
    /// Missing until the window exists, and in tests.
    screen: Option<Screen>,
    modifiers: ModifiersState,
    /// The last number given to `Tab::used`.
    uses: u64,
    /// While Ctrl is held after Ctrl+Tab: the ids of the tabs, last used first, and the place of
    /// the shown one.
    cycle: Option<(Vec<u64>, usize)>,
    log: Log,
    /// Wakes the event loop from another thread, until `drops` has it.
    #[cfg(target_os = "linux")]
    wake: Option<EventLoopProxy<()>>,
    #[cfg(target_os = "linux")]
    drops: Option<Drops>,
    /// Text size of the formatted view and of the source; the frame around them keeps its size.
    zoom: f32,
    source_zoom: f32,
    /// The family the system's monospaced text is shown in, while the user chose none.
    system_font: String,
    /// Scroll position of the tab bar.
    strip: chrome::TabStrip,
    /// Logical width of the sidebar.
    sidebar_width: f32,
    /// Share of the source pane in split mode.
    split: f32,
    /// Size and scale factor of the window, or of the image without a window.
    size: (u32, u32),
    scale_factor: f32,
    pointer: (f64, f64),
    drag: Drag,
    /// Time and place, to recognize a double click.
    last_click: Option<(Instant, f64, f64)>,
    cursor: CursorIcon,
    /// The title the window has now.
    title: String,
    /// Opened on the first use and kept, because on X11 the copying program serves the text.
    clipboard: Option<arboard::Clipboard>,
    /// Where to return to with Alt+Left, newest last.
    history: Vec<Place>,
    /// When a long text is formatted again in split mode.
    preview_due: Option<Instant>,
    /// Where the input method shows its candidates.
    ime_area: Option<(f32, f32, f32)>,
    /// Why the program has to end.
    error: Option<Box<dyn Error>>,
}

/// Opens the window and runs until the user ends the program. The fonts are loaded in another
/// thread meanwhile.
pub fn run(
    started: Instant,
    args: Args,
    loaded: Loaded,
    fonts: JoinHandle<FontSystem>,
) -> Result<(), Box<dyn Error>> {
    let events = event_loop()?;
    events.set_control_flow(ControlFlow::Wait);
    let proxy = events.create_proxy();
    images::on_ready(move || {
        let _ = proxy.send_event(());
    });
    let fonts = fonts.join().map_err(|_| "loading the fonts failed")?;
    // Measurements must not depend on, or change, what the user did before.
    let memory = state::default_path().filter(|_| !args.timing);
    if let Some(path) = &memory {
        languages::set_folder(path.with_file_name("languages"));
    }
    let mut app = App::new(started, args, loaded, fonts);
    app.log.step("fonts and first file loaded");
    #[cfg(target_os = "linux")]
    {
        app.wake = Some(events.create_proxy());
    }
    if let Some(path) = memory {
        let copies = path.with_file_name("recovery");
        report::note_crashes(path.with_file_name(CRASH));
        app.restore_memory(path);
        app.reopen();
        app.recover(copies);
    }
    let ran = events.run_app(&mut app);
    // Unsaved texts are only dropped when the user ended the program.
    if ran.is_err() || app.error.is_some() {
        app.write_copies();
    } else if let Some(recovery) = &mut app.recovery {
        recovery.discard();
    }
    app.store_memory();
    ran?;
    app.error.map_or(Ok(()), Err)
}

/// The folder of the sidebar when none is given: the current one, or the user's own for a program
/// started from the Finder of a Mac, where the current folder is the root of the disk.
fn start_folder() -> PathBuf {
    let at_root = || std::env::current_dir().is_ok_and(|folder| folder.parent().is_none());
    let home = std::env::var_os("HOME").filter(|_| keys::MAC && at_root());
    home.map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// The event loop. On a Mac without the ready-made menu, whose entry to quit would end the
/// program without asking about unsaved texts.
fn event_loop() -> Result<EventLoop<()>, EventLoopError> {
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "macos")]
    winit::platform::macos::EventLoopBuilderExtMacOS::with_default_menu(&mut builder, false);
    builder.build()
}

/// Cmd+H and Cmd+M, which a Mac leaves to the menu of the program; true if it was one of them.
#[cfg(target_os = "macos")]
fn system_key(events: &ActiveEventLoop, screen: Option<&Screen>, key: &Key) -> bool {
    use winit::platform::macos::ActiveEventLoopExtMacOS;
    match key.as_ref() {
        Key::Character("h") => events.hide_application(),
        Key::Character("m") => {
            if let Some(screen) = screen {
                screen.window.set_minimized(true);
            }
        }
        _ => return false,
    }
    true
}

impl App {
    /// `loaded` is the content of the first file, or the start screen.
    pub fn new(started: Instant, args: Args, loaded: Loaded, fonts: FontSystem) -> App {
        let first = args.files.first().cloned();
        let system_font = fonts.db().family_name(&Family::Monospace).to_owned();
        let is_new = first.is_some() && loaded.stamp.is_none();
        let mode = if args.split {
            Mode::Split
        } else if args.edit || is_new {
            Mode::Source
        } else {
            Mode::View
        };
        let mut sidebar = Sidebar::default();
        sidebar.visible = args.sidebar || args.folder.is_some();
        let folder = args.folder.clone().or_else(|| {
            let parent = first.as_deref().and_then(|file| file.parent());
            parent.filter(|p| !p.as_os_str().is_empty()).map(Into::into)
        });
        sidebar.set_root(identity(&folder.unwrap_or_else(start_folder)));
        let others: Vec<PathBuf> = args.files.iter().skip(1).cloned().collect();
        let mut app = App {
            started,
            tabs: vec![Tab::new(0, first, loaded)],
            active: 0,
            next_id: 1,
            mode,
            focus: Pane::Source,
            sidebar,
            menu: None,
            target: None,
            tip: None,
            dialog: None,
            finder: FindBar::default(),
            exit: false,
            memory: State::default(),
            memory_path: None,
            session: args.files.is_empty() && args.folder.is_none(),
            recovery: None,
            copy_due: None,
            watch_due: Instant::now(),
            tree_due: Instant::now(),
            dark: args.theme.map_or(args.dark, |theme| theme.dark),
            themes: args
                .theme
                .map_or([&LIGHT, &DARK], |theme| pair(theme, [&LIGHT, &DARK])),
            hits: Hits::default(),
            labels: Labels::default(),
            message: None,
            confirm: None,
            args,
            fonts,
            swash: SwashCache::new(),
            screen: None,
            modifiers: ModifiersState::empty(),
            uses: 0,
            cycle: None,
            log: Log::new(started),
            #[cfg(target_os = "linux")]
            wake: None,
            #[cfg(target_os = "linux")]
            drops: None,
            zoom: 1.0,
            source_zoom: 1.0,
            system_font,
            strip: chrome::TabStrip::default(),
            sidebar_width: chrome::SIDEBAR_WIDTH,
            split: 0.5,
            size: DEFAULT_SIZE,
            scale_factor: 1.0,
            pointer: (0.0, 0.0),
            drag: Drag::None,
            last_click: None,
            cursor: CursorIcon::Default,
            title: String::new(),
            clipboard: None,
            history: Vec::new(),
            preview_due: None,
            ime_area: None,
            error: None,
        };
        app.size = app.args.size.unwrap_or(DEFAULT_SIZE);
        app.tabs[0].welcome = app.tabs[0].file.is_none();
        for file in others {
            app.add_argument(file);
        }
        app.activate(0);
        app.message = if is_new {
            Some("New file".to_owned())
        } else if let Some(warning) = app.tab().warning() {
            Some(warning.to_owned())
        } else {
            app.message.take()
        };
        app
    }

    /// Another file named on the command line; like the first one it may be a new file.
    fn add_argument(&mut self, file: PathBuf) {
        if self.tab_of(&file).is_some() {
            return;
        }
        match load(Some(&file)) {
            Ok(loaded) => {
                self.tabs.push(Tab::new(self.next_id, Some(file), loaded));
                self.next_id += 1;
            }
            Err(message) => self.say(message),
        }
    }

    /// Takes over what an earlier run stored; options on the command line go first.
    fn restore_memory(&mut self, path: PathBuf) {
        let memory = State::load(&path);
        self.memory_path = Some(path);
        for theme in [memory.light_theme, memory.dark_theme] {
            self.themes = theme.map_or(self.themes, |theme| pair(theme, self.themes));
        }
        if let Some(theme) = self.args.theme {
            self.themes = pair(theme, self.themes);
        } else {
            self.dark |= memory.dark == Some(true);
        }
        if let Some(sidebar) = memory.sidebar {
            self.sidebar.visible |= sidebar;
        }
        self.sidebar_width = memory.sidebar_width.unwrap_or(self.sidebar_width);
        self.split = memory.split.unwrap_or(self.split);
        self.zoom = memory.zoom.unwrap_or(self.zoom);
        // Older versions had one size for both.
        self.source_zoom = memory.source_zoom.unwrap_or(self.zoom);
        if memory.files == Some(false) {
            self.sidebar.panel = Panel::Outline;
        }
        if memory.documents == Some(true) {
            self.sidebar.shown = Listed::Documents;
            self.sidebar.refresh();
        }
        self.sidebar.outline = memory.outline.unwrap_or(self.sidebar.outline);
        self.sidebar.share = memory.lists.unwrap_or(self.sidebar.share);
        self.memory = memory;
        let line_breaks = self.keeps_line_breaks();
        self.tab_mut().view.set_line_breaks(line_breaks);
        self.apply_colors();
        if self.memory.code_font.is_some() {
            self.apply_code_font();
        }
        self.apply_theme();
        for tab in self.tabs.iter().filter(|t| t.disk.stamp.is_some()) {
            if let Some(place) = &tab.place {
                self.memory.remember(place.clone());
            }
        }
    }

    /// Opens the files and the folder of the last run again, unless the command line names what to
    /// open. Only the shown file is read now, so that many files do not slow down the start.
    fn reopen(&mut self) {
        if !self.session {
            return;
        }
        let mut files = std::mem::take(&mut self.memory.open);
        files.retain(|file| file.is_file());
        let folder = self.memory.folder.clone().filter(|folder| folder.is_dir());
        if files.is_empty() {
            if let Some(folder) = folder {
                self.sidebar.set_root(folder);
            }
            return;
        }
        let shown = files
            .iter()
            .position(|file| Some(file) == self.memory.shown.as_ref())
            .unwrap_or(0);
        if let Some(folder) = folder.or_else(|| files[shown].parent().map(Into::into)) {
            self.sidebar.set_root(folder);
        }
        self.tabs.clear();
        for file in files {
            self.tabs.push(Tab::waiting(self.next_id, file));
            self.next_id += 1;
        }
        self.active = shown;
        self.activate(shown);
    }

    /// Reads the file of the shown tab if it still waits for that.
    fn read_waiting(&mut self) {
        let tab = &mut self.tabs[self.active];
        if !tab.waiting {
            return;
        }
        match load(tab.file.as_ref()) {
            Ok(loaded) => {
                let gone = loaded.stamp.is_none();
                tab.take(loaded);
                if gone {
                    self.say("That file does not exist any more");
                } else if let Some(warning) = self.tab().warning() {
                    self.say(warning);
                }
            }
            Err(message) => {
                // An empty text must not be saved over a file that could not be read.
                tab.disk.read_only = true;
                self.say(message);
            }
        }
    }

    /// Writes the settings, the open and the recent files.
    fn store_memory(&mut self) {
        let Some(path) = &self.memory_path else {
            return;
        };
        self.memory.sidebar = Some(self.sidebar.visible);
        self.memory.sidebar_width = Some(self.sidebar_width);
        self.memory.split = Some(self.split);
        self.memory.zoom = Some(self.zoom);
        self.memory.source_zoom = Some(self.source_zoom);
        self.memory.files = Some(self.sidebar.panel != Panel::Outline);
        self.memory.outline = Some(self.sidebar.outline);
        self.memory.lists = Some(self.sidebar.share);
        if self.session {
            let on_disk = |tab: &Tab| {
                let known = tab.waiting || tab.disk.stamp.is_some();
                tab.place.clone().filter(|_| known)
            };
            self.memory.open = self.tabs.iter().filter_map(on_disk).collect();
            self.memory.shown = on_disk(self.tab());
            self.memory.folder = Some(self.sidebar.root().to_path_buf());
        } else {
            // Another window may have changed them since this one started.
            let stored = State::load(path);
            self.memory.open = stored.open;
            self.memory.shown = stored.shown;
            self.memory.folder = stored.folder;
        }
        // Forgetting the history is no reason to disturb anyone.
        let _ = self.memory.save(path);
    }

    /// Notes a file that was opened or saved.
    fn remember(&mut self, file: &Path) {
        self.memory.remember(identity(file));
        self.store_memory();
    }

    /// The position of the tab that shows this file.
    fn tab_of(&self, file: &Path) -> Option<usize> {
        let wanted = identity(file);
        self.tabs
            .iter()
            .position(|t| t.place.as_ref() == Some(&wanted))
    }

    /// The shown tab.
    fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    /// The shown tab, to change it.
    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    /// The window title.
    fn current_title(&self) -> String {
        let tab = self.tab();
        let marker = if tab.editor.is_modified() { "• " } else { "" };
        match &tab.file {
            Some(_) => format!("{marker}{} – FerruMD", tab.name()),
            None => format!("{marker}FerruMD"),
        }
    }

    /// Physical pixels per logical pixel in the frame around the text.
    fn scale(&self) -> f32 {
        self.scale_factor
    }

    /// The text size of a pane.
    fn zoom_of(&self, pane: Pane) -> f32 {
        match pane {
            Pane::View => self.zoom,
            Pane::Source => self.source_zoom,
        }
    }

    /// Size of the window in physical pixels.
    fn window_size(&self) -> (f32, f32) {
        let (width, height) = self.size;
        (width as f32, height as f32)
    }

    /// Divides the window; the same function serves drawing and input.
    fn layout(&self) -> Layout {
        let ((width, height), s) = (self.window_size(), self.scale());
        let status_height = if self.mode() != Mode::View
            || self.is_writing()
            || self.message.is_some()
            || self.tab().foreign.is_some()
        {
            (chrome::STATUS_HEIGHT * s).round()
        } else {
            0.0
        };
        let side = if self.sidebar.visible {
            (self.sidebar_width * s).min(width * 0.5).round()
        } else {
            0.0
        };
        let bar_height = (chrome::BAR_HEIGHT * s).round();
        let find = Rect {
            x: side,
            y: bar_height,
            width: (width - side).max(0.0),
            height: self.finder.height(s),
        };
        let top = bar_height + find.height;
        let text = Rect {
            x: side,
            y: top,
            width: (width - side).max(0.0),
            height: (height - top - status_height).max(0.0),
        };
        let (source, divider, view) = match self.mode() {
            Mode::View => (None, None, Some(text)),
            Mode::Source => (Some(text), None, None),
            Mode::Split => {
                let line = s.round().max(1.0);
                let left = ((text.width - line) * self.split).floor().max(0.0);
                let source = Rect {
                    width: left,
                    ..text
                };
                let divider = Rect {
                    x: text.x + left,
                    width: line,
                    ..text
                };
                let view = Rect {
                    x: divider.x + line,
                    width: (text.width - left - line).max(0.0),
                    ..text
                };
                (Some(source), Some(divider), Some(view))
            }
        };
        Layout {
            sidebar: (side > 0.0).then_some(Rect {
                x: 0.0,
                y: 0.0,
                width: side,
                height: height - status_height,
            }),
            bar: Rect {
                x: side,
                y: 0.0,
                width: text.width,
                height: bar_height,
            },
            source,
            divider,
            view,
            status: Rect {
                x: 0.0,
                y: height - status_height,
                width,
                height: status_height,
            },
            find,
        }
    }

    /// Brings the layout of the shown panes up to date with the window and the text.
    fn sync(&mut self) {
        let (layout, scale) = (self.layout(), self.scale());
        let (view_scale, source_scale) = (scale * self.zoom, scale * self.source_zoom);
        let tab = &mut self.tabs[self.active];
        if let Some(area) = layout.view {
            tab.view.resize(area.width, area.height, view_scale);
        }
        if let Some(area) = layout.source {
            tab.source
                .sync(&mut tab.editor, area.width, area.height, source_scale);
        }
    }

    /// Formats the text again where the formatted text or its headings are on screen.
    /// Long texts wait for a pause in typing.
    fn refresh_preview(&mut self) {
        let shown = self.mode() == Mode::Split || self.sidebar.shows(Panel::Outline);
        let tab = &mut self.tabs[self.active];
        if !shown || !tab.view_is_stale() {
            self.preview_due = None;
            return;
        }
        if tab.editor.text().len() > LIVE_PREVIEW_LIMIT {
            match self.preview_due {
                Some(due) if Instant::now() >= due => {}
                Some(_) => return,
                None => {
                    self.preview_due = Some(Instant::now() + PREVIEW_PAUSE);
                    return;
                }
            }
        }
        tab.refresh_view();
        self.preview_due = None;
        if self.mode() == Mode::Split {
            self.follow_cursor();
        }
    }

    /// Split mode: shows the text around the cursor in the preview at the height it has in
    /// the source.
    fn follow_cursor(&mut self) {
        self.sync();
        let theme = self.tab().view.theme();
        let tab = &mut self.tabs[self.active];
        let caret = tab.source.caret(&mut self.fonts, &tab.editor, theme);
        let Some((_, y, _)) = caret else {
            return self.follow_scroll(Pane::Source);
        };
        let lead = tab.source.lead_of(y);
        let at = tab.editor.cursor();
        tab.view.follow_source(&mut self.fonts, at, lead);
    }

    /// Split mode: moves the other pane to where `scrolled` is.
    fn follow_scroll(&mut self, scrolled: Pane) {
        if self.mode() != Mode::Split {
            return;
        }
        let tab = &mut self.tabs[self.active];
        match scrolled {
            Pane::Source if tab.source.at_bottom() => tab.view.end(&mut self.fonts),
            Pane::Source => {
                let line = tab.source.top_line().min(tab.editor.line_count() - 1);
                let at = tab.editor.line_range(line).start;
                let lead = tab.source.top_lead();
                tab.view.follow_source(&mut self.fonts, at, lead);
            }
            Pane::View => {
                // A preview that lags behind the text must not point beyond its end.
                let at = tab.view.top_source().min(tab.editor.text().len());
                tab.source.show_line(tab.editor.line_of(at));
            }
        }
    }

    /// Gives a new window the size and the place of the last one.
    fn placed(&self, events: &ActiveEventLoop, attributes: WindowAttributes) -> WindowAttributes {
        let known = self.memory.window.filter(|_| self.args.size.is_none());
        let known = known.map(|frame| match self.args.at {
            Some(at) => Frame {
                position: Some(at),
                maximized: false,
                ..frame
            },
            None => frame,
        });
        let Some(frame) = known else {
            let (width, height) = self.args.size.unwrap_or(DEFAULT_SIZE);
            let attributes = match self.args.at {
                Some((x, y)) => attributes.with_position(PhysicalPosition::new(x, y)),
                None => attributes,
            };
            // Nearly every Mac has a screen with two pixels per point.
            return attributes.with_inner_size::<Size>(if keys::MAC {
                LogicalSize::new(width, height).into()
            } else {
                PhysicalSize::new(width, height).into()
            });
        };
        let (width, height) = frame.size;
        let attributes = attributes.with_maximized(frame.maximized);
        let Some((x, y)) = frame.position else {
            return attributes.with_inner_size(LogicalSize::new(width, height));
        };
        let attributes = attributes.with_inner_size(PhysicalSize::new(width, height));
        // The screen may be gone: the middle of the title has to be on one that is there.
        let (middle, top) = (f64::from(x) + width / 2.0, f64::from(y) + 10.0);
        let visible = events.available_monitors().any(|screen| {
            let (at, size) = (screen.position(), screen.size());
            let (left, upper) = (f64::from(at.x), f64::from(at.y));
            (left..left + f64::from(size.width)).contains(&middle)
                && (upper..upper + f64::from(size.height)).contains(&top)
        });
        if visible {
            attributes.with_position(PhysicalPosition::new(x, y))
        } else {
            attributes
        }
    }

    /// Notes size and place of the window for the next start.
    fn note_frame(&mut self) {
        // A wish of the command line is not what the user chose for the program.
        let chosen = self.args.size.is_none() && self.args.at.is_none();
        let Some(screen) = self.screen.as_ref().filter(|_| chosen) else {
            return;
        };
        let window = &screen.window;
        if window.is_minimized() == Some(true) {
            return;
        }
        let maximized = window.is_maximized();
        if maximized && let Some(before) = &mut self.memory.window {
            before.maximized = true;
            return;
        }
        let size = window.inner_size();
        let position = window.outer_position().ok().map(|at| (at.x, at.y));
        let size = if position.is_some() {
            (f64::from(size.width), f64::from(size.height))
        } else {
            size.to_logical::<f64>(window.scale_factor()).into()
        };
        self.memory.window = Some(Frame {
            size,
            position,
            maximized,
        });
    }

    /// Creates the window.
    fn open(&mut self, events: &ActiveEventLoop) -> Result<Screen, Box<dyn Error>> {
        self.title = self.current_title();
        let attributes = Window::default_attributes().with_title(self.title.clone());
        let attributes = self.placed(events, attributes);
        let window = Rc::new(events.create_window(icon::apply(attributes))?);
        let chosen = self.memory.dark.is_some() || self.args.theme.is_some();
        if !chosen && window.theme() == Some(SystemTheme::Dark) && !self.dark {
            self.toggle_theme();
        }
        window.set_ime_allowed(self.mode() != Mode::View || self.is_writing());
        #[cfg(target_os = "linux")]
        if let Some(wake) = self.wake.take() {
            self.drops = Drops::listen(&window, move || {
                let _ = wake.send_event(());
            });
        }
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window.clone())?;
        window.request_redraw();
        self.log.step("window open");
        Ok(Screen { window, surface })
    }

    /// The status line: a message, or notice and cursor position.
    fn status_text(&self) -> String {
        if let Some(message) = &self.message {
            return message.clone();
        }
        let notice = self.tab().foreign.map(|f| f.notice());
        if self.mode() == Mode::View && !self.is_writing() {
            return notice.unwrap_or_default().to_owned();
        }
        let editor = &self.tab().editor;
        let cursor = editor.cursor();
        let line = editor.line_of(cursor);
        let start = editor.line_range(line).start;
        let column = editor.text()[start..cursor.max(start)].chars().count();
        let modified = if editor.is_modified() {
            "  •  modified"
        } else {
            ""
        };
        let (mode, hint) = match self.mode() {
            Mode::View => ("Editing", "  •  Esc ends"),
            Mode::Split => ("Split", "  •  Ctrl+E view"),
            Mode::Source if self.tab().kind == Kind::Text => ("Text", ""),
            Mode::Source => ("Source", "  •  Ctrl+E view"),
        };
        let position = format!(
            "{mode}  •  line {}, column {}{modified}{hint}",
            line + 1,
            column + 1
        );
        match notice {
            Some(notice) => format!("{notice}  •  {position}"),
            None => position,
        }
    }

    /// Draws the whole window.
    pub fn render(&mut self, canvas: &mut Canvas) {
        self.refresh_preview();
        self.refresh_matches();
        self.sidebar.names.collect();
        self.sync();
        let (layout, scale) = (self.layout(), self.scale());
        let status = keys::shown(&self.status_text());
        let theme = self.tab().view.theme();
        if self.sidebar.shows(Panel::Outline) {
            let tab = &self.tabs[self.active];
            let key = Some((tab.id, tab.view_revision));
            if self.sidebar.headings_of != key {
                self.sidebar.headings = tab.view.headings();
                self.sidebar.headings_of = key;
            }
        }
        let (preview, current) = (self.view_has_focus(), self.current_match());
        let tip = self.tip_text();
        let mode = self.mode();
        let checked = self.checked();
        self.hits.clear();
        self.ime_area = None;
        let tab = &mut self.tabs[self.active];
        if let Some(area) = layout.view {
            let mut pane = canvas.pane(area);
            tab.view.draw(&mut self.fonts, &mut self.swash, &mut pane);
            self.ime_area = tab
                .view
                .caret(&mut self.fonts)
                .map(|(x, y, height)| (area.x + x, area.y + y, height));
        }
        if let Some(area) = layout.source {
            let mut pane = canvas.pane(area);
            pane.clear(theme.background);
            let (fonts, swash) = (&mut self.fonts, &mut self.swash);
            tab.source.draw(fonts, swash, &mut pane, theme, &tab.editor);
            self.ime_area = tab
                .source
                .caret(fonts, &tab.editor, theme)
                .map(|(x, y, height)| (area.x + x, area.y + y, height));
        }
        if let Some(area) = layout.divider {
            canvas.rect(area.x, area.y, area.width, area.height, theme.line);
        }
        let mut pen = Pen {
            fonts: &mut self.fonts,
            swash: &mut self.swash,
            labels: &mut self.labels,
            theme,
            scale,
        };
        chrome::tab_bar(
            canvas,
            &mut pen,
            &mut self.hits,
            layout.bar,
            &self.tabs,
            self.active,
            mode,
            // Without the sidebar the menu button lies over the tab bar.
            if layout.sidebar.is_some() {
                0.0
            } else {
                (chrome::HAMBURGER_WIDTH * scale).round()
            },
            &mut self.strip,
        );
        if let Some(area) = layout.sidebar {
            chrome::sidebar(
                canvas,
                &mut pen,
                &mut self.hits,
                area,
                &mut self.sidebar,
                self.tabs[self.active].place.as_deref(),
                self.finder.focus == Some(Input::Names),
            );
        }
        if layout.status.height > 0.0 {
            chrome::status_line(canvas, &mut pen, layout.status, &status);
        }
        if self.finder.open {
            self.finder.draw(
                canvas,
                &mut pen,
                &mut self.hits,
                layout.find,
                current,
                preview,
                self.sidebar.results.as_ref().map(|r| r.summary()),
            );
        }
        // Menus and dialogs lie over everything else.
        let button = Rect {
            x: 0.0,
            y: 0.0,
            width: (chrome::HAMBURGER_WIDTH * scale).round(),
            height: layout.bar.height - 1.0,
        };
        canvas.rect(button.x, button.y, button.width, button.height, theme.panel);
        let open = self.menu.is_some();
        pen.button(canvas, &mut self.hits, button, "☰", open, Action::Hamburger);
        if let Some(open) = self.menu {
            let at = (0.0, layout.bar.height);
            menu::draw(canvas, &mut pen, &mut self.hits, open, at, &checked);
        }
        if let Some(text) = tip {
            context::draw_tip(canvas, &mut pen, self.pointer, &text);
        }
        if let Some(dialog) = &mut self.dialog {
            let whole = Rect {
                x: 0.0,
                y: 0.0,
                width: canvas.width as f32,
                height: canvas.height as f32,
            };
            dialog.draw(canvas, &mut pen, &mut self.hits, whole);
        }
    }

    /// The menu entries that are switched on.
    fn checked(&self) -> Vec<Command> {
        let mut checked = vec![match self.mode() {
            Mode::View => Command::Preview,
            Mode::Split => Command::Split,
            Mode::Source => Command::Source,
        }];
        if self.sidebar.visible {
            checked.push(Command::Sidebar);
            if self.sidebar.shows(Panel::Files) {
                checked.push(Command::Files);
            }
            if self.sidebar.shows(Panel::Outline) {
                checked.push(Command::Outline);
            }
        }
        if self.keeps_line_breaks() {
            checked.push(Command::LineBreaks);
        }
        if self.shows_colors() {
            checked.push(Command::SyntaxColors);
        }
        if self.sidebar.shown == Listed::Documents {
            checked.push(Command::Documents);
        }
        if self.dark {
            checked.push(Command::Theme);
        }
        checked.push(Command::UseTheme(self.theme()));
        checked
    }

    /// Draws a frame and shows it.
    fn redraw(&mut self) -> Result<(), Box<dyn Error>> {
        // Taken out so that rendering can borrow the whole application.
        let Some(mut screen) = self.screen.take() else {
            return Ok(());
        };
        let result = self.present(&mut screen);
        self.screen = Some(screen);
        result
    }

    /// Takes over size and scale factor of the window.
    fn resized(&mut self, screen: &Screen) {
        let size = screen.window.inner_size();
        self.size = (size.width, size.height);
        self.scale_factor = screen.window.scale_factor() as f32;
    }

    /// See `redraw`.
    fn present(&mut self, screen: &mut Screen) -> Result<(), Box<dyn Error>> {
        let size = screen.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            // Nothing to draw, so nothing to wait for either (a minimized window).
            self.preview_due = None;
            return Ok(());
        };
        screen.surface.resize(width, height)?;
        self.resized(screen);
        let begun = Instant::now();
        let mut buffer = screen.surface.buffer_mut()?;
        let waited = begun.elapsed();
        let mut canvas = Canvas::new(&mut buffer, size.width as usize, size.height as usize);
        self.render(&mut canvas);
        self.log.add(Work::Draw, begun.elapsed() - waited);
        let drawn = Instant::now();
        if let Some((x, y, line)) = self.ime_area {
            screen
                .window
                .set_ime_cursor_area(PhysicalPosition::new(x, y), PhysicalSize::new(2.0, line));
        }
        screen.window.pre_present_notify();
        buffer.present()?;
        self.log.add(Work::Show, waited + drawn.elapsed());
        self.log.shown();
        Ok(())
    }

    /// Asks for a new frame and updates the title.
    fn redraw_later(&mut self) {
        self.log.wants_frame();
        let title = self.current_title();
        if let Some(screen) = &self.screen {
            if title != self.title {
                screen.window.set_title(&title);
                self.title = title;
            }
            screen.window.request_redraw();
        }
    }

    /// Changes the text size of a pane, within limits.
    fn set_zoom(&mut self, pane: Pane, zoom: f32) {
        let zoom = zoom.clamp(0.5, 3.0);
        // Many small steps of a wheel shall find back to the normal size.
        let zoom = if (zoom - 1.0).abs() < 0.01 { 1.0 } else { zoom };
        match pane {
            Pane::View => self.zoom = zoom,
            Pane::Source => self.source_zoom = zoom,
        }
        // The cached glyph images belong to the old size.
        self.swash = SwashCache::new();
        self.sync();
        self.follow_scroll(pane);
    }

    /// Makes the text of a pane larger, or smaller for negative steps.
    fn zoom_by(&mut self, pane: Pane, steps: f32) {
        self.set_zoom(pane, self.zoom_of(pane) * 1.1_f32.powf(steps));
    }

    /// The pane that the keys act on.
    fn focused_pane(&self) -> Pane {
        if self.view_has_focus() {
            Pane::View
        } else {
            Pane::Source
        }
    }

    /// The installed monospaced font families, by name.
    fn code_fonts(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .fonts
            .db()
            .faces()
            .filter(|face| face.monospaced && !face.post_script_name.contains("Emoji"))
            .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
            .collect();
        names.sort_by_cached_key(|name| name.to_lowercase());
        names.dedup();
        names
    }

    /// Shows source and code in the font the user chose, if it is still installed.
    fn apply_code_font(&mut self) {
        let chosen = self.memory.code_font.as_ref();
        let known = chosen.filter(|name| self.code_fonts().contains(name));
        let family = known.unwrap_or(&self.system_font).clone();
        self.fonts.db_mut().set_monospace_family(family);
        for tab in &mut self.tabs {
            tab.view.refit();
            tab.source.refit();
        }
    }

    /// Shows a message in the status line until the next key or click.
    fn say(&mut self, message: impl Into<String>) {
        self.message = Some(message.into());
    }

    /// True if this is the second request in a row; otherwise explains and remembers.
    fn confirmed(&mut self, previous: Option<Confirm>, what: Confirm, message: &str) -> bool {
        if previous == Some(what) {
            return true;
        }
        self.confirm = Some(what);
        self.say(message);
        false
    }

    /// Whether the window may close now.
    fn may_quit(&mut self, previous: Option<Confirm>) -> bool {
        let Some(unsaved) = self.tabs.iter().position(|t| t.editor.is_modified()) else {
            return true;
        };
        if previous == Some(Confirm::Quit) {
            return true;
        }
        // Show what would be lost.
        self.activate(unsaved);
        self.confirmed(
            previous,
            Confirm::Quit,
            "Unsaved changes! Ctrl+S saves; close again to discard them.",
        )
    }

    /// Makes the shown tab the last used one.
    fn mark_used(&mut self) {
        self.cycle = None;
        self.uses += 1;
        self.tabs[self.active].used = self.uses;
    }

    /// Goes to the tab used before the shown one, or back towards the later ones. As long as Ctrl
    /// is held the order stays, so that each step leads to another tab.
    fn switch_recent(&mut self, back: bool) {
        let tabs = &self.tabs;
        let known = self.cycle.take().filter(|(order, _)| {
            order.len() == tabs.len() && tabs.iter().all(|tab| order.contains(&tab.id))
        });
        let (order, at) = known.unwrap_or_else(|| {
            let shown = self.tab().id;
            let mut order: Vec<&Tab> = tabs.iter().collect();
            order.sort_by_key(|tab| (tab.id != shown, Reverse(tab.used)));
            (order.iter().map(|tab| tab.id).collect(), 0)
        });
        let step = if back { order.len() - 1 } else { 1 };
        let at = (at + step) % order.len();
        let Some(index) = tabs.iter().position(|tab| tab.id == order[at]) else {
            return;
        };
        // Passing through a tab is no use of it.
        let used = tabs[index].used;
        self.activate(index);
        self.tabs[index].used = used;
        self.cycle = Some((order, at));
    }

    /// Other modifier keys are held than before. Without Ctrl the choice of a tab is done.
    fn hold(&mut self, modifiers: ModifiersState) {
        self.modifiers = modifiers;
        if !modifiers.control_key() && self.cycle.is_some() {
            self.mark_used();
        }
    }

    /// Shows the tab at `index`.
    fn activate(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if index != self.active {
            if let Some(tab) = self.tabs.get_mut(self.active) {
                tab.source.preedit.clear();
                tab.release();
            }
            self.active = index;
            self.confirm = None;
        }
        self.mark_used();
        self.read_waiting();
        self.drag = Drag::None;
        self.preview_due = None;
        let (theme, mode) = (self.theme(), self.mode());
        let line_breaks = self.keeps_line_breaks();
        let tab = self.tab_mut();
        tab.view.set_theme(theme);
        // The help is written for lines of any width.
        tab.view.set_line_breaks(line_breaks && !tab.help);
        tab.source.restyle();
        self.apply_colors();
        let tab = self.tab_mut();
        if mode != Mode::Source {
            tab.refresh_view();
        }
        self.sync();
        if self.mode() == Mode::Split {
            self.follow_scroll(Pane::Source);
        }
        self.poll_disk();
    }

    /// Closes a tab. After the last one the start screen is shown.
    fn close(&mut self, index: usize, previous: Option<Confirm>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if tab.editor.is_modified() {
            // Only a second request for the tab that is shown counts.
            let again = previous.filter(|_| index == self.active);
            self.activate(index);
            if !self.confirmed(
                again,
                Confirm::Close,
                "Unsaved changes! Ctrl+S saves; close again to discard them.",
            ) {
                return;
            }
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.tabs.push(Tab::welcome(self.next_id));
            self.next_id += 1;
        }
        let next = if self.active > index {
            self.active - 1
        } else {
            self.active.min(self.tabs.len() - 1)
        };
        // Nothing to hide or release: the old position may now be another tab.
        self.active = next;
        self.activate(next);
    }

    /// Shows a file in its tab, opening one if needed; false if that is not possible.
    fn open_file(&mut self, path: PathBuf) -> bool {
        if let Some(index) = self.tab_of(&path) {
            self.activate(index);
            self.remember(&path);
            return true;
        }
        match load(Some(&path)) {
            Ok(loaded) if loaded.stamp.is_none() => self.say("That file does not exist"),
            Ok(loaded) => {
                let tab = Tab::new(self.next_id, Some(path.clone()), loaded);
                self.add_tab(tab);
                // Now that it is among the open files that are stored.
                self.remember(&path);
                if let Some(warning) = self.tab().warning() {
                    self.say(warning);
                }
                return true;
            }
            Err(message) => self.say(message),
        }
        false
    }

    /// Something was dropped on the window: a file is opened in a tab, a folder in the sidebar.
    fn dropped(&mut self, path: PathBuf) {
        (self.menu, self.dialog, self.confirm) = (None, None, None);
        if path.is_dir() {
            self.show_folder(&path);
        } else if !is_image(&path) && file::is_binary(&path) {
            let name = path.file_name().unwrap_or(path.as_os_str());
            self.say(format!("Not a text file: {}", name.to_string_lossy()));
        } else {
            self.message = None;
            self.open_file(path);
        }
        self.update_ime();
        self.redraw_later();
    }

    /// Shows a folder in the sidebar.
    fn show_folder(&mut self, folder: &Path) {
        self.sidebar.set_root(identity(folder));
        (self.sidebar.visible, self.sidebar.panel) = (true, Panel::Files);
    }

    /// Writes the shown text to its file, or asks for a name.
    fn save(&mut self, previous: Option<Confirm>) {
        let tab = &mut self.tabs[self.active];
        if tab.help || tab.waiting || tab.kind == Kind::Image {
            return self.say(self.tab().read_only_reason());
        }
        let Some(path) = tab.file.clone() else {
            return self.open_dialog(Purpose::SaveAs);
        };
        if tab.disk.read_only {
            return self.say("Not saved: the file is not valid UTF-8.");
        }
        // A file that was deleted is written again even if the text did not change.
        if !tab.editor.is_modified() && tab.disk.stamp.is_some() && tab.foreign.is_none() {
            return self.say("No changes to save");
        }
        let force = previous == Some(Confirm::Overwrite);
        let new = tab.disk.stamp.is_none();
        match file::save(
            &path,
            tab.editor.text(),
            tab.disk.bom,
            tab.disk.stamp,
            force,
        ) {
            Ok(stamp) => {
                if new {
                    // Only now links on the way to it can be resolved.
                    tab.set_file(path);
                }
                tab.saved(stamp);
                if new {
                    self.sidebar.refresh();
                }
                self.say("Saved");
            }
            Err(SaveError::Changed) => {
                self.confirm = Some(Confirm::Overwrite);
                self.say("The file changed on disk! Ctrl+S again overwrites it, F5 loads it.");
            }
            Err(SaveError::Io(error)) => self.say(format!("Not saved: {error}")),
        }
    }

    /// Loads the file again, also to drop changes.
    fn reload(&mut self, previous: Option<Confirm>) {
        self.sidebar.refresh();
        if self.tab().file.is_none() {
            return self.say("Nothing to reload: the text has no file yet");
        }
        if self.tab().editor.is_modified()
            && !self.confirmed(
                previous,
                Confirm::Reload,
                "Unsaved changes! F5 again discards them and reloads.",
            )
        {
            return;
        }
        let file = self.tab().file.clone();
        match load(file.as_ref()) {
            // The old content stays, for example while another program replaces the file.
            Ok(loaded) if file.is_some() && loaded.stamp.is_none() => {
                self.say("The file no longer exists");
            }
            Ok(loaded) => {
                self.replace_content(loaded);
                if let Some(warning) = self.tab().warning() {
                    self.say(warning);
                }
            }
            Err(message) => self.say(message),
        }
    }

    /// Follows a clicked link.
    fn follow(&mut self, link: &str) {
        let tab = self.tab();
        let here = Place {
            tab: tab.id,
            file: tab.file.clone(),
            position: tab.view.place_marker(),
        };
        match links::classify(link, tab.file.as_deref()) {
            Target::Anchor(anchor) => {
                if self.go_to(&anchor) {
                    self.history.push(here);
                }
            }
            Target::External(address) => {
                if let Err(error) = links::open_external(&address) {
                    self.say(format!("Cannot open {address}: {error}"));
                }
            }
            Target::Document { path, anchor } => {
                if self.open_file(path) {
                    self.history.push(here);
                    if let Some(anchor) = anchor {
                        self.go_to(&anchor);
                    }
                }
            }
            Target::Refused => self.say(format!("Not opening {link}")),
        }
    }

    /// Scrolls the formatted text to a heading or footnote; false if there is none.
    fn go_to(&mut self, anchor: &str) -> bool {
        let tab = &mut self.tabs[self.active];
        let found = tab.view.go_to(&mut self.fonts, anchor);
        if found {
            self.follow_scroll(Pane::View);
        }
        found
    }

    /// Returns to where the last link was followed; places that are gone are skipped.
    fn back(&mut self) {
        while let Some(place) = self.history.pop() {
            let open = self.tabs.iter().position(|t| t.id == place.tab);
            let there = match (open, place.file) {
                (Some(index), _) => {
                    self.activate(index);
                    true
                }
                (None, Some(file)) => self.open_file(file),
                // A closed text without a file is gone.
                (None, None) => false,
            };
            if there {
                let tab = &mut self.tabs[self.active];
                tab.view.restore(&mut self.fonts, place.position);
                return self.follow_scroll(Pane::View);
            }
        }
    }

    /// What is shown of the current file: only Markdown has a formatted view.
    fn mode(&self) -> Mode {
        match self.tab().kind {
            Kind::Markdown => self.mode,
            Kind::Text => Mode::Source,
            Kind::Image => Mode::View,
        }
    }

    /// Whether the formatted text shows every line break.
    fn keeps_line_breaks(&self) -> bool {
        self.memory.line_breaks == Some(true)
    }

    /// Whether source code is colored.
    fn shows_colors(&self) -> bool {
        self.memory.colors != Some(false)
    }

    /// Tells the current tab whether to color source code. Others are told when they are shown.
    fn apply_colors(&mut self) {
        let colors = self.shows_colors();
        let tab = self.tab_mut();
        tab.view.set_colors(colors);
        tab.source.set_colors(colors);
    }

    /// Switches between source and formatted view.
    fn toggle_mode(&mut self) {
        self.set_mode(match self.mode() {
            Mode::View => Mode::Source,
            Mode::Source | Mode::Split => Mode::View,
        });
    }

    /// Changes the panes, staying at the same place in the text.
    fn set_mode(&mut self, mode: Mode) {
        if self.tab().kind != Kind::Markdown {
            return self.say("Only Markdown files have source and preview");
        }
        if mode == self.mode() {
            return;
        }
        let old = self.mode();
        self.drag = Drag::None;
        self.tab_mut().source.preedit.clear();
        if old == Mode::View {
            let tab = self.tab();
            let top = tab.view.top_source();
            let writing = tab.view.is_writing();
            let moved = !writing && tab.view_mark != Some(tab.view.place_marker());
            self.tab_mut().view.stop_writing();
            self.mode = mode;
            self.sync();
            let tab = self.tab_mut();
            if moved {
                tab.editor.set_cursor(top, false);
                let line = tab.editor.line_of(top);
                tab.source.show_line(line);
            }
            tab.source.forget_column();
            self.focus = Pane::Source;
            if writing {
                self.reveal();
            }
        } else if mode == Mode::View {
            let tab = self.tab_mut();
            let line = tab.source.top_line().min(tab.editor.line_count() - 1);
            let top = tab.editor.line_range(line).start;
            tab.refresh_view();
            self.mode = mode;
            let tab = self.tab_mut();
            tab.view.show_source(top);
            self.sync();
            let tab = self.tab_mut();
            tab.view_mark = Some(tab.view.place_marker());
        } else {
            self.mode = mode;
            self.focus = Pane::Source;
        }
        if mode == Mode::Split {
            self.tab_mut().refresh_view();
            self.sync();
            self.follow_scroll(Pane::Source);
        }
        self.sync();
        self.update_ime();
    }

    /// Switches between light and dark. Other tabs follow when they are shown.
    fn toggle_theme(&mut self) {
        self.dark = !self.dark;
        self.apply_theme();
    }

    /// The colors in use.
    fn theme(&self) -> &'static Theme {
        self.themes[usize::from(self.dark)]
    }

    /// Shows the current tab in the chosen theme.
    fn apply_theme(&mut self) {
        let theme = self.theme();
        let tab = self.tab_mut();
        tab.view.set_theme(theme);
        tab.source.restyle();
    }

    /// Shows and remembers a theme the user picked. As long as it does not go against the
    /// system's light or dark setting, that setting stays in charge.
    fn use_theme(&mut self, theme: &'static Theme) {
        if theme.dark != self.dark {
            self.dark = theme.dark;
            self.memory.dark = Some(theme.dark);
        }
        self.themes = pair(theme, self.themes);
        if theme.dark {
            self.memory.dark_theme = Some(theme);
        } else {
            self.memory.light_theme = Some(theme);
        }
        self.apply_theme();
    }

    /// Whether keys like Ctrl+C and Ctrl+A act on the formatted text.
    fn view_has_focus(&self) -> bool {
        match self.mode() {
            Mode::View => true,
            Mode::Source => false,
            Mode::Split => self.focus == Pane::View,
        }
    }

    /// The clipboard, opened on the first use.
    fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clipboard.is_none() {
            match arboard::Clipboard::new() {
                Ok(clipboard) => self.clipboard = Some(clipboard),
                Err(error) => self.say(format!("No clipboard: {error}")),
            }
        }
        self.clipboard.as_mut()
    }

    /// False if the text did not reach the clipboard.
    fn copy(&mut self) -> bool {
        // While writing it is Markdown, so that pasting it here keeps the formatting.
        let text = if self.view_has_focus() && !self.is_writing() {
            self.tab().view.selected_text()
        } else {
            Some(self.tab().editor.selected().to_owned()).filter(|t| !t.is_empty())
        };
        text.is_some_and(|text| self.fill_clipboard(text))
    }

    /// Copies the selected text as it is shown.
    fn copy_plain(&mut self) {
        if self.view_has_focus()
            && let Some(text) = self.tab().view.selected_text()
        {
            self.fill_clipboard(text);
        }
    }

    /// False if the clipboard did not take the text.
    fn fill_clipboard(&mut self, text: String) -> bool {
        let Some(clipboard) = self.clipboard() else {
            return false;
        };
        match clipboard.set_text(text) {
            Ok(()) => true,
            Err(error) => {
                self.say(format!("Copying failed: {error}"));
                false
            }
        }
    }

    /// Inserts the text of the clipboard.
    fn paste(&mut self) {
        let Some(clipboard) = self.clipboard() else {
            return;
        };
        match clipboard.get_text() {
            Ok(text) if self.is_writing() => self.write_text(&text),
            Ok(text) => self.edit(|editor| editor.paste(&text)),
            Err(error) => self.say(format!("Nothing to paste: {error}")),
        }
    }

    /// Runs a change of the text and keeps the cursor visible.
    fn edit(&mut self, change: impl FnOnce(&mut Editor)) {
        if self.tab().disk.read_only {
            return self.say(self.tab().read_only_reason());
        }
        self.focus = Pane::Source;
        change(&mut self.tab_mut().editor);
        // A long text is formatted when typing pauses, not between keys.
        self.preview_due = None;
        if self.mode() == Mode::View {
            return self.show_writing();
        }
        self.tab_mut().source.forget_column();
        self.reveal();
    }

    /// Scrolls to the cursor, in split mode in both panes.
    fn reveal(&mut self) {
        self.sync();
        let theme = self.tab().view.theme();
        let tab = &mut self.tabs[self.active];
        tab.source
            .reveal_cursor(&mut self.fonts, &tab.editor, theme);
        if self.mode() == Mode::Split {
            self.follow_cursor();
        }
    }

    /// Moves the cursor horizontally or by words.
    fn travel(&mut self, motion: impl FnOnce(&mut Editor)) {
        self.focus = Pane::Source;
        motion(&mut self.tab_mut().editor);
        if self.mode() == Mode::View {
            return self.show_writing();
        }
        self.tab_mut().source.forget_column();
        self.reveal();
    }

    /// Moves the cursor by visual lines.
    fn vertical(&mut self, steps: isize, extend: bool) {
        self.focus = Pane::Source;
        self.sync();
        let theme = self.tab().view.theme();
        let tab = &mut self.tabs[self.active];
        tab.source
            .move_vertical(&mut self.fonts, &mut tab.editor, theme, steps, extend);
        self.reveal();
    }

    /// Moves the cursor to an end of the visual line.
    fn line_end(&mut self, to_end: bool, extend: bool) {
        self.focus = Pane::Source;
        self.sync();
        let theme = self.tab().view.theme();
        let tab = &mut self.tabs[self.active];
        tab.source
            .move_in_line(&mut self.fonts, &mut tab.editor, theme, to_end, extend);
        self.reveal();
    }

    /// Scrolls a pane, and in split mode the other one with it.
    fn scroll(&mut self, pane: Pane, pixels: f32) {
        self.sync();
        let theme = self.tab().view.theme();
        let tab = &mut self.tabs[self.active];
        match pane {
            Pane::View => tab.view.scroll(&mut self.fonts, pixels),
            Pane::Source => tab
                .source
                .scroll(&mut self.fonts, &tab.editor, theme, pixels),
        }
        self.follow_scroll(pane);
    }

    /// The pane under the pointer, or the one a drag started in.
    fn pane_area(&self, pane: Pane) -> Rect {
        let layout = self.layout();
        match pane {
            Pane::Source => layout.source,
            Pane::View => layout.view,
        }
        .unwrap_or_default()
    }

    /// The pane at a point of the window.
    fn pane_at(&self, x: f32, y: f32) -> Option<Pane> {
        let layout = self.layout();
        let inside = |area: Option<Rect>| area.is_some_and(|a| a.contains(x, y));
        if inside(layout.source) {
            Some(Pane::Source)
        } else if inside(layout.view) {
            Some(Pane::View)
        } else {
            None
        }
    }

    /// The pointer relative to a pane.
    fn local(&self, pane: Pane) -> (f32, f32) {
        let area = self.pane_area(pane);
        (
            self.pointer.0 as f32 - area.x,
            self.pointer.1 as f32 - area.y,
        )
    }

    /// Scrolls to where the pointer is on the scrollbar.
    fn scroll_to(&mut self, pane: Pane) {
        self.sync();
        let fraction = self.local(pane).1 / self.pane_area(pane).height.max(1.0);
        let theme = self.tab().view.theme();
        let tab = &mut self.tabs[self.active];
        match pane {
            Pane::View => tab.view.jump(&mut self.fonts, fraction),
            Pane::Source => tab
                .source
                .jump(&mut self.fonts, &tab.editor, theme, fraction),
        }
        self.follow_scroll(pane);
        self.redraw_later();
    }

    /// The byte of the source under the pointer.
    fn source_hit(&mut self) -> usize {
        let (x, y) = self.local(Pane::Source);
        self.sync();
        let theme = self.tab().view.theme();
        let tab = &mut self.tabs[self.active];
        tab.source.hit(&mut self.fonts, &tab.editor, theme, x, y)
    }

    /// A click on the frame, a menu or a dialog.
    fn act(&mut self, action: Action, previous: Option<Confirm>) {
        match action {
            Action::Nothing => {}
            Action::Hamburger => {
                self.menu = self.menu.is_none().then_some(menu::Open::new(0));
            }
            Action::Menu(menu) => {
                self.menu = Some(menu::Open::new(menu));
            }
            Action::Entry(command, _) => {
                self.menu = None;
                self.command(command, previous);
            }
            Action::Field(input, left) => {
                if input != Input::Dialog {
                    self.finder.focus = Some(input);
                }
                if input == Input::Names {
                    self.find_file();
                }
                let Some(at) = self.field_index(input, left) else {
                    return;
                };
                let (x, y) = self.pointer;
                let double = self.double_click(x, y);
                let extend = self.modifiers.shift_key();
                let Some(field) = self.field(input) else {
                    return;
                };
                if double && !extend {
                    field.select_word(at);
                } else {
                    field.set_cursor(at, extend);
                    self.drag = Drag::Field(input, left);
                }
            }
            Action::Toggle(toggle) => self.toggle_option(toggle),
            Action::Step(forward) => self.find_step(forward),
            Action::Replace => self.replace_one(),
            Action::ReplaceAll => self.replace_all(),
            Action::CloseFind => self.close_find(),
            Action::Pick(index) => {
                if let Some(path) = self.dialog.as_mut().and_then(|d| d.pick(index)) {
                    self.dialog_done(path);
                }
            }
            Action::Accept => {
                if let Some(path) = self.dialog.as_mut().and_then(Dialog::submit) {
                    self.dialog_done(path);
                }
            }
            Action::Cancel => self.dialog = None,
            Action::Show(mode) => self.set_mode(mode),
            Action::Tab(index) => {
                self.activate(index);
                self.drag = Drag::Tab(self.pointer.0, self.pointer.1, false);
            }
            Action::Close(index) => self.close(index, previous),
            Action::ScrollTabs(forward) => {
                let step = self.strip.room * 0.75;
                self.strip.offset += if forward { step } else { -step };
            }
            Action::Files => self.sidebar.switch(Panel::Files),
            Action::Results => self.sidebar.switch(Panel::Results),
            Action::Hit(index) => self.open_hit(index),
            Action::Outline => {
                self.sidebar.switch(Panel::Outline);
                self.tab_mut().refresh_view();
            }
            Action::File(index) => {
                let Some(entry) = self.sidebar.rows().get(index) else {
                    return;
                };
                if entry.folder {
                    self.sidebar.toggle(index);
                } else {
                    let path = entry.path.clone();
                    self.sidebar.names.selected = index;
                    self.finder.focus = None;
                    self.open_file(path);
                }
            }
            Action::EndNames => self.end_names(),
            Action::Heading(index) => {
                if let Some(&(_, _, at)) = self.sidebar.headings.get(index) {
                    self.show_heading(at);
                }
            }
        }
    }

    /// Goes to a heading from the outline.
    fn show_heading(&mut self, at: usize) {
        let mode = self.mode();
        let tab = &mut self.tabs[self.active];
        let at = at.min(tab.editor.text().len());
        if mode == Mode::View {
            tab.view.show_source(at);
            return;
        }
        tab.editor.set_cursor(at, false);
        tab.source.show_line(tab.editor.line_of(at));
        tab.source.forget_column();
        self.focus = Pane::Source;
        self.follow_scroll(Pane::Source);
    }

    /// The lists of the sidebar and their places.
    fn side_lists(&self) -> Vec<(Panel, Rect)> {
        let area = self.layout().sidebar;
        area.map_or_else(Vec::new, |area| {
            self.sidebar.lists(chrome::below_heads(area, self.scale()))
        })
    }

    /// The draggable edge under a point.
    fn edge_at(&self, x: f32, y: f32) -> Option<Drag> {
        if self.menu.is_some() || self.dialog.is_some() {
            return None;
        }
        let (layout, s) = (self.layout(), self.scale());
        if let Some(side) = layout.sidebar
            && (x - side.width).abs() <= 3.0 * s
            && y >= layout.bar.height
            && y < side.height
        {
            return Some(Drag::SidebarEdge);
        }
        if let [_, (_, lower)] = self.side_lists()[..]
            && (y - lower.y).abs() <= 3.0 * s
            && x < lower.width
        {
            return Some(Drag::ListEdge);
        }
        // Mostly to the right of the line: the scrollbar of the source is to its left.
        layout.divider.and_then(|line| {
            let near = x >= line.x - 1.0 && x < line.x + 6.0 * s;
            (near && y >= line.y && y < line.y + line.height).then_some(Drag::Divider)
        })
    }

    /// Moves a pane border to the pointer.
    fn drag_edge(&mut self, edge: Drag) {
        let (layout, s) = (self.layout(), self.scale());
        let x = self.pointer.0 as f32;
        match edge {
            Drag::SidebarEdge => self.sidebar_width = (x / s).clamp(140.0, 600.0),
            Drag::ListEdge => {
                if let Some(side) = layout.sidebar {
                    let area = chrome::below_heads(side, s);
                    let share = (self.pointer.1 as f32 - area.y) / area.height.max(1.0);
                    self.sidebar.share = share.clamp(0.15, 0.85);
                }
            }
            _ => {
                let whole = layout.bar.width.max(1.0);
                self.split = ((x - layout.bar.x) / whole).clamp(0.15, 0.85);
            }
        }
        self.redraw_later();
    }

    /// The byte of a field's text under the pointer; `left` is where the text begins.
    fn field_index(&mut self, input: Input, left: f32) -> Option<usize> {
        let x = self.pointer.0 as f32 - left;
        let (theme, scale) = (self.tab().view.theme(), self.scale());
        let text = self.field(input)?.text().to_owned();
        let mut pen = Pen {
            fonts: &mut self.fonts,
            swash: &mut self.swash,
            labels: &mut self.labels,
            theme,
            scale,
        };
        Some(pen.index_at(&text, x))
    }

    /// Whether a click at this point is the second of a pair; remembers it.
    fn double_click(&mut self, x: f64, y: f64) -> bool {
        let double = self.last_click.is_some_and(|(time, cx, cy)| {
            time.elapsed() < DOUBLE_CLICK && (cx - x).hypot(cy - y) < DRAG_DISTANCE
        });
        self.last_click = Some((Instant::now(), x, y));
        double
    }

    /// The left button was pressed.
    fn press(&mut self) {
        self.hide_tip();
        let (x, y) = self.pointer;
        if let Some(edge) = self.edge_at(x as f32, y as f32) {
            self.drag = edge;
            return;
        }
        let hit = self.hits.at(x as f32, y as f32);
        // A click beside an open menu only closes it.
        if self.menu.is_some()
            && !matches!(
                hit,
                Some(Action::Hamburger | Action::Menu(_) | Action::Entry(..) | Action::Nothing)
            )
        {
            self.menu = None;
            return self.redraw_later();
        }
        if let Some(action) = hit {
            // Opening a menu is not yet another request.
            if !matches!(
                action,
                Action::Hamburger | Action::Menu(_) | Action::Nothing
            ) {
                let previous = self.confirm.take();
                self.message = None;
                self.act(action, previous);
            } else {
                self.act(action, None);
            }
            return self.redraw_later();
        }
        let Some(pane) = self.pane_at(x as f32, y as f32) else {
            return;
        };
        self.focus = pane;
        self.finder.focus = None;
        self.finder.origin_at(&self.tabs[self.active].editor);
        let (px, py) = self.local(pane);
        let on_scrollbar = match pane {
            Pane::View => self.tab().view.on_scrollbar(px),
            Pane::Source => self.tab().source.on_scrollbar(px),
        };
        if on_scrollbar {
            self.drag = Drag::Scrollbar(pane);
            return self.scroll_to(pane);
        }
        let double = self.double_click(x, y);
        let extend = self.modifiers.shift_key();
        if pane == Pane::View
            && let Some(at) = self.checkbox_at(px, py)
        {
            self.drag = Drag::None;
            self.toggle_checkbox(at);
            return self.redraw_later();
        }
        match pane {
            Pane::View if self.mode() == Mode::View && !self.tab().disk.read_only => {
                self.press_text((px, py), double, extend);
            }
            Pane::View => {
                let tab = &mut self.tabs[self.active];
                let Some(at) = tab.view.hit(&mut self.fonts, px, py) else {
                    return;
                };
                if extend {
                    tab.view.extend_selection(at);
                    self.drag = Drag::Selecting(pane);
                } else if double {
                    tab.view.select_word(at);
                    self.drag = Drag::None;
                } else {
                    tab.view.start_selection(at);
                    self.drag = Drag::Pressed(x, y);
                }
            }
            Pane::Source => {
                let at = self.source_hit();
                let tab = self.tab_mut();
                if double && !extend {
                    tab.editor.select_word(at);
                    tab.source.forget_column();
                    self.drag = Drag::None;
                } else {
                    tab.editor.set_cursor(at, extend);
                    tab.source.forget_column();
                    self.drag = Drag::Selecting(pane);
                }
            }
        }
        self.redraw_later();
    }

    /// The state in the source of the checkbox at a point of the formatted text.
    fn checkbox_at(&mut self, x: f32, y: f32) -> Option<usize> {
        let tab = &mut self.tabs[self.active];
        tab.view.checkbox_at(&mut self.fonts, x, y)
    }

    /// A middle click closes the tab under the pointer.
    fn middle_press(&mut self) {
        if self.menu.is_some() || self.dialog.is_some() {
            return;
        }
        let (x, y) = self.pointer;
        let previous = self.confirm.take();
        if let Some(Action::Tab(index) | Action::Close(index)) = self.hits.at(x as f32, y as f32) {
            self.message = None;
            self.close(index, previous);
            self.redraw_later();
        }
    }

    /// The left button was released; without a movement that was a click.
    fn release(&mut self) {
        if let Drag::Tab(_, _, true) = self.drag {
            self.drop_tab();
        }
        // Only the formatted text has links.
        if let Drag::Pressed(x, y) = self.drag {
            let area = self.pane_area(Pane::View);
            let (x, y) = (x as f32 - area.x, y as f32 - area.y);
            let tab = &mut self.tabs[self.active];
            if let Some(link) = tab.view.link_at(&mut self.fonts, x, y) {
                self.follow(&link);
                self.redraw_later();
            }
        }
        if self.drag == Drag::Selecting(Pane::View) && self.is_writing() {
            // Now that the pointer is up, the markers may appear.
            self.show_writing();
            self.redraw_later();
        }
        self.drag = Drag::None;
    }

    /// The pointer moved, with or without a pressed button.
    fn moved(&mut self) {
        let (x, y) = self.pointer;
        let pane = match self.drag {
            Drag::Scrollbar(pane) => return self.scroll_to(pane),
            edge @ (Drag::Divider | Drag::SidebarEdge | Drag::ListEdge) => {
                return self.drag_edge(edge);
            }
            Drag::Field(input, left) => {
                if let Some(at) = self.field_index(input, left)
                    && let Some(field) = self.field(input)
                {
                    field.set_cursor(at, true);
                    self.redraw_later();
                }
                return;
            }
            Drag::Tab(px, py, false) if (px - x).hypot(py - y) < 2.0 * DRAG_DISTANCE => return,
            Drag::Tab(px, py, _) => {
                self.drag = Drag::Tab(px, py, true);
                return self.drag_tab();
            }
            Drag::Pressed(px, py) if (px - x).hypot(py - y) < DRAG_DISTANCE => return,
            Drag::Pressed(..) => Pane::View,
            Drag::Selecting(pane) => pane,
            Drag::None => {
                self.hover_menu();
                self.hover_name();
                return self.update_cursor();
            }
        };
        self.drag = Drag::Selecting(pane);
        // Dragging beyond the text area scrolls along.
        let height = self.pane_area(pane).height;
        let (_, py) = self.local(pane);
        let beyond = py.min(0.0) + (py - height).max(0.0);
        if beyond != 0.0 {
            self.scroll(pane, beyond);
        }
        match pane {
            Pane::View => {
                let (px, py) = self.local(pane);
                if self.is_writing() {
                    self.drag_text((px, py));
                    return self.redraw_later();
                }
                let tab = &mut self.tabs[self.active];
                if let Some(at) = tab.view.hit(&mut self.fonts, px, py) {
                    tab.view.extend_selection(at);
                }
            }
            Pane::Source => {
                let at = self.source_hit();
                self.tab_mut().editor.set_cursor(at, true);
            }
        }
        self.redraw_later();
    }

    /// The pointer selects in an open menu and moves between menus.
    fn hover_menu(&mut self) {
        let Some(mut open) = self.menu else {
            return;
        };
        match self.hits.at(self.pointer.0 as f32, self.pointer.1 as f32) {
            Some(Action::Entry(_, index)) => open.selected = Some(index),
            Some(Action::Menu(menu)) if menu != open.menu => {
                (open.menu, open.selected) = (menu, None);
            }
            _ => {}
        }
        if self.menu != Some(open) {
            self.menu = Some(open);
            self.redraw_later();
        }
    }

    /// Shows what the pointer would do here.
    fn update_cursor(&mut self) {
        let (x, y) = (self.pointer.0 as f32, self.pointer.1 as f32);
        let cursor = if let Some(edge) = self.edge_at(x, y) {
            match edge {
                Drag::ListEdge => CursorIcon::RowResize,
                _ => CursorIcon::ColResize,
            }
        } else if let Some(action) = self.hits.at(x, y) {
            match action {
                Action::Field(..) => CursorIcon::Text,
                Action::Nothing | Action::Files | Action::Outline | Action::Results => {
                    CursorIcon::Default
                }
                _ => CursorIcon::Pointer,
            }
        } else if let Some(pane) = self.pane_at(x, y) {
            let (px, py) = self.local(pane);
            let on_box = pane == Pane::View && self.checkbox_at(px, py).is_some();
            let follows = !self.is_writing() || self.held().command();
            let tab = &mut self.tabs[self.active];
            match pane {
                _ if on_box => CursorIcon::Pointer,
                Pane::View if tab.view.on_scrollbar(px) => CursorIcon::Default,
                Pane::Source if tab.source.on_scrollbar(px) => CursorIcon::Default,
                Pane::View if follows && tab.view.link_at(&mut self.fonts, px, py).is_some() => {
                    CursorIcon::Pointer
                }
                _ => CursorIcon::Text,
            }
        } else {
            CursorIcon::Default
        };
        if cursor != self.cursor
            && let Some(screen) = &self.screen
        {
            screen.window.set_cursor(cursor);
            self.cursor = cursor;
        }
    }

    /// The wheel with Ctrl changes the text size of the pane under the pointer.
    fn zoom_wheel(&mut self, pane: Option<Pane>, lines: f32) {
        if let Some(pane) = pane
            && lines != 0.0
            && self.dialog.is_none()
        {
            self.menu = None;
            self.zoom_by(pane, lines);
            self.redraw_later();
        }
    }

    /// The wheel or touchpad scrolls whatever is under the pointer.
    fn wheel(&mut self, pixels: f32) {
        let (x, y) = (self.pointer.0 as f32, self.pointer.1 as f32);
        if let Some(dialog) = &mut self.dialog {
            // At least one row, also for the small steps of a touchpad.
            let rows = (pixels / 20.0).abs().ceil() * pixels.signum();
            dialog.scroll(rows as isize);
            return self.redraw_later();
        }
        self.menu = None;
        let layout = self.layout();
        let lists = self.side_lists();
        // The offsets are brought within limits when drawn.
        if let Some((panel, _)) = lists.iter().find(|(_, area)| area.contains(x, y)) {
            self.sidebar.scroll[*panel as usize] += pixels;
        } else if layout.bar.contains(x, y) {
            self.strip.offset += pixels;
        } else if let Some(pane) = self.pane_at(x, y) {
            self.scroll(pane, pixels);
        }
        self.redraw_later();
    }

    /// Runs a command from a menu or a shortcut.
    fn command(&mut self, command: Command, previous: Option<Confirm>) {
        match command {
            Command::New => self.new_tab(),
            Command::OpenFile => self.open_dialog(Purpose::OpenFile),
            Command::OpenFolder => self.open_dialog(Purpose::OpenFolder),
            Command::Save => self.save(previous),
            Command::SaveAs => self.open_dialog(Purpose::SaveAs),
            Command::Reload => self.reload(previous),
            Command::CloseTab => self.close(self.active, previous),
            Command::Quit => self.exit |= self.may_quit(previous),
            Command::Undo => self.edit(Editor::undo),
            Command::Redo => self.edit(Editor::redo),
            // Cut only what has safely reached the clipboard.
            Command::Cut => {
                let writing = self.is_writing();
                let can_edit = writing || !self.view_has_focus();
                if !self.tab().disk.read_only && can_edit && self.copy() {
                    if writing {
                        self.write_deletion();
                    } else {
                        self.edit(Editor::delete_selection);
                    }
                }
            }
            Command::Copy => {
                self.copy();
            }
            Command::Paste if self.mode() != Mode::View || self.is_writing() => self.paste(),
            Command::Paste => {}
            Command::CopyPlain => self.copy_plain(),
            Command::Format(format) => self.switch_format(format),
            Command::SelectAll if self.view_has_focus() && !self.is_writing() => {
                self.tab_mut().view.select_all()
            }
            Command::SelectAll => self.travel(Editor::select_all),
            Command::Find => self.open_find(false),
            Command::Replace => self.open_find(true),
            Command::FindNext => self.find_step(true),
            Command::FindPrevious => self.find_step(false),
            Command::FindInFolder => self.open_folder_find(),
            Command::FindFile => self.find_file(),
            Command::Documents => {
                let all = self.sidebar.shown == Listed::All;
                self.sidebar.shown = if all { Listed::Documents } else { Listed::All };
                self.memory.documents = Some(all);
                self.sidebar.refresh();
            }
            Command::Preview => self.set_mode(Mode::View),
            Command::Split => self.set_mode(Mode::Split),
            Command::Source => self.set_mode(Mode::Source),
            Command::LineBreaks => {
                let shown = !self.keeps_line_breaks();
                self.memory.line_breaks = Some(shown);
                // Other tabs follow when they are shown.
                let tab = self.tab_mut();
                tab.view.set_line_breaks(shown && !tab.help);
            }
            Command::SyntaxColors => {
                self.memory.colors = Some(!self.shows_colors());
                self.apply_colors();
            }
            Command::Sidebar => self.sidebar.visible = !self.sidebar.visible,
            Command::Files => (self.sidebar.visible, self.sidebar.panel) = (true, Panel::Files),
            Command::Outline => {
                (self.sidebar.visible, self.sidebar.outline) = (true, true);
                self.tab_mut().refresh_view();
            }
            Command::Theme => {
                self.toggle_theme();
                self.memory.dark = Some(self.dark);
            }
            Command::UseTheme(theme) => self.use_theme(theme),
            Command::OpenRecent => self.open_dialog(Purpose::Recent),
            Command::ZoomIn => self.zoom_by(self.focused_pane(), 1.0),
            Command::ZoomOut => self.zoom_by(self.focused_pane(), -1.0),
            Command::ZoomReset => self.set_zoom(self.focused_pane(), 1.0),
            Command::CodeFont => self.open_dialog(Purpose::CodeFont),
            Command::Target(what) => self.on_target(what, previous),
            Command::Help => self.show_help(),
            Command::Report => self.show_report(),
        }
    }

    /// Shows a tab made with `next_id`, in place of the start screen or behind the current one.
    fn add_tab(&mut self, tab: Tab) {
        self.next_id += 1;
        // An empty new text is kept; the start screen gives way.
        if self.tab().is_placeholder() && self.tab().welcome {
            self.tabs[self.active] = tab;
            self.activate(self.active);
        } else {
            self.tabs.insert(self.active + 1, tab);
            self.activate(self.active + 1);
        }
    }

    /// Opens an empty text and lets the user type.
    fn new_tab(&mut self) {
        self.add_tab(Tab::new(self.next_id, None, Loaded::default()));
        if self.mode() == Mode::View {
            self.start_writing();
        }
    }

    /// Shows the help in its tab, always formatted.
    fn show_help(&mut self) {
        match self.tabs.iter().position(|tab| tab.help) {
            Some(index) => self.activate(index),
            None => self.add_tab(Tab::help(self.next_id)),
        }
        if self.mode() == Mode::Source {
            self.set_mode(Mode::View);
        }
    }

    /// Shows the measurements so far in a new tab.
    fn show_report(&mut self) {
        let mut facts = Vec::new();
        if let Some(screen) = &self.screen {
            let window = &screen.window;
            let (size, scale) = (window.inner_size(), window.scale_factor());
            let size = format!("{} x {} pixels, scale {scale}", size.width, size.height);
            facts.push(("Window", size));
            let screens = window.available_monitors().map(|monitor| {
                let (size, scale) = (monitor.size(), monitor.scale_factor());
                let rate = monitor.refresh_rate_millihertz().unwrap_or(0) / 1000;
                format!("{} x {}, scale {scale}, {rate} Hz", size.width, size.height)
            });
            facts.push(("Screens", screens.collect::<Vec<_>>().join("; ")));
            if cfg!(target_os = "linux") {
                let wayland = window.outer_position().is_err();
                let name = if wayland { "Wayland" } else { "X11" };
                facts.push(("Display", name.to_owned()));
            }
        }
        let mode = match self.mode() {
            Mode::View => "preview",
            Mode::Split => "split",
            Mode::Source => "source",
        };
        facts.push(("View", mode.to_owned()));
        let sizes = (self.zoom, self.source_zoom);
        facts.push((
            "Text sizes",
            format!("{:.2}, source {:.2}", sizes.0, sizes.1),
        ));
        let texts = self.tabs.iter().filter(|tab| !tab.waiting && !tab.help);
        let texts = texts.map(|tab| {
            let (bytes, lines) = (tab.editor.text().len(), tab.editor.line_count());
            format!("{bytes} bytes in {lines} lines")
        });
        facts.push(("Open texts", texts.collect::<Vec<_>>().join("; ")));
        facts.push(("Fonts", self.fonts.db().len().to_string()));
        let crash = self.memory_path.as_ref().map(|p| p.with_file_name(CRASH));
        let loaded = Loaded {
            text: report::text(&facts, &self.log, crash.as_deref()),
            ..Loaded::default()
        };
        self.add_tab(Tab::new(self.next_id, None, loaded));
        self.say("Nothing was sent  •  Ctrl+S saves the report; Ctrl+A, Ctrl+C copies it");
    }

    /// What the held modifier keys mean.
    fn held(&self) -> Held {
        Held::new(self.modifiers)
    }

    /// Shortcuts that work everywhere. False if the key is none of them.
    fn shortcut(&mut self, key: &Key, letter: &str, previous: Option<Confirm>) -> bool {
        let command = self.held().command();
        // Together with the command key only on a Mac.
        let option = self.modifiers.alt_key();
        let shift = self.modifiers.shift_key();
        let tabs = self.tabs.len();
        // These keys belong to a text field that has the focus.
        let in_text = self.finder.focus.is_none();
        let in_view = in_text && self.mode() == Mode::View;
        let found = match (key, letter) {
            (Key::Named(NamedKey::F1), _) => Command::Help,
            (Key::Named(NamedKey::F5), _) => Command::Reload,
            (Key::Named(NamedKey::F3), _) if shift => Command::FindPrevious,
            (Key::Named(NamedKey::F3), _) => Command::FindNext,
            (Key::Named(NamedKey::Tab | NamedKey::PageDown | NamedKey::PageUp), _)
                if !self.held().tabs() =>
            {
                return false;
            }
            (Key::Named(NamedKey::Tab), _) => {
                self.switch_recent(shift);
                return true;
            }
            (Key::Named(NamedKey::PageDown), _) => {
                self.activate((self.active + 1) % tabs);
                return true;
            }
            (Key::Named(NamedKey::PageUp), _) => {
                self.activate((self.active + tabs - 1) % tabs);
                return true;
            }
            _ if !command => return false,
            (_, "f") if option => Command::Replace,
            _ if option => return false,
            (_, "g") if keys::MAC && shift => Command::FindPrevious,
            (_, "g") if keys::MAC => Command::FindNext,
            (_, "n") => Command::New,
            (_, "o") if shift => Command::OpenFolder,
            (_, "o") => Command::OpenFile,
            (_, "r") => Command::OpenRecent,
            (_, "s") if shift => Command::SaveAs,
            (_, "s") => Command::Save,
            (_, "q") => Command::Quit,
            (_, "w") => Command::CloseTab,
            (_, "f") if shift => Command::FindInFolder,
            (_, "f") => Command::Find,
            (_, "h") => Command::Replace,
            (_, "t") => Command::FindFile,
            (_, "e") => {
                self.toggle_mode();
                return true;
            }
            (_, "p") if self.mode() == Mode::Split => Command::Source,
            (_, "p") => Command::Split,
            (_, "j") => Command::Sidebar,
            (_, "b") if in_text => Command::Format(Format::Bold),
            (_, "i") if in_text => Command::Format(Format::Italic),
            (_, "`") if in_text => Command::Format(Format::Code),
            (_, "z") if in_view && shift => Command::Redo,
            (_, "z") if in_view => Command::Undo,
            (_, "y") if in_view => Command::Redo,
            (_, "d") => Command::Theme,
            (_, "+" | "=") => Command::ZoomIn,
            (_, "-") => Command::ZoomOut,
            (_, "0") => Command::ZoomReset,
            _ => return false,
        };
        self.command(found, previous);
        true
    }

    /// A key was pressed. Whatever is on top gets it first: menu, dialog, shortcuts, find bar,
    /// text.
    fn key(&mut self, key: &Key, text: Option<&str>) {
        if matches!(
            key,
            Key::Named(
                NamedKey::Shift
                    | NamedKey::Control
                    | NamedKey::Alt
                    | NamedKey::AltGraph
                    | NamedKey::Super
            )
        ) {
            return;
        }
        // Moving through a menu is not yet another request.
        if self.menu.is_some() {
            return self.menu_key(key);
        }
        if self.dialog.is_none() && *key == Key::Named(NamedKey::F10) {
            self.menu = Some(menu::Open {
                selected: Some(0),
                ..menu::Open::new(0)
            });
            return;
        }
        // The field can be hidden while it has the focus.
        if self.finder.focus == Some(Input::Names) && !self.sidebar.shows(Panel::Files) {
            self.finder.focus = None;
        }
        let previous = self.confirm.take();
        self.message = None;
        let letter = match key.as_ref() {
            Key::Character(c) => c.to_lowercase(),
            _ => String::new(),
        };
        if self.dialog.is_none() && self.shortcut(key, &letter, previous) {
            return;
        }
        let writing = self.is_writing();
        let in_field = self.dialog.is_some() || self.finder.focus.is_some();
        let formatted = self.mode() == Mode::View && !in_field;
        let (key, command) = self.held().read(key, formatted, writing);
        let key = &key;
        if self.dialog.is_some() {
            self.dialog_key(key, text, &letter, command);
        } else {
            if self.finder.focus == Some(Input::Names) {
                self.names_key(key, text, &letter, command);
            } else if self.finder.focus.is_some() {
                self.find_key(key, text, &letter, command);
            } else if self.finder.open && *key == Key::Named(NamedKey::Escape) {
                self.close_find();
            } else if writing {
                self.write_key(key, text, &letter, command);
            } else if self.mode() == Mode::View {
                self.view_key(key, &letter, command);
            } else {
                self.source_key(key, text, &letter, command);
            }
        }
    }

    /// Keys while a menu is open.
    fn menu_key(&mut self, key: &Key) {
        let Some(mut open) = self.menu else {
            return;
        };
        let menus = MENUS.len();
        match key {
            Key::Named(NamedKey::ArrowDown) => open.step(true),
            Key::Named(NamedKey::ArrowUp) => open.step(false),
            Key::Named(NamedKey::ArrowRight | NamedKey::ArrowLeft) if open.context.is_none() => {
                let right = *key == Key::Named(NamedKey::ArrowRight);
                open.menu = (open.menu + if right { 1 } else { menus - 1 }) % menus;
                open.selected = Some(0);
            }
            Key::Named(NamedKey::Enter) => {
                self.menu = None;
                if let Some(command) = open.command() {
                    let previous = self.confirm.take();
                    self.message = None;
                    self.command(command, previous);
                }
                return;
            }
            Key::Named(NamedKey::Escape | NamedKey::F10) => {
                self.menu = None;
                return;
            }
            _ => {}
        }
        self.menu = Some(open);
    }

    /// The editor behind a text field.
    fn field(&mut self, input: Input) -> Option<&mut Editor> {
        match input {
            Input::Dialog => self.dialog.as_mut().map(|d| &mut d.input),
            Input::Find => Some(&mut self.finder.find),
            Input::Replace => Some(&mut self.finder.replace),
            Input::Names => Some(&mut self.sidebar.names.input),
        }
    }

    /// Editing keys of a one-line field; true if its text changed.
    fn edit_field(
        &mut self,
        input: Input,
        key: &Key,
        text: Option<&str>,
        letter: &str,
        command: bool,
    ) -> bool {
        let types = self.held().types();
        let shift = self.modifiers.shift_key();
        let pasted = (command && letter == "v") || (shift && *key == Key::Named(NamedKey::Insert));
        let pasted = pasted.then(|| {
            let content = self.clipboard().and_then(|c| c.get_text().ok());
            content.unwrap_or_default().replace(['\r', '\n'], " ")
        });
        if command && (letter == "c" || letter == "x") {
            let Some(selected) = self.field(input).map(|f| f.selected().to_owned()) else {
                return false;
            };
            let copied = !selected.is_empty()
                && self
                    .clipboard()
                    .is_some_and(|c| c.set_text(selected).is_ok());
            if !copied || letter == "c" {
                return false;
            }
        }
        let Some(field) = self.field(input) else {
            return false;
        };
        let before = field.revision();
        match key {
            _ if pasted.is_some() => field.paste(pasted.as_deref().unwrap_or_default()),
            Key::Named(NamedKey::ArrowLeft) if command => field.word_left(shift),
            Key::Named(NamedKey::ArrowRight) if command => field.word_right(shift),
            Key::Named(NamedKey::ArrowLeft) => field.left(shift),
            Key::Named(NamedKey::ArrowRight) => field.right(shift),
            Key::Named(NamedKey::Home) => field.set_cursor(0, shift),
            Key::Named(NamedKey::End) => field.set_cursor(field.text().len(), shift),
            Key::Named(NamedKey::Backspace) => field.backspace(command),
            Key::Named(NamedKey::Delete) => field.delete(command),
            _ if command && letter == "a" => field.select_all(),
            _ if command && letter == "x" => field.delete_selection(),
            _ if command && (letter == "y" || (shift && letter == "z")) => field.redo(),
            _ if command && letter == "z" => field.undo(),
            _ if types => {
                if let Some(text) = text.filter(|t| !t.chars().any(char::is_control)) {
                    field.type_text(text);
                }
            }
            _ => {}
        }
        field.revision() != before
    }

    /// Keys while a dialog is open.
    fn dialog_key(&mut self, key: &Key, text: Option<&str>, letter: &str, command: bool) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        match key {
            Key::Named(NamedKey::Escape) => self.dialog = None,
            Key::Named(NamedKey::ArrowDown) => dialog.select(true),
            Key::Named(NamedKey::ArrowUp) => dialog.select(false),
            Key::Named(NamedKey::Tab) => dialog.complete(),
            Key::Named(NamedKey::Enter) => {
                if let Some(path) = dialog.submit() {
                    self.dialog_done(path);
                }
            }
            _ => {
                if self.edit_field(Input::Dialog, key, text, letter, command)
                    && let Some(dialog) = &mut self.dialog
                {
                    dialog.update();
                }
            }
        }
    }

    /// Keys while a field of the find bar has the focus.
    fn find_key(&mut self, key: &Key, text: Option<&str>, letter: &str, command: bool) {
        let Some(input) = self.finder.focus else {
            return;
        };
        let option = self.held().option();
        let shift = self.modifiers.shift_key();
        match key {
            Key::Named(NamedKey::Escape) => self.close_find(),
            Key::Named(NamedKey::Tab) if self.finder.replacing => {
                self.finder.focus = Some(if input == Input::Find {
                    Input::Replace
                } else {
                    Input::Find
                });
            }
            Key::Named(NamedKey::Enter) if command => self.replace_all(),
            Key::Named(NamedKey::Enter) if input == Input::Replace => self.replace_one(),
            Key::Named(NamedKey::Enter) if self.finder.folder => self.search_folder(),
            Key::Named(NamedKey::Enter) => self.find_step(!shift),
            _ if option && letter == "c" => self.toggle_option(Toggle::Case),
            _ if option && letter == "w" => self.toggle_option(Toggle::Word),
            _ if option && letter == "r" => self.toggle_option(Toggle::Regex),
            _ => {
                if self.edit_field(input, key, text, letter, command) && input == Input::Find {
                    self.pattern_changed();
                }
            }
        }
    }

    /// Keys in the formatted text.
    fn view_key(&mut self, key: &Key, letter: &str, command: bool) {
        self.sync();
        let line = 48.0 * self.zoom;
        let page = self.tab().view.page();
        let shift = self.modifiers.shift_key();
        match key.as_ref() {
            Key::Named(NamedKey::BrowserBack) => self.back(),
            _ if command && letter == "a" => self.tab_mut().view.select_all(),
            _ if command && shift && letter == "c" => self.copy_plain(),
            _ if command && (letter == "c" || *key == Key::Named(NamedKey::Insert)) => {
                self.copy();
            }
            _ if command => {}
            Key::Named(NamedKey::ArrowDown) => self.scroll(Pane::View, line),
            Key::Named(NamedKey::ArrowUp) => self.scroll(Pane::View, -line),
            Key::Named(NamedKey::PageDown) => self.scroll(Pane::View, page),
            Key::Named(NamedKey::PageUp) => self.scroll(Pane::View, -page),
            Key::Named(NamedKey::Space) => {
                self.scroll(Pane::View, if shift { -page } else { page });
            }
            Key::Named(NamedKey::Home) => self.tab_mut().view.home(),
            Key::Named(NamedKey::End) => {
                let tab = &mut self.tabs[self.active];
                tab.view.end(&mut self.fonts);
            }
            Key::Named(NamedKey::Escape) => self.tab_mut().view.clear_selection(),
            _ => {}
        }
    }

    /// Keys in the source.
    fn source_key(&mut self, key: &Key, text: Option<&str>, letter: &str, command: bool) {
        // Keys belong to the input method while it is composing.
        if !self.tab().source.preedit.is_empty() {
            return;
        }
        let shift = self.modifiers.shift_key();
        let page = self.tab().source.page_lines();
        if let Key::Named(key) = *key {
            match key {
                NamedKey::ArrowLeft if command => return self.travel(|e| e.word_left(shift)),
                NamedKey::ArrowRight if command => return self.travel(|e| e.word_right(shift)),
                NamedKey::ArrowLeft => return self.travel(|e| e.left(shift)),
                NamedKey::ArrowRight => return self.travel(|e| e.right(shift)),
                NamedKey::ArrowUp => return self.vertical(-1, shift),
                NamedKey::ArrowDown => return self.vertical(1, shift),
                NamedKey::PageUp => return self.vertical(-page, shift),
                NamedKey::PageDown => return self.vertical(page, shift),
                NamedKey::Home if command => return self.travel(|e| e.set_cursor(0, shift)),
                NamedKey::End if command => {
                    return self.travel(|e| e.set_cursor(e.text().len(), shift));
                }
                NamedKey::Home => return self.line_end(false, shift),
                NamedKey::End => return self.line_end(true, shift),
                NamedKey::Backspace => return self.edit(|e| e.backspace(command)),
                NamedKey::Delete => return self.edit(|e| e.delete(command)),
                NamedKey::Enter if self.tab().kind == Kind::Text => {
                    return self.edit(Editor::new_line);
                }
                NamedKey::Enter => return self.edit(Editor::enter),
                NamedKey::Tab => return self.edit(|e| e.indent(shift)),
                NamedKey::Escape => return self.travel(|e| e.set_cursor(e.cursor(), false)),
                NamedKey::Insert if command => {
                    self.copy();
                    return;
                }
                NamedKey::Insert if shift => return self.paste(),
                _ => {}
            }
        }
        if command {
            match letter {
                "a" => self.command(Command::SelectAll, None),
                "c" => self.command(Command::Copy, None),
                "x" => self.command(Command::Cut, None),
                "v" => self.paste(),
                "z" if shift => self.edit(Editor::redo),
                "z" => self.edit(Editor::undo),
                "y" => self.edit(Editor::redo),
                _ => {}
            }
        } else if self.held().types()
            && let Some(text) = text
            && !text.chars().any(char::is_control)
        {
            self.edit(|e| e.type_text(text));
        }
    }

    /// Input methods are wanted wherever text can be typed.
    fn update_ime(&self) {
        if let Some(screen) = &self.screen {
            let typing = self.dialog.is_some()
                || self.finder.focus.is_some()
                || self.mode() != Mode::View
                || self.is_writing();
            screen.window.set_ime_allowed(typing);
        }
    }

    /// Text from an input method, for example for Chinese or for dead keys.
    fn input_method(&mut self, ime: Ime) {
        let field = if self.dialog.is_some() {
            Some(Input::Dialog)
        } else {
            self.finder.focus
        };
        if let Some(input) = field {
            if let Ime::Commit(text) = ime {
                if let Some(field) = self.field(input) {
                    field.type_text(&text);
                }
                match (&mut self.dialog, input) {
                    (Some(dialog), _) => dialog.update(),
                    (None, Input::Find) => self.pattern_changed(),
                    (None, Input::Names) => self.sidebar.names.search(),
                    (None, _) => {}
                }
                self.redraw_later();
            }
            return;
        }
        if self.mode() == Mode::View {
            if self.is_writing() {
                let tab = self.tab_mut();
                tab.view.set_preedit(match &ime {
                    Ime::Preedit(text, _) => text.clone(),
                    _ => String::new(),
                });
                if let Ime::Commit(text) = ime {
                    (self.message, self.confirm) = (None, None);
                    self.write_text(&text);
                }
                self.redraw_later();
            }
            return;
        }
        match ime {
            Ime::Preedit(text, _) => self.tab_mut().source.preedit = text,
            Ime::Commit(text) => {
                self.tab_mut().source.preedit.clear();
                self.message = None;
                self.confirm = None;
                self.edit(|e| e.type_text(&text));
            }
            Ime::Enabled => {}
            Ime::Disabled => self.tab_mut().source.preedit.clear(),
        }
        let tab = self.tab_mut();
        let line = tab.editor.line_of(tab.editor.cursor());
        tab.source.invalidate(line);
        self.redraw_later();
    }

    /// Prints the measurements for `--timing`.
    fn report_timing(&self) {
        let elapsed = self.started.elapsed();
        let memory = report::memory().unwrap_or_else(|| "unknown".to_owned());
        println!("first frame after {elapsed:.1?}, memory {memory}");
    }
}

impl ApplicationHandler for App {
    /// An image is ready, or files were dropped under Wayland.
    fn user_event(&mut self, _: &ActiveEventLoop, (): ()) {
        #[cfg(target_os = "linux")]
        while let Some(path) = self.drops.as_ref().and_then(|d| d.paths.try_recv().ok()) {
            self.dropped(path);
        }
        self.redraw_later();
    }

    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        match self.open(events) {
            Ok(screen) => self.screen = Some(screen),
            Err(error) => {
                self.error = Some(error);
                events.exit();
            }
        }
    }

    /// The program ends. If that is not the user's answer to `may_quit`, as when a Mac quits it
    /// from the Dock, the unsaved texts are there again at the next start.
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.note_frame();
        #[cfg(target_os = "linux")]
        if let Some(drops) = self.drops.take() {
            drops.stop();
        }
        if !self.exit {
            self.write_copies();
            self.store_memory();
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let begun = Instant::now();
        let copy_due = self.tend_copies();
        let watch_due = self.tend_watch();
        let tree_due = self.tend_tree();
        self.log.add(Work::Background, begun.elapsed());
        if self.preview_due.is_some_and(|due| Instant::now() >= due) {
            self.redraw_later();
        }
        let preview_due = self.preview_due.filter(|&due| Instant::now() < due);
        let tip_due = self.tend_tip();
        let next = [preview_due, copy_due, watch_due, tree_due, tip_due]
            .into_iter()
            .flatten()
            .min();
        events.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let work = match event {
            // Frames are measured in their parts.
            WindowEvent::RedrawRequested => return self.handle(events, event),
            WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_) => Work::Key,
            WindowEvent::MouseInput { .. } => Work::Click,
            WindowEvent::MouseWheel { .. } => Work::Wheel,
            WindowEvent::CursorMoved { .. } => Work::Pointer,
            _ => Work::Other,
        };
        let begun = self.log.begin(work);
        self.handle(events, event);
        self.log.end(work, begun);
    }
}

impl App {
    /// Handles what happened to the window.
    fn handle(&mut self, events: &ActiveEventLoop, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                let previous = self.confirm.take();
                (self.menu, self.dialog) = (None, None);
                self.command(Command::Quit, previous);
                self.redraw_later();
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.redraw() {
                    self.error = Some(error);
                    events.exit();
                } else if self.args.timing {
                    self.report_timing();
                    events.exit();
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(screen) = self.screen.take() {
                    self.resized(&screen);
                    self.screen = Some(screen);
                }
                self.redraw_later();
            }
            WindowEvent::Focused(true) => {
                self.check_disk();
                self.redraw_later();
            }
            WindowEvent::ModifiersChanged(modifiers) => self.hold(modifiers.state()),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                #[cfg(target_os = "macos")]
                if self.held().command()
                    && !self.modifiers.alt_key()
                    && system_key(events, self.screen.as_ref(), &event.logical_key)
                {
                    return;
                }
                self.hide_tip();
                self.key(&event.logical_key, event.text.as_deref());
                self.update_ime();
                self.redraw_later();
            }
            WindowEvent::Ime(ime) => self.input_method(ime),
            WindowEvent::MouseWheel { delta, .. } => {
                let (lines, pixels) = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => (lines, None),
                    MouseScrollDelta::PixelDelta(p) => (p.y as f32 / WHEEL_LINE, Some(-p.y as f32)),
                };
                let pane = self.pane_at(self.pointer.0 as f32, self.pointer.1 as f32);
                if self.held().command() {
                    self.zoom_wheel(pane, lines);
                } else {
                    let zoom = pane.map_or(1.0, |pane| self.zoom_of(pane));
                    self.wheel(pixels.unwrap_or(-lines * WHEEL_LINE * zoom));
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = (position.x, position.y);
                self.moved();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    self.press();
                    self.update_ime();
                }
                ElementState::Released => self.release(),
            },
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Middle,
                ..
            } => self.middle_press(),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => self.right_press(),
            WindowEvent::CursorLeft { .. } => self.hide_tip(),
            // One event per file.
            WindowEvent::DroppedFile(path) => self.dropped(path),
            _ => {}
        }
        if self.exit {
            events.exit();
        }
    }
}
