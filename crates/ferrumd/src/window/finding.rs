//! The find and replace bar.

use std::ops::Range;

use ferrumd_editor::{Editor, Search};
use winit::keyboard::{Key, NamedKey};

use super::{App, Input, Pane};
use crate::canvas::{Canvas, Rect};
use crate::chrome::{Action, BAR_HEIGHT, Hits, Pen};
use crate::folder::{self, Row};
use crate::names::Names;
use crate::sidebar::Panel;
use crate::tab::{Mode, identity};

/// Matches that are remembered and highlighted; more are only counted.
const MATCH_LIMIT: usize = 100_000;

/// The options of a search.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Toggle {
    Case,
    Word,
    Regex,
    /// Search all files of the folder instead of the shown one.
    Folder,
}

/// The state of the bar; matches in the source are kept in its `SourceView`.
pub struct FindBar {
    pub open: bool,
    /// The second row with the replacement is shown.
    pub replacing: bool,
    pub find: Editor,
    pub replace: Editor,
    /// The field that gets the keys; `None` while the text has them.
    pub focus: Option<Input>,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    /// Enter searches the folder instead of the shown file.
    pub folder: bool,
    /// The number of matches, including those beyond `MATCH_LIMIT`.
    total: usize,
    /// Tab and text revision the matches belong to.
    searched: Option<(u64, u64)>,
    /// What is wrong with the regular expression.
    error: Option<String>,
    /// Where a search started, so that it narrows while the pattern is typed.
    origin: usize,
}

impl Default for FindBar {
    fn default() -> Self {
        FindBar {
            open: false,
            replacing: false,
            find: Editor::new(String::new()),
            replace: Editor::new(String::new()),
            focus: None,
            case_sensitive: false,
            whole_word: false,
            regex: false,
            folder: false,
            total: 0,
            searched: None,
            error: None,
            origin: 0,
        }
    }
}

impl FindBar {
    /// The compiled pattern; `None` if the field is empty.
    fn search(&self) -> Option<Result<Search, String>> {
        let pattern = self.find.text();
        (!pattern.is_empty())
            .then(|| Search::new(pattern, self.regex, self.case_sensitive, self.whole_word))
    }

    /// The next search starts at the cursor the user has placed.
    pub fn origin_at(&mut self, editor: &Editor) {
        self.origin = editor.selection().start;
    }

    /// Searches again even though tab and revision are the same.
    pub fn forget_matches(&mut self) {
        self.searched = None;
    }

    /// The height of the bar in pixels, zero while it is closed.
    pub fn height(&self, scale: f32) -> f32 {
        let rows = if self.replacing { 2.0 } else { 1.0 };
        if self.open {
            (BAR_HEIGHT * scale).round() * rows
        } else {
            0.0
        }
    }

    /// Text for the right of the find field.
    fn summary(&self, current: Option<usize>, preview: bool) -> String {
        if let Some(error) = &self.error {
            return error.clone();
        }
        if self.find.text().is_empty() {
            return String::new();
        }
        if preview {
            return if self.total == 0 {
                "No match".to_owned()
            } else {
                String::new()
            };
        }
        match current {
            _ if self.total == 0 => "No match".to_owned(),
            Some(number) => format!("{} of {}", number + 1, self.total),
            None => format!("{} matches", self.total),
        }
    }

