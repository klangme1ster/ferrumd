# P1-03 correction round 3 — two logic bugs and the clippy errors

Follow AGENTS.md. Modify ONLY `crates/tbd-model/src/tree.rs`. Do not discuss; output the complete file. Keep the public API unchanged. Do not weaken or delete any test.

Current state: the code compiles, 3 of 5 tests pass, 2 fail because of BUGS IN THE LIBRARY CODE, and clippy reports style errors.

## Bug 1 — `move_to` does not detect "move under itself" (test `move_to_rejects_cycle` fails: `left: Ok(()), right: Err(Cycle)`)
In `move_to`, the closure `is_descendant(target)` only walks the strict ancestors of `target`. So `new_parent == Some(id)` (moving a block into itself) is not caught. Fix: the cycle condition is `p == id || is_descendant(p)` for `new_parent == Some(p)`. Also remove the `panic!("Invalid parent ID")` in the attach step: the parent was already validated above (`UnknownBlock`), so use a pattern that cannot panic (e.g. `let Some(node) = self.nodes.get_mut(pid) else { return Err(TreeError::UnknownBlock); };`). Validate everything BEFORE detaching the node, so that an error leaves the document unchanged.

## Bug 2 — `id_at_path` ignores the first path element (test `path_round_trip_nested_list` fails: `left: Some(BlockId(1v1)), right: None` for `id_at_path(&[99])`)
`id_at_path` starts with `self.root_children.first()` and then only uses `path.iter().skip(1)`. The first element is the index into `root_children`. Fix: `let mut current_id = *self.root_children.get(path[0])?;` (return `None` if out of range), then follow `path[1..]` through `children`. Empty path stays `None`.

## Clippy errors (`cargo clippy --workspace --all-targets --all-features -- -D warnings`), fix all:
1. `tree.rs:235` (`path`): `clippy::while_let_loop`: rewrite the `loop { match self.parent(current) { Some(..) => .., None => break } ... }` as `while let Some(pid) = self.parent(current) { ... }`.
2. `tree.rs:262`: `clippy::clone_on_copy`: `BlockId` is `Copy`; write `*self.root_children.get(path[0])?` (see Bug 2), no `.clone()`.
3. `tree.rs:393`: `clippy::redundant_closure` and `clippy::unnecessary_map_or`: rewrite as `new_parent.is_some_and(|p| p == id || is_descendant(p))`.
4. `tree.rs:396`: `clippy::collapsible_if`: collapse `if let Some(pid) = new_parent { if !self.nodes.contains_key(pid) { ... } }` into `if let Some(pid) = new_parent && !self.nodes.contains_key(pid) { ... }` (edition 2024 let-chains) or an equivalent form.
5. `tree.rs:603` (test `remove_then_insert_restores`): `unused variable: new_id`. Use it (for example `assert_eq!(doc.path(new_id), recorded_path)`) or prefix with `_`.
6. `tree.rs:660` (test): `clippy::expect_fun_call` for `.expect(&format!(...))`: use `.unwrap_or_else(|| panic!("id_at_path({:?}) should be Some", p))`.
7. `tree.rs:784` (test): `clippy::collapsible_match`: merge the inner `if` into the outer `match` arm as a guard.

Verification (all must pass; the second command must show 5 passed):
```
cargo fmt --check
cargo test -p tbd-model --features testing tree
cargo clippy --workspace --all-targets --all-features -- -D warnings
```
