//! Window, input and presentation. Redraws only on events, so an idle app uses no CPU.

use std::error::Error;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Shaping, SwashCache};
use tbd_editor::Editor;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Theme as SystemTheme, Window, WindowId};

use crate::canvas::Canvas;
use crate::content::{self, Role};
use crate::file::{self, Loaded, SaveError};
use crate::links::{self, Target};
use crate::source_view::SourceView;
use crate::view::{View, color, metrics, paint_buffer};
use crate::{Args, load};

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Pointer movement that turns a click into a drag.
const DRAG_DISTANCE: f64 = 4.0;
const STATUS_HEIGHT: f32 = 26.0;

/// What holding the left button does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    None,
    Scrollbar,
    /// Pressed at this point; still a click if it does not move.
    Pressed(f64, f64),
    Selecting,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    View,
    Source,
}

/// An action that loses or overwrites something and needs to be asked for twice.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Confirm {
    Quit,
    Reload,
    Overwrite,
}

/// What is known about the file on disk.
struct Disk {
    bom: bool,
    read_only: bool,
    stamp: Option<u64>,
}

struct Screen {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct App {
    started: Instant,
    args: Args,
    mode: Mode,
    editor: Editor,
    source: SourceView,
    /// The formatted view, built from the editor's text at `view_revision`.
    view: View,
    view_revision: u64,
    /// View position when it was last entered from the source.
    view_mark: Option<(usize, f32)>,
    disk: Disk,
    message: Option<String>,
    confirm: Option<Confirm>,
    fonts: FontSystem,
    swash: SwashCache,
    screen: Option<Screen>,
    modifiers: ModifiersState,
    zoom: f32,
    pointer: (f64, f64),
    drag: Drag,
    last_click: Option<(Instant, f64, f64)>,
    cursor: CursorIcon,
    title: String,
    /// Opened on the first use and kept, because on X11 the copying program serves the text.
    clipboard: Option<arboard::Clipboard>,
    /// Files and positions to return to with Alt+Left.
    history: Vec<(Option<PathBuf>, (usize, f32))>,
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
    events.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

impl App {
    fn new(started: Instant, args: Args, loaded: Loaded, fonts: FontSystem) -> App {
        let is_new = args.file.is_some() && loaded.stamp.is_none();
        let edit = args.edit || is_new;
        let mut view = View::new(content::build(loaded.text.clone()));
        view.dark = args.dark;
        let mut app = App {
            started,
            mode: if edit { Mode::Source } else { Mode::View },
            editor: Editor::new(loaded.text),
            source: SourceView::default(),
            view,
            view_revision: 0,
            view_mark: None,
            disk: Disk {
                bom: loaded.bom,
                read_only: loaded.read_only,
                stamp: loaded.stamp,
            },
            message: is_new.then(|| "New file".to_owned()),
            confirm: None,
            args,
            fonts,
            swash: SwashCache::new(),
            screen: None,
            modifiers: ModifiersState::empty(),
            zoom: 1.0,
            pointer: (0.0, 0.0),
            drag: Drag::None,
            last_click: None,
            cursor: CursorIcon::Default,
            title: String::new(),
            clipboard: None,
            history: Vec::new(),
            error: None,
        };
        if app.disk.read_only {
            app.message = Some("Not valid UTF-8: read-only".to_owned());
        }
        app
    }

    fn current_title(&self) -> String {
        let marker = if self.editor.is_modified() {
            "• "
        } else {
            ""
        };
        self.args
            .file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| format!("{marker}{} – tbd", n.to_string_lossy()))
            .unwrap_or_else(|| format!("{marker}tbd"))
    }

    fn scale(&self) -> f32 {
        self.screen
            .as_ref()
            .map_or(1.0, |s| s.window.scale_factor() as f32)
            * self.zoom
    }

    fn status_height(&self) -> f32 {
        if self.mode == Mode::Source || self.message.is_some() {
            (STATUS_HEIGHT * self.scale()).round()
        } else {
            0.0
        }
    }

    /// Width and height of the area above the status line.
    fn area(&self) -> (f32, f32) {
        let size = self
            .screen
            .as_ref()
            .map_or(PhysicalSize::new(1, 1), |s| s.window.inner_size());
        let height = (size.height as f32 - self.status_height()).max(1.0);
        (size.width as f32, height)
    }

