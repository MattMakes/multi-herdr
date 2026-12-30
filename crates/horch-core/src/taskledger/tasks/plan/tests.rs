use rusqlite::params;

use super::*;
use crate::taskledger::model::{Actor, TaskKind};
use crate::taskledger::tasks::tests::{
    claim_id, hire, queue, spawn_for, store_with_run, ticket_that_runs_on,
};
use crate::taskledger::tasks::{add, requeue, reserve_for_resume, NewTask};
use crate::taskledger::workers::NewWorker;
use crate::taskledger::Store;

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
fn a_worker_on_the_default_covers_no_ticket_that_names_what_it_runs_on() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let on_codex = queue(&mut store, &run, "a", "dev", |n| {
        n.ticket_snapshot = ticket_that_runs_on("primary harness `codex` model `sol`");
    });
    let stray = hire(&mut store, &run, "dev");
    let plan = plan_workers(store.conn(), &run.run_id).unwrap();
    assert_eq!(plan[0].spawn, 1, "{plan:?}");
    let refusal = |worker: &str| spawn_refusal(store.conn(), &run.run_id, worker).unwrap();
    assert!(refusal(&stray).is_some(), "it can claim nothing");
    let aimed = spawn_for(&mut store, &run, "dev", Some(&on_codex.task_id));
    let refusal = spawn_refusal(store.conn(), &run.run_id, &aimed).unwrap();
    assert_eq!(refusal, None);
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

#[test]
fn a_resumed_session_may_take_back_its_ticket_with_a_choice() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let task = queue(&mut store, &run, "a", "dev", |new| {
        new.ticket_snapshot = ticket_that_runs_on("primary model `sonnet`");
    });
    let old = spawn_for(&mut store, &run, "dev", Some(&task.task_id));
    assert_eq!(claim_id(&mut store, &old), Some(task.task_id.clone()));
    store
        .conn()
        .execute("UPDATE workers SET status = 'incomplete'", [])
        .unwrap();
    store
        .immediate(|tx| requeue(tx, &task.task_id, "it died"))
        .unwrap();
    let mut refusal_of = |session: Option<&str>| {
        let new = NewWorker {
            run_id: run.run_id.clone(),
            persona: "dev".into(),
            previous_worker_id: Some(old.clone()),
            resumed_from_session: session.map(str::to_string),
            ..Default::default()
        };
        let id = store.immediate(|tx| workers::insert(tx, &new)).unwrap();
        if session.is_some() {
            store.immediate(|tx| reserve_for_resume(tx, &id)).unwrap();
        }
        spawn_refusal(store.conn(), &run.run_id, &id).unwrap()
    };
    assert_eq!(refusal_of(Some("s-1")), None);
    assert!(
        refusal_of(None).is_some(),
        "a new session has no choice yet"
    );
}

#[test]
fn a_resume_after_a_finished_ticket_starts_only_for_a_ticket_with_the_same_choice() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let queue_on_sonnet = |store: &mut Store, title: &str| {
        queue(store, &run, title, "dev", |new| {
            new.ticket_snapshot = ticket_that_runs_on("primary model `sonnet`");
        })
    };
    let done = queue_on_sonnet(&mut store, "a");
    let old = spawn_for(&mut store, &run, "dev", Some(&done.task_id));
    assert_eq!(claim_id(&mut store, &old), Some(done.task_id));
    store
        .conn()
        .execute_batch("UPDATE workers SET status = 'done'; UPDATE tasks SET status = 'done';")
        .unwrap();
    queue(&mut store, &run, "b", "dev", |_| {});
    let resume = |store: &mut Store| {
        let new = NewWorker {
            run_id: run.run_id.clone(),
            persona: "dev".into(),
            previous_worker_id: Some(old.clone()),
            resumed_from_session: Some("s-1".into()),
            ..Default::default()
        };
        let id = store.immediate(|tx| workers::insert(tx, &new)).unwrap();
        store.immediate(|tx| reserve_for_resume(tx, &id)).unwrap();
        let refusal = spawn_refusal(store.conn(), &run.run_id, &id).unwrap();
        (id, refusal)
    };

    let (refused, why) = resume(&mut store);
    let why = why.expect("the only open ticket runs on the default");
    assert!(why.contains("the harness, model and effort"), "{why}");
    assert_eq!(claim_id(&mut store, &refused), None);

    let same = queue_on_sonnet(&mut store, "c");
    let (started, why) = resume(&mut store);
    assert_eq!(why, None);
    let plan = plan_workers(store.conn(), &run.run_id).unwrap();
    assert_eq!(plan[0].with_a_choice, 0, "no second worker starts for it");
    assert_eq!(claim_id(&mut store, &started), Some(same.task_id));
}
