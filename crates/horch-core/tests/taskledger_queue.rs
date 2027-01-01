use std::path::Path;

use horch_core::skills::SkillCatalog;
use horch_core::taskledger::model::{Actor, WorkerStatus};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, ClaimOutcome, NewTask, Wait};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;

fn ledger() -> (tempfile::TempDir, Store, Run) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let run = store
        .immediate(|tx| {
            runs::create(
                tx,
                Path::new("/repo"),
                &NewRun {
                    slug: "r1".into(),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    (dir, store, run)
}

fn add(
    store: &mut Store,
    run: &Run,
    title: &str,
    persona: &str,
    f: impl FnOnce(&mut NewTask),
) -> tasks::Task {
    let mut t = NewTask::work(title, &format!("tickets/{title}.md"), persona);
    f(&mut t);
    store
        .immediate(|tx| tasks::add(tx, run, &t, Actor::Orchestrator))
        .unwrap()
}

fn worker(store: &mut Store, run: &Run, persona: &str) -> String {
    store
        .immediate(|tx| {
            let id = workers::insert(
                tx,
                &NewWorker {
                    run_id: run.run_id.clone(),
                    persona: persona.into(),
                    role: Some(format!("{persona}-x")),
                    ..Default::default()
                },
            )?;
            workers::supervisor_started(tx, &id, 4242, Some(1))?;
            workers::agent_started(tx, &id, 4243, Some(2))?;
            Ok(id)
        })
        .unwrap()
}

fn claim(store: &mut Store, w: &str) -> ClaimOutcome {
    store.immediate(|tx| tasks::claim(tx, w)).unwrap()
}

fn claimed_seq(o: &ClaimOutcome) -> Option<i64> {
    match o {
        ClaimOutcome::Claimed(c) => Some(c.task.seq),
        ClaimOutcome::NoTask { .. } => None,
    }
}

fn finish(store: &mut Store, task_id: &str) {
    store
        .immediate(|tx| {
            tx.execute(
                "UPDATE tasks SET status = 'done' WHERE task_id = ?1",
                [task_id],
            )?;
            Ok(())
        })
        .unwrap();
}

#[test]
fn a_blocked_task_waits_for_its_blocker() {
    let (_d, mut s, run) = ledger();
    let a = add(&mut s, &run, "a", "opus", |_| {});
    let b = add(&mut s, &run, "b", "opus", |t| {
        t.blocked_by = vec!["T-1".into()]
    });
    let w1 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w1)), Some(1));
    let w2 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w2)), None, "B is blocked");
    let waits = tasks::waits(s.conn(), &run.run_id).unwrap();
    assert!(matches!(&waits[0].1, Wait::BlockedBy { task, .. } if task == "T-1"));
    finish(&mut s, &a.task_id);
    let w3 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w3)), Some(b.seq));
}

#[test]
fn an_exclusive_task_runs_alone() {
    let (_d, mut s, run) = ledger();
    add(&mut s, &run, "a", "opus", |_| {});
    add(&mut s, &run, "x", "opus", |t| t.parallel = false);
    add(&mut s, &run, "c", "opus", |_| {});
    let w1 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w1)), Some(1));
    let w2 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w2)), Some(3));
    let w3 = worker(&mut s, &run, "opus");
    assert_eq!(
        claimed_seq(&claim(&mut s, &w3)),
        None,
        "X waits for A and C"
    );
}

#[test]
fn nothing_starts_beside_a_running_exclusive_task() {
    let (_d, mut s, run) = ledger();
    add(&mut s, &run, "x", "opus", |t| t.parallel = false);
    add(&mut s, &run, "b", "opus", |_| {});
    let w1 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w1)), Some(1));
    let w2 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w2)), None);
}

#[test]
fn two_tasks_never_hold_one_file() {
    let (_d, mut s, run) = ledger();
    add(&mut s, &run, "a", "opus", |t| {
        t.own = vec!["src/parse".into()]
    });
    add(&mut s, &run, "b", "opus", |t| {
        t.own = vec!["src/parse/json.rs".into()]
    });
    add(&mut s, &run, "c", "opus", |t| {
        t.own = vec!["src/parser.rs".into()]
    });
    let w1 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w1)), Some(1));
    let w2 = worker(&mut s, &run, "opus");
    assert_eq!(
        claimed_seq(&claim(&mut s, &w2)),
        Some(3),
        "src/parser.rs does not overlap"
    );
    let plan = tasks::plan_workers(s.conn(), &run.run_id).unwrap();
    assert!(plan.is_empty() || plan[0].startable == 0, "{plan:?}");
}

