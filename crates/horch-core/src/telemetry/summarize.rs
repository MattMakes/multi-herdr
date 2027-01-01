use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::time::{Duration, Instant};

use crate::clock::civil::{DateTime, FixedOffset, TimeDelta, Utc};
use serde_json::Value;

use super::hooks::HookHarness;
use super::journal::summaries::{self, SummaryRecord, SummaryStatus};
use super::journal::{DayRequest, IdleClose, JournalInputs, SummarySource};
use super::readers::{self, Located};
use crate::clock;
use crate::runtime::process::{kill_group, scrub_child_env, wait_until};
use crate::runtime::RuntimeContext;
use crate::usage::Locations;

pub const RECENT_DAYS: i64 = 7;
pub const DIGEST_BYTES: usize = 8 * 1024;
pub const SUMMARY_CHARS: usize = 160;
pub const TIMEOUT: Duration = Duration::from_secs(30);
pub const CHECK_EVERY_SECS: i64 = 60;
const QUEUE: usize = 32;
const ITEM_BYTES: usize = 2 * 1024;
const LATER_PROMPT_BYTES: usize = 512;
const NO_PERSISTENCE: &str = "--no-session-persistence";
const INSTRUCTION: &str = "Below is a digest of a finished AI coding session. Write 1 plain line of at most 160 characters that says what the session did. Reply with that line only.\n\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub session_id: String,
    pub harness: HookHarness,
    pub ended_at: DateTime<Utc>,
    pub prompts: Vec<String>,
    pub tools: Vec<String>,
}

pub fn due(inputs: &JournalInputs, now: DateTime<Utc>, idle: IdleClose) -> Vec<Due> {
    let since = now - TimeDelta::days(RECENT_DAYS);
    let utc = FixedOffset::east_opt(0).unwrap_or_else(|| unreachable!());
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let days = (0..=RECENT_DAYS).map(|n| (since + TimeDelta::days(n)).date_naive());
    for date in days {
        let req = DayRequest {
            date,
            offset: utc,
            project: None,
            now,
            idle,
        };
        for entry in inputs.day(&req).operator {
            let ended = entry.ended_at.as_deref().and_then(clock::parse);
            let Some(ended_at) = ended.filter(|t| *t >= since) else {
                continue;
            };
            if entry.summary_source != SummarySource::Pending
                || !seen.insert(entry.session_id.clone())
            {
                continue;
            }
            out.push(due_of(inputs, entry.session_id, entry.harness, ended_at));
        }
    }
    out.sort_by_key(|d| std::cmp::Reverse(d.ended_at));
    out
}

fn due_of(
    inputs: &JournalInputs,
    session_id: String,
    harness: HookHarness,
    ended_at: DateTime<Utc>,
) -> Due {
    let mut events: Vec<_> = (inputs.hooks.iter())
        .filter(|e| e.session_id == session_id)
        .collect();
    events.sort_by_key(|e| clock::parse(&e.ts));
    let prompts = events
        .iter()
        .filter_map(|e| e.prompt_preview.clone())
        .collect();
    let mut tools = Vec::new();
    for name in events.iter().filter_map(|e| e.tool_name.clone()) {
        if !tools.contains(&name) {
            tools.push(name);
        }
    }
    Due {
        session_id,
        harness,
        ended_at,
        prompts,
        tools,
    }
}

#[derive(Debug, Clone)]
pub struct SummaryEnv {
    pub claude: PathBuf,
    pub temp_root: PathBuf,
    pub state_root: PathBuf,
    pub loc: Locations,
    pub timeout: Duration,
}

impl SummaryEnv {
    pub fn from_context(ctx: &RuntimeContext) -> SummaryEnv {
        SummaryEnv {
            claude: ctx.bins.harness.claude.clone(),
            temp_root: ctx.paths.temp_root.clone(),
            state_root: ctx.paths.state_root.clone(),
            loc: Locations::from_context(ctx),
            timeout: TIMEOUT,
        }
    }
}

pub struct Summarizer {
    ctx: RuntimeContext,
    tx: SyncSender<Due>,
    offered: HashSet<String>,
    checked_at: Option<DateTime<Utc>>,
}

