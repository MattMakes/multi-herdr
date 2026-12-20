use horch_core::taskledger::tasks::ONE_OFF_TICKET;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use horch_core::execution::ExecutionPlan;
use horch_core::memory;
use horch_core::memory::lifecycle::{self, ReviewBatch};
use horch_core::memory::recall::{ClaimRecallResult, RecallQuery};
use horch_core::memory::store::MemoryStore;
use horch_core::messaging::delivery;
use horch_core::runtime::RuntimeContext;
use horch_core::skills::{SkillCatalog, SkillResolution};
use horch_core::taskledger::finish::{self, land};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::import;
use horch_core::taskledger::map;
use horch_core::taskledger::model::{
    Actor, EventKind, ProgressSource, SkillStepReport, SkillStepStatus, StepName, TaskKind,
    WorkKind, WorkerKind, WorkerStatus, WorktreeMode, WorktreeStatus,
};
use horch_core::taskledger::model::{FindingStatus, StopRequester, VerifyProfile, VERIFY_ENV};
use horch_core::taskledger::orchestrator::By;
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::sql_words::word;
use horch_core::taskledger::status;
use horch_core::taskledger::stop;
use horch_core::taskledger::tasks::{self, ClaimOutcome, Claimed, NewTask};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::{self, Store};
use serde_json::Value;

use super::sessionscmd::LegacyCommand;
use super::taskledger_broker::{CommitArgs, ResolvedArgs};
use super::taskledger_claim::{self, run_to_change};
use crate::output;
use horch::project::project_facts;
use horch_core::skill_graph::render::render_trigger_list;
use horch_core::skill_graph::search::load_first::resolve_load_first_skills;
use horch_core::skill_graph::search::{SearchRequest, Searcher};
use horch_core::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};

pub const EXIT_NOT_COMPLETE: u8 = 1;

#[derive(Subcommand)]
pub enum LedgerCommand {
    /// The board of a run. Exits 0 only when every task is done or cancelled
    /// and every worktree is cleaned or unlanded; 1 while work remains.
    Status {
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// 1 task (`T-<n>`) or worker (id or role) with its history.
    Show {
        key: String,
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// Runs: `run new <slug>` creates a run and its run branch; `run close`
    /// ends it.
    Run {
        #[command(subcommand)]
        command: RunCommand,
    },
    /// Queue 1 task from a ticket file.
    Add(AddArgs),
    /// Queue 1 one-off task in this workspace's solo run
    /// (`solo-<title>`, from the title of its first task). Creates that run
    /// with the minimal profile when it is absent. Prints the spawn line to
    /// run next.
    Task(TaskArgs),
    /// Queue every ticket of a ticket map (MAP.md) in 1 transaction.
    /// `--dry-run` checks the map and every ticket against the ticket
    /// format (C1) and writes nothing.
    AddMap {
        map: PathBuf,
        #[command(flatten)]
        run: RunArg,
        /// Check the map and its tickets; queue nothing. Exit 1 on a problem.
        #[arg(long)]
        dry_run: bool,
        /// Queue a ticket again that is already a task in the run.
        #[arg(long)]
        again: bool,
    },
    /// Per persona: how many workers to spawn now.
    PlanWorkers {
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// Let a queued task's fallback persona claim it.
    Fallback {
        task: String,
        reason: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// Drop a task. Its worker lets go of it at once and is stopped by its
    /// recorded PIDs and pane, as `horch ledger stop` does.
    Cancel {
        task: String,
        reason: String,
        /// Kept so that old command lines still run: a cancel always stops.
        #[arg(long, hide = true)]
        stop: bool,
        #[command(flatten)]
        run: RunArg,
    },
    /// Drop 1 dependency: TASK no longer waits for --from (orchestrator).
    Unblock {
        task: String,
        #[arg(long = "from", value_name = "BLOCKER")]
        from: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// (orchestrator) Hold a queued or running task until horch ledger
    /// requeue releases it. It leaves startable, plan-workers and the
    /// heartbeat. A running task's worker is stopped by its recorded PIDs.
    Hold {
        task: String,
        reason: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// Queue a held or cancelled task again (orchestrator). It keeps its
    /// attempt history and gets the run's attempt limit anew: attempt_floor
    /// is set to its attempt count. It also releases an operator hold.
    Requeue {
        task: String,
        reason: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// Replace the check command of a task, or set it to none
    /// (orchestrator). The check and recheck steps run again.
    SetCheck {
        task: String,
        /// The new check command, or the word none.
        command: String,
        #[arg(long)]
        reason: String,
        /// The check timeout in seconds.
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
        #[command(flatten)]
        run: RunArg,
    },
    /// Read the edited ticket file of a queued or held task again
    /// (orchestrator).
    Refresh {
        task: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// (orchestrator) Rule that 1 code-sweep finding of a task's current
    /// round does not block. Never the author.
    Waive {
        task: String,
        /// The finding id in the code-sweep report, e.g. F1.
        finding: String,
        reason: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// (worker) Take the next task meant for this worker's persona.
    Claim {
        #[arg(long)]
        json: bool,
    },
    /// (worker) Your worktree, on a branch from the run branch.
    Worktree {
        #[command(subcommand)]
        command: WorktreeCommand,
    },
    #[command(
        about = "(worker) Commit paths of your worktree. No hook runs. In a sandboxed pane the parent process makes the commit."
    )]
    Commit(CommitArgs),
    #[command(
        about = "(sandboxed worker) Continue the rebase that stopped with conflicts in horch ledger finish."
    )]
    RebaseContinue(ResolvedArgs),
    #[command(
        about = "(sandboxed worker) Undo the rebase that stopped with conflicts in horch ledger finish."
    )]
    RebaseAbort,
    /// (worker) Run the run's finish steps in order (under `--verify full`:
    /// check, comment-sweep, code-sweep, complexity-sweep, recheck, land, pr,
    /// cleanup).
    /// Stops at the first that does not pass; fix it and run finish again.
    Finish {
        #[arg(long)]
        json: bool,
        /// Start a new code-sweep round for the same tree.
        #[arg(long)]
        rereview: bool,
        /// Run the steps in this process and wait for them, also in a
        /// pane where finish would run detached.
        #[arg(long)]
        wait: bool,
        /// The detached run that a plain finish starts (#160).
        #[arg(long, hide = true)]
        run_steps: bool,
    },
    /// (worker) Give the text of your task's section in the run's pull
    /// request, before the pr step. FILE holds 3 parts: `## What changes`
    /// (the final state), `## Why` and `## Gotchas` (or none).
    PrNote {
        #[arg(required_unless_present = "no_section")]
        file: Option<PathBuf>,
        /// The task only repairs an earlier task of the run: it gets no
        /// section, and the ledger records the reason.
        #[arg(long, value_name = "REASON", conflicts_with = "file")]
        no_section: Option<String>,
    },
    /// (worker) Print every complexity-sweep finding of your change, before
    /// finish. Exit 0: none. Exit 1: findings. Exit 2: no analysable file.
    /// Without a claimed task, it judges this git worktree against main.
    Complexity {
        #[arg(long)]
        json: bool,
    },
    /// The finish steps of a task (default: this worker's) with evidence.
    Steps {
        task: Option<String>,
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// (worker) Finish the task. Refuses until every finish step passed.
    Done {
        summary: Vec<String>,
        /// Last resort: the work cannot land. Keeps the branch and worktree.
        #[arg(long, value_name = "REASON")]
        unlanded: Option<String>,
    },
    /// (worker) Hand the running task off: this worker ends `handed_off`,
    /// the task is queued again first with its worktree, and the next claim
    /// reads the handoff file first. Write the file before you run it.
    Handoff { path: PathBuf },
    /// (worker) Record a milestone; it counts as progress.
    Progress { text: String },
    /// (worker) Record a note; it counts as progress.
    Note { text: String },
    /// (worker) Report 1 step of a skill: done, skipped or blocked. It counts
    /// as progress. A later report of the same step replaces the earlier one.
    Step {
        /// The skill id; a `horch:` prefix is allowed.
        skill: String,
        /// A step or topic id from the skill's logic graph.
        step_id: String,
        #[arg(long, default_value = "done")]
        status: String,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Stop workers by the PIDs and pane each row records. Takes only
    /// worker ids or roles: never a PID, a name or a pattern. The last
    /// argument is the reason, unless --reason gives it.
    Stop {
        #[arg(required = true, num_args = 1.., value_name = "WORKER")]
        targets: Vec<String>,
        #[arg(long)]
        reason: Option<String>,
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// Reap a dead worker: stop it by its recorded PIDs, end its attempt
    /// incomplete, and queue its task again, first in line.
    Reap {
        worker: String,
        reason: String,
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// The watchdog: check every working worker every check interval, reap
    /// the dead, wake the orchestrator on a verdict change. `--once` runs 1
    /// pass (every worker, due or not, with `--force`).
    Watch {
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        once: bool,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Import every old JSON session ledger and worktree registry (raw first,
    /// typed after), and record what never landed.
    Import {
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Past work that did not finish as intended: worktrees that never
    /// landed, work marked done that did not land, workers that ended
    /// without done. Newest first.
    Unfinished {
        /// Only this project (default: the current one; `all` for every one).
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Delete the worktree triage trash refs (`refs/horch/trash/...`) of
    /// this project that are older than 30 days (#308).
    Gc,
    /// Queue a task for an unfinished finding; its claim gets the old
    /// branch, worktree and transcript.
    Reopen {
        finding: i64,
        #[arg(long = "file")]
        file: PathBuf,
        #[arg(long)]
        primary: String,
        #[arg(long)]
        fallback: Option<String>,
        #[arg(long)]
        check: Option<String>,
        #[command(flatten)]
        run: RunArg,
    },
    /// Close a finding with a reason. `--cleanup` removes its 1 recorded
    /// worktree, only when no work can be lost.
    Dismiss {
        finding: i64,
        reason: String,
        #[arg(long)]
        cleanup: bool,
    },
    /// Worker rows (plumbing for tests and debugging).
    #[command(hide = true)]
    Worker {
        #[command(subcommand)]
        command: WorkerCommand,
    },
    /// The old session-ledger plumbing.
    Legacy {
        #[command(subcommand)]
        command: LegacyCommand,
    },
    /// The run's history: every event, oldest first (wakes included).
    Events {
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// Print the task ledger's file path.
    Path,
}

pub fn report_request(command: &LedgerCommand) -> Option<horch_core::messaging::report::Request> {
    match command {
        LedgerCommand::Progress { text } => {
            Some(horch_core::messaging::report::Request::Progress { text: text.clone() })
        }
        _ => None,
    }
}

#[derive(Subcommand)]
pub enum WorktreeCommand {
    /// Create this worker's worktree (or get the task's existing one back).
    New {
        name: String,
        #[arg(long)]
        from: Option<String>,
    },
    /// Create a registered scratch worktree that does not block completion.
    Scratch { name: String },
    /// Abandon a clean registered worktree without losing unique commits.
    Drop {
        name: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        keep_branch: bool,
        /// The run that owns the worktree. Default: this worker's run.
        #[command(flatten)]
        run: RunArg,
    },
}

#[derive(Subcommand)]
pub enum RunCommand {
    /// Create a run and its run branch (from the main branch).
    New(NewRunArgs),
    /// Close the run when its work is done. Refuses while the run is not
    /// settled, without a passing gate on the run-branch tip, or while the
    /// run PR is neither merged nor declined.
    Close {
        #[command(flatten)]
        run: RunArg,
        /// Cancel every open task with this reason, then close the run as
        /// abandoned.
        #[arg(long, value_name = "REASON")]
        abandon: Option<String>,
        /// Close without a merged PR, and record why.
        #[arg(long, value_name = "REASON", conflicts_with = "abandon")]
        pr_declined: Option<String>,
        /// Close a memory-enabled run before its memory review. The
        /// proposals and recalls stay for `horch memory review`.
        #[arg(long)]
        defer_memory_review: bool,
    },
    /// Run the run check on the run-branch tip and record the result.
    /// `run close` needs a passing gate on the current tip.
    Gate {
        #[command(flatten)]
        run: RunArg,
        /// The check command; default the run's check (`run new --check`).
        #[arg(long)]
        check: Option<String>,
    },
    /// Take a run whose orchestrator is gone, for the orchestrator of this
    /// pane. Refuses while that orchestrator runs. Sends 1 digest of the
    /// notices that nobody read.
    Claim {
        /// The run: an id or a slug.
        run: String,
        /// The operator knows that the old orchestrator is gone, and horch
        /// cannot tell. Use it only after the operator says so. It never
        /// takes a run from an orchestrator that runs.
        #[arg(long)]
        operator_says_gone: bool,
    },
    /// Every notice that the run wrote for its orchestrator, oldest first.
    Notices {
        /// The run: an id or a slug. Default: the 1 active run of this project.
        run: Option<String>,
        /// Only the notices from this time on (RFC 3339, UTC).
        #[arg(long, value_name = "TIME")]
        since: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Every run of this project.
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args)]
pub struct NewRunArgs {
    slug: String,
    /// The title of the run's pull request: a fragment that names the
    /// change. Default: the title of the first task that lands.
    #[arg(long)]
    title: Option<String>,
    /// The branch tasks land on; default `fleet/<slug>`.
    #[arg(long)]
    branch: Option<String>,
    /// The main branch the run branch starts from and the PR targets;
    /// default the branch checked out in the project.
    #[arg(long)]
    base: Option<String>,
    /// The remote the run branch is pushed to; default `origin` when it
    /// exists.
    #[arg(long)]
    remote: Option<String>,
    /// Keep the run local: no push and no PR, even when `origin` exists.
    /// The `pr` finish step is dropped from the profile.
    #[arg(long, conflicts_with = "remote")]
    no_push: bool,
    /// The finish steps, comma-separated. Overrides `--verify`.
    #[arg(long, value_delimiter = ',')]
    steps: Vec<String>,
    /// The verification profile, which picks the finish steps: `full`,
    /// `light` or `minimal`. Default: `HORCH_VERIFY` (set by `horch fleet
    /// --verify`), else `light`.
    #[arg(long, value_name = "PROFILE", conflicts_with = "steps")]
    verify: Option<VerifyProfile>,
    /// Seconds between watchdog checks (default 600).
    #[arg(long, hide = true)]
    check_every: Option<i64>,
    /// Checks in a row without progress before a worker is dead (default 3).
    #[arg(long, hide = true)]
    stall_rounds: Option<i64>,
    /// Seconds between supervisor checkins (default 30).
    #[arg(long, hide = true)]
    heartbeat_every: Option<i64>,
    /// Seconds after which a checkin is missed (default 120).
    #[arg(long, hide = true)]
    heartbeat_stale: Option<i64>,
    /// Slack, in seconds, when a screen timer is compared with the clock.
    #[arg(long, hide = true)]
    timer_tolerance: Option<i64>,
    /// Attempts at 1 task before horch holds it and asks the operator
    /// (default 3).
    #[arg(long)]
    max_attempts: Option<i64>,
    /// The run's default check command: the check of each task that names
    /// none. A task with no check, and no `**Check:** none` in its ticket,
    /// does not land.
    #[arg(long, value_name = "CMD")]
    check: Option<String>,
    /// Turn fleet memory on for this run. Default: the workspace session
    /// choice (`horch memory session`), else `HORCH_MEMORY`, else off.
    #[arg(long, conflicts_with = "no_memory")]
    memory: bool,
    /// Turn fleet memory off for this run.
    #[arg(long)]
    no_memory: bool,
}

#[derive(Subcommand)]
pub enum WorkerCommand {
    /// Insert a worker row and print its id.
    New {
        #[arg(long)]
        persona: String,
        #[arg(long)]
        role: Option<String>,
        #[arg(long)]
        replaces: Option<String>,
        /// The herdr pane the worker runs in.
        #[arg(long)]
        pane: Option<String>,
        #[command(flatten)]
        run: RunArg,
    },
    /// Record a PID for a worker row (supervisor or agent).
    Pid {
        worker: String,
        #[arg(long)]
        supervisor: Option<u32>,
        #[arg(long)]
        agent: Option<u32>,
    },
}

#[derive(Args, Clone, Default)]
pub struct RunArg {
    /// The run: an id or a slug. Default: the 1 active run of this project.
    #[arg(long = "run", value_name = "RUN")]
    pub run: Option<String>,
}

#[derive(Args)]
pub struct AddArgs {
    /// The ticket file the worker reads.
    #[arg(long = "file")]
    file: PathBuf,
    /// The persona that claims it.
    #[arg(long)]
    primary: String,
    #[arg(long)]
    fallback: Option<String>,
    /// Default: the ticket's first heading.
    #[arg(long)]
    title: Option<String>,
    /// Run alone: no other task of the run runs beside it.
    #[arg(long, conflicts_with = "parallel")]
    exclusive: bool,
    /// May run beside other tasks (the default).
    #[arg(long)]
    parallel: bool,
    /// Tasks this one waits for: `T-<n>` or ids.
    #[arg(long = "blocked-by", value_delimiter = ',')]
    blocked_by: Vec<String>,
    /// Files this task owns.
    #[arg(long = "own", value_delimiter = ',')]
    own: Vec<String>,
    /// Files this task must not touch.
    #[arg(long = "no-touch", value_delimiter = ',')]
    no_touch: Vec<String>,
    /// The check the finish steps run.
    #[arg(long)]
    check: Option<String>,
    /// Seconds the check may run before it is killed (default 1200).
    #[arg(long = "check-timeout")]
    check_timeout: Option<u64>,
    /// A skill the worker loads before its first edit, at most 3. Repeat
    /// the flag. Default: the ticket's `**Skills:**`.
    #[arg(long = "skill", value_name = "ID")]
    skills: Vec<String>,
    #[arg(long)]
    phase: Option<String>,
    #[arg(long)]
    issue: Option<String>,
    #[arg(long)]
    spec: Option<String>,
    #[arg(long, default_value_t = 100)]
    priority: i64,
    /// Work in the shared checkout, not a worktree.
    #[arg(long)]
    shared: bool,
    #[command(flatten)]
    run: RunArg,
}

/// `horch ledger task`: 1 one-off task (TRF-42).
#[derive(Args)]
pub struct TaskArgs {
    /// The task's title. With no `--file`, the title is the whole ticket.
    title: String,
    /// The persona that claims it.
    #[arg(long)]
    persona: String,
    /// The ticket file the worker reads.
    #[arg(long = "file")]
    file: Option<PathBuf>,
    /// The check the finish steps run. `none` lands the task without a
    /// check. Default: the ticket's `**Check:**`.
    #[arg(long)]
    check: Option<String>,
    /// A skill the worker loads before its first edit, at most 3. Repeat
    /// the flag. Default: the ticket's `**Skills:**`.
    #[arg(long = "skill", value_name = "ID")]
    skills: Vec<String>,
}

pub fn project_root(ctx: &RuntimeContext) -> Result<PathBuf> {
    let dir = ctx.paths.project()?;
    let git = Git::new(&ctx.bins.harness.git);
    Ok(git
        .main_root(&dir)
        .unwrap_or_else(|| dir.canonicalize().unwrap_or(dir)))
}

pub fn resolve_run(ctx: &RuntimeContext, store: &Store, arg: &RunArg) -> Result<Run> {
    let explicit = named_run(arg);
    if explicit.is_none() {
        if let Some(run) = worker_run(ctx, store)? {
            return Ok(run);
        }
    }
    let workspace = ctx.herdr.workspace.as_ref().map(|w| w.as_str().to_string());
    let (run, note) = runs::resolve(
        store.conn(),
        &project_root(ctx)?,
        explicit.as_deref(),
        workspace.as_deref(),
    )?;
    if let Some(note) = note {
        eprintln!("horch: {note}");
    }
    Ok(run)
}

fn named_run(arg: &RunArg) -> Option<String> {
    arg.run
        .clone()
        .or_else(|| std::env::var("HORCH_RUN_ID").ok().filter(|v| !v.is_empty()))
}

fn worker_run(ctx: &RuntimeContext, store: &Store) -> Result<Option<Run>> {
    let Some(wid) = worker_id_opt(ctx) else {
        return Ok(None);
    };
    let Some(w) = workers::find(store.conn(), &wid)? else {
        return Ok(None);
    };
    w.run_id.map(|r| runs::get(store.conn(), &r)).transpose()
}

fn orchestrator_only(ctx: &RuntimeContext, store: &Store, what: &str) -> Result<()> {
    if let Some(wid) = worker_id_opt(ctx) {
        if let Some(w) = workers::find(store.conn(), &wid)? {
            if w.kind == WorkerKind::Worker.as_str() {
                bail!("horch ledger {what} is for the orchestrator, not a worker");
            }
        }
    }
    Ok(())
}

pub(crate) fn worker_id_opt(ctx: &RuntimeContext) -> Option<String> {
    ctx.worker.as_ref().and_then(|w| w.worker_id.clone())
}

pub fn worker_id(ctx: &RuntimeContext) -> Result<String> {
    worker_id_opt(ctx)
        .context("HORCH_WORKER_ID is not set: run this from a worker pane that horch spawn opened")
}

pub(super) fn json(v: &impl serde::Serialize) -> Result<()> {
    output::println(&serde_json::to_string_pretty(v)?);
    Ok(())
}

enum Group {
    Board,
    Control,
    Worker,
    Admin,
}

fn group_of(command: &LedgerCommand) -> Group {
    use LedgerCommand as C;
    if matches!(
        command,
        C::Status { .. }
            | C::Show { .. }
            | C::Run { .. }
            | C::Add(_)
            | C::Task(_)
            | C::AddMap { .. }
            | C::PlanWorkers { .. }
            | C::Events { .. }
    ) {
        Group::Board
    } else if matches!(
        command,
        C::Fallback { .. }
            | C::Cancel { .. }
            | C::Unblock { .. }
            | C::Requeue { .. }
            | C::SetCheck { .. }
            | C::Refresh { .. }
            | C::Hold { .. }
            | C::Waive { .. }
            | C::Stop { .. }
            | C::Reap { .. }
    ) {
        Group::Control
    } else if matches!(
        command,
        C::Claim { .. }
            | C::Worktree { .. }
            | C::Finish { .. }
            | C::PrNote { .. }
            | C::Complexity { .. }
            | C::Steps { .. }
            | C::Done { .. }
            | C::Handoff { .. }
            | C::Progress { .. }
            | C::Note { .. }
            | C::Step { .. }
    ) {
        Group::Worker
    } else {
        Group::Admin
    }
}

pub fn run(ctx: &RuntimeContext, command: LedgerCommand) -> Result<ExitCode> {
    if let LedgerCommand::Legacy { command } = command {
        return super::sessionscmd::run(ctx, command);
    }
    if let LedgerCommand::Gc = command {
        return super::worktree::gc(ctx).map(|()| ExitCode::SUCCESS);
    }
    if let LedgerCommand::Path = command {
        output::println(&ctx.paths.ledger_db.display().to_string());
        return Ok(ExitCode::SUCCESS);
    }
    if let LedgerCommand::AddMap {
        map: path,
        dry_run: true,
        ..
    } = &command
    {
        return add_map_dry_run(ctx, path);
    }
    if let Some(done) = super::taskledger_broker::run(ctx, &command)? {
        return Ok(done);
    }
    let store = taskledger::open(ctx)?;
    match group_of(&command) {
        Group::Board => board_cmd(ctx, store, command),
        Group::Control => control_cmd(ctx, store, command),
        Group::Worker => worker_side_cmd(ctx, store, command),
        Group::Admin => admin_cmd(ctx, store, command),
    }
}

fn board_cmd(ctx: &RuntimeContext, mut store: Store, command: LedgerCommand) -> Result<ExitCode> {
    if let LedgerCommand::Status { run, json: as_json } = command {
        return status_cmd(ctx, &store, &run, as_json);
    }
    if let LedgerCommand::Show {
        key,
        run,
        json: as_json,
    } = command
    {
        return show(ctx, &store, &key, &run, as_json);
    }
    if let LedgerCommand::Run { command } = command {
        return run_cmd(ctx, &mut store, command);
    }
    if let LedgerCommand::Add(args) = command {
        return add(ctx, &mut store, args);
    }
    if let LedgerCommand::Task(args) = command {
        return task_cmd(ctx, &mut store, args);
    }
    if let LedgerCommand::AddMap {
        map: path,
        run,
        dry_run,
        again,
    } = command
    {
        debug_assert!(
            !dry_run,
            "run() answers a dry run before it opens the ledger"
        );
        return add_map(ctx, &mut store, &path, &run, again);
    }
    if let LedgerCommand::PlanWorkers { run, json: as_json } = command {
        return plan_workers_cmd(ctx, &store, &run, as_json);
    }
    if let LedgerCommand::Events { run, json: as_json } = command {
        return events_cmd(ctx, &store, &run, as_json);
    }
    unreachable!("not a board command")
}

fn control_cmd(ctx: &RuntimeContext, mut store: Store, command: LedgerCommand) -> Result<ExitCode> {
    if let LedgerCommand::Fallback { task, reason, run } = command {
        return fallback_cmd(ctx, &mut store, &task, &reason, &run);
    }
    if let LedgerCommand::Cancel {
        task, reason, run, ..
    } = command
    {
        return cancel_cmd(ctx, &mut store, &task, &reason, &run);
    }
    if let LedgerCommand::Unblock { task, from, run } = command {
        return unblock_cmd(ctx, &mut store, &task, &from, &run);
    }
    if let LedgerCommand::Requeue { task, reason, run } = command {
        return requeue_cmd(ctx, &mut store, &task, &reason, &run);
    }
    if let LedgerCommand::SetCheck {
        task,
        command,
        reason,
        timeout,
        run,
    } = command
    {
        let change = CheckChange {
            command: &command,
            reason: &reason,
            timeout,
        };
        return set_check_cmd(ctx, &mut store, &task, &change, &run);
    }
    if let LedgerCommand::Refresh { task, run } = command {
        return refresh_cmd(ctx, &mut store, &task, &run);
    }
    if let LedgerCommand::Hold { task, reason, run } = command {
        return hold_cmd(ctx, &mut store, &task, &reason, &run);
    }
    if let LedgerCommand::Waive {
        task,
        finding,
        reason,
        run,
    } = command
    {
        return waive_cmd(ctx, &mut store, &task, &finding, &reason, &run);
    }
    if let LedgerCommand::Stop {
        targets,
        reason,
        run,
        json: as_json,
    } = command
    {
        let (workers, reason) = stop_targets(targets, reason)?;
        return stop_cmd(ctx, &mut store, &workers, &reason, &run, as_json);
    }
    if let LedgerCommand::Reap {
        worker,
        reason,
        run,
        json: as_json,
    } = command
    {
        return reap_cmd(ctx, &mut store, &worker, &reason, &run, as_json);
    }
    unreachable!("not a control command")
}

fn worker_side_cmd(
    ctx: &RuntimeContext,
    mut store: Store,
    command: LedgerCommand,
) -> Result<ExitCode> {
    if let LedgerCommand::Claim { json: as_json } = command {
        return claim(ctx, &mut store, as_json);
    }
    if let LedgerCommand::Worktree { command } = command {
        return worktree_cmd(ctx, &mut store, command);
    }
    if let LedgerCommand::Finish {
        json: as_json,
        rereview,
        wait,
        run_steps,
    } = command
    {
        let how = super::taskledger_finish::How {
            as_json,
            rereview,
            wait,
            run_steps,
        };
        return super::taskledger_finish::finish_cmd(ctx, &mut store, how);
    }
    if let LedgerCommand::PrNote { file, no_section } = command {
        return super::taskledger_finish::pr_note_cmd(
            ctx,
            &store,
            file.as_deref(),
            no_section.as_deref(),
        );
    }
    if let LedgerCommand::Complexity { json: as_json } = command {
        return super::taskledger_complexity::complexity_cmd(ctx, &store, as_json);
    }
    if let LedgerCommand::Steps {
        task,
        run,
        json: as_json,
    } = command
    {
        return steps_cmd(ctx, &store, task, &run, as_json);
    }
    if let LedgerCommand::Done { summary, unlanded } = command {
        drop(store);
        return done_exit(ctx, &summary.join(" "), unlanded.as_deref());
    }
    if let LedgerCommand::Handoff { path } = command {
        return handoff_cmd(ctx, store, &path).map(|()| ExitCode::SUCCESS);
    }
    if let LedgerCommand::Progress { text } = command {
        return progress(ctx, EventKind::Progress, &text);
    }
    if let LedgerCommand::Note { text } = command {
        return progress(ctx, EventKind::Note, &text);
    }
    if let LedgerCommand::Step {
        skill,
        step_id,
        status,
        note,
        json: as_json,
    } = command
    {
        let report = StepReport {
            skill,
            step_id,
            status,
            note,
        };
        return step_cmd(ctx, &mut store, &report, as_json);
    }
    unreachable!("not a worker command")
}

struct StepReport {
    skill: String,
    step_id: String,
    status: String,
    note: Option<String>,
}

#[derive(Debug)]
enum StepRefusal {
    UnknownSkill {
        skill: String,
    },
    UnknownStep {
        skill: String,
        step: String,
        valid: Vec<String>,
    },
}

impl std::fmt::Display for StepRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StepRefusal::UnknownSkill { skill } => write!(
                f,
                "'{skill}' is not in the skill catalog; list skills with horch skills"
            ),
            StepRefusal::UnknownStep { skill, step, valid } => write!(
                f,
                "'{step}' is not a step or topic of skill '{skill}'; valid ids: {}",
                valid.join(", ")
            ),
        }
    }
}

impl std::error::Error for StepRefusal {}

fn graph_ids(
    catalog: &SkillCatalog,
    entry: &horch_core::skills::catalog::CatalogEntry,
) -> Result<Option<Vec<String>>> {
    let skill = entry.id.as_str();
    let Some(found) = horch_core::skill_graph::logic_of(catalog, skill)
        .with_context(|| format!("run horch skills graph check for skill '{skill}'"))?
    else {
        return Ok(None);
    };
    let logic = &found.logic;
    let steps = logic.steps().map(|s| s.id.clone());
    let topics = logic.topics.iter().map(|t| t.id.clone());
    Ok(Some(steps.chain(topics).collect()))
}

fn checked_skill(catalog: &SkillCatalog, skill: &str, step: &str) -> Result<String> {
    let skill = skill.strip_prefix("horch:").unwrap_or(skill);
    let Some(entry) = catalog.lookup(skill) else {
        return Err(StepRefusal::UnknownSkill {
            skill: skill.to_string(),
        }
        .into());
    };
    match graph_ids(catalog, entry)? {
        Some(valid) if !valid.iter().any(|id| id == step) => Err(StepRefusal::UnknownStep {
            skill: skill.to_string(),
            step: step.to_string(),
            valid,
        }
        .into()),
        _ => Ok(skill.to_string()),
    }
}

fn step_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    report: &StepReport,
    as_json: bool,
) -> Result<ExitCode> {
    let wid = worker_id(ctx)?;
    let status = SkillStepStatus::parse(&report.status)?;
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let skill_id = checked_skill(&catalog, &report.skill, &report.step_id)?;
    let step = tasks::NewSkillStep {
        skill_id: &skill_id,
        step_id: &report.step_id,
        status,
        note: report.note.as_deref(),
    };
    let saved = store.immediate(|tx| tasks::record_skill_step(tx, &wid, &step))?;
    if as_json {
        json(&saved)?;
    } else {
        output::println(&format!(
            "Recorded step {} {}: {} (attempt {}).",
            saved.skill_id, saved.step_id, saved.status, saved.attempt
        ));
    }
    Ok(ExitCode::SUCCESS)
}

fn done_exit(ctx: &RuntimeContext, summary: &str, unlanded: Option<&str>) -> Result<ExitCode> {
    super::messaging::done(ctx, summary, unlanded).map(|()| ExitCode::SUCCESS)
}

fn admin_cmd(ctx: &RuntimeContext, mut store: Store, command: LedgerCommand) -> Result<ExitCode> {
    if let LedgerCommand::Import {
        dry_run,
        json: as_json,
    } = command
    {
        return import_cmd(ctx, &mut store, dry_run, as_json);
    }
    if let LedgerCommand::Unfinished {
        project,
        json: as_json,
    } = command
    {
        return unfinished_cmd(ctx, &mut store, project.as_deref(), as_json);
    }
    if let LedgerCommand::Reopen {
        finding,
        file,
        primary,
        fallback,
        check,
        run,
    } = command
    {
        return {
            let ticket = ReopenTicket {
                file,
                primary,
                fallback,
                check,
            };
            reopen_cmd(ctx, &mut store, finding, ticket, &run)
        };
    }
    if let LedgerCommand::Dismiss {
        finding,
        reason,
        cleanup,
    } = command
    {
        return dismiss_cmd(ctx, &store, finding, &reason, cleanup);
    }
    if let LedgerCommand::Worker { command } = command {
        return worker_cmd(ctx, &mut store, command);
    }
    if let LedgerCommand::Watch {
        run,
        once,
        force,
        json: as_json,
    } = command
    {
        return {
            let r = resolve_run(ctx, &store, &run)?;
            super::taskledger_watch::watch(ctx, store, &r, once, force, as_json)
        };
    }
    unreachable!("not a admin command")
}

fn plan_workers_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    run: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let r = resolve_run(ctx, store, run)?;
    let plan = tasks::plan_workers(store.conn(), &r.run_id)?;
    if as_json {
        json(&plan)?;
        return Ok(ExitCode::SUCCESS);
    }
    if plan.is_empty() {
        output::println("No task can start now. Spawn no worker.");
    }
    for p in &plan {
        let mut line = format!(
            "{}: spawn {} ({} can start, {} on the way).",
            p.persona, p.spawn, p.startable, p.on_the_way
        );
        if !p.replaces.is_empty() {
            line.push_str(&format!(
                " Replaces: {}. Spawn those with --replaces <worker>.",
                p.replaces.join(", ")
            ));
        }
        output::println(&line);
    }
    Ok(ExitCode::SUCCESS)
}

fn fallback_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    reason: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let t = store.immediate(|tx| {
        let t = tasks::resolve(tx, &r.run_id, task)?;
        tasks::fallback(tx, &t, reason)
    })?;
    output::println(&format!(
        "{} can now be claimed by {}.",
        t.short(),
        t.claimable_by.as_deref().unwrap_or("?")
    ));
    Ok(ExitCode::SUCCESS)
}

fn cancel_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    reason: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let herdr = HerdrPanes::new(ctx);
    let t = cancel_and_stop(store, &r, task, reason, &Stopper::real(&herdr))?;
    wake_dependents(ctx, store, &r, &t)
}

fn cancel_and_stop(
    store: &mut Store,
    run: &Run,
    task: &str,
    reason: &str,
    s: &Stopper,
) -> Result<tasks::Task> {
    let holder = tasks::resolve(store.conn(), &run.run_id, task)?.current_worker_id;
    let t = cancel_task(store, run, task, reason)?;
    output::println(&format!("{} cancelled.", t.short()));
    let holders: Vec<String> = holder.into_iter().collect();
    stop_holders(store, &holders, &format!("task cancelled: {reason}"), s)?;
    Ok(t)
}

fn cancel_task(store: &mut Store, run: &Run, task: &str, reason: &str) -> Result<tasks::Task> {
    store.immediate(|tx| {
        let t = tasks::resolve(tx, &run.run_id, task)?;
        tasks::cancel(tx, &t, reason)
    })
}

fn wake_dependents(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    t: &tasks::Task,
) -> Result<ExitCode> {
    let waiting = tasks::dependents(store.conn(), &t.task_id)?;
    print_waiting(&t.short(), &waiting);
    super::taskledger_wake::stalled_dependents(ctx, store, run, &t.short(), &waiting);
    Ok(ExitCode::SUCCESS)
}

struct Stopper<'a> {
    panes: &'a dyn stop::Panes,
    procs: &'a dyn stop::Processes,
    opts: stop::StopOptions,
}

impl<'a> Stopper<'a> {
    fn real(panes: &'a HerdrPanes) -> Stopper<'a> {
        Stopper {
            panes,
            procs: &stop::Os,
            opts: stop::StopOptions {
                grace: stop_grace(),
                ..Default::default()
            },
        }
    }
}

fn stop_holders(store: &mut Store, holders: &[String], reason: &str, s: &Stopper) -> Result<()> {
    print_stopped(stop::stop_cancelled(
        store, holders, reason, s.panes, s.procs, &s.opts,
    ))
}

fn print_stopped(stops: stop::Stopped) -> Result<()> {
    for (w, r) in stops {
        match r {
            Ok(report) => print_stop(&report, false)?,
            Err(e) => eprintln!(
                "horch ledger: worker {w} was not stopped: {e:#}. Its process may still run: horch ledger stop {w} \"<reason>\"."
            ),
        }
    }
    Ok(())
}

fn print_waiting(task: &str, waiting: &[tasks::Task]) {
    if waiting.is_empty() {
        return;
    }
    let names: Vec<String> = waiting.iter().map(|d| d.short()).collect();
    output::println(&format!("Waiting for {task}: {}.", names.join(", ")));
}

fn unblock_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    from: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "unblock")?;
    let r = run_to_change(ctx, store, run)?;
    let t = store.immediate(|tx| {
        let t = tasks::resolve(tx, &r.run_id, task)?;
        let b = tasks::resolve(tx, &r.run_id, from)?;
        tasks::unblock(tx, &t, &b)?;
        Ok(t)
    })?;
    output::println(&format!("{} no longer waits for {from}.", t.short()));
    super::taskledger_wake::nudge_startable(ctx, store, &r);
    Ok(ExitCode::SUCCESS)
}

fn requeue_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    reason: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "requeue")?;
    let r = run_to_change(ctx, store, run)?;
    let t = store.immediate(|tx| {
        let t = tasks::resolve(tx, &r.run_id, task)?;
        tasks::requeue_by_operator(tx, &t, reason)
    })?;
    output::println(&format!("{} is queued again.", t.short()));
    super::taskledger_wake::nudge_startable(ctx, store, &r);
    Ok(ExitCode::SUCCESS)
}

struct CheckChange<'a> {
    command: &'a str,
    reason: &'a str,
    timeout: Option<u64>,
}

