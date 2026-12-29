use std::path::Path;

use horch_core::clock::civil::{DateTime, Duration, Utc};
use horch_core::runtime::{MapEnv, RuntimeContext};
use horch_core::taskledger::model::{Actor, TaskKind};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::{self, Store};
use horch_core::telemetry::query::run_board::types::{BoardParams, Fact};
use horch_core::telemetry::query::run_board::{
    query_run_board, query_run_list, query_task_dive, RunBoardMiss,
};
use serde_json::{json, Value};

struct Ledger {
    dir: tempfile::TempDir,
    store: Store,
    run: Run,
}

fn t0() -> DateTime<Utc> {
    horch_core::clock::parse("2026-12-01T10:00:00Z").unwrap()
}

fn at(minutes: i64) -> DateTime<Utc> {
    t0() + Duration::minutes(minutes)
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
                    workspace_id: Some("ws1".into()),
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

    fn add(&mut self, title: &str, persona: &str, created_min: i64) -> String {
        let new = NewTask::work(title, &format!("tickets/{title}.md"), persona);
        self.add_task(new, created_min)
    }

    fn add_task(&mut self, new: NewTask, created_min: i64) -> String {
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

    fn event(&self, task: &str, kind: &str, minute: i64) {
        self.sql(
            "INSERT INTO events (at, run_id, task_id, actor, kind, text) VALUES (?1, ?2, ?3, 'horch', ?4, '')",
            &[&stamp(minute), &self.run.run_id, &task, &kind],
        );
    }

    fn block(&self, task: &str, blocker: &str) {
        self.sql(
            "INSERT INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
            &[&task, &blocker],
        );
    }

    fn worker(&self, task: &str, claimed_min: i64, ended_min: Option<i64>) {
        let id = format!("w-{task}-{claimed_min}");
        let ended = ended_min.map(stamp);
        let status = if ended.is_some() { "done" } else { "working" };
        self.sql(
            "INSERT INTO workers (worker_id, run_id, persona, host, task_id, status, claimed_at, ended_at, legacy_record_id)
             VALUES (?1, ?2, 'dev', 'local', ?3, ?4, ?5, ?6, ?7)",
            &[&id, &self.run.run_id, &task, &status, &stamp(claimed_min), &ended, &format!("rec-{task}")],
        );
    }

    fn read_only(&self) -> Store {
        Store::open_read_only(&self.dir.path().join("ledger.sqlite3")).unwrap()
    }

    fn board(&self, as_of: Option<i64>) -> Value {
        let store = self.read_only();
        let params = BoardParams {
            as_of: as_of.map(at),
            ..BoardParams::live(at(600))
        };
        serde_json::to_value(query_run_board(store.conn(), "board", &params).unwrap()).unwrap()
    }
}

fn task<'a>(board: &'a Value, id: &str) -> &'a Value {
    board["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .unwrap_or_else(|| panic!("no task {id} on the board"))
}

fn state_at(ledger: &Ledger, id: &str, minute: i64) -> Value {
    task(&ledger.board(Some(minute)), id)["state"].clone()
}

#[test]
fn fact_serializes_a_boolean_recorded_flag_with_value_or_reason() {
    let recorded = serde_json::to_value(Fact::recorded(7)).unwrap();
    let missing = serde_json::to_value(Fact::<u64>::not_recorded("not yet")).unwrap();
    assert_eq!(recorded, json!({"recorded": true, "value": 7}));
    assert_eq!(missing, json!({"recorded": false, "reason": "not yet"}));
}

#[test]
fn board_reads_the_ledger_read_only_and_leaves_its_bytes_unchanged() {
    let mut ledger = ledger();
    ledger.add("alpha", "dev", 1);
    let db = ledger.dir.path().join("ledger.sqlite3");
    let before = std::fs::read(&db).unwrap();
    let env = MapEnv::new("/").with("HORCH_LEDGER_DB", &db.to_string_lossy());
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let store = taskledger::open_existing_read_only(&ctx).unwrap().unwrap();
    let board = query_run_board(store.conn(), "board", &BoardParams::live(at(60))).unwrap();
    let write = store.conn().execute("UPDATE tasks SET title = 'x'", []);
    assert!(write.is_err(), "the board connection must refuse writes");
    assert_eq!(std::fs::read(&db).unwrap(), before);
    let json = serde_json::to_value(board).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["run"]["slug"], "board");
    assert_eq!(json["generated_at"], "2026-12-01T11:00:00Z");
}

#[test]
fn an_unknown_run_is_a_typed_no_run_miss() {
    let ledger = ledger();
    let store = ledger.read_only();
    let err = query_run_board(store.conn(), "nope", &BoardParams::live(at(1))).unwrap_err();
    assert_eq!(
        err.downcast_ref::<RunBoardMiss>(),
        Some(&RunBoardMiss::NoRun { run: "nope".into() })
    );
    assert_eq!(err.to_string(), "no run `nope`");
}

