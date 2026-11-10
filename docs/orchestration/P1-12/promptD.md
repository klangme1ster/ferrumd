# Task P1-12 part D: scanners `html_attributes` and `prefix`

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. Headers `// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/<file>.ts (MIT).` No `unwrap()`/`expect()` in library code; in tests use `let Some(x) = .. else { panic!(..) }`/`matches!`/`assert_eq!`, NOT `.unwrap()` (clippy denies it). No new dependencies. Preserve upstream behavior exactly. Offsets are UTF-8 byte offsets.

## Read (context only)
- `.orchestrate/P1-12/ref/htmlAttributes.ts`, `prefix.ts` (specification, port 1:1)
- `crates/tbd-inline/src/rules.rs` (statics `HR`, `CODE_FENCE`, `HEADER`, `MULTIPLE_MATH`, `Rule::captures(&str) -> Option<Vec<Option<(usize, usize)>>>`), `crates/tbd-inline/src/profiles.rs` (`BlockProfile { prefix_rules: &'static [&'static str], reference_definitions: bool }`, `block_profile`), `crates/tbd-inline/src/features.rs` (`InlineFeatures`), `crates/tbd-inline/src/refs.rs` (`parse_reference_definition`, `ParsedReferenceDefinition`), `crates/tbd-inline/src/markdown_escape.rs` (`decode_character_reference`)

## Edit
- `crates/tbd-inline/src/scan/mod.rs`: add `pub mod html_attributes; pub mod prefix;`
- `crates/tbd-inline/src/scan/html_attributes.rs` (new): `pub const WHITELIST_ATTRIBUTES: &[&str]` (the 26 names), `pub fn get_attributes(html: &str) -> BTreeMap<String, String>` 1:1 (for `<img` start with `title`, `src`, `alt` = empty strings; hand-written scan of the attribute grammar `[ \t\r\n]+NAME(=VALUE)?` with NAME `[A-Za-z_:][A-Za-z0-9_.:-]*` and VALUE `"..."`, `'...'` or unquoted `[^ \t\r\n"'=<>`]+`, case-insensitive name lowercase, first occurrence wins, only whitelisted names, `width`/`height` validated by `validWidthAndHeight`). Value decoding `decodeHTMLAttribute` of the `entities` package: write `decode_html_attribute(value: &str) -> String` that decodes `&#N;`, `&#xH;` and named `&name;` (WITH semicolon) references via `crate::markdown_escape::decode_character_reference`, leaving everything else untouched (document in a comment that legacy semicolon-less named references are not decoded — known deviation). The input is a validated opener starting with `<name`; if it does not, return an empty map (no panic).
- `crates/tbd-inline/src/scan/prefix.rs` (new): `pub enum BeginRuleKind { Header, Hr, CodeFence, MultipleMath }` (with `as_str()` giving `header`, `hr`, `code_fence`, `multiple_math`), `pub enum PrefixMatch { Begin { kind: BeginRuleKind, raw: String, marker: String, content: String, backlash: String }, ReferenceDefinition(ParsedReferenceDefinition) }` and `pub fn match_prefix(source: &str, profile: &BlockProfile, features: &InlineFeatures) -> Option<PrefixMatch>` 1:1 (iterate `profile.prefix_rules`; skip `multiple_math` when `!features.tex_math_dollars`; code_fence uses groups 1/3 for marker and 2/4 for content, others groups 1, 2, 3; `isLengthEven(definition.backlash)` = byte length even). Add `#[derive(Debug, Clone, PartialEq)]` as needed (add `PartialEq` to `ParsedReferenceDefinition` in refs.rs only if required — then edit refs.rs minimally).

## Tests (`#[test]`, same files; names start with `html_attributes_` / `prefix_`)
- html_attributes: `<img src="a.png" alt='x' title=t>` → src/alt/title; unknown attribute ignored; duplicate `class` keeps the first; `width="012"` → `12`; `width="-1"` / `width="1px"` → empty; `<a href="&quot;x&amp;y">` → `"x&y`; uppercase `<TD TITLE="a" width="012">` → `title`, `width` = `12`; `<img>` yields the three empty defaults; no attributes on `<b>` → empty map.
- prefix: with `block_profile(InlineProfile::Paragraph)` and default features: `# heading` → Header (marker `# `), `---` → Hr, "```rust" → CodeFence marker "```" content "rust", `~~~ a` tilde fence, `$$` → MultipleMath, but with `tex_math_dollars: false` `$$` → None; `[foo]: /url "t"` → ReferenceDefinition; same text with `block_profile(InlineProfile::Inline)` → None; a definition whose label ends with an odd number of backslashes → None.

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-inline html_attributes
cargo test -p tbd-inline prefix
cargo run -p xtask -- check-wasm
```
