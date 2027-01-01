use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Result};
use horch_core::execution::legacy::Record;
use horch_core::execution::store::ExecutionStore;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::project_notes;
use horch_core::routing::decision::RoutingProvenance;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::evidence::{self, NewRunFile};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{
    Actor, EventKind, RunFileKind, RunStatus, SearchFollowVia, TaskStatus, WorkerKind,
};
use horch_core::taskledger::prestage::{self, Prestaged};
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::searches::{self, TeammateFollowUp};
use horch_core::taskledger::tasks::{self, Task};
use horch_core::taskledger::util::{self, About};
use horch_core::taskledger::workers::{self, NewWorker, Worker};
use horch_core::taskledger::{self, Store};
use horch_core::telemetry::invocations::InvokedBy;
use horch_core::workspace::paneshell::shell_word;
use rusqlite::Connection;

use super::spawn::SpawnArgs;
use super::taskledger::{project_root, RunArg};

pub const CLAIM_TASK: &str = "Run horch ledger claim. Read the ticket file it prints and follow it exactly. If it prints that there is no task for you, send the line it prints, then end your turn.";

pub const CLAIM_TARGET_ENV: &str = "HORCH_CLAIM_TARGET";

const INVOKED_BY_ENV: &str = "HORCH_INVOKED_BY";

pub struct LedgerSpawn {
    store: std::cell::RefCell<Store>,
    prestaged: std::cell::RefCell<Option<(Git, Prestaged)>>,
    ran_as: std::cell::OnceCell<String>,
    pub run: Run,
    pub worker_id: String,
}

pub fn prepare(
    ctx: &RuntimeContext,
    args: &SpawnArgs,
    controller: Option<&str>,
) -> Result<Option<LedgerSpawn>> {
    let mut store = taskledger::open(ctx)?;
    let role_run = controller_run(ctx, &store, args, controller)?;
    let run = match &role_run {
        Some(run) => run.clone(),
        None if !args.task.trim().is_empty() => return Ok(None),
        None => {
            let Some(explicit) = ledger_run_wanted(ctx, &store, args)? else {
                return Ok(None);
            };
            super::taskledger::resolve_run(ctx, &store, &RunArg { run: explicit })?
        }
    };
    ensure_active(&run)?;
    super::taskledger_claim::keep_owned(ctx, &mut store, &run);
    let persona = spawn_persona(ctx, args)?;
    ensure_replaceable(&store, args, &run)?;
    let id = insert_row(ctx, &mut store, args, &run, persona, controller)?;
    if role_run.is_some() {
        mark_no_claim(&mut store, &run, &id, controller.unwrap_or_default())?;
    }
    Ok(Some(LedgerSpawn {
        store: std::cell::RefCell::new(store),
        prestaged: std::cell::RefCell::new(None),
        ran_as: std::cell::OnceCell::new(),
        run,
        worker_id: id,
    }))
}

fn ledger_run_wanted(
    ctx: &RuntimeContext,
    store: &Store,
    args: &SpawnArgs,
) -> Result<Option<Option<String>>> {
    let workspace = super::sessionscmd::caller_workspace(ctx);
    run_to_join(
        store,
        &project_root(ctx)?,
        explicit_run(ctx, args),
        workspace.as_deref(),
        args,
    )
}

