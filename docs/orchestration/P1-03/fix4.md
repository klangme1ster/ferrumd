# P1-03 round 4 — `insert_child` must not panic and must not leak on an unknown parent

Follow AGENTS.md. Modify ONLY `crates/tbd-model/src/tree.rs`. Do not discuss; output the complete file. Do not weaken or delete any test.

Problem in `Document::insert_child(&mut self, parent: Option<BlockId>, index: usize, state: State) -> BlockId`: it first inserts the whole subtree into the arena (`add_subtree`) and only then looks up the parent. For an unknown parent id it hits `panic!("Invalid parent ID")` after the nodes were already allocated (leaked slots). Library code must not panic.

Change:
1. New signature: `pub fn insert_child(&mut self, parent: Option<BlockId>, index: usize, state: State) -> Result<BlockId, TreeError>`.
2. Validate first: if `parent` is `Some(pid)` and `pid` is not in the arena, return `Err(TreeError::UnknownBlock)` BEFORE touching the arena, so a failed call leaves the document unchanged. Then add the subtree, clamp `index` to the child count, insert, set parents. No `panic!`, no `unwrap()`, no `expect()` in library code.
3. Update every caller and test in this file to the new signature (use `.expect("insert")` or `?` in tests; never `unwrap()`).
4. Add a test `insert_child_unknown_parent_is_error`: remove a block to obtain a stale `BlockId`, call `insert_child(Some(stale), 0, <paragraph state>)`, assert `Err(TreeError::UnknownBlock)` and that `to_states()` is unchanged and `debug_validate()` is `Ok`.
5. Also check `remove`: for an unknown id it must return `None` without doing any work first (call `self.nodes.get(id)?` before `collect_state`).

Verification (all must pass; the second command must show 6 tests passed):
```
cargo fmt --check
cargo test -p tbd-model --features testing tree
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo run -p xtask -- check-wasm
```
