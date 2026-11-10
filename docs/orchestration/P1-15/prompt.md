# Task P1-15 (first half): `markdown_escape.rs` and `refs.rs`

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. Ported-file headers `// Ported from marktext/marktext@a520bef packages/muya/src/<path>.ts (MIT).` No `unwrap()`/`expect()` in library code or tests (use `let Some(x) = .. else { panic!(..) }`, `matches!`, `unwrap_or_else(|e| panic!(..))`). `serde_json`, `regex`, `fancy-regex`, `tbd-model` are already dependencies; add NO others. Preserve upstream behavior exactly. Offsets/strings: Rust `&str`/`char`, iterate by `char` where TS iterates by code point (`Array.from(string)`).

## Read (context only)
- `.orchestrate/P1-15/ref/markdownEscape.ts` (`utils_markdownEscape.ts`), `referenceLabel.ts`, `referenceDefinitions.ts` (+ `referenceDefinitions.spec.ts` if present): specification and test cases
- `crates/tbd-inline/src/rules.rs` (`ASCII_PUNCTUATION`, `CHARACTER_REFERENCE` consts, `REFERENCE_DEFINITION` static, `Rule::captures(&str) -> Option<Vec<Option<(usize, usize)>>>`), `crates/tbd-inline/src/model.rs`, `crates/tbd-model/src/state.rs` (`State`, `ParagraphState { text, .. }`, `State::children()`)
- Data files (embed with `include_str!`): `crates/tbd-inline/data/case_folding.json` (`{"mappings": {"µ":"μ", ...}}`), `crates/tbd-inline/data/html5_entities.json` (`{"entities": {"amp":"&", "Dcaron":"Ď", ...}}`: HTML5 named references WITHOUT the trailing `;`)

## Edit
- `crates/tbd-inline/src/lib.rs`: add `pub mod markdown_escape; pub mod refs;`
- `crates/tbd-inline/src/markdown_escape.rs` (new): port of `utils/markdownEscape.ts`: `decode_character_reference(reference: &str) -> String` (numeric: decimal/hex, `0`, > 0x10FFFF and surrogates → U+FFFD; named: look up the name between `&` and `;` in the embedded entities table (parse the JSON once in a `LazyLock<HashMap<String,String>>`; a failed parse of the embedded data is a programmer error → panic with a clear message inside the LazyLock init, no unwrap); unknown name → return the reference unchanged, as `decodeHTMLStrict` does), `decode_markdown_string(text: &str) -> String` (decode once: `\\` + ASCII punctuation → the punctuation; character references → decoded; implement by scanning the string with `fancy_regex`/`regex` built from `ASCII_PUNCTUATION` and `CHARACTER_REFERENCE` (case-insensitive), or by hand), `escape_link_attribute`, `encode_link_title`, `is_punctuation_escape(text: &str, index: usize) -> bool` (byte index, ASCII check).
- `crates/tbd-inline/src/refs.rs` (new): 
  - `normalize_label(label: &str) -> String` = `normalizeReferenceLabel`: collapse runs of `[\t\n\r\f\p{Zs}]` to one space (`regex` supports `\p{Zs}`), trim ONE leading and ONE trailing space (the TS `/^ | $/g`), then map every char through the case-folding `mappings` table (parsed once from the embedded JSON in a `LazyLock`), falling back to `char::to_lowercase()` (collect the lowercase iterator, TS `toLowerCase()` of one code point).
  - `pub struct ReferenceDefinitionData { pub href: String, pub title: String }`, `pub type Labels = std::collections::HashMap<String, ReferenceDefinitionData>`.
  - `pub struct ParsedReferenceDefinition { pub raw, left_bracket, label, backlash, right_bracket, left_href_marker, href, right_href_marker, left_title_space: Option<String>, title_marker, title, right_title_space: String }` (all `String` unless noted) and `pub fn parse_reference_definition(text: &str) -> Option<ParsedReferenceDefinition>` using the `REFERENCE_DEFINITION` rule's capture groups exactly as `parseReferenceDefinition` (groups 1..=11, missing optional groups → empty string, except group 8 `left_title_space` which stays `None` when absent).
  - `pub fn get_reference_definition(text: &str) -> Option<(String, ReferenceDefinitionData)>` (= label normalized from `label + backlash`, href/title via `decode_markdown_string`).
  - `pub fn collect_labels(states: &[tbd_model::State]) -> Labels`: depth-first walk in document order through `State::children()`; for every paragraph, the FIRST definition per label wins.
  - `pub struct ReferenceDefinitionIndex { revision: Option<u64>, labels: Labels }` with `pub fn collect(&mut self, states: &[State], revision: u64) -> &Labels` that recomputes only when the revision differs from the cached one.

## Tests (`#[test]`, in the same files, names start with `markdown_escape_` / `refs_`)
- markdown_escape: `&amp;` → `&`, `&#35;` → `#`, `&#x22;` → `"`, `&Dcaron;` → `Ď`, `&#0;` → U+FFFD, `&bogus;` stays, `\*` → `*`, `\a` stays `\a`, decode-once (`\&amp;` → `&amp;`... check what the TS regex does: the escaped `&` is the punctuation, the following `amp;` stays literal), `escape_link_attribute`, `encode_link_title`, `is_punctuation_escape`.
- refs: `normalize_label("  Foo   BAR ")` == `"foo bar"`, `"ẞ"` folds to `"ss"` (check the JSON), `"ß"` → `"ss"`, `"ǅ"`/ordinary `"É"` lowercases to `"é"`, tabs/newlines collapse; `parse_reference_definition("[foo]: /url \"title\"")` fields; `"[foo]: /url"` has no title, `left_title_space == None`; non-definition → None; `collect_labels` first-wins with two paragraphs defining `[a]`, definitions nested in a block quote are found; the revision cache returns the same labels without recomputing (assert via a counter-free check: change the states but pass the same revision → old labels).

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-inline markdown_escape
cargo test -p tbd-inline refs
cargo run -p xtask -- check-wasm
```
