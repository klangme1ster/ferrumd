# FerruMD: a fast Markdown viewer/editor in pure Rust (MarkText as the model)

Priorities: 1. speed and low resource use, 2. Linux and Windows (macOS as an untested preview), 3. as few dependencies as possible.
Guiding goal: stay slim and fast, never become a universal browser. Math and diagrams wait until users ask for them (docs/ideas.md).
Architecture and decisions: docs/adr/0001-native-rust-text-first.md.

## Layout
- `crates/ferrumd-syntax`: block parser, no dependencies. Describes the source, never copies it.
- `crates/ferrumd-inline`: inline lexer, ported from MarkText.
- `crates/ferrumd-editor`: text, cursor and undo without user interface (only unicode-segmentation and regex).
- `crates/ferrumd`: viewer and editor (winit, softbuffer, cosmic-text, arboard, png, zune-jpeg, resvg, on Linux wayland-client); `window.rs` input and layout (`window/` menus, dialog, find bar, editing the formatted text, tests), `content.rs` formatted text and its way back to the source, `compose.rs` what editing it does to the source, `tab.rs` one open file, `scroll.rs` scrolling shared by both panes, `chrome.rs` tab bar, sidebar and status line, `highlight.rs` source colors, `languages.rs` colors of code (`assets/languages.txt`), `html.rs` reading simple HTML, `images.rs` finding, decoding and shrinking images, `theme.rs` color schemes, `drops.rs` dropped files under Wayland, `report.rs` measurements and the debug report, `keys.rs` modifier keys and shortcut names (macOS differs), `icon.rs` window icon (`assets/`, made by `tools/gen_icons.py`), `folder.rs` search through files, `names.rs` finding files by name, `state.rs` what is kept between runs, `recovery.rs` copies of unsaved texts.
- `upstream/marktext`: read-only reference (submodule). `fixtures/golden`: upstream inline tokens.

## Checks
`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
`cargo clippy --target x86_64-pc-windows-msvc --workspace -- -D warnings`, the same for `aarch64-apple-darwin`, `cargo deny check`.
Performance: `ferrumd [--edit] --timing FILE`, `cargo test --release -p ferrumd keystroke -- --ignored --nocapture` (also `writing_time`), and the examples `parse_time` and `lex_time` (release).

## Rules
- The user's files are written only on an explicit save; unsaved texts go to recovery copies.
- The Markdown source is the only document state. Offsets are UTF-8 bytes; never index by char count.
- New dependencies need the owner's approval (size, speed, RAM, license).
- Ported files carry `// Ported from marktext/marktext@a520bef <path> (MIT).`
- Never edit files under `upstream/` or `fixtures/golden/`. Never weaken or delete a test to make it pass.
- No `unwrap()` outside tests.

## Releases
Raise `version` in `Cargo.toml`, write `docs/releases/VERSION.md`, commit, then push the tag `vVERSION`;
`.github/workflows/release.yml` builds and publishes the packages.
