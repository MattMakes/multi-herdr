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

const DRY_RUN: &[&str] = &["ledger", "add-map", "--dry-run", "tickets/MAP.md"];
const ADD_MAP: &[&str] = &["ledger", "add-map", "tickets/MAP.md"];
const MONOLITH: &str = "src/monolith.rs";

struct Row {
    key: &'static str,
    blocked_by: &'static str,
    wave: &'static str,
    fields: String,
}

fn row(key: &'static str, blocked_by: &'static str, wave: &'static str, fields: &str) -> Row {
    Row {
        key,
        blocked_by,
        wave,
        fields: fields.into(),
    }
}

impl World {
    fn outside_git() -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.project().join("src")).unwrap();
        w
    }

    fn in_git() -> World {
        let w = World::outside_git();
        w.git(&["init", "-q", "-b", "main"]);
        w.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        w
    }

    fn git(&self, args: &[&str]) -> String {
        let o = Command::new("git")
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.tmp.path().join("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}: {o:?}");
        String::from_utf8(o.stdout).unwrap().trim().to_string()
    }

    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert_eq!(o.code, 0, "{args:?}: {}{}", o.out, o.err);
        o.out
    }

    fn write_map(&self, folder: &str, rows: &[Row], judgements: &str) {
        let folder = self.project().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut map = "# Map\n\n| # | Title | Blocked by | Wave |\n|---|---|---|---|\n".to_string();
        for r in rows {
            let key = r.key;
            map += &format!(
                "| {key} | [Task {key}]({key}.md) | {} | {} |\n",
                r.blocked_by, r.wave
            );
            std::fs::write(folder.join(format!("{key}.md")), row_ticket(r)).unwrap();
        }
        std::fs::write(folder.join("MAP.md"), format!("{map}\n{judgements}")).unwrap();
    }

    fn queued_tasks(&self) -> Vec<Value> {
        let status = report(&self.run(&["ledger", "status", "--json"]));
        status["tasks"].as_array().unwrap().clone()
    }

    fn placement(&self, task: &str) -> Value {
        let show: Value =
            serde_json::from_str(&self.ok(&["ledger", "show", task, "--json"])).unwrap();
        json!([
            show["task"]["worktree_mode"],
            show["task"]["worktree_group"]
        ])
    }
}

fn row_ticket(r: &Row) -> String {
    format!(
        "# {key}: Task {key}\n\n<!-- horch-ticket: 1 -->\n\
         **Persona:** primary `rust-developer` · **Parallel:** yes\n**Kind:** refactor\n\
         **Category:** rust\n**Check:** `cargo test -p app task`\n{fields}\n\n\
         ## Goal\n\nDo {key}.\n",
        key = r.key,
        fields = r.fields
    )
}

const OWN_LINE: usize = 8;

fn chain_on_the_monolith() -> Vec<Row> {
    let own = format!("**Own:** `{MONOLITH}`");
    vec![
        row("01", "", "1", &own),
        row("02", "01", "2", &own),
        row("03", "02", "3", &own),
        row("04", "03", "4", &own),
    ]
}

fn assert_last_line(out: &str, start: &str, end: &str) {
    let last = out.lines().last().unwrap_or_default();
    assert!(last.starts_with(start) && last.ends_with(end), "{out}");
}

fn assert_has(out: &str, expected: &[&str]) {
    for text in expected {
        assert!(out.contains(text), "no {text:?} in:\n{out}");
    }
}

fn line_index(out: &str, start: &str) -> usize {
    out.lines()
        .position(|line| line.starts_with(start))
        .unwrap_or_else(|| panic!("no line starts with {start:?}:\n{out}"))
}

const UNJUDGED_MONOLITH: &str = "- src/monolith.rs | judgement: no written judgement yet";

