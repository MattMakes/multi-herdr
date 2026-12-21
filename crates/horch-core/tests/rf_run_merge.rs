use horch_core::taskledger::run_merge::{
    evaluate_conditions, CiCheck, MergeCheckInput, PullRequest,
};
use horch_core::taskledger::runs::Gate;

const TIP: &str = "aaaa1111";

fn gate(tip: &str, exit_code: Option<i64>) -> Gate {
    Gate {
        gate_id: 1,
        run_id: "r1".into(),
        tip_sha: tip.into(),
        command: "cargo test".into(),
        exit_code,
        log_path: None,
        started_at: "2026-12-20T10:00:00Z".into(),
        ended_at: None,
    }
}

fn check_run(status: &str, conclusion: &str) -> CiCheck {
    CiCheck {
        name: Some("build".into()),
        status: Some(status.into()),
        conclusion: Some(conclusion.into()),
        ..Default::default()
    }
}

fn commit_status(state: &str) -> CiCheck {
    CiCheck {
        context: Some("deploy".into()),
        state: Some(state.into()),
        ..Default::default()
    }
}

fn open_pr() -> PullRequest {
    PullRequest {
        head_ref_oid: TIP.into(),
        state: "OPEN".into(),
        is_draft: false,
        mergeable: "MERGEABLE".into(),
        merge_state_status: "CLEAN".into(),
        status_check_rollup: Some(vec![check_run("COMPLETED", "SUCCESS")]),
    }
}

fn all_true() -> MergeCheckInput {
    MergeCheckInput {
        pr: Ok(open_pr()),
        run_tip: Ok(TIP.into()),
        gate: Some(gate(TIP, Some(0))),
        open_questions: Vec::new(),
        open_work: Vec::new(),
        open_findings: Vec::new(),
    }
}

fn with_pr(change: impl FnOnce(&mut PullRequest)) -> MergeCheckInput {
    let mut pr = open_pr();
    change(&mut pr);
    MergeCheckInput {
        pr: Ok(pr),
        ..all_true()
    }
}

fn with_checks(checks: Option<Vec<CiCheck>>) -> MergeCheckInput {
    with_pr(|pr| pr.status_check_rollup = checks)
}

fn falses(input: &MergeCheckInput) -> Vec<(&'static str, String)> {
    evaluate_conditions(input)
        .conditions
        .into_iter()
        .filter(|c| !c.ok)
        .map(|c| (c.name, c.detail))
        .collect()
}

#[track_caller]
fn assert_only_false(input: &MergeCheckInput, name: &str, detail: &str) {
    let found = falses(input);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, name);
    assert!(found[0].1.contains(detail), "{detail}: {found:?}");
    assert!(!evaluate_conditions(input).ready());
}

#[test]
fn a_run_with_nothing_open_is_ready_and_reports_6_conditions_in_order() {
    let report = evaluate_conditions(&all_true());
    assert!(report.ready());
    let names: Vec<&str> = report.conditions.iter().map(|c| c.name).collect();
    assert_eq!(
        names,
        [
            "run_gate_green",
            "ci_green",
            "pr_mergeable",
            "no_open_question",
            "no_held_task",
            "no_unanswered_important_finding"
        ]
    );
}

#[test]
fn the_run_gate_must_pass_on_the_exact_pr_tip() {
    for (gate, detail) in [
        (None, "no gate ran"),
        (Some(gate(TIP, Some(3))), "exit 3"),
        (Some(gate(TIP, None)), "exit none"),
        (Some(gate("bbbb2222", Some(0))), "bbbb2222"),
    ] {
        let input = MergeCheckInput { gate, ..all_true() };
        assert_only_false(&input, "run_gate_green", detail);
    }
    let moved = with_pr(|pr| pr.head_ref_oid = "cccc3333".into());
    assert_only_false(&moved, "run_gate_green", "cccc3333");
    let no_tip = MergeCheckInput {
        run_tip: Err("the run has no run branch".into()),
        ..all_true()
    };
    assert_only_false(&no_tip, "run_gate_green", "no run branch");
}

