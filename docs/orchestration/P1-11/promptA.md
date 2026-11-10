# Task P1-11 part A: inline token model (`model.rs`) + golden round-trip test

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. Ported file header: `// Ported from marktext/marktext@a520bef packages/muya/src/inline/model/types.ts (MIT).` No `unwrap()`/`expect()` in library code (clippy denies them in tests too: use `Result`/`let ... else panic!`).

## Read (context only)
- `.orchestrate/P1-11/ref/inline_model_types.ts` — THE specification: every token type and field
- `crates/tbd-model/src/offsets.rs` (UTF-8 ↔ UTF-16 helpers, e.g. `utf8_to_utf16`, `utf16_to_utf8`), `crates/tbd-model/src/testing.rs` (`golden_ids`, `load_golden`)
- Golden shape (`fixtures/golden/<profile>/<suite>/<id>.inline.json`): a JSON array of `{"path":[..], "profile":"paragraph", "text":"foo", "tokens":[ <token>, .. ]}`. Each token is the upstream token without `parent`, plus `range` AND `range16`, both `{start,end}` in UTF-16 offsets into `text`, e.g. `{"content":"foo","range":{"end":3,"start":0},"range16":{"end":3,"start":0},"raw":"foo","type":"text"}`.

## Edit
- `crates/tbd-inline/Cargo.toml`: `[dependencies]` `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `tbd-model = { path = "../tbd-model" }`; `[features]` `testing = ["tbd-model/testing"]`; `[dev-dependencies]` `tbd-model = { path = "../tbd-model", features = ["testing"] }`. Nothing else (regex comes in a later part).
- `crates/tbd-inline/src/lib.rs`: keep `#![forbid(unsafe_code)]`; `pub mod model;` and re-export `Token`, `TokenRange`.
- `crates/tbd-inline/src/model.rs` (new)
- `crates/tbd-inline/tests/model_json.rs` (new)

## model.rs
- `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub struct TokenRange { pub start: usize, pub end: usize }` (internally UTF-8 byte offsets of the block text).
- `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] pub struct Highlight { pub start: usize, pub end: usize, #[serde(default, skip_serializing_if = "Option::is_none")] pub active: Option<bool> }`.
- `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] #[serde(tag = "type")] pub enum Token`, struct-like variants (fields inline, NO shared base struct, NO `parent` field, NO `#[serde(flatten)]`), one variant per TS token `type` string, with `#[serde(rename = "...")]` for the snake_case TS names and `#[serde(rename_all_fields = "camelCase")]` on the enum for camelCase fields (`leftBracket`, `srcAndTitle`, `isAtEnd`, ...). Variants: `header`, `hr`, `code_fence`, `multiple_math` (BeginRule fields: marker, content, backlash), `reference_definition`, `text`, `backlash`, `strong`, `em` (marker, children: Vec<Token>, backlash: String), `inline_code` (+ optional `contentRange: Option<TokenRange>`), `emoji`, `inline_math`, `del`, `mark`, `inline_diff`, `super_sub_script`, `footnote_identifier`, `image`, `link`, `reference_link`, `reference_image`, `html_escape`, `auto_link_extension` (+ `linkType: String`), `auto_link` (marker: String), `html_tag`, `soft_line_break`, `hard_line_break`, `tail_header`. Every variant has `raw: String`, `range: TokenRange`, and `#[serde(default, skip_serializing_if = "Option::is_none")] highlights: Option<Vec<Highlight>>`.
- TS optional (`?`) fields are `Option<_>` with `#[serde(default, skip_serializing_if = "Option::is_none")]` (never emit `null`): `html_tag` has `kind`, `closeTag`, `content`, `children`.
- Types: `backlash` is `String` for strong/em/del/mark/inline_code/emoji/inline_math/inline_diff/backlash-less ones as in TS; for `image`, `link`, `reference_link`, `reference_image` it is `struct Backlash2 { first: String, second: String }`. `image.attrs`: `struct ImageAttrs { src: String, title: String, alt: String, #[serde(flatten)] extra: BTreeMap<String, String> }`. `reference_image.attrs`: `struct AltAttrs { alt: String }`. `html_tag.attrs`: `BTreeMap<String, Option<String>>` (value may be JSON null → must round-trip as null, so `Option<String>` WITHOUT skip). Booleans/strings exactly as in the TS file.
- Methods: `pub fn raw(&self) -> &str`, `pub fn range(&self) -> TokenRange`, `pub fn range_mut(&mut self) -> &mut TokenRange`, `pub fn children(&self) -> Option<&[Token]>`, `pub fn children_mut(&mut self) -> Option<&mut Vec<Token>>` (Some for strong, em, del, mark, link, reference_link, and html_tag when `children` is Some).
- Golden conversion (std + serde_json + `tbd_model::offsets`, wasm-safe):
  - `pub fn from_golden_json(value: &serde_json::Value, text: &str) -> Result<Token, String>`: deserialize the token (the `range16` key and any unknown key must be ignored; do NOT use `deny_unknown_fields`), where `range` in the JSON is UTF-16; convert `range` (and nested `children`' ranges and `contentRange`) to UTF-8 byte offsets of `text` with the offsets helpers, recursively.
  - `pub fn to_golden_json(&self, text: &str) -> serde_json::Value`: serialize to a `Value`, then recursively set `range` and `range16` to the UTF-16 `{start,end}` of the token range (and convert `contentRange` to UTF-16 too), recursing into `children`.
  - Invalid offsets → `Err(String)` / for `to_golden_json` fall back to the raw numbers (it returns a Value, not a Result).
- Unit tests in `model.rs` (`#[cfg(test)] mod tests`, each with `#[test]`, names starting with `model_`): text token round trip with a non-ASCII text (`"é😀x"`, token `range` over `x` is 3+4... UTF-8 offset 6..7 and UTF-16 offset 3..4), `strong` with a nested `text` child, `html_tag` with attrs `{"href": null}` keeps `null`, optional fields absent stay absent.

## tests/model_json.rs (run with `--features testing`)
`#[test] fn model_json_goldens_round_trip()`: for profile in `["default","all-extensions","gitlab-math"]` and every id of `tbd_model::testing::golden_ids(profile, "inline.json")`: load the file as `serde_json::Value` (via `tbd_model::testing::load_golden::<serde_json::Value>(profile, &id, "inline.json")`), for each entry take `text` and each element of `tokens`, `Token::from_golden_json(&tok, text)` then `.to_golden_json(text)` must equal `tok` (compare the `serde_json::Value`s; on difference panic with profile, id, and both values pretty-printed). Count the tokens and assert at least 5000 tokens were checked.

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-inline model_
cargo test -p tbd-inline --features testing model_json
cargo run -p xtask -- check-wasm
cargo run -p xtask -- check-deps
cargo deny check
```
