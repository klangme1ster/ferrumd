use ferrumd_inline::features::InlineFeatures;
use ferrumd_inline::lexer::{ParseOptions, tokenize};
use ferrumd_inline::model::{Token, TokenRange};
use ferrumd_inline::profiles::InlineProfile;
use ferrumd_inline::refs::ReferenceDefinitionData;

fn type_name(t: &Token) -> &'static str {
    match t {
        Token::Header { .. } => "header",
        Token::Hr { .. } => "hr",
        Token::CodeFence { .. } => "code_fence",
        Token::MultipleMath { .. } => "multiple_math",
        Token::ReferenceDefinition { .. } => "reference_definition",
        Token::Text { .. } => "text",
        Token::Backlash { .. } => "backlash",
        Token::Strong { .. } => "strong",
        Token::Em { .. } => "em",
        Token::InlineCode { .. } => "inline_code",
        Token::Emoji { .. } => "emoji",
        Token::InlineMath { .. } => "inline_math",
        Token::Del { .. } => "del",
        Token::Mark { .. } => "mark",
        Token::InlineDiff { .. } => "inline_diff",
        Token::SuperSubScript { .. } => "super_sub_script",
        Token::FootnoteIdentifier { .. } => "footnote_identifier",
        Token::Image { .. } => "image",
        Token::Link { .. } => "link",
        Token::ReferenceLink { .. } => "reference_link",
        Token::ReferenceImage { .. } => "reference_image",
        Token::HtmlEscape { .. } => "html_escape",
        Token::AutoLinkExtension { .. } => "auto_link_extension",
        Token::AutoLink { .. } => "auto_link",
        Token::HtmlTag { .. } => "html_tag",
        Token::SoftLineBreak { .. } => "soft_line_break",
        Token::HardLineBreak { .. } => "hard_line_break",
        Token::TailHeader { .. } => "tail_header",
    }
}

// skipped: needs HTML rendering / clipboard / serialization
// skipped: needs performance timing

#[test]
fn reference_link_image_anchor_single_ref_wraps_image() {
    let labels = std::collections::HashMap::from([(
        "ref".to_string(),
        ReferenceDefinitionData {
            href: "https://example.com/dst".to_string(),
            title: "".to_string(),
        },
    )]);
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: Some(&labels),
        features,
    };
    let tokens = tokenize("[![alt](https://example.com/badge.svg)][ref]", &opts);
    assert_eq!(tokens.len(), 1);
    let link = &tokens[0];
    assert_eq!(type_name(link), "reference_link");
    if let Token::ReferenceLink {
        is_full_link,
        label,
        children,
        ..
    } = link
    {
        assert!(*is_full_link);
        assert_eq!(*label, "ref");
        assert_eq!(children.len(), 1);
        let img = &children[0];
        assert_eq!(type_name(img), "image");
        if let Token::Image { attrs, .. } = img {
            assert_eq!(attrs.src, "https://example.com/badge.svg");
            assert_eq!(attrs.alt, "alt");
        } else {
            panic!("expected image");
        }
    } else {
        panic!("expected reference_link");
    }
}

#[test]
fn reference_link_image_anchor_plain_text_ref() {
    let labels = std::collections::HashMap::from([(
        "ref".to_string(),
        ReferenceDefinitionData {
            href: "https://example.com/dst".to_string(),
            title: "".to_string(),
        },
    )]);
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: Some(&labels),
        features,
    };
    let tokens = tokenize("[text][ref]", &opts);
    assert_eq!(tokens.len(), 1);
    let link = &tokens[0];
    assert_eq!(type_name(link), "reference_link");
    if let Token::ReferenceLink { children, .. } = link {
        assert_eq!(children.len(), 1);
        assert_eq!(type_name(&children[0]), "text");
    } else {
        panic!("expected reference_link");
    }
}

#[test]
fn reference_link_image_anchor_undefined_ref_no_link() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    let tokens = tokenize("[![alt](https://example.com/badge.svg)][missing]", &opts);
    assert!(!tokens.iter().any(|t| type_name(t) == "reference_link"));
    assert!(tokens.iter().any(|t| type_name(t) == "image"));
}