#[test]
fn a_dry_run_reports_an_unjudged_god_file_between_the_shortlists_and_the_summary_and_exits_0() {
    let w = World::in_git();
    w.write_map("tickets", &chain_on_the_monolith(), "");
    let out = w.ok(DRY_RUN);
    assert!(line_index(&out, "04 [rust]") < line_index(&out, "Parallelism report:"));
    assert_has(
        &out,
        &[
            "Parallel ratio: 1.00x (1.00x without false waits) | 4 tasks across 4 rounds (4 waves)",
            "Worktrees: 4 worktrees for 4 tasks (1.00 workers/worktree; 0 saved vs 1-per-task)",
            UNJUDGED_MONOLITH,
            "source map: 4 tasks (01, 02, 03, 04), longest shared chain 4 (4 forced solely by this file)",
            "source ledger: no past runs",
            "source git (last 0 runs): 0 task branches",
            "suggested break-down shape: Kind: refactor | Breaks down: `src/monolith.rs`",
        ],
    );
    assert_last_line(
        &out,
        "4 tickets in ",
        "follow the ticket format. Nothing was queued.",
    );
    assert!(!w.ledger().exists());
    assert_eq!(out, w.ok(DRY_RUN));
}

#[test]
fn add_map_queues_a_map_with_an_unjudged_god_file_and_shows_it() {
    let w = World::in_git();
    w.write_map("tickets", &chain_on_the_monolith(), "");
    w.ok(&["ledger", "run", "new", "r1"]);
    let out = w.ok(ADD_MAP);
    assert!(line_index(&out, "T-4 queued for") < line_index(&out, "God-file evidence"));
    assert_has(&out, &[UNJUDGED_MONOLITH, "Worktree groups (more workers"]);
    assert_last_line(&out, "4 tasks queued from ", "MAP.md.");
    assert_eq!(w.queued_tasks().len(), 4);
}

fn broken_down_monolith() -> World {
    let w = World::in_git();
    let part = |key, name| {
        row(
            key,
            "01",
            "2",
            &format!("**Own:** `src/monolith/{name}.rs`"),
        )
    };
    let break_down = format!("**Own:** `{MONOLITH}`\n**Breaks down:** `{MONOLITH}`");
    w.write_map(
        "tickets",
        &[
            row("01", "", "1", &break_down),
            part("02", "a"),
            part("03", "b"),
            part("04", "c"),
            part("05", "d"),
        ],
        "## God files\n\n- `src/monolith.rs`: break down (in 01) - 4 tasks need 4 parts of it.\n\n\
         ## Worktree groups\n\n\
         - group monolith-split: 02, 03, 04, 05 - They finish 1 split together.\n",
    );
    w
}

const JUDGED_MONOLITH: &str =
    "- src/monolith.rs | judgement: break down (in 01) - 4 tasks need 4 parts of it.";
const JUDGED_GROUP: &str = "- group monolith-split (Wave 2, 4 tasks -> 1 worktree, saves 3): \
    02, 03, 04, 05 | blockers: 01 | Own overlaps: 0 | judgement: They finish 1 split together.";

#[test]
fn a_dry_run_shows_written_judgements_beside_the_evidence_of_a_broken_down_file() {
    assert_has(
        &broken_down_monolith().ok(DRY_RUN),
        &[
            "Parallel ratio: 2.50x",
            "Worktrees: 2 worktrees for 5 tasks (2.50 workers/worktree; 3 saved vs 1-per-task)",
            JUDGED_MONOLITH,
            JUDGED_GROUP,
        ],
    );
}

#[test]
fn add_map_queues_the_break_down_alone_and_its_parts_in_1_shared_worktree() {
    let w = broken_down_monolith();
    w.ok(&["ledger", "run", "new", "r1"]);
    assert_has(&w.ok(ADD_MAP), &[JUDGED_MONOLITH, JUDGED_GROUP]);
    assert_eq!(w.placement("T-1"), json!(["worktree", null]));
    for part in ["T-2", "T-3", "T-4", "T-5"] {
        assert_eq!(w.placement(part), json!(["group", "monolith-split"]));
    }
}

#[test]
fn dry_run_json_carries_the_report_of_the_map() {
    let w = broken_down_monolith();
    let o = w.run(DRY_RUN_JSON);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    let report = &report(&o)["report"];
    assert_eq!(report["effective_parallel_ratio"], 2.5);
    assert_eq!(report["worktree_summary"]["worktrees_total"], 2);
    assert_eq!(report["worktree_groups"][0]["name"], "monolith-split");
    assert_eq!(report["god_file_evidence"][0]["path"], MONOLITH);
    assert_eq!(report["god_file_watch"], json!([]));
    assert_eq!(report["git_source_status"]["status"], "available");
    assert_eq!(o.out, w.run(DRY_RUN_JSON).out);
}

