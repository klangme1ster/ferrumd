//! The block tree. It never owns document text: leaves point into the source.

use std::borrow::Cow;
use std::ops::Range;

/// The content of one source line inside a leaf block, container markers removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub start: usize,
    pub end: usize,
    /// Spaces left over from a tab that a container marker consumed only partly.
    pub pad: u8,
}

/// The lines described by `segments`, joined with `\n`.
pub fn join<'a>(segments: &[Segment], source: &'a str) -> Cow<'a, str> {
    match segments {
        [] => Cow::Borrowed(""),
        [one] if one.pad == 0 => Cow::Borrowed(&source[one.start..one.end]),
        segments => {
            let mut out = String::new();
            for (index, segment) in segments.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                }
                out.extend(std::iter::repeat_n(' ', usize::from(segment.pad)));
                out.push_str(&source[segment.start..segment.end]);
            }
            Cow::Owned(out)
        }
    }
}

/// Alignment of a table column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

/// The kinds of alerts GitHub knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alert {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

/// What a block is, with the details that kind has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    Document,
    BlockQuote {
        alert: Option<Alert>,
    },
    List {
        /// Start number of an ordered list, `None` for a bullet list.
        start: Option<u64>,
        /// `-`, `+`, `*` for bullet lists, `.` or `)` for ordered lists.
        marker: u8,
        /// No blank lines between the items.
        tight: bool,
    },
    ListItem {
        /// Checkbox state of a task list item.
        task: Option<bool>,
    },
    FootnoteDefinition {
        label: String,
    },
    Paragraph,
    Heading {
        level: u8,
        /// Written with an underline instead of `#`.
        setext: bool,
    },
    ThematicBreak,
    CodeBlock {
        /// False for a block that is indented.
        fenced: bool,
        /// Source range of the info string (empty if there is none).
        info: Range<usize>,
    },
    HtmlBlock,
    MathBlock,
    FrontMatter,
    LinkReferenceDefinition {
        label: String,
        destination: String,
        title: String,
    },
    Table {
        aligns: Vec<Align>,
    },
    TableRow {
        header: bool,
    },
    TableCell,
}

/// A node of the tree. Leaves have `text`, containers have `children`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    /// Source bytes from the first marker to the end of the last line (without newline).
    pub span: Range<usize>,
    /// Zero-based first and last source line.
    pub first_line: usize,
    pub last_line: usize,
    /// The lines of a leaf.
    pub text: Vec<Segment>,
    pub children: Vec<Block>,
}

impl Block {
    /// The leaf text with lines joined by `\n`. Borrows from `source` when possible.
    pub fn content<'a>(&self, source: &'a str) -> Cow<'a, str> {
        join(&self.text, source)
    }
}
