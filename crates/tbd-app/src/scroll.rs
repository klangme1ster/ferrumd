//! What the formatted view and the source view share: a column of blocks of which only those
//! near the viewport have been measured.
//!
//! The scroll position is a block and the pixels of it above the viewport. Anchored like this
//! the text stays still when an estimated height is corrected.

use crate::canvas::Canvas;
use crate::view::Theme;

/// Free space left and right of the text column, in logical pixels.
pub const MARGIN: f32 = 32.0;
/// Width of the area that reacts to the pointer, in logical pixels.
const SCROLLBAR: f32 = 10.0;

/// Left edge and width of a centered text column that is at most `limit` wide.
pub fn column(width: f32, scale: f32, limit: f32) -> (f32, f32) {
    let column = (width - 2.0 * MARGIN * scale).min(limit * scale).max(50.0);
    (((width - column) / 2.0).max(0.0).floor(), column)
}

/// Whether `x` is on the scrollbar of a pane.
pub fn on_scrollbar(x: f32, width: f32, scale: f32) -> bool {
    x >= width - SCROLLBAR * scale
}

/// Moves the anchor up while its offset is negative.
fn walk_up((top, offset): &mut (usize, f32), measure: &mut impl FnMut(usize) -> f32) {
    while *offset < 0.0 && *top > 0 {
        *top -= 1;
        *offset += measure(*top);
    }
    *offset = offset.max(0.0);
}

/// Brings the anchor `at` into its block and keeps it inside the text, without empty space
/// below the last block. `measure` gives the exact height of a block; `padding` is the space
/// above the first and below the last of the `count` blocks.
pub fn settle(
    mut at: (usize, f32),
    count: usize,
    height: f32,
    padding: f32,
    mut measure: impl FnMut(usize) -> f32,
) -> (usize, f32) {
    while at.0 + 1 < count {
        let block = measure(at.0);
        if at.1 < block {
            break;
        }
        at.1 -= block;
        at.0 += 1;
    }
    walk_up(&mut at, &mut measure);
    let mut below = 2.0 * padding - at.1;
    let mut index = at.0;
    while below < height && index < count {
        below += measure(index);
        index += 1;
    }
    if below < height {
        at.1 -= height - below;
        walk_up(&mut at, &mut measure);
    }
    at
}

/// The anchor at the relative position `fraction` (0 to 1) of blocks with these heights.
pub fn jump(heights: &[f32], height: f32, fraction: f32) -> (usize, f32) {
    let total: f32 = heights.iter().sum();
    let mut target = fraction.clamp(0.0, 1.0) * (total - height).max(0.0);
    let mut index = 0;
    while index + 1 < heights.len() && target >= heights[index] {
        target -= heights[index];
        index += 1;
    }
    (index, target)
}

/// Draws the scrollbar of a pane that shows blocks with these heights from the anchor on.
/// Adding up all heights takes a fraction of a millisecond even for 10 MB of text.
pub fn draw_scrollbar(
    canvas: &mut Canvas,
    theme: &Theme,
    heights: &[f32],
    (top, offset): (usize, f32),
    (width, height): (f32, f32),
    padding: f32,
    scale: f32,
) {
    let above: f32 = heights[..top].iter().sum();
    let total = above + heights[top..].iter().sum::<f32>() + 2.0 * padding;
    if total <= height {
        return;
    }
    let length = (height * height / total).max(24.0 * scale);
    let position = ((above + offset) / (total - height)).clamp(0.0, 1.0) * (height - length);
    let bar = SCROLLBAR * scale;
    canvas.rect(width - bar + 2.0, position, bar - 4.0, length, theme.line);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_anchor_stays_inside_the_text() {
        let heights = [100.0; 10];
        let settled = |at| settle(at, 10, 300.0, 10.0, |i| heights[i]);
        assert_eq!(settled((0, 250.0)), (2, 50.0));
        assert_eq!(settled((3, -150.0)), (1, 50.0));
        assert_eq!(settled((0, -20.0)), (0, 0.0));
        // The end: 1000 pixels and the padding, of which 300 are shown.
        assert_eq!(settled((9, 5000.0)), (7, 20.0));
        // A text shorter than the pane does not move.
        assert_eq!(settle((0, 40.0), 1, 300.0, 10.0, |_| 100.0), (0, 0.0));
        assert_eq!(settle((0, 40.0), 0, 300.0, 10.0, |_| 100.0), (0, 0.0));
    }

    #[test]
    fn jumping_covers_the_whole_text() {
        let heights = [100.0; 10];
        assert_eq!(jump(&heights, 300.0, 0.0), (0, 0.0));
        assert_eq!(jump(&heights, 300.0, 0.5), (3, 50.0));
        assert_eq!(jump(&heights, 300.0, 2.0), (7, 0.0));
        assert_eq!(jump(&[], 300.0, 0.5), (0, 0.0));
    }
}
