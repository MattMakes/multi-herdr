use super::*;
use crate::review::keys::{parse_script_line, ScriptStep};

fn session(lines: usize) -> ReviewState {
    let text: String = (1..=lines).map(|n| format!("line {n}\n")).collect();
    ReviewState::new(&text)
}

fn feed(state: &mut ReviewState, script: &[&str]) -> ReviewAction {
    let mut last = ReviewAction::None;
    for line in script {
        last = match parse_script_line(line).unwrap() {
            ScriptStep::Key(key) => on_key(state, key),
            ScriptStep::Paste(text) => {
                on_paste(state, &text);
                ReviewAction::None
            }
            ScriptStep::Type(text) => {
                for c in text.chars() {
                    on_key(state, KeyInput::plain(Key::Char(c)));
                }
                ReviewAction::None
            }
        };
    }
    last
}

fn with_note(lines: usize) -> ReviewState {
    let mut state = session(lines);
    feed(&mut state, &["c", "type first", "enter"]);
    assert_eq!(state.notes.len(), 1);
    state
}

fn summary(state: &ReviewState) -> Vec<String> {
    state
        .notes
        .iter()
        .enumerate()
        .map(|(i, n)| format!("N{} {} {} {}", i + 1, n.kind, n.range, n.text))
        .collect()
}

fn draft(state: &ReviewState) -> &Draft {
    match &state.mode {
        Mode::EditNote(draft) => draft,
        other => panic!("not in the editor: {other:?}"),
    }
}

#[test]
fn story_9_the_cursor_moves_by_line_and_stops_at_the_ends() {
    let mut state = session(3);
    for (key, line) in [
        ("k", 1),
        ("j", 2),
        ("down", 3),
        ("j", 3),
        ("up", 2),
        ("k", 1),
        ("G", 3),
        ("g", 1),
        ("end", 3),
        ("home", 1),
    ] {
        feed(&mut state, &[key]);
        assert_eq!(state.cursor_line, line, "{key}");
    }
}

#[test]
fn story_9_the_cursor_moves_by_page() {
    let mut state = session(50);
    state.page = 10;
    for (key, line) in [
        ("pgdn", 11),
        ("ctrl-d", 21),
        ("pgup", 11),
        ("ctrl-u", 1),
        ("ctrl-u", 1),
    ] {
        feed(&mut state, &[key]);
        assert_eq!(state.cursor_line, line, "{key}");
    }
    assert_eq!(state.mode, Mode::Browse);
}

#[test]
fn story_10_a_selection_grows_and_shrinks_with_the_cursor() {
    for start in ["v", "space"] {
        let mut state = session(9);
        feed(&mut state, &["j", "j", start, "j", "j"]);
        assert_eq!(state.selection().to_string(), "L3-L5");
        feed(&mut state, &["k"]);
        assert_eq!(state.selection().to_string(), "L3-L4");
        feed(&mut state, &["g"]);
        assert_eq!(state.selection().to_string(), "L1-L3");
    }
}

#[test]
fn story_11_esc_cancels_a_selection() {
    let mut state = session(9);
    feed(&mut state, &["v", "j", "j", "esc"]);
    assert_eq!(state.mode, Mode::Browse);
    assert_eq!(state.selection().to_string(), "L3-L3");
    assert!(state.notes.is_empty());
}

#[test]
fn story_12_each_kind_key_adds_a_note_of_that_kind() {
    for (key, kind) in [
        ("c", "change"),
        ("q", "question"),
        ("d", "delete"),
        ("a", "change"),
        ("enter", "change"),
    ] {
        let mut state = session(3);
        feed(&mut state, &["j", key, "type text", "enter"]);
        assert_eq!(summary(&state), [format!("N1 {kind} L2-L2 text")]);
        assert_eq!(state.mode, Mode::Browse);
    }
}

#[test]
fn story_12_a_note_takes_the_selected_range_and_clears_the_selection() {
    let mut state = session(9);
    feed(&mut state, &["j", "v", "j", "j", "q", "type why", "enter"]);
    assert_eq!(summary(&state), ["N1 question L2-L4 why"]);
    assert_eq!(state.notes[0].quote, "line 2");
    assert_eq!(state.mode, Mode::Browse);
}

#[test]
fn story_13_the_draft_holds_the_anchor_and_the_quote() {
    let mut state = ReviewState::new(&format!("{}\nb\n", "x".repeat(100)));
    feed(&mut state, &["v", "j", "c"]);
    assert_eq!(draft(&state).range.to_string(), "L1-L2");
    assert_eq!(draft(&state).quote, "x".repeat(80));
}

#[test]
fn story_14_the_editor_cycles_the_kind_and_keeps_the_text() {
    let mut state = session(3);
    feed(&mut state, &["c", "type keep"]);
    for (key, kind) in [
        ("tab", NoteKind::Question),
        ("tab", NoteKind::Delete),
        ("tab", NoteKind::Change),
        ("backtab", NoteKind::Delete),
    ] {
        feed(&mut state, &[key]);
        assert_eq!(draft(&state).kind, kind);
        assert_eq!(draft(&state).text(), "keep");
    }
}

