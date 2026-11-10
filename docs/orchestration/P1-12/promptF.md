# Task P1-12 part F: scanner `delimiters` (+ helpers of utils/delimiters.ts)

Follow AGENTS.md. Modify ONLY the files under "Edit". Do not discuss. Output complete files. Headers `// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/delimiters.ts (MIT).` and `// Ported from marktext/marktext@a520bef packages/muya/src/utils/delimiters.ts (MIT).`. No `unwrap()`/`expect()` anywhere (clippy denies them also in tests; in tests use `let Some(x) = .. else { panic!(..) }` and `assert_eq!`). No new dependencies (`regex` is available). Port 1:1, preserve behavior. All offsets are UTF-8 BYTE offsets (TS: UTF-16). Only slice at char boundaries; use `str::get(..)` / `char_indices` / `chars().next_back()`.

## Read (context only)
- `.orchestrate/P1-12/ref/delimiters.ts` (scanner, spec), `.orchestrate/P1-12/ref/utils_delimiters.ts` (helpers, spec)
- Rust APIs to call: `crates/tbd-inline/src/scan/brackets.rs` (`BracketScanner::new/with_defaults/read(index,end)`; `read` returns `Option<&BracketMatch>` with `.raw: String`), `scan/atomic_extension.rs` (`atomic_extension_length(source, index, &InlineFeatures, offset) -> usize`), `scan/auto_link.rs` (`match_extended_auto_link(&Rule, src, index, top) -> Option<Match>`), `scan/code_span.rs` (`CodeSpanReader` trait with `read(&self, index) -> Option<CodeSpanMatch{end,..}>`, `CodeSpanScanner::new(&str)`), `scan/match_at.rs` (`match_at(&Rule, src, index) -> Option<Match>`; `Match::len() -> Option<usize>`), `rules.rs` (statics `BACKSLASH`, `AUTO_LINK`, `RAW_HTML_TOKEN` (= TS `html_tag`), `AUTO_LINK_EXTENSION`; these are `LazyLock<Rule>`, pass `&*NAME`), `features.rs` (`InlineFeatures { cjk_emphasis, super_sub_script, .. }`), `refs.rs` (`Labels`)

## Edit
- `crates/tbd-inline/src/scan/mod.rs`: add `pub mod delimiters;`
- `crates/tbd-inline/src/scan/delimiters.rs` (new). Put BOTH the helpers of `utils/delimiters.ts` and `scanDelimiterSpans` in this one file.

### Helpers (from utils/delimiters.ts)
- `pub struct DelimiterSpan { pub start: usize, pub end: usize, pub marker_length: usize }` (derive Debug, Clone, Copy, PartialEq, Eq).
- `pub struct DelimiterRun { pub ch: char, pub length: usize, pub left: usize, pub right: usize, pub can_open: bool, pub can_close: bool }` (derive Debug, Clone). `length` is the ORIGINAL length (rule of three), `[left, right)` the remaining bytes.
- Character classes with `regex::Regex` in private `LazyLock<regex::Regex>` statics, built with `match regex::Regex::new(..) { Ok(r) => r, Err(e) => panic!(..) }` (no unwrap/expect): `UNICODE_PUNCTUATION = [\p{P}\p{S}]`, `UNICODE_WHITESPACE = [\p{Zs}\t\n\f\r]`, `CJK_CHARACTER = [\u{3040}-\u{30FF}\u{3400}-\u{4DBF}\u{4E00}-\u{9FFF}\u{F900}-\u{FAFF}\u{AC00}-\u{D7AF}\u{FF66}-\u{FF9D}\u{20000}-\u{2FFFF}]` (regex crate syntax: `\x{3040}` style escapes; test them on single chars via `is_match(&c.to_string())`; write small private fns `is_punct(c: char)`, `is_ws(c)`, `is_cjk(c)`).
- `pub fn delimiter_flanking(ch: char, before: char, after: char, cjk_emphasis: bool) -> (bool, bool)` returning `(can_open, can_close)`; same logic as TS `delimiterFlanking` (before/after are single chars).
- `pub fn code_point_before(s: &str, i: usize) -> Option<char>` (char that ends at byte `i`; None for `i == 0`), `pub fn code_point_char_at(s: &str, i: usize) -> Option<char>` (char starting at byte `i`; None past the end).
- `pub fn is_cjk_label_closer(src: &str, start: usize, end: usize) -> bool`: `src` byte at `start` is `*`, `end - start == 2`, the char before `start` is `：` (U+FF1A), the char before THAT is CJK, and `code_point_char_at(src, end)` is an ASCII letter or digit.
- `pub fn pair_delimiters(runs: &mut [DelimiterRun], offset: usize) -> HashMap<usize, DelimiterSpan>`: 1:1 port of TS `pairDelimiters` incl. private `remaining_length`, `violates_rule_of_three`, `can_pair`. Borrow hint: `openers` is a `Vec<usize>` of indices into `runs`; the opener index never equals the closer index `i`, so copy the needed fields into locals (`let oi = openers[top];`) and then mutate `runs[oi]` and `runs[i]` one after the other. `openers.length = top + 1` is `openers.truncate(top + 1)`. `canPair(runs[openers[top]], closer)` takes two shared references: pass `&runs[oi]` and `&runs[i]`. Loop exactly like TS (`while closer.can_close && remaining(closer) > 0 { ... if top < 0 break ... }`; use `isize`/checked loops for `top`).

