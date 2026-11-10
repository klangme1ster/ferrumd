# Task P1-06 part B: `xtask report` writes docs/conformance.md

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete changed files.

## Read (context only)
- `xtask/src/main.rs` (command dispatch, `golden` subcommand as example), `xtask/src/deviations.rs` (already written; `parse_deviations`, `Deviation`), `crates/tbd-model/src/testing.rs`, `crates/tbd-markdown/tests/golden_export.rs` (the export loop to mirror), `crates/tbd-model/src/state.rs`

## Edit
- `xtask/Cargo.toml`: add path dependencies `tbd-model = { path = "../crates/tbd-model", features = ["testing"] }` and `tbd-markdown = { path = "../crates/tbd-markdown" }` (workspace-internal, no external crates).
- `xtask/src/report.rs` (new): `pub fn report() -> Result<(), String>`. Declare `#[path = "deviations.rs"] mod deviations;` is NOT needed if main.rs already has `mod deviations;`; add `mod deviations; mod report;` to main.rs and use `crate::deviations`. Behaviour: for each profile in `["default","all-extensions","gitlab-math"]` export every `state.json` golden exactly like the test (`ListIndentation::Number(1)`, `fancy_lists: profile == "all-extensions"`), count documents / passing / failing / listed deviations (from `fixtures/deviations.toml`, suite G-EXPORT) and, per block type name (`State` variant name via serde: serialize the state to `serde_json::Value` and read the `"name"` field recursively through `children`), the number of documents containing it and how many of those documents pass. Write `docs/conformance.md` (create dir if needed) as Markdown: a title, a generated-by line WITHOUT dates or timestamps, a table per suite (G-EXPORT real numbers; rows `G-STATE` and `G-INLINE` with `not yet measured`), then per profile a block-type table sorted alphabetically (BTreeMap). Output must be byte-for-byte deterministic. Relative paths from the repo root: the command is run from the repo root.
- `xtask/src/main.rs`: add `mod deviations; mod report;` and the subcommand `report` calling `report::report()`; print errors like the other subcommands and exit non-zero; update the usage text.

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo run -p xtask -- report && cp docs/conformance.md /tmp/c1.md && cargo run -p xtask -- report && diff /tmp/c1.md docs/conformance.md
cargo run -p xtask -- check-deps
```

Notes: do not edit `Cargo.lock` (cargo updates it). The export loop to mirror is:
`golden_ids(profile,"state.json")` → `load_golden::<Vec<State>>(profile,&id,"state.json")` (both from `tbd_model::testing`, the second returns the value directly and panics on error) → `tbd_markdown::export::{export, ExportOptions, ListIndentation}` → compare with `fixtures/golden/<profile>/<id>.export.md`. `State` is `tbd_model::State`; it derives `Serialize` with a `"name"` tag, containers have `"children"` arrays.
