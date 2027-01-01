use std::collections::BTreeMap;
use std::path::Path;

use horch_core::review::notes::ReviewTarget;
use horch_core::review::store::{active_reviews, ReviewStore};
use horch_core::taskledger::model::{
    Actor, RunActivityState, SpawnRefusalReason, TaskKind, TaskWaitReason, WorktreeMode,
};
use horch_core::taskledger::run_state::{
    self, Observed, RunStateClassification, RunStateInput, RunStateSpan,
};
use horch_core::taskledger::runs::{self, Gate, NewRun, Run};
use horch_core::taskledger::tasks::{self, NewTask, Task};
use horch_core::taskledger::wait_reason::{self, SpawnRefusal, TaskWait};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;

const NOW: &str = "2026-12-20T10:00:00Z";
const LATER: &str = "2026-12-20T10:05:00Z";
const BASE: &str = "aaaa";
const TIP: &str = "bbbb";

struct World {
    dir: tempfile::TempDir,
    store: Store,
    run: Run,
    tip: Option<&'static str>,
}

fn world_of(new: NewRun) -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir(&root).unwrap();
    let run = store.immediate(|tx| runs::create(tx, &root, &new)).unwrap();
    World {
        dir,
        store,
        run,
        tip: Some(BASE),
    }
}

fn new_run() -> NewRun {
    NewRun {
        slug: "r1".into(),
        run_branch: Some("fleet/r1".into()),
        base_commit: Some(BASE.into()),
        ..Default::default()
    }
}

fn world() -> World {
    world_of(new_run())
}

fn remote_world(auto_merge: bool) -> World {
    let w = world_of(NewRun {
        remote: Some("origin".into()),
        auto_merge,
        ..new_run()
    });
    w.add("a", |_| {});
    w.set("T-1", "status = 'done'");
    w.set_run("pr_number = 7, pr_url = 'u'");
    w
}

fn refusal(reason: SpawnRefusalReason, cause: &str) -> SpawnRefusal {
    SpawnRefusal {
        reason,
        cause_ref: Some(cause.into()),
    }
}

fn wait(reason: TaskWaitReason, sub: Option<&str>, cause: Option<&str>) -> TaskWait {
    TaskWait {
        reason,
        sub_reason: sub.map(Into::into),
        cause_ref: cause.map(Into::into),
    }
}

fn state(state: RunActivityState, kind: &str, item: &str) -> RunStateClassification {
    RunStateClassification {
        state,
        item_kind: Some(kind.into()),
        item_ref: Some(item.into()),
    }
}

fn working() -> RunStateClassification {
    RunStateClassification {
        state: RunActivityState::Working,
        item_kind: None,
        item_ref: None,
    }
}

impl World {
    fn add(&self, name: &str, shape: impl FnOnce(&mut NewTask)) -> Task {
        let mut new = NewTask::work(name, &format!("{name}.md"), "dev");
        shape(&mut new);
        tasks::add(self.store.conn(), &self.run, &new, Actor::Orchestrator).unwrap()
    }

    fn task(&self, key: &str) -> Task {
        tasks::resolve(self.store.conn(), &self.run.run_id, key).unwrap()
    }

    fn set(&self, key: &str, assignments: &str) {
        self.store
            .conn()
            .execute(
                &format!("UPDATE tasks SET {assignments} WHERE task_id = ?1"),
                [self.task(key).task_id],
            )
            .unwrap();
    }

    fn set_run(&self, assignments: &str) {
        self.store
            .conn()
            .execute(
                &format!("UPDATE runs SET {assignments} WHERE run_id = ?1"),
                [&self.run.run_id],
            )
            .unwrap();
    }

    fn worker(&self, role: &str, status: &str, target: Option<&str>) -> String {
        let new = NewWorker {
            run_id: self.run.run_id.clone(),
            persona: "dev".into(),
            role: Some(role.into()),
            target_task_id: target.map(|t| self.task(t).task_id),
            ..Default::default()
        };
        let id = workers::insert(self.store.conn(), &new).unwrap();
        self.store
            .conn()
            .execute(
                "UPDATE workers SET status = ?2, spawned_at = ?3 WHERE worker_id = ?1",
                [&id, status, NOW],
            )
            .unwrap();
        id
    }

    fn ask(&self, worker_id: &str, reason: &str, at: &str) {
        self.store
            .conn()
            .execute(
                "INSERT INTO worker_waits (worker_id, kind, reason, started_at, deadline)
                 VALUES (?1, 'question', ?2, ?3, '2026-12-27T10:00:00Z')",
                [worker_id, reason, at],
            )
            .unwrap();
    }

    fn worktree(&self, key: &str, name: &str, status: &str) {
        let path = self.dir.path().join(name);
        std::fs::create_dir(&path).unwrap();
        self.store
            .conn()
            .execute(
                "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, origin, created_at)
                 VALUES (?1, ?2, '/repo', ?3, 'b', 'main', ?4, 'native', ?5)",
                [
                    name,
                    &self.task(key).task_id,
                    path.to_str().unwrap(),
                    status,
                    NOW,
                ],
            )
            .unwrap();
    }

