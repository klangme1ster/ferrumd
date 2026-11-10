// Ported from marktext/marktext@a520bef packages/muya/src/state/getTOC.ts (MIT).

use tbd_inline::features::InlineFeatures;
use tbd_inline::lexer::{ParseOptions, tokenize};
use tbd_inline::profiles::InlineProfile;
use tbd_inline::projection::tokens_to_plain_text;
use tbd_inline::refs::Labels;
use tbd_model::tree::{BlockId, Document, NodeKind};

use crate::util::slug::{generate_github_slug, unique_slugs};

#[derive(Debug, Clone, PartialEq)]
pub struct TocItem {
    pub lvl: u64,
    pub content: String,
    pub github_slug: String,
    pub anchor: String,
    pub block_id: BlockId,
}

pub fn toc(doc: &Document, features: &InlineFeatures, labels: &Labels) -> Vec<TocItem> {
    let mut items: Vec<TocItem> = Vec::new();

    for &id in doc.children(None) {
        let node = match doc.get(id) {
            Some(n) => n,
            None => continue,
        };

        let (lvl, text) = match &node.kind {
            NodeKind::AtxHeading(s) => (s.meta.level, &s.text),
            NodeKind::SetextHeading(s) => (s.meta.level, &s.text),
            _ => continue,
        };

        let profile = match node.kind {
            NodeKind::AtxHeading(_) => InlineProfile::AtxHeading,
            NodeKind::SetextHeading(_) => InlineProfile::SetextHeading,
            _ => unreachable!(),
        };

        let tokens = tokenize(
            text,
            &ParseOptions {
                profile,
                labels: Some(labels),
                features: features.clone(),
            },
        );

        let content = tokens_to_plain_text(&tokens, " ").trim().to_string();
        let github_slug = generate_github_slug(&content);

        items.push(TocItem {
            lvl,
            content,
            github_slug,
            anchor: String::new(),
            block_id: id,
        });
    }

    let slugs: Vec<String> = items.iter().map(|i| i.github_slug.clone()).collect();
    let anchors = unique_slugs(&slugs);

    for (item, anchor) in items.iter_mut().zip(anchors) {
        item.anchor = anchor;
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use tbd_model::state::{
        AtxHeadingState, HeadingMeta, SetextHeadingState, State, SyntaxUnderline,
    };
    use tbd_model::state::{BlockQuoteState, ParagraphState};

    fn make_atx(level: u64, text: &str) -> State {
        State::AtxHeading(AtxHeadingState {
            meta: HeadingMeta { level },
            text: text.to_string(),
        })
    }

    fn make_setext(text: &str, underline: &str) -> State {
        State::SetextHeading(SetextHeadingState {
            meta: HeadingMeta { level: 1 },
            syntax: SyntaxUnderline {
                underline: underline.to_string(),
            },
            text: text.to_string(),
        })
    }

    #[test]
    fn toc_atx_basic() {
        let doc = Document::from_states(vec![make_atx(1, "# Hello *World*")]);
        let items = toc(&doc, &InlineFeatures::default(), &Labels::new());
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.lvl, 1);
        assert_eq!(item.content, "Hello World");
        assert_eq!(item.github_slug, "hello-world");
        assert_eq!(item.anchor, "hello-world");
    }

    #[test]
    fn toc_setext_mixed() {
        let doc = Document::from_states(vec![
            make_atx(1, "# ATX"),
            make_setext("Setext", "==="),
        ]);
        let items = toc(&doc, &InlineFeatures::default(), &Labels::new());
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].content, "ATX");
        assert_eq!(items[1].content, "Setext");
    }

    #[test]
    fn toc_duplicate_slugs() {
        let doc = Document::from_states(vec![make_atx(1, "# Same"), make_atx(2, "## Same")]);
        let items = toc(&doc, &InlineFeatures::default(), &Labels::new());
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].github_slug, "same");
        assert_eq!(items[0].anchor, "same");
        assert_eq!(items[1].github_slug, "same");
        assert_eq!(items[1].anchor, "same-1");
    }

    #[test]
    fn toc_cjk() {
        let doc = Document::from_states(vec![make_atx(1, "# 你好 世界")]);
        let items = toc(&doc, &InlineFeatures::default(), &Labels::new());
        assert_eq!(items[0].content, "你好 世界");
        assert_eq!(items[0].github_slug, "你好-世界");
    }

    #[test]
    fn toc_inline_code() {
        let doc = Document::from_states(vec![make_atx(1, "# Use `cargo test`")]);
        let items = toc(&doc, &InlineFeatures::default(), &Labels::new());
        assert_eq!(items[0].content, "Use cargo test");
    }

    #[test]
    fn toc_nested_ignored() {
        let doc = Document::from_states(vec![State::BlockQuote(BlockQuoteState {
            meta: None,
            children: vec![make_atx(1, "# Nested")],
        })]);
        let items = toc(&doc, &InlineFeatures::default(), &Labels::new());
        assert_eq!(items.len(), 0);
    }

    #[test]
    fn toc_paragraph_ignored() {
        let doc = Document::from_states(vec![State::Paragraph(ParagraphState {
            text: "Not a heading".into(),
        })]);
        let items = toc(&doc, &InlineFeatures::default(), &Labels::new());
        assert_eq!(items.len(), 0);
    }

    #[test]
    fn toc_trailing_hashes() {
        let doc = Document::from_states(vec![make_atx(2, "## Foo ##")]);
        let items = toc(&doc, &InlineFeatures::default(), &Labels::new());
        assert_eq!(items[0].content, "Foo");
    }

    #[test]
    fn toc_heading_link() {
        let doc = Document::from_states(vec![make_atx(1, "# [a](/u) b")]);
        let items = toc(&doc, &InlineFeatures::default(), &Labels::new());
        assert_eq!(items[0].content, "a b");
    }

    #[test]
    fn toc_emoji() {
        let doc = Document::from_states(vec![make_atx(1, "# Party 🎉")]);
        let items = toc(&doc, &InlineFeatures::default(), &Labels::new());
        assert_eq!(items[0].content, "Party 🎉");
        // Same as upstream: the emoji is dropped, the space before it becomes a trailing `-`.
        assert_eq!(items[0].github_slug, "party-");
    }
}
