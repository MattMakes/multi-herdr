use std::path::Path;

use horch_core::clock::civil::{DateTime, Duration, Utc};
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::Store;
use horch_core::telemetry::query::run_board::query_run_board;
use horch_core::telemetry::query::run_board::types::BoardParams;
use serde_json::{json, Value};

const NOW_MIN: i64 = 600;

struct Ledger {
    dir: tempfile::TempDir,
    store: Store,
    run: Run,
}

fn at(minutes: i64) -> DateTime<Utc> {
    horch_core::clock::parse("2026-12-01T10:00:00Z").unwrap() + Duration::minutes(minutes)
}

fn stamp(minutes: i64) -> String {
    horch_core::clock::stamp(at(minutes))
}

fn ledger() -> Ledger {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let run = new_run(&mut store, "board", 0);
    Ledger { dir, store, run }
}

fn ledger_with_past_run(build: impl FnOnce(&mut Ledger, &Run)) -> Ledger {
    let mut ledger = ledger();
    let past = new_run(&mut ledger.store, "past", -2000);
    build(&mut ledger, &past);
    ledger.sql(
        "UPDATE runs SET status = 'done', ended_at = ?2 WHERE run_id = ?1",
        &[&past.run_id, &stamp(-1000)],
    );
    ledger
}

