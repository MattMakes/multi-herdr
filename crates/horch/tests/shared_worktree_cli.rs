#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use horch_core::taskledger::Store;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const RUN_BRANCH: &str = "fleet/r1";
const NO_BROKEN_SOURCE: &str = "! grep -rq BROKEN src";
const GROUP_LAND: &[&str] = &["ledger", "group", "land", "pair"];
const MAP: &str = "# Map\n\n| # | Title | Blocked by | Wave |\n|---|---|---|---|\n\
    | 01 | [A](a.md) | | 1 |\n| 02 | [B](b.md) | | 1 |\n";

struct Ran {
    code: i32,
    out: String,
    err: String,
}

struct World {
    tmp: tempfile::TempDir,
}

struct Pair {
    world: World,
    a: String,
    b: String,
}

impl World {
    fn with_tickets(worktree: &str) -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        write(&w.project(), ".gitignore", ".worktrees/\ntickets/\n");
        for file in ["src/a.rs", "src/b.rs", "src/c.rs"] {
            write(&w.project(), file, "pub fn seed() {}\n");
        }
        write(&w.project(), "tickets/MAP.md", MAP);
        for name in ["a", "b"] {
            let text = ticket(name, worktree);
            write(&w.project(), &format!("tickets/{name}.md"), &text);
        }
        let project = w.project();
        w.git(&project, &["init", "-q", "-b", "main"]);
        w.git(&project, &["config", "user.name", "n"]);
        w.git(&project, &["config", "user.email", "a@example.com"]);
        w.git(&project, &["add", "."]);
        w.git(&project, &["commit", "-q", "-m", "init"]);
        let steps = "check,recheck,land,cleanup";
        w.ok("", &["ledger", "run", "new", "r1", "--steps", steps]);
        w.ok("", &["ledger", "add-map", "tickets/MAP.md"]);
        w
    }

    fn project(&self) -> PathBuf {
        self.tmp.path().canonicalize().unwrap().join("proj")
    }

    fn shared(&self) -> PathBuf {
        self.project().join(".worktrees/G-pair")
    }

    fn command(&self, program: &str, dir: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(dir)
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.tmp.path().join("home"));
        command
    }

    fn git(&self, dir: &Path, args: &[&str]) -> String {
        let done = ran(self.command("git", dir).args(args).output().unwrap());
        assert_eq!(done.code, 0, "git {args:?}: {}", done.err);
        done.out.trim_end().to_string()
    }

    fn run(&self, worker: &str, args: &[&str]) -> Ran {
        let shared = self.shared();
        let project = self.project();
        let dir = if worker.is_empty() || !shared.exists() {
            &project
        } else {
            &shared
        };
        let root = self.tmp.path();
        let mut command = self.command(env!("CARGO_BIN_EXE_horch"), dir);
        command
            .args(args)
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_LEDGER_DB", root.join("ledger.sqlite3"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_PROJECT_DIR", &project)
            .env("HORCH_HERDR_BIN", root.join("no-herdr"))
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1");
        if !worker.is_empty() {
            command.env("HORCH_WORKER_ID", worker);
        }
        ran(command.output().unwrap())
    }

    fn ok(&self, worker: &str, args: &[&str]) -> String {
        let done = self.run(worker, args);
        assert_eq!(done.code, 0, "{args:?}: {}{}", done.out, done.err);
        done.out
    }

    fn refused(&self, worker: &str, args: &[&str]) -> String {
        let done = self.run(worker, args);
        assert_eq!(done.code, 1, "{args:?}: {}{}", done.out, done.err);
        assert_eq!(done.out, "", "{args:?}");
        done.err
    }

    fn claim(&self) -> (String, String) {
        let new = ["ledger", "worker", "new", "--persona", "rust-developer"];
        let worker = self.ok("", &new).trim().to_string();
        let claimed = self.ok(&worker, &["ledger", "claim"]);
        (worker, claimed)
    }

    fn texts(&self, sql: &str) -> Vec<String> {
        let store = Store::open(&self.tmp.path().join("ledger.sqlite3")).unwrap();
        let mut stmt = store.conn().prepare(sql).unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    fn task_statuses(&self) -> Vec<String> {
        self.texts("SELECT status FROM tasks ORDER BY seq")
    }

    fn own_of(&self, seq: u8) -> Vec<String> {
        self.texts(&format!(
            "SELECT path FROM task_files JOIN tasks USING (task_id)
             WHERE seq = {seq} AND mode = 'own' ORDER BY path"
        ))
    }

    fn landed_files(&self) -> Vec<String> {
        let range = format!("main..{RUN_BRANCH}");
        let args = ["log", "--reverse", "--name-only", "--format=", &range];
        let files = self.git(&self.project(), &args);
        files.lines().map(str::to_string).collect()
    }
}

