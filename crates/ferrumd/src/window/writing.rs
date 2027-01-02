//! Editing the formatted text: the editor holds text and cursor, `compose` says what a key does
//! to the source, and the view shows both.
//!
//! A click into the text starts it and Esc ends it. Until then the keys scroll, as fits a
//! viewer.

use ferrumd_editor::{Editor, next_boundary, previous_boundary};
use winit::keyboard::{Key, NamedKey};

use super::{App, Command, Drag, Pane};
use crate::compose::{Change, Composer, Format};
use crate::tab::{Kind, Mode};

impl App {
    /// Whether the formatted text is being edited.
    pub(super) fn is_writing(&self) -> bool {
        self.mode() == Mode::View && self.tab().view.is_writing()
    }

    /// Starts editing the formatted text at the editor's cursor.
    pub(super) fn start_writing(&mut self) {
        let tab = self.tab_mut();
        tab.refresh_view();
        let (anchor, cursor) = (tab.editor.anchor(), tab.editor.cursor());
        tab.view.write_at(anchor, cursor, true);
        self.show_writing();
    }

    /// Shows a changed text or cursor in the formatted view.
    pub(super) fn show_writing(&mut self) {
        let tab = self.tab_mut();
        tab.refresh_view();
        if tab.view.is_writing() {
            let (anchor, cursor) = (tab.editor.anchor(), tab.editor.cursor());
            tab.view.write_at(anchor, cursor, true);
            if anchor == cursor {
                // For example after undo the cursor can be where nothing is shown.
                let to = self.composer().snapped();
                if to != cursor {
                    let tab = self.tab_mut();
                    tab.editor.set_cursor(to, false);
                    tab.view.write_at(to, to, true);
                }
            }
        }
        // The size of the pane first: the status line may have appeared.
        self.sync();
        let tab = &mut self.tabs[self.active];
        if tab.view.is_writing() {
            tab.view.reveal_cursor(&mut self.fonts);
        }
    }

