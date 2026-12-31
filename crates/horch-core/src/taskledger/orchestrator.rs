use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;

use super::catch_up;
use super::handoffs;
use super::model::{Actor, EventKind, OutboxEvent, RunStatus, WorkerKind, WorkerStatus};
use super::outbox::{self, Wake};
use super::presence::{self, Evidence, Lock, Presence};
use super::runs;
use super::sql_words::word;
use super::util::{self, About};
use super::workers::{self, NewWorker, Worker};
use crate::compaction::policy::{self, LegacyWitness};
use crate::procid::Identity;
use crate::workspace::paneshell::shell_word;

pub const RESPAWN_EVERY_S: i64 = 600;

pub const RESPAWNS_PER_RUN: i64 = 3;

pub const ROLE: &str = "orchestrator";

pub fn handoff_file(
    conn: &Connection,
    state_root: &Path,
    workspace: &str,
    project_root: &Path,
    session: &Worker,
) -> Result<PathBuf> {
    let current = policy::handoff_path(state_root, workspace, ROLE);
    let legacy = policy::legacy_handoff_path(project_root, ROLE);
    let witness = legacy_witness(conn, session)?;
    Ok(
        if policy::legacy_counts(modified(&current), modified(&legacy), witness) {
            legacy
        } else {
            current
        },
    )
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn legacy_witness(conn: &Connection, session: &Worker) -> Result<LegacyWitness> {
    let Some(started) = policy::session_start(session.started_at.as_deref()) else {
        return Ok(LegacyWitness::default());
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT w.status IN ({live}), coalesce(w.started_at, w.spawned_at)
         FROM workers w JOIN runs r ON r.run_id = w.run_id
         WHERE r.project_id = (SELECT project_id FROM runs WHERE run_id = ?1)
           AND w.role = ?2 AND w.worker_id <> ?3
           AND coalesce(w.previous_worker_id, '') <> ?3",
        live = super::sql_words::list(super::sql_words::WORKERS_LIVE)
    ))?;
    let others = stmt
        .query_map(params![session.run_id, ROLE, session.worker_id], |r| {
            Ok((r.get::<_, bool>(0)?, r.get::<_, Option<String>>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let rival = others
        .iter()
        .any(|(live, at)| policy::is_rival(started, policy::session_start(at.as_deref()), *live));
    Ok(LegacyWitness {
        started: Some(started),
        rival,
    })
}

pub fn respawn_handoff(conn: &Connection, state_root: &Path, workspace: &str) -> Result<PathBuf> {
    let previous: Option<String> = conn
        .query_row(
            &format!(
                "SELECT previous_worker_id FROM workers
                 WHERE workspace_id = ?1 AND role = ?2 AND previous_worker_id IS NOT NULL
                   AND status IN ({live})
                 ORDER BY rowid DESC LIMIT 1",
                live = super::sql_words::list(super::sql_words::WORKERS_LIVE)
            ),
            params![workspace, ROLE],
            |r| r.get(0),
        )
        .optional()?;
    let session = previous
        .map(|id| workers::find(conn, &id))
        .transpose()?
        .flatten();
    let Some((session, run_id)) = session.and_then(|s| s.run_id.clone().map(|r| (s, r))) else {
        return Ok(policy::handoff_path(state_root, workspace, ROLE));
    };
    let run = runs::get(conn, &run_id)?;
    handoff_file(
        conn,
        state_root,
        workspace,
        Path::new(&run.project_root),
        &session,
    )
}

pub const RESPAWN_ENV: &str = "HORCH_ORCHESTRATOR_RESPAWN";

pub const RESPAWNED: &str = "orchestrator-respawned";

pub fn decisions_file(slug: &str) -> String {
    format!("ai_docs/plans/{slug}/decisions.md")
}

pub fn first_instruction(slug: &str, number: i64, handoff: &Path) -> String {
    format!(
        "== Respawn ==\n\
         horch respawned this orchestrator because the agent of the earlier one exited. \
         This is respawn {number} of {RESPAWNS_PER_RUN} in run {slug}. \
         Before you do other work, do these 3 steps in order:\n\
         1. Read {handoff}.\n\
         2. Read {decisions}.\n\
         3. Run horch ledger status, and continue run {slug} from it.\n\
         A file that does not exist gives no information. Do not stop because of it.",
        decisions = decisions_file(slug),
        handoff = handoff.display(),
    )
}

pub fn parse_respawn_env(value: &str) -> Option<(String, i64)> {
    let (slug, number) = value.trim().rsplit_once(' ')?;
    let number = number.parse().ok()?;
    (!slug.is_empty()).then(|| (slug.to_string(), number))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Guard {
    pub stopped_at: Option<String>,
    pub respawns: i64,
    pub last_respawn_at: Option<String>,
}

pub fn guard(conn: &Connection, run_id: &str) -> Result<Guard> {
    Ok(conn.query_row(
        "SELECT orchestrator_stopped_at, orchestrator_respawns, last_respawn_at
         FROM runs WHERE run_id = ?1",
        [run_id],
        |r| {
            Ok(Guard {
                stopped_at: r.get(0)?,
                respawns: r.get(1)?,
                last_respawn_at: r.get(2)?,
            })
        },
    )?)
}

pub fn record_stop(conn: &Connection, run_id: &str) -> Result<bool> {
    let n = conn.execute(
        "UPDATE runs SET orchestrator_stopped_at = ?2
         WHERE run_id = ?1 AND orchestrator_stopped_at IS NULL",
        params![run_id, util::now()],
    )?;
    Ok(n == 1)
}

pub fn launch_runs(
    conn: &Connection,
    root: &Path,
    workspace: &str,
    resumed_from: &[String],
    respawn: Option<&str>,
) -> Result<Vec<runs::Run>> {
    let active: Vec<runs::Run> = runs::of_project(conn, root)?
        .into_iter()
        .filter(|r| r.status == RunStatus::Active.as_str())
        .collect();
    if let Some(slug) = respawn {
        return Ok(active.into_iter().filter(|r| r.slug == slug).collect());
    }
    let of = |ws: &str| {
        active
            .iter()
            .filter(|r| r.workspace_id.as_deref() == Some(ws))
            .collect::<Vec<_>>()
    };
    let planned = |runs: Vec<&runs::Run>| -> Vec<runs::Run> {
        let planned = runs.into_iter().filter(|r| !runs::is_solo(r));
        planned.cloned().collect()
    };
    let own = planned(of(workspace));
    let resumed = resumed_from
        .iter()
        .map(|ws| runs::planned_first(of(ws)))
        .find(|runs| !runs.is_empty())
        .map(|runs| runs.into_iter().cloned().collect())
        .unwrap_or_default();
    let choices = [own, resumed, planned(active.iter().collect())];
    Ok(choices
        .into_iter()
        .find(|runs| !runs.is_empty())
        .unwrap_or_default())
}

pub fn no_run_line(
    conn: &Connection,
    left: &[runs::Run],
    evidence: &dyn Evidence,
) -> Result<String> {
    let (mut gone, mut kept) = (Vec::new(), Vec::new());
    for run in left {
        match presence::of(conn, run, evidence)? {
            Presence::Gone(_) => gone.push(run.slug.as_str()),
            Presence::Live(h) => kept.push(format!("{} runs (PID {})", run.slug, h.pid)),
            Presence::Unknown(_) => kept.push(format!("{} cannot be judged", run.slug)),
        }
    }
    let mut line = format!(
        "This orchestrator takes no run, because {} runs are active.",
        left.len()
    );
    if !gone.is_empty() {
        line.push_str(&format!(
            " The orchestrator of each of these is gone: {}. Take 1 with: horch ledger run claim <slug>.",
            gone.join(", ")
        ));
    }
    if !kept.is_empty() {
        line.push_str(&format!(
            " The orchestrator of the others: {}.",
            kept.join(", ")
        ));
    }
    Ok(line)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Launch,
    Command,
    Operator,
}

impl By {
    fn words(self) -> &'static str {
        match self {
            By::Launch => "An orchestrator launch",
            By::Command | By::Operator => "An orchestrator command",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Seat<'a> {
    pub workspace: &'a str,
    pub pane: Option<&'a str>,
    pub backend: crate::runtime::Backend,
    pub state_root: &'a Path,
    pub by: By,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Claimed {
    Unchanged,
    Changed(String),
    Skipped {
        text: String,
        workspace: String,
        pid: u32,
    },
    Unjudged(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Claim {
    pub claimed: Claimed,
    pub digest: Option<String>,
}

impl Claim {
    fn refused(claimed: Claimed) -> Result<Claim> {
        Ok(Claim {
            claimed,
            digest: None,
        })
    }
}

pub fn claim_on(
    tx: &Transaction,
    run_id: &str,
    seat: &Seat,
    evidence: &dyn Evidence,
) -> Result<Claim> {
    let run = runs::get(tx, run_id)?;
    if run.status != RunStatus::Active.as_str() {
        return Claim::refused(Claimed::Unchanged);
    }
    let workspace = seat.workspace;
    let moves = run.workspace_id.as_deref() != Some(workspace);
    let mut changes = Vec::new();
    match owner(tx, &run, seat, moves, evidence)? {
        None => {}
        Some(Presence::Gone(why)) if !moves => {
            changes.push(format!("the recorded orchestrator is gone ({why})"));
        }
        Some(Presence::Gone(_)) => {}
        Some(Presence::Unknown(why)) if seat.by == By::Operator => {
            changes.push(format!(
                "the operator says that the recorded orchestrator is gone (horch cannot tell: {why})"
            ));
        }
        Some(_) if !moves && seat.by != By::Launch => {
            return Claim::refused(Claimed::Unchanged);
        }
        Some(held) => return Claim::refused(not_free(&run, held)),
    }
    if moves {
        refuse_a_taken_workspace(tx, &run, workspace)?;
        changes.push(format!(
            "workspace {} -> {workspace}",
            run.workspace_id.as_deref().unwrap_or("(none)")
        ));
    }
    if let Some(at) = guard(tx, run_id)?.stopped_at {
        changes.push(format!("orchestrator stop {at} -> cleared"));
    }
    tx.execute(
        "UPDATE runs SET workspace_id = ?2, orchestrator_stopped_at = NULL WHERE run_id = ?1",
        params![run_id, workspace],
    )?;
    let holder = match evidence.lock(workspace) {
        Lock::Held(h) => Some(h),
        _ => None,
    };
    let orch = live_orchestrator(tx, &run, seat, holder)?;
    let moved_from = run.workspace_id.as_deref().filter(|_| moves);
    let digest = catch_up::collect(tx, &run, moved_from, seat.state_root)?;
    if changes.is_empty() {
        return Ok(Claim {
            claimed: Claimed::Unchanged,
            digest,
        });
    }
    let text = format!(
        "{} claims run {}: {}.",
        seat.by.words(),
        run.slug,
        changes.join("; ")
    );
    util::event(
        tx,
        &About {
            run: Some(run_id),
            worker: Some(&orch),
            ..Default::default()
        },
        Actor::Horch,
        EventKind::Note,
        &text,
    )?;
    Ok(Claim {
        claimed: Claimed::Changed(text),
        digest,
    })
}

fn owner(
    conn: &Connection,
    run: &runs::Run,
    seat: &Seat,
    moves: bool,
    evidence: &dyn Evidence,
) -> Result<Option<Presence>> {
    if !moves && seat.by == By::Launch {
        return Ok(presence::rival(conn, run, seat.pane, evidence)?.map(|r| r.held));
    }
    presence::of(conn, run, evidence).map(Some)
}

fn not_free(run: &runs::Run, held: Presence) -> Claimed {
    let workspace = run.workspace_id.clone().unwrap_or_default();
    match held {
        Presence::Live(h) => Claimed::Skipped {
            text: format!(
                "Run {} stays in workspace {workspace}: its orchestrator runs there (PID {}).",
                run.slug, h.pid
            ),
            workspace,
            pid: h.pid,
        },
        Presence::Unknown(why) | Presence::Gone(why) => Claimed::Unjudged(format!(
            "Run {slug} stays in workspace {workspace}: horch cannot tell whether its \
             orchestrator runs ({why}). Ask the operator whether it is gone. Only after the \
             operator says so, run horch ledger run claim {word} --operator-says-gone.",
            slug = run.slug,
            word = shell_word(&run.slug)
        )),
    }
}

fn refuse_a_taken_workspace(tx: &Transaction, run: &runs::Run, workspace: &str) -> Result<()> {
    if runs::is_solo(run) {
        return Ok(());
    }
    let other = runs::of_project(tx, Path::new(&run.project_root))?
        .into_iter()
        .find(|r| {
            r.run_id != run.run_id
                && r.status == RunStatus::Active.as_str()
                && !runs::is_solo(r)
                && r.workspace_id.as_deref() == Some(workspace)
        });
    match other {
        Some(o) => anyhow::bail!(
            "run {} cannot move to workspace {workspace}: run {} is active there",
            run.slug,
            o.slug,
        ),
        None => Ok(()),
    }
}

fn live_orchestrator(
    tx: &Transaction,
    run: &runs::Run,
    seat: &Seat,
    holder: Option<Holder>,
) -> Result<String> {
    let unassigned = bind_unassigned_worker(tx, run, seat.workspace, seat.backend)?;
    let current = run
        .orchestrator_worker_id
        .as_deref()
        .map(|id| workers::find(tx, id))
        .transpose()?
        .flatten();
    let live = current
        .as_ref()
        .filter(|o| o.status().is_ok_and(|s| s.is_live()))
        .map(|o| o.worker_id.clone());
    let id = match unassigned.or(live) {
        Some(id) => id,
        None => workers::insert(
            tx,
            &NewWorker {
                run_id: run.run_id.clone(),
                kind: Some(WorkerKind::Orchestrator),
                persona: "orchestrator".into(),
                role: Some("orchestrator".into()),
                previous_worker_id: current.map(|o| o.worker_id),
                ..Default::default()
            },
        )?,
    };
    tx.execute(
        &format!(
            "UPDATE workers SET workspace_id = ?2, pane_id = coalesce(?3, pane_id), backend = ?4,
                agent_pid = ?5, agent_started = ?6, status = {working},
                started_at = coalesce(started_at, spawned_at)
             WHERE worker_id = ?1",
            working = word(WorkerStatus::Working)
        ),
        params![
            id,
            seat.workspace,
            seat.pane,
            seat.backend.as_str(),
            holder.map(|h| h.pid as i64),
            holder.and_then(|h| h.started).map(|s| s as i64)
        ],
    )?;
    runs::set_orchestrator(tx, &run.run_id, &id)?;
    Ok(id)
}

pub fn bind_unassigned_worker(
    tx: &Transaction,
    run: &runs::Run,
    workspace: &str,
    backend: crate::runtime::Backend,
) -> Result<Option<String>> {
    let worker = workers::find_live_orchestrator_in_workspace(tx, workspace)?;
    let Some(worker) = worker.filter(|worker| {
        worker.run_id.is_none()
            && worker.backend == backend
            && worker.project_root.as_deref() == Some(run.project_root.as_str())
    }) else {
        return Ok(None);
    };
    workers::bind_run(tx, &worker.worker_id, &run.run_id)?;
    Ok(Some(worker.worker_id))
}

pub fn lock_dir(ledger_db: &Path) -> PathBuf {
    ledger_db
        .parent()
        .map(|p| p.join("locks"))
        .unwrap_or_else(|| PathBuf::from("locks"))
}

fn lock_name(workspace: &str) -> String {
    let safe: String = workspace
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("orchestrator-{safe}")
}

pub fn lock(dir: &Path, workspace: &str) -> Result<Option<crate::fsx::DirLockGuard>> {
    match crate::fsx::DirLock::acquire(
        dir,
        &lock_name(workspace),
        std::time::Duration::from_secs(365 * 24 * 3600),
        std::time::Duration::ZERO,
    ) {
        Ok(g) => Ok(Some(g)),
        Err(crate::fsx::FsxError::LockTimeout { .. }) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Holder {
    pub pid: u32,
    pub started: Option<u64>,
}

fn owner_file(dir: &Path, workspace: &str) -> PathBuf {
    dir.join(format!("{}.lock", lock_name(workspace)))
        .join("owner")
}

fn owner_of(bytes: &[u8]) -> Option<(Holder, String)> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let holder = Holder {
        pid: u32::try_from(v["pid"].as_u64()?).ok()?,
        started: v["started"].as_u64(),
    };
    Some((holder, v["host"].as_str().unwrap_or_default().to_string()))
}

pub fn lock_owner(dir: &Path, workspace: &str) -> Lock {
    let path = owner_file(dir, workspace);
    let unclear = |why: &str| Lock::Unclear(format!("{why} {}", path.display()));
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Lock::Free,
        Err(_) => return unclear("horch cannot read"),
    };
    let Some((h, host)) = owner_of(&bytes) else {
        return unclear("no process is named in");
    };
    if crate::fsx::is_another_host(&host) {
        return Lock::Foreign(format!(
            "PID {} on the host {host} holds its lock, and horch cannot check that host",
            h.pid
        ));
    }
    match crate::procid::identity(h.pid, h.started) {
        Identity::Same => Lock::Held(h),
        Identity::Gone => Lock::Ended(h.pid),
        Identity::Unknown => unclear("horch cannot check the start time of the PID in"),
    }
}

pub trait Probe {
    fn lock(&self, workspace: &str) -> Lock;
    fn alive(&self, pid: u32, started: Option<u64>) -> bool;
    fn workspace_open(&self, workspace: &str) -> Option<bool>;
}

pub struct Os<'a> {
    pub lock_dir: &'a Path,
    pub herdr_open: &'a dyn Fn(&str) -> Option<bool>,
}

impl Probe for Os<'_> {
    fn lock(&self, workspace: &str) -> Lock {
        lock_owner(self.lock_dir, workspace)
    }

    fn alive(&self, pid: u32, started: Option<u64>) -> bool {
        match started {
            Some(s) => crate::procid::is_same(pid, s),
            None => crate::procid::alive(pid, None),
        }
    }

    fn workspace_open(&self, workspace: &str) -> Option<bool> {
        (self.herdr_open)(workspace)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Respawn {
    pub run_id: String,
    pub slug: String,
    pub project_root: String,
    pub workspace_id: String,
    pub old_pane_id: Option<String>,
    pub old_worker_id: String,
    pub new_worker_id: String,
    pub number: i64,
    pub finish_steps: Vec<String>,
}

impl Respawn {
    pub fn env_value(&self) -> String {
        format!("{} {}", self.slug, self.number)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Outcome {
    Nothing,
    Registered(u32),
    Waiting(i64),
    NotRespawned(String),
    Respawned(Respawn),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    pub outcome: Outcome,
    pub wake_id: Option<String>,
}

pub fn check(
    tx: &Transaction,
    run_id: &str,
    now: &str,
    probe: &dyn Probe,
    state_root: &Path,
) -> Result<Checked> {
    let nothing = || {
        Ok(Checked {
            outcome: Outcome::Nothing,
            wake_id: None,
        })
    };
    let run = runs::get(tx, run_id)?;
    if run.status != RunStatus::Active.as_str() || guard(tx, run_id)?.stopped_at.is_some() {
        return nothing();
    }
    let Some(orch) = run
        .orchestrator_worker_id
        .as_deref()
        .map(|id| workers::find(tx, id))
        .transpose()?
        .flatten()
    else {
        return nothing();
    };
    let Some(workspace) = orch.workspace_id.clone().or(run.workspace_id.clone()) else {
        return nothing();
    };
    let status = orch.status()?;
    if !status.is_live() {
        return nothing();
    }
    let recorded_lives = orch
        .agent_pid
        .is_some_and(|pid| probe.alive(pid as u32, orch.agent_started.map(|s| s as u64)));
    match probe.lock(&workspace) {
        Lock::Held(h) if recorded_lives && orch.agent_pid != Some(h.pid.into()) => {
            return nothing()
        }
        Lock::Held(h) => return register(tx, &orch, h, now),
        Lock::Unclear(_) | Lock::Foreign(_) => return nothing(),
        Lock::Free | Lock::Ended(_) => {}
    }
    if status == WorkerStatus::Spawning {
        return pending(tx, &run, &orch, &workspace, now, probe);
    }
    let Some(pid) = orch.agent_pid.filter(|_| !recorded_lives) else {
        return nothing();
    };
    match probe.workspace_open(&workspace) {
        None => nothing(),
        Some(false) => end_without_respawn(
            tx,
            &run,
            &orch,
            &format!("the orchestrator agent PID {pid} exited"),
            &format!("its workspace {workspace} is gone"),
        ),
        Some(true) => {
            let handoff = handoff_file(
                tx,
                state_root,
                &workspace,
                Path::new(&run.project_root),
                &orch,
            )?;
            dead(tx, &run, &orch, &workspace, &handoff, pid, now)
        }
    }
}

fn register(tx: &Transaction, orch: &Worker, h: Holder, now: &str) -> Result<Checked> {
    let same =
        orch.agent_pid == Some(h.pid as i64) && orch.agent_started == h.started.map(|s| s as i64);
    let pending = orch.status == WorkerStatus::Spawning.as_str();
    if same && !pending {
        return Ok(Checked {
            outcome: Outcome::Nothing,
            wake_id: None,
        });
    }
    tx.execute(
        &format!(
            "UPDATE workers SET agent_pid = ?2, agent_started = ?3, status = {working},
                started_at = coalesce(started_at, ?4)
             WHERE worker_id = ?1",
            working = word(WorkerStatus::Working)
        ),
        params![
            orch.worker_id,
            h.pid as i64,
            h.started.map(|s| s as i64),
            now
        ],
    )?;
    Ok(Checked {
        outcome: Outcome::Registered(h.pid),
        wake_id: None,
    })
}

fn dead(
    tx: &Transaction,
    run: &runs::Run,
    orch: &Worker,
    workspace: &str,
    handoff: &Path,
    pid: i64,
    now: &str,
) -> Result<Checked> {
    let number = match allowed(tx, &run.run_id, now)? {
        Allowed::Next(n) => n,
        Allowed::Wait(left) => {
            return Ok(Checked {
                outcome: Outcome::Waiting(left),
                wake_id: None,
            })
        }
        Allowed::Spent => {
            return end_without_respawn(
                tx,
                run,
                orch,
                &format!("the orchestrator agent PID {pid} exited"),
                &format!("the run used its {RESPAWNS_PER_RUN} respawns"),
            )
        }
    };
    let recorded = archive_handoff(tx, run, orch, handoff)?;
    workers::hand_off(tx, &orch.worker_id, &recorded.to_string_lossy())?;
    let new_id = workers::insert(
        tx,
        &NewWorker {
            run_id: run.run_id.clone(),
            kind: Some(WorkerKind::Orchestrator),
            persona: "orchestrator".into(),
            role: Some("orchestrator".into()),
            workspace_id: Some(workspace.to_string()),
            previous_worker_id: Some(orch.worker_id.clone()),
            backend: orch.backend,
            ..Default::default()
        },
    )?;
    tx.execute(
        &format!(
            "UPDATE workers SET status = {spawning} WHERE worker_id = ?1",
            spawning = word(WorkerStatus::Spawning)
        ),
        [&new_id],
    )?;
    runs::set_orchestrator(tx, &run.run_id, &new_id)?;
    count_respawn(tx, &run.run_id, number, now)?;
    let text = format!(
        "{RESPAWNED}: respawn {number} of {RESPAWNS_PER_RUN}. The agent PID {pid} of orchestrator \
         {old} exited. Orchestrator {new_id} starts in workspace {workspace} and reads \
         {handoff}, {decisions} and horch ledger status first.",
        handoff = handoff.display(),
        old = orch.worker_id,
        decisions = decisions_file(&run.slug),
    );
    util::event(
        tx,
        &About {
            run: Some(&run.run_id),
            worker: Some(&new_id),
            ..Default::default()
        },
        Actor::Watchdog,
        EventKind::Note,
        &text,
    )?;
    let wake_id = outbox::write(
        tx,
        &run.run_id,
        &Wake::new(
            OutboxEvent::OrchestratorRespawned,
            new_id.clone(),
            format!("NOTE: {text}"),
        ),
    )?;
    Ok(Checked {
        outcome: Outcome::Respawned(Respawn {
            run_id: run.run_id.clone(),
            slug: run.slug.clone(),
            project_root: run.project_root.clone(),
            workspace_id: workspace.to_string(),
            old_pane_id: orch.pane_id.clone(),
            old_worker_id: orch.worker_id.clone(),
            new_worker_id: new_id,
            number,
            finish_steps: run.finish_steps.clone(),
        }),
        wake_id,
    })
}

fn archive_handoff(
    tx: &Transaction,
    run: &runs::Run,
    orch: &Worker,
    handoff: &Path,
) -> Result<PathBuf> {
    if !handoff.is_file() {
        return Ok(handoff.to_path_buf());
    }
    let error = match handoffs::archive_final(tx, orch, handoff) {
        Ok(copy) => return Ok(copy),
        Err(error) => error,
    };
    util::event(
        tx,
        &About {
            run: Some(&run.run_id),
            worker: Some(&orch.worker_id),
            ..Default::default()
        },
        Actor::Watchdog,
        EventKind::Note,
        &format!("The orchestrator handoff is not archived: {error:#}"),
    )?;
    Ok(handoff.to_path_buf())
}

enum Allowed {
    Next(i64),
    Wait(i64),
    Spent,
}

fn allowed(tx: &Transaction, run_id: &str, now: &str) -> Result<Allowed> {
    let g = guard(tx, run_id)?;
    if g.respawns >= RESPAWNS_PER_RUN {
        return Ok(Allowed::Spent);
    }
    let since = g
        .last_respawn_at
        .as_deref()
        .and_then(|t| util::seconds_between(t, now));
    Ok(match since {
        Some(since) if since < RESPAWN_EVERY_S => Allowed::Wait(RESPAWN_EVERY_S - since),
        _ => Allowed::Next(g.respawns + 1),
    })
}

fn count_respawn(tx: &Transaction, run_id: &str, number: i64, now: &str) -> Result<()> {
    tx.execute(
        "UPDATE runs SET orchestrator_respawns = ?2, last_respawn_at = ?3 WHERE run_id = ?1",
        params![run_id, number, now],
    )?;
    Ok(())
}

fn pending(
    tx: &Transaction,
    run: &runs::Run,
    orch: &Worker,
    workspace: &str,
    now: &str,
    probe: &dyn Probe,
) -> Result<Checked> {
    let what = "the orchestrator respawn did not start";
    match probe.workspace_open(workspace) {
        None => {
            return Ok(Checked {
                outcome: Outcome::Nothing,
                wake_id: None,
            })
        }
        Some(false) => {
            return end_without_respawn(
                tx,
                run,
                orch,
                what,
                &format!("its workspace {workspace} is gone"),
            )
        }
        Some(true) => {}
    }
    let number = match allowed(tx, &run.run_id, now)? {
        Allowed::Next(n) => n,
        Allowed::Wait(left) => {
            return Ok(Checked {
                outcome: Outcome::Waiting(left),
                wake_id: None,
            })
        }
        Allowed::Spent => {
            return end_without_respawn(
                tx,
                run,
                orch,
                what,
                &format!("the run used its {RESPAWNS_PER_RUN} respawns"),
            )
        }
    };
    count_respawn(tx, &run.run_id, number, now)?;
    let previous = orch
        .previous_worker_id
        .as_deref()
        .map(|id| workers::find(tx, id))
        .transpose()?
        .flatten();
    let text = format!(
        "{RESPAWNED}: respawn {number} of {RESPAWNS_PER_RUN}. Orchestrator {id} did not start          after the last launch. horch launches it again in workspace {workspace}.",
        id = orch.worker_id,
    );
    util::event(
        tx,
        &About {
            run: Some(&run.run_id),
            worker: Some(&orch.worker_id),
            ..Default::default()
        },
        Actor::Watchdog,
        EventKind::Note,
        &text,
    )?;
    Ok(Checked {
        outcome: Outcome::Respawned(Respawn {
            run_id: run.run_id.clone(),
            slug: run.slug.clone(),
            project_root: run.project_root.clone(),
            workspace_id: workspace.to_string(),
            old_pane_id: orch
                .pane_id
                .clone()
                .or_else(|| previous.as_ref().and_then(|p| p.pane_id.clone())),
            old_worker_id: orch
                .previous_worker_id
                .clone()
                .unwrap_or_else(|| orch.worker_id.clone()),
            new_worker_id: orch.worker_id.clone(),
            number,
            finish_steps: run.finish_steps.clone(),
        }),
        wake_id: None,
    })
}

fn end_without_respawn(
    tx: &Transaction,
    run: &runs::Run,
    orch: &Worker,
    what: &str,
    why: &str,
) -> Result<Checked> {
    let reason = format!("{what}; no respawn: {why}");
    let end_as = if orch.status == WorkerStatus::Spawning.as_str() {
        WorkerStatus::LaunchFailed
    } else {
        WorkerStatus::Incomplete
    };
    workers::end(tx, &orch.worker_id, end_as, &reason, None)?;
    util::event(
        tx,
        &About {
            run: Some(&run.run_id),
            worker: Some(&orch.worker_id),
            ..Default::default()
        },
        Actor::Watchdog,
        EventKind::Note,
        &format!("Orchestrator {}: {reason}.", orch.worker_id),
    )?;
    Ok(Checked {
        outcome: Outcome::NotRespawned(why.to_string()),
        wake_id: None,
    })
}

pub fn launch_failed(conn: &Connection, respawn: &Respawn, error: &str) -> Result<()> {
    util::event(
        conn,
        &About {
            run: Some(&respawn.run_id),
            worker: Some(&respawn.new_worker_id),
            ..Default::default()
        },
        Actor::Watchdog,
        EventKind::Note,
        &format!(
            "Orchestrator respawn {} did not start: {error}",
            respawn.number
        ),
    )
}

pub fn status_line(conn: &Connection, run_id: &str) -> Result<Option<String>> {
    let g = guard(conn, run_id)?;
    let mut parts = Vec::new();
    if g.respawns > 0 {
        parts.push(format!(
            "respawned {} of {RESPAWNS_PER_RUN}, last at {}",
            g.respawns,
            g.last_respawn_at.as_deref().unwrap_or("-")
        ));
    }
    if let Some(at) = &g.stopped_at {
        parts.push(format!("stopped at {at}, no respawn"));
    }
    Ok((!parts.is_empty()).then(|| format!("Orchestrator: {}.", parts.join("; "))))
}

#[cfg(test)]
mod tests {
    use super::super::presence::tests::Facts;
    use super::*;
    use crate::clock::civil::{DateTime, TimeDelta, Utc};
    use crate::taskledger::runs::NewRun;
    use crate::taskledger::Store;
    use std::cell::Cell;

    struct Fake {
        holder: Cell<Option<Holder>>,
        alive: Cell<bool>,
        open: Cell<Option<bool>>,
    }

    impl Fake {
        fn dead() -> Fake {
            Fake {
                holder: Cell::new(None),
                alive: Cell::new(false),
                open: Cell::new(Some(true)),
            }
        }
    }

    impl Probe for Fake {
        fn lock(&self, workspace: &str) -> Lock {
            Evidence::lock(self, workspace)
        }
        fn alive(&self, _: u32, _: Option<u64>) -> bool {
            self.alive.get()
        }
        fn workspace_open(&self, _: &str) -> Option<bool> {
            self.open.get()
        }
    }

    impl Evidence for Fake {
        fn lock(&self, _: &str) -> Lock {
            self.holder.get().map_or(Lock::Free, Lock::Held)
        }
        fn process(&self, _: u32, _: Option<u64>) -> Identity {
            if self.alive.get() {
                Identity::Same
            } else {
                Identity::Gone
            }
        }
        fn pane_open(&self, _: &Worker) -> Option<bool> {
            self.open.get()
        }
    }

    fn world() -> (tempfile::TempDir, Store, String) {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let run_id = store
            .immediate(|tx| {
                let r = runs::create(
                    tx,
                    dir.path(),
                    &NewRun {
                        slug: "r1".into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )?;
                let id = workers::insert(
                    tx,
                    &NewWorker {
                        run_id: r.run_id.clone(),
                        kind: Some(WorkerKind::Orchestrator),
                        persona: "orchestrator".into(),
                        role: Some("orchestrator".into()),
                        workspace_id: Some("w1".into()),
                        pane_id: Some("p1".into()),
                        ..Default::default()
                    },
                )?;
                tx.execute(
                    "UPDATE workers SET status = 'working', agent_pid = 4242, agent_started = 1
                     WHERE worker_id = ?1",
                    [&id],
                )?;
                runs::set_orchestrator(tx, &r.run_id, &id)?;
                Ok(r.run_id)
            })
            .unwrap();
        (dir, store, run_id)
    }

    #[cfg(unix)]
    #[test]
    fn the_command_to_claim_an_unjudged_run_quotes_the_run() {
        let (_dir, store, run_id) = world();
        let mut run = runs::get(store.conn(), &run_id).unwrap();
        run.slug = "a $(b) `c` d'e\nf".into();
        let Claimed::Unjudged(text) = not_free(&run, Presence::Unknown("no lock".into())) else {
            panic!("the run is not unjudged");
        };
        let command = "horch ledger run claim 'a $(b) `c` d'\\''e\nf' --operator-says-gone.";
        assert!(text.ends_with(command), "{text}");
    }

    fn at(t0: &DateTime<Utc>, secs: i64) -> String {
        crate::clock::stamp(*t0 + TimeDelta::seconds(secs))
    }

    const STATE: &str = "/no-such-state-root";

    fn pass(store: &mut Store, run_id: &str, now: &str, probe: &Fake) -> Outcome {
        store
            .immediate(|tx| check(tx, run_id, now, probe, Path::new(STATE)))
            .unwrap()
            .outcome
    }

    fn register_dead(store: &Store, run_id: &str) {
        let run = runs::get(store.conn(), run_id).unwrap();
        store
            .conn()
            .execute(
                "UPDATE workers SET status = 'working', agent_pid = 5000, agent_started = 2
                 WHERE worker_id = ?1",
                [run.orchestrator_worker_id.unwrap()],
            )
            .unwrap();
    }

    #[test]
    fn trf_38_a_dead_orchestrator_in_an_active_run_respawns_with_the_handoff_decisions_and_status()
    {
        let (_dir, mut store, run_id) = world();
        let t0 = crate::clock::now();
        let Outcome::Respawned(r) = pass(&mut store, &run_id, &at(&t0, 0), &Fake::dead()) else {
            panic!("a confirmed death respawns");
        };
        assert_eq!((r.number, r.workspace_id.as_str()), (1, "w1"));
        assert_eq!(r.old_pane_id.as_deref(), Some("p1"));

        let old = workers::get(store.conn(), &r.old_worker_id).unwrap();
        assert_eq!(old.status, "incomplete");
        assert_eq!(old.end_reason.as_deref(), Some("handed_off"));
        let handoff = format!("{STATE}/handoffs/w1/orchestrator-whats-next.md");
        assert_eq!(old.handoff_path.as_deref(), Some(handoff.as_str()));

        let new = workers::get(store.conn(), &r.new_worker_id).unwrap();
        assert_eq!(
            (new.kind.as_str(), new.status.as_str()),
            ("orchestrator", "spawning"),
            "launch-pending until a pass observes the lock holder"
        );
        assert_eq!(
            new.previous_worker_id.as_deref(),
            Some(r.old_worker_id.as_str())
        );
        let run = runs::get(store.conn(), &run_id).unwrap();
        assert_eq!(
            run.orchestrator_worker_id.as_deref(),
            Some(r.new_worker_id.as_str())
        );

        let first = first_instruction(&r.slug, r.number, Path::new(&handoff));
        let handoff_at = first.find(&handoff).unwrap();
        let decisions_at = first.find("ai_docs/plans/r1/decisions.md").unwrap();
        let status_at = first.find("horch ledger status").unwrap();
        assert!(
            handoff_at < decisions_at && decisions_at < status_at,
            "{first}"
        );
        assert_eq!(
            parse_respawn_env(&r.env_value()),
            Some(("r1".to_string(), 1))
        );
    }

    fn legacy_of(dir: &tempfile::TempDir) -> PathBuf {
        dir.path()
            .canonicalize()
            .unwrap()
            .join("ai_docs/handoffs/orchestrator-whats-next.md")
    }

    fn write_at(path: &Path, secs_from_now: i64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
        let t = SystemTime::from(crate::clock::now() + TimeDelta::seconds(secs_from_now));
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    fn orchestrator_of(store: &Store, run_id: &str) -> Worker {
        let run = runs::get(store.conn(), run_id).unwrap();
        workers::get(store.conn(), run.orchestrator_worker_id.as_deref().unwrap()).unwrap()
    }

    fn set_started(store: &Store, run_id: &str, secs_from_now: i64) {
        let id = orchestrator_of(store, run_id).worker_id;
        let t0 = crate::clock::now();
        store
            .conn()
            .execute(
                "UPDATE workers SET started_at = ?2 WHERE worker_id = ?1",
                params![id, at(&t0, secs_from_now)],
            )
            .unwrap();
    }

    fn original_of(store: &Store, copy: &str) -> String {
        store
            .conn()
            .query_row(
                "SELECT original_path FROM run_files WHERE kind = 'handoff' AND evidence_path = ?1",
                [copy],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn respawn_names(store: &mut Store, run_id: &str) -> Option<String> {
        let t0 = crate::clock::now();
        let Outcome::Respawned(r) = pass(store, run_id, &at(&t0, 0), &Fake::dead()) else {
            panic!("a confirmed death respawns");
        };
        workers::get(store.conn(), &r.old_worker_id)
            .unwrap()
            .handoff_path
    }

    fn state_root_handoff() -> String {
        format!("{STATE}/handoffs/w1/orchestrator-whats-next.md")
    }

    #[test]
    fn fu_a17_a_respawn_names_the_legacy_handoff_when_only_it_exists() {
        let (dir, mut store, run_id) = world();
        set_started(&store, &run_id, -3_600);
        let legacy = legacy_of(&dir);
        write_at(&legacy, -60);
        let copy = respawn_names(&mut store, &run_id).unwrap();
        assert_eq!(Some(original_of(&store, &copy).as_str()), legacy.to_str());
        assert_eq!(std::fs::read_to_string(copy).unwrap(), "x");
    }

    #[test]
    fn a_handoff_over_the_evidence_limit_does_not_stop_the_respawn() {
        let (dir, mut store, run_id) = world();
        set_started(&store, &run_id, -3_600);
        let legacy = legacy_of(&dir);
        write_at(&legacy, -60);
        std::fs::File::options()
            .write(true)
            .open(&legacy)
            .unwrap()
            .set_len(crate::taskledger::evidence::MAX_EVIDENCE_BYTES + 1)
            .unwrap();
        assert_eq!(
            respawn_names(&mut store, &run_id).as_deref(),
            legacy.to_str()
        );
        let noted: bool = store
            .conn()
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM events WHERE run_id = ?1
                    AND text LIKE '%handoff is not archived%over the evidence limit%')",
                [&run_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(noted);
    }

    #[test]
    fn a_legacy_handoff_from_before_the_session_is_not_named() {
        let (dir, mut store, run_id) = world();
        set_started(&store, &run_id, -60);
        write_at(&legacy_of(&dir), -3_600);
        assert_eq!(
            respawn_names(&mut store, &run_id),
            Some(state_root_handoff())
        );
    }

    #[test]
    fn a_legacy_handoff_without_a_session_start_is_not_named() {
        let (dir, mut store, run_id) = world();
        write_at(&legacy_of(&dir), -60);
        assert_eq!(
            respawn_names(&mut store, &run_id),
            Some(state_root_handoff())
        );
    }

    #[test]
    fn a_live_orchestrator_in_another_workspace_of_the_project_blocks_the_legacy_handoff() {
        let (dir, mut store, run_id) = world();
        set_started(&store, &run_id, -3_600);
        write_at(&legacy_of(&dir), -60);
        add_live_orchestrator(&mut store, &dir, "w2");
        assert_eq!(
            respawn_names(&mut store, &run_id),
            Some(state_root_handoff())
        );
    }

    fn add_live_orchestrator(store: &mut Store, dir: &tempfile::TempDir, workspace: &str) {
        store
            .immediate(|tx| {
                let r = runs::create(
                    tx,
                    dir.path(),
                    &NewRun {
                        slug: "r2".into(),
                        workspace_id: Some(workspace.into()),
                        ..Default::default()
                    },
                )?;
                let id = workers::insert(
                    tx,
                    &NewWorker {
                        run_id: r.run_id,
                        kind: Some(WorkerKind::Orchestrator),
                        persona: "orchestrator".into(),
                        role: Some("orchestrator".into()),
                        workspace_id: Some(workspace.into()),
                        ..Default::default()
                    },
                )?;
                tx.execute(
                    "UPDATE workers SET status = 'working' WHERE worker_id = ?1",
                    [&id],
                )?;
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn fu_a17_with_both_files_the_newer_qualified_one_wins() {
        let (dir, store, run_id) = world();
        set_started(&store, &run_id, -3_600);
        let state = dir.path().join("state");
        let project = dir.path().canonicalize().unwrap();
        let orch = orchestrator_of(&store, &run_id);
        let current = crate::compaction::policy::handoff_path(&state, "w1", ROLE);
        let legacy = legacy_of(&dir);
        let named = || handoff_file(store.conn(), &state, "w1", &project, &orch).unwrap();
        assert_eq!(named(), current);
        write_at(&legacy, -120);
        write_at(&current, -60);
        assert_eq!(named(), current);
        write_at(&legacy, -30);
        assert_eq!(named(), legacy);
    }

    #[test]
    fn a_respawn_launch_names_the_handoff_of_the_predecessor() {
        let (dir, mut store, run_id) = world();
        set_started(&store, &run_id, -3_600);
        let legacy = legacy_of(&dir);
        write_at(&legacy, -60);
        respawn_names(&mut store, &run_id);
        let named = respawn_handoff(store.conn(), Path::new(STATE), "w1").unwrap();
        assert_eq!(named, legacy);
    }

    #[test]
    fn trf_38_a_live_lock_holder_is_registered_and_never_respawned() {
        let (_dir, mut store, run_id) = world();
        let now = crate::clock::now_stamp();
        let probe = Fake::dead();
        probe.holder.set(Some(Holder {
            pid: 777,
            started: Some(9),
        }));
        assert_eq!(
            pass(&mut store, &run_id, &now, &probe),
            Outcome::Registered(777)
        );
        let run = runs::get(store.conn(), &run_id).unwrap();
        let w = workers::get(store.conn(), run.orchestrator_worker_id.as_deref().unwrap()).unwrap();
        assert_eq!((w.agent_pid, w.agent_started), (Some(777), Some(9)));
        assert_eq!(pass(&mut store, &run_id, &now, &probe), Outcome::Nothing);

        probe.holder.set(None);
        probe.alive.set(true);
        assert_eq!(pass(&mut store, &run_id, &now, &probe), Outcome::Nothing);
    }

    #[test]
    fn trf_38_an_unconfirmed_death_never_respawns() {
        let (_dir, mut store, run_id) = world();
        let now = crate::clock::now_stamp();
        let run = runs::get(store.conn(), &run_id).unwrap();
        let orch = run.orchestrator_worker_id.unwrap();
        let probe = Fake::dead();
        probe.open.set(None);
        assert_eq!(pass(&mut store, &run_id, &now, &probe), Outcome::Nothing);
        store
            .conn()
            .execute(
                "UPDATE workers SET agent_pid = NULL WHERE worker_id = ?1",
                [&orch],
            )
            .unwrap();
        assert_eq!(
            pass(&mut store, &run_id, &now, &Fake::dead()),
            Outcome::Nothing
        );
        assert_eq!(guard(store.conn(), &run_id).unwrap().respawns, 0);
    }

    #[test]
    fn trf_38_a_gone_workspace_ends_the_orchestrator_with_no_respawn() {
        let (_dir, mut store, run_id) = world();
        let now = crate::clock::now_stamp();
        let probe = Fake::dead();
        probe.open.set(Some(false));
        let out = pass(&mut store, &run_id, &now, &probe);
        assert!(
            matches!(&out, Outcome::NotRespawned(why) if why.contains("w1 is gone")),
            "{out:?}"
        );
        assert_eq!(
            pass(&mut store, &run_id, &now, &probe),
            Outcome::Nothing,
            "1 event only"
        );
        assert_eq!(guard(store.conn(), &run_id).unwrap().respawns, 0);
    }

    #[test]
    fn trf_39_no_respawn_after_a_deliberate_stop() {
        let (_dir, mut store, run_id) = world();
        let now = crate::clock::now_stamp();
        assert!(record_stop(store.conn(), &run_id).unwrap());
        let first = guard(store.conn(), &run_id).unwrap().stopped_at;
        assert!(
            !record_stop(store.conn(), &run_id).unwrap(),
            "the first stop stays"
        );
        assert_eq!(guard(store.conn(), &run_id).unwrap().stopped_at, first);
        assert_eq!(
            pass(&mut store, &run_id, &now, &Fake::dead()),
            Outcome::Nothing
        );
        assert_eq!(guard(store.conn(), &run_id).unwrap().respawns, 0);
        let line = status_line(store.conn(), &run_id).unwrap().unwrap();
        assert!(line.contains("stopped at"), "{line}");
    }

    #[test]
    fn trf_39_run_close_records_the_stop_and_a_closed_run_never_respawns() {
        let (_dir, mut store, run_id) = world();
        let now = crate::clock::now_stamp();
        let run = runs::get(store.conn(), &run_id).unwrap();
        store
            .immediate(|tx| runs::close_run(tx, &run, Some("test")))
            .unwrap();
        assert!(guard(store.conn(), &run_id).unwrap().stopped_at.is_some());
        store
            .conn()
            .execute(
                "UPDATE runs SET orchestrator_stopped_at = NULL WHERE run_id = ?1",
                [&run_id],
            )
            .unwrap();
        assert_eq!(
            pass(&mut store, &run_id, &now, &Fake::dead()),
            Outcome::Nothing
        );
        assert_eq!(guard(store.conn(), &run_id).unwrap().respawns, 0);
    }

    #[test]
    fn trf_40_at_most_1_respawn_per_10_min_and_3_per_run() {
        let (_dir, mut store, run_id) = world();
        let t0 = crate::clock::now();
        let probe = Fake::dead();
        let mut respawns = Vec::new();
        for secs in (0..=3000).step_by(30) {
            match pass(&mut store, &run_id, &at(&t0, secs), &probe) {
                Outcome::Respawned(r) => {
                    respawns.push((secs, r.number));
                    register_dead(&store, &run_id);
                }
                Outcome::Waiting(left) => assert!(left > 0 && left <= RESPAWN_EVERY_S),
                Outcome::NotRespawned(why) => {
                    assert!(why.contains("3 respawns"), "{why}");
                    respawns.push((secs, 0));
                }
                Outcome::Nothing => {}
                other => panic!("at {secs} s: {other:?}"),
            }
        }
        assert_eq!(respawns, vec![(0, 1), (600, 2), (1200, 3), (1230, 0)]);
        let g = guard(store.conn(), &run_id).unwrap();
        assert_eq!((g.respawns, g.last_respawn_at), (3, Some(at(&t0, 1200))));

        let events: i64 = store
            .conn()
            .query_row(
                "SELECT count(*) FROM events WHERE run_id = ?1 AND text LIKE 'orchestrator-respawned:%'",
                [&run_id],
                |r| r.get(0),
            )
            .unwrap();
        let wakes: i64 = store
            .conn()
            .query_row(
                "SELECT count(*) FROM outbox WHERE run_id = ?1 AND event = 'orchestrator-respawned'",
                [&run_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!((events, wakes), (3, 3));
        let run = runs::get(store.conn(), &run_id).unwrap();
        let board = crate::taskledger::status::render(
            &crate::taskledger::status::report(store.conn(), &run).unwrap(),
        );
        assert!(
            board.contains(&format!(
                "Orchestrator: respawned 3 of 3, last at {}.",
                at(&t0, 1200)
            )),
            "{board}"
        );
    }

    fn seat(workspace: &str, by: By) -> Seat<'_> {
        Seat {
            workspace,
            pane: Some("p9"),
            backend: crate::runtime::Backend::Herdr,
            state_root: Path::new("/no-state"),
            by,
        }
    }

    fn claim_in(
        store: &mut Store,
        run_id: &str,
        ws: &str,
        evidence: &dyn Evidence,
    ) -> Result<Claimed> {
        let seat = seat(ws, By::Launch);
        store
            .immediate(|tx| claim_on(tx, run_id, &seat, evidence))
            .map(|c| c.claimed)
    }

    fn command_in(store: &mut Store, run_id: &str, ws: &str, evidence: &dyn Evidence) -> Claimed {
        let seat = seat(ws, By::Command);
        store
            .immediate(|tx| claim_on(tx, run_id, &seat, evidence))
            .unwrap()
            .claimed
    }

    fn chosen(
        store: &Store,
        root: &Path,
        ws: &str,
        resumed: &[&str],
        respawn: Option<&str>,
    ) -> Vec<String> {
        let resumed: Vec<String> = resumed.iter().map(|w| w.to_string()).collect();
        launch_runs(store.conn(), root, ws, &resumed, respawn)
            .unwrap()
            .into_iter()
            .map(|r| r.slug)
            .collect()
    }

    fn new_run(store: &mut Store, root: &Path, slug: &str, ws: &str) -> String {
        store
            .immediate(|tx| {
                runs::create(
                    tx,
                    root,
                    &NewRun {
                        slug: slug.into(),
                        workspace_id: Some(ws.into()),
                        ..Default::default()
                    },
                )
            })
            .unwrap()
            .run_id
    }

    #[test]
    fn rb_01_a_launch_takes_its_own_then_the_resumed_then_the_only_run() {
        let (dir, mut store, _) = world();
        let root = dir.path();
        assert_eq!(
            chosen(&store, root, "w9", &[], None),
            ["r1"],
            "the only run"
        );
        new_run(&mut store, root, "r2", "w2");
        new_run(&mut store, root, "r3", "w3");
        assert_eq!(chosen(&store, root, "w2", &["w1"], None), ["r2"], "its own");
        assert_eq!(chosen(&store, root, "w9", &["w1"], None), ["r1"]);
        assert_eq!(
            chosen(&store, root, "w9", &["w8", "w3", "w1"], None),
            ["r3"],
            "the newest workspace of the session that has a run"
        );
        assert_eq!(chosen(&store, root, "w9", &[], None), ["r3", "r2", "r1"]);
        assert_eq!(chosen(&store, root, "w9", &["w1"], Some("r2")), ["r2"]);
    }

    #[test]
    fn rb_01_a_solo_run_is_taken_only_by_the_session_that_had_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        new_run(&mut store, dir.path(), "solo-a", "w1");
        assert!(chosen(&store, dir.path(), "w9", &[], None).is_empty());
        assert_eq!(chosen(&store, dir.path(), "w9", &["w1"], None), ["solo-a"]);
        new_run(&mut store, dir.path(), "r1", "w1");
        assert_eq!(chosen(&store, dir.path(), "w9", &["w1"], None), ["r1"]);
    }

    #[test]
    fn rb_01_a_run_of_another_project_is_not_a_candidate() {
        let (dir, mut store, _) = world();
        let other = tempfile::tempdir().unwrap();
        new_run(&mut store, other.path(), "far", "w7");
        assert_eq!(chosen(&store, dir.path(), "w9", &["w7"], None), ["r1"]);
        assert_eq!(chosen(&store, other.path(), "w9", &["w1"], None), ["far"]);
    }

    #[test]
    fn rb_01_the_line_names_each_run_whose_orchestrator_is_gone() {
        let (dir, mut store, _) = world();
        new_run(&mut store, dir.path(), "r2", "w2");
        new_run(&mut store, dir.path(), "r3", "w3");
        let left = launch_runs(store.conn(), dir.path(), "w9", &[], None).unwrap();
        let facts = Facts::new().holding("w2", 22);
        assert_eq!(
            no_run_line(store.conn(), &left, &facts).unwrap(),
            "This orchestrator takes no run, because 3 runs are active. The orchestrator of each \
             of these is gone: r1. Take 1 with: horch ledger run claim <slug>. The orchestrator \
             of the others: r3 cannot be judged, r2 runs (PID 22)."
        );
    }

    #[test]
    fn rb_04_a_claim_refuses_a_live_and_an_unjudged_orchestrator_and_writes_nothing() {
        let (_dir, mut store, run_id) = world();
        let before = runs::get(store.conn(), &run_id).unwrap();
        let held = Facts::new().holding("w1", 7).holding("w2", 8);
        let mut by_pid = Facts::new().holding("w2", 8);
        by_pid.process = Identity::Same;
        for live in [held, by_pid] {
            for by in [By::Launch, By::Command] {
                let out = store
                    .immediate(|tx| claim_on(tx, &run_id, &seat("w2", by), &live))
                    .unwrap();
                assert!(matches!(out.claimed, Claimed::Skipped { .. }), "{out:?}");
                assert_eq!(out.digest, None);
            }
        }
        let torn = Facts::new().with("w1", Lock::Unclear("torn".into()));
        let Claimed::Unjudged(text) = command_in(&mut store, &run_id, "w2", &torn) else {
            panic!("a torn lock proves nothing")
        };
        assert!(
            text.contains("cannot tell") && text.contains("torn"),
            "{text}"
        );
        assert_eq!(runs::get(store.conn(), &run_id).unwrap(), before);
        assert!(claim_events(&store, &run_id).is_empty());
    }

    #[test]
    fn rb_03_a_command_in_the_runs_workspace_takes_it_back_once() {
        let (_dir, mut store, run_id) = world();
        let Claimed::Changed(text) = command_in(&mut store, &run_id, "w1", &Facts::new()) else {
            panic!("the recorded agent is gone")
        };
        assert!(
            text.starts_with(
                "An orchestrator command claims run r1: the recorded orchestrator is gone"
            ),
            "{text}"
        );
        assert_eq!(
            command_in(&mut store, &run_id, "w1", &Facts::new()),
            Claimed::Unchanged,
            "no process is recorded now, so nothing proves that it is gone"
        );
        let live = Facts::new().holding("w1", 9);
        assert_eq!(
            command_in(&mut store, &run_id, "w1", &live),
            Claimed::Unchanged
        );
    }

    #[test]
    fn rb_04_a_claim_records_the_process_that_holds_the_new_workspace() {
        let (_dir, mut store, run_id) = world();
        let facts = Facts::new().holding("w2", 88);
        claim_in(&mut store, &run_id, "w2", &facts).unwrap();
        let orch = |store: &Store| {
            let run = runs::get(store.conn(), &run_id).unwrap();
            workers::get(store.conn(), &run.orchestrator_worker_id.unwrap()).unwrap()
        };
        let w = orch(&store);
        assert_eq!((w.agent_pid, w.agent_started), (Some(88), Some(1)));
        claim_in(&mut store, &run_id, "w3", &Facts::new()).unwrap();
        let w = orch(&store);
        assert_eq!((w.agent_pid, w.agent_started), (None, None));
    }

    #[test]
    fn rb_04_of_2_claims_at_once_1_wins() {
        let (dir, store, run_id) = world();
        drop(store);
        let db = dir.path().join("ledger.sqlite3");
        let locks = lock_dir(&db);
        let meeting = Meeting::default();
        let outcomes: Vec<Result<Claimed>> = std::thread::scope(|s| {
            let racers = ["w2", "w3"].map(|ws| {
                let (db, locks, meeting, run_id) = (&db, &locks, &meeting, &run_id);
                s.spawn(move || {
                    let _held = lock(locks, ws).unwrap().unwrap();
                    let mut store = Store::open(db).unwrap();
                    meeting.all_ready.wait();
                    let judge = JudgesTogether { locks, meeting };
                    let out = claim_in(&mut store, run_id, ws, &judge);
                    meeting.all_ready.wait();
                    out
                })
            });
            racers.map(|r| r.join().unwrap()).into()
        });
        let won = |c: &&Result<Claimed>| matches!(c, Ok(Claimed::Changed(_)));
        let lost = |c: &&Result<Claimed>| matches!(c, Ok(Claimed::Skipped { .. }));
        assert_eq!(outcomes.iter().filter(won).count(), 1, "{outcomes:?}");
        assert_eq!(outcomes.iter().filter(lost).count(), 1, "{outcomes:?}");
    }

    struct Meeting {
        all_ready: std::sync::Barrier,
        judges: std::sync::Mutex<usize>,
        second_came: std::sync::Condvar,
    }

    impl Default for Meeting {
        fn default() -> Meeting {
            Meeting {
                all_ready: std::sync::Barrier::new(2),
                judges: std::sync::Mutex::new(0),
                second_came: std::sync::Condvar::new(),
            }
        }
    }

    struct JudgesTogether<'a> {
        locks: &'a Path,
        meeting: &'a Meeting,
    }

    impl Evidence for JudgesTogether<'_> {
        fn lock(&self, workspace: &str) -> Lock {
            if workspace == "w1" {
                let mut judges = self.meeting.judges.lock().unwrap();
                *judges += 1;
                self.meeting.second_came.notify_all();
                let a_second = std::time::Duration::from_secs(1);
                let both =
                    self.meeting
                        .second_came
                        .wait_timeout_while(judges, a_second, |judges| *judges < 2);
                drop(both);
            }
            lock_owner(self.locks, workspace)
        }
        fn process(&self, pid: u32, started: Option<u64>) -> Identity {
            crate::procid::identity(pid, started)
        }
        fn pane_open(&self, _: &Worker) -> Option<bool> {
            None
        }
    }

    #[test]
    fn rb_04_the_lock_file_tells_a_reused_pid_from_its_holder() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(lock_owner(dir.path(), "w1"), Lock::Free);
        let held = lock(dir.path(), "w1").unwrap().unwrap();
        let Lock::Held(me) = lock_owner(dir.path(), "w1") else {
            panic!("this process holds it")
        };
        let owner = owner_file(dir.path(), "w1");
        let write = |text: String| std::fs::write(&owner, text).unwrap();
        write(format!("{{\"pid\":{},\"started\":1}}", me.pid));
        assert_eq!(lock_owner(dir.path(), "w1"), Lock::Ended(me.pid));
        write(format!("{{\"pid\":{}}}", me.pid));
        assert!(matches!(lock_owner(dir.path(), "w1"), Lock::Unclear(_)));
        write(format!(
            "{{\"pid\":{},\"started\":1,\"host\":\"other-mac\"}}",
            me.pid
        ));
        let Lock::Foreign(why) = lock_owner(dir.path(), "w1") else {
            panic!("a PID of another host says nothing here")
        };
        assert!(why.contains("other-mac"), "{why}");
        for torn in ["", "{", "[]", "{\"pid\":-1}", "{\"pid\":99999999999}"] {
            write(torn.into());
            assert!(
                matches!(lock_owner(dir.path(), "w1"), Lock::Unclear(_)),
                "{torn:?}"
            );
        }
        drop(held);
    }

    #[test]
    fn rb_04_a_solo_run_moves_beside_a_planned_run() {
        let (dir, mut store, _) = world();
        let solo = new_run(&mut store, dir.path(), "solo-a", "w5");
        record_stop(store.conn(), &solo).unwrap();
        assert!(matches!(
            command_in(&mut store, &solo, "w1", &Facts::new()),
            Claimed::Changed(_)
        ));
    }

    fn claim_events(store: &Store, run_id: &str) -> Vec<String> {
        let mut stmt = store
            .conn()
            .prepare(
                "SELECT text FROM events WHERE run_id = ?1
                 AND text LIKE 'An orchestrator % claims%' ORDER BY rowid",
            )
            .unwrap();
        stmt.query_map([run_id], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<String>>>()
            .unwrap()
    }

    #[test]
    fn trf_38_launch_after_fleet_stop_clears_the_stop() {
        let (dir, mut store, run_id) = world();
        assert!(record_stop(store.conn(), &run_id).unwrap());
        let at = guard(store.conn(), &run_id).unwrap().stopped_at.unwrap();
        let run = runs::get(store.conn(), &run_id).unwrap();
        assert_eq!(
            chosen(&store, dir.path(), "w1", &[], None),
            ["r1"],
            "the workspace's 1 active run"
        );

        let here = Fake::dead();
        here.holder.set(Some(Holder {
            pid: 31,
            started: Some(3),
        }));
        let out = claim_in(&mut store, &run_id, "w1", &here).unwrap();
        let Claimed::Changed(text) = out else {
            panic!("{out:?}")
        };
        assert!(
            text.contains(&format!("orchestrator stop {at} -> cleared")),
            "{text}"
        );
        assert!(!text.contains("workspace"), "{text}");
        assert_eq!(guard(store.conn(), &run_id).unwrap().stopped_at, None);
        assert_eq!(claim_events(&store, &run_id), vec![text]);
        let after = runs::get(store.conn(), &run_id).unwrap();
        assert_eq!(after.orchestrator_worker_id, run.orchestrator_worker_id);
        let w = workers::get(
            store.conn(),
            after.orchestrator_worker_id.as_deref().unwrap(),
        )
        .unwrap();
        assert_eq!(w.pane_id.as_deref(), Some("p9"));

        assert_eq!(
            claim_in(&mut store, &run_id, "w1", &here).unwrap(),
            Claimed::Unchanged
        );
        assert_eq!(claim_events(&store, &run_id).len(), 1);
        let now = crate::clock::now_stamp();
        assert!(matches!(
            pass(&mut store, &run_id, &now, &Fake::dead()),
            Outcome::Respawned(_)
        ));
    }

    #[test]
    fn trf_38_launch_in_a_new_workspace_moves_the_run() {
        let (dir, mut store, run_id) = world();
        let probe = Fake::dead();
        probe.open.set(Some(false));
        let now = crate::clock::now_stamp();
        assert!(matches!(
            pass(&mut store, &run_id, &now, &probe),
            Outcome::NotRespawned(_)
        ));
        let old = runs::get(store.conn(), &run_id)
            .unwrap()
            .orchestrator_worker_id;
        assert_eq!(
            chosen(&store, dir.path(), "w2", &[], None),
            ["r1"],
            "the project's 1 active run"
        );

        let out = claim_in(&mut store, &run_id, "w2", &Fake::dead()).unwrap();
        let Claimed::Changed(text) = out else {
            panic!("{out:?}")
        };
        assert!(text.contains("workspace w1 -> w2"), "{text}");
        assert_eq!(claim_events(&store, &run_id), vec![text]);
        let run = runs::get(store.conn(), &run_id).unwrap();
        assert_eq!(run.workspace_id.as_deref(), Some("w2"));
        let w = workers::get(store.conn(), run.orchestrator_worker_id.as_deref().unwrap()).unwrap();
        assert_ne!(run.orchestrator_worker_id, old);
        assert_eq!(w.previous_worker_id, old);
        assert_eq!(
            (
                w.status.as_str(),
                w.workspace_id.as_deref(),
                w.pane_id.as_deref()
            ),
            ("working", Some("w2"), Some("p9"))
        );
        let live = Fake::dead();
        live.holder.set(Some(Holder {
            pid: 31,
            started: Some(3),
        }));
        assert_eq!(
            pass(&mut store, &run_id, &now, &live),
            Outcome::Registered(31)
        );

        assert_eq!(
            claim_in(&mut store, &run_id, "w3", &live).unwrap(),
            Claimed::Skipped {
                text: "Run r1 stays in workspace w2: its orchestrator runs there (PID 31).".into(),
                workspace: "w2".into(),
                pid: 31,
            }
        );
        let run = runs::get(store.conn(), &run_id).unwrap();
        assert_eq!(run.workspace_id.as_deref(), Some("w2"));
    }

    #[test]
    fn trf_38_launch_refuses_a_workspace_with_another_active_run() {
        let (dir, mut store, run_id) = world();
        assert!(record_stop(store.conn(), &run_id).unwrap());
        store
            .immediate(|tx| {
                runs::create(
                    tx,
                    dir.path(),
                    &NewRun {
                        slug: "r2".into(),
                        workspace_id: Some("w2".into()),
                        ..Default::default()
                    },
                )?;
                runs::create(tx, dir.path(), &runs::solo_new_run("w3"))
            })
            .unwrap();
        let err = claim_in(&mut store, &run_id, "w2", &Fake::dead())
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            "run r1 cannot move to workspace w2: run r2 is active there"
        );
        let run = runs::get(store.conn(), &run_id).unwrap();
        assert_eq!(run.workspace_id.as_deref(), Some("w1"));
        assert!(guard(store.conn(), &run_id).unwrap().stopped_at.is_some());
        assert!(claim_events(&store, &run_id).is_empty());

        assert_eq!(chosen(&store, dir.path(), "w4", &[], None), ["r2", "r1"]);
        assert_eq!(chosen(&store, dir.path(), "w4", &[], Some("r1")), ["r1"]);
        assert!(matches!(
            claim_in(&mut store, &run_id, "w3", &Fake::dead()).unwrap(),
            Claimed::Changed(_)
        ));
    }

    #[test]
    fn trf_40_the_workspace_lock_admits_1_orchestrator() {
        let dir = tempfile::tempdir().unwrap();
        let held = lock(dir.path(), "w1")
            .unwrap()
            .expect("the first launcher locks");
        let Lock::Held(me) = lock_owner(dir.path(), "w1") else {
            panic!("this process holds it")
        };
        assert_eq!(me.pid, std::process::id());
        assert!(
            lock(dir.path(), "w1").unwrap().is_none(),
            "a 2nd orchestrator refuses"
        );
        assert!(
            lock(dir.path(), "w2").unwrap().is_some(),
            "another workspace has its own"
        );
        drop(held);
        assert_eq!(lock_owner(dir.path(), "w1"), Lock::Free);
        assert!(
            lock(dir.path(), "w1").unwrap().is_some(),
            "free after the holder ends"
        );
        assert_eq!(lock_name("ws/1:a"), "orchestrator-ws_1_a");
    }
}