#[test]
fn story_15_an_empty_note_is_refused() {
    let mut state = session(3);
    feed(&mut state, &["c", "enter"]);
    assert_eq!(state.status.as_deref(), Some(EMPTY_NOTE));
    feed(&mut state, &["space", "ctrl-s"]);
    assert_eq!(state.status.as_deref(), Some(EMPTY_NOTE));
    assert!(matches!(state.mode, Mode::EditNote(_)));
    assert!(state.notes.is_empty());
    feed(&mut state, &["type ok", "ctrl-s"]);
    assert_eq!(summary(&state), ["N1 change L1-L1 ok"]);
    assert_eq!(state.status, None);
}

#[test]
fn story_15_the_editor_edits_at_its_caret() {
    let mut state = session(3);
    feed(
        &mut state,
        &[
            "c",
            "type abd",
            "left",
            "type c",
            "home",
            "type >",
            "end",
            "type !x",
            "backspace",
            "home",
            "delete",
            "right",
            "type é",
            "enter",
        ],
    );
    assert_eq!(state.notes[0].text, "aébcd!");
}

#[test]
fn story_15_a_note_can_hold_more_than_one_line() {
    let mut state = session(3);
    feed(
        &mut state,
        &["c", "type one", "alt-enter", "ctrl-j", "type two", "enter"],
    );
    assert_eq!(state.notes[0].text, "one\ntwo");
}

#[test]
fn story_15_a_paste_is_text_in_the_editor_and_nothing_elsewhere() {
    let mut state = session(3);
    feed(&mut state, &["paste A\\nS\\nD"]);
    assert_eq!(state.mode, Mode::Browse);
    feed(&mut state, &["c"]);
    on_paste(&mut state, "one\r\ntwo\t\u{1b}x");
    feed(&mut state, &["enter"]);
    assert_eq!(state.notes[0].text, "one\ntwo x");
}

#[test]
fn story_16_esc_leaves_the_notes_unchanged() {
    let mut state = with_note(3);
    let before = state.notes.clone();
    feed(&mut state, &["j", "c", "type draft", "esc"]);
    feed(&mut state, &["k", "e", "type more", "esc"]);
    assert_eq!(state.notes, before);
    assert_eq!(state.mode, Mode::Browse);
}

#[test]
fn story_17_a_line_lists_the_notes_on_it() {
    let mut state = session(5);
    feed(&mut state, &["v", "j", "j", "c", "type a", "enter"]);
    feed(&mut state, &["k", "q", "type b", "enter"]);
    assert_eq!(state.notes_on(1), [0]);
    assert_eq!(state.notes_on(2), [0, 1]);
    assert_eq!(state.notes_on(3), [0]);
    assert!(state.notes_on(4).is_empty());
}

#[test]
fn story_19_insert_and_delete_renumber_the_notes() {
    let mut state = session(9);
    feed(&mut state, &["G", "d", "type last", "enter"]);
    feed(&mut state, &["g", "c", "type first", "enter"]);
    feed(&mut state, &["c", "type second", "enter"]);
    assert_eq!(
        summary(&state),
        [
            "N1 change L1-L1 first",
            "N2 change L1-L1 second",
            "N3 delete L9-L9 last"
        ]
    );
    feed(&mut state, &["tab", "g", "x"]);
    assert_eq!(
        summary(&state),
        ["N1 change L1-L1 second", "N2 delete L9-L9 last"]
    );
}

#[test]
fn story_20_tab_moves_the_focus_and_the_list_moves_the_file_cursor() {
    let mut state = session(9);
    feed(&mut state, &["j", "c", "type a", "enter"]);
    feed(&mut state, &["G", "c", "type b", "enter"]);
    feed(&mut state, &["g", "tab"]);
    assert_eq!(state.focus, Focus::Notes);
    feed(&mut state, &["k"]);
    assert_eq!((state.selected, state.cursor_line), (0, 2));
    feed(&mut state, &["j"]);
    assert_eq!((state.selected, state.cursor_line), (1, 9));
    feed(&mut state, &["tab"]);
    assert_eq!(state.focus, Focus::File);
}

#[test]
fn story_20_n_and_p_jump_between_notes() {
    let mut state = session(9);
    feed(&mut state, &["n"]);
    assert_eq!(state.status.as_deref(), Some(NO_NOTES));
    feed(&mut state, &["j", "c", "type a", "enter"]);
    feed(&mut state, &["G", "c", "type b", "enter", "g"]);
    for (key, line) in [("n", 2), ("n", 9), ("n", 9), ("p", 2), ("p", 2)] {
        feed(&mut state, &[key]);
        assert_eq!(state.cursor_line, line, "{key}");
    }
    feed(&mut state, &["G", "k", "p"]);
    assert_eq!(state.cursor_line, 2);
}

#[test]
fn story_20_n_visits_each_note_of_one_line() {
    let mut state = session(3);
    feed(
        &mut state,
        &["c", "type a", "enter", "c", "type b", "enter"],
    );
    feed(&mut state, &["tab", "g", "tab", "n"]);
    assert_eq!(state.selected, 1);
    feed(&mut state, &["p"]);
    assert_eq!(state.selected, 0);
}

