use std::cell::RefCell;

use super::*;
use crate::workspace::testing::FakeWorkspace;

struct ClaimSteps {
    open: RefCell<Result<Vec<ClaimLine>, String>>,
    marked_unlanded: RefCell<Vec<String>>,
    marked_done: RefCell<Vec<String>>,
    reports: RefCell<Vec<String>>,
    unregistered: RefCell<Result<Vec<String>, String>>,
    recorded: Result<bool, String>,
    fail_report: bool,
    report_failures: RefCell<Vec<String>>,
    push_misses: Option<String>,
    queued: RefCell<Vec<String>>,
    order: RefCell<Vec<&'static str>>,
    fail_mark_done: bool,
}

impl Default for ClaimSteps {
    fn default() -> Self {
        Self {
            open: RefCell::new(Ok(Vec::new())),
            marked_unlanded: RefCell::new(Vec::new()),
            marked_done: RefCell::new(Vec::new()),
            reports: RefCell::new(Vec::new()),
            unregistered: RefCell::new(Ok(Vec::new())),
            recorded: Ok(false),
            fail_report: false,
            report_failures: RefCell::new(Vec::new()),
            push_misses: None,
            queued: RefCell::new(Vec::new()),
            order: RefCell::new(Vec::new()),
            fail_mark_done: false,
        }
    }
}

impl ClaimSteps {
    fn with_claim() -> Self {
        Self {
            open: RefCell::new(Ok(vec![ClaimLine {
                branch: "wt/sonnet-1-unit".into(),
                short_sha: "abc1234".into(),
                ahead: 2,
                base: "main".into(),
                path: PathBuf::from("/repo/.worktrees/sonnet-1-unit"),
            }])),
            ..Self::default()
        }
    }
}

impl DoneSteps for ClaimSteps {
    fn open_claims(&self, _: &str) -> Result<Vec<ClaimLine>> {
        self.open.borrow().clone().map_err(anyhow::Error::msg)
    }

    fn mark_unlanded(&self, _: &str, reason: &str) -> Result<Vec<ClaimLine>> {
        self.marked_unlanded.borrow_mut().push(reason.into());
        self.open_claims("r1")
    }

    fn unregistered(&self) -> Result<Vec<String>> {
        self.unregistered
            .borrow()
            .clone()
            .map_err(anyhow::Error::msg)
    }

    fn mark_done(&self, _: &str, summary: &str) -> Result<()> {
        self.marked_done.borrow_mut().push(summary.into());
        self.order.borrow_mut().push("mark_done");
        if self.fail_mark_done {
            bail!("the ledger is locked");
        }
        Ok(())
    }

    fn queue_report(&self, line: &str) -> Result<()> {
        self.reports.borrow_mut().push(line.into());
        if self.fail_report {
            bail!("channel relay refused");
        }
        Ok(())
    }

    fn recorded(&self, _: &str) -> Result<bool> {
        self.recorded.clone().map_err(anyhow::Error::msg)
    }

    fn report_failed(&self, _: &str, error: &str) {
        self.report_failures.borrow_mut().push(error.into());
    }

    fn after_mark_done(&self) {
        self.order.borrow_mut().push("after_mark_done");
    }

    fn push_report(&self) -> ReportStatus {
        self.order.borrow_mut().push("push");
        match &self.push_misses {
            Some(cause) => ReportStatus::Queued(cause.clone()),
            None => ReportStatus::Delivered,
        }
    }

    fn report_queued(&self, _: &str, error: &str) {
        self.queued.borrow_mut().push(error.into());
    }

    fn unregister(&self, _: &str, _: &str) {
        self.order.borrow_mut().push("unregister");
    }
    fn settle(&self, _: &str) {}
    fn close_failed(&self, _: &str, _: &anyhow::Error) {
        self.order.borrow_mut().push("close_failed");
    }
}

fn claim_request<'a>(pane: &'a str, unlanded: Option<&'a str>) -> DoneRequest<'a> {
    DoneRequest {
        record_id: "r1",
        role: "sonnet-1",
        pane,
        workspace: None,
        summary: "finished",
        report_to: ReportTarget::Orchestrator,
        unlanded,
    }
}

