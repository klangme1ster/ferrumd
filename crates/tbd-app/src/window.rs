//! Window, input and presentation. Redraws only on events and on changes of the shown file
//! or the file tree, which are looked for every second or few seconds; an idle app uses next to no CPU.

mod dialog;
mod finding;
mod menu;
mod safety;

use std::error::Error;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use cosmic_text::{FontSystem, SwashCache};
use tbd_editor::Editor;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Theme as SystemTheme, Window, WindowId};

use crate::canvas::{Canvas, Rect};
use crate::chrome::{self, Action, Hits, Labels, Pen};
use crate::file::{self, Loaded, SaveError};
use crate::links::{self, Target};
use crate::recovery::Recovery;
use crate::sidebar::{Panel, Sidebar};
use crate::state::{self, State};
use crate::tab::{Mode, Tab, identity};
use crate::{Args, load};

use self::dialog::{Dialog, Purpose};
use self::finding::FindBar;
pub use self::finding::Toggle;
use self::menu::MENUS;

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Pointer movement that turns a click into a drag.
const DRAG_DISTANCE: f64 = 4.0;
/// Texts up to this size are formatted again with every change in split mode.
const LIVE_PREVIEW_LIMIT: usize = 200_000;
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
    /// In a text field whose text begins at this x.
    Field(Input, f32),
}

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
    SelectAll,
    Find,
    Replace,
    FindNext,
    FindPrevious,
    FindInFolder,
    Preview,
    Split,
    Source,
    Sidebar,
    Files,
    Outline,
    Theme,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

/// A one-line text field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Dialog,
    Find,
    Replace,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Pane {
    Source,
    View,
}

