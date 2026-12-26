// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/consume.ts (MIT).

use std::collections::BTreeMap;

use crate::frame::{ChunkRule, InlineContent, LexState, ParseFrameOptions};
use crate::model::{AltAttrs, Backlash2, ImageAttrs, Token, TokenRange};
use crate::profiles::InlineProfile;
use crate::scan::brackets::{BracketDetail, BracketKind, BracketMatch};
use crate::scan::code_span::{CodeSpanMatch, code_span_content};
use crate::scan::delimiters::DelimiterSpan;
use crate::scan::html_attributes::get_attributes;
use crate::scan::match_at::Match;
use crate::scan::prefix::{BeginRuleKind, PrefixMatch};
use crate::scan::raw_html::{HtmlKind, HtmlMatch};

/// Turns the plain text collected so far into a token.
pub fn push_pending(state: &mut LexState) {
    if state.pending.is_empty() {
        return;
    }
    let mut content_end = state.pending.len();
    if state.top && state.src.is_empty() {
        while content_end > 0
            && state
                .pending
                .as_bytes()
                .get(content_end - 1)
                .is_some_and(|b| *b == b' ' || *b == b'\t')
        {
            content_end -= 1;
        }
    }
    state.tokens.push(Token::Text {
        content: state.pending[..content_end].to_string(),
        raw: state.pending.clone(),
        range: TokenRange {
            start: state.pending_start_pos,
            end: state.pos,
        },
        highlights: None,
    });
    state.pending_start_pos = state.pos;
    state.pending.clear();
}

/// A marker at the start of a block, such as the `#` of a heading.
pub fn consume_prefix(state: &mut LexState, m: &PrefixMatch) {
    match m {
        PrefixMatch::Begin {
            kind,
            raw,
            marker,
            content,
            backlash,
        } => {
            let range = TokenRange {
                start: state.pos,
                end: state.pos + raw.len(),
            };
            let token = match kind {
                BeginRuleKind::Header => Token::Header {
                    marker: marker.clone(),
                    content: content.clone(),
                    backlash: backlash.clone(),
                    raw: raw.clone(),
                    range,
                    highlights: None,
                },
                BeginRuleKind::Hr => Token::Hr {
                    marker: marker.clone(),
                    content: content.clone(),
                    backlash: backlash.clone(),
                    raw: raw.clone(),
                    range,
                    highlights: None,
                },
                BeginRuleKind::CodeFence => Token::CodeFence {
                    marker: marker.clone(),
                    content: content.clone(),
                    backlash: backlash.clone(),
                    raw: raw.clone(),
                    range,
                    highlights: None,
                },
                BeginRuleKind::MultipleMath => Token::MultipleMath {
                    marker: marker.clone(),
                    content: content.clone(),
                    backlash: backlash.clone(),
                    raw: raw.clone(),
                    range,
                    highlights: None,
                },
            };
            state.tokens.push(token);
            state.advance(raw.len());
        }
        PrefixMatch::ReferenceDefinition(p) => {
            let range = TokenRange {
                start: state.pos,
                end: state.pos + p.raw.len(),
            };
            state.tokens.push(Token::ReferenceDefinition {
                left_bracket: p.left_bracket.clone(),
                label: p.label.clone(),
                backlash: p.backlash.clone(),
                right_bracket: p.right_bracket.clone(),
                left_href_marker: p.left_href_marker.clone(),
                href: p.href.clone(),
                right_href_marker: p.right_href_marker.clone(),
                left_title_space: p.left_title_space.clone(),
                title_marker: p.title_marker.clone(),
                title: p.title.clone(),
                right_title_space: p.right_title_space.clone(),
                raw: p.raw.clone(),
                range,
                highlights: None,
            });
            state.advance(p.raw.len());
        }
    }
}

/// Math between `\(` and `\)` or `\[` and `\]`.
pub fn consume_backslash_math(state: &mut LexState, m: &Match) {
    push_pending(state);
    let src = state.src;
    let raw = m.group(0, src).unwrap_or_default();
    let marker = m.group(1, src).unwrap_or_default();
    let content = m.group(2, src).unwrap_or_default();
    let backlash = m.group(3, src).map(str::to_string);
    let len = raw.len();
    state.tokens.push(Token::InlineMath {
        marker: marker.to_string(),
        content: content.to_string(),
        backlash,
        raw: raw.to_string(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + len,
        },
        highlights: None,
    });
    state.advance(len);
}

