use std::path::{Path, PathBuf};
use std::process::Command;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

const MAP: &str = "# Map\n\n| # | Title | Blocked by | Wave |\n|---|---|---|---|\n\
    | 01 | [A](a.md) | | 1 |\n| 02 | [B](b.md) | 01 | 2 |\n";

const ADD_A: &[&str] = &[
    "ledger",
    "add",
    "--file",
    "tickets/a.md",
    "--primary",
    "rust-developer",
];

const TASK_A: &[&str] = &[
    "ledger",
    "task",
    "Fix a",
    "--persona",
    "rust-developer",
    "--file",
    "tickets/a.md",
];

struct Out {
    ok: bool,
    out: String,
    err: String,
}

impl Out {
    fn warnings(&self) -> Vec<&str> {
        self.err
            .lines()
            .filter(|line| line.contains("code review"))
            .collect()
    }

    fn only_warning(&self) -> &str {
        match self.warnings()[..] {
            [warning] => warning,
            _ => panic!("not 1 review warning: {}{}", self.out, self.err),
        }
    }
}

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn new() -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.project().join("tickets/parts")).unwrap();
        w
    }

    fn with_run(verify: &str) -> World {
        let w = World::new();
        w.ok(&["ledger", "run", "new", "r1", "--verify", verify]);
        w
    }

    fn project(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn ticket(&self, name: &str, review: &str) {
        let text = format!(
            "# {name}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `rust-developer`\n\
             **Kind:** feature\n**Category:** rust\n{review}**Check:** `true`\n\
             **Own:** `src/{name}.rs`\n\n## Goal\n\nDo {name}.\n"
        );
        std::fs::write(self.tickets().join(format!("{name}.md")), text).unwrap();
    }

    fn map(&self, review_a: &str, review_b: &str) {
        self.ticket("a", review_a);
        self.ticket("b", review_b);
        std::fs::write(self.tickets().join("MAP.md"), MAP).unwrap();
    }

    fn name_the_boxed_reviewer(&self) {
        self.end_the_fields_of_a_with("**Reviewers:** `boxed-reviewer`");
    }

    fn end_the_fields_of_a_with(&self, last: &str) {
        let path = self.tickets().join("a.md");
        let text = std::fs::read_to_string(&path).unwrap();
        let named = format!("\n{last}\n\n## Goal");
        std::fs::write(&path, text.replacen("\n\n## Goal", &named, 1)).unwrap();
    }

    fn tickets(&self) -> PathBuf {
        self.project().join("tickets")
    }

    fn add(&self) -> Out {
        self.ok(ADD_A)
    }

    fn ok(&self, args: &[&str]) -> Out {
        let o = self.run(args);
        assert!(o.ok, "{args:?}: {}{}", o.out, o.err);
        o
    }

    fn run(&self, args: &[&str]) -> Out {
        let root: &Path = self.tmp.path();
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
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_WORKSPACE_ID", "w1")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        Out {
            ok: o.status.success(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn end_every_task(&self, status: &str) {
        let path = self.ok(&["ledger", "path"]).out;
        rusqlite::Connection::open(path.trim())
            .unwrap()
            .execute("UPDATE tasks SET status = ?1", [status])
            .unwrap();
    }
}

fn assert_names_the_boxed_reviewer(o: &Out) {
    assert!(!o.ok, "{}{}", o.out, o.err);
    let said = format!("{}{}", o.out, o.err);
    for part in ["a.md:9: Reviewers names 'boxed-reviewer'", "cannot deliver"] {
        assert!(said.contains(part), "{part}: {said}");
    }
}

fn world_with_a_boxed_reviewer() -> World {
    let w = World::with_run("full");
    let teammates = w.tmp.path().join("home/.config/horch/teammates");
    std::fs::create_dir_all(&teammates).unwrap();
    std::fs::write(
        teammates.join("boxed-reviewer.md"),
        "---\nname: boxed-reviewer\nbrief_description: Reviews in a sandbox.\n\
         base: fleet-worker\nagent: claude\nphase: validation\nmodel: opus\n\
         disallowed_tools: [Agent, Edit, Write]\nsandbox: {}\n---\nYou review.\n",
    )
    .unwrap();
    w.map("", "");
    w
}

#[test]
fn add_refuses_a_reviewer_that_cannot_deliver_its_findings() {
    let w = world_with_a_boxed_reviewer();
    w.name_the_boxed_reviewer();
    assert_names_the_boxed_reviewer(&w.run(ADD_A));
    assert_names_the_boxed_reviewer(&w.run(TASK_A));
    assert!(!w.run(&["ledger", "show", "T-1"]).ok, "nothing is queued");
}

#[test]
fn add_map_refuses_a_reviewer_that_cannot_deliver_its_findings() {
    let w = world_with_a_boxed_reviewer();
    w.name_the_boxed_reviewer();
    assert_names_the_boxed_reviewer(&w.run(&["ledger", "add-map", "--dry-run", "tickets/MAP.md"]));
    assert_names_the_boxed_reviewer(&w.run(&["ledger", "add-map", "tickets/MAP.md"]));
}

#[test]
fn refresh_refuses_a_reviewer_that_cannot_deliver_and_keeps_the_queued_ticket() {
    let w = world_with_a_boxed_reviewer();
    w.add();
    w.name_the_boxed_reviewer();

    assert_names_the_boxed_reviewer(&w.run(&["ledger", "refresh", "T-1"]));

    let queued = w.ok(&["ledger", "show", "T-1", "--json"]).out;
    assert!(!queued.contains("boxed-reviewer"), "{queued}");
}

const LIGHT: &str = "**Review:** light\n";
const FULL: &str = "**Review:** full\n";
const NONE: &str = "**Review:** none\n";

#[test]
fn add_warns_only_when_the_ticket_asks_for_a_review_that_the_run_does_not_have() {
    let w = World::with_run("light");
    w.ticket("a", LIGHT);
    let added = w.add();
    let warning = added.only_warning();
    assert!(warning.contains("T-1"), "{warning}");
    assert!(
        warning.contains("run r1 has no code-sweep step"),
        "{warning}"
    );
    assert!(warning.contains("--verify full"), "{warning}");
    assert!(warning.contains("**Review:** none"), "{warning}");

    let full = World::with_run("full");
    full.ticket("a", LIGHT);
    assert!(full.add().warnings().is_empty());
    let light = World::with_run("light");
    light.ticket("a", NONE);
    assert!(light.add().warnings().is_empty());
}

#[test]
fn add_map_names_every_task_that_gets_no_review_in_1_warning() {
    let w = World::with_run("light");
    w.map(LIGHT, FULL);
    let added = w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    let warning = added.only_warning();
    assert!(warning.contains("T-1, T-2"), "{warning}");
}

#[test]
fn a_dry_run_names_only_the_tickets_that_ask_when_the_run_exists() {
    let w = World::with_run("light");
    w.map(NONE, FULL);
    let checked = w.ok(&["ledger", "add-map", "--dry-run", "--json", "tickets/MAP.md"]);
    let warning = checked.only_warning();
    assert!(warning.contains("for ticket 02:"), "{warning}");
    assert!(!warning.contains("01"), "{warning}");
    serde_json::from_str::<serde_json::Value>(&checked.out).unwrap();

    let no_run = World::new();
    no_run.map(LIGHT, FULL);
    let checked = no_run.ok(&["ledger", "add-map", "--dry-run", "tickets/MAP.md"]);
    assert!(checked.warnings().is_empty(), "{}", checked.err);
}

#[test]
fn a_dry_run_of_an_expansion_names_a_ticket_whose_review_the_fan_out_ticket_raises() {
    let w = World::with_run("light");
    let parts = "tickets/parts/MAP.md";
    w.ticket("a", LIGHT);
    w.end_the_fields_of_a_with(&format!(
        "**Fan-out:** `{parts}`\n**Team:** `rust-developer`"
    ));
    w.add();
    w.ticket("parts/b", NONE);
    let map = "# Map\n\n| # | Title |\n|---|---|\n| 01 | [B](b.md) |\n";
    std::fs::write(w.project().join(parts), map).unwrap();
    let checked = w.ok(&["ledger", "add-map", "--dry-run", parts, "--into", "T-1"]);
    let warning = checked.only_warning();
    assert!(warning.contains("for ticket 01:"), "{warning}");
}

#[test]
fn a_one_off_task_in_a_solo_run_gets_the_warning() {
    let w = World::new();
    w.ticket("a", FULL);
    let queued = w.ok(TASK_A);
    assert!(queued.only_warning().contains("T-1"), "{}", queued.err);
}

#[test]
fn run_new_says_in_1_line_which_reviews_run() {
    let reviews = |verify: &str| {
        let w = World::new();
        let created = w.ok(&["ledger", "run", "new", "r1", "--verify", verify]);
        let lines: Vec<&str> = created
            .out
            .lines()
            .filter(|line| line.starts_with("Reviews: "))
            .collect();
        assert_eq!(lines.len(), 1, "{}", created.out);
        lines[0].to_string()
    };
    let no_code_review = "No code review: the run has no code-sweep step, so a ticket with **Review:** light or full gets none. --verify full adds it.";
    assert_eq!(
        reviews("light"),
        format!("Reviews: comment-sweep, complexity-sweep. {no_code_review}")
    );
    assert_eq!(
        reviews("minimal"),
        format!("Reviews: comment-sweep. {no_code_review}")
    );
    assert_eq!(
        reviews("full"),
        "Reviews: comment-sweep, code-sweep, complexity-sweep. **Review:** in a ticket sets its code-sweep rounds."
    );
}

#[test]
fn the_run_summary_counts_only_the_done_tasks_that_got_no_review() {
    let w = World::with_run("light");
    w.map(LIGHT, FULL);
    w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    let missed = "2 tasks asked for a code review and got none: T-1, T-2.";
    assert!(!w.run(&["ledger", "status"]).out.contains("got none"));
    w.end_every_task("done");
    for command in ["status", "facts"] {
        let summary = w.run(&["ledger", command]).out;
        assert!(summary.contains(missed), "{command}: {summary}");
    }

    let cancelled = World::with_run("light");
    cancelled.ticket("a", LIGHT);
    cancelled.add();
    cancelled.end_every_task("cancelled");
    let reviewed = World::with_run("full");
    reviewed.ticket("a", LIGHT);
    reviewed.add();
    reviewed.end_every_task("done");
    for w in [cancelled, reviewed] {
        let summary = w.run(&["ledger", "status"]).out;
        assert!(!summary.contains("got none"), "{summary}");
    }
}