struct Screen {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

pub struct App {
    started: Instant,
    args: Args,
    /// Never empty.
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    mode: Mode,
    /// The pane that was clicked last; matters in split mode.
    focus: Pane,
    sidebar: Sidebar,
    menu: Option<menu::Open>,
    dialog: Option<Dialog>,
    finder: FindBar,
    /// Set when the program should end.
    exit: bool,
    /// Recently used files and the settings, and where they are kept between runs. Nothing
    /// is stored without a path, as in tests and for screenshots.
    memory: State,
    memory_path: Option<PathBuf>,
    /// Copies of unsaved texts; not kept in tests and for screenshots.
    recovery: Option<Recovery>,
    copy_due: Option<Instant>,
    /// The tab whose file is watched and its size and time of change when last looked at.
    watched: Option<(u64, Option<(u64, SystemTime)>)>,
    watch_due: Instant,
    tree_due: Instant,
    dark: bool,
    hits: Hits,
    labels: Labels,
    message: Option<String>,
    confirm: Option<Confirm>,
    fonts: FontSystem,
    swash: SwashCache,
    screen: Option<Screen>,
    modifiers: ModifiersState,
    zoom: f32,
    /// Logical width of the sidebar.
    sidebar_width: f32,
    /// Share of the source pane in split mode.
    split: f32,
    /// Size and scale factor of the window, or of the image without a window.
    size: (u32, u32),
    scale_factor: f32,
    pointer: (f64, f64),
    drag: Drag,
    last_click: Option<(Instant, f64, f64)>,
    cursor: CursorIcon,
    title: String,
    /// Opened on the first use and kept, because on X11 the copying program serves the text.
    clipboard: Option<arboard::Clipboard>,
    /// Files and positions to return to with Alt+Left.
    history: Vec<(Option<PathBuf>, (usize, f32))>,
    /// When a long text is formatted again in split mode.
    preview_due: Option<Instant>,
    /// Where the input method shows its candidates.
    ime_area: Option<(f32, f32, f32)>,
    error: Option<Box<dyn Error>>,
}

pub fn run(
    started: Instant,
    args: Args,
    loaded: Loaded,
    fonts: JoinHandle<FontSystem>,
) -> Result<(), Box<dyn Error>> {
    let events = EventLoop::new()?;
    events.set_control_flow(ControlFlow::Wait);
    let fonts = fonts.join().map_err(|_| "loading the fonts failed")?;
    let mut app = App::new(started, args, loaded, fonts);
    // Measurements must not depend on, or change, what the user did before.
    if !app.args.timing
        && let Some(path) = state::default_path()
    {
        let copies = path.with_file_name("recovery");
        app.restore_memory(path);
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

impl App {
    /// `loaded` is the content of the first file, or the start screen.
    pub fn new(started: Instant, args: Args, loaded: Loaded, fonts: FontSystem) -> App {
        let first = args.files.first().cloned();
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
        sidebar.set_root(identity(&folder.unwrap_or_else(|| PathBuf::from("."))));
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
            dialog: None,
            finder: FindBar::default(),
            exit: false,
            memory: State::default(),
            memory_path: None,
            recovery: None,
            copy_due: None,
            watched: None,
            watch_due: Instant::now(),
            tree_due: Instant::now(),
            dark: args.dark,
            hits: Hits::default(),
            labels: Labels::default(),
            message: None,
            confirm: None,
            args,
            fonts,
            swash: SwashCache::new(),
            screen: None,
            modifiers: ModifiersState::empty(),
            zoom: 1.0,
            sidebar_width: chrome::SIDEBAR_WIDTH,
            split: 0.5,
            size: (1000, 800),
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
        app.size = app.args.size;
        app.tabs[0].welcome = app.tabs[0].file.is_none();
        for file in others {
            app.add_argument(file);
        }
        app.activate(0);
        app.message = if is_new {
            Some("New file".to_owned())
        } else if app.tab().disk.read_only {
            Some("Not valid UTF-8: read-only".to_owned())
        } else {
            app.message.take()
        };
        app
    }

    /// Another file named on the command line; like the first one it may be a new file.
    fn add_argument(&mut self, file: PathBuf) {
        let wanted = Some(identity(&file));
        if self
            .tabs
            .iter()
            .any(|t| t.file.as_deref().map(identity) == wanted)
        {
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
        self.dark |= memory.dark == Some(true);
        if let Some(sidebar) = memory.sidebar {
            self.sidebar.visible |= sidebar;
        }
        self.sidebar_width = memory.sidebar_width.unwrap_or(self.sidebar_width);
        self.split = memory.split.unwrap_or(self.split);
        self.zoom = memory.zoom.unwrap_or(self.zoom);
        self.memory = memory;
        let dark = self.dark;
        self.tab_mut().view.set_dark(dark);
        for file in self.tabs.iter().filter_map(|t| t.file.as_deref()) {
            if file.exists() {
                self.memory.remember(identity(file));
            }
        }
    }

    fn store_memory(&mut self) {
        let Some(path) = &self.memory_path else {
            return;
        };
        self.memory.sidebar = Some(self.sidebar.visible);
        self.memory.sidebar_width = Some(self.sidebar_width);
        self.memory.split = Some(self.split);
        self.memory.zoom = Some(self.zoom);
        // Forgetting the history is no reason to disturb anyone.
        let _ = self.memory.save(path);
    }

    /// Notes a file that was opened or saved.
    fn remember(&mut self, file: &std::path::Path) {
        self.memory.remember(identity(file));
        self.store_memory();
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    fn current_title(&self) -> String {
        let tab = self.tab();
        let marker = if tab.editor.is_modified() { "• " } else { "" };
        match &tab.file {
            Some(_) => format!("{marker}{} – tbd", tab.name()),
            None => format!("{marker}tbd"),
        }
    }

    fn scale(&self) -> f32 {
        self.scale_factor * self.zoom
    }

    fn window_size(&self) -> (f32, f32) {
        let (width, height) = self.size;
        (width as f32, height as f32)
    }

    fn layout(&self) -> Layout {
        let ((width, height), s) = (self.window_size(), self.scale());
        let status_height =
            if self.mode != Mode::View || self.message.is_some() || self.tab().foreign.is_some() {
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
        let (source, divider, view) = match self.mode {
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
        let tab = &mut self.tabs[self.active];
        if let Some(area) = layout.view {
            tab.view.resize(area.width, area.height, scale);
        }
        if let Some(area) = layout.source {
            tab.source
                .sync(&mut tab.editor, area.width, area.height, scale);
        }
    }

    /// Formats the text again where the formatted text or its headings are on screen.
    /// Long texts wait for a pause in typing.
    fn refresh_preview(&mut self) {
        let shown = self.mode == Mode::Split
            || (self.sidebar.visible && self.sidebar.panel == Panel::Outline);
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
        if self.mode == Mode::Split {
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
        if self.mode != Mode::Split {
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

    fn open(&mut self, events: &ActiveEventLoop) -> Result<Screen, Box<dyn Error>> {
        self.title = self.current_title();
        let attributes = Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(PhysicalSize::new(self.args.size.0, self.args.size.1));
        let window = Rc::new(events.create_window(attributes)?);
        let chosen = self.memory.dark.is_some();
        if !chosen && window.theme() == Some(SystemTheme::Dark) && !self.dark {
            self.toggle_theme();
        }
        window.set_ime_allowed(self.mode != Mode::View);
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window.clone())?;
        window.request_redraw();
        Ok(Screen { window, surface })
    }

    fn status_text(&self) -> String {
        if let Some(message) = &self.message {
            return message.clone();
        }
        let notice = self.tab().foreign.map(|f| f.notice());
        if self.mode == Mode::View {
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
        let mode = if self.mode == Mode::Split {
            "Split"
        } else {
            "Source"
        };
        let position = format!(
            "{mode}  •  line {}, column {}{modified}  •  Ctrl+E view",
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
        self.sync();
        let (layout, scale) = (self.layout(), self.scale());
        let status = self.status_text();
        let theme = self.tab().view.theme();
        if self.sidebar.visible && self.sidebar.panel == Panel::Outline {
            let tab = &self.tabs[self.active];
            let key = Some((tab.id, tab.view_revision));
            if self.sidebar.headings_of != key {
                self.sidebar.headings = tab.view.headings();
                self.sidebar.headings_of = key;
            }
        }
        self.hits.clear();
        self.ime_area = None;
        let tab = &mut self.tabs[self.active];
        if let Some(area) = layout.view {
            let mut pane = canvas.pane(area);
            tab.view.draw(&mut self.fonts, &mut self.swash, &mut pane);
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
            self.mode,
            // Without the sidebar the menu button lies over the tab bar.
            if layout.sidebar.is_some() {
                0.0
            } else {
                (chrome::HAMBURGER_WIDTH * scale).round()
            },
        );
        if let Some(area) = layout.sidebar {
            chrome::sidebar(
                canvas,
                &mut pen,
                &mut self.hits,
                area,
                &mut self.sidebar,
                self.tabs[self.active].file.as_deref(),
            );
        }
        if layout.status.height > 0.0 {
            chrome::status_line(canvas, &mut pen, layout.status, &status);
        }
        if self.finder.open {
            let preview = self.view_has_focus();
            let current = self.current_match();
            let mut pen = Pen {
                fonts: &mut self.fonts,
                swash: &mut self.swash,
                labels: &mut self.labels,
                theme,
                scale,
            };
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
        let checked = self.checked();
        let mut pen = Pen {
            fonts: &mut self.fonts,
            swash: &mut self.swash,
            labels: &mut self.labels,
            theme,
            scale,
        };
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
        let mut checked = vec![match self.mode {
            Mode::View => Command::Preview,
            Mode::Split => Command::Split,
            Mode::Source => Command::Source,
        }];
        if self.sidebar.visible {
            checked.push(Command::Sidebar);
            match self.sidebar.panel {
                Panel::Files => checked.push(Command::Files),
                Panel::Outline => checked.push(Command::Outline),
                Panel::Results => {}
            }
        }
        if self.dark {
            checked.push(Command::Theme);
        }
        checked
    }

    fn redraw(&mut self) -> Result<(), Box<dyn Error>> {
        // Taken out so that rendering can borrow the whole application.
        let Some(mut screen) = self.screen.take() else {
            return Ok(());
        };
        let result = self.present(&mut screen);
        self.screen = Some(screen);
        result
    }

    fn resized(&mut self, screen: &Screen) {
        let size = screen.window.inner_size();
        self.size = (size.width, size.height);
        self.scale_factor = screen.window.scale_factor() as f32;
    }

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
        let mut buffer = screen.surface.buffer_mut()?;
        let mut canvas = Canvas::new(&mut buffer, size.width as usize, size.height as usize);
        self.render(&mut canvas);
        if let Some((x, y, line)) = self.ime_area {
            screen
                .window
                .set_ime_cursor_area(PhysicalPosition::new(x, y), PhysicalSize::new(2.0, line));
        }
        screen.window.pre_present_notify();
        buffer.present()?;
        Ok(())
    }

    fn redraw_later(&mut self) {
        let title = self.current_title();
        if let Some(screen) = &self.screen {
            if title != self.title {
                screen.window.set_title(&title);
                self.title = title;
            }
            screen.window.request_redraw();
        }
    }

    fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(0.5, 3.0);
        // The cached glyph images belong to the old size.
        self.swash = SwashCache::new();
    }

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
        self.drag = Drag::None;
        self.preview_due = None;
        let (dark, mode) = (self.dark, self.mode);
        let tab = self.tab_mut();
        tab.view.set_dark(dark);
        tab.source.restyle();
        if mode != Mode::Source {
            tab.refresh_view();
        }
        self.sync();
        if self.mode == Mode::Split {
            self.follow_scroll(Pane::Source);
        }
        self.check_disk();
    }

    /// Closes a tab; true if that was the last one and the program should end.
    fn close(&mut self, index: usize, previous: Option<Confirm>) -> bool {
        let Some(tab) = self.tabs.get(index) else {
            return false;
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
                return false;
            }
        }
        if self.tabs.len() == 1 {
            return true;
        }
        self.tabs.remove(index);
        let next = if self.active > index {
            self.active - 1
        } else {
            self.active.min(self.tabs.len() - 1)
        };
        // Nothing to hide or release: the old position may now be another tab.
        self.active = next;
        self.activate(next);
        false
    }

    /// Shows a file in its tab, opening one if needed; false if that is not possible.
    fn open_file(&mut self, path: PathBuf) -> bool {
        let wanted = identity(&path);
        let open = self
            .tabs
            .iter()
            .position(|t| t.file.as_deref().map(identity) == Some(wanted.clone()));
        if let Some(index) = open {
            self.activate(index);
            self.remember(&path);
            return true;
        }
        match load(Some(&path)) {
            Ok(loaded) if loaded.stamp.is_none() => self.say("That file does not exist"),
            Ok(loaded) => {
                let read_only = loaded.read_only;
                self.remember(&path);
                let tab = Tab::new(self.next_id, Some(path), loaded);
                self.add_tab(tab);
                if read_only {
                    self.say("Not valid UTF-8: read-only");
                }
                return true;
            }
            Err(message) => self.say(message),
        }
        false
    }

    fn save(&mut self, previous: Option<Confirm>) {
        let tab = &mut self.tabs[self.active];
        let Some(path) = tab.file.clone() else {
            return self.open_dialog(Purpose::SaveAs);
        };
        if tab.disk.read_only {
            return self.say("Not saved: the file is not valid UTF-8.");
        }
        if !tab.editor.is_modified() && tab.disk.stamp.is_some() {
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
                tab.disk.stamp = Some(stamp);
                tab.foreign = None;
                tab.editor.mark_saved();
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
                let read_only = loaded.read_only;
                self.replace_content(loaded);
                if read_only {
                    self.say("Not valid UTF-8: read-only");
                }
            }
            Err(message) => self.say(message),
        }
    }

    fn follow(&mut self, link: &str) {
        let tab = self.tab();
        let here = (tab.file.clone(), tab.view.place_marker());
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

    fn go_to(&mut self, anchor: &str) -> bool {
        let tab = &mut self.tabs[self.active];
        let found = tab.view.go_to(&mut self.fonts, anchor);
        if found {
            self.follow_scroll(Pane::View);
        }
        found
    }

    fn back(&mut self) {
        let Some((file, position)) = self.history.last().cloned() else {
            return;
        };
        let there = match file {
            Some(file) if Some(&file) != self.tab().file.as_ref() => self.open_file(file),
            _ => true,
        };
        if there {
            self.history.pop();
            let tab = &mut self.tabs[self.active];
            tab.view.restore(&mut self.fonts, position);
            self.follow_scroll(Pane::View);
        }
    }

    /// Switches between source and formatted view.
    fn toggle_mode(&mut self) {
        self.set_mode(match self.mode {
            Mode::View => Mode::Source,
            Mode::Source | Mode::Split => Mode::View,
        });
    }

    /// Changes the panes, staying at the same place in the text.
    fn set_mode(&mut self, mode: Mode) {
        if mode == self.mode {
            return;
        }
        let old = self.mode;
        self.drag = Drag::None;
        self.tab_mut().source.preedit.clear();
        if old == Mode::View {
            let tab = self.tab();
            let top = tab.view.top_source();
            let moved = tab.view_mark != Some(tab.view.place_marker());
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

    fn toggle_theme(&mut self) {
        self.dark = !self.dark;
        let dark = self.dark;
        let tab = self.tab_mut();
        tab.view.set_dark(dark);
        tab.source.restyle();
    }

    /// Whether keys like Ctrl+C and Ctrl+A act on the formatted text.
    fn view_has_focus(&self) -> bool {
        match self.mode {
            Mode::View => true,
            Mode::Source => false,
            Mode::Split => self.focus == Pane::View,
        }
    }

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
        let text = if self.view_has_focus() {
            self.tab().view.selected_text()
        } else {
            Some(self.tab().editor.selected().to_owned()).filter(|t| !t.is_empty())
        };
        let Some(text) = text else {
            return false;
        };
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

    fn paste(&mut self) {
        let Some(clipboard) = self.clipboard() else {
            return;
        };
        match clipboard.get_text() {
            Ok(text) => self.edit(|editor| editor.paste(&text)),
            Err(error) => self.say(format!("Nothing to paste: {error}")),
        }
    }

    /// Runs a change of the text and keeps the cursor visible.
    fn edit(&mut self, change: impl FnOnce(&mut Editor)) {
        if self.tab().disk.read_only {
            return self.say("Not valid UTF-8: read-only");
        }
        self.focus = Pane::Source;
        change(&mut self.tab_mut().editor);
        // A long text is formatted when typing pauses, not between keys.
        self.preview_due = None;
        self.tab_mut().source.forget_column();
        self.reveal();
    }

    fn reveal(&mut self) {
        self.sync();
        let theme = self.tab().view.theme();
        let tab = &mut self.tabs[self.active];
        tab.source
            .reveal_cursor(&mut self.fonts, &tab.editor, theme);
        if self.mode == Mode::Split {
            self.follow_cursor();
        }
    }

    /// Moves the cursor horizontally or by words.
    fn travel(&mut self, motion: impl FnOnce(&mut Editor)) {
        self.focus = Pane::Source;
        motion(&mut self.tab_mut().editor);
        self.tab_mut().source.forget_column();
        self.reveal();
    }

    fn vertical(&mut self, steps: isize, extend: bool) {
        self.focus = Pane::Source;
        self.sync();
        let theme = self.tab().view.theme();
        let tab = &mut self.tabs[self.active];
        tab.source
            .move_vertical(&mut self.fonts, &mut tab.editor, theme, steps, extend);
        self.reveal();
    }

    fn line_end(&mut self, to_end: bool, extend: bool) {
        self.focus = Pane::Source;
        self.sync();
        let theme = self.tab().view.theme();
        let tab = &mut self.tabs[self.active];
        tab.source
            .move_in_line(&mut self.fonts, &mut tab.editor, theme, to_end, extend);
        self.reveal();
    }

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
                self.menu = self.menu.is_none().then_some(menu::Open {
                    menu: 0,
                    selected: None,
                });
            }
            Action::Menu(menu) => {
                self.menu = Some(menu::Open {
                    menu,
                    selected: None,
                });
            }
            Action::Entry(command, _) => {
                self.menu = None;
                self.command(command, previous);
            }
            Action::Field(input, left) => {
                if input != Input::Dialog {
                    self.finder.focus = Some(input);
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
            Action::Tab(index) => self.activate(index),
            Action::Close(index) => self.exit |= self.close(index, previous),
            Action::Files => self.sidebar.panel = Panel::Files,
            Action::Results => self.sidebar.panel = Panel::Results,
            Action::Hit(index) => self.open_hit(index),
            Action::Outline => {
                self.sidebar.panel = Panel::Outline;
                self.tab_mut().refresh_view();
            }
            Action::File(index) => {
                let Some(entry) = self.sidebar.entries.get(index) else {
                    return;
                };
                if entry.folder {
                    self.sidebar.toggle(index);
                } else {
                    self.open_file(entry.path.clone());
                }
            }
            Action::Heading(index) => {
                if let Some(&(_, _, at)) = self.sidebar.headings.get(index) {
                    self.show_heading(at);
                }
            }
        }
    }

    fn show_heading(&mut self, at: usize) {
        let tab = &mut self.tabs[self.active];
        let at = at.min(tab.editor.text().len());
        if self.mode == Mode::View {
            tab.view.show_source(at);
            return;
        }
        tab.editor.set_cursor(at, false);
        tab.source.show_line(tab.editor.line_of(at));
        tab.source.forget_column();
        self.focus = Pane::Source;
        self.follow_scroll(Pane::Source);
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
        // Mostly to the right of the line: the scrollbar of the source is to its left.
        layout.divider.and_then(|line| {
            let near = x >= line.x - 1.0 && x < line.x + 6.0 * s;
            (near && y >= line.y && y < line.y + line.height).then_some(Drag::Divider)
        })
    }

    fn drag_edge(&mut self, edge: Drag) {
        let (layout, s) = (self.layout(), self.scale());
        let x = self.pointer.0 as f32;
        match edge {
            Drag::SidebarEdge => self.sidebar_width = (x / s).clamp(140.0, 600.0),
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

    fn press(&mut self) {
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
        match pane {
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

    /// A middle click closes the tab under the pointer.
    fn middle_press(&mut self) {
        if self.menu.is_some() || self.dialog.is_some() {
            return;
        }
        let (x, y) = self.pointer;
        let previous = self.confirm.take();
        if let Some(Action::Tab(index) | Action::Close(index)) = self.hits.at(x as f32, y as f32) {
            self.message = None;
            self.exit |= self.close(index, previous);
            self.redraw_later();
        }
    }

    fn release(&mut self) {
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
        self.drag = Drag::None;
    }

    fn moved(&mut self) {
        let (x, y) = self.pointer;
        let pane = match self.drag {
            Drag::Scrollbar(pane) => return self.scroll_to(pane),
            edge @ (Drag::Divider | Drag::SidebarEdge) => return self.drag_edge(edge),
            Drag::Field(input, left) => {
                if let Some(at) = self.field_index(input, left)
                    && let Some(field) = self.field(input)
                {
                    field.set_cursor(at, true);
                    self.redraw_later();
                }
                return;
            }
            Drag::Pressed(px, py) if (px - x).hypot(py - y) < DRAG_DISTANCE => return,
            Drag::Pressed(..) => Pane::View,
            Drag::Selecting(pane) => pane,
            Drag::None => {
                self.hover_menu();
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

    fn update_cursor(&mut self) {
        let (x, y) = (self.pointer.0 as f32, self.pointer.1 as f32);
        let cursor = if self.edge_at(x, y).is_some() {
            CursorIcon::ColResize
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
            let tab = &mut self.tabs[self.active];
            match pane {
                Pane::View if tab.view.on_scrollbar(px) => CursorIcon::Default,
                Pane::Source if tab.source.on_scrollbar(px) => CursorIcon::Default,
                Pane::View if tab.view.link_at(&mut self.fonts, px, py).is_some() => {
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
        if layout.sidebar.is_some_and(|a| a.contains(x, y)) {
            // Clamped when drawn.
            self.sidebar.scroll[self.sidebar.panel as usize] += pixels;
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
            Command::CloseTab => self.exit |= self.close(self.active, previous),
            Command::Quit => self.exit |= self.may_quit(previous),
            Command::Undo if self.mode != Mode::View => self.edit(Editor::undo),
            Command::Redo if self.mode != Mode::View => self.edit(Editor::redo),
            Command::Undo | Command::Redo => {}
            // Cut only what has safely reached the clipboard.
            Command::Cut => {
                if !self.tab().disk.read_only && !self.view_has_focus() && self.copy() {
                    self.edit(Editor::delete_selection);
                }
            }
            Command::Copy => {
                self.copy();
            }
            Command::Paste if self.mode != Mode::View => self.paste(),
            Command::Paste => {}
            Command::SelectAll if self.view_has_focus() => self.tab_mut().view.select_all(),
            Command::SelectAll => self.travel(Editor::select_all),
            Command::Find => self.open_find(false),
            Command::Replace => self.open_find(true),
            Command::FindNext => self.find_step(true),
            Command::FindPrevious => self.find_step(false),
            Command::FindInFolder => self.open_folder_find(),
            Command::Preview => self.set_mode(Mode::View),
            Command::Split => self.set_mode(Mode::Split),
            Command::Source => self.set_mode(Mode::Source),
            Command::Sidebar => self.sidebar.visible = !self.sidebar.visible,
            Command::Files => (self.sidebar.visible, self.sidebar.panel) = (true, Panel::Files),
            Command::Outline => {
                (self.sidebar.visible, self.sidebar.panel) = (true, Panel::Outline);
                self.tab_mut().refresh_view();
            }
            Command::Theme => {
                self.toggle_theme();
                self.memory.dark = Some(self.dark);
            }
            Command::OpenRecent => self.open_dialog(Purpose::Recent),
            Command::ZoomIn => self.set_zoom(self.zoom * 1.1),
            Command::ZoomOut => self.set_zoom(self.zoom / 1.1),
            Command::ZoomReset => self.set_zoom(1.0),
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

    fn new_tab(&mut self) {
        let empty = Loaded {
            text: String::new(),
            bom: false,
            read_only: false,
            stamp: None,
        };
        self.add_tab(Tab::new(self.next_id, None, empty));
        if self.mode == Mode::View {
            self.set_mode(Mode::Source);
        }
    }

    /// Shortcuts that work everywhere. False if the key is none of them.
    fn shortcut(&mut self, key: &Key, letter: &str, previous: Option<Confirm>) -> bool {
        // Ctrl+Alt is AltGr on Windows: that types characters and is no shortcut.
        let command = self.modifiers.control_key() && !self.modifiers.alt_key();
        let shift = self.modifiers.shift_key();
        let tabs = self.tabs.len();
        let found = match (key, letter) {
            (Key::Named(NamedKey::F5), _) => Command::Reload,
            (Key::Named(NamedKey::F3), _) if shift => Command::FindPrevious,
            (Key::Named(NamedKey::F3), _) => Command::FindNext,
            _ if !command => return false,
            (Key::Named(NamedKey::Tab), _) if shift => {
                self.activate((self.active + tabs - 1) % tabs);
                return true;
            }
            (Key::Named(NamedKey::Tab | NamedKey::PageDown), _) => {
                self.activate((self.active + 1) % tabs);
                return true;
            }
            (Key::Named(NamedKey::PageUp), _) => {
                self.activate((self.active + tabs - 1) % tabs);
                return true;
            }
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
            (_, "e") => {
                self.toggle_mode();
                return true;
            }
            (_, "p") if self.mode == Mode::Split => Command::Source,
            (_, "p") => Command::Split,
            (_, "b") => Command::Sidebar,
            (_, "d") => Command::Theme,
            (_, "+" | "=") => Command::ZoomIn,
            (_, "-") => Command::ZoomOut,
            (_, "0") => Command::ZoomReset,
            _ => return false,
        };
        self.command(found, previous);
        true
    }

    fn key(&mut self, key: &Key, text: Option<&str>) {
        if matches!(
            key,
            Key::Named(NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::AltGraph)
        ) {
            return;
        }
        // Moving through a menu is not yet another request.
        if self.menu.is_some() {
            return self.menu_key(key);
        }
        if self.dialog.is_none() && *key == Key::Named(NamedKey::F10) {
            self.menu = Some(menu::Open {
                menu: 0,
                selected: Some(0),
            });
            return;
        }
        let previous = self.confirm.take();
        self.message = None;
        let letter = match key.as_ref() {
            Key::Character(c) => c.to_lowercase(),
            _ => String::new(),
        };
        let command = self.modifiers.control_key() && !self.modifiers.alt_key();
        if self.dialog.is_some() {
            self.dialog_key(key, text, &letter);
        } else if !self.shortcut(key, &letter, previous) {
            if self.finder.focus.is_some() {
                self.find_key(key, text, &letter);
            } else if self.finder.open && *key == Key::Named(NamedKey::Escape) {
                self.close_find();
            } else if self.mode == Mode::View {
                self.view_key(key, &letter, command);
            } else {
                self.source_key(key, text, &letter, command);
            }
        }
    }

    fn menu_key(&mut self, key: &Key) {
        let Some(mut open) = self.menu else {
            return;
        };
        let menus = MENUS.len();
        match key {
            Key::Named(NamedKey::ArrowDown) => open.step(true),
            Key::Named(NamedKey::ArrowUp) => open.step(false),
            Key::Named(NamedKey::ArrowRight | NamedKey::ArrowLeft) => {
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

    fn field(&mut self, input: Input) -> Option<&mut Editor> {
        match input {
            Input::Dialog => self.dialog.as_mut().map(|d| &mut d.input),
            Input::Find => Some(&mut self.finder.find),
            Input::Replace => Some(&mut self.finder.replace),
        }
    }

    /// Editing keys of a one-line field; true if its text changed.
    fn edit_field(&mut self, input: Input, key: &Key, text: Option<&str>, letter: &str) -> bool {
        let (ctrl, alt) = (self.modifiers.control_key(), self.modifiers.alt_key());
        let (command, shift) = (ctrl && !alt, self.modifiers.shift_key());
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
            _ if command && letter == "z" => field.undo(),
            _ if command && letter == "y" => field.redo(),
            _ if ctrl == alt => {
                if let Some(text) = text.filter(|t| !t.chars().any(char::is_control)) {
                    field.type_text(text);
                }
            }
            _ => {}
        }
        field.revision() != before
    }

    fn dialog_key(&mut self, key: &Key, text: Option<&str>, letter: &str) {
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
                if self.edit_field(Input::Dialog, key, text, letter)
                    && let Some(dialog) = &mut self.dialog
                {
                    dialog.update();
                }
            }
        }
    }

    fn find_key(&mut self, key: &Key, text: Option<&str>, letter: &str) {
        let Some(input) = self.finder.focus else {
            return;
        };
        let (ctrl, alt) = (self.modifiers.control_key(), self.modifiers.alt_key());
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
            Key::Named(NamedKey::Enter) if ctrl => self.replace_all(),
            Key::Named(NamedKey::Enter) if input == Input::Replace => self.replace_one(),
            Key::Named(NamedKey::Enter) if self.finder.folder => self.search_folder(),
            Key::Named(NamedKey::Enter) => self.find_step(!shift),
            _ if alt && !ctrl && letter == "c" => self.toggle_option(Toggle::Case),
            _ if alt && !ctrl && letter == "w" => self.toggle_option(Toggle::Word),
            _ if alt && !ctrl && letter == "r" => self.toggle_option(Toggle::Regex),
            _ => {
                if self.edit_field(input, key, text, letter) && input == Input::Find {
                    self.pattern_changed();
                }
            }
        }
    }

    fn view_key(&mut self, key: &Key, letter: &str, command: bool) {
        self.sync();
        let line = 48.0 * self.zoom;
        let page = self.tab().view.page();
        let shift = self.modifiers.shift_key();
        if self.modifiers.alt_key() && *key == Key::Named(NamedKey::ArrowLeft) {
            return self.back();
        }
        match key.as_ref() {
            _ if command && letter == "a" => self.tab_mut().view.select_all(),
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
        } else if self.modifiers.control_key() == self.modifiers.alt_key()
            && let Some(text) = text
            && !text.chars().any(char::is_control)
        {
            self.edit(|e| e.type_text(text));
        }
    }

    /// Input methods are wanted wherever text can be typed.
    fn update_ime(&self) {
        if let Some(screen) = &self.screen {
            let typing =
                self.dialog.is_some() || self.finder.focus.is_some() || self.mode != Mode::View;
            screen.window.set_ime_allowed(typing);
        }
    }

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
                    (None, _) => {}
                }
                self.redraw_later();
            }
            return;
        }
        if self.mode == Mode::View {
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

    fn report_timing(&self) {
        let elapsed = self.started.elapsed();
        let memory = std::fs::read_to_string("/proc/self/smaps_rollup")
            .ok()
            .and_then(|text| {
                text.lines()
                    .find_map(|l| l.strip_prefix("Pss:").map(|v| v.trim().to_owned()))
            })
            .unwrap_or_else(|| "unknown".to_owned());
        println!("first frame after {elapsed:.1?}, memory (PSS) {memory}");
    }
}

impl ApplicationHandler for App {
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

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let copy_due = self.tend_copies();
        let watch_due = self.tend_watch();
        let tree_due = self.tend_tree();
        if self.preview_due.is_some_and(|due| Instant::now() >= due) {
            self.redraw_later();
        }
        let preview_due = self.preview_due.filter(|&due| Instant::now() < due);
        let next = [preview_due, copy_due, watch_due, tree_due]
            .into_iter()
            .flatten()
            .min();
        events.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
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
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key(&event.logical_key, event.text.as_deref());
                self.update_ime();
                self.redraw_later();
            }
            WindowEvent::Ime(ime) => self.input_method(ime),
            WindowEvent::MouseWheel { delta, .. } => {
                let pixels = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => -lines * 56.0 * self.zoom,
                    MouseScrollDelta::PixelDelta(position) => -position.y as f32,
                };
                self.wheel(pixels);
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
            _ => {}
        }
        if self.exit {
            events.exit();
        }
    }
}

/// The flows in which text could get lost, run without a window.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tab::Foreign;
    use std::fs;

    fn app(name: &str, content: &[u8]) -> (App, PathBuf) {
        let folder = std::env::temp_dir().join(format!("tbd-app-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("temp folder");
        let path = folder.join("a.md");
        fs::write(&path, content).expect("write");
        let args = Args {
            files: vec![path.clone()],
            folder: None,
            split: false,
            sidebar: false,
            edit: true,
            dark: false,
            timing: false,
            screenshot: None,
            size: (800, 600),
        };
        let loaded = load(args.files.first()).expect("load");
        (
            App::new(Instant::now(), args, loaded, FontSystem::new()),
            path,
        )
    }

    fn read(path: &PathBuf) -> String {
        fs::read_to_string(path).expect("read")
    }

    #[test]
    fn unsaved_changes_need_a_second_request_to_be_dropped() {
        let (mut app, path) = app("quit", b"text\n");
        assert!(app.may_quit(None));
        app.edit(|e| e.type_text("new "));
        assert!(!app.may_quit(None));
        let previous = app.confirm.take();
        assert!(app.may_quit(previous));

        // Neither another file nor a reload replaces the text just like that.
        assert!(!app.open_file(path.with_file_name("b.md")));
        app.reload(None);
        assert_eq!(app.tab_mut().editor.text(), "new text\n");
        let previous = app.confirm.take();
        app.reload(previous);
        assert_eq!(app.tab_mut().editor.text(), "text\n");
        assert_eq!(read(&path), "text\n");
    }

    #[test]
    fn saving_asks_before_overwriting_foreign_changes() {
        let (mut app, path) = app("save", b"one\r\n");
        app.edit(Editor::enter);
        app.save(None);
        assert_eq!(read(&path), "\r\none\r\n");
        assert!(!app.tab_mut().editor.is_modified());

        fs::write(&path, "theirs").expect("write");
        app.edit(|e| e.type_text("x"));
        app.save(None);
        assert_eq!(read(&path), "theirs");
        assert!(app.tab_mut().editor.is_modified());
        let previous = app.confirm.take();
        app.save(previous);
        assert_eq!(read(&path), "\r\nxone\r\n");
    }

    #[test]
    fn a_file_that_is_not_utf8_cannot_be_changed() {
        let (mut app, path) = app("latin1", b"gr\xfcn");
        app.edit(|e| e.type_text("x"));
        assert!(!app.tab_mut().editor.is_modified());
        app.save(None);
        assert_eq!(fs::read(&path).expect("read"), b"gr\xfcn");
    }

    #[test]
    fn the_view_shows_edits_and_the_place_is_kept() {
        let source = "# Title\n\ntext\n\n".repeat(200);
        let (mut app, _) = app("modes", source.as_bytes());
        app.toggle_mode();
        app.tab_mut().view.show_source(source.len() / 2);
        let top = app.tab_mut().view.top_source();
        app.toggle_mode();
        assert_eq!(app.tab_mut().editor.cursor(), top);
        app.edit(|e| e.type_text("## New\n\n"));
        app.toggle_mode();
        assert_eq!(app.tab().view_revision, app.tab().editor.revision());
        app.tab_mut().view.select_all();
        assert!(
            app.tab_mut()
                .view
                .selected_text()
                .expect("text")
                .contains("New")
        );
    }

    #[test]
    fn every_file_keeps_its_own_unsaved_text() {
        let (mut app, path) = app("tabs", b"first\n");
        let other = path.with_file_name("b.md");
        fs::write(&other, "second\n").expect("write");
        app.edit(|e| e.type_text("new "));
        assert!(app.open_file(other.clone()));
        assert_eq!((app.tabs.len(), app.active), (2, 1));
        assert_eq!(app.tab().editor.text(), "second\n");
        // Opening it again shows the same tab.
        assert!(app.open_file(path.clone()));
        assert_eq!((app.tabs.len(), app.active), (2, 0));
        assert_eq!(app.tab().editor.text(), "new first\n");

        // Quitting asks and shows the text at risk, even from another tab.
        app.activate(1);
        assert!(!app.may_quit(None));
        assert_eq!(app.active, 0);

        // Closing it needs a second request.
        app.confirm = None;
        app.activate(1);
        assert!(!app.close(0, None));
        assert_eq!((app.tabs.len(), app.active), (2, 0));
        let previous = app.confirm.take();
        assert!(!app.close(0, previous));
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tab().editor.text(), "second\n");
        assert_eq!(read(&path), "first\n");
        // Closing the last tab ends the program.
        assert!(app.close(0, None));
    }

    #[test]
    fn a_confirmation_does_not_carry_over_to_another_tab() {
        let (mut app, path) = app("confirm", b"first\n");
        let other = path.with_file_name("b.md");
        fs::write(&other, "second\n").expect("write");
        app.edit(|e| e.type_text("a"));
        assert!(app.open_file(other));
        app.edit(|e| e.type_text("b"));
        assert!(!app.close(1, None));
        let previous = app.confirm.take();
        // Asked for the second tab, the first one is not closed by it.
        assert!(!app.close(0, previous));
        assert_eq!(app.tabs.len(), 2);
    }

    #[test]
    fn the_preview_follows_the_source_in_split_mode() {
        let source = "# Title\n\ntext\n\n".repeat(200);
        let (mut app, _) = app("split", source.as_bytes());
        app.set_mode(Mode::Split);
        let mut pixels = vec![0; 800 * 600];
        app.travel(|e| e.set_cursor(e.text().len() / 2, false));
        app.edit(|e| e.type_text("## Middle\n\n"));
        app.render(&mut Canvas::new(&mut pixels, 800, 600));
        assert!(!app.tab().view_is_stale());
        // The preview is at the same place as the source.
        let top = app.tab().view.top_source();
        assert!(top.abs_diff(app.tab().editor.cursor()) < 800, "{top}");

        // Scrolling either side moves the other one.
        app.scroll(Pane::Source, -100_000.0);
        assert_eq!(app.tab().view.top_source(), 0);
        app.scroll(Pane::View, 3000.0);
        assert!(app.tab().source.top_line() > 0);
    }

    #[test]
    fn a_long_text_is_formatted_after_a_pause() {
        let source = "text\n\n".repeat(LIVE_PREVIEW_LIMIT / 5);
        let (mut app, _) = app("pause", source.as_bytes());
        app.set_mode(Mode::Split);
        app.edit(|e| e.type_text("x"));
        app.refresh_preview();
        assert!(app.tab().view_is_stale());
        std::thread::sleep(PREVIEW_PAUSE);
        app.refresh_preview();
        assert!(!app.tab().view_is_stale());
    }

    #[test]
    fn every_mode_draws_in_any_window_size() {
        let (mut app, _) = app("sizes", b"# Head\n\n## Sub\n\ntext [a](#head)\n");
        app.sidebar.visible = true;
        for (width, height) in [(1, 1), (60, 40), (800, 600)] {
            app.size = (width, height);
            for mode in [Mode::View, Mode::Split, Mode::Source] {
                app.set_mode(mode);
                for panel in [Panel::Files, Panel::Outline] {
                    app.sidebar.panel = panel;
                    let mut pixels = vec![0; width as usize * height as usize];
                    let mut canvas = Canvas::new(&mut pixels, width as usize, height as usize);
                    app.render(&mut canvas);
                }
            }
        }
        assert_eq!(app.sidebar.headings.len(), 2);
    }

    fn press_keys(app: &mut App, ctrl: bool, keys: &[Key]) {
        app.modifiers = if ctrl {
            ModifiersState::CONTROL
        } else {
            ModifiersState::empty()
        };
        for key in keys {
            let text = match key {
                Key::Character(c) if !ctrl => Some(c.as_str()),
                _ => None,
            };
            app.key(key, text);
        }
        app.modifiers = ModifiersState::empty();
    }

    fn typed(app: &mut App, text: &str) {
        for c in text.chars() {
            press_keys(app, false, &[Key::Character(c.to_string().as_str().into())]);
        }
    }

    fn ctrl(app: &mut App, letter: &str) {
        press_keys(app, true, &[Key::Character(letter.into())]);
    }

    fn named(app: &mut App, key: NamedKey) {
        press_keys(app, false, &[Key::Named(key)]);
    }

    fn draw(app: &mut App) {
        let mut pixels = vec![0; 1000 * 800];
        app.size = (1000, 800);
        app.render(&mut Canvas::new(&mut pixels, 1000, 800));
    }

    #[test]
    fn find_walks_through_the_matches_and_replaces_them() {
        let (mut app, _) = app("find", b"one two\nTwo one two\n");
        ctrl(&mut app, "f");
        typed(&mut app, "two");
        draw(&mut app);
        assert_eq!(app.tab().editor.selection(), 4..7);
        assert_eq!((app.current_match(), app.finder.open), (Some(0), true));
        named(&mut app, NamedKey::Enter);
        named(&mut app, NamedKey::Enter);
        assert_eq!(app.tab().editor.selection(), 16..19);
        // Around the end, and backwards again.
        named(&mut app, NamedKey::F3);
        assert_eq!(app.tab().editor.selection(), 4..7);
        press_keys(&mut app, false, &[Key::Named(NamedKey::F3)]);
        app.find_step(false);
        assert_eq!(app.tab().editor.selection(), 4..7);
        // The text was never typed into.
        assert!(!app.tab().editor.is_modified());

        ctrl(&mut app, "h");
        named(&mut app, NamedKey::Tab);
        typed(&mut app, "2");
        named(&mut app, NamedKey::Enter);
        assert_eq!(app.tab().editor.text(), "one 2\nTwo one two\n");
        assert_eq!(app.tab().editor.selected(), "Two");
        app.replace_all();
        assert_eq!(app.tab().editor.text(), "one 2\n2 one 2\n");
        named(&mut app, NamedKey::Escape);
        assert!(!app.finder.open && app.tab().source.highlights.is_empty());
        ctrl(&mut app, "z");
        assert_eq!(app.tab().editor.text(), "one 2\nTwo one two\n");
    }

    #[test]
    fn find_in_the_preview_selects_shown_text() {
        let (mut app, _) = app("findview", b"**bo**ld\n\ntext\n\nbold\n");
        app.set_mode(Mode::View);
        draw(&mut app);
        ctrl(&mut app, "f");
        typed(&mut app, "bold");
        // The markers are not part of the shown text.
        assert_eq!(app.tab().view.selected_text().as_deref(), Some("bold"));
        let first = app.tab().view.place_marker();
        named(&mut app, NamedKey::Enter);
        assert_eq!(app.tab().view.selected_text().as_deref(), Some("bold"));
        assert_eq!(app.tab().view.place_marker(), first);
        typed(&mut app, "x");
        assert_eq!(app.tab().view.selected_text(), None);
        assert_eq!(app.mode, Mode::View);
    }

    #[test]
    fn an_invalid_expression_changes_nothing() {
        let (mut app, _) = app("regex", b"a(b\n");
        ctrl(&mut app, "h");
        app.toggle_option(Toggle::Regex);
        typed(&mut app, "(");
        draw(&mut app);
        app.replace_all();
        assert!(!app.tab().editor.is_modified());
    }

    #[test]
    fn a_new_text_is_saved_under_a_name_without_overwriting_by_accident() {
        let (mut app, path) = app("saveas", b"existing\n");
        ctrl(&mut app, "n");
        typed(&mut app, "fresh");
        ctrl(&mut app, "s");
        assert!(app.dialog.is_some());
        typed(&mut app, "a.md");
        // The file is open in the other tab.
        named(&mut app, NamedKey::Enter);
        assert!(app.dialog.is_some());
        assert!(!app.close(0, None));
        typed(&mut app, "x");
        press_keys(&mut app, false, &[Key::Named(NamedKey::Backspace)]);
        named(&mut app, NamedKey::Enter);
        // Now it only exists: the first request asks, the second one overwrites.
        assert_eq!(read(&path), "existing\n");
        assert!(app.dialog.is_some());
        named(&mut app, NamedKey::Enter);
        assert!(app.dialog.is_none());
        assert_eq!(read(&path), "fresh");
        assert!(!app.tab().editor.is_modified());
        assert_eq!(
            app.tab().file.as_deref().map(identity),
            Some(identity(&path))
        );
    }

    #[test]
    fn the_dialog_opens_files_and_folders() {
        let (mut app, path) = app("open", b"first\n");
        let folder = path.with_file_name("notes");
        fs::create_dir_all(&folder).expect("folder");
        fs::write(folder.join("deep.md"), "deep\n").expect("write");
        ctrl(&mut app, "o");
        // Enter takes the best match: first the folder, then the file in it.
        typed(&mut app, "not");
        named(&mut app, NamedKey::Enter);
        typed(&mut app, "dee");
        draw(&mut app);
        named(&mut app, NamedKey::Enter);
        assert!(app.dialog.is_none());
        assert_eq!(app.tab().editor.text(), "deep\n");

        app.open_dialog(Purpose::OpenFolder);
        draw(&mut app);
        named(&mut app, NamedKey::Enter);
        assert!(app.dialog.is_none() && app.sidebar.visible);
        assert_eq!(app.sidebar.root(), identity(&folder));

        app.open_dialog(Purpose::OpenFile);
        typed(&mut app, "missing.md");
        named(&mut app, NamedKey::Enter);
        assert!(app.dialog.is_some());
        named(&mut app, NamedKey::Escape);
        assert!(app.dialog.is_none());
    }

    #[test]
    fn menus_run_commands_and_keep_confirmations() {
        let (mut app, _) = app("menu", b"text\n");
        app.edit(|e| e.type_text("x"));
        // File > Close Tab, twice, with the keyboard.
        for expected in [false, true] {
            named(&mut app, NamedKey::F10);
            draw(&mut app);
            for _ in 0..7 {
                named(&mut app, NamedKey::ArrowDown);
            }
            assert_eq!(
                app.menu.and_then(|open| open.command()),
                Some(Command::CloseTab)
            );
            named(&mut app, NamedKey::Enter);
            assert_eq!(app.exit, expected);
        }
    }

    fn click(app: &mut App, x: f32, y: f32) {
        app.pointer = (f64::from(x), f64::from(y));
        app.last_click = None;
        app.press();
    }

    fn drag_to(app: &mut App, x: f32, y: f32) {
        app.pointer = (f64::from(x), f64::from(y));
        app.moved();
        app.release();
    }

    #[test]
    fn the_edges_of_the_panes_can_be_dragged() {
        let (mut app, _) = app("edges", b"text\n");
        app.set_mode(Mode::Split);
        app.sidebar.visible = true;
        draw(&mut app);
        click(&mut app, 240.0, 300.0);
        drag_to(&mut app, 300.0, 300.0);
        assert_eq!(app.layout().bar.x, 300.0);
        draw(&mut app);
        let line = app.layout().divider.expect("divider");
        click(&mut app, line.x + 2.0, 300.0);
        drag_to(&mut app, 900.0, 300.0);
        let source = app.layout().source.expect("source");
        assert!(source.width > 500.0 && app.layout().view.expect("view").width > 90.0);
    }

    #[test]
    fn the_menu_button_stays_in_the_corner_and_its_sections_switch() {
        let (mut app, _) = app("hamburger", b"text\n");
        for sidebar in [false, true] {
            app.sidebar.visible = sidebar;
            draw(&mut app);
            click(&mut app, 10.0, 10.0);
            assert!(app.menu.is_some());
            draw(&mut app);
            // The third section, "View".
            click(&mut app, 30.0, 32.0 + 4.0 + 2.5 * 24.0);
            assert_eq!(app.menu.map(|open| open.menu), Some(2));
            draw(&mut app);
            click(&mut app, 10.0, 10.0);
            assert!(app.menu.is_none());
        }
    }

    #[test]
    fn dragging_in_a_field_selects() {
        let (mut app, _) = app("fielddrag", b"some text\n");
        ctrl(&mut app, "f");
        typed(&mut app, "text");
        draw(&mut app);
        // Behind the label of the find field.
        click(&mut app, 70.0, 48.0);
        drag_to(&mut app, 400.0, 48.0);
        assert_eq!(app.finder.find.selected(), "text");
    }

    #[test]
    fn recent_files_and_settings_come_back() {
        let (mut app, path) = app("recent", b"first\n");
        let other = path.with_file_name("b.md");
        fs::write(&other, "second\n").expect("write");
        let store = path.with_file_name("state");
        let _ = fs::remove_file(&store);
        app.restore_memory(store.clone());
        assert!(app.open_file(other.clone()));
        app.split = 0.3;
        app.store_memory();

        let kept = State::load(&store);
        assert_eq!(kept.recent, [identity(&other), identity(&path)]);
        assert_eq!(kept.split, Some(0.3));

        assert!(!app.close(app.active, None));
        ctrl(&mut app, "r");
        typed(&mut app, "b.md");
        draw(&mut app);
        named(&mut app, NamedKey::Enter);
        assert_eq!(app.tab().editor.text(), "second\n");
    }

    #[test]
    fn foreign_changes_are_loaded_only_into_an_unchanged_text() {
        let (mut app, path) = app("focus", b"one\n");
        fs::write(&path, "two\n").expect("write");
        app.check_disk();
        assert_eq!(app.tab().editor.text(), "two\n");
        app.edit(|e| e.type_text("mine "));
        fs::write(&path, "three\n").expect("write");
        app.check_disk();
        assert_eq!(app.tab().editor.text(), "mine two\n");
        // And saving still asks.
        app.save(None);
        assert_eq!(read(&path), "three\n");
    }

    #[test]
    fn hits_in_the_folder_open_their_file_at_the_match() {
        let (mut app, path) = app("folderfind", b"nothing here\n");
        fs::write(path.with_file_name("b.md"), "one\ntwo needle\n").expect("write");
        app.sidebar
            .set_root(identity(path.parent().expect("folder")));
        press_keys(&mut app, false, &[]);
        app.open_folder_find();
        typed(&mut app, "needle");
        named(&mut app, NamedKey::Enter);
        draw(&mut app);
        let results = app.sidebar.results.as_ref().expect("results");
        assert_eq!((results.hits, app.sidebar.panel), (1, Panel::Results));
        app.act(Action::Hit(1), None);
        assert_eq!(app.tab().editor.selected(), "needle");
        assert_eq!(app.tabs.len(), 2);
    }

    #[test]
    fn a_tab_in_the_background_is_checked_when_shown_and_reloading_can_be_undone() {
        let (mut app, path) = app("background", b"one\n");
        let other = path.with_file_name("b.md");
        fs::write(&other, "second\n").expect("write");
        assert!(app.open_file(other));
        fs::write(&path, "changed elsewhere\n").expect("write");
        app.activate(0);
        assert_eq!(app.tab().editor.text(), "changed elsewhere\n");
        assert!(!app.tab().editor.is_modified());
        ctrl(&mut app, "z");
        assert_eq!(app.tab().editor.text(), "one\n");
        assert!(app.tab().editor.is_modified());
        // The old text can be saved again without a question: its base is what is on disk.
        app.save(None);
        assert_eq!(read(&path), "one\n");
    }

    #[test]
    fn unsaved_texts_come_back_after_an_unexpected_end() {
        let (mut first, path) = app("crash", b"on disk\n");
        let copies = path.with_file_name("recovery");
        let _ = fs::remove_dir_all(&copies);
        first.recover(copies.clone());
        first.edit(|e| e.type_text("unsaved "));
        ctrl(&mut first, "n");
        typed(&mut first, "nameless");
        first.write_copies();
        // Gone without saving or cleaning up.
        drop(first);

        let args = Args {
            files: Vec::new(),
            folder: None,
            split: false,
            sidebar: false,
            edit: false,
            dark: false,
            timing: false,
            screenshot: None,
            size: (800, 600),
        };
        let start = || {
            let loaded = load(None).expect("welcome");
            App::new(Instant::now(), args.clone(), loaded, FontSystem::new())
        };
        let mut second = start();
        second.recover(copies.clone());
        let texts: Vec<&str> = second.tabs.iter().map(|t| t.editor.text()).collect();
        assert_eq!(texts, ["unsaved on disk\n", "nameless"]);
        assert!(second.tabs.iter().all(|t| t.editor.is_modified()));
        assert_eq!(read(&path), "on disk\n");

        // Saving removes the copy; ending on purpose removes the rest.
        second.activate(0);
        second.save(None);
        assert_eq!(read(&path), "unsaved on disk\n");
        second.tend_copies();
        second.recovery.as_mut().expect("recovery").discard();
        let mut third = start();
        third.recover(copies);
        assert_eq!(third.tabs.len(), 1);
        assert!(!third.tab().editor.is_modified());
    }

    #[test]
    fn changes_to_the_shown_file_are_noticed_without_any_input() {
        let (mut app, path) = app("watch", b"one\n");
        app.set_mode(Mode::View);
        app.poll_disk();
        assert!(!app.poll_disk());
        // Unchanged here: taken over at once.
        fs::write(&path, "from outside\n").expect("write");
        assert!(app.poll_disk());
        assert_eq!(app.tab().editor.text(), "from outside\n");

        // With unsaved changes: a notice that stays, until it is resolved.
        app.edit(|e| e.type_text("mine "));
        fs::write(&path, "again from outside\n").expect("write");
        assert!(app.poll_disk());
        assert_eq!(app.tab().editor.text(), "mine from outside\n");
        named(&mut app, NamedKey::ArrowDown);
        draw(&mut app);
        assert_eq!(app.tab().foreign, Some(Foreign::Changed));
        assert!(app.status_text().contains("Changed on disk"));
        assert!(app.layout().status.height > 0.0);
        ctrl(&mut app, "s");
        ctrl(&mut app, "s");
        assert_eq!(app.tab().foreign, None);
        assert_eq!(read(&path), "mine from outside\n");

        fs::remove_file(&path).expect("remove");
        app.poll_disk();
        assert_eq!(app.tab().foreign, Some(Foreign::Removed));
    }
}
