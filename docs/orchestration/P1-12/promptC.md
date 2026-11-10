# Task P1-12 part C: scanner `link_destination`

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. Header `// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/linkDestination.ts (MIT).` No `unwrap()`/`expect()` (also not in tests: `let Some(x) = .. else { panic!(..) }`, `matches!`). No new dependencies. Preserve upstream behavior exactly (CommonMark link destination / title grammar).

Offsets: UTF-8 BYTE offsets in Rust (the TS uses UTF-16 units); iterate by `char`/`char_indices` where the TS looks at characters; never slice off a char boundary.

## Read (context only)
- `.orchestrate/P1-12/ref/linkDestination.ts` (specification, port 1:1: `ILinkTail`, `isControlOrSpace`, `skipSpaces`, `findAngleDestinationEnd`, `findBareDestinationEnd`, `findTitleEnd`, `parseSrcAndTitle`)
- `.orchestrate/P1-12/ref/linkDestination.spec.ts` (only for ideas of test inputs: it replays CommonMark link examples through the full lexer, which does not exist yet)
- `crates/tbd-inline/src/markdown_escape.rs` (`decode_markdown_string`, `is_punctuation_escape`)

## Edit
- `crates/tbd-inline/src/scan/mod.rs`: add `pub mod link_destination;`
- `crates/tbd-inline/src/scan/link_destination.rs` (new): `pub struct LinkTail { ... }` with exactly the fields of `ILinkTail` (snake_case), `pub fn parse_src_and_title(text: &str) -> Option<LinkTail>` and the private helpers. Use `crate::markdown_escape::{decode_markdown_string, is_punctuation_escape}` where the TS imports them.

## Tests (`#[test]`, names start with `link_destination_`, in the same file; at least 14)
Cover the CommonMark link-destination examples with the expected tails: `/url "title"`, `/url 'title'`, `/url (title)`, `<b)c>` (angle destination), `<foo(and(bar)>` , `/my uri` (not a link → `None`), `</my uri>` (angle destination with space is valid), `(foo(and(bar)))` balanced parentheses, escaped parens `foo\(and\(bar\)`, `` (empty) → empty destination, `<>` empty angle destination, destination followed by a title without space (→ `None`), an unterminated title (→ `None`), tab/newline between destination and title, non-ASCII destination `/ü "tïtle"`. Derive the expected `LinkTail` fields from the TS algorithm by hand.

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-inline link_destination
cargo run -p xtask -- check-wasm
```
