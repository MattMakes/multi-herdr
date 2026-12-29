use std::cell::RefCell;
use std::fs::File;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use horch_core::procid;
use horch_core::taskledger::model::{Actor, StopRequester};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::stop::{self, Panes, Processes, ReapReport};
use horch_core::taskledger::supervisor::{self, Ended};
use horch_core::taskledger::tasks::{self, ClaimOutcome, NewTask, Task};
use horch_core::taskledger::wakes::{self, Cause};
use horch_core::taskledger::watchdog::{self, Checked, Observation, Observer};
use horch_core::taskledger::workers::{self, NewWorker, Worker};
use horch_core::taskledger::Store;
use serde_json::{json, Value};

const HELD: &str = "operator: safeguard stop: the operator decides";

const TEN_MINUTES: Duration = Duration::from_secs(600);

struct World {
    dir: tempfile::TempDir,
    store: Store,
    run: Run,
    worker: String,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let mut task = NewTask::work("feature", "tickets/feature.md", "opus");
        task.fallback = Some("codex-reviewer".into());
        let run = store
            .immediate(|tx| {
                let run = runs::create(tx, dir.path(), &new)?;
                tasks::add(tx, &run, &task, Actor::Orchestrator)?;
                Ok(run)
            })
            .unwrap();
        let mut w = World {
            dir,
            store,
            run,
            worker: String::new(),
        };
        w.worker = w.hire();
        w
    }

    fn hire(&mut self) -> String {
        let new = NewWorker {
            run_id: self.run.run_id.clone(),
            persona: "opus".into(),
            role: Some("opus-1".into()),
            harness: Some("claude".into()),
            ..Default::default()
        };
        self.store
            .immediate(|tx| {
                let id = workers::insert(tx, &new)?;
                workers::supervisor_started(tx, &id, 4242, Some(1))?;
                workers::agent_started(tx, &id, 4243, Some(2))?;
                let claimed = tasks::claim(tx, &id)?;
                assert!(matches!(claimed, ClaimOutcome::Claimed(_)));
                Ok(id)
            })
            .unwrap()
    }

    fn transcript(&self, entries: &[Value], quiet_for: Duration) {
        let path: PathBuf = self.dir.path().join(format!("{}.jsonl", self.worker));
        let lines: Vec<String> = entries.iter().map(Value::to_string).collect();
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
        let file = File::options().append(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() - quiet_for).unwrap();
        self.store
            .conn()
            .execute(
                "UPDATE workers SET transcript_path = ?2 WHERE worker_id = ?1",
                [self.worker.as_str(), path.to_str().unwrap()],
            )
            .unwrap();
    }

    fn check(&mut self, herdr_status: &str) -> Vec<Checked> {
        let pane = Pane(herdr_status.into());
        watchdog::check_run(&mut self.store, &self.run, &pane, false).unwrap()
    }

    fn reap(&mut self) -> ReapReport {
        let by = StopRequester::Watchdog;
        stop::reap(
            &mut self.store,
            &self.worker,
            by,
            "silent",
            &NoPane,
            &Gone::default(),
            Duration::ZERO,
        )
        .unwrap()
    }

    fn task(&self) -> Task {
        tasks::resolve(self.store.conn(), &self.run.run_id, "T-1").unwrap()
    }

    fn wake_after(&mut self, report: &ReapReport) -> String {
        let run = &self.run;
        self.store
            .immediate(|tx| wakes::decide(tx, run, &Cause::Reaped(report)))
            .unwrap()
            .unwrap()
            .text
    }
}

struct Pane(String);

impl Observer for Pane {
    fn observe(&self, _: &Worker) -> Observation {
        Observation {
            agent_alive: true,
            herdr_status: Some(self.0.clone()),
            ..Default::default()
        }
    }
}

struct NoPane;

