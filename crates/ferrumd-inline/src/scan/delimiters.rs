// Ported from marktext/marktext@a520bef packages/muya/src/utils/delimiters.ts (MIT).
// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/delimiters.ts (MIT).

use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

use crate::features::InlineFeatures;
use crate::refs::Labels;
use crate::rules;
use crate::scan::atomic_extension::atomic_extension_length;
use crate::scan::auto_link::match_extended_auto_link;
use crate::scan::brackets::BracketScanner;
use crate::scan::code_span::{CodeSpanReader, CodeSpanScanner};
use crate::scan::match_at::match_at;

/// A pair of emphasis markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelimiterSpan {
    pub start: usize,
    pub end: usize,
    pub marker_length: usize,
}

/// Equal emphasis characters in a row.
#[derive(Debug, Clone)]
pub struct DelimiterRun {
    pub ch: char,
    pub length: usize,
    /// First character not used yet.
    pub left: usize,
    /// Behind the last character not used yet.
    pub right: usize,
    pub can_open: bool,
    pub can_close: bool,
}

/// Punctuation as the CommonMark rules for emphasis define it.
static UNICODE_PUNCTUATION: LazyLock<Regex> = LazyLock::new(|| match Regex::new(r"[\p{P}\p{S}]") {
    Ok(r) => r,
    Err(e) => panic!("Failed to compile UNICODE_PUNCTUATION regex: {}", e),
});

/// White space as the CommonMark rules for emphasis define it.
static UNICODE_WHITESPACE: LazyLock<Regex> =
    LazyLock::new(|| match Regex::new(r"[\p{Zs}\t\n\f\r]") {
        Ok(r) => r,
        Err(e) => panic!("Failed to compile UNICODE_WHITESPACE regex: {}", e),
    });

/// Characters of scripts that are written without spaces.
static CJK_CHARACTER: LazyLock<Regex> = LazyLock::new(|| {
    match Regex::new(
        r"[\x{3040}-\x{30FF}\x{3400}-\x{4DBF}\x{4E00}-\x{9FFF}\x{F900}-\x{FAFF}\x{AC00}-\x{D7AF}\x{FF66}-\x{FF9D}\x{20000}-\x{2FFFF}]",
    ) {
        Ok(r) => r,
        Err(e) => panic!("Failed to compile CJK_CHARACTER regex: {}", e),
    }
});

/// See `UNICODE_PUNCTUATION`.
fn is_punct(c: char) -> bool {
    UNICODE_PUNCTUATION.is_match(&c.to_string())
}

/// See `UNICODE_WHITESPACE`.
fn is_ws(c: char) -> bool {
    UNICODE_WHITESPACE.is_match(&c.to_string())
}

/// See `CJK_CHARACTER`.
fn is_cjk(c: char) -> bool {
    CJK_CHARACTER.is_match(&c.to_string())
}

/// Whether a run can open and close emphasis, judged by its neighbours.
pub fn delimiter_flanking(ch: char, before: char, after: char, cjk_emphasis: bool) -> (bool, bool) {
    let before_ws = is_ws(before);
    let after_ws = is_ws(after);
    let before_punct = is_punct(before);
    let after_punct = is_punct(after);
    let before_boundary = before_ws || before_punct || (cjk_emphasis && is_cjk(before));
    let after_boundary = after_ws || after_punct || (cjk_emphasis && is_cjk(after));
    let left_flanking = !after_ws && (!after_punct || before_boundary);
    let right_flanking = !before_ws && (!before_punct || after_boundary);
    let can_open = left_flanking && (ch != '_' || before_boundary);
    let can_close = right_flanking && (ch != '_' || after_boundary);
    (can_open, can_close)
}

/// The character that ends at `i`.
pub fn code_point_before(s: &str, i: usize) -> Option<char> {
    if i == 0 {
        return None;
    }
    s.get(..i).and_then(|p| p.chars().next_back())
}

/// The character that starts at `i`.
pub fn code_point_char_at(s: &str, i: usize) -> Option<char> {
    if i >= s.len() {
        return None;
    }
    s.get(i..).and_then(|p| p.chars().next())
}

/// Whether the run closes a label in Chinese or Japanese text, which has no space behind it.
pub fn is_cjk_label_closer(src: &str, start: usize, end: usize) -> bool {
    if src.as_bytes().get(start) != Some(&b'*') {
        return false;
    }
    if (end as isize - start as isize) != 2 {
        return false;
    }

    let Some(colon) = code_point_before(src, start) else {
        return false;
    };
    if colon != '：' {
        return false;
    }
    let Some(prev) = start
        .checked_sub(colon.len_utf8())
        .and_then(|i| code_point_before(src, i))
    else {
        return false;
    };
    if !is_cjk(prev) {
        return false;
    }

    if !code_point_char_at(src, end).is_some_and(|c| c.is_ascii_alphanumeric()) {
        return false;
    }

    true
}

