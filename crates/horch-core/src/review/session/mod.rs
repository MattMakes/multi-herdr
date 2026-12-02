mod draft;

pub use draft::Draft;

use super::keys::{Key, KeyInput};
use super::notes::{quote_line, split_lines, LineRange, NoteKind, ReviewDecision, ReviewNote};

pub const EMPTY_NOTE: &str = "a note needs text; Esc cancels it";
pub const NO_NOTES: &str = "no notes yet";
pub const NO_NOTE_HERE: &str = "no note on this line";
pub const ANNOTATED_NEEDS_NOTE: &str = "add at least 1 note before finishing as annotated";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    SelectRange { anchor_line: usize },
    EditNote(Draft),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    Finish,
    ConfirmApprove,
    Quit,
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    File,
    Notes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewAction {
    None,
    Finish(ReviewDecision),
    Abort,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewState {
    pub lines: Vec<String>,
    pub cursor_line: usize,
    pub top_line: usize,
    pub page: usize,
    pub mode: Mode,
    pub prompt: Option<Prompt>,
    pub focus: Focus,
    pub notes: Vec<ReviewNote>,
    pub selected: usize,
    pub status: Option<String>,
}

impl ReviewState {
    pub fn new(text: &str) -> ReviewState {
        ReviewState {
            lines: split_lines(text),
            cursor_line: 1,
            top_line: 1,
            page: 1,
            mode: Mode::Browse,
            prompt: None,
            focus: Focus::File,
            notes: Vec::new(),
            selected: 0,
            status: None,
        }
    }

    pub fn selection(&self) -> LineRange {
        match self.mode {
            Mode::SelectRange { anchor_line } => LineRange::new(anchor_line, self.cursor_line),
            _ => LineRange::new(self.cursor_line, self.cursor_line),
        }
    }

    pub fn notes_on(&self, line: usize) -> Vec<usize> {
        (0..self.notes.len())
            .filter(|i| self.notes[*i].range.contains(line))
            .collect()
    }

    fn go_to_line(&mut self, line: usize) {
        self.cursor_line = line.clamp(1, self.lines.len());
    }

    fn go_to_note(&mut self, index: usize) {
        if self.notes.is_empty() {
            self.status = Some(NO_NOTES.into());
            return;
        }
        self.selected = index.min(self.notes.len() - 1);
        self.cursor_line = self.notes[self.selected].range.start();
    }

    fn note_under_cursor(&mut self) -> Option<usize> {
        let here = self.notes_on(self.cursor_line);
        let chosen = here
            .iter()
            .find(|i| **i == self.selected)
            .or(here.first())
            .copied();
        if chosen.is_none() {
            self.status = Some(NO_NOTE_HERE.into());
        }
        chosen
    }

    fn open_new(&mut self, kind: NoteKind) {
        let range = self.selection();
        let quote = quote_line(&self.lines[range.start() - 1]);
        self.mode = Mode::EditNote(Draft::new(kind, range, quote));
    }

    fn open_existing(&mut self) {
        if let Some(index) = self.note_under_cursor() {
            self.mode = Mode::EditNote(Draft::of(index, &self.notes[index]));
        }
    }

    fn remove_note(&mut self) {
        if let Some(index) = self.note_under_cursor() {
            self.notes.remove(index);
            self.selected = index.min(self.notes.len().saturating_sub(1));
            self.follow_list();
        }
    }

    fn follow_list(&mut self) {
        if self.notes.is_empty() {
            self.focus = Focus::File;
        } else if self.focus == Focus::Notes {
            self.go_to_note(self.selected);
        }
    }

    fn toggle_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Notes => Focus::File,
            Focus::File if self.notes.is_empty() => {
                self.status = Some(NO_NOTES.into());
                Focus::File
            }
            Focus::File => Focus::Notes,
        };
        self.follow_list();
    }

    fn start_selection(&mut self) {
        self.focus = Focus::File;
        self.mode = Mode::SelectRange {
            anchor_line: self.cursor_line,
        };
    }

    fn jump(&mut self, motion: Motion) {
        let starts = || self.notes.iter().map(|note| note.range.start());
        let cursor = self.cursor_line;
        let on_selected = starts().nth(self.selected) == Some(cursor);
        let target = match motion {
            Motion::Down(_) if on_selected => Some(self.selected + 1),
            Motion::Up(_) if on_selected => Some(self.selected.saturating_sub(1)),
            Motion::Down(_) => starts().position(|start| start > cursor),
            _ => starts().rposition(|start| start < cursor),
        };
        if target.is_some() || self.notes.is_empty() {
            self.go_to_note(target.unwrap_or(0));
        }
    }

    fn save(&mut self, draft: Draft) {
        let Some(note) = draft.note() else {
            self.status = Some(EMPTY_NOTE.into());
            self.mode = Mode::EditNote(draft);
            return;
        };
        self.mode = Mode::Browse;
        self.selected = match draft.editing {
            Some(index) => {
                self.notes[index] = note;
                index
            }
            None => self.insert(note),
        };
    }

    fn insert(&mut self, note: ReviewNote) -> usize {
        let at = self.notes.partition_point(|n| n.range <= note.range);
        self.notes.insert(at, note);
        at
    }

    fn finish(&mut self, decision: ReviewDecision) -> ReviewAction {
        self.prompt = None;
        if decision == ReviewDecision::Annotated && self.notes.is_empty() {
            self.status = Some(ANNOTATED_NEEDS_NOTE.into());
            return ReviewAction::None;
        }
        ReviewAction::Finish(decision)
    }

    fn approve(&mut self) -> ReviewAction {
        if self.notes.is_empty() {
            return self.finish(ReviewDecision::Approved);
        }
        self.prompt = Some(Prompt::ConfirmApprove);
        ReviewAction::None
    }
}