    fn pass_gate(&self, exit_code: i64) {
        runs::record_gate(
            self.store.conn(),
            &Gate {
                gate_id: 0,
                run_id: self.run.run_id.clone(),
                tip_sha: TIP.into(),
                command: "true".into(),
                exit_code: Some(exit_code),
                log_path: None,
                started_at: NOW.into(),
                ended_at: Some(NOW.into()),
            },
        )
        .unwrap();
    }

    fn refusals(&self, given: &[(&str, SpawnRefusal)]) -> BTreeMap<String, Vec<SpawnRefusal>> {
        let mut by_task: BTreeMap<String, Vec<SpawnRefusal>> = BTreeMap::new();
        for (key, refusal) in given {
            by_task
                .entry(self.task(key).task_id)
                .or_default()
                .push(refusal.clone());
        }
        by_task
    }

    fn snapshot(&self, refusals: &[(&str, SpawnRefusal)]) -> wait_reason::WaitSnapshot {
        let refusals = self.refusals(refusals);
        wait_reason::load(self.store.conn(), &self.run.run_id, refusals, NOW).unwrap()
    }

    fn wait_of(&self, key: &str) -> TaskWait {
        self.refused_wait_of(key, &[])
    }

    fn refused_wait_of(&self, key: &str, refusals: &[(&str, SpawnRefusal)]) -> TaskWait {
        wait_reason::classify_task_waits(&self.snapshot(refusals))
            .remove(&self.task(key).task_id)
            .unwrap()
    }

    fn input(&self, refusals: &[(&str, SpawnRefusal)]) -> RunStateInput {
        let reviews = active_reviews(
            &self.dir.path().join("state"),
            &self.dir.path().join("repo"),
        )
        .unwrap();
        let observed = Observed {
            tip: self.tip,
            reviews: &reviews,
        };
        let waits = self.snapshot(refusals);
        run_state::load(self.store.conn(), &self.run.run_id, waits, &observed, NOW).unwrap()
    }

    fn state(&self) -> RunStateClassification {
        run_state::classify_run_state(&self.input(&[]))
    }

    fn refused_state(&self, refusals: &[(&str, SpawnRefusal)]) -> RunStateClassification {
        run_state::classify_run_state(&self.input(refusals))
    }

    fn reconcile_waits(&mut self, now: &str) {
        let snapshot = self.snapshot(&[]);
        let run_id = self.run.run_id.clone();
        self.store
            .immediate(|tx| wait_reason::reconcile(tx, &run_id, &snapshot, now))
            .unwrap();
    }

    fn reconcile_state(&mut self, now: &str) {
        let input = self.input(&[]);
        let run_id = self.run.run_id.clone();
        self.store
            .immediate(|tx| run_state::reconcile(tx, &run_id, &input, now))
            .unwrap();
    }

    fn wait_spans(&self) -> Vec<(String, String, Option<String>)> {
        let mut stmt = self
            .store
            .conn()
            .prepare("SELECT reason, started_at, ended_at FROM task_waits ORDER BY wait_id")
            .unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        rows.map(Result::unwrap).collect()
    }

    fn state_spans(&self) -> Vec<RunStateSpan> {
        run_state::spans(self.store.conn(), &self.run.run_id).unwrap()
    }
}

fn span(state: RunActivityState, started_at: &str, ended_at: Option<&str>) -> RunStateSpan {
    RunStateSpan {
        classification: RunStateClassification {
            state,
            item_kind: None,
            item_ref: None,
        },
        started_at: started_at.into(),
        ended_at: ended_at.map(Into::into),
    }
}

fn blocked_on(names: &[&str]) -> impl FnOnce(&mut NewTask) {
    let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    move |t| t.blocked_by = names
}

#[test]
fn a_held_task_names_the_kind_of_hold_and_its_text() {
    let w = world();
    w.add("a", |_| {});
    for (held, flavor) in [
        ("unlanded", wait_reason::HELD_UNLANDED),
        ("3 attempts failed", wait_reason::HELD_ATTEMPTS),
        ("operator: wait for the API", wait_reason::HELD_OPERATOR),
        ("gate: Go?", wait_reason::HELD_GATE),
    ] {
        w.set("T-1", &format!("held_reason = '{held}'"));
        assert_eq!(
            w.wait_of("T-1"),
            wait(TaskWaitReason::Held, Some(flavor), Some(held))
        );
    }
}

