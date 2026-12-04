#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Backspace,
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyInput {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
}

impl KeyInput {
    pub fn plain(key: Key) -> KeyInput {
        KeyInput {
            key,
            ctrl: false,
            alt: false,
        }
    }

    pub fn ctrl(c: char) -> KeyInput {
        KeyInput {
            key: Key::Char(c),
            ctrl: true,
            alt: false,
        }
    }

    pub fn unmodified(&self) -> Option<Key> {
        (!self.ctrl && !self.alt).then_some(self.key)
    }

    pub fn is_ctrl(&self, c: char) -> bool {
        self.ctrl && !self.alt && self.key == Key::Char(c)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptStep {
    Key(KeyInput),
    Paste(String),
    Type(String),
}

const NAMED: [(&str, Key); 15] = [
    ("enter", Key::Enter),
    ("esc", Key::Esc),
    ("tab", Key::Tab),
    ("backtab", Key::BackTab),
    ("up", Key::Up),
    ("down", Key::Down),
    ("left", Key::Left),
    ("right", Key::Right),
    ("pgup", Key::PageUp),
    ("pgdn", Key::PageDown),
    ("home", Key::Home),
    ("end", Key::End),
    ("backspace", Key::Backspace),
    ("delete", Key::Delete),
    ("space", Key::Char(' ')),
];

pub fn parse_script_line(line: &str) -> Option<ScriptStep> {
    if let Some(text) = line.strip_prefix("type ") {
        return Some(ScriptStep::Type(text.to_string()));
    }
    if let Some(text) = line.strip_prefix("paste ") {
        return Some(ScriptStep::Paste(text.replace("\\n", "\n")));
    }
    parse_key(line).map(ScriptStep::Key)
}

fn parse_key(name: &str) -> Option<KeyInput> {
    if let Some(rest) = name.strip_prefix("ctrl-") {
        return single_char(rest).map(KeyInput::ctrl);
    }
    if let Some(rest) = name.strip_prefix("alt-") {
        return plain_key(rest).map(|key| KeyInput {
            key,
            ctrl: false,
            alt: true,
        });
    }
    plain_key(name).map(KeyInput::plain)
}

fn plain_key(name: &str) -> Option<Key> {
    NAMED
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, key)| *key)
        .or_else(|| single_char(name).map(Key::Char))
}

fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let first = chars.next()?;
    chars.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn story_30_script_lines_name_keys() {
        let key = |line: &str| match parse_script_line(line) {
            Some(ScriptStep::Key(key)) => key,
            other => panic!("{line}: {other:?}"),
        };
        assert_eq!(key("j"), KeyInput::plain(Key::Char('j')));
        assert_eq!(key("space"), KeyInput::plain(Key::Char(' ')));
        assert_eq!(key("pgdn"), KeyInput::plain(Key::PageDown));
        assert_eq!(key("ctrl-c"), KeyInput::ctrl('c'));
        assert!(key("alt-enter").alt);
    }

    #[test]
    fn story_30_script_lines_carry_text() {
        assert_eq!(
            parse_script_line("type a b "),
            Some(ScriptStep::Type("a b ".into()))
        );
        assert_eq!(
            parse_script_line("paste a\\nb"),
            Some(ScriptStep::Paste("a\nb".into()))
        );
    }

    #[test]
    fn story_30_an_unknown_script_line_is_refused() {
        for line in ["", "nope", "ctrl-", "ctrl-xx"] {
            assert_eq!(parse_script_line(line), None, "{line:?}");
        }
    }

    #[test]
    fn story_9_a_modified_key_is_not_a_command() {
        assert_eq!(KeyInput::ctrl('d').unmodified(), None);
        assert!(KeyInput::ctrl('d').is_ctrl('d'));
        assert_eq!(KeyInput::plain(Key::Enter).unmodified(), Some(Key::Enter));
    }
}
