use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use anyhow::{Context, Result};
use horch::project::project_facts;
use horch_core::execution::legacy::{Record, KIND_ORCHESTRATOR};
use horch_core::execution::records::{SessionLedger, ORCHESTRATING_TASK};
use horch_core::execution::{ExecutionStatus, LaunchStage, SessionMode};
use horch_core::harness::launch::{self, DiscoveryTarget, LaunchRequest};
use horch_core::harness::HarnessKind;
use horch_core::ids::SessionId;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::prompts;
use horch_core::roster::{ExecRule, Roster, Teammate};
use horch_core::routing::quota::{self, QuotaView, State};
use horch_core::runtime::{Backend, RuntimeContext};
use horch_core::skills::{harness_support, SkillResolution};
use horch_core::taskledger::model::{VerifyProfile, VERIFY_ENV};
use horch_core::taskledger::orchestrator::{self, Respawn};
use horch_core::taskledger::presence::Lock;
use horch_core::taskledger::workers;
use horch_core::telemetry::invocations::{
    Invocation, InvocationMode, InvocationOutcome, InvokedBy,
};
use horch_core::workspace::model::{Direction, NewWorkspace};
use horch_core::workspace::paneshell::PaneShell;
use horch_core::workspace::PaneHost;

use super::doctor;
use super::taskledger_claim::{self, Launch};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneKind {
    FleetOrchestrator,
    FleetCodexOrchestrator,
    OrchestrationOrchestrator,
    OrchestrationClaude,
    OrchestrationCodex,
}

impl PaneKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PaneKind::FleetOrchestrator => "fleet-orchestrator",
            PaneKind::FleetCodexOrchestrator => "fleet-codex-orchestrator",
            PaneKind::OrchestrationOrchestrator => "orchestration-orchestrator",
            PaneKind::OrchestrationClaude => "orchestration-claude",
            PaneKind::OrchestrationCodex => "orchestration-codex",
        }
    }

    fn is_fleet(self) -> bool {
        matches!(
            self,
            PaneKind::FleetOrchestrator | PaneKind::FleetCodexOrchestrator
        )
    }

    fn teammate_file(self) -> &'static str {
        match self {
            PaneKind::FleetOrchestrator => "orchestrator",
            PaneKind::FleetCodexOrchestrator => "orchestrator-codex",
            PaneKind::OrchestrationOrchestrator => "orchestration-orchestrator",
            PaneKind::OrchestrationClaude | PaneKind::OrchestrationCodex => "orchestration-worker",
        }
    }
}

impl std::str::FromStr for PaneKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "fleet-orchestrator" => Ok(PaneKind::FleetOrchestrator),
            "fleet-codex-orchestrator" => Ok(PaneKind::FleetCodexOrchestrator),
            "orchestration-orchestrator" => Ok(PaneKind::OrchestrationOrchestrator),
            "orchestration-claude" => Ok(PaneKind::OrchestrationClaude),
            "orchestration-codex" => Ok(PaneKind::OrchestrationCodex),
            other => Err(format!("unknown pane kind '{other}'")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FleetFlavor {
    #[default]
    Opus,
    Fable,
    Astra,
    Sol,
    Auto,
}

impl FleetFlavor {
    pub fn as_str(self) -> &'static str {
        match self {
            FleetFlavor::Opus => "opus",
            FleetFlavor::Fable => "fable",
            FleetFlavor::Astra => "astra",
            FleetFlavor::Sol => "sol",
            FleetFlavor::Auto => "auto",
        }
    }

    fn label(self) -> &'static str {
        match self {
            FleetFlavor::Opus => "Claude Code on Opus",
            FleetFlavor::Fable => "Claude Code on Fable",
            FleetFlavor::Astra => "Codex on Astra",
            FleetFlavor::Sol => "Codex on Sol",
            FleetFlavor::Auto => "chosen by usage limits",
        }
    }

    pub fn model(self) -> &'static str {
        match self {
            FleetFlavor::Opus | FleetFlavor::Auto => "opus",
            FleetFlavor::Fable => "fable",
            FleetFlavor::Astra => "gpt-6-astra",
            FleetFlavor::Sol => "gpt-6.1-sol",
        }
    }

    fn pane_kind(self) -> PaneKind {
        match self {
            FleetFlavor::Opus | FleetFlavor::Fable | FleetFlavor::Auto => {
                PaneKind::FleetOrchestrator
            }
            FleetFlavor::Astra | FleetFlavor::Sol => PaneKind::FleetCodexOrchestrator,
        }
    }
}

impl std::str::FromStr for FleetFlavor {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "opus" | "cc" | "claude" => Ok(FleetFlavor::Opus),
            "fable" => Ok(FleetFlavor::Fable),
            "astra" | "codex" => Ok(FleetFlavor::Astra),
            "sol" => Ok(FleetFlavor::Sol),
            "auto" => Ok(FleetFlavor::Auto),
            other => Err(format!(
                "unknown fleet flavor '{other}' (expected opus, fable, astra, sol or auto; \
                 cc/claude mean opus, codex means astra)"
            )),
        }
    }
}

impl std::fmt::Display for FleetFlavor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum MergeMethod {
    #[default]
    Squash,
    Merge,
    Rebase,
}

impl MergeMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            MergeMethod::Squash => "squash",
            MergeMethod::Merge => "merge",
            MergeMethod::Rebase => "rebase",
        }
    }
}

const AUTO_MERGE_ENV: &str = "HORCH_AUTO_MERGE";
const MERGE_METHOD_ENV: &str = "HORCH_MERGE_METHOD";

fn resolve_cwd(ctx: &RuntimeContext, cwd: Option<&str>) -> Result<String> {
    let dir = match cwd {
        Some(c) => PathBuf::from(c),
        None => ctx.paths.current_dir()?,
    };
    Ok(dir.to_string_lossy().into_owned())
}

fn pane_command(
    ctx: &RuntimeContext,
    role: &str,
    kind: PaneKind,
    model: Option<&str>,
) -> Result<String> {
    pane_command_for(ctx, role, kind, model, None, None)
}

struct PaneRecord<'a> {
    record_id: &'a str,
    session_id: Option<&'a str>,
    resume: bool,
    respawn: Option<String>,
}

fn pane_command_for(
    ctx: &RuntimeContext,
    role: &str,
    kind: PaneKind,
    model: Option<&str>,
    record: Option<PaneRecord<'_>>,
    options: Option<&FleetOptions>,
) -> Result<String> {
    let exe = ctx.bins.exe()?;
    let mut args = vec![
        "pane-launch".to_string(),
        "--role".to_string(),
        role.to_string(),
        "--kind".to_string(),
        kind.as_str().to_string(),
    ];
    if let Some(model) = model {
        args.push("--model".to_string());
        args.push(model.to_string());
    }
    if let Some(dir) = super::path_text(ctx.bins.roster_override.as_deref()) {
        args.push("--teammates-dir".to_string());
        args.push(dir);
    }
    let respawn = record.as_ref().and_then(|r| r.respawn.clone());
    if let Some(record) = record {
        args.push("--record-id".to_string());
        args.push(record.record_id.to_string());
        if let Some(sid) = record.session_id {
            args.push("--session-id".to_string());
            args.push(sid.to_string());
            if record.resume {
                args.push("--resume".to_string());
            }
        }
        if let Some(dir) = super::path_text(ctx.paths.state_override.as_deref()) {
            args.push("--state-dir".to_string());
            args.push(dir);
        }
    }
    let data_root = ctx.paths.data_root.to_string_lossy();
    let mut env: Vec<(&str, &str)> = vec![("HORCH_DATA_DIR", data_root.as_ref())];
    let state_root = ctx.paths.state_root.to_string_lossy();
    env.push(("HORCH_STATE_DIR", state_root.as_ref()));
    let ledger = super::path_text(ctx.paths.ledger_override.as_deref());
    if let Some(ledger) = ledger.as_deref() {
        env.push(("HORCH_LEDGER_DB", ledger));
    }
    if let Some(options) = options {
        env.push((VERIFY_ENV, options.verify().as_str()));
        if let Some(method) = options.auto_merge {
            env.push((AUTO_MERGE_ENV, "1"));
            env.push((MERGE_METHOD_ENV, method.as_str()));
        }
    }
    if let Some(respawn) = respawn.as_deref() {
        env.push((orchestrator::RESPAWN_ENV, respawn));
    }
    if ctx.herdr.backend == horch_core::runtime::Backend::Hc {
        env.push(("HORCH_BACKEND", "hc"));
    }
    let project_dir = super::path_text(ctx.paths.project_dir.as_deref());
    if let Some(dir) = project_dir.as_deref() {
        env.push(("HORCH_PROJECT_DIR", dir));
    }
    Ok(PaneShell::host().command_line_with_env(&exe, &env, &args))
}

#[derive(Debug, Clone, Default)]
pub struct FleetOptions {
    pub no_update: bool,
    pub resume: Option<String>,
    pub verify: Option<VerifyProfile>,
    pub auto_merge: Option<MergeMethod>,
    pub respawn: Option<Respawn>,
}

impl FleetOptions {
    pub fn verify(&self) -> VerifyProfile {
        self.verify.unwrap_or(VerifyProfile::DEFAULT)
    }
}

fn verify_briefing(profile: VerifyProfile) -> String {
    let steps: Vec<&str> = profile.steps().iter().map(|s| s.as_str()).collect();
    format!(
        "== Verification ==\n\
         The operator started this fleet with verification profile `{profile}`: \
         {summary}. `horch ledger run new` takes the run's finish steps from it \
         ({steps}); do not pass --steps or --verify unless the operator asks. \
         A task is finished when `horch ledger finish` passed every step of its \
         run. An existing run keeps the steps it was created with.",
        summary = profile.summary(),
        steps = steps.join(", "),
    )
}

fn verify_line(profile: VerifyProfile) -> String {
    format!(
        "Verification: {profile} ({}). Change with --verify full|light|minimal or HORCH_VERIFY.",
        profile.summary()
    )
}

fn auto_merge_line(method: Option<MergeMethod>) -> String {
    match method {
        Some(method) => format!(
            "Auto-merge: on ({}). horch can merge the pull request of a run when every merge \
             check passes. WARNING: a merge to main with a CHANGELOG.md line publishes a release.",
            method.as_str()
        ),
        None => "Auto-merge: off. You merge the pull request of a run. Turn it on with \
                 --auto-merge or HORCH_AUTO_MERGE=1."
            .to_string(),
    }
}

fn warn_about_other_run_steps(ctx: &RuntimeContext, cwd: &str, profile: VerifyProfile) {
    if !ctx.paths.ledger_db.is_file() {
        return;
    }
    let Ok(store) = horch_core::taskledger::Store::open(&ctx.paths.ledger_db) else {
        return;
    };
    let Ok(all) = horch_core::taskledger::runs::of_project(store.conn(), Path::new(cwd)) else {
        return;
    };
    let wanted = profile.steps();
    let active = horch_core::taskledger::model::RunStatus::Active.as_str();
    for r in all.iter().filter(|r| r.status == active) {
        let Ok(steps) = r.steps() else { continue };
        if steps != wanted {
            let theirs = VerifyProfile::of_steps(&steps)
                .map(|p| p.to_string())
                .unwrap_or_else(|| r.finish_steps.join(","));
            println!(
                "note: run {} is still active with verify {theirs}; a new run uses {profile}, \
                 an orchestrator that continues {} keeps {theirs}.",
                r.slug, r.slug
            );
        }
    }
}

