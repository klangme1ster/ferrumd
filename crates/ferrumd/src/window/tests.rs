//! The flows in which text could get lost, run without a window.

use super::*;
use crate::tab::Foreign;
use std::fs;

fn app(name: &str, content: &[u8]) -> (App, PathBuf) {
    let folder = std::env::temp_dir().join(format!("ferrumd-{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).expect("temp folder");
    let path = folder.join("a.md");
    fs::write(&path, content).expect("write");
    let args = Args {
        files: vec![path.clone()],
        folder: None,
        split: false,
        sidebar: false,
        edit: true,
        dark: false,
        theme: None,
        timing: false,
        screenshot: None,
        size: Some((800, 600)),
        at: None,
    };
    let loaded = load(args.files.first()).expect("load");
    (
        App::new(Instant::now(), args, loaded, FontSystem::new()),
        path,
    )
}

fn read(path: &PathBuf) -> String {
    fs::read_to_string(path).expect("read")
}

#[test]
fn unsaved_changes_need_a_second_request_to_be_dropped() {
    let (mut app, path) = app("quit", b"text\n");
    assert!(app.may_quit(None));
    app.edit(|e| e.type_text("new "));
    assert!(!app.may_quit(None));
    let previous = app.confirm.take();
    assert!(app.may_quit(previous));

    // Neither another file nor a reload replaces the text just like that.
    assert!(!app.open_file(path.with_file_name("b.md")));
    app.reload(None);
    assert_eq!(app.tab_mut().editor.text(), "new text\n");
    let previous = app.confirm.take();
    app.reload(previous);
    assert_eq!(app.tab_mut().editor.text(), "text\n");
    assert_eq!(read(&path), "text\n");
}

#[test]
fn saving_asks_before_overwriting_foreign_changes() {
    let (mut app, path) = app("save", b"one\r\n");
    app.edit(Editor::enter);
    app.save(None);
    assert_eq!(read(&path), "\r\none\r\n");
    assert!(!app.tab_mut().editor.is_modified());

    fs::write(&path, "theirs").expect("write");
    app.edit(|e| e.type_text("x"));
    app.save(None);
    assert_eq!(read(&path), "theirs");
    assert!(app.tab_mut().editor.is_modified());
    let previous = app.confirm.take();
    app.save(previous);
    assert_eq!(read(&path), "\r\nxone\r\n");
}

#[test]
fn a_file_that_is_not_utf8_cannot_be_changed() {
    let (mut app, path) = app("latin1", b"gr\xfcn");
    app.edit(|e| e.type_text("x"));
    assert!(!app.tab_mut().editor.is_modified());
    app.save(None);
    assert_eq!(fs::read(&path).expect("read"), b"gr\xfcn");
}

#[test]
fn the_view_shows_edits_and_the_place_is_kept() {
    let source = "# Title\n\ntext\n\n".repeat(200);
    let (mut app, _) = app("modes", source.as_bytes());
    app.toggle_mode();
    app.tab_mut().view.show_source(source.len() / 2);
    let top = app.tab_mut().view.top_source();
    app.toggle_mode();
    assert_eq!(app.tab_mut().editor.cursor(), top);
    app.edit(|e| e.type_text("## New\n\n"));
    app.toggle_mode();
    assert_eq!(app.tab().view_revision, app.tab().editor.revision());
    app.tab_mut().view.select_all();
    assert!(
        app.tab_mut()
            .view
            .selected_text()
            .expect("text")
            .contains("New")
    );
}

#[test]
fn every_file_keeps_its_own_unsaved_text() {
    let (mut app, path) = app("tabs", b"first\n");
    let other = path.with_file_name("b.md");
    fs::write(&other, "second\n").expect("write");
    app.edit(|e| e.type_text("new "));
    assert!(app.open_file(other.clone()));
    assert_eq!((app.tabs.len(), app.active), (2, 1));
    assert_eq!(app.tab().editor.text(), "second\n");
    // Opening it again shows the same tab.
    assert!(app.open_file(path.clone()));
    assert_eq!((app.tabs.len(), app.active), (2, 0));
    assert_eq!(app.tab().editor.text(), "new first\n");

    // Quitting asks and shows the text at risk, even from another tab.
    app.activate(1);
    assert!(!app.may_quit(None));
    assert_eq!(app.active, 0);

    // Closing it needs a second request.
    app.confirm = None;
    app.activate(1);
    app.close(0, None);
    assert_eq!((app.tabs.len(), app.active), (2, 0));
    let previous = app.confirm.take();
    app.close(0, previous);
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tab().editor.text(), "second\n");
    assert_eq!(read(&path), "first\n");
    // The start screen follows the last tab, and the program goes on.
    ctrl(&mut app, "w");
    assert_eq!((app.tabs.len(), app.tab().name()), (1, "Welcome".into()));
    ctrl(&mut app, "w");
    assert!(!app.exit && app.tab().welcome);
    draw(&mut app);
    // It gives way to the next file.
    assert!(app.open_file(path));
    assert_eq!((app.tabs.len(), app.tab().name()), (1, "a.md".into()));
}

#[test]
fn a_confirmation_does_not_carry_over_to_another_tab() {
    let (mut app, path) = app("confirm", b"first\n");
    let other = path.with_file_name("b.md");
    fs::write(&other, "second\n").expect("write");
    app.edit(|e| e.type_text("a"));
    assert!(app.open_file(other));
    app.edit(|e| e.type_text("b"));
    app.close(1, None);
    let previous = app.confirm.take();
    // Asked for the second tab, the first one is not closed by it.
    app.close(0, previous);
    assert_eq!(app.tabs.len(), 2);
}

#[test]
fn the_preview_follows_the_source_in_split_mode() {
    let source = "# Title\n\ntext\n\n".repeat(200);
    let (mut app, _) = app("split", source.as_bytes());
    app.set_mode(Mode::Split);
    let mut pixels = vec![0; 800 * 600];
    app.travel(|e| e.set_cursor(e.text().len() / 2, false));
    app.edit(|e| e.type_text("## Middle\n\n"));
    app.render(&mut Canvas::new(&mut pixels, 800, 600));
    assert!(!app.tab().view_is_stale());
    // The preview is at the same place as the source.
    let top = app.tab().view.top_source();
    assert!(top.abs_diff(app.tab().editor.cursor()) < 800, "{top}");

    // Scrolling either side moves the other one.
    app.scroll(Pane::Source, -100_000.0);
    assert_eq!(app.tab().view.top_source(), 0);
    app.scroll(Pane::View, 3000.0);
    assert!(app.tab().source.top_line() > 0);
}

#[test]
fn a_long_text_is_formatted_after_a_pause() {
    let source = "text\n\n".repeat(LIVE_PREVIEW_LIMIT / 5);
    let (mut app, _) = app("pause", source.as_bytes());
    app.set_mode(Mode::Split);
    app.edit(|e| e.type_text("x"));
    app.refresh_preview();
    assert!(app.tab().view_is_stale());
    std::thread::sleep(PREVIEW_PAUSE);
    app.refresh_preview();
    assert!(!app.tab().view_is_stale());
}

#[test]
fn every_mode_draws_in_any_window_size() {
    let (mut app, _) = app("sizes", b"# Head\n\n## Sub\n\ntext [a](#head)\n");
    app.sidebar.visible = true;
    for (width, height) in [(1, 1), (60, 40), (800, 600)] {
        app.size = (width, height);
        for mode in [Mode::View, Mode::Split, Mode::Source] {
            app.set_mode(mode);
            for panel in [Panel::Files, Panel::Outline] {
                app.sidebar.panel = panel;
                let mut pixels = vec![0; width as usize * height as usize];
                let mut canvas = Canvas::new(&mut pixels, width as usize, height as usize);
                app.render(&mut canvas);
            }
        }
    }
    assert_eq!(app.sidebar.headings.len(), 2);
}

/// The key for shortcuts on this system.
const COMMAND: ModifiersState = if keys::MAC {
    ModifiersState::SUPER
} else {
    ModifiersState::CONTROL
};

/// What is held for the larger step of a named key: Ctrl, on a Mac Option for words, Cmd for the
/// whole text and Ctrl for tabs.
fn held_for(key: &Key) -> ModifiersState {
    match key {
        Key::Named(NamedKey::Tab | NamedKey::PageUp | NamedKey::PageDown) => {
            ModifiersState::CONTROL
        }
        Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) if keys::MAC => ModifiersState::ALT,
        _ => COMMAND,
    }
}

fn press_keys(app: &mut App, ctrl: bool, keys: &[Key]) {
    for key in keys {
        app.modifiers = if ctrl {
            held_for(key)
        } else {
            ModifiersState::empty()
        };
        let text = match key {
            Key::Character(c) if !ctrl => Some(c.as_str()),
            _ => None,
        };
        app.key(key, text);
    }
    app.hold(ModifiersState::empty());
}

fn typed(app: &mut App, text: &str) {
    for c in text.chars() {
        press_keys(app, false, &[Key::Character(c.to_string().as_str().into())]);
    }
}

fn ctrl(app: &mut App, letter: &str) {
    press_keys(app, true, &[Key::Character(letter.into())]);
}

fn named(app: &mut App, key: NamedKey) {
    press_keys(app, false, &[Key::Named(key)]);
}

fn draw(app: &mut App) {
    let mut pixels = vec![0; 1000 * 800];
    app.size = (1000, 800);
    app.render(&mut Canvas::new(&mut pixels, 1000, 800));
}

#[test]
fn find_walks_through_the_matches_and_replaces_them() {
    let (mut app, _) = app("find", b"one two\nTwo one two\n");
    ctrl(&mut app, "f");
    typed(&mut app, "two");
    draw(&mut app);
    assert_eq!(app.tab().editor.selection(), 4..7);
    assert_eq!((app.current_match(), app.finder.open), (Some(0), true));
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.tab().editor.selection(), 16..19);
    // Around the end, and backwards again.
    named(&mut app, NamedKey::F3);
    assert_eq!(app.tab().editor.selection(), 4..7);
    press_keys(&mut app, false, &[Key::Named(NamedKey::F3)]);
    app.find_step(false);
    assert_eq!(app.tab().editor.selection(), 4..7);
    // The text was never typed into.
    assert!(!app.tab().editor.is_modified());

    ctrl(&mut app, "h");
    named(&mut app, NamedKey::Tab);
    typed(&mut app, "2");
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.tab().editor.text(), "one 2\nTwo one two\n");
    assert_eq!(app.tab().editor.selected(), "Two");
    app.replace_all();
    assert_eq!(app.tab().editor.text(), "one 2\n2 one 2\n");
    named(&mut app, NamedKey::Escape);
    assert!(!app.finder.open && app.tab().source.highlights.is_empty());
    ctrl(&mut app, "z");
    assert_eq!(app.tab().editor.text(), "one 2\nTwo one two\n");
}

