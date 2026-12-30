#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

use horch_core::execution::legacy::{Record, STATUS_DONE};
use horch_core::execution::store::{ExecutionStore, STATE_DB};
use horch_e2e::harness::Harness;
use serde_json::Value;

const WORKSPACE: &str = "worktree-e2e";
const RECORD: &str = "record-worktree-e2e";
const ROLE: &str = "sonnet-1";

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn git(h: &Harness, dir: &Path, args: &[&str]) -> String {
    let mut command = h.git_cmd(args);
    command.current_dir(dir);
    let output = command.output().expect("running git");
    assert!(output.status.success(), "{}", stderr(&output));
    stdout(&output).trim().to_string()
}

fn worker_world(name: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    assert!(h.git_bin().is_some(), "git is required for this test");
    h.set("HORCH_ROLE", ROLE);
    h.set("HORCH_RECORD_ID", RECORD);
    h
}

fn new_worktree(h: &Harness, name: &str) -> std::path::PathBuf {
    let output = h.run(&["worktree", "new", name]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    let path = text
        .lines()
        .find_map(|line| line.strip_prefix("path: "))
        .expect("worktree path in stdout");
    std::path::PathBuf::from(path)
}

fn commit_work(h: &Harness, path: &Path) -> String {
    std::fs::write(path.join("worker.txt"), "worker work\n").unwrap();
    git(h, path, &["add", "worker.txt"]);
    git(
        h,
        path,
        &["commit", "--quiet", "--no-gpg-sign", "-m", "worker"],
    );
    git(h, path, &["rev-parse", "HEAD"])
}

fn create_target_pane(h: &Harness) -> String {
    let mut command = Command::new(h.bin.join("herdr"));
    command.args(["workspace", "create", "--label", "worktree-e2e"]);
    h.seal(&mut command);
    let output = command.output().expect("running fake herdr");
    assert!(output.status.success(), "{}", stderr(&output));
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    response["result"]["root_pane"]["pane_id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn prepare_done(h: &mut Harness) -> String {
    let pane = create_target_pane(h);
    let mailbox = h.state.join(format!("herdr-orchestration-{WORKSPACE}"));
    std::fs::create_dir_all(&mailbox).unwrap();
    std::fs::write(mailbox.join("orchestrator.id"), &pane).unwrap();
    h.set("HORCH_WORKSPACE_ID", WORKSPACE);
    h.set("HERDR_PANE_ID", pane.clone());
    ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    )
    .start(Record {
        record_id: RECORD.into(),
        role: ROLE.into(),
        task: "worktree e2e".into(),
        ..Record::default()
    })
    .unwrap();
    pane
}

#[test]
fn arc_31_e2e_new_land_list() {
    let h = worker_world("arc31-new-land-list");
    let worktree = new_worktree(&h, "unit");
    let commit = commit_work(&h, &worktree);

    let mut land = h.horch(&["worktree", "land", "unit"]);
    land.current_dir(&worktree);
    let landed = land.output().expect("landing from the worker worktree");
    assert!(landed.status.success(), "{}", stderr(&landed));
    assert!(stdout(&landed).contains("LANDED wt/sonnet-1-unit -> main"));
    assert_eq!(git(&h, &h.project, &["rev-parse", "main"]), commit);
    assert!(!worktree.exists());

    let listed = h.run(&["worktree", "list"]);
    assert!(listed.status.success(), "{}", stderr(&listed));
    assert!(stdout(&listed).contains("unit sonnet-1 landed wt/sonnet-1-unit main"));
    assert!(stdout(&listed).contains("unregistered: none"));
}

#[test]
fn a_land_check_runs_without_the_forbidden_keys() {
    let mut h = worker_world("land-check-env");
    let key = horch_core::harness::launch::FORBIDDEN_ENV[0];
    h.set(key, "not-a-key");
    h.set("PATH", format!("{}:/bin:/usr/bin", h.bin.display()));
    let worktree = new_worktree(&h, "unit");
    commit_work(&h, &worktree);
    let dump = h.root.join("check.env");
    let check = format!("/usr/bin/env > {}", dump.display());

    let mut land = h.horch(&["worktree", "land", "unit", "--check", &check]);
    land.current_dir(&worktree);
    let landed = land.output().expect("landing with a check");
    assert!(landed.status.success(), "{}", stderr(&landed));

    let env = std::fs::read_to_string(&dump).expect("the check ran");
    let prefix = format!("{key}=");
    assert!(
        !env.lines().any(|line| line.starts_with(&prefix)),
        "the check got {key}"
    );
}

#[test]
fn arc_31_e2e_done_refuses_then_unlanded_reports() {
    let mut h = worker_world("arc31-done-guard");
    prepare_done(&mut h);
    let worktree = new_worktree(&h, "unit");
    let commit = commit_work(&h, &worktree);
    let short = &commit[..7];

    let refused = h.run(&["done", "s"]);
    assert!(!refused.status.success());
    let expected = format!(
        "closing: reporting to the orchestrator\n\
         horch: horch done refused because this record has an open worktree claim:\n\
         wt/sonnet-1-unit at {short} (1 commits ahead of main), worktree {}\n\
         Run: horch worktree land\n\
         If it cannot land: horch done --unlanded \"<reason>\" \"<summary>\"\n",
        worktree.display()
    );
    assert_eq!(stderr(&refused), expected);

    let completed = h.run(&["done", "--unlanded", "r", "s"]);
    assert!(completed.status.success(), "{}", stderr(&completed));
    let record = ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    )
    .get(RECORD)
    .unwrap();
    assert_eq!(record.status, STATUS_DONE);
    let calls = serde_json::to_string(&h.calls_of("herdr")).unwrap();
    assert!(calls.contains("UNLANDED:"), "{calls}");
    assert!(calls.contains("wt/sonnet-1-unit"), "{calls}");
}

