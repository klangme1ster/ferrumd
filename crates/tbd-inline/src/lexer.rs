// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/lexer.ts (MIT).

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use crate::consume::{
    consume_auto_link, consume_auto_link_extension, consume_backlash, consume_backslash_math,
    consume_backtick_run, consume_bracket, consume_chunk, consume_delimiter_span, consume_footnote,
    consume_hard_line_break, consume_html_escape, consume_html_tag, consume_prefix,
    consume_soft_line_break, consume_super_sub_script, consume_tail_header, push_pending,
};
use crate::features::InlineFeatures;
use crate::frame::{ChunkRule, LexContext, LexState, ParseFrameOptions};
use crate::markdown_escape::decode_character_reference;
use crate::model::Token;
use crate::profiles::{InlineProfile, block_profile};
use crate::projection::tokens_to_plain_text;
use crate::refs::Labels;
use crate::rules::{
    AUTO_LINK, AUTO_LINK_EXTENSION, BACKLASH, EMOJI, HARD_LINE_BREAK, HTML_ESCAPE, MARK, Rule,
    SOFT_LINE_BREAK, TAIL_HEADER, inline_rules,
};
use crate::scan::atomic_extension::{AtomicRule, match_extension};
use crate::scan::auto_link::match_extended_auto_link;
use crate::scan::code_span::{CodeSpanMatch, CodeSpanReader};
use crate::scan::delimiters::scan_delimiter_spans_with;
use crate::scan::match_at::{Match, match_at};
use crate::scan::precedence::lower_priority;
use crate::scan::prefix::match_prefix;

/// What [`tokenize`] needs to know besides the text.
#[derive(Debug, Clone)]
pub struct ParseOptions<'a> {
    pub profile: InlineProfile,
    /// Link definitions of the document.
    pub labels: Option<&'a Labels>,
    pub features: InlineFeatures,
}

/// Inline rules that may be overridden by an emoji shortcode (upstream `emojiValidateRules`).
static EMOJI_VALIDATE_RULES: LazyLock<Vec<(&'static str, &'static Rule)>> = LazyLock::new(|| {
    const EXCLUDE_KEYS: [&str; 6] = [
        "tail_header",
        "backlash",
        "superscript",
        "subscript",
        "footnote_identifier",
        "inline_diff",
    ];
    inline_rules()
        .into_iter()
        .filter(|(name, _)| !EXCLUDE_KEYS.contains(name))
        .collect()
});

/// Whether backslashes cancel each other out, so that the next character is not escaped.
fn is_length_even(s: Option<&str>) -> bool {
    s.map_or(0, str::len).is_multiple_of(2)
}

/// Frame-local index of the cursor (upstream `state.window.local(state.pos)`).
fn local_pos(state: &LexState) -> usize {
    state.pos.saturating_sub(state.window.offset)
}

/// The code span reader window of this frame, in root-local coordinates.
fn code_span_at(state: &LexState, local: usize) -> Option<CodeSpanMatch> {
    let root = state.context.window.offset;
    let start = state.window.offset.saturating_sub(root);
    let end = state.window.end().saturating_sub(root);
    state.context.code_spans.view(start, end).read(local)
}

/// Math with backslash delimiters at the cursor.
fn match_backslash_math(state: &LexState) -> Option<Match> {
    let features = state.context.options;
    if !features.tex_math_single_backslash && !features.tex_math_double_backslash {
        return None;
    }
    [
        AtomicRule::InlineMathDoubleBackslash,
        AtomicRule::DisplayMathDoubleBackslash,
        AtomicRule::InlineMathSingleBackslash,
        AtomicRule::DisplayMathSingleBackslash,
    ]
    .iter()
    .find_map(|rule| match_extension(rule, state.src, 0, features, state.pos))
}