    /// Draws the bar. `current` is the number of the selected match, `preview` tells that the
    /// formatted text is searched.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        pen: &mut Pen,
        hits: &mut Hits,
        area: Rect,
        current: Option<usize>,
        preview: bool,
        folder_summary: Option<String>,
    ) {
        let (theme, s) = (pen.theme, pen.scale);
        canvas.rect(area.x, area.y, area.width, area.height, theme.panel);
        canvas.rect(
            area.x,
            area.y + area.height - 1.0,
            area.width,
            1.0,
            theme.line,
        );
        hits.add(area, Action::Nothing);
        let row = (BAR_HEIGHT * s).round();
        let gap = 4.0 * s;
        let height = row - 2.0 * gap;
        let label = 62.0 * s;
        let field = (area.width - 480.0 * s).clamp(80.0 * s, 420.0 * s);
        let place = |x: f32, width: f32, line: f32| Rect {
            x,
            y: area.y + line * row + gap,
            width,
            height,
        };

        let mut x = area.x + label + gap;
        pen.text(
            canvas,
            "Find",
            place(area.x, label, 0.0),
            10.0 * s,
            theme.muted,
            false,
        );
        let entry = place(x, field, 0.0);
        let focused = self.focus == Some(Input::Find);
        pen.field(canvas, hits, entry, &self.find, focused, Input::Find);
        x += field + gap;
        let toggles = [
            ("Aa", self.case_sensitive, Toggle::Case),
            ("W", self.whole_word, Toggle::Word),
            (".*", self.regex, Toggle::Regex),
        ];
        for (name, on, toggle) in toggles {
            let at = place(x, 30.0 * s, 0.0);
            pen.button(canvas, hits, at, name, on, Action::Toggle(toggle));
            x += 32.0 * s;
        }
        let at = place(x, 58.0 * s, 0.0);
        let toggle = Action::Toggle(Toggle::Folder);
        pen.button(canvas, hits, at, "Folder", self.folder, toggle);
        x += 60.0 * s;
        for (name, forward) in [("‹", false), ("›", true)] {
            let at = place(x, 26.0 * s, 0.0);
            pen.button(canvas, hits, at, name, false, Action::Step(forward));
            x += 28.0 * s;
        }
        let close = place(area.x + area.width - 30.0 * s, 26.0 * s, 0.0);
        let room = (close.x - x - gap).max(0.0);
        let summary = match folder_summary {
            Some(summary) if self.folder && self.error.is_none() => summary,
            _ if self.folder => "Enter searches the folder".to_owned(),
            _ => self.summary(current, preview),
        };
        pen.text(
            canvas,
            &summary,
            place(x, room, 0.0),
            6.0 * s,
            theme.muted,
            false,
        );
        pen.button(canvas, hits, close, "×", false, Action::CloseFind);

        if self.replacing {
            let mut x = area.x + label + gap;
            pen.text(
                canvas,
                "Replace",
                place(area.x, label, 1.0),
                10.0 * s,
                theme.muted,
                false,
            );
            let entry = place(x, field, 1.0);
            let focused = self.focus == Some(Input::Replace);
            pen.field(canvas, hits, entry, &self.replace, focused, Input::Replace);
            x += field + gap;
            let one = place(x, 70.0 * s, 1.0);
            pen.button(canvas, hits, one, "Replace", false, Action::Replace);
            let every = place(x + 72.0 * s, 40.0 * s, 1.0);
            pen.button(canvas, hits, every, "All", false, Action::ReplaceAll);
        }
    }
}

impl App {
    /// Replacing happens in the source: show it and let it have the focus.
    fn go_to_source(&mut self) {
        if self.mode() == Mode::View {
            self.set_mode(Mode::Source);
        }
        self.focus = Pane::Source;
    }

    /// Opens the bar, with the selected text as the pattern.
    pub(super) fn open_find(&mut self, replacing: bool) {
        if replacing {
            self.go_to_source();
        }
        let selected = if self.view_has_focus() {
            self.tab().view.selected_text().unwrap_or_default()
        } else {
            self.tab().editor.selected().to_owned()
        };
        let origin = self.tab().editor.selection().start;
        let bar = &mut self.finder;
        if !bar.open {
            bar.replacing = false;
        }
        bar.open = true;
        bar.folder = false;
        bar.replacing |= replacing;
        bar.focus = Some(Input::Find);
        bar.origin = origin;
        if !selected.is_empty() && !selected.contains(['\n', '\r']) {
            bar.find = Editor::new(selected);
        }
        bar.find.select_all();
        bar.searched = None;
        self.refresh_matches();
    }

    /// Closes the bar and removes the highlights in all tabs.
    pub(super) fn close_find(&mut self) {
        self.finder.open = false;
        self.finder.focus = None;
        self.finder.searched = None;
        for tab in &mut self.tabs {
            tab.source.highlights = Vec::new();
        }
    }

