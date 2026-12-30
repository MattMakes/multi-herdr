use std::collections::BTreeMap;
use std::path::PathBuf;

use horch_core::taskledger::debug::{self, Report, Reported, MAX_OPEN};
use horch_core::taskledger::evidence;
use horch_core::taskledger::finish::{self, check};
use horch_core::taskledger::model::{Actor, FileMode, TaskKind, TaskWaitReason, WorkerStatus};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, ClaimOutcome, NewTask, Task};
use horch_core::taskledger::wait_reason;
use horch_core::taskledger::wakes::{self, Cause};
use horch_core::taskledger::watchdog;
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;

const CHECK: &str = "just gate-of-the-run";
const NOW: &str = "2026-12-28T00:00:00Z";

struct World {
    dir: tempfile::TempDir,
    store: Store,
    run: Run,
}

impl World {
    fn without_check() -> World {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new = NewRun {
            slug: "r1".into(),
            run_branch: Some("fleet/r1".into()),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, dir.path(), &new))
            .unwrap();
        World { dir, store, run }
    }

    fn new() -> World {
        let w = World::without_check();
        finish::set_default_check(w.store.conn(), &w.run.run_id, CHECK).unwrap();
        w
    }

    fn add(&mut self, persona: &str, shape: impl FnOnce(&mut NewTask)) -> Task {
        let mut new = NewTask::work("feature", "tickets/feature.md", persona);
        shape(&mut new);
        let run = &self.run;
        self.store
            .immediate(|tx| tasks::add(tx, run, &new, Actor::Orchestrator))
            .unwrap()
    }

    fn hire(&mut self, persona: &str) -> String {
        let new = NewWorker {
            run_id: self.run.run_id.clone(),
            persona: persona.into(),
            role: Some(format!("{persona}-1")),
            ..Default::default()
        };
        self.store
            .immediate(|tx| {
                let id = workers::insert(tx, &new)?;
                workers::supervisor_started(tx, &id, 4242, Some(1))?;
                workers::agent_started(tx, &id, 4243, Some(2))?;
                Ok(id)
            })
            .unwrap()
    }

    fn claim(&mut self, worker: &str) -> Option<Task> {
        match self.store.immediate(|tx| tasks::claim(tx, worker)).unwrap() {
            ClaimOutcome::Claimed(c) => Some(c.task),
            ClaimOutcome::NoTask { .. } => None,
        }
    }

    fn reporter(&mut self, persona: &str, shape: impl FnOnce(&mut NewTask)) -> (String, Task) {
        self.add(persona, shape);
        let worker = self.hire(persona);
        let task = self.claim(&worker).unwrap();
        (worker, task)
    }

    fn log(&self, text: &str) -> PathBuf {
        let path = self.dir.path().join("error.log");
        std::fs::write(&path, text).unwrap();
        path
    }

    fn report(&mut self, worker: &str, title: &str) -> anyhow::Result<Reported> {
        self.report_with(worker, title, &[], false)
    }

    fn report_with(
        &mut self,
        worker: &str,
        title: &str,
        own: &[&str],
        blocks_me: bool,
    ) -> anyhow::Result<Reported> {
        let evidence = self.log("panicked at parse.rs:7");
        let own: Vec<String> = own.iter().map(|p| p.to_string()).collect();
        let report = Report {
            title,
            evidence: &evidence,
            own: &own,
            blocks_me,
        };
        debug::report(&mut self.store, worker, &report)
    }

    fn refusal(&mut self, worker: &str, title: &str) -> String {
        let before = self.count();
        let why = format!("{:#}", self.report(worker, title).unwrap_err());
        assert_eq!(self.count(), before, "a refusal queues nothing");
        why
    }

    fn blocking_refusal(&mut self, worker: &str, own: &[&str]) -> String {
        let before = self.count();
        let refused = self.report_with(worker, "parser panics", own, true);
        assert_eq!(self.count(), before, "a refusal queues nothing");
        format!("{:#}", refused.unwrap_err())
    }

    fn count(&self) -> usize {
        tasks::of_run(self.store.conn(), &self.run.run_id)
            .unwrap()
            .len()
    }

    fn set_status(&self, task: &Task, status: &str) {
        self.store
            .conn()
            .execute(
                "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
                [task.task_id.as_str(), status],
            )
            .unwrap();
    }

    fn blockers(&self, task: &Task) -> Vec<String> {
        tasks::blockers(self.store.conn(), &task.task_id)
            .unwrap()
            .iter()
            .map(Task::short)
            .collect()
    }
}