fn set_check_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    change: &CheckChange<'_>,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "set-check")?;
    let r = run_to_change(ctx, store, run)?;
    let command = Some(change.command.trim()).filter(|c| !c.eq_ignore_ascii_case("none"));
    let evidence_root = tools(ctx).evidence_root;
    let t = store.immediate(|tx| {
        let t = tasks::resolve(tx, &r.run_id, task)?;
        let t = tasks::set_check(tx, &t, command, change.reason)?;
        if let Some(secs) = change.timeout {
            finish::land::set_check_timeout(
                &evidence_root,
                &t.task_id,
                std::time::Duration::from_secs(secs),
            )?;
        }
        Ok(t)
    })?;
    output::println(&format!("{} check is now {}.", t.short(), t.check_label()));
    if let Some(w) = t.current_worker_id.as_deref() {
        let w = workers::get(store.conn(), w)?;
        output::println(&format!(
            "Run next: horch tell {} \"The check of {} is now {}. Run horch ledger finish again.\"",
            w.role.as_deref().unwrap_or(&w.worker_id),
            t.short(),
            t.check_label()
        ));
    }
    Ok(ExitCode::SUCCESS)
}

fn refresh_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "refresh")?;
    let r = run_to_change(ctx, store, run)?;
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let t = store.immediate(|tx| {
        let t = tasks::resolve(tx, &r.run_id, task)?;
        tasks::refresh(tx, &t, &catalog)
    })?;
    let sha = t.ticket_sha.as_deref().unwrap_or_default();
    output::println(&format!(
        "{} reads its ticket again (sha256 {}): {}.",
        t.short(),
        &sha[..sha.len().min(12)],
        t.title
    ));
    Ok(ExitCode::SUCCESS)
}

fn waive_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    finding: &str,
    reason: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let pane = ctx.herdr.pane.as_ref().map(|p| p.as_str().to_string());
    let caller = worker_id_opt(ctx)
        .or_else(|| finish::codesweep::worker_in_pane(store.conn(), &r.run_id, pane.as_deref()));
    if let Some(w) = caller {
        let w = workers::get(store.conn(), &w)?;
        if w.kind != WorkerKind::Orchestrator.as_str() {
            bail!("only the orchestrator waives a code-sweep finding; fix it, or answer an Important finding in the answers file");
        }
    }
    let t = tasks::resolve(store.conn(), &r.run_id, task)?;
    let w = finish::codesweep::waive(store, &tools(ctx).evidence_root, &t, finding, reason)?;
    output::println(&format!(
        "{} round {}: {} waived. The next horch ledger finish of {} reads it.",
        t.short(),
        w.round,
        w.id,
        t.short()
    ));
    Ok(ExitCode::SUCCESS)
}

