// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/sourceWindow.ts (MIT).

pub struct SourceWindow<'a> {
    pub source: &'a str,
    pub offset: usize,
}

impl<'a> SourceWindow<'a> {
    pub fn end(&self) -> usize {
        self.offset + self.source.len()
    }

    pub fn local(&self, block_offset: usize) -> Option<usize> {
        block_offset.checked_sub(self.offset)
    }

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
