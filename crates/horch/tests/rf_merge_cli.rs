#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use horch_core::messaging::mail::Mail;
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::tasks::{self, NewTask, Task};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;
use serde_json::{json, Value};

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const MERGE_COMMIT: &str = "00000000000000000000000000000000000merge";
const WORKSPACE: &str = "w1";

const FAKE_GH: &str = r#"#!/bin/sh
dir=$(dirname "$0")
echo "$*" >> "$dir/gh.args"
case "$*" in
  "pr merge"*)
    [ -f "$dir/merge-fails" ] && { echo "merge refused by GitHub" >&2; exit 1; }
    [ -f "$dir/merge-queued" ] || touch "$dir/merged"
    ;;
  *mergeCommit*)
    if [ -f "$dir/merged" ]; then cat "$dir/after.json"; else echo '{"state":"OPEN","mergeCommit":null}'; fi
    ;;
  *) cat "$dir/pr.json" ;;
esac
"#;

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let world = World { _tmp: tmp, root };
        std::fs::create_dir_all(world.project()).unwrap();
        std::fs::create_dir_all(world.root.join("bin")).unwrap();
        world.git(&["init", "-q", "-b", "main"]);
        world.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        let origin = world.root.join("origin.git");
        world.git(&["init", "-q", "--bare", origin.to_str().unwrap()]);
        world.git(&["remote", "add", "origin", origin.to_str().unwrap()]);
        let gh = world.root.join("bin/gh");
        std::fs::write(&gh, FAKE_GH).unwrap();
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        let after = json!({"state": "MERGED", "mergeCommit": {"oid": MERGE_COMMIT}});
        std::fs::write(world.root.join("bin/after.json"), after.to_string()).unwrap();
        world
    }

    fn ready_to_merge(method: Option<&str>) -> World {
        let world = World::new();
        let mut env = vec![("HORCH_AUTO_MERGE", "1")];
        env.extend(method.map(|m| ("HORCH_MERGE_METHOD", m)));
        world.new_run(&env, &[]);
        world.land_work();
        world.set_pr(|_| {});
        world
    }

    fn land_work(&self) {
        self.git(&["checkout", "-q", "fleet/board"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "work"]);
        self.git(&["checkout", "-q", "main"]);
        let mut store = self.store();
        let run = self.run_row();
        let task = store
            .immediate(|tx| {
                runs::set_pr(tx, &run.run_id, 7, "https://example.invalid/pull/7")?;
                let new = NewTask::work("alpha", "tickets/alpha.md", "dev");
                tasks::add(tx, &run, &new, Actor::Orchestrator)
            })
            .unwrap();
        self.sql(
            "UPDATE tasks SET status = 'done' WHERE task_id = ?1",
            &[&task.task_id],
        );
        self.sql(
            "INSERT INTO run_gates (run_id, tip_sha, command, exit_code, started_at)
             VALUES (?1, ?2, 'true', 0, 'now')",
            &[&run.run_id, &self.tip()],
        );
    }

    fn set_pr(&self, change: impl FnOnce(&mut Value)) {
        let mut pr = json!({
            "headRefOid": self.tip(),
            "state": "OPEN",
            "isDraft": false,
            "mergeable": "MERGEABLE",
            "mergeStateStatus": "CLEAN",
            "statusCheckRollup": [
                {"__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "SUCCESS"},
                {"__typename": "StatusContext", "context": "lint", "state": "SUCCESS"}
            ]
        });
        change(&mut pr);
        std::fs::write(self.root.join("bin/pr.json"), pr.to_string()).unwrap();
    }

    fn project(&self) -> PathBuf {
        self.root.join("proj")
    }

    fn store(&self) -> Store {
        Store::open(&self.root.join("ledger.sqlite3")).unwrap()
    }

    fn sql(&self, sql: &str, args: &[&str]) {
        self.store()
            .conn()
            .execute(sql, rusqlite::params_from_iter(args))
            .unwrap();
    }

    fn texts(&self, sql: &str) -> Vec<String> {
        let store = self.store();
        let mut stmt = store.conn().prepare(sql).unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    fn run_row(&self) -> Run {
        runs::of_project(self.store().conn(), &self.project())
            .unwrap()
            .remove(0)
    }

    fn task(&self) -> Task {
        tasks::of_run(self.store().conn(), &self.run_row().run_id)
            .unwrap()
            .remove(0)
    }

    fn worker(&self) -> String {
        let new = NewWorker {
            run_id: self.run_row().run_id,
            persona: "dev".into(),
            role: Some("dev-1".into()),
            workspace_id: Some(WORKSPACE.into()),
            ..Default::default()
        };
        workers::insert(self.store().conn(), &new).unwrap()
    }

    fn tip(&self) -> String {
        self.git(&["rev-parse", "fleet/board"])
    }

    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", err_of(&out));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn horch(&self, env: &[(&str, &str)], args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_PROJECT_DIR", self.project())
            .env("HORCH_LEDGER_DB", self.root.join("ledger.sqlite3"))
            .env("HORCH_GH_BIN", self.root.join("bin/gh"))
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1")
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn new_run(&self, env: &[(&str, &str)], flags: &[&str]) {
        let mut args = vec!["ledger", "run", "new", "board"];
        args.extend(flags);
        let out = self.horch(env, &args);
        assert!(out.status.success(), "{}", err_of(&out));
    }

    fn merge(&self, flags: &[&str]) -> Output {
        let mut args = vec!["ledger", "run", "merge", "--run", "board"];
        args.extend(flags);
        self.horch(&[], &args)
    }

    fn close(&self) -> Output {
        self.horch(
            &[],
            &[
                "ledger",
                "run",
                "close",
                "--run",
                "board",
                "--abandon",
                "over",
            ],
        )
    }

    fn gh_calls(&self) -> String {
        std::fs::read_to_string(self.root.join("bin/gh.args")).unwrap_or_default()
    }

    fn outcomes(&self) -> Vec<String> {
        self.texts("SELECT outcome FROM run_merges ORDER BY merge_id")
    }

    fn sweep(&self, finding: &str) -> PathBuf {
        let task = self.task();
        let round = self.root.join("reviews/round-1");
        std::fs::create_dir_all(&round).unwrap();
        let findings = round.join("bug-hunter-findings.md");
        std::fs::write(&findings, finding).unwrap();
        let evidence = self.root.join("evidence").join(&task.task_id);
        std::fs::create_dir_all(&evidence).unwrap();
        let key = horch_core::taskledger::finish::codesweep::finding_key(
            "bug-hunter",
            "a.rs:3 off by one",
        );
        let state = json!({
            "round": 1, "tree": "t", "dir": round,
            "reviews": [["b", "review-task", findings]],
            "ids": {key: "F1"}, "last_id": 1
        });
        std::fs::write(evidence.join("code-sweep-state.json"), state.to_string()).unwrap();
        round
    }
}

