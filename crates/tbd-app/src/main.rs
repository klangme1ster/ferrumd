//! The Markdown viewer.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod content;
mod file;
mod links;
mod source_view;
mod view;
mod window;

use std::error::Error;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Instant;

use cosmic_text::{FontSystem, SwashCache};
use tbd_editor::Editor;

use crate::canvas::Canvas;
use crate::file::Loaded;
use crate::source_view::SourceView;
use crate::view::View;

const USAGE: &str = "\
Usage: tbd-app [OPTIONS] [FILE]

Options:
  --edit                 start in source mode (implied for a file that does not exist)
  --dark                 start with the dark theme
  --timing               print the time to the first frame and the memory use, then exit
  --screenshot OUT.ppm   render the first page to an image without opening a window
  --size WxH             window or image size in pixels (default 1000x800)
  -h, --help             show this help

Keys: Ctrl+E switches between the formatted view and the source; Ctrl+S saves;
F5 reloads; Ctrl +/-/0 zoom; Ctrl+D dark theme; Ctrl+Q quits.
View: arrows, Page Up/Down, Space, Home, End scroll; Alt+Left back.
Source: Ctrl+Z/Ctrl+Y undo and redo; Ctrl+X/C/V clipboard; Tab/Shift+Tab indent.
Both: drag selects, double click selects a word; Ctrl+A all. Click follows links in the view.";

const WELCOME: &str = "# tbd viewer\n\nStart with a file: `tbd-app notes.md`\n";

pub struct Args {
    pub file: Option<PathBuf>,
    pub edit: bool,
    pub dark: bool,
    pub timing: bool,
    pub screenshot: Option<PathBuf>,
    pub size: (u32, u32),
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut args = Args {
        file: None,
        edit: false,
        dark: false,
        timing: false,
        screenshot: None,
        size: (1000, 800),
    };
    let mut input = std::env::args_os().skip(1);
    while let Some(argument) = input.next() {
        match argument.to_str() {
            Some("-h" | "--help") => return Ok(None),
            Some("--edit") => args.edit = true,
            Some("--dark") => args.dark = true,
            Some("--timing") => args.timing = true,
            Some("--screenshot") => {
                let path = input.next().ok_or("--screenshot needs a path")?;
                args.screenshot = Some(path.into());
            }
            Some("--size") => {
                let value = input.next().ok_or("--size needs WxH")?;
                args.size = value
                    .to_str()
                    .and_then(|v| v.split_once('x'))
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|&(w, h)| (1..=8192).contains(&w) && (1..=8192).contains(&h))
                    .ok_or("--size needs WxH, each between 1 and 8192")?;
            }
            Some(option) if option.starts_with('-') => {
                return Err(format!("unknown option {option}"));
            }
            _ => args.file = Some(argument.into()),
        }
    }
    Ok(Some(args))
}

/// The file's content, or the welcome text without a file name.
pub fn load(path: Option<&PathBuf>) -> Result<Loaded, String> {
    match path {
        Some(path) => file::load(path),
        None => Ok(Loaded {
            text: WELCOME.to_owned(),
            bom: false,
            read_only: false,
            stamp: None,
        }),
    }
}

fn screenshot(args: &Args, text: String, out: &PathBuf) -> Result<(), Box<dyn Error>> {
    let (width, height) = (args.size.0 as usize, args.size.1 as usize);
    let mut pixels = vec![0; width * height];
    let mut canvas = Canvas {
        pixels: &mut pixels,
        width,
        height,
    };
    let (mut fonts, mut swash) = (FontSystem::new(), SwashCache::new());
    let mut view = View::new(content::build(text.clone()));
    view.dark = args.dark;
    if args.edit {
        let mut editor = Editor::new(text);
        let mut source = SourceView::default();
        source.sync(&mut editor, width as f32, height as f32, 1.0);
        canvas.clear(view.theme().background);
        source.draw(&mut fonts, &mut swash, &mut canvas, view.theme(), &editor);
    } else {
        view.resize(width as f32, height as f32, 1.0);
        view.draw(&mut fonts, &mut swash, &mut canvas);
    }
    let mut file = std::io::BufWriter::new(std::fs::File::create(out)?);
    write!(file, "P6\n{width} {height}\n255\n")?;
    for pixel in pixels {
        file.write_all(&pixel.to_be_bytes()[1..])?;
    }
    file.flush()?;
    Ok(())
}

fn run(started: Instant, args: Args) -> Result<(), Box<dyn Error>> {
    // Scanning the system fonts is the slowest part of the start; do it on the side.
    let fonts = args
        .screenshot
        .is_none()
        .then(|| thread::spawn(FontSystem::new));
    let loaded = load(args.file.as_ref())?;
    match fonts {
        Some(fonts) => window::run(started, args, loaded, fonts),
        None => {
            let out = args.screenshot.clone().unwrap_or_default();
            screenshot(&args, loaded.text, &out)
        }
    }
}

fn main() -> ExitCode {
    let started = Instant::now();
    let args = match parse_args() {
        Ok(Some(args)) => args,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("tbd-app: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(started, args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tbd-app: {error}");
            ExitCode::FAILURE
        }
    }
}
