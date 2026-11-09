# Task P1-01: Rust state types that round-trip every upstream golden state

Follow AGENTS.md. Implement exactly this task. Modify ONLY the files listed under "Edit". Do not discuss, do not ask questions, do not mention file paths that are not listed here. Output the complete changed files.

## Read (context only, do not edit)
- `AGENTS.md`
- `.orchestrate/P1-01/ref/state-types.ts` — the upstream TypeScript state types (this is the specification; every `I*State` and `T*State`)
- `.orchestrate/P1-01/ref/list-marker-and-alerts.ts` — `ListStyle`, `ListDelimiter`, `GithubAlertType`
- `.orchestrate/P1-01/ref/sample-task-list.state.json`, `sample-fancy-lists.state.json`, `sample-footnote.state.json` — real golden examples (shape of the JSON)
- `crates/tbd-model/Cargo.toml`, `crates/tbd-model/src/lib.rs` (current, nearly empty)

## Edit (create or change)
- `crates/tbd-model/Cargo.toml`
- `crates/tbd-model/src/lib.rs`
- `crates/tbd-model/src/state.rs` (new)
- `crates/tbd-model/src/testing.rs` (new, only compiled with the `testing` cargo feature)
- `crates/tbd-model/tests/state_json.rs` (new)

## Dependencies (approved, exactly these)
- `[dependencies]`: `serde = { version = "1", features = ["derive"] }`.
- Optional, enabled only by the feature `testing`: `serde_json = "1"` and `similar = "2"`. Declare the feature as `testing = ["dep:serde_json", "dep:similar"]`.
- `[dev-dependencies]`: `serde_json = "1"`.
- Nothing else. The crate must keep compiling for `wasm32-unknown-unknown` with default features (so no `std::fs`, no `serde_json`, no `similar` outside `testing`).

## Specification
Every file you create that is ported from upstream starts with the header line `// Ported from marktext/marktext@a520bef packages/muya/src/state/types.ts (MIT).` (state.rs) — `testing.rs` and the test do not need it.

### `state.rs`
- `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] #[serde(tag = "name")] pub enum State`, one variant per member of `TState` in `.orchestrate/P1-01/ref/state-types.ts`, 21 variants. The `name` strings must be exactly the TS literals: `paragraph`, `atx-heading`, `setext-heading`, `thematic-break`, `code-block`, `html-block`, `link-reference-definition`, `math-block`, `frontmatter`, `diagram`, `table.cell`, `block-quote`, `github-alert`, `order-list`, `bullet-list`, `table`, `task-list`, `task-list-item`, `list-item`, `table.row`, `footnote`. Use `#[serde(rename = "...")]` per variant; each variant is a newtype variant holding its own struct (e.g. `Paragraph(ParagraphState)`).
- Structs mirror the TS interfaces field by field. Use `#[serde(rename_all = "camelCase")]` for camelCase fields (`fenceLength`, `fenceChar`, `orderMarker`, `sourceMarkers`, `mathStyle`, `blankLineAfterMarker`). Do not add a field called `name` to any struct (the enum tag already uses it).
- Optional TS fields (`?`) become `Option<T>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`. This also applies to the optional `meta` of `block-quote` and `list-item`, and to `github-alert` `meta.marker` / `meta.blankLineAfterMarker`. A missing field must stay missing after serialization (never emit `null`).
- Containers have `children: Vec<State>` (also for `order-list`, `bullet-list`, `table`, `table.row`, `task-list`, `task-list-item`, `list-item`, `block-quote`, `github-alert`, `footnote`), even where TS narrows the child type. `table` and `table.row` have no `meta`.
- Numbers (`level`, `start`, `fenceLength`) are `u64`.
- `ListDelimiter` enum serializes as `"."`, `")"`, `"()"`. `ListStyle` serializes as kebab-case strings: `default`, `decimal`, `lower-alpha`, `upper-alpha`, `lower-roman`, `upper-roman`. `GithubAlertType` serializes as `NOTE`, `TIP`, `IMPORTANT`, `WARNING`, `CAUTION`.
- `TaskListMeta` is `#[serde(untagged)] pub enum TaskListMeta { Ordered(TaskListMetaOrdered), Unordered(TaskListMetaUnordered) }` with `Ordered` FIRST. `TaskListMetaOrdered` has `ordered: True` where `True` is a unit-like type that serializes as `true` and fails to deserialize from anything else (implement `Serialize`/`Deserialize` for it by hand or via a `bool`-validating helper). `TaskListMetaUnordered` has `ordered: Option<False>` (`False` is the same idea for `false`, skipped when `None`), `marker: String`, `loose: bool`. Both shapes (`ordered` absent and `ordered: false`) must round-trip exactly.
- Helpers: `State::is_leaf(&self) -> bool`, `State::text(&self) -> Option<&str>` (Some for the 11 leaf variants: paragraph, atx-heading, setext-heading, thematic-break, code-block, html-block, link-reference-definition, math-block, frontmatter, diagram, table.cell), `State::children(&self) -> Option<&[State]>` (Some for the 10 container variants).
- Errors: no `unwrap()`/`expect()` in library code.

### `lib.rs`
Keep `#![forbid(unsafe_code)]`. Add `pub mod state;` and `#[cfg(feature = "testing")] pub mod testing;`. Re-export `State` at the crate root.

### `testing.rs` (feature `testing`, native only)
- The golden files live at `<repo>/fixtures/golden/<profile>/<suite>/<id>.<kind>`, for example `fixtures/golden/default/cm-0.31/0001.state.json`. Profiles are the sub-folders of `fixtures/golden` (`default`, `all-extensions`, `gitlab-math`). The repo root is `Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")`.
- `pub fn golden_ids(profile: &str, kind: &str) -> Vec<String>`: all documents of a profile that have a file ending in `.{kind}` (for example `kind = "state.json"`), as ids relative to the profile folder without the suffix (for example `cm-0.31/0001`), recursive, sorted, forward slashes.
- `pub fn load_golden<T: serde::de::DeserializeOwned>(profile: &str, id: &str, kind: &str) -> T`: reads and parses the file as JSON. May panic with a clear message including the path (it is test-support code).
- `pub fn assert_json_eq(a: &serde_json::Value, b: &serde_json::Value)`: panics when different, printing a readable unified line diff of the two pretty-printed values using `similar::TextDiff`.

### `tests/state_json.rs`
Run with `--features testing`. No `unwrap()` (clippy denies it in tests too): use `expect("...")` or return `Result`.
1. `golden_states_round_trip`: for every profile in `["default", "all-extensions", "gitlab-math"]` and every id from `golden_ids(profile, "state.json")`: parse the file text as `Vec<State>`, serialize with `serde_json::to_value`, and compare with `serde_json::from_str::<Value>` of the same text via `assert_json_eq`. Also assert that at least 4000 documents were checked in total (so the test cannot pass vacuously).
2. `task_list_meta_ordered_vs_unordered`: both shapes round-trip; `{"ordered": false, "marker": "-", "loose": false}` deserializes as `TaskListMeta::Unordered`; `{"ordered": true, "start": 1, "delimiter": ".", "loose": false}` as `Ordered`; an `Unordered` without the `ordered` key serializes back without it.
3. `unknown_name_is_error`: `serde_json::from_str::<State>(r#"{"name":"nope"}"#)` is an `Err` whose message contains `nope`.

## Out of scope
Arena or tree structures, any Markdown parsing, any other crate.

## Verification (all must pass, from the repository root)
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-model --features testing --test state_json
cargo run -p xtask -- check-wasm
cargo run -p xtask -- check-deps
cargo deny check
```
