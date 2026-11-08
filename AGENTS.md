# AGENTS.md
- Rust stable (see rust-toolchain.toml). Edition 2024. `cargo fmt`, `cargo clippy -D warnings` must pass.
- Core crates (tbd-model, tbd-inline, tbd-markdown, tbd-editor, tbd-core-wasm) MUST build for wasm32-unknown-unknown
  and MUST NOT depend on tauri*, wry, tbd-workspace, tbd-platform.
- Rust APIs use UTF-8 byte offsets; everything exported by tbd-core-wasm uses UTF-16 (JS) offsets.
  Convert only in tbd-core-wasm via tbd_model::offsets. Never index strings by char count.
- Porting rule: preserve upstream behavior including edge cases; add the header
  `// Ported from marktext/marktext@a520bef <path> (MIT).` to ported files.
- Never edit files under upstream/, fixtures/golden/, assets/ (generated). Never weaken or delete a test to make it pass.
- If a golden test fails because upstream behavior seems wrong, do NOT change the golden; stop and report.
- No new dependencies unless the task lists them.
- Errors: thiserror in libraries, anyhow only in bins/xtask. No unwrap() outside tests.
- TypeScript: strict mode, no `any` (use `unknown` + guards). Never edit files under upstream/; to change an
  upstream web file, add an override in web/overrides/ and a line in web/overrides/OVERRIDES.md.
- Frontend tests must pass in both Playwright projects (chromium, webkit).
