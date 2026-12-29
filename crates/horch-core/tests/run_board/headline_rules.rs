use std::path::Path;

use horch_core::clock::civil::{DateTime, Duration, Utc};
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
    assert_eq!(parts[1], "2 tasks left, about 10 h of worker time");
}

#[test]
fn an_open_task_without_persona_history_is_rough_and_keeps_the_percent() {
    let board = small_done_and_big_open(["big", "nobody"]).board();
    let parts = headline_parts(&board);
    assert_eq!(
        parts[0],
        "about 21 % done by work time (8/10 tasks, 1 task rough)"
    );
    assert_eq!(
        parts[1],
        "2 tasks left, about 5 h 10 of worker time (1 task rough)"
    );
    assert_eq!(board["headline"]["done_by_work_time"]["status"], "about");
    assert_eq!(
        board["headline"]["done_by_work_time"]["target"],
        "checkin-card-3"
    );
    assert_eq!(board["headline"]["left"]["target"], "checkin-card-3");
}

#[test]
fn a_rough_open_task_makes_task_work_about_and_never_a_plain_range() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    ledger.add("nobody", 500);
    let ttl = ledger.board()["time_to_land"].clone();
    assert_eq!(estimate_of(&ttl["task_work"])["status"], "about");
    assert_eq!(estimate_of(&ttl["task_work"])["rough_tasks"], 1);
    assert_eq!(ttl["total"]["status"], "about");
    assert!(
        ttl["text"]["total"]
            .as_str()
            .unwrap()
            .ends_with("(1 task rough)"),
        "{ttl}"
    );
}

#[test]
fn open_tasks_with_no_finished_task_anywhere_say_no_estimate() {
    let mut ledger = ledger();
    ledger.add("nobody", 100);
    ledger.add("nobody", 100);
    let parts = headline_parts(&ledger.board());
    assert_eq!(parts[0], "no estimate (0/2 tasks)");
    assert_eq!(parts[1], "2 tasks left, no estimate");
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
        json!({ "status": "range", "low_s": 7500, "high_s": 9000 })
    );
}

#[test]
fn expected_waiting_is_the_larger_of_the_capacity_queue_and_the_waiting_ratio_of_past_runs() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    let waiting = estimate_of(&ledger.board()["time_to_land"]["expected_waiting"]);
    assert_eq!(waiting["live_workers"], 1);
    assert_eq!(waiting["capacity_queue"], json!([3000, 3000, 3000]));
    assert_eq!(waiting["historical_wait"], json!([2700, 3600, 4500]));
    assert_eq!(waiting["wait_reasons_recorded"], false);
    assert_eq!(waiting["source_label"], "from past runs");
    assert_eq!(waiting["estimate"], range(3000, 3600, 4500));
}

fn past_run_of_2_serial_tasks_without_a_dependency(ledger: &mut Ledger, slug: &str, start: i64) {
    let past = ledger.run_in(slug, start);
    for n in 0..2 {
        let task = ledger.add_in(&past, "dev", start);
        ledger.finished(&task, start + n * 60, start + n * 60 + 60);
    }
    ledger.close(&past, start + 200);
}

#[test]
fn build_time_that_the_critical_path_does_not_explain_is_waiting_even_while_a_worker_is_claimed() {
    let mut ledger = ledger();
    for (n, slug) in ["past-a", "past-b", "past-c"].iter().enumerate() {
        past_run_of_2_serial_tasks_without_a_dependency(&mut ledger, slug, -3000 + n as i64 * 500);
    }
    one_running_one_queued(&mut ledger, true);
    let waiting = estimate_of(&ledger.board()["time_to_land"]["expected_waiting"]);
    assert_eq!(waiting["historical_wait"], json!([3600, 3600, 3600]));
}