/// The first rule for math, highlights, diffs and emoji that applies at the cursor.
fn match_chunk(state: &mut LexState) -> Option<(ChunkRule, Match)> {
    let features = state.context.options;
    for rule in [
        ChunkRule::InlineMathGfm,
        ChunkRule::Mark,
        ChunkRule::InlineDiff,
        ChunkRule::Emoji,
        ChunkRule::InlineMath,
    ] {
        if rule == ChunkRule::Mark && !features.highlight_syntax {
            continue;
        }
        let to = match rule {
            ChunkRule::Mark if state.no_mark_closer => None,
            ChunkRule::Mark => {
                let found = match_at(&MARK, state.src, 0);
                // What could close a later opener would have closed this one.
                let opens = state
                    .src
                    .strip_prefix("==")
                    .is_some_and(|rest| rest.starts_with(|c: char| !c.is_whitespace()));
                state.no_mark_closer = found.is_none() && opens;
                found
            }
            ChunkRule::Emoji => match_at(&EMOJI, state.src, 0),
            ChunkRule::InlineMathGfm => match_extension(
                &AtomicRule::InlineMathGfm,
                state.src,
                0,
                features,
                state.pos,
            ),
            ChunkRule::InlineDiff => {
                match_extension(&AtomicRule::InlineDiff, state.src, 0, features, state.pos)
            }
            ChunkRule::InlineMath => {
                match_extension(&AtomicRule::InlineMath, state.src, 0, features, state.pos)
            }
        };
        let Some(to) = to else { continue };
        if !is_length_even(to.group(3, state.src)) {
            continue;
        }
        if rule == ChunkRule::Emoji {
            // An emoji opener must sit at a word boundary: a ":" glued to a preceding
            // letter/digit (e.g. the colons in "12:00-14:00") is not a shortcode (#1677).
            let local = local_pos(state);
            let source = state.window.source;
            let prev_is_word = local
                .checked_sub(1)
                .and_then(|i| source.as_bytes().get(i))
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
            let raw_len = to.len().unwrap_or(0);
            let reader = state.context.code_spans.view(
                state
                    .window
                    .offset
                    .saturating_sub(state.context.window.offset),
                state
                    .window
                    .end()
                    .saturating_sub(state.context.window.offset),
            );
            if prev_is_word
                || !lower_priority(
                    source,
                    local + raw_len,
                    &EMOJI_VALIDATE_RULES,
                    local,
                    Some(&reader),
                )
            {
                return None;
            }
        }
        return Some((rule, to));
    }
    None
}

/// Superscript or subscript at the cursor.
fn match_super_sub_script(state: &LexState) -> Option<Match> {
    let features = state.context.options;
    match_extension(&AtomicRule::Superscript, state.src, 0, features, state.pos)
        .or_else(|| match_extension(&AtomicRule::Subscript, state.src, 0, features, state.pos))
}

/// A footnote reference at the cursor.
fn match_footnote(state: &LexState) -> Option<Match> {
    match_extension(
        &AtomicRule::FootnoteIdentifier,
        state.src,
        0,
        state.context.options,
        state.pos,
    )
}

/// A character reference at the start of `src`: as written and decoded.
fn match_html_escape(src: &str) -> Option<(String, String)> {
    if !src.starts_with('&') {
        return None;
    }
    let m = match_at(&HTML_ESCAPE, src, 0)?;
    let raw = m.group(0, src)?.to_string();
    let content = decode_character_reference(&raw);
    if content == raw {
        None
    } else {
        Some((raw, content))
    }
}

/// A bare address at the cursor.
fn match_auto_link_extension(state: &LexState) -> Option<Match> {
    let local = local_pos(state);
    let m = match_extended_auto_link(
        &AUTO_LINK_EXTENSION,
        state.window.source,
        local,
        state.allow_autolinks,
    )?;
    // Groups refer to the whole window source; rebase them onto `state.src`.
    Some(Match {
        groups: m
            .groups
            .into_iter()
            .map(|g| g.map(|(s, e)| (s.saturating_sub(local), e.saturating_sub(local))))
            .collect(),
    })
}

/// The closing `#` characters of a heading at the cursor.
fn match_tail_header(state: &LexState) -> Option<Match> {
    if !state.top || !matches!(state.tokens.first(), Some(Token::Header { .. })) {
        return None;
    }
    // For an empty ATX body, the opening token already consumed the separator.
    let after_opening = state.tokens.len() == 1 && state.pending.is_empty();
    match_at(&TAIL_HEADER, state.src, 0).or_else(|| {
        if !after_opening {
            return None;
        }
        let hashes = state.src.bytes().take_while(|b| *b == b'#').count();
        let rest = state.src.get(hashes..)?;
        if hashes > 0 && rest.bytes().all(|b| b.is_ascii_whitespace() || b == 0x0B) {
            Some(Match {
                groups: vec![
                    Some((0, state.src.len())),
                    Some((0, hashes)),
                    Some((hashes, state.src.len())),
                ],
            })
        } else {
            None
        }
    })
}

/// Adds a character to the pending plain text.
fn consume_plain_char(state: &mut LexState) {
    let Some(ch) = state.src.chars().next() else {
        return;
    };
    if state.pending.is_empty() {
        state.pending_start_pos = state.pos;
    }
    state.pending.push(ch);
    state.advance(ch.len_utf8());
}

