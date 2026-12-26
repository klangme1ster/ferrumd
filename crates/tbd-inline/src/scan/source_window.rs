// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/sourceWindow.ts (MIT).

/// A part of a block with its position in it.
pub struct SourceWindow<'a> {
    pub source: &'a str,
    /// Position of `source` in the block.
    pub offset: usize,
}

impl<'a> SourceWindow<'a> {
    /// The position in the block where the part ends.
    pub fn end(&self) -> usize {
        self.offset + self.source.len()
    }

    /// Converts a position in the block; `None` if it is before this part.
    pub fn local(&self, block_offset: usize) -> Option<usize> {
        block_offset.checked_sub(self.offset)
    }

    /// Converts a position in this part to one in the block.
    pub fn absolute(&self, local_offset: usize) -> usize {
        self.offset + local_offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_window_round_trip() {
        let w = SourceWindow {
            source: "hello",
            offset: 10,
        };
        assert_eq!(w.end(), 15);
        assert_eq!(w.local(12), Some(2));
        assert_eq!(w.absolute(2), 12);
        assert_eq!(w.local(9), None);
    }
}
