//! Window, input and presentation. Redraws only on events, so an idle viewer uses no CPU.

use std::error::Error;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cosmic_text::{FontSystem, SwashCache};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Theme, Window, WindowId};

use crate::canvas::Canvas;
use crate::links::{self, Target};
use crate::view::View;
use crate::{Args, content, load};

struct Screen {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Pointer movement that turns a click into a drag.
const DRAG_DISTANCE: f64 = 4.0;

/// What holding the left button does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    None,
    Scrollbar,
    /// Pressed at this point; still a click if it does not move.
    Pressed(f64, f64),
    Selecting,
}

struct App {
    /// Opened on the first copy and kept, because on X11 the copying program serves the text.
    clipboard: Option<arboard::Clipboard>,
    started: Instant,
    args: Args,
    view: View,
    fonts: FontSystem,
    swash: SwashCache,
    screen: Option<Screen>,
    modifiers: ModifiersState,
    zoom: f32,
    pointer: (f64, f64),
    drag: Drag,
    last_click: Option<(Instant, f64, f64)>,
    cursor: CursorIcon,
    /// Files and positions to return to with Alt+Left.
    history: Vec<(Option<PathBuf>, (usize, f32))>,
    error: Option<Box<dyn Error>>,
}

pub fn run(
    started: Instant,
    args: Args,
    view: View,
    fonts: JoinHandle<FontSystem>,
) -> Result<(), Box<dyn Error>> {
    let events = EventLoop::new()?;
    events.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        started,
        args,
        view,
        fonts: fonts.join().map_err(|_| "loading the fonts failed")?,
        swash: SwashCache::new(),
        screen: None,
        modifiers: ModifiersState::empty(),
        zoom: 1.0,
        pointer: (0.0, 0.0),
        drag: Drag::None,
        clipboard: None,
        last_click: None,
        cursor: CursorIcon::Default,
        history: Vec::new(),
        error: None,
    };
    events.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

