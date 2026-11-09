# P1-01 correction round 3 — optional fields serialize as `null`

Follow AGENTS.md. Modify ONLY `crates/tbd-model/src/state.rs`. Do not discuss; output the complete file. Do not touch any other file.

`cargo test -p tbd-model --features testing --test state_json` fails in `golden_states_round_trip`:
```
 "meta": {
-  "fenceChar": null,
-  "fenceLength": null,
   "lang": "",
   "type": "indented"
 },
```
The golden JSON has no `fenceChar`/`fenceLength` keys, but our serialization emits `null` for them. The specification requires: every `Option<T>` field must carry `#[serde(default, skip_serializing_if = "Option::is_none")]` so a missing field stays missing.

These `Option` fields currently lack the attribute (add it to ALL of them, keep the ones that already have it):
- `CodeBlockMeta`: `fence_length`, `fence_char`
- the GitHub-alert meta struct: `blank_line_after_marker`
- the ordered-list meta struct: `source_markers`
- `TaskListItemMeta`: `order_marker`
- `ListItemMeta`: `order_marker`
Search the whole file for any other `Option<` struct field without the attribute and fix it too. Do not change anything else.

Verification (all must pass):
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-model --features testing --test state_json
```