#[test]
fn a_fan_out_ticket_with_no_gate_waits_for_the_orchestrator_and_not_for_a_worker() {
    let w = world();
    w.add("a", |_| {});
    w.add("b", |t| {
        t.blocked_by = vec!["T-1".into()];
        t.ticket_snapshot = Some(
            "# 02: B\n\n<!-- horch-ticket: 1 -->\n**Fan-out:** `x/MAP.md`\n**Team:** `dev`\n"
                .into(),
        );
    });
    assert_eq!(w.wait_of("T-2").reason, TaskWaitReason::BlockedBy);
    w.set("T-1", "status = 'done'");
    assert_eq!(
        w.wait_of("T-2"),
        wait(
            TaskWaitReason::Held,
            Some(wait_reason::HELD_ORCHESTRATOR),
            Some("Queue the tickets of its map with horch ledger add-map x/MAP.md --into T-2")
        )
    );
    assert_eq!(
        w.state(),
        state(
            RunActivityState::WaitingOnOrchestrator,
            "orchestrator_step",
            "T-2"
        )
    );
}

#[test]
fn a_gate_is_blocked_until_every_blocker_is_done() {
    let w = world();
    w.add("a", |_| {});
    w.add("b", |t| {
        t.blocked_by = vec!["T-1".into()];
        t.gate = Some("Go?".into());
    });
    for status in ["running", "cancelled"] {
        w.set("T-1", &format!("status = '{status}'"));
        assert_eq!(
            w.wait_of("T-2"),
            wait(
                TaskWaitReason::BlockedBy,
                None,
                Some(&format!("T-1 ({status})"))
            )
        );
    }
    w.set("T-1", "status = 'done'");
    assert_eq!(w.wait_of("T-2").reason, TaskWaitReason::Held);
}

#[test]
fn a_hold_wins_over_an_unfinished_blocker() {
    let w = world();
    w.add("a", |_| {});
    w.add("b", blocked_on(&["T-1"]));
    w.set("T-2", "held_reason = 'operator: later'");
    assert_eq!(w.wait_of("T-2").reason, TaskWaitReason::Held);
}

#[test]
fn a_blocked_message_of_a_worker_is_not_a_hold() {
    let w = world();
    let t = w.add("a", |_| {});
    w.store
        .conn()
        .execute(
            "INSERT INTO events (at, run_id, task_id, actor, kind, text, mail_id, from_role, to_role)
             VALUES (?1, ?2, ?3, 'worker', 'blocked', 'BLOCKED: no key', '0a1b2c3d', 'dev-1', 'orchestrator')",
            [NOW, &w.run.run_id, &t.task_id],
        )
        .unwrap();
    assert_eq!(w.wait_of("T-1").reason, TaskWaitReason::NoWorkerSpawned);
    assert_eq!(
        w.state(),
        state(
            RunActivityState::WaitingOnOrchestrator,
            "startable_task",
            "T-1"
        )
    );
    tasks::hold(w.store.conn(), &t, "later").unwrap();
    assert_eq!(w.wait_of("T-1").reason, TaskWaitReason::Held);
}

#[test]
fn blocked_by_names_the_unfinished_blocker_with_the_lowest_number() {
    let w = world();
    for name in ["a", "b", "c"] {
        w.add(name, |_| {});
    }
    w.add("d", blocked_on(&["T-3", "T-2", "T-1"]));
    w.set("T-1", "status = 'done'");
    w.set("T-2", "held_reason = 'unlanded'");
    assert_eq!(
        w.wait_of("T-4"),
        wait(TaskWaitReason::BlockedBy, None, Some("T-2 (parked)"))
    );
}

#[test]
fn a_blocker_wins_over_an_exclusive_task() {
    let w = world();
    w.add("a", |t| t.parallel = false);
    w.add("b", blocked_on(&["T-1"]));
    w.set("T-1", "status = 'running'");
    assert_eq!(w.wait_of("T-2").reason, TaskWaitReason::BlockedBy);
}

#[test]
fn an_exclusive_task_on_either_side_makes_a_task_wait() {
    for (active_parallel, queued_parallel) in [(false, true), (true, false)] {
        let w = world();
        w.add("a", |t| t.parallel = active_parallel);
        w.add("b", |t| t.parallel = queued_parallel);
        w.set("T-1", "status = 'landing'");
        assert_eq!(
            w.wait_of("T-2"),
            wait(TaskWaitReason::Exclusive, None, Some("T-1"))
        );
    }
}

#[test]
fn an_exclusive_task_wins_over_a_shared_checkout() {
    let w = world();
    w.add("a", |t| {
        t.parallel = false;
        t.worktree_mode = WorktreeMode::Shared;
    });
    w.add("b", |t| t.worktree_mode = WorktreeMode::Shared);
    w.set("T-1", "status = 'running'");
    assert_eq!(w.wait_of("T-2").reason, TaskWaitReason::Exclusive);
}

#[test]
fn a_shared_checkout_wins_over_an_own_overlap() {
    let w = world();
    for name in ["a", "b"] {
        w.add(name, |t| {
            t.worktree_mode = WorktreeMode::Shared;
            t.own = vec!["src".into()];
        });
    }
    w.set("T-1", "status = 'running'");
    assert_eq!(
        w.wait_of("T-2"),
        wait(TaskWaitReason::SharedCheckout, None, Some("T-1"))
    );
}