#[test]
fn an_explicit_group_with_overlapping_own_is_refused_and_the_dry_run_still_reports() {
    let w = World::in_git();
    let shared = "**Own:** `src/shared.rs`\n**Worktree:** bad-grp";
    w.write_map(
        "tickets",
        &[row("01", "", "1", shared), row("02", "", "1", shared)],
        "",
    );
    let o = w.run(DRY_RUN);
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    let refusal = o.out.lines().next().unwrap_or_default();
    assert_has(refusal, &["bad-grp", "01", "02", "src/shared.rs"]);
    assert_has(&o.out, &["Parallelism report:", "Unblocked Own overlaps:"]);
    assert_last_line(&o.out, "1 problems in ", "Nothing was queued.");

    w.ok(&["ledger", "run", "new", "r1"]);
    let o = w.run(ADD_MAP);
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    assert_has(&o.err, &[refusal]);
    assert_eq!(w.queued_tasks(), Vec::<Value>::new());
}

const HOT: &str = "src/hot.rs";
const WATCHED: &str = "src/watched.rs";
const PAST_TASKS_PER_RUN: usize = 5;
const LINES_PER_LANDING: usize = 25;

impl World {
    fn with_2_past_runs_on_the_same_files() -> World {
        let w = World::in_git();
        let own = format!("**Own:** `{HOT}`, `{WATCHED}`");
        w.write_map(
            "past",
            &[
                row("01", "", "1", &own),
                row("02", "01", "2", &own),
                row("03", "02", "3", &own),
                row("04", "03", "4", &own),
                row("05", "04", "5", &own),
            ],
            "",
        );
        for run in ["past-1", "past-2"] {
            w.ok(&["ledger", "run", "new", run]);
            w.ok(&["ledger", "add-map", "past/MAP.md", "--run", run]);
        }
        w.land_every_task();
        w.write_map(
            "tickets",
            &[
                row("01", "", "1", &format!("**Own:** `{HOT}`")),
                row("02", "01", "2", &format!("**Own:** `{HOT}`")),
                row("03", "", "1", &format!("**Own:** `{WATCHED}`")),
            ],
            "",
        );
        w
    }

    fn land_every_task(&self) {
        let db = rusqlite::Connection::open(self.ledger()).unwrap();
        let tasks: Vec<String> = db
            .prepare("SELECT task_id FROM tasks ORDER BY rowid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(tasks.len(), 2 * PAST_TASKS_PER_RUN);
        for (landing, task) in tasks.iter().enumerate() {
            let base = self.git(&["rev-parse", "HEAD"]);
            let lines = "fn grown() {}\n".repeat((landing + 1) * LINES_PER_LANDING);
            for file in [HOT, WATCHED] {
                std::fs::write(self.project().join(file), &lines).unwrap();
            }
            self.git(&["add", HOT, WATCHED]);
            self.git(&["commit", "-q", "-m", task]);
            let landed = self.git(&["rev-parse", "HEAD"]);
            let landed_at = format!("2026-12-01T00:00:{landing:02}Z");
            db.execute(
                "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base,
                     base_commit, status, landed_commit, created_at, landed_at)
                 VALUES (?1, ?1, '/r', ?1, 'b', 'main', ?2, 'cleaned', ?3, ?4, ?4)",
                [task, &base, &landed, &landed_at],
            )
            .unwrap();
        }
    }

    fn only_git_cache_file(&self) -> PathBuf {
        let folder = self.tmp.path().join("state/cache/god-file-git");
        let files: Vec<PathBuf> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        let [file] = files.try_into().unwrap();
        file
    }
}

#[test]
fn past_runs_make_a_file_of_2_tasks_evidence_and_a_file_of_1_task_a_watch_line() {
    let out = World::with_2_past_runs_on_the_same_files().ok(DRY_RUN);
    assert_has(
        &out,
        &[
            "- src/hot.rs | judgement: no written judgement yet",
            "source map: 2 tasks (01, 02)",
            "source ledger (last 2 runs): 10 tasks across 2 runs, 8 waits, 0 landing conflicts",
            "source git (last 2 runs): 10 task branches across 2 runs, +250 net lines (250 lines now)",
            "God-file watch (1 task in map): src/watched.rs (03)",
        ],
    );
}

