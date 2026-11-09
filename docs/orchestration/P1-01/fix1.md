# P1-01 correction round 1 — compile errors and three bugs

Follow AGENTS.md. Modify ONLY `crates/tbd-model/src/testing.rs` and `crates/tbd-model/tests/state_json.rs`. Do not discuss; output the complete changed files. `state.rs`, `lib.rs` and `Cargo.toml` are correct, do not touch them.

`cargo clippy --workspace --all-targets --all-features -- -D warnings` fails:

1. `testing.rs:54`: `error[E0599]: cannot write into std::string::String` for `write!(output, "{}{}", sign, change).unwrap();`. Cause: `std::fmt::Write` is not imported. Fix without `unwrap()`: import `std::fmt::Write` and use `output.push_str(&format!(...))` or `let _ = write!(...)`.
2. `testing.rs:26`: `unused variable: ext` in `else if let Some(ext) = path.extension()...`. Remove that useless `let Some(ext)` condition: a file is a golden if its file name ends with `.{kind}`.
3. BUG in `collect_ids` (`testing.rs`): it builds the id from `path.file_stem()`. For `0001.state.json` and `kind = "state.json"` that yields `0001.state`, wrong. The id must be the path relative to the profile folder with the suffix `.{kind}` removed, for example `cm-0.31/0001`. Compute it with the file name (`to_string_lossy`) and `strip_suffix(&format!(".{kind}"))`.
4. Library code must not use `unwrap()` (clippy `unwrap_used` is denied): `path.file_name().unwrap()`, `path.file_stem().unwrap()` and `.unwrap()` on `write!` in `testing.rs`. Use `expect("...")` with a clear message, or avoid them (item 3 removes the `file_stem` case). Also replace `expect(&format!(...))` by `unwrap_or_else(|e| panic!(...))` (clippy `expect_fun_call`).
5. `tests/state_json.rs:51`: `.unwrap_err()` is denied by clippy `unwrap_used`. Replace with `let Err(err) = serde_json::from_str::<State>(...) else { panic!("expected an error") };`. Keep the assertion that the message contains `nope`.
6. Finally make the formatting clean (`cargo fmt` style): long `assert!` lines in `tests/state_json.rs` and long `if ... { ... } else { ... }` expressions in `testing.rs` must be rustfmt-clean.

Verification (all must pass):
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-model --features testing --test state_json
```
