use horch_core::review::session::{Draft, Focus, Mode, Prompt, ReviewState};
use horch_core::review::{LineRange, ReviewTarget};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Widget};

const WIDE: u16 = 80;
const EDITOR_ROWS: u16 = 8;
const CARET: char = '▏';
const TAB: &str = "    ";

const BROWSE_HINT: &str =
    "? help  c change  q question  d delete  v select  e edit  x remove  Tab notes  f finish  Q quit";
const SELECT_HINT: &str = "move to extend  c change  q question  d delete  a note  Esc cancel";
const EDIT_HINT: &str = "Enter save  Esc cancel  Tab kind  Alt-Enter or Ctrl-J new line";
const FINISH_PROMPT: &str = "a: approved, n: annotated, x: dismissed, Esc: back";
const CONFIRM_PROMPT: &str =
    "notes exist; press a again for approved, n for annotated, Esc to cancel";
const QUIT_PROMPT: &str = "x: finish as dismissed, q: abort without writing, Esc: back";
const HELP_PROMPT: &str = "? or Esc: close the help";

const HELP: &[&str] = &[
    "j k Up Down       move 1 line",
    "PgUp PgDn         move 1 page (also Ctrl-U Ctrl-D)",
    "g G Home End      first or last line",
    "v Space           start a range, Esc cancels it",
    "c q d             add a change, question or delete note",
    "a Enter           add a note, Tab picks the kind",
    "Tab               focus the file or the notes list",
    "n p               next or previous note",
    "e                 edit the note (Enter in the list)",
    "x Delete          remove the note",
    "f                 finish: approved, annotated, dismissed",
    "A S D             finish as approved, annotated, dismissed",
    "Q Ctrl-C          quit",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub path: String,
    pub slug: String,
    pub target: ReviewTarget,
    pub round: u32,
}

impl Header {
    fn text(&self, notes: usize) -> String {
        format!(
            "{}  slug {}  target {}  round {}  notes {notes}",
            self.path, self.slug, self.target, self.round
        )
    }
}

struct Areas {
    header: Rect,
    file: Rect,
    notes: Rect,
    editor: Rect,
    footer: Rect,
    wide: bool,
}

fn areas(state: &ReviewState, area: Rect) -> Areas {
    let footer_rows = footer_lines(state, area.width).len() as u16;
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(footer_rows.min((area.height / 3).max(1))),
    ])
    .areas(area);
    let editor_rows = match state.mode {
        Mode::EditNote(_) => EDITOR_ROWS.min(body.height / 2),
        _ => 0,
    };
    let [upper, editor] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(editor_rows)]).areas(body);
    let wide = area.width >= WIDE;
    let [file, notes] = if wide {
        Layout::horizontal([Constraint::Percentage(65), Constraint::Percentage(35)]).areas(upper)
    } else {
        let rows = upper.height / 3;
        Layout::vertical([Constraint::Min(0), Constraint::Length(rows)]).areas(upper)
    };
    Areas {
        header,
        file,
        notes,
        editor,
        footer,
        wide,
    }
}

pub fn fit(state: &mut ReviewState, area: Rect) {
    let file = areas(state, area).file;
    let width = text_width(state, file.width);
    let rows = file.height as usize;
    let height = |line: usize| wrap(&state.lines[line - 1], width).len();
    let mut lowest = state.cursor_line;
    let mut used = height(lowest);
    while lowest > 1 && used + height(lowest - 1) <= rows {
        lowest -= 1;
        used += height(lowest);
    }
    let top = state.top_line.clamp(lowest, state.cursor_line);
    let mut visible = 0;
    let mut filled = 0;
    for line in top..=state.lines.len() {
        filled += height(line);
        if filled > rows {
            break;
        }
        visible += 1;
    }
    state.top_line = top;
    state.page = visible.max(1);
}

fn digits(n: usize) -> usize {
    n.to_string().len()
}

fn badge_width(state: &ReviewState) -> usize {
    digits(state.notes.len()) + 2
}

