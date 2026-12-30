use std::path::{Path, PathBuf};

use horch_e2e::harness::{wait_for, Harness};
use serde_json::Value;

use super::support::*;

fn claimed_with_a_commit(name: &str) -> (Harness, String, PathBuf) {
    let h = finish_world(name);
    ok(
        &h,
        &["ledger", "run", "new", "alpha", "--steps", "code-sweep"],
    );
    let p = ticket(&h, "01-a", "# 01: Feature\n");
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &p.to_string_lossy(),
            "--primary",
            "opus",
        ],
    );
    let w = worker_new(&h, "opus");
    ok_as(&h, &w, &["ledger", "claim"]);
    let wt = ok_as(&h, &w, &["ledger", "worktree", "new", "f"]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    commit_text(&h, &path, "1\n");
    (h, w, path)
}

fn commit_text(h: &Harness, path: &Path, text: &str) {
    std::fs::write(path.join("a.txt"), text).unwrap();
    git_in(h, path, &["add", "a.txt"]);
    git_in(h, path, &["commit", "--quiet", "--no-gpg-sign", "-m", "a"]);
}

fn review_round(h: &Harness, w: &str, persona: &str, first: &str) {
    let (_, r) = finish_json(h, w);
    let n = r["queued_reviews"].as_array().unwrap().len();
    assert!(n > 0, "{r}");
    for i in 0..n {
        let rw = worker_new(h, persona);
        let c: Value =
            serde_json::from_str(&ok_as(h, &rw, &["ledger", "claim", "--json"])).unwrap();
        let findings = c["task"]["spec_ref"].as_str().unwrap();
        std::fs::write(findings, if i == 0 { first } else { CLEAN }).unwrap();
        ok_as(h, &rw, &["ledger", "done", "reviewed"]);
    }
}

fn assert_critical_blocks(h: &Harness, w: &str) {
    let (code, r) = finish_json(h, w);
    assert_eq!(code, Some(1));
    assert!(r["message"].as_str().unwrap().contains("Critical"), "{r}");
}

const DATA_LOSS: &str =
    "## Critical\n- a.txt:1 data loss. Fix: x\n## Important\n- none\n## Minor\n- none\n";
const FIXED_BUT_SLOW: &str = "## Critical\n- none\n## Important\n- a.txt:1 slow. Fix: cache\n## Minor\n- none\n## Answers\n- F1 fixed\n";

#[test]
fn a_critical_finding_fails_until_a_fix_is_reviewed_again() {
    let (h, w, path) = claimed_with_a_commit("tl-critical");
    review_round(&h, &w, "codex-reviewer", DATA_LOSS);
    assert_critical_blocks(&h, &w);

    commit_text(&h, &path, "2\n");
    review_round(&h, &w, "codex-reviewer-light", CLEAN);
    assert_critical_blocks(&h, &w);

    commit_text(&h, &path, "3\n");
    review_round(&h, &w, "codex-reviewer-light", FIXED_BUT_SLOW);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1), "an unanswered Important finding fails");
    let msg = r["message"].as_str().unwrap().to_string();
    let answers = msg
        .split_whitespace()
        .find(|t| t.ends_with("answers.md"))
        .expect("the message names the answers file")
        .to_string();
    std::fs::write(&answers, "F2: the input is 3 items at most\n").unwrap();
    let (code, r) = finish_json(&h, &w);
    assert_eq!(
        code,
        Some(0),
        "an answered Important finding passes on WARN: {r}"
    );
    assert_eq!(r["steps"][0]["verdict"], "WARN");
}

const SHELL_WORDS: &str = "## Critical\n- lib.rs:1 don't run `rm -rf $HOME` or \"$(touch hacked)\"; it's 100% wrong! Fix: '\\n' && quote it\n## Important\n- none\n## Minor\n- none\n";

fn claim_as(h: &Harness, persona: &str) -> (String, Value) {
    let worker = worker_new(h, persona);
    let claim = ok_as(h, &worker, &["ledger", "claim", "--json"]);
    let claim: Value = serde_json::from_str(&claim).unwrap();
    (worker, claim["task"].clone())
}

