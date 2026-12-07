use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const OUTRANK: &str = "The ticket and current instructions always outrank a memory.";
const CONSTRAINTS: &str = "These are constraints, not examples to copy.";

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
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        w.init_repo(&w.proj());
        w
    }

    fn init_repo(&self, dir: &Path) {
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("tickets")).unwrap();
        std::fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["add", "src/a.rs"][..],
            &["commit", "-q", "-m", "init"][..],
        ] {
            self.git(dir, args);
        }
    }

    fn git(&self, dir: &Path, args: &[&str]) {
        let st = Command::new("git")
            .args(args)
            .current_dir(dir)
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

    fn other(&self) -> PathBuf {
        self.tmp.path().join("other")
    }

    fn memory_db(&self) -> PathBuf {
        self.tmp.path().join("state/memory/memory.sqlite3")
    }

    fn run_in(&self, dir: &Path, worker: Option<&str>, args: &[&str]) -> Outcome {
        let root = self.tmp.path();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_horch"));
        cmd.args(args)
            .current_dir(dir)
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_LEDGER_DB", root.join("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", dir)
            .env("HORCH_NOW", "2026-12-07T12:00:00Z")
            .env("HORCH_NO_WATCHDOG", "1");
        if let Some(w) = worker {
            cmd.env("HORCH_WORKER_ID", w);
        }
        let o = cmd.output().unwrap();
        Outcome {
            code: o.status.code().unwrap_or(-1),
            stdout: String::from_utf8(o.stdout).unwrap(),
            stderr: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn ok_in(&self, dir: &Path, worker: Option<&str>, args: &[&str]) -> String {
        let o = self.run_in(dir, worker, args);
        assert_eq!(
            o.code, 0,
            "{args:?}\nstdout: {}\nstderr: {}",
            o.stdout, o.stderr
        );
        o.stdout
    }

    fn ok(&self, args: &[&str]) -> String {
        self.ok_in(&self.proj(), None, args)
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = self.ok(args);
        serde_json::from_str(&out).unwrap_or_else(|e| panic!("{args:?}: {e}: {out}"))
    }

    fn task(&self, dir: &Path, name: &str, kind: &str, persona: &str) {
        let text = format!(
            "# 01: {name}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `{persona}` · **Parallel:** yes\n**Kind:** {kind}\n**Check:** `true`\n**Own:** `src/{name}.rs`\n\n## Goal\n\nChange the parser in {name}.\n"
        );
        let file = format!("tickets/{name}.md");
        std::fs::write(dir.join(&file), text).unwrap();
        self.ok_in(
            dir,
            None,
            &["ledger", "add", "--file", &file, "--primary", persona],
        );
    }

    fn claim_in(&self, dir: &Path, persona: &str) -> String {
        let worker = self.worker(dir, persona);
        self.ok_in(dir, Some(&worker), &["ledger", "claim"])
    }

    fn worker(&self, dir: &Path, persona: &str) -> String {
        self.ok_in(
            dir,
            None,
            &["ledger", "worker", "new", "--persona", persona],
        )
        .trim()
        .to_string()
    }

    fn propose(&self, kind_args: &[&str]) -> i64 {
        let mut args = vec![
            "memory",
            "propose",
            "--context",
            "editing the parser in src",
            "--language",
            "rust",
            "--path-glob",
            "src/**",
            "--cite",
            "file:src/a.rs",
            "--cite",
            "task:T-1",
            "--task",
            "T-1",
            "--json",
        ];
        args.extend_from_slice(kind_args);
        self.json(&args)["memory_id"].as_i64().unwrap()
    }

    fn lesson(&self, goal: &str) -> i64 {
        self.propose(&[
            "--kind",
            "lesson",
            "--action",
            "running cargo check before the tests",
            "--polarity",
            "necessary-to",
            "--goal",
            goal,
            "--cause",
            "the test build hides the first type error behind link errors",
        ])
    }

    fn tried_failed(&self) -> i64 {
        self.propose(&[
            "--kind",
            "tried-failed",
            "--approach",
            "a regex parser for the ticket fields",
            "--cause",
            "nested code spans break the regex",
        ])
    }

    fn not_tried(&self) -> i64 {
        self.propose(&[
            "--kind",
            "not-tried",
            "--option",
            "a parser combinator crate",
            "--reason",
            "the project allows no new dependency",
        ])
    }

    fn approve(&self, ids: &[i64]) {
        let mut args = vec![
            "memory".to_string(),
            "review".into(),
            "--run".into(),
            "r1".into(),
        ];
        for id in ids {
            args.push("--approve".into());
            args.push(id.to_string());
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.ok(&args);
    }

    fn settle_and_gate(&self) {
        self.ok(&["ledger", "cancel", "T-1", "the test is over"]);
        self.ok(&["ledger", "run", "gate", "--check", "true"]);
    }
}

fn index_lines(claim: &str) -> Vec<&str> {
    claim.lines().filter(|l| l.starts_with("- #")).collect()
}

fn line_of(claim: &str, id: i64) -> Option<&str> {
    let tag = format!("- #{id} ");
    claim.lines().find(|l| l.starts_with(&tag))
}

fn memory_run_with_task(w: &World) {
    w.ok(&["ledger", "run", "new", "r1", "--memory"]);
    w.task(&w.proj(), "parser", "feature", "dev");
}

#[test]
fn off_means_off_claim_prints_no_memory_and_creates_no_store() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.task(&w.proj(), "parser", "feature", "dev");
    let worker = w.worker(&w.proj(), "dev");
    let claim = w.ok_in(&w.proj(), Some(&worker), &["ledger", "claim"]);
    assert!(!claim.to_lowercase().contains("memory"), "{claim}");
    let json = w.ok_in(&w.proj(), Some(&worker), &["ledger", "claim", "--json"]);
    let json: Value = serde_json::from_str(&json).unwrap();
    assert!(json.get("memory_index").is_none(), "{json}");
    assert!(!w.memory_db().exists(), "an off run created the store");
}

#[test]
fn off_means_off_memory_writes_refuse_and_run_close_is_unchanged() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.task(&w.proj(), "parser", "feature", "dev");
    w.claim_in(&w.proj(), "dev");
    for args in [
        &["memory", "propose", "--kind", "not-tried", "--task", "T-1"][..],
        &["memory", "recall", "1", "--task", "T-1"][..],
    ] {
        let o = w.run_in(&w.proj(), None, args);
        assert_ne!(o.code, 0, "{args:?}: {}", o.stdout);
        assert!(o.stderr.contains("memory is off"), "{}", o.stderr);
    }
    w.settle_and_gate();
    let close = w.ok(&["ledger", "run", "close"]);
    assert!(close.contains("Run r1 closed as"), "{close}");
    assert!(!close.to_lowercase().contains("memory"), "{close}");
    assert!(!w.memory_db().exists(), "an off run created the store");
}

#[test]
fn claim_index_shows_5_of_20_matches_with_the_hierarchy_line_and_a_footer() {
    let w = World::new();
    memory_run_with_task(&w);
    let ids: Vec<i64> = (0..20)
        .map(|i| w.lesson(&format!("catch type error {i} early")))
        .collect();
    w.approve(&ids);
    let worker = w.worker(&w.proj(), "dev");
    let claim = w.ok_in(&w.proj(), Some(&worker), &["ledger", "claim"]);
    assert_eq!(index_lines(&claim).len(), 5, "{claim}");
    assert!(claim.contains(OUTRANK), "{claim}");
    assert!(
        claim.contains("15 more matching memories are not shown"),
        "{claim}"
    );
    let json = w.ok_in(&w.proj(), Some(&worker), &["ledger", "claim", "--json"]);
    let json: Value = serde_json::from_str(&json).unwrap();
    let index = &json["memory_index"];
    assert_eq!(index["total_matches"], 20, "{index}");
    assert_eq!(index["entries"].as_array().unwrap().len(), 5, "{index}");
    assert_eq!(index["creative"], false, "{index}");
}

fn walled_world() -> (World, i64, i64) {
    let w = World::new();
    memory_run_with_task(&w);
    let first = w.lesson("catch type errors early");
    let second = w.lesson("catch borrow errors early");
    w.approve(&[first, second]);
    let principle = w.json(&[
        "memory",
        "abstract",
        "--from",
        &format!("{first},{second}"),
        "--summary",
        "Check the build before the tests",
        "--body",
        "A fast type check finds the first error before slow test builds.",
        "--context",
        "editing the parser in src",
        "--approve",
        "--json",
    ])["memory_id"]
        .as_i64()
        .unwrap();
    (w, first, principle)
}

#[test]
fn a_lesson_stays_in_its_project_and_its_linked_worktree_while_a_principle_crosses() {
    let (w, lesson, principle) = walled_world();
    let linked = w.tmp.path().join("linked");
    w.git(
        &w.proj(),
        &["worktree", "add", "-q", linked.to_str().unwrap()],
    );
    let here = w.claim_in(&linked, "dev");
    assert!(line_of(&here, lesson).is_some(), "{here}");
    assert!(line_of(&here, principle).is_some(), "{here}");

    w.init_repo(&w.other());
    w.ok_in(
        &w.other(),
        None,
        &["ledger", "run", "new", "r2", "--memory"],
    );
    w.task(&w.other(), "parser", "feature", "dev");
    let there = w.claim_in(&w.other(), "dev");
    assert!(line_of(&there, lesson).is_none(), "{there}");
    assert!(line_of(&there, principle).is_some(), "{there}");
}

fn assert_creative_claim(claim: &str, lesson: i64, failed: i64, untried: i64) {
    assert!(claim.contains(CONSTRAINTS), "{claim}");
    assert!(line_of(claim, lesson).is_none(), "{claim}");
    assert!(line_of(claim, failed).is_some(), "{claim}");
    assert!(line_of(claim, untried).is_some(), "{claim}");
    assert!(
        index_lines(claim).iter().all(|l| !l.contains(" lesson [")),
        "{claim}"
    );
}

#[test]
fn creative_tasks_and_creative_personas_get_no_lessons() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1", "--memory"]);
    w.task(&w.proj(), "naming", "creative", "dev");
    w.task(&w.proj(), "design", "feature", "opus-creative");
    let ids = [
        w.lesson("catch type errors early"),
        w.tried_failed(),
        w.not_tried(),
    ];
    w.approve(&ids);
    let by_kind = w.claim_in(&w.proj(), "dev");
    assert_creative_claim(&by_kind, ids[0], ids[1], ids[2]);
    let by_persona = w.claim_in(&w.proj(), "opus-creative");
    assert_creative_claim(&by_persona, ids[0], ids[1], ids[2]);
}

