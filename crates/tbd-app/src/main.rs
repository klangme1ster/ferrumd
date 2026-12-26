//! The Markdown viewer.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod content;
mod links;
mod view;
mod window;

use std::error::Error;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Instant;

use cosmic_text::{FontSystem, SwashCache};

use crate::canvas::Canvas;
use crate::view::View;

const USAGE: &str = "\
Usage: tbd-app [OPTIONS] [FILE]

Options:
  --dark                 start with the dark theme
  --timing               print the time to the first frame and the memory use, then exit
  --screenshot OUT.ppm   render the first page to an image without opening a window
  --size WxH             window or image size in pixels (default 1000x800)
  -h, --help             show this help

Keys: arrows, Page Up/Down, Space, Home, End scroll; Ctrl +/-/0 zoom;
F5 reload; Alt+Left back; Ctrl+A select all; Ctrl+C copy; Esc clear selection;
Ctrl+D dark theme; Ctrl+Q quit.
Mouse: drag selects, double click selects a word, click follows links.";

const WELCOME: &str = "# tbd viewer\n\nStart with a file: `tbd-app notes.md`\n";

pub struct Args {
    pub file: Option<PathBuf>,
    pub dark: bool,
    pub timing: bool,
    pub screenshot: Option<PathBuf>,
    pub size: (u32, u32),
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut args = Args {
        file: None,
        dark: false,
        timing: false,
        screenshot: None,
        size: (1000, 800),
    };
    let mut input = std::env::args_os().skip(1);
    while let Some(argument) = input.next() {
        match argument.to_str() {
            Some("-h" | "--help") => return Ok(None),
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

/// Invalid UTF-8 is shown with replacement characters; the viewer never writes the file.
pub fn load(path: Option<&PathBuf>) -> Result<String, String> {
    let Some(path) = path else {
        return Ok(WELCOME.to_owned());
    };
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

fn screenshot(args: &Args, mut view: View, out: &PathBuf) -> Result<(), Box<dyn Error>> {
    let (width, height) = (args.size.0 as usize, args.size.1 as usize);
    let mut pixels = vec![0; width * height];
    let mut canvas = Canvas {
        pixels: &mut pixels,
        width,
        height,
    };
    view.resize(width as f32, height as f32, 1.0);
    view.draw(&mut FontSystem::new(), &mut SwashCache::new(), &mut canvas);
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
    let source = load(args.file.as_ref())?;
    let mut view = View::new(content::build(source));
    view.dark = args.dark;
    match fonts {
        Some(fonts) => window::run(started, args, view, fonts),
        None => {
            let out = args.screenshot.clone().unwrap_or_default();
            screenshot(&args, view, &out)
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