fn command_of_the_ticket(task: &Value) -> String {
    let ticket = std::fs::read_to_string(task["task_file"].as_str().unwrap()).unwrap();
    let start = ticket.find("horch ledger done --findings").unwrap();
    let end = ticket[start..].find("\nFINDINGS\n").unwrap();
    ticket[start..start + end].to_string() + "\nFINDINGS\n"
}

fn run_in_a_shell(h: &Harness, worker: &str, script: &str) -> std::process::Output {
    let horch = Harness::horch_bin();
    let mut shell = std::process::Command::new("/bin/sh");
    h.seal(&mut shell);
    shell
        .args(["-c", script])
        .env("PATH", horch.parent().unwrap())
        .env("HORCH_WORKER_ID", worker);
    shell.output().unwrap()
}

#[test]
fn a_reviewer_that_may_not_write_files_delivers_with_the_command_of_its_ticket() {
    let h = finish_world("tl-sweep-stdin");
    let (author, _) = claimed_with_commit(&h, "code-sweep", None, "lib.rs");
    let (_, r) = finish_json(&h, &author);
    let n = r["queued_reviews"].as_array().unwrap().len();
    let (reviewer, task) = claim_as(&h, "rust-reviewer");
    let claim = ok_as(&h, &reviewer, &["ledger", "claim"]);
    assert!(
        claim.contains("Deliver your findings as the ticket says."),
        "{claim}"
    );
    assert!(!claim.contains("Write your findings file"), "{claim}");
    let findings = PathBuf::from(task["spec_ref"].as_str().unwrap());
    let command = command_of_the_ticket(&task)
        .replace("<your findings in the form above>", SHELL_WORDS.trim_end());

    let lost = command.replace(
        "Critical <n>, Important <n>, Minor <n>",
        "Critical 2, Important 0, Minor 0",
    );
    let o = run_in_a_shell(&h, &reviewer, &lost);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("Look for a lost finding"), "{}", text(&o));
    assert!(!findings.exists());
    assert_eq!(worker_json(&h, &reviewer)["status"], "working");

    let whole = command.replace(
        "Critical <n>, Important <n>, Minor <n>",
        "Critical 1, Important 0, Minor 0",
    );
    let o = run_in_a_shell(&h, &reviewer, &whole);
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(std::fs::read_to_string(&findings).unwrap(), SHELL_WORDS);
    assert!(!h.project.join("hacked").exists());
    assert_eq!(worker_json(&h, &reviewer)["status"], "done");

    review_all(&h, n - 1, CLEAN);
    let (code, r) = finish_json(&h, &author);
    assert_eq!(code, Some(1), "{r}");
    let message = r["message"].as_str().unwrap();
    assert!(message.contains("1 Critical findings (F1)"), "{r}");
}

#[test]
fn a_failed_reviews_in_tell_wakes_the_orchestrator_once() {
    let h = finish_world("tl-reviews-in");
    ok(
        &h,
        &["ledger", "run", "new", "alpha", "--steps", "code-sweep"],
    );
    let p = ticket(&h, "01-a", "# 01: Feature\n");
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &p.to_string_lossy(),
            "--primary",
            "opus",
        ],
    );
    let w = ok(
        &h,
        &[
            "ledger",
            "worker",
            "new",
            "--persona",
            "opus",
            "--role",
            "opus-1",
        ],
    )
    .trim()
    .to_string();
    ok_as(&h, &w, &["ledger", "claim"]);
    let wt = ok_as(&h, &w, &["ledger", "worktree", "new", "f"]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    std::fs::write(path.join("a.txt"), "1\n").unwrap();
    git_in(&h, &path, &["add", "a.txt"]);
    git_in(
        &h,
        &path,
        &["commit", "--quiet", "--no-gpg-sign", "-m", "a"],
    );
    let (_, r) = finish_json(&h, &w);
    let n = r["queued_reviews"].as_array().unwrap().len();
    let last = review_all(
        &h,
        n,
        "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n",
    );
    let fallbacks = || {
        let events = json_of(&h, &["ledger", "events", "--json"]);
        events
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| {
                e["kind"] == "woke"
                    && e["text"].as_str().unwrap().contains(
                        "The reviews of T-1 are in. Make sure opus-1 runs horch ledger finish",
                    )
            })
            .count()
    };
    assert_eq!(fallbacks(), 1, "the orchestrator gets the missed tell");
    let mut cmd = h.horch(&["ledger", "done", "reviewed"]);
    cmd.env("HORCH_WORKER_ID", &last);
    cmd.output().unwrap();
    assert_eq!(fallbacks(), 1, "a retry does not send it again");
}

