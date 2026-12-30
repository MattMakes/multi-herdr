#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use horch_core::compaction::policy::{handoff_path, EVENT_REQUESTED};
use horch_core::execution::store::{ExecutionStore, STATE_DB};
use horch_core::messaging::mail::Mail;
use horch_core::messaging::mailbox::Mailbox;

const WORKSPACE: &str = "w1";
const ROLE: &str = "sonnet-1";
const RECORD: &str = "rec-s1";
const SESSION: &str = "11111111-1111-4111-8111-111111111111";
const TOKENS_OVER: u64 = 459_196;
const TOKENS_AFTER: u64 = 190_341;
const JOB_WAIT: Duration = Duration::from_secs(120);

struct World {
    tmp: tempfile::TempDir,
    _no_courier: std::fs::File,
}

impl World {
    fn with_an_asked_worker_over_its_threshold() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        std::fs::create_dir_all(tmp.path().join("proj")).unwrap();
        write_herdr(tmp.path());
        let mailbox = Mailbox::under(&state, WORKSPACE);
        std::fs::create_dir_all(mailbox.dir()).unwrap();
        mailbox.register_role("orchestrator", "w1:p1").unwrap();
        mailbox.register_role(ROLE, "w1:p2").unwrap();
        let w = World {
            _no_courier: held_courier_lock(&state),
            tmp,
        };
        w.write_settings();
        w.write_record();
        w.response(120, TOKENS_OVER);
        w.pane_is("idle");
        w
    }

    fn path(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }

    fn write_settings(&self) {
        std::fs::create_dir_all(self.path("home/.claude/projects/-fixture")).unwrap();
        std::fs::write(
            self.path("home/.claude/settings.json"),
            r#"{"env":{"CLAUDE_CODE_AUTO_COMPACT_WINDOW":"500000"}}"#,
        )
        .unwrap();
    }

    fn write_record(&self) {
        let project = self.path("proj");
        let record = serde_json::json!([{
            "record_id": RECORD, "session_id": SESSION, "agent": "claude", "tier": "sonnet",
            "model": "sonnet", "role": ROLE, "status": "working", "task": "work",
            "history": [
                {"at": ago(600), "event": "spawned", "text": "work"},
                {"at": ago(60), "event": EVENT_REQUESTED, "text": "tokens 459196 threshold 300000"},
            ],
            "created_at": ago(600), "updated_at": ago(60),
            "project": project, "workspace_id": WORKSPACE
        }]);
        let store = ExecutionStore::in_db(
            &self.path("state"),
            &self.path("state").join(STATE_DB),
            project.to_str().unwrap(),
        );
        store
            .update(|records| {
                *records = serde_json::from_value(record)?;
                Ok(())
            })
            .unwrap();
    }

    fn transcribe(&self, line: serde_json::Value) {
        let path = self.path(&format!("home/.claude/projects/-fixture/{SESSION}.jsonl"));
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        writeln!(file, "{line}").unwrap();
    }

    fn response(&self, seconds_ago: i64, tokens: u64) {
        self.transcribe(serde_json::json!({
            "type": "assistant", "timestamp": ago(seconds_ago), "sessionId": SESSION,
            "message": {
                "id": format!("msg_{tokens}"), "model": "claude-opus-5-5", "role": "assistant",
                "usage": {"input_tokens": tokens, "output_tokens": 0}
            }
        }));
    }

    fn harness_compacts(&self) {
        self.transcribe(serde_json::json!({
            "type": "system", "subtype": "compact_boundary", "timestamp": ago(30),
            "compactMetadata": {"trigger": "auto", "preTokens": 466_800, "postTokens": 12_000}
        }));
        self.response(20, TOKENS_AFTER);
    }

    fn turn_ends(&self) {
        self.transcribe(serde_json::json!({
            "type": "system", "subtype": "turn_duration", "timestamp": ago(0)
        }));
    }

    fn harness_runs_the_compact_line(&self) {
        self.transcribe(serde_json::json!({
            "type": "system", "subtype": "compact_boundary", "timestamp": ago(0),
            "compactMetadata": {"trigger": "manual", "preTokens": 466_800, "postTokens": 12_000}
        }));
        self.transcribe(serde_json::json!({
            "type": "user", "timestamp": ago(0),
            "message": {"content": "<local-command-stdout>Compacted</local-command-stdout>"}
        }));
    }

    fn handoff(&self) -> PathBuf {
        handoff_path(&self.path("state"), WORKSPACE, ROLE)
    }

    fn worker_writes_its_handoff(&self) {
        std::fs::create_dir_all(self.handoff().parent().unwrap()).unwrap();
        std::fs::write(self.handoff(), "# handoff\n").unwrap();
    }

    fn worker_sends_ready(&self) {
        let line = format!("[{ROLE}] NOTE: COMPACT-READY {}", self.handoff().display());
        self.horch(Some(RECORD), &["tell", "orchestrator", &line]);
    }

    fn pane_is(&self, status: &str) {
        std::fs::write(self.path("status"), status).unwrap();
    }

    fn horch(&self, record: Option<&str>, args: &[&str]) -> String {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_horch"));
        cmd.args(args)
            .current_dir(self.path("proj"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.path("home"))
            .env("HORCH_STATE_DIR", self.path("state"))
            .env("HORCH_LEDGER_DB", self.path("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.path("proj"))
            .env("HORCH_HERDR_BIN", self.path("herdr"))
            .env(
                "HORCH_CLAUDE_MANAGED_SETTINGS",
                self.path("managed-settings.json"),
            )
            .env("HORCH_WORKSPACE_ID", WORKSPACE)
            .env("HORCH_TELL_GRACE_MS", "0")
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1")
            .stdin(Stdio::null());
        if let Some(record) = record {
            cmd.env("HORCH_ROLE", ROLE).env("HORCH_RECORD_ID", record);
        }
        let out = cmd.output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "horch {args:?}: {stderr}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn typed_to_worker(&self) -> Vec<String> {
        std::fs::read_to_string(self.path("typed.w1:p2"))
            .unwrap_or_default()
            .lines()
            .map(Into::into)
            .collect()
    }

    fn job_dir(&self) -> PathBuf {
        horch_core::compaction::jobfile::job_dir(&self.path("state"), WORKSPACE, ROLE)
    }

    fn job_is_running(&self) -> bool {
        self.job_dir().join("job.json").exists()
    }

    fn job_log(&self) -> String {
        std::fs::read_to_string(self.job_dir().join("job.log")).unwrap_or_default()
    }

    fn wait_for_the_job(&self) {
        let until = Instant::now() + JOB_WAIT;
        while self.job_is_running() {
            assert!(Instant::now() < until, "{}", self.job_log());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn wait_for_typed_lines(&self, count: usize) {
        let until = Instant::now() + JOB_WAIT;
        while self.typed_to_worker().len() < count {
            assert!(Instant::now() < until, "{}", self.job_log());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn assert_only_the_resume_line_was_typed(&self) {
        let resume = format!(
            "NOTE: Compaction is complete. Read {} now. Then continue your task from its next \
             step. Do not repeat finished steps.",
            self.handoff().display()
        );
        assert_eq!(self.typed_to_worker(), [resume], "{}", self.job_log());
    }

    fn reports(&self) -> Vec<String> {
        Mail::under(&self.path("state"), WORKSPACE)
            .pending()
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect()
    }
}

fn ago(seconds: i64) -> String {
    let at = horch_core::clock::now() - horch_core::clock::civil::TimeDelta::seconds(seconds);
    horch_core::clock::stamp(at)
}

fn write_herdr(root: &Path) {
    let path = root.join("herdr");
    let script = format!(
        "#!/bin/sh\n\
         case \"$1 $2\" in\n\
         'warm ') ;;\n\
         'pane get') echo \"{{\\\"result\\\":{{\\\"pane\\\":{{\\\"pane_id\\\":\\\"$3\\\",\\\"workspace_id\\\":\\\"w1\\\",\\\"agent\\\":\\\"claude\\\",\\\"agent_status\\\":\\\"$(cat '{root}/status')\\\"}}}}}}\" ;;\n\
         'agent prompt') printf '%s\\n' \"$4\" >> \"{root}/typed.$3\" ;;\n\
         *) exit 1 ;;\n\
         esac\n",
        root = root.display()
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let until = Instant::now() + JOB_WAIT;
    while Command::new(&path).arg("warm").status().is_err() {
        assert!(Instant::now() < until, "warming {}", path.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn held_courier_lock(state: &Path) -> std::fs::File {
    let mail = Mail::under(state, WORKSPACE);
    mail.ensure_dir().unwrap();
    let lock = std::fs::File::create(mail.dir().join("courier.lock")).unwrap();
    lock.try_lock().unwrap();
    lock
}

#[test]
fn a_ready_line_after_a_native_compaction_gets_the_resume_line() {
    let w = World::with_an_asked_worker_over_its_threshold();
    w.harness_compacts();
    w.worker_writes_its_handoff();
    w.worker_sends_ready();
    w.wait_for_the_job();
    w.assert_only_the_resume_line_was_typed();
    let report = format!(
        "[horch] NOTE: {ROLE} compacted. Context 466800 -> {TOKENS_AFTER} tokens. Handoff: {}.",
        w.handoff().display()
    );
    assert!(w.reports().contains(&report), "{:?}", w.reports());
}

#[test]
fn the_compact_of_the_orchestrator_after_the_resume_line_types_nothing() {
    let w = World::with_an_asked_worker_over_its_threshold();
    w.harness_compacts();
    w.worker_writes_its_handoff();
    w.worker_sends_ready();
    w.wait_for_the_job();
    let said = w.horch(None, &["compact", ROLE]);
    w.wait_for_the_job();
    w.assert_only_the_resume_line_was_typed();
    assert!(said.contains("already continued"), "{said}");
}

#[test]
fn a_native_compaction_while_the_job_waits_for_idle_gets_the_resume_line() {
    let w = World::with_an_asked_worker_over_its_threshold();
    w.pane_is("working");
    w.worker_writes_its_handoff();
    w.worker_sends_ready();
    assert!(w.job_is_running(), "{}", w.job_log());
    assert!(w.typed_to_worker().is_empty());
    w.harness_compacts();
    w.pane_is("idle");
    w.wait_for_the_job();
    w.assert_only_the_resume_line_was_typed();
}

#[test]
fn a_handoff_note_after_a_native_compaction_gets_the_resume_line() {
    let w = World::with_an_asked_worker_over_its_threshold();
    w.harness_compacts();
    w.worker_writes_its_handoff();
    let note = format!("handoff: {}", w.handoff().display());
    w.horch(Some(RECORD), &["note", &note]);
    w.wait_for_the_job();
    w.assert_only_the_resume_line_was_typed();
}

#[test]
fn a_worker_with_a_background_command_is_compacted_after_its_turn() {
    let w = World::with_an_asked_worker_over_its_threshold();
    w.pane_is("working");
    w.worker_writes_its_handoff();
    w.worker_sends_ready();
    w.turn_ends();
    w.wait_for_typed_lines(1);
    w.harness_runs_the_compact_line();
    w.wait_for_typed_lines(2);
    w.response(0, TOKENS_AFTER);
    w.wait_for_the_job();
    let typed = w.typed_to_worker();
    assert!(typed[0].starts_with("/compact Keep"), "{typed:?}");
    assert!(
        typed[1].starts_with("NOTE: Compaction is complete."),
        "{typed:?}"
    );
    assert_eq!(typed.len(), 2, "{}", w.job_log());
}

#[test]
fn a_compaction_that_finds_no_stop_mails_the_worker_once_to_go_on() {
    let w = World::with_an_asked_worker_over_its_threshold();
    w.pane_is("working");
    w.worker_writes_its_handoff();
    w.horch(None, &["compact", ROLE, "--timeout", "1"]);
    w.wait_for_the_job();
    let mail: Vec<_> = Mail::for_role(&w.path("state"), WORKSPACE, ROLE)
        .pending()
        .unwrap()
        .into_iter()
        .map(|m| m.text)
        .collect();
    let line = "[horch] Your compaction failed at step wait-idle: no idle status in 1 s. \
                Do not wait for it. Go on with your task now.";
    assert_eq!(mail, [line], "{}", w.job_log());
}
