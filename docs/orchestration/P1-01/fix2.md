# P1-01 correction round 2 — wrong module nesting in testing.rs

Follow AGENTS.md. Modify ONLY `crates/tbd-model/src/testing.rs`. Do not discuss; output the complete file. Do not touch any other file.

Problem: `testing.rs` wraps all its content in an inner `pub mod testing { ... }`. `lib.rs` already declares `#[cfg(feature = "testing")] pub mod testing;`, so the file itself IS the module. The inner `mod testing` causes
`error: module has the same name as its containing module (clippy::module_inception)` and the functions end up at `tbd_model::testing::testing::golden_ids`. The tests expect `tbd_model::testing::golden_ids`, `tbd_model::testing::load_golden` and `tbd_model::testing::assert_json_eq` (compile errors `E0425: cannot find function golden_ids in module tbd_model::testing`).

Fix: remove the inner `pub mod testing { ... }` wrapper. Put the `use` statements at the top of the file and the three public functions `golden_ids`, `load_golden`, `assert_json_eq` (plus private helpers) directly at file level. Keep their behavior and signatures unchanged. Keep the file free of `unwrap()` (use `expect("...")` or `unwrap_or_else(|e| panic!(...))`).

Verification (all must pass):
```
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-model --features testing --test state_json
```