fn worktree_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    command: WorktreeCommand,
) -> Result<ExitCode> {
    let wid = worker_id(ctx)?;
    let git = Git::new(&ctx.bins.harness.git);
    match command {
        WorktreeCommand::New { name, from } => {
            let from = from.as_deref();
            let wt = taskledger::worktree_ops::create(store, &git, &wid, &name, from, false, None)?;
            print_created(&wt.path, &wt.branch, &wt.base);
        }
        WorktreeCommand::Scratch { name } => {
            let wt = taskledger::worktree_ops::create(store, &git, &wid, &name, None, true, None)?;
            output::println(&format!("path: {}", wt.path));
            output::println(&format!("branch: {}", wt.branch));
            output::println("Scratch worktree: drop it when it is no longer needed; it does not block completion.");
        }
        WorktreeCommand::Drop {
            name,
            reason,
            keep_branch,
            run,
        } => {
            let run_id = drop_run_id(ctx, store, &wid, &run)?;
            drop_worktree_cmd(store, &git, &run_id, &name, &reason, keep_branch)?
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub(super) fn print_created(path: &str, branch: &str, base: &str) {
    output::println(&format!("path: {path}"));
    output::println(&format!("branch: {branch}"));
    output::println(&format!("base: {base}"));
    output::println(&format!(
        "Work and commit in {path}. When the work is complete, run: horch ledger finish"
    ));
}

fn drop_run_id(ctx: &RuntimeContext, store: &Store, wid: &str, run: &RunArg) -> Result<String> {
    if named_run(run).is_some() {
        return Ok(resolve_run(ctx, store, run)?.run_id);
    }
    workers::get(store.conn(), wid)?
        .run_id
        .context("worker has no run")
}

fn drop_worktree_cmd(
    store: &mut Store,
    git: &Git,
    run_id: &str,
    name: &str,
    reason: &str,
    keep_branch: bool,
) -> Result<()> {
    let wt =
        taskledger::worktree_ops::drop_worktree(store, git, run_id, name, reason, keep_branch)?;
    output::println(&format!("abandoned: {} ({reason})", wt.path));
    Ok(())
}

fn steps_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    task: Option<String>,
    run: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let (task_id, worker) = steps_target(ctx, store, task, run)?;
    let steps = finish::steps_of(store.conn(), &task_id, &worker)?;
    if as_json {
        json(&steps)?;
    } else {
        print_steps(&steps);
    }
    Ok(ExitCode::SUCCESS)
}

fn print_steps(steps: &[finish::Step]) {
    for st in steps {
        output::println(&format!(
            "{:<2} {:<17} {:<15} {:<16} {}",
            st.seq,
            st.name,
            st.status,
            st.verdict.as_deref().unwrap_or("-"),
            st.evidence_path.as_deref().unwrap_or("")
        ));
    }
}

fn steps_target(
    ctx: &RuntimeContext,
    store: &Store,
    task: Option<String>,
    run: &RunArg,
) -> Result<(String, String)> {
    if let Some(key) = task {
        return task_attempt(ctx, store, &key, run);
    }
    let wid = worker_id(ctx)?;
    let w = workers::get(store.conn(), &wid)?;
    Ok((w.task_id.context("this worker holds no task")?, wid))
}

fn task_attempt(
    ctx: &RuntimeContext,
    store: &Store,
    key: &str,
    run: &RunArg,
) -> Result<(String, String)> {
    let r = resolve_run(ctx, store, run)?;
    let t = tasks::resolve(store.conn(), &r.run_id, key)?;
    let w = t
        .current_worker_id
        .clone()
        .or_else(|| {
            workers::attempts_at(store.conn(), &t.task_id)
                .ok()
                .and_then(|a| a.last().map(|w| w.worker_id.clone()))
        })
        .context("no attempt at this task yet")?;
    Ok((t.task_id, w))
}

fn events_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    run: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let r = resolve_run(ctx, store, run)?;
    let ev = status::events(store.conn(), "run_id", &r.run_id)?;
    if as_json {
        json(&ev)?;
    } else {
        for e in ev {
            output::println(&format!(
                "{} {:<12} {:<13} {}",
                e.at, e.actor, e.kind, e.text
            ));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn import_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    dry_run: bool,
    as_json: bool,
) -> Result<ExitCode> {
    let git = Git::new(&ctx.bins.harness.git);
    let r = import::import(store, &git, &ctx.paths.state_root, dry_run)?;
    if as_json {
        json(&r)?;
        return Ok(ExitCode::SUCCESS);
    }
    output::println(&format!(
        "{}{} files: {} records copied ({} already there); {} workers, {} tasks, {} worktrees mapped; {} could not be mapped.",
        if r.dry_run { "Dry run, nothing kept. " } else { "" },
        r.files.len(),
        r.raw_added,
        r.raw_skipped,
        r.workers,
        r.tasks,
        r.worktrees,
        r.map_errors
    ));
    for (k, n) in &r.findings {
        output::println(&format!("  {k}: {n}"));
    }
    if !r.findings.is_empty() {
        output::println("Read them with: horch ledger unfinished");
    }
    Ok(ExitCode::SUCCESS)
}

fn unfinished_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    project: Option<&str>,
    as_json: bool,
) -> Result<ExitCode> {
    let root = match project {
        Some("all") => None,
        Some(p) => Some(PathBuf::from(p)),
        None => Some(project_root(ctx)?),
    };
    let list = store.immediate(|tx| import::unfinished(tx, root.as_deref()))?;
    if as_json {
        json(&list)?;
    } else {
        print_unfinished(&list);
    }
    Ok(ExitCode::SUCCESS)
}

fn print_unfinished(list: &[import::Unfinished]) {
    if list.is_empty() {
        output::println("No unfinished work.");
        return;
    }
    for f in list {
        output::println(&format!(
            "F{} {} [{}]: {}",
            f.finding_id,
            f.kind,
            f.run.as_deref().unwrap_or("-"),
            f.detail
        ));
    }
    output::println("Reopen 1: horch ledger reopen <id> --file <ticket> --primary <persona>. Close 1: horch ledger dismiss <id> \"<reason>\"");
}

struct ReopenTicket {
    file: PathBuf,
    primary: String,
    fallback: Option<String>,
    check: Option<String>,
}

fn reopen_plan(
    ctx: &RuntimeContext,
    store: &mut Store,
    finding: i64,
    ticket: ReopenTicket,
    run: &RunArg,
) -> Result<(Run, NewTask, import::Unfinished)> {
    let root = project_root(ctx)?;
    let cwd = ctx.paths.current_dir().unwrap_or_else(|_| root.clone());
    let path = ticket_path(&root, &ticket.file, &cwd)?;
    let r = run_to_change(ctx, store, run)?;
    let f = import::get_finding(store.conn(), finding)?;
    let mut t = NewTask::work(&ticket_title(&root.join(&path)), &path, &ticket.primary);
    t.fallback = ticket.fallback;
    t.land_check = ticket.check;
    t.spec_ref = Some(format!("finding F{finding}"));
    Ok((r, t, f))
}

fn queue_reopened(
    store: &mut Store,
    run: &Run,
    new: &NewTask,
    finding: &import::Unfinished,
) -> Result<tasks::Task> {
    store.immediate(|tx| {
        let task = tasks::add(tx, run, new, Actor::Orchestrator)?;
        import::decide(
            tx,
            finding.finding_id,
            FindingStatus::Requeued,
            "orchestrator",
            &task.task_id,
        )?;
        if let Some(wt) = &finding.worktree_id {
            if reusable(&finish::worktree(tx, wt)?) {
                tx.execute(
                    &format!(
                        "UPDATE worktrees SET task_id = ?2, worker_id = NULL, status = {open} WHERE worktree_id = ?1",
                        open = word(WorktreeStatus::Open)
                    ),
                    [wt, &task.task_id],
                )?;
            }
        }
        Ok(task)
    })
}

fn reopen_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    finding: i64,
    ticket: ReopenTicket,
    run: &RunArg,
) -> Result<ExitCode> {
    let primary = ticket.primary.clone();
    let (r, t, f) = reopen_plan(ctx, store, finding, ticket, run)?;
    let task = queue_reopened(store, &r, &t, &f)?;
    output::println(&format!(
        "{} queued for {} from finding F{finding}.",
        task.short(),
        primary
    ));
    Ok(ExitCode::SUCCESS)
}

fn reusable(w: &finish::WorktreeRow) -> bool {
    Path::new(&w.path).exists() && w.status != "cleaned"
}

fn dismiss_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    finding: i64,
    reason: &str,
    cleanup: bool,
) -> Result<ExitCode> {
    let f = import::get_finding(store.conn(), finding)?;
    if cleanup {
        let Some(wt) = &f.worktree_id else {
            bail!("finding F{finding} has no recorded worktree; --cleanup removes only a recorded path");
        };
        let w = finish::worktree(store.conn(), wt)?;
        let git = Git::new(&ctx.bins.harness.git);
        let o = land::remove(store, &git, &w, &w.base, None)?;
        if !o.status.is_through() {
            bail!("{}", o.note);
        }
        output::println(&o.note);
    }
    import::decide(
        store.conn(),
        finding,
        FindingStatus::Dismissed,
        "orchestrator",
        reason,
    )?;
    output::println(&format!("Finding F{finding} dismissed."));
    Ok(ExitCode::SUCCESS)
}

fn stop_targets(mut targets: Vec<String>, reason: Option<String>) -> Result<(Vec<String>, String)> {
    let reason = match reason {
        Some(r) => r,
        None if targets.len() > 1 => targets.pop().unwrap_or_default(),
        None => bail!(
            "horch ledger stop needs a worker and a reason: horch ledger stop <worker>... \"<reason>\""
        ),
    };
    Ok((targets, reason))
}

fn stop_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    targets: &[String],
    reason: &str,
    run: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let ids = targets
        .iter()
        .map(|t| workers::resolve(store.conn(), &r.run_id, t).map(|w| w.worker_id))
        .collect::<Result<Vec<_>>>()?;
    let herdr = HerdrPanes::new(ctx);
    let opts = stop::StopOptions {
        grace: stop_grace(),
        ..Default::default()
    };
    let mut requeued = Vec::new();
    let mut failed = None;
    for id in &ids {
        let stopped = stop::stop_worker(
            store,
            id,
            StopRequester::Orchestrator,
            reason,
            &herdr,
            &stop::Os,
            &opts,
        );
        match stopped {
            Ok(report) => {
                print_stop(&report, as_json)?;
                requeued.extend(report.requeued);
            }
            Err(e) => {
                eprintln!("horch ledger: worker {id} was not stopped: {e:#}");
                failed.get_or_insert(e);
            }
        }
    }
    if !requeued.is_empty() {
        super::taskledger_wake::nudge_startable(ctx, store, &r);
        eprintln!("horch ledger: {} queued again.", requeued.join(", "));
    }
    failed.map_or(Ok(ExitCode::SUCCESS), Err)
}

fn hold_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    reason: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "hold")?;
    let r = run_to_change(ctx, store, run)?;
    let task_id = tasks::resolve(store.conn(), &r.run_id, task)?.task_id;
    let herdr = HerdrPanes::new(ctx);
    let s = Stopper::real(&herdr);
    let (t, stops) = stop::hold_and_stop(store, &task_id, reason, s.panes, s.procs, &s.opts)?;
    output::println(&format!(
        "{t} is held. Release it with horch ledger requeue {t} \"<reason>\".",
        t = t.short()
    ));
    print_stopped(stops)?;
    Ok(ExitCode::SUCCESS)
}

fn reap_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    worker: &str,
    reason: &str,
    run: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let w = workers::resolve(store.conn(), &r.run_id, worker)?;
    let herdr = HerdrPanes::new(ctx);
    let report = stop::reap(
        store,
        &w.worker_id,
        StopRequester::Orchestrator,
        reason,
        &herdr,
        &stop::Os,
        stop_grace(),
    )?;
    print_stop(&report.stop, as_json)?;
    super::taskledger_wake::after_reap(ctx, store, &r, &report);
    Ok(ExitCode::SUCCESS)
}

fn no_runs_to_show(ctx: &RuntimeContext, store: &Store, arg: &RunArg) -> Result<bool> {
    let explicit = arg.run.is_some() || std::env::var("HORCH_RUN_ID").is_ok_and(|v| !v.is_empty());
    let all = runs::of_project(store.conn(), &project_root(ctx)?)?;
    Ok(all.is_empty() && !explicit && worker_id_opt(ctx).is_none())
}

fn print_no_runs(as_json: bool) -> Result<ExitCode> {
    if as_json {
        json(&serde_json::json!({ "runs": [] }))?;
    } else {
        output::println("No runs.");
    }
    Ok(ExitCode::SUCCESS)
}

fn print_status(report: &status::Report, as_json: bool) -> Result<ExitCode> {
    if as_json {
        json(report)?;
    } else {
        output::print(&status::render(report));
    }
    Ok(exit_of(report.complete))
}

pub(super) fn exit_of(complete: bool) -> ExitCode {
    if complete {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_NOT_COMPLETE)
    }
}

fn status_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    arg: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    if no_runs_to_show(ctx, store, arg)? {
        return print_no_runs(as_json);
    }
    let run = resolve_run(ctx, store, arg)?;
    let mut report = status::report(store.conn(), &run)?;
    report.seat = taskledger_claim::status_line(ctx, store, &run)?;
    print_status(&report, as_json)
}

fn show(
    ctx: &RuntimeContext,
    store: &Store,
    key: &str,
    arg: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let run = resolve_run(ctx, store, arg)?;
    let conn = store.conn();
    if let Ok(t) = tasks::resolve(conn, &run.run_id, key) {
        return show_task(store, &t, as_json);
    }
    show_worker(store, &run, key, as_json)
}

fn show_worker(store: &Store, run: &Run, key: &str, as_json: bool) -> Result<ExitCode> {
    let conn = store.conn();
    let w = workers::resolve(conn, &run.run_id, key)
        .with_context(|| format!("'{key}' is neither a task nor a worker of run {}", run.slug))?;
    let events = status::events(conn, "worker_id", &w.worker_id)?;
    if as_json {
        let stops = status::stops(conn, &w.worker_id)?;
        json(&serde_json::json!({ "worker": w, "events": events, "stops": stops }))?;
    } else {
        print_worker(&w, &events);
    }
    Ok(ExitCode::SUCCESS)
}

fn show_task(store: &Store, t: &tasks::Task, as_json: bool) -> Result<ExitCode> {
    let conn = store.conn();
    let events = status::events(conn, "task_id", &t.task_id)?;
    let attempts = workers::attempts_at(conn, &t.task_id)?;
    let blockers = tasks::blockers(conn, &t.task_id)?;
    let skill_steps = status::list_skill_steps(conn, &t.task_id)?;
    if as_json {
        let own = tasks::files(
            conn,
            &t.task_id,
            horch_core::taskledger::model::FileMode::Own,
        )?;
        json(&serde_json::json!({
            "task": t, "events": events, "attempts": attempts,
            "blocked_by": blockers.iter().map(|b| b.short()).collect::<Vec<_>>(),
            "own": own, "skill_steps": skill_steps,
        }))?;
    } else {
        print_task(t, &blockers, &attempts, &events);
        print_skill_steps(&skill_steps);
    }
    Ok(ExitCode::SUCCESS)
}

fn print_skill_steps(steps: &[SkillStepReport]) {
    for s in steps {
        let note = s
            .note
            .as_deref()
            .map(|n| format!(" ({n})"))
            .unwrap_or_default();
        output::println(&format!(
            "Step {} {}: {}{note}. Attempt {}, {}.",
            s.skill_id, s.step_id, s.status, s.attempt, s.recorded_at
        ));
    }
}

