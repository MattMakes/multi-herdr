use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::execution::legacy::HistoryEntry;
use crate::execution::store::ExecutionStore;
use crate::harness::launch::{self, DiscoveryTarget, LaunchRequest};
use crate::harness::HarnessKind;
use crate::langrules::deliver::{self, Delivered};
use crate::langrules::injections::{self, Channel, Injection};
use crate::langrules::select::Scope;
use crate::messaging::brief::Brief;
use crate::messaging::mailbox::Mailbox;
#[cfg(unix)]
use crate::messaging::message;
use crate::messaging::message::strip_done_prefix;
use crate::messaging::{broker, report};
use crate::roster::{HorchAccess, Roster, Teammate};
use crate::runtime::{process, RuntimeContext};
use crate::taskledger::git::Git;
use crate::taskledger::supervisor::{Checkins, Ended};
use crate::taskledger::tasks;
use crate::vcs::outside_root;
#[cfg(unix)]
use crate::vcs::outside_root::PaneRoots;
use crate::workspace::client::WorkspaceClient;
use crate::workspace::host::PaneHost;
use crate::workspace::model::Pane;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportTarget {
    Orchestrator,
    None,
}

#[derive(Debug, Clone)]
pub struct DoneRequest<'a> {
    pub record_id: &'a str,
    pub role: &'a str,
    pub pane: &'a str,
    pub workspace: Option<&'a str>,
    pub summary: &'a str,
    pub report_to: ReportTarget,
    pub unlanded: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimLine {
    pub branch: String,
    pub short_sha: String,
    pub ahead: usize,
    pub base: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportStatus {
    Delivered,
    Queued(String),
}

pub trait DoneSteps {
    fn open_claims(&self, _record_id: &str) -> Result<Vec<ClaimLine>> {
        Ok(Vec::new())
    }
    fn mark_unlanded(&self, _record_id: &str, _reason: &str) -> Result<Vec<ClaimLine>> {
        Ok(Vec::new())
    }
    fn unregistered(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
    fn mark_done(&self, record_id: &str, summary: &str) -> Result<()>;
    fn queue_report(&self, line: &str) -> Result<()>;
    fn push_report(&self) -> ReportStatus {
        ReportStatus::Delivered
    }
    fn after_mark_done(&self) {}
    fn recorded(&self, _record_id: &str) -> Result<bool> {
        Ok(false)
    }
    fn report_failed(&self, _record_id: &str, _error: &str) {}
    fn report_queued(&self, _record_id: &str, _error: &str) {}
    fn unregister(&self, workspace: &str, role: &str);
    fn try_unregister(&self, workspace: &str, role: &str) -> Result<()> {
        self.unregister(workspace, role);
        Ok(())
    }
    fn settle(&self, workspace: &str);
    fn record_session(&self, _workspace: &str, _role: &str, _record_id: &str) -> Result<()> {
        Ok(())
    }
    fn record_run(&self, _record_id: &str) -> Result<()> {
        Ok(())
    }
    fn closes_later(&self, _pane: &str) -> bool {
        false
    }
    fn close_failed(&self, _pane: &str, _error: &anyhow::Error) {}
}

pub fn done(ws: &dyn WorkspaceClient, steps: &dyn DoneSteps, req: &DoneRequest) -> Result<()> {
    if steps.recorded(req.record_id)? {
        eprintln!("horch done: an earlier horch done recorded this summary; closing the pane");
    } else {
        report_and_record(steps, req)?;
    }
    close(ws, steps, req)
}

fn warn_err(result: Result<()>, what: impl std::fmt::Display) {
    if let Err(e) = result {
        eprintln!("{what}: {e:#}");
    }
}

fn warn_worker(role: &str, what: &str, result: Result<()>) {
    warn_err(result, format!("horch worker[{role}]: {what}"));
}

fn report_and_record(steps: &dyn DoneSteps, req: &DoneRequest) -> Result<()> {
    let open = steps.open_claims(req.record_id)?;
    refuse_open_claims(&open, req.unlanded)?;
    let summary = done_summary(req, &open, unregistered_entries(steps));
    queue_done_report(steps, req, &summary)?;
    if let Some(reason) = req.unlanded {
        steps.mark_unlanded(req.record_id, reason)?;
    }
    steps.mark_done(req.record_id, &summary)?;
    steps.after_mark_done();
    if req.report_to == ReportTarget::Orchestrator {
        note_queued(steps, req, steps.push_report());
    }
    Ok(())
}

fn describe_claim(claim: &ClaimLine) -> String {
    format!(
        "{} at {} ({} commits ahead of {}), worktree {}",
        claim.branch,
        claim.short_sha,
        claim.ahead,
        claim.base,
        claim.path.display()
    )
}

fn refuse_open_claims(open: &[ClaimLine], unlanded: Option<&str>) -> Result<()> {
    if open.is_empty() || unlanded.is_some() {
        return Ok(());
    }
    let claims = open
        .iter()
        .map(describe_claim)
        .collect::<Vec<_>>()
        .join("\n");
    bail!(
        "horch done refused because this record has an open worktree claim:\n{claims}\n\
         Run: horch worktree land\n\
         If it cannot land: horch done --unlanded \"<reason>\" \"<summary>\""
    );
}

fn unregistered_entries(steps: &dyn DoneSteps) -> Vec<String> {
    steps.unregistered().unwrap_or_else(|error| {
        eprintln!("horch done: could not inspect unregistered worktrees ({error:#})");
        Vec::new()
    })
}

fn done_summary(req: &DoneRequest, open: &[ClaimLine], unregistered: Vec<String>) -> String {
    let mut summary = strip_done_prefix(req.summary, req.role).to_owned();
    if let Some(reason) = req.unlanded {
        for claim in open {
            summary.push_str(&format!(" | UNLANDED: {}: {reason}", describe_claim(claim)));
        }
    }
    for entry in unregistered {
        summary.push_str(&format!(" | UNREGISTERED: {entry}"));
    }
    summary
}

fn queue_done_report(steps: &dyn DoneSteps, req: &DoneRequest, summary: &str) -> Result<()> {
    if req.report_to != ReportTarget::Orchestrator {
        return Ok(());
    }
    steps
        .queue_report(&format!("[{}] DONE: {summary}", req.role))
        .inspect_err(|e| steps.report_failed(req.record_id, &format!("{e:#}")))
        .map_err(|e| {
            e.context(
                "horch done: the report did not reach the orchestrator.\n\
                 This pane stays open. The record is not done. Your role stays registered.\n\
                 Fix the cause if you can, then run the same horch done command again.\n\
                 If it fails again, record your summary with horch note and end your turn.\n\
                 Do not close this pane.\n\
                 The cause",
            )
        })
}

fn note_queued(steps: &dyn DoneSteps, req: &DoneRequest, status: ReportStatus) {
    if let ReportStatus::Queued(cause) = status {
        eprintln!("horch done: queued, not yet acknowledged ({cause}); redelivered until horch inbox reads it");
        steps.report_queued(req.record_id, &cause);
    }
}

const HERDR_UNREACHABLE: &str =
    "herdr is unreachable: the summary is recorded, but this pane may still be open";

fn close(ws: &dyn WorkspaceClient, steps: &dyn DoneSteps, req: &DoneRequest) -> Result<()> {
    let (pane, unreachable) = lookup_pane(ws, req.pane);
    let workspace = req
        .workspace
        .map(str::to_owned)
        .or_else(|| pane.as_ref().and_then(|p| p.workspace_id.clone()));
    let workspace = match (workspace, &pane) {
        (Some(workspace), _) => Some(workspace),
        (None, Some(_)) => bail!("could not resolve this pane's workspace"),
        (None, None) => None,
    };

    if let Some(workspace) = &workspace {
        if let Err(e) = steps.record_session(workspace, req.role, req.record_id) {
            eprintln!("horch done: could not record the session id ({e:#}); shutting down anyway");
        }
        warn_err(steps.try_unregister(workspace, req.role), "horch done");

        steps.settle(workspace);
    }

    warn_err(
        steps.record_run(req.record_id),
        "horch: NOTE: fleet run row not written",
    );

    let pane = pane.filter(|p| !steps.closes_later(&p.pane_id));
    close_pane(ws, pane, unreachable).inspect_err(|e| steps.close_failed(req.pane, e))
}

fn lookup_pane(ws: &dyn WorkspaceClient, pane: &str) -> (Option<Pane>, Option<anyhow::Error>) {
    match ws.pane_get(pane) {
        Ok(pane) => (Some(pane), None),
        Err(e) if !ws.server_reachable() => {
            eprintln!(
                "horch done: herdr is unreachable ({e:#}); the summary is recorded, \
                 but this pane may still be open"
            );
            (None, Some(e))
        }
        Err(e) => {
            eprintln!("horch done: this pane is gone ({e:#}); it is closed already");
            (None, None)
        }
    }
}

fn close_pane(
    ws: &dyn WorkspaceClient,
    pane: Option<Pane>,
    unreachable: Option<anyhow::Error>,
) -> Result<()> {
    match (unreachable, pane) {
        (Some(e), _) => Err(e.context(HERDR_UNREACHABLE)),
        (None, None) => Ok(()),
        (None, Some(pane)) => match ws.pane_close(&pane.pane_id) {
            Err(e) => closed_or(ws, &pane.pane_id, e),
            Ok(_) => Ok(()),
        },
    }
}

fn closed_or(ws: &dyn WorkspaceClient, pane_id: &str, e: anyhow::Error) -> Result<()> {
    if ws.pane_get(pane_id).is_ok() {
        Err(e)
    } else if !ws.server_reachable() {
        Err(e.context(HERDR_UNREACHABLE))
    } else {
        Ok(())
    }
}

pub trait WorkerSteps {
    fn load_brief(&mut self) -> Result<Brief>;
    fn enter_context(&mut self, brief: &Brief) -> Result<()>;
    fn register(&mut self, brief: &Brief) -> Result<()>;
    fn set_running(&mut self, brief: &Brief) -> Result<()>;
    fn launch(&mut self, brief: &Brief) -> Result<Option<i32>>;
    fn agent_exited(&mut self, brief: &Brief, code: Option<i32>) -> Result<()>;
    fn startup_failed(&mut self, _brief: &Brief, _error: &str) -> Result<()> {
        Ok(())
    }
    fn close_pane(&mut self) -> Result<()> {
        Ok(())
    }
    fn leave_startup_error(&mut self, _error: &str, _brief: Option<&Brief>) -> Result<()> {
        Ok(())
    }
}

pub fn run_worker(steps: &mut dyn WorkerSteps) -> Result<i32> {
    let brief = steps.load_brief().inspect_err(|e| {
        warn_err(
            steps.leave_startup_error(&format!("{e:#}"), None),
            "horch worker: could not leave the startup error",
        )
    })?;
    steps
        .enter_context(&brief)
        .and_then(|()| steps.register(&brief))
        .inspect_err(|e| fail_startup(steps, &brief, e))?;
    warn_worker(
        &brief.role,
        "recording the start failed",
        steps.set_running(&brief),
    );
    let code = steps.launch(&brief).inspect_err(|_| {
        warn_worker(
            &brief.role,
            "recording the exit failed",
            steps.agent_exited(&brief, None),
        )
    })?;
    warn_worker(
        &brief.role,
        "recording the exit failed",
        steps.agent_exited(&brief, code),
    );
    Ok(code.unwrap_or(1))
}

fn fail_startup(steps: &mut dyn WorkerSteps, brief: &Brief, e: &anyhow::Error) {
    let role = &brief.role;
    warn_worker(
        role,
        "recording the startup failure failed",
        steps
            .startup_failed(brief, &format!("{e:#}"))
            .and_then(|()| steps.agent_exited(brief, None)),
    );
    eprintln!("horch worker[{role}]: startup failed: {e:#}");
    warn_worker(
        role,
        "could not leave the startup error",
        steps.leave_startup_error(&format!("{e:#}"), Some(brief)),
    );
    warn_worker(role, "could not close the pane", steps.close_pane());
}

pub const EVENT_STARTUP_FAILED: &str = "startup-failed";

pub fn record_startup_failure(store: &ExecutionStore, key: &str, error: &str) -> Result<()> {
    let at = crate::clock::now_stamp();
    store.update_key(key, |r| {
        r.updated_at = at.clone();
        r.history.push(HistoryEntry {
            at: at.clone(),
            event: EVENT_STARTUP_FAILED.to_string(),
            text: error.to_string(),
        });
    })
}

pub const EVENT_EXITED: &str = "exited";

pub fn record_early_exit(store: &ExecutionStore, key: &str, code: Option<i32>) -> Result<()> {
    let at = crate::clock::now_stamp();
    let text = match code {
        Some(code) => format!("agent exited with code {code} before horch done"),
        None => "agent was ended by a signal before horch done".to_string(),
    };
    store.update_key(key, |r| {
        r.updated_at = at.clone();
        r.history.push(HistoryEntry {
            at: at.clone(),
            event: EVENT_EXITED.to_string(),
            text: text.clone(),
        });
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupKey<'a> {
    Record(&'a str),
    Pane(&'a str),
}

impl StartupKey<'_> {
    fn file_name(&self) -> Option<String> {
        match *self {
            StartupKey::Record(id) => is_plain(id).then(|| format!("record-{id}.txt")),
            StartupKey::Pane(pane) => {
                let name = pane.replace(':', "_");
                is_plain(&name).then(|| format!("pane-{name}.txt"))
            }
        }
    }
}

fn is_plain(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn startup_error_path(data_root: &Path, key: StartupKey<'_>) -> Option<PathBuf> {
    Some(data_root.join("startup-errors").join(key.file_name()?))
}

pub fn write_startup_error(data_root: &Path, key: StartupKey<'_>, error: &str) -> Result<()> {
    let path = startup_error_path(data_root, key)
        .with_context(|| format!("{key:?} does not name a startup error file"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    crate::fsx::write_atomic(&path, error.as_bytes(), 0o600)
        .with_context(|| format!("writing {}", path.display()))
}

pub fn take_startup_error(
    data_root: &Path,
    key: StartupKey<'_>,
    since: SystemTime,
) -> Option<String> {
    let path = startup_error_path(data_root, key)?;
    let written = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    let since = since
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| SystemTime::UNIX_EPOCH + Duration::from_secs(d.as_secs()))
        .unwrap_or(since);
    let text = (written >= since)
        .then(|| std::fs::read_to_string(&path).ok())
        .flatten();
    let _ = std::fs::remove_file(&path);
    text.map(|t| t.trim_end().to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerStart {
    Registered,
    Failed(String),
    Waiting,
}

pub fn await_worker(
    data_root: &Path,
    keys: &[StartupKey<'_>],
    since: SystemTime,
    limit: Duration,
    poll: Duration,
    registered: &mut dyn FnMut() -> bool,
) -> WorkerStart {
    let until = Instant::now() + limit;
    loop {
        if let Some(start) = poll_start(data_root, keys, since, registered) {
            break start;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break WorkerStart::Waiting;
        }
        std::thread::sleep(poll.min(left));
    }
}

fn poll_start(
    data_root: &Path,
    keys: &[StartupKey<'_>],
    since: SystemTime,
    registered: &mut dyn FnMut() -> bool,
) -> Option<WorkerStart> {
    let error = keys
        .iter()
        .find_map(|key| take_startup_error(data_root, *key, since));
    match error {
        Some(error) => Some(WorkerStart::Failed(error)),
        None => registered().then_some(WorkerStart::Registered),
    }
}

struct AgentPlan<'a> {
    roster: &'a Roster,
    teammate: &'a Teammate,
    prompt: &'a str,
    group_worktrees: Option<&'a Path>,
}

fn run_agent(
    ctx: &RuntimeContext,
    brief: &Brief,
    mailbox: &Mailbox,
    plan: &AgentPlan<'_>,
    env: Vec<(String, String)>,
    checkins: Option<Checkins>,
) -> Result<Option<i32>> {
    let (roster, teammate) = (plan.roster, plan.teammate);
    let observe = |pid| {
        if let Some(checkins) = &checkins {
            warn_worker(
                &brief.role,
                "the task ledger did not record the agent PID",
                checkins.agent_started(pid),
            );
        }
    };
    let code = launch::run_flow_code(
        ctx,
        LaunchRequest {
            role: &brief.role,
            teammate,
            session: &brief.session,
            prompt: plan.prompt,
            model_override: None,
            exec_rules: roster.exec_rules(),
            child_env: env,
            record: Some(DiscoveryTarget {
                mailbox,
                record_id: &brief.record_id,
                workdir: brief.workdir_or_project(),
            }),
            fleet_window: roster
                .fleet_window(teammate, teammate.model.as_deref().unwrap_or_default()),
            briefing_skill: None,
            group_worktrees: plan.group_worktrees,
        },
        Some(&observe),
    );
    if let Some(c) = checkins {
        c.stop();
    }
    code
}

pub struct PaneWorker<'a> {
    pub ctx: &'a mut RuntimeContext,
    pub role: &'a str,
    pub enter_dir: &'a dyn Fn(&Path) -> Result<()>,
    mailbox: Option<Mailbox>,
    path: Option<std::ffi::OsString>,
    launched: bool,
    pane_id: Option<String>,
    ledger: Option<(PathBuf, String)>,
}

impl<'a> PaneWorker<'a> {
    pub fn new(
        ctx: &'a mut RuntimeContext,
        role: &'a str,
        enter_dir: &'a dyn Fn(&Path) -> Result<()>,
    ) -> Self {
        Self {
            ctx,
            role,
            enter_dir,
            mailbox: None,
            path: None,
            launched: false,
            pane_id: None,
            ledger: None,
        }
    }

    fn ledger_exit(&self, brief: &Brief, code: Option<i32>) -> Option<Ended> {
        let (db, id) = self.ledger.as_ref()?;
        crate::taskledger::supervisor::agent_exited(db, id, code)
            .inspect_err(|e| {
                eprintln!(
                    "horch worker[{}]: the task ledger did not record the exit: {e:#}",
                    brief.role
                )
            })
            .ok()
    }

    fn requeue_note(&self, ended: Option<Ended>) -> Option<String> {
        let id = &self.ledger.as_ref()?.1;
        match ended? {
            Ended::Requeued { task, persona } => Some(format!(
                " The task ledger queued {task} again. Spawn {persona} with: \
                 horch spawn {persona} --replaces {id}"
            )),
            Ended::Held { task } => Some(format!(
                " QUESTION: {task} used up its attempts and is held. Ask the operator: \
                 requeue it (horch ledger requeue {task} \"<reason>\"), change the ticket, \
                 or cancel it. Spawn no replacement."
            )),
            Ended::Clean | Ended::Finished => None,
        }
    }

    fn tell_early_exit(
        &self,
        brief: &Brief,
        code: Option<i32>,
        requeued: Option<String>,
    ) -> Result<()> {
        let env = child_env(
            self.mailbox()?,
            brief,
            &self.ctx.paths.state_root,
            self.path.clone(),
        );
        let mut line = early_exit_line(brief, code);
        line.extend(requeued);
        warn_worker(
            &brief.role,
            "could not tell the orchestrator about the exit",
            run_horch(&env, &["tell", "orchestrator", &line]),
        );
        Ok(())
    }

    fn load_roster(&self, brief: &Brief) -> Result<(Roster, Teammate)> {
        let ctx: &RuntimeContext = self.ctx;
        let roster = Roster::load_layered(
            ctx.inherited.home_var.as_deref().map(Path::new),
            ctx.bins.roster_override.as_deref(),
            brief.teammates_dir.as_deref(),
        )?;
        for w in roster.load_warnings() {
            eprintln!("warning: {w}");
        }
        let teammate = match &brief.resolved {
            Some(t) => t.clone(),
            None => roster.require(&brief.teammate)?.clone(),
        };
        let teammate = match &brief.persona {
            Some(persona) => Teammate {
                persona: persona.clone(),
                ..teammate
            },
            None => with_persona(teammate, &roster),
        };
        Ok((roster, teammate))
    }

    fn worker_prompt(&self, brief: &Brief, roster: &Roster, teammate: &Teammate) -> Result<String> {
        let ctx: &RuntimeContext = self.ctx;
        let handoff = crate::compaction::policy::handoff_path(
            &ctx.paths.state_root,
            self.mailbox()?.workspace_id(),
            self.role,
        );
        let prompt = crate::prompts::worker_prompt_with_context(
            roster,
            teammate,
            self.role,
            &brief.task,
            &brief.session,
            &crate::prompts::PromptContext {
                project_facts: &crate::project_notes::display(
                    &ctx.paths.state_root,
                    &ctx.paths.project()?,
                )?,
                host: &crate::project_notes::host_line(ctx.inherited.shell.as_deref()),
                handoff: &handoff.to_string_lossy(),
                auto_merge: false,
            },
        )?;
        let prompt = add_broker_rules(ctx, brief, teammate, prompt);
        let rules = self.brief_rules(teammate);
        if let Some(delivered) = &rules {
            if let Err(e) = self.record_injection(delivered) {
                rules_note(self.role, &e);
            }
        }
        Ok(crate::prompts::with_language_rules(
            prompt,
            rules.as_ref().map(|d| d.text.as_str()),
        ))
    }

    fn brief_rules(&self, teammate: &Teammate) -> Option<Delivered> {
        let ctx: &RuntimeContext = self.ctx;
        let delivered = ctx.paths.project().and_then(|project| {
            rules_for_brief(
                &Git::new(&ctx.bins.harness.git),
                &ctx.paths.config_root.join("rules"),
                &project,
                self.ledger.is_some(),
                teammate,
            )
        });
        delivered.unwrap_or_else(|e| {
            rules_note(self.role, &e);
            None
        })
    }

    fn record_injection(&self, delivered: &Delivered) -> Result<()> {
        let ctx: &RuntimeContext = self.ctx;
        let injection = Injection {
            at: crate::clock::now_stamp(),
            project: ctx.paths.project()?.to_string_lossy().into_owned(),
            run: None,
            task: None,
            worker: self.role.to_string(),
            channel: Channel::Prompt,
            rules: delivered.rules.clone(),
            dropped: delivered.dropped.clone(),
        };
        injections::append(&ctx.paths.state_root, &injection)
    }

    fn start_checkins(&self, brief: &Brief) -> Option<Checkins> {
        let pane_id = self.pane_id.clone()?;
        self.ledger.clone().map(|(db, id)| {
            let every = crate::taskledger::supervisor::interval(&db, &id);
            let lookup = session_lookup(
                self.ctx.clone(),
                brief.record_id.clone(),
                brief.agent.clone(),
            );
            crate::taskledger::supervisor::start_checkins(db, id, pane_id, every, lookup)
        })
    }

    fn run_smoke_agent(
        &self,
        env: &[(String, String)],
        checkins: Option<Checkins>,
    ) -> Result<Option<i32>> {
        if let Some((db, id)) = &self.ledger {
            let _ = crate::taskledger::supervisor::agent_started(db, id, std::process::id());
        }
        let out = run_smoke(env).map(|()| Some(0));
        drop(checkins);
        out
    }

    fn herdr(&self) -> PaneHost {
        PaneHost::of(self.ctx)
    }

    fn mailbox(&self) -> Result<&Mailbox> {
        self.mailbox.as_ref().context("the brief is not loaded")
    }

    fn store(&self) -> Result<ExecutionStore> {
        ExecutionStore::open_in(self.ctx)
    }
}

impl WorkerSteps for PaneWorker<'_> {
    fn load_brief(&mut self) -> Result<Brief> {
        let mailbox = Mailbox::resolve_in(&self.herdr(), self.ctx)?;
        let brief = mailbox.read_brief(self.role)?;
        self.mailbox = Some(mailbox);
        Ok(brief)
    }

    fn enter_context(&mut self, brief: &Brief) -> Result<()> {
        let project = PathBuf::from(&brief.project_dir);
        self.ctx.paths.project_dir = Some(project.clone());
        if let Some(db) = &brief.ledger_db {
            self.ctx.paths.ledger_db = PathBuf::from(db);
            self.ctx.paths.ledger_override = Some(PathBuf::from(db));
        }
        if let Some(id) = &brief.worker_id {
            self.ledger = Some((self.ctx.paths.ledger_db.clone(), id.clone()));
        }
        if let Some(state_dir) = &brief.state_dir {
            self.ctx.paths.set_state_dir(state_dir);
        }
        self.ctx.herdr.backend = brief.backend;
        self.ctx.apply_overrides(&brief.overrides());
        if !project.is_dir() {
            bail!("project dir '{}' is missing", brief.project_dir);
        }
        (self.enter_dir)(&project)
            .with_context(|| format!("entering project dir {}", brief.project_dir))?;
        self.ctx.paths.cwd = Some(project);
        self.path = self.ctx.prepend_own_dir_to_path();
        Ok(())
    }

    fn register(&mut self, _brief: &Brief) -> Result<()> {
        if self.role == "orchestrator" {
            bail!("a worker cannot register the role orchestrator: only horch fleet takes it");
        }
        let herdr = self.herdr();
        let (mailbox, pane_id) = Mailbox::register_in(&herdr, self.ctx, self.role)?;
        self.mailbox = Some(mailbox);
        self.pane_id = Some(pane_id);
        Ok(())
    }

    fn set_running(&mut self, brief: &Brief) -> Result<()> {
        if let Some((db, id)) = &self.ledger {
            crate::taskledger::Store::open(db).and_then(|store| {
                crate::taskledger::workers::set_record(store.conn(), id, &brief.record_id)
            })?;
            if let Err(e) = crate::taskledger::supervisor::started(db, id, &brief.role) {
                eprintln!(
                    "horch worker[{}]: the task ledger did not record the start: {e:#}",
                    brief.role
                );
            }
        }
        self.store()?.mark_running(&brief.record_id)
    }

    fn launch(&mut self, brief: &Brief) -> Result<Option<i32>> {
        let ctx: &RuntimeContext = self.ctx;
        let mailbox = self.mailbox()?;
        let (roster, teammate) = self.load_roster(brief)?;
        let prompt = self.worker_prompt(brief, &roster, &teammate)?;
        if let Some(workdir) = &brief.workdir {
            (self.enter_dir)(Path::new(workdir))
                .with_context(|| format!("entering workdir {workdir}"))?;
        }
        let env = child_env(mailbox, brief, &ctx.paths.state_root, self.path.clone());
        let workspace = mailbox.workspace_id();
        let _report = start_report_server(ctx, brief, &teammate, workspace, &env)?;
        let group_worktrees = group_worktrees(ctx, brief, &teammate);
        let _broker = start_broker(ctx, brief, &teammate, group_worktrees.as_deref())?;
        let checkins = self.start_checkins(brief);
        if teammate.agent == HarnessKind::None {
            self.run_smoke_agent(&env, checkins)
        } else {
            let plan = AgentPlan {
                roster: &roster,
                teammate: &teammate,
                prompt: &prompt,
                group_worktrees: group_worktrees.as_deref(),
            };
            let code = run_agent(ctx, brief, mailbox, &plan, env, checkins)?;
            self.launched = true;
            Ok(code)
        }
    }

    fn agent_exited(&mut self, brief: &Brief, code: Option<i32>) -> Result<()> {
        let in_ledger = self.ledger_exit(brief, code);
        let finished = in_ledger == Some(Ended::Finished);
        let store = self.store()?;
        let ended = store.record_exit(&brief.record_id, code)?;
        if ended && self.launched && !finished {
            record_early_exit(&store, &brief.record_id, code)?;
            if brief.report_to == ReportTarget::Orchestrator {
                self.tell_early_exit(brief, code, self.requeue_note(in_ledger))?;
            }
        }
        Ok(())
    }

    fn startup_failed(&mut self, brief: &Brief, error: &str) -> Result<()> {
        record_startup_failure(&self.store()?, &brief.record_id, error)
    }

    fn leave_startup_error(&mut self, error: &str, brief: Option<&Brief>) -> Result<()> {
        let data_root = self.ctx.paths.data_root.clone();
        if let Some(brief) = brief {
            return write_startup_error(&data_root, StartupKey::Record(&brief.record_id), error);
        }
        let pane = self
            .ctx
            .herdr
            .pane
            .as_ref()
            .context("not inside a herdr pane or a Herdr app terminal (HERDR_PANE_ID and HC_TERMINAL_ID are unset), so horch spawn cannot be told")?;
        let public = self.herdr().pane_get(pane.as_ref())?.pane_id;
        write_startup_error(&data_root, StartupKey::Pane(&public), error)
    }

    fn close_pane(&mut self) -> Result<()> {
        let pane = self
            .ctx
            .herdr
            .pane
            .as_ref()
            .context("not inside a herdr pane or a Herdr app terminal (HERDR_PANE_ID and HC_TERMINAL_ID are unset)")?;
        let herdr = self.herdr();
        let public = herdr
            .pane_get(pane.as_ref())
            .map(|p| p.pane_id)
            .unwrap_or_else(|_| pane.as_ref().to_string());
        let out = herdr.pane_close(&public);
        if let Some((db, id)) = &self.ledger {
            let _ = crate::taskledger::supervisor::closed_own_pane(db, id, &public, &out);
        }
        out
    }
}

fn report_target(brief: &Brief) -> Option<String> {
    report::target(brief)
}

fn report_args(request: &report::Request) -> Vec<&str> {
    match request {
        report::Request::Progress { text } => vec!["ledger", "progress", text],
        report::Request::Tell { to, text } => vec!["tell", to, text],
        report::Request::Done { text } => vec!["done", text],
        report::Request::Message { name } => vec!["message", name],
    }
}

#[cfg(unix)]
fn start_report_server(
    ctx: &RuntimeContext,
    brief: &Brief,
    teammate: &Teammate,
    workspace: &str,
    env: &[(String, String)],
) -> Result<Option<report::Server>> {
    if teammate.horch_access != HorchAccess::Report {
        return Ok(None);
    }
    let path = report::socket_path(&ctx.paths.state_root, &brief.record_id);
    let env = env.to_vec();
    let state_root = ctx.paths.state_root.clone();
    let (workspace, role) = (workspace.to_string(), brief.role.clone());
    let exec: Box<report::Executor> = Box::new(move |request: &report::Request| match request {
        report::Request::Message { name } => {
            message::read_spooled_in(&state_root, &workspace, &role, name).map(Some)
        }
        other => run_horch_quiet(&env, &report_args(other)).map(|()| None),
    });
    report::Server::start(path, report_target(brief), exec).map(Some)
}

#[cfg(not(unix))]
fn start_report_server(
    _ctx: &RuntimeContext,
    _brief: &Brief,
    teammate: &Teammate,
    _workspace: &str,
    _env: &[(String, String)],
) -> Result<Option<()>> {
    if teammate.horch_access == HorchAccess::Report {
        bail!("horch_access: report needs a Unix host");
    }
    Ok(None)
}

fn broker_socket(ctx: &RuntimeContext, brief: &Brief, teammate: &Teammate) -> Option<PathBuf> {
    let worker_id = brief.worker_id.as_deref();
    broker::socket_for(&ctx.paths.state_root, teammate, worker_id, &brief.record_id)
}

fn add_broker_rules(
    ctx: &RuntimeContext,
    brief: &Brief,
    teammate: &Teammate,
    prompt: String,
) -> String {
    match broker_socket(ctx, brief, teammate) {
        Some(_) => crate::prompts::with_broker_block(&prompt),
        None => prompt,
    }
}

fn rules_for_brief(
    git: &Git,
    user_store: &Path,
    project: &Path,
    has_ledger_row: bool,
    teammate: &Teammate,
) -> Result<Option<Delivered>> {
    if has_ledger_row {
        return Ok(None);
    }
    let config = deliver::mirror_config(git, user_store, project)?;
    let sources = teammate.setting_sources.as_deref();
    if deliver::native(teammate.agent.capabilities(), sources, &config) {
        return Ok(None);
    }
    let tracked = crate::langrules::tracked_files(git, project)?;
    let project_store = project.join(".fleet").join("rules");
    deliver::prompt_text(
        user_store,
        Some(&project_store),
        &Scope::of_workspace(&tracked),
    )
}

fn rules_note(role: &str, error: &anyhow::Error) {
    eprintln!("horch[{role}]: NOTE: language rules are not delivered: {error:#}");
}

fn group_worktrees(ctx: &RuntimeContext, brief: &Brief, teammate: &Teammate) -> Option<PathBuf> {
    broker_socket(ctx, brief, teammate)?;
    let worker_id = brief.worker_id.as_deref()?;
    let reserved = crate::taskledger::Store::open(&ctx.paths.ledger_db)
        .and_then(|mut store| store.immediate(|tx| tasks::reserve_for_group(tx, worker_id)));
    let task = reserved.unwrap_or_else(|e| {
        eprintln!(
            "horch worker[{}]: the pane opens no group worktree: {e:#}",
            brief.role
        );
        None
    })?;
    outside_root::of_group(
        &ctx.paths.state_root,
        &task.run_id,
        task.worktree_group.as_deref()?,
    )
}

#[cfg(unix)]
struct OutsideRoot(PathBuf);

#[cfg(unix)]
impl OutsideRoot {
    fn open(folder: PathBuf) -> Result<Self> {
        broker::open_outside(&folder)?;
        Ok(Self(folder))
    }
}

#[cfg(unix)]
impl Drop for OutsideRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[cfg(unix)]
fn start_broker(
    ctx: &RuntimeContext,
    brief: &Brief,
    teammate: &Teammate,
    group: Option<&Path>,
) -> Result<Option<(report::Server, Vec<OutsideRoot>)>> {
    let worker_id = brief.worker_id.as_deref();
    let socket = broker_socket(ctx, brief, teammate);
    let (Some(socket), Some(worker_id)) = (socket, worker_id) else {
        return Ok(None);
    };
    let own = broker::worktree_root(&socket).context("the broker socket has no worktree root")?;
    let roots = PaneRoots {
        own,
        group: group.map(Path::to_path_buf),
    };
    let opened = roots.folders().into_iter().map(OutsideRoot::open);
    let opened = opened.collect::<Result<Vec<_>>>()?;
    let ledger = ctx.paths.ledger_db.clone();
    let exec = broker::LedgerExecutor {
        git: ctx.bins.harness.git.clone(),
        evidence_root: ledger.with_file_name("evidence"),
        hooks: broker::hooks_dir(&socket).context("the broker socket has no folder")?,
        worktrees: Some(roots),
        env: std::sync::Arc::new(crate::runtime::ProcessEnv),
        ledger,
    };
    let identity = broker::Identity {
        worker_id: worker_id.to_string(),
    };
    let server = broker::serve(socket, identity, Box::new(exec))?;
    Ok(Some((server, opened)))
}

#[cfg(not(unix))]
fn start_broker(
    _ctx: &RuntimeContext,
    _brief: &Brief,
    _teammate: &Teammate,
    _group: Option<&Path>,
) -> Result<Option<()>> {
    Ok(None)
}

fn session_lookup(
    ctx: RuntimeContext,
    record_id: String,
    agent: String,
) -> crate::taskledger::supervisor::SessionLookup {
    Box::new(move || {
        let sid = ExecutionStore::open_in(&ctx)
            .ok()
            .and_then(|s| s.get(&record_id).ok())
            .and_then(|r| r.session_id)
            .filter(|s| !s.is_empty());
        let transcript = sid.as_deref().and_then(|sid| {
            crate::usage::read_session(
                &crate::usage::Locations::from_context(&ctx),
                &agent,
                Some(sid),
            )
            .ok()
            .map(|(p, _)| p.to_string_lossy().into_owned())
        });
        (sid, transcript)
    })
}

pub fn child_env(
    mailbox: &Mailbox,
    brief: &Brief,
    state_root: &Path,
    path: Option<std::ffi::OsString>,
) -> Vec<(String, String)> {
    let mut env = brief.transport_env();
    env.push((
        "HORCH_WORKSPACE_ID".into(),
        mailbox.workspace_id().to_string(),
    ));
    let handoff =
        crate::compaction::policy::handoff_path(state_root, mailbox.workspace_id(), &brief.role);
    env.push((
        "HORCH_HANDOFF".into(),
        handoff.to_string_lossy().into_owned(),
    ));
    if let Some(path) = path {
        env.push(("PATH".into(), path.to_string_lossy().into_owned()));
    }
    env
}

fn run_smoke(env: &[(String, String)]) -> Result<()> {
    run_horch(
        env,
        &[
            "note",
            "smoke: worker launched, brief read, ledger reachable",
        ],
    )?;
    std::thread::sleep(Duration::from_secs(1));
    let mut env = env.to_vec();
    env.push(("HORCH_TELL_GRACE_MS".into(), "0".into()));
    run_horch(&env, &["done", "smoke: machinery verified end to end"])
}

fn early_exit_line(brief: &Brief, code: Option<i32>) -> String {
    let how = match code {
        Some(code) => format!("exited with code {code}"),
        None => "was ended by a signal".to_string(),
    };
    format!(
        "[{}] BLOCKED: My agent {how} before horch done. The work can be incomplete. \
         Resume it with: horch spawn --resume {}",
        brief.role, brief.record_id
    )
}

fn run_horch_quiet(env: &[(String, String)], args: &[&str]) -> Result<()> {
    let out = horch_command(env)
        .args(args)
        .output()
        .context("running horch")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("horch {} failed: {}", args[0], stderr.trim());
    }
    Ok(())
}

fn horch_command(env: &[(String, String)]) -> Command {
    let mut cmd = Command::new("horch");
    process::inherit_env(&mut cmd, env.iter().map(|(k, v)| (k, v)));
    cmd.env_remove(report::ENV);
    cmd.env_remove(broker::ENV);
    cmd
}

fn run_horch(env: &[(String, String)], args: &[&str]) -> Result<()> {
    let mut cmd = horch_command(env);
    let status = cmd.args(args).status().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow::anyhow!(
                "`horch` is not on PATH, so an agent in this pane could not reach the \
                 orchestrator either. Run `horch install` to put it on PATH."
            )
        } else {
            anyhow::Error::new(e).context("running horch")
        }
    })?;
    if !status.success() {
        bail!("horch {} failed: {status}", args.join(" "));
    }
    Ok(())
}

fn with_persona(mut teammate: Teammate, roster: &Roster) -> Teammate {
    if teammate.persona.is_empty() {
        if let Some(entry) = roster.get(&teammate.name) {
            teammate.persona = entry.persona.clone();
        }
    }
    teammate
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::SessionMode;
    use crate::harness::launch::{agent_command, Session};
    use crate::messaging::brief::SCHEMA;
    use crate::runtime::{BinOverrides, MapEnv};
    use crate::workspace::testing::FakeWorkspace;
    use std::cell::RefCell;

    fn process_env() -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
        let mut vars: Vec<_> = std::env::vars_os().collect();
        vars.sort();
        vars
    }

    struct ClaimSteps {
        open: RefCell<Result<Vec<ClaimLine>, String>>,
        marked_unlanded: RefCell<Vec<String>>,
        marked_done: RefCell<Vec<String>>,
        reports: RefCell<Vec<String>>,
        unregistered: RefCell<Result<Vec<String>, String>>,
        recorded: bool,
        fail_report: bool,
        report_failures: RefCell<Vec<String>>,
        push_misses: Option<String>,
        queued: RefCell<Vec<String>>,
        order: RefCell<Vec<&'static str>>,
        fail_mark_done: bool,
    }

    impl Default for ClaimSteps {
        fn default() -> Self {
            Self {
                open: RefCell::new(Ok(Vec::new())),
                marked_unlanded: RefCell::new(Vec::new()),
                marked_done: RefCell::new(Vec::new()),
                reports: RefCell::new(Vec::new()),
                unregistered: RefCell::new(Ok(Vec::new())),
                recorded: false,
                fail_report: false,
                report_failures: RefCell::new(Vec::new()),
                push_misses: None,
                queued: RefCell::new(Vec::new()),
                order: RefCell::new(Vec::new()),
                fail_mark_done: false,
            }
        }
    }

    impl ClaimSteps {
        fn with_claim() -> Self {
            Self {
                open: RefCell::new(Ok(vec![ClaimLine {
                    branch: "wt/sonnet-1-unit".into(),
                    short_sha: "abc1234".into(),
                    ahead: 2,
                    base: "main".into(),
                    path: PathBuf::from("/repo/.worktrees/sonnet-1-unit"),
                }])),
                ..Self::default()
            }
        }
    }

    impl DoneSteps for ClaimSteps {
        fn open_claims(&self, _: &str) -> Result<Vec<ClaimLine>> {
            self.open.borrow().clone().map_err(anyhow::Error::msg)
        }

        fn mark_unlanded(&self, _: &str, reason: &str) -> Result<Vec<ClaimLine>> {
            self.marked_unlanded.borrow_mut().push(reason.into());
            self.open_claims("r1")
        }

        fn unregistered(&self) -> Result<Vec<String>> {
            self.unregistered
                .borrow()
                .clone()
                .map_err(anyhow::Error::msg)
        }

        fn mark_done(&self, _: &str, summary: &str) -> Result<()> {
            self.marked_done.borrow_mut().push(summary.into());
            self.order.borrow_mut().push("mark_done");
            if self.fail_mark_done {
                bail!("the ledger is locked");
            }
            Ok(())
        }

        fn queue_report(&self, line: &str) -> Result<()> {
            self.reports.borrow_mut().push(line.into());
            if self.fail_report {
                bail!("channel relay refused");
            }
            Ok(())
        }

        fn recorded(&self, _: &str) -> Result<bool> {
            Ok(self.recorded)
        }

        fn report_failed(&self, _: &str, error: &str) {
            self.report_failures.borrow_mut().push(error.into());
        }

        fn after_mark_done(&self) {
            self.order.borrow_mut().push("after_mark_done");
        }

        fn push_report(&self) -> ReportStatus {
            self.order.borrow_mut().push("push");
            match &self.push_misses {
                Some(cause) => ReportStatus::Queued(cause.clone()),
                None => ReportStatus::Delivered,
            }
        }

        fn report_queued(&self, _: &str, error: &str) {
            self.queued.borrow_mut().push(error.into());
        }

        fn unregister(&self, _: &str, _: &str) {
            self.order.borrow_mut().push("unregister");
        }
        fn settle(&self, _: &str) {}
        fn close_failed(&self, _: &str, _: &anyhow::Error) {
            self.order.borrow_mut().push("close_failed");
        }
    }

    fn claim_request<'a>(pane: &'a str, unlanded: Option<&'a str>) -> DoneRequest<'a> {
        DoneRequest {
            record_id: "r1",
            role: "sonnet-1",
            pane,
            workspace: None,
            summary: "finished",
            report_to: ReportTarget::Orchestrator,
            unlanded,
        }
    }

    #[test]
    fn arc_31_done_refuses_with_an_open_claim() {
        let ws = FakeWorkspace::new();
        let steps = ClaimSteps::with_claim();
        let error = done(&ws, &steps, &claim_request("p1", None)).unwrap_err();
        let text = error.to_string();
        assert!(text.contains("wt/sonnet-1-unit at abc1234"), "{text}");
        assert!(text.contains("Run: horch worktree land"), "{text}");
        assert!(
            text.contains("horch done --unlanded \"<reason>\" \"<summary>\""),
            "{text}"
        );
        assert!(steps.marked_done.borrow().is_empty());
        assert!(steps.reports.borrow().is_empty());
    }

    #[test]
    fn arc_31_done_unlanded_marks_and_reports_one_line() {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let steps = ClaimSteps::with_claim();
        done(&ws, &steps, &claim_request(&pane, Some("cannot rebase"))).unwrap();
        assert_eq!(&*steps.marked_unlanded.borrow(), &["cannot rebase"]);
        let reports = steps.reports.borrow();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].lines().count(), 1);
        assert!(reports[0].contains(" | UNLANDED: wt/sonnet-1-unit at abc1234 (2 commits ahead of main), worktree /repo/.worktrees/sonnet-1-unit: cannot rebase"));
    }

    #[test]
    fn arc_31_done_without_claims_is_unchanged() {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let steps = ClaimSteps::default();
        done(&ws, &steps, &claim_request(&pane, None)).unwrap();
        assert_eq!(&*steps.marked_done.borrow(), &["finished"]);
        assert_eq!(&*steps.reports.borrow(), &["[sonnet-1] DONE: finished"]);
    }

    #[test]
    fn w2_failed_report_leaves_the_claim_open_for_the_retry() {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let steps = ClaimSteps {
            fail_report: true,
            ..ClaimSteps::with_claim()
        };
        let error = done(&ws, &steps, &claim_request(&pane, Some("cannot rebase"))).unwrap_err();
        assert!(
            format!("{error:#}").contains("This pane stays open. The record is not done."),
            "{error:#}"
        );
        assert!(
            format!("{error:#}").ends_with("The cause: channel relay refused"),
            "{error:#}"
        );
        assert!(steps.marked_unlanded.borrow().is_empty());
        assert!(steps.marked_done.borrow().is_empty());
        assert_eq!(steps.report_failures.borrow().len(), 1);
        assert!(steps.report_failures.borrow()[0].contains("channel relay refused"));
        assert_eq!(ws.pane_ids(), vec![pane.clone()], "the pane stays open");

        let retry = ClaimSteps::with_claim();
        done(&ws, &retry, &claim_request(&pane, Some("cannot rebase"))).unwrap();
        assert_eq!(&*retry.reports.borrow(), &*steps.reports.borrow());
        assert_eq!(&*retry.marked_unlanded.borrow(), &["cannot rebase"]);
        assert_eq!(retry.marked_done.borrow().len(), 1);
        assert!(ws.pane_ids().is_empty(), "the retry closes the pane");
    }

    #[test]
    fn done_marks_the_record_before_the_push() {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let steps = ClaimSteps {
            push_misses: Some("the push budget ran out".into()),
            ..ClaimSteps::default()
        };
        done(&ws, &steps, &claim_request(&pane, None)).unwrap();
        assert_eq!(
            &*steps.order.borrow(),
            &["mark_done", "after_mark_done", "push", "unregister"]
        );
        assert_eq!(&*steps.queued.borrow(), &["the push budget ran out"]);
        assert!(ws.pane_ids().is_empty(), "the pane is closed");
    }

    #[test]
    fn done_pushes_between_the_record_and_the_close() {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let steps = ClaimSteps::default();
        done(&ws, &steps, &claim_request(&pane, None)).unwrap();
        assert_eq!(
            &*steps.order.borrow(),
            &["mark_done", "after_mark_done", "push", "unregister"]
        );

        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let silent = ClaimSteps::default();
        let req = DoneRequest {
            report_to: ReportTarget::None,
            ..claim_request(&pane, None)
        };
        done(&ws, &silent, &req).unwrap();
        assert_eq!(
            &*silent.order.borrow(),
            &["mark_done", "after_mark_done", "unregister"]
        );
    }

    #[test]
    fn done_stops_before_the_push_when_the_record_is_not_written() {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let steps = ClaimSteps {
            fail_mark_done: true,
            ..ClaimSteps::default()
        };
        let error = done(&ws, &steps, &claim_request(&pane, None)).unwrap_err();
        assert_eq!(error.to_string(), "the ledger is locked");
        assert_eq!(steps.reports.borrow().len(), 1, "the report is queued");
        assert_eq!(&*steps.order.borrow(), &["mark_done"], "no push, no close");
        assert_eq!(ws.pane_ids(), vec![pane], "the pane stays open");
    }

    #[test]
    fn done_does_not_push_a_report_that_failed() {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let steps = ClaimSteps {
            fail_report: true,
            ..ClaimSteps::default()
        };
        done(&ws, &steps, &claim_request(&pane, None)).unwrap_err();
        assert!(steps.order.borrow().is_empty(), "no mark, no push");
    }

    #[test]
    fn w2_done_retry_after_a_recorded_done_only_closes() {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let steps = ClaimSteps {
            recorded: true,
            ..ClaimSteps::default()
        };
        done(&ws, &steps, &claim_request(&pane, None)).unwrap();
        assert!(steps.reports.borrow().is_empty());
        assert!(steps.marked_done.borrow().is_empty());
        assert!(ws.pane_ids().is_empty(), "the pane is closed");
    }

    #[test]
    fn arc_31_done_refuses_when_claims_cannot_be_read() {
        let ws = FakeWorkspace::new();
        let steps = ClaimSteps {
            open: RefCell::new(Err("registry is unreadable".into())),
            ..ClaimSteps::default()
        };
        let error = done(&ws, &steps, &claim_request("p1", None)).unwrap_err();
        assert_eq!(error.to_string(), "registry is unreadable");
        assert!(steps.marked_done.borrow().is_empty());
        assert!(steps.reports.borrow().is_empty());
    }

    #[test]
    fn arc_31_done_reports_unregistered_worktrees() {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let steps = ClaimSteps {
            unregistered: RefCell::new(Ok(vec![
                "/repo/.worktrees/manual branch manual ahead 1 dirty 0".into(),
            ])),
            ..ClaimSteps::default()
        };
        done(&ws, &steps, &claim_request(&pane, None)).unwrap();
        assert!(steps.reports.borrow()[0]
            .contains(" | UNREGISTERED: /repo/.worktrees/manual branch manual ahead 1 dirty 0"));
    }

    fn report_brief(report_to: ReportTarget) -> Brief {
        Brief {
            schema: SCHEMA,
            role: "intake-auditor-1".into(),
            teammate: "intake-auditor".into(),
            agent: "claude".into(),
            model: "opus".into(),
            record_id: "r1".into(),
            session: SessionMode::Fresh(None),
            task: "t".into(),
            project_dir: "/p".into(),
            state_dir: None,
            claude_bin: None,
            codex_bin: None,
            resolved: None,
            persona: None,
            teammates_dir: None,
            workdir: None,
            bin_overrides: BinOverrides::default(),
            report_to,
            worker_id: None,
            ledger_db: None,
            controller: None,
            backend: Default::default(),
        }
    }

    #[test]
    fn a_report_request_maps_to_1_horch_command() {
        let text = || "x".to_string();
        assert_eq!(
            report_args(&report::Request::Progress { text: text() }),
            ["ledger", "progress", "x"]
        );
        assert_eq!(
            report_args(&report::Request::Tell {
                to: "orchestrator".into(),
                text: text()
            }),
            ["tell", "orchestrator", "x"]
        );
        assert_eq!(
            report_args(&report::Request::Done { text: text() }),
            ["done", "x"]
        );
        assert_eq!(
            report_target(&report_brief(ReportTarget::Orchestrator)).as_deref(),
            Some("orchestrator")
        );
        assert_eq!(report_target(&report_brief(ReportTarget::None)), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_parent_serves_the_report_socket_only_for_report() {
        let tmp = tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap();
        let mut ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
        ctx.paths.state_root = tmp.path().to_path_buf();
        let brief = report_brief(ReportTarget::Orchestrator);
        let env = vec![(
            "PATH".to_string(),
            tmp.path().to_string_lossy().into_owned(),
        )];
        let mut t = Teammate::default();
        assert!(start_report_server(&ctx, &brief, &t, "w9", &env)
            .unwrap()
            .is_none());

        t.horch_access = HorchAccess::Report;
        let server = start_report_server(&ctx, &brief, &t, "w9", &env)
            .unwrap()
            .unwrap();
        let path = report::socket_path(tmp.path(), "r1");
        assert_eq!(server.path(), path);
        let err = report::send(
            &path,
            &report::Request::Tell {
                to: "sonnet-1".into(),
                text: "x".into(),
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("only to orchestrator"), "{err}");
        let err = report::send(&path, &report::Request::Progress { text: "x".into() }).unwrap_err();
        assert!(err.to_string().contains("running horch"), "{err}");
        drop(server);
        assert!(!path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_report_pane_reads_only_the_spooled_messages_of_its_role() {
        let tmp = tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap();
        let mut ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
        ctx.paths.state_root = tmp.path().to_path_buf();
        let brief = report_brief(ReportTarget::Orchestrator);
        let t = Teammate {
            horch_access: HorchAccess::Report,
            ..Teammate::default()
        };
        let add = |workspace: &str, to: &str| {
            let dir = message::spool_dir(tmp.path(), workspace);
            let path = message::spool(&dir, workspace, "orchestrator", to, "long text").unwrap();
            path.file_name().unwrap().to_str().unwrap().to_string()
        };
        let mine = add("w9", &brief.role);
        let other = add("w9", "sonnet-9");
        let elsewhere = add("w8", &brief.role);
        let _server = start_report_server(&ctx, &brief, &t, "w9", &[])
            .unwrap()
            .unwrap();
        let socket = report::socket_path(tmp.path(), "r1");
        let read = |name: &str| {
            let name = name.to_string();
            report::send(&socket, &report::Request::Message { name })
        };

        assert_eq!(read(&mine).unwrap().as_deref(), Some("long text"));
        for name in [other, elsewhere, "../w8/x.md".into()] {
            assert!(read(&name).is_err(), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_parent_serves_the_broker_only_for_a_sandboxed_full_ledger_worker() {
        let tmp = tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap();
        let mut ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
        ctx.paths.state_root = tmp.path().join("state");
        ctx.paths.ledger_db = tmp.path().join("ledger.sqlite3");
        let socket = tmp.path().join("state-broker/r1.sock");
        let mut brief = report_brief(ReportTarget::Orchestrator);
        let mut t = Teammate {
            agent: HarnessKind::Claude,
            sandbox: Some(serde_json::Map::new()),
            ..Teammate::default()
        };
        assert!(start_broker(&ctx, &brief, &t, None).unwrap().is_none());

        let root = broker::worktree_root(&socket).unwrap();
        assert!(!root.exists());

        brief.worker_id = Some("w1".into());
        let pane = start_broker(&ctx, &brief, &t, None).unwrap().unwrap();
        assert_eq!(pane.0.path(), socket);
        assert!(root.is_dir());
        let reply = ask_broker(&socket, r#"{"verb": "land_rebase"}"#);
        assert!(reply.error.unwrap().contains("no worker w1"));
        let reply = ask_broker(&socket, r#"{"verb": "spawn"}"#);
        assert!(reply.error.unwrap().contains("not a broker request"));
        drop(pane);
        assert!(!socket.exists());
        assert!(!root.exists(), "an empty root is removed");

        t.sandbox = None;
        assert!(start_broker(&ctx, &brief, &t, None).unwrap().is_none());
        assert!(!root.exists());
    }

    #[cfg(unix)]
    fn broker_pane(tmp: &Path) -> (RuntimeContext, Brief, Teammate, PathBuf) {
        let mut ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
        ctx.paths.state_root = tmp.join("state");
        ctx.paths.ledger_db = tmp.join("ledger.sqlite3");
        let mut brief = report_brief(ReportTarget::Orchestrator);
        brief.worker_id = Some("w1".into());
        let teammate = Teammate {
            agent: HarnessKind::Claude,
            sandbox: Some(serde_json::Map::new()),
            ..Teammate::default()
        };
        let root = broker::worktree_root(&tmp.join("state-broker/r1.sock")).unwrap();
        (ctx, brief, teammate, root)
    }

    #[cfg(unix)]
    fn worker_with_a_task(ctx: &RuntimeContext, group: Option<&str>) -> (String, String) {
        use crate::taskledger::{model::Actor, runs, workers, Store};
        let mut store = Store::open(&ctx.paths.ledger_db).unwrap();
        let made = store.immediate(|tx| {
            let new = runs::NewRun {
                slug: "r1".into(),
                ..Default::default()
            };
            let run = runs::create(tx, Path::new("/repo"), &new)?;
            let task = tasks::NewTask {
                worktree_group: group.map(Into::into),
                own: vec!["src/a.rs".into()],
                ..tasks::NewTask::work("a", "a.md", "dev")
            };
            tasks::add(tx, &run, &task, Actor::Orchestrator)?;
            let new = workers::NewWorker {
                run_id: run.run_id.clone(),
                persona: "dev".into(),
                ..Default::default()
            };
            Ok((run.run_id, workers::insert(tx, &new)?))
        });
        made.unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_pane_opens_the_root_of_the_group_of_its_next_task_and_of_no_other() {
        for group in [Some("pair"), None] {
            let tmp = tempfile::tempdir().unwrap();
            let (ctx, mut brief, mut teammate, _) = broker_pane(tmp.path());
            let (run_id, worker) = worker_with_a_task(&ctx, group);
            brief.worker_id = Some(worker);
            let expected =
                group.and_then(|g| outside_root::of_group(&ctx.paths.state_root, &run_id, g));

            assert_eq!(group_worktrees(&ctx, &brief, &teammate), expected);

            teammate.sandbox = None;
            assert_eq!(group_worktrees(&ctx, &brief, &teammate), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_group_root_is_open_during_the_pane_and_stays_while_it_has_a_worktree() {
        let tmp = tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap();
        let (ctx, brief, teammate, _) = broker_pane(tmp.path());
        let root = outside_root::of_group(&ctx.paths.state_root, "run", "pair").unwrap();

        let pane = start_broker(&ctx, &brief, &teammate, Some(&root)).unwrap();
        assert!(root.is_dir());
        drop(pane);
        assert!(!root.exists());

        let pane = start_broker(&ctx, &brief, &teammate, Some(&root)).unwrap();
        std::fs::create_dir(root.join("G-pair")).unwrap();
        drop(pane);
        assert!(root.join("G-pair").is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn a_worktree_that_is_left_in_the_root_of_the_pane_is_kept() {
        let tmp = tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap();
        let (ctx, brief, teammate, root) = broker_pane(tmp.path());
        let pane = start_broker(&ctx, &brief, &teammate, None).unwrap();
        std::fs::create_dir(root.join("T1-left")).unwrap();

        drop(pane);

        assert!(root.join("T1-left").is_dir());
        assert!(start_broker(&ctx, &brief, &teammate, None)
            .unwrap()
            .is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_broker_does_not_start_with_a_worktree_root_that_is_a_symlink() {
        let tmp = tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap();
        let (ctx, brief, teammate, root) = broker_pane(tmp.path());
        std::fs::create_dir_all(root.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(tmp.path(), &root).unwrap();

        let error = start_broker(&ctx, &brief, &teammate, None).err().unwrap();

        assert!(error.to_string().contains("not a plain folder"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn only_a_worker_with_a_broker_reads_the_broker_rules() {
        let ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
        let mut brief = report_brief(ReportTarget::Orchestrator);
        let mut t = Teammate {
            agent: HarnessKind::Claude,
            sandbox: Some(serde_json::Map::new()),
            ..Teammate::default()
        };
        let rules = |brief: &Brief, t: &Teammate| add_broker_rules(&ctx, brief, t, "p".into());
        assert_eq!(rules(&brief, &t), "p");

        brief.worker_id = Some("w1".into());
        assert!(rules(&brief, &t).contains("horch ledger commit -m"));

        t.agent = HarnessKind::Antigravity;
        t.permission_mode = Some(crate::roster::PermissionMode::Auto);
        assert_eq!(rules(&brief, &t), "p");

        t.agent = HarnessKind::Claude;
        t.sandbox = None;
        assert_eq!(rules(&brief, &t), "p");
    }

    fn project_with_a_rust_file(root: &Path) -> PathBuf {
        let project = root.join("project");
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::write(project.join("src/a.rs"), "fn main() {}\n").unwrap();
        let git = Git::new("git");
        git.run(&project, &["init", "-q"]).unwrap();
        git.run(&project, &["add", "src/a.rs"]).unwrap();
        project
    }

    fn user_store_with_a_rust_rule(root: &Path) -> PathBuf {
        let store = root.join("rules");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(
            store.join("rust-a.md"),
            "---\nhorch-rule: 1\nid: rust-a\nlanguage: rust\npaths: [\"**/*.rs\"]\nstate: active\n---\n# Rule rust-a.\n\nBody.\n",
        )
        .unwrap();
        store
    }

    #[test]
    fn a_prompt_worker_without_a_ledger_row_gets_the_rules_block() {
        let tmp = tempfile::tempdir().unwrap();
        let project = project_with_a_rust_file(tmp.path());
        let store = user_store_with_a_rust_rule(tmp.path());
        let git = Git::new("git");

        let codex = Teammate {
            agent: HarnessKind::Codex,
            ..Teammate::default()
        };

        let delivered = rules_for_brief(&git, &store, &project, false, &codex)
            .unwrap()
            .unwrap();
        assert_eq!(delivered.rules, ["rust-a"]);
        assert!(delivered.text.starts_with("== Language rules =="));
        assert_eq!(
            rules_for_brief(&git, &store, &project, true, &codex).unwrap(),
            None
        );
    }

    #[test]
    fn a_claude_worker_gets_no_rules_block_in_its_brief() {
        let tmp = tempfile::tempdir().unwrap();
        let project = project_with_a_rust_file(tmp.path());
        let store = user_store_with_a_rust_rule(tmp.path());
        let claude = Teammate {
            agent: HarnessKind::Claude,
            ..Teammate::default()
        };

        let delivered = rules_for_brief(&Git::new("git"), &store, &project, false, &claude);

        assert_eq!(delivered.unwrap(), None);
    }

    #[cfg(unix)]
    fn ask_broker(socket: &Path, line: &str) -> broker::Reply {
        use std::io::{BufRead, BufReader, Write};
        let mut stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
        stream.write_all(format!("{line}\n").as_bytes()).unwrap();
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply).unwrap();
        serde_json::from_str(&reply).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_horch_command_of_the_parent_has_no_agent_socket() {
        let cmd = horch_command(&[]);
        for key in [report::ENV, broker::ENV] {
            let removed = cmd.get_envs().any(|(k, v)| k == key && v.is_none());
            assert!(removed, "{key}");
        }
    }

    #[test]
    fn arc_06_transport_env_applied_to_child() {
        let before = process_env();
        let tmp = tempfile::tempdir().unwrap();
        let mailbox = Mailbox::under(tmp.path(), "w9");
        let mut brief = Brief {
            schema: SCHEMA,
            role: "sonnet-1".into(),
            teammate: "sonnet".into(),
            agent: "claude".into(),
            model: "sonnet".into(),
            record_id: "r1".into(),
            session: SessionMode::Fresh(Some("s1".parse().unwrap())),
            task: "t".into(),
            project_dir: "/p".into(),
            state_dir: Some("/state".into()),
            claude_bin: None,
            codex_bin: None,
            resolved: None,
            persona: None,
            teammates_dir: Some("/roster".into()),
            workdir: None,
            bin_overrides: BinOverrides::default(),
            report_to: crate::execution::ReportTarget::Orchestrator,
            worker_id: None,
            ledger_db: None,
            controller: None,
            backend: Default::default(),
        };
        let mut env = MapEnv::new("/");
        for key in BinOverrides::VARS {
            env = env.with(key, &format!("/fake/{key}"));
        }
        brief.set_overrides(BinOverrides::from_env(&env));

        let mut ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with_exe("/opt/horch/bin/horch")
                .with("PATH", "/usr/bin")
                .with("ANTHROPIC_API_KEY", "must-not-leak"),
        )
        .unwrap();
        ctx.apply_overrides(&brief.overrides());
        let path = ctx.prepend_own_dir_to_path();

        let roster = Roster::builtin().unwrap();
        let mut teammate = roster.require("sonnet").unwrap().clone();
        teammate
            .env
            .insert("ANTHROPIC_API_KEY".into(), "from-the-teammate".into());
        let cmd = agent_command(
            &ctx,
            &teammate,
            Session::Fresh("s1"),
            "p",
            None,
            child_env(&mailbox, &brief, Path::new("/st"), path),
        )
        .unwrap();

        let envs: std::collections::BTreeMap<String, Option<String>> = cmd
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();
        for (key, value) in brief.transport_env() {
            assert_eq!(envs.get(&key), Some(&Some(value)), "{key}");
        }
        assert_eq!(envs["HORCH_WORKSPACE_ID"].as_deref(), Some("w9"));
        assert_eq!(
            envs["HORCH_HANDOFF"].as_deref(),
            Some("/st/handoffs/w9/sonnet-1-whats-next.md")
        );
        assert!(envs["PATH"]
            .as_deref()
            .unwrap()
            .starts_with("/opt/horch/bin"));
        assert_eq!(envs.get("ANTHROPIC_API_KEY"), Some(&None), "removed");
        assert_eq!(
            cmd.get_program(),
            std::ffi::OsStr::new("/fake/HORCH_CLAUDE_BIN")
        );
        assert_eq!(process_env(), before, "the test process env did not change");
    }

    struct ClosedElsewhere<'a> {
        ws: &'a FakeWorkspace,
        pane: String,
    }

    impl DoneSteps for ClosedElsewhere<'_> {
        fn mark_done(&self, _: &str, _: &str) -> Result<()> {
            Ok(())
        }
        fn queue_report(&self, _: &str) -> Result<()> {
            Ok(())
        }
        fn unregister(&self, _: &str, _: &str) {}
        fn settle(&self, _: &str) {
            if !self.pane.is_empty() {
                self.ws.pane_close(&self.pane).unwrap();
            }
        }
    }

    #[test]
    fn done_close_is_idempotent() {
        fn request(pane: &str) -> DoneRequest<'_> {
            DoneRequest {
                record_id: "r1",
                role: "candidate-A",
                pane,
                workspace: None,
                summary: "finished",
                report_to: ReportTarget::None,
                unlanded: None,
            }
        }
        fn one_pane() -> (FakeWorkspace, String) {
            let ws = FakeWorkspace::new();
            let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
            (ws, pane)
        }

        let (ws, pane) = one_pane();
        let steps = ClosedElsewhere {
            ws: &ws,
            pane: pane.clone(),
        };
        done(&ws, &steps, &request(&pane)).expect("the pane is gone, so it is closed");
        assert!(ws.pane_ids().is_empty());

        let (ws, pane) = one_pane();
        let steps = ClosedElsewhere {
            ws: &ws,
            pane: String::new(),
        };
        ws.fail_next("pane_close", "herdr is down");
        let err = done(&ws, &steps, &request(&pane)).unwrap_err();
        assert!(err.to_string().contains("herdr is down"), "{err}");
        assert_eq!(ws.pane_ids(), [pane]);
    }

    struct UnregisterFails {
        ran: RefCell<Vec<String>>,
    }

    impl DoneSteps for UnregisterFails {
        fn mark_done(&self, _: &str, _: &str) -> Result<()> {
            self.ran.borrow_mut().push("mark_done".into());
            Ok(())
        }
        fn queue_report(&self, _: &str) -> Result<()> {
            Ok(())
        }
        fn unregister(&self, _: &str, _: &str) {}
        fn try_unregister(&self, _: &str, role: &str) -> Result<()> {
            self.ran.borrow_mut().push(format!("unregister {role}"));
            bail!("removing /state/{role}.id failed; role '{role}' stays registered")
        }
        fn settle(&self, _: &str) {
            self.ran.borrow_mut().push("settle".into());
        }
    }

    #[test]
    fn done_closes_the_pane_when_unregister_fails() {
        let ws = FakeWorkspace::new();
        let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
        let steps = UnregisterFails {
            ran: RefCell::new(Vec::new()),
        };
        let request = DoneRequest {
            record_id: "r1",
            role: "sonnet-1",
            pane: &pane,
            workspace: None,
            summary: "finished",
            report_to: ReportTarget::None,
            unlanded: None,
        };

        done(&ws, &steps, &request).expect("a failed unregister does not fail done");

        assert!(ws.pane_ids().is_empty());
        assert_eq!(
            *steps.ran.borrow(),
            ["mark_done", "unregister sonnet-1", "settle"]
        );
    }

    struct HerdrDown<'a> {
        ws: &'a FakeWorkspace,
        pane: &'a str,
        close_pane: bool,
        at: Step,
        ran: std::cell::RefCell<Vec<String>>,
        failed: std::cell::RefCell<Vec<String>>,
    }

    impl HerdrDown<'_> {
        fn reach(&self, step: Step) {
            if step != self.at {
                return;
            }
            if self.close_pane {
                self.ws.pane_close(self.pane).unwrap();
            } else {
                self.ws.set_reachable(false);
            }
        }
    }

    impl DoneSteps for HerdrDown<'_> {
        fn mark_done(&self, _: &str, summary: &str) -> Result<()> {
            self.ran.borrow_mut().push(format!("mark_done {summary}"));
            self.reach(Step::PaneGet);
            Ok(())
        }
        fn queue_report(&self, _: &str) -> Result<()> {
            unreachable!("the request reports to nobody")
        }
        fn record_session(&self, workspace: &str, _: &str, _: &str) -> Result<()> {
            self.ran
                .borrow_mut()
                .push(format!("record_session {workspace}"));
            Ok(())
        }
        fn unregister(&self, workspace: &str, _: &str) {
            self.ran
                .borrow_mut()
                .push(format!("unregister {workspace}"));
        }
        fn settle(&self, workspace: &str) {
            self.ran.borrow_mut().push(format!("settle {workspace}"));
            self.reach(Step::Close);
        }
        fn close_failed(&self, pane: &str, _: &anyhow::Error) {
            self.failed.borrow_mut().push(pane.to_string());
        }
    }

    #[test]
    fn done_fails_when_herdr_is_unreachable_but_not_when_the_pane_is_gone() {
        for at in [Step::PaneGet, Step::Close] {
            for workspace in [Some("w1"), None] {
                for close_pane in [false, true] {
                    let ws = FakeWorkspace::new();
                    let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
                    let steps = HerdrDown {
                        ws: &ws,
                        pane: &pane,
                        close_pane,
                        at,
                        ran: Default::default(),
                        failed: Default::default(),
                    };
                    let req = DoneRequest {
                        record_id: "r1",
                        role: "candidate-A",
                        pane: &pane,
                        workspace,
                        summary: "finished",
                        report_to: ReportTarget::None,
                        unlanded: None,
                    };
                    let case = format!("{at:?}, {workspace:?}, close_pane {close_pane}");
                    let got = done(&ws, &steps, &req);
                    let failed = steps.failed.into_inner();
                    assert_eq!(failed.is_empty(), got.is_ok(), "{case}: {failed:?}");
                    let ran = steps.ran.into_inner();
                    assert_eq!(ran[0], "mark_done finished", "{case}");
                    let known = workspace.is_some() || at == Step::Close;
                    assert_eq!(ran.len(), if known { 4 } else { 1 }, "{case}: {ran:?}");
                    ws.set_reachable(true);
                    if close_pane {
                        got.unwrap_or_else(|e| panic!("{case}: {e:#}"));
                        assert!(ws.pane_ids().is_empty(), "{case}");
                    } else {
                        let err = got.expect_err(&case);
                        assert!(
                            format!("{err:#}").contains("herdr is unreachable"),
                            "{case}: {err:#}"
                        );
                        assert_eq!(ws.pane_ids(), std::slice::from_ref(&pane), "{case}");
                    }
                    assert!(
                        ws.calls().iter().any(|c| c.method == "server_reachable"),
                        "{case}"
                    );
                }
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Step {
        MarkDone,
        Report,
        PaneGet,
        RecordSession,
        Unregister,
        Settle,
        Close,
    }

    struct VanishBefore<'a> {
        ws: &'a FakeWorkspace,
        pane: &'a str,
        vanish: Step,
        ran: std::cell::RefCell<Vec<String>>,
    }

    impl VanishBefore<'_> {
        fn at(&self, step: Step) {
            if step == self.vanish {
                self.ws.pane_close(self.pane).unwrap();
            }
        }
    }

    impl DoneSteps for VanishBefore<'_> {
        fn mark_done(&self, _: &str, summary: &str) -> Result<()> {
            self.at(Step::MarkDone);
            self.ran.borrow_mut().push(format!("mark_done {summary}"));
            self.at(Step::Report);
            self.at(Step::PaneGet);
            Ok(())
        }
        fn queue_report(&self, _: &str) -> Result<()> {
            unreachable!("the request reports to nobody")
        }
        fn record_session(&self, workspace: &str, _: &str, _: &str) -> Result<()> {
            self.at(Step::RecordSession);
            self.ran
                .borrow_mut()
                .push(format!("record_session {workspace}"));
            Ok(())
        }
        fn unregister(&self, workspace: &str, _: &str) {
            self.at(Step::Unregister);
            self.ran
                .borrow_mut()
                .push(format!("unregister {workspace}"));
        }
        fn settle(&self, workspace: &str) {
            self.at(Step::Settle);
            self.ran.borrow_mut().push(format!("settle {workspace}"));
            self.at(Step::Close);
        }
    }

    #[test]
    fn done_succeeds_when_the_pane_vanishes_before_any_step() {
        use Step::*;
        for vanish in [
            MarkDone,
            Report,
            PaneGet,
            RecordSession,
            Unregister,
            Settle,
            Close,
        ] {
            for workspace in [Some("w1"), None] {
                let ws = FakeWorkspace::new();
                let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
                let steps = VanishBefore {
                    ws: &ws,
                    pane: &pane,
                    vanish,
                    ran: Default::default(),
                };
                let req = DoneRequest {
                    record_id: "r1",
                    role: "candidate-A",
                    pane: &pane,
                    workspace,
                    summary: "finished",
                    report_to: ReportTarget::None,
                    unlanded: None,
                };
                done(&ws, &steps, &req)
                    .unwrap_or_else(|e| panic!("vanish before {vanish:?}, {workspace:?}: {e:#}"));
                assert!(ws.pane_ids().is_empty(), "{vanish:?}");
                let ran = steps.ran.into_inner();
                assert_eq!(ran[0], "mark_done finished", "{vanish:?}");
                let known = workspace.is_some() || ![MarkDone, Report, PaneGet].contains(&vanish);
                let expected = if known { 4 } else { 1 };
                assert_eq!(ran.len(), expected, "{vanish:?}, {workspace:?}: {ran:?}");
            }
        }
    }

    mod startup_failure {
        use super::*;

        struct Steps<'a> {
            ws: &'a FakeWorkspace,
            pane: String,
            calls: Vec<&'static str>,
            fail_at: &'static str,
            startup_error: Option<String>,
            left_error: Option<String>,
            left_for: Option<Option<String>>,
        }

        impl Steps<'_> {
            fn brief() -> Brief {
                Brief {
                    schema: SCHEMA,
                    role: "sonnet-1".into(),
                    teammate: "sonnet".into(),
                    agent: "claude".into(),
                    model: "sonnet".into(),
                    record_id: "r1".into(),
                    session: SessionMode::Fresh(Some("s1".parse().unwrap())),
                    task: "t".into(),
                    project_dir: "/p".into(),
                    state_dir: None,
                    claude_bin: None,
                    codex_bin: None,
                    resolved: None,
                    persona: None,
                    teammates_dir: None,
                    workdir: None,
                    bin_overrides: BinOverrides::default(),
                    report_to: ReportTarget::Orchestrator,
                    worker_id: None,
                    ledger_db: None,
                    controller: None,
                    backend: Default::default(),
                }
            }
        }

        impl WorkerSteps for Steps<'_> {
            fn load_brief(&mut self) -> Result<Brief> {
                if self.fail_at == "load_brief" {
                    bail!("no brief at /tmp/m/sonnet-1.brief.json");
                }
                Ok(Self::brief())
            }
            fn enter_context(&mut self, _: &Brief) -> Result<()> {
                self.calls.push("enter_context");
                if self.fail_at == "enter_context" {
                    bail!("enter_context failed");
                }
                Ok(())
            }
            fn register(&mut self, _: &Brief) -> Result<()> {
                self.calls.push("register");
                Ok(())
            }
            fn set_running(&mut self, _: &Brief) -> Result<()> {
                self.calls.push("set_running");
                Ok(())
            }
            fn launch(&mut self, _: &Brief) -> Result<Option<i32>> {
                self.calls.push("launch");
                Ok(Some(0))
            }
            fn agent_exited(&mut self, _: &Brief, _: Option<i32>) -> Result<()> {
                self.calls.push("agent_exited");
                Ok(())
            }
            fn startup_failed(&mut self, _: &Brief, error: &str) -> Result<()> {
                self.calls.push("startup_failed");
                self.startup_error = Some(error.to_string());
                Ok(())
            }
            fn close_pane(&mut self) -> Result<()> {
                self.calls.push("close_pane");
                self.ws.pane_close(&self.pane)
            }
            fn leave_startup_error(&mut self, error: &str, brief: Option<&Brief>) -> Result<()> {
                self.calls.push("leave_startup_error");
                self.left_error = Some(error.to_string());
                self.left_for = Some(brief.map(|b| b.record_id.clone()));
                Ok(())
            }
        }

        fn steps<'a>(ws: &'a FakeWorkspace, fail_at: &'static str) -> Steps<'a> {
            let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
            Steps {
                ws,
                pane,
                calls: Vec::new(),
                fail_at,
                startup_error: None,
                left_error: None,
                left_for: None,
            }
        }

        #[test]
        fn closes_the_pane_after_it_records_the_failure() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "enter_context");
            let e = run_worker(&mut steps).unwrap_err();
            assert_eq!(e.to_string(), "enter_context failed");
            assert_eq!(
                steps.calls,
                [
                    "enter_context",
                    "startup_failed",
                    "agent_exited",
                    "leave_startup_error",
                    "close_pane"
                ]
            );
            assert!(ws.pane_ids().is_empty(), "the pane is closed");
            assert_eq!(steps.left_error.as_deref(), Some("enter_context failed"));
            assert_eq!(steps.left_for, Some(Some("r1".to_string())));
        }

        #[test]
        fn a_missing_brief_leaves_its_error_for_the_spawner() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "load_brief");
            let e = run_worker(&mut steps).unwrap_err();
            assert_eq!(steps.calls, ["leave_startup_error"]);
            assert_eq!(steps.left_for, Some(None), "no brief, no record key");
            assert_eq!(steps.left_error, Some(format!("{e:#}")));
            assert!(steps.left_error.unwrap().starts_with("no brief at "));
        }

        struct Flow {
            calls: Vec<String>,
            launch: Result<Option<i32>, &'static str>,
            running_fails: bool,
        }

        impl WorkerSteps for Flow {
            fn load_brief(&mut self) -> Result<Brief> {
                Ok(Steps::brief())
            }
            fn enter_context(&mut self, _: &Brief) -> Result<()> {
                Ok(())
            }
            fn register(&mut self, _: &Brief) -> Result<()> {
                Ok(())
            }
            fn set_running(&mut self, _: &Brief) -> Result<()> {
                self.calls.push("set_running".into());
                if self.running_fails {
                    bail!("ledger is read-only");
                }
                Ok(())
            }
            fn launch(&mut self, _: &Brief) -> Result<Option<i32>> {
                self.calls.push("launch".into());
                self.launch.map_err(|e| anyhow::anyhow!(e))
            }
            fn agent_exited(&mut self, _: &Brief, code: Option<i32>) -> Result<()> {
                self.calls.push(format!("agent_exited({code:?})"));
                bail!("exit not recorded")
            }
        }

        #[test]
        fn a_failed_ledger_write_does_not_stop_the_worker() {
            let mut flow = Flow {
                calls: Vec::new(),
                launch: Ok(Some(3)),
                running_fails: true,
            };
            assert_eq!(run_worker(&mut flow).unwrap(), 3);
            assert_eq!(
                flow.calls,
                ["set_running", "launch", "agent_exited(Some(3))"]
            );
        }

        #[test]
        fn a_signal_exit_is_code_1() {
            let mut flow = Flow {
                calls: Vec::new(),
                launch: Ok(None),
                running_fails: false,
            };
            assert_eq!(run_worker(&mut flow).unwrap(), 1);
            assert_eq!(flow.calls.last().unwrap(), "agent_exited(None)");
        }

        #[test]
        fn a_failed_launch_records_the_exit_and_returns_its_error() {
            let mut flow = Flow {
                calls: Vec::new(),
                launch: Err("no such harness"),
                running_fails: false,
            };
            let e = run_worker(&mut flow).unwrap_err();
            assert_eq!(e.to_string(), "no such harness");
            assert_eq!(flow.calls, ["set_running", "launch", "agent_exited(None)"]);
        }

        const KEY: StartupKey<'static> = StartupKey::Record("e1");

        #[test]
        fn a_startup_error_is_read_once_then_deleted() {
            let tmp = tempfile::tempdir().unwrap();
            let since = std::time::SystemTime::now() - Duration::from_secs(1);
            write_startup_error(tmp.path(), KEY, "no brief\n").unwrap();
            let path = startup_error_path(tmp.path(), KEY).unwrap();
            assert!(path.is_file());
            assert_eq!(
                take_startup_error(tmp.path(), KEY, since).as_deref(),
                Some("no brief")
            );
            assert!(!path.exists(), "the file is deleted after it is read");
            assert_eq!(take_startup_error(tmp.path(), KEY, since), None);
        }

        #[test]
        fn a_stale_startup_error_is_deleted_and_ignored() {
            let tmp = tempfile::tempdir().unwrap();
            write_startup_error(tmp.path(), KEY, "old").unwrap();
            let later = std::time::SystemTime::now() + Duration::from_secs(60);
            assert_eq!(take_startup_error(tmp.path(), KEY, later), None);
            assert!(!startup_error_path(tmp.path(), KEY).unwrap().exists());
        }

        fn write_startup_error_at(dir: &Path, at: SystemTime) {
            write_startup_error(dir, KEY, "boom").unwrap();
            let path = startup_error_path(dir, KEY).unwrap();
            let file = std::fs::File::options().write(true).open(path).unwrap();
            file.set_modified(at).unwrap();
        }

        #[test]
        fn a_startup_error_in_the_spawns_second_counts() {
            let tmp = tempfile::tempdir().unwrap();
            let second = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
            write_startup_error_at(tmp.path(), second);
            let since = second + Duration::from_millis(900);
            assert_eq!(
                take_startup_error(tmp.path(), KEY, since).as_deref(),
                Some("boom")
            );
        }

        #[test]
        fn a_startup_error_from_the_second_before_is_stale() {
            let tmp = tempfile::tempdir().unwrap();
            let second = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
            write_startup_error_at(tmp.path(), second - Duration::from_millis(1));
            let since = second + Duration::from_millis(900);
            assert_eq!(take_startup_error(tmp.path(), KEY, since), None);
            assert!(!startup_error_path(tmp.path(), KEY).unwrap().exists());
        }

        #[test]
        fn a_key_that_is_a_path_writes_no_startup_error() {
            let tmp = tempfile::tempdir().unwrap();
            for key in [
                StartupKey::Record("../x"),
                StartupKey::Record(""),
                StartupKey::Pane("w1:../x"),
                StartupKey::Pane(""),
            ] {
                assert!(startup_error_path(tmp.path(), key).is_none(), "{key:?}");
                assert!(write_startup_error(tmp.path(), key, "e").is_err());
            }
            assert!(!tmp.path().join("x.txt").exists());
        }

        #[test]
        fn a_startup_key_names_its_file_by_its_kind() {
            for (key, want) in [
                (StartupKey::Record("e1"), Some("record-e1.txt")),
                (StartupKey::Record("Rec_a-9"), Some("record-Rec_a-9.txt")),
                (StartupKey::Pane("w1:p2"), Some("pane-w1_p2.txt")),
                (StartupKey::Pane("w-1:p_2"), Some("pane-w-1_p_2.txt")),
                (StartupKey::Pane("a:b:c"), Some("pane-a_b_c.txt")),
                (StartupKey::Pane(":"), Some("pane-_.txt")),
                (StartupKey::Record(""), None),
                (StartupKey::Record("w1:p2"), None),
                (StartupKey::Record("a.b"), None),
                (StartupKey::Record("a b"), None),
                (StartupKey::Record("é"), None),
                (StartupKey::Record("a/b"), None),
                (StartupKey::Record("a\\b"), None),
                (StartupKey::Pane(""), None),
                (StartupKey::Pane("w1:p2.json"), None),
                (StartupKey::Pane("w1:p 2"), None),
                (StartupKey::Pane("w1:é"), None),
                (StartupKey::Pane("w1/2:p"), None),
            ] {
                assert_eq!(key.file_name().as_deref(), want, "{key:?}");
            }
        }

        #[test]
        fn an_error_reaches_only_the_wait_of_its_record() {
            let tmp = tempfile::tempdir().unwrap();
            let since = std::time::SystemTime::now() - Duration::from_secs(1);
            let poll = Duration::from_millis(5);
            let short = Duration::from_millis(30);
            let a = [StartupKey::Record("rec-a"), StartupKey::Pane("wA:p2")];
            let b = [StartupKey::Record("rec-b"), StartupKey::Pane("wB:p2")];
            write_startup_error(tmp.path(), StartupKey::Record("rec-b"), "B failed").unwrap();
            assert_eq!(
                await_worker(tmp.path(), &a, since, short, poll, &mut || false),
                WorkerStart::Waiting,
                "A does not take B's error"
            );
            assert_eq!(
                await_worker(tmp.path(), &b, since, short, poll, &mut || false),
                WorkerStart::Failed("B failed".into())
            );

            let no_brief = StartupKey::Pane("wA:p2");
            write_startup_error(tmp.path(), no_brief, "A has no brief").unwrap();
            assert_eq!(
                await_worker(tmp.path(), &b, since, short, poll, &mut || false),
                WorkerStart::Waiting
            );
            assert_eq!(
                await_worker(tmp.path(), &a, since, short, poll, &mut || false),
                WorkerStart::Failed("A has no brief".into())
            );
        }

        #[test]
        fn await_worker_returns_the_first_of_error_registration_and_timeout() {
            let tmp = tempfile::tempdir().unwrap();
            let since = std::time::SystemTime::now() - Duration::from_secs(1);
            let poll = Duration::from_millis(5);
            let long = Duration::from_secs(30);
            assert_eq!(
                await_worker(tmp.path(), &[KEY], since, long, poll, &mut || true),
                WorkerStart::Registered
            );
            assert_eq!(
                await_worker(
                    tmp.path(),
                    &[KEY],
                    since,
                    Duration::from_millis(30),
                    poll,
                    &mut || false
                ),
                WorkerStart::Waiting
            );
            let mut polls = 0;
            let start = await_worker(tmp.path(), &[KEY], since, long, poll, &mut || {
                polls += 1;
                if polls == 3 {
                    write_startup_error(tmp.path(), KEY, "boom").unwrap();
                }
                false
            });
            assert_eq!(start, WorkerStart::Failed("boom".into()));
            assert!(!startup_error_path(tmp.path(), KEY).unwrap().exists());
        }

        #[test]
        fn records_the_startup_error_text_before_the_pane_closes() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "enter_context");
            let e = run_worker(&mut steps).unwrap_err();
            assert_eq!(
                steps.startup_error.as_deref(),
                Some(format!("{e:#}").as_str())
            );
            assert_eq!(steps.startup_error.as_deref(), Some("enter_context failed"));
        }

        #[test]
        fn horch_sessions_shows_the_startup_error() {
            let tmp = tempfile::tempdir().unwrap();
            let ledger = crate::execution::records::SessionLedger::for_project(tmp.path(), "/p");
            ledger
                .add(crate::execution::records::NewRecord {
                    record_id: "r1",
                    agent: "claude",
                    tier: "sonnet",
                    model: "sonnet",
                    role: "sonnet-1",
                    session_id: None,
                    task: "t",
                    phase: None,
                })
                .unwrap();
            let store = ExecutionStore::for_project(tmp.path(), "/p");
            record_startup_failure(&store, "r1", "project dir '/p' is missing").unwrap();
            let r = store.get("r1").unwrap();
            let h = r.history.last().unwrap();
            assert_eq!(h.event, EVENT_STARTUP_FAILED);
            assert_eq!(h.text, "project dir '/p' is missing");
            let out = ledger.render().unwrap();
            assert!(
                out.contains("  startup-failed @ ")
                    && out.contains(": project dir '/p' is missing\n"),
                "{out}"
            );
        }

        #[test]
        fn a_close_failure_does_not_hide_the_startup_error() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "enter_context");
            ws.fail_next("pane_close", "herdr is down");
            let e = run_worker(&mut steps).unwrap_err();
            assert_eq!(e.to_string(), "enter_context failed");
            assert_eq!(steps.calls.last(), Some(&"close_pane"));
            assert_eq!(
                ws.pane_ids().len(),
                1,
                "the pane stays when the close fails"
            );
        }

        #[test]
        fn pane_worker_records_a_startup_failure_in_the_briefs_ledger() {
            let tmp = tempfile::tempdir().unwrap();
            let state = tmp.path().join("state");
            let project = tmp.path().join("missing");
            let project_text = project.to_string_lossy().into_owned();
            let ledger =
                crate::execution::records::SessionLedger::for_project(&state, &project_text);
            ledger
                .add(crate::execution::records::NewRecord {
                    record_id: "r1",
                    agent: "claude",
                    tier: "sonnet",
                    model: "sonnet",
                    role: "sonnet-1",
                    session_id: None,
                    task: "t",
                    phase: None,
                })
                .unwrap();
            let home = tmp.path().join("home");
            let mut ctx = RuntimeContext::from_env(&MapEnv::new(&home)).unwrap();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let mut worker = PaneWorker::new(&mut ctx, "sonnet-1", &enter_dir);
            let mut brief = Steps::brief();
            brief.project_dir = project_text.clone();
            brief.state_dir = Some(state.to_string_lossy().into_owned());

            let e = worker.enter_context(&brief).unwrap_err();
            worker.startup_failed(&brief, &format!("{e:#}")).unwrap();
            worker.agent_exited(&brief, None).unwrap();

            let r = ExecutionStore::for_project(&state, &project_text)
                .get("r1")
                .unwrap();
            let h = r.history.last().unwrap();
            assert_eq!(h.event, EVENT_STARTUP_FAILED);
            assert_eq!(h.text, format!("project dir '{project_text}' is missing"));
            assert!(
                !r.execution_status().is_live(),
                "{:?}",
                r.execution_status()
            );
        }

        #[test]
        fn a_worker_that_starts_keeps_its_pane() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "none");
            assert_eq!(run_worker(&mut steps).unwrap(), 0);
            assert!(!steps.calls.contains(&"close_pane"));
            assert_eq!(ws.pane_ids().len(), 1);
        }

        #[test]
        fn trf_39_a_worker_cannot_register_the_orchestrator_role() {
            let tmp = tempfile::tempdir().unwrap();
            let mut ctx = RuntimeContext::from_env(
                &MapEnv::new(tmp.path())
                    .with(
                        "HORCH_STATE_DIR",
                        tmp.path().join("state").to_str().unwrap(),
                    )
                    .with("HORCH_HERDR_BIN", "/nonexistent/herdr"),
            )
            .unwrap();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let mut worker = PaneWorker::new(&mut ctx, "orchestrator", &enter_dir);
            let e = format!("{:#}", worker.register(&Steps::brief()).unwrap_err());
            assert_eq!(
                e,
                "a worker cannot register the role orchestrator: only horch fleet takes it"
            );
            assert!(!tmp.path().join("state").exists(), "no mailbox is written");
        }
    }

    #[test]
    fn a_worker_loaded_from_a_written_brief_has_its_persona() {
        let tmp = tempfile::tempdir().unwrap();
        let roster = Roster::builtin().unwrap();
        let original = roster.require("codex-luna").unwrap().clone();
        assert!(!original.persona.is_empty());
        let brief = Brief {
            schema: SCHEMA,
            role: "codex-1".into(),
            teammate: original.name.clone(),
            agent: "codex".into(),
            model: "test".into(),
            record_id: "r1".into(),
            session: SessionMode::Fresh(None),
            task: "t".into(),
            project_dir: tmp.path().to_string_lossy().into_owned(),
            state_dir: None,
            claude_bin: None,
            codex_bin: None,
            resolved: Some(original.clone()),
            persona: Some(original.persona.clone()),
            teammates_dir: None,
            workdir: None,
            bin_overrides: BinOverrides::default(),
            report_to: ReportTarget::Orchestrator,
            worker_id: None,
            ledger_db: None,
            controller: None,
            backend: Default::default(),
        };
        let mailbox = Mailbox::under(tmp.path(), "w1");
        mailbox.write_brief(&brief).unwrap();
        let loaded = mailbox.read_brief("codex-1").unwrap();
        assert!(loaded.resolved.as_ref().unwrap().persona.is_empty());
        let mut ctx = RuntimeContext::from_env(&MapEnv::new(tmp.path())).unwrap();
        let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
        let worker = PaneWorker::new(&mut ctx, "codex-1", &enter_dir);
        let (_, teammate) = worker.load_roster(&loaded).unwrap();
        assert!(!teammate.persona.is_empty());
        assert_eq!(teammate.persona, original.persona);
    }

    fn worker_persona_from_brief(persona: Option<&str>) -> String {
        let tmp = tempfile::tempdir().unwrap();
        let roster = Roster::builtin().unwrap();
        let original = roster.require("codex-luna").unwrap();
        let mut brief = report_brief(ReportTarget::Orchestrator);
        brief.role = "codex-1".into();
        brief.teammate = original.name.clone();
        brief.project_dir = tmp.path().to_string_lossy().into_owned();
        brief.resolved = Some(original.clone());
        brief.persona = persona.map(str::to_owned);
        let mailbox = Mailbox::under(tmp.path(), "w1");
        mailbox.write_brief(&brief).unwrap();
        let loaded = mailbox.read_brief("codex-1").unwrap();
        let mut ctx = RuntimeContext::from_env(&MapEnv::new(tmp.path())).unwrap();
        let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
        let worker = PaneWorker::new(&mut ctx, "codex-1", &enter_dir);
        let (_, teammate) = worker.load_roster(&loaded).unwrap();
        teammate.persona
    }

    #[test]
    fn written_brief_persona_takes_precedence_over_the_roster() {
        let selected = "Persona selected at spawn.";
        assert_eq!(worker_persona_from_brief(Some(selected)), selected);
    }

    #[test]
    fn written_brief_persona_preserves_an_empty_string() {
        assert_eq!(worker_persona_from_brief(Some("")), "");
    }

    #[test]
    fn written_brief_persona_falls_back_when_absent() {
        let roster = Roster::builtin().unwrap();
        let original = roster.require("codex-luna").unwrap();
        assert!(!original.persona.is_empty());
        assert_eq!(worker_persona_from_brief(None), original.persona);
    }

    #[test]
    fn a_teammate_from_the_brief_gets_its_persona_back() {
        let roster = Roster::builtin().unwrap();
        let original = roster.require("codex-luna").unwrap().clone();
        assert!(!original.persona.is_empty());
        let json = serde_json::to_string(&original).unwrap();
        let from_brief: Teammate = serde_json::from_str(&json).unwrap();
        assert!(
            from_brief.persona.is_empty(),
            "the brief does not carry the persona"
        );
        assert_eq!(with_persona(from_brief, &roster).persona, original.persona);
    }

    #[test]
    fn a_persona_that_the_brief_carries_is_kept() {
        let roster = Roster::builtin().unwrap();
        let mut teammate = roster.require("codex-luna").unwrap().clone();
        teammate.persona = "Kept as it is.".into();
        assert_eq!(with_persona(teammate, &roster).persona, "Kept as it is.");
    }

    mod brief_readers {
        use super::*;
        use crate::runtime::Backend;
        use std::cell::RefCell;

        struct WorkerPane {
            tmp: tempfile::TempDir,
            project: PathBuf,
            env: MapEnv,
        }

        impl WorkerPane {
            fn new() -> WorkerPane {
                let tmp = tempfile::tempdir().unwrap();
                let project = tmp.path().join("project");
                std::fs::create_dir_all(&project).unwrap();
                let env = MapEnv::new(tmp.path())
                    .with(
                        "HORCH_STATE_DIR",
                        &tmp.path().join("own-state").to_string_lossy(),
                    )
                    .with("PATH", &tmp.path().join("no-bin").to_string_lossy())
                    .with_exe("/opt/horch/bin/horch");
                WorkerPane { tmp, project, env }
            }

            fn path(&self, name: &str) -> PathBuf {
                self.tmp.path().join(name)
            }

            fn text(&self, name: &str) -> String {
                self.path(name).to_string_lossy().into_owned()
            }

            fn ctx(&self) -> RuntimeContext {
                RuntimeContext::from_env(&self.env).unwrap()
            }

            fn brief(&self) -> Brief {
                let mut brief = report_brief(ReportTarget::Orchestrator);
                brief.role = "sonnet-1".into();
                brief.teammate = "sonnet".into();
                brief.project_dir = self.project.to_string_lossy().into_owned();
                brief
            }
        }

        fn failed<'a>(rows: &[(&'a str, bool)]) -> Vec<&'a str> {
            rows.iter().filter(|(_, ok)| !ok).map(|(f, _)| *f).collect()
        }

        #[test]
        fn mut_02_entering_the_context_applies_each_field_of_the_brief() {
            let pane = WorkerPane::new();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let entered = |brief: &Brief| {
                let mut ctx = pane.ctx();
                let mut worker = PaneWorker::new(&mut ctx, "sonnet-1", &enter_dir);
                worker.enter_context(brief).unwrap();
                let ledger = worker.ledger.clone();
                drop(worker);
                (ctx, ledger)
            };
            let mut brief = pane.brief();
            let (plain, plain_ledger) = entered(&brief);
            brief.state_dir = Some(pane.text("brief-state"));
            brief.ledger_db = Some(pane.text("brief-ledger.sqlite3"));
            brief.worker_id = Some("w-9".into());
            brief.backend = Backend::Hc;
            brief.claude_bin = Some("/side/claude".into());
            brief.codex_bin = Some("/side/codex".into());
            brief.bin_overrides = BinOverrides {
                pi: Some("/map/pi".into()),
                ..BinOverrides::default()
            };
            let (set, set_ledger) = entered(&brief);

            let state = pane.path("brief-state");
            let ledger = pane.path("brief-ledger.sqlite3");
            let rows = [
                (
                    "state_dir",
                    plain.paths.state_root != state && set.paths.state_root == state,
                ),
                (
                    "ledger_db",
                    plain.paths.ledger_db != ledger && set.paths.ledger_db == ledger,
                ),
                (
                    "worker_id",
                    plain_ledger.is_none() && set_ledger == Some((ledger.clone(), "w-9".into())),
                ),
                (
                    "backend",
                    plain.herdr.backend == Backend::Herdr && set.herdr.backend == Backend::Hc,
                ),
                (
                    "claude_bin",
                    plain.bins.harness.claude != Path::new("/side/claude")
                        && set.bins.harness.claude == Path::new("/side/claude"),
                ),
                (
                    "codex_bin",
                    plain.bins.harness.codex != Path::new("/side/codex")
                        && set.bins.harness.codex == Path::new("/side/codex"),
                ),
                (
                    "bin_overrides",
                    plain.bins.harness.pi != Path::new("/map/pi")
                        && set.bins.harness.pi == Path::new("/map/pi"),
                ),
            ];
            let wrong = failed(&rows);
            assert!(wrong.is_empty(), "not applied from the brief: {wrong:?}");
        }

        #[test]
        fn mut_02_the_roster_of_the_worker_comes_from_the_briefs_teammates_dir() {
            let pane = WorkerPane::new();
            let dir = pane.path("brief-roster");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("custom-x.md"),
                "---\nname: custom-x\nbrief_description: From the brief roster\nagent: claude\nmodel: sonnet\n---\nbody\n",
            )
            .unwrap();
            let mut ctx = pane.ctx();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let worker = PaneWorker::new(&mut ctx, "custom-x-1", &enter_dir);
            let mut brief = pane.brief();
            brief.teammate = "custom-x".into();

            let err = worker.load_roster(&brief).err().unwrap();
            assert!(
                err.to_string().contains("unknown teammate 'custom-x'"),
                "{err}"
            );

            brief.teammates_dir = Some(dir.to_string_lossy().into_owned());
            let (roster, teammate) = worker.load_roster(&brief).unwrap();
            assert_eq!(teammate.brief_description, "From the brief roster");
            assert_eq!(roster.sources, vec![dir]);
        }

        #[test]
        fn mut_11_the_resolved_teammate_of_the_brief_wins_over_the_roster_entry() {
            let pane = WorkerPane::new();
            let mut ctx = pane.ctx();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let worker = PaneWorker::new(&mut ctx, "sonnet-1", &enter_dir);
            let roster_entry = Roster::builtin()
                .unwrap()
                .require("sonnet")
                .unwrap()
                .clone();
            let mut resolved = roster_entry.clone();
            resolved.model = Some("model-from-the-brief".into());
            resolved.brief_description = "resolved at spawn".into();
            resolved.spawn_only = vec!["intake-*".into()];
            assert_ne!(resolved, roster_entry);
            let mut brief = pane.brief();

            brief.resolved = Some(resolved.clone());
            let (_, got) = worker.load_roster(&brief).unwrap();
            assert_eq!(got, resolved, "a brief with a resolved teammate");

            brief.resolved = None;
            let (_, got) = worker.load_roster(&brief).unwrap();
            assert_eq!(got, roster_entry, "a brief without one");
        }

        #[test]
        fn mut_02_the_worker_enters_the_briefs_workdir() {
            let pane = WorkerPane::new();
            let entered: RefCell<Vec<PathBuf>> = RefCell::new(Vec::new());
            let enter_dir = |dir: &Path| -> Result<()> {
                entered.borrow_mut().push(dir.to_path_buf());
                Ok(())
            };
            let launched = |brief: &Brief| {
                entered.borrow_mut().clear();
                let mut ctx = pane.ctx();
                let mut worker = PaneWorker::new(&mut ctx, "smoke-1", &enter_dir);
                worker.mailbox = Some(Mailbox::under(pane.path("mail"), "w9"));
                worker.path = Some(pane.path("no-bin").into_os_string());
                let err = worker.launch(brief).err().unwrap();
                assert!(format!("{err:#}").contains("horch"), "{err:#}");
                entered.borrow().clone()
            };
            let mut brief = pane.brief();
            brief.resolved = Some(Teammate {
                name: "smoke".into(),
                agent: HarnessKind::None,
                ..Teammate::default()
            });
            assert_eq!(launched(&brief), Vec::<PathBuf>::new());
            brief.workdir = Some(pane.text("wt"));
            assert_eq!(launched(&brief), vec![pane.path("wt")]);
        }

        #[cfg(unix)]
        #[test]
        fn mut_02_only_a_brief_that_reports_to_the_orchestrator_tells_it_of_an_early_exit() {
            use std::os::unix::fs::PermissionsExt;
            let pane = WorkerPane::new();
            let bin = pane.path("bin");
            std::fs::create_dir_all(&bin).unwrap();
            let fake = bin.join("horch");
            std::fs::write(
                &fake,
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"${0%/*}/calls\"\n",
            )
            .unwrap();
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
            let calls = bin.join("calls");
            let state = pane.path("brief-state");
            let project = pane.project.to_string_lossy().into_owned();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let exited = |report_to: ReportTarget, record_id: &str| {
                crate::execution::records::SessionLedger::for_project(&state, &project)
                    .add(crate::execution::records::NewRecord {
                        record_id,
                        agent: "claude",
                        tier: "sonnet",
                        model: "sonnet",
                        role: "sonnet-1",
                        session_id: None,
                        task: "t",
                        phase: None,
                    })
                    .unwrap();
                let mut brief = pane.brief();
                brief.record_id = record_id.into();
                brief.report_to = report_to;
                brief.state_dir = Some(state.to_string_lossy().into_owned());
                let mut ctx = pane.ctx();
                let mut worker = PaneWorker::new(&mut ctx, "sonnet-1", &enter_dir);
                worker.enter_context(&brief).unwrap();
                worker.mailbox = Some(Mailbox::under(pane.path("mail"), "w9"));
                worker.path = Some(bin.clone().into_os_string());
                worker.launched = true;
                worker.agent_exited(&brief, Some(3)).unwrap();
                std::fs::read_to_string(&calls).unwrap_or_default()
            };

            assert_eq!(exited(ReportTarget::None, "r1"), "", "report_to none");
            let told = exited(ReportTarget::Orchestrator, "r2");
            assert!(
                told.starts_with(
                    "tell orchestrator [sonnet-1] BLOCKED: My agent exited with code 3"
                ),
                "{told}"
            );
        }

        #[cfg(unix)]
        fn recording_horch(pane: &WorkerPane) -> (PathBuf, PathBuf) {
            use std::os::unix::fs::PermissionsExt;
            let bin = pane.path("bin");
            std::fs::create_dir_all(&bin).unwrap();
            let fake = bin.join("horch");
            std::fs::write(
                &fake,
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"${0%/*}/calls\"\n",
            )
            .unwrap();
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
            let calls = bin.join("calls");
            (bin, calls)
        }

        #[cfg(unix)]
        fn ledger_worker(db: &Path, status: &str) -> String {
            use crate::taskledger::{runs, workers};
            let mut store = crate::taskledger::Store::open(db).unwrap();
            store
                .immediate(|tx| {
                    let run = runs::create(
                        tx,
                        Path::new("/r"),
                        &runs::NewRun {
                            slug: "s".into(),
                            ..Default::default()
                        },
                    )?;
                    let id = workers::insert(
                        tx,
                        &workers::NewWorker {
                            run_id: run.run_id,
                            persona: "sonnet".into(),
                            role: Some("sonnet-1".into()),
                            ..Default::default()
                        },
                    )?;
                    tx.execute(
                        "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                        rusqlite::params![id, status],
                    )?;
                    Ok(id)
                })
                .unwrap()
        }

        #[cfg(unix)]
        fn exit_with_ledger_status(
            status: &str,
        ) -> (String, crate::execution::legacy::LedgerRecordV1) {
            let pane = WorkerPane::new();
            let (bin, calls) = recording_horch(&pane);
            let state = pane.path("brief-state");
            let project = pane.project.to_string_lossy().into_owned();
            crate::execution::records::SessionLedger::for_project(&state, &project)
                .add(crate::execution::records::NewRecord {
                    record_id: "r1",
                    agent: "claude",
                    tier: "sonnet",
                    model: "sonnet",
                    role: "sonnet-1",
                    session_id: None,
                    task: "t",
                    phase: None,
                })
                .unwrap();
            let db = pane.path("ledger.sqlite3");
            let id = ledger_worker(&db, status);
            let mut brief = pane.brief();
            brief.record_id = "r1".into();
            brief.state_dir = Some(state.to_string_lossy().into_owned());
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let mut ctx = pane.ctx();
            let mut worker = PaneWorker::new(&mut ctx, "sonnet-1", &enter_dir);
            worker.enter_context(&brief).unwrap();
            worker.mailbox = Some(Mailbox::under(pane.path("mail"), "w9"));
            worker.path = Some(bin.into_os_string());
            worker.ledger = Some((db, id));
            worker.launched = true;
            worker.agent_exited(&brief, Some(0)).unwrap();
            let record = ExecutionStore::for_project(&state, &project)
                .get("r1")
                .unwrap();
            (std::fs::read_to_string(&calls).unwrap_or_default(), record)
        }

        #[cfg(unix)]
        #[test]
        fn fu_a26_an_agent_that_exits_after_ledger_done_tells_nothing() {
            let (told, record) = exit_with_ledger_status("done");
            assert_eq!(told, "");
            assert!(
                record.history.iter().all(|h| h.event != EVENT_EXITED),
                "{:?}",
                record.history
            );
        }

        #[cfg(unix)]
        #[test]
        fn fu_a26_an_agent_that_exits_before_ledger_done_still_tells() {
            let (told, _) = exit_with_ledger_status("incomplete");
            assert!(
                told.starts_with(
                    "tell orchestrator [sonnet-1] BLOCKED: My agent exited with code 0"
                ),
                "{told}"
            );
        }

        #[test]
        fn mut_02_the_report_target_follows_the_controller_and_report_to() {
            let mut brief = report_brief(ReportTarget::Orchestrator);
            assert_eq!(report_target(&brief).as_deref(), Some("orchestrator"));
            brief.report_to = ReportTarget::None;
            assert_eq!(report_target(&brief), None, "report_to none");
            brief.controller = Some("skill-importer-1".into());
            assert_eq!(
                report_target(&brief).as_deref(),
                Some("skill-importer-1"),
                "a controller"
            );
        }
    }
}
