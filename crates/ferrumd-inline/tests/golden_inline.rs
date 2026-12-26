#[path = "support/deviations.rs"]
#[allow(dead_code)]
mod deviations;
#[path = "support/golden.rs"]
#[allow(dead_code)]
mod golden;

use std::path::Path;

use ferrumd_inline::features::InlineFeatures;
use ferrumd_inline::lexer::{ParseOptions, tokenize};
use ferrumd_inline::profiles::InlineProfile;
use golden::{golden_ids, load_golden};
use serde_json::Value;

fn profile_from_name(name: &str) -> InlineProfile {
    match name {
        "paragraph" => InlineProfile::Paragraph,
        "atx-heading" => InlineProfile::AtxHeading,
        "setext-heading" => InlineProfile::SetextHeading,
        "table-cell" => InlineProfile::TableCell,
        "thematic-break" => InlineProfile::ThematicBreak,
        _ => InlineProfile::Inline,
    }
}

/// Feature set per golden profile (see `tools/golden/export.spec.ts`).
fn features_for(profile: &str) -> InlineFeatures {
    let mut features = InlineFeatures {
        cjk_emphasis: true,
        super_sub_script: true,
        footnote: false,
        tex_math_dollars: true,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: false,
    };
    match profile {
        "all-extensions" => {
            features.footnote = true;
            features.tex_math_gfm = true;
            features.tex_math_single_backslash = true;
            features.tex_math_double_backslash = true;
        }
        "gitlab-math" => features.tex_math_gfm = true,
        _ => {}
    }
    features
}

fn run_inline_suite() -> (Vec<deviations::Failure>, usize) {
    let mut failures = Vec::new();
    let mut compared = 0;

    for profile in ["default", "all-extensions", "gitlab-math"] {
        let features = features_for(profile);
        for id in golden_ids(profile, "inline.json") {
            let entries: Value = load_golden(profile, &id, "inline.json");
            let Some(entries) = entries.as_array() else {
                continue;
            };
            compared += 1;
            let mut detail = String::new();
            for entry in entries {
                let text = entry.get("text").and_then(Value::as_str).unwrap_or("");
                let block = entry.get("profile").and_then(Value::as_str).unwrap_or("");
                let options = ParseOptions {
                    profile: profile_from_name(block),
                    labels: None,
                    features: features.clone(),
                };
                let got: Vec<Value> = tokenize(text, &options)
                    .iter()
                    .map(|t| t.to_golden_json(text))
                    .collect();
                let expected = entry.get("tokens").cloned().unwrap_or(Value::Null);
                if Value::Array(got.clone()) != expected {
                    detail = format!(
                        "text {:?} ({}): expected {} got {}",
                        text,
                        block,
                        expected,
                        Value::Array(got)
                    );
                    break;
                }
            }
            if !detail.is_empty() {
                failures.push(deviations::Failure {
                    suite: "G-INLINE".into(),
                    id,
                    profile: profile.to_string(),
                    detail,
                });
            }
        }
    }
    (failures, compared)
}

#[test]
fn golden_inline_matches_deviation_lock() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures/deviations.toml");
    let text = std::fs::read_to_string(&path).expect("Failed to read fixtures/deviations.toml");
    let all = deviations::parse_deviations(&text).expect("Failed to parse deviations.toml");
    let inline: Vec<deviations::Deviation> =
        all.into_iter().filter(|d| d.suite == "G-INLINE").collect();

    let (failures, compared) = run_inline_suite();
    assert!(
        compared >= 4000,
        "Expected at least 4000 documents, got {compared}"
    );

    if let Err(e) = deviations::check_lock(&failures, &inline) {
        let shown: String = e.lines().take(60).collect::<Vec<_>>().join("\n");
        panic!(
            "Deviation lock check failed ({} failures of {}):\n{}",
            failures.len(),
            compared,
            shown
        );
    }
}