/// The main loop. The order of the rules decides which one wins.
fn consume_inline_source(state: &mut LexState) {
    let source = state.window.source;
    let may_autolink = state.allow_autolinks
        && (source.contains("www.")
            || source.contains("http")
            || source.contains("ftp://")
            || source.contains('@'));
    while !state.src.is_empty() {
        let first = state.src.as_bytes()[0];

        if first == b'`' {
            match code_span_at(state, local_pos(state)) {
                Some(code) => consume_backtick_run(state, &code),
                None => consume_plain_char(state),
            }
            continue;
        }

        // Enabled square-bracket extensions own their markers before link consumption.
        // (The first-byte guards below only skip rules that cannot match; they do not change behavior.)
        if matches!(first, b':' | b'$' | b'=' | b'{' | b'[')
            && let Some((rule, to)) = match_chunk(state)
        {
            consume_chunk(state, rule, &to);
            continue;
        }

        let bracket = state
            .context
            .brackets
            .read(state.pos, state.window.end())
            .cloned();
        if let Some(bracket) = bracket {
            consume_bracket(state, &bracket);
            continue;
        }

        if let Some((raw, content)) = match_html_escape(state.src) {
            consume_html_escape(state, &raw, &content);
            continue;
        }

        if first == b'\\' {
            if let Some(to) = match_backslash_math(state) {
                consume_backslash_math(state, &to);
                continue;
            }
            if let Some(to) = match_at(&BACKLASH, state.src, 0) {
                consume_backlash(state, &to);
                continue;
            }
        }

        if matches!(first, b'*' | b'_' | b'~') {
            if state.delimiter_spans.is_none() {
                let root = state.context.window.offset;
                let view = state.context.code_spans.view(
                    state.window.offset.saturating_sub(root),
                    state.window.end().saturating_sub(root),
                );
                let brackets = Rc::clone(&state.context.brackets);
                let spans = scan_delimiter_spans_with(
                    state.window.source,
                    state.window.offset,
                    state.context.options,
                    state.allow_autolinks,
                    Some(&view as &dyn CodeSpanReader),
                    &brackets,
                );
                state.delimiter_spans = Some(Arc::new(spans));
            }
            let span = state
                .delimiter_spans
                .as_ref()
                .and_then(|spans| spans.get(&state.pos))
                .copied();
            if let Some(span) = span {
                consume_delimiter_span(state, &span);
                continue;
            }
        }

        if matches!(first, b'^' | b'~')
            && let Some(to) = match_super_sub_script(state)
        {
            consume_super_sub_script(state, &to);
            continue;
        }
        if first == b'['
            && let Some(to) = match_footnote(state)
        {
            consume_footnote(state, &to);
            continue;
        }
        if may_autolink && let Some(to) = match_auto_link_extension(state) {
            consume_auto_link_extension(state, &to);
            continue;
        }
        if first == b'<'
            && let Some(to) = match_at(&AUTO_LINK, state.src, 0)
        {
            consume_auto_link(state, &to);
            continue;
        }
        if let Some(to) = match_tail_header(state) {
            consume_tail_header(state, &to);
            continue;
        }

        if first == b'<' {
            let root = state.context.window.offset;
            let start = state.pos.saturating_sub(root);
            let end = state.window.end().saturating_sub(root);
            if let Some(html) = state.context.html_tags.read(start, end) {
                consume_html_tag(state, &html);
                continue;
            }
        }

        if matches!(first, b' ' | b'\t' | b'\\')
            && let Some(to) = match_at(&HARD_LINE_BREAK, state.src, 0)
        {
            consume_hard_line_break(state, &to);
            continue;
        }
        if matches!(first, b' ' | b'\t' | b'\n')
            && let Some(to) = match_at(&SOFT_LINE_BREAK, state.src, 0)
        {
            consume_soft_line_break(state, &to);
            continue;
        }

        consume_plain_char(state);
    }

    push_pending(state);
}

/// Upstream `parseInlineFrame` for a frame that shares an existing context.
pub fn parse_inline_frame(
    src: &str,
    options: &ParseFrameOptions,
    context: &mut LexContext<'_>,
) -> Vec<Token> {
    let mut state = LexState::new(parse_inline_frame, context, src, options);

    if state.pos == 0 {
        let profile = block_profile(options.profile);
        if let Some(prefix) = match_prefix(state.src, &profile, state.context.options) {
            consume_prefix(&mut state, &prefix);
        }
    }

    consume_inline_source(&mut state);
    state.tokens
}

