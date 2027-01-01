mod pane;
mod respawn;
mod start_view;
mod steward;

use std::cell::OnceCell;
use std::io::{self, IsTerminal as _, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use horch::project::project_facts;
use horch_core::clock::{
    self,
    civil::{DateTime, Utc},
};
use horch_core::execution::legacy::{Record, KIND_ORCHESTRATOR};
use horch_core::execution::records::ORCHESTRATING_TASK;
use horch_core::execution::store::ExecutionStore;
use horch_core::execution::{ExecutionStatus, LaunchStage};
use horch_core::harness::{launch, HarnessKind};
use horch_core::ids::SessionId;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::procid::{self, Identity, Stop};
use horch_core::routing::quota::{self, QuotaView, State};
use horch_core::runtime::{Backend, RuntimeContext};
use horch_core::skills::{harness_support, SkillResolution};
use horch_core::taskledger::model::{
    RunStatus, TaskStatus, VerifyProfile, WorkerKind, WorkerStatus, VERIFY_ENV,
};
use horch_core::taskledger::orchestrator::{self, Respawn};
use horch_core::taskledger::session_liveness::{self, State as SessionState};
use horch_core::taskledger::sessions::{self, ConversationState, SessionSummary};
use horch_core::taskledger::{self, runs, takeover, tasks, workers, Store};
use horch_core::telemetry::invocations::{
    Invocation, InvocationMode, InvocationOutcome, InvokedBy,
};
use horch_core::usage::Locations;
use horch_core::workspace::model::{Direction, NewWorkspace, Pane};
use horch_core::workspace::paneshell::PaneShell;
use horch_core::workspace::typed_line;
use horch_core::workspace::PaneHost;

use super::doctor;
use respawn::respawn_pane;
use start_view::{InterruptedAction, Key, PickerChoice, StartHeader, WarningItem};
use steward::start_worktree_steward;

pub(super) use pane::register_pane;
pub use pane::{pane_launch, PaneIdentity};
pub use respawn::respawn_orchestrator;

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
    let dir = requested_dir(ctx, cwd)?;
    let git = taskledger::git::Git::new(&ctx.bins.harness.git);
    let root = match git.main_root(&dir) {
        Some(root) if dir.is_absolute() && dir.canonicalize().is_ok_and(|path| path == root) => dir,
        Some(root) => root,
        None if dir.is_absolute() => dir,
        None => dir.canonicalize().unwrap_or(dir),
    };
    Ok(root.to_string_lossy().into_owned())
}

fn requested_dir(ctx: &RuntimeContext, cwd: Option<&str>) -> Result<PathBuf> {
    cwd.map_or_else(|| ctx.paths.current_dir(), |cwd| Ok(PathBuf::from(cwd)))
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
        if let Some(profile) = options.verify {
            env.push((VERIFY_ENV, profile.as_str()));
        }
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
    pub resume_picker: bool,
    pub all: bool,
    pub explicit_flavor: bool,
    pub takeover_briefing: Option<String>,
    pub(crate) takeover_runs: Vec<String>,
    pub(crate) takeover_previous_worker: Option<String>,
    pub(crate) allow_unknown_owner: bool,
    pub(crate) recorded_model: Option<String>,
    pub verify: Option<VerifyProfile>,
    pub auto_merge: Option<MergeMethod>,
    pub respawn: Option<Respawn>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeArg {
    None,
    Picker,
    Session(String),
}

impl FleetOptions {
    pub fn verify(&self) -> VerifyProfile {
        self.verify.unwrap_or(VerifyProfile::DEFAULT)
    }

    pub(crate) fn with_resume(mut self, resume: Option<String>) -> Self {
        self.resume_picker = resume.as_deref() == Some("");
        self.resume = resume.filter(|id| !id.is_empty());
        self
    }

    fn resume_arg(&self) -> ResumeArg {
        match &self.resume {
            Some(id) => ResumeArg::Session(id.clone()),
            None if self.resume_picker => ResumeArg::Picker,
            None => ResumeArg::None,
        }
    }

    fn model(&self, flavor: FleetFlavor) -> &str {
        self.recorded_model
            .as_deref()
            .unwrap_or_else(|| flavor.model())
    }
}

fn verify_briefing(profile: VerifyProfile) -> String {
    let steps: Vec<&str> = profile.steps().iter().map(|s| s.as_str()).collect();
    format!(
        "== Verification ==\n\
         The operator started this fleet with verification profile `{profile}`: \
         {summary}. `horch ledger run new` takes the run's finish steps from it \
         ({steps}); do not pass --steps or --verify unless the operator asks or \
         `horch workflow plan` prints it. \
         A task is finished when `horch ledger finish` passed every step of its \
         run. An existing run keeps the steps it was created with.",
        summary = profile.summary(),
        steps = steps.join(", "),
    )
}

fn auto_merge_label(method: Option<MergeMethod>) -> String {
    match method {
        Some(method) => format!("on ({})", method.as_str()),
        None => "off".into(),
    }
}

pub fn fleet_with(
    ctx: &RuntimeContext,
    cwd: Option<&str>,
    flavor: FleetFlavor,
    options: &FleetOptions,
) -> Result<()> {
    super::update::before_fleet(ctx, options.no_update);
    doctor::check(ctx)?;
    let cwd = resolve_cwd(ctx, cwd)?;
    let mut read_key = start_view::read_tty_key;
    let mut output = io::stdout();
    let mut terminal = Terminal {
        read_key: &mut read_key,
        out: &mut output,
    };
    let interactive = io::stdin().is_terminal() && io::stdout().is_terminal();
    select_fleet(
        ctx,
        &cwd,
        flavor,
        options,
        interactive.then_some(&mut terminal),
    )
}

fn start_fleet(
    ctx: &RuntimeContext,
    cwd: &str,
    flavor: FleetFlavor,
    options: &FleetOptions,
) -> Result<()> {
    let auto = flavor == FleetFlavor::Auto;
    let flavor = choose_flavor(ctx, flavor)?;
    let herdr = PaneHost::of(ctx);
    let mut ctx = ctx.clone();
    ctx.paths.project_dir = Some(PathBuf::from(cwd));
    let row = fleet_invocation(cwd, flavor, auto, options);
    launch_recorded(&mut ctx, &herdr, flavor, options, row)
}

struct Terminal<'a> {
    read_key: &'a mut dyn FnMut() -> io::Result<Key>,
    out: &'a mut dyn Write,
}

struct FleetSessions {
    listed: Vec<SessionSummary>,
    direct: Option<SessionSummary>,
    warnings: Vec<WarningItem>,
    now: DateTime<Utc>,
    panes: LivePanes,
}

fn select_fleet(
    ctx: &RuntimeContext,
    cwd: &str,
    flavor: FleetFlavor,
    options: &FleetOptions,
    mut terminal: Option<&mut Terminal<'_>>,
) -> Result<()> {
    if options.respawn.is_some() {
        return start_fleet(ctx, cwd, flavor, options);
    }
    let resume = options.resume_arg();
    let start = collect_start(ctx, cwd, options, &resume)?;
    let header = StartHeader {
        version: super::selfupdate::CURRENT,
        flavor_label: flavor.label(),
        verify_label: options.verify().as_str(),
        auto_merge_label: &auto_merge_label(options.auto_merge),
        project_display: cwd,
    };
    let list_requested = options.all || resume == ResumeArg::Picker;
    let opens_picker = options.resume.is_none() && (list_requested || !start.listed.is_empty());
    if let Some(terminal) = terminal.as_deref_mut().filter(|_| opens_picker) {
        return pick_fleet(ctx, &header, flavor, options, &start, terminal);
    }
    print_static_start(&header, &start, list_requested, options.all);
    if let Some(session) = &start.direct {
        return dispatch_session(ctx, session, flavor, options, terminal, &start.panes);
    }
    if list_requested && options.resume.is_none() {
        return Ok(());
    }
    start_fleet(ctx, cwd, flavor, options)
}

