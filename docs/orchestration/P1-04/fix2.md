# P1-04 fix round 2 — compile errors

Follow AGENTS.md. Modify ONLY `crates/tbd-markdown/src/export/mod.rs`, `crates/tbd-markdown/src/export/boundary.rs`, `crates/tbd-markdown/src/export/leaf.rs`. Do not touch tests. Output complete changed files, no discussion.

Errors from `cargo test -p tbd-markdown --test export_leaf`:
1. mod.rs:157 `State::ThematicBreak(s)` is passed to `leaf::serialize_text_paragraph(&ParagraphState, ..)`. Add in leaf.rs `pub fn serialize_thematic_break(state: &ThematicBreakState, indent: &str) -> String` with the same body as serialize_text_paragraph (upstream uses the same function for both) and call that.
2. mod.rs:66 `self.block_boundary.reset()` in `fn generate(&self, ..)` but `reset` takes `&mut self`. Change `BlockBoundaryResolver::reset` to take `&self` (the cache is a RefCell, so `borrow_mut().clear()` works through `&self`).
3. Warnings (clippy runs with -D warnings): in mod.rs `previous_list` is assigned but never read. Remove the variable and its assignments (container handling is P1-05); also remove any import (e.g. `ListMeta`) that becomes unused.

Verification: `cargo fmt --check`, `cargo clippy -p tbd-markdown --all-targets -- -D warnings`, `cargo test -p tbd-markdown --test export_leaf`.
