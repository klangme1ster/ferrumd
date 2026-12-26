// Ported from marktext/marktext@a520bef packages/muya/src/inline/projection.ts (MIT).

use crate::model::Token;

/// The shown text of a token without children.
fn leaf_to_plain_text(token: &Token) -> String {
    match token {
        Token::Text { content, .. }
        | Token::InlineCode { content, .. }
        | Token::InlineDiff { content, .. }
        | Token::InlineMath { content, .. }
        | Token::SuperSubScript { content, .. }
        | Token::FootnoteIdentifier { content, .. }
        | Token::HtmlEscape { content, .. } => content.clone(),
        // Upstream shows the emoji glyph of a known shortcode; there is no emoji table in the
        // port yet, so every shortcode falls back to its raw `:code:` (upstream's fallback).
        Token::Emoji { raw, .. } => raw.clone(),
        Token::Image { attrs, .. } => attrs.alt.clone(),
        Token::ReferenceImage { attrs, .. } => attrs.alt.clone(),
        Token::HtmlTag { content, .. } => content.clone().unwrap_or_default(),
        // `content` is empty; the escaped char is `raw` minus its leading `\`.
        Token::Backlash { raw, .. } => raw.strip_prefix('\\').unwrap_or(raw).to_string(),
        // `<http://x>` / `<foo@bar.com>` show verbatim between the angle brackets.
        Token::AutoLink { raw, .. } => {
            let raw = raw.strip_prefix('<').unwrap_or(raw);
            raw.strip_suffix('>').unwrap_or(raw).to_string()
        }
        Token::AutoLinkExtension { raw, .. } => raw.clone(),
        Token::SoftLineBreak { .. } | Token::HardLineBreak { .. } => " ".to_string(),
        // Begin markers, reference definitions and an atx heading's tail `#`s carry no text.
        _ => String::new(),
    }
}

/// Appends the shown text of `tokens` to `out`.
fn collect(tokens: &[Token], line_break: &str, out: &mut String) {
    for token in tokens {
        if let Some(children) = token.children() {
            collect(children, line_break, out);
            continue;
        }
        match token {
            Token::SoftLineBreak { .. } | Token::HardLineBreak { .. } => out.push_str(line_break),
            _ => out.push_str(&leaf_to_plain_text(token)),
        }
    }
}

/// The reader-facing text of inline tokens with every marker, delimiter, URL and tag dropped.
pub fn tokens_to_plain_text(tokens: &[Token], line_break: &str) -> String {
    let mut out = String::new();
    collect(tokens, line_break, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TokenRange;

    fn text(s: &str) -> Token {
        Token::Text {
            content: s.to_string(),
            raw: s.to_string(),
            range: TokenRange {
                start: 0,
                end: s.len(),
            },
            highlights: None,
        }
    }

    #[test]
    fn projection_nested_children() {
        let strong = Token::Strong {
            marker: "**".to_string(),
            children: vec![text("bold")],
            backlash: String::new(),
            raw: "**bold**".to_string(),
            range: TokenRange { start: 0, end: 8 },
            highlights: None,
        };
        assert_eq!(tokens_to_plain_text(&[text("a "), strong], " "), "a bold");
    }

    #[test]
    fn projection_line_breaks_use_parameter() {
        let soft = Token::SoftLineBreak {
            line_break: "\n".to_string(),
            is_at_end: false,
            raw: "\n".to_string(),
            range: TokenRange { start: 1, end: 2 },
            highlights: None,
        };
        assert_eq!(
            tokens_to_plain_text(&[text("a"), soft, text("b")], "\n"),
            "a\nb"
        );
    }

    #[test]
    fn projection_backlash_and_autolink() {
        let backlash = Token::Backlash {
            marker: "\\".to_string(),
            content: String::new(),
            raw: "\\*".to_string(),
            range: TokenRange { start: 0, end: 2 },
            highlights: None,
        };
        let auto = Token::AutoLink {
            href: Some("http://x".to_string()),
            email: None,
            is_link: true,
            marker: "<".to_string(),
            raw: "<http://x>".to_string(),
            range: TokenRange { start: 2, end: 12 },
            highlights: None,
        };
        assert_eq!(tokens_to_plain_text(&[backlash, auto], " "), "*http://x");
    }
}