fn run_to_join(
    store: &Store,
    root: &Path,
    explicit: Option<String>,
    workspace: Option<&str>,
    args: &SpawnArgs,
) -> Result<Option<Option<String>>> {
    if explicit.is_some() {
        return Ok(Some(explicit));
    }
    if let Some(prev) = &args.replaces {
        if let Some(run) = workers::find(store.conn(), prev)?.and_then(|w| w.run_id) {
            return Ok(Some(Some(run)));
        }
    }
    let active = active_runs(store, root)?;
    let own = runs::planned_first(
        active
            .iter()
            .filter(|r| workspace.is_some() && r.workspace_id.as_deref() == workspace)
            .collect(),
    );
    match own.as_slice() {
        [one] => Ok(Some(Some(one.run_id.clone()))),
        [] => {
            ensure!(
                args.replaces.is_none(),
                "--replaces needs an active task-ledger run in {}",
                root.display()
            );
            note_other_workspaces(&active, workspace);
            Ok(None)
        }
        many => bail!(
            "{} active runs in workspace {}: {}. Name one with --run <slug>",
            many.len(),
            workspace.unwrap_or_default(),
            many.iter()
                .map(|r| r.slug.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn note_other_workspaces(active: &[Run], workspace: Option<&str>) {
    if active.is_empty() {
        return;
    }
    let runs: Vec<String> = active
        .iter()
        .map(|r| {
            format!(
                "{} (workspace {})",
                r.slug,
                r.workspace_id.as_deref().unwrap_or("(none)")
            )
        })
        .collect();
    eprintln!(
        "horch spawn: NOTE: this spawn joins no task-ledger run. Run {} is not of this workspace {}. Give --run <slug> to join it.",
        runs.join(", "),
        workspace.unwrap_or("(none)")
    );
}

fn controller_run(
    ctx: &RuntimeContext,
    store: &Store,
    args: &SpawnArgs,
    controller: Option<&str>,
) -> Result<Option<Run>> {
    let Some(wid) = controller else {
        return Ok(None);
    };
    if explicit_run(ctx, args).is_some() || args.task.trim().is_empty() {
        return Ok(None);
    }
    let Some(run_id) = workers::find(store.conn(), wid)?.and_then(|w| w.run_id) else {
        return Ok(None);
    };
    let run = runs::get(store.conn(), &run_id)?;
    Ok((run.status == RunStatus::Active.as_str()).then_some(run))
}

fn mark_no_claim(store: &mut Store, run: &Run, worker_id: &str, controller: &str) -> Result<()> {
    store.immediate(|tx| {
        util::event(
            tx,
            &About {
                run: Some(&run.run_id),
                task: None,
                worker: Some(worker_id),
            },
            Actor::Horch,
            EventKind::Verdict,
            &format!(
                "{} a role of controller worker {controller}; it works from its brief and claims no task.",
                workers::NO_CLAIM
            ),
        )
    })
}

fn explicit_run(ctx: &RuntimeContext, args: &SpawnArgs) -> Option<String> {
    let run = args.run.clone();
    RunArg { run }.named(ctx)
}

fn active_runs(store: &Store, root: &Path) -> Result<Vec<Run>> {
    let all = runs::of_project(store.conn(), root)?;
    Ok(all
        .into_iter()
        .filter(|r| r.status == RunStatus::Active.as_str())
        .collect())
}

fn insert_row(
    ctx: &RuntimeContext,
    store: &mut Store,
    args: &SpawnArgs,
    run: &Run,
    persona: String,
    controller: Option<&str>,
) -> Result<String> {
    let controller_worker_id = controller_in_run(store, run, controller)?;
    store.immediate(|tx| {
        workers::insert(
            tx,
            &NewWorker {
                run_id: run.run_id.clone(),
                kind: Some(WorkerKind::Worker),
                persona,
                workspace_id: ctx.herdr.workspace.as_ref().map(|w| w.as_str().to_string()),
                previous_worker_id: args.replaces.clone(),
                resumed_from_session: args.resume.clone(),
                target_task_id: ctx.settings.claim_target.clone(),
                backend: ctx.herdr.backend,
                controller_worker_id,
                ..Default::default()
            },
        )
    })
}

pub(super) fn follow_teammate_offer(store: &mut Store, follow: &TeammateFollowUp<'_>) {
    if let Err(e) = searches::attribute_teammate_follow_up(store, follow) {
        eprintln!(
            "warning: the task ledger does not show that a search offered {}: {e:#}",
            follow.persona
        );
    }
}

fn controller_in_run(store: &Store, run: &Run, controller: Option<&str>) -> Result<Option<String>> {
    let Some(id) = controller else {
        return Ok(None);
    };
    let row = workers::find(store.conn(), id)?;
    Ok(row
        .filter(|w| w.run_id.as_ref() == Some(&run.run_id))
        .map(|w| w.worker_id))
}

pub(super) fn known_task(ctx: &RuntimeContext, args: &SpawnArgs) -> Option<String> {
    let target = ctx.settings.claim_target.clone();
    task_of(ctx, args.replaces.as_deref(), target)
}

fn task_of(ctx: &RuntimeContext, replaces: Option<&str>, target: Option<String>) -> Option<String> {
    if replaces.is_none() && target.is_none() {
        return None;
    }
    let store = taskledger::open_existing_read_only(ctx).ok()??;
    let task = target.or_else(|| {
        let prev = workers::find(store.conn(), replaces?).ok()??;
        prev.task_id.or(prev.target_task_id)
    })?;
    tasks::get(store.conn(), &task).ok().map(|t| t.short())
}

fn ensure_active(run: &Run) -> Result<()> {
    ensure!(
        run.status == RunStatus::Active.as_str(),
        "run {} is {}; a closed run takes no new worker",
        run.slug,
        run.status
    );
    Ok(())
}

fn spawn_persona(ctx: &RuntimeContext, args: &SpawnArgs) -> Result<String> {
    match (&args.teammate, &args.resume) {
        (Some(t), _) => Ok(t.clone()),
        (None, Some(key)) => Ok(ExecutionStore::open_in(ctx)?.get(key)?.tier),
        (None, None) => bail!("give a teammate or --resume <id>"),
    }
}

fn ensure_replaceable(store: &Store, args: &SpawnArgs, run: &Run) -> Result<()> {
    let Some(prev) = &args.replaces else {
        return Ok(());
    };
    let p = workers::get(store.conn(), prev)?;
    ensure!(
        !p.status()?.is_live(),
        "worker {} is still {}. Run horch ledger stop {} \"<reason>\" --run {}, then spawn again",
        p.label(),
        p.status,
        p.worker_id,
        shell_word(&run.slug)
    );
    Ok(())
}

impl LedgerSpawn {
    pub fn reserve_for_resume(&self) -> Result<()> {
        self.store
            .borrow_mut()
            .immediate(|tx| tasks::reserve_for_resume(tx, &self.worker_id))
    }

    pub fn reserve_choice(&self) -> Result<Option<Task>> {
        self.store
            .borrow_mut()
            .immediate(|tx| tasks::reserve_for_choice(tx, &self.worker_id))
    }

    pub fn spawned(&self, role: &str, harness: &str, model: &str, effort: Option<&str>) {
        let r = self
            .store
            .borrow_mut()
            .immediate(|tx| workers::set_launch(tx, &self.worker_id, role, harness, model, effort));
        if let Err(e) = r {
            eprintln!("horch spawn: the task ledger did not record the launch of {role}: {e:#}");
        }
        if let Err(e) = self.follow_search_offers() {
            eprintln!("horch spawn: the task ledger did not read the spawned worker: {e:#}");
        }
        eprintln!(
            "horch spawn: task ledger worker {} (run {}).",
            self.worker_id, self.run.slug
        );
    }

    fn follow_search_offers(&self) -> Result<()> {
        let mut store = self.store.borrow_mut();
        let worker = workers::get(store.conn(), &self.worker_id)?;
        let personas: BTreeSet<&String> = [&worker.requested_persona, &worker.persona]
            .into_iter()
            .flatten()
            .chain(self.ran_as.get())
            .collect();
        for persona in personas {
            let follow = TeammateFollowUp {
                run_id: Some(&self.run.run_id),
                workspace: worker.workspace_id.as_deref(),
                persona,
                via: SearchFollowVia::WorkerSpawned,
                at: &horch_core::clock::now_stamp(),
            };
            follow_teammate_offer(&mut store, &follow);
        }
        Ok(())
    }

    pub fn record_substitution(&self, routing: Option<&RoutingProvenance>) {
        if let Some(routing) = routing {
            self.ran_as.get_or_init(|| routing.resolved.to_string());
        }
        let r = self.store.borrow_mut().immediate(|tx| {
            let worker = workers::get(tx, &self.worker_id)?;
            let fallback = fallback_task(tx, &worker)?;
            match Substitution::of(fallback.as_ref(), routing) {
                Some(substitution) => substitution.record(tx, &self.worker_id),
                None => Ok(()),
            }
        });
        if let Err(e) = r {
            eprintln!("horch spawn: the task ledger did not record the substitution: {e:#}");
        }
    }

    pub fn save_brief(&self, ctx: &RuntimeContext, mailbox: &Mailbox, record: &Record) {
        if let Err(e) = self.archive_brief(ctx, mailbox, record) {
            eprintln!(
                "horch spawn: the task ledger did not save the brief of {}: {e:#}",
                record.role
            );
        }
    }

    fn archive_brief(
        &self,
        ctx: &RuntimeContext,
        mailbox: &Mailbox,
        record: &Record,
    ) -> Result<()> {
        let brief = mailbox.recorded_brief(record)?;
        let facts = project_notes::read(&ctx.paths.state_root, Path::new(&brief.project_dir))?;
        let content = serde_json::json!({ "brief": brief, "project_facts": facts });
        let mut store = self.store.borrow_mut();
        let task_id = workers::get(store.conn(), &self.worker_id)?.target_task_id;
        let relative = Path::new(task_id.as_deref().unwrap_or(&self.run.run_id))
            .join("workers")
            .join(&self.worker_id)
            .join("spawn-brief.json");
        let saved = evidence::write_evidence(
            &evidence::evidence_root(&ctx.paths.ledger_db),
            &relative,
            &serde_json::to_vec_pretty(&content)?,
        )?;
        store.immediate(|tx| {
            tx.execute(
                "UPDATE workers SET brief_path = ?2 WHERE worker_id = ?1",
                [self.worker_id.as_str(), &saved.path.to_string_lossy()],
            )?;
            evidence::record_run_file(
                tx,
                &NewRunFile {
                    run_id: &self.run.run_id,
                    task_id: task_id.as_deref(),
                    worker_id: Some(&self.worker_id),
                    kind: RunFileKind::SpawnBrief,
                    original_path: &mailbox.dir().join(format!("{}.brief.json", record.role)),
                    evidence_path: Some(&saved.path),
                    sha256: &saved.sha256,
                },
            )?;
            Ok(())
        })
    }

    pub fn name_failed_session(&self, session: &Record) {
        let r = self.store.borrow_mut().immediate(|tx| {
            workers::set_record(tx, &self.worker_id, &session.record_id)?;
            workers::set_launch(
                tx,
                &self.worker_id,
                &session.role,
                &session.agent,
                &session.model,
                session.effort.as_deref(),
            )
        });
        if let Err(e) = r {
            eprintln!(
                "horch spawn: the task ledger did not record session {} of the failed start: {e:#}",
                session.record_id
            );
        }
    }

    pub fn launch_failed(&self, reason: &str) {
        let r = self
            .store
            .borrow_mut()
            .immediate(|tx| workers::launch_failed(tx, &self.worker_id, reason));
        if let Err(e) = r {
            eprintln!("horch spawn: the task ledger did not record the failed start: {e:#}");
        }
        if let Some((git, staged)) = self.prestaged.borrow_mut().take() {
            let released = prestage::release(&mut self.store.borrow_mut(), &git, &staged);
            if let Err(e) = released {
                eprintln!(
                    "horch spawn: worktree {} stays for its task: {e:#}",
                    staged.path.display()
                );
            }
        }
    }

    pub fn prestage_worktree(&self, ctx: &RuntimeContext) -> Result<Option<PathBuf>> {
        let git = Git::new(&ctx.bins.harness.git);
        let staged = prestage::prestage(
            &mut self.store.borrow_mut(),
            &git,
            &self.worker_id,
            &|task| super::taskledger::slug(&task.title),
        )?;
        let path = staged.as_ref().map(|s| s.path.clone());
        *self.prestaged.borrow_mut() = staged.map(|s| (git, s));
        Ok(path)
    }
}

struct Substitution {
    requested_persona: String,
    substituted_from: String,
    reason: String,
}

impl Substitution {
    fn of(fallback: Option<&Task>, routing: Option<&RoutingProvenance>) -> Option<Substitution> {
        let primary = fallback.and_then(|t| t.primary_persona.clone());
        let rerouted = routing.filter(|r| r.resolved != r.requested);
        let spawned = rerouted.map(|r| r.requested.to_string());
        let reasons = [
            fallback.and_then(|t| t.fallback_reason.clone()),
            rerouted.map(|r| {
                let why = r.reason.as_deref().unwrap_or("no reason recorded");
                format!("runs on {}: {why}", r.resolved)
            }),
        ];
        Some(Substitution {
            requested_persona: primary.clone().or(spawned.clone())?,
            substituted_from: spawned.or(primary)?,
            reason: reasons.into_iter().flatten().collect::<Vec<_>>().join("; "),
        })
    }

    fn record(&self, conn: &Connection, worker_id: &str) -> Result<()> {
        conn.execute(
            "UPDATE workers SET requested_persona = ?2, substituted_from = ?3,
                substitution_reason = ?4
             WHERE worker_id = ?1",
            [
                worker_id,
                &self.requested_persona,
                &self.substituted_from,
                &self.reason,
            ],
        )?;
        Ok(())
    }
}

fn fallback_task(conn: &Connection, worker: &Worker) -> Result<Option<Task>> {
    let task_id = match (&worker.target_task_id, &worker.previous_worker_id) {
        (Some(target), _) => Some(target.clone()),
        (None, Some(previous)) => workers::get(conn, previous)?.task_id,
        (None, None) => None,
    };
    let task = task_id.map(|id| tasks::get(conn, &id)).transpose()?;
    Ok(task.filter(|t| {
        t.status == TaskStatus::Queued.as_str()
            && t.is_on_fallback()
            && t.claimable_by == worker.persona
            && t.primary_persona != worker.persona
    }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewSpawn {
    Spawned {
        role: String,
        substituted: Option<String>,
    },
    Refused(String),
    Failed(String),
}

pub trait SpawnReviewer {
    fn spawn(&self, persona: &str, run: &Run, task_id: &str) -> ReviewSpawn;
}

pub struct CliSpawn;

impl SpawnReviewer for CliSpawn {
    fn spawn(&self, persona: &str, run: &Run, task_id: &str) -> ReviewSpawn {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => return ReviewSpawn::Failed(format!("finding the horch binary: {e}")),
        };
        match spawn_command(&exe, persona, run, task_id).output() {
            Ok(o) => spawn_outcome(
                o.status.code(),
                &String::from_utf8_lossy(&o.stdout),
                &String::from_utf8_lossy(&o.stderr),
            ),
            Err(e) => ReviewSpawn::Failed(format!("starting horch spawn: {e}")),
        }
    }
}

fn spawn_command(exe: &Path, persona: &str, run: &Run, task_id: &str) -> std::process::Command {
    let mut command = std::process::Command::new(exe);
    command
        .args(["spawn", persona, "--run", &run.slug])
        .env(CLAIM_TARGET_ENV, task_id)
        .env(INVOKED_BY_ENV, InvokedBy::HORCH)
        .stdin(std::process::Stdio::null());
    command
}

pub fn spawn_outcome(code: Option<i32>, stdout: &str, stderr: &str) -> ReviewSpawn {
    let line_of = |prefix: &str| {
        stdout
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with(prefix))
            .map(str::to_string)
    };
    if code == Some(crate::exit::REFUSED as i32) {
        return ReviewSpawn::Refused(line_of("REFUSED:").unwrap_or_else(|| "REFUSED.".into()));
    }
    if code != Some(0) {
        let why = stderr
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("horch spawn failed with no message");
        return ReviewSpawn::Failed(why.to_string());
    }
    let role = stderr
        .lines()
        .find_map(|l| l.trim().strip_prefix("spawned "))
        .and_then(|r| r.split(" (pane").next())
        .unwrap_or("a worker")
        .to_string();
    ReviewSpawn::Spawned {
        role,
        substituted: line_of("SUBSTITUTED:"),
    }
}

pub fn spawn_reviewers(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    of: &str,
    reviews: &[String],
    spawner: &dyn SpawnReviewer,
) -> Result<String> {
    let mut spawned = 0;
    let mut items = Vec::new();
    let mut shorts = Vec::new();
    for id in reviews {
        let t = horch_core::taskledger::tasks::get(store.conn(), id)?;
        let persona = t
            .claimable_by
            .clone()
            .or_else(|| t.primary_persona.clone())
            .unwrap_or_default();
        let short = t.short();
        let item = match spawner.spawn(&persona, run, id) {
            ReviewSpawn::Spawned { role, substituted } => {
                spawned += 1;
                let fallback = format!(
                    "{role} claims {short} first. If {short} is not startable at the claim, {role} claims the next task of {persona}."
                );
                match substituted {
                    Some(s) => {
                        format!("{role} ({persona}) is spawned for {short}. {s} {fallback}")
                    }
                    None => format!("{role} ({persona}) is spawned for {short}. {fallback}"),
                }
            }
            ReviewSpawn::Refused(line) => format!("{short} stays queued. {line}"),
            ReviewSpawn::Failed(why) => {
                format!("{short} stays queued. The spawn of {persona} failed: {why}")
            }
        };
        items.push(item);
        shorts.push(short);
    }
    let text = format!(
        "NOTE: horch spawned {spawned} of {} reviewers for the {of}. {}",
        reviews.len(),
        items.join(" ")
    );
    let wake = horch_core::taskledger::outbox::Wake::new(
        horch_core::taskledger::model::OutboxEvent::Startable,
        format!("reviewers:{}", shorts.join(",")),
        format!("[horch] {text}"),
    );
    super::taskledger_wake::wake_as(ctx, store, run, |_| Ok(Some(wake)));
    Ok(text)
}

#[cfg(test)]
mod trf_24_tests {
    use std::cell::RefCell;

    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::model::{Actor, TaskKind};
    use horch_core::taskledger::runs::NewRun;
    use horch_core::taskledger::tasks::{self, NewTask};

    use super::*;

    struct Fake {
        outcomes: RefCell<Vec<ReviewSpawn>>,
        personas: RefCell<Vec<String>>,
        targets: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(outcomes: Vec<ReviewSpawn>) -> Self {
            Fake {
                outcomes: RefCell::new(outcomes),
                personas: RefCell::new(Vec::new()),
                targets: RefCell::new(Vec::new()),
            }
        }
    }

    impl SpawnReviewer for Fake {
        fn spawn(&self, persona: &str, _run: &Run, task_id: &str) -> ReviewSpawn {
            self.personas.borrow_mut().push(persona.to_string());
            self.targets.borrow_mut().push(task_id.to_string());
            self.outcomes.borrow_mut().remove(0)
        }
    }

    fn spawned(role: &str, substituted: Option<&str>) -> ReviewSpawn {
        ReviewSpawn::Spawned {
            role: role.into(),
            substituted: substituted.map(str::to_string),
        }
    }

    fn world(personas: &[&str]) -> (tempfile::TempDir, RuntimeContext, Store, Run, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with(
                    "HORCH_STATE_DIR",
                    dir.path().join("state").to_str().unwrap(),
                )
                .with("HORCH_LEDGER_DB", db.to_str().unwrap()),
        )
        .unwrap();
        let mut store = Store::open(&db).unwrap();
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
        let work = store
            .immediate(|tx| {
                tasks::add(
                    tx,
                    &run,
                    &NewTask::work("alpha", "tickets/alpha.md", "opus"),
                    Actor::Orchestrator,
                )
            })
            .unwrap();
        let mut reviews = Vec::new();
        for (i, p) in personas.iter().enumerate() {
            let mut t = NewTask::work(&format!("Review T-1: r{i}"), "tickets/r.md", p);
            t.kind = TaskKind::Review;
            t.parent_task_id = Some(work.task_id.clone());
            let r = store
                .immediate(|tx| tasks::add(tx, &run, &t, Actor::Orchestrator))
                .unwrap();
            reviews.push(r.task_id);
        }
        (dir, ctx, store, run, reviews)
    }

    fn outbox(store: &Store, run: &Run) -> Vec<(String, String)> {
        let mut stmt = store
            .conn()
            .prepare("SELECT event, text FROM outbox WHERE run_id = ?1 ORDER BY rowid")
            .unwrap();
        stmt.query_map([&run.run_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn short(store: &Store, id: &str) -> String {
        tasks::get(store.conn(), id).unwrap().short()
    }

    #[test]
    fn trf_24_horch_spawns_1_reviewer_per_review_task_and_the_orchestrator_gets_1_note() {
        let (_dir, ctx, store, run, reviews) =
            world(&["codex-reviewer", "codex-reviewer", "opus-reviewer"]);
        let fake = Fake::new(vec![
            spawned("codex-reviewer-1", None),
            spawned(
                "codex-reviewer-2",
                Some("SUBSTITUTED: codex-reviewer runs on opus. Reason: codex 7d 100%."),
            ),
            spawned("opus-reviewer-1", None),
        ]);
        let note =
            spawn_reviewers(&ctx, &store, &run, "code-sweep of T-1", &reviews, &fake).unwrap();
        assert_eq!(
            *fake.personas.borrow(),
            ["codex-reviewer", "codex-reviewer", "opus-reviewer"]
        );
        assert_eq!(
            *fake.targets.borrow(),
            reviews,
            "each spawn names its review"
        );
        let rows = outbox(&store, &run);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].0, "startable");
        assert_eq!(rows[0].1, format!("[horch] {note}"));
        assert!(
            note.starts_with("NOTE: horch spawned 3 of 3 reviewers for the code-sweep of T-1."),
            "{note}"
        );
        for (role, id) in [
            ("codex-reviewer-1", &reviews[0]),
            ("codex-reviewer-2", &reviews[1]),
            ("opus-reviewer-1", &reviews[2]),
        ] {
            let item = format!("{role} (");
            assert!(note.contains(&item), "{note}");
            let s = short(&store, id);
            assert!(note.contains(&format!("spawned for {s}.")), "{note}");
            assert!(
                note.contains(&format!(
                    "{role} claims {s} first. If {s} is not startable at the claim"
                )),
                "the NOTE says what the worker claims: {note}"
            );
        }
        assert!(
            note.contains("SUBSTITUTED: codex-reviewer runs on opus."),
            "a substitution proceeds and is noted: {note}"
        );
    }

    #[test]
    fn trf_24_a_refused_spawn_leaves_its_task_queued_and_writes_a_note_row() {
        let (_dir, ctx, store, run, reviews) = world(&["codex-reviewer", "opus-reviewer"]);
        let refused = "REFUSED: codex-reviewer cannot start. codex exhausted (7d 100%). Options: wait, --force, or choose a teammate yourself.";
        let fake = Fake::new(vec![
            ReviewSpawn::Refused(refused.into()),
            spawned("opus-reviewer-1", None),
        ]);
        let note =
            spawn_reviewers(&ctx, &store, &run, "code-sweep of T-1", &reviews, &fake).unwrap();
        let t = tasks::get(store.conn(), &reviews[0]).unwrap();
        assert_eq!(t.status, "queued");
        assert!(t.current_worker_id.is_none());
        assert!(
            note.starts_with("NOTE: horch spawned 1 of 2 reviewers"),
            "{note}"
        );
        assert!(
            note.contains(&format!("{} stays queued. {refused}", t.short())),
            "{note}"
        );
        let rows = outbox(&store, &run);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].1.contains(refused), "{rows:?}");
    }

    #[test]
    fn trf_24_the_spawn_outcome_comes_from_the_exit_code_and_the_gate_lines() {
        let ok = spawn_outcome(
            Some(0),
            "SUBSTITUTED: opus runs on codex-sol. Reason: claude 7d 100%.\nw1:p4\n",
            "horch spawn: task ledger worker abc (run r1).\nspawned codex-sol-3 (pane w1:p4): codex gpt-5, new session\n",
        );
        assert_eq!(
            ok,
            spawned(
                "codex-sol-3",
                Some("SUBSTITUTED: opus runs on codex-sol. Reason: claude 7d 100%.")
            )
        );
        assert_eq!(
            spawn_outcome(
                Some(0),
                "w1:p4\n",
                "spawned opus-2 (pane w1:p4): claude opus, new session\n"
            ),
            spawned("opus-2", None)
        );
        assert_eq!(
            spawn_outcome(
                Some(3),
                "REFUSED: opus cannot start. x.\n",
                "horch: refused\n"
            ),
            ReviewSpawn::Refused("REFUSED: opus cannot start. x.".into())
        );
        assert_eq!(
            spawn_outcome(Some(1), "", "horch: horch spawn refused: enough workers\n"),
            ReviewSpawn::Failed("horch: horch spawn refused: enough workers".into())
        );
    }
}

#[cfg(test)]
mod trf_33_34_tests {
    use std::time::Duration;

    use horch_core::execution::TilingMode;
    use horch_core::taskledger::model::{Actor, StopRequester};
    use horch_core::taskledger::runs::NewRun;
    use horch_core::taskledger::stop::{self, Panes, Processes};
    use horch_core::taskledger::tasks::{self, NewTask};
    use horch_core::workspace::model::Direction;

    use super::*;

    pub(super) fn args(teammate: Option<&str>) -> SpawnArgs {
        SpawnArgs {
            teammate: teammate.map(str::to_string),
            task: String::new(),
            resume: None,
            phase: None,
            effort: None,
            model: None,
            role: None,
            from_pane: None,
            direction: Direction::Right,
            tiling: TilingMode::Disabled,
            exact: false,
            force: false,
            replaces: None,
            run: None,
        }
    }

    fn world(runs_of: &[(&str, Option<&str>)]) -> (tempfile::TempDir, Store, Vec<Run>) {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let made = runs_of
            .iter()
            .map(|(slug, ws)| {
                store
                    .immediate(|tx| {
                        runs::create(
                            tx,
                            dir.path(),
                            &NewRun {
                                slug: (*slug).into(),
                                workspace_id: ws.map(str::to_string),
                                ..Default::default()
                            },
                        )
                    })
                    .unwrap()
            })
            .collect();
        (dir, store, made)
    }

    #[test]
    fn trf_33_a_resume_spawn_that_joins_a_run_gets_the_claim_task() {
        let (dir, store, made) = world(&[("r1", Some("w1"))]);
        let mut resume = args(None);
        resume.resume = Some("s-1".into());
        let joined = run_to_join(&store, dir.path(), None, Some("w1"), &resume).unwrap();
        assert_eq!(joined, Some(Some(made[0].run_id.clone())));
        assert_eq!(
            super::super::spawn::worker_task(joined.is_some()),
            CLAIM_TASK
        );
        assert_eq!(super::super::spawn::worker_task(false), "");
    }

    #[test]
    fn trf_34_a_task_less_spawn_joins_only_its_own_workspaces_run() {
        let (dir, store, made) = world(&[("r1", Some("w1")), ("r2", Some("w2"))]);
        let root = dir.path();
        let bare = args(Some("opus"));
        let join = |ws: Option<&str>, explicit: Option<&str>| {
            run_to_join(&store, root, explicit.map(str::to_string), ws, &bare).unwrap()
        };
        assert_eq!(join(Some("w1"), None), Some(Some(made[0].run_id.clone())));
        assert_eq!(join(Some("w2"), None), Some(Some(made[1].run_id.clone())));
        assert_eq!(join(Some("w3"), None), None);
        assert_eq!(join(None, None), None);
        assert_eq!(join(Some("w1"), Some("r2")), Some(Some("r2".to_string())));

        let (dir, store, _) = world(&[("r9", Some("w9"))]);
        assert_eq!(
            run_to_join(&store, dir.path(), None, Some("w1"), &bare).unwrap(),
            None
        );
    }

    #[test]
    fn trf_34_a_plain_spawn_joins_the_planned_run_beside_a_solo_run() {
        let (dir, store, made) = world(&[("solo-w1", Some("w1")), ("plan", Some("w1"))]);
        let bare = args(Some("opus"));
        let join = |explicit: Option<&str>| {
            run_to_join(
                &store,
                dir.path(),
                explicit.map(str::to_string),
                Some("w1"),
                &bare,
            )
            .unwrap()
        };
        assert_eq!(join(None), Some(Some(made[1].run_id.clone())));
        assert_eq!(join(Some("solo-w1")), Some(Some("solo-w1".to_string())));

        let (dir, store, made) = world(&[("solo-w1", Some("w1"))]);
        assert_eq!(
            run_to_join(&store, dir.path(), None, Some("w1"), &bare).unwrap(),
            Some(Some(made[0].run_id.clone()))
        );
    }

    #[test]
    fn a_reviewer_spawn_says_that_horch_invoked_it() {
        let (_dir, _store, made) = world(&[("r1", Some("w1"))]);
        let command = spawn_command(Path::new("/horch"), "opus-reviewer", &made[0], "task-1");
        let argv: Vec<_> = command.get_args().collect();
        assert_eq!(argv, ["spawn", "opus-reviewer", "--run", "r1"]);
        let env: std::collections::BTreeMap<_, _> = command
            .get_envs()
            .map(|(k, v)| (k.to_str().unwrap(), v.and_then(|v| v.to_str())))
            .collect();
        assert_eq!(env["HORCH_INVOKED_BY"], Some("horch"));
        assert_eq!(env["HORCH_CLAIM_TARGET"], Some("task-1"));
    }

    #[test]
    fn the_task_is_the_claim_target_then_the_task_of_the_replaced_worker() {
        let (dir, mut store, made) = world(&[("r1", Some("w1"))]);
        let ids: Vec<String> = ["alpha", "beta"]
            .into_iter()
            .map(|title| {
                let task = NewTask::work(title, "tickets/a.md", "opus");
                store
                    .immediate(|tx| tasks::add(tx, &made[0], &task, Actor::Orchestrator))
                    .unwrap()
                    .task_id
            })
            .collect();
        let worker = |store: &mut Store, target: Option<String>| {
            let new = NewWorker {
                run_id: made[0].run_id.clone(),
                persona: "opus".into(),
                target_task_id: target,
                ..Default::default()
            };
            store.immediate(|tx| workers::insert(tx, &new)).unwrap()
        };
        let targeted = worker(&mut store, Some(ids[0].clone()));
        let bare = worker(&mut store, None);
        let db: String = store
            .conn()
            .query_row("SELECT file FROM pragma_database_list", [], |r| r.get(0))
            .unwrap();
        let env = horch_core::runtime::MapEnv::new(dir.path()).with("HORCH_LEDGER_DB", &db);
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let task = |replaces: Option<&str>, target: Option<&String>| {
            task_of(&ctx, replaces, target.cloned())
        };
        assert_eq!(task(None, Some(&ids[1])).as_deref(), Some("T-2"));
        assert_eq!(task(Some(&targeted), Some(&ids[1])).as_deref(), Some("T-2"));
        assert_eq!(task(Some(&targeted), None).as_deref(), Some("T-1"));
        assert_eq!(task(Some(&bare), None), None);
        assert_eq!(task(Some("nobody"), None), None);
        assert_eq!(task(None, None), None);
    }

    #[test]
    fn trf_34_two_planned_runs_still_refuse() {
        let (dir, store, _) = world(&[
            ("solo-w1", Some("w1")),
            ("p1", Some("w1")),
            ("p2", Some("w1")),
        ]);
        let err = run_to_join(&store, dir.path(), None, Some("w1"), &args(Some("opus")))
            .unwrap_err()
            .to_string();
        assert!(err.contains("2 active runs in workspace w1: "), "{err}");
        assert!(err.contains("p1") && err.contains("p2"), "{err}");
        assert!(!err.contains("solo-w1"), "{err}");
    }

    struct NoPanes;
    impl Panes for NoPanes {
        fn exists(&self, _: &str) -> bool {
            false
        }
        fn close(&self, _: &str) -> Result<()> {
            Ok(())
        }
    }
    struct NoProcs;
    impl Processes for NoProcs {
        fn is_same(&self, _: u32, _: u64) -> bool {
            false
        }
        fn exists(&self, _: u32) -> bool {
            false
        }
        fn stop_same(&self, _: u32, _: u64, _: horch_core::procid::Stop) -> bool {
            false
        }
    }

    #[test]
    fn trf_33_a_replaces_spawn_after_a_reap_and_requeue_is_not_refused() {
        let (dir, mut store, made) = world(&[("r1", Some("w1"))]);
        let run = made[0].clone();
        store
            .immediate(|tx| {
                tasks::add(
                    tx,
                    &run,
                    &NewTask::work("alpha", "tickets/a.md", "opus"),
                    Actor::Orchestrator,
                )
            })
            .unwrap();
        let new_row = |store: &mut Store, prev: Option<String>| {
            store
                .immediate(|tx| {
                    workers::insert(
                        tx,
                        &NewWorker {
                            run_id: run.run_id.clone(),
                            kind: Some(WorkerKind::Worker),
                            persona: "opus".into(),
                            workspace_id: Some("w1".into()),
                            previous_worker_id: prev.clone(),
                            ..Default::default()
                        },
                    )
                })
                .unwrap()
        };
        let first = new_row(&mut store, None);
        let claimed = store.immediate(|tx| tasks::claim(tx, &first)).unwrap();
        assert!(
            matches!(claimed, tasks::ClaimOutcome::Claimed(_)),
            "{claimed:?}"
        );
        stop::reap(
            &mut store,
            &first,
            StopRequester::Orchestrator,
            "pane gone",
            &NoPanes,
            &NoProcs,
            Duration::ZERO,
        )
        .unwrap();
        let t = &tasks::of_run(store.conn(), &run.run_id).unwrap()[0];
        assert_eq!(t.status, "queued", "the reap requeues the task");

        let mut replace = args(Some("opus"));
        replace.replaces = Some(first.clone());
        let joined = run_to_join(&store, dir.path(), None, Some("w1"), &replace).unwrap();
        assert_eq!(joined, Some(Some(run.run_id.clone())));
        ensure_replaceable(&store, &replace, &run).unwrap();
        let second = new_row(&mut store, Some(first));
        assert_eq!(
            tasks::spawn_refusal(store.conn(), &run.run_id, &second).unwrap(),
            None
        );
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use horch_core::taskledger::runs::NewRun;

    use super::*;

    #[test]
    fn a_marked_role_is_never_reported_as_a_worker_that_did_not_claim() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, role, plain) = s
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/r"),
                    &NewRun {
                        slug: "s".into(),
                        ..Default::default()
                    },
                )?;
                let new = |persona: &str| NewWorker {
                    run_id: run.run_id.clone(),
                    kind: Some(WorkerKind::Worker),
                    persona: persona.into(),
                    ..Default::default()
                };
                let role = workers::insert(tx, &new("intake-analyst"))?;
                let plain = workers::insert(tx, &new("opus"))?;
                Ok((run, role, plain))
            })
            .unwrap();
        mark_no_claim(&mut s, &run, &role, "w-controller").unwrap();
        assert!(workers::no_claim_flagged(s.conn(), &role).unwrap());
        assert!(!workers::no_claim_flagged(s.conn(), &plain).unwrap());
        s.conn()
            .execute(
                "UPDATE workers SET status = 'claiming', started_at = '2000-01-01T00:00:00Z',
                    last_checkin_at = ?1",
                [util::now()],
            )
            .unwrap();
        let swept = s
            .immediate(|tx| workers::sweep_preclaim(tx, &run, &|_| true))
            .unwrap();
        let noted: Vec<&str> = swept.iter().map(|p| p.worker.worker_id.as_str()).collect();
        assert_eq!(noted, [plain.as_str()], "{swept:?}");
        assert!(swept.iter().all(|p| p.ended.is_none()), "{swept:?}");
    }
}