fn blocked_world() -> World {
    let w = World::new();
    memory_run_with_task(&w);
    let lesson = w.lesson("catch type errors early");
    w.approve(&[lesson]);
    let claim = w.claim_in(&w.proj(), "dev");
    assert!(line_of(&claim, lesson).is_some(), "{claim}");
    w.ok(&["memory", "recall", &lesson.to_string(), "--task", "T-1"]);
    w.lesson("catch borrow errors early");
    w.settle_and_gate();
    w
}

fn assert_close_blocked(w: &World) {
    let o = w.run_in(&w.proj(), None, &["ledger", "run", "close"]);
    assert_ne!(o.code, 0, "{}", o.stdout);
    assert!(o.stdout.contains("1 proposals"), "{}", o.stdout);
    assert!(o.stdout.contains("1 unmarked recalls"), "{}", o.stdout);
    assert!(
        o.stderr.contains("horch memory review --run r1"),
        "{}",
        o.stderr
    );
    let runs = w.ok(&["ledger", "run", "list"]);
    assert!(runs.starts_with("r1 active"), "{runs}");
}

#[test]
fn defer_memory_review_closes_a_run_with_pending_memory() {
    let w = blocked_world();
    assert_close_blocked(&w);
    let close = w.ok(&["ledger", "run", "close", "--defer-memory-review"]);
    assert!(close.contains("Run r1 closed as"), "{close}");
}