fn print_task(
    t: &tasks::Task,
    blockers: &[tasks::Task],
    attempts: &[workers::Worker],
    events: &[status::EventLine],
) {
    output::println(&format!("{} {}: {}", t.short(), t.status, t.title));
    output::println(&format!(
        "Ticket: {}",
        t.task_file.as_deref().unwrap_or("-")
    ));
    output::println(&format!(
        "Persona: {} (primary {}, fallback {}).",
        t.claimable_by.as_deref().unwrap_or("-"),
        t.primary_persona.as_deref().unwrap_or("-"),
        t.fallback_persona.as_deref().unwrap_or("-")
    ));
    if !blockers.is_empty() {
        output::println(&format!(
            "Blocked by: {}",
            blockers
                .iter()
                .map(|b| format!("{} ({})", b.short(), b.status))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for a in attempts {
        output::println(&format!(
            "Attempt {}: {} {}{}",
            a.attempt.unwrap_or(0),
            a.label(),
            a.status,
            a.end_reason
                .as_deref()
                .map(|r| format!(" ({r})"))
                .unwrap_or_default()
        ));
    }
    print_events(events);
}

fn print_events(events: &[status::EventLine]) {
    for e in events {
        output::println(&format!(
            "  {} {:<10} {:<13} {}",
            e.at, e.actor, e.kind, e.text
        ));
    }
}

fn print_worker(w: &workers::Worker, events: &[status::EventLine]) {
    output::println(&format!(
        "{} {} ({}), persona {}.",
        w.label(),
        w.status,
        w.worker_id,
        w.persona.as_deref().unwrap_or("-")
    ));
    output::println(&format!(
        "Supervisor PID {} (start {}), agent PID {} (start {}), pane {}, host {}.",
        opt(w.supervisor_pid),
        opt(w.supervisor_started),
        opt(w.agent_pid),
        opt(w.agent_started),
        w.pane_id.as_deref().unwrap_or("-"),
        w.host.as_deref().unwrap_or("-")
    ));
    output::println(&format!(
        "Session {}. Transcript {}.",
        w.session_id.as_deref().unwrap_or("-"),
        w.transcript_path.as_deref().unwrap_or("-")
    ));
    output::println(&format!(
        "Last checkin {}. Last progress {} ({}). Stall rounds {}.",
        w.last_checkin_at.as_deref().unwrap_or("-"),
        w.last_progress_at.as_deref().unwrap_or("-"),
        w.last_progress_source.as_deref().unwrap_or("-"),
        w.stall_rounds
    ));
    print_events(events);
}

pub fn stop_grace() -> std::time::Duration {
    std::env::var("HORCH_STOP_GRACE_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(std::time::Duration::from_millis)
        .unwrap_or(std::time::Duration::from_secs(10))
}

pub struct HerdrPanes(RuntimeContext);

impl HerdrPanes {
    pub fn new(ctx: &RuntimeContext) -> HerdrPanes {
        HerdrPanes(ctx.clone())
    }
}

impl stop::Panes for HerdrPanes {
    fn exists(&self, pane: &str) -> bool {
        horch_core::workspace::PaneHost::of(&self.0).pane_exists(pane)
    }
    fn close(&self, pane: &str) -> Result<()> {
        horch_core::workspace::PaneHost::of(&self.0).pane_close(pane)
    }
    fn exists_on(&self, backend: horch_core::runtime::Backend, pane: &str) -> bool {
        horch_core::workspace::PaneHost::for_backend(&self.0, backend).pane_exists(pane)
    }
    fn close_on(&self, backend: horch_core::runtime::Backend, pane: &str) -> Result<()> {
        horch_core::workspace::PaneHost::for_backend(&self.0, backend).pane_close(pane)
    }
}

fn print_stop(r: &stop::StopReport, as_json: bool) -> Result<()> {
    if as_json {
        return json(r);
    }
    output::println(&format!(
        "Stopped {}:",
        r.role.as_deref().unwrap_or(&r.worker_id)
    ));
    for s in &r.steps {
        output::println(&format!(
            "  {:<10} {:<8} {:<5} {}",
            s.target,
            s.pid
                .map(|p| p.to_string())
                .or(s.pane_id.clone())
                .unwrap_or_else(|| "-".into()),
            s.signal.as_deref().unwrap_or("-"),
            s.result
        ));
    }
    Ok(())
}

fn opt(v: Option<i64>) -> String {
    v.map(|v| v.to_string()).unwrap_or_else(|| "-".into())
}

fn run_cmd(ctx: &RuntimeContext, store: &mut Store, command: RunCommand) -> Result<ExitCode> {
    let root = project_root(ctx)?;
    match command {
        RunCommand::Close {
            run,
            abandon,
            pr_declined,
            defer_memory_review,
        } => {
            let r = run_to_change(ctx, store, &run)?;
            let herdr = HerdrPanes::new(ctx);
            let s = Stopper::real(&herdr);
            let bypass = abandon.is_some() || defer_memory_review;
            let memory = memory_close_gate(ctx, &r, bypass)?;
            let code = close_run_cmd(&tools(ctx), store, &r, abandon.as_deref(), pr_declined, &s)?;
            memory_after_close(memory, &r)?;
            Ok(code)
        }
        RunCommand::Gate { run, check } => {
            let r = run_to_change(ctx, store, &run)?;
            gate_cmd(&tools(ctx), store, &r, check.as_deref())
        }
        RunCommand::Claim {
            run,
            operator_says_gone,
        } => {
            let by = if operator_says_gone {
                By::Operator
            } else {
                By::Command
            };
            taskledger_claim::claim_cmd(ctx, store, run, by)
        }
        RunCommand::Notices {
            run,
            since,
            json: as_json,
        } => taskledger_claim::notices_cmd(ctx, store, run, since.as_deref(), as_json),
        RunCommand::List { json: as_json } => list_runs(store, &root, as_json),
        RunCommand::New(args) => new_run_cmd(ctx, store, &root, args),
    }
}

fn close_run_cmd(
    t: &finish::Tools,
    store: &mut Store,
    r: &Run,
    abandon: Option<&str>,
    pr_declined: Option<String>,
    s: &Stopper,
) -> Result<ExitCode> {
    let settled = status::unsettled(store.conn(), &r.run_id)?.is_empty();
    let closed = match abandon {
        Some(_) => store.immediate(|tx| runs::close_run(tx, &t.git, r, abandon))?,
        None if !settled => store.immediate(|tx| runs::close_run(tx, &t.git, r, None))?,
        None => {
            let guards = close_guards(t, r, pr_declined)?;
            store.immediate(|tx| runs::close_run_with(tx, &t.git, r, None, &guards))?
        }
    };
    for note in &closed.notes {
        output::println(note);
    }
    for (task, _) in &closed.cancelled {
        output::println(&format!("{task} cancelled."));
    }
    let holders: Vec<String> = closed
        .cancelled
        .iter()
        .filter_map(|(_, w)| w.clone())
        .collect();
    let why = format!("run abandoned: {}", abandon.unwrap_or_default());
    stop_holders(store, &holders, &why, s)?;
    if !closed.parked.is_empty() {
        bail!(
            "{}. The open tasks are cancelled; the run stays active",
            runs::parked_message(r, &closed.parked)
        );
    }
    output::println(&format!("Run {} closed as {}.", r.slug, closed.status));
    Ok(ExitCode::SUCCESS)
}

fn close_guards(
    t: &finish::Tools,
    r: &Run,
    pr_declined: Option<String>,
) -> Result<runs::CloseGuards> {
    let root = Path::new(&r.project_root);
    let tip = match &r.run_branch {
        Some(b) => Some(t.git.rev(root, b)?),
        None => None,
    };
    let pr = finish::pr::pr_check(&t.gh, &t.git, r)?;
    Ok(runs::CloseGuards {
        tip,
        pr,
        pr_declined: pr_declined.filter(|p| !p.trim().is_empty()),
    })
}

fn gate_cmd(
    t: &finish::Tools,
    store: &mut Store,
    r: &Run,
    check: Option<&str>,
) -> Result<ExitCode> {
    let command = match check.filter(|c| !c.trim().is_empty()) {
        Some(c) => c.to_string(),
        None => finish::default_check(store.conn(), &r.run_id)?.with_context(|| {
            format!(
                "run {} has no check. Pass --check \"<cmd>\", or create the run with horch ledger run new <slug> --check \"<cmd>\".{}",
                r.slug,
                stack_check_hint(Path::new(&r.project_root))
                    .map(|h| format!(" {h}"))
                    .unwrap_or_default()
            )
        })?,
    };
    let log_dir = t.evidence_root.join("gates").join(&r.run_id);
    output::println(&format!(
        "Run gate: running `{command}` on the tip of {} in {}.",
        r.run_branch.as_deref().unwrap_or("-"),
        runs::gate_dir(r).display()
    ));
    let ran = runs::run_gate(&t.git, &t.shell, r, &command, &log_dir)?;
    let gate = store.immediate(|tx| runs::record_gate(tx, &ran))?;
    let log = gate.log_path.as_deref().unwrap_or("(no log)");
    if gate.passed() {
        output::println(&format!("Run gate passed on {}. Log: {log}.", gate.tip_sha));
        return Ok(ExitCode::SUCCESS);
    }
    output::println(&format!(
        "Run gate failed on {}: exit {}. Read {log}.",
        gate.tip_sha,
        gate.exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "none".into())
    ));
    Ok(ExitCode::FAILURE)
}

fn list_runs(store: &Store, root: &Path, as_json: bool) -> Result<ExitCode> {
    let all = runs::of_project(store.conn(), root)?;
    if as_json {
        json(&all)?;
        return Ok(ExitCode::SUCCESS);
    }
    if all.is_empty() {
        output::println("No runs.");
    }
    for r in &all {
        output::println(&format!(
            "{} {} {} -> {} ({})",
            r.slug,
            r.status,
            r.run_branch.as_deref().unwrap_or("-"),
            r.base_branch.as_deref().unwrap_or("-"),
            r.run_id
        ));
    }
    Ok(ExitCode::SUCCESS)
}

fn new_run_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    root: &Path,
    a: NewRunArgs,
) -> Result<ExitCode> {
    let env = std::env::var(VERIFY_ENV).ok();
    let steps = local_steps(run_steps(&a.steps, a.verify, env.as_deref())?, &a)?;
    let git = Git::new(&ctx.bins.harness.git);
    let is_repo = git.main_root(root).is_some();
    let (run_branch, base, remote) = default_branches(&git, root, is_repo, &a)?;
    runs::refuse_opaque_id(&a.slug)?;
    runs::refuse_opaque_id(&run_branch)?;
    let workspace_id = super::sessionscmd::caller_workspace(ctx);
    let probe = NewRun {
        slug: a.slug.clone(),
        workspace_id: workspace_id.clone(),
        ..Default::default()
    };
    runs::refuse_a_2nd_workspace_run(store.conn(), root, &probe)?;
    let base_commit = if is_repo {
        run_branches(&git, root, &run_branch, base.as_deref(), remote.as_deref())?;
        Some(git.rev(root, &run_branch)?)
    } else {
        None
    };
    let new = NewRun {
        base_commit,
        slug: a.slug.clone(),
        title: a.title.clone(),
        workspace_id,
        base_branch: base,
        run_branch: is_repo.then_some(run_branch),
        remote,
        finish_steps: steps,
        thresholds: runs::Thresholds {
            check_every_s: a.check_every,
            stall_rounds: a.stall_rounds,
            heartbeat_every_s: a.heartbeat_every,
            heartbeat_stale_s: a.heartbeat_stale,
            timer_tolerance_s: a.timer_tolerance,
            max_attempts: a.max_attempts,
        },
        memory_enabled: run_memory_choice(ctx, root, memory_flag(&a))?,
    };
    let check = a.check.as_deref().filter(|c| !c.trim().is_empty());
    let r = insert_run(ctx, store, root, &new, check)?;
    record_memory_run(ctx, &r)?;
    report_created(&r);
    if check.is_none() {
        if let Some(hint) = stack_check_hint(root) {
            output::println(&format!("NOTE: run {} has no check. {hint}", r.slug));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn run_steps(
    steps: &[String],
    verify: Option<VerifyProfile>,
    env: Option<&str>,
) -> Result<Vec<StepName>> {
    let steps = parse_steps(steps)?;
    if !steps.is_empty() {
        return Ok(steps);
    }
    let profile = match (verify, env.filter(|v| !v.trim().is_empty())) {
        (Some(p), _) => p,
        (None, Some(v)) => v
            .parse()
            .with_context(|| format!("{VERIFY_ENV}='{v}' is not a verification profile"))?,
        (None, None) => VerifyProfile::DEFAULT,
    };
    Ok(profile.steps())
}

fn parse_steps(steps: &[String]) -> Result<Vec<StepName>> {
    steps
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| StepName::parse(s))
        .collect()
}

fn local_steps(steps: Vec<StepName>, a: &NewRunArgs) -> Result<Vec<StepName>> {
    if !a.no_push {
        return Ok(steps);
    }
    if parse_steps(&a.steps)?.contains(&StepName::Pr) {
        bail!("a --no-push run opens no PR, so --steps cannot name pr. Remove pr from --steps");
    }
    Ok(steps.into_iter().filter(|s| *s != StepName::Pr).collect())
}

fn default_branches(
    git: &Git,
    root: &Path,
    is_repo: bool,
    a: &NewRunArgs,
) -> Result<(String, Option<String>, Option<String>)> {
    let run_branch = (a.branch.clone()).unwrap_or_else(|| format!("fleet/{}", a.slug));
    let base = (a.base.clone()).or_else(|| is_repo.then(|| git.current_branch(root)).flatten());
    if let Some(x) = a.remote.as_deref().filter(|x| !git.has_remote(root, x)) {
        bail!(
            "--remote {x} is not a configured git remote of {}. --remote takes a remote name, not a path or a URL. Add the remote with git remote add <name> <url>, then pass --remote <name>",
            root.display()
        );
    }
    let remote = match a.no_push {
        true => None,
        false => (a.remote.clone())
            .or_else(|| (is_repo && git.has_remote(root, "origin")).then(|| "origin".to_string())),
    };
    Ok((run_branch, base, remote))
}

fn stack_check_hint(root: &Path) -> Option<String> {
    horch_core::roster::suggested_check(root)
        .map(|c| format!("The stack check for this project is: --check '{c}'"))
}

fn report_created(r: &Run) {
    let profile = r
        .steps()
        .ok()
        .and_then(|s| VerifyProfile::of_steps(&s))
        .map(|p| format!(" (verify: {p})"))
        .unwrap_or_default();
    output::println(&format!(
        "Run {} created ({}). Run branch: {}. Finish steps: {}{profile}.",
        r.slug,
        r.run_id,
        r.run_branch.as_deref().unwrap_or("(no git repository)"),
        r.finish_steps.join(", ")
    ));
    if r.workspace_id.is_none() {
        eprintln!(
            "horch ledger: warning: run {slug} has no workspace, because this command ran outside a herdr pane. Its wakes wait until an orchestrator takes it. Run horch ledger run claim {slug} in the orchestrator pane.",
            slug = r.slug
        );
    }
}

fn run_branches(
    git: &Git,
    root: &Path,
    run_branch: &str,
    base: Option<&str>,
    remote: Option<&str>,
) -> Result<()> {
    let Some(base) = base else {
        bail!("the project has no branch checked out; name the main branch with --base");
    };
    if !git.branch_exists(root, run_branch) {
        git.run(root, &["branch", run_branch, base])?;
        eprintln!("horch ledger: created run branch {run_branch} from {base}.");
    } else if !git.is_ancestor(root, base, run_branch) {
        bail!(
            "branch {run_branch} exists and lacks commits of {base}. Delete it \
             (git branch -D {run_branch}) or name another with --branch"
        );
    }
    if let Some(remote) = remote {
        let out = git.try_network(root, &["push", "--set-upstream", remote, run_branch])?;
        if !out.ok {
            eprintln!(
                "horch ledger: warning: could not push {run_branch} to {remote}: {}",
                out.stderr
            );
        }
    }
    Ok(())
}

fn insert_run(
    ctx: &RuntimeContext,
    store: &mut Store,
    root: &Path,
    new: &NewRun,
    check: Option<&str>,
) -> Result<Run> {
    let pane = ctx.herdr.pane.as_ref().map(|p| p.as_str().to_string());
    let own = own_orchestrator_harness(ctx);
    let workspace = new.workspace_id.as_deref();
    let holder = workspace
        .map(|ws| taskledger_claim::own_holder(ctx, ws))
        .transpose()?
        .flatten();
    store.immediate(|tx| {
        runs::refuse_a_2nd_workspace_run(tx, root, new)?;
        let r = runs::create(tx, root, new)?;
        if let Some(check) = check {
            finish::set_default_check(tx, &r.run_id, check)?;
        }
        let (harness, model) = match &own {
            Some(own) => own.clone(),
            None => workspace_orchestrator_harness(tx, new.workspace_id.as_deref())?,
        };
        let id = workers::insert(
            tx,
            &NewWorker {
                run_id: r.run_id.clone(),
                kind: Some(WorkerKind::Orchestrator),
                persona: "orchestrator".into(),
                role: Some("orchestrator".into()),
                harness,
                model,
                workspace_id: new.workspace_id.clone(),
                pane_id: pane.clone(),
                backend: ctx.herdr.backend,
                ..Default::default()
            },
        )?;
        tx.execute(
            &format!(
                "UPDATE workers SET status = {working}, started_at = spawned_at,
                    agent_pid = ?2, agent_started = ?3
                 WHERE worker_id = ?1",
                working = word(WorkerStatus::Working)
            ),
            rusqlite::params![
                id,
                holder.map(|h| h.pid as i64),
                holder.and_then(|h| h.started).map(|s| s as i64)
            ],
        )?;
        runs::set_orchestrator(tx, &r.run_id, &id)?;
        runs::get(tx, &r.run_id)
    })
}

type HarnessModel = (Option<String>, Option<String>);

fn own_orchestrator_harness(ctx: &RuntimeContext) -> Option<HarnessModel> {
    let id = ctx.worker.as_ref()?.record_id.as_deref()?;
    let record = horch_core::execution::store::ExecutionStore::open_in(ctx)
        .ok()?
        .get(id)
        .ok()?;
    let nonempty = |s: &str| (!s.is_empty()).then(|| s.to_string());
    (record.is_orchestrator() && !record.agent.is_empty())
        .then(|| (nonempty(&record.agent), nonempty(&record.model)))
}

fn workspace_orchestrator_harness(
    tx: &rusqlite::Connection,
    workspace: Option<&str>,
) -> Result<HarnessModel> {
    let Some(workspace) = workspace else {
        return Ok((None, None));
    };
    let row = taskledger::store::optional(tx.query_row(
        "SELECT harness, model FROM workers
         WHERE kind = 'orchestrator' AND workspace_id = ?1 AND harness IS NOT NULL
         ORDER BY spawned_at DESC, rowid DESC LIMIT 1",
        [workspace],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ))?;
    Ok(row.unwrap_or((None, None)))
}

fn ticket_title(path: &Path) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| map::ticket_facts(&t).title)
        .unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "task".into())
        })
}

fn ticket_path(root: &Path, file: &Path, cwd: &Path) -> Result<String> {
    let abs = if file.is_absolute() {
        file.to_path_buf()
    } else {
        cwd.join(file)
    };
    if !abs.is_file() {
        bail!("ticket file {} does not exist", abs.display());
    }
    let canon = abs.canonicalize()?;
    Ok(canon
        .strip_prefix(root)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| canon.to_string_lossy().into_owned()))
}

fn cwd_or_root(ctx: &RuntimeContext, root: &Path) -> PathBuf {
    ctx.paths
        .current_dir()
        .unwrap_or_else(|_| root.to_path_buf())
}

fn facts_of(root: &Path, file: &str) -> map::TicketFacts {
    std::fs::read_to_string(root.join(file))
        .map(|t| map::ticket_facts(&t))
        .unwrap_or_default()
}

fn new_task(root: &Path, file: String, facts: map::TicketFacts, a: AddArgs) -> NewTask {
    let review_mode = facts.review_mode();
    let (check_none, land_check) = resolve_check(a.check, facts.check_none, facts.check);
    NewTask {
        title: a.title.unwrap_or_else(|| ticket_title(&root.join(&file))),
        task_file: file,
        issue_url: a.issue,
        spec_ref: a.spec,
        primary: a.primary,
        fallback: a.fallback,
        phase: a.phase,
        parallel: !a.exclusive,
        priority: a.priority,
        wave: None,
        worktree_mode: if a.shared {
            WorktreeMode::Shared
        } else {
            WorktreeMode::Worktree
        },
        check_none,
        category: facts.category,
        skills: if a.skills.is_empty() {
            facts.skills
        } else {
            a.skills
        },
        land_check,
        kind: TaskKind::Work,
        parent_task_id: None,
        blocked_by: a.blocked_by,
        own: if a.own.is_empty() { facts.own } else { a.own },
        no_touch: if a.no_touch.is_empty() {
            facts.no_touch
        } else {
            a.no_touch
        },
        work_kind: facts.kind,
        review_mode,
        ticket_snapshot: None,
        gate: None,
    }
}

fn refuse_bad_skills(ctx: &RuntimeContext, new: &NewTask) -> Result<()> {
    if new.skills.is_empty() {
        return Ok(());
    }
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    match map::skills_problem(&new.skills, &catalog) {
        Some(problem) => bail!(problem),
        None => Ok(()),
    }
}

fn resolve_check(
    flag: Option<String>,
    ticket_none: bool,
    ticket_check: Option<String>,
) -> (bool, Option<String>) {
    match flag {
        Some(c) if c.trim() == "none" => (true, None),
        Some(c) => (false, Some(c)),
        None => (ticket_none, ticket_check),
    }
}

fn add(ctx: &RuntimeContext, store: &mut Store, a: AddArgs) -> Result<ExitCode> {
    let root = project_root(ctx)?;
    let file = ticket_path(&root, &a.file, &cwd_or_root(ctx, &root))?;
    let facts = facts_of(&root, &file);
    let run = run_to_change(ctx, store, &a.run)?;
    let _ = a.parallel;
    let check_timeout = a.check_timeout;
    let new = new_task(&root, file, facts, a);
    refuse_bad_skills(ctx, &new)?;
    let t = store.immediate(|tx| tasks::add(tx, &run, &new, Actor::Orchestrator))?;
    if let Some(secs) = check_timeout {
        finish::land::set_check_timeout(
            &tools(ctx).evidence_root,
            &t.task_id,
            std::time::Duration::from_secs(secs),
        )?;
    }
    output::println(&format!(
        "{} queued for {}: {}.",
        t.short(),
        t.claimable_by.as_deref().unwrap_or("?"),
        t.title
    ));
    Ok(ExitCode::SUCCESS)
}

fn task_cmd(ctx: &RuntimeContext, store: &mut Store, a: TaskArgs) -> Result<ExitCode> {
    let (run, primary) = queue_one_off_in(ctx, store, a)?;
    output::println(&spawn_line(&primary, &run));
    Ok(ExitCode::SUCCESS)
}

pub(super) fn queue_one_off(ctx: &RuntimeContext, a: TaskArgs) -> Result<Run> {
    let mut store = taskledger::open(ctx)?;
    queue_one_off_in(ctx, &mut store, a).map(|(run, _)| run)
}

fn queue_one_off_in(ctx: &RuntimeContext, store: &mut Store, a: TaskArgs) -> Result<(Run, String)> {
    let root = project_root(ctx)?;
    let Some(workspace) = super::sessionscmd::caller_workspace(ctx) else {
        bail!("horch ledger task needs a herdr workspace. Run it in a herdr pane, or queue the task with horch ledger add --run <slug>");
    };
    let new = one_off_task(ctx, &root, a)?;
    refuse_bad_skills(ctx, &new)?;
    let run = solo_run(ctx, store, &root, &workspace, &new.title)?;
    let selector = selector(ctx, &root)?;
    let t = store.immediate(|tx| tasks::add(tx, &run, &new, Actor::Orchestrator))?;
    output::println(&format!(
        "{} queued in run {} for {}: {}.",
        t.short(),
        run.slug,
        new.primary,
        t.title
    ));
    output::println(&one_off_shortlist(&selector, &root, &new).line(&t.short()));
    if new.land_check.is_none() && !new.check_none {
        eprintln!(
            "horch ledger: warning: {} has no check, so it does not land. Queue it with --check \"<cmd>\" to run a check, or with --check none to land it without one.",
            t.short()
        );
    }
    Ok((run, new.primary))
}

fn one_off_shortlist(selector: &map::Selector, root: &Path, new: &NewTask) -> map::Shortlist {
    let text = new
        .ticket_snapshot
        .clone()
        .or_else(|| std::fs::read_to_string(root.join(&new.task_file)).ok())
        .unwrap_or_else(|| new.title.clone());
    let facts = facts_of(root, &new.task_file);
    selector.shortlist(&map::TicketView {
        text: &text,
        category: facts.category,
        skills: &new.skills,
        kind: new.work_kind,
        primary: Some(&new.primary),
    })
}

fn spawn_line(persona: &str, run: &Run) -> String {
    format!("Run next: horch spawn {persona} --run {}", run.slug)
}

fn one_off_task(ctx: &RuntimeContext, root: &Path, a: TaskArgs) -> Result<NewTask> {
    if a.title.trim().is_empty() {
        bail!("a task needs a title");
    }
    let Some(file) = a.file else {
        let mut new = NewTask::work(&a.title, ONE_OFF_TICKET, &a.persona);
        new.ticket_snapshot = Some(format!("# {}\n", a.title.trim()));
        (new.check_none, new.land_check) = resolve_check(a.check, false, None);
        new.skills = a.skills;
        return Ok(new);
    };
    let file = ticket_path(root, &file, &cwd_or_root(ctx, root))?;
    let facts = facts_of(root, &file);
    let mut new = NewTask::work(&a.title, &file, &a.persona);
    new.review_mode = facts.review_mode();
    (new.check_none, new.land_check) = resolve_check(a.check, facts.check_none, facts.check);
    new.work_kind = facts.kind;
    new.own = facts.own;
    new.no_touch = facts.no_touch;
    new.skills = if a.skills.is_empty() {
        facts.skills
    } else {
        a.skills
    };
    Ok(new)
}

fn work_name(title: &str) -> String {
    let name = slug(title);
    if name.is_empty() {
        return horch_core::clock::now()
            .format("one-off-%Y-%m-%d")
            .to_string();
    }
    name
}

fn branch_taken(git: &Git, root: &Path, branch: &str) -> Result<bool> {
    let local = format!("refs/heads/{branch}");
    let remote = format!("refs/remotes/*/{branch}");
    let refs = git.run(root, &["for-each-ref", "--count=1", &local, &remote])?;
    Ok(!refs.is_empty())
}

fn free_solo_name(
    store: &Store,
    git: &Git,
    root: &Path,
    is_repo: bool,
    title: &str,
) -> Result<String> {
    let used = runs::of_project(store.conn(), root)?;
    let base = work_name(title);
    let mut name = base.clone();
    let mut n = 2;
    while used.iter().any(|r| r.slug == runs::solo_slug(&name))
        || (is_repo && branch_taken(git, root, &format!("fleet/{name}"))?)
    {
        name = format!("{base}-{n}");
        n += 1;
    }
    Ok(name)
}

fn solo_run(
    ctx: &RuntimeContext,
    store: &mut Store,
    root: &Path,
    workspace: &str,
    title: &str,
) -> Result<Run> {
    if let Some(run) = runs::active_solo(store.conn(), root, workspace)? {
        taskledger_claim::keep_owned(ctx, store, &run);
        return runs::get(store.conn(), &run.run_id);
    }
    let git = Git::new(&ctx.bins.harness.git);
    let is_repo = git.main_root(root).is_some();
    let name = free_solo_name(store, &git, root, is_repo, title)?;
    let mut new = runs::solo_run_named(workspace, &name);
    if is_repo {
        let branch = format!("fleet/{name}");
        let base = git.current_branch(root);
        let remote = git.has_remote(root, "origin").then(|| "origin".to_string());
        run_branches(&git, root, &branch, base.as_deref(), remote.as_deref())?;
        new.run_branch = Some(branch);
        new.base_branch = base;
        new.remote = remote;
    }
    new.memory_enabled = run_memory_choice(ctx, root, None)?;
    let r = insert_run(ctx, store, root, &new, None)?;
    record_memory_run(ctx, &r)?;
    report_created(&r);
    Ok(r)
}

fn top_search_category(ctx: &RuntimeContext, catalog: &SkillCatalog, text: &str) -> String {
    let searcher = super::load_roster_unwarned(ctx, None).and_then(|roster| {
        Inputs::load(SkillsFrom::Catalog(catalog), TeammatesFrom::Roster(&roster))
    });
    let top = searcher
        .ok()
        .and_then(|inputs| {
            Searcher::new(&inputs)
                .search(&SearchRequest::new(text))
                .ok()
        })
        .and_then(|r| r.skills.into_iter().next());
    match top {
        Some(hit) => match map::skill_category(catalog, &hit.id) {
            Some(c) => format!("the top search skill {} has category {c}", hit.id),
            None => format!("the top search skill {} has no category", hit.id),
        },
        None => "search finds no skill".into(),
    }
}

fn warn_default_categories(ctx: &RuntimeContext, catalog: &SkillCatalog, items: &[map::MapItem]) {
    for item in items.iter().filter(|i| i.category_defaulted) {
        let text = item.task.ticket_snapshot.as_deref().unwrap_or_default();
        eprintln!(
            "WARN ticket {} names no **Category:** and no skill with a category, so its category is general; {}.",
            item.key,
            top_search_category(ctx, catalog, text)
        );
    }
}

fn selector(ctx: &RuntimeContext, root: &Path) -> Result<map::Selector> {
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let roster = super::load_roster_unwarned(ctx, None)?;
    map::Selector::new(catalog, roster, Some(project_facts(root)))
}

fn warn_outside_category(items: &[map::MapItem]) {
    for notice in items.iter().filter_map(|i| i.shortlist.outside_notice()) {
        eprintln!("horch ledger: {notice}");
    }
}

