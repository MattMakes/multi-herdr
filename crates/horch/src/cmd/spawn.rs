use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{bail, Context, Result};
use horch_core::execution::legacy::Record;
use horch_core::execution::lifecycle::{await_worker, StartupKey, WorkerStart};
use horch_core::execution::plan::{self, GateInputs, MintedIds, PlanInputs};
use horch_core::execution::service::{ExecutionService, SpawnError, SpawnOutcome};
use horch_core::execution::store::ExecutionStore;
use horch_core::execution::{
    ExecutionPlan, ExecutionStatus, LaunchStage, SessionMode, SpawnRequest, TilingMode,
};
use horch_core::harness::HarnessKind;
use horch_core::ids::{ExecutionId, SessionId, TeammateName};
use horch_core::messaging::mailbox::Mailbox;
use horch_core::roster::{HorchAccess, Phase, Roster, Teammate};
use horch_core::routing::decision::{GateFlags, RoutingDecision, RoutingProvenance};
use horch_core::routing::policy::BalanceMode;
use horch_core::routing::quota::{self, QuotaView};
use horch_core::routing::runs_on::{choose, Chosen, Computer};
use horch_core::runtime::RuntimeContext;
use horch_core::skills::{harness_support, SkillCatalog, SkillResolution, SkillsOverlay};
use horch_core::taskledger::model::{Actor, EventKind};
use horch_core::taskledger::status::unshown_approvals;
use horch_core::taskledger::tasks::Task;
use horch_core::taskledger::util::{event as ledger_event, About};
use horch_core::taskledger::workers::Worker;
use horch_core::telemetry::invocations::{
    self, Invocation, InvocationMode, InvocationOutcome, InvokedBy,
};
use horch_core::workspace::arrange;
use horch_core::workspace::model::Direction;
use horch_core::workspace::paneshell::shell_word;
use horch_core::workspace::PaneHost;

use super::agentlist::cached_view;
use super::taskledger_spawn::LedgerSpawn;
use super::workflow::shown_approvals;

pub const SPAWN_WAIT: Duration = Duration::from_secs(15);

const SPAWN_POLL: Duration = Duration::from_millis(100);

const LEDGER_WAIT: Duration = Duration::from_secs(5 * 60);

pub struct SpawnArgs {
    pub teammate: Option<String>,
    pub task: String,
    pub resume: Option<String>,
    pub phase: Option<Phase>,
    pub effort: Option<String>,
    pub model: Option<String>,
    pub role: Option<String>,
    pub from_pane: Option<String>,
    pub direction: Direction,
    pub tiling: TilingMode,
    pub exact: bool,
    pub force: bool,
    pub replaces: Option<String>,
    pub run: Option<String>,
}

#[cfg(test)]
pub fn resolve_positionals(positionals: &[String], resume: Option<&str>) -> Result<Option<String>> {
    let (teammate, task) = split_positionals(positionals, resume)?;
    if !task.trim().is_empty() {
        bail!(refuse_task_text(teammate.as_deref(), &task));
    }
    Ok(teammate)
}

pub fn split_positionals(
    positionals: &[String],
    resume: Option<&str>,
) -> Result<(Option<String>, String)> {
    if resume.is_some() {
        return match positionals {
            [] => Ok((None, String::new())),
            [task] => Ok((None, task.clone())),
            _ => bail!("--resume takes no positional argument; usage: horch spawn --resume <id>"),
        };
    }
    match positionals {
        [] => bail!("give a teammate (e.g. `horch spawn sonnet`) or --resume <id>"),
        [name] => Ok((Some(name.clone()), String::new())),
        [name, task] => Ok((Some(name.clone()), task.clone())),
        _ => bail!("too many arguments; usage: horch spawn <teammate>"),
    }
}

fn has_task_text(args: &SpawnArgs) -> bool {
    !args.task.trim().is_empty()
}

fn check_task_text(
    args: &SpawnArgs,
    controller: Option<&str>,
    target: Option<&Teammate>,
) -> Result<()> {
    if !has_task_text(args) {
        return Ok(());
    }
    let report = target.is_some_and(|t| t.horch_access == HorchAccess::Report);
    if controller.is_some() && report && args.resume.is_none() {
        return Ok(());
    }
    bail!(SpawnRefused::task_text(refuse_task_text(
        args.teammate.as_deref(),
        &args.task
    )))
}

fn refuse_task_text(teammate: Option<&str>, task: &str) -> String {
    format!(
        "horch spawn takes no task text: a worker claims its task from the task ledger. \
         Queue the task with:\n  horch ledger task {} --persona {}\n\
         It prints the horch spawn command that starts a worker for it.",
        shell_word(task),
        teammate.map_or("<persona>".into(), shell_word)
    )
}

#[derive(Debug)]
struct SpawnRefused {
    message: String,
    reason: String,
}

impl SpawnRefused {
    fn new(message: String) -> Self {
        let reason = message.clone();
        SpawnRefused { message, reason }
    }

    fn task_text(message: String) -> Self {
        SpawnRefused {
            message,
            reason: "horch spawn takes no task text".into(),
        }
    }
}

impl std::fmt::Display for SpawnRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SpawnRefused {}

#[derive(Debug)]
struct FailedStart {
    record_id: String,
    role: String,
    pane: String,
    error: String,
}

impl std::fmt::Display for FailedStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            role, pane, error, ..
        } = self;
        write!(f, "worker {role} (pane {pane}) failed to start: {error}")
    }
}

impl std::error::Error for FailedStart {}

struct Attempt {
    row: Invocation,
    started: Instant,
    task_text: String,
    resumes_orchestrator: bool,
    chosen: Option<Teammate>,
}

impl Attempt {
    fn start(
        ctx: &RuntimeContext,
        args: &SpawnArgs,
        registered_role: bool,
        started: Instant,
    ) -> Option<Attempt> {
        let resumed = args
            .resume
            .as_deref()
            .and_then(|key| ExecutionStore::open_in(ctx).ok()?.get(key).ok());
        let requested = requested_name(args, resumed.as_ref())?;
        let mode = InvocationMode::of(args.replaces.as_deref(), args.resume.as_deref());
        let by = InvokedBy::resolve(ctx.settings.invoked_by.as_deref(), registered_role);
        let mut row = Invocation::new(requested, mode, by);
        row.project = super::path_text(ctx.paths.project().ok().as_deref());
        row.workspace = ctx.herdr.workspace.as_ref().map(|w| w.to_string());
        row.replaces = args.replaces.clone();
        row.task = super::taskledger_spawn::known_task(ctx, args);
        row.model = args.model.clone();
        row.effort = args.effort.clone();
        row.phase = args.phase.map(|p| p.to_string());
        row.flags = spawn_flags(args);
        Some(Attempt {
            row,
            started,
            task_text: args.task.trim().to_string(),
            resumes_orchestrator: resumed.is_some_and(|r| r.is_orchestrator()),
            chosen: None,
        })
    }

    fn describe(&mut self, roster: &Roster, view: Option<&QuotaView>) {
        let of_the_roster = roster.get(&self.row.requested);
        let Some(t) = self.chosen.as_ref().or(of_the_roster) else {
            return;
        };
        let row = &mut self.row;
        row.model = row.model.take().or_else(|| t.model.clone());
        row.effort = row.effort.take().or_else(|| t.effort.clone());
        row.phase = row.phase.take().or_else(|| t.phase.map(|p| p.to_string()));
        let agent = t.agent.as_str();
        let model = row.model.as_deref().unwrap_or_default();
        row.pool = Some(quota::pool_for(agent, model).to_string());
        if let Some(a) = view.map(|v| v.assess(agent, model)) {
            row.pool = Some(a.pool);
            row.pool_state = Some(a.state.to_string());
        }
        row.agent = Some(agent.to_string());
    }

    fn planned(&mut self, plan: &ExecutionPlan) {
        let row = &mut self.row;
        let (agent, model) = (plan.launch.teammate.agent.as_str(), &plan.launch.model);
        let routing = plan.execution.routing.as_ref();
        row.agent = Some(agent.to_string());
        row.model = Some(model.clone());
        row.effort = plan.execution.effort.clone();
        row.phase = plan.execution.phase.map(|p| p.to_string());
        row.ran_pool = Some(quota::pool_for(agent, model).to_string());
        row.ran_as =
            Some(routing.map_or_else(|| row.requested.clone(), |r| r.resolved.to_string()));
        row.reason = routing.and_then(|r| r.reason.clone());
    }

    fn created(&mut self, record_id: &str, role: &str) {
        self.row.record_id = Some(record_id.to_string());
        self.row.role = Some(role.to_string());
    }

    fn record(mut self, ctx: &RuntimeContext, result: &Result<String>) {
        match result {
            Ok(_) => self.launched(),
            Err(e) => self.failed(ctx, e),
        }
        record_invocation(ctx, self.row, self.started);
    }

    fn launched(&mut self) {
        self.row.outcome = if self.row.ran_as.as_ref() == Some(&self.row.requested) {
            InvocationOutcome::Spawned
        } else {
            InvocationOutcome::Substituted
        };
    }

    fn failed(&mut self, ctx: &RuntimeContext, e: &anyhow::Error) {
        if self.row.agent.is_none() {
            let dir = super::path_text(ctx.bins.roster_override.as_deref());
            if let Ok(roster) = super::load_roster_unwarned(ctx, dir.as_deref()) {
                self.describe(&roster, None);
            }
        }
        let refusal = self.refusal(e);
        self.row.ran_pool = None;
        if refusal.is_some() {
            self.row.outcome = InvocationOutcome::Refused;
            self.row.ran_as = None;
        }
        let reason = refusal.unwrap_or_else(|| format!("{e:#}"));
        self.row.reason = Some(self.without_task_text(reason));
    }

    fn refusal(&self, e: &anyhow::Error) -> Option<String> {
        if let Some(refused) = e.downcast_ref::<SpawnRefused>() {
            return Some(refused.reason.clone());
        }
        match e.downcast_ref::<SpawnError>()? {
            SpawnError::Refused { line, .. } => Some(line.clone()),
            e @ SpawnError::Plan(plan::PlanError::NotResumable { .. })
                if self.resumes_orchestrator =>
            {
                Some(e.to_string())
            }
            _ => None,
        }
    }

    fn without_task_text(&self, reason: String) -> String {
        if self.task_text.is_empty() {
            reason
        } else {
            reason.replace(&self.task_text, "(task text)")
        }
    }
}

fn requested_name(args: &SpawnArgs, resumed: Option<&Record>) -> Option<String> {
    match (&args.teammate, &args.resume) {
        (Some(name), _) => {
            let named = !name.is_empty() && !name.contains(char::is_whitespace);
            named.then(|| name.clone())
        }
        (None, Some(_)) => {
            let tier = resumed.map(|r| r.tier.clone()).filter(|t| !t.is_empty());
            Some(tier.unwrap_or_else(|| "unknown".into()))
        }
        (None, None) => None,
    }
}

fn spawn_flags(args: &SpawnArgs) -> Vec<String> {
    [
        ("effort_override", args.effort.is_some()),
        ("exact", args.exact),
        ("force", args.force),
        ("model_override", args.model.is_some()),
        ("phase_override", args.phase.is_some()),
    ]
    .into_iter()
    .filter(|(_, active)| *active)
    .map(|(name, _)| name.to_string())
    .collect()
}

pub(super) fn record_invocation(ctx: &RuntimeContext, mut row: Invocation, started: Instant) {
    row.ts = horch_core::clock::now_stamp();
    row.launch_ms = u64::try_from(started.elapsed().as_millis()).ok();
    if let Err(e) = invocations::append(&ctx.paths.state_root, &row) {
        eprintln!("horch: warning: could not record invocation: {e:#}");
    }
}

pub fn spawn(ctx: &RuntimeContext, args: SpawnArgs) -> Result<String> {
    let started = Instant::now();
    let ctx = &resolved(ctx);
    let seat = seat(ctx);
    let mut attempt = Attempt::start(ctx, &args, !matches!(seat, Ok(None)), started);
    let result = seat
        .and_then(|seat| seat.map_or(Ok(None), |seat| caller(ctx, &seat)))
        .and_then(|caller| spawn_as(ctx, args, caller, &mut attempt));
    if let Some(attempt) = attempt {
        attempt.record(ctx, &result);
    }
    result
}

fn resolved(ctx: &RuntimeContext) -> RuntimeContext {
    let mut resolved = ctx.clone();
    resolved.settings.ledger_wait = Some(LEDGER_WAIT);
    if resolved.herdr.pane.is_none() {
        if let Some(ws) = &resolved.herdr.workspace {
            resolved.herdr.backend = PaneHost::for_workspace(&resolved, ws.as_str()).backend();
        }
    }
    resolved
}

fn spawn_as(
    ctx: &RuntimeContext,
    args: SpawnArgs,
    caller: Option<Caller>,
    attempt: &mut Option<Attempt>,
) -> Result<String> {
    let roster_dir = super::path_text(ctx.bins.roster_override.as_deref());
    let controller = spawn_only_check(caller.as_ref(), &args, roster_dir.as_deref(), &Procs::os())?;
    let brief = has_task_text(&args);
    if brief {
        let roster = super::load_roster(ctx, roster_dir.as_deref())?;
        let target = args.teammate.as_deref().and_then(|t| roster.get(t));
        check_task_text(&args, controller.as_deref(), target)?;
    }
    let sandboxed = sandboxed(caller.as_ref());
    let controller_row = controller
        .as_ref()
        .and(caller.as_ref())
        .and_then(|c| c.worker_id.as_deref());
    let ledger = super::taskledger_spawn::prepare(ctx, &args, controller_row)?;
    if let (Some(a), Some(l)) = (attempt.as_mut(), &ledger) {
        a.row.run = Some(l.run.slug.clone());
    }
    let task_with_a_choice = match ledger.as_ref() {
        Some(l) if !brief => reserved_choice(l, &args)
            .and_then(|reserved| refuse_over_plan(ctx, l).map(|()| reserved)),
        _ => Ok(None),
    };
    let result = task_with_a_choice.and_then(|task| {
        let start = Start {
            ledger: ledger.as_ref(),
            task_with_a_choice: task.as_ref(),
            controller,
            sandboxed,
        };
        spawn_worker(ctx, args, start, attempt)
    });
    if let (Err(e), Some(l)) = (&result, &ledger) {
        l.launch_failed(&worker_row_reason(e));
    }
    result
}

fn worker_row_reason(e: &anyhow::Error) -> String {
    if let Some(FailedStart { error, .. }) = e.downcast_ref() {
        return error.clone();
    }
    match e.downcast_ref::<SpawnError>() {
        Some(SpawnError::Refused { line, .. }) => line.clone(),
        _ => format!("{e:#}"),
    }
}

pub(crate) fn worker_task(joins_run: bool) -> &'static str {
    if joins_run {
        super::taskledger_spawn::CLAIM_TASK
    } else {
        ""
    }
}

fn refuse_over_plan(ctx: &RuntimeContext, l: &super::taskledger_spawn::LedgerSpawn) -> Result<()> {
    let Some(store) = horch_core::taskledger::open_existing(ctx)? else {
        return Ok(());
    };
    match horch_core::taskledger::tasks::spawn_refusal(store.conn(), &l.run.run_id, &l.worker_id)? {
        Some(why) => bail!(SpawnRefused::new(format!("horch spawn refused: {why}"))),
        None => Ok(()),
    }
}

