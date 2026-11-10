# Task P1-11 part B: `features.rs`, `profiles.rs`, `rules.rs`

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. Each new file starts with `// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/<file>.ts (MIT).` (rules.rs also: `utils/markdownEscape.ts`). No `unwrap()`/`expect()` in library code except inside the `LazyLock` initializers of the static rules, where a pattern that fails to compile is a programmer error: there use `match ... { Ok(r) => r, Err(e) => panic!("invalid inline rule {name}: {e}") }` (do not use unwrap/expect). `Cargo.toml` already has `regex = "1"` and `fancy-regex = "0.20"` — do not change it.

## Read (context only)
- `.orchestrate/P1-11/ref/inline_parser_types.ts` (`IInlineFeatures`), `inline_parser_features.ts`, `inline_parser_profiles.ts`, `inline_parser_rules.ts`, `utils_markdownEscape.ts`

## Edit
- `crates/tbd-inline/src/lib.rs`: add `pub mod features; pub mod profiles; pub mod rules;` (keep the existing lines).
- `crates/tbd-inline/src/features.rs` (new): `#[derive(Debug, Clone, PartialEq, Eq)] pub struct InlineFeatures { pub cjk_emphasis: bool, pub super_sub_script: bool, pub footnote: bool, pub tex_math_dollars: bool, pub tex_math_gfm: bool, pub tex_math_single_backslash: bool, pub tex_math_double_backslash: bool, pub highlight_syntax: bool, pub inline_diff: bool }` with `impl Default` = upstream defaults (cjk_emphasis, super_sub_script, tex_math_dollars true; the rest false), and `#[derive(Default)] pub struct InlineFeaturesOverride` with an `Option<bool>` per field plus `pub fn resolve_inline_features(o: &InlineFeaturesOverride) -> InlineFeatures` (= `resolveInlineFeatures`). Tests (`#[test]`, names start with `features_`): defaults; overriding one field.
- `crates/tbd-inline/src/profiles.rs` (new): `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum InlineProfile { Paragraph, AtxHeading, SetextHeading, TableCell, ThematicBreak, Inline }` with `pub fn as_str(&self) -> &'static str` (the TS strings `paragraph`, `atx-heading`, ...), `pub struct BlockProfile { pub prefix_rules: &'static [&'static str], pub reference_definitions: bool }`, `pub fn block_profile(p: InlineProfile) -> BlockProfile` (the `BLOCK_PROFILES` table), `pub fn profile_for_block(block_name: &str) -> InlineProfile` (the switch). Tests (`profiles_` prefix): every mapping of `profileForBlock`, the prefix rule lists, reference_definitions flags.
- `crates/tbd-inline/src/rules.rs` (new):
  - constants `ASCII_PUNCTUATION: &str` (the regex source `[!"#$%&'()*+,\-./:;<=>?@[\\\]^_`{|}~]` — mind Rust string/regex escaping, a raw string `r#"..."#` is easiest) and `CHARACTER_REFERENCE: &str`.
  - `pub enum Rule { Plain(regex::Regex), Fancy(fancy_regex::Regex) }` with `pub fn is_match(&self, s: &str) -> bool` and `pub fn captures(&self, s: &str) -> Option<Vec<Option<(usize, usize)>>>` (byte spans of the groups, group 0 first; for `Fancy`, a runtime regex error counts as no match).
  - one `pub static NAME: LazyLock<Rule>` per rule below, in upper snake case. Use `regex::Regex` (`Rule::Plain`) when the JS pattern has no lookaround and no backreference, otherwise `fancy_regex::Regex` (`Rule::Fancy`). Translate the patterns from `inline_parser_rules.ts` exactly. All of them are `^`-anchored, so the JS sticky behaviour is the same as matching on a slice. JS differences to apply: `\d` → `[0-9]`, `\w` → `[A-Za-z0-9_]` (JS is ASCII-only, Rust is Unicode), flag `i` → `(?i)`, `\s`/`\S` fine; `.` excludes only `\n` in Rust but also `\r`, U+2028, U+2029 in JS: write `[^\n\r\u{2028}\u{2029}]` where the JS pattern uses `.`; `\9`, `\1` backreferences need fancy_regex; lookbehind `(?<=\\)` fancy_regex. Document each deviation in a comment.
  - Rules: begin rules `HR`, `CODE_FENCE`, `HEADER`, `REFERENCE_DEFINITION`, `MULTIPLE_MATH`; end rule `TAIL_HEADER`; commonmark `HTML_ESCAPE` (= `^` + CHARACTER_REFERENCE, case-insensitive), `SOFT_LINE_BREAK`, `HARD_LINE_BREAK`, `BACKLASH` (built from ASCII_PUNCTUATION); gfm `EMOJI`, `AUTO_LINK`, `AUTO_LINK_EXTENSION`; extensions `INLINE_MATH`, `INLINE_MATH_GFM`, `INLINE_MATH_SINGLE_BACKSLASH`, `DISPLAY_MATH_SINGLE_BACKSLASH`, `INLINE_MATH_DOUBLE_BACKSLASH`, `DISPLAY_MATH_DOUBLE_BACKSLASH`, `SUPERSCRIPT`, `SUBSCRIPT`, `MARK`, `FOOTNOTE_IDENTIFIER`, and `INLINE_DIFF: LazyLock<[Rule; 4]>` (the four patterns in order). SKIP `html_tag` (it comes from `rawHtml.ts`, a later task).
  - `pub const BACKSLASH_MATH_RULES: [(&str, &str); 4]` as in the TS.
  - Tests (`#[test]`, names start with `rules_`): for EVERY rule at least 2 matching and 2 non-matching inputs (derive them from the comments and patterns, e.g. `hr`: `***`, `---`, `___` match, `**`, `* * *` do not; `header`: `# a`, `   ### x` match, `####### x`, `    # x` do not; `inline_math`: `$a$`, `$$a$ b$$` match, `$ a$`, `$a $`, `from $13B to $24B.` do not; `superscript`: `^a^` matches, `^a b^` does not; `hard_line_break`: `  \n`, `\\\n`; etc.). Also a test that all statics can be forced (`LazyLock::force`) without panic.

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-inline features_
cargo test -p tbd-inline profiles_
cargo test -p tbd-inline rules
cargo run -p xtask -- check-wasm
cargo run -p xtask -- check-deps
cargo deny check
```
