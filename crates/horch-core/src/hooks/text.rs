use std::path::Path;

use crate::workspace::paneshell::PaneShell;

pub(super) const LONGEST_TEXT: usize = 2000;

pub(super) fn line(hook: &str, said: &str) -> String {
    format!("hook {}: {}", clean(hook), clean(said))
}

pub(super) fn quoted(path: &Path) -> String {
    PaneShell::Posix.quote(&path.to_string_lossy())
}

fn clean(text: &str) -> String {
    text.trim_end()
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(LONGEST_TEXT)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_the_hook_and_no_control_character() {
        assert_eq!(
            line("a\u{1b}[2J", "bad \u{1b}[31mred\u{7}\r\nnext\u{9b}\n"),
            "hook a[2J: bad [31mred\nnext"
        );
    }

    #[test]
    fn a_line_holds_at_most_2000_characters_of_text() {
        let said = line("h", &"é".repeat(5000));
        assert_eq!(said.chars().count(), "hook h: ".len() + 2000);
    }
}
