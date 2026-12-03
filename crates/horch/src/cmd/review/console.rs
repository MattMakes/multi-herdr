use std::collections::VecDeque;
use std::io::BufRead;

use anyhow::{bail, Context, Result};
use horch_core::review::keys::{parse_script_line, Key, KeyInput, ScriptStep};
use horch_core::review::session::{on_key, on_paste, ReviewAction, ReviewState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::view::{draw_buf, fit, Header};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Key(KeyInput),
    Paste(String),
    Redraw,
    Gone,
}

pub trait Console {
    fn draw(&mut self, header: &Header, state: &mut ReviewState) -> Result<()>;
    fn next(&mut self) -> Result<Input>;
}

pub fn run_loop(
    console: &mut dyn Console,
    header: &Header,
    state: &mut ReviewState,
) -> Result<ReviewAction> {
    loop {
        console.draw(header, state)?;
        let action = match console.next()? {
            Input::Key(key) => on_key(state, key),
            Input::Paste(text) => {
                on_paste(state, &text);
                ReviewAction::None
            }
            Input::Redraw => ReviewAction::None,
            Input::Gone => ReviewAction::Abort,
        };
        if action != ReviewAction::None {
            return Ok(action);
        }
    }
}

const SCRIPT_AREA: Rect = Rect::new(0, 0, 120, 40);

pub struct ScriptConsole<R> {
    lines: std::io::Lines<R>,
    queue: VecDeque<Input>,
}

impl<R: BufRead> ScriptConsole<R> {
    pub fn new(reader: R) -> ScriptConsole<R> {
        ScriptConsole {
            lines: reader.lines(),
            queue: VecDeque::new(),
        }
    }

    fn read_step(&mut self) -> Result<()> {
        let Some(line) = self.lines.next() else {
            self.queue.push_back(Input::Gone);
            return Ok(());
        };
        let line = line.context("reading the key script")?;
        match parse_script_line(&line) {
            Some(ScriptStep::Key(key)) => self.queue.push_back(Input::Key(key)),
            Some(ScriptStep::Paste(text)) => self.queue.push_back(Input::Paste(text)),
            Some(ScriptStep::Type(text)) => self.queue.extend(
                text.chars()
                    .map(|c| Input::Key(KeyInput::plain(Key::Char(c)))),
            ),
            None => bail!("the key script has an unknown line: {line:?}"),
        }
        Ok(())
    }
}

impl<R: BufRead> Console for ScriptConsole<R> {
    fn draw(&mut self, header: &Header, state: &mut ReviewState) -> Result<()> {
        fit(state, SCRIPT_AREA);
        let mut buf = Buffer::empty(SCRIPT_AREA);
        draw_buf(header, state, SCRIPT_AREA, &mut buf);
        Ok(())
    }

    fn next(&mut self) -> Result<Input> {
        loop {
            if let Some(input) = self.queue.pop_front() {
                return Ok(input);
            }
            self.read_step()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horch_core::review::{ReviewDecision, ReviewTarget};

    fn play(script: &str) -> (Result<ReviewAction>, ReviewState) {
        let header = Header {
            path: "a.md".into(),
            slug: "a".into(),
            target: ReviewTarget::Spec,
            round: 1,
        };
        let mut state = ReviewState::new("one\ntwo\n");
        let mut console = ScriptConsole::new(script.as_bytes());
        let action = run_loop(&mut console, &header, &mut state);
        (action, state)
    }

    #[test]
    fn story_30_a_script_drives_the_session() {
        let (action, state) = play("j\nc\ntype fix\npaste \\nnow\nenter\nS\n");
        assert_eq!(
            action.unwrap(),
            ReviewAction::Finish(ReviewDecision::Annotated)
        );
        assert_eq!(state.notes[0].text, "fix\nnow");
        assert_eq!(state.notes[0].range.to_string(), "L2-L2");
    }

    #[test]
    fn story_26_lost_input_aborts() {
        let (action, _) = play("c\ntype draft\n");
        assert_eq!(action.unwrap(), ReviewAction::Abort);
    }

    #[test]
    fn story_30_an_unknown_script_line_is_an_error() {
        let (action, _) = play("j\nnope\n");
        assert!(action.unwrap_err().to_string().contains("\"nope\""));
    }
}
