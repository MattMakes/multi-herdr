use std::process::Command;

use super::{json, World};

#[test]
fn run_new_creates_the_branch_and_reports_it() {
    let w = World::new();
    let o = w.run(&["ledger", "run", "new", "r1", "--steps", "check,land"]);
    assert_eq!(o.code, 0, "{}", o.err);
    let first = o.out.lines().next().unwrap();
    assert!(
        first.starts_with("Run r1 created (")
            && first.ends_with("). Run branch: fleet/r1. Finish steps: check, land."),
        "{}",
        o.out
    );
    let reviews: Vec<&str> = o.out.lines().skip(1).collect();
    assert_eq!(reviews.len(), 1, "{}", o.out);
    assert!(reviews[0].starts_with("Reviews: none. "), "{}", o.out);
    assert!(
        o.err
            .starts_with("horch ledger: created run branch fleet/r1 from main.\n"),
        "{}",
        o.err
    );
    assert!(
        o.err.contains("horch ledger: warning: run r1 has no workspace, because this command ran outside a herdr pane."),
        "{}",
        o.err
    );
    let branches = Command::new("git")
        .args(["branch", "--list", "fleet/r1"])
        .current_dir(w.proj())
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&branches.stdout).contains("fleet/r1"));
    let bad = w.run(&["ledger", "run", "new", "r2", "--steps", "bogus"]);
    assert_eq!(bad.code, 1);
    assert!(bad.err.starts_with("horch: "), "{}", bad.err);
}

pub(super) fn assert_fresh_run(w: &World) {
    assert_eq!(w.ok(&["ledger", "status"]), "No runs.\n");
    assert_eq!(
        json(&w.ok(&["ledger", "status", "--json"])),
        serde_json::json!({ "runs": [] })
    );
    assert_eq!(w.ok(&["ledger", "run", "list"]), "No runs.\n");
    assert_eq!(w.ok(&["ledger", "run", "list", "--json"]), "[]\n");
    w.ok(&["ledger", "run", "new", "r1", "--steps", "check,land"]);
    assert_eq!(
        w.ok(&["ledger", "status"]),
        "Run r1 (active). Branch: fleet/r1 -> main. PR: none.\nRemote: none (local only).\nOrchestrator: none, because the run has no workspace. Its notices wait. Take the run: horch ledger run claim r1\nNo tasks.\n0 tasks: 0 done, 0 running, 0 landing, 0 queued, 0 cancelled. Complete.\n"
    );
    assert_eq!(
        w.ok(&["ledger", "plan-workers"]),
        "No task can start now. Spawn no worker.\n"
    );
}

pub(super) fn assert_run_close(w: &World) {
    let close = w.run(&["ledger", "run", "close"]);
    assert_eq!(close.code, 1);
    assert!(
        close
            .err
            .starts_with("horch: run r1 still has open work: T-1 (queued), T-2 (queued)."),
        "{}",
        close.err
    );
    assert_eq!(
        w.ok(&["ledger", "run", "close", "--abandon", "gone"]),
        "T-1 cancelled.\nT-2 cancelled.\nRun r1 closed as abandoned.\n"
    );
    let line = w.ok(&["ledger", "run", "list"]);
    assert!(
        line.starts_with("r1 abandoned fleet/r1 -> main ("),
        "{line}"
    );
    assert!(w
        .ok(&["ledger", "status", "--run", "r1"])
        .ends_with("2 tasks: 0 done, 0 running, 0 landing, 0 queued, 2 cancelled. Complete.\n"));
}