pub fn on_key(state: &mut ReviewState, input: KeyInput) -> ReviewAction {
    state.status = None;
    if let Some(prompt) = state.prompt {
        return on_prompt_key(state, prompt, input);
    }
    if input.is_ctrl('c') {
        state.prompt = Some(Prompt::Quit);
        return ReviewAction::None;
    }
    if let Mode::EditNote(draft) = &state.mode {
        let draft = draft.clone();
        on_editor_key(state, draft, input);
        return ReviewAction::None;
    }
    if move_cursor(state, input) {
        return ReviewAction::None;
    }
    match (input.unmodified(), &state.mode) {
        (Some(key), Mode::SelectRange { .. }) => on_select_key(state, key),
        (Some(key), _) => on_browse_key(state, key),
        (None, _) => ReviewAction::None,
    }
}

pub fn on_paste(state: &mut ReviewState, text: &str) {
    if state.prompt.is_some() {
        return;
    }
    if let Mode::EditNote(draft) = &mut state.mode {
        draft.insert_text(text);
    }
}

fn on_prompt_key(state: &mut ReviewState, prompt: Prompt, input: KeyInput) -> ReviewAction {
    let Some(key) = input.unmodified() else {
        return ReviewAction::None;
    };
    if key == Key::Esc {
        state.prompt = None;
        return ReviewAction::None;
    }
    match (prompt, key) {
        (Prompt::Help, Key::Char('?')) => state.prompt = None,
        (Prompt::Finish, Key::Char('a')) => return state.approve(),
        (Prompt::ConfirmApprove, Key::Char('a')) => return state.finish(ReviewDecision::Approved),
        (Prompt::Finish | Prompt::ConfirmApprove, Key::Char('n')) => {
            return state.finish(ReviewDecision::Annotated)
        }
        (Prompt::Finish | Prompt::Quit, Key::Char('x')) => {
            return state.finish(ReviewDecision::Dismissed)
        }
        (Prompt::Quit, Key::Char('q')) => return ReviewAction::Abort,
        _ => {}
    }
    ReviewAction::None
}