#[test]
fn a_queued_task_behind_a_task_with_its_file_waits_on_the_file() {
    let (_d, mut s, run) = ledger();
    add(&mut s, &run, "a", "opus", |t| {
        t.own = vec!["crates/horch/src/cmd/taskledger.rs".into()]
    });
    add(&mut s, &run, "b", "opus", |t| {
        t.own = vec!["crates/horch/src/cmd/taskledger.rs".into()]
    });
    worker(&mut s, &run, "opus");
    let waits = tasks::waits(s.conn(), &run.run_id).unwrap();
    assert_eq!(waits.len(), 1, "{waits:?}");
    assert_eq!(waits[0].0.short(), "T-2");
    assert_eq!(
        waits[0].1,
        Wait::FileHeld {
            path: "crates/horch/src/cmd/taskledger.rs".into(),
            by: "T-1".into()
        }
    );
}

#[test]
fn only_the_named_persona_claims_until_fallback() {
    let (_d, mut s, run) = ledger();
    let t = add(&mut s, &run, "a", "opus", |t| {
        t.fallback = Some("sonnet".into())
    });
    let ws = worker(&mut s, &run, "sonnet");
    assert!(matches!(claim(&mut s, &ws), ClaimOutcome::NoTask { .. }));
    let st = workers::get(s.conn(), &ws).unwrap();
    assert_eq!(st.status, WorkerStatus::NoTask.as_str());
    s.immediate(|tx| tasks::fallback(tx, &t, "opus pool refused"))
        .unwrap();
    let ws2 = worker(&mut s, &run, "sonnet");
    assert_eq!(claimed_seq(&claim(&mut s, &ws2)), Some(1));
}

