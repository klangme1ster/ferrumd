# Task P1-03: Block tree arena with stable ids (tbd-model)

Follow AGENTS.md. Implement exactly this task. Modify ONLY the files listed under "Edit". Do not discuss; output the complete changed files.

## Read (context only, do not edit)
- `AGENTS.md`
- `crates/tbd-model/src/state.rs` (the `State` enum and all `*State` / `*Meta` structs; this is the data you convert from and to)
- `crates/tbd-model/src/lib.rs`, `crates/tbd-model/Cargo.toml`
- `crates/tbd-model/src/testing.rs` (helpers `golden_ids(profile, kind)`, `load_golden`, `assert_json_eq`; feature `testing`)

## Edit
- `crates/tbd-model/src/lib.rs` (add `pub mod tree;`, keep the rest)
- `crates/tbd-model/src/tree.rs` (new)
- `crates/tbd-model/Cargo.toml` (add ONE dependency: `slotmap = "1"` under `[dependencies]`; change nothing else)

## Specification (`tree.rs`)
- `slotmap::new_key_type! { pub struct BlockId; }`
- `pub struct Node { pub kind: NodeKind, pub parent: Option<BlockId>, pub children: Vec<BlockId> }`.
- `pub enum NodeKind` is the `State` variant WITHOUT its children. Derive `Debug, Clone, PartialEq`. Variants:
  - leaves keep their whole struct: `Paragraph(ParagraphState)`, `AtxHeading(AtxHeadingState)`, `SetextHeading(SetextHeadingState)`, `ThematicBreak(ThematicBreakState)`, `CodeBlock(CodeBlockState)`, `HtmlBlock(HtmlBlockState)`, `LinkReferenceDefinition(LinkReferenceDefinitionState)`, `MathBlock(MathBlockState)`, `Frontmatter(FrontmatterState)`, `Diagram(DiagramState)`, `TableCell(TableCellState)`;
  - containers keep only their meta: `BlockQuote(Option<BlockQuoteMeta>)`, `GithubAlert(GithubAlertMeta)`, `OrderList(OrderListMeta)`, `BulletList(BulletListMeta)`, `Table`, `TaskList(TaskListMeta)`, `TaskListItem(TaskListItemMeta)`, `ListItem(Option<ListItemMeta>)`, `TableRow`, `Footnote(FootnoteBlockMeta)`.
  A hand-written enum is fine (a `macro_rules!` is optional). The conversions `State -> (NodeKind, Vec<State>)` and `(NodeKind, Vec<State>) -> State` MUST be exhaustive `match` expressions without a wildcard `_` arm, so that adding a `State` variant later breaks compilation. For leaves the children vector is empty.
- `pub struct Document { nodes: slotmap::SlotMap<BlockId, Node>, root_children: Vec<BlockId> }` with:
  - `pub fn new() -> Self` and `impl Default`
  - `pub fn from_states(states: Vec<State>) -> Self` and `pub fn to_states(&self) -> Vec<State>` (lossless, in order)
  - `pub fn get(&self, id: BlockId) -> Option<&Node>`
  - `pub fn parent(&self, id: BlockId) -> Option<BlockId>` (None for top-level blocks and unknown ids)
  - `pub fn children(&self, parent: Option<BlockId>) -> &[BlockId]` (`None` = the top-level blocks; unknown id = empty slice)
  - `pub fn index_in_parent(&self, id: BlockId) -> Option<usize>`
  - `pub fn path(&self, id: BlockId) -> Vec<usize>` — child indices from the document root, e.g. the second child of the first top-level block is `[0, 1]`; unknown id = empty vec
  - `pub fn id_at_path(&self, path: &[usize]) -> Option<BlockId>` (empty path = None)
  - `pub fn leaves_in_order(&self) -> impl Iterator<Item = BlockId> + '_` — leaf blocks in document order (depth-first)
  - `pub fn text(&self, id: BlockId) -> Option<&str>` and `pub fn text_mut(&mut self, id: BlockId) -> Option<&mut String>` (Some for the 11 leaf kinds)