/// The characters of a run that are not used yet.
fn remaining_length(run: &DelimiterRun) -> usize {
    run.right - run.left
}

/// The rule of three of CommonMark, which keeps `*a**b*` from pairing wrongly.
fn violates_rule_of_three(opener: &DelimiterRun, closer: &DelimiterRun) -> bool {
    if !opener.can_close && !closer.can_open {
        return false;
    }
    if !(opener.length + closer.length).is_multiple_of(3) {
        return false;
    }
    !opener.length.is_multiple_of(3) || !closer.length.is_multiple_of(3)
}

/// Whether the two runs belong together.
fn can_pair(opener: &DelimiterRun, closer: &DelimiterRun) -> bool {
    opener.ch == closer.ch
        && remaining_length(opener) > 0
        && if opener.ch == '~' {
            opener.length == closer.length
        } else {
            !violates_rule_of_three(opener, closer)
        }
}

/// Pairs the runs; the result is keyed by the absolute start of each span.
pub fn pair_delimiters(runs: &mut [DelimiterRun], offset: usize) -> HashMap<usize, DelimiterSpan> {
    let mut spans = HashMap::new();
    let mut openers: Vec<usize> = Vec::new();

    for i in 0..runs.len() {
        while runs[i].can_close && runs[i].right > runs[i].left {
            let mut top = openers.len() as isize - 1;
            while top >= 0 {
                let oi = openers[top as usize];
                if can_pair(&runs[oi], &runs[i]) {
                    break;
                }
                top -= 1;
            }

            if top < 0 {
                break;
            }

            let oi = openers[top as usize];
            openers.truncate(top as usize + 1);

            let marker_length = if runs[oi].ch == '~' {
                runs[oi].length
            } else {
                if (runs[oi].right as isize - runs[oi].left as isize) >= 2
                    && (runs[i].right as isize - runs[i].left as isize) >= 2
                {
                    2
                } else {
                    1
                }
            };

            runs[oi].right -= marker_length;
            runs[i].left += marker_length;

            let span = DelimiterSpan {
                start: offset + runs[oi].right,
                end: offset + runs[i].left,
                marker_length,
            };
            spans.insert(span.start, span);

            if (runs[oi].right as isize - runs[oi].left as isize) == 0 {
                openers.pop();
            }
        }

        if runs[i].can_open && runs[i].right > runs[i].left {
            openers.push(i);
        }
    }

    spans
}

/// What is needed to skip elements that take precedence over emphasis.
struct ScanContext<'a, 's> {
    code_spans: Option<&'a dyn CodeSpanReader>,
    brackets: &'a BracketScanner<'s>,
    offset: usize,
    features: &'a InlineFeatures,
    allow_autolinks: bool,
    /// The text contains something that could be a bare address.
    scan_autolinks: bool,
}

/// The character before `i`, a line break at the start.
fn char_before(src: &str, i: usize) -> char {
    code_point_before(src, i).unwrap_or('\n')
}

/// The character at `i`, a line break at the end.
fn char_after(src: &str, i: usize) -> char {
    code_point_char_at(src, i).unwrap_or('\n')
}

/// ASCII letters and digits.
fn is_ascii_alphanumeric(code: u8) -> bool {
    (48..=57).contains(&code) || (65..=90).contains(&code) || (97..=122).contains(&code)
}

/// The length of the bare address at `index`, zero if there is none.
fn auto_link_length(src: &str, index: usize, context: &ScanContext) -> usize {
    if !context.scan_autolinks
        || !is_ascii_alphanumeric(src.as_bytes().get(index).copied().unwrap_or(0))
    {
        return 0;
    }
    match_extended_auto_link(
        &rules::AUTO_LINK_EXTENSION,
        src,
        index,
        context.allow_autolinks,
    )
    .map(|m| m.end().unwrap_or(index) - index)
    .unwrap_or(0)
}

/// The length of an element at `index` whose content cannot be emphasis markers.
fn protected_length(src: &str, index: usize, context: &ScanContext) -> usize {
    let byte = src.as_bytes().get(index).copied().unwrap_or(0);
    match byte {
        b'\\' => match_at(&rules::BACKLASH, src, index)
            .map(|m| m.end().unwrap_or(index) - index)
            .unwrap_or(0),
        b'`' => context
            .code_spans
            .and_then(|cs| cs.read(index))
            .map(|span| span.end - index)
            .unwrap_or(0),
        b'<' => match_at(&rules::AUTO_LINK, src, index)
            .map(|m| m.end().unwrap_or(index) - index)
            .or_else(|| {
                match_at(&rules::RAW_HTML_TOKEN, src, index)
                    .map(|m| m.end().unwrap_or(index) - index)
            })
            .unwrap_or(0),
        b'!' | b'[' => context
            .brackets
            .read(index + context.offset, context.offset + src.len())
            .map(|b| b.raw.len())
            .unwrap_or(0),
        _ => auto_link_length(src, index, context),
    }
}