#[test]
fn arc_31_done_refuses_with_an_open_claim() {
    let ws = FakeWorkspace::new();
    let steps = ClaimSteps::with_claim();
    let error = done(&ws, &steps, &claim_request("p1", None)).unwrap_err();
    let text = error.to_string();
    assert!(text.contains("wt/sonnet-1-unit at abc1234"), "{text}");
    assert!(text.contains("Run: horch worktree land"), "{text}");
    assert!(
        text.contains("horch done --unlanded \"<reason>\" \"<summary>\""),
        "{text}"
    );
    assert!(steps.marked_done.borrow().is_empty());
    assert!(steps.reports.borrow().is_empty());
}

#[test]
fn arc_31_done_unlanded_marks_and_reports_one_line() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = ClaimSteps::with_claim();
    done(&ws, &steps, &claim_request(&pane, Some("cannot rebase"))).unwrap();
    assert_eq!(&*steps.marked_unlanded.borrow(), &["cannot rebase"]);
    let reports = steps.reports.borrow();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].lines().count(), 1);
    assert!(reports[0].contains(" | UNLANDED: wt/sonnet-1-unit at abc1234 (2 commits ahead of main), worktree /repo/.worktrees/sonnet-1-unit: cannot rebase"));
}

#[test]
fn arc_31_done_without_claims_is_unchanged() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = ClaimSteps::default();
    done(&ws, &steps, &claim_request(&pane, None)).unwrap();
    assert_eq!(&*steps.marked_done.borrow(), &["finished"]);
    assert_eq!(&*steps.reports.borrow(), &["[sonnet-1] DONE: finished"]);
}

#[test]
fn w2_failed_report_leaves_the_claim_open_for_the_retry() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = ClaimSteps {
        fail_report: true,
        ..ClaimSteps::with_claim()
    };
    let error = done(&ws, &steps, &claim_request(&pane, Some("cannot rebase"))).unwrap_err();
    assert!(
        format!("{error:#}").contains("This pane stays open. The record is not done."),
        "{error:#}"
    );
    assert!(
        format!("{error:#}").ends_with("The cause: channel relay refused"),
        "{error:#}"
    );
    assert!(steps.marked_unlanded.borrow().is_empty());
    assert!(steps.marked_done.borrow().is_empty());
    assert_eq!(steps.report_failures.borrow().len(), 1);
    assert!(steps.report_failures.borrow()[0].contains("channel relay refused"));
    assert_eq!(ws.pane_ids(), vec![pane.clone()], "the pane stays open");

    let retry = ClaimSteps::with_claim();
    done(&ws, &retry, &claim_request(&pane, Some("cannot rebase"))).unwrap();
    assert_eq!(&*retry.reports.borrow(), &*steps.reports.borrow());
    assert_eq!(&*retry.marked_unlanded.borrow(), &["cannot rebase"]);
    assert_eq!(retry.marked_done.borrow().len(), 1);
    assert!(ws.pane_ids().is_empty(), "the retry closes the pane");
}

#[test]
fn done_marks_the_record_before_the_push() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = ClaimSteps {
        push_misses: Some("the push budget ran out".into()),
        ..ClaimSteps::default()
    };
    done(&ws, &steps, &claim_request(&pane, None)).unwrap();
    assert_eq!(
        &*steps.order.borrow(),
        &["mark_done", "after_mark_done", "push", "unregister"]
    );
    assert_eq!(&*steps.queued.borrow(), &["the push budget ran out"]);
    assert!(ws.pane_ids().is_empty(), "the pane is closed");
}

#[test]
fn done_pushes_between_the_record_and_the_close() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = ClaimSteps::default();
    done(&ws, &steps, &claim_request(&pane, None)).unwrap();
    assert_eq!(
        &*steps.order.borrow(),
        &["mark_done", "after_mark_done", "push", "unregister"]
    );

    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let silent = ClaimSteps::default();
    let req = DoneRequest {
        report_to: ReportTarget::None,
        ..claim_request(&pane, None)
    };
    done(&ws, &silent, &req).unwrap();
    assert_eq!(
        &*silent.order.borrow(),
        &["mark_done", "after_mark_done", "unregister"]
    );
}

