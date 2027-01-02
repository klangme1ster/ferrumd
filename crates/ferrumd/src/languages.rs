//! Coloring of source code. One small lexer knows comments, strings, numbers, words and keys;
//! what they look like in a language is described by `key value` lines, see
//! `assets/languages.txt` and docs/adr/0002-language-files.md.
//!
//! A line is colored on its own, given the state in which the line before it ended.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::highlight::Ink;

/// The number of a language; 0 stands for none.
pub type Id = u8;
/// What goes on across the end of a line: 0 for nothing, otherwise an open comment or string
/// (the number of its rule, counted from 1) or one of the states of tags.
pub type State = u8;

/// Inside a tag; then inside one after which the text is a script or a style sheet.
const TAG: State = 250;
const SCRIPT_TAG: State = 251;
const STYLE_TAG: State = 252;
/// Text up to the end of the element, which is not looked at.
const SCRIPT: State = 253;
const STYLE: State = 254;
/// More rules than that would collide with the states of tags.
const MOST_RULES: usize = 200;
/// Longer lines are not colored: nobody reads them, and they would take long.
const LONGEST_LINE: usize = 10_000;
/// A larger file in the folder of the user is hardly a language.
const LARGEST_FILE: u64 = 1_000_000;

/// How a part of the text begins and ends that is not code.
#[derive(Debug)]
struct Rule {
    open: String,
    /// Empty if the part ends with the line.
    close: String,
    /// Takes the meaning from the character that follows.
    escape: Option<u8>,
    ink: Ink,
    /// Goes on in the next line.
    multiline: bool,
    /// Only at the start of a line or after a space.
    spaced: bool,
    /// Holds a single character, and is something else if it does not.
    single: bool,
}

/// One language.
#[derive(Debug)]
struct Language {
    /// Lower case: the name, other names and the extensions of files.
    names: Vec<String>,
    /// Lower case if `ignore_case`.
    words: HashSet<String>,
    ignore_case: bool,
    /// Longer openings come first.
    rules: Vec<Rule>,
    /// Whether a rule can begin with the byte.
    starts: [bool; 256],
    /// Whether the byte can be part of a word.
    letters: [bool; 256],
    /// Stands between a key and its value.
    key: Option<u8>,
    /// Lines that start with a bracket are headings.
    section: bool,
    /// Markup: everything happens between angle brackets.
    tags: bool,
}

impl Language {
    fn new(name: &str) -> Language {
        let letter = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80;
        Language {
            names: vec![name.to_lowercase()],
            words: HashSet::new(),
            ignore_case: false,
            rules: Vec::new(),
            starts: [false; 256],
            letters: std::array::from_fn(|b| letter(b as u8)),
            key: None,
            section: false,
            tags: false,
        }
    }

    /// Takes over one line of a description; what makes no sense is ignored.
    fn describe(&mut self, key: &str, value: &str) {
        let mut parts = value.split_whitespace();
        let mut rule = |ink, multiline, spaced, single| {
            let Some(open) = parts.next() else {
                return;
            };
            let close = if single { Some(open) } else { parts.next() };
            // Only a comment can end with the line.
            if (close.is_none() && ink != Ink::Muted) || self.rules.len() >= MOST_RULES {
                return;
            }
            self.rules.push(Rule {
                open: open.to_owned(),
                close: close.unwrap_or_default().to_owned(),
                escape: parts.next().and_then(|e| e.bytes().next()),
                ink,
                multiline,
                spaced,
                single,
            });
        };
        match key {
            "line" => rule(Ink::Muted, false, false, false),
            "line_spaced" => rule(Ink::Muted, false, true, false),
            "block" => rule(Ink::Muted, true, false, false),
            "string" => rule(Ink::String, false, false, false),
            "text" => rule(Ink::String, true, false, false),
            "char" => rule(Ink::String, false, false, true),
            "files" => self.names.extend(parts.map(str::to_lowercase)),
            "words" => self.words.extend(parts.map(str::to_owned)),
            "case" => self.ignore_case = value == "ignore",
            "letters" => value
                .bytes()
                .for_each(|b| self.letters[usize::from(b)] = true),
            "key" => self.key = value.bytes().next().filter(u8::is_ascii),
            "section" => self.section = true,
            "tags" => self.tags = value == "yes",
            _ => {}
        }
    }

