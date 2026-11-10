# P1-15 fix round 1

Follow AGENTS.md. Modify ONLY `crates/tbd-inline/src/refs.rs` and `crates/tbd-inline/src/markdown_escape.rs`. Output complete files, no discussion. No unwrap/expect in library code or tests.

`cargo build -p tbd-inline` errors:
1. refs.rs:7 `use tbd_model::{BlockQuoteState, ParagraphState}`: these are in `tbd_model::state`, not the crate root: `use tbd_model::state::{...}` (or just match on `State::...` variants and use `State::children()`).
2. refs.rs:57: the `if`/`else` arms have different iterator types. Also the case-folding table maps a char to a STRING (`"ß" -> "ss"`, `"և" -> "եւ"`), so `CASE_FOLDING` must be `HashMap<char, String>` (parse the JSON `mappings` object: key is a one-char string) — then for each char push the mapped `&str` or the `c.to_lowercase()` chars into a `String` with a plain `for` loop (no flat_map with mixed iterator types).
3. refs.rs:88, 98: `caps` here is `Vec<Option<(usize, usize)>>` (byte spans into `text`, from `Rule::captures`), not a regex `Captures`. Build the getter as `let get = |i: usize| caps.get(i).and_then(|g| *g).map_or("", |(s, e)| &text[s..e]).to_string();` and `left_title_space: caps.get(8).and_then(|g| *g).map(|(s, e)| text[s..e].to_string())`.
4. markdown_escape.rs:129: `text[index.checked_add(1)..]` is invalid (`Option` index). Write `text.get(index + 1..).and_then(|rest| rest.chars().next()).is_some_and(is_ascii_punctuation)` (index is a byte index of an ASCII backslash so `index + 1` is a char boundary).
After these, fix any further compile errors in these two files, then make `cargo test -p tbd-inline markdown_escape` and `cargo test -p tbd-inline refs` pass, and `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean. If a TEST disagrees with the TypeScript semantics in `.orchestrate/P1-15/ref/*.ts`, fix the test, not the semantics.
