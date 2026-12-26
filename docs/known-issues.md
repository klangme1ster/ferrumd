# Known issues

- 2026-12-26 | cosmic-text 0.19: the ASCII fast path in `shape.rs` ignores text in default attributes, so punctuation after bold/italic takes the emphasis style | Workaround: `View::buffer` passes default attributes that no real span uses; test `punctuation_after_bold_is_not_bold`.
- 2026-12-26 | fancy-regex: a failing anchored match can cost time proportional to the rest of the text | Workaround: test the first bytes before calling such a rule (`scan/auto_link.rs`).
