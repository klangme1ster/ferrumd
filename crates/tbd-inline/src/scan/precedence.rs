// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/precedence.ts (MIT).

use super::code_span::{CodeSpanReader, CodeSpanScanner};
use super::match_at::match_at;
use crate::rules::Rule;

/// Whether no other rule between `start` and `offset` reaches beyond `offset`. Upstream calls it
/// this way because the element that asks then wins.
pub fn lower_priority(
    src: &str,
    offset: usize,
    rules: &[(&'static str, &'static Rule)],
    start: usize,
    code_spans: Option<&dyn CodeSpanReader>,
) -> bool {
    let bytes = src.as_bytes();
    let mut local: Option<CodeSpanScanner> = None;
    let mut i = start;
    while i < offset {
        let mut backslashes = 0;
        let mut j = if i > 0 { i - 1 } else { usize::MAX };
        while j != usize::MAX && bytes[j] == b'\\' {
            backslashes += 1;
            if j == 0 {
                break;
            }
            j -= 1;
        }
        if backslashes % 2 == 1 {
            i += 1;
            continue;
        }

        if bytes.get(i) == Some(&b'`') {
            let reader: &dyn CodeSpanReader = match code_spans {
                Some(c) => c,
                None => &*local.get_or_insert_with(|| CodeSpanScanner::new(src)),
            };
            if let Some(code) = reader.read(i) {
                if code.closed && code.end > offset {
                    return false;
                }
                i = code.end.max(i + 1);
                continue;
            }
        }

        let text = &src[i..];
        for (_, regexp) in rules {
            if let Some(m) = match_at(regexp, text, 0) {
                let len = m.len().unwrap_or(0);
                if len > offset - i {
                    return false;
                }
                if len > 0 {
                    i += len - 1;
                    break;
                }
            }
        }
        i += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::inline_rules;

    #[test]
    fn precedence_unclosed_code_span() {
        let rules = inline_rules();
        assert!(lower_priority("`foo", 5, &rules, 0, None));
    }

    #[test]
    fn precedence_closed_code_span_extending_past_offset() {
        let rules = inline_rules();
        let scanner = CodeSpanScanner::new("`code` tail");
        assert!(!lower_priority("`code` tail", 4, &rules, 0, Some(&scanner)));
    }

    #[test]
    fn precedence_escaped_backtick() {
        let rules = inline_rules();
        assert!(lower_priority("\\`foo", 5, &rules, 0, None));
    }
}
