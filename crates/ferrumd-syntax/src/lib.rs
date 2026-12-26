//! Markdown block structure: CommonMark, GFM and the MarkText extensions.
//!
//! The source text stays the single source of truth; [`parse`] only describes it.

mod block;
mod line;
mod parser;
mod scan;

pub use block::{Alert, Align, Block, BlockKind, Segment, join};
pub use parser::parse;

/// Which extensions on top of CommonMark are recognized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub tables: bool,
    pub task_lists: bool,
    pub footnotes: bool,
    /// Blocks between lines of `$$`.
    pub math: bool,
    /// Metadata between `---`, `+++` or `;;;` at the start.
    pub front_matter: bool,
    /// Quotes that start with a line like `[!NOTE]`.
    pub alerts: bool,
}

impl Options {
    /// The block extensions of the GFM specification.
    pub const fn gfm() -> Self {
        Options {
            tables: true,
            task_lists: true,
            footnotes: false,
            math: false,
            front_matter: false,
            alerts: false,
        }
    }

    /// Everything the viewer understands.
    pub const fn all() -> Self {
        Options {
            tables: true,
            task_lists: true,
            footnotes: true,
            math: true,
            front_matter: true,
            alerts: true,
        }
    }
}
