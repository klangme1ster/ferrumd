# Upstream issue survey (Task P0-10)

Survey of <https://github.com/marktext/marktext/issues> (open and closed) on 2026-11-08, repository state:
223 open and 3 631 closed issues (pull requests excluded). Pinned code: `a520bef`.

## Method and limits

- Counts come from the GitHub issue search API (`repo:marktext/marktext is:issue`), per category with a fixed keyword set.
- **Broad** = keywords in title or body, **Title** = keywords in title only. Both are keyword matches, not hand-labelled
  classifications: they over-count (e.g. "scaling" or "caret" match unrelated issues) and under-count (reports without those words).
  Read them as orders of magnitude, not as exact figures.
- The representative issues below were chosen from the top results by comment count and recency and each was opened and read
  (title plus the start of the description). Root-cause classes are my reading of the report and, where named, of the upstream code;
  they are **not verified by reproduction**.
- "Closed" in this tracker often means fixed, but also "stale" or "answered"; closed state is not proof that the problem is gone.
- Keyword sets (all `in:title,body`, "Title" uses `in:title`):
  - IME: `IME OR composition OR "input method" OR pinyin OR fcitx OR ibus`
  - Cursor/selection: `"cursor jump" OR "cursor jumps" OR "cursor moves" OR "cursor position" OR "selection lost" OR "caret"`
  - Performance: `"large file" OR "big file" OR freeze OR freezes OR "very slow" OR lag`
  - Memory: `"memory leak" OR "high memory" OR "memory usage" OR "out of memory"`
  - File watching/saving: `"file watcher" OR "auto save" OR autosave OR "external change" OR "file changed" OR "file conflict"`
  - Data loss: `"data loss" OR "lost my" OR "content lost" OR "lose my" OR "file is empty" OR overwritten`
  - Linux/HiDPI: `Wayland OR HiDPI OR "high dpi" OR "blurry" OR "scaling" OR "fractional"`
  - Rendering: `mermaid OR katex OR mathjax OR flowchart OR plantuml`

## Summary

| Category | Broad open / closed | Title open / closed | Root-cause class (dominant) | Already countered by RFC? |
|---|---|---|---|---|
| IME / composition | 2 / 19 | 0 / 5 | event ordering, DOM sync | yes (ADR-005, S2) |
| Cursor / selection jumps | 4 / 120 | 1 / 28 | DOM sync | yes (ADR-005) |
| Large files, performance | 4 / 54 | 3 / 21 | DOM sync, full-document work | yes (virtualization) |
| Memory growth | 1 / 6 | 0 / 4 | long-lived state (undo history, document state) | partly (virtualization, soak test) |
| File watching / saving | 7 / 68 | 2 / 19 | event ordering, cloud-sync rewrites | partly (ADR-009) |
| Data loss | 3 / 31 | 0 / 3 | silent rewrite on open, save path, undo | partly (P1 data safety, ADR-009) |
| Linux Wayland / HiDPI | 4 / 13 | 1 / 5 | Electron | partly (S1, Tauri/WebKitGTK) |
| Math / diagram rendering | 4 / 85 | 2 / 46 | dependency (Mermaid, KaTeX) | partly (ADR-006, SVG cache) |

## IME / composition

Class: event ordering between the editor's own key handlers and the browser's composition events; contentEditable DOM sync.