fn ledger_world(name: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_NO_WATCHDOG", "1");
    h
}

fn raw_worktree(h: &Harness, name: &str) -> std::path::PathBuf {
    let path = h.project.join(".worktrees").join(name);
    git(
        h,
        &h.project,
        &[
            "worktree",
            "add",
            "-b",
            name,
            path.to_str().unwrap(),
            "main",
        ],
    );
    path
}

#[test]
fn arc_31_e2e_list_and_done_survive_a_deleted_worktree_folder() {
    let mut h = worker_world("arc31-deleted-wt");
    prepare_done(&mut h);
    let gone = raw_worktree(&h, "gone");
    let kept = raw_worktree(&h, "kept");
    commit_work(&h, &kept);
    let gone_path = gone.canonicalize().unwrap();
    std::fs::remove_dir_all(&gone).unwrap();

    let listed = h.run(&["worktree", "list"]);
    assert!(listed.status.success(), "{}", stderr(&listed));
    let out = stdout(&listed);
    assert!(out.contains("unregistered:"), "{out}");
    assert!(out.contains(".worktrees/kept"), "{out}");
    assert!(!out.contains(".worktrees/gone"), "{out}");
    let note = stderr(&listed);
    assert!(note.contains("skipped worktree"), "{note}");
    assert!(note.contains(gone_path.to_str().unwrap()), "{note}");

    let done = h.run(&["done", "s"]);
    assert!(done.status.success(), "{}", stderr(&done));
    let calls = serde_json::to_string(&h.calls_of("herdr")).unwrap();
    assert!(calls.contains("UNREGISTERED:"), "{calls}");
    assert!(calls.contains(".worktrees/kept"), "{calls}");
    assert!(!calls.contains(".worktrees/gone"), "{calls}");
}

#[test]
fn arc_31_e2e_list_ignores_the_operators_own_worktree() {
    let h = worker_world("arc31-operator-wt");
    let operator = h.root.join("operator-checkout");
    git(
        &h,
        &h.project,
        &[
            "worktree",
            "add",
            "-b",
            "operator",
            operator.to_str().unwrap(),
            "main",
        ],
    );
    commit_work(&h, &operator);
    std::fs::write(operator.join("worker.txt"), "dirty\n").unwrap();

    let listed = h.run(&["worktree", "list"]);
    assert!(listed.status.success(), "{}", stderr(&listed));
    assert!(
        stdout(&listed).contains("unregistered: none"),
        "{}",
        stdout(&listed)
    );
    assert!(stderr(&listed).is_empty(), "{}", stderr(&listed));
}

fn a_ledger_worktree(h: &Harness) -> String {
    std::fs::create_dir_all(h.project.join("tickets")).unwrap();
    std::fs::write(h.project.join("tickets/01-t.md"), "# 01: Ledger\n").unwrap();
    git(h, &h.project, &["add", "tickets/01-t.md"]);
    git(h, &h.project, &["commit", "--quiet", "-m", "a ticket"]);

    let mut run = h.horch(&["ledger", "run", "new", "gamma"]);
    let o = run.output().unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let mut add = h.horch(&[
        "ledger",
        "add",
        "--file",
        "tickets/01-t.md",
        "--primary",
        "sonnet",
    ]);
    let o = add.output().unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let mut new_worker = h.horch(&["ledger", "worker", "new", "--persona", "sonnet"]);
    let o = new_worker.output().unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let worker = stdout(&o).trim().to_string();

    let as_worker = |args: &[&str]| {
        let mut command = h.horch(args);
        command.env("HORCH_WORKER_ID", &worker);
        let o = command.output().unwrap();
        assert!(
            o.status.success(),
            "horch {}: {}",
            args.join(" "),
            stderr(&o)
        );
        stdout(&o)
    };
    as_worker(&["ledger", "claim"]);
    let made = as_worker(&["ledger", "worktree", "new", "feature"]);
    let path = made
        .lines()
        .find_map(|line| line.strip_prefix("path: "))
        .unwrap_or_else(|| panic!("no worktree path: {made}"))
        .to_string();
    let worktree = std::path::PathBuf::from(&path);
    commit_work(h, &worktree);
    path
}

