use std::io::{self, Write};
use std::path::Path;

use horch_core::clock;
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::taskledger::session_liveness::{Reason, State};
use horch_core::taskledger::sessions::{ConversationState, SessionSummary};
use horch_core::taskledger::triage::human_bytes;

pub const MAX_WIDTH: usize = 80;
pub const STATIC_LIMIT: usize = 5;

const COMMANDS: &str = "Commands: horch fleet --resume [id]  |  horch fleet --all";

pub struct StartHeader<'a> {
    pub version: &'a str,
    pub flavor_label: &'a str,
    pub verify_label: &'a str,
    pub auto_merge_label: &'a str,
    pub project_display: &'a str,
}

pub struct WarningItem {
    pub message: String,
    pub fix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerChoice {
    Session(usize),
    StartNew,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterruptedAction {
    Resume,
    TakeOver,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Enter,
    Quit,
    Yes,
    No,
    Other,
}

pub fn format_static_start(
    header: &StartHeader<'_>,
    sessions: &[SessionSummary],
    now: DateTime<Utc>,
    warnings: &[WarningItem],
) -> String {
    let shown = sessions.len().min(STATIC_LIMIT);
    let heading = if shown == 0 {
        "Recent orchestrator sessions: none".to_string()
    } else {
        format!(
            "Recent orchestrator sessions (last {shown} of {}, tasks: done/active/open):",
            sessions.len()
        )
    };
    let mut lines = vec![
        format_header(header),
        String::new(),
        shorten(&heading, MAX_WIDTH),
    ];
    for session in &sessions[..shown] {
        lines.extend(format_session_row(session, now, false, false, None));
    }
    lines.extend([String::new(), COMMANDS.to_string()]);
    if !warnings.is_empty() {
        lines.extend([String::new(), format_warnings(warnings)]);
    }
    lines.join("\n")
}

pub fn format_header(header: &StartHeader<'_>) -> String {
    let settings = format!(
        "horch {}  |  {}  |  verify: {}  |  auto-merge: {}",
        header.version, header.flavor_label, header.verify_label, header.auto_merge_label
    );
    let project = format!("Project: {}", plain_text(header.project_display));
    format!(
        "{}\n{}",
        wrap(&plain_text(&settings), "  ").join("\n"),
        wrap(&project, "  ").join("\n")
    )
}

pub(super) fn format_message(message: &str) -> String {
    wrap(&plain_text(message), "  ").join("\n")
}

pub(super) fn format_copyable(label: &str, value: &str) -> String {
    let value = plain_text(value);
    let inline = format!("{label} {value}");
    if columns(&inline) <= MAX_WIDTH {
        return inline;
    }
    format!("{}\n{value}", format_message(label))
}

pub fn format_session_row(
    session: &SessionSummary,
    now: DateTime<Utc>,
    show_dir: bool,
    show_action_hint: bool,
    selected: Option<bool>,
) -> Vec<String> {
    let mut lines = session_headline(session, now, selected == Some(true));
    let extra_runs = &session.runs[session.runs.len().min(1)..];
    if !extra_runs.is_empty() {
        lines.push(extra_runs_line(extra_runs));
    }
    if show_dir {
        lines.extend(directory_lines(&session.project_root));
    }
    lines.extend(session_id_lines(session, show_action_hint));
    lines
}

pub fn format_warnings(warnings: &[WarningItem]) -> String {
    if warnings.is_empty() {
        return String::new();
    }
    let mut lines = vec!["Warnings:".to_string()];
    for warning in warnings {
        lines.extend(wrap(
            &format!("  ! {}", plain_text(&warning.message)),
            "    ",
        ));
        if let Some(fix) = &warning.fix {
            lines.extend(wrap(&format!("    Fix: {}", plain_text(fix)), "         "));
        }
    }
    lines.join("\n")
}

pub fn format_conversation_size(conversation: &ConversationState) -> String {
    match conversation {
        ConversationState::Available {
            tokens: Some(tokens),
            window: Some(window),
            ..
        } if *window > 0 => {
            let percent =
                (u128::from(*tokens) * 100 + u128::from(*window / 2)) / u128::from(*window);
            format!("{}k/{}k ({percent}%)", tokens / 1_000, window / 1_000)
        }
        ConversationState::Available {
            tokens: Some(tokens),
            ..
        } if *tokens < 1_000 => {
            format!("{tokens} tokens")
        }
        ConversationState::Available {
            tokens: Some(tokens),
            ..
        } => {
            format!("{}k tokens", tokens / 1_000)
        }
        ConversationState::Available { bytes, .. } => human_bytes(*bytes).replace(".0 ", " "),
        ConversationState::Missing(_) => "missing transcript".into(),
        ConversationState::Unreadable(_) => "unreadable".into(),
        ConversationState::NoId | ConversationState::UnsupportedHarness(_) => "-".into(),
    }
}

pub fn run_picker_with(
    sessions: &[SessionSummary],
    new_label: &str,
    show_dir: bool,
    now: DateTime<Utc>,
    read_key: &mut dyn FnMut() -> io::Result<Key>,
    out: &mut dyn Write,
) -> anyhow::Result<PickerChoice> {
    let mut rows = sessions
        .iter()
        .map(|session| picker_row(session, now, show_dir))
        .collect::<Vec<_>>();
    rows.push(wrap(&format!("  + {}", plain_text(new_label)), "    "));
    let heading = if show_dir {
        "All orchestrator sessions on this computer"
    } else {
        "Select an orchestrator session"
    };
    let mut start = 0;
    let (height, width) = tty_size();
    let row_budget = height.saturating_sub(6);
    let frame = |selected| {
        let visible = visible_rows(&rows, &mut start, selected, row_budget);
        format!(
            "{heading}\nn to start new  |  Up/Down, Enter  |  q to quit\n\n{}\n\nTasks column: done/active/open.",
            render_choices(visible, selected - start, 0)
        )
    };
    Ok(
        match pick_index(sessions.len(), true, width, frame, read_key, out)? {
            Some(index) if index == sessions.len() => PickerChoice::StartNew,
            Some(index) => PickerChoice::Session(index),
            None => PickerChoice::Quit,
        },
    )
}

pub fn pick_interrupted_action_with(
    session: &SessionSummary,
    requeued_labels: &[String],
    read_key: &mut dyn FnMut() -> io::Result<Key>,
    out: &mut dyn Write,
) -> anyhow::Result<InterruptedAction> {
    writeln!(
        out,
        "{}",
        interrupted_details(session, requeued_labels).join("\n")
    )?;
    let takeover = vec!["    Take over with a fresh orchestrator".to_string()];
    let choices = if session.can_resume {
        vec![vec!["    Resume conversation (default)".into()], takeover]
    } else {
        vec![takeover]
    };
    let frame = |selected| render_choices(&choices, selected, 2);
    let (_, width) = tty_size();
    Ok(
        match pick_index(choices.len() - 1, false, width, frame, read_key, out)? {
            Some(0) if session.can_resume => InterruptedAction::Resume,
            Some(_) => InterruptedAction::TakeOver,
            None => InterruptedAction::Quit,
        },
    )
}

pub fn confirm_stop_pid_with(
    pid: u32,
    read_key: &mut dyn FnMut() -> io::Result<Key>,
    out: &mut dyn Write,
) -> anyhow::Result<bool> {
    writeln!(out, "Stop PID {pid}? [y/N]")?;
    out.flush()?;
    loop {
        match read_key()? {
            Key::Yes => return Ok(true),
            Key::No | Key::Quit | Key::Enter => return Ok(false),
            _ => {}
        }
    }
}

pub fn parse_key_bytes(bytes: &[u8]) -> Key {
    match bytes {
        b"\x1b[A" | b"\x1bOA" => Key::Up,
        b"\x1b[B" | b"\x1bOB" => Key::Down,
        b"\r" | b"\n" => Key::Enter,
        b"q" | b"Q" | b"\x03" | b"\x1b" => Key::Quit,
        b"y" | b"Y" => Key::Yes,
        b"n" | b"N" => Key::No,
        _ => Key::Other,
    }
}

#[cfg(unix)]
pub fn read_tty_key() -> io::Result<Key> {
    unix_tty::read_key()
}

#[cfg(not(unix))]
pub fn read_tty_key() -> io::Result<Key> {
    let mut input = String::new();
    if io::stdin().read_line(&mut input)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(match input.trim() {
        "u" | "U" => Key::Up,
        "d" | "D" => Key::Down,
        "" | "enter" => Key::Enter,
        text => parse_key_bytes(text.as_bytes()),
    })
}

fn session_headline(session: &SessionSummary, now: DateTime<Utc>, selected: bool) -> Vec<String> {
    let run = plain_text(session.runs.first().map_or("no run yet", String::as_str));
    let prefix = if selected { "> " } else { "  " };
    let fields = session_fields(session, now);
    let mut lines = if columns(&run) > 20 {
        let first = format!("{prefix}{}", shorten(&run, MAX_WIDTH - prefix.len()));
        let mut lines = vec![first];
        lines.extend(wrap(&format!("    {fields}"), "    "));
        lines
    } else {
        let padded = 20 - columns(&run);
        wrap(&format!("{prefix}{run}{:padded$}  {fields}", ""), "    ")
    };
    if let State::Unknown { reason } = session.state {
        lines.push(format!("    Reason: {}", reason_label(reason)));
    }
    lines
}

fn session_fields(session: &SessionSummary, now: DateTime<Utc>) -> String {
    let state = state_label(&session.state);
    let age = activity_age(&session.last_activity_at, now);
    let tasks = &session.tasks;
    let counts = format!("{}/{}/{}", tasks.done, tasks.active, tasks.open);
    let size = format_conversation_size(&session.conversation);
    format!("{state:<11}  {age:<7}  {counts:<8} {size}")
}

fn extra_runs_line(runs: &[String]) -> String {
    let plural = if runs.len() == 1 { "run" } else { "runs" };
    let names = plain_text(&runs.join(", "));
    shorten(&format!("    +{} {plural}: {names}", runs.len()), MAX_WIDTH)
}

fn picker_row(session: &SessionSummary, now: DateTime<Utc>, show_dir: bool) -> Vec<String> {
    let show_hint = !show_dir || matches!(session.state, State::Unknown { .. });
    format_session_row(session, now, show_dir, show_hint, Some(false))
}

fn state_label(state: &State) -> &'static str {
    match state {
        State::Running { .. } => "running",
        State::Interrupted { .. } => "interrupted",
        State::RunningWithoutWindow { .. } => "no window",
        State::Unknown { .. } => "not sure if it runs",
    }
}

fn activity_age(last_activity: &str, now: DateTime<Utc>) -> String {
    let Some(last_activity) = clock::parse(last_activity) else {
        return "-".to_string();
    };
    let age = (now - last_activity).num_minutes();
    match age {
        ..=0 => "<1m ago".into(),
        1..=59 => format!("{age}m ago"),
        60..=1439 => format!("{}h ago", age / 60),
        _ => format!("{}d ago", age / 1440),
    }
}

fn reason_label(reason: Reason) -> &'static str {
    match reason {
        Reason::ProcessGone => "process exited",
        Reason::PidReused => "PID reused",
        Reason::BeforeBoot => "started before last boot",
        Reason::PaneHoldsAnotherSession => "pane holds another session",
        Reason::ProcessUnreadable => "cannot verify process",
        Reason::PanesUnreadable => "cannot read panes",
    }
}