pub fn fleet_with(
    ctx: &RuntimeContext,
    cwd: Option<&str>,
    flavor: FleetFlavor,
    options: &FleetOptions,
) -> Result<()> {
    println!("horch {}", super::selfupdate::CURRENT);
    println!("{}", verify_line(options.verify()));
    println!("{}", auto_merge_line(options.auto_merge));
    super::update::before_fleet(ctx, options.no_update);
    doctor::check(ctx)?;
    let herdr = PaneHost::of(ctx);
    let cwd = resolve_cwd(ctx, cwd)?;
    let mut warning_ctx = ctx.clone();
    warning_ctx.paths.project_dir = Some(PathBuf::from(&cwd));
    super::spawn::fleet_warnings(&warning_ctx, false);

    warn_about_missing_integrations(&herdr);
    if ctx.herdr.backend == horch_core::runtime::Backend::Herdr {
        super::restore::warn_if_resume_on(ctx);
    }

    let auto = flavor == FleetFlavor::Auto;
    let flavor = choose_flavor(ctx, flavor)?;
    warn_about_other_run_steps(ctx, &cwd, options.verify());

    let mut ctx = ctx.clone();
    ctx.paths.project_dir = Some(PathBuf::from(&cwd));
    let row = fleet_invocation(&cwd, flavor, auto, options);
    launch_recorded(&mut ctx, &herdr, flavor, options, row)
}

fn launch_recorded(
    ctx: &mut RuntimeContext,
    herdr: &PaneHost,
    flavor: FleetFlavor,
    options: &FleetOptions,
    mut row: Invocation,
) -> Result<()> {
    let started = Instant::now();
    let cwd = row.project.clone().unwrap_or_default();
    let result = launch_fleet(ctx, herdr, &cwd, flavor, options, &mut row);
    end_fleet_invocation(&mut row, &result);
    super::spawn::record_invocation(ctx, row, started);
    result
}

fn fleet_invocation(
    cwd: &str,
    flavor: FleetFlavor,
    auto: bool,
    options: &FleetOptions,
) -> Invocation {
    let teammate = flavor.pane_kind().teammate_file().to_string();
    let mode = InvocationMode::of(
        options.respawn.as_ref().map(|r| r.slug.as_str()),
        options.resume.as_deref(),
    );
    let by = match &options.respawn {
        Some(_) => InvokedBy::Respawn,
        None => InvokedBy::Operator,
    };
    let mut row = Invocation::new(teammate, mode, by);
    row.project = Some(cwd.to_string());
    row.model = Some(flavor.model().to_string());
    if auto {
        row.flags.push("auto_flavor".into());
    }
    if let Some(r) = &options.respawn {
        row.run = Some(r.slug.clone());
        row.workspace = Some(r.workspace_id.clone());
        row.replaces = Some(
            r.old_pane_id
                .clone()
                .unwrap_or_else(|| r.old_worker_id.clone()),
        );
    }
    row
}

fn note_orchestrator_record(row: &mut Invocation, r: &Record) {
    let pool = quota::pool_for(&r.agent, &r.model).to_string();
    row.ran_as = Some(row.requested.clone());
    row.agent = Some(r.agent.clone());
    row.model = Some(r.model.clone());
    row.effort = r.effort.clone();
    row.phase = r.phase.map(|p| p.to_string());
    row.pool = Some(pool.clone());
    row.ran_pool = Some(pool);
}

fn note_orchestrator_launch(row: &mut Invocation, ledger: &SessionLedger, record_id: &str) {
    if let Ok(r) = ledger.get(record_id) {
        row.record_id = Some(r.record_id);
        row.role = Some(r.role);
        row.workspace = r.workspace_id;
    }
}

fn end_fleet_invocation(row: &mut Invocation, result: &Result<()>) {
    match result {
        Ok(()) => row.outcome = InvocationOutcome::Spawned,
        Err(e) => {
            row.outcome = InvocationOutcome::LaunchFailed;
            row.ran_pool = None;
            row.reason = Some(format!("{e:#}"));
        }
    }
}

fn launch_fleet(
    ctx: &mut RuntimeContext,
    herdr: &PaneHost,
    cwd: &str,
    flavor: FleetFlavor,
    options: &FleetOptions,
    row: &mut Invocation,
) -> Result<()> {
    let ledger = open_ledger(ctx, herdr)?;
    horch_core::sweep::run_due(ctx);
    let start = orchestrator_start(ctx, cwd, flavor, options)?;
    let record_id = start.record.record_id.clone();
    note_orchestrator_record(row, &start.record);

    if let Some(respawn) = &options.respawn {
        ledger.supersede_orchestrators(|ws| ws != respawn.workspace_id)?;
        let ws = respawn_pane(herdr, respawn)?;
        let launched = start_orchestrator(ctx, herdr, &ws, &ledger, start);
        note_orchestrator_launch(row, &ledger, &record_id);
        if let Err(e) = launched {
            abandon_record(&ledger, &record_id, &e);
            return Err(e);
        }
        println!(
            "Respawned the orchestrator of run {} in workspace {}, pane {} (respawn {} of {}).",
            respawn.slug,
            ws.workspace_id,
            ws.root_pane_id,
            respawn.number,
            orchestrator::RESPAWNS_PER_RUN
        );
        return Ok(());
    }

    println!("Creating fleet workspace rooted at {cwd}...");
    let label = workspace_label(Path::new(cwd), ctx.paths.cwd.as_deref());
    let ws = herdr.workspace_create(&label, Some(cwd), true)?;
    let launched = start_orchestrator(ctx, herdr, &ws, &ledger, start);
    note_orchestrator_launch(row, &ledger, &record_id);
    if let Err(e) = launched {
        abandon_start(herdr, &ws.workspace_id, Some((&ledger, &record_id)), &e);
        return Err(e);
    }
    let ctx: &RuntimeContext = ctx;

    super::delivery_probe::fleet(ctx, &ws.workspace_id, &ws.root_pane_id);

    start_worktree_steward(ctx);

    match super::telemetry::ensure(ctx, herdr, true) {
        Ok(address) => println!("{}", address.line()),
        Err(e) => println!("warning: telemetry space not started: {e:#}"),
    }

    if !herdr.pane_exists(&ws.root_pane_id) {
        let e = anyhow::anyhow!(
            "the orchestrator pane {} exited right after its launch, and workspace {} closed \
             with it. To see why, run the launch in a pane by hand: horch pane-launch --role \
             orchestrator --kind {} --model {}",
            ws.root_pane_id,
            ws.workspace_id,
            flavor.pane_kind().as_str(),
            flavor.model()
        );
        abandon_record(&ledger, &record_id, &e);
        return Err(e);
    }

    print_fleet_ready(&ws.workspace_id, &ledger);
    Ok(())
}

fn start_worktree_steward(ctx: &RuntimeContext) {
    let rows = match super::worktree::triage_rows(ctx, horch_core::taskledger::triage::Measure::Ids)
    {
        Ok(rows) => rows,
        Err(e) => {
            println!("warning: the worktree triage did not run: {e:#}");
            return;
        }
    };
    if rows.is_empty() {
        return;
    }
    println!(
        "{} parked worktrees: starting the worktree steward...",
        rows.len()
    );
    let queued =
        steward_task(rows.len()).and_then(|args| super::taskledger::queue_one_off(ctx, args));
    let run = match queued {
        Ok(run) => run,
        Err(e) => {
            println!("warning: the worktree steward task was not queued: {e:#}");
            return;
        }
    };
    let args = steward_spawn_args(&run.slug);
    if let Err(e) = super::spawn::spawn(&steward_context(ctx), args) {
        println!("warning: the worktree steward did not start: {e:#}");
    }
}

fn steward_context(ctx: &RuntimeContext) -> RuntimeContext {
    let mut ctx = ctx.clone();
    ctx.settings.invoked_by = Some(InvokedBy::HORCH.to_string());
    ctx
}

const WORKTREE_STEWARD: &str = "worktree-steward";

fn steward_task(parked: usize) -> Result<super::taskledger::TaskArgs> {
    #[derive(clap::Parser)]
    struct Task {
        #[command(flatten)]
        args: super::taskledger::TaskArgs,
    }
    let title = format!("parked worktrees: {parked}");
    let argv = [
        "task",
        title.as_str(),
        "--persona",
        WORKTREE_STEWARD,
        "--check",
        "none",
    ];
    Ok(<Task as clap::Parser>::try_parse_from(argv)?.args)
}

fn steward_spawn_args(run: &str) -> super::spawn::SpawnArgs {
    super::spawn::SpawnArgs {
        teammate: Some(WORKTREE_STEWARD.to_string()),
        task: String::new(),
        resume: None,
        phase: None,
        effort: None,
        model: None,
        role: None,
        from_pane: None,
        direction: Direction::Right,
        tiling: horch_core::execution::TilingMode::Automatic,
        exact: false,
        force: false,
        replaces: None,
        run: Some(run.to_string()),
    }
}

fn choose_flavor(ctx: &RuntimeContext, flavor: FleetFlavor) -> Result<FleetFlavor> {
    if flavor != FleetFlavor::Auto {
        return Ok(flavor);
    }
    let state_root = ctx.paths.state_root.clone();
    let policy = super::quotacmd::load_policy(ctx, &state_root)?;
    let view = horch_core::routing::snapshot::obtain(
        &state_root,
        horch_core::clock::now(),
        &policy,
        true,
        &super::quotacmd::quota_env(ctx),
    )?;
    let (chosen, why) = auto_flavor(&view);
    println!("fleet: auto chose {chosen} - {why}.");
    Ok(chosen)
}

fn open_ledger(ctx: &RuntimeContext, herdr: &PaneHost) -> Result<SessionLedger> {
    let ledger = SessionLedger::open_in(ctx)?;
    let hosts = horch_core::workspace::Hosts::reachable(ctx);
    let mut open_by_backend: std::collections::BTreeMap<horch_core::runtime::Backend, Vec<String>> =
        std::collections::BTreeMap::new();
    for h in &hosts.hosts {
        if let Ok(list) = h.workspace_list() {
            open_by_backend.insert(
                h.backend(),
                list.into_iter().map(|w| w.workspace_id).collect(),
            );
        }
    }
    if let std::collections::btree_map::Entry::Vacant(e) = open_by_backend.entry(herdr.backend()) {
        if let Ok(list) = herdr.workspace_list() {
            e.insert(list.into_iter().map(|w| w.workspace_id).collect());
        }
    }
    if !open_by_backend.is_empty() {
        ledger.supersede_orchestrators_by_record(|r| match r.workspace_id.as_deref() {
            Some(ws) => match open_by_backend.get(&r.backend) {
                Some(open) => open.iter().any(|o| o == ws),
                None => true,
            },
            None => false,
        })?;
    }
    Ok(ledger)
}

fn session_records_line(ledger: &SessionLedger) -> String {
    format!(
        "Session records (task ledger): {}",
        ledger.store().db().display()
    )
}

fn print_fleet_ready(workspace_id: &str, ledger: &SessionLedger) {
    println!("\nDone. Fleet workspace {workspace_id} is live with one orchestrator pane.");
    println!("{}", session_records_line(ledger));
    println!("Orchestrator commands: horch sessions | horch ledger task | horch spawn [--resume]");
    println!(
        "Workers are spawned on demand: horch ledger task '<task>' --persona <teammate>, then horch spawn <teammate>"
    );
}

struct OrchestratorStart<'a> {
    record: Record,
    kind: PaneKind,
    flavor: FleetFlavor,
    options: &'a FleetOptions,
}