#[test]
fn the_headline_formats_the_wall_time_to_land_and_links_to_the_breakdown() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    let board = ledger.board();
    assert_eq!(headline_parts(&board)[2], "lands in 2 h 05 to 2 h 30");
    assert_eq!(
        board["time_to_land"]["text"]["expected_waiting"],
        "50 m to 1 h 15"
    );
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
        json!({ "status": "at_least", "low_s": 6900, "high_s": 8400, "missing": ["CI", "merge wait"] })
    );
    assert_eq!(
        headline_parts(&board)[2],
        "lands in at least 1 h 55 to 2 h 20"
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
        json!({ "status": "at_least", "p25": 3000, "p50": 3000, "p75": 3000, "missing": ["waiting history"] })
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

fn all_tasks_done() -> Ledger {
    let mut ledger = ledger();
    ledger.three_past_runs();
    let task = ledger.add("dev", 500);
    ledger.finished(&task, 500, 560);
    ledger.gate(&ledger.run.clone(), 570, 575);
    ledger
}

#[test]
fn zero_open_tasks_show_no_time_range_and_wait_for_the_run_to_close() {
    let board = all_tasks_done().board();
    let ttl = &board["time_to_land"];
    assert_eq!(estimate_of(&ttl["task_work"]), range(0, 0, 0));
    assert_eq!(estimate_of(&ttl["finish_tail"]["run_gate"]), range(0, 0, 0));
    assert_eq!(
        estimate_of(&ttl["expected_waiting"])["estimate"],
        range(0, 0, 0)
    );
    assert_eq!(
        ttl["total"],
        json!({ "status": "tasks_done", "waits_for": "run not closed yet" })
    );
    assert_eq!(
        board["headline"]["lands_in"]["text"],
        "all tasks done · run not closed yet"
    );
}

#[test]
fn zero_open_tasks_on_a_pr_run_say_the_merge_is_not_recorded_yet() {
    let ledger = all_tasks_done();
    ledger.open_pr();
    ledger.sql(
        "UPDATE runs SET pr_number = 7 WHERE run_id = ?1",
        &[&ledger.run.run_id],
    );
    assert_eq!(
        ledger.board()["headline"]["lands_in"]["text"],
        "all tasks done · PR open, merge not recorded yet"
    );
}

fn all_tasks_done_without_a_gate(past_runs: bool) -> Ledger {
    let mut ledger = ledger();
    if past_runs {
        ledger.three_past_runs();
    }
    let task = ledger.add("dev", 500);
    ledger.finished(&task, 500, 560);
    ledger
}

#[test]
fn zero_open_tasks_without_a_passed_gate_say_the_run_gate_has_not_run_and_give_its_range() {
    let board = all_tasks_done_without_a_gate(true).board();
    assert_eq!(
        board["time_to_land"]["total"],
        json!({ "status": "run_gate_not_run", "gate": { "status": "range", "low_s": 300, "high_s": 300 } })
    );
    assert_eq!(
        board["headline"]["lands_in"]["text"],
        "all tasks done · run gate not run yet, lands in 5 m"
    );
}

#[test]
fn a_pr_run_with_an_open_pr_and_no_passed_gate_does_not_say_only_pr_open() {
    let ledger = all_tasks_done_without_a_gate(true);
    ledger.open_pr();
    ledger.sql(
        "UPDATE runs SET pr_number = 7 WHERE run_id = ?1",
        &[&ledger.run.run_id],
    );
    assert_eq!(
        ledger.board()["time_to_land"]["text"]["total"],
        "all tasks done · run gate not run yet, lands in 5 m"
    );
}

#[test]
fn a_gate_not_run_without_past_runs_has_no_estimate_for_its_time() {
    let board = all_tasks_done_without_a_gate(false).board();
    assert_eq!(
        board["headline"]["lands_in"]["text"],
        "all tasks done · run gate not run yet, lands in: no estimate"
    );
}

fn three_done_and_one_running_past_its_estimate() -> Ledger {
    let mut ledger = ledger();
    for n in 0..3 {
        let done = ledger.add("dev", n);
        ledger.finished(&done, n * 10, n * 10 + 10);
    }
    let open = ledger.add("dev", 100);
    ledger.running(&open, 500);
    ledger
}

#[test]
fn an_open_task_caps_the_percent_at_99_and_its_zero_time_left_reads_under_1_m() {
    let board = three_done_and_one_running_past_its_estimate().board();
    let parts = headline_parts(&board);
    assert_eq!(parts[0], "99 % done by work time (3/4 tasks)");
    assert_eq!(parts[1], "1 task left, under 1 m");
    assert_eq!(board["headline"]["done_by_work_time"]["pct"], 99);
}

#[test]
fn the_workspace_total_caps_the_percent_at_99_while_a_task_is_open() {
    let mut ledger = three_done_and_one_running_past_its_estimate();
    let other = ledger.run_in("other", 10);
    let task = ledger.add_in(&other, "dev", 20);
    ledger.finished(&task, 20, 30);
    let total = ledger.workspace()["workspace_total_headline"].clone();
    assert_eq!(total["done_by_work_time"]["pct"], 99);
    assert_eq!(total["left"]["text"], "1 task left, under 1 m");
}

#[test]
fn a_workspace_whose_runs_are_all_done_says_all_tasks_done_and_never_no_estimate() {
    let mut ledger = all_tasks_done();
    let other = ledger.run_in("other", 10);
    let task = ledger.add_in(&other, "dev", 20);
    ledger.finished(&task, 20, 30);
    ledger.gate(&other, 40, 45);
    let total = ledger.workspace()["workspace_total_headline"].clone();
    assert_eq!(
        total["lands_in"]["text"],
        "all tasks done · run not closed yet"
    );
}

#[test]
fn a_workspace_total_takes_the_run_furthest_from_landing_when_all_tasks_are_done() {
    let mut ledger = all_tasks_done_without_a_gate(true);
    let other = ledger.run_in("other", 10);
    let task = ledger.add_in(&other, "dev", 20);
    ledger.finished(&task, 20, 30);
    ledger.gate(&other, 40, 45);
    let total = ledger.workspace()["workspace_total_headline"].clone();
    assert_eq!(
        total["lands_in"]["text"],
        "all tasks done · run gate not run yet, lands in 5 m"
    );
}

#[test]
fn a_merged_pr_run_says_merged() {
    let ledger = all_tasks_done();
    ledger.open_pr();
    ledger.close(&ledger.run, 590);
    assert_eq!(ledger.board()["headline"]["lands_in"]["text"], "merged");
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
        "about 0 % done by work time (0/3 tasks, 1 task rough) · 3 tasks left, about 2 h 50 of worker time (1 task rough) · lands in at least 2 h 05 to 2 h 30 · waits on you: 0 held (questions/gates not recorded yet)"
    );
    assert_eq!(total["lands_in"]["total"]["low_s"], 7500);
    assert_eq!(total["lands_in"]["total"]["high_s"], 9000);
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
fn the_total_to_land_adds_the_larger_of_queue_and_history_in_each_scenario() {
    let ttl = a_wide_task_beside_3_short_tasks_on_2_live_workers().board()["time_to_land"].clone();
    let waiting = estimate_of(&ttl["expected_waiting"]);
    let historical = triple(&waiting["historical_wait"]);
    let tail = triple(&estimate_of(&ttl["finish_tail"]["total"]));
    let (critical, queue) = ([6000, 11400, 17700], [2400, 0, 0]);
    assert_eq!(historical, [2250, 8550, 19913]);
    assert_eq!(
        ttl["total"],
        json!({
            "status": "range",
            "low_s": critical[0] + tail[0] + queue[0].max(historical[0]),
            "high_s": critical[2] + tail[2] + queue[2].max(historical[2]),
        })
    );
}

fn recorded_wait(ledger: &Ledger, run: &str, reason: &str, from: i64, to: i64) {
    ledger.sql(
        "INSERT INTO task_waits (run_id, task_id, reason, started_at, ended_at)
         SELECT ?1, task_id, ?2, ?3, ?4 FROM tasks
         WHERE run_id = (SELECT run_id FROM runs WHERE run_id = ?1)",
        &[&run, &reason, &stamp(from), &stamp(to)],
    );
}

fn run_id(ledger: &Ledger, slug: &str) -> String {
    let conn = ledger.store.conn();
    conn.query_row("SELECT run_id FROM runs WHERE slug = ?1", [slug], |r| {
        r.get(0)
    })
    .unwrap()
}

fn record_past_waits(ledger: &Ledger, slugs: &[(&str, i64, i64)]) {
    for (slug, start, idle) in slugs {
        let run = run_id(ledger, slug);
        recorded_wait(ledger, &run, "blocked_by", *start, start + 10);
        recorded_wait(ledger, &run, "no_worker_spawned", start + 10, start + idle);
    }
}

#[test]
fn expected_waiting_uses_the_recorded_waits_that_are_not_a_dependency() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    let waiting =
        |ledger: &Ledger| estimate_of(&ledger.board()["time_to_land"]["expected_waiting"]);
    let derived = waiting(&ledger);
    assert_eq!(derived["source_label"], "from past runs");
    record_past_waits(&ledger, &[("past-a", -3000, 30)]);
    let mixed = waiting(&ledger);
    assert_eq!(mixed["source_label"], "from past runs and recorded waits");
    assert_eq!(
        (&mixed["past_runs"], &mixed["recorded_runs"]),
        (&json!(3), &json!(1))
    );
    assert_eq!(mixed["wait_reasons_recorded"], false);
    record_past_waits(&ledger, &[("past-b", -2000, 60), ("past-c", -1000, 90)]);
    let recorded = waiting(&ledger);
    assert_eq!(recorded["source_label"], "from recorded waits");
    assert_eq!(recorded["wait_reasons_recorded"], true);
    assert_eq!(recorded["historical_wait"], json!([2100, 3000, 3900]));
    assert_eq!(derived["historical_wait"], json!([2700, 3600, 4500]));
}