#[test]
fn find_in_the_preview_selects_shown_text() {
    let (mut app, _) = app("findview", b"**bo**ld\n\ntext\n\nbold\n");
    app.set_mode(Mode::View);
    draw(&mut app);
    ctrl(&mut app, "f");
    typed(&mut app, "bold");
    // The markers are not part of the shown text.
    assert_eq!(app.tab().view.selected_text().as_deref(), Some("bold"));
    let first = app.tab().view.place_marker();
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.tab().view.selected_text().as_deref(), Some("bold"));
    assert_eq!(app.tab().view.place_marker(), first);
    typed(&mut app, "x");
    assert_eq!(app.tab().view.selected_text(), None);
    assert_eq!(app.mode, Mode::View);
}

#[test]
fn an_invalid_expression_changes_nothing() {
    let (mut app, _) = app("regex", b"a(b\n");
    ctrl(&mut app, "h");
    app.toggle_option(Toggle::Regex);
    typed(&mut app, "(");
    draw(&mut app);
    app.replace_all();
    assert!(!app.tab().editor.is_modified());
}

#[test]
fn a_new_text_is_saved_under_a_name_without_overwriting_by_accident() {
    let (mut app, path) = app("saveas", b"existing\n");
    ctrl(&mut app, "n");
    typed(&mut app, "fresh");
    ctrl(&mut app, "s");
    assert!(app.dialog.is_some());
    typed(&mut app, "a.md");
    // The file is open in the other tab.
    named(&mut app, NamedKey::Enter);
    assert!(app.dialog.is_some());
    app.close(0, None);
    typed(&mut app, "x");
    press_keys(&mut app, false, &[Key::Named(NamedKey::Backspace)]);
    named(&mut app, NamedKey::Enter);
    // Now it only exists: the first request asks, the second one overwrites.
    assert_eq!(read(&path), "existing\n");
    assert!(app.dialog.is_some());
    named(&mut app, NamedKey::Enter);
    assert!(app.dialog.is_none());
    assert_eq!(read(&path), "fresh");
    assert!(!app.tab().editor.is_modified());
    assert_eq!(
        app.tab().file.as_deref().map(identity),
        Some(identity(&path))
    );
}

#[test]
fn the_dialog_opens_files_and_folders() {
    let (mut app, path) = app("open", b"first\n");
    let folder = path.with_file_name("notes");
    fs::create_dir_all(&folder).expect("folder");
    fs::write(folder.join("deep.md"), "deep\n").expect("write");
    ctrl(&mut app, "o");
    // Enter takes the best match: first the folder, then the file in it.
    typed(&mut app, "not");
    named(&mut app, NamedKey::Enter);
    typed(&mut app, "dee");
    draw(&mut app);
    named(&mut app, NamedKey::Enter);
    assert!(app.dialog.is_none());
    assert_eq!(app.tab().editor.text(), "deep\n");

    app.open_dialog(Purpose::OpenFolder);
    draw(&mut app);
    named(&mut app, NamedKey::Enter);
    assert!(app.dialog.is_none() && app.sidebar.visible);
    assert_eq!(app.sidebar.root(), identity(&folder));

    app.open_dialog(Purpose::OpenFile);
    typed(&mut app, "missing.md");
    named(&mut app, NamedKey::Enter);
    assert!(app.dialog.is_some());
    named(&mut app, NamedKey::Escape);
    assert!(app.dialog.is_none());
}

#[test]
fn menus_run_commands_and_keep_confirmations() {
    let (mut app, _) = app("menu", b"text\n");
    app.edit(|e| e.type_text("x"));
    // File > Close Tab, twice, with the keyboard.
    for expected in [false, true] {
        named(&mut app, NamedKey::F10);
        draw(&mut app);
        for _ in 0..7 {
            named(&mut app, NamedKey::ArrowDown);
        }
        assert_eq!(
            app.menu.and_then(|open| open.command()),
            Some(Command::CloseTab)
        );
        named(&mut app, NamedKey::Enter);
        assert_eq!((app.tab().welcome, app.exit), (expected, false));
    }
}

fn click(app: &mut App, x: f32, y: f32) {
    app.pointer = (f64::from(x), f64::from(y));
    app.last_click = None;
    app.press();
}

fn drag_to(app: &mut App, x: f32, y: f32) {
    app.pointer = (f64::from(x), f64::from(y));
    app.moved();
    app.release();
}

#[test]
fn the_edges_of_the_panes_can_be_dragged() {
    let (mut app, _) = app("edges", b"text\n");
    app.set_mode(Mode::Split);
    app.sidebar.visible = true;
    draw(&mut app);
    click(&mut app, 240.0, 300.0);
    drag_to(&mut app, 300.0, 300.0);
    assert_eq!(app.layout().bar.x, 300.0);
    draw(&mut app);
    let line = app.layout().divider.expect("divider");
    click(&mut app, line.x + 2.0, 300.0);
    drag_to(&mut app, 900.0, 300.0);
    let source = app.layout().source.expect("source");
    assert!(source.width > 500.0 && app.layout().view.expect("view").width > 90.0);
}

#[test]
fn the_menu_button_stays_in_the_corner_and_its_sections_switch() {
    let (mut app, _) = app("hamburger", b"text\n");
    for sidebar in [false, true] {
        app.sidebar.visible = sidebar;
        draw(&mut app);
        click(&mut app, 10.0, 10.0);
        assert!(app.menu.is_some());
        draw(&mut app);
        // The third section, "View".
        click(&mut app, 30.0, 32.0 + 4.0 + 2.5 * 24.0);
        assert_eq!(app.menu.map(|open| open.menu), Some(2));
        draw(&mut app);
        click(&mut app, 10.0, 10.0);
        assert!(app.menu.is_none());
    }
}

#[test]
fn dragging_in_a_field_selects() {
    let (mut app, _) = app("fielddrag", b"some text\n");
    ctrl(&mut app, "f");
    typed(&mut app, "text");
    draw(&mut app);
    // Behind the label of the find field.
    click(&mut app, 70.0, 48.0);
    drag_to(&mut app, 400.0, 48.0);
    assert_eq!(app.finder.find.selected(), "text");
}

#[test]
fn recent_files_and_settings_come_back() {
    let (mut app, path) = app("recent", b"first\n");
    let other = path.with_file_name("b.md");
    fs::write(&other, "second\n").expect("write");
    let store = path.with_file_name("state");
    let _ = fs::remove_file(&store);
    app.restore_memory(store.clone());
    assert!(app.open_file(other.clone()));
    app.split = 0.3;
    app.store_memory();

    let kept = State::load(&store);
    assert_eq!(kept.recent, [identity(&other), identity(&path)]);
    assert_eq!(kept.split, Some(0.3));

    app.close(app.active, None);
    ctrl(&mut app, "r");
    typed(&mut app, "b.md");
    draw(&mut app);
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.tab().editor.text(), "second\n");
}

#[test]
fn foreign_changes_are_loaded_only_into_an_unchanged_text() {
    let (mut app, path) = app("focus", b"one\n");
    fs::write(&path, "two\n").expect("write");
    app.check_disk();
    assert_eq!(app.tab().editor.text(), "two\n");
    app.edit(|e| e.type_text("mine "));
    fs::write(&path, "three\n").expect("write");
    app.check_disk();
    assert_eq!(app.tab().editor.text(), "mine two\n");
    // And saving still asks.
    app.save(None);
    assert_eq!(read(&path), "three\n");
}

#[test]
fn hits_in_the_folder_open_their_file_at_the_match() {
    let (mut app, path) = app("folderfind", b"nothing here\n");
    fs::write(path.with_file_name("b.md"), "one\ntwo needle\n").expect("write");
    app.sidebar
        .set_root(identity(path.parent().expect("folder")));
    press_keys(&mut app, false, &[]);
    app.open_folder_find();
    typed(&mut app, "needle");
    named(&mut app, NamedKey::Enter);
    draw(&mut app);
    let results = app.sidebar.results.as_ref().expect("results");
    assert_eq!((results.hits, app.sidebar.panel), (1, Panel::Results));
    app.act(Action::Hit(1), None);
    assert_eq!(app.tab().editor.selected(), "needle");
    assert_eq!(app.tabs.len(), 2);
}

#[test]
fn a_tab_in_the_background_is_checked_when_shown_and_reloading_can_be_undone() {
    let (mut app, path) = app("background", b"one\n");
    let other = path.with_file_name("b.md");
    fs::write(&other, "second\n").expect("write");
    assert!(app.open_file(other));
    fs::write(&path, "changed elsewhere\n").expect("write");
    app.activate(0);
    assert_eq!(app.tab().editor.text(), "changed elsewhere\n");
    assert!(!app.tab().editor.is_modified());
    ctrl(&mut app, "z");
    assert_eq!(app.tab().editor.text(), "one\n");
    assert!(app.tab().editor.is_modified());
    // The old text can be saved again without a question: its base is what is on disk.
    app.save(None);
    assert_eq!(read(&path), "one\n");
}

#[test]
fn unsaved_texts_come_back_after_an_unexpected_end() {
    let (mut first, path) = app("crash", b"on disk\n");
    let copies = path.with_file_name("recovery");
    let _ = fs::remove_dir_all(&copies);
    first.recover(copies.clone());
    first.edit(|e| e.type_text("unsaved "));
    ctrl(&mut first, "n");
    typed(&mut first, "nameless");
    first.write_copies();
    // Gone without saving or cleaning up.
    drop(first);

    let args = Args {
        files: Vec::new(),
        folder: None,
        split: false,
        sidebar: false,
        edit: false,
        dark: false,
        theme: None,
        timing: false,
        screenshot: None,
        size: Some((800, 600)),
        at: None,
    };
    let start = || {
        let loaded = load(None).expect("welcome");
        App::new(Instant::now(), args.clone(), loaded, FontSystem::new())
    };
    let mut second = start();
    second.recover(copies.clone());
    let texts: Vec<&str> = second.tabs.iter().map(|t| t.editor.text()).collect();
    assert_eq!(texts, ["unsaved on disk\n", "nameless"]);
    assert!(second.tabs.iter().all(|t| t.editor.is_modified()));
    assert_eq!(read(&path), "on disk\n");

    // Saving removes the copy; ending on purpose removes the rest.
    second.activate(0);
    second.save(None);
    assert_eq!(read(&path), "unsaved on disk\n");
    second.tend_copies();
    second.recovery.as_mut().expect("recovery").discard();
    let mut third = start();
    third.recover(copies);
    assert_eq!(third.tabs.len(), 1);
    assert!(!third.tab().editor.is_modified());
}