/// A backslash that escapes the next character.
pub fn consume_backlash(state: &mut LexState, m: &Match) {
    push_pending(state);
    let src = state.src;
    let raw = m.group(1, src).unwrap_or_default();
    let pending_add = m.group(2, src).unwrap_or_default();
    let len = m.group(0, src).map(|s| s.len()).unwrap_or(0);
    state.tokens.push(Token::Backlash {
        marker: raw.to_string(),
        content: String::new(),
        raw: raw.to_string(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + raw.len(),
        },
        highlights: None,
    });
    state.pending.push_str(pending_add);
    state.pending_start_pos = state.pos + raw.len();
    state.advance(len);
}

/// Emphasis, strong emphasis or deleted text, with its content.
pub fn consume_delimiter_span(state: &mut LexState, span: &DelimiterSpan) {
    let length = span.end - span.start;
    if !state.src.is_char_boundary(length) {
        return;
    }
    let raw = &state.src[..length];
    let marker = &raw[..span.marker_length];
    let inner = &raw[span.marker_length..length - span.marker_length];

    let mut backlash_len = 0;
    for b in inner.bytes().rev() {
        if b == b'\\' {
            backlash_len += 1;
        } else {
            break;
        }
    }
    let backlash = inner[inner.len() - backlash_len..].to_string();
    let content = &inner[..inner.len() - backlash_len];

    push_pending(state);
    let children = (state.parse_frame)(
        content,
        &ParseFrameOptions {
            profile: InlineProfile::Inline,
            pos: state.pos + span.marker_length,
            top: false,
            delimiter_spans: state.delimiter_spans.clone(),
            allow_autolinks: Some(state.allow_autolinks),
        },
        &mut *state.context,
    );

    let token = if raw.starts_with('~') {
        Token::Del {
            marker: marker.to_string(),
            children,
            backlash,
            raw: raw.to_string(),
            range: TokenRange {
                start: state.pos,
                end: state.pos + length,
            },
            highlights: None,
        }
    } else if span.marker_length == 2 {
        Token::Strong {
            marker: marker.to_string(),
            children,
            backlash,
            raw: raw.to_string(),
            range: TokenRange {
                start: state.pos,
                end: state.pos + length,
            },
            highlights: None,
        }
    } else {
        Token::Em {
            marker: marker.to_string(),
            children,
            backlash,
            raw: raw.to_string(),
            range: TokenRange {
                start: state.pos,
                end: state.pos + length,
            },
            highlights: None,
        }
    };
    state.tokens.push(token);
    state.advance(length);
}

/// Math, a highlight, a diff or an emoji.
pub fn consume_chunk(state: &mut LexState, rule: ChunkRule, m: &Match) {
    push_pending(state);
    let src = state.src;
    let raw = m.group(0, src).unwrap_or_default();
    let marker = m.group(1, src).unwrap_or_default();
    let content = m.group(2, src).unwrap_or_default();
    let backlash = m.group(3, src).map(str::to_string);
    let len = raw.len();

    if rule == ChunkRule::Mark {
        let children = (state.parse_frame)(
            content,
            &ParseFrameOptions {
                profile: InlineProfile::Inline,
                pos: state.pos + marker.len(),
                top: false,
                delimiter_spans: None,
                allow_autolinks: Some(state.allow_autolinks),
            },
            &mut *state.context,
        );
        state.tokens.push(Token::Mark {
            marker: marker.to_string(),
            children,
            backlash: backlash.unwrap_or_default(),
            raw: raw.to_string(),
            range: TokenRange {
                start: state.pos,
                end: state.pos + len,
            },
            highlights: None,
        });
    } else {
        let token = match rule {
            ChunkRule::InlineMathGfm | ChunkRule::InlineMath => Token::InlineMath {
                marker: marker.to_string(),
                content: content.to_string(),
                backlash,
                raw: raw.to_string(),
                range: TokenRange {
                    start: state.pos,
                    end: state.pos + len,
                },
                highlights: None,
            },
            ChunkRule::InlineDiff => Token::InlineDiff {
                marker: marker.to_string(),
                content: content.to_string(),
                backlash: backlash.unwrap_or_default(),
                raw: raw.to_string(),
                range: TokenRange {
                    start: state.pos,
                    end: state.pos + len,
                },
                highlights: None,
            },
            ChunkRule::Emoji => Token::Emoji {
                marker: marker.to_string(),
                content: content.to_string(),
                backlash,
                raw: raw.to_string(),
                range: TokenRange {
                    start: state.pos,
                    end: state.pos + len,
                },
                highlights: None,
            },
            _ => unreachable!(),
        };
        state.tokens.push(token);
    }
    state.advance(len);
}

