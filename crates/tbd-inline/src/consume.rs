// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/consume.ts (MIT).

use crate::frame::{ChunkRule, LexState, ParseFrameOptions};
use crate::model::{Token, TokenRange};
use crate::profiles::InlineProfile;
use crate::scan::delimiters::DelimiterSpan;
use crate::scan::match_at::Match;
use crate::scan::prefix::{BeginRuleKind, PrefixMatch};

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
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::InlineFeatures;
    use crate::frame::{LexContext, LexState, ParseFrameOptions};
    use crate::model::Token;
    use crate::profiles::InlineProfile;
    use crate::refs::Labels;
    use crate::rules;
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
}
