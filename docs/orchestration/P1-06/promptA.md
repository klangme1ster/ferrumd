# Task P1-06 part A: deviation lock + golden export harness

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. No new dependencies (std only in `deviations.rs`).

## Read (context only)
- `crates/tbd-model/src/testing.rs` (`golden_ids`, `load_golden`), `crates/tbd-markdown/tests/export_all.rs` (the existing all-goldens loop; do NOT edit it), `fixtures/deviations.toml` (schema in the comments)
- Upstream pattern "may only shrink": a listed expected failure that now passes is an error ("remove it from the list"); an unlisted failure is an error.

## Edit
- `xtask/src/deviations.rs` (new, std only, no `use crate::...`, no serde/toml): 
  - `pub struct Deviation { pub suite: String, pub id: String, pub profile: String, pub reason: String, pub issue: Option<String> }`
  - `pub fn parse_deviations(text: &str) -> Result<Vec<Deviation>, String>`: minimal hand-written parser for exactly this TOML subset: comment lines (`#`) and blank lines ignored, `[[deviation]]` starts a new entry, `key = "value"` lines with a double-quoted string value (support `\"` and `\\` escapes), keys `suite`,`id`,`profile`,`reason`,`issue`. Errors (with line number) on unknown key, missing required key, a key outside an entry, unterminated string.
  - `pub struct Failure { pub suite: String, pub id: String, pub profile: String, pub detail: String }`
  - `pub fn check_lock(failures: &[Failure], deviations: &[Deviation]) -> Result<(), String>`: for each failure not listed (match suite+profile+id) → collect an error line `unlisted failure: <suite> <profile> <id>` followed by `detail`; for each listed deviation that is not among failures → `deviation <suite> <profile> <id> now passes: remove it from fixtures/deviations.toml`. Return `Err(all lines joined with "\n")` if any.
  - `#[cfg(test)] mod tests` with `#[test]` functions: parse ok (2 entries incl. optional issue), parse errors (unknown key, missing key, unterminated string), `check_lock` ok, unlisted failing → error contains "unlisted" and the detail text, listed-but-passing → error contains "remove". No `unwrap()` anywhere (clippy denies it, also in tests): use `expect`/`matches!`/`let Err(e) = ... else { panic!(..) }`.
- `crates/tbd-markdown/tests/golden_export.rs` (new): `#[path = "../../../xtask/src/deviations.rs"] mod deviations;` (it is `#[allow(dead_code)]`-tolerant: put `#![allow(dead_code)]`-free: add `#[allow(dead_code)]` on the mod line if needed). 
  - `fn run_export_suite() -> Vec<deviations::Failure>`: for profile in `["default","all-extensions","gitlab-math"]`, every id of `golden_ids(profile,"state.json")`: load `Vec<State>`, export with `ExportOptions { list_indentation: ListIndentation::Number(1), fancy_lists: profile == "all-extensions" }`, compare with `fixtures/golden/<profile>/<id>.export.md`; on mismatch push a `Failure` (suite "G-EXPORT") whose `detail` is a readable line diff of expected vs got (simple: first differing line number plus both lines; no new dependency).
  - `#[test] fn golden_export_matches_deviation_lock()`: read `fixtures/deviations.toml` (repo root via `env!("CARGO_MANIFEST_DIR")`/../..), parse, keep only `suite == "G-EXPORT"` entries, `check_lock(&run_export_suite(), &deviations)` must be Ok (panic with the error text otherwise); also assert > 4000 documents were checked (return the count from the runner too).
  - `#[test] fn synthetic_unlisted_failure_reports_diff()` and `#[test] fn synthetic_listed_but_passing_says_remove()` using `check_lock` with hand-built `Failure`/`Deviation` values (no filesystem).

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-markdown --test golden_export
cargo test -p xtask
```