impl Summarizer {
    pub fn start(
        ctx: &RuntimeContext,
        notify: Box<dyn Fn() + Send>,
    ) -> std::io::Result<Summarizer> {
        let env = SummaryEnv::from_context(ctx);
        let (tx, rx) = sync_channel::<Due>(QUEUE);
        std::thread::Builder::new()
            .name("summarizer".into())
            .spawn(move || {
                let mut persistence = None;
                for due in rx {
                    let flag = *persistence.get_or_insert_with(|| drops_persistence(&env));
                    let record = summarize(&env, &due, flag, clock::now());
                    match summaries::append(&env.state_root, &record) {
                        Ok(()) => notify(),
                        Err(e) => eprintln!("horch: warning: could not store a summary: {e:#}"),
                    }
                }
            })?;
        Ok(Summarizer {
            ctx: ctx.clone(),
            tx,
            offered: HashSet::new(),
            checked_at: None,
        })
    }

    pub fn tick(&mut self, now: DateTime<Utc>, idle: IdleClose) {
        let fresh = self
            .checked_at
            .is_some_and(|at| (now - at).num_seconds() < CHECK_EVERY_SECS);
        if fresh {
            return;
        }
        self.checked_at = Some(now);
        let utc = FixedOffset::east_opt(0).unwrap_or_else(|| unreachable!());
        let req = DayRequest {
            date: now.date_naive(),
            offset: utc,
            project: None,
            now,
            idle,
        };
        match JournalInputs::load(&self.ctx, &req) {
            Ok(inputs) => self.offer(due(&inputs, now, idle)),
            Err(e) => eprintln!("horch: warning: could not read the journal for summaries: {e:#}"),
        }
    }

    pub fn offer(&mut self, due: Vec<Due>) {
        for item in due {
            if self.offered.contains(&item.session_id) {
                continue;
            }
            let id = item.session_id.clone();
            if self.tx.try_send(item).is_err() {
                return;
            }
            self.offered.insert(id);
        }
    }
}

pub fn summarize(
    env: &SummaryEnv,
    due: &Due,
    no_persistence: bool,
    at: DateTime<Utc>,
) -> SummaryRecord {
    let answer = match digest(&env.loc, due) {
        Some(text) => ask(env, &text, no_persistence),
        None => Err("the session has no prompt to summarize".to_string()),
    };
    let (status, summary, error) = match answer {
        Ok(line) => (SummaryStatus::Ok, Some(line), None),
        Err(why) => (SummaryStatus::Failed, None, Some(why)),
    };
    SummaryRecord {
        session_id: due.session_id.clone(),
        harness: due.harness,
        generated_at: clock::stamp(at),
        status,
        summary,
        error,
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Parts {
    prompts: Vec<String>,
    tools: Vec<String>,
    answer: Option<String>,
}

impl Parts {
    fn tool(&mut self, name: &str) {
        if !name.is_empty() && !self.tools.iter().any(|t| t == name) {
            self.tools.push(name.to_string());
        }
    }

    fn absorb(&mut self, v: &Value) {
        match v["type"].as_str() {
            Some("user") if v["isMeta"] != Value::Bool(true) => {
                self.user(&v["message"]["content"]);
            }
            Some("assistant") => self.assistant(&v["message"]["content"]),
            Some("message") => match v["message"]["role"].as_str() {
                Some("user") => self.user(&v["message"]["content"]),
                Some("assistant") => self.assistant(&v["message"]["content"]),
                _ => {}
            },
            Some("response_item") => self.codex(&v["payload"]),
            _ => {}
        }
    }

    fn user(&mut self, content: &Value) {
        let text = match content {
            Value::String(s) => Some(s.clone()),
            Value::Array(blocks) if !blocks.iter().any(|b| b["type"] == "tool_result") => {
                let texts: Vec<&str> = blocks.iter().filter_map(block_text).collect();
                (!texts.is_empty()).then(|| texts.join("\n"))
            }
            _ => None,
        };
        if let Some(text) = text.filter(|t| is_prompt(t)) {
            self.prompts.push(text);
        }
    }

    fn assistant(&mut self, content: &Value) {
        for block in content.as_array().into_iter().flatten() {
            if let Some(text) = block_text(block).filter(|t| !t.trim().is_empty()) {
                self.answer = Some(text.to_string());
            }
            if matches!(block["type"].as_str(), Some("tool_use" | "toolCall")) {
                self.tool(block["name"].as_str().unwrap_or_default());
            }
        }
    }

    fn codex(&mut self, payload: &Value) {
        match payload["type"].as_str() {
            Some("message") if payload["role"] == "user" => self.user(&payload["content"]),
            Some("message") if payload["role"] == "assistant" => {
                self.assistant(&payload["content"])
            }
            Some("function_call" | "custom_tool_call") => {
                self.tool(payload["name"].as_str().unwrap_or_default());
            }
            _ => {}
        }
    }
}

fn block_text(block: &Value) -> Option<&str> {
    match block["type"].as_str() {
        Some("text" | "input_text" | "output_text") => block["text"].as_str(),
        _ => None,
    }
}

fn is_prompt(text: &str) -> bool {
    let text = text.trim_start();
    !text.is_empty() && !text.starts_with('<')
}

fn agent(harness: HookHarness) -> &'static str {
    match harness {
        HookHarness::Claude => "claude",
        HookHarness::Codex => "codex",
        HookHarness::Antigravity => "antigravity",
        HookHarness::Pi => "pi",
    }
}

fn transcript(loc: &Locations, harness: HookHarness, session: &str) -> Option<Parts> {
    let Ok(Located::Files(files)) = readers::locate(loc, agent(harness), session) else {
        return None;
    };
    let file = std::fs::File::open(files.first()?).ok()?;
    let mut parts = Parts::default();
    for line in BufReader::new(file).lines() {
        let Ok(line) = line else { break };
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            parts.absorb(&v);
        }
    }
    (!parts.prompts.is_empty()).then_some(parts)
}