#[test]
fn an_own_overlap_names_the_lowest_task_then_the_first_path() {
    let w = world();
    w.add("a", |t| t.own = vec!["src/z.rs".into(), "src/m.rs".into()]);
    w.add("b", |t| t.own = vec!["src/a.rs".into()]);
    w.add("c", |t| {
        t.own = vec!["src/z.rs".into(), "src/m.rs".into(), "src/a.rs".into()]
    });
    w.set("T-1", "status = 'running'");
    w.set("T-2", "status = 'running'");
    assert_eq!(
        w.wait_of("T-3"),
        wait(TaskWaitReason::OwnOverlap, None, Some("src/m.rs (T-1)"))
    );
}

#[test]
fn an_own_overlap_wins_over_a_worker_on_its_way() {
    let w = world();
    for name in ["a", "b"] {
        w.add(name, |t| t.own = vec!["src".into()]);
    }
    w.set("T-1", "status = 'running'");
    w.worker("dev-2", "starting", Some("T-2"));
    assert_eq!(w.wait_of("T-2").reason, TaskWaitReason::OwnOverlap);
}

#[test]
fn a_review_task_does_not_wait_for_active_work() {
    let w = world();
    w.add("a", |t| {
        t.parallel = false;
        t.own = vec!["src".into()];
    });
    w.add("b", |t| {
        t.kind = TaskKind::Review;
        t.own = vec!["src".into()];
    });
    w.set("T-1", "status = 'running'");
    assert_eq!(w.wait_of("T-2").reason, TaskWaitReason::NoWorkerSpawned);
}

#[test]
fn each_worker_on_its_way_covers_1_startable_task() {
    let w = world();
    for name in ["a", "b", "c"] {
        w.add(name, |_| {});
    }
    w.worker("dev-1", "spawning", Some("T-2"));
    w.worker("dev-2", "claiming", None);
    let on_its_way = |role| wait(TaskWaitReason::WorkerOnItsWay, None, Some(role));
    assert_eq!(w.wait_of("T-1"), on_its_way("dev-2"));
    assert_eq!(w.wait_of("T-2"), on_its_way("dev-1"));
    assert_eq!(w.wait_of("T-3").reason, TaskWaitReason::NoWorkerSpawned);
}

#[test]
fn a_worker_on_its_way_wins_over_a_refusal() {
    let w = world();
    w.add("a", |_| {});
    w.worker("dev-1", "starting", None);
    let refusals = [("T-1", refusal(SpawnRefusalReason::UsageLimit, "claude"))];
    assert_eq!(
        w.refused_wait_of("T-1", &refusals).reason,
        TaskWaitReason::WorkerOnItsWay
    );
}

#[test]
fn a_worker_that_stopped_checking_in_is_not_on_its_way() {
    let w = world();
    w.add("a", |_| {});
    let id = w.worker("dev-1", "starting", None);
    w.store
        .conn()
        .execute(
            "UPDATE workers SET spawned_at = '2026-12-20T09:00:00Z' WHERE worker_id = ?1",
            [&id],
        )
        .unwrap();
    assert_eq!(w.wait_of("T-1").reason, TaskWaitReason::NoWorkerSpawned);
}

#[test]
fn a_refusal_wins_over_no_worker_and_the_strictest_refusal_wins() {
    let w = world();
    w.add("a", |_| {});
    let strictest_first = [
        "foreign_ledger",
        "auto_spawn_paused",
        "usage_limit",
        "pool_pace",
        "load_limit",
        "worker_limit",
        "harness_unavailable",
    ];
    let mut refusals = Vec::new();
    for word in strictest_first.into_iter().rev() {
        let reason = SpawnRefusalReason::parse(word).unwrap();
        refusals.push(("T-1", refusal(reason, &format!("cause of {word}"))));
        assert_eq!(
            w.refused_wait_of("T-1", &refusals),
            wait(
                TaskWaitReason::SpawnRefused,
                Some(word),
                Some(&format!("cause of {word}"))
            )
        );
    }
}

#[test]
fn a_paused_run_refuses_the_spawn_with_the_reason_of_the_pause() {
    let w = world();
    w.add("a", |_| {});
    w.set_run("auto_spawn_paused = 1, auto_spawn_paused_reason = 'demo'");
    assert_eq!(
        w.wait_of("T-1"),
        wait(
            TaskWaitReason::SpawnRefused,
            Some("auto_spawn_paused"),
            Some("demo")
        )
    );
}

#[test]
fn a_startable_task_waits_for_the_startable_task_that_a_live_worker_takes_first() {
    let w = world();
    for name in ["a", "b"] {
        w.add(name, |t| t.own = vec!["src".into()]);
    }
    w.worker("dev-1", "starting", None);
    assert_eq!(w.wait_of("T-1").reason, TaskWaitReason::WorkerOnItsWay);
    assert_eq!(
        w.wait_of("T-2"),
        wait(TaskWaitReason::OwnOverlap, None, Some("src (T-1)"))
    );
}