struct SpawnContext {
    roster: Roster,
    herdr: PaneHost,
    mailbox: Mailbox,
    project: PathBuf,
    store: ExecutionStore,
}

struct Start<'a> {
    ledger: Option<&'a LedgerSpawn>,
    task_with_a_choice: Option<&'a Task>,
    controller: Option<String>,
    sandboxed: bool,
}

fn reserved_choice(l: &LedgerSpawn, args: &SpawnArgs) -> Result<Option<Task>> {
    match args.resume {
        Some(_) => l.reserve_for_resume().map(|()| None),
        None => l.reserve_choice(),
    }
}

fn chosen_for(
    ctx: &RuntimeContext,
    task: &Task,
    args: &SpawnArgs,
    roster: &Roster,
) -> Result<Option<Chosen>> {
    let Some(teammate) = args.teammate.as_deref().and_then(|name| roster.get(name)) else {
        return Ok(None);
    };
    let (choice, short) = (task.run_choice(), task.short());
    let overrides_step = teammate.agent.adapter().spawn_model_overrides_step();
    let flags = [
        ("--model", &args.model, &choice.model, overrides_step),
        ("--effort", &args.effort, &choice.effort, false),
    ];
    for (flag, asked, named, may_override) in flags {
        if may_override {
            continue;
        }
        if let (Some(asked), Some(named)) = (asked, named) {
            if asked != named {
                bail!(SpawnRefused::new(format!(
                    "horch spawn refused: the ticket of {short} runs on {named}, and {flag} asks \
                     for {asked}. Leave out {flag}, or change the field Runs on of the ticket, \
                     run horch ledger refresh {short}, and spawn again."
                )));
            }
        }
    }
    let computer = Computer {
        installed: HarnessKind::ALL.to_vec(),
        ..Computer::read(ctx, cached_view(ctx).as_ref())
    };
    let chosen = choose(roster, teammate, &choice, &computer).map_err(|why| {
        SpawnRefused::new(format!(
            "horch spawn refused: Runs on of {short}, {}: {why}. After a change of the ticket, \
             run horch ledger refresh {short} before you spawn again.",
            teammate.name
        ))
    })?;
    if let Some(note) = unshown_approvals([task], &shown_approvals(ctx, &[task])) {
        eprintln!("horch spawn: {note}");
    }
    for lost in &chosen.falls_away {
        eprintln!(
            "horch spawn: NOTE: {} runs on {} for {short}, without: {lost}.",
            teammate.name, chosen.teammate.agent
        );
    }
    Ok(Some(chosen))
}

fn spawn_worker(
    ctx: &RuntimeContext,
    args: SpawnArgs,
    start: Start<'_>,
    attempt: &mut Option<Attempt>,
) -> Result<String> {
    let ledger = start.ledger;
    let task = if has_task_text(&args) {
        args.task.clone()
    } else {
        worker_task(ledger.is_some()).to_string()
    };
    let mut req = build_request(&args, &task)?;
    let sc = spawn_context(ctx, req.teammate.as_ref())?;
    if let Some(task) = start.task_with_a_choice {
        req.chosen = chosen_for(ctx, task, &args, &sc.roster)?;
    }
    if let Some(a) = attempt {
        a.row.workspace = Some(sc.mailbox.workspace_id().to_string());
        a.chosen = req.chosen.as_ref().map(|chosen| chosen.teammate.clone());
    }
    let existing = resume_record(&req, &sc)?;
    let planned = plan_request(ctx, &req, &sc, existing.as_ref(), attempt);
    if let Some(rec) = GateRecord::of(&planned) {
        record_gate(
            ctx,
            ledger.map(|l| (l.run.run_id.as_str(), l.worker_id.as_str())),
            &rec,
        );
    }
    let mut plan = planned?;
    plan.controller = start.controller;
    if let Some(l) = ledger.filter(|_| needs_prestaged_worktree(&args, &plan.launch.teammate)) {
        if let Some(path) = l.prestage_worktree(ctx)? {
            plan.execution.workdir = Some(path);
        }
    }
    if let Some(l) = ledger {
        l.record_substitution(plan.execution.routing.as_ref());
        plan.execution.run = Some(l.run.slug.clone());
    }
    let skills = read_skills(ctx, &req, &sc.roster, existing.as_ref())?;
    add_project_skills(
        &sc.project,
        &sc.roster.skill_catalog()?,
        &skills,
        &mut plan,
        &mut |line| eprintln!("{line}"),
    );
    if let Some(l) = ledger.filter(|_| !has_task_text(&args)) {
        let store = horch_core::taskledger::open(ctx)?;
        super::taskledger::add_ticket_skills(&store, &l.worker_id, &skills, &mut plan)?;
        enable_available(&mut plan.launch.teammate);
    }
    launch(
        ctx,
        &sc,
        plan,
        args.role.as_deref(),
        ledger,
        start.sandboxed,
        attempt,
    )
    .inspect_err(|e| {
        let record = failed_record_id(e).and_then(|id| sc.store.get(id).ok());
        if let (Some(l), Some(r)) = (ledger, record) {
            l.name_failed_session(&r);
        }
    })
}

fn failed_record_id(e: &anyhow::Error) -> Option<&str> {
    if let Some(FailedStart { record_id, .. }) = e.downcast_ref() {
        return Some(record_id);
    }
    match e.downcast_ref::<SpawnError>() {
        Some(SpawnError::LaunchFailed { id, .. }) => Some(id.as_str()),
        _ => None,
    }
}

fn needs_prestaged_worktree(args: &SpawnArgs, teammate: &Teammate) -> bool {
    !has_task_text(args)
        && args.resume.is_none()
        && teammate.agent == HarnessKind::Claude
        && teammate.sandbox.is_some()
        && teammate.horch_access == HorchAccess::Full
}

fn add_project_skills(
    project: &Path,
    catalog: &SkillCatalog,
    skills: &SkillResolution,
    plan: &mut ExecutionPlan,
    note: &mut dyn FnMut(&str),
) {
    let overlay = match SkillsOverlay::read(project) {
        Ok(Some(overlay)) => overlay,
        Ok(None) => return,
        Err(e) => {
            note(&format!(
                "horch spawn: ERROR: {e:#}. The spawn continues without this file."
            ));
            return;
        }
    };
    let applied = overlay.apply(&plan.launch.teammate, catalog);
    for problem in &applied.problems {
        note(&format!(
            "horch spawn: ERROR: {problem}. The spawn continues without this id."
        ));
    }
    match skills.plan(&applied.teammate) {
        Ok(activation) => {
            plan.execution.skills = activation.activated.clone();
            plan.skills = activation;
            plan.launch.teammate = applied.teammate;
        }
        Err(e) => note(&format!(
            "horch spawn: NOTE: {} does not apply to {}: {e:#}.",
            overlay.path.display(),
            applied.teammate.name
        )),
    }
}

fn enable_available(t: &mut Teammate) {
    let available = &t.available_skills;
    t.disabled_skills
        .retain(|d| !available.iter().any(|s| *d == format!("horch:{s}")));
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GateRecord {
    teammate: String,
    outcome: &'static str,
    pool: String,
    reason: String,
}

impl GateRecord {
    fn of(planned: &Result<ExecutionPlan>) -> Option<GateRecord> {
        match planned {
            Ok(p) if p.gate_line.is_some() => p.execution.routing.as_ref().map(Self::spoken),
            Ok(_) => None,
            Err(e) => match e.downcast_ref::<SpawnError>() {
                Some(SpawnError::Refused { decision, .. }) => Self::refused(decision),
                _ => None,
            },
        }
    }

    fn spoken(r: &RoutingProvenance) -> GateRecord {
        let substituted = r.resolved != r.requested;
        let reason = r.reason.clone().unwrap_or_default();
        GateRecord {
            teammate: r.requested.as_str().to_string(),
            outcome: if substituted { "SUBSTITUTED" } else { "NOTE" },
            pool: r.pool.clone(),
            reason: if substituted {
                format!("runs on {}: {reason}", r.resolved.as_str())
            } else {
                reason
            },
        }
    }

    fn refused(d: &RoutingDecision) -> Option<GateRecord> {
        let RoutingDecision::Refuse {
            requested,
            reason,
            pools,
        } = d
        else {
            return None;
        };
        let pool: Vec<&str> = pools.iter().map(|p| p.pool.as_str()).collect();
        Some(GateRecord {
            teammate: requested.clone(),
            outcome: "REFUSED",
            pool: pool.join(","),
            reason: reason.clone(),
        })
    }

    fn text(&self) -> String {
        format!(
            "spawn gate: teammate={} outcome={} pool={} reason={}",
            self.teammate, self.outcome, self.pool, self.reason
        )
    }
}

fn record_gate(ctx: &RuntimeContext, about: Option<(&str, &str)>, rec: &GateRecord) {
    let write = || -> Result<()> {
        let mut store = horch_core::taskledger::open(ctx)?;
        let about = About {
            run: about.map(|(run, _)| run),
            task: None,
            worker: about.map(|(_, worker)| worker),
        };
        store.immediate(|tx| ledger_event(tx, &about, Actor::Horch, EventKind::Note, &rec.text()))
    };
    if let Err(e) = write() {
        eprintln!("horch spawn: the task ledger did not record the gate decision: {e:#}");
    }
}

struct Caller {
    role: String,
    teammate: Teammate,
    teammates_dir: Option<String>,
    worker_id: Option<String>,
    agent: Option<Recorded>,
    parent: Option<Recorded>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Recorded {
    pid: u32,
    started: Option<u64>,
}

impl Recorded {
    fn of(pid: Option<i64>, started: Option<i64>) -> Option<Self> {
        Some(Recorded {
            pid: u32::try_from(pid?).ok()?,
            started: started.and_then(|s| u64::try_from(s).ok()),
        })
    }
}

fn recorded_worker(ctx: &RuntimeContext, worker_id: &str) -> Option<Worker> {
    let store = horch_core::taskledger::open(ctx).ok()?;
    horch_core::taskledger::workers::find(store.conn(), worker_id).ok()?
}

struct Procs<'a> {
    me: u32,
    parent: &'a dyn Fn(u32) -> Option<u32>,
    same: &'a dyn Fn(u32, u64) -> bool,
    same_fallback: &'a dyn Fn(u32, u64) -> bool,
}

impl Procs<'static> {
    fn os() -> Self {
        Procs {
            me: std::process::id(),
            parent: &horch_core::procid::parent,
            same: &horch_core::procid::is_same,
            same_fallback: &horch_core::procid::is_same_sandboxed,
        }
    }
}

const MAX_TREE_DEPTH: usize = 64;

fn runs_in(agent: Option<Recorded>, procs: &Procs) -> bool {
    let Some(Recorded {
        pid: agent,
        started: Some(started),
    }) = agent
    else {
        return false;
    };
    if !(procs.same)(agent, started) && !(procs.same_fallback)(agent, started) {
        return false;
    }
    let mut pid = procs.me;
    for _ in 0..MAX_TREE_DEPTH {
        if pid == agent {
            return true;
        }
        match (procs.parent)(pid) {
            Some(p) if p != pid && p > 0 => pid = p,
            _ => return false,
        }
    }
    false
}

fn is_child_of(parent: Option<Recorded>, procs: &Procs) -> bool {
    let Some(Recorded {
        pid,
        started: Some(started),
    }) = parent
    else {
        return false;
    };
    (procs.parent)(procs.me) == Some(pid) && (procs.same)(pid, started)
}

struct Seat {
    role: String,
    mailbox: Mailbox,
    record: Option<Record>,
    is_live_worker: bool,
}

fn seat(ctx: &RuntimeContext) -> Result<Option<Seat>> {
    let Some((pane, workspace)) = own_pane(ctx) else {
        return Ok(None);
    };
    let mailbox = Mailbox::in_context(ctx, &workspace);
    let records = mailbox.records().map_err(|e| {
        SpawnRefused::new(format!(
            "horch spawn refused: the session records tell which worker this pane is, and they \
             cannot be read ({e:#})"
        ))
    })?;
    let record = records
        .iter()
        .rfind(|r| r.pane_id.as_ref() == Some(&pane))
        .cloned();
    let registered = || mailbox.roles().into_iter().find(|(_, p)| *p == pane);
    let Some(role) = record
        .as_ref()
        .map(|r| r.role.clone())
        .or_else(|| registered().map(|(role, _)| role))
    else {
        return Ok(None);
    };
    Ok(Some(Seat {
        is_live_worker: records
            .iter()
            .any(|r| r.role == role && !r.is_orchestrator() && r.execution_status().is_live()),
        role,
        mailbox,
        record,
    }))
}

fn own_pane(ctx: &RuntimeContext) -> Option<(String, String)> {
    let pane = ctx.herdr.pane.as_ref()?;
    let (pane_id, workspace) = match PaneHost::of(ctx).pane_get(pane.as_str()) {
        Ok(info) => (info.pane_id, info.workspace_id),
        Err(_) => (pane.as_str().to_string(), None),
    };
    let workspace = workspace.or_else(|| ctx.herdr.workspace.as_ref().map(|w| w.to_string()))?;
    Some((pane_id, workspace))
}

fn caller(ctx: &RuntimeContext, seat: &Seat) -> Result<Option<Caller>> {
    if !runs_as_worker(seat) {
        return Ok(None);
    }
    let role = seat.role.clone();
    let brief = seat
        .record
        .as_ref()
        .with_context(|| format!("no session record of {role} names this pane"))
        .and_then(|record| seat.mailbox.recorded_brief(record))
        .map_err(|e| {
            SpawnRefused::new(format!(
                "horch spawn refused: {role} is a worker pane, and its brief cannot be read, so \
                 its spawn_only and sandbox limits are unknown ({e:#}). Ask the orchestrator to \
                 spawn the worker you need."
            ))
        })?;
    let teammate = match brief.resolved {
        Some(teammate) => teammate,
        None => roster_entry(ctx, &role, &brief.teammate, brief.teammates_dir.as_deref())?,
    };
    let worker = brief
        .worker_id
        .as_deref()
        .and_then(|w| recorded_worker(ctx, w));
    let served = worker.as_ref().filter(|_| ctx.broker_parent.is_some());
    Ok(Some(Caller {
        role,
        teammate,
        teammates_dir: brief.teammates_dir,
        worker_id: brief.worker_id,
        agent: worker
            .as_ref()
            .and_then(|w| Recorded::of(w.agent_pid, w.agent_started)),
        parent: served.and_then(|w| Recorded::of(w.supervisor_pid, w.supervisor_started)),
    }))
}

fn runs_as_worker(seat: &Seat) -> bool {
    match &seat.record {
        Some(record) => !record.is_orchestrator(),
        None => seat.is_live_worker || seat.mailbox.has_brief(&seat.role),
    }
}

fn roster_entry(
    ctx: &RuntimeContext,
    role: &str,
    name: &str,
    teammates_dir: Option<&str>,
) -> Result<Teammate> {
    let refused = |why: String| {
        SpawnRefused::new(format!(
            "horch spawn refused: the brief of {role} has no resolved teammate, and {why}, so \
             its spawn_only and sandbox limits are unknown. Ask the orchestrator to spawn the \
             worker you need."
        ))
    };
    let roster = super::load_roster_unwarned(ctx, teammates_dir)
        .map_err(|e| refused(format!("the roster cannot be read ({e:#})")))?;
    match roster.get(name) {
        Some(teammate) => Ok(teammate.clone()),
        None => Err(refused(format!("the roster has no teammate '{name}'")).into()),
    }
}