fn directory_lines(path: &str) -> Vec<String> {
    let missing = if Path::new(path).is_dir() {
        ""
    } else {
        " (missing)"
    };
    wrap(
        &format!("    dir: {}{missing}", plain_text(path)),
        "         ",
    )
}

fn session_id(session: &SessionSummary) -> String {
    plain_text(session.session_id.as_deref().unwrap_or("(id not recorded)"))
}

fn session_id_lines(session: &SessionSummary, show_action_hint: bool) -> Vec<String> {
    let id = session_id(session);
    let line = format!("    id: {id}");
    if !show_action_hint {
        return wrap(&line, "        ");
    }
    let padding = 36usize.saturating_sub(columns(&id));
    let hint = action_hint(session);
    let with_hint = format!("{line}{:padding$}   -> {hint}", "");
    if columns(&with_hint) <= MAX_WIDTH {
        return vec![with_hint];
    }
    let mut lines = wrap(&line, "        ");
    lines.push(format!("        -> {hint}"));
    lines
}

fn action_hint(session: &SessionSummary) -> &'static str {
    match (&session.state, session.can_resume) {
        (State::Running { .. }, _) => "Focus open pane",
        (State::RunningWithoutWindow { .. }, true) => "Stop PID, then Resume",
        (State::RunningWithoutWindow { .. }, false) => "Stop PID, then Take over",
        (State::Interrupted { .. }, true) => "Resume / Take over",
        (State::Interrupted { .. }, false) => "Take over only",
        (State::Unknown { .. }, _) => "Ask before continuing",
    }
}

