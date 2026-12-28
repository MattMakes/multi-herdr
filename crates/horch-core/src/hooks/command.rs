use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::Serialize;

use super::spec::RunLimit;
use super::text::{quoted, LONGEST_TEXT};
use super::{Call, Ended};
use crate::harness::codex;
use crate::harness::pane_check::CheckCommand;
use crate::messaging::broker;
use crate::roster::hooks::{HookEntry, HookEvent, HookTool};
use crate::runtime::process;

const FINDING: i32 = 2;
const POLL: Duration = Duration::from_millis(5);
const OUTPUT_WAIT: Duration = Duration::from_millis(500);
const KEPT_OUTPUT: usize = LONGEST_TEXT * 4;

pub(super) fn run(call: &Call<'_>, entry: &HookEntry, words: &[String]) -> Ended {
    let now = Instant::now();
    if call.ends_at.is_some_and(|end| end <= now) {
        return Ended::Broken("the hooks before it used the time of this event".to_string());
    }
    let limit = Duration::from_secs(u64::from(entry.timeout_s));
    let left = call.ends_at.map_or(limit, |end| limit.min(end - now));
    match started(call, entry, words, now + left) {
        Err(e) => Ended::Broken(format!("{e:#}")),
        Ok(Ran { status: None, .. }) => Ended::Broken(format!(
            "it did not end in {:.1} s and was stopped",
            left.as_secs_f32()
        )),
        Ok(Ran {
            status: Some(status),
            output,
            ..
        }) => judge(status, String::from_utf8_lossy(&output).into_owned()),
    }
}

fn judge(status: ExitStatus, output: String) -> Ended {
    let said = Some(output).filter(|text| !text.trim().is_empty());
    match status.code() {
        Some(0) => Ended::Passed(said),
        Some(FINDING) => Ended::Found(said.unwrap_or_else(|| "it gave no reason".to_string())),
        _ => Ended::Broken(status.to_string()),
    }
}

fn started(call: &Call<'_>, entry: &HookEntry, words: &[String], deadline: Instant) -> Result<Ran> {
    let input = stdin_of(call, entry)?;
    let mut command = command_of(call, words)?;
    command.current_dir(call.session.workdir());
    feed(command, input, deadline, KEPT_OUTPUT)
}

pub(super) struct Ran {
    pub(super) status: Option<ExitStatus>,
    pub(super) output: Vec<u8>,
    pub(super) errors: String,
    pub(super) is_whole: bool,
}

pub(super) fn feed(
    mut command: CheckCommand,
    input: Vec<u8>,
    deadline: Instant,
    kept_output: usize,
) -> Result<Ran> {
    process::scrub_child_env(&mut command);
    feed_with_its_env(command, input, deadline, kept_output)
}

pub(super) fn feed_with_its_env(
    mut command: CheckCommand,
    input: Vec<u8>,
    deadline: Instant,
    kept_output: usize,
) -> Result<Ran> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in broker::PANE_ENV {
        command.env_remove(key);
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut *command, 0);
    let mut child = command.spawn().with_context(|| {
        format!(
            "horch cannot start {}",
            quoted(command.get_program().as_ref())
        )
    })?;
    if let Some(mut stdin) = child.stdin.take() {
        std::thread::spawn(move || stdin.write_all(&input));
    }
    let output = Output::collect(child.stdout.take(), kept_output);
    let errors = Output::collect(child.stderr.take(), KEPT_OUTPUT);
    finish(child, &output, &errors, deadline)
}

fn command_of(call: &Call<'_>, words: &[String]) -> Result<CheckCommand> {
    let spec = &call.session.spec;
    if spec.run_limit != RunLimit::CodexSandbox {
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]);
        return Ok(command.into());
    }
    in_codex_sandbox(call, call.session.workdir(), &[], words)
}

pub(super) fn in_codex_sandbox(
    call: &Call<'_>,
    dir: &Path,
    env: &[(&str, &str)],
    words: &[impl AsRef<OsStr>],
) -> Result<CheckCommand> {
    let state_root = &call.host.state_root;
    let tmpdir = codex::pane_tmpdir(state_root, &call.session.spec.role);
    std::fs::create_dir_all(&tmpdir).with_context(|| format!("creating {}", quoted(&tmpdir)))?;
    let mut tmp_pair = OsString::from("TMPDIR=");
    tmp_pair.push(&tmpdir);
    let mut command = CheckCommand::in_codex(&call.host.codex, state_root, dir)?;
    command
        .arg("/usr/bin/env")
        .arg(tmp_pair)
        .args(env.iter().map(|(name, value)| format!("{name}={value}")))
        .args(words)
        .env_remove("TMPDIR");
    Ok(command)
}

#[derive(Serialize)]
struct Stdin<'a> {
    version: u32,
    event: HookEvent,
    hook: &'a str,
    persona: &'a str,
    role: &'a str,
    run: Option<&'a str>,
    task: Option<&'a str>,
    cwd: &'a Path,
    #[serde(flatten)]
    tool: Option<ToolCall<'a>>,
}