#[cfg(test)]
mod spawn_provenance_tests {
    use horch_core::messaging::brief::Brief;
    use horch_core::routing::decision::RoutingMode;
    use horch_core::routing::quota::State;
    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::model::{SearchKind, SearchSource};
    use horch_core::taskledger::runs::NewRun;
    use horch_core::taskledger::searches::{Caller, NewHit, NewSearch};
    use horch_core::taskledger::tasks::NewTask;
    use horch_core::telemetry::invocations::{Invocation, InvocationMode};

    use super::trf_33_34_tests::args;
    use super::*;

    const BRIEF_TEXT: &str = "SENTINEL-BRIEF";

    struct World {
        dir: tempfile::TempDir,
        ctx: RuntimeContext,
        store: Store,
        run: Run,
    }

    impl World {
        fn new() -> World {
            let dir = tempfile::tempdir().unwrap();
            let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
            std::fs::create_dir(path("repo")).unwrap();
            let env = MapEnv::new(path("repo"))
                .with("HORCH_PROJECT_DIR", &path("repo"))
                .with("HORCH_STATE_DIR", &path("state"))
                .with("HORCH_LEDGER_DB", &path("ledger.sqlite3"));
            let ctx = RuntimeContext::from_env(&env).unwrap();
            let mut store = taskledger::open(&ctx).unwrap();
            let run = new_run(&mut store, &ctx, "r1");
            World {
                dir,
                ctx,
                store,
                run,
            }
        }