#[test]
fn changes_to_the_shown_file_are_noticed_without_any_input() {
    let (mut app, path) = app("watch", b"one\n");
    app.set_mode(Mode::View);
    app.poll_disk();
    assert!(!app.poll_disk());
    // Unchanged here: taken over at once.
    fs::write(&path, "from outside\n").expect("write");
    assert!(app.poll_disk());
    assert_eq!(app.tab().editor.text(), "from outside\n");
    // The keys named in the message work, also from the preview.
    let message = app.message.clone().expect("message");
    assert!(message.contains("Ctrl+Z"));
    ctrl(&mut app, "z");
    assert_eq!(app.tab().editor.text(), "one\n");
    app.edit(Editor::redo);
    app.set_mode(Mode::View);

    // With unsaved changes: a notice that stays, until it is resolved.
    app.edit(|e| e.type_text("mine "));
    fs::write(&path, "again from outside\n").expect("write");
    assert!(app.poll_disk());
    assert_eq!(app.tab().editor.text(), "mine from outside\n");
    named(&mut app, NamedKey::ArrowDown);
    draw(&mut app);
    assert_eq!(app.tab().foreign, Some(Foreign::Changed));
    assert!(app.status_text().contains("Changed on disk"));
    assert!(app.layout().status.height > 0.0);
    ctrl(&mut app, "s");
    ctrl(&mut app, "s");
    assert_eq!(app.tab().foreign, None);
    assert_eq!(read(&path), "mine from outside\n");

    fs::remove_file(&path).expect("remove");
    app.poll_disk();
    assert_eq!(app.tab().foreign, Some(Foreign::Removed));
}

#[test]
fn a_deleted_file_can_be_written_again_without_changes() {
    let (mut app, path) = app("deleted", b"precious\n");
    app.poll_disk();
    fs::remove_file(&path).expect("remove");
    app.poll_disk();
    assert_eq!(app.tab().foreign, Some(Foreign::Removed));
    // As the notice says: twice.
    ctrl(&mut app, "s");
    assert!(!path.exists());
    ctrl(&mut app, "s");
    assert_eq!(read(&path), "precious\n");
    assert_eq!(app.tab().foreign, None);
}

#[test]
fn a_copy_is_recovered_even_if_its_file_became_unreadable() {
    let (mut first, path) = app("lostcopy", b"on disk\n");
    let copies = path.with_file_name("recovery");
    let _ = fs::remove_dir_all(&copies);
    first.recover(copies.clone());
    first.edit(|e| e.type_text("unsaved "));
    first.write_copies();
    drop(first);
    fs::write(&path, b"gr\xfcn").expect("write");

    let (mut second, _) = app("lostcopy2", b"other\n");
    second.recover(copies);
    let found = second.tabs.iter().find(|t| t.editor.is_modified());
    assert_eq!(found.expect("restored").editor.text(), "unsaved on disk\n");
    assert_eq!(fs::read(&path).expect("read"), b"gr\xfcn");
}

#[test]
fn going_back_leads_to_the_text_the_link_was_in() {
    let (mut app, path) = app("back", b"[b](b.md)\n");
    fs::write(path.with_file_name("b.md"), "second\n").expect("write");
    app.set_mode(Mode::View);
    app.follow("b.md");
    assert_eq!(app.tab().editor.text(), "second\n");
    app.back();
    assert_eq!(app.active, 0);

    // From a text without a file there are only links within it.
    ctrl(&mut app, "n");
    app.edit(|e| e.paste("# Top\n\n[t](#top)\n"));
    app.set_mode(Mode::View);
    let nameless = app.active;
    app.follow("#top");
    app.activate(0);
    app.back();
    assert_eq!(app.active, nameless);
}

#[test]
fn an_expression_that_matches_nothing_visible_does_not_stop_the_search() {
    let (mut app, _) = app("emptymatch", b"abc\n\nxx\n");
    app.set_mode(Mode::View);
    ctrl(&mut app, "f");
    app.toggle_option(Toggle::Regex);
    typed(&mut app, "x*");
    draw(&mut app);
    assert_eq!(app.tab().view.selected_text().as_deref(), Some("xx"));
}

#[test]
fn shortcuts_change_what_is_shown() {
    let (mut app, path) = app("shortcuts", b"first\n");
    fs::write(path.with_file_name("b.md"), "second\n").expect("write");
    assert!(app.open_file(path.with_file_name("b.md")));
    let tab = [Key::Named(NamedKey::Tab)];
    press_keys(&mut app, true, &tab);
    assert_eq!(app.active, 0);
    press_keys(&mut app, true, &[Key::Named(NamedKey::PageUp)]);
    assert_eq!(app.active, 1);
    press_keys(&mut app, true, &[Key::Named(NamedKey::PageDown)]);
    assert_eq!(app.active, 0);

    ctrl(&mut app, "p");
    assert_eq!(app.mode, Mode::Split);
    assert!(app.checked().contains(&Command::Split));
    ctrl(&mut app, "p");
    assert_eq!(app.mode, Mode::Source);
    ctrl(&mut app, "e");
    assert_eq!(app.mode, Mode::View);

    let dark = app.dark;
    ctrl(&mut app, "d");
    assert_eq!((app.dark, app.tab().view.theme().dark), (!dark, !dark));
    // The other tab follows when it is shown.
    app.activate(1);
    assert_eq!(app.tab().view.theme().dark, !dark);

    let sidebar = app.sidebar.visible;
    ctrl(&mut app, "j");
    assert_eq!(app.sidebar.visible, !sidebar);
    ctrl(&mut app, "+");
    assert!(app.zoom > 1.0);
    ctrl(&mut app, "0");
    ctrl(&mut app, "-");
    assert!(app.zoom < 1.0);
    ctrl(&mut app, "w");
    assert_eq!((app.tabs.len(), app.exit), (1, false));
    ctrl(&mut app, "q");
    assert!(app.exit);
}

#[test]
fn keys_move_and_edit_in_the_source() {
    let (mut app, _) = app("sourcekeys", b"one two\nthree\n");
    draw(&mut app);
    named(&mut app, NamedKey::End);
    assert_eq!(app.tab().editor.cursor(), 7);
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.tab().editor.cursor(), 13);
    named(&mut app, NamedKey::ArrowUp);
    // The column of the longer line is kept.
    assert_eq!(app.tab().editor.cursor(), 7);
    press_keys(&mut app, true, &[Key::Named(NamedKey::ArrowLeft)]);
    assert_eq!(app.tab().editor.cursor(), 4);
    app.modifiers = ModifiersState::SHIFT;
    app.key(&Key::Named(NamedKey::ArrowRight), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.tab().editor.selected(), "t");
    named(&mut app, NamedKey::Escape);
    named(&mut app, NamedKey::Backspace);
    named(&mut app, NamedKey::Delete);
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Tab);
    assert_eq!(app.tab().editor.text(), "one \n    o\nthree\n");
    for _ in 0..4 {
        ctrl(&mut app, "z");
    }
    assert_eq!(app.tab().editor.text(), "one two\nthree\n");
    ctrl(&mut app, "y");
    assert!(app.tab().editor.is_modified());
    press_keys(&mut app, true, &[Key::Named(NamedKey::End)]);
    assert_eq!(app.tab().editor.cursor(), app.tab().editor.text().len());
    ctrl(&mut app, "a");
    typed(&mut app, "x");
    assert_eq!(app.tab().editor.text(), "x");
    assert!(app.status_text().contains("line 1, column 2"));
}

#[test]
fn keys_scroll_the_preview() {
    let (mut app, _) = app("viewkeys", "text\n\n".repeat(300).as_bytes());
    app.set_mode(Mode::View);
    draw(&mut app);
    let place = |app: &App| app.tab().view.place_marker();
    let start = place(&app);
    let mut last = start;
    for key in [
        NamedKey::ArrowDown,
        NamedKey::PageDown,
        NamedKey::Space,
        NamedKey::End,
    ] {
        named(&mut app, key);
        assert!(place(&app) > last, "{key:?}");
        last = place(&app);
    }
    for key in [NamedKey::ArrowUp, NamedKey::PageUp, NamedKey::Home] {
        named(&mut app, key);
        assert!(place(&app) < last, "{key:?}");
        last = place(&app);
    }
    assert_eq!(last, start);
    ctrl(&mut app, "a");
    assert!(app.tab().view.selected_text().is_some());
    named(&mut app, NamedKey::Escape);
    assert!(app.tab().view.selected_text().is_none());
    // Typing changes nothing here.
    typed(&mut app, "x");
    assert!(!app.tab().editor.is_modified());
}

/// The middle of the first area that does `action`.
fn spot_of(app: &App, action: Action) -> (f32, f32) {
    for y in (1..800).step_by(3) {
        for x in (1..1000).step_by(3) {
            if app.hits.at(x as f32, y as f32) == Some(action) {
                return (x as f32 + 2.0, y as f32 + 2.0);
            }
        }
    }
    panic!("{action:?} is not on screen");
}

#[test]
fn the_mouse_selects_scrolls_and_follows_links() {
    let source = format!("[go](#end) word\n\n{}# End\n", "text\n\n".repeat(200));
    let (mut app, _) = app("mouse", source.as_bytes());
    app.set_mode(Mode::Split);
    draw(&mut app);
    let (source, view) = (
        app.layout().source.expect("source"),
        app.layout().view.expect("view"),
    );
    let left = source.x + 33.0;
    let line = source.y + 24.0;
    click(&mut app, left, line);
    drag_to(&mut app, left + 80.0, line);
    assert_eq!(app.focus, Pane::Source);
    assert!(app.tab().editor.selected().starts_with("[go]"));

    let (x, y) = (view.x + 40.0, view.y + 44.0);
    click(&mut app, x, y);
    assert_eq!(app.focus, Pane::View);
    drag_to(&mut app, x + 60.0, y);
    let selected = app.tab().view.selected_text().expect("selection");
    assert!("go word".contains(&selected), "{selected}");
    // Nothing was followed while dragging; a click without moving does it.
    assert_eq!(app.tab().view.place_marker().0, 0);
    app.update_cursor();
    click(&mut app, x, y);
    app.release();
    assert!(app.tab().view.place_marker().0 > 100);
    app.back();
    assert_eq!(app.tab().view.place_marker().0, 0);

    // Two clicks at one place select a word.
    app.pointer = (f64::from(x), f64::from(y));
    app.last_click = None;
    app.press();
    app.press();
    assert_eq!(app.tab().view.selected_text().as_deref(), Some("go"));

    app.pointer = (f64::from(left), f64::from(line));
    app.wheel(500.0);
    assert!(app.tab().source.top_line() > 0 && app.tab().view.place_marker().0 > 0);
    // The scrollbar at the right edge of the preview.
    click(
        &mut app,
        view.x + view.width - 3.0,
        view.y + view.height - 2.0,
    );
    app.release();
    let bottom = app.tab().view.place_marker();
    click(&mut app, view.x + view.width - 3.0, view.y + 1.0);
    drag_to(&mut app, view.x + view.width - 3.0, view.y + 5.0);
    assert!(app.tab().view.place_marker() < bottom);
}

