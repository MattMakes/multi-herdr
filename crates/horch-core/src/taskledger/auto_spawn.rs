use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::{params, Connection, Transaction};
use serde::{Serialize, Serializer};

use super::model::{
    Actor, EventKind, SpawnRefusalReason, TaskWaitReason, WorkerKind, WorkerStatus,
};
use super::runs::{self, Run};
use super::sql_words::{list, word};
use super::status::EventLine;
use super::store::{optional, Store};
use super::tasks::{self, Task};
use super::util::{self, About};
use super::workers;
use crate::clock;
use crate::roster::Roster;
use crate::routing::eligible::eligible_fallbacks;
use crate::routing::policy::Policy;
use crate::routing::quota::{model_family, pool_for, QuotaView, State};
use crate::runtime::machine::{Known, MachineSnapshot};

pub trait Spawner {
    fn spawn(&self, request: &SpawnRequest<'_>) -> SpawnOutcome;
}

#[derive(Debug, Clone, Copy)]
pub struct SpawnRequest<'a> {
    pub run: &'a Run,
    pub task_id: &'a str,
    pub persona: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpawnOutcome {
    Spawned {
        worker_id: String,
        role: String,
        persona: String,
        substituted_from: Option<String>,
    },
    Refused {
        pool: String,
        reason: String,
    },
    Failed {
        reason: String,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct Capacity<'a> {
    pub foreign_ledger: Option<&'a str>,
    pub policy: &'a Policy,
    pub machine: &'a MachineSnapshot,
    pub quota: &'a QuotaView,
    pub roster: &'a Roster,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AutoSpawnPass {
    pub spawned: Vec<SpawnedWorker>,
    pub refusals: Vec<TaskRefusal>,
    pub decisions: Vec<DecisionNeeded>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpawnedWorker {
    pub task_id: String,
    pub worker_id: String,
    pub role: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskRefusal {
    pub task_id: String,
    pub task: String,
    #[serde(serialize_with = "as_word")]
    pub reason: SpawnRefusalReason,
    pub cause_ref: String,
}

fn as_word<S: Serializer>(reason: &SpawnRefusalReason, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(reason.as_str())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum DecisionNeeded {
    MoveToFallback {
        task_id: String,
        task: String,
        fallback_persona: String,
    },
    RepeatedLaunchFailure {
        task_id: String,
        task: String,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AutoSpawnStatus {
    pub paused: bool,
    pub reason: Option<String>,
    pub active_refusals: Vec<TaskRefusal>,
    pub recent_events: Vec<EventLine>,
}

pub fn reconcile_spawns(
    store: &mut Store,
    run_id: &str,
    capacity: &Capacity<'_>,
    spawner: &dyn Spawner,
) -> Result<AutoSpawnPass> {
    let mut engine = Engine {
        store,
        run_id,
        capacity,
        spawner,
        settled: BTreeSet::new(),
        stopped_personas: BTreeMap::new(),
        pass: AutoSpawnPass::default(),
    };
    while engine.spawned_one()? {}
    Ok(engine.pass)
}

pub fn pause(tx: &Transaction, run_id: &str, actor: Actor, reason: Option<&str>) -> Result<Run> {
    let reason = reason
        .map(|r| r.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|r| !r.is_empty());
    let run = runs::get(tx, run_id)?;
    if run.auto_spawn_paused && run.auto_spawn_paused_reason == reason {
        return Ok(run);
    }
    let text = format!(
        "Automatic worker spawning is paused: {}",
        reason.as_deref().unwrap_or(NO_PAUSE_REASON)
    );
    set_paused(tx, run_id, true, reason.as_deref())?;
    run_note(tx, run_id, actor, &text)?;
    runs::get(tx, run_id)
}

pub fn resume(tx: &Transaction, run_id: &str, actor: Actor) -> Result<Run> {
    let run = runs::get(tx, run_id)?;
    if !run.auto_spawn_paused {
        return Ok(run);
    }
    set_paused(tx, run_id, false, None)?;
    run_note(tx, run_id, actor, "Automatic worker spawning is resumed.")?;
    runs::get(tx, run_id)
}

pub fn status(conn: &Connection, run_id: &str) -> Result<AutoSpawnStatus> {
    let run = runs::get(conn, run_id)?;
    Ok(AutoSpawnStatus {
        paused: run.auto_spawn_paused,
        reason: run.auto_spawn_paused_reason,
        active_refusals: open_refusals(conn, run_id)?,
        recent_events: recent_events(conn, run_id)?,
    })
}

const NO_PAUSE_REASON: &str = "no reason given";

const RECENT_EVENTS: i64 = 20;

const ENDS_A_REFUSAL: &[EventKind] = &[
    EventKind::AutoSpawned,
    EventKind::Claimed,
    EventKind::Requeued,
    EventKind::Blocked,
    EventKind::Fallback,
];

struct Engine<'a> {
    store: &'a mut Store,
    run_id: &'a str,
    capacity: &'a Capacity<'a>,
    spawner: &'a dyn Spawner,
    settled: BTreeSet<String>,
    stopped_personas: BTreeMap<String, Hold>,
    pass: AutoSpawnPass,
}

impl Engine<'_> {
    fn spawned_one(&mut self) -> Result<bool> {
        let run = runs::get(self.store.conn(), self.run_id)?;
        let live = live_workers(self.store.conn(), self.run_id)?;
        for (task, persona) in tasks_without_worker(self.store.conn(), self.run_id)? {
            if !self.settled.insert(task.task_id.clone()) {
                continue;
            }
            let hold = match self.hold_before_spawn(&run, live, &task, &persona)? {
                Some(hold) => hold,
                None => match self.spawn(&run, &task, &persona)? {
                    Some(hold) => hold,
                    None => return Ok(true),
                },
            };
            self.refuse(&task, &persona, &hold)?;
        }
        Ok(false)
    }

    fn hold_before_spawn(
        &self,
        run: &Run,
        live: usize,
        task: &Task,
        persona: &str,
    ) -> Result<Option<Hold>> {
        let hold = capacity_hold(run, live, persona, self.capacity)
            .or_else(|| self.stopped_personas.get(persona).cloned());
        if hold.is_some() {
            return Ok(hold);
        }
        let failed = FailedLaunches::in_a_row(self.store.conn(), &task.task_id)?;
        Ok(failed.hold_until_retry(self.capacity.quota.now))
    }

    fn spawn(&mut self, run: &Run, task: &Task, persona: &str) -> Result<Option<Hold>> {
        let request = SpawnRequest {
            run,
            task_id: &task.task_id,
            persona,
        };
        let hold = match self.spawner.spawn(&request) {
            SpawnOutcome::Spawned {
                worker_id,
                role,
                persona,
                substituted_from,
            } => {
                let mut text = format!("horch spawned {role} ({persona}) for {}.", task.short());
                if let Some(from) = substituted_from {
                    text.push_str(&format!(" It substitutes for {from}."));
                }
                self.store.immediate(|tx| {
                    let about = About {
                        worker: Some(&worker_id),
                        ..about(task)
                    };
                    util::event(tx, &about, Actor::Horch, EventKind::AutoSpawned, &text)
                })?;
                self.pass.spawned.push(SpawnedWorker {
                    task_id: task.task_id.clone(),
                    worker_id,
                    role,
                });
                return Ok(None);
            }
            SpawnOutcome::Refused { pool, reason } => Hold {
                reason: SpawnRefusalReason::UsageLimit,
                subject: format!("{pool}: "),
                measured: reason,
            },
            SpawnOutcome::Failed { reason } => Hold {
                reason: SpawnRefusalReason::HarnessUnavailable,
                subject: String::new(),
                measured: reason,
            },
        };
        self.stopped_personas
            .insert(persona.to_string(), hold.clone());
        Ok(Some(hold))
    }

    fn refuse(&mut self, task: &Task, persona: &str, hold: &Hold) -> Result<()> {
        let recorded = self
            .store
            .immediate(|tx| record_refusal(tx, task, persona, hold))?;
        let decision = self.decision(task, persona, hold, recorded.is_repeat)?;
        self.pass.decisions.extend(decision);
        self.pass.refusals.push(TaskRefusal {
            task_id: task.task_id.clone(),
            task: task.short(),
            reason: hold.reason,
            cause_ref: recorded.cause,
        });
        Ok(())
    }

    fn decision(
        &self,
        task: &Task,
        persona: &str,
        hold: &Hold,
        is_repeat: bool,
    ) -> Result<Option<DecisionNeeded>> {
        let pools_are_exhausted = match hold.reason {
            SpawnRefusalReason::UsageLimit => true,
            SpawnRefusalReason::PoolPace => every_pool_blocks(persona, self.capacity),
            _ => false,
        };
        if pools_are_exhausted {
            let fallback = task.fallback_persona.clone().filter(|f| f != persona);
            return Ok(fallback.map(|fallback| DecisionNeeded::MoveToFallback {
                task_id: task.task_id.clone(),
                task: task.short(),
                fallback_persona: fallback,
            }));
        }
        if !is_repeat || hold.reason != SpawnRefusalReason::HarnessUnavailable {
            return Ok(None);
        }
        let failed = FailedLaunches::in_a_row(self.store.conn(), &task.task_id)?;
        let waits_after_first_failure = failed.count == 1;
        Ok(
            (!waits_after_first_failure).then(|| DecisionNeeded::RepeatedLaunchFailure {
                task_id: task.task_id.clone(),
                task: task.short(),
                reason: hold.measured.clone(),
            }),
        )
    }
}

fn tasks_without_worker(conn: &Connection, run_id: &str) -> Result<Vec<(Task, String)>> {
    let mut on_the_way: BTreeMap<String, i64> = tasks::plan_workers(conn, run_id)?
        .into_iter()
        .map(|p| (p.persona, p.on_the_way))
        .collect();
    let reserved: BTreeSet<String> = workers::of_run(conn, run_id)?
        .into_iter()
        .filter(|w| w.claimed_at.is_none() && w.status().is_ok_and(WorkerStatus::is_live))
        .filter_map(|w| w.target_task_id)
        .collect();
    let mut out = Vec::new();
    for task in tasks::startable(conn, run_id)? {
        let Some(persona) = task.claimable_by.clone() else {
            continue;
        };
        if reserved.contains(&task.task_id) {
            continue;
        }
        match on_the_way.get_mut(&persona) {
            Some(n) if *n > 0 => *n -= 1,
            _ => out.push((task, persona)),
        }
    }
    Ok(out)
}

fn live_workers(conn: &Connection, run_id: &str) -> Result<usize> {
    Ok(workers::of_run(conn, run_id)?
        .iter()
        .filter(|w| w.kind == WorkerKind::Worker.as_str())
        .filter(|w| w.status().is_ok_and(WorkerStatus::is_live))
        .count())
}

#[derive(Debug, Clone)]
struct Hold {
    reason: SpawnRefusalReason,
    subject: String,
    measured: String,
}

impl Hold {
    fn cause(&self) -> String {
        format!("{}{}", self.subject, self.measured)
    }

    fn continues(&self, recorded_cause: &str) -> bool {
        if self.measured.is_empty() {
            recorded_cause == self.subject
        } else {
            recorded_cause.starts_with(&self.subject)
        }
    }
}

const FIRST_RETRY_S: i64 = 30;

const LONGEST_RETRY_S: i64 = 3600;

const USAGE_REFUSALS: &str = "REFUSED:%";

#[derive(Debug, Default)]
struct FailedLaunches {
    count: u32,
    last_ended_at: Option<DateTime<Utc>>,
    last_reason: String,
}

impl FailedLaunches {
    fn in_a_row(conn: &Connection, task_id: &str) -> Result<FailedLaunches> {
        let mut newest_first = conn.prepare(&format!(
            "SELECT status = {failed}, ended_at, COALESCE(end_reason, '') FROM workers
             WHERE ?1 IN (target_task_id, task_id)
                AND (status <> {failed} OR COALESCE(end_reason, '') NOT LIKE ?2)
             ORDER BY rowid DESC",
            failed = word(WorkerStatus::LaunchFailed)
        ))?;
        let mut rows = newest_first.query(params![task_id, USAGE_REFUSALS])?;
        let mut failed = FailedLaunches::default();
        while let Some(row) = rows.next()? {
            if !row.get::<_, bool>(0)? {
                break;
            }
            if failed.count == 0 {
                failed.last_ended_at = row
                    .get::<_, Option<String>>(1)?
                    .and_then(|at| clock::parse(&at));
                failed.last_reason = row.get(2)?;
            }
            failed.count += 1;
        }
        Ok(failed)
    }

    fn hold_until_retry(self, now: DateTime<Utc>) -> Option<Hold> {
        let retry_at = self.last_ended_at? + retry_delay(self.count);
        (now < retry_at).then_some(Hold {
            reason: SpawnRefusalReason::HarnessUnavailable,
            subject: String::new(),
            measured: self.last_reason,
        })
    }
}

fn retry_delay(failures: u32) -> TimeDelta {
    let factor = 2_i64.saturating_pow(failures.saturating_sub(1));
    TimeDelta::seconds(FIRST_RETRY_S.saturating_mul(factor).min(LONGEST_RETRY_S))
}

fn capacity_hold(run: &Run, live: usize, persona: &str, capacity: &Capacity<'_>) -> Option<Hold> {
    foreign_ledger_hold(capacity.foreign_ledger)
        .or_else(|| pause_hold(run))
        .or_else(|| worker_hold(live, capacity.policy))
        .or_else(|| load_hold(capacity.machine, capacity.policy))
        .or_else(|| pace_hold(persona, capacity))
}

fn foreign_ledger_hold(foreign_ledger: Option<&str>) -> Option<Hold> {
    foreign_ledger.map(|why| Hold {
        reason: SpawnRefusalReason::ForeignLedger,
        subject: why.into(),
        measured: String::new(),
    })
}

fn pause_hold(run: &Run) -> Option<Hold> {
    run.auto_spawn_paused.then(|| Hold {
        reason: SpawnRefusalReason::AutoSpawnPaused,
        subject: run
            .auto_spawn_paused_reason
            .clone()
            .unwrap_or_else(|| NO_PAUSE_REASON.into()),
        measured: String::new(),
    })
}

fn worker_hold(live: usize, policy: &Policy) -> Option<Hold> {
    let cap = policy.auto_spawn_max_workers.filter(|cap| live >= *cap)?;
    Some(Hold {
        reason: SpawnRefusalReason::WorkerLimit,
        subject: format!("cap {cap}: "),
        measured: format!("{live} live"),
    })
}

fn load_hold(machine: &MachineSnapshot, policy: &Policy) -> Option<Hold> {
    let (Known::Known(cpus), Some(load)) = (machine.cpus, machine.load_average_1m) else {
        return None;
    };
    let limit = f64::from(cpus) * policy.auto_spawn_max_load_factor;
    (machine.os != "windows" && cpus > 0 && load >= limit).then(|| Hold {
        reason: SpawnRefusalReason::LoadLimit,
        subject: format!("{cpus} CPUs at limit {limit:.2}: "),
        measured: format!("load {load:.2}"),
    })
}

fn pace_hold(persona: &str, capacity: &Capacity<'_>) -> Option<Hold> {
    let (view, limit) = (capacity.quota, capacity.policy.auto_spawn_max_pace);
    let teammate = capacity.roster.get(persona)?;
    let (agent, model) = (
        teammate.agent.as_str(),
        teammate.model.as_deref().unwrap_or_default(),
    );
    let pace = pool_pace(view, agent, model).filter(|pace| *pace > limit)?;
    let a_fallback_has_room = eligible_fallbacks(teammate, capacity.roster, view)
        .iter()
        .filter(|e| e.fallback_index.is_some() && e.is_eligible())
        .filter(|e| matches!(e.pool_state, State::Ok | State::Tight))
        .any(|e| {
            let model = e.model.as_ref().map(|m| m.as_str()).unwrap_or_default();
            pool_pace(view, e.harness.as_str(), model).is_none_or(|pace| pace <= limit)
        });
    (!a_fallback_has_room).then(|| Hold {
        reason: SpawnRefusalReason::PoolPace,
        subject: format!("{} at limit {limit}x: ", pool_for(agent, model)),
        measured: format!("pace {pace:.1}x"),
    })
}

fn pool_pace(view: &QuotaView, agent: &str, model: &str) -> Option<f64> {
    let family = model_family(model);
    view.file
        .pools
        .get(pool_for(agent, model))?
        .windows
        .iter()
        .filter(|w| w.scope_model.is_none() || w.scope_model.as_deref() == family)
        .filter_map(|w| w.pace(view.now))
        .reduce(f64::max)
}

fn every_pool_blocks(persona: &str, capacity: &Capacity<'_>) -> bool {
    capacity.roster.get(persona).is_some_and(|teammate| {
        eligible_fallbacks(teammate, capacity.roster, capacity.quota)
            .iter()
            .filter(|e| e.is_eligible())
            .all(|e| e.pool_state.blocks())
    })
}

struct RecordedRefusal {
    cause: String,
    is_repeat: bool,
}

fn record_refusal(
    tx: &Transaction,
    task: &Task,
    persona: &str,
    hold: &Hold,
) -> Result<RecordedRefusal> {
    let intro = format!(
        "{} gets no {persona} worker: {}: ",
        task.short(),
        hold.reason
    );
    let recorded = last_refusal(tx, &task.task_id)?
        .and_then(|text| text.strip_prefix(&intro).map(str::to_string))
        .filter(|cause| hold.continues(cause));
    if let Some(cause) = recorded {
        return Ok(RecordedRefusal {
            cause,
            is_repeat: true,
        });
    }
    let cause = hold.cause();
    util::event(
        tx,
        &about(task),
        Actor::Horch,
        EventKind::AutoSpawnRefused,
        &format!("{intro}{cause}"),
    )?;
    Ok(RecordedRefusal {
        cause,
        is_repeat: false,
    })
}

fn last_refusal(conn: &Connection, task_id: &str) -> Result<Option<String>> {
    let refused = word(EventKind::AutoSpawnRefused);
    let last: Option<(bool, String)> = optional(conn.query_row(
        &format!(
            "SELECT kind = {refused}, text FROM events
             WHERE task_id = ?1 AND kind IN ({refused}, {ends})
             ORDER BY event_id DESC LIMIT 1",
            ends = list(ENDS_A_REFUSAL)
        ),
        [task_id],
        |r| r.try_into(),
    ))?;
    Ok(last.and_then(|(is_refusal, text)| is_refusal.then_some(text)))
}

fn about(task: &Task) -> About<'_> {
    About {
        run: Some(&task.run_id),
        task: Some(&task.task_id),
        worker: None,
    }
}

fn set_paused(tx: &Transaction, run_id: &str, paused: bool, reason: Option<&str>) -> Result<()> {
    tx.execute(
        "UPDATE runs SET auto_spawn_paused = ?2, auto_spawn_paused_reason = ?3 WHERE run_id = ?1",
        params![run_id, paused, reason],
    )?;
    Ok(())
}

fn run_note(tx: &Transaction, run_id: &str, actor: Actor, text: &str) -> Result<()> {
    let about = About {
        run: Some(run_id),
        ..Default::default()
    };
    util::event(tx, &about, actor, EventKind::Note, text)
}

fn open_refusals(conn: &Connection, run_id: &str) -> Result<Vec<TaskRefusal>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT t.task_id, 'T-' || t.seq, w.sub_reason, COALESCE(w.cause_ref, '')
         FROM task_waits w JOIN tasks t ON t.task_id = w.task_id
         WHERE w.run_id = ?1 AND w.ended_at IS NULL AND w.sub_reason IS NOT NULL
            AND w.reason = {refused}
         ORDER BY t.seq",
        refused = word(TaskWaitReason::SpawnRefused)
    ))?;
    let rows = stmt
        .query_map([run_id], |r| r.try_into())?
        .collect::<rusqlite::Result<Vec<(String, String, String, String)>>>()?;
    rows.into_iter()
        .map(|(task_id, task, reason, cause_ref)| {
            Ok(TaskRefusal {
                task_id,
                task,
                reason: SpawnRefusalReason::parse(&reason)?,
                cause_ref,
            })
        })
        .collect()
}

fn recent_events(conn: &Connection, run_id: &str) -> Result<Vec<EventLine>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT at, actor, kind, text FROM events
         WHERE run_id = ?1 AND kind IN ({kinds})
         ORDER BY event_id DESC LIMIT ?2",
        kinds = list(&[EventKind::AutoSpawned, EventKind::AutoSpawnRefused])
    ))?;
    let rows = stmt
        .query_map(params![run_id, RECENT_EVENTS], |r| {
            r.try_into().map(|(at, actor, kind, text)| EventLine {
                at,
                actor,
                kind,
                text,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;

    use super::*;
    use crate::harness::HarnessKind;
    use crate::roster::Teammate;
    use crate::routing::quota::{PoolReading, QuotaFile, Window, POOL_CLAUDE, POOL_CODEX};
    use crate::runtime::machine::GpuClass;
    use crate::taskledger::runs::NewRun;
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::workers::NewWorker;

    const NOW: &str = "2026-12-20T12:00:00Z";
    const MID_WINDOW_RESET: &str = "2026-12-24T00:00:00Z";
    const PACE_1_8: f64 = 0.9;
    const PACE_1_0: f64 = 0.5;

    #[derive(Clone, Copy)]
    enum Reply {
        Start,
        StartAs(&'static str),
        Refuse(&'static str),
        Fail(&'static str),
    }

    struct FakeSpawner {
        ledger: PathBuf,
        reply: Reply,
        now: DateTime<Utc>,
        asked: RefCell<Vec<(String, String)>>,
    }

    impl FakeSpawner {
        fn insert_worker(&self, request: &SpawnRequest<'_>) -> String {
            let mut store = Store::open(&self.ledger).unwrap();
            let new = NewWorker {
                run_id: request.run.run_id.clone(),
                persona: request.persona.into(),
                target_task_id: Some(request.task_id.into()),
                ..Default::default()
            };
            store.immediate(|tx| workers::insert(tx, &new)).unwrap()
        }

        fn insert_failed_worker(&self, request: &SpawnRequest<'_>, end_reason: &str) {
            let worker = self.insert_worker(request);
            Store::open(&self.ledger)
                .unwrap()
                .conn()
                .execute(
                    "UPDATE workers SET status = ?2, end_reason = ?3, ended_at = ?4
                     WHERE worker_id = ?1",
                    params![
                        worker,
                        WorkerStatus::LaunchFailed.as_str(),
                        end_reason,
                        clock::stamp(self.now)
                    ],
                )
                .unwrap();
        }

        fn start(&self, request: &SpawnRequest<'_>, from: Option<&str>) -> SpawnOutcome {
            SpawnOutcome::Spawned {
                worker_id: self.insert_worker(request),
                role: format!("{}-7", request.persona),
                persona: request.persona.into(),
                substituted_from: from.map(String::from),
            }
        }
    }

    impl Spawner for FakeSpawner {
        fn spawn(&self, request: &SpawnRequest<'_>) -> SpawnOutcome {
            self.asked
                .borrow_mut()
                .push((request.persona.into(), request.task_id.into()));
            match self.reply {
                Reply::Start => self.start(request, None),
                Reply::StartAs(from) => self.start(request, Some(from)),
                Reply::Refuse(reason) => {
                    let line = format!("REFUSED: dev cannot start. claude exhausted ({reason}).");
                    self.insert_failed_worker(request, &line);
                    SpawnOutcome::Refused {
                        pool: "claude".into(),
                        reason: reason.into(),
                    }
                }
                Reply::Fail(reason) => {
                    self.insert_failed_worker(request, reason);
                    SpawnOutcome::Failed {
                        reason: reason.into(),
                    }
                }
            }
        }
    }

    struct Fleet {
        dir: tempfile::TempDir,
        store: Store,
        run_id: String,
        now: DateTime<Utc>,
        foreign_ledger: Option<&'static str>,
        policy: Policy,
        machine: MachineSnapshot,
        quota: QuotaFile,
        roster: Roster,
    }

    impl Fleet {
        fn new() -> Fleet {
            let dir = tempfile::tempdir().unwrap();
            let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
            let new = NewRun {
                slug: "r1".into(),
                ..Default::default()
            };
            let run = store
                .immediate(|tx| runs::create(tx, dir.path(), &new))
                .unwrap();
            let mut fleet = Fleet {
                dir,
                store,
                run_id: run.run_id,
                now: clock::parse(NOW).unwrap(),
                foreign_ledger: None,
                policy: Policy::default(),
                machine: machine(8, 1.0),
                quota: QuotaFile::default(),
                roster: Roster::default(),
            };
            fleet.roster.insert_for_test(teammate(
                "dev",
                HarnessKind::Claude,
                "opus",
                &["dev-codex"],
            ));
            fleet.roster.insert_for_test(teammate(
                "dev-codex",
                HarnessKind::Codex,
                "gpt-5-codex",
                &[],
            ));
            fleet.set_pool(POOL_CLAUDE, PACE_1_0);
            fleet.set_pool(POOL_CODEX, PACE_1_0);
            fleet
        }

        fn set_pool(&mut self, pool: &str, used: f64) {
            let reading = PoolReading {
                observed_at: Some(NOW.into()),
                windows: vec![Window::new(
                    10_080,
                    used,
                    Some(MID_WINDOW_RESET.into()),
                    None,
                )],
                ..Default::default()
            };
            self.quota.pools.insert(pool.into(), reading);
        }

        fn add(&mut self, title: &str, change: impl FnOnce(&mut NewTask)) -> Task {
            let mut new = NewTask::work(title, &format!("tickets/{title}.md"), "dev");
            change(&mut new);
            let run = self.run();
            self.store
                .immediate(|tx| tasks::add(tx, &run, &new, Actor::Orchestrator))
                .unwrap()
        }

        fn add_task(&mut self, title: &str) -> Task {
            self.add(title, |_| {})
        }

        fn run(&self) -> Run {
            runs::get(self.store.conn(), &self.run_id).unwrap()
        }

        fn spawner(&self, reply: Reply) -> FakeSpawner {
            FakeSpawner {
                ledger: self.dir.path().join("ledger.sqlite3"),
                reply,
                now: self.now,
                asked: RefCell::default(),
            }
        }

        fn wait(&mut self, seconds: i64) {
            self.now += TimeDelta::seconds(seconds);
        }

        fn tries_a_spawn(&mut self, reply: Reply) -> bool {
            let spawner = self.spawner(reply);
            self.pass_with(&spawner);
            let tried = !spawner.asked.borrow().is_empty();
            tried
        }

        fn pass_with(&mut self, spawner: &FakeSpawner) -> AutoSpawnPass {
            let quota = QuotaView::new(self.quota.clone(), self.now, self.policy.clone(), false);
            let capacity = Capacity {
                foreign_ledger: self.foreign_ledger,
                policy: &self.policy,
                machine: &self.machine,
                quota: &quota,
                roster: &self.roster,
            };
            reconcile_spawns(&mut self.store, &self.run_id, &capacity, spawner).unwrap()
        }

        fn pass(&mut self, reply: Reply) -> AutoSpawnPass {
            let spawner = self.spawner(reply);
            self.pass_with(&spawner)
        }

        fn refused_before_spawning(&mut self) -> TaskRefusal {
            let spawner = self.spawner(Reply::Start);
            let mut pass = self.pass_with(&spawner);
            assert_eq!(*spawner.asked.borrow(), [], "no spawn is tried");
            assert_eq!(pass.refusals.len(), 1);
            pass.refusals.remove(0)
        }

        fn events(&self, kind: EventKind) -> Vec<String> {
            crate::taskledger::status::events(self.store.conn(), "run_id", &self.run_id)
                .unwrap()
                .into_iter()
                .filter(|e| e.kind == kind.as_str())
                .map(|e| e.text)
                .collect()
        }

        fn pause(&mut self, reason: Option<&str>) {
            let id = self.run_id.clone();
            self.store
                .immediate(|tx| pause(tx, &id, Actor::Operator, reason))
                .unwrap();
        }

        fn resume(&mut self) {
            let id = self.run_id.clone();
            self.store
                .immediate(|tx| resume(tx, &id, Actor::Orchestrator))
                .unwrap();
        }

        fn status(&self) -> AutoSpawnStatus {
            status(self.store.conn(), &self.run_id).unwrap()
        }

        fn add_live_worker(&mut self) {
            let new = NewWorker {
                run_id: self.run_id.clone(),
                persona: "other".into(),
                ..Default::default()
            };
            self.store
                .immediate(|tx| workers::insert(tx, &new))
                .unwrap();
        }
    }

    fn teammate(name: &str, agent: HarnessKind, model: &str, fallbacks: &[&str]) -> Teammate {
        Teammate {
            name: name.into(),
            agent,
            model: Some(model.into()),
            fallbacks: fallbacks.iter().map(|f| f.to_string()).collect(),
            ..Default::default()
        }
    }

    fn machine(cpus: u32, load: f64) -> MachineSnapshot {
        MachineSnapshot {
            os: "linux".into(),
            arch: "x86_64".into(),
            cpus: Known::Known(cpus),
            load_average_1m: Some(load),
            mem_total_bytes: Known::Unknown,
            mem_available_bytes: Known::Unknown,
            disk_free_bytes: Known::Unknown,
            disk_total_bytes: Known::Unknown,
            gpu: GpuClass::Unknown,
            max_open_files: Known::Unknown,
            max_processes: Known::Unknown,
        }
    }

    #[test]
    fn a_startable_task_gets_a_worker_and_an_auto_spawned_event() {
        let mut fleet = Fleet::new();
        let task = fleet.add_task("a");
        let pass = fleet.pass(Reply::Start);
        assert_eq!(pass.spawned.len(), 1);
        assert_eq!(pass.refusals, []);
        let keyed: (String, String, String) = fleet
            .store
            .conn()
            .query_row(
                "SELECT task_id, worker_id, actor FROM events WHERE kind = ?1",
                [EventKind::AutoSpawned.as_str()],
                |r| r.try_into(),
            )
            .unwrap();
        let worker = pass.spawned[0].worker_id.clone();
        assert_eq!(keyed, (task.task_id, worker, "horch".into()));
        assert_eq!(
            fleet.events(EventKind::AutoSpawned),
            ["horch spawned dev-7 (dev) for T-1."]
        );
    }

    #[test]
    fn a_foreign_ledger_spawns_nothing_and_records_1_refusal_with_its_reason() {
        let mut fleet = Fleet::new();
        fleet.foreign_ledger = Some("the ledger is a copy");
        fleet.add_task("a");
        for _ in 0..2 {
            let refusal = fleet.refused_before_spawning();
            assert_eq!(refusal.reason, SpawnRefusalReason::ForeignLedger);
            assert_eq!(refusal.cause_ref, "the ledger is a copy");
        }
        assert_eq!(
            fleet.events(EventKind::AutoSpawnRefused),
            ["T-1 gets no dev worker: foreign_ledger: the ledger is a copy"]
        );
        fleet.foreign_ledger = None;
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn a_substituted_spawn_names_the_replaced_teammate() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.pass(Reply::StartAs("dev-opus"));
        assert_eq!(
            fleet.events(EventKind::AutoSpawned),
            ["horch spawned dev-7 (dev) for T-1. It substitutes for dev-opus."]
        );
    }

    #[test]
    fn a_task_with_its_worker_on_the_way_gets_no_second_worker() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.add_task("b");
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 2);
        assert_eq!(fleet.pass(Reply::Start), AutoSpawnPass::default());
    }

    #[test]
    fn a_spawn_that_makes_the_next_task_wait_stops_its_spawn() {
        let mut fleet = Fleet::new();
        for title in ["a", "b"] {
            fleet.add(title, |t| t.own = vec!["src/shared.rs".into()]);
        }
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn only_the_task_without_a_hold_or_gate_is_spawned() {
        let mut fleet = Fleet::new();
        let held = fleet.add_task("held");
        let gated = fleet.add_task("gated");
        let free = fleet.add_task("free");
        fleet
            .store
            .immediate(|tx| {
                tasks::hold(tx, &held, "wait for the design")?;
                tx.execute(
                    "UPDATE tasks SET held_reason = 'gate: ship it?' WHERE task_id = ?1",
                    [&gated.task_id],
                )?;
                Ok(())
            })
            .unwrap();
        let gated = tasks::get(fleet.store.conn(), &gated.task_id).unwrap();
        assert!(gated.is_gate_hold());
        let pass = fleet.pass(Reply::Start);
        assert_eq!(pass.spawned.len(), 1);
        assert_eq!(pass.spawned[0].task_id, free.task_id);
        assert_eq!(pass.refusals, []);
    }

    #[test]
    fn the_first_limit_in_order_names_the_refusal() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.add_live_worker();
        fleet.pause(Some("incident"));
        fleet.policy.auto_spawn_max_workers = Some(1);
        fleet.machine = machine(8, 8.0);
        fleet.set_pool(POOL_CLAUDE, PACE_1_8);
        fleet.set_pool(POOL_CODEX, PACE_1_8);

        let mut seen = Vec::new();
        let mut note = |r: TaskRefusal| seen.push((r.reason, r.cause_ref));
        note(fleet.refused_before_spawning());
        fleet.resume();
        note(fleet.refused_before_spawning());
        fleet.policy.auto_spawn_max_workers = None;
        note(fleet.refused_before_spawning());
        fleet.machine = machine(8, 7.99);
        note(fleet.refused_before_spawning());
        fleet.set_pool(POOL_CODEX, PACE_1_0);
        for reply in [Reply::Refuse("7d 99%"), Reply::Fail("claude is missing")] {
            note(fleet.pass(reply).refusals.remove(0));
        }

        use SpawnRefusalReason::*;
        let expected = [
            (AutoSpawnPaused, "incident"),
            (WorkerLimit, "cap 1: 1 live"),
            (LoadLimit, "8 CPUs at limit 8.00: load 8.00"),
            (PoolPace, "claude at limit 1.5x: pace 1.8x"),
            (UsageLimit, "claude: 7d 99%"),
            (HarnessUnavailable, "claude is missing"),
        ]
        .map(|(reason, cause)| (reason, cause.to_string()));
        assert_eq!(seen, expected);
        assert_eq!(fleet.events(EventKind::AutoSpawnRefused).len(), 6);
    }

    #[test]
    fn the_worker_cap_stops_a_pass_after_the_last_free_place() {
        let mut fleet = Fleet::new();
        fleet.policy.auto_spawn_max_workers = Some(2);
        for title in ["a", "b", "c"] {
            fleet.add_task(title);
        }
        let pass = fleet.pass(Reply::Start);
        assert_eq!(pass.spawned.len(), 2);
        assert_eq!(pass.refusals.len(), 1);
        assert_eq!(pass.refusals[0].task, "T-3");
        assert_eq!(pass.refusals[0].reason, SpawnRefusalReason::WorkerLimit);
    }

    #[test]
    fn load_holds_no_spawn_on_windows_or_without_a_cpu_count() {
        for (os, cpus) in [("windows", Known::Known(8)), ("linux", Known::Unknown)] {
            let mut fleet = Fleet::new();
            fleet.add_task("a");
            fleet.machine = MachineSnapshot {
                os: os.into(),
                cpus,
                ..machine(8, 99.0)
            };
            assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1, "{os}");
        }
    }

    #[test]
    fn a_fallback_pool_that_blocks_does_not_lift_the_pace_hold() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.set_pool(POOL_CLAUDE, PACE_1_8);
        let codex = fleet.quota.pools.get_mut(POOL_CODEX).unwrap();
        codex.manual_state = Some(State::Exhausted);
        let refusal = fleet.refused_before_spawning();
        assert_eq!(refusal.reason, SpawnRefusalReason::PoolPace);
    }

    #[test]
    fn a_window_of_another_model_does_not_set_the_pace() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.set_pool(POOL_CLAUDE, PACE_1_8);
        fleet.set_pool(POOL_CODEX, PACE_1_8);
        let claude = fleet.quota.pools.get_mut(POOL_CLAUDE).unwrap();
        claude.windows[0].scope_model = Some("sonnet".into());
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn an_unchanged_refusal_writes_1_event_and_keeps_its_cause() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.machine = machine(8, 9.0);
        let first = fleet.refused_before_spawning();
        fleet.machine = machine(8, 11.5);
        assert_eq!(fleet.refused_before_spawning(), first);
        assert_eq!(
            fleet.events(EventKind::AutoSpawnRefused),
            ["T-1 gets no dev worker: load_limit: 8 CPUs at limit 8.00: load 9.00"]
        );
    }

    #[test]
    fn a_refusal_that_returns_after_a_spawn_is_recorded_again() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.pass(Reply::Refuse("7d 99%"));
        let worker = fleet.pass(Reply::Start).spawned.remove(0).worker_id;
        fleet
            .store
            .conn()
            .execute(
                "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                params![worker, WorkerStatus::LaunchFailed.as_str()],
            )
            .unwrap();
        fleet.pass(Reply::Refuse("7d 99%"));
        assert_eq!(fleet.events(EventKind::AutoSpawnRefused).len(), 2);
    }

    #[test]
    fn a_refused_persona_is_asked_for_once_in_a_pass() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.add_task("b");
        let spawner = fleet.spawner(Reply::Refuse("7d 99%"));
        let pass = fleet.pass_with(&spawner);
        assert_eq!(spawner.asked.borrow().len(), 1);
        let refused: Vec<&str> = pass.refusals.iter().map(|r| r.task.as_str()).collect();
        assert_eq!(refused, ["T-1", "T-2"]);
    }

    #[test]
    fn exhausted_pools_ask_for_a_fallback_decision_only_while_a_fallback_waits() {
        let mut fleet = Fleet::new();
        let task = fleet.add("a", |t| t.fallback = Some("dev-codex".into()));
        let pass = fleet.pass(Reply::Refuse("7d 99%"));
        assert_eq!(
            pass.decisions,
            [DecisionNeeded::MoveToFallback {
                task_id: task.task_id.clone(),
                task: "T-1".into(),
                fallback_persona: "dev-codex".into(),
            }]
        );
        fleet
            .store
            .immediate(|tx| tasks::fallback(tx, &task, "claude is exhausted"))
            .unwrap();
        assert_eq!(fleet.pass(Reply::Refuse("7d 99%")).decisions, []);
    }

    #[test]
    fn a_pace_hold_asks_for_a_decision_only_when_every_pool_is_exhausted() {
        let mut fleet = Fleet::new();
        fleet.add("a", |t| t.fallback = Some("other".into()));
        fleet.set_pool(POOL_CLAUDE, PACE_1_8);
        fleet.set_pool(POOL_CODEX, PACE_1_8);
        assert_eq!(fleet.pass(Reply::Start).decisions, []);
        fleet.set_pool(POOL_CLAUDE, 1.0);
        fleet.set_pool(POOL_CODEX, 1.0);
        let pass = fleet.pass(Reply::Start);
        assert_eq!(pass.refusals[0].reason, SpawnRefusalReason::PoolPace);
        assert_eq!(pass.decisions.len(), 1);
    }

    #[test]
    fn a_failed_launch_is_not_tried_again_at_the_same_instant() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        let spawner = fleet.spawner(Reply::Fail("space sp1 not found"));
        for _ in 0..20 {
            let pass = fleet.pass_with(&spawner);
            assert_eq!(pass.refusals.len(), 1);
            assert_eq!(
                pass.refusals[0].reason,
                SpawnRefusalReason::HarnessUnavailable
            );
            assert_eq!(pass.refusals[0].cause_ref, "space sp1 not found");
        }
        assert_eq!(spawner.asked.borrow().len(), 1);
        assert_eq!(fleet.events(EventKind::AutoSpawnRefused).len(), 1);
    }

    #[test]
    fn the_wait_doubles_after_each_failed_launch_up_to_1_hour() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        let fail = Reply::Fail("space sp1 not found");
        assert!(fleet.tries_a_spawn(fail));
        for wait in [30, 60, 120, 240, 480, 960, 1920, 3600, 3600] {
            fleet.wait(wait - 1);
            assert!(!fleet.tries_a_spawn(fail), "1 s before {wait} s");
            fleet.wait(1);
            assert!(fleet.tries_a_spawn(fail), "after {wait} s");
        }
    }

    #[test]
    fn a_worker_that_started_sets_the_wait_back_to_30_seconds() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        let fail = Reply::Fail("no pane");
        for wait in [30, 60] {
            fleet.pass(fail);
            fleet.wait(wait);
        }
        let worker = fleet.pass(Reply::Start).spawned.remove(0).worker_id;
        fleet
            .store
            .conn()
            .execute(
                "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                params![worker, WorkerStatus::Incomplete.as_str()],
            )
            .unwrap();
        assert!(fleet.tries_a_spawn(fail));
        fleet.wait(30);
        assert!(fleet.tries_a_spawn(fail));
    }

    #[test]
    fn a_task_that_waits_does_not_hold_another_task_of_its_persona() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.pass(Reply::Fail("no pane"));
        let other = fleet.add_task("b");
        let pass = fleet.pass(Reply::Start);
        assert_eq!(pass.spawned.len(), 1);
        assert_eq!(pass.spawned[0].task_id, other.task_id);
    }

    #[test]
    fn a_usage_refusal_does_not_delay_the_next_try() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        for _ in 0..3 {
            let pass = fleet.pass(Reply::Refuse("7d 99%"));
            assert_eq!(pass.refusals[0].reason, SpawnRefusalReason::UsageLimit);
        }
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn a_second_launch_failure_in_a_row_needs_a_decision() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        assert_eq!(fleet.pass(Reply::Fail("no pane 4")).decisions, []);
        let waiting = fleet.pass(Reply::Fail("no pane 5"));
        assert_eq!(waiting.decisions, [], "1 failure is not a repeat");
        fleet.wait(30);
        let second = fleet.pass(Reply::Fail("no pane 5"));
        assert!(
            matches!(
                second.decisions.as_slice(),
                [DecisionNeeded::RepeatedLaunchFailure { reason, .. }] if reason == "no pane 5"
            ),
            "{:?}",
            second.decisions
        );
        assert_eq!(fleet.events(EventKind::AutoSpawnRefused).len(), 1);
    }

    #[test]
    fn pause_and_resume_change_the_run_and_write_1_note_each() {
        let mut fleet = Fleet::new();
        fleet.pause(Some("  re-plan\n wave 3 "));
        fleet.pause(Some("re-plan wave 3"));
        let paused = fleet.status();
        assert!(paused.paused);
        assert_eq!(paused.reason.as_deref(), Some("re-plan wave 3"));
        fleet.resume();
        fleet.resume();
        let resumed = fleet.status();
        assert!(!resumed.paused);
        assert_eq!(resumed.reason, None);
        assert_eq!(
            fleet.events(EventKind::Note),
            [
                "Automatic worker spawning is paused: re-plan wave 3",
                "Automatic worker spawning is resumed."
            ]
        );
    }

    #[test]
    fn a_resumed_run_spawns_on_the_next_pass() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.pause(None);
        let refusal = fleet.refused_before_spawning();
        assert_eq!(refusal.reason, SpawnRefusalReason::AutoSpawnPaused);
        assert_eq!(refusal.cause_ref, "no reason given");
        fleet.resume();
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn pause_of_an_unknown_run_is_an_error() {
        let mut fleet = Fleet::new();
        let out = fleet
            .store
            .immediate(|tx| pause(tx, "no-such-run", Actor::Operator, None));
        assert!(out.is_err());
    }

    #[test]
    fn status_lists_open_refusal_spans_and_the_newest_events() {
        let mut fleet = Fleet::new();
        let task = fleet.add_task("a");
        for (sub, ended) in [("load_limit", Some(NOW)), ("usage_limit", None)] {
            fleet
                .store
                .conn()
                .execute(
                    "INSERT INTO task_waits
                        (run_id, task_id, reason, sub_reason, cause_ref, started_at, ended_at)
                     VALUES (?1, ?2, ?3, ?4, 'claude: 7d 99%', ?5, ?6)",
                    params![
                        fleet.run_id,
                        task.task_id,
                        TaskWaitReason::SpawnRefused.as_str(),
                        sub,
                        NOW,
                        ended
                    ],
                )
                .unwrap();
        }
        fleet.pass(Reply::Refuse("7d 99%"));
        fleet.pass(Reply::Start);
        let status = fleet.status();
        let kinds: Vec<&str> = status
            .recent_events
            .iter()
            .map(|e| e.kind.as_str())
            .collect();
        assert_eq!(kinds, ["auto_spawned", "auto_spawn_refused"]);
        let json = serde_json::to_value(&status.active_refusals).unwrap();
        assert_eq!(
            json,
            serde_json::json!([{
                "task_id": task.task_id,
                "task": "T-1",
                "reason": "usage_limit",
                "cause_ref": "claude: 7d 99%"
            }])
        );
    }
}
