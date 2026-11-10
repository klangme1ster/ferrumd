# Task P1-12 part B: scanners `raw_html` and `auto_link`

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. Ported-file headers `// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/<file>.ts (MIT).` No `unwrap()`/`expect()` (also not in tests). No new dependencies. Preserve upstream behavior exactly.

Offsets: scanner indexes are UTF-8 BYTE offsets (see existing `scan/code_span.rs`, `scan/match_at.rs`); only slice at char boundaries.

## Read (context only)
- `.orchestrate/P1-12/ref/rawHtml.ts`, `autoLink.ts` (specification, port 1:1), `.orchestrate/P1-12/ref/rawHtmlGrammar.spec.ts`, `autoLinkTrailingPunct.spec.ts` (test cases)
- `crates/tbd-inline/src/scan/match_at.rs` (`Match`, `match_at(rule, src, index)`), `crates/tbd-inline/src/rules.rs` (`Rule`, statics, `define_*_rule!` macros, `inline_rules()`)

## Edit
- `crates/tbd-inline/src/rules.rs`: add `pub static RAW_HTML_TOKEN: LazyLock<Rule>` = `rawHtmlToken` from `rawHtml.ts` (build the pattern string with `format!` from the same pieces: htmlSpace, htmlTagName, htmlAttributeName, htmlAttributeValue, htmlAttribute, the six alternatives; JS `\w`→`[A-Za-z0-9_]`, `\d`→`[0-9]`; it contains the lookahead `(?=[ \t\r\n])` so it is a `Rule::Fancy`; a `LazyLock` initializer cannot use a `define_*` macro with `format!` pattern if the macro takes a literal — write it out manually, panic with `invalid inline rule RAW_HTML_TOKEN` like the others). In `inline_rules()` replace the `// TODO(P1-12 part C): html_tag` comment by the entry `("html_tag", &RAW_HTML_TOKEN)` in the upstream position (first entry of `commonMarkRules`, i.e. right after `tail_header`). Add a rules test `rules_raw_html_token_match` / `rules_raw_html_token_non_match` (match: `<a>`, `</a>`, `<!-- c -->`, `<br/>`, `<a href="x">`; non-match: `< a>`, `<a h*#ref="hi">`, `<bar/ >`, `<a\n\nhref="x">`). Do not change anything else in rules.rs.
- `crates/tbd-inline/src/scan/mod.rs`: add `pub mod auto_link; pub mod raw_html;`
- `crates/tbd-inline/src/scan/raw_html.rs` (new): `pub const VOID_HTML_TAGS: &[&str] = &["area","base","basefont","bgsound","br","col","command","embed","frame","hr","image","img","input","isindex","keygen","link","menuitem","meta","nextid","param","source","track","wbr"];` (upstream: the `html-tags` package list; note in a comment that this list was written from memory and must be checked against the package), `HtmlKind` enum (`Tag, ClosingTag, Comment, ProcessingInstruction, Declaration, Cdata` with `as_str()` giving the TS strings `tag`, `closing-tag`, `comment`, `processing-instruction`, `declaration`, `cdata`), `HtmlMatch { pub raw: String, pub tag: String, pub kind: HtmlKind, pub open_tag: String, pub close_tag: Option<String>, pub content: Option<String> }`, `HtmlClose { start, end }`, `pub fn tag_name(raw: &str) -> Option<String>` (= `/^<\/?([A-Z][A-Z\d-]*)/i` lowercased; hand-written, ASCII), and `HtmlTagScanner<'a>` with the constructor taking `source: &'a str` and `protected_end: Box<dyn Fn(usize) -> usize + 'a>`, `read(&mut self, index: usize, end: usize) -> Option<HtmlMatch>` and the private `index_closers` — 1:1 port including the `closers` / `indexed_openers` caches (use `HashMap`/`HashSet`; `openers: HashMap<String, Vec<usize>>`). Declarations/comments return `tag: "<!---->"`.
- `crates/tbd-inline/src/scan/auto_link.rs` (new): `AUTO_LINK_BOUNDARY` check (`* _~(`), `pub fn trim_auto_link_extent(raw: &str) -> String` (1:1, the loop with trailing `?!.,:*_~`, excess closing parens, `&entity;`), and `pub fn match_extended_auto_link(rule: &Rule, src: &str, index: usize, top: bool) -> Option<Match>` — the TS mutates `to[0]`, `to[1]`, `to[2]` to the trimmed string: return a `Match` whose group 0 span (and groups 1/2 when they were set) is shortened to `index + trimmed.len()`. `to[3]`: the email alternative (group 3) — returned unchanged when set. Note the extension rule in `rules.rs` has 3 capture groups: www (1), url (2), email (3).

## Tests (`#[test]`, in the same files)
- `raw_html`: from `rawHtmlGrammar.spec.ts`: every "invalid syntax" input yields `read(0, len) == None`; the six kinds (`</a>` closing-tag, `<!-->`, `<!--->` comment, `<?php echo $a; ?>` processing-instruction, `<!ELEMENT br EMPTY>` declaration, `<![CDATA[>&<]]>` cdata) with `raw == source`; a paired tag `<b>x</b>` returns `close_tag == Some("</b>")` and `content == Some("x")`; a void tag `<br>` has no closer; `tag_name`.
- `auto_link`: every case from `autoLinkTrailingPunct.spec.ts` that can be expressed as `trim_auto_link_extent(input) == expected` (read the spec; at least 8 cases), plus `match_extended_auto_link` boundary rule (`a www.example.com` index 2 matches; `awww.example.com` index 1 does not).

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-inline scan
cargo test -p tbd-inline rules
cargo run -p xtask -- check-wasm
```
