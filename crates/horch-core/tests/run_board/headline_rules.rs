use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::Store;
use horch_core::telemetry::query::run_board::types::BoardParams;
use horch_core::telemetry::query::run_board::{query_run_board, query_run_list};
use serde_json::{json, Value};

const NOW_MIN: i64 = 600;
const WORKSPACE: &str = "ws-shared";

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

fn new_run(store: &mut Store, slug: &str, started_min: i64) -> Run {
    let run = store
        .immediate(|tx| {
            runs::create(
                tx,
                Path::new("/repo"),
                &NewRun {
                    slug: slug.into(),
                    run_branch: Some(format!("fleet/{slug}")),
                    workspace_id: Some(WORKSPACE.into()),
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

    fn run_in(&mut self, slug: &str, started_min: i64) -> Run {
        new_run(&mut self.store, slug, started_min)
    }

    fn add(&mut self, persona: &str, created_min: i64) -> String {
        let run = self.run.clone();
        self.add_in(&run, persona, created_min)
    }

    fn add_in(&mut self, run: &Run, persona: &str, created_min: i64) -> String {
        let title = format!("{persona}-{created_min}");
        let new = NewTask::work(&title, &format!("tickets/{title}.md"), persona);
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
            "INSERT INTO workers (worker_id, run_id, persona, role, host, task_id, status, claimed_at, ended_at)
             VALUES (?1, ?2, 'dev', 'dev-1', 'local', ?3, ?4, ?5, ?6)",
            &[
                &format!("w-{task}-{claimed_min}"),
                &run_id,
                &task,
                &status,
                &stamp(claimed_min),
                &ended,
            ],
        );
    }

    fn running(&self, task: &str, claimed_min: i64) {
        self.sql(
            "UPDATE tasks SET status = 'running' WHERE task_id = ?1",
            &[&task],
        );
        self.worker(task, claimed_min, None);
    }

    fn finished(&self, task: &str, claimed_min: i64, finished_min: i64) {
        self.sql(
            "UPDATE tasks SET status = 'done', finished_at = ?2 WHERE task_id = ?1",
            &[&task, &stamp(finished_min)],
        );
        self.worker(task, claimed_min, Some(finished_min));
    }

    fn held(&self, task: &str) {
        self.sql(
            "UPDATE tasks SET held_reason = 'land conflict' WHERE task_id = ?1",
            &[&task],
        );
    }

    fn gate(&self, run: &Run, started_min: i64, ended_min: i64) {
        self.sql(
            "INSERT INTO run_gates (run_id, tip_sha, command, exit_code, started_at, ended_at)
             VALUES (?1, 'abc', 'just gate', 0, ?2, ?3)",
            &[&run.run_id, &stamp(started_min), &stamp(ended_min)],
        );
    }

    fn close(&self, run: &Run, ended_min: i64) {
        self.sql(
            "UPDATE runs SET status = 'done', ended_at = ?2 WHERE run_id = ?1",
            &[&run.run_id, &stamp(ended_min)],
        );
    }

    fn open_pr(&self) {
        self.sql(
            "UPDATE runs SET remote = 'origin' WHERE run_id = ?1",
            &[&self.run.run_id],
        );
    }

    fn past_run(&mut self, slug: &str, start: i64, idle_min: i64) {
        let past = self.run_in(slug, start);
        let task = self.add_in(&past, "dev", start);
        self.finished(&task, start + idle_min, start + idle_min + 60);
        let work_end = start + idle_min + 60;
        self.gate(&past, work_end, work_end + 5);
        self.close(&past, work_end + 15);
    }

    fn three_past_runs(&mut self) {
        self.past_run("past-a", -3000, 30);
        self.past_run("past-b", -2000, 60);
        self.past_run("past-c", -1000, 90);
    }

    fn board(&self) -> Value {
        let store = Store::open_read_only(&self.dir.path().join("ledger.sqlite3")).unwrap();
        let board =
            query_run_board(store.conn(), "board", &BoardParams::live(at(NOW_MIN))).unwrap();
        serde_json::to_value(board).unwrap()
    }

    fn workspace(&self) -> Value {
        let store = Store::open_read_only(&self.dir.path().join("ledger.sqlite3")).unwrap();
        let list = query_run_list(store.conn(), None, at(NOW_MIN)).unwrap();
        let list = serde_json::to_value(list).unwrap();
        list["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["label"] == WORKSPACE)
            .unwrap()
            .clone()
    }
}

fn headline_parts(board: &Value) -> Vec<String> {
    board["headline"]["text"]
        .as_str()
        .unwrap()
        .split(" · ")
        .map(String::from)
        .collect()
}

fn small_done_and_big_open(open_personas: [&str; 2]) -> Ledger {
    let mut ledger = ledger();
    let past = ledger.run_in("past", -2000);
    for n in 0..3 {
        let big = ledger.add_in(&past, "big", -2000 + n);
        ledger.finished(&big, -1900, -1600);
    }
    ledger.close(&past, -1000);
    for n in 0..8 {
        let small = ledger.add("small", n);
        ledger.finished(&small, n * 10, n * 10 + 10);
    }
    for persona in open_personas {
        ledger.add(persona, 100);
    }
    ledger
}

fn one_running_one_queued(ledger: &mut Ledger, live_worker: bool) {
    let running = ledger.add("dev", 500);
    ledger.add("dev", 500);
    if live_worker {
        ledger.running(&running, 590);
    }
}

fn estimate_of(fact: &Value) -> Value {
    assert_eq!(fact["recorded"], true, "{fact}");
    fact["value"].clone()
}

fn range(p25: u64, p50: u64, p75: u64) -> Value {
    json!({ "status": "range", "p25": p25, "p50": p50, "p75": p75 })
}

#[test]
fn two_huge_open_tasks_keep_eight_small_done_tasks_far_from_80_percent() {
    let board = small_done_and_big_open(["big", "big"]).board();
    let parts = headline_parts(&board);
    assert_eq!(parts[0], "12 % done by work time (8/10 tasks)");
    assert_eq!(parts[1], "2 tasks left, about 10 worker-hours");
}

#[test]
fn a_thin_history_open_task_turns_done_by_work_time_into_no_estimate() {
    let board = small_done_and_big_open(["big", "nobody"]).board();
    let parts = headline_parts(&board);
    assert_eq!(parts[0], "no estimate (8/10 tasks)");
    assert_eq!(
        parts[1],
        "2 tasks left, at least 5 worker-hours (1 no estimate)"
    );
    assert_eq!(
        board["headline"]["done_by_work_time"]["target"],
        "checkin-card-3"
    );
    assert_eq!(board["headline"]["left"]["target"], "checkin-card-3");
}

#[test]
fn open_tasks_with_no_history_at_all_say_no_estimate_for_worker_hours() {
    let board = small_done_and_big_open(["nobody", "nobody"]).board();
    assert_eq!(headline_parts(&board)[1], "2 tasks left, no estimate");
}

#[test]
fn a_local_only_run_with_3_past_runs_lands_in_a_full_range() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    let ttl = ledger.board()["time_to_land"].clone();
    assert_eq!(ttl["target"], "run_closed");
    assert_eq!(estimate_of(&ttl["task_work"]), range(3600, 3600, 3600));
    assert_eq!(
        estimate_of(&ttl["finish_tail"]["run_gate"]),
        range(300, 300, 300)
    );
    assert_eq!(
        estimate_of(&ttl["finish_tail"]["ci"])["status"],
        "not_applicable"
    );
    assert_eq!(
        estimate_of(&ttl["finish_tail"]["merge_wait"]),
        range(600, 600, 600)
    );
    assert_eq!(
        ttl["total"],
        json!({ "status": "range", "low_s": 12450, "high_s": 15750 })
    );
}

#[test]
fn expected_waiting_adds_the_capacity_queue_to_the_waiting_ratio_of_past_runs() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    let waiting = estimate_of(&ledger.board()["time_to_land"]["expected_waiting"]);
    assert_eq!(waiting["live_workers"], 1);
    assert_eq!(waiting["capacity_queue"], json!([3000, 3000, 3000]));
    assert_eq!(waiting["historical_wait"], json!([4950, 6600, 8250]));
    assert_eq!(waiting["wait_reasons_recorded"], false);
    assert_eq!(waiting["source_label"], "from past runs");
    assert_eq!(waiting["estimate"], range(7950, 9600, 11250));
}

#[test]
fn the_headline_formats_the_wall_time_to_land_and_links_to_the_breakdown() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    let board = ledger.board();
    assert_eq!(headline_parts(&board)[2], "lands in 3 h 27 to 4 h 22");
    assert_eq!(
        board["headline"]["lands_in"]["target"],
        "checkin-time-to-land"
    );
}

#[test]
fn zero_live_workers_leave_expected_waiting_without_an_estimate() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, false);
    let ttl = ledger.board()["time_to_land"].clone();
    let waiting = estimate_of(&ttl["expected_waiting"]);
    assert_eq!(waiting["live_workers"], 0);
    assert_eq!(
        waiting["estimate"],
        json!({ "status": "no_estimate", "reason": "0 live workers running now" })
    );
    assert_eq!(ttl["total"]["status"], "at_least");
    assert_eq!(ttl["total"]["missing"], json!(["expected waiting"]));
}