fn orchestrator_start<'a>(
    ctx: &RuntimeContext,
    cwd: &str,
    flavor: FleetFlavor,
    options: &'a FleetOptions,
) -> Result<OrchestratorStart<'a>> {
    let kind = flavor.pane_kind();
    let roster =
        super::load_resolved_roster(ctx, None)?.with_project_facts(project_facts(Path::new(cwd)));
    let teammate = &roster.for_launch(roster.require(kind.teammate_file())?.clone());
    let session_id = match &options.resume {
        Some(id) => Some(SessionId::new(id.clone())?.as_str().to_string()),
        None => teammate
            .agent
            .capabilities()
            .caller_minted_session
            .then(horch_core::mint_uuid),
    };
    let home = ctx.inherited.home_var.as_deref().map(Path::new);
    let skills = SkillResolution::read(
        roster.skill_catalog()?,
        Some(teammate),
        home,
        harness_support,
    )?
    .plan(teammate)?;
    Ok(OrchestratorStart {
        record: Record {
            record_id: horch_core::mint_uuid(),
            session_id,
            agent: teammate.agent.as_str().to_string(),
            tier: teammate.name.clone(),
            model: flavor.model().to_string(),
            effort: teammate.effort.clone(),
            phase: teammate.phase,
            role: "orchestrator".to_string(),
            kind: KIND_ORCHESTRATOR.to_string(),
            task: ORCHESTRATING_TASK.to_string(),
            project: Some(cwd.to_string()),
            skills: skills.activated,
            ..Record::default()
        },
        kind,
        flavor,
        options,
    })
}

fn start_orchestrator(
    ctx: &mut RuntimeContext,
    herdr: &PaneHost,
    ws: &NewWorkspace,
    ledger: &SessionLedger,
    start: OrchestratorStart<'_>,
) -> Result<()> {
    ctx.herdr.workspace = Some(horch_core::ids::WorkspaceId::new(ws.workspace_id.as_str())?);
    let OrchestratorStart {
        mut record,
        kind,
        flavor,
        options,
    } = start;
    record.workspace_id = Some(ws.workspace_id.clone());
    record.backend = ctx.herdr.backend;
    let (record_id, session_id) = (record.record_id.clone(), record.session_id.clone());
    ledger.insert(record)?;

    match &options.resume {
        Some(id) => println!(
            "Resuming orchestrator session {id} ({}). No briefing is sent; \
             type /orchestrator ($orchestrator in Codex) to re-brief it.",
            flavor.label()
        ),
        None => println!("Launching orchestrator ({})...", flavor.label()),
    }
    herdr.pane_run(
        &ws.root_pane_id,
        &pane_command_for(
            ctx,
            "orchestrator",
            kind,
            Some(flavor.model()),
            Some(PaneRecord {
                record_id: &record_id,
                session_id: session_id.as_deref(),
                resume: options.resume.is_some(),
                respawn: options.respawn.as_ref().map(Respawn::env_value),
            }),
            Some(options),
        )?,
    )
}

fn abandon_start(
    herdr: &PaneHost,
    workspace_id: &str,
    record: Option<(&SessionLedger, &str)>,
    error: &anyhow::Error,
) {
    if let Some((ledger, key)) = record {
        abandon_record(ledger, key, error);
    }
    if let Err(e) = herdr.workspace_close(workspace_id) {
        eprintln!("warning: closing workspace {workspace_id} failed: {e:#}");
    }
}

fn abandon_record(ledger: &SessionLedger, key: &str, error: &anyhow::Error) {
    if ledger.get(key).is_err() {
        return;
    }
    let state = ExecutionStatus::LaunchFailed {
        stage: LaunchStage::Run,
        reason: format!("{error:#}"),
    };
    if let Err(e) = ledger.store().end_live(key, state) {
        eprintln!("warning: ending the orchestrator record {key} failed: {e:#}");
    }
}

fn respawn_pane(herdr: &PaneHost, respawn: &Respawn) -> Result<NewWorkspace> {
    let ws = &respawn.workspace_id;
    let pane = match respawn
        .old_pane_id
        .as_deref()
        .filter(|p| herdr.pane_exists(p))
    {
        Some(p) => p.to_string(),
        None => herdr.tab_new(ws, "orchestrator", &respawn.project_root)?,
    };
    Ok(NewWorkspace {
        workspace_id: ws.clone(),
        root_pane_id: pane,
        tab_id: None,
    })
}

fn backend_of_old_orchestrator(ctx: &RuntimeContext, respawn: &Respawn) -> Result<Option<Backend>> {
    let Some(store) = horch_core::taskledger::open_existing(ctx)? else {
        return Ok(None);
    };
    let old = workers::find(store.conn(), &respawn.old_worker_id)
        .context("reading the backend of the earlier orchestrator from the task ledger")?;
    Ok(old.map(|o| o.backend))
}

pub fn respawn_orchestrator(ctx: &RuntimeContext, respawn: &Respawn) -> Result<()> {
    let mut project = ctx.clone();
    if let Some(backend) = backend_of_old_orchestrator(ctx, respawn)? {
        project.herdr.backend = backend;
    }
    project.paths.project_dir = Some(PathBuf::from(&respawn.project_root));
    let flavor = SessionLedger::open_in(&project)
        .ok()
        .and_then(|l| {
            l.live_for_role("orchestrator", Some(&respawn.workspace_id))
                .ok()
                .flatten()
        })
        .map(|r| flavor_of_model(&r.model))
        .unwrap_or_default();
    let steps: Vec<_> = respawn
        .finish_steps
        .iter()
        .filter_map(|s| horch_core::taskledger::model::StepName::parse(s).ok())
        .collect();
    let options = FleetOptions {
        no_update: true,
        resume: None,
        verify: VerifyProfile::of_steps(&steps),
        auto_merge: None,
        respawn: Some(respawn.clone()),
    };
    fleet_with(&project, Some(&respawn.project_root), flavor, &options)
}

fn flavor_of_model(model: &str) -> FleetFlavor {
    [
        FleetFlavor::Opus,
        FleetFlavor::Fable,
        FleetFlavor::Astra,
        FleetFlavor::Sol,
    ]
    .into_iter()
    .find(|f| f.model() == model)
    .unwrap_or_default()
}