fn prefix_width(state: &ReviewState) -> usize {
    digits(state.lines.len()) + badge_width(state) + 3
}

fn text_width(state: &ReviewState, width: u16) -> usize {
    (width as usize).saturating_sub(prefix_width(state)).max(1)
}

fn char_width(c: char) -> usize {
    if c.is_ascii() {
        1
    } else {
        Span::raw(c.to_string()).width()
    }
}

fn shown(text: &str) -> String {
    text.replace('\t', TAB)
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    let mut used = 0;
    for c in shown(text).chars() {
        let wide = char_width(c);
        if used + wide > width && !row.is_empty() {
            let tail = row.rfind(' ').map(|at| row.split_off(at + 1));
            rows.push(std::mem::replace(&mut row, tail.unwrap_or_default()));
            used = row.chars().map(char_width).sum();
        }
        row.push(c);
        used += wide;
    }
    rows.push(row);
    rows
}

fn wrap_lines(text: &str, width: usize) -> Vec<String> {
    text.split('\n')
        .flat_map(|line| wrap(line, width))
        .collect()
}

pub fn draw_buf(header: &Header, state: &ReviewState, area: Rect, buf: &mut Buffer) {
    Clear.render(area, buf);
    let areas = areas(state, area);
    Paragraph::new(header.text(state.notes.len()))
        .style(Style::new().add_modifier(Modifier::BOLD))
        .render(areas.header, buf);
    draw_file(state, areas.file, buf);
    draw_notes(state, areas.notes, areas.wide, buf);
    if let Mode::EditNote(draft) = &state.mode {
        draw_editor(draft, areas.editor, buf);
    }
    let footer: Vec<Line> = footer_lines(state, area.width)
        .into_iter()
        .map(Line::from)
        .collect();
    Paragraph::new(footer)
        .style(Style::new().add_modifier(Modifier::BOLD))
        .render(areas.footer, buf);
    if state.prompt == Some(Prompt::Help) {
        draw_help(areas.file.union(areas.notes), buf);
    }
}

fn footer_lines(state: &ReviewState, width: u16) -> Vec<String> {
    let prompt = state.prompt.map(|prompt| match prompt {
        Prompt::Finish => FINISH_PROMPT,
        Prompt::ConfirmApprove => CONFIRM_PROMPT,
        Prompt::Quit => QUIT_PROMPT,
        Prompt::Help => HELP_PROMPT,
    });
    let message = prompt.or(state.status.as_deref());
    match message {
        Some(text) => wrap(text, (width as usize).max(1)),
        None => vec![hint(&state.mode).to_string()],
    }
}

fn hint(mode: &Mode) -> &'static str {
    match mode {
        Mode::Browse => BROWSE_HINT,
        Mode::SelectRange { .. } => SELECT_HINT,
        Mode::EditNote(_) => EDIT_HINT,
    }
}

fn highlighted(state: &ReviewState) -> LineRange {
    match &state.mode {
        Mode::EditNote(draft) => draft.range,
        _ => state.selection(),
    }
}

fn badge(state: &ReviewState, line: usize) -> String {
    match state.notes_on(line).as_slice() {
        [] => String::new(),
        [only] => format!("N{}", only + 1),
        [first, ..] => format!("N{}+", first + 1),
    }
}

fn file_rows(state: &ReviewState, line: usize, width: usize) -> Vec<Line<'static>> {
    let cursor = if line == state.cursor_line { '>' } else { ' ' };
    let first = format!(
        "{cursor}{line:>digits$} {badge:<badges$} ",
        digits = digits(state.lines.len()),
        badge = badge(state, line),
        badges = badge_width(state),
    );
    let rest = " ".repeat(prefix_width(state));
    let style = if highlighted(state).contains(line) {
        Style::new().add_modifier(Modifier::REVERSED)
    } else {
        Style::new()
    };
    wrap(&state.lines[line - 1], width)
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            let prefix = if i == 0 { first.clone() } else { rest.clone() };
            Line::from(vec![Span::raw(prefix), Span::styled(text, style)])
        })
        .collect()
}

