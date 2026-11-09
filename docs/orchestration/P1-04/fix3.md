# P1-04 fix round 3 (last) — test compile errors and dead-code warnings

Follow AGENTS.md. Modify ONLY `crates/tbd-markdown/tests/export_leaf.rs`, `crates/tbd-markdown/src/lib.rs`, `crates/tbd-markdown/src/export/mod.rs`. Do not weaken any test. Output complete changed files, no discussion.

1. export_leaf.rs:53-57: `tbd_model::testing::golden_ids(profile, kind)` returns `Vec<String>` and `load_golden::<T>(profile, id, kind)` returns `T` directly (they panic on error). Remove the `.expect(...)` calls on them.
2. export_leaf.rs:77: `id` is `&String` already (loop `for id in &ids`) but the tuple type is `(String,String)`; use `id.to_string()`. Also replace `.expect(&format!(...))` with `.unwrap_or_else(|e| panic!("missing golden {:?}: {}", golden_path, e))` (clippy `expect_fun_call`).
3. Dead-code warnings (clippy -D warnings): lib.rs declares `mod util;` privately so the helpers in util/fence.rs and util/indent.rs are unused. Change to `pub mod util;`. In export/mod.rs the fields `list_indentation`, `list_indentation_count`, `fancy_lists` of the serializer struct are never read yet (used by P1-05): add `#[allow(dead_code)] // used by the container serializers (P1-05)` on that struct.

Verification: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test -p tbd-markdown --test export_leaf` — all 8 named tests must appear (leaf_goldens_match, code_fence_longer_than_content_backticks, tilde_fence_preserved, indented_code_block, setext_level2_underline_preserved, frontmatter_toml_plus_delimiters, math_block_gfm_style, diagram_mermaid).
