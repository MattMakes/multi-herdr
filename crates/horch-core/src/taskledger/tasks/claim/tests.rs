use std::path::{Path, PathBuf};

use super::*;
use crate::taskledger::model::TaskKind;
use crate::taskledger::runs::Run;
use crate::taskledger::tasks::tests::{claim_id, hire, queue, spawn_for, store_with_run};
use crate::taskledger::tasks::{add, plan_workers, requeue, resolve, NewTask};
use crate::taskledger::workers::NewWorker;
use crate::taskledger::Store;

#[test]
fn trf_24_auto_spawned_reviewer_claims_its_review_not_an_older_task() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let add_task = |store: &mut Store, title: &str, kind: TaskKind| {
        let mut new = NewTask::work(title, &format!("tickets/{title}.md"), "codex-reviewer");
        new.kind = kind;
        store
            .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
            .unwrap()
            .task_id
    };
    let older = add_task(&mut store, "older", TaskKind::Work);
    let review = add_task(&mut store, "review", TaskKind::Review);

    let reviewer = spawn_for(&mut store, &run, "codex-reviewer", Some(&review));
    let plain = spawn_for(&mut store, &run, "codex-reviewer", None);
    assert_eq!(claim_id(&mut store, &plain), Some(older.clone()));
    let late = spawn_for(&mut store, &run, "codex-reviewer", None);
    assert_eq!(claim_id(&mut store, &late), None, "the review is reserved");
    assert_eq!(claim_id(&mut store, &reviewer), Some(review.clone()));

    let review2 = add_task(&mut store, "review2", TaskKind::Review);
    let dead = spawn_for(&mut store, &run, "codex-reviewer", Some(&review2));
    store
        .conn()
        .execute(
            "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
            params![dead, WorkerStatus::NoTask.as_str()],
        )
        .unwrap();
    let next = spawn_for(&mut store, &run, "codex-reviewer", None);
    assert_eq!(claim_id(&mut store, &next), Some(review2));

    let other = add_task(&mut store, "other", TaskKind::Work);
    let missed = spawn_for(&mut store, &run, "codex-reviewer", Some(&review));
    assert_eq!(claim_id(&mut store, &missed), Some(other));

    let (mut store2, run2) = store_with_run(&dir.path().join("b"));
    let new = NewWorker {
        run_id: run2.run_id.clone(),
        persona: "codex-reviewer".into(),
        target_task_id: Some(older),
        ..Default::default()
    };
    assert!(store2.immediate(|tx| workers::insert(tx, &new)).is_err());
}

#[test]
fn a_spawn_takes_the_skills_of_its_target_or_of_each_task_it_can_claim() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let mut add_task = |title: &str, persona: &str, skills: &[&str], blocked_by: &[&str]| {
        let mut new = NewTask::work(title, &format!("tickets/{title}.md"), persona);
        new.skills = skills.iter().map(|s| s.to_string()).collect();
        new.blocked_by = blocked_by.iter().map(|s| s.to_string()).collect();
        store
            .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
            .unwrap()
            .task_id
    };
    add_task("a", "dev", &["tdd", "trace"], &[]);
    let target = add_task("b", "dev", &["check", "tdd"], &[]);
    add_task("c", "dev", &["debug"], &["T-1"]);
    add_task("d", "other", &["execute"], &[]);

    let plain = spawn_for(&mut store, &run, "dev", None);
    assert_eq!(
        skills_to_claim(store.conn(), &plain).unwrap(),
        ["check", "tdd", "trace"]
    );
    let aimed = spawn_for(&mut store, &run, "dev", Some(&target));
    assert_eq!(
        skills_to_claim(store.conn(), &aimed).unwrap(),
        ["check", "tdd"]
    );
    assert_eq!(
        skills_to_claim(store.conn(), &plain).unwrap(),
        ["tdd", "trace"],
        "the target is reserved"
    );
}

#[test]
fn trf_32_a_claim_with_no_task_ends_the_worker_and_tells_the_orchestrator() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let w = hire(&mut store, &run, "dev");
    assert!(matches!(
        store.immediate(|tx| claim(tx, &w)).unwrap(),
        ClaimOutcome::NoTask { .. }
    ));
    let worker = workers::get(store.conn(), &w).unwrap();
    assert_eq!(worker.status, WorkerStatus::NoTask.as_str());
    assert!(worker.ended_at.is_some(), "the worker ended");
    let (event, key, text, delivered): (String, String, String, Option<String>) = store
        .conn()
        .query_row(
            "SELECT event, key, text, delivered_at FROM outbox WHERE run_id = ?1",
            [&run.run_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(event, "no-task");
    assert_eq!(key, format!("{}:no-task:{w}", run.run_id));
    assert!(text.contains("found no task for persona dev"), "{text}");
    assert_eq!(delivered, None);
}

fn handing_off(store: &mut Store, run: &Run, dir: &std::path::Path) -> (String, Task, String) {
    queue(store, run, "a", "dev", |_| {});
    queue(store, run, "b", "dev", |n| n.priority = 50);
    let w = hire(store, run, "dev");
    let ClaimOutcome::Claimed(c) = store.immediate(|tx| claim(tx, &w)).unwrap() else {
        panic!("the worker claims b");
    };
    assert_eq!(c.task.title, "b");
    store
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO worktrees (worktree_id, task_id, worker_id, repo_root, path,
                    branch, base, status, origin, created_at)
                 VALUES ('wt1', ?1, ?2, '/repo', '/repo/.worktrees/b', 'fleet/b', 'main',
                    'open', 'native', ?3)",
                params![c.task.task_id, w, util::now()],
            )?;
            Ok(())
        })
        .unwrap();
    let path = dir.join("opus-1-whats-next.md");
    std::fs::write(&path, "# Handoff\n").unwrap();
    (w, c.task.clone(), path.to_string_lossy().into_owned())
}