#[test]
fn an_unchanged_wait_keeps_its_span_and_a_changed_one_opens_a_new_span() {
    let mut w = world();
    w.add("a", |_| {});
    w.reconcile_waits("2026-12-20T10:00:00Z");
    w.reconcile_waits("2026-12-20T10:01:00Z");
    assert_eq!(
        w.wait_spans(),
        [(
            "no_worker_spawned".into(),
            "2026-12-20T10:00:00Z".into(),
            None
        )]
    );
    w.set("T-1", "held_reason = 'operator: later'");
    w.reconcile_waits("2026-12-20T10:02:00Z");
    w.set("T-1", "held_reason = NULL, status = 'running'");
    w.reconcile_waits("2026-12-20T10:03:00Z");
    assert_eq!(
        w.wait_spans(),
        [
            (
                "no_worker_spawned".into(),
                "2026-12-20T10:00:00Z".into(),
                Some("2026-12-20T10:02:00Z".into())
            ),
            (
                "held".into(),
                "2026-12-20T10:02:00Z".into(),
                Some("2026-12-20T10:03:00Z".into())
            ),
        ]
    );
}

#[test]
fn a_new_cause_of_the_same_reason_opens_a_new_wait_span() {
    let mut w = world();
    w.add("a", |_| {});
    w.add("b", blocked_on(&["T-1"]));
    w.set("T-1", "status = 'running'");
    w.reconcile_waits(NOW);
    w.set("T-1", "status = 'landing'");
    w.reconcile_waits(LATER);
    assert_eq!(
        w.wait_spans(),
        [
            ("blocked_by".into(), NOW.into(), Some(LATER.into())),
            ("blocked_by".into(), LATER.into(), None),
        ]
    );
}

#[test]
fn a_run_works_while_a_worker_progresses_or_a_task_lands() {
    for status in ["working", "spawning", "starting", "claiming"] {
        let w = world();
        w.add("a", |_| {});
        w.worker("dev-1", status, None);
        assert_eq!(w.state(), working(), "{status}");
    }
    let w = world();
    w.add("a", |_| {});
    w.set("T-1", "status = 'landing'");
    assert_eq!(w.state(), working());
}

#[test]
fn work_wins_over_an_operator_item() {
    let w = world();
    w.add("a", |_| {});
    w.set("T-1", "held_reason = 'unlanded'");
    w.worker("dev-1", "working", None);
    assert_eq!(w.state(), working());
}

#[test]
fn each_hold_names_its_operator_item() {
    let w = world();
    w.add("a", |_| {});
    for (held, kind) in [
        ("unlanded", "held_task"),
        ("3 attempts failed", "held_task"),
        ("operator: later", "operator_hold"),
        ("gate: Go?", "workflow_gate"),
    ] {
        w.set("T-1", &format!("held_reason = '{held}'"));
        assert_eq!(
            w.state(),
            state(RunActivityState::WaitingOnOperator, kind, "T-1"),
            "{held}"
        );
    }
}

#[test]
fn a_question_for_the_operator_is_told_from_a_question_for_the_orchestrator() {
    for (text, for_operator) in [
        ("[dev-1] BLOCKED: hark-deps-missing: pandoc", true),
        ("[dev-1] QUESTION T-1: operator: buy a licence?", true),
        ("[dev-1] QUESTION: which operator: + or -?", false),
        ("[dev-1] BLOCKED: no key", false),
    ] {
        let w = world();
        w.add("a", |_| {});
        w.set("T-1", "status = 'running'");
        let id = w.worker("dev-1", "working", None);
        w.ask(&id, &format!("#0a1b2c3d {text}"), NOW);
        let expected = if for_operator {
            state(
                RunActivityState::WaitingOnOperator,
                "operator_question",
                "#0a1b2c3d dev-1",
            )
        } else {
            state(
                RunActivityState::WaitingOnOrchestrator,
                "worker_question",
                "#0a1b2c3d dev-1",
            )
        };
        assert_eq!(w.state(), expected, "{text}");
    }
}

fn failed_code_sweep(w: &World) {
    let t = w.add("a", |_| {});
    let id = w.worker("dev-1", "incomplete", None);
    w.set(
        "T-1",
        &format!("status = 'running', current_worker_id = '{id}'"),
    );
    w.store
        .conn()
        .execute(
            "INSERT INTO task_steps (task_id, worker_id, seq, name, status) VALUES (?1, ?2, 3, 'code-sweep', 'failed')",
            [&t.task_id, &id],
        )
        .unwrap();
    w.store
        .conn()
        .execute(
            "INSERT INTO outbox (id, run_id, event, key, text, created_at)
             VALUES ('1234567890', ?1, 'question', ?2, 'QUESTION: T-1 code-sweep', ?3)",
            [
                &w.run.run_id,
                &format!("{}:code-sweep:round-3:F1", t.task_id),
                NOW,
            ],
        )
        .unwrap();
}