#[test]
fn a_second_dry_run_reads_the_git_history_of_past_runs_from_the_cache() {
    let w = World::with_2_past_runs_on_the_same_files();
    let first = w.ok(DRY_RUN);
    let cache = w.only_git_cache_file();
    let stored = std::fs::read_to_string(&cache).unwrap();
    assert_eq!(w.ok(DRY_RUN), first);

    let marked = stored.replace("\"lines_added\":25", "\"lines_added\":30");
    assert_ne!(marked, stored);
    std::fs::write(&cache, marked).unwrap();
    assert_has(&w.ok(DRY_RUN), &["+300 net lines"]);
}

#[test]
fn a_dry_run_outside_git_says_that_the_git_source_is_unavailable() {
    let w = World::outside_git();
    w.write_map("tickets", &chain_on_the_monolith(), "");
    assert_has(
        &w.ok(DRY_RUN),
        &["source git: unavailable (not a git repository)"],
    );
}

const REFUSED_OWN: [(&str, &str); 6] = [
    (
        "`ai_docs/notes.md`",
        "Own names 'ai_docs/notes.md' in ai_docs/, which is outside git",
    ),
    ("`src/`", "Own names the folder 'src/' with no reason"),
    ("`src`", "Own names the folder 'src' without a trailing /"),
    (
        "`crates/` (all)",
        "Own names 'crates/', which is a folder that holds whole crates",
    ),
    (
        "`crates/horch-core/` (all)",
        "Own names 'crates/horch-core/', which is a whole crate",
    ),
    (
        "`crates/horch-core/src/` (all)",
        "Own names 'crates/horch-core/src/', which is the whole source of a crate",
    ),
];

#[test]
fn add_map_refuses_each_own_entry_that_is_too_wide_and_queues_nothing() {
    let w = World::in_git();
    let keys = ["01", "02", "03", "04", "05", "06"];
    let rows: Vec<Row> = keys
        .into_iter()
        .zip(REFUSED_OWN)
        .map(|(key, (own, _))| row(key, "", "1", &format!("**Own:** {own}")))
        .collect();
    w.write_map("tickets", &rows, "");
    let refusals: Vec<String> = keys
        .into_iter()
        .zip(REFUSED_OWN)
        .map(|(key, (_, problem))| format!("tickets/{key}.md:{OWN_LINE}: {problem}"))
        .collect();
    let refusals: Vec<&str> = refusals.iter().map(String::as_str).collect();

    let dry = w.run(DRY_RUN);
    assert_eq!(dry.code, 1, "{}{}", dry.out, dry.err);
    assert_has(&dry.out, &refusals);
    assert_has(&dry.out, &["Parallelism report:"]);
    w.ok(&["ledger", "run", "new", "r1"]);
    let add = w.run(ADD_MAP);
    assert_eq!(add.code, 1, "{}{}", add.out, add.err);
    assert_has(&add.err, &refusals);
    assert_eq!(w.queued_tasks(), Vec::<Value>::new());
}

#[test]
fn refresh_refuses_each_own_entry_that_is_too_wide_and_keeps_the_queued_ticket() {
    let w = World::in_git();
    w.write_map("tickets", &[row("01", "", "1", "**Own:** `src/a.rs`")], "");
    w.ok(&["ledger", "run", "new", "r1"]);
    w.ok(ADD_MAP);
    let queued = w.queued_tasks();
    for (own, problem) in REFUSED_OWN {
        let wide = row("01", "", "1", &format!("**Own:** {own}"));
        std::fs::write(w.project().join("tickets/01.md"), row_ticket(&wide)).unwrap();
        let o = w.run(&["ledger", "refresh", "T-1"]);
        assert_eq!(o.code, 1, "{own}: {}{}", o.out, o.err);
        assert_has(&o.err, &[&format!("tickets/01.md:{OWN_LINE}: {problem}")]);
    }
    assert_eq!(w.queued_tasks(), queued);
}