/// Superscript or subscript.
pub fn consume_super_sub_script(state: &mut LexState, m: &Match) {
    push_pending(state);
    let src = state.src;
    let raw = m.group(0, src).unwrap_or_default();
    let marker = m.group(1, src).unwrap_or_default();
    let content = m.group(2, src).unwrap_or_default();
    let len = raw.len();
    state.tokens.push(Token::SuperSubScript {
        marker: marker.to_string(),
        content: content.to_string(),
        raw: raw.to_string(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + len,
        },
        highlights: None,
    });
    state.advance(len);
}

/// A reference to a footnote.
pub fn consume_footnote(state: &mut LexState, m: &Match) {
    push_pending(state);
    let src = state.src;
    let raw = m.group(0, src).unwrap_or_default();
    let marker = m.group(1, src).unwrap_or_default();
    let content = m.group(2, src).unwrap_or_default();
    let len = raw.len();
    state.tokens.push(Token::FootnoteIdentifier {
        marker: marker.to_string(),
        content: content.to_string(),
        raw: raw.to_string(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + len,
        },
        highlights: None,
    });
    state.advance(len);
}

/// An image; its description is parsed later.
pub fn consume_image(state: &mut LexState, m: &BracketMatch) {
    push_pending(state);
    let raw = m.raw.clone();
    let range = TokenRange {
        start: state.pos,
        end: state.pos + raw.len(),
    };

    let token = match m.kind {
        BracketKind::Image => {
            if let BracketDetail::Inline {
                src_and_title,
                tail,
            } = &m.detail
            {
                Token::Image {
                    marker: "![".to_string(),
                    src_and_title: src_and_title.clone(),
                    attrs: ImageAttrs {
                        src: tail.src.clone(),
                        title: tail.title.clone(),
                        alt: String::new(),
                        extra: BTreeMap::new(),
                    },
                    src: tail.src.clone(),
                    title: tail.title.clone(),
                    alt: m.alt.clone(),
                    backlash: Backlash2 {
                        first: m.backlash_first.clone(),
                        second: m.backlash_second.clone(),
                    },
                    raw: raw.clone(),
                    range,
                    highlights: None,
                }
            } else {
                return;
            }
        }
        BracketKind::ReferenceImage => {
            if let BracketDetail::Reference {
                label,
                is_full_link,
            } = &m.detail
            {
                Token::ReferenceImage {
                    attrs: AltAttrs { alt: String::new() },
                    is_full_link: *is_full_link,
                    alt: m.alt.clone(),
                    backlash: Backlash2 {
                        first: m.backlash_first.clone(),
                        second: m.backlash_second.clone(),
                    },
                    label: label.clone(),
                    raw: raw.clone(),
                    range,
                    highlights: None,
                }
            } else {
                return;
            }
        }
        _ => return,
    };

    state.tokens.push(token);
    state.context.inline_contents.push(InlineContent {
        source: m.description.clone(),
        position: state.pos + 2,
        token_start: state.pos,
        is_html: false,
    });
    state.advance(raw.len());
}

/// A link with its text.
pub fn consume_link(state: &mut LexState, m: &BracketMatch) {
    let children = (state.parse_frame)(
        &m.description,
        &ParseFrameOptions {
            profile: InlineProfile::Inline,
            pos: state.pos + 1,
            top: false,
            delimiter_spans: None,
            allow_autolinks: Some(false),
        },
        &mut *state.context,
    );

    push_pending(state);

    let raw = m.raw.clone();
    let range = TokenRange {
        start: state.pos,
        end: state.pos + raw.len(),
    };

    let token = match &m.detail {
        BracketDetail::Inline {
            src_and_title,
            tail,
        } => Token::Link {
            marker: "[".to_string(),
            href_and_title: format!("{}{}", src_and_title, m.backlash_second),
            href: tail.src.clone(),
            title: tail.title.clone(),
            anchor: m.description.clone(),
            children,
            backlash: Backlash2 {
                first: String::new(),
                second: String::new(),
            },
            raw: raw.clone(),
            range,
            highlights: None,
        },
        BracketDetail::Reference {
            label,
            is_full_link,
        } => Token::ReferenceLink {
            is_full_link: *is_full_link,
            anchor: m.description.clone(),
            backlash: Backlash2 {
                first: String::new(),
                second: String::new(),
            },
            label: label.clone(),
            children,
            raw: raw.clone(),
            range,
            highlights: None,
        },
    };

    state.tokens.push(token);
    state.advance(raw.len());
}

