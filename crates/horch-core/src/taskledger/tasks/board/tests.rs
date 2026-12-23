use super::*;
use crate::taskledger::tasks::tests::{hire, queue, store_with_run};
use crate::taskledger::tasks::{claim, ClaimOutcome};

#[test]
fn trf_31_a_task_with_no_worker_of_its_persona_holds_no_slot() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    queue(&mut store, &run, "x", "x", |n| {
        n.parallel = false;
        n.priority = 1;
        n.own = vec!["src/a.rs".into()];
    });
    queue(&mut store, &run, "y", "y", |n| {
        n.own = vec!["src/a.rs".into()]
    });
    let start: Vec<String> = startable(store.conn(), &run.run_id)
        .unwrap()
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert_eq!(
        start,
        vec!["x", "y"],
        "both show, so plan-workers asks for both"
    );
    let wy = hire(&mut store, &run, "y");
    let ClaimOutcome::Claimed(c) = store.immediate(|tx| claim(tx, &wy)).unwrap() else {
        panic!("the y worker claims y: x holds no slot");
    };
    assert_eq!(c.task.title, "y");
}

#[test]
fn trf_31_a_task_with_a_starting_worker_of_its_persona_holds_its_slot() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    queue(&mut store, &run, "x", "x", |n| {
        n.parallel = false;
        n.priority = 1;
    });
    queue(&mut store, &run, "y", "y", |_| {});
    hire(&mut store, &run, "x");
    let wy = hire(&mut store, &run, "y");
    let waits = waits(store.conn(), &run.run_id).unwrap();
    assert_eq!(waits.len(), 1, "{waits:?}");
    assert_eq!(waits[0].0.title, "y");
    assert!(matches!(
        store.immediate(|tx| claim(tx, &wy)).unwrap(),
        ClaimOutcome::NoTask { .. }
    ));
}