#[test]
fn a_reported_error_is_1_task_for_the_debugger_in_the_same_run() {
    let mut w = World::new();
    let (worker, mine) = w.reporter("opus", |t| t.land_check = Some("mine".into()));
    let got = w
        .report_with(&worker, "parser panics", &["src/parse.rs"], false)
        .unwrap();
    let task = &got.task;
    assert!(!got.already);
    assert_eq!(got.reporter.task_id, mine.task_id);
    assert_eq!(task.run_id, w.run.run_id);
    assert_eq!(task.title, "parser panics");
    assert_eq!(task.primary_persona.as_deref(), Some("debugger"));
    assert_eq!(task.parent_task_id.as_deref(), Some(&*mine.task_id));
    assert_eq!(task.kind, TaskKind::Work.as_str());
    assert_eq!(task.land_check, None, "the run default check runs");
    assert_eq!(
        tasks::files(w.store.conn(), &task.task_id, FileMode::Own).unwrap(),
        ["src/parse.rs"]
    );
    assert!(w.blockers(&mine).is_empty(), "the reporter does not wait");
    let debugger = w.hire("debugger");
    assert_eq!(w.claim(&debugger).unwrap().task_id, task.task_id);
}

#[test]
fn the_ticket_names_the_reporter_and_a_copy_of_the_evidence() {
    let mut w = World::new();
    let (worker, mine) = w.reporter("opus", |_| {});
    let task = w.report(&worker, "parser panics").unwrap().task;
    std::fs::remove_file(w.dir.path().join("error.log")).unwrap();
    let ticket = task.ticket_snapshot.clone().unwrap();
    assert!(ticket.contains("parser panics"), "{ticket}");
    assert!(ticket.contains(&mine.short()), "{ticket}");
    let copy: String = w
        .store
        .conn()
        .query_row(
            "SELECT evidence_path FROM run_files WHERE task_id = ?1",
            [&task.task_id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(ticket.contains(&copy), "{ticket}");
    assert_eq!(
        std::fs::read_to_string(copy).unwrap(),
        "panicked at parse.rs:7"
    );
}

#[test]
fn a_fix_runs_the_default_check_with_the_longest_limit_and_its_ticket_says_so() {
    let mut w = World::new();
    let (worker, mine) = w.reporter("opus", |_| {});
    let task = w.report(&worker, "parser panics").unwrap().task;
    let evidence_root = evidence::root_of(w.store.conn()).unwrap();
    assert_eq!(
        check::check_timeout(&evidence_root, &task.task_id),
        check::MAX_CHECK_TIMEOUT
    );
    assert_eq!(
        check::check_timeout(&evidence_root, &mine.task_id),
        check::CHECK_TIMEOUT,
        "the task of the reporter keeps its limit"
    );
    let ticket = task.ticket_snapshot.unwrap();
    assert!(ticket.contains(CHECK), "{ticket}");
    assert!(ticket.contains("24 hours"), "{ticket}");
}

#[test]
fn the_same_title_and_evidence_queue_1_time() {
    let mut w = World::new();
    let (worker, mine) = w.reporter("opus", |_| {});
    let first = w.report(&worker, "parser panics").unwrap();
    let again = w
        .report_with(&worker, " parser panics ", &[], true)
        .unwrap();
    assert!(again.already);
    assert_eq!(again.task.task_id, first.task.task_id);
    assert_eq!(w.count(), 2);
    assert_eq!(
        w.blockers(&mine),
        [first.task.short()],
        "--blocks-me holds for a known error too"
    );

    let other_title = w.report(&worker, "lexer panics").unwrap();
    assert!(!other_title.already);
    let changed = w.log("another panic");
    let report = Report {
        title: "parser panics",
        evidence: &changed,
        own: &[],
        blocks_me: false,
    };
    let other_evidence = debug::report(&mut w.store, &worker, &report).unwrap();
    assert!(!other_evidence.already);
}

#[test]
fn a_cancelled_report_can_be_queued_again() {
    let mut w = World::new();
    let (worker, _) = w.reporter("opus", |_| {});
    let first = w.report(&worker, "parser panics").unwrap().task;
    w.set_status(&first, "cancelled");
    let again = w.report(&worker, "parser panics").unwrap();
    assert!(!again.already);
    assert_ne!(again.task.task_id, first.task_id);
}

#[test]
fn a_task_has_at_most_3_open_reports() {
    let mut w = World::new();
    let (worker, _) = w.reporter("opus", |_| {});
    assert_eq!(MAX_OPEN, 3);
    let first = w.report(&worker, "error 1").unwrap().task;
    w.report(&worker, "error 2").unwrap();
    w.report(&worker, "error 3").unwrap();
    let why = w.refusal(&worker, "error 4");
    assert!(why.contains("3 open"), "{why}");
    assert!(why.contains(&first.short()), "{why}");
    w.set_status(&first, "done");
    w.report(&worker, "error 4").unwrap();
}

#[test]
fn a_debugger_reports_no_error() {
    let mut w = World::new();
    let (worker, _) = w.reporter("debugger", |_| {});
    let why = w.refusal(&worker, "parser panics");
    assert!(why.contains("debugger"), "{why}");
}

#[test]
fn a_worker_on_a_reported_error_reports_no_error() {
    let mut w = World::new();
    let (worker, _) = w.reporter("opus", |_| {});
    let task = w.report(&worker, "parser panics").unwrap().task;
    w.store
        .conn()
        .execute(
            "UPDATE tasks SET claimable_by = 'sonnet' WHERE task_id = ?1",
            [&task.task_id],
        )
        .unwrap();
    let fallback = w.hire("sonnet");
    assert_eq!(w.claim(&fallback).unwrap().task_id, task.task_id);
    let why = w.refusal(&fallback, "lexer panics");
    assert!(why.contains(&task.short()), "{why}");
}

#[test]
fn only_a_worker_with_a_running_task_reports_an_error() {
    let mut w = World::new();
    let idle = w.hire("opus");
    let why = w.refusal(&idle, "parser panics");
    assert!(why.contains("horch ledger claim"), "{why}");
    let (worker, mine) = w.reporter("sonnet", |_| {});
    w.set_status(&mine, "done");
    let why = w.refusal(&worker, "parser panics");
    assert!(why.contains("done"), "{why}");
}

#[test]
fn a_run_without_a_default_check_refuses_and_names_the_question() {
    let mut w = World::without_check();
    let (worker, _) = w.reporter("opus", |t| t.land_check = Some("mine".into()));
    let why = w.refusal(&worker, "parser panics");
    assert!(why.contains("no default check"), "{why}");
    assert!(why.contains("horch tell orchestrator"), "{why}");
    assert!(why.contains("QUESTION"), "{why}");
}

#[test]
fn a_report_needs_1_line_of_title_a_readable_file_and_paths_in_the_repository() {
    let mut w = World::new();
    let (worker, _) = w.reporter("opus", |_| {});
    for title in [" ", "two\nlines"] {
        let why = w.refusal(&worker, title);
        assert!(why.contains("title"), "{why}");
    }
    let gone = w.dir.path().join("gone.log");
    let report = Report {
        title: "parser panics",
        evidence: &gone,
        own: &[],
        blocks_me: false,
    };
    let why = format!(
        "{:#}",
        debug::report(&mut w.store, &worker, &report).unwrap_err()
    );
    assert!(why.contains("gone.log"), "{why}");
    let outside = w.report_with(&worker, "parser panics", &["../other"], false);
    assert!(outside.is_err());
    assert_eq!(w.count(), 1);
}

#[test]
fn a_task_that_overlaps_an_owned_path_waits_for_its_owner() {
    let mut w = World::new();
    let (worker, mine) = w.reporter("opus", |t| t.own = vec!["src/parse".into()]);
    w.report_with(&worker, "parser panics", &["src/parse/json.rs"], false)
        .unwrap();
    let early = w.hire("debugger");
    assert!(w.claim(&early).is_none());
    w.set_status(&mine, "done");
    let debugger = w.hire("debugger");
    assert!(w.claim(&debugger).is_some());
}

#[test]
fn blocks_me_records_the_wait_and_refuses_a_deadlock() {
    let mut w = World::new();
    let (worker, mine) = w.reporter("opus", |t| t.own = vec!["src/parse".into()]);
    let why = w.blocking_refusal(&worker, &["src/parse/json.rs"]);
    assert!(why.contains("--blocks-me"), "{why}");
    assert!(why.contains(&mine.short()), "{why}");
    let task = w
        .report_with(&worker, "parser panics", &["src/lex.rs"], true)
        .unwrap()
        .task;
    assert_eq!(w.blockers(&mine), [task.short()]);
}

#[test]
fn blocks_me_refuses_when_the_reporter_runs_alone() {
    let mut w = World::new();
    let (worker, _) = w.reporter("opus", |t| t.parallel = false);
    let why = w.blocking_refusal(&worker, &[]);
    assert!(why.contains("--blocks-me"), "{why}");
}

#[test]
fn blocks_me_refuses_a_wait_that_comes_back_through_another_task() {
    let mut w = World::new();
    let (first, _) = w.reporter("opus", |t| t.own = vec!["src/a.rs".into()]);
    let (second, _) = w.reporter("sonnet", |t| t.own = vec!["src/b.rs".into()]);
    w.report_with(&second, "a is wrong", &["src/a.rs"], true)
        .unwrap();
    let why = w.blocking_refusal(&first, &["src/b.rs"]);
    assert!(why.contains("--blocks-me"), "{why}");
}

#[test]
fn blocks_me_refuses_a_review_task() {
    let mut w = World::new();
    let (worker, _) = w.reporter("rust-reviewer", |t| t.kind = TaskKind::Review);
    let why = w.blocking_refusal(&worker, &[]);
    assert!(why.contains("review"), "{why}");
}

#[test]
fn a_finished_fix_names_the_live_reporter_and_a_parked_one_names_nobody() {
    let mut w = World::new();
    let (worker, mine) = w.reporter("opus", |_| {});
    let task = w.report(&worker, "parser panics").unwrap().task;
    let told = |w: &World| debug::fix_notes(w.store.conn(), &task.task_id).unwrap();
    assert!(told(&w).is_empty(), "the fix is not done");
    w.set_status(&task, "done");
    let notes = told(&w);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].role, "opus-1");
    assert!(notes[0].text.contains(&task.short()), "{notes:?}");
    assert!(notes[0].text.starts_with("NOTE: "), "{notes:?}");
    w.set_status(&mine, "done");
    assert!(told(&w).is_empty(), "the reporter no longer runs");
    assert!(debug::fix_notes(w.store.conn(), &mine.task_id)
        .unwrap()
        .is_empty());
}

