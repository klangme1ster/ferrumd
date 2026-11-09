# P1-02 correction round 2 — the proptest tests never run

Follow AGENTS.md. Modify ONLY `crates/tbd-model/src/offsets.rs`. Do not discuss; output the complete file. Library code (everything outside `#[cfg(test)] mod tests`) must stay unchanged.

`cargo test -p tbd-model offsets` reports `9 passed`, but the two property tests `roundtrip` and `index_agreement` inside the `proptest! { ... }` block are NOT among them. In the `proptest!` macro every function needs a `#[test]` attribute; without it the functions are never executed, so the required proptest acceptance criteria are not verified.

Fix:
1. Add `#[test]` above `fn roundtrip` and above `fn index_agreement` inside the `proptest!` block. Use `prop_assert_eq!` instead of `assert_eq!` inside the proptest functions.
2. In `index_agreement` the specification says: `Utf16Index` agrees with the naive functions for every UTF-8 offset (valid or not) and every UTF-16 offset from 0 to the UTF-16 length PLUS 1. So iterate `0..=s.len() + 1` for the UTF-8 offsets and `0..=max_u16 + 1` for the UTF-16 offsets (this also checks that both return the same `OutOfBounds` / `NotCharBoundary` / `SplitsSurrogatePair` errors).
3. Keep everything else. If a property test then FAILS, do not weaken it: report the failing input and fix the library code so the naive functions and `Utf16Index` agree and the round trip holds.

Verification (all must pass; the output of the second command must list `offsets::tests::roundtrip` and `offsets::tests::index_agreement`):
```
cargo fmt --check
cargo test -p tbd-model offsets
cargo clippy --workspace --all-targets --all-features -- -D warnings
```