#[test]
fn no_task_names_the_supervisor_pid() {
    let (_d, mut s, run) = ledger();
    let w = worker(&mut s, &run, "opus");
    match claim(&mut s, &w) {
        ClaimOutcome::NoTask { tell, .. } => {
            assert!(
                tell.contains("NOTE: No task for opus. I exit. PID 4242."),
                "{tell}"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_map_with_a_cycle_queues_nothing() {
    let (_d, mut s, run) = ledger();
    let mut a = NewTask::work("a", "a.md", "opus");
    a.blocked_by = vec!["02".into()];
    let mut b = NewTask::work("b", "b.md", "opus");
    b.blocked_by = vec!["01".into()];
    let err = s
        .immediate(|tx| {
            tasks::add_many(
                tx,
                &run,
                &[("01".into(), a.clone()), ("02".into(), b.clone())],
                Actor::Orchestrator,
            )
        })
        .unwrap_err();
    assert!(format!("{err:#}").contains("cycle"), "{err:#}");
    assert!(tasks::of_run(s.conn(), &run.run_id).unwrap().is_empty());
}

#[test]
fn a_map_queues_with_its_blockers() {
    let (_d, mut s, run) = ledger();
    let a = NewTask::work("a", "a.md", "opus");
    let mut b = NewTask::work("b", "b.md", "opus");
    b.blocked_by = vec!["01".into()];
    let c = NewTask::work("c", "c.md", "sonnet");
    let out = s
        .immediate(|tx| {
            tasks::add_many(
                tx,
                &run,
                &[("02".into(), b), ("01".into(), a), ("03".into(), c)],
                Actor::Orchestrator,
            )
        })
        .unwrap();
    assert_eq!(out.len(), 3);
    let b = out.iter().find(|t| t.title == "b").unwrap();
    let blockers = tasks::blockers(s.conn(), &b.task_id).unwrap();
    assert_eq!(blockers.len(), 1);
    assert_eq!(blockers[0].title, "a");
    let plan = tasks::plan_workers(s.conn(), &run.run_id).unwrap();
    let opus = plan.iter().find(|p| p.persona == "opus").unwrap();
    assert_eq!((opus.startable, opus.spawn), (1, 1));
}

#[test]
fn an_unknown_blocker_is_refused() {
    let (_d, mut s, run) = ledger();
    let mut t = NewTask::work("a", "a.md", "opus");
    t.blocked_by = vec!["T-9".into()];
    let err = s
        .immediate(|tx| tasks::add(tx, &run, &t, Actor::Orchestrator))
        .unwrap_err();
    assert_eq!(err.to_string(), "no task 'T-9' in this run");
    let queued: i64 = s
        .conn()
        .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(queued, 0, "the refused task was not queued");
}

#[test]
fn plan_workers_subtracts_workers_on_their_way() {
    let (_d, mut s, run) = ledger();
    add(&mut s, &run, "a", "opus", |_| {});
    add(&mut s, &run, "b", "opus", |_| {});
    worker(&mut s, &run, "opus");
    let plan = tasks::plan_workers(s.conn(), &run.run_id).unwrap();
    assert_eq!(plan[0].startable, 2);
    assert_eq!(plan[0].on_the_way, 1);
    assert_eq!(plan[0].spawn, 1);
}

#[test]
fn eight_racing_claims_take_exactly_three_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let mut s = Store::open(&path).unwrap();
    let run = s
        .immediate(|tx| {
            runs::create(
                tx,
                Path::new("/repo"),
                &NewRun {
                    slug: "race".into(),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    for n in 0..3 {
        add(&mut s, &run, &format!("t{n}"), "opus", |_| {});
    }
    let ids: Vec<String> = (0..8).map(|_| worker(&mut s, &run, "opus")).collect();
    drop(s);
    let handles: Vec<_> = ids
        .into_iter()
        .map(|id| {
            let path = path.clone();
            std::thread::spawn(move || {
                let mut s = Store::open(&path).unwrap();
                s.immediate(|tx| tasks::claim(tx, &id)).unwrap()
            })
        })
        .collect();
    let outcomes: Vec<ClaimOutcome> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let mut won: Vec<i64> = outcomes.iter().filter_map(claimed_seq).collect();
    won.sort();
    assert_eq!(won, vec![1, 2, 3]);
    let s = Store::open(&path).unwrap();
    for t in tasks::of_run(s.conn(), &run.run_id).unwrap() {
        let working: i64 = s
            .conn()
            .query_row(
                "SELECT count(*) FROM workers WHERE task_id = ?1 AND status = 'working'",
                [&t.task_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(working, 1, "{}", t.short());
    }
}

#[test]
fn a_cancelled_task_is_finished_and_not_claimable() {
    let (_d, mut s, run) = ledger();
    let t = add(&mut s, &run, "a", "opus", |_| {});
    s.immediate(|tx| tasks::cancel(tx, &t, "dropped")).unwrap();
    let w = worker(&mut s, &run, "opus");
    assert!(matches!(claim(&mut s, &w), ClaimOutcome::NoTask { .. }));
}

#[test]
fn shared_checkout_tasks_run_one_at_a_time() {
    use horch_core::taskledger::model::WorktreeMode;
    let (_d, mut s, run) = ledger();
    add(&mut s, &run, "a", "opus", |t| {
        t.worktree_mode = WorktreeMode::Shared
    });
    add(&mut s, &run, "b", "opus", |t| {
        t.worktree_mode = WorktreeMode::Shared
    });
    add(&mut s, &run, "c", "opus", |_| {});
    worker(&mut s, &run, "opus");
    let plan = tasks::plan_workers(s.conn(), &run.run_id).unwrap();
    assert_eq!(
        plan[0].startable, 2,
        "T-1 and the worktree task T-3: {plan:?}"
    );
    let waits = tasks::waits(s.conn(), &run.run_id).unwrap();
    assert_eq!(waits.len(), 1, "{waits:?}");
    assert_eq!(waits[0].0.short(), "T-2");
    assert!(
        waits[0]
            .1
            .to_string()
            .starts_with("exclusive: shared checkout"),
        "{}",
        waits[0].1
    );
    let w1 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w1)), Some(1));
    let w2 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w2)), Some(3));
    let w3 = worker(&mut s, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut s, &w3)), None, "T-2 waits for T-1");
}

#[test]
fn an_agent_that_exits_on_its_last_attempt_holds_the_task() {
    use horch_core::taskledger::supervisor::{self, Ended};
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&db).unwrap();
    let run = store
        .immediate(|tx| {
            runs::create(
                tx,
                Path::new("/repo"),
                &NewRun {
                    slug: "r1".into(),
                    thresholds: runs::Thresholds {
                        max_attempts: Some(2),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )
        })
        .unwrap();
    let t = add(&mut store, &run, "a", "opus", |_| {});
    let first = worker(&mut store, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut store, &first)), Some(1));
    assert_eq!(
        supervisor::agent_exited(&db, &first, Some(1)).unwrap(),
        Ended::Requeued {
            task: "T-1".into(),
            persona: "opus".into()
        }
    );
    let second = worker(&mut store, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut store, &second)), Some(1));
    assert_eq!(
        supervisor::agent_exited(&db, &second, Some(1)).unwrap(),
        Ended::Held { task: "T-1".into() }
    );
    let held = tasks::get(store.conn(), &t.task_id).unwrap();
    assert_eq!(held.status, "queued");
    assert_eq!(held.held_reason.as_deref(), Some("2 attempts failed"));
    assert!(tasks::startable(store.conn(), &run.run_id)
        .unwrap()
        .is_empty());
    let third = worker(&mut store, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut store, &third)), None);
}

