//! Images of a document: finding, decoding and shrinking them.
//!
//! The size comes from the head of the file, so that the layout is right at once. The pixels are
//! decoded in another thread when the image comes into view, and only kept in the size in which
//! they are shown. Images from the web are never loaded: reading a text must not contact anyone.

use std::cell::Cell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::thread;

use png::Transformations;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::fontdb::{Database, Family, Query};
use resvg::usvg::{self, FontdbResolver};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::html::{self, Part};
use crate::links::percent_decode;

/// Images with more pixels are not shown; decoding them would take too much memory.
const PIXEL_LIMIT: u64 = 64_000_000;
/// Widest and highest image in pixels.
const SIDE_LIMIT: u32 = 32_000;
/// Pixels of images out of view that are kept, for scrolling back. 32 MB.
const KEPT_PIXELS: usize = 8_000_000;
/// Bytes read at once. The size of an SVG image has to be within the first ones.
const HEAD: usize = 16 * 1024;
/// Largest SVG file.
const SVG_LIMIT: u64 = 16_000_000;
/// Stack of the threads; the elements of an SVG image can be nested deeply.
const STACK: usize = 16 * 1024 * 1024;
/// Images that are decoded at the same time.
const THREADS: usize = 2;

/// Called when an image is ready, see `on_ready`.
type Wake = Mutex<Box<dyn Fn() + Send>>;
static WAKE: OnceLock<Wake> = OnceLock::new();

/// Sets what wakes the window when an image is ready. Without it, as in tests and for
/// screenshots, images are decoded at once.
pub fn on_ready(wake: impl Fn() + Send + 'static) {
    let _ = WAKE.set(Mutex::new(Box::new(wake)));
}

/// Whether a thread can wake the window.
pub fn can_wake() -> bool {
    WAKE.get().is_some()
}

/// Wakes the window from another thread.
pub fn wake() {
    if let Some(wake) = WAKE.get()
        && let Ok(wake) = wake.lock()
    {
        wake();
    }
}

/// Pixels as they are drawn: `0xAARRGGBB`, colors multiplied by alpha.
#[derive(Debug, PartialEq)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

impl Bitmap {
    /// Whether it has this width and height.
    fn is(&self, (width, height): (usize, usize)) -> bool {
        (self.width, self.height) == (width, height)
    }
}

/// An image whose file was found.
struct Image {
    path: PathBuf,
    /// In image pixels, after turning.
    size: (u32, u32),
    /// The sizes in which it is shown, newest last. Made when they are needed, and dropped to save
    /// memory.
    bitmaps: Vec<Ready>,
    /// Set while a thread makes a bitmap.
    coming: Option<Receiver<Option<Bitmap>>>,
}

/// A bitmap that can be drawn.
struct Ready {
    bitmap: Bitmap,
    /// It was drawn since the last call of `tidy`.
    seen: Cell<bool>,
}

/// All images of a document by their address in the text.
#[derive(Default)]
pub struct Images {
    /// Addresses are relative to this folder.
    folder: Option<PathBuf>,
    /// `None` for images that cannot be shown.
    known: HashMap<Rc<str>, Option<Image>>,
}

impl Images {
    /// Sets the folder of the document.
    pub fn set_folder(&mut self, folder: Option<&Path>) {
        if self.folder.as_deref() != folder {
            self.folder = folder.map(Path::to_path_buf);
            self.known.clear();
        }
    }

    /// Forgets everything, so that changed files are read again.
    pub fn forget(&mut self) {
        self.known.clear();
    }

    /// Frees the pixels, for a document that is not shown.
    pub fn release(&mut self) {
        for image in self.known.values_mut().flatten() {
            image.bitmaps.clear();
        }
    }

    /// Width and height of an image in pixels; `None` if it cannot be shown.
    pub fn size(&mut self, address: &Rc<str>) -> Option<(u32, u32)> {
        if !self.known.contains_key(address) {
            let image = locate(address, self.folder.as_deref()).and_then(|path| {
                Some(Image {
                    size: read_size(&path)?,
                    path,
                    bitmaps: Vec::new(),
                    coming: None,
                })
            });
            self.known.insert(address.clone(), image);
        }
        Some(self.known.get(address)?.as_ref()?.size)
    }