fn sandboxed(caller: Option<&Caller>) -> bool {
    caller.is_some_and(|c| c.teammate.sandbox.is_some())
}

fn sweep_state(ctx: &RuntimeContext, sandboxed: bool) {
    if !sandboxed {
        horch_core::sweep::run_due(ctx);
    }
}

fn spawn_only_check(
    caller: Option<&Caller>,
    args: &SpawnArgs,
    roster_dir: Option<&str>,
    procs: &Procs,
) -> Result<Option<String>> {
    let Some(c) = caller.filter(|c| !c.teammate.spawn_only.is_empty()) else {
        return Ok(None);
    };
    let who = format!("{} (teammate {})", c.role, c.teammate.name);
    let only = c.teammate.spawn_only.join(", ");
    if args.resume.is_some() {
        bail!(SpawnRefused::new(format!(
            "horch spawn refused: {who} has spawn_only [{only}], so --resume is refused"
        )));
    }
    if roster_dir != c.teammates_dir.as_deref() {
        bail!(SpawnRefused::new(format!(
            "horch spawn refused: {who} has spawn_only [{only}], so HORCH_TEAMMATES_DIR={} \
             is refused; its brief names {}",
            roster_dir.unwrap_or("(unset)"),
            c.teammates_dir.as_deref().unwrap_or("(unset)")
        )));
    }
    let name = args.teammate.as_deref().unwrap_or_default();
    if !c.teammate.may_spawn(name) {
        bail!(SpawnRefused::new(format!(
            "horch spawn refused: {who} may spawn only [{only}], and '{name}' matches none"
        )));
    }
    let runs_for_the_pane = || runs_in(c.agent, procs) || is_child_of(c.parent, procs);
    if has_task_text(args) && !runs_for_the_pane() {
        let refusal = refuse_task_text(args.teammate.as_deref(), &args.task);
        if c.worker_id.is_some() {
            bail!(SpawnRefused::task_text(refusal));
        }
        let persona = shell_word(&c.teammate.name);
        bail!(SpawnRefused::task_text(format!(
            "{refusal}\n{} is in no ledger run, so it sends no brief. Queue its work with \
             horch ledger task \"<title>\" --persona {persona}, then spawn {persona}.",
            c.role
        )));
    }
    Ok(Some(c.role.clone()))
}

fn resume_record(req: &SpawnRequest, sc: &SpawnContext) -> Result<Option<Record>> {
    if let Some(key) = req.resume.as_deref() {
        sc.store.end_if_pane_closed(key, &sc.herdr)?;
        if let Some(refused) = sc.store.old_file_refusal(key)? {
            return Err(SpawnError::Plan(refused).into());
        }
    }
    let existing = req.resume.as_deref().and_then(|key| sc.store.get(key).ok());
    refuse_competition_record(existing.as_ref())?;
    Ok(existing)
}

fn plan_request(
    ctx: &RuntimeContext,
    req: &SpawnRequest,
    sc: &SpawnContext,
    existing: Option<&Record>,
    attempt: &mut Option<Attempt>,
) -> Result<ExecutionPlan> {
    let mut gated = gate_inputs(ctx, req, &sc.roster)?;
    if let Some(a) = attempt {
        a.describe(&sc.roster, gated.as_ref().map(|(view, _)| view));
    }
    let ids = MintedIds {
        execution: ExecutionId::new(horch_core::mint_uuid())?,
        session: SessionId::new(horch_core::mint_uuid())?,
    };
    let skills = read_skills(ctx, req, &sc.roster, existing)?;
    let inputs = PlanInputs {
        roster: &sc.roster,
        skills: &skills,
        gate: None,
        existing,
        now: horch_core::clock::now(),
        ids: &ids,
        project: &sc.project,
    };
    let planned = plan_on_a_harness_that_starts(ctx, req, inputs, &mut gated);
    if let Some(a) = attempt {
        a.describe(&sc.roster, gated.as_ref().map(|(view, _)| view));
    }
    let plan = planned?;
    if ctx.herdr.backend == horch_core::runtime::Backend::Hc {
        if let Some(why) = horch_core::harness::launch::refusal_on_hc(plan.launch.teammate.agent) {
            bail!(SpawnRefused::new(why));
        }
    }
    if let Some(line) = &plan.gate_line {
        crate::output::println(line);
    }
    remote_pi_note(ctx, &plan);
    Ok(plan)
}

fn remote_pi_note(ctx: &RuntimeContext, plan: &ExecutionPlan) {
    let adapter = plan.launch.teammate.agent.adapter();
    let model = &plan.launch.model;
    if adapter.model_locality(ctx, model) != Some("remote") {
        return;
    }
    if horch_core::harness::pi::model_info(ctx, model).costs_money() {
        eprintln!(
            "horch spawn: NOTE: {model} is remote and can cost money outside your subscription."
        );
    } else {
        eprintln!("horch spawn: NOTE: {model} is remote.");
    }
}

fn launch(
    ctx: &RuntimeContext,
    sc: &SpawnContext,
    plan: ExecutionPlan,
    role: Option<&str>,
    ledger: Option<&super::taskledger_spawn::LedgerSpawn>,
    sandboxed: bool,
    attempt: &mut Option<Attempt>,
) -> Result<String> {
    if let Some(a) = attempt {
        a.planned(&plan);
    }
    fleet_warnings(ctx, true);

    let tile = |pane: &str, tiling: TilingMode| tile_pane(ctx, sc, pane, tiling);
    let open = |_: &ExecutionPlan| {
        arrange::open_worker_pane(ctx, &sc.herdr, sc.mailbox.workspace_id(), &sc.project)
    };
    let service = ExecutionService {
        ctx,
        store: &sc.store,
        workspace: &sc.herdr,
        mailbox: &sc.mailbox,
        tile: &tile,
        open_pane: Some(&open),
        ledger_worker: ledger.map(|l| l.worker_id.as_str()),
    };
    let started = SystemTime::now();
    let id = plan.execution.id.clone();
    let spawned = service.spawn(plan, role);
    if let Some(a) = attempt {
        if let Ok(r) = sc.store.get(id.as_str()) {
            a.created(&r.record_id, &r.role);
        }
    }
    let out = spawned?;
    if let Some(l) = ledger {
        match sc.store.get(id.as_str()) {
            Ok(record) => l.save_brief(ctx, &sc.mailbox, &record),
            Err(e) => eprintln!("horch spawn: the task ledger did not save the brief: {e:#}"),
        }
    }
    sweep_state(ctx, sandboxed);
    let launch = &out.plan.launch;
    if let Some(l) = ledger {
        l.spawned(
            out.plan.execution.role.as_str(),
            launch.teammate.agent.as_str(),
            &launch.model,
            out.plan.execution.effort.as_deref(),
        );
    }
    wait_for_start(ctx, sc, &out, started)?;
    eprintln!("{}", spawned_line(&out));
    Ok(out.pane)
}

fn build_request(args: &SpawnArgs, task: &str) -> Result<SpawnRequest> {
    let mut req = SpawnRequest::worker(
        args.teammate
            .as_deref()
            .map(TeammateName::new)
            .transpose()?,
        task.to_string(),
    );
    if req.teammate.is_none() && args.resume.is_none() {
        return Err(SpawnError::from(plan::PlanError::NothingToSpawn).into());
    }
    (req.resume, req.phase, req.effort) = (args.resume.clone(), args.phase, args.effort.clone());
    req.model = args.model.clone();
    (req.from_pane, req.direction, req.tiling) =
        (args.from_pane.clone(), args.direction, args.tiling);
    req.flags = GateFlags {
        exact: args.exact,
        force: args.force,
    };
    Ok(req)
}

fn spawn_context(ctx: &RuntimeContext, requested: Option<&TeammateName>) -> Result<SpawnContext> {
    let roster_dir = super::path_text(ctx.bins.roster_override.as_deref());
    let mut roster = super::load_roster(ctx, roster_dir.as_deref())?;
    if requested.is_none_or(|name| roster.get(name.as_str()).is_some()) {
        roster = super::resolve_roster(ctx, roster);
    }
    let herdr = PaneHost::of(ctx);
    let mailbox = Mailbox::resolve_in(&herdr, ctx).context(
        "horch spawn needs HORCH_WORKSPACE_ID set, or to run inside a herdr pane or a Herdr app terminal (HERDR_PANE_ID and HC_TERMINAL_ID are unset)",
    )?;
    std::fs::create_dir_all(mailbox.dir())?;
    let project = ctx.paths.project()?;
    let roster = roster.with_project_facts(horch::project::project_facts(&project));
    let store = ExecutionStore::open_in(ctx)?;
    Ok(SpawnContext {
        roster,
        herdr,
        mailbox,
        project,
        store,
    })
}

fn refuse_competition_record(existing: Option<&Record>) -> Result<()> {
    let Some(r) = existing.filter(|r| r.round_id.is_some()) else {
        return Ok(());
    };
    bail!(SpawnRefused::new(format!(
        "record {} is a competition {} (round {}) from a removed feature, \
         so horch spawn --resume refuses it",
        r.record_id,
        if r.experiment_id.is_some() {
            "candidate"
        } else {
            "judge"
        },
        r.round_id.as_deref().unwrap_or_default()
    )))
}

fn gate_inputs(
    ctx: &RuntimeContext,
    req: &SpawnRequest,
    roster: &Roster,
) -> Result<Option<(QuotaView, BalanceMode)>> {
    if !plan::needs_gate(req, roster) {
        return Ok(None);
    }
    let root = &ctx.paths.state_root;
    let policy = super::quotacmd::load_policy(ctx, root)?;
    let env = super::quotacmd::quota_env(ctx);
    let now = horch_core::clock::now();
    let mut view = horch_core::routing::snapshot::obtain(root, now, &policy, true, &env)?;
    let chosen = req.chosen.as_ref().map(|c| &c.teammate);
    let target = chosen.or_else(|| req.teammate.as_ref().and_then(|n| roster.get(n.as_str())));
    let needs_pi_models = target.is_some_and(|t| {
        t.agent == HarnessKind::Pi
            || t.fallbacks
                .iter()
                .filter_map(|f| roster.get(f))
                .any(|f| f.agent == HarnessKind::Pi)
    });
    if needs_pi_models {
        populate_pi_models(ctx, &mut view);
    }
    Ok(Some((view, policy.balance_mode)))
}

fn populate_pi_models(ctx: &RuntimeContext, view: &mut QuotaView) {
    let mut live = horch_core::harness::pi::list_models_with_locality(ctx);
    let pi = HarnessKind::Pi.adapter();
    if let Some(default_model) = pi.resolve_default_model(ctx) {
        let loc = live
            .get(&default_model)
            .copied()
            .unwrap_or_else(|| horch_core::harness::pi::model_info(ctx, &default_model).locality);
        live.insert(String::new(), loc);
    }
    if !live.is_empty() {
        view.file.pi_models = live;
    }
}

fn plan_on_a_harness_that_starts(
    ctx: &RuntimeContext,
    req: &SpawnRequest,
    inputs: PlanInputs<'_>,
    gated: &mut Option<(QuotaView, BalanceMode)>,
) -> Result<ExecutionPlan> {
    loop {
        let gate = gated.as_ref().map(|(view, balance)| GateInputs {
            view,
            balance: *balance,
        });
        let mut plan = plan(req, &PlanInputs { gate, ..inputs })?;
        let harness = plan.launch.teammate.agent;
        resolve_plan_model(ctx, req, &mut plan);
        if let Some((view, _)) = gated {
            let harnesses = &mut view.file.harnesses;
            let known_broken = harnesses
                .get(harness.as_str())
                .is_some_and(|health| health.error.is_some());
            if !known_broken {
                if let Some(why) = harness.adapter().launch_refusal(ctx, inputs.project) {
                    harnesses.entry(harness.to_string()).or_default().error = Some(why);
                    continue;
                }
            }
        } else if req.resume.is_none() {
            if let Some(why) = harness.adapter().launch_refusal(ctx, inputs.project) {
                bail!(SpawnRefused::new(why));
            }
        }
        if req.resume.is_none() {
            if let Some(why) = harness.adapter().launch_model_refusal(
                ctx,
                &plan.launch.teammate,
                &plan.launch.model,
            ) {
                bail!(SpawnRefused::new(why));
            }
        }
        return Ok(plan);
    }
}

fn resolve_plan_model(ctx: &RuntimeContext, req: &SpawnRequest, plan: &mut ExecutionPlan) {
    let harness = plan.launch.teammate.agent;
    let default_model = plan
        .launch
        .model
        .is_empty()
        .then(|| harness.adapter().resolve_default_model(ctx))
        .flatten();
    let step_model = req
        .chosen
        .as_ref()
        .and_then(|c| c.teammate.model.as_deref());
    let resolved = horch_core::harness::pi::resolve_model_order(
        req.model.as_deref(),
        step_model,
        plan.launch.teammate.model.as_deref(),
        default_model.as_deref(),
    );
    if let Some(model) = resolved {
        plan.launch.model = model.clone();
        plan.launch.teammate.model = Some(model.clone());
        plan.execution.model = model;
    }
}

fn read_skills(
    ctx: &RuntimeContext,
    req: &SpawnRequest,
    roster: &Roster,
    existing: Option<&Record>,
) -> Result<SkillResolution> {
    let launching = req
        .teammate
        .as_ref()
        .map(|t| t.as_str())
        .or(existing.map(|r| r.tier.as_str()));
    let chosen = req.chosen.as_ref().map(|chosen| &chosen.teammate);
    SkillResolution::read(
        roster.skill_catalog()?,
        chosen.or_else(|| launching.and_then(|name| roster.get(name))),
        ctx.inherited.home_var.as_deref().map(Path::new),
        harness_support,
    )
}

fn plan(req: &SpawnRequest, inputs: &PlanInputs) -> Result<ExecutionPlan> {
    plan::plan_launch(req, inputs)
        .map_err(SpawnError::from)
        .inspect_err(|e| {
            if let SpawnError::Refused { line, .. } = e {
                crate::output::println(line);
            }
        })
        .map_err(anyhow::Error::from)
}

fn tile_pane(ctx: &RuntimeContext, sc: &SpawnContext, pane: &str, tiling: TilingMode) {
    if !sc.herdr.caps().geometry {
        return;
    }
    if tiling != TilingMode::Disabled {
        arrange::after_change(ctx, &sc.herdr, sc.mailbox.workspace_id(), Some(pane));
    } else if let Ok(layout) = sc.herdr.pane_layout(Some(pane)) {
        arrange::equalize_quietly(&sc.herdr, layout);
    }
}

fn registration_wait(ctx: &RuntimeContext) -> Duration {
    let grace = horch_core::taskledger::workers::LAUNCH_GRACE_S.unsigned_abs();
    let cap = Duration::from_secs(grace / 2);
    ctx.settings.spawn_wait.unwrap_or(SPAWN_WAIT).min(cap)
}

