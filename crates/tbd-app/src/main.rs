//! The Markdown viewer.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod chrome;
mod content;
mod file;
mod folder;
mod highlight;
mod links;
mod recovery;
mod sidebar;
mod source_view;
mod state;
mod tab;
mod view;
mod window;

use std::error::Error;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Instant;

use cosmic_text::FontSystem;

use crate::canvas::Canvas;
use crate::file::Loaded;

const USAGE: &str = "\
Usage: tbd-app [OPTIONS] [FILE...] [FOLDER]

Each file opens in its own tab. A folder is shown in the sidebar.

Options:
  --edit                 start in source mode (implied for a file that does not exist)
  --split                start with source and formatted view side by side
  --sidebar              start with the sidebar (implied by a folder)
  --dark                 start with the dark theme
  --timing               print the time to the first frame and the memory use, then exit
  --screenshot OUT.ppm   render the window to an image without opening it
  --size WxH             window or image size in pixels (default 1000x800)
  -h, --help             show this help

Keys: F10 menu; Ctrl+O open file; Ctrl+Shift+O open folder; Ctrl+R open recent; Ctrl+N new;
Ctrl+Shift+F find in all files of the folder;
Ctrl+Shift+S save as; Ctrl+F find; Ctrl+H replace; F3/Shift+F3 next/previous match;
in the find bar Alt+C case, Alt+W whole word, Alt+R regular expression, Ctrl+Enter
replace all. Ctrl+E preview/source; Ctrl+P split view; Ctrl+B sidebar; Ctrl+S save; F5 reload;
Ctrl+Tab and Ctrl+Shift+Tab next and previous tab; Ctrl+W close tab; Ctrl+Q quit;
Ctrl +/-/0 zoom; Ctrl+D dark theme.
View: arrows, Page Up/Down, Space, Home, End scroll; Alt+Left back.
Source: Ctrl+Z/Ctrl+Y undo and redo; Ctrl+X/C/V clipboard; Tab/Shift+Tab indent.
Both: drag selects, double click selects a word; Ctrl+A all. Click follows links in the view;
middle click closes a tab.";

const WELCOME: &str = "# tbd viewer\n\nStart with a file: `tbd-app notes.md`\n";

#[derive(Clone)]
pub struct Args {
    pub files: Vec<PathBuf>,
    pub folder: Option<PathBuf>,
    pub edit: bool,
    pub split: bool,
    pub sidebar: bool,
    pub dark: bool,
    pub timing: bool,
    pub screenshot: Option<PathBuf>,
    pub size: (u32, u32),
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut args = Args {
        files: Vec::new(),
        folder: None,
        edit: false,
        split: false,
        sidebar: false,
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
            Some("--split") => args.split = true,
            Some("--sidebar") => args.sidebar = true,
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
            _ => {
                let path = PathBuf::from(argument);
                if path.is_dir() {
                    args.folder = Some(path);
                } else {
                    args.files.push(path);
                }
            }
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

fn screenshot(args: Args, loaded: Loaded, out: &PathBuf) -> Result<(), Box<dyn Error>> {
    let (width, height) = (args.size.0 as usize, args.size.1 as usize);
    let mut pixels = vec![0; width * height];
    let mut app = window::App::new(Instant::now(), args, loaded, FontSystem::new());
    app.render(&mut Canvas::new(&mut pixels, width, height));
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
    let loaded = load(args.files.first())?;
    match fonts {
        Some(fonts) => window::run(started, args, loaded, fonts),
        None => {
            let out = args.screenshot.clone().unwrap_or_default();
            screenshot(args, loaded, &out)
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
