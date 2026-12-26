use ferrumd_syntax::{Alert, Block, BlockKind, Options, parse};
use proptest::prelude::*;

fn first(source: &str) -> Block {
    parse(source, &Options::all()).children.remove(0)
}

#[test]
fn front_matter_only_at_the_start() {
    let source = "---\ntitle: x\n---\n\ntext\n";
    let block = first(source);
    assert_eq!(block.kind, BlockKind::FrontMatter);
    assert_eq!(block.content(source), "title: x");
    let later = parse("text\n\n---\na\n---\n", &Options::all());
    assert!(
        later
            .children
            .iter()
            .all(|b| b.kind != BlockKind::FrontMatter)
    );
}

#[test]
fn math_block_keeps_its_lines() {
    let source = "$$\na + b\n\n= c\n$$\nafter\n";
    let document = parse(source, &Options::all());
    assert_eq!(document.children[0].kind, BlockKind::MathBlock);
    assert_eq!(document.children[0].content(source), "a + b\n\n= c");
    assert_eq!(document.children[1].kind, BlockKind::Paragraph);
}

#[test]
fn alert_marker_line_is_not_text() {
    let source = "> [!WARNING]\n> careful\n";
    let block = first(source);
    let kind = BlockKind::BlockQuote {
        alert: Some(Alert::Warning),
    };
    assert_eq!(block.kind, kind);
    assert_eq!(block.children[0].content(source), "careful");
}

#[test]
fn footnote_definition_is_a_container() {
    let source = "[^1]: note\n\n    more\n\nafter\n";
    let document = parse(source, &Options::all());
    let note = &document.children[0];
    assert!(matches!(&note.kind, BlockKind::FootnoteDefinition { label } if label == "1"));
    assert_eq!(note.children.len(), 2);
    assert_eq!(document.children[1].content(source), "after");
}

#[test]
fn spans_point_into_the_source() {
    let source = "\u{feff}# Title\r\n\r\n> - [x] **done**\r\n";
    let document = parse(source, &Options::all());
    let heading = &document.children[0];
    assert_eq!(&source[heading.span.clone()], "# Title");
    assert_eq!(heading.content(source), "Title");
    let item = &document.children[1].children[0].children[0];
    assert_eq!(item.kind, BlockKind::ListItem { task: Some(true) });
    assert_eq!(item.children[0].content(source), "**done**");
}

#[test]
fn partially_consumed_tab_pads_code() {
    let source = "- a\n\n\t\tb\n";
    let item = &first(source).children[0];
    assert_eq!(item.children[1].content(source), "  b");
}

#[test]
fn deep_nesting_is_bounded() {
    let source = format!("{}x\n", "> ".repeat(100_000));
    let mut block = first(&source);
    let mut depth = 0;
    while !block.children.is_empty() {
        block = block.children.remove(0);
        depth += 1;
    }
    assert!(depth <= 70, "depth {depth}");
}

fn check(block: &Block, source: &str) {
    assert!(source.get(block.span.clone()).is_some(), "{:?}", block);
    for segment in &block.text {
        assert!(
            source.get(segment.start..segment.end).is_some(),
            "{:?}",
            block
        );
    }
    for child in &block.children {
        assert!(child.first_line >= block.first_line, "{:?}", block);
        assert!(child.last_line <= block.last_line, "{:?}", block);
        check(child, source);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn any_input_parses_with_valid_positions(
        parts in proptest::collection::vec(
            prop_oneof![
                "[ \t\n\r#>*+_`~|:=<!?/$a0-9é.()\\\\-]",
                proptest::sample::select(vec![
                    "- ", "1. ", "> ", "```", "$$", "---", "[a]: /b", "[^1]: ", "[!NOTE]",
                    "| - |", "<!--", "<div>", "\n\n", "[x] ",
                ]).prop_map(str::to_owned),
            ],
            0..60,
        )
    ) {
        let source = parts.concat();
        let document = parse(&source, &Options::all());
        for child in &document.children {
            check(child, &source);
        }
    }
}
