use std::collections::{BTreeMap, BTreeSet};

use crate::clock::civil::{DateTime, TimeDelta, Utc};
use anyhow::Result;
use rusqlite::{params, Connection, Transaction};
use serde::{Serialize, Serializer};

use super::model::{
    Actor, EventKind, SpawnRefusalReason, TaskStatus, TaskWaitReason, WorkerKind, WorkerStatus,
};
use super::runs::{self, Run};
use super::sql_words::{list, word, WORKERS_LIVE};
use super::status::EventLine;
use super::store::{optional, Store};
use super::tasks::{self, Task};
use super::util::{self, About};
use super::workers::{self, NewWorker};
use crate::clock;
use crate::roster::{Roster, Teammate};
use crate::routing::decision::{decide, Decision, GateFlags};
use crate::routing::eligible::eligible_fallbacks;
use crate::routing::policy::{default_max_workers, Policy};
use crate::routing::quota::{model_family, pool_for, PoolReading, QuotaView, State};
use crate::routing::runs_on::{carry, RunChoice};
use crate::runtime::machine::{Known, MachineSnapshot};

pub trait Spawner {
    fn spawn(&self, request: &SpawnRequest<'_>) -> SpawnOutcome;
}

#[derive(Debug, Clone, Copy)]
pub struct SpawnRequest<'a> {
    pub run: &'a Run,
    pub task_id: &'a str,
    pub persona: &'a str,
    pub pool: &'a str,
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
    WorkspaceGone {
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
        stopped: Vec::new(),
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
    if !run.auto_spawn_paused && !has_failed_launches(tx, run_id)? {
        return Ok(run);
    }
    set_paused(tx, run_id, false, None)?;
    run_note(tx, run_id, actor, RESUMED)?;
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

const RESUMED: &str = "Automatic worker spawning is resumed.";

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
    stopped: Vec<(String, RunChoice, Hold)>,
    pass: AutoSpawnPass,
}

struct Demand {
    task: Task,
    persona: String,
    choice: RunChoice,
    teammate: Option<Teammate>,
    falls_away: Vec<String>,
}

impl Demand {
    fn of(task: Task, persona: String, roster: &Roster) -> Demand {
        let choice = task.run_choice();
        let (teammate, falls_away) = roster
            .get(&persona)
            .map(|teammate| carry(roster, teammate, &choice))
            .map(|chosen| (chosen.teammate, chosen.falls_away))
            .unzip();
        Demand {
            task,
            persona,
            choice,
            teammate,
            falls_away: falls_away.unwrap_or_default(),
        }
    }

    fn losses(&self) -> String {
        match &self.teammate {
            Some(teammate) if !self.falls_away.is_empty() => format!(
                " On {} it runs without: {}.",
                teammate.agent,
                self.falls_away.join("; ")
            ),
            _ => String::new(),
        }
    }

    fn pool(&self) -> &'static str {
        self.teammate.as_ref().map_or("unknown", |t| {
            pool_for(t.agent.as_str(), t.model.as_deref().unwrap_or_default())
        })
    }
}