fn ledger_with_max_attempts(max: i64) -> (tempfile::TempDir, Store, Run) {
    let (dir, mut store, run) = ledger();
    store
        .immediate(|tx| {
            tx.execute(
                "UPDATE runs SET max_attempts = ?2 WHERE run_id = ?1",
                rusqlite::params![run.run_id, max],
            )?;
            Ok(())
        })
        .unwrap();
    (dir, store, run)
}

fn with_fallback(task: &mut NewTask) {
    task.fallback = Some("sonnet".into());
}

fn fail_an_attempt(store: &mut Store, run: &Run, persona: &str, end: &str) -> tasks::Requeue {
    let w = worker(store, run, persona);
    assert_eq!(claimed_seq(&claim(store, &w)), Some(1), "{persona} claims");
    store
        .immediate(|tx| {
            workers::end(tx, &w, WorkerStatus::Incomplete, end, None)?;
            let task = workers::get(tx, &w)?.task_id.unwrap();
            tasks::requeue(tx, &task, end)
        })
        .unwrap()
}

fn hand_off_an_attempt(dir: &Path, store: &mut Store, run: &Run, persona: &str) {
    let w = worker(store, run, persona);
    assert_eq!(claimed_seq(&claim(store, &w)), Some(1), "{persona} claims");
    let handoff = dir.join("whats-next.md");
    std::fs::write(&handoff, "# Handoff\n").unwrap();
    store
        .immediate(|tx| tasks::handoff(tx, &w, handoff.to_str().unwrap()))
        .unwrap();
}

fn assert_waits_for(store: &Store, task: &tasks::Task, persona: &str) {
    let now = tasks::get(store.conn(), &task.task_id).unwrap();
    assert_eq!(now.claimable_by.as_deref(), Some(persona));
    assert_eq!(now.held_reason, None);
    assert_eq!(now.status, "queued");
}

fn assert_held(store: &Store, task: &tasks::Task, reason: &str) {
    let now = tasks::get(store.conn(), &task.task_id).unwrap();
    assert_eq!(now.held_reason.as_deref(), Some(reason));
    assert_eq!(now.status, "queued");
}

#[test]
fn two_failed_attempts_move_the_task_to_its_fallback_and_the_third_holds_it() {
    let (_d, mut s, run) = ledger();
    let t = add(&mut s, &run, "a", "opus", with_fallback);

    let first = fail_an_attempt(&mut s, &run, "opus", "stalled");
    assert_eq!(first, tasks::Requeue::Queued);
    assert_waits_for(&s, &t, "opus");

    let second = fail_an_attempt(&mut s, &run, "opus", "process gone");
    assert_eq!(second, tasks::Requeue::Queued);
    assert_waits_for(&s, &t, "sonnet");

    let third = fail_an_attempt(&mut s, &run, "sonnet", "stalled again");
    assert_eq!(third, tasks::Requeue::Held);
    assert_held(&s, &t, "3 attempts failed");
}

