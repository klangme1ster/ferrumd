//! Editing a Markdown source: the text, the cursor, and undo. No user interface.
//!
//! The text is kept byte for byte as it was loaded; only what the user changes is changed.

mod markdown;
mod search;
mod text;

pub use search::Search;
pub use text::{difference, next_boundary, next_word, previous_boundary, previous_word, word_at};

use std::ops::Range;
use std::time::{Duration, Instant};

/// Typing within this pause is undone in one step.
const COALESCE: Duration = Duration::from_millis(1000);
/// Steps that can be undone, and the bytes of text they may hold together. The newest step is
/// kept however large it is.
const UNDO_LIMIT: usize = 1000;
/// See `UNDO_LIMIT`.
const UNDO_BYTES: usize = 32_000_000;

/// Which lines an edit replaced, so that a view can keep its layout of the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineChange {
    /// The first replaced line.
    pub first: usize,
    /// How many lines there were.
    pub removed: usize,
    /// How many lines are there now.
    pub inserted: usize,
}

/// What an edit was, which decides whether the next one joins it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Typing,
    Backspace,
    /// Never joined with another edit.
    Other,
}

/// One undo step: at `at`, `removed` was replaced by `inserted`.
#[derive(Debug, Clone)]
struct Edit {
    at: usize,
    removed: String,
    inserted: String,
    /// Anchor and cursor before and after.
    before: (usize, usize),
    after: (usize, usize),
    kind: Kind,
    /// When the edit was last extended.
    time: Instant,
    /// Identifies the text that results from this edit.
    id: u64,
}

/// A text with cursor, selection and undo history.
pub struct Editor {
    text: String,
    /// Start offset of every line.
    lines: Vec<usize>,
    /// The end of the selection that stays when the cursor moves.
    anchor: usize,
    cursor: usize,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    /// Identifies the text before the oldest step in `undo`.
    base_id: u64,
    last_id: u64,
    /// The `state_id` of the text on disk.
    saved_id: u64,
    /// Not yet collected with `take_changes`.
    changes: Vec<LineChange>,
    revision: u64,
    newline: &'static str,
}

impl Editor {
    /// Starts with the cursor at the beginning and nothing to undo.
    pub fn new(content: String) -> Self {
        let mut lines = vec![0];
        text::line_starts(&content, 0, content.len(), &mut lines);
        // New lines follow what the file mostly uses.
        let crlf = content.matches("\r\n").count();
        let lf = content.matches('\n').count() - crlf;
        Editor {
            newline: if crlf > lf { "\r\n" } else { "\n" },
            text: content,
            lines,
            anchor: 0,
            cursor: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            base_id: 0,
            last_id: 0,
            saved_id: 0,
            changes: Vec::new(),
            revision: 0,
        }
    }

