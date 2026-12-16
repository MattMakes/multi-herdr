use crate::review::keys::Key;
use crate::review::notes::{note_body, LineRange, NoteKind, ReviewNote};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub editing: Option<usize>,
    pub kind: NoteKind,
    pub range: LineRange,
    pub quote: String,
    chars: Vec<char>,
    caret: usize,
}

impl Draft {
    pub fn new(kind: NoteKind, range: LineRange, quote: String) -> Draft {
        Draft {
            editing: None,
            kind,
            range,
            quote,
            chars: Vec::new(),
            caret: 0,
        }
    }

    pub fn of(index: usize, note: &ReviewNote) -> Draft {
        let chars: Vec<char> = note.text.chars().collect();
        Draft {
            editing: Some(index),
            kind: note.kind,
            range: note.range,
            quote: note.quote.clone(),
            caret: chars.len(),
            chars,
        }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn text_with_caret(&self, mark: char) -> String {
        let (before, after) = self.chars.split_at(self.caret);
        before.iter().chain([&mark]).chain(after).collect()
    }

    pub fn note(&self) -> Option<ReviewNote> {
        let text = note_body(&self.text());
        (!text.is_empty()).then(|| ReviewNote {
            kind: self.kind,
            range: self.range,
            quote: self.quote.clone(),
            text,
            step: None,
        })
    }

    pub fn insert_text(&mut self, text: &str) {
        for c in text.replace("\r\n", "\n").chars() {
            self.insert(c);
        }
    }

    pub fn insert(&mut self, c: char) {
        let c = match c {
            '\r' | '\n' => '\n',
            '\t' => ' ',
            c if c.is_control() => return,
            c => c,
        };
        self.chars.insert(self.caret, c);
        self.caret += 1;
    }

    pub fn edit(&mut self, key: Key) {
        match key {
            Key::Char(c) => self.insert(c),
            Key::Left => self.caret = self.caret.saturating_sub(1),
            Key::Right => self.caret = (self.caret + 1).min(self.chars.len()),
            Key::Home => self.caret = 0,
            Key::End => self.caret = self.chars.len(),
            Key::Backspace if self.caret > 0 => {
                self.caret -= 1;
                self.chars.remove(self.caret);
            }
            Key::Delete if self.caret < self.chars.len() => {
                self.chars.remove(self.caret);
            }
            _ => {}
        }
    }
}