#[test]
fn an_automatic_move_to_the_fallback_records_the_ends_as_an_event_of_horch() {
    let (_d, mut s, run) = ledger();
    let t = add(&mut s, &run, "a", "opus", with_fallback);
    fail_an_attempt(&mut s, &run, "opus", "stalled");
    fail_an_attempt(&mut s, &run, "opus", "process gone");

    let reason = "2 attempts of opus failed: stalled; process gone";
    let moved = tasks::get(s.conn(), &t.task_id).unwrap();
    assert_eq!(moved.fallback_reason.as_deref(), Some(reason));
    let event: (String, String) = s
        .conn()
        .query_row(
            "SELECT actor, text FROM events WHERE task_id = ?1 AND kind = 'fallback'",
            [&t.task_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        event,
        (
            Actor::Horch.as_str().to_string(),
            format!("T-1 moves to fallback sonnet: {reason}")
        )
    );
}

#[test]
fn two_failed_attempts_hold_a_task_that_has_no_other_persona() {
    let (_d, mut s, run) = ledger();
    let t = add(&mut s, &run, "a", "opus", |_| {});
    let first = fail_an_attempt(&mut s, &run, "opus", "stalled");
    assert_eq!(first, tasks::Requeue::Queued);
    let second = fail_an_attempt(&mut s, &run, "opus", "stalled");
    assert_eq!(second, tasks::Requeue::Held);
    assert_held(&s, &t, "2 attempts failed");
}

#[test]
fn a_handoff_is_not_a_failed_attempt() {
    let (dir, mut s, run) = ledger();
    let t = add(&mut s, &run, "a", "opus", |_| {});
    hand_off_an_attempt(dir.path(), &mut s, &run, "opus");
    hand_off_an_attempt(dir.path(), &mut s, &run, "opus");
    let first = fail_an_attempt(&mut s, &run, "opus", "stalled");
    assert_eq!(first, tasks::Requeue::Queued);
    assert_waits_for(&s, &t, "opus");
    hand_off_an_attempt(dir.path(), &mut s, &run, "opus");
    let second = fail_an_attempt(&mut s, &run, "opus", "stalled");
    assert_eq!(second, tasks::Requeue::Held);
    assert_held(&s, &t, "2 attempts failed");
}

#[test]
fn the_attempt_limit_of_the_run_holds_a_task_before_it_reaches_its_fallback() {
    let (_d, mut s, run) = ledger_with_max_attempts(2);
    let t = add(&mut s, &run, "a", "opus", with_fallback);
    fail_an_attempt(&mut s, &run, "opus", "stalled");
    let second = fail_an_attempt(&mut s, &run, "opus", "stalled");
    assert_eq!(second, tasks::Requeue::Held);
    assert_held(&s, &t, "2 attempts failed");
}

#[test]
fn two_failed_attempts_of_the_fallback_hold_the_task_under_a_higher_limit() {
    let (_d, mut s, run) = ledger_with_max_attempts(9);
    let t = add(&mut s, &run, "a", "opus", with_fallback);
    fail_an_attempt(&mut s, &run, "opus", "stalled");
    fail_an_attempt(&mut s, &run, "opus", "stalled");
    let third = fail_an_attempt(&mut s, &run, "sonnet", "stalled");
    assert_eq!(third, tasks::Requeue::Queued);
    assert_waits_for(&s, &t, "sonnet");
    let fourth = fail_an_attempt(&mut s, &run, "sonnet", "stalled");
    assert_eq!(fourth, tasks::Requeue::Held);
    assert_held(&s, &t, "4 attempts failed");
}

#[test]
fn a_requeue_of_a_held_task_starts_the_count_of_failed_attempts_again() {
    let (_d, mut s, run) = ledger();
    let t = add(&mut s, &run, "a", "opus", |_| {});
    fail_an_attempt(&mut s, &run, "opus", "stalled");
    fail_an_attempt(&mut s, &run, "opus", "stalled");
    let held = tasks::get(s.conn(), &t.task_id).unwrap();
    s.immediate(|tx| tasks::repeat_by_operator(tx, &held, "the host restarted"))
        .unwrap();
    let next = fail_an_attempt(&mut s, &run, "opus", "stalled");
    assert_eq!(next, tasks::Requeue::Queued);
    assert_waits_for(&s, &t, "opus");
}

const TICKET: &str = "# a\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `opus` · fallback `sonnet`\n**Kind:** feature\n**Check:** `true`\n**Own:** `src/a.rs`\n";

fn held_with_a_ticket_file() -> (tempfile::TempDir, Store, Run, tasks::Task) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let new_run = NewRun {
        slug: "r1".into(),
        ..Default::default()
    };
    let run = store
        .immediate(|tx| runs::create(tx, dir.path(), &new_run))
        .unwrap();
    std::fs::create_dir(dir.path().join("tickets")).unwrap();
    std::fs::write(dir.path().join("tickets/a.md"), TICKET).unwrap();
    let t = add(&mut store, &run, "a", "opus", |t| {
        with_fallback(t);
        t.ticket_snapshot = Some(TICKET.into());
    });
    for persona in ["opus", "opus", "sonnet"] {
        fail_an_attempt(&mut store, &run, persona, "stalled");
    }
    assert_held(&store, &t, "3 attempts failed");
    (dir, store, run, t)
}