        fn task_on_fallback(&mut self) -> Task {
            let mut new = NewTask::work("alpha", "tickets/a.md", "opus");
            new.fallback = Some("codex-sol".into());
            let run = self.run.clone();
            self.store
                .immediate(|tx| {
                    let task = tasks::add(tx, &run, &new, Actor::Orchestrator)?;
                    tasks::fallback(tx, &task, "opus failed twice")
                })
                .unwrap()
        }

        fn task_on_the_same_teammate_with_another_model(&mut self) -> Task {
            let mut new = NewTask::work("alpha", "tickets/a.md", "opus");
            new.fallback = Some("opus".into());
            new.ticket_snapshot = Some(
                "# 01: A\n\n<!-- horch-ticket: 1 -->\n\
                 **Persona:** primary `opus`, fallback `opus`\n\
                 **Runs on:** fallback model `sonnet`\n"
                    .into(),
            );
            let run = self.run.clone();
            self.store
                .immediate(|tx| {
                    let task = tasks::add(tx, &run, &new, Actor::Orchestrator)?;
                    tasks::fallback(tx, &task, "opus is slow")
                })
                .unwrap()
        }

        fn worker(&mut self, persona: &str, target: Option<&Task>) -> String {
            let new = NewWorker {
                run_id: self.run.run_id.clone(),
                persona: persona.into(),
                target_task_id: target.map(|t| t.task_id.clone()),
                ..Default::default()
            };
            self.store
                .immediate(|tx| workers::insert(tx, &new))
                .unwrap()
        }