fn claimed_by_an_author_in_a_pane() -> (Harness, String, PathBuf) {
    let mut h = finish_world("tl-reviews-courier");
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_FAKE_SCENARIO", "fail_first_typing");
    h.set("HORCH_TEST_MAIL_REDELIVERY_MS", "50");
    h.set("HORCH_TEST_MAIL_POLL_MS", "10");
    let herdr = |args: &[&str]| {
        let mut cmd = std::process::Command::new(h.bin.join("herdr"));
        h.seal(&mut cmd);
        let o = cmd.args(args).output().unwrap();
        assert!(o.status.success(), "{}", text(&o));
    };
    herdr(&["workspace", "create", "--label", "author"]);
    herdr(&[
        "pane",
        "test-state",
        "w1:p1",
        "--status",
        "idle",
        "--agent",
        "claude",
    ]);
    let mailbox = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mailbox).unwrap();
    std::fs::write(mailbox.join("opus-1.id"), "w1:p1").unwrap();

    ok(
        &h,
        &["ledger", "run", "new", "alpha", "--steps", "code-sweep"],
    );
    let p = ticket(&h, "01-a", "# 01: Feature\n");
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &p.to_string_lossy(),
            "--primary",
            "opus",
        ],
    );
    let w = ok(
        &h,
        &[
            "ledger",
            "worker",
            "new",
            "--persona",
            "opus",
            "--role",
            "opus-1",
        ],
    )
    .trim()
    .to_string();
    ok_as(&h, &w, &["ledger", "claim"]);
    let wt = ok_as(&h, &w, &["ledger", "worktree", "new", "f"]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    (h, w, path)
}

#[test]
fn a_failed_reviews_in_push_is_redelivered_until_the_author_runs_finish() {
    use horch_core::messaging::mail::Mail;
    use horch_core::taskledger::{workers, Store};
    let (h, w, path) = claimed_by_an_author_in_a_pane();
    std::fs::write(path.join("a.txt"), "1\n").unwrap();
    git_in(&h, &path, &["add", "a.txt"]);
    git_in(
        &h,
        &path,
        &["commit", "--quiet", "--no-gpg-sign", "-m", "a"],
    );
    let (_, r) = finish_json(&h, &w);
    let n = r["queued_reviews"].as_array().unwrap().len();
    review_all(
        &h,
        n,
        "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n",
    );

    let mail = Mail::to_role(&h.state, "w1", "opus-1");
    let pending = mail.pending().unwrap();
    assert_eq!(pending.len(), 1, "{pending:?}");
    assert_eq!(
        pending[0].text,
        "[horch] NOTE: The reviews of T-1 are in. Run horch ledger finish."
    );
    let store = Store::open(&h.root.join("ledger.sqlite3")).unwrap();
    let waits = workers::waiting(store.conn(), &w).unwrap();
    assert!(
        waits
            .iter()
            .any(|wait| wait.kind == "reviewers" && wait.task_ids.is_empty()),
        "the author waits for finish: {waits:?}"
    );

    let reviews_in_prompts = || {
        h.calls_of("herdr")
            .iter()
            .filter(|c| {
                c["argv"][0] == "agent"
                    && c["argv"][1] == "prompt"
                    && c["argv"][2] == "w1:p1"
                    && c["argv"][3]
                        .as_str()
                        .is_some_and(|t| t.contains("The reviews of T-1 are in"))
            })
            .count()
    };
    wait_for("the courier's redelivery", || {
        (reviews_in_prompts() >= 2).then_some(())
    });

    finish_json(&h, &w);
    assert!(mail.pending().unwrap().is_empty(), "finish acknowledges");
    assert!(
        !workers::waiting(store.conn(), &w)
            .unwrap()
            .iter()
            .any(|wait| wait.kind == "reviewers"),
        "finish ends the wait"
    );
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .open(h.state.join("mail/w1/courier.lock"))
        .unwrap();
    wait_for("the courier to exit", || lock.try_lock().ok());
    let after = reviews_in_prompts();
    let _ = lock.unlock();
    finish_json(&h, &w);
    assert_eq!(reviews_in_prompts(), after, "the line stops after finish");
}