#[test]
fn mark_syntax_produces_mark_token_when_enabled() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: true,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    let tokens = tokenize("a ==hi== b", &opts);
    assert_eq!(
        tokens.iter().map(type_name).collect::<Vec<_>>(),
        vec!["text", "mark", "text"]
    );
    if let Token::Mark { marker, range, .. } = &tokens[1] {
        assert_eq!(*marker, "==");
        assert_eq!(*range, TokenRange { start: 2, end: 8 });
    } else {
        panic!("expected mark");
    }
}

#[test]
fn mark_syntax_literal_when_disabled() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    let tokens = tokenize("a ==hi== b", &opts);
    assert_eq!(
        tokens.iter().map(type_name).collect::<Vec<_>>(),
        vec!["text"]
    );
}

#[test]
fn mark_syntax_parses_inline_markdown_inside_span() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: true,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    let tokens = tokenize("==**bold** and `code`==", &opts);
    if let Token::Mark { children, .. } = &tokens[0] {
        assert_eq!(
            children.iter().map(type_name).collect::<Vec<_>>(),
            vec!["strong", "text", "inline_code"]
        );
    } else {
        panic!("expected mark");
    }
}

#[test]
fn mark_syntax_rejects_empty_space_padded_unclosed() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: true,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    assert_eq!(
        tokenize("====", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["text"]
    );
    assert_eq!(
        tokenize("a == b", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["text"]
    );
    assert_eq!(
        tokenize("== x==", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["text"]
    );
    assert_eq!(
        tokenize("==x==", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["mark"]
    );
}

#[test]
fn mark_syntax_does_not_claim_code_span() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: true,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    assert_eq!(
        tokenize("`==x==`", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["inline_code"]
    );
}

#[test]
fn mark_syntax_keeps_even_backslash_run() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: true,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    let tokens = tokenize("==a\\\\==", &opts);
    assert_eq!(
        tokens.iter().map(type_name).collect::<Vec<_>>(),
        vec!["mark"]
    );
    if let Token::Mark { backlash, .. } = &tokens[0] {
        assert_eq!(*backlash, "\\\\");
    } else {
        panic!("expected mark");
    }
    assert_eq!(
        tokens.iter().map(|t| t.raw()).collect::<String>(),
        "==a\\\\=="
    );
}

#[test]
fn mark_syntax_odd_backslash_escaped_closer() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: true,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    let tokens = tokenize("==a\\==", &opts);
    assert_eq!(
        tokens.iter().map(type_name).collect::<Vec<_>>(),
        vec!["text", "backlash", "text"]
    );
    assert_eq!(
        tokens.iter().map(|t| t.raw()).collect::<String>(),
        "==a\\=="
    );
}

#[test]
fn inline_diff_syntax_matches_four_delimiter_forms() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: true,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    for src in ["{+ add +}", "[+ add +]", "{- del -}", "[- del -]"] {
        let tokens = tokenize(src, &opts);
        assert_eq!(tokens.len(), 1);
        if let Token::InlineDiff {
            marker, content, ..
        } = &tokens[0]
        {
            assert_eq!(*marker, &src[..2]);
            assert_eq!(*content, &src[2..src.len() - 2]);
        } else {
            panic!("expected inline_diff");
        }
    }
}

#[test]
fn inline_diff_syntax_literal_when_disabled() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    assert_eq!(
        tokenize("{+ hi +} and [- x -]", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["text"]
    );
}

