#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::{schema, Store};
use rusqlite::Connection;
use serde_json::Value;

const PATH: &str = "/usr/bin:/bin";
const NOW: &str = "2030-01-01T00:00:00Z";
const AS_OF: &str = "2029-12-31T00:00:00Z";
const SCHEMA_13_LEDGER: &str =
    include_str!("../../horch-core/tests/fixtures/taskledger/version-13.sql");

#[track_caller]
fn unless_gone<T>(result: std::io::Result<T>) -> Option<T> {
    match result {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        other => Some(other.unwrap()),
    }
}

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn seeded() -> World {
        let world = World::empty();
        std::fs::create_dir_all(world.project()).unwrap();
        seed(&world.db(), &world.project());
        world
    }

    fn of_schema_13() -> World {
        let world = World::empty();
        let conn = Connection::open(world.db()).unwrap();
        conn.execute_batch(SCHEMA_13_LEDGER).unwrap();
        conn.execute(
            "UPDATE projects SET root = ?1",
            [world.project().to_str().unwrap()],
        )
        .unwrap();
        conn.execute("UPDATE tasks SET status = 'running'", [])
            .unwrap();
        world
    }

    fn of_a_newer_schema() -> World {
        let world = World::seeded();
        let conn = Connection::open(world.db()).unwrap();
        for header in ["user_version", "application_id"] {
            conn.pragma_update(None, header, schema::VERSION + 1)
                .unwrap();
        }
        world
    }

    fn make_ledger_read_only(&self) {
        let mut mode = std::fs::metadata(self.db()).unwrap().permissions();
        mode.set_readonly(true);
        std::fs::set_permissions(self.db(), mode).unwrap();
    }

    fn schema_version(&self) -> i64 {
        Connection::open(self.db())
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }

    fn names_with(&self, part: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            let Some(entries) = unless_gone(std::fs::read_dir(folder)) else {
                continue;
            };
            for entry in entries.filter_map(unless_gone) {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.contains(part) {
                    found.push(name);
                }
                if unless_gone(entry.file_type()).is_some_and(|kind| kind.is_dir()) {
                    folders.push(entry.path());
                }
            }
        }
        found
    }

    fn assert_upgraded_with_1_backup_and_no_background_process(&self) {
        assert_eq!(self.schema_version(), schema::VERSION);
        assert_eq!(self.names_with("ledger.v13-backup-").len(), 1);
        assert_eq!(self.names_with("watchdog-"), Vec::<String>::new());
        assert_eq!(self.names_with("courier"), Vec::<String>::new());
        let watchdog: Option<i64> = Connection::open(self.db())
            .unwrap()
            .query_row("SELECT watchdog_pid FROM runs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(watchdog, None);
    }

    fn empty() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("proj")).unwrap();
        World { _tmp: tmp, root }
    }

    fn project(&self) -> PathBuf {
        self.root.join("proj")
    }

    fn db(&self) -> PathBuf {
        self.root.join("ledger.sqlite3")
    }

    fn horch(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_horch"));
        cmd.args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_PROJECT_DIR", self.project())
            .env("HORCH_LEDGER_DB", self.db())
            .env("HORCH_NOW", NOW)
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1")
            .env("HORCH_TELEMETRY_PORT", "0")
            .stdin(Stdio::null());
        cmd
    }

    fn facts(&self, flags: &[&str]) -> Output {
        let args: Vec<&str> = ["ledger", "facts"].iter().chain(flags).copied().collect();
        self.horch(&args).output().unwrap()
    }

    fn facts_ok(&self, flags: &[&str]) -> String {
        let out = self.facts(flags);
        assert!(
            out.status.success(),
            "{flags:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}

fn seed(db: &Path, project: &Path) {
    let mut store = Store::open(db).unwrap();
    store
        .immediate(|tx| {
            let board = runs::create(
                tx,
                project,
                &NewRun {
                    slug: "board".into(),
                    run_branch: Some("fleet/board".into()),
                    ..Default::default()
                },
            )?;
            tasks::add(
                tx,
                &board,
                &NewTask::work("alpha", "tickets/alpha.md", "dev"),
                Actor::Orchestrator,
            )?;
            runs::create(
                tx,
                project,
                &NewRun {
                    slug: "empty".into(),
                    ..Default::default()
                },
            )?;
            Ok(())
        })
        .unwrap();
}

struct Server {
    child: Child,
    port: u16,
}

impl Server {
    fn start(world: &World) -> Server {
        let child = world
            .horch(&["telemetry"])
            .env_remove("HORCH_NO_WATCHDOG")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let file = world.root.join("state/telemetry/server.json");
        let deadline = Instant::now() + Duration::from_secs(30);
        let port = loop {
            let info = std::fs::read_to_string(&file)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok());
            if let Some(port) = info.and_then(|i| i["port"].as_u64()) {
                break u16::try_from(port).unwrap();
            }
            assert!(Instant::now() < deadline, "no telemetry/server.json");
            std::thread::sleep(Duration::from_millis(50));
        };
        Server { child, port }
    }

    fn body(&self, path: &str) -> String {
        let (head, body) = self.answer(path);
        assert!(head.starts_with("HTTP/1.1 200"), "{path}: {head}\n{body}");
        body
    }

    fn answer(&self, path: &str) -> (String, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let host = format!("127.0.0.1:{}", self.port);
        let raw = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        stream.write_all(raw.as_bytes()).unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        (head.to_string(), body.to_string())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn text_prints_the_headline_line_first_then_the_stage_line_and_time_to_land() {
    let world = World::seeded();
    let board: Value =
        serde_json::from_str(&world.facts_ok(&["--run", "board", "--json"])).unwrap();
    let text = world.facts_ok(&["--run", "board"]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], board["headline"]["text"].as_str().unwrap());
    assert!(
        lines[1].starts_with("Stage: brief · spec · tickets · "),
        "{text}"
    );
    let parts = ["1. Task work", "2. Finish tail", "3. Expected waiting"];
    let at: Vec<usize> = parts
        .iter()
        .map(|p| {
            lines
                .iter()
                .position(|l| l.starts_with(p))
                .unwrap_or(usize::MAX)
        })
        .collect();
    assert!(at[0] >= 2 && at[0] < at[1] && at[1] < at[2], "{text}");
}

fn seed_contended(world: &World) {
    let store = Store::open(&world.db()).unwrap();
    let run_id = store
        .conn()
        .query_row("SELECT run_id FROM runs WHERE slug = 'board'", [], |r| {
            r.get::<_, String>(0)
        })
        .unwrap();
    for (seq, claimed, ended) in [(2, "10:00", "11:00"), (3, "11:00", "12:00")] {
        let task = format!("contended-task-uuid-{seq}");
        store
            .conn()
            .execute_batch(&format!(
                "INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona, claimable_by, kind,
                    status, attempts, created_at, updated_at, finished_at)
                 VALUES ('{task}', '{run_id}', {seq}, 'Edit lib {seq}', 'tickets/{seq}.md', 'dev', 'dev', 'work', 'done', 1,
                    '2029-12-30T10:00:00Z', '2029-12-30T10:00:00Z', '2029-12-30T{ended}:00Z');
                 INSERT INTO task_files (task_id, path, mode) VALUES ('{task}', 'src/lib.rs', 'own');
                 INSERT INTO workers (worker_id, run_id, persona, host, task_id, attempt, status,
                    claimed_at, ended_at)
                 VALUES ('w-{seq}', '{run_id}', 'dev', 'local', '{task}', 1, 'done',
                    '2029-12-30T{claimed}:00Z', '2029-12-30T{ended}:00Z');"
            ))
            .unwrap();
    }
}

#[test]
fn text_names_the_tasks_of_a_contended_resource_by_label_not_by_id() {
    let world = World::seeded();
    seed_contended(&world);
    let text = world.facts_ok(&["--run", "board"]);
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("src/lib.rs:"))
        .unwrap_or_else(|| panic!("no src/lib.rs resource line:\n{text}"));
    assert!(line.contains("tasks T-2, T-3 ·"), "{line}");
    assert!(!line.contains("contended-task-uuid"), "{line}");
}

