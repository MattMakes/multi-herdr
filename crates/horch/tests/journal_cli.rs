use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use horch_core::taskledger::Store;
use serde_json::Value;

const NOW: &str = "2026-12-12T12:00:00Z";
const TZ: &str = "+02:00";
const DAY: &str = "2026-12-12";

struct World {
    tmp: tempfile::TempDir,
}

fn hook(id: &str, ts: &str, harness: &str, session: &str, kind: &str, extra: Value) -> String {
    let mut line = serde_json::json!({
        "event_id": format!("{id:0>24}"),
        "ts": ts,
        "harness": harness,
        "session_id": session,
        "kind": kind,
    });
    for (k, v) in extra.as_object().unwrap() {
        line[k] = v.clone();
    }
    line.to_string()
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let w = World { tmp };
        for dir in ["home", "state/telemetry", "alpha", "beta"] {
            std::fs::create_dir_all(w.tmp.path().join(dir)).unwrap();
        }
        w
    }

    fn root(&self) -> PathBuf {
        std::fs::canonicalize(self.tmp.path()).unwrap()
    }

    fn project(&self, name: &str) -> String {
        self.root().join(name).display().to_string()
    }

    fn ledger(&self) -> PathBuf {
        self.root().join("ledger.db")
    }

    fn fixture(&self) {
        self.write_ledger();
        self.write_hooks();
        self.write_summaries();
    }

    fn write_ledger(&self) {
        let store = Store::open(&self.ledger()).unwrap();
        let alpha = self.project("alpha");
        let sql = format!(
            "INSERT INTO projects (project_id, root, created_at) VALUES ('p1', '{alpha}', '2026-12-01T00:00:00Z');
             INSERT INTO runs (run_id, project_id, slug, title, run_branch, status, started_at)
               VALUES ('r1', 'p1', 'alpha-run', 'Alpha work', 'fleet/alpha-run', 'active', '2026-12-12T08:00:00Z');
             INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona, claimable_by, status, summary, created_at, updated_at, finished_at)
               VALUES ('t1', 'r1', 1, 'Add the parser', 'tickets/01.md', 'dev', 'dev', 'done', 'Added the parser and its tests', '2026-12-12T08:00:00Z', '2026-12-12T09:00:00Z', '2026-12-12T09:00:00Z');
             INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona, claimable_by, status, created_at, updated_at)
               VALUES ('t2', 'r1', 2, 'Add the store', 'tickets/02.md', 'dev', 'dev', 'running', '2026-12-12T08:00:00Z', '2026-12-12T10:00:00Z');
             INSERT INTO workers (worker_id, run_id, kind, persona, role, harness, host, session_id, status, spawned_at, claimed_at)
               VALUES ('w0', 'r1', 'orchestrator', 'orchestrator', 'orchestrator', 'claude', 'h', 's-orch', 'working', '2026-12-12T08:00:00Z', NULL);
             INSERT INTO workers (worker_id, run_id, kind, persona, role, harness, host, session_id, task_id, attempt, status, spawned_at, claimed_at, ended_at)
               VALUES ('w1', 'r1', 'worker', 'dev', 'dev-1', 'claude', 'h', 's-w1', 't1', 1, 'done', '2026-12-12T08:10:00Z', '2026-12-12T08:10:00Z', '2026-12-12T09:00:00Z');
             INSERT INTO workers (worker_id, run_id, kind, persona, role, harness, host, session_id, task_id, attempt, status, spawned_at, claimed_at)
               VALUES ('w2', 'r1', 'worker', 'dev', 'dev-2', 'codex', 'h', 's-w2', 't2', 1, 'working', '2026-12-12T10:00:00Z', '2026-12-12T10:00:00Z');
             INSERT INTO events (at, run_id, task_id, worker_id, actor, kind, text)
               VALUES ('2026-12-12T11:00:00Z', 'r1', 't2', 'w2', 'worker', 'progress', 'reading the schema');
             INSERT INTO events (at, run_id, task_id, worker_id, actor, kind, text)
               VALUES ('2026-12-12T11:30:00Z', 'r1', 't2', 'w2', 'worker', 'progress', 'writing   the
               tests');"
        );
        store.conn().execute_batch(&sql).unwrap();
    }

    fn write_hooks(&self) {
        let alpha = self.project("alpha");
        let beta = self.project("beta");
        let lines = [
            hook(
                "a1",
                "2026-12-12T11:50:00Z",
                "codex",
                "s-w2",
                "tool_start",
                serde_json::json!({"tool_name": "Bash", "worker_id": "w2", "project": alpha}),
            ),
            hook(
                "b1",
                "2026-12-11T21:30:00Z",
                "claude",
                "s-op1",
                "prompt",
                serde_json::json!({"prompt_preview": "fix the login flow", "project": beta}),
            ),
            hook(
                "b2",
                "2026-12-11T22:30:00Z",
                "claude",
                "s-op1",
                "session_end",
                serde_json::json!({"project": beta}),
            ),
            hook(
                "c1",
                "2026-12-12T11:55:00Z",
                "codex",
                "s-op2",
                "prompt",
                serde_json::json!({"prompt_preview": "refactor the store", "project": alpha, "model": "gpt-5"}),
            ),
            hook(
                "c2",
                "2026-12-12T11:58:00Z",
                "codex",
                "s-op2",
                "tool_start",
                serde_json::json!({"tool_name": "apply_patch", "project": alpha}),
            ),
        ];
        let path = self.root().join("state/telemetry/hooks-2026-12.jsonl");
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
    }

    fn write_summaries(&self) {
        let line = serde_json::json!({
            "session_id": "s-op1",
            "harness": "claude",
            "generated_at": "2026-12-11T22:40:00Z",
            "status": "ok",
            "summary": "Fixed the login flow",
        });
        let path = self
            .root()
            .join("state/telemetry/journal-summaries-2026-12.jsonl");
        std::fs::write(path, format!("{line}\n")).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let root = self.root();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_horch"));
        cmd.arg("journal")
            .args(args)
            .current_dir(&root)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", root.join("home"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_LEDGER_DB", self.ledger())
            .env("HORCH_NOW", NOW)
            .env("HORCH_TZ_OFFSET", TZ)
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .stdin(Stdio::null());
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        let out = self.command(args).output().unwrap();
        assert_eq!(markdown_files(self.tmp.path()), Vec::<PathBuf>::new());
        out
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "horch journal {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}