fn new_run(store: &mut Store, slug: &str, started_min: i64) -> Run {
    let run = store
        .immediate(|tx| {
            runs::create(
                tx,
                Path::new("/repo"),
                &NewRun {
                    slug: slug.into(),
                    run_branch: Some(format!("fleet/{slug}")),
                    workspace_id: Some(format!("ws-{slug}")),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    store
        .conn()
        .execute(
            "UPDATE runs SET started_at = ?2 WHERE run_id = ?1",
            rusqlite::params![run.run_id, stamp(started_min)],
        )
        .unwrap();
    run
}

impl Ledger {
    fn sql(&self, sql: &str, params: &[&dyn rusqlite::ToSql]) {
        self.store.conn().execute(sql, params).unwrap();
    }

    fn add(&mut self, title: &str, persona: &str, created_min: i64) -> String {
        let run = self.run.clone();
        self.add_in(&run, title, persona, created_min)
    }

    fn add_in(&mut self, run: &Run, title: &str, persona: &str, created_min: i64) -> String {
        let new = NewTask::work(title, &format!("tickets/{title}.md"), persona);
        let task = self
            .store
            .immediate(|tx| tasks::add(tx, run, &new, Actor::Orchestrator))
            .unwrap();
        self.sql(
            "UPDATE tasks SET created_at = ?2 WHERE task_id = ?1",
            &[&task.task_id, &stamp(created_min)],
        );
        task.task_id
    }

    fn set(&self, task: &str, assignments: &str) {
        self.sql(
            &format!("UPDATE tasks SET {assignments} WHERE task_id = ?1"),
            &[&task],
        );
    }

    fn event(&self, task: &str, kind: &str, minute: i64, text: &str) {
        self.sql(
            "INSERT INTO events (at, run_id, task_id, actor, kind, text) VALUES (?1, ?2, ?3, 'horch', ?4, ?5)",
            &[&stamp(minute), &self.run.run_id, &task, &kind, &text],
        );
    }

    fn block(&self, task: &str, blocker: &str) {
        self.sql(
            "INSERT INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
            &[&task, &blocker],
        );
    }

    fn own(&self, task: &str, path: &str) {
        self.sql(
            "INSERT INTO task_files (task_id, path, mode) VALUES (?1, ?2, 'own')",
            &[&task, &path],
        );
    }

    fn worker(&self, task: &str, claimed_min: i64, ended_min: Option<i64>) {
        let run_id: String = self
            .store
            .conn()
            .query_row("SELECT run_id FROM tasks WHERE task_id = ?1", [task], |r| {
                r.get(0)
            })
            .unwrap();
        let ended = ended_min.map(stamp);
        let status = if ended.is_some() { "done" } else { "working" };
        self.sql(
            "INSERT INTO workers (worker_id, run_id, persona, role, host, task_id, status, claimed_at, ended_at, legacy_record_id)
             VALUES (?1, ?2, 'dev', ?3, 'local', ?4, ?5, ?6, ?7, ?8)",
            &[
                &format!("w-{task}-{claimed_min}"),
                &run_id,
                &format!("dev-{task}"),
                &task,
                &status,
                &stamp(claimed_min),
                &ended,
                &format!("rec-{task}"),
            ],
        );
    }

    fn running(&self, task: &str, claimed_min: i64) {
        self.set(task, "status = 'running'");
        self.worker(task, claimed_min, None);
    }

    fn finished(&self, task: &str, claimed_min: i64, finished_min: i64) {
        self.set(
            task,
            &format!("status = 'done', finished_at = '{}'", stamp(finished_min)),
        );
        self.worker(task, claimed_min, Some(finished_min));
    }

    fn worktree(&self, task: &str, path: &str) {
        self.sql(
            "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, created_at)
             VALUES (?1, ?2, '/repo', ?3, 'b', 'fleet/board', 'open', ?4)",
            &[&format!("wt-{task}"), &task, &path, &stamp(0)],
        );
    }

    fn shared_worktree(&self, group: &str, members: &[(&str, Option<i64>)]) {
        let id = format!("wt-G-{group}");
        self.sql(
            "INSERT INTO worktrees (worktree_id, repo_root, path, branch, base, status, created_at, group_name)
             VALUES (?1, '/repo', ?2, ?3, 'fleet/board', 'open', ?4, ?5)",
            &[
                &id,
                &format!("/repo/.worktrees/G-{group}"),
                &format!("fleet/board-G-{group}"),
                &stamp(0),
                &group,
            ],
        );
        self.sql(
            "INSERT INTO worktree_modes (worktree_id, run_id, name, scratch) VALUES (?1, ?2, ?3, 0)",
            &[&id, &self.run.run_id, &group],
        );
        for (task, ready_min) in members {
            self.sql(
                "INSERT INTO worktree_group_tasks VALUES (?1, ?2, NULL, 'sha', 'active', ?3)",
                &[&id, task, &ready_min.map(stamp)],
            );
        }
    }

    fn gate(&self, exit_code: i64, ended_min: i64) {
        self.sql(
            "INSERT INTO run_gates (run_id, tip_sha, command, exit_code, started_at, ended_at)
             VALUES (?1, 'abc', 'just gate', ?2, ?3, ?4)",
            &[
                &self.run.run_id,
                &exit_code,
                &stamp(ended_min - 5),
                &stamp(ended_min),
            ],
        );
    }

    fn checkin(&self, as_of: Option<i64>) -> Value {
        let store = Store::open_read_only(&self.dir.path().join("ledger.sqlite3")).unwrap();
        let params = BoardParams {
            as_of: as_of.map(at),
            ..BoardParams::live(at(NOW_MIN))
        };
        let board = query_run_board(store.conn(), "board", &params).unwrap();
        serde_json::to_value(board).unwrap()["verdicts"]["checkin"].clone()
    }

    fn short(&self, task: &str) -> String {
        let seq: i64 = self
            .store
            .conn()
            .query_row("SELECT seq FROM tasks WHERE task_id = ?1", [task], |r| {
                r.get(0)
            })
            .unwrap();
        format!("T-{seq}")
    }
}

fn ids(values: &Value, field: &str) -> Vec<String> {
    values
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v[field].as_str().unwrap().to_string())
        .collect()
}

fn stuck_rows(checkin: &Value) -> &Vec<Value> {
    checkin["stuck"]["rows"].as_array().unwrap()
}

fn only_stuck_row<'a>(checkin: &'a Value, task: &str) -> &'a Value {
    let rows: Vec<&Value> = stuck_rows(checkin)
        .iter()
        .filter(|r| r["tasks"].as_array().unwrap().contains(&json!(task)))
        .collect();
    assert_eq!(rows.len(), 1, "{task} must be in exactly 1 stuck row");
    rows[0]
}

fn kind_and_unblocker(row: &Value) -> (&str, &str) {
    (
        row["kind"].as_str().unwrap(),
        row["unblocker"].as_str().unwrap(),
    )
}

fn time_left(ledger: &Ledger) -> Value {
    ledger.checkin(None)["time_left"].clone()
}

fn p50(ledger: &Ledger) -> u64 {
    let left = time_left(ledger);
    assert_eq!(left["status"], "range", "{left}");
    left["p50"].as_u64().unwrap()
}

#[test]
fn card_1_lists_every_held_kind_oldest_hold_first_with_its_age() {
    let mut ledger = ledger();
    let gate = ledger.add("gate", "dev", 0);
    let operator = ledger.add("operator", "dev", 1);
    let unlanded = ledger.add("unlanded", "dev", 2);
    ledger.set(&gate, "held_reason = 'gate: Ship it?'");
    ledger.set(&operator, "held_reason = 'operator: wait for design'");
    ledger.event(&operator, "blocked", 300, "held by the operator");
    ledger.set(&unlanded, "held_reason = 'unlanded'");
    ledger.event(&unlanded, "unlanded", 500, "land red");
    let card = ledger.checkin(None)["needs_you"].clone();
    let held = card["held"].as_array().unwrap();
    assert_eq!(ids(&card["held"], "id"), vec![gate, operator, unlanded]);
    let kinds: Vec<&str> = held
        .iter()
        .map(|h| h["held_kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, vec!["workflow_gate", "operator_hold", "unlanded"]);
    let ages: Vec<u64> = held.iter().map(|h| h["age_s"].as_u64().unwrap()).collect();
    assert_eq!(ages, vec![600 * 60, 300 * 60, 100 * 60]);
    assert_eq!(held[1]["reason"], "operator: wait for design");
}

#[test]
fn card_1_a_blocked_message_does_not_restart_the_hold_age() {
    let mut ledger = ledger();
    let task = ledger.add("operator", "dev", 1);
    ledger.set(&task, "held_reason = 'operator: wait for design'");
    ledger.event(&task, "blocked", 300, "held by the operator");
    ledger.event(&task, "blocked", 500, "BLOCKED: no key");
    ledger.sql(
        "UPDATE events SET mail_id = '0a1b2c3d' WHERE text LIKE 'BLOCKED:%'",
        &[],
    );
    let card = ledger.checkin(None)["needs_you"].clone();
    assert_eq!(card["held"][0]["age_s"], 300 * 60);
}

#[test]
fn card_1_equal_hold_ages_sort_by_lowest_seq() {
    let mut ledger = ledger();
    let first = ledger.add("first", "dev", 0);
    let second = ledger.add("second", "dev", 0);
    ledger.set(&second, "held_reason = 'operator: b'");
    ledger.set(&first, "held_reason = 'operator: a'");
    let card = ledger.checkin(None)["needs_you"].clone();
    assert_eq!(ids(&card["held"], "id"), vec![first, second]);
}

#[test]
fn card_1_says_operator_questions_and_gates_are_not_recorded_yet() {
    let ledger = ledger();
    let card = ledger.checkin(None)["needs_you"].clone();
    assert_eq!(card["held"], json!([]));
    assert_eq!(card["open_operator_questions"]["recorded"], false);
    assert_eq!(card["operator_gates"]["recorded"], false);
    assert!(card["operator_gates"]["reason"]
        .as_str()
        .unwrap()
        .contains("not recorded for this run"));
}

#[test]
fn card_1_replays_a_hold_at_a_historical_as_of() {
    let mut ledger = ledger();
    let task = ledger.add("a", "dev", 0);
    ledger.event(&task, "claimed", 10, "");
    ledger.event(&task, "unlanded", 40, "");
    ledger.event(&task, "requeued", 60, "");
    let before = ledger.checkin(Some(30))["needs_you"]["held"].clone();
    let during = ledger.checkin(Some(45))["needs_you"]["held"].clone();
    assert_eq!(before, json!([]));
    assert_eq!(ids(&during, "id"), vec![task]);
    assert_eq!(during[0]["age_s"], 300);
    assert_eq!(during[0]["held_kind"], "unlanded");
}

#[test]
fn card_2_level_1_a_silent_running_task_waits_on_the_orchestrator() {
    let mut ledger = ledger();
    let silent = ledger.add("silent", "dev", 0);
    let busy = ledger.add("busy", "dev", 0);
    ledger.running(&silent, 500);
    ledger.event(&silent, "progress", 560, "last word");
    ledger.running(&busy, 500);
    ledger.event(&busy, "progress", 595, "halfway");
    let checkin = ledger.checkin(None);
    assert_eq!(stuck_rows(&checkin).len(), 1, "{checkin}");
    let row = only_stuck_row(&checkin, &silent);
    assert_eq!(kind_and_unblocker(row), ("still", "orchestrator"));
    assert_eq!(row["age_s"], 40 * 60);
    assert_eq!(row["text"], "T-1: no progress for 40 m");
}

#[test]
fn card_2_a_running_task_is_still_from_600_s_without_progress() {
    let mut ledger = ledger();
    let at_the_limit = ledger.add("limit", "dev", 0);
    let under_the_limit = ledger.add("under", "dev", 0);
    ledger.running(&at_the_limit, NOW_MIN - 10);
    ledger.running(&under_the_limit, NOW_MIN - 10);
    ledger.sql(
        "UPDATE workers SET claimed_at = '2026-12-01T19:50:01Z' WHERE task_id = ?1",
        &[&under_the_limit],
    );
    let checkin = ledger.checkin(None);
    let still: Vec<(&Value, &Value)> = stuck_rows(&checkin)
        .iter()
        .map(|row| (&row["tasks"], &row["age_s"]))
        .collect();
    assert_eq!(still, [(&json!([at_the_limit]), &json!(600))]);
}

#[test]
fn card_2_a_still_row_of_hours_states_hours_and_minutes() {
    let mut ledger = ledger();
    let silent = ledger.add("silent", "dev", 0);
    ledger.running(&silent, 392);
    let checkin = ledger.checkin(None);
    assert_eq!(
        only_stuck_row(&checkin, &silent)["text"],
        "T-1: no progress for 3 h 28"
    );
}

#[test]
fn card_2_level_2_an_own_overlap_waits_on_a_dependency() {
    let mut ledger = ledger();
    let holder = ledger.add("holder", "dev", 0);
    let waiter = ledger.add("waiter", "dev", 0);
    ledger.own(&holder, "src/a.rs");
    ledger.own(&waiter, "src/a.rs");
    ledger.running(&holder, 590);
    let checkin = ledger.checkin(None);
    let row = only_stuck_row(&checkin, &waiter);
    assert_eq!(kind_and_unblocker(row), ("own_overlap", "dependency"));
    assert_eq!(row["path"], "src/a.rs");
    assert_eq!(row["holders"], json!([holder]));
}

#[test]
fn card_2_level_3_an_exclusive_task_waits_on_a_dependency() {
    let mut ledger = ledger();
    let holder = ledger.add("holder", "dev", 0);
    let waiter = ledger.add("waiter", "dev", 0);
    ledger.set(&holder, "parallel = 0");
    ledger.running(&holder, 590);
    let checkin = ledger.checkin(None);
    let row = only_stuck_row(&checkin, &waiter);
    assert_eq!(kind_and_unblocker(row), ("exclusive", "dependency"));
    assert_eq!(row["holders"], json!([holder]));
}

#[test]
fn card_2_level_4_a_shared_checkout_waits_on_a_dependency() {
    let mut ledger = ledger();
    let holder = ledger.add("holder", "dev", 0);
    let waiter = ledger.add("waiter", "dev", 0);
    ledger.set(&holder, "worktree_mode = 'shared'");
    ledger.set(&waiter, "worktree_mode = 'shared'");
    ledger.running(&holder, 590);
    let checkin = ledger.checkin(None);
    let row = only_stuck_row(&checkin, &waiter);
    assert_eq!(kind_and_unblocker(row), ("shared_checkout", "dependency"));
}

#[test]
fn card_2_level_7_a_ready_task_without_a_recorded_cause_is_capacity_or_orchestrator() {
    let mut ledger = ledger();
    let ready = ledger.add("ready", "dev", 0);
    let blocker = ledger.add("blocker", "dev", 0);
    ledger.finished(&blocker, 10, 100);
    ledger.block(&ready, &blocker);
    let checkin = ledger.checkin(None);
    let row = only_stuck_row(&checkin, &ready);
    assert_eq!(
        kind_and_unblocker(row),
        ("ready_not_recorded", "capacity or orchestrator")
    );
    assert!(row["text"]
        .as_str()
        .unwrap()
        .contains("why is not recorded yet"));
    assert_eq!(row["age_s"], 500 * 60);
}

#[test]
fn card_2_level_8_blocked_by_names_who_can_finish_the_blocker() {
    let mut ledger = ledger();
    let open = ledger.add("open", "dev", 0);
    let cancelled = ledger.add("cancelled", "dev", 0);
    let held = ledger.add("held", "dev", 0);
    let on_open = ledger.add("on open", "dev", 0);
    let on_cancelled = ledger.add("on cancelled", "dev", 0);
    let on_held = ledger.add("on held", "dev", 0);
    ledger.running(&open, 590);
    ledger.set(&cancelled, "status = 'cancelled'");
    ledger.set(&held, "held_reason = 'operator: x'");
    ledger.block(&on_open, &open);
    ledger.block(&on_cancelled, &cancelled);
    ledger.block(&on_held, &held);
    let checkin = ledger.checkin(None);
    let unblockers: Vec<(&str, &str)> = [&on_open, &on_cancelled, &on_held]
        .iter()
        .map(|t| kind_and_unblocker(only_stuck_row(&checkin, t)))
        .collect();
    assert_eq!(
        unblockers,
        vec![
            ("blocked_by", "dependency"),
            ("blocked_by", "orchestrator"),
            ("blocked_by", "operator"),
        ]
    );
    let row = only_stuck_row(&checkin, &on_open);
    assert_eq!(row["holders"], json!([open]));
    assert!(row["text"].as_str().unwrap().contains(&ledger.short(&open)));
}

#[test]
fn card_2_held_done_and_review_tasks_are_never_stuck() {
    let mut ledger = ledger();
    let held = ledger.add("held", "dev", 0);
    let done = ledger.add("done", "dev", 0);
    ledger.set(&held, "held_reason = 'operator: x'");
    ledger.finished(&done, 10, 20);
    let checkin = ledger.checkin(None);
    assert!(stuck_rows(&checkin).is_empty(), "{checkin}");
}

#[test]
fn card_2_folds_a_fan_out_group_waiting_on_the_same_blocker_into_1_row() {
    let mut ledger = ledger();
    let blocker = ledger.add("Base layer", "dev", 0);
    ledger.running(&blocker, 595);
    let members: Vec<String> = ["a", "b", "c"]
        .iter()
        .map(|s| ledger.add(&format!("Port module {s}"), "dev", 1))
        .collect();
    for member in &members {
        ledger.block(member, &blocker);
    }
    let checkin = ledger.checkin(None);
    let rows = stuck_rows(&checkin);
    assert_eq!(rows.len(), 1, "{checkin}");
    assert_eq!(rows[0]["tasks"], json!(members));
}

#[test]
fn card_2_sorts_by_kind_then_age_and_shows_5_rows_with_an_overflow_count() {
    let mut ledger = ledger();
    for i in 0..7 {
        let blocker = ledger.add(&format!("blocker {i}"), &format!("p{i}"), i * 10);
        let waiter = ledger.add(&format!("waiter {i}"), &format!("q{i}"), i * 10);
        ledger.block(&waiter, &blocker);
    }
    let checkin = ledger.checkin(None);
    let rows = stuck_rows(&checkin);
    assert_eq!(rows.len(), 5);
    assert!(rows.iter().all(|r| r["kind"] == "ready_not_recorded"));
    let ages: Vec<u64> = rows.iter().map(|r| r["age_s"].as_u64().unwrap()).collect();
    assert_eq!(ages, vec![600 * 60, 590 * 60, 580 * 60, 570 * 60, 560 * 60]);
    assert_eq!(checkin["stuck"]["more_rows"], 9);
    assert_eq!(checkin["stuck"]["more_tasks"], 9);
}

fn done_history(ledger: &mut Ledger, persona: &str, kind: &str, minutes: &[i64]) {
    for (i, m) in minutes.iter().enumerate() {
        let task = ledger.add(&format!("{persona} {kind} {i}"), persona, 0);
        ledger.set(&task, &format!("work_kind = '{kind}'"));
        ledger.finished(&task, 10, 10 + m);
    }
}

fn open_task(ledger: &mut Ledger, persona: &str, kind: &str) -> String {
    let task = ledger.add("open", persona, 0);
    ledger.set(&task, &format!("work_kind = '{kind}'"));
    task
}

#[test]
fn rule_3_level_2_uses_same_run_persona_and_kind_quartiles() {
    let mut ledger = ledger();
    done_history(&mut ledger, "dev", "feature", &[10, 20, 30]);
    done_history(&mut ledger, "dev", "docs", &[100, 100, 100]);
    open_task(&mut ledger, "dev", "feature");
    let left = time_left(&ledger);
    assert_eq!(
        (&left["p25"], &left["p50"], &left["p75"]),
        (&json!(900), &json!(1200), &json!(1500))
    );
    assert_eq!(left["thin_count"], 0);
}

#[test]
fn rule_3_level_3_falls_back_to_same_run_persona() {
    let mut ledger = ledger();
    done_history(&mut ledger, "dev", "feature", &[10, 20, 30]);
    done_history(&mut ledger, "dev", "docs", &[100, 100, 100]);
    open_task(&mut ledger, "dev", "quality");
    assert_eq!(p50(&ledger), 65 * 60);
}

#[test]
fn rule_3_level_4_falls_back_to_project_persona_and_kind() {
    let mut ledger = ledger_with_past_run(|ledger, past| {
        for (i, m) in [40, 50, 60].iter().enumerate() {
            let task = ledger.add_in(past, &format!("past {i}"), "dev", -1900);
            ledger.set(&task, "work_kind = 'feature'");
            ledger.finished(&task, -1900, -1900 + m);
        }
        let other = ledger.add_in(past, "past other", "dev", -1900);
        ledger.set(&other, "work_kind = 'docs'");
        ledger.finished(&other, -1900, -1000);
    });
    done_history(&mut ledger, "dev", "docs", &[5, 5]);
    open_task(&mut ledger, "dev", "feature");
    assert_eq!(p50(&ledger), 50 * 60);
}

#[test]
fn rule_3_level_5_falls_back_to_project_persona() {
    let mut ledger = ledger_with_past_run(|ledger, past| {
        for (i, m) in [40, 50, 60].iter().enumerate() {
            let task = ledger.add_in(past, &format!("past {i}"), "dev", -1900);
            ledger.set(&task, "work_kind = 'docs'");
            ledger.finished(&task, -1900, -1900 + m);
        }
    });
    open_task(&mut ledger, "dev", "feature");
    assert_eq!(p50(&ledger), 50 * 60);
}

#[test]
fn rule_3_level_7_every_finished_task_of_the_run_gives_a_rough_estimate() {
    let mut ledger = ledger();
    done_history(&mut ledger, "dev", "feature", &[10, 20]);
    done_history(&mut ledger, "ops", "docs", &[30]);
    open_task(&mut ledger, "dev", "feature");
    let left = time_left(&ledger);
    assert_eq!(left["p50"], 20 * 60, "{left}");
    assert_eq!(left["rough_count"], 1);
    assert_eq!(left["thin_count"], 0);
}

#[test]
fn rule_3_level_8_every_finished_task_of_a_past_run_gives_a_rough_estimate() {
    let mut ledger = ledger_with_past_run(|ledger, past| {
        let task = ledger.add_in(past, "past ops", "ops", -1900);
        ledger.finished(&task, -1900, -1900 + 45);
    });
    open_task(&mut ledger, "dev", "feature");
    let left = time_left(&ledger);
    assert_eq!(left["p50"], 45 * 60, "{left}");
    assert_eq!(left["rough_count"], 1);
}

#[test]
fn rule_3_no_finished_task_anywhere_gives_no_estimate() {
    let mut ledger = ledger();
    let open = open_task(&mut ledger, "dev", "feature");
    let left = time_left(&ledger);
    assert_eq!(left["status"], "no_estimate", "{left}");
    assert_eq!(left["thin_count"], 1);
    assert_eq!(left["tasks"], json!([open]));
}

#[test]
fn rule_3_a_serial_chain_of_3_rough_tasks_beats_1_task_with_firm_history() {
    let mut ledger = ledger();
    done_history(&mut ledger, "dev", "feature", &[40, 40, 40]);
    done_history(&mut ledger, "ops", "docs", &[20]);
    open_task(&mut ledger, "dev", "feature");
    let chain: Vec<String> = (0..3)
        .map(|_| open_task(&mut ledger, "importer", "report"))
        .collect();
    ledger.block(&chain[1], &chain[0]);
    ledger.block(&chain[2], &chain[1]);
    let left = time_left(&ledger);
    assert_eq!(left["tasks"], json!(chain), "{left}");
    assert_eq!(left["rough_count"], 3);
    assert_eq!(left["p50"], 3 * 40 * 60, "{left}");
}

#[test]
fn rule_3_no_open_work_is_zero_time_left() {
    let mut ledger = ledger();
    done_history(&mut ledger, "dev", "feature", &[10]);
    assert_eq!(time_left(&ledger), json!({"status": "zero"}));
}

#[test]
fn rule_3_subtracts_the_elapsed_time_of_a_running_task_and_clamps_at_0() {
    let mut ledger = ledger();
    done_history(&mut ledger, "dev", "feature", &[10, 20, 30]);
    let open = open_task(&mut ledger, "dev", "feature");
    ledger.running(&open, NOW_MIN - 15);
    let left = time_left(&ledger);
    assert_eq!(
        (&left["p25"], &left["p50"], &left["p75"]),
        (&json!(0), &json!(300), &json!(600))
    );
}

#[test]
fn rule_3_the_critical_path_maximizes_the_summed_median_along_blocked_by() {
    let mut ledger = ledger();
    done_history(&mut ledger, "dev", "feature", &[10, 20, 30]);
    done_history(&mut ledger, "qa", "feature", &[50, 50, 50]);
    let first = open_task(&mut ledger, "dev", "feature");
    let second = open_task(&mut ledger, "dev", "feature");
    let lone = open_task(&mut ledger, "qa", "feature");
    ledger.block(&second, &first);
    let left = time_left(&ledger);
    assert_eq!(left["p50"], 3000, "{left}");
    assert_eq!(left["tasks"], json!([lone]));
    ledger.block(&lone, &second);
    let left = time_left(&ledger);
    assert_eq!(left["p50"], 5400, "{left}");
    assert_eq!(left["chain_length"], 3);
    assert_eq!(left["tasks"], json!([first, second, lone]));
    assert!(left["caveat"].as_str().unwrap().contains("worker"));
}

#[test]
fn rule_3_a_blocked_by_cycle_ends_and_counts_each_task_once() {
    let mut ledger = ledger();
    done_history(&mut ledger, "dev", "feature", &[10, 20, 30]);
    let a = open_task(&mut ledger, "dev", "feature");
    let b = open_task(&mut ledger, "dev", "feature");
    ledger.block(&a, &b);
    ledger.block(&b, &a);
    let left = time_left(&ledger);
    assert_eq!(left["chain_length"], 2, "{left}");
    assert_eq!(left["p50"], 2400);
}

#[test]
fn rule_3_actual_against_estimate_is_not_recorded_without_estimate_lines() {
    let mut ledger = ledger();
    done_history(&mut ledger, "dev", "feature", &[10]);
    let fact = ledger.checkin(None)["actual_against_estimate"].clone();
    assert_eq!(fact["recorded"], false);
    assert_eq!(fact["reason"], "no Estimate line in tickets");
}

#[test]
fn card_3_counts_work_tasks_by_state() {
    let mut ledger = ledger();
    let done = ledger.add("done", "dev", 0);
    let running = ledger.add("running", "dev", 0);
    let landing = ledger.add("landing", "dev", 0);
    let held = ledger.add("held", "dev", 0);
    ledger.add("queued", "dev", 0);
    let cancelled = ledger.add("cancelled", "dev", 0);
    ledger.finished(&done, 1, 2);
    ledger.running(&running, 590);
    ledger.set(&landing, "status = 'landing'");
    ledger.set(&held, "held_reason = 'operator: x'");
    ledger.set(&cancelled, "status = 'cancelled'");
    let counts = ledger.checkin(None)["counts"].clone();
    assert_eq!(
        counts,
        json!({"done": 1, "running": 1, "landing": 1, "queued": 1, "held": 1})
    );
}

#[test]
fn next_milestone_is_the_lowest_unfinished_wave() {
    let mut ledger = ledger();
    let w1a = ledger.add("one", "dev", 0);
    let w1b = ledger.add("two", "dev", 0);
    let w2 = ledger.add("three", "dev", 0);
    ledger.set(&w1a, "wave = 1");
    ledger.set(&w1b, "wave = 1");
    ledger.set(&w2, "wave = 2");
    ledger.finished(&w1a, 1, 5);
    assert_eq!(
        ledger.checkin(None)["next_milestone"],
        "wave 1 landed · 1 of 2 done"
    );
}

#[test]
fn next_milestone_without_waves_counts_the_open_tasks() {
    let mut ledger = ledger();
    ledger.add("one", "dev", 0);
    assert_eq!(ledger.checkin(None)["next_milestone"], "1 open task done");
    ledger.add("two", "dev", 0);
    assert_eq!(ledger.checkin(None)["next_milestone"], "2 open tasks done");
}

#[test]
fn next_milestone_after_all_work_is_the_gate_then_the_landing_target() {
    let mut ledger = ledger();
    let task = ledger.add("one", "dev", 0);
    ledger.finished(&task, 1, 5);
    assert_eq!(ledger.checkin(None)["next_milestone"], "run gate green");
    ledger.gate(1, 10);
    assert_eq!(ledger.checkin(None)["next_milestone"], "run gate green");
    ledger.gate(0, 20);
    assert_eq!(ledger.checkin(None)["next_milestone"], "run closed");
    assert_eq!(ledger.checkin(Some(15))["next_milestone"], "run gate green");
    ledger.sql(
        "UPDATE runs SET remote = 'origin' WHERE run_id = ?1",
        &[&ledger.run.run_id],
    );
    assert_eq!(ledger.checkin(None)["next_milestone"], "PR merged");
}

#[test]
fn card_4_shows_each_running_task_with_its_worker_note_and_worktree() {
    let mut ledger = ledger();
    let task = ledger.add("solo", "dev", 0);
    ledger.running(&task, 500);
    ledger.event(&task, "progress", 590, "tests green");
    ledger.worktree(&task, "/repo/.worktrees/solo");
    let rows = ledger.checkin(None)["who_works"].clone();
    let short = ledger.short(&task);
    assert_eq!(
        rows,
        json!([{
            "id": task,
            "label": short,
            "title": "solo",
            "state": "running",
            "role": format!("dev-{task}"),
            "record_id": format!("rec-{task}"),
            "worktree": "/repo/.worktrees/solo",
            "note": "tests green",
            "note_age_s": 600,
            "command": format!("horch ledger show {short}"),
        }])
    );
}

#[test]
fn card_4_names_the_shared_worktree_of_a_task_and_counts_its_workers() {
    let mut ledger = ledger();
    let tasks = ["one", "two", "three"].map(|t| ledger.add(t, "dev", 0));
    ledger.running(&tasks[0], 500);
    ledger.running(&tasks[1], 510);
    ledger.finished(&tasks[2], 500, 520);
    let members = tasks.each_ref().map(|t| (t.as_str(), None));
    ledger.shared_worktree("ui", &members);
    let rows = ledger.checkin(None)["who_works"].clone();
    assert_eq!(ids(&rows, "id"), tasks[..2].to_vec());
    for row in rows.as_array().unwrap() {
        assert_eq!(row["worktree_group"], "ui");
        assert_eq!(row["group_worker_count"], 2);
        assert_eq!(row["worktree"], "/repo/.worktrees/G-ui");
    }
}

#[test]
fn card_4_folds_running_members_of_a_fan_out_group_into_1_row() {
    let mut ledger = ledger();
    let members: Vec<String> = ["a", "b", "c"]
        .iter()
        .map(|s| ledger.add(&format!("Port module {s}"), "dev", 1))
        .collect();
    for member in &members[..2] {
        ledger.running(member, 590);
    }
    let rows = ledger.checkin(None)["who_works"].clone();
    assert_eq!(rows.as_array().unwrap().len(), 1, "{rows}");
    assert_eq!(rows[0]["id"], "G1");
    assert_eq!(rows[0]["title"], "Port module a +2");
    assert_eq!(ids(&rows[0]["members"], "id"), members[..2].to_vec());
}

#[test]
fn card_4_replays_who_worked_at_a_historical_as_of() {
    let mut ledger = ledger();
    let task = ledger.add("a", "dev", 0);
    ledger.finished(&task, 10, 50);
    ledger.event(&task, "claimed", 10, "");
    ledger.event(&task, "progress", 20, "started");
    ledger.event(&task, "done", 50, "");
    assert_eq!(ledger.checkin(None)["who_works"], json!([]));
    let rows = ledger.checkin(Some(30))["who_works"].clone();
    assert_eq!(ids(&rows, "id"), vec![task]);
    assert_eq!(rows[0]["note_age_s"], 600);
}

#[test]
fn flow_strip_holds_batches_by_column_milestones_and_the_as_of_marker() {
    let mut ledger = ledger();
    let first = ledger.add("first", "dev", 0);
    let second = ledger.add("second", "dev", 1);
    ledger.block(&second, &first);
    ledger.finished(&first, 2, 30);
    let strip = ledger.checkin(Some(100))["flow_strip"].clone();
    assert_eq!(strip["as_of"], stamp(100));
    let columns = &strip["batches"][0]["columns"];
    assert_eq!(
        columns,
        &json!([
            {"label": "d0", "tasks": [first], "done": 1},
            {"label": "d1", "tasks": [second], "done": 0},
        ])
    );
    assert_eq!(strip["milestones"][0]["label"], "run created");
}

fn time_in_state(ledger: &Ledger, as_of: Option<i64>) -> Value {
    let params = BoardParams {
        as_of: as_of.map(at),
        ..BoardParams::live(at(NOW_MIN))
    };
    let board = query_run_board(ledger.store.conn(), "board", &params).unwrap();
    serde_json::to_value(board).unwrap()["time_in_state"].clone()
}

fn run_state(ledger: &Ledger, state: &str, item: Option<&str>, from: i64, to: Option<i64>) {
    ledger.sql(
        "INSERT INTO run_states (run_id, state, item_kind, started_at, ended_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        &[
            &ledger.run.run_id,
            &state,
            &item,
            &stamp(from),
            &to.map(stamp),
        ],
    );
}

fn ledger_with_run_states() -> Ledger {
    let ledger = ledger();
    run_state(&ledger, "working", None, 0, Some(60));
    run_state(
        &ledger,
        "waiting_on_capacity",
        Some("load_limit"),
        60,
        Some(75),
    );
    run_state(
        &ledger,
        "waiting_on_operator",
        Some("operator_question"),
        75,
        Some(85),
    );
    run_state(
        &ledger,
        "waiting_on_operator",
        Some("pr_merge"),
        85,
        Some(205),
    );
    run_state(&ledger, "working", None, 205, None);
    ledger
}

#[test]
fn time_in_state_sums_the_recorded_spans_and_gives_the_merge_its_own_row() {
    let ledger = ledger_with_run_states();
    let row = |state: &str, label: &str, seconds: u64, text: &str| json!({"state": state, "label": label, "duration_s": seconds, "text": text});
    assert_eq!(
        time_in_state(&ledger, Some(215)),
        json!({"recorded": true, "value": [
            row("working", "working", 4200, "1 h 10"),
            row("waiting_on_operator", "waiting for the operator", 600, "10 m"),
            row("waiting_on_capacity", "waiting for a worker", 900, "15 m"),
            row("waiting_on_merge", "waiting for the merge", 7200, "2 h"),
        ]})
    );
}

#[test]
fn time_in_state_replays_only_the_spans_that_had_started() {
    let ledger = ledger_with_run_states();
    let value = time_in_state(&ledger, Some(70))["value"].clone();
    assert_eq!(ids(&value, "state"), ["working", "waiting_on_capacity"]);
    assert_eq!(value[1]["duration_s"], 600);
}

#[test]
fn time_in_state_of_a_run_without_run_state_records_is_not_recorded() {
    let fact = time_in_state(&ledger(), None);
    assert_eq!(fact["recorded"], false);
    assert_eq!(fact["reason"], "run states are not recorded for this run");
}

fn message(ledger: &Ledger, task: &str, kind: &str, mail_id: &str, minute: i64, text: &str) {
    ledger.sql(
        "INSERT INTO events (at, run_id, task_id, actor, kind, text, mail_id, from_role)
         VALUES (?1, ?2, ?3, 'worker', ?4, ?5, ?6, 'dev-1')",
        &[
            &stamp(minute),
            &ledger.run.run_id,
            &task,
            &kind,
            &text,
            &mail_id,
        ],
    );
}

fn wait(ledger: &Ledger, task: &str, reason: &str, sub: Option<&str>, from: i64, to: Option<i64>) {
    ledger.sql(
        "INSERT INTO task_waits (run_id, task_id, reason, sub_reason, started_at, ended_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        &[
            &ledger.run.run_id,
            &task,
            &reason,
            &sub,
            &stamp(from),
            &to.map(stamp),
        ],
    );
}

#[test]
fn card_1_lists_open_questions_to_the_operator_and_not_the_others() {
    let mut ledger = ledger();
    let task = ledger.add("alpha", "dev", 0);
    ledger.running(&task, 10);
    message(
        &ledger,
        &task,
        "question",
        "m1",
        100,
        "QUESTION: operator: which name?",
    );
    message(
        &ledger,
        &task,
        "question",
        "m2",
        110,
        "QUESTION: which file?",
    );
    message(
        &ledger,
        &task,
        "question",
        "m3",
        120,
        "QUESTION: operator: which port?",
    );
    message(&ledger, &task, "answered", "m3", 130, "8080");
    let card = |as_of| ledger.checkin(Some(as_of))["needs_you"]["open_operator_questions"].clone();
    assert_eq!(
        card(190),
        json!({"recorded": true, "value": [
            {"text": "T-1: QUESTION: operator: which name?", "age_s": 5400, "age_text": "1 h 30"}
        ]})
    );
    assert_eq!(card(125)["value"].as_array().unwrap().len(), 2);
}

#[test]
fn card_1_shows_the_gate_that_the_run_state_names_and_no_gate_in_another_wait() {
    let ledger = ledger();
    ledger.sql(
        "INSERT INTO run_states (run_id, state, item_kind, item_ref, started_at)
         VALUES (?1, 'waiting_on_operator', 'pr_merge', 'PR #7', ?2)",
        &[&ledger.run.run_id, &stamp(100)],
    );
    let gates = |ledger: &Ledger| ledger.checkin(Some(130))["needs_you"]["operator_gates"].clone();
    assert_eq!(
        gates(&ledger),
        json!({"recorded": true, "value": [{"text": "PR merge: PR #7", "age_s": 1800, "age_text": "30 m"}]})
    );
    ledger.sql(
        "UPDATE run_states SET state = 'waiting_on_capacity', item_kind = 'load_limit'",
        &[],
    );
    assert_eq!(gates(&ledger), json!({"recorded": true, "value": []}));
    ledger.sql(
        "UPDATE run_states SET state = 'working', item_kind = NULL",
        &[],
    );
    assert_eq!(gates(&ledger)["recorded"], false);
}

#[test]
fn card_2_a_ready_task_shows_the_recorded_reason_it_has_no_worker() {
    for (reason, sub, unblocker, text) in [
        (
            "spawn_refused",
            Some("load_limit"),
            "capacity",
            "T-1: ready, but the machine load is over its limit",
        ),
        (
            "no_worker_spawned",
            None,
            "orchestrator",
            "T-1: ready, but the orchestrator has not started a worker for it",
        ),
        (
            "worker_on_its_way",
            None,
            "capacity",
            "T-1: ready, and a worker is on its way",
        ),
        (
            "own_overlap",
            None,
            "dependency",
            "T-1: ready, but another task holds the same Own files",
        ),
    ] {
        let mut ledger = ledger();
        let task = ledger.add("alpha", "dev", 0);
        wait(&ledger, &task, reason, sub, 5, None);
        let checkin = ledger.checkin(Some(60));
        let row = only_stuck_row(&checkin, &task);
        assert_eq!(
            (&row["unblocker"], &row["text"]),
            (&json!(unblocker), &json!(text))
        );
    }
}