#[test]
fn a_pr_with_no_reported_check_is_not_green() {
    for checks in [None, Some(Vec::new())] {
        assert_only_false(
            &with_checks(checks),
            "ci_green",
            "no CI checks reported on PR tip; CI may not have started yet",
        );
    }
}

#[test]
fn neutral_and_skipped_checks_are_green() {
    let checks = vec![
        check_run("COMPLETED", "NEUTRAL"),
        check_run("COMPLETED", "SKIPPED"),
        commit_status("SUCCESS"),
    ];
    assert!(evaluate_conditions(&with_checks(Some(checks))).ready());
}

#[test]
fn one_check_that_is_not_green_makes_ci_not_green() {
    for (check, detail) in [
        (check_run("COMPLETED", "FAILURE"), "build: FAILURE"),
        (check_run("COMPLETED", "CANCELLED"), "build: CANCELLED"),
        (check_run("COMPLETED", "TIMED_OUT"), "build: TIMED_OUT"),
        (check_run("IN_PROGRESS", ""), "build: IN_PROGRESS"),
        (check_run("QUEUED", ""), "build: QUEUED"),
        (commit_status("PENDING"), "deploy: PENDING"),
        (commit_status("ERROR"), "deploy: ERROR"),
        (CiCheck::default(), "no result"),
    ] {
        let checks = vec![check_run("COMPLETED", "SUCCESS"), check];
        assert_only_false(&with_checks(Some(checks)), "ci_green", detail);
    }
}

type Change = fn(&mut PullRequest);

#[test]
fn a_pr_that_github_cannot_merge_blocks() {
    let cases: &[(Change, &str)] = &[
        (|pr| pr.state = "CLOSED".into(), "CLOSED"),
        (|pr| pr.state = "MERGED".into(), "MERGED"),
        (|pr| pr.is_draft = true, "draft"),
        (|pr| pr.mergeable = "CONFLICTING".into(), "CONFLICTING"),
        (|pr| pr.mergeable = "UNKNOWN".into(), "UNKNOWN"),
        (|pr| pr.merge_state_status = "DIRTY".into(), "DIRTY"),
        (|pr| pr.merge_state_status = "BLOCKED".into(), "BLOCKED"),
        (|pr| pr.merge_state_status = "BEHIND".into(), "BEHIND"),
    ];
    for (change, detail) in cases {
        assert_only_false(&with_pr(change), "pr_mergeable", detail);
    }
}

#[test]
fn a_pr_that_cannot_be_read_fails_the_3_conditions_that_need_it() {
    let input = MergeCheckInput {
        pr: Err("the run has no pull request".into()),
        ..all_true()
    };
    let found = falses(&input);
    let names: Vec<&str> = found.iter().map(|f| f.0).collect();
    assert_eq!(names, ["run_gate_green", "ci_green", "pr_mergeable"]);
    assert!(found.iter().all(|f| f.1.contains("no pull request")));
}

#[test]
fn an_open_question_a_held_task_and_an_open_finding_each_block_alone() {
    let question = MergeCheckInput {
        open_questions: vec!["#abcd1234 which?".into()],
        ..all_true()
    };
    assert_only_false(&question, "no_open_question", "#abcd1234");
    for hold in ["T-1 (held: operator: wait)", "T-2 (held: gate: ship?)"] {
        let held = MergeCheckInput {
            open_work: vec![hold.into()],
            ..all_true()
        };
        assert_only_false(&held, "no_held_task", hold);
    }
    let finding = MergeCheckInput {
        open_findings: vec!["T-1 F1 [Important]".into(), "T-2 F4 [Critical]".into()],
        ..all_true()
    };
    assert_only_false(&finding, "no_unanswered_important_finding", "F1");
    assert_only_false(&finding, "no_unanswered_important_finding", "F4");
}