fn markdown_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(markdown_files(&path));
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
    out
}

fn expected_day(w: &World) -> String {
    let alpha = w.project("alpha");
    let beta = w.project("beta");
    format!(
        "# Journal 2026-12-12 (+02:00)

## In Flight

- **T-2** Add the store · dev-2 (codex) · sessions s-w2 · started 12:00 · last hook 13:50 · last tool Bash · progress: writing the tests
- **s-op2** codex · {alpha} · started 13:55 · last hook 13:58 · last tool apply_patch · prompt: refactor the store

## Fleet Runs

### alpha-run - Alpha work

`{alpha}` · active · branch fleet/alpha-run · PR - · orchestrator sessions s-orch

- **T-1** Add the parser · done · 10:10 - 11:00 · dev-1 (claude) · sessions s-w1 · Added the parser and its tests
- **T-2** Add the store · running · 12:00 - in flight · dev-2 (codex) · sessions s-w2 · -

## Operator Sessions

- **s-op1** claude · {beta} · 2026-12-11 23:30 - 00:30 · Fixed the login flow
- **s-op2** codex · {alpha} · 13:55 - in flight · refactor the store (summary pending)
"
    )
}

#[test]
fn a_fixture_day_prints_its_markdown_and_writes_no_file() {
    let w = World::new();
    w.fixture();
    assert_eq!(w.ok(&["--date", DAY]), expected_day(&w));
}

#[test]
fn the_default_date_is_the_local_today() {
    let w = World::new();
    w.fixture();
    assert_eq!(w.ok(&[]), expected_day(&w));
}