fn merged_past_runs(ledger: &Ledger, slugs: &[(&str, i64)]) {
    for (slug, merged) in slugs {
        ledger.sql(
            "UPDATE runs SET remote = 'origin', pr_merged_at = ?2 WHERE slug = ?1",
            &[slug, &stamp(*merged)],
        );
    }
}

#[test]
fn the_merge_wait_comes_from_recorded_pr_merges_and_holds_the_ci_time() {
    let mut ledger = ledger();
    ledger.three_past_runs();
    one_running_one_queued(&mut ledger, true);
    ledger.open_pr();
    let tail = |ledger: &Ledger| ledger.board()["time_to_land"].clone();
    merged_past_runs(&ledger, &[("past-a", -2895)]);
    let thin = tail(&ledger);
    assert_eq!(
        estimate_of(&thin["finish_tail"]["merge_wait"])["status"],
        "no_estimate"
    );
    assert_eq!(thin["finish_tail"]["ci"]["recorded"], false);
    merged_past_runs(&ledger, &[("past-b", -1855), ("past-c", -815)]);
    let full = tail(&ledger);
    assert_eq!(
        estimate_of(&full["finish_tail"]["merge_wait"]),
        range(900, 1200, 1500)
    );
    assert_eq!(full["text"]["ci"], "in the merge wait");
    assert_eq!(full["total"]["status"], "range");
}

