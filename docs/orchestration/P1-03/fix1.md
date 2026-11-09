# P1-03 correction round 1 — compile errors in tree.rs

Follow AGENTS.md. Modify ONLY `crates/tbd-model/src/tree.rs`. Do not discuss; output the complete file. Keep the public API from the task unchanged.

`cargo check -p tbd-model --features testing --all-targets` fails. Library errors (fix these first):

1. `tree.rs:480, 486 (two), 490, 496, 500`: `E0532: expected unit struct, unit variant or constant, found tuple variant NodeKind::TableCell / BulletList / OrderList / ListItem / TaskList / TaskListItem`. In match patterns these variants carry data, so write `NodeKind::TableCell(_)`, `NodeKind::BulletList(_)`, `NodeKind::OrderList(_)`, `NodeKind::ListItem(_)`, `NodeKind::TaskList(_)`, `NodeKind::TaskListItem(_)`. (`Table` and `TableRow` carry no data and stay without parentheses.)
2. `tree.rs:215`: `E0308: expected &Vec<BlockId>, found &[_; 0]`. An empty fallback must have the same type as the other match arm; make the function return `&[BlockId]` and convert the arms with `.as_slice()` / `&[]`.
3. `tree.rs:321-325` (`update_parents`): `E0502` borrow errors: `for &child_id in &node.children` keeps an immutable borrow of `self.nodes` while `self.nodes[child_id].parent = ...` and `self.update_parents(...)` need `&mut self`. Fix by cloning the children first: `let children = self.nodes[id].children.clone(); for child_id in children { ... }`. The parameter `parent` is unused there: either use it (set `self.nodes[id].parent = parent;`) or remove it.
4. `tree.rs:343-347` (`insert_child`): `E0499`: `let children = match parent { None => &mut self.root_children, ... }` is held while `self.add_subtree(state)` needs `&mut self`. Fix by first calling `let id = self.add_subtree(state);` (before taking the mutable borrow of the child list), then clamp the index and insert `id` into the child list, then set the parent field.

Test-code errors appear only after the library compiles. Known one: in the test around `tree.rs:660-672`, `states` is moved by `Document::from_states(states)` and used again afterwards (`E0382`): pass `states.clone()` instead.

Do not weaken any test. If a test fails after it compiles, fix the library code.

Verification (all must pass; the second command's output must list `tree::tests::golden_round_trip`, `remove_then_insert_restores`, `path_round_trip_nested_list`, `move_to_rejects_cycle`, `random_ops_keep_invariants`):
```
cargo fmt --check
cargo test -p tbd-model --features testing tree
cargo clippy --workspace --all-targets --all-features -- -D warnings
```