fn interrupted_details(session: &SessionSummary, requeued_labels: &[String]) -> Vec<String> {
    let size = format_conversation_size(&session.conversation);
    let mut lines = wrap(&format!("Session {} ({size}):", session_id(session)), "  ");
    let runs = if session.runs.is_empty() {
        "no run yet".into()
    } else {
        session.runs.join(", ")
    };
    lines.extend(wrap(&format!("  Runs: {}", plain_text(&runs)), "    "));
    if !requeued_labels.is_empty() {
        let tasks = plain_text(&requeued_labels.join(", "));
        lines.extend(wrap(
            &format!("  Interrupted tasks to requeue: {tasks}"),
            "    ",
        ));
    }
    if !session.can_resume {
        lines.extend(wrap(
            &format!("  Cannot resume: {}", resume_reason(&session.conversation)),
            "    ",
        ));
    }
    lines.push(String::new());
    lines
}

fn resume_reason(conversation: &ConversationState) -> String {
    match conversation {
        ConversationState::Missing(reason) => {
            format!("missing transcript ({})", plain_text(reason))
        }
        ConversationState::Unreadable(reason) => {
            format!("unreadable transcript ({})", plain_text(reason))
        }
        ConversationState::NoId => "session ID was not recorded".into(),
        ConversationState::UnsupportedHarness(harness) => {
            format!("unsupported harness ({})", plain_text(harness))
        }
        ConversationState::Available { .. } => "conversation is unavailable for resume".into(),
    }
}

