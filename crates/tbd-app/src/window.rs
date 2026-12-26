//! Window, input and presentation. Redraws only on events, so an idle viewer uses no CPU.

use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::Instant;

use cosmic_text::{FontSystem, SwashCache};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Theme, Window, WindowId};

use crate::canvas::Canvas;
use crate::view::View;
use crate::{Args, content, load};

struct Screen {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct App {
    started: Instant,
    args: Args,
    view: View,
    fonts: FontSystem,
    swash: SwashCache,
    screen: Option<Screen>,
    modifiers: ModifiersState,
    zoom: f32,
    pointer: (f64, f64),
    dragging: bool,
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
        dragging: false,
        error: None,
    };
    events.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

impl App {
    fn open(&mut self, events: &ActiveEventLoop) -> Result<Screen, Box<dyn Error>> {
        let name = self
            .args
            .file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| format!("{} – tbd", n.to_string_lossy()))
            .unwrap_or_else(|| "tbd".to_owned());
        let attributes = Window::default_attributes()
            .with_title(name)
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
            Ok(source) => self.view.set_items(content::build(&source)),
            // The old content stays on screen, for example while the file is being replaced.
            Err(message) => eprintln!("tbd-app: {message}"),
        }
    }

    fn drag_to(&mut self, y: f64) {
        if let Some(screen) = &self.screen {
            let height = f64::from(screen.window.inner_size().height.max(1));
            self.view.jump(&mut self.fonts, (y / height) as f32);
            screen.window.request_redraw();
        }
    }

    fn key(&mut self, events: &ActiveEventLoop, key: &Key) {
        let line = 48.0 * self.zoom;
        let page = self.view.page();
        if self.modifiers.control_key() {
            match key.as_ref() {
                Key::Character("q" | "w") => events.exit(),
                Key::Character("d") => self.view.toggle_theme(),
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
                if self.dragging {
                    self.drag_to(position.y);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.dragging =
                    state == ElementState::Pressed && self.view.on_scrollbar(self.pointer.0 as f32);
                if self.dragging {
                    self.drag_to(self.pointer.1);
                }
            }
            _ => {}
        }
    }
}
