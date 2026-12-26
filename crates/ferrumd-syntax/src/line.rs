//! A cursor over one source line that understands tab stops of four columns.

use crate::block::Segment;

/// A line and how far it has been read.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Line<'a> {
    pub text: &'a str,
    /// Byte offset of the line in the source.
    pub base: usize,
    pub number: usize,
    pos: usize,
    /// Column of the cursor, with tabs counted up to their stop.
    column: usize,
    /// The cursor is inside a tab.
    partial_tab: bool,
}

impl<'a> Line<'a> {
    /// `text` is the line without its line break, `base` its offset in the source.
    pub fn new(text: &'a str, base: usize, number: usize) -> Self {
        Line {
            text,
            base,
            number,
            pos: 0,
            column: 0,
            partial_tab: false,
        }
    }

    /// Source offset of the end of the line.
    pub fn end(&self) -> usize {
        self.base + self.text.len()
    }

    /// Source offset of the cursor.
    pub fn offset(&self) -> usize {
        self.base + self.pos
    }

    /// Columns of whitespace ahead and the text after it.
    pub fn indent(&self) -> (usize, &'a str) {
        let mut column = self.column;
        for (index, byte) in self.text.as_bytes()[self.pos..].iter().enumerate() {
            match byte {
                b' ' => column += 1,
                b'\t' => column += 4 - column % 4,
                _ => return (column - self.column, &self.text[self.pos + index..]),
            }
        }
        (column - self.column, "")
    }

    /// Whether only white space is left.
    pub fn is_blank(&self) -> bool {
        self.indent().1.is_empty()
    }

    /// Consumes up to `columns` columns of whitespace.
    pub fn skip_columns(&mut self, mut columns: usize) {
        while columns > 0 {
            match self.text.as_bytes().get(self.pos) {
                Some(b' ') => {
                    self.pos += 1;
                    self.column += 1;
                    columns -= 1;
                    self.partial_tab = false;
                }
                Some(b'\t') => {
                    let width = 4 - self.column % 4;
                    if width <= columns {
                        self.pos += 1;
                        self.column += width;
                        columns -= width;
                        self.partial_tab = false;
                    } else {
                        self.column += columns;
                        columns = 0;
                        self.partial_tab = true;
                    }
                }
                _ => break,
            }
        }
    }

    /// Consumes all white space ahead.
    pub fn skip_indent(&mut self) {
        let (columns, _) = self.indent();
        self.skip_columns(columns);
    }

    /// Consumes `count` bytes of a marker (ASCII, no tabs).
    pub fn advance(&mut self, count: usize) {
        self.pos += count;
        self.column += count;
        self.partial_tab = false;
    }

    /// The remainder of the line as leaf text.
    pub fn rest(&self) -> Segment {
        let (skip, pad) = if self.partial_tab {
            (1, (4 - self.column % 4) as u8)
        } else {
            (0, 0)
        };
        Segment {
            start: self.base + self.pos + skip,
            end: self.end(),
            pad,
        }
    }
}