        fn spawn_of(&self, worker_id: &str) -> LedgerSpawn {
            LedgerSpawn {
                store: std::cell::RefCell::new(taskledger::open(&self.ctx).unwrap()),
                prestaged: std::cell::RefCell::new(None),
                ran_as: std::cell::OnceCell::new(),
                run: self.run.clone(),
                worker_id: worker_id.into(),
            }
        }

        fn row(&self, worker_id: &str) -> Worker {
            workers::get(self.store.conn(), worker_id).unwrap()
        }

        fn substitution(&self, worker_id: &str) -> [Option<String>; 3] {
            let w = self.row(worker_id);
            [
                w.requested_persona,
                w.substituted_from,
                w.substitution_reason,
            ]
        }

        fn mailbox(&self) -> Mailbox {
            Mailbox::in_context(&self.ctx, "w1")
        }

        fn write_brief(&self, role: &str, worker_id: &str, task: &str) -> Record {
            let brief: Brief = serde_json::from_value(serde_json::json!({
                "role": role, "teammate": "opus", "agent": "claude", "model": "opus",
                "record_id": "r1", "session_id": "", "resume": false, "task": task,
                "project_dir": self.dir.path().join("repo"), "worker_id": worker_id,
            }))
            .unwrap();
            Record {
                role: role.into(),
                brief: Some(self.mailbox().write_brief(&brief).unwrap()),
                ..Record::default()
            }
        }