/// Finds all emphasis characters that count.
fn collect_runs(src: &str, context: &ScanContext) -> Vec<DelimiterRun> {
    let mut runs = Vec::new();
    let mut i = 0;
    while i < src.len() {
        let ch = code_point_char_at(src, i).unwrap_or('\n');

        let ext_len = atomic_extension_length(src, i, context.features, context.offset);
        if ext_len > 0 {
            i += ext_len;
            continue;
        }

        if matches!(ch, '*' | '_' | '~') {
            let byte = ch as u8;
            let mut length = 1;
            while i + length < src.len() && src.as_bytes()[i + length] == byte {
                length += 1;
            }

            if ch == '~' && (length > 2 || (length == 1 && context.features.super_sub_script)) {
                i += length;
                continue;
            }

            let before = char_before(src, i);
            let after = char_after(src, i + length);
            let (can_open, can_close) =
                delimiter_flanking(ch, before, after, context.features.cjk_emphasis);

            let mut final_can_close = can_close;
            if context.features.cjk_emphasis && is_cjk_label_closer(src, i, i + length) {
                final_can_close = true;
            }

            runs.push(DelimiterRun {
                ch,
                length,
                left: i,
                right: i + length,
                can_open,
                can_close: final_can_close,
            });
            i += length;
            continue;
        }

        let skip = protected_length(src, i, context);
        i += if skip > 0 { skip } else { 1 };
    }
    runs
}

/// Finds the emphasis in `src` with scanners that exist already.
pub fn scan_delimiter_spans_with(
    src: &str,
    offset: usize,
    features: &InlineFeatures,
    allow_autolinks: bool,
    code_spans: Option<&dyn CodeSpanReader>,
    brackets: &BracketScanner,
) -> HashMap<usize, DelimiterSpan> {
    let context = ScanContext {
        code_spans,
        brackets,
        offset,
        features,
        allow_autolinks,
        scan_autolinks: allow_autolinks
            && (src.contains("www.")
                || src.contains("http")
                || src.contains("ftp://")
                || src.contains('@')),
    };
    let mut runs = collect_runs(src, &context);
    pair_delimiters(&mut runs, offset)
}