#[test]
fn a_cancelled_fix_tells_the_live_reporter_that_no_fix_comes() {
    for (blocks_me, next) in [(true, "Run horch ledger finish"), (false, "Continue")] {
        let mut w = World::new();
        let (worker, _) = w.reporter("opus", |_| {});
        let fix = w
            .report_with(&worker, "parser panics", &[], blocks_me)
            .unwrap()
            .task;
        w.set_status(&fix, "cancelled");
        let notes = debug::fix_notes(w.store.conn(), &fix.task_id).unwrap();
        assert_eq!(notes.len(), 1, "{notes:?}");
        let cancelled = format!("NOTE: {} was cancelled", fix.short());
        assert!(notes[0].text.starts_with(&cancelled), "{notes:?}");
        assert!(notes[0].text.contains(next), "{notes:?}");
    }
}

#[test]
fn the_note_names_the_commit_that_landed() {
    let mut w = World::new();
    let (worker, _) = w.reporter("opus", |_| {});
    let task = w
        .report_with(&worker, "parser panics", &[], true)
        .unwrap()
        .task;
    w.set_status(&task, "done");
    w.store
        .conn()
        .execute(
            "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status,
                landed_commit, origin, created_at)
             VALUES ('wt1', ?1, '/repo', '/repo/wt', 'fleet/a', 'main', 'cleaned', 'abc1234def',
                'native', '2000-01-01T00:00:00Z')",
            [&task.task_id],
        )
        .unwrap();
    let notes = debug::fix_notes(w.store.conn(), &task.task_id).unwrap();
    assert_eq!(notes.len(), 1, "1 NOTE for a reporter that also waits");
    assert!(notes[0].text.contains("abc1234def"), "{notes:?}");
    assert!(notes[0].text.contains("fleet/r1"), "{notes:?}");
}

