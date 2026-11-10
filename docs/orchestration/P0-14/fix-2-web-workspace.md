# P0-14 Part 2 — correction round 1: three failures in `web/`

Follow AGENTS.md. Modify ONLY files under `web/` that are listed in the original Part 2 task. Do not discuss; output the changed files.
Read (context): `web/vite.config.ts`, `web/packages/editor/src/index.ts`, `web/packages/editor/package.json`, `web/packages/app/package.json`, `web/packages/app/src/main.ts`, `web/package.json`.
Edit: `web/vite.config.ts`, `web/packages/editor/src/index.ts`, `web/packages/editor/package.json`.

Run from the repo root; `web/packages/editor/pkg/` already contains the generated wasm package (never edit it).

## Failure 1: `pnpm -C web typecheck`
`packages/editor/src/index.ts(7,5): error TS2322: Type 'Promise<InitOutput>' is not assignable to type 'Promise<void>'.`
Fix: type the cached promise correctly (e.g. `let initPromise: Promise<unknown> | undefined;`). No `any`.

## Failure 2: `pnpm -C web test`
`No test files found` — `vite.config.ts` has `root: 'packages/app'`, so `test.include: ['packages/**/src/**/*.test.ts']` is resolved relative to `packages/app` and matches nothing, although `packages/app/src/label.test.ts` exists.
Fix: make the include pattern correct for that root so that every `*.test.ts` under `web/packages/*/src/` is found (do not move the test file, do not set `passWithNoTests`). Verify that `label.test.ts` actually runs and passes.

## Failure 3: `pnpm -C web e2e`
The web server step `vite build` fails: `Rolldown failed to resolve import "@tbd/editor" from packages/app/src/main.ts`. `packages/editor/package.json` has no entry point.
Fix: add `"exports": { ".": "./src/index.ts" }` (and `"types": "./src/index.ts"`) to `web/packages/editor/package.json`. Do not add dependencies. If the app still cannot build the wasm import, adjust `vite.config.ts` minimally (no new packages).

## Verification (all must pass, in this order, from the repository root)
```
pnpm -C web typecheck
pnpm -C web test
pnpm -C web e2e
```
`pnpm -C web e2e` must pass in `chromium` and `webkit` (if a browser is not installed, report that instead of changing the test).