/// Puts image descriptions and HTML contents that were parsed later into their tokens.
fn fill_deferred(
    tokens: &mut [Token],
    alts: &HashMap<usize, String>,
    children: &mut HashMap<usize, Vec<Token>>,
) {
    for token in tokens.iter_mut() {
        match token {
            Token::Image { attrs, range, .. } => {
                if let Some(alt) = alts.get(&range.start) {
                    attrs.alt = alt.clone();
                }
            }
            Token::ReferenceImage { attrs, range, .. } => {
                if let Some(alt) = alts.get(&range.start) {
                    attrs.alt = alt.clone();
                }
            }
            Token::HtmlTag {
                range,
                children: slot,
                ..
            } => {
                if let Some(resolved) = children.remove(&range.start) {
                    *slot = Some(resolved);
                }
            }
            _ => {}
        }
        if let Some(inner) = token.children_mut() {
            fill_deferred(inner, alts, children);
        }
    }
}

/// Upstream `resolveInlineContents`: parses the queued image descriptions and HTML contents and
/// writes the results back (`attrs.alt` for images, `children` for HTML elements).
fn resolve_inline_contents(context: &mut LexContext<'_>, root: &mut [Token]) {
    let mut results: Vec<Vec<Token>> = Vec::new();
    // The queue grows while it is processed (nested images/HTML).
    let mut i = 0;
    while i < context.inline_contents.len() {
        let content = context.inline_contents[i].clone();
        let tokens = parse_inline_frame(
            &content.source,
            &ParseFrameOptions {
                profile: InlineProfile::Inline,
                pos: content.position,
                top: false,
                delimiter_spans: None,
                allow_autolinks: Some(false),
            },
            context,
        );
        results.push(tokens);
        i += 1;
    }

    let mut alts: HashMap<usize, String> = HashMap::new();
    let mut children: HashMap<usize, Vec<Token>> = HashMap::new();
    // Later entries are nested in earlier ones, so resolve back to front.
    for (content, mut tokens) in context.inline_contents.iter().zip(results).rev() {
        fill_deferred(&mut tokens, &alts, &mut children);
        if content.is_html {
            children.insert(content.token_start, tokens);
        } else {
            alts.insert(content.token_start, tokens_to_plain_text(&tokens, "\n"));
        }
    }
    fill_deferred(root, &alts, &mut children);
}

