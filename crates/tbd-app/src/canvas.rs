//! Drawing into a `0x00RRGGBB` framebuffer.

pub struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub width: usize,
    pub height: usize,
}

impl Canvas<'_> {
    pub fn clear(&mut self, color: u32) {
        self.pixels.fill(color);
    }

    pub fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: u32) {
        let clamp = |v: f32, max: usize| (v.round().max(0.0) as usize).min(max);
        let (left, right) = (clamp(x, self.width), clamp(x + width, self.width));
        let (top, bottom) = (clamp(y, self.height), clamp(y + height, self.height));
        for row in top..bottom {
            let start = row * self.width;
            self.pixels[start + left..start + right].fill(color);
        }
    }

    /// Blends `color` over the pixel with coverage `alpha`.
    pub fn blend(&mut self, x: i32, y: i32, color: u32, alpha: u8) {
        if alpha == 0 || x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return;
        }
        let pixel = &mut self.pixels[y as usize * self.width + x as usize];
        let alpha = u32::from(alpha);
        let mix = |shift: u32| {
            let below = (*pixel >> shift) & 0xff;
            let above = (color >> shift) & 0xff;
            ((above * alpha + below * (255 - alpha)) / 255) << shift
        };
        *pixel = mix(16) | mix(8) | mix(0);
    }
}