#[test]
fn story_21_edit_replaces_the_kind_and_the_text() {
    for open in [&["e"][..], &["tab", "e"], &["tab", "enter"]] {
        let mut state = with_note(3);
        feed(&mut state, open);
        assert_eq!(draft(&state).text(), "first");
        feed(&mut state, &["tab", "type  more", "enter"]);
        assert_eq!(summary(&state), ["N1 question L1-L1 first more"]);
    }
}

#[test]
fn story_21_edit_with_no_note_on_the_line_is_refused() {
    let mut state = with_note(3);
    feed(&mut state, &["j", "e"]);
    assert_eq!(state.mode, Mode::Browse);
    assert_eq!(state.status.as_deref(), Some(NO_NOTE_HERE));
}

#[test]
fn story_22_x_and_delete_remove_the_note() {
    for key in ["x", "delete"] {
        let mut state = with_note(3);
        feed(&mut state, &["j", key]);
        assert_eq!(state.notes.len(), 1);
        feed(&mut state, &["k", key]);
        assert!(state.notes.is_empty());
        assert_eq!(state.selected, 0);
    }
}

#[test]
fn story_23_the_finish_menu_and_the_direct_keys_finish() {
    let approved = ReviewAction::Finish(ReviewDecision::Approved);
    let annotated = ReviewAction::Finish(ReviewDecision::Annotated);
    let dismissed = ReviewAction::Finish(ReviewDecision::Dismissed);
    for keys in [&["f", "a"][..], &["F", "a"], &["A"]] {
        assert_eq!(feed(&mut session(3), keys), approved);
    }
    for keys in [&["f", "n"][..], &["S"]] {
        assert_eq!(feed(&mut with_note(3), keys), annotated);
    }
    for keys in [&["f", "x"][..], &["D"]] {
        assert_eq!(feed(&mut session(3), keys), dismissed);
    }
    let mut state = session(3);
    assert_eq!(feed(&mut state, &["f", "esc"]), ReviewAction::None);
    assert_eq!(state.prompt, None);
}

#[test]
fn story_24_annotated_needs_a_note() {
    for keys in [&["f", "n"][..], &["S"]] {
        let mut state = session(3);
        assert_eq!(feed(&mut state, keys), ReviewAction::None);
        assert_eq!(state.status.as_deref(), Some(ANNOTATED_NEEDS_NOTE));
        assert_eq!(state.prompt, None);
    }
}

#[test]
fn story_25_approved_with_notes_asks_for_confirmation() {
    for keys in [&["f", "a"][..], &["A"]] {
        let mut state = with_note(3);
        assert_eq!(feed(&mut state, keys), ReviewAction::None);
        assert_eq!(state.prompt, Some(Prompt::ConfirmApprove));
        let confirmed = feed(&mut state.clone(), &["a"]);
        assert_eq!(confirmed, ReviewAction::Finish(ReviewDecision::Approved));
        let switched = feed(&mut state.clone(), &["n"]);
        assert_eq!(switched, ReviewAction::Finish(ReviewDecision::Annotated));
        assert_eq!(feed(&mut state, &["esc"]), ReviewAction::None);
        assert_eq!((state.prompt, state.notes.len()), (None, 1));
    }
}

#[test]
fn story_26_quit_offers_dismissed_or_abort() {
    for key in ["Q", "ctrl-c"] {
        let mut state = with_note(3);
        assert_eq!(feed(&mut state, &[key]), ReviewAction::None);
        assert_eq!(state.prompt, Some(Prompt::Quit));
        assert_eq!(feed(&mut state.clone(), &["ctrl-c"]), ReviewAction::None);
        let dismissed = feed(&mut state.clone(), &["x"]);
        assert_eq!(dismissed, ReviewAction::Finish(ReviewDecision::Dismissed));
        assert_eq!(feed(&mut state.clone(), &["q"]), ReviewAction::Abort);
        assert_eq!(feed(&mut state, &["esc"]), ReviewAction::None);
        assert_eq!(state.prompt, None);
    }
}

#[test]
fn story_26_ctrl_c_in_the_editor_keeps_the_draft() {
    let mut state = session(3);
    feed(&mut state, &["c", "type draft", "ctrl-c"]);
    assert_eq!(state.prompt, Some(Prompt::Quit));
    feed(&mut state, &["esc"]);
    assert_eq!(draft(&state).text(), "draft");
}

#[test]
fn story_30_the_help_overlay_takes_no_other_key() {
    let mut state = session(3);
    feed(&mut state, &["?", "j", "c", "A"]);
    assert_eq!(state.prompt, Some(Prompt::Help));
    assert_eq!(state.cursor_line, 1);
    feed(&mut state, &["?"]);
    assert_eq!(state.prompt, None);
    feed(&mut state, &["?", "esc"]);
    assert_eq!(state.prompt, None);
}

#[test]
fn story_8_an_empty_file_has_one_line() {
    let mut state = ReviewState::new("");
    feed(&mut state, &["j", "G", "c", "type a", "enter"]);
    assert_eq!(summary(&state), ["N1 change L1-L1 a"]);
}