#[test]
fn done_stops_before_the_push_when_the_record_is_not_written() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = ClaimSteps {
        fail_mark_done: true,
        ..ClaimSteps::default()
    };
    let error = done(&ws, &steps, &claim_request(&pane, None)).unwrap_err();
    assert_eq!(error.to_string(), "the ledger is locked");
    assert_eq!(steps.reports.borrow().len(), 1, "the report is queued");
    assert_eq!(&*steps.order.borrow(), &["mark_done"], "no push, no close");
    assert_eq!(ws.pane_ids(), vec![pane], "the pane stays open");
}

#[test]
fn done_does_not_push_a_report_that_failed() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = ClaimSteps {
        fail_report: true,
        ..ClaimSteps::default()
    };
    done(&ws, &steps, &claim_request(&pane, None)).unwrap_err();
    assert!(steps.order.borrow().is_empty(), "no mark, no push");
}

#[test]
fn w2_done_retry_after_a_recorded_done_only_closes() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = ClaimSteps {
        recorded: Ok(true),
        ..ClaimSteps::default()
    };
    done(&ws, &steps, &claim_request(&pane, None)).unwrap();
    assert!(steps.reports.borrow().is_empty());
    assert!(steps.marked_done.borrow().is_empty());
    assert!(ws.pane_ids().is_empty(), "the pane is closed");
}

#[test]
fn done_queues_the_report_when_the_session_records_cannot_be_read() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = ClaimSteps {
        recorded: Err("the ledger is unreadable".into()),
        fail_mark_done: true,
        ..ClaimSteps::default()
    };
    let error = done(&ws, &steps, &claim_request(&pane, None)).unwrap_err();
    assert_eq!(
        steps.reports.borrow().as_slice(),
        ["[sonnet-1] DONE: finished"]
    );
    assert_eq!(error.to_string(), "the ledger is locked");
    assert_eq!(ws.pane_ids(), [pane], "the pane stays open");
}

#[test]
fn arc_31_done_refuses_when_claims_cannot_be_read() {
    let ws = FakeWorkspace::new();
    let steps = ClaimSteps {
        open: RefCell::new(Err("registry is unreadable".into())),
        ..ClaimSteps::default()
    };
    let error = done(&ws, &steps, &claim_request("p1", None)).unwrap_err();
    assert_eq!(error.to_string(), "registry is unreadable");
    assert!(steps.marked_done.borrow().is_empty());
    assert!(steps.reports.borrow().is_empty());
}

#[test]
fn arc_31_done_reports_unregistered_worktrees() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = ClaimSteps {
        unregistered: RefCell::new(Ok(vec![
            "/repo/.worktrees/manual branch manual ahead 1 dirty 0".into(),
        ])),
        ..ClaimSteps::default()
    };
    done(&ws, &steps, &claim_request(&pane, None)).unwrap();
    assert!(steps.reports.borrow()[0]
        .contains(" | UNREGISTERED: /repo/.worktrees/manual branch manual ahead 1 dirty 0"));
}

struct ClosedElsewhere<'a> {
    ws: &'a FakeWorkspace,
    pane: String,
}

impl DoneSteps for ClosedElsewhere<'_> {
    fn mark_done(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }
    fn queue_report(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn unregister(&self, _: &str, _: &str) {}
    fn settle(&self, _: &str) {
        if !self.pane.is_empty() {
            self.ws.pane_close(&self.pane).unwrap();
        }
    }
}

#[test]
fn done_close_is_idempotent() {
    fn request(pane: &str) -> DoneRequest<'_> {
        DoneRequest {
            record_id: "r1",
            role: "candidate-A",
            pane,
            workspace: None,
            summary: "finished",
            report_to: ReportTarget::None,
            unlanded: None,
        }
    }
    fn one_pane() -> (FakeWorkspace, String) {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        (ws, pane)
    }

    let (ws, pane) = one_pane();
    let steps = ClosedElsewhere {
        ws: &ws,
        pane: pane.clone(),
    };
    done(&ws, &steps, &request(&pane)).expect("the pane is gone, so it is closed");
    assert!(ws.pane_ids().is_empty());

    let (ws, pane) = one_pane();
    let steps = ClosedElsewhere {
        ws: &ws,
        pane: String::new(),
    };
    ws.fail_next("pane_close", "herdr is down");
    let err = done(&ws, &steps, &request(&pane)).unwrap_err();
    assert!(err.to_string().contains("herdr is down"), "{err}");
    assert_eq!(ws.pane_ids(), [pane]);
}

