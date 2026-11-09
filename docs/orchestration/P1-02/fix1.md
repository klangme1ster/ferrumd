# P1-02 correction round 1 — clippy errors in the tests of offsets.rs

Follow AGENTS.md. Modify ONLY `crates/tbd-model/src/offsets.rs`. Do not discuss; output the complete file. Behavior of the library code and the existing test assertions must stay exactly the same.

`cargo clippy --workspace --all-targets --all-features -- -D warnings` fails with 3 errors, all inside `#[cfg(test)] mod tests`:

1. `offsets.rs:230` and `offsets.rs:231`: `error: this range is empty so it will yield no values` (`clippy::reversed_empty_ranges`) for `range16_to_range8(s, 2..1)` and `range8_to_range16(s, 2..1)`. The reversed range is intentional (it tests `OffsetError::InvalidRange`). Do not delete or weaken the assertions. Fix by building the range from variables so the literal is not a reversed range, for example `let (start, end) = (2usize, 1usize);` and `start..end` in both calls.
2. `offsets.rs:265`: `error: unused variable: max_u16`. Remove the unused variable (or use it, if it was meant to bound a loop).

After the fix, formatting must stay clean for `cargo fmt --check`.

Verification (all must pass):
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-model offsets
```
