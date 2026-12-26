# Known issues

- 2026-12-26 | cosmic-text 0.19: the ASCII fast path in `shape.rs` ignores text in default attributes, so punctuation after bold/italic takes the emphasis style | Workaround: `View::buffer` passes default attributes that no real span uses; test `punctuation_after_bold_is_not_bold`.
- 2026-12-26 | fancy-regex: a failing anchored match can cost time proportional to the rest of the text | Workaround: test the first bytes before calling such a rule (`scan/auto_link.rs`).
- 2026-12-26 | source mode: cursor and selection assume left-to-right text; in right-to-left lines the caret is misplaced | Workaround: none yet.
- 2026-12-26 | split mode: the preview of texts over 2 MB follows 250 ms after the last key | Workaround: none needed.
- 2026-12-26 | find in the preview: matches are found in the shown text of one paragraph or table cell at a time, only the current one is highlighted and there is no count | Workaround: search in source or split mode.
- 2026-12-26 | find in folder: runs on the window thread and stops after 2 s, 5000 files or 1000 hits; files over 4 MB and `target`/`node_modules` are skipped ("+" behind the hit count marks a search that was cut off, but not skipped files) | Workaround: open a smaller folder.
- 2026-12-26 | source colors: line by line; indented code blocks and code spans over several lines are not recognized | Workaround: none needed for editing.
- 2026-12-26 | changes by other programs: the shown file is polled once a second by size and time of change (a rewrite that keeps both is only seen on focus, tab switch or save); a file caught while another program is writing it is loaded half and again a second later; there is no merge of two versions | Workaround: Ctrl+Z restores earlier content.
- 2026-12-26 | file tree: open folders are looked at every 5 s by their time of change, which some network file systems report late | Workaround: F5.
- 2026-12-26 | find in the preview: a search without any match looks through the whole text on the window thread, about 0.7 s for 10 MB | Workaround: search in source mode.
- 2026-12-26 | editing the preview: one list or quote is formatted again as a whole, so typing in a single list of several MB is slow | Workaround: use source mode.
- 2026-12-26 | editing the preview: the language of a code block, the columns and alignment of a table and the target of an image cannot be reached there | Workaround: use source mode.
- 2026-12-26 | Markdown: `-` directly below a text makes it a heading, so Tab on an empty list entry puts a blank line above it, which goes away with the first typed character | Workaround: `Composer::indent` and `close_gap`.
- 2026-12-26 | images: a changed image file is only read again together with the text | Workaround: F5.
- 2026-12-26 | HTML blocks: only a fixed set of simple elements is shown (`html.rs`), a block with any other stays source; `<details>` cannot be closed, tables are as wide as the text, alignment on `<p>` ends with its block as in browsers | Workaround: none needed.
- 2026-12-26 | SVG images: pictures embedded in them are not drawn; the first one with text loads the list of system fonts once more, because resvg needs a newer fontdb than cosmic-text | Workaround: none; look again when cosmic-text updates fontdb.
- 2026-12-26 | SVG images: resvg draws no text at all if neither the wanted font nor its serif family is installed | Workaround: `choose_families` in `images.rs` points the general families to installed fonts.
- 2026-12-26 | macOS: files cannot be opened from the Finder, because winit 0.30 does not pass such requests on; there is no menu bar of the program's own | Workaround: Cmd+O or the command line.
