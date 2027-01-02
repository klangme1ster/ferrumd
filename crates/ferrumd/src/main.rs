//! The Markdown viewer.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod chrome;
mod compose;
mod content;
#[cfg(target_os = "linux")]
mod drops;
mod file;
mod folder;
mod highlight;
mod html;
mod icon;
mod images;
mod keys;
mod languages;
mod links;
mod names;
mod recovery;
mod report;
mod scroll;
mod sidebar;
mod source_view;
mod state;
mod tab;
mod theme;
mod view;
mod window;

use std::error::Error;
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Instant;

use cosmic_text::FontSystem;

use crate::canvas::Canvas;
use crate::file::Loaded;
use crate::sidebar::is_image;
use crate::theme::{THEMES, Theme};

/// The help text. README.md and README.de.md describe the same options and keys.
const USAGE: &str = "\
Usage: ferrumd [OPTIONS] [FILE...] [FOLDER]

Each file opens in its own tab. A folder is shown in the sidebar. Without either, the files of the
last run are opened again.

Options:
  --edit                 start in source mode (implied for a file that does not exist)
  --split                start with source and formatted view side by side
  --sidebar              start with the sidebar (implied by a folder)
  --dark                 start with the dark theme
  --theme NAME           start with this theme of the menu, for example 'One Dark'
  --timing               print the time to the first frame and the memory use, then exit
  --screenshot OUT.ppm   render the window to an image without opening it
  --size WxH             window or image size in pixels (default: as the last
                         time, at first and for an image 1000x800)
  --at X,Y               place of the window on the desktop in pixels; the next
                         start does not remember it
  -h, --help             show this help