    /// Makes sure the pixels are there or on their way, in the given size.
    pub fn prepare(&mut self, address: &str, width: usize, height: usize) {
        let images = self.known.values().flatten();
        let busy = WAKE.get().is_some() && images.filter(|i| i.coming.is_some()).count() >= THREADS;
        let Some(Some(image)) = self.known.get_mut(address) else {
            return;
        };
        let fits = image.bitmaps.iter().any(|b| b.bitmap.is((width, height)));
        // When a thread is done, the window is drawn again and gets here for the next image.
        if fits || busy || image.coming.is_some() {
            return;
        }
        let path = image.path.clone();
        let (send, receive) = channel();
        let work = move || {
            let _ = send.send(draw(&path, width, height));
        };
        if let Some(wake) = WAKE.get() {
            let run = move || {
                work();
                if let Ok(wake) = wake.lock() {
                    wake();
                }
            };
            // If there is no thread, the image counts as damaged.
            let _ = thread::Builder::new().stack_size(STACK).spawn(run);
        } else {
            work();
        }
        image.coming = Some(receive);
    }

    /// Takes over finished images. True if one turned out to be damaged and the layout has to be
    /// made again without it.
    pub fn collect(&mut self) -> bool {
        let mut damaged = false;
        for entry in self.known.values_mut() {
            let Some(image) = entry else { continue };
            let Some(receiver) = &image.coming else {
                continue;
            };
            match receiver.try_recv() {
                Ok(Some(bitmap)) => {
                    let seen = Cell::new(true);
                    image.bitmaps.push(Ready { bitmap, seen });
                    image.coming = None;
                }
                Err(TryRecvError::Empty) => {}
                Ok(None) | Err(TryRecvError::Disconnected) => {
                    *entry = None;
                    damaged = true;
                }
            }
        }
        damaged
    }

    /// The pixels, if they are ready. For a moment they can have an older size.
    pub fn bitmap(&self, address: &str, size: (usize, usize)) -> Option<&Bitmap> {
        let bitmaps = &self.known.get(address)?.as_ref()?.bitmaps;
        let exact = bitmaps.iter().find(|b| b.bitmap.is(size));
        let ready = exact.or(bitmaps.last())?;
        ready.seen.set(true);
        Some(&ready.bitmap)
    }

    /// Drops pixels that were not drawn since the last call: sizes that gave way to others, and
    /// images out of view if there are many.
    pub fn tidy(&mut self) {
        let mut kept = 0;
        for image in self.known.values_mut().flatten() {
            let in_use = image.bitmaps.iter().any(|b| b.seen.get());
            image.bitmaps.retain(|ready| {
                let seen = ready.seen.replace(false);
                if !seen {
                    kept += ready.bitmap.pixels.len();
                }
                seen || (!in_use && kept <= KEPT_PIXELS)
            });
        }
    }
}

/// Whether an address means a file on this computer. Everything that could contact a server does
/// not, also network paths.
pub fn is_local(address: &str) -> bool {
    let path = percent_decode(address).replace('\\', "/");
    let rest = match path.split_once(":/") {
        Some((drive, rest)) if cfg!(windows) && drive.len() == 1 => rest,
        _ => &path,
    };
    !(rest.is_empty() || rest.contains([':', '\0']) || rest.starts_with("//"))
}

/// The file an address means, if it is a local one.
fn locate(address: &str, folder: Option<&Path>) -> Option<PathBuf> {
    if !is_local(address) {
        return None;
    }
    let path = PathBuf::from(percent_decode(address));
    if path.is_absolute() {
        return Some(path);
    }
    Some(folder?.join(path))
}

/// Opens an ordinary file; reading from a device might never end.
fn open(path: &Path) -> Option<BufReader<File>> {
    let is_file = std::fs::metadata(path).ok()?.is_file();
    // The buffer holds all of the head that is needed to recognize a format.
    is_file.then(|| Some(BufReader::with_capacity(HEAD, File::open(path).ok()?)))?
}

/// The formats, recognized by the first bytes and not by the name.
enum Format {
    Png,
    Jpeg,
    Svg,
}

/// Looks at the first bytes without taking them.
fn format(reader: &mut impl BufRead) -> Option<Format> {
    let head = reader.fill_buf().ok()?;
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Format::Png)
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some(Format::Jpeg)
    } else {
        root_tag(&String::from_utf8_lossy(head)).map(|_| Format::Svg)
    }
}

