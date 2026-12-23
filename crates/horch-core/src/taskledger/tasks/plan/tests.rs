use rusqlite::params;

use super::*;
use crate::taskledger::model::{Actor, TaskKind};
use crate::taskledger::tasks::tests::{claim_id, hire, queue, spawn_for, store_with_run};
use crate::taskledger::tasks::{add, NewTask};

#[test]
fn trf_51_a_reserved_task_needs_no_extra_worker() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let mut new = NewTask::work("review", "tickets/review.md", "codex-reviewer");
    new.kind = TaskKind::Review;
    let review = store
        .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
        .unwrap()
        .task_id;
    let spawn = |plan: &[PersonaPlan]| -> i64 { plan.iter().map(|p| p.spawn).sum() };
    assert_eq!(spawn(&plan_workers(store.conn(), &run.run_id).unwrap()), 1);

    let reviewer = spawn_for(&mut store, &run, "opus-reviewer", Some(&review));
    assert_eq!(
        spawn(&plan_workers(store.conn(), &run.run_id).unwrap()),
        0,
        "the review has its worker on the way"
    );
    let extra = spawn_for(&mut store, &run, "codex-reviewer", None);
    assert_eq!(claim_id(&mut store, &extra), None);

    store
        .conn()
        .execute(
            "UPDATE workers SET status = 'claiming', last_checkin_at = '2000-01-01T00:00:00Z'
             WHERE worker_id = ?1",
            [&reviewer],
        )
        .unwrap();
    assert_eq!(spawn(&plan_workers(store.conn(), &run.run_id).unwrap()), 0);

    store
        .conn()
        .execute(
            "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
            params![reviewer, WorkerStatus::NoTask.as_str()],
        )
        .unwrap();
    assert_eq!(spawn(&plan_workers(store.conn(), &run.run_id).unwrap()), 1);
    let mine = spawn_for(&mut store, &run, "codex-reviewer", Some(&review));
    assert_eq!(
        spawn_refusal(store.conn(), &run.run_id, &mine).unwrap(),
        None
    );
}

#[test]
fn trf_31_a_spawn_is_refused_when_workers_on_their_way_cover_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    queue(&mut store, &run, "a", "dev", |_| {});
    let first = hire(&mut store, &run, "dev");
    assert_eq!(
        spawn_refusal(store.conn(), &run.run_id, &first).unwrap(),
        None,
        "the first worker covers the 1 startable task"
    );
    let second = hire(&mut store, &run, "dev");
    let why = spawn_refusal(store.conn(), &run.run_id, &second)
        .unwrap()
        .expect("a second dev worker is over the plan");
    assert!(why.contains("horch ledger plan-workers"), "{why}");
    let other = hire(&mut store, &run, "idle");
    assert!(
        spawn_refusal(store.conn(), &run.run_id, &other)
            .unwrap()
            .is_some(),
        "a persona with no startable task gets no worker"
    );
}