fn add_map_dry_run(ctx: &RuntimeContext, path: &Path) -> Result<ExitCode> {
    let root = project_root(ctx)?;
    let path = cwd_or_root(ctx, &root).join(path);
    let selector = selector(ctx, &root)?;
    let (parsed, problems) = map::check(&path, &root, &selector)?;
    warn_default_categories(ctx, selector.catalog(), &parsed.items);
    warn_outside_category(&parsed.items);
    for p in &problems {
        output::println(&p.to_string());
    }
    for item in &parsed.items {
        output::println(&item.shortlist.line(&item.row_key));
    }
    if !problems.is_empty() {
        output::println(&format!(
            "{} problems in {}. Nothing was queued.",
            problems.len(),
            path.display()
        ));
        return Ok(ExitCode::from(1));
    }
    output::println(&format!(
        "{} tickets in {} follow the ticket format. Nothing was queued.",
        parsed.items.len(),
        path.display()
    ));
    Ok(ExitCode::SUCCESS)
}

fn add_map(
    ctx: &RuntimeContext,
    store: &mut Store,
    path: &Path,
    arg: &RunArg,
    again: bool,
) -> Result<ExitCode> {
    let root = project_root(ctx)?;
    let path = cwd_or_root(ctx, &root).join(path);
    let selector = selector(ctx, &root)?;
    let parsed = map::read(&path, &root, &selector)?;
    let run = run_to_change(ctx, store, arg)?;
    warn_default_categories(ctx, selector.catalog(), &parsed.items);
    warn_outside_category(&parsed.items);
    let items: Vec<(String, NewTask)> = parsed.items.into_iter().map(|i| (i.key, i.task)).collect();
    let added = store.immediate(|tx| {
        if !again {
            tasks::refuse_queued(tx, &run.run_id, &items)?;
        }
        tasks::add_many(tx, &run, &items, Actor::Orchestrator)
    })?;
    for t in &added {
        output::println(&format!(
            "{} queued for {}: {}.",
            t.short(),
            t.claimable_by.as_deref().unwrap_or("?"),
            t.title
        ));
    }
    output::println(&format!(
        "{} tasks queued from {}.",
        added.len(),
        path.display()
    ));
    super::taskledger_wake::gate_ready_wake(ctx, store, &run);
    Ok(ExitCode::SUCCESS)
}

fn claim(ctx: &RuntimeContext, store: &mut Store, as_json: bool) -> Result<ExitCode> {
    let wid = worker_id(ctx)?;
    let mut outcome = claim_task(store, &tools(ctx), &wid)?;
    if let ClaimOutcome::Claimed(c) = &mut outcome {
        absolute_ticket_if_missing(ctx, store, c);
    }
    let index = match &outcome {
        ClaimOutcome::Claimed(c) => claim_memory(ctx, store, &wid, c)?,
        ClaimOutcome::NoTask { .. } => None,
    };
    if as_json {
        json(&claim_json(&outcome, index.as_ref())?)?;
        return Ok(ExitCode::SUCCESS);
    }
    let persona = workers::get(store.conn(), &wid)?.persona;
    print_claim(ctx, outcome, persona.as_deref(), index.as_ref())
}

fn claim_json(outcome: &ClaimOutcome, index: Option<&ClaimRecallResult>) -> Result<Value> {
    let mut value = serde_json::to_value(outcome)?;
    if let (Some(index), Some(map)) = (index, value.as_object_mut()) {
        map.insert("memory_index".into(), memory_index_json(index));
    }
    Ok(value)
}

fn memory_index_json(index: &ClaimRecallResult) -> Value {
    let entries: Vec<Value> = index
        .entries
        .iter()
        .map(|e| {
            serde_json::json!({
                "memory_id": e.memory_id,
                "kind": e.kind.as_str(),
                "confidence": e.confidence_label,
                "summary": e.summary,
                "citation": e.compact_citation,
                "provenance": e.provenance_label,
            })
        })
        .collect();
    serde_json::json!({
        "entries": entries,
        "total_matches": index.total_matches,
        "creative": index.creative,
    })
}

fn claim_memory(
    ctx: &RuntimeContext,
    store: &Store,
    wid: &str,
    c: &Claimed,
) -> Result<Option<ClaimRecallResult>> {
    let run = runs::get(store.conn(), &c.task.run_id)?;
    if !run.memory_enabled {
        return Ok(None);
    }
    let persona = workers::get(store.conn(), wid)?.persona;
    let query = recall_query(&run, c, is_creative(ctx, c, persona.as_deref()));
    let mut mem = MemoryStore::open_in_state(&ctx.paths.state_root)?;
    mem.record_run_start(
        &run.run_id,
        &memory::project_key(&query.project_root)?,
        true,
    )?;
    memory::recall::recall(&mem, &query).map(Some)
}

fn is_creative(ctx: &RuntimeContext, c: &Claimed, persona: Option<&str>) -> bool {
    if c.task.work_kind.as_deref() == Some(WorkKind::Creative.as_str()) {
        return true;
    }
    let Some(persona) = persona else {
        return false;
    };
    super::load_roster_unwarned(ctx, None)
        .ok()
        .and_then(|r| r.get(persona).map(|t| t.creative))
        .unwrap_or(false)
}

fn recall_query(run: &Run, c: &Claimed, creative: bool) -> RecallQuery {
    RecallQuery {
        run_id: c.task.run_id.clone(),
        task_id: c.task.short(),
        attempt: u32::try_from(c.attempt).unwrap_or_default(),
        project_root: PathBuf::from(&run.project_root),
        title: c.task.title.clone(),
        ticket_text: c
            .ticket_snapshot
            .clone()
            .or_else(|| c.task.ticket_snapshot.clone())
            .unwrap_or_default(),
        own_paths: c.own.clone(),
        languages: languages_of(&c.own),
        work_kind: c.task.work_kind.clone().unwrap_or_default(),
        creative,
    }
}

fn languages_of(own: &[String]) -> Vec<String> {
    let found: std::collections::BTreeSet<&str> = own
        .iter()
        .filter_map(|p| Path::new(p).extension()?.to_str())
        .filter_map(|ext| match ext {
            "rs" => Some("rust"),
            "js" | "mjs" => Some("javascript"),
            "ts" => Some("typescript"),
            "py" => Some("python"),
            "swift" => Some("swift"),
            "go" => Some("go"),
            _ => None,
        })
        .collect();
    found.into_iter().map(str::to_string).collect()
}

fn memory_flag(a: &NewRunArgs) -> Option<bool> {
    match (a.memory, a.no_memory) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    }
}

fn run_memory_choice(ctx: &RuntimeContext, root: &Path, flag: Option<bool>) -> Result<bool> {
    if let Some(on) = flag {
        return Ok(on);
    }
    if session_memory_on(ctx, root)? {
        return Ok(true);
    }
    Ok(ctx.settings.memory.unwrap_or(false))
}

fn session_memory_on(ctx: &RuntimeContext, root: &Path) -> Result<bool> {
    if !memory::default_path(&ctx.paths.state_root).is_file() {
        return Ok(false);
    }
    let key = memory::project_key(root)?;
    let workspace =
        super::sessionscmd::caller_workspace(ctx).unwrap_or_else(|| format!("project:{key}"));
    MemoryStore::open_in_state(&ctx.paths.state_root)?.session_enabled(&workspace)
}

fn record_memory_run(ctx: &RuntimeContext, r: &Run) -> Result<()> {
    if !r.memory_enabled && !memory::default_path(&ctx.paths.state_root).is_file() {
        return Ok(());
    }
    let key = memory::project_key(Path::new(&r.project_root))?;
    MemoryStore::open_in_state(&ctx.paths.state_root)?.record_run_start(
        &r.run_id,
        &key,
        r.memory_enabled,
    )
}

struct MemoryClose {
    store: MemoryStore,
    project_key: String,
}

fn memory_close_gate(ctx: &RuntimeContext, r: &Run, bypass: bool) -> Result<Option<MemoryClose>> {
    if !r.memory_enabled && !memory::default_path(&ctx.paths.state_root).is_file() {
        return Ok(None);
    }
    let project_key = memory::project_key(Path::new(&r.project_root))?;
    let mut store = MemoryStore::open_in_state(&ctx.paths.state_root)?;
    store.record_run_start(&r.run_id, &project_key, r.memory_enabled)?;
    if r.memory_enabled && !bypass {
        let batch = lifecycle::pending_review_batch(&store, &r.run_id, &project_key)?;
        if batch.has_blocking_items() {
            output::println(&batch_summary(r, &batch));
            bail!(
                "run {slug} has memory to review. Run horch memory review --run {slug}, \
                 or pass --defer-memory-review or --abandon. The run stays active",
                slug = r.slug
            );
        }
    }
    Ok(Some(MemoryClose { store, project_key }))
}

fn batch_summary(r: &Run, batch: &ReviewBatch) -> String {
    format!(
        "Memory review for run {}: {} proposals, {} unmarked recalls, {} never-recalled memories.",
        r.slug,
        batch.proposals.len(),
        batch.unmarked_recalls.len(),
        batch.never_recalled.len()
    )
}

fn memory_after_close(gate: Option<MemoryClose>, r: &Run) -> Result<()> {
    let Some(MemoryClose {
        mut store,
        project_key,
    }) = gate
    else {
        return Ok(());
    };
    store.record_run_close(&r.run_id)?;
    if !r.memory_enabled {
        return Ok(());
    }
    let due = lifecycle::never_recalled_due(&store, Some(&project_key))?;
    if !due.is_empty() {
        output::println(&format!(
            "{} memories matched no claim in 10 memory runs. Triage them with: horch memory review --run {}",
            due.len(),
            r.slug
        ));
    }
    Ok(())
}

fn claim_task(store: &mut Store, tools: &finish::Tools, wid: &str) -> Result<ClaimOutcome> {
    store.immediate(|tx| {
        let o = tasks::claim(tx, wid)?;
        if let ClaimOutcome::Claimed(c) = &o {
            finish::shared_claim(tools, &runs::get(tx, &c.task.run_id)?, &c.task)?;
        }
        Ok(o)
    })
}

fn print_claim(
    ctx: &RuntimeContext,
    outcome: ClaimOutcome,
    persona: Option<&str>,
    index: Option<&ClaimRecallResult>,
) -> Result<ExitCode> {
    match outcome {
        ClaimOutcome::NoTask { persona, .. } => {
            output::println(&format!(
                "No task for {persona}. Run this line to close your pane:"
            ));
            output::println(&format!("horch done \"No task for {persona}.\""));
        }
        ClaimOutcome::Claimed(c) => {
            output::print(&render_claim(&c, &claim_delivery(ctx, &c, persona)));
            let facts =
                horch_core::project_notes::display(&ctx.paths.state_root, &ctx.paths.project()?)?;
            if !facts.is_empty() {
                output::println(&facts);
            }
            if let Some(index) = index {
                output::println(&memory::recall::render_claim_index(index));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn absolute_ticket_if_missing(ctx: &RuntimeContext, store: &Store, c: &mut Claimed) {
    let Some(file) = c.task.task_file.clone() else {
        return;
    };
    if Path::new(&file).is_absolute() || (c.worktree.is_none() && !c.task.uses_worktree()) {
        return;
    }
    let Ok(run) = runs::get(store.conn(), &c.task.run_id) else {
        return;
    };
    let in_root = Path::new(&run.project_root).join(&file);
    if !in_root.is_file() {
        return;
    }
    if !worktree_holds(ctx, c, &run, &file) {
        c.task.task_file = Some(in_root.to_string_lossy().into_owned());
    }
}

fn worktree_holds(ctx: &RuntimeContext, c: &Claimed, run: &Run, file: &str) -> bool {
    match (&c.worktree, &run.run_branch) {
        (Some(w), _) => Path::new(w).join(file).is_file(),
        (None, Some(b)) => Git::new(&ctx.bins.harness.git)
            .try_run(
                Path::new(&run.project_root),
                &["cat-file", "-t", &format!("{b}:{file}")],
            )
            .is_ok_and(|o| o.ok && o.stdout == "blob"),
        (None, None) => true,
    }
}

const REVIEWERS: [&str; 5] = [
    "codex-reviewer",
    "architect-reviewer",
    "godot-code-reviewer",
    "rust-reviewer",
    "swift-reviewer",
];

pub(super) fn reviewers_down(ctx: &RuntimeContext) -> Vec<(String, String)> {
    let roster = super::load_roster_unwarned(ctx, None).ok();
    REVIEWERS
        .into_iter()
        .filter_map(|p| {
            let why = match roster.as_ref().and_then(|r| r.get(p)) {
                None => "not in the roster".to_string(),
                Some(t) => {
                    let bin = t.agent.binary(&ctx.bins.harness)?;
                    let found = if bin.is_absolute() {
                        bin.is_file()
                    } else {
                        horch_core::runtime::process::which(
                            ctx.inherited.path.as_deref(),
                            ctx.inherited.pathext.as_deref(),
                            &bin.to_string_lossy(),
                        )
                        .is_some()
                    };
                    if found {
                        return None;
                    }
                    format!("{} is not installed", bin.display())
                }
            };
            Some((p.to_string(), why))
        })
        .collect()
}

pub fn tools(ctx: &RuntimeContext) -> finish::Tools {
    let mut roots = vec![
        ctx.paths.home.join(".claude").join("plugins"),
        ctx.paths.data_root.clone(),
    ];
    roots.extend(local_marketplaces(&ctx.paths.data_root));
    let evidence_root = evidence_root(ctx);
    finish::Tools {
        git: Git::new(&ctx.bins.harness.git),
        gh: tool_bin("HORCH_GH_BIN", "gh"),
        node: tool_bin("HORCH_NODE_BIN", "node"),
        complexity_cli: complexity_cli(ctx.bins.current_exe.as_deref(), &roots),
        gdcomplexity_cli: gdcomplexity_cli(&evidence_root),
        code_sweep_dir: code_sweep_dir(&roots),
        evidence_root,
        shell: PathBuf::from(if cfg!(unix) { "/bin/sh" } else { "sh" }),
        reviewers_down: Vec::new(),
        codex: finish::CodexSandbox {
            bin: ctx.bins.harness.codex.clone(),
            state_root: ctx.paths.state_root.clone(),
            personas: Vec::new(),
        },
        broker: ctx.broker_socket.clone(),
    }
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn tool_bin(key: &str, default: &str) -> PathBuf {
    env_path(key).unwrap_or_else(|| PathBuf::from(default))
}

fn is_skill_dir(p: &Path, skill: &str) -> bool {
    p.file_name().is_some_and(|n| n == skill)
        || p.parent()
            .and_then(|d| d.file_name())
            .is_some_and(|n| n == skill)
}

fn code_sweep_dir(roots: &[PathBuf]) -> Option<PathBuf> {
    env_path("HORCH_CODE_SWEEP_DIR").or_else(|| {
        find_dir(roots, |p| {
            is_skill_dir(p, "code-sweep") && p.join("reviewers").is_dir()
        })
    })
}

fn complexity_cli(horch: Option<&Path>, roots: &[PathBuf]) -> Option<PathBuf> {
    env_path("HORCH_COMPLEXITY_CLI")
        .or_else(|| super::analyser::shipped_cli(horch))
        .or_else(|| {
            find_dir(roots, |p| {
                is_skill_dir(p, "complexity-sweep") && p.join("code/cli/dist/index.js").is_file()
            })
            .map(|d| d.join("code/cli/dist/index.js"))
        })
}

fn gdcomplexity_cli(evidence_root: &Path) -> Option<PathBuf> {
    env_path("HORCH_GDCOMPLEXITY_CLI")
        .or_else(|| finish::complexity::write_gdcomplexity(evidence_root).ok())
}

pub(super) fn evidence_root(ctx: &RuntimeContext) -> PathBuf {
    ctx.paths
        .ledger_db
        .parent()
        .map(|p| p.join("evidence"))
        .unwrap_or_else(|| PathBuf::from("evidence"))
}

pub(super) fn codex_personas(ctx: &RuntimeContext) -> Vec<String> {
    let Ok(roster) = super::load_roster_unwarned(ctx, None) else {
        return Vec::new();
    };
    roster
        .names()
        .into_iter()
        .filter(|n| {
            roster
                .get(n)
                .is_some_and(|t| t.agent == horch_core::harness::HarnessKind::Codex)
        })
        .map(str::to_string)
        .collect()
}

fn local_marketplaces(data_root: &Path) -> Vec<PathBuf> {
    let lock = horch_core::skills::catalog::marketplace::Store::new(data_root).lock_path();
    let Ok(lock) = horch_core::skills::catalog::marketplace::Lockfile::read(&lock) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = Vec::new();
    for e in &lock.skills {
        let source = Path::new(&e.source);
        if !source.is_absolute() {
            continue;
        }
        if let Some(p) = source
            .ancestors()
            .find(|a| a.file_name().is_some_and(|n| n == "plugins"))
        {
            if !out.iter().any(|o| o == p) {
                out.push(p.to_path_buf());
            }
        }
    }
    out
}

fn find_dir(roots: &[PathBuf], want: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    roots.iter().find_map(|r| walk(r, 0, &want))
}

fn walk(dir: &Path, depth: usize, want: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    if depth > 10 {
        return None;
    }
    let subs = sorted_subdirs(dir)?;
    subs.iter()
        .find(|p| want(p))
        .cloned()
        .or_else(|| subs.into_iter().find_map(|p| walk(&p, depth + 1, want)))
}

fn sorted_subdirs(dir: &Path) -> Option<Vec<PathBuf>> {
    let mut subs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n == "node_modules" || n == ".git")
        })
        .collect();
    subs.sort();
    Some(subs)
}

pub fn done_cmd(
    ctx: &RuntimeContext,
    mut store: Store,
    summary: &str,
    unlanded: Option<&str>,
) -> Result<()> {
    let wid = worker_id(ctx)?;
    let in_pane = in_worker_pane(ctx);
    let budget = delivery::start_push_budget(delivery::done_push_budget(&ctx.settings.faults));
    if budget.is_some() && in_pane {
        eprintln!("{}", super::messaging::CLOSING);
    }
    let c = finish::complete(&mut store, &wid, summary, unlanded)?;
    let run = runs::get(store.conn(), &c.run_id)?;
    let woken = std::cell::Cell::new(c.already);
    let wake = || {
        if woken.replace(true) {
            return;
        }
        wake_after_done(ctx, &store, &run, &c);
    };
    output::println(&done_line(&c));
    if !in_pane {
        wake();
        return Ok(());
    }
    let done = super::messaging::done_then(ctx, summary, unlanded, &wake);
    wake();
    done
}

pub fn handoff_cmd(ctx: &RuntimeContext, mut store: Store, path: &Path) -> Result<()> {
    let wid = worker_id(ctx)?;
    let file = handoff_file(ctx, path)?;
    let in_pane = in_worker_pane(ctx);
    let budget = delivery::start_push_budget(delivery::done_push_budget(&ctx.settings.faults));
    if budget.is_some() && in_pane {
        eprintln!("{}", super::messaging::CLOSING);
    }
    let out = store.immediate(|tx| tasks::handoff(tx, &wid, &file))?;
    let run = runs::get(store.conn(), &out.task.run_id)?;
    let short = out.task.short();
    output::println(&format!(
        "{short} is handed off. It is queued first with its worktree. The next claim reads {file} first."
    ));
    let woken = std::cell::Cell::new(false);
    let wake = || {
        if !woken.replace(true) {
            super::taskledger_wake::drain_run(ctx, &store, &run, out.wake_id.as_deref());
        }
    };
    if !in_pane {
        wake();
        return Ok(());
    }
    let summary = format!("I handed off {short}. The handoff file is {file}.");
    let done = super::messaging::done_then(ctx, &summary, None, &wake);
    wake();
    done
}

fn handoff_file(ctx: &RuntimeContext, path: &Path) -> Result<String> {
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        ctx.paths.current_dir()?.join(path)
    };
    if !full.is_file() {
        bail!(
            "the handoff file {} does not exist; write it first",
            full.display()
        );
    }
    let full = full.canonicalize().unwrap_or(full);
    Ok(full.to_string_lossy().into_owned())
}

fn in_worker_pane(ctx: &RuntimeContext) -> bool {
    ctx.herdr.pane.is_some()
        && ctx
            .worker
            .as_ref()
            .is_some_and(|w| w.record_id.is_some() && w.role.is_some())
}

fn wake_after_done(ctx: &RuntimeContext, store: &Store, run: &Run, c: &finish::Completed) {
    if let Some((parent, Some(role))) = &c.reviews_in_for {
        tell_reviews_in(ctx, store, run, &c.task_id, parent, role);
    }
    if c.unlanded {
        wake_unlanded(ctx, store, run, c);
    }
    super::taskledger_wake::after_done(ctx, store, run);
}

fn done_line(c: &finish::Completed) -> String {
    let what = if c.unlanded {
        "parked as UNLANDED"
    } else {
        "done"
    };
    format!("{} {what}.", c.task)
}

fn tell_reviews_in(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    review_task_id: &str,
    parent: &str,
    role: &str,
) {
    if let Err(e) = hold_for_finish(store, review_task_id) {
        eprintln!("horch ledger: could not record the wait of {role}: {e:#}");
    }
    super::taskledger_wake::reviews_in(ctx, store, run, parent, role);
}

fn wake_unlanded(ctx: &RuntimeContext, store: &Store, run: &Run, c: &finish::Completed) {
    match tasks::dependents(store.conn(), &c.task_id) {
        Ok(waiting) => {
            super::taskledger_wake::stalled_dependents(ctx, store, run, &c.task, &waiting)
        }
        Err(e) => eprintln!(
            "horch ledger: could not read the tasks that wait on {}: {e:#}",
            c.task
        ),
    }
}

fn hold_for_finish(store: &Store, review_task_id: &str) -> Result<()> {
    let Some(parent) = tasks::get(store.conn(), review_task_id)?.parent_task_id else {
        return Ok(());
    };
    let Some(author) = tasks::get(store.conn(), &parent)?.current_worker_id else {
        return Ok(());
    };
    workers::hold_for_finish(store.conn(), &author)
}

pub fn is_ledger_worker(ctx: &RuntimeContext) -> bool {
    let Some(wid) = worker_id_opt(ctx) else {
        return false;
    };
    taskledger::open(ctx)
        .ok()
        .and_then(|s| workers::find(s.conn(), &wid).ok().flatten())
        .is_some_and(|w| {
            w.task_id.is_some() && (w.status == "done" || w.status().is_ok_and(|s| s.is_live()))
        })
}

pub(crate) fn add_ticket_skills(
    store: &Store,
    worker_id: &str,
    skills: &SkillResolution,
    plan: &mut ExecutionPlan,
) -> Result<()> {
    let have = &plan.launch.teammate;
    let wanted: Vec<String> = tasks::skills_to_claim(store.conn(), worker_id)?
        .into_iter()
        .filter(|s| !have.skills.contains(s) && !have.available_skills.contains(s))
        .collect();
    if wanted.is_empty() {
        return Ok(());
    }
    let mut teammate = have.clone();
    teammate.available_skills.extend(wanted);
    match skills.plan(&teammate) {
        Ok(activation) => {
            plan.execution.skills = activation.activated.clone();
            plan.skills = activation;
            plan.launch.teammate = teammate;
        }
        Err(e) => eprintln!(
            "horch spawn: NOTE: the ticket skills are not in the bundle of {}: {e:#}. The worker reads them with horch skills read.",
            teammate.name
        ),
    }
    Ok(())
}

pub struct ClaimDelivery {
    pub load_first: Vec<String>,
    pub load_first_failure: Option<String>,
    pub triggers: String,
}

impl ClaimDelivery {
    pub fn ticket_skills_only(c: &Claimed) -> ClaimDelivery {
        ClaimDelivery {
            load_first: c.task.skills.clone(),
            load_first_failure: None,
            triggers: String::new(),
        }
    }
}

fn claim_delivery(ctx: &RuntimeContext, c: &Claimed, persona: Option<&str>) -> ClaimDelivery {
    match graph_delivery(ctx, c, persona) {
        Ok(delivery) => delivery,
        Err(e) => {
            eprintln!("horch ledger claim: NOTE: the skill graph is not available: {e:#}");
            ClaimDelivery::ticket_skills_only(c)
        }
    }
}

fn graph_delivery(
    ctx: &RuntimeContext,
    c: &Claimed,
    persona: Option<&str>,
) -> Result<ClaimDelivery> {
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let roster = super::load_roster_unwarned(ctx, None)?;
    let inputs = Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Roster(&roster),
    )?;
    let facts = ctx.paths.project().ok().map(|dir| project_facts(&dir));
    let snapshot = c.ticket_snapshot.as_deref().unwrap_or_default();
    let searcher = Searcher::new(&inputs);
    let resolved = resolve_load_first_skills(
        &c.task.skills,
        &c.task.title,
        snapshot,
        persona,
        facts.as_ref(),
        &searcher,
    );
    let triggers = persona
        .map(|p| render_trigger_list(searcher.graph(), p))
        .unwrap_or_default();
    let (load_first, load_first_failure) = match resolved {
        Ok(skills) => (skills, None),
        Err(e) => (c.task.skills.clone(), Some(e.to_string())),
    };
    Ok(ClaimDelivery {
        load_first,
        load_first_failure,
        triggers,
    })
}