fn draw_file(state: &ReviewState, area: Rect, buf: &mut Buffer) {
    let width = text_width(state, area.width);
    let rows: Vec<Line> = (state.top_line..=state.lines.len())
        .flat_map(|line| file_rows(state, line, width))
        .take(area.height as usize)
        .collect();
    Paragraph::new(rows).render(area, buf);
}

fn note_rows(state: &ReviewState, index: usize, width: usize) -> Vec<Line<'static>> {
    let note = &state.notes[index];
    let selected = index == state.selected && state.focus == Focus::Notes;
    let style = if selected {
        Style::new().add_modifier(Modifier::REVERSED)
    } else {
        Style::new().add_modifier(Modifier::BOLD)
    };
    let head = format!("N{} {} {}", index + 1, note.kind, note.range);
    let mut rows = vec![Line::styled(head, style)];
    let quote = format!("\"{}\"", note.quote);
    rows.extend(wrap(&quote, width).into_iter().take(1).map(Line::from));
    rows.extend(wrap_lines(&note.text, width).into_iter().map(Line::from));
    rows
}

fn draw_notes(state: &ReviewState, area: Rect, wide: bool, buf: &mut Buffer) {
    let borders = match (wide, area.height) {
        (true, _) => Borders::LEFT | Borders::TOP,
        (false, 3..) => Borders::TOP,
        (false, _) => Borders::NONE,
    };
    let title = format!("Notes ({})", state.notes.len());
    let block = Block::new().borders(borders);
    let block = if borders.contains(Borders::TOP) {
        block.title(title)
    } else {
        block
    };
    let inner = block.inner(area);
    block.render(area, buf);
    let width = (inner.width as usize).max(1);
    if state.notes.is_empty() {
        Paragraph::new("No notes yet.").render(inner, buf);
        return;
    }
    let blocks: Vec<Vec<Line>> = (0..state.notes.len())
        .map(|i| note_rows(state, i, width))
        .collect();
    let first: usize = blocks[..state.selected].iter().map(Vec::len).sum();
    let end = first + blocks[state.selected].len();
    let offset = end.saturating_sub(inner.height as usize).min(first);
    let rows: Vec<Line> = blocks
        .into_iter()
        .flatten()
        .skip(offset)
        .take(inner.height as usize)
        .collect();
    Paragraph::new(rows).render(inner, buf);
}

fn draw_editor(draft: &Draft, area: Rect, buf: &mut Buffer) {
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let title = format!("{} {} \"{}\"", draft.kind, draft.range, draft.quote);
    Paragraph::new(title)
        .style(Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED))
        .render(head, buf);
    let rows = wrap_lines(&draft.text_with_caret(CARET), (body.width as usize).max(1));
    let caret = rows.iter().position(|row| row.contains(CARET)).unwrap_or(0);
    let offset = (caret + 1).saturating_sub(body.height as usize);
    let rows: Vec<Line> = rows
        .into_iter()
        .skip(offset)
        .take(body.height as usize)
        .map(Line::from)
        .collect();
    Paragraph::new(rows).render(body, buf);
}

fn draw_help(area: Rect, buf: &mut Buffer) {
    Clear.render(area, buf);
    let rows: Vec<Line> = HELP.iter().map(|line| Line::from(*line)).collect();
    Paragraph::new(rows).render(area, buf);
}

#[cfg(test)]
mod tests {
    use super::*;
    use horch_core::review::keys::{parse_script_line, Key, KeyInput, ScriptStep};
    use horch_core::review::session::on_key;

    const SIZES: [(u16, u16); 2] = [(20, 6), (120, 40)];

    fn header() -> Header {
        Header {
            path: "docs/specs/retry-limit.md".into(),
            slug: "retry-limit".into(),
            target: ReviewTarget::Spec,
            round: 2,
        }
    }

