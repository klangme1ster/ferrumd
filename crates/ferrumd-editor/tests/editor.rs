use ferrumd_editor::Editor;
use proptest::prelude::*;

fn at(text: &str) -> Editor {
    // `|` marks the cursor.
    let cursor = text.find('|').expect("cursor mark");
    let mut editor = Editor::new(text.replacen('|', "", 1));
    editor.set_cursor(cursor, false);
    editor
}

fn shown(editor: &Editor) -> String {
    let mut text = editor.text().to_owned();
    text.insert(editor.cursor(), '|');
    text
}

#[test]
fn enter_continues_lists_and_quotes() {
    for (before, after) in [
        ("- a|", "- a\n- |"),
        ("9. a|", "9. a\n10. |"),
        ("  - [x] a|", "  - [x] a\n  - [ ] |"),
        ("> - a|", "> - a\n> - |"),
        ("> q|", "> q\n> |"),
        ("    code|", "    code\n    |"),
        ("- a\n- |", "- a\n|"),
        ("> |", "|"),
        ("-not a list|", "-not a list\n|"),
        ("a|b", "a\n|b"),
    ] {
        let mut editor = at(before);
        editor.enter();
        assert_eq!(shown(&editor), after, "from {before:?}");
    }
}

#[test]
fn windows_line_breaks_are_kept_and_treated_as_one() {
    let mut editor = at("a|\r\nb\r\n");
    editor.right(false);
    assert_eq!(shown(&editor), "a\r\n|b\r\n");
    editor.backspace(false);
    assert_eq!(shown(&editor), "a|b\r\n");
    editor.enter();
    assert_eq!(shown(&editor), "a\r\n|b\r\n");
    editor.paste("x\ny");
    assert_eq!(editor.text(), "a\r\nx\r\nyb\r\n");
}

#[test]
fn typing_is_undone_word_by_word() {
    let mut editor = Editor::new(String::new());
    for c in "one two".chars() {
        editor.type_text(&c.to_string());
    }
    editor.undo();
    assert_eq!(editor.text(), "one ");
    editor.undo();
    assert_eq!(editor.text(), "");
    editor.redo();
    editor.redo();
    assert_eq!(editor.text(), "one two");
}

#[test]
fn saved_state_is_recognized() {
    let mut editor = Editor::new("x".to_owned());
    assert!(!editor.is_modified());
    editor.type_text("a");
    editor.mark_saved();
    editor.type_text("b");
    assert!(editor.is_modified());
    editor.undo();
    assert!(!editor.is_modified());
    editor.undo();
    assert!(editor.is_modified());
}

#[test]
fn cursor_units_stay_together() {
    for unit in [
        "é",
        "e\u{301}",
        "👨\u{200d}👩\u{200d}👧",
        "👍🏽",
        "🇩🇪",
        "❤\u{fe0f}",
    ] {
        let mut editor = at(&format!("a{unit}|🇫🇷b"));
        editor.left(false);
        assert_eq!(editor.cursor(), 1, "{unit}");
        editor.right(false);
        editor.backspace(false);
        assert_eq!(shown(&editor), "a|🇫🇷b", "{unit}");
    }
}

#[test]
fn words() {
    let mut editor = at("foo, bar_baz|  qux");
    editor.word_left(false);
    assert_eq!(shown(&editor), "foo, |bar_baz  qux");
    editor.word_right(false);
    editor.word_right(true);
    assert_eq!(editor.selected(), "  qux");
    editor.select_word(7);
    assert_eq!(editor.selected(), "bar_baz");
}

#[test]
fn indent_and_outdent_lines() {
    let mut editor = Editor::new("a\r\nb\n\nc".to_owned());
    editor.set_cursor(0, false);
    editor.set_cursor(5, true);
    editor.indent(false);
    assert_eq!(editor.text(), "    a\r\n    b\n\nc");
    editor.indent(true);
    assert_eq!(editor.text(), "a\r\nb\n\nc");
    editor.undo();
    editor.undo();
    assert_eq!(editor.text(), "a\r\nb\n\nc");
}

