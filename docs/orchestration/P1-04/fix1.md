# P1-04 fix round 1 — compile errors

Follow AGENTS.md. Modify ONLY `crates/tbd-markdown/src/export/mod.rs` and `crates/tbd-markdown/src/export/boundary.rs`. Do not discuss; output complete changed files. Do not touch tests.

`cargo build -p tbd-markdown` reports 6 errors:

1. boundary.rs:103 `self.html_boundary(&s.text)` — `html_boundary` takes `&State` but gets `&String`. Change `html_boundary` to take `text: &str` (and drop the inner `match state`), call it with `&s.text`.
2. boundary.rs:121 `self.html_boundaries.insert(...)` behind `&self`. Make the cache a `std::cell::RefCell<HashMap<String, IHtmlBlockBoundary>>` (interior mutability, no new dependency) and use `borrow()` / `borrow_mut()`; keep `reset(&self)` working via `borrow_mut().clear()`. Do not use unwrap.
3. mod.rs:67 `generate` calls `convert_states_to_markdown(states)` but it takes `(states, indent: &str, list_indent: &str, is_tight_item: bool)`. Call it as `self.convert_states_to_markdown(states, "", "", false)` (upstream: indent '' , listIndent '', isTightItem false).
4. mod.rs:101-102 `prepare_block_boundary` returns a tuple `(State, TBlockSeparation)`; the caller uses `.state` / `.separation`. Destructure: `let (new_state, separation) = self.prepare_block_boundary(...); state = new_state;` and pass `separation`.
5. mod.rs:156 `State::Paragraph(s) | State::ThematicBreak(s) =>` binds different types. Split into two separate match arms (each doing the same thing with its own `s`, or use `s.text` through a helper `state.text()`).

Verification: `cargo fmt --check`, `cargo build -p tbd-markdown`, `cargo test -p tbd-markdown --test export_leaf`.
