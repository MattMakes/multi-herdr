use crate::i308_support;

use std::path::{Path, PathBuf};

use horch_core::taskledger::finish;
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::status;
use horch_core::taskledger::tasks::{self, ClaimOutcome, NewTask, Wait};
use horch_core::taskledger::triage::apply::{self, Env};
use horch_core::taskledger::triage::{self, reply, Measure};
use horch_core::taskledger::workers::{self, NewWorker};
use i308_support::{commit, World};

fn parked_world() -> (World, Run, String, PathBuf) {
    let (mut w, run) = queued_world();
    let worker = new_worker(&mut w, &run);
    let ClaimOutcome::Claimed(c) = w.store.immediate(|tx| tasks::claim(tx, &worker)).unwrap()
    else {
        panic!("T-1 is not claimed");
    };
    assert_eq!(c.task.short(), "T-1");
    let wt = finish::worktree_new_in(&mut w.store, &w.git, &worker, "feat", None).unwrap();
    let path = PathBuf::from(&wt.path);
    commit(&path, "f.txt", "work\n");
    (w, run, worker, path)
}

fn queued_world() -> (World, Run) {
    let mut w = World::new();
    let root = w.root.clone();
    let run = w
        .store
        .immediate(|tx| {
            let run = runs::create(
                tx,
                &root,
                &NewRun {
                    slug: "r1".into(),
                    base_branch: Some("main".into()),
                    run_branch: Some("main".into()),
                    ..Default::default()
                },
            )?;
            let t1 = tasks::add(
                tx,
                &run,
                &NewTask::work("a", "a.md", "opus"),
                Actor::Orchestrator,
            )?;
            let mut b = NewTask::work("b", "b.md", "opus");
            b.blocked_by = vec![t1.short()];
            tasks::add(tx, &run, &b, Actor::Orchestrator)?;
            Ok(run)
        })
        .unwrap();
    (w, run)
}

fn new_worker(w: &mut World, run: &Run) -> String {
    w.store
        .immediate(|tx| {
            let id = workers::insert(
                tx,
                &NewWorker {
                    run_id: run.run_id.clone(),
                    persona: "opus".into(),
                    role: Some("opus-x".into()),
                    ..Default::default()
                },
            )?;
            workers::supervisor_started(tx, &id, 4242, Some(1))?;
            workers::agent_started(tx, &id, 4243, Some(2))?;
            Ok(id)
        })
        .unwrap()
}

fn t1(w: &World, run: &Run) -> tasks::Task {
    tasks::resolve(w.store.conn(), &run.run_id, "T-1").unwrap()
}