#[test]
fn json_matches_the_http_board_and_task_routes_byte_for_byte() {
    let world = World::seeded();
    let server = Server::start(&world);
    let cases: [(&[&str], String); 5] = [
        (
            &["--run", "board", "--json"],
            "/api/runs/board/board".into(),
        ),
        (
            &[
                "--run",
                "board",
                "--scope",
                "project",
                "--project-runs",
                "5",
                "--json",
            ],
            "/api/runs/board/board?scope=project&project_runs=5".into(),
        ),
        (
            &["--run", "board", "--as-of", AS_OF, "--json"],
            format!("/api/runs/board/board?as_of={AS_OF}"),
        ),
        (
            &["--run", "empty", "--json"],
            "/api/runs/empty/board".into(),
        ),
        (
            &["--run", "board", "--task", "T-1", "--json"],
            "/api/runs/board/tasks/T-1".into(),
        ),
    ];
    for (flags, path) in cases {
        assert_eq!(world.facts_ok(flags), server.body(&path), "{flags:?}");
    }
}

#[test]
fn an_empty_run_still_prints_its_headline_first() {
    let world = World::seeded();
    let board: Value =
        serde_json::from_str(&world.facts_ok(&["--run", "empty", "--json"])).unwrap();
    let text = world.facts_ok(&["--run", "empty"]);
    assert_eq!(
        text.lines().next(),
        Some(board["headline"]["text"].as_str().unwrap())
    );
}