pub fn render_claim(c: &Claimed, delivery: &ClaimDelivery) -> String {
    let load_first = &delivery.load_first;
    let triggers = delivery.triggers.as_str();
    let t = &c.task;
    let mut out = format!(
        "Claimed {} (attempt {}): {}\n",
        t.short(),
        c.attempt,
        t.title
    );
    if let Some(path) = &c.handoff_path {
        out.push_str(&format!("PRIOR WORK: read {path} first\n"));
    }
    if !load_first.is_empty() {
        out.push_str(&format!(
            "LOAD FIRST: run horch skills read <id> for each of: {}. Do this before your first edit.\n",
            load_first.join(", ")
        ));
    }
    if let Some(reason) = &delivery.load_first_failure {
        out.push_str(&format!(
            "NOTE: {reason}. LOAD FIRST names only the skills of the ticket.\n"
        ));
    }
    if !triggers.is_empty() {
        out.push_str("Load a skill when its condition holds:\n");
        out.push_str(triggers);
    }
    render_ticket(c, &mut out);
    if let Some(p) = &t.phase {
        out.push_str(&format!("Phase: {p}.\n"));
    }
    if !c.own.is_empty() {
        out.push_str(&format!("Own: {}\n", c.own.join(", ")));
    }
    if !c.do_not_touch.is_empty() {
        out.push_str(&format!("Do not touch: {}\n", c.do_not_touch.join(", ")));
    }
    if t.is_review() {
        out.push_str("This is a review task. Write your findings file as the ticket says, then run: horch ledger done \"<summary>\"\n");
        return out;
    }
    render_workplace(c, &mut out);
    if let Some(from) = &c.reopened_from {
        out.push_str(&format!(
            "Reopened from unfinished past work:\n    {from}\nUse what you can of it. Read each earlier transcript in chunks first.\n"
        ));
    }
    render_prior(&c.prior, &mut out);
    out.push_str("Record milestones with: horch ledger progress \"<text>\"\n");
    out.push_str("When the work is complete, run: horch ledger finish\n");
    out
}

fn render_ticket(c: &Claimed, out: &mut String) {
    let file = c.task.task_file.as_deref().unwrap_or("-");
    let Some(snapshot) = &c.ticket_snapshot else {
        out.push_str(&format!(
            "Ticket: {file}. Read it in full and follow it exactly.\n"
        ));
        return;
    };
    let sha = c.task.ticket_sha.as_deref().unwrap_or("");
    if file == ONE_OFF_TICKET {
        out.push_str(&format!(
            "Task (one-off, no ticket file):\n-----\n{}\n-----\nThe text above is the whole task. Do it exactly.\n",
            snapshot.trim_end()
        ));
        return;
    }
    out.push_str(&format!(
        "Ticket snapshot (sha256 {}), as add-map queued it:\n-----\n{}\n-----\n",
        &sha[..sha.len().min(12)],
        snapshot.trim_end()
    ));
    out.push_str(&format!(
        "Ticket: {file}. The snapshot above is the ticket. Follow it exactly. The file can differ from it.\n"
    ));
    let facts = map::ticket_facts(snapshot);
    if facts.check != c.task.land_check || facts.check_none != c.task.check_none {
        out.push_str(&format!(
            "Check (changed by horch ledger set-check): {}\n",
            c.task.check_label()
        ));
    }
}

fn render_workplace(c: &Claimed, out: &mut String) {
    let t = &c.task;
    match (&c.worktree, t.uses_worktree()) {
        (Some(path), _) => {
            out.push_str(&format!(
                "Worktree: {path} (branch {}). It holds the earlier attempt's work. Work there.\n",
                c.worktree_branch.as_deref().unwrap_or("?")
            ));
            if let Some(landed) = &c.landed_commit {
                out.push_str(&format!(
                    "Its work already landed at {}. The finish steps left: {}. A new commit is checked, reviewed and landed again.\n",
                    &landed[..landed.len().min(12)],
                    if c.steps_after_land.is_empty() {
                        "none".to_string()
                    } else {
                        c.steps_after_land.join(", ")
                    }
                ));
            }
        }
        (None, true) if t.allows_no_worktree() => out.push_str(&format!(
            "A worktree is optional. Make one with horch ledger worktree new {} only when you commit files.\n",
            work_name(&t.title)
        )),
        (None, true) => out.push_str(&format!(
            "Make your worktree first: horch ledger worktree new {}\n",
            work_name(&t.title)
        )),
        (None, false) => out.push_str("Work in the shared checkout.\n"),
    }
}

fn render_prior(prior: &[tasks::PriorAttempt], out: &mut String) {
    if prior.is_empty() {
        return;
    }
    out.push_str("Earlier attempts, oldest first:\n");
    for p in prior {
        out.push_str(&format!(
            "  Attempt {} by {}: {}{}.\n    Summary: {}\n    Transcript: {}\n",
            p.attempt.unwrap_or(0),
            p.role.as_deref().unwrap_or(&p.worker_id),
            p.status,
            p.end_reason
                .as_deref()
                .map(|r| format!(" ({r})"))
                .unwrap_or_default(),
            p.summary.as_deref().unwrap_or("(none)"),
            p.transcript_path.as_deref().unwrap_or("(unknown)")
        ));
    }
    out.push_str(
        "Use what you can of the earlier work. Before you continue, read each earlier transcript in chunks to learn what went wrong.\n",
    );
}

pub fn slug(title: &str) -> String {
    let lower = title.to_ascii_lowercase();
    let words = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty() && runs::opaque_id(w).is_none());
    let mut s = String::new();
    for word in words {
        if s.is_empty() {
            s.extend(word.chars().take(40));
        } else if s.len() + 1 + word.len() <= 40 {
            s.push('-');
            s.push_str(word);
        } else {
            break;
        }
    }
    s
}

fn progress(ctx: &RuntimeContext, kind: EventKind, text: &str) -> Result<ExitCode> {
    worker_id(ctx)?;
    super::messaging::note_as(ctx, text, kind)
}

pub fn progress_from_worker(ctx: &RuntimeContext, kind: EventKind, text: &str) -> Result<bool> {
    let Some(wid) = worker_id_opt(ctx) else {
        return Ok(false);
    };
    let mut s = taskledger::open(ctx)?;
    if workers::find(s.conn(), &wid)?.is_none() {
        return Ok(false);
    }
    s.immediate(|tx| workers::progress(tx, &wid, ProgressSource::Agent, kind, text))?;
    Ok(true)
}

pub(crate) fn note_handoff_warning(ctx: &RuntimeContext) -> Option<String> {
    use horch_core::execution::records::SessionLedger;
    let record_id = ctx.worker.as_ref()?.record_id.as_deref()?;
    let ledger = SessionLedger::open_in(ctx).ok()?;
    let record = ledger.get(record_id).ok()?;
    if !record.execution_status().is_live() {
        return None;
    }
    let roster = super::load_roster_unwarned(ctx, None)
        .or_else(|_| horch_core::roster::Roster::builtin())
        .ok()?;
    let loc = horch_core::usage::Locations::from_context(ctx);
    let cache = super::context::cache_dir(ctx);
    let src = super::context::Sources {
        ctx,
        ledger: &ledger,
        roster: &roster,
        loc: &loc,
        cache_dir: &cache,
    };
    let workspace = ctx.herdr.workspace.as_ref().map(|w| w.to_string());
    let row = super::context::build_row(&src, record, workspace.as_deref());
    let file = super::context::record_handoff(ctx, &row.record);
    handoff_warning(row.state, &row.record.role, &file)
}

fn handoff_warning(
    state: horch_core::compaction::policy::RowState,
    role: &str,
    file: &Path,
) -> Option<String> {
    use horch_core::compaction::policy::RowState;
    (state == RowState::Handoff).then(|| {
        let file = file.display();
        format!(
            "NOTE: Context handoff: {role} is still over its threshold after 1 compaction. \
             Do not wait for a compaction. Write {file}, then run: horch ledger handoff {file}"
        )
    })
}

fn worker_cmd(ctx: &RuntimeContext, store: &mut Store, command: WorkerCommand) -> Result<ExitCode> {
    match command {
        WorkerCommand::New {
            persona,
            role,
            replaces,
            pane,
            run,
        } => new_worker(ctx, store, persona, role, replaces, pane, &run),
        WorkerCommand::Pid {
            worker,
            supervisor,
            agent,
        } => record_pids(store, &worker, supervisor, agent),
    }
}

fn new_worker(
    ctx: &RuntimeContext,
    store: &mut Store,
    persona: String,
    role: Option<String>,
    replaces: Option<String>,
    pane: Option<String>,
    run: &RunArg,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let id = store.immediate(|tx| {
        workers::insert(
            tx,
            &NewWorker {
                run_id: r.run_id.clone(),
                kind: Some(WorkerKind::Worker),
                persona,
                role,
                previous_worker_id: replaces,
                pane_id: pane,
                ..Default::default()
            },
        )
    })?;
    output::println(&id);
    Ok(ExitCode::SUCCESS)
}

fn record_pids(
    store: &mut Store,
    worker: &str,
    supervisor: Option<u32>,
    agent: Option<u32>,
) -> Result<ExitCode> {
    store.immediate(|tx| {
        if let Some(pid) = supervisor {
            workers::supervisor_started(tx, worker, pid, horch_core::procid::start_time(pid))?;
        }
        if let Some(pid) = agent {
            workers::agent_started(tx, worker, pid, horch_core::procid::start_time(pid))?;
        }
        Ok(ExitCode::SUCCESS)
    })
}

#[cfg(test)]
mod tests {
    use super::{
        absolute_ticket_if_missing, finish, handoff_warning, render_claim, tools, ClaimDelivery,
        ExitCode, Git, LedgerCommand, Run,
    };
    use clap::Subcommand;
    use horch_core::execution::plan::{plan_launch, MintedIds, PlanInputs};
    use horch_core::execution::{ExecutionPlan, SpawnRequest};
    use horch_core::roster::{ExecDecision, Roster};
    use horch_core::runtime::{MapEnv, RuntimeContext};
    use horch_core::skills::{harness_support, Bundle, SkillCatalog, SkillResolution};
    use horch_core::taskledger::model::{Actor, WorktreeMode};
    use horch_core::taskledger::runs::{self, NewRun};
    use horch_core::taskledger::stop;
    use horch_core::taskledger::tasks::{self, ClaimOutcome, Claimed, NewTask};
    use horch_core::taskledger::workers::{self, NewWorker};
    use horch_core::taskledger::Store;
    use std::path::Path;

    #[test]
    fn a_domain_reviewer_without_its_harness_is_down() {
        let dir = tempfile::tempdir().unwrap();
        let env = MapEnv::new(dir.path())
            .with("HOME", &dir.path().to_string_lossy())
            .with("PATH", &dir.path().to_string_lossy())
            .with("HORCH_CLAUDE_BIN", "no-such-claude");
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let down: Vec<String> = super::reviewers_down(&ctx)
            .into_iter()
            .map(|(persona, _)| persona)
            .collect();
        for persona in ["godot-code-reviewer", "rust-reviewer", "swift-reviewer"] {
            assert!(down.iter().any(|d| d == persona), "{persona}: {down:?}");
        }
    }

    #[test]
    fn trf_45_run_new_writes_the_orchestrator_harness() {
        use horch_core::execution::legacy::{LedgerRecordV1, KIND_ORCHESTRATOR};
        use horch_core::execution::store::ExecutionStore;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let env = |record: Option<&str>| {
            let mut env = MapEnv::new(&root)
                .with("HOME", &dir.path().to_string_lossy())
                .with(
                    "HORCH_STATE_DIR",
                    &dir.path().join("state").to_string_lossy(),
                )
                .with("HORCH_LEDGER_DB", &db.to_string_lossy())
                .with("HORCH_PROJECT_DIR", &root.to_string_lossy());
            if let Some(id) = record {
                env = env.with("HORCH_RECORD_ID", id);
            }
            RuntimeContext::from_env(&env).unwrap()
        };
        let ctx = env(Some("orch-1"));
        ExecutionStore::open_in(&ctx)
            .unwrap()
            .insert(LedgerRecordV1 {
                record_id: "orch-1".into(),
                agent: "codex".into(),
                model: "gpt-6.2-sol".into(),
                role: "orchestrator".into(),
                kind: KIND_ORCHESTRATOR.into(),
                ..LedgerRecordV1::default()
            })
            .unwrap();
        let mut store = Store::open(&db).unwrap();
        let run = |store: &mut Store, ctx: &RuntimeContext, slug: &str| {
            let new = NewRun {
                slug: slug.into(),
                workspace_id: Some("w1".into()),
                ..Default::default()
            };
            let r = super::insert_run(ctx, store, &root, &new, None).unwrap();
            let id = r.orchestrator_worker_id.unwrap();
            let w = workers::get(store.conn(), &id).unwrap();
            store
                .conn()
                .execute(
                    "UPDATE runs SET status = 'done' WHERE run_id = ?1",
                    [&r.run_id],
                )
                .unwrap();
            (w.harness, w.model)
        };
        let own = (Some("codex".to_string()), Some("gpt-6.2-sol".to_string()));
        assert_eq!(run(&mut store, &ctx, "a"), own);
        assert_eq!(run(&mut store, &env(None), "b"), own);
    }