    /// The document with the editor's cursor. The view must show the current text.
    fn composer(&self) -> Composer<'_> {
        let tab = self.tab();
        Composer {
            document: tab.view.document(),
            newline: tab.editor.newline(),
            anchor: tab.editor.anchor(),
            cursor: tab.editor.cursor(),
        }
    }

    /// Changes the text as `compose` says.
    fn compose(&mut self, change: impl FnOnce(&Composer) -> Option<Change>) {
        if self.tab().disk.read_only {
            return self.say(self.tab().read_only_reason());
        }
        self.tab_mut().refresh_view();
        let Some(change) = change(&self.composer()) else {
            return;
        };
        self.tab_mut().view.forget_column();
        self.edit(|editor| apply(editor, change));
    }

    /// Moves the cursor to a place in the source.
    fn write_to(&mut self, to: Option<usize>, extend: bool) {
        if let Some(to) = to {
            self.tab_mut().editor.set_cursor(to, extend);
            self.show_writing();
        }
    }

    /// Types or pastes text.
    pub(super) fn write_text(&mut self, text: &str) {
        self.compose(|c| c.insert(text));
    }

    /// Deletes the selection.
    pub(super) fn write_deletion(&mut self) {
        self.compose(|c| c.replace_selection(""));
    }

    /// Switches a format of the selected text or the word at the cursor.
    pub(super) fn switch_format(&mut self, format: Format) {
        if self.tab().kind != Kind::Markdown {
            return self.say("Only Markdown files have formats");
        }
        if self.mode() == Mode::View && !self.is_writing() {
            return self.say("Click into the text to edit it");
        }
        self.compose(|c| c.format(format));
    }

    /// Checks or unchecks the box whose state is at `at` in the source.
    pub(super) fn toggle_checkbox(&mut self, at: usize) {
        let tab = self.tab_mut();
        if tab.disk.read_only {
            return self.say("Not valid UTF-8: read-only");
        }
        if tab.view_is_stale() {
            return;
        }
        let (anchor, cursor) = (tab.editor.anchor(), tab.editor.cursor());
        let state = if tab.editor.text()[at..].starts_with(' ') {
            "x"
        } else {
            " "
        };
        tab.editor.replace(at..at + 1, state);
        tab.editor.set_cursor(anchor, false);
        tab.editor.set_cursor(cursor, true);
        tab.refresh_view();
    }

    /// The left button was pressed on the formatted text, at a point of its pane.
    pub(super) fn press_text(&mut self, (x, y): (f32, f32), double: bool, extend: bool) {
        self.tab_mut().refresh_view();
        let command = self.held().command();
        let tab = &mut self.tabs[self.active];
        let writing = tab.view.is_writing();
        // While writing a click on a link is for its text; with Ctrl or Cmd it follows the link.
        if (!writing || command) && !double && tab.view.link_at(&mut self.fonts, x, y).is_some() {
            self.drag = Drag::Pressed(self.pointer.0, self.pointer.1);
            if let Some(at) = tab.view.hit(&mut self.fonts, x, y)
                && !writing
            {
                tab.view.start_selection(at);
            }
            return;
        }
        if double && !extend {
            if let Some(at) = tab.view.hit(&mut self.fonts, x, y) {
                tab.view.select_word(at);
            }
            if let Some((start, end)) = tab.view.selected_source() {
                tab.editor.set_cursor(start, false);
                tab.editor.set_cursor(end, true);
            }
            self.drag = Drag::None;
            return self.start_writing();
        }
        if !extend && tab.view.is_below(&mut self.fonts, y) {
            let end = tab.editor.text().len();
            tab.editor.set_cursor(end, false);
            self.drag = Drag::None;
            self.start_writing();
            return self.compose(|c| c.beyond(true));
        }
        if let Some(at) = tab.view.source_at(&mut self.fonts, x, y) {
            tab.editor.set_cursor(at, extend && writing);
            tab.view.forget_column();
            tab.view.write_at(tab.editor.anchor(), at, false);
            self.drag = Drag::Selecting(Pane::View);
        }
    }

    /// The pointer moved to a point of the pane while it selects.
    pub(super) fn drag_text(&mut self, (x, y): (f32, f32)) {
        let tab = &mut self.tabs[self.active];
        if let Some(at) = tab.view.source_at(&mut self.fonts, x, y) {
            tab.editor.set_cursor(at, true);
            tab.view.write_at(tab.editor.anchor(), at, false);
        }
    }

    /// Selects in the editor what a search has selected in the view.
    pub(super) fn write_selection(&mut self) {
        let tab = self.tab_mut();
        if let Some((start, end)) = tab.view.selected_source() {
            tab.editor.set_cursor(start, false);
            tab.editor.set_cursor(end, true);
            tab.view.write_at(start, end, true);
        }
    }

    /// Moves the cursor by a page and scrolls along.
    fn write_page(&mut self, down: bool, extend: bool) {
        let tab = &mut self.tabs[self.active];
        let Some((x, y, height)) = tab.view.caret(&mut self.fonts) else {
            return self.show_writing();
        };
        let page = tab.view.page();
        let before = tab.view.place_marker();
        let pixels = if down { page } else { -page };
        tab.view.scroll(&mut self.fonts, pixels);
        // At the ends of the document the cursor goes on alone.
        let y = if tab.view.place_marker() == before {
            if down { f32::MAX } else { 0.0 }
        } else {
            y + height / 2.0
        };
        let to = tab.view.source_at(&mut self.fonts, x, y);
        self.write_to(to, extend);
    }

    /// Keys while the formatted text is edited.
    pub(super) fn write_key(&mut self, key: &Key, text: Option<&str>, letter: &str, command: bool) {
        // Keys belong to the input method while it is composing.
        if self.tab().view.is_composing() {
            return;
        }
        let shift = self.modifiers.shift_key();
        self.sync();
        if let Key::Named(key) = *key {
            let forward = matches!(
                key,
                NamedKey::ArrowRight | NamedKey::ArrowDown | NamedKey::PageDown | NamedKey::End
            );
            if !matches!(key, NamedKey::ArrowUp | NamedKey::ArrowDown) {
                self.tab_mut().view.forget_column();
            }
            match key {
                NamedKey::BrowserBack => return self.back(),
                NamedKey::ArrowLeft | NamedKey::ArrowRight => {
                    let selection = self.tab().editor.selection();
                    let to = if selection.is_empty() || shift || command {
                        self.composer().step(forward, command)
                    } else if forward {
                        Some(selection.end)
                    } else {
                        Some(selection.start)
                    };
                    return self.write_to(to, shift);
                }
                NamedKey::ArrowUp | NamedKey::ArrowDown => {
                    let tab = &mut self.tabs[self.active];
                    let to = tab.view.line_step(&mut self.fonts, forward);
                    if to.is_none() && !shift {
                        return self.compose(|c| c.beyond(forward));
                    }
                    return self.write_to(to, shift);
                }
                NamedKey::PageUp | NamedKey::PageDown => return self.write_page(forward, shift),
                NamedKey::Home | NamedKey::End if command => {
                    let end = self.tab().editor.text().len();
                    self.write_to(Some(if forward { end } else { 0 }), shift);
                    let to = self.composer().snapped();
                    return self.write_to(Some(to), shift);
                }
                NamedKey::Home | NamedKey::End => {
                    let tab = &mut self.tabs[self.active];
                    let to = tab.view.line_end(&mut self.fonts, forward);
                    return self.write_to(to, shift);
                }
                NamedKey::Backspace | NamedKey::Delete => {
                    if !self.tab().editor.selection().is_empty() {
                        return self.write_deletion();
                    }
                    return self.compose(|c| match key {
                        NamedKey::Backspace => c.backspace(command),
                        _ => c.delete(command),
                    });
                }
                NamedKey::Enter => {
                    if !self.tab().editor.selection().is_empty() {
                        self.write_deletion();
                    }
                    return self.compose(|c| if shift { c.line_break() } else { c.enter() });
                }
                NamedKey::Tab => return self.compose(|c| c.tab(shift)),
                NamedKey::Escape => return self.tab_mut().view.stop_writing(),
                NamedKey::Insert if command => {
                    self.copy();
                    return;
                }
                NamedKey::Insert if shift => return self.paste(),
                _ => {}
            }
        }
        if command {
            match letter {
                "a" => self.command(Command::SelectAll, None),
                "c" if shift => self.command(Command::CopyPlain, None),
                "c" => self.command(Command::Copy, None),
                "x" => self.command(Command::Cut, None),
                "v" => self.paste(),
                _ => {}
            }
        } else if self.held().types()
            && let Some(text) = text
            && !text.chars().any(char::is_control)
        {
            self.write_text(text);
        }
    }
}

/// Makes a change in the editor, in the way that lets it join single keys to one undo step.
fn apply(editor: &mut Editor, change: Change) {
    let (at, text) = (editor.cursor(), editor.text());
    let range = change.range.clone();
    let caret = editor.selection().is_empty();
    if change.is_move() {
        editor.set_cursor(change.cursor, false);
    } else if caret
        && range == (at..at)
        && change.cursor == at + change.insert.len()
        && next_boundary(&change.insert, 0) == change.insert.len()
    {
        editor.type_text(&change.insert);
    } else if caret
        && change.insert.is_empty()
        && range.end == at
        && change.cursor == range.start
        && previous_boundary(text, at) == range.start
    {
        editor.backspace(false);
    } else {
        editor.replace(range, &change.insert);
        editor.set_cursor(change.anchor.unwrap_or(change.cursor), false);
        editor.set_cursor(change.cursor, true);
    }
}
