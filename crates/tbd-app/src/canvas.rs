//! Drawing into a `0x00RRGGBB` framebuffer.

/// A screen area in pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    /// Whether the point is inside; the right and bottom edges are not.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// A rectangle of a framebuffer; drawing outside of it is cut off.
pub struct Canvas<'a> {
    /// Starts at the first pixel of this part; rows are `stride` apart.
    pixels: &'a mut [u32],
    pub width: usize,
    pub height: usize,
    /// Pixels from one row to the next.
    stride: usize,
}

/// A coordinate as a pixel index from 0 to `max`.
fn clamp(value: f32, max: usize) -> usize {
    (value.round().max(0.0) as usize).min(max)
}

impl<'a> Canvas<'a> {
    /// `pixels` holds `height` rows of `width` pixels.
    pub fn new(pixels: &'a mut [u32], width: usize, height: usize) -> Self {
        Canvas {
            pixels,
            width,
            height,
            stride: width,
        }
    }

    /// The part of this canvas within `area`, with its own coordinates.
    pub fn pane(&mut self, area: Rect) -> Canvas<'_> {
        let (x, y) = (clamp(area.x, self.width), clamp(area.y, self.height));
        let width = clamp(area.x + area.width, self.width).saturating_sub(x);
        let height = clamp(area.y + area.height, self.height).saturating_sub(y);
        if width == 0 || height == 0 {
            return Canvas::new(&mut [], 0, 0);
        }
        Canvas {
            pixels: &mut self.pixels[y * self.stride + x..],
            width,
            height,
            stride: self.stride,
        }
    }

    /// Fills the whole canvas.
    pub fn clear(&mut self, color: u32) {
        self.rect(0.0, 0.0, self.width as f32, self.height as f32, color);
    }

    /// Fills a rectangle.
    pub fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: u32) {
        let (left, right) = (clamp(x, self.width), clamp(x + width, self.width));
        let (top, bottom) = (clamp(y, self.height), clamp(y + height, self.height));
        for row in top..bottom {
            let start = row * self.stride;
            self.pixels[start + left..start + right].fill(color);
        }
    }

    /// Blends `color` over the pixel with coverage `alpha`.
    pub fn blend(&mut self, x: i32, y: i32, color: u32, alpha: u8) {
        if alpha == 0 || x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return;
        }
        let pixel = &mut self.pixels[y as usize * self.stride + x as usize];
        let alpha = u32::from(alpha);
        let mix = |shift: u32| {
            let below = (*pixel >> shift) & 0xff;
            let above = (color >> shift) & 0xff;
            ((above * alpha + below * (255 - alpha)) / 255) << shift
        };
        *pixel = mix(16) | mix(8) | mix(0);
    }
}