/// Upstream `tokenizer` (without search highlights).
pub fn tokenize(src: &str, options: &ParseOptions) -> Vec<Token> {
    let empty = Labels::new();
    let labels = options.labels.unwrap_or(&empty);
    let mut context = LexContext::new(src, 0, labels, &options.features);
    let mut tokens = parse_inline_frame(
        src,
        &ParseFrameOptions {
            profile: options.profile,
            pos: 0,
            top: true,
            delimiter_spans: None,
            allow_autolinks: None,
        },
        &mut context,
    );
    resolve_inline_contents(&mut context, &mut tokens);
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_options() -> ParseOptions<'static> {
        ParseOptions {
            profile: InlineProfile::Paragraph,
            labels: None,
            features: InlineFeatures::default(),
        }
    }

    fn types(tokens: &[Token]) -> Vec<&'static str> {
        tokens
            .iter()
            .map(|t| match t {
                Token::Text { .. } => "text",
                Token::Em { .. } => "em",
                Token::Strong { .. } => "strong",
                Token::InlineCode { .. } => "inline_code",
                Token::Link { .. } => "link",
                Token::Image { .. } => "image",
                Token::SoftLineBreak { .. } => "soft_line_break",
                Token::HtmlTag { .. } => "html_tag",
                Token::Header { .. } => "header",
                Token::Backlash { .. } => "backlash",
                _ => "other",
            })
            .collect()
    }

    #[test]
    fn unclosed_markers_take_linear_time() {
        let options = ParseOptions {
            features: InlineFeatures {
                highlight_syntax: true,
                ..InlineFeatures::default()
            },
            ..default_options()
        };
        let started = std::time::Instant::now();
        for unit in ["[a](", "==a ", "<b>"] {
            tokenize(&unit.repeat(40_000 / unit.len()), &options);
        }
        // Far above what is needed even on a busy machine, far below quadratic time.
        assert!(started.elapsed().as_secs() < 10);
    }

    #[test]
    fn lexer_plain_text() {
        let tokens = tokenize("hello", &default_options());
        assert_eq!(types(&tokens), ["text"]);
    }

    #[test]
    fn lexer_emphasis_and_code() {
        let tokens = tokenize("a *b* `c`", &default_options());
        assert_eq!(types(&tokens), ["text", "em", "text", "inline_code"]);
    }

    #[test]
    fn lexer_strong_nested() {
        let tokens = tokenize("**a *b***", &default_options());
        assert_eq!(types(&tokens), ["strong"]);
    }

    #[test]
    fn lexer_link_and_image_alt() {
        let tokens = tokenize("[a](/u) ![x *y*](/i)", &default_options());
        assert_eq!(types(&tokens), ["link", "text", "image"]);
        if let Token::Image { attrs, alt, .. } = &tokens[2] {
            assert_eq!(attrs.alt, "x y");
            assert_eq!(alt, "x *y*");
        } else {
            panic!("expected image");
        }
    }

    #[test]
    fn lexer_header_prefix() {
        let options = ParseOptions {
            profile: InlineProfile::AtxHeading,
            ..default_options()
        };
        let tokens = tokenize("# Foo", &options);
        assert_eq!(types(&tokens), ["header", "text"]);
    }

    #[test]
    fn lexer_soft_line_break() {
        let tokens = tokenize("a\nb", &default_options());
        assert_eq!(types(&tokens), ["text", "soft_line_break", "text"]);
    }

    #[test]
    fn lexer_html_children() {
        let tokens = tokenize("<b>x</b>", &default_options());
        assert_eq!(types(&tokens), ["html_tag"]);
        if let Token::HtmlTag { children, .. } = &tokens[0] {
            assert_eq!(children.as_ref().map(Vec::len), Some(1));
        } else {
            panic!("expected html tag");
        }
    }

    #[test]
    fn lexer_backlash_escape() {
        let tokens = tokenize("\\*a", &default_options());
        assert_eq!(types(&tokens), ["backlash", "text"]);
    }

    #[test]
    fn lexer_non_ascii_ranges() {
        let tokens = tokenize("é *😀*", &default_options());
        assert_eq!(types(&tokens), ["text", "em"]);
        assert_eq!(tokens[1].range().start, 3);
    }

    #[test]
    fn lexer_mark_syntax_needs_option() {
        let plain = tokenize("==a==", &default_options());
        assert_eq!(types(&plain), ["text"]);
        let options = ParseOptions {
            features: InlineFeatures {
                highlight_syntax: true,
                ..InlineFeatures::default()
            },
            ..default_options()
        };
        let tokens = tokenize("==a==", &options);
        assert!(matches!(tokens.as_slice(), [Token::Mark { .. }]));
    }

    #[test]
    fn lexer_emoji_word_boundary() {
        let tokens = tokenize("12:00-14:00 :smile:", &default_options());
        assert!(matches!(tokens.last(), Some(Token::Emoji { .. })));
        assert_eq!(
            tokens
                .iter()
                .filter(|t| matches!(t, Token::Emoji { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn lexer_hard_line_break() {
        let tokens = tokenize("a  \nb", &default_options());
        assert!(matches!(tokens[1], Token::HardLineBreak { .. }));
        let tokens = tokenize("a\\\nb", &default_options());
        assert!(matches!(tokens[1], Token::HardLineBreak { .. }));
    }

    #[test]
    fn lexer_tex_math_dollars() {
        let tokens = tokenize("a $x^2$ b", &default_options());
        assert!(tokens.iter().any(|t| matches!(t, Token::InlineMath { .. })));
    }

    #[test]
    fn lexer_large_input_terminates() {
        let src = "*a* ".repeat(5000);
        let tokens = tokenize(&src, &default_options());
        assert!(tokens.len() >= 5000);
    }
}

#[cfg(test)]
mod perf_probe {
    use super::*;

    #[test]
    #[ignore]
    fn lexer_perf_probe() {
        let opts = ParseOptions {
            profile: InlineProfile::Paragraph,
            labels: None,
            features: InlineFeatures::default(),
        };
        for src in [
            "The quick brown fox jumps over the lazy dog. ".repeat(222),
            "*a* ".repeat(2500),
            "plain `code` and [link](/u) and **strong** text. ".repeat(200),
        ] {
            let t = std::time::Instant::now();
            let n = tokenize(&src, &opts).len();
            eprintln!("len {} tokens {} took {:?}", src.len(), n, t.elapsed());
        }
    }
}