fn worktree(w: &World, path: &Path) -> (String, Option<String>) {
    w.store
        .conn()
        .query_row(
            "SELECT status, task_id FROM worktrees WHERE path = ?1",
            [path.to_string_lossy()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

fn wait_of(w: &World, run: &Run, task: &str) -> Option<Wait> {
    tasks::waits(w.store.conn(), &run.run_id)
        .unwrap()
        .into_iter()
        .find(|(t, _)| t.short() == task)
        .map(|(_, wait)| wait)
}

fn task_count(w: &World) -> i64 {
    w.store
        .conn()
        .query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn trf_35_done_unlanded_parks_the_task_and_requeue_resumes_it_on_the_same_worktree() {
    let (mut w, run, worker, path) = parked_world();
    let c = finish::complete(&mut w.store, &worker, "tried", Some("a red check")).unwrap();
    assert!(c.unlanded);

    let t = t1(&w, &run);
    assert!(t.is_parked(), "{t:?}");
    assert_eq!(t.status, "queued");
    assert_eq!(t.held_reason.as_deref(), Some("unlanded"));
    assert_eq!(t.current_worker_id, None);
    assert_eq!(t.finished_at, None);
    assert_eq!(t.summary.as_deref(), Some("UNLANDED: a red check | tried"));
    assert_eq!(
        worktree(&w, &path),
        ("unlanded".into(), Some(t.task_id.clone()))
    );
    assert!(path.exists());

    let again = finish::complete(&mut w.store, &worker, "tried", Some("a red check")).unwrap();
    assert!(again.already && again.unlanded);

    assert!(tasks::startable(w.store.conn(), &run.run_id)
        .unwrap()
        .is_empty());
    let wait = wait_of(&w, &run, "T-2").unwrap();
    assert_eq!(wait, Wait::BlockerParked { task: "T-1".into() });
    assert_eq!(
        wait.to_string(),
        "T-1 is parked unlanded. Run horch ledger requeue T-1 to resume it"
    );

    let back = w
        .store
        .immediate(|tx| tasks::requeue_by_operator(tx, &t, "fixed the check"))
        .unwrap();
    assert_eq!(
        (back.status.as_str(), back.held_reason.as_deref()),
        ("queued", None)
    );
    assert_eq!(worktree(&w, &path).0, "open");
    assert!(matches!(
        wait_of(&w, &run, "T-2"),
        Some(Wait::BlockedBy { task, .. }) if task == "T-1"
    ));

    let next = new_worker(&mut w, &run);
    let ClaimOutcome::Claimed(c) = w.store.immediate(|tx| tasks::claim(tx, &next)).unwrap() else {
        panic!("T-1 is not claimed again");
    };
    assert_eq!(c.task.short(), "T-1");
    assert_eq!(c.worktree.as_deref(), Some(path.to_string_lossy().as_ref()));
    assert_eq!(task_count(&w), 2);
}

#[test]
fn trf_35_triage_finish_resumes_the_parked_task_instead_of_queuing_a_new_one() {
    let (mut w, run, worker, path) = parked_world();
    finish::complete(&mut w.store, &worker, "tried", Some("a red check")).unwrap();
    let git = w.git.clone();
    let rows = triage::collect(w.store.conn(), &git, &w.root, Measure::Ids).unwrap();
    let here = path.to_string_lossy();
    let row = rows
        .iter()
        .find(|r| r.path == here)
        .unwrap_or_else(|| panic!("the parked worktree is not a triage row: {rows:?}"));
    let text = format!(
        "| ID | Worktree | Suggested | Decision | Direction |\n|---|---|---|---|---|\n| {} | {} | | FINISH | Fix the check, then land |\n",
        row.id, row.name
    );
    let decided = reply::parse(&text, &rows, false).unwrap();
    let evidence = w.top.join("evidence");
    let env = Env {
        git: &git,
        root: &w.root,
        evidence_root: &evidence,
        gh: None,
        remote: None,
        primary: "opus",
    };
    let a = apply::apply(&mut w.store, &env, &rows, &decided)
        .unwrap()
        .remove(0);
    assert!(a.ok, "{}", a.line());

    let t = t1(&w, &run);
    let q = a.queued.unwrap();
    assert_eq!(
        (q.task.as_str(), q.task_id.as_str()),
        ("T-1", t.task_id.as_str())
    );
    assert_eq!(task_count(&w), 2, "FINISH queued a new task");
    assert_eq!(
        (t.status.as_str(), t.held_reason.as_deref()),
        ("queued", None)
    );
    assert_eq!(
        worktree(&w, &path),
        ("open".into(), Some(t.task_id.clone()))
    );
    assert!(!w.root.join("ai_docs/triage").exists());
    assert!(matches!(
        wait_of(&w, &run, "T-2"),
        Some(Wait::BlockedBy { task, .. }) if task == "T-1"
    ));
}

fn hold(w: &mut World, run: &Run, task: &str, reason: &str) -> anyhow::Result<tasks::Task> {
    w.store.immediate(|tx| {
        let t = tasks::resolve(tx, &run.run_id, task)?;
        tasks::hold(tx, &t, reason)
    })
}

fn startable(w: &World, run: &Run) -> Vec<String> {
    tasks::startable(w.store.conn(), &run.run_id)
        .unwrap()
        .iter()
        .map(tasks::Task::short)
        .collect()
}

fn events_of(w: &World, task: &tasks::Task, kind: &str) -> Vec<String> {
    let mut stmt = w
        .store
        .conn()
        .prepare("SELECT text FROM events WHERE task_id = ?1 AND kind = ?2 ORDER BY event_id")
        .unwrap();
    stmt.query_map([&task.task_id, kind], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn fu_a01_a_hold_takes_a_queued_task_out_of_startable_and_requeue_releases_it() {
    let (mut w, run) = queued_world();
    assert_eq!(startable(&w, &run), ["T-1"]);

    let t = hold(&mut w, &run, "T-1", " wait for\nthe  API\r\n").unwrap();
    assert_eq!(t.status, "queued");
    assert_eq!(t.held_reason.as_deref(), Some("operator: wait for the API"));
    assert!(t.is_operator_hold() && !t.is_parked(), "{t:?}");
    assert!(startable(&w, &run).is_empty());
    assert!(tasks::plan_workers(w.store.conn(), &run.run_id)
        .unwrap()
        .is_empty());
    assert_eq!(
        events_of(&w, &t, "blocked"),
        ["T-1 is held by the operator: wait for the API. Release it with horch ledger requeue T-1 \"<reason>\"."]
    );

    let back = w
        .store
        .immediate(|tx| tasks::requeue_by_operator(tx, &t, "the API is up"))
        .unwrap();
    assert_eq!(
        (back.status.as_str(), back.held_reason.as_deref()),
        ("queued", None)
    );
    assert_eq!(back.attempt_floor, back.attempts);
    assert!(!back.is_operator_hold());
    assert_eq!(startable(&w, &run), ["T-1"]);
}

#[test]
fn fu_a03_a_hold_refuses_landing_done_cancelled_and_held_tasks_and_names_why() {
    let cases = [
        ("landing", None, "landing"),
        ("done", None, "done"),
        ("cancelled", None, "cancelled"),
        ("queued", Some("2 attempts failed"), "2 attempts failed"),
        ("queued", Some("operator: earlier"), "operator: earlier"),
    ];
    for (status, held, named) in cases {
        let (mut w, run) = queued_world();
        w.store
            .conn()
            .execute(
                "UPDATE tasks SET status = ?1, held_reason = ?2 WHERE seq = 1",
                rusqlite::params![status, held],
            )
            .unwrap();
        let err = hold(&mut w, &run, "T-1", "x").unwrap_err().to_string();
        assert!(
            err.contains("T-1") && err.contains(named),
            "{status}: {err}"
        );
        assert_eq!(t1(&w, &run).held_reason.as_deref(), held, "{status}");
    }
    let (mut w, run) = queued_world();
    let err = hold(&mut w, &run, "T-1", " \n ").unwrap_err().to_string();
    assert!(err.contains("reason"), "{err}");
}

#[test]
fn fu_a03_a_hold_refuses_a_parked_task() {
    let (mut w, run, worker, _path) = parked_world();
    finish::complete(&mut w.store, &worker, "tried", Some("a red check")).unwrap();
    let err = hold(&mut w, &run, "T-1", "x").unwrap_err().to_string();
    assert!(err.contains("T-1") && err.contains("unlanded"), "{err}");
    assert!(t1(&w, &run).is_parked());
}

#[test]
fn fu_a04_status_keeps_queued_names_the_hold_and_the_run_does_not_close() {
    let (mut w, run) = queued_world();
    hold(&mut w, &run, "T-1", "wait").unwrap();
    let report = status::report(w.store.conn(), &run).unwrap();
    let line = report
        .tasks
        .iter()
        .find(|l| l.task.short() == "T-1")
        .unwrap();
    assert_eq!(line.task.status, "queued");
    assert_eq!(
        line.waits.as_deref(),
        Some("held by the operator: wait. Release it with horch ledger requeue T-1 \"<reason>\"")
    );
    assert!(!report.complete);
    let err = runs::close_run(w.store.conn(), &run, None).unwrap_err();
    assert!(err.to_string().contains("T-1"), "{err}");
}
