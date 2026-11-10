# Task P1-12 part A: scanners `match_at`, `source_window`, `code_span`, `atomic_extension`, `precedence`

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. Every ported file starts with `// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/<file>.ts (MIT).` No `unwrap()`/`expect()` (clippy denies them, also in tests: use `let ... else { panic!(..) }` / `assert!(matches!(..))`). No new dependencies. Preserve upstream behavior exactly, including edge cases.

## Offsets
The TypeScript indexes strings by UTF-16 code unit; in Rust all scanner indexes are **UTF-8 byte offsets** into `&str` (AGENTS.md rule; UTF-16 only in the wasm facade). Only index at char boundaries (`str::get`, `char_indices`, `as_bytes()[i]` when testing ASCII bytes like '`' or '\\' is fine because those bytes never occur inside a multi-byte char). `lengthOf(match[0])` becomes `end - start`.

## Read (context only)
- `.orchestrate/P1-12/ref/matchAt.ts`, `sourceWindow.ts`, `codeSpan.ts`, `atomicExtension.ts`, `precedence.ts` (specification, port 1:1), `.orchestrate/P1-12/ref/inlineCode.spec.ts` (test cases)
- `crates/tbd-inline/src/rules.rs` (`Rule` enum with `is_match` / `captures(&str) -> Option<Vec<Option<(usize,usize)>>>`, statics), `crates/tbd-inline/src/features.rs` (`InlineFeatures`, snake_case fields)

## Edit
- `crates/tbd-inline/src/lib.rs`: add `pub mod scan;`
- `crates/tbd-inline/src/scan/mod.rs`: `pub mod atomic_extension; pub mod code_span; pub mod match_at; pub mod precedence; pub mod source_window;`
- `crates/tbd-inline/src/scan/match_at.rs`: `pub struct Match { pub groups: Vec<Option<(usize, usize)>> }` (absolute byte spans in `src`; group 0 = whole match) with helpers `start()`, `end()`, `len()`, `group(i) -> Option<&str>`-style accessor taking `src`, and `pub fn match_at(rule: &Rule, src: &str, index: usize) -> Option<Match>`: upstream's sticky match at `index`. All rules are `^`-anchored, so match against `&src[index..]` (return None if `index` is not a char boundary) and shift all spans by `index`. Note: lookbehind/`^`-inside-lookahead semantics see only the slice — document it.
- `crates/tbd-inline/src/scan/source_window.rs`: `SourceWindow<'a> { pub source: &'a str, pub offset: usize }` with `end()`, `local(block_offset)`, `absolute(local_offset)` (usize arithmetic; `local` returns `Option<usize>` via `checked_sub`).
- `crates/tbd-inline/src/scan/code_span.rs`: `CodeSpanMatch { pub end: usize, pub marker_length: usize, pub closed: bool }`, trait `CodeSpanReader { fn read(&self, index: usize) -> Option<CodeSpanMatch>; }`, `CodeSpanScanner` (same algorithm: pre-indexed backtick runs, `read`, `view(start,end)` returning a struct that implements `CodeSpanReader`, and everything else in `codeSpan.ts`; `_closerAfter` etc). Use `HashMap`/`BTreeMap`; scanner owns or borrows the source (`&'a str`).
- `crates/tbd-inline/src/scan/atomic_extension.rs`: `AtomicRule` enum (the names in the TS union: the four backslash-math rules, `InlineMathGfm`, `InlineMath`, `InlineDiff`, `FootnoteIdentifier`, `Superscript`, `Subscript`), `enabled(...)`, `match_extension(rule, source, index, features: &InlineFeatures, offset) -> Option<Match>` and `atomic_extension_length(..)` as in the TS (map each AtomicRule to the `Rule` static(s); `inline_diff` has four rules, try them in order). `isLengthEven(match[3])` = the group 3 length (bytes) is even (`None` group counts as empty).
- `crates/tbd-inline/src/scan/precedence.rs`: `lower_priority(src: &str, offset: usize, rules: &[(&'static str, &'static Rule)], start: usize, code_spans: Option<&dyn CodeSpanReader>) -> bool` (1:1). `Object.values(rules)` order matters: add to `rules.rs` a `pub fn inline_rules() -> Vec<(&'static str, &'static Rule)>` returning the upstream `inlineRules` order: `tail_header, html_escape, soft_line_break, hard_line_break, backlash, emoji, auto_link, auto_link_extension, inline_math, inline_math_gfm, inline_math_single_backslash, display_math_single_backslash, inline_math_double_backslash, display_math_double_backslash, superscript, subscript, mark, footnote_identifier` and the four `inline_diff` rules (name `inline_diff`) after `mark` in the position the TS object lists them (check `inlineExtensionRules` order: superscript, subscript, mark, inline_diff, footnote_identifier). `html_tag` is not available yet (raw HTML scanner comes later): leave a `// TODO(P1-12 part C): html_tag` comment where it belongs.
- `crates/tbd-inline/src/rules.rs`: only the `inline_rules()` addition (do not change existing statics/tests).

## Tests (each `#[test]`, inside `#[cfg(test)] mod tests` of the same file)
- `code_span` tests: port the commonmark cases from `inlineCode.spec.ts`'s first table ("live code spans") that concern the scanner: for source `` `` foo ` bar `` `` the scanner at index 0 reports `closed` and `end == source.len()`, `` ``` ``foo`` `` ``(\`\`\`foo\`\`) is NOT closed at 0, `` `foo``bar`` `` etc. — derive expected `(end, marker_length, closed)` from the TS algorithm by hand for at least 8 inputs including a non-ASCII one (`"`é`"`).
- `match_at`: matches in the middle of a string, returns shifted spans, `None` for a non-char-boundary index.
- `atomic_extension`: `$a$` with default features matches `InlineMath`; with `tex_math_dollars: false` it does not; `^a^` superscript only with `super_sub_script`.
- `precedence`: at least 3 cases, e.g. an unclosed `` ` `` before `offset` does not lower priority; a code span extending past `offset` returns false.
- `source_window`: local/absolute round trip.

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-inline scan
cargo run -p xtask -- check-wasm
```
