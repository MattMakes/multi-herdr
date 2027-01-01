use super::*;
use crate::taskledger::orchestrator_heartbeat::Lists;
use crate::taskledger::runs::Run;
use crate::taskledger::tasks::tests::{hire, queue, store_with_run};
use crate::taskledger::tasks::{
    self, claim, plan_workers, reserve_for_group, reserve_for_worktree, skills_to_claim,
    spawn_refusal, ClaimOutcome,
};
use crate::taskledger::{watchdog, Store};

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

const STEPS: &[&str] = &[
    "**Persona:** primary `dev`\n**Fan-out:** `x/MAP.md`\n**Team:** `dev`",
    "**Orchestrator:** decide",
    "**Fan-out:** `x/MAP.md`\n**Orchestrator:** plan\n**Team:** `dev`",
];

struct World {
    _dir: tempfile::TempDir,
    store: Store,
    run: Run,
    step: Task,
}

const WRONG: &[&str] = &[
    "**Orchestrator:** Decide",
    "**Persona:** primary `dev`\n**Orchestrator:** decide",
    "**Persona:** primary `dev`\n\n**Orchestrator:** decide",
    "**Persona:** primary `dev`\n**Orchestrater:** decide",
    "**Persona:** primary `dev`\n- **Member:** 2 x `dev`",
    "**Kind:** report\n**Member:** 13 x `dev`\n**Teamwork:** same",
    "**Kind:** report\n**Member:** 2 x `dev`\n**Teamwork:** same · at least 5",
    "**Kind:** feature\n**Member:** 2 x `dev`",
    "**Kind:** report\n**Teamwork:** same",
];

fn world(fields: &str) -> World {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let step = queue(&mut store, &run, "step", "dev", |new| {
        new.skills = vec!["tdd".into()];
        new.ticket_snapshot = Some(format!(
            "# 01: A\n\n<!-- horch-ticket: 1 -->\n{fields}\n\n## Goal\n\nWrite `a-{{member}}.md`.\n"
        ));
    });
    World {
        _dir: dir,
        store,
        run,
        step,
    }
}

impl World {
    fn worker_sent_to_the_step(&mut self) -> String {
        let worker = hire(&mut self.store, &self.run, "dev");
        self.store
            .conn()
            .execute(
                "UPDATE workers SET target_task_id = ?2 WHERE worker_id = ?1",
                [&worker, &self.step.task_id],
            )
            .unwrap();
        worker
    }

    fn assert_no_worker_is_asked_for(&self) {
        let (conn, run) = (self.store.conn(), &self.run);
        assert_eq!(tasks::startable(conn, &run.run_id).unwrap(), []);
        assert_eq!(plan_workers(conn, &run.run_id).unwrap(), []);
        assert_eq!(
            watchdog::startable_nudge(conn, run, &util::now()).unwrap(),
            None
        );
        let lists = Lists::read(conn, run, &util::now(), &|_| None).unwrap();
        assert_eq!(lists.startable, Vec::<String>::new());
    }

    fn assert_the_worker_gets_nothing(&mut self, worker: &str) {
        let conn = self.store.conn();
        assert!(spawn_refusal(conn, &self.run.run_id, worker)
            .unwrap()
            .is_some());
        assert_eq!(skills_to_claim(conn, worker).unwrap(), Vec::<String>::new());
        assert_eq!(reserve_for_worktree(conn, worker).unwrap(), None);
        assert_eq!(reserve_for_group(conn, worker).unwrap(), None);
        let claimed = self.store.immediate(|tx| claim(tx, worker)).unwrap();
        assert!(
            matches!(claimed, ClaimOutcome::NoTask { .. }),
            "{claimed:?}"
        );
    }
}

#[test]
fn no_path_gives_a_step_of_the_orchestrator_or_a_wrong_ticket_to_a_worker() {
    for fields in STEPS.iter().chain(WRONG) {
        let mut w = world(fields);
        w.assert_no_worker_is_asked_for();
        let free = hire(&mut w.store, &w.run, "dev");
        w.assert_the_worker_gets_nothing(&free);
        let sent = w.worker_sent_to_the_step();
        w.assert_the_worker_gets_nothing(&sent);
        let step = tasks::get(w.store.conn(), &w.step.task_id).unwrap();
        assert_eq!((step.status.as_str(), step.attempts), ("queued", 0));
    }
}

#[test]
fn a_step_that_the_operator_held_and_released_stays_with_the_orchestrator() {
    for fields in STEPS {
        let mut w = world(fields);
        let step = w.step.clone();
        w.store
            .immediate(|tx| {
                let held = tasks::hold(tx, &step, "wait")?;
                tasks::requeue_by_operator(tx, &held, "go")
            })
            .unwrap();
        w.assert_no_worker_is_asked_for();
    }
}

#[test]
fn a_wrong_ticket_waits_for_the_orchestrator_with_the_reason_and_the_repair() {
    for fields in WRONG {
        let w = world(fields);
        let waits = waits(w.store.conn(), &w.run.run_id).unwrap();
        let Some((_, Wait::Orchestrator { next })) = waits.first() else {
            panic!("{fields}: {waits:?}");
        };
        assert!(next.contains("horch ledger refresh T-1"), "{next}");
        let open = orchestrator_steps::open(w.store.conn(), &w.run).unwrap();
        assert_eq!(open.len(), 1, "{fields}");
    }
}