#[test]
fn the_sidebar_opens_folders_files_and_headings() {
    let source = format!("# One\n\n{}## Two\n", "text\n\n".repeat(200));
    let (mut app, path) = app("sidebar", source.as_bytes());
    let folder = path.with_file_name("sub");
    fs::create_dir_all(&folder).expect("folder");
    fs::write(folder.join("inner.md"), "inside\n").expect("write");
    app.sidebar
        .set_root(identity(path.parent().expect("folder")));
    app.command(Command::Files, None);
    draw(&mut app);
    let (x, y) = spot_of(&app, Action::File(0));
    click(&mut app, x, y);
    assert!(app.sidebar.entries[0].open);
    draw(&mut app);
    let (x, y) = spot_of(&app, Action::File(1));
    click(&mut app, x, y);
    assert_eq!(app.tab().editor.text(), "inside\n");
    draw(&mut app);
    // A middle click closes a tab without showing it.
    let (x, y) = spot_of(&app, Action::Tab(1));
    app.pointer = (f64::from(x), f64::from(y));
    app.middle_press();
    assert_eq!(app.tabs.len(), 1);

    for mode in [Mode::Source, Mode::View] {
        app.set_mode(mode);
        app.command(Command::Outline, None);
        draw(&mut app);
        let (x, y) = spot_of(&app, Action::Heading(1));
        click(&mut app, x, y);
        let heading = source.find("## Two").expect("heading");
        if mode == Mode::View {
            assert_eq!(app.tab().view.top_source(), heading);
        } else {
            assert_eq!(app.tab().editor.cursor(), heading);
        }
    }
}

#[test]
fn input_methods_type_wherever_text_can_be_typed() {
    let (mut app, _) = app("ime", "日本\n".as_bytes());
    draw(&mut app);
    app.input_method(Ime::Preedit("に".to_owned(), None));
    draw(&mut app);
    // Keys belong to the input method meanwhile.
    named(&mut app, NamedKey::Backspace);
    assert!(!app.tab().editor.is_modified());
    app.input_method(Ime::Commit("に".to_owned()));
    assert_eq!(app.tab().editor.text(), "に日本\n");
    ctrl(&mut app, "f");
    app.input_method(Ime::Commit("本".to_owned()));
    assert_eq!(app.tab().editor.selected(), "本");
    app.open_dialog(Purpose::OpenFile);
    app.input_method(Ime::Commit("a.m".to_owned()));
    let dialog = app.dialog.as_ref().expect("dialog");
    assert!(dialog.shown.iter().any(|e| e.name == "a.md"));
}

#[test]
fn work_in_the_background_happens_only_when_it_is_due() {
    let (mut app, path) = app("due", b"text\n");
    let copies = path.with_file_name("recovery");
    let _ = fs::remove_dir_all(&copies);
    app.recover(copies);
    assert_eq!(app.tend_copies(), None);
    app.edit(|e| e.type_text("x"));
    let due = app.tend_copies().expect("a copy is due");
    assert!(due > Instant::now());
    // Typing on does not put it off.
    app.edit(|e| e.type_text("y"));
    assert_eq!(app.tend_copies(), Some(due));
    app.copy_due = Some(Instant::now());
    app.tend_copies();
    let id = app.tab().id;
    let recovery = app.recovery.as_ref().expect("recovery");
    assert_eq!(recovery.revision_of(id), Some(app.tab().editor.revision()));
    // Back at the saved text there is nothing to keep.
    app.edit(Editor::undo);
    assert_eq!(app.tend_copies(), None);
    assert_eq!(app.recovery.as_ref().expect("recovery").tabs().count(), 0);

    // Without the file list on screen its folders are left alone.
    app.sidebar.visible = false;
    assert_eq!(app.tend_tree(), None);
    app.command(Command::Files, None);
    assert!(app.tend_tree().expect("due") > Instant::now());
    assert!(app.tend_watch().expect("due") > Instant::now());
}

#[test]
fn an_edit_elsewhere_keeps_the_cursor_at_its_text() {
    let (mut app, path) = app("cursor", b"one\ntwo\n");
    app.travel(|e| e.set_cursor(4, false));
    fs::write(&path, "zero\none\ntwo\n").expect("write");
    app.poll_disk();
    assert_eq!(app.tab().editor.cursor(), 9);
}

/// Shows the formatted text of a new file and starts editing it at the source position `at`.
fn writing(name: &str, content: &str, at: usize) -> (App, PathBuf) {
    let (mut app, path) = app(name, content.as_bytes());
    app.set_mode(Mode::View);
    app.tab_mut().editor.set_cursor(at, false);
    app.start_writing();
    draw(&mut app);
    (app, path)
}

#[test]
fn the_formatted_text_can_be_edited() {
    let (mut app, path) = writing("write", "# Title\n\nSome text\n", 7);
    named(&mut app, NamedKey::Enter);
    typed(&mut app, "new **bold**");
    assert_eq!(
        app.tab().editor.text(),
        "# Title\n\nnew **bold**\n\nSome text\n"
    );
    // The spaces and the word before go one step each, then the paragraph.
    ctrl(&mut app, "z");
    ctrl(&mut app, "z");
    ctrl(&mut app, "z");
    assert_eq!(app.tab().editor.text(), "# Title\n\nSome text\n");
    ctrl(&mut app, "y");
    typed(&mut app, "- a");
    named(&mut app, NamedKey::Enter);
    typed(&mut app, "b");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    typed(&mut app, "c");
    assert_eq!(
        app.tab().editor.text(),
        "# Title\n\n- a\n- b\n\nc\n\nSome text\n"
    );
    assert!(app.status_text().contains("modified"));
    ctrl(&mut app, "s");
    assert_eq!(read(&path), app.tab().editor.text());
    // In the find bar the keys are for its field, not for the text.
    ctrl(&mut app, "f");
    typed(&mut app, "zz");
    ctrl(&mut app, "z");
    assert!(!app.tab().editor.is_modified());
    assert_ne!(app.finder.find.text(), "zz");
    named(&mut app, NamedKey::Escape);
    assert!(app.is_writing());
    // Afterwards the keys scroll again.
    named(&mut app, NamedKey::Escape);
    typed(&mut app, "x");
    assert!(!app.tab().editor.is_modified());
}

#[test]
fn the_cursor_moves_by_what_is_shown() {
    let text = "one\n\n> two\n> three\n\n|a|b|\n|-|-|\n|c|d|\n\n---\n\nend\n";
    let (mut app, _) = writing("moves", text, 1);
    let mut seen = Vec::new();
    for _ in 0..6 {
        let at = app.tab().editor.cursor();
        seen.push(text[at..].chars().next().expect("text"));
        named(&mut app, NamedKey::ArrowDown);
        draw(&mut app);
    }
    // Two lines of a quote are one paragraph, cells keep their column, and the rule is skipped.
    assert_eq!(seen[0], 'n');
    assert!("two".contains(seen[1]), "{seen:?}");
    assert_eq!(seen.len(), 6);
    assert!(app.tab().editor.cursor() >= text.find("end").expect("end"));
    for _ in 0..6 {
        named(&mut app, NamedKey::ArrowUp);
    }
    // Back in the same column.
    assert_eq!(app.tab().editor.cursor(), 1);
    named(&mut app, NamedKey::End);
    assert_eq!(app.tab().editor.cursor(), 3);
    named(&mut app, NamedKey::Home);
    assert_eq!(app.tab().editor.cursor(), 0);
    press_keys(&mut app, true, &[Key::Named(NamedKey::End)]);
    assert_eq!(app.tab().editor.cursor(), text.len() - 1);
    press_keys(&mut app, true, &[Key::Named(NamedKey::Home)]);
    press_keys(&mut app, true, &[Key::Named(NamedKey::ArrowRight)]);
    assert_eq!(app.tab().editor.cursor(), 3);
}

#[test]
fn a_click_starts_editing_and_boxes_are_checked() {
    let source = "[go](#end) word\n\n- [ ] task\n\n# End\n";
    let (mut app, _) = app("clicks", source.as_bytes());
    app.set_mode(Mode::View);
    draw(&mut app);
    let view = app.layout().view.expect("view");
    let left = view.x + (view.width - 820.0) / 2.0;
    let line = view.y + 44.0;
    // A link is followed while reading; the text beside it is edited.
    click(&mut app, left + 5.0, line);
    app.release();
    assert!(!app.is_writing());
    click(&mut app, left + 45.0, line);
    app.release();
    assert!(app.is_writing());
    draw(&mut app);
    typed(&mut app, "X");
    assert!(app.tab().editor.text().contains("X"));
    ctrl(&mut app, "z");
    // While writing a click on the link is for its text.
    click(&mut app, left + 5.0, line);
    app.release();
    assert!(app.tab().editor.cursor() <= 3);
    // Two clicks select a word, here after the markers of the link are hidden again.
    press_keys(&mut app, true, &[Key::Named(NamedKey::End)]);
    app.last_click = None;
    app.pointer = (f64::from(left + 45.0), f64::from(line));
    app.press();
    app.press();
    app.release();
    assert_eq!(app.tab().editor.selected(), "word");
    ctrl(&mut app, "b");
    assert!(app.tab().editor.text().starts_with("[go](#end) **word**\n"));
    assert_eq!(app.tab().editor.selected(), "word");
    ctrl(&mut app, "b");
    assert_eq!(app.tab().editor.text(), source);

    // Below the text its end is edited.
    click(&mut app, left, line + 300.0);
    assert_eq!(app.tab().editor.cursor(), source.len() - 1);

    named(&mut app, NamedKey::Escape);
    draw(&mut app);
    let (x, y) = (left + 14.0, line + 40.0);
    click(&mut app, x, y);
    assert!(app.tab().editor.text().contains("- [x] task"));
    assert!(!app.is_writing());
    draw(&mut app);
    app.last_click = None;
    click(&mut app, x, y);
    assert_eq!(app.tab().editor.text(), source);
}