#[test]
fn inline_diff_syntax_rejects_mixed_wrapping_tags() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: true,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    assert_eq!(
        tokenize("{+ add +]", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["text"]
    );
    assert_eq!(
        tokenize("[+ add +}", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["text"]
    );
    assert_eq!(
        tokenize("{- del -]", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["text"]
    );
}

#[test]
fn inline_diff_syntax_empty_or_whitespace_body_literal() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: true,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    assert_eq!(
        tokenize("{++}", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["text"]
    );
    assert_eq!(
        tokenize("[- -]", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["text"]
    );
    assert_eq!(
        tokenize("{+ +}", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["text"]
    );
}

#[test]
fn inline_diff_syntax_does_not_claim_code_span() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: true,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    assert_eq!(
        tokenize("`{+ x +}`", &opts)
            .iter()
            .map(type_name)
            .collect::<Vec<_>>(),
        vec!["inline_code"]
    );
}

#[test]
fn inline_diff_syntax_does_not_span_line_break() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: true,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    assert!(
        !tokenize("{+ a\nb +}", &opts)
            .iter()
            .any(|t| type_name(t) == "inline_diff")
    );
    let mut opts_off = opts.clone();
    opts_off.features.inline_diff = false;
    assert!(
        !tokenize("{+ a\nb +}", &opts_off)
            .iter()
            .any(|t| type_name(t) == "inline_diff")
    );
}

#[test]
fn bracket_extensions_keeps_formula_atomic_inside_link() {
    let labels = std::collections::HashMap::from([(
        "ref".to_string(),
        ReferenceDefinitionData {
            href: "/target".to_string(),
            title: "".to_string(),
        },
    )]);
    for (option, formula) in [
        ("texMathDollars", "$[x](y)$"),
        ("texMathDollars", "$$[x](y)$$"),
        ("texMathGfm", "$`[x](y)`$"),
        ("texMathSingleBackslash", r"\([x](y)\)"),
        ("texMathSingleBackslash", r"\[[x](y)\]"),
        ("texMathDoubleBackslash", r"\\([x](y)\\)"),
        ("texMathDoubleBackslash", r"\\[[x](y)\\]"),
    ] {
        for tail in ["(/target)", "[ref]"] {
            let source = format!("[see {}]{}", formula, tail);
            let mut features = InlineFeatures {
                cjk_emphasis: false,
                super_sub_script: false,
                footnote: false,
                tex_math_dollars: false,
                tex_math_gfm: false,
                tex_math_single_backslash: false,
                tex_math_double_backslash: false,
                highlight_syntax: false,
                inline_diff: false,
            };
            match option {
                "texMathDollars" => features.tex_math_dollars = true,
                "texMathGfm" => features.tex_math_gfm = true,
                "texMathSingleBackslash" => features.tex_math_single_backslash = true,
                "texMathDoubleBackslash" => features.tex_math_double_backslash = true,
                _ => {}
            }
            let opts = ParseOptions {
                profile: InlineProfile::Inline,
                labels: Some(&labels),
                features,
            };
            let tokens = tokenize(&source, &opts);
            assert_eq!(tokens.len(), 1, "source: {}", source);
            let link_type = type_name(&tokens[0]);
            assert!(
                link_type == "link" || link_type == "reference_link",
                "source: {}, got: {}",
                source,
                link_type
            );
            if let Token::Link { children, .. } | Token::ReferenceLink { children, .. } = &tokens[0]
            {
                assert_eq!(
                    children.iter().map(type_name).collect::<Vec<_>>(),
                    vec!["text", "inline_math"],
                    "source: {}",
                    source
                );
            } else {
                panic!("expected link or reference_link for source: {}", source);
            }
            assert_eq!(
                tokens.iter().map(|t| t.raw()).collect::<String>(),
                source,
                "source: {}",
                source
            );
        }
    }
}

#[test]
fn bracket_extensions_ordinary_commonmark_links_when_math_disabled() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    let tokens = tokenize("[see $[x](y)$](/target)", &opts);
    assert_eq!(
        tokens.iter().map(type_name).collect::<Vec<_>>(),
        vec!["text", "link", "text"]
    );
    if let Token::Link { href, anchor, .. } = &tokens[1] {
        assert_eq!(*href, "y");
        assert_eq!(*anchor, "x");
    } else {
        panic!("expected link");
    }
}

#[test]
fn bracket_extensions_inline_diff_precedence_over_links() {
    let labels = std::collections::HashMap::from([
        (
            "ref".to_string(),
            ReferenceDefinitionData {
                href: "/ref".to_string(),
                title: "".to_string(),
            },
        ),
        (
            "+added".to_string(),
            ReferenceDefinitionData {
                href: "/shortcut".to_string(),
                title: "".to_string(),
            },
        ),
        (
            "-removed".to_string(),
            ReferenceDefinitionData {
                href: "/shortcut".to_string(),
                title: "".to_string(),
            },
        ),
    ]);
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: true,
    };
    for diff in ["[+added+]", "[-removed-]"] {
        for tail in ["(url)", "[ref]", ""] {
            let source = format!("{}{}", diff, tail);
            let opts = ParseOptions {
                profile: InlineProfile::Inline,
                labels: Some(&labels),
                features: features.clone(),
            };
            let tokens = tokenize(&source, &opts);
            if let Token::InlineDiff { raw, .. } = &tokens[0] {
                assert_eq!(*raw, diff);
            } else {
                panic!("expected inline_diff at 0 for source: {}", source);
            }
            let expected_types = match tail {
                "[ref]" => vec!["inline_diff", "reference_link"],
                "" => vec!["inline_diff"],
                _ => vec!["inline_diff", "text"],
            };
            assert_eq!(
                tokens.iter().map(type_name).collect::<Vec<_>>(),
                expected_types,
                "source: {}",
                source
            );
            assert_eq!(
                tokens.iter().map(|t| t.raw()).collect::<String>(),
                source,
                "source: {}",
                source
            );
        }
    }
}