#[test]
fn the_orchestrator_gets_1_note_for_a_queued_report() {
    let mut w = World::new();
    let (worker, mine) = w.reporter("opus", |_| {});
    let task = w.report(&worker, "parser panics").unwrap().task;
    let cause = Cause::ErrorReported {
        task_id: &task.task_id,
    };
    let run = &w.run;
    let wake = w
        .store
        .immediate(|tx| wakes::decide(tx, run, &cause))
        .unwrap()
        .unwrap();
    for part in ["NOTE:", &task.short(), &mine.short(), "parser panics"] {
        assert!(wake.text.contains(part), "{part}: {}", wake.text);
    }
    assert!(wake.subject.contains(&task.task_id), "{}", wake.subject);
}

fn requeued_reporter_of_an_open_fix() -> (World, Task, Task) {
    let mut w = World::new();
    let (worker, mine) = w.reporter("opus", |_| {});
    let fix = w
        .report_with(&worker, "parser panics", &[], true)
        .unwrap()
        .task;
    w.store
        .immediate(|tx| {
            workers::end(tx, &worker, WorkerStatus::Incomplete, "crashed", None)?;
            tasks::requeue(tx, &mine.task_id, "crashed")
        })
        .unwrap();
    (w, mine, fix)
}

#[test]
fn a_requeued_reporter_starts_again_while_its_fix_is_open_or_cancelled() {
    for status in ["queued", "running", "cancelled"] {
        let (mut w, mine, fix) = requeued_reporter_of_an_open_fix();
        w.set_status(&fix, status);
        let next = w.hire("opus");
        let claimed = w.claim(&next).map(|t| t.task_id);
        assert_eq!(claimed, Some(mine.task_id), "the fix is {status}");
    }
}