/// The start tag of the root element, if the text is the beginning of an SVG image.
fn root_tag(text: &str) -> Option<String> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if !text.starts_with('<') {
        return None;
    }
    let mut rest = text;
    // Skip the declaration, comments and the document type, which may have a part in brackets.
    loop {
        rest = rest.trim_start();
        let end = if rest.starts_with("<!--") {
            rest.find("-->")? + 3
        } else if rest.starts_with("<?") {
            rest.find("?>")? + 2
        } else if rest.starts_with("<!DOCTYPE") {
            let close = rest.find('>')?;
            match rest[..close].find('[') {
                Some(_) => rest.find("]>")? + 2,
                None => close + 1,
            }
        } else {
            break;
        };
        rest = &rest[end..];
    }
    let (_, part) = html::scan(rest).into_iter().next()?;
    match part {
        Part::Open(name, tag) if name == "svg" => Some(tag.to_owned()),
        _ => None,
    }
}

/// A length in an SVG file in pixels; `None` for shares of the surroundings.
fn svg_length(value: &str) -> Option<f32> {
    let value = value.trim();
    let digits = value.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%');
    let unit = match &value[digits.len()..] {
        "" | "px" => 1.0,
        "pt" => 4.0 / 3.0,
        "pc" => 16.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "em" => 16.0,
        _ => return None,
    };
    let length = digits.parse::<f32>().ok()? * unit;
    (length > 0.0 && length <= SIDE_LIMIT as f32).then_some(length)
}

/// The size in pixels that the start tag of an SVG image asks for.
fn svg_size(tag: &str) -> (u32, u32) {
    let side = |name| html::attribute(tag, name).and_then(|v| svg_length(&v));
    let view: Vec<f32> = html::attribute(tag, "viewBox")
        .unwrap_or_default()
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter_map(|n| n.parse().ok())
        .collect();
    let view = match view[..] {
        [_, _, w, h] if w > 0.0 && h > 0.0 => Some((w, h)),
        _ => None,
    };
    let (width, height) = match (side("width"), side("height"), view) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some((vw, vh))) => (w, w * vh / vw),
        (None, Some(h), Some((vw, vh))) => (h * vw / vh, h),
        (None, None, Some(view)) => view,
        // What browsers use.
        (w, h, None) => (w.unwrap_or(300.0), h.unwrap_or(150.0)),
    };
    let whole = |side: f32| side.round().max(1.0) as u32;
    (whole(width), whole(height))
}

/// The fonts for texts in SVG images, loaded for the first of them.
static SVG_FONTS: LazyLock<FontdbResolver> = LazyLock::new(|| {
    FontdbResolver::new(|| {
        let mut fonts = Database::new();
        fonts.load_system_fonts();
        choose_families(&mut fonts);
        fonts
    })
});

/// Makes the general families of SVG images mean fonts that are installed. resvg takes the serif
/// family for every font that is missing, and draws nothing without it. Most images are diagrams,
/// so a font without serifs serves better there.
fn choose_families(fonts: &mut Database) {
    let first_of = |fonts: &Database, general: Family, names: &[&str], monospaced: bool| {
        let known = std::iter::once(fonts.family_name(&general)).chain(names.iter().copied());
        let installed = |name: &&str| {
            let query = Query {
                families: &[Family::Name(name)],
                ..Query::default()
            };
            fonts.query(&query).is_some()
        };
        let found = known.into_iter().find(installed).map(str::to_owned);
        found.or_else(|| {
            let mut faces = fonts.faces();
            let face = faces.find(|f| f.monospaced == monospaced)?;
            Some(face.families.first()?.0.clone())
        })
    };
    let sans = ["Noto Sans", "DejaVu Sans", "Liberation Sans", "Segoe UI"];
    let mono = [
        "Noto Sans Mono",
        "DejaVu Sans Mono",
        "Liberation Mono",
        "Consolas",
    ];
    let mono = first_of(fonts, Family::Monospace, &mono, true);
    let sans = first_of(fonts, Family::SansSerif, &sans, false).or_else(|| mono.clone());
    if let Some(sans) = sans {
        fonts.set_monospace_family(mono.unwrap_or_else(|| sans.clone()));
        fonts.set_serif_family(sans.clone());
        fonts.set_sans_serif_family(sans);
    }
}