    /// Prepares the language for use, after its description is complete.
    fn finish(&mut self) {
        if self.ignore_case {
            self.words = self.words.drain().map(|w| w.to_lowercase()).collect();
        }
        self.rules
            .sort_by_key(|rule| std::cmp::Reverse(rule.open.len()));
        for first in self.rules.iter().filter_map(|r| r.open.bytes().next()) {
            self.starts[usize::from(first)] = true;
            if self.ignore_case {
                self.starts[usize::from(first.to_ascii_uppercase())] = true;
            }
        }
    }

    fn is_letter(&self, byte: Option<&u8>) -> bool {
        byte.is_some_and(|&b| self.letters[usize::from(b)])
    }

    /// The rule that begins at a place, which is not inside a word.
    fn rule_at(&self, bytes: &[u8], at: usize) -> Option<usize> {
        if !self.starts[usize::from(*bytes.get(at)?)] {
            return None;
        }
        self.rules.iter().position(|rule| {
            let open = rule.open.as_bytes();
            let end = at + open.len();
            let same = bytes.get(at..end).is_some_and(|found| {
                found == open || (self.ignore_case && found.eq_ignore_ascii_case(open))
            });
            // A comment that is opened by a word needs the whole word.
            let whole = rule.ink != Ink::Muted
                || !self.is_letter(open.last())
                || !self.is_letter(bytes.get(end));
            let apart = !rule.spaced || at == 0 || bytes[at - 1].is_ascii_whitespace();
            same && whole && apart
        })
    }

    /// Where a part that is open at `from` ends, if it does so in this line.
    fn end_of(rule: &Rule, bytes: &[u8], from: usize) -> Option<usize> {
        let close = rule.close.as_bytes();
        let mut at = from;
        while at < bytes.len() {
            if rule.escape == Some(bytes[at]) {
                at += 2;
            } else if bytes[at..].starts_with(close) {
                return Some(at + close.len());
            } else {
                at += 1;
            }
        }
        None
    }

    /// Whether the quotes at `from..end` hold exactly one character, perhaps escaped.
    fn is_single(line: &str, from: usize, end: usize) -> bool {
        let inner = line.get(from + 1..end - 1).unwrap_or_default();
        inner.starts_with('\\') || inner.chars().count() == 1
    }

    /// The length of a key at the start of a line, with what is before it.
    fn key(&self, line: &str) -> Option<Range<usize>> {
        let mark = self.key?;
        let bytes = line.as_bytes();
        let mut start = line.len() - line.trim_start().len();
        // Keys in the items of a list.
        while mark == b':' && line[start..].starts_with("- ") {
            start += 2;
            start += line[start..].len() - line[start..].trim_start().len();
        }
        for at in start..bytes.len() {
            let byte = bytes[at];
            if byte == mark && self.is_mark(bytes, at, true) {
                let end = start + line[start..at].trim_end().len();
                return (end > start).then_some(start..end);
            }
            let opens = self.starts[usize::from(byte)] && self.rule_at(bytes, at).is_some();
            if opens || matches!(byte, b'(' | b'[' | b'{' | b'<') {
                return None;
            }
        }
        None
    }

    /// Whether the byte at a place separates a key from its value. A colon within a word needs
    /// a space behind it.
    fn is_mark(&self, bytes: &[u8], at: usize, strict: bool) -> bool {
        bytes.get(at).is_some_and(|&b| Some(b) == self.key)
            && (!strict
                || bytes[at] != b':'
                || bytes.get(at + 1).is_none_or(u8::is_ascii_whitespace))
    }

