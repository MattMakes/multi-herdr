use std::io::{Stdout, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{
    DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers,
};
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
use horch_core::review::keys::{Key, KeyInput};
use horch_core::review::session::ReviewState;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use ratatui::Terminal;

use super::console::{Console, Input};
use super::view::{draw_buf, fit, Header};

const POLL: Duration = Duration::from_millis(200);

static SHUTDOWN: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn on_signal(_: libc::c_int) {
    SHUTDOWN.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    #[cfg(unix)]
    // SAFETY: `on_signal` is an `extern "C"` fn that only stores to an atomic,
    // which is async-signal-safe; `signal` registers it for valid signal numbers.
    unsafe {
        let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGINT, handler);
        libc::signal(libc::SIGHUP, handler);
    }
}

fn leave(out: &mut impl Write) {
    let _ = crossterm::execute!(out, DisableBracketedPaste);
    let _ = crossterm::execute!(out, crossterm::cursor::Show, LeaveAlternateScreen);
}

fn restore() {
    leave(&mut std::io::stdout());
    let _ = crossterm::terminal::disable_raw_mode();
}

struct OnDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

fn restore_before_panic_message() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        previous(info);
    }));
}

pub struct LiveConsole {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    _restore: OnDrop<fn()>,
}

impl LiveConsole {
    pub fn open() -> Result<LiveConsole> {
        install_signal_handlers();
        restore_before_panic_message();
        crossterm::terminal::enable_raw_mode()?;
        let restore = OnDrop(restore as fn());
        let mut out = std::io::stdout();
        crossterm::execute!(out, EnterAlternateScreen, crossterm::cursor::Hide)?;
        let _ = crossterm::execute!(out, EnableBracketedPaste);
        Ok(LiveConsole {
            terminal: Terminal::new(CrosstermBackend::new(out))?,
            _restore: restore,
        })
    }
}

impl Console for LiveConsole {
    fn draw(&mut self, header: &Header, state: &mut ReviewState) -> Result<()> {
        self.terminal.draw(|frame| {
            let area: Rect = frame.area();
            fit(state, area);
            draw_buf(header, state, area, frame.buffer_mut());
        })?;
        Ok(())
    }

    fn next(&mut self) -> Result<Input> {
        loop {
            if SHUTDOWN.load(Ordering::SeqCst) {
                return Ok(Input::Gone);
            }
            if !crossterm::event::poll(POLL)? {
                continue;
            }
            if let Some(input) = input_of(crossterm::event::read()?) {
                return Ok(input);
            }
        }
    }
}

fn input_of(event: Event) -> Option<Input> {
    match event {
        Event::Key(key) if key.kind != KeyEventKind::Release => key_of(key).map(Input::Key),
        Event::Paste(text) => Some(Input::Paste(text)),
        Event::Resize(..) => Some(Input::Redraw),
        _ => None,
    }
}

fn key_of(event: KeyEvent) -> Option<KeyInput> {
    let key = match event.code {
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        _ => return None,
    };
    Some(KeyInput {
        key,
        ctrl: event.modifiers.contains(KeyModifiers::CONTROL),
        alt: event.modifiers.contains(KeyModifiers::ALT),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(code: KeyCode, modifiers: KeyModifiers, kind: KeyEventKind) -> Event {
        Event::Key(KeyEvent::new_with_kind(code, modifiers, kind))
    }

    #[test]
    fn story_30_terminal_events_become_key_inputs() {
        let press = |code, modifiers| input_of(event(code, modifiers, KeyEventKind::Press));
        assert_eq!(
            press(KeyCode::Char('G'), KeyModifiers::SHIFT),
            Some(Input::Key(KeyInput::plain(Key::Char('G'))))
        );
        assert_eq!(
            press(KeyCode::Char('c'), KeyModifiers::CONTROL),
            Some(Input::Key(KeyInput::ctrl('c')))
        );
        assert_eq!(
            press(KeyCode::BackTab, KeyModifiers::SHIFT),
            Some(Input::Key(KeyInput::plain(Key::BackTab)))
        );
        assert_eq!(press(KeyCode::F(1), KeyModifiers::NONE), None);
    }

    #[test]
    fn story_30_a_key_release_is_not_a_key_press() {
        let of = |kind| input_of(event(KeyCode::Enter, KeyModifiers::NONE, kind));
        assert_eq!(of(KeyEventKind::Release), None);
        assert!(of(KeyEventKind::Repeat).is_some());
    }

    #[test]
    fn story_30_a_paste_and_a_resize_are_inputs() {
        assert_eq!(
            input_of(Event::Paste("a".into())),
            Some(Input::Paste("a".into()))
        );
        assert_eq!(input_of(Event::Resize(1, 1)), Some(Input::Redraw));
    }

    #[test]
    fn story_26_the_restore_guard_runs_on_a_panic() {
        let restored = AtomicBool::new(false);
        let result = std::panic::catch_unwind(|| {
            let _guard = OnDrop(|| restored.store(true, Ordering::SeqCst));
            panic!("a panic in the review loop");
        });
        assert!(result.is_err());
        assert!(restored.load(Ordering::SeqCst));
    }

    #[test]
    fn story_26_restore_shows_the_cursor_and_leaves_the_alternate_screen() {
        let mut out = Vec::new();
        leave(&mut out);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("\u{1b}[?25h"), "{text:?}");
        assert!(text.contains("\u{1b}[?1049l"), "{text:?}");
    }
}