impl Engine<'_> {
    fn spawned_one(&mut self) -> Result<bool> {
        let run = runs::get(self.store.conn(), self.run_id)?;
        let running = RunningWorkers {
            live_in_run: live_workers(self.store.conn(), self.run_id)?,
            new_on_machine: new_workers(self.store.conn(), self.capacity.quota.now)?,
        };
        for (task, persona) in tasks_without_worker(self.store.conn(), self.run_id)? {
            if !self.settled.insert(task.task_id.clone()) {
                continue;
            }
            let demand = Demand::of(task, persona, self.capacity.roster);
            let hold = match self.hold_before_spawn(&run, running, &demand)? {
                Some(hold) => hold,
                None => match self.spawn(&run, &demand)? {
                    Some(hold) => hold,
                    None => return Ok(true),
                },
            };
            if hold.reason == SpawnRefusalReason::UsageLimit && self.stopped(&demand).is_none() {
                self.stop(&demand, &hold);
            }
            self.refuse(&demand, &hold)?;
        }
        Ok(false)
    }

    fn stopped(&self, demand: &Demand) -> Option<Hold> {
        self.stopped
            .iter()
            .find(|(persona, choice, _)| *persona == demand.persona && *choice == demand.choice)
            .map(|(_, _, hold)| hold.clone())
    }

    fn stop(&mut self, demand: &Demand, hold: &Hold) {
        let (persona, choice) = (demand.persona.clone(), demand.choice.clone());
        self.stopped.push((persona, choice, hold.clone()));
    }

    fn hold_before_spawn(
        &self,
        run: &Run,
        running: RunningWorkers,
        demand: &Demand,
    ) -> Result<Option<Hold>> {
        let failed = FailedLaunches::in_a_row(self.store.conn(), &demand.task)?;
        Ok(foreign_ledger_hold(self.capacity.foreign_ledger)
            .or_else(|| pause_hold(run))
            .or_else(|| failed.stop_hold())
            .or_else(|| capacity_hold(running, demand, self.capacity))
            .or_else(|| self.stopped(demand))
            .or_else(|| failed.retry_hold(self.capacity.quota.now))
            .or_else(|| failed.usage_hold(demand, self.capacity)))
    }

    fn spawn(&mut self, run: &Run, demand: &Demand) -> Result<Option<Hold>> {
        let task = &demand.task;
        let request = SpawnRequest {
            run,
            task_id: &task.task_id,
            persona: &demand.persona,
            pool: demand.pool(),
        };
        let newest_before = newest_worker(self.store.conn(), &task.task_id)?;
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
                text.push_str(&demand.losses());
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
            SpawnOutcome::Failed { reason } => {
                self.store.immediate(|tx| {
                    failed_worker_since(tx, newest_before.as_deref(), &request, &reason)
                })?;
                launch_hold(&reason)
            }
            SpawnOutcome::WorkspaceGone { reason } => {
                self.store.immediate(|tx| {
                    let worker =
                        failed_worker_since(tx, newest_before.as_deref(), &request, &reason)?;
                    mark_workspace_gone(tx, &worker)
                })?;
                launch_hold(&reason)
            }
        };
        self.stop(demand, &hold);
        let stopped = FailedLaunches::in_a_row(self.store.conn(), task)?.stop_hold();
        Ok(Some(stopped.unwrap_or(hold)))
    }

    fn refuse(&mut self, demand: &Demand, hold: &Hold) -> Result<()> {
        let task = &demand.task;
        let cause = self
            .store
            .immediate(|tx| record_refusal(tx, task, &demand.persona, hold))?;
        let decision = self.decision(demand, hold);
        self.pass.decisions.extend(decision);
        self.pass.refusals.push(TaskRefusal {
            task_id: task.task_id.clone(),
            task: task.short(),
            reason: hold.reason,
            cause_ref: cause,
        });
        Ok(())
    }

    fn decision(&self, demand: &Demand, hold: &Hold) -> Option<DecisionNeeded> {
        let task = &demand.task;
        let pools_are_exhausted = match hold.reason {
            SpawnRefusalReason::UsageLimit => true,
            SpawnRefusalReason::PoolPace => demand
                .teammate
                .as_ref()
                .is_some_and(|teammate| every_pool_blocks(teammate, self.capacity)),
            _ => false,
        };
        if pools_are_exhausted {
            let fallback = task
                .fallback_persona
                .clone()
                .filter(|_| task.has_unused_fallback())?;
            return Some(DecisionNeeded::MoveToFallback {
                task_id: task.task_id.clone(),
                task: task.short(),
                fallback_persona: fallback,
            });
        }
        (hold.subject == LAUNCHES_STOPPED).then(|| DecisionNeeded::RepeatedLaunchFailure {
            task_id: task.task_id.clone(),
            task: task.short(),
            reason: hold.measured.clone(),
        })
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
            Some(n) if *n > 0 && task.run_choice().is_default() => *n -= 1,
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

const LOAD_PER_NEW_WORKER: f64 = 4.0;

const LOAD_SHOWS_A_WORKER_AFTER_S: i64 = 120;

#[derive(Debug, Clone, Copy)]
struct RunningWorkers {
    live_in_run: usize,
    new_on_machine: u32,
}

fn new_workers(conn: &Connection, load_read_at: DateTime<Utc>) -> Result<u32> {
    let shown_by_the_load = load_read_at - TimeDelta::seconds(LOAD_SHOWS_A_WORKER_AFTER_S);
    Ok(conn.query_row(
        &format!(
            "SELECT count(*) FROM workers
             WHERE kind = {worker} AND status IN ({live}) AND spawned_at > ?1",
            worker = word(WorkerKind::Worker),
            live = list(WORKERS_LIVE)
        ),
        [clock::stamp(shown_by_the_load)],
        |r| r.get(0),
    )?)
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

const TRIES_WITH_THE_SAME_REASON: usize = 3;

const LAUNCHES_STOPPED: &str = "horch tries no more: ";

const USAGE_REFUSED: &str = "REFUSED:";

const WORKSPACE_GONE: &str = "the workspace of the run is gone: ";

struct FailedLaunches {
    newest_first: Vec<FailedLaunch>,
    usage_refusals_newest_first: Vec<FailedLaunch>,
    gone_workspace: Option<String>,
}

struct FailedLaunch {
    ended_at: String,
    reason: String,
    reason_without_ids: String,
    is_usage_refusal: bool,
}

impl FailedLaunches {
    fn in_a_row(conn: &Connection, task: &Task) -> Result<FailedLaunches> {
        let counted_from = CountStart::of(conn, task)?.at;
        let (usage_refusals_newest_first, newest_first) =
            failures_since_a_start(conn, task, &counted_from)?
                .into_iter()
                .partition(|failure| failure.is_usage_refusal);
        Ok(FailedLaunches {
            newest_first,
            usage_refusals_newest_first,
            gone_workspace: gone_workspace(conn, task, &counted_from)?,
        })
    }

    fn is_empty(&self) -> bool {
        self.newest_first.is_empty()
            && self.usage_refusals_newest_first.is_empty()
            && self.gone_workspace.is_none()
    }

    fn stop_hold(&self) -> Option<Hold> {
        let reason = self
            .gone_workspace
            .as_ref()
            .or_else(|| self.reason_out_of_tries())?;
        Some(Hold {
            reason: SpawnRefusalReason::HarnessUnavailable,
            subject: LAUNCHES_STOPPED.into(),
            measured: reason.clone(),
        })
    }

    fn reason_out_of_tries(&self) -> Option<&String> {
        let failures_like = |failure: &FailedLaunch| {
            self.newest_first
                .iter()
                .filter(|other| other.reason_without_ids == failure.reason_without_ids)
                .count()
        };
        self.newest_first
            .iter()
            .find(|failure| failures_like(failure) >= TRIES_WITH_THE_SAME_REASON)
            .map(|failure| &failure.reason)
    }

    fn retry_hold(&self, now: DateTime<Utc>) -> Option<Hold> {
        let newest = self.newest_first.first()?;
        let retry_at = clock::parse(&newest.ended_at)? + retry_delay(self.newest_first.len());
        (now < retry_at).then(|| launch_hold(&newest.reason))
    }

    fn usage_hold(&self, demand: &Demand, capacity: &Capacity<'_>) -> Option<Hold> {
        let newest = self.usage_refusals_newest_first.first()?;
        let refused_at = clock::parse(&newest.ended_at)?;
        let retry_at = refused_at + retry_delay(self.usage_refusals_newest_first.len());
        let teammate = demand.teammate.as_ref();
        let got_room = teammate.is_some_and(|t| got_room_since(refused_at, t, capacity));
        (capacity.quota.now < retry_at && !got_room).then(|| Hold {
            reason: SpawnRefusalReason::UsageLimit,
            subject: format!("{}: ", demand.pool()),
            measured: newest.reason.clone(),
        })
    }
}

fn got_room_since(refused_at: DateTime<Utc>, teammate: &Teammate, capacity: &Capacity<'_>) -> bool {
    let (view, roster) = (capacity.quota, capacity.roster);
    let mode = capacity.policy.balance_mode;
    let is_refused = matches!(
        decide(teammate, roster, view, mode, GateFlags::default()),
        Decision::Refuse { .. }
    );
    !is_refused
        && eligible_fallbacks(teammate, roster, view)
            .iter()
            .filter_map(|e| view.file.pools.get(&e.pool))
            .flat_map(times_of_change)
            .any(|at| refused_at < at && at <= view.now)
}

fn times_of_change(pool: &PoolReading) -> impl Iterator<Item = DateTime<Utc>> + '_ {
    let resets = pool.windows.iter().filter_map(|w| w.resets_at.as_deref());
    resets
        .chain(pool.observed_at.as_deref())
        .chain(pool.cooling_until.as_deref())
        .filter_map(clock::parse)
}

fn launch_hold(reason: &str) -> Hold {
    Hold {
        reason: SpawnRefusalReason::HarnessUnavailable,
        subject: String::new(),
        measured: reason.into(),
    }
}

fn retry_delay(failures: usize) -> TimeDelta {
    let seconds = (1..failures).fold(FIRST_RETRY_S, |wait, _| (wait * 2).min(LONGEST_RETRY_S));
    TimeDelta::seconds(seconds)
}

fn has_failed_launches(conn: &Connection, run_id: &str) -> Result<bool> {
    let queued = |task: &Task| task.status == TaskStatus::Queued.as_str();
    for task in tasks::of_run(conn, run_id)?.into_iter().filter(queued) {
        if !FailedLaunches::in_a_row(conn, &task)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Default)]
struct CountStart {
    event_id: i64,
    at: String,
}

impl CountStart {
    fn of(conn: &Connection, task: &Task) -> Result<CountStart> {
        let start = optional(conn.query_row(
            &format!(
                "SELECT event_id, at FROM events
                 WHERE (task_id = ?1 AND kind IN ({restarts}))
                    OR (run_id = ?2 AND task_id IS NULL AND kind = {note} AND text = ?3)
                 ORDER BY event_id DESC LIMIT 1",
                restarts = list(&[EventKind::Requeued, EventKind::Fallback]),
                note = word(EventKind::Note)
            ),
            params![task.task_id, task.run_id, RESUMED],
            |r| {
                Ok(CountStart {
                    event_id: r.get(0)?,
                    at: r.get(1)?,
                })
            },
        ))?;
        Ok(start.unwrap_or_default())
    }
}

fn failures_since_a_start(
    conn: &Connection,
    task: &Task,
    counted_from: &str,
) -> Result<Vec<FailedLaunch>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT ended_at, COALESCE(end_reason, ''), COALESCE(end_reason, '') LIKE ?3 || '%'
         FROM workers
         WHERE target_task_id = ?1 AND status IN ({unclaimed}) AND ended_at > ?2
            AND rowid > (SELECT COALESCE(max(rowid), 0) FROM workers
                         WHERE ?1 IN (target_task_id, task_id) AND status NOT IN ({unclaimed}))
         ORDER BY rowid DESC",
        unclaimed = list(&[WorkerStatus::LaunchFailed, WorkerStatus::NoTask])
    ))?;
    let failures = stmt
        .query_map(params![task.task_id, counted_from, USAGE_REFUSED], |r| {
            let reason: String = r.get(1)?;
            Ok(FailedLaunch {
                ended_at: r.get(0)?,
                reason_without_ids: without_ids(&reason),
                reason,
                is_usage_refusal: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(failures)
}

fn without_ids(reason: &str) -> String {
    reason
        .split_whitespace()
        .filter(|word| !word.contains(|c: char| c.is_ascii_digit()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn gone_workspace(conn: &Connection, task: &Task, counted_from: &str) -> Result<Option<String>> {
    optional(conn.query_row(
        &format!(
            "SELECT w.end_reason FROM workers w JOIN runs r ON r.run_id = w.run_id
             WHERE w.run_id = ?1 AND w.workspace_id IS r.workspace_id
                AND w.status = {failed} AND w.ended_at > ?2 AND w.end_reason LIKE ?3 || '%'
                AND w.rowid > (SELECT COALESCE(max(rowid), 0) FROM workers
                               WHERE run_id = ?1 AND kind = {worker} AND status <> {failed})
             ORDER BY w.rowid DESC LIMIT 1",
            failed = word(WorkerStatus::LaunchFailed),
            worker = word(WorkerKind::Worker)
        ),
        params![task.run_id, counted_from, WORKSPACE_GONE],
        |r| r.get(0),
    ))
}

fn newest_worker(conn: &Connection, task_id: &str) -> Result<Option<String>> {
    optional(conn.query_row(
        "SELECT worker_id FROM workers WHERE target_task_id = ?1 ORDER BY rowid DESC LIMIT 1",
        [task_id],
        |r| r.get(0),
    ))
}

fn failed_worker_since(
    tx: &Transaction,
    newest_before: Option<&str>,
    request: &SpawnRequest<'_>,
    reason: &str,
) -> Result<String> {
    let recorded = newest_worker(tx, request.task_id)?;
    if let Some(worker) = recorded.filter(|w| Some(w.as_str()) != newest_before) {
        return Ok(worker);
    }
    let new = NewWorker {
        run_id: request.run.run_id.clone(),
        persona: request.persona.into(),
        workspace_id: request.run.workspace_id.clone(),
        target_task_id: Some(request.task_id.into()),
        ..Default::default()
    };
    let worker = workers::insert(tx, &new)?;
    workers::launch_failed(tx, &worker, reason)?;
    Ok(worker)
}

fn mark_workspace_gone(tx: &Transaction, worker_id: &str) -> Result<()> {
    tx.execute(
        "UPDATE workers SET end_reason = ?2 || COALESCE(end_reason, '') WHERE worker_id = ?1",
        params![worker_id, WORKSPACE_GONE],
    )?;
    Ok(())
}

fn capacity_hold(
    running: RunningWorkers,
    demand: &Demand,
    capacity: &Capacity<'_>,
) -> Option<Hold> {
    worker_hold(running.live_in_run, capacity.machine, capacity.policy)
        .or_else(|| load_hold(running.new_on_machine, capacity.machine, capacity.policy))
        .or_else(|| pace_hold(demand.teammate.as_ref()?, capacity))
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

fn worker_hold(live: usize, machine: &MachineSnapshot, policy: &Policy) -> Option<Hold> {
    let (cap, subject) = match (policy.auto_spawn_max_workers, machine.cpus) {
        (Some(cap), _) => (cap, format!("cap {cap}: ")),
        (None, Known::Known(cpus)) => {
            let cap = default_max_workers(cpus);
            let origin = format!(
                "default for {cpus} CPUs, auto_spawn_max_workers in policy.json changes it"
            );
            (cap, format!("cap {cap} ({origin}): "))
        }
        (None, Known::Unknown) => return None,
    };
    (live >= cap).then(|| Hold {
        reason: SpawnRefusalReason::WorkerLimit,
        subject,
        measured: format!("{live} live"),
    })
}

fn load_hold(new_workers: u32, machine: &MachineSnapshot, policy: &Policy) -> Option<Hold> {
    let (Known::Known(cpus), Some(load)) = (machine.cpus, machine.load_average_1m) else {
        return None;
    };
    let limit = f64::from(cpus) * policy.auto_spawn_max_load_factor;
    let coming = f64::from(new_workers) * LOAD_PER_NEW_WORKER;
    let measured = match new_workers {
        0 => format!("load {load:.2}"),
        1 => format!("load {load:.2} + {coming:.2} for 1 new worker"),
        n => format!("load {load:.2} + {coming:.2} for {n} new workers"),
    };
    (machine.os != "windows" && cpus > 0 && load + coming >= limit).then(|| Hold {
        reason: SpawnRefusalReason::LoadLimit,
        subject: format!("{cpus} CPUs at limit {limit:.2}: "),
        measured,
    })
}

fn pace_hold(teammate: &Teammate, capacity: &Capacity<'_>) -> Option<Hold> {
    let (view, limit) = (capacity.quota, capacity.policy.auto_spawn_max_pace);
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

fn every_pool_blocks(teammate: &Teammate, capacity: &Capacity<'_>) -> bool {
    eligible_fallbacks(teammate, capacity.roster, capacity.quota)
        .iter()
        .filter(|e| e.is_eligible())
        .all(|e| e.pool_state.blocks())
}

fn record_refusal(tx: &Transaction, task: &Task, persona: &str, hold: &Hold) -> Result<String> {
    let intro = format!(
        "{} gets no {persona} worker: {}: ",
        task.short(),
        hold.reason
    );
    let recorded = last_refusal(tx, task)?
        .and_then(|text| text.strip_prefix(&intro).map(str::to_string))
        .filter(|cause| hold.continues(cause));
    if let Some(cause) = recorded {
        return Ok(cause);
    }
    let cause = hold.cause();
    util::event(
        tx,
        &about(task),
        Actor::Horch,
        EventKind::AutoSpawnRefused,
        &format!("{intro}{cause}"),
    )?;
    Ok(cause)
}

fn last_refusal(conn: &Connection, task: &Task) -> Result<Option<String>> {
    let refused = word(EventKind::AutoSpawnRefused);
    let last: Option<(bool, String)> = optional(conn.query_row(
        &format!(
            "SELECT kind = {refused}, text FROM events
             WHERE task_id = ?1 AND event_id > ?2 AND kind IN ({refused}, {ends})
             ORDER BY event_id DESC LIMIT 1",
            ends = list(ENDS_A_REFUSAL)
        ),
        params![task.task_id, CountStart::of(conn, task)?.event_id],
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
    use crate::routing::quota::{QuotaFile, Window, POOL_CLAUDE, POOL_CODEX, POOL_ZEN};
    use crate::runtime::machine::GpuClass;
    use crate::taskledger::runs::NewRun;
    use crate::taskledger::tasks::tests::ticket_that_runs_on;
    use crate::taskledger::tasks::NewTask;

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
        FailBeforeTheWorkerRow(&'static str),
        WorkspaceGone(&'static str),
    }

    const REFUSED: Reply = Reply::Refuse("7d 99%");
    const SECONDS_TO_RESET: i64 = 600;
    const ON_CODEX: &str = "primary harness `codex` model `gpt-5-codex`";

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
            let worker = store.immediate(|tx| workers::insert(tx, &new)).unwrap();
            date_spawn(store.conn(), &worker, self.now);
            worker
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
                        pool: request.pool.into(),
                        reason: reason.into(),
                    }
                }
                Reply::Fail(reason) => {
                    self.insert_failed_worker(request, reason);
                    SpawnOutcome::Failed {
                        reason: reason.into(),
                    }
                }
                Reply::FailBeforeTheWorkerRow(reason) => SpawnOutcome::Failed {
                    reason: reason.into(),
                },
                Reply::WorkspaceGone(reason) => {
                    self.insert_failed_worker(request, reason);
                    SpawnOutcome::WorkspaceGone {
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

        fn read_pool(&mut self, pool: &str, used: f64, seconds_to_reset: i64) {
            let resets_at = clock::stamp(self.now + TimeDelta::seconds(seconds_to_reset));
            let reading = PoolReading {
                observed_at: Some(clock::stamp(self.now)),
                windows: vec![Window::new(300, used, Some(resets_at), None)],
                ..Default::default()
            };
            self.quota.pools.insert(pool.into(), reading);
        }

        fn refused_until_the_wait_is_1_hour() -> Fleet {
            let mut fleet = Fleet::new();
            fleet.add_task("a");
            for wait in [30, 60, 120, 240, 480, 960, 1920] {
                assert!(fleet.tries_a_spawn(REFUSED));
                fleet.wait(wait);
            }
            fleet.read_pool(POOL_CLAUDE, 1.0, SECONDS_TO_RESET);
            fleet.read_pool(POOL_CODEX, 1.0, 18_000);
            assert!(fleet.tries_a_spawn(REFUSED));
            fleet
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

        fn add_task_on(&mut self, title: &str, runs_on: &str) -> Task {
            self.add(title, |new| {
                new.fallback = Some("dev".into());
                new.ticket_snapshot = ticket_that_runs_on(runs_on);
            })
        }

        fn with_a_ticket_on(runs_on: &str) -> Fleet {
            let mut fleet = Fleet::new();
            fleet.roster.insert_for_test(Teammate {
                generic: true,
                offered: true,
                ..teammate("codex-seat", HarnessKind::Codex, "gpt-5-codex", &[])
            });
            fleet.add_task_on("a", runs_on);
            fleet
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

        fn date_events_now(&mut self) {
            self.store
                .conn()
                .execute("UPDATE events SET at = ?1", [clock::stamp(self.now)])
                .unwrap();
            self.wait(1);
        }

        fn fail_until_stopped(&mut self, reason: &'static str) -> AutoSpawnPass {
            for wait in [30, 60] {
                assert!(self.tries_a_spawn(Reply::Fail(reason)));
                self.wait(wait);
            }
            self.pass(Reply::Fail(reason))
        }

        fn end_before_the_claim(&self, worker: &str) {
            self.store
                .conn()
                .execute(
                    "UPDATE workers SET status = ?2, end_reason = ?3, ended_at = ?4
                     WHERE worker_id = ?1",
                    params![
                        worker,
                        WorkerStatus::NoTask.as_str(),
                        "the agent exited with code 1 before it claimed a task",
                        clock::stamp(self.now)
                    ],
                )
                .unwrap();
        }

        fn set_status(&self, task: &Task, status: TaskStatus) {
            self.store
                .conn()
                .execute(
                    "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
                    params![task.task_id, status.as_str()],
                )
                .unwrap();
        }

        fn requeue(&mut self, task: &Task) {
            let id = task.task_id.clone();
            self.store
                .immediate(|tx| {
                    let held = tasks::hold(tx, &tasks::get(tx, &id)?, "fix the cause")?;
                    tasks::requeue_by_operator(tx, &held, "the cause is fixed")
                })
                .unwrap();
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
            let run_id = self.run_id.clone();
            self.add_live_worker_of(&run_id, 3600);
        }

        fn add_live_worker_of(&mut self, run_id: &str, age_s: i64) {
            let new = NewWorker {
                run_id: run_id.into(),
                persona: "other".into(),
                ..Default::default()
            };
            let worker = self
                .store
                .immediate(|tx| workers::insert(tx, &new))
                .unwrap();
            let spawned_at = self.now - TimeDelta::seconds(age_s);
            date_spawn(self.store.conn(), &worker, spawned_at);
        }

        fn add_tasks(&mut self, count: usize) {
            for n in 0..count {
                self.add_task(&format!("t{n}"));
            }
        }

        fn spawns_while_the_load_lags(&mut self, minutes: i64, load_per_worker: f64) -> usize {
            const PASS_EVERY_S: i64 = 30;
            let mut spawned = 0;
            for _ in 0..minutes * 60 / PASS_EVERY_S {
                spawned += self.pass(Reply::Start).spawned.len();
                self.wait(PASS_EVERY_S);
                let shown = 1.0 - (-(PASS_EVERY_S as f64) / 60.0).exp();
                let true_load = 1.0 + spawned as f64 * load_per_worker;
                let load = self.machine.load_average_1m.unwrap();
                self.machine.load_average_1m = Some(load + (true_load - load) * shown);
            }
            spawned
        }
    }

    fn date_spawn(conn: &Connection, worker: &str, at: DateTime<Utc>) {
        conn.execute(
            "UPDATE workers SET spawned_at = ?2 WHERE worker_id = ?1",
            params![worker, clock::stamp(at)],
        )
        .unwrap();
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
    fn fifty_startable_tasks_never_load_the_machine_far_above_its_limit() {
        let mut fleet = Fleet::new();
        fleet.machine = machine(32, 1.0);
        fleet.policy.auto_spawn_max_workers = Some(50);
        fleet.add_tasks(50);
        let spawned = fleet.spawns_while_the_load_lags(20, 4.0);
        let load = 1.0 + spawned as f64 * 4.0;
        assert!(spawned >= 8, "{spawned} workers use the idle machine");
        assert!(load <= 40.0, "{spawned} workers carry load {load}");
    }

    #[test]
    fn a_small_run_on_an_idle_machine_starts_in_1_pass() {
        let mut fleet = Fleet::new();
        fleet.machine = machine(32, 0.5);
        fleet.add_tasks(8);
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 8);
    }

    #[test]
    fn a_new_worker_of_another_run_counts_until_the_load_shows_it() {
        for (age_s, spawns) in [(0, 0), (119, 0), (120, 1)] {
            let mut fleet = Fleet::new();
            fleet.machine = machine(8, 4.0);
            fleet.add_task("a");
            let root = fleet.dir.path().to_path_buf();
            let new = NewRun {
                slug: "r2".into(),
                ..Default::default()
            };
            let other = fleet
                .store
                .immediate(|tx| runs::create(tx, &root, &new))
                .unwrap();
            fleet.add_live_worker_of(&other.run_id, age_s);
            let pass = fleet.pass(Reply::Start);
            assert_eq!(pass.spawned.len(), spawns, "{age_s} s");
            let causes: Vec<&str> = pass.refusals.iter().map(|r| r.cause_ref.as_str()).collect();
            let held = ["8 CPUs at limit 8.00: load 4.00 + 4.00 for 1 new worker"];
            assert_eq!(causes, held[spawns..], "{age_s} s");
        }
    }

    #[test]
    fn a_launch_that_failed_adds_no_load() {
        let mut fleet = Fleet::new();
        fleet.machine = machine(8, 4.0);
        fleet.add_task("a");
        fleet.pass(Reply::Fail("no pane"));
        fleet.add_task("b");
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn without_an_operator_value_the_cap_is_half_the_cpus() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        for _ in 0..4 {
            fleet.add_live_worker();
        }
        let refusal = fleet.refused_before_spawning();
        assert_eq!(refusal.reason, SpawnRefusalReason::WorkerLimit);
        assert_eq!(
            refusal.cause_ref,
            "cap 4 (default for 8 CPUs, auto_spawn_max_workers in policy.json changes it): 4 live"
        );
        fleet.policy.auto_spawn_max_workers = Some(5);
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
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
        fleet.wait(30);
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
    fn the_pace_hold_reads_the_pool_of_the_model_that_the_ticket_names() {
        let mut fleet = Fleet::with_a_ticket_on(ON_CODEX);
        fleet.set_pool(POOL_CODEX, PACE_1_8);
        let refusal = fleet.refused_before_spawning();
        assert_eq!(refusal.reason, SpawnRefusalReason::PoolPace);
        assert!(refusal.cause_ref.starts_with("codex at"), "{refusal:?}");
        fleet.set_pool(POOL_CODEX, PACE_1_0);
        fleet.set_pool(POOL_CLAUDE, PACE_1_8);
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn a_ticket_that_names_its_model_waits_for_that_pool_and_not_for_a_fallback() {
        let mut fleet = Fleet::with_a_ticket_on("primary model `sonnet`");
        fleet.set_pool(POOL_CLAUDE, PACE_1_8);
        let refusal = fleet.refused_before_spawning();
        assert_eq!(refusal.reason, SpawnRefusalReason::PoolPace);
    }

    #[test]
    fn the_wait_after_a_usage_refusal_names_the_pool_of_the_model_of_the_ticket() {
        let mut fleet = Fleet::with_a_ticket_on(ON_CODEX);
        let refused = fleet.pass(REFUSED).refusals.remove(0);
        assert_eq!(refused.cause_ref, "codex: 7d 99%");
        fleet.wait(1);
        assert_eq!(fleet.refused_before_spawning().cause_ref, "codex: 7d 99%");
    }

    #[test]
    fn a_refused_model_does_not_stop_the_same_persona_on_another_model() {
        let mut fleet = Fleet::with_a_ticket_on(ON_CODEX);
        fleet.add_task("b");
        fleet.add_task_on("c", ON_CODEX);
        let spawner = fleet.spawner(REFUSED);
        fleet.pass_with(&spawner);
        assert_eq!(spawner.asked.borrow().len(), 2, "1 try for each choice");
    }

    #[test]
    fn a_worker_on_its_way_to_any_task_does_not_count_for_a_ticket_with_a_choice() {
        let mut fleet = Fleet::with_a_ticket_on(ON_CODEX);
        let new = NewWorker {
            run_id: fleet.run_id.clone(),
            persona: "dev".into(),
            ..Default::default()
        };
        fleet
            .store
            .immediate(|tx| workers::insert(tx, &new))
            .unwrap();
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn the_start_report_names_what_the_teammate_loses_on_the_harness_of_the_ticket() {
        let mut fleet = Fleet::with_a_ticket_on(ON_CODEX);
        let mut dev = fleet.roster.get("dev").unwrap().clone();
        dev.disallowed_tools = vec!["Edit".into(), "Write".into()];
        fleet.roster.insert_for_test(dev);
        fleet.pass(Reply::Start);
        let text: String = fleet
            .store
            .conn()
            .query_row(
                "SELECT text FROM events WHERE kind = 'auto_spawned'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            text.ends_with(
                " On codex it runs without: tool permissions: disallowed_tools (Edit, Write)."
            ),
            "{text}"
        );
    }

    #[test]
    fn the_same_persona_on_another_model_is_a_fallback_to_decide_on() {
        let mut fleet = Fleet::with_a_ticket_on(ON_CODEX);
        let decisions = fleet.pass(REFUSED).decisions;
        assert!(
            matches!(&decisions[..], [DecisionNeeded::MoveToFallback { fallback_persona, .. }]
                if fallback_persona == "dev"),
            "{decisions:?}"
        );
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
        assert!(fleet.tries_a_spawn(Reply::Fail("no pane")));
        for (wait, new_reason) in [
            (30, "no brief"),
            (60, "no login"),
            (120, "no disk"),
            (240, "no harness"),
            (480, "no model"),
            (960, "no socket"),
            (1920, "no folder"),
            (3600, "no branch"),
            (3600, "no shell"),
        ] {
            fleet.wait(wait - 1);
            assert!(!fleet.tries_a_spawn(Reply::Fail(new_reason)), "{wait} s");
            fleet.wait(1);
            assert!(fleet.tries_a_spawn(Reply::Fail(new_reason)), "{wait} s");
        }
    }

    #[test]
    fn a_task_gets_no_4th_try_after_3_failures_with_the_same_reason() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        for (wait, reason) in [
            (30, "launch of 4f1c failed: no pane 4"),
            (60, "launch of 9b02 failed: no pane 5"),
            (86_400, "launch of 77ae failed: no pane 6"),
        ] {
            assert!(fleet.tries_a_spawn(Reply::Fail(reason)), "{reason}");
            fleet.wait(wait);
        }
        assert!(!fleet.tries_a_spawn(Reply::Start));
    }

    #[test]
    fn a_gone_workspace_stops_every_task_of_the_run_after_1_failure() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.add("b", |t| t.primary = "dev-codex".into());
        let spawner = fleet.spawner(Reply::WorkspaceGone("space sp1 not found"));
        let pass = fleet.pass_with(&spawner);
        assert_eq!(spawner.asked.borrow().len(), 1);
        assert_eq!(pass.decisions.len(), 2);
        fleet.wait(86_400);
        assert!(!fleet.tries_a_spawn(Reply::Start));
    }

    #[test]
    fn a_run_that_moves_to_another_workspace_spawns_again() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.pass(Reply::WorkspaceGone("space sp1 not found"));
        fleet
            .store
            .conn()
            .execute("UPDATE runs SET workspace_id = 'sp2'", [])
            .unwrap();
        fleet.wait(30);
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn a_stopped_task_asks_for_1_decision_with_the_reason_while_the_load_changes() {
        let mut fleet = Fleet::new();
        let task = fleet.add_task("a");
        let stopped = fleet.fail_until_stopped("no pane");
        let decision = DecisionNeeded::RepeatedLaunchFailure {
            task_id: task.task_id,
            task: "T-1".into(),
            reason: "no pane".into(),
        };
        assert_eq!(stopped.decisions, [decision]);
        let refused = fleet.events(EventKind::AutoSpawnRefused);
        assert!(refused.last().unwrap().ends_with("no pane"), "{refused:?}");
        for load in [9.0, 1.0, 9.0] {
            fleet.machine = machine(8, load);
            assert_eq!(fleet.pass(Reply::Start).decisions, stopped.decisions);
        }
        assert_eq!(fleet.events(EventKind::AutoSpawnRefused), refused);
    }

    #[test]
    fn a_resume_of_a_run_that_is_not_paused_starts_the_count_again() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        fleet.fail_until_stopped("no pane");
        let refused = fleet.events(EventKind::AutoSpawnRefused).len();
        fleet.resume();
        fleet.date_events_now();
        let stopped_again = fleet.fail_until_stopped("no pane");
        assert_eq!(stopped_again.decisions.len(), 1);
        assert!(fleet.events(EventKind::AutoSpawnRefused).len() > refused);
        fleet.wait(86_400);
        assert!(!fleet.tries_a_spawn(Reply::Start));
    }

    #[test]
    fn a_task_whose_agents_end_before_the_claim_gets_no_4th_agent() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        for wait in [30, 60, 86_400] {
            let spawned = fleet.pass(Reply::Start).spawned;
            assert_eq!(spawned.len(), 1, "before the wait of {wait} s");
            fleet.end_before_the_claim(&spawned[0].worker_id);
            assert!(!fleet.tries_a_spawn(Reply::Start), "it waits {wait} s");
            fleet.wait(wait);
        }
        let stopped = fleet.pass(Reply::Start);
        assert_eq!(stopped.spawned, []);
        assert!(
            matches!(
                &stopped.decisions[..],
                [DecisionNeeded::RepeatedLaunchFailure { reason, .. }]
                    if reason.contains("before it claimed a task")
            ),
            "{:?}",
            stopped.decisions
        );
    }

    #[test]
    fn a_resume_starts_the_count_of_a_task_that_waits_for_a_file_again() {
        let mut fleet = Fleet::new();
        let shared = |t: &mut NewTask| t.own = vec!["src/shared.rs".into()];
        fleet.add("a", shared);
        fleet.fail_until_stopped("no pane");
        let other = fleet.add("b", shared);
        fleet.set_status(&other, TaskStatus::Running);
        let startable = tasks::startable(fleet.store.conn(), &fleet.run_id).unwrap();
        assert_eq!(startable.len(), 0, "the other task holds the file");
        fleet.resume();
        fleet.date_events_now();
        fleet.set_status(&other, TaskStatus::Done);
        assert!(fleet.tries_a_spawn(Reply::Start));
    }

    #[test]
    fn a_requeue_starts_the_count_of_its_task_again() {
        let mut fleet = Fleet::new();
        let task = fleet.add_task("a");
        fleet.pass(Reply::WorkspaceGone("space sp1 not found"));
        fleet.requeue(&task);
        fleet.date_events_now();
        assert_eq!(fleet.fail_until_stopped("no pane").decisions.len(), 1);
    }

    #[test]
    fn a_launch_that_fails_before_its_worker_row_leaves_1_failed_worker() {
        let mut fleet = Fleet::new();
        let task = fleet.add_task("a");
        fleet.pass(Reply::FailBeforeTheWorkerRow("no horch binary"));
        let workers = workers::of_run(fleet.store.conn(), &fleet.run_id).unwrap();
        assert_eq!(workers.len(), 1);
        assert_eq!(workers[0].status, WorkerStatus::LaunchFailed.as_str());
        assert_eq!(workers[0].target_task_id, Some(task.task_id));
        assert_eq!(workers[0].end_reason.as_deref(), Some("no horch binary"));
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
    fn a_usage_refusal_waits_twice_as_long_after_each_try_and_never_stops() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        for wait in [30, 60, 120, 240, 480, 960, 1920, 3600, 3600] {
            assert!(fleet.tries_a_spawn(REFUSED), "before {wait} s");
            fleet.wait(wait - 1);
            assert_eq!(
                fleet.refused_before_spawning().reason,
                SpawnRefusalReason::UsageLimit
            );
            fleet.wait(1);
        }
        assert_eq!(fleet.events(EventKind::AutoSpawnRefused).len(), 1);
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn a_refused_launch_is_tried_1_time_at_the_reset_of_its_pool() {
        let mut fleet = Fleet::refused_until_the_wait_is_1_hour();
        fleet.wait(SECONDS_TO_RESET - 1);
        assert!(!fleet.tries_a_spawn(REFUSED));
        fleet.wait(1);
        assert!(fleet.tries_a_spawn(REFUSED));
        fleet.wait(31);
        assert!(!fleet.tries_a_spawn(REFUSED));
    }

    #[test]
    fn a_reading_that_replaced_the_reset_time_ends_the_wait_when_it_shows_room() {
        let mut fleet = Fleet::refused_until_the_wait_is_1_hour();
        fleet.wait(SECONDS_TO_RESET);
        fleet.read_pool(POOL_CLAUDE, 0.0, 18_000);
        fleet.wait(1);
        assert_eq!(fleet.pass(Reply::Start).spawned.len(), 1);
    }

    #[test]
    fn a_new_reading_of_a_full_pool_keeps_the_wait() {
        let mut fleet = Fleet::refused_until_the_wait_is_1_hour();
        fleet.wait(60);
        fleet.read_pool(POOL_CLAUDE, 1.0, SECONDS_TO_RESET);
        fleet.wait(1);
        assert!(!fleet.tries_a_spawn(REFUSED));
    }

    #[test]
    fn the_end_of_a_cooldown_ends_the_wait_of_a_refused_launch() {
        let mut fleet = Fleet::new();
        let zen = teammate("dev-zen", HarnessKind::OpenCode, "opencode/big", &[]);
        fleet.roster.insert_for_test(zen);
        fleet.add("a", |t| t.primary = "dev-zen".into());
        let cooling = PoolReading {
            cooling_until: Some(clock::stamp(fleet.now + TimeDelta::seconds(15))),
            ..Default::default()
        };
        fleet.quota.pools.insert(POOL_ZEN.into(), cooling);
        assert!(fleet.tries_a_spawn(REFUSED));
        fleet.wait(14);
        assert!(!fleet.tries_a_spawn(REFUSED));
        fleet.wait(1);
        assert!(fleet.tries_a_spawn(REFUSED));
    }

    #[test]
    fn tasks_of_a_refused_persona_share_1_wait() {
        let mut fleet = Fleet::new();
        fleet.add_tasks(3);
        assert!(fleet.tries_a_spawn(REFUSED));
        fleet.wait(29);
        assert!(!fleet.tries_a_spawn(REFUSED));
        fleet.wait(1);
        assert!(fleet.tries_a_spawn(REFUSED));
        fleet.wait(59);
        assert!(!fleet.tries_a_spawn(REFUSED));
    }

    #[test]
    fn a_resume_of_a_run_that_is_not_paused_ends_the_wait_of_a_refused_launch() {
        let mut fleet = Fleet::new();
        fleet.add_task("a");
        assert!(fleet.tries_a_spawn(REFUSED));
        fleet.resume();
        fleet.date_events_now();
        assert!(fleet.tries_a_spawn(REFUSED));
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
        fleet.wait(30);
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