    /// The whole text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The line break that new lines get.
    pub fn newline(&self) -> &'static str {
        self.newline
    }

    /// Where the next typed text goes.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The end of the selection that stays when the cursor moves; the cursor if there is none.
    pub fn anchor(&self) -> usize {
        self.anchor
    }

    /// The selected bytes; empty if there is no selection.
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    /// The selected text.
    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    /// The number of lines, at least one.
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// The line, counted from zero, that contains the byte `at`.
    pub fn line_of(&self, at: usize) -> usize {
        self.lines.partition_point(|&start| start <= at) - 1
    }

    /// The bytes of a line without its line break.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let start = self.lines[line];
        let end = self.lines.get(line + 1).copied().unwrap_or(self.text.len());
        let content = self.text[start..end].trim_end_matches(['\n', '\r']).len();
        start..start + content
    }

    /// The text of a line without its line break.
    pub fn line(&self, line: usize) -> &str {
        &self.text[self.line_range(line)]
    }

    /// Line changes since the last call, oldest first.
    pub fn take_changes(&mut self) -> Vec<LineChange> {
        std::mem::take(&mut self.changes)
    }

    /// Grows with every change of the text.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Identifies the current text among all that undo and redo lead to.
    fn state_id(&self) -> u64 {
        self.undo.last().map_or(self.base_id, |e| e.id)
    }

    /// Whether the text differs from what was last marked as saved. Undoing back to it counts as
    /// saved.
    pub fn is_modified(&self) -> bool {
        self.state_id() != self.saved_id
    }

    /// Declares the current text to be what is on disk.
    pub fn mark_saved(&mut self) {
        self.saved_id = self.state_id();
        // Later typing must not merge into the saved step.
        if let Some(edit) = self.undo.last_mut() {
            edit.kind = Kind::Other;
        }
    }

    /// Moves the cursor to `to`, keeping the other end of the selection if `extend`.
    pub fn set_cursor(&mut self, to: usize, extend: bool) {
        let to = self.snap(to);
        self.cursor = to;
        if !extend {
            self.anchor = to;
        }
        if let Some(edit) = self.undo.last_mut() {
            edit.kind = Kind::Other;
        }
    }

    /// The nearest position at or before `to` where the cursor may be.
    fn snap(&self, to: usize) -> usize {
        let mut to = to.min(self.text.len());
        while !self.text.is_char_boundary(to) {
            to -= 1;
        }
        // Never between the two bytes of a Windows line break.
        if to > 0 && self.text[..to].ends_with('\r') && self.text[to..].starts_with('\n') {
            to -= 1;
        }
        to
    }

    /// An edit can join a `\r` and a `\n` into one break around the cursor.
    fn place(&mut self, (anchor, cursor): (usize, usize)) {
        (self.anchor, self.cursor) = (self.snap(anchor), self.snap(cursor));
    }

    /// Moves one character to the left, or to the start of the selection.
    pub fn left(&mut self, extend: bool) {
        let selection = self.selection();
        let to = if !extend && !selection.is_empty() {
            selection.start
        } else {
            text::previous_boundary(&self.text, self.cursor)
        };
        self.set_cursor(to, extend);
    }

    /// Moves one character to the right, or to the end of the selection.
    pub fn right(&mut self, extend: bool) {
        let selection = self.selection();
        let to = if !extend && !selection.is_empty() {
            selection.end
        } else {
            text::next_boundary(&self.text, self.cursor)
        };
        self.set_cursor(to, extend);
    }

    /// Moves to the start of the previous word.
    pub fn word_left(&mut self, extend: bool) {
        self.set_cursor(text::previous_word(&self.text, self.cursor), extend);
    }

    /// Moves behind the next word.
    pub fn word_right(&mut self, extend: bool) {
        self.set_cursor(text::next_word(&self.text, self.cursor), extend);
    }

    /// Selects the word around a byte position.
    pub fn select_word(&mut self, at: usize) {
        let word = text::word_at(&self.text, self.snap(at));
        (self.anchor, self.cursor) = (word.start, word.end);
    }

    /// Selects the whole text.
    pub fn select_all(&mut self) {
        (self.anchor, self.cursor) = (0, self.text.len());
    }

    /// The only place that changes the text.
    fn splice(&mut self, at: usize, remove: usize, insert: &str) {
        // Rescan from the line before (a `\r` there may join a new `\n`) to the line after.
        let first = self.line_of(at).saturating_sub(1);
        let last = (self.line_of(at + remove) + 1).min(self.lines.len() - 1);
        let old_end = self.lines.get(last + 1).copied();
        self.text.replace_range(at..at + remove, insert);
        self.revision += 1;

        let shift = |offset: usize| offset - remove + insert.len();
        let start = self.lines[first];
        let end = old_end.map_or(self.text.len(), shift);
        let mut fresh = vec![start];
        text::line_starts(&self.text, start, end, &mut fresh);
        // A break at the very end of the region starts the first untouched line.
        if old_end.is_some() && fresh.last() == Some(&end) {
            fresh.pop();
        }
        let tail: Vec<usize> = self.lines.drain(first..).skip(last + 1 - first).collect();
        self.changes.push(LineChange {
            first,
            removed: last + 1 - first,
            inserted: fresh.len(),
        });
        self.lines.append(&mut fresh);
        self.lines.extend(tail.into_iter().map(shift));
    }

    /// Makes an edit and records it, joined with the last step if both belong together.
    fn apply(&mut self, range: Range<usize>, insert: &str, cursor: usize, kind: Kind) {
        let before = (self.anchor, self.cursor);
        let removed = self.text[range.clone()].to_owned();
        if removed == insert {
            (self.anchor, self.cursor) = (cursor, cursor);
            return;
        }
        self.splice(range.start, removed.len(), insert);
        self.place((cursor, cursor));
        self.redo.clear();
        self.last_id += 1;
        let now = Instant::now();

        if let Some(last) = self.undo.last_mut()
            && last.kind == kind
            && now.duration_since(last.time) < COALESCE
        {
            let typed = kind == Kind::Typing
                && removed.is_empty()
                && range.start == last.at + last.inserted.len()
                // A new word starts a new step.
                && !(last.inserted.ends_with(' ') && insert != " ");
            let erased = kind == Kind::Backspace
                && insert.is_empty()
                && range.end == last.at
                && last.inserted.is_empty();
            if typed {
                last.inserted.push_str(insert);
            } else if erased {
                last.removed.insert_str(0, &removed);
                last.at = range.start;
            }
            if typed || erased {
                (last.after, last.time, last.id) = ((cursor, cursor), now, self.last_id);
                return;
            }
        }
        self.undo.push(Edit {
            at: range.start,
            removed,
            inserted: insert.to_owned(),
            before,
            after: (cursor, cursor),
            kind,
            time: now,
            id: self.last_id,
        });
        self.forget_old_steps();
    }

    /// Drops the oldest steps beyond the limits.
    fn forget_old_steps(&mut self) {
        let size = |edit: &Edit| edit.removed.len() + edit.inserted.len();
        let mut bytes: usize = self.undo.iter().map(size).sum();
        let mut drop = 0;
        while drop + 1 < self.undo.len()
            && (self.undo.len() - drop > UNDO_LIMIT || bytes > UNDO_BYTES)
        {
            bytes -= size(&self.undo[drop]);
            drop += 1;
        }
        if let Some(last) = self.undo.drain(..drop).next_back() {
            // Undoing the rest leads to the text after this step, not to the first one.
            self.base_id = last.id;
        }
    }

    /// Puts `insert` in place of the selection, or at the cursor.
    fn replace_selection(&mut self, insert: &str, kind: Kind) {
        let range = self.selection();
        let cursor = range.start + insert.len();
        self.apply(range, insert, cursor, kind);
    }

    /// Text from the keyboard or an input method.
    pub fn type_text(&mut self, input: &str) {
        let kind = if self.selection().is_empty() {
            Kind::Typing
        } else {
            Kind::Other
        };
        self.replace_selection(input, kind);
    }

    /// Inserts pasted text, with the line breaks of this file.
    pub fn paste(&mut self, input: &str) {
        let unified = input.replace("\r\n", "\n").replace('\r', "\n");
        self.replace_selection(&unified.replace('\n', self.newline), Kind::Other);
    }

    /// Deletes the selected text, if there is any.
    pub fn delete_selection(&mut self) {
        if !self.selection().is_empty() {
            self.replace_selection("", Kind::Other);
        }
    }

    /// Deletes the selection, or the character or word before the cursor.
    pub fn backspace(&mut self, word: bool) {
        if !self.selection().is_empty() {
            return self.delete_selection();
        }
        let start = if word {
            text::previous_word(&self.text, self.cursor)
        } else {
            text::previous_boundary(&self.text, self.cursor)
        };
        let kind = if word { Kind::Other } else { Kind::Backspace };
        self.apply(start..self.cursor, "", start, kind);
    }

    /// Deletes the selection, or the character or word behind the cursor.
    pub fn delete(&mut self, word: bool) {
        if !self.selection().is_empty() {
            return self.delete_selection();
        }
        let end = if word {
            text::next_word(&self.text, self.cursor)
        } else {
            text::next_boundary(&self.text, self.cursor)
        };
        self.apply(self.cursor..end, "", self.cursor, Kind::Other);
    }

    /// Starts a new line with the indentation of this one, for text that is not Markdown.
    pub fn new_line(&mut self) {
        self.delete_selection();
        let start = self.line_range(self.line_of(self.cursor)).start;
        let before = &self.text[start..self.cursor];
        let indent = before.len() - before.trim_start_matches([' ', '\t']).len();
        let insert = format!("{}{}", self.newline, &before[..indent]);
        self.replace_selection(&insert, Kind::Other);
    }

    /// Enter: continues lists and quotes and keeps the indentation.
    pub fn enter(&mut self) {
        self.delete_selection();
        let line = self.line_of(self.cursor);
        let range = self.line_range(line);
        let before = &self.text[range.start..self.cursor];
        match markdown::continuation(before, &self.text[self.cursor..range.end]) {
            markdown::Continuation::Prefix(prefix) => {
                let insert = format!("{}{prefix}", self.newline);
                self.replace_selection(&insert, Kind::Other);
            }
            // Enter on an empty item ends the list.
            markdown::Continuation::End => {
                self.apply(range.start..self.cursor, "", range.start, Kind::Other);
            }
        }
    }

    /// Tab and Shift+Tab: indents the selected lines, or inserts spaces at the cursor.
    pub fn indent(&mut self, outdent: bool) {
        let selection = self.selection();
        let first = self.line_of(selection.start);
        let mut last = self.line_of(selection.end);
        if last > first && selection.end == self.lines[last] {
            last -= 1;
        }
        if !outdent && first == last {
            let column = self.text[self.lines[first]..selection.start]
                .chars()
                .count();
            let spaces = 4 - column % 4;
            return self.replace_selection(&"    "[..spaces], Kind::Other);
        }
        let region = self.lines[first]..self.line_range(last).end;
        let mut out = String::new();
        for (index, line) in (first..=last).enumerate() {
            if index > 0 {
                // Keep each line's own break.
                out.push_str(&self.text[self.line_range(line - 1).end..self.lines[line]]);
            }
            let content = self.line(line);
            if outdent {
                let spaces = content.bytes().take(4).take_while(|&b| b == b' ').count();
                let cut = if content.starts_with('\t') { 1 } else { spaces };
                out.push_str(&content[cut..]);
            } else if !content.is_empty() {
                out.push_str("    ");
                out.push_str(content);
            }
        }
        if out == self.text[region.clone()] {
            return;
        }
        let single = selection.is_empty();
        let removed = region.len().saturating_sub(out.len());
        let end = region.start + out.len();
        let cursor = if single {
            self.cursor.saturating_sub(removed).max(region.start)
        } else {
            end
        };
        let start = region.start;
        self.apply(region, &out, cursor, Kind::Other);
        if !single {
            self.anchor = start;
            if let Some(edit) = self.undo.last_mut() {
                edit.after = (start, end);
            }
        }
    }

    /// Replaces a range as one undo step, byte for byte as given.
    pub fn replace(&mut self, range: Range<usize>, insert: &str) {
        let (start, end) = (self.snap(range.start), self.snap(range.end));
        let cursor = start + insert.len();
        self.apply(start..end.max(start), insert, cursor, Kind::Other);
    }

    /// Changes the whole text to `text` as one undo step. Only the part that differs is
    /// replaced, so the cursor stays with the text around it.
    pub fn set_text(&mut self, text: &str) {
        let (start, old_end, new_end) = text::difference(&self.text, text);
        if start == old_end && start == new_end {
            return;
        }
        let cursor = match self.cursor {
            at if at <= start => at,
            at if at >= old_end => at - old_end + new_end,
            _ => start,
        };
        self.apply(start..old_end, &text[start..new_end], cursor, Kind::Other);
    }

    /// Takes back the last step.
    pub fn undo(&mut self) {
        if let Some(mut edit) = self.undo.pop() {
            self.splice(edit.at, edit.inserted.len(), &edit.removed.clone());
            self.place(edit.before);
            edit.kind = Kind::Other;
            self.redo.push(edit);
        }
    }

    /// Repeats the step that was last taken back.
    pub fn redo(&mut self) {
        if let Some(edit) = self.redo.pop() {
            self.splice(edit.at, edit.removed.len(), &edit.inserted.clone());
            self.place(edit.after);
            self.undo.push(edit);
        }
    }
}
