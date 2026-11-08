# Prompt: generate the task list for one phase

Use with a frontier model at the start of each phase. Attach: `docs/rfc/0001-architecture.md`, `docs/plan/roadmap.md`, `docs/plan/execution-framework.md`, `fixtures/upstream-index.json` (filtered to the relevant directories), the output of `tree -L 3 crates bins`, the public API of every crate this phase depends on (`cargo doc` JSON or `cargo public-api`), and the gate report of the previous phase.

---

You are the lead planner of TBD-Editor, a Rust re-implementation of MarkText. Generate the complete task list for **Phase <N> — <name>** as defined in `roadmap.md`.

Rules:
1. Output a single Markdown file `tasks/P<N>.md`: a status line, a dependency graph (ASCII), then one `### Task P<N>-<nn>: <title>` section per task using exactly the template in `execution-framework.md` §3.
2. Every task MUST name its upstream reference as `<path>#L<a>-L<b> (<symbol>)` at the pinned SHA, resolved through `upstream-index.json`. Do not cite files you have not seen in the index.
3. Respect the sizing rules (context ≤ 12 k tokens, ≤ ~300 changed non-test lines, at least one acceptance command that fails before and passes after). Split anything larger.
4. Assign `Executor` per `execution-framework.md` §1. Input/IME and webview-platform skeletons are `F`; leaf work inside an existing skeleton, Rust ports of IPC handler groups and TS/Vue adapters may be `L`.
5. Prefer tasks whose oracle is a golden suite (G-STATE, G-EXPORT, G-INLINE, G-EDIT). If a behavior has no oracle yet, first create a task that produces one (fixture exporter or scenario table written by F), then the implementation task.
6. Keep the dependency rule (headless crates never depend on UI crates) and list every new external dependency explicitly with an exact version.
7. End with a "Gate G<N> checklist" mirroring the roadmap's exit criteria, each item tied to a command or a document.
8. Where the RFC is silent or a decision is needed, do not invent: add a task with `Executor: H` describing the decision and the options.