fn archived(dir: &Path, task: &Task, worker: &str) -> PathBuf {
    dir.canonicalize()
        .unwrap()
        .join("evidence")
        .join(&task.task_id)
        .join(format!("{worker}-handoff.md"))
}

#[test]
fn trf_37_handoff_ends_the_worker_and_requeues_the_task_first_with_its_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let (w, b, path) = handing_off(&mut store, &run, dir.path());
    let out = store.immediate(|tx| handoff(tx, &w, &path)).unwrap();
    assert_eq!(out.worker.status, WorkerStatus::Incomplete.as_str());
    assert_eq!(out.worker.end_reason.as_deref(), Some("handed_off"));
    let copy = out.worker.handoff_path.as_deref().unwrap();
    assert_eq!(Path::new(copy), archived(dir.path(), &b, &w));
    assert_eq!(std::fs::read_to_string(copy).unwrap(), "# Handoff\n");
    assert!(out.worker.ended_at.is_some());
    assert_eq!(out.task.status, TaskStatus::Queued.as_str());
    assert_eq!(out.task.current_worker_id, None);
    let a = resolve(store.conn(), &run.run_id, "T-1").unwrap();
    assert!(
        out.task.priority < a.priority,
        "{} < {}",
        out.task.priority,
        a.priority
    );
    let (status, holder): (String, Option<String>) = store
        .conn()
        .query_row(
            "SELECT status, worker_id FROM worktrees WHERE worktree_id = 'wt1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((status.as_str(), holder), ("open", None));
    let (event, text): (String, String) = store
        .conn()
        .query_row(
            "SELECT event, text FROM outbox WHERE id = ?1",
            [out.wake_id.as_deref().expect("a new wake row")],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(event, "startable");
    assert!(
        text.contains(&format!("handed off {}", b.short())),
        "{text}"
    );
    assert!(text.contains("Spawn: dev x1"), "{text}");
    let plan = plan_workers(store.conn(), &run.run_id).unwrap();
    assert_eq!(plan[0].replaces, vec![w.clone()]);
}

#[test]
fn trf_37_the_next_claim_takes_the_task_its_worktree_and_the_handoff_path() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let (w, b, path) = handing_off(&mut store, &run, dir.path());
    store.immediate(|tx| handoff(tx, &w, &path)).unwrap();
    let next = hire(&mut store, &run, "dev");
    let ClaimOutcome::Claimed(c) = store.immediate(|tx| claim(tx, &next)).unwrap() else {
        panic!("the replacement claims");
    };
    assert_eq!(c.task.task_id, b.task_id, "the handed-off task comes first");
    assert_eq!(
        c.handoff_path.as_deref().map(Path::new),
        Some(archived(dir.path(), &b, &w).as_path())
    );
    assert_eq!(c.worktree.as_deref(), Some("/repo/.worktrees/b"));
    assert_eq!(c.attempt, 2);
}

#[test]
fn trf_37_a_claim_after_an_attempt_that_did_not_hand_off_has_no_handoff_path() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let (w, _, _) = handing_off(&mut store, &run, dir.path());
    store
        .immediate(|tx| {
            workers::end(tx, &w, WorkerStatus::Incomplete, "reaped", None)?;
            requeue(tx, &resolve(tx, &run.run_id, "T-2")?.task_id, "reaped")
        })
        .unwrap();
    let next = hire(&mut store, &run, "dev");
    let ClaimOutcome::Claimed(c) = store.immediate(|tx| claim(tx, &next)).unwrap() else {
        panic!("the replacement claims");
    };
    assert_eq!(c.handoff_path, None);
}

#[test]
fn trf_37_handoff_refuses_a_missing_file_and_a_worker_with_no_running_task() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let (w, _, path) = handing_off(&mut store, &run, dir.path());
    let missing = dir.path().join("nope.md");
    let err = store
        .immediate(|tx| handoff(tx, &w, &missing.to_string_lossy()))
        .unwrap_err();
    assert!(format!("{err:#}").contains("does not exist"), "{err:#}");
    let worker = workers::get(store.conn(), &w).unwrap();
    assert_eq!(worker.status, WorkerStatus::Working.as_str());
    let idle = hire(&mut store, &run, "dev");
    let err = store.immediate(|tx| handoff(tx, &idle, &path)).unwrap_err();
    assert!(format!("{err:#}").contains("holds no task"), "{err:#}");
    store.immediate(|tx| handoff(tx, &w, &path)).unwrap();
    assert!(store.immediate(|tx| handoff(tx, &w, &path)).is_err());
}
