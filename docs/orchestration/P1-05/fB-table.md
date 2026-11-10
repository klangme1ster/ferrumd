# P1-05 B: fix `export/table.rs` (2 compile errors)
Follow AGENTS.md. Modify ONLY `crates/tbd-markdown/src/export/table.rs`. Output the complete file, no discussion. Keep behavior identical to `_serializeTable` in `.orchestrate/P1-05/ref/stateToMarkdown-containers.ts`.
Errors:
```
table.rs:17:18 error[E0615]: attempted to take value of method `children` on type `&tbd_model::State`: method, not a field
table.rs:27:24 error[E0615]: attempted to take value of method `children` on type `&tbd_model::State`: method, not a field
```
`State::children()` returns `Option<&[State]>`; a better fix is to match on the concrete variants (`State::Table(t)` → `t.children`, `State::TableRow(r)` → `r.children`, `State::TableCell(c)` → `c.text`, `c.meta.align`) in `tbd_model::state`. Verification: `cargo build -p tbd-markdown` shows no error in table.rs.