fn collect_start(
    ctx: &RuntimeContext,
    cwd: &str,
    options: &FleetOptions,
    resume: &ResumeArg,
) -> Result<FleetSessions> {
    let mut start = FleetSessions {
        listed: Vec::new(),
        direct: None,
        warnings: host_start_warnings(ctx, options.auto_merge),
        now: clock::now(),
        panes: LivePanes::default(),
    };
    if let Err(error) = read_start_ledger(ctx, cwd, options, resume, &mut start) {
        if options.all || resume != &ResumeArg::None {
            return Err(error);
        }
        start.warnings.push(WarningItem {
            message: format!("Cannot list orchestrator sessions: {error:#}. Starting a new fleet."),
            fix: None,
        });
    }
    Ok(start)
}

fn read_start_ledger(
    ctx: &RuntimeContext,
    cwd: &str,
    options: &FleetOptions,
    resume: &ResumeArg,
    start: &mut FleetSessions,
) -> Result<()> {
    let Some(store) = taskledger::open_existing(ctx)? else {
        return Ok(());
    };
    let query = sessions::ListQuery {
        project_root: Some(Path::new(cwd)),
        include_all: options.all,
        now: start.now,
        locations: &Locations::from_context(ctx),
        cache_dir: &ctx.paths.state_root,
    };
    let evidence = session_liveness::Os {
        panes: &|backend| start.panes.for_backend(ctx, backend),
    };
    let (listed, direct) = read_fleet_sessions(&store, &query, &evidence, resume)?;
    let runs = runs::of_project(store.conn(), Path::new(cwd))?;
    start
        .warnings
        .extend(verification_warning(&runs, options.verify()));
    start.listed = listed;
    start.direct = direct;
    Ok(())
}

fn read_fleet_sessions(
    store: &Store,
    query: &sessions::ListQuery<'_>,
    evidence: &dyn session_liveness::Evidence,
    resume: &ResumeArg,
) -> Result<(Vec<SessionSummary>, Option<SessionSummary>)> {
    let listed = sessions::list(store.conn(), query, evidence)?;
    let direct = match resume {
        ResumeArg::Session(id) => sessions::find_by_session_id(store.conn(), id, query, evidence)?,
        _ => None,
    };
    Ok((listed, direct))
}

#[derive(Default)]
struct LivePanes {
    herdr: OnceCell<Result<Vec<Pane>, String>>,
    hc: OnceCell<Result<Vec<Pane>, String>>,
}

impl LivePanes {
    fn cache(&self, backend: Backend) -> &OnceCell<Result<Vec<Pane>, String>> {
        match backend {
            Backend::Herdr => &self.herdr,
            Backend::Hc => &self.hc,
        }
    }

    fn for_backend(&self, ctx: &RuntimeContext, backend: Backend) -> Result<Vec<Pane>> {
        self.cache(backend)
            .get_or_init(|| pane_snapshot(ctx, backend).map_err(|error| format!("{error:#}")));
        self.cached(backend)
    }

    fn cached(&self, backend: Backend) -> Result<Vec<Pane>> {
        self.cache(backend)
            .get()
            .context("pane backend was not sampled")?
            .as_ref()
            .cloned()
            .map_err(|message| anyhow::anyhow!("{message}"))
    }
}

fn pane_snapshot(ctx: &RuntimeContext, backend: Backend) -> Result<Vec<Pane>> {
    let host = PaneHost::for_backend(ctx, backend).with_timeout(Duration::from_secs(5));
    let mut panes = Vec::new();
    for workspace in host.workspace_list()? {
        let mut in_workspace = host.pane_list(&workspace.workspace_id)?;
        for pane in &mut in_workspace {
            pane.workspace_id
                .get_or_insert_with(|| workspace.workspace_id.clone());
        }
        panes.extend(in_workspace);
    }
    Ok(panes)
}

const FLEET_COMMANDS: &str = "Commands: horch fleet --resume [id]  |  horch fleet --all";

fn pick_fleet(
    ctx: &RuntimeContext,
    header: &StartHeader<'_>,
    flavor: FleetFlavor,
    options: &FleetOptions,
    start: &FleetSessions,
    terminal: &mut Terminal<'_>,
) -> Result<()> {
    writeln!(terminal.out, "{}\n", start_view::format_header(header))?;
    writeln!(terminal.out, "{FLEET_COMMANDS}")?;
    if !start.warnings.is_empty() {
        writeln!(
            terminal.out,
            "{}",
            start_view::format_warnings(&start.warnings)
        )?;
    }
    writeln!(terminal.out)?;
    let choice = start_view::run_picker_with(
        &start.listed,
        "Start new fleet",
        options.all,
        start.now,
        terminal.read_key,
        terminal.out,
    )?;
    match choice {
        PickerChoice::Quit => Ok(()),
        PickerChoice::StartNew => start_fleet(ctx, header.project_display, flavor, options),
        PickerChoice::Session(index) => dispatch_session(
            ctx,
            &start.listed[index],
            flavor,
            options,
            Some(terminal),
            &start.panes,
        ),
    }
}

fn print_static_start(
    header: &StartHeader<'_>,
    start: &FleetSessions,
    list_requested: bool,
    all: bool,
) {
    if !list_requested || start.listed.is_empty() {
        crate::output::println(&start_view::format_static_start(
            header,
            &start.listed,
            start.now,
            &start.warnings,
        ));
        return;
    }
    let heading = if all {
        "All orchestrator sessions on this computer"
    } else {
        "Project orchestrator sessions"
    };
    let mut lines = vec![
        start_view::format_header(header),
        String::new(),
        heading.into(),
    ];
    for session in &start.listed {
        lines.extend(start_view::format_session_row(
            session, start.now, all, false, None,
        ));
    }
    lines.extend([
        String::new(),
        FLEET_COMMANDS.into(),
        start_view::format_warnings(&start.warnings),
    ]);
    crate::output::println(lines.join("\n").trim_end());
}

fn host_start_warnings(ctx: &RuntimeContext, auto_merge: Option<MergeMethod>) -> Vec<WarningItem> {
    let mut warnings = Vec::new();
    if let Some(message) = ctx.paths.ledger_isolation_warning() {
        warnings.push(WarningItem { message, fix: None });
    }
    if let Some(message) = super::spawn::live_orchestrator_warning(ctx) {
        warnings.push(WarningItem { message, fix: None });
    }
    if ctx.herdr.backend == Backend::Herdr {
        warnings.extend(missing_integrations(&PaneHost::of(ctx)));
        warnings.extend(
            super::restore::resume_warning_item(ctx).map(|(message, fix)| WarningItem {
                message,
                fix: Some(fix),
            }),
        );
    }
    if auto_merge.is_some() {
        warnings.push(WarningItem {
            message: "An auto-merge to main with a CHANGELOG.md line publishes a release.".into(),
            fix: None,
        });
    }
    warnings
}