/// Draws an SVG image in a size. It cannot load other files.
fn draw_svg(reader: impl Read, width: usize, height: usize) -> Option<Bitmap> {
    let mut data = Vec::new();
    reader.take(SVG_LIMIT + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 > SVG_LIMIT || !acceptable(width as u32, height as u32) {
        return None;
    }
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
        font: &*SVG_FONTS,
    };
    let tree = usvg::Tree::from_data(&data, &usvg::Options::default(), &resolvers).ok()?;
    let mut pixmap = Pixmap::new(width as u32, height as u32)?;
    let size = tree.size();
    let scale = Transform::from_scale(width as f32 / size.width(), height as f32 / size.height());
    resvg::render(&tree, scale, &mut pixmap.as_mut());
    // The colors are multiplied by alpha here as well.
    let pixels = pixmap
        .pixels()
        .iter()
        .map(|p| u32::from_be_bytes([p.alpha(), p.red(), p.green(), p.blue()]));
    Some(Bitmap {
        width,
        height,
        pixels: pixels.collect(),
    })
}

/// Whether an image of this size is shown.
fn acceptable(width: u32, height: u32) -> bool {
    let sides = 1..=SIDE_LIMIT;
    sides.contains(&width)
        && sides.contains(&height)
        && u64::from(width) * u64::from(height) <= PIXEL_LIMIT
}

/// A decoder that gives eight bits per channel.
fn png_reader<R: BufRead + Seek>(reader: R) -> Option<png::Reader<R>> {
    let limits = png::Limits {
        bytes: PIXEL_LIMIT as usize * 8,
    };
    let mut decoder = png::Decoder::new_with_limits(reader, limits);
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    decoder.read_info().ok()
}