    /// Brings the layout up to date with the window and the text.
    fn sync(&mut self) {
        let ((width, height), scale) = (self.area(), self.scale());
        match self.mode {
            Mode::View => self.view.resize(width, height, scale),
            Mode::Source => self.source.sync(&mut self.editor, width, height, scale),
        }
    }

    fn open(&mut self, events: &ActiveEventLoop) -> Result<Screen, Box<dyn Error>> {
        self.title = self.current_title();
        let attributes = Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(PhysicalSize::new(self.args.size.0, self.args.size.1));
        let window = Rc::new(events.create_window(attributes)?);
        if window.theme() == Some(SystemTheme::Dark) && !self.view.dark {
            self.view.toggle_theme();
        }
        window.set_ime_allowed(self.mode == Mode::Source);
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window.clone())?;
        window.request_redraw();
        Ok(Screen { window, surface })
    }

    fn status_text(&self) -> String {
        if let Some(message) = &self.message {
            return message.clone();
        }
        let cursor = self.editor.cursor();
        let line = self.editor.line_of(cursor);
        let start = self.editor.line_range(line).start;
        let column = self.editor.text()[start..cursor.max(start)].chars().count();
        let modified = if self.editor.is_modified() {
            "  •  modified"
        } else {
            ""
        };
        format!(
            "Source  •  line {}, column {}{modified}  •  Ctrl+E view",
            line + 1,
            column + 1
        )
    }