fn verification_warning(runs: &[runs::Run], profile: VerifyProfile) -> Option<WarningItem> {
    let desired = profile.steps();
    let names: Vec<_> = runs
        .iter()
        .filter_map(|run| differing_verification(run, &desired))
        .collect();
    let affected = match names.as_slice() {
        [] => return None,
        [name] => format!("1 active run keeps its verification settings ({name})"),
        [first, second] => {
            format!("2 active runs keep their verification settings ({first}, {second})")
        }
        [first, second, rest @ ..] => format!(
            "{} active runs keep their verification settings ({first}, {second}, and {} more)",
            names.len(),
            rest.len()
        ),
    };
    Some(WarningItem {
        message: format!("{affected}. New runs use {profile}."),
        fix: None,
    })
}

fn differing_verification<'a>(
    run: &'a runs::Run,
    desired: &[taskledger::model::StepName],
) -> Option<&'a str> {
    let steps = run.steps().ok()?;
    (run.status == RunStatus::Active.as_str() && steps != desired).then_some(run.slug.as_str())
}

fn dispatch_session(
    ctx: &RuntimeContext,
    session: &SessionSummary,
    flavor: FleetFlavor,
    options: &FleetOptions,
    mut terminal: Option<&mut Terminal<'_>>,
    panes: &LivePanes,
) -> Result<()> {
    let root = Path::new(&session.project_root);
    anyhow::ensure!(
        root.is_dir(),
        "cannot start session: project folder {} no longer exists",
        root.display()
    );
    match &session.state {
        SessionState::Running {
            workspace_id,
            pane_id,
            backend,
        } => {
            return focus_orchestrator(ctx, *backend, workspace_id, pane_id);
        }
        SessionState::RunningWithoutWindow { pid, started } => {
            if !stop_windowless(*pid, *started, terminal.as_deref_mut())? {
                return Ok(());
            }
        }
        SessionState::Unknown { reason } => {
            if !confirm_unknown(*reason, terminal.as_deref_mut())? {
                return Ok(());
            }
        }
        SessionState::Interrupted { .. } => {}
    }
    restart_session(ctx, session, flavor, options, terminal, panes)
}

fn focus_orchestrator(
    ctx: &RuntimeContext,
    backend: Backend,
    workspace_id: &str,
    pane_id: &str,
) -> Result<()> {
    PaneHost::for_backend(ctx, backend).focus_pane(workspace_id, pane_id)?;
    print_fleet_message(&format!(
        "Focused running orchestrator pane {pane_id} in workspace {workspace_id}."
    ));
    crate::output::println(&start_view::format_copyable(
        "To end it, close the pane after running:",
        "horch fleet stop",
    ));
    Ok(())
}

fn stop_windowless(pid: u32, started: u64, terminal: Option<&mut Terminal<'_>>) -> Result<bool> {
    let Some(terminal) = terminal else {
        bail!("orchestrator process PID {pid} is still running without a window; stop it first");
    };
    if !start_view::confirm_stop_pid_with(pid, terminal.read_key, terminal.out)? {
        return Ok(false);
    }
    procid::stop_same(pid, started, Stop::Term);
    let mut identity = wait_for_stop(pid, started, Duration::from_secs(5));
    if identity == Identity::Same {
        procid::stop_same(pid, started, Stop::Kill);
        identity = wait_for_stop(pid, started, Duration::from_millis(300));
    }
    anyhow::ensure!(
        identity == Identity::Gone,
        "could not confirm that orchestrator PID {pid} stopped"
    );
    Ok(true)
}