fn plain_text(value: &str) -> String {
    value.chars().map(visible_char).collect()
}

fn visible_char(character: char) -> char {
    if character.is_control() {
        ' '
    } else {
        character
    }
}

fn column_width(character: char) -> usize {
    match character {
        '\u{17d8}' => 3,
        character if character.is_ascii() => 1,
        _ => 2,
    }
}

fn columns(value: &str) -> usize {
    value.chars().map(column_width).sum()
}

fn width_boundary(value: &str, width: usize) -> usize {
    let mut remaining = width;
    for (index, character) in value.char_indices() {
        let Some(next) = remaining.checked_sub(column_width(character)) else {
            return index;
        };
        remaining = next;
    }
    value.len()
}

fn shorten(value: &str, width: usize) -> String {
    if columns(value) <= width {
        return value.to_string();
    }
    let suffix = &"..."[..width.min(3)];
    let end = width_boundary(value, width - suffix.len());
    format!("{}{suffix}", &value[..end])
}

fn wrap(value: &str, indent: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = value.to_string();
    while columns(&line) > MAX_WIDTH {
        let boundary = width_boundary(&line, MAX_WIDTH);
        let split = wrap_boundary(&line, boundary);
        if split == line.len() {
            break;
        }
        lines.push(line[..split].trim_end().to_string());
        line = format!("{indent}{}", line[split..].trim_start());
    }
    lines.push(line);
    lines
}

