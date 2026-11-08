# Roadmap — phased implementation plan (Plan B: Tauri + Rust core in WASM)

Each phase ends with a **gate** reviewed by a frontier model and a human before the next phase's tasks are generated (`docs/plan/phase-task-generator.md`). Task lists are generated one phase at a time, against the code that exists.

Executor legend: **L** local model, **F** frontier model, **H** human.

```
P0 ──► P1 ──► P2 ──────────────┐
  │                             ▼
  ├──► P3 (WASM facade + view) ─► P4 (editor UX) ─► P7 (rich content) ─► P8 ─► P9 ─► P10
  │                             ▲
  └──► P5 (backend + shell) ────┘      P6 (workspace/FS) feeds P5
```

| Phase | Name | Goal | Code | Executors | Gate |
|---|---|---|---|---|---|
| **P0** | Foundation & spikes | Workspace (Cargo + pnpm + Tauri), upstream pin, golden pipeline, orchestrator, spikes S1–S5 | all skeletons, `xtask`, `tools` | F 50 %, L 35 %, H 15 % | G0: RFC ratified with numbers; goldens committed; CI green on Linux + Windows |
| **P1** | Headless model & Markdown I/O | Lossless import/export, inline lexer, TOC — all building for WASM | `tbd-model`, `tbd-inline`, `tbd-markdown` | L 85 % | G1: G-STATE/G-EXPORT/G-INLINE green within agreed deviations; round-trip proptests; 1 MB import+export < 50 ms native, < 150 ms WASM |
| **P2** | Editing core | Selection model, ops/transactions, history (serializable), all block edit commands, input rules, clipboard (MD/HTML/plain), search/replace | `tbd-editor` | L 60 %, F 40 % | G2: G-EDIT green per block type; undo invariants |
| **P3** | WASM facade & render path | `tbd-core-wasm` API (UTF-16 boundary), editor view rendering with Muya renderers, virtualization, G-RENDER suite | `tbd-core-wasm`, `web/packages/editor` | L 65 %, F 35 % | G3: G-RENDER parity for all goldens in Chromium + WebKit; 10 MB doc opens without > 100 ms freeze |
| **P4** | Editor UX | Hidden-textarea input, IME, caret/selection painting, hit testing, keyboard navigation, drag & drop, Muya floats wired via adapter, `muya-compat` complete | `web/packages/editor`, `web/packages/muya-compat` | F 50 %, L 50 % | G4: IME matrix passes (Win MS-Pinyin + MS-IME JP; Linux fcitx5 + IBus on X11 and Wayland; German dead keys); keystroke ≤ 16 ms on 1 MB doc |
| **P6** | Workspace & FS (native) | File IO, encodings, atomic save, watcher, preferences store, recent files, folder search | `tbd-workspace` | L 75 % | G6: race tests (save while watching, external modify during save) green on Win + Linux |
| **P5** | Backend & shell | Rust commands for every IPC channel (grouped by `packages/desktop/src/main/**` module), `electron-shim`, native menus/accelerators from extracted TOML, windows/tabs, dialogs, CLI, single instance; upstream Vue renderer running via aliases | `src-tauri`, `web/packages/{electron-shim,app}`, `web/overrides` | L 65 %, F 35 % | G5: G-IPC complete; workflow parity checklist (open folder, tabs, save, search, preferences, themes) signed off |
| **P7** | Rich content | KaTeX, Prism, Mermaid, Vega, flowchart, sequence, PlantUML (opt-in), images (local/remote/paste), HTML blocks — lazy chunks, render cache | `web/packages/editor` | L 70 %, F 30 % | G7: plain document loads none of these chunks (verified by bundle trace); visual parity screenshots |
| **P8** | Modes & export | Source mode (CodeMirror via upstream `sourceCode.vue`), focus/typewriter/reading mode, HTML export (upstream code), PDF export (WebView2 `PrintToPdf`, WebKitGTK print operation), print, pandoc, image uploaders, spellcheck (backend + squiggles) | various | L 55 %, F 45 % | G8: export goldens equal to upstream HTML |
| **P9** | Hardening & release | Perf/memory reporting in CI, 8 h soak test, accessibility (ARIA on read-only DOM + hidden input), packaging (NSIS/MSI, AppImage, deb, Flatpak), branding swap, license audit | all | L 50 %, F 30 %, H 20 % | G9: release checklist |
| **P10** | macOS (Tier 2) | WKWebView specifics, menus, signing/notarization | `src-tauri`, `tbd-platform` | F 50 %, H 50 % | G10 |

## Phase notes

- **P1 calibrates the local model**: pure functions with a golden oracle. Track first-pass success per task; it sets the L/F split later.
- **P3 before P4**: rendering correctness (G-RENDER) is fully automatable; input/IME is not. Get the automatable part green first.
- **P5 is the largest but most mechanical phase**: ~220 IPC channels, each mapped to an upstream main-process handler. Group by module (`main/filesystem`, `main/menu`, `main/preferences`, `main/windows`, `main/app`, …); one task per group of 3–8 channels. Very well suited to local models (Rust + clear TS reference + typed contract).
- **P6 can run in parallel with P2–P4** (no shared code).
- Everything in the web frontend is tested in **both** Chromium (WebView2 stand-in) and WebKit (WebKitGTK stand-in) via Playwright; real-webview smoke tests run in the Tauri app on CI (`tauri-driver` on Linux/Windows).

## Fidelity checklist sources

- Menus: `packages/desktop/src/main/menu/templates/*.ts`
- Keybindings: `packages/desktop/src/main/keyboard/keybindings{Linux,Windows,Darwin}.ts`, `shortcutHandler.ts`
- IPC contract: `packages/desktop/src/shared/types/ipc.ts`, `packages/desktop/src/preload/index.ts`
- Preferences: `packages/desktop/static/preference.json`, `packages/desktop/src/shared/preferences/`
- Editing behavior: `packages/muya/src/block/**`, `packages/muya/src/editor/**`, `packages/muya/src/**/__tests__/`, `packages/muya/e2e/`
- Visuals: `packages/muya/src/assets/styles/*.css`, `packages/desktop/src/renderer/src/assets/{styles,themes}/*.css`
