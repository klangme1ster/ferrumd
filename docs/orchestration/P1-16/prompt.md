# Task P1-16: table of contents and GitHub slugs

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. Ported files start with `// Ported from marktext/marktext@a520bef <upstream path> (MIT).` No `unwrap()`/`expect()` in library code; tests use `let Some(x) = .. else { panic!(..) }` / `assert_eq!` (clippy denies `unwrap` everywhere; `expect` is allowed in tests). Byte offsets are irrelevant here.

## Read (context only)
- `.orchestrate/P1-16/getTOC.ts`, `.orchestrate/P1-16/slug.ts` (specification)
- `crates/tbd-model/src/tree.rs` (`Document`: `children(None)` = top-level block ids in order, `get(id) -> Option<&Node>`, `Node.kind: NodeKind`, `Document::from_states`, `BlockId`), `crates/tbd-model/src/state.rs` (`AtxHeadingState { meta: HeadingMeta { level: u64 }, text }`, `SetextHeadingState`, `State`)
- `crates/tbd-inline/src/lexer.rs` (`tokenize`, `ParseOptions { profile, labels: Option<&Labels>, features }`), `crates/tbd-inline/src/projection.rs` (`tokens_to_plain_text(tokens, line_break)`), `crates/tbd-inline/src/profiles.rs` (`InlineProfile::{AtxHeading, SetextHeading}`), `crates/tbd-inline/src/features.rs` (`InlineFeatures`), `crates/tbd-inline/src/refs.rs` (`Labels`, `collect_labels(&[State])`)

## Edit
- `crates/tbd-markdown/Cargo.toml`: under `[dependencies]` add exactly `tbd-inline = { path = "../tbd-inline" }` and `regex = "1"` (both are already used elsewhere in the workspace; nothing else).
- `crates/tbd-markdown/src/lib.rs`: add `pub mod toc;` and `pub use toc::{TocItem, toc};`
- `crates/tbd-markdown/src/util/mod.rs`: add `pub mod slug;`
- `crates/tbd-markdown/src/util/slug.rs` (new, header for `utils/slug.ts`): `pub fn generate_github_slug(text: &str) -> String` — 1:1 with the TS: `trim()`, `toLowerCase()` (`str::to_lowercase`), remove every char NOT matching `[\p{L}\p{M}\p{N}\p{Pc}\s-]` (use a `regex::Regex` in a `std::sync::LazyLock<Option<Regex>>`; if building fails return the lowercased text; no unwrap), where `\s` must be the JavaScript set written explicitly: `\t\n\x0B\x0C\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}` (write the class as `[\p{L}\p{M}\p{N}\p{Pc}\t\n\x0B\x0C\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}-]` with the `-` last, negated for removal); then replace runs of that same JS whitespace set by a single `-`... NO: exactly like the TS, replace each run of whitespace (`\s+`) by one `-`, then each run of `-` by one `-`. Note `trim()` in JS removes the same whitespace set (use `trim_matches` with a closure over that set).
  Also `pub fn unique_slugs(slugs: &[String]) -> Vec<String>`: GitHub-style de-duplication in document order: the first occurrence keeps its slug, later duplicates get `-1`, `-2`, ... (a generated name that collides with an existing slug keeps counting up).
  Tests (names start with `slug_`): `Hello World` -> `hello-world`; `  A  --  B  ` -> `a-b`; CJK `你好 世界` -> `你好-世界`; accents `Café Crème` -> `café-crème`; punctuation `What's new?` -> `whats-new`; underscore kept `snake_case`; emoji removed `Party 🎉 time` -> `party--time` ... WAIT: compute by following the TS exactly: `party  time` after removal of the emoji has TWO spaces which collapse to one `-` => `party-time`; use that expectation. `unique_slugs(["a","a","b","a"]) == ["a","a-1","b","a-2"]`.
- `crates/tbd-markdown/src/toc.rs` (new, header for `state/getTOC.ts`):
  `pub struct TocItem { pub lvl: u64, pub content: String, pub github_slug: String, pub anchor: String, pub block_id: BlockId }` (derive Debug, Clone, PartialEq) — `github_slug` is the plain `generate_github_slug(content)` exactly like upstream; `anchor` is the de-duplicated version (`unique_slugs`) for use as the HTML id.
  `pub fn toc(doc: &Document, features: &InlineFeatures, labels: &Labels) -> Vec<TocItem>`: iterate `doc.children(None)` (top-level blocks only, like `scrollPage.children`), keep `NodeKind::AtxHeading` / `NodeKind::SetextHeading`; text = state's `text`; tokens = `tokenize(text, &ParseOptions { profile: InlineProfile::AtxHeading or SetextHeading, labels: Some(labels), features: features.clone() })`; `content = tokens_to_plain_text(&tokens, " ").trim().to_string()` (default line break is a single space); `lvl = meta.level`.
  Tests (names start with `toc_`): build documents with `Document::from_states(vec![...])` (construct `State::AtxHeading(AtxHeadingState { meta: HeadingMeta { level: 1 }, text: "# Hello *World*".into() })`, etc.; check the exact struct and enum paths in `tbd-model/src/state.rs`): ATX `# Hello *World*` -> content `Hello World`, slug `hello-world`; setext heading (`SetextHeadingState` with `syntax: SyntaxUnderline { underline: "===".into() }`, text `Title`) mixed with ATX; two headings `# Same` twice -> `github_slug` both `same`, `anchor` `same` and `same-1`; CJK `# 你好 世界` -> `你好-世界`; inline code `# Use `cargo test`` -> content `Use cargo test`; a heading nested in a block quote is NOT listed; a paragraph is ignored; heading with trailing `#`s `## Foo ##` -> content `Foo`; heading link `# [a](/u) b` -> `a b`; emoji `# Party 🎉` -> content `Party 🎉`, slug `party`.

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-markdown toc slug
cargo run -p xtask -- check-wasm
cargo run -p xtask -- check-deps
```