    /// Searches the source again if the pattern, the text or the tab changed.
    pub(super) fn refresh_matches(&mut self) {
        let bar = &mut self.finder;
        let tab = &mut self.tabs[self.active];
        let key = Some((tab.id, tab.editor.revision()));
        if !bar.open || bar.searched == key {
            return;
        }
        bar.searched = key;
        bar.error = None;
        let (matches, total) = match bar.search() {
            Some(Ok(search)) => search.find_all(tab.editor.text(), MATCH_LIMIT),
            Some(Err(error)) => {
                bar.error = Some(error);
                (Vec::new(), 0)
            }
            None => (Vec::new(), 0),
        };
        (tab.source.highlights, bar.total) = (matches, total);
    }

    /// The pattern or an option changed: search from where the search started.
    pub(super) fn pattern_changed(&mut self) {
        self.finder.searched = None;
        self.refresh_matches();
        // A search through the folder waits for Enter and leaves the text where it is.
        if self.finder.folder {
            return;
        }
        if self.view_has_focus() {
            self.tab_mut().view.clear_selection();
            self.find_step(true);
        } else {
            let origin = self.finder.origin;
            let matches = &self.tab().source.highlights;
            let next = matches.partition_point(|m| m.start < origin);
            if let Some(found) = matches.get(next).or_else(|| matches.first()).cloned() {
                self.select_match(found);
            }
        }
    }

    /// Switches an option and searches again.
    pub(super) fn toggle_option(&mut self, toggle: Toggle) {
        let bar = &mut self.finder;
        let option = match toggle {
            Toggle::Case => &mut bar.case_sensitive,
            Toggle::Word => &mut bar.whole_word,
            Toggle::Regex => &mut bar.regex,
            Toggle::Folder => &mut bar.folder,
        };
        *option = !*option;
        self.pattern_changed();
    }

    /// Opens the bar for a search through the folder.
    pub(super) fn open_folder_find(&mut self) {
        self.open_find(false);
        self.finder.folder = true;
    }

    /// Searches all files of the sidebar's folder and lists the hits there.
    pub(super) fn search_folder(&mut self) {
        let Some(search) = self.finder.search() else {
            return;
        };
        match search {
            Ok(search) => {
                let open: Vec<_> = self
                    .tabs
                    .iter()
                    .filter(|t| !t.waiting)
                    .filter_map(|t| Some((t.place.as_ref()?, t.editor.text())))
                    .collect();
                let (root, listed) = (self.sidebar.root(), self.sidebar.shown);
                let results = folder::search(root, &search, listed, |path| {
                    let wanted = identity(path);
                    let found = open.iter().find(|(place, _)| **place == wanted);
                    found.map(|&(_, text)| text)
                });
                self.sidebar.results = Some(results);
                self.sidebar.scroll[Panel::Results as usize] = 0.0;
                (self.sidebar.visible, self.sidebar.panel) = (true, Panel::Results);
            }
            Err(error) => self.say(error),
        }
    }

    /// Lets the user type a part of the name of a file.
    pub(super) fn find_file(&mut self) {
        (self.sidebar.visible, self.sidebar.panel) = (true, Panel::Files);
        self.finder.focus = Some(Input::Names);
        let root = self.sidebar.root().to_path_buf();
        self.sidebar.names.start(&root, self.sidebar.shown);
    }

    /// Shows the tree again.
    pub(super) fn end_names(&mut self) {
        self.sidebar.names = Names::default();
        self.sidebar.scroll[Panel::Files as usize] = 0.0;
        self.finder.focus = None;
    }

    /// Keys in the field above the tree.
    pub(super) fn names_key(&mut self, key: &Key, text: Option<&str>, letter: &str, command: bool) {
        match key {
            Key::Named(NamedKey::Escape) => self.end_names(),
            Key::Named(NamedKey::ArrowDown) => self.sidebar.names.select(true),
            Key::Named(NamedKey::ArrowUp) => self.sidebar.names.select(false),
            Key::Named(NamedKey::Enter) => {
                let names = &self.sidebar.names;
                let chosen = names.found.get(names.selected).map(|e| e.path.clone());
                if let Some(path) = chosen
                    && self.open_file(path)
                {
                    self.end_names();
                }
            }
            _ => {
                if self.edit_field(Input::Names, key, text, letter, command) {
                    self.sidebar.names.search();
                }
            }
        }
    }

