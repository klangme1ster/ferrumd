# P1-05 part B fix round 1 — compile errors

Follow AGENTS.md. Modify ONLY `crates/tbd-markdown/src/export/{mod.rs,list.rs,container.rs,table.rs}` and, if needed to export types, `crates/tbd-markdown/src/util/list_marker.rs`. Do not touch tests. Output complete changed files, no discussion. Port behavior exactly per the TypeScript references that are in your read list.

`cargo build -p tbd-markdown` reports these errors (file:line:col):
```
src/export/list.rs:387:16: error[E0425]: cannot find value `first_item` in this scope
src/export/list.rs:4:5: error[E0603]: enum import `ListDelimiter` is private: private enum import
src/export/list.rs:4:40: error[E0603]: enum import `ListStyle` is private: private enum import
src/export/list.rs:31:32: error[E0609]: no field `marker` on type `&BulletListState`: unknown field
src/export/list.rs:269:28: error[E0308]: mismatched types: expected `&String`, found `&str`
src/export/list.rs:336:52: error[E0308]: mismatched types: expected `Option<_>`, found `String`
src/export/list.rs:367:31: error[E0277]: the size for values of type `str` cannot be known at compilation time: doesn't have a size known at compile-time
src/export/list.rs:341:9: error[E0277]: the size for values of type `str` cannot be known at compilation time: doesn't have a size known at compile-time
src/export/list.rs:338:13: error[E0277]: the size for values of type `str` cannot be known at compilation time: doesn't have a size known at compile-time
src/export/list.rs:336:39: error[E0277]: the size for values of type `str` cannot be known at compilation time: doesn't have a size known at compile-time
src/export/list.rs:385:26: error[E0599]: the method `unwrap_or_else` exists for enum `Option<str>`, but its trait bounds were not satisfied: method cannot be called on `Option<str>` due to unsatisfied trait bounds
src/export/list.rs:393:20: error[E0308]: mismatched types: expected `usize`, found `u8`
src/export/list.rs:463:27: error[E0615]: attempted to take value of method `children` on type `&tbd_model::State`: method, not a field
src/export/list.rs:466:54: error[E0615]: attempted to take value of method `children` on type `&tbd_model::State`: method, not a field
src/export/table.rs:17:18: error[E0615]: attempted to take value of method `children` on type `&tbd_model::State`: method, not a field
src/export/table.rs:27:24: error[E0615]: attempted to take value of method `children` on type `&tbd_model::State`: method, not a field
src/export/container.rs:16:21: error[E0596]: cannot borrow `*exporter` as mutable, as it is behind a `&` reference: `exporter` is a `&` reference, so it cannot be borrowed as mutable
src/export/container.rs:20:9: error[E0596]: cannot borrow `*exporter` as mutable, as it is behind a `&` reference: `exporter` is a `&` reference, so it cannot be borrowed as mutable
src/export/container.rs:30:16: error[E0596]: cannot borrow `*exporter` as mutable, as it is behind a `&` reference: `exporter` is a `&` reference, so it cannot be borrowed as mutable
src/export/container.rs:47:17: error[E0596]: cannot borrow `*exporter` as mutable, as it is behind a `&` reference: `exporter` is a `&` reference, so it cannot be borrowed as mutable
src/export/list.rs:141:74: error[E0507]: cannot move out of `meta.delimiter` which is behind a shared reference: move occurs because `meta.delimiter` has type `Option<tbd_model::state::ListDelimiter>`, which does not implement the `Copy` trait
src/export/list.rs:156:90: error[E0382]: use of moved value: `meta_style`: value used here after move
error: could not compile `tbd-markdown` (lib) due to 22 previous errors; 1 warning emitted
```
Hints: `ListDelimiter` / `ListStyle` are in `tbd_model::state`, import them from there (list_marker.rs only `use`s them privately). `BulletListState` has `meta.marker`, not `marker`. `Vec::remove(0)` returns `String` (guard with `is_empty()`, return `Option<String>`); the preserved marker must be an owned `Option<String>`, not `Option<str>`. `first_item` must be a parameter threaded into the function that uses it.

Verification: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test -p tbd-markdown --test export_all`, `cargo test -p tbd-markdown`.