#[test]
fn a_requeued_reporter_is_not_recorded_as_blocked_by_its_fix() {
    let (w, mine, _) = requeued_reporter_of_an_open_fix();
    let snapshot = wait_reason::load(w.store.conn(), &w.run.run_id, BTreeMap::new(), NOW).unwrap();
    let wait = wait_reason::classify_task_waits(&snapshot)
        .remove(&mine.task_id)
        .unwrap();
    assert_eq!(wait.reason, TaskWaitReason::NoWorkerSpawned);
}

#[test]
fn a_cancelled_fix_stalls_no_reporter_but_stalls_a_task_that_waits_for_it_from_the_start() {
    let (mut w, _, fix) = requeued_reporter_of_an_open_fix();
    w.set_status(&fix, "cancelled");
    assert_eq!(cancel_note(&mut w, &fix), None);
    assert!(watchdog::stalled_blockers(w.store.conn(), &w.run)
        .unwrap()
        .is_empty());

    let later = w.add("sonnet", |t| t.blocked_by = vec![fix.short()]);
    let waiting = format!("{} wait for it", later.short());
    let note = cancel_note(&mut w, &fix).unwrap();
    assert!(note.contains(&format!("cancelled. {waiting}")), "{note}");
}

fn cancel_note(w: &mut World, fix: &Task) -> Option<String> {
    let run = &w.run;
    let cause = Cause::Dependents {
        blocker: &fix.task_id,
    };
    let wake = w.store.immediate(|tx| wakes::decide(tx, run, &cause));
    wake.unwrap().map(|wake| wake.text)
}

#[test]
fn a_task_that_waits_for_a_reported_error_from_the_start_does_not_start_before_the_fix() {
    let mut w = World::new();
    let (worker, _) = w.reporter("opus", |_| {});
    let fix = w.report(&worker, "parser panics").unwrap().task;
    let later = w.add("sonnet", |t| t.blocked_by = vec![fix.short()]);
    let early = w.hire("sonnet");
    assert!(w.claim(&early).is_none());
    w.set_status(&fix, "done");
    let next = w.hire("sonnet");
    assert_eq!(w.claim(&next).unwrap().task_id, later.task_id);
}