- Structural mutation (used later by editing operations):
  - `pub fn insert_child(&mut self, parent: Option<BlockId>, index: usize, state: State) -> BlockId` inserts a whole subtree and returns the id of its root; `index` greater than the number of children is clamped to the end.
  - `pub fn remove(&mut self, id: BlockId) -> State` removes the node and all descendants (their slots are freed) and returns the removed subtree as a `State`. For an unknown id: `panic!` with a clear message is NOT allowed; instead return `Option<State>`: `pub fn remove(&mut self, id: BlockId) -> Option<State>`.
  - `pub fn move_to(&mut self, id: BlockId, new_parent: Option<BlockId>, index: usize) -> Result<(), TreeError>` — `index` refers to the child list of `new_parent` AFTER `id` was detached from its old parent; clamped to the end. Errors: unknown id, unknown new parent, or `new_parent` is `id` itself or one of its descendants (`TreeError::Cycle`). Define `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum TreeError { UnknownBlock, Cycle }` with hand-written `Display` and `std::error::Error` (do NOT add `thiserror`).
- `pub fn debug_validate(&self) -> Result<(), String>` checks: every child's `parent` field points to the node that lists it; every node is reachable exactly once from `root_children`; leaf kinds have no children; `Table` contains only `TableRow`; `TableRow` only `TableCell`; `BulletList`/`OrderList` only `ListItem`; `TaskList` only `TaskListItem`. Return a descriptive `Err(String)` on the first violation.
- No `unwrap()`/`expect()` in library code. Keep `#![forbid(unsafe_code)]`. The crate must still build for `wasm32-unknown-unknown` (default features).

## Tests (in `tree.rs`, `#[cfg(test)] mod tests`)
Rules that matter (the same mistakes cost correction rounds before):
- No `unwrap()` anywhere, also not in tests (clippy denies it): use `expect("...")`, `?` with a `Result` return type, or `let ... else { panic!(...) }`.
- Every proptest function inside `proptest! { ... }` MUST carry `#[test]`, otherwise it is never executed.
- Do not write reversed range literals (`2..1`) in tests (clippy denies them).
- All code must be `cargo fmt` clean.

Required tests (exact names, so they can be found in the test output):
1. `golden_round_trip` (gate with `#[cfg(feature = "testing")]`): for every profile in `["default", "all-extensions", "gitlab-math"]` and every id from `golden_ids(profile, "state.json")`: load `Vec<State>`, check `Document::from_states(s.clone()).to_states() == s`, and `debug_validate()` is `Ok`. Assert that at least 4000 documents were checked.
2. `remove_then_insert_restores`: on a nested document (block quote containing a list with items containing paragraphs; at least 3 levels), for several nodes: record `path`, `remove`, `insert_child` at the same parent and index, and check `to_states()` equals the original exactly and `debug_validate()` is `Ok`.
3. `path_round_trip_nested_list`: on a nested list document, for every node reachable by paths, `path(id_at_path(p)) == p`; also `id_at_path(&[99])` is `None`.
4. `move_to_rejects_cycle`: moving a block under its own descendant returns `Err(TreeError::Cycle)` and leaves the document unchanged.
5. proptest `random_ops_keep_invariants` (with `#[test]`): start from a fixed document (block quote with two list items each holding a paragraph, plus a few top-level paragraphs). Generate a random sequence (up to 30) of operations on `Paragraph` blocks only: insert a new paragraph into a random container that accepts arbitrary block children (top level, `BlockQuote`, `ListItem`, `GithubAlert`, `Footnote`, `TaskListItem`) at a random index; remove a random paragraph; move a random paragraph into such a container at a random index. Choose targets by picking random indices into the current list of valid nodes. After EVERY operation `debug_validate()` must be `Ok`; at the end `Document::from_states(doc.to_states()).to_states() == doc.to_states()`.

## Out of scope
Undo/redo, selection, other crates, any other file.

## Verification (all must pass, from the repository root; the second command's output must list all five test names above)
```
cargo fmt --check
cargo test -p tbd-model --features testing tree
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo run -p xtask -- check-wasm
cargo run -p xtask -- check-deps
cargo deny check
```