struct UnregisterFails {
    ran: RefCell<Vec<String>>,
}

impl DoneSteps for UnregisterFails {
    fn mark_done(&self, _: &str, _: &str) -> Result<()> {
        self.ran.borrow_mut().push("mark_done".into());
        Ok(())
    }
    fn queue_report(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn unregister(&self, _: &str, _: &str) {}
    fn try_unregister(&self, _: &str, role: &str) -> Result<()> {
        self.ran.borrow_mut().push(format!("unregister {role}"));
        bail!("removing /state/{role}.id failed; role '{role}' stays registered")
    }
    fn settle(&self, _: &str) {
        self.ran.borrow_mut().push("settle".into());
    }
}

#[test]
fn done_closes_the_pane_when_unregister_fails() {
    let ws = FakeWorkspace::new();
    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
    let steps = UnregisterFails {
        ran: RefCell::new(Vec::new()),
    };
    let request = DoneRequest {
        record_id: "r1",
        role: "sonnet-1",
        pane: &pane,
        workspace: None,
        summary: "finished",
        report_to: ReportTarget::None,
        unlanded: None,
    };

    done(&ws, &steps, &request).expect("a failed unregister does not fail done");

    assert!(ws.pane_ids().is_empty());
    assert_eq!(
        *steps.ran.borrow(),
        ["mark_done", "unregister sonnet-1", "settle"]
    );
}

struct HerdrDown<'a> {
    ws: &'a FakeWorkspace,
    pane: &'a str,
    close_pane: bool,
    at: Step,
    ran: std::cell::RefCell<Vec<String>>,
    failed: std::cell::RefCell<Vec<String>>,
}

impl HerdrDown<'_> {
    fn reach(&self, step: Step) {
        if step != self.at {
            return;
        }
        if self.close_pane {
            self.ws.pane_close(self.pane).unwrap();
        } else {
            self.ws.set_reachable(false);
        }
    }
}

impl DoneSteps for HerdrDown<'_> {
    fn mark_done(&self, _: &str, summary: &str) -> Result<()> {
        self.ran.borrow_mut().push(format!("mark_done {summary}"));
        self.reach(Step::PaneGet);
        Ok(())
    }
    fn queue_report(&self, _: &str) -> Result<()> {
        unreachable!("the request reports to nobody")
    }
    fn record_session(&self, workspace: &str, _: &str, _: &str) -> Result<()> {
        self.ran
            .borrow_mut()
            .push(format!("record_session {workspace}"));
        Ok(())
    }
    fn unregister(&self, workspace: &str, _: &str) {
        self.ran
            .borrow_mut()
            .push(format!("unregister {workspace}"));
    }
    fn settle(&self, workspace: &str) {
        self.ran.borrow_mut().push(format!("settle {workspace}"));
        self.reach(Step::Close);
    }
    fn close_failed(&self, pane: &str, _: &anyhow::Error) {
        self.failed.borrow_mut().push(pane.to_string());
    }
}