fn refresh_with(dir: &Path, store: &mut Store, task: &tasks::Task, text: &str) {
    std::fs::write(dir.join("tickets/a.md"), text).unwrap();
    let catalog = SkillCatalog::bundled().unwrap();
    let now = tasks::get(store.conn(), &task.task_id).unwrap();
    store
        .immediate(|tx| tasks::refresh(tx, &now, &catalog))
        .unwrap();
}

fn operator_requeues(store: &mut Store, task: &tasks::Task) -> anyhow::Result<tasks::Task> {
    let now = tasks::get(store.conn(), &task.task_id).unwrap();
    store.immediate(|tx| tasks::requeue_by_operator(tx, &now, "again"))
}

#[test]
fn a_requeue_with_no_change_after_failed_attempts_is_refused_and_names_each_choice() {
    let (_d, mut s, _run, t) = held_with_a_ticket_file();
    let refused = operator_requeues(&mut s, &t).unwrap_err().to_string();
    assert_eq!(
        refused,
        "T-1 is held: 3 attempts failed. Its ticket and its persona are those of the last attempt, \
         so a requeue repeats the same try. Choose 1:\n\
         - find the cause: horch ledger add --file <ticket> --primary researcher\n\
         - change the ticket: edit tickets/a.md, then horch ledger refresh T-1, then horch ledger requeue T-1 \"<reason>\"\n\
         - cancel it: horch ledger cancel T-1 \"<reason>\"\n\
         - repeat it with no change: horch ledger requeue T-1 --same \"<why>\""
    );
    assert_held(&s, &t, "3 attempts failed");
}

#[test]
fn a_refused_requeue_offers_the_fallback_while_it_is_not_in_use() {
    let (_d, mut s, run) = ledger_with_max_attempts(1);
    let t = add(&mut s, &run, "a", "opus", with_fallback);
    fail_an_attempt(&mut s, &run, "opus", "stalled");
    let refused = operator_requeues(&mut s, &t).unwrap_err().to_string();
    assert!(
        refused.contains(
            "\n- move it to its fallback sonnet: horch ledger fallback T-1 \"<reason>\", \
             then horch ledger requeue T-1 \"<reason>\"\n"
        ),
        "{refused}"
    );
}

#[test]
fn a_refused_requeue_offers_no_refresh_for_a_task_without_a_ticket_file() {
    let (_d, mut s, run) = ledger_with_max_attempts(1);
    let t = add(&mut s, &run, "a", "opus", |t| {
        t.task_file = tasks::ONE_OFF_TICKET.into()
    });
    fail_an_attempt(&mut s, &run, "opus", "stalled");
    let refused = operator_requeues(&mut s, &t).unwrap_err().to_string();
    assert!(!refused.contains("horch ledger refresh"), "{refused}");
    assert!(refused.contains("horch ledger cancel T-1"), "{refused}");
}

#[test]
fn a_changed_ticket_lets_a_task_with_failed_attempts_be_requeued() {
    let (dir, mut s, _run, t) = held_with_a_ticket_file();
    let changed = format!("{TICKET}\nUse the other parser.\n");
    refresh_with(dir.path(), &mut s, &t, &changed);
    operator_requeues(&mut s, &t).unwrap();
    assert_waits_for(&s, &t, "sonnet");
}

#[test]
fn a_refresh_that_ends_at_the_ticket_of_the_last_attempt_is_no_change() {
    let (dir, mut s, _run, t) = held_with_a_ticket_file();
    refresh_with(dir.path(), &mut s, &t, TICKET);
    assert!(operator_requeues(&mut s, &t).is_err());
    let changed = format!("{TICKET}\nUse the other parser.\n");
    refresh_with(dir.path(), &mut s, &t, &changed);
    refresh_with(dir.path(), &mut s, &t, TICKET);
    assert!(operator_requeues(&mut s, &t).is_err());
    assert_held(&s, &t, "3 attempts failed");
}