Keys: F1 help; F10 menu; Ctrl+O open file; Ctrl+Shift+O open folder; Ctrl+R open recent; Ctrl+N new;
Ctrl+S save; Ctrl+Shift+S save as; F5 reload; Ctrl+W close tab; Ctrl+Q quit; Ctrl+Tab and
Ctrl+Shift+Tab tab used before and back; Ctrl+Page Down/Up next and previous tab;
Ctrl+E preview/source; Ctrl+P split view; Ctrl+J sidebar; Ctrl +/-/0 or Ctrl+wheel text size;
Ctrl+D dark mode; Ctrl+F find; Ctrl+H replace; F3/Shift+F3 next/previous match;
Ctrl+T find a file by its name; Ctrl+Shift+F find in all files of the folder; in the find bar Alt+C case, Alt+W whole word,
Alt+R regular expression, Ctrl+Enter replace all.
Preview: arrows, Page Up/Down, Space, Home, End scroll; Alt+Left back. A click into the text
starts editing it, Esc ends that; Ctrl+click follows links meanwhile.
Editing: Ctrl+Z/Ctrl+Y undo and redo; Ctrl+X/C/V clipboard; Ctrl+Shift+C copy without markers;
Ctrl+B bold; Ctrl+I italic; Ctrl+` code; Tab/Shift+Tab indent or next/previous table cell;
Shift+Enter new line in the paragraph.
Everywhere: drag selects, double click selects a word; Ctrl+A all; middle click closes a tab;
right click on a tab or in the file tree offers more;
files and folders dropped on the window are opened.";

/// The start screen when no file is given.
const WELCOME: &str =
    "# FerruMD\n\nOpen a file with `Ctrl+O` or the menu **☰**. `F1` shows the help.\n";

/// Width and height of the window the first time, and of an image.
pub const DEFAULT_SIZE: (u32, u32) = (1000, 800);

/// The command line.
#[derive(Clone)]
pub struct Args {
    pub files: Vec<PathBuf>,
    pub folder: Option<PathBuf>,
    pub edit: bool,
    pub split: bool,
    pub sidebar: bool,
    pub dark: bool,
    /// Goes before `dark`.
    pub theme: Option<&'static Theme>,
    pub timing: bool,
    pub screenshot: Option<PathBuf>,
    /// Width and height in pixels.
    /// Without a wish the window is as large as the last time.
    pub size: Option<(u32, u32)>,
    /// Left upper corner of the window on the desktop.
    pub at: Option<(i32, i32)>,
}

/// Reads the command line without the program name; `None` asks for the help text.
fn parse_args(mut input: impl Iterator<Item = OsString>) -> Result<Option<Args>, String> {
    let mut args = Args {
        files: Vec::new(),
        folder: None,
        edit: false,
        split: false,
        sidebar: false,
        dark: false,
        theme: None,
        timing: false,
        screenshot: None,
        size: None,
        at: None,
    };
    while let Some(argument) = input.next() {
        match argument.to_str() {
            Some("-h" | "--help") => return Ok(None),
            Some("--edit") => args.edit = true,
            Some("--split") => args.split = true,
            Some("--sidebar") => args.sidebar = true,
            Some("--dark") => args.dark = true,
            Some("--theme") => {
                let name = input.next().ok_or("--theme needs a name")?;
                let theme = name.to_str().and_then(Theme::find);
                args.theme = Some(theme.ok_or_else(|| {
                    let names = THEMES.map(|theme| theme.name).join(", ");
                    format!("--theme needs one of: {names}")
                })?);
            }
            Some("--timing") => args.timing = true,
            Some("--screenshot") => {
                let path = input.next().ok_or("--screenshot needs a path")?;
                args.screenshot = Some(path.into());
            }
            Some("--size") => {
                let value = input.next().ok_or("--size needs WxH")?;
                let size = value
                    .to_str()
                    .and_then(|v| v.split_once('x'))
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|&(w, h)| (1..=8192).contains(&w) && (1..=8192).contains(&h))
                    .ok_or("--size needs WxH, each between 1 and 8192")?;
                args.size = Some(size);
            }
            Some("--at") => {
                let value = input.next().ok_or("--at needs X,Y")?;
                let at = value
                    .to_str()
                    .and_then(|v| v.split_once(','))
                    .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))
                    .ok_or("--at needs X,Y")?;
                args.at = Some(at);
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
        Some(path) if is_image(path) => file::load_image(path),
        Some(path) => file::load(path),
        None => Ok(start_screen()),
    }
}

/// The text of the start screen.
pub fn start_screen() -> Loaded {
    Loaded {
        text: keys::shown(WELCOME),
        ..Loaded::default()
    }
}

/// Draws one frame into an image file, for tests and documentation.
fn screenshot(args: Args, loaded: Loaded, out: &PathBuf) -> Result<(), Box<dyn Error>> {
    let (width, height) = args.size.unwrap_or(DEFAULT_SIZE);
    let (width, height) = (width as usize, height as usize);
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

/// Loads the first file and opens the window or writes the screenshot.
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
    let args = match parse_args(std::env::args_os().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => {
            println!("{}", keys::shown(USAGE));
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("ferrumd: {message}\n\n{}", keys::shown(USAGE));
            return ExitCode::from(2);
        }
    };
    match run(started, args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ferrumd: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Option<Args>, String> {
        parse_args(line.split_whitespace().map(OsString::from))
    }

    #[test]
    fn the_command_line_is_understood() {
        let args = parse("--split --dark a.md --size 300x200 . b.md --screenshot out.ppm");
        let args = args.expect("valid").expect("no help");
        assert!(args.split && args.dark && !args.edit && !args.sidebar && !args.timing);
        assert_eq!(args.files, [PathBuf::from("a.md"), PathBuf::from("b.md")]);
        assert_eq!(args.folder, Some(PathBuf::from(".")));
        assert_eq!(
            (args.size, args.screenshot),
            (Some((300, 200)), Some("out.ppm".into()))
        );
        let placed = parse("--at -1200,40 a.md")
            .expect("valid")
            .expect("no help");
        assert_eq!((placed.at, placed.files.len()), (Some((-1200, 40)), 1));
        let named = parse("--theme DARK").expect("valid").expect("no help");
        assert_eq!(named.theme.map(|theme| theme.name), Some("Dark"));
        assert!(parse("a.md --help").expect("valid").is_none());
        for wrong in [
            "--nonsense",
            "--theme",
            "--theme nonsense",
            "--size",
            "--size 0x5",
            "--size 9000x5",
            "--at",
            "--at 5",
            "--at 5,x",
            "--screenshot",
        ] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_screenshot_is_a_complete_image() {
        let out = std::env::temp_dir().join(format!("ferrumd-shot-{}.ppm", std::process::id()));
        let args = parse("--size 60x40").expect("valid").expect("no help");
        screenshot(args, load(None).expect("welcome"), &out).expect("written");
        let image = std::fs::read(&out).expect("image");
        let head = b"P6\n60 40\n255\n";
        assert!(image.starts_with(head));
        assert_eq!(image.len(), head.len() + 60 * 40 * 3);
        let _ = std::fs::remove_file(&out);
    }
}