#[test]
fn a_bundled_workflow_plan_with_a_folder_scope_passes_the_dry_run() {
    let w = World::in_git();
    w.ok(&[
        "workflow",
        "plan",
        "wf-trust-the-tests",
        "--answer",
        "test_command=known",
        "--answer",
        "modules=known",
        "--answer",
        "mutation_tool=known",
        "--answer",
        "escaped_defects=known",
        "--answer",
        "flaky_tests=known",
        "--answer",
        "floor=known",
        "--check",
        "cargo test",
        "--scope",
        "lib/",
        "--request",
        "Trust the tests of lib/.",
        "--out",
        "plan",
    ]);
    let out = w.ok(&["ledger", "add-map", "--dry-run", "plan/MAP.md"]);
    assert_has(&out, &["Parallelism report:"]);
}

const REPORT_WORKFLOW: &str = r#"version: 1
id: wf-report
title: Research a topic
category: general
intent: Research a topic and write a summary of it.
triggers:
  - research a topic
  - find the facts
toolchain: []
web: false
questions: []
checks:
  cited: grep -q source ai_docs/research/notes.md
phases:
  - id: "01"
    title: Collect the notes
    category: general
    teammate: { primary: researcher, fallback: opus }
    skills: [research-codebase]
    inputs: []
    artifact: [ai_docs/research/notes.md, ai_docs/research/sources/]
    edits: artifact
    checks: [cited]
    goal: Collect the notes.
    rule: Name a source for each fact.
    done_when: Each fact has a source.
  - id: "02"
    title: Write the summary
    category: general
    teammate: { primary: opus, fallback: sonnet }
    skills: [check]
    after: ["01"]
    inputs: [ai_docs/research/notes.md, ai_docs/research/sources/]
    artifact: [docs/summary.md, ai_docs/research/log.md]
    edits: artifact
    checks: [verdict]
    goal: Write the summary.
    rule: Add no new fact.
    done_when: The summary has each fact, and its last line is the verdict.
final_review: "02"
deliverables: [docs/summary.md, ai_docs/research/log.md]
final: []
fire:
  fixture: tiny-notes
  request: Research the notes.
  answers: {}
"#;

const REPORT_GUIDE: &str = "# Research a topic

## When to use it

## What you get

## Before you start

## The phases

## Questions and gates

## When it goes wrong

## Next workflow
";

#[test]
fn the_research_workflow_plan_writes_report_tickets_that_pass_the_dry_run() {
    let w = World::in_git();
    w.ok(&[
        "workflow",
        "plan",
        "wf-research",
        "--answer",
        "slug=tree-cooling",
        "--answer",
        "decision=Which trees we plant.",
        "--include",
        "03,04,05,06",
        "--request",
        "Which trees cool a street?",
        "--out",
        "plan",
    ]);
    let ticket = std::fs::read_to_string(w.project().join("plan/02-gather-evidence-part-1.md"));
    let ticket = ticket.unwrap();
    assert_has(
        &ticket,
        &[
            "**Kind:** report",
            "ai_docs/research/tree-cooling/evidence-1.md",
        ],
    );
    assert!(!ticket.contains("**Own:**"), "{ticket}");
    assert!(!ticket.contains("{slug}"), "{ticket}");
    let out = w.ok(&["ledger", "add-map", "--dry-run", "plan/MAP.md"]);
    assert_has(&out, &["Parallelism report:"]);
}

#[test]
fn a_workflow_plan_with_outputs_in_ai_docs_passes_the_dry_run() {
    let w = World::in_git();
    let workflows = w.project().join("workflows");
    std::fs::create_dir_all(workflows.join("wf-report")).unwrap();
    std::fs::write(workflows.join("_final.yaml"), "{}\n").unwrap();
    std::fs::write(workflows.join("wf-report/workflow.yaml"), REPORT_WORKFLOW).unwrap();
    std::fs::write(workflows.join("wf-report/guide.md"), REPORT_GUIDE).unwrap();
    w.ok(&[
        "workflow",
        "plan",
        "wf-report",
        "--dir",
        "workflows",
        "--request",
        "Research the notes.",
        "--out",
        "plan",
    ]);
    let out = w.ok(&["ledger", "add-map", "--dry-run", "plan/MAP.md"]);
    assert_has(&out, &["Parallelism report:"]);
    assert_last_line(
        &out,
        "2 tickets in ",
        "follow the ticket format. Nothing was queued.",
    );
}
