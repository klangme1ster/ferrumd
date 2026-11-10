// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/codeSpan.ts (MIT).

use std::collections::HashMap;

pub struct CodeSpanMatch {
    pub end: usize,
    pub marker_length: usize,
    pub closed: bool,
}

pub trait CodeSpanReader {
    fn read(&self, index: usize) -> Option<CodeSpanMatch>;
}

struct BacktickRun {
    end: usize,
    closer: Option<usize>,
}

pub struct CodeSpanScanner<'a> {
    source: &'a str,
    runs: HashMap<usize, BacktickRun>,
    starts_by_length: HashMap<usize, Vec<usize>>,
}

impl<'a> CodeSpanScanner<'a> {
    pub fn new(source: &'a str) -> Self {
        let mut runs = HashMap::new();
        let mut starts_by_length: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut next_by_length: HashMap<usize, usize> = HashMap::new();

        // Collect complete runs first, then index from the last run backwards (as upstream does):
        // `closer` is the nearest LATER run of the same length; `starts` are in descending order.
        let bytes = source.as_bytes();
        let mut found: Vec<(usize, usize)> = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                let start = i;
                while i < bytes.len() && bytes[i] == b'`' {
                    i += 1;
                }
                found.push((start, i - start));
            } else {
                i += 1;
            }
        }
        for &(start, len) in found.iter().rev() {
            runs.insert(
                start,
                BacktickRun {
                    end: start + len,
                    closer: next_by_length.get(&len).copied(),
                },
            );
            starts_by_length.entry(len).or_default().push(start);
            next_by_length.insert(len, start);
        }

        Self {
            source,
            runs,
            starts_by_length,
        }
    }

    pub fn read(&self, index: usize) -> Option<CodeSpanMatch> {
        if self.source.as_bytes().get(index) != Some(&b'`') {
            return None;
        }
        let run = self.runs.get(&index);
        let mut end = run.map_or(index, |r| r.end);
        if run.is_none() {
            // Escaping the first backtick of a run can expose its suffix as an opener.
            while self.source.as_bytes().get(end) == Some(&b'`') {
                end += 1;
            }
        }
        let marker_length = end - index;
        let closer = match run {
            Some(r) => r.closer,
            None => self.closer_after(marker_length, end),
        };

        let match_end = closer.map_or(end, |c| c + marker_length);
        let closed = closer.is_some();
        Some(CodeSpanMatch {
            end: match_end,
            marker_length,
            closed,
        })
    }

    pub fn view<'s>(&'s self, start: usize, end: usize) -> CodeSpanView<'s, 'a> {
        CodeSpanView {
            scanner: self,
            start,
            end,
        }
    }

    fn closer_after(&self, length: usize, end: usize) -> Option<usize> {
        let starts = self.starts_by_length.get(&length)?;
        let mut left = 0;
        let mut right = starts.len();
        while left < right {
            let mid = (left + right) >> 1;
            if starts[mid] >= end {
                left = mid + 1;
            } else {
                right = mid;
            }
        }
        starts.get(left.checked_sub(1)?).copied()
    }
}

pub struct CodeSpanView<'s, 'a> {
    scanner: &'s CodeSpanScanner<'a>,
    start: usize,
    end: usize,
}

impl CodeSpanReader for CodeSpanView<'_, '_> {
    fn read(&self, index: usize) -> Option<CodeSpanMatch> {
        if index < self.start || self.start + index >= self.end {
            return None;
        }
        let m = self.scanner.read(self.start + index)?;
        let marker_length = m.marker_length.min(self.end - self.start - index);
        let end = if m.end <= self.end {
            m.end - self.start
        } else {
            index + marker_length
        };
        let closed = m.closed && m.end <= self.end;
        Some(CodeSpanMatch {
            end,
            marker_length,
            closed,
        })
    }
}

pub fn code_span_content(source: &str) -> (String, usize, usize) {
    let mut content = source.replace("\r\n", " ").replace(['\n', '\r'], " ");
    let mut leading = 0;
    let mut trailing = 0;
    if content.starts_with(' ') && content.ends_with(' ') && content.chars().any(|c| c != ' ') {
        content = content[1..content.len() - 1].to_string();
        // /^(?:\r\n?|[\n ])/
        leading = if source.starts_with("\r\n") {
            2
        } else {
            1 // '\r', '\n' or ' ' (the replaced content starts with a space, so one of them)
        };
        // /(?:\r\n|[\r\n ])$/
        trailing = if source.ends_with("\r\n") { 2 } else { 1 };
    }
    (content, leading, trailing)
}

impl CodeSpanReader for CodeSpanScanner<'_> {
    fn read(&self, index: usize) -> Option<CodeSpanMatch> {
        CodeSpanScanner::read(self, index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_span_scanner_basic() {
        let scanner = CodeSpanScanner::new("`` foo ` bar ``");
        let m = scanner.read(0).expect("should match");
        assert!(m.closed);
        assert_eq!(m.end, 15);
        assert_eq!(m.marker_length, 2);
    }

    #[test]
    fn code_span_scanner_unclosed() {
        let scanner = CodeSpanScanner::new("```foo``");
        let m = scanner.read(0).expect("should match");
        assert!(!m.closed);
        // Unclosed: `end` is right after the opening run (upstream codeSpan.ts).
        assert_eq!(m.end, 3);
        assert_eq!(m.marker_length, 3);
    }

    #[test]
    fn code_span_scanner_non_ascii() {
        let scanner = CodeSpanScanner::new("`é`");
        let m = scanner.read(0).expect("should match");
        assert!(m.closed);
        assert_eq!(m.end, 4);
    }

    #[test]
    fn code_span_scanner_multiple() {
        let scanner = CodeSpanScanner::new("`a` `b`");
        let m1 = scanner.read(0).expect("first");
        assert!(m1.closed);
        assert_eq!(m1.end, 3);
        let m2 = scanner.read(4).expect("second");
        assert!(m2.closed);
        assert_eq!(m2.end, 7);
    }
}