fn lines_of(editor: &Editor) -> Vec<String> {
    (0..editor.line_count())
        .map(|i| editor.line(i).to_owned())
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    /// The incrementally kept lines equal a fresh scan, and undo restores every byte.
    #[test]
    fn edits_keep_lines_and_undo_restores(
        start in "[ab\r\n é]{0,20}",
        steps in proptest::collection::vec((0..30usize, 0..30usize, 0..9u8, "[x\r\n]{0,4}"), 1..12),
    ) {
        let mut editor = Editor::new(start.clone());
        for (from, to, action, input) in steps {
            editor.set_cursor(from, false);
            editor.set_cursor(to, true);
            match action {
                0 => editor.type_text(&input),
                1 => editor.backspace(false),
                2 => editor.delete(true),
                3 => editor.enter(),
                4 => editor.indent(false),
                5 => editor.indent(true),
                6 => editor.undo(),
                7 => editor.redo(),
                _ => editor.paste(&input),
            }
            let fresh = Editor::new(editor.text().to_owned());
            prop_assert_eq!(lines_of(&editor), lines_of(&fresh));
            prop_assert!(editor.text().is_char_boundary(editor.cursor()));
        }
        for _ in 0..40 {
            editor.undo();
        }
        prop_assert_eq!(editor.text(), start);
        prop_assert!(!editor.is_modified());
    }
}

#[test]
fn a_text_whose_oldest_steps_were_dropped_stays_modified() {
    let mut editor = Editor::new("start".to_owned());
    for _ in 0..1500 {
        editor.paste("x");
    }
    for _ in 0..1500 {
        editor.undo();
    }
    assert_ne!(editor.text(), "start");
    assert!(editor.is_modified());
}

#[test]
fn a_huge_list_number_is_no_list() {
    let mut editor = Editor::new("4294967295. x".to_owned());
    editor.set_cursor(editor.text().len(), false);
    editor.enter();
    assert_eq!(editor.text(), "4294967295. x\n");
}

#[test]
fn old_steps_go_when_they_hold_too_much_text() {
    let mut editor = Editor::new(String::new());
    // Every step holds 10 MB, of which 32 may be kept.
    for letter in ["a", "b", "c", "d", "e"] {
        editor.select_all();
        editor.paste(&letter.repeat(5_000_000));
    }
    for _ in 0..5 {
        editor.undo();
    }
    assert!(editor.text().starts_with('b') && editor.is_modified());
}

#[test]
fn a_new_text_keeps_the_cursor_beside_its_neighbours() {
    let mut editor = at("one\r\ntwo |three\r\n");
    editor.set_text("zero\r\none\r\ntwo three\r\n");
    assert_eq!(shown(&editor), "zero\r\none\r\ntwo |three\r\n");
    editor.set_text("zero\r\none\r\ntwo three\r\nfour");
    assert_eq!(shown(&editor), "zero\r\none\r\ntwo |three\r\nfour");
    editor.undo();
    editor.undo();
    assert_eq!(shown(&editor), "one\r\ntwo |three\r\n");
    let revision = editor.revision();
    editor.set_text("one\r\ntwo three\r\n");
    assert_eq!(editor.revision(), revision);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn any_text_can_be_set_and_undone(
        old in "[ab\r\n é€😀]{0,12}",
        new in "[ab\r\n è€😁]{0,12}",
        cursor in 0..30usize,
    ) {
        let mut editor = Editor::new(old.clone());
        editor.set_cursor(cursor, false);
        editor.set_text(&new);
        prop_assert_eq!(editor.text(), &new);
        prop_assert!(new.is_char_boundary(editor.cursor()));
        prop_assert_eq!(lines_of(&editor), lines_of(&Editor::new(new.clone())));
        editor.undo();
        prop_assert_eq!(editor.text(), old);
    }
}
