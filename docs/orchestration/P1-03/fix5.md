# P1-03 housekeeping — one clippy error left

Follow AGENTS.md. Modify ONLY `crates/tbd-model/src/tree.rs`. Do not discuss; output the complete file. Change nothing else.

`cargo clippy --workspace --all-targets --all-features -- -D warnings` reports one error: `clippy::collapsible_if` at `tree.rs:337-341` in `insert_child`:
```
if let Some(pid) = parent {
    if !self.nodes.contains_key(pid) {
        return Err(TreeError::UnknownBlock);
    }
}
```
Collapse it with an edition-2024 let-chain: `if let Some(pid) = parent && !self.nodes.contains_key(pid) { return Err(TreeError::UnknownBlock); }`.

Verification: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test -p tbd-model --features testing tree` (6 tests pass).