/// Finds the emphasis in `src`.
pub fn scan_delimiter_spans(
    src: &str,
    offset: usize,
    labels: &Labels,
    features: &InlineFeatures,
    allow_autolinks: bool,
) -> HashMap<usize, DelimiterSpan> {
    let code_spans = if src.contains('`') {
        Some(CodeSpanScanner::new(src))
    } else {
        None
    };

    let cs_ref: Option<&dyn CodeSpanReader> =
        code_spans.as_ref().map(|cs| cs as &dyn CodeSpanReader);
    let dummy_reader = CodeSpanScanner::new("");
    let brackets = BracketScanner::new(
        src,
        labels,
        cs_ref.unwrap_or(&dummy_reader),
        features,
        offset,
    );

    scan_delimiter_spans_with(
        src,
        offset,
        features,
        allow_autolinks,
        code_spans.as_ref().map(|cs| cs as &dyn CodeSpanReader),
        &brackets,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refs::ReferenceDefinitionData;

    fn make_labels() -> Labels {
        let mut labels = Labels::new();
        labels.insert(
            "ref".to_string(),
            ReferenceDefinitionData {
                href: "/target".to_string(),
                title: "".to_string(),
            },
        );
        labels
    }

    #[test]
    fn delimiters_basic_asterisk() {
        let spans = scan_delimiter_spans(
            "*a*",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert_eq!(spans.len(), 1);
        let Some(span) = spans.get(&0) else {
            panic!("expected span at 0");
        };
        assert_eq!(span.start, 0);
        assert_eq!(span.end, 3);
        assert_eq!(span.marker_length, 1);
    }

    #[test]
    fn delimiters_double_asterisk() {
        let spans = scan_delimiter_spans(
            "**a**",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert_eq!(spans.len(), 1);
        let Some(span) = spans.get(&0) else {
            panic!("expected span at 0");
        };
        assert_eq!(span.start, 0);
        assert_eq!(span.end, 5);
        assert_eq!(span.marker_length, 2);
    }

    #[test]
    fn delimiters_triple_asterisk() {
        let spans = scan_delimiter_spans(
            "***a***",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert_eq!(spans.len(), 2);
        let lengths: Vec<_> = spans.values().map(|s| s.marker_length).collect();
        assert!(lengths.contains(&2));
        assert!(lengths.contains(&1));
    }

    #[test]
    fn delimiters_underscore() {
        let spans = scan_delimiter_spans(
            "_a_",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert_eq!(spans.len(), 1);
        let Some(span) = spans.get(&0) else {
            panic!("expected span at 0");
        };
        assert_eq!(span.start, 0);
        assert_eq!(span.end, 3);
        assert_eq!(span.marker_length, 1);
    }

    #[test]
    fn delimiters_snake_case_no_spans() {
        let spans = scan_delimiter_spans(
            "snake_case_word",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert!(spans.is_empty());
    }

    #[test]
    fn delimiters_nested_asterisks() {
        let spans = scan_delimiter_spans(
            "a*b*c",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert_eq!(spans.len(), 1);
    }

    #[test]
    fn delimiters_whitespace_flanking() {
        let spans = scan_delimiter_spans(
            "* a *",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert!(spans.is_empty());
    }

    #[test]
    fn delimiters_tilde_marker_2() {
        let spans = scan_delimiter_spans(
            "~~a~~",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert_eq!(spans.len(), 1);
        let Some(span) = spans.get(&0) else {
            panic!("expected span at 0");
        };
        assert_eq!(span.marker_length, 2);
    }

    #[test]
    fn delimiters_tilde_super_sub_script_false() {
        let features = InlineFeatures {
            super_sub_script: false,
            ..InlineFeatures::default()
        };
        let spans = scan_delimiter_spans("~a~", 0, &Labels::default(), &features, false);
        assert_eq!(spans.len(), 1);
        let Some(span) = spans.get(&0) else {
            panic!("expected span at 0");
        };
        assert_eq!(span.marker_length, 1);
    }

    #[test]
    fn delimiters_tilde_super_sub_script_true() {
        let features = InlineFeatures {
            super_sub_script: true,
            ..InlineFeatures::default()
        };
        let spans = scan_delimiter_spans("~a~", 0, &Labels::default(), &features, false);
        assert!(spans.is_empty());
    }

    #[test]
    fn delimiters_triple_tilde() {
        let spans = scan_delimiter_spans(
            "~~~a~~~",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert!(spans.is_empty());
    }

    #[test]
    fn delimiters_rule_of_three() {
        let spans = scan_delimiter_spans(
            "*foo**bar*",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert_eq!(spans.len(), 1);
        assert_eq!(
            spans.get(&0),
            Some(&DelimiterSpan {
                start: 0,
                end: 10,
                marker_length: 1
            })
        );
    }

    #[test]
    fn delimiters_protected_code_span() {
        let spans = scan_delimiter_spans(
            "`*a*`",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert!(spans.is_empty());
    }

    #[test]
    fn delimiters_protected_bracket() {
        let labels = make_labels();
        let spans =
            scan_delimiter_spans("[*a*](/u)", 0, &labels, &InlineFeatures::default(), false);
        assert!(spans.is_empty());
    }

    #[test]
    fn delimiters_offset() {
        let spans = scan_delimiter_spans(
            "*a*",
            10,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert_eq!(spans.len(), 1);
        let Some(span) = spans.get(&10) else {
            panic!("expected span at 10");
        };
        assert_eq!(span.start, 10);
        assert_eq!(span.end, 13);
    }

    #[test]
    fn delimiters_non_ascii() {
        let spans = scan_delimiter_spans(
            "*é😀*",
            0,
            &Labels::default(),
            &InlineFeatures::default(),
            false,
        );
        assert_eq!(spans.len(), 1);
        let Some(span) = spans.get(&0) else {
            panic!("expected span at 0");
        };
        assert_eq!(span.start, 0);
        assert_eq!(span.end, 8);
    }

    #[test]
    fn delimiters_helper_flanking() {
        let (open, close) = delimiter_flanking('*', ' ', 'a', true);
        assert!(open);
        assert!(!close);
    }

    #[test]
    fn delimiters_helper_code_point_before() {
        assert_eq!(code_point_before("a😀", 5), Some('😀'));
    }

    #[test]
    fn delimiters_helper_code_point_char_at() {
        assert_eq!(code_point_char_at("a", 1), None);
    }

    #[test]
    fn delimiters_helper_cjk_label_closer_false() {
        assert!(!is_cjk_label_closer("中：*a", 3, 4));
    }

    #[test]
    fn delimiters_helper_cjk_label_closer_true() {
        assert!(is_cjk_label_closer("中：**a", 6, 8));
    }
}