/// A link or image, inline or with a definition.
pub fn consume_bracket(state: &mut LexState, m: &BracketMatch) {
    if matches!(m.kind, BracketKind::Image | BracketKind::ReferenceImage) {
        consume_image(state, m);
    } else {
        consume_link(state, m);
    }
}

/// A character reference such as `&amp;`.
pub fn consume_html_escape(state: &mut LexState, raw: &str, content: &str) {
    push_pending(state);
    let len = raw.len();
    state.tokens.push(Token::HtmlEscape {
        escape_character: raw.to_string(),
        content: content.to_string(),
        raw: raw.to_string(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + len,
        },
        highlights: None,
    });
    state.advance(len);
}

/// A bare web or mail address.
pub fn consume_auto_link_extension(state: &mut LexState, m: &Match) {
    push_pending(state);
    let src = state.src;
    let raw = m.group(0, src).unwrap_or_default();
    let www = m.group(1, src).map(str::to_string);
    let url = m.group(2, src).map(str::to_string);
    let email = m.group(3, src).map(str::to_string);
    let len = raw.len();

    let link_type = if www.is_some() {
        "www"
    } else if url.is_some() {
        "url"
    } else {
        "email"
    };

    state.tokens.push(Token::AutoLinkExtension {
        www,
        url,
        email,
        link_type: link_type.to_string(),
        raw: raw.to_string(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + len,
        },
        highlights: None,
    });
    state.advance(len);
}

/// An address in angle brackets.
pub fn consume_auto_link(state: &mut LexState, m: &Match) {
    push_pending(state);
    let src = state.src;
    let raw = m.group(0, src).unwrap_or_default();
    let href = m.group(1, src).map(str::to_string);
    let email = m.group(2, src).map(str::to_string);
    let len = raw.len();

    state.tokens.push(Token::AutoLink {
        is_link: href.as_ref().is_some_and(|h| !h.is_empty()),
        href,
        email,
        marker: "<".to_string(),
        raw: raw.to_string(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + len,
        },
        highlights: None,
    });
    state.advance(len);
}

/// An HTML tag, with its content if it is closed; the content is parsed later.
pub fn consume_html_tag(state: &mut LexState, html: &HtmlMatch) {
    push_pending(state);
    let raw = html.raw.clone();
    let len = raw.len();
    let range = TokenRange {
        start: state.pos,
        end: state.pos + len,
    };

    let attrs = if matches!(html.kind, HtmlKind::Tag) {
        get_attributes(&html.open_tag)
            .into_iter()
            .map(|(k, v)| (k, Some(v)))
            .collect()
    } else {
        BTreeMap::new()
    };

    state.tokens.push(Token::HtmlTag {
        kind: Some(html.kind.as_str().to_string()),
        tag: html.tag.clone(),
        open_tag: html.open_tag.clone(),
        attrs,
        close_tag: html.close_tag.clone(),
        content: html.content.clone(),
        children: Some(Vec::new()),
        raw,
        range,
        highlights: None,
    });

    if let Some(content) = &html.content
        && !content.is_empty()
    {
        state.context.inline_contents.push(InlineContent {
            source: content.clone(),
            position: state.pos + html.open_tag.len(),
            token_start: state.pos,
            is_html: true,
        });
    }

    state.advance(len);
}

/// A line break that is shown as a space.
pub fn consume_soft_line_break(state: &mut LexState, m: &Match) {
    push_pending(state);
    let src = state.src;
    let raw = m.group(0, src).unwrap_or_default();
    let line_break = m.group(1, src).unwrap_or_default();
    let len = raw.len();

    state.tokens.push(Token::SoftLineBreak {
        line_break: line_break.to_string(),
        is_at_end: state.src.len() == len,
        raw: raw.to_string(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + len,
        },
        highlights: None,
    });
    state.advance(len);
}

