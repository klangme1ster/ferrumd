# P1-05 part A fix round 1

Follow AGENTS.md. Modify ONLY `crates/tbd-markdown/src/util/list_marker.rs` and `crates/tbd-markdown/src/util/string_width.rs`. Output complete files, no discussion. The reference is `.orchestrate/P1-05/ref/listMarker.ts` — behavior must match it exactly; if a test disagrees with the TypeScript, fix the TEST input/expectation to what the TypeScript really does (e.g. pass the explicit style hint to `parse_list_marker`, the way upstream does), but if the Rust code deviates from the TypeScript, fix the CODE.

`cargo test -p tbd-markdown list_marker` — 3 failures:
1. `list_marker_format_roman_iv`: `parse_list_marker("iv.", None)` then formatting gives `"IV."`, expected `"iv."`. Check in listMarker.ts how a lowercase roman marker without a style hint is classified (e.g. `i`, `v`, `x`… are ambiguous with alpha); make parse + format agree with upstream, and make the test use the hint upstream would (`Some(ListStyle::LowerRoman)`) if that is what the TS requires. `iv`/`IV` must both round-trip.
2. `list_marker_alpha_z_continuation`: formatting value 27 with style from `first_marker_style("aa")` gives `"XXVII."` instead of `"aa."`. The test helper/style is wrong or `format_list_marker` is; per listMarker.ts alpha values above 26 must produce `aa`, `ab`, … (bijective base 26). Build the expected marker with `ListStyle::LowerAlpha` and make sure `write_alpha` handles values > 26.
3. `list_marker_parens_round_trip`: `parse_list_marker("(a).", None)` is not a valid marker; the `()` delimiter marker is written `(a)`. Use `"(a)"` and expect `format_list_marker(..) == "(a)"`.

Clippy errors (the workspace runs `-D warnings`), fix them:
- list_marker.rs:115 `inner.contains(|c| c == '(' || c == ')')` → `inner.contains(['(', ')'])`
- list_marker.rs:125 `body.contains(|c| c == '(' || c == '.' || c == ')')` → `body.contains(['(', '.', ')'])`
- list_marker.rs:192-193 returning a `let` binding: return the expression directly (also in the UpperRoman branch).
- string_width.rs:55 `code_point >= 0x200C && code_point <= 0x200F` → `(0x200C..=0x200F).contains(&code_point)`

Verification: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test -p tbd-markdown list_marker` (all pass), `cargo test -p tbd-markdown string_width`.
