# Task P1-05 part B: container, list and table serializers of the Markdown exporter

Follow AGENTS.md. Modify ONLY the files listed under "Edit". Do not discuss. Output complete files. Porting rule: preserve upstream behavior exactly, including edge cases. Every new file starts with `// Ported from marktext/marktext@a520bef packages/muya/src/state/stateToMarkdown.ts (MIT).`

## Read (context only)
- `.orchestrate/P1-04/ref/stateToMarkdown-part1.ts` — helpers (`startsWithIndentedHeading`, `escapeText`) and `_convertStatesToMarkdown` (the list branch, `previousList`, `markerOverride`, `followsTightList`)
- `.orchestrate/P1-04/ref/stateToMarkdown-part-boundary-p1-05.ts` — `_serializeSimpleBlock` cases for block-quote/github-alert/table/footnote, `_serializeListBlock`, `_shouldPreserveOrderMarkers`, `_startsWithEmptyDashBulletItem`, `_serializeListItemBlock`
- `.orchestrate/P1-05/ref/stateToMarkdown-containers.ts` — `_serializeBlockquote`, `_serializeFootnote`, `_serializeTable`, `_serializeList`, `_serializeListItem`, `_orderedItemMarker`, `_listItemIndent` (port exactly)
- `crates/tbd-model/src/state.rs` (state types), `crates/tbd-markdown/src/util/{list_marker,string_width,indent}.rs` (already ported: `parse_list_marker`, `format_list_marker`, `min_spaces_after_marker`, `github_alert_marker`, `string_width`, `indentation_width`, `indent_with_tabs`, `indent_to_tab_stop`, `remove_indent`)
- `crates/tbd-markdown/src/export/{mod.rs,leaf.rs,boundary.rs}` — current exporter: leaf blocks work; container branches are `todo!("P1-05: container serializers")`

## Edit
- `crates/tbd-markdown/src/export/mod.rs` — add `mod container; mod list; mod table;`, remove ALL `todo!` stubs and the `#[allow(dead_code)]`, wire everything.
- `crates/tbd-markdown/src/export/container.rs` (new): block-quote (including `style == "fenced"` → `>>>`), github-alert, footnote, plus `starts_with_indented_heading` and the other small helpers they need.
- `crates/tbd-markdown/src/export/list.rs` (new): `_serializeListBlock`, `_serializeList`, `_serializeListItem`, `_serializeListItemBlock`, `_orderedItemMarker`, `_listItemIndent`, `_shouldPreserveOrderMarkers`, `_startsWithEmptyDashBulletItem`.
- `crates/tbd-markdown/src/export/table.rs` (new): `_serializeTable` + `escape_text`; column width via `crate::util::string_width::string_width`.
- `crates/tbd-markdown/tests/export_all.rs` (new).

## Design notes
- Upstream mutates the list meta while exporting (`listInfo.start++`, `sourceMarkers.shift()`) and keeps a stack `_listType` plus a flag `_isLooseParentList`. In Rust make the serializer methods take `&mut self` (`generate` may take `&mut self`; `export()` creates a fresh exporter per call) and keep the stack as a field `list_type: Vec<ListMeta>` of a small private clone of the list meta (the input `&[State]` stays immutable; mutate only the clone). The input states must never be mutated.
- `_convertStatesToMarkdown` must now handle the list branch exactly like upstream (`previous_list`, `marker_override`, `follows_tight_list`).
- The option fields `list_indentation` (string "number"/"tab"/"dfm") / `list_indentation_count` / `fancy_lists` are now used.
- No `unwrap()`/`expect()` in library code, no new dependencies, UTF-8 `&str` only (never index by char count; slicing at known ASCII/prefix boundaries via `str::strip_prefix` / `char_indices`).

## `tests/export_all.rs`
`#[test] fn all_goldens_export_identically()`: for profile in `["default","all-extensions","gitlab-math"]` and every id of `tbd_model::testing::golden_ids(profile, "state.json")`: load the `Vec<State>` with `tbd_model::testing::load_golden`, export with `ExportOptions { list_indentation: ListIndentation::Number(1), fancy_lists: profile == "all-extensions" }`, compare with `fixtures/golden/<profile>/<id>.export.md` (path built from `Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")`). Collect mismatching ids; fail at the end printing the number of mismatches and for the first 5 the id plus expected/got. Assert at least 4000 documents were compared. Use `unwrap_or_else(|e| panic!(..))`, never `unwrap()`.
Do NOT edit `tests/export_leaf.rs`.

## Verification (from repo root)
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-markdown --test export_all
cargo test -p tbd-markdown
cargo run -p xtask -- check-wasm
```
If a golden mismatches, the Rust port deviates from the TypeScript: fix the code, never the golden or the test.