#[test]
fn a_ticket_change_before_the_last_attempt_does_not_count_for_the_next_requeue() {
    let (dir, mut s, run, t) = held_with_a_ticket_file();
    let changed = format!("{TICKET}\nUse the other parser.\n");
    refresh_with(dir.path(), &mut s, &t, &changed);
    operator_requeues(&mut s, &t).unwrap();
    fail_an_attempt(&mut s, &run, "sonnet", "stalled");
    fail_an_attempt(&mut s, &run, "sonnet", "stalled");
    assert_held(&s, &t, "2 attempts failed");
    assert!(operator_requeues(&mut s, &t).is_err());
}

#[test]
fn a_move_to_the_fallback_lets_a_task_with_failed_attempts_be_requeued() {
    let (_d, mut s, run) = ledger_with_max_attempts(1);
    let t = add(&mut s, &run, "a", "opus", with_fallback);
    fail_an_attempt(&mut s, &run, "opus", "stalled");
    let held = tasks::get(s.conn(), &t.task_id).unwrap();
    s.immediate(|tx| tasks::fallback(tx, &held, "opus stalls"))
        .unwrap();
    operator_requeues(&mut s, &t).unwrap();
    assert_waits_for(&s, &t, "sonnet");
}

#[test]
fn a_repeat_with_no_change_is_queued_and_records_why() {
    let (_d, mut s, _run, t) = held_with_a_ticket_file();
    let held = tasks::get(s.conn(), &t.task_id).unwrap();
    let empty = s.immediate(|tx| tasks::repeat_by_operator(tx, &held, " "));
    assert!(empty.is_err());
    s.immediate(|tx| tasks::repeat_by_operator(tx, &held, "the host restarted"))
        .unwrap();
    assert_waits_for(&s, &t, "sonnet");
    let text: String = s
        .conn()
        .query_row(
            "SELECT text FROM events WHERE kind = 'requeued' ORDER BY event_id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        text,
        "T-1 is queued again by the operator with no change: the host restarted"
    );
}

#[test]
fn a_cancelled_task_and_an_operator_hold_are_requeued_without_a_change() {
    let (_d, mut s, run) = ledger();
    let t = add(&mut s, &run, "a", "opus", |_| {});
    fail_an_attempt(&mut s, &run, "opus", "stalled");
    let queued = tasks::get(s.conn(), &t.task_id).unwrap();
    s.immediate(|tx| tasks::hold(tx, &queued, "wait")).unwrap();
    operator_requeues(&mut s, &t).unwrap();
    assert_waits_for(&s, &t, "opus");
    let queued = tasks::get(s.conn(), &t.task_id).unwrap();
    s.immediate(|tx| tasks::cancel(tx, &queued, "not now"))
        .unwrap();
    operator_requeues(&mut s, &t).unwrap();
    assert_waits_for(&s, &t, "opus");
}