        fn saved(&self, worker_id: &str) -> serde_json::Value {
            let path = self.row(worker_id).brief_path.expect("a brief path");
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
        }

        fn brief_files(&self) -> Vec<[Option<String>; 3]> {
            self.store
                .conn()
                .prepare(
                    "SELECT task_id, worker_id, evidence_path FROM run_files
                      WHERE kind = ?1 ORDER BY rowid",
                )
                .unwrap()
                .query_map([RunFileKind::SpawnBrief.as_str()], |r| {
                    Ok([r.get(0)?, r.get(1)?, r.get(2)?])
                })
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        }
    }

    fn new_run(store: &mut Store, ctx: &RuntimeContext, slug: &str) -> Run {
        let root = project_root(ctx).unwrap();
        let new = NewRun {
            slug: slug.into(),
            ..Default::default()
        };
        store.immediate(|tx| runs::create(tx, &root, &new)).unwrap()
    }

    fn routing(resolved: &str) -> RoutingProvenance {
        RoutingProvenance {
            requested: "codex-sol".parse().unwrap(),
            resolved: resolved.parse().unwrap(),
            fallback_index: None,
            pool: "codex".into(),
            pool_state: State::Exhausted,
            reason: Some("codex 7d 100%".into()),
            mode: RoutingMode::Auto,
        }
    }

