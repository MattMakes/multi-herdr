use std::path::Path;

use horch_core::taskledger::finish::{self, codesweep};
use horch_core::taskledger::model::StepName;
use horch_core::taskledger::tasks;

use super::{note, reviews, step, sweep_world, verdict, World, NONE};

fn reviews_in(w: &World, files: &[&str]) {
    for ((_, file), body) in reviews(w).iter().zip(files) {
        std::fs::write(file, body).unwrap();
    }
    w.store
        .conn()
        .execute("UPDATE tasks SET status = 'done' WHERE kind = 'review'", [])
        .unwrap();
}

#[test]
fn code_sweep_without_a_change_or_a_skill() {
    let mut w = sweep_world();
    let id = w.claimed("opus", |_| {});
    finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
    let r = w.finish(&id);
    assert_eq!(step(&r, "code-sweep").status, "not_applicable");
    assert_eq!(note(&r, "code-sweep"), "the branch changes no file");

    let mut w = World::new(&[StepName::CodeSweep], false);
    let (id, _) = w.task(None, "feature.txt");
    let r = w.finish(&id);
    assert_eq!(verdict(&r, "code-sweep"), "no skill");
    assert_eq!(
        note(&r, "code-sweep"),
        "the code-sweep skill was not found. Install the dev plugin's code-sweep skill, or set HORCH_CODE_SWEEP_DIR to its folder (the one that holds reviewers/)"
    );
}

#[test]
fn code_sweep_queues_a_round_then_waits_for_it() {
    let mut w = sweep_world();
    let (id, _) = w.task(None, "feature.txt");
    let r = w.finish(&id);
    assert_eq!(r.stopped_at.as_deref(), Some("code-sweep"));
    assert_eq!(step(&r, "code-sweep").status, "running");
    assert_eq!(verdict(&r, "code-sweep"), "waiting");
    assert_eq!(
        note(&r, "code-sweep"),
        "round 1: 3 reviewer tasks queued (T-2, T-3, T-4) for codex-reviewer. horch wakes the orchestrator to spawn them, and tells you when the reviews are in. End your turn now"
    );
    assert_eq!(r.queued_reviews.len(), 3);
    let files: Vec<String> = reviews(&w).into_iter().map(|(_, f)| f).collect();
    assert!(
        files[0].ends_with("round-1/bug-hunter-findings.md"),
        "{files:?}"
    );
    assert!(files[1].ends_with("round-1/clarity-checker-findings.md"));
    assert!(files[2].ends_with("round-1/structure-inspector-findings.md"));
    let r = w.finish(&id);
    assert_eq!(
        note(&r, "code-sweep"),
        "round 1: waiting for reviewer tasks T-2, T-3, T-4. End your turn; horch tells you when they are in"
    );
}

#[test]
fn code_sweep_passes_and_writes_the_merged_report() {
    let mut w = sweep_world();
    let (id, _) = w.task(None, "feature.txt");
    w.finish(&id);
    reviews_in(
        &w,
        &[
            NONE,
            "## Critical\n- none\n## Important\n- none\n## Minor\n- a.rs:1 name it\n",
            NONE,
        ],
    );
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(verdict(&r, "code-sweep"), "PASS");
    assert_eq!(note(&r, "code-sweep"), "round 1: PASS");
    let evidence = w.log(&id, "1-code-sweep-report.md");
    assert_eq!(
        std::fs::read_to_string(&evidence).unwrap(),
        "# Code sweep of T-1 (round 1)\n\nOverall verdict: PASS\n\n\
         | Reviewer | Verdict | Critical | Important | Minor |\n|---|---|---|---|---|\n\
         | bug-hunter | PASS | 0 | 0 | 0 |\n\
         | clarity-checker | PASS | 0 | 0 | 1 |\n\
         | structure-inspector | PASS | 0 | 0 | 0 |\n\
         \n## Critical\n\n## Important\n\n## Minor\n- F1 [clarity-checker] a.rs:1 name it\n"
    );
}

#[test]
fn code_sweep_fails_on_a_missing_findings_file() {
    let mut w = sweep_world();
    let (id, _) = w.task(None, "feature.txt");
    w.finish(&id);
    reviews_in(&w, &[NONE, "", "## Critical\n- a.rs:1 boom\n"]);
    let r = w.finish(&id);
    let evidence = w.log(&id, "1-code-sweep-report.md");
    assert_eq!(verdict(&r, "code-sweep"), "FAIL");
    assert_eq!(
        note(&r, "code-sweep"),
        format!(
            "a reviewer finished without a findings file; read {}. To review this tree again, run horch ledger finish --rereview",
            evidence.display()
        )
    );
    let report = std::fs::read_to_string(&evidence).unwrap();
    assert!(report.contains("Overall verdict: FAIL\n"), "{report}");
    assert!(
        report.contains("| clarity-checker | MISSING | 0 | 0 | 0 |"),
        "{report}"
    );
    assert!(
        report.contains("| structure-inspector | FAIL | 1 | 0 | 0 |"),
        "{report}"
    );
}

#[test]
fn code_sweep_fails_on_a_critical_finding_until_it_is_waived() {
    let mut w = sweep_world();
    let (id, _) = w.task(None, "feature.txt");
    w.finish(&id);
    reviews_in(
        &w,
        &[
            "## Critical\n- a.rs:1 boom\n## Important\n- a.rs:2 meh\n",
            NONE,
            NONE,
        ],
    );
    let r = w.finish(&id);
    let evidence = w.log(&id, "1-code-sweep-report.md");
    assert_eq!(verdict(&r, "code-sweep"), "FAIL");
    assert_eq!(
        note(&r, "code-sweep"),
        format!(
            "1 Critical findings (F1). Fix them, commit, and run finish again: the change is reviewed again. Report: {}",
            evidence.display()
        )
    );
    let task = tasks::get(w.store.conn(), &w.worktree().task_id.unwrap()).unwrap();
    codesweep::waive(&w.store, &w.tools.evidence_root, &task, "F1", "a test").unwrap();
    let r = w.finish(&id);
    assert_eq!(verdict(&r, "code-sweep"), "WARN");
    let answers = Path::new(&reviews(&w)[0].1).with_file_name("answers.md");
    assert_eq!(
        note(&r, "code-sweep"),
        format!(
            "1 Important findings without an answer (F2). Fix each one and commit (the change is reviewed again), or answer it in {} as `F<n>: <reason>`. Then run finish again. Report: {}",
            answers.display(),
            evidence.display()
        )
    );
    std::fs::write(&answers, "F2: the caller checks it\n").unwrap();
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(verdict(&r, "code-sweep"), "WARN");
    assert_eq!(note(&r, "code-sweep"), "round 1: WARN");
    let report = std::fs::read_to_string(&evidence).unwrap();
    assert!(report.contains("Overall verdict: WARN\n"), "{report}");
    assert!(
        report.contains("| bug-hunter | FAIL | 1 | 1 | 0 |"),
        "{report}"
    );
    assert!(
        report.contains(
            "\n## Critical\n- F1 [bug-hunter] a.rs:1 boom — waived by the orchestrator: a test\n"
        ),
        "{report}"
    );
    assert!(
        report.contains(
            "\n## Important\n- F2 [bug-hunter] a.rs:2 meh — answered: the caller checks it\n"
        ),
        "{report}"
    );
}