impl Pair {
    fn claimed() -> Pair {
        let world = World::with_tickets("pair");
        let ((a, _), (b, _)) = (world.claim(), world.claim());
        Pair { world, a, b }
    }

    fn in_shared_worktree() -> Pair {
        let pair = Pair::claimed();
        for worker in [&pair.a, &pair.b] {
            let new = ["ledger", "worktree", "new", "pair"];
            pair.world.ok(worker, &new);
        }
        pair
    }

    fn edit(&self, file: &str, text: &str) {
        write(&self.world.shared(), file, text);
    }

    fn commit(&self, worker: &str, file: &str, text: &str) {
        self.edit(file, text);
        let commit = ["ledger", "commit", "-m", "work", "--", file];
        self.world.ok(worker, &commit);
    }

    fn with_b_ready_and_a_running() -> Pair {
        let pair = Pair::in_shared_worktree();
        pair.commit(&pair.b, "src/b.rs", "pub fn b() {}\n");
        pair.finish_and_release(&pair.b);
        pair
    }

    fn cancel_a(&self) {
        let cancel = ["ledger", "cancel", "T-1", "not needed"];
        self.world.ok("", &cancel);
    }

    fn finish_and_release(&self, worker: &str) {
        self.world.ok(worker, &["ledger", "finish", "--wait"]);
        self.world
            .ok(worker, &["ledger", "done", "The file is written."]);
        let status = format!("SELECT status FROM workers WHERE worker_id = '{worker}'");
        assert_eq!(self.world.texts(&status), ["done"]);
    }

    fn head_files(&self) -> String {
        let show = ["show", "--name-only", "--format=", "HEAD"];
        self.world.git(&self.world.shared(), &show)
    }

    fn head(&self) -> String {
        self.world.git(&self.world.shared(), &["rev-parse", "HEAD"])
    }

    fn git_status(&self) -> String {
        self.world
            .git(&self.world.shared(), &["status", "--porcelain"])
    }
}

fn ticket(name: &str, worktree: &str) -> String {
    format!(
        "# Write {name}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `rust-developer`\n\
         **Kind:** feature\n**Category:** rust\n**Check:** `{NO_BROKEN_SOURCE}`\n\
         **Own:** `src/{name}.rs`\n**Worktree:** {worktree}\n\n## Goal\n\nWrite {name}.\n"
    )
}

