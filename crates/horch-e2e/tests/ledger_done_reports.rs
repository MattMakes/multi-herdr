#![cfg(unix)]

use std::io::Write;
use std::process::{Command, Output, Stdio};

use horch_core::messaging::mail::Mail;
use horch_e2e::harness::{fixtures, wait_for, Harness};
use serde_json::Value;

use crate::taskledger::support::{
    claimed_with_commit, commit_file, finish_json, finish_world, json_of, ok, ok_as, queue,
    spawn_args, text, CLEAN,
};

const WORKSPACE: &str = "w1";
const SUMMARY: &str = "the parser reads empty input";

struct PaneWorker {
    worker: String,
    role: String,
    record: String,
    pane: String,
}

impl PaneWorker {
    fn spawn(h: &Harness, persona: &str) -> Self {
        ok(h, &spawn_args("w1:p1", &[persona]));
        wait_for("the spawned worker to start", || {
            json_of(h, &["ledger", "status", "--json"])["workers"]
                .as_array()?
                .iter()
                .map(|w| &w["worker"])
                .find(|w| w["agent_started"].is_i64())
                .and_then(Self::of_row)
        })
    }

    fn of_row(row: &Value) -> Option<Self> {
        let field = |name: &str| row[name].as_str().map(str::to_string);
        Some(Self {
            worker: field("worker_id")?,
            role: field("role")?,
            record: field("legacy_record_id")?,
            pane: field("pane_id")?,
        })
    }

    fn command(&self, h: &Harness, args: &[&str]) -> Command {
        let mut command = h.horch(args);
        command
            .env("HORCH_WORKER_ID", &self.worker)
            .env("HORCH_ROLE", &self.role)
            .env("HORCH_RECORD_ID", &self.record)
            .env("HERDR_PANE_ID", &self.pane);
        command
    }

    fn run(&self, h: &Harness, args: &[&str]) -> Output {
        self.command(h, args).output().unwrap()
    }

    fn done_reports(&self, h: &Harness) -> Vec<String> {
        let start = format!("[{}] DONE: ", self.role);
        Mail::under(&h.state, WORKSPACE)
            .pending()
            .unwrap()
            .into_iter()
            .map(|mail| mail.text)
            .filter(|line| line.starts_with(&start))
            .collect()
    }

    fn report(&self, body: &str) -> String {
        format!("[{}] DONE: {body}", self.role)
    }
}

fn fleet_with_orchestrator(name: &str) -> Harness {
    let mut h = finish_world(name);
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", WORKSPACE);
    h.set("HORCH_FAKE_SCENARIO", "exec,stay");
    h.set("HORCH_STOP_GRACE_MS", "2000");
    h.set("HORCH_FAULT", "done-push-budget-ms:2000");
    let mut create = Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let created = create
        .args(["workspace", "create", "--label", name])
        .output()
        .unwrap();
    assert!(created.status.success(), "{}", text(&created));
    h
}

fn worker_with_landed_task(h: &Harness) -> PaneWorker {
    ok(
        h,
        &["ledger", "run", "new", "alpha", "--steps", "land,cleanup"],
    );
    queue(h, "01-a", "codex-terra", &["--check", "true"]);
    let worker = PaneWorker::spawn(h, "codex-terra");
    ok_as(h, &worker.worker, &["ledger", "claim"]);
    let made = ok_as(h, &worker.worker, &["ledger", "worktree", "new", "parser"]);
    let path = made.lines().find_map(|l| l.strip_prefix("path: ")).unwrap();
    commit_file(h, path.as_ref(), "parser.txt");
    let (code, report) = finish_json(h, &worker.worker);
    assert_eq!(code, Some(0), "{report}");
    worker
}

#[test]
fn ledger_done_of_a_pane_worker_sends_1_report_with_its_task_number() {
    let h = fleet_with_orchestrator("ldone-report");
    let worker = worker_with_landed_task(&h);

    let first = worker.run(&h, &["ledger", "done", SUMMARY]);
    assert!(first.status.success(), "{}", text(&first));
    let report = worker.report(&format!("T-1: {SUMMARY}"));
    assert_eq!(
        worker.done_reports(&h),
        [report.clone()],
        "{}",
        text(&first)
    );

    let again = worker.run(&h, &["ledger", "done", SUMMARY]);
    assert!(again.status.success(), "{}", text(&again));
    assert_eq!(worker.done_reports(&h), [report], "{}", text(&again));
}