#[test]
fn an_escalated_finding_waits_for_the_operator_until_the_code_sweep_passes() {
    let w = world();
    failed_code_sweep(&w);
    assert_eq!(
        w.state(),
        state(
            RunActivityState::WaitingOnOperator,
            "operator_question",
            "#12345678 horch"
        )
    );
    w.store
        .conn()
        .execute("UPDATE task_steps SET status = 'passed'", [])
        .unwrap();
    assert_eq!(w.state().state, RunActivityState::WaitingOnDependency);
}

#[test]
fn a_parked_worktree_without_a_decision_waits_for_the_operator() {
    let w = world();
    w.add("a", |_| {});
    w.set("T-1", "status = 'done'");
    w.worktree("T-1", "T1-parked", "unlanded");
    assert_eq!(
        w.state(),
        state(
            RunActivityState::WaitingOnOperator,
            "parked_worktree",
            "T1-parked"
        )
    );
    w.store
        .conn()
        .execute("UPDATE worktrees SET decision = 'KEEP'", [])
        .unwrap();
    assert_eq!(w.state().state, RunActivityState::FinishedButNotClosed);
}

fn open_review(w: &World, slug: &str) -> ReviewStore {
    let state_root = w.dir.path().join("state");
    let review = ReviewStore::new(
        &state_root,
        &w.dir.path().join("repo"),
        slug,
        ReviewTarget::Spec,
    );
    review.save_draft(&serde_json::json!({})).unwrap();
    review
}

#[test]
fn an_unsent_review_page_of_the_run_waits_for_the_operator() {
    let w = world();
    open_review(&w, "another-run");
    assert_eq!(w.state().state, RunActivityState::FinishedButNotClosed);
    let review = open_review(&w, "r1");
    assert_eq!(
        w.state(),
        state(RunActivityState::WaitingOnOperator, "review_gate", "spec")
    );
    review.save_sent(&serde_json::json!({})).unwrap();
    assert_eq!(w.state().state, RunActivityState::FinishedButNotClosed);
}

#[test]
fn an_open_pull_request_waits_for_the_operator_after_the_gate_passes() {
    let mut w = remote_world(false);
    let pr = state(RunActivityState::WaitingOnOperator, "pr_merge", "PR #7");
    assert_eq!(w.state(), pr, "no commits landed, so no gate is needed");
    w.tip = Some(TIP);
    w.pass_gate(1);
    assert_eq!(w.state().item_kind.as_deref(), Some("run_gate"));
    w.pass_gate(0);
    assert_eq!(w.state(), pr);
}

#[test]
fn a_merged_or_declined_pull_request_leaves_only_the_close() {
    for column in ["pr_merged_at", "pr_declined_reason"] {
        let w = remote_world(false);
        w.set_run(&format!("{column} = 'x'"));
        assert_eq!(
            w.state(),
            state(RunActivityState::FinishedButNotClosed, "run_open", "r1"),
            "{column}"
        );
    }
}

#[test]
fn an_open_task_keeps_the_pull_request_from_being_the_wait() {
    let w = remote_world(false);
    w.add("b", |_| {});
    assert_eq!(w.state().item_kind.as_deref(), Some("startable_task"));
}

#[test]
fn the_oldest_operator_item_wins_then_its_kind_then_its_name() {
    let w = world();
    for name in ["a", "b", "c", "d"] {
        w.add(name, |_| {});
    }
    w.set(
        "T-1",
        "held_reason = 'operator: x', updated_at = '2026-12-20T09:01:00Z'",
    );
    w.set(
        "T-2",
        "held_reason = 'unlanded', updated_at = '2026-12-20T09:00:00Z'",
    );
    w.set(
        "T-3",
        "held_reason = 'unlanded', updated_at = '2026-12-20T09:01:00Z'",
    );
    w.set(
        "T-4",
        "held_reason = 'unlanded', updated_at = '2026-12-20T09:01:00Z'",
    );
    let item = |kind, name| state(RunActivityState::WaitingOnOperator, kind, name);
    assert_eq!(w.state(), item("held_task", "T-2"));
    w.set("T-2", "status = 'done', held_reason = NULL");
    assert_eq!(w.state(), item("held_task", "T-3"));
    w.set("T-3", "status = 'done', held_reason = NULL");
    w.set("T-4", "status = 'done', held_reason = NULL");
    assert_eq!(w.state(), item("operator_hold", "T-1"));
}

#[test]
fn an_operator_item_wins_over_an_orchestrator_item() {
    let w = world();
    w.add("a", |_| {});
    w.add("b", |_| {});
    w.set("T-2", "held_reason = 'operator: later'");
    assert_eq!(w.state().state, RunActivityState::WaitingOnOperator);
}

#[test]
fn a_startable_task_without_a_worker_waits_for_the_orchestrator() {
    let w = world();
    w.add("a", |_| {});
    let expected = state(
        RunActivityState::WaitingOnOrchestrator,
        "startable_task",
        "T-1",
    );
    assert_eq!(w.state(), expected);
    w.set_run("auto_spawn_paused = 1");
    assert_eq!(w.state(), expected);
}

