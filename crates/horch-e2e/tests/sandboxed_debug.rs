#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::{Command, Output};

use horch_core::taskledger::{runs, tasks, Store};
use horch_e2e::harness::{fixtures, repo_root, Harness};
use serde_json::Value;

const BOXED: &str = "---\nname: boxed\nbrief_description: Test-only boxed.\noffered: false\n\
     base: fleet-worker\nagent: claude\nmodel: opus\nsandbox: {}\n---\nTest-only teammate.\n";

fn text(o: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        o.status,
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn ok(h: &Harness, args: &[&str]) -> String {
    let o = h.run(args);
    assert!(o.status.success(), "horch {args:?}: {}", text(&o));
    String::from_utf8(o.stdout).unwrap()
}

fn ledger(h: &Harness) -> Store {
    Store::open(&h.root.join("ledger/ledger.sqlite3")).unwrap()
}

fn run_with_a_boxed_worker() -> Harness {
    let mut h = Harness::new("boxed").with_git();
    std::fs::create_dir_all(h.root.join("ledger")).unwrap();
    let db = h.root.join("ledger/ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_NO_WATCHDOG", "1");
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    let teammates = h.root.join("teammates");
    std::fs::create_dir_all(&teammates).unwrap();
    std::fs::write(teammates.join("boxed.md"), BOXED).unwrap();
    let debugger = repo_root().join("teammates/debugger.md");
    std::fs::copy(debugger, teammates.join("debugger.md")).unwrap();
    h.set("HORCH_TEAMMATES_DIR", teammates.to_string_lossy());
    let mut create = Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let o = create
        .args(["workspace", "create", "--label", "boxed"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let ticket = h.root.join("ticket.md");
    std::fs::write(&ticket, "# Feature\n").unwrap();
    ok(
        &h,
        &["ledger", "run", "new", "boxed-run", "--check", "true"],
    );
    let ticket = ticket.to_string_lossy();
    ok(
        &h,
        &["ledger", "add", "--file", &ticket, "--primary", "boxed"],
    );
    let spawn = [
        "spawn",
        "boxed",
        "--exact",
        "--from-pane",
        "w1:p1",
        "--no-tile",
    ];
    let pane = ok(&h, &spawn);
    let mut launch = h.horch(&["worker", "boxed-1"]);
    launch.env("HERDR_PANE_ID", pane.lines().last().unwrap().trim());
    let o = launch.output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    h
}

fn launched_settings(h: &Harness) -> Value {
    let calls = h.calls_of("claude");
    let settings = calls.iter().find_map(|call| {
        let argv = call["argv"].as_array()?;
        let at = argv.iter().position(|a| a == "--settings")?;
        serde_json::from_str(argv.get(at + 1)?.as_str()?).ok()
    });
    settings.unwrap_or_else(|| panic!("no launch with settings: {calls:?}"))
}

fn subpaths(filesystem: &Value, key: &str) -> String {
    filesystem[key]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| Path::new(p.as_str().unwrap()))
        .map(|p| p.canonicalize().unwrap_or_else(|_| p.to_path_buf()))
        .map(|p| format!("(subpath {:?})", p.to_string_lossy()))
        .collect()
}

fn profile(settings: &Value) -> String {
    let filesystem = &settings["sandbox"]["filesystem"];
    format!(
        "(version 1)(allow default)(deny file-write*)\
         (allow file-write* (subpath \"/dev\"){})(deny file-write* (literal \"/nonexistent\"){})",
        subpaths(filesystem, "allowWrite"),
        subpaths(filesystem, "denyWrite")
    )
}

fn boxed(h: &Harness, profile: &str, worker: &str, argv: &[&str]) -> Output {
    let mut cmd = Command::new("/usr/bin/sandbox-exec");
    cmd.args(["-p", profile]).args(argv);
    h.seal(&mut cmd);
    cmd.env("HORCH_WORKER_ID", worker);
    cmd.output().unwrap()
}

#[test]
fn a_sandboxed_worker_queues_an_error_with_the_writes_its_pane_allows() {
    let h = run_with_a_boxed_worker();
    let profile = profile(&launched_settings(&h));
    let worker = ok(&h, &["ledger", "worker", "new", "--persona", "boxed"]);
    let worker = worker.trim();
    let mut claim = h.horch(&["ledger", "claim"]);
    let o = claim.env("HORCH_WORKER_ID", worker).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let log = h.project.join("error.log");
    std::fs::write(&log, "panicked at parse.rs:7\n").unwrap();
    let log = log.to_string_lossy();

    let outside = h.project.join("outside").to_string_lossy().into_owned();
    let o = boxed(&h, &profile, worker, &["/usr/bin/touch", &outside]);
    assert!(!o.status.success(), "the sandbox holds: {}", text(&o));

    let horch = Harness::horch_bin().to_string_lossy().into_owned();
    let debug = [
        &horch,
        "ledger",
        "debug",
        "parser panics",
        "--evidence",
        &log,
    ];
    let o = boxed(&h, &profile, worker, &debug);
    assert!(o.status.success(), "{}", text(&o));

    let store = ledger(&h);
    let run = runs::active_in(store.conn(), "w1").unwrap().remove(0);
    let queued = tasks::of_run(store.conn(), &run.run_id).unwrap();
    assert_eq!(queued.len(), 2);
    assert_eq!(queued[1].primary_persona.as_deref(), Some("debugger"));
    assert_eq!(
        queued[1].parent_task_id.as_ref(),
        Some(&queued[0].task_id),
        "{}",
        text(&o)
    );
}
