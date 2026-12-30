use std::path::PathBuf;

use horch_core::messaging::mail::Mail;
use horch_e2e::harness::Harness;

use super::support::*;

const REPORTER: &str = "opus-1";

fn run_with_a_reporter_in_a_pane() -> (Harness, String) {
    let mut h = finish_world("tl-debug");
    h.set("HORCH_WORKSPACE_ID", "w1");
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let o = create
        .args(["workspace", "create", "--label", "reporter"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let mailbox = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mailbox).unwrap();
    std::fs::write(mailbox.join(format!("{REPORTER}.id")), "w1:p1").unwrap();
    let new_run = [
        "ledger",
        "run",
        "new",
        "alpha",
        "--steps",
        "check,land",
        "--check",
        "true",
    ];
    ok(&h, &new_run);
    queue(&h, "01-a", "opus", &[]);
    let hire = [
        "ledger",
        "worker",
        "new",
        "--persona",
        "opus",
        "--role",
        REPORTER,
    ];
    let reporter = ok(&h, &hire).trim().to_string();
    (h, reporter)
}

fn commit_own_work(h: &Harness, reporter: &str) {
    ok_as(h, reporter, &["ledger", "claim"]);
    let made = ok_as(h, reporter, &["ledger", "worktree", "new", "feat"]);
    let path = made.lines().find_map(|l| l.strip_prefix("path: ")).unwrap();
    commit_file(h, &PathBuf::from(path), "feature.txt");
}

fn report_the_error(h: &Harness, reporter: &str) -> String {
    let log = h.root.join("error.log");
    std::fs::write(&log, "cargo test\npanicked at parse.rs:7\n").unwrap();
    let log = log.to_string_lossy();
    let args = [
        "ledger",
        "debug",
        "parser panics",
        "--evidence",
        &log,
        "--blocks-me",
    ];
    ok_as(h, reporter, &args)
}

fn land_the_fix(h: &Harness) -> String {
    let (debugger, _) = claim_and_commit(h, "debugger", "fix", "fix.txt");
    let (code, report) = finish_json(h, &debugger);
    assert_eq!(code, Some(0), "{report}");
    ok_as(h, &debugger, &["ledger", "done", "the parser was wrong"]);
    rev(h, "fleet/alpha")
}

fn mail_of_the_reporter(h: &Harness) -> Vec<String> {
    let pending = Mail::to_role(&h.state, "w1", REPORTER).pending().unwrap();
    pending.into_iter().map(|m| m.text).collect()
}

#[test]
fn a_debugger_lands_the_fix_of_a_reported_error_and_the_reporter_finishes_its_own_task() {
    let (h, reporter) = run_with_a_reporter_in_a_pane();
    commit_own_work(&h, &reporter);

    let queued = report_the_error(&h, &reporter);
    assert!(queued.contains("T-2 queued for debugger"), "{queued}");
    assert!(plan_line(&h).contains("debugger"), "{}", plan_line(&h));
    assert_eq!(worker_status(&h, &reporter).0, "working");

    let (code, waits) = finish_json(&h, &reporter);
    assert_eq!(code, Some(1), "{waits}");
    assert_eq!(step_of(&waits, "land").1, "waits for a fix", "{waits}");
    assert_eq!(mail_of_the_reporter(&h), Vec::<String>::new());

    let fix = land_the_fix(&h);
    let mail = mail_of_the_reporter(&h);
    assert_eq!(mail.len(), 1, "{mail:?}");
    assert!(mail[0].contains("NOTE: T-2 is done"), "{mail:?}");
    assert!(mail[0].contains(&fix), "{fix}: {mail:?}");

    let (code, landed) = finish_json(&h, &reporter);
    assert_eq!(code, Some(0), "{landed}");
    ok_as(&h, &reporter, &["ledger", "done", "the feature works"]);
    assert_eq!(worker_status(&h, &reporter).0, "done");
    let files = git_in(
        &h,
        &h.project.clone(),
        &["ls-tree", "--name-only", "fleet/alpha"],
    );
    for file in ["feature.txt", "fix.txt"] {
        assert!(files.lines().any(|f| f == file), "{file}: {files}");
    }
}