fn wait_for_stop(pid: u32, started: u64, timeout: Duration) -> Identity {
    let until = Instant::now() + timeout;
    loop {
        let identity = procid::identity(pid, Some(started));
        if identity != Identity::Same || Instant::now() >= until {
            return identity;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn confirm_unknown(
    reason: session_liveness::Reason,
    terminal: Option<&mut Terminal<'_>>,
) -> Result<bool> {
    let Some(terminal) = terminal else {
        let reason = match reason {
            session_liveness::Reason::PanesUnreadable => "pane evidence is unavailable",
            _ => "process identity is unavailable",
        };
        bail!("horch cannot tell if this session still runs: {reason}. Use a terminal to choose whether to resume.");
    };
    writeln!(
        terminal.out,
        "horch cannot tell if this session still runs. Resume it anyway? [y/N]"
    )?;
    terminal.out.flush()?;
    loop {
        match (terminal.read_key)()? {
            Key::Yes => return Ok(true),
            Key::No | Key::Quit | Key::Enter => return Ok(false),
            _ => {}
        }
    }
}

fn restart_session(
    ctx: &RuntimeContext,
    session: &SessionSummary,
    flavor: FleetFlavor,
    options: &FleetOptions,
    terminal: Option<&mut Terminal<'_>>,
    panes: &LivePanes,
) -> Result<()> {
    let store = taskledger::open(ctx)?;
    let evidence = session_liveness::Os {
        panes: &|backend| panes.for_backend(ctx, backend),
    };
    let action = choose_restart(&store, session, options, terminal, &evidence)?;
    if action == InterruptedAction::Quit {
        return Ok(());
    }
    let requeued = requeue_session_tasks(&store, session, &evidence, panes)?;
    let (flavor, options) =
        restart_options(ctx, &store, session, flavor, options, action, &requeued)?;
    start_fleet(ctx, &session.project_root, flavor, &options)
}

fn choose_restart(
    store: &Store,
    session: &SessionSummary,
    options: &FleetOptions,
    terminal: Option<&mut Terminal<'_>>,
    evidence: &dyn session_liveness::Evidence,
) -> Result<InterruptedAction> {
    if let Some(terminal) = terminal.filter(|_| options.resume.is_none()) {
        let tasks =
            takeover::interrupted_tasks(store.conn(), &session.active_run_ids, &|worker| {
                worker_alive(worker, evidence)
            })?;
        let labels = tasks.iter().map(interrupted_label).collect::<Vec<_>>();
        return start_view::pick_interrupted_action_with(
            session,
            &labels,
            terminal.read_key,
            terminal.out,
        );
    }
    if !session.can_resume {
        let reason = match &session.conversation {
            ConversationState::Missing(_) => "the transcript is missing",
            ConversationState::Unreadable(_) => "the transcript is unreadable",
            ConversationState::NoId => "no session ID was recorded",
            ConversationState::UnsupportedHarness(_) => "its harness does not support resume",
            ConversationState::Available { .. } => "the conversation is unavailable",
        };
        bail!("cannot resume this conversation: {reason}. Run 'horch fleet --resume' in its project to take over.");
    }
    Ok(InterruptedAction::Resume)
}

fn worker_alive(worker: &workers::Worker, evidence: &dyn session_liveness::Evidence) -> bool {
    if worker.status().is_ok_and(|status| !status.is_live()) {
        return false;
    }
    match session_liveness::of(worker, evidence) {
        SessionState::Interrupted {
            reason: session_liveness::Reason::BeforeBoot,
        } => false,
        SessionState::Interrupted {
            reason: session_liveness::Reason::ProcessGone | session_liveness::Reason::PidReused,
        } => live_supervisor(worker).unwrap_or(worker.agent_pid.is_none()),
        _ => true,
    }
}

fn live_supervisor(worker: &workers::Worker) -> Option<bool> {
    let pid = worker
        .supervisor_pid
        .and_then(|pid| u32::try_from(pid).ok())?;
    let started = worker
        .supervisor_started
        .and_then(|started| u64::try_from(started).ok());
    Some(procid::identity(pid, started) != Identity::Gone)
}

fn interrupted_label(task: &takeover::InterruptedTask) -> String {
    format!("{}/T-{}", task.run_slug, task.seq)
}

fn requeue_session_tasks(
    store: &Store,
    session: &SessionSummary,
    evidence: &dyn session_liveness::Evidence,
    panes: &LivePanes,
) -> Result<Vec<takeover::InterruptedTask>> {
    takeover::interrupted_tasks(store.conn(), &session.active_run_ids, &|worker| {
        worker_alive(worker, evidence)
    })?;
    let cached = session_liveness::Os {
        panes: &|backend| panes.cached(backend),
    };
    let requeued = takeover::requeue_interrupted(
        store.conn(),
        &session.active_run_ids,
        &|worker| worker_alive(worker, &cached),
        "orchestrator session restarted",
    )?;
    if !requeued.is_empty() {
        let ids = requeued.iter().map(interrupted_label).collect::<Vec<_>>();
        print_fleet_message(&format!("Requeued interrupted tasks: {}", ids.join(", ")));
    }
    print_tasks_still_active(store, &session.active_run_ids)?;
    Ok(requeued)
}

fn print_tasks_still_active(store: &Store, run_ids: &[String]) -> Result<()> {
    for run_id in run_ids {
        let run = runs::get(store.conn(), run_id)?;
        let active = tasks::of_run(store.conn(), run_id)?
            .into_iter()
            .filter(task_still_active)
            .map(|task| task.short())
            .collect::<Vec<_>>();
        if !active.is_empty() {
            print_fleet_message(&format!(
                "Run {} keeps these tasks active: {}",
                run.slug,
                active.join(", ")
            ));
        }
    }
    Ok(())
}

fn task_still_active(task: &tasks::Task) -> bool {
    task.status == TaskStatus::Running.as_str() || task.status == TaskStatus::Landing.as_str()
}

fn restart_options(
    ctx: &RuntimeContext,
    store: &Store,
    session: &SessionSummary,
    flavor: FleetFlavor,
    original: &FleetOptions,
    action: InterruptedAction,
    requeued: &[takeover::InterruptedTask],
) -> Result<(FleetFlavor, FleetOptions)> {
    let mut options = original.clone();
    options.resume_picker = false;
    options.all = false;
    match action {
        InterruptedAction::Resume => Ok(resume_session_options(session, flavor, options)),
        InterruptedAction::TakeOver => {
            let previous = workers::get(store.conn(), &session.worker_id)?;
            let plan = takeover::build_briefing(
                store.conn(),
                &ctx.paths.state_root,
                &previous,
                &session.active_run_ids,
                requeued,
            )?;
            options.resume = None;
            options.takeover_briefing = Some(takeover::format_briefing(&plan));
            options.takeover_runs = session.active_run_ids.clone();
            options.takeover_previous_worker = Some(previous.worker_id);
            options.allow_unknown_owner = matches!(session.state, SessionState::Unknown { .. });
            Ok((flavor, options))
        }
        InterruptedAction::Quit => unreachable!("quit returns before restarting a session"),
    }
}

fn resume_session_options(
    session: &SessionSummary,
    flavor: FleetFlavor,
    mut options: FleetOptions,
) -> (FleetFlavor, FleetOptions) {
    options.resume.clone_from(&session.session_id);
    if options.explicit_flavor {
        return (flavor, options);
    }
    options.recorded_model.clone_from(&session.model);
    let original = match (session.harness.as_deref(), session.model.as_deref()) {
        (Some("codex"), Some("gpt-6.1-sol")) => FleetFlavor::Sol,
        (Some("codex"), _) => FleetFlavor::Astra,
        (Some("claude"), Some("fable")) => FleetFlavor::Fable,
        _ => FleetFlavor::Opus,
    };
    (original, options)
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
    row.model = Some(options.model(flavor).to_string());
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

fn note_orchestrator_launch(row: &mut Invocation, ledger: &ExecutionStore, record_id: &str) {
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
    let attended = options.respawn.is_none() && std::io::stdin().is_terminal();
    launch::trust_workdir(ctx, start.harness, Path::new(cwd), attended)?;

    if let Some(respawn) = &options.respawn {
        ledger.supersede_orchestrators(|ws| ws != respawn.workspace_id)?;
        let ws = respawn_pane(herdr, respawn)?;
        let launched = start_orchestrator(ctx, herdr, &ws, &ledger, start);
        note_orchestrator_launch(row, &ledger, &record_id);
        if let Err(e) = launched {
            abandon_record(ctx, &ledger, &record_id, &e);
            return Err(e);
        }
        print_fleet_message(&format!(
            "Respawned the orchestrator of run {} in workspace {}, pane {} (respawn {} of {}).",
            respawn.slug,
            ws.workspace_id,
            ws.root_pane_id,
            respawn.number,
            orchestrator::RESPAWNS_PER_RUN
        ));
        return Ok(());
    }

    crate::output::println(&start_view::format_copyable(
        "Creating fleet workspace in:",
        cwd,
    ));
    let label = workspace_label(Path::new(cwd), ctx.paths.cwd.as_deref());
    let ws = herdr.workspace_create(&label, Some(cwd), true)?;
    let launched = start_orchestrator(ctx, herdr, &ws, &ledger, start);
    note_orchestrator_launch(row, &ledger, &record_id);
    if let Err(e) = launched {
        abandon_start(
            ctx,
            herdr,
            &ws.workspace_id,
            Some((&ledger, &record_id)),
            &e,
        );
        return Err(e);
    }
    let ctx: &RuntimeContext = ctx;

    super::delivery_probe::fleet(ctx, &ws.workspace_id, &ws.root_pane_id);

    start_worktree_steward(ctx);

    match super::telemetry::ensure(ctx, herdr, true) {
        Ok(super::telemetry::Address::Served(url)) => {
            crate::output::println(&start_view::format_copyable("telemetry:", &url));
        }
        Ok(address) => print_fleet_message(&address.line()),
        Err(e) => print_fleet_message(&format!("warning: telemetry space not started: {e:#}")),
    }

    if !herdr.pane_exists(&ws.root_pane_id) {
        let e = anyhow::anyhow!(
            "the orchestrator pane {} exited right after its launch, and workspace {} closed \
             with it. To see why, run the launch in a pane by hand: horch pane-launch --role \
             orchestrator --kind {} --model {}",
            ws.root_pane_id,
            ws.workspace_id,
            flavor.pane_kind().as_str(),
            options.model(flavor)
        );
        abandon_record(ctx, &ledger, &record_id, &e);
        return Err(e);
    }

    print_fleet_ready(&ws.workspace_id, &ledger);
    Ok(())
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
    print_fleet_message(&format!("fleet: auto chose {chosen} - {why}."));
    Ok(chosen)
}

fn open_ledger(ctx: &RuntimeContext, herdr: &PaneHost) -> Result<ExecutionStore> {
    let ledger = ExecutionStore::open_in(ctx)?;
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

fn session_records_line(ledger: &ExecutionStore) -> String {
    start_view::format_copyable(
        "Session records (task ledger):",
        &ledger.db().to_string_lossy(),
    )
}

fn print_fleet_ready(workspace_id: &str, ledger: &ExecutionStore) {
    crate::output::println("");
    print_fleet_message(&format!(
        "Done. Fleet workspace {workspace_id} is live with one orchestrator pane."
    ));
    crate::output::println(&session_records_line(ledger));
    crate::output::println(concat!(
        "Orchestrator commands:\n",
        "  horch sessions\n",
        "  horch ledger task\n",
        "  horch spawn [--resume]\n",
        "Workers are spawned on demand. Queue a task, then spawn its worker:\n",
        "  horch ledger task '<task>' --persona <teammate>\n",
        "  horch spawn <teammate>",
    ));
}

fn print_fleet_message(message: &str) {
    crate::output::println(&start_view::format_message(message));
}

struct OrchestratorStart<'a> {
    record: Record,
    harness: HarnessKind,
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
            model: options.model(flavor).to_string(),
            effort: teammate.effort.clone(),
            phase: teammate.phase,
            role: "orchestrator".to_string(),
            kind: KIND_ORCHESTRATOR.to_string(),
            task: ORCHESTRATING_TASK.to_string(),
            project: Some(cwd.to_string()),
            skills: skills.activated,
            ..Record::default()
        },
        harness: teammate.agent,
        kind,
        flavor,
        options,
    })
}

fn start_orchestrator(
    ctx: &mut RuntimeContext,
    herdr: &PaneHost,
    ws: &NewWorkspace,
    ledger: &ExecutionStore,
    start: OrchestratorStart<'_>,
) -> Result<()> {
    ctx.herdr.workspace = Some(horch_core::ids::WorkspaceId::new(ws.workspace_id.as_str())?);
    let OrchestratorStart {
        mut record,
        harness: _,
        kind,
        flavor,
        options,
    } = start;
    record.workspace_id = Some(ws.workspace_id.clone());
    record.backend = ctx.herdr.backend;
    let (record_id, session_id, model) = (
        record.record_id.clone(),
        record.session_id.clone(),
        record.model.clone(),
    );
    ledger.start(record)?;
    let takeover = pane::write_takeover(ctx, &record_id, options)?;

    match &options.resume {
        Some(id) => {
            print_fleet_message(&format!(
                "Resuming orchestrator session {id} ({}). No briefing is sent.",
                flavor.label()
            ));
            crate::output::println("To re-brief, type /orchestrator ($orchestrator in Codex).");
        }
        None => print_fleet_message(&format!("Launching orchestrator ({})...", flavor.label())),
    }
    typed_line::run_in_new_pane(
        herdr,
        &ws.root_pane_id,
        Mailbox::in_context(ctx, &ws.workspace_id).dir(),
        &pane_command_for(
            ctx,
            "orchestrator",
            kind,
            Some(&model),
            Some(PaneRecord {
                record_id: &record_id,
                session_id: session_id.as_deref(),
                resume: options.resume.is_some(),
                respawn: options.respawn.as_ref().map(Respawn::env_value),
            }),
            Some(options),
        )?,
    )
    .inspect_err(|_| {
        if let Some(path) = takeover {
            let _ = std::fs::remove_file(path);
        }
    })
}

fn abandon_start(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    workspace_id: &str,
    record: Option<(&ExecutionStore, &str)>,
    error: &anyhow::Error,
) {
    if let Some((ledger, key)) = record {
        abandon_record(ctx, ledger, key, error);
    }
    if let Err(e) = herdr.workspace_close(workspace_id) {
        eprintln!("warning: closing workspace {workspace_id} failed: {e:#}");
    }
}

fn abandon_record(ctx: &RuntimeContext, ledger: &ExecutionStore, key: &str, error: &anyhow::Error) {
    fail_orchestrator_worker(ctx, key);
    if ledger.get(key).is_err() {
        return;
    }
    let state = ExecutionStatus::LaunchFailed {
        stage: LaunchStage::Run,
        reason: format!("{error:#}"),
    };
    if let Err(e) = ledger.end_live(key, state) {
        eprintln!("warning: ending the orchestrator record {key} failed: {e:#}");
    }
}

fn fail_orchestrator_worker(ctx: &RuntimeContext, record_id: &str) {
    if let Err(e) = end_failed_orchestrator(ctx, record_id) {
        eprintln!("warning: ending the orchestrator worker for {record_id} failed: {e:#}");
    }
}

fn end_failed_orchestrator(ctx: &RuntimeContext, record_id: &str) -> Result<()> {
    let Some(store) = horch_core::taskledger::open_existing(ctx)? else {
        return Ok(());
    };
    let row = workers::find_by_record(store.conn(), record_id)?;
    if let Some(row) = row.filter(|row| row.kind == WorkerKind::Orchestrator.as_str()) {
        workers::end(
            store.conn(),
            &row.worker_id,
            WorkerStatus::LaunchFailed,
            WorkerStatus::LaunchFailed.as_str(),
            None,
        )?;
    }
    Ok(())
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

fn missing_integrations(herdr: &PaneHost) -> Option<WarningItem> {
    let status = herdr.integration_status()?;
    let missing = status
        .lines()
        .filter(|l| l.starts_with("claude:") || l.starts_with("codex:"))
        .any(|l| l.contains("not installed"));
    missing.then(|| WarningItem {
        message: "Herdr integrations improve live status and Codex session ID capture.".into(),
        fix: Some("herdr integration install claude codex".into()),
    })
}

pub fn orchestration(ctx: &RuntimeContext, cwd: Option<&str>, no_update: bool) -> Result<()> {
    super::update::before_fleet(ctx, no_update);
    doctor::check(ctx)?;
    let herdr = PaneHost::of(ctx);
    let dir = requested_dir(ctx, cwd)?;
    let cwd = dir.to_string_lossy();

    println!("Creating workspace rooted at {cwd}...");
    let ws = herdr.workspace_create("Herdr Orchestration", Some(&cwd), true)?;

    if let Err(e) = lay_out_orchestration(ctx, &herdr, &ws) {
        abandon_start(ctx, &herdr, &ws.workspace_id, None, &e);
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
    let mailbox = Mailbox::in_context(ctx, &ws.workspace_id);
    for (pane, role, kind, model) in panes {
        println!("Launching {role}...");
        let command = pane_command(ctx, role, kind, model)?;
        typed_line::run_in_new_pane(herdr, pane, mailbox.dir(), &command)?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::launch::LaunchCommand;
    use crate::cmd::taskledger_claim::{self, Launch};
    use clap::Parser;
    use horch_core::execution::store::STATE_DB;
    use horch_core::roster::ProjectFacts;
    use horch_core::taskledger::Store;

    #[test]
    fn real_run_verification_warning_counts_runs_and_names_the_first_two() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, cwd) = launch_fixture(&dir, OLD_PANE);
        let store = Store::open(&ctx.paths.ledger_db).unwrap();
        seed_verify_runs(&store, Path::new(&cwd));
        let start = collect_start(&ctx, &cwd, &FleetOptions::default(), &ResumeArg::None).unwrap();
        let verify_warnings: Vec<_> = start
            .warnings
            .iter()
            .filter(|warning| warning.message.contains("New runs use"))
            .collect();
        assert_eq!(verify_warnings.len(), 1);
        assert_eq!(
            verify_warnings[0].message,
            "3 active runs keep their verification settings (third, second, and 1 more). New runs use light."
        );
    }

    fn seed_verify_runs(store: &Store, root: &Path) {
        for (slug, profile) in [
            ("first", VerifyProfile::Minimal),
            ("second", VerifyProfile::Minimal),
            ("third", VerifyProfile::Minimal),
            ("matches", VerifyProfile::Light),
        ] {
            runs::create(
                store.conn(),
                root,
                &runs::NewRun {
                    slug: slug.into(),
                    finish_steps: profile.steps(),
                    ..Default::default()
                },
            )
            .unwrap();
        }
    }

    #[test]
    fn real_run_picker_shows_warnings_and_commands_before_the_choices() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let header = StartHeader {
            version: "1.0.0",
            flavor_label: "Claude Code on Opus",
            verify_label: "light",
            auto_merge_label: "off",
            project_display: dir.path().to_str().unwrap(),
        };
        let start = FleetSessions {
            listed: vec![running_session(dir.path())],
            direct: None,
            warnings: vec![WarningItem {
                message: "A launch warning.".into(),
                fix: None,
            }],
            now: clock::now(),
            panes: LivePanes::default(),
        };
        let mut output = Vec::new();
        let mut terminal = Terminal {
            read_key: &mut || Ok(Key::Quit),
            out: &mut output,
        };
        pick_fleet(
            &ctx,
            &header,
            FleetFlavor::Opus,
            &FleetOptions::default(),
            &start,
            &mut terminal,
        )
        .unwrap();
        let text = String::from_utf8(output).unwrap();
        let header = text.find("Project: ").unwrap();
        let commands = text.find(FLEET_COMMANDS).unwrap();
        let warning = text.find("A launch warning.").unwrap();
        let picker = text.find("Select an orchestrator session").unwrap();
        assert!(header < commands && commands < picker, "{text}");
        assert!(header < warning && warning < picker, "{text}");
    }

    #[test]
    fn real_run_plain_start_attempts_launch_when_session_discovery_fails() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, cwd) = damaged_ledger_fixture(&dir);
        let options = FleetOptions::default();
        let start = collect_start(&ctx, &cwd, &options, &ResumeArg::None).unwrap();
        let discovery_warnings: Vec<_> = start
            .warnings
            .iter()
            .filter(|warning| {
                warning
                    .message
                    .starts_with("Cannot list orchestrator sessions:")
            })
            .collect();
        assert_eq!(discovery_warnings.len(), 1);
        assert!(discovery_warnings[0].message.contains("not a database"));
        let _ = select_fleet(&ctx, &cwd, FleetFlavor::Opus, &options, None);
        assert_eq!(only_invocation(&ctx).mode, InvocationMode::Fresh);
    }

    #[test]
    fn real_run_an_explicit_picker_requires_a_readable_ledger() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, cwd) = damaged_ledger_fixture(&dir);
        let options = FleetOptions::default().with_resume(Some(String::new()));
        assert_unreadable_ledger(&ctx, &cwd, &options);
    }

    #[test]
    fn real_run_the_machine_wide_list_requires_a_readable_ledger() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, cwd) = damaged_ledger_fixture(&dir);
        let options = FleetOptions {
            all: true,
            ..Default::default()
        };
        assert_unreadable_ledger(&ctx, &cwd, &options);
    }

    fn damaged_ledger_fixture(dir: &tempfile::TempDir) -> (RuntimeContext, String) {
        let (ctx, cwd) = launch_fixture(dir, OLD_PANE);
        std::fs::write(&ctx.paths.ledger_db, "not a SQLite database").unwrap();
        (ctx, cwd)
    }

    fn assert_unreadable_ledger(ctx: &RuntimeContext, cwd: &str, options: &FleetOptions) {
        let error = select_fleet(ctx, cwd, FleetFlavor::Opus, options, None).unwrap_err();
        let reason = format!("{error:#}");
        assert!(reason.contains("not a database"), "{reason}");
        assert!(!ctx.paths.state_root.join("telemetry").exists());
    }

    #[cfg(unix)]
    #[test]
    fn real_run_windowless_agent_can_finish_saving_after_term() {
        let mut child = agent_that_saves_after_term();
        let pid = child.id();
        let started = procid::start_time(pid).unwrap();
        let reap = std::thread::spawn(move || child.wait().unwrap());
        let mut output = Vec::new();
        let mut terminal = Terminal {
            read_key: &mut || Ok(Key::Yes),
            out: &mut output,
        };

        let begin = Instant::now();
        let stopped = stop_windowless(pid, started, Some(&mut terminal));
        let elapsed = begin.elapsed();
        let exit = reap.join().unwrap();

        assert!(stopped.unwrap());
        assert!(exit.success(), "TERM handler did not finish: {exit}");
        assert!(elapsed < Duration::from_secs(5), "stop took {elapsed:?}");
    }

    #[cfg(unix)]
    fn agent_that_saves_after_term() -> std::process::Child {
        use std::io::BufRead;
        use std::process::{Command, Stdio};

        let mut child = Command::new("/bin/sh")
            .args(["-c", "trap '/bin/sleep 1; exit 0' TERM; printf 'ready\\n'; checks=0; \
                while [ \"$checks\" -lt 120 ]; do /bin/sleep 0.05; checks=$((checks + 1)); done; exit 1"])
            .stdout(Stdio::piped())
            .spawn().unwrap();
        let mut line = String::new();
        io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert_eq!(line, "ready\n");
        child
    }

    #[test]
    fn cli_parses_resume_without_value_with_value_and_all() {
        assert_eq!(
            parse_fleet(&["--resume"]),
            (FleetFlavor::Opus, ResumeArg::Picker, false)
        );
        assert_eq!(
            parse_fleet(&["--resume", "abc-123"]),
            (
                FleetFlavor::Opus,
                ResumeArg::Session("abc-123".into()),
                false
            )
        );
        assert_eq!(
            parse_fleet(&["--all"]),
            (FleetFlavor::Opus, ResumeArg::None, true)
        );
        assert_eq!(
            parse_fleet(&["sol", "--resume"]),
            (FleetFlavor::Sol, ResumeArg::Picker, false)
        );
    }

    fn parse_fleet(args: &[&str]) -> (FleetFlavor, ResumeArg, bool) {
        let argv = ["horch", "fleet"].into_iter().chain(args.iter().copied());
        let crate::Command::Launch(LaunchCommand::Fleet {
            flavor,
            resume,
            all,
            ..
        }) = crate::Cli::try_parse_from(argv).unwrap().command
        else {
            panic!("expected fleet");
        };
        let options = FleetOptions::default().with_resume(resume);
        (flavor.unwrap_or_default(), options.resume_arg(), all)
    }

    #[test]
    fn resolve_cwd_maps_subdirectory_to_git_root() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        assert!(std::process::Command::new(&ctx.bins.harness.git)
            .args(["init", "--quiet"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success());
        let subdir = dir.path().join("a/b");
        std::fs::create_dir_all(&subdir).unwrap();
        assert_eq!(
            resolve_cwd(&ctx, subdir.to_str()).unwrap(),
            dir.path().canonicalize().unwrap().to_str().unwrap()
        );
    }

    #[cfg(unix)]
    #[test]
    fn resolve_cwd_preserves_a_symlinked_project_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        let subdir = root.join("subdir");
        std::fs::create_dir_all(&subdir).unwrap();
        let ctx = ledger_ctx(&root);
        assert!(std::process::Command::new(&ctx.bins.harness.git)
            .args(["init", "--quiet"])
            .current_dir(&root)
            .status()
            .unwrap()
            .success());
        let alias = dir.path().join("alias");
        std::os::unix::fs::symlink(&root, &alias).unwrap();
        assert_eq!(
            resolve_cwd(&ctx, alias.to_str()).unwrap(),
            alias.to_str().unwrap()
        );
        assert_eq!(
            resolve_cwd(&ctx, alias.join("subdir").to_str()).unwrap(),
            root.canonicalize().unwrap().to_str().unwrap()
        );
    }

    fn running_session(root: &Path) -> SessionSummary {
        SessionSummary {
            worker_id: "worker-1".into(),
            project_root: root.to_string_lossy().into_owned(),
            harness: Some("claude".into()),
            model: Some("opus".into()),
            workspace_id: Some("ws-1".into()),
            pane_id: Some("p-1".into()),
            backend: Backend::Herdr,
            session_id: Some("abc-123".into()),
            state: SessionState::Running {
                workspace_id: "ws-1".into(),
                pane_id: "p-1".into(),
                backend: Backend::Herdr,
            },
            runs: vec![],
            active_run_ids: vec![],
            tasks: sessions::TaskCounts {
                done: 0,
                active: 0,
                open: 0,
            },
            last_activity_at: String::new(),
            conversation: ConversationState::NoId,
            can_resume: false,
        }
    }

    #[cfg(unix)]
    fn dispatch_fixture(dir: &Path) -> (RuntimeContext, PathBuf) {
        let herdr = dir.join("herdr");
        let result = crate::test_support::write_warmed(
            &herdr,
            "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\nprintf '%s\\n' \"$*\" >> \"${0%/*}/calls\"\nprintf '{\"result\":{}}\\n'\n",
            &["warm"],
        );
        assert!(result.status.success());
        let mut ctx = ledger_ctx(dir);
        ctx.bins.harness.herdr = herdr;
        (ctx, dir.join("calls"))
    }

    #[test]
    #[cfg(unix)]
    fn dispatch_missing_project_folder_errors_without_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, calls) = dispatch_fixture(dir.path());
        let missing = dir.path().join("missing");
        let error = dispatch_session(
            &ctx,
            &running_session(&missing),
            FleetFlavor::Opus,
            &FleetOptions::default(),
            None,
            &LivePanes::default(),
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            format!(
                "cannot start session: project folder {} no longer exists",
                missing.display()
            )
        );
        assert!(!calls.exists());
    }

    #[test]
    #[cfg(unix)]
    fn dispatch_running_session_focuses_pane_and_spawns_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, calls) = dispatch_fixture(dir.path());
        dispatch_session(
            &ctx,
            &running_session(dir.path()),
            FleetFlavor::Opus,
            &FleetOptions::default(),
            None,
            &LivePanes::default(),
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(calls).unwrap(), "agent focus p-1\n");
    }

    #[test]
    fn restore_resume_warning_item_returns_message_and_fix() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config.toml");
        let mut ctx = ledger_ctx(dir.path());
        ctx.inherited.herdr_config_path = Some(config.clone());
        std::fs::write(&config, "[session]\nresume_agents_on_restore = true\n").unwrap();
        let (message, fix) = super::super::restore::resume_warning_item(&ctx).unwrap();
        assert!(message.contains("resumes agent panes"));
        assert!(fix.contains("resume_agents_on_restore = false"));
        std::fs::write(&config, "[session]\nresume_agents_on_restore = false\n").unwrap();
        assert!(super::super::restore::resume_warning_item(&ctx).is_none());
    }

    #[test]
    fn ensure_orchestrator_worker_inserts_zero_run_row_with_minted_session() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let root = dir.path().canonicalize().unwrap();
        let worker_id = ensure_test_orchestrator(&ctx, &root, "mint-1");
        let store = Store::open(&ctx.paths.ledger_db).unwrap();
        let row = workers::get(store.conn(), &worker_id).unwrap();
        assert_eq!(row.run_id, None);
        assert_eq!(row.kind, "orchestrator");
        assert_eq!(row.legacy_record_id.as_deref(), Some("rec-1"));
        assert_eq!(row.session_id.as_deref(), Some("mint-1"));
        assert_eq!(row.project_root.as_deref(), root.to_str());
    }

    #[test]
    fn ensure_orchestrator_worker_updates_existing_live_row_without_duplicate() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let store = Store::open(&ctx.paths.ledger_db).unwrap();
        let root = dir.path();
        let worker_id = seed_unassigned_orchestrator(&store, root, ctx.herdr.backend);
        let updated = ensure_test_orchestrator(&ctx, root, "mint-2");
        assert_eq!(updated, worker_id);
        let count: i64 = store
            .conn()
            .query_row(
                "SELECT count(*) FROM workers WHERE kind = 'orchestrator'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        let row = workers::get(store.conn(), &worker_id).unwrap();
        assert_eq!(row.session_id.as_deref(), Some("mint-2"));
    }

    #[test]
    fn at_launch_binds_the_existing_orchestrator_and_records_the_session() {
        use horch_core::taskledger::runs::{self, NewRun};
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let mut store = Store::open(&ctx.paths.ledger_db).unwrap();
        let root = dir.path();
        let worker_id = seed_unassigned_orchestrator(&store, root, ctx.herdr.backend);
        let run = store
            .immediate(|tx| {
                runs::create(
                    tx,
                    root,
                    &NewRun {
                        slug: "r1".into(),
                        workspace_id: Some("ws-1".into()),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let identity = PaneIdentity {
            record_id: Some("rec-2".into()),
            session_id: Some("mint-2".into()),
            ..Default::default()
        };
        taskledger_claim::at_launch(
            &ctx,
            &Launch {
                root,
                workspace: "ws-1",
                pane: "p1",
                respawn: None,
                identity: &identity,
            },
        )
        .unwrap();

        let run = runs::get(store.conn(), &run.run_id).unwrap();
        let row = workers::get(store.conn(), &worker_id).unwrap();
        assert_eq!(
            run.orchestrator_worker_id.as_deref(),
            Some(worker_id.as_str())
        );
        assert_eq!(row.run_id.as_deref(), Some(run.run_id.as_str()));
        assert_eq!(row.legacy_record_id.as_deref(), Some("rec-2"));
        assert_eq!(row.session_id.as_deref(), Some("mint-2"));
    }

    #[test]
    fn a_failed_fleet_launch_ends_the_orchestrator_worker() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let worker_id = ensure_test_orchestrator(&ctx, dir.path(), "mint-1");
        fail_orchestrator_worker(&ctx, "rec-1");
        let store = Store::open(&ctx.paths.ledger_db).unwrap();
        let row = workers::get(store.conn(), &worker_id).unwrap();
        assert_eq!(row.status().unwrap(), WorkerStatus::LaunchFailed);
        assert_eq!(row.end_reason.as_deref(), Some("launch_failed"));
    }

    fn seed_unassigned_orchestrator(
        store: &Store,
        root: &Path,
        backend: horch_core::runtime::Backend,
    ) -> String {
        workers::insert_orchestrator(
            store.conn(),
            &workers::NewOrchestrator {
                project_root: root.display().to_string(),
                persona: "orchestrator".into(),
                harness: None,
                model: None,
                effort: None,
                workspace_id: Some("ws-1".into()),
                pane_id: Some("p1".into()),
                legacy_record_id: None,
                session_id: None,
                transcript_path: None,
                resumed_from_session: None,
                previous_worker_id: None,
                backend,
            },
        )
        .unwrap()
    }

    fn ensure_test_orchestrator(ctx: &RuntimeContext, root: &Path, session_id: &str) -> String {
        let roster = horch_core::roster::Roster::builtin().unwrap();
        let identity = PaneIdentity {
            record_id: Some("rec-1".into()),
            session_id: Some(session_id.into()),
            ..Default::default()
        };
        pane::ensure_orchestrator_worker(
            ctx,
            root,
            "ws-1",
            "p1",
            &identity,
            roster.require("orchestrator").unwrap(),
            Some("opus"),
        )
        .unwrap()
        .expect("fleet launch records the orchestrator")
    }

    pub(super) fn test_ctx() -> RuntimeContext {
        RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some("/opt/horch/bin/horch".into()),
            ..horch_core::runtime::MapEnv::new("/")
        })
        .unwrap()
    }

    fn label(path: &Path) -> String {
        workspace_label(path, std::env::current_dir().ok().as_deref())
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
        let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some("/opt/horch/bin/horch".into()),
            ..horch_core::runtime::MapEnv::new("/").with("XDG_DATA_HOME", "/xdg-data")
        })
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
            let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
                exe: Some("/opt/horch/bin/horch".into()),
                ..horch_core::runtime::MapEnv::new("/").with(variable, root)
            })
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
        let with = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some("/opt/horch/bin/horch".into()),
            ..horch_core::runtime::MapEnv::new("/").with("HORCH_LEDGER_DB", "/scratch/try.sqlite3")
        })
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
        let not_chosen = orchestrator_command(None);
        assert!(!not_chosen.contains("HORCH_VERIFY"), "{not_chosen}");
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
        assert_eq!(auto_merge_label(None), "off");
        assert_eq!(auto_merge_label(Some(MergeMethod::Rebase)), "on (rebase)");
    }

    #[test]
    fn fleet_defaults_to_light_and_names_it_at_startup() {
        assert_eq!(FleetOptions::default().verify(), VerifyProfile::Light);
        let header = StartHeader {
            version: super::super::selfupdate::CURRENT,
            flavor_label: FleetFlavor::Opus.label(),
            verify_label: FleetOptions::default().verify().as_str(),
            auto_merge_label: "off",
            project_display: "/project",
        };
        assert!(start_view::format_header(&header).contains("verify: light"));
    }

    #[test]
    fn verify_briefing_names_the_profile_and_its_steps() {
        let text = verify_briefing(VerifyProfile::Light);
        assert!(text.starts_with("== Verification ==\n"), "{text}");
        assert!(text.contains("profile `light`"), "{text}");
        assert!(
            text.contains(
                "do not pass --steps or --verify unless the operator asks or \
                 `horch workflow plan` prints it."
            ),
            "{text}"
        );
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

    pub(super) fn ledger_ctx(dir: &Path) -> RuntimeContext {
        RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some("/opt/horch/bin/horch".into()),
            ..horch_core::runtime::MapEnv::new("/")
                .with("HORCH_STATE_DIR", dir.join("state").to_str().unwrap())
                .with(
                    "HORCH_LEDGER_DB",
                    dir.join("ledger.sqlite3").to_str().unwrap(),
                )
        })
        .unwrap()
    }

    pub(super) fn respawn(old_pane: Option<&str>) -> Respawn {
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
        let repo = dir.path().join("repo").to_string_lossy().into_owned();
        let trust = serde_json::json!({
            "projects": { repo: { "hasTrustDialogAccepted": true } }
        });
        std::fs::create_dir(dir.path().join("home")).unwrap();
        std::fs::write(dir.path().join("home/.claude.json"), trust.to_string()).unwrap();
        launch_in(&dir, respawn, herdr_cases)
    }

    fn launch_in(
        dir: &tempfile::TempDir,
        respawn: Option<Respawn>,
        herdr_cases: &str,
    ) -> (Result<()>, Invocation) {
        let (mut ctx, cwd) = launch_fixture(dir, herdr_cases);
        let options = FleetOptions {
            respawn,
            ..Default::default()
        };
        let host = crate::test_support::herdr_at(&ctx.bins.harness.herdr);
        let row = fleet_invocation(&cwd, FleetFlavor::Opus, false, &options);
        let result = launch_recorded(&mut ctx, &host, FleetFlavor::Opus, &options, row);
        (result, only_invocation(&ctx))
    }

    fn launch_fixture(dir: &tempfile::TempDir, herdr_cases: &str) -> (RuntimeContext, String) {
        let bin = dir.path().join("herdr");
        let script = format!(
            "#!/bin/sh\ncase \"$*\" in\n{herdr_cases}\n\
             'workspace close '*) echo '{{}}' ;;\nwarm*) ;;\n*) exit 1 ;;\nesac\n"
        );
        assert!(crate::test_support::write_warmed(&bin, &script, &["warm"])
            .status
            .success());
        let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
        let env = horch_core::runtime::MapEnv {
            exe: Some("/opt/horch/bin/horch".into()),
            ..horch_core::runtime::MapEnv::new(dir.path())
                .with("HOME", &path("home"))
                .with("HORCH_STATE_DIR", &path("state"))
                .with("HORCH_DATA_DIR", &path("data"))
                .with("HORCH_LEDGER_DB", &path("ledger.sqlite3"))
                .with("HORCH_PROJECT_DIR", &path("repo"))
                .with("HORCH_HERDR_BIN", &path("herdr"))
                .with("HORCH_CODEX_BIN", &path("no-codex"))
                .with("HORCH_FAULT", "delivery-probe-ms:100")
        };
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let cwd = path("repo");
        std::fs::create_dir(&cwd).unwrap();
        (ctx, cwd)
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
    fn watchdog_respawn_skips_the_start_view_with_a_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, cwd) = launch_fixture(&dir, OLD_PANE);
        let options = FleetOptions {
            all: true,
            respawn: Some(respawn(Some("p1"))),
            ..Default::default()
        };
        let mut output = Vec::new();
        let mut terminal = Terminal {
            read_key: &mut || panic!("a watchdog cannot read a key"),
            out: &mut output,
        };
        let error =
            select_fleet(&ctx, &cwd, FleetFlavor::Opus, &options, Some(&mut terminal)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("claude would wait at its trust question"),
            "{error:#}"
        );
        assert!(output.is_empty());
        assert_eq!(only_invocation(&ctx).mode, InvocationMode::Replace);
    }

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
    fn a_respawn_that_cannot_record_the_trust_starts_no_agent() {
        let dir = tempfile::tempdir().unwrap();
        let cases = format!("{OLD_PANE}\n'pane run '*) ;;");
        let (result, row) = launch_in(&dir, Some(respawn(Some("p1"))), &cases);
        let why = format!("{:#}", result.unwrap_err());
        assert!(
            why.contains("claude would wait at its trust question"),
            "{why}"
        );
        assert_eq!(row.outcome, InvocationOutcome::LaunchFailed);
        assert_eq!(row.record_id, None);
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
    fn trf_45_fleet_names_the_task_ledger_for_session_records() {
        let tmp = tempfile::tempdir().unwrap();
        let ledger = ExecutionStore::in_db(tmp.path(), &tmp.path().join(STATE_DB), "/p");
        let line = session_records_line(&ledger);
        let db = ledger.db().display().to_string();
        assert_eq!(
            line.replace('\n', " "),
            format!("Session records (task ledger): {db}")
        );
        assert!(!line.contains(".json"), "{line}");
    }
}
