# RFC 0001 — Architecture of TBD-Editor (MarkText without Electron)

- **Status:** Proposed — **Plan B** chosen by the owner (2026-11-08): Tauri v2 + document core in Rust. To be ratified at Gate G0 with spike numbers.
- **Upstream spec:** `marktext/marktext` @ `a520befde7ec8ea911e738d53cb26bba64b28694` (2026-11-06, `0.24.0-dev`)
- **Audience:** humans, frontier models (planning/review), local coding agents (execution)

Words in **MUST / SHOULD / MAY** follow RFC 2119.

---

## 0. Summary in one paragraph

The app is a **Tauri v2** application. The **document core** — model, Markdown import/export, inline lexer, editing commands, undo — is written in **Rust** and runs **inside the webview as WebAssembly**, so keystrokes never cross a process boundary. The **editor view** is new TypeScript that renders read-only DOM from the core's snapshots and takes input through a hidden input element (no `contenteditable` as source of truth). Everything presentational that is already decoupled in upstream is **reused, not rewritten**: Muya's inline renderers and CSS, the 35 themes, the Vue 3 desktop UI (sidebar, tabs, preferences), KaTeX/Prism/Mermaid/Vega, CodeMirror for source mode, and upstream's HTML export. The Electron main process (~15 000 lines of TS) is **replaced by a Rust backend** that implements upstream's typed IPC contract.

---

## 1. Facts about the upstream that shape this design

Verified at the pinned commit.

1. **pnpm monorepo, TypeScript, active again since May 2026:** `packages/desktop/` (Electron 45 + Vue 3.5 + Pinia 4 + Element Plus 2.14, CodeMirror 5 for source mode) and `packages/muya/` (editor engine `@muyajs/core`). Old paths `src/muya/lib/...` no longer exist.
2. **Muya's document model is a serializable JSON tree** (`packages/muya/src/state/types.ts`) — ported 1:1 to Rust.
3. **Block import uses `marked` + 14 extensions** (`packages/muya/src/utils/marked/extensions/`); export is hand-written (`state/stateToMarkdown.ts`, 719 lines). Conformance: CommonMark 91.0 %, GFM 89.3 % (`packages/muya/test/spec/conformance.md`).
4. **The inline lexer is pure** (`packages/muya/src/inline/parser/`, ~2 000 lines) and produces tokens with UTF-16 ranges.
5. **Muya's inline renderers are already decoupled from editing state.** `packages/muya/src/inline/renderer/types.ts` defines `IRenderBlock { text, blockName, domNode? }` and `IInlineCursor` with offsets, documented as "rendering cannot mutate an editor block or selection". Given tokens, they produce snabbdom VNodes with Muya's CSS classes → reusable as-is.
6. **Editing behavior is DOM-coupled** (`block/base/content.ts`, `block/base/format.ts` 2 082 lines, `block/content/*/index.ts`). The *observable behavior* is the spec; captured as differential fixtures (§6).
7. **The desktop UI talks to Electron only through a typed IPC contract**: `packages/desktop/src/shared/types/ipc.ts` plus `shared/types/applicationState.ts` (62 invoke, 86 send, 2 sync, 68 main→renderer event channels — ~220 in total) exposed by `packages/desktop/src/preload/index.ts` (302 lines). It talks to the editor through ~45 Muya API methods (most used: `setOptions`, `on`, `getTOC`, `getValue`, `setSelection`, `execCommand`; main consumer `renderer/src/components/editorWithTabs/editor.vue`, 2 167 lines).
8. **Upstream ships agent guidance** (`AGENTS.md`, `packages/muya/AGENTS.md`) and a large test corpus (`packages/muya/test/spec/fixtures/`, 361 `*.spec.ts` files in 50 `__tests__` dirs).

---

## 2. Goal priorities (conflict resolution order)