fn on_editor_key(state: &mut ReviewState, mut draft: Draft, input: KeyInput) {
    let newline = input.is_ctrl('j') || (input.alt && input.key == Key::Enter);
    let save = input.is_ctrl('s') || input.unmodified() == Some(Key::Enter);
    if save {
        state.save(draft);
        return;
    }
    if input.unmodified() == Some(Key::Esc) {
        state.mode = Mode::Browse;
        return;
    }
    if newline {
        draft.insert('\n');
    } else {
        edit_draft(&mut draft, input);
    }
    state.mode = Mode::EditNote(draft);
}

fn edit_draft(draft: &mut Draft, input: KeyInput) {
    match (input.unmodified(), input.key) {
        (Some(Key::Tab), _) => draft.kind = draft.kind.next(),
        (Some(Key::BackTab), _) => draft.kind = draft.kind.previous(),
        (Some(key), _) => draft.edit(key),
        (None, Key::Char(c)) if input.ctrl && input.alt => draft.insert(c),
        (None, _) => {}
    }
}

enum Motion {
    Up(usize),
    Down(usize),
    First,
    Last,
}

fn motion(input: KeyInput, page: usize) -> Option<Motion> {
    if input.is_ctrl('u') {
        return Some(Motion::Up(page));
    }
    if input.is_ctrl('d') {
        return Some(Motion::Down(page));
    }
    Some(match input.unmodified()? {
        Key::Up | Key::Char('k') => Motion::Up(1),
        Key::Down | Key::Char('j') => Motion::Down(1),
        Key::PageUp => Motion::Up(page),
        Key::PageDown => Motion::Down(page),
        Key::Home | Key::Char('g') => Motion::First,
        Key::End | Key::Char('G') => Motion::Last,
        _ => return None,
    })
}

fn move_cursor(state: &mut ReviewState, input: KeyInput) -> bool {
    let Some(motion) = motion(input, state.page.max(1)) else {
        return false;
    };
    let target = |from: usize| match motion {
        Motion::Up(n) => from.saturating_sub(n),
        Motion::Down(n) => from.saturating_add(n),
        Motion::First => 0,
        Motion::Last => usize::MAX,
    };
    match state.focus {
        Focus::File => state.go_to_line(target(state.cursor_line)),
        Focus::Notes => state.go_to_note(target(state.selected)),
    }
    true
}

fn on_select_key(state: &mut ReviewState, key: Key) -> ReviewAction {
    match key {
        Key::Esc => state.mode = Mode::Browse,
        Key::Char('a') | Key::Enter => state.open_new(NoteKind::Change),
        Key::Char(c) => return on_common_key(state, c),
        _ => {}
    }
    ReviewAction::None
}

fn on_browse_key(state: &mut ReviewState, key: Key) -> ReviewAction {
    match key {
        Key::Tab | Key::BackTab => state.toggle_focus(),
        Key::Char('v' | ' ') => state.start_selection(),
        Key::Char('n') => state.jump(Motion::Down(1)),
        Key::Char('p') => state.jump(Motion::Up(1)),
        Key::Char('e') => state.open_existing(),
        Key::Enter if state.focus == Focus::Notes => state.open_existing(),
        Key::Char('x') | Key::Delete => state.remove_note(),
        Key::Char('a') | Key::Enter => state.open_new(NoteKind::Change),
        Key::Char(c) => return on_common_key(state, c),
        _ => {}
    }
    ReviewAction::None
}

fn on_common_key(state: &mut ReviewState, c: char) -> ReviewAction {
    match c {
        'c' => state.open_new(NoteKind::Change),
        'q' => state.open_new(NoteKind::Question),
        'd' => state.open_new(NoteKind::Delete),
        'f' | 'F' => state.prompt = Some(Prompt::Finish),
        'Q' => state.prompt = Some(Prompt::Quit),
        '?' => state.prompt = Some(Prompt::Help),
        'A' => return state.approve(),
        'S' => return state.finish(ReviewDecision::Annotated),
        'D' => return state.finish(ReviewDecision::Dismissed),
        _ => {}
    }
    ReviewAction::None
}

#[cfg(test)]
mod tests;