#[test]
fn json_prints_the_journal_day() {
    let w = World::new();
    w.fixture();
    let day: Value = serde_json::from_str(&w.ok(&["--date", DAY, "--json"])).unwrap();
    assert_eq!(day["date"], DAY);
    assert_eq!(day["offset"], TZ);
    assert_eq!(day["from"], "2026-12-11T22:00:00Z");
    assert_eq!(day["to"], "2026-12-12T22:00:00Z");
    assert_eq!(day["project"], Value::Null);
    let run = &day["runs"][0];
    assert_eq!(run["slug"], "alpha-run");
    assert_eq!(
        run["orchestrator_session_ids"],
        serde_json::json!(["s-orch"])
    );
    let tasks: Vec<(&str, bool)> = run["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["task_id"].as_str().unwrap(),
                t["in_flight"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(tasks, [("T-1", false), ("T-2", true)]);
    assert_eq!(
        run["tasks"][1]["live"]["progress_line"],
        "writing the tests"
    );
    assert_eq!(day["standalone"], serde_json::json!([]));
    let operator: Vec<(&str, &str)> = day["operator"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["session_id"].as_str().unwrap(),
                o["summary_source"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(operator, [("s-op1", "model"), ("s-op2", "pending")]);
    assert_eq!(day["operator"][0]["started_at"], "2026-12-11T21:30:00Z");
    assert_eq!(day["operator"][0]["ended_at"], "2026-12-11T22:30:00Z");
}

#[test]
fn project_keeps_only_the_named_project() {
    let w = World::new();
    w.fixture();
    let day: Value =
        serde_json::from_str(&w.ok(&["--date", DAY, "--project", "BETA", "--json"])).unwrap();
    assert_eq!(day["project"], "BETA");
    assert_eq!(day["runs"], serde_json::json!([]));
    let sessions: Vec<&str> = day["operator"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["session_id"].as_str().unwrap())
        .collect();
    assert_eq!(sessions, ["s-op1"]);
    let text = w.ok(&["--date", DAY, "--project", &w.project("alpha")]);
    assert!(text.contains("### alpha-run"), "{text}");
    assert!(!text.contains("s-op1"), "{text}");
    assert!(text.contains("s-op2"), "{text}");
}

#[test]
fn the_entry_across_midnight_shows_on_the_day_before_too() {
    let w = World::new();
    w.fixture();
    let text = w.ok(&["--date", "2026-12-11"]);
    assert!(
        text.contains("- **s-op1** claude · ")
            && text.contains(" · 23:30 - 2026-12-12 00:30 · Fixed the login flow"),
        "{text}"
    );
    assert!(!text.contains("s-op2"), "{text}");
}

#[test]
fn no_ledger_gives_an_empty_fleet() {
    let w = World::new();
    w.write_hooks();
    let day: Value = serde_json::from_str(&w.ok(&["--date", DAY, "--json"])).unwrap();
    assert_eq!(day["runs"], serde_json::json!([]));
    let sessions: Vec<&str> = day["operator"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["session_id"].as_str().unwrap())
        .collect();
    assert_eq!(sessions, ["s-op1", "s-w2", "s-op2"]);
    assert!(!w.ledger().exists());
}

#[test]
fn a_bad_date_fails_with_the_expected_format() {
    let w = World::new();
    for bad in ["12/12/2026", "2026-13-01", "2026-12-12T00:00:00Z", "today"] {
        let out = w.run(&["--date", bad]);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "--date {bad} passed");
        assert!(err.contains("YYYY-MM-DD"), "--date {bad}: {err}");
        assert!(out.stdout.is_empty(), "--date {bad} printed a day");
    }
}

#[test]
fn watch_prints_the_day_until_it_is_stopped() {
    let w = World::new();
    w.fixture();
    let mut child = w
        .command(&["--date", DAY, "--watch"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let printed = lines
        .by_ref()
        .map_while(Result::ok)
        .any(|l| l.starts_with("## Operator Sessions"));
    let still_running = child.try_wait().unwrap().is_none();
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(printed);
    assert!(still_running);
    assert_eq!(markdown_files(w.tmp.path()), Vec::<PathBuf>::new());
}