#[test]
fn rule_1_live_state_follows_status_and_held_reason() {
    let mut ledger = ledger();
    let ids: Vec<String> = ["a", "b", "c", "d", "e", "f"]
        .iter()
        .enumerate()
        .map(|(i, t)| ledger.add(t, "dev", i as i64))
        .collect();
    ledger.set(
        &ids[0],
        "status = 'done', finished_at = '2026-12-01T10:30:00Z'",
    );
    ledger.set(&ids[1], "status = 'cancelled'");
    ledger.set(&ids[2], "held_reason = 'operator: wait'");
    ledger.set(&ids[3], "status = 'landing'");
    ledger.set(&ids[4], "status = 'running'");
    ledger.set(&ids[5], "held_reason = 'gate: Ship?'");
    let board = ledger.board(None);
    let states: Vec<(Value, Value)> = ids
        .iter()
        .map(|id| {
            (
                task(&board, id)["state"].clone(),
                task(&board, id)["held_kind"].clone(),
            )
        })
        .collect();
    assert_eq!(
        states,
        vec![
            (json!("done"), Value::Null),
            (json!("cancelled"), Value::Null),
            (json!("held"), json!("operator_hold")),
            (json!("landing"), Value::Null),
            (json!("running"), Value::Null),
            (json!("held"), json!("workflow_gate")),
        ]
    );
}

#[test]
fn rule_1_replays_events_in_order_for_a_past_as_of() {
    let mut ledger = ledger();
    let id = ledger.add("alpha", "dev", 10);
    for (kind, minute) in [
        ("claimed", 20),
        ("land_started", 30),
        ("land_red", 40),
        ("unlanded", 50),
        ("requeued", 60),
        ("claimed", 70),
        ("done", 80),
    ] {
        ledger.event(&id, kind, minute);
    }
    ledger.set(&id, "status = 'done', finished_at = '2026-12-01T11:20:00Z'");
    let replayed: Vec<Value> = [5, 10, 25, 35, 45, 55, 65, 75, 85]
        .iter()
        .map(|m| state_at(&ledger, &id, *m))
        .collect();
    assert_eq!(
        replayed,
        [
            "future", "queued", "running", "landing", "running", "held", "queued", "running",
            "done"
        ]
        .map(|s| json!(s))
    );
}

#[test]
fn rule_1_uses_finished_at_when_an_imported_task_has_no_terminal_event() {
    let mut ledger = ledger();
    let id = ledger.add("alpha", "dev", 0);
    ledger.set(
        &id,
        "status = 'cancelled', finished_at = '2026-12-01T10:30:00Z'",
    );
    assert_eq!(state_at(&ledger, &id, 20), json!("queued"));
    assert_eq!(state_at(&ledger, &id, 40), json!("cancelled"));
}

