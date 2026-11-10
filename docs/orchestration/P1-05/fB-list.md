# P1-05 B: fix `export/list.rs` (16 compile errors)
Follow AGENTS.md. Modify ONLY `crates/tbd-markdown/src/export/list.rs`. Output the complete file, no discussion. Behavior must stay faithful to the TypeScript in your read list (`_serializeListBlock`, `_serializeListItem`, `_orderedItemMarker`, `_listItemIndent`, ...).
Errors:
```
list.rs:4:5 / 4:40  E0603 enum import `ListDelimiter` / `ListStyle` is private  -> import them from `tbd_model::state::{ListDelimiter, ListStyle}`, not from util::list_marker
list.rs:31:32   E0609 no field `marker` on `&BulletListState`  -> use `s.meta.marker`
list.rs:141:74  E0507 cannot move out of `meta.delimiter` (Option<ListDelimiter>)  -> `.clone()`
list.rs:156:90  E0382 use of moved value `meta_style`  -> `.clone()` (ListStyle is not Copy)
list.rs:269:28  E0308 expected `&String`, found `&str` at `.unwrap_or("")`  -> map to `&str` first (`.map(|s| s.as_str()).unwrap_or("")`) or compare via `as_str()`
list.rs:336:39/52, 338:13, 341:9, 367:31, 385:26  E0277/E0308/E0599 `Option<str>` / `Vec::remove(0)` returns `String`
   -> the preserved source marker must be an owned `Option<String>`: `let preserved: Option<String> = m.source_markers.as_mut().and_then(|v| if v.is_empty() { None } else { Some(v.remove(0)) });`
      then `preserved.as_deref()` where a `&str` is needed
list.rs:387:16  E0425 cannot find value `first_item` -> add it as a parameter of the function containing this code and pass it from the caller (upstream `_orderedItemMarker(listInfo, firstText, firstItem)`)
list.rs:393:20  E0308 expected usize, found u8 -> `" ".repeat(min_spaces_after_marker(..) as usize)`
list.rs:463:27, 466:54  E0615 `children` is a method on `State` (returns Option<&[State]>), not a field -> `state.children().unwrap_or(&[])` or match the concrete variant
```
The `cargo build` output may show further errors after these are fixed; fix those too if they are in list.rs. No `unwrap()`/`expect()` in library code.
Verification: `cargo build -p tbd-markdown` shows no error in list.rs.