#[test]
fn a_pr_run_has_ci_and_merge_wait_not_recorded_and_lands_in_at_least() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    ledger.open_pr();
    let board = ledger.board();
    let ttl = &board["time_to_land"];
    assert_eq!(ttl["target"], "pr_merged");
    assert_eq!(ttl["finish_tail"]["ci"]["recorded"], false);
    assert_eq!(ttl["finish_tail"]["merge_wait"]["recorded"], false);
    assert_eq!(
        ttl["total"],
        json!({ "status": "at_least", "low_s": 11850, "high_s": 15150, "missing": ["CI", "merge wait"] })
    );
    assert_eq!(
        headline_parts(&board)[2],
        "lands in at least 3 h 17 to 4 h 12"
    );
}

#[test]
fn fewer_than_3_past_runs_give_no_gate_estimate_and_at_least_the_capacity_queue() {
    let mut ledger = ledger();
    ledger.past_run("past-a", -3000, 30);
    for n in 0..3 {
        let done = ledger.add("dev", n);
        ledger.finished(&done, n * 100, n * 100 + 60);
    }
    one_running_one_queued(&mut ledger, true);
    let ttl = ledger.board()["time_to_land"].clone();
    assert_eq!(
        estimate_of(&ttl["finish_tail"]["run_gate"])["status"],
        "no_estimate"
    );
    assert_eq!(
        estimate_of(&ttl["expected_waiting"])["estimate"],
        json!({ "status": "at_least", "p25": 3000, "p50": 3000, "p75": 3000, "missing": ["expected waiting"] })
    );
}