    /// Goes through a line and returns the state at its end. `emit` gets the parts that have a
    /// color of their own, in order.
    fn run(&self, state: State, line: &str, mut emit: impl FnMut(Range<usize>, Ink)) -> State {
        if line.len() > LONGEST_LINE {
            return state;
        }
        let bytes = line.as_bytes();
        let mut at = 0;
        if let Some(rule) = usize::from(state)
            .checked_sub(1)
            .and_then(|index| self.rules.get(index))
        {
            let end = Self::end_of(rule, bytes, 0);
            emit(0..end.unwrap_or(line.len()), rule.ink);
            let Some(end) = end else {
                return state;
            };
            at = end;
        }
        if self.tags {
            return self.run_tags(if at > 0 { 0 } else { state }, line, at, emit);
        }
        if at == 0 {
            if self.section && line.starts_with('[') {
                let close = line.find(']').unwrap_or(line.len());
                let more = bytes[close..].iter().take_while(|&&b| b == b']').count();
                at = close + more;
                emit(0..at, Ink::Keyword);
            } else if let Some(key) = self.key(line) {
                at = key.end;
                emit(key, Ink::Accent);
            }
        }
        while at < bytes.len() {
            let start = at;
            if let Some(index) = self.rule_at(bytes, at) {
                let rule = &self.rules[index];
                let inside = at + rule.open.len();
                if rule.close.is_empty() {
                    emit(at..line.len(), rule.ink);
                    return 0;
                }
                match Self::end_of(rule, bytes, inside) {
                    Some(end) if !rule.single || Self::is_single(line, at, end) => {
                        let next = end + bytes[end..].iter().take_while(|&&b| b == b' ').count();
                        let key = rule.ink == Ink::String && self.is_mark(bytes, next, false);
                        emit(at..end, if key { Ink::Accent } else { rule.ink });
                        at = end;
                    }
                    None if rule.multiline => {
                        emit(at..line.len(), rule.ink);
                        return index as State + 1;
                    }
                    // A quote without its counterpart is probably an apostrophe.
                    _ => at = inside,
                }
            } else if bytes[at].is_ascii_digit() {
                while self.is_letter(bytes.get(at))
                    || (bytes.get(at) == Some(&b'.')
                        && bytes.get(at + 1).is_some_and(u8::is_ascii_digit))
                {
                    at += 1;
                }
                // The letters of a language are bytes here, so a character may be cut.
                while !line.is_char_boundary(at) {
                    at += 1;
                }
                emit(start..at, Ink::Number);
            } else if self.letters[usize::from(bytes[at])] {
                while self.is_letter(bytes.get(at)) {
                    at += 1;
                }
                let word = &line[start..at];
                let known = if self.ignore_case {
                    self.words.contains(word.to_lowercase().as_str())
                } else {
                    self.words.contains(word)
                };
                if known {
                    emit(start..at, Ink::Keyword);
                }
            } else {
                // A quote that is escaped outside of a string opens none.
                let escaped = self.rules.iter().any(|r| r.escape == Some(bytes[at]))
                    && bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation);
                at += if escaped { 2 } else { 1 };
            }
        }
        0
    }

    /// `run` for markup.
    fn run_tags(
        &self,
        mut state: State,
        line: &str,
        mut at: usize,
        mut emit: impl FnMut(Range<usize>, Ink),
    ) -> State {
        let bytes = line.as_bytes();
        while at < bytes.len() {
            let start = at;
            let rest = &bytes[at..];
            let skip = |from: usize, wanted: fn(u8) -> bool| {
                let length = bytes[from..].iter().take_while(|&&b| wanted(b)).count();
                from + length
            };
            let name = |b: u8| !b.is_ascii() || b.is_ascii_alphanumeric() || b"-_:.".contains(&b);
            if state == SCRIPT || state == STYLE {
                let end: &[u8] = if state == SCRIPT {
                    b"</script"
                } else {
                    b"</style"
                };
                let Some(found) = rest
                    .windows(end.len())
                    .position(|found| found.eq_ignore_ascii_case(end))
                else {
                    return state;
                };
                (at, state) = (at + found, 0);
            } else if state == 0 {
                let Some(found) = rest.iter().position(|&b| b == b'<') else {
                    return 0;
                };
                at += found;
                if let Some(index) = self.rule_at(bytes, at) {
                    let rule = &self.rules[index];
                    let end = Self::end_of(rule, bytes, at + rule.open.len());
                    emit(at..end.unwrap_or(line.len()), rule.ink);
                    let Some(end) = end else {
                        return if rule.multiline {
                            index as State + 1
                        } else {
                            0
                        };
                    };
                    at = end;
                    continue;
                }
                let start = at;
                at += 1;
                if matches!(bytes.get(at), Some(b'/' | b'!' | b'?')) {
                    at += 1;
                }
                let end = skip(at, name);
                if end == at {
                    continue;
                }
                emit(start..end, Ink::Keyword);
                state = match &line[start..end] {
                    tag if tag.eq_ignore_ascii_case("<script") => SCRIPT_TAG,
                    tag if tag.eq_ignore_ascii_case("<style") => STYLE_TAG,
                    _ => TAG,
                };
                at = end;
            } else {
                match bytes[at] {
                    b'>' => {
                        at += 1;
                        let closed = bytes[..start].ends_with(b"/");
                        emit(start - usize::from(closed)..at, Ink::Keyword);
                        state = match state {
                            SCRIPT_TAG if !closed => SCRIPT,
                            STYLE_TAG if !closed => STYLE,
                            _ => 0,
                        };
                    }
                    quote @ (b'"' | b'\'') => {
                        at = (rest[1..].iter().position(|&b| b == quote))
                            .map_or(line.len(), |length| start + length + 2);
                        emit(start..at, Ink::String);
                    }
                    byte if name(byte) => {
                        at = skip(at, name);
                        emit(start..at, Ink::Accent);
                    }
                    _ => at += 1,
                }
            }
        }
        state
    }
}

