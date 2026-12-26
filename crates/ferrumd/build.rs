//! Puts the icon into the Windows program.

use std::env;

fn main() {
    println!("cargo::rerun-if-changed=assets/icon.res");
    // Microsoft's linker takes compiled resources directly; no resource compiler is needed.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let folder = env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        println!("cargo::rustc-link-arg={folder}/assets/icon.res");
    }
}