pub fn fleet_stop(ctx: &RuntimeContext, cwd: Option<&str>) -> Result<ExitCode> {
    let root = resolve_cwd(ctx, cwd)?;
    let Some(mut store) = horch_core::taskledger::open_existing(ctx)? else {
        println!("No task ledger. Nothing to stop.");
        return Ok(ExitCode::SUCCESS);
    };
    let active = horch_core::taskledger::model::RunStatus::Active.as_str();
    let runs: Vec<_> = horch_core::taskledger::runs::of_project(store.conn(), Path::new(&root))?
        .into_iter()
        .filter(|r| r.status == active)
        .collect();
    if runs.is_empty() {
        println!("No active run in {root}. Nothing to stop.");
    }
    for run in runs {
        let recorded = store.immediate(|tx| orchestrator::record_stop(tx, &run.run_id))?;
        if recorded {
            println!(
                "Run {}: the orchestrator stop is recorded. horch does not respawn it.",
                run.slug
            );
        } else {
            println!(
                "Run {}: the orchestrator stop was recorded before.",
                run.slug
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn pool_words(view: &QuotaView, pool: &str, scope: &str) -> String {
    let a = view.assess_pool(pool, Some(scope), None);
    match &a.worst {
        Some(w) => {
            let mut s = format!("{pool} {} {}", w.label(), quota::pct(w.used_at(view.now)));
            if a.state.blocks() {
                if let Some(r) = &w.resets_at {
                    s.push_str(&format!(" (resets {})", quota::short_time(r)));
                }
            }
            s
        }
        None => format!("{pool} {}", a.state),
    }
}

fn auto_flavor(view: &QuotaView) -> (FleetFlavor, String) {
    let claude = view.assess_pool(quota::POOL_CLAUDE, Some("opus"), None);
    let codex = view.assess_pool(quota::POOL_CODEX, Some("sol"), None);
    let why = format!(
        "{}, {}",
        pool_words(view, quota::POOL_CLAUDE, "opus"),
        pool_words(view, quota::POOL_CODEX, "sol")
    );
    let serves = |s: State| matches!(s, State::Ok | State::Tight);
    let chosen = if serves(claude.state) {
        FleetFlavor::Opus
    } else if serves(codex.state) {
        FleetFlavor::Sol
    } else {
        let reset = |a: &quota::Assessment| {
            a.worst
                .as_ref()
                .and_then(|w| w.resets_at.clone())
                .unwrap_or_else(|| "9999".into())
        };
        if reset(&codex) < reset(&claude) {
            FleetFlavor::Sol
        } else {
            FleetFlavor::Opus
        }
    };
    (chosen, why)
}

fn workspace_label(cwd: &Path, current: Option<&Path>) -> String {
    resolved_path(cwd, current)
        .as_deref()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Herdr Fleet".to_string())
}

fn resolved_path(path: &Path, current: Option<&Path>) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        None
    } else {
        std::fs::canonicalize(path)
            .ok()
            .or_else(|| current.map(|current| normalised(current, path)))
    }
}

fn normalised(current: &Path, path: &Path) -> PathBuf {
    let mut resolved = PathBuf::new();
    for component in current.join(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            other => resolved.push(other.as_os_str()),
        }
    }
    resolved
}

fn warn_about_missing_integrations(herdr: &PaneHost) {
    let Some(status) = herdr.integration_status() else {
        return;
    };
    let missing = status
        .lines()
        .filter(|l| l.starts_with("claude:") || l.starts_with("codex:"))
        .any(|l| l.contains("not installed"));
    if missing {
        println!("note: herdr claude/codex integrations are not installed; the fleet still works,");
        println!("      but 'herdr integration install claude codex' improves live status + codex");
        println!("      session-id capture.");
    }
}

pub fn orchestration(ctx: &RuntimeContext, cwd: Option<&str>, no_update: bool) -> Result<()> {
    super::update::before_fleet(ctx, no_update);
    doctor::check(ctx)?;
    let herdr = PaneHost::of(ctx);
    let cwd = resolve_cwd(ctx, cwd)?;

    println!("Creating workspace rooted at {cwd}...");
    let ws = herdr.workspace_create("Herdr Orchestration", Some(&cwd), true)?;

    if let Err(e) = lay_out_orchestration(ctx, &herdr, &ws) {
        abandon_start(&herdr, &ws.workspace_id, None, &e);
        return Err(e);
    }

    println!(
        "\nDone. Workspace {} is live with 5 panes.",
        ws.workspace_id
    );
    println!(
        "From the orchestrator pane: horch tell <role> \"message\"  \
         (roles: sonnet-1, sonnet-2, opus-1, codex-1)"
    );
    println!("From any worker pane:       horch tell orchestrator \"message\"");
    Ok(())
}

fn lay_out_orchestration(ctx: &RuntimeContext, herdr: &PaneHost, ws: &NewWorkspace) -> Result<()> {
    println!("Building layout: orchestrator | 2x2 worker grid...");
    let top_left = herdr.pane_split(&ws.root_pane_id, Direction::Right)?;
    let bottom_left = herdr.pane_split(&top_left, Direction::Down)?;
    let top_right = herdr.pane_split(&top_left, Direction::Right)?;
    let bottom_right = herdr.pane_split(&bottom_left, Direction::Right)?;

    let panes = [
        (
            &ws.root_pane_id,
            "orchestrator",
            PaneKind::OrchestrationOrchestrator,
            None,
        ),
        (
            &top_left,
            "sonnet-1",
            PaneKind::OrchestrationClaude,
            Some("sonnet"),
        ),
        (
            &top_right,
            "sonnet-2",
            PaneKind::OrchestrationClaude,
            Some("sonnet"),
        ),
        (
            &bottom_left,
            "opus-1",
            PaneKind::OrchestrationClaude,
            Some("opus"),
        ),
        (&bottom_right, "codex-1", PaneKind::OrchestrationCodex, None),
    ];
    for (pane, role, kind, model) in panes {
        println!("Launching {role}...");
        herdr.pane_run(pane, &pane_command(ctx, role, kind, model)?)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct PaneIdentity {
    pub record_id: Option<String>,
    pub session_id: Option<String>,
    pub resume: bool,
    pub state_dir: Option<String>,
}

pub fn pane_launch(
    ctx: &mut RuntimeContext,
    role: &str,
    kind: PaneKind,
    model: Option<&str>,
    teammates_dir: Option<&str>,
    identity: PaneIdentity,
) -> Result<ExitCode> {
    require_model(kind, model)?;
    let (mailbox, _pane, _orchestrator_lock) = if kind.is_fleet() {
        let root = ctx.paths.current_dir()?;
        let respawn = respawn_setting(ctx).map(|(slug, _)| slug);
        register_fleet_pane(ctx, role, &identity, &root, respawn.as_deref())?
    } else {
        register_pane(ctx, role, &identity, false)?
    };
    let child_env = child_env(ctx, &mailbox, (role, &identity), teammates_dir);
    let ctx: &RuntimeContext = ctx;
    let roster = launch_roster(ctx, kind, teammates_dir)?;
    let teammate = launch_teammate(&roster, kind, model)?;
    if kind.is_fleet() {
        let model = model.or(teammate.model.as_deref());
        if let Err(e) = record_orchestrator_harness(ctx, mailbox.workspace_id(), &teammate, model) {
            eprintln!("horch: the task ledger did not record the orchestrator harness: {e:#}");
        }
    }
    let handoff = respawn_handoff(ctx, mailbox.workspace_id())?;
    let prompt = briefing_for(ctx, kind, &roster, &teammate, role, &handoff)?;
    let exec_rules = exec_rules_for(kind, &roster);
    let (session, workdir) = session_for(&identity, ctx)?;
    let first_message = if identity.resume { "" } else { prompt.as_str() };
    launch::run_flow(
        ctx,
        LaunchRequest {
            role,
            teammate: &teammate,
            session: &session,
            prompt: first_message,
            model_override: model,
            exec_rules,
            child_env,
            record: identity.record_id.as_deref().zip(workdir.as_deref()).map(
                |(record_id, workdir)| DiscoveryTarget {
                    mailbox: &mailbox,
                    record_id,
                    workdir,
                },
            ),
            fleet_window: roster.fleet_window(
                &teammate,
                model.or(teammate.model.as_deref()).unwrap_or_default(),
            ),
            briefing_skill: kind.is_fleet().then_some(prompt.as_str()),
            group_worktrees: None,
        },
    )
}

pub(super) fn register_pane(
    ctx: &mut RuntimeContext,
    role: &str,
    identity: &PaneIdentity,
    fleet: bool,
) -> Result<(Mailbox, String, Option<horch_core::fsx::DirLockGuard>)> {
    register_pane_then(ctx, role, identity, fleet, |ctx, workspace, pane| {
        if fleet {
            taskledger_claim::refuse_beside_a_live_one(ctx, workspace, pane)?;
        }
        Ok(())
    })
}

fn register_fleet_pane(
    ctx: &mut RuntimeContext,
    role: &str,
    identity: &PaneIdentity,
    root: &Path,
    respawn: Option<&str>,
) -> Result<(Mailbox, String, Option<horch_core::fsx::DirLockGuard>)> {
    let mut missed = None;
    let seat = register_pane_then(ctx, role, identity, true, |ctx, workspace, pane| {
        missed = taskledger_claim::at_launch(
            ctx,
            &Launch {
                root,
                workspace,
                pane,
                respawn,
                identity,
            },
        )?;
        Ok(())
    })?;
    if let Some(run) = missed {
        taskledger_claim::deliver_missed(ctx, &run);
    }
    Ok(seat)
}

fn register_pane_then(
    ctx: &mut RuntimeContext,
    role: &str,
    identity: &PaneIdentity,
    fleet: bool,
    before_route: impl FnOnce(&RuntimeContext, &str, &str) -> Result<()>,
) -> Result<(Mailbox, String, Option<horch_core::fsx::DirLockGuard>)> {
    let herdr = PaneHost::of(ctx);
    if let Some(dir) = &identity.state_dir {
        ctx.paths.set_state_dir(dir);
    }
    let (mailbox, pane) = Mailbox::locate_in(&herdr, ctx)?;
    let lock = fleet
        .then(|| hold_orchestrator_lock(ctx, mailbox.workspace_id()))
        .transpose()?;
    before_route(ctx, mailbox.workspace_id(), &pane)?;
    mailbox.register_role(role, &pane)?;
    Ok((mailbox, pane, lock))
}

fn record_orchestrator_harness(
    ctx: &RuntimeContext,
    workspace: &str,
    teammate: &Teammate,
    model: Option<&str>,
) -> Result<usize> {
    let Some(store) = horch_core::taskledger::open_existing(ctx)? else {
        return Ok(0);
    };
    let live =
        horch_core::taskledger::sql_words::list(horch_core::taskledger::sql_words::WORKERS_LIVE);
    Ok(store.conn().execute(
        &format!(
            "UPDATE workers SET harness = ?2, model = coalesce(model, ?3)
             WHERE kind = 'orchestrator' AND workspace_id = ?1 AND harness IS NULL
               AND status IN ({live})"
        ),
        rusqlite::params![workspace, teammate.agent.as_str(), model],
    )?)
}

fn briefing_for(
    ctx: &RuntimeContext,
    kind: PaneKind,
    roster: &Roster,
    teammate: &Teammate,
    role: &str,
    handoff: &Path,
) -> Result<String> {
    let context = prompts::PromptContext {
        auto_merge: ctx.settings.auto_merge,
        ..prompts::PromptContext::default()
    };
    let mut briefing = prompts::agent_prompt_with_context(roster, teammate, role, &context)?;
    if !kind.is_fleet() {
        return Ok(briefing);
    }
    if let Some(profile) = verify_setting(ctx.settings.verify.as_deref())? {
        briefing = format!("{}\n\n{}", briefing.trim_end(), verify_briefing(profile));
    }
    Ok(match respawn_setting(ctx) {
        Some((slug, number)) => format!(
            "{}\n\n{}",
            briefing.trim_end(),
            orchestrator::first_instruction(&slug, number, handoff)
        ),
        None => briefing,
    })
}

fn respawn_handoff(ctx: &RuntimeContext, workspace: &str) -> Result<PathBuf> {
    let state_root = &ctx.paths.state_root;
    match horch_core::taskledger::open_existing(ctx)? {
        Some(store) => orchestrator::respawn_handoff(store.conn(), state_root, workspace)
            .context("reading the handoff of the earlier orchestrator from the task ledger"),
        None => Ok(horch_core::compaction::policy::handoff_path(
            state_root,
            workspace,
            orchestrator::ROLE,
        )),
    }
}

fn respawn_setting(ctx: &RuntimeContext) -> Option<(String, i64)> {
    orchestrator::parse_respawn_env(ctx.settings.orchestrator_respawn.as_deref()?)
}

fn hold_orchestrator_lock(
    ctx: &RuntimeContext,
    workspace: &str,
) -> Result<horch_core::fsx::DirLockGuard> {
    let dir = orchestrator::lock_dir(&ctx.paths.ledger_db);
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("creating the lock folder {}", dir.display()))?;
    match orchestrator::lock(&dir, workspace)? {
        Some(guard) => Ok(guard),
        None => {
            let pid = match orchestrator::lock_owner(&dir, workspace) {
                Lock::Held(h) => format!(" (PID {})", h.pid),
                Lock::Unclear(why) | Lock::Foreign(why) => anyhow::bail!(
                    "horch cannot tell whether an orchestrator runs in workspace {workspace} \
                     ({why}); 1 workspace has 1 orchestrator. Start this one in another workspace"
                ),
                Lock::Free | Lock::Ended(_) => String::new(),
            };
            anyhow::bail!(
                "an orchestrator already runs in workspace {workspace}{pid}; \
                 1 workspace has 1 orchestrator"
            )
        }
    }
}

pub(super) fn verify_setting(setting: Option<&str>) -> Result<Option<VerifyProfile>> {
    match setting {
        Some(v) if !v.trim().is_empty() => v
            .parse()
            .map(Some)
            .with_context(|| format!("{VERIFY_ENV}='{v}' is not a verification profile")),
        _ => Ok(None),
    }
}

fn exec_rules_for(kind: PaneKind, roster: &Roster) -> &[ExecRule] {
    match kind {
        PaneKind::FleetCodexOrchestrator => roster.orchestrator_exec_rules(),
        _ => roster.exec_rules(),
    }
}

fn require_model(kind: PaneKind, model: Option<&str>) -> Result<()> {
    let worker = matches!(
        kind,
        PaneKind::OrchestrationClaude | PaneKind::OrchestrationCodex
    );
    if worker && model.is_none() {
        anyhow::bail!("--model is required for an orchestration worker pane");
    }
    Ok(())
}

fn child_env(
    ctx: &mut RuntimeContext,
    mailbox: &Mailbox,
    (role, identity): (&str, &PaneIdentity),
    teammates_dir: Option<&str>,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = vec![
        (
            "HORCH_WORKSPACE_ID".into(),
            mailbox.workspace_id().to_string(),
        ),
        (
            "HORCH_STATE_DIR".into(),
            ctx.paths.state_root.to_string_lossy().into_owned(),
        ),
        (
            "HORCH_HANDOFF".into(),
            horch_core::compaction::policy::handoff_path(
                &ctx.paths.state_root,
                mailbox.workspace_id(),
                role,
            )
            .to_string_lossy()
            .into_owned(),
        ),
    ];
    if let Some(record_id) = &identity.record_id {
        env.push(("HORCH_RECORD_ID".into(), record_id.clone()));
    }
    if ctx.herdr.backend == horch_core::runtime::Backend::Hc {
        env.push(("HORCH_BACKEND".into(), "hc".into()));
    }
    if let Some(verify) = &ctx.settings.verify {
        env.push((VERIFY_ENV.into(), verify.clone()));
    }
    if ctx.settings.auto_merge {
        env.push((AUTO_MERGE_ENV.into(), "1".into()));
        if let Some(method) = &ctx.settings.merge_method {
            env.push((MERGE_METHOD_ENV.into(), method.clone()));
        }
    }
    if let Some(dir) = teammates_dir {
        env.push(("HORCH_TEAMMATES_DIR".into(), dir.to_string()));
    }
    if let Some(project) = ctx
        .paths
        .project_dir
        .clone()
        .filter(|p| Some(p) != ctx.paths.cwd.as_ref())
    {
        if std::env::set_current_dir(&project).is_ok() {
            ctx.paths.cwd = Some(project);
        }
    }
    if let Some(path) = ctx.prepend_own_dir_to_path() {
        env.push(("PATH".into(), path.to_string_lossy().into_owned()));
    }
    env
}

fn launch_roster(
    ctx: &RuntimeContext,
    kind: PaneKind,
    teammates_dir: Option<&str>,
) -> Result<Roster> {
    let mut roster = super::load_resolved_roster(ctx, teammates_dir)?;
    if kind.is_fleet() {
        if let Ok(project) = ctx.paths.project() {
            roster = roster.with_project_facts(project_facts(&project));
        }
    }
    Ok(roster)
}

fn launch_teammate(roster: &Roster, kind: PaneKind, model: Option<&str>) -> Result<Teammate> {
    let mut teammate = roster.for_launch(roster.require(kind.teammate_file())?.clone());
    if let Some(model) = model.filter(|_| kind.is_fleet()) {
        teammate.model = Some(model.to_string());
    }
    if kind == PaneKind::OrchestrationCodex {
        teammate.agent = HarnessKind::Codex;
        teammate.effort = None;
    }
    Ok(teammate)
}

fn session_for(
    identity: &PaneIdentity,
    ctx: &RuntimeContext,
) -> Result<(SessionMode, Option<String>)> {
    let session_id = identity
        .session_id
        .clone()
        .map(SessionId::new)
        .transpose()?;
    let session = match session_id {
        Some(id) if identity.resume => SessionMode::Resume(id),
        id => SessionMode::Fresh(id),
    };
    let workdir = match &identity.record_id {
        Some(_) => Some(ctx.paths.project()?.to_string_lossy().into_owned()),
        None => None,
    };
    Ok((session, workdir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use horch_core::roster::ProjectFacts;

    fn test_ctx() -> RuntimeContext {
        RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/").with_exe("/opt/horch/bin/horch"),
        )
        .unwrap()
    }

    fn label(path: &Path) -> String {
        workspace_label(path, std::env::current_dir().ok().as_deref())
    }

    #[test]
    fn trf_43_the_steward_task_is_queued_and_its_spawn_has_no_task_text() {
        use horch_core::taskledger::{runs, tasks, Store};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        std::fs::create_dir_all(&root).unwrap();
        let env = horch_core::runtime::MapEnv::new(&root)
            .with("HORCH_PROJECT_DIR", root.to_str().unwrap())
            .with("HORCH_WORKSPACE_ID", "w7");
        let mut ctx = RuntimeContext::from_env(&env).unwrap();
        ctx.paths.ledger_db = dir.path().join("ledger.sqlite3");

        let run = super::super::taskledger::queue_one_off(&ctx, steward_task(3).unwrap()).unwrap();

        let store = Store::open(&ctx.paths.ledger_db).unwrap();
        let all = runs::of_project(store.conn(), &root.canonicalize().unwrap()).unwrap();
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(all[0].workspace_id.as_deref(), Some("w7"));
        let queued = tasks::of_run(store.conn(), &all[0].run_id).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].title, "parked worktrees: 3");
        assert_eq!(queued[0].claimable_by.as_deref(), Some(WORKTREE_STEWARD));
        assert_eq!(queued[0].status, "queued");
        assert_eq!(run.run_id, all[0].run_id);

        let args = steward_spawn_args(&run.slug);
        assert_eq!(args.run.as_deref(), Some("solo-parked-worktrees-3"));
        assert_eq!(args.teammate.as_deref(), Some(WORKTREE_STEWARD));
        assert_eq!(args.from_pane, None);
    }

    #[test]
    fn pane_kinds_round_trip() {
        for kind in [
            PaneKind::FleetOrchestrator,
            PaneKind::FleetCodexOrchestrator,
            PaneKind::OrchestrationOrchestrator,
            PaneKind::OrchestrationClaude,
            PaneKind::OrchestrationCodex,
        ] {
            assert_eq!(kind.as_str().parse::<PaneKind>().unwrap(), kind);
        }
        assert!("nonsense".parse::<PaneKind>().is_err());
    }

    #[test]
    fn fleet_flavors_parse_from_what_a_user_types() {
        for (words, flavor) in [
            (
                &["opus", "cc", "claude", "CC", "Opus"][..],
                FleetFlavor::Opus,
            ),
            (&["fable", "FABLE"][..], FleetFlavor::Fable),
            (&["astra", "codex", "CODEX"][..], FleetFlavor::Astra),
            (&["sol", "Sol"][..], FleetFlavor::Sol),
        ] {
            for word in words {
                assert_eq!(word.parse::<FleetFlavor>().unwrap(), flavor, "{word}");
            }
        }
        assert_eq!(
            FleetFlavor::default(),
            FleetFlavor::Opus,
            "a bare `fleet` is Opus"
        );
        let err = "sonnet".parse::<FleetFlavor>().unwrap_err();
        assert!(err.contains("unknown fleet flavor 'sonnet'"), "{err}");
        for flavor in [
            FleetFlavor::Opus,
            FleetFlavor::Fable,
            FleetFlavor::Astra,
            FleetFlavor::Sol,
        ] {
            assert_eq!(flavor.to_string().parse::<FleetFlavor>().unwrap(), flavor);
        }
    }

    #[test]
    fn each_flavor_launches_its_own_orchestrator_pane_and_model() {
        for (flavor, kind, model) in [
            (FleetFlavor::Opus, PaneKind::FleetOrchestrator, "opus"),
            (FleetFlavor::Fable, PaneKind::FleetOrchestrator, "fable"),
            (
                FleetFlavor::Astra,
                PaneKind::FleetCodexOrchestrator,
                "gpt-6-astra",
            ),
            (
                FleetFlavor::Sol,
                PaneKind::FleetCodexOrchestrator,
                "gpt-6.1-sol",
            ),
        ] {
            assert_eq!(flavor.pane_kind(), kind, "{flavor}");
            assert_eq!(flavor.model(), model, "{flavor}");
            let cmd = pane_command(
                &test_ctx(),
                "orchestrator",
                flavor.pane_kind(),
                Some(flavor.model()),
            )
            .unwrap();
            assert!(cmd.contains(kind.as_str()), "{cmd}");
            assert!(cmd.contains(model), "{cmd}");
        }
    }

    #[test]
    fn only_fable_and_astra_orchestrators_hold_a_reserved_tier() {
        use horch_core::roster::reserved_tier;
        assert!(reserved_tier(FleetFlavor::Fable.model()).is_some());
        assert!(reserved_tier(FleetFlavor::Astra.model()).is_some());
        assert!(reserved_tier(FleetFlavor::Opus.model()).is_none());
        assert!(reserved_tier(FleetFlavor::Sol.model()).is_none());
    }

    #[test]
    fn every_pane_kind_names_a_teammate_that_exists() {
        let roster = horch_core::roster::Roster::builtin().unwrap();
        for kind in [
            PaneKind::FleetOrchestrator,
            PaneKind::FleetCodexOrchestrator,
            PaneKind::OrchestrationOrchestrator,
            PaneKind::OrchestrationClaude,
            PaneKind::OrchestrationCodex,
        ] {
            let name = kind.teammate_file();
            assert!(
                roster.get(name).is_some(),
                "{kind:?} names a missing '{name}'"
            );
        }
    }

    #[test]
    fn pane_command_includes_the_model_only_when_given() {
        let with = pane_command(
            &test_ctx(),
            "sonnet-1",
            PaneKind::OrchestrationClaude,
            Some("sonnet"),
        )
        .unwrap();
        assert!(with.contains("--model"), "{with}");
        assert!(with.contains("sonnet-1"), "{with}");

        let without =
            pane_command(&test_ctx(), "codex-1", PaneKind::OrchestrationCodex, None).unwrap();
        assert!(!without.contains("--model"), "{without}");
    }

    #[test]
    fn pane_command_sets_the_spawners_data_dir() {
        let ctx = RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with_exe("/opt/horch/bin/horch")
                .with("XDG_DATA_HOME", "/xdg-data"),
        )
        .unwrap();
        let cmd = pane_command(
            &ctx,
            "orchestrator",
            PaneKind::FleetOrchestrator,
            Some("opus"),
        )
        .unwrap();
        let data = std::path::Path::new("/xdg-data").join("horch");
        let set = if cfg!(windows) {
            format!("$env:HORCH_DATA_DIR = '{}'; ", data.display())
        } else {
            format!(" 'HORCH_DATA_DIR={}' ", data.display())
        };
        assert!(cmd.contains(&set), "{cmd}");
    }

    #[test]
    fn pane_command_sets_the_state_dir() {
        for (variable, root, expected) in [
            ("HORCH_STATE_DIR", "/custom-state", "/custom-state"),
            ("XDG_STATE_HOME", "/xdg-state", "/xdg-state/horch"),
        ] {
            let ctx = RuntimeContext::from_env(
                &horch_core::runtime::MapEnv::new("/")
                    .with_exe("/opt/horch/bin/horch")
                    .with(variable, root),
            )
            .unwrap();
            let cmd =
                pane_command(&ctx, "orchestrator", PaneKind::FleetOrchestrator, None).unwrap();
            let expected = std::path::Path::new(expected);
            let set = if cfg!(windows) {
                format!("$env:HORCH_STATE_DIR = '{}'; ", expected.display())
            } else {
                format!(" 'HORCH_STATE_DIR={}' ", expected.display())
            };
            assert!(cmd.contains(&set), "{variable}: {cmd}");
        }
    }

    #[test]
    fn pane_command_carries_the_ledger_override_only_when_set() {
        let ledger = Path::new("/scratch/try.sqlite3");
        let set = if cfg!(windows) {
            format!("$env:HORCH_LEDGER_DB = '{}'; ", ledger.display())
        } else {
            format!(" 'HORCH_LEDGER_DB={}' ", ledger.display())
        };
        let with = RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with_exe("/opt/horch/bin/horch")
                .with("HORCH_LEDGER_DB", "/scratch/try.sqlite3"),
        )
        .unwrap();
        for kind in [PaneKind::FleetOrchestrator, PaneKind::OrchestrationClaude] {
            let cmd = pane_command(&with, "orchestrator", kind, None).unwrap();
            assert!(cmd.contains(&set), "{kind:?}: {cmd}");
        }
        let cmd = pane_command(
            &test_ctx(),
            "orchestrator",
            PaneKind::FleetOrchestrator,
            None,
        )
        .unwrap();
        assert!(!cmd.contains("HORCH_LEDGER_DB"), "{cmd}");
    }

    #[test]
    fn pane_command_carries_the_verify_profile_only_when_given() {
        let set = if cfg!(windows) {
            "$env:HORCH_VERIFY = 'minimal'; ".to_string()
        } else {
            " 'HORCH_VERIFY=minimal' ".to_string()
        };
        let ctx = test_ctx();
        let kind = PaneKind::FleetOrchestrator;
        let with = pane_command_for(
            &ctx,
            "orchestrator",
            kind,
            None,
            None,
            Some(&FleetOptions {
                verify: Some(VerifyProfile::Minimal),
                ..Default::default()
            }),
        )
        .unwrap();
        assert!(with.contains(&set), "{with}");
        let without = pane_command(&ctx, "orchestrator", kind, None).unwrap();
        assert!(!without.contains("HORCH_VERIFY"), "{without}");
    }

    fn fleet_auto_merge(argv: &[&str]) -> Result<Option<MergeMethod>, clap::Error> {
        let argv = [&["horch", "fleet"], argv].concat();
        let cli = <crate::Cli as clap::Parser>::try_parse_from(argv)?;
        match cli.command {
            crate::Command::Launch(crate::LaunchCommand::Fleet {
                auto_merge,
                merge_method,
                ..
            }) => Ok(auto_merge.then_some(merge_method)),
            _ => panic!("`horch fleet` parsed as another command"),
        }
    }

    fn orchestrator_command(auto_merge: Option<MergeMethod>) -> String {
        let options = FleetOptions {
            auto_merge,
            ..Default::default()
        };
        let kind = PaneKind::FleetOrchestrator;
        pane_command_for(
            &test_ctx(),
            "orchestrator",
            kind,
            None,
            None,
            Some(&options),
        )
        .unwrap()
    }

    fn sets(command: &str, name: &str, value: &str) -> bool {
        command.contains(&if cfg!(windows) {
            format!("$env:{name} = '{value}'; ")
        } else {
            format!(" '{name}={value}' ")
        })
    }

    #[test]
    fn a_default_fleet_launch_sets_no_auto_merge_variable() {
        let off = fleet_auto_merge(&[]).unwrap();
        let command = orchestrator_command(off);
        assert!(!command.contains("HORCH_AUTO_MERGE"), "{command}");
        assert!(!command.contains("HORCH_MERGE_METHOD"), "{command}");
        assert_eq!(
            fleet_auto_merge(&["--merge-method", "rebase"]).unwrap(),
            None
        );
    }

    #[test]
    fn an_auto_merge_fleet_launch_sets_the_switch_and_the_method() {
        for (argv, method) in [
            (&["--auto-merge"][..], "squash"),
            (&["--auto-merge", "--merge-method", "merge"], "merge"),
            (&["--auto-merge", "--merge-method", "rebase"], "rebase"),
        ] {
            let command = orchestrator_command(fleet_auto_merge(argv).unwrap());
            assert!(sets(&command, "HORCH_AUTO_MERGE", "1"), "{command}");
            assert!(sets(&command, "HORCH_MERGE_METHOD", method), "{command}");
        }
    }

    #[test]
    fn an_unknown_merge_method_is_refused() {
        let error = fleet_auto_merge(&["--auto-merge", "--merge-method", "octopus"]).unwrap_err();
        assert_eq!(error.kind(), clap::error::ErrorKind::InvalidValue);
    }

    #[test]
    fn the_orchestrator_agent_gets_the_auto_merge_variables_of_its_pane() {
        let agent_env = |env: horch_core::runtime::MapEnv| {
            let mut ctx = RuntimeContext::from_env(&env).unwrap();
            let mailbox = Mailbox::in_context(&ctx, "w1");
            let identity = PaneIdentity::default();
            let mut env = child_env(&mut ctx, &mailbox, ("orchestrator", &identity), None);
            env.retain(|(name, _)| [AUTO_MERGE_ENV, MERGE_METHOD_ENV].contains(&name.as_str()));
            env
        };
        let pane = || horch_core::runtime::MapEnv::new("/").with("HORCH_MERGE_METHOD", "rebase");
        assert_eq!(agent_env(pane()), []);
        assert_eq!(
            agent_env(pane().with("HORCH_AUTO_MERGE", "1")),
            [
                ("HORCH_AUTO_MERGE".to_string(), "1".to_string()),
                ("HORCH_MERGE_METHOD".to_string(), "rebase".to_string()),
            ]
        );
    }

    #[test]
    fn the_orchestrator_agent_gets_the_verify_value_of_its_pane_unchanged() {
        let verify_of = |pane: horch_core::runtime::MapEnv| {
            let mut ctx = RuntimeContext::from_env(&pane).unwrap();
            let mailbox = Mailbox::in_context(&ctx, "w1");
            let identity = PaneIdentity::default();
            child_env(&mut ctx, &mailbox, ("orchestrator", &identity), None)
                .into_iter()
                .find_map(|(name, value)| (name == VERIFY_ENV).then_some(value))
        };
        let pane = || horch_core::runtime::MapEnv::new("/");
        assert_eq!(verify_of(pane()), None);
        for value in ["minimal", "strict", ""] {
            let got = verify_of(pane().with(VERIFY_ENV, value));
            assert_eq!(got.as_deref(), Some(value));
        }
    }

    #[test]
    fn the_orchestrator_briefing_follows_the_auto_merge_variable_of_its_pane() {
        let briefing = |env: horch_core::runtime::MapEnv| {
            let ctx = RuntimeContext::from_env(&env).unwrap();
            let roster = Roster::builtin().unwrap();
            let teammate = roster.require("orchestrator").unwrap();
            let kind = PaneKind::FleetOrchestrator;
            briefing_for(
                &ctx,
                kind,
                &roster,
                teammate,
                "orchestrator",
                Path::new("/h.md"),
            )
            .unwrap()
        };
        let off = briefing(horch_core::runtime::MapEnv::new("/"));
        assert!(off.contains("You do not merge it."), "{off}");
        assert!(!off.contains("horch ledger run merge"), "{off}");
        let on = briefing(horch_core::runtime::MapEnv::new("/").with("HORCH_AUTO_MERGE", "1"));
        assert!(!on.contains("You do not merge it."), "{on}");
        assert!(on.contains("horch ledger run merge"), "{on}");
    }

    #[test]
    fn fleet_help_warns_that_a_merge_can_publish_a_release() {
        let mut cli = <crate::Cli as clap::CommandFactory>::command();
        let help = cli
            .find_subcommand_mut("fleet")
            .unwrap()
            .render_long_help()
            .to_string();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for text in [
            "--auto-merge",
            "Off by default",
            "WARNING: a merge to `main` with a `CHANGELOG.md` line publishes a release",
            "--merge-method <METHOD>",
            "[default: squash]",
        ] {
            assert!(help.contains(text), "{text:?} is not in: {help}");
        }
    }

    #[test]
    fn the_startup_line_names_the_auto_merge_state() {
        let off = auto_merge_line(None);
        assert!(off.starts_with("Auto-merge: off."), "{off}");
        let on = auto_merge_line(Some(MergeMethod::Rebase));
        assert!(on.starts_with("Auto-merge: on (rebase)."), "{on}");
        assert!(on.contains("CHANGELOG.md line publishes a release"), "{on}");
    }

    #[test]
    fn fleet_defaults_to_light_and_names_it_at_startup() {
        assert_eq!(FleetOptions::default().verify(), VerifyProfile::Light);
        let line = verify_line(FleetOptions::default().verify());
        assert!(
            line.starts_with("Verification: light (check, comment-sweep and complexity-sweep;"),
            "{line}"
        );
        assert!(line.contains("--verify full|light|minimal"), "{line}");
    }

    #[test]
    fn verify_briefing_names_the_profile_and_its_steps() {
        let text = verify_briefing(VerifyProfile::Light);
        assert!(text.starts_with("== Verification ==\n"), "{text}");
        assert!(text.contains("profile `light`"), "{text}");
        assert!(
            text.contains("(check, comment-sweep, complexity-sweep, land, pr, cleanup)"),
            "{text}"
        );
        assert!(!text.contains("code-sweep,"), "{text}");
        let full = verify_briefing(VerifyProfile::Full);
        assert!(full.contains(
            "check, comment-sweep, code-sweep, complexity-sweep, recheck, land, pr, cleanup"
        ));
    }

    #[test]
    fn workspace_label_is_the_project_folder_name() {
        assert_eq!(
            label(Path::new("/Users/me/projects/multi-herdr")),
            "multi-herdr"
        );
    }

    #[test]
    fn workspace_label_ignores_a_trailing_slash() {
        assert_eq!(
            label(Path::new("/Users/me/projects/multi-herdr/")),
            "multi-herdr"
        );
    }

    #[test]
    fn workspace_label_falls_back_when_the_path_has_no_folder_name() {
        assert_eq!(label(Path::new("/")), "Herdr Fleet");
        assert_eq!(label(Path::new("")), "Herdr Fleet");
    }

    fn folder_name(path: &Path) -> String {
        path.file_name().unwrap().to_string_lossy().into_owned()
    }

    fn current_dir() -> PathBuf {
        std::env::current_dir().unwrap().canonicalize().unwrap()
    }

    #[test]
    fn workspace_label_resolves_dot_to_the_current_directory_name() {
        assert_eq!(label(Path::new(".")), folder_name(&current_dir()));
    }

    #[test]
    fn workspace_label_resolves_dot_dot_to_the_parent_directory_name() {
        let parent = current_dir().parent().unwrap().to_path_buf();
        assert_eq!(label(Path::new("..")), folder_name(&parent));
    }

    #[test]
    fn workspace_label_normalises_a_path_that_does_not_exist() {
        assert_eq!(label(Path::new("some/dir/.")), "dir");
        assert_eq!(
            label(Path::new("no-such-dir/..")),
            folder_name(&current_dir())
        );
        assert_eq!(
            label(Path::new("/Users/me/projects/multi-herdr/../other")),
            "other"
        );
    }

    #[test]
    fn workspace_label_names_a_real_directory_however_it_is_spelled() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("my-project");
        std::fs::create_dir_all(project.join("sub")).unwrap();

        assert_eq!(label(&project), "my-project");
        assert_eq!(label(&project.join(".")), "my-project");
        assert_eq!(label(&project.join("sub").join("..")), "my-project");
    }
    #[test]
    fn only_the_two_orchestrator_kinds_are_fleet_kinds() {
        let fleet: Vec<&str> = [
            PaneKind::FleetOrchestrator,
            PaneKind::FleetCodexOrchestrator,
            PaneKind::OrchestrationOrchestrator,
            PaneKind::OrchestrationClaude,
            PaneKind::OrchestrationCodex,
        ]
        .into_iter()
        .filter(|k| k.is_fleet())
        .map(PaneKind::as_str)
        .collect();
        assert_eq!(fleet, ["fleet-orchestrator", "fleet-codex-orchestrator"]);
    }

    #[test]
    fn each_pane_kind_names_the_teammate_file_that_backs_it() {
        assert_eq!(PaneKind::FleetOrchestrator.teammate_file(), "orchestrator");
        assert_eq!(
            PaneKind::FleetCodexOrchestrator.teammate_file(),
            "orchestrator-codex"
        );
        assert_eq!(
            PaneKind::OrchestrationOrchestrator.teammate_file(),
            "orchestration-orchestrator"
        );
        assert_eq!(
            PaneKind::OrchestrationClaude.teammate_file(),
            "orchestration-worker"
        );
        assert_eq!(
            PaneKind::OrchestrationCodex.teammate_file(),
            "orchestration-worker"
        );
    }

    #[test]
    fn a_worker_pane_needs_a_model_and_the_others_do_not() {
        for kind in [PaneKind::OrchestrationClaude, PaneKind::OrchestrationCodex] {
            let err = require_model(kind, None).unwrap_err();
            assert!(
                err.to_string()
                    .contains("--model is required for an orchestration worker pane"),
                "{err}"
            );
            assert!(require_model(kind, Some("sonnet")).is_ok());
        }
        assert!(require_model(PaneKind::FleetOrchestrator, None).is_ok());
        assert!(require_model(PaneKind::OrchestrationOrchestrator, None).is_ok());
    }

    #[test]
    fn launch_teammate_patches_the_teammate_per_kind() {
        let roster = Roster::builtin().unwrap();
        let file_model = |name: &str| roster.require(name).unwrap().model.clone();

        let fleet = launch_teammate(&roster, PaneKind::FleetOrchestrator, Some("opus")).unwrap();
        assert_eq!(fleet.name, "orchestrator");
        assert_eq!(fleet.model.as_deref(), Some("opus"));

        let claude = launch_teammate(&roster, PaneKind::OrchestrationClaude, Some("opus")).unwrap();
        assert_eq!(claude.name, "orchestration-worker");
        assert_eq!(claude.model, file_model("orchestration-worker"));
        assert_ne!(claude.agent, HarnessKind::Codex);

        let codex = launch_teammate(&roster, PaneKind::OrchestrationCodex, Some("x")).unwrap();
        assert_eq!(codex.agent, HarnessKind::Codex);
        assert_eq!(codex.effort, None);
    }

    #[test]
    fn session_for_resumes_only_when_asked_and_has_no_workdir_without_a_record() {
        let ctx = test_ctx();
        let id = "11111111-1111-4111-8111-111111111111";
        let identity = PaneIdentity {
            session_id: Some(id.into()),
            ..PaneIdentity::default()
        };
        let (session, workdir) = session_for(&identity, &ctx).unwrap();
        assert_eq!(session, SessionMode::Fresh(Some(id.parse().unwrap())));
        assert_eq!(workdir, None);

        let resume = PaneIdentity {
            resume: true,
            ..identity.clone()
        };
        assert_eq!(
            session_for(&resume, &ctx).unwrap().0,
            SessionMode::Resume(id.parse().unwrap())
        );
        let none = PaneIdentity::default();
        assert_eq!(
            session_for(&none, &ctx).unwrap().0,
            SessionMode::Fresh(None)
        );
    }

    #[test]
    fn resolved_path_is_nothing_for_an_empty_path_or_an_unknown_current_directory() {
        let cwd = Path::new("/base");
        assert_eq!(resolved_path(Path::new(""), Some(cwd)), None);
        assert_eq!(resolved_path(Path::new("no-such-dir/x"), None), None);
    }

    #[test]
    fn resolved_path_joins_a_missing_relative_path_to_the_current_directory() {
        let cwd = Path::new("/base/here");
        assert_eq!(
            resolved_path(Path::new("no-such-dir/./a/../b"), Some(cwd)),
            Some(PathBuf::from("/base/here/no-such-dir/b"))
        );
    }

    #[test]
    fn project_facts_reach_one_level_down() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("Game.uproject"), "").unwrap();
        std::fs::create_dir_all(root.join("ios/App.xcodeproj")).unwrap();
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("a/b/Deep.uplugin"), "").unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join(".git/Hidden.uasset"), "").unwrap();

        let facts = project_facts(root);
        assert!(facts.has_match("*.uproject"), "top level");
        assert!(
            facts.has_match("*.xcodeproj"),
            "one level down, a directory"
        );
        assert!(facts.has_match("b"), "a directory one level down is a name");
        assert!(!facts.has_match("*.uplugin"), "two levels down");
        assert!(!facts.has_match("*.uasset"), "inside a dot-directory");
        assert_eq!(
            project_facts(&root.join("missing")),
            ProjectFacts::default()
        );
    }

    fn ledger_ctx(dir: &Path) -> RuntimeContext {
        RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with_exe("/opt/horch/bin/horch")
                .with("HORCH_STATE_DIR", dir.join("state").to_str().unwrap())
                .with(
                    "HORCH_LEDGER_DB",
                    dir.join("ledger.sqlite3").to_str().unwrap(),
                ),
        )
        .unwrap()
    }

    fn respawn_herdr(dir: &Path) -> PaneHost {
        let bin = dir.join("herdr");
        let warm = crate::test_support::write_warmed(
            &bin,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             'pane get p1') echo '{\"result\":{\"pane\":{\"pane_id\":\"p1\"}}}' ;;\n\
             'tab create --workspace w1 --label orchestrator --cwd /repo --no-focus') echo '{\"result\":{\"root_pane\":{\"pane_id\":\"p10\"}}}' ;;\n\
             warm*) ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        );
        assert!(warm.status.success());
        PaneHost::herdr_bin(bin)
    }

    fn respawn(old_pane: Option<&str>) -> Respawn {
        Respawn {
            run_id: "run-1".into(),
            slug: "r1".into(),
            project_root: "/repo".into(),
            workspace_id: "w1".into(),
            old_pane_id: old_pane.map(str::to_string),
            old_worker_id: "w-old".into(),
            new_worker_id: "w-new".into(),
            number: 2,
            finish_steps: Vec::new(),
        }
    }

    #[test]
    fn trf_39_losing_launch_keeps_the_live_route() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("herdr");
        let warm = crate::test_support::write_warmed(
            &bin,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             'pane get p2') echo '{\"result\":{\"pane\":{\"pane_id\":\"p2\",\"workspace_id\":\"w1\"}}}' ;;\n\
             warm*) ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        );
        assert!(warm.status.success());
        let db = dir.path().join("ledger.sqlite3");
        let mut ctx = RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with_exe("/opt/horch/bin/horch")
                .with(
                    "HORCH_STATE_DIR",
                    dir.path().join("state").to_str().unwrap(),
                )
                .with("HORCH_LEDGER_DB", db.to_str().unwrap())
                .with("HORCH_HERDR_BIN", bin.to_str().unwrap())
                .with("HERDR_PANE_ID", "p2"),
        )
        .unwrap();
        let lock_dir = orchestrator::lock_dir(&db);
        std::fs::create_dir_all(&lock_dir).unwrap();
        let a = orchestrator::lock(&lock_dir, "w1").unwrap().unwrap();
        let mailbox = Mailbox::under(&ctx.paths.state_root, "w1");
        std::fs::create_dir_all(mailbox.dir()).unwrap();
        mailbox.register_role("orchestrator", "p1").unwrap();

        let Err(err) = register_pane(&mut ctx, "orchestrator", &PaneIdentity::default(), true)
        else {
            panic!("a 2nd orchestrator refuses");
        };
        let err = err.to_string();
        assert!(err.contains("already runs in workspace w1"), "{err}");
        assert_eq!(mailbox.pane_for("orchestrator").as_deref(), Some("p1"));

        drop(a);
        let (_mb, pane, lock) =
            register_pane(&mut ctx, "orchestrator", &PaneIdentity::default(), true).unwrap();
        assert_eq!(pane, "p2");
        assert!(lock.is_some());
        assert_eq!(mailbox.pane_for("orchestrator").as_deref(), Some("p2"));
    }

    #[test]
    fn trf_38_a_respawn_runs_in_the_old_pane_or_in_a_tab_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let herdr = respawn_herdr(dir.path());
        let ws = respawn_pane(&herdr, &respawn(Some("p1"))).unwrap();
        assert_eq!(
            (ws.workspace_id.as_str(), ws.root_pane_id.as_str()),
            ("w1", "p1")
        );
        let ws = respawn_pane(&herdr, &respawn(Some("p-gone"))).unwrap();
        assert_eq!(
            ws.root_pane_id, "p10",
            "a gone pane: a new pane in the same workspace"
        );
        let ws = respawn_pane(&herdr, &respawn(None)).unwrap();
        assert_eq!(
            (ws.workspace_id.as_str(), ws.root_pane_id.as_str()),
            ("w1", "p10")
        );
    }

    #[test]
    fn trf_38_the_respawn_pane_carries_its_first_instruction() {
        let ctx = test_ctx();
        let record = |respawn: Option<String>| PaneRecord {
            record_id: "rec-1",
            session_id: None,
            resume: false,
            respawn,
        };
        let kind = PaneKind::FleetOrchestrator;
        let r = respawn(None);
        let with = pane_command_for(
            &ctx,
            "orchestrator",
            kind,
            None,
            Some(record(Some(r.env_value()))),
            None,
        )
        .unwrap();
        assert!(with.contains("HORCH_ORCHESTRATOR_RESPAWN=r1 2"), "{with}");
        let without =
            pane_command_for(&ctx, "orchestrator", kind, None, Some(record(None)), None).unwrap();
        assert!(!without.contains("HORCH_ORCHESTRATOR_RESPAWN"), "{without}");

        let (slug, number) = orchestrator::parse_respawn_env(&r.env_value()).unwrap();
        let handoff = Path::new("/st/handoffs/w1/orchestrator-whats-next.md");
        let first = orchestrator::first_instruction(&slug, number, handoff);
        for item in [
            "/st/handoffs/w1/orchestrator-whats-next.md",
            "ai_docs/plans/r1/decisions.md",
            "horch ledger status",
        ] {
            assert!(first.contains(item), "{first}");
        }
    }

    #[test]
    fn the_steward_is_spawned_by_horch() {
        let ctx = steward_context(&test_ctx());
        assert_eq!(ctx.settings.invoked_by.as_deref(), Some("horch"));
    }

    #[test]
    fn a_fleet_start_is_a_fresh_invocation_of_the_operator() {
        let options = FleetOptions::default();
        let row = fleet_invocation("/repo", FleetFlavor::Sol, false, &options);
        assert_eq!(row.requested, "orchestrator-codex");
        assert_eq!(row.mode, InvocationMode::Fresh);
        assert_eq!(row.by, InvokedBy::Operator);
        assert_eq!(row.project.as_deref(), Some("/repo"));
        assert_eq!((row.run, row.replaces), (None, None));
        assert_eq!(row.flags, [""; 0]);
        let auto = fleet_invocation("/repo", FleetFlavor::Opus, true, &options);
        assert_eq!(auto.requested, "orchestrator");
        assert_eq!(auto.flags, ["auto_flavor"]);
    }

    #[test]
    fn a_fleet_resume_is_a_resume_invocation() {
        let options = FleetOptions {
            resume: Some("s-1".into()),
            ..Default::default()
        };
        let row = fleet_invocation("/repo", FleetFlavor::Opus, false, &options);
        assert_eq!(row.mode, InvocationMode::Resume);
    }

    #[test]
    fn a_respawn_without_a_pane_replaces_the_old_worker() {
        let options = FleetOptions {
            respawn: Some(respawn(None)),
            ..Default::default()
        };
        let row = fleet_invocation("/repo", FleetFlavor::Opus, false, &options);
        assert_eq!(row.mode, InvocationMode::Replace);
        assert_eq!(row.by, InvokedBy::Respawn);
        assert_eq!(row.run.as_deref(), Some("r1"));
        assert_eq!(row.replaces.as_deref(), Some("w-old"));
    }

    fn launch(respawn: Option<Respawn>, herdr_cases: &str) -> (Result<()>, Invocation) {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("herdr");
        let script = format!(
            "#!/bin/sh\ncase \"$*\" in\n{herdr_cases}\n\
             'workspace close '*) echo '{{}}' ;;\nwarm*) ;;\n*) exit 1 ;;\nesac\n"
        );
        assert!(crate::test_support::write_warmed(&bin, &script, &["warm"])
            .status
            .success());
        let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
        let env = horch_core::runtime::MapEnv::new(dir.path())
            .with_exe("/opt/horch/bin/horch")
            .with("HOME", &path("home"))
            .with("HORCH_STATE_DIR", &path("state"))
            .with("HORCH_DATA_DIR", &path("data"))
            .with("HORCH_LEDGER_DB", &path("ledger.sqlite3"))
            .with("HORCH_PROJECT_DIR", &path("repo"))
            .with("HORCH_HERDR_BIN", &path("herdr"))
            .with("HORCH_CODEX_BIN", &path("no-codex"))
            .with("HORCH_FAULT", "delivery-probe-ms:100");
        let mut ctx = RuntimeContext::from_env(&env).unwrap();
        let cwd = path("repo");
        std::fs::create_dir(&cwd).unwrap();
        let options = FleetOptions {
            respawn,
            ..Default::default()
        };
        let host = PaneHost::herdr_bin(bin);
        let row = fleet_invocation(&cwd, FleetFlavor::Opus, false, &options);
        let result = launch_recorded(&mut ctx, &host, FleetFlavor::Opus, &options, row);
        (result, only_invocation(&ctx))
    }

    fn only_invocation(ctx: &RuntimeContext) -> Invocation {
        let dir = ctx.paths.state_root.join("telemetry");
        let text: String = std::fs::read_dir(dir)
            .unwrap()
            .map(|f| f.unwrap().path())
            .filter(|p| p.to_string_lossy().contains("/invocations-"))
            .map(|p| std::fs::read_to_string(p).unwrap())
            .collect();
        assert_eq!(text.lines().count(), 1, "{text}");
        serde_json::from_str(&text).unwrap()
    }

    const OLD_PANE: &str = r#"'pane get p1') echo '{"result":{"pane":{"pane_id":"p1"}}}' ;;"#;
    const NEW_SPACE: &str = r#"'workspace create '*) echo '{"result":{"workspace":{"workspace_id":"w5"},"root_pane":{"pane_id":"p5"}}}' ;;"#;

    #[test]
    fn a_respawn_records_1_spawned_row_of_its_run() {
        let cases = format!("{OLD_PANE}\n'pane run '*) ;;");
        let (result, row) = launch(Some(respawn(Some("p1"))), &cases);
        result.unwrap();
        assert_eq!(row.outcome, InvocationOutcome::Spawned);
        assert_eq!(row.ran_as.as_deref(), Some("orchestrator"));
        assert_eq!(row.replaces.as_deref(), Some("p1"));
        assert_eq!(row.workspace.as_deref(), Some("w1"));
        assert_eq!(row.agent.as_deref(), Some("claude"));
        assert_eq!(row.pool.as_deref(), Some("claude"));
        assert_eq!(row.ran_pool.as_deref(), Some("claude"));
        assert_eq!(row.role.as_deref(), Some("orchestrator"));
        assert!(row.record_id.is_some() && row.launch_ms.is_some());
    }

    #[test]
    fn a_respawn_without_a_workspace_pane_is_a_launch_failure() {
        let (result, row) = launch(Some(respawn(None)), "");
        assert!(result.is_err());
        assert_eq!(row.outcome, InvocationOutcome::LaunchFailed);
        assert_eq!((row.record_id, row.ran_pool), (None, None));
        assert!(row.reason.is_some());
    }

    #[test]
    fn an_orchestrator_start_error_is_a_launch_failure_with_its_record() {
        let (result, row) = launch(None, NEW_SPACE);
        assert!(result.is_err());
        assert_eq!(row.outcome, InvocationOutcome::LaunchFailed);
        assert_eq!(row.workspace.as_deref(), Some("w5"));
        assert!(row.record_id.is_some());
    }

    #[test]
    fn an_orchestrator_pane_that_exits_at_once_is_a_launch_failure() {
        let cases = format!("{NEW_SPACE}\n'pane run '*) ;;");
        let (result, row) = launch(None, &cases);
        assert!(result.is_err());
        assert_eq!(row.outcome, InvocationOutcome::LaunchFailed);
        let reason = row.reason.unwrap();
        assert!(
            reason.starts_with("the orchestrator pane p5 exited"),
            "{reason}"
        );
        assert_eq!(row.ran_pool, None);
    }

    #[test]
    fn a_live_orchestrator_pane_is_a_spawned_row() {
        let cases = format!(
            "{NEW_SPACE}\n'pane run '*) ;;\n{}",
            OLD_PANE.replace("p1", "p5")
        );
        let (result, row) = launch(None, &cases);
        result.unwrap();
        assert_eq!(row.outcome, InvocationOutcome::Spawned);
        assert_eq!(row.by, InvokedBy::Operator);
        assert_eq!(row.workspace.as_deref(), Some("w5"));
    }

    #[test]
    fn trf_38_a_respawn_keeps_the_flavor_of_the_dead_orchestrator() {
        for f in [
            FleetFlavor::Opus,
            FleetFlavor::Fable,
            FleetFlavor::Astra,
            FleetFlavor::Sol,
        ] {
            assert_eq!(flavor_of_model(f.model()), f);
        }
        assert_eq!(flavor_of_model("some-model"), FleetFlavor::Opus);
    }

    fn launch_in_w2(ctx: &RuntimeContext, root: &Path) {
        let launch = Launch {
            root,
            workspace: "w2",
            pane: "p2",
            respawn: None,
            identity: &PaneIdentity::default(),
        };
        taskledger_claim::at_launch(ctx, &launch).unwrap();
    }

    #[test]
    fn trf_38_a_fleet_launch_claims_the_run_after_fleet_stop() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        launch_in_w2(&ctx, &root);
        assert!(!ctx.paths.ledger_db.exists());

        let mut store = horch_core::taskledger::open(&ctx).unwrap();
        let run = store
            .immediate(|tx| {
                horch_core::taskledger::runs::create(
                    tx,
                    &root,
                    &horch_core::taskledger::runs::NewRun {
                        slug: "r1".into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        assert_eq!(fleet_stop(&ctx, root.to_str()).unwrap(), ExitCode::SUCCESS);
        launch_in_w2(&ctx, &root);
        let after = horch_core::taskledger::runs::get(store.conn(), &run.run_id).unwrap();
        assert_eq!(after.workspace_id.as_deref(), Some("w2"));
        assert_eq!(
            orchestrator::guard(store.conn(), &run.run_id)
                .unwrap()
                .stopped_at,
            None
        );
    }

    fn held_run_fixture(
        dir: &Path,
    ) -> (
        RuntimeContext,
        PathBuf,
        horch_core::taskledger::Store,
        horch_core::taskledger::runs::Run,
        Mailbox,
        PathBuf,
        horch_core::fsx::DirLockGuard,
    ) {
        let bin = dir.join("herdr");
        let warm = crate::test_support::write_warmed(
            &bin,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             'pane get p2') echo '{\"result\":{\"pane\":{\"pane_id\":\"p2\",\"workspace_id\":\"w2\"}}}' ;;\n\
             warm*) ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        );
        assert!(warm.status.success());
        let db = dir.join("ledger.sqlite3");
        let ctx = RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with_exe("/opt/horch/bin/horch")
                .with("HORCH_STATE_DIR", dir.join("state").to_str().unwrap())
                .with("HORCH_LEDGER_DB", db.to_str().unwrap())
                .with("HORCH_HERDR_BIN", bin.to_str().unwrap())
                .with("HERDR_PANE_ID", "p2"),
        )
        .unwrap();
        let root = dir.join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let mut store = horch_core::taskledger::open(&ctx).unwrap();
        let run = store
            .immediate(|tx| {
                horch_core::taskledger::runs::create(
                    tx,
                    &root,
                    &horch_core::taskledger::runs::NewRun {
                        slug: "r1".into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let lock_dir = orchestrator::lock_dir(&db);
        std::fs::create_dir_all(&lock_dir).unwrap();
        let a = orchestrator::lock(&lock_dir, "w1").unwrap().unwrap();
        let w1 = Mailbox::under(&ctx.paths.state_root, "w1");
        std::fs::create_dir_all(w1.dir()).unwrap();
        w1.register_role("orchestrator", "p1").unwrap();
        (ctx, root, store, run, w1, lock_dir, a)
    }

    #[test]
    fn trf_38_a_fleet_beside_a_live_run_starts_without_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ctx, root, store, run, w1, lock_dir, _a) = held_run_fixture(dir.path());
        let before = horch_core::taskledger::runs::get(store.conn(), &run.run_id).unwrap();

        let (_, pane, lock) = register_fleet_pane(
            &mut ctx,
            "orchestrator",
            &PaneIdentity::default(),
            &root,
            None,
        )
        .expect("a fleet beside a live run starts");
        assert_eq!(pane, "p2");
        assert!(lock.is_some());
        let w2 = Mailbox::under(&ctx.paths.state_root, "w2");
        assert_eq!(w2.pane_for("orchestrator").as_deref(), Some("p2"));
        let Lock::Held(holder) = orchestrator::lock_owner(&lock_dir, "w2") else {
            panic!("the launch holds the lock of its workspace")
        };
        assert_eq!(holder.pid, std::process::id());
        assert_eq!(w1.pane_for("orchestrator").as_deref(), Some("p1"));
        assert_eq!(
            horch_core::taskledger::runs::get(store.conn(), &run.run_id).unwrap(),
            before
        );
    }

    #[test]
    fn trf_38_a_refused_respawn_writes_no_route() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ctx, root, store, run, w1, lock_dir, _a) = held_run_fixture(dir.path());
        let before = horch_core::taskledger::runs::get(store.conn(), &run.run_id).unwrap();

        let Err(err) = register_fleet_pane(
            &mut ctx,
            "orchestrator",
            &PaneIdentity::default(),
            &root,
            Some("r1"),
        ) else {
            panic!("a skipped claim refuses the respawn");
        };
        assert_eq!(
            err.to_string(),
            format!(
                "the launch starts no orchestrator: run r1 is held in workspace w1 by PID {}",
                std::process::id()
            )
        );
        let w2 = Mailbox::under(&ctx.paths.state_root, "w2");
        assert_eq!(w2.pane_for("orchestrator"), None);
        assert!(!w2.dir().join("orchestrator.id").exists());
        assert_eq!(orchestrator::lock_owner(&lock_dir, "w2"), Lock::Free);
        assert_eq!(w1.pane_for("orchestrator").as_deref(), Some("p1"));
        assert_eq!(
            horch_core::taskledger::runs::get(store.conn(), &run.run_id).unwrap(),
            before
        );
    }

    #[test]
    fn trf_44_a_fleet_launch_writes_the_harness_on_its_orchestrator_rows() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let roster = Roster::builtin().unwrap();
        let teammate =
            launch_teammate(&roster, PaneKind::FleetCodexOrchestrator, Some("gpt-x")).unwrap();
        assert_eq!(
            record_orchestrator_harness(&ctx, "w1", &teammate, Some("gpt-x")).unwrap(),
            0
        );
        assert!(!ctx.paths.ledger_db.exists());

        let mut store = horch_core::taskledger::open(&ctx).unwrap();
        let (live, ended) = store
            .immediate(|tx| {
                use horch_core::taskledger::model::WorkerKind;
                use horch_core::taskledger::workers::{self, NewWorker};
                let run = horch_core::taskledger::runs::create(
                    tx,
                    &root,
                    &horch_core::taskledger::runs::NewRun {
                        slug: "r1".into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )?;
                let row = |tx: &rusqlite::Transaction, status: &str| {
                    let id = workers::insert(
                        tx,
                        &NewWorker {
                            run_id: run.run_id.clone(),
                            kind: Some(WorkerKind::Orchestrator),
                            persona: "orchestrator".into(),
                            role: Some("orchestrator".into()),
                            workspace_id: Some("w1".into()),
                            ..Default::default()
                        },
                    )?;
                    tx.execute(
                        "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                        rusqlite::params![id, status],
                    )?;
                    anyhow::Ok(id)
                };
                Ok((row(tx, "working")?, row(tx, "stopped")?))
            })
            .unwrap();
        assert_eq!(
            record_orchestrator_harness(&ctx, "w1", &teammate, Some("gpt-x")).unwrap(),
            1
        );
        let get = |id: &str| horch_core::taskledger::workers::get(store.conn(), id).unwrap();
        assert_eq!(get(&live).harness.as_deref(), Some("codex"));
        assert_eq!(get(&live).model.as_deref(), Some("gpt-x"));
        assert_eq!(get(&ended).harness, None);
    }

    #[test]
    fn trf_39_fleet_stop_records_the_stop_of_each_active_run() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let mut store = horch_core::taskledger::open(&ctx).unwrap();
        let run = store
            .immediate(|tx| {
                horch_core::taskledger::runs::create(
                    tx,
                    &root,
                    &horch_core::taskledger::runs::NewRun {
                        slug: "r1".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let stopped = |store: &horch_core::taskledger::Store| {
            orchestrator::guard(store.conn(), &run.run_id)
                .unwrap()
                .stopped_at
        };
        assert_eq!(stopped(&store), None);
        assert_eq!(fleet_stop(&ctx, root.to_str()).unwrap(), ExitCode::SUCCESS);
        let first = stopped(&store).expect("the stop is recorded");
        assert_eq!(fleet_stop(&ctx, root.to_str()).unwrap(), ExitCode::SUCCESS);
        assert_eq!(stopped(&store), Some(first), "the first stop stays");
    }

    #[test]
    fn trf_40_a_second_fleet_orchestrator_in_a_workspace_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let held = hold_orchestrator_lock(&ctx, "w1").unwrap();
        let err = hold_orchestrator_lock(&ctx, "w1").unwrap_err().to_string();
        assert!(
            err.contains(&format!(
                "an orchestrator already runs in workspace w1 (PID {})",
                std::process::id()
            )),
            "{err}"
        );
        assert!(
            hold_orchestrator_lock(&ctx, "w2").is_ok(),
            "1 lock per workspace"
        );
        drop(held);
        assert!(
            hold_orchestrator_lock(&ctx, "w1").is_ok(),
            "free after the agent ends"
        );
    }

    #[test]
    fn trf_45_fleet_names_the_task_ledger_for_session_records() {
        let tmp = tempfile::tempdir().unwrap();
        let ledger = SessionLedger::for_project(tmp.path(), "/p");
        let line = session_records_line(&ledger);
        let db = ledger.store().db().display().to_string();
        assert_eq!(line, format!("Session records (task ledger): {db}"));
        assert!(!line.contains(".json"), "{line}");
    }
}