#[test]
fn input_methods_and_new_texts_work_in_the_formatted_view() {
    let (mut app, _) = writing("viewime", "日本\n", 0);
    app.input_method(Ime::Preedit("に".to_owned(), None));
    draw(&mut app);
    named(&mut app, NamedKey::Backspace);
    assert!(!app.tab().editor.is_modified());
    app.input_method(Ime::Commit("に".to_owned()));
    assert_eq!(app.tab().editor.text(), "に日本\n");
    ctrl(&mut app, "n");
    assert!(app.is_writing());
    typed(&mut app, "# Hi");
    draw(&mut app);
    assert_eq!(app.tab().editor.text(), "# Hi");
    // The cursor stays where it is in the source.
    ctrl(&mut app, "e");
    assert_eq!((app.mode, app.tab().editor.cursor()), (Mode::Source, 4));
}

#[test]
fn any_input_leaves_view_and_text_in_agreement() {
    const ROUNDS: usize = 12;
    let source = "# T *i*\n\none ![i](p.png) **b** `c` [l](u) &amp; \\* z\ntwo\n\n- a\n  - [ ] b\n- c\n\n> q\n>\n> r\n\n\
        |x|y|\n|-|-|\n|1||\n\n```rs\ncode\n\n  more\n```\n\n---\n\n1. n\n\n<div>\nh\n</div>\n\n\
        <div align=center>\n\nd\n\n</div>\n\n<p>e <b>f</b>&lt;<br><img src=p.png width=9></p>\n\n\
        <ul><li>g</li></ul>\n<table><tr><td>h</td><td>i</td></tr></table>\n\n[^1]: note\n";
    let keys = [
        NamedKey::Enter,
        NamedKey::Backspace,
        NamedKey::Delete,
        NamedKey::Tab,
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::Home,
        NamedKey::End,
        NamedKey::PageUp,
        NamedKey::PageDown,
    ];
    let texts = [
        "a", " ", "*", "`", "#", "-", "|", ">", "1", ".", "[", "]", "ä", "~", "$", "<", "\\", "=",
    ];
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let (mut app, path) = writing("monkey", "", 0);
    crate::images::tests::write_png(&path.with_file_name("p.png"), 300, 50);
    // The texts come from here, not from the disk.
    app.tab_mut().file = None;
    for round in 0..ROUNDS {
        let source = if round % 2 == 0 {
            source.to_owned()
        } else {
            source.replace('\n', "\r\n")
        };
        let mut at = below(source.len());
        while !source.is_char_boundary(at) {
            at -= 1;
        }
        app.tab_mut().take(Loaded {
            text: source.clone(),
            ..Loaded::default()
        });
        app.tab_mut().editor.set_cursor(at, false);
        app.start_writing();
        let mut log = Vec::new();
        for _ in 0..60 {
            let mut held = ModifiersState::empty();
            held.set(ModifiersState::SHIFT, below(4) == 0);
            held.set(COMMAND, below(6) == 0);
            let (key, text) = match below(10) {
                0..5 => (Key::Named(keys[below(keys.len())]), None),
                5 => {
                    held = COMMAND;
                    let letter = ["b", "i", "`", "z", "y"][below(5)];
                    (Key::Character(letter.into()), None)
                }
                _ => {
                    held = ModifiersState::empty();
                    let text = texts[below(texts.len())];
                    (Key::Character(text.into()), Some(text))
                }
            };
            log.push(format!("{key:?} {held:?}"));
            app.modifiers = held;
            app.key(&key, text);
            app.modifiers = ModifiersState::empty();
            let tab = &mut app.tabs[app.active];
            if tab.view.is_writing() {
                assert_eq!(tab.view.document().source(), tab.editor.text(), "{log:?}");
            }
            if below(8) == 0 {
                draw(&mut app);
                let editor = &app.tab().editor;
                let (text, cursor) = (editor.text(), editor.cursor());
                assert!(app.ime_area.is_some(), "no cursor at {cursor} in {text:?}");
            }
        }
        let text = app.tab().editor.text().to_owned();
        if round % 2 == 1 && text.contains('\n') {
            let lone = text.replace("\r\n", "").contains(['\n', '\r']);
            assert!(!lone, "mixed line breaks after {log:?}: {text:?}");
        }
        for _ in 0..200 {
            ctrl(&mut app, "z");
        }
        assert_eq!(app.tab().editor.text(), source, "{log:?}");
        assert!(
            !app.tab().editor.is_modified(),
            "round {round} {source:?} {log:?}"
        );
    }
}
/// `cargo test --release -p ferrumd writing_time -- --ignored --nocapture`
#[test]
#[ignore = "measurement, not a check"]
fn writing_time() {
    let block = "## Head\n\nSome *text* with a [link](x) and `code`, long enough for a line.\n\n\
        - one\n- two **bold**\n\n| a | b |\n|---|---|\n| c | d |\n\n";
    for size in [10_000, 1_000_000, 10_000_000] {
        let source = block.repeat(size / block.len());
        let at = source.len() / 2 + source[source.len() / 2..].find("text").expect("text");
        let (mut app, _) = writing(&format!("time{size}"), &source, at);
        let mut pixels = vec![0; 1000 * 800];
        let mut run = |name: &str, step: &mut dyn FnMut(&mut App)| {
            let started = Instant::now();
            for _ in 0..20 {
                step(&mut app);
                app.render(&mut Canvas::new(&mut pixels, 1000, 800));
            }
            println!("{size:>9} bytes, {name}: {:.2?}", started.elapsed() / 20);
        };
        run("drawing", &mut |_| {});
        run("typing", &mut |app| typed(app, "x"));
        run("moving", &mut |app| named(app, NamedKey::ArrowDown));
        run("enter", &mut |app| named(app, NamedKey::Enter));
    }
}

#[test]
fn a_chosen_theme_is_used_for_its_side_and_remembered() {
    let (mut app, path) = app("themes", b"text\n");
    let state = path.with_file_name("state");
    app.restore_memory(state.clone());
    let named = |name| Theme::find(name).expect("theme");
    // The same side: the system goes on deciding between light and dark.
    app.command(Command::UseTheme(named("One Light")), None);
    assert_eq!((app.theme().name, app.memory.dark), ("One Light", None));
    app.command(Command::UseTheme(named("Ayu Mirage")), None);
    assert_eq!(app.tab().view.theme().name, "Ayu Mirage");
    assert_eq!(app.memory.dark, Some(true));
    let checked = app.checked();
    assert!(checked.contains(&Command::Theme));
    assert!(checked.contains(&Command::UseTheme(named("Ayu Mirage"))));
    app.command(Command::Theme, None);
    assert_eq!(app.tab().view.theme().name, "One Light");
    app.command(Command::Theme, None);
    app.store_memory();

    let start = |theme| {
        let args = Args {
            theme,
            ..app.args.clone()
        };
        let loaded = load(args.files.first()).expect("load");
        let mut next = App::new(Instant::now(), args, loaded, FontSystem::new());
        next.restore_memory(state.clone());
        next
    };
    let next = start(None);
    assert_eq!(next.tab().view.theme().name, "Ayu Mirage");
    // The command line goes first, also against the remembered dark mode.
    let mut next = start(Some(named("Solarized Light")));
    assert_eq!(next.tab().view.theme().name, "Solarized Light");
    next.command(Command::Theme, None);
    assert_eq!(next.tab().view.theme().name, "Ayu Mirage");
}

#[test]
fn the_menu_offers_every_theme() {
    let offered: Vec<&Theme> = MENUS
        .iter()
        .flat_map(|(_, entries)| entries.iter().flatten())
        .filter_map(|(_, _, command)| match command {
            Command::UseTheme(theme) => Some(*theme),
            _ => None,
        })
        .collect();
    assert_eq!(offered, crate::theme::THEMES);
}

#[test]
fn each_pane_has_its_own_text_size() {
    let (mut app, path) = app("zoom", "word\n\n".repeat(300).as_bytes());
    app.sidebar.visible = true;
    app.set_mode(Mode::Split);
    draw(&mut app);
    let (side, source) = (app.layout().bar.x, app.layout().source.expect("source"));
    ctrl(&mut app, "+");
    assert!(app.source_zoom > 1.0 && app.zoom == 1.0);
    let view = app.layout().view.expect("view");
    app.zoom_wheel(app.pane_at(view.x + 50.0, view.y + 50.0), -2.0);
    assert!(app.zoom < 0.9 && app.source_zoom > 1.0);
    // The frame keeps its size.
    assert_eq!(app.layout().bar.x, side);
    assert_eq!(app.layout().source.expect("source").width, source.width);
    // Many small steps of a touchpad end at the normal size again.
    for step in [0.13; 20].into_iter().chain([-0.13; 20]) {
        app.zoom_by(Pane::Source, step);
    }
    app.zoom_by(Pane::Source, -1.0);
    assert_eq!(app.source_zoom, 1.0);

    let store = path.with_file_name("state");
    let _ = fs::remove_file(&store);
    app.memory_path = Some(store.clone());
    app.source_zoom = 2.0;
    app.store_memory();
    app.source_zoom = 1.0;
    app.restore_memory(store);
    assert_eq!(app.source_zoom, 2.0);
}

#[test]
fn many_tabs_scroll_and_the_shown_one_is_visible() {
    let (mut app, path) = app("manytabs", b"text\n");
    for number in 0..30 {
        let file = path.with_file_name(format!("a rather long name {number}.md"));
        fs::write(&file, "x\n").expect("write");
        assert!(app.open_file(file));
    }
    draw(&mut app);
    let shown = |app: &App, tab| app.hits.0.iter().any(|(_, a)| *a == Action::Tab(tab));
    assert!(shown(&app, app.active) && !shown(&app, 0));
    // The user can scroll the shown tab away; it returns when another one is chosen.
    app.pointer = (300.0, 10.0);
    app.wheel(-100_000.0);
    draw(&mut app);
    assert!(shown(&app, 0) && !shown(&app, app.active));
    let (x, y) = spot_of(&app, Action::ScrollTabs(true));
    click(&mut app, x, y);
    draw(&mut app);
    assert!(!shown(&app, 0));
    app.activate(0);
    draw(&mut app);
    assert!(shown(&app, 0));
    // Every tab that can be clicked lies left of the arrows.
    let (arrow, _) = spot_of(&app, Action::ScrollTabs(false));
    let tabs = app
        .hits
        .0
        .iter()
        .filter(|(_, a)| matches!(a, Action::Tab(_) | Action::Close(_)));
    assert!(
        tabs.into_iter()
            .all(|(area, _)| area.x + area.width <= arrow)
    );
}