impl App {
    fn title(&self) -> String {
        self.args
            .file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| format!("{} – tbd", n.to_string_lossy()))
            .unwrap_or_else(|| "tbd".to_owned())
    }

    fn open(&mut self, events: &ActiveEventLoop) -> Result<Screen, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title(self.title())
            .with_inner_size(PhysicalSize::new(self.args.size.0, self.args.size.1));
        let window = Rc::new(events.create_window(attributes)?);
        if window.theme() == Some(Theme::Dark) && !self.view.dark {
            self.view.toggle_theme();
        }
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window.clone())?;
        window.request_redraw();
        Ok(Screen { window, surface })
    }

    fn redraw(&mut self) -> Result<(), Box<dyn Error>> {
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
        let scale = screen.window.scale_factor() as f32 * self.zoom;
        self.view
            .resize(size.width as f32, size.height as f32, scale);
        let mut buffer = screen.surface.buffer_mut()?;
        let mut canvas = Canvas {
            pixels: &mut buffer,
            width: size.width as usize,
            height: size.height as usize,
        };
        self.view
            .draw(&mut self.fonts, &mut self.swash, &mut canvas);
        screen.window.pre_present_notify();
        buffer.present()?;
        Ok(())
    }

    fn redraw_later(&self) {
        if let Some(screen) = &self.screen {
            screen.window.request_redraw();
        }
    }

    fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(0.5, 3.0);
        // The cached glyph images belong to the old size.
        self.swash = SwashCache::new();
    }

    fn reload(&mut self) {
        match load(self.args.file.as_ref()) {
            Ok(source) => self.view.set_document(content::build(source)),
            // The old content stays on screen, for example while the file is being replaced.
            Err(message) => eprintln!("tbd-app: {message}"),
        }
    }

    fn scroll_to(&mut self, y: f64) {
        if let Some(screen) = &self.screen {
            let height = f64::from(screen.window.inner_size().height.max(1));
            self.view.jump(&mut self.fonts, (y / height) as f32);
            screen.window.request_redraw();
        }
    }

    /// Shows another file; false (and nothing changes) if it cannot be read.
    fn show(&mut self, file: Option<PathBuf>) -> bool {
        match load(file.as_ref()) {
            Ok(source) => {
                self.view.set_document(content::build(source));
                self.view.home();
                self.args.file = file;
                if let Some(screen) = &self.screen {
                    screen.window.set_title(&self.title());
                }
                true
            }
            Err(message) => {
                eprintln!("tbd-app: {message}");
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
                    eprintln!("tbd-app: cannot open {address}: {error}");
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
            Target::Refused => eprintln!("tbd-app: not opening {link}"),
        }
        self.redraw_later();
    }

    fn back(&mut self) {
        let Some((file, position)) = self.history.pop() else {
            return;
        };
        if file == self.args.file || self.show(file) {
            self.view.restore(&mut self.fonts, position);
        }
    }

    fn copy(&mut self) {
        let Some(text) = self.view.selected_text() else {
            return;
        };
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new()
                .inspect_err(|error| eprintln!("tbd-app: no clipboard: {error}"))
                .ok();
        }
        if let Some(clipboard) = &mut self.clipboard
            && let Err(error) = clipboard.set_text(text)
        {
            eprintln!("tbd-app: copying failed: {error}");
        }
    }

    fn press(&mut self) {
        let (x, y) = self.pointer;
        if self.view.on_scrollbar(x as f32) {
            self.drag = Drag::Scrollbar;
            self.scroll_to(y);
            return;
        }
        let Some(at) = self.view.hit(&mut self.fonts, x as f32, y as f32) else {
            return;
        };
        let double = self.last_click.is_some_and(|(time, cx, cy)| {
            time.elapsed() < DOUBLE_CLICK && (cx - x).hypot(cy - y) < DRAG_DISTANCE
        });
        self.last_click = Some((Instant::now(), x, y));
        if self.modifiers.shift_key() {
            self.view.extend_selection(at);
            self.drag = Drag::Selecting;
        } else if double {
            self.view.select_word(at);
            self.drag = Drag::None;
        } else {
            self.view.start_selection(at);
            self.drag = Drag::Pressed(x, y);
        }
        self.redraw_later();
    }

    fn release(&mut self) {
        if let Drag::Pressed(x, y) = self.drag
            && let Some(link) = self.view.link_at(&mut self.fonts, x as f32, y as f32)
        {
            self.follow(&link);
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
                // Dragging beyond the window edge scrolls along.
                let height = self
                    .screen
                    .as_ref()
                    .map_or(0.0, |s| f64::from(s.window.inner_size().height));
                let beyond = y.min(0.0) + (y - height).max(0.0);
                self.view.scroll(&mut self.fonts, beyond as f32);
                if let Some(at) = self.view.hit(&mut self.fonts, x as f32, y as f32) {
                    self.view.extend_selection(at);
                }
                self.redraw_later();
            }
            Drag::None => self.update_cursor(),
        }
    }

    fn update_cursor(&mut self) {
        let (x, y) = (self.pointer.0 as f32, self.pointer.1 as f32);
        let cursor = if self.view.on_scrollbar(x) {
            CursorIcon::Default
        } else if self.view.link_at(&mut self.fonts, x, y).is_some() {
            CursorIcon::Pointer
        } else {
            CursorIcon::Text
        };
        if cursor != self.cursor
            && let Some(screen) = &self.screen
        {
            screen.window.set_cursor(cursor);
            self.cursor = cursor;
        }
    }

    fn key(&mut self, events: &ActiveEventLoop, key: &Key) {
        let line = 48.0 * self.zoom;
        let page = self.view.page();
        if self.modifiers.alt_key() {
            match key.as_ref() {
                Key::Named(NamedKey::ArrowLeft) => self.back(),
                _ => return,
            }
        } else if self.modifiers.control_key() {
            match key.as_ref() {
                Key::Character("q" | "w") => events.exit(),
                Key::Character("d") => self.view.toggle_theme(),
                Key::Character("a") => self.view.select_all(),
                Key::Character("c") | Key::Named(NamedKey::Insert) => self.copy(),
                Key::Character("+" | "=") => self.set_zoom(self.zoom * 1.1),
                Key::Character("-") => self.set_zoom(self.zoom / 1.1),
                Key::Character("0") => self.set_zoom(1.0),
                _ => return,
            }
        } else {
            let fonts = &mut self.fonts;
            match key.as_ref() {
                Key::Named(NamedKey::ArrowDown) => self.view.scroll(fonts, line),
                Key::Named(NamedKey::ArrowUp) => self.view.scroll(fonts, -line),
                Key::Named(NamedKey::PageDown) => self.view.scroll(fonts, page),
                Key::Named(NamedKey::PageUp) => self.view.scroll(fonts, -page),
                Key::Named(NamedKey::Space) if self.modifiers.shift_key() => {
                    self.view.scroll(fonts, -page);
                }
                Key::Named(NamedKey::Space) => self.view.scroll(fonts, page),
                Key::Named(NamedKey::Home) => self.view.home(),
                Key::Named(NamedKey::End) => self.view.end(fonts),
                Key::Named(NamedKey::F5) => self.reload(),
                Key::Named(NamedKey::Escape) => self.view.clear_selection(),
                _ => return,
            }
        }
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
            WindowEvent::CloseRequested => events.exit(),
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
                self.key(events, &event.logical_key);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let pixels = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => -lines * 56.0 * self.zoom,
                    MouseScrollDelta::PixelDelta(position) => -position.y as f32,
                };
                self.view.scroll(&mut self.fonts, pixels);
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
