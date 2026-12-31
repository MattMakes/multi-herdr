#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const BUDGET: Duration = Duration::from_millis(500);
const NOW: &str = "2026-12-01T10:00:00Z";
const MONTH_FILE: &str = "hooks-2026-12.jsonl";
const CLAUDE_TOOL: &str = r#"{"hook_event_name":"PreToolUse","session_id":"s-claude","tool_name":"Bash","tool_use_id":"t1"}"#;
const CODEX_PROMPT: &str = r#"{"hook_event_name":"UserPromptSubmit","session_id":"s-codex","prompt":"fix it","turn_id":"u1"}"#;
const AGY_TOOL: &str = r#"{"hookEventName":"PreToolUse","conversationId":"s-agy","toolCall":{"name":"run","id":"c1"}}"#;
const AGY_STOP: &str = r#"{"hookEventName":"Stop","conversationId":"s-agy"}"#;
const PI_END: &str =
    r#"{"event":"tool_execution_end","session_id":"s-pi","tool_name":"bash","tool_call_id":"p1"}"#;

struct Run {
    code: Option<i32>,
    stdout: String,
    elapsed: Duration,
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_horch")
}

fn warm() {
    static WARM: OnceLock<()> = OnceLock::new();
    WARM.get_or_init(|| {
        let _ = Command::new(bin())
            .args(["hook", "record", "--harness", "claude"])
            .env("HORCH_HOOK_SKIP", "1")
            .stdin(Stdio::null())
            .output();
    });
}

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn new() -> World {
        warm();
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.home()).unwrap();
        w
    }

    fn home(&self) -> PathBuf {
        self.tmp.path().join("home")
    }

    fn state(&self) -> PathBuf {
        self.tmp.path().join("state")
    }

    fn command(&self, state: Option<&Path>, env: &[(&str, &str)], args: &[&str]) -> Command {
        let mut cmd = Command::new(bin());
        cmd.args(["hook", "record"])
            .args(args)
            .current_dir(self.tmp.path())
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.home())
            .env("HORCH_NOW", NOW)
            .env("HORCH_TZ_OFFSET", "+00:00")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(state) = state {
            cmd.env("HORCH_STATE_DIR", state);
        }
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd
    }

    fn run_in(
        &self,
        state: Option<&Path>,
        env: &[(&str, &str)],
        args: &[&str],
        stdin: &str,
    ) -> Run {
        let start = Instant::now();
        let mut child = self.command(state, env, args).spawn().unwrap();
        let mut pipe = child.stdin.take().unwrap();
        let _ = pipe.write_all(stdin.as_bytes());
        drop(pipe);
        finish(child, start)
    }

    fn run(&self, args: &[&str], stdin: &str) -> Run {
        self.run_in(Some(&self.state()), &[], args, stdin)
    }

    fn lines(&self) -> Vec<serde_json::Value> {
        let path = self.state().join("telemetry").join(MONTH_FILE);
        match std::fs::read_to_string(path) {
            Ok(text) => text
                .lines()
                .map(|l| serde_json::from_str(l).unwrap())
                .collect(),
            Err(_) => Vec::new(),
        }
    }
}

fn finish(child: Child, start: Instant) -> Run {
    let out = child.wait_with_output().unwrap();
    Run {
        code: out.status.code(),
        stdout: String::from_utf8(out.stdout).unwrap(),
        elapsed: start.elapsed(),
    }
}

fn assert_fail_open(run: &Run, stdout: &str) {
    assert_eq!(run.code, Some(0));
    assert_eq!(run.stdout, stdout);
    assert!(run.elapsed < BUDGET, "took {:?}", run.elapsed);
}

#[test]
fn a_missing_state_root_exits_0_in_budget() {
    let w = World::new();
    let run = w.run_in(None, &[], &["--harness", "claude"], CLAUDE_TOOL);
    assert_fail_open(&run, "");
    let missing = w.tmp.path().join("no").join("such");
    let run = w.run_in(Some(&missing), &[], &["--harness", "claude"], CLAUDE_TOOL);
    assert_fail_open(&run, "");
}

#[test]
fn a_state_root_that_is_a_regular_file_exits_0_in_budget() {
    let w = World::new();
    std::fs::write(w.state(), "not a dir").unwrap();
    let run = w.run(&["--harness", "antigravity"], AGY_TOOL);
    assert_fail_open(&run, "{}");
}