    fn redraw(&mut self) -> Result<(), Box<dyn Error>> {
        self.sync();
        let (status, scale) = (self.status_height(), self.scale());
        let text = self.status_text();
        let theme = self.view.theme();
        let Some(screen) = &mut self.screen else {
            return Ok(());
        };
        let size = screen.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        screen.surface.resize(width, height)?;
        let mut buffer = screen.surface.buffer_mut()?;
        let (width, height) = (size.width as usize, size.height as usize);
        let area = height.saturating_sub(status as usize);
        let mut canvas = Canvas {
            pixels: &mut buffer[..width * area],
            width,
            height: area,
        };
        match self.mode {
            Mode::View => self
                .view
                .draw(&mut self.fonts, &mut self.swash, &mut canvas),
            Mode::Source => {
                canvas.clear(theme.background);
                let (fonts, swash) = (&mut self.fonts, &mut self.swash);
                self.source
                    .draw(fonts, swash, &mut canvas, theme, &self.editor);
                // Where the input method shows its candidates.
                if let Some((x, y, line)) = self.source.caret(fonts, &self.editor, theme) {
                    screen.window.set_ime_cursor_area(
                        PhysicalPosition::new(x, y),
                        PhysicalSize::new(2.0, line),
                    );
                }
            }
        }
        if status > 0.0 {
            let mut canvas = Canvas {
                pixels: &mut buffer[width * area..],
                width,
                height: height - area,
            };
            canvas.clear(theme.panel);
            let mut line = Buffer::new_empty(metrics(
                Role::Code {
                    first: false,
                    last: false,
                },
                scale * 0.9,
            ));
            let attrs = Attrs::new()
                .family(Family::SansSerif)
                .color(color(theme.muted));
            line.set_text(&text, &attrs, Shaping::Advanced, None);
            line.shape_until_scroll(&mut self.fonts, false);
            let origin = (12.0 * scale, 3.0 * scale);
            let (fonts, swash) = (&mut self.fonts, &mut self.swash);
            paint_buffer(
                &mut canvas,
                fonts,
                swash,
                theme,
                &line,
                origin,
                scale,
                false,
            );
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
        !self.editor.is_modified()
            || self.confirmed(
                previous,
                Confirm::Quit,
                "Unsaved changes! Ctrl+S saves; close again to discard them.",
            )
    }

    fn quit(&mut self, events: &ActiveEventLoop, previous: Option<Confirm>) {
        if self.may_quit(previous) {
            events.exit();
        }
    }

    fn save(&mut self, previous: Option<Confirm>) {
        let Some(path) = self.args.file.clone() else {
            return self.say("No file name. Start with: tbd-app NAME.md");
        };
        if self.disk.read_only {
            return self.say("Not saved: the file is not valid UTF-8.");
        }
        if !self.editor.is_modified() && self.disk.stamp.is_some() {
            return self.say("No changes to save");
        }
        let force = previous == Some(Confirm::Overwrite);
        match file::save(
            &path,
            self.editor.text(),
            self.disk.bom,
            self.disk.stamp,
            force,
        ) {
            Ok(stamp) => {
                self.disk.stamp = Some(stamp);
                self.editor.mark_saved();
                self.say("Saved");
            }
            Err(SaveError::Changed) => {
                self.confirm = Some(Confirm::Overwrite);
                self.say("The file changed on disk! Ctrl+S again overwrites it, F5 loads it.");
            }
            Err(SaveError::Io(error)) => self.say(format!("Not saved: {error}")),
        }
    }

    /// Replaces the text with `loaded`, discarding the undo history.
    fn take(&mut self, loaded: Loaded) {
        self.disk = Disk {
            bom: loaded.bom,
            read_only: loaded.read_only,
            stamp: loaded.stamp,
        };
        self.view.set_document(content::build(loaded.text.clone()));
        self.editor = Editor::new(loaded.text);
        self.view_revision = 0;
        self.view_mark = None;
        self.source.reset();
        if self.disk.read_only {
            self.say("Not valid UTF-8: read-only");
        }
    }

    fn reload(&mut self, previous: Option<Confirm>) {
        if self.editor.is_modified()
            && !self.confirmed(
                previous,
                Confirm::Reload,
                "Unsaved changes! F5 again discards them and reloads.",
            )
        {
            return;
        }
        match load(self.args.file.as_ref()) {
            // The old content stays, for example while another program replaces the file.
            Ok(loaded) if self.args.file.is_some() && loaded.stamp.is_none() => {
                self.say("The file no longer exists");
            }
            Ok(loaded) => self.take(loaded),
            Err(message) => self.say(message),
        }
    }

    /// Shows another file; false (and nothing changes) if that is not possible.
    fn show(&mut self, file: Option<PathBuf>) -> bool {
        if self.editor.is_modified() {
            self.say("Unsaved changes: save with Ctrl+S first.");
            return false;
        }
        match load(file.as_ref()) {
            Ok(loaded) if file.is_some() && loaded.stamp.is_none() => {
                self.say("That file does not exist");
                false
            }
            Ok(loaded) => {
                self.args.file = file;
                self.take(loaded);
                self.view.home();
                true
            }
            Err(message) => {
                self.say(message);
                false
            }
        }
    }

    fn follow(&mut self, link: &str) {
        let here = (self.args.file.clone(), self.view.place_marker());
        match links::classify(link, self.args.file.as_deref()) {
            Target::Anchor(anchor) => {
                if self.view.go_to(&mut self.fonts, &anchor) {
                    self.history.push(here);
                }
            }
            Target::External(address) => {
                if let Err(error) = links::open_external(&address) {
                    self.say(format!("Cannot open {address}: {error}"));
                }
            }
            Target::Document { path, anchor } => {
                if self.show(Some(path)) {
                    self.history.push(here);
                    if let Some(anchor) = anchor {
                        self.view.go_to(&mut self.fonts, &anchor);
                    }
                }
            }
            Target::Refused => self.say(format!("Not opening {link}")),
        }
    }

    fn back(&mut self) {
        let Some((file, position)) = self.history.last().cloned() else {
            return;
        };
        if file == self.args.file || self.show(file) {
            self.history.pop();
            self.view.restore(&mut self.fonts, position);
        }
    }

    /// Switches between source and formatted view, staying at the same place.
    fn toggle_mode(&mut self) {
        self.source.preedit.clear();
        self.drag = Drag::None;
        match self.mode {
            Mode::View => {
                let top = self.view.top_source();
                let moved = self.view_mark != Some(self.view.place_marker());
                self.mode = Mode::Source;
                self.sync();
                if moved {
                    self.editor.set_cursor(top, false);
                    self.source.show_line(self.editor.line_of(top));
                }
                self.source.forget_column();
            }
            Mode::Source => {
                let line = self.source.top_line().min(self.editor.line_count() - 1);
                let top = self.editor.line_range(line).start;
                if self.editor.revision() != self.view_revision {
                    let text = self.editor.text().to_owned();
                    self.view.set_document(content::build(text));
                    self.view_revision = self.editor.revision();
                }
                self.mode = Mode::View;
                self.view.show_source(top);
                self.sync();
                self.view_mark = Some(self.view.place_marker());
            }
        }
        if let Some(screen) = &self.screen {
            screen.window.set_ime_allowed(self.mode == Mode::Source);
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
        let text = match self.mode {
            Mode::View => self.view.selected_text(),
            Mode::Source => Some(self.editor.selected().to_owned()).filter(|t| !t.is_empty()),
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
        if self.disk.read_only {
            return self.say("Not valid UTF-8: read-only");
        }
        change(&mut self.editor);
        self.source.forget_column();
        self.reveal();
    }

    fn reveal(&mut self) {
        self.sync();
        let theme = self.view.theme();
        self.source
            .reveal_cursor(&mut self.fonts, &self.editor, theme);
    }

    /// Moves the cursor horizontally or by words.
    fn travel(&mut self, motion: impl FnOnce(&mut Editor)) {
        motion(&mut self.editor);
        self.source.forget_column();
        self.reveal();
    }

    fn vertical(&mut self, steps: isize, extend: bool) {
        self.sync();
        let theme = self.view.theme();
        self.source
            .move_vertical(&mut self.fonts, &mut self.editor, theme, steps, extend);
        self.reveal();
    }

    fn line_end(&mut self, to_end: bool, extend: bool) {
        self.sync();
        let theme = self.view.theme();
        self.source
            .move_in_line(&mut self.fonts, &mut self.editor, theme, to_end, extend);
        self.reveal();
    }

    fn scroll(&mut self, pixels: f32) {
        self.sync();
        match self.mode {
            Mode::View => self.view.scroll(&mut self.fonts, pixels),
            Mode::Source => {
                let theme = self.view.theme();
                self.source
                    .scroll(&mut self.fonts, &self.editor, theme, pixels);
            }
        }
    }

    fn scroll_to(&mut self, y: f64) {
        self.sync();
        let fraction = y as f32 / self.area().1;
        match self.mode {
            Mode::View => self.view.jump(&mut self.fonts, fraction),
            Mode::Source => {
                let theme = self.view.theme();
                self.source
                    .jump(&mut self.fonts, &self.editor, theme, fraction);
            }
        }
        self.redraw_later();
    }

    fn source_hit(&mut self) -> usize {
        let (x, y) = (self.pointer.0 as f32, self.pointer.1 as f32);
        self.sync();
        let theme = self.view.theme();
        self.source.hit(&mut self.fonts, &self.editor, theme, x, y)
    }

    fn press(&mut self) {
        let (x, y) = self.pointer;
        let on_scrollbar = match self.mode {
            Mode::View => self.view.on_scrollbar(x as f32),
            Mode::Source => self.source.on_scrollbar(x as f32),
        };
        if y as f32 >= self.area().1 {
            return;
        }
        if on_scrollbar {
            self.drag = Drag::Scrollbar;
            return self.scroll_to(y);
        }
        let double = self.last_click.is_some_and(|(time, cx, cy)| {
            time.elapsed() < DOUBLE_CLICK && (cx - x).hypot(cy - y) < DRAG_DISTANCE
        });
        self.last_click = Some((Instant::now(), x, y));
        let extend = self.modifiers.shift_key();
        match self.mode {
            Mode::View => {
                let Some(at) = self.view.hit(&mut self.fonts, x as f32, y as f32) else {
                    return;
                };
                if extend {
                    self.view.extend_selection(at);
                    self.drag = Drag::Selecting;
                } else if double {
                    self.view.select_word(at);
                    self.drag = Drag::None;
                } else {
                    self.view.start_selection(at);
                    self.drag = Drag::Pressed(x, y);
                }
            }
            Mode::Source => {
                let at = self.source_hit();
                if double && !extend {
                    self.editor.select_word(at);
                    self.drag = Drag::None;
                } else {
                    self.editor.set_cursor(at, extend);
                    self.drag = Drag::Selecting;
                }
                self.source.forget_column();
            }
        }
        self.redraw_later();
    }

    fn release(&mut self) {
        if let Drag::Pressed(x, y) = self.drag
            && self.mode == Mode::View
            && let Some(link) = self.view.link_at(&mut self.fonts, x as f32, y as f32)
        {
            self.follow(&link);
            self.redraw_later();
        }
        self.drag = Drag::None;
    }

    fn moved(&mut self) {
        let (x, y) = self.pointer;
        match self.drag {
            Drag::Scrollbar => self.scroll_to(y),
            Drag::Pressed(px, py) if (px - x).hypot(py - y) < DRAG_DISTANCE => {}
            Drag::Pressed(..) | Drag::Selecting => {
                self.drag = Drag::Selecting;
                // Dragging beyond the text area scrolls along.
                let height = f64::from(self.area().1);
                let beyond = y.min(0.0) + (y - height).max(0.0);
                self.scroll(beyond as f32);
                match self.mode {
                    Mode::View => {
                        if let Some(at) = self.view.hit(&mut self.fonts, x as f32, y as f32) {
                            self.view.extend_selection(at);
                        }
                    }
                    Mode::Source => {
                        let at = self.source_hit();
                        self.editor.set_cursor(at, true);
                    }
                }
                self.redraw_later();
            }
            Drag::None => self.update_cursor(),
        }
    }

    fn update_cursor(&mut self) {
        let (x, y) = (self.pointer.0 as f32, self.pointer.1 as f32);
        let cursor = if y >= self.area().1 {
            CursorIcon::Default
        } else {
            match self.mode {
                Mode::View if self.view.on_scrollbar(x) => CursorIcon::Default,
                Mode::Source if self.source.on_scrollbar(x) => CursorIcon::Default,
                Mode::View if self.view.link_at(&mut self.fonts, x, y).is_some() => {
                    CursorIcon::Pointer
                }
                _ => CursorIcon::Text,
            }
        };
        if cursor != self.cursor
            && let Some(screen) = &self.screen
        {
            screen.window.set_cursor(cursor);
            self.cursor = cursor;
        }
    }

    fn key(&mut self, events: &ActiveEventLoop, event: &KeyEvent) {
        if matches!(
            event.logical_key,
            Key::Named(NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::AltGraph)
        ) {
            return;
        }
        let previous = self.confirm.take();
        self.message = None;
        let (ctrl, alt) = (self.modifiers.control_key(), self.modifiers.alt_key());
        let letter = match event.logical_key.as_ref() {
            Key::Character(c) => c.to_lowercase(),
            _ => String::new(),
        };
        // Ctrl+Alt is AltGr on Windows: that types characters and is no shortcut.
        let command = ctrl && !alt;
        let handled = match letter.as_str() {
            "q" | "w" if command => {
                self.quit(events, previous);
                true
            }
            "s" if command => {
                self.save(previous);
                true
            }
            "e" if command => {
                self.toggle_mode();
                true
            }
            "d" if command => {
                self.view.toggle_theme();
                self.source.restyle();
                true
            }
            "+" | "=" if command => {
                self.set_zoom(self.zoom * 1.1);
                true
            }
            "-" if command => {
                self.set_zoom(self.zoom / 1.1);
                true
            }
            "0" if command => {
                self.set_zoom(1.0);
                true
            }
            _ if event.logical_key == Key::Named(NamedKey::F5) => {
                self.reload(previous);
                true
            }
            _ => false,
        };
        if !handled {
            match self.mode {
                Mode::View => self.view_key(&event.logical_key, &letter, command),
                Mode::Source => self.source_key(event, &letter, command),
            }
        }
        self.redraw_later();
    }

    fn view_key(&mut self, key: &Key, letter: &str, command: bool) {
        self.sync();
        let line = 48.0 * self.zoom;
        let page = self.view.page();
        let shift = self.modifiers.shift_key();
        if self.modifiers.alt_key() && *key == Key::Named(NamedKey::ArrowLeft) {
            return self.back();
        }
        match key.as_ref() {
            _ if command && letter == "a" => self.view.select_all(),
            _ if command && (letter == "c" || *key == Key::Named(NamedKey::Insert)) => {
                self.copy();
            }
            _ if command => {}
            Key::Named(NamedKey::ArrowDown) => self.scroll(line),
            Key::Named(NamedKey::ArrowUp) => self.scroll(-line),
            Key::Named(NamedKey::PageDown) => self.scroll(page),
            Key::Named(NamedKey::PageUp) => self.scroll(-page),
            Key::Named(NamedKey::Space) => self.scroll(if shift { -page } else { page }),
            Key::Named(NamedKey::Home) => self.view.home(),
            Key::Named(NamedKey::End) => self.view.end(&mut self.fonts),
            Key::Named(NamedKey::Escape) => self.view.clear_selection(),
            _ => {}
        }
    }

    fn source_key(&mut self, event: &KeyEvent, letter: &str, command: bool) {
        // Keys belong to the input method while it is composing.
        if !self.source.preedit.is_empty() {
            return;
        }
        let shift = self.modifiers.shift_key();
        if let Key::Named(key) = event.logical_key {
            match key {
                NamedKey::ArrowLeft if command => return self.travel(|e| e.word_left(shift)),
                NamedKey::ArrowRight if command => return self.travel(|e| e.word_right(shift)),
                NamedKey::ArrowLeft => return self.travel(|e| e.left(shift)),
                NamedKey::ArrowRight => return self.travel(|e| e.right(shift)),
                NamedKey::ArrowUp => return self.vertical(-1, shift),
                NamedKey::ArrowDown => return self.vertical(1, shift),
                NamedKey::PageUp => return self.vertical(-self.source.page_lines(), shift),
                NamedKey::PageDown => return self.vertical(self.source.page_lines(), shift),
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
                "a" => self.travel(Editor::select_all),
                "c" => {
                    self.copy();
                }
                // Cut only what has safely reached the clipboard.
                "x" if !self.disk.read_only && self.copy() => self.edit(Editor::delete_selection),
                "v" => self.paste(),
                "z" if shift => self.edit(Editor::redo),
                "z" => self.edit(Editor::undo),
                "y" => self.edit(Editor::redo),
                _ => {}
            }
        } else if self.modifiers.control_key() == self.modifiers.alt_key()
            && let Some(text) = &event.text
            && !text.chars().any(char::is_control)
        {
            self.edit(|e| e.type_text(text));
        }
    }

    fn input_method(&mut self, ime: Ime) {
        if self.mode != Mode::Source {
            return;
        }
        match ime {
            Ime::Preedit(text, _) => self.source.preedit = text,
            Ime::Commit(text) => {
                self.source.preedit.clear();
                self.message = None;
                self.edit(|e| e.type_text(&text));
            }
            Ime::Enabled => {}
            Ime::Disabled => self.source.preedit.clear(),
        }
        self.source
            .invalidate(self.editor.line_of(self.editor.cursor()));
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

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                let previous = self.confirm.take();
                self.quit(events, previous);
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
                self.redraw_later();
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key(events, &event);
            }
            WindowEvent::Ime(ime) => self.input_method(ime),
            WindowEvent::MouseWheel { delta, .. } => {
                let pixels = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => -lines * 56.0 * self.zoom,
                    MouseScrollDelta::PixelDelta(position) => -position.y as f32,
                };
                self.scroll(pixels);
                self.redraw_later();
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
                ElementState::Pressed => self.press(),
                ElementState::Released => self.release(),
            },
            _ => {}
        }
    }
}

