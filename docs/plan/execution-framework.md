# Execution framework — local agents + frontier models

## 1. Division of labour

The principle: **frontier models write contracts, local models fill them in.** A local model with 16–32 k reliable context is good at "make these tests pass for this function, here is the reference implementation". It is bad at designing interfaces across crates, at APIs it was not trained on (Tauri v2 changed substantially from v1), at cross-browser input/IME behavior, and at debugging non-local failures.

| Activity | Who | Why |
|---|---|---|
| Phase task generation (this document's template) | F | Needs whole-repo view and upstream analysis |
| Interface skeletons: types, trait/fn signatures, doc comments, `todo!()` bodies, **failing tests** | F | Defines the oracle for L |
| Function bodies against frozen signatures + existing tests | **L** | Bounded, verifiable |
| Golden fixture generators (Node, upstream internals) | F (L with review) | Needs reading large upstream code |
| Input/IME layer, caret & hit testing, webview platform code (PDF printing, WebKitGTK quirks) | F | Cross-browser and OS-specific behavior |
| Rust backend commands porting one IPC channel group from `packages/desktop/src/main/**` | L | Clear TS reference + typed contract |
| TS/Vue leaf tasks (a float menu adapter, one `muya-compat` method, one override) | L | Pattern-following, well-known stack |
| Code review at gates; review of every task that touched >1 crate | F | Catches drift |
| Measurements on real hardware, IME testing, decisions at gates | H | Physical machines, judgment |

Every task carries an `Executor` field: `L`, `F`, `L→F` (local first, escalate on failure), or `H`.

## 2. How local and frontier models cooperate in practice

They never talk to each other directly. They cooperate **through the repository**: task files, tests, and git branches. This is deliberately low-tech: everything is inspectable and resumable.

```
tasks/P1.md#P1-07 ──► orchestrator ──► local agent (aider / cline + local model)
                          │                │
                          │                ▼
                          │        branch task/P1-07, commits
                          ▼                │
                   acceptance commands ◄───┘
                     │ pass                    │ fail (after N=3 attempts)
                     ▼                         ▼
              PR → merge queue          escalation file tasks/escalations/P1-07.md
              (F review if needed)      (task + diff + last error output)
                                                │
                                                ▼
                                   frontier agent (Claude Code / Gemini CLI)
                                   fixes, or rewrites/splits the task
```

### 2.1 The orchestrator (small Python script, `tools/orchestrate.py`)

Responsibilities, in order:
1. Pick the next task whose `Prerequisites` are merged.
2. Create branch `task/<ID>`.
3. Assemble context **exactly** from the task's `Context Budget` list — including upstream line ranges (`upstream/marktext/packages/muya/src/state/stateToMarkdown.ts#L413-L516` is extracted to a temp file so the agent does not load the whole file).
4. Run the local agent non-interactively, e.g. `aider --model <local-model> --read <context files> --file <target files> --message-file <extracted task section> --yes-always --auto-test --test-cmd "<acceptance commands>"`.
5. Run acceptance commands; on failure feed back **only** the compiler/test output (truncated to ~4 k tokens) and retry, max 3 attempts.
6. On success: run `cargo fmt --check`, `cargo clippy -D warnings`, the crate's full test suite, and the dependency-rule check; open a PR.
7. On failure: write `tasks/escalations/<ID>.md` and stop that branch.

### 2.2 Escalation options (choose per budget)

- **Interactive, subscription-based:** open the escalation file in Claude Code (Claude Pro subscription) or Gemini CLI (Gemini Pro). Use each vendor's own CLI with its own login — do not route subscription credentials through third-party tools.
- **Automated, pay-per-token:** aider's architect mode with a frontier *architect* model via an API key (e.g. OpenRouter) and the local model as *editor* model (`aider --architect --model openrouter/<frontier> --editor-model <local>`). The frontier model plans the change; the local model types it. Cheapest automated escalation.
- **Task repair:** often the right fix is not code but a better task: split it, add a missing context file, or add a failing test that pins the intended behavior. F MAY rewrite the task file; the change is committed like code.

### 2.3 Shared conventions file

Both model classes read the same `AGENTS.md` at the repo root (and `CLAUDE.md` as a symlink). It MUST stay under ~1 500 tokens, because it is part of every local context budget. Content:

```markdown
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
```

## 3. Task template (extended)

The brief's template plus four fields that local agents need in practice (`Executor`, `Upstream Reference`, `Target Files`, `Out of Scope`).

```markdown
### Task P<phase>-<nn>: <Short imperative title>
- **Executor:** L | F | L→F | H
- **Target Crate / Module:** crates/<crate>/src/<module>.rs
- **Target Files (may modify):** <exhaustive list; anything else is read-only>
- **Prerequisites:** <task IDs>
- **Upstream Reference:** upstream/marktext/<path>#L<a>-L<b> (<symbol>)
- **Context Budget:** <ONLY files/line ranges to load; target ≤ 12 k tokens total>
- **Objective:** <one sentence, single responsibility>
- **Detailed Technical Spec:** <types, signatures, algorithm notes, upstream quirks to keep>
- **Out of Scope:** <what NOT to do, to stop scope creep>
- **Acceptance Criteria & Verification:**
  - [ ] `<exact command>`
  - [ ] <explicit edge cases, each mapped to a named test>
```

Sizing rules:
- Context Budget ≤ 12 k tokens (≈ 900 lines of TS + Rust together). Leave the rest of the 16–32 k window for reasoning, edits and compiler output.
- One task = one PR = at most ~300 changed lines of non-test code.
- A task must have at least one acceptance command that fails before the task and passes after it.

## 4. Choosing the local model (calibrate, don't guess)

Constraints of the reference laptop (12 GB VRAM, 64 GB RAM): dense models up to ~14 B fit fully in VRAM at 4–5 bit with a 32 k context; ~24–32 B dense or MoE models need partial CPU offload (slower, still usable for batch runs). Rust is harder for small models than Python/TS (borrow checker, trait bounds), so compile-error feedback loops matter more than raw benchmark scores.

Procedure: take 6 Phase-1 tasks of varying difficulty (P1-02, P1-04, P1-06, P1-11, P1-13, P1-16), run 2–3 candidate models through the orchestrator, record first-pass success, attempts, wall time. Pick the best per-task-class; it may be two models (fast small one for simple tasks, slower large one for hard ones). Re-run the calibration at P4.

## 5. Phase task generation

At the start of every phase, F runs `docs/plan/phase-task-generator.md` with: this framework, RFC 0001, the roadmap row of the phase, the current repo tree, and the relevant upstream directories. Output: `tasks/P<n>.md` — dependency graph at the top, then one `### Task` section per task (the orchestrator splits on these headings). H reviews before the orchestrator starts.
