use std::path::{Path, PathBuf};

use horch_core::clock::civil::{DateTime, Duration, Utc};
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::Store;
use horch_core::telemetry::query::run_board::types::BoardParams;
use horch_core::telemetry::query::run_board::{
    query_chain_dive, query_resource_dive, query_run_board, query_run_list, query_run_map,
    query_task_dive,
};
use serde::Serialize;
use serde_json::Value;

const ACTIVE: &str = "run-board-demo";
const CLOSED: &str = "closed-pr";
const PERSONA: &str = "rust-developer";
const CONTENDED: &str = "src/skills.rs";
const CHAINED: &str = "src/core.rs";
const FIXTURE_ROOT: &str = "/repo";
const TASK_ID_MIDDLE: &str = "-0000-4000-8000-";

const FIXTURES: [&str; 9] = [
    "runs.json",
    "board-active.json",
    "map-active.json",
    "board-closed.json",
    "task-T-8.json",
    "task-T-9.json",
    "chain-0.json",
    "chain-longest.json",
    "resource-skills.json",
];

struct Ledger {
    dir: tempfile::TempDir,
    root: PathBuf,
    store: Store,
    run_ids: Vec<(String, String)>,
}

fn at(minutes: i64) -> DateTime<Utc> {
    horch_core::clock::parse("2026-12-01T10:00:00Z").unwrap() + Duration::minutes(minutes)
}

fn stamp(minutes: i64) -> String {
    horch_core::clock::stamp(at(minutes))
}

fn params() -> BoardParams {
    BoardParams::live(at(330))
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../horch/ui-tests/fixtures/run-board")
}

fn task_id(run_no: i64, seq: i64) -> String {
    format!("{run_no:08}{TASK_ID_MIDDLE}{seq:012}")
}

impl Ledger {
    fn new() -> Ledger {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        Ledger {
            dir,
            root,
            store,
            run_ids: Vec::new(),
        }
    }

    fn sql(&self, sql: &str, params: &[&dyn rusqlite::ToSql]) {
        self.store.conn().execute(sql, params).unwrap();
    }