fn wait_for_start(
    ctx: &RuntimeContext,
    sc: &SpawnContext,
    out: &SpawnOutcome,
    started: SystemTime,
) -> Result<()> {
    let wait = registration_wait(ctx);
    if wait.is_zero() {
        return Ok(());
    }
    let (role, pane) = (&out.plan.execution.role, &out.pane);
    let mut registered = || sc.mailbox.pane_for(role.as_str()).as_deref() == Some(pane.as_str());
    let keys = [
        StartupKey::Record(out.plan.execution.id.as_str()),
        StartupKey::Pane(pane.as_str()),
    ];
    let data_root = &ctx.paths.data_root;
    match await_worker(data_root, &keys, started, wait, SPAWN_POLL, &mut registered) {
        WorkerStart::Registered => Ok(()),
        WorkerStart::Failed(error) => {
            record_failed_start(sc, out, &error);
            bail!(FailedStart {
                record_id: out.plan.execution.id.to_string(),
                role: role.to_string(),
                pane: pane.clone(),
                error,
            })
        }
        WorkerStart::Waiting => {
            eprintln!(
                "horch spawn: worker {role} (pane {pane}) has not registered after {} ms; \
                 it can still start",
                wait.as_millis()
            );
            Ok(())
        }
    }
}

fn record_failed_start(sc: &SpawnContext, out: &SpawnOutcome, error: &str) {
    let id = out.plan.execution.id.as_str();
    let state = ExecutionStatus::LaunchFailed {
        stage: LaunchStage::Run,
        reason: error.to_string(),
    };
    if let Err(e) = sc.store.end_live(id, state) {
        eprintln!("horch spawn: recording the failed start of {id} failed: {e:#}");
    }
    let _ = sc.herdr.pane_close(&out.pane);
    sc.mailbox.unregister(out.plan.execution.role.as_str());
}

fn spawned_line(out: &SpawnOutcome) -> String {
    let (launch, role, pane) = (&out.plan.launch, &out.plan.execution.role, &out.pane);
    let alias = launch
        .model_alias
        .as_deref()
        .map(|alias| format!(" ({alias})"))
        .unwrap_or_default();
    let what = format!("{} {}{alias}", launch.teammate.agent, launch.model);
    match &launch.session {
        SessionMode::Resume(id) => {
            format!("spawned {role} (pane {pane}): {what}, RESUMING session {id}")
        }
        SessionMode::Fresh(None) => format!("spawned {role} (pane {pane}): {what}, new session"),
        SessionMode::Fresh(Some(id)) => {
            format!("spawned {role} (pane {pane}): {what}, new session {id}")
        }
    }
}

