# Task P1-14 part S1: port upstream inline spec tests (reference anchor, bracket extensions, mark, inline diff)

Follow AGENTS.md. Modify ONLY the file under "Edit". Do not discuss. Output the complete file. No `unwrap()` anywhere (clippy denies it also in tests; `expect("..")` is allowed in tests; prefer `let Some(x) = .. else { panic!(..) }`). No new dependencies.

## Read (context only)
- `.orchestrate/P1-14/referenceLinkImageAnchor.spec.ts`, `.orchestrate/P1-14/bracketExtensions.spec.ts`, `.orchestrate/P1-14/markSyntax.spec.ts`, `.orchestrate/P1-14/inlineDiffSyntax.spec.ts` (the TS specs to port)
- Rust API: `crates/tbd-inline/src/lexer.rs` (`tokenize(src, &ParseOptions { profile: InlineProfile, labels: Option<&Labels>, features: InlineFeatures }) -> Vec<Token>`), `crates/tbd-inline/src/features.rs` (`InlineFeatures` fields), `crates/tbd-inline/src/model.rs` (`Token` variants and fields; `token.range()`, `token.raw()`, `token.children()`), `crates/tbd-inline/src/refs.rs` (`Labels = HashMap<String, ReferenceDefinitionData { href, title }>`)

## Edit
- `crates/tbd-inline/tests/spec_ports.rs` (new). Put `use` lines at the top. Helper `fn opts(features: InlineFeatures) -> ParseOptions<'static>` etc.

## Rules for the port
- One `#[test]` per `it(...)` (for `it.each` loop over the cases inside one test), test names `snake_case` of the TS title prefixed by the spec name: `reference_link_image_anchor_*`, `bracket_extensions_*`, `mark_syntax_*`, `inline_diff_syntax_*`.
- Rust field names are snake_case (`is_full_link`, `link_type`, ...). Ranges are UTF-8 BYTE offsets in Rust (all spec inputs that check ranges are ASCII unless noted; for non-ASCII inputs compute the byte offsets, do not copy UTF-16 numbers).
- `InlineFeatures` has NO `cjk_emphasis: false` default: `InlineFeatures::default()` has `cjk_emphasis: true`, `super_sub_script: true`, `tex_math_dollars: true`, others false. The TS `OPTIONS` objects list every option explicitly: build the Rust features with ALL fields spelled out (struct literal with every field) so the defaults do not leak in. `profile: 'inline'` -> `InlineProfile::Inline`; tokenizer default profile is `Paragraph`.
- Replace `generator(tokens)` (source regeneration, not ported) by concatenating the `raw()` of the top-level tokens: `tokens.iter().map(|t| t.raw()).collect::<String>()`.
- SKIP (do not port, leave a `// skipped: needs HTML rendering / clipboard / serialization` comment) every test that needs `renderToStaticHTML`, `getClipBoardHtml`, `getHighlightHtml`, `performance` timing, or `SourceGenerationMode`.
- Compare token types through a helper `fn type_name(t: &Token) -> &'static str` mapping each variant to its serde `type` string (e.g. `Token::Text{..} => "text"`, `Token::InlineMath{..} => "inline_math"`, `Token::ReferenceLink{..} => "reference_link"`, ...; cover all variants of `Token`).
- Do NOT weaken an assertion to make it pass. If a ported test fails you will be shown the output; the Rust lexer is the thing under test.

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-inline --test spec_ports
```