    fn run(&mut self, slug: &str, started: i64) -> String {
        let root = self.root.clone();
        let run = self
            .store
            .immediate(|tx| {
                runs::create(
                    tx,
                    &root,
                    &NewRun {
                        slug: slug.into(),
                        run_branch: Some(format!("fleet/{slug}")),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        self.sql(
            "UPDATE runs SET started_at = ?2, workspace_id = 'ws-demo' WHERE run_id = ?1",
            &[&run.run_id, &stamp(started)],
        );
        self.run_ids
            .push((run.run_id.clone(), format!("run-id-{slug}")));
        run.run_id
    }

    fn task(&self, run: &str, seq: i64, title: &str, own: &[&str]) -> String {
        let id = task_id(i64::try_from(self.run_ids.len()).unwrap(), seq);
        self.sql(
            "INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona, claimable_by,
                kind, status, attempts, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, 'work', 'queued', 0, ?7, ?7)",
            &[&id, &run, &seq, &title, &format!("tickets/{seq}.md"), &PERSONA, &stamp(0)],
        );
        for path in own {
            self.sql(
                "INSERT INTO task_files (task_id, path, mode) VALUES (?1, ?2, 'own')",
                &[&id, path],
            );
        }
        id
    }

    fn set(&self, task: &str, assignments: &str) {
        self.sql(
            &format!("UPDATE tasks SET {assignments} WHERE task_id = ?1"),
            &[&task],
        );
    }

    fn block(&self, task: &str, blocker: &str) {
        self.sql(
            "INSERT INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
            &[&task, &blocker],
        );
    }

    fn worker(&self, task: &str, attempt: i64, span: (i64, Option<i64>), status: &str) {
        self.sql(
            "INSERT INTO workers (worker_id, run_id, persona, role, host, task_id, attempt, status,
                claimed_at, ended_at, legacy_record_id)
             VALUES (?1, (SELECT run_id FROM tasks WHERE task_id = ?3), ?2, ?4, 'local', ?3, ?5, ?6,
                ?7, ?8, ?9)",
            &[
                &format!("w-{task}-{attempt}"),
                &PERSONA,
                &task,
                &format!("rust-developer-{attempt}"),
                &attempt,
                &status,
                &stamp(span.0),
                &span.1.map(stamp),
                &format!("rec-{}-{attempt}", task),
            ],
        );
        self.set(task, &format!("attempts = {attempt}"));
    }

    fn work(&self, task: &str, claimed: i64, ended: i64) {
        self.worker(task, 1, (claimed, Some(ended)), "done");
        self.sql(
            "UPDATE tasks SET status = 'done', finished_at = ?2, summary = ?3 WHERE task_id = ?1",
            &[
                &task,
                &stamp(ended),
                &"DONE: the work landed. Gotchas: none.",
            ],
        );
        self.land(task, ended);
    }

    fn land(&self, task: &str, minute: i64) {
        self.sql(
            "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status,
                landed_commit, origin, created_at, landed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'fleet/run', 'landed', ?6, 'native', ?7, ?7)",
            &[
                &format!("wt-{task}"),
                &task,
                &self.root.to_string_lossy().as_ref(),
                &self
                    .root
                    .join(format!(".worktrees/{}", task))
                    .to_string_lossy()
                    .as_ref(),
                &format!("fleet/run-{}", task),
                &format!("{:040}", minute),
                &stamp(minute),
            ],
        );
    }

    fn event(&self, run: &str, task: &str, kind: &str, minute: i64, text: &str) {
        self.sql(
            "INSERT INTO events (at, run_id, task_id, actor, kind, text) VALUES (?1, ?2, ?3, 'horch', ?4, ?5)",
            &[&stamp(minute), &run, &task, &kind, &text],
        );
    }

    fn closed_pr_run(&mut self) {
        let run = self.run(CLOSED, -2000);
        let first = self.task(&run, 1, "Add the parser", &[CONTENDED]);
        let second = self.task(&run, 2, "Add the printer", &[CONTENDED]);
        self.work(&first, -1990, -1950);
        self.work(&second, -1050, -1000);
        self.sql(
            "UPDATE runs SET status = 'done', ended_at = ?2, remote = 'origin', pr_number = 42 WHERE run_id = ?1",
            &[&run, &stamp(-1000)],
        );
    }

    fn active_run(&mut self) {
        let run = self.run(ACTIVE, 0);
        let contract = self.task(&run, 1, "Write the contract", &["src/contract.rs"]);
        self.set(&contract, "wave = 1");
        self.work(&contract, 0, 30);
        let review = self.task(&run, 2, "Review T-1", &[]);
        self.set(
            &review,
            &format!("kind = 'review', parent_task_id = '{contract}'"),
        );
        self.work(&review, 30, 40);
        self.fan_out(&run, &contract);
        self.serial_chain(&run);
        let held = self.task(&run, 9, "Ship the docs", &["docs/"]);
        self.set(
            &held,
            "wave = 4, held_reason = 'operator: wait for the release notes'",
        );
        let cancelled = self.task(&run, 10, "Drop the old parser", &[]);
        self.set(
            &cancelled,
            "wave = 4, status = 'cancelled', finished_at = created_at",
        );
        self.shared_worktree(&run);
        self.records(&run);
    }

    fn records(&self, run: &str) {
        for (state, item, from, to) in [
            ("working", None, 0, Some(190)),
            ("waiting_on_capacity", Some("load_limit"), 190, Some(200)),
            ("working", None, 200, None),
        ] {
            self.sql(
                "INSERT INTO run_states (run_id, state, item_kind, started_at, ended_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                &[&run, &state, &item, &stamp(from), &to.map(stamp)],
            );
        }
        let (third, held) = (
            task_id(self.run_ids.len() as i64, 8),
            task_id(self.run_ids.len() as i64, 9),
        );
        for (task, reason, sub, cause, from, to) in [
            (&third, "blocked_by", None, "T-7 (running)", 0, Some(250)),
            (
                &third,
                "spawn_refused",
                Some("load_limit"),
                "load 24.1",
                250,
                Some(260),
            ),
            (
                &held,
                "held",
                Some("operator_hold"),
                "operator: wait for the release notes",
                0,
                None,
            ),
        ] {
            self.sql(
                "INSERT INTO task_waits (run_id, task_id, reason, sub_reason, cause_ref, started_at, ended_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                &[&run, &task, &reason, &sub, &cause, &stamp(from), &to.map(stamp)],
            );
        }
        for (kind, mail, minute, text) in [
            (
                "question",
                "m1",
                270,
                "QUESTION: which route draws the page?",
            ),
            ("answered", "m1", 280, "Use /runs"),
            (
                "question",
                "m2",
                315,
                "QUESTION: operator: may I drop the old page?",
            ),
        ] {
            self.sql(
                "INSERT INTO events (at, run_id, task_id, actor, kind, text, mail_id, from_role)
                 VALUES (?1, ?2, ?3, 'worker', ?4, ?5, ?6, 'dev-8')",
                &[&stamp(minute), &run, &third, &kind, &text, &mail],
            );
        }
        self.sql(
            "INSERT INTO task_conflicts (run_id, task_id, at, target_branch, files_json)
             VALUES (?1, ?2, ?3, 'fleet/active', '[\"src/page.rs\"]')",
            &[&run, &third, &stamp(295)],
        );
        self.sql(
            "INSERT INTO compactions (run_id, task_id, worker_id, role, requested_at, tokens_before, tokens_after, outcome)
             SELECT run_id, task_id, worker_id, 'dev-8', ?2, 310000, 70000, 'completed'
             FROM workers WHERE task_id = ?1 AND attempt = 2",
            &[&third, &stamp(320)],
        );
    }

    fn fan_out(&self, run: &str, contract: &str) {
        for (seq, name, claimed) in [(3, "alpha", 40), (4, "beta", 90), (5, "gamma", 140)] {
            let task = self.task(run, seq, &format!("Write skill {name}"), &[CONTENDED]);
            self.set(&task, "wave = 2");
            self.block(&task, contract);
            self.work(&task, claimed, claimed + 50);
        }
    }

    fn shared_worktree(&self, run: &str) {
        let tree = format!("wt-G-ui-{run}");
        self.sql(
            "INSERT INTO worktrees (worktree_id, repo_root, path, branch, base, status, created_at, group_name)
             VALUES (?1, ?2, ?3, 'fleet/run-G-ui', 'fleet/run', 'open', ?4, 'ui')",
            &[
                &tree,
                &self.root.to_string_lossy().as_ref(),
                &self.root.join(".worktrees/G-ui").to_string_lossy().as_ref(),
                &stamp(260),
            ],
        );
        self.sql(
            "INSERT INTO worktree_modes (worktree_id, run_id, name, scratch) VALUES (?1, ?2, 'ui', 0)",
            &[&tree, &run],
        );
        for seq in [8, 9] {
            self.set(
                &task_id(self.run_ids.len() as i64, seq),
                "worktree_mode = 'group', worktree_group = 'ui'",
            );
        }
    }

    fn serial_chain(&self, run: &str) {
        let first = self.task(run, 6, "Wire the CLI", &[CHAINED]);
        let second = self.task(run, 7, "Wire the server", &[CHAINED]);
        let third = self.task(run, 8, "Wire the page", &[CHAINED]);
        for task in [&first, &second, &third] {
            self.set(task, "wave = 3");
        }
        self.block(&second, &first);
        self.block(&third, &second);
        self.work(&first, 200, 230);
        self.work(&second, 230, 260);
        self.worker(&third, 1, (260, Some(300)), "incomplete");
        self.worker(&third, 2, (300, None), "working");
        self.set(&third, "status = 'running'");
        self.event(run, &third, "progress", 310, "the page renders the board");
    }

    fn routes(&self) -> Vec<(&'static str, String)> {
        let store = Store::open_read_only(&self.dir.path().join("ledger.sqlite3")).unwrap();
        let conn = store.conn();
        let p = params();
        let pairs: [(&str, String); 9] = [
            (
                "runs.json",
                self.normalize(pretty(&query_run_list(conn, None, p.now).unwrap())),
            ),
            (
                "board-active.json",
                self.normalize(pretty(&query_run_board(conn, ACTIVE, &p).unwrap())),
            ),
            (
                "map-active.json",
                self.normalize(pretty(&query_run_map(conn, ACTIVE, &p).unwrap())),
            ),
            (
                "board-closed.json",
                self.normalize(pretty(&query_run_board(conn, CLOSED, &p).unwrap())),
            ),
            (
                "task-T-8.json",
                self.normalize(pretty(&query_task_dive(conn, ACTIVE, "T-8", &p).unwrap())),
            ),
            (
                "task-T-9.json",
                self.normalize(pretty(&query_task_dive(conn, ACTIVE, "T-9", &p).unwrap())),
            ),
            (
                "chain-0.json",
                self.normalize(pretty(&query_chain_dive(conn, ACTIVE, "0", &p).unwrap())),
            ),
            (
                "chain-longest.json",
                self.normalize(pretty(
                    &query_chain_dive(conn, ACTIVE, "longest", &p).unwrap(),
                )),
            ),
            (
                "resource-skills.json",
                self.normalize(pretty(
                    &query_resource_dive(conn, ACTIVE, CONTENDED, &p).unwrap(),
                )),
            ),
        ];
        pairs.into_iter().collect()
    }

    fn normalize(&self, text: String) -> String {
        let root = self.root.to_string_lossy().into_owned();
        let text = text.replace(&root, FIXTURE_ROOT);
        let text = self
            .run_ids
            .iter()
            .fold(text, |text, (id, stable)| text.replace(id, stable));
        format!("{text}\n")
    }
}

fn pretty<T: Serialize>(value: &T) -> String {
    serde_json::to_string_pretty(value).unwrap()
}

fn fixture_ledger() -> Ledger {
    let mut ledger = Ledger::new();
    ledger.closed_pr_run();
    ledger.active_run();
    ledger
}

fn blessing() -> bool {
    std::env::var("HORCH_BLESS").ok().as_deref() == Some("1")
}

fn task_objects(value: &Value, found: &mut Vec<Value>) {
    match value {
        Value::Object(map) => {
            if map
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(is_task_id)
            {
                found.push(value.clone());
            }
            map.values().for_each(|v| task_objects(v, found));
        }
        Value::Array(items) => items.iter().for_each(|v| task_objects(v, found)),
        _ => {}
    }
}

fn is_task_id(id: &str) -> bool {
    id.len() == 36 && id[8..24] == *TASK_ID_MIDDLE
}

fn seq_of(id: &str) -> i64 {
    id[24..].parse().unwrap()
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn every_route_writes_the_fixture_file_that_the_ui_tests_read() {
    let routes = fixture_ledger().routes();
    let names: Vec<&str> = routes.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, FIXTURES);
    let dir = fixture_dir();
    if blessing() {
        std::fs::create_dir_all(&dir).unwrap();
    }
    for (name, text) in &routes {
        let path = dir.join(name);
        if blessing() {
            std::fs::write(&path, text).unwrap();
        }
        let kept = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}; run with HORCH_BLESS=1", path.display()));
        assert!(
            kept == *text,
            "{name} differs from the JSON that the route sends; a field changed. Bless with HORCH_BLESS=1 only when the plan changes the JSON"
        );
    }
}