pub fn fleet_warnings(ctx: &RuntimeContext, as_note: bool) {
    let prefix = if as_note { "NOTE:" } else { "WARNING:" };
    if let Some(warning) = ctx.paths.ledger_isolation_warning() {
        eprintln!("horch: {prefix} {warning}");
    }
    let caller = super::sessionscmd::caller_workspace(ctx);
    let hosts = horch_core::workspace::Hosts::reachable(ctx);
    if let Some(workspaces) = hosts.workspace_list_union() {
        let listed = |w: &str| workspaces.iter().any(|ws| ws.workspace_id == w);
        let mut active = std::collections::BTreeMap::<String, Option<String>>::new();
        if let Ok(Some(store)) = horch_core::taskledger::open_existing(ctx) {
            if let Ok(root) = super::taskledger::project_root(ctx) {
                if let Ok(runs) = horch_core::taskledger::runs::of_project(store.conn(), &root) {
                    for run in runs.into_iter().filter(|r| r.status == "active") {
                        if let Some(w) = run
                            .workspace_id
                            .filter(|w| caller.as_deref() != Some(w) && listed(w))
                        {
                            active.insert(w, Some(run.slug));
                        }
                    }
                }
            }
        }
        if let Ok(store) = ExecutionStore::open_in(ctx) {
            for r in store
                .read()
                .unwrap_or_default()
                .into_iter()
                .filter(|r| r.is_orchestrator() && r.execution_status().is_live())
            {
                if let Some(w) = r
                    .workspace_id
                    .filter(|w| caller.as_deref() != Some(w) && listed(w))
                {
                    active.entry(w).or_insert(None);
                }
            }
        }
        if !active.is_empty() {
            let names: Vec<_> = active
                .into_iter()
                .map(|(w, slug)| slug.map_or_else(|| w.clone(), |s| format!("{w} (run {s})")))
                .collect();
            eprintln!(
                "horch: {prefix} live orchestrator in workspace {}",
                names.join(", ")
            );
        }
    }
    if as_note {
        let project = ctx
            .paths
            .project()
            .unwrap_or_else(|_| Path::new(".").to_path_buf());
        let machine = horch_core::runtime::machine::probe(
            &project,
            &Default::default(),
            ctx.settings.machine_file.as_deref(),
        );
        if machine.os != "windows" {
            if let (Some(load), horch_core::runtime::machine::Known::Known(cpus)) =
                (machine.load_average_1m, machine.cpus)
            {
                if load.is_finite() && cpus > 0 && load >= f64::from(cpus) {
                    eprintln!(
                        "horch: NOTE: host 1-minute load {load:.2} is at or above {cpus} CPUs"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horch_core::roster::Roster;

    #[test]
    fn a_bare_teammate_spawns_an_idle_worker() {
        let name = resolve_positionals(&["sonnet".into()], None).unwrap();
        assert_eq!(name.as_deref(), Some("sonnet"));
    }

    #[test]
    fn trf_43_spawn_with_task_text_prints_the_ledger_task_command() {
        let err = resolve_positionals(&["codex-sol".into(), "fix Bob's auth".into()], None)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("horch ledger task 'fix Bob'\\''s auth' --persona codex-sol"),
            "{err}"
        );
    }

    #[test]
    fn trf_43_resume_with_task_text_prints_the_ledger_task_command() {
        let err = resolve_positionals(&["continue the refactor".into()], Some("s-1"))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("horch ledger task 'continue the refactor' --persona <persona>"),
            "{err}"
        );
    }

    #[test]
    fn resume_without_a_task_is_allowed() {
        assert_eq!(resolve_positionals(&[], Some("s-1")).unwrap(), None);
    }

    #[test]
    fn no_arguments_at_all_explains_both_forms() {
        let err = resolve_positionals(&[], None).unwrap_err().to_string();
        assert!(err.contains("horch spawn sonnet"), "{err}");
        assert!(err.contains("--resume"), "{err}");
    }

    #[test]
    fn an_unknown_teammate_lists_the_valid_ones() {
        let name = resolve_positionals(&["haiku".into()], None).unwrap();
        let err = Roster::builtin()
            .unwrap()
            .require(name.as_deref().unwrap())
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown teammate 'haiku'"), "{err}");
        assert!(err.contains("codex-terra"), "{err}");
    }

    fn args(teammate: Option<&str>, resume: Option<&str>) -> SpawnArgs {
        SpawnArgs {
            teammate: teammate.map(str::to_string),
            task: String::new(),
            resume: resume.map(str::to_string),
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

    fn importer(spawn_only: &[&str]) -> Caller {
        Caller {
            role: "skill-importer-1".into(),
            teammate: horch_core::roster::Teammate {
                name: "skill-importer".into(),
                spawn_only: spawn_only.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
            teammates_dir: Some("/repo/teammates".into()),
            worker_id: None,
            agent: None,
            parent: None,
        }
    }

    const AGENT: Recorded = Recorded {
        pid: 40,
        started: Some(7),
    };

    #[test]
    fn a_brief_is_sent_for_a_pane_only_by_the_child_of_its_recorded_parent() {
        let mut a = args(Some("intake-writer"), None);
        a.task = "Read and follow /x/brief.md exactly.".into();
        let mut caller = importer_in_run();
        caller.agent = None;
        let sends = |caller: &Caller, me: u32| {
            let procs = Procs {
                me,
                parent: &|pid| (pid > 40).then(|| pid - 1),
                same: &|pid, started| (pid, started) == (40, 7),
                same_fallback: &|_, _| false,
            };
            spawn_only_check(Some(caller), &a, Some("/repo/teammates"), &procs).is_ok()
        };
        assert!(!sends(&caller, 41), "no recorded parent");

        caller.parent = Some(AGENT);
        assert!(sends(&caller, 41), "the child of the parent");
        assert!(!sends(&caller, 42), "a grandchild");
        assert!(!sends(&caller, 40), "the parent itself");
        for started in [Some(8), None] {
            caller.parent = Some(Recorded { pid: 40, started });
            assert!(!sends(&caller, 41), "{started:?}");
        }
    }

    fn tree_check(me: u32, agent: Option<Recorded>) -> bool {
        let parent = |pid: u32| match pid {
            40 | 90 => Some(1),
            41 => Some(40),
            42 => Some(41),
            91 => Some(90),
            _ => None,
        };
        let same = |pid: u32, started: u64| (pid, started) == (40, 7);
        runs_in(
            agent,
            &Procs {
                me,
                parent: &parent,
                same: &same,
                same_fallback: &|_, _| false,
            },
        )
    }

    fn in_tree() -> Procs<'static> {
        Procs {
            me: AGENT.pid,
            parent: &|_| None,
            same: &|_, _| true,
            same_fallback: &|_, _| false,
        }
    }

    fn outside_tree() -> Procs<'static> {
        Procs {
            me: 91,
            parent: &|pid| (pid == 91).then_some(90),
            same: &|_, _| true,
            same_fallback: &|_, _| false,
        }
    }

    fn importer_in_run() -> Caller {
        let mut c = importer(&["intake-*"]);
        c.worker_id = Some("w-ctl".into());
        c.agent = Some(AGENT);
        c
    }

    #[test]
    fn an_hc_ledger_worker_is_the_caller_when_its_sandbox_blocks_hc() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        std::fs::create_dir(&state).unwrap();
        let env = horch_core::runtime::MapEnv::new(tmp.path())
            .with("HOME", &tmp.path().to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy())
            .with("HORCH_BACKEND", "hc")
            .with("HC_TERMINAL_ID", "t3j")
            .with("HC_SCOPE", "s1")
            .with(
                "HC_TERMINAL_SOCKET",
                &tmp.path().join("blocked.sock").to_string_lossy(),
            )
            .with("HORCH_WORKSPACE_ID", "sp1")
            .with(
                "HORCH_HC_BIN",
                &tmp.path().join("blocked-hc").to_string_lossy(),
            )
            .with(
                "HORCH_LEDGER_DB",
                &tmp.path().join("ledger.sqlite3").to_string_lossy(),
            );
        let ctx = RuntimeContext::from_env(&env).unwrap();
        assert!(PaneHost::of(&ctx).pane_get("t3j").is_err());
        let mailbox = Mailbox::in_context(&ctx, "sp1");
        std::fs::create_dir_all(mailbox.dir()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(mailbox.dir(), std::fs::Permissions::from_mode(0o700))
                .unwrap();
        }
        mailbox.register_role("skill-importer-1", "t3j").unwrap();
        let digest = mailbox
            .write_brief(&horch_core::messaging::brief::Brief {
                schema: 1,
                role: "skill-importer-1".into(),
                teammate: "skill-importer".into(),
                agent: "claude".into(),
                model: "opus".into(),
                record_id: "r1".into(),
                session: SessionMode::Fresh(None),
                task: String::new(),
                project_dir: "/repo".into(),
                state_dir: None,
                claude_bin: None,
                codex_bin: None,
                resolved: Some(importer(&["intake-*"]).teammate),
                persona: None,
                teammates_dir: Some("/repo/teammates".into()),
                workdir: None,
                bin_overrides: Default::default(),
                report_to: horch_core::execution::ReportTarget::Orchestrator,
                worker_id: Some("w-ctl".into()),
                ledger_db: None,
                controller: None,
                backend: horch_core::runtime::Backend::Hc,
            })
            .unwrap();
        record_worker(&ctx, "skill-importer-1", ("sp1", "t3j"), digest);
        let c = pane_caller(&ctx)
            .unwrap()
            .expect("the hc pane resolves its caller");
        assert_eq!(c.role, "skill-importer-1");
        assert_eq!(c.worker_id.as_deref(), Some("w-ctl"));
        assert_eq!(c.teammate.spawn_only, vec!["intake-*".to_string()]);
    }

    #[test]
    fn only_a_sandboxed_caller_skips_the_sweep() {
        let mut boxed = importer(&[]);
        boxed.teammate.sandbox = Some(serde_json::Map::new());
        assert!(sandboxed(Some(&boxed)));
        assert!(!sandboxed(Some(&importer(&[]))));
        assert!(!sandboxed(None));
    }

    #[test]
    fn a_skipped_sweep_writes_no_stamp() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        std::fs::create_dir(&state).unwrap();
        let env = horch_core::runtime::MapEnv::new(tmp.path())
            .with("HOME", &tmp.path().to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy())
            .with(
                "HORCH_HERDR_BIN",
                &tmp.path().join("no-herdr").to_string_lossy(),
            );
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let stamp = state.join(".sweep-stamp");
        sweep_state(&ctx, true);
        assert!(!stamp.exists(), "a sandboxed spawn must not stamp");
        sweep_state(&ctx, false);
        assert!(stamp.exists(), "an unsandboxed spawn sweeps and stamps");
    }

    #[test]
    fn spawn_only_allows_a_matching_name_and_names_the_controller() {
        let c = importer(&["intake-*"]);
        let got = spawn_only_check(
            Some(&c),
            &args(Some("intake-auditor"), None),
            Some("/repo/teammates"),
            &outside_tree(),
        )
        .unwrap();
        assert_eq!(got.as_deref(), Some("skill-importer-1"));
    }

    #[test]
    fn spawn_only_refuses_a_name_that_matches_no_glob() {
        let c = importer(&["intake-*"]);
        let err = spawn_only_check(
            Some(&c),
            &args(Some("opus"), None),
            Some("/repo/teammates"),
            &outside_tree(),
        )
        .unwrap_err()
        .to_string();
        assert_eq!(
            err,
            "horch spawn refused: skill-importer-1 (teammate skill-importer) may spawn \
             only [intake-*], and 'opus' matches none"
        );
    }

    #[test]
    fn spawn_only_refuses_another_teammates_dir() {
        let c = importer(&["intake-*"]);
        for dir in [Some("/tmp/evil"), None] {
            let err = spawn_only_check(
                Some(&c),
                &args(Some("intake-auditor"), None),
                dir,
                &outside_tree(),
            )
            .unwrap_err()
            .to_string();
            assert!(
                err.starts_with(
                    "horch spawn refused: skill-importer-1 (teammate skill-importer) has \
                     spawn_only [intake-*], so HORCH_TEAMMATES_DIR="
                ),
                "{err}"
            );
        }
    }

    #[test]
    fn spawn_only_refuses_resume() {
        let c = importer(&["intake-*"]);
        let err = spawn_only_check(
            Some(&c),
            &args(None, Some("s-1")),
            Some("/repo/teammates"),
            &outside_tree(),
        )
        .unwrap_err()
        .to_string();
        assert_eq!(
            err,
            "horch spawn refused: skill-importer-1 (teammate skill-importer) has \
             spawn_only [intake-*], so --resume is refused"
        );
    }

    #[test]
    fn a_caller_without_spawn_only_is_unchanged() {
        let c = importer(&[]);
        for caller in [Some(&c), None] {
            for a in [args(Some("opus"), None), args(None, Some("s-1"))] {
                assert_eq!(
                    spawn_only_check(caller, &a, Some("/tmp/other"), &outside_tree()).unwrap(),
                    None
                );
            }
        }
    }

    #[test]
    fn mut_07_each_spawn_only_refusal_is_reached_alone() {
        let brief_text = "Read and follow /x/brief.md exactly.";
        let with_task = |mut a: SpawnArgs| {
            a.task = brief_text.into();
            a
        };
        let dir = Some("/repo/teammates");
        let refuse = |c: &Caller, a: &SpawnArgs, dir: Option<&str>, procs: &Procs| {
            spawn_only_check(Some(c), a, dir, procs)
                .err()
                .map(|e| e.to_string())
        };
        type Row<'a> = (
            &'a str,
            Caller,
            SpawnArgs,
            Option<&'a str>,
            SpawnArgs,
            Procs<'a>,
            String,
        );
        let rows: [Row; 5] = [
            (
                "--resume",
                importer(&["intake-*"]),
                args(Some("intake-auditor"), Some("s-1")),
                dir,
                args(Some("intake-auditor"), None),
                outside_tree(),
                "horch spawn refused: skill-importer-1 (teammate skill-importer) has \
                 spawn_only [intake-*], so --resume is refused"
                    .into(),
            ),
            (
                "HORCH_TEAMMATES_DIR",
                importer(&["intake-*"]),
                args(Some("intake-auditor"), None),
                Some("/tmp/evil"),
                args(Some("intake-auditor"), None),
                outside_tree(),
                "horch spawn refused: skill-importer-1 (teammate skill-importer) has \
                 spawn_only [intake-*], so HORCH_TEAMMATES_DIR=/tmp/evil is refused; its \
                 brief names /repo/teammates"
                    .into(),
            ),
            (
                "a name outside spawn_only",
                importer(&["intake-*"]),
                args(Some("opus"), None),
                dir,
                args(Some("intake-auditor"), None),
                outside_tree(),
                "horch spawn refused: skill-importer-1 (teammate skill-importer) may spawn \
                 only [intake-*], and 'opus' matches none"
                    .into(),
            ),
            (
                "task text from outside the recorded agent",
                importer_in_run(),
                with_task(args(Some("intake-writer"), None)),
                dir,
                args(Some("intake-writer"), None),
                outside_tree(),
                refuse_task_text(Some("intake-writer"), brief_text),
            ),
            (
                "task text from a controller in no ledger run",
                importer(&["intake-*"]),
                with_task(args(Some("intake-writer"), None)),
                dir,
                args(Some("intake-writer"), None),
                in_tree(),
                format!(
                    "{}\nskill-importer-1 is in no ledger run, so it sends no brief. Queue its \
                     work with horch ledger task \"<title>\" --persona skill-importer, then \
                     spawn skill-importer.",
                    refuse_task_text(Some("intake-writer"), brief_text)
                ),
            ),
        ];
        for (refusal, caller, refused, refused_dir, allowed, procs, want) in &rows {
            assert_eq!(
                refuse(caller, refused, *refused_dir, procs).as_deref(),
                Some(want.as_str()),
                "{refusal}"
            );
            assert_eq!(
                refuse(caller, allowed, dir, procs),
                None,
                "{refusal}: the same spawn without its cause"
            );
        }
    }

    struct WorkerSeat {
        tmp: tempfile::TempDir,
        ctx: RuntimeContext,
        mailbox: Mailbox,
    }

    fn worker_seat(role: &str) -> WorkerSeat {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        let env = horch_core::runtime::MapEnv::new(&project)
            .with("HOME", &tmp.path().join("home").to_string_lossy())
            .with(
                "HORCH_STATE_DIR",
                &tmp.path().join("state").to_string_lossy(),
            )
            .with("HORCH_PROJECT_DIR", &project.to_string_lossy())
            .with(
                "HORCH_HERDR_BIN",
                &tmp.path().join("no-herdr").to_string_lossy(),
            )
            .with("HERDR_PANE_ID", "p1")
            .with("HORCH_WORKSPACE_ID", "w1");
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let mailbox = Mailbox::in_context(&ctx, "w1");
        std::fs::create_dir_all(mailbox.dir()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(mailbox.dir(), std::fs::Permissions::from_mode(0o700))
                .unwrap();
        }
        mailbox.register_role(role, "p1").unwrap();
        WorkerSeat { tmp, ctx, mailbox }
    }

    fn importer_brief(resolved: Option<Teammate>) -> horch_core::messaging::brief::Brief {
        horch_core::messaging::brief::Brief {
            schema: 2,
            role: "skill-importer-1".into(),
            teammate: "skill-importer".into(),
            agent: "claude".into(),
            model: "opus".into(),
            record_id: "r1".into(),
            session: SessionMode::Fresh(None),
            task: String::new(),
            project_dir: "/repo".into(),
            state_dir: None,
            claude_bin: None,
            codex_bin: None,
            resolved,
            persona: None,
            teammates_dir: None,
            workdir: None,
            bin_overrides: Default::default(),
            report_to: horch_core::execution::ReportTarget::Orchestrator,
            worker_id: None,
            ledger_db: None,
            controller: None,
            backend: horch_core::runtime::Backend::Herdr,
        }
    }

    fn spawned_worker(role: &str, teammate: Teammate) -> WorkerSeat {
        let w = worker_seat(role);
        let mut brief = importer_brief(Some(teammate));
        brief.role = role.into();
        record_spawn(&w, &brief);
        w
    }

    fn record_spawn(w: &WorkerSeat, brief: &horch_core::messaging::brief::Brief) {
        let digest = w.mailbox.write_brief(brief).unwrap();
        record_worker(&w.ctx, &brief.role, ("w1", "p1"), digest);
    }

    fn record_worker(
        ctx: &RuntimeContext,
        role: &str,
        (workspace, pane): (&str, &str),
        brief: horch_core::digest::Digest,
    ) {
        let mut record = Record {
            record_id: "r1".into(),
            role: role.into(),
            workspace_id: Some(workspace.into()),
            pane_id: Some(pane.into()),
            brief: Some(brief),
            ..Record::default()
        };
        record.set_state(ExecutionStatus::Running);
        ExecutionStore::open_in(ctx)
            .unwrap()
            .update(|records| {
                records.retain(|r| r.record_id != record.record_id);
                records.push(record);
                Ok(())
            })
            .unwrap();
    }

    fn importer_teammate() -> Teammate {
        Roster::builtin()
            .unwrap()
            .require("skill-importer")
            .unwrap()
            .clone()
    }

    fn pane_caller(ctx: &RuntimeContext) -> Result<Option<Caller>> {
        seat(ctx)?.map_or(Ok(None), |seat| caller(ctx, &seat))
    }

    #[test]
    fn a_worker_whose_brief_changed_after_its_spawn_may_not_spawn() {
        let w = spawned_worker("skill-importer-1", importer_teammate());
        let c = pane_caller(&w.ctx).unwrap().expect("a caller");
        assert_eq!(c.teammate.spawn_only, importer_teammate().spawn_only);

        let later = importer_brief(Some(Teammate::default()));
        w.mailbox.write_brief(&later).unwrap();
        let err = refusal(pane_caller(&w.ctx));
        assert!(
            err.contains("is not the one that horch spawn wrote for this pane"),
            "{err}"
        );
    }

    #[test]
    fn a_worker_keeps_its_limits_when_its_registration_changes() {
        let w = spawned_worker("skill-importer-1", importer_teammate());
        let limited = || sandboxed(pane_caller(&w.ctx).unwrap().as_ref());
        std::fs::remove_file(w.mailbox.dir().join("skill-importer-1.id")).unwrap();
        assert!(limited(), "no file");
        w.mailbox.register_role("orchestrator", "p1").unwrap();
        assert!(limited(), "another role");
    }

    #[test]
    fn a_worker_that_ended_keeps_its_limits_while_its_pane_is_open() {
        let w = spawned_worker("skill-importer-1", importer_teammate());
        ExecutionStore::open_in(&w.ctx)
            .unwrap()
            .end_live("r1", ExecutionStatus::Done)
            .unwrap();
        assert!(sandboxed(pane_caller(&w.ctx).unwrap().as_ref()));
        w.mailbox.unregister("skill-importer-1");
        refusal(pane_caller(&w.ctx));
    }

    #[test]
    fn a_worker_whose_record_has_no_digest_may_not_spawn() {
        let w = spawned_worker("skill-importer-1", importer_teammate());
        ExecutionStore::open_in(&w.ctx)
            .unwrap()
            .update(|records| {
                records.iter_mut().for_each(|r| r.brief = None);
                Ok(())
            })
            .unwrap();
        let err = refusal(pane_caller(&w.ctx));
        assert!(err.contains("has no digest of its brief"), "{err}");
        assert!(err.contains("Ask the orchestrator"), "{err}");
    }

    fn unlimited(c: Option<&Caller>) -> bool {
        matches!(
            spawn_only_check(c, &args(Some("opus"), None), None, &outside_tree()),
            Ok(None)
        ) && !sandboxed(c)
    }

    fn refusal(r: Result<Option<Caller>>) -> String {
        let e = r.err().expect("refused");
        assert!(e.downcast_ref::<SpawnRefused>().is_some(), "{e:#}");
        e.to_string()
    }

    fn live_record(ctx: &RuntimeContext, role: &str, kind: &str, workspace: &str) {
        let mut record = Record {
            record_id: format!("r-{role}-{workspace}"),
            role: role.into(),
            kind: kind.into(),
            workspace_id: Some(workspace.into()),
            ..Record::default()
        };
        record.set_state(ExecutionStatus::Running);
        ExecutionStore::open_in(ctx)
            .unwrap()
            .update(|records| {
                records.push(record);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn mut_08_a_worker_pane_whose_brief_cannot_be_read_is_refused() {
        let w = worker_seat("skill-importer-1");
        let path = w.mailbox.dir().join("skill-importer-1.brief.json");
        std::fs::write(&path, "{ not a brief").unwrap();
        let err = refusal(pane_caller(&w.ctx));
        assert!(
            err.starts_with(
                "horch spawn refused: skill-importer-1 is a worker pane, and its brief cannot \
                 be read, so its spawn_only and sandbox limits are unknown ("
            ),
            "{err}"
        );
    }

    #[test]
    fn mut_08_a_worker_pane_whose_brief_is_gone_is_refused() {
        let w = worker_seat("skill-importer-1");
        assert_eq!(
            pane_caller(&w.ctx).unwrap().map(|c| c.role),
            None,
            "a pane that horch register named, with no spawn behind it"
        );
        live_record(&w.ctx, "skill-importer-1", "worker", "w2");
        assert_eq!(
            pane_caller(&w.ctx).unwrap().map(|c| c.role),
            None,
            "a worker of that name in another workspace"
        );
        live_record(&w.ctx, "skill-importer-1", "worker", "w1");
        let err = refusal(pane_caller(&w.ctx));
        assert!(
            err.starts_with("horch spawn refused: skill-importer-1 is a worker pane"),
            "{err}"
        );
    }

    #[test]
    fn mut_08_a_brief_without_a_resolved_teammate_takes_the_limits_of_its_roster_entry() {
        let w = worker_seat("skill-importer-1");
        let roster_entry = Roster::builtin()
            .unwrap()
            .require("skill-importer")
            .unwrap()
            .clone();
        assert!(!roster_entry.spawn_only.is_empty() && roster_entry.sandbox.is_some());

        record_spawn(&w, &importer_brief(None));
        let c = pane_caller(&w.ctx).unwrap().expect("a caller");
        assert_eq!(c.teammate, roster_entry);
        assert!(!unlimited(Some(&c)) && sandboxed(Some(&c)));

        let dir = w.tmp.path().join("brief-roster");
        std::fs::create_dir_all(&dir).unwrap();
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates/skill-importer.md"),
        )
        .unwrap()
        .replace("spawn_only: [", "spawn_only: [opus, ");
        std::fs::write(dir.join("skill-importer.md"), text).unwrap();
        let mut brief = importer_brief(None);
        brief.teammates_dir = Some(dir.to_string_lossy().into_owned());
        record_spawn(&w, &brief);
        let c = pane_caller(&w.ctx).unwrap().expect("a caller");
        assert_eq!(c.teammate.spawn_only[0], "opus", "the roster of the brief");

        let mut ghost = importer_brief(None);
        ghost.teammate = "ghost".into();
        record_spawn(&w, &ghost);
        let err = refusal(pane_caller(&w.ctx));
        assert!(
            err.starts_with(
                "horch spawn refused: the brief of skill-importer-1 has no resolved teammate, \
                 and the roster has no teammate 'ghost'"
            ),
            "{err}"
        );

        record_spawn(&w, &importer_brief(Some(roster_entry)));
        let c = pane_caller(&w.ctx).unwrap();
        assert!(
            !unlimited(c.as_ref()),
            "a resolved teammate keeps its limits"
        );
    }

    #[test]
    fn mut_08_the_orchestrator_pane_has_no_brief_and_no_limits() {
        let w = worker_seat("orchestrator");
        live_record(&w.ctx, "orchestrator", "orchestrator", "w1");
        let c = pane_caller(&w.ctx).unwrap();
        assert!(c.is_none() && unlimited(c.as_ref()));
    }

    #[test]
    fn trf_43_spawn_only_controller_may_send_a_brief() {
        let roster = Roster::builtin().unwrap();
        let importer_caller = importer_in_run();
        let mut a = args(Some("intake-writer"), None);
        a.task = "Read and follow /x/brief.md exactly.".into();
        let controller = spawn_only_check(
            Some(&importer_caller),
            &a,
            Some("/repo/teammates"),
            &in_tree(),
        )
        .unwrap();
        assert_eq!(controller.as_deref(), Some("skill-importer-1"));
        let target = roster.get("intake-writer");
        assert_eq!(target.unwrap().horch_access, HorchAccess::Report);
        check_task_text(&a, controller.as_deref(), target).unwrap();
        check_task_text(&args(Some("opus"), None), None, roster.get("opus")).unwrap();
    }

    #[test]
    fn trf_43_a_spoofed_pane_id_cannot_send_a_brief() {
        let mut a = args(Some("intake-writer"), None);
        a.task = "Read and follow /x/brief.md exactly.".into();
        let want = refuse_task_text(Some("intake-writer"), &a.task);
        let spoofed = spawn_only_check(
            Some(&importer_in_run()),
            &a,
            Some("/repo/teammates"),
            &outside_tree(),
        )
        .unwrap_err()
        .to_string();
        assert_eq!(spoofed, want);
        let mut unrecorded = importer_in_run();
        unrecorded.agent = None;
        let err = spawn_only_check(Some(&unrecorded), &a, Some("/repo/teammates"), &in_tree())
            .unwrap_err()
            .to_string();
        assert_eq!(err, want);
        let plain = args(Some("intake-writer"), None);
        let got = spawn_only_check(
            Some(&importer_in_run()),
            &plain,
            Some("/repo/teammates"),
            &outside_tree(),
        )
        .unwrap();
        assert_eq!(got.as_deref(), Some("skill-importer-1"));
    }

    #[cfg(unix)]
    #[test]
    fn the_command_to_queue_the_work_of_a_controller_quotes_the_teammate() {
        let mut caller = importer(&["intake-*"]);
        caller.teammate.name = "a $(b) `c` d'e".into();
        let mut a = args(Some("intake-writer"), None);
        a.task = "Read the brief.".into();
        let err = spawn_only_check(Some(&caller), &a, Some("/repo/teammates"), &in_tree())
            .unwrap_err()
            .to_string();
        let word = "'a $(b) `c` d'\\''e'";
        let command = format!("--persona {word}, then spawn {word}.");
        assert!(err.ends_with(&command), "{err}");
    }

    #[test]
    fn trf_43_a_controller_outside_every_run_cannot_send_a_brief() {
        let mut a = args(Some("intake-writer"), None);
        a.task = "Read and follow /x/brief.md exactly.".into();
        let err = spawn_only_check(
            Some(&importer(&["intake-*"])),
            &a,
            Some("/repo/teammates"),
            &in_tree(),
        )
        .unwrap_err()
        .to_string();
        let want = format!(
            "{}\nskill-importer-1 is in no ledger run, so it sends no brief. Queue its work with \
             horch ledger task \"<title>\" --persona skill-importer, then spawn skill-importer.",
            refuse_task_text(Some("intake-writer"), &a.task)
        );
        assert_eq!(err, want);
    }

    #[test]
    fn trf_43_the_caller_must_descend_from_the_recorded_agent() {
        assert!(tree_check(42, Some(AGENT)), "a grandchild of the agent");
        assert!(tree_check(40, Some(AGENT)), "the agent itself");
        assert!(!tree_check(91, Some(AGENT)), "another process tree");
        assert!(!tree_check(99, Some(AGENT)), "an unreadable parent");
        let reused = Recorded {
            pid: 40,
            started: Some(8),
        };
        assert!(!tree_check(42, Some(reused)), "the pid names a new process");
        let unknown = Recorded {
            pid: 40,
            started: None,
        };
        assert!(!tree_check(42, Some(unknown)), "no recorded start time");
        assert!(!tree_check(42, None), "no recorded agent");
    }

    #[test]
    fn trf_43_a_blocked_agent_query_uses_the_sandbox_safe_query() {
        let parent = |pid: u32| match pid {
            41 => Some(40),
            42 => Some(41),
            _ => None,
        };
        let procs = Procs {
            me: 42,
            parent: &parent,
            same: &|_, _| false,
            same_fallback: &|pid, started| (pid, started) == (40, 7),
        };
        assert!(runs_in(Some(AGENT), &procs));
    }

    #[test]
    #[ignore = "a probe run by hand inside a worker's sandbox"]
    fn trf_43_probe_runs_in_from_env() {
        let read = |name: &str| {
            std::env::var(name)
                .unwrap_or_else(|_| panic!("set {name}"))
                .parse::<u64>()
                .unwrap_or_else(|e| panic!("{name}: {e}"))
        };
        let agent = u32::try_from(read("HORCH_PROBE_AGENT_PID")).unwrap();
        let started = read("HORCH_PROBE_AGENT_STARTED");
        let procs = Procs::os();
        println!(
            "agent {agent} started {started}: same={} same_fallback={}",
            (procs.same)(agent, started),
            (procs.same_fallback)(agent, started),
        );
        let mut pid = procs.me;
        for _ in 0..MAX_TREE_DEPTH {
            let parent = (procs.parent)(pid);
            println!("pid {pid}: parent={parent:?}");
            match parent {
                Some(p) if p != pid && p > 0 && pid != agent => pid = p,
                _ => break,
            }
        }
        let passed = runs_in(
            Some(Recorded {
                pid: agent,
                started: Some(started),
            }),
            &procs,
        );
        println!("runs_in={passed}");
        assert!(passed);
    }

    #[test]
    #[ignore = "a probe run by hand inside a worker's sandbox"]
    fn trf_43_probe_spawn_checks_from_env() {
        let ctx = RuntimeContext::from_env(&horch_core::runtime::ProcessEnv).unwrap();
        let target = std::env::var("HORCH_PROBE_TARGET").unwrap_or("intake-auditor".into());
        println!(
            "pane={:?} workspace={:?}",
            ctx.herdr.pane, ctx.herdr.workspace
        );
        println!("herdr bin={:?}", ctx.bins.harness.herdr);
        if let Some(pane) = ctx.herdr.pane.as_ref() {
            match PaneHost::of(&ctx).pane_get(pane.as_str()) {
                Ok(info) => {
                    println!(
                        "pane_get: pane_id={:?} workspace_id={:?}",
                        info.pane_id, info.workspace_id
                    );
                    let workspace = info
                        .workspace_id
                        .clone()
                        .or_else(|| ctx.herdr.workspace.as_ref().map(|w| w.to_string()));
                    println!("workspace={workspace:?}");
                    if let Some(workspace) = workspace {
                        let mailbox = Mailbox::in_context(&ctx, &workspace);
                        println!("roles={:?}", mailbox.roles());
                    }
                    if let Some(seat) = seat(&ctx).unwrap() {
                        println!("role={:?}", seat.role);
                        match seat.record.as_ref().map(|r| seat.mailbox.recorded_brief(r)) {
                            Some(Ok(b)) => println!(
                                "brief: worker_id={:?} resolved={:?} teammates_dir={:?}",
                                b.worker_id,
                                b.resolved.as_ref().map(|t| t.name.clone()),
                                b.teammates_dir
                            ),
                            Some(Err(e)) => println!("recorded_brief: {e:#}"),
                            None => println!("no session record names this pane"),
                        }
                    }
                }
                Err(e) => println!("pane_get: {e:#}"),
            }
        }
        let caller = pane_caller(&ctx).unwrap();
        println!(
            "caller: role={:?} worker_id={:?} agent={:?}",
            caller.as_ref().map(|c| c.role.clone()),
            caller.as_ref().and_then(|c| c.worker_id.clone()),
            caller.as_ref().and_then(|c| c.agent)
        );
        let roster_dir = crate::cmd::path_text(ctx.bins.roster_override.as_deref());
        println!("roster_dir={roster_dir:?}");
        let mut a = args(Some(&target), None);
        a.task = "Read and follow /x/brief.md exactly.".into();
        let controller = spawn_only_check(caller.as_ref(), &a, roster_dir.as_deref(), &Procs::os());
        println!("spawn_only_check={controller:?}");
        let roster = crate::cmd::load_roster(&ctx, roster_dir.as_deref());
        let teammate = roster.as_ref().ok().and_then(|r| r.get(&target));
        println!(
            "roster ok={} target found={} horch_access={:?}",
            roster.is_ok(),
            teammate.is_some(),
            teammate.map(|t| t.horch_access)
        );
        let controller = controller.unwrap();
        let checked = check_task_text(&a, controller.as_deref(), teammate);
        println!("check_task_text={checked:?}");
        checked.unwrap();
    }

    #[test]
    fn trf_43_the_os_process_tree_names_the_parent() {
        let me = std::process::id();
        let parent = horch_core::procid::parent(me).expect("this process has a parent");
        assert_ne!(parent, me);
        let started = horch_core::procid::start_time(parent);
        let agent = Recorded {
            pid: parent,
            started,
        };
        assert!(runs_in(Some(agent), &Procs::os()));
        let mut child = std::process::Command::new("sleep")
            .arg("5")
            .spawn()
            .unwrap();
        let other = Recorded {
            pid: child.id(),
            started: horch_core::procid::start_time(child.id()),
        };
        let in_child = runs_in(Some(other), &Procs::os());
        let _ = child.kill();
        let _ = child.wait();
        assert!(!in_child, "a child is no ancestor");
    }

    #[test]
    fn trf_43_task_text_refused_outside_spawn_only() {
        let roster = Roster::builtin().unwrap();
        let brief = |teammate: Option<&str>, resume: Option<&str>| {
            let mut a = args(teammate, resume);
            a.task = "fix Bob's auth".into();
            a
        };
        let refused = |a: &SpawnArgs, controller: Option<&str>, target: Option<&Teammate>| {
            let err = check_task_text(a, controller, target)
                .unwrap_err()
                .to_string();
            assert_eq!(err, refuse_task_text(a.teammate.as_deref(), &a.task));
            assert!(
                err.contains("horch ledger task 'fix Bob'\\''s auth'"),
                "{err}"
            );
        };
        let writer = brief(Some("intake-writer"), None);
        refused(&writer, None, roster.get("intake-writer"));
        let opus = brief(Some("opus"), None);
        refused(&opus, Some("skill-importer-1"), roster.get("opus"));
        refused(&brief(Some("nobody"), None), Some("skill-importer-1"), None);
        refused(
            &brief(None, Some("s-1")),
            Some("skill-importer-1"),
            roster.get("intake-writer"),
        );
        let plain = importer(&[]);
        let controller = spawn_only_check(
            Some(&plain),
            &writer,
            Some("/repo/teammates"),
            &outside_tree(),
        )
        .unwrap();
        assert_eq!(controller, None);
        refused(&writer, controller.as_deref(), roster.get("intake-writer"));
    }

    #[test]
    fn extra_positionals_are_rejected_rather_than_silently_dropped() {
        assert!(
            resolve_positionals(&["sonnet".into(), "task".into(), "extra".into()], None).is_err()
        );
        assert!(resolve_positionals(&["task".into(), "extra".into()], Some("s-1")).is_err());
    }
}

#[cfg(test)]
mod trf_41_tests {
    use std::path::Path;

    use horch_core::ids::TeammateName;
    use horch_core::routing::decision::{PoolLine, RoutingMode};
    use horch_core::routing::quota::State;
    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::runs::{self, NewRun, Run};
    use horch_core::taskledger::tasks::{self, NewTask};
    use horch_core::taskledger::Store;

    use super::*;

    fn provenance(requested: &str, resolved: &str, reason: Option<&str>) -> RoutingProvenance {
        RoutingProvenance {
            requested: TeammateName::new(requested).unwrap(),
            resolved: TeammateName::new(resolved).unwrap(),
            fallback_index: (requested != resolved).then_some(0),
            pool: "codex".into(),
            pool_state: State::Ok,
            reason: reason.map(str::to_string),
            mode: RoutingMode::Auto,
        }
    }

    fn refusal() -> RoutingDecision {
        RoutingDecision::Refuse {
            requested: "opus".into(),
            reason: "every pool is exhausted".into(),
            pools: vec![
                PoolLine {
                    pool: "claude".into(),
                    state: "exhausted".into(),
                    detail: "7d 100%".into(),
                },
                PoolLine {
                    pool: "codex".into(),
                    state: "exhausted".into(),
                    detail: "7d 99%".into(),
                },
            ],
        }
    }

    fn world() -> (tempfile::TempDir, RuntimeContext, Store, Run) {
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
        store
            .immediate(|tx| {
                tasks::add(
                    tx,
                    &run,
                    &NewTask::work("alpha", "tickets/alpha.md", "opus"),
                    Actor::Orchestrator,
                )
            })
            .unwrap();
        (dir, ctx, store, run)
    }

    fn gate_events(store: &Store, run: &Run) -> Vec<(String, String, Option<String>, String)> {
        let mut stmt = store
            .conn()
            .prepare(
                "SELECT actor, kind, worker_id, text FROM events
                 WHERE run_id = ?1 AND text LIKE 'spawn gate:%' ORDER BY event_id",
            )
            .unwrap();
        stmt.query_map([&run.run_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    #[test]
    fn trf_41_a_note_records_the_teammate_its_pool_and_the_note() {
        let rec = GateRecord::spoken(&provenance("opus", "opus", Some("claude 7d 91%")));
        assert_eq!(
            rec.text(),
            "spawn gate: teammate=opus outcome=NOTE pool=codex reason=claude 7d 91%"
        );
    }

    #[test]
    fn trf_41_a_substitution_records_the_requested_teammate_and_the_one_that_runs() {
        let rec = GateRecord::spoken(&provenance("opus", "codex-sol", Some("claude 7d 100%")));
        assert_eq!(rec.outcome, "SUBSTITUTED");
        assert_eq!(rec.teammate, "opus");
        assert_eq!(rec.reason, "runs on codex-sol: claude 7d 100%");
    }

    #[test]
    fn trf_41_a_refusal_records_every_closed_pool() {
        let rec = GateRecord::refused(&refusal()).unwrap();
        assert_eq!(
            rec.text(),
            "spawn gate: teammate=opus outcome=REFUSED pool=claude,codex reason=every pool is exhausted"
        );
        let err: anyhow::Error = SpawnError::Refused {
            decision: refusal(),
            line: "REFUSED: opus cannot start.".into(),
        }
        .into();
        assert_eq!(GateRecord::of(&Err(err)), Some(rec));
    }

    #[test]
    fn trf_41_a_failure_that_is_not_a_gate_decision_records_nothing() {
        assert_eq!(GateRecord::of(&Err(anyhow::anyhow!("herdr is gone"))), None);
        let spawn = RoutingDecision::Spawn {
            teammate: "opus".into(),
        };
        assert_eq!(GateRecord::refused(&spawn), None);
    }

    #[test]
    fn trf_41_each_decision_is_1_ledger_event_about_the_run_and_the_worker() {
        let (_dir, ctx, store, run) = world();
        let about = Some((run.run_id.as_str(), "w-1"));
        record_gate(
            &ctx,
            about,
            &GateRecord::spoken(&provenance("opus", "opus", Some("n"))),
        );
        record_gate(&ctx, about, &GateRecord::refused(&refusal()).unwrap());
        let events = gate_events(&store, &run);
        assert_eq!(events.len(), 2, "{events:?}");
        for (actor, kind, worker, _) in &events {
            assert_eq!(
                (actor.as_str(), kind.as_str(), worker.as_deref()),
                ("horch", "note", Some("w-1"))
            );
        }
        assert!(events[0].3.contains("outcome=NOTE"));
        assert!(events[1].3.contains("outcome=REFUSED"));
    }

    #[test]
    fn trf_41_the_record_never_changes_routing() {
        let (_dir, ctx, store, run) = world();
        let before = tasks::plan_workers(store.conn(), &run.run_id).unwrap();
        let about = Some((run.run_id.as_str(), "w-1"));
        record_gate(&ctx, about, &GateRecord::refused(&refusal()).unwrap());
        record_gate(
            &ctx,
            about,
            &GateRecord::spoken(&provenance("opus", "codex-sol", None)),
        );
        assert_eq!(gate_events(&store, &run).len(), 2);
        assert_eq!(
            tasks::plan_workers(store.conn(), &run.run_id).unwrap(),
            before
        );
        let src = include_str!("../../../horch-core/src/routing/decision.rs");
        assert!(
            !src.contains("events"),
            "the gate must not read ledger events"
        );
    }

    #[test]
    fn trf_41_a_ledger_that_cannot_be_written_does_not_fail_the_spawn() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("no-dir").join("x").join("ledger.sqlite3");
        std::fs::write(dir.path().join("no-dir"), "a file, not a directory").unwrap();
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with(
                    "HORCH_STATE_DIR",
                    dir.path().join("state").to_str().unwrap(),
                )
                .with("HORCH_LEDGER_DB", bad.to_str().unwrap()),
        )
        .unwrap();
        record_gate(&ctx, None, &GateRecord::refused(&refusal()).unwrap());
    }
}

#[cfg(test)]
mod invocation_tests {
    use horch_core::execution::store::ExecutionStore;
    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::runs::{self, NewRun};
    use horch_core::taskledger::tasks::{self, NewTask};
    use horch_core::taskledger::workers;
    use serde_json::json;

    use super::*;

    const SECRET: &str = "SENTINEL-CONTENT fix it";

    struct World {
        dir: tempfile::TempDir,
        env: MapEnv,
    }

    fn pool(used: f64) -> serde_json::Value {
        let windows: Vec<_> = [("5h", 300), ("7d", 10080)]
            .into_iter()
            .map(|(name, minutes)| {
                json!({"name": name, "minutes": minutes, "scope_model": null, "used": used,
                       "resets_at": "2099-01-01T00:00:00Z"})
            })
            .collect();
        json!({"state": "?", "observed_at": horch_core::clock::now_stamp(),
               "source": "get_usage", "windows": windows})
    }

    const HERDR: &str = r#"#!/bin/sh
case "$*" in
'pane get p1') echo '{"result":{"pane":{"pane_id":"p1","workspace_id":"w1"}}}' ;;
'pane split p1 '*) echo '{"result":{"pane":{"pane_id":"p2"}}}' ;;
'pane run '*) : START ;;
warm*) ;;
*) exit 1 ;;
esac
"#;

    impl World {
        fn new(claude: f64, codex: f64) -> World {
            let dir = tempfile::tempdir().unwrap();
            let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
            let quota = json!({"schema": 1, "written_at": horch_core::clock::now_stamp(),
                "pools": {"claude": pool(claude), "codex": pool(codex)}});
            std::fs::write(path("quota.json"), quota.to_string()).unwrap();
            std::fs::create_dir(path("repo")).unwrap();
            let env = MapEnv {
                exe: Some("/opt/horch/bin/horch".into()),
                ..MapEnv::new(dir.path().join("repo"))
                    .with("HOME", &path("home"))
                    .with("HORCH_STATE_DIR", &path("state"))
                    .with("HORCH_DATA_DIR", &path("data"))
                    .with("HORCH_LEDGER_DB", &path("ledger.sqlite3"))
                    .with("HORCH_PROJECT_DIR", &path("repo"))
                    .with("HORCH_QUOTA_FILE", &path("quota.json"))
                    .with("HORCH_HERDR_BIN", &path("herdr"))
                    .with("HORCH_CODEX_BIN", &path("no-codex"))
                    .with("HORCH_WORKSPACE_ID", "w1")
                    .with("HORCH_SPAWN_WAIT_MS", "0")
            };
            let w = World { dir, env };
            w.herdr(HERDR);
            w
        }

        fn herdr(&self, script: &str) {
            let bin = self.dir.path().join("herdr");
            let warm = crate::test_support::write_warmed(&bin, script, &["warm"]);
            assert!(warm.status.success());
        }

        fn with(mut self, key: &str, value: &str) -> World {
            self.env = self.env.with(key, value);
            self
        }

        fn ctx(&self) -> RuntimeContext {
            RuntimeContext::from_env(&self.env).unwrap()
        }

        fn store(&self) -> horch_core::taskledger::Store {
            horch_core::taskledger::open(&self.ctx()).unwrap()
        }

        fn run(&self, personas: &[&str]) -> runs::Run {
            let mut store = self.store();
            store
                .immediate(|tx| {
                    let run = runs::create(
                        tx,
                        &self.dir.path().join("repo"),
                        &NewRun {
                            slug: "r1".into(),
                            workspace_id: Some("w1".into()),
                            ..Default::default()
                        },
                    )?;
                    for p in personas {
                        let task = NewTask::work("alpha", "tickets/alpha.md", p);
                        tasks::add(tx, &run, &task, Actor::Orchestrator)?;
                    }
                    Ok(run)
                })
                .unwrap()
        }

        fn spawn(&self, args: SpawnArgs) -> Result<String> {
            spawn(&self.ctx(), args)
        }

        fn text(&self) -> String {
            let Ok(files) = std::fs::read_dir(self.dir.path().join("state/telemetry")) else {
                return String::new();
            };
            files
                .map(|f| f.unwrap().path())
                .filter(|p| p.to_string_lossy().contains("/invocations-"))
                .map(|p| std::fs::read_to_string(p).unwrap())
                .collect()
        }

        fn rows(&self) -> Vec<Invocation> {
            self.text()
                .lines()
                .map(|l| serde_json::from_str(l).unwrap())
                .collect()
        }

        fn only(&self) -> Invocation {
            let mut rows = self.rows();
            assert_eq!(rows.len(), 1, "{rows:#?}");
            rows.remove(0)
        }

        fn records(&self) -> Vec<Record> {
            ExecutionStore::open_in(&self.ctx())
                .unwrap()
                .read()
                .unwrap()
        }

        fn add_record(&self, record: Record) {
            ExecutionStore::open_in(&self.ctx())
                .unwrap()
                .start(Record {
                    project: self.env.vars.get("HORCH_PROJECT_DIR").cloned(),
                    ..record
                })
                .unwrap();
        }
    }

    fn args(teammate: Option<&str>) -> SpawnArgs {
        SpawnArgs {
            teammate: teammate.map(str::to_string),
            task: String::new(),
            resume: None,
            phase: None,
            effort: None,
            model: None,
            role: None,
            from_pane: Some("p1".into()),
            direction: Direction::Right,
            tiling: TilingMode::Disabled,
            exact: false,
            force: false,
            replaces: None,
            run: None,
        }
    }

    fn in_run(teammate: &str) -> SpawnArgs {
        SpawnArgs {
            run: Some("r1".into()),
            ..args(Some(teammate))
        }
    }

    fn resume(key: &str) -> SpawnArgs {
        SpawnArgs {
            resume: Some(key.into()),
            ..args(None)
        }
    }

    fn old_record(id: &str) -> Record {
        Record {
            record_id: id.into(),
            session_id: Some("s-1".into()),
            agent: "claude".into(),
            tier: "opus".into(),
            model: "opus".into(),
            role: "opus-9".into(),
            ..Record::default()
        }
    }

    #[test]
    fn a_spawn_in_a_run_records_1_spawned_row_and_the_run_of_the_record() {
        let w = World::new(0.1, 0.1);
        w.run(&["opus"]);
        w.spawn(in_run("opus")).unwrap();
        let row = w.only();
        let record = w.records().remove(0);
        assert_eq!(row.outcome, InvocationOutcome::Spawned);
        assert_eq!(row.requested, "opus");
        assert_eq!(row.ran_as.as_deref(), Some("opus"));
        assert_eq!(row.agent.as_deref(), Some("claude"));
        assert_eq!(row.model, Some(record.model));
        assert_eq!(row.effort, record.effort);
        assert_eq!(row.phase, record.phase.map(|p| p.to_string()));
        assert_eq!(
            (row.pool.as_deref(), row.pool_state.as_deref()),
            (Some("claude"), Some("ok"))
        );
        assert_eq!(row.ran_pool.as_deref(), Some("claude"));
        assert_eq!(row.mode, InvocationMode::Fresh);
        assert_eq!(row.by, InvokedBy::Operator);
        assert_eq!(row.run.as_deref(), Some("r1"));
        assert_eq!(record.run.as_deref(), Some("r1"));
        assert_eq!(row.record_id, Some(record.record_id));
        assert_eq!(row.role.as_deref(), Some("opus-1"));
        assert_eq!(row.workspace.as_deref(), Some("w1"));
        assert_eq!(row.project.as_ref(), w.env.vars.get("HORCH_PROJECT_DIR"));
        assert_eq!(row.flags, [""; 0]);
        assert!(row.launch_ms.is_some());
    }

    const RUNS_ON: &str =
        "primary harness `codex` model `gpt-6.2-sol` effort `high`, fallback model `sonnet`";

    fn queue_on(w: &World, runs_on: &str) -> (runs::Run, String) {
        let run = w.run(&[]);
        let mut task = NewTask::work("alpha", "tickets/alpha.md", "opus");
        task.fallback = Some("opus".into());
        task.ticket_snapshot = Some(format!(
            "# 01: A\n\n<!-- horch-ticket: 1 -->\n\
             **Persona:** primary `opus`, fallback `opus` · **Parallel:** yes\n\
             **Runs on:** {runs_on}\n**Kind:** docs\n**Own:** `docs/a.md`\n"
        ));
        let task = w
            .store()
            .immediate(|tx| tasks::add(tx, &run, &task, Actor::Orchestrator))
            .unwrap();
        (run, task.task_id)
    }

    fn started(w: &World) -> [Option<String>; 4] {
        let record = w.records().remove(0);
        assert_eq!(record.tier, "opus");
        let target = w
            .store()
            .conn()
            .query_row(
                "SELECT target_task_id FROM workers ORDER BY rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        [
            Some(record.agent),
            Some(record.model),
            record.effort,
            target,
        ]
    }

    fn on_codex(task: &str) -> [Option<String>; 4] {
        ["codex", "gpt-6.2-sol", "high", task].map(|v| Some(v.to_string()))
    }

    #[test]
    fn a_spawn_by_hand_runs_on_what_the_next_ticket_names() {
        let w = World::new(0.1, 0.1);
        let (_, task) = queue_on(&w, RUNS_ON);
        w.spawn(in_run("opus")).unwrap();
        assert_eq!(started(&w), on_codex(&task));
        let row = w.only();
        assert_eq!(row.outcome, InvocationOutcome::Spawned);
        assert_eq!(row.pool.as_deref(), Some("codex"));
    }

    #[test]
    fn a_spawn_by_horch_runs_on_what_its_ticket_names() {
        let mut w = World::new(0.1, 0.1);
        let (_, task) = queue_on(&w, RUNS_ON);
        w = w.with("HORCH_CLAIM_TARGET", &task);
        w.spawn(in_run("opus")).unwrap();
        assert_eq!(started(&w), on_codex(&task));
    }

    #[test]
    fn a_replacement_runs_on_what_the_ticket_of_the_old_worker_names() {
        let w = World::new(0.1, 0.1);
        let (run, task) = queue_on(&w, RUNS_ON);
        let mut replacement = in_run("opus");
        replacement.replaces = Some(ended_worker(&w, &run));
        w.spawn(replacement).unwrap();
        assert_eq!(started(&w), on_codex(&task));
    }

    #[test]
    fn a_ticket_on_its_fallback_runs_on_the_fallback_part() {
        let w = World::new(0.1, 0.1);
        let (_, task) = queue_on(&w, RUNS_ON);
        let queued = tasks::get(w.store().conn(), &task).unwrap();
        w.store()
            .immediate(|tx| tasks::fallback(tx, &queued, "codex is empty"))
            .unwrap();
        w.spawn(in_run("opus")).unwrap();
        let [agent, model, _, target] = started(&w);
        assert_eq!(agent.as_deref(), Some("claude"));
        assert_eq!(model.as_deref(), Some("sonnet"));
        assert_eq!(target, Some(task));
    }

    #[test]
    fn an_exhausted_pool_of_the_choice_refuses_and_never_substitutes() {
        let w = World::new(0.1, 1.0);
        queue_on(&w, RUNS_ON);
        w.spawn(in_run("opus")).unwrap_err();
        let row = w.only();
        assert_eq!(row.outcome, InvocationOutcome::Refused);
        assert!(row.reason.unwrap().starts_with("REFUSED: opus"));
        assert_eq!(row.pool.as_deref(), Some("codex"));
    }

    #[test]
    fn a_flag_against_the_ticket_and_an_unknown_model_are_refused_with_the_repair() {
        let asks = |runs_on: &str, model: Option<&str>, effort: Option<&str>| {
            let w = World::new(0.1, 0.1);
            queue_on(&w, runs_on);
            let refused = w.spawn(SpawnArgs {
                model: model.map(str::to_string),
                effort: effort.map(str::to_string),
                ..in_run("opus")
            });
            assert_eq!(w.only().record_id, None, "no session starts");
            refused.unwrap_err().to_string()
        };
        for refused in [
            asks(RUNS_ON, Some("gpt-6.1-terra"), None),
            asks(RUNS_ON, None, Some("low")),
        ] {
            assert!(refused.contains("horch ledger refresh T-1"), "{refused}");
        }
        let refused = asks("primary model `opus-9`", None, None);
        assert!(refused.contains("T-1"), "{refused}");
        assert!(refused.contains("no model 'opus-9'"), "{refused}");
    }

    #[test]
    fn a_substitution_names_both_teammates_and_both_pools() {
        let w = World::new(1.0, 0.1);
        w.spawn(args(Some("researcher"))).unwrap();
        let row = w.only();
        assert_eq!(row.outcome, InvocationOutcome::Substituted);
        assert_eq!(row.requested, "researcher");
        assert_eq!(row.ran_as.as_deref(), Some("codex-sol"));
        assert_eq!(row.pool.as_deref(), Some("claude"));
        assert_eq!(row.pool_state.as_deref(), Some("exhausted"));
        assert_eq!(row.ran_pool.as_deref(), Some("codex"));
        assert_eq!(row.agent.as_deref(), Some("codex"));
        assert!(row.reason.unwrap().starts_with("claude "));
    }

    #[test]
    fn a_gate_refusal_records_the_refusal_line_and_no_record() {
        let w = World::new(1.0, 1.0);
        w.spawn(args(Some("researcher"))).unwrap_err();
        let row = w.only();
        assert_eq!(row.outcome, InvocationOutcome::Refused);
        assert!(row.reason.unwrap().starts_with("REFUSED: researcher"));
        assert_eq!((row.ran_as, row.ran_pool), (None, None));
        assert_eq!((row.record_id, row.role), (None, None));
        assert_eq!(row.pool.as_deref(), Some("claude"));
        assert_eq!(row.pool_state.as_deref(), Some("exhausted"));
    }

    #[test]
    fn a_spawn_over_the_plan_is_refused_with_the_pool_of_the_teammate() {
        let w = World::new(0.1, 0.1);
        w.run(&[]);
        w.spawn(in_run("opus")).unwrap_err();
        let row = w.only();
        assert_eq!(row.outcome, InvocationOutcome::Refused);
        assert!(row.reason.unwrap().contains("0 startable task(s)"));
        assert_eq!(row.run.as_deref(), Some("r1"));
        assert_eq!(row.agent.as_deref(), Some("claude"));
        assert_eq!(row.pool.as_deref(), Some("claude"));
        assert_eq!(row.ran_as, None);
    }

    #[test]
    fn each_resume_refusal_is_refused_and_an_unknown_record_fails() {
        let w = World::new(0.1, 0.1);
        w.add_record(Record {
            kind: horch_core::execution::legacy::KIND_ORCHESTRATOR.into(),
            ..old_record("rec-orch")
        });
        w.add_record(Record {
            round_id: Some("round-1".into()),
            ..old_record("rec-round")
        });
        for key in ["rec-orch", "rec-round", "rec-none"] {
            w.spawn(resume(key)).unwrap_err();
        }
        let got: Vec<_> = w
            .rows()
            .into_iter()
            .map(|r| (r.requested, r.mode, r.outcome))
            .collect();
        let resume = InvocationMode::Resume;
        assert_eq!(
            got,
            [
                ("opus".into(), resume, InvocationOutcome::Refused),
                ("opus".into(), resume, InvocationOutcome::Refused),
                ("unknown".into(), resume, InvocationOutcome::LaunchFailed),
            ]
        );
    }

    #[test]
    fn a_resume_of_a_record_that_only_an_old_file_has_names_the_way_out() {
        let w = World::new(0.1, 0.1);
        let store = ExecutionStore::open_in(&w.ctx()).unwrap();
        let old = ExecutionStore::render_json(&[old_record("rec-old")]).unwrap();
        std::fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        std::fs::write(store.path(), old).unwrap();
        let refused = w.spawn(resume("rec-old")).unwrap_err().to_string();
        assert!(refused.contains("only the old session file"), "{refused}");
        assert!(refused.contains("horch ledger import"), "{refused}");
        assert!(
            w.records().iter().all(|r| r.role == "opus-9"),
            "no session started"
        );
    }

    #[test]
    fn a_resumed_session_records_the_resume_mode() {
        let w = World::new(0.1, 0.1);
        w.add_record(old_record("rec-1"));
        ExecutionStore::open_in(&w.ctx())
            .unwrap()
            .end_live("rec-1", ExecutionStatus::Done)
            .unwrap();
        w.spawn(resume("rec-1")).unwrap();
        let row = w.only();
        assert_eq!(row.mode, InvocationMode::Resume);
        assert_eq!(row.outcome, InvocationOutcome::Spawned);
        assert_eq!(row.requested, "opus");
        assert_eq!(row.record_id.as_deref(), Some("rec-1"));
        assert_eq!(row.pool_state, None, "a resume runs no gate");
    }

    #[test]
    fn a_replacement_names_the_worker_and_its_task() {
        let w = World::new(0.1, 0.1);
        let run = w.run(&["opus"]);
        let old = ended_worker(&w, &run);
        let mut a = in_run("opus");
        a.replaces = Some(old.clone());
        w.spawn(a).unwrap();
        let row = w.only();
        assert_eq!(row.mode, InvocationMode::Replace);
        assert_eq!(row.replaces, Some(old));
        assert_eq!(row.task.as_deref(), Some("T-1"));
    }

    fn ended_worker(w: &World, run: &runs::Run) -> String {
        let mut store = w.store();
        let id = store
            .immediate(|tx| {
                workers::insert(
                    tx,
                    &workers::NewWorker {
                        run_id: run.run_id.clone(),
                        persona: "opus".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let task = &tasks::of_run(store.conn(), &run.run_id).unwrap()[0];
        store
            .conn()
            .execute(
                "UPDATE workers SET status = 'stopped', task_id = ?2 WHERE worker_id = ?1",
                [&id, &task.task_id],
            )
            .unwrap();
        id
    }

    #[test]
    fn a_failed_pane_split_is_a_launch_failure_with_its_record() {
        let w = World::new(0.1, 0.1).with("HORCH_FAULT", "fail-pane-split");
        w.spawn(args(Some("opus"))).unwrap_err();
        let row = w.only();
        assert_eq!(row.outcome, InvocationOutcome::LaunchFailed);
        assert!(row.reason.unwrap().contains("failed splitting a pane"));
        assert_eq!(row.ran_as.as_deref(), Some("opus"));
        assert_eq!(row.ran_pool, None);
        assert_eq!(row.record_id, Some(w.records().remove(0).record_id));
        assert_eq!(row.role.as_deref(), Some("opus-1"));
    }

    #[test]
    fn a_planning_error_is_a_launch_failure_without_a_record() {
        let w = World::new(0.1, 0.1);
        w.spawn(args(Some("nobody"))).unwrap_err();
        let row = w.only();
        assert_eq!(row.outcome, InvocationOutcome::LaunchFailed);
        assert_eq!((row.ran_as, row.record_id), (None, None));
        assert_eq!((row.agent, row.pool), (None, None));
    }

    #[test]
    fn i398_the_registration_wait_ends_before_the_watchdog_launch_grace() {
        let grace = Duration::from_secs(workers::LAUNCH_GRACE_S.unsigned_abs());
        let w = World::new(0.1, 0.1);
        let wait = |ms: &str| {
            let env = w.env.clone().with("HORCH_SPAWN_WAIT_MS", ms);
            registration_wait(&RuntimeContext::from_env(&env).unwrap())
        };
        assert!(wait("600000") < grace, "{:?}", wait("600000"));
        assert!(wait("120000") < grace, "{:?}", wait("120000"));
        assert_eq!(wait("1500"), Duration::from_millis(1500));
        assert_eq!(wait("0"), Duration::ZERO);
    }

    #[test]
    fn a_spawn_waits_some_minutes_for_a_locked_ledger() {
        let w = World::new(0.1, 0.1);
        let ctx = resolved(&RuntimeContext::from_env(&w.env).unwrap());
        let ledger = horch_core::taskledger::open(&ctx).unwrap();
        let millis: u64 = ledger
            .conn()
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert!(millis >= 180_000, "{millis} ms");
    }

    fn world_whose_worker_fails_with(error: &str) -> World {
        let w = World::new(0.1, 0.1).with("HORCH_SPAWN_WAIT_MS", "10000");
        let errors = w.dir.path().join("data/startup-errors");
        let script = HERDR.replace(
            ": START",
            &format!(
                "mkdir -p '{0}' && echo '{error}' > '{0}/pane-p2.txt'",
                errors.display()
            ),
        );
        w.herdr(&script);
        w
    }

    fn failed_worker_reason(w: &World, run: &runs::Run) -> String {
        w.store()
            .conn()
            .query_row(
                "SELECT end_reason FROM workers WHERE run_id = ?1 AND status = 'launch_failed'",
                [&run.run_id],
                |r| r.get(0),
            )
            .unwrap()
    }

    #[test]
    fn a_failed_pane_split_stores_the_whole_error_chain_on_the_worker_row() {
        let w = World::new(0.1, 0.1).with("HORCH_FAULT", "fail-pane-split");
        let run = w.run(&["opus"]);
        w.spawn(in_run("opus")).unwrap_err();
        let id = w.records().remove(0).record_id;
        assert_eq!(
            failed_worker_reason(&w, &run),
            format!("launch of {id} failed splitting a pane: HORCH_FAULT fail-pane-split")
        );
    }

    fn only_worker(w: &World, run: &runs::Run) -> workers::Worker {
        let mut rows = workers::of_run(w.store().conn(), &run.run_id).unwrap();
        assert_eq!(rows.len(), 1, "{rows:#?}");
        rows.remove(0)
    }

    #[test]
    fn a_failed_pane_split_is_1_session_that_its_worker_row_names() {
        let w = World::new(0.1, 0.1).with("HORCH_FAULT", "fail-pane-split");
        let run = w.run(&["opus"]);
        w.spawn(in_run("opus")).unwrap_err();
        let sessions = w.records();
        assert_eq!(sessions.len(), 1, "{sessions:#?}");
        let worker = only_worker(&w, &run);
        assert_eq!(
            worker.legacy_record_id.as_ref(),
            Some(&sessions[0].record_id)
        );
        assert_eq!(worker.role.as_deref(), Some("opus-1"));
        assert_eq!(worker.status, "launch_failed");
    }

    #[test]
    fn a_worker_that_fails_to_start_is_1_session_that_its_worker_row_names() {
        let w = world_whose_worker_fails_with("no claude");
        let run = w.run(&["opus"]);
        w.spawn(in_run("opus")).unwrap_err();
        let sessions = w.records();
        assert_eq!(sessions.len(), 1, "{sessions:#?}");
        assert_eq!(
            only_worker(&w, &run).legacy_record_id.as_ref(),
            Some(&sessions[0].record_id)
        );
    }

    #[test]
    fn a_resume_refused_for_its_role_does_not_name_the_session_it_did_not_start() {
        let w = World::new(0.1, 0.1);
        w.add_record(old_record("rec-1"));
        ExecutionStore::open_in(&w.ctx())
            .unwrap()
            .end_live("rec-1", ExecutionStatus::Done)
            .unwrap();
        w.spawn(SpawnArgs {
            role: Some("taken".into()),
            ..args(Some("opus"))
        })
        .unwrap();
        let run = w.run(&["opus"]);
        let error = w
            .spawn(SpawnArgs {
                run: Some("r1".into()),
                role: Some("taken".into()),
                ..resume("rec-1")
            })
            .unwrap_err();
        assert!(format!("{error:#}").contains("taken"), "{error:#}");
        let refused = only_worker(&w, &run);
        assert_eq!(refused.status, "launch_failed");
        assert_eq!((refused.legacy_record_id, refused.role), (None, None));
    }

    #[test]
    fn a_worker_that_fails_to_start_stores_only_its_own_error_on_the_worker_row() {
        let w = world_whose_worker_fails_with("no claude");
        let run = w.run(&["opus"]);
        let error = w.spawn(in_run("opus")).unwrap_err();
        assert_eq!(
            format!("{error:#}"),
            "worker opus-1 (pane p2) failed to start: no claude"
        );
        assert_eq!(failed_worker_reason(&w, &run), "no claude");
    }

    #[test]
    fn a_worker_that_fails_to_start_is_a_launch_failure_without_its_task_text() {
        let w = world_whose_worker_fails_with(&format!("no claude: {SECRET}"));
        let ctx = w.ctx();
        let mut attempt = Attempt::start(&ctx, &args(Some("opus")), false, Instant::now());
        attempt.as_mut().unwrap().task_text = SECRET.into();
        let result = spawn_as(&ctx, args(Some("opus")), None, &mut attempt);
        attempt.unwrap().record(&ctx, &result);
        let row = w.only();
        assert_eq!(row.outcome, InvocationOutcome::LaunchFailed);
        assert_eq!(row.role.as_deref(), Some("opus-1"));
        let reason = row.reason.unwrap();
        assert!(reason.ends_with("no claude: (task text)"), "{reason}");
        assert!(!w.text().contains("SENTINEL"), "{}", w.text());
    }

    #[test]
    fn a_refused_task_text_is_recorded_without_the_text() {
        let w = World::new(0.1, 0.1);
        let mut a = args(Some("opus"));
        a.task = SECRET.into();
        w.spawn(a).unwrap_err();
        let row = w.only();
        assert_eq!(row.outcome, InvocationOutcome::Refused);
        assert_eq!(
            row.reason.as_deref(),
            Some("horch spawn takes no task text")
        );
        assert!(!w.text().contains("SENTINEL"), "{}", w.text());
    }

    #[test]
    fn a_text_in_the_place_of_the_teammate_records_nothing() {
        let w = World::new(0.1, 0.1);
        w.spawn(args(Some(SECRET))).unwrap_err();
        w.spawn(args(None)).unwrap_err();
        assert_eq!(w.rows(), []);
    }

    fn outcome_of(resumes_orchestrator: bool, e: anyhow::Error) -> InvocationOutcome {
        let row = Invocation::new("opus".into(), InvocationMode::Fresh, InvokedBy::Operator);
        let attempt = Attempt {
            row,
            started: Instant::now(),
            task_text: String::new(),
            resumes_orchestrator,
            chosen: None,
        };
        match attempt.refusal(&e) {
            Some(_) => InvocationOutcome::Refused,
            None => InvocationOutcome::LaunchFailed,
        }
    }

    #[test]
    fn each_refusal_keeps_its_type_through_anyhow() {
        use InvocationOutcome::{LaunchFailed, Refused};
        let not_resumable = || {
            anyhow::Error::from(SpawnError::Plan(plan::PlanError::NotResumable {
                id: "r".into(),
                reason: "no".into(),
            }))
        };
        let codex_only = horch_core::harness::HarnessKind::ALL
            .iter()
            .find_map(|k| horch_core::harness::launch::refusal_on_hc(*k))
            .unwrap();
        assert_eq!(
            outcome_of(false, anyhow::anyhow!(SpawnRefused::new(codex_only))),
            Refused
        );
        assert_eq!(outcome_of(true, not_resumable()), Refused);
        assert_eq!(outcome_of(false, not_resumable()), LaunchFailed);
        assert_eq!(
            outcome_of(true, anyhow::anyhow!("horch spawn refused: x")),
            LaunchFailed
        );
    }

    #[test]
    fn a_spawn_only_caller_records_its_refusal_as_an_orchestrator() {
        let w = World::new(0.1, 0.1).with("HERDR_PANE_ID", "p1");
        let ctx = w.ctx();
        register(&ctx, "controller-1");
        let caller = Caller {
            role: "controller-1".into(),
            teammate: Teammate {
                name: "controller".into(),
                spawn_only: vec!["intake-*".into()],
                ..Default::default()
            },
            teammates_dir: None,
            worker_id: None,
            agent: None,
            parent: None,
        };
        let seated = seat(&ctx).unwrap().is_some();
        let mut attempt = Attempt::start(&ctx, &args(Some("opus")), seated, Instant::now());
        let result = spawn_as(&ctx, args(Some("opus")), Some(caller), &mut attempt);
        attempt.unwrap().record(&ctx, &result);
        let row = w.only();
        assert_eq!(row.outcome, InvocationOutcome::Refused);
        assert_eq!(row.by, InvokedBy::Orchestrator);
        assert!(row.reason.unwrap().contains("may spawn only [intake-*]"));
    }

    fn register(ctx: &RuntimeContext, role: &str) {
        let mailbox = Mailbox::under(&ctx.paths.state_root, "w1");
        std::fs::create_dir_all(mailbox.dir()).unwrap();
        mailbox.register_role(role, "p1").unwrap();
    }

    #[test]
    fn the_orchestrator_pane_and_each_setting_name_who_invoked_the_spawn() {
        let by = |setting: &str, registered: bool| {
            let w = World::new(0.1, 0.1)
                .with("HERDR_PANE_ID", "p1")
                .with("HORCH_INVOKED_BY", setting);
            if registered {
                register(&w.ctx(), "orchestrator");
            }
            w.spawn(args(Some("opus"))).unwrap();
            w.only().by
        };
        assert_eq!(by("", true), InvokedBy::Orchestrator);
        assert_eq!(by("", false), InvokedBy::Operator);
        assert_eq!(by("horch", true), InvokedBy::Horch);
        assert_eq!(by("respawn", true), InvokedBy::Respawn);
    }

    #[test]
    fn each_modifier_is_1_flag_in_sorted_order() {
        let flag = |set: &dyn Fn(&mut SpawnArgs)| {
            let mut a = args(Some("opus"));
            set(&mut a);
            spawn_flags(&a)
        };
        assert_eq!(flag(&|a| a.exact = true), ["exact"]);
        assert_eq!(flag(&|a| a.force = true), ["force"]);
        assert_eq!(flag(&|a| a.model = Some("m".into())), ["model_override"]);
        assert_eq!(
            flag(&|a| a.effort = Some("low".into())),
            ["effort_override"]
        );
        assert_eq!(flag(&|a| a.phase = Some(Phase::Plan)), ["phase_override"]);
        let w = World::new(0.1, 0.1);
        let mut a = args(Some("opus"));
        (a.exact, a.force, a.model) = (true, true, Some("sonnet".into()));
        (a.effort, a.phase) = (Some("low".into()), Some(Phase::Plan));
        w.spawn(a).unwrap();
        let row = w.only();
        let sorted = [
            "effort_override",
            "exact",
            "force",
            "model_override",
            "phase_override",
        ];
        assert_eq!(row.flags, sorted);
        assert_eq!(row.effort.as_deref(), Some("low"));
        assert_eq!(row.phase.as_deref(), Some("plan"));
    }

    #[test]
    fn a_failed_append_does_not_fail_the_spawn() {
        let w = World::new(0.1, 0.1);
        let month = horch_core::clock::now().format("%Y-%m");
        let file = w
            .dir
            .path()
            .join(format!("state/telemetry/invocations-{month}.jsonl"));
        std::fs::create_dir_all(&file).unwrap();
        assert_eq!(w.spawn(args(Some("opus"))).unwrap(), "p2");
        assert!(file.is_dir());
        assert_eq!(std::fs::read_dir(&file).unwrap().count(), 0);
    }
}