/// All languages that are known.
#[derive(Debug, Default)]
struct Languages {
    list: Vec<Language>,
    names: HashMap<String, Id>,
}

impl Languages {
    /// Adds the languages of a description. Names that are taken keep their meaning.
    fn add(&mut self, text: &str) {
        let first = self.list.len();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            let value = value.trim();
            if key == "name" && !value.is_empty() {
                // The numbers have to fit into an `Id`.
                if self.list.len() >= usize::from(Id::MAX) {
                    break;
                }
                self.list.push(Language::new(value));
            } else if let Some(language) = self.list[first..].last_mut() {
                language.describe(key, value);
            }
        }
        for (index, language) in self.list.iter_mut().enumerate().skip(first) {
            language.finish();
            for name in &language.names {
                self.names.entry(name.clone()).or_insert(index as Id + 1);
            }
        }
    }

    /// The languages in the files of a folder, which go first, and those of the program.
    fn load(folder: Option<&Path>) -> Languages {
        let mut languages = Languages::default();
        let found = folder.and_then(|folder| fs::read_dir(folder).ok());
        let mut files: Vec<PathBuf> = found
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| (f.metadata()).is_ok_and(|m| m.is_file() && m.len() <= LARGEST_FILE))
            .map(|f| f.path())
            .collect();
        files.sort();
        for text in files.iter().filter_map(|f| fs::read_to_string(f).ok()) {
            languages.add(&text);
        }
        languages.add(include_str!("../assets/languages.txt"));
        languages
    }

    fn find(&self, name: &str) -> Id {
        let id = self.names.get(name.to_lowercase().as_str());
        id.copied().unwrap_or(0)
    }

    /// By the extension of a file, or by its name if it has none.
    fn of_file(&self, file: &Path) -> Id {
        let name = file.extension().or(file.file_name());
        name.map_or(0, |name| self.find(&name.to_string_lossy()))
    }

    /// By the first word behind the fence of a code block.
    fn of_info(&self, info: &str) -> Id {
        let info = info.trim_start_matches([' ', '\t', '{', '.']);
        let end = info.find([' ', '\t', ',', '{', '}', ':']);
        match &info[..end.unwrap_or(info.len())] {
            "" => 0,
            name => self.find(name),
        }
    }

    fn get(&self, id: Id) -> Option<&Language> {
        self.list.get(usize::from(id).checked_sub(1)?)
    }

    fn advance(&self, id: Id, state: State, line: &str) -> State {
        self.get(id)
            .map_or(0, |language| language.run(state, line, |_, _| {}))
    }

    fn spans(&self, id: Id, state: State, line: &str) -> Vec<(Range<usize>, Ink)> {
        let mut out: Vec<(Range<usize>, Ink)> = Vec::new();
        let mut push = |range: Range<usize>, ink: Ink| match out.last_mut() {
            _ if range.is_empty() => {}
            Some((last, same)) if *same == ink => last.end = range.end,
            _ => out.push((range, ink)),
        };
        let mut done = 0;
        if let Some(language) = self.get(id) {
            language.run(state, line, |range, ink| {
                push(done..range.start, Ink::Text);
                done = range.end;
                push(range, ink);
            });
        }
        push(done..line.len(), Ink::Text);
        out
    }
}

/// The folder with the languages of the user.
static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// Names the folder with the languages of the user, which is read when a language is first
/// needed. Only the first call counts.
pub fn set_folder(folder: PathBuf) {
    let _ = FOLDER.set(folder);
}

fn known() -> &'static Languages {
    static KNOWN: OnceLock<Languages> = OnceLock::new();
    KNOWN.get_or_init(|| Languages::load(FOLDER.get().map(PathBuf::as_path)))
}