fn err_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn json_of(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", err_of(out)))
}

fn false_conditions(report: &Value) -> Vec<String> {
    report["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["ok"] == false)
        .map(|c| c["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_run_of_a_default_fleet_refuses_the_merge() {
    let w = World::new();
    w.new_run(&[("HORCH_MERGE_METHOD", "rebase")], &[]);
    assert_eq!(w.run_row().merge_method, None);
    let out = w.merge(&[]);
    assert!(!out.status.success());
    let err = err_of(&out);
    assert!(err.contains("auto-merge is off"), "{err}");
    assert!(err.contains("the operator merges"), "{err}");
    assert_eq!(w.gh_calls(), "");
}

#[test]
fn a_local_only_run_of_an_auto_merge_fleet_refuses_the_merge() {
    let w = World::new();
    w.new_run(&[("HORCH_AUTO_MERGE", "1")], &["--no-push"]);
    assert!(!w.run_row().auto_merge);
    let out = w.merge(&[]);
    assert!(!out.status.success());
    let err = err_of(&out);
    assert!(err.contains("horch ledger run close"), "{err}");
    assert_eq!(w.gh_calls(), "");
}

#[test]
fn run_new_refuses_a_merge_method_that_gh_does_not_have() {
    let w = World::new();
    let env = [("HORCH_AUTO_MERGE", "1"), ("HORCH_MERGE_METHOD", "octopus")];
    let out = w.horch(&env, &["ledger", "run", "new", "board"]);
    assert!(!out.status.success());
    assert!(err_of(&out).contains("octopus"), "{}", err_of(&out));
    assert_eq!(w.git(&["branch", "--list", "fleet/board"]), "");
}

#[test]
fn a_run_that_passes_every_condition_is_merged_with_its_method_and_recorded() {
    for (method, flag) in [(None, "--squash"), (Some("rebase"), "--rebase")] {
        let w = World::ready_to_merge(method);
        let out = w.merge(&[]);
        assert!(out.status.success(), "{}", err_of(&out));
        let call = format!("pr merge 7 {flag} --match-head-commit {}", w.tip());
        assert!(w.gh_calls().contains(&call), "{}", w.gh_calls());
        assert_eq!(w.outcomes(), ["merged"]);
        assert_eq!(
            w.texts("SELECT merge_commit || ' ' || pr_tip_sha || ' ' || pr_number FROM run_merges"),
            [format!("{MERGE_COMMIT} {} 7", w.tip())]
        );
        let run = w.run_row();
        assert_eq!(run.pr_merge_commit.as_deref(), Some(MERGE_COMMIT));
        assert!(run.pr_merged_at.is_some());
        let events = w.texts("SELECT actor || ': ' || text FROM events WHERE kind = 'pr_merged'");
        assert_eq!(events.len(), 1);
        assert!(events[0].starts_with("horch: PR #7"), "{events:?}");
        assert!(events[0].contains(MERGE_COMMIT), "{events:?}");
    }
}

fn ask_in_events(w: &World) {
    w.sql(
        "INSERT INTO events (at, run_id, actor, kind, text, mail_id)
         VALUES ('now', ?1, 'worker', 'question', 'QUESTION: which?', 'abcd1234')",
        &[&w.run_row().run_id],
    );
}

fn answer_in_events(w: &World) {
    w.sql(
        "INSERT INTO events (at, run_id, actor, kind, text, mail_id)
         VALUES ('now', ?1, 'orchestrator', 'answered', 'that', 'abcd1234')",
        &[&w.run_row().run_id],
    );
}

fn ask_in_mail(w: &World) {
    w.worker();
    let text = "[dev-1] QUESTION: which?";
    Mail::under(&w.root.join("state"), WORKSPACE)
        .enqueue_with_questions("dev-1", text, text)
        .unwrap();
}

fn wait_on_a_question(w: &World) {
    let worker = w.worker();
    workers::set_wait(w.store().conn(), &worker, "question", "which?", &[], 600).unwrap();
}

fn hold(w: &World, reason: &str) {
    w.sql(
        "UPDATE tasks SET status = 'queued', held_reason = ?1",
        &[reason],
    );
}

type Break = fn(&World);

const BREAKS: &[(&str, &str, Break)] = &[
    ("run_gate_green", "no gate", |w| {
        w.sql("DELETE FROM run_gates", &[])
    }),
    ("run_gate_green", "exit 3", |w| {
        w.sql("UPDATE run_gates SET exit_code = 3", &[])
    }),
    ("run_gate_green", "is at", |w| {
        w.set_pr(|pr| pr["headRefOid"] = json!("feedface"))
    }),
    ("ci_green", "no CI checks reported on PR tip", |w| {
        w.set_pr(|pr| pr["statusCheckRollup"] = json!([]))
    }),
    ("ci_green", "lint: PENDING", |w| {
        w.set_pr(|pr| pr["statusCheckRollup"][1]["state"] = json!("PENDING"))
    }),
    ("pr_mergeable", "CONFLICTING", |w| {
        w.set_pr(|pr| pr["mergeable"] = json!("CONFLICTING"))
    }),
    ("no_open_question", "abcd1234", ask_in_events),
    ("no_open_question", "dev-1", ask_in_mail),
    ("no_open_question", "dev-1", wait_on_a_question),
    ("no_held_task", "operator: wait", |w| {
        hold(w, "operator: wait")
    }),
    ("no_held_task", "gate: ship?", |w| hold(w, "gate: ship?")),
    ("no_unanswered_important_finding", "F1", |w| {
        w.sweep("## Important\n- a.rs:3 off by one\n");
    }),
];

#[test]
fn each_condition_that_is_false_alone_blocks_the_merge() {
    for (name, detail, break_it) in BREAKS {
        let w = World::ready_to_merge(None);
        break_it(&w);
        let out = w.merge(&["--json"]);
        assert!(!out.status.success(), "{name} {detail}");
        let report = json_of(&out);
        assert_eq!(false_conditions(&report), [*name], "{report}");
        assert!(report.to_string().contains(detail), "{detail}: {report}");
        assert!(!w.gh_calls().contains("pr merge"), "{name} {detail}");
        assert_eq!(w.outcomes(), ["blocked"], "{name} {detail}");
        let notes = w.texts("SELECT text FROM events WHERE kind = 'note' AND actor = 'horch'");
        assert!(notes.iter().any(|n| n.contains(name)), "{notes:?}");
        assert_eq!(w.run_row().pr_merged_at, None);
    }
}

#[test]
fn a_blocked_merge_names_every_false_condition_as_text() {
    let w = World::ready_to_merge(None);
    ask_in_events(&w);
    hold(&w, "operator: wait");
    let out = w.merge(&[]);
    assert!(!out.status.success());
    let err = err_of(&out);
    assert!(err.contains("no_open_question: "), "{err}");
    assert!(err.contains("no_held_task: "), "{err}");
    assert!(!err.contains("ci_green"), "{err}");
}

#[test]
fn an_answered_question_does_not_block() {
    let w = World::ready_to_merge(None);
    ask_in_events(&w);
    answer_in_events(&w);
    let out = w.merge(&["--dry-run"]);
    assert!(out.status.success(), "{}", err_of(&out));
}

#[test]
fn a_released_hold_does_not_block() {
    let w = World::ready_to_merge(None);
    w.sql(
        "INSERT INTO events (at, run_id, actor, kind, text)
         VALUES ('now', ?1, 'horch', 'blocked', 'T-1 is held for the operator')",
        &[&w.run_row().run_id],
    );
    let out = w.merge(&["--dry-run"]);
    assert!(out.status.success(), "{}", err_of(&out));
}

fn answer_finding(round: &Path) {
    std::fs::write(round.join("answers.md"), "F1: the caller clamps it\n").unwrap();
}

fn waive_finding(w: &World) {
    let path = w
        .root
        .join("evidence")
        .join(w.task().task_id)
        .join("code-sweep-waivers.json");
    let waivers = json!([{"round": 1, "id": "F1", "reason": "accepted risk"}]);
    std::fs::write(path, waivers.to_string()).unwrap();
}

#[test]
fn an_answer_settles_an_important_finding_and_only_a_waiver_settles_a_critical_one() {
    let w = World::ready_to_merge(None);
    let round = w.sweep("## Important\n- a.rs:3 off by one\n");
    answer_finding(&round);
    assert!(w.merge(&["--dry-run"]).status.success());

    let round = w.sweep("## Critical\n- a.rs:3 off by one\n");
    answer_finding(&round);
    assert!(!w.merge(&["--dry-run"]).status.success());
    waive_finding(&w);
    assert!(w.merge(&["--dry-run"]).status.success());
}

#[test]
fn an_answer_that_a_reviewer_rejected_does_not_settle_its_finding() {
    let w = World::ready_to_merge(None);
    let round = w.sweep(
        "## Important\n- F1 a.rs:3 off by one\n## Answers\n- F1 rejected: nothing clamps it\n",
    );
    answer_finding(&round);
    let second = w.root.join("reviews/round-2");
    std::fs::create_dir_all(&second).unwrap();
    answer_finding(&second);
    let path = w
        .root
        .join("evidence")
        .join(w.task().task_id)
        .join("code-sweep-state.json");
    let mut state: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    state["round"] = json!(2);
    state["dir"] = json!(second);
    std::fs::write(&path, state.to_string()).unwrap();
    assert!(!w.merge(&["--dry-run"]).status.success());

    std::fs::write(second.join("answers.md"), "F1: fixed in abc123\n").unwrap();
    assert!(w.merge(&["--dry-run"]).status.success());
}

#[test]
fn lost_code_sweep_records_block_the_merge() {
    let w = World::ready_to_merge(None);
    let round = w.sweep("## Minor\n- a.rs:3 name\n");
    std::fs::remove_file(round.join("bug-hunter-findings.md")).unwrap();
    let report = json_of(&w.merge(&["--json"]));
    assert_eq!(
        false_conditions(&report),
        ["no_unanswered_important_finding"]
    );

    let w = World::ready_to_merge(None);
    let worker = w.worker();
    w.sql(
        "INSERT INTO task_steps (task_id, worker_id, seq, name, status)
         VALUES (?1, ?2, 3, 'code-sweep', 'passed')",
        &[&w.task().task_id, &worker],
    );
    let report = json_of(&w.merge(&["--json"]));
    assert_eq!(
        false_conditions(&report),
        ["no_unanswered_important_finding"]
    );
}

#[test]
fn a_dry_run_reports_and_records_and_merges_nothing() {
    let w = World::ready_to_merge(None);
    let out = w.merge(&["--dry-run", "--json"]);
    assert!(out.status.success(), "{}", err_of(&out));
    let report = json_of(&out);
    assert_eq!(report["outcome"], "dry_run_ready");
    assert_eq!(report["conditions"].as_array().unwrap().len(), 6);
    w.set_pr(|pr| pr["isDraft"] = json!(true));
    assert!(!w.merge(&["--dry-run"]).status.success());
    assert_eq!(w.outcomes(), ["dry_run_ready", "dry_run_blocked"]);
    assert!(!w.gh_calls().contains("pr merge"));
    assert_eq!(w.run_row().pr_merged_at, None);
}

#[test]
fn a_merge_that_github_refuses_or_only_queues_is_recorded_as_failed() {
    for (switch, reason) in [
        ("merge-fails", "merge refused by GitHub"),
        ("merge-queued", "OPEN"),
    ] {
        let w = World::ready_to_merge(None);
        std::fs::write(w.root.join("bin").join(switch), "").unwrap();
        let out = w.merge(&[]);
        assert!(!out.status.success(), "{switch}");
        assert!(err_of(&out).contains(reason), "{}", err_of(&out));
        assert_eq!(w.outcomes(), ["failed"]);
        assert_eq!(w.run_row().pr_merged_at, None);
        assert!(w
            .texts("SELECT text FROM events WHERE kind = 'pr_merged'")
            .is_empty());
    }
}

fn write_decisions(w: &World, text: &str) -> PathBuf {
    let path = w.project().join("ai_docs/plans/board/decisions.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

fn decisions_rows(w: &World) -> Vec<String> {
    w.texts(
        "SELECT original_path || '|' || coalesce(evidence_path, '') FROM run_files
         WHERE kind = 'decisions' ORDER BY rowid",
    )
}

#[test]
fn run_close_keeps_a_copy_of_the_decisions_file() {
    let w = World::new();
    w.new_run(&[], &["--no-push"]);
    let source = write_decisions(&w, "Decision 1\n");
    let out = w.close();
    assert!(out.status.success(), "{}", err_of(&out));
    let copy = w
        .root
        .join("evidence")
        .join(format!("run-{}", w.run_row().run_id))
        .join("decisions.md");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "Decision 1\n");
    assert_eq!(
        decisions_rows(&w),
        [format!("{}|{}", source.display(), copy.display())]
    );
}

#[test]
fn run_close_records_the_decisions_file_only_when_it_changed() {
    let sha = "a3ef7bc9b6bb0a5b8c8e3d0f5a4d1ac0";
    for (recorded, rows) in [(None, 1), (Some(sha), 2)] {
        let w = World::new();
        w.new_run(&[], &["--no-push"]);
        write_decisions(&w, "abc");
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        w.sql(
            "INSERT INTO run_files (file_id, run_id, kind, original_path, evidence_path, sha256, recorded_at)
             VALUES ('f', ?1, 'decisions', '/a', '/e', ?2, 'now')",
            &[&w.run_row().run_id, recorded.unwrap_or(abc)],
        );
        assert!(w.close().status.success());
        assert_eq!(decisions_rows(&w).len(), rows, "{recorded:?}");
    }
}

#[test]
fn run_close_works_without_a_decisions_file() {
    let w = World::new();
    w.new_run(&[], &["--no-push"]);
    let out = w.close();
    assert!(out.status.success(), "{}", err_of(&out));
    assert!(decisions_rows(&w).is_empty());
}

#[test]
fn a_merge_moves_the_run_from_waiting_for_the_merge_to_finished() {
    let w = World::ready_to_merge(None);
    w.sql(
        "UPDATE run_states SET ended_at = started_at WHERE ended_at IS NULL",
        &[],
    );
    w.sql(
        "INSERT INTO run_states (run_id, state, item_kind, item_ref, started_at)
         VALUES (?1, 'waiting_on_orchestrator', 'auto_merge', 'PR #7', ?2)",
        &[&w.run_row().run_id, &w.run_row().started_at],
    );
    let open = "SELECT state FROM run_states WHERE ended_at IS NULL";
    assert!(w.merge(&["--dry-run"]).status.success());
    assert_eq!(w.texts(open), ["waiting_on_orchestrator"]);
    let out = w.merge(&[]);
    assert!(out.status.success(), "{}", err_of(&out));
    assert_eq!(w.texts(open), ["finished_but_not_closed"]);
}