    /// Opens the file of a hit and selects the match.
    pub(super) fn open_hit(&mut self, index: usize) {
        let results = self.sidebar.results.as_ref();
        let Some(Row::Hit { path, range, .. }) = results.and_then(|r| r.rows.get(index)) else {
            return;
        };
        let (path, range) = (path.clone(), range.clone());
        if !self.open_file(path) {
            return;
        }
        if self.mode() == Mode::View {
            let tab = self.tab_mut();
            tab.view.show_source(range.start);
        } else {
            self.focus = Pane::Source;
            self.select_match(range);
        }
    }

    /// Selects a match in the source and scrolls to it.
    fn select_match(&mut self, found: Range<usize>) {
        self.sync();
        let tab = self.tab_mut();
        tab.editor.set_cursor(found.start, false);
        tab.editor.set_cursor(found.end, true);
        tab.source.forget_column();
        self.reveal();
    }

    /// The number of the match that is selected.
    pub(super) fn current_match(&self) -> Option<usize> {
        let tab = self.tab();
        let selection = tab.editor.selection();
        let matches = &tab.source.highlights;
        let at = matches.partition_point(|m| m.start < selection.start);
        (matches.get(at) == Some(&selection)).then_some(at)
    }

    /// Goes to the next or previous match, around the ends.
    pub(super) fn find_step(&mut self, forward: bool) {
        if !self.finder.open {
            return self.open_find(false);
        }
        if self.view_has_focus() {
            self.sync();
            let Some(Ok(search)) = self.finder.search() else {
                return;
            };
            let tab = &mut self.tabs[self.active];
            let found = tab.view.find(&mut self.fonts, &search, forward);
            // The count only says whether there is anything to find.
            self.finder.total = usize::from(found);
            if found && self.is_writing() {
                self.write_selection();
            }
            return self.follow_scroll(Pane::View);
        }
        self.refresh_matches();
        let selection = self.tab().editor.selection();
        let matches = &self.tab().source.highlights;
        let found = if forward {
            let mut at = matches.partition_point(|m| m.start < selection.end);
            // An empty match at the cursor was found already.
            if matches.get(at) == Some(&selection) {
                at += 1;
            }
            matches.get(at).or_else(|| matches.first())
        } else {
            let at = matches.partition_point(|m| m.start < selection.start);
            at.checked_sub(1)
                .map_or_else(|| matches.last(), |at| matches.get(at))
        };
        if let Some(found) = found.cloned() {
            self.finder.origin = found.start;
            self.select_match(found);
        }
    }

    /// Replaces the selected match and goes to the next; first selects one if none is.
    pub(super) fn replace_one(&mut self) {
        self.go_to_source();
        if self.tab().disk.read_only {
            return self.say(self.tab().read_only_reason());
        }
        let Some(Ok(search)) = self.finder.search() else {
            return;
        };
        let selection = self.tab().editor.selection();
        let template = self.finder.replace.text().to_owned();
        let tab = self.tab_mut();
        if search.replace_at(&mut tab.editor, selection, &template) {
            self.preview_due = None;
            self.reveal();
        }
        self.find_step(true);
    }

    /// Replaces all matches in the shown file as one step.
    pub(super) fn replace_all(&mut self) {
        self.go_to_source();
        if self.tab().disk.read_only {
            return self.say(self.tab().read_only_reason());
        }
        let Some(Ok(search)) = self.finder.search() else {
            return;
        };
        let template = self.finder.replace.text().to_owned();
        let count = search.replace_all(&mut self.tab_mut().editor, &template);
        self.preview_due = None;
        self.reveal();
        self.say(format!(
            "Replaced {count} matches  •  Ctrl+Z undoes all of them"
        ));
    }
}
