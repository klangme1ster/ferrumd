//! Virtualized layout and painting: only items near the viewport are shaped.

use std::collections::HashMap;

use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Stretch, Style as FontStyle, SwashCache,
    SwashContent, Weight,
};
use tbd_syntax::{Alert, Align};

use crate::canvas::Canvas;
use crate::content::{Item, ItemKind, Role, Span, Style};

const COLUMN_WIDTH: f32 = 820.0;
const MARGIN: f32 = 32.0;
const BODY_SIZE: f32 = 16.0;
const SCROLLBAR: f32 = 10.0;
/// Shaped items kept on each side of the viewport.
const CACHE_MARGIN: usize = 100;

pub struct Theme {
    pub background: u32,
    pub text: u32,
    pub muted: u32,
    pub link: u32,
    pub panel: u32,
    pub mark: u32,
    pub line: u32,
}

pub const LIGHT: Theme = Theme {
    background: 0x00ff_ffff,
    text: 0x0030_3133,
    muted: 0x0080_8589,
    link: 0x0021_7a5b,
    panel: 0x00f3_f4f5,
    mark: 0x00ff_ec8b,
    line: 0x00d8_dbde,
};

pub const DARK: Theme = Theme {
    background: 0x001e_1f22,
    text: 0x00d4_d6d9,
    muted: 0x008b_9096,
    link: 0x006c_c9a7,
    panel: 0x002b_2d31,
    mark: 0x0066_5a1e,
    line: 0x0044_474c,
};