    #[test]
    fn run_steps_prefer_steps_then_flag_then_env_then_light() {
        use super::run_steps;
        use horch_core::taskledger::model::{StepName, VerifyProfile};
        let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            run_steps(&words(&["check"]), None, Some("full")).unwrap(),
            vec![StepName::Check]
        );
        assert_eq!(
            run_steps(&[], Some(VerifyProfile::Minimal), Some("full")).unwrap(),
            VerifyProfile::Minimal.steps()
        );
        assert_eq!(
            run_steps(&[], None, Some("full")).unwrap(),
            VerifyProfile::Full.steps()
        );
        assert_eq!(
            run_steps(&[], None, Some(" ")).unwrap(),
            VerifyProfile::Light.steps()
        );
        assert_eq!(
            run_steps(&[], None, None).unwrap(),
            VerifyProfile::Light.steps()
        );
        let err = run_steps(&[], None, Some("strict")).unwrap_err();
        assert!(
            format!("{err:#}").contains("HORCH_VERIFY='strict'"),
            "{err:#}"
        );
    }

    fn claimed(
        dir: &Path,
        root: &Path,
        branch: Option<&str>,
        shape: impl FnOnce(&mut NewTask),
    ) -> (RuntimeContext, Store, Claimed) {
        let ctx = RuntimeContext::from_env(&MapEnv::new(dir).with("HOME", &dir.to_string_lossy()))
            .unwrap();
        let mut store = Store::open(&dir.join("ledger.sqlite3")).unwrap();
        let new_run = NewRun {
            slug: "r1".into(),
            run_branch: branch.map(str::to_string),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, root, &new_run))
            .unwrap();
        let mut task = NewTask::work("t", "tickets/t.md", "dev");
        shape(&mut task);
        store
            .immediate(|tx| tasks::add(tx, &run, &task, Actor::Orchestrator))
            .unwrap();
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "dev".into(),
            ..Default::default()
        };
        let worker = store.immediate(|tx| workers::insert(tx, &worker)).unwrap();
        let ClaimOutcome::Claimed(c) = store.immediate(|tx| tasks::claim(tx, &worker)).unwrap()
        else {
            panic!("the worker claims the task");
        };
        (ctx, store, *c)
    }

    fn project(dir: &Path, ticket: bool) -> std::path::PathBuf {
        let root = dir.join("project");
        std::fs::create_dir_all(root.join("tickets")).unwrap();
        if ticket {
            std::fs::write(root.join("tickets/t.md"), "# t\n").unwrap();
        }
        root.canonicalize().unwrap()
    }

    #[test]
    fn trf_37_a_claim_prints_prior_work_before_the_ticket_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (_ctx, _store, mut c) = claimed(dir.path(), &root, None, |t| {
            t.ticket_snapshot = Some("# t\n".into());
        });
        assert!(!render_claim(&c, &ClaimDelivery::ticket_skills_only(&c)).contains("PRIOR WORK"));
        c.handoff_path = Some("/w/ai_docs/handoffs/opus-1-whats-next.md".into());
        let out = render_claim(&c, &ClaimDelivery::ticket_skills_only(&c));
        let prior = out
            .find("PRIOR WORK: read /w/ai_docs/handoffs/opus-1-whats-next.md first\n")
            .expect("the PRIOR WORK line");
        assert!(prior < out.find("Ticket snapshot").unwrap(), "{out}");
    }

    #[test]
    fn trf_37_note_warns_once_only_in_the_handoff_state() {
        use horch_core::compaction::policy::RowState;
        let file = Path::new("/st/handoffs/w1/opus-1-whats-next.md");
        let line = handoff_warning(RowState::Handoff, "opus-1", file).expect("a warning");
        assert_eq!(line.lines().count(), 1, "{line}");
        assert!(
            line.contains("horch ledger handoff /st/handoffs/w1/opus-1-whats-next.md"),
            "{line}"
        );
        for s in RowState::ALL
            .into_iter()
            .filter(|s| *s != RowState::Handoff)
        {
            assert_eq!(handoff_warning(s, "opus-1", file), None, "{}", s.as_str());
        }
    }

    fn ticket_of(c: &Claimed) -> &str {
        c.task.task_file.as_deref().unwrap()
    }

    #[test]
    fn a_claim_keeps_the_ticket_path_when_the_project_root_has_no_such_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, store, mut c) = claimed(dir.path(), &root, Some("fleet/r1"), |_| {});
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(ticket_of(&c), "tickets/t.md");
    }

    #[test]
    fn a_claim_whose_run_is_gone_keeps_the_ticket_path() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (ctx, store, mut c) = claimed(dir.path(), &root, Some("fleet/r1"), |_| {});
        c.task.run_id = "no-such-run".into();
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(ticket_of(&c), "tickets/t.md");
    }

    #[test]
    fn a_shared_task_without_a_worktree_keeps_its_relative_ticket_path() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (ctx, store, mut c) = claimed(dir.path(), &root, Some("fleet/r1"), |t| {
            t.worktree_mode = WorktreeMode::Shared
        });
        assert!(c.worktree.is_none());
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(ticket_of(&c), "tickets/t.md");
    }

    #[test]
    fn a_claim_with_a_worktree_names_the_ticket_by_the_root_only_when_the_worktree_lacks_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let with = dir.path().join("with");
        std::fs::create_dir_all(with.join("tickets")).unwrap();
        std::fs::write(with.join("tickets/t.md"), "# t\n").unwrap();
        let without = dir.path().join("without");
        std::fs::create_dir_all(&without).unwrap();

        let (ctx, store, mut c) = claimed(dir.path(), &root, Some("fleet/r1"), |_| {});
        c.worktree = Some(with.to_string_lossy().into_owned());
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(ticket_of(&c), "tickets/t.md");

        c.worktree = Some(without.to_string_lossy().into_owned());
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(
            Path::new(ticket_of(&c)),
            root.join("tickets/t.md"),
            "the claim names the ticket in the project root"
        );

        let other = tempfile::tempdir().unwrap();
        let (ctx, store, mut shared) = claimed(other.path(), &root, Some("fleet/r1"), |t| {
            t.worktree_mode = WorktreeMode::Shared
        });
        shared.worktree = Some(without.to_string_lossy().into_owned());
        absolute_ticket_if_missing(&ctx, &store, &mut shared);
        assert_eq!(Path::new(ticket_of(&shared)), root.join("tickets/t.md"));
    }

    #[test]
    fn a_run_without_a_branch_keeps_the_relative_ticket_path_and_one_with_a_branch_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (ctx, store, mut c) = claimed(dir.path(), &root, None, |_| {});
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(ticket_of(&c), "tickets/t.md", "no branch to cut from");

        let other = tempfile::tempdir().unwrap();
        let (ctx, store, mut c) = claimed(other.path(), &root, Some("fleet/r1"), |_| {});
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(Path::new(ticket_of(&c)), root.join("tickets/t.md"));
    }

    #[test]
    fn trf_16_run_new_check_sets_the_run_default_check() {
        use clap::Parser;
        #[derive(Parser)]
        struct Cli {
            #[command(flatten)]
            a: super::NewRunArgs,
        }
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let ctx = RuntimeContext::from_env(
            &MapEnv::new(dir.path()).with("HOME", &dir.path().to_string_lossy()),
        )
        .unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        for (slug, check, want) in [
            ("r1", Some("cargo test"), Some("cargo test")),
            ("r2", Some(" "), None),
            ("r3", None, None),
        ] {
            let mut argv = vec!["run-new", slug];
            if let Some(c) = check {
                argv.extend(["--check", c]);
            }
            let a = Cli::try_parse_from(argv).unwrap().a;
            super::new_run_cmd(&ctx, &mut store, &root, a).unwrap();
            let run = runs::of_project(store.conn(), &root)
                .unwrap()
                .into_iter()
                .find(|r| r.slug == slug)
                .unwrap();
            let got =
                horch_core::taskledger::finish::default_check(store.conn(), &run.run_id).unwrap();
            assert_eq!(got.as_deref(), want, "{slug}");
        }
    }

    #[test]
    fn grs_14_stack_check_hint_names_the_rust_check_in_a_cargo_project() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(super::stack_check_hint(dir.path()), None);
        std::fs::write(dir.path().join("Cargo.toml"), "").unwrap();
        let hint = super::stack_check_hint(dir.path()).unwrap();
        assert!(
            hint.contains("--check 'cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings'"),
            "{hint}"
        );
    }

    const CLAIMS: &[&str] = &[
        "add",
        "add-map",
        "cancel",
        "fallback",
        "hold",
        "reap",
        "refresh",
        "reopen",
        "requeue",
        "run claim",
        "run close",
        "run gate",
        "set-check",
        "stop",
        "task",
        "unblock",
        "waive",
        "worker new",
    ];

    const WRITES_WITHOUT_A_CLAIM: &[&str] = &[
        "claim",
        "commit",
        "dismiss",
        "done",
        "finish",
        "gc",
        "handoff",
        "import",
        "legacy add",
        "legacy assign",
        "legacy done",
        "legacy note",
        "legacy resume",
        "legacy set-session",
        "note",
        "pr-note",
        "progress",
        "rebase-abort",
        "rebase-continue",
        "run new",
        "step",
        "unfinished",
        "watch",
        "worker pid",
        "worktree drop",
        "worktree new",
        "worktree scratch",
    ];

    const READS: &[&str] = &[
        "complexity",
        "events",
        "legacy get",
        "legacy has-session",
        "legacy list",
        "legacy path",
        "path",
        "plan-workers",
        "run list",
        "run notices",
        "show",
        "status",
        "steps",
    ];

    fn leaves(command: &clap::Command, above: &str) -> Vec<String> {
        let below = command.get_subcommands().flat_map(|c| {
            let name = format!("{above} {}", c.get_name());
            let name = name.trim().to_string();
            if c.has_subcommands() {
                leaves(c, &name)
            } else {
                vec![name]
            }
        });
        below.collect()
    }

    #[test]
    fn rb_f03_every_ledger_command_says_whether_it_writes_and_claims() {
        let ledger = LedgerCommand::augment_subcommands(clap::Command::new("ledger"));
        let mut commands = leaves(&ledger, "");
        commands.sort();
        let mut listed = [CLAIMS, WRITES_WITHOUT_A_CLAIM, READS].concat();
        listed.sort();
        assert_eq!(
            commands, listed,
            "put a new ledger command in 1 of the 3 lists. A command that changes a run \
             resolves it with run_to_change and goes in CLAIMS"
        );
    }

    fn takes_check(cmd: &clap::Command) -> bool {
        cmd.get_arguments().any(|a| a.get_long() == Some("check"))
            || cmd.get_subcommands().any(takes_check)
    }

    #[test]
    fn no_allowed_ledger_subcommand_takes_a_check_command() {
        let roster = Roster::builtin().unwrap();
        let ledger = LedgerCommand::augment_subcommands(clap::Command::new("ledger"));
        let tokens = |pattern: &str| -> Vec<String> {
            pattern
                .split(',')
                .map(|t| t.trim().trim_matches('"').to_string())
                .collect()
        };
        let allowed = |sub: &str| {
            let argv = ["horch", "ledger", sub];
            let matching: Vec<ExecDecision> = roster
                .exec_rules()
                .iter()
                .filter(|r| {
                    let p = tokens(&r.pattern);
                    p.len() <= argv.len() && p.iter().zip(argv).all(|(t, a)| t == a)
                })
                .map(|r| r.decision)
                .collect();
            !matching.is_empty() && !matching.contains(&ExecDecision::Forbidden)
        };
        let with_check: Vec<&str> = ledger
            .get_subcommands()
            .filter(|c| takes_check(c))
            .map(|c| c.get_name())
            .collect();
        assert!(with_check.contains(&"add"), "{with_check:?}");
        assert!(with_check.contains(&"reopen"), "{with_check:?}");
        for sub in &with_check {
            assert!(
                !allowed(sub),
                "'horch ledger {sub}' takes --check and is allowed"
            );
        }
        for rule in roster.exec_rules() {
            let p = tokens(&rule.pattern);
            if p.len() > 2 && p[..2] == ["horch", "ledger"] {
                assert!(
                    ledger.find_subcommand(&p[2]).is_some(),
                    "the rule {:?} names no ledger subcommand",
                    rule.pattern
                );
            }
        }
    }

    fn git_in(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn gated_world(dir: &Path, state: &str) -> (finish::Tools, Store, Run) {
        let root = dir.join("repo");
        std::fs::create_dir(&root).unwrap();
        git_in(&root, &["init", "-q", "-b", "main"]);
        std::fs::write(root.join("a"), "a").unwrap();
        git_in(&root, &["add", "a"]);
        git_in(&root, &["commit", "-qm", "a"]);
        git_in(&root, &["checkout", "-q", "-b", "fleet/r1"]);
        std::fs::write(root.join("b"), "b").unwrap();
        git_in(&root, &["add", "b"]);
        git_in(&root, &["commit", "-qm", "b"]);
        git_in(&root, &["checkout", "-q", "main"]);
        let gh = dir.join("gh");
        std::fs::write(
            &gh,
            format!("#!/bin/sh\necho \"$*\" >> \"$0.args\"\necho '{{\"state\":\"{state}\"}}'\n"),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let _ = std::process::Command::new(&gh).output();
        let ctx = RuntimeContext::from_env(&MapEnv::new(dir).with("HOME", &dir.to_string_lossy()))
            .unwrap();
        let mut t = tools(&ctx);
        t.git = Git::new("git");
        t.gh = gh;
        t.evidence_root = dir.join("evidence");
        let mut store = Store::open(&dir.join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                let r = runs::create(
                    tx,
                    &root,
                    &NewRun {
                        slug: "r1".into(),
                        base_branch: Some("main".into()),
                        run_branch: Some("fleet/r1".into()),
                        remote: Some("origin".into()),
                        ..Default::default()
                    },
                )?;
                runs::set_pr(tx, &r.run_id, 7, "https://example.invalid/pull/7")?;
                runs::get(tx, &r.run_id)
            })
            .unwrap();
        (t, store, run)
    }

    fn status_of(store: &Store, run: &Run) -> String {
        runs::get(store.conn(), &run.run_id).unwrap().status
    }

    #[test]
    fn trf_19_run_gate_command_records_a_gate_and_exits_by_its_result() {
        let dir = tempfile::tempdir().unwrap();
        let (t, mut store, run) = gated_world(dir.path(), "MERGED");
        let err = super::gate_cmd(&t, &mut store, &run, None).unwrap_err();
        assert!(err.to_string().contains("has no check"), "{err}");
        finish::set_default_check(store.conn(), &run.run_id, "test -f b").unwrap();
        let code = super::gate_cmd(&t, &mut store, &run, None).unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        let code = super::gate_cmd(&t, &mut store, &run, Some("exit 4")).unwrap();
        assert_eq!(code, ExitCode::FAILURE);
        let rows: String = store
            .conn()
            .query_row(
                "SELECT group_concat(command || '=' || exit_code, ';') FROM
                    (SELECT command, exit_code FROM run_gates ORDER BY gate_id)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, "test -f b=0;exit 4=4");
    }

    #[test]
    fn trf_20_run_close_asks_gh_and_refuses_an_open_pr() {
        let dir = tempfile::tempdir().unwrap();
        let (t, mut store, run) = gated_world(dir.path(), "OPEN");
        let err = super::close_run_cmd(&t, &mut store, &run, None, None, &no_stops()).unwrap_err();
        assert!(err.to_string().contains("no gate on its tip"), "{err}");
        assert_eq!(
            super::gate_cmd(&t, &mut store, &run, Some("true")).unwrap(),
            ExitCode::SUCCESS
        );
        let err = super::close_run_cmd(&t, &mut store, &run, None, None, &no_stops()).unwrap_err();
        assert!(
            err.to_string().contains("PR #7 is open, not merged"),
            "{err}"
        );
        let args = std::fs::read_to_string(dir.path().join("gh.args")).unwrap();
        assert!(args.contains("pr view 7 --json state"), "{args}");
        assert_eq!(status_of(&store, &run), "active");

        let code = super::close_run_cmd(
            &t,
            &mut store,
            &run,
            None,
            Some("not wanted".into()),
            &no_stops(),
        );
        assert_eq!(code.unwrap(), ExitCode::SUCCESS);
        assert_eq!(status_of(&store, &run), "done");
    }

    #[test]
    fn trf_20_run_close_passes_with_a_merged_pr_and_without_gh() {
        let dir = tempfile::tempdir().unwrap();
        let (t, mut store, run) = gated_world(dir.path(), "MERGED");
        super::gate_cmd(&t, &mut store, &run, Some("true")).unwrap();
        super::close_run_cmd(&t, &mut store, &run, None, None, &no_stops()).unwrap();
        assert_eq!(status_of(&store, &run), "done");

        let dir = tempfile::tempdir().unwrap();
        let (mut t, mut store, run) = gated_world(dir.path(), "OPEN");
        t.gh = dir.path().join("no-such-gh");
        super::gate_cmd(&t, &mut store, &run, Some("true")).unwrap();
        let pr = finish::pr::pr_check(&t.gh, &t.git, &run).unwrap();
        assert!(
            matches!(&pr, runs::PrCheck::NotApplicable(w) if w.contains("gh is not installed")),
            "{pr:?}"
        );
        super::close_run_cmd(&t, &mut store, &run, None, None, &no_stops()).unwrap();
        assert_eq!(status_of(&store, &run), "done");
    }

    #[derive(Default)]
    struct FakeProcs {
        gone: std::cell::RefCell<Vec<u32>>,
        sent: std::cell::RefCell<Vec<(u32, horch_core::procid::Stop)>>,
    }

    impl stop::Processes for FakeProcs {
        fn is_same(&self, pid: u32, started: u64) -> bool {
            started == 7 && !self.gone.borrow().contains(&pid)
        }
        fn exists(&self, pid: u32) -> bool {
            !self.gone.borrow().contains(&pid)
        }
        fn stop_same(&self, pid: u32, started: u64, how: horch_core::procid::Stop) -> bool {
            if !self.is_same(pid, started) {
                return false;
            }
            self.sent.borrow_mut().push((pid, how));
            self.gone.borrow_mut().push(pid);
            true
        }
    }

    struct Nothing;

    impl stop::Processes for Nothing {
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

    impl stop::Panes for Nothing {
        fn exists(&self, _: &str) -> bool {
            false
        }
        fn close(&self, _: &str) -> anyhow::Result<()> {
            Ok(())
        }
    }

    fn fast() -> stop::StopOptions {
        stop::StopOptions {
            grace: std::time::Duration::from_millis(30),
            poll: std::time::Duration::from_millis(5),
            ..Default::default()
        }
    }

    fn no_stops() -> super::Stopper<'static> {
        super::Stopper {
            panes: &Nothing,
            procs: &Nothing,
            opts: fast(),
        }
    }

    fn stopper(procs: &FakeProcs) -> super::Stopper<'_> {
        super::Stopper {
            panes: &Nothing,
            procs,
            opts: fast(),
        }
    }

    fn running(dir: &Path) -> (RuntimeContext, Store, Run, Claimed) {
        let root = dir.join("project");
        std::fs::create_dir_all(&root).unwrap();
        let (ctx, store, c) = claimed(dir, &root, None, |_| {});
        store
            .conn()
            .execute(
                "UPDATE workers SET agent_pid = 4000, agent_started = 7,
                    supervisor_pid = 4001, supervisor_started = 7",
                [],
            )
            .unwrap();
        let run = runs::get(store.conn(), &c.task.run_id).unwrap();
        (ctx, store, run, c)
    }

    fn requeues(store: &Store) -> i64 {
        store
            .conn()
            .query_row(
                "SELECT count(*) FROM events WHERE kind = 'requeued'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn term_to_both() -> Vec<(u32, horch_core::procid::Stop)> {
        use horch_core::procid::Stop;
        vec![(4000, Stop::Term), (4001, Stop::Term)]
    }

    #[test]
    fn trf_36_cancel_signals_the_recorded_pids_and_writes_no_requeue() {
        let dir = tempfile::tempdir().unwrap();
        let (_ctx, mut store, run, c) = running(dir.path());
        let procs = FakeProcs::default();
        let t = super::cancel_and_stop(
            &mut store,
            &run,
            &c.task.short(),
            "not wanted",
            &stopper(&procs),
        )
        .unwrap();
        assert_eq!(*procs.sent.borrow(), term_to_both());
        assert_eq!(t.status, "cancelled");
        assert_eq!(
            tasks::get(store.conn(), &t.task_id).unwrap().status,
            "cancelled"
        );
        assert_eq!(requeues(&store), 0);
    }

    #[test]
    fn trf_36_run_close_abandon_signals_the_recorded_pids() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut store, run, c) = running(dir.path());
        let procs = FakeProcs::default();
        let code = super::close_run_cmd(
            &tools(&ctx),
            &mut store,
            &run,
            Some("gave up"),
            None,
            &stopper(&procs),
        )
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(*procs.sent.borrow(), term_to_both());
        assert_eq!(status_of(&store, &run), "abandoned");
        assert_eq!(
            tasks::get(store.conn(), &c.task.task_id).unwrap().status,
            "cancelled"
        );
        assert_eq!(requeues(&store), 0);
    }

    fn task_world(dir: &Path, root: &Path, workspace: Option<&str>) -> (RuntimeContext, Store) {
        let mut env = MapEnv::new(root)
            .with("HOME", &dir.to_string_lossy())
            .with("HORCH_PROJECT_DIR", root.to_str().unwrap());
        if let Some(ws) = workspace {
            env = env.with("HORCH_WORKSPACE_ID", ws);
        }
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let store = Store::open(&dir.join("ledger.sqlite3")).unwrap();
        (ctx, store)
    }

    fn task_args(title: &str, file: Option<&Path>, check: Option<&str>) -> super::TaskArgs {
        super::TaskArgs {
            title: title.into(),
            persona: "opus".into(),
            file: file.map(Path::to_path_buf),
            check: check.map(str::to_string),
            skills: Vec::new(),
        }
    }

    #[test]
    fn task_takes_skills_from_the_flag_or_the_ticket_and_refuses_an_unknown_id() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let ticket = root.join("tickets/s.md");
        std::fs::write(&ticket, "# s\n\n**Skills:** `tdd`\n").unwrap();
        let mut queue = |file: Option<&Path>, skills: &[&str]| {
            let mut args = task_args("s", file, Some("true"));
            args.skills = skills.iter().map(|s| s.to_string()).collect();
            super::task_cmd(&ctx, &mut store, args)
        };
        queue(None, &["trace"]).unwrap();
        queue(Some(&ticket), &[]).unwrap();
        queue(Some(&ticket), &["check"]).unwrap();
        let err = queue(None, &["no-such-skill"]).unwrap_err().to_string();
        assert!(err.contains("'no-such-skill'"), "{err}");
        let run = runs::active_solo(store.conn(), &root, "w7")
            .unwrap()
            .unwrap();
        let skills: Vec<Vec<String>> = tasks::of_run(store.conn(), &run.run_id)
            .unwrap()
            .into_iter()
            .map(|t| t.skills)
            .collect();
        assert_eq!(skills, [["trace"], ["tdd"], ["check"]]);
    }

    fn sonnet_plan(skills: &SkillResolution) -> ExecutionPlan {
        let mut req = SpawnRequest::worker(Some("sonnet".parse().unwrap()), "claim");
        req.pinned = true;
        plan_launch(
            &req,
            &PlanInputs {
                roster: &Roster::builtin().unwrap(),
                skills,
                gate: None,
                existing: None,
                now: horch_core::clock::now(),
                ids: &MintedIds {
                    execution: "e1".parse().unwrap(),
                    session: "s1".parse().unwrap(),
                },
                project: Path::new("/work/alpha"),
            },
        )
        .unwrap()
    }

    fn queued_worker(dir: &Path, root: &Path, skills: &[&str]) -> (Store, String) {
        let (_ctx, mut store) = task_world(dir, root, None);
        let new_run = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, root, &new_run))
            .unwrap();
        let mut task = NewTask::work("t", "tickets/t.md", "sonnet");
        task.skills = skills.iter().map(|s| s.to_string()).collect();
        store
            .immediate(|tx| tasks::add(tx, &run, &task, Actor::Orchestrator))
            .unwrap();
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "sonnet".into(),
            ..Default::default()
        };
        let worker = store.immediate(|tx| workers::insert(tx, &worker)).unwrap();
        (store, worker)
    }

    #[test]
    fn the_bundle_holds_a_ticket_skill_that_the_persona_lacks() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (store, worker) = queued_worker(dir.path(), &root, &["godot-build-verify", "tdd"]);
        let skills = SkillResolution::read(
            SkillCatalog::bundled().unwrap(),
            None,
            None,
            harness_support,
        )
        .unwrap();
        let mut plan = sonnet_plan(&skills);
        assert!(!plan.skills.activated_ids().contains(&"godot-build-verify"));
        super::add_ticket_skills(&store, &worker, &skills, &mut plan).unwrap();
        assert!(plan.skills.activated_ids().contains(&"godot-build-verify"));
        assert_eq!(plan.execution.skills, plan.skills.activated);
        let bundle = Bundle::install(&dir.path().join("state"), &plan.launch.teammate)
            .unwrap()
            .unwrap();
        for skill in ["godot-build-verify", "tdd"] {
            let file = bundle.skills_dir().join(skill).join("SKILL.md");
            assert!(file.is_file(), "{}", file.display());
        }
    }

    #[test]
    fn a_teammate_that_loads_no_skills_still_spawns_without_the_ticket_skills() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (store, worker) = queued_worker(dir.path(), &root, &["tdd"]);
        let skills = SkillResolution::read(
            SkillCatalog::bundled().unwrap(),
            None,
            None,
            harness_support,
        )
        .unwrap();
        let mut plan = sonnet_plan(&skills);
        plan.launch.teammate.skills.clear();
        plan.launch.teammate.available_skills.clear();
        plan.launch.teammate.disable_skills = true;
        let before = plan.clone();
        super::add_ticket_skills(&store, &worker, &skills, &mut plan).unwrap();
        assert_eq!(plan, before);
    }

    #[test]
    fn trf_42_task_creates_the_solo_run_once_and_queues_each_task_in_it() {
        use horch_core::taskledger::model::VerifyProfile;
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        super::task_cmd(
            &ctx,
            &mut store,
            task_args("fix a typo", None, Some("true")),
        )
        .unwrap();
        super::task_cmd(&ctx, &mut store, task_args("bump a dep", None, None)).unwrap();
        let all = runs::of_project(store.conn(), &root).unwrap();
        assert_eq!(all.len(), 1, "1 solo run: {all:?}");
        let run = &all[0];
        assert_eq!(run.slug, "solo-fix-a-typo");
        assert_eq!(run.workspace_id.as_deref(), Some("w7"));
        assert_eq!(run.steps().unwrap(), VerifyProfile::Minimal.steps());
        let queued = tasks::of_run(store.conn(), &run.run_id).unwrap();
        let titles: Vec<&str> = queued.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["fix a typo", "bump a dep"]);
        let first = &queued[0];
        assert_eq!(first.claimable_by.as_deref(), Some("opus"));
        assert_eq!(first.land_check.as_deref(), Some("true"));
        assert_eq!(first.task_file.as_deref(), Some(super::ONE_OFF_TICKET));
        assert_eq!(first.ticket_snapshot.as_deref(), Some("# fix a typo\n"));
        assert_eq!(
            super::spawn_line("opus", run),
            "Run next: horch spawn opus --run solo-fix-a-typo"
        );
    }

    #[test]
    fn trf_42_task_with_a_file_takes_the_tickets_check() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        std::fs::write(
            root.join("tickets/t.md"),
            "# t\n\n**Check:** `cargo test`\n",
        )
        .unwrap();
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let file = root.join("tickets/t.md");
        super::task_cmd(&ctx, &mut store, task_args("t", Some(&file), None)).unwrap();
        let run = runs::active_solo(store.conn(), &root, "w7")
            .unwrap()
            .unwrap();
        let t = &tasks::of_run(store.conn(), &run.run_id).unwrap()[0];
        assert_eq!(t.task_file.as_deref(), Some("tickets/t.md"));
        assert_eq!(t.land_check.as_deref(), Some("cargo test"));
        assert_eq!(t.ticket_snapshot, None);
    }

    fn new_run_args(slug: &str) -> super::NewRunArgs {
        #[derive(clap::Parser)]
        struct P {
            #[command(flatten)]
            a: super::NewRunArgs,
        }
        <P as clap::Parser>::parse_from(["run-new", slug]).a
    }

    #[test]
    fn trf_34_run_new_refuses_a_2nd_active_run_in_a_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        super::new_run_cmd(&ctx, &mut store, &root, new_run_args("plan")).unwrap();
        let err = super::new_run_cmd(&ctx, &mut store, &root, new_run_args("next"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("active run plan"), "{err}");
        assert!(err.contains("horch ledger run close --run plan"), "{err}");
        assert!(err.contains("another workspace"), "{err}");
        let slugs: Vec<String> = runs::of_project(store.conn(), &root)
            .unwrap()
            .into_iter()
            .map(|r| r.slug)
            .collect();
        assert_eq!(slugs, ["plan"]);
        let (other, mut store) = task_world(dir.path(), &root, Some("w8"));
        super::new_run_cmd(&other, &mut store, &root, new_run_args("next")).unwrap();
    }

    fn parsed_run_args(argv: &[&str]) -> Result<super::NewRunArgs, clap::Error> {
        #[derive(clap::Parser)]
        struct P {
            #[command(flatten)]
            a: super::NewRunArgs,
        }
        <P as clap::Parser>::try_parse_from(argv).map(|p| p.a)
    }

    fn repo_with_origin(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
        let root = git_project(dir);
        let bare = dir.join("origin.git");
        git_in(dir, &["init", "-q", "--bare", bare.to_str().unwrap()]);
        git_in(&root, &["remote", "add", "origin", bare.to_str().unwrap()]);
        (root, bare)
    }

    fn new_run_in(dir: &Path, root: &Path, ws: &str, argv: &[&str]) -> anyhow::Result<Run> {
        let (ctx, mut store) = task_world(dir, root, Some(ws));
        let mut full = vec!["run-new"];
        full.extend_from_slice(argv);
        super::new_run_cmd(&ctx, &mut store, root, parsed_run_args(&full).unwrap())?;
        Ok(runs::of_project(store.conn(), root)?
            .into_iter()
            .find(|r| r.slug == argv[0])
            .unwrap())
    }

    #[test]
    fn fu_a08_no_push_stores_no_remote_drops_pr_and_pushes_nothing() {
        use horch_core::taskledger::model::{StepName, VerifyProfile};
        let dir = tempfile::tempdir().unwrap();
        let (root, bare) = repo_with_origin(dir.path());
        for (n, p) in ["full", "light", "minimal"].into_iter().enumerate() {
            let slug = format!("local-{p}");
            let ws = format!("w{n}");
            let run =
                new_run_in(dir.path(), &root, &ws, &[&slug, "--no-push", "--verify", p]).unwrap();
            assert_eq!(run.remote, None, "{p}");
            let want: Vec<StepName> = p
                .parse::<VerifyProfile>()
                .unwrap()
                .steps()
                .into_iter()
                .filter(|s| *s != StepName::Pr)
                .collect();
            assert_eq!(run.steps().unwrap(), want, "{p}");
        }
        assert_eq!(git_in(&bare, &["for-each-ref"]), "");
    }

    #[test]
    fn fu_a08_no_push_conflicts_with_remote_and_refuses_pr_in_steps() {
        let err = parsed_run_args(&["run-new", "r", "--no-push", "--remote", "origin"])
            .err()
            .unwrap();
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
        let dir = tempfile::tempdir().unwrap();
        let (root, _bare) = repo_with_origin(dir.path());
        let err = new_run_in(
            dir.path(),
            &root,
            "w1",
            &["r", "--no-push", "--steps", "check,land,pr"],
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("--no-push"), "{err}");
        assert!(err.contains("pr"), "{err}");
        assert!(
            runs::of_project(task_world(dir.path(), &root, None).1.conn(), &root)
                .unwrap()
                .is_empty()
        );
        let run = new_run_in(
            dir.path(),
            &root,
            "w1",
            &["r", "--no-push", "--steps", "check,land"],
        )
        .unwrap();
        assert_eq!(run.finish_steps, ["check", "land"]);
    }

    #[test]
    fn fu_a09_run_new_refuses_a_remote_that_is_not_configured() {
        let dir = tempfile::tempdir().unwrap();
        let (root, bare) = repo_with_origin(dir.path());
        for (n, x) in [
            bare.to_str().unwrap(),
            "https://example.com/x.git",
            "upstream",
        ]
        .into_iter()
        .enumerate()
        {
            let err = new_run_in(dir.path(), &root, &format!("w{n}"), &["r", "--remote", x])
                .unwrap_err()
                .to_string();
            assert!(err.contains("git remote add <name> <url>"), "{x}: {err}");
            assert!(err.contains(x), "{x}: {err}");
        }
        let run = new_run_in(dir.path(), &root, "w9", &["r", "--remote", "origin"]).unwrap();
        assert_eq!(run.remote.as_deref(), Some("origin"));
    }

    #[test]
    fn trf_34_run_new_ignores_solo_and_workspaceless_runs() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (outside, mut store) = task_world(dir.path(), &root, None);
        super::new_run_cmd(&outside, &mut store, &root, new_run_args("loose")).unwrap();
        super::new_run_cmd(&outside, &mut store, &root, new_run_args("loose2")).unwrap();
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        super::task_cmd(&ctx, &mut store, task_args("t", None, None)).unwrap();
        super::new_run_cmd(&ctx, &mut store, &root, new_run_args("plan")).unwrap();
        super::task_cmd(&ctx, &mut store, task_args("t2", None, None)).unwrap();
        assert_eq!(runs::of_project(store.conn(), &root).unwrap().len(), 4);
    }

    #[test]
    fn trf_42_task_outside_a_workspace_queues_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, mut store) = task_world(dir.path(), &root, None);
        let err = super::task_cmd(&ctx, &mut store, task_args("t", None, None)).unwrap_err();
        assert!(format!("{err:#}").contains("herdr workspace"), "{err:#}");
        assert!(runs::of_project(store.conn(), &root).unwrap().is_empty());
    }

    fn land_one_off(
        dir: &Path,
        ctx: &RuntimeContext,
        store: &mut Store,
        root: &Path,
    ) -> (finish::Outcome, finish::Outcome) {
        use horch_core::taskledger::model::StepName;
        let run = runs::active_solo(store.conn(), root, "w7")
            .unwrap()
            .unwrap();
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "opus".into(),
            ..Default::default()
        };
        let worker = store.immediate(|tx| workers::insert(tx, &worker)).unwrap();
        let ClaimOutcome::Claimed(c) = store.immediate(|tx| tasks::claim(tx, &worker)).unwrap()
        else {
            panic!("the worker claims the one-off");
        };
        let worker = workers::get(store.conn(), &worker).unwrap();
        let mut t = tools(ctx);
        t.git = Git::new("git");
        t.evidence_root = dir.join("evidence");
        let evidence_dir = dir.join("evidence").join(&c.task.task_id);
        std::fs::create_dir_all(&evidence_dir).unwrap();
        let cx = finish::Ctx {
            tools: &t,
            run: &run,
            task: &c.task,
            worker: &worker,
            worktree: None,
            dir: root.to_path_buf(),
            root: root.to_path_buf(),
            evidence_dir,
            seq: 1,
            default_check: None,
        };
        let check = finish::land::check(&cx, StepName::Check).unwrap();
        let land = finish::land::land(store, &cx).unwrap();
        (check, land)
    }

    #[test]
    fn trf_42_a_one_off_with_check_none_lands() {
        use horch_core::taskledger::model::StepStatus;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir(&root).unwrap();
        git_in(&root, &["init", "-q", "-b", "main"]);
        std::fs::write(root.join("a"), "a").unwrap();
        git_in(&root, &["add", "a"]);
        git_in(&root, &["commit", "-qm", "a"]);
        let root = root.canonicalize().unwrap();
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        super::task_cmd(&ctx, &mut store, task_args("no check", None, None)).unwrap();
        super::task_cmd(&ctx, &mut store, task_args("tidy", None, Some(" none "))).unwrap();
        let run = runs::active_solo(store.conn(), &root, "w7")
            .unwrap()
            .unwrap();
        let queued = tasks::of_run(store.conn(), &run.run_id).unwrap();
        assert!(!queued[0].check_none);
        assert!(queued[1].check_none, "--check none sets check_none");
        assert_eq!(queued[1].land_check, None, "none is not a command");
        git_in(&root, &["checkout", "-q", "fleet/no-check"]);

        let (check, land) = land_one_off(dir.path(), &ctx, &mut store, &root);
        assert_eq!(check.status, StepStatus::Failed, "no check: {check:?}");
        assert_eq!(land.status, StepStatus::Failed, "no check: {land:?}");

        let (check, land) = land_one_off(dir.path(), &ctx, &mut store, &root);
        assert_eq!(check.status, StepStatus::NotApplicable, "{check:?}");
        assert_eq!(land.status, StepStatus::NotApplicable, "{land:?}");
    }

    #[test]
    fn trf_42_a_one_off_claim_does_not_name_add_map() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (_ctx, _store, c) = claimed(dir.path(), &root, None, |t| {
            t.task_file = super::ONE_OFF_TICKET.into();
            t.ticket_snapshot = Some("# fix a typo\n".into());
        });
        let out = render_claim(&c, &ClaimDelivery::ticket_skills_only(&c));
        assert!(!out.contains("add-map"), "{out}");
        assert!(out.contains("# fix a typo"), "{out}");
    }

    const HC_WORKSPACE: &str = "sp5465b3798dd0df521adb0ec7c4a3692d";

    fn git_project(dir: &Path) -> std::path::PathBuf {
        let root = dir.join("repo");
        std::fs::create_dir(&root).unwrap();
        git_in(&root, &["init", "-q", "-b", "main"]);
        std::fs::write(root.join("a"), "a").unwrap();
        git_in(&root, &["add", "a"]);
        git_in(&root, &["commit", "-qm", "a"]);
        root.canonicalize().unwrap()
    }

    fn one_off(ctx: &RuntimeContext, store: &mut Store, title: &str) -> Run {
        super::queue_one_off_in(ctx, store, task_args(title, None, None))
            .unwrap()
            .0
    }

    fn close_run(store: &mut Store, run: &Run) {
        store
            .immediate(|tx| {
                runs::close(
                    tx,
                    &run.run_id,
                    horch_core::taskledger::model::RunStatus::Done,
                )
            })
            .unwrap();
    }

    fn claimed_one_off(store: &mut Store, run: &Run) -> String {
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "opus".into(),
            ..Default::default()
        };
        let id = store.immediate(|tx| workers::insert(tx, &worker)).unwrap();
        let claim = store.immediate(|tx| tasks::claim(tx, &id)).unwrap();
        assert!(matches!(claim, ClaimOutcome::Claimed(_)));
        id
    }

    fn new_worktree(
        store: &mut Store,
        worker: &str,
        name: &str,
        from: Option<&str>,
        scratch: bool,
    ) -> anyhow::Result<finish::WorktreeRow> {
        let git = Git::new("git");
        horch_core::taskledger::worktree_ops::create(store, &git, worker, name, from, scratch, None)
    }

    #[test]
    fn a_solo_run_takes_its_names_from_the_title_of_its_first_task() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, Some(HC_WORKSPACE));
        let run = one_off(&ctx, &mut store, "Fix the quota refresh");
        assert_eq!(run.slug, "solo-fix-the-quota-refresh");
        assert_eq!(
            run.run_branch.as_deref(),
            Some("fleet/fix-the-quota-refresh")
        );
        assert_eq!(run.workspace_id.as_deref(), Some(HC_WORKSPACE));
        let second = one_off(&ctx, &mut store, "Bump a dep");
        assert_eq!(second.run_id, run.run_id);
    }

    #[test]
    fn no_branch_or_folder_of_a_solo_run_holds_the_workspace_id() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, Some(HC_WORKSPACE));
        let title = format!("Close {HC_WORKSPACE} now");
        let run = one_off(&ctx, &mut store, &title);
        assert_eq!(run.slug, "solo-close-now");
        let worker = claimed_one_off(&mut store, &run);
        let task = new_worktree(&mut store, &worker, "close-now", None, false).unwrap();
        let scratch = new_worktree(&mut store, &worker, "probe", None, true).unwrap();
        assert_eq!(task.branch, "fleet/close-now-T1-close-now");
        assert_eq!(scratch.branch, "fleet-scratch-solo-close-now-probe");
        let branches = git_in(&root, &["branch", "--format=%(refname)"]);
        assert_eq!(branches.lines().count(), 4, "{branches}");
        for name in [&branches, &task.path, &scratch.path] {
            assert!(!name.contains(HC_WORKSPACE), "{name}");
        }
    }

    #[test]
    fn a_task_joins_the_active_solo_run_of_its_workspace_under_any_slug() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        for (workspace, slug) in [("w7", "solo-w7"), (HC_WORKSPACE, "solo-spffff")] {
            let (ctx, mut store) = task_world(dir.path(), &root, Some(workspace));
            let legacy = NewRun {
                slug: slug.into(),
                workspace_id: Some(workspace.into()),
                ..Default::default()
            };
            let legacy = store
                .immediate(|tx| runs::create(tx, &root, &legacy))
                .unwrap();
            let run = one_off(&ctx, &mut store, "Fix a typo");
            assert_eq!((run.run_id, run.slug.as_str()), (legacy.run_id, slug));
        }
    }

    #[test]
    fn a_legacy_run_branch_never_blocks_its_own_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (_, mut store) = task_world(dir.path(), &root, Some(HC_WORKSPACE));
        let branch = format!("fleet/solo-{HC_WORKSPACE}");
        git_in(&root, &["branch", &branch]);
        let legacy = NewRun {
            slug: format!("solo-{HC_WORKSPACE}"),
            workspace_id: Some(HC_WORKSPACE.into()),
            run_branch: Some(branch.clone()),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, &root, &legacy))
            .unwrap();
        store
            .immediate(|tx| {
                let new = NewTask::work("t", "tickets/t.md", "opus");
                tasks::add(tx, &run, &new, Actor::Orchestrator)
            })
            .unwrap();
        let worker = claimed_one_off(&mut store, &run);
        new_worktree(&mut store, &worker, "probe", None, true).unwrap();
        let task = new_worktree(&mut store, &worker, "fix", Some(&branch), false).unwrap();
        let again = new_worktree(&mut store, &worker, HC_WORKSPACE, None, false).unwrap();
        assert_eq!(again.worktree_id, task.worktree_id);
    }

    #[test]
    fn a_solo_run_name_collision_numbers_the_slug_and_the_branch_together() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let names = |run: &Run| (run.slug.clone(), run.run_branch.clone().unwrap());
        let pair = |s: &str, b: &str| (s.to_string(), b.to_string());

        let first = one_off(&ctx, &mut store, "Fix it");
        close_run(&mut store, &first);
        git_in(&root, &["branch", "-q", "-D", "fleet/fix-it"]);
        let closed = one_off(&ctx, &mut store, "Fix it");
        assert_eq!(names(&closed), pair("solo-fix-it-2", "fleet/fix-it-2"));

        close_run(&mut store, &closed);
        git_in(&root, &["branch", "fleet/fix-it-3"]);
        git_in(
            &root,
            &["update-ref", "refs/remotes/upstream/fleet/fix-it-4", "HEAD"],
        );
        let third = one_off(&ctx, &mut store, "Fix it");
        assert_eq!(names(&third), pair("solo-fix-it-5", "fleet/fix-it-5"));
    }

    #[test]
    fn a_title_without_ascii_letters_or_digits_names_the_run_by_date() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let before = horch_core::clock::now().format("%Y-%m-%d").to_string();
        let run = one_off(&ctx, &mut store, "修复");
        let after = horch_core::clock::now().format("%Y-%m-%d").to_string();
        let name = run.slug.strip_prefix("solo-one-off-").unwrap();
        assert!(name == before || name == after, "{name}");
        assert_eq!(run.run_branch, Some(format!("fleet/one-off-{name}")));
    }

    #[test]
    fn slug_cuts_at_a_word_boundary() {
        for (title, want) in [
            (
                "Name each branch from its work, never from a workspace id",
                "name-each-branch-from-its-work-never",
            ),
            ("Fix the quota refresh", "fix-the-quota-refresh"),
            (&"a".repeat(45), &"a".repeat(40)),
            (&format!("{} b", "a".repeat(45)), &"a".repeat(40)),
            (
                &format!("{} b", "a".repeat(38)),
                &format!("{}-b", "a".repeat(38)),
            ),
            (&format!("{} b", "a".repeat(39)), &"a".repeat(39)),
            ("  --Hello,  World!", "hello-world"),
            ("修复", ""),
        ] {
            assert_eq!(super::slug(title), want, "{title}");
        }
    }

    #[test]
    fn run_new_refuses_an_opaque_id_in_the_slug_or_the_branch() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, None);
        let mut branch = new_run_args("plan");
        branch.branch = Some("fleet/x-0123456789AB".into());
        let slug = format!("fix-{HC_WORKSPACE}");
        for (args, part) in [
            (new_run_args(&slug), &HC_WORKSPACE[2..]),
            (branch, "0123456789AB"),
        ] {
            let err = super::new_run_cmd(&ctx, &mut store, &root, args).unwrap_err();
            let err = format!("{err:#}");
            assert!(err.contains(&format!("'{part}'")), "{err}");
            assert!(err.contains("says what the work is"), "{err}");
        }
        assert!(runs::of_project(store.conn(), &root).unwrap().is_empty());
        assert_eq!(
            git_in(&root, &["branch", "--format=%(refname)"]),
            "refs/heads/main"
        );
        for readable in ["fix-0123456789a", "abcdefabcdef", "r-123456-789abc"] {
            super::new_run_cmd(&ctx, &mut store, &root, new_run_args(readable)).unwrap();
        }
    }

    fn created_text(store: &Store, run: &Run) -> String {
        store
            .conn()
            .query_row(
                "SELECT text FROM events WHERE run_id = ?1 AND kind = ?2",
                [
                    &run.run_id,
                    horch_core::taskledger::model::EventKind::RunCreated.as_str(),
                ],
                |r| r.get(0),
            )
            .unwrap()
    }

    #[test]
    fn run_new_records_the_commit_of_a_new_or_an_existing_run_branch() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, None);
        git_in(&root, &["branch", "fleet/had"]);
        git_in(&root, &["checkout", "-q", "fleet/had"]);
        std::fs::write(root.join("had.txt"), "had").unwrap();
        git_in(&root, &["add", "had.txt"]);
        git_in(&root, &["commit", "-qm", "had"]);
        let had = git_in(&root, &["rev-parse", "fleet/had"]);
        git_in(&root, &["checkout", "-q", "main"]);
        let main = git_in(&root, &["rev-parse", "main"]);
        let mut existing = new_run_args("had");
        existing.branch = Some("fleet/had".into());
        for (args, commit) in [(new_run_args("fresh"), main), (existing, had)] {
            let slug = args.slug.clone();
            super::new_run_cmd(&ctx, &mut store, &root, args).unwrap();
            let run = runs::resolve(store.conn(), &root, Some(&slug), None)
                .unwrap()
                .0;
            let text = created_text(&store, &run);
            assert!(text.ends_with(&format!("Base commit: {commit}.")), "{text}");
        }
    }

    #[test]
    fn worktree_new_refuses_an_opaque_id_for_task_and_scratch() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let run = one_off(&ctx, &mut store, "Fix it");
        let worker = claimed_one_off(&mut store, &run);
        let part = &HC_WORKSPACE[2..];
        for (from, scratch) in [(None, false), (Some("main"), false), (None, true)] {
            let err = new_worktree(&mut store, &worker, HC_WORKSPACE, from, scratch)
                .unwrap_err()
                .to_string();
            assert!(err.contains(&format!("'{part}'")), "{err}");
            assert!(err.contains("says what the work is"), "{err}");
        }
        assert!(!root.join(".worktrees").exists());
    }
}
