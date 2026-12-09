use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const REFUSED: i32 = 3;

struct World {
    tmp: tempfile::TempDir,
}

struct Outcome {
    code: i32,
    stdout: String,
    stderr: String,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let w = World { tmp };
        std::fs::create_dir_all(w.proj().join("src")).unwrap();
        std::fs::write(w.proj().join("src/a.rs"), "fn a() {}\n").unwrap();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["add", "src/a.rs"][..],
            &["commit", "-q", "-m", "init"][..],
        ] {
            w.git(args);
        }
        w
    }

    fn git(&self, args: &[&str]) {
        let st = Command::new("git")
            .args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.tmp.path().join("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .status()
            .unwrap();
        assert!(st.success(), "git {args:?}");
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn memory_db(&self) -> PathBuf {
        self.tmp.path().join("state/memory/memory.sqlite3")
    }

    fn run(&self, args: &[&str]) -> Outcome {
        let root = self.tmp.path();
        let o = Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_LEDGER_DB", root.join("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NOW", "2026-12-07T12:00:00Z")
            .env("HORCH_NO_WATCHDOG", "1")
            .output()
            .unwrap();
        Outcome {
            code: o.status.code().unwrap_or(-1),
            stdout: String::from_utf8(o.stdout).unwrap(),
            stderr: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert_eq!(
            o.code, 0,
            "{args:?}\nstdout: {}\nstderr: {}",
            o.stdout, o.stderr
        );
        o.stdout
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = self.ok(args);
        serde_json::from_str(&out).unwrap_or_else(|e| panic!("{args:?}: {e}: {out}"))
    }

    fn refused(&self, args: &[&str], reason: &str) {
        let o = self.run(args);
        assert_eq!(
            o.code, REFUSED,
            "{args:?}\nstdout: {}\nstderr: {}",
            o.stdout, o.stderr
        );
        assert!(
            o.stderr.contains(reason),
            "{args:?}: wanted '{reason}' in: {}",
            o.stderr
        );
    }

    fn memory_run(&self) {
        self.ok(&["ledger", "run", "new", "r1"]);
        self.ok(&["memory", "session", "on"]);
    }

    fn stats(&self) -> Value {
        self.json(&["memory", "stats", "--json"])
    }

    fn propose(&self, extra: &[&str]) -> i64 {
        let mut args = lesson_args();
        args.extend_from_slice(extra);
        args.push("--json");
        self.json(&args)["memory_id"].as_i64().unwrap()
    }

    fn active_lesson(&self) -> i64 {
        let id = self.propose(&[]);
        self.ok(&[
            "memory",
            "review",
            "--run",
            "r1",
            "--approve",
            &id.to_string(),
        ]);
        id
    }

    fn recall(&self, id: i64) -> i64 {
        let v = self.json(&[
            "memory",
            "recall",
            &id.to_string(),
            "--task",
            "T-4",
            "--json",
        ]);
        v["recall"]["recall_id"].as_i64().unwrap()
    }

    fn listed(&self, status: &str) -> Vec<i64> {
        let v = self.json(&["memory", "list", "--status", status, "--json"]);
        v.as_array()
            .unwrap()
            .iter()
            .map(|m| m["memory_id"].as_i64().unwrap())
            .collect()
    }
}

fn lesson_args() -> Vec<&'static str> {
    vec![
        "memory",
        "propose",
        "--kind",
        "lesson",
        "--context",
        "editing the parser in src",
        "--language",
        "rust",
        "--path-glob",
        "src/**",
        "--cite",
        "file:src/a.rs",
        "--cite",
        "task:T-4",
        "--task",
        "T-4",
        "--lesson-context",
        "the parser module",
        "--action",
        "running cargo check before the tests",
        "--polarity",
        "necessary-to",
        "--goal",
        "catch type errors early",
        "--cause",
        "the test build hides the first type error behind link errors",
    ]
}

fn without(args: &[&'static str], flag: &str) -> Vec<&'static str> {
    let at = args.iter().position(|a| *a == flag).unwrap();
    let mut out = args.to_vec();
    out.drain(at..at + 2);
    out
}

fn replaced(args: &[&'static str], flag: &str, value: &'static str) -> Vec<&'static str> {
    let at = args.iter().position(|a| *a == flag).unwrap();
    let mut out = args.to_vec();
    out[at + 1] = value;
    out
}

#[test]
fn propose_and_recall_refuse_and_write_nothing_when_memory_is_off() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.refused(&lesson_args(), "memory is off");
    w.refused(&["memory", "recall", "1", "--task", "T-4"], "memory is off");
    assert!(
        !w.memory_db().exists(),
        "an off run must not create the store"
    );
    w.ok(&["memory", "session", "on"]);
    w.ok(&["memory", "session", "off"]);
    w.refused(&lesson_args(), "memory is off");
    w.refused(&["memory", "recall", "1", "--task", "T-4"], "memory is off");
    let stats = w.stats();
    assert_eq!(stats["proposed_count"], 0, "{stats}");
    assert_eq!(stats["total_recalled"], 0, "{stats}");
}

#[test]
fn session_on_enables_memory_on_the_active_run() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    let off = w.json(&["memory", "session", "status", "--json"]);
    assert_eq!(off["memory_enabled"], false, "{off}");
    w.ok(&["memory", "session", "on"]);
    let on = w.json(&["memory", "session", "status", "--json"]);
    assert_eq!(on["memory_enabled"], true, "{on}");
    assert_eq!(on["run"], "r1", "{on}");
    assert_eq!(w.stats()["memory_on_runs"], 1);
}

#[test]
fn propose_refuses_incomplete_proposals_with_the_reason() {
    let w = World::new();
    w.memory_run();
    let args = lesson_args();
    w.refused(&without(&args, "--cause"), "lesson cause is empty");
    w.refused(&replaced(&args, "--action", "T-4"), "names only a task ID");
    w.refused(
        &without(&without(&args, "--cite"), "--cite"),
        "at least 1 citation",
    );
    w.refused(
        &without(&args, "--context"),
        "applies_when.context is empty",
    );
    w.refused(&replaced(&args, "--cite", "nonsense"), "kind:ref");
    assert_eq!(w.stats()["proposed_count"], 0);
}

#[test]
fn a_proposal_is_recalled_only_after_approval() {
    let w = World::new();
    w.memory_run();
    let id = w.propose(&[]);
    let o = w.run(&["memory", "recall", &id.to_string(), "--task", "T-4"]);
    assert_ne!(o.code, 0, "a proposal must not be recalled: {}", o.stdout);
    assert!(o.stderr.contains("proposed"), "{}", o.stderr);
    w.ok(&[
        "memory",
        "review",
        "--run",
        "r1",
        "--approve",
        &id.to_string(),
    ]);
    let text = w.ok(&["memory", "recall", &id.to_string(), "--task", "T-4"]);
    assert!(
        text.contains("running cargo check before the tests"),
        "{text}"
    );
    assert!(text.contains("file:src/a.rs"), "{text}");
    assert!(text.contains("editing the parser in src"), "{text}");
    assert_eq!(w.stats()["total_recalled"], 1);
}

#[test]
fn harmful_verdicts_move_a_memory_to_needs_recheck() {
    let w = World::new();
    w.memory_run();
    let id = w.active_lesson();
    let recalls: Vec<i64> = (0..3).map(|_| w.recall(id)).collect();
    let mark = |recall: i64, verdict: &str| {
        w.ok(&[
            "memory",
            "review",
            "--run",
            "r1",
            "--mark",
            &format!("{recall}={verdict}"),
        ])
    };
    mark(recalls[0], "helpful");
    mark(recalls[1], "harmful");
    assert_eq!(
        w.listed("active"),
        vec![id],
        "1 harmful of 2 marks keeps it"
    );
    let moved = mark(recalls[2], "harmful");
    assert!(moved.contains("needs a re-check"), "{moved}");
    assert_eq!(w.listed("needs-recheck"), vec![id]);
    let stats = w.stats();
    assert_eq!(stats["helpful_count"], 1, "{stats}");
    assert_eq!(stats["harmful_count"], 2, "{stats}");
    assert_eq!(stats["needs_recheck_count"], 1, "{stats}");
}

#[test]
fn review_lists_the_batch_and_rejects_a_proposal() {
    let w = World::new();
    w.memory_run();
    let id = w.propose(&[]);
    let batch = w.json(&["memory", "review", "--run", "r1", "--json"]);
    assert_eq!(batch["proposals"][0]["memory_id"], id, "{batch}");
    w.ok(&[
        "memory",
        "review",
        "--run",
        "r1",
        "--reject",
        &format!("{id}=duplicate of an older lesson"),
    ]);
    assert_eq!(w.listed("rejected"), vec![id]);
}

#[test]
fn recheck_flags_an_edited_cited_file_and_reconfirm_restores_it() {
    let w = World::new();
    w.memory_run();
    let id = w.active_lesson();
    std::fs::write(w.proj().join("src/a.rs"), "fn a() { b() }\n").unwrap();
    let out = w.json(&["memory", "recheck", "--json"]);
    assert_eq!(out["moved"][0]["memory_id"], id, "{out}");
    assert_eq!(w.listed("needs-recheck"), vec![id]);
    w.ok(&["memory", "recheck", "--reconfirm", &id.to_string()]);
    assert_eq!(w.listed("active"), vec![id]);
    w.ok(&[
        "memory",
        "retire",
        &id.to_string(),
        "--reason",
        "the parser was rewritten",
    ]);
    assert_eq!(w.listed("retired"), vec![id]);
    assert!(w.listed("active").is_empty());
}

#[test]
fn abstract_needs_two_approved_lessons() {
    let w = World::new();
    w.memory_run();
    let a = w.active_lesson();
    let b = w.active_lesson();
    let base = [
        "memory",
        "abstract",
        "--summary",
        "check types before the tests",
        "--body",
        "A type check finds the first error faster than a test build.",
        "--context",
        "a compiled language project",
    ];
    let mut one = base.to_vec();
    let a_text = a.to_string();
    one.extend_from_slice(&["--from", &a_text]);
    w.refused(&one, "needs 2 approved cited lessons");
    let mut two = base.to_vec();
    let both = format!("{a},{b}");
    two.extend_from_slice(&["--from", &both, "--approve", "--json"]);
    let principle = w.json(&two);
    assert_eq!(principle["kind"], "principle", "{principle}");
    assert_eq!(principle["status"], "active", "{principle}");
}
