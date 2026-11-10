# P1-05 B round 2: 6 remaining compile errors
Follow AGENTS.md. Modify ONLY `crates/tbd-markdown/src/export/list.rs` and `crates/tbd-markdown/src/export/mod.rs`. Output complete changed files, no discussion.
```
list.rs:379:37 E0599 no method `as_deref` on `&String`  -> the value is already a `&String`; use `.as_str()` (or restructure; `as_deref` only exists on Option<String>)
list.rs:400:17, 402:17 E0433 cannot find type `ListMarkerPosition` -> add `use crate::util::list_marker::ListMarkerPosition;`
mod.rs:244:61, 247:63, 249:77 E0596 cannot borrow `*self` as mutable, behind a `&` reference -> the method containing these lines (it dispatches to container/list/table serializers taking `&mut ExportMarkdown`) must take `&mut self`; propagate `&mut self` to its callers (e.g. `serialize_simple_block`, `convert_states_to_markdown`).
```
Verification: `cargo build -p tbd-markdown` shows no errors; if new errors appear after these are fixed, fix them too. Then `cargo clippy --workspace --all-targets --all-features -- -D warnings` and `cargo test -p tbd-markdown --test export_all`.