    fn texts(values: [&str; 3]) -> [Option<String>; 3] {
        values.map(|v| Some(v.to_string()))
    }

    #[test]
    fn a_saved_brief_holds_the_brief_and_the_project_facts_under_the_worker_id() {
        let mut w = World::new();
        let repo = w.dir.path().join("repo");
        for fact in ["build first", "no npm"] {
            project_notes::record(&w.ctx.paths.state_root, &repo, fact).unwrap();
        }
        let task = w.task_on_fallback();
        let targeted = w.worker("codex-sol", Some(&task));
        let bare = w.worker("opus", None);
        for (role, id) in [("codex-sol-1", &targeted), ("opus-1", &bare)] {
            let record = w.write_brief(role, id, BRIEF_TEXT);
            w.spawn_of(id).save_brief(&w.ctx, &w.mailbox(), &record);
        }

        let saved = w.saved(&targeted);
        assert_eq!(saved["brief"]["role"], "codex-sol-1");
        assert_eq!(saved["brief"]["task"], BRIEF_TEXT);
        assert_eq!(
            saved["project_facts"],
            serde_json::json!(["build first", "no npm"])
        );
        let at = |folder: &str, id: &str| {
            let evidence = w.dir.path().join("evidence").join(folder);
            let file = evidence.join("workers").join(id).join("spawn-brief.json");
            Some(file.to_string_lossy().into_owned())
        };
        assert_eq!(
            w.brief_files(),
            [
                [
                    Some(task.task_id.clone()),
                    Some(targeted.clone()),
                    at(&task.task_id, &targeted)
                ],
                [None, Some(bare.clone()), at(&w.run.run_id, &bare)],
            ]
        );
    }

    #[test]
    fn a_reused_role_keeps_the_brief_of_the_worker_before_it() {
        let mut w = World::new();
        let ids = [w.worker("opus", None), w.worker("opus", None)];
        for (id, text) in ids.iter().zip(["first", "second"]) {
            let record = w.write_brief("opus-1", id, text);
            w.spawn_of(id).save_brief(&w.ctx, &w.mailbox(), &record);
        }
        assert_eq!(w.saved(&ids[0])["brief"]["task"], "first");
        assert_eq!(w.saved(&ids[1])["brief"]["task"], "second");
    }