#[test]
fn done_fails_when_herdr_is_unreachable_but_not_when_the_pane_is_gone() {
    for at in [Step::PaneGet, Step::Close] {
        for workspace in [Some("w1"), None] {
            for close_pane in [false, true] {
                let ws = FakeWorkspace::new();
                let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
                let steps = HerdrDown {
                    ws: &ws,
                    pane: &pane,
                    close_pane,
                    at,
                    ran: Default::default(),
                    failed: Default::default(),
                };
                let req = DoneRequest {
                    record_id: "r1",
                    role: "candidate-A",
                    pane: &pane,
                    workspace,
                    summary: "finished",
                    report_to: ReportTarget::None,
                    unlanded: None,
                };
                let case = format!("{at:?}, {workspace:?}, close_pane {close_pane}");
                let got = done(&ws, &steps, &req);
                let failed = steps.failed.into_inner();
                assert_eq!(failed.is_empty(), got.is_ok(), "{case}: {failed:?}");
                let ran = steps.ran.into_inner();
                assert_eq!(ran[0], "mark_done finished", "{case}");
                let known = workspace.is_some() || at == Step::Close;
                assert_eq!(ran.len(), if known { 4 } else { 1 }, "{case}: {ran:?}");
                ws.set_reachable(true);
                if close_pane {
                    got.unwrap_or_else(|e| panic!("{case}: {e:#}"));
                    assert!(ws.pane_ids().is_empty(), "{case}");
                } else {
                    let err = got.expect_err(&case);
                    assert!(
                        format!("{err:#}").contains("herdr is unreachable"),
                        "{case}: {err:#}"
                    );
                    assert_eq!(ws.pane_ids(), std::slice::from_ref(&pane), "{case}");
                }
                assert!(
                    ws.calls().iter().any(|c| c.method == "server_reachable"),
                    "{case}"
                );
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    MarkDone,
    Report,
    PaneGet,
    RecordSession,
    Unregister,
    Settle,
    Close,
}

struct VanishBefore<'a> {
    ws: &'a FakeWorkspace,
    pane: &'a str,
    vanish: Step,
    ran: std::cell::RefCell<Vec<String>>,
}

impl VanishBefore<'_> {
    fn at(&self, step: Step) {
        if step == self.vanish {
            self.ws.pane_close(self.pane).unwrap();
        }
    }
}

impl DoneSteps for VanishBefore<'_> {
    fn mark_done(&self, _: &str, summary: &str) -> Result<()> {
        self.at(Step::MarkDone);
        self.ran.borrow_mut().push(format!("mark_done {summary}"));
        self.at(Step::Report);
        self.at(Step::PaneGet);
        Ok(())
    }
    fn queue_report(&self, _: &str) -> Result<()> {
        unreachable!("the request reports to nobody")
    }
    fn record_session(&self, workspace: &str, _: &str, _: &str) -> Result<()> {
        self.at(Step::RecordSession);
        self.ran
            .borrow_mut()
            .push(format!("record_session {workspace}"));
        Ok(())
    }
    fn unregister(&self, workspace: &str, _: &str) {
        self.at(Step::Unregister);
        self.ran
            .borrow_mut()
            .push(format!("unregister {workspace}"));
    }
    fn settle(&self, workspace: &str) {
        self.at(Step::Settle);
        self.ran.borrow_mut().push(format!("settle {workspace}"));
        self.at(Step::Close);
    }
}

#[test]
fn done_succeeds_when_the_pane_vanishes_before_any_step() {
    use Step::*;
    for vanish in [
        MarkDone,
        Report,
        PaneGet,
        RecordSession,
        Unregister,
        Settle,
        Close,
    ] {
        for workspace in [Some("w1"), None] {
            let ws = FakeWorkspace::new();
            let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
            let steps = VanishBefore {
                ws: &ws,
                pane: &pane,
                vanish,
                ran: Default::default(),
            };
            let req = DoneRequest {
                record_id: "r1",
                role: "candidate-A",
                pane: &pane,
                workspace,
                summary: "finished",
                report_to: ReportTarget::None,
                unlanded: None,
            };
            done(&ws, &steps, &req)
                .unwrap_or_else(|e| panic!("vanish before {vanish:?}, {workspace:?}: {e:#}"));
            assert!(ws.pane_ids().is_empty(), "{vanish:?}");
            let ran = steps.ran.into_inner();
            assert_eq!(ran[0], "mark_done finished", "{vanish:?}");
            let known = workspace.is_some() || ![MarkDone, Report, PaneGet].contains(&vanish);
            let expected = if known { 4 } else { 1 };
            assert_eq!(ran.len(), expected, "{vanish:?}, {workspace:?}: {ran:?}");
        }
    }
}
