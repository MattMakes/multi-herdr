use std::path::PathBuf;

use horch_e2e::harness::{wait_for, Harness};
use serde_json::Value;

use super::support::*;

const PERSONA: &str = "codex-terra";

fn run_with_a_spawned_worker_in_a_worktree(name: &str) -> (Harness, PathBuf) {
    let mut h = fleet(name, "exec,stay");
    h.set("HORCH_STOP_GRACE_MS", "2000");
    ok(
        &h,
        &[
            "ledger",
            "run",
            "new",
            "alpha",
            "--steps",
            "land,cleanup",
            "--heartbeat-every",
            "1",
        ],
    );
    queue(&h, "01-a", PERSONA, &[]);
    let spawned = h.run(&spawn_args("w1:p1", &[PERSONA]));
    assert!(spawned.status.success(), "{}", text(&spawned));
    let worker = spawned_worker(&h);
    wait_for("the agent PID", || {
        worker_json(&h, &worker)["agent_started"]
            .is_i64()
            .then_some(())
    });
    ok_as(&h, &worker, &["ledger", "claim"]);
    let made = ok_as(&h, &worker, &["ledger", "worktree", "new", "csv"]);
    let path = made.lines().find_map(|l| l.strip_prefix("path: ")).unwrap();
    (h, PathBuf::from(path))
}

fn spawned_worker(h: &Harness) -> String {
    let status = json_of(h, &["ledger", "status", "--json"]);
    let workers = status["workers"].as_array().unwrap();
    let worker = workers.iter().find(|w| w["worker"]["kind"] == "worker");
    worker.unwrap()["worker"]["worker_id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn finish_another_task(h: &Harness) {
    queue(h, "02-b", "opus", &["--check", "true"]);
    let (worker, _) = claim_and_commit(h, "opus", "other", "b.txt");
    let (code, report) = finish_json(h, &worker);
    assert_eq!(code, Some(0), "{report}");
    ok_as(h, &worker, &["ledger", "done", "b.txt is there"]);
}

fn unsettled(h: &Harness) -> Vec<Value> {
    json_of(h, &["ledger", "status", "--json"])["unsettled"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn a_run_settles_after_a_cancel_before_the_worker_made_anything() {
    let (h, path) = run_with_a_spawned_worker_in_a_worktree("tl-cancel-empty");
    assert!(path.is_dir());

    let said = ok(&h, &["ledger", "cancel", "T-1", "planned twice"]);
    finish_another_task(&h);

    assert_eq!(unsettled(&h), Vec::<Value>::new());
    assert!(!path.exists());
    let branches = git_in(&h, &h.project.clone(), &["branch", "--list", "*-T1-csv"]);
    assert_eq!(branches, "");
    let removed = format!("Removed the empty worktree {}", path.display());
    assert!(said.contains(&removed), "{said}");
    let events = json_of(&h, &["ledger", "events", "--json"]);
    let cleaned: Vec<&str> = events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "cleaned")
        .filter_map(|e| e["text"].as_str())
        .filter(|text| text.contains("T1-csv"))
        .collect();
    assert_eq!(cleaned.len(), 1, "{events}");
    assert!(cleaned[0].contains("no commit after its start"), "{events}");
}

#[test]
fn a_cancel_keeps_a_worktree_with_a_file_and_names_the_way_to_decide() {
    let (h, path) = run_with_a_spawned_worker_in_a_worktree("tl-cancel-work");
    std::fs::write(path.join("notes.txt"), "half an idea\n").unwrap();

    let said = ok(&h, &["ledger", "cancel", "T-1", "planned twice"]);

    assert!(path.join("notes.txt").exists());
    assert!(
        said.contains(&format!("{} stays", path.display())),
        "{said}"
    );
    assert!(said.contains("notes.txt"), "{said}");
    assert!(said.contains("horch worktree triage"), "{said}");
    assert_eq!(unsettled(&h).len(), 1);

    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let drop = [
        "ledger",
        "worktree",
        "drop",
        &name,
        "--reason",
        "not needed",
    ];
    for args in [&drop[..], &[&drop[..], &["--run", "alpha"]].concat()] {
        refused(&h.run(args), "T-1 was cancelled");
        refused(&h.run(args), "horch worktree triage apply");
    }
    assert!(path.join("notes.txt").exists());
}

#[test]
fn the_orchestrator_drops_an_open_worktree_of_its_run() {
    let h = world("tl-orch-drop");
    ok(&h, &["ledger", "run", "new", "alpha"]);
    queue(&h, "01-a", "opus", &[]);
    let worker = worker_new(&h, "opus");
    ok_as(&h, &worker, &["ledger", "claim"]);
    ok_as(&h, &worker, &["ledger", "worktree", "new", "feat"]);

    let said = ok(
        &h,
        &[
            "ledger",
            "worktree",
            "drop",
            "T1-feat",
            "--reason",
            "wrong base",
        ],
    );

    assert!(said.contains("(wrong base)"), "{said}");
    assert!(!h.project.join(".worktrees/T1-feat").exists());
}