#[test]
fn a_gate_that_runs_now_subtracts_its_elapsed_time_from_the_gate_estimate() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    ledger.sql(
        "INSERT INTO run_gates (run_id, tip_sha, command, started_at) VALUES (?1, 'abc', 'just gate', ?2)",
        &[&ledger.run.run_id, &stamp(NOW_MIN - 2)],
    );
    let ttl = ledger.board()["time_to_land"].clone();
    assert_eq!(
        estimate_of(&ttl["finish_tail"]["run_gate"]),
        range(180, 180, 180)
    );
}

#[test]
fn zero_open_tasks_wait_0_s_and_a_passing_gate_needs_no_more_gate_time() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    let task = ledger.add("dev", 500);
    ledger.finished(&task, 500, 560);
    ledger.gate(&ledger.run.clone(), 570, 575);
    let ttl = ledger.board()["time_to_land"].clone();
    assert_eq!(estimate_of(&ttl["task_work"]), range(0, 0, 0));
    assert_eq!(estimate_of(&ttl["finish_tail"]["run_gate"]), range(0, 0, 0));
    assert_eq!(
        estimate_of(&ttl["expected_waiting"])["estimate"],
        range(0, 0, 0)
    );
    assert_eq!(
        ttl["total"],
        json!({ "status": "range", "low_s": 600, "high_s": 600 })
    );
}

#[test]
fn a_closed_local_only_run_has_landed_and_its_headline_says_closed() {
    let mut ledger = ledger();
    let task = ledger.add("dev", 0);
    ledger.finished(&task, 0, 60);
    ledger.close(&ledger.run.clone(), 100);
    let board = ledger.board();
    assert_eq!(
        board["time_to_land"]["total"],
        json!({ "status": "landed" })
    );
    assert_eq!(
        headline_parts(&board)[..3],
        [
            "100 % done by work time (1/1 tasks)",
            "0 tasks left",
            "closed"
        ]
    );
}