#[test]
fn a_read_only_state_root_exits_0_in_budget_and_writes_nothing() {
    let w = World::new();
    std::fs::create_dir_all(w.state()).unwrap();
    std::fs::set_permissions(w.state(), std::fs::Permissions::from_mode(0o500)).unwrap();
    let run = w.run(&["--harness", "codex"], CODEX_PROMPT);
    std::fs::set_permissions(w.state(), std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_fail_open(&run, "");
    assert!(w.lines().is_empty());
}

#[test]
fn empty_or_broken_stdin_exits_0_and_writes_nothing() {
    let w = World::new();
    for stdin in [
        "",
        "not json",
        "[1,2]",
        r#"{"hook_event_name":"PreToolUse"}"#,
    ] {
        let run = w.run(&["--harness", "claude"], stdin);
        assert_fail_open(&run, "");
    }
    assert!(w.lines().is_empty());
}

#[test]
fn hook_skip_writes_nothing_and_does_not_read_stdin() {
    let w = World::new();
    let start = Instant::now();
    let mut child = w
        .command(
            Some(&w.state()),
            &[("HORCH_HOOK_SKIP", "1")],
            &["--harness", "antigravity", "--event", "turn_end"],
        )
        .spawn()
        .unwrap();
    let held = child.stdin.take();
    let status = wait_within(&mut child, BUDGET * 4);
    drop(held);
    assert_eq!(status, Some(0));
    let run = finish(child, start);
    assert_eq!(run.stdout, r#"{"decision":"allow"}"#);
    assert!(!w.state().exists());
}

#[test]
fn stdin_that_never_closes_exits_0_in_budget() {
    let w = World::new();
    let start = Instant::now();
    let mut child = w
        .command(Some(&w.state()), &[], &["--harness", "claude"])
        .spawn()
        .unwrap();
    let held = child.stdin.take();
    let status = wait_within(&mut child, BUDGET * 4);
    drop(held);
    assert_eq!(status, Some(0));
    assert!(start.elapsed() < BUDGET * 2, "took {:?}", start.elapsed());
}

fn wait_within(child: &mut Child, limit: Duration) -> Option<i32> {
    let start = Instant::now();
    while start.elapsed() < limit {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = child.kill();
    None
}

#[test]
fn a_valid_payload_of_each_harness_writes_1_line() {
    let cases = [
        ("claude", CLAUDE_TOOL, "s-claude", "tool_start", ""),
        ("codex", CODEX_PROMPT, "s-codex", "prompt", ""),
        ("antigravity", AGY_TOOL, "s-agy", "tool_start", "{}"),
        ("pi", PI_END, "s-pi", "tool_end", ""),
    ];
    for (harness, payload, session, kind, stdout) in cases {
        let w = World::new();
        let run = w.run(&["--harness", harness], payload);
        assert_fail_open(&run, stdout);
        let lines = w.lines();
        assert_eq!(lines.len(), 1, "{harness}");
        assert_eq!(lines[0]["harness"], harness);
        assert_eq!(lines[0]["session_id"], session);
        assert_eq!(lines[0]["kind"], kind);
        assert_eq!(lines[0]["ts"], "2026-12-01T10:00:00.000Z");
    }
}

#[test]
fn the_antigravity_stdout_parses_as_json() {
    let w = World::new();
    let stop = w.run(&["--harness", "antigravity"], AGY_STOP);
    assert_fail_open(&stop, r#"{"decision":"allow"}"#);
    let tool = w.run(&["--harness", "antigravity"], AGY_TOOL);
    let broken = w.run(
        &["--harness", "antigravity", "--event", "turn_end"],
        "not json",
    );
    for run in [&stop, &tool, &broken] {
        let parsed: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
        assert!(parsed.is_object());
    }
    assert_eq!(broken.stdout, r#"{"decision":"allow"}"#);
    assert_eq!(w.lines().len(), 2);
}

#[test]
fn the_flags_win_over_the_pane_environment_for_correlation_hints() {
    let w = World::new();
    let env = [
        ("HORCH_RECORD_ID", "r-env"),
        ("HORCH_WORKER_ID", "w-env"),
        ("HORCH_ROLE", "role-env"),
    ];
    let run = w.run_in(
        Some(&w.state()),
        &env,
        &["--harness", "claude", "--role", "role-flag"],
        CLAUDE_TOOL,
    );
    assert_fail_open(&run, "");
    let lines = w.lines();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["record_id"], "r-env");
    assert_eq!(lines[0]["worker_id"], "w-env");
    assert_eq!(lines[0]["role"], "role-flag");
}

#[test]
fn the_event_flag_and_state_dir_flag_are_used() {
    let w = World::new();
    let other = w.tmp.path().join("elsewhere");
    let path = other.to_str().unwrap();
    let payload = r#"{"session_id":"s-claude"}"#;
    let run = w.run(
        &[
            "--harness",
            "claude",
            "--event",
            "session_start",
            "--state-dir",
            path,
        ],
        payload,
    );
    assert_fail_open(&run, "");
    let text = std::fs::read_to_string(other.join("telemetry").join(MONTH_FILE)).unwrap();
    let line: serde_json::Value = serde_json::from_str(text.trim_end()).unwrap();
    assert_eq!(line["kind"], "session_start");
    assert!(w.lines().is_empty());
}

#[test]
fn an_unknown_flag_or_harness_still_exits_0() {
    let w = World::new();
    let run = w.run(&["--harness", "antigravity", "--bogus"], AGY_TOOL);
    assert_fail_open(&run, "{}");
    let run = w.run(&["--harness", "nope"], CLAUDE_TOOL);
    assert_fail_open(&run, "");
    assert!(w.lines().is_empty());
}