#[test]
fn work_prints_the_time_and_the_work_of_1_board_query_instead_of_the_board() {
    let world = World::seeded();
    let work: Value = serde_json::from_str(&world.facts_ok(&["--run", "board", "--work"])).unwrap();
    let keys: Vec<&str> = work
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["elapsed_ms", "rows_read", "sweep_steps"]);
    assert!(work["elapsed_ms"].is_u64(), "{work}");
    assert!(work["rows_read"].as_u64().unwrap() > 0, "{work}");
    assert!(work["sweep_steps"].as_u64().unwrap() > 0, "{work}");
}

#[test]
fn work_refuses_the_json_and_task_flags() {
    let world = World::seeded();
    assert!(!world
        .facts(&["--run", "board", "--work", "--json"])
        .status
        .success());
    assert!(!world
        .facts(&["--run", "board", "--work", "--task", "T-1"])
        .status
        .success());
}

#[test]
fn an_unknown_run_exits_non_zero_and_names_the_run() {
    let world = World::seeded();
    let out = world.facts(&["--run", "nope"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("nope"), "{}", stderr(&out));
}

#[test]
fn an_unknown_task_exits_non_zero_and_names_the_task() {
    let world = World::seeded();
    let out = world.facts(&["--run", "board", "--task", "T-9", "--json"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("T-9"), "{}", stderr(&out));
}

#[test]
fn an_invalid_as_of_exits_non_zero_and_names_the_timestamp() {
    let world = World::seeded();
    let out = world.facts(&["--run", "board", "--as-of", "yesterday"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("yesterday"), "{}", stderr(&out));
}

#[test]
fn project_runs_outside_1_to_50_is_refused() {
    let world = World::seeded();
    for bad in ["0", "51"] {
        let out = world.facts(&["--run", "board", "--project-runs", bad]);
        assert!(!out.status.success(), "{bad}");
    }
}

#[test]
fn facts_never_changes_the_ledger_file() {
    let world = World::seeded();
    let before = std::fs::read(world.db()).unwrap();
    world.facts_ok(&["--run", "board"]);
    world.facts_ok(&["--run", "board", "--scope", "project", "--json"]);
    world.facts_ok(&["--run", "board", "--task", "T-1", "--json"]);
    assert_eq!(std::fs::read(world.db()).unwrap(), before);
}

#[test]
fn without_a_ledger_facts_fails_and_creates_none() {
    let world = World::empty();
    let out = world.facts(&["--run", "board"]);
    assert!(!out.status.success());
    assert!(!world.db().exists(), "a read must not create the ledger");
}

#[test]
fn facts_upgrades_a_ledger_of_schema_13_and_prints_the_board() {
    for flags in [&[][..], &["--json"], &["--records"]] {
        let world = World::of_schema_13();
        let args = [&["ledger", "facts", "--run", "board"], flags].concat();
        let out = world
            .horch(&args)
            .env_remove("HORCH_NO_WATCHDOG")
            .output()
            .unwrap();
        assert!(out.status.success(), "{flags:?}: {}", stderr(&out));
        assert!(!out.stdout.is_empty(), "{flags:?}");
        world.assert_upgraded_with_1_backup_and_no_background_process();
    }
}

#[test]
fn the_board_routes_upgrade_a_ledger_of_schema_13_once() {
    let world = World::of_schema_13();
    let server = Server::start(&world);
    let board: Value = serde_json::from_str(&server.body("/api/runs/board/board")).unwrap();
    assert_eq!(board["tasks"][0]["title"], "alpha");
    let list: Value = serde_json::from_str(&server.body("/api/runs")).unwrap();
    assert_eq!(list["workspaces"][0]["runs"][0]["slug"], "board");
    drop(server);
    world.assert_upgraded_with_1_backup_and_no_background_process();
}

fn assert_refused_with(world: &World, sentence: &str) {
    let before = std::fs::read(world.db()).unwrap();
    for flags in [&[][..], &["--json"], &["--records"]] {
        let out = world.facts(&[&["--run", "board"], flags].concat());
        assert_eq!(out.status.code(), Some(1), "{flags:?}");
        let text = stderr(&out);
        assert_eq!(
            text.lines().last(),
            Some(format!("horch: {sentence}").as_str()),
            "{text}"
        );
    }
    let server = Server::start(world);
    for path in ["/api/runs", "/api/runs/board/board", "/api/runs/board/map"] {
        let (head, body) = server.answer(path);
        assert!(head.starts_with("HTTP/1.1 500"), "{path}: {head}");
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["error"], sentence, "{path}");
    }
    assert_eq!(std::fs::read(world.db()).unwrap(), before);
    assert_eq!(world.names_with("-backup-"), Vec::<String>::new());
}

#[test]
fn a_read_only_ledger_of_schema_13_is_refused_with_the_versions_and_what_to_do() {
    let world = World::of_schema_13();
    world.make_ledger_read_only();
    let sentence = format!(
        "the task ledger {} is schema version 13 and this horch needs schema version {}, but \
         horch cannot upgrade the file: make the file and its folder writable, then run \
         `horch ledger status`, which upgrades the ledger or prints the cause",
        world.db().display(),
        schema::VERSION
    );
    assert_refused_with(&world, &sentence);
}

#[test]
fn a_ledger_of_a_newer_schema_is_refused_with_the_versions_and_what_to_do() {
    let world = World::of_a_newer_schema();
    let sentence = format!(
        "the task ledger {} is schema version {} and this horch reads only up to schema version \
         {}: run `horch self-update`, then try again",
        world.db().display(),
        schema::VERSION + 1,
        schema::VERSION
    );
    assert_refused_with(&world, &sentence);
}

#[test]
fn the_walk_skips_a_folder_that_is_gone() {
    let world = World::empty();
    std::fs::remove_dir_all(&world.root).unwrap();
    assert_eq!(world.names_with("proj"), Vec::<String>::new());
}

#[test]
#[should_panic(expected = "NotADirectory")]
fn the_walk_fails_on_a_folder_that_it_cannot_read() {
    let mut world = World::empty();
    let file = world.root.join("file");
    std::fs::write(&file, "").unwrap();
    world.root = file;
    world.names_with("proj");
}