#[derive(Serialize)]
struct ToolCall<'a> {
    tool: Option<HookTool>,
    command: Option<&'a str>,
    paths: &'a [String],
}

fn stdin_of(call: &Call<'_>, entry: &HookEntry) -> Result<Vec<u8>> {
    let task = call.session.task.as_ref();
    let is_tool = matches!(call.event, HookEvent::PreTool | HookEvent::PostTool);
    let stdin = Stdin {
        version: 1,
        event: call.event,
        hook: &entry.id,
        persona: &call.session.spec.persona,
        role: &call.session.spec.role,
        run: task.map(|task| task.run.as_str()),
        task: task.map(|task| task.task.as_str()),
        cwd: call.session.workdir(),
        tool: is_tool.then_some(ToolCall {
            tool: call.input.tool,
            command: call.input.command.as_deref(),
            paths: &call.input.paths,
        }),
    };
    serde_json::to_vec(&stdin).context("writing the input of the hook")
}

fn finish(mut child: Child, output: &Output, errors: &Output, deadline: Instant) -> Result<Ran> {
    let ended = process::wait_until(&mut child, deadline, POLL);
    process::kill_group(&mut child);
    if !matches!(ended, Ok(Some(_))) {
        child.wait().context("waiting for the stopped hook")?;
    }
    let status = ended.context("waiting for the hook")?;
    let (output, is_whole) = output.bytes();
    let errors = match status {
        Some(status) if !status.success() => errors.bytes().0,
        _ => Vec::new(),
    };
    Ok(Ran {
        status,
        output,
        errors: String::from_utf8_lossy(&errors).into_owned(),
        is_whole,
    })
}

struct Output {
    kept: Arc<Mutex<Vec<u8>>>,
    closed: Receiver<()>,
}

impl Output {
    fn collect(stdout: Option<impl Read + Send + 'static>, room: usize) -> Output {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let (close, closed) = mpsc::channel();
        let into = kept.clone();
        std::thread::spawn(move || {
            if let Some(stdout) = stdout {
                keep_the_start(stdout, &into, room);
            }
            drop(close);
        });
        Output { kept, closed }
    }

    fn bytes(&self) -> (Vec<u8>, bool) {
        let waited = self.closed.recv_timeout(OUTPUT_WAIT);
        let is_whole = waited != Err(RecvTimeoutError::Timeout);
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        (kept.clone(), is_whole)
    }
}

fn keep_the_start(mut stdout: impl Read, kept: &Mutex<Vec<u8>>, limit: usize) {
    let mut chunk = [0u8; 8192];
    while let Ok(read @ 1..) = stdout.read(&mut chunk) {
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        let room = limit.saturating_sub(kept.len());
        kept.extend_from_slice(&chunk[..read.min(room)]);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::harness::HarnessKind;
    use crate::hooks::spec::{LaunchLevels, Session, Spec};
    use crate::hooks::{HookInput, Host};
    use crate::roster::hooks::{HookAction, OnFail};

    fn sleeper(left: Duration) -> Ended {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let host = Host {
            data_root: root.clone(),
            state_root: root.clone(),
            config_root: root.clone(),
            ledger: root.join("ledger.sqlite3"),
            workdir: root.clone(),
            codex: "codex".into(),
            git: "git".into(),
            rustfmt: "rustfmt".into(),
            pane_check: None,
        };
        let session = Session {
            spec: Spec {
                version: 1,
                harness: HarnessKind::Claude,
                persona: "opus".into(),
                role: "opus-1".into(),
                record_id: "rec-1".into(),
                worker_id: None,
                ledger: host.ledger.clone(),
                workdir: root,
                run_limit: RunLimit::Unlimited,
                levels: LaunchLevels::default(),
            },
            task: None,
        };
        let words = ["/bin/sleep".to_string(), "20".to_string()];
        let entry = HookEntry {
            id: "sleeper".into(),
            action: HookAction::Run(words.to_vec()),
            matcher: None,
            on_fail: OnFail::Block,
            timeout_s: 10,
        };
        let call = Call {
            host: &host,
            event: HookEvent::PreTool,
            session: &session,
            input: &HookInput::default(),
            ends_at: Some(Instant::now() + left),
        };
        run(&call, &entry, &words)
    }

    #[test]
    fn the_time_left_of_the_event_ends_a_hook_before_its_own_limit() {
        let Ended::Broken(cause) = sleeper(Duration::from_millis(300)) else {
            panic!("a hook that was stopped is broken");
        };
        assert_eq!(cause, "it did not end in 0.3 s and was stopped");
    }

    #[test]
    fn a_hook_does_not_start_when_the_event_has_no_time_left() {
        let Ended::Broken(cause) = sleeper(Duration::ZERO) else {
            panic!("a hook with no time is broken");
        };
        assert_eq!(cause, "the hooks before it used the time of this event");
    }
}
