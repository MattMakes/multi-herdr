use std::path::Path;

use horch_core::clock::civil::{DateTime, Duration, Utc};
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::Store;
use horch_core::telemetry::query::run_board::types::BoardParams;
use horch_core::telemetry::query::run_board::{query_run_board, query_task_dive};
use serde_json::{json, Value};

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
    let run = store
        .immediate(|tx| {
            runs::create(
                tx,
                Path::new("/repo"),
                &NewRun {
                    slug: "board".into(),
                    run_branch: Some("fleet/board".into()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    let ledger = Ledger { dir, store, run };
    ledger.sql("UPDATE runs SET started_at = ?1", &[&stamp(0)]);
    ledger
}

impl Ledger {
    fn sql(&self, sql: &str, params: &[&dyn rusqlite::ToSql]) {
        self.store.conn().execute(sql, params).unwrap();
    }

    fn close(&self, minute: i64) {
        self.sql(
            "UPDATE runs SET status = 'done', ended_at = ?1",
            &[&stamp(minute)],
        );
    }

    fn add(&mut self, title: &str, created_min: i64) -> String {
        let new = NewTask::work(title, &format!("tickets/{title}.md"), "dev");
        let run = self.run.clone();
        let task = self
            .store
            .immediate(|tx| tasks::add(tx, &run, &new, Actor::Orchestrator))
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

    fn finish(&self, task: &str, status: &str, minute: i64) {
        self.sql(
            "UPDATE tasks SET status = ?2, finished_at = ?3 WHERE task_id = ?1",
            &[&task, &status, &stamp(minute)],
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

    fn worker(&self, task: &str, status: &str, claimed_min: i64, ended_min: i64) -> String {
        let id = format!("w-{task}-{claimed_min}");
        self.sql(
            "INSERT INTO workers (worker_id, run_id, persona, host, task_id, status, claimed_at, ended_at)
             VALUES (?1, ?2, 'dev', 'local', ?3, ?4, ?5, ?6)",
            &[&id, &self.run.run_id, &task, &status, &stamp(claimed_min), &stamp(ended_min)],
        );
        id
    }

    fn open_worker(&self, task: &str, claimed_min: i64) {
        let id = self.worker(task, "working", claimed_min, claimed_min);
        self.sql(
            "UPDATE workers SET ended_at = NULL WHERE worker_id = ?1",
            &[&id],
        );
        self.set(task, "status = 'running'");
    }

    fn step(&self, task: &str, worker: &str, name: &str, status: &str, minutes: (i64, i64)) {
        self.sql(
            "INSERT INTO task_steps (task_id, worker_id, seq, name, status, rounds, started_at, ended_at)
             VALUES (?1, ?2, (SELECT COUNT(*) FROM task_steps), ?3, ?4, 1, ?5, ?6)",
            &[
                &task,
                &worker,
                &name,
                &status,
                &stamp(minutes.0),
                &stamp(minutes.1),
            ],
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

    fn worktree(&self, task: &str) {
        self.sql(
            "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, created_at)
             VALUES (?1, ?2, '/repo', ?1, 'b', 'fleet/board', 'open', ?3)",
            &[&format!("wt-{task}"), &task, &stamp(0)],
        );
    }

    fn board(&self, as_of: Option<i64>) -> Value {
        let store = Store::open_read_only(&self.dir.path().join("ledger.sqlite3")).unwrap();
        let params = BoardParams {
            as_of: as_of.map(at),
            ..BoardParams::live(at(600))
        };
        serde_json::to_value(query_run_board(store.conn(), "board", &params).unwrap()).unwrap()
    }

    fn task_dive(&self, task: &str) -> Value {
        let store = Store::open_read_only(&self.dir.path().join("ledger.sqlite3")).unwrap();
        let params = BoardParams::live(at(600));
        let dive = query_task_dive(store.conn(), "board", task, &params).unwrap();
        serde_json::to_value(dive).unwrap()
    }

    fn triage(&self) -> Value {
        self.triage_at(None)
    }

    fn triage_at(&self, as_of: Option<i64>) -> Value {
        let mut json = self.board(as_of);
        let mut triage = json["verdicts"]["triage"].take();
        triage["batches"] = json["batches"].take();
        triage
    }
}

fn hours(triage: &Value) -> Value {
    triage["hours_by_state"]["states"].clone()
}

fn problem_kinds(triage: &Value) -> Vec<String> {
    triage["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["kind"].as_str().unwrap().to_string())
        .collect()
}

fn problem<'a>(triage: &'a Value, kind: &str) -> &'a Value {
    triage["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == kind)
        .unwrap_or_else(|| panic!("no problem {kind} in {}", triage["problems"]))
}

fn recorded(seconds: u64) -> Value {
    json!({"recorded": true, "value": seconds})
}

fn sweep_run() -> Ledger {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 5);
    let b = ledger.add("beta", 0);
    let c = ledger.add("gamma", 120);
    ledger.block(&b, &a);
    ledger.worker(&a, "done", 10, 60);
    ledger.finish(&a, "done", 60);
    ledger.worker(&b, "done", 70, 100);
    ledger.finish(&b, "done", 100);
    ledger.event(&c, "blocked", 130, "held by the operator");
    ledger.event(&c, "requeued", 190, "queued again");
    ledger.worker(&c, "done", 200, 250);
    ledger.finish(&c, "done", 250);
    ledger.close(300);
    ledger
}

#[test]
fn hours_by_state_sweep_splits_the_run_window_into_states_that_sum_to_it_exactly() {
    let triage = sweep_run().triage();
    let states = hours(&triage);
    assert_eq!(states["working"], recorded(130 * 60));
    assert_eq!(states["waiting_on_operator"], recorded(60 * 60));
    assert_eq!(states["finished_but_not_closed"], recorded(70 * 60));
    assert_eq!(states["waiting_on_dependency"], recorded(5 * 60));
    assert_eq!(states["cause_not_recorded"], recorded(35 * 60));
    assert_eq!(states["waiting_on_orchestrator"]["recorded"], false);
    assert_eq!(states["waiting_on_capacity"]["recorded"], false);
    let total: u64 = states
        .as_object()
        .unwrap()
        .values()
        .filter_map(|f| f["value"].as_u64())
        .sum();
    assert_eq!(total, 300 * 60);
    assert_eq!(triage["hours_by_state"]["window_s"], 300 * 60);
    assert_eq!(triage["hours_by_state"]["source"], "sweep");
}

#[test]
fn a_blocked_message_does_not_start_a_held_span() {
    let ledger = sweep_run();
    let before = hours(&ledger.triage());
    ledger.sql(
        "INSERT INTO events (at, run_id, task_id, actor, kind, text, mail_id)
         SELECT ?1, run_id, task_id, 'worker', 'blocked', 'BLOCKED: no key', '0a1b2c3d'
         FROM tasks WHERE title = 'alpha'",
        &[&stamp(6)],
    );
    assert_eq!(hours(&ledger.triage()), before);
}

#[test]
fn a_held_span_without_requeue_closes_at_the_task_finish() {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 0);
    ledger.worker(&a, "done", 0, 10);
    ledger.event(&a, "blocked", 10, "held by the operator");
    ledger.finish(&a, "cancelled", 40);
    ledger.close(100);
    let states = hours(&ledger.triage());
    assert_eq!(states["working"], recorded(10 * 60));
    assert_eq!(states["waiting_on_operator"], recorded(30 * 60));
    assert_eq!(states["finished_but_not_closed"], recorded(60 * 60));
}

#[test]
fn ready_no_worker_outranks_idle_and_idle_counts_only_gaps_over_1_hour() {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 0);
    let b = ledger.add("beta", 0);
    ledger.worker(&a, "done", 0, 100);
    ledger.finish(&a, "done", 100);
    ledger.worker(&b, "done", 200, 300);
    ledger.finish(&b, "done", 300);
    ledger.close(300);
    let triage = ledger.triage();
    assert_eq!(problem_kinds(&triage), ["ready_no_worker", "idle"]);
    let idle = problem(&triage, "idle");
    assert_eq!(idle["unit"], "wall-h");
    assert_eq!(idle["duration_s"], 100 * 60);
    assert_eq!(idle["preventable_by"], json!(["operator", "orchestrator"]));
    let ready = problem(&triage, "ready_no_worker");
    assert_eq!(ready["unit"], "task-h");
    assert_eq!(ready["duration_s"], 200 * 60);
    assert_eq!(ready["link"], "task:T-2");
}

#[test]
fn a_gap_of_3600_s_is_not_idle_and_a_gap_of_3601_s_is() {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 0);
    let b = ledger.add("beta", 0);
    let c = ledger.add("gamma", 0);
    ledger.worker(&a, "done", 0, 10);
    ledger.finish(&a, "done", 10);
    ledger.worker(&b, "done", 70, 80);
    ledger.finish(&b, "done", 80);
    let late = ledger.worker(&c, "done", 140, 150);
    ledger.sql(
        "UPDATE workers SET claimed_at = '2026-12-01T12:20:01Z' WHERE worker_id = ?1",
        &[&late],
    );
    ledger.finish(&c, "done", 150);
    ledger.close(150);
    let gaps = ledger.triage()["lanes"]["idle_gaps"].clone();
    let spans: Vec<(&Value, &Value)> = gaps
        .as_array()
        .unwrap()
        .iter()
        .map(|gap| (&gap["start"], &gap["duration_s"]))
        .collect();
    assert_eq!(spans, [(&json!(stamp(80)), &json!(3601))]);
}

#[test]
fn ready_no_worker_is_preventable_by_the_orchestrator_that_spawns_workers() {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 0);
    ledger.worker(&a, "done", 30, 40);
    ledger.finish(&a, "done", 40);
    ledger.close(40);
    let triage = ledger.triage();
    assert_eq!(
        problem(&triage, "ready_no_worker")["preventable_by"],
        json!(["orchestrator"])
    );
}

fn tail_run() -> Ledger {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 0);
    let b = ledger.add("beta", 0);
    ledger.worker(&a, "done", 0, 50);
    ledger.finish(&a, "done", 50);
    ledger.worker(&b, "done", 120, 130);
    ledger.finish(&b, "done", 130);
    ledger.close(400);
    ledger
}

#[test]
fn idle_stops_at_the_last_finished_work_task_and_the_tail_is_finished_but_not_closed() {
    let triage = tail_run().triage();
    let idle = problem(&triage, "idle");
    assert_eq!(idle["duration_s"], 70 * 60);
    assert_eq!(triage["lanes"]["idle_gaps"].as_array().unwrap().len(), 1);
    assert_eq!(
        hours(&triage)["finished_but_not_closed"],
        recorded(270 * 60)
    );
}

#[test]
fn idle_runs_to_the_run_end_while_work_is_still_open() {
    let mut ledger = tail_run();
    ledger.add("gamma", 0);
    let triage = ledger.triage();
    assert_eq!(problem(&triage, "idle")["duration_s"], (70 + 270) * 60);
}

#[test]
fn equal_problems_keep_the_fixed_candidate_order() {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 0);
    let b = ledger.add("beta", 0);
    let c = ledger.add("gamma", 0);
    ledger.block(&b, &a);
    ledger.worker(&a, "done", 0, 60);
    ledger.finish(&a, "done", 60);
    ledger.worker(&b, "done", 60, 70);
    ledger.finish(&b, "done", 70);
    ledger.worker(&c, "done", 0, 10);
    ledger.event(&c, "blocked", 10, "held by the operator");
    ledger.event(&c, "requeued", 70, "queued again");
    ledger.worker(&c, "done", 70, 80);
    ledger.finish(&c, "done", 80);
    ledger.close(80);
    let triage = ledger.triage();
    assert_eq!(problem_kinds(&triage), ["blocked_by", "held_tasks"]);
    assert_eq!(problem(&triage, "blocked_by")["duration_s"], 3600);
    assert_eq!(problem(&triage, "blocked_by")["link"], "chain:longest");
    assert_eq!(problem(&triage, "held_tasks")["duration_s"], 3600);
    assert_eq!(problem(&triage, "held_tasks")["link"], "task:T-3");
}

fn costly_run() -> Ledger {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 0);
    let b = ledger.add("beta", 0);
    let c = ledger.add("gamma", 0);
    ledger.own(&a, "src/a.rs");
    ledger.own(&c, "src/a.rs");
    ledger.worker(&a, "incomplete", 0, 30);
    let second = ledger.worker(&a, "done", 30, 60);
    ledger.event(&a, "land_started", 40, "");
    ledger.event(&a, "land_red", 45, "");
    ledger.event(&a, "land_started", 50, "");
    ledger.step(&a, &second, "check", "passed", (50, 54));
    ledger.step(&a, &second, "land", "passed", (54, 60));
    ledger.finish(&a, "done", 60);
    ledger.worker(&b, "stopped", 0, 20);
    ledger.event(&b, "cancelled", 20, "scope cut");
    ledger.finish(&b, "cancelled", 20);
    ledger.worker(&c, "done", 60, 70);
    ledger.finish(&c, "done", 70);
    ledger.close(70);
    ledger
}

#[test]
fn the_5_costliest_problems_rank_by_duration_then_candidate_order_with_units() {
    let triage = costly_run().triage();
    assert_eq!(
        problem_kinds(&triage),
        [
            "false_waits",
            "dead_workers",
            "cancelled_work",
            "landing_retries",
            "top_step"
        ]
    );
    let expected = [
        ("false_waits", "task-h", 3600, "file:src/a.rs"),
        ("dead_workers", "worker-h", 1800, "task:T-1"),
        ("cancelled_work", "worker-h", 1200, "task:T-2"),
        ("landing_retries", "task-h", 1200, "task:T-1"),
        ("top_step", "task-h", 360, "task:T-1"),
    ];
    for (kind, unit, seconds, link) in expected {
        let row = problem(&triage, kind);
        assert_eq!(
            (
                row["unit"].clone(),
                row["duration_s"].clone(),
                row["link"].clone()
            ),
            (json!(unit), json!(seconds), json!(link)),
            "{kind}"
        );
    }
    let cancelled = problem(&triage, "cancelled_work")["evidence"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(cancelled.contains("scope cut"), "{cancelled}");
    let step = problem(&triage, "top_step")["evidence"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(step.contains("land"), "{step}");
    assert_eq!(
        problem(&triage, "top_step")["preventable_by"],
        json!(["dependency"])
    );
}

fn wave_run() -> Ledger {
    let mut ledger = ledger();
    let burst: Vec<String> = ["p", "q", "r", "s", "t"]
        .iter()
        .map(|t| ledger.add(&format!("task {t}"), 0))
        .collect();
    let late: Vec<String> = ["u", "v"]
        .iter()
        .map(|t| ledger.add(&format!("late {t}"), 300))
        .collect();
    let plan = [
        (&burst[0], Some(1), 10, 50),
        (&burst[1], Some(1), 10, 60),
        (&burst[2], Some(2), 0, 5),
        (&burst[3], Some(2), 10, 20),
        (&burst[4], None, 0, 30),
        (&late[0], Some(1), 300, 320),
        (&late[1], Some(1), 310, 330),
    ];
    for (task, wave, claimed, finished) in plan {
        if let Some(wave) = wave {
            ledger.set(task, &format!("wave = {wave}, attempts = 1"));
        }
        ledger.worker(task, "done", claimed, finished);
        ledger.finish(task, "done", finished);
    }
    ledger.set(&burst[4], "attempts = 2");
    ledger.close(400);
    ledger
}

#[test]
fn parallel_waves_group_by_queue_batch_and_wave_number() {
    let triage = wave_run().triage();
    let waves = &triage["went_well"]["parallel_waves"];
    assert_eq!(waves["full"], 2);
    assert_eq!(waves["total"], 3);
    assert_eq!(
        waves["widest"],
        json!({"batch": triage["batches"][0]["index"], "wave": 1, "tasks": 2})
    );
    let one_attempt = &triage["went_well"]["one_attempt"];
    assert_eq!(one_attempt, &json!({"count": 6, "total": 7, "percent": 86}));
}

#[test]
fn went_well_omits_percentages_when_no_task_is_done() {
    let mut ledger = ledger();
    ledger.add("alpha", 0);
    let triage = ledger.triage();
    let went_well = &triage["went_well"];
    assert_eq!(
        went_well["one_attempt"],
        json!({"count": 0, "total": 0, "percent": null})
    );
    assert_eq!(
        went_well["no_failed_step"],
        json!({"count": 0, "total": 0, "percent": null})
    );
    assert_eq!(went_well["best_clean_fanout"], Value::Null);
    assert_eq!(went_well["on_or_under_estimate"]["recorded"], false);
    assert_eq!(
        triage["how_tasks_ended"],
        json!({"total": 0, "not_done": 0, "gotcha": 0, "check_first_pass": 0, "checked": 0, "rows": []})
    );
}

fn fanout_run() -> (Ledger, Vec<String>) {
    let mut ledger = ledger();
    let members: Vec<String> = ["a", "b", "c"]
        .iter()
        .map(|t| ledger.add(&format!("Port module {t}"), 0))
        .collect();
    for task in &members {
        ledger.set(task, "attempts = 1");
        let worker = ledger.worker(task, "done", 0, 10);
        ledger.step(task, &worker, "check", "passed", (8, 9));
        ledger.finish(task, "done", 10);
    }
    ledger.close(20);
    (ledger, members)
}

#[test]
fn best_clean_fanout_needs_every_member_done_in_1_attempt_without_failed_steps() {
    let (ledger, members) = fanout_run();
    let triage = ledger.triage();
    assert_eq!(
        triage["went_well"]["best_clean_fanout"],
        json!({"group": "G1", "members": 3})
    );
    assert_eq!(
        triage["went_well"]["no_failed_step"],
        json!({"count": 3, "total": 3, "percent": 100})
    );
    ledger.event(&members[1], "step_failed", 9, "check failed");
    let triage = ledger.triage();
    assert_eq!(triage["went_well"]["best_clean_fanout"], Value::Null);
    assert_eq!(
        triage["went_well"]["no_failed_step"],
        json!({"count": 2, "total": 3, "percent": 67})
    );
}

fn ended_run() -> Ledger {
    let mut ledger = ledger();
    let summaries = [
        "Built X. Not done: none. Gotchas: none.",
        "Built Y. Not done: the docs page. Gotchas: the cache needs a reset.",
        "Built Z. Gotcha: types.rs is shared.",
        "Nothing is not done. Gotchas - n/a.",
    ];
    for (i, summary) in summaries.iter().enumerate() {
        let task = ledger.add(&format!("task {i}"), 0);
        ledger.sql(
            "UPDATE tasks SET summary = ?2 WHERE task_id = ?1",
            &[&task, summary],
        );
        let worker = ledger.worker(&task, "done", 0, 10);
        let status = if i == 1 { "failed" } else { "passed" };
        if i < 2 {
            ledger.step(&task, &worker, "check", status, (8, 9));
        }
        ledger.finish(&task, "done", 10);
    }
    ledger.add("open task", 0);
    let long = ledger.add("long", 0);
    ledger.event(&long, "done", 12, "");
    ledger.sql(
        "UPDATE tasks SET summary = ?2 WHERE task_id = ?1",
        &[&long, &"é".repeat(200)],
    );
    ledger.close(20);
    ledger
}

#[test]
fn how_tasks_ended_skips_vacuous_sentences_and_sorts_open_items_first() {
    let triage = ended_run().triage();
    let rows = triage["how_tasks_ended"]["rows"].as_array().unwrap();
    let ids: Vec<&str> = rows.iter().map(|r| r["task"].as_str().unwrap()).collect();
    assert_eq!(ids, ["T-2", "T-3", "T-1", "T-4", "T-6"]);
    assert_eq!(rows[0]["not_done"], "Not done: the docs page.");
    assert_eq!(rows[0]["gotcha"], "Gotchas: the cache needs a reset.");
    assert_eq!(rows[0]["check_first_pass"], false);
    assert_eq!(rows[1]["not_done"], Value::Null);
    assert_eq!(rows[1]["gotcha"], "Gotcha: types.rs is shared.");
    assert_eq!(rows[1]["check_first_pass"], Value::Null);
    assert_eq!(
        (rows[2]["not_done"].clone(), rows[2]["gotcha"].clone()),
        (Value::Null, Value::Null)
    );
    assert_eq!(rows[2]["check_first_pass"], true);
    assert_eq!(
        (rows[3]["not_done"].clone(), rows[3]["gotcha"].clone()),
        (Value::Null, Value::Null)
    );
    let counts = &triage["how_tasks_ended"];
    assert_eq!(
        [&counts["total"], &counts["not_done"], &counts["gotcha"]],
        [5, 1, 2]
    );
    assert_eq!([&counts["check_first_pass"], &counts["checked"]], [1, 2]);
}

#[test]
fn timeline_lanes_group_tasks_under_contended_resources_and_mark_idle_gaps() {
    let mut ledger = costly_run();
    let d = ledger.add("delta", 0);
    ledger.worker(&d, "done", 200, 210);
    ledger.finish(&d, "done", 210);
    ledger.close(210);
    let lanes = ledger.triage()["lanes"].clone();
    assert_eq!(lanes["idle_gaps"].as_array().unwrap().len(), 1);
    assert_eq!(lanes["idle_gaps"][0]["duration_s"], 130 * 60);
    assert_eq!(lanes["lanes"][0]["resource"], "src/a.rs");
    let first: Vec<&str> = lanes["lanes"][0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["label"].as_str().unwrap())
        .collect();
    assert_eq!(first, ["T-1", "T-3"]);
    let gamma = &lanes["lanes"][0]["items"][1];
    assert_eq!(gamma["waits"][0]["kind"], "own_overlap");
    assert_eq!(gamma["work"]["duration_s"], 600);
    let alpha = &lanes["lanes"][0]["items"][0];
    assert_eq!(alpha["landing"]["start"], stamp(40));
    assert_eq!(lanes["lanes"][1]["resource"], Value::Null);
    assert!(!lanes["milestones"].as_array().unwrap().is_empty());
}

fn lane_items(triage: &Value) -> Vec<Value> {
    triage["lanes"]["lanes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|lane| lane["items"].as_array().unwrap().clone())
        .collect()
}

fn lane_item(triage: &Value, label: &str) -> Value {
    lane_items(triage)
        .into_iter()
        .find(|item| item["label"] == label)
        .unwrap_or_else(|| panic!("no lane item {label} in {}", triage["lanes"]))
}

#[test]
fn a_fan_out_is_1_lane_item_with_a_count_and_a_group_link() {
    let (ledger, _) = fanout_run();
    let triage = ledger.triage();
    let items = lane_items(&triage);
    assert_eq!(items.len(), 1);
    let group = &items[0];
    assert_eq!(
        (&group["id"], &group["count"], &group["link"]),
        (&json!("G1"), &json!(3), &json!("group:G1"))
    );
    assert_eq!(group["tasks"], Value::Null);
}

fn split_wait_run() -> Ledger {
    let mut ledger = ledger();
    let first = ledger.add("first", 0);
    let second = ledger.add("second", 0);
    let waiter = ledger.add("waiter", 0);
    ledger.block(&waiter, &first);
    ledger.block(&waiter, &second);
    ledger.worker(&first, "done", 0, 30);
    ledger.finish(&first, "done", 30);
    ledger.worker(&second, "done", 0, 60);
    ledger.finish(&second, "done", 60);
    ledger.worker(&waiter, "done", 60, 70);
    ledger.finish(&waiter, "done", 70);
    ledger.close(70);
    ledger
}

#[test]
fn a_task_lane_item_merges_touching_waits_of_1_kind_and_names_no_holders() {
    let triage = split_wait_run().triage();
    let waiter = lane_item(&triage, "T-3");
    assert_eq!(
        (&waiter["count"], &waiter["link"]),
        (&json!(1), &json!("task:T-3"))
    );
    assert_eq!(
        waiter["waits"],
        json!([{"kind": "blocked_by", "start": stamp(0), "end": stamp(60), "duration_s": 3600}])
    );
}

#[test]
fn problem_evidence_gives_durations_in_hours_and_minutes() {
    let triage = costly_run().triage();
    let evidence = problem(&triage, "dead_workers")["evidence"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(evidence, "1 task lost a worker, worst T-1 at 30 m");
    let idle = sweep_idle_evidence();
    assert_eq!(idle, "1 gap with no worker over 1 h, longest 2 h 10");
}

#[test]
fn problem_evidence_counts_more_than_1_in_the_plural() {
    let mut ledger = tail_run();
    let c = ledger.add("gamma", 0);
    ledger.worker(&c, "done", 200, 300);
    ledger.finish(&c, "done", 300);
    let triage = ledger.triage();
    let ready = problem(&triage, "ready_no_worker")["evidence"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(ready, "2 tasks, worst T-3 at 3 h 20");
    let idle = problem(&triage, "idle")["evidence"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(idle, "2 gaps with no worker over 1 h, longest 1 h 10");
}

fn sweep_idle_evidence() -> String {
    let mut ledger = costly_run();
    let d = ledger.add("delta", 0);
    ledger.worker(&d, "done", 200, 210);
    ledger.finish(&d, "done", 210);
    ledger.close(210);
    let triage = ledger.triage();
    problem(&triage, "idle")["evidence"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn timeline_lanes_carry_the_longest_chain_members() {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 0);
    let b = ledger.add("beta", 0);
    let c = ledger.add("gamma", 0);
    ledger.block(&b, &a);
    ledger.block(&c, &b);
    ledger.close(10);
    let lanes = ledger.triage()["lanes"].clone();
    assert_eq!(lanes["longest_chain"], json!([a, b, c]));
}

fn run_state(ledger: &Ledger, state: &str, from: i64, to: Option<i64>) {
    ledger.sql(
        "INSERT INTO run_states (run_id, state, started_at, ended_at) VALUES (?1, ?2, ?3, ?4)",
        &[&ledger.run.run_id, &state, &stamp(from), &to.map(stamp)],
    );
}

fn wait(ledger: &Ledger, task: &str, reason: (&str, Option<&str>), from: i64, to: Option<i64>) {
    ledger.sql(
        "INSERT INTO task_waits (run_id, task_id, reason, sub_reason, started_at, ended_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        &[
            &ledger.run.run_id,
            &task,
            &reason.0,
            &reason.1,
            &stamp(from),
            &to.map(stamp),
        ],
    );
}

fn message(ledger: &Ledger, task: &str, kind: &str, mail_id: &str, minute: i64) {
    ledger.sql(
        "INSERT INTO events (at, run_id, task_id, actor, kind, text, mail_id)
         VALUES (?1, ?2, ?3, 'worker', ?4, 'QUESTION: which name?', ?5)",
        &[&stamp(minute), &ledger.run.run_id, &task, &kind, &mail_id],
    );
}

#[test]
fn hours_by_state_come_from_the_recorded_states_when_they_cover_the_run() {
    let ledger = ledger();
    run_state(&ledger, "working", 0, Some(100));
    run_state(&ledger, "waiting_on_orchestrator", 100, Some(130));
    run_state(&ledger, "waiting_on_capacity", 130, Some(200));
    ledger.close(200);
    let triage = ledger.triage();
    let states = hours(&triage);
    assert_eq!(triage["hours_by_state"]["source"], "recorded");
    assert_eq!(states["working"], recorded(100 * 60));
    assert_eq!(states["waiting_on_orchestrator"], recorded(30 * 60));
    assert_eq!(states["waiting_on_capacity"], recorded(70 * 60));
    assert_eq!(states["cause_not_recorded"], recorded(0));
}

#[test]
fn hours_before_the_first_recorded_state_still_come_from_the_sweep() {
    let ledger = sweep_run();
    run_state(&ledger, "waiting_on_capacity", 250, Some(300));
    let triage = ledger.triage();
    let states = hours(&triage);
    assert_eq!(triage["hours_by_state"]["source"], "recorded_and_sweep");
    assert_eq!(states["working"], recorded(130 * 60));
    assert_eq!(states["waiting_on_capacity"], recorded(50 * 60));
    assert_eq!(states["finished_but_not_closed"], recorded(20 * 60));
    let total: u64 = states
        .as_object()
        .unwrap()
        .values()
        .filter_map(|f| f["value"].as_u64())
        .sum();
    assert_eq!(total, 300 * 60);
}

#[test]
fn waits_by_reason_sum_the_recorded_spans_of_each_reason_and_name_the_worst_task() {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 0);
    let b = ledger.add("beta", 0);
    wait(&ledger, &a, ("blocked_by", None), 0, Some(80));
    wait(&ledger, &a, ("own_overlap", None), 80, Some(120));
    wait(&ledger, &a, ("exclusive", None), 120, Some(130));
    wait(
        &ledger,
        &a,
        ("spawn_refused", Some("load_limit")),
        130,
        Some(150),
    );
    wait(&ledger, &a, ("no_worker_spawned", None), 150, Some(160));
    wait(&ledger, &b, ("no_worker_spawned", None), 0, Some(60));
    wait(&ledger, &b, ("held", Some("operator_hold")), 60, Some(65));
    wait(&ledger, &b, ("held", Some("workflow_gate")), 65, None);
    message(&ledger, &a, "question", "m1", 170);
    message(&ledger, &a, "answered", "m1", 185);
    ledger.close(200);
    let waits = ledger.triage()["waits_by_reason"].clone();
    assert_eq!(waits["recorded"], true);
    assert_eq!(waits["value"]["since"], stamp(0));
    let rows: Vec<(&str, &str, u64, &str)> = waits["value"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["reason"].as_str().unwrap(),
                r["text"].as_str().unwrap(),
                r["tasks"].as_u64().unwrap(),
                r["worst"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("gate", "2 h 15", 1, "T-2"),
            ("no_worker", "1 h 30", 2, "T-2"),
            ("dependency", "1 h 20", 1, "T-1"),
            ("own_overlap", "40 m", 1, "T-1"),
            ("question", "15 m", 1, "T-1"),
            ("exclusive", "10 m", 1, "T-1"),
            ("hold", "5 m", 1, "T-2"),
        ]
    );
}

#[test]
fn a_run_without_records_says_waits_and_idle_causes_are_not_recorded() {
    let triage = tail_run().triage();
    assert_eq!(triage["waits_by_reason"]["recorded"], false);
    assert_eq!(triage["hours_by_state"]["source"], "sweep");
    let gaps = sweep_idle_gaps(None);
    assert_eq!(gaps[0]["cause"]["recorded"], false);
}

fn sweep_idle_gaps(state_from: Option<i64>) -> Value {
    let mut ledger = ledger();
    let a = ledger.add("alpha", 0);
    ledger.worker(&a, "done", 180, 200);
    ledger.finish(&a, "done", 200);
    if let Some(from) = state_from {
        run_state(&ledger, "waiting_on_operator", from, Some(150));
        run_state(&ledger, "waiting_on_capacity", 150, Some(180));
        run_state(&ledger, "working", 180, Some(200));
    }
    ledger.close(200);
    ledger.triage()["lanes"]["idle_gaps"].clone()
}

#[test]
fn an_idle_gap_names_each_recorded_state_inside_it_and_the_part_without_a_record() {
    let gaps = sweep_idle_gaps(Some(30));
    assert_eq!(gaps.as_array().unwrap().len(), 1);
    assert_eq!(
        gaps[0]["cause"],
        json!({"recorded": true, "value": "waiting for the operator 2 h, waiting for a worker 30 m, not recorded 30 m"})
    );
}

fn grouped_run() -> Ledger {
    let mut ledger = ledger();
    let first = ledger.add("first", 0);
    let second = ledger.add("second", 0);
    let alone = ledger.add("alone", 0);
    ledger.add("untouched", 0);
    ledger.shared_worktree("ui", &[(&first, Some(30)), (&second, Some(50))]);
    ledger.worktree(&alone);
    ledger.worker(&first, "done", 0, 30);
    let closer = ledger.worker(&second, "done", 10, 70);
    ledger.worker(&alone, "done", 0, 40);
    ledger.step(&second, &closer, "check", "passed", (40, 50));
    ledger.step(&second, &closer, "recheck", "passed", (50, 55));
    ledger.step(&second, &closer, "land", "passed", (55, 65));
    ledger.step(&second, &closer, "cleanup", "passed", (65, 70));
    for (task, minute) in [(&first, 70), (&second, 70), (&alone, 40)] {
        ledger.finish(task, "done", minute);
    }
    ledger.close(80);
    ledger
}

#[test]
fn a_shared_worktree_is_1_lane_with_a_bar_per_member_and_1_landing_tail() {
    let lanes = grouped_run().triage()["lanes"].clone();
    assert_eq!(lanes["default_lanes_mode"], "worktree");
    let by_worktree = lanes["lanes_by_worktree"].as_array().unwrap();
    let labels: Vec<&Value> = by_worktree.iter().map(|lane| &lane["label"]).collect();
    assert_eq!(labels, ["G-ui (2 tasks, 1 land)", "T-3 (1 task)"]);
    let items = by_worktree[0]["items"].as_array().unwrap();
    let bars: Vec<(&Value, &Value, &Value)> = items
        .iter()
        .map(|i| (&i["label"], &i["work"]["end"], &i["landing"]["start"]))
        .collect();
    assert_eq!(
        bars,
        [
            (&json!("T-1"), &json!(stamp(30)), &Value::Null),
            (&json!("T-2"), &json!(stamp(50)), &Value::Null),
            (
                &json!("recheck, land and cleanup"),
                &Value::Null,
                &json!(stamp(50))
            ),
        ]
    );
    assert_eq!(items[2]["landing"]["end"], stamp(70));
}

#[test]
fn went_well_counts_worktrees_and_the_tasks_in_each() {
    let went_well = grouped_run().triage()["went_well"].clone();
    assert_eq!(went_well["worktrees_used"], 2);
    assert_eq!(went_well["workers_per_worktree"], 1.5);
}

#[test]
fn a_run_without_worktrees_shows_lanes_by_resource() {
    let triage = split_wait_run().triage();
    assert_eq!(triage["lanes"]["default_lanes_mode"], "resource");
    assert_eq!(triage["lanes"]["lanes_by_worktree"], json!([]));
    assert_eq!(triage["went_well"]["worktrees_used"], 0);
    assert_eq!(triage["went_well"]["workers_per_worktree"], 0.0);
}

#[test]
fn only_the_24_costliest_single_task_lanes_are_sent_and_the_rest_are_counted() {
    let mut ledger = grouped_run();
    for minutes in 41..=70 {
        let task = ledger.add(&format!("solo {minutes}"), 0);
        ledger.worktree(&task);
        ledger.worker(&task, "done", 0, minutes);
        ledger.finish(&task, "done", minutes);
    }
    let lanes = ledger.triage()["lanes"].clone();
    let labels: Vec<&str> = lanes["lanes_by_worktree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|lane| lane["label"].as_str().unwrap())
        .collect();
    let costliest: Vec<String> = (11..=34).map(|seq| format!("T-{seq} (1 task)")).collect();
    assert_eq!(labels[0], "G-ui (2 tasks, 1 land)");
    assert_eq!(labels[1..], costliest);
    assert_eq!(lanes["worktree_lanes_hidden"], 7);
}

fn cancelled_overlap_run() -> Ledger {
    let mut ledger = ledger();
    let first = ledger.add("first", 0);
    let second = ledger.add("second", 0);
    let dropped = ledger.add("dropped", 0);
    let behind_dropped = ledger.add("behind dropped", 40);
    for task in [&first, &second, &dropped] {
        ledger.own(task, "src/a.rs");
    }
    ledger.worker(&first, "done", 0, 30);
    ledger.finish(&first, "done", 30);
    ledger.worker(&second, "done", 30, 40);
    ledger.finish(&second, "done", 40);
    ledger.own(&dropped, "src/b.rs");
    ledger.own(&behind_dropped, "src/b.rs");
    ledger.worker(&dropped, "done", 40, 55);
    ledger.finish(&dropped, "cancelled", 55);
    ledger.worker(&behind_dropped, "done", 55, 60);
    ledger.finish(&behind_dropped, "done", 60);
    ledger
}

#[test]
fn triage_and_plan_give_the_same_false_waiting_and_leave_out_cancelled_tasks() {
    let ledger = cancelled_overlap_run();
    ledger.close(60);
    let board = ledger.board(None);
    let verdicts = &board["verdicts"];
    assert_eq!(verdicts["plan"]["false_wait_s"], 30 * 60);
    let false_waits = problem(&verdicts["triage"], "false_waits");
    assert_eq!(false_waits["duration_s"], 30 * 60);
    assert_eq!(false_waits["link"], "file:src/a.rs");
}

#[test]
fn triage_and_plan_count_an_open_false_wait_up_to_the_time_of_the_board() {
    let mut ledger = ledger();
    let holder = ledger.add("holder", 0);
    let waiter = ledger.add("waiter", 0);
    ledger.own(&holder, "src/a.rs");
    ledger.own(&waiter, "src/a.rs");
    ledger.open_worker(&holder, 10);
    for (as_of, waited_min) in [(None, 590), (Some(300), 290)] {
        let board = ledger.board(as_of);
        let verdicts = &board["verdicts"];
        let false_waits = problem(&verdicts["triage"], "false_waits");
        assert_eq!(false_waits["duration_s"], waited_min * 60);
        assert_eq!(verdicts["plan"]["false_wait_s"], waited_min * 60);
    }
}

#[test]
fn an_open_hold_of_an_active_run_grows_up_to_the_time_of_the_board() {
    let mut ledger = ledger();
    let held = ledger.add("held", 0);
    ledger.event(&held, "blocked", 100, "held by the operator");
    for (as_of, held_min) in [(None, 500), (Some(300), 200)] {
        let triage = ledger.triage_at(as_of);
        assert_eq!(problem(&triage, "held_tasks")["duration_s"], held_min * 60);
        assert_eq!(
            hours(&triage)["waiting_on_operator"],
            recorded(held_min as u64 * 60)
        );
    }
}

#[test]
fn an_open_wait_ends_at_the_right_edge_of_the_lanes() {
    let mut ledger = ledger();
    ledger.add("waiter", 0);
    for close_min in [None, Some(200)] {
        if let Some(minute) = close_min {
            ledger.close(minute);
        }
        let triage = ledger.triage();
        let edge = stamp(close_min.unwrap_or(600));
        assert_eq!(triage["lanes"]["window"]["end"], edge);
        assert_eq!(lane_item(&triage, "T-1")["waits"][0]["end"], edge);
    }
}

#[test]
fn only_a_check_that_passed_on_round_1_is_a_first_pass() {
    let mut ledger = ledger();
    for (title, status, rounds) in [
        ("first round", "passed", 1),
        ("third round", "passed", 3),
        ("no check to run", "not_applicable", 1),
    ] {
        let task = ledger.add(title, 0);
        ledger.set(&task, "summary = 'Built it.'");
        let worker = ledger.worker(&task, "done", 0, 10);
        ledger.step(&task, &worker, "check", status, (8, 9));
        ledger.sql(
            "UPDATE task_steps SET rounds = ?2 WHERE task_id = ?1",
            &[&task, &rounds],
        );
        ledger.finish(&task, "done", 10);
    }
    let ended = ledger.triage()["how_tasks_ended"].clone();
    let marks: Vec<&Value> = ended["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| &row["check_first_pass"])
        .collect();
    assert_eq!(marks, [&json!(true), &json!(false), &Value::Null]);
    assert_eq!([&ended["check_first_pass"], &ended["checked"]], [1, 2]);
    let dives: Vec<Value> = (1..=3)
        .map(|seq| ledger.task_dive(&format!("T-{seq}"))["check_first_pass"].clone())
        .collect();
    assert_eq!(dives, [json!(true), json!(false), Value::Null]);
}

fn gotcha_of(summary: &str) -> Value {
    let mut ledger = ledger();
    let task = ledger.add("alpha", 0);
    ledger.sql(
        "UPDATE tasks SET summary = ?2 WHERE task_id = ?1",
        &[&task, &summary],
    );
    ledger.triage()["how_tasks_ended"]["rows"][0]["gotcha"].clone()
}

#[test]
fn a_gotcha_heading_shows_the_text_that_follows_it() {
    for (summary, gotcha) in [
        (
            "DECISIONS: none. GOTCHAS: 1. The cache needs a reset. 2. It is slow.",
            "GOTCHAS: The cache needs a reset.",
        ),
        (
            "Gotchas:\n- Remove the old line by hand.\nNot done: the docs.",
            "Gotchas: Remove the old line by hand.",
        ),
        (
            "Gotchas:\nG1: The caller filters the owners.",
            "Gotchas: G1: The caller filters the owners.",
        ),
    ] {
        assert_eq!(gotcha_of(summary), gotcha, "{summary}");
    }
}

#[test]
fn a_gotcha_heading_without_text_gives_no_gotcha() {
    for summary in [
        "Built it. Gotchas:",
        "Gotchas:\n- None.",
        "GOTCHAS: 1. none",
        "Gotchas:\nNot done: the docs.",
    ] {
        assert_eq!(gotcha_of(summary), Value::Null, "{summary}");
    }
}
