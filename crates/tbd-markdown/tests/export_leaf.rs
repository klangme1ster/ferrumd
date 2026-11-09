use std::path::Path;
use tbd_markdown::{ExportOptions, ListIndentation, export};
use tbd_model::state::State;

fn contains_container(state: &State) -> bool {
    match state {
        State::BlockQuote(_)
        | State::GithubAlert(_)
        | State::OrderList(_)
        | State::BulletList(_)
        | State::Table(_)
        | State::TaskList(_)
        | State::TaskListItem(_)
        | State::ListItem(_)
        | State::TableRow(_)
        | State::Footnote(_) => true,
        State::Paragraph(_)
        | State::AtxHeading(_)
        | State::SetextHeading(_)
        | State::ThematicBreak(_)
        | State::CodeBlock(_)
        | State::HtmlBlock(_)
        | State::LinkReferenceDefinition(_)
        | State::MathBlock(_)
        | State::Frontmatter(_)
        | State::Diagram(_)
        | State::TableCell(_) => false,
    }
}

fn has_container_recursive(states: &[State]) -> bool {
    for s in states {
        if contains_container(s) {
            return true;
        }
        if let Some(children) = s.children()
            && has_container_recursive(children)
        {
            return true;
        }
    }
    false
}

#[test]
fn leaf_goldens_match() {
    let profiles = ["default", "all-extensions", "gitlab-math"];
    let base_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut compared = 0;
    let mut failures: Vec<(String, String)> = Vec::new();

    for profile in profiles {
        let ids = tbd_model::testing::golden_ids(profile, "state.json");
        for id in &ids {
            let states = tbd_model::testing::load_golden::<Vec<State>>(profile, id, "state.json");

            if has_container_recursive(&states) {
                continue;
            }

            compared += 1;
            let opts = ExportOptions {
                list_indentation: ListIndentation::Number(1),
                fancy_lists: profile == "all-extensions",
            };
            let result = export(&states, &opts);

            let golden_path =
                base_dir.join(format!("fixtures/golden/{}/{}.export.md", profile, id));
            let golden = std::fs::read_to_string(&golden_path)
                .unwrap_or_else(|e| panic!("missing golden {:?}: {}", golden_path, e));

            if result != golden {
                failures.push((
                    id.to_string(),
                    format!("Expected:\n{}\n\nGot:\n{}", golden, result),
                ));
            }
        }
    }

    assert!(
        compared >= 1500,
        "Expected at least 1500 leaf-only documents, found {}",
        compared
    );

    if !failures.is_empty() {
        let mut msg = format!("{} failures:\n", failures.len());
        for (i, (id, diff)) in failures.iter().take(5).enumerate() {
            msg.push_str(&format!("\n--- Failure {} ({}):\n{}\n", i + 1, id, diff));
        }
        panic!("{}", msg);
    }
}

#[test]
fn code_fence_longer_than_content_backticks() {
    let state = State::CodeBlock(tbd_model::state::CodeBlockState {
        meta: tbd_model::state::CodeBlockMeta {
            type_: "fenced".to_string(),
            lang: "".to_string(),
            fence_length: Some(3),
            fence_char: Some('`'),
        },
        text: "````\nline\n".to_string(),
    });
    let opts = ExportOptions::default();
    let result = export(&[state], &opts);
    assert!(
        result.contains("`````"),
        "Fence should be 5 backticks, got:\n{}",
        result
    );
}

#[test]
fn tilde_fence_preserved() {
    let state = State::CodeBlock(tbd_model::state::CodeBlockState {
        meta: tbd_model::state::CodeBlockMeta {
            type_: "fenced".to_string(),
            lang: "".to_string(),
            fence_length: Some(3),
            fence_char: Some('~'),
        },
        text: "line\n".to_string(),
    });
    let opts = ExportOptions::default();
    let result = export(&[state], &opts);
    assert!(
        result.starts_with("~~~\n"),
        "Should use tilde fence, got:\n{}",
        result
    );
}

#[test]
fn indented_code_block() {
    let state = State::CodeBlock(tbd_model::state::CodeBlockState {
        meta: tbd_model::state::CodeBlockMeta {
            type_: "indented".to_string(),
            lang: "".to_string(),
            fence_length: None,
            fence_char: None,
        },
        text: "line".to_string(),
    });
    let opts = ExportOptions::default();
    let result = export(&[state], &opts);
    assert_eq!(
        result, "    line\n",
        "Indented code should have 4 spaces, got:\n{}",
        result
    );
}

#[test]
fn setext_level2_underline_preserved() {
    let state = State::SetextHeading(tbd_model::state::SetextHeadingState {
        meta: tbd_model::state::HeadingMeta { level: 2 },
        syntax: tbd_model::state::SyntaxUnderline {
            underline: "===".to_string(),
        },
        text: "Title\n".to_string(),
    });
    let opts = ExportOptions::default();
    let result = export(&[state], &opts);
    assert!(
        result.ends_with("===\n"),
        "Should preserve setext underline, got:\n{}",
        result
    );
}

#[test]
fn frontmatter_toml_plus_delimiters() {
    let state = State::Frontmatter(tbd_model::state::FrontmatterState {
        meta: tbd_model::state::FrontmatterMeta {
            lang: "toml".to_string(),
            style: "".to_string(),
        },
        text: "key = \"value\"\n".to_string(),
    });
    let opts = ExportOptions::default();
    let result = export(&[state], &opts);
    assert!(
        result.starts_with("+++\n") && result.ends_with("+++\n"),
        "Should use +++ delimiters, got:\n{}",
        result
    );
}

#[test]
fn math_block_gfm_style() {
    let state = State::MathBlock(tbd_model::state::MathBlockState {
        meta: tbd_model::state::MathMeta {
            math_style: "gfm".to_string(),
        },
        text: "x + y\n".to_string(),
    });
    let opts = ExportOptions::default();
    let result = export(&[state], &opts);
    assert!(
        result.starts_with("```math\n") && result.ends_with("```\n"),
        "Should use ```math fence, got:\n{}",
        result
    );
}

#[test]
fn diagram_mermaid() {
    let state = State::Diagram(tbd_model::state::DiagramState {
        meta: tbd_model::state::DiagramMeta {
            lang: "".to_string(),
            type_: "mermaid".to_string(),
        },
        text: "graph TD\n".to_string(),
    });
    let opts = ExportOptions::default();
    let result = export(&[state], &opts);
    assert!(
        result.starts_with("```mermaid\n") && result.ends_with("```\n"),
        "Should use diagram fence, got:\n{}",
        result
    );
}