| # | Goal | Measurable definition |
|---|------|----------------------|
| P1 | **Data safety** | Never lose or silently alter user text. Unedited documents round-trip byte-identically (modulo trailing newline, as upstream `roundTrip.spec.ts`). Atomic saves. |
| P2 | **Responsiveness** | Startup to first interactive frame ≤ 500 ms median (warm OS cache) — *to be confirmed by Spike S1; webview init dominates*. Keystroke-to-paint ≤ 16 ms on a 1 MB document. No UI freeze > 100 ms when opening a 10 MB document. |
| P3 | **Behavioral fidelity** | Editing behavior, keybindings, menus, preferences match upstream, verified by differential fixtures. |
| P4 | **Visual fidelity** | Upstream CSS and themes used directly → near pixel parity on WebView2 (Chromium); WebKitGTK may differ in font rendering. |
| P5 | **Resource economy** (target, not a limit) | Plain document idle memory as low as practical (expected ~130–200 MB for a webview app; measured every phase, regressions > 20 % need a justification). Binary ≤ 50 MB desirable. Never a reason to drop a feature on its own. |
| P6 | **Rich-content completeness** | Math, diagrams, highlighting, HTML preview, PDF export at upstream level. |
| P7 | **Velocity / agent-friendliness** | Most tasks executable by a local model with ≤ 32 k effective context. |

---

## 3. Architectural Decision Records

### ADR-001 — Tauri v2 shell, Rust backend, Rust document core compiled to WebAssembly

**Decision.**
- **Shell:** Tauri v2 (Wry; WebView2 on Windows, WebKitGTK 4.1 on Linux, WKWebView on macOS later).
- **Backend (native Rust process):** file system, encodings, watcher, preferences store, windows, native menus and accelerators, dialogs, clipboard images, spellcheck, search in folder, CLI/single instance, PDF printing. It implements upstream's IPC contract (ADR-008).
- **Document core (Rust → `wasm32-unknown-unknown`, running in the webview):** model, import/export, inline lexer, editing commands, selection model, undo. One owner of document state; no per-keystroke IPC.
- **Frontend (TypeScript):** new editor view + reused upstream presentation code (ADR-007).

**Alternatives considered.** Native GPUI (option A): best performance and economy but multi-year effort and weak agent-friendliness. Tauri + upstream Muya unchanged (B2): fastest, but keeps Muya's contentEditable bug class. B keeps the fast path for everything presentational and replaces exactly the part that causes the bugs.

**Where the core runs — why WASM in the webview, not the backend:** a backend core would add an IPC round trip (Tauri IPC is JSON over a custom protocol; single-digit ms on WebView2, often more on WebKitGTK) to every keystroke and every IME update. In WASM the call is in-process. The backend sees the document only as text when loading/saving.

**Risks and mitigations.**
- *WebKitGTK on Linux (Tier 1):* slower JS/layout than Chromium, known blank-window/DMABUF problems with NVIDIA (`WEBKIT_DISABLE_DMABUF_RENDERER=1` workaround), font rendering differences. → Spike S1 on the reference laptop (NVIDIA RTX A3000) under X11 and Wayland; CI runs the frontend test suite in both Chromium and WebKit (Playwright).
- *Startup:* webview + Vue + WASM init. → lazy-load preferences UI and all rich renderers; measure in S1.
- *No synchronous IPC in Tauri:* upstream uses `sendSync` twice (`mt::boot-info`, `mt::paths::is-same-sync`). → boot info injected via Tauri `initialization_script`; path comparison reimplemented in the shim (ADR-008).

**Decided by:** P1/P3 (removes DOM-sync bug class), P4/P6/P7 (reuse), accepted cost P5.

---

### ADR-002 — Document model: Muya's state tree, 1:1, in Rust

- Canonical document = block tree whose node types are exactly `packages/muya/src/state/types.ts`. Rust `enum State` with `#[serde(tag = "name")]` → JSON byte-comparable with upstream.
- Runtime: arena with stable `BlockId`s (`slotmap`).
- Leaf text: `String` (UTF-8). Internal offsets: UTF-8 bytes. **The WASM boundary converts to UTF-16** (JS string offsets) via `tbd_model::offsets` — every API crossing into TS speaks UTF-16, every Rust API speaks UTF-8. No exceptions.
- No document-level rope. Source-code mode uses CodeMirror's own buffer (ADR-007); switching modes = export → CodeMirror → import.