fn wrap_boundary(line: &str, boundary: usize) -> usize {
    let prefix = &line[..boundary];
    let text = prefix.trim_start();
    text.rfind(char::is_whitespace)
        .map(|space| prefix.len() - text.len() + space)
        .or_else(|| {
            line[boundary..]
                .find(char::is_whitespace)
                .map(|space| boundary + space)
        })
        .unwrap_or(line.len())
}

fn render_choices(rows: &[Vec<String>], selected: usize, marker_column: usize) -> String {
    let mut lines = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let marker = if index == selected { "> " } else { "  " };
        let (indent, label) = row[0].split_at(marker_column);
        lines.push(format!("{indent}{marker}{}", &label[2..]));
        lines.extend_from_slice(&row[1..]);
    }
    lines.join("\n")
}

fn visible_rows<'a>(
    rows: &'a [Vec<String>],
    start: &mut usize,
    selected: usize,
    budget: usize,
) -> &'a [Vec<String>] {
    *start = (*start).min(selected);
    let mut used: usize = rows[*start..=selected].iter().map(Vec::len).sum();
    while used > budget && *start < selected {
        used -= rows[*start].len();
        *start += 1;
    }
    let mut end = selected + 1;
    for row in &rows[end..] {
        used = used.saturating_add(row.len());
        if used > budget {
            break;
        }
        end += 1;
    }
    &rows[*start..end]
}

fn pick_index(
    last: usize,
    start_new_on_n: bool,
    width: usize,
    mut frame: impl FnMut(usize) -> String,
    read_key: &mut dyn FnMut() -> io::Result<Key>,
    out: &mut dyn Write,
) -> io::Result<Option<usize>> {
    let mut selected = 0;
    let mut rendered = write_frame(out, &frame(selected), 0, width)?;
    loop {
        let next = match read_key()? {
            Key::Up => selected.saturating_sub(1),
            Key::Down => (selected + 1).min(last),
            Key::Enter => return Ok(Some(selected)),
            Key::No if start_new_on_n => return Ok(Some(last)),
            Key::Quit => return Ok(None),
            _ => continue,
        };
        if next != selected {
            selected = next;
            rendered = write_frame(out, &frame(selected), rendered, width)?;
        }
    }
}

fn write_frame(
    out: &mut dyn Write,
    frame: &str,
    previous_lines: usize,
    width: usize,
) -> io::Result<usize> {
    if previous_lines > 0 {
        write!(out, "\x1b[{previous_lines}F\x1b[J")?;
    }
    let mut drawn = 0;
    for line in frame.lines() {
        writeln!(out, "{}", shorten(line, width))?;
        drawn += 1;
    }
    out.flush()?;
    Ok(drawn)
}

#[cfg(unix)]
fn tty_size() -> (usize, usize) {
    unix_tty::size().unwrap_or((usize::MAX, MAX_WIDTH))
}

#[cfg(not(unix))]
fn tty_size() -> (usize, usize) {
    (usize::MAX, MAX_WIDTH)
}

#[cfg(unix)]
mod unix_tty {
    use super::{io, parse_key_bytes, Key, MAX_WIDTH};
    use std::mem::MaybeUninit;

    pub(super) fn read_key() -> io::Result<Key> {
        let _restore = RawInput::enter()?;
        let first = read_byte()?;
        if first != b'\x1b' {
            return Ok(parse_key_bytes(&[first]));
        }
        if !input_ready()? {
            return Ok(Key::Quit);
        }
        let second = read_byte()?;
        if !matches!(second, b'[' | b'O') || !input_ready()? {
            return Ok(Key::Other);
        }
        Ok(parse_key_bytes(&[first, second, read_byte()?]))
    }