#[test]
fn review_tasks_fold_into_their_parent_and_orphans_stay_visible() {
    let mut ledger = ledger();
    let parent = ledger.add("alpha", "dev", 0);
    let mut review = NewTask::work("review alpha", "tickets/review.md", "reviewer");
    review.kind = TaskKind::Review;
    let folded = ledger.add_task(review, 1);
    ledger.set(&folded, &format!("parent_task_id = '{parent}'"));
    let mut orphan = NewTask::work("review lost", "tickets/lost.md", "reviewer");
    orphan.kind = TaskKind::Review;
    let orphan = ledger.add_task(orphan, 2);
    ledger.set(&orphan, "parent_task_id = NULL");
    let board = ledger.board(None);
    let ids: Vec<&str> = board["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![parent.as_str(), orphan.as_str()]);
    assert_eq!(task(&board, &parent)["reviews"], json!([folded]));
    assert_eq!(task(&board, &parent)["review_labels"], json!(["T-2"]));
}

#[test]
fn a_burst_of_5_tasks_is_1_batch_and_the_rest_group_by_date() {
    let mut ledger = ledger();
    let burst: Vec<String> = (0..5)
        .map(|i| ledger.add(&format!("burst{i}"), "dev", i))
        .collect();
    let later = ledger.add("later", "dev", 60 * 24);
    let board = ledger.board(None);
    assert_eq!(
        board["batches"],
        json!([
            {"index": 0, "label": "queued together · 12-01 10:00", "burst": true, "tasks": burst},
            {"index": 1, "label": "added 1 by 1 · 12-02", "burst": false, "tasks": [later]},
        ])
    );
}

#[test]
fn a_burst_holds_gaps_of_120_s_and_a_gap_of_121_s_ends_it() {
    let mut ledger = ledger();
    let joined: Vec<String> = [0, 2, 4, 6, 8]
        .map(|minute| ledger.add(&format!("joined{minute}"), "dev", minute))
        .to_vec();
    let next_day = 60 * 24;
    let split: Vec<String> = [0, 2, 4, 6, 8]
        .map(|minute| ledger.add(&format!("split{minute}"), "dev", next_day + minute))
        .to_vec();
    ledger.set(&split[4], "created_at = '2026-12-02T10:08:01Z'");
    assert_eq!(
        ledger.board(None)["batches"],
        json!([
            {"index": 0, "label": "queued together · 12-01 10:00", "burst": true, "tasks": joined},
            {"index": 1, "label": "added 1 by 1 · 12-02", "burst": false, "tasks": split},
        ])
    );
}

#[test]
fn columns_use_waves_when_a_batch_has_2_waves_else_blocked_by_depth() {
    let mut ledger = ledger();
    let first = ledger.add("first", "dev", 0);
    let second = ledger.add("second", "dev", 60 * 24);
    ledger.block(&second, &first);
    let waved: Vec<String> = (0..5)
        .map(|i| ledger.add(&format!("waved{i}"), "dev", 60 * 48 + i))
        .collect();
    for (i, id) in waved.iter().enumerate() {
        ledger.set(id, &format!("wave = {}", 1 + i as i64 % 2));
    }
    let board = ledger.board(None);
    let column = |id: &str| task(&board, id)["column"].clone();
    assert_eq!(column(&first), json!("d0"));
    assert_eq!(column(&second), json!("d0"));
    assert_eq!(column(&waved[0]), json!("W1"));
    assert_eq!(column(&waved[1]), json!("W2"));
}

#[test]
fn depth_counts_blockers_inside_the_same_batch() {
    let mut ledger = ledger();
    let ids: Vec<String> = (0..5)
        .map(|i| ledger.add(&format!("t{i}"), "dev", i))
        .collect();
    ledger.block(&ids[1], &ids[0]);
    ledger.block(&ids[2], &ids[1]);
    let board = ledger.board(None);
    let columns: Vec<Value> = ids
        .iter()
        .map(|id| task(&board, id)["column"].clone())
        .collect();
    assert_eq!(columns, ["d0", "d1", "d2", "d0", "d0"].map(|c| json!(c)));
}

#[test]
fn three_tasks_with_the_same_title_pattern_persona_blockers_and_column_form_a_fan_out_group() {
    let mut ledger = ledger();
    let ported: Vec<String> = [
        "A1: Port module alpha",
        "A2-x: Port  module beta",
        "Port module gamma",
    ]
    .iter()
    .zip([0, 600, 610])
    .map(|(t, minute)| ledger.add(t, "dev", minute))
    .collect();
    ledger.add("Port module delta", "other", 3000);
    ledger.add("Write docs", "dev", 3600);
    let board = ledger.board(None);
    assert_eq!(
        board["groups"],
        json!([{
            "id": "G1",
            "title_pattern": "Port module alpha +2",
            "persona": "dev",
            "blocked_by": [],
            "column": "d0",
            "tasks": ported,
            "members": [
                { "state": "queued", "wait_s": 36000, "work_s": 0 },
                { "state": "queued", "wait_s": 0, "work_s": 0 },
                { "state": "future", "wait_s": 0, "work_s": 0 },
            ],
        }])
    );
    assert_eq!(task(&board, &ported[2])["group"], json!("G1"));
}

#[test]
fn the_board_json_is_byte_for_byte_the_same_on_each_build() {
    let mut ledger = ledger();
    let a = ledger.add("alpha", "dev", 0);
    let b = ledger.add("beta", "dev", 1);
    ledger.block(&b, &a);
    ledger.worker(&a, 5, None);
    let store = ledger.read_only();
    let params = BoardParams::live(at(90));
    let first =
        serde_json::to_string(&query_run_board(store.conn(), "board", &params).unwrap()).unwrap();
    let second =
        serde_json::to_string(&query_run_board(store.conn(), "board", &params).unwrap()).unwrap();
    assert_eq!(first, second);
}

#[test]
fn a_running_task_carries_the_record_id_of_its_working_worker() {
    let mut ledger = ledger();
    let id = ledger.add("alpha", "dev", 0);
    ledger.set(&id, "status = 'running'");
    ledger.worker(&id, 5, None);
    assert_eq!(
        task(&ledger.board(None), &id)["record_id"],
        json!(format!("rec-{id}"))
    );
}

#[test]
fn wait_segments_split_a_queued_span_into_blocked_by_then_own_overlap() {
    let mut ledger = ledger();
    let mut first = NewTask::work("first", "tickets/first.md", "dev");
    first.own = vec!["src/a".into()];
    let first = ledger.add_task(first, 0);
    let mut holder = NewTask::work("holder", "tickets/holder.md", "dev");
    holder.own = vec!["src/a/b.rs".into()];
    let holder = ledger.add_task(holder, 0);
    let mut waiter = NewTask::work("waiter", "tickets/waiter.md", "dev");
    waiter.own = vec!["src/a/".into()];
    let waiter = ledger.add_task(waiter, 0);
    ledger.block(&waiter, &first);
    ledger.set(
        &first,
        "status = 'done', finished_at = '2026-12-01T10:10:00Z'",
    );
    ledger.worker(&first, 0, Some(10));
    ledger.worker(&holder, 5, Some(30));
    ledger.worker(&waiter, 30, None);
    let store = ledger.read_only();
    let dive = query_task_dive(store.conn(), "board", &waiter, &BoardParams::live(at(60))).unwrap();
    let segments = serde_json::to_value(dive).unwrap()["waits"]["value"]["segments"].clone();
    assert_eq!(
        segments,
        json!([
            {"kind": "blocked_by", "start": "2026-12-01T10:00:00Z", "end": "2026-12-01T10:10:00Z", "duration_s": 600, "holders": [first]},
            {"kind": "own_overlap", "start": "2026-12-01T10:10:00Z", "end": "2026-12-01T10:30:00Z", "duration_s": 1200, "holders": [holder]},
        ])
    );
}

#[test]
fn unrecorded_signals_say_not_recorded_with_a_reason() {
    let mut ledger = ledger();
    let id = ledger.add("alpha", "dev", 0);
    let store = ledger.read_only();
    let dive = serde_json::to_value(
        query_task_dive(store.conn(), "board", &id, &BoardParams::live(at(5))).unwrap(),
    )
    .unwrap();
    for field in [
        "compactions",
        "questions",
        "holds",
        "recorded_waits",
        "conflicts",
        "estimate",
        "changed_files",
    ] {
        assert_eq!(dive[field]["recorded"], json!(false), "{field}");
        assert!(
            dive[field]["reason"]
                .as_str()
                .is_some_and(|r| !r.is_empty()),
            "{field}"
        );
    }
}

#[test]
fn the_run_list_groups_by_workspace_and_picks_the_active_run() {
    let mut ledger = ledger();
    let id = ledger.add("alpha", "dev", 0);
    ledger.set(&id, "status = 'done', finished_at = '2026-12-01T10:30:00Z'");
    ledger.add("beta", "dev", 1);
    let store = ledger.read_only();
    let list = serde_json::to_value(query_run_list(store.conn(), None, at(60)).unwrap()).unwrap();
    assert_eq!(list["default_run"], "board");
    assert_eq!(list["default_mode"], "checkin");
    assert_eq!(list["workspaces"][0]["label"], "ws1");
    assert_eq!(
        list["workspaces"][0]["runs"][0]["headline"]["text"],
        "no estimate (1/2 tasks) · 1 task left, no estimate · lands in: no estimate · waits on you: 0 held (questions/gates not recorded yet)"
    );
    assert_eq!(
        list["workspaces"][0]["runs"][0]["stage_line"]["current"],
        "build"
    );
}

fn history_run(ledger: &mut Ledger, slug: &str, status: &str) {
    let new = NewRun {
        slug: slug.into(),
        ..Default::default()
    };
    let run = ledger
        .store
        .immediate(|tx| runs::create(tx, Path::new("/repo"), &new))
        .unwrap();
    ledger.sql(
        "UPDATE runs SET status = ?2, started_at = ?3, ended_at = ?3 WHERE run_id = ?1",
        &[&run.run_id, &status, &stamp(-60)],
    );
}

#[test]
fn an_abandoned_run_is_not_in_the_project_history() {
    let mut ledger = ledger();
    history_run(&mut ledger, "finished", "done");
    history_run(&mut ledger, "dropped", "abandoned");
    assert_eq!(
        ledger.board(None)["verdicts"]["plan"]["project_runs"],
        json!(2)
    );
}

#[test]
fn a_ledger_from_before_schema_v15_still_gives_a_board() {
    let mut ledger = ledger();
    let id = ledger.add("alpha", "dev", 0);
    ledger
        .store
        .conn()
        .execute_batch(
            "DROP TABLE worktree_group_tasks;
             DROP INDEX worktrees_one_open_group;
             ALTER TABLE worktrees DROP COLUMN group_name;
             ALTER TABLE tasks DROP COLUMN worktree_group;",
        )
        .unwrap();
    let before_v15 = ledger.board(None);
    assert_eq!(task(&before_v15, &id)["title"], "alpha");
    assert_eq!(
        before_v15["verdicts"]["triage"]["lanes"]["default_lanes_mode"],
        "resource"
    );
}
