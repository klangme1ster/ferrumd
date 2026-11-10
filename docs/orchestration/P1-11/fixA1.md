# P1-11 part A fix round 1

Follow AGENTS.md. Modify ONLY `crates/tbd-inline/src/model.rs`. Output the complete file, no discussion. Do not weaken tests except for the wrong test inputs named below.

`cargo test -p tbd-inline --features testing` — 4 failures in `model.rs`:
1. `highlights` is serialized as `null` (`"highlights": Null` in the output of `to_golden_json`). Every `highlights: Option<Vec<Highlight>>` field in the `Token` variants needs `#[serde(default, skip_serializing_if = "Option::is_none")]`. Check ALL variants (also the other optional fields: `content_range`, `kind`, `close_tag`, `content`, `children` of html_tag).
2. `to_golden_json` leaves `range` in UTF-8 (`{"start":6,"end":7}`) — expected: `range` AND `range16` both UTF-16 (`{"start":3,"end":4}` for token `x` in text `"é😀x"`). After serializing, overwrite BOTH keys `range` and `range16` with the UTF-16 range (use `tbd_model::offsets::range8_to_range16`).
3. `model_html_tag_null_attrs`, `model_strong_with_child`, `model_optional_fields_absent`: `from_golden_json(&json, "")` fails with "Offset is out of bounds" because the tests pass the empty string `""` as text for tokens whose range is non-empty. Fix the TESTS to pass a text long enough for their ranges (e.g. `"<a>"` for the html_tag test, `"a"` for the optional-field test, the matching string for the strong test), and replace `.as_object().unwrap()` in the last test with a `let Some(obj) = out.as_object() else { panic!(..) };` (clippy denies unwrap).