    #[test]
    fn a_missing_brief_records_no_path_and_no_file() {
        let mut w = World::new();
        let id = w.worker("opus", None);
        let record = w.write_brief("opus-1", &id, BRIEF_TEXT);
        w.mailbox().unregister("opus-1");
        assert_no_brief_is_saved(&w, &id, &record);
    }

    #[test]
    fn a_brief_that_the_spawn_did_not_write_is_not_saved() {
        let mut w = World::new();
        let id = w.worker("opus", None);
        let record = w.write_brief("opus-1", &id, BRIEF_TEXT);
        w.write_brief("opus-1", &id, "a later text");
        assert_no_brief_is_saved(&w, &id, &record);
    }

    fn assert_no_brief_is_saved(w: &World, id: &str, record: &Record) {
        let spawn = w.spawn_of(id);
        assert!(spawn.archive_brief(&w.ctx, &w.mailbox(), record).is_err());
        assert_eq!(w.row(id).brief_path, None);
        assert!(w.brief_files().is_empty());
    }

    #[test]
    fn no_brief_text_enters_the_telemetry_folder() {
        let mut w = World::new();
        let id = w.worker("opus", None);
        let record = w.write_brief("opus-1", &id, BRIEF_TEXT);
        w.spawn_of(&id).save_brief(&w.ctx, &w.mailbox(), &record);
        let row = Invocation::new("opus".into(), InvocationMode::Fresh, InvokedBy::Horch);
        super::super::spawn::record_invocation(&w.ctx, row, std::time::Instant::now());

        let telemetry = files_under(&w.ctx.paths.state_root.join("telemetry"));
        assert!(!telemetry.is_empty(), "the invocation is on record");
        for file in telemetry {
            let text = std::fs::read_to_string(&file).unwrap();
            assert!(!text.contains(BRIEF_TEXT), "{}", file.display());
        }
    }

    fn files_under(dir: &Path) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
        entries
            .flat_map(|p| if p.is_dir() { files_under(&p) } else { vec![p] })
            .collect()
    }

    #[test]
    fn a_sub_worker_names_its_controller_only_in_the_run_of_that_controller() {
        let mut w = World::new();
        let controller = w.worker("skill-importer", None);
        new_run(&mut w.store, &w.ctx, "r2");
        let controller_of = |run: &str, controller: Option<&str>| {
            let mut new = args(Some("intake-analyst"));
            new.run = Some(run.into());
            let spawn = prepare(&w.ctx, &new, controller).unwrap().unwrap();
            w.row(&spawn.worker_id).controller_worker_id
        };
        assert_eq!(
            controller_of("r1", Some(&controller)),
            Some(controller.clone())
        );
        assert_eq!(controller_of("r1", None), None);
        assert_eq!(controller_of("r2", Some(&controller)), None);
    }

    #[test]
    fn a_routing_substitution_is_recorded_and_a_spawn_as_requested_is_not() {
        let mut w = World::new();
        let moved = w.worker("codex-sol", None);
        let kept = w.worker("codex-sol", None);
        w.spawn_of(&moved)
            .record_substitution(Some(&routing("opus")));
        w.spawn_of(&kept)
            .record_substitution(Some(&routing("codex-sol")));
        assert_eq!(
            w.substitution(&moved),
            texts(["codex-sol", "codex-sol", "runs on opus: codex 7d 100%"])
        );
        assert_eq!(w.substitution(&kept), [None, None, None]);
        assert_eq!(
            w.row(&moved).persona.as_deref(),
            Some("codex-sol"),
            "the claim still matches the persona of the queue"
        );
    }

    #[test]
    fn a_substituted_spawn_follows_the_requested_and_the_resolved_teammate() {
        let mut w = World::new();
        let worker = w.worker("codex-sol", None);
        let hits = ["opus", "codex-sol", "sonnet"].map(|name| NewHit {
            result_id: name.into(),
            score: 1.0,
            hit_class: None,
            in_start_together: false,
        });
        let search = NewSearch {
            caller: &Caller {
                run_key: Some(w.run.run_id.clone()),
                ..Caller::default()
            },
            kind: SearchKind::Teammate,
            source: SearchSource::TeammatesSearch,
            query: "q",
            hits: &hits,
            at: &horch_core::clock::now_stamp(),
        };
        searches::record_search(&mut w.store, &search).unwrap();
        let spawn = w.spawn_of(&worker);
        spawn.record_substitution(Some(&routing("opus")));
        spawn.spawned("codex-sol-1", "claude", "opus", None);
        let followed: Vec<_> = searches::list_searches(w.store.conn(), None).unwrap()[0]
            .hits
            .iter()
            .map(|h| (h.result_id.clone(), h.followed_via.clone()))
            .collect();
        let spawned = Some("worker_spawned".to_string());
        assert_eq!(
            followed,
            [
                ("opus".into(), spawned.clone()),
                ("codex-sol".into(), spawned),
                ("sonnet".into(), None)
            ]
        );
    }

    #[test]
    fn the_same_teammate_on_another_model_is_no_substitution() {
        let mut w = World::new();
        let task = w.task_on_the_same_teammate_with_another_model();
        let worker = w.worker("opus", Some(&task));
        w.spawn_of(&worker).record_substitution(None);
        assert_eq!(w.substitution(&worker), [None, None, None]);
    }

    #[test]
    fn a_fallback_worker_carries_the_primary_persona_and_the_fallback_reason() {
        let mut w = World::new();
        let task = w.task_on_fallback();
        let fallback = w.worker("codex-sol", Some(&task));
        let rerouted = w.worker("codex-sol", Some(&task));
        w.spawn_of(&fallback).record_substitution(None);
        w.spawn_of(&rerouted)
            .record_substitution(Some(&routing("opus")));
        assert_eq!(
            w.substitution(&fallback),
            texts(["opus", "opus", "opus failed twice"])
        );
        assert_eq!(
            w.substitution(&rerouted),
            texts([
                "opus",
                "codex-sol",
                "opus failed twice; runs on opus: codex 7d 100%"
            ])
        );
    }

    #[test]
    fn a_fallback_worker_that_replaces_another_names_the_task_it_inherits() {
        let mut w = World::new();
        let task = w.task_on_fallback();
        let first = w.worker("opus", None);
        w.store
            .conn()
            .execute(
                "UPDATE workers SET task_id = ?2 WHERE worker_id = ?1",
                [&first, &task.task_id],
            )
            .unwrap();
        let second = w.worker("codex-sol", None);
        w.store
            .conn()
            .execute(
                "UPDATE workers SET previous_worker_id = ?2 WHERE worker_id = ?1",
                [&second, &first],
            )
            .unwrap();
        w.spawn_of(&second).record_substitution(None);
        assert_eq!(
            w.substitution(&second),
            texts(["opus", "opus", "opus failed twice"])
        );
    }
}