/// The language of a file by its name.
pub fn of_file(file: &Path) -> Id {
    known().of_file(file)
}

/// The language a code block names behind its fence.
pub fn of_info(info: &str) -> Id {
    // Most blocks without a language must not cause the descriptions to be read.
    if info.trim().is_empty() {
        0
    } else {
        known().of_info(info)
    }
}

/// The state at the end of a line that begins in `state`.
pub fn advance(id: Id, state: State, line: &str) -> State {
    known().advance(id, state, line)
}

/// Splits a line that begins in `state` into colored parts that cover all of it.
pub fn spans(id: Id, state: State, line: &str) -> Vec<(Range<usize>, Ink)> {
    known().spans(id, state, line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Ink::{Accent, Keyword, Muted, Number, String as Quoted};

    /// The colored parts of a text, without those in the ordinary color.
    fn colored<'a>(languages: &Languages, name: &str, text: &'a str) -> Vec<(&'a str, Ink)> {
        let id = languages.find(name);
        assert!(id > 0, "{name}");
        let mut state = 0;
        let mut out = Vec::new();
        for line in text.split('\n') {
            let mut end = 0;
            for (range, ink) in languages.spans(id, state, line) {
                assert_eq!(range.start, end, "{line:?}");
                end = range.end;
                if ink != Ink::Text {
                    out.push((&line[range], ink));
                }
            }
            assert_eq!(end, line.len(), "{line:?}");
            state = languages.advance(id, state, line);
        }
        out
    }

    fn built_in(name: &str, text: &str, expected: &[(&str, Ink)]) {
        assert_eq!(colored(known(), name, text), expected, "{name}");
    }

    #[test]
    fn comments_strings_numbers_and_words_are_found() {
        built_in(
            "rust",
            "fn f<'a>(x: &'a str) -> char { '\\'' } // it's\n/* a\nb */ let s = r#\"a\"b\"#; 0..1.5",
            &[
                ("fn", Keyword),
                ("'\\''", Quoted),
                ("// it's", Muted),
                ("/* a", Muted),
                ("b */", Muted),
                ("let", Keyword),
                ("r#\"a\"b\"#", Quoted),
                ("0", Number),
                ("1.5", Number),
            ],
        );
        built_in(
            "python",
            "def a(): # x\n  \"\"\"doc\n  'it'\n  \"\"\"\n  return f'{b}' + \"a\\\"b\"",
            &[
                ("def", Keyword),
                ("# x", Muted),
                ("\"\"\"doc", Quoted),
                ("  'it'", Quoted),
                ("  \"\"\"", Quoted),
                ("return", Keyword),
                ("'{b}'", Quoted),
                ("\"a\\\"b\"", Quoted),
            ],
        );
        built_in(
            "sh",
            "if [ $# -gt 1 ]; then # no\necho don\\'t 'a\nb'; fi",
            &[
                ("if", Keyword),
                ("1", Number),
                ("then", Keyword),
                ("# no", Muted),
                ("echo", Keyword),
                ("'a", Quoted),
                ("b'", Quoted),
                ("fi", Keyword),
            ],
        );
        built_in(
            "bat",
            "REM hello\nremove x\nSet A=\"b\"",
            &[("REM hello", Muted), ("Set", Keyword), ("\"b\"", Quoted)],
        );
        built_in(
            "c",
            "#include <a.h>\nint a = 0x1F;",
            &[("#include", Keyword), ("int", Keyword), ("0x1F", Number)],
        );
    }

    #[test]
    fn keys_and_sections_are_found() {
        built_in(
            "json",
            "{\"a\": \"b\", \"c\":[1, true]}",
            &[
                ("\"a\"", Accent),
                ("\"b\"", Quoted),
                ("\"c\"", Accent),
                ("1", Number),
                ("true", Keyword),
            ],
        );
        built_in(
            "yaml",
            "- a b: it's x#y # z\n  url: http://x: 1\n# c: d\n- http://x",
            &[
                ("a b", Accent),
                ("# z", Muted),
                ("url", Accent),
                ("1", Number),
                ("# c: d", Muted),
            ],
        );
        built_in(
            "toml",
            "[[a.b]] # c\nd.e = \"f\"",
            &[
                ("[[a.b]]", Keyword),
                ("# c", Muted),
                ("d.e", Accent),
                ("\"f\"", Quoted),
            ],
        );
        built_in(
            "css",
            "a:hover {\n  color: red !important;",
            &[("color", Accent), ("!important", Keyword)],
        );
    }

    #[test]
    fn markup_is_followed_across_lines() {
        built_in(
            "html",
            "<!-- a\n<b> --><p class=\"x\"\n id=y>it's 1 < 2</p>\n<script>if (a<b) {}\n</script><br/>",
            &[
                ("<!-- a", Muted),
                ("<b> -->", Muted),
                ("<p", Keyword),
                ("class", Accent),
                ("\"x\"", Quoted),
                ("id", Accent),
                ("y", Accent),
                (">", Keyword),
                ("</p>", Keyword),
                ("<script>", Keyword),
                ("</script><br/>", Keyword),
            ],
        );
    }

    #[test]
    fn languages_are_found_by_file_and_by_fence() {
        let python = known().find("python");
        assert!(python > 0);
        for info in ["python", "Python title=x", "{.py}", "py,ignore", " python3"] {
            assert_eq!(of_info(info), python, "{info}");
        }
        assert_eq!(of_file(Path::new("/a/B.PY")), python);
        assert_eq!(of_file(Path::new("/a/Makefile")), known().find("shell"));
        for info in ["", "  ", "text", "{}", "mermaid"] {
            assert_eq!(of_info(info), 0, "{info}");
        }
        assert_eq!(of_file(Path::new("/a/b.txt")), 0);
    }

    #[test]
    fn any_text_is_covered_in_any_state() {
        let pieces = [
            "\"",
            "'",
            "é",
            "漢",
            "\\",
            "/*",
            "*/",
            "<",
            "</script>",
            "<script>",
            "`",
            "#",
            " ",
            "a",
            "1",
            ".",
            ":",
            "=",
            "[",
            "]",
            "- ",
            "-->",
            "<!--",
            "r#\"",
            "\u{301}",
            "\t",
            "@",
        ];
        let mut seed = 7u32;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % below
        };
        for id in 1..=known().list.len() as Id {
            for _ in 0..1500 {
                let line: String = (0..next(9)).map(|_| pieces[next(pieces.len())]).collect();
                let state = match next(3) {
                    0 => 0,
                    1 => next(8) as State,
                    _ => TAG + next(5) as State,
                };
                let mut end = 0;
                for (range, _) in spans(id, state, &line) {
                    assert_eq!(range.start, end, "{line:?}");
                    assert!(line.get(range.clone()).is_some(), "{line:?}");
                    end = range.end;
                }
                assert_eq!(end, line.len(), "{line:?}");
            }
        }
    }

    #[test]
    fn files_of_the_user_add_and_replace_languages() {
        let folder = std::env::temp_dir().join(format!("ferrumd-lang-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("folder");
        let own = "\u{feff}nonsense\r\nname Mine\r\nfiles mine py\r\nwords one\r\nline %\r\nstring\r\nblub x\r\n";
        fs::write(folder.join("mine.txt"), own).expect("write");
        fs::write(folder.join("damaged"), [0xff, 0xfe]).expect("write");
        let languages = Languages::load(Some(&folder));
        fs::remove_dir_all(&folder).expect("remove");
        for name in ["mine", "py"] {
            assert_eq!(
                colored(&languages, name, "one def % x"),
                [("one", Keyword), ("% x", Muted)]
            );
        }
        assert_eq!(colored(&languages, "python", "def"), [("def", Keyword)]);
    }

    #[test]
    fn long_lines_are_left_alone() {
        let id = known().find("js");
        let line = "'".repeat(LONGEST_LINE + 1);
        assert_eq!(spans(id, 0, &line), [(0..line.len(), Ink::Text)]);
        assert_eq!(advance(id, 2, &line), 2);
    }

    /// Run with `cargo test --release -p ferrumd language_time -- --ignored --nocapture`.
    #[test]
    #[ignore = "measurement"]
    fn language_time() {
        let started = std::time::Instant::now();
        let languages = Languages::load(None);
        println!("reading the descriptions: {:.2?}", started.elapsed());
        let text = include_str!("window.rs").repeat(50);
        let started = std::time::Instant::now();
        let id = languages.find("rs");
        let state = (text.lines()).fold(0, |state, line| languages.advance(id, state, line));
        println!("{} bytes: {:.2?} ({state})", text.len(), started.elapsed());
    }
}
