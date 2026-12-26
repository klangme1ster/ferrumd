# Known issues

- 2026-12-26 | cosmic-text 0.19: the ASCII fast path in `shape.rs` ignores text in default attributes, so punctuation after bold/italic takes the emphasis style | Workaround: `View::buffer` passes default attributes that no real span uses; test `punctuation_after_bold_is_not_bold`.
- 2026-12-26 | fancy-regex: a failing anchored match can cost time proportional to the rest of the text | Workaround: test the first bytes before calling such a rule (`scan/auto_link.rs`).
- 2026-12-26 | tbd-app source mode: cursor and selection assume left-to-right text; in right-to-left lines the caret is misplaced | Workaround: none yet.
- 2026-12-26 | tbd-app split mode: texts over 200 KB are formatted again as a whole 250 ms after the last key, which can stall input for large files (parsing alone is about 24 ms per MB) | Workaround: use source mode; incremental parsing would fix it.
- 2026-12-26 | tbd-app find in the preview: matches are found in the shown text of one paragraph or table cell at a time, only the current one is highlighted and there is no count | Workaround: search in source or split mode.