#[test]
fn files_and_outline_share_the_sidebar() {
    let (mut app, _) = app("both", "# Head\n\n".repeat(100).as_bytes());
    app.sidebar.visible = true;
    draw(&mut app);
    spot_of(&app, Action::File(0));
    let (_, before) = spot_of(&app, Action::Heading(0));
    // The line between them can be moved, and each list scrolls on its own.
    let edge = app.side_lists()[1].1.y;
    click(&mut app, 50.0, edge);
    drag_to(&mut app, 50.0, edge - 100.0);
    draw(&mut app);
    let (x, y) = spot_of(&app, Action::Heading(0));
    assert!((before - y - 100.0).abs() < 6.0);
    app.pointer = (f64::from(x), f64::from(y));
    app.wheel(240.0);
    draw(&mut app);
    assert_eq!(app.sidebar.scroll[Panel::Outline as usize], 240.0);
    assert_eq!(app.sidebar.scroll[Panel::Files as usize], 0.0);
    // The heads hide and show the lists, but one always stays.
    let mut press = |action| {
        app.act(action, None);
        (
            app.sidebar.shows(Panel::Files),
            app.sidebar.shows(Panel::Outline),
        )
    };
    assert_eq!(press(Action::Files), (false, true));
    assert_eq!(press(Action::Outline), (false, true));
    assert_eq!(press(Action::Files), (true, true));
    assert_eq!(press(Action::Outline), (true, false));
    assert_eq!(press(Action::Files), (true, false));
}

#[test]
fn the_font_of_the_source_can_be_chosen() {
    let (mut app, _) = app("font", b"text\n");
    let names = app.code_fonts();
    let Some(name) = names.last().cloned() else {
        return;
    };
    let family = |app: &App| app.fonts.db().family_name(&Family::Monospace).to_owned();
    let default = family(&app);
    app.command(Command::CodeFont, None);
    typed(&mut app, &name);
    named(&mut app, NamedKey::Enter);
    draw(&mut app);
    assert_eq!(
        (family(&app), &app.memory.code_font),
        (name.clone(), &Some(name))
    );
    app.command(Command::CodeFont, None);
    typed(&mut app, "default");
    named(&mut app, NamedKey::Enter);
    assert_eq!((family(&app), &app.memory.code_font), (default, &None));
    // A font that is gone does no harm.
    app.memory.code_font = Some("gone".to_owned());
    app.apply_code_font();
    assert_eq!(family(&app), app.system_font);
}

#[test]
fn the_help_opens_once_formatted_and_cannot_be_changed() {
    let (mut app, _) = app("help", b"text\n");
    app.set_mode(Mode::Source);
    named(&mut app, NamedKey::F1);
    assert_eq!((app.tabs.len(), app.mode), (2, Mode::View));
    assert_eq!(app.tab().name(), "Help");
    let text = app.tab().editor.text().to_owned();
    // Every shortcut the menus show is explained, apart from the usual ones and that for the help.
    let known = [
        "Ctrl+X", "Ctrl+C", "Ctrl+V", "Ctrl+A", "Ctrl++", "Ctrl+-", "Ctrl+0", "F1",
    ];
    let shortcuts = MENUS
        .iter()
        .flat_map(|(_, entries)| entries.iter().flatten());
    for (name, shortcut, _) in shortcuts.filter(|(_, keys, _)| !known.contains(keys)) {
        assert!(text.contains(&keys::shown(shortcut)), "{name} {shortcut}");
    }
    draw(&mut app);
    ctrl(&mut app, "s");
    assert!(app.dialog.is_none());
    ctrl(&mut app, "e");
    typed(&mut app, "x");
    assert_eq!(app.tab().editor.text(), text);
    assert!(app.status_text().contains("cannot be changed"));
    // Asking again shows the same tab, also from another one.
    app.activate(0);
    app.command(Command::Help, None);
    assert_eq!((app.tabs.len(), app.active), (2, 1));
}

#[test]
fn the_files_of_the_last_run_are_open_again() {
    let (mut app, first) = app("session", b"first\n");
    let file = |name: &str| first.with_file_name(name);
    let store = file("state");
    let _ = fs::remove_file(&store);
    for name in ["b.md", "c.md", "gone.md"] {
        fs::write(file(name), name).expect("write");
    }
    app.restore_memory(store.clone());
    for name in ["b.md", "c.md", "gone.md"] {
        assert!(app.open_file(file(name)));
    }
    app.new_tab();
    app.activate(1);
    // As if it had been started without a file.
    app.session = true;
    app.store_memory();
    fs::remove_file(file("gone.md")).expect("remove");

    let start = |files: Vec<PathBuf>| {
        let args = Args {
            files,
            ..app.args.clone()
        };
        let loaded = load(args.files.first()).expect("load");
        let mut next = App::new(Instant::now(), args, loaded, FontSystem::new());
        next.restore_memory(store.clone());
        next.reopen();
        next
    };
    let mut next = start(Vec::new());
    let names: Vec<String> = next.tabs.iter().map(Tab::name).collect();
    assert_eq!((names.join(" "), next.active), ("a.md b.md c.md".into(), 1));
    assert_eq!(next.tab().editor.text(), "b.md");
    // The others are read when they are shown, without a change to undo.
    assert!(next.tabs[0].waiting && next.tabs[0].editor.text().is_empty());
    next.store_memory();
    assert_eq!(State::load(&store).open.len(), 3);
    next.activate(0);
    assert_eq!(next.tab().editor.text(), "first\n");
    assert!(!next.tab().waiting && next.message.is_none());
    next.edit(Editor::undo);
    assert_eq!(next.tab().editor.text(), "first\n");
    draw(&mut next);
    // One that has become unreadable is never overwritten.
    fs::remove_file(file("c.md")).expect("remove");
    fs::create_dir_all(file("c.md")).expect("folder");
    next.activate(2);
    next.edit(|e| e.type_text("x"));
    assert_eq!((next.tab().editor.text(), next.tab().waiting), ("", true));
    next.save(None);
    assert!(next.status_text().contains("could not be read"));
    // A file on the command line is what the user wants to see now.
    let mut named = start(vec![first.clone()]);
    assert_eq!(named.tabs.len(), 1);
    // But it does not replace what was open before.
    let before = State::load(&store);
    named.store_memory();
    let after = State::load(&store);
    assert_eq!(before.open.len(), 3);
    assert_eq!(
        (after.open, after.shown, after.folder),
        (before.open, before.shown, before.folder)
    );
    let _ = fs::remove_dir(file("c.md"));
}

#[test]
fn the_folder_of_the_last_run_comes_back_without_files() {
    let (mut app, path) = app("folderonly", b"text\n");
    let store = path.with_file_name("state");
    let _ = fs::remove_file(&store);
    let folder = path.with_file_name("notes");
    fs::create_dir_all(&folder).expect("folder");
    app.restore_memory(store.clone());
    app.session = true;
    app.show_folder(&folder);
    app.close(0, None);
    app.store_memory();

    let args = Args {
        files: Vec::new(),
        ..app.args.clone()
    };
    let loaded = load(None).expect("load");
    let mut next = App::new(Instant::now(), args, loaded, FontSystem::new());
    next.restore_memory(store);
    next.reopen();
    assert_eq!(next.sidebar.root(), identity(&folder));
    assert!(next.sidebar.visible);
}

#[test]
fn dropped_files_and_folders_are_opened() {
    let (mut app, path) = app("drop", b"first\n");
    let file = |name: &str| path.with_file_name(name);
    fs::write(file("b.md"), "second\n").expect("write");
    fs::write(file("notes"), "no ending\n").expect("write");
    fs::write(file("c.bin"), b"\x89PNG\0\0").expect("write");
    app.open_dialog(Purpose::OpenFile);
    for name in ["b.md", "notes", "c.bin", "a.md"] {
        app.dropped(file(name));
    }
    let names: Vec<String> = app.tabs.iter().map(Tab::name).collect();
    assert_eq!(names, ["a.md", "b.md", "notes"]);
    assert!(app.dialog.is_none() && app.active == 0);
    app.dropped(file("c.bin"));
    assert!(app.status_text().contains("Not a text file: c.bin"));
    let folder = path.parent().expect("folder");
    app.dropped(folder.to_path_buf());
    assert_eq!(app.sidebar.root(), identity(folder));
    assert!(app.sidebar.visible);
}

#[test]
fn the_debug_report_names_no_files() {
    let (mut app, path) = app("secretname", b"private words\n");
    draw(&mut app);
    app.command(Command::Report, None);
    let text = app.tab().editor.text().to_owned();
    assert!(
        text.contains("| Open texts | 14 bytes in 2 lines |"),
        "{text}"
    );
    let user = path.components().nth(1).expect("folder");
    let user = user.as_os_str().to_string_lossy().into_owned();
    for private in ["secretname", "a.md", "private", &format!("/{user}/")] {
        assert!(!text.contains(private), "{private}");
    }
    assert!(!app.tab().editor.is_modified() && app.message.is_some());
    draw(&mut app);
}

#[test]
fn tabs_are_switched_in_the_order_of_their_use() {
    let (mut app, path) = app("mru", b"a\n");
    for name in ["b.md", "c.md", "d.md"] {
        let file = path.with_file_name(name);
        fs::write(&file, name).expect("write");
        assert!(app.open_file(file));
    }
    let tab = Key::Named(NamedKey::Tab);
    let step = |app: &mut App, count: usize, shift: ModifiersState| {
        app.hold(ModifiersState::CONTROL | shift);
        for _ in 0..count {
            app.key(&tab, None);
        }
        app.hold(ModifiersState::empty());
        app.tab().name()
    };
    let (forward, back) = (ModifiersState::empty(), ModifiersState::SHIFT);
    // Used last: d, c, b, a. Two steps with Ctrl held skip a tab, single ones alternate.
    assert_eq!(step(&mut app, 2, forward), "b.md");
    assert_eq!(step(&mut app, 1, forward), "d.md");
    assert_eq!(step(&mut app, 1, forward), "b.md");
    // Now b, d, c, a: backwards comes the one that was not used for the longest time.
    assert_eq!(step(&mut app, 1, back), "a.md");
    // All around and to the same tab.
    assert_eq!(step(&mut app, 4, forward), "a.md");
    assert_eq!(step(&mut app, 3, forward), "c.md");
    // A closed tab is no longer in the order.
    app.close(app.active, None);
    let shown = app.tab().name();
    assert_ne!(step(&mut app, 1, forward), shown);
    assert_eq!(step(&mut app, 1, forward), shown);
    // Page Down keeps to the order of the bar.
    app.activate(0);
    press_keys(&mut app, true, &[Key::Named(NamedKey::PageDown)]);
    assert_eq!(app.active, 1);
}