#[test]
fn a_pre_build_run_is_not_estimated() {
    let board = ledger().board();
    assert_eq!(
        board["time_to_land"]["total"],
        json!({ "status": "not_estimated" })
    );
    assert_eq!(
        board["headline"]["text"],
        "not estimated · not estimated · not estimated · waits on you: 0 held (questions/gates not recorded yet)"
    );
    assert_eq!(
        board["headline"]["done_by_work_time"]["status"],
        "not_estimated"
    );
}

#[test]
fn waits_on_you_counts_held_tasks_and_links_to_card_1() {
    let mut ledger = ledger();
    let task = ledger.add("dev", 0);
    ledger.held(&task);
    let board = ledger.board();
    assert_eq!(headline_parts(&board)[3], "waits on you: 1");
    assert_eq!(
        board["headline"]["waits_on_you"]["target"],
        "checkin-card-1"
    );
}

#[test]
fn a_workspace_with_2_active_runs_sums_effort_and_takes_the_longer_landing() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    let other = ledger.run_in("other", 10);
    ledger.add_in(&other, "nobody", 20);
    let total = ledger.workspace()["workspace_total_headline"].clone();
    assert_eq!(
        total["text"],
        "no estimate (0/3 tasks) · 3 tasks left, at least 1.8 worker-hours (1 no estimate) · lands in at least 3 h 27 to 4 h 22 · waits on you: 0 held (questions/gates not recorded yet)"
    );
    assert_eq!(total["lands_in"]["total"]["low_s"], 12450);
    assert_eq!(total["lands_in"]["total"]["high_s"], 15750);
}

fn a_wide_task_beside_3_short_tasks_on_2_live_workers() -> Ledger {
    let mut ledger = ledger();
    ledger.three_past_runs();
    let past = ledger.run_in("past-wide", -5000);
    for minutes in [10, 190, 400] {
        let wide = ledger.add_in(&past, "wide", -5000);
        ledger.finished(&wide, -5000, -5000 + minutes);
    }
    ledger.close(&past, -4000);
    ledger.add("wide", 500);
    for n in 0..3 {
        let short = ledger.add("dev", 500 + n);
        if n < 2 {
            ledger.running(&short, NOW_MIN);
        }
    }
    ledger
}

fn assert_ordered(name: &str, triple: [u64; 3]) {
    assert!(
        triple[0] <= triple[1] && triple[1] <= triple[2],
        "{name} is not ordered: {triple:?}"
    );
}

fn triple(value: &Value) -> [u64; 3] {
    match value {
        Value::Array(items) => std::array::from_fn(|q| items[q].as_u64().unwrap()),
        _ => ["p25", "p50", "p75"].map(|q| value[q].as_u64().unwrap()),
    }
}

#[test]
fn each_part_of_the_time_to_land_is_ordered_when_the_queue_is_only_in_one_scenario() {
    let ttl = a_wide_task_beside_3_short_tasks_on_2_live_workers().board()["time_to_land"].clone();
    let waiting = estimate_of(&ttl["expected_waiting"]);
    assert_eq!(waiting["live_workers"], 2);
    assert_eq!(estimate_of(&ttl["task_work"]), range(6000, 11400, 17700));
    for (name, part) in [
        ("task_work", estimate_of(&ttl["task_work"])),
        ("run_gate", estimate_of(&ttl["finish_tail"]["run_gate"])),
        ("finish_tail", estimate_of(&ttl["finish_tail"]["total"])),
        ("capacity_queue", waiting["capacity_queue"].clone()),
        ("historical_wait", waiting["historical_wait"].clone()),
        ("expected_waiting", waiting["estimate"].clone()),
    ] {
        assert_ordered(name, triple(&part));
    }
    assert_eq!(waiting["capacity_queue"], json!([0, 0, 2400]));
}

#[test]
fn the_total_to_land_sums_each_scenario_and_not_the_ordered_parts() {
    let ttl = a_wide_task_beside_3_short_tasks_on_2_live_workers().board()["time_to_land"].clone();
    let waiting = estimate_of(&ttl["expected_waiting"]);
    let historical = triple(&waiting["historical_wait"]);
    let tail = triple(&estimate_of(&ttl["finish_tail"]["total"]));
    let work_and_queue = [8400, 11400, 17700];
    assert_eq!(
        ttl["total"],
        json!({
            "status": "range",
            "low_s": work_and_queue[0] + tail[0] + historical[0],
            "high_s": work_and_queue[2] + tail[2] + historical[2],
        })
    );
}