    pub(super) fn size() -> Option<(usize, usize)> {
        let mut size = MaybeUninit::<libc::winsize>::uninit();
        // SAFETY: TIOCGWINSZ writes to a properly aligned winsize buffer.
        let result =
            unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, size.as_mut_ptr()) };
        if result == -1 {
            return None;
        }
        // SAFETY: A successful TIOCGWINSZ initializes the winsize.
        let size = unsafe { size.assume_init() };
        let rows = if size.ws_row == 0 {
            usize::MAX
        } else {
            usize::from(size.ws_row)
        };
        let columns = if size.ws_col == 0 {
            MAX_WIDTH
        } else {
            usize::from(size.ws_col).min(MAX_WIDTH)
        };
        Some((rows, columns))
    }

    struct RawInput(libc::termios);

    impl RawInput {
        fn enter() -> io::Result<Self> {
            let mut original = MaybeUninit::<libc::termios>::uninit();
            // SAFETY: tcgetattr receives a writable termios buffer.
            checked(unsafe { libc::tcgetattr(libc::STDIN_FILENO, original.as_mut_ptr()) })?;
            // SAFETY: A successful tcgetattr initializes the termios.
            let restore = Self(unsafe { original.assume_init() });
            let mut raw = restore.0;
            // SAFETY: raw is an initialized termios and the reference is exclusive.
            unsafe { libc::cfmakeraw(&mut raw) };
            raw.c_cc[libc::VMIN] = 1;
            raw.c_cc[libc::VTIME] = 0;
            set_mode(&raw)?;
            Ok(restore)
        }
    }

    impl Drop for RawInput {
        fn drop(&mut self) {
            let _ = set_mode(&self.0);
        }
    }

    fn set_mode(settings: &libc::termios) -> io::Result<()> {
        loop {
            // SAFETY: settings points to an initialized termios for the duration of the call.
            let result = unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, settings) };
            match checked(result) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                result => return result.map(|_| ()),
            }
        }
    }

    fn input_ready() -> io::Result<bool> {
        const ESCAPE_TIMEOUT_MS: libc::c_int = 100;
        let mut input = libc::pollfd {
            fd: libc::STDIN_FILENO,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: input is a writable array of 1 pollfd.
        let ready = unsafe { libc::poll(&mut input, 1, ESCAPE_TIMEOUT_MS) };
        Ok(checked(ready)? > 0)
    }

    fn read_byte() -> io::Result<u8> {
        let mut byte = 0u8;
        // SAFETY: byte is writable for the requested 1 byte.
        match unsafe { libc::read(libc::STDIN_FILENO, (&mut byte as *mut u8).cast(), 1) } {
            1 => Ok(byte),
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    fn checked(result: libc::c_int) -> io::Result<libc::c_int> {
        if result == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(result)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horch_core::taskledger::sessions::TaskCounts;

    fn now() -> DateTime<Utc> {
        clock::parse("2026-12-31T12:00:00Z").unwrap()
    }

    fn header() -> StartHeader<'static> {
        StartHeader {
            version: "0.7.16",
            flavor_label: "opus (claude)",
            verify_label: "light",
            auto_merge_label: "off",
            project_display: "/repo",
        }
    }

    fn conversation(tokens: Option<u64>, window: Option<u64>, bytes: u64) -> ConversationState {
        ConversationState::Available {
            tokens,
            window,
            bytes,
            transcript: "transcript.jsonl".into(),
        }
    }

    fn session(run: &str) -> SessionSummary {
        SessionSummary {
            worker_id: "worker".into(),
            project_root: "/repo".into(),
            harness: Some("claude".into()),
            model: Some("opus".into()),
            workspace_id: None,
            pane_id: None,
            backend: Default::default(),
            session_id: Some("9f2c1a40-7b1e-4c9a-8a11-0e12d4b8c301".into()),
            state: State::Interrupted {
                reason: Reason::ProcessGone,
            },
            runs: vec![run.into()],
            active_run_ids: Vec::new(),
            tasks: TaskCounts {
                done: 1028,
                active: 2,
                open: 3,
            },
            last_activity_at: "2026-12-31T11:56:00Z".into(),
            conversation: conversation(None, None, 4_404_019),
            can_resume: true,
        }
    }

    fn scripted_keys(keys: &[Key]) -> impl FnMut() -> io::Result<Key> + '_ {
        let mut keys = keys.iter().copied();
        move || keys.next().ok_or(io::ErrorKind::UnexpectedEof.into())
    }

    #[test]
    fn static_start_has_no_ansi_and_caps_at_5_sessions_within_80_cols() {
        let sessions = (0..7)
            .map(|index| session(&format!("run-{index}")))
            .collect::<Vec<_>>();
        let warnings = [WarningItem {
            message: "Restore is on".into(),
            fix: Some("Turn restore off".into()),
        }];
        let output = format_static_start(&header(), &sessions, now(), &warnings);
        assert!(output.contains("last 5 of 7"));
        assert!(!output.contains('\x1b'));
        assert!(output.lines().all(|line| line.chars().count() <= 80));
        assert_eq!(output.matches("    id: ").count(), 5);
        assert!(output.contains("Warnings:\n  ! Restore is on\n    Fix: Turn restore off"));
    }

    #[test]
    fn static_start_no_sessions_prints_none() {
        let output = format_static_start(&header(), &[], now(), &[]);
        assert!(output.contains("Recent orchestrator sessions: none"));
        assert!(output.contains("Commands: horch fleet --resume [id]  |  horch fleet --all"));
    }

    #[test]
    fn long_run_name_wraps_fields_to_second_line_within_80_cols() {
        let run = "x".repeat(65);
        let lines = format_session_row(&session(&run), now(), false, false, None);
        assert_eq!(lines.first(), Some(&format!("  {run}")));
        assert_eq!(lines[1], "    interrupted  4m ago   1028/2/3 4.2 MB");
        assert!(lines.iter().all(|line| line.chars().count() <= 80));
    }

    #[test]
    fn warning_puts_an_overwide_path_on_its_own_line() {
        let path = format!("/scratch/{}/config.toml", "é".repeat(MAX_WIDTH));
        let warning = WarningItem {
            message: format!("Read {path} before restarting."),
            fix: None,
        };
        assert_eq!(
            format_warnings(&[warning]),
            format!("Warnings:\n  ! Read\n    {path}\n    before restarting.")
        );
    }

    #[test]
    fn conversation_size_formats_tokens_or_falls_back_to_bytes() {
        assert_eq!(
            format_conversation_size(&conversation(Some(142_000), Some(200_000), 1000)),
            "142k/200k (71%)"
        );
        assert_eq!(
            format_conversation_size(&conversation(None, None, 4_404_019)),
            "4.2 MB"
        );
    }

    #[test]
    fn picker_navigation_selects_session_or_start_new_or_quit() {
        let sessions = [session("first"), session("second")];
        let cases: &[(&[Key], PickerChoice)] = &[
            (&[Key::Down, Key::Enter], PickerChoice::Session(1)),
            (
                &[Key::Down, Key::Down, Key::Down, Key::Enter],
                PickerChoice::StartNew,
            ),
            (&[Key::Quit], PickerChoice::Quit),
        ];
        for (keys, expected) in cases {
            let choice = run_picker_with(
                &sessions,
                "Start new",
                false,
                now(),
                &mut scripted_keys(keys),
                &mut Vec::new(),
            )
            .unwrap();
            assert_eq!(&choice, expected);
        }
    }

    #[test]
    fn interrupted_action_defaults_to_resume_and_restricts_to_takeover_when_unresumable() {
        let mut session = session("first");
        let mut output = Vec::new();
        let resume = pick_interrupted_action_with(
            &session,
            &[],
            &mut scripted_keys(&[Key::Enter]),
            &mut output,
        )
        .unwrap();
        let takeover = pick_interrupted_action_with(
            &session,
            &[],
            &mut scripted_keys(&[Key::Down, Key::Enter]),
            &mut output,
        )
        .unwrap();
        assert_eq!(resume, InterruptedAction::Resume);
        assert_eq!(takeover, InterruptedAction::TakeOver);

        session.can_resume = false;
        session.session_id = None;
        session.conversation = ConversationState::NoId;
        output.clear();
        let takeover = pick_interrupted_action_with(
            &session,
            &[],
            &mut scripted_keys(&[Key::Enter]),
            &mut output,
        )
        .unwrap();
        assert_eq!(takeover, InterruptedAction::TakeOver);
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("session ID was not recorded"));
        assert!(!output.contains("Resume conversation"));
    }

    #[test]
    fn parse_key_bytes_handles_arrow_sequences() {
        let cases: &[(&[u8], Key)] = &[
            (b"\x1b[A", Key::Up),
            (b"\x1b[B", Key::Down),
            (b"\r", Key::Enter),
            (b"q", Key::Quit),
            (b"\x03", Key::Quit),
        ];
        for (bytes, key) in cases {
            assert_eq!(parse_key_bytes(bytes), *key);
        }
    }

    #[test]
    fn unknown_session_picker_row_names_reason_and_asks_first() {
        let mut entry = session("uncertain");
        entry.state = State::Unknown {
            reason: Reason::PanesUnreadable,
        };
        let mut output = Vec::new();
        let chosen = run_picker_with(
            &[entry],
            "Start new",
            true,
            now(),
            &mut scripted_keys(&[Key::Enter]),
            &mut output,
        )
        .unwrap();
        let output = String::from_utf8(output).unwrap();
        assert_eq!(chosen, PickerChoice::Session(0));
        assert!(output.contains("not sure if it runs"));
        assert!(output.contains("cannot read panes"));
        assert!(output.contains("-> Ask before continuing"));
    }

    #[test]
    fn stop_pid_prompt_requires_explicit_yes() {
        let cases = [
            (Key::Enter, false),
            (Key::No, false),
            (Key::Quit, false),
            (Key::Yes, true),
        ];
        for (key, expected) in cases {
            let mut output = Vec::new();
            let decision =
                confirm_stop_pid_with(123, &mut scripted_keys(&[key]), &mut output).unwrap();
            assert_eq!(decision, expected);
            assert_eq!(output, b"Stop PID 123? [y/N]\n");
        }
    }

    #[test]
    fn static_start_bounds_wide_text_and_clears_terminal_controls() {
        let wide_word = "界".repeat(60);
        let run = format!("\x1b[31m{wide_word}");
        let warning = WarningItem {
            message: wide_word.clone(),
            fix: Some("repair ".repeat(20)),
        };
        let output = format_static_start(&header(), &[session(&run)], now(), &[warning]);
        assert!(!output.contains('\x1b'));
        assert!(output.contains("..."));
        assert_eq!(output.matches("repair").count(), 20);
        assert!(output.lines().any(|line| line.trim() == wide_word));
        assert!(output
            .lines()
            .filter(|line| line.trim() != wide_word)
            .all(|line| line.chars().count() + line.matches('界').count() <= 80));
    }

    #[test]
    fn conversation_size_reports_tokens_without_a_window() {
        assert_eq!(
            format_conversation_size(&conversation(Some(325_000), None, 142_082_048)),
            "325k tokens"
        );
        assert_eq!(
            format_conversation_size(&conversation(Some(325_000), Some(0), 142_082_048)),
            "325k tokens"
        );
    }

    #[test]
    fn picker_advertises_n_and_starts_new_without_navigation() {
        let sessions = vec![session("existing"); 16];
        let mut output = Vec::new();
        let choice = run_picker_with(
            &sessions,
            "Start new",
            false,
            now(),
            &mut scripted_keys(&[Key::No, Key::Quit]),
            &mut output,
        )
        .unwrap();
        assert_eq!(choice, PickerChoice::StartNew);
        assert!(String::from_utf8(output)
            .unwrap()
            .contains("n to start new"));
    }

    #[test]
    fn picker_redraw_clips_visible_lines_to_terminal_width() {
        let mut output = Vec::new();
        let drawn = write_frame(&mut output, "界界界界界界\nsecond row", 0, 8).unwrap();
        write_frame(&mut output, "next", drawn, 8).unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "界界...\nsecon...\n\x1b[2F\x1b[Jnext\n"
        );
    }
}
