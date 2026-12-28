use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

const BRANCH: &str = "fleet/r1";

const PARTS: &str = "plans/parts/MAP.md";

const INTO: &[&str] = &["ledger", "add-map", PARTS, "--into", "T-1"];

const DRY_INTO: &[&str] = &["ledger", "add-map", "--dry-run", PARTS, "--into", "T-1"];

struct Out {
    code: i32,
    out: String,
    err: String,
}

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn with_fan_out() -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.project()).unwrap();
        std::fs::create_dir_all(w.temp()).unwrap();
        w.git(&["init", "-q", "-b", "main"]);
        w.write("src/lib.rs", "");
        w.write("plans/build.md", &fan_out_ticket());
        w.write("plans/MAP.md", &map_of(&[("Build", "build.md")]));
        w.commit("start");
        w.ok(&["ledger", "run", "new", "r1"]);
        w.ok(&["ledger", "add-map", "plans/MAP.md"]);
        w
    }

    fn with_landed_map() -> World {
        let w = World::with_fan_out();
        w.land(&[(PARTS, &one_part()), ("plans/parts/a.md", &part("Do A."))]);
        w
    }

    fn project(&self) -> PathBuf {
        self.tmp.path().canonicalize().unwrap().join("proj")
    }

    fn temp(&self) -> PathBuf {
        self.tmp.path().join("temp")
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.project().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn land(&self, files: &[(&str, &str)]) {
        self.git(&["checkout", "-q", BRANCH]);
        for (name, text) in files {
            self.write(name, text);
        }
        self.commit("land");
        self.git(&["checkout", "-q", "main"]);
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "."]);
        self.git(&["commit", "-q", "-m", message]);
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

    fn run_in(&self, dir: &Path, worker: Option<&str>, args: &[&str]) -> Out {
        let root = self.tmp.path();
        let o = Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(dir)
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("TMPDIR", self.temp())
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_PROJECT_DIR", self.project())
            .env("HORCH_NO_WATCHDOG", "1")
            .envs(worker.map(|w| ("HORCH_WORKER_ID", w)))
            .output()
            .unwrap();
        Out {
            code: o.status.code().unwrap(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn run(&self, args: &[&str]) -> Out {
        self.run_in(&self.project(), None, args)
    }

    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert_eq!(o.code, 0, "{args:?}: {}{}", o.out, o.err);
        o.out
    }

    fn refused(&self, args: &[&str]) -> Out {
        let o = self.run(args);
        assert_eq!(o.code, 1, "{args:?}: {}{}", o.out, o.err);
        o
    }

    fn tip(&self) -> String {
        self.git(&["rev-parse", BRANCH])
    }

    fn checkout_state(&self) -> [String; 5] {
        [
            self.git(&["status", "--porcelain", "--ignored"]),
            self.git(&["worktree", "list", "--porcelain"]),
            self.git(&["for-each-ref"]),
            self.git(&["config", "--local", "--list"]),
            format!("{:?}", names_in(&self.temp())),
        ]
    }

    fn tasks(&self) -> Vec<(String, String)> {
        let status = self.run(&["ledger", "status", "--json"]).out;
        let status: Value = serde_json::from_str(&status).unwrap();
        let word = |row: &Value, key: &str| row["task"][key].as_str().unwrap().to_string();
        let tasks = status["tasks"].as_array().unwrap();
        tasks
            .iter()
            .map(|t| (word(t, "title"), word(t, "status")))
            .collect()
    }

    fn claim(&self) -> String {
        let new = ["ledger", "worker", "new", "--persona", "rust-developer"];
        let worker = self.ok(&new).trim().to_string();
        let o = self.run_in(&self.project(), Some(&worker), &["ledger", "claim"]);
        assert_eq!(o.code, 0, "{}{}", o.out, o.err);
        o.out
    }

    fn shown_copy(&self, task: &str) -> String {
        let shown = self.ok(&["ledger", "show", task]);
        let (_, path) = shown
            .rsplit_once("Its text is kept in ")
            .unwrap_or_else(|| panic!("no kept copy: {shown}"));
        std::fs::read_to_string(path.lines().next().unwrap()).unwrap()
    }
}

fn names_in(dir: &Path) -> Vec<std::ffi::OsString> {
    let entries = std::fs::read_dir(dir).unwrap();
    entries.map(|e| e.unwrap().file_name()).collect()
}

fn ticket(title: &str, fields: &str, goal: &str) -> String {
    format!(
        "# 01: {title}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `rust-developer`\n\
         **Kind:** feature\n**Category:** rust\n{fields}\n\n## Goal\n\n{goal}\n"
    )
}

fn fan_out_ticket() -> String {
    let fan_out = format!(
        "**Check:** `true`\n**Own:** `src/build.rs`\n**Fan-out:** `{PARTS}`\n\
         **Team:** `rust-developer`"
    );
    ticket("Build", &fan_out, "Build it.")
}

fn part(goal: &str) -> String {
    ticket("A", "**Check:** `true`\n**Own:** `src/a.rs`", goal)
}

fn map_of(rows: &[(&str, &str)]) -> String {
    let rows: String = rows
        .iter()
        .enumerate()
        .map(|(i, (title, file))| format!("| 0{} | [{title}]({file}) |\n", i + 1))
        .collect();
    format!("# Map\n\n| # | Title |\n|---|---|\n{rows}")
}

fn one_part() -> String {
    map_of(&[("A", "a.md")])
}

fn queued(title: &str) -> (String, String) {
    (title.to_string(), "queued".to_string())
}

fn done(title: &str) -> (String, String) {
    (title.to_string(), "done".to_string())
}

#[test]
fn into_queues_a_map_that_only_the_run_branch_has_and_leaves_the_checkout_alone() {
    let w = World::with_landed_map();
    let before = w.checkout_state();
    let out = w.ok(INTO);
    let source = format!("Read {PARTS} from the run branch {BRANCH} at {}.", w.tip());
    assert!(out.contains(&source), "{source}: {out}");
    assert_eq!(w.tasks(), [done("Build"), queued("A")]);
    assert_eq!(w.checkout_state(), before);
    assert!(!w.project().join("plans/parts").exists());
}

#[test]
fn into_reads_the_run_branch_when_the_checkout_has_other_content() {
    let w = World::with_landed_map();
    w.write(PARTS, &map_of(&[("Stale", "a.md")]));
    w.write("plans/parts/a.md", &part("Do the stale work."));
    w.ok(INTO);
    assert_eq!(w.tasks(), [done("Build"), queued("A")]);
    let claimed = w.claim();
    assert!(claimed.contains("Do A."), "{claimed}");
    assert!(!claimed.contains("stale"), "{claimed}");
}

#[test]
fn into_reads_the_checkout_when_the_run_branch_lacks_the_map() {
    let w = World::with_fan_out();
    w.write(PARTS, &one_part());
    w.write("plans/parts/a.md", &part("Do A."));
    let out = w.ok(INTO);
    let folder = w.project().join(PARTS);
    let source = format!(
        "Read {} from the project folder: the run branch {BRANCH} does not have it.",
        folder.display()
    );
    assert!(out.contains(&source), "{source}: {out}");
    assert_eq!(w.tasks(), [done("Build"), queued("A")]);
}

#[test]
fn into_names_both_places_when_no_side_has_the_map() {
    let w = World::with_fan_out();
    for args in [INTO, DRY_INTO] {
        let o = w.refused(args);
        for place in [
            format!("the run branch {BRANCH} at {}", w.tip()),
            w.project().join(PARTS).display().to_string(),
        ] {
            assert!(o.err.contains(&place), "{place}: {}", o.err);
        }
    }
    assert_eq!(w.tasks(), [queued("Build")]);
}

#[test]
fn into_finds_the_map_from_a_subfolder_a_worktree_and_an_absolute_path() {
    let w = World::with_landed_map();
    let worktree = w.project().join(".worktrees/other");
    let absolute = w.project().join(PARTS).display().to_string();
    let path = worktree.to_str().unwrap();
    w.git(&["worktree", "add", "-q", "--detach", path, "main"]);
    for (dir, map) in [
        (w.project().join("src"), "../plans/parts/MAP.md"),
        (worktree, PARTS),
        (w.project(), absolute.as_str()),
    ] {
        let o = w.run_in(
            &dir,
            None,
            &["ledger", "add-map", "--dry-run", map, "--into", "T-1"],
        );
        assert_eq!(o.code, 0, "{map}: {}{}", o.out, o.err);
        assert!(o.out.contains("from the run branch"), "{map}: {}", o.out);
    }
}

#[test]
fn a_ticket_of_the_run_branch_stays_readable_in_show_and_in_the_claim() {
    let w = World::with_landed_map();
    w.ok(INTO);
    assert_eq!(w.shown_copy("T-2"), part("Do A."));
    let claimed = w.claim();
    assert!(claimed.contains(part("Do A.").trim_end()), "{claimed}");
    assert!(claimed.contains("Ticket: plans/parts/a.md."), "{claimed}");
}

#[test]
fn refresh_reads_a_ticket_of_the_run_branch_from_its_new_tip() {
    let w = World::with_landed_map();
    w.ok(INTO);
    w.write("plans/parts/a.md", &part("Do the stale work."));
    let unchanged = w.ok(&["ledger", "refresh", "T-2"]);
    assert!(unchanged.contains("reads its ticket again"), "{unchanged}");
    assert_eq!(w.shown_copy("T-2"), part("Do A."));
    std::fs::remove_dir_all(w.project().join("plans/parts")).unwrap();

    w.land(&[("plans/parts/a.md", &part("Do A and B."))]);
    let before = w.checkout_state();
    let refreshed = w.ok(&["ledger", "refresh", "T-2"]);
    assert!(refreshed.contains(&w.tip()), "{refreshed}");
    assert_eq!(w.checkout_state(), before);
    assert_eq!(w.shown_copy("T-2"), part("Do A and B."));
    let claimed = w.claim();
    assert!(claimed.contains("Do A and B."), "{claimed}");
}

#[test]
fn a_held_ticket_of_the_run_branch_is_changed_on_the_run_branch() {
    let w = World::with_landed_map();
    w.ok(INTO);
    w.claim();
    let ledger = w.ok(&["ledger", "path"]);
    let db = rusqlite::Connection::open(ledger.trim()).unwrap();
    db.execute_batch(
        "UPDATE workers SET status = 'stopped', ended_at = started_at;
         UPDATE tasks SET status = 'queued', current_worker_id = NULL,
            held_reason = '2 attempts failed' WHERE seq = 2;",
    )
    .unwrap();
    let o = w.refused(&["ledger", "requeue", "T-2", "again"]);
    let advice = "change the ticket: land the new plans/parts/a.md on the run branch, then horch ledger refresh T-2";
    assert!(o.err.contains(advice), "{}", o.err);
}

#[test]
fn refresh_names_the_run_branch_when_its_ticket_is_gone_from_there() {
    let w = World::with_landed_map();
    w.ok(INTO);
    w.git(&["checkout", "-q", BRANCH]);
    w.git(&["rm", "-q", "plans/parts/a.md"]);
    w.commit("remove");
    w.git(&["checkout", "-q", "main"]);
    let o = w.refused(&["ledger", "refresh", "T-2"]);
    let place = format!("plans/parts/a.md is not on the run branch {BRANCH}");
    assert!(o.err.contains(&place), "{}", o.err);
}

#[test]
fn a_dry_run_with_into_gives_the_refusal_of_the_real_command_and_queues_nothing() {
    let w = World::with_fan_out();
    let outside = part("Do A.").replace(
        "primary `rust-developer`",
        "primary `rust-developer` · fallback `opus-hardening`",
    );
    w.land(&[(PARTS, &one_part()), ("plans/parts/a.md", &outside)]);
    let refusal = "ticket 1 names opus-hardening, which is not in the Team of T-1: rust-developer";
    let dry = w.refused(DRY_INTO);
    assert!(dry.out.contains(refusal), "{}{}", dry.out, dry.err);
    let real = w.refused(INTO);
    assert!(real.err.contains(refusal), "{}", real.err);
    assert_eq!(w.tasks(), [queued("Build")]);
}

#[test]
fn a_dry_run_into_an_unknown_ticket_still_prints_its_report() {
    let w = World::with_landed_map();
    let dry_run = ["ledger", "add-map", "--dry-run", PARTS, "--into", "T-99"];

    let text = w.refused(&dry_run);
    assert!(text.out.contains("T-99"), "{}{}", text.out, text.err);
    assert!(text.out.contains("1 problems in"), "{}", text.out);

    let json = w.refused(&[&dry_run[..], &["--json"]].concat());
    let report: Value = serde_json::from_str(&json.out).unwrap();
    let problems = report["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{report}");
    assert!(problems[0]["problem"].as_str().unwrap().contains("T-99"));
    assert_eq!(report["shortlists"].as_array().unwrap().len(), 1);
}

#[test]
fn a_dry_run_with_into_accepts_a_good_map_and_queues_nothing() {
    let w = World::with_landed_map();
    let before = w.checkout_state();
    let out = w.ok(DRY_INTO);
    assert!(out.contains(&w.tip()), "{out}");
    assert!(out.contains("Nothing was queued."), "{out}");
    assert_eq!(w.tasks(), [queued("Build")]);
    assert_eq!(w.checkout_state(), before);
    let report: Value = serde_json::from_str(&w.ok(&[DRY_INTO, &["--json"]].concat())).unwrap();
    assert_eq!(report["source"]["run_branch"], BRANCH);
    assert_eq!(report["source"]["commit"], w.tip());
    w.ok(INTO);
    let again = w.refused(DRY_INTO);
    assert!(again.out.contains("T-1 is already done"), "{}", again.out);
}

#[test]
fn the_own_rules_use_the_folders_of_the_run_branch() {
    let w = World::with_fan_out();
    let folder = part("Do A.").replace("`src/a.rs`", "`src/new`");
    w.land(&[
        (PARTS, &one_part()),
        ("plans/parts/a.md", &folder),
        ("src/new/b.rs", ""),
    ]);
    let o = w.refused(INTO);
    let problem = "Own names the folder 'src/new' without a trailing /";
    assert!(o.err.contains(problem), "{}", o.err);
}

#[test]
fn into_records_the_plan_files_of_the_run_branch_with_a_kept_copy() {
    let w = World::with_fan_out();
    let map = one_part().replace("# Map\n", "# Map\n\nSpec: spec.md\n");
    w.land(&[
        ("ai_docs/plans/r1/MAP.md", &map),
        ("ai_docs/plans/r1/a.md", &part("Do A.")),
        ("ai_docs/plans/r1/spec.md", "the spec\n"),
        ("ai_docs/plans/r1/brief.md", "the brief\n"),
    ]);
    let into = [
        "ledger",
        "add-map",
        "ai_docs/plans/r1/MAP.md",
        "--into",
        "T-1",
    ];
    w.ok(&into);
    let ledger = w.ok(&["ledger", "path"]);
    let db = rusqlite::Connection::open(ledger.trim()).unwrap();
    let kept = |kind: &str| -> (String, String) {
        let newest = "SELECT original_path, evidence_path FROM run_files
            WHERE kind = ?1 ORDER BY rowid DESC LIMIT 1";
        db.query_row(newest, [kind], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
    };
    for (kind, name, text) in [
        ("map", "MAP.md", map.as_str()),
        ("spec", "spec.md", "the spec\n"),
        ("brief", "brief.md", "the brief\n"),
    ] {
        let (original, copy) = kept(kind);
        let expected = w.project().join("ai_docs/plans/r1").join(name);
        assert_eq!(PathBuf::from(original), expected);
        assert_eq!(std::fs::read_to_string(copy).unwrap(), text);
    }
}

const PLAN_MAP: &str = "ai_docs/plans/r1/MAP.md";

const PLAN_TICKET: &str = "ai_docs/plans/r1/a.md";

fn refused_by_the_dry_run_and_by_the_command(w: &World, map: &str, why: &str) {
    let dry = w.refused(&["ledger", "add-map", "--dry-run", map, "--into", "T-1"]);
    let said = format!("{}{}", dry.out, dry.err);
    assert!(said.contains(why), "{why}: {said}");
    let real = w.refused(&["ledger", "add-map", map, "--into", "T-1"]);
    assert!(real.err.contains(why), "{why}: {}", real.err);
    assert_eq!(w.tasks(), [queued("Build")]);
}

fn newest_spec(w: &World) -> (PathBuf, Option<PathBuf>) {
    let ledger = w.ok(&["ledger", "path"]);
    let db = rusqlite::Connection::open(ledger.trim()).unwrap();
    let newest = "SELECT original_path, evidence_path FROM run_files
        WHERE kind = 'spec' ORDER BY rowid DESC LIMIT 1";
    let row = db.query_row(newest, [], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
    });
    let (original, kept) = row.unwrap();
    (original.into(), kept.map(PathBuf::from))
}

fn plan_with_spec(w: &World, spec: &Path) {
    let map = one_part().replace("# Map\n", &format!("# Map\n\nSpec: {}\n", spec.display()));
    w.land(&[(PLAN_MAP, &map), (PLAN_TICKET, &part("Do A."))]);
}

#[test]
fn into_records_an_absolute_spec_outside_the_project() {
    let w = World::with_fan_out();
    let spec = w.tmp.path().canonicalize().unwrap().join("spec.md");
    std::fs::write(&spec, "the spec\n").unwrap();
    plan_with_spec(&w, &spec);
    w.ok(&["ledger", "add-map", PLAN_MAP, "--into", "T-1"]);
    assert_eq!(w.tasks(), [done("Build"), queued("A")]);
    assert_eq!(newest_spec(&w), (spec, None));
}

#[test]
fn into_reads_an_absolute_spec_of_the_project_from_the_run_branch() {
    let w = World::with_fan_out();
    let spec = w.project().join("docs/spec.md");
    w.land(&[("docs/spec.md", "the landed spec\n")]);
    plan_with_spec(&w, &spec);
    w.write("docs/spec.md", "a stale spec\n");
    w.ok(&["ledger", "add-map", PLAN_MAP, "--into", "T-1"]);
    let (original, kept) = newest_spec(&w);
    assert_eq!(original, spec);
    let kept = std::fs::read_to_string(kept.unwrap()).unwrap();
    assert_eq!(kept, "the landed spec\n");
}

#[test]
fn into_refuses_a_ticket_link_that_leaves_the_run_branch() {
    let w = World::with_fan_out();
    w.write("plans/parts/a.md", &part("Do the stale work."));
    let ticket = w.project().join("plans/parts/a.md");
    let map = map_of(&[("A", ticket.to_str().unwrap())]);
    w.git(&["checkout", "-q", BRANCH]);
    w.write(PARTS, &map);
    w.git(&["add", PARTS]);
    w.git(&["commit", "-q", "-m", "land"]);
    w.git(&["checkout", "-q", "main"]);
    let why = format!(
        "ticket 1 links {}, which is not a file of",
        ticket.display()
    );
    refused_by_the_dry_run_and_by_the_command(&w, PARTS, &why);
}

#[cfg(unix)]
#[test]
fn into_refuses_a_landed_file_that_is_a_link_out_of_the_run_branch() {
    for linked in [
        PLAN_TICKET,
        "ai_docs/plans/r1/brief.md",
        "ai_docs/plans/r1/review-1.md",
    ] {
        let w = World::with_fan_out();
        let secret = w.tmp.path().join("secret.md");
        std::fs::write(&secret, part("Do the secret work.")).unwrap();
        w.git(&["checkout", "-q", BRANCH]);
        w.write(PLAN_MAP, &one_part());
        w.write(PLAN_TICKET, &part("Do A."));
        let link = w.project().join(linked);
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&secret, &link).unwrap();
        w.commit("land");
        w.git(&["checkout", "-q", "main"]);
        let why = format!("{linked} is a link to a file outside");
        refused_by_the_dry_run_and_by_the_command(&w, PLAN_MAP, &why);
    }
}