#[test]
fn a_cancelled_blocker_waits_for_the_orchestrator() {
    let w = world();
    w.add("a", |_| {});
    w.add("b", |_| {});
    w.add("c", blocked_on(&["T-1", "T-2"]));
    w.set("T-1", "status = 'running'");
    w.set("T-2", "status = 'cancelled'");
    assert_eq!(
        w.state(),
        state(
            RunActivityState::WaitingOnOrchestrator,
            "cancelled_blocker",
            "T-2"
        )
    );
}

#[test]
fn a_cancelled_fix_of_a_requeued_reporter_does_not_wait_for_the_orchestrator() {
    let w = world();
    w.add("a", |_| {});
    let reporter = w.task("T-1").task_id;
    w.add("fix", |t| t.parent_task_id = Some(reporter));
    w.set("T-1", "attempts = 1");
    w.set("T-2", "status = 'cancelled'");
    w.store
        .conn()
        .execute(
            "INSERT INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
            [w.task("T-1").task_id, w.task("T-2").task_id],
        )
        .unwrap();
    let refusals = [("T-1", refusal(SpawnRefusalReason::UsageLimit, "claude"))];
    assert_eq!(
        w.refused_state(&refusals).state,
        RunActivityState::WaitingOnCapacity
    );
}

#[test]
fn landed_commits_without_a_passing_gate_wait_for_the_orchestrator() {
    let mut w = world();
    w.add("a", |_| {});
    w.set("T-1", "status = 'done'");
    w.tip = Some(TIP);
    assert_eq!(
        w.state(),
        RunStateClassification {
            state: RunActivityState::WaitingOnOrchestrator,
            item_kind: Some("run_gate".into()),
            item_ref: None,
        }
    );
}

#[test]
fn a_run_without_a_recorded_base_commit_needs_the_gate() {
    let w = world_of(NewRun {
        base_commit: None,
        ..new_run()
    });
    assert_eq!(w.state().item_kind.as_deref(), Some("run_gate"));
}

#[test]
fn an_auto_merge_run_waits_for_the_orchestrator_to_merge() {
    let w = remote_world(true);
    assert_eq!(
        w.state(),
        state(
            RunActivityState::WaitingOnOrchestrator,
            "auto_merge",
            "PR #7"
        )
    );
}

#[test]
fn an_orchestrator_item_wins_over_a_capacity_limit() {
    let w = world();
    w.add("a", |_| {});
    w.add("b", |_| {});
    let refusals = [("T-1", refusal(SpawnRefusalReason::LoadLimit, "load 12"))];
    assert_eq!(
        w.refused_state(&refusals),
        state(
            RunActivityState::WaitingOnOrchestrator,
            "startable_task",
            "T-2"
        )
    );
}

#[test]
fn each_capacity_refusal_is_a_capacity_wait() {
    let w = world();
    w.add("a", |_| {});
    for word in [
        "usage_limit",
        "pool_pace",
        "load_limit",
        "worker_limit",
        "harness_unavailable",
    ] {
        let reason = SpawnRefusalReason::parse(word).unwrap();
        assert_eq!(
            w.refused_state(&[("T-1", refusal(reason, "cause"))]),
            state(RunActivityState::WaitingOnCapacity, word, "cause")
        );
    }
}

#[test]
fn a_capacity_limit_wins_over_a_dependency() {
    let w = world();
    w.add("a", |_| {});
    w.add("b", blocked_on(&["T-1"]));
    w.set("T-1", "priority = 200");
    let refusals = [("T-1", refusal(SpawnRefusalReason::PoolPace, "claude 1.8x"))];
    assert_eq!(
        w.refused_state(&refusals).state,
        RunActivityState::WaitingOnCapacity
    );
}

type Shape<'a> = &'a dyn Fn(&mut NewTask);

#[test]
fn queued_tasks_that_all_wait_for_other_tasks_are_a_dependency_wait() {
    let shared = |t: &mut NewTask| t.worktree_mode = WorktreeMode::Shared;
    let exclusive = |t: &mut NewTask| t.parallel = false;
    let overlapping = |t: &mut NewTask| t.own = vec!["src".into()];
    let blocked = |t: &mut NewTask| t.blocked_by = vec!["T-1".into()];
    let cases: [(Shape, Shape, &str, &str); 4] = [
        (&|_| {}, &blocked, "blocked_by", "T-1 (running)"),
        (&exclusive, &|_| {}, "exclusive", "T-1"),
        (&shared, &shared, "shared_checkout", "T-1"),
        (&overlapping, &overlapping, "own_overlap", "src (T-1)"),
    ];
    for (first, second, kind, item) in cases {
        let w = world();
        w.add("a", first);
        w.add("b", second);
        w.set("T-1", "status = 'running'");
        assert_eq!(
            w.state(),
            state(RunActivityState::WaitingOnDependency, kind, item)
        );
    }
}

