use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use horch_core::clock::civil::{DateTime, Duration, Utc};
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::Store;
use horch_core::telemetry::query::run_board::types::{BoardParams, BoardScope, QueryWork};
use horch_core::telemetry::query::run_board::{
    query_chain_dive, query_resource_dive, query_run_board, query_run_board_work, query_run_list,
    query_task_dive, RunBoardMiss,
};
use rusqlite::trace::{TraceEvent, TraceEventCodes};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};

const SLUG: &str = "dives";
const RUN_BRANCH: &str = "fleet/dives";
const PERSONA: &str = "rust-developer";

struct Ledger {
    dir: tempfile::TempDir,
    root: PathBuf,
    store: Store,
    run_id: String,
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
    ledger_for(SLUG)
}

fn ledger_for(slug: &str) -> Ledger {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let run = store
        .immediate(|tx| {
            runs::create(
                tx,
                &root,
                &NewRun {
                    slug: slug.into(),
                    run_branch: Some(RUN_BRANCH.into()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    let ledger = Ledger {
        dir,
        root,
        store,
        run_id: run.run_id,
    };
    ledger.sql("UPDATE runs SET started_at = ?1", &[&stamp(0)]);
    ledger
}

impl Ledger {
    fn sql(&self, sql: &str, params: &[&dyn rusqlite::ToSql]) {
        self.store.conn().execute(sql, params).unwrap();
    }

    fn past_run(&mut self, slug: &str) -> String {
        let root = self.root.clone();
        let run = self
            .store
            .immediate(|tx| {
                runs::create(
                    tx,
                    &root,
                    &NewRun {
                        slug: slug.into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        self.sql(
            "UPDATE runs SET status = 'done', started_at = ?2, ended_at = ?3 WHERE run_id = ?1",
            &[&run.run_id, &stamp(-1000), &stamp(-900)],
        );
        run.run_id
    }

    fn task(&self, seq: i64, title: &str, created: i64, own: &[&str]) -> String {
        self.task_in(&self.run_id, seq, title, created, own)
    }

    fn task_in(&self, run_id: &str, seq: i64, title: &str, created: i64, own: &[&str]) -> String {
        let id = task_id(run_id, seq);
        self.sql(
            "INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona, claimable_by,
                kind, status, attempts, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, 'work', 'queued', 1, ?7, ?7)",
            &[&id, &run_id, &seq, &title, &format!("tickets/{seq}.md"), &PERSONA, &stamp(created)],
        );
        for path in own {
            self.sql(
                "INSERT INTO task_files (task_id, path, mode) VALUES (?1, ?2, 'own')",
                &[&id, path],
            );
        }
        id
    }

    fn review(&self, seq: i64, parent: &str, created: i64) -> String {
        let id = self.task(seq, &format!("Review T-{seq}"), created, &[]);
        self.set(
            &id,
            &format!("kind = 'review', parent_task_id = '{parent}'"),
        );
        id
    }

    fn set(&self, task: &str, assignments: &str) {
        self.sql(
            &format!("UPDATE tasks SET {assignments} WHERE task_id = ?1"),
            &[&task],
        );
    }

    fn finish(&self, task: &str, minute: i64, summary: &str) {
        self.sql(
            "UPDATE tasks SET status = 'done', finished_at = ?2, summary = ?3 WHERE task_id = ?1",
            &[&task, &stamp(minute), &summary],
        );
    }

    fn block(&self, task: &str, blocker: &str) {
        self.sql(
            "INSERT INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
            &[&task, &blocker],
        );
    }

    fn worker(&self, task: &str, claimed: i64, ended: i64) -> String {
        let id = format!("w-{task}-{claimed}");
        self.sql(
            "INSERT INTO workers (worker_id, run_id, persona, role, host, task_id, attempt, status,
                claimed_at, ended_at, legacy_record_id, transcript_path)
             VALUES (?1, (SELECT run_id FROM tasks WHERE task_id = ?3), ?2, 'rust-developer-1',
                'local', ?3, 1, 'done', ?4, ?5, ?6, ?7)",
            &[
                &id,
                &PERSONA,
                &task,
                &stamp(claimed),
                &stamp(ended),
                &format!("rec-{task}"),
                &format!("/home/u/.claude/projects/x/{task}.jsonl"),
            ],
        );
        id
    }

    fn work(&self, task: &str, claimed: i64, ended: i64) {
        self.worker(task, claimed, ended);
        self.finish(task, ended, "DONE: work landed.");
    }

    fn event(&self, task: &str, kind: &str, minute: i64, text: &str) {
        self.event_in(&self.run_id, task, kind, minute, text);
    }

    fn event_in(&self, run_id: &str, task: &str, kind: &str, minute: i64, text: &str) {
        self.sql(
            "INSERT INTO events (at, run_id, task_id, actor, kind, text) VALUES (?1, ?2, ?3, 'horch', ?4, ?5)",
            &[&stamp(minute), &run_id, &task, &kind, &text],
        );
    }

    fn land(&self, task: &str, commit: &str, minute: i64) {
        self.sql(
            "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status,
                landed_commit, origin, created_at, landed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'landed', ?7, 'native', ?8, ?8)",
            &[
                &format!("wt-{task}"),
                &task,
                &self.root.to_string_lossy().as_ref(),
                &self
                    .root
                    .join(format!(".worktrees/{task}"))
                    .to_string_lossy()
                    .as_ref(),
                &format!("{RUN_BRANCH}-{task}"),
                &RUN_BRANCH,
                &commit,
                &stamp(minute),
            ],
        );
    }

    fn close(&self, minute: i64) {
        self.sql(
            "UPDATE runs SET status = 'done', ended_at = ?1",
            &[&stamp(minute)],
        );
    }

    fn read_only(&self) -> Store {
        Store::open_read_only(&self.dir.path().join("ledger.sqlite3")).unwrap()
    }

    fn task_dive(&self, task: &str) -> Value {
        let store = self.read_only();
        let dive = query_task_dive(store.conn(), SLUG, task, &params()).unwrap();
        serde_json::to_value(dive).unwrap()
    }

    fn resource(&self, path: &str, scope: BoardScope) -> Value {
        let store = self.read_only();
        let params = BoardParams { scope, ..params() };
        let dive = query_resource_dive(store.conn(), SLUG, path, &params).unwrap();
        serde_json::to_value(dive).unwrap()
    }

    fn chain(&self, id: &str) -> Value {
        let store = self.read_only();
        let dive = query_chain_dive(store.conn(), SLUG, id, &params()).unwrap();
        serde_json::to_value(dive).unwrap()
    }

    fn board(&self) -> Value {
        let store = self.read_only();
        serde_json::to_value(query_run_board(store.conn(), SLUG, &params()).unwrap()).unwrap()
    }

    fn json_bytes(&self) -> Vec<String> {
        let store = self.read_only();
        let conn = store.conn();
        let p = params();
        vec![
            serde_json::to_string(&query_run_board(conn, SLUG, &p).unwrap()).unwrap(),
            serde_json::to_string(&query_task_dive(conn, SLUG, "T-3", &p).unwrap()).unwrap(),
            serde_json::to_string(&query_resource_dive(conn, SLUG, "lib.rs", &p).unwrap()).unwrap(),
            serde_json::to_string(&query_chain_dive(conn, SLUG, "longest", &p).unwrap()).unwrap(),
        ]
    }
}

fn task_id(run_id: &str, seq: i64) -> String {
    format!("{seq:08x}-{}", &run_id[9..])
}

fn params() -> BoardParams {
    BoardParams::live(at(10_000))
}

fn recorded(fact: &Value) -> Value {
    assert_eq!(fact["recorded"], json!(true), "{fact}");
    fact["value"].clone()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

fn trail_kinds(dive: &Value) -> Vec<String> {
    dive["trail"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["kind"].as_str().unwrap().to_string())
        .collect()
}

fn trail_text<'a>(dive: &'a Value, kind: &str) -> &'a str {
    dive["trail"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["kind"] == kind)
        .unwrap_or_else(|| panic!("no {kind} in the trail"))["text"]
        .as_str()
        .unwrap()
}

fn char_count(value: &Value) -> usize {
    value.as_str().unwrap().chars().count()
}

fn git_available() -> bool {
    let found = Command::new("git").arg("--version").output().is_ok();
    if !found {
        assert!(
            std::env::var_os("HORCH_REQUIRE_GIT").is_none_or(|v| v != "1"),
            "HORCH_REQUIRE_GIT=1 is set but git is not on PATH"
        );
    }
    found
}

fn git(root: &Path, args: &[&str], minute: i64) -> String {
    let date = stamp(minute);
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn commit(root: &Path, files: &[String], minute: i64) -> String {
    for file in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("{file} at {minute}\n")).unwrap();
    }
    git(root, &["add", "-A"], minute);
    git(
        root,
        &["commit", "-q", "-m", &format!("change at {minute}")],
        minute,
    );
    git(root, &["rev-parse", "HEAD"], minute)
}

fn start_repo(ledger: &Ledger) {
    git(&ledger.root, &["init", "-q", "-b", "main"], -60);
    commit(&ledger.root, &["base.rs".to_string()], -60);
    git(&ledger.root, &["checkout", "-q", "-b", RUN_BRANCH], -60);
}

fn files(prefix: &str, count: usize) -> Vec<String> {
    (0..count).map(|i| format!("{prefix}/f{i:02}.rs")).collect()
}

#[test]
fn task_dive_trail_starts_at_the_ticket_drops_wakes_and_elides_routine_text() {
    let ledger = ledger();
    let id = ledger.task(1, "Build the parser", 0, &["src/"]);
    ledger.worker(&id, 5, 50);
    ledger.event(&id, "claimed", 5, "claimed by rust-developer-1");
    ledger.event(&id, "woke", 6, "woke after 60 s");
    ledger.event(&id, "progress", 10, "parser compiles");
    ledger.event(&id, "progress", 20, "handoff: /state/handoffs/ws/h.md");
    ledger.finish(&id, 50, "DONE: parser ready.");
    ledger.event(&id, "done", 50, "DONE: parser ready.");

    let dive = ledger.task_dive("T-1");

    assert_eq!(
        trail_kinds(&dive),
        ["ticket", "claimed", "progress", "progress", "done"]
    );
    assert_eq!(trail_text(&dive, "ticket"), "tickets/1.md");
    assert_eq!(trail_text(&dive, "claimed"), "");
    assert_eq!(trail_text(&dive, "done"), "DONE: parser ready.");
    assert_eq!(dive["questions"]["recorded"], json!(false));
    assert_eq!(dive["compactions"]["recorded"], json!(false));
}

#[test]
fn task_dive_caps_trail_text_at_240_and_the_done_summary_at_4000_multibyte_chars() {
    let ledger = ledger();
    let id = ledger.task(1, "Write the notes", 0, &[]);
    let long_note = "é".repeat(300);
    let long_done = "日".repeat(5000);
    ledger.event(&id, "progress", 10, &long_note);
    ledger.finish(&id, 50, &long_done);
    ledger.event(&id, "done", 50, &long_done);

    let dive = ledger.task_dive("T-1");

    assert_eq!(trail_text(&dive, "progress"), "é".repeat(240));
    assert_eq!(trail_text(&dive, "done").chars().count(), 240);
    assert_eq!(char_count(&dive["summary"]), 4000);
    assert_eq!(dive["summary"], json!("日".repeat(4000)));
}

#[test]
fn task_dive_splits_time_into_wait_work_and_landing_and_names_its_worktree() {
    let ledger = ledger();
    let id = ledger.task(1, "Build it", 0, &[]);
    ledger.work(&id, 10, 60);
    ledger.event(&id, "land_started", 45, "");
    ledger.land(&id, "abc", 60);

    let dive = ledger.task_dive("T-1");

    assert_eq!(
        dive["timing"],
        json!({ "wait_s": 600, "work_s": 2100, "landing_s": 900 })
    );
    assert_eq!(
        dive["worktree"]["branch"],
        json!(format!("{RUN_BRANCH}-{id}"))
    );
    assert_eq!(dive["workers"][0]["record_id"], json!(format!("rec-{id}")));
    assert_eq!(dive["workers"][0]["role"], json!("rust-developer-1"));
}

#[test]
fn task_dive_lists_folded_review_tasks_of_its_task() {
    let ledger = ledger();
    let work = ledger.task(1, "Build it", 0, &[]);
    let review = ledger.review(2, &work, 5);

    let dive = ledger.task_dive("T-1");

    assert_eq!(strings(&dive["task"]["reviews"]), [review]);
}

#[test]
fn task_dive_files_name_the_ticket_handoff_and_report_but_never_a_transcript() {
    let ledger = ledger();
    let id = ledger.task(1, "Build it", 0, &[]);
    let worker = ledger.worker(&id, 5, 50);
    ledger.sql(
        "UPDATE workers SET handoff_path = '/state/handoffs/ws/next.md' WHERE worker_id = ?1",
        &[&worker],
    );
    ledger.sql(
        "INSERT INTO task_steps (task_id, worker_id, seq, name, status, evidence_path, started_at, ended_at)
         VALUES (?1, ?2, 1, 'check', 'passed', 'evidence/check.log', ?3, ?3)",
        &[&id, &worker, &stamp(40)],
    );

    let dive = ledger.task_dive("T-1");

    let refs: Vec<(String, String)> = dive["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["kind"].as_str().unwrap().into(),
                f["path"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        refs,
        [
            (
                "handoff".to_string(),
                "/state/handoffs/ws/next.md".to_string()
            ),
            ("report".to_string(), "evidence/check.log".to_string()),
            ("ticket".to_string(), "tickets/1.md".to_string()),
        ]
    );
    assert!(!dive.to_string().contains(".jsonl"), "{dive}");
    assert_eq!(trail_text(&dive, "handoff"), "/state/handoffs/ws/next.md");
}

#[test]
fn task_dive_caps_changed_files_at_60_and_flags_unused_and_outside_own() {
    if !git_available() {
        return;
    }
    let ledger = ledger();
    start_repo(&ledger);
    let id = ledger.task(1, "Wide change", 0, &["src/", "docs/guide.md"]);
    let mut changed = files("src", 61);
    changed.extend(files("scripts", 2));
    let tip = commit(&ledger.root, &changed, 10);
    ledger.work(&id, 5, 10);
    ledger.land(&id, &tip, 10);

    let dive = ledger.task_dive("T-1");

    assert_eq!(
        recorded(&dive["changed_files"]).as_array().unwrap().len(),
        60
    );
    assert_eq!(dive["changed_total"], json!(63));
    let own_use = recorded(&dive["own_use"]);
    assert_eq!(strings(&own_use["unused_own"]), ["docs/guide.md"]);
    assert_eq!(strings(&own_use["outside_own"]), files("scripts", 2));
}

#[test]
fn the_board_stays_compact_without_trails_or_full_done_bodies() {
    let ledger = ledger();
    let id = ledger.task(1, "Build it", 0, &[]);
    let long_done = format!("DONE: {}. Not done: the docs.", "x".repeat(5000));
    ledger.finish(&id, 50, &long_done);
    ledger.event(&id, "progress", 10, "a progress line on the trail");

    let board = ledger.board();

    let task = &board["tasks"][0];
    assert!(task.get("summary_preview").is_none());
    let ended = &board["verdicts"]["triage"]["how_tasks_ended"]["rows"][0];
    assert_eq!(char_count(&ended["summary_preview"]), 120);
    assert!(task.get("trail").is_none());
    let text = board.to_string();
    assert!(!text.contains("a progress line on the trail"));
    assert!(!text.contains(&"x".repeat(200)));
}

struct Contention {
    ledger: Ledger,
    a: String,
    b: String,
    c: String,
}

fn contention() -> Contention {
    let ledger = ledger();
    let a = ledger.task(1, "Alpha change", 0, &["lib.rs"]);
    let b = ledger.task(2, "Beta change", 10, &["lib.rs"]);
    let c = ledger.task(3, "Gamma change", 10, &["lib.rs", "src/"]);
    ledger.task(4, "Other change", 10, &["other.rs"]);
    ledger.work(&a, 0, 60);
    ledger.work(&b, 60, 90);
    ledger.work(&c, 90, 120);
    Contention { ledger, a, b, c }
}

#[test]
fn resource_dive_lists_tasks_in_creation_order_with_who_each_waited_on() {
    let run = contention();

    let dive = run.ledger.resource("lib.rs", BoardScope::Run);

    let tasks = dive["tasks"].as_array().unwrap();
    let ids: Vec<&str> = tasks.iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [&run.a, &run.b, &run.c]);
    assert_eq!(strings(&tasks[0]["waited_on"]), Vec::<String>::new());
    assert_eq!(
        strings(&tasks[1]["waited_on"]),
        std::slice::from_ref(&run.a)
    );
    assert_eq!(
        strings(&tasks[2]["waited_on"]),
        [run.a.clone(), run.b.clone()]
    );
    assert_eq!(tasks[0]["changed_in_path"], Value::Null);
}

#[test]
fn resource_dive_ranks_who_waited_on_whom_by_wait_then_overlaps() {
    let run = contention();

    let dive = run.ledger.resource("lib.rs", BoardScope::Run);

    assert_eq!(
        dive["waited_on"],
        json!([
            { "waiting": run.b, "holding": run.a, "wait_s": 3000, "overlaps": 1 },
            { "waiting": run.c, "holding": run.a, "wait_s": 3000, "overlaps": 1 },
            { "waiting": run.c, "holding": run.b, "wait_s": 1800, "overlaps": 1 },
        ])
    );
}

fn pair_total(dive: &Value) -> u64 {
    dive["waited_on"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["wait_s"].as_u64().unwrap())
        .sum()
}

#[test]
fn resource_dive_leaves_a_blocked_by_wait_out_of_who_waited_on_whom() {
    let ledger = ledger();
    let a = ledger.task(1, "Alpha change", 0, &["lib.rs"]);
    let b = ledger.task(2, "Beta change", 0, &["lib.rs"]);
    ledger.block(&b, &a);
    ledger.work(&a, 0, 60);
    ledger.work(&b, 70, 90);

    let dive = ledger.resource("lib.rs", BoardScope::Run);

    assert_eq!(dive["waited_on"], json!([]));
    assert_eq!(
        strings(&dive["tasks"][1]["waited_on"]),
        Vec::<String>::new()
    );
    assert_eq!(recorded(&dive["hotspot"])["wait_s"], json!(0));
}

#[test]
fn resource_dive_splits_a_wait_on_2_holders_so_its_total_is_the_wait_on_it() {
    let ledger = ledger();
    let a = ledger.task(1, "Alpha change", 0, &["lib.rs"]);
    let b = ledger.task(2, "Beta change", 0, &["lib.rs", "src/"]);
    let c = ledger.task(3, "Gamma change", 0, &["lib.rs"]);
    ledger.work(&a, 0, 60);
    ledger.work(&b, 0, 30);
    ledger.work(&c, 60, 90);

    let dive = ledger.resource("lib.rs", BoardScope::Run);

    assert_eq!(
        dive["waited_on"],
        json!([
            { "waiting": c, "holding": a, "wait_s": 2700, "overlaps": 2 },
            { "waiting": c, "holding": b, "wait_s": 900, "overlaps": 1 },
        ])
    );
    assert_eq!(
        json!(pair_total(&dive)),
        recorded(&dive["hotspot"])["wait_s"]
    );
}

#[test]
fn resource_dive_names_the_tasks_when_a_fan_out_member_waits_on_a_member_of_its_group() {
    let ledger = ledger();
    let members: Vec<String> = (1..=3)
        .map(|seq| ledger.task(seq, &format!("Port module {seq}"), 0, &["lib.rs"]))
        .collect();
    ledger.work(&members[0], 0, 30);
    ledger.work(&members[1], 30, 50);
    ledger.work(&members[2], 50, 60);

    let dive = ledger.resource("lib.rs", BoardScope::Run);

    assert_eq!(ledger.board()["groups"][0]["id"], json!("G1"));
    assert_eq!(
        dive["waited_on"],
        json!([
            { "waiting": members[1], "holding": members[0], "wait_s": 1800, "overlaps": 1 },
            { "waiting": members[2], "holding": members[0], "wait_s": 1800, "overlaps": 1 },
            { "waiting": members[2], "holding": members[1], "wait_s": 1200, "overlaps": 1 },
        ])
    );
    assert_eq!(
        json!(pair_total(&dive)),
        recorded(&dive["hotspot"])["wait_s"]
    );
}

#[test]
fn resource_dive_gives_the_plan_causes_and_the_remedy_of_the_first() {
    let run = contention();

    let dive = run.ledger.resource("lib.rs", BoardScope::Run);

    assert_eq!(dive["causes"][0]["name"], json!("shared_edit"));
    assert_eq!(
        dive["remedy"],
        json!("Split the file, or run 1 task first.")
    );
    assert_eq!(dive["causes"][0]["remedy"], dive["remedy"]);
}

#[test]
fn resource_dive_records_every_matching_cause_and_picks_the_first_remedy() {
    if !git_available() {
        return;
    }
    let ledger = ledger();
    start_repo(&ledger);
    let ids: Vec<String> = (1..=3)
        .map(|seq| ledger.task(seq, &format!("Step {seq} work"), 0, &["CHANGELOG.md"]))
        .collect();
    ledger.block(&ids[1], &ids[0]);
    ledger.block(&ids[2], &ids[1]);
    for (n, id) in ids.iter().enumerate() {
        let minute = 10 * (n as i64 + 1);
        let mut changed = files(&format!("src{n}"), 5);
        changed.push("CHANGELOG.md".into());
        let tip = commit(&ledger.root, &changed, minute);
        ledger.work(id, minute - 5, minute);
        ledger.land(id, &tip, minute);
    }

    let dive = ledger.resource("CHANGELOG.md", BoardScope::Run);

    let names: Vec<&str> = dive["causes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["append_collision", "serial_chain"]);
    assert_eq!(
        dive["remedy"],
        json!("Use fragments: 1 new file per task, merged at release.")
    );
    assert_eq!(dive["tasks"][0]["changed_in_path"], json!(1));
}

#[test]
fn resource_dive_counts_the_hotspot_across_recent_project_runs() {
    let mut run = contention();
    let past = run.ledger.past_run("past");
    let x = run
        .ledger
        .task_in(&past, 1, "Past alpha", -1000, &["lib.rs"]);
    let y = run
        .ledger
        .task_in(&past, 2, "Past beta", -1000, &["lib.rs"]);
    run.ledger.work(&x, -1000, -970);
    run.ledger.work(&y, -970, -940);

    let dive = run.ledger.resource("lib.rs", BoardScope::Project);

    assert_eq!(
        recorded(&dive["hotspot"]),
        json!({ "runs": 2, "runs_touching": 2, "tasks": 5, "wait_s": 9600 })
    );
}

#[test]
fn resource_dive_counts_as_many_recent_runs_as_the_plan_scope_names() {
    let mut run = contention();
    for slug in ["past-1", "past-2", "past-3"] {
        run.ledger.past_run(slug);
    }
    let params = BoardParams {
        scope: BoardScope::Project,
        project_runs: 3,
        ..params()
    };
    let store = run.ledger.read_only();
    let dive = query_resource_dive(store.conn(), SLUG, "lib.rs", &params).unwrap();
    let board = query_run_board(store.conn(), SLUG, &params).unwrap();
    let dive = serde_json::to_value(dive).unwrap();
    assert_eq!(board.verdicts.plan.project_runs, 3);
    assert_eq!(recorded(&dive["hotspot"])["runs"], json!(3));
}

fn chained() -> Ledger {
    let ledger = ledger();
    let a = ledger.task(1, "First step", 0, &["lib.rs"]);
    let b = ledger.task(2, "Second step", 0, &["lib.rs", "src/"]);
    let c = ledger.task(3, "Third step", 0, &["src/core.rs"]);
    ledger.block(&b, &a);
    ledger.block(&c, &b);
    ledger.work(&a, 0, 30);
    ledger.work(&b, 40, 70);
    ledger.work(&c, 75, 100);
    ledger
}

#[test]
fn chain_dive_0_interleaves_flow_items_with_link_waits_and_shared_paths() {
    let ledger = chained();

    let dive = ledger.chain("0");

    assert_eq!(dive["id"], json!("0"));
    let items: Vec<&str> = dive["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    assert_eq!(items, ["T-1", "T-2", "T-3"]);
    assert_eq!(dive["items"][1]["title"], json!("Second step"));
    assert_eq!(
        dive["links"],
        json!([
            { "wait_s": 1800, "shared": ["lib.rs"] },
            { "wait_s": 4200, "shared": ["src/core.rs"] },
        ])
    );
    assert_eq!(dive["total_wait_s"], json!(6000));
    assert_eq!(strings(&dive["shared"]), ["lib.rs", "src/core.rs"]);
}

#[test]
fn chain_dive_longest_follows_blocked_by_with_the_same_link_rules() {
    let ledger = chained();

    let dive = ledger.chain("longest");

    assert_eq!(dive["id"], json!("longest"));
    assert_eq!(dive["tasks"].as_array().unwrap().len(), 3);
    assert_eq!(dive["links"], ledger.chain("chain:0")["links"]);
    assert_eq!(dive["total_wait_s"], json!(6000));
}

#[test]
fn chain_dive_with_an_unknown_id_is_a_missing_chain() {
    let ledger = chained();
    let store = ledger.read_only();

    let error = query_chain_dive(store.conn(), SLUG, "7", &params()).unwrap_err();

    assert_eq!(
        error.downcast_ref::<RunBoardMiss>(),
        Some(&RunBoardMiss::NoChain {
            run: SLUG.into(),
            chain: "7".into()
        })
    );
}

#[test]
fn fan_out_groups_carry_each_member_with_state_wait_and_work() {
    let ledger = ledger();
    let lead = ledger.task(1, "Plan the port", 0, &[]);
    ledger.work(&lead, 0, 10);
    let members: Vec<String> = (2..=4)
        .map(|seq| ledger.task(seq, &format!("Port module {seq}"), 0, &[]))
        .collect();
    for member in &members {
        ledger.block(member, &lead);
    }
    ledger.work(&members[0], 20, 50);

    let board = ledger.board();

    let group = &board["groups"][0];
    assert_eq!(strings(&group["tasks"]), members);
    assert_eq!(
        group["members"][0],
        json!({ "state": "done", "wait_s": 1200, "work_s": 1800 })
    );
    assert_eq!(group["members"][1]["state"], json!("queued"));
    assert_eq!(group["members"][1]["work_s"], json!(0));
}

#[test]
fn a_fan_out_group_never_spans_2_queue_batches() {
    let ledger = ledger();
    ledger.task(1, "Port module 1", 0, &[]);
    ledger.task(2, "Port module 2", 10, &[]);
    ledger.task(3, "Port module 3", 30, &[]);
    for (seq, title) in [
        (4, "Write docs"),
        (5, "Fix lint"),
        (6, "Tune gate"),
        (7, "Add flag"),
    ] {
        ledger.task(seq, title, 26 + seq, &[]);
    }

    let board = ledger.board();

    let labels: Vec<&str> = board["batches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels.len(), 2, "{labels:?}");
    assert_eq!(board["groups"], json!([]));
}

#[test]
fn every_payload_is_byte_for_byte_the_same_on_repeated_queries() {
    let run = contention();

    let first = run.ledger.json_bytes();
    let second = run.ledger.json_bytes();

    assert_eq!(first, second);
}

const SCALE_LEADS: i64 = 20;
const SCALE_WORK: i64 = 620;
const SCALE_REVIEWS: i64 = 380;
const SCALE_EVENTS: i64 = 14_000;
const SCALE_PAST_RUNS: i64 = 20;
const SCALE_PAST_TASKS: i64 = 60;
const SCALE_PAST_EVENTS: i64 = 10;
const EVENT_KINDS: [&str; 7] = [
    "claimed",
    "progress",
    "woke",
    "step_started",
    "step_passed",
    "note",
    "progress",
];

const SCALE_TASKS: i64 = SCALE_WORK + SCALE_REVIEWS;
const SCALE_SHIFT: i64 = 2000;

#[derive(Clone, Copy)]
struct Wave {
    base: i64,
    shift: i64,
}

impl Wave {
    fn new(copy: i64) -> Wave {
        Wave {
            base: copy * SCALE_TASKS,
            shift: copy * SCALE_SHIFT,
        }
    }
}

fn scale_run(copies: i64) -> Ledger {
    let mut ledger = ledger();
    let past: Vec<String> = (1..=SCALE_PAST_RUNS)
        .map(|n| ledger.past_run(&format!("past-{n}")))
        .collect();
    let conn = ledger.store.conn();
    let tx = conn.unchecked_transaction().unwrap();
    for run_id in &past {
        scale_past_run(&ledger, run_id);
    }
    for copy in 0..copies {
        scale_copy(&ledger, Wave::new(copy));
    }
    tx.commit().unwrap();
    ledger.close(copies * SCALE_SHIFT);
    ledger
}

fn scale_copy(ledger: &Ledger, wave: Wave) {
    let ids: Vec<String> = (1..=SCALE_TASKS)
        .map(|seq| scale_task(ledger, wave, seq))
        .collect();
    for seq in 1..=SCALE_EVENTS {
        let task = &ids[(seq % SCALE_TASKS) as usize];
        let kind = EVENT_KINDS[(seq / 1000) as usize % EVENT_KINDS.len()];
        ledger.event(task, kind, wave.shift + seq / 20, &scale_note(seq));
    }
}

fn scale_past_run(ledger: &Ledger, run_id: &str) {
    for seq in 1..=SCALE_PAST_TASKS {
        let own = format!("src/mod{}.rs", seq % 10);
        let title = format!("W{seq}: Past port {seq}");
        let id = ledger.task_in(run_id, seq, &title, -1000, &[&own]);
        ledger.work(&id, -1000 + seq * 3, -1000 + seq * 3 + 30);
        for n in 0..SCALE_PAST_EVENTS {
            let minute = -1000 + seq * 3 + n;
            ledger.event_in(run_id, &id, "progress", minute, &scale_note(seq + n));
        }
    }
}

fn scale_note(seq: i64) -> String {
    format!(
        "Progress of step {seq}: ran cargo test -p horch-core --test all run_board:: and read the \
         failures, then changed the loader so that a run loads in 1 batched read-only pass. Next: \
         rerun the gate, check clippy with -D warnings and write the pr note for the change {seq}."
    )
}

fn scale_review(ledger: &Ledger, wave: Wave, seq: i64) -> String {
    let lead = seq - SCALE_WORK + SCALE_LEADS;
    let at = wave.shift + lead;
    let parent = task_id(&ledger.run_id, wave.base + lead);
    let id = ledger.review(wave.base + seq, &parent, at + 90);
    ledger.work(&id, at + 93, at + 100);
    ledger.finish(&id, at + 100, "DONE: reviewed.");
    id
}

fn scale_task(ledger: &Ledger, wave: Wave, seq: i64) -> String {
    if seq > SCALE_WORK {
        return scale_review(ledger, wave, seq);
    }
    let module = seq % 50;
    let title = if seq <= SCALE_LEADS {
        format!("Plan wave {seq} of the batched loader port and its review gates")
    } else {
        format!("W{seq}: Port module {module} to the batched loader and add its tests")
    };
    let created = wave.shift + (seq / 100) * 60;
    let (claimed, ended) = (wave.shift + seq + 60, wave.shift + seq + 90);
    let own = scale_own(seq, module);
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    let id = ledger.task(wave.base + seq, &title, created, &own);
    if seq > SCALE_LEADS {
        ledger.block(
            &id,
            &task_id(&ledger.run_id, wave.base + scale_lead_of(seq)),
        );
    } else if seq > 1 {
        ledger.block(&id, &task_id(&ledger.run_id, wave.base + seq - 1));
    }
    ledger.work(&id, claimed, ended);
    ledger.finish(&id, ended, &scale_summary(seq));
    id
}

fn scale_lead_of(seq: i64) -> i64 {
    ((seq / 100) * 3 + seq % 3) % SCALE_LEADS + 1
}

fn scale_plan_file(lead: i64) -> String {
    format!("docs/plans/batched-loader/wave_{lead}.md")
}

fn scale_own(seq: i64, module: i64) -> Vec<String> {
    if seq <= SCALE_LEADS {
        return vec![scale_plan_file(seq), scale_plan_file(seq + 1)];
    }
    let area = module % 18;
    let mut own = vec![
        format!("area{area}/src/module_{module}/mod.rs"),
        format!("area{area}/tests/module_{module}.rs"),
    ];
    if seq % 43 == 0 {
        own.push(scale_plan_file(seq % SCALE_LEADS + 1));
    }
    own
}

fn scale_summary(seq: i64) -> String {
    format!(
        "DONE: Task {seq} ported the module, added 12 tests and ran cargo test, cargo clippy and the gate. \
         Files: src/mod{seq}.rs and tests/mod{seq}.rs. Not done: the docs page of module {seq}. \
         Gotchas: the cache of module {seq} needs a reset after a schema change, and the fixture is shared."
    )
}

#[test]
fn rb_scale_a_run_shaped_like_the_real_989_task_run_stays_within_the_payload_budget() {
    let ledger = scale_run(1);
    let store = ledger.read_only();

    let board = query_run_board(store.conn(), SLUG, &params()).unwrap();
    let bytes = serde_json::to_vec(&board).unwrap();

    let board: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        board["tasks"].as_array().unwrap().len(),
        SCALE_WORK as usize
    );
    let folded: usize = board["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["reviews"].as_array().unwrap().len())
        .sum();
    assert_eq!(folded, SCALE_REVIEWS as usize);
    let groups = board["groups"].as_array().unwrap();
    assert!(!groups.is_empty());
    assert!(groups
        .iter()
        .all(|g| g["members"].as_array().unwrap().len() >= 3));
    let ended = &board["verdicts"]["triage"]["how_tasks_ended"];
    assert_eq!(ended["total"], json!(SCALE_WORK));
    assert_eq!(ended["rows"].as_array().unwrap().len(), 100);
    assert!(board["verdicts"]["triage"]["lanes"]["lanes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|lane| lane["items"].as_array().unwrap())
        .any(|item| item["folded_waits"].as_u64().unwrap() > 0));
    assert!(
        bytes.len() <= 512 * 1024,
        "board JSON is {} bytes",
        bytes.len()
    );
}

static STATEMENTS: AtomicU64 = AtomicU64::new(0);

fn count_statement(_: TraceEvent<'_>) {
    STATEMENTS.fetch_add(1, Ordering::Relaxed);
}

#[derive(Debug)]
struct Measured {
    statements: u64,
    work: QueryWork,
}

fn measure(ledger: &Ledger) -> Measured {
    let mut conn = Connection::open_with_flags(
        ledger.dir.path().join("ledger.sqlite3"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    conn.trace_v2(TraceEventCodes::SQLITE_TRACE_STMT, Some(count_statement))
        .unwrap();
    let before = STATEMENTS.load(Ordering::Relaxed);
    let (_, work) = query_run_board_work(&conn, SLUG, &params()).unwrap();
    Measured {
        statements: STATEMENTS.load(Ordering::Relaxed) - before,
        work,
    }
}

fn at_most_twice(small: u64, large: u64) -> bool {
    large * 100 <= small * 210
}

#[test]
fn rb_scale_twice_the_tasks_reads_with_the_same_statements_and_at_most_twice_the_work() {
    let one = measure(&scale_run(1));
    let two = measure(&scale_run(2));

    assert!(one.statements > 0 && one.work.sweep_steps > 0, "{one:?}");
    assert_eq!(two.statements, one.statements, "{one:?} {two:?}");
    assert!(
        at_most_twice(one.work.rows_read, two.work.rows_read),
        "{one:?} {two:?}"
    );
    assert!(
        at_most_twice(one.work.sweep_steps, two.work.sweep_steps),
        "{one:?} {two:?}"
    );
}

fn active_run(ledger: &mut Ledger, slug: &str, started: i64) -> String {
    let run_id = ledger.past_run(slug);
    ledger.sql(
        "UPDATE runs SET status = 'active', ended_at = NULL, started_at = ?2 WHERE run_id = ?1",
        &[&run_id, &stamp(started)],
    );
    run_id
}

fn listed(ledger: &Ledger, now: i64) -> Vec<Value> {
    ledger.sql(
        "UPDATE events SET at = (SELECT started_at FROM runs WHERE runs.run_id = events.run_id)
         WHERE kind = 'run_created'",
        &[],
    );
    let store = ledger.read_only();
    let list = query_run_list(store.conn(), None, at(now)).unwrap();
    let list = serde_json::to_value(list).unwrap();
    let workspaces = list["workspaces"].as_array().unwrap();
    workspaces
        .iter()
        .flat_map(|w| w["runs"].as_array().unwrap().clone())
        .collect()
}

fn listed_run<'a>(runs: &'a [Value], slug: &str) -> &'a Value {
    runs.iter().find(|r| r["slug"] == slug).unwrap()
}

#[test]
fn the_run_list_gives_a_headline_only_to_an_active_run_with_activity_in_24_h() {
    let mut ledger = ledger();
    let old = ledger.task(1, "W1: Old work", 0, &["src/a.rs"]);
    ledger.event(&old, "progress", 10, "old note");
    let fresh_run = active_run(&mut ledger, "fresh", 9_000);
    let fresh = ledger.task_in(&fresh_run, 1, "W1: New work", 9_000, &["src/b.rs"]);
    ledger.event_in(&fresh_run, &fresh, "progress", 9_990, "new note");

    let runs = listed(&ledger, 10_000);

    let stale = listed_run(&runs, SLUG);
    assert_eq!(stale["headline"], Value::Null);
    assert_eq!(stale["stage_line"], Value::Null);
    assert_eq!(stale["stale_days"], json!(6));
    let fresh = listed_run(&runs, "fresh");
    assert!(fresh["headline"]["text"].is_string(), "{fresh}");
    assert_eq!(fresh["stale_days"], Value::Null);
}

#[test]
fn the_run_list_keeps_a_quiet_run_with_a_working_worker_fresh() {
    let ledger = ledger();
    let task = ledger.task(1, "W1: Long work", 0, &["src/a.rs"]);
    let worker = ledger.worker(&task, 5, 6);
    ledger.sql(
        "UPDATE workers SET status = 'working', ended_at = NULL WHERE worker_id = ?1",
        &[&worker],
    );

    let runs = listed(&ledger, 10_000);

    let run = listed_run(&runs, SLUG);
    assert_eq!(run["stale_days"], Value::Null);
    assert!(run["headline"]["text"].is_string(), "{run}");
}

fn task_records(ledger: &Ledger, task: &str) {
    let run: String = ledger
        .store
        .conn()
        .query_row("SELECT run_id FROM tasks WHERE task_id = ?1", [task], |r| {
            r.get(0)
        })
        .unwrap();
    for (reason, sub, cause, from, to) in [
        ("held", Some("operator_hold"), "operator: wait", 0, Some(20)),
        ("blocked_by", None, "T-9 (running)", 20, Some(50)),
        ("no_worker_spawned", None, "", 50, None),
    ] {
        ledger.sql(
            "INSERT INTO task_waits (run_id, task_id, reason, sub_reason, cause_ref, started_at, ended_at)
             VALUES (?1, ?2, ?3, ?4, NULLIF(?5, ''), ?6, ?7)",
            &[&run, &task, &reason, &sub, &cause, &stamp(from), &to.map(stamp)],
        );
    }
    for (kind, mail, minute, text) in [
        ("question", "m1", 60, "QUESTION: which name?"),
        ("answered", "m1", 75, "Use board"),
        ("question", "m2", 80, "QUESTION: which port?"),
    ] {
        ledger.sql(
            "INSERT INTO events (at, run_id, task_id, actor, kind, text, mail_id, from_role)
             VALUES (?1, ?2, ?3, 'worker', ?4, ?5, ?6, 'dev-1')",
            &[&stamp(minute), &run, &task, &kind, &text, &mail],
        );
    }
    ledger.sql(
        "INSERT INTO task_conflicts (run_id, task_id, at, target_branch, files_json)
         VALUES (?1, ?2, ?3, 'fleet/board', '[\"src/a.rs\",\"src/b.rs\"]')",
        &[&run, &task, &stamp(90)],
    );
    ledger.sql(
        "INSERT INTO task_changed_files (task_id, worker_id, path) VALUES (?1, ?2, 'src/a.rs')",
        &[&task, &ledger.worker(task, 100, 120)],
    );
}

#[test]
fn task_dive_shows_recorded_waits_holds_questions_conflicts_and_changed_files() {
    let ledger = ledger();
    let task = ledger.task(1, "Wire it", 0, &["src/a.rs", "src/c.rs"]);
    task_records(&ledger, &task);
    let dive = ledger.task_dive("T-1");
    let waits = recorded(&dive["recorded_waits"]);
    let reasons: Vec<&str> = waits
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["reason"].as_str().unwrap())
        .collect();
    assert_eq!(reasons, ["hold", "dependency", "no_worker"]);
    assert_eq!(
        (&waits[1]["cause"], &waits[1]["text"]),
        (&json!("T-9 (running)"), &json!("30 m"))
    );
    assert_eq!(waits[2]["end"], json!(null));
    let holds = recorded(&dive["holds"]);
    assert_eq!(holds.as_array().unwrap().len(), 1);
    assert_eq!(
        (&holds[0]["cause"], &holds[0]["text"]),
        (&json!("operator: wait"), &json!("20 m"))
    );
    let questions = recorded(&dive["questions"]);
    assert_eq!(
        questions[0],
        json!({"from": "dev-1", "asked_at": stamp(60), "question": "QUESTION: which name?", "answer": "Use board", "open": false, "text": "15 m"})
    );
    assert_eq!(
        (&questions[1]["open"], &questions[1]["answer"]),
        (&json!(true), &json!(null))
    );
    assert_eq!(
        recorded(&dive["conflicts"]),
        json!([{"at": stamp(90), "branch": "fleet/board", "files": ["src/a.rs", "src/b.rs"]}])
    );
    assert_eq!(recorded(&dive["compactions"]), json!([]));
    assert_eq!(recorded(&dive["changed_files"]), json!(["src/a.rs"]));
    assert_eq!(dive["own_use"]["value"]["unused_own"], json!(["src/c.rs"]));
}

#[test]
fn task_dive_shows_each_compaction_with_its_outcome_and_tokens() {
    let ledger = ledger();
    let task = ledger.task(1, "Wire it", 0, &[]);
    let worker = ledger.worker(&task, 5, 200);
    ledger.sql(
        "INSERT INTO compactions (run_id, task_id, worker_id, role, requested_at, tokens_before, tokens_after, outcome)
         SELECT run_id, task_id, worker_id, 'dev-1', ?2, 347401, 76406, 'completed' FROM workers WHERE worker_id = ?1",
        &[&worker, &stamp(70)],
    );
    assert_eq!(
        recorded(&ledger.task_dive("T-1")["compactions"]),
        json!([{"at": stamp(70), "role": "dev-1", "outcome": "completed", "tokens": "347401 to 76406 tokens"}])
    );
}