/// A decoder that has read the head of the file.
fn jpeg_reader<R: BufRead + Seek>(reader: R) -> Option<JpegDecoder<R>> {
    let options = DecoderOptions::default()
        .set_max_width(SIDE_LIMIT as usize)
        .set_max_height(SIDE_LIMIT as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(reader, options);
    decoder.decode_headers().ok()?;
    Some(decoder)
}

/// Reads the size from the head of a file.
fn read_size(path: &Path) -> Option<(u32, u32)> {
    let mut reader = open(path)?;
    let (width, height) = match format(&mut reader)? {
        Format::Svg => {
            let head = String::from_utf8_lossy(reader.fill_buf().ok()?);
            svg_size(&root_tag(&head)?)
        }
        Format::Png => png_reader(reader)?.info().size(),
        Format::Jpeg => {
            let decoder = jpeg_reader(reader)?;
            let info = decoder.info()?;
            let size = (u32::from(info.width), u32::from(info.height));
            match decoder.exif().map_or(1, |exif| orientation(exif)) {
                5..=8 => (size.1, size.0),
                _ => size,
            }
        }
    };
    acceptable(width, height).then_some((width, height))
}

/// How a camera was held, from 1 (upright) to 8, as its EXIF data tells.
fn orientation(exif: &[u8]) -> u8 {
    let read = || {
        let exif = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
        let little = exif.starts_with(b"II");
        let number = |at: usize, length: usize| {
            let bytes = exif.get(at..at.checked_add(length)?)?;
            let add = |sum: usize, &byte: &u8| sum << 8 | usize::from(byte);
            Some(if little {
                bytes.iter().rev().fold(0, add)
            } else {
                bytes.iter().fold(0, add)
            })
        };
        let table = number(4, 4)?;
        (0..number(table, 2)?)
            .map(|i| table + 2 + i * 12)
            .find(|&entry| number(entry, 2) == Some(0x0112))
            .and_then(|entry| number(entry + 8, 2))
    };
    match read() {
        Some(value @ 1..=8) => value as u8,
        _ => 1,
    }
}

/// A decoded image in its full size.
struct Raw {
    width: usize,
    height: usize,
    /// 1 gray, 2 gray and alpha, 3 RGB, 4 RGB and alpha.
    channels: usize,
    data: Vec<u8>,
    /// See `orientation`.
    orientation: u8,
}

/// The image of a file in a size.
fn draw(path: &Path, width: usize, height: usize) -> Option<Bitmap> {
    let mut reader = open(path)?;
    match format(&mut reader)? {
        Format::Svg => draw_svg(reader, width, height),
        format => decode(reader, format).map(|raw| raw.resized(width, height)),
    }
}

/// Decodes a file made of pixels completely.
fn decode(reader: BufReader<File>, format: Format) -> Option<Raw> {
    let raw = match format {
        Format::Svg => return None,
        Format::Png => {
            let mut decoder = png_reader(reader)?;
            let (width, height) = decoder.info().size();
            if !acceptable(width, height) {
                return None;
            }
            let mut data = vec![0; decoder.output_buffer_size()?];
            decoder.next_frame(&mut data).ok()?;
            Raw {
                width: width as usize,
                height: height as usize,
                channels: decoder.output_color_type().0.samples(),
                data,
                orientation: 1,
            }
        }
        Format::Jpeg => {
            let mut decoder = jpeg_reader(reader)?;
            let info = decoder.info()?;
            if !acceptable(info.width.into(), info.height.into()) {
                return None;
            }
            let data = decoder.decode().ok()?;
            Raw {
                width: info.width.into(),
                height: info.height.into(),
                channels: decoder.output_colorspace()?.num_components(),
                data,
                orientation: decoder.exif().map_or(1, |exif| orientation(exif)),
            }
        }
    };
    let complete = raw.data.len() >= raw.width * raw.height * raw.channels;
    (complete && (1..=4).contains(&raw.channels)).then_some(raw)
}

/// For each of `to` pixels the first of `from` pixels it is made of, and their shares.
fn shares(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let ratio = from as f32 / to as f32;
    // Shrinking averages all pixels that fall together, enlarging blends the nearest two.
    let reach = ratio.max(1.0);
    (0..to)
        .map(|i| {
            let center = (i as f32 + 0.5) * ratio - 0.5;
            let first = (center - reach).ceil().max(0.0) as usize;
            let last = ((center + reach).floor() as usize).min(from - 1);
            let mut parts: Vec<f32> = (first..=last.max(first))
                .map(|p| (1.0 - (p as f32 - center).abs() / reach).max(0.0))
                .collect();
            let sum: f32 = parts.iter().sum();
            if sum > 0.0 {
                parts.iter_mut().for_each(|part| *part /= sum);
            } else {
                let equal = 1.0 / parts.len() as f32;
                parts.fill(equal);
            }
            (first, parts)
        })
        .collect()
}

impl Raw {
    /// Red, green, blue and alpha of a pixel, colors multiplied by alpha.
    fn pixel(&self, index: usize) -> [f32; 4] {
        let p = &self.data[index * self.channels..][..self.channels];
        let (color, alpha) = match *p {
            [gray] => ([gray; 3], 255),
            [gray, alpha] => ([gray; 3], alpha),
            [r, g, b] => ([r, g, b], 255),
            [r, g, b, alpha] => ([r, g, b], alpha),
            _ => ([0; 3], 0),
        };
        let share = f32::from(alpha) / 255.0;
        let [r, g, b] = color.map(|c| f32::from(c) * share);
        [r, g, b, f32::from(alpha)]
    }

    /// The image turned upright, in the given size.
    fn resized(&self, width: usize, height: usize) -> Bitmap {
        let sideways = self.orientation >= 5;
        // The size before turning.
        let (across, down) = if sideways {
            (height, width)
        } else {
            (width, height)
        };
        let columns = shares(self.width, across);
        let rows = shares(self.height, down);
        // One row after the other is shrunk to the new width and added to the rows it is part of.
        let mut sums = vec![[0.0f32; 4]; across * down];
        let mut line = vec![[0.0f32; 4]; across];
        let mut open = 0;
        for y in 0..self.height {
            while open < down && rows[open].0 + rows[open].1.len() <= y {
                open += 1;
            }
            for (sum, (first, parts)) in line.iter_mut().zip(&columns) {
                *sum = [0.0; 4];
                for (x, part) in (*first..).zip(parts) {
                    let pixel = self.pixel(y * self.width + x);
                    for (channel, value) in sum.iter_mut().zip(pixel) {
                        *channel += value * part;
                    }
                }
            }
            for (row, (first, parts)) in rows.iter().enumerate().skip(open) {
                if *first > y {
                    break;
                }
                let Some(part) = parts.get(y - first) else {
                    continue;
                };
                for (sum, pixel) in sums[row * across..].iter_mut().zip(&line) {
                    for (channel, value) in sum.iter_mut().zip(pixel) {
                        *channel += value * part;
                    }
                }
            }
        }
        let place = |x: usize, y: usize| match self.orientation {
            2 => (across - 1 - x, y),
            3 => (across - 1 - x, down - 1 - y),
            4 => (x, down - 1 - y),
            5 => (y, x),
            6 => (y, down - 1 - x),
            7 => (across - 1 - y, down - 1 - x),
            8 => (across - 1 - y, x),
            _ => (x, y),
        };
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let (x, y) = place(x, y);
                let [r, g, b, a] = sums[y * across + x].map(|c| c.round().clamp(0.0, 255.0) as u32);
                pixels.push(a << 24 | r << 16 | g << 8 | b);
            }
        }
        Bitmap {
            width,
            height,
            pixels,
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Writes an RGBA image whose left half is red and whose right half is transparent.
    pub fn write_png(path: &Path, width: u32, height: u32) {
        let file = File::create(path).expect("create");
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        let pixel = |i: u32| {
            if i % width < width / 2 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 0, 0]
            }
        };
        let data: Vec<u8> = (0..width * height).flat_map(pixel).collect();
        let mut writer = encoder.write_header().expect("header");
        writer.write_image_data(&data).expect("data");
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ferrumd-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        folder
    }

    #[test]
    fn images_are_found_measured_and_shrunk() {
        let folder = folder("images");
        write_png(&folder.join("a b.png"), 400, 200);
        std::fs::write(folder.join("broken.png"), b"\x89PNG\r\n\x1a\nnonsense").expect("write");
        let mut images = Images::default();
        let address: Rc<str> = "a%20b.png".into();
        assert_eq!(images.size(&address), None);
        images.set_folder(Some(&folder));
        assert_eq!(images.size(&address), Some((400, 200)));
        assert!(images.bitmap(&address, (40, 20)).is_none());
        images.prepare(&address, 40, 20);
        assert!(!images.collect());
        let bitmap = images.bitmap(&address, (40, 20)).expect("ready");
        assert_eq!((bitmap.width, bitmap.height), (40, 20));
        assert_eq!(bitmap.pixels.len(), 800);
        assert_eq!((bitmap.pixels[5], bitmap.pixels[35]), (0xffff_0000, 0));
        for wrong in ["broken.png", "missing.png", "."] {
            assert_eq!(images.size(&wrong.into()), None, "{wrong}");
        }
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn each_size_of_an_image_is_kept_while_it_is_shown() {
        let folder = folder("sizes");
        write_png(&folder.join("a.png"), 100, 100);
        let mut images = Images::default();
        images.set_folder(Some(&folder));
        let address: Rc<str> = "a.png".into();
        assert!(images.size(&address).is_some());
        let mut show = |sizes: &[(usize, usize)]| {
            for _ in 0..2 {
                for &(w, h) in sizes {
                    images.prepare(&address, w, h);
                    images.collect();
                    assert!(images.bitmap(&address, (w, h)).expect("ready").is((w, h)));
                }
                images.tidy();
            }
            images.known[&address]
                .as_ref()
                .expect("image")
                .bitmaps
                .len()
        };
        assert_eq!(show(&[(10, 10), (20, 20)]), 2);
        assert_eq!(show(&[(30, 30)]), 1);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn svg_images_are_measured_and_drawn() {
        for (tag, size) in [
            ("<svg width='20' height='10px'>", (20, 10)),
            ("<svg viewBox='0 0 40,30'>", (40, 30)),
            (
                "<svg viewBox='0 0 40 30' width='100%' height='60'>",
                (80, 60),
            ),
            ("<svg width='1in' height='1e9'>", (96, 150)),
            ("<svg>", (300, 150)),
        ] {
            let text = format!(
                "\u{feff}<?xml version='1.0'?>\n<!-- > -->\n<!DOCTYPE svg [<!ENTITY a 'b'>]>{tag}"
            );
            assert_eq!(root_tag(&text).map(|t| svg_size(&t)), Some(size), "{tag}");
        }
        for other in ["svg", "<html><svg>", "<?xml", ""] {
            assert_eq!(root_tag(other), None, "{other}");
        }
        let folder = folder("svg");
        let path = folder.join("a.svg");
        write_png(&folder.join("b.png"), 10, 10);
        let write = |content: &str| {
            let head = "<svg xmlns='http://www.w3.org/2000/svg' width='20' height='10'>";
            std::fs::write(&path, format!("{head}{content}</svg>")).expect("write");
        };
        write(
            "<rect width='10' height='10' fill='#f00'/><image href='b.png' x='10' width='9' height='9'/>",
        );
        assert_eq!(read_size(&path), Some((20, 10)));
        let bitmap = draw(&path, 40, 20).expect("drawn");
        assert_eq!((bitmap.pixels[45], bitmap.pixels[65]), (0xffff_0000, 0));
        // Letters are drawn if there are any fonts, whether the wanted one is installed or not.
        let mut fonts = Database::new();
        fonts.load_system_fonts();
        for family in ["sans-serif", "monospace", "serif", "Not Installed"] {
            write(&format!("<text y='9' font-family='{family}'>MM</text>"));
            let bitmap = draw(&path, 40, 20).expect("drawn");
            let visible = bitmap.pixels.iter().any(|&p| p != 0);
            assert!(fonts.is_empty() || visible, "{family}");
        }
        fonts.set_sans_serif_family("gone");
        fonts.set_serif_family("gone");
        choose_families(&mut fonts);
        assert!(fonts.is_empty() || fonts.family_name(&Family::Serif) != "gone");
        // Neither damage nor malice does harm.
        write("<rect");
        assert!(draw(&path, 40, 20).is_none());
        for depth in [900, 100_000] {
            write(&format!("{}{}", "<g>".repeat(depth), "</g>".repeat(depth)));
            let path = path.clone();
            let run = move || draw(&path, 40, 20).is_some();
            let thread = thread::Builder::new().stack_size(STACK).spawn(run);
            assert!(thread.expect("thread").join().is_ok(), "{depth}");
        }
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_damaged_image_is_noticed_when_it_is_decoded() {
        let folder = folder("damaged");
        let path = folder.join("cut.png");
        write_png(&path, 300, 300);
        let whole = std::fs::read(&path).expect("read");
        std::fs::write(&path, &whole[..whole.len() / 2]).expect("write");
        let mut images = Images::default();
        images.set_folder(Some(&folder));
        let address: Rc<str> = "cut.png".into();
        assert_eq!(images.size(&address), Some((300, 300)));
        images.prepare(&address, 30, 30);
        assert!(images.collect());
        assert_eq!(images.size(&address), None);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn nothing_is_loaded_from_the_network() {
        let here = Some(Path::new("/docs"));
        for address in [
            "https://e.de/a.png",
            "HTTP://e.de/a.png",
            "//server/share/a.png",
            "\\\\server\\share\\a.png",
            "%2f%2fserver/a.png",
            "file://server/a.png",
            "data:image/png;base64,AAAA",
        ] {
            assert_eq!(locate(address, here), None, "{address}");
        }
        assert_eq!(locate("b/a.png", here), Some("/docs/b/a.png".into()));
        assert_eq!(locate("a.png", None), None);
        assert_eq!(locate("C:/a.png", None).is_some(), cfg!(windows));
    }

    #[test]
    fn photos_are_turned_upright() {
        // 24x16 pixels as stored, the left half red and the right half blue, to be turned right.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/turned.jpg");
        assert_eq!(read_size(&path), Some((16, 24)));
        let bitmap = draw(&path, 16, 24).expect("drawn");
        let channel = |x: usize, y: usize, shift: u32| bitmap.pixels[y * 16 + x] >> shift & 255;
        assert!(channel(8, 2, 16) > 200 && channel(8, 2, 0) < 60);
        assert!(channel(8, 21, 16) < 60 && channel(8, 21, 0) > 200);
    }

    #[test]
    fn every_orientation_puts_the_corners_in_their_place() {
        // A B      The letters are gray values; what is seen is known from the EXIF standard.
        // C D
        let seen = [
            [1, 2, 3, 4],
            [2, 1, 4, 3],
            [4, 3, 2, 1],
            [3, 4, 1, 2],
            [1, 3, 2, 4],
            [3, 1, 4, 2],
            [4, 2, 3, 1],
            [2, 4, 1, 3],
        ];
        for (orientation, expected) in (1..).zip(seen) {
            let raw = Raw {
                width: 2,
                height: 2,
                channels: 1,
                data: vec![1, 2, 3, 4],
                orientation,
            };
            let bitmap = raw.resized(2, 2);
            let found: Vec<u32> = bitmap.pixels.iter().map(|p| p & 255).collect();
            assert_eq!(found, expected, "{orientation}");
        }
    }

    #[test]
    fn resizing_keeps_even_areas_even() {
        let raw = Raw {
            width: 7,
            height: 5,
            channels: 3,
            data: [10, 20, 30].repeat(35),
            orientation: 1,
        };
        for (width, height) in [(1, 1), (3, 2), (7, 5), (20, 11)] {
            let bitmap = raw.resized(width, height);
            assert_eq!(bitmap.pixels, vec![0xff0a_141e; width * height]);
        }
    }
}
