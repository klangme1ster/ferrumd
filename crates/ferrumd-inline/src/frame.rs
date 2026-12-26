// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/frame.ts (MIT).

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::features::InlineFeatures;
use crate::model::Token;
use crate::profiles::InlineProfile;
use crate::refs::Labels;
use crate::scan::brackets::BracketScanner;
use crate::scan::code_span::CodeSpanScanner;
use crate::scan::delimiters::DelimiterSpan;
use crate::scan::raw_html::HtmlTagScanner;
use crate::scan::source_window::SourceWindow;

/// Emphasis spans by the absolute offset of their opening marker.
pub type DelimiterSpans = Arc<HashMap<usize, DelimiterSpan>>;

/// Deferred inline content of an image description or an HTML element.
///
/// Upstream keeps a reference to the (mutable) token. Rust tokens are plain values moved into
/// their parent, so the token is identified by its unique absolute `range.start` instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineContent {
    pub source: String,
    /// Absolute offset of `source`.
    pub position: usize,
    pub token_start: usize,
    /// `true` for an `html_tag` token (children are set), `false` for images (`attrs.alt` is set).
    pub is_html: bool,
}

/// Per-parse scanners shared by the root frame and all child frames.
pub struct LexContext<'r> {
    pub window: SourceWindow<'r>,
    pub code_spans: CodeSpanScanner<'r>,
    pub brackets: Rc<BracketScanner<'r>>,
    pub html_tags: HtmlTagScanner<'r>,
    pub labels: &'r Labels,
    pub options: &'r InlineFeatures,
    // One root-owned queue keeps unbounded HTML/image nesting off the call stack.
    pub inline_contents: Vec<InlineContent>,
}

impl<'r> LexContext<'r> {
    /// Upstream `createLexContext`.
    pub fn new(
        source: &'r str,
        offset: usize,
        labels: &'r Labels,
        options: &'r InlineFeatures,
    ) -> Self {
        let code_spans = CodeSpanScanner::new(source);
        let brackets = Rc::new(BracketScanner::new(
            source,
            labels,
            &code_spans,
            options,
            offset,
        ));
        let protected = Rc::clone(&brackets);
        let html_tags = HtmlTagScanner::new(
            source,
            Box::new(move |index| {
                protected
                    .protected_end(index + offset)
                    .saturating_sub(offset)
            }),
        );
        LexContext {
            window: SourceWindow { source, offset },
            code_spans,
            brackets,
            html_tags,
            labels,
            options,
            inline_contents: Vec::new(),
        }
    }
}

/// How a frame, the inline content of one element, is parsed.
pub struct ParseFrameOptions {
    pub profile: InlineProfile,
    /// Absolute offset of the source.
    pub pos: usize,
    /// Not inside a link; addresses are only recognized here.
    pub top: bool,
    /// Emphasis the parent has found already.
    pub delimiter_spans: Option<DelimiterSpans>,
    /// `None` means "same as `top`" (upstream default).
    pub allow_autolinks: Option<bool>,
}

/// Parses `source` as a child frame of an existing context (upstream `parseFrame` with `parentContext`).
pub type ParseFrameFn = for<'s, 'c, 'r> fn(
    source: &'s str,
    options: &ParseFrameOptions,
    context: &'c mut LexContext<'r>,
) -> Vec<Token>;

/// Mutable cursor + accumulator threaded through every inline-rule handler.
/// `src`/`pos` advance as input is consumed; `pending`/`pending_start_pos`
/// accumulate plain text between matched tokens; `tokens` collects the output.
pub struct LexState<'s, 'c, 'r> {
    pub parse_frame: ParseFrameFn,
    pub context: &'c mut LexContext<'r>,
    /// The whole source of this frame.
    pub window: SourceWindow<'s>,
    /// What is left to read.
    pub src: &'s str,
    /// Absolute offset of `src`.
    pub pos: usize,
    pub pending: String,
    pub pending_start_pos: usize,
    pub tokens: Vec<Token>,
    pub delimiter_spans: Option<DelimiterSpans>,
    pub top: bool,
    pub allow_autolinks: bool,
    /// No `==` can close a highlight in the rest of this frame.
    pub no_mark_closer: bool,
}

impl<'s, 'c, 'r> LexState<'s, 'c, 'r> {
    /// Starts at the beginning of `src`.
    pub fn new(
        parse_frame: ParseFrameFn,
        context: &'c mut LexContext<'r>,
        src: &'s str,
        options: &ParseFrameOptions,
    ) -> Self {
        LexState {
            parse_frame,
            context,
            window: SourceWindow {
                source: src,
                offset: options.pos,
            },
            src,
            pos: options.pos,
            pending: String::new(),
            pending_start_pos: options.pos,
            tokens: Vec::new(),
            delimiter_spans: options.delimiter_spans.clone(),
            top: options.top,
            allow_autolinks: options.allow_autolinks.unwrap_or(options.top),
            no_mark_closer: false,
        }
    }

    /// Advances the cursor by `len` bytes (`src = src.substring(len); pos += len`).
    pub fn advance(&mut self, len: usize) {
        self.src = self.src.get(len..).unwrap_or("");
        self.pos += len;
    }
}

/// Rules that produce a "chunk" token (upstream `IChunkMatch`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkRule {
    InlineMathGfm,
    Mark,
    InlineDiff,
    Emoji,
    InlineMath,
}
