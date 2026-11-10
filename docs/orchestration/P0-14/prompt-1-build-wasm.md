# Task P0-14 / Part 1 of 2: `xtask build-wasm`

Follow AGENTS.md. Modify ONLY the file listed under "Edit". Do not discuss; output the changed file.

## Read (context only, do not edit)
- `crates/tbd-core-wasm/Cargo.toml` and `crates/tbd-core-wasm/src/lib.rs` (the crate to build; it exports `version()` via wasm-bindgen; crate name `tbd-core-wasm`, artifact `tbd_core_wasm.wasm`)
- `xtask/src/upstream.rs` (style reference for error handling: functions return `Result<(), String>`, `main` prints the error and exits 1)

## Edit
- `xtask/src/main.rs`

## Task
Add the subcommand `xtask build-wasm` and list it in the usage text (`check-deps | check-wasm | upstream verify | build-wasm`). Keep `check-deps`, `check-wasm`, `upstream verify` and the existing unit test unchanged.

`build-wasm` runs, from the repository root (the process cwd; do not change directory), these two steps in order and stops at the first failure with a clear message and exit code 1:
1. `cargo build --release --target wasm32-unknown-unknown -p tbd-core-wasm`
2. `wasm-bindgen --target web --out-dir web/packages/editor/pkg target/wasm32-unknown-unknown/release/tbd_core_wasm.wasm`

Rules:
- If the `wasm-bindgen` binary cannot be started (not installed), print: `wasm-bindgen CLI not found. Install the version from Cargo.lock: cargo install wasm-bindgen-cli --version <x.y.z> --locked` and exit 1.
- Create `web/packages/editor/pkg` (`std::fs::create_dir_all`) before step 2.
- Put the logic in a function `build_wasm() -> Result<(), String>`; no `unwrap()` outside tests; no new dependencies.

## Verification (all must pass)
```
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p xtask
cargo run -p xtask -- build-wasm
ls web/packages/editor/pkg/tbd_core_wasm.js web/packages/editor/pkg/tbd_core_wasm_bg.wasm web/packages/editor/pkg/tbd_core_wasm.d.ts
```
