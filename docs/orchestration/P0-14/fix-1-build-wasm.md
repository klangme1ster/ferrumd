# P0-14 Part 1 — correction round 1: `build_wasm` deviates from the spec

Follow AGENTS.md. Modify ONLY `xtask/src/main.rs`. Do not discuss; output the changed file.
Read (context): `xtask/src/main.rs`, `crates/tbd-core-wasm/Cargo.toml`.

The current `build_wasm()` is wrong:
1. It calls `wasm-pack`. That tool is not allowed (not part of the spec, and it bundles its own wasm-bindgen version). It must run exactly these two commands, in this order, from the repository root, each via `Command::status()` so cargo/wasm-bindgen output is visible:
   1. `cargo build --release --target wasm32-unknown-unknown -p tbd-core-wasm`
   2. `wasm-bindgen --target web --out-dir web/packages/editor/pkg target/wasm32-unknown-unknown/release/tbd_core_wasm.wasm`
2. `--out-dir "../../pkg"` wrote into the repository root (`pkg/`). The output dir must be `web/packages/editor/pkg`.
3. If the `wasm-bindgen` binary cannot be started (`ErrorKind::NotFound`), print `wasm-bindgen CLI not found. Install the version from Cargo.lock: cargo install wasm-bindgen-cli --version <x.y.z> --locked` and exit 1. A failing step prints which step failed and exits 1.
4. `cargo fmt --check` fails on this file: run formatting rules (one argument per line is rustfmt's choice, so just make the code rustfmt-clean).

Keep `create_dir_all("web/packages/editor/pkg")`, the usage text, `check-deps`, `check-wasm`, `upstream verify` and the existing test unchanged. No `unwrap()`, no new dependencies.

Verification (all must pass):
```
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p xtask
rm -rf web/packages/editor/pkg pkg && cargo run -p xtask -- build-wasm
ls web/packages/editor/pkg/tbd_core_wasm.js web/packages/editor/pkg/tbd_core_wasm_bg.wasm web/packages/editor/pkg/tbd_core_wasm.d.ts
test ! -e pkg && echo "no stray pkg/ in repo root"
```