/// A line break that is kept.
pub fn consume_hard_line_break(state: &mut LexState, m: &Match) {
    push_pending(state);
    let src = state.src;
    let raw = m.group(0, src).unwrap_or_default();
    let marker = m.group(1, src).unwrap_or_default();
    let line_break = m.group(2, src).unwrap_or_default();
    let leading_spaces = m.group(3, src).unwrap_or_default();
    let len = raw.len();

    state.tokens.push(Token::HardLineBreak {
        marker: marker.to_string(),
        line_break: line_break.to_string(),
        leading_spaces: leading_spaces.to_string(),
        is_at_end: state.src.len() == len,
        raw: raw.to_string(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + len,
        },
        highlights: None,
    });
    state.advance(len);
}

/// The closing `#` characters of a heading.
pub fn consume_tail_header(state: &mut LexState, m: &Match) {
    push_pending(state);
    let src = state.src;
    let marker = m.group(1, src).unwrap_or_default();
    let len = marker.len();

    state.tokens.push(Token::TailHeader {
        marker: marker.to_string(),
        raw: marker.to_string(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + len,
        },
        highlights: None,
    });
    state.advance(len);
}

/// A code span, or backticks without a partner as text.
pub fn consume_backtick_run(state: &mut LexState, m: &CodeSpanMatch) {
    if !m.closed {
        if state.pending.is_empty() {
            state.pending_start_pos = state.pos;
        }
        let marker_len = m.marker_length;
        if marker_len > state.src.len() {
            return;
        }
        state.pending.push_str(&state.src[..marker_len]);
        state.advance(marker_len);
        return;
    }

    let local_pos = state.pos.saturating_sub(state.window.offset);
    let length = m.end.saturating_sub(local_pos);
    if length > state.src.len() {
        return;
    }
    let raw = &state.src[..length];
    let marker_length = m.marker_length;
    if marker_length > length {
        return;
    }
    let inner = &raw[marker_length..length - marker_length];
    let (content, leading, trailing) = code_span_content(inner);

    push_pending(state);
    let content_range_start = state.pos + marker_length + leading;
    let content_range_end = state.pos + length - marker_length - trailing;

    state.tokens.push(Token::InlineCode {
        raw: raw.to_string(),
        marker: raw[..marker_length].to_string(),
        content,
        content_range: Some(TokenRange {
            start: content_range_start,
            end: content_range_end,
        }),
        backlash: String::new(),
        range: TokenRange {
            start: state.pos,
            end: state.pos + length,
        },
        highlights: None,
    });
    state.advance(length);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::InlineFeatures;
    use crate::frame::{LexContext, LexState, ParseFrameOptions};
    use crate::model::Token;
    use crate::profiles::InlineProfile;
    use crate::refs::{Labels, ReferenceDefinitionData};
    use crate::rules;
    use crate::scan::brackets::BracketScanner;
    use crate::scan::code_span::CodeSpanScanner;
    use crate::scan::match_at::match_at;

    fn dummy_parse_frame<'s, 'c, 'r>(
        source: &'s str,
        options: &ParseFrameOptions,
        _ctx: &'c mut LexContext<'r>,
    ) -> Vec<Token> {
        let len = source.len();
        vec![Token::Text {
            content: source.to_string(),
            raw: source.to_string(),
            range: TokenRange {
                start: options.pos,
                end: options.pos + len,
            },
            highlights: None,
        }]
    }

    macro_rules! make_state {
        ($state:ident, $source:expr) => {
            let labels = Labels::new();
            let features = InlineFeatures::default();
            let mut ctx = LexContext::new($source, 0, &labels, &features);
            let mut $state = LexState::new(
                dummy_parse_frame,
                &mut ctx,
                $source,
                &ParseFrameOptions {
                    profile: InlineProfile::Inline,
                    pos: 0,
                    top: true,
                    delimiter_spans: None,
                    allow_autolinks: None,
                },
            );
        };
    }

    #[test]
    fn consume_push_pending_trims_at_end() {
        make_state!(state, "a  ");
        state.pending = "a  ".to_string();
        state.pending_start_pos = 0;
        state.src = "";
        state.pos = 3;
        push_pending(&mut state);
        assert_eq!(state.tokens.len(), 1);
        if let Token::Text {
            content,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(content, "a");
            assert_eq!(raw, "a  ");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 3);
        } else {
            panic!("Expected Text token");
        }
        assert!(state.pending.is_empty());
    }

    #[test]
    fn consume_prefix_header() {
        make_state!(state, "# heading");
        let prefix = PrefixMatch::Begin {
            kind: BeginRuleKind::Header,
            raw: "# heading".to_string(),
            marker: "# ".to_string(),
            content: " ".to_string(),
            backlash: String::new(),
        };
        consume_prefix(&mut state, &prefix);
        assert_eq!(state.tokens.len(), 1);
        if let Token::Header {
            marker,
            content,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, "# ");
            assert_eq!(content, " ");
            assert_eq!(raw, "# heading");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 9);
        } else {
            panic!("Expected Header token");
        }
    }

    #[test]
    fn consume_backslash_math_token() {
        let source = "\\(x\\)";
        make_state!(state, source);
        let m = match_at(&rules::INLINE_MATH_SINGLE_BACKSLASH, source, 0).expect("match");
        consume_backslash_math(&mut state, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::InlineMath {
            marker,
            content,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, "\\(");
            assert_eq!(content, "x");
            assert_eq!(raw, "\\(x\\)");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 5);
        } else {
            panic!("Expected InlineMath token");
        }
    }

    #[test]
    fn consume_backlash_token() {
        let source = "\\*a";
        make_state!(state, source);
        let m = match_at(&rules::BACKLASH, source, 0).expect("match");
        consume_backlash(&mut state, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::Backlash {
            marker, raw, range, ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, "\\");
            assert_eq!(raw, "\\");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 1);
        } else {
            panic!("Expected Backlash token");
        }
        assert_eq!(state.pending, "*");
        assert_eq!(state.pending_start_pos, 1);
    }

    #[test]
    fn consume_delimiter_span_em() {
        let source = "*a*";
        make_state!(state, source);
        let span = DelimiterSpan {
            start: 0,
            end: 3,
            marker_length: 1,
        };
        consume_delimiter_span(&mut state, &span);
        assert_eq!(state.tokens.len(), 1);
        if let Token::Em {
            marker,
            children,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, "*");
            assert_eq!(raw, "*a*");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 3);
            assert_eq!(children.len(), 1);
        } else {
            panic!("Expected Em token");
        }
    }

    #[test]
    fn consume_delimiter_span_strong() {
        let source = "**a**";
        make_state!(state, source);
        let span = DelimiterSpan {
            start: 0,
            end: 5,
            marker_length: 2,
        };
        consume_delimiter_span(&mut state, &span);
        assert_eq!(state.tokens.len(), 1);
        if let Token::Strong {
            marker,
            children,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, "**");
            assert_eq!(raw, "**a**");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 5);
            assert_eq!(children.len(), 1);
        } else {
            panic!("Expected Strong token");
        }
    }

    #[test]
    fn consume_delimiter_span_del() {
        let source = "~~a~~";
        make_state!(state, source);
        let span = DelimiterSpan {
            start: 0,
            end: 5,
            marker_length: 2,
        };
        consume_delimiter_span(&mut state, &span);
        assert_eq!(state.tokens.len(), 1);
        if let Token::Del {
            marker,
            children,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, "~~");
            assert_eq!(raw, "~~a~~");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 5);
            assert_eq!(children.len(), 1);
        } else {
            panic!("Expected Del token");
        }
    }

    #[test]
    fn consume_chunk_mark() {
        let source = "==a==";
        make_state!(state, source);
        let m = match_at(&rules::MARK, source, 0).expect("match");
        consume_chunk(&mut state, ChunkRule::Mark, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::Mark {
            marker,
            children,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, "==");
            assert_eq!(raw, "==a==");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 5);
            assert_eq!(children.len(), 1);
        } else {
            panic!("Expected Mark token");
        }
    }

    #[test]
    fn consume_chunk_emoji() {
        let source = ":smile:";
        make_state!(state, source);
        let m = match_at(&rules::EMOJI, source, 0).expect("match");
        consume_chunk(&mut state, ChunkRule::Emoji, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::Emoji {
            marker,
            content,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, ":");
            assert_eq!(content, "smile");
            assert_eq!(raw, ":smile:");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 7);
        } else {
            panic!("Expected Emoji token");
        }
    }

    #[test]
    fn consume_super_sub_script_token() {
        let source = "^a^";
        make_state!(state, source);
        let m = match_at(&rules::SUPERSCRIPT, source, 0).expect("match");
        consume_super_sub_script(&mut state, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::SuperSubScript {
            marker,
            content,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, "^");
            assert_eq!(content, "a");
            assert_eq!(raw, "^a^");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 3);
        } else {
            panic!("Expected SuperSubScript token");
        }
    }

    #[test]
    fn consume_footnote_token() {
        let source = "[^1]";
        make_state!(state, source);
        let m = match_at(&rules::FOOTNOTE_IDENTIFIER, source, 0).expect("match");
        consume_footnote(&mut state, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::FootnoteIdentifier {
            marker,
            content,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, "[^");
            assert_eq!(content, "1");
            assert_eq!(raw, "[^1]");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 4);
        } else {
            panic!("Expected FootnoteIdentifier token");
        }
    }

    #[test]
    fn consume_image_inline() {
        make_state!(state, "![a](/u \"t\")");
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(state.src, &labels);
        let Some(m) = scanner.read(0, usize::MAX) else {
            panic!("should match")
        };
        consume_image(&mut state, m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::Image {
            attrs,
            src: _,
            title,
            alt,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(attrs.src, "/u");
            assert_eq!(title, "t");
            assert_eq!(alt, "a");
            assert_eq!(attrs.alt, "");
            assert_eq!(raw, "![a](/u \"t\")");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 12);
        } else {
            panic!("Expected Image token");
        }
        let Some(inline) = state.context.inline_contents.first() else {
            panic!("expected inline content")
        };
        assert_eq!(inline.source, "a");
        assert_eq!(inline.position, 2);
        assert_eq!(inline.token_start, 0);
        assert!(!inline.is_html);
    }

    #[test]
    fn consume_link_inline() {
        make_state!(state, "[a](/u)");
        let labels = Labels::new();
        let scanner = BracketScanner::with_defaults(state.src, &labels);
        let Some(m) = scanner.read(0, usize::MAX) else {
            panic!("should match")
        };
        consume_link(&mut state, m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::Link {
            href,
            children,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(href, "/u");
            assert_eq!(raw, "[a](/u)");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 7);
            assert_eq!(children.len(), 1);
            if let Token::Text { range: cr, .. } = &children[0] {
                assert_eq!(cr.start, 1);
            }
        } else {
            panic!("Expected Link token");
        }
    }

    #[test]
    fn consume_link_reference() {
        let mut labels = Labels::new();
        labels.insert(
            "ref".to_string(),
            ReferenceDefinitionData {
                href: "/target".to_string(),
                title: "".to_string(),
            },
        );
        make_state!(state, "[a][ref]");
        let scanner = BracketScanner::with_defaults(state.src, &labels);
        let Some(m) = scanner.read(0, usize::MAX) else {
            panic!("should match")
        };
        consume_link(&mut state, m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::ReferenceLink {
            label,
            is_full_link,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(label, "ref");
            assert!(*is_full_link);
            assert_eq!(raw, "[a][ref]");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 8);
        } else {
            panic!("Expected ReferenceLink token");
        }
    }

    #[test]
    fn consume_html_escape_token() {
        make_state!(state, "&amp;");
        consume_html_escape(&mut state, "&amp;", "&");
        assert_eq!(state.tokens.len(), 1);
        if let Token::HtmlEscape {
            escape_character,
            content,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(escape_character, "&amp;");
            assert_eq!(content, "&");
            assert_eq!(raw, "&amp;");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 5);
        } else {
            panic!("Expected HtmlEscape token");
        }
    }

    #[test]
    fn consume_auto_link_extension_token() {
        make_state!(state, "www.example.com");
        let m = match_at(&rules::AUTO_LINK_EXTENSION, state.src, 0).expect("match");
        consume_auto_link_extension(&mut state, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::AutoLinkExtension {
            www,
            url,
            email,
            link_type,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(www.as_deref(), Some("www.example.com"));
            assert!(url.is_none());
            assert!(email.is_none());
            assert_eq!(link_type, "www");
            assert_eq!(raw, "www.example.com");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 15);
        } else {
            panic!("Expected AutoLinkExtension token");
        }
    }

    #[test]
    fn consume_auto_link_token() {
        make_state!(state, "<http://a.b>");
        let m = match_at(&rules::AUTO_LINK, state.src, 0).expect("match");
        consume_auto_link(&mut state, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::AutoLink {
            href,
            email,
            is_link,
            marker,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(href.as_deref(), Some("http://a.b"));
            assert!(email.is_none());
            assert!(*is_link);
            assert_eq!(marker, "<");
            assert_eq!(raw, "<http://a.b>");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 12);
        } else {
            panic!("Expected AutoLink token");
        }
    }

    #[test]
    fn consume_html_tag_token() {
        make_state!(state, "<b>x</b>");
        let html = HtmlMatch {
            raw: "<b>x</b>".to_string(),
            tag: "b".to_string(),
            kind: HtmlKind::Tag,
            open_tag: "<b>".to_string(),
            close_tag: Some("</b>".to_string()),
            content: Some("x".to_string()),
        };
        consume_html_tag(&mut state, &html);
        assert_eq!(state.tokens.len(), 1);
        if let Token::HtmlTag {
            kind,
            tag,
            open_tag,
            attrs: _,
            close_tag,
            content,
            children,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(kind.as_deref(), Some("tag"));
            assert_eq!(tag, "b");
            assert_eq!(open_tag, "<b>");
            assert_eq!(close_tag.as_deref(), Some("</b>"));
            assert_eq!(content.as_deref(), Some("x"));
            assert!(children.is_some());
            assert_eq!(raw, "<b>x</b>");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 8);
        } else {
            panic!("Expected HtmlTag token");
        }
        let Some(inline) = state.context.inline_contents.first() else {
            panic!("expected inline content")
        };
        assert_eq!(inline.source, "x");
        assert_eq!(inline.position, 3);
        assert!(inline.is_html);
    }

    #[test]
    fn consume_soft_line_break_token() {
        make_state!(state, "\nfoo");
        let m = match_at(&rules::SOFT_LINE_BREAK, state.src, 0).expect("match");
        consume_soft_line_break(&mut state, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::SoftLineBreak {
            line_break,
            is_at_end,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(line_break, "\n");
            assert!(!*is_at_end);
            assert_eq!(raw, "\n");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 1);
        } else {
            panic!("Expected SoftLineBreak token");
        }
    }

    #[test]
    fn consume_hard_line_break_token() {
        make_state!(state, "  \nfoo");
        let m = match_at(&rules::HARD_LINE_BREAK, state.src, 0).expect("match");
        consume_hard_line_break(&mut state, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::HardLineBreak {
            marker,
            line_break,
            leading_spaces,
            is_at_end,
            raw,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, "  ");
            assert_eq!(line_break, "\n");
            assert_eq!(leading_spaces, "");
            assert!(!*is_at_end);
            assert_eq!(raw, "  \n");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 3);
        } else {
            panic!("Expected HardLineBreak token");
        }
    }

    #[test]
    fn consume_tail_header_token() {
        make_state!(state, " ###");
        let m = match_at(&rules::TAIL_HEADER, state.src, 0).expect("match");
        consume_tail_header(&mut state, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::TailHeader {
            marker, raw, range, ..
        } = &state.tokens[0]
        {
            assert_eq!(marker, " ###");
            assert_eq!(raw, " ###");
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 4);
        } else {
            panic!("Expected TailHeader token");
        }
    }

    #[test]
    fn consume_backtick_run_closed() {
        make_state!(state, "`a`");
        let scanner = CodeSpanScanner::new(state.src);
        let Some(m) = scanner.read(0) else {
            panic!("should match")
        };
        consume_backtick_run(&mut state, &m);
        assert_eq!(state.tokens.len(), 1);
        if let Token::InlineCode {
            raw,
            marker,
            content,
            content_range,
            backlash,
            range,
            ..
        } = &state.tokens[0]
        {
            assert_eq!(raw, "`a`");
            assert_eq!(marker, "`");
            assert_eq!(content, "a");
            assert_eq!(backlash, "");
            if let Some(cr) = content_range {
                assert_eq!(cr.start, 1);
                assert_eq!(cr.end, 2);
            } else {
                panic!("expected content_range");
            }
            assert_eq!(range.start, 0);
            assert_eq!(range.end, 3);
        } else {
            panic!("Expected InlineCode token");
        }
    }

    #[test]
    fn consume_backtick_run_unclosed() {
        make_state!(state, "`a ");
        let scanner = CodeSpanScanner::new(state.src);
        let Some(m) = scanner.read(0) else {
            panic!("should match")
        };
        assert!(!m.closed);
        consume_backtick_run(&mut state, &m);
        assert_eq!(state.tokens.len(), 0);
        assert_eq!(state.pending, "`");
        assert_eq!(state.pending_start_pos, 0);
    }
}
