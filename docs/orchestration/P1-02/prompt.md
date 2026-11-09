# Task P1-02: UTF-8 <-> UTF-16 offset utilities in tbd-model

Follow AGENTS.md. Implement exactly this task. Modify ONLY the files listed under "Edit". Do not discuss; output the complete changed files.

## Read (context only, do not edit)
- `AGENTS.md` (rule: Rust APIs use UTF-8 byte offsets; upstream/JS uses UTF-16 code-unit offsets; never index strings by char count)
- `crates/tbd-model/src/lib.rs` and `crates/tbd-model/Cargo.toml` (current state)
- Upstream semantics: a token range is block-relative UTF-16 code units with an EXCLUSIVE end (`{ start, end }`), i.e. the half-open range `start..end`.

## Edit
- `crates/tbd-model/src/lib.rs` (add `pub mod offsets;`, keep everything else)
- `crates/tbd-model/src/offsets.rs` (new)
- `crates/tbd-model/Cargo.toml` (add ONE dev-dependency: `proptest = "1"`; change nothing else)

## Specification (`offsets.rs`)
- Error type, implemented by hand (do NOT add `thiserror` or any other dependency): `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum OffsetError { OutOfBounds, NotCharBoundary, SplitsSurrogatePair, InvalidRange }` with `impl std::fmt::Display` (clear messages) and `impl std::error::Error`.
  - `OutOfBounds`: the offset is greater than the string length (in the unit of the input).
  - `NotCharBoundary`: a UTF-8 byte offset that is not on a char boundary.
  - `SplitsSurrogatePair`: a UTF-16 offset that points into the middle of a surrogate pair (a char of 4 UTF-8 bytes counts as 2 UTF-16 units; the offset between the two units is invalid).
  - `InvalidRange`: a range with `start > end`.
- Functions (offset equal to the end of the string is valid; empty string only accepts 0):
  - `pub fn utf16_to_utf8(s: &str, off16: usize) -> Result<usize, OffsetError>`
  - `pub fn utf8_to_utf16(s: &str, off8: usize) -> Result<usize, OffsetError>`
  - `pub fn range16_to_range8(s: &str, r: std::ops::Range<usize>) -> Result<std::ops::Range<usize>, OffsetError>`
  - `pub fn range8_to_range16(s: &str, r: std::ops::Range<usize>) -> Result<std::ops::Range<usize>, OffsetError>`
  Implement them by walking `s.char_indices()` and counting `char::len_utf16()`. Never index strings by char count.
- `pub struct Utf16Index<'a>` for repeated conversions on long strings: `pub fn new(s: &'a str) -> Self` precomputes a sparse table with one checkpoint `(utf8_offset, utf16_offset)` at every 64th char (and at the start). Methods `pub fn utf16_to_utf8(&self, off16: usize) -> Result<usize, OffsetError>` and `pub fn utf8_to_utf16(&self, off8: usize) -> Result<usize, OffsetError>` use `binary search over the checkpoints` and then scan at most 64 chars. They must return exactly the same results (including the same errors) as the naive functions.
- No `unwrap()`/`expect()` in library code; the crate keeps `#![forbid(unsafe_code)]`.

## Tests (inside `offsets.rs`, in `#[cfg(test)] mod tests`, so that `cargo test -p tbd-model offsets` selects them)
No `unwrap()` anywhere, also not in tests (clippy denies it): use `expect("...")`, `?` with `Result` return types, or `assert_eq!` on the `Result` values.
- Cases for both directions: empty string; ASCII; `"ä"` (2 bytes, 1 unit); `"中"` (3 bytes, 1 unit); `"😀"` (4 bytes, 2 units; UTF-16 offset 1 -> `SplitsSurrogatePair`; UTF-8 offsets 1..=3 -> `NotCharBoundary`); combining `"e\u{301}"` (3 bytes, 2 units, both offsets valid); offset past the end -> `OutOfBounds`; range with `start > end` -> `InvalidRange`; a range whose end equals the string length is valid.
- proptest: for random strings (use `any::<String>()`) and every char boundary `b` of the string, `utf16_to_utf8(s, utf8_to_utf16(s, b)?) == b`; and `Utf16Index` agrees with the naive functions for every UTF-8 offset (valid or not) and every UTF-16 offset from 0 to the UTF-16 length plus 1.
- Include one test with a string longer than 64 chars containing multi-unit chars so that several checkpoints are exercised.

## Out of scope
Grapheme clusters, other crates, other files.

## Verification (all must pass, from the repository root)
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-model offsets
cargo run -p xtask -- check-wasm
cargo run -p xtask -- check-deps
cargo deny check
```
