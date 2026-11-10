# Task P1-13 part G1: consume.rs (first half)
Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. Header of consume.rs: `// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/consume.ts (MIT).` No `unwrap()`/`expect()` anywhere (clippy denies them also in tests; in tests use `let Some(x) = .. else { panic!(..) }` and `assert_eq!`). No new dependencies. Port 1:1, preserve behavior.

Conventions (the TS uses UTF-16 offsets and JS strings; the Rust port uses UTF-8 BYTE offsets):
- `LexState` (see `crates/tbd-inline/src/frame.rs`) holds `src: &str` (remaining input), `pos: usize` (absolute byte offset), `pending`, `pending_start_pos`, `tokens: Vec<Token>`. `state.advance(len)` does `src = src.substring(len); pos += len`. Rust tokens have NO `parent` field: drop `parent` everywhere.
- Regex-based consumers take `m: &Match` (from `crate::scan::match_at::Match`, groups are `Option<(start,end)>` byte offsets into `state.src`; read a group with `m.group(i, state.src) -> Option<&str>`). Group `i` missing/unset (JS `undefined`) -> `""` via `.unwrap_or_default()` for `String` fields and `.map(str::to_string)` for `Option<String>` token fields. Copy `let src = state.src;` first (it is `&'s str`, Copy) so group borrows do not conflict with `state` mutation.
- `Token` variants are in `crates/tbd-inline/src/model.rs`; build them with all fields (use `highlights: None`). `TokenRange { start, end }` is `range: TokenRange { start: state.pos, end: state.pos + len }`.
- Child frames: `(state.parse_frame)(child_src, &ParseFrameOptions { profile: InlineProfile::Inline, pos, top: false, delimiter_spans, allow_autolinks }, &mut *state.context)`; `InlineProfile` is in `crate::profiles`. `child_src` must not borrow from `state` mutably (copy `state.src` slice or `to_string()` first).
- Every consume function in the TS ends with `src = src.substring(len); pos += len` (some write `pos = pos + len`): use `state.advance(len)` where `len` is the byte length of the matched `raw`. `push_pending(state)` is called FIRST in every consumer that calls `pushPending` in the TS, before computing ranges from `state.pos`.
- Tests: `#[cfg(test)] mod tests` in the same file, test names start with `consume_`. Use a dummy `fn dummy_parse_frame<'s, 'c, 'r>(source: &'s str, options: &ParseFrameOptions, _ctx: &'c mut LexContext<'r>) -> Vec<Token>` that returns a single `Token::Text` with `content`/`raw` = source and `range` start = `options.pos`, end = start + source.len(). Build a state with `LexContext::new(source, 0, &labels, &features)` where `labels = Labels::new()` (HashMap) and `features = InlineFeatures::default()`, and `LexState::new(dummy_parse_frame, &mut ctx, source, &ParseFrameOptions { profile: InlineProfile::Inline, pos: 0, top: true, delimiter_spans: None, allow_autolinks: None })`. To get a `Match` for a regex consumer use `crate::scan::match_at::match_at(&*crate::rules::BACKLASH, source, 0)` (statics are `LazyLock<Rule>`; names in `rules.rs`).

## Read (context only)
- `.orchestrate/P1-13/consume.ts` (specification; port the functions listed below only), `crates/tbd-inline/src/frame.rs`, `crates/tbd-inline/src/model.rs`, `crates/tbd-inline/src/scan/match_at.rs`, `crates/tbd-inline/src/scan/prefix.rs` (`PrefixMatch`), `crates/tbd-inline/src/scan/delimiters.rs` (`DelimiterSpan` only)

## Edit
- `crates/tbd-inline/src/lib.rs`: add `pub mod consume;`
- `crates/tbd-inline/src/consume.rs` (new) with these functions, in this order:
  - `pub fn push_pending(state: &mut LexState)`. The trailing-whitespace trimming: `if state.top && state.src.is_empty()` strip trailing ` ` / `\t` bytes from the content (raw keeps everything). Range end is `state.pos`. Afterwards `pending_start_pos = pos`, `pending.clear()`. Token: `Token::Text`.
  - `pub fn consume_prefix(state: &mut LexState, m: &PrefixMatch)`: `PrefixMatch::Begin { kind, raw, marker, content, backlash }` -> `Token::Header` / `Hr` / `CodeFence` / `MultipleMath` according to `BeginRuleKind` (check the variants in prefix.rs); `PrefixMatch::ReferenceDefinition(p)` -> `Token::ReferenceDefinition` with all fields of `p` (field names match). Range `pos..pos+raw.len()`. Does NOT call push_pending.
  - `consume_backslash_math(state, m: &Match)`: token `InlineMath { raw: g0, marker: g1, content: g2, backlash: Some(g3) if the group is set else None }`.
  - `consume_backlash(state, m: &Match)`: see TS (Backlash token, then `pending += g2; pending_start_pos = pos + g1.len()`; advance by `g0.len()`).
  - `consume_delimiter_span(state, span: &DelimiterSpan)`: span offsets are absolute: `length = span.end - span.start`. `raw = &state.src[..length]` (use `get` and bail out with `return` if not a char boundary), `marker`, `inner`, `backlash` = the maximal run of trailing `\` bytes of `inner`, `content` = rest. Token kind: `Del` if raw starts with `~`, else `Strong` when `marker_length == 2`, else `Em`. Children from the child frame with `pos: state.pos + span.marker_length`, `delimiter_spans: state.delimiter_spans.clone()`, `allow_autolinks: Some(state.allow_autolinks)`.
  - `consume_chunk(state, rule: ChunkRule, m: &Match)` (`ChunkRule` is in frame.rs): `Mark` -> `Token::Mark` with children (child frame on group 2 with `pos: state.pos + g1.len()`, `delimiter_spans: None`, `allow_autolinks: Some(state.allow_autolinks)`, `backlash: g3`); otherwise `InlineMathGfm`/`InlineMath` -> `Token::InlineMath`, `InlineDiff` -> `Token::InlineDiff`, `Emoji` -> `Token::Emoji` (fields marker g1, content g2, backlash g3; for InlineMath and Emoji the token field is `Option<String>`: Some only when the group is set; for InlineDiff it is a `String`).
  - `consume_super_sub_script(state, m)`, `consume_footnote(state, m)`.

## Tests (at least one per function, names `consume_push_pending_trims_at_end`, `consume_prefix_header`, `consume_backslash_math`, `consume_backlash`, `consume_delimiter_span_em`, `..._strong`, `..._del`, `consume_chunk_mark`, `consume_chunk_emoji`, `consume_super_sub_script`, `consume_footnote`)
Example: source `**a**`, span `{start:0,end:5,marker_length:2}` -> one `Strong` token with `marker == "**"`, `range == 0..5`, children == the dummy token with content `a` and range start 2; state.pos == 5 and state.src == "". `push_pending` with `top: true`, pending `"a  "`, src empty -> text token `content == "a"`, `raw == "a  "`.

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-inline consume
cargo run -p xtask -- check-wasm
```
