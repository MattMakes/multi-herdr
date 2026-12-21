use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::Store;
use serde_json::{json, Value};

const NOW: &str = "2030-01-01T00:00:00Z";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn with_a_question() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let world = World { _tmp: tmp, root };
        std::fs::create_dir_all(world.project()).unwrap();
        let mut store = Store::open(&world.db()).unwrap();
        let task = store
            .immediate(|tx| {
                let new = NewRun {
                    slug: "board".into(),
                    workspace_id: Some("elsewhere".into()),
                    ..Default::default()
                };
                let run = runs::create(tx, &world.project(), &new)?;
                let task = NewTask::work("alpha", "alpha.md", "dev");
                tasks::add(tx, &run, &task, Actor::Orchestrator)
            })
            .unwrap();
        for (at, kind) in [
            ("2029-12-31T23:00:00Z", "question"),
            ("2029-12-31T23:07:30Z", "answered"),
        ] {
            store
                .conn()
                .execute(
                    "INSERT INTO events (at, run_id, task_id, actor, kind, text, mail_id)
                     VALUES (?1, ?2, ?3, 'worker', ?4, 'which one?', 'abcd1234')",
                    [at, &task.run_id, &task.task_id, kind],
                )
                .unwrap();
        }
        world
    }

    fn project(&self) -> PathBuf {
        self.root.join("proj")
    }

    fn db(&self) -> PathBuf {
        self.root.join("ledger.sqlite3")
    }

    fn records(&self, flags: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(["ledger", "facts", "--run", "board", "--records"])
            .args(flags)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.root.join("home"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_PROJECT_DIR", self.project())
            .env("HORCH_LEDGER_DB", self.db())
            .env("HORCH_NOW", NOW)
            .env("HORCH_WORKSPACE", "here")
            .env("HORCH_ROLE", "orchestrator")
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn records_ok(&self, flags: &[&str]) -> String {
        let out = self.records(flags);
        assert!(
            out.status.success(),
            "{flags:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}

#[test]
fn records_json_holds_the_paired_question_at_the_pinned_time() {
    let world = World::with_a_question();
    let facts: Value = serde_json::from_str(&world.records_ok(&["--json"])).unwrap();
    assert_eq!(facts["schema_version"], 1);
    assert_eq!(facts["generated_at"], NOW);
    assert_eq!(facts["run"]["slug"], "board");
    let question = &facts["tasks"][0]["questions"]["rows"][0];
    assert_eq!(question["wait_s"], 450);
    assert_eq!(question["open"], false);
    assert_eq!(facts["searches"], json!({"recorded": false, "rows": []}));
}

#[test]
fn records_text_prints_the_run_and_says_not_recorded() {
    let text = World::with_a_question().records_ok(&[]);
    assert!(text.starts_with("Run board ("), "{text}");
    for line in [
        "    #abcd1234 question from -: answered after 450 s",
        "Run state: not recorded",
        "Searches: not recorded",
    ] {
        assert!(text.lines().any(|l| l == line), "no {line:?} in:\n{text}");
    }
    assert!(text.ends_with('\n'), "{text:?}");
}

#[test]
fn records_print_the_same_bytes_each_time() {
    let world = World::with_a_question();
    for flags in [&[][..], &["--json"][..]] {
        assert_eq!(
            world.records_ok(flags),
            world.records_ok(flags),
            "{flags:?}"
        );
    }
}

#[test]
fn records_leave_the_ledger_file_and_the_owner_of_the_run_as_they_are() {
    let world = World::with_a_question();
    let before = std::fs::read(world.db()).unwrap();
    world.records_ok(&[]);
    world.records_ok(&["--json"]);
    assert_eq!(std::fs::read(world.db()).unwrap(), before);
    let owner: String = Store::open_read_only(&world.db())
        .unwrap()
        .conn()
        .query_row("SELECT workspace_id FROM runs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(owner, "elsewhere");
}

#[test]
fn records_refuse_the_flags_that_only_shape_the_board() {
    let world = World::with_a_question();
    for flags in [
        &["--work"][..],
        &["--task", "T-1", "--json"][..],
        &["--scope", "project"][..],
        &["--as-of", NOW][..],
        &["--project-runs", "5"][..],
    ] {
        let out = world.records(flags);
        let error = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{flags:?}: {error}");
        assert!(error.contains("cannot be used with"), "{flags:?}: {error}");
    }
}