fn digest(loc: &Locations, due: &Due) -> Option<String> {
    let parts = transcript(loc, due.harness, &due.session_id).unwrap_or_else(|| Parts {
        prompts: due.prompts.clone(),
        tools: due.tools.clone(),
        answer: None,
    });
    compose(&parts)
}

fn clip(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn compose(parts: &Parts) -> Option<String> {
    let (first, later) = parts.prompts.split_first()?;
    let head = format!("First prompt: {}\n", clip(first.trim(), ITEM_BYTES));
    let mut tail = String::new();
    if !parts.tools.is_empty() {
        let tools = parts.tools.join(", ");
        tail.push_str(&format!("Tools: {}\n", clip(&tools, ITEM_BYTES)));
    }
    if let Some(answer) = &parts.answer {
        tail.push_str(&format!(
            "Final answer: {}\n",
            clip(answer.trim(), ITEM_BYTES)
        ));
    }
    let mut middle = String::new();
    for prompt in later {
        let line = format!(
            "Later prompt: {}\n",
            clip(prompt.trim(), LATER_PROMPT_BYTES)
        );
        if head.len() + middle.len() + line.len() + tail.len() > DIGEST_BYTES {
            break;
        }
        middle.push_str(&line);
    }
    let text = head + &middle + &tail;
    Some(clip(&text, DIGEST_BYTES).to_string())
}

fn sanitize(raw: &str) -> Option<String> {
    let words: Vec<&str> = raw.split_whitespace().collect();
    let line: String = (words.join(" ").chars())
        .filter(|c| !c.is_control())
        .take(SUMMARY_CHARS)
        .collect();
    let line = line.trim().to_string();
    (!line.is_empty()).then_some(line)
}

fn command(env: &SummaryEnv, dir: &Path, no_persistence: bool) -> Command {
    let mut cmd = Command::new(&env.claude);
    cmd.args([
        "-p",
        "--model",
        "haiku",
        "--setting-sources",
        "",
        "--tools",
        "",
    ]);
    if no_persistence {
        cmd.arg(NO_PERSISTENCE);
    }
    prepare(&mut cmd, dir);
    cmd
}

fn prepare(cmd: &mut Command, dir: &Path) {
    scrub_child_env(cmd);
    cmd.env("HORCH_HOOK_SKIP", "1").current_dir(dir);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(cmd, 0);
}

fn in_empty_dir<T>(
    env: &SummaryEnv,
    run: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let dir = env
        .temp_root
        .join(format!("horch-summary-{}", crate::ids::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    let out = run(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    out
}

fn drops_persistence(env: &SummaryEnv) -> bool {
    in_empty_dir(env, |dir| {
        let mut cmd = Command::new(&env.claude);
        cmd.arg("--help");
        prepare(&mut cmd, dir);
        exec(cmd, None, env.timeout)
    })
    .is_ok_and(|help| help.contains(NO_PERSISTENCE))
}

fn ask(env: &SummaryEnv, digest: &str, no_persistence: bool) -> Result<String, String> {
    let input = format!("{INSTRUCTION}{digest}");
    let raw = in_empty_dir(env, |dir| {
        exec(command(env, dir, no_persistence), Some(&input), env.timeout)
    })?;
    sanitize(&raw).ok_or_else(|| "the answer was empty".to_string())
}

fn exec(mut cmd: Command, input: Option<&str>, timeout: Duration) -> Result<String, String> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start {name}: {e}"))?;
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
        let _ = stdin.write_all(input.as_bytes());
    }
    let mut stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        if let Some(pipe) = stdout.as_mut() {
            let _ = pipe.read_to_string(&mut out);
        }
        out
    });
    let deadline = Instant::now() + timeout;
    match wait_until(&mut child, deadline, Duration::from_millis(20)) {
        Ok(Some(status)) if status.success() => Ok(reader.join().unwrap_or_default()),
        Ok(Some(status)) => Err(format!("{name} exited with {status}")),
        Ok(None) => {
            kill_group(&mut child);
            let _ = child.wait();
            Err(format!("{name} timed out after {} s", timeout.as_secs()))
        }
        Err(e) => Err(format!("waiting for {name}: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::hooks::{HookEvent, HookKind};

    fn at(raw: &str) -> DateTime<Utc> {
        clock::parse(raw).unwrap()
    }

    fn event(session: &str, ts: &str, kind: HookKind) -> HookEvent {
        HookEvent {
            event_id: format!("{session}-{ts}-{kind:?}"),
            ts: ts.into(),
            harness: HookHarness::Claude,
            session_id: session.into(),
            kind,
            project: Some("/work/alpha".into()),
            model: None,
            tool_name: None,
            tool_error: false,
            prompt_preview: None,
            record_id: None,
            worker_id: None,
            role: None,
        }
    }

    fn prompt(session: &str, ts: &str, text: &str) -> HookEvent {
        HookEvent {
            prompt_preview: Some(text.into()),
            ..event(session, ts, HookKind::Prompt)
        }
    }

    fn tool(session: &str, ts: &str, name: &str) -> HookEvent {
        HookEvent {
            tool_name: Some(name.into()),
            ..event(session, ts, HookKind::ToolStart)
        }
    }

    fn idle() -> IdleClose {
        IdleClose {
            after_turn: TimeDelta::minutes(30),
            without_turn: TimeDelta::minutes(60),
        }
    }

    fn env(root: &Path, claude: PathBuf, timeout: Duration) -> SummaryEnv {
        let home = root.join("home");
        SummaryEnv {
            claude,
            temp_root: root.join("tmp"),
            state_root: root.join("state"),
            loc: Locations {
                claude_projects: home.join(".claude/projects"),
                codex_sessions: home.join(".codex/sessions"),
                pi_sessions: home.join(".pi/agent/sessions"),
                opencode_db: home.join("opencode.db"),
                sqlite3: PathBuf::from("sqlite3"),
                home,
            },
            timeout,
        }
    }

    fn ended(session: &str) -> Due {
        Due {
            session_id: session.into(),
            harness: HookHarness::Claude,
            ended_at: at("2026-12-01T10:00:00Z"),
            prompts: vec!["fix the login redirect".into(), "add a test".into()],
            tools: vec!["Bash".into(), "Edit".into()],
        }
    }

    #[cfg(unix)]
    fn script(root: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = root.join(format!("fake-claude-{}", crate::ids::Uuid::new_v4()));
        let text = format!("#!/bin/sh\n[ -n \"$HORCH_WARM\" ] && exit 0\n{body}");
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        for _ in 0..100 {
            match Command::new(&path).env("HORCH_WARM", "1").output() {
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => break,
            }
        }
        path
    }

    #[test]
    fn mut_09_the_summary_child_never_sees_the_anthropic_key() {
        let tmp = std::env::temp_dir();
        let env = env(&tmp, PathBuf::from("claude"), TIMEOUT);
        let cmd = command(&env, &tmp, true);
        let envs: Vec<_> = cmd.get_envs().collect();
        assert!(
            envs.iter()
                .any(|(k, v)| *k == "ANTHROPIC_API_KEY" && v.is_none()),
            "{envs:?}"
        );
        assert!(
            envs.iter()
                .any(|(k, v)| *k == "HORCH_HOOK_SKIP" && *v == Some("1".as_ref())),
            "{envs:?}"
        );
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
        assert_eq!(
            args,
            [
                "-p",
                "--model",
                "haiku",
                "--setting-sources",
                "",
                "--tools",
                "",
                "--no-session-persistence"
            ]
        );
        assert_eq!(cmd.get_current_dir(), Some(tmp.as_path()));
        assert_eq!(command(&env, &tmp, false).get_args().count(), 7);
    }

    #[test]
    fn an_ended_operator_session_without_a_summary_is_due_newest_first() {
        let now = at("2026-12-08T12:00:00Z");
        let hooks = vec![
            prompt("s-old", "2026-12-02T09:00:00Z", "older work"),
            event("s-old", "2026-12-02T09:30:00Z", HookKind::SessionEnd),
            prompt("s-new", "2026-12-07T09:00:00Z", "fix the login redirect"),
            tool("s-new", "2026-12-07T09:05:00Z", "Bash"),
            tool("s-new", "2026-12-07T09:06:00Z", "Edit"),
            tool("s-new", "2026-12-07T09:07:00Z", "Bash"),
            event("s-new", "2026-12-07T09:30:00Z", HookKind::SessionEnd),
            prompt("s-live", "2026-12-08T11:55:00Z", "still going"),
            prompt("s-stale", "2026-11-28T09:00:00Z", "ended 10 days ago"),
            event("s-stale", "2026-11-28T09:10:00Z", HookKind::SessionEnd),
            prompt("s-failed", "2026-12-06T09:00:00Z", "summary failed before"),
            event("s-failed", "2026-12-06T09:10:00Z", HookKind::SessionEnd),
            prompt("s-idle", "2026-12-05T09:00:00Z", "no session end hook"),
        ];
        let summaries = vec![SummaryRecord {
            session_id: "s-failed".into(),
            harness: HookHarness::Claude,
            generated_at: "2026-12-06T09:11:00Z".into(),
            status: SummaryStatus::Failed,
            summary: None,
            error: Some("exit 1".into()),
        }];
        let inputs = JournalInputs {
            hooks,
            summaries,
            ..JournalInputs::default()
        };

        let due = due(&inputs, now, idle());

        let ids: Vec<&str> = due.iter().map(|d| d.session_id.as_str()).collect();
        assert_eq!(ids, ["s-new", "s-idle", "s-old"]);
        assert_eq!(due[0].ended_at, at("2026-12-07T09:30:00Z"));
        assert_eq!(due[0].prompts, ["fix the login redirect"]);
        assert_eq!(due[0].tools, ["Bash", "Edit"]);
    }

    #[test]
    fn the_answer_becomes_1_plain_line_of_at_most_160_chars() {
        assert_eq!(
            sanitize("  Fixed the\nlogin\tredirect.\u{7}\r\n").as_deref(),
            Some("Fixed the login redirect.")
        );
        let long = "word ".repeat(100);
        let line = sanitize(&long).unwrap();
        assert!(line.chars().count() <= SUMMARY_CHARS, "{line}");
        assert!(!line.ends_with(' '));
        assert_eq!(sanitize(" \n\u{1b} "), None);
    }

    #[test]
    fn the_digest_reads_the_claude_transcript_and_stays_under_8_kib() {
        let tmp = std::env::temp_dir().join(format!("horch-digest-{}", crate::ids::Uuid::new_v4()));
        let env = env(&tmp, PathBuf::from("claude"), TIMEOUT);
        let dir = env.loc.claude_projects.join("-work-alpha");
        std::fs::create_dir_all(&dir).unwrap();
        let big = "x".repeat(3000);
        let lines = [
            serde_json::json!({"type":"user","message":{"role":"user","content":"fix the login redirect"}}),
            serde_json::json!({"type":"user","isMeta":true,"message":{"role":"user","content":"meta text"}}),
            serde_json::json!({"type":"assistant","message":{"content":[
                {"type":"text","text":"Looking."},
                {"type":"tool_use","id":"t1","name":"Bash","input":{"command":"secret-arg"}}]}}),
            serde_json::json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"tool output"}]}}),
            serde_json::json!({"type":"user","message":{"content":[{"type":"text","text":"now add a test"}]}}),
            serde_json::json!({"type":"user","message":{"content":big.clone()}}),
            serde_json::json!({"type":"assistant","message":{"content":[
                {"type":"tool_use","id":"t2","name":"Edit","input":{}},
                {"type":"text","text":"Done: the redirect loop is fixed."}]}}),
        ];
        let mut body = String::new();
        for _ in 0..20 {
            for line in &lines {
                body.push_str(&format!("{line}\n"));
            }
        }
        std::fs::write(dir.join("s-claude.jsonl"), body).unwrap();
        let due = Due {
            session_id: "s-claude".into(),
            ..ended("s-claude")
        };

        let text = digest(&env.loc, &due).unwrap();
        std::fs::remove_dir_all(&tmp).unwrap();

        assert!(text.len() <= DIGEST_BYTES, "{}", text.len());
        assert!(
            text.starts_with("First prompt: fix the login redirect\n"),
            "{text}"
        );
        assert!(text.contains("Later prompt: now add a test\n"), "{text}");
        assert!(text.contains("Tools: Bash, Edit\n"), "{text}");
        assert!(
            text.ends_with("Final answer: Done: the redirect loop is fixed.\n"),
            "{text}"
        );
        for absent in ["meta text", "tool output", "secret-arg"] {
            assert!(!text.contains(absent), "{absent}: {text}");
        }
    }

    #[test]
    fn without_a_transcript_the_digest_uses_the_hook_prompts_and_tools() {
        let tmp = std::env::temp_dir();
        let env = env(&tmp.join("no-such-home"), PathBuf::from("claude"), TIMEOUT);
        let text = digest(&env.loc, &ended("s-gone")).unwrap();
        assert_eq!(
            text,
            "First prompt: fix the login redirect\nLater prompt: add a test\nTools: Bash, Edit\n"
        );
        let empty = Due {
            prompts: Vec::new(),
            ..ended("s-gone")
        };
        assert_eq!(digest(&env.loc, &empty), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_child_that_answers_gives_an_ok_record() {
        let tmp = tempdir();
        let fake = script(
            &tmp,
            "cat >/dev/null\nprintf '  Fixed the login\\nredirect loop.\\n'\n",
        );
        let env = env(&tmp, fake, TIMEOUT);
        let record = summarize(&env, &ended("s-ok"), true, at("2026-12-01T10:05:00Z"));
        assert_eq!(record.status, SummaryStatus::Ok);
        assert_eq!(
            record.summary.as_deref(),
            Some("Fixed the login redirect loop.")
        );
        assert_eq!(record.generated_at, "2026-12-01T10:05:00Z");
        assert_eq!(record.session_id, "s-ok");
        let left: Vec<_> = std::fs::read_dir(tmp.join("tmp")).unwrap().collect();
        assert!(left.is_empty(), "the empty work dir is removed: {left:?}");
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_child_that_fails_or_hangs_gives_a_failed_record() {
        let tmp = tempdir();
        let failing = env(&tmp, script(&tmp, "exit 3\n"), TIMEOUT);
        let record = summarize(&failing, &ended("s-fail"), true, clock::now());
        assert_eq!(record.status, SummaryStatus::Failed);
        assert_eq!(record.summary, None);
        assert!(
            record.error.as_deref().unwrap().contains("exited"),
            "{record:?}"
        );

        let hanging = env(
            &tmp,
            script(&tmp, "sleep 20\necho late\n"),
            Duration::from_millis(300),
        );
        let started = Instant::now();
        let record = summarize(&hanging, &ended("s-hang"), true, clock::now());
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!(record.status, SummaryStatus::Failed);
        assert!(
            record.error.as_deref().unwrap().contains("timed out"),
            "{record:?}"
        );
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_persistence_flag_follows_the_help_text() {
        let tmp = tempdir();
        let with = env(
            &tmp,
            script(&tmp, "echo '  --no-session-persistence  Do not save'\n"),
            TIMEOUT,
        );
        assert!(drops_persistence(&with));
        let without = env(&tmp, script(&tmp, "echo '  --print'\n"), TIMEOUT);
        assert!(!drops_persistence(&without));
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    fn tempdir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("horch-summ-{}", crate::ids::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("tmp")).unwrap();
        dir
    }
}