fn color(value: u32) -> cosmic_text::Color {
    cosmic_text::Color::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

fn metrics(role: Role, scale: f32) -> Metrics {
    let (size, leading) = match role {
        Role::Body => (BODY_SIZE, 1.6),
        Role::Code { .. } => (14.0, 1.45),
        Role::Heading(level) => (
            [30.0, 24.0, 20.0, 17.0, 16.0, 15.0][usize::from(level.clamp(1, 6)) - 1],
            1.3,
        ),
    };
    Metrics::new(size * scale, (size * leading * scale).round())
}

fn code_padding(role: Role, scale: f32) -> (f32, f32) {
    let pad = |on: bool| if on { 8.0 * scale } else { 0.0 };
    match role {
        Role::Code { first, last } => (pad(first), pad(last)),
        _ => (0.0, 0.0),
    }
}

struct Part {
    buffer: Buffer,
    /// Offset from the left edge of the item.
    x: f32,
}

struct Shaped {
    parts: Vec<Part>,
    height: f32,
}

pub struct View {
    items: Vec<Item>,
    /// Exact where `exact` is set, otherwise estimated. Includes the gap above.
    heights: Vec<f32>,
    exact: Vec<bool>,
    cache: HashMap<usize, Shaped>,
    width: f32,
    height: f32,
    scale: f32,
    /// First visible item and the pixels of it that are above the viewport. Anchoring the
    /// position to an item keeps the text still when estimated heights are corrected.
    top: usize,
    offset: f32,
    pub dark: bool,
}

impl View {
    pub fn new(items: Vec<Item>) -> Self {
        let count = items.len();
        View {
            items,
            heights: vec![0.0; count],
            exact: vec![false; count],
            cache: HashMap::new(),
            width: 0.0,
            height: 0.0,
            scale: 1.0,
            top: 0,
            offset: 0.0,
            dark: false,
        }
    }

    pub fn set_items(&mut self, items: Vec<Item>) {
        let top = self.top.min(items.len().saturating_sub(1));
        let (width, height, scale, dark, offset) =
            (self.width, self.height, self.scale, self.dark, self.offset);
        *self = View::new(items);
        (self.dark, self.top, self.offset) = (dark, top, offset);
        self.resize(width, height, scale);
    }

    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        self.height = height;
        let reflow = width != self.width || scale != self.scale;
        let unshaped = self.heights.first() == Some(&0.0);
        self.width = width;
        self.scale = scale;
        if reflow || unshaped {
            self.cache.clear();
            self.exact.fill(false);
            for index in 0..self.items.len() {
                self.heights[index] = self.estimate(index);
            }
        }
    }

    fn column(&self) -> (f32, f32) {
        let width = (self.width - 2.0 * MARGIN * self.scale)
            .min(COLUMN_WIDTH * self.scale)
            .max(50.0);
        (((self.width - width) / 2.0).max(0.0).floor(), width)
    }

    fn item_width(&self, item: &Item) -> f32 {
        (self.column().1 - item.indent * self.scale).max(50.0)
    }

    fn estimate(&self, index: usize) -> f32 {
        let item = &self.items[index];
        let gap = item.gap * self.scale;
        match &item.kind {
            ItemKind::Rule => gap + 2.0 * self.scale,
            ItemKind::Row { .. } => gap + BODY_SIZE * 2.2 * self.scale,
            ItemKind::Text { spans, role } => {
                let metrics = metrics(*role, self.scale);
                let per_line = (self.item_width(item) / (metrics.font_size * 0.5)).max(1.0);
                let lines: f32 = spans
                    .iter()
                    .flat_map(|s| s.text.split('\n'))
                    .map(|line| (line.len() as f32 / per_line).ceil().max(1.0))
                    .sum();
                gap + lines.max(1.0) * metrics.line_height
            }
        }
    }

    fn buffer(
        &self,
        fonts: &mut FontSystem,
        spans: &[Span],
        role: Role,
        width: f32,
        align: Option<cosmic_text::Align>,
    ) -> Buffer {
        let theme = self.theme();
        let base = metrics(role, self.scale);
        let attrs = |style: Style| {
            let mono = matches!(role, Role::Code { .. }) || style.has(Style::CODE);
            let mut attrs = Attrs::new()
                .family(if mono {
                    Family::Monospace
                } else {
                    Family::SansSerif
                })
                .color(color(if style.has(Style::LINK) {
                    theme.link
                } else if style.has(Style::MUTED) {
                    theme.muted
                } else {
                    theme.text
                }))
                .metadata(usize::from(style.0));
            if style.has(Style::BOLD) {
                attrs = attrs.weight(Weight::BOLD);
            }
            if style.has(Style::ITALIC) {
                attrs = attrs.style(FontStyle::Italic);
            }
            if style.has(Style::SMALL) {
                attrs = attrs.metrics(Metrics::new(base.font_size * 0.75, base.line_height));
            }
            attrs
        };
        let mut buffer = Buffer::new_empty(base);
        buffer.set_size(Some(width), None);
        // Workaround for cosmic-text: text in the default attributes is not recorded as a span,
        // and the fast path for ASCII words then gives "**a**," a bold comma. A default that no
        // real span uses forces every span to be recorded. See docs/known-issues.md.
        let unused = attrs(Style::default()).stretch(Stretch::UltraCondensed);
        buffer.set_rich_text(
            spans.iter().map(|s| (s.text.as_str(), attrs(s.style))),
            &unused,
            Shaping::Advanced,
            align,
        );
        buffer.shape_until_scroll(fonts, false);
        buffer
    }

    fn shape(&mut self, fonts: &mut FontSystem, index: usize) {
        if self.cache.contains_key(&index) {
            return;
        }
        let item = &self.items[index];
        let width = self.item_width(item);
        let s = self.scale;
        let text_height = |buffer: &Buffer| {
            buffer
                .layout_runs()
                .last()
                .map_or(buffer.metrics().line_height, |r| r.line_top + r.line_height)
        };
        let (parts, body) = match &item.kind {
            ItemKind::Rule => (Vec::new(), 2.0 * s),
            ItemKind::Text { spans, role } => {
                let padding = if matches!(role, Role::Code { .. }) {
                    12.0 * s
                } else {
                    0.0
                };
                let buffer = self.buffer(fonts, spans, *role, width - 2.0 * padding, None);
                let (above, below) = code_padding(*role, s);
                let height = text_height(&buffer) + above + below;
                (vec![Part { buffer, x: padding }], height)
            }
            ItemKind::Row {
                cells,
                aligns,
                weights,
                ..
            } => {
                let total: f32 = weights.iter().sum();
                let mut x = 0.0;
                let mut parts = Vec::new();
                let mut height = 0.0f32;
                for ((cell, align), weight) in cells.iter().zip(aligns).zip(weights) {
                    let column = width * weight / total.max(1.0);
                    let align = match align {
                        Align::None | Align::Left => None,
                        Align::Center => Some(cosmic_text::Align::Center),
                        Align::Right => Some(cosmic_text::Align::Right),
                    };
                    let inner = (column - 16.0 * s).max(10.0);
                    let buffer = self.buffer(fonts, cell, Role::Body, inner, align);
                    height = height.max(text_height(&buffer));
                    parts.push(Part {
                        buffer,
                        x: x + 8.0 * s,
                    });
                    x += column;
                }
                (parts, height + 8.0 * s)
            }
        };
        let height = item.gap * s + body;
        self.heights[index] = height;
        self.exact[index] = true;
        self.cache.insert(index, Shaped { parts, height });
    }

    fn height_of(&mut self, fonts: &mut FontSystem, index: usize) -> f32 {
        if !self.exact[index] {
            self.shape(fonts, index);
        }
        self.heights[index]
    }

    fn padding(&self) -> f32 {
        MARGIN * self.scale
    }

    /// Scrolls by `delta` pixels (positive is down) and stays inside the document.
    pub fn scroll(&mut self, fonts: &mut FontSystem, delta: f32) {
        self.offset += delta;
        self.clamp(fonts);
    }

    fn clamp(&mut self, fonts: &mut FontSystem) {
        if self.items.is_empty() {
            return;
        }
        while self.top + 1 < self.items.len() {
            let height = self.height_of(fonts, self.top);
            if self.offset < height {
                break;
            }
            self.offset -= height;
            self.top += 1;
        }
        self.walk_up(fonts);
        // Do not leave empty space below the last item.
        let mut below = 2.0 * self.padding() - self.offset;
        let mut index = self.top;
        while below < self.height && index < self.items.len() {
            below += self.height_of(fonts, index);
            index += 1;
        }
        if below < self.height {
            self.offset -= self.height - below;
            self.walk_up(fonts);
        }
    }

    fn walk_up(&mut self, fonts: &mut FontSystem) {
        while self.offset < 0.0 && self.top > 0 {
            self.top -= 1;
            self.offset += self.height_of(fonts, self.top);
        }
        self.offset = self.offset.max(0.0);
    }

    pub fn page(&self) -> f32 {
        self.height * 0.9
    }

    pub fn home(&mut self) {
        (self.top, self.offset) = (0, 0.0);
    }

    pub fn end(&mut self, fonts: &mut FontSystem) {
        self.top = self.items.len().saturating_sub(1);
        self.offset = f32::from(u16::MAX);
        if let Some(last) = self.items.len().checked_sub(1) {
            self.offset = self.height_of(fonts, last);
        }
        self.clamp(fonts);
    }

    /// Jumps to the relative position `fraction` (0 to 1) of the document.
    pub fn jump(&mut self, fonts: &mut FontSystem, fraction: f32) {
        let total: f32 = self.heights.iter().sum();
        let mut target = fraction.clamp(0.0, 1.0) * (total - self.height).max(0.0);
        let mut index = 0;
        while index + 1 < self.heights.len() && target >= self.heights[index] {
            target -= self.heights[index];
            index += 1;
        }
        (self.top, self.offset) = (index, target);
        self.clamp(fonts);
    }

    /// Whether `x` is on the scrollbar.
    pub fn on_scrollbar(&self, x: f32) -> bool {
        x >= self.width - SCROLLBAR * self.scale
    }

    fn theme(&self) -> &'static Theme {
        if self.dark { &DARK } else { &LIGHT }
    }

    pub fn toggle_theme(&mut self) {
        self.dark = !self.dark;
        // Text colors are baked into the shaped buffers.
        self.cache.clear();
    }

    pub fn draw(&mut self, fonts: &mut FontSystem, swash: &mut SwashCache, canvas: &mut Canvas) {
        let theme = self.theme();
        canvas.clear(theme.background);
        self.clamp(fonts);
        let (left, column) = self.column();
        let s = self.scale;
        let mut y = self.padding() - self.offset;
        let mut index = self.top;
        // Items above the anchor can reach into the top padding.
        while index > 0 && y > 0.0 {
            index -= 1;
            y -= self.height_of(fonts, index);
        }
        let first = index;
        while index < self.items.len() && y < self.height {
            self.shape(fonts, index);
            let item = &self.items[index];
            let shaped = &self.cache[&index];
            paint_item(
                canvas,
                fonts,
                swash,
                theme,
                item,
                shaped,
                (left, y),
                column,
                s,
            );
            y += shaped.height;
            index += 1;
        }
        let keep = first.saturating_sub(CACHE_MARGIN)..index + CACHE_MARGIN;
        self.cache.retain(|i, _| keep.contains(i));
        self.draw_scrollbar(canvas, theme);
    }

    fn draw_scrollbar(&self, canvas: &mut Canvas, theme: &Theme) {
        let total: f32 = self.heights.iter().sum::<f32>() + 2.0 * self.padding();
        if total <= self.height {
            return;
        }
        let above: f32 = self.heights[..self.top].iter().sum::<f32>() + self.offset;
        let length = (self.height * self.height / total).max(24.0 * self.scale);
        let position = (above / (total - self.height)).clamp(0.0, 1.0) * (self.height - length);
        let width = SCROLLBAR * self.scale;
        canvas.rect(
            self.width - width + 2.0,
            position,
            width - 4.0,
            length,
            theme.line,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_item(
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    swash: &mut SwashCache,
    theme: &Theme,
    item: &Item,
    shaped: &Shaped,
    (left, y): (f32, f32),
    column: f32,
    s: f32,
) {
    let x = left + item.indent * s;
    let width = (column - item.indent * s).max(50.0);
    let top = y + item.gap * s;
    let body = shaped.height - item.gap * s;

    for bar in &item.bars {
        let color = match bar.alert {
            None => theme.line,
            Some(Alert::Note) => 0x0031_6dca,
            Some(Alert::Tip) => 0x0034_7d39,
            Some(Alert::Important) => 0x0082_56d0,
            Some(Alert::Warning) => 0x00ae_7c14,
            Some(Alert::Caution) => 0x00c9_3c37,
        };
        // A bar that starts here does not reach into the space above.
        let from = if bar.first { top } else { y };
        canvas.rect(
            left + bar.x * s,
            from,
            4.0 * s,
            y + shaped.height - from,
            color,
        );
    }

    match &item.kind {
        ItemKind::Rule => canvas.rect(x, top, width, 2.0 * s, theme.line),
        ItemKind::Text { role, .. } => {
            if matches!(role, Role::Code { .. }) {
                // Chunks of one code block have no gap, so their panels join.
                canvas.rect(x, top, width, body, theme.panel);
            }
            if *role == Role::Heading(1) || *role == Role::Heading(2) {
                canvas.rect(x, top + body + 2.0 * s, width, 1.0, theme.line);
            }
        }
        ItemKind::Row { header, .. } => {
            if *header {
                canvas.rect(x, top, width, body, theme.panel);
                canvas.rect(x, top, width, 1.0, theme.line);
            }
            canvas.rect(x, top + body - 1.0, width, 1.0, theme.line);
        }
    }

    let inset = if matches!(item.kind, ItemKind::Row { .. }) {
        4.0 * s
    } else {
        0.0
    };
    let inset = match &item.kind {
        ItemKind::Text { role, .. } => code_padding(*role, s).0,
        _ => inset,
    };
    for part in &shaped.parts {
        paint_buffer(
            canvas,
            fonts,
            swash,
            theme,
            &part.buffer,
            (x + part.x, top + inset),
            s,
        );
    }

    if let Some(marker) = &item.marker {
        let mut buffer = Buffer::new_empty(metrics(Role::Body, s));
        let attrs = Attrs::new()
            .family(Family::SansSerif)
            .color(color(theme.muted));
        buffer.set_text(marker, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(fonts, false);
        let marker_width = buffer.layout_runs().next().map_or(0.0, |r| r.line_w);
        let origin = (x - marker_width - 8.0 * s, top + inset);
        paint_buffer(canvas, fonts, swash, theme, &buffer, origin, s);
    }
}

fn paint_buffer(
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    swash: &mut SwashCache,
    theme: &Theme,
    buffer: &Buffer,
    (x, y): (f32, f32),
    s: f32,
) {
    for run in buffer.layout_runs() {
        let line_top = y + run.line_top;
        if line_top > canvas.height as f32 || line_top + run.line_height < 0.0 {
            continue;
        }
        let baseline = y + run.line_y;
        for glyph in run.glyphs {
            let style = Style(glyph.metadata as u16);
            if style.has(Style::MARK) || style.has(Style::CODE) {
                let fill = if style.has(Style::MARK) {
                    theme.mark
                } else {
                    theme.panel
                };
                let height = glyph.font_size * 1.35;
                let top = baseline - glyph.font_size * 1.02;
                canvas.rect(x + glyph.x, top, glyph.w.ceil(), height, fill);
            }
        }
        for glyph in run.glyphs {
            let style = Style(glyph.metadata as u16);
            let physical = glyph.physical((x, baseline), 1.0);
            let text_color = glyph.color_opt.map_or(theme.text, |c| {
                u32::from(c.r()) << 16 | u32::from(c.g()) << 8 | u32::from(c.b())
            });
            if let Some(image) = swash.get_image(fonts, physical.cache_key) {
                let left = physical.x + image.placement.left;
                let top = physical.y - image.placement.top;
                let width = image.placement.width as i32;
                if width > 0 {
                    let channels = match image.content {
                        SwashContent::Mask => 1,
                        SwashContent::Color | SwashContent::SubpixelMask => 4,
                    };
                    for (i, p) in image.data.chunks_exact(channels).enumerate() {
                        let (px, py) = (left + i as i32 % width, top + i as i32 / width);
                        match image.content {
                            SwashContent::Mask => canvas.blend(px, py, text_color, p[0]),
                            SwashContent::SubpixelMask => canvas.blend(px, py, text_color, p[1]),
                            SwashContent::Color => {
                                let rgb =
                                    u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]);
                                canvas.blend(px, py, rgb, p[3]);
                            }
                        }
                    }
                }
            }
            let thickness = s.max(1.0).round();
            if style.has(Style::STRIKE) {
                let middle = baseline - glyph.font_size * 0.3;
                canvas.rect(x + glyph.x, middle, glyph.w.ceil(), thickness, text_color);
            }
            if style.has(Style::UNDERLINE) || style.has(Style::LINK) {
                let below = baseline + 2.0 * s;
                canvas.rect(x + glyph.x, below, glyph.w.ceil(), thickness, text_color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::build;

    fn render(view: &mut View, fonts: &mut FontSystem) -> Vec<u32> {
        let (width, height) = (600, 400);
        view.resize(width as f32, height as f32, 1.0);
        let mut pixels = vec![0; width * height];
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width,
            height,
        };
        view.draw(fonts, &mut SwashCache::new(), &mut canvas);
        pixels
    }

    #[test]
    fn draws_and_scrolls_within_the_document() {
        let mut fonts = FontSystem::new();
        let source = "# Title\n\ntext\n\n".repeat(2000);
        let mut view = View::new(build(&source));
        let first = render(&mut view, &mut fonts);
        assert!(first.iter().any(|&p| p != LIGHT.background));
        // Only the neighbourhood of the viewport is shaped.
        assert!(view.cache.len() < 2 * CACHE_MARGIN);

        view.scroll(&mut fonts, -500.0);
        assert_eq!((view.top, view.offset), (0, 0.0));

        view.end(&mut fonts);
        let end = (view.top, view.offset);
        assert!(end.0 > 3900);
        view.scroll(&mut fonts, 10_000.0);
        assert_eq!((view.top, view.offset), end);

        view.home();
        assert_eq!(render(&mut view, &mut fonts), first);
    }

    #[test]
    fn punctuation_after_bold_is_not_bold() {
        let mut fonts = FontSystem::new();
        let mut view = View::new(build("**a**, b"));
        render(&mut view, &mut fonts);
        let weights: Vec<Weight> = view.cache[&0].parts[0]
            .buffer
            .layout_runs()
            .flat_map(|run| run.glyphs.iter().map(|g| g.font_weight))
            .collect();
        assert_eq!(weights[..2], [Weight::BOLD, Weight::NORMAL]);
    }

    #[test]
    fn empty_document() {
        let mut fonts = FontSystem::new();
        let mut view = View::new(build(""));
        view.end(&mut fonts);
        view.jump(&mut fonts, 0.5);
        assert!(
            render(&mut view, &mut fonts)
                .iter()
                .all(|&p| p == LIGHT.background)
        );
    }
}