impl Panes for NoPane {
    fn exists(&self, _: &str) -> bool {
        false
    }
    fn close(&self, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct Gone(RefCell<Vec<u32>>);

impl Processes for Gone {
    fn is_same(&self, pid: u32, _: u64) -> bool {
        !self.0.borrow().contains(&pid)
    }
    fn exists(&self, pid: u32) -> bool {
        !self.0.borrow().contains(&pid)
    }
    fn stop_same(&self, pid: u32, _: u64, _: procid::Stop) -> bool {
        self.0.borrow_mut().push(pid);
        true
    }
}

fn turn(stop_reason: &str) -> Value {
    json!({"type": "assistant", "isSidechain": false,
           "message": {"role": "assistant", "content": [], "stop_reason": stop_reason}})
}

fn notice() -> Value {
    json!({"type": "user", "isSidechain": false, "isMeta": true, "refusalRetry": true,
           "message": {"role": "user", "content": "Your response above was stopped by a safety classifier"}})
}

fn bookkeeping() -> Value {
    json!({"type": "cost-state"})
}

fn stopped() -> Vec<Value> {
    vec![turn("tool_use"), turn("refusal"), notice(), bookkeeping()]
}

#[test]
fn a_reaped_worker_that_a_safeguard_stopped_leaves_its_task_held_for_the_operator() {
    let mut w = World::new();
    w.transcript(&stopped(), TEN_MINUTES);
    let report = w.reap();
    let task = w.task();
    assert_eq!(task.held_reason.as_deref(), Some(HELD));
    assert_eq!(task.claimable_by.as_deref(), Some("opus"));
    assert!(tasks::startable(w.store.conn(), &w.run.run_id)
        .unwrap()
        .is_empty());
    let wake = w.wake_after(&report);
    assert!(
        wake.starts_with("[horch] QUESTION: T-1 is held: safeguard stop"),
        "{wake}"
    );
    assert!(!wake.contains("ledger fallback"), "{wake}");
}

#[test]
fn an_agent_that_exits_after_a_safeguard_stop_leaves_its_task_held_for_the_operator() {
    let mut w = World::new();
    w.transcript(&stopped(), Duration::ZERO);
    let db = w.store.path().to_path_buf();
    let ended = supervisor::agent_exited(&db, &w.worker, Some(0)).unwrap();
    assert_eq!(ended, Ended::SafeguardStop { task: "T-1".into() });
    assert_eq!(w.task().held_reason.as_deref(), Some(HELD));
}

#[test]
fn a_refusal_with_no_retry_is_a_safeguard_stop_too() {
    let mut w = World::new();
    w.transcript(&[turn("tool_use"), turn("refusal")], TEN_MINUTES);
    w.reap();
    assert_eq!(w.task().held_reason.as_deref(), Some(HELD));
}

#[test]
fn a_codex_turn_that_ended_at_the_cyber_policy_is_a_safeguard_stop_until_the_next_turn() {
    let ended = |error: Value| json!({"type": "event_msg", "payload": {"type": "task_complete", "error": error}});
    let started = json!({"type": "event_msg", "payload": {"type": "task_started"}});
    let policy = || ended(json!({"message": "", "codex_error_info": "cyber_policy"}));
    for (entries, held) in [
        (vec![started.clone(), policy()], Some(HELD)),
        (vec![policy(), started.clone()], None),
        (vec![started, ended(Value::Null)], None),
    ] {
        let mut w = World::new();
        w.transcript(&entries, TEN_MINUTES);
        w.reap();
        assert_eq!(w.task().held_reason.as_deref(), held, "{entries:?}");
    }
}

#[test]
fn a_stop_names_its_task_as_queued_again_only_when_it_is() {
    for (entries, requeued) in [(stopped(), None), (vec![turn("tool_use")], Some("T-1"))] {
        let mut w = World::new();
        w.transcript(&entries, TEN_MINUTES);
        let report = w.reap();
        assert_eq!(report.stop.requeued.as_deref(), requeued);
    }
}

#[test]
fn a_worker_that_went_on_after_a_safeguard_stop_is_queued_again() {
    let mut w = World::new();
    let mut entries = stopped();
    entries.push(turn("end_turn"));
    w.transcript(&entries, TEN_MINUTES);
    assert_eq!(w.check("blocked"), []);
    w.reap();
    let task = w.task();
    assert_eq!((task.status.as_str(), task.held_reason), ("queued", None));
}

#[test]
fn a_stopped_subagent_does_not_hold_the_task_of_its_worker() {
    let mut w = World::new();
    let mut refused = turn("refusal");
    refused["isSidechain"] = json!(true);
    w.transcript(&[turn("tool_use"), refused], TEN_MINUTES);
    w.reap();
    assert_eq!(w.task().held_reason, None);
}

#[test]
fn a_requeue_by_the_orchestrator_releases_the_hold_with_all_attempts_left() {
    let mut w = World::new();
    w.transcript(&stopped(), TEN_MINUTES);
    w.reap();
    let task = w.task();
    let released = w
        .store
        .immediate(|tx| tasks::requeue_by_operator(tx, &task, "the operator says go"))
        .unwrap();
    assert_eq!(released.held_reason, None);
    assert_eq!(released.attempt_floor, released.attempts);
    w.worker = w.hire();
    w.transcript(&[turn("tool_use")], TEN_MINUTES);
    w.reap();
    let task = w.task();
    assert_eq!(task.held_reason, None);
    assert_eq!(task.claimable_by.as_deref(), Some("opus"));
}

#[test]
fn the_watchdog_ends_a_stopped_worker_before_its_next_check_is_due() {
    let mut w = World::new();
    w.transcript(&stopped(), TEN_MINUTES);
    let checked = w.check("blocked");
    assert_eq!(checked.len(), 1);
    assert_eq!(
        (checked[0].verdict.as_str(), checked[0].note.as_str()),
        ("dead", "safeguard stop: the operator decides")
    );
    let pane = Pane("blocked".into());
    let second_look = watchdog::recheck_dead(&mut w.store, &w.run, &pane, &w.worker).unwrap();
    assert_eq!(second_look, None);
}

#[test]
fn the_watchdog_leaves_a_worker_alone_while_claude_can_still_retry() {
    let mut w = World::new();
    w.transcript(&stopped(), Duration::from_secs(60));
    assert_eq!(w.check("blocked"), [], "the stop is only 60 s old");
    w.transcript(&stopped(), TEN_MINUTES);
    assert_eq!(w.check("working"), [], "the retry runs");
}
