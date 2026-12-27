# ADR 0001: Native Rust application with the Markdown text as the document

## Status
Accepted (2026-12-26). Replaces the earlier plan for a Tauri application with a TypeScript front end.

## Context
The goals are, in this order: speed and low resource use, Linux and Windows from one source,
and minimal dependencies. The earlier plan put a WebView, a TypeScript editor and large parts of
MarkText's JavaScript around a Rust core; it expected 130-200 MB of memory.

## Decision
1. **Native user interface** with `winit` (window, input, IME), `softbuffer` (pixels) and
   `cosmic-text` (fonts, shaping, wrapping). Editor, menus and dialogs are our own code.
   Rejected: keeping Tauri (memory, start time, not pure Rust); writing platform and font code
   without any dependency (very large effort, no user-visible gain).
2. **The Markdown source is the only document state.** The formatted view is derived from it and
   every block knows its source range. Rejected: MarkText's block tree with a serializer, which
   rewrites the user's Markdown on save.
3. **Own block parser**, checked against the GFM specification examples. Rejected: `comrak`,
   `pulldown-cmark` (MarkText extensions and partial reparsing would have to be built around them).

4. **Clipboard through `arboard`** without default features (added 2026-12-26). On Linux it uses
   X11, under Wayland through XWayland: Cinnamon 6.8 offers no data-control protocol, so the
   native Wayland feature of `arboard` would not work there. Rejected: `smithay-clipboard` plus
   `clipboard-win` (two code paths, no X11 session support); our own X11 and Wayland code.
5. **`unicode-segmentation` for cursor units** (added 2026-12-26), already linked through
   `cosmic-text`, so it costs no size. Rejected: our own approximation of grapheme clusters.
6. **`regex` for find and replace** (added 2026-12-26), already linked for the inline lexer.
   It runs in linear time, so no pattern can hang the editor; it has no look-around or
   backreferences. Rejected: `fancy-regex` (also linked), which has both but can take
   exponential time.
7. **Menus and the file dialog are drawn by us** (added 2026-12-26). Rejected: `rfd` and `muda`
   for native dialogs and menus, which need GTK or a desktop portal client on Linux.

8. **The formatted view edits the source directly** (added 2026-12-26). Every shown character
   knows its bytes in the source, a key becomes a replacement there, and only the blocks around
   it are parsed again. Markers are shown at the cursor, so it never stands beside hidden text.
   Rejected: MarkText's way of editing a block tree and writing Markdown from it (see 2.);
   editing only in the source.

9. **Images with `png` and `zune-jpeg`** (added 2026-12-26), one pure Rust decoder per format, which
   add 0.6 MB to the program. The size is read from the head of the file for the layout; the pixels
   are decoded in another thread when the image comes into view and kept only as large as they are
   shown. In the shaped text an image is a glyph of its width, so cursor, selection and search need
   no special case. Rejected: `image` (many formats nobody asked for), and loading images from the
   web (it would tell servers what is read, and need a network stack).
10. **SVG images with `resvg`** (added 2026-12-26), including text, because diagrams without their
   labels are useless; it adds 2.4 MB to the program and nothing
   to its memory use until an SVG image is shown. An image is drawn directly in the size in which it is shown, in the
   same threads as other images, and cannot load further files. Rejected: version 0.47, which would
   share `fontdb` with cosmic-text but needs the unmaintained `rustybuzz`; and an own renderer.
11. **Simple HTML without an HTML engine** (added 2026-12-26). A small reader (`html.rs`) knows a
   fixed set of elements and turns them into the same items as Markdown; a block with anything else
   stays source as a whole. While the cursor is in a block, its source is shown, so editing needs no
   rules of its own. Rejected: an HTML parser and CSS, which would be a browser engine again.
12. **macOS as a preview** (added 2026-12-26), with the same window code. What differs is kept in few
   places: the meaning of the modifier keys (`keys.rs`), the state folder and the bundle
   (`tools/mac_app.sh`). winit's default menu is off, because its Cmd+Q skips the question about
   unsaved texts. Rejected for now: a native menu bar (needs `muda`), opening files from the Finder
   (winit 0.30 does not pass them on), and signing (a paid Apple developer account).
13. **`wayland-client` for dropped files** (added 2026-12-27), on Linux only. winit 0.30 has drag and
   drop for the other systems but not for Wayland; the crate is linked through winit already.
   `drops.rs` listens on winit's connection in a thread that sleeps until the compositor sends
   something and ends before the event loop does. That needs the one `unsafe` line of the program.
   Rejected: waiting for a winit that can do it, and starting through XWayland. To be removed when
   winit passes such drops on.

## Consequences
- Saving cannot change text the user did not edit.
- Everything a WebView provides for free (selection, clipboard, accessibility, HTML rendering)
  has to be built or decided on separately. Math and diagrams are shown as source for now.
- The inline lexer stays a port of MarkText's; it follows MarkText, not CommonMark, where they differ.
- Budgets for the viewer: first frame within 150 ms and at most 60 MB (PSS) for a 1 MB document.
