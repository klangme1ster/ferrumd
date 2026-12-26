#![forbid(unsafe_code)]

mod case_folding;
pub mod consume;
pub mod features;
pub mod frame;
pub mod lexer;
pub mod markdown_escape;
pub mod model;
pub mod offsets;
pub mod profiles;
pub mod projection;
pub mod refs;
pub mod rules;
pub mod scan;

pub use model::{Highlight, Token, TokenRange};