#[test]
fn arc_31_e2e_a_ledger_worktree_is_not_unregistered() {
    let h = ledger_world("arc31-ledger-wt");
    let path = a_ledger_worktree(&h);

    let listed = h.run(&["worktree", "list"]);
    assert!(listed.status.success(), "{}", stderr(&listed));
    let out = stdout(&listed);
    assert!(out.contains("unregistered: none"), "{out}");
    assert!(!out.contains(&path), "{out}");
}

fn closed_ledger_folder(h: &mut Harness) -> std::path::PathBuf {
    let folder = h.root.join("ledger");
    std::fs::create_dir(&folder).unwrap();
    h.set(
        "HORCH_LEDGER_DB",
        folder.join("ledger.sqlite3").to_string_lossy(),
    );
    folder
}

#[test]
fn a_ledger_worktree_is_not_unregistered_when_the_pane_cannot_write_the_ledger() {
    use std::os::unix::fs::PermissionsExt;
    let mut h = ledger_world("closed-ledger-wt");
    let folder = closed_ledger_folder(&mut h);
    let path = a_ledger_worktree(&h);
    let mode = |mode| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode));
    mode(0o500).unwrap();
    let listed = h.run(&["worktree", "list"]);
    mode(0o700).unwrap();
    assert!(listed.status.success(), "{}", stderr(&listed));
    assert!(stderr(&listed).is_empty(), "{}", stderr(&listed));
    let out = stdout(&listed);
    assert!(out.contains("unregistered: none"), "{out}");
    assert!(!out.contains(&path), "{out}");
}

#[test]
fn worktree_list_fails_when_the_ledger_cannot_be_read() {
    let mut h = worker_world("unreadable-ledger-wt");
    let folder = closed_ledger_folder(&mut h);
    std::fs::write(
        folder.join("ledger.sqlite3"),
        "not a database\n".repeat(100),
    )
    .unwrap();
    let listed = h.run(&["worktree", "list"]);
    assert!(!listed.status.success(), "{}", stdout(&listed));
    assert!(!stdout(&listed).contains("unregistered: none"));
    let note = stderr(&listed);
    assert!(note.contains("the worktrees in the task ledger"), "{note}");
}

#[test]
fn done_reports_when_the_ledger_cannot_be_read() {
    let mut h = worker_world("unreadable-ledger-done");
    prepare_done(&mut h);
    let folder = closed_ledger_folder(&mut h);
    std::fs::write(
        folder.join("ledger.sqlite3"),
        "not a database\n".repeat(100),
    )
    .unwrap();
    let done = h.run(&["done", "the work is finished"]);
    let note = stderr(&done);
    assert!(done.status.success(), "{note}");
    assert!(
        note.contains("could not inspect unregistered worktrees"),
        "{note}"
    );
    assert!(note.contains("the worktrees in the task ledger"), "{note}");
    let calls = serde_json::to_string(&h.calls_of("herdr")).unwrap();
    assert!(calls.contains("DONE: the work is finished"), "{calls}");
}

#[test]
fn done_queues_the_report_when_the_session_records_cannot_be_read() {
    let mut h = worker_world("unreadable-records-done");
    prepare_done(&mut h);
    for file in std::fs::read_dir(&h.state).unwrap().flatten() {
        if file
            .file_name()
            .to_string_lossy()
            .starts_with("ledger.sqlite3")
        {
            std::fs::remove_file(file.path()).unwrap();
        }
    }
    std::fs::write(
        h.state.join("ledger.sqlite3"),
        "not a database\n".repeat(100),
    )
    .unwrap();
    let done = h.run(&["done", "the work is finished"]);
    let note = stderr(&done);
    assert!(!done.status.success(), "{note}");
    assert!(note.contains("the report is queued"), "{note}");
    let read = h
        .horch(&["inbox"])
        .env_remove("HORCH_ROLE")
        .env_remove("HORCH_RECORD_ID")
        .output()
        .unwrap();
    assert!(
        stdout(&read).contains("DONE: the work is finished"),
        "{} {}",
        stdout(&read),
        stderr(&read)
    );
}
