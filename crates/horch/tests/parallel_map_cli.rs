use std::path::PathBuf;
use std::process::Command;

use serde_json::{json, Value};

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

const MAP: &str = "# Map\n\n| # | Title | Blocked by | Wave |\n|---|---|---|---|\n\
    | 01 | [A](a.md) | | 1 |\n| 02 | [B](b.md) | 01 | 2 |\n";

const DRY_RUN_JSON: &[&str] = &["ledger", "add-map", "--dry-run", "--json", "tickets/MAP.md"];

struct Out {
    code: i32,
    out: String,
    err: String,
}

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn with_kinds(a: &str, b: &str) -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        let tickets = w.project().join("tickets");
        std::fs::create_dir_all(&tickets).unwrap();
        std::fs::write(tickets.join("a.md"), ticket("A", a)).unwrap();
        std::fs::write(tickets.join("b.md"), ticket("B", b)).unwrap();
        std::fs::write(tickets.join("MAP.md"), MAP).unwrap();
        w
    }

    fn project(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn run(&self, args: &[&str]) -> Out {
        let root = self.tmp.path();
        let o = Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_PROJECT_DIR", self.project())
            .env("HORCH_NO_WATCHDOG", "1")
            .output()
            .unwrap();
        Out {
            code: o.status.code().unwrap(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn ledger(&self) -> PathBuf {
        PathBuf::from(self.run(&["ledger", "path"]).out.trim())
    }
}

fn ticket(title: &str, kind: &str) -> String {
    format!(
        "# {title}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `rust-developer`\n\
         **Kind:** {kind}\n**Category:** rust\n**Check:** `true`\n**Own:** `src/{title}.rs`\n\n\
         ## Goal\n\nDo {title}.\n"
    )
}

fn report(o: &Out) -> Value {
    serde_json::from_str(&o.out).unwrap_or_else(|e| panic!("{e}: {}{}", o.out, o.err))
}

#[test]
fn dry_run_json_reports_the_shortlist_of_each_ticket_and_exits_0() {
    let w = World::with_kinds("feature", "feature");
    let o = w.run(DRY_RUN_JSON);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    let report = report(&o);
    assert_eq!(report["schema_version"], 1);
    let map_path = PathBuf::from(report["map_path"].as_str().unwrap());
    assert_eq!(
        map_path.canonicalize().unwrap(),
        w.project().join("tickets/MAP.md").canonicalize().unwrap()
    );
    assert_eq!(report["problems"], json!([]));
    let shortlists = report["shortlists"].as_array().unwrap();
    let keys: Vec<&Value> = shortlists.iter().map(|s| &s["key"]).collect();
    assert_eq!(keys, ["01", "02"]);
    assert_eq!(shortlists[0]["category"], "rust");
    assert_eq!(shortlists[0]["persona"], "rust-developer");
    assert_eq!(shortlists[0]["outside"], false);
    assert_eq!(shortlists[0]["generic"], "sonnet");
    assert!(shortlists[0]["picks"].is_array(), "{}", o.out);
}

#[test]
fn dry_run_json_names_each_problem_and_exits_1() {
    let w = World::with_kinds("feature", "chore");
    let o = w.run(DRY_RUN_JSON);
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    assert_eq!(
        report(&o)["problems"],
        json!([{
            "file": "tickets/b.md",
            "line": 5,
            "problem": "Kind 'chore' is not one of: feature, quality, refactor, security, docs, report",
        }])
    );
}

#[test]
fn dry_run_json_creates_no_task_ledger() {
    let w = World::with_kinds("feature", "feature");
    let ledger = w.ledger();
    assert_eq!(w.run(DRY_RUN_JSON).code, 0);
    assert!(!ledger.exists(), "the dry run created {}", ledger.display());
}

#[test]
fn dry_run_json_queues_no_task_in_the_active_run() {
    let w = World::with_kinds("feature", "feature");
    let new = w.run(&["ledger", "run", "new", "r1"]);
    assert_eq!(new.code, 0, "{}", new.err);
    assert_eq!(w.run(DRY_RUN_JSON).code, 0);
    let status = report(&w.run(&["ledger", "status", "--json"]));
    assert_eq!(status["tasks"], json!([]));
}

#[test]
fn dry_run_json_prints_the_same_bytes_for_the_same_map() {
    let w = World::with_kinds("feature", "chore");
    let first = w.run(DRY_RUN_JSON);
    report(&first);
    assert_eq!(first.out, w.run(DRY_RUN_JSON).out);
}

#[test]
fn json_without_dry_run_is_refused_before_the_task_ledger_opens() {
    let w = World::with_kinds("feature", "feature");
    let ledger = w.ledger();
    let o = w.run(&["ledger", "add-map", "--json", "tickets/MAP.md"]);
    assert_ne!(o.code, 0, "{}", o.out);
    assert!(
        o.err.contains("add-map --json needs --dry-run"),
        "{}",
        o.err
    );
    assert!(!ledger.exists(), "it created {}", ledger.display());
}