fn sweep_world(h: &Harness) -> (String, PathBuf) {
    claimed_with_commit(h, "code-sweep", None, "a.txt")
}

fn reviews(h: &Harness) -> Vec<(String, String, String)> {
    let st = json_of(h, &["ledger", "status", "--json"]);
    st["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["task"])
        .filter(|t| t["kind"] == "review")
        .map(|t| {
            (
                format!("T-{}", t["seq"]),
                t["status"].as_str().unwrap().to_string(),
                t["claimable_by"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect()
}

#[test]
fn a_reviewer_that_cannot_run_hands_the_round_to_its_fallback() {
    let mut h = finish_world("tl-sweep-down");
    h.set("HORCH_CODEX_BIN", h.root.join("no-codex").to_string_lossy());
    let (w, _) = sweep_world(&h);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    let msg = r["message"].as_str().unwrap();
    assert!(msg.contains("codex-reviewer cannot run here"), "{msg}");
    assert!(
        msg.contains("the reviews go to architect-reviewer"),
        "{msg}"
    );
    let all = reviews(&h);
    assert!(!all.is_empty());
    assert!(
        all.iter().all(|(_, _, p)| p == "architect-reviewer"),
        "{all:?}"
    );
}

#[test]
fn a_queued_review_moves_to_its_fallback_persona() {
    let h = finish_world("tl-sweep-fallback");
    let (w, _) = sweep_world(&h);
    finish_json(&h, &w);
    let (first, _, persona) = reviews(&h)[0].clone();
    assert_eq!(persona, "codex-reviewer");
    ok(&h, &["ledger", "fallback", &first, "codex quota spent"]);
    let after = reviews(&h);
    assert_eq!(after[0].2, "architect-reviewer", "{after:?}");
}

#[test]
fn a_cancelled_review_is_queued_again_and_the_sweep_then_passes() {
    let h = finish_world("tl-sweep-cancel");
    let (w, _) = sweep_world(&h);
    let (_, r) = finish_json(&h, &w);
    let n = r["queued_reviews"].as_array().unwrap().len();
    let (first, _, _) = reviews(&h)[0].clone();
    ok(
        &h,
        &["ledger", "cancel", &first, "the reviewer cannot start"],
    );
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert_eq!(
        step_of(&r, "code-sweep").0,
        "running",
        "the step waits: {r}"
    );
    assert!(
        r["message"]
            .as_str()
            .unwrap()
            .contains("1 cancelled reviews are queued again"),
        "{r}"
    );
    let all = reviews(&h);
    assert_eq!(all.len(), n + 1, "1 new review task: {all:?}");
    assert_eq!(all.iter().filter(|r| r.1 == "queued").count(), n, "{all:?}");
    review_all(&h, n, CLEAN);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    assert_eq!(step_of(&r, "code-sweep"), ("passed".into(), "PASS".into()));
}

#[test]
fn only_the_orchestrator_waives_a_critical_finding() {
    let h = finish_world("tl-sweep-waive");
    let (w, _) = sweep_world(&h);
    let (_, r) = finish_json(&h, &w);
    let n = r["queued_reviews"].as_array().unwrap().len();
    review_all(&h, 1, "## Critical\n- a.txt:1 SQL injection. Fix: bind it\n## Important\n- none\n## Minor\n- none\n");
    review_all(&h, n - 1, CLEAN);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1), "{r}");
    assert!(
        r["message"]
            .as_str()
            .unwrap()
            .contains("1 Critical findings (F1)"),
        "{r}"
    );

    let o = as_worker(&h, &w, &["ledger", "waive", "T-1", "F1", "it is mine"]);
    assert!(
        !o.status.success(),
        "the author may not waive: {}",
        text(&o)
    );
    assert!(text(&o).contains("only the orchestrator"), "{}", text(&o));
    ok(
        &h,
        &[
            "ledger",
            "waive",
            "T-1",
            "F1",
            "the query binds its parameters",
        ],
    );

    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    let steps = &r["steps"].as_array().unwrap();
    let ev = steps[0]["evidence_path"].as_str().unwrap();
    let report = std::fs::read_to_string(ev).unwrap();
    assert!(
        report.contains("F1 [")
            && report.contains("waived by the orchestrator: the query binds its parameters"),
        "{report}"
    );
}

#[test]
fn a_new_tree_supersedes_the_open_reviews_of_the_old_round() {
    let h = finish_world("tl-sweep-supersede");
    let (w, path) = sweep_world(&h);
    let (_, r) = finish_json(&h, &w);
    let n = r["queued_reviews"].as_array().unwrap().len();
    let rw = worker_new(&h, "codex-reviewer");
    ok_as(&h, &rw, &["ledger", "claim"]);
    commit_file(&h, &path, "b.txt");
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert!(r["message"].as_str().unwrap().contains("round 2"), "{r}");
    assert_eq!(
        worker_json(&h, &rw)["status"],
        "stopped",
        "its review is superseded"
    );
    let all = reviews(&h);
    let (old, new) = all.split_at(n);
    assert!(
        !old.is_empty() && old.iter().all(|r| r.1 == "cancelled"),
        "round 1 is cancelled: {all:?}"
    );
    assert!(
        !new.is_empty() && new.iter().all(|r| r.1 == "queued"),
        "round 2 is queued: {all:?}"
    );
    finish_json(&h, &w);
    assert_eq!(reviews(&h).len(), all.len(), "{:?}", reviews(&h));
}

#[test]
fn a_replacement_with_the_same_tree_reuses_the_finished_round() {
    let h = finish_world("tl-sweep-replace");
    let (w1, _) = sweep_world(&h);
    let (_, r) = finish_json(&h, &w1);
    let n = r["queued_reviews"].as_array().unwrap().len();
    review_all(&h, n, CLEAN);
    ok(&h, &["ledger", "stop", &w1, "reaped in the test"]);
    let w2 = ok(
        &h,
        &[
            "ledger",
            "worker",
            "new",
            "--persona",
            "opus",
            "--replaces",
            &w1,
        ],
    )
    .trim()
    .to_string();
    ok_as(&h, &w2, &["ledger", "claim"]);
    let (code, r) = finish_json(&h, &w2);
    assert_eq!(code, Some(0), "{r}");
    assert_eq!(reviews(&h).len(), n, "no new review task");
}

#[test]
fn a_missing_reviewer_prompt_queues_no_review() {
    let h = finish_world("tl-sweep-noprompt");
    std::fs::remove_file(h.root.join("code-sweep/reviewers/clarity-checker.md")).unwrap();
    let (w, _) = sweep_world(&h);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert!(
        r["message"].as_str().unwrap().contains("clarity-checker"),
        "{r}"
    );
    assert!(reviews(&h).is_empty(), "{:?}", reviews(&h));
}

#[test]
fn finish_finds_the_code_sweep_skill_in_the_skill_store() {
    let mut h = finish_world("tl-sweep-store");
    let data = h.root.join("data");
    let skill = data.join("skills/code-sweep/local+b9691d7496c9");
    std::fs::create_dir_all(skill.join("reviewers")).unwrap();
    std::fs::write(skill.join("SKILL.md"), "# code-sweep\n").unwrap();
    for entry in std::fs::read_dir(h.root.join("code-sweep/reviewers")).unwrap() {
        let p = entry.unwrap().path();
        std::fs::copy(&p, skill.join("reviewers").join(p.file_name().unwrap())).unwrap();
    }
    h.set("HORCH_DATA_DIR", data.to_string_lossy());
    h.set("HORCH_CODE_SWEEP_DIR", "");
    let (w, _) = sweep_world(&h);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert_eq!(
        step_of(&r, "code-sweep").0,
        "running",
        "reviews are queued: {r}"
    );
    let ticket = std::fs::read_to_string(
        json_of(&h, &["ledger", "status", "--json"])["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["task"]["kind"] == "review")
            .unwrap()["task"]["task_file"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert!(
        ticket.contains("You are bug-hunter."),
        "the store prompt: {ticket}"
    );
}

#[test]
fn finish_finds_the_code_sweep_skill_in_the_plugins_of_the_home() {
    let mut h = finish_world("tl-sweep-plugins");
    let plugins = h.home.join(".claude/plugins");
    std::fs::create_dir_all(plugins.join("aa-decoy/code-sweep")).unwrap();
    let skill = plugins.join("zz/code-sweep");
    std::fs::create_dir_all(skill.join("reviewers")).unwrap();
    for entry in std::fs::read_dir(h.root.join("code-sweep/reviewers")).unwrap() {
        let p = entry.unwrap().path();
        std::fs::copy(&p, skill.join("reviewers").join(p.file_name().unwrap())).unwrap();
    }
    h.set("HORCH_DATA_DIR", h.root.join("data").to_string_lossy());
    h.set("HORCH_CODE_SWEEP_DIR", "");
    let (w, _) = sweep_world(&h);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert_eq!(
        step_of(&r, "code-sweep").0,
        "running",
        "reviews are queued: {r}"
    );
    let ticket = std::fs::read_to_string(
        json_of(&h, &["ledger", "status", "--json"])["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["task"]["kind"] == "review")
            .unwrap()["task"]["task_file"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert!(
        ticket.contains("You are bug-hunter."),
        "the plugin prompt: {ticket}"
    );
}

fn finish_1_that_waits_for_its_review(name: &str, runs: &Path) -> (Harness, String) {
    let h = finish_world(name);
    let steps = "check,code-sweep,recheck,land";
    let check = format!("echo run >> '{}'", runs.display());
    let (w, _) = claimed_with_commit(&h, steps, Some(&check), "a.txt");
    let (_, r) = finish_json(&h, &w);
    let n = r["queued_reviews"].as_array().unwrap().len();
    assert!(n > 0, "{r}");
    review_all(&h, n, CLEAN);
    (h, w)
}

#[test]
fn the_finish_after_a_review_takes_the_check_that_passed_before_it() {
    let tmp = tempfile::tempdir().unwrap();
    let runs = tmp.path().join("runs");
    let (h, w) = finish_1_that_waits_for_its_review("tl-review-check", &runs);

    let (code, r) = finish_json(&h, &w);

    assert_eq!(code, Some(0), "{r}");
    assert_eq!(std::fs::read_to_string(runs).unwrap(), "run\n");
}

#[test]
fn the_finish_after_a_review_runs_the_check_again_with_another_path() {
    let tmp = tempfile::tempdir().unwrap();
    let runs = tmp.path().join("runs");
    let (h, w) = finish_1_that_waits_for_its_review("tl-review-path", &runs);
    let mut finish = h.horch(&["ledger", "finish", "--json"]);
    let path = format!("{}:{}", h.bin.display(), tmp.path().display());

    let o = finish.env("HORCH_WORKER_ID", &w).env("PATH", path).output();

    let o = o.unwrap();
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(std::fs::read_to_string(runs).unwrap(), "run\nrun\n");
}
