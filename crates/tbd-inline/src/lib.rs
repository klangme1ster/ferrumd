//! The inline lexer: turns the text of a block into tokens for emphasis, links, code and so on.
//!
//! A port of the lexer of MarkText. Every file names its original, and the tests compare the
//! tokens with those of upstream (`fixtures/golden`). Start with [`lexer::tokenize`].
//!
//! All scanners work in time proportional to the text; the example `lex_time` measures it.

#![forbid(unsafe_code)]

mod case_folding;
/// One function per kind of token: adds it and moves the cursor.
pub mod consume;
/// Which syntax extensions are on.
pub mod features;
/// The state of the lexer.
pub mod frame;
/// The entry point `tokenize` and the order of the rules.
pub mod lexer;
/// Backslash escapes and character references.
pub mod markdown_escape;
/// The tokens.
pub mod model;
/// Conversion between bytes and the UTF-16 units of the reference files.
pub mod offsets;
/// What the start of each kind of block may mean.
pub mod profiles;
/// The plain text of tokens.
pub mod projection;
/// Link definitions.
pub mod refs;
/// The patterns.
pub mod rules;
/// Scanners for elements that a single pattern cannot find.
pub mod scan;

pub use model::{Highlight, Token, TokenRange};
