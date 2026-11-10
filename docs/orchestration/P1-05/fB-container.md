# P1-05 B: fix `export/container.rs` (4 compile errors)
Follow AGENTS.md. Modify ONLY `crates/tbd-markdown/src/export/container.rs` and, if a signature must change, the call sites in `crates/tbd-markdown/src/export/mod.rs`. Output complete changed files, no discussion. Behavior: `_serializeBlockquote` / `_serializeFootnote` in `.orchestrate/P1-05/ref/stateToMarkdown-containers.ts`.
Errors (all the same cause: the functions take `exporter: &ExportMarkdown` but call `&mut self` methods such as `convert_states_to_markdown`):
```
container.rs:16:21, 20:9, 30:16, 47:17  error[E0596]: cannot borrow `*exporter` as mutable, as it is behind a `&` reference
```
Change the parameter to `exporter: &mut ExportMarkdown` in every function in container.rs and pass `self`/`&mut *self` accordingly at the call sites in mod.rs. Verification: `cargo build -p tbd-markdown` shows no error in container.rs.