### Scanner (from parser/delimiters.ts)
- private `struct ScanContext<'a> { code_spans: Option<&'a dyn CodeSpanReader>, brackets: &'a BracketScanner, offset: usize, features: &'a InlineFeatures, allow_autolinks: bool, scan_autolinks: bool }`.
- private `char_before(src, i) -> char` (`code_point_before(..).unwrap_or('\n')`), `char_after(src, i) -> char` (`.unwrap_or('\n')`), `auto_link_length`, `protected_length` (all cases of the TS switch: `\\` -> `match_at(&BACKSLASH, ..)` length; `` ` `` -> code span end minus index (0 if there is no reader or no match); `<` -> `AUTO_LINK` else `RAW_HTML_TOKEN`; `!` and `[` -> `brackets.read(index + offset, offset + src.len())` -> `raw.len()` else 0; default -> `auto_link_length` using `AUTO_LINK_EXTENSION`, only when `scan_autolinks` and the byte at `index` is ASCII alphanumeric), `collect_runs(src, &ScanContext) -> Vec<DelimiterRun>` exactly as TS (including: atomic extension skip first; runs of `*`, `_`, `~`; `~` with length > 2 or (length == 1 and `super_sub_script`) are skipped; `can_close |= cjk_emphasis && is_cjk_label_closer(src, i, i + length)`). `*`, `_`, `~` are single-byte so `length` counts bytes. WARNING: the TS `for`/`while` index must advance on every path (no `continue` without advancing `i`).
- `pub fn scan_delimiter_spans_with(src: &str, offset: usize, features: &InlineFeatures, allow_autolinks: bool, code_spans: Option<&dyn CodeSpanReader>, brackets: &BracketScanner) -> HashMap<usize, DelimiterSpan>` (core: `scan_autolinks = allow_autolinks && (src contains "www." || "http" || "ftp://" || "@")`).
- `pub fn scan_delimiter_spans(src: &str, offset: usize, labels: &Labels, features: &InlineFeatures, allow_autolinks: bool) -> HashMap<usize, DelimiterSpan>`: builds the `CodeSpanScanner` if `src` contains a backtick, builds `BracketScanner::new(src, labels, <reader>, features, offset)` (when there is no code span scanner, use an empty `CodeSpanScanner::new("")`-style reader or `CodeSpanScanner::new(src)`; behaviour is identical), then calls the `_with` version.

## Tests (same file, names start with `delimiters_`, at least 12; use `InlineFeatures { cjk_emphasis: true, super_sub_script: false, ..InlineFeatures::default() }` and `Labels::default()` or whatever empty constructor exists in `refs.rs`)
- `*a*` -> span at start 0 (offset 0): `{start:0, end:2, marker_length:1}`; `**a**` -> `{0, 3, 2}`; `***a***`: two spans (one with marker 2, one with marker 1); `_a_`; `snake_case_word` -> no spans; `a*b*c` -> span; `* a *` -> none (whitespace flanking); `~~a~~` -> marker 2; `~a~` with `super_sub_script: false` -> span marker 1, with `true` -> none; `~~~a~~~` -> none.
- rule of three: `*foo**bar*` -> check the exact result against the TS algorithm by reasoning (opener len 1, closer len 2, sum 3 -> violates -> no pair for `**`).
- protected regions: `` `*a*` `` -> none; `[*a*](/u)` -> spans are NOT created for emphasis inside the link? (NO: the TS skips the whole bracket match via `protected_length`, so the result is empty) ; `<a href="*">*b*` -> only `*b*`; `\*a\*` -> none.
- offset: `scan_delimiter_spans("*a*", 10, ..)` -> key 10, `start 10`, `end 12`.
- non-ASCII: `*é😀*` -> span `{0, 1+2+4+... }` (compute the byte positions: opener at 0, closer at 1+2+4 = 7 so `end == 7`... verify by reading the algorithm: `start = offset + opener.right`, `end = offset + closer.left`).
- helpers: `delimiter_flanking('*', ' ', 'a', true) == (true, false)`; `code_point_before("a😀", 5) == Some('😀')`; `code_point_char_at("a", 1) == None`; `is_cjk_label_closer("中：*a"...` is false (needs `**`), `"中：**a"` with start 4, end 6 -> true (compute bytes: `中` 3, `：` 3, so `**` starts at 6; adapt).
Always compute byte offsets carefully; expected values must follow the TS algorithm.

## Verification
```
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p tbd-inline delimiters
cargo run -p xtask -- check-wasm
```