#[test]
fn a_recorded_pr_merge_lands_the_run_and_becomes_a_milestone() {
    let mut ledger = ledger();
    let task = ledger.add("dev", 0);
    ledger.finished(&task, 10, 60);
    ledger.open_pr();
    ledger.sql(
        "UPDATE runs SET pr_number = 7, pr_merged_at = ?2 WHERE run_id = ?1",
        &[&ledger.run.run_id, &stamp(90)],
    );
    let board = ledger.board();
    assert_eq!(board["pr_merge_state"]["value"]["state"], "merged");
    assert_eq!(
        board["pr_merge_state"]["value"]["merged_at"]["value"],
        stamp(90)
    );
    assert_eq!(board["stage_line"]["current"], "merged");
    assert_eq!(headline_parts(&board)[2], "merged");
    let milestones = board["milestones"].as_array().unwrap();
    assert!(milestones.contains(&json!({"at": stamp(90), "label": "PR merged"})));
    let missing = board["milestones_not_recorded"].as_array().unwrap();
    assert!(!missing.contains(&json!("PR merged")));
}

#[test]
fn waits_on_you_names_only_the_sources_without_a_record() {
    let ledger = ledger();
    let waits = |ledger: &Ledger| ledger.board()["headline"]["waits_on_you"].clone();
    assert_eq!(
        waits(&ledger)["unrecorded_sources"],
        json!(["questions", "gates"])
    );
    ledger.sql(
        "INSERT INTO run_states (run_id, state, started_at) VALUES (?1, 'working', ?2)",
        &[&ledger.run.run_id, &stamp(0)],
    );
    assert_eq!(waits(&ledger)["unrecorded_sources"], json!(["gates"]));
    assert_eq!(
        waits(&ledger)["text"],
        "waits on you: 0 held (gates not recorded yet)"
    );
}

#[test]
fn auto_spawns_and_auto_merge_come_from_their_records() {
    let ledger = ledger();
    let before = ledger.board();
    assert_eq!(before["auto_spawns"]["recorded"], false);
    assert_eq!(before["auto_merge"]["recorded"], false);
    ledger.sql(
        "INSERT INTO run_merges (run_id, at, actor, outcome, conditions_json)
         VALUES (?1, ?2, 'horch', 'dry_run_ready', '[]')",
        &[&ledger.run.run_id, &stamp(50)],
    );
    ledger.sql(
        "INSERT INTO events (at, run_id, actor, kind, text) VALUES (?1, ?2, 'watchdog', 'auto_spawned', 'dev-1 for T-1')",
        &[&stamp(40), &ledger.run.run_id],
    );
    let after = ledger.board();
    assert_eq!(after["auto_spawns"]["value"], json!(["dev-1 for T-1"]));
    assert_eq!(
        after["auto_merge"]["value"],
        format!("dry run ready at {}", stamp(50))
    );
}
