# P1-03 correction round 2 — the library compiles now; the TESTS in tree.rs do not

Follow AGENTS.md. Modify ONLY `crates/tbd-model/src/tree.rs`. Do not discuss; output the complete file. The public API and the library logic stay as they are, except where item 1 says otherwise.

`cargo check -p tbd-model --features testing --all-targets` still fails. Errors, all in tests unless noted:

1. Library, one line: `Document` does not implement `Debug` (`E0277` at 684/708, needed by proptest). Add `#[derive(Debug, Clone)]` above `pub struct Document`.
2. `tree.rs:600` and `tree.rs:728`: `E0599: no method named expect found for struct BlockId`. `insert_child` returns a `BlockId`, not an `Option`. Remove the `.expect(...)` calls on its result.
3. `tree.rs:677`: `E0382: borrow of moved value: states` in `move_to_rejects_cycle`. Pass `states.clone()` to `Document::from_states` and compare with the original afterwards.
4. `tree.rs:702`: `E0425: cannot find value len` and `tree.rs:708`: `warning: cannot test inner items`. The test `random_ops_keep_invariants` is structured wrongly: a `#[test] fn` that contains a `proptest!` block which contains another `#[test] fn` of the same name (an inner item is never run). Replace the whole test (`prop_compose!` helpers included) with this simple structure:
   - plain helper `fn initial_doc() -> Document` (block quote containing a bullet list with two list items, each holding one paragraph; plus two top-level paragraphs), no `prop_compose!`;
   - plain helpers on `Document` in the test module: `all_ids(doc) -> Vec<BlockId>` (depth-first over `children(None)` recursively, ALL nodes, not only leaves), `paragraph_ids(doc)` (ids whose kind is `NodeKind::Paragraph(_)`), `container_ids(doc) -> Vec<Option<BlockId>>` (`None` for the top level plus every id whose kind is `BlockQuote(_)`, `ListItem(_)`, `GithubAlert(_)`, `Footnote(_)` or `TaskListItem(_)`). Do NOT use `leaves_in_order()` to find containers: containers are not leaves, so that finds none;
   - one module-level `proptest! { #[test] fn random_ops_keep_invariants(ops in prop::collection::vec((0u8..3, any::<u16>(), any::<u16>()), 0..30)) { ... } }`. For each `(op, a, b)`: op 0 inserts a new paragraph into container `container_ids[a % len]` at index `b % (children_len + 1)`; op 1 removes paragraph `paragraph_ids[a % len]` if there is one; op 2 moves paragraph `paragraph_ids[a % len]` into container `container_ids[b % len]` at index `a % (children_len + 1)` and expects `Ok(())`. After EVERY operation assert `doc.debug_validate().is_ok()` (use `prop_assert!`). At the end assert `Document::from_states(doc.to_states()).to_states() == doc.to_states()`.
5. Remove ALL `unwrap()` calls in the test module (clippy denies them, 9 occurrences, e.g. `tree.rs:540-541` `serde_json::to_value(...).unwrap()`, `tree.rs:580`, `tree.rs:672`): use `.expect("...")` for `Result`/`Option` values, or `let Some(x) = ... else { panic!(...) }`.

Do not weaken any assertion. If a test fails once it compiles, fix the library code (not the test) and keep going.

Verification (all must pass; the second command's output must list `tree::tests::golden_round_trip`, `tree::tests::remove_then_insert_restores`, `tree::tests::path_round_trip_nested_list`, `tree::tests::move_to_rejects_cycle` and `tree::tests::random_ops_keep_invariants`):
```
cargo fmt --check
cargo test -p tbd-model --features testing tree
cargo clippy --workspace --all-targets --all-features -- -D warnings
```
