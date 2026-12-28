use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellError {
    Backtick,
    Comment,
    Unclosed(char),
}

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShellError::Backtick => f.write_str(
                "the command has a backtick, which ends the Check field of a ticket; use $(...)",
            ),
            ShellError::Comment => f.write_str(
                "the command has a comment (#), which turns off the checks that horch joins after it",
            ),
            ShellError::Unclosed(open) => write!(f, "the command does not close its {open}"),
        }
    }
}

impl std::error::Error for ShellError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    pub programs: Vec<String>,
    pub needs_group: bool,
}

pub fn read(text: &str) -> Result<Script, ShellError> {
    let mut reader = Reader {
        chars: text.chars().collect(),
        at: 0,
    };
    let tokens = reader.tokens(false)?;
    let mut programs = Vec::new();
    collect_programs(&tokens, &mut programs);
    let needs_group = tokens
        .iter()
        .any(|t| matches!(t, Token::Operator(op) if matches!(op.as_str(), ";" | "||" | "&")));
    Ok(Script {
        programs,
        needs_group,
    })
}

enum Token {
    Word {
        text: String,
        nested: Vec<Vec<Token>>,
    },
    Operator(String),
    Redirect,
}

struct Reader {
    chars: Vec<char>,
    at: usize,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        Some(c)
    }

    fn takes(&mut self, wanted: char) -> bool {
        let found = self.peek() == Some(wanted);
        self.at += usize::from(found);
        found
    }

    fn tokens(&mut self, is_nested: bool) -> Result<Vec<Token>, ShellError> {
        let mut tokens = Vec::new();
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            match c {
                ')' if is_nested && depth == 0 => {
                    self.at += 1;
                    return Ok(tokens);
                }
                '(' | ')' => {
                    self.at += 1;
                    depth = if c == '(' {
                        depth + 1
                    } else {
                        depth.saturating_sub(1)
                    };
                    tokens.push(Token::Operator(c.to_string()));
                }
                '\n' | ';' | '&' | '|' => tokens.push(self.operator(c)),
                '<' | '>' => tokens.push(self.redirect()),
                c if c.is_whitespace() => self.at += 1,
                '#' => return Err(ShellError::Comment),
                _ => tokens.push(self.word()?),
            }
        }
        if is_nested || depth > 0 {
            return Err(ShellError::Unclosed('('));
        }
        Ok(tokens)
    }

    fn operator(&mut self, c: char) -> Token {
        self.at += 1;
        let is_double = matches!(c, '&' | '|') && self.takes(c);
        Token::Operator(match (c, is_double) {
            ('\n', _) => ";".to_string(),
            (_, true) => format!("{c}{c}"),
            (_, false) => c.to_string(),
        })
    }

    fn redirect(&mut self) -> Token {
        while matches!(self.peek(), Some('<' | '>' | '&')) {
            self.at += 1;
        }
        Token::Redirect
    }

    fn word(&mut self) -> Result<Token, ShellError> {
        let mut text = String::new();
        let mut nested = Vec::new();
        while let Some(c) = self.peek() {
            if c.is_whitespace() || "()<>;&|".contains(c) {
                break;
            }
            self.at += 1;
            match c {
                '\'' => self.single_quoted(&mut text)?,
                '"' => self.double_quoted(&mut text, &mut nested)?,
                _ => self.plain(c, &mut text, &mut nested)?,
            }
        }
        Ok(Token::Word { text, nested })
    }

    fn single_quoted(&mut self, text: &mut String) -> Result<(), ShellError> {
        loop {
            match self.next().ok_or(ShellError::Unclosed('\''))? {
                '\'' => return Ok(()),
                '`' => return Err(ShellError::Backtick),
                c => text.push(c),
            }
        }
    }

    fn double_quoted(
        &mut self,
        text: &mut String,
        nested: &mut Vec<Vec<Token>>,
    ) -> Result<(), ShellError> {
        loop {
            match self.next().ok_or(ShellError::Unclosed('"'))? {
                '"' => return Ok(()),
                c => self.plain(c, text, nested)?,
            }
        }
    }

    fn plain(
        &mut self,
        c: char,
        text: &mut String,
        nested: &mut Vec<Vec<Token>>,
    ) -> Result<(), ShellError> {
        match c {
            '`' => return Err(ShellError::Backtick),
            '\\' => text.extend(self.next()),
            '$' if self.takes('(') => {
                nested.push(self.tokens(true)?);
                text.push_str("$()");
            }
            c => text.push(c),
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Command,
    Wrapped,
    Arguments,
    LoopWords,
}

const LEADING: [&str; 9] = [
    "if", "then", "else", "elif", "while", "until", "do", "!", "{",
];
const CLOSING: [&str; 3] = ["fi", "done", "}"];
const WRAPPERS: [&str; 5] = ["command", "env", "exec", "nohup", "xargs"];

fn collect_programs(tokens: &[Token], programs: &mut Vec<String>) {
    let mut position = Position::Command;
    let mut is_target = false;
    for token in tokens {
        match token {
            Token::Redirect => is_target = true,
            Token::Operator(op) if op == ")" => position = Position::Arguments,
            Token::Operator(_) => position = Position::Command,
            Token::Word { text, nested } => {
                nested
                    .iter()
                    .for_each(|inner| collect_programs(inner, programs));
                if !std::mem::take(&mut is_target) {
                    position = after_word(position, text, programs);
                }
            }
        }
    }
}

fn after_word(position: Position, word: &str, programs: &mut Vec<String>) -> Position {
    match position {
        Position::LoopWords => Position::LoopWords,
        Position::Arguments if matches!(word, "-exec" | "-execdir") => Position::Command,
        Position::Arguments => Position::Arguments,
        Position::Wrapped if word.starts_with('-') || word.parse::<u32>().is_ok() => {
            Position::Wrapped
        }
        _ if is_assignment(word) || LEADING.contains(&word) => position,
        _ if word == "for" => Position::LoopWords,
        _ if CLOSING.contains(&word) => Position::Arguments,
        _ => {
            programs.push(word.to_string());
            if WRAPPERS.contains(&word) {
                Position::Wrapped
            } else {
                Position::Arguments
            }
        }
    }
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn programs(text: &str) -> Vec<String> {
        read(text).unwrap().programs
    }

    #[test]
    fn each_part_of_a_joined_command_gives_its_program() {
        let text = "test -s a.md && grep -q x a.md || cargo test | tail -n 1; rm b";
        assert_eq!(programs(text), ["test", "grep", "cargo", "tail", "rm"]);
    }

    #[test]
    fn quotes_hide_operators_and_a_substitution_gives_its_program() {
        assert_eq!(programs("grep -q 'a && b | c' x"), ["grep"]);
        assert_eq!(
            programs("test \"$(grep -c ')' x)\" = \"$(wc -l <y)\""),
            ["test", "grep", "wc"]
        );
    }

    #[test]
    fn an_assignment_a_keyword_and_a_redirect_target_are_no_program() {
        let text = "f=a.md; if ! grep -q x $f; then w='no'; else for i in 1 2; do echo $i >out 2>&1; done; fi";
        assert_eq!(programs(text), ["grep", "echo"]);
        assert_eq!(programs("X=1 cargo test"), ["cargo"]);
        assert_eq!(programs("(cd x && ls) >log"), ["cd", "ls"]);
    }

    #[test]
    fn a_program_that_starts_another_program_gives_both() {
        assert_eq!(
            programs("find . -name x | xargs -n 1 rm"),
            ["find", "xargs", "rm"]
        );
        assert_eq!(programs("env A=1 cargo test"), ["env", "cargo"]);
        assert_eq!(programs("find . -exec magick {} +"), ["find", "magick"]);
    }

    #[test]
    fn only_a_top_level_list_needs_a_group() {
        for text in ["a; b", "a || b", "if a; then b; fi", "a\nb"] {
            assert!(read(text).unwrap().needs_group, "{text}");
        }
        for text in ["a && b", "a | b", "a ';' b", "a \"$(b; c || d)\""] {
            assert!(!read(text).unwrap().needs_group, "{text}");
        }
    }

    #[test]
    fn a_backtick_and_an_open_quote_are_refused() {
        for text in ["echo `date`", "echo \"`date`\"", "grep '`' x"] {
            assert_eq!(read(text), Err(ShellError::Backtick), "{text}");
        }
        for (text, open) in [("a 'b", '\''), ("a \"b", '"'), ("a $(b", '('), ("(a", '(')] {
            assert_eq!(read(text), Err(ShellError::Unclosed(open)), "{text}");
        }
    }
}