#[test]
fn a_text_file_is_shown_as_it_is_written() {
    let (mut app, path) = app("plain", b"# Title\n\ntext\n");
    app.set_mode(Mode::View);
    let text = "# no heading\none\ntwo\n  - *x*\n";
    let file = path.with_file_name("notes.txt");
    fs::write(&file, text).expect("write");
    app.sidebar.visible = true;
    assert!(app.open_file(file.clone()));
    let modes = |app: &App| app.hits.0.iter().any(|(_, a)| matches!(a, Action::Show(_)));
    draw(&mut app);
    assert!(app.mode() == Mode::Source && !modes(&app));
    assert!(app.layout().view.is_none() && app.sidebar.headings.is_empty());
    // Neither a preview nor Markdown's habits.
    ctrl(&mut app, "e");
    assert!(app.mode() == Mode::Source && app.message.is_some());
    ctrl(&mut app, "b");
    assert_eq!(app.tab().editor.text(), text);
    app.tab_mut().editor.set_cursor(text.len() - 1, false);
    named(&mut app, NamedKey::Enter);
    typed(&mut app, "y");
    assert_eq!(
        app.tab().editor.text(),
        "# no heading\none\ntwo\n  - *x*\n  y\n"
    );
    app.save(None);
    assert_eq!(read(&file), "# no heading\none\ntwo\n  - *x*\n  y\n");
    draw(&mut app);
    // The mode of the window is still there for Markdown.
    app.activate(0);
    draw(&mut app);
    assert!(app.mode() == Mode::View && modes(&app));
    assert_eq!(app.sidebar.headings.len(), 1);
}

#[test]
fn saving_under_another_name_changes_the_kind() {
    let (mut app, path) = app("kinds", b"# Title\n");
    app.set_mode(Mode::View);
    let (text, markdown) = (path.with_file_name("k.txt"), path.with_file_name("k.md"));
    for file in [&text, &markdown] {
        let _ = fs::remove_file(file);
    }
    app.save_as(&text, None).expect("save");
    assert_eq!(app.mode(), Mode::Source);
    draw(&mut app);
    app.edit(|e| e.type_text("# New\n\n"));
    app.save_as(&markdown, None).expect("save");
    assert_eq!(
        (app.mode(), app.tab().view.headings().len()),
        (Mode::View, 2)
    );
    draw(&mut app);
}

/// The middle of what does `action`.
fn place_of(app: &App, action: Action) -> (f32, f32) {
    let found = app.hits.0.iter().find(|(_, a)| *a == action);
    let (area, _) = found.expect("on screen");
    (area.x + area.width / 2.0, area.y + area.height / 2.0)
}

fn right_click(app: &mut App, action: Action) {
    draw(app);
    let (x, y) = place_of(app, action);
    app.pointer = (f64::from(x), f64::from(y));
    app.right_press();
    draw(app);
}

/// Clicks on an entry of the open menu.
fn choose(app: &mut App, what: OnTarget) {
    let entry = |a: &Action| matches!(a, Action::Entry(c, _) if *c == Command::Target(what));
    let action = app.hits.0.iter().map(|(_, a)| *a).find(entry);
    let (x, y) = place_of(app, action.expect("in the menu"));
    click(app, x, y);
}

#[test]
fn tabs_have_a_context_menu() {
    let (mut app, path) = app("tabmenu", b"first\n");
    for name in ["b.md", "c.md", "d.md"] {
        let file = path.with_file_name(name);
        fs::write(&file, name).expect("write");
        assert!(app.open_file(file));
    }
    let names = |app: &App| {
        let names: Vec<String> = app.tabs.iter().map(Tab::name).collect();
        names.join(" ")
    };
    // It is about the tab under the pointer, not the shown one.
    right_click(&mut app, Action::Tab(1));
    choose(&mut app, OnTarget::Close);
    assert_eq!((names(&app).as_str(), app.active), ("a.md c.md d.md", 2));
    assert!(app.menu.is_none());
    // Unsaved texts stay, and closing them takes a second request.
    app.edit(|e| e.type_text("x"));
    right_click(&mut app, Action::Tab(0));
    choose(&mut app, OnTarget::CloseOthers);
    assert_eq!((names(&app).as_str(), app.active), ("a.md d.md", 0));
    for left in [2, 1] {
        right_click(&mut app, Action::Tab(1));
        choose(&mut app, OnTarget::Close);
        assert_eq!(app.tabs.len(), left);
    }
    // The keys work as in the other menus.
    app.new_tab();
    right_click(&mut app, Action::Tab(1));
    named(&mut app, NamedKey::ArrowRight);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(names(&app), "a.md");
    // A click beside it only closes it.
    right_click(&mut app, Action::Tab(0));
    click(&mut app, 900.0, 700.0);
    assert!(app.menu.is_none() && app.tabs.len() == 1);
}