#[test]
fn every_task_object_of_every_route_carries_its_label_next_to_its_id() {
    for (name, text) in fixture_ledger().routes() {
        let mut found = Vec::new();
        task_objects(&parse(&text), &mut found);
        for task in found {
            let label = format!("T-{}", seq_of(task["id"].as_str().unwrap()));
            assert_eq!(task["label"], Value::from(label), "{name}: {task}");
        }
    }
}

#[test]
fn the_fixture_holds_every_shape_that_the_ui_must_render() {
    let routes = fixture_ledger().routes();
    let board = parse(&routes[1].1);
    let states: Vec<&str> = board["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["state"].as_str().unwrap())
        .collect();
    for state in ["done", "running", "held", "cancelled"] {
        assert!(states.contains(&state), "no {state} task: {states:?}");
    }
    assert_eq!(board["groups"].as_array().unwrap().len(), 1);
    assert_eq!(board["verdicts"]["plan"]["chains"][0]["id"], "chain:0");
    assert!(board["verdicts"]["plan"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["path"] == CONTENDED));
    assert!(board["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["attempts"] == 2));
    assert!(board["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["reviews"].as_array().unwrap().len() == 1));
    let lanes = &board["verdicts"]["triage"]["lanes"];
    assert_eq!(lanes["default_lanes_mode"], "worktree");
    assert!(lanes["lanes_by_worktree"]
        .as_array()
        .unwrap()
        .iter()
        .any(|lane| lane["label"] == "G-ui (2 tasks, 1 land)"));
    assert!(board["verdicts"]["checkin"]["who_works"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["worktree_group"] == "ui"));
    let runs = parse(&routes[0].1);
    assert_eq!(runs["workspaces"][0]["runs"].as_array().unwrap().len(), 2);
}
