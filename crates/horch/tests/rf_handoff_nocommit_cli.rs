#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::taskledger::Store;
use sha2::{Digest, Sha256};

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const DEAD_PID: u32 = 999_999_999;
const HERDR: &str = "#!/bin/sh\n\
    case \"$1 $2\" in\n\
    'pane get') echo '{\"result\":{\"pane\":{\"pane_id\":\"w1:p2\",\"workspace_id\":\"w1\"}}}' ;;\n\
    'workspace list') echo '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w1\"}]}}' ;;\n\
    *) exit 1 ;;\n\
    esac\n";

struct World {
    tmp: tempfile::TempDir,
}

struct Ran {
    code: i32,
    out: String,
    err: String,
}

impl World {
    fn new() -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.proj().join("ai_docs")).unwrap();
        std::fs::write(w.proj().join(".gitignore"), "ai_docs/\n.worktrees/\n").unwrap();
        w.git(&["init", "-q", "-b", "main"]);
        w.git(&["add", ".gitignore"]);
        w.git(&["commit", "-q", "-m", "init"]);
        let herdr = w.path("herdr");
        let written = w.path("herdr.sh");
        std::fs::write(&written, HERDR).unwrap();
        w.install_and_run_once(&written, &herdr);
        w
    }

    fn path(&self, name: &str) -> PathBuf {
        self.tmp.path().canonicalize().unwrap().join(name)
    }

    fn proj(&self) -> PathBuf {
        self.path("proj")
    }

    fn evidence(&self) -> PathBuf {
        self.path("evidence")
    }

    fn command(&self, program: &str) -> Command {
        let mut cmd = Command::new(program);
        cmd.current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.path("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b");
        cmd
    }

    fn install_and_run_once(&self, script: &Path, program: &Path) {
        let mut install = self.command("install");
        let status = install
            .args(["-m", "755"])
            .args([script, program])
            .status()
            .unwrap();
        assert!(status.success(), "install {}", program.display());
        self.command(program.to_str().unwrap())
            .args(["workspace", "list"])
            .output()
            .unwrap();
    }

    fn git(&self, args: &[&str]) {
        let status = self.command("git").args(args).status().unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn run(&self, worker: &str, args: &[&str]) -> Ran {
        let o = self
            .command(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .env("XDG_DATA_HOME", self.path("data"))
            .env("HORCH_LEDGER_DB", self.path("ledger.sqlite3"))
            .env("HORCH_STATE_DIR", self.path("state"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_WORKSPACE_ID", "w1")
            .env("HORCH_HERDR_BIN", self.path("herdr"))
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_WORKER_ID", worker)
            .output()
            .unwrap();
        Ran {
            code: o.status.code().unwrap(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn ok(&self, worker: &str, args: &[&str]) -> String {
        let ran = self.run(worker, args);
        assert_eq!(ran.code, 0, "{args:?}: {}{}", ran.out, ran.err);
        ran.out
    }

    fn hire(&self) -> String {
        let new = ["ledger", "worker", "new", "--persona", "rust-developer"];
        let id = self.ok("", &new).trim().to_string();
        self.ok(&id, &["ledger", "claim"]);
        id
    }

    fn solo_brief(&self, check: &str) -> String {
        std::fs::write(self.proj().join("ai_docs/brief.md"), "# Write the spec\n").unwrap();
        self.ok(
            "",
            &[
                "ledger",
                "task",
                "Write the spec",
                "--persona",
                "rust-developer",
                "--file",
                "ai_docs/brief.md",
                "--check",
                check,
            ],
        );
        self.hire()
    }

    fn planned_task(&self, ticket: &str) -> String {
        std::fs::write(self.proj().join("ai_docs/t.md"), ticket).unwrap();
        self.ok("", &["ledger", "run", "new", "r1"]);
        let add = [
            "ledger",
            "add",
            "--file",
            "ai_docs/t.md",
            "--primary",
            "rust-developer",
        ];
        self.ok("", &add);
        self.hire()
    }

    fn store(&self) -> Store {
        Store::open(&self.path("ledger.sqlite3")).unwrap()
    }

    fn row(&self, sql: &str, columns: usize) -> Vec<Option<String>> {
        self.store()
            .conn()
            .query_row(sql, [], |r| {
                (0..columns)
                    .map(|i| r.get::<_, Option<String>>(i))
                    .collect()
            })
            .unwrap_or_else(|e| panic!("{sql}: {e}"))
    }

    fn text(&self, sql: &str) -> String {
        self.row(sql, 1).remove(0).unwrap_or_default()
    }

    fn live_handoff(&self, role: &str, text: &str) -> PathBuf {
        let file = self.path(&format!("state/handoffs/w1/{role}-whats-next.md"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        file
    }
}

fn sha256(text: &str) -> String {
    Sha256::digest(text)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn assert_archived(w: &World, copy: &Path, original: &Path, text: &str) {
    assert_eq!(std::fs::read_to_string(copy).unwrap(), text);
    let row = w.row(
        &format!(
            "SELECT kind, original_path, sha256 FROM run_files WHERE evidence_path = '{}'",
            copy.display()
        ),
        3,
    );
    let want = [
        "handoff".to_string(),
        original.display().to_string(),
        sha256(text),
    ];
    assert_eq!(row, want.map(Some));
}

#[test]
fn a_ledger_handoff_is_archived_by_worker_and_survives_its_source_and_a_reused_role() {
    let w = World::new();
    let mut copies = Vec::new();
    let mut worker = w.planned_task("# A\n\n**Check:** `true`\n");
    let task = w.text("SELECT task_id FROM tasks");
    for text in ["# first\n", "# second\n"] {
        let live = w.live_handoff("rust-developer-1", text);
        w.ok(&worker, &["ledger", "handoff", live.to_str().unwrap()]);
        std::fs::remove_file(&live).unwrap();
        let copy = w
            .evidence()
            .join(&task)
            .join(format!("{worker}-handoff.md"));
        assert_archived(&w, &copy, &live, text);
        let recorded = w.text(&format!(
            "SELECT handoff_path FROM workers WHERE worker_id = '{worker}'"
        ));
        assert_eq!(Path::new(&recorded), copy);
        let requeued = w.text(&format!(
            "SELECT text FROM events WHERE kind = 'requeued' AND worker_id = '{worker}'"
        ));
        assert!(requeued.contains(&recorded), "{requeued}");
        copies.push((copy, text));
        worker = w.hire();
    }
    for (copy, text) in copies {
        assert_eq!(std::fs::read_to_string(copy).unwrap(), text);
    }
}

#[test]
fn a_respawned_orchestrator_leaves_its_handoff_in_the_run_evidence() {
    let w = World::new();
    w.ok("", &["ledger", "run", "new", "r1"]);
    let run = w.text("SELECT run_id FROM runs");
    let old = w.ok(
        "",
        &["ledger", "worker", "new", "--persona", "orchestrator"],
    );
    let old = old.trim();
    let store = w.store();
    store
        .conn()
        .execute(
            "UPDATE workers SET kind = 'orchestrator', role = 'orchestrator', status = 'working',
                workspace_id = 'w1', agent_pid = ?2, agent_started = 1, started_at = spawned_at
             WHERE worker_id = ?1",
            rusqlite::params![old, DEAD_PID],
        )
        .unwrap();
    store
        .conn()
        .execute("UPDATE runs SET orchestrator_worker_id = ?1", [old])
        .unwrap();
    let live = w.live_handoff("orchestrator", "# plan\n");

    w.ok("", &["ledger", "watch", "--once"]);

    let copy = w
        .evidence()
        .join(format!("run-{run}"))
        .join(format!("{old}-handoff.md"));
    assert_archived(&w, &copy, &live, "# plan\n");
}

#[test]
fn a_compact_ready_line_archives_the_handoff_and_records_the_compaction() {
    let w = World::new();
    let worker = w.planned_task("# A\n\n**Check:** `true`\n");
    let task = w.text("SELECT task_id FROM tasks");
    let live = w.live_handoff("rust-developer-1", "# ready\n");
    let line = format!("NOTE: COMPACT-READY {}", live.display());
    w.run(&worker, &["tell", "sonnet-1", &line]);
    let rows = w.text("SELECT count(*) || '' FROM compactions");
    assert_eq!(rows, "0", "only the orchestrator acts on the line");
    w.run(&worker, &["tell", "orchestrator", &line]);

    let copy = w
        .evidence()
        .join(&task)
        .join(format!("{worker}-compact-1-handoff.md"));
    assert_archived(&w, &copy, &live, "# ready\n");
    let row = w.row(
        "SELECT worker_id, task_id, outcome, handoff_evidence_path, requested_at, completed_at
           FROM compactions WHERE ready_at IS NOT NULL",
        6,
    );
    let copy = copy.display().to_string();
    let want = [Some(worker), Some(task), Some("ready".into()), Some(copy)];
    assert_eq!(row[..4], want);
    assert_eq!(row[4..], [None, None]);
}

#[test]
fn a_solo_brief_with_check_none_ends_done_without_a_worktree_and_records_its_outputs() {
    let w = World::new();
    let worker = w.solo_brief("none");
    let task = w.text("SELECT task_id FROM tasks");
    for name in ["spec.md", "notes.md"] {
        std::fs::write(w.proj().join("ai_docs").join(name), name).unwrap();
    }
    w.ok(&worker, &["ledger", "finish", "--wait"]);
    let open = w.text("SELECT count(*) || '' FROM task_steps WHERE status <> 'not_applicable'");
    assert_eq!(open, "0", "every step is not applicable");

    let ran = w.run(
        &worker,
        &[
            "ledger",
            "done",
            "The spec is written.",
            "--output",
            "ai_docs/spec.md",
            "--output",
            "ai_docs/notes.md",
        ],
    );
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert!(!ran.err.contains("600"), "a short summary: {}", ran.err);
    assert_eq!(
        w.row("SELECT status, held_reason FROM tasks", 2),
        [Some("done".to_string()), None]
    );
    for name in ["spec.md", "notes.md"] {
        let original = w.proj().join("ai_docs").join(name);
        let row = w.row(
            &format!(
                "SELECT kind, task_id, sha256, evidence_path FROM run_files
                  WHERE original_path = '{}'",
                original.display()
            ),
            4,
        );
        let copy = w
            .evidence()
            .join(&task)
            .join("artifacts/ai_docs")
            .join(name);
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), name);
        let want = [
            "report".to_string(),
            task.clone(),
            sha256(name),
            copy.display().to_string(),
        ];
        assert_eq!(row, want.map(Some));
    }
}

#[test]
fn a_missing_output_refuses_done_and_leaves_the_task_open() {
    let w = World::new();
    let worker = w.solo_brief("none");
    w.ok(&worker, &["ledger", "finish", "--wait"]);
    let done = ["ledger", "done", "Done.", "--output", "ai_docs/nope.md"];
    let ran = w.run(&worker, &done);
    assert_ne!(ran.code, 0);
    assert!(ran.err.contains("ai_docs/nope.md"), "{}", ran.err);
    assert_eq!(w.text("SELECT status FROM tasks"), "landing");
}

#[test]
fn a_planned_check_none_task_and_a_solo_brief_with_a_check_still_need_a_worktree() {
    let planned = World::new();
    let solo = World::new();
    let workers = [
        (&planned, planned.planned_task("# A\n\n**Check:** none\n")),
        (&solo, solo.solo_brief("true")),
    ];
    for (w, worker) in workers {
        let ran = w.run(&worker, &["ledger", "finish", "--wait"]);
        assert_ne!(ran.code, 0, "{}", ran.out);
        assert!(ran.err.contains("has no worktree"), "{}", ran.err);
    }
}

#[test]
fn a_solo_brief_with_uncommitted_work_in_a_worktree_does_not_finish() {
    for file in [".gitignore", "stray.txt"] {
        let w = World::new();
        let worker = w.solo_brief("none");
        w.ok(&worker, &["ledger", "worktree", "new", "spec"]);
        let tree = PathBuf::from(w.text("SELECT path FROM worktrees"));
        std::fs::write(tree.join(file), "changed\n").unwrap();
        let ran = w.run(&worker, &["ledger", "finish", "--wait"]);
        assert_ne!(ran.code, 0, "{file}: {}", ran.out);
        assert!(tree.join(file).is_file(), "{file} is kept");
        assert_ne!(w.run(&worker, &["ledger", "done", "Done."]).code, 0);
    }
}

#[test]
fn a_summary_over_600_characters_warns_and_still_ends_the_task() {
    let w = World::new();
    let worker = w.solo_brief("none");
    w.ok(&worker, &["ledger", "finish", "--wait"]);
    let summary = "a".repeat(601);
    let ran = w.run(&worker, &["ledger", "done", &summary]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran.err.contains("601 characters"), "{}", ran.err);
    assert_eq!(w.text("SELECT status FROM tasks"), "done");
}