#[test]
fn a_running_task_without_a_live_worker_is_not_a_finished_run() {
    let w = world();
    w.add("a", |_| {});
    w.set("T-1", "status = 'running'");
    assert_eq!(
        w.state(),
        state(
            RunActivityState::WaitingOnDependency,
            "task_in_flight",
            "T-1"
        )
    );
}

#[test]
fn a_run_with_nothing_left_to_do_is_finished_but_not_closed() {
    let finished = state(RunActivityState::FinishedButNotClosed, "run_open", "r1");
    let mut w = world();
    w.add("a", |_| {});
    w.set("T-1", "status = 'done'");
    assert_eq!(w.state(), finished, "no commits landed");
    w.tip = Some(TIP);
    w.pass_gate(0);
    assert_eq!(w.state(), finished, "local only, with a passing gate");
}

#[test]
fn an_unchanged_run_state_keeps_its_span_and_a_changed_one_opens_a_new_span() {
    let mut w = world();
    w.add("a", |_| {});
    w.reconcile_state("2026-12-20T10:00:00Z");
    w.reconcile_state("2026-12-20T10:01:00Z");
    assert_eq!(w.state_spans().len(), 1);
    w.set("T-1", "held_reason = 'unlanded'");
    w.reconcile_state("2026-12-20T10:02:00Z");
    let spans = w.state_spans();
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].started_at, "2026-12-20T10:00:00Z");
    assert_eq!(spans[0].ended_at.as_deref(), Some("2026-12-20T10:02:00Z"));
    assert_eq!(
        spans[1].classification,
        state(RunActivityState::WaitingOnOperator, "held_task", "T-1")
    );
    assert_eq!(spans[1].ended_at, None);
}

#[test]
fn a_closed_run_ends_its_open_span_and_opens_no_new_one() {
    let mut w = world();
    w.reconcile_state(NOW);
    w.set_run("status = 'done'");
    w.reconcile_state(LATER);
    let spans = w.state_spans();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].ended_at.as_deref(), Some(LATER));
}

#[test]
fn closing_the_open_span_leaves_an_ended_span_and_another_run_alone() {
    let mut w = world();
    let other = w
        .store
        .immediate(|tx| {
            runs::create(
                tx,
                Path::new("/other"),
                &NewRun {
                    slug: "r2".into(),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    w.store
        .conn()
        .execute(
            "INSERT INTO run_states (run_id, state, started_at, ended_at) VALUES
             (?1, 'working', '2026-12-20T09:00:00Z', '2026-12-20T09:30:00Z'),
             (?1, 'working', '2026-12-20T09:30:00Z', NULL),
             (?2, 'working', '2026-12-20T09:00:00Z', NULL)",
            [&w.run.run_id, &other.run_id],
        )
        .unwrap();
    let run_id = w.run.run_id.clone();
    w.store
        .immediate(|tx| run_state::close_open(tx, &run_id, NOW))
        .unwrap();
    let ends: Vec<Option<String>> = w.state_spans().into_iter().map(|s| s.ended_at).collect();
    assert_eq!(
        ends,
        [Some("2026-12-20T09:30:00Z".to_string()), Some(NOW.into())]
    );
    let others = run_state::spans(w.store.conn(), &other.run_id).unwrap();
    assert_eq!(others[0].ended_at, None);
}

#[test]
fn totals_sum_every_state_up_to_now() {
    use RunActivityState::*;
    let spans = [
        span(
            Working,
            "2026-12-20T08:00:00Z",
            Some("2026-12-20T09:00:00Z"),
        ),
        span(
            WaitingOnOperator,
            "2026-12-20T09:00:00Z",
            Some("2026-12-20T09:20:00Z"),
        ),
        span(
            Working,
            "2026-12-20T09:20:00Z",
            Some("2026-12-20T09:50:00Z"),
        ),
        span(WaitingOnCapacity, "2026-12-20T09:50:00Z", None),
    ];
    let totals = run_state::totals_by_state_s(&spans, NOW).unwrap();
    assert_eq!(
        totals,
        BTreeMap::from([
            (Working, 5400),
            (WaitingOnOperator, 1200),
            (WaitingOnOrchestrator, 0),
            (WaitingOnCapacity, 600),
            (WaitingOnDependency, 0),
            (FinishedButNotClosed, 0),
        ])
    );
}

#[test]
fn totals_count_a_span_only_up_to_now() {
    let spans = [
        span(
            RunActivityState::Working,
            "2026-12-20T09:59:00Z",
            Some(LATER),
        ),
        span(RunActivityState::Working, LATER, None),
    ];
    let totals = run_state::totals_by_state_s(&spans, NOW).unwrap();
    assert_eq!(totals[&RunActivityState::Working], 60);
}

#[test]
fn totals_refuse_an_unreadable_time() {
    let spans = [span(RunActivityState::Working, "yesterday", None)];
    let err = run_state::totals_by_state_s(&spans, NOW).unwrap_err();
    assert!(err.to_string().contains("\"yesterday\""), "{err}");
}