- [#114](https://github.com/marktext/marktext/issues/114) (closed, 2018): headings starting with `###` cannot be typed with fcitx on Linux.
- [#4851](https://github.com/marktext/marktext/issues/4851) (closed, 2026): Japanese IME input breaks after the first character when typing right after a code fence.
- [#4956](https://github.com/marktext/marktext/issues/4956) (closed, 2026): Backspace/Delete during composition triggers the editor's own `backspaceHandler`/`deleteHandler`, so the cursor dislocates.
- [#5279](https://github.com/marktext/marktext/issues/5279) (closed, 2026): a Shift+Enter soft line break is lost when the following text is committed through a CJK IME.
- Open: none found whose subject is composition itself. The 2026 reports show the problem class is still producing new bugs.

RFC: ADR-005 (hidden input element, composition as model state) and the IME matrix in S2 cover this class. See the proposed row on composition-sensitive key handling.

## Cursor / selection jumps

Class: DOM selection restore after re-render (DOM sync).

- [#2013](https://github.com/marktext/marktext/issues/2013) (closed): cursor jumps to an unrelated place.
- [#2306](https://github.com/marktext/marktext/issues/2306) (closed): random cursor jumping inside a code block.
- [#3473](https://github.com/marktext/marktext/issues/3473) (closed): cursor jumps to the end of the file without any user action.
- [#5043](https://github.com/marktext/marktext/issues/5043) (tracking issue, closed, 2026): silent auto-formatting on open causes a false unsaved state and cursor jumping.
- [#1648](https://github.com/marktext/marktext/issues/1648) (closed): high CPU and lag during cursor positioning.

RFC: ADR-005 (the model is the only truth, DOM is read-only).

## Large files, performance

Class: whole-document render and whole-tree state operations.

- [#165](https://github.com/marktext/marktext/issues/165) (closed, 2018): the app gets stuck on a large Markdown file.
- [#3640](https://github.com/marktext/marktext/issues/3640) (open, 2023): lag during inline formatting in large files.
- [#4887](https://github.com/marktext/marktext/issues/4887) (closed, 2026): app freezes when opening a file of about 300 000 words.
- [#5115](https://github.com/marktext/marktext/issues/5115) (closed, 2026): opening large documents is very slow in v0.20.0-rc.1 on Linux.
- [#5860](https://github.com/marktext/marktext/issues/5860) (closed, 2026): freezes of several seconds with a 260 kB file.

RFC: virtualization, per-block tokenization, O(edited block) work (table row "Large-file freezes").

## Memory growth

Class: long-lived renderer state, mainly the undo history and the document state.

- [#256](https://github.com/marktext/marktext/issues/256) (closed, 2018): memory keeps growing during use (macOS report).
- [#1777](https://github.com/marktext/marktext/issues/1777) (closed): memory leak in the history/file-state stack.
- [#2978](https://github.com/marktext/marktext/issues/2978) (closed): memory of a large file is not released after closing it.
- [#1035](https://github.com/marktext/marktext/issues/1035) (open, 2019): the tree view reads all Markdown/text files of the root directory into memory, which makes memory high when a large folder (e.g. the home directory) is opened.

RFC: virtualization, LRU render cache and an 8 h soak test (P9). Not covered explicitly: releasing document state when a tab closes.

## File watching / saving

Class: event ordering between save, watcher and external sync clients.

- [#1261](https://github.com/marktext/marktext/issues/1261) (closed, 2019) and [#2592](https://github.com/marktext/marktext/issues/2592) (closed): "File changed on Disk" prompt after every save inside a OneDrive folder.
- [#2168](https://github.com/marktext/marktext/issues/2168) (closed): external changes should also be detected when the file has unsaved edits in the editor.
- [#5902](https://github.com/marktext/marktext/issues/5902) (open, 2026): in OneDrive folders, accepting the spurious reload prompt discards text typed after auto-save.
- [#5433](https://github.com/marktext/marktext/issues/5433) (closed, 2026): pasting into a code block does not trigger auto-save.

RFC: ADR-009 (self-write suppression by `(path, content_hash, generation)`, dirty buffer leads to a conflict dialog) covers most of this. #5902 shows a gap, see the proposed rows.

## Data loss

Class: silent rewrite on open, save path failures, undo.

- [#2318](https://github.com/marktext/marktext/issues/2318) (closed, 2020): file content lost when saving to a disk with no free space.
- [#3803](https://github.com/marktext/marktext/issues/3803) (closed, 2024) and [#3828](https://github.com/marktext/marktext/issues/3828) (closed): users report lost content despite saving; the reports do not give a reproducible cause.
- [#5596](https://github.com/marktext/marktext/issues/5596) (closed, 2026): unsaved changes are discarded without a warning when the document is closed.
- [#4327](https://github.com/marktext/marktext/issues/4327) (closed, 2026): Ctrl+Z with nothing to undo clears the whole document.
- Related: [#2189](https://github.com/marktext/marktext/issues/2189) (open, 48 comments): the document is modified just by opening it (Markdown normalization), see also [#2148](https://github.com/marktext/marktext/issues/2148) and [#5043](https://github.com/marktext/marktext/issues/5043).

RFC: priority P1 "data safety" (unedited documents round-trip byte-identically) and ADR-009 (atomic replace). Not stated explicitly: closing a dirty document, and undo underflow.

## Linux Wayland / HiDPI

Class: Electron and its Chromium build (scaling, GPU, window decoration).

- [#430](https://github.com/marktext/marktext/issues/430) (closed, 2018): blurry font rendering without sub-pixel anti-aliasing.
- [#1058](https://github.com/marktext/marktext/issues/1058) (closed, 2019): on a scaled high-DPI screen the top-level heading is far too large (Flatpak); the font-size preference only changes body text.
- [#1359](https://github.com/marktext/marktext/issues/1359) (closed): drop shadow flickers on Wayland; the report points to an Electron bug.
- [#3094](https://github.com/marktext/marktext/issues/3094) (open, 2022): HiDPI scaling on Wayland is blurry because of automatic scaling.

RFC: S1 (Tauri baseline on Linux/NVIDIA). The RFC changes the engine to WebKitGTK; Wayland/HiDPI behaviour of that engine is not yet measured.

## Math / diagram rendering

Class: third-party renderers (Mermaid, KaTeX/MathJax, PlantUML) and their version drift.

- [#2177](https://github.com/marktext/marktext/issues/2177) (closed): how to render Mermaid at all.
- [#2606](https://github.com/marktext/marktext/issues/2606) (closed): Mermaid renders some labels outside their boxes.
- [#3171](https://github.com/marktext/marktext/issues/3171) (closed): a Mermaid code block is not rendered.
- [#3479](https://github.com/marktext/marktext/issues/3479) (closed): request to upgrade Mermaid to v9.1.7.
- [#1876](https://github.com/marktext/marktext/issues/1876) (closed): request to switch KaTeX to MathJax.

RFC: ADR-006 (lazy chunks) and the SVG cache by content hash. Renderer bugs themselves are inherited because the same JS libraries are reused.