/// The flows in which text could get lost, run without a window.
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn app(name: &str, content: &[u8]) -> (App, PathBuf) {
        let folder = std::env::temp_dir().join(format!("tbd-app-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("temp folder");
        let path = folder.join("a.md");
        fs::write(&path, content).expect("write");
        let args = Args {
            file: Some(path.clone()),
            edit: true,
            dark: false,
            timing: false,
            screenshot: None,
            size: (800, 600),
        };
        let loaded = load(args.file.as_ref()).expect("load");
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
        assert!(!app.show(Some(path.with_file_name("b.md"))));
        app.reload(None);
        assert_eq!(app.editor.text(), "new text\n");
        let previous = app.confirm.take();
        app.reload(previous);
        assert_eq!(app.editor.text(), "text\n");
        assert_eq!(read(&path), "text\n");
    }

    #[test]
    fn saving_asks_before_overwriting_foreign_changes() {
        let (mut app, path) = app("save", b"one\r\n");
        app.edit(Editor::enter);
        app.save(None);
        assert_eq!(read(&path), "\r\none\r\n");
        assert!(!app.editor.is_modified());

        fs::write(&path, "theirs").expect("write");
        app.edit(|e| e.type_text("x"));
        app.save(None);
        assert_eq!(read(&path), "theirs");
        assert!(app.editor.is_modified());
        let previous = app.confirm.take();
        app.save(previous);
        assert_eq!(read(&path), "\r\nxone\r\n");
    }

    #[test]
    fn a_file_that_is_not_utf8_cannot_be_changed() {
        let (mut app, path) = app("latin1", b"gr\xfcn");
        app.edit(|e| e.type_text("x"));
        assert!(!app.editor.is_modified());
        app.save(None);
        assert_eq!(fs::read(&path).expect("read"), b"gr\xfcn");
    }

    #[test]
    fn the_view_shows_edits_and_the_place_is_kept() {
        let source = "# Title\n\ntext\n\n".repeat(200);
        let (mut app, _) = app("modes", source.as_bytes());
        app.toggle_mode();
        app.view.show_source(source.len() / 2);
        let top = app.view.top_source();
        app.toggle_mode();
        assert_eq!(app.editor.cursor(), top);
        app.edit(|e| e.type_text("## New\n\n"));
        app.toggle_mode();
        assert_eq!(app.view_revision, app.editor.revision());
        app.view.select_all();
        assert!(app.view.selected_text().expect("text").contains("New"));
    }
}