#[test]
fn bracket_extensions_literal_diff_contents_do_not_deactivate_enclosing_link() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: true,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    let tokens = tokenize("[see [+[x](y)+]](/target)", &opts);
    assert_eq!(tokens.len(), 1);
    if let Token::Link { href, children, .. } = &tokens[0] {
        assert_eq!(*href, "/target");
        assert_eq!(children.len(), 2);
        assert_eq!(type_name(&children[0]), "text");
        if let Token::Text { content, .. } = &children[0] {
            assert_eq!(*content, "see ");
        }
        assert_eq!(type_name(&children[1]), "inline_diff");
        if let Token::InlineDiff { content, .. } = &children[1] {
            assert_eq!(*content, "[x](y)");
        }
    } else {
        panic!("expected link");
    }
}

#[test]
fn bracket_extensions_reuses_bracket_positions_nested() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    let source = "before *[outer ![inner *em*](a.png)](/outer)* after";
    let tokens = tokenize(source, &opts);
    if let Token::Em { children, .. } = &tokens[1] {
        assert_eq!(children.len(), 1);
        if let Token::Link {
            href,
            children: link_children,
            ..
        } = &children[0]
        {
            assert_eq!(*href, "/outer");
            assert_eq!(link_children.len(), 2);
            assert_eq!(type_name(&link_children[0]), "text");
            if let Token::Text { content, .. } = &link_children[0] {
                assert_eq!(*content, "outer ");
            }
            assert_eq!(type_name(&link_children[1]), "image");
            if let Token::Image { attrs, range, .. } = &link_children[1] {
                assert_eq!(attrs.alt, "inner em");
                let start_idx = source.find("![").expect("expected ![");
                let end_idx = source.find("](/outer)").expect("expected ](/outer)");
                assert_eq!(range.start, start_idx);
                assert_eq!(range.end, end_idx);
            }
        } else {
            panic!("expected link");
        }
    } else {
        panic!("expected em");
    }
}

#[test]
fn bracket_extensions_recognizes_link_when_inline_diff_disabled() {
    let features = InlineFeatures {
        cjk_emphasis: false,
        super_sub_script: false,
        footnote: false,
        tex_math_dollars: false,
        tex_math_gfm: false,
        tex_math_single_backslash: false,
        tex_math_double_backslash: false,
        highlight_syntax: false,
        inline_diff: false,
    };
    let opts = ParseOptions {
        profile: InlineProfile::Inline,
        labels: None,
        features,
    };
    if let Token::Link { anchor, href, .. } = &tokenize("[+added+](url)", &opts)[0] {
        assert_eq!(*anchor, "+added+");
        assert_eq!(*href, "url");
    } else {
        panic!("expected link");
    }
}