const TO_VERSION_2: &str = "DROP INDEX workers_by_project;
         ALTER TABLE workers DROP COLUMN project_root;
         ALTER TABLE workers DROP COLUMN step_back_record_id;
         DROP TABLE schema_moves;
         DROP INDEX workers_by_run;
         DROP INDEX workers_by_task;
         DROP INDEX workers_by_target;
         DROP INDEX workers_by_role;
         DROP INDEX workers_by_status;
         DROP INDEX checks_by_worker;
         DROP INDEX tasks_by_parent;
         DROP INDEX worktrees_by_task;
         DROP INDEX outbox_by_run;
         DROP TABLE task_loops;
         DROP TABLE task_gates;
         DROP TABLE task_commits;
         DROP TABLE worktree_group_tasks;
         DROP INDEX worktrees_one_open_group;
         ALTER TABLE worktrees DROP COLUMN group_name;
         ALTER TABLE tasks DROP COLUMN worktree_group;
         DROP TABLE search_hits;
         DROP TABLE searches;
         DROP TABLE run_merges;
         DROP TABLE compactions;
         DROP TABLE task_changed_files;
         DROP TABLE task_conflicts;
         DROP TABLE run_states;
         DROP TABLE task_waits;
         DROP TABLE run_files;
         DROP INDEX events_by_mail;
         ALTER TABLE events DROP COLUMN mail_id;
         ALTER TABLE events DROP COLUMN from_role;
         ALTER TABLE events DROP COLUMN to_role;
         ALTER TABLE events DROP COLUMN ref_path;
         ALTER TABLE workers DROP COLUMN controller_worker_id;
         ALTER TABLE workers DROP COLUMN brief_path;
         ALTER TABLE workers DROP COLUMN requested_persona;
         ALTER TABLE workers DROP COLUMN substituted_from;
         ALTER TABLE workers DROP COLUMN substitution_reason;
         ALTER TABLE tasks DROP COLUMN supersedes_task_id;
         ALTER TABLE runs DROP COLUMN auto_spawn_paused;
         ALTER TABLE runs DROP COLUMN auto_spawn_paused_reason;
         ALTER TABLE runs DROP COLUMN auto_merge;
         ALTER TABLE runs DROP COLUMN merge_method;
         ALTER TABLE runs DROP COLUMN pr_merged_at;
         ALTER TABLE runs DROP COLUMN pr_merge_commit;
         ALTER TABLE outbox DROP COLUMN dropped_at;
         ALTER TABLE task_steps DROP COLUMN answers_path;
         ALTER TABLE tasks DROP COLUMN category;
         DROP TABLE skill_steps;
         ALTER TABLE runs DROP COLUMN title;
         ALTER TABLE tasks DROP COLUMN skills;
         ALTER TABLE workers DROP COLUMN backend;
         DROP INDEX session_records_by_slug;
         DROP TABLE session_records;
         DROP INDEX outbox_undelivered;
         DROP TABLE outbox;
         DROP INDEX run_gates_by_tip;
         DROP TABLE run_gates;
         ALTER TABLE tasks DROP COLUMN work_kind;
         ALTER TABLE tasks DROP COLUMN review_mode;
         ALTER TABLE tasks DROP COLUMN ticket_snapshot;
         ALTER TABLE tasks DROP COLUMN ticket_sha;
         ALTER TABLE tasks DROP COLUMN check_none;
         ALTER TABLE runs DROP COLUMN default_check;
         ALTER TABLE runs DROP COLUMN pr_declined_reason;
         ALTER TABLE runs DROP COLUMN orchestrator_stopped_at;
         ALTER TABLE runs DROP COLUMN orchestrator_respawns;
         ALTER TABLE runs DROP COLUMN last_respawn_at;
         ALTER TABLE workers DROP COLUMN handoff_path;
         ALTER TABLE workers DROP COLUMN target_task_id;
         ALTER TABLE worktrees DROP COLUMN bytes;
         ALTER TABLE worktrees DROP COLUMN bytes_measured_at;
         ALTER TABLE worktrees DROP COLUMN archive_ref;
         ALTER TABLE worktrees DROP COLUMN decision;
         ALTER TABLE worktrees DROP COLUMN decided_at;
         ALTER TABLE worktrees DROP COLUMN bytes_freed;
         ALTER TABLE runs DROP COLUMN max_attempts;
         ALTER TABLE tasks DROP COLUMN held_reason;
         ALTER TABLE tasks DROP COLUMN attempt_floor;
         ALTER TABLE runs DROP COLUMN watchdog_version;
         ALTER TABLE runs DROP COLUMN watchdog_exe;
         PRAGMA user_version = 2;";

#[test]
fn a_schema_2_ledger_migrates_forward_and_keeps_its_rows() {
    let (dir, mut store, run) = ledger();
    let t = add(&mut store, &run, "a", "opus", |_| {});
    let w = worker(&mut store, &run, "opus");
    assert_eq!(claimed_seq(&claim(&mut store, &w)), Some(1));
    drop(store);
    assert_eq!(
        horch_core::taskledger::schema::VERSION,
        17,
        "undo the new version in TO_VERSION_2 (version 8 needs no undo: it builds task_steps again from its rows)"
    );
    let path = dir.path().join("ledger.sqlite3");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(TO_VERSION_2).unwrap();
    drop(conn);

    let store = Store::open(&path).unwrap();
    let v: i64 = store
        .conn()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, horch_core::taskledger::schema::VERSION);
    let migrated = runs::get(store.conn(), &run.run_id).unwrap();
    assert_eq!(migrated.slug, "r1");
    assert_eq!(migrated.max_attempts, 3);
    let task = tasks::get(store.conn(), &t.task_id).unwrap();
    assert_eq!(task.status, "running");
    assert_eq!(task.attempts, 1);
    assert_eq!(task.current_worker_id.as_deref(), Some(w.as_str()));
    assert_eq!(task.held_reason, None);
    assert_eq!(task.attempt_floor, 0);
}