fn write(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn ran(output: Output) -> Ran {
    Ran {
        code: output.status.code().unwrap(),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

#[test]
fn a_claim_of_a_grouped_task_explains_the_shared_worktree() {
    let world = World::with_tickets("pair");
    for own in ["src/a.rs", "src/b.rs"] {
        let (_, claimed) = world.claim();
        let (_, briefing) = claimed.split_once("Shared worktree: ").expect(&claimed);
        for part in [
            "group pair",
            "Work in the path that this command prints.",
            &format!("Your Own list: {own}\n"),
            "horch ledger worktree new pair",
            "horch ledger commit -m \"<msg>\" -- <paths>",
            "git add -A",
            "git commit -a",
            "git stash",
            "git reset --hard",
            "QUESTION:",
        ] {
            assert!(briefing.contains(part), "{part}: {claimed}");
        }
    }
}

#[test]
fn a_claim_of_an_isolated_task_says_nothing_about_a_shared_worktree() {
    let (_, claimed) = World::with_tickets("isolated").claim();
    let tail = "Make your worktree first: horch ledger worktree new a\n\
        Record milestones with: horch ledger progress \"<text>\"\n";
    assert!(claimed.contains(tail), "{claimed}");
    assert!(!claimed.contains("Shared worktree"), "{claimed}");
}

#[test]
fn both_workers_of_a_group_get_the_same_worktree_and_branch() {
    let pair = Pair::claimed();
    let new = ["ledger", "worktree", "new", "pair"];
    let first = pair.world.ok(&pair.a, &new);
    assert_eq!(pair.world.ok(&pair.b, &new), first);
    let path = format!("path: {}\n", pair.world.shared().display());
    assert!(first.contains(&path), "{first}");
    let branch = format!("branch: {RUN_BRANCH}-G-pair\n");
    assert!(first.contains(&branch), "{first}");
}

#[test]
fn a_commit_takes_only_the_named_file_and_leaves_the_work_of_the_sibling() {
    let pair = Pair::in_shared_worktree();
    pair.edit("src/a.rs", "pub fn a() {}\n");
    pair.edit("src/a_scratch.rs", "pub fn scratch() {}\n");
    let stage = ["add", "--", "src/a_scratch.rs"];
    pair.world.git(&pair.world.shared(), &stage);

    pair.commit(&pair.b, "src/b.rs", "pub fn b() {}\n");

    assert_eq!(pair.head_files(), "src/b.rs");
    assert_eq!(pair.git_status(), " M src/a.rs\nA  src/a_scratch.rs");
}

#[test]
fn a_commit_of_a_file_of_the_sibling_is_refused_and_names_its_owner() {
    let pair = Pair::in_shared_worktree();
    pair.edit("src/a.rs", "pub fn a() {}\n");
    let head = pair.head();

    let commit = ["ledger", "commit", "-m", "bad", "--", "src/a.rs"];
    let err = pair.world.refused(&pair.b, &commit);

    assert!(err.contains("T-2 does not own 'src/a.rs'"), "{err}");
    assert!(err.contains("T-1 in the same group owns src/a.rs"), "{err}");
    assert_eq!(pair.head(), head);
}

#[test]
fn an_added_path_can_be_committed_by_its_new_owner() {
    let pair = Pair::in_shared_worktree();
    let add = ["ledger", "task-own", "add", "T-2", "./src/c.rs"];
    let said = pair
        .world
        .ok("", &[&add[..], &["--reason", "b calls c"]].concat());

    assert_eq!(said, "T-2 now owns src/c.rs. Reason: b calls c\n");
    pair.commit(&pair.b, "src/c.rs", "pub fn c() {}\n");
    assert_eq!(pair.head_files(), "src/c.rs");
}

#[test]
fn an_added_path_that_a_sibling_owns_is_refused_and_changes_nothing() {
    let pair = Pair::in_shared_worktree();
    let add = ["ledger", "task-own", "add", "T-2", "src/a.rs"];
    let args = [&add[..], &["--reason", "b needs a"]].concat();

    let err = pair.world.refused("", &args);

    assert!(err.contains("src/a.rs, which T-1 owns"), "{err}");
    assert_eq!(pair.world.own_of(2), ["src/b.rs"]);
}

#[test]
fn a_worker_cannot_widen_its_own_list_or_land_its_group() {
    let pair = Pair::in_shared_worktree();
    let add = ["ledger", "task-own", "add", "T-2", "src/c.rs"];
    for args in [[&add[..], &["--reason", "x"]].concat(), GROUP_LAND.to_vec()] {
        let err = pair.world.refused(&pair.b, &args);
        assert!(err.contains("is for the orchestrator"), "{err}");
    }
    assert_eq!(pair.world.own_of(2), ["src/b.rs"]);
}

#[test]
fn a_worker_finishes_while_the_file_of_its_sibling_is_broken() {
    let pair = Pair::in_shared_worktree();
    pair.commit(&pair.b, "src/b.rs", "pub fn b() {}\n");
    pair.edit("src/a.rs", "BROKEN {\n");

    pair.finish_and_release(&pair.b);

    let ready = "SELECT member_status FROM worktree_group_tasks JOIN tasks USING (task_id)
        ORDER BY seq";
    assert_eq!(pair.world.texts(ready), ["active", "ready"]);
    assert_eq!(pair.world.task_statuses(), ["running", "landing"]);
    let broken = std::fs::read_to_string(pair.world.shared().join("src/a.rs")).unwrap();
    assert_eq!(broken, "BROKEN {\n");
    assert!(pair.world.landed_files().is_empty());
}

#[test]
fn the_last_worker_of_a_group_lands_the_work_of_both() {
    let pair = Pair::in_shared_worktree();
    pair.commit(&pair.b, "src/b.rs", "pub fn b() {}\n");
    pair.edit("src/a.rs", "BROKEN {\n");
    pair.finish_and_release(&pair.b);
    pair.commit(&pair.a, "src/a.rs", "pub fn a() {}\n");

    pair.finish_and_release(&pair.a);

    assert_eq!(pair.world.landed_files(), ["src/b.rs", "src/a.rs"]);
    assert!(!pair.world.shared().exists());
    assert_eq!(pair.world.task_statuses(), ["done", "done"]);
}

#[test]
fn group_land_lands_the_finished_work_after_the_last_worker_is_cancelled() {
    let pair = Pair::with_b_ready_and_a_running();
    pair.cancel_a();

    let said = pair.world.ok("", GROUP_LAND);

    let tip = pair
        .world
        .git(&pair.world.project(), &["rev-parse", RUN_BRANCH]);
    let shared = pair.world.shared();
    let want = format!(
        "Group pair landed at {tip}: T-2.\nCleanup: {} is gone\n",
        shared.display()
    );
    assert_eq!(said, want);
    assert_eq!(pair.world.landed_files(), ["src/b.rs"]);
    assert!(!shared.exists());
    assert_eq!(pair.world.task_statuses(), ["cancelled", "done"]);
}

#[test]
fn group_land_reports_the_settled_run_to_the_orchestrator() {
    let pair = Pair::with_b_ready_and_a_running();
    pair.cancel_a();
    let settled = "SELECT event FROM outbox WHERE event = 'settled'";
    assert!(pair.world.texts(settled).is_empty());

    pair.world.ok("", GROUP_LAND);

    assert_eq!(pair.world.texts(settled), ["settled"]);
}

#[test]
fn group_land_is_refused_while_a_task_of_the_group_runs() {
    let pair = Pair::with_b_ready_and_a_running();

    let err = pair.world.refused("", GROUP_LAND);

    assert!(err.contains("T-1 (running)"), "{err}");
    assert!(pair.world.landed_files().is_empty());
    assert_eq!(pair.world.task_statuses(), ["running", "landing"]);
}

fn assert_usage(command: &[&str], usage: &str) {
    let world = World {
        tmp: tempfile::tempdir().unwrap(),
    };
    std::fs::create_dir(world.project()).unwrap();
    let help = world.ok("", &[command, &["--help"]].concat());
    assert!(help.contains(usage), "{help}");
}

#[test]
fn task_own_add_takes_a_task_a_path_and_a_required_reason() {
    assert_usage(
        &["ledger", "task-own", "add"],
        "add [OPTIONS] --reason <REASON> <TASK> <PATH>",
    );
}

#[test]
fn group_land_takes_a_group() {
    assert_usage(&["ledger", "group", "land"], "land [OPTIONS] <GROUP>");
}
