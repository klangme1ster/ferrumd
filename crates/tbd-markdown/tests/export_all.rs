use std::path::Path;
use tbd_markdown::export::{ExportOptions, ListIndentation, export};
use tbd_model::state::State;
use tbd_model::testing::{golden_ids, load_golden};

#[test]
fn all_goldens_export_identically() {
    let profiles = ["default", "all-extensions", "gitlab-math"];
    let mut mismatches = Vec::new();
    let mut total_compared = 0;

    for profile in &profiles {
        let ids = golden_ids(profile, "state.json");
        for id in ids {
            let states: Vec<State> = load_golden(profile, &id, "state.json");
            let opts = ExportOptions {
                list_indentation: ListIndentation::Number(1),
                fancy_lists: *profile == "all-extensions",
            };
            let got = export(&states, &opts);

            let golden_path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join("fixtures")
                .join("golden")
                .join(profile)
                .join(format!("{}.export.md", id));

            let expected = std::fs::read_to_string(&golden_path)
                .unwrap_or_else(|e| panic!("Failed to read {}: {}", golden_path.display(), e));

            total_compared += 1;
            if got != expected {
                mismatches.push((id.clone(), expected, got));
            }
        }
    }

    assert!(
        total_compared >= 4000,
        "Expected at least 4000 documents compared, got {}",
        total_compared
    );

    let count = mismatches.len();
    if count > 0 {
        let mut msg = format!("{} golden files mismatched:\n", count);
        for (i, (id, expected, got)) in mismatches.iter().take(5).enumerate() {
            msg.push_str(&format!(
                "\n--- Mismatch {} (ID: {}) ---\nExpected:\n{}\nGot:\n{}\n",
                i + 1,
                id,
                expected,
                got
            ));
        }
        panic!("{}", msg);
    }
}