#[test]
fn ledger_done_that_stopped_before_its_report_sends_it_when_it_runs_again() {
    let h = fleet_with_orchestrator("ldone-stopped");
    let worker = worker_with_landed_task(&h);
    let pending = h.state.join(format!("mail/{WORKSPACE}/pending"));
    let aside = h.root.join("pending-aside");
    std::fs::create_dir_all(&pending).unwrap();
    std::fs::rename(&pending, &aside).unwrap();
    std::fs::write(&pending, "").unwrap();

    let stopped = worker.run(&h, &["ledger", "done", SUMMARY]);
    assert!(!stopped.status.success(), "{}", text(&stopped));
    let shown = json_of(&h, &["ledger", "show", "T-1", "--json"]);
    assert_eq!(shown["task"]["status"], "done", "{shown}");

    std::fs::remove_file(&pending).unwrap();
    std::fs::rename(&aside, &pending).unwrap();
    assert!(worker.done_reports(&h).is_empty());
    let report = worker.report(&format!("T-1: {SUMMARY}"));
    for _ in 0..2 {
        let again = worker.run(&h, &["ledger", "done", SUMMARY]);
        assert!(again.status.success(), "{}", text(&again));
        assert_eq!(
            worker.done_reports(&h),
            [report.clone()],
            "{}",
            text(&again)
        );
    }
}

#[test]
fn a_long_ledger_done_summary_is_reported_as_a_line_that_names_its_file() {
    let h = fleet_with_orchestrator("ldone-long");
    let worker = worker_with_landed_task(&h);
    let summary = "word ".repeat(400) + "end";

    let done = worker.run(&h, &["ledger", "done", &summary]);
    assert!(done.status.success(), "{}", text(&done));
    let reports = worker.done_reports(&h);
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert!(reports[0].starts_with(&worker.report("T-1: word word")));
    assert!(reports[0].chars().count() < summary.len(), "{reports:?}");
    let (_, file) = reports[0].rsplit_once("Read the full text in ").unwrap();
    let full = std::fs::read_to_string(file.trim_end_matches(']')).unwrap();
    assert!(full.contains(&worker.report(&format!("T-1: {summary}"))));
}

#[test]
fn ledger_done_with_the_findings_of_a_reviewer_sends_1_report() {
    let h = fleet_with_orchestrator("ldone-reviewer");
    let (author, _) = claimed_with_commit(&h, "code-sweep", None, "lib.rs");
    let (_, stopped) = finish_json(&h, &author);
    assert_eq!(stopped["stopped_at"], "code-sweep", "{stopped}");
    let reviewer = PaneWorker::spawn(&h, "codex-reviewer");
    let claim = ok_as(&h, &reviewer.worker, &["ledger", "claim", "--json"]);
    let claim: Value = serde_json::from_str(&claim).unwrap();
    let counts = "Critical 0, Important 0, Minor 0";

    let mut done = reviewer
        .command(&h, &["ledger", "done", "--findings", counts])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut findings = done.stdin.take().unwrap();
    findings.write_all(CLEAN.as_bytes()).unwrap();
    drop(findings);
    let done = done.wait_with_output().unwrap();
    assert!(done.status.success(), "{}", text(&done));
    let report = reviewer.report(&format!("T-{}: {counts}", claim["task"]["seq"]));
    assert_eq!(reviewer.done_reports(&h), [report], "{}", text(&done));
}

#[test]
fn horch_done_of_a_pane_worker_with_no_task_sends_1_report() {
    let h = fleet_with_orchestrator("done-no-task");
    ok(&h, &["ledger", "run", "new", "alpha"]);
    queue(&h, "01-a", "codex-terra", &["--check", "true"]);
    let worker = PaneWorker::spawn(&h, "codex-terra");

    for _ in 0..2 {
        let done = worker.run(&h, &["done", SUMMARY]);
        assert!(done.status.success(), "{}", text(&done));
        assert_eq!(
            worker.done_reports(&h),
            [worker.report(SUMMARY)],
            "{}",
            text(&done)
        );
    }
}