#[test]
fn files_in_the_tree_have_a_context_menu_and_show_their_path() {
    let (mut app, path) = app("treemenu", b"first\n");
    let other = path.with_file_name("b.md");
    fs::write(&other, "second\n").expect("write");
    app.sidebar.visible = true;
    app.sidebar.refresh();
    let row = app.sidebar.entries.iter().position(|e| e.name == "b.md");
    let row = Action::File(row.expect("listed"));
    draw(&mut app);
    let (x, y) = place_of(&app, row);
    app.pointer = (f64::from(x), f64::from(y));
    app.moved();
    assert!(app.tip_text().is_none() && app.tend_tip().is_some());
    std::thread::sleep(Duration::from_millis(520));
    assert!(app.tend_tip().is_none());
    let tip = app.tip_text().expect("shown");
    assert!(tip.ends_with("b.md") && !tip.starts_with(r"\\?\"), "{tip}");
    draw(&mut app);
    right_click(&mut app, row);
    assert!(app.tip_text().is_none());
    choose(&mut app, OnTarget::Open);
    assert_eq!(app.tab().editor.text(), "second\n");
}

#[test]
fn a_file_is_renamed_with_its_unsaved_text() {
    let (mut app, path) = app("renametab", b"# Title\n");
    let file = |name: &str| path.with_file_name(name);
    for name in ["new.md", "new.txt"] {
        let _ = fs::remove_file(file(name));
    }
    fs::write(file("taken.md"), "other\n").expect("write");
    app.edit(|e| e.type_text("x"));
    app.memory.remember(identity(&path));
    right_click(&mut app, Action::Tab(0));
    choose(&mut app, OnTarget::Rename);
    draw(&mut app);
    // Only the part before the extension is replaced.
    typed(&mut app, "taken");
    named(&mut app, NamedKey::Enter);
    assert!(app.dialog.as_ref().is_some_and(|d| d.message.is_some()));
    assert_eq!(read(&file("taken.md")), "other\n");
    ctrl(&mut app, "a");
    typed(&mut app, "a/b.md");
    named(&mut app, NamedKey::Enter);
    assert!(app.dialog.is_some() && path.exists());
    ctrl(&mut app, "a");
    typed(&mut app, "new.md");
    named(&mut app, NamedKey::Enter);
    assert!(app.dialog.is_none() && !path.exists());
    assert_eq!(
        (app.tab().name(), read(&file("new.md"))),
        ("new.md".into(), "# Title\n".into())
    );
    assert_eq!(app.memory.recent, [identity(&file("new.md"))]);
    // Text and undo history are still there, and saving goes to the new name.
    assert_eq!(app.tab().editor.text(), "x# Title\n");
    app.save(None);
    assert_eq!(read(&file("new.md")), "x# Title\n");
    assert!(!path.exists());
    app.edit(Editor::undo);
    assert_eq!(app.tab().editor.text(), "# Title\n");
    app.rename_file(&file("new.md"), &file("new.txt"))
        .expect("rename");
    assert_eq!(app.tab().kind, Kind::Text);
    draw(&mut app);
}

#[test]
fn a_file_renamed_by_another_program_is_followed() {
    let (mut app, path) = app("renamed", b"text\n");
    let new = path.with_file_name("moved.md");
    let _ = fs::remove_file(&new);
    app.edit(|e| e.type_text("x"));
    fs::rename(&path, &new).expect("rename");
    // At first it may be a program that writes the file anew.
    assert!(app.poll_disk());
    assert_eq!(app.tab().foreign, Some(Foreign::Removed));
    assert!(app.poll_disk());
    assert_eq!(
        (app.tab().name(), app.tab().foreign),
        ("moved.md".into(), None)
    );
    assert_eq!(app.tab().editor.text(), "xtext\n");
    app.save(None);
    assert_eq!(read(&new), "xtext\n");
    assert!(!path.exists());
    // One that is really gone is looked for only once.
    fs::remove_file(&new).expect("remove");
    assert!(app.poll_disk() && app.poll_disk() && !app.poll_disk());
    assert_eq!(app.tab().foreign, Some(Foreign::Removed));
}

#[cfg(unix)]
#[test]
fn renaming_a_link_leaves_its_target() {
    let (mut app, path) = app("renamelink", b"text\n");
    let (link, new) = (
        path.with_file_name("link.md"),
        path.with_file_name("new.md"),
    );
    std::os::unix::fs::symlink(&path, &link).expect("link");
    app.close(0, None);
    assert!(app.open_file(link.clone()));
    app.rename_file(&link, &new).expect("rename");
    assert!(path.exists() && !link.exists() && new.is_symlink());
    assert_eq!(app.tab().name(), "new.md");
}

#[test]
fn tabs_are_dragged_to_another_place() {
    let (mut app, path) = app("dragtab", b"first\n");
    for name in ["a much longer name.md", "c.md"] {
        let file = path.with_file_name(name);
        fs::write(&file, name).expect("write");
        assert!(app.open_file(file));
    }
    let names = |app: &App| {
        app.tabs
            .iter()
            .map(|t| t.name().remove(0))
            .collect::<String>()
    };
    let order = |app: &App| {
        let texts: Vec<usize> = app.tabs.iter().map(|t| t.editor.text().len()).collect();
        texts
    };
    let before = order(&app);
    draw(&mut app);
    let (first, second) = (
        place_of(&app, Action::Tab(0)),
        place_of(&app, Action::Tab(1)),
    );
    // A small movement is still a click.
    click(&mut app, first.0, first.1);
    drag_to(&mut app, first.0 + 3.0, first.1);
    assert_eq!((order(&app), app.active), (before.clone(), 0));
    // The wide neighbour gives way only when the pointer stays on the dragged tab.
    click(&mut app, first.0, first.1);
    app.pointer.0 = f64::from(second.0);
    app.moved();
    assert_eq!(app.active, 0, "{}", names(&app));
    let (area, _) = *app
        .hits
        .0
        .iter()
        .find(|(_, a)| *a == Action::Tab(1))
        .expect("tab");
    for _ in 0..3 {
        app.pointer.0 = f64::from(area.x + area.width - 2.0);
        app.moved();
        draw(&mut app);
        assert_eq!(app.active, 1);
    }
    app.release();
    assert_eq!(order(&app), [before[1], before[0], before[2]]);
    assert_eq!(app.tab().editor.text(), "first\n");
    // And back to the front, over two tabs.
    app.activate(2);
    draw(&mut app);
    let last = place_of(&app, Action::Tab(2));
    click(&mut app, last.0, last.1);
    for _ in 0..3 {
        app.pointer.0 = f64::from(first.0 - 10.0);
        app.moved();
        draw(&mut app);
    }
    app.release();
    assert_eq!((app.active, app.tab().editor.text()), (0, "c.md"));
}

#[test]
fn a_tab_moves_to_a_new_window() {
    let (mut app, path) = app("newwindow", b"first\n");
    let other = path.with_file_name("b.md");
    fs::write(&other, "second\n").expect("write");
    // The only tab has its window already.
    right_click(&mut app, Action::Tab(0));
    choose(&mut app, OnTarget::NewWindow);
    assert!(app.tabs.len() == 1 && app.message.is_some());
    assert!(app.open_file(other.clone()));
    // Unsaved text would be lost on the way.
    app.edit(|e| e.type_text("x"));
    right_click(&mut app, Action::Tab(1));
    choose(&mut app, OnTarget::NewWindow);
    assert!(app.tabs.len() == 2 && app.status_text().contains("Save"));
    app.save(None);
    draw(&mut app);
    let (x, y) = place_of(&app, Action::Tab(1));
    // Released over the title bar it stays, far outside it goes.
    for (beside, left) in [(-20.0, 2), (-200.0, 1)] {
        click(&mut app, x, y);
        drag_to(&mut app, x, beside);
        assert_eq!(app.tabs.len(), left);
    }
    assert_eq!(app.tab().editor.text(), "first\n");
    assert_eq!(read(&other), "xsecond\n");
}

#[test]
fn a_file_is_found_by_its_name_and_opened() {
    let (mut app, path) = app("names", b"first\n");
    let folder = path.with_file_name("sub");
    fs::create_dir_all(&folder).expect("folder");
    for name in ["meeting one.md", "meeting two.md"] {
        fs::write(folder.join(name), name).expect("write");
    }
    ctrl(&mut app, "t");
    assert!(app.sidebar.visible);
    typed(&mut app, "meet");
    draw(&mut app);
    assert_eq!(app.sidebar.rows().len(), 2);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.tab().editor.text(), "meeting two.md");
    // The tree is back, and typing goes to the text again.
    assert!(!app.sidebar.names.active() && app.finder.focus.is_none());
    typed(&mut app, "x");
    assert_eq!(app.tab().editor.text(), "xmeeting two.md");
    // A click leaves the list for the next file; its menu is that of the tree.
    ctrl(&mut app, "t");
    typed(&mut app, "one");
    draw(&mut app);
    let (x, y) = place_of(&app, Action::File(0));
    click(&mut app, x, y);
    assert_eq!(app.tab().editor.text(), "meeting one.md");
    assert!(app.sidebar.names.active());
    right_click(&mut app, Action::File(0));
    assert_eq!(
        app.target,
        Some(menu::Target::File(app.sidebar.rows()[0].path.clone()))
    );
    app.menu = None;
    draw(&mut app);
    let (x, y) = place_of(&app, Action::EndNames);
    click(&mut app, x, y);
    assert!(!app.sidebar.names.active());
    // A hidden field takes no keys.
    ctrl(&mut app, "t");
    ctrl(&mut app, "j");
    typed(&mut app, "y");
    assert!(app.tab().editor.text().contains('y') && !app.sidebar.names.active());
}

#[test]
fn the_tree_shows_code_unless_only_documents_are_wanted() {
    let (mut app, path) = app("codetree", b"first\n");
    for name in ["main.rs", "Makefile", "photo.raw", "notes.txt"] {
        fs::write(path.with_file_name(name), "find me\n").expect("write");
    }
    app.sidebar.refresh();
    let names = |app: &App| {
        let names: Vec<&str> = app.sidebar.rows().iter().map(|e| e.name.as_str()).collect();
        names.join(" ")
    };
    assert_eq!(names(&app), "a.md main.rs Makefile notes.txt");
    app.command(Command::Documents, None);
    assert_eq!(names(&app), "a.md notes.txt");
    assert!(app.checked().contains(&Command::Documents));
    let store = path.with_file_name("state");
    app.memory_path = Some(store.clone());
    app.store_memory();
    app.command(Command::Documents, None);
    app.restore_memory(store);
    assert_eq!(names(&app), "a.md notes.txt");
    // Code opens as text, without a preview.
    app.command(Command::Documents, None);
    assert!(app.open_file(path.with_file_name("main.rs")));
    assert_eq!((app.mode(), app.tab().kind), (Mode::Source, Kind::Text));
}

#[test]
fn an_image_is_shown_in_a_tab() {
    let (mut app, path) = app("imagetab", b"text\n");
    let file = path.with_file_name("a (1) [b].svg");
    let svg = |color: &str| {
        let size = "width='40' height='20'";
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' {size}><rect {size} fill='{color}'/></svg>"
        )
    };
    fs::write(&file, svg("#ff0000")).expect("write");
    app.size = (1000, 800);
    let shows = |app: &mut App, color: u32| {
        let mut pixels = vec![0; 1000 * 800];
        app.render(&mut Canvas::new(&mut pixels, 1000, 800));
        // The first frame asks for the image; without a window it is there at once.
        app.render(&mut Canvas::new(&mut pixels, 1000, 800));
        pixels.iter().filter(|&&p| p & 0xff_ffff == color).count()
    };
    app.dropped(file.clone());
    assert_eq!((app.tab().kind, app.mode()), (Kind::Image, Mode::View));
    assert!(app.message.is_none());
    assert_eq!(shows(&mut app, 0xff0000), 800);
    // Nothing can change it.
    for key in ["e", "h", "s", "b"] {
        ctrl(&mut app, key);
    }
    named(&mut app, NamedKey::Escape);
    click(&mut app, 300.0, 300.0);
    app.release();
    typed(&mut app, "x");
    app.save(None);
    assert!(app.save_as(&path.with_file_name("b.md"), None).is_err());
    assert!(!app.tab().editor.is_modified() && app.mode() == Mode::View);
    assert_eq!(read(&file), svg("#ff0000"));
    // It follows the file, also under another name.
    fs::write(&file, svg("#0000fe ")).expect("write");
    app.check_disk();
    assert_eq!(shows(&mut app, 0x0000fe), 800);
    let new = path.with_file_name("new.svg");
    app.rename_file(&file, &new).expect("rename");
    assert_eq!(shows(&mut app, 0x0000fe), 800);
    app.activate(0);
    app.activate(1);
    assert_eq!(shows(&mut app, 0x0000fe), 800);
}

#[test]
fn line_breaks_are_shown_if_the_user_wants_them() {
    let (mut app, path) = app("breaks", b"one\ntwo\n");
    let other = path.with_file_name("b.md");
    fs::write(&other, "three\nfour\n").expect("write");
    app.set_mode(Mode::View);
    let shown = |app: &mut App| {
        draw(app);
        app.tab_mut().view.select_all();
        app.tab()
            .view
            .selected_text()
            .expect("text")
            .trim_end()
            .to_owned()
    };
    assert_eq!(shown(&mut app), "one two");
    app.command(Command::LineBreaks, None);
    assert_eq!(shown(&mut app), "one\ntwo");
    assert!(app.checked().contains(&Command::LineBreaks));
    assert!(app.open_file(other));
    assert_eq!(shown(&mut app), "three\nfour");
    // Typing behind the break goes to the second line of the source.
    app.tab_mut().editor.set_cursor(6, false);
    app.start_writing();
    typed(&mut app, "x");
    assert_eq!(app.tab().editor.text(), "three\nxfour\n");
    named(&mut app, NamedKey::ArrowLeft);
    named(&mut app, NamedKey::ArrowLeft);
    typed(&mut app, "y");
    assert_eq!(app.tab().editor.text(), "threey\nxfour\n");
    named(&mut app, NamedKey::Escape);
    let store = path.with_file_name("state");
    app.memory_path = Some(store.clone());
    app.store_memory();
    app.command(Command::LineBreaks, None);
    assert_eq!(shown(&mut app), "threey xfour");
    app.restore_memory(store);
    assert_eq!(shown(&mut app), "threey\nxfour");
}

#[test]
fn code_is_colored_unless_the_user_switches_it_off() {
    let block = format!("/*\n{}*/\nlet x = 1;\n", "fn a\n".repeat(60));
    let source = format!("```rust\n{block}```\n\n```\nlet x\n```\n");
    let (mut app, path) = app("colors", source.as_bytes());
    let keyword = crate::view::color(app.theme().keyword);
    // The words that are colored in the formatted text, from the end of the code on.
    let colored = |app: &mut App| {
        app.command(Command::Preview, None);
        let size = (app.size.0 as usize, app.size.1 as usize);
        let App { tabs, fonts, .. } = app;
        let view = &mut tabs[0].view;
        view.end(fonts);
        let mut pixels = vec![0; size.0 * size.1];
        app.render(&mut Canvas::new(&mut pixels, size.0, size.1));
        app.tabs[0].view.glyphs_in(keyword)
    };
    assert_eq!(colored(&mut app), 3, "only `let` behind the comment");
    app.command(Command::SyntaxColors, None);
    assert_eq!(colored(&mut app), 0);
    assert!(!app.checked().contains(&Command::SyntaxColors));
    app.command(Command::SyntaxColors, None);
    // Without its beginning the comment is code, also in the later pieces of the block.
    app.tab_mut().editor.set_cursor(8, false);
    app.tab_mut().editor.set_cursor(10, true);
    app.tab_mut().editor.paste("");
    app.tab_mut().refresh_view();
    assert!(colored(&mut app) > 20);
    app.command(Command::SyntaxColors, None);
    let store = path.with_file_name("state");
    app.memory_path = Some(store.clone());
    app.store_memory();
    app.command(Command::SyntaxColors, None);
    app.restore_memory(store);
    assert_eq!(colored(&mut app), 0);
}
