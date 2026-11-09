# Task P1-04: Port the Markdown exporter, part 1 (document level, block boundaries, leaf blocks) to Rust

Follow AGENTS.md. Implement exactly this task. Modify ONLY the files listed under "Edit". Do not discuss; output the complete changed files. Porting rule: preserve the upstream behavior including edge cases; every ported Rust file starts with the line `// Ported from marktext/marktext@a520bef <upstream path> (MIT).`

## Read (context only, do not edit)
- `AGENTS.md`
- `.orchestrate/P1-04/ref/stateToMarkdown-part1.ts` (upstream: imports, helpers, options, constructor, `generate`, `_convertStatesToMarkdown`)
- `.orchestrate/P1-04/ref/stateToMarkdown-part2-leaf.ts` (upstream: `_insertLineBreak`, `_serializeFrontMatter`, `_serializeTextParagraph`, `_serializeAtxHeading`, `_serializeSetextHeading`, `_serializeCodeBlock`, `_codeFenceLength`, `_serializeHtmlBlock`, `_serializeMathBlock`, `_serializeDiagramBlock`)
- `.orchestrate/P1-04/ref/stateToMarkdown-part-boundary-p1-05.ts` (upstream `_prepareBlockBoundary` and `_shouldPreserveOrderMarkers`; belongs to the NEXT task, read it to implement the leaf-only behavior of `_prepareBlockBoundary` and to stub the rest)
- `.orchestrate/P1-04/ref/blockBoundary.ts` (upstream `BlockBoundaryResolver`, whole file)
- `.orchestrate/P1-04/ref/indentation.ts`, `.orchestrate/P1-04/ref/utils-index-excerpt.ts` (upstream `firstWordOfInfo`, `parseFenceLine`, indentation helpers)
- `crates/tbd-model/src/state.rs` (the Rust `State` enum and all state structs you consume)
- `crates/tbd-markdown/Cargo.toml`, `crates/tbd-markdown/src/lib.rs` (currently empty)

## Edit (create or change)
- `crates/tbd-markdown/Cargo.toml`
- `crates/tbd-markdown/src/lib.rs`
- `crates/tbd-markdown/src/export/mod.rs`
- `crates/tbd-markdown/src/export/boundary.rs`
- `crates/tbd-markdown/src/export/leaf.rs`
- `crates/tbd-markdown/src/util/mod.rs`, `crates/tbd-markdown/src/util/fence.rs`, `crates/tbd-markdown/src/util/indent.rs`
- `crates/tbd-markdown/tests/export_leaf.rs`

## Dependencies (approved, exactly these)
- `[dependencies]`: `tbd-model = { path = "../tbd-model" }` (workspace crate, default features).
- `[dev-dependencies]`: `tbd-model = { path = "../tbd-model", features = ["testing"] }`, `serde_json = "1"`.
- Nothing else. The crate must build for `wasm32-unknown-unknown`.

## Specification
- Public API in `export/mod.rs`, re-exported from `lib.rs` (`pub mod export; pub use export::{export, ExportOptions, ListIndentation};`, plus `mod util;`):
  - `pub enum ListIndentation { Number(u8), Tab, Dfm }` (a `Number` is clamped to 1..=4 by the exporter; `Tab` and `Dfm` use an indentation count of 4, exactly like the upstream constructor).
  - `pub struct ExportOptions { pub list_indentation: ListIndentation, pub fancy_lists: bool }` with `impl Default` = `Number(1)`, `fancy_lists: false`.
  - `pub fn export(states: &[tbd_model::State], opts: &ExportOptions) -> String`.
- Port `ExportMarkdown` as a private struct with the same fields as upstream (`list_type: Vec<ListMeta>`, `is_loose_parent_list: bool`, `list_indentation`, `list_indentation_count`, `fancy_lists`, `block_boundary`) and the methods `generate`, `_convertStatesToMarkdown` (as `convert_states_to_markdown`), `_insertLineBreak`, `_serializeSimpleBlock`-equivalent dispatch, and every LEAF serializer listed in `stateToMarkdown-part2-leaf.ts`. Use upstream names converted to snake_case. `BlockBoundaryResolver` goes to `export/boundary.rs`, the leaf serializers to `export/leaf.rs`, `_codeFenceLength` and fence helpers to `util/fence.rs`, indentation helpers to `util/indent.rs`.
- Container states (`block-quote`, `github-alert`, `order-list`, `bullet-list`, `table`, `table.row`, `task-list`, `task-list-item`, `list-item`, `footnote`) are NOT implemented in this task: their serializers have the body `todo!("P1-05: container serializers")`. The container-only parts of `_prepareBlockBoundary` and `_shouldPreserveOrderMarkers` are stubbed the same way. The leaf-only path of `_prepareBlockBoundary` (blank-line separation between consecutive top-level leaf blocks, `BlockBoundaryResolver`) must be implemented completely, otherwise leaf documents with several blocks export wrongly.
- Keep upstream quirks: the setext underline comes from `syntax.underline`; the code fence length follows `_codeFenceLength` (at least 3, at least the stored `fenceLength`, longer than any interior fence-only line); `fenceChar` defaults to backtick, and a backtick fence whose info string contains a backtick switches to a tilde fence; indented code blocks prefix four spaces per line; front matter delimiters depend on `meta.lang`/`meta.style` (yaml `---`, toml `+++`, json with style `;` is `;;;`, otherwise `{`/`}`); math blocks use `$$` when `meta.mathStyle` is empty and a ```` ```math ```` fence otherwise; diagram blocks use a fence with the diagram type as info string.
- Never index strings by char count; `text.split('\n')` semantics must be mirrored with `str::split('\n')`.
- No `unwrap()`/`expect()` in non-test code (the only allowed panics are the `todo!` container stubs). Keep `#![forbid(unsafe_code)]`.

## Tests
`tests/export_leaf.rs`. No `unwrap()` anywhere, also not in tests (clippy denies it): use `expect("...")`. Every `proptest!` function needs `#[test]`.
1. `leaf_goldens_match` : for every profile in `["default", "all-extensions", "gitlab-math"]` and every id from `tbd_model::testing::golden_ids(profile, "state.json")`: load the state with `tbd_model::testing::load_golden::<Vec<tbd_model::State>>(profile, &id, "state.json")`. Skip documents that contain any container state anywhere (recursively; write a helper `contains_container(&State) -> bool`). For the others, read `fixtures/golden/<profile>/<id>.export.md` (path relative to `Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")`) and assert `export(&states, &opts) == golden` where `opts.fancy_lists` is true for the profile `all-extensions` and false otherwise, `list_indentation` is `Number(1)`. Collect all failures and report the first 5 with document id and a short diff, then fail. Assert that at least 1500 leaf-only documents were compared.
2. Named tests with hand-built states (exact names): `code_fence_longer_than_content_backticks` (content contains a line of four backticks, fence must be five), `tilde_fence_preserved`, `indented_code_block`, `setext_level2_underline_preserved`, `frontmatter_toml_plus_delimiters`, `math_block_gfm_style`, `diagram_mermaid`.
Do not change or weaken the golden comparison. If the golden test fails, the exporter is wrong: fix the exporter (the goldens come from the upstream code and are never edited).

## Out of scope
Container serializers, lists, tables, footnotes, HTML export, the importer, any other crate or file.

## Verification (all must pass, from the repository root; the second command must list the 8 tests)
```
cargo fmt --check
cargo test -p tbd-markdown --test export_leaf
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo run -p xtask -- check-wasm
cargo run -p xtask -- check-deps
cargo deny check
```