**Decided by:** P1, P3, P7.

---

### ADR-003 — Markdown pipeline: `comrak` for block import, ported Muya code for the rest

| Stage | Implementation | Oracle |
|---|---|---|
| Block import | `comrak` + mapping layer slicing raw leaf text by sourcepos | golden state JSON from upstream `markdownToState` |
| Inline tokens | 1:1 port of `packages/muya/src/inline/parser/*` | golden tokens from upstream `tokenizer` |
| Export (save) | 1:1 port of `state/stateToMarkdown.ts` + `state/blockBoundary.ts` | golden Markdown from upstream |
| HTML export | **Reuse upstream JS** (`MarkdownToHtml` from `@muyajs/core`) on the exported Markdown | identical by construction |

Why comrak instead of porting `marked`: porting `marked`'s block lexer + 14 extensions means transcribing JS regexes with lookaround/backreferences and would also import upstream's ~9 % CommonMark gaps. comrak describes itself as 100 % CommonMark-compatible, covers most Muya extensions natively (front matter, dollar and code math, footnotes, GitHub alerts, `>>>` blockquotes, task lists, tables, sup/sub, highlight, CJK-friendly emphasis) and compiles to WASM. Gaps (`fancyLists`, `inlineDiff`, Muya-specific looseness) are handled in the mapping layer or recorded in `fixtures/deviations.toml` (may only shrink — same lock as upstream's `expected-failures.json`).

Regex note: use `fancy-regex` where upstream rules use lookaround/backreferences (`inline/parser/rules.ts`); JS/Rust differences are caught by goldens, not by reasoning.

**Decided by:** P3, P7.

---

### ADR-004 — Transactions and undo

- `Transaction { ops, selection_before, selection_after, source }`; closed `Op` enum (`InsertText`, `DeleteText`, `InsertBlock`, `RemoveBlock`, `ReplaceBlock`, `SetMeta`, `MoveBlock`), each with an exact inverse.
- Linear history with upstream parameters (`packages/muya/src/history/index.ts`: `delay: 1000` ms coalescing, `maxStack: 100`). Serializable like upstream `ISerializedHistory` so tab switching can stash/restore it (`getHistory`/`setHistory` are used by the desktop UI).
- Commands are pure: `fn(&Document, &Selection, &Ctx) -> Option<Transaction>`.

**Decided by:** P1, P7.

---

### ADR-005 — Editor view: DOM is output only; input via a hidden input element

The structural answer to upstream's contentEditable and IME bugs.

1. **Render path:** core returns, per changed block, `{block_id, block_name, text, tokens (UTF-16 ranges), meta}`. The view builds snabbdom VNodes with **Muya's own renderers** (`packages/muya/src/inline/renderer/*`) and Muya's block markup/classes, then patches the DOM (snabbdom, as upstream). The DOM is never edited by the browser.
2. **Input path (default, Monaco/CodeMirror-5 style):** a hidden `<textarea>` positioned at the caret receives `beforeinput`/`input`, keyboard and `composition*` events. The view translates them into intents (`InsertText`, `DeleteBackward`, `SplitBlock`, `ImeUpdate`, `ImeCommit`, …) and calls the core. Because the textarea sits at the caret, OS IME candidate windows appear in the right place.
3. **Composition is model state:** preedit text is rendered as an overlay span in the active block; committed through the normal transaction path. Enter/Tab/arrows are ignored while composing (upstream bug #1250, `packages/muya/src/block/base/__tests__/imeTabComposition.spec.ts`).
4. **Caret and selection** are painted by the view. Hit testing uses `caretPositionFromPoint`/`caretRangeFromPoint` on the read-only DOM and maps DOM positions to model offsets via a per-block offset map produced at render time. Mouse drag selection MAY use the browser's native selection on the read-only DOM (`user-select: text`) and read it back.
5. **Virtualization:** only blocks near the viewport are rendered; off-screen blocks are height placeholders (estimated, corrected after first render). Upstream renders everything — the main cause of large-file slowness.
6. **Known costs:** native spellcheck squiggles do not apply to non-editable DOM → Rust spellchecker in the backend (`spellbook`, Hunspell-compatible) with squiggles painted by the view. Screen-reader support needs explicit ARIA work (P9).

**Alternative kept open:** `contenteditable` as *input surface only* with every `beforeinput` intercepted and the DOM immediately re-rendered from the model (ProseMirror style). Spike S2 compares both on WebView2 and WebKitGTK with the IME matrix; the default above stands unless it fails IME on a Tier-1 platform.

---

### ADR-006 — Lazy loading

Same idea as before, simpler because everything is in the webview:

| Tier | What | Loaded when |
|---|---|---|
| T0 | Shell UI, editor view, WASM core, themes CSS | startup |
| T1 lazy JS chunks (`import()`) | KaTeX + fonts, Prism languages (per language), Mermaid, Vega/Vega-Lite, flowchart.js, js-sequence, CodeMirror (source mode), preferences window, emoji picker data | first use |
| T1 lazy backend data | spellcheck dictionaries, ripgrep-style search index | first use |

Rendered diagram SVGs are cached by content hash (in memory, LRU) so scrolling does not re-run Mermaid. PlantUML stays remote as upstream; server URL is a preference and the feature is opt-in (privacy). Previous deviations D-01 (MathJax) and D-02 (HTML subset) are **gone**: KaTeX and DOMPurify-sanitized HTML run in the webview as upstream.

---

### ADR-007 — Reuse upstream presentation code; extract what the backend needs

**Reuse mechanism: Vite aliases onto the pinned submodule, plus explicit overrides.** Upstream files are *imported from `upstream/marktext/...`* rather than copied, so upstream updates flow in by moving the pin. Files that must differ are overridden by alias (`web/overrides/<same relative path>`), each override listed in `web/overrides/OVERRIDES.md` with the reason. This keeps fidelity high and the diff to upstream explicit.

| Upstream | Used how |
|---|---|
| `packages/muya/src/inline/renderer/*`, `assets/styles/*.css`, `config/index.ts` (`CLASS_NAMES`) | imported directly by the editor view |
| `packages/muya/src/ui/*` (format toolbar, front menu, quick insert, table tools, emoji picker, image tools, link tools, footnote tool) | imported, wired to a small adapter that provides the subset of the `Muya` instance they use (event center, selection, `transact`) backed by the WASM core |
| `packages/desktop/src/renderer/**` (Vue app: tabs, sidebar, TOC, search, preferences, dialogs, notifications) | imported; `@muyajs/core` is aliased to `web/packages/muya-compat` (ADR-008), `window.electron`-style preload API provided by `web/packages/electron-shim` |
| `packages/desktop/src/renderer/src/assets/themes/*.theme.css` (35 themes) | used directly |
| `@muyajs/core` `MarkdownToHtml`, `renderDiagramForExport`, `wordCount`, `escapeHTML`, locales | re-exported from real upstream Muya by `muya-compat` (pure functions) |
| `packages/desktop/src/main/keyboard/keybindings{Linux,Windows,Darwin}.ts`, `main/menu/templates/*.ts` | **extracted** by `xtask` into `assets/keymaps/*.toml`, `assets/menus.toml` for the Rust backend (native menus + accelerators); snapshot-tested |
| `packages/desktop/static/preference.json`, `src/shared/preferences/` | schema for the Rust preferences store; keys identical |

**Decided by:** P3, P4, P6, P7.

---

### ADR-008 — The two compatibility layers

**`electron-shim` (TS, frontend).** Implements the object upstream's preload exposes (`packages/desktop/src/preload/index.ts`) on top of `@tauri-apps/api`: `invoke` → `invoke`, `send` → `invoke` (fire-and-forget), main→renderer events → Tauri `listen`, `webFrame` zoom → Tauri webview zoom, `webUtils.getPathForFile` → path from Tauri drag-drop events, boot info → `initialization_script`. Channel names and payload types are taken from `packages/desktop/src/shared/types/ipc.ts`; the shim is type-checked against it, so a missing channel is a compile error, not a runtime surprise.

**`muya-compat` (TS, frontend).** Implements the `Muya` API surface the desktop renderer uses (~45 methods, inventoried in Task P0-12) on top of the editor view + WASM core. Anything pure is re-exported from upstream Muya.

**Rust backend commands.** One Tauri command (or event) per IPC channel, ported from the corresponding handler in `packages/desktop/src/main/**`. The IPC contract file is the task list generator for roadmap phase 5: one task per channel group.

---

### ADR-009 — File system

Addresses upstream issues visible in code comments: #5322 (Windows atomic rename loses against the app's own watcher stat, `packages/desktop/src/main/filesystem/index.ts` L129–L140) and #1043 (watcher reads partially written file, `main/filesystem/watcher.ts` L315–L327).

- Save: temp file in same dir → `fsync` → atomic replace (`ReplaceFileW`/`MoveFileExW` with bounded retry on access-denied/sharing-violation on Windows; `rename` on Unix) → dir `fsync` (Unix).
- Watching: `notify` + `notify-debouncer-full`; self-write suppression by `(path, content_hash, generation)` recorded before save; the watcher never holds handles on documents.
- Reload only after a stable-size/mtime interval; dirty buffer → conflict dialog (upstream semantics).
- Encoding/BOM/line-ending detection preserved (`encoding_rs`, `chardetng`), replacing upstream `ced`.
- Folder search: `grep-searcher` + `ignore` (ripgrep's libraries) in-process, replacing the bundled `@vscode/ripgrep` binary.

---

### ADR-010 — Licensing

- MIT; `LICENSE` retains `Copyright (c) 2017-present Luo Ran` and `Copyright (c) 2018-present MarkText Contributors` plus our line.
- Ported Rust files carry `// Ported from marktext/marktext@a520bef <path> (MIT).`; overridden TS files carry the same header plus a one-line reason.
- `THIRD_PARTY_NOTICES.md`: `cargo about` (Rust) + `license-checker`/`pnpm licenses` (JS) — upstream's `scripts/validateLicenses.ts` is the model. CI fails on unknown licenses.

---

## 4. Repository layout

```
tbd-editor/
  upstream/marktext/            # git submodule @ a520bef (read-only spec + reused sources)
  crates/                       # all headless, all MUST build for wasm32-unknown-unknown except tbd-workspace/tbd-platform
    tbd-model/                  # State types, BlockTree, offsets (UTF-8 ↔ UTF-16)
    tbd-inline/                 # ported inline lexer
    tbd-markdown/               # comrak import, ported export, TOC
    tbd-editor/                 # selection, ops, transactions, history, commands
    tbd-core-wasm/              # wasm-bindgen facade: the only API the frontend sees (UTF-16 offsets)
    tbd-workspace/              # native only: file IO, encodings, atomic save, watcher, preferences store, search
    tbd-platform/               # native only: OS specifics behind traits
  src-tauri/                    # Tauri app: commands = upstream IPC channels, menus, keymaps, windows
  web/                          # pnpm workspace, Vite, TypeScript strict
    packages/editor/            # editor view: render from core snapshots, hidden-textarea input, caret/selection, virtualization
    packages/muya-compat/       # Muya API facade for the desktop renderer (+ re-exports of pure upstream functions)
    packages/electron-shim/     # preload API on Tauri, typed against upstream ipc.ts
    packages/app/               # entry point mounting upstream desktop renderer via aliases
    overrides/                  # alias overrides of upstream files, documented in OVERRIDES.md
  assets/                       # generated: keymaps, menus (ADR-007)
  fixtures/{golden,corpus,deviations.toml}
  xtask/                        # upstream verify/index, golden refresh, extract-keymaps/menus, budgets
  tools/{golden,orchestrate.py}
```

Dependency rules (CI): `crates/tbd-{model,inline,markdown,editor,core-wasm}` build for `wasm32-unknown-unknown` and MUST NOT depend on `tauri*`, `wry`, `tbd-workspace`, `tbd-platform`. `web/packages/editor` MUST NOT import from `upstream/.../desktop`.

---

## 5. Upstream pain points → countermeasures

| Pain point | Upstream evidence | Countermeasure |
|---|---|---|
| contentEditable ↔ model desync, cursor jumps | DOM-coupled handlers (`block/base/format.ts`), DOM selection restore (`selection/dom.ts`) | ADR-005: read-only DOM, input via hidden element, model in WASM is the only truth |
| IME glitches | #1250; `block/base/content.ts::composeHandler` | composition as model state; key gating while composing; IME matrix in S2 and P4 gate |
| Large-file freezes | full render of all blocks, whole-tree state ops | virtualization, per-block tokenization, O(edited block) work per keystroke |
| Memory growth | long-lived DOM + caches | virtualization keeps DOM small; LRU render cache; 8 h soak test (P9) |
| File watcher races | #5322, #1043, #3955 | ADR-009 |
| Heavy startup | everything bundled eagerly | ADR-006 lazy chunks |
| Key handlers firing during IME composition | #4956, #5279, #4851 (2026; Backspace/Delete, Shift+Enter and code-fence transitions during composition) | (proposed P0-10) no editing command runs while a composition is active; these three cases become named scenarios in the S2/P4 IME matrix |
| Silent normalization on open → false dirty state | #2189, #2148, #5043 | (proposed P0-10) dirty flag is set only by user edit transactions; opening and closing an untouched document never marks it dirty or writes it; checked on the golden corpus |
| Cloud-sync rewrites after save (OneDrive) | #1261, #2592, #5902 (reload prompt can discard text typed afterwards) | (proposed P0-10) compare content hash before prompting; a reload never discards edits made after the prompt appeared (conflict dialog instead); extends ADR-009 |
| Edit loss on close / undo underflow | #5596, #4327 | (proposed P0-10) closing a dirty document always prompts; undo on an empty stack is a no-op (invariant in ADR-004 tests) |
| Document state not released | #2978, #1777 | (proposed P0-10) closing a document drops its block tree, undo history and render-cache entries; the P9 soak test includes open/close cycles |
| Wayland/HiDPI blur, GPU artefacts | #3094, #1359, #430 | (proposed P0-10) S1 also measures fractional scaling and Wayland on WebKitGTK |

The issue-tracker survey (Task P0-10) MAY add rows.

---

## 6. Verification: differential testing against upstream

| Suite | Generated by | Compares |
|---|---|---|
| G-STATE | `tools/golden` (vitest + happy-dom inside upstream) | `markdownToState` JSON vs `tbd-markdown::import` |
| G-EXPORT | same | `stateToMarkdown` vs `tbd-markdown::export` |
| G-INLINE | same | upstream `tokenizer` tokens (no `parent`, UTF-16 `range16`) vs `tbd-inline` |
| G-EDIT | `tools/golden/edit` (Muya booted in happy-dom) | `{md, selection, intent} → {state, selection}` vs `tbd-editor` commands |
| G-RENDER | Playwright, Chromium + WebKit | DOM of our view vs DOM of upstream Muya for the same document and cursor (normalized: ids/data-attributes stripped) — possible because both use Muya's renderers |
| G-IPC | type check | `electron-shim` and Rust commands cover every channel in `shared/types/ipc.ts` |
| SPEC / PROP | upstream spec fixtures, `proptest` | round-trip idempotence, undo invariants, offset bijectivity |

Goldens are regenerated only by `xtask golden refresh` and reviewed like code; `fixtures/deviations.toml` may only shrink without review approval.

---

## 7. Open questions (Gate G0)

1. **S1** — Tauri baseline: startup, memory, Linux/NVIDIA behavior → confirms P2 target (500 ms) or adjusts it.
2. **S2** — input strategy (hidden textarea vs intercepted contenteditable) on WebView2 and WebKitGTK with the IME matrix.
3. **S3** — WASM core: binary size, init time, call latency for a keystroke on a 1 MB document.
4. **S4** — comrak sourcepos sufficiency for lossless leaf text (tables, nested lists).
5. **S5** — how much of the upstream desktop renderer runs unchanged on `electron-shim` + `muya-compat` stubs.
6. Does G-EDIT capture work in happy-dom for all handlers? Fallback: Playwright via `packages/muya/e2e`.
