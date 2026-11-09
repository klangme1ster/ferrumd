# Task P1-05 part A: port `listMarker.ts` and `stringWidth.ts` to Rust

Follow AGENTS.md. Modify ONLY the files listed under "Edit". Do not discuss. Output complete files.

## Read (context only)
- `.orchestrate/P1-05/ref/listMarker.ts` (spec, port fully, preserving edge cases)
- `.orchestrate/P1-05/ref/stringWidth.ts` (spec)
- `.orchestrate/P1-05/ref/githubAlerts.ts` (only `githubAlertMarker`; port it as `pub fn github_alert_marker` into `util/list_marker.rs`'s sibling is NOT needed — put it into `util/string_width.rs`? No: put it in a new section at the end of `util/list_marker.rs`)
- `crates/tbd-model/src/state.rs` (`ListStyle`, `ListDelimiter`, `GithubAlertType` already exist; reuse them, do not redefine)
- `crates/tbd-markdown/src/util/mod.rs` (currently `pub mod fence; pub mod indent;`)

## Edit
- `crates/tbd-markdown/src/util/mod.rs` — add `pub mod list_marker; pub mod string_width;`
- `crates/tbd-markdown/src/util/list_marker.rs` (new)
- `crates/tbd-markdown/src/util/string_width.rs` (new)

## Spec
Both new files start with `// Ported from marktext/marktext@a520bef packages/muya/src/utils/<file>.ts (MIT).`
- `string_width.rs`: `pub fn string_width(s: &str) -> usize`. Reproduce the `WIDE_RANGES` table EXACTLY (copy the 15 ranges), zero-width set (U+200B, U+200C..=U+200F, U+FEFF) counts 0, wide counts 2, others 1. Combining marks (Unicode Mn/Me) count 0: no new dependencies are allowed and Rust std has no general-category API, so embed a sorted `const COMBINING: &[(u32, u32)]` table of the common Mn/Me ranges (at least: 0300–036F, 0483–0489, 0591–05BD, 05BF, 05C1–05C2, 05C4–05C5, 05C7, 0610–061A, 064B–065F, 0670, 06D6–06DC, 06DF–06E4, 06E7–06E8, 06EA–06ED, 0900–0902, 093A, 093C, 0941–0948, 094D, 0E31, 0E34–0E3A, 0E47–0E4E, 1AB0–1AFF, 1DC0–1DFF, 20D0–20F0, FE00–FE0F, FE20–FE2F, E0100–E01EF) and binary-search or iterate it. Add a comment that this is an approximation of \p{Mn}|\p{Me}.
- `list_marker.rs`: port every exported function of `listMarker.ts` with Rust idioms (`parse_list_marker`, `format_list_marker`, `min_spaces_after_marker`, `continues_list`, `to_list_delimiter`, `outline_level`, roman and alpha conversions, plus whatever helper types it needs, e.g. a `ParsedListMarker` struct). Use the existing `ListStyle` / `ListDelimiter` from `tbd_model::state`. No regex crate: hand-written parsing on `&str`/chars. Also port `githubAlertMarker` as `pub fn github_alert_marker`. No `unwrap()`/`expect()` in library code.

## Tests (inside the same files, `#[cfg(test)] mod tests`; no unwrap in tests, use expect/matches!)
Every test function MUST carry `#[test]` and its name must start with the module name so `cargo test -p tbd-markdown list_marker` / `string_width` select them.
- `string_width`: `"中文"` = 4, `"e\u{301}"` = 1, `"\u{200B}"` = 0, `"😀"` = 2, `"abc"` = 3, `""` = 0.
- `list_marker`: roman `iv` / `IV` parse and format, alpha `z.` followed by next item gives `aa.`, `()` delimiter round trip, `001.` zero padding preserved on format, at least 8 tests in total.

## Verification (from repo root)
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-markdown list_marker
cargo test -p tbd-markdown string_width
cargo run -p xtask -- check-wasm
```