fn review_everything(w: &World) {
    let batch = w.json(&["memory", "review", "--run", "r1", "--json"]);
    let recall = batch["unmarked_recalls"][0]["recall_id"].as_i64().unwrap();
    let proposal = batch["proposals"][0]["memory_id"].as_i64().unwrap();
    let seeds = w.json(&["memory", "list", "--status", "seed-pending", "--json"]);
    let seed = seeds[0]["memory_id"].as_i64().unwrap();
    w.ok(&[
        "memory",
        "review",
        "--run",
        "r1",
        "--seed",
        "--mark",
        &format!("{recall}=helpful"),
        "--approve",
        &proposal.to_string(),
        "--approve",
        &seed.to_string(),
    ]);
}

#[test]
fn run_close_waits_for_the_memory_review_then_closes() {
    let w = blocked_world();
    assert_close_blocked(&w);
    review_everything(&w);
    let close = w.ok(&["ledger", "run", "close"]);
    assert!(close.contains("Run r1 closed as"), "{close}");
    let stats = w.json(&["memory", "stats", "--json"]);
    assert_eq!(stats["memory_on_runs"], 1, "{stats}");
    assert_eq!(stats["total_recalled"], 1, "{stats}");
    assert_eq!(stats["helpful_count"], 1, "{stats}");
    assert_eq!(stats["proposed_count"], 0, "{stats}");
}