    fn state(lines: usize, script: &[&str]) -> ReviewState {
        let text: String = (1..=lines).map(|n| format!("text {n}\n")).collect();
        let mut state = ReviewState::new(&text);
        for line in script {
            match parse_script_line(line).unwrap() {
                ScriptStep::Key(key) => {
                    on_key(&mut state, key);
                }
                ScriptStep::Type(text) => text.chars().for_each(|c| {
                    on_key(&mut state, KeyInput::plain(Key::Char(c)));
                }),
                ScriptStep::Paste(_) => unreachable!("no test pastes"),
            }
        }
        state
    }

    fn frame(state: &mut ReviewState, (width, height): (u16, u16)) -> Vec<String> {
        let area = Rect::new(0, 0, width, height);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        fit(state, area);
        terminal
            .draw(|f| draw_buf(&header(), state, f.area(), f.buffer_mut()))
            .unwrap();
        let buf = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect())
            .collect()
    }

    fn text(state: &mut ReviewState, size: (u16, u16)) -> String {
        frame(state, size).join("\n")
    }

    fn assert_holds(text: &str, parts: &[&str]) {
        for part in parts {
            assert!(text.contains(part), "no {part:?} in:\n{text}");
        }
    }

    #[test]
    fn story_7_the_header_names_the_review() {
        let mut s = state(3, &["c", "type a", "enter"]);
        let rows = frame(&mut s, (120, 40));
        assert_holds(
            &rows[0],
            &[
                "docs/specs/retry-limit.md",
                "slug retry-limit",
                "target spec",
                "round 2",
                "notes 1",
            ],
        );
    }

    #[test]
    fn story_8_lines_have_numbers_and_the_cursor_line_is_marked() {
        for size in SIZES {
            let mut s = state(12, &["j"]);
            let rows = frame(&mut s, size);
            assert!(rows[1].starts_with("  1     text 1"), "{rows:?}");
            assert!(rows[2].starts_with("> 2     text 2"), "{rows:?}");
        }
    }

    #[test]
    fn story_8_the_cursor_line_and_the_range_are_highlighted() {
        let mut s = state(5, &["j", "v", "j"]);
        let area = Rect::new(0, 0, 40, 12);
        let mut buf = Buffer::empty(area);
        fit(&mut s, area);
        draw_buf(&header(), &s, area, &mut buf);
        let reversed: Vec<bool> = (1..=5)
            .map(|y| buf[(8, y)].modifier.contains(Modifier::REVERSED))
            .collect();
        assert_eq!(reversed, [false, true, true, false, false]);
    }

    #[test]
    fn story_8_the_cursor_stays_in_view() {
        for size in SIZES {
            let mut s = state(100, &["G"]);
            assert_holds(&text(&mut s, size), &[">100     text 100"]);
            on_key(&mut s, KeyInput::plain(Key::Home));
            assert_holds(&text(&mut s, size), &[">  1     text 1"]);
        }
    }

    #[test]
    fn story_8_a_long_line_wraps_at_a_space() {
        let mut s = ReviewState::new(&format!("{}end\nnext\n", "word ".repeat(10)));
        let rows = frame(&mut s, (40, 20));
        assert!(rows[1].starts_with(">1"), "{rows:?}");
        assert!(rows[1].trim_end().ends_with("word"), "{rows:?}");
        assert!(rows[2].contains("word end"), "{rows:?}");
        assert!(rows[3].contains("next"), "{rows:?}");
    }

    #[test]
    fn story_8_wide_and_control_characters_do_not_break_a_frame() {
        for size in SIZES {
            let mut s = ReviewState::new("\u{1b}[31m\t日本語日本語日本語日本語\u{0}\n\n");
            let shown = text(&mut s, size);
            assert!(!shown.contains('\u{1b}'));
            assert_holds(&shown, &["[31m"]);
        }
    }

    #[test]
    fn story_9_the_page_is_the_visible_line_count() {
        let mut s = state(100, &[]);
        fit(&mut s, Rect::new(0, 0, 120, 40));
        assert_eq!(s.page, 38);
        fit(&mut s, Rect::new(0, 0, 20, 6));
        assert!((1..=4).contains(&s.page), "{}", s.page);
    }

    #[test]
    fn story_13_the_editor_shows_the_kind_the_range_the_quote_and_the_text() {
        let mut s = state(3, &["v", "j", "q", "type why"]);
        assert_holds(
            &text(&mut s, (120, 40)),
            &["question L1-L2 \"text 1\"", "why▏"],
        );
        assert_holds(&text(&mut s, (20, 6)), &["question L1-L2", "why▏"]);
    }

    #[test]
    fn story_15_a_long_draft_keeps_the_caret_in_view() {
        for size in SIZES {
            let mut s = state(3, &["c"]);
            for _ in 0..300 {
                on_key(&mut s, KeyInput::plain(Key::Char('x')));
                on_key(&mut s, KeyInput::plain(Key::Char(' ')));
            }
            assert_holds(&text(&mut s, size), &["▏"]);
        }
    }

    #[test]
    fn story_17_annotated_lines_have_a_gutter_marker() {
        let script = ["v", "j", "c", "type a", "enter", "q", "type b", "enter"];
        for size in SIZES {
            let mut s = state(3, &script);
            let rows = frame(&mut s, size);
            assert!(rows[1].starts_with(" 1 N1  text 1"), "{rows:?}");
            assert!(rows[2].starts_with(">2 N1+ text 2"), "{rows:?}");
        }
    }

    #[test]
    fn story_18_the_notes_list_shows_each_note() {
        let mut s = state(
            3,
            &[
                "c",
                "type fix this",
                "enter",
                "G",
                "d",
                "type drop",
                "enter",
            ],
        );
        assert_holds(
            &text(&mut s, (120, 40)),
            &[
                "Notes (2)",
                "N1 change L1-L1",
                "\"text 1\"",
                "fix this",
                "N2 delete L3-L3",
                "\"text 3\"",
                "drop",
            ],
        );
        assert_holds(&text(&mut s, (20, 6)), &["N2 delete L3-L3"]);
    }

    #[test]
    fn story_18_an_empty_notes_list_says_so() {
        for size in SIZES {
            assert_holds(&text(&mut state(3, &[]), size), &["No notes yet."]);
        }
    }

    #[test]
    fn story_20_the_selected_note_stays_in_view() {
        let mut script = Vec::new();
        for _ in 0..30 {
            script.extend(["c", "type note", "enter", "j"]);
        }
        let mut s = state(30, &script);
        assert_holds(&text(&mut s, (120, 40)), &["N30 change L30-L30"]);
        on_key(&mut s, KeyInput::plain(Key::Tab));
        on_key(&mut s, KeyInput::plain(Key::Home));
        assert_holds(&text(&mut s, (120, 40)), &["N1 change L1-L1"]);
    }

    #[test]
    fn story_23_the_prompts_show_every_choice_at_each_size() {
        let cases: [(&[&str], &[&str]); 4] = [
            (&["f"], &["approved", "annotated", "dismissed"]),
            (&["c", "type a", "enter", "A"], &["approved", "Esc"]),
            (&["Q"], &["x: finish", "dismissed"]),
            (&["S"], &["add at least 1 note"]),
        ];
        for (script, parts) in cases {
            assert_holds(&text(&mut state(3, script), (120, 40)), parts);
            frame(&mut state(3, script), (20, 6));
        }
    }

    #[test]
    fn story_30_the_help_shows_the_keys() {
        assert_holds(
            &text(&mut state(3, &["?"]), (120, 40)),
            &["start a range", "finish: approved, annotated, dismissed"],
        );
        frame(&mut state(3, &["?"]), (20, 6));
    }

    #[test]
    fn story_30_no_size_breaks_a_frame() {
        for script in [&["c", "type a"][..], &["f"], &["?"], &["v", "j"]] {
            for (width, height) in [(1, 1), (2, 2), (5, 3), (79, 5), (80, 4)] {
                frame(&mut state(40, script), (width, height));
            }
        }
    }
}
