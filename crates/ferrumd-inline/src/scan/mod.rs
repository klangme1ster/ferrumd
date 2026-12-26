//! Scanners for elements that a single pattern cannot find.

/// Math, diffs, footnotes, superscript and subscript.
pub mod atomic_extension;
/// Bare web and mail addresses.
pub mod auto_link;
/// Links and images.
pub mod brackets;
/// Code between backticks.
pub mod code_span;
/// Emphasis.
pub mod delimiters;
/// Attributes of HTML tags.
pub mod html_attributes;
/// What stands in the parentheses of a link.
pub mod link_destination;
/// Applying a pattern at a position.
pub mod match_at;
/// Which of two overlapping elements wins.
pub mod precedence;
/// Markers at the start of a block.
pub mod prefix;
/// HTML tags.
pub mod raw_html;
/// A part of a block with its position.
pub mod source_window;
