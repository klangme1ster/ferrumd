//! Finding and replacing, literally or with regular expressions.

use std::ops::Range;

use regex::{Captures, Regex, RegexBuilder};

use crate::Editor;

/// A compiled pattern. Matching takes linear time for every pattern.
pub struct Search {
    regex: Regex,
    /// The pattern is a regular expression, so the replacement may refer to its groups.
    expands: bool,
}

/// `\n`, `\t` and `\\` in a replacement; everything else stays.
fn unescape(template: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            other => {
                out.push('\\');
                out.extend(other);
            }
        }
    }
    out
}

impl Search {
    /// The error is a short description of what is wrong with a regular expression.
    pub fn new(
        pattern: &str,
        regex: bool,
        case_sensitive: bool,
        whole_word: bool,
    ) -> Result<Search, String> {
        let mut source = if regex {
            pattern.to_owned()
        } else {
            regex::escape(pattern)
        };
        if whole_word {
            source = format!(r"\b{{start-half}}(?:{source})\b{{end-half}}");
        }
        let built = RegexBuilder::new(&source)
            .case_insensitive(!case_sensitive)
            // `^` and `$` work on lines, with either kind of line break.
            .multi_line(true)
            .crlf(true)
            .build();
        match built {
            Ok(built) => Ok(Search {
                regex: built,
                expands: regex,
            }),
            Err(error) => {
                let text = error.to_string();
                let last = text.lines().last().unwrap_or_default();
                Err(last.trim_start_matches("error: ").to_owned())
            }
        }
    }

    /// The first `limit` matches and the number of all of them.
    pub fn find_all(&self, text: &str, limit: usize) -> (Vec<Range<usize>>, usize) {
        let mut found = self.regex.find_iter(text).map(|m| m.range());
        let first: Vec<_> = found.by_ref().take(limit).collect();
        let total = first.len() + found.count();
        (first, total)
    }

    /// The text that replaces a match.
    fn expand(&self, captures: &Captures, template: &str, newline: &str) -> String {
        let mut out = String::new();
        if self.expands {
            captures.expand(&unescape(template), &mut out);
        } else {
            out.push_str(template);
        }
        // Line breaks from the replacement follow the file.
        out.replace("\r\n", "\n").replace('\n', newline)
    }

    /// Replaces the match at exactly `range`; false if there is none.
    pub fn replace_at(&self, editor: &mut Editor, range: Range<usize>, template: &str) -> bool {
        let Some(captures) = self.regex.captures_at(editor.text(), range.start) else {
            return false;
        };
        if captures.get(0).map(|m| m.range()) != Some(range.clone()) {
            return false;
        }
        let replacement = self.expand(&captures, template, editor.newline());
        editor.replace(range, &replacement);
        true
    }

    /// Replaces every match as one undo step and returns their number.
    pub fn replace_all(&self, editor: &mut Editor, template: &str) -> usize {
        let text = editor.text();
        let mut out = String::new();
        let (mut start, mut end, mut count) = (0, 0, 0);
        for captures in self.regex.captures_iter(text) {
            let Some(found) = captures.get(0) else {
                continue;
            };
            if count == 0 {
                (start, end) = (found.start(), found.start());
            }
            out.push_str(&text[end..found.start()]);
            out.push_str(&self.expand(&captures, template, editor.newline()));
            end = found.end();
            count += 1;
        }
        if count > 0 {
            editor.replace(start..end, &out);
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(pattern: &str, regex: bool, case: bool, word: bool, text: &str) -> usize {
        let search = Search::new(pattern, regex, case, word).expect("pattern");
        search.find_all(text, 100).1
    }

    #[test]
    fn options_change_what_matches() {
        let text = "a.b A.B axb cat concat";
        assert_eq!(all("a.b", false, false, false, text), 2);
        assert_eq!(all("a.b", false, true, false, text), 1);
        assert_eq!(all("a.b", true, false, false, text), 3);
        assert_eq!(all("cat", false, false, false, text), 2);
        assert_eq!(all("cat", false, false, true, text), 1);
        // A pattern that starts with punctuation can still be a whole word.
        assert_eq!(all("#1", false, false, true, "see #1, not #12"), 1);
        assert!(Search::new("(", true, false, false).is_err());
        assert!(Search::new("(", false, false, false).is_ok());
    }

    #[test]
    fn replace_all_is_one_step_and_keeps_line_breaks() {
        let original = "- one\r\n- two\r\nrest\n";
        let mut editor = Editor::new(original.to_owned());
        let search = Search::new("^- (.+)$", true, true, false).expect("pattern");
        assert_eq!(search.replace_all(&mut editor, r"* $1\n"), 2);
        // Untouched text keeps its own line break.
        assert_eq!(editor.text(), "* one\r\n\r\n* two\r\n\r\nrest\n");
        editor.undo();
        assert_eq!(editor.text(), original);
        assert!(!editor.is_modified());
    }

    #[test]
    fn literal_replacements_are_taken_as_written() {
        let mut editor = Editor::new("x x".to_owned());
        let search = Search::new("x", false, true, false).expect("pattern");
        assert!(!search.replace_at(&mut editor, 1..2, "y"));
        assert!(search.replace_at(&mut editor, 2..3, r"$0\n"));
        assert_eq!(editor.text(), r"x $0\n");
    }
}
