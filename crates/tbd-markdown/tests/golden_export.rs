#[path = "../../../xtask/src/deviations.rs"]
#[allow(dead_code)]
mod deviations;

use std::path::Path;
use tbd_markdown::export::{ExportOptions, ListIndentation, export};
use tbd_model::state::State;
use tbd_model::testing::{golden_ids, load_golden};

fn run_export_suite() -> (Vec<deviations::Failure>, usize) {
    let profiles = ["default", "all-extensions", "gitlab-math"];
    let mut failures = Vec::new();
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

            let expected = match std::fs::read_to_string(&golden_path) {
                Ok(content) => content,
                Err(e) => {
                    failures.push(deviations::Failure {
                        suite: "G-EXPORT".into(),
                        id: id.clone(),
                        profile: profile.to_string(),
                        detail: format!("Failed to read golden file: {}", e),
                    });
                    total_compared += 1;
                    continue;
                }
            };

            total_compared += 1;
            if got != expected {
                let exp_lines: Vec<&str> = expected.lines().collect();
                let got_lines: Vec<&str> = got.lines().collect();
                let mut detail = String::new();
                let max_len = exp_lines.len().max(got_lines.len());
                for i in 0..max_len {
                    let e_line = exp_lines.get(i).unwrap_or(&"");
                    let g_line = got_lines.get(i).unwrap_or(&"");
                    if e_line != g_line {
                        detail.push_str(&format!(
                            "First diff at line {}: expected '{}', got '{}'",
                            i + 1,
                            e_line,
                            g_line
                        ));
                        break;
                    }
                }
                if detail.is_empty() {
                    detail = "Content differs but no line-by-line mismatch found".into();
                }

                failures.push(deviations::Failure {
                    suite: "G-EXPORT".into(),
                    id,
                    profile: profile.to_string(),
                    detail,
                });
            }
        }
    }

    (failures, total_compared)
}

#[test]
fn golden_export_matches_deviation_lock() {
    let deviations_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures/deviations.toml");
    let dev_text =
        std::fs::read_to_string(&deviations_path).expect("Failed to read fixtures/deviations.toml");

    let all_devs =
        deviations::parse_deviations(&dev_text).expect("Failed to parse deviations.toml");
    let export_devs: Vec<deviations::Deviation> = all_devs
        .into_iter()
        .filter(|d| d.suite == "G-EXPORT")
        .collect();

    let (failures, count) = run_export_suite();

    assert!(
        count >= 4000,
        "Expected at least 4000 documents compared, got {}",
        count
    );

    if let Err(e) = deviations::check_lock(&failures, &export_devs) {
        panic!("Deviation lock check failed:\n{}", e);
    }
}

#[test]
fn synthetic_unlisted_failure_reports_diff() {
    let failures = vec![deviations::Failure {
        suite: "G-EXPORT".into(),
        id: "synthetic/test".into(),
        profile: "default".into(),
        detail: "expected 'foo', got 'bar'".into(),
    }];
    let deviations = Vec::<deviations::Deviation>::new();

    let Err(e) = deviations::check_lock(&failures, &deviations) else {
        panic!("expected error")
    };
    assert!(e.contains("unlisted"));
    assert!(e.contains("expected 'foo', got 'bar'"));
}

#[test]
fn synthetic_listed_but_passing_says_remove() {
    let failures = Vec::<deviations::Failure>::new();
    let deviations = vec![deviations::Deviation {
        suite: "G-EXPORT".into(),
        id: "synthetic/test".into(),
        profile: "default".into(),
        reason: "temporary".into(),
        issue: None,
    }];

    let Err(e) = deviations::check_lock(&failures, &deviations) else {
        panic!("expected error")
    };
    assert!(e.contains("remove"));
}
